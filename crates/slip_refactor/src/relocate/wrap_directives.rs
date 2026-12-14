//! File cuts enclosing a complete conditional chain or inclusion directive.

use slip_kiln::Unit;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::pp::{CondKind, PpRecord};
use slip_kiln::kiln::source::{FileId, Loc, Span};
use slip_kiln::openings::PlacementAssumptions;
use slip_model::migrate::BarrierKind;

#[derive(Clone, Copy)]
pub(super) struct DirectiveWrap {
    pub(super) kind: BarrierKind,
    pub(super) directive: Span,
    pub(super) last_hash: Loc,
}

#[derive(Clone, Copy)]
pub(super) enum CutPurpose {
    Fact,
    Edit,
}

pub(super) fn directives(pp: &PpRecord) -> impl Iterator<Item = DirectiveWrap> + '_ {
    let chains = pp.conds().iter().filter_map(|last| {
        if last.kind() != CondKind::Endif {
            return None;
        }
        let first = pp.cond(last.opener()?);
        if first.is_unterminated() {
            return None;
        }
        Some(DirectiveWrap {
            kind: BarrierKind::ConditionalEnvelope,
            directive: Span::new(first.hash, last.end),
            last_hash: last.hash,
        })
    });
    let includes = pp.incs().iter().filter(|inc| inc.source.is_file()).map(|inc| DirectiveWrap {
        kind: BarrierKind::IncludeEnvelope,
        directive: inc.directive(),
        last_hash: inc.hash,
    });
    chains.chain(includes)
}

/// The nearest checked corners around the recorded directive lines. Kiln
/// decides if the position is still on a directive, a member or skipped text.
pub(super) fn checked_cuts(
    unit: &Unit<'_>,
    file: FileId,
    opening: DeclId,
    directive: Span,
    purpose: CutPurpose,
) -> Option<(Span, PlacementAssumptions)> {
    let sm = unit.sm();
    let ((first_file, first), (last_file, last)) =
        (sm.offset_of(directive.lo)?, sm.offset_of(directive.hi)?);
    if first_file != file || last_file != file || first >= last {
        return None;
    }
    let (base, end) = sm.entry_bounds(directive.lo)?;
    if directive.hi > end {
        return None;
    }
    let certify = |off| {
        if base.with_offset(off) > end {
            return None;
        }
        let evidence = match purpose {
            CutPurpose::Fact => unit.fact_placement_at(file, off),
            CutPurpose::Edit => unit.placement_admissible_with_evidence(file, off),
        }
        .ok()?;
        (evidence.placement.opening == opening).then_some((off, evidence.assumptions))
    };
    let (lo, mut assumptions) =
        [Some(first), first.checked_sub(1)].into_iter().flatten().find_map(certify)?;
    // Bind after the final directive token, across the line ending.
    let (hi, trailing) =
        [last.checked_add(1), last.checked_add(2)].into_iter().flatten().find_map(certify)?;
    assumptions.insert(trailing);
    Some((Span::new(base.with_offset(lo), base.with_offset(hi)), assumptions))
}
