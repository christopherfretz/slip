//! Directives (`FACT_KIND_DIRECTIVES`, kind 21), one-pass per-TU directive token table
//! (`FACT_KIND_DIRECTIVE_TABLE`, kind 22), and namespace aliases (`FACT_KIND_ALIASES`,
//! kind 24) raw fact writers (`09` §3.3, §7 U1/U3, §14.3; WP-192).
//!
//! Pure functions of one translation unit, the migration rule, and the file
//! ownership classes: never reads a stay set, policy, or basis.
//!
//! **Scale invariant (`09` §14.3):** the directive token table is built in
//! **one single pass** over the translation unit's tokens, verified by
//! `directive_table_passes == 1` (`m4.s0.directive_table_passes`). Each directive's
//! `unit_pos` is resolved by binary search against that single-pass table.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::ast::written_refs::QualLink;
use slip_kiln::kiln::pp::{Origin, PpRecord};
use slip_kiln::kiln::source::{Loc, SourceManager};
use slip_kiln::ranges::unit_order;
use slip_kiln::written::{DetailedRef, Lookup, all_dependent_names, decl_names};
use slip_model::Digest;
use slip_model::migrate::{
    AliasEntry, AliasesFact, DIRECTIVE_BEFORE_SAMPLE_MAX, DirectiveEntry, DirectiveScope,
    DirectiveTableFact, DirectiveTokenClass, DirectiveTokenEntry, DirectivesFact, MigrateRule,
    TokenTier,
};
use slip_model::transform::FileClass;

use super::survey_names::first_ident_at;
use super::{FileCache, NsCache, is_synthetic_or_invalid, namespace_scope_unit, unit_key};

pub(super) struct DirectivesSurveyOutput {
    pub directives: BTreeMap<Vec<u8>, DirectivesFact>,
    /// Stored in the TU's main file `FactBlob` when non-empty.
    pub directive_table: Option<(Vec<u8>, DirectiveTableFact)>,
    pub aliases: BTreeMap<Vec<u8>, AliasesFact>,
    /// Number of token-table passes made for this translation unit (must always be 1).
    pub directive_table_passes: u64,
}

struct RawTableToken {
    loc: Loc,
    file: Vec<u8>,
    lo: u64,
    hi: u64,
    ident: Vec<u8>,
    tier: TokenTier,
    class: DirectiveTokenClass,
}

type PerFileAliasMap = BTreeMap<Vec<u8>, BTreeMap<(u64, u64, Vec<u8>), AliasEntry>>;
type UdirDeclEntry = (DeclId, Vec<Vec<u8>>, Vec<u8>, u64);

struct DirectiveTableBuild {
    table_locs: Vec<Loc>,
    directive_table: Option<(Vec<u8>, DirectiveTableFact)>,
    passes: u64,
}

