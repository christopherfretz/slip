//! Ownership raw fact writer (`FACT_KIND_OWNERSHIP`, WP-175 decision 3).
//!
//! Reads `Output::made` and `Output::fixed` (`FixedAs::M`) directly from the
//! already-run `slip_digest::Output` (MF2: no second `slip_digest::digest`
//! call), skips `Namespace` / non-unit decls and memoises keys per entity
//! (MF2': linear in namespace openings), computes `(KeyKind, namespace_path)`
//! metadata ONLY for keys present in those lists, and records:
//! - explicit/partial specialisations under `--from` classified by `Keys::owned` (SF1),
//! - written deduction guides under `--from` classified by `Keys::owned` of their
//!   template (S1), and
//! - internal-linkage namespace-scope entities under `--from` (including entities
//!   in unnamed namespaces and read-only files that are in no program-wide list; W3).

use std::collections::{BTreeMap, HashMap, HashSet};

use slip_digest::FixedAs;
use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_model::Digest;
use slip_model::designator::Designator;
use slip_model::keys::KeyKind;
use slip_model::migrate::{MigrateRule, OwnershipEntry, OwnershipFact};
use slip_model::transform::{FileClass, is_file_path};

use super::{
    FileCache, FriendTies, NsCache, deduction_guide_template, is_internal_linkage,
    is_synthetic_or_invalid, namespace_scope_unit, unit_key,
};

type LocKey = (Vec<u8>, u64, u64);

struct EntityMeta {
    /// True pre-image `KeyId` (computed with no migration rules, matching `members.rs`/`defined.rs`).
    pre_key: Digest,
    kind: KeyKind,
    namespace_path: Vec<Vec<u8>>,
    /// `true` iff this declaration's lexical chain has an enclosing `--from`
    /// namespace opening in a `FileClass::Owned` file (e.g. a rebuilt fragment
    /// `#include`d inside an owned namespace block).
    in_owned_opening: bool,
    /// SF-G2 (FR7): the entity is its own namespace-scope unit.
    is_unit: bool,
    /// SF-I2 (FR9): the fold key of its unit when it is no unit of its own.
    unit: Option<Digest>,
    /// Structured policy designator built from Kiln records (`224r` §1.2).
    designator: Option<Designator>,
}

