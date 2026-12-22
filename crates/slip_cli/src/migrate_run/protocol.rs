//! Whole-image search. Only a passing, judged image replaces the control.
//! Content ids belong to the caller. They must be stable across projections,
//! proposal order and judgments (in particular, never use an element number).

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[path = "protocol/search.rs"]
mod search;
pub use search::run;
#[path = "protocol/ledger.rs"]
mod ledger;
pub use ledger::{Decision, Ledger};
#[path = "protocol/report.rs"]
pub(super) mod report;
pub use report::report;

pub type Digest = [u8; 32];
pub type UnitId = BTreeSet<Delta>;
type Files = BTreeMap<Vec<u8>, Digest>;
type Readers = BTreeSet<Digest>;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Delta {
    Step { site: Digest, write: Digest },
    Insert { kind: &'static str, anchor: Digest, text: Digest },
    Withdraw { target: Box<Delta> },
}

/// A set of deltas tried together. Requesters map each reader to the rows
/// asking for this unit. A duplicate request adds rows, never a second edit.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Unit {
    pub deltas: UnitId,
    pub requesters: BTreeMap<Digest, BTreeSet<Digest>>,
}

impl Unit {
    pub fn new(deltas: impl IntoIterator<Item = Delta>) -> Self {
        Self { deltas: deltas.into_iter().collect(), ..Self::default() }
    }

    pub fn one(delta: Delta) -> Self {
        Self::new([delta])
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ImageId {
    pub plan: Digest,
    pub overlay: Digest,
    pub declared: Digest,
}

/// Inputs are exactly the files opened in this image, in the same byte path
/// representation as `Driver::files`. Missing verdicts count as rejection.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Reader {
    pub accepted: bool,
    pub rows: BTreeSet<Digest>,
    pub untargeted: BTreeSet<Digest>,
    pub inputs: Rc<BTreeSet<Vec<u8>>>,
}

#[derive(Debug)]
pub struct Judgment<E> {
    pub evidence: E,
    pub readers: BTreeMap<Digest, Reader>,
}

#[derive(Debug)]
pub struct Control<I, E> {
    pub image: I,
    pub id: ImageId,
    pub judgment: Rc<Judgment<E>>,
    /// Forward-search membership. Terminal file withdrawal can replace parts
    /// of the image and does not claim to preserve this set of deltas.
    pub accepted: BTreeSet<UnitId>,
}

impl<I, E> Control<I, E> {
    pub fn rejected(&self) -> Readers {
        self.judgment.readers.iter().filter_map(|(&id, r)| (!r.accepted).then_some(id)).collect()
    }
}

/// A repeat is confined to one reader. Reconciliation requires matching
/// whole-image evidence for the same declaration. A reader-only result
/// cannot by itself replace the cached judgment.
#[derive(Debug)]
pub enum Retry<E> {
    Rejected,
    Disagreed,
    Reconciled { reader: Reader, evidence: E },
}

/// The caller supplies the real image builder and judge. Project must not
/// change the control, even on failure. All forward images use the same
/// plan and base files, without file creation, pins or key-adding repairs.
/// Files is a sparse map of *actual bytes* by digest, omitting files identical
/// to base. The same base path must have the same underlying bytes throughout.
/// The driver must not retain references to cached judgments. Use None for
/// an unavailable projection, Err for an infrastructure failure.
pub trait Driver {
    type Image;
    type Evidence;
    type Error;

