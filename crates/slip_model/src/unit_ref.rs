//! Unified `@<hex>` unit-id prefix resolver (`docs/design/notes/224r-policy-designators.md` §2,
//! `spec/model.md` "Unit ids").
//!
//! A unit id is the raw `KeyId` for a program-wide unit, or
//! `local_unit_key(KeyId, file)` for a TU-local unit declared in `file`.
//! A `@<hex>` reference carries 16 to 64 lower-case hexadecimal digits and is
//! resolved by prefix against the set of unit ids.

use std::collections::{BTreeMap, BTreeSet};

use crate::Digest;

/// Minimum number of lower-case hex digits in a `@<hex>` unit-id prefix.
pub const MIN_HEX_LEN: usize = 16;
/// Maximum number of lower-case hex digits in a `@<hex>` unit-id prefix (full `Digest`).
pub const MAX_HEX_LEN: usize = 64;

fn hex_nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

/// True iff `hex` is 16 to 64 lower-case hexadecimal digits (`224r` §2).
pub fn is_valid_hex_prefix(hex: &str) -> bool {
    let b = hex.as_bytes();
    b.len() >= MIN_HEX_LEN && b.len() <= MAX_HEX_LEN && b.iter().all(|&c| hex_nibble(c).is_some())
}

/// True iff `digest`'s 64-digit lower-case hex representation starts with `hex`
/// (and `hex` is a valid 16..=64-digit lower-case hex prefix).
pub fn matches_prefix(digest: &Digest, hex: &str) -> bool {
    let bytes = hex.as_bytes();
    if bytes.len() < MIN_HEX_LEN || bytes.len() > MAX_HEX_LEN {
        return false;
    }
    for (i, &c) in bytes.iter().enumerate() {
        let Some(want) = hex_nibble(c) else {
            return false;
        };
        let byte = digest.0[i / 2];
        let got = if i % 2 == 0 { byte >> 4 } else { byte & 0x0f };
        if got != want {
            return false;
        }
    }
    true
}

/// Result of resolving a `@<hex>` unit-id prefix against a set of unit ids (`224r` §2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// Exactly one unit id starts with the prefix.
    One(Digest),
    /// No unit id starts with the prefix (or the prefix itself is malformed).
    None,
    /// Two or more distinct unit ids start with the prefix, sorted ascending.
    Many(Vec<Digest>),
}

/// Resolves a 16..=64 lower-case hex prefix `hex` against `ids`.
pub fn resolve<'a>(hex: &str, ids: impl IntoIterator<Item = &'a Digest>) -> Resolution {
    if !is_valid_hex_prefix(hex) {
        return Resolution::None;
    }
    let mut found: BTreeSet<Digest> = BTreeSet::new();
    for &id in ids {
        if matches_prefix(&id, hex) {
            found.insert(id);
        }
    }
    match found.len() {
        0 => Resolution::None,
        1 => Resolution::One(found.into_iter().next().expect("len == 1")),
        _ => Resolution::Many(found.into_iter().collect()),
    }
}

/// Formats each unique id in `ids` as its first 16 lower-case hex digits, or
/// all 64 digits when two or more ids in `ids` share the same 16-digit prefix
/// (`224r` §2).
pub fn short_labels(ids: &[Digest]) -> BTreeMap<Digest, String> {
    let mut counts: BTreeMap<[u8; 8], usize> = BTreeMap::new();
    let mut unique: BTreeSet<Digest> = BTreeSet::new();
    for &id in ids {
        if unique.insert(id) {
            let mut prefix = [0u8; 8];
            prefix.copy_from_slice(&id.0[..8]);
            *counts.entry(prefix).or_insert(0) += 1;
        }
    }
    let mut out = BTreeMap::new();
    for id in unique {
        let mut prefix = [0u8; 8];
        prefix.copy_from_slice(&id.0[..8]);
        let full = id.to_string();
        let label = if counts[&prefix] > 1 { full } else { full[..MIN_HEX_LEN].to_owned() };
        out.insert(id, label);
    }
    out
}
