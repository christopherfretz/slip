//! The result of one run of a transform, kind `RSLT` (`spec/edits.md`
//! §8.5), with its residue (§8.4). Work package WP-061.
//!
//! Plain data. Which state a result has is the trusted base's to decide
//! (conclude, `slip_verify`); the format checks only the invariants §8.5
//! lists (`spec/landed/edits/WP-061.md`).
//!
//! [`Spellings`] here is a result's summary of the obligations over the
//! run (`spec/verify.md` §10.3), not the shard section
//! `slip_model::spellings::Spellings` (§10.4).

use crate::Digest;
use crate::edits::KeyId;
pub use crate::relaxed::UnwitnessedPattern;

/// The scheme of the result this crate reads and writes (§8.5).
pub const SCHEME: u64 = 1;

/// What a residue entry is (§8.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Dependent = 0,
    NotCompiled = 1,
    NotPlanned = 2,
    Mention = 3,
}

/// Bit flags on [`Residue::reasons`] for a `Category::Dependent` entry
/// (`spec/edits.md` §8.4, `spec/landed/edits/WP-154.md` §5.6). Bits above 1
/// are 0, and non-zero bits are allowed only for `Category::Dependent`.
pub mod residue_reasons {
    /// Some observer read the token and did not instantiate it.
    pub const NOT_INSTANTIATED: u64 = 1;
    /// Some observer read the token in an outcome-only state (or left the site
    /// outcome-only).
    pub const OUTCOME_ONLY: u64 = 2;
    /// Every bit that may be set.
    pub const ALL: u64 = NOT_INSTANTIATED | OUTCOME_ONLY;
}

/// Text that spells the old name and that no observer accounted for (§8.4).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Residue {
    pub category: Category,
    /// A canonical real path.
    pub file: Vec<u8>,
    pub lo: u64,
    pub hi: u64,
    /// 1-based.
    pub line: u64,
    /// 1-based, in bytes.
    pub column: u64,
    /// [`residue_reasons`]: 0 for categories other than `Dependent` and in
    /// version 2 containers (WP-154).
    pub reasons: u64,
}

impl Residue {
    /// Whether the entry is only a label (§8.4, §8.5): a mention, or a
    /// dependent token no observer instantiates and none vouches
    /// (`not_instantiated` alone, WP-294). A label is listed; it does not
    /// stop `--write` or `--patch`, and alone it leaves the exit status 0.
    /// A `not_instantiated` entry still makes the state
    /// `verified_with_residue`; a mention does not.
    pub fn is_label(&self) -> bool {
        self.category == Category::Mention
            || (self.category == Category::Dependent
                && self.reasons == residue_reasons::NOT_INSTANTIATED)
    }
}

/// The counts of the run (§8.5): the seven states of `spec/verify.md` §7
/// and the four of the map phase.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Tally {
    pub selected: u64,
    pub unparsed: u64,
    pub failed_runs: u64,
    pub error_reports: u64,
    pub verified: u64,
    pub unchanged: u64,
    pub mismatch: u64,
    pub not_parsed: u64,
    pub unverifiable: u64,
    pub never_parsed: u64,
    pub failed: u64,
    /// Of `mismatch`, the observers accepted by outcome (`spec/verify.md`
    /// §7.4, WP-284): 0 unless the state is `VerifiedByOutcome`, and
    /// written in version 5 only.
    pub by_outcome: u64,
}

/// Why a run is not accepted by outcome (`spec/verify.md` §7.4, WP-284):
/// the closed list of run-wide reasons, in code order. A result stores
/// them in version 5, and a by-outcome permission needs none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RunReason {
    /// No observer is in an accepted tier.
    NoObserver = 0,
    /// The run selected fewer observers than the plan has.
    Partial = 1,
    /// A stale pair (§9.2).
    Stale = 2,
    /// A spelling obligation did not pass (§10.3).
    Spelling = 3,
    /// A kept key is held by an unfit entity, or by none (§9.2).
    KeptRejected = 4,
    /// The ownership fold has a conflict or an unkeyable entry (§9.6).
    OwnershipConflict = 5,
    /// An observer's ownership is pending (§9.3, section 44).
    OwnershipPending = 6,
    /// The closed-world premise is needed and does not hold (§1.1).
    PatternPremiseIncomplete = 7,
    /// An unwitnessed pattern site the closed world does not waive (§9.3).
    PatternResidue = 8,
    /// A selected observer has no allowed map verdict.
    Unparsed = 9,
}

