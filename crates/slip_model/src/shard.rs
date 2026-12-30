//! The shard: one observer's output for one phase (`spec/model.md` §8).
//!
//! Plain data. The binary and JSON forms are implemented in `formats`
//! (work package WP-006).

use crate::agreement::{Binding, ExistingUse, RebuiltUse, RuleUse, Surplus};
use crate::digests::Digests;
use crate::edits::{Edits, PinEntry};
use crate::migrate::{Consulted, Facts};
use crate::names::Names;
use crate::owned_lists::OwnedLists;
use crate::relaxed::Accepted;
use crate::spellings::Spellings;
use crate::token_homes::TokenHomes;
use crate::token_use::TokenUse;
use crate::verdict::Verdict;
use crate::watched::WatchedRows;
use crate::{Digest, FileRef};

/// A parallel phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Map = 1,
    Verify = 2,
}

/// How an observer's work ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    /// The front end finished with no error.
    Ok = 0,
    /// The front end reported errors.
    Diagnosed = 1,
    /// The front end refused the command line.
    Rejected = 2,
    /// The worker could not produce a result; written by the coordinator.
    Failed = 3,
}

/// Status and diagnostic totals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub status: Status,
    /// Diagnostics of severity error or fatal.
    pub errors: u64,
    pub warnings: u64,
    /// Empty for `Ok`; otherwise the first error, at most 4096 bytes.
    pub message: String,
}

/// One error's physical caret in the same parse's `Shard::inputs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiagnosticPoint {
    pub input: usize,
    pub offset: u32,
}

/// A physical error caret and the declaration candidates Kiln attached to
/// an ambiguous lookup. Empty candidates provide only the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationDiagnostic {
    pub primary: DiagnosticPoint,
    pub candidates: Vec<DiagnosticPoint>,
}

/// A deterministic quantity, named `word.word` in lower-case ASCII.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Counter {
    pub name: String,
    pub value: u64,
}

