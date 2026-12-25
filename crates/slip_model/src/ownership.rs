//! Section 35 (`ownership`) of a verify shard and its content-addressed
//! [`OwnershipList`] blob (`spec/model.md` §8.9; work package WP-150 stage 2).
//!
//! Plain data. The binary and JSON forms and the reader's invariants live in
//! `formats::ownership`.

use crate::Digest;

/// Which test put a dependency entity in [`OwnershipList::fixed`]
/// (`spec/landed/verify/WP-146.md` §3.1; WP-150 stage 3 item 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FixedAs {
    /// Split test: its own key is one a rule could make.
    T = 0,
    /// Merge test: its key were it owned differs from its own key.
    M = 1,
    /// Its as-if-owned (or namespace-chain) key could not be formed
    /// (WP-150 item 9, fail closed).
    Unkeyable = 2,
}

impl FixedAs {
    /// Every value, in code order.
    pub const ALL: [FixedAs; 3] = [FixedAs::T, FixedAs::M, FixedAs::Unkeyable];

    /// Its name in JSON (`spec/model.md` §8.9).
    pub fn name(self) -> &'static str {
        match self {
            FixedAs::T => "t",
            FixedAs::M => "m",
            FixedAs::Unkeyable => "unkeyable",
        }
    }
}

/// One owned entity whose key a rule made, in an [`OwnershipList`]
/// (`spec/model.md` §8.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MadeEntry {
    /// Its mapped key's id (the pre-image key): the T join's.
    pub key: Digest,
    /// The id of its key were it a dependency's (the post-image key): the M
    /// join's; `None` where that key could not be formed.
    pub post: Option<Digest>,
    /// The rule's index in `Declared.rules`.
    pub rule: u64,
    /// 1-based line of its first declaration; 0 iff `column` is 0.
    pub line: u64,
    /// 1-based column of its first declaration; 0 iff `line` is 0.
    pub column: u64,
}

/// One dependency entity in an [`OwnershipList`] (`spec/model.md` §8.9).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FixedEntry {
    /// Its own key's id (unmapped).
    pub key: Digest,
    pub as_: FixedAs,
    /// 1-based line of its first read-only declaration; 0 iff `column` is 0.
    pub line: u64,
    /// 1-based column of its first read-only declaration; 0 iff `line` is 0.
    pub column: u64,
    /// The entity as a person writes it, at most `MESSAGE_MAX` (4096) bytes.
    pub name: String,
}

/// One file's ownership list blob (`spec/model.md` §8.9), published under its
/// content digest (`Store::publish_blob`) and named from section 35 of a
/// verify shard.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct OwnershipList {
    /// Subject path of the declaration's file (empty only when the
    /// declaration has no location).
    pub file: Vec<u8>,
    /// Empty, else the subject path of the read-only file through which
    /// `file` was entered when `file` is read-only here by the include-chain
    /// rule alone.
    pub through: Vec<u8>,
    /// Strictly ascending by `(key, post)` (`None < Some`).
    pub made: Vec<MadeEntry>,
    /// Strictly ascending by `(key, as_)` (`T < M`).
    pub fixed: Vec<FixedEntry>,
}

/// Section 44 (`ownership_pending`) of a verify shard (`spec/model.md` §8,
/// `spec/verify.md` §2.1 rule (2) and §9.3; work package WP-180 fix round 4,
/// MF-D1): the skipped-group causes of `<order>` the post-image walk dropped
/// because no rule matched a key of the translation unit (`spec/digest.md`
/// §3.4), or applied for a turned directive alone (WP-710) in an
/// `unverifiable` reader, with the opener of the first skipped group. Outside the digests,
/// which stay those of the empty table; the run reads it and is not verified
/// while an observer carries one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Pending {
    /// The causes as the walk prints them (`unsupported
    /// ownership/skipped-group-reads-owned-macro`), strictly ascending, at
    /// least one, each at most `MESSAGE_MAX` (4096) bytes.
    pub causes: Vec<String>,
    /// The subject path of the first skipped group's opener; empty when the
    /// record gave it no line.
    pub file: Vec<u8>,
    /// 1-based line of the opener; 0 iff `column` is 0.
    pub line: u64,
    /// 1-based column of the opener; 0 iff `line` is 0.
    pub column: u64,
}

/// One entry of section 47 (`cmdline_skipped`) of a verify shard
/// (`spec/model.md` §8, `spec/verify.md` §2.1 limit (iii), §9.3, §9.4;
/// WP-180 limit (iii) follow-up, option (c)): a read-only skipped conditional
/// group whose condition (or an earlier branch) read a command-line `-D`
/// definition or `-U` undefine, and which was not already refused by rule (2).
/// Informational: counted and noted without refusing the run.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CmdlineSkipped {
    /// Subject path of the skipped group's opener; empty when unknown.
    pub file: Vec<u8>,
    /// 1-based line of the opener; 0 iff `column` is 0.
    pub line: u64,
    /// 1-based column of the opener; 0 iff `line` is 0.
    pub column: u64,
    /// Number of occurrences at this site in this observer (>= 1).
    pub count: u64,
    /// Distinct command-line macro names read, strictly ascending, each 1 to
    /// `MESSAGE_MAX` (4096) bytes.
    pub macros: Vec<String>,
}

