//! Namespace block members raw fact writer (`FACT_KIND_MEMBERS`, M1–M3).
//!
//! Records, per owned file, every namespace opening under `--from`: its byte
//! bounds, its member units keyed by their enclosing namespace-scope unit
//! (`09` §2, MF1) in source order with file byte ranges, directives and
//! `#include`s at member level (bucketed by `FileId` in one O(N) pass, MF2),
//! and whether a skipped conditional group lies at member level (`WP-175`
//! decision 3).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::pp::{CondIx, CondOutcome, DefSource, PpRecord};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager, Span};
use slip_model::Digest;
use slip_model::migrate::{
    BarrierKind, MemberBarrier, MemberUnit, MembersFact, MigrateRule, NamespaceOpening,
};

use super::{FileCache, NsCache, is_synthetic_or_invalid, namespace_scope_unit};

/// One bucketed conditional directive record in a file.
struct CondRecord {
    lo: u64,
    hi: u64,
    is_skipped: bool,
    skipped_span: Option<(u64, u64)>,
}

/// Pre-bucketed, offset-sorted preprocessor records for a single `FileId` (MF2).
#[derive(Default)]
struct FilePpRecords {
    /// Conditional directives sorted by `(lo, hi)`.
    conds: Vec<CondRecord>,
    /// `(lo, hi)` of file `#include` directives sorted by `(lo, hi)`.
    incs: Vec<(u64, u64)>,
    /// `lo` offsets of file `#define` and `#undef` directives sorted ascending.
    defs_undefs: Vec<u64>,
}

/// Candidate namespace opening discovered in Pass 1 before querying bucketed PP records.
struct OpeningCandidate {
    decl: DeclId,
    file: FileId,
    file_path: Vec<u8>,
    ns_path: Vec<Vec<u8>>,
    is_inline: bool,
    in_included_root: bool,
    open_offset: u64,
    body_lo: u64,
    body_hi: u64,
    close_offset: u64,
}

