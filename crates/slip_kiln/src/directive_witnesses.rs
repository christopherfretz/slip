//! Kiln's using-directive witness reasons as Slip records them (WP-255).
//!
//! Kiln answers which lookups of a unit found a moved declaration through a
//! using-directive, or why it cannot say exactly (`spec/ast.md` §18.16.7 in
//! Kiln). Slip keeps the reasons of an inexact answer by their contract
//! names; it never reasons about lookup itself.

use std::collections::BTreeSet;

use slip_model::migrate::DirectiveWitnessGap;

use crate::kiln::directive_witnesses::{DirectiveWitnessUnknown, UsingDirectiveWitnesses};

/// The reason of one of Kiln's gaps, as Slip records it.
#[must_use]
pub fn gap_reason(reason: DirectiveWitnessUnknown) -> DirectiveWitnessGap {
    match reason {
        DirectiveWitnessUnknown::NotUsingDirective => DirectiveWitnessGap::NotUsingDirective,
        DirectiveWitnessUnknown::NotRecorded => DirectiveWitnessGap::NotRecorded,
        DirectiveWitnessUnknown::UnrecordedSource => DirectiveWitnessGap::UnrecordedSource,
        DirectiveWitnessUnknown::IncompleteRoutes => DirectiveWitnessGap::IncompleteRoutes,
        DirectiveWitnessUnknown::FailClosedPath => DirectiveWitnessGap::FailClosedPath,
        DirectiveWitnessUnknown::NoRouteEvidence(_) => DirectiveWitnessGap::NoRouteEvidence,
        DirectiveWitnessUnknown::DependentName => DirectiveWitnessGap::DependentName,
        DirectiveWitnessUnknown::UnresolvedName => DirectiveWitnessGap::UnresolvedName,
        DirectiveWitnessUnknown::Unkeyable(_) => DirectiveWitnessGap::Unkeyable,
        DirectiveWitnessUnknown::ImplicitLookup => DirectiveWitnessGap::ImplicitLookup,
        DirectiveWitnessUnknown::UnrecordedCandidates => DirectiveWitnessGap::UnrecordedCandidates,
    }
}

/// The reasons of an inexact answer, ascending and unique; empty for an exact
/// one.
#[must_use]
pub fn gap_reasons(answer: &UsingDirectiveWitnesses) -> Vec<DirectiveWitnessGap> {
    match answer {
        UsingDirectiveWitnesses::Exact(_) => Vec::new(),
        UsingDirectiveWitnesses::Unknown(gaps) => {
            let set: BTreeSet<DirectiveWitnessGap> =
                gaps.iter().map(|g| gap_reason(g.reason)).collect();
            set.into_iter().collect()
        }
    }
}