/// What a [`Limit`] is (`spec/verify.md` §7.4, §9.3; WP-290): the closed
/// list, in code order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LimitKind {
    /// An observer's shard has section 44 (`ownership_pending`) and the
    /// declaration has no namespace rule: a read-only file skipped a group
    /// that holds an inclusion, which another configuration may enter.
    OpenConfiguration = 0,
}

/// What a run reports and does not check (`spec/verify.md` §7.4, §9.3;
/// WP-290): never a state, a verdict or a run reason. A result stores
/// them in version 6.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Limit {
    pub kind: LimitKind,
    pub observer: Digest,
    /// The observer's section 44: its causes and the opener.
    pub pending: crate::ownership::Pending,
}

/// The verify phase's verdict (`spec/verify.md` §7, §9.3). The one type:
/// `slip_verify::run` re-exports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RunVerdict {
    Verified = 0,
    NotVerified = 1,
    Incomplete = 2,
}

/// An observer that still declares a rule's entity under its old name, or
/// (a namespace rule) reaches a kept key through the rule
/// (`spec/verify.md` §9.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Stale {
    /// Index of the rule in the declared changes.
    pub rule: u64,
    pub observer: Digest,
    pub direct: u64,
    /// 0 for a rule not of kind `namespace` (WP-111).
    pub kept_via: u64,
}

/// Why a spelling obligation failed (§8.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Why {
    DenotesOther = 0,
    Unseen = 1,
}

/// A failed spelling obligation (§8.5, `spec/verify.md` §10.3).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FailedSpelling {
    /// Its index in the overlay's `spellings`.
    pub obligation: u64,
    pub why: Why,
    pub observers: u64,
    /// Absent for `unseen`.
    pub first: Option<Digest>,
    pub found: Option<KeyId>,
    pub name: String,
}

/// The spelling obligations over the run (`spec/verify.md` §10.3).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Spellings {
    pub obligations: u64,
    /// `passed + failed.len() == obligations`.
    pub passed: u64,
    /// Strictly ascending by `obligation`.
    pub failed: Vec<FailedSpelling>,
}

/// The folded counts for one declared token (`spec/edits.md` §8.5,
/// `spec/landed/edits/WP-154.md` §5.5, §5.6).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TokenSummary {
    /// Index into `Declared.tokens`.
    pub token: u64,
    /// Observers that read the token.
    pub read: u64,
    /// Observers in which every entry is vouched.
    pub vouched: u64,
    /// Observers in which every entry is vouched or covered and at least one is covered.
    pub covered: u64,
    /// Observers with an uncovered `not_instantiated` entry.
    pub not_instantiated: u64,
    /// Observers with an uncovered `outcome_only` entry.
    pub outcome_only: u64,
    /// Reason text of the first outcome-only observer in plan order; empty iff `outcome_only == 0`.
    pub reason: String,
}

/// A failed row of a declared token, folded across observers (§5.5, §5.6).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FailedTokenRow {
    /// Index into `Declared.tokens`.
    pub token: u64,
    pub spec: Option<KeyId>,
    pub spec_name: String,
    pub found: Option<KeyId>,
    pub name: String,
    /// Observers in which this row failed; at least 1.
    pub observers: u64,
    /// The first observer in plan order in which this row failed.
    pub first: Digest,
}

/// The folded dependent-token records over the run (§5.5, §5.6).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Tokens {
    /// Strictly ascending by `token`.
    pub tokens: Vec<TokenSummary>,
    /// Strictly ascending by `(token, spec, spec_name, found, name)`.
    pub failed: Vec<FailedTokenRow>,
}

