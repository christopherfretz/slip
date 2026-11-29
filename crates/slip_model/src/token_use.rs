//! The `token_use` section, id 36 of a verify shard (`spec/verify.md` §9.1,
//! `spec/landed/edits/WP-154.md` §5.5).
//!
//! Plain data. The binary and JSON forms and the invariants are in `formats`.

use crate::Digest;
use crate::edits::KeyId;

/// Why a declared entry is outcome-only (`spec/landed/edits/WP-154.md` §5.5, §6.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MissingWhy {
    /// No unit writes the name in the specialisation.
    NoUnit = 1,
    /// The unit that writes the name is not matched against the pre-image.
    UnitNotMatched = 2,
    /// More than one row or entry shares the write; no single witness.
    Ambiguous = 3,
    /// A specialisation in the before-set has no row for the entry now.
    RowVanished = 4,
    /// A unit writes the name at the entry's location with no explaining row.
    NoRow = 5,
    /// The entry's before-set is not known (no matched seat or no record).
    Unseated = 6,
}

impl MissingWhy {
    /// Every value, in code order.
    pub const ALL: [MissingWhy; 6] = [
        MissingWhy::NoUnit,
        MissingWhy::UnitNotMatched,
        MissingWhy::Ambiguous,
        MissingWhy::RowVanished,
        MissingWhy::NoRow,
        MissingWhy::Unseated,
    ];
}

/// A specialisation from the entry's before-set that has no row now (§5.5).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Gone {
    pub spec: KeyId,
    pub name: String,
}

/// Why an entry is outcome-only (§5.5).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Missing {
    /// The specialisation's key under the rules, if it has one.
    pub spec: Option<KeyId>,
    /// The specialisation as a person would write it; empty for `NoRow` and `Unseated`.
    pub spec_name: String,
    pub why: MissingWhy,
    /// For `UnitNotMatched`: the unit holding the witness; for `NoRow`: the unit that wrote it.
    pub unit: Option<KeyId>,
    /// That unit's name, else empty.
    pub unit_name: String,
}

/// A unit that writes a declared entry's name (§5.5, §6.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Home {
    pub key: KeyId,
    pub digest: Digest,
    pub ordinal: u64,
}

/// A row of a declared entry whose resolved entity no declared rule renames (§5.5, §6.2).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FailedRow {
    /// The specialisation's key under the rules, if it has one.
    pub spec: Option<KeyId>,
    /// The specialisation as a person would write it.
    pub spec_name: String,
    /// The key, under the rules, of the origin the name binds there.
    pub found: Option<KeyId>,
    /// That entity; for the report only.
    pub name: String,
}

/// What one declared entry of a token produced in this observer (§5.5).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntrySeen {
    /// Rows of the entry that have an entity.
    pub rows: u64,
    /// Whether the entry's before-set was found (§6.6 step 10).
    pub known: bool,
    /// Specialisations of the before-set the entry has no row for; strictly
    /// ascending by `(spec, name)`; empty if not `known`.
    pub vanished: Vec<Gone>,
    /// Of `rows`, those with a witness in a matched unit; at most `rows`.
    pub witnessed: u64,
    /// Writes at the entry's name location that no row of it explains (§6.6 step 11).
    pub unrowed: u64,
    /// Present exactly when the entry is outcome-only.
    pub missing: Option<Missing>,
    /// Advisory context the entry's node was met in, or empty; read by no state.
    pub context: String,
    /// Units that write the entry's name; strictly ascending by `(key, ordinal)`.
    pub homes: Vec<Home>,
    /// Rows that failed the obligation (§6.2); in the rows' order; at most `rows`.
    pub failed: Vec<FailedRow>,
}

/// What one declared token produced in this observer (§5.5).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TokenSeen {
    /// Index into `Declared.tokens`.
    pub token: u64,
    /// One per entry declared for it, in the table's order; at least one.
    pub entries: Vec<EntrySeen>,
}

/// The `token_use` section, id 36 of a verify shard (§5.5).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TokenUse {
    /// Tokens this parse read, strictly ascending by `token`.
    pub tokens: Vec<TokenSeen>,
}
