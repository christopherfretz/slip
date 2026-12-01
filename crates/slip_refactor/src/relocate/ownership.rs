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

use slip_digest::query::Keys;
use slip_digest::{FixedAs, Input, ReadOnly, ReadOnlyFiles};
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_model::Digest;
use slip_model::keys::{KeyKind, RuleTable};
use slip_model::migrate::{MigrateRule, OwnershipEntry, OwnershipFact};
use slip_model::transform::is_file_path;

use super::{
    FileCache, FriendTies, NsCache, deduction_guide_template, is_internal_linkage,
    is_synthetic_or_invalid, namespace_scope_unit, unit_key,
};

struct EntityMeta {
    /// True pre-image `KeyId` (computed with no migration rules, matching `members.rs`/`defined.rs`).
    pre_key: Digest,
    kind: KeyKind,
    namespace_path: Vec<Vec<u8>>,
    /// SF-G2 (FR7): the entity is its own namespace-scope unit.
    is_unit: bool,
    /// SF-I2 (FR9): the fold key of its unit when it is no unit of its own.
    unit: Option<Digest>,
}

#[derive(Default)]
struct PerFileOwnership {
    entities: BTreeMap<Digest, OwnershipEntry>,
    local: BTreeMap<Digest, OwnershipEntry>,
}