impl Tokens {
    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty() && self.failed.is_empty()
    }
}

/// The state of a result (§8.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Verified = 0,
    VerifiedWithResidue = 1,
    NotVerified = 2,
    Incomplete = 3,
    Refused = 4,
    /// Every observer is accepted strictly or by outcome, and some by
    /// outcome (`spec/verify.md` §7.4, WP-284); written in version 5.
    VerifiedByOutcome = 5,
}

/// A selected map observer without a comparison. The first error is the
/// original Outcome message including its location, if supplied by Kiln.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UnparsedObserver {
    pub observer: Digest,
    pub main: Vec<u8>,
    pub diagnostic: String,
    /// Why it has no usable allowance. Absent: it has one.
    pub withheld: Option<Withheld>,
}

impl UnparsedObserver {
    /// Whether its allowance is usable (`spec/verify.md` §7.4).
    pub fn allowed(&self) -> bool {
        self.withheld.is_none()
    }
}

/// Why an unparsed observer has no usable allowance (`spec/verify.md` §7.4).
/// The first that applies, in the order of that section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Withheld {
    /// No option names its main.
    NotNamed = 0,
    /// Named, but its map worker gave no parse at all.
    MapFailed = 1,
    /// The image is a tree, whose edits cannot be enumerated.
    TreeImage = 2,
    /// Its main is a changed file, by path or by identity.
    MainEdited = 3,
    /// Its main or a changed file has no identity.
    NoIdentity = 4,
    /// A changed file is not covered by the compared readers.
    UncoveredEdit = 5,
}

/// The result of one run of a transform (§8.5). `Result` in the spec.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TransformResult {
    /// [`SCHEME`].
    pub scheme: u64,
    pub plan: Digest,
    pub round: u64,
    /// The request id.
    pub transform: Digest,
    /// The edit set id.
    pub edits: Digest,
    /// Content id of the `DECL` container; absent iff `state` is `Refused`.
    pub declared: Option<Digest>,
    /// Absent iff `state` is `Refused`.
    pub overlay: Option<Digest>,
    pub state: State,
    /// The run selected fewer observers than the plan has.
    pub partial: bool,
    /// True when an exact allowance was supplied and covers every missing map verdict.
    pub allow_unparsed: bool,
    /// Map failures in plan order, present since RSLT version 7.
    pub unparsed_observers: Vec<UnparsedObserver>,
    /// Explicitly allowed main paths that did parse, sorted and unique.
    pub allowance_unused: Vec<Vec<u8>>,
    /// Edited files opened only by observers without a map verdict.
    pub unverified_by_unparsed: Vec<Vec<u8>>,
    /// Absent if the verify phase did not run or did not finish.
    pub verdict: Option<RunVerdict>,
    pub tally: Tally,
    /// Strictly ascending by `(rule, observer)`.
    pub agreement: Vec<Stale>,
    /// Strictly ascending.
    pub unused: Vec<u64>,
    pub spellings: Spellings,
    /// Strictly ascending by `(file, lo)`.
    pub residue: Vec<Residue>,
    /// `Declared.changed`; strictly ascending.
    pub exempt: Vec<KeyId>,
    /// Folded dependent-token results (WP-154); written in version 3 when
    /// non-empty or when any residue carries a non-zero `reasons`.
    pub tokens: Tokens,
    /// Folded unwitnessed pattern sites (`spec/verify.md` §9.3, WP-189);
    /// strictly ascending by `(key, index, file, name)`; written in version 4
    /// when non-empty.
    pub unwitnessed_patterns: Vec<UnwitnessedPattern>,
    /// The run-wide reasons the run is not accepted by outcome
    /// (`spec/verify.md` §7.4, WP-284); strictly ascending; written in
    /// version 5, and empty in a result of a lower version.
    pub run_reasons: Vec<RunReason>,
    /// The run's limits (`spec/verify.md` §7.4, §9.3; WP-290); strictly
    /// ascending by `(kind, observer)`; written in version 6 when not
    /// empty, and empty in a result of a lower version.
    pub limits: Vec<Limit>,
}