#[allow(
    clippy::too_many_lines,
    reason = "collects namespace openings, buckets PP records once per file, and builds MembersFact"
)]
pub(super) fn collect(
    unit: &Unit<'_>,
    _rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, MembersFact> {
    let ast = unit.ast();
    let sm = unit.sm();

    // Pass 1: find all owned namespace openings under `--from` (including nested unnamed
    // namespaces, W3) and their `FileId`s.
    let mut candidates: Vec<OpeningCandidate> = Vec::new();
    let mut candidate_files: HashMap<DeclId, FileId> = HashMap::new();
    let mut opening_files: HashSet<FileId> = HashSet::new();

    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != DeclKind::Namespace || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        if !ns_cache.under_from(ast, d) {
            continue;
        }
        let ns_path = ns_cache.path_with_anon(ast, d);
        if ns_path.is_empty() {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let Some((file, open_offset, close_offset)) = file_span_offsets(sm, ext.full) else {
            continue;
        };
        if !file_cache.is_owned(file) {
            continue;
        }
        // W2: a nested namespace opening written wholly by a single macro invocation
        // (e.g. `DECL_IN_A(sfn)` expanding to `namespace a { void sfn(); }`) is NOT an
        // independent opening; Pass 3 of its enclosing opening records all of its units
        // at the invocation's file range as one macro-expanded member.
        let whole_macro_invocation = ext.full.lo.is_macro()
            && ext.full.hi.is_macro()
            && sm.expansion_loc(ext.full.lo) == sm.expansion_loc(ext.full.hi);
        let nested_in_same_file_ns = ast.decls.lexical_ctx(d).is_some_and(|p| {
            ast.decls.get(p).kind() == DeclKind::Namespace
                && ns_cache.under_from(ast, p)
                && ast
                    .decl_extents
                    .get(p)
                    .and_then(|pe| file_span_offsets(sm, pe.full))
                    .is_some_and(|(pf, _, _)| pf == file)
        });
        if whole_macro_invocation && nested_in_same_file_ns {
            continue;
        }
        let Some((body_file, brace_lo, brace_hi)) = file_span_offsets(sm, ext.body) else {
            continue;
        };
        if body_file != file || brace_hi <= brace_lo {
            continue;
        }
        let Some(file_path) = file_cache.path(file).map(<[u8]>::to_vec) else { continue };

        let text = sm.text(file).as_bytes();
        let body_lo = if (brace_lo as usize) < text.len() && text[brace_lo as usize] == b'{' {
            brace_lo + 1
        } else {
            brace_lo
        };
        let body_hi = if brace_hi > 0
            && (brace_hi as usize) <= text.len()
            && text[brace_hi as usize - 1] == b'}'
        {
            brace_hi - 1
        } else {
            brace_hi
        };
        if !(open_offset <= body_lo && body_lo <= body_hi && body_hi <= close_offset) {
            continue;
        }

        // N2: check whether any enclosing lexical namespace under `--from` lies in a
        // different file (i.e. this file was `#include`d inside the root opening).
        let mut in_included_root = false;
        let mut lex = ast.decls.lexical_ctx(d);
        for _ in 0..64 {
            let Some(parent) = lex else { break };
            if ast.decls.get(parent).kind() != DeclKind::Namespace
                || !ns_cache.under_from(ast, parent)
            {
                break;
            }
            if let Some((pf, _)) = loc_offset(sm, ast.decls.get(parent).loc())
                && pf != file
            {
                in_included_root = true;
                break;
            }
            lex = ast.decls.lexical_ctx(parent);
        }

        let is_inline = ast.decls.namespace(d).is_some_and(NamespaceData::is_inline);
        opening_files.insert(file);
        candidate_files.insert(d, file);
        candidates.push(OpeningCandidate {
            decl: d,
            file,
            file_path,
            ns_path,
            is_inline,
            in_included_root,
            open_offset,
            body_lo,
            body_hi,
            close_offset,
        });
    }

    if candidates.is_empty() {
        return BTreeMap::new();
    }

    // Pass 2 (MF2): bucket PpRecord entries by `FileId` in ONE O(N) pass, keeping ONLY
    // files that actually contain owned namespace openings under `--from`.
    let pp_by_file: HashMap<FileId, FilePpRecords> =
        unit.pp_record().map(|pp| bucket_pp_records(sm, pp, &opening_files)).unwrap_or_default();

    // Pass 3: collect direct member units (plus `#include`d units, W1, and whole-macro
    // nested openings, W2) and binary-search bucketed PP records per opening.
    let mut by_file: BTreeMap<Vec<u8>, BTreeMap<u64, NamespaceOpening>> = BTreeMap::new();

    for cand in candidates {
        let d = cand.decl;
        let file = cand.file;
        let body_lo = cand.body_lo;
        let body_hi = cand.body_hi;
        let file_incs: &[(u64, u64)] = pp_by_file.get(&file).map_or(&[], |p| p.incs.as_slice());

        let mut members_set: BTreeSet<MemberUnit> = BTreeSet::new();
        let mut barriers_set: BTreeSet<MemberBarrier> = BTreeSet::new();
        let mut member_spans: Vec<(u64, u64)> = Vec::new();

        for m in ast.decls.members(d) {
            if is_synthetic_or_invalid(ast, m) {
                continue;
            }
            let mk = ast.decls.get(m).kind();
            if mk == DeclKind::Namespace {
                if candidate_files.get(&m) == Some(&file) {
                    // Nested namespace opening has its own NamespaceOpening record in this file
                    // (counted by offset containment during fold, B1/W3).
                    if let Some(m_ext) = ast.decl_extents.get(m)
                        && let Some((mf, mlo, mhi)) = file_span_offsets(sm, m_ext.full)
                        && mf == file
                        && body_lo <= mlo
                        && mhi <= body_hi
                    {
                        member_spans.push((mlo, mhi));
                    }
                    continue;
                }
                // W1: nested namespace opening coming from an `#include`d file -> record all
                // units declared inside it at the `#include` directive's range in `file`.
                let m_loc = ast.decls.get(m).loc();
                if let Some((mf, _)) = loc_offset(sm, m_loc)
                    && mf != file
                {
                    if let Some((ilo, ihi)) =
                        include_span_in_file(sm, file, body_lo, body_hi, file_incs, m_loc)
                    {
                        let mut sub_keys = Vec::new();
                        collect_subtree_units(ast, keys, m, &mut sub_keys);
                        for key in sub_keys {
                            members_set.insert(MemberUnit { lo: ilo, hi: ihi, key });
                        }
                    }
                    continue;
                }
                // W2: nested namespace opening written wholly by a macro invocation in `file`
                // -> record all units inside it at the invocation's file range as one member.
                if let Some(m_ext) = ast.decl_extents.get(m)
                    && let Some((mf, mlo, mhi)) = file_span_offsets(sm, m_ext.full)
                    && mf == file
                    && body_lo <= mlo
                    && mlo < mhi
                    && mhi <= body_hi
                {
                    member_spans.push((mlo, mhi));
                    let mut sub_keys = Vec::new();
                    collect_subtree_units(ast, keys, m, &mut sub_keys);
                    for key in sub_keys {
                        members_set.insert(MemberUnit { lo: mlo, hi: mhi, key });
                    }
                    if m_ext.full.lo.is_macro() || m_ext.full.hi.is_macro() {
                        barriers_set.insert(MemberBarrier {
                            lo: mlo,
                            hi: mhi,
                            kind: BarrierKind::MacroExpansion,
                        });
                    }
                }
                continue;
            }
            for m_ext in ast.decl_extents.rows_of(m) {
                let is_macro = m_ext.full.lo.is_macro() || m_ext.full.hi.is_macro();
                let Some((mf, mlo, mhi)) = file_span_offsets(sm, m_ext.full) else { continue };
                if mf != file {
                    // W1: member declared in an `#include`d file -> record its unit at the
                    // `#include` line's range in `file`.
                    if let Some((ilo, ihi)) =
                        include_span_in_file(sm, file, body_lo, body_hi, file_incs, m_ext.full.lo)
                    {
                        let unit_ent = namespace_scope_unit(ast, keys, m);
                        if let Ok(key) = keys.key_id(unit_ent) {
                            members_set.insert(MemberUnit { lo: ilo, hi: ihi, key });
                        }
                    }
                    continue;
                }
                if !(body_lo <= mlo && mlo < mhi && mhi <= body_hi) {
                    continue;
                }
                member_spans.push((mlo, mhi));

                // MF1 / W4: key each member by its enclosing namespace-scope unit (`09` §2),
                // mapping class-template instantiations to their primary template.
                let unit_ent = namespace_scope_unit(ast, keys, m);
                if let Ok(key) = keys.key_id(unit_ent) {
                    members_set.insert(MemberUnit { lo: mlo, hi: mhi, key });
                    if is_macro {
                        barriers_set.insert(MemberBarrier {
                            lo: mlo,
                            hi: mhi,
                            kind: BarrierKind::MacroExpansion,
                        });
                    }
                } else {
                    let bkind = if is_macro {
                        BarrierKind::MacroExpansion
                    } else {
                        BarrierKind::Unrecognised
                    };
                    barriers_set.insert(MemberBarrier { lo: mlo, hi: mhi, kind: bkind });
                }
            }
        }

        // Collapse member spans into sorted non-contained intervals for O(log M) containment tests.
        let merged_members = merge_non_contained_spans(member_spans);

        let mut has_skipped_group = false;
        if let Some(file_pp) = pp_by_file.get(&file) {
            // Conditionals inside `[body_lo, body_hi]` via binary search.
            let c_start = file_pp.conds.partition_point(|c| c.lo < body_lo);
            for c in &file_pp.conds[c_start..] {
                if c.lo > body_hi {
                    break;
                }
                if c.hi <= body_hi && !strictly_inside_sorted(&merged_members, c.lo, c.hi) {
                    barriers_set.insert(MemberBarrier {
                        lo: c.lo,
                        hi: c.hi,
                        kind: BarrierKind::Directive,
                    });
                    if c.is_skipped {
                        has_skipped_group = true;
                        if let Some((glo, ghi)) = c.skipped_span {
                            let lo = glo.max(body_lo).min(body_hi);
                            let hi = ghi.max(lo).min(body_hi);
                            barriers_set.insert(MemberBarrier {
                                lo,
                                hi,
                                kind: BarrierKind::SkippedGroup,
                            });
                        }
                    }
                }
            }

            // `#include` directives inside `[body_lo, body_hi]` via binary search.
            let i_start = file_pp.incs.partition_point(|&(lo, _)| lo < body_lo);
            for &(ilo, ihi) in &file_pp.incs[i_start..] {
                if ilo > body_hi {
                    break;
                }
                if ihi <= body_hi && !strictly_inside_sorted(&merged_members, ilo, ihi) {
                    barriers_set.insert(MemberBarrier {
                        lo: ilo,
                        hi: ihi,
                        kind: BarrierKind::Include,
                    });
                }
            }

            // `#define` and `#undef` directives inside `[body_lo, body_hi)` via binary search.
            let d_start = file_pp.defs_undefs.partition_point(|&lo| lo < body_lo);
            for &dlo in &file_pp.defs_undefs[d_start..] {
                if dlo >= body_hi {
                    break;
                }
                if !strictly_inside_sorted(&merged_members, dlo, dlo) {
                    barriers_set.insert(MemberBarrier {
                        lo: dlo,
                        hi: dlo,
                        kind: BarrierKind::Directive,
                    });
                }
            }
        }

        let opening = NamespaceOpening {
            namespace_path: cand.ns_path,
            is_inline: cand.is_inline,
            open_offset: cand.open_offset,
            body_lo,
            body_hi,
            close_offset: cand.close_offset,
            members: members_set.into_iter().collect(),
            barriers: barriers_set.into_iter().collect(),
            has_skipped_group,
            in_included_root: cand.in_included_root,
        };
        // N1: for C++17 nested form (`namespace legacy::a::b {`), multiple `Namespace` decls
        // share `open_offset`; deterministically retain the innermost one (longest path).
        let file_openings = by_file.entry(cand.file_path).or_default();
        match file_openings.get(&cand.open_offset) {
            Some(prev) if prev.namespace_path.len() > opening.namespace_path.len() => {}
            _ => {
                file_openings.insert(cand.open_offset, opening);
            }
        }
    }

    let mut out = BTreeMap::new();
    for (file, openings) in by_file {
        if !openings.is_empty() {
            out.insert(file, MembersFact { openings: openings.into_values().collect() });
        }
    }
    out
}

/// Buckets all preprocessor records in `pp` by `FileId` in one O(N) pass,
/// retaining only files in `wanted_files`, then sorts each bucket by offset.
fn bucket_pp_records(
    sm: &SourceManager,
    pp: &PpRecord,
    wanted_files: &HashSet<FileId>,
) -> HashMap<FileId, FilePpRecords> {
    let mut by_file: HashMap<FileId, FilePpRecords> = HashMap::with_capacity(wanted_files.len());

    for (idx, cond) in pp.conds().iter().enumerate() {
        if let Some((cf, clo, chi)) = directive_offsets(sm, cond.hash, cond.end)
            && wanted_files.contains(&cf)
        {
            let is_skipped =
                matches!(cond.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated);
            let skipped_span = if is_skipped {
                pp.group(sm, CondIx::from_index(idx)).and_then(|gspan| {
                    file_span_offsets_allow_empty(sm, gspan)
                        .and_then(|(gf, glo, ghi)| (gf == cf).then_some((glo, ghi)))
                })
            } else {
                None
            };
            by_file.entry(cf).or_default().conds.push(CondRecord {
                lo: clo,
                hi: chi,
                is_skipped,
                skipped_span,
            });
        }
    }

    for inc in pp.incs() {
        if inc.source != DefSource::File {
            continue;
        }
        if let Some((inf, ilo, ihi)) = directive_offsets(sm, inc.hash, inc.end)
            && wanted_files.contains(&inf)
        {
            by_file.entry(inf).or_default().incs.push((ilo, ihi));
        }
    }

    for def in pp.defs() {
        if def.source != DefSource::File {
            continue;
        }
        if let Some((df, dlo)) = loc_offset(sm, def.hash)
            && wanted_files.contains(&df)
        {
            by_file.entry(df).or_default().defs_undefs.push(dlo);
        }
    }

    for undef in pp.undefs() {
        if undef.source != DefSource::File {
            continue;
        }
        if let Some((uf, ulo)) = loc_offset(sm, undef.hash)
            && wanted_files.contains(&uf)
        {
            by_file.entry(uf).or_default().defs_undefs.push(ulo);
        }
    }

    for bucket in by_file.values_mut() {
        bucket.conds.sort_unstable_by_key(|c| (c.lo, c.hi));
        bucket.incs.sort_unstable();
        bucket.defs_undefs.sort_unstable();
        bucket.defs_undefs.dedup();
    }
    by_file
}

/// Sorts spans by `(lo asc, hi desc)` and drops any span contained inside a
/// previous span, so both `lo` and `hi` are strictly increasing.
fn merge_non_contained_spans(mut spans: Vec<(u64, u64)>) -> Vec<(u64, u64)> {
    spans.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
    let mut out: Vec<(u64, u64)> = Vec::with_capacity(spans.len());
    for (lo, hi) in spans {
        if let Some(&(_, last_hi)) = out.last()
            && hi <= last_hi
        {
            continue;
        }
        out.push((lo, hi));
    }
    out
}

/// O(log M) test for whether `(lo, hi)` lies strictly inside some span
/// `(mlo, mhi)` (`mlo < lo && hi < mhi`) in a list built by
/// [`merge_non_contained_spans`].
fn strictly_inside_sorted(spans: &[(u64, u64)], lo: u64, hi: u64) -> bool {
    let idx = spans.partition_point(|&(mlo, _)| mlo < lo);
    idx > 0 && hi < spans[idx - 1].1
}

/// Climbs `sm.include_loc` from `loc` until reaching `target_file`, then returns
/// the `(ilo, ihi)` byte range of the `#include` directive inside `[body_lo, body_hi]`
/// that pulled `loc` in (W1).
fn include_span_in_file(
    sm: &SourceManager,
    target_file: FileId,
    body_lo: u64,
    body_hi: u64,
    file_incs: &[(u64, u64)],
    loc: Loc,
) -> Option<(u64, u64)> {
    if file_incs.is_empty() || !loc.is_valid() {
        return None;
    }
    let mut cur = sm.expansion_loc(loc);
    for _ in 0..64 {
        let inc = sm.include_loc(cur);
        if !inc.is_valid() {
            return None;
        }
        let inc_exp = sm.expansion_loc(inc);
        let (inc_file, inc_off) = sm.offset_of(inc_exp)?;
        if inc_file == target_file {
            let off = u64::from(inc_off);
            let idx = file_incs.partition_point(|&(ilo, _)| ilo <= off);
            if idx > 0 {
                let (ilo, ihi) = file_incs[idx - 1];
                if off <= ihi && body_lo <= ilo && ilo < ihi && ihi <= body_hi {
                    return Some((ilo, ihi));
                }
            }
            return None;
        }
        cur = inc_exp;
    }
    None
}

/// Recursively collects the namespace-scope unit keys of all declarations inside
/// namespace (or transparent linkage-spec) `container` (W1 & W2).
fn collect_subtree_units(ast: &Ast, keys: &mut Keys<'_>, container: DeclId, out: &mut Vec<Digest>) {
    let mut stack = vec![container];
    while let Some(cur) = stack.pop() {
        for m in ast.decls.members(cur) {
            if is_synthetic_or_invalid(ast, m) {
                continue;
            }
            match ast.decls.get(m).kind() {
                DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export => {
                    stack.push(m);
                }
                _ => {
                    let unit_ent = namespace_scope_unit(ast, keys, m);
                    if let Ok(key) = keys.key_id(unit_ent) {
                        out.push(key);
                    }
                }
            }
        }
    }
}

fn loc_offset(sm: &SourceManager, loc: Loc) -> Option<(FileId, u64)> {
    if !loc.is_valid() {
        return None;
    }
    let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    let (file, off) = sm.offset_of(exp)?;
    Some((file, u64::from(off)))
}

fn directive_offsets(sm: &SourceManager, hash: Loc, end: Loc) -> Option<(FileId, u64, u64)> {
    let (f1, lo) = loc_offset(sm, hash)?;
    let (f2, hi) = loc_offset(sm, end)?;
    (f1 == f2 && lo <= hi).then_some((f1, lo, hi))
}

fn file_span_offsets(sm: &SourceManager, span: Span) -> Option<(FileId, u64, u64)> {
    if !span.lo.is_valid() || !span.hi.is_valid() {
        return None;
    }
    if let Some((f, lo, hi)) = sm.editable_file_range(span)
        && lo < hi
    {
        return Some((f, u64::from(lo), u64::from(hi)));
    }
    let lo_loc = if span.lo.is_macro() { sm.expansion_span(span.lo).lo } else { span.lo };
    let hi_loc = if span.hi.is_macro() { sm.expansion_span(span.hi).hi } else { span.hi };
    let (f1, lo) = sm.offset_of(lo_loc)?;
    let (f2, hi) = sm.offset_of(hi_loc)?;
    (f1 == f2 && lo < hi).then_some((f1, u64::from(lo), u64::from(hi)))
}

fn file_span_offsets_allow_empty(sm: &SourceManager, span: Span) -> Option<(FileId, u64, u64)> {
    if !span.lo.is_valid() || !span.hi.is_valid() {
        return None;
    }
    let (f1, lo) = loc_offset(sm, span.lo)?;
    let (f2, hi) = loc_offset(sm, span.hi)?;
    (f1 == f2 && lo <= hi).then_some((f1, lo, hi))
}