    fn identity(&self, image: &Self::Image) -> ImageId;
    fn files<'a>(&self, image: &'a Self::Image) -> &'a Files;
    fn judge(&mut self, image: &Self::Image) -> Result<Judgment<Self::Evidence>, Self::Error>;
    /// Import discovery may repeat a comparison with a corrected declared
    /// set. Only the returned declared digest is taken. Cache entries use
    /// that digest exclusively. Subsequent projections must use the known
    /// declaration in `identity` to avoid repeating discovery.
    fn judged_id(&self, original: ImageId, _judgment: &Judgment<Self::Evidence>) -> ImageId {
        original
    }
    /// Aggregate obligations can block publication even when every reader
    /// is accepted. Such a block is never charged to individual readers.
    fn gate(&self, judgment: &Judgment<Self::Evidence>) -> bool;
    /// Re-run this one reader without mutating the cached judgment.
    fn retry(
        &mut self,
        image: &Self::Image,
        reader: Digest,
        judgment: &Judgment<Self::Evidence>,
    ) -> Result<Retry<Self::Evidence>, Self::Error>;
    /// Ask only the current control and ledger for next steps and soft repairs.
    fn propose(
        &mut self,
        control: &Control<Self::Image, Self::Evidence>,
        ledger: &Ledger,
    ) -> Result<Vec<Unit>, Self::Error>;
    // WP-556 measurement only. Snapshot the real coalesced proposals before a trial.
    fn checkpoint_offers(
        &self,
        _control: &Control<Self::Image, Self::Evidence>,
        _ledger: &Ledger,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn project(
        &mut self,
        control: &Control<Self::Image, Self::Evidence>,
        units: &[Unit],
    ) -> Result<Option<Self::Image>, Self::Error>;
    /// Return only the additional repairs for a useful but refuted unit.
    /// These rows have been proved on the isolated unit, never on the control.
    fn compound(
        &mut self,
        _control: &Control<Self::Image, Self::Evidence>,
        _unit: &Unit,
        _regression: &BTreeMap<Digest, Reader>,
    ) -> Result<Option<Unit>, Self::Error> {
        Ok(None)
    }
    /// Only named imports or namespace anchors from measured request rows.
    fn site_retreat(&mut self, _control: &Control<Self::Image, Self::Evidence>) -> Vec<Unit> {
        vec![]
    }
    /// Project all selected retreat units afresh from the forward control.
    /// Empty readers means a site-only projection.
    fn retreat(
        &mut self,
        control: &Control<Self::Image, Self::Evidence>,
        sites: &[Unit],
        readers: &Readers,
    ) -> Result<Option<Self::Image>, Self::Error>;
    fn keep_retreat(&mut self) {}
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stop {
    Published,
    Rejected,
    RegressionWithoutDifference,
    ReaderRetryDisagreed,
    GateRejected,
    BudgetExhausted,
}

impl Stop {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Published => "published",
            Self::Rejected => "rejected",
            Self::RegressionWithoutDifference => "regression_without_difference",
            Self::ReaderRetryDisagreed => "reader_retry_disagreed",
            Self::GateRejected => "gate_rejected",
            Self::BudgetExhausted => "budget_exhausted",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    First,
    Generation,
    Trial,
    Pass,
    Charge,
    Bisect,
    Retreat,
    Publish,
    Stopped,
}

#[derive(Debug, Default)]
pub struct Trial {
    pub control: Option<ImageId>,
    pub split: Option<[BTreeSet<UnitId>; 2]>,
    pub units: BTreeSet<UnitId>,
    pub image: Option<ImageId>,
    pub declined: Option<&'static str>,
    pub reused: bool,
    pub regressed: Readers,
    pub improved: Readers,
    pub changed: Readers,
    pub suspects: BTreeMap<Digest, BTreeSet<UnitId>>,
    pub exact: BTreeMap<Digest, UnitId>,
}

#[derive(Debug, Default)]
pub struct Generation {
    pub control: Option<ImageId>,
    pub accepted: BTreeSet<UnitId>,
    pub proposed: Vec<Unit>,
    pub trials: Vec<Trial>,
    pub judgments: u64,
    pub rejected: Readers,
    pub untargeted: u64,
}

#[derive(Debug)]
pub struct RetreatTrial {
    pub stage: &'static str,
    pub sites: Vec<Unit>,
    pub files: Readers,
    pub control: ImageId,
    pub image: Option<ImageId>,
    pub before: Readers,
    pub after: Readers,
    pub decision: &'static str,
}

/// Keep the result of the joint file withdrawal even when it cannot replace the control.
#[derive(Debug)]
pub struct WithdrawalTrial {
    pub control: ImageId,
    pub image: ImageId,
    pub before: Readers,
    pub after: Readers,
}

/// Published means the final judgment accepted every reader and passed the
/// ordinary publication gate on that same image. On error or stopped
/// search never publish. The cache drops on return, leaving the control's
/// judgment uniquely owned.
#[derive(Debug)]
pub struct Outcome<I, E> {
    pub control: Option<Control<I, E>>,
    pub ledger: Ledger,
    pub generations: Vec<Generation>,
    pub judgments: u64,
    pub reuses: u64,
    pub reader_retries: u64,
    pub states: Vec<State>,
    pub stop: Stop,
    pub forward_stop: &'static str,
    pub failure_readers: Readers,
    pub withdrawal_trial: Option<WithdrawalTrial>,
    pub retreat_trials: Vec<RetreatTrial>,
}

#[cfg(test)]
#[path = "protocol/tests.rs"]
mod tests;
