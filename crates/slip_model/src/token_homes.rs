//! The `token_homes` section, id 39 of a verify shard (`spec/model.md` §8.14,
//! `spec/digest.md` §8.2, `spec/verify.md` §9.1): where the walk wrote each
//! declared dependent token it compared mapped (work package WP-294).
//!
//! Plain data. The binary and JSON forms and the invariants are in `formats`.

use crate::token_use::Home;

/// One entry (Kiln's written reference) of a declared token whose name the
/// walk wrote as the old spelling in this observer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryHomes {
    /// Rows of the entry in this parse; every one binds a renamed subject
    /// (else the name is not compared mapped and the entry is not here).
    /// 0: the observer instantiates nothing that depends on the name.
    pub rows: u64,
    /// Every place the walk wrote the name was traced to one determinate
    /// unit, so `homes` are all of them. An entry that is not complete is
    /// never covered and covers nothing.
    pub complete: bool,
    /// The units whose stream holds the name; strictly ascending by
    /// `(key, digest, ordinal)`.
    pub homes: Vec<Home>,
}

/// What one declared token produced in this observer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TokenHomes {
    /// Index into `Declared.tokens`.
    pub token: u64,
    /// The token's entries compared mapped, in the order of their name
    /// locations; at least one.
    pub entries: Vec<EntryHomes>,
}
