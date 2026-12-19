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
    /// WP-277: where the caret's token is spelled, when that is an input of
    /// the parse (Kiln's `TokenSite::spelling`): the caret itself for a token
    /// written in a file or a macro argument, the `#define`'s bytes for a
    /// macro-body token. `None`: spelled elsewhere (`##`, `#`, a built-in) or
    /// not known.
    pub spelling: Option<DiagnosticPoint>,
    /// WP-277: the error's position among the parse's errors (its error and
    /// fatal diagnostics, in Kiln's emission order), counted before any
    /// caret is dropped. `None`: not known (a sidecar written before the
    /// index was carried).
    pub index: Option<u32>,
    /// WP-277: the macro expansion sites the caret's token came through, in
    /// the parse's inputs, innermost first (Kiln's `TokenSite::expansions`;
    /// the outermost is most often the caret itself). Empty for a token
    /// written in a file, or not known (a sidecar written before they were
    /// carried).
    pub expansions: Vec<DiagnosticPoint>,
    pub candidates: Vec<DiagnosticPoint>,
}

impl MigrationDiagnostic {
    /// A caret with no spelling or index recorded, as read before WP-277: a
    /// written caret (only those were kept).
    pub fn written_at(primary: DiagnosticPoint, candidates: Vec<DiagnosticPoint>) -> Self {
        MigrationDiagnostic {
            primary,
            spelling: Some(primary),
            index: None,
            expansions: Vec::new(),
            candidates,
        }
    }

    /// Whether the caret is where its token is written: a token of a file or
    /// a macro argument, not a macro-body or a pasted token.
    pub fn written(&self) -> bool {
        self.spelling == Some(self.primary)
    }
}

/// WP-277: a parse's error 0 (its first error or fatal diagnostic in
/// Kiln's emission order) as Kiln records it, in fields: never read out of
/// the message's text. Kept whether or not its caret has a place in the
/// parse's inputs, so an unplaced error 0 still names what and where it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FirstErrorRecord {
    /// Kiln's diagnostic id (`DiagId::name`); `None` for a free-text
    /// diagnostic.
    pub diag_id: Option<String>,
    /// The caret as Kiln prints it (its record location); `None` for a
    /// locationless diagnostic.
    pub caret: Option<CaretPosition>,
    /// The caret's physical buffer and byte offset, unaffected by `#line`
    /// (Kiln's `Physical::Known`); `None` when Kiln has no unique physical
    /// place (built-in, no location, ambiguous).
    pub physical: Option<SourceOffset>,
    /// Where the caret's token is spelled, when Kiln reports a source file
    /// (`TokenSite::spelling`); `None` otherwise.
    pub spelling: Option<SourceOffset>,
}

/// A caret as Kiln prints it: the presumed file (after `#line`), its
/// 1-based line, and its 1-based byte column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaretPosition {
    pub file: String,
    pub line: u32,
    pub col: u32,
}

/// A physical path, as Kiln loaded it, and a 0-based byte offset in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceOffset {
    pub file: String,
    pub offset: u32,
}

/// What one verify parse gives for attribution: its errors with a caret in
/// its inputs ([`MigrationDiagnostic`]) and its error 0's record
/// ([`FirstErrorRecord`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MigrationDiagnostics {
    pub points: Vec<MigrationDiagnostic>,
    pub first_error: Option<FirstErrorRecord>,
}

impl MigrationDiagnostics {
    /// Forgets everything recorded.
    pub fn clear(&mut self) {
        self.points.clear();
        self.first_error = None;
    }
}

/// A deterministic quantity, named `word.word` in lower-case ASCII.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Counter {
    pub name: String,
    pub value: u64,
}

/// WP-277: the counter of a verify parse in which Kiln reported a fatal
/// error (its error limit's included).
pub const CUT_FATAL: &str = "kiln.fatal";
/// WP-277: the counter of a verify parse Kiln's error limit stopped (its
/// fatal record `diag_too_many_errors`).
pub const CUT_ERROR_LIMIT: &str = "kiln.error_limit";

/// WP-277: how complete a post-image's parse was, as Kiln reported it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Completeness {
    /// Cut short by a fatal error other than the error limit's.
    Fatal = 0,
    /// Cut by the error limit.
    ErrorLimit = 1,
    /// Parsed to the end, with errors.
    WithErrors = 2,
    /// Parsed to the end without an error.
    Clean = 3,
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
    /// Section 45: accepted relaxed-pair differences (`spec/model.md` §8.11,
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

impl Shard {
    /// WP-277: how complete the parse this shard records was: `None` for a
    /// shard that is neither `ok` nor `diagnosed` (refused, failed).
    pub fn completeness(&self) -> Option<Completeness> {
        let has = |name: &str| self.counters.iter().any(|c| c.name == name && c.value != 0);
        match self.outcome.status {
            Status::Ok => Some(Completeness::Clean),
            Status::Diagnosed if has(CUT_ERROR_LIMIT) => Some(Completeness::ErrorLimit),
            Status::Diagnosed if has(CUT_FATAL) => Some(Completeness::Fatal),
            Status::Diagnosed => Some(Completeness::WithErrors),
            _ => None,
        }
    }

    /// WP-277: the fields of the shard's JSON rendering a gate's audit reads
    /// (`cargo xtask shard-dump`): `header`, `outcome`, its verdict's
    /// findings (kind, key, name; `null` with no verdict) and its spellings'
    /// `failed` (`null` with no spellings).
    pub fn audit_json(&self) -> crate::json::Value {
        use crate::json::Value;
        let json = self.to_json();
        let full = json.get("sections").unwrap_or(&json);
        let field = |v: &Value, name: &str| v.get(name).cloned().unwrap_or(Value::Null);
        let finding = |f: &Value| {
            let fields = ["kind", "key", "name"].map(|n| (n.to_owned(), field(f, n)));
            Value::Object(fields.into())
        };
        let findings =
            full.get("verdict").and_then(|v| v.get("findings")).and_then(Value::as_array);
        let failed = full.get("spellings").map_or(Value::Null, |s| field(s, "failed"));
        Value::Object(vec![
            ("header".to_owned(), field(full, "header")),
            ("outcome".to_owned(), field(full, "outcome")),
            (
                "findings".to_owned(),
                findings.map_or(Value::Null, |all| Value::Array(all.iter().map(finding).collect())),
            ),
            ("spellings_failed".to_owned(), failed),
        ])
    }
}