/// A shard (`spec/model.md` §8). Deterministic content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shard {
    pub observer: Digest,
    pub phase: Phase,
    pub round: u64,
    pub outcome: Outcome,
    /// Every file the front end read, sorted by path; absent when unknown or failed.
    pub inputs: Option<Vec<FileRef>>,
    /// Sorted by name.
    pub counters: Vec<Counter>,
    /// The semantic digest (`spec/digest.md` §11); only for status `Ok`.
    pub digests: Option<Digests>,
    /// The verdict of a verify shard (`spec/verify.md` §6); only for phase
    /// `Verify`, status `Ok` and with `digests`.
    pub verdict: Option<Verdict>,
    /// Section 17: what a transform's run over this observer produced
    /// (`spec/edits.md` §4); only for phase `Map` and status `Ok`.
    pub edits: Option<Edits>,
    /// Section 24: what a verify shard was made with (`spec/verify.md`
    /// §9.1); only for phase `Verify` and a status other than `Failed`.
    pub binding: Option<Binding>,
    /// Section 29 (25 is retired, WP-111): how the walk used each rule (`spec/verify.md` §9.1);
    /// only for phase `Verify` and status `Ok`.
    pub rule_use: Option<RuleUse>,
    /// Section 26: the spelled-entity checks (`spec/verify.md` §10.4); only
    /// for phase `Verify` and status `Ok`.
    pub spellings: Option<Spellings>,
    /// Section 27: the names digests (`spec/model.md` §8.7), and in a
    /// verify shard the notes (`spec/verify.md` §4.4); present exactly
    /// when `digests` is.
    pub names: Option<Names>,
    /// Section 28: the negative inputs (`spec/model.md` §8.6), each place
    /// the map parse looked for a file and found none, as a path, sorted
    /// and unique; only for phase `Map` and with `inputs`. Absent: the
    /// parse that wrote the shard did not record them.
    pub negatives: Option<Vec<Vec<u8>>>,
    /// Section 31: where the map parse's found lookups led, and which of
    /// its inputs were one file (`spec/model.md` §8.8, work package
    /// WP-135); only for phase `Map` and with `inputs`. Absent: the parse
    /// that wrote the shard did not record them.
    pub found: Option<Found>,
    /// Section 33: what the walk said of the run's `rebuilt` entries and
    /// the files that cut an include chain (`spec/verify.md` §9.1, work
    /// package WP-118); only for phase `Verify` and status `Ok`, and
    /// absent when it would be empty.
    pub rebuilt_use: Option<RebuiltUse>,
    /// Section 23: per namespace rule, how many owned whole-namespace
    /// references in this observer name a namespace with a surplus part
    /// (`spec/verify.md` §8, §9.1; WP-143); only for phase `Verify` and
    /// status `Ok`, and absent when empty.
    pub surplus: Option<Vec<Surplus>>,
    /// Section 34: which entries of `Declared.existing` and
    /// `Declared.existing_local` some entity of the walk matched
    /// (`spec/verify.md` §9.1, work package WP-144); only for phase
    /// `Verify` and status `Ok`, and absent when it would be empty.
    pub existing_use: Option<ExistingUse>,
    /// Section 35: the content ids of the observer's ownership list blobs,
    /// strictly ascending (`spec/model.md` §8.9, work package WP-150);
    /// only for phase `Verify` and status `Ok`, always present (empty when
    /// the observer has no entries) in a run with rules.
    pub ownership: Option<Vec<Digest>>,
    /// Section 36: what the verify walk saw of the run's declared dependent
    /// tokens (`spec/verify.md` §9.1, WP-154 §5.5); only for phase `Verify`
    /// and status `Ok`.
    pub token_use: Option<TokenUse>,
    /// Section 39: where the verify walk wrote each declared dependent
    /// token it compared mapped, per entry (`spec/model.md` §8.14,
    /// `spec/digest.md` §8.2; WP-294); only for phase `Verify` and status
    /// `Ok`, and absent when it would be empty.
    pub token_homes: Option<Vec<TokenHomes>>,
    /// Section 37: what the map walk saw of watched dependent entries
    /// (`spec/model.md` §8.10, WP-154 §5.5); only for phase `Map` and status `Ok`.
    pub watched_rows: Option<WatchedRows>,
    /// Section 40: namespace-migration raw fact blob references and
    /// preprocessing completeness (`spec/migrate.md` §3, work package
    /// WP-175); only for phase `Map` and status `Ok` or `Diagnosed`.
    pub facts: Option<Facts>,
    /// Section 41: basis entry digests consulted while planning under a
    /// migration basis (`spec/migrate.md` §6, work package WP-175); only
    /// for phase `Map` and status `Ok`.
    pub consulted: Option<Consulted>,
    /// Section 58: accepted relaxed-pair differences (`spec/model.md` §8.11,
    /// work package WP-187); only for phase `Verify`, status `Ok`, verdict
    /// `Verified` or `Mismatch`, and non-empty.
    pub relaxed: Option<Vec<Accepted>>,
    /// Section 43: the content id of the run's `Ownership` blob and the
    /// content ids of the observer's `OwnedList` blobs, strictly ascending
    /// (`spec/model.md` §8.12, work package WP-172); only for phase `Map` and
    /// status `Ok`, present iff the map job carried the run's files (empty
    /// `lists` is valid).
    pub owned_lists: Option<OwnedLists>,
    /// Section 44: the skipped-group causes the post-image walk dropped
    /// because no rule matched a key of the translation unit, with their
    /// opener (`spec/verify.md` §2.1 rule (2), §9.3; WP-180 fix round 4);
    /// only for phase `Verify` and status `Ok`.
    pub ownership_pending: Option<crate::ownership::Pending>,
    /// Section 52 (critical): content id of all pending ownership opener
    /// evidence for this observer. Only for successful map or verify jobs.
    pub pending_sites: Option<Digest>,
    /// Section 56 (critical): the rows that verify leaves to the comparison of
    /// the compiled code, and where each happened (`spec/model.md` §8.15,
    /// WP-799); only for phase `Verify`, status `Ok` and a `Mismatch` verdict,
    /// and not empty.
    pub differing_rows: Option<Vec<crate::differing::DifferingRow>>,
    /// Section 57 (critical): content id of the fact blob of the main file
    /// with the front end's symbols of the image the job parsed
    /// ([`crate::migrate::symbols`], WP-713). Only for successful map or
    /// verify jobs.
    pub symbols: Option<Digest>,
    /// Section 59 (critical): the front end's comparison of what the unit
    /// resolved to before and after the move (`spec/model.md` §8.16, WP-953);
    /// only for phase `Verify`, and only if the run asks for it. A reader whose
    /// image does not parse has one too, and it is then unknown.
    pub outcome_digest: Option<crate::outcome_digest::OutcomeDigest>,
    /// Section 61 (critical): which spellings the front end gives for the names
    /// that the image refutes (`spec/landed/migrate/WP-985.md`); only for phase
    /// `Verify`, status `Ok` or `Diagnosed`, and only if the run asks for it.
    /// `None` reads as not asked.
    pub spelling_answers: Option<crate::spelling_answers::SpellingAnswers>,
    /// Section 46: pin sets for each `refuse` claim of `edits`, sorted strictly
    /// ascending by site key (`spec/migrate.md` §8, work package WP-193); only
    /// for phase `Map`, status `Ok`, with `edits` present (`failure` absent),
    /// and non-empty.
    pub pins: Option<Vec<PinEntry>>,
    /// Section 47: read-only skipped conditional groups whose condition (or
    /// an earlier branch) read a command-line `-D` definition or `-U`
    /// undefine (`spec/verify.md` §2.1 limit (iii), §9.3, §9.4; WP-180
    /// limit (iii) option (c)); only for phase `Verify`, status `Ok`, and
    /// non-empty. Informational (does not refuse).
    pub cmdline_skipped: Option<Vec<crate::ownership::CmdlineSkipped>>,
    /// Section 64 (ignorable): read-only files that cut an include chain to
    /// owned or rebuilt code (entered directly through them, or WP-180
    /// guard-skip tainted by them), regardless of `cmd.directory` or
    /// `--readonly` (`spec/verify.md` §9.3, §9.4); only for phase `Verify`,
    /// status `Ok`, and non-empty. Informational (does not affect the verdict).
    pub read_only_cuts: Option<crate::ownership::ReadOnlyCuts>,
    /// Section 65 (ignorable): who made this shard's `facts` (`spec/model.md` §8.13,
    /// `spec/migrate.md` §10; design 254r2 §1.2): the content digest of the writing
    /// process's own image and the `Ownership` blob its job carried, written by the
    /// worker in the same publish as `facts`; only with `facts` (phase `map`). Absent
    /// when the worker could not read its image: such a shard is never reused.
    pub made_by: Option<MadeBy>,
    /// Section 49: the observer is `verified-by-outcome`, and what was
    /// waived (`spec/verify.md` §4 step 5, §7.1; WP-342); only for phase
    /// `Verify`, status `Ok` and a `Mismatch` verdict whose `total` is its
    /// `keys`.
    pub by_outcome: Option<crate::verdict::ByOutcome>,
    /// Section 66 (ignorable): the cause of each listed indeterminate
    /// finding, and what the tier did not waive (`spec/verify.md` §4 step
    /// 5 "Causes", §7.1); only for phase `Verify`, status `Ok` and a
    /// `Mismatch` verdict, and not empty. Informational (does not affect
    /// the verdict).
    pub causes: Option<crate::verdict::Causes>,
    /// Section 67 (ignorable): the first differing field of each listed
    /// determinate finding, the reason of each listed unproven attempt and
    /// the classes of all determinate findings (`spec/verify.md` §4 step 5
    /// "Blame", §7.1; WP-287); only for phase `Verify`, status `Ok` and a
    /// `Mismatch` verdict, and not empty. Informational (does not affect
    /// the verdict).
    pub blame: Option<crate::verdict::Blame>,
    /// Section 68 (ignorable): listed unmarked one-sided derived keys counted
    /// in `Verdict::only_pre` / `Verdict::only_post`, with side, display name,
    /// and first-mark position. Report-only: never affects a verdict.
    pub one_sided_derived: Option<crate::verdict::OneSidedDerivedSection>,
    /// Section 70 (ignorable): the places that spell a rename's old name in
    /// an owned file this observer read and that no claim of its `edits`
    /// covers, with what the preprocessing record says of each
    /// (`spec/edits.md` §8.4; WP-947); only for phase `Map` and status
    /// `Ok`, and not empty.
    pub uncovered: Option<Vec<crate::uncovered::Uncovered>>,
    /// Section 71 (ignorable): what the front end's records of the image say
    /// of the two names of a rename (`spec/landed/verify/WP-948.md`); only
    /// for phase `Verify`, status `Ok` and a `Mismatch` verdict. By itself
    /// it changes no verdict and no state.
    pub fresh_name: Option<crate::fresh_name::FreshName>,
    /// Section 72 (ignorable): the same of each rename of a batch that has
    /// an edit or a fact in this reader, by the new name
    /// (`spec/landed/edits/WP-1005.md` §4); beside no `fresh_name`.
    pub fresh_names: Option<Vec<crate::fresh_name::FreshName>>,
    /// Section 62: what each rename of a batch but the first asks for, in
    /// the batch's order (`spec/landed/edits/WP-1005.md` §3); only beside
    /// `edits`, which is the first one's.
    pub line_edits: Option<Vec<LineEdits>>,
    /// Section 51 (critical): content id of the base image (`IMAG`) observed
    /// by a pass `k > 1` map job (`spec/edits.md` §8, M4; WP-464). Only for
    /// phase `Map`; absent for base `T(0)` map jobs and verify shards.
    pub base_image: Option<Digest>,
}

