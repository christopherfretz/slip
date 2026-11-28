//! Namespace block members raw fact writer (`FACT_KIND_MEMBERS`, M1–M3).
//!
//! Records, per owned file, every namespace opening under `--from`: its byte
//! bounds, its member units in source order with file byte ranges, directives
//! and `#include`s at member level, and whether a skipped conditional group
//! lies at member level (`WP-175` decision 3).

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::pp::{CondIx, CondOutcome, DefSource};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager, Span};
use slip_model::migrate::{
    BarrierKind, MemberBarrier, MemberUnit, MembersFact, MigrateRule, NamespaceOpening,
};
use slip_model::transform::{Ownership, is_file_path};

use super::{enclosing_namespace_path, is_synthetic_or_invalid};

#[allow(
    clippy::too_many_lines,
    reason = "collects namespace openings, members and preprocessor barriers in one pass"
)]
pub(super) fn collect(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> BTreeMap<Vec<u8>, MembersFact> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut by_file: BTreeMap<Vec<u8>, BTreeMap<u64, NamespaceOpening>> = BTreeMap::new();

    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != DeclKind::Namespace || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let Some(ns_path) = enclosing_namespace_path(ast, d) else { continue };
        if !ns_path.starts_with(&rule.from) {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let Some((file, open_offset, close_offset)) = file_span_offsets(sm, ext.full) else {
            continue;
        };
        let Some((body_file, brace_lo, brace_hi)) = file_span_offsets(sm, ext.body) else {
            continue;
        };
        if body_file != file || brace_hi <= brace_lo {
            continue;
        }
        let file_path = subject_path(file);
        if !is_file_path(&file_path) || !ownership.is_owned(&file_path) {
            continue;
        }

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

        let is_inline = ast.decls.namespace(d).is_some_and(NamespaceData::is_inline);

        // Collect direct member units and macro/unrecognised barriers.
        let mut members_set: BTreeSet<MemberUnit> = BTreeSet::new();
        let mut barriers_set: BTreeSet<MemberBarrier> = BTreeSet::new();
        let mut member_spans: Vec<(u64, u64)> = Vec::new();

        for m in ast.decls.members(d) {
            if is_synthetic_or_invalid(ast, m) {
                continue;
            }
            let mk = ast.decls.get(m).kind();
            if mk == DeclKind::Namespace {
                // Nested namespace opening has its own NamespaceOpening record.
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
            let Some(m_ext) = member_extent(ast, m) else { continue };
            let is_macro = m_ext.full.lo.is_macro() || m_ext.full.hi.is_macro();
            let Some((mf, mlo, mhi)) = file_span_offsets(sm, m_ext.full) else { continue };
            if mf != file || !(body_lo <= mlo && mlo < mhi && mhi <= body_hi) {
                continue;
            }
            member_spans.push((mlo, mhi));

            let e = keys.entity(m);
            if let Ok(key) = keys.key_id(e) {
                members_set.insert(MemberUnit { lo: mlo, hi: mhi, key });
            } else {
                let bkind =
                    if is_macro { BarrierKind::MacroExpansion } else { BarrierKind::Unrecognised };
                barriers_set.insert(MemberBarrier { lo: mlo, hi: mhi, kind: bkind });
            }
        }

        // Collect member-level preprocessor directives, includes and skipped groups.
        let mut has_skipped_group = false;
        if let Some(pp) = unit.pp_record() {
            let strictly_inside_member =
                |lo: u64, hi: u64| member_spans.iter().any(|&(mlo, mhi)| mlo < lo && hi < mhi);

            for (idx, cond) in pp.conds().iter().enumerate() {
                if let Some((cf, clo, chi)) = directive_offsets(sm, cond.hash, cond.end)
                    && cf == file
                    && body_lo <= clo
                    && chi <= body_hi
                    && !strictly_inside_member(clo, chi)
                {
                    barriers_set.insert(MemberBarrier {
                        lo: clo,
                        hi: chi,
                        kind: BarrierKind::Directive,
                    });
                    if matches!(cond.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated) {
                        has_skipped_group = true;
                        if let Some(gspan) = pp.group(sm, CondIx::from_index(idx))
                            && let Some((gf, glo, ghi)) = file_span_offsets_allow_empty(sm, gspan)
                            && gf == file
                        {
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

            for inc in pp.incs() {
                if inc.source != DefSource::File {
                    continue;
                }
                if let Some((inf, ilo, ihi)) = directive_offsets(sm, inc.hash, inc.end)
                    && inf == file
                    && body_lo <= ilo
                    && ihi <= body_hi
                    && !strictly_inside_member(ilo, ihi)
                {
                    barriers_set.insert(MemberBarrier {
                        lo: ilo,
                        hi: ihi,
                        kind: BarrierKind::Include,
                    });
                }
            }

            for def in pp.defs() {
                if def.source != DefSource::File {
                    continue;
                }
                if let Some((df, dlo)) = loc_offset(sm, def.hash)
                    && df == file
                    && body_lo <= dlo
                    && dlo < body_hi
                    && !strictly_inside_member(dlo, dlo)
                {
                    barriers_set.insert(MemberBarrier {
                        lo: dlo,
                        hi: dlo,
                        kind: BarrierKind::Directive,
                    });
                }
            }

            for undef in pp.undefs() {
                if undef.source != DefSource::File {
                    continue;
                }
                if let Some((uf, ulo)) = loc_offset(sm, undef.hash)
                    && uf == file
                    && body_lo <= ulo
                    && ulo < body_hi
                    && !strictly_inside_member(ulo, ulo)
                {
                    barriers_set.insert(MemberBarrier {
                        lo: ulo,
                        hi: ulo,
                        kind: BarrierKind::Directive,
                    });
                }
            }
        }

        let opening = NamespaceOpening {
            namespace_path: ns_path,
            is_inline,
            open_offset,
            body_lo,
            body_hi,
            close_offset,
            members: members_set.into_iter().collect(),
            barriers: barriers_set.into_iter().collect(),
            has_skipped_group,
        };
        by_file.entry(file_path).or_default().insert(open_offset, opening);
    }

    let mut out = BTreeMap::new();
    for (file, openings) in by_file {
        if !openings.is_empty() {
            out.insert(file, MembersFact { openings: openings.into_values().collect() });
        }
    }
    out
}

fn member_extent(ast: &Ast, m: DeclId) -> Option<&slip_kiln::kiln::ast::decl_extents::DeclExtent> {
    ast.decl_extents.get(m).or_else(|| {
        ast.template_info(m).and_then(|info| info.pattern).and_then(|pat| ast.decl_extents.get(pat))
    })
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
    let (f1, lo) = loc_offset(sm, span.lo)?;
    let (f2, hi) = loc_offset(sm, span.hi)?;
    (f1 == f2 && lo < hi).then_some((f1, lo, hi))
}

fn file_span_offsets_allow_empty(sm: &SourceManager, span: Span) -> Option<(FileId, u64, u64)> {
    if !span.lo.is_valid() || !span.hi.is_valid() {
        return None;
    }
    let (f1, lo) = loc_offset(sm, span.lo)?;
    let (f2, hi) = loc_offset(sm, span.hi)?;
    (f1 == f2 && lo <= hi).then_some((f1, lo, hi))
}