/// What a walk under rules says of the `#include`s that the preprocessor
/// skipped in read-only files (`spec/verify.md` §2.1 limit (iii), WP-242).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkippedIncludes {
    /// Those that name an owned or rebuilt file, and those whose operand is a
    /// macro, ascending, each once.
    pub named: Vec<SkippedInclude>,
    /// The subject paths of the read-only files other skipped includes name
    /// and this observer did not read, strictly ascending. Not refused.
    pub unread: Vec<Vec<u8>>,
    /// The openers whose cause is `ownership/skipped-group-reads-owned-macro`
    /// and that a closed world lets through, strictly ascending. Empty in an
    /// open world, where each makes the observer indeterminate.
    pub groups: Vec<SkippedGroup>,
}

/// One entry of [`SkippedIncludes::groups`]: a conditional of which this
/// observer skips a group, or an inclusion, that an owned macro decides.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SkippedGroup {
    /// Subject path of the file holding the directive; empty when unknown.
    pub file: Vec<u8>,
    /// 1-based line of the `#`; 0 iff `column` is 0 (no place known).
    pub line: u64,
    /// 1-based column of the `#`; 0 iff `line` is 0.
    pub column: u64,
}

impl SkippedIncludes {
    /// Nothing to say.
    pub fn is_empty(&self) -> bool {
        self.named.is_empty() && self.unread.is_empty() && self.groups.is_empty()
    }
}

/// One entry of [`SkippedIncludes::named`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SkippedInclude {
    /// Subject path of the file holding the directive.
    pub file: Vec<u8>,
    /// 1-based line of the `#`; 0 iff `column` is 0 (no place known).
    pub line: u64,
    /// 1-based column of the `#`; 0 iff `line` is 0.
    pub column: u64,
    /// The directive is an `#embed`.
    pub embed: bool,
    /// The operand as written, with its delimiters.
    pub written: String,
    /// The owned or rebuilt file it names; empty when the operand is a macro,
    /// so that no file is known.
    pub target: Vec<u8>,
    /// The front end found `target` for the operand; otherwise it found no
    /// file and `target`'s path ends with the name written.
    pub found: bool,
    /// It makes the observer indeterminate; `false` under a closed world.
    pub refused: bool,
}

/// Section 64 (`read_only_cuts`, ignorable) of a verify shard (`spec/model.md`
/// §8, `spec/verify.md` §9.3, §9.4): read-only files that cut an include chain
/// to owned or rebuilt code (entered directly through them, or WP-180
/// guard-skip tainted by them), whether or not the read-only file lies under
/// the observer's command's `directory` or is covered by `--readonly`.
/// Informational: never affects the verdict.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReadOnlyCuts {
    /// Cutters kept on this shard, non-empty, strictly ascending by `file`,
    /// at most [`ReadOnlyCut::CUTS_MAX`].
    pub cuts: Vec<ReadOnlyCut>,
    /// How many more cutters were omitted on this shard; 0 unless `cuts` has
    /// [`ReadOnlyCut::CUTS_MAX`] entries.
    pub cuts_more: u64,
}

/// One entry of [`ReadOnlyCuts`] (section 64, `spec/model.md` §8,
/// `spec/verify.md` §9.3, §9.4).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReadOnlyCut {
    /// Subject path of the read-only cutter file (canonical file path).
    pub file: Vec<u8>,
    /// Subject paths of owned or rebuilt boundary files directly entered
    /// through `file`; strictly ascending, at most [`Self::FILES_MAX`].
    pub entered: Vec<Vec<u8>>,
    /// How many more entered files were omitted; 0 unless `entered` has
    /// [`Self::FILES_MAX`] entries.
    pub entered_more: u64,
    /// Subject paths of owned or rebuilt files WP-180 guard-skip tainted by
    /// `file`; strictly ascending, at most [`Self::FILES_MAX`].
    pub tainted: Vec<Vec<u8>>,
    /// How many more tainted files were omitted; 0 unless `tainted` has
    /// [`Self::FILES_MAX`] entries.
    pub tainted_more: u64,
}

impl ReadOnlyCut {
    /// Maximum number of `entered` or `tainted` files kept per cutter on a shard.
    pub const FILES_MAX: usize = 16;
    /// Maximum number of cutters kept on a shard.
    pub const CUTS_MAX: usize = 16;
}