/// One rename of a batch in one observer: the sections `edits` (with its
/// `free_in`) and `uncovered` that a request for it alone would have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineEdits {
    pub edits: Edits,
    pub uncovered: Vec<crate::uncovered::Uncovered>,
}

impl Shard {
    /// The renames of a batch, or the one rename, that this map shard has
    /// edits of: the `edits` and the `uncovered` places of rename `line`.
    pub fn line(&self, line: usize) -> Option<(&Edits, &[crate::uncovered::Uncovered])> {
        match line.checked_sub(1) {
            None => Some((self.edits.as_ref()?, self.uncovered.as_deref().unwrap_or(&[]))),
            Some(i) => {
                self.line_edits.as_deref()?.get(i).map(|l| (&l.edits, l.uncovered.as_slice()))
            }
        }
    }
}

/// Section 65 (`made_by`) of a map shard: the producer's half of the round-0 reuse key
/// (`spec/migrate.md` §10, rule R).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MadeBy {
    /// The content digest of the image the writing process ran (`/proc/self/exe`).
    pub tool: Digest,
    /// The content id of the `Ownership` blob (`Job.files`) the facts were made under.
    pub files: Digest,
    /// The unruled pre-image cover records, when the round-0 job was asked for them.
    pub cover_records: Option<Digest>,
}

/// The `found` section (`spec/model.md` §8.8): each place where the map
/// parse found a file, with the input it reached, and the classes of
/// `inputs` that were one file at the map phase.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// Strictly ascending by path.
    pub places: Vec<FoundPlace>,
    /// Each class of two or more inputs that were one file (one device and
    /// file number) at the map phase, as indices into `inputs`, strictly
    /// ascending; the classes ascending by their first index. An input in
    /// no class was a file of its own.
    pub classes: Vec<Vec<u64>>,
}

/// One place of [`Found::places`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundPlace {
    /// The place as written (`spec/model.md` §8.6, "The path of a place").
    pub path: Vec<u8>,
    /// The input the file found there is, an index into `inputs`.
    pub input: u64,
}