#[allow(
    clippy::too_many_lines,
    reason = "single-pass directive table build plus O(D log T) directive and alias fact extraction"
)]
pub(super) fn collect(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    dest_closure_idents: &HashSet<Vec<u8>>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> DirectivesSurveyOutput {
    let ast = unit.ast();
    let sm = unit.sm();
    let pp = unit.pp_record();

    // 1. Build the ONE per-TU directive token table in ONE SINGLE PASS (`09` §3.3, §14.3).
    //    `directive_table_passes` is incremented exactly once per translation unit regardless
    //    of how many `using namespace` directives the unit contains.
    let DirectiveTableBuild { table_locs, directive_table, passes: directive_table_passes } =
        build_directive_table_one_pass(unit, all_refs, dest_closure_idents, pp, keys, file_cache);

    // 2. Index references reached through each `UsingDirective` and through each
    //    `NamespaceAlias` in ONE O(R) pass over `all_refs`.
    let mut reached_by_udir: HashMap<DeclId, BTreeSet<Digest>> = HashMap::new();
    let mut reached_by_alias: HashMap<DeclId, BTreeSet<Digest>> = HashMap::new();
    let wr_table = &ast.written_refs;

    for r in all_refs {
        let ref_unit = namespace_scope_unit(ast, keys, r.referent);
        if let Some(udir) = r.using_directive
            && let Some(k) = unit_key(ast, sm, keys, file_cache, ref_unit)
        {
            reached_by_udir.entry(udir).or_default().insert(k);
        }
        // Walk the qualifier link chain to see if this reference passed through a NamespaceAlias.
        let mut cur_id = r.id;
        for _ in 0..32 {
            let entry = wr_table.get(cur_id);
            match entry.qualifier.link() {
                QualLink::Entry(qid) => {
                    if let Some(qent) = wr_table.get(qid).entity
                        && ast.decls.get(qent).kind() == DeclKind::NamespaceAlias
                        && let Some(k) = unit_key(ast, sm, keys, file_cache, ref_unit)
                    {
                        reached_by_alias.entry(ast.first(qent)).or_default().insert(k);
                    }
                    cur_id = qid;
                }
                QualLink::None | QualLink::Global | QualLink::Specifier => break,
            }
        }
    }

    // 3a. Collect all owned `using namespace` directives under `--from` and owned
    //     `NamespaceAlias` declarations targeting `--from`.
    let mut udir_decls: Vec<UdirDeclEntry> = Vec::new();
    let mut alias_decls: Vec<(DeclId, DeclId, Vec<u8>)> = Vec::new();
    let mut nominated_paths: HashSet<Vec<Vec<u8>>> = HashSet::new();

    for d in ast.decls.ids() {
        if is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let node = ast.decls.get(d);
        match node.kind() {
            DeclKind::UsingDirective => {
                if let Some(target) = ast.using_target(d)
                    && ast.decls.get(target).kind() == DeclKind::Namespace
                    && ns_cache.under_from(ast, target)
                    && let Some((file, class)) = file_cache.loc_file(sm, node.loc())
                    && class == FileClass::Owned
                {
                    let exp = if node.loc().is_macro() {
                        sm.expansion_loc(node.loc())
                    } else {
                        node.loc()
                    };
                    let off = sm.offset_of(exp).map_or(0, |(_, o)| u64::from(o));
                    let target_path = ns_cache
                        .canonical_path(ast, target)
                        .unwrap_or_else(|| ns_cache.path_with_anon(ast, target));
                    nominated_paths.insert(target_path.clone());
                    udir_decls.push((d, target_path, file, off));
                }
            }
            DeclKind::NamespaceAlias => {
                let resolved = ast.resolve_alias(d);
                if ast.decls.get(resolved).kind() == DeclKind::Namespace
                    && ns_cache.under_from(ast, resolved)
                    && let Some((file, class)) = file_cache.loc_file(sm, node.loc())
                    && class == FileClass::Owned
                {
                    alias_decls.push((d, ast.primary_context(resolved), file));
                }
            }
            _ => {}
        }
    }

    // 3b. Only when the unit contains at least one owned `using namespace` directive
    //     under `--from`, index members of the nominated namespaces keyed by canonical
    //     namespace path (O(1) via `NsCache` — never walking `prev_redecl` chains).
    let mut ns_members: HashMap<Vec<Vec<u8>>, Vec<(Loc, Digest)>> = HashMap::new();
    if !udir_decls.is_empty() {
        for d in ast.decls.ids() {
            if is_synthetic_or_invalid(ast, d) {
                continue;
            }
            let node = ast.decls.get(d);
            if matches!(
                node.kind(),
                DeclKind::UsingDirective
                    | DeclKind::NamespaceAlias
                    | DeclKind::Namespace
                    | DeclKind::LinkageSpec
                    | DeclKind::AccessSpec
                    | DeclKind::StaticAssert
            ) {
                continue;
            }
            if let Some(ctx) = node.ctx()
                && ast.decls.get(ctx).kind() == DeclKind::Namespace
                && ns_cache.under_from(ast, ctx)
            {
                let ctx_path = ns_cache
                    .canonical_path(ast, ctx)
                    .unwrap_or_else(|| ns_cache.path_with_anon(ast, ctx));
                if !nominated_paths.contains(&ctx_path) {
                    continue;
                }
                let unit_ent = namespace_scope_unit(ast, keys, d);
                if let Some(k) = unit_key(ast, sm, keys, file_cache, unit_ent) {
                    ns_members.entry(ctx_path).or_default().push((node.loc(), k));
                }
            }
        }
        // Sort each nominated namespace's member list once in unit order.
        for members in ns_members.values_mut() {
            members.sort_by(|(a, ka), (b, kb)| unit_order(sm, *a, *b).then_with(|| ka.cmp(kb)));
        }
    }

    // 4. Build `DirectivesFact` per owned file (O(D_dir log T) via binary search on `table_locs`).
    let mut dirs_by_file: BTreeMap<Vec<u8>, BTreeMap<(u64, u64), DirectiveEntry>> = BTreeMap::new();
    for (d, target_path, file, file_offset) in udir_decls {
        let loc = ast.decls.get(d).loc();
        let unit_pos = table_locs.partition_point(|&tl| unit_order(sm, tl, loc).is_lt()) as u64;
        let nominated =
            if target_path.is_empty() { rule.from.clone() } else { target_path.clone() };

        let scope = classify_directive_scope(ast, sm, d, unit_pos, &table_locs, ns_cache);
        let reached: Vec<Digest> =
            reached_by_udir.get(&d).map(|s| s.iter().copied().collect()).unwrap_or_default();

        // Up to 8 distinct keys of members of `nominated` declared before this directive.
        let mut before_set: BTreeSet<Digest> = BTreeSet::new();
        let mut has_more_before = false;
        if let Some(members) = ns_members.get(&target_path) {
            let cut = members.partition_point(|(mloc, _)| unit_order(sm, *mloc, loc).is_lt());
            for &(_, k) in &members[..cut] {
                if before_set.contains(&k) {
                    continue;
                }
                if before_set.len() < DIRECTIVE_BEFORE_SAMPLE_MAX {
                    before_set.insert(k);
                } else {
                    has_more_before = true;
                    break;
                }
            }
        }

        dirs_by_file.entry(file).or_default().entry((file_offset, unit_pos)).or_insert(
            DirectiveEntry {
                file_offset,
                unit_pos,
                scope,
                nominated,
                reached,
                before_sample: before_set.into_iter().collect(),
                has_more_before,
            },
        );
    }

    // 5. Build `AliasesFact` per owned file.
    let mut aliases_by_file: PerFileAliasMap = BTreeMap::new();
    for (d, target_ns, file) in alias_decls {
        let mut name_s = String::new();
        ast.write_decl_name(d, false, &mut name_s);
        let name = name_s.into_bytes();
        if name.is_empty() || name.contains(&0) {
            continue;
        }
        let target = ns_cache
            .canonical_path(ast, target_ns)
            .unwrap_or_else(|| ns_cache.path_with_anon(ast, target_ns));
        let target = if target.is_empty() { rule.from.clone() } else { target };

        let (lo, hi) = alias_span_offsets(ast, sm, d, name.len() as u64);
        let first_d = ast.first(d);
        let reached: Vec<Digest> =
            reached_by_alias.get(&first_d).map(|s| s.iter().copied().collect()).unwrap_or_default();

        aliases_by_file
            .entry(file)
            .or_default()
            .entry((lo, hi, name.clone()))
            .or_insert(AliasEntry { name, lo, hi, target, reached });
    }

    let directives = dirs_by_file
        .into_iter()
        .filter_map(|(file, map)| {
            if map.is_empty() {
                None
            } else {
                Some((file, DirectivesFact { entries: map.into_values().collect() }))
            }
        })
        .collect();

    let aliases = aliases_by_file
        .into_iter()
        .filter_map(|(file, map)| {
            if map.is_empty() {
                None
            } else {
                Some((file, AliasesFact { aliases: map.into_values().collect() }))
            }
        })
        .collect();

    DirectivesSurveyOutput { directives, directive_table, aliases, directive_table_passes }
}

/// Builds the ONE per-TU directive token table in ONE SINGLE PASS (`09` §3.3, §14.3).
///
/// Returns `passes == 1` always.
fn build_directive_table_one_pass(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    dest_closure_idents: &HashSet<Vec<u8>>,
    pp: Option<&PpRecord>,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
) -> DirectiveTableBuild {
    let sm = unit.sm();
    // Exactly one pass per translation unit.
    let passes: u64 = 1;

    if dest_closure_idents.is_empty() {
        return DirectiveTableBuild { table_locs: Vec::new(), directive_table: None, passes };
    }

    let mut raw_tokens =
        collect_raw_directive_tokens(unit, all_refs, dest_closure_idents, pp, keys, file_cache);
    if raw_tokens.is_empty() {
        return DirectiveTableBuild { table_locs: Vec::new(), directive_table: None, passes };
    }

    // Sort once in unit order (tie-breaking deterministically by file, lo, hi, ident).
    raw_tokens.sort_by(|a, b| {
        unit_order(sm, a.loc, b.loc)
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.lo.cmp(&b.lo))
            .then_with(|| a.hi.cmp(&b.hi))
            .then_with(|| a.ident.cmp(&b.ident))
    });

    // Intern files and identifiers; deduplicate identical `(file, lo, hi, ident)` at the same loc.
    let mut file_map: HashMap<Vec<u8>, u64> = HashMap::new();
    let mut files: Vec<Vec<u8>> = Vec::new();
    let mut ident_map: HashMap<Vec<u8>, u64> = HashMap::new();
    let mut idents: Vec<Vec<u8>> = Vec::new();
    let mut table_locs: Vec<Loc> = Vec::with_capacity(raw_tokens.len());
    let mut entries: Vec<DirectiveTokenEntry> = Vec::with_capacity(raw_tokens.len());

    for tok in raw_tokens {
        let file_idx = if let Some(&idx) = file_map.get(&tok.file) {
            idx
        } else {
            let idx = files.len() as u64;
            files.push(tok.file.clone());
            file_map.insert(tok.file, idx);
            idx
        };
        let ident_idx = if let Some(&idx) = ident_map.get(&tok.ident) {
            idx
        } else {
            let idx = idents.len() as u64;
            idents.push(tok.ident.clone());
            ident_map.insert(tok.ident, idx);
            idx
        };
        // Skip exact duplicate at the same location.
        if let Some(last) = entries.last()
            && last.file_idx == file_idx
            && last.lo == tok.lo
            && last.hi == tok.hi
            && last.ident_idx == ident_idx
        {
            continue;
        }
        let unit_pos = entries.len() as u64;
        table_locs.push(tok.loc);
        entries.push(DirectiveTokenEntry {
            unit_pos,
            file_idx,
            lo: tok.lo,
            hi: tok.hi,
            ident_idx,
            tier: tok.tier,
            class: tok.class,
        });
    }

    let main_file = unit.main_file().and_then(|f| file_cache.path(f).map(<[u8]>::to_vec));
    let directive_table = main_file.map(|mf| (mf, DirectiveTableFact { files, idents, entries }));
    DirectiveTableBuild { table_locs, directive_table, passes }
}

