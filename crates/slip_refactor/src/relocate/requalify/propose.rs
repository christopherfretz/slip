//! What the requalifier writes for a written name from P0's outcome
//! (`spec/migrate.md` §11.4; design 195-K §2.5 and §2.6, J0).
//!
//! **P0 is frozen (RQ-3).** This module reads the outcome WP-253's walk gave
//! the name's anchor ([`Row::proposal`]) and the shape of the name (written
//! qualified or not); it reads no scope, directive, hiding or overload. A case
//! P0 gets wrong is the judge's (K3), never a rule here.
//!
//! Under [`Judge::Deferred`] (J0) each edit is written at a fixed rung: rung 1
//! for a qualified name, rung 3 for an unqualified one, and the plan is
//! uncertified: clang 19 and `slip verify` judge the applied image.

use slip_kiln::kiln::ast::written_refs::QualLink;
use slip_model::edits::Reason;

use super::rows::{Proposal, Row, RowClass};
use super::spell::Rung;

/// Who judges the plan (195-K §2.6). K3 adds the in-map judge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Judge {
    /// J0: nothing in map; clang 19 and `slip verify` judge the applied image.
    /// Every plan is uncertified (`m4.rq.uncertified`).
    Deferred,
}

/// What the writer does at a written name's claim site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Decision {
    /// A `keep` vote: the name stays as written.
    Keep,
    /// A `replace` at this rung (spelled by [`super::spell`]).
    Edit(Rung),
    /// A `refuse` with this reason and §11.9's pins.
    Refuse(Reason),
    /// Nothing: the row is not a name's anchor, or proposes nothing.
    Nothing,
}

/// The decision for a class D or N name's anchor row with a claim site
/// (RQ-5: only these are ever edited). `qualified`: the name was written with
/// a qualifier (an entry link, or `::`).
pub(super) fn decide(row: &Row, qualified: bool) -> Decision {
    debug_assert!(matches!(row.class, RowClass::D | RowClass::N));
    match row.proposal {
        Proposal::Keep | Proposal::None => Decision::Keep,
        Proposal::Reroot => Decision::Edit(Rung::Reroot),
        Proposal::Spell { .. } if qualified => Decision::Edit(Rung::Written),
        Proposal::Spell { .. } => Decision::Edit(Rung::Full),
        Proposal::Unseen => Decision::Refuse(Reason::RouteUnseen),
        Proposal::Split => Decision::Refuse(Reason::FoundSplit),
        // WP-248 FR3: no one namespace holds the found declarations; the view is
        // undefined and no order of the set picks one (Kiln §18.12.3).
        Proposal::ViewSplit => Decision::Refuse(Reason::ViewSplit),
        Proposal::Prefix | Proposal::Tail => Decision::Nothing,
    }
}

/// Whether the name whose leader link is `link` was written qualified.
pub(super) fn qualified(link: QualLink) -> bool {
    matches!(link, QualLink::Entry(_) | QualLink::Global)
}

/// Whether P0 proposes an edit (the X and T arms refuse these).
pub(super) fn proposes_edit(proposal: Proposal) -> bool {
    matches!(proposal, Proposal::Spell { .. } | Proposal::Reroot)
}
