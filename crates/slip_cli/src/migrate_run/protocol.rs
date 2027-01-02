//! Whole-image search, the forward stage (`spec/landed/migrate/WP-583.md`).
//!
//! The control is the last image that was kept: one in which no reader got worse, or, with
//! [`Driver::ends_when_worse`], one of several steps by which more readers gained than got
//! worse. So a reader that an earlier control accepted can be rejected in a later one. A reader
//! got worse when the control accepted it and the trial rejects it. A reader that
//! stays rejected with other rows is only `changed`, since a step may fix one
//! error and uncover the next. In the trial of a withdrawal a row that comes
//! back counts as worse. What is published does not rest on that rule: the
//! search publishes its control only if it stops as [`Stop::Published`], and
//! then a whole judgment of exactly that image accepted every reader and the
//! driver's gate. This stage never pins and never withdraws a file.
//!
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
mod report;
pub use report::{report, unit_id};

pub type Digest = [u8; 32];
pub type UnitId = BTreeSet<Delta>;
pub type Files = BTreeMap<Vec<u8>, Digest>;
pub type Readers = BTreeSet<Digest>;

/// The search ends after this many generations in a row without a judgment.
/// A driver can answer a declined unit with the next one of its ladder, so
/// one such generation is no reason to stop.
pub const ROUNDS_WITHOUT_JUDGMENT: u64 = 8;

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
    /// The deltas are one choice. A refutation is of this set, and each delta may
    /// come back in another one. Otherwise it is of every delta.
    pub whole: bool,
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

/// One command's verdict. Inputs are exactly the files opened in this image,
/// in the same byte path representation as `Driver::files`. Missing verdicts
/// count as rejection.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Reader {
    pub accepted: bool,
    /// Rejected, but for rows alone over which the end of the search can accept it. A trial
    /// that leaves a reader so made it no worse. It still holds the image back.
    pub overruled: bool,
    /// Rejected because nothing answered for it, and for no other reason. What it reads is
    /// neither confirmed nor refuted by this judgment (`spec/landed/migrate/WP-1072.md`).
    pub lost: bool,
    pub rows: BTreeSet<Digest>,
    pub untargeted: BTreeSet<Digest>,
    pub inputs: Rc<BTreeSet<Vec<u8>>>,
}

impl Reader {
    /// Whether nothing is left for a step to cure.
    pub fn holds(&self) -> bool {
        self.accepted || self.overruled
    }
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
    /// The units whose trials passed, without the parts that a later unit
    /// replaced or withdrew. Their steps and inserts are those that the image
    /// has and the first image had not.
    pub accepted: BTreeSet<UnitId>,
}

impl<I, E> Control<I, E> {
    pub fn rejected(&self) -> Readers {
        self.judgment.readers.iter().filter_map(|(&id, r)| (!r.accepted).then_some(id)).collect()
    }
}

/// A repeat is confined to one reader. Reconciliation requires matching
/// whole-image evidence for the same declaration. The search may go on from a
/// reconciled image, but never publishes it: its whole judgment rejected a
/// reader.
#[derive(Debug)]
pub enum Retry<E> {
    Rejected,
    Disagreed,
    Reconciled { reader: Reader, evidence: E },
}

