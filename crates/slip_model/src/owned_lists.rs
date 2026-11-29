//! Section 43 (`owned_lists`) of a map shard and its content-addressed
//! [`OwnedList`] blob (`spec/model.md` §8, §8.11; work package WP-172 stage 1).
//!
//! Plain data. The binary and JSON forms and the reader's invariants live in
//! `formats::owned_lists`.

use crate::Digest;
use crate::keys::Key;
use crate::wire::Error;

/// One candidate entity in a [`Space`] of an [`OwnedList`]
/// (`spec/model.md` §8.11).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Entry {
    /// Its pre-image `KeyId` (under the empty rule table).
    pub key: Digest,
    /// 1-based line of its declaration (for a local entry, its first
    /// declaration in this file); 0 iff `column` is 0.
    pub line: u64,
    /// 1-based column of its declaration; 0 iff `line` is 0.
    pub column: u64,
    /// The entity as a person writes it (`names::entity_name`), at most
    /// `MESSAGE_MAX` (4096) bytes.
    pub name: String,
}

/// One namespace in an [`OwnedList`] (`spec/model.md` §8.11).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Space {
    /// The namespace's `Key` under no rule (`kind == KeyKind::Namespace`;
    /// `parent` is `Parent::Root` or `Parent::Unit(id)` of a space in this
    /// list).
    pub space: Key,
    /// Whether an owned opening of this namespace lies in this file.
    pub opened: bool,
    /// Program-wide candidates keyed under this namespace whose first located
    /// declaration lies in this file; strictly ascending by `key`.
    pub wide: Vec<Entry>,
    /// Local candidates keyed under this namespace with a declaration in this
    /// file (and every declaration in a file); strictly ascending by `key`.
    pub local: Vec<Entry>,
}

/// One owned file's owned list blob (`spec/model.md` §8.11), published under
/// its content digest (`Store::publish_blob`) and named from section 43 of a
/// map shard.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OwnedList {
    /// `digests::SCHEME`: the key space the keys are in.
    pub scheme: u64,
    /// Subject path of the file (non-empty canonical absolute path).
    pub file: Vec<u8>,
    /// Strictly ascending by `space.id()`, non-empty, closed under parents.
    pub spaces: Vec<Space>,
}

/// Section 43 (`owned_lists`) of a map shard (`spec/model.md` §8, §8.11).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OwnedLists {
    /// Content id of the encoded `Ownership` (version 3 form) the lists were
    /// formed under.
    pub files: Digest,
    /// Content ids of the observer's [`OwnedList`] blobs, strictly ascending;
    /// empty when the observer has no owned space or candidate.
    pub lists: Vec<Digest>,
}

/// Staleness record published under `<store>/existing/<declared id>` by
/// `slip declare` when an `enumerate` line is used (`docs/wp/WP-172.md` item 8;
/// `spec/exec.md` §2, §8.7, §8.8).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExistingRecord {
    /// Content id of the plan's latest map run record when the enumeration ran.
    pub map_run: Digest,
    /// Content id of the encoded `Ownership` (v3 form) the lists were formed under.
    pub files: Digest,
    /// Namespaces listed whole.
    pub whole: u64,
    /// Non-whole program-wide keys in `Declared.existing`.
    pub keys: u64,
    /// Entries in `Declared.existing_local`.
    pub local: u64,
    /// Distinct `OwnedList` blobs folded.
    pub lists: u64,
    /// Observers with an `ok` map shard that contributed.
    pub observers: u64,
    /// Observers skipped (no shard or status not `ok`).
    pub skipped: u64,
}

/// Encodes an [`OwnedList`] blob (`OwnedList::to_bytes`).
pub fn encode(list: &OwnedList) -> Vec<u8> {
    list.to_bytes()
}

/// Decodes an [`OwnedList`] blob (`OwnedList::from_bytes`).
pub fn decode(bytes: &[u8]) -> Result<OwnedList, Error> {
    OwnedList::from_bytes(bytes)
}