fn in_owned_from_opening(
    ast: &Ast,
    sm: &slip_kiln::kiln::source::SourceManager,
    d: DeclId,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> bool {
    let mut cur = ast.decls.lexical_ctx(d);
    for _ in 0..64 {
        let Some(p) = cur else { break };
        if ast.decls.get(p).kind() == DeclKind::Namespace && ns_cache.under_from(ast, p) {
            let loc = ast.decls.get(p).loc();
            let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
            if let Some((_, class)) = file_cache.loc_file(sm, exp)
                && class == FileClass::Owned
            {
                return true;
            }
        }
        cur = ast.decls.lexical_ctx(p);
    }
    false
}

#[derive(Default)]
struct PerFileOwnership {
    entities: BTreeMap<Digest, OwnershipEntry>,
    local: BTreeMap<Digest, OwnershipEntry>,
}

#[allow(
    clippy::too_many_lines,
    reason = "merges made/fixed lists, lazy metadata lookup, and template specialisations"
)]
pub(super) fn collect(
    unit: &Unit<'_>,
    digest_out: &slip_digest::Output,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, OwnershipFact> {
    let ast = unit.ast();
    let sm = unit.sm();

    // Collect the exact set of pre-image keys that need (KeyKind, namespace_path) metadata.
    let mut needed_keys: HashSet<Digest> = HashSet::new();
    for m in &digest_out.made {
        if let Some(pre_key) = m.post {
            needed_keys.insert(pre_key);
        }
    }
    for f in &digest_out.fixed {
        if f.as_ == FixedAs::M {
            needed_keys.insert(f.key);
        }
    }

    // Single fast pass over AST declarations filtered in O(1) by `ns_cache.under_from`:
    // - Skip `Namespace` and non-entity decl kinds (MF2': avoids O(openings^2) re-keying).
    // - Memoise `(Digest, KeyKind)` per entity `DeclId` (MF2').
    // - Resolve metadata ONLY for keys in `needed_keys`, and remember unmatched entities
    //   under `--from` so any `made.post` / `fixed.key` whose discriminator referenced a
    //   mapped `--from` type (e.g. `void hash_value(const Mine &)`) still resolves to its
    //   true unmapped pre-image `KeyId`.
    // - Collect explicit/partial specialisations (SF1), written deduction guides (S1),
    //   and internal-linkage namespace-scope entities (W3 & MF-B).
    let mut meta: HashMap<Digest, EntityMeta> = HashMap::with_capacity(needed_keys.len());
    let mut keyed: HashMap<DeclId, Option<(Digest, KeyKind)>> = HashMap::new();
    let mut under_from_decls: Vec<(DeclId, DeclId, Digest, KeyKind)> = Vec::new();
    let mut extra_public: Vec<(Vec<u8>, OwnershipEntry)> = Vec::new();
    let mut extra_local: Vec<(Vec<u8>, OwnershipEntry)> = Vec::new();
    let mut seen_extra: HashSet<DeclId> = HashSet::new();

    for d in ast.decls.ids() {
        let kind = ast.decls.get(d).kind();
        if matches!(
            kind,
            DeclKind::Namespace
                | DeclKind::Field
                | DeclKind::ParmVar
                | DeclKind::TemplateTypeParm
                | DeclKind::NonTypeTemplateParm
                | DeclKind::TemplateTemplateParm
                | DeclKind::AccessSpec
                | DeclKind::StaticAssert
                | DeclKind::UsingDirective
                | DeclKind::LinkageSpec
        ) || is_skipped_row(ast, kind, d)
        {
            continue;
        }
        if matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _))) {
            continue;
        }
        if !ns_cache.under_from(ast, d) {
            continue;
        }
        let is_spec =
            ast.spec_info(d).is_some_and(|(_, si)| si.kind == SpecKind::ExplicitSpecialization)
                || ast.partial_spec_info(d).is_some();
        let guide_template = deduction_guide_template(ast, d);
        let is_guide = guide_template.is_some();
        let e = keys.entity(d);
        let is_internal_unit =
            is_internal_linkage(ast, e) && namespace_scope_unit(ast, keys, d) == e;
        // SF-D1 (WP-193 FR4): an owned namespace-scope unit the digest lists in neither
        // `made` nor `fixed` (a namespace alias, a using-declaration, a function of C
        // language linkage, whose keys no rule changes) can still be a mover a pin names:
        // record it under its name, so the policy resolver finds `stay <pin>`. Only an
        // owned one: a dependency's is never a pinned mover, and recording it would add
        // an S1 stay no rule asked for.
        let is_plain_unit = d == e
            && !is_spec
            && !is_guide
            && !is_internal_unit
            && keys.owned(e)
            && namespace_scope_unit(ast, keys, d) == e;

        if meta.len() >= needed_keys.len()
            && !is_spec
            && !is_guide
            && !is_internal_unit
            && !is_plain_unit
        {
            continue;
        }
        let Some((id, key_kind)) =
            *keyed.entry(e).or_insert_with(|| keys.key(e).ok().map(|k| (k.id(), k.kind)))
        else {
            continue;
        };
        if needed_keys.contains(&id) {
            let owned_opening = in_owned_from_opening(ast, sm, d, ns_cache, file_cache);
            meta.entry(id).and_modify(|em| em.in_owned_opening |= owned_opening).or_insert_with(
                || {
                    let ns = ns_cache
                        .canonical_path(ast, e)
                        .unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
                    let ns = if ns.is_empty() { rule.from.clone() } else { ns };
                    let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, d, e);
                    let designator = keys.designator(e);
                    EntityMeta {
                        pre_key: id,
                        kind: key_kind,
                        namespace_path: ns,
                        in_owned_opening: owned_opening,
                        is_unit,
                        unit: unit_of,
                        designator,
                    }
                },
            );
        } else if !is_internal_unit && meta.len() < needed_keys.len() {
            under_from_decls.push((d, e, id, key_kind));
        }
        // SF1 / S1 / W3 / MF-B: record written specialisations, written deduction guides
        // (classified by `Keys::owned` of the template they guide), and internal-linkage
        // namespace-scope units. Internal-linkage units are filed under `e`'s first declaring
        // file in `OwnershipFact::local` so unrelated TUs with the same local name stay disjoint.
        if (is_spec
            || is_guide
            || ((is_internal_unit || is_plain_unit) && !needed_keys.contains(&id)))
            && seen_extra.insert(e)
        {
            let loc =
                if is_internal_unit { ast.decls.get(e).loc() } else { ast.decls.get(d).loc() };
            if let Some((file, _)) = file_cache.loc_file(sm, loc) {
                let dependency = !keys.owned(e) || guide_template.is_some_and(|t| !keys.owned(t));
                let ns = ns_cache
                    .canonical_path(ast, e)
                    .unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
                let ns = if ns.is_empty() { rule.from.clone() } else { ns };
                let mut name = slip_digest::display_name(ast, e);
                if name.is_empty() {
                    name = format!("{id}");
                }
                let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, d, e);
                let designator = keys.designator(e);
                let entry = OwnershipEntry {
                    key: id,
                    kind: key_kind,
                    dependency,
                    is_unit,
                    unit: unit_of,
                    designator,
                    designator_known: true,
                    name,
                    namespace_path: ns,
                };
                if is_internal_linkage(ast, e) {
                    extra_local.push((file, entry));
                } else {
                    extra_public.push((file, entry));
                }
            }
        }
    }

    // Slow path (only runs when some `made.post` or `fixed.key` differed from its unmapped
    // pre-image `KeyId` because its discriminator referenced a type mapped by `rule`, such as
    // `void hash_value(const Mine &)`): resolve those keys to their true pre-image `KeyId` via
    // `(file, line, col)` and display name.
    if meta.len() < needed_keys.len() && !under_from_decls.is_empty() {
        let mut unmatched_by_loc: HashMap<LocKey, Vec<(Digest, &str)>> = HashMap::new();
        let mut unmatched_by_name: HashMap<&str, Vec<Digest>> = HashMap::new();
        for m in &digest_out.made {
            if let Some(k) = m.post
                && !meta.contains_key(&k)
            {
                if is_file_path(&m.file) {
                    unmatched_by_loc
                        .entry((m.file.clone(), m.line, m.column))
                        .or_default()
                        .push((k, m.name.as_str()));
                }
                if !m.name.is_empty() {
                    unmatched_by_name.entry(m.name.as_str()).or_default().push(k);
                }
            }
        }
        for f in &digest_out.fixed {
            if f.as_ == FixedAs::M && !meta.contains_key(&f.key) {
                if is_file_path(&f.file) {
                    unmatched_by_loc
                        .entry((f.file.clone(), f.line, f.column))
                        .or_default()
                        .push((f.key, f.name.as_str()));
                }
                if !f.name.is_empty() {
                    unmatched_by_name.entry(f.name.as_str()).or_default().push(f.key);
                }
            }
        }
        for (d, e, pre_id, key_kind) in under_from_decls {
            if meta.len() >= needed_keys.len() {
                break;
            }
            let loc = ast.decls.get(d).loc();
            let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
            let mut matched_list_key: Option<Digest> = None;
            let mut cached_name: Option<String> = None;
            if let Some((file, _)) = file_cache.loc_file(sm, exp)
                && let Some(lc) = sm.line_col(exp)
                && let Some(cands) =
                    unmatched_by_loc.get(&(file, u64::from(lc.line), u64::from(lc.col)))
            {
                if cands.len() == 1 {
                    matched_list_key = Some(cands[0].0);
                } else {
                    let dn = cached_name.get_or_insert_with(|| slip_digest::display_name(ast, e));
                    matched_list_key =
                        cands.iter().find(|(_, n)| *n == dn.as_str()).map(|&(k, _)| k);
                }
            }
            if matched_list_key.is_none() && !unmatched_by_name.is_empty() {
                let dn = cached_name.get_or_insert_with(|| slip_digest::display_name(ast, e));
                if let Some(ks) = unmatched_by_name.get(dn.as_str()) {
                    matched_list_key = ks.iter().copied().find(|k| !meta.contains_key(k));
                }
            }
            if let Some(list_key) = matched_list_key
                && !meta.contains_key(&list_key)
            {
                let ns = ns_cache
                    .canonical_path(ast, e)
                    .unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
                let ns = if ns.is_empty() { rule.from.clone() } else { ns };
                let owned_opening = in_owned_from_opening(ast, sm, d, ns_cache, file_cache);
                let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, d, e);
                let designator = keys.designator(e);
                meta.insert(
                    list_key,
                    EntityMeta {
                        pre_key: pre_id,
                        kind: key_kind,
                        namespace_path: ns,
                        in_owned_opening: owned_opening,
                        is_unit,
                        unit: unit_of,
                        designator,
                    },
                );
            }
        }
    }

    let fallback_file = unit.main_file().and_then(|f| file_cache.path(f).map(<[u8]>::to_vec));

    // Map: file -> (program-wide entries, file-local internal-linkage entries).
    let mut by_file: BTreeMap<Vec<u8>, PerFileOwnership> = BTreeMap::new();

    for m in &digest_out.made {
        let Some(list_key) = m.post else { continue };
        let file = if is_file_path(&m.file) {
            m.file.clone()
        } else if let Some(fb) = &fallback_file {
            fb.clone()
        } else {
            continue;
        };
        let (pre_key, kind, namespace_path, in_owned_opening, is_unit, unit_of, designator) =
            meta.get(&list_key).map_or_else(
                || (list_key, KeyKind::Class, rule.from.clone(), false, true, None, None),
                |em| {
                    (
                        em.pre_key,
                        em.kind,
                        em.namespace_path.clone(),
                        em.in_owned_opening,
                        em.is_unit,
                        em.unit,
                        em.designator.clone(),
                    )
                },
            );
        // A rebuilt file that opens `--from` itself (`opens_root`, `09` §10)
        // cannot be edited by Slip and has no owned `MembersFact` opening;
        // mark its entities non-owned (`dependency: true`) unless they sit
        // inside an owned namespace opening (a `fragment` rebuilt file).
        let rebuilt_outside_owned =
            file_cache.ownership.class(&file) == FileClass::Rebuilt && !in_owned_opening;
        let name = if m.name.is_empty() { format!("{pre_key}") } else { m.name.clone() };
        by_file.entry(file).or_default().entities.entry(pre_key).or_insert(OwnershipEntry {
            key: pre_key,
            kind,
            dependency: rebuilt_outside_owned,
            is_unit,
            unit: unit_of,
            designator,
            designator_known: true,
            name,
            namespace_path,
        });
    }

    for f in &digest_out.fixed {
        if f.as_ != FixedAs::M {
            continue;
        }
        let list_key = f.key;
        let file = if is_file_path(&f.file) {
            f.file.clone()
        } else if let Some(fb) = &fallback_file {
            fb.clone()
        } else {
            continue;
        };
        let (pre_key, kind, namespace_path, is_unit, unit_of, designator) =
            meta.get(&list_key).map_or_else(
                || (list_key, KeyKind::Class, rule.from.clone(), true, None, None),
                |em| {
                    (
                        em.pre_key,
                        em.kind,
                        em.namespace_path.clone(),
                        em.is_unit,
                        em.unit,
                        em.designator.clone(),
                    )
                },
            );
        let name = if f.name.is_empty() { format!("{pre_key}") } else { f.name.clone() };
        by_file
            .entry(file)
            .or_default()
            .entities
            .entry(pre_key)
            .and_modify(|e| {
                e.dependency = true;
                if name < e.name {
                    e.name.clone_from(&name);
                    if designator.is_some() {
                        e.designator.clone_from(&designator);
                    }
                } else if e.designator.is_none() && designator.is_some() {
                    e.designator.clone_from(&designator);
                }
            })
            .or_insert(OwnershipEntry {
                key: pre_key,
                kind,
                dependency: true,
                is_unit,
                unit: unit_of,
                designator,
                designator_known: true,
                name,
                namespace_path,
            });
    }

    for (file, ent) in extra_public {
        by_file
            .entry(file)
            .or_default()
            .entities
            .entry(ent.key)
            .and_modify(|cur| {
                cur.dependency |= ent.dependency;
                cur.is_unit |= ent.is_unit;
                cur.unit = if cur.is_unit { None } else { cur.unit.or(ent.unit) };
                if ent.name < cur.name {
                    cur.name.clone_from(&ent.name);
                    if ent.designator.is_some() {
                        cur.designator.clone_from(&ent.designator);
                    }
                } else if cur.designator.is_none() && ent.designator.is_some() {
                    cur.designator.clone_from(&ent.designator);
                }
            })
            .or_insert(ent);
    }

    for (file, ent) in extra_local {
        let bucket = by_file.entry(file).or_default();
        if bucket.entities.contains_key(&ent.key) {
            continue;
        }
        bucket
            .local
            .entry(ent.key)
            .and_modify(|cur| {
                cur.dependency |= ent.dependency;
                cur.is_unit |= ent.is_unit;
                cur.unit = if cur.is_unit { None } else { cur.unit.or(ent.unit) };
                if ent.name < cur.name {
                    cur.name.clone_from(&ent.name);
                    if ent.designator.is_some() {
                        cur.designator.clone_from(&ent.designator);
                    }
                } else if cur.designator.is_none() && ent.designator.is_some() {
                    cur.designator.clone_from(&ent.designator);
                }
            })
            .or_insert(ent);
    }

    let mut result = BTreeMap::new();
    for (file, acc) in by_file {
        if !acc.entities.is_empty() || !acc.local.is_empty() {
            result.insert(
                file,
                OwnershipFact {
                    entities: acc.entities.into_values().collect(),
                    local: acc.local.into_values().collect(),
                },
            );
        }
    }
    result
}