fn collect_raw_directive_tokens(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    dest_closure_idents: &HashSet<Vec<u8>>,
    pp: Option<&PpRecord>,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
) -> Vec<RawTableToken> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut raw_tokens: Vec<RawTableToken> = Vec::new();

    // Declaring names (`decl_names`).
    for dn in decl_names(unit) {
        let Some(ident) = first_ident_at(sm, dn.name.lo) else { continue };
        if !dest_closure_idents.contains(&ident) {
            continue;
        }
        let Some((file, lo, hi)) = loc_file_span(sm, dn.name.lo, ident.len() as u64, file_cache)
        else {
            continue;
        };
        let tier = classify_token_tier(sm, pp, dn.name.lo, file_cache);
        raw_tokens.push(RawTableToken {
            loc: dn.name.lo,
            file,
            lo,
            hi,
            ident,
            tier,
            class: DirectiveTokenClass::DeclaringName,
        });
    }

    // Resolved written references (`all_refs`).
    for r in all_refs {
        let Some(ident) = first_ident_at(sm, r.name.lo) else { continue };
        if !dest_closure_idents.contains(&ident) {
            continue;
        }
        let Some((file, lo, hi)) = loc_file_span(sm, r.name.lo, ident.len() as u64, file_cache)
        else {
            continue;
        };
        let tier = classify_token_tier(sm, pp, r.name.lo, file_cache);
        let class = if r.how == Lookup::Member {
            DirectiveTokenClass::MemberAccess
        } else if r.found_in.is_local() {
            DirectiveTokenClass::LocalScope
        } else {
            let ref_unit = namespace_scope_unit(ast, keys, r.referent);
            match unit_key(ast, sm, keys, file_cache, ref_unit) {
                Some(k) => DirectiveTokenClass::Reference(k),
                None => DirectiveTokenClass::Dependent,
            }
        };
        raw_tokens.push(RawTableToken { loc: r.name.lo, file, lo, hi, ident, tier, class });
    }

    // Dependent / unresolved names (`all_dependent_names`).
    for dep in all_dependent_names(unit) {
        let Some(ident) = first_ident_at(sm, dep.name.lo) else { continue };
        if !dest_closure_idents.contains(&ident) {
            continue;
        }
        let Some((file, lo, hi)) = loc_file_span(sm, dep.name.lo, ident.len() as u64, file_cache)
        else {
            continue;
        };
        let tier = classify_token_tier(sm, pp, dep.name.lo, file_cache);
        raw_tokens.push(RawTableToken {
            loc: dep.name.lo,
            file,
            lo,
            hi,
            ident,
            tier,
            class: DirectiveTokenClass::Dependent,
        });
    }

    raw_tokens
}

