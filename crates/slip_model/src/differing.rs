//! The rows that verify leaves to a comparison of the compiled code, with the
//! places where they happened: a verify shard's section 56, `differing_rows`
//! (`spec/model.md` §8.15, WP-799). Part of no digest.

use crate::Digest;
use crate::verdict::FindingKind;

/// One row that differs or stands in one image only, and that does not refuse
/// the observer by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DifferingRow {
    /// The mapped key of the row's unit.
    pub key: Digest,
    /// `removed`: a `static_assert` that the pre-image has under `key` and the
    /// post-image under another key, one row for both (WP-877).
    pub kind: FindingKind,
    /// The row is such a `static_assert`, or the class that lists one.
    pub assertion: bool,
    /// The file and the name, as the finding has them.
    pub file: Vec<u8>,
    pub name: String,
    /// `None`: this image has no such row. Not both.
    pub pre: Option<RowSites>,
    pub post: Option<RowSites>,
}

/// Where the lookup, the deduction or the match of a row happened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowSites {
    /// The row can have happened at further places that the front end does not
    /// record, so `holders` may not be all.
    pub further: bool,
    /// Why the places are not known, at most 4096 bytes. Empty: they are, and
    /// `holders` lists them.
    pub unknown: String,
    /// What holds the places, strictly ascending. Empty exactly when `unknown`
    /// is not.
    pub holders: Vec<RowHolder>,
}

/// What a place of a row stands in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HolderKind {
    /// The body of a function that the observer's own command emits whether or
    /// not something uses it.
    Compiled = 0,
    /// A function whose code the observer's own command does not emit.
    NotCompiled = 1,
    /// A class, outside of its functions.
    Class = 2,
    /// A function of which no record says whether the observer's own command
    /// emits it, or a part of a function outside of its body.
    NotRecorded = 3,
}

/// The function or the class that holds a place of a row.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RowHolder {
    pub kind: HolderKind,
    /// The mapped keys of its units: not empty, strictly ascending.
    pub units: Vec<Digest>,
    /// The first place in it: file and line.
    pub file: Vec<u8>,
    pub line: u64,
}