/// What gets the images of [`Driver::project_each`]: the driver, the number of the
/// unit, and its image if it has one.
pub type Each<'a, D, Image> = &'a mut dyn FnMut(&D, usize, Option<Image>);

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
    /// The image was judged whole and is the control now. It is not judged again, nor is
    /// one reader of it, so what only a judgment reads of it can go.
    fn settled(&mut self, _image: &mut Self::Image) {}
    /// Judge the image whole: answer for every reader, not only for those the
    /// last change can reach. A listed reader without an answer is rejected,
    /// and so is a trial that an unlisted reader rejects.
    fn judge(&mut self, image: &Self::Image) -> Result<Judgment<Self::Evidence>, Self::Error>;
    /// Import discovery may repeat a comparison with a corrected declared
    /// set. Only the returned declared digest is taken. Cache entries use
    /// that digest exclusively. Subsequent projections must use the known
    /// declaration in `identity` to avoid repeating discovery. If discovery
    /// ends on an identity judged before, the fresh answer must equal the
    /// answer of record or the search ends unpublished. That is the earlier
    /// judgment as corrected by any one-reader check.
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
    /// Whether the search goes back to the control that it had before it accepted a
    /// choice ([`Unit::whole`]), and does not try these units. That control was judged,
    /// so this spends nothing.
    fn goes_back(&self, _control: &Control<Self::Image, Self::Evidence>, _batch: &[Unit]) -> bool {
        false
    }
    /// Units of a failed trial that its image refutes by themselves. They are refuted
    /// at once and the rest is tried again. With none, the trial is split to find them.
    fn refutes(&self, _trial: &Judgment<Self::Evidence>, _batch: &[Unit]) -> BTreeSet<UnitId> {
        BTreeSet::new()
    }
    /// Whether a trial of several units that makes a reader worse is kept or thrown away as it
    /// is, unless [`Driver::refutes`] names one of them. Then no unit is projected alone and
    /// nothing is split. If more readers gained than got worse, its image is the next control and
    /// the search goes on (`spec/landed/migrate/WP-1157.md`). Otherwise the search ends on the
    /// image before (`spec/landed/migrate/WP-1110.md`).
    fn ends_when_worse(&self) -> bool {
        false
    }
    /// This trial made readers worse, more gained by it, and its image is the control now.
    fn kept_worse(&mut self, _trial: &Trial) {}
    /// Ask only the current control and ledger for next steps and soft repairs.
    fn propose(
        &mut self,
        control: &Control<Self::Image, Self::Evidence>,
        ledger: &Ledger,
    ) -> Result<Vec<Unit>, Self::Error>;
    /// Apply these units, in order, to the control's image and change nothing
    /// else. The deltas of one unit apply in the order of the set. A step
    /// takes the place of the accepted step at its site. A withdrawal removes
    /// its target alone. The other parts of the unit that brought the replaced
    /// step or the target stay in the image, and so they stay in
    /// `Control::accepted`.
    fn project(
        &mut self,
        control: &Control<Self::Image, Self::Evidence>,
        units: &[Unit],
    ) -> Result<Option<Self::Image>, Self::Error>;
    /// [`Driver::project`] for each of `units` alone. `each` gets the number of the unit
    /// and its image, in the order of `units`, and no image has to live longer. A driver
    /// that does this at once gives the same images and the same first error (WP-1048).
    fn project_each(
        &mut self,
        control: &Control<Self::Image, Self::Evidence>,
        units: &[Unit],
        each: Each<'_, Self, Self::Image>,
    ) -> Result<(), Self::Error> {
        for (n, unit) in units.iter().enumerate() {
            let image = self.project(control, std::slice::from_ref(unit))?;
            each(self, n, image);
        }
        Ok(())
    }
    /// Return only the additional repairs for a useful but refuted unit. The
    /// two are then tried as one unit, also on an unchanged control. This is
    /// the one way back for a refuted unit before a file of its readers
    /// changed.
    /// If the control moved since the trial, this is asked only if every
    /// harmed and every helped reader still sees the bytes of that trial.
    /// These rows have been proved on the isolated unit, never on the control.
    fn compound(
        &mut self,
        _control: &Control<Self::Image, Self::Evidence>,
        _unit: &Unit,
        _regression: &BTreeMap<Digest, Reader>,
    ) -> Result<Option<Unit>, Self::Error> {
        Ok(None)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stop {
    Published,
    Rejected,
    RegressionWithoutDifference,
    ReaderRetryDisagreed,
    GateRejected,
    BudgetExhausted,
    /// [`Driver::ends_when_worse`]: no more readers gained by the last trial than got worse. The
    /// control is the image before it.
    ReadersWorse,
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
            Self::ReadersWorse => "readers_worse",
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
    /// Rejected before and after, with other rows. No regression. In the
    /// trial of a withdrawal a reader that got a row back is in `regressed`.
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

/// Published means a whole judgment of the control accepted every reader and
/// passed the ordinary publication gate. On an error or any other stop never
/// publish, though `control` is present. `forward_stop` says why the search
/// ended: `nothing_to_propose`, `budget`, `rounds_without_judgment`
/// ([`ROUNDS_WITHOUT_JUDGMENT`]), `judgments_disagreed` or a stop's own name.
/// The cache drops on return, leaving the control's judgment uniquely owned.
#[derive(Debug)]
pub struct Outcome<I, E> {
    /// The last control, published or not. None if the budget was zero,
    /// since then not even the first image was judged.
    pub control: Option<Control<I, E>>,
    pub ledger: Ledger,
    pub generations: Vec<Generation>,
    pub judgments: u64,
    pub reuses: u64,
    pub reader_retries: u64,
    pub states: Vec<State>,
    pub stop: Stop,
    pub forward_stop: &'static str,
    /// Empty if published, and the whole set if the budget was zero. Else the
    /// readers that a whole judgment of the control rejects, also if a check
    /// reconciled them later, those whose two answers for one identity differ
    /// and the one whose single check ended the search.
    pub failure_readers: Readers,
}

#[cfg(test)]
#[path = "protocol/adversary.rs"]
mod adversary;
#[cfg(test)]
#[path = "protocol/model.rs"]
mod model;
#[cfg(test)]
#[path = "protocol/tests.rs"]
mod tests;