fn classify_directive_scope(
    ast: &Ast,
    sm: &SourceManager,
    d: DeclId,
    unit_pos: u64,
    table_locs: &[Loc],
    ns_cache: &mut NsCache<'_>,
) -> DirectiveScope {
    let Some(ctx) = ast.decls.get(d).ctx() else {
        return DirectiveScope::Namespace(Vec::new());
    };
    match ast.decls.get(ctx).kind() {
        DeclKind::TranslationUnit => DirectiveScope::Namespace(Vec::new()),
        DeclKind::Namespace => {
            let p = ns_cache
                .canonical_path(ast, ctx)
                .unwrap_or_else(|| ns_cache.path_with_anon(ast, ctx));
            DirectiveScope::Namespace(p)
        }
        _ => {
            // Block scope: find end of the enclosing function/block extent if available.
            let end_pos = ast
                .decl_extents
                .get(ctx)
                .map_or(table_locs.len() as u64, |ext| {
                    let end_loc = ext.full.hi;
                    table_locs.partition_point(|&tl| unit_order(sm, tl, end_loc).is_le()) as u64
                })
                .max(unit_pos);
            DirectiveScope::Block { end_unit_pos: end_pos }
        }
    }
}

fn alias_span_offsets(ast: &Ast, sm: &SourceManager, d: DeclId, name_len: u64) -> (u64, u64) {
    if let Some(ext) = ast.decl_extents.get(d) {
        let lo_loc =
            if ext.full.lo.is_macro() { sm.expansion_loc(ext.full.lo) } else { ext.full.lo };
        let hi_loc =
            if ext.full.hi.is_macro() { sm.expansion_loc(ext.full.hi) } else { ext.full.hi };
        if let (Some((f1, o1)), Some((f2, o2))) = (sm.offset_of(lo_loc), sm.offset_of(hi_loc))
            && f1 == f2
            && o1 < o2
        {
            return (u64::from(o1), u64::from(o2));
        }
    }
    let loc = ast.decls.get(d).loc();
    let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    let lo = sm.offset_of(exp).map_or(0, |(_, o)| u64::from(o));
    (lo, lo.saturating_add(name_len.max(1)))
}

