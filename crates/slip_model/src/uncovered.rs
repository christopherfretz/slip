//! Section 70 (`uncovered`, ignorable) of a map shard (`spec/model.md` §8;
//! `spec/edits.md` §8.4, WP-947): where an owned file that an observer read
//! still spells a rename's old name and no claim of the observer's `edits`
//! covers it, with what became of the token by the observer's preprocessing
//! record.

/// What one observer's preprocessing record says of a place, over every
/// time the observer read the file (each inclusion of a header).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UncoveredClass {
    /// `#` or `##` made another token from it, some time.
    MadeOperand = 0,
    /// Every time, it is written in an argument of an invocation, and the
    /// invocation's result has nothing of that argument: no expansion entry
    /// and no made token holds the token.
    DroppedArgument = 1,
    /// Anything else: in a skipped group, on the line of a directive of the
    /// preprocessor's own, a macro's name, or an argument that went through
    /// another macro first. A place for which the record is not exact, or
    /// that a `#pragma` names, is no place of the section.
    Other = 2,
    /// The parser received it: a compiled name that no claim is about. The
    /// rename did not decide it, and it keeps the residue gate.
    Received = 3,
}

/// One place of the section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Uncovered {
    /// Index into the shard's `inputs`.
    pub input: u64,
    /// The identifier's bytes as written: `lo < hi <=` the input's size.
    pub lo: u64,
    pub hi: u64,
    pub class: UncoveredClass,
}
