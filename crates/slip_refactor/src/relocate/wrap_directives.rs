//! File cuts enclosing a complete conditional chain or inclusion directive.

use slip_kiln::Unit;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::pp::{CondKind, PpRecord};
use slip_kiln::kiln::source::{FileId, Loc, Span};
use slip_kiln::openings::{PlacementAssumptions, PlacementReason};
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

/// Result of certifying both cut corners around a directive span.
pub(super) enum CutCheck {
    /// Both corners were admitted in `opening`.
    Admitted(Span, PlacementAssumptions),
    /// Both corners lie at top-level of `opening`, and Kiln refused at least
    /// one corner with a placement hazard. Callers keep the envelope or
    /// surface the refusal rather than dropping it silently.
    Refused(Span, PlacementReason),
    /// The directive is not a top-level cut boundary of `opening`.
    NotBoundary,
}

enum Corner {
    Admitted(u32, PlacementAssumptions),
    Refused(u32, PlacementReason),
    NotBoundary,
}

fn is_placement_hazard(reason: &PlacementReason) -> bool {
    matches!(
        reason,
        PlacementReason::ConditionalArmChangesScope { .. }
            | PlacementReason::ConditionalEntry { .. }
            | PlacementReason::SystemIncludesUserText
            | PlacementReason::UnknownText
            | PlacementReason::MultipleInstances
            | PlacementReason::OutsideIncludeGuard
            | PlacementReason::NoRecord
    )
}

/// The nearest checked corners around the recorded directive lines. Kiln
/// decides if the position is still on a directive, a member or skipped text.
pub(super) fn checked_cuts(
    unit: &Unit<'_>,
    file: FileId,
    opening: DeclId,
    directive: Span,
    purpose: CutPurpose,
) -> CutCheck {
    let sm = unit.sm();
    let (Some((first_file, first)), Some((last_file, last))) =
        (sm.offset_of(directive.lo), sm.offset_of(directive.hi))
    else {
        return CutCheck::NotBoundary;
    };
    if first_file != file || last_file != file || first >= last {
        return CutCheck::NotBoundary;
    }
    let Some((base, end)) = sm.entry_bounds(directive.lo) else {
        return CutCheck::NotBoundary;
    };
    if directive.hi > end {
        return CutCheck::NotBoundary;
    }
    let query = |off| {
        if base.with_offset(off) > end {
            return None;
        }
        Some(match purpose {
            CutPurpose::Fact => unit.fact_placement_at(file, off),
            CutPurpose::Edit => unit.placement_admissible_with_evidence(file, off),
        })
    };
    let check_corner = |primary: Option<u32>, fallback: Option<u32>| {
        let Some(primary) = primary else {
            return Corner::NotBoundary;
        };
        let Some(first_res) = query(primary) else {
            return Corner::NotBoundary;
        };
        let (off, res) = match first_res {
            Err(PlacementReason::InsideDirective) => {
                let Some(fb) = fallback else {
                    return Corner::NotBoundary;
                };
                let Some(res) = query(fb) else {
                    return Corner::NotBoundary;
                };
                (fb, res)
            }
            res => (primary, res),
        };
        match res {
            Ok(ev) if ev.placement.opening == opening => Corner::Admitted(off, ev.assumptions),
            Err(why) if is_placement_hazard(&why) => Corner::Refused(off, why),
            Ok(_) | Err(_) => Corner::NotBoundary,
        }
    };
    let lo = check_corner(Some(first), first.checked_sub(1));
    // Bind after the final directive token, across the line ending.
    let hi = check_corner(last.checked_add(1), last.checked_add(2));
    match (lo, hi) {
        (Corner::Admitted(lo, mut assumptions), Corner::Admitted(hi, trailing)) => {
            assumptions.insert(trailing);
            CutCheck::Admitted(Span::new(base.with_offset(lo), base.with_offset(hi)), assumptions)
        }
        (Corner::Admitted(lo, _), Corner::Refused(hi, why))
        | (Corner::Refused(lo, why), Corner::Admitted(hi, _) | Corner::Refused(hi, _)) => {
            CutCheck::Refused(Span::new(base.with_offset(lo), base.with_offset(hi)), why)
        }
        _ => CutCheck::NotBoundary,
    }
}