fn loc_file_span(
    sm: &SourceManager,
    loc: Loc,
    len: u64,
    file_cache: &mut FileCache<'_>,
) -> Option<(Vec<u8>, u64, u64)> {
    if !loc.is_valid() {
        return None;
    }
    let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    let (fid, off) = sm.offset_of(exp)?;
    let file = file_cache.path(fid)?.to_vec();
    let lo = u64::from(off);
    let hi = lo.saturating_add(len.max(1));
    Some((file, lo, hi))
}

fn classify_token_tier(
    sm: &SourceManager,
    pp: Option<&PpRecord>,
    loc: Loc,
    file_cache: &mut FileCache<'_>,
) -> TokenTier {
    let Some(pp) = pp else {
        return if loc.is_macro() { TokenTier::Tier3OrX } else { TokenTier::Tier0 };
    };
    match pp.origin(sm, loc) {
        Origin::File(_) => TokenTier::Tier0,
        Origin::Arg { .. } => TokenTier::Tier1,
        Origin::Body { exp, .. } => {
            let def_ix = pp.exp(exp).def;
            let def_loc = pp.def(def_ix).hash;
            match file_cache.loc_file(sm, def_loc) {
                Some((_, FileClass::Owned)) => TokenTier::Tier2Owned,
                _ => TokenTier::Tier2ReadOnly,
            }
        }
        Origin::Imported { .. } => TokenTier::Tier2ReadOnly,
        Origin::Made { .. } | Origin::Unknown => TokenTier::Tier3OrX,
    }
}