/// WP-192 review C2: every unit key a friend tie names (`FriendTies::endpoints`) gets an
/// ownership entry when no list of the digest gave it one, so the fold knows its side.
/// The one known case: a friend first declared in a class template's pattern (or in a
/// class nested in one) is an entity of its own (WJ3), a pattern member the digest lists
/// nowhere; its link to its class carries it into the stay set (S7) whenever the class
/// stays. Without an entry the fold cannot tell a read-only one (a hidden friend in a
/// dependency's class template, which stays with its class like the rest of its text)
/// from an owned one, and its WA3 guard fails the plan closed. The entry is a
/// dependency iff the entity is not owned (`Keys::owned`), as for any other entity, and
/// is filed under the file of its declaration.
pub(super) fn add_link_endpoints(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    ties: &FriendTies,
    rows: &mut BTreeMap<Vec<u8>, OwnershipFact>,
) {
    if ties.endpoints.is_empty() {
        return;
    }
    let ast = unit.ast();
    let sm = unit.sm();
    let present: HashSet<Digest> =
        rows.values().flat_map(|fact| fact.entities.iter().map(|e| e.key)).collect();
    let mut added: BTreeMap<Vec<u8>, Vec<OwnershipEntry>> = BTreeMap::new();
    for (&tie_key, &e) in &ties.endpoints {
        // A TU-local unit is in `local` already (W3 lists every one under `--from`, a
        // pattern's friend included); were one missing, WA3 would fail the fold closed.
        if present.contains(&tie_key) || is_internal_linkage(ast, e) || !ns_cache.under_from(ast, e)
        {
            continue;
        }
        let Ok(key) = keys.key(e) else { continue };
        let (id, kind) = (key.id(), key.kind);
        // The entry must name the key the link carries.
        if id != tie_key {
            continue;
        }
        let Some((file, _)) = file_cache.loc_file(sm, ast.decls.get(e).loc()) else { continue };
        let ns = ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
        let ns = if ns.is_empty() { rule.from.clone() } else { ns };
        let mut name = slip_digest::display_name(ast, e);
        if name.is_empty() {
            name = format!("{id}");
        }
        let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, e, e);
        let designator = keys.designator(e);
        let entry = OwnershipEntry {
            key: id,
            kind,
            dependency: !keys.owned(e),
            is_unit,
            unit: unit_of,
            designator,
            designator_known: true,
            name,
            namespace_path: ns,
        };
        added.entry(file).or_default().push(entry);
    }
    for (file, entries) in added {
        let fact = rows
            .entry(file)
            .or_insert_with(|| OwnershipFact { entities: Vec::new(), local: Vec::new() });
        fact.entities.extend(entries);
        fact.entities.sort_by_key(|e| e.key);
    }
}

/// SF-I2 (FR9): whether `e` (seen at declaration `d`) is its own namespace-scope unit,
/// and, when it is not, the fold key of the unit whose text writes it (`None` when that
/// unit has no key or no file: the policy then cannot name the entity through it, and
/// says so).
fn unit_of(
    ast: &Ast,
    sm: &slip_kiln::kiln::source::SourceManager,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    d: DeclId,
    e: DeclId,
) -> (bool, Option<Digest>) {
    let u = namespace_scope_unit(ast, keys, d);
    if u == e {
        return (true, None);
    }
    (false, unit_key(ast, sm, keys, file_cache, u))
}

/// A synthetic or invalid declaration has no row of its own, except (SF-H1, FR8) an
/// anonymous union's member (`IndirectField`): Kiln marks it implicit, but the digest
/// lists it, and its metadata says it is no unit of its own (its unit is the union's).
fn is_skipped_row(ast: &Ast, kind: DeclKind, d: DeclId) -> bool {
    if kind == DeclKind::IndirectField {
        return ast.decls.get(d).has(DeclFlags::INVALID);
    }
    is_synthetic_or_invalid(ast, d)
}