#[allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "merges made/fixed lists, lazy metadata lookup, and template specialisations"
)]
pub(super) fn collect(
    unit: &Unit<'_>,
    input: &Input<'_>,
    ro_files: &ReadOnlyFiles,
    digest_out: &slip_digest::Output,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, OwnershipFact> {
    let ast = unit.ast();
    let sm = unit.sm();

    // Collect the exact set of ruled keys from `made` (`m.key`, for entries with `post`) and
    // `fixed` (`FixedAs::M`, `f.key`) that need `(pre_key, KeyKind, namespace_path, unit)`
    // metadata. `made_by_post` indexes unique `m.post -> m.key` pairs for the O(1) fast path
    // when an entity's discriminator references no type mapped by `rule`.
    let mut made_needed: HashSet<Digest> = HashSet::new();
    let mut made_by_post: HashMap<Digest, Option<Digest>> = HashMap::new();
    for m in &digest_out.made {
        if let Some(post) = m.post {
            made_needed.insert(m.key);
            made_by_post
                .entry(post)
                .and_modify(|slot| {
                    if *slot != Some(m.key) {
                        *slot = None;
                    }
                })
                .or_insert(Some(m.key));
        }
    }
    let mut fixed_needed: HashSet<Digest> = HashSet::new();
    for f in &digest_out.fixed {
        if f.as_ == FixedAs::M {
            fixed_needed.insert(f.key);
        }
    }

    // Single fast pass over AST declarations filtered in O(1) by `ns_cache.under_from`:
    // - Skip `Namespace` and non-entity decl kinds (MF2': avoids O(openings^2) re-keying).
    // - Memoise `(Digest, KeyKind)` per entity `DeclId` (MF2').
    // - Resolve metadata in O(1) for `made`/`fixed` entries whose unmapped key matches
    //   `m.post`/`f.key`, and remember unmatched program-wide entities under `--from` so any
    //   entry whose discriminator referenced a mapped `--from` type (e.g.
    //   `void hash_value(const Mine &)` or instantiated hidden friend templates
    //   `template <class U> friend int f(const Q &, U)` sharing one source location and
    //   display name, WP-222) resolves exactly via its ruled `KeyId` (`m.key` / `f.key`).
    // - Collect explicit/partial specialisations (SF1), written deduction guides (S1),
    //   and internal-linkage namespace-scope entities (W3 & MF-B).
    let mut made_meta: HashMap<Digest, EntityMeta> = HashMap::with_capacity(made_needed.len());
    let mut fixed_meta: HashMap<Digest, EntityMeta> = HashMap::with_capacity(fixed_needed.len());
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
        let all_resolved =
            made_meta.len() >= made_needed.len() && fixed_meta.len() >= fixed_needed.len();

        if all_resolved && !is_spec && !is_guide && !is_internal_unit {
            continue;
        }
        let Some((id, key_kind)) =
            *keyed.entry(e).or_insert_with(|| keys.key(e).ok().map(|k| (k.id(), k.kind)))
        else {
            continue;
        };
        if !all_resolved
            && !is_internal_linkage(ast, e)
            && !ast.decls.get(e).has(DeclFlags::DEPENDENT_CTX)
            && keys.is_program_wide(e, key_kind)
        {
            let mut matched = false;
            if made_meta.len() < made_needed.len()
                && let Some(&Some(m_key)) = made_by_post.get(&id)
                && !made_meta.contains_key(&m_key)
                && keys.owned(e)
            {
                let ns = ns_cache
                    .canonical_path(ast, e)
                    .unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
                let ns = if ns.is_empty() { rule.from.clone() } else { ns };
                let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, d, e);
                made_meta.insert(
                    m_key,
                    EntityMeta {
                        pre_key: id,
                        kind: key_kind,
                        namespace_path: ns,
                        is_unit,
                        unit: unit_of,
                    },
                );
                matched = true;
            } else if fixed_meta.len() < fixed_needed.len()
                && fixed_needed.contains(&id)
                && !fixed_meta.contains_key(&id)
                && !keys.owned(e)
            {
                let ns = ns_cache
                    .canonical_path(ast, e)
                    .unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
                let ns = if ns.is_empty() { rule.from.clone() } else { ns };
                let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, d, e);
                fixed_meta.insert(
                    id,
                    EntityMeta {
                        pre_key: id,
                        kind: key_kind,
                        namespace_path: ns,
                        is_unit,
                        unit: unit_of,
                    },
                );
                matched = true;
            }
            if !matched {
                under_from_decls.push((d, e, id, key_kind));
            }
        }
        // SF1 / S1 / W3 / MF-B: record written specialisations, written deduction guides
        // (classified by `Keys::owned` of the template they guide), and internal-linkage
        // namespace-scope units. Internal-linkage units are filed under `e`'s first declaring
        // file in `OwnershipFact::local` so unrelated TUs with the same local name stay disjoint.
        if (is_spec
            || is_guide
            || (is_internal_unit
                && !made_by_post.contains_key(&id)
                && !fixed_needed.contains(&id)))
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
                let entry = OwnershipEntry {
                    key: id,
                    kind: key_kind,
                    dependency,
                    is_unit,
                    unit: unit_of,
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
    // `void hash_value(const Mine &)` or hidden friend templates of an instantiated class
    // template, WP-222): resolve each remaining entry by matching its exact ruled `KeyId`
    // (`m.key` / `f.key`) via `Keys::with_rules` rather than source location or display name.
    if (made_meta.len() < made_needed.len() || fixed_meta.len() < fixed_needed.len())
        && !under_from_decls.is_empty()
    {
        let rules = RuleTable::new(vec![rule.to_key_rule()]).expect("migrate rule is validated");
        let mut ruled_keys =
            Keys::with_rules(input, &rules, ReadOnly::files(ro_files), &[], &[]);
        let mut seen_slow: HashSet<DeclId> = HashSet::new();
        for (d, e, pre_id, key_kind) in under_from_decls {
            if made_meta.len() >= made_needed.len() && fixed_meta.len() >= fixed_needed.len() {
                break;
            }
            if !seen_slow.insert(e) {
                continue;
            }
            let Ok(ruled_id) = ruled_keys.key_id(e) else { continue };
            let want_made =
                made_needed.contains(&ruled_id) && !made_meta.contains_key(&ruled_id);
            let want_fixed = !want_made
                && fixed_needed.contains(&ruled_id)
                && !fixed_meta.contains_key(&ruled_id);
            if !want_made && !want_fixed {
                continue;
            }
            let ns = ns_cache
                .canonical_path(ast, e)
                .unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
            let ns = if ns.is_empty() { rule.from.clone() } else { ns };
            let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, d, e);
            let em = EntityMeta {
                pre_key: pre_id,
                kind: key_kind,
                namespace_path: ns,
                is_unit,
                unit: unit_of,
            };
            if want_made {
                made_meta.insert(ruled_id, em);
            } else {
                fixed_meta.insert(ruled_id, em);
            }
        }
    }

    let fallback_file = unit.main_file().and_then(|f| file_cache.path(f).map(<[u8]>::to_vec));

    // Map: file -> (program-wide entries, file-local internal-linkage entries).
    let mut by_file: BTreeMap<Vec<u8>, PerFileOwnership> = BTreeMap::new();

    for m in &digest_out.made {
        let Some(post) = m.post else { continue };
        let file = if is_file_path(&m.file) {
            m.file.clone()
        } else if let Some(fb) = &fallback_file {
            fb.clone()
        } else {
            continue;
        };
        let (pre_key, kind, namespace_path, is_unit, unit_of) = made_meta.get(&m.key).map_or_else(
            || (post, KeyKind::Class, rule.from.clone(), true, None),
            |em| (em.pre_key, em.kind, em.namespace_path.clone(), em.is_unit, em.unit),
        );
        let name = if m.name.is_empty() { format!("{pre_key}") } else { m.name.clone() };
        by_file.entry(file).or_default().entities.entry(pre_key).or_insert(OwnershipEntry {
            key: pre_key,
            kind,
            dependency: false,
            is_unit,
            unit: unit_of,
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
        let (pre_key, kind, namespace_path, is_unit, unit_of) =
            fixed_meta.get(&list_key).map_or_else(
                || (list_key, KeyKind::Class, rule.from.clone(), true, None),
                |em| (em.pre_key, em.kind, em.namespace_path.clone(), em.is_unit, em.unit),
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
                }
            })
            .or_insert(OwnershipEntry {
                key: pre_key,
                kind,
                dependency: true,
                is_unit,
                unit: unit_of,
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
        let entry = OwnershipEntry {
            key: id,
            kind,
            dependency: !keys.owned(e),
            is_unit,
            unit: unit_of,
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
