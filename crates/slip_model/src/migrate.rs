//! Namespace migration raw facts, policy, basis and consulted-entry types
//! (`spec/migrate.md`, work package WP-175).
//!
//! Plain data, canonical binary encodings, policy parser, consulted-key
//! digest helpers and the lazy basis lookup interface (`BasisLookup`).
//! The shard sections (`facts`, id 40; `consulted`, id 41) and container
//! (`BASI`, version 1) are wired in `formats`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::Digest;
use crate::hash::{content_digest, tagged_digest};
use crate::keys::{Key, KeyKind, Name, Parent, Rule};
use crate::transform::{is_file_path, is_plain};
use crate::wire::{Decoder, Encoder, Error, ErrorKind};

// ---------------------------------------------------------------------------
// Registered hash tags (spec/model.md §3, spec/migrate.md)

/// Tag of a migration basis root digest: `H("slip.migrate.basis.v1", …)`.
pub const MIGRATE_BASIS_TAG: &str = "slip.migrate.basis.v1";
/// Tag of a file-scoped TU-local unit key: `H("slip.migrate.local_unit.v1", key ‖ bytes(file))`.
pub const LOCAL_UNIT_TAG: &str = "slip.migrate.local_unit.v1";
/// Tag of a consulted stay-set entry digest.
pub const CONSULT_STAY_TAG: &str = "slip.migrate.consult.stay.v1";
/// Tag of a consulted program-wide resident entry digest.
pub const CONSULT_RESIDENT_TAG: &str = "slip.migrate.consult.resident.v1";
/// Tag of a consulted file-local resident entry digest.
pub const CONSULT_RESIDENT_LOCAL_TAG: &str = "slip.migrate.consult.resident_local.v1";
/// Tag of a consulted pin entry digest.
pub const CONSULT_PIN_TAG: &str = "slip.migrate.consult.pin.v1";
/// Tag of a consulted block disposition entry digest.
pub const CONSULT_BLOCK_TAG: &str = "slip.migrate.consult.block.v1";
/// Tag of a consulted per-file extension entry digest.
pub const CONSULT_FILE_EXT_TAG: &str = "slip.migrate.consult.file_ext.v1";
/// Tag of a consulted root-level extension entry digest.
pub const CONSULT_ROOT_EXT_TAG: &str = "slip.migrate.consult.root_ext.v1";

// ---------------------------------------------------------------------------
// Fact blob format and built-in fact kinds (spec/migrate.md §2)

/// The encoding format version of a [`FactBlob`].
pub const FACT_BLOB_FORMAT: u64 = 1;
/// The encoding format version of each basis part blob.
pub const BASIS_PART_FORMAT: u64 = 1;

/// Built-in fact kind 1: entity ownership (`made` / `fixed(M)`).
pub const FACT_KIND_OWNERSHIP: u64 = 1;
/// Built-in fact kind 2: definitions and non-defining declarations (S2).
pub const FACT_KIND_DEFINED: u64 = 2;
/// Built-in fact kind 3: namespace block openings, members and barriers (M1–M3).
pub const FACT_KIND_MEMBERS: u64 = 3;
/// Built-in fact kind 4: template specialisation / guide -> primary links (S7).
pub const FACT_KIND_PRIMARIES: u64 = 4;
/// Built-in fact kind 5: entities already declared under `--to` (residents).
pub const FACT_KIND_EXISTING: u64 = 5;
/// Built-in fact kind 6: declared-only class members used (or incomplete use record) (`09` §4 S2).
pub const FACT_KIND_USED_DECLARED_ONLY: u64 = 6;
/// WP-194 fact kind 40: namespace inline metadata (`inline_reopening`, `inline_mismatch`)
/// and owned-macro root opening sites (`09` §5.3, §9.3 row 1).
pub const FACT_KIND_NS_WRAP_META: u64 = 40;
/// WP-194 root basis extension kind 40: folded namespace inline flags and renaming
/// owned-macro definitions (`09` §5.3, §9.3 row 1).
pub const BASIS_EXT_NS_WRAP_META: u64 = 40;
/// WP-194 fix round 2 per-file basis extension kind 41: the subtree movers, over
/// every observer, of each mixed root opening in the file ([`MixedRootMovers`]).
pub const BASIS_FILE_EXT_MIXED_ROOT_MOVERS: u64 = 41;

fn malformed(offset: usize, what: &'static str) -> Error {
    Error::new(ErrorKind::Malformed, offset, what)
}

// ---------------------------------------------------------------------------
// MigrateRule

/// The namespace migration rule (`--from` and `--to`, `spec/migrate.md` §1).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MigrateRule {
    /// Non-empty path of plain C++ identifiers, outermost first.
    pub from: Vec<Vec<u8>>,
    /// Non-empty path of plain C++ identifiers, outermost first, `to != from`.
    pub to: Vec<Vec<u8>>,
}

impl MigrateRule {
    /// Parses `from` and `to` written as `a::b` (optional leading `::`).
    pub fn parse(from: &str, to: &str) -> Result<MigrateRule, String> {
        let from = parse_namespace_path(from).map_err(|e| format!("from: {e}"))?;
        let to = parse_namespace_path(to).map_err(|e| format!("to: {e}"))?;
        if from == to {
            return Err("from and to name the same namespace".to_owned());
        }
        Ok(MigrateRule { from, to })
    }

    /// The `slip_model::keys::Rule` renaming the `from` namespace to `to`.
    pub fn to_key_rule(&self) -> Rule {
        let (from_leaf, from_prefix) =
            self.from.split_last().expect("MigrateRule::from is non-empty");
        let (to_leaf, to_prefix) = self.to.split_last().expect("MigrateRule::to is non-empty");
        Rule {
            parent: namespace_parent(from_prefix),
            kind: KeyKind::Namespace,
            name: Name::Identifier(from_leaf.clone()),
            disc: None,
            to_parent: namespace_parent(to_prefix),
            to_name: Name::Identifier(to_leaf.clone()),
        }
    }

    /// Formats a namespace path as `a::b`.
    pub fn format_path(path: &[Vec<u8>]) -> String {
        path.iter().map(|c| String::from_utf8_lossy(c)).collect::<Vec<_>>().join("::")
    }

    /// Checks the invariants of `self`.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.from.is_empty() {
            return Err("migrate rule `from` is empty");
        }
        if self.from.iter().any(|c| !is_plain(c)) {
            return Err("migrate rule `from` component is not a plain identifier");
        }
        if self.to.is_empty() {
            return Err("migrate rule `to` is empty");
        }
        if self.to.iter().any(|c| !is_plain(c)) {
            return Err("migrate rule `to` component is not a plain identifier");
        }
        if self.from == self.to {
            return Err("migrate rule `from` and `to` are equal");
        }
        Ok(())
    }

    /// Appends the §2 encoding of `self`.
    pub fn encode(&self, e: &mut Encoder) {
        e.count(self.from.len());
        for c in &self.from {
            e.bytes(c);
        }
        e.count(self.to.len());
        for c in &self.to {
            e.bytes(c);
        }
    }

    /// Decodes a `MigrateRule` without running rule-level validation.
    pub fn decode(d: &mut Decoder<'_>) -> Result<MigrateRule, Error> {
        let n = d.count()?;
        let mut from = Vec::with_capacity(n.min(64));
        for _ in 0..n {
            from.push(d.bytes()?.to_vec());
        }
        let m = d.count()?;
        let mut to = Vec::with_capacity(m.min(64));
        for _ in 0..m {
            to.push(d.bytes()?.to_vec());
        }
        Ok(MigrateRule { from, to })
    }
}

/// Parses a `::`-separated namespace path (optional leading `::`).
pub fn parse_namespace_path(text: &str) -> Result<Vec<Vec<u8>>, String> {
    let trimmed = text.trim();
    let stripped = trimmed.strip_prefix("::").unwrap_or(trimmed);
    if stripped.is_empty() {
        return Err("empty namespace path".to_owned());
    }
    let mut out = Vec::new();
    for part in stripped.split("::") {
        let b = part.as_bytes();
        if !is_plain(b) {
            return Err(format!("`{part}` is not a plain C++ identifier"));
        }
        out.push(b.to_vec());
    }
    Ok(out)
}

/// The `Parent` of an entity directly inside namespace `path` (`[]` -> `Root`).
pub fn namespace_parent(path: &[Vec<u8>]) -> Parent {
    let mut parent = Parent::Root;
    for comp in path {
        let id = Key {
            kind: KeyKind::Namespace,
            parent,
            name: Name::Identifier(comp.clone()),
            disc: None,
        }
        .id();
        parent = Parent::Unit(id);
    }
    parent
}

// ---------------------------------------------------------------------------
// Policy (09 §3.1, §14.1, spec/migrate.md §7)

/// The directive kind of one policy entry (`09-namespace-migration.md` §3.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum PolicyKind {
    /// `stay <entity>` or `stay <namespace>::*`: S3 — entity or namespace members stay in `--from`.
    Stay = 1,
    /// `moves <entity>`: overrides S2 (declared-only); never overrides S1.
    Moves = 2,
    /// `adl-hook <name>`: names an ADL hook looked up with no written reference (S4).
    AdlHook = 3,
}

impl PolicyKind {
    /// Wire code.
    pub const fn code(self) -> u64 {
        self as u64
    }

    /// From wire code.
    pub const fn from_code(code: u64) -> Option<PolicyKind> {
        match code {
            1 => Some(PolicyKind::Stay),
            2 => Some(PolicyKind::Moves),
            3 => Some(PolicyKind::AdlHook),
            _ => None,
        }
    }

    /// Directive spelling in the policy text format.
    pub const fn directive(self) -> &'static str {
        match self {
            PolicyKind::Stay => "stay",
            PolicyKind::Moves => "moves",
            PolicyKind::AdlHook => "adl-hook",
        }
    }

    /// JSON enumeration name.
    pub const fn name(self) -> &'static str {
        match self {
            PolicyKind::Stay => "stay",
            PolicyKind::Moves => "moves",
            PolicyKind::AdlHook => "adl_hook",
        }
    }
}

/// One parsed entry of a migration policy file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PolicyEntry {
    pub kind: PolicyKind,
    /// Canonical target spelling (leading `::` stripped, trimmed, non-empty).
    pub target: String,
}

/// A parsed migration policy (`spec/migrate.md` §7).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Policy {
    /// Strictly ascending by `(kind, target)`.
    pub entries: Vec<PolicyEntry>,
}

/// Error parsing a policy file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicyParseError {
    /// 1-based line number.
    pub line: usize,
    /// Trimmed line text (without `#` comment) when the diagnostic names the
    /// written entry (`policy: <line>: unknown entry`, `09` §3.1), or `None`
    /// when it names the 1-based line number.
    pub text: Option<String>,
    pub message: String,
}

impl fmt::Display for PolicyParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.text {
            Some(t) => write!(f, "policy: {t}: {}", self.message),
            None => write!(f, "policy: {}: {}", self.line, self.message),
        }
    }
}

impl std::error::Error for PolicyParseError {}

impl Policy {
    /// An empty policy.
    pub fn empty() -> Policy {
        Policy { entries: Vec::new() }
    }

    /// Parses the line-oriented policy file format (`spec/migrate.md` §7,
    /// `09-namespace-migration.md` §3.1).
    ///
    /// Comments start with `#` and run to end of line; blank lines are ignored.
    /// Only `stay` (including `stay <namespace>::*`), `moves` and `adl-hook`
    /// are accepted; any other directive fails with `policy: <trimmed-line>: unknown entry`.
    /// Entries are sorted canonically so file line order does not affect the
    /// basis digest.
    pub fn parse(text: &str) -> Result<Policy, PolicyParseError> {
        let mut entries: Vec<PolicyEntry> = Vec::new();
        let mut seen: BTreeSet<(PolicyKind, String)> = BTreeSet::new();
        for (idx, raw_line) in text.lines().enumerate() {
            let line_no = idx + 1;
            let without_comment = match raw_line.find('#') {
                Some(pos) => &raw_line[..pos],
                None => raw_line,
            };
            let trimmed = without_comment.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (directive, rest) = match trimmed.find(char::is_whitespace) {
                Some(pos) => (&trimmed[..pos], trimmed[pos..].trim()),
                None => (trimmed, ""),
            };
            let kind = match directive {
                "stay" => PolicyKind::Stay,
                "moves" => PolicyKind::Moves,
                "adl-hook" => PolicyKind::AdlHook,
                _ => {
                    return Err(PolicyParseError {
                        line: line_no,
                        text: Some(trimmed.to_owned()),
                        message: "unknown entry".to_owned(),
                    });
                }
            };
            if rest.is_empty() {
                return Err(PolicyParseError {
                    line: line_no,
                    text: None,
                    message: format!("directive `{directive}` is missing a target"),
                });
            }
            let target = rest.strip_prefix("::").unwrap_or(rest).trim();
            if target.is_empty() {
                return Err(PolicyParseError {
                    line: line_no,
                    text: None,
                    message: format!("directive `{directive}` has an empty target"),
                });
            }
            if target.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n') {
                return Err(PolicyParseError {
                    line: line_no,
                    text: None,
                    message: "policy target contains a control character".to_owned(),
                });
            }
            let canonical_target = if kind == PolicyKind::Stay
                && !target.contains('(')
                && let Some(ns_part) = target.strip_suffix("::*")
            {
                let path = parse_namespace_path(ns_part).map_err(|e| PolicyParseError {
                    line: line_no,
                    text: None,
                    message: e,
                })?;
                format!("{}::*", MigrateRule::format_path(&path))
            } else if !target.contains('(') && target.contains('*') {
                return Err(PolicyParseError {
                    line: line_no,
                    text: None,
                    message: "wildcard `*` is only supported as `stay <namespace>::*`".to_owned(),
                });
            } else {
                target.to_owned()
            };
            if !seen.insert((kind, canonical_target.clone())) {
                return Err(PolicyParseError {
                    line: line_no,
                    text: None,
                    message: format!(
                        "duplicate policy entry `{} {}`",
                        kind.directive(),
                        canonical_target
                    ),
                });
            }
            entries.push(PolicyEntry { kind, target: canonical_target });
        }
        entries.sort();
        Ok(Policy { entries })
    }

    /// Checks the invariants of `self`.
    pub fn validate(&self) -> Result<(), (usize, &'static str)> {
        for (i, e) in self.entries.iter().enumerate() {
            if e.target.is_empty() {
                return Err((i, "policy entry has an empty target"));
            }
            if e.target.starts_with("::")
                || e.target.trim() != e.target
                || e.target.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n')
            {
                return Err((i, "policy entry target is not canonical"));
            }
            if !e.target.contains('(') && e.target.contains('*') {
                if e.kind != PolicyKind::Stay {
                    return Err((i, "wildcard `*` is only supported on `stay`"));
                }
                let Some(ns_part) = e.target.strip_suffix("::*") else {
                    return Err((i, "wildcard `*` is only supported as `stay <namespace>::*`"));
                };
                if parse_namespace_path(ns_part).is_err() {
                    return Err((i, "stay wildcard namespace path is not valid"));
                }
            }
            if i > 0 && self.entries[i - 1] >= *e {
                return Err((i, "policy entries are not strictly ascending"));
            }
        }
        Ok(())
    }

    /// Appends the §2 encoding of `self`.
    pub fn encode(&self, e: &mut Encoder) {
        e.count(self.entries.len());
        for entry in &self.entries {
            e.uv(entry.kind.code()).str(&entry.target);
        }
    }

    /// Decodes a `Policy`.
    pub fn decode(d: &mut Decoder<'_>) -> Result<Policy, Error> {
        let n = d.count()?;
        let mut entries: Vec<PolicyEntry> = Vec::with_capacity(n.min(1024));
        for _ in 0..n {
            let at = d.offset();
            let code = d.uv()?;
            let kind = PolicyKind::from_code(code)
                .ok_or_else(|| malformed(at, "unlisted PolicyKind value"))?;
            let target = d.str()?.to_owned();
            entries.push(PolicyEntry { kind, target });
        }
        Ok(Policy { entries })
    }
}

/// Normalises whitespace in a C++ entity name or function signature so
/// equivalent spellings compare equal (e.g. `const legacy::Mine &` and
/// `const legacy::Mine&`, `Foo<Bar<int> >` and `Foo<Bar<int>>`,
/// `operator <<(int)` and `operator<<(int)`).
pub fn normalise_signature(text: &str) -> String {
    let trimmed = text.trim();
    let stripped = trimmed.strip_prefix("::").unwrap_or(trimmed);
    let bytes = stripped.as_bytes();
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0usize;
    let mut prev_word = false;

    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let is_word = bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_';
        if is_word {
            if prev_word {
                out.push(' ');
            }
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push_str(&stripped[start..i]);
            prev_word = true;
            continue;
        }
        // Multi-character C++ punctuators/operators so adjacent punctuation stays intact.
        let step = if bytes[i..].starts_with(b"<=>")
            || bytes[i..].starts_with(b"->*")
            || bytes[i..].starts_with(b"<<=")
            || bytes[i..].starts_with(b">>=")
            || bytes[i..].starts_with(b"...")
        {
            3
        } else if bytes[i..].starts_with(b"::")
            || bytes[i..].starts_with(b"&&")
            || bytes[i..].starts_with(b"||")
            || bytes[i..].starts_with(b"==")
            || bytes[i..].starts_with(b"!=")
            || bytes[i..].starts_with(b"<=")
            || bytes[i..].starts_with(b">=")
            || bytes[i..].starts_with(b"<<")
            || bytes[i..].starts_with(b">>")
            || bytes[i..].starts_with(b"->")
            || bytes[i..].starts_with(b".*")
            || bytes[i..].starts_with(b"++")
            || bytes[i..].starts_with(b"--")
            || bytes[i..].starts_with(b"+=")
            || bytes[i..].starts_with(b"-=")
            || bytes[i..].starts_with(b"*=")
            || bytes[i..].starts_with(b"/=")
            || bytes[i..].starts_with(b"%=")
            || bytes[i..].starts_with(b"&=")
            || bytes[i..].starts_with(b"|=")
            || bytes[i..].starts_with(b"^=")
        {
            2
        } else {
            // Advance by one UTF-8 scalar value.
            stripped[i..].chars().next().map_or(1, char::len_utf8)
        };
        out.push_str(&stripped[i..i + step]);
        i += step;
        prev_word = false;
    }
    out
}

// ---------------------------------------------------------------------------
// FactBlob and built-in fact payloads (spec/migrate.md §2)

/// One typed fact row inside a [`FactBlob`] or [`FileBasisPart`].
///
/// Built-in fact kinds `1..=5` are defined in this module; later packages add
/// new kinds (`kind >= 6`) without changing [`FACT_BLOB_FORMAT`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FactRow {
    /// Fact kind identifier (`>= 1`).
    pub kind: u64,
    /// Canonical payload bytes for this fact kind.
    pub payload: Vec<u8>,
}

/// Content-addressed per-file raw facts blob (`spec/migrate.md` §2).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FactBlob {
    /// Must be [`FACT_BLOB_FORMAT`] (1).
    pub format: u64,
    /// Canonical path of the file these facts come from ([`is_file_path`]).
    pub file: Vec<u8>,
    /// Strictly ascending by `kind`; non-empty.
    pub rows: Vec<FactRow>,
}

impl FactBlob {
    /// Creates a new blob with [`FACT_BLOB_FORMAT`].
    pub fn new(file: Vec<u8>, rows: Vec<FactRow>) -> FactBlob {
        FactBlob { format: FACT_BLOB_FORMAT, file, rows }
    }

    /// Returns the row of `kind`, if present.
    pub fn row(&self, kind: u64) -> Option<&[u8]> {
        self.rows
            .binary_search_by_key(&kind, |r| r.kind)
            .ok()
            .map(|i| self.rows[i].payload.as_slice())
    }

    /// Validates the blob header, row ordering, and every built-in row payload.
    pub fn validate(&self) -> Result<(), String> {
        if self.format != FACT_BLOB_FORMAT {
            return Err(format!("format: unsupported FactBlob format {}", self.format));
        }
        if !is_file_path(&self.file) {
            return Err("file: not a canonical file path".to_owned());
        }
        if self.rows.is_empty() {
            return Err("rows: a FactBlob must contain at least one row".to_owned());
        }
        for (i, r) in self.rows.iter().enumerate() {
            if r.kind == 0 {
                return Err(format!("rows[{i}].kind: fact kind 0 is reserved"));
            }
            if i > 0 && self.rows[i - 1].kind >= r.kind {
                return Err(format!("rows[{i}]: fact rows are not strictly ascending by kind"));
            }
            validate_builtin_fact_row(r.kind, &r.payload)
                .map_err(|e| format!("rows[{i}].payload: {e}"))?;
        }
        Ok(())
    }

    /// Encodes `self` into canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(
            self.validate().is_ok(),
            "FactBlob::to_bytes of invalid blob: {:?}",
            self.validate()
        );
        let mut e = Encoder::new();
        e.uv(self.format).bytes(&self.file).count(self.rows.len());
        for r in &self.rows {
            e.uv(r.kind).bytes(&r.payload);
        }
        e.into_bytes()
    }

    /// Decodes and validates a `FactBlob` from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<FactBlob, Error> {
        let mut d = Decoder::new(bytes);
        let fmt_at = d.offset();
        let format = d.uv()?;
        if format != FACT_BLOB_FORMAT {
            return Err(Error::new(
                ErrorKind::UnsupportedVersion,
                fmt_at,
                "unsupported FactBlob format",
            ));
        }
        let file_at = d.offset();
        let file = d.bytes()?.to_vec();
        if !is_file_path(&file) {
            return Err(malformed(file_at, "FactBlob file is not a canonical file path"));
        }
        let rows_count_at = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(rows_count_at, "FactBlob has no rows"));
        }
        let mut rows = Vec::with_capacity(n.min(64));
        let mut prev_kind = 0u64;
        for _ in 0..n {
            let entry_at = d.offset();
            let kind = d.uv()?;
            if kind == 0 {
                return Err(malformed(entry_at, "FactBlob row kind 0 is reserved"));
            }
            if kind <= prev_kind {
                return Err(malformed(
                    entry_at,
                    "FactBlob rows are not strictly ascending by kind",
                ));
            }
            let payload_at = d.offset();
            let payload = d.bytes()?.to_vec();
            if let Err(e) = validate_builtin_fact_row_wire(kind, &payload) {
                return Err(Error::new(e.kind, payload_at, e.what));
            }
            prev_kind = kind;
            rows.push(FactRow { kind, payload });
        }
        d.finish()?;
        Ok(FactBlob { format, file, rows })
    }

    /// Content digest `BLAKE3(self.to_bytes())` — the blob's name in the store.
    pub fn content_id(&self) -> Digest {
        content_digest(&self.to_bytes())
    }
}

fn validate_builtin_fact_row(kind: u64, payload: &[u8]) -> Result<(), String> {
    validate_builtin_fact_row_wire(kind, payload).map_err(|e| e.to_string())
}

fn validate_builtin_fact_row_wire(kind: u64, payload: &[u8]) -> Result<(), Error> {
    match kind {
        FACT_KIND_OWNERSHIP => {
            OwnershipFact::from_bytes(payload)?;
        }
        FACT_KIND_DEFINED => {
            DefinedFact::from_bytes(payload)?;
        }
        FACT_KIND_MEMBERS => {
            MembersFact::from_bytes(payload)?;
        }
        FACT_KIND_PRIMARIES => {
            PrimariesFact::from_bytes(payload)?;
        }
        FACT_KIND_EXISTING => {
            ExistingFact::from_bytes(payload)?;
        }
        FACT_KIND_USED_DECLARED_ONLY => {
            UsedDeclaredOnlyFact::from_bytes(payload)?;
        }
        FACT_KIND_NS_WRAP_META => {
            NsWrapMetaFact::from_bytes(payload)?;
        }
        // Unknown future fact kinds (`kind >= 7`) are admitted without error
        // so later packages never require a FactBlob version change.
        _ => {}
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Fact kind 1: OwnershipFact

/// One entity observed in a file under `--from`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OwnershipEntry {
    /// Pre-image `KeyId` of the entity.
    pub key: Digest,
    /// `KeyKind` of the entity.
    pub kind: KeyKind,
    /// `true` iff this declaration makes the entity a dependency entity (S1).
    pub dependency: bool,
    /// `true` iff the entity is its own namespace-scope unit (`09` §2); `false` for a
    /// class member the digest lists (a member specialisation such as
    /// `template <> template <> int S<int>::mt<int>(int)`), whose unit is its class
    /// (WP-175 fix round 7, SF-G2). Encoded as bit 1 of the flags byte, set when
    /// `false`, so a blob written before the bit reads every entry as a unit.
    pub is_unit: bool,
    /// The fold key of the namespace-scope unit whose text writes the entity, for an
    /// entry that is no unit of its own (`is_unit == false`) when the extractor knows it
    /// (an anonymous union's member: the union's; a member specialisation: its class's).
    /// Policy resolution maps an entry naming such an entity to this unit (WP-175 fix
    /// round 9, SF-I2). Encoded after the flags byte, which sets bit 2 when present; a
    /// blob written before the field has none. `None` when `is_unit`.
    pub unit: Option<Digest>,
    /// Qualified display name (for policy resolution and diagnostics).
    pub name: String,
    /// Enclosing namespace path (or own path for a namespace), for `stay-namespace`.
    pub namespace_path: Vec<Vec<u8>>,
}

/// Built-in fact kind 1 (`FACT_KIND_OWNERSHIP`): ownership of entities under `--from`,
/// split into program-wide entities (keyed by `KeyId`) and TU-local / internal-linkage
/// entities (keyed by `(KeyId, declaring_file)` as `ExistingFact::local` is; MF-B).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OwnershipFact {
    /// Program-wide entities, strictly ascending by `key`.
    pub entities: Vec<OwnershipEntry>,
    /// Internal-linkage / unnamed-namespace entities declared in this blob's file,
    /// strictly ascending by `key`, disjoint from `entities`.
    pub local: Vec<OwnershipEntry>,
}

fn validate_ownership_list(
    list: &[OwnershipEntry],
    not_sorted_msg: &'static str,
) -> Result<(), &'static str> {
    for (i, e) in list.iter().enumerate() {
        if e.name.is_empty() {
            return Err("OwnershipEntry has an empty name");
        }
        if e.is_unit && e.unit.is_some() {
            return Err("OwnershipEntry names a unit for an entity that is one");
        }
        if e.namespace_path.iter().any(|c| c.is_empty() || c.contains(&0)) {
            return Err("OwnershipEntry has an invalid namespace_path component");
        }
        if i > 0 && list[i - 1].key >= e.key {
            return Err(not_sorted_msg);
        }
    }
    Ok(())
}

fn encode_ownership_list(e: &mut Encoder, list: &[OwnershipEntry]) {
    e.count(list.len());
    for ent in list {
        e.digest(&ent.key);
        ent.kind.encode(e);
        let flags = u8::from(ent.dependency)
            | (u8::from(!ent.is_unit) << 1)
            | (u8::from(ent.unit.is_some()) << 2);
        e.u8(flags);
        if let Some(unit) = &ent.unit {
            e.digest(unit);
        }
        e.str(&ent.name).count(ent.namespace_path.len());
        for comp in &ent.namespace_path {
            e.bytes(comp);
        }
    }
}

fn decode_ownership_list(
    d: &mut Decoder<'_>,
    not_sorted_msg: &'static str,
) -> Result<Vec<OwnershipEntry>, Error> {
    let n = d.count()?;
    let mut list: Vec<OwnershipEntry> = Vec::with_capacity(n.min(1024));
    for i in 0..n {
        let entry_at = d.offset();
        let key = d.digest()?;
        let kind = KeyKind::decode(d)?;
        let dep_at = d.offset();
        let flags = d.u8()?;
        if flags > 7 {
            return Err(malformed(dep_at, "OwnershipEntry flags byte has a bit above 2 set"));
        }
        let dependency = flags & 1 != 0;
        let is_unit = flags & 2 == 0;
        if is_unit && flags & 4 != 0 {
            return Err(malformed(dep_at, "OwnershipEntry names a unit for an entity that is one"));
        }
        let unit = if flags & 4 != 0 { Some(d.digest()?) } else { None };
        let name_at = d.offset();
        let name = d.str()?.to_owned();
        if name.is_empty() {
            return Err(malformed(name_at, "OwnershipEntry has an empty name"));
        }
        let path_n = d.count()?;
        let mut namespace_path = Vec::with_capacity(path_n.min(32));
        for _ in 0..path_n {
            let comp_at = d.offset();
            let comp = d.bytes()?.to_vec();
            if comp.is_empty() || comp.contains(&0) {
                return Err(malformed(
                    comp_at,
                    "OwnershipEntry has an invalid namespace_path component",
                ));
            }
            namespace_path.push(comp);
        }
        if i > 0 && list[i - 1].key >= key {
            return Err(malformed(entry_at, not_sorted_msg));
        }
        list.push(OwnershipEntry { key, kind, dependency, is_unit, unit, name, namespace_path });
    }
    Ok(list)
}

impl OwnershipFact {
    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.entities.is_empty() && self.local.is_empty() {
            return Err("OwnershipFact has no entities");
        }
        validate_ownership_list(
            &self.entities,
            "OwnershipFact entities are not strictly ascending by key",
        )?;
        validate_ownership_list(
            &self.local,
            "OwnershipFact local entries are not strictly ascending by key",
        )?;
        for e in &self.local {
            if self.entities.binary_search_by_key(&e.key, |x| x.key).is_ok() {
                return Err("OwnershipFact entities and local are not disjoint");
            }
        }
        Ok(())
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        encode_ownership_list(&mut e, &self.entities);
        encode_ownership_list(&mut e, &self.local);
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<OwnershipFact, Error> {
        let mut d = Decoder::new(bytes);
        let entities = decode_ownership_list(
            &mut d,
            "OwnershipFact entities are not strictly ascending by key",
        )?;
        let local_at = d.offset();
        let local = decode_ownership_list(
            &mut d,
            "OwnershipFact local entries are not strictly ascending by key",
        )?;
        d.finish()?;
        if entities.is_empty() && local.is_empty() {
            return Err(malformed(0, "OwnershipFact has no entities"));
        }
        for e in &local {
            if entities.binary_search_by_key(&e.key, |x| x.key).is_ok() {
                return Err(malformed(
                    local_at,
                    "OwnershipFact entities and local are not disjoint",
                ));
            }
        }
        Ok(OwnershipFact { entities, local })
    }

    /// Wraps as a [`FactRow`].
    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_OWNERSHIP, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Fact kind 2: DefinedFact

/// One declared-only class member observed in an owned file (`09` §4 S2).
///
/// A class member is not a unit: S2 on `member` holds its enclosing
/// namespace-scope class `unit` iff `is_virtual` is true or some observer
/// uses `member` (or has an incomplete use record).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeclaredOnlyMember {
    /// Pre-image `KeyId` of the class member (method, ctor, dtor, conversion or static var).
    pub member: Digest,
    /// Pre-image `KeyId` of its enclosing namespace-scope class unit (`09` §2).
    pub unit: Digest,
    /// `true` iff the member is virtual (explicitly or overriding a base virtual).
    pub is_virtual: bool,
}

/// Built-in fact kind 2 (`FACT_KIND_DEFINED`): definitions and non-defining
/// declarations observed in an owned file (S2).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DefinedFact {
    /// Strictly ascending keys defined in this file (namespace-scope entities and class members).
    pub defined: Vec<Digest>,
    /// Strictly ascending namespace-scope keys declared without definition in this file;
    /// disjoint from `defined`.
    pub declared_only: Vec<Digest>,
    /// Strictly ascending by `member` declared-only class members in this file;
    /// `member` disjoint from `defined` and `declared_only`, and `member != unit`.
    pub declared_only_members: Vec<DeclaredOnlyMember>,
}

impl DefinedFact {
    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.defined.is_empty()
            && self.declared_only.is_empty()
            && self.declared_only_members.is_empty()
        {
            return Err("DefinedFact is empty");
        }
        if self.defined.windows(2).any(|w| w[0] >= w[1]) {
            return Err("DefinedFact defined is not strictly ascending");
        }
        if self.declared_only.windows(2).any(|w| w[0] >= w[1]) {
            return Err("DefinedFact declared_only is not strictly ascending");
        }
        if self.declared_only.iter().any(|k| self.defined.binary_search(k).is_ok()) {
            return Err("DefinedFact defined and declared_only are not disjoint");
        }
        for (i, m) in self.declared_only_members.iter().enumerate() {
            if m.member == m.unit {
                return Err("DeclaredOnlyMember member equals unit");
            }
            if i > 0 && self.declared_only_members[i - 1].member >= m.member {
                return Err(
                    "DefinedFact declared_only_members is not strictly ascending by member",
                );
            }
            if self.defined.binary_search(&m.member).is_ok()
                || self.declared_only.binary_search(&m.member).is_ok()
            {
                return Err("DefinedFact declared_only_members overlaps defined or declared_only");
            }
        }
        Ok(())
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        e.count(self.defined.len());
        for k in &self.defined {
            e.digest(k);
        }
        e.count(self.declared_only.len());
        for k in &self.declared_only {
            e.digest(k);
        }
        e.count(self.declared_only_members.len());
        for m in &self.declared_only_members {
            e.digest(&m.member).digest(&m.unit).u8(u8::from(m.is_virtual));
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<DefinedFact, Error> {
        let mut d = Decoder::new(bytes);
        let n = d.count()?;
        let mut defined = Vec::with_capacity(n.min(1024));
        for i in 0..n {
            let at = d.offset();
            let k = d.digest()?;
            if i > 0 && defined[i - 1] >= k {
                return Err(malformed(at, "DefinedFact defined is not strictly ascending"));
            }
            defined.push(k);
        }
        let m = d.count()?;
        let mut declared_only = Vec::with_capacity(m.min(1024));
        for i in 0..m {
            let at = d.offset();
            let k = d.digest()?;
            if i > 0 && declared_only[i - 1] >= k {
                return Err(malformed(at, "DefinedFact declared_only is not strictly ascending"));
            }
            if defined.binary_search(&k).is_ok() {
                return Err(malformed(
                    at,
                    "DefinedFact defined and declared_only are not disjoint",
                ));
            }
            declared_only.push(k);
        }
        let dm = d.count()?;
        let mut declared_only_members: Vec<DeclaredOnlyMember> = Vec::with_capacity(dm.min(1024));
        for i in 0..dm {
            let at = d.offset();
            let member = d.digest()?;
            let unit = d.digest()?;
            let virt_at = d.offset();
            let is_virtual = match d.u8()? {
                0 => false,
                1 => true,
                _ => return Err(malformed(virt_at, "boolean byte is not 0 or 1")),
            };
            if member == unit {
                return Err(malformed(at, "DeclaredOnlyMember member equals unit"));
            }
            if i > 0 && declared_only_members[i - 1].member >= member {
                return Err(malformed(
                    at,
                    "DefinedFact declared_only_members is not strictly ascending by member",
                ));
            }
            if defined.binary_search(&member).is_ok()
                || declared_only.binary_search(&member).is_ok()
            {
                return Err(malformed(
                    at,
                    "DefinedFact declared_only_members overlaps defined or declared_only",
                ));
            }
            declared_only_members.push(DeclaredOnlyMember { member, unit, is_virtual });
        }
        d.finish()?;
        if defined.is_empty() && declared_only.is_empty() && declared_only_members.is_empty() {
            return Err(malformed(0, "DefinedFact is empty"));
        }
        Ok(DefinedFact { defined, declared_only, declared_only_members })
    }

    /// Wraps as a [`FactRow`].
    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_DEFINED, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Fact kind 3: MembersFact

/// What kind of barrier separates runs inside a namespace opening.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum BarrierKind {
    /// Any preprocessor directive other than `#include` (e.g. `#if`, `#else`, `#endif`, `#define`).
    Directive = 1,
    /// An `#include` directive at member level.
    Include = 2,
    /// A macro expansion at member level.
    MacroExpansion = 3,
    /// An unrecognised or non-unit declaration (e.g. `static_assert`, `extern "C"`).
    Unrecognised = 4,
    /// A skipped conditional group (`#if 0 … #endif` or inactive branch).
    SkippedGroup = 5,
    /// A namespace under `from` whose text is not within one inclusion of one file
    /// (`open.h` = `namespace v2 {`, `close.h` = `}`; WP-175 fix round 6): on its
    /// enclosing opening at the part of its text in this file (its units are recorded
    /// there, never at their own spans), and on every opening inside it over the whole
    /// body. The fold keeps the root whole.
    ForeignOpening = 6,
    /// A member whose first and last tokens lie in different conditional groups, or
    /// either inside a conditional directive line (WP-194 fix round 2): over the
    /// member's span. No wrap may serve it (`09` §5.3 `conditional_split`).
    ConditionalSplit = 7,
}

impl BarrierKind {
    pub const fn code(self) -> u64 {
        self as u64
    }

    pub const fn from_code(code: u64) -> Option<BarrierKind> {
        match code {
            1 => Some(BarrierKind::Directive),
            2 => Some(BarrierKind::Include),
            3 => Some(BarrierKind::MacroExpansion),
            4 => Some(BarrierKind::Unrecognised),
            5 => Some(BarrierKind::SkippedGroup),
            6 => Some(BarrierKind::ForeignOpening),
            7 => Some(BarrierKind::ConditionalSplit),
            _ => None,
        }
    }
}

/// One member unit declared directly inside a namespace opening.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemberUnit {
    /// File byte offset of the start of the declaration.
    pub lo: u64,
    /// File byte offset immediately after the end of the declaration (`lo < hi`).
    pub hi: u64,
    /// Pre-image entity `KeyId`.
    pub key: Digest,
}

/// One run-ending barrier inside a namespace opening (`body_lo <= lo <= hi <= body_hi`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemberBarrier {
    pub lo: u64,
    pub hi: u64,
    pub kind: BarrierKind,
}

/// A unit under `--from` written at member level in an opening that has no unit key
/// (`slip_digest::query::NoKey::Indeterminate`, or a TU-local unit whose declaration is in
/// no file; WP-175 fix round 10): nothing can requalify or track its uses, so it must not
/// move. The fold pins the root opening that holds it (`refuse(unkeyed_unit)`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnkeyedUnit {
    /// The member span its text is recorded at (its own, an `#include` directive's, a
    /// linkage block's, a macro invocation's, a foreign home's): `body_lo <= lo < hi <= body_hi`.
    pub lo: u64,
    pub hi: u64,
    /// The unit's qualified display name (not empty).
    pub name: String,
    /// Why it has no key (the digest's cause), for the plan.
    pub cause: String,
}

/// One namespace opening under `--from` observed in a file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent facts of one opening, each its own wire bit"
)]
pub struct NamespaceOpening {
    /// Full namespace path opened (e.g. `["legacy"]` or `["legacy", "detail"]`).
    pub namespace_path: Vec<Vec<u8>>,
    /// Whether this opening has the `inline` keyword.
    pub is_inline: bool,
    /// Whether some of the opening's tokens (its name, its braces) are written by a macro,
    /// and every such token is spelled in an owned file: an owned
    /// `#define BEGIN_NS namespace legacy {` (`09` §9.3 row 1), whose block is renamed
    /// through the macro body's vote, so macro-written braces refuse nothing on their own
    /// (WP-175 fix round 9, N3). Encoded as bit 1 of the `is_inline` byte, so a blob
    /// written before the bit reads `false`, the refusing reading.
    pub owned_macro: bool,
    /// File byte offset of the start of the opening (`namespace` / `inline`).
    pub open_offset: u64,
    /// File byte offset immediately after `{`.
    pub body_lo: u64,
    /// File byte offset of `}`.
    pub body_hi: u64,
    /// File byte offset immediately after `}`.
    pub close_offset: u64,
    /// Member units, strictly ascending by `(lo, hi, key)`.
    pub members: Vec<MemberUnit>,
    /// Member-level barriers, strictly ascending by `(lo, hi, kind)`.
    pub barriers: Vec<MemberBarrier>,
    /// True when any skipped conditional group lies at member level inside this opening.
    pub has_skipped_group: bool,
    /// True when this opening's enclosing root opening under `--from` lies in an
    /// includer file rather than this file (`09` §5.3 `include_split`, N2).
    pub in_included_root: bool,
    /// Units with no unit key written at member level, strictly ascending (WP-175 fix
    /// round 10). Each span also carries an `unrecognised` barrier.
    pub unkeyed: Vec<UnkeyedUnit>,
}

/// Built-in fact kind 3 (`FACT_KIND_MEMBERS`): namespace openings and members.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MembersFact {
    /// Strictly ascending by `(open_offset, namespace_path, in_included_root)`:
    /// one entry per distinct view of an opening in this observer (MF1: the
    /// members of every inclusion with that view are unioned). Views whose
    /// path is not under `from` (an owned opening included inside another
    /// namespace, MF2) carry no members and no barriers.
    pub openings: Vec<NamespaceOpening>,
    /// Units under `from` declared in this file **outside any opening** under
    /// `from` (a qualified file-scope declaration such as
    /// `template <> struct legacy::P<int> {};` or `void legacy::C::f() {}`):
    /// strictly ascending keys (status `outside_opening`, `09` §5.1 M5;
    /// their rendering is R7's requalification of the declarator).
    pub outside: Vec<Digest>,
}

/// Ordering key of a [`NamespaceOpening`] inside a [`MembersFact`].
fn opening_order(op: &NamespaceOpening) -> (u64, &[Vec<u8>], bool) {
    (op.open_offset, op.namespace_path.as_slice(), op.in_included_root)
}

impl MembersFact {
    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.openings.is_empty() && self.outside.is_empty() {
            return Err("MembersFact has no openings and no outside units");
        }
        for (i, k) in self.outside.iter().enumerate() {
            if i > 0 && self.outside[i - 1] >= *k {
                return Err("MembersFact outside units are not strictly ascending");
            }
        }
        for (i, op) in self.openings.iter().enumerate() {
            if op.namespace_path.is_empty()
                || op.namespace_path.iter().any(|c| c.is_empty() || c.contains(&0))
            {
                return Err("NamespaceOpening has an invalid namespace_path");
            }
            if !(op.open_offset <= op.body_lo
                && op.body_lo <= op.body_hi
                && op.body_hi <= op.close_offset)
            {
                return Err("NamespaceOpening offsets are out of order");
            }
            if i > 0 && opening_order(&self.openings[i - 1]) >= opening_order(op) {
                return Err(
                    "MembersFact openings are not strictly ascending by (open_offset, view)",
                );
            }
            for (j, m) in op.members.iter().enumerate() {
                if !(op.body_lo <= m.lo && m.lo < m.hi && m.hi <= op.body_hi) {
                    return Err("MemberUnit range is empty or outside opening body");
                }
                if j > 0 && op.members[j - 1] >= *m {
                    return Err("NamespaceOpening members are not strictly ascending");
                }
            }
            for (j, b) in op.barriers.iter().enumerate() {
                if !(op.body_lo <= b.lo && b.lo <= b.hi && b.hi <= op.body_hi) {
                    return Err("MemberBarrier range is outside opening body");
                }
                if j > 0 && op.barriers[j - 1] >= *b {
                    return Err("NamespaceOpening barriers are not strictly ascending");
                }
            }
            for (j, u) in op.unkeyed.iter().enumerate() {
                if !(op.body_lo <= u.lo && u.lo < u.hi && u.hi <= op.body_hi) {
                    return Err("UnkeyedUnit range is empty or outside opening body");
                }
                if u.name.is_empty() {
                    return Err("UnkeyedUnit has an empty name");
                }
                if j > 0 && op.unkeyed[j - 1] >= *u {
                    return Err("NamespaceOpening unkeyed units are not strictly ascending");
                }
            }
        }
        Ok(())
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        e.count(self.openings.len());
        for op in &self.openings {
            e.count(op.namespace_path.len());
            for comp in &op.namespace_path {
                e.bytes(comp);
            }
            e.u8(u8::from(op.is_inline) | (u8::from(op.owned_macro) << 1))
                .uv(op.open_offset)
                .uv(op.body_lo)
                .uv(op.body_hi)
                .uv(op.close_offset)
                .count(op.members.len());
            for m in &op.members {
                e.uv(m.lo).uv(m.hi).digest(&m.key);
            }
            e.count(op.barriers.len());
            for b in &op.barriers {
                e.uv(b.lo).uv(b.hi).uv(b.kind.code());
            }
            e.u8(u8::from(op.has_skipped_group)).u8(u8::from(op.in_included_root));
            e.count(op.unkeyed.len());
            for u in &op.unkeyed {
                e.uv(u.lo).uv(u.hi).str(&u.name).str(&u.cause);
            }
        }
        e.count(self.outside.len());
        for k in &self.outside {
            e.digest(k);
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    #[allow(
        clippy::too_many_lines,
        reason = "decodes and validates all opening fields in one pass"
    )]
    pub fn from_bytes(bytes: &[u8]) -> Result<MembersFact, Error> {
        let mut d = Decoder::new(bytes);
        let list_at = d.offset();
        let n = d.count()?;
        let mut openings: Vec<NamespaceOpening> = Vec::with_capacity(n.min(256));
        for i in 0..n {
            let op_at = d.offset();
            let pn = d.count()?;
            if pn == 0 {
                return Err(malformed(op_at, "NamespaceOpening has an empty namespace_path"));
            }
            let mut namespace_path = Vec::with_capacity(pn.min(32));
            for _ in 0..pn {
                let comp_at = d.offset();
                let comp = d.bytes()?.to_vec();
                if comp.is_empty() || comp.contains(&0) {
                    return Err(malformed(
                        comp_at,
                        "NamespaceOpening has an invalid path component",
                    ));
                }
                namespace_path.push(comp);
            }
            let inl_at = d.offset();
            let opening_flags = d.u8()?;
            if opening_flags > 3 {
                return Err(malformed(inl_at, "NamespaceOpening flags byte has a bit above 1 set"));
            }
            let is_inline = opening_flags & 1 != 0;
            let owned_macro = opening_flags & 2 != 0;
            let open_offset = d.uv()?;
            let body_lo = d.uv()?;
            let body_hi = d.uv()?;
            let close_offset = d.uv()?;
            if !(open_offset <= body_lo && body_lo <= body_hi && body_hi <= close_offset) {
                return Err(malformed(op_at, "NamespaceOpening offsets are out of order"));
            }
            let mn = d.count()?;
            let mut members = Vec::with_capacity(mn.min(512));
            for j in 0..mn {
                let m_at = d.offset();
                let lo = d.uv()?;
                let hi = d.uv()?;
                let key = d.digest()?;
                if !(body_lo <= lo && lo < hi && hi <= body_hi) {
                    return Err(malformed(
                        m_at,
                        "MemberUnit range is empty or outside opening body",
                    ));
                }
                let unit = MemberUnit { lo, hi, key };
                if j > 0 && members[j - 1] >= unit {
                    return Err(malformed(
                        m_at,
                        "NamespaceOpening members are not strictly ascending",
                    ));
                }
                members.push(unit);
            }
            let bn = d.count()?;
            let mut barriers = Vec::with_capacity(bn.min(256));
            for j in 0..bn {
                let b_at = d.offset();
                let lo = d.uv()?;
                let hi = d.uv()?;
                let kind_at = d.offset();
                let kind = BarrierKind::from_code(d.uv()?)
                    .ok_or_else(|| malformed(kind_at, "unlisted BarrierKind value"))?;
                if !(body_lo <= lo && lo <= hi && hi <= body_hi) {
                    return Err(malformed(b_at, "MemberBarrier range is outside opening body"));
                }
                let barrier = MemberBarrier { lo, hi, kind };
                if j > 0 && barriers[j - 1] >= barrier {
                    return Err(malformed(
                        b_at,
                        "NamespaceOpening barriers are not strictly ascending",
                    ));
                }
                barriers.push(barrier);
            }
            let skip_at = d.offset();
            let has_skipped_group = match d.u8()? {
                0 => false,
                1 => true,
                _ => return Err(malformed(skip_at, "boolean byte is not 0 or 1")),
            };
            let inc_root_at = d.offset();
            let in_included_root = match d.u8()? {
                0 => false,
                1 => true,
                _ => return Err(malformed(inc_root_at, "boolean byte is not 0 or 1")),
            };
            let un = d.count()?;
            let mut unkeyed: Vec<UnkeyedUnit> = Vec::with_capacity(un.min(64));
            for j in 0..un {
                let u_at = d.offset();
                let lo = d.uv()?;
                let hi = d.uv()?;
                let name = d.str()?.to_owned();
                let cause = d.str()?.to_owned();
                if !(body_lo <= lo && lo < hi && hi <= body_hi) {
                    return Err(malformed(
                        u_at,
                        "UnkeyedUnit range is empty or outside opening body",
                    ));
                }
                if name.is_empty() {
                    return Err(malformed(u_at, "UnkeyedUnit has an empty name"));
                }
                let u = UnkeyedUnit { lo, hi, name, cause };
                if j > 0 && unkeyed[j - 1] >= u {
                    return Err(malformed(
                        u_at,
                        "NamespaceOpening unkeyed units are not strictly ascending",
                    ));
                }
                unkeyed.push(u);
            }
            let op = NamespaceOpening {
                namespace_path,
                is_inline,
                owned_macro,
                open_offset,
                body_lo,
                body_hi,
                close_offset,
                members,
                barriers,
                has_skipped_group,
                in_included_root,
                unkeyed,
            };
            if i > 0 && opening_order(&openings[i - 1]) >= opening_order(&op) {
                return Err(malformed(
                    op_at,
                    "MembersFact openings are not strictly ascending by (open_offset, view)",
                ));
            }
            openings.push(op);
        }
        let on = d.count()?;
        let mut outside: Vec<Digest> = Vec::with_capacity(on.min(1024));
        for i in 0..on {
            let k_at = d.offset();
            let k = d.digest()?;
            if i > 0 && outside[i - 1] >= k {
                return Err(malformed(
                    k_at,
                    "MembersFact outside units are not strictly ascending",
                ));
            }
            outside.push(k);
        }
        if openings.is_empty() && outside.is_empty() {
            return Err(malformed(list_at, "MembersFact has no openings and no outside units"));
        }
        d.finish()?;
        Ok(MembersFact { openings, outside })
    }

    /// Wraps as a [`FactRow`].
    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_MEMBERS, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Fact kind 4: PrimariesFact

/// One S7 link: `dependent` stays whenever `primary` stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PrimaryLink {
    /// The specialisation, partial specialisation, deduction guide or explicit
    /// instantiation (or member / chained dependent).
    pub dependent: Digest,
    /// The primary template (or parent primary) it is tied to.
    pub primary: Digest,
}

/// Built-in fact kind 4 (`FACT_KIND_PRIMARIES`): S7 template dependency edges.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PrimariesFact {
    /// Non-empty, strictly ascending by `(dependent, primary)`, no self-loops.
    pub links: Vec<PrimaryLink>,
}

impl PrimariesFact {
    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.links.is_empty() {
            return Err("PrimariesFact has no links");
        }
        for (i, l) in self.links.iter().enumerate() {
            if l.dependent == l.primary {
                return Err("PrimaryLink is a self-loop");
            }
            if i > 0 && self.links[i - 1] >= *l {
                return Err("PrimariesFact links are not strictly ascending");
            }
        }
        Ok(())
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        e.count(self.links.len());
        for l in &self.links {
            e.digest(&l.dependent).digest(&l.primary);
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<PrimariesFact, Error> {
        let mut d = Decoder::new(bytes);
        let list_at = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(list_at, "PrimariesFact has no links"));
        }
        let mut links = Vec::with_capacity(n.min(1024));
        for i in 0..n {
            let at = d.offset();
            let dependent = d.digest()?;
            let primary = d.digest()?;
            if dependent == primary {
                return Err(malformed(at, "PrimaryLink is a self-loop"));
            }
            let link = PrimaryLink { dependent, primary };
            if i > 0 && links[i - 1] >= link {
                return Err(malformed(at, "PrimariesFact links are not strictly ascending"));
            }
            links.push(link);
        }
        d.finish()?;
        Ok(PrimariesFact { links })
    }

    /// Wraps as a [`FactRow`].
    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_PRIMARIES, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Fact kind 5: ExistingFact

/// One entity already declared under `--to` (WP-144 resident).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExistingEntry {
    /// Pre-image `KeyId` under `--to`.
    pub key: Digest,
    /// `KeyKind` of the entity.
    pub kind: KeyKind,
    /// Display name (for diagnostics and S5 collision checks).
    pub name: String,
}

/// Built-in fact kind 5 (`FACT_KIND_EXISTING`): entities already declared under
/// `--to`, split into program-wide (keyed by `KeyId`) and local (keyed by
/// `(KeyId, file)` per WP-144).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExistingFact {
    /// Strictly ascending by `key`.
    pub program_wide: Vec<ExistingEntry>,
    /// Strictly ascending by `key`, disjoint from `program_wide`.
    pub local: Vec<ExistingEntry>,
}

impl ExistingFact {
    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.program_wide.is_empty() && self.local.is_empty() {
            return Err("ExistingFact is empty");
        }
        for (i, e) in self.program_wide.iter().enumerate() {
            if e.name.is_empty() {
                return Err("ExistingEntry has an empty name");
            }
            if i > 0 && self.program_wide[i - 1].key >= e.key {
                return Err("ExistingFact program_wide is not strictly ascending by key");
            }
        }
        for (i, e) in self.local.iter().enumerate() {
            if e.name.is_empty() {
                return Err("ExistingEntry has an empty name");
            }
            if i > 0 && self.local[i - 1].key >= e.key {
                return Err("ExistingFact local is not strictly ascending by key");
            }
            if self.program_wide.binary_search_by_key(&e.key, |x| x.key).is_ok() {
                return Err("ExistingFact program_wide and local are not disjoint");
            }
        }
        Ok(())
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        e.count(self.program_wide.len());
        for ent in &self.program_wide {
            e.digest(&ent.key);
            ent.kind.encode(&mut e);
            e.str(&ent.name);
        }
        e.count(self.local.len());
        for ent in &self.local {
            e.digest(&ent.key);
            ent.kind.encode(&mut e);
            e.str(&ent.name);
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<ExistingFact, Error> {
        let mut d = Decoder::new(bytes);
        let n = d.count()?;
        let mut program_wide: Vec<ExistingEntry> = Vec::with_capacity(n.min(1024));
        for i in 0..n {
            let at = d.offset();
            let key = d.digest()?;
            let kind = KeyKind::decode(&mut d)?;
            let name_at = d.offset();
            let name = d.str()?.to_owned();
            if name.is_empty() {
                return Err(malformed(name_at, "ExistingEntry has an empty name"));
            }
            if i > 0 && program_wide[i - 1].key >= key {
                return Err(malformed(
                    at,
                    "ExistingFact program_wide is not strictly ascending by key",
                ));
            }
            program_wide.push(ExistingEntry { key, kind, name });
        }
        let m = d.count()?;
        let mut local: Vec<ExistingEntry> = Vec::with_capacity(m.min(1024));
        for i in 0..m {
            let at = d.offset();
            let key = d.digest()?;
            let kind = KeyKind::decode(&mut d)?;
            let name_at = d.offset();
            let name = d.str()?.to_owned();
            if name.is_empty() {
                return Err(malformed(name_at, "ExistingEntry has an empty name"));
            }
            if i > 0 && local[i - 1].key >= key {
                return Err(malformed(at, "ExistingFact local is not strictly ascending by key"));
            }
            if program_wide.binary_search_by_key(&key, |x| x.key).is_ok() {
                return Err(malformed(at, "ExistingFact program_wide and local are not disjoint"));
            }
            local.push(ExistingEntry { key, kind, name });
        }
        d.finish()?;
        if program_wide.is_empty() && local.is_empty() {
            return Err(malformed(0, "ExistingFact is empty"));
        }
        Ok(ExistingFact { program_wide, local })
    }

    /// Wraps as a [`FactRow`].
    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_EXISTING, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Fact kind 6: UsedDeclaredOnlyFact (`09` §4 S2, SF2)

/// Built-in fact kind 6 (`FACT_KIND_USED_DECLARED_ONLY`): declared-only class
/// members used (or whose use record is incomplete) in a file/TU (`09` §4 S2).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UsedDeclaredOnlyFact {
    /// Strictly ascending pre-image `KeyId`s of declared-only class members used.
    pub used: Vec<Digest>,
    /// `true` iff this file's use record is incomplete (counts as using every
    /// declared-only member).
    pub incomplete: bool,
}

impl UsedDeclaredOnlyFact {
    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.used.is_empty() && !self.incomplete {
            return Err("UsedDeclaredOnlyFact is empty");
        }
        if self.used.windows(2).any(|w| w[0] >= w[1]) {
            return Err("UsedDeclaredOnlyFact used is not strictly ascending");
        }
        Ok(())
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        e.u8(u8::from(self.incomplete)).count(self.used.len());
        for k in &self.used {
            e.digest(k);
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<UsedDeclaredOnlyFact, Error> {
        let mut d = Decoder::new(bytes);
        let inc_at = d.offset();
        let incomplete = match d.u8()? {
            0 => false,
            1 => true,
            _ => return Err(malformed(inc_at, "boolean byte is not 0 or 1")),
        };
        let n = d.count()?;
        let mut used = Vec::with_capacity(n.min(1024));
        for i in 0..n {
            let at = d.offset();
            let k = d.digest()?;
            if i > 0 && used[i - 1] >= k {
                return Err(malformed(at, "UsedDeclaredOnlyFact used is not strictly ascending"));
            }
            used.push(k);
        }
        d.finish()?;
        if used.is_empty() && !incomplete {
            return Err(malformed(0, "UsedDeclaredOnlyFact is empty"));
        }
        Ok(UsedDeclaredOnlyFact { used, incomplete })
    }

    /// Wraps as a [`FactRow`].
    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_USED_DECLARED_ONLY, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Shard section 40 (`facts`) and section 41 (`consulted`)

/// Section 40 (`facts`) of a map shard (`spec/migrate.md` §3, `spec/model.md` §8):
/// the observer fact and the content digests of this observer's per-file
/// [`FactBlob`]s.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Facts {
    /// The migration rule these facts were collected for.
    pub rule: MigrateRule,
    /// `true` iff preprocessing of this observer completed without error.
    pub pp_complete: bool,
    /// Content digests of this observer's [`FactBlob`]s, strictly ascending.
    pub blobs: Vec<Digest>,
}

/// Section 41 (`consulted`) of a map shard (`spec/migrate.md` §6,
/// `spec/model.md` §8): every basis entry digest this observer queried
/// (positive and negative lookups alike).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Consulted {
    /// The `BasisRoot::root_digest()` this observer planned under.
    pub basis: Digest,
    /// Strictly ascending consulted entry digests.
    pub keys: Vec<Digest>,
}

// ---------------------------------------------------------------------------
// Basis container (`BASI`, version 1) and basis parts (spec/migrate.md §5)

/// One per-file part reference in [`BasisRoot`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BasisFilePartRef {
    /// Canonical path of the owned file ([`is_file_path`]).
    pub file: Vec<u8>,
    /// Content digest of its [`FileBasisPart`] blob.
    pub part: Digest,
}

/// The basis root container, kind `BASI`, version 1 (`spec/migrate.md` §5,
/// `spec/model.md` §5.1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BasisRoot {
    pub rule: MigrateRule,
    pub policy: Policy,
    /// Strictly ascending `ObserverId`s folded into this basis.
    pub observers: Vec<Digest>,
    /// Content digest of [`StaySetPart`].
    pub stay_set: Digest,
    /// Content digest of [`ResidentsPart`].
    pub residents: Digest,
    /// Content digest of [`PinsPart`].
    pub pins: Digest,
    /// One entry per owned file with a non-empty [`FileBasisPart`],
    /// strictly ascending by `file`.
    pub files: Vec<BasisFilePartRef>,
    /// Root-level extension rows from pluggable fold rules, strictly ascending by
    /// `kind` (`>= 1`), covered by [`BasisRoot::root_digest`].
    pub extensions: Vec<FactRow>,
}

impl BasisRoot {
    /// `H("slip.migrate.basis.v1", encode(rule, policy, observers, parts, extensions))`.
    pub fn root_digest(&self) -> Digest {
        let mut e = Encoder::new();
        self.rule.encode(&mut e);
        self.policy.encode(&mut e);
        e.count(self.observers.len());
        for obs in &self.observers {
            e.digest(obs);
        }
        e.digest(&self.stay_set).digest(&self.residents).digest(&self.pins).count(self.files.len());
        for f in &self.files {
            e.bytes(&f.file).digest(&f.part);
        }
        e.count(self.extensions.len());
        for ext in &self.extensions {
            e.uv(ext.kind).bytes(&ext.payload);
        }
        tagged_digest(MIGRATE_BASIS_TAG, e.as_bytes())
    }

    /// Looks up the `FileBasisPart` digest for `file`, if any.
    pub fn file_part(&self, file: &[u8]) -> Option<Digest> {
        self.files
            .binary_search_by(|r| r.file.as_slice().cmp(file))
            .ok()
            .map(|i| self.files[i].part)
    }

    /// Looks up a root-level extension row by `kind`, if any.
    pub fn extension(&self, kind: u64) -> Option<&[u8]> {
        self.extensions
            .binary_search_by_key(&kind, |r| r.kind)
            .ok()
            .map(|i| self.extensions[i].payload.as_slice())
    }
}

/// Why an entity is in the stay set (`09-namespace-migration.md` §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum StayReason {
    S1Dependency = 1,
    S2DeclaredOnly = 2,
    S3Policy = 3,
    S4Adl = 4,
    S5Collision = 5,
    S6Pin = 6,
    S7Primary = 7,
}

impl StayReason {
    pub const fn code(self) -> u64 {
        self as u64
    }

    pub const fn from_code(code: u64) -> Option<StayReason> {
        match code {
            1 => Some(StayReason::S1Dependency),
            2 => Some(StayReason::S2DeclaredOnly),
            3 => Some(StayReason::S3Policy),
            4 => Some(StayReason::S4Adl),
            5 => Some(StayReason::S5Collision),
            6 => Some(StayReason::S6Pin),
            7 => Some(StayReason::S7Primary),
            _ => None,
        }
    }
}

/// One entity in [`StaySetPart`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StayEntry {
    pub key: Digest,
    /// Non-empty, strictly ascending reasons why `key` stays.
    pub reasons: Vec<StayReason>,
}

/// The stay-set part of a basis (`spec/migrate.md` §5.2).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct StaySetPart {
    /// Strictly ascending by `key` (program-wide pre-image `KeyId`s and
    /// file-scoped [`local_unit_key`]s for TU-local units).
    pub entries: Vec<StayEntry>,
    /// Strictly ascending program-wide `kept` list for verification
    /// (`09` §4: program-wide stay set minus all-observer dependencies);
    /// every key is present in `entries`.
    pub kept: Vec<Digest>,
    /// Strictly ascending TU-local `kept` list `(raw_key, declaring_file)`
    /// for owned internal-linkage stayers; each [`local_unit_key`] is present
    /// in `entries`.
    pub local_kept: Vec<LocalResident>,
}

impl StaySetPart {
    /// Looks up `key` in `entries`.
    pub fn get(&self, key: &Digest) -> Option<&[StayReason]> {
        self.entries
            .binary_search_by_key(key, |e| e.key)
            .ok()
            .map(|i| self.entries[i].reasons.as_slice())
    }

    /// Returns `true` iff `key` is in the stay set.
    pub fn contains(&self, key: &Digest) -> bool {
        self.get(key).is_some()
    }

    /// Returns `true` iff TU-local entity `(key, file)` is in the stay set.
    pub fn contains_local(&self, key: &Digest, file: &[u8]) -> bool {
        self.contains(&local_unit_key(key, file))
    }

    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        for (i, e) in self.entries.iter().enumerate() {
            if e.reasons.is_empty() {
                return Err("StayEntry has no reasons");
            }
            if e.reasons.windows(2).any(|w| w[0] >= w[1]) {
                return Err("StayEntry reasons are not strictly ascending");
            }
            if i > 0 && self.entries[i - 1].key >= e.key {
                return Err("StaySetPart entries are not strictly ascending by key");
            }
        }
        for (i, k) in self.kept.iter().enumerate() {
            if i > 0 && self.kept[i - 1] >= *k {
                return Err("StaySetPart kept is not strictly ascending");
            }
            if !self.contains(k) {
                return Err("StaySetPart kept names a key not in entries");
            }
        }
        for (i, l) in self.local_kept.iter().enumerate() {
            if !is_file_path(&l.file) {
                return Err("StaySetPart local_kept file is not a canonical file path");
            }
            if i > 0 && self.local_kept[i - 1] >= *l {
                return Err("StaySetPart local_kept is not strictly ascending");
            }
            if !self.contains(&local_unit_key(&l.key, &l.file)) {
                return Err("StaySetPart local_kept names a key not in entries");
            }
        }
        Ok(())
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        e.uv(BASIS_PART_FORMAT).count(self.entries.len());
        for ent in &self.entries {
            e.digest(&ent.key).count(ent.reasons.len());
            for r in &ent.reasons {
                e.uv(r.code());
            }
        }
        e.count(self.kept.len());
        for k in &self.kept {
            e.digest(k);
        }
        e.count(self.local_kept.len());
        for l in &self.local_kept {
            e.digest(&l.key).bytes(&l.file);
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<StaySetPart, Error> {
        let mut d = Decoder::new(bytes);
        let fmt_at = d.offset();
        if d.uv()? != BASIS_PART_FORMAT {
            return Err(Error::new(
                ErrorKind::UnsupportedVersion,
                fmt_at,
                "unsupported StaySetPart format",
            ));
        }
        let n = d.count()?;
        let mut entries: Vec<StayEntry> = Vec::with_capacity(n.min(1024));
        for i in 0..n {
            let at = d.offset();
            let key = d.digest()?;
            let reason_count_at = d.offset();
            let rn = d.count()?;
            if rn == 0 {
                return Err(malformed(reason_count_at, "StayEntry has no reasons"));
            }
            let mut reasons = Vec::with_capacity(rn.min(8));
            for j in 0..rn {
                let item_at = d.offset();
                let r = StayReason::from_code(d.uv()?)
                    .ok_or_else(|| malformed(item_at, "unlisted StayReason value"))?;
                if j > 0 && reasons[j - 1] >= r {
                    return Err(malformed(item_at, "StayEntry reasons are not strictly ascending"));
                }
                reasons.push(r);
            }
            if i > 0 && entries[i - 1].key >= key {
                return Err(malformed(at, "StaySetPart entries are not strictly ascending by key"));
            }
            entries.push(StayEntry { key, reasons });
        }
        let kn = d.count()?;
        let mut kept = Vec::with_capacity(kn.min(1024));
        for i in 0..kn {
            let at = d.offset();
            let k = d.digest()?;
            if i > 0 && kept[i - 1] >= k {
                return Err(malformed(at, "StaySetPart kept is not strictly ascending"));
            }
            if entries.binary_search_by_key(&k, |e| e.key).is_err() {
                return Err(malformed(at, "StaySetPart kept names a key not in entries"));
            }
            kept.push(k);
        }
        let lkn = d.count()?;
        let mut local_kept = Vec::with_capacity(lkn.min(1024));
        for i in 0..lkn {
            let at = d.offset();
            let key = d.digest()?;
            let f_at = d.offset();
            let file = d.bytes()?.to_vec();
            if !is_file_path(&file) {
                return Err(malformed(
                    f_at,
                    "StaySetPart local_kept file is not a canonical file path",
                ));
            }
            let lr = LocalResident { key, file };
            if i > 0 && local_kept[i - 1] >= lr {
                return Err(malformed(at, "StaySetPart local_kept is not strictly ascending"));
            }
            let scoped = local_unit_key(&lr.key, &lr.file);
            if entries.binary_search_by_key(&scoped, |e| e.key).is_err() {
                return Err(malformed(at, "StaySetPart local_kept names a key not in entries"));
            }
            local_kept.push(lr);
        }
        d.finish()?;
        Ok(StaySetPart { entries, kept, local_kept })
    }

    /// Content digest of the encoded part.
    pub fn content_id(&self) -> Digest {
        content_digest(&self.to_bytes())
    }
}

/// One internal-linkage resident in [`ResidentsPart`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalResident {
    pub key: Digest,
    pub file: Vec<u8>,
}

/// The residents part of a basis (`spec/migrate.md` §5.3): entities already in `--to`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ResidentsPart {
    /// Strictly ascending program-wide resident keys (`Declared.existing`).
    pub existing: Vec<Digest>,
    /// Strictly ascending file-local residents (`Declared.existing_local`).
    pub existing_local: Vec<LocalResident>,
}

impl ResidentsPart {
    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.existing.windows(2).any(|w| w[0] >= w[1]) {
            return Err("ResidentsPart existing is not strictly ascending");
        }
        for (i, l) in self.existing_local.iter().enumerate() {
            if !is_file_path(&l.file) {
                return Err("LocalResident file is not a canonical file path");
            }
            if i > 0 && self.existing_local[i - 1] >= *l {
                return Err("ResidentsPart existing_local is not strictly ascending");
            }
        }
        Ok(())
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        e.uv(BASIS_PART_FORMAT).count(self.existing.len());
        for k in &self.existing {
            e.digest(k);
        }
        e.count(self.existing_local.len());
        for l in &self.existing_local {
            e.digest(&l.key).bytes(&l.file);
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<ResidentsPart, Error> {
        let mut d = Decoder::new(bytes);
        let fmt_at = d.offset();
        if d.uv()? != BASIS_PART_FORMAT {
            return Err(Error::new(
                ErrorKind::UnsupportedVersion,
                fmt_at,
                "unsupported ResidentsPart format",
            ));
        }
        let n = d.count()?;
        let mut existing = Vec::with_capacity(n.min(1024));
        for i in 0..n {
            let at = d.offset();
            let k = d.digest()?;
            if i > 0 && existing[i - 1] >= k {
                return Err(malformed(at, "ResidentsPart existing is not strictly ascending"));
            }
            existing.push(k);
        }
        let m = d.count()?;
        let mut existing_local = Vec::with_capacity(m.min(1024));
        for i in 0..m {
            let at = d.offset();
            let key = d.digest()?;
            let f_at = d.offset();
            let file = d.bytes()?.to_vec();
            if !is_file_path(&file) {
                return Err(malformed(f_at, "LocalResident file is not a canonical file path"));
            }
            let lr = LocalResident { key, file };
            if i > 0 && existing_local[i - 1] >= lr {
                return Err(malformed(
                    at,
                    "ResidentsPart existing_local is not strictly ascending",
                ));
            }
            existing_local.push(lr);
        }
        d.finish()?;
        Ok(ResidentsPart { existing, existing_local })
    }

    /// Content digest of the encoded part.
    pub fn content_id(&self) -> Digest {
        content_digest(&self.to_bytes())
    }
}

/// The pins part of a basis (`spec/migrate.md` §5.4): entities pinned by
/// refusals of earlier rounds (S6).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PinsPart {
    /// Strictly ascending pinned entity keys.
    pub pins: Vec<Digest>,
}

impl PinsPart {
    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.pins.windows(2).any(|w| w[0] >= w[1]) {
            return Err("PinsPart pins is not strictly ascending");
        }
        Ok(())
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        e.uv(BASIS_PART_FORMAT).count(self.pins.len());
        for k in &self.pins {
            e.digest(k);
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<PinsPart, Error> {
        let mut d = Decoder::new(bytes);
        let fmt_at = d.offset();
        if d.uv()? != BASIS_PART_FORMAT {
            return Err(Error::new(
                ErrorKind::UnsupportedVersion,
                fmt_at,
                "unsupported PinsPart format",
            ));
        }
        let n = d.count()?;
        let mut pins = Vec::with_capacity(n.min(1024));
        for i in 0..n {
            let at = d.offset();
            let k = d.digest()?;
            if i > 0 && pins[i - 1] >= k {
                return Err(malformed(at, "PinsPart pins is not strictly ascending"));
            }
            pins.push(k);
        }
        d.finish()?;
        Ok(PinsPart { pins })
    }

    /// Content digest of the encoded part.
    pub fn content_id(&self) -> Digest {
        content_digest(&self.to_bytes())
    }
}

/// Disposition of a namespace opening under `09-namespace-migration.md` §5.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum BlockDisposition {
    /// M1: no stayer in any observer -> rename the opening in place.
    AllMovers = 1,
    /// M2: every member stays in every observer and no skipped group -> untouched.
    AllStayers = 2,
    /// M3: mixed (or all stayers with a member-level skipped group) -> rename and wrap runs.
    Mixed = 3,
}

impl BlockDisposition {
    pub const fn code(self) -> u64 {
        self as u64
    }

    pub const fn from_code(code: u64) -> Option<BlockDisposition> {
        match code {
            1 => Some(BlockDisposition::AllMovers),
            2 => Some(BlockDisposition::AllStayers),
            3 => Some(BlockDisposition::Mixed),
            _ => None,
        }
    }
}

/// One maximal run of adjacent stayers in a `Mixed` namespace opening (`09` §5.1 M3).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StayerRun {
    /// Start byte offset of the first stayer in the run.
    pub lo: u64,
    /// End byte offset of the last stayer in the run (`lo < hi`).
    pub hi: u64,
    /// Strictly ascending keys of the stayers covered by this run (non-empty).
    pub keys: Vec<Digest>,
}

/// Why a namespace block or a member span within it cannot be rewritten
/// without pinning (`09-namespace-migration.md` §5.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum BlockRefusalKind {
    /// An owned or rebuilt file included at member level declares both a stayer
    /// and a mover, or an owned included file has a `Mixed` block whose root
    /// opening is in the includer (`09` §5.3 `include_split`).
    IncludeSplit = 1,
    /// Block braces/header or a mixed macro-expanded member/opening come from a
    /// macro body (`09` §5.3 `macro_body`).
    MacroBody = 2,
    /// The root opening holds a unit under `from` with no unit key (an [`UnkeyedUnit`]):
    /// its uses cannot be requalified, so the root keeps its name and its movers are
    /// pinned (WP-175 fix round 10).
    UnkeyedUnit = 3,
}

impl BlockRefusalKind {
    pub const fn code(self) -> u64 {
        self as u64
    }

    pub const fn from_code(code: u64) -> Option<BlockRefusalKind> {
        match code {
            1 => Some(BlockRefusalKind::IncludeSplit),
            2 => Some(BlockRefusalKind::MacroBody),
            3 => Some(BlockRefusalKind::UnkeyedUnit),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            BlockRefusalKind::IncludeSplit => "include_split",
            BlockRefusalKind::MacroBody => "macro_body",
            BlockRefusalKind::UnkeyedUnit => "unkeyed_unit",
        }
    }
}

/// One refusal decided by the fold for a namespace block (`09` §5.3).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockRefusal {
    /// Start byte offset of the refused range (e.g. `#include`, macro invocation, or block).
    pub lo: u64,
    /// End byte offset of the refused range (`lo < hi`).
    pub hi: u64,
    pub kind: BlockRefusalKind,
    /// Strictly ascending pre-image keys of the movers whose pinning would
    /// eliminate this refusal.
    pub pins: Vec<Digest>,
}

/// Folded disposition, runs and refusals for one namespace opening in a file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BlockDecision {
    pub open_offset: u64,
    pub body_lo: u64,
    pub body_hi: u64,
    pub close_offset: u64,
    pub disposition: BlockDisposition,
    /// Maximal stayer runs: for `Mixed`, and (WP-194 fix round 1, ruling 2) for an
    /// `AllStayers` opening whose root is written by an owned macro, which a renaming
    /// expansion of that macro wraps whole (`09` §9.3 row 1). Empty for `AllMovers`.
    pub runs: Vec<StayerRun>,
    /// Block-level and member-level refusals (`include_split`, `macro_body`),
    /// strictly ascending by `(lo, hi, kind)`.
    pub refusals: Vec<BlockRefusal>,
}

/// The per-file basis part (`spec/migrate.md` §5.5): emitted only for files
/// with at least one block decision or extension row.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileBasisPart {
    pub file: Vec<u8>,
    /// Strictly ascending by `open_offset`.
    pub blocks: Vec<BlockDecision>,
    /// Extension rows from pluggable fold rules, strictly ascending by `kind` (`>= 1`).
    pub extensions: Vec<FactRow>,
}

impl FileBasisPart {
    /// Looks up a block decision by `open_offset`.
    pub fn block(&self, open_offset: u64) -> Option<&BlockDecision> {
        self.blocks
            .binary_search_by_key(&open_offset, |b| b.open_offset)
            .ok()
            .map(|i| &self.blocks[i])
    }

    /// Looks up a per-file extension row by `kind`.
    pub fn extension(&self, kind: u64) -> Option<&[u8]> {
        self.extensions
            .binary_search_by_key(&kind, |r| r.kind)
            .ok()
            .map(|i| self.extensions[i].payload.as_slice())
    }

    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if !is_file_path(&self.file) {
            return Err("FileBasisPart file is not a canonical file path");
        }
        if self.blocks.is_empty() && self.extensions.is_empty() {
            return Err("FileBasisPart is empty");
        }
        for (i, b) in self.blocks.iter().enumerate() {
            if !(b.open_offset <= b.body_lo
                && b.body_lo <= b.body_hi
                && b.body_hi <= b.close_offset)
            {
                return Err("BlockDecision offsets are out of order");
            }
            if i > 0 && self.blocks[i - 1].open_offset >= b.open_offset {
                return Err("FileBasisPart blocks are not strictly ascending by open_offset");
            }
            if b.disposition == BlockDisposition::AllMovers && !b.runs.is_empty() {
                return Err("AllMovers BlockDecision carries runs");
            }
            for (j, r) in b.runs.iter().enumerate() {
                if !(b.body_lo <= r.lo && r.lo < r.hi && r.hi <= b.body_hi) {
                    return Err("StayerRun range is empty or outside block body");
                }
                if r.keys.is_empty() {
                    return Err("StayerRun has no keys");
                }
                if r.keys.windows(2).any(|w| w[0] >= w[1]) {
                    return Err("StayerRun keys are not strictly ascending");
                }
                if j > 0 && b.runs[j - 1].hi > r.lo {
                    return Err("BlockDecision runs overlap or are unsorted");
                }
            }
            for (j, rf) in b.refusals.iter().enumerate() {
                if !(b.open_offset <= rf.lo && rf.lo < rf.hi && rf.hi <= b.close_offset) {
                    return Err("BlockRefusal range is empty or outside block");
                }
                if rf.pins.windows(2).any(|w| w[0] >= w[1]) {
                    return Err("BlockRefusal pins are not strictly ascending");
                }
                if j > 0
                    && (b.refusals[j - 1].lo, b.refusals[j - 1].hi, b.refusals[j - 1].kind)
                        >= (rf.lo, rf.hi, rf.kind)
                {
                    return Err("BlockDecision refusals are not strictly ascending");
                }
            }
        }
        for (i, ext) in self.extensions.iter().enumerate() {
            if ext.kind == 0 {
                return Err("FileBasisPart extension kind 0 is reserved");
            }
            if i > 0 && self.extensions[i - 1].kind >= ext.kind {
                return Err("FileBasisPart extensions are not strictly ascending by kind");
            }
        }
        Ok(())
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        e.uv(BASIS_PART_FORMAT).bytes(&self.file).count(self.blocks.len());
        for b in &self.blocks {
            e.uv(b.open_offset)
                .uv(b.body_lo)
                .uv(b.body_hi)
                .uv(b.close_offset)
                .uv(b.disposition.code())
                .count(b.runs.len());
            for r in &b.runs {
                e.uv(r.lo).uv(r.hi).count(r.keys.len());
                for k in &r.keys {
                    e.digest(k);
                }
            }
            e.count(b.refusals.len());
            for rf in &b.refusals {
                e.uv(rf.lo).uv(rf.hi).uv(rf.kind.code()).count(rf.pins.len());
                for p in &rf.pins {
                    e.digest(p);
                }
            }
        }
        e.count(self.extensions.len());
        for ext in &self.extensions {
            e.uv(ext.kind).bytes(&ext.payload);
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    #[allow(
        clippy::too_many_lines,
        reason = "decodes and validates blocks, runs, refusals and extensions in one pass"
    )]
    pub fn from_bytes(bytes: &[u8]) -> Result<FileBasisPart, Error> {
        let mut d = Decoder::new(bytes);
        let fmt_at = d.offset();
        if d.uv()? != BASIS_PART_FORMAT {
            return Err(Error::new(
                ErrorKind::UnsupportedVersion,
                fmt_at,
                "unsupported FileBasisPart format",
            ));
        }
        let f_at = d.offset();
        let file = d.bytes()?.to_vec();
        if !is_file_path(&file) {
            return Err(malformed(f_at, "FileBasisPart file is not a canonical file path"));
        }
        let bn = d.count()?;
        let mut blocks: Vec<BlockDecision> = Vec::with_capacity(bn.min(256));
        for i in 0..bn {
            let b_at = d.offset();
            let open_offset = d.uv()?;
            let body_lo = d.uv()?;
            let body_hi = d.uv()?;
            let close_offset = d.uv()?;
            if !(open_offset <= body_lo && body_lo <= body_hi && body_hi <= close_offset) {
                return Err(malformed(b_at, "BlockDecision offsets are out of order"));
            }
            if i > 0 && blocks[i - 1].open_offset >= open_offset {
                return Err(malformed(
                    b_at,
                    "FileBasisPart blocks are not strictly ascending by open_offset",
                ));
            }
            let disp_at = d.offset();
            let disposition = BlockDisposition::from_code(d.uv()?)
                .ok_or_else(|| malformed(disp_at, "unlisted BlockDisposition value"))?;
            let runs_at = d.offset();
            let rn = d.count()?;
            if disposition == BlockDisposition::AllMovers && rn > 0 {
                return Err(malformed(runs_at, "AllMovers BlockDecision carries runs"));
            }
            let mut runs: Vec<StayerRun> = Vec::with_capacity(rn.min(256));
            for j in 0..rn {
                let r_at = d.offset();
                let lo = d.uv()?;
                let hi = d.uv()?;
                if !(body_lo <= lo && lo < hi && hi <= body_hi) {
                    return Err(malformed(r_at, "StayerRun range is empty or outside block body"));
                }
                let key_count_at = d.offset();
                let kn = d.count()?;
                if kn == 0 {
                    return Err(malformed(key_count_at, "StayerRun has no keys"));
                }
                let mut keys = Vec::with_capacity(kn.min(256));
                for k_idx in 0..kn {
                    let key_item_at = d.offset();
                    let k = d.digest()?;
                    if k_idx > 0 && keys[k_idx - 1] >= k {
                        return Err(malformed(
                            key_item_at,
                            "StayerRun keys are not strictly ascending",
                        ));
                    }
                    keys.push(k);
                }
                if j > 0 && runs[j - 1].hi > lo {
                    return Err(malformed(r_at, "BlockDecision runs overlap or are unsorted"));
                }
                runs.push(StayerRun { lo, hi, keys });
            }
            let rfn = d.count()?;
            let mut refusals: Vec<BlockRefusal> = Vec::with_capacity(rfn.min(64));
            for j in 0..rfn {
                let rf_at = d.offset();
                let lo = d.uv()?;
                let hi = d.uv()?;
                let kind_at = d.offset();
                let kind = BlockRefusalKind::from_code(d.uv()?)
                    .ok_or_else(|| malformed(kind_at, "unlisted BlockRefusalKind value"))?;
                if !(open_offset <= lo && lo < hi && hi <= close_offset) {
                    return Err(malformed(rf_at, "BlockRefusal range is empty or outside block"));
                }
                let pn = d.count()?;
                let mut pins = Vec::with_capacity(pn.min(256));
                for p_idx in 0..pn {
                    let p_at = d.offset();
                    let p = d.digest()?;
                    if p_idx > 0 && pins[p_idx - 1] >= p {
                        return Err(malformed(
                            p_at,
                            "BlockRefusal pins are not strictly ascending",
                        ));
                    }
                    pins.push(p);
                }
                if j > 0
                    && (refusals[j - 1].lo, refusals[j - 1].hi, refusals[j - 1].kind)
                        >= (lo, hi, kind)
                {
                    return Err(malformed(
                        rf_at,
                        "BlockDecision refusals are not strictly ascending",
                    ));
                }
                refusals.push(BlockRefusal { lo, hi, kind, pins });
            }
            blocks.push(BlockDecision {
                open_offset,
                body_lo,
                body_hi,
                close_offset,
                disposition,
                runs,
                refusals,
            });
        }
        let en = d.count()?;
        let mut extensions: Vec<FactRow> = Vec::with_capacity(en.min(64));
        for i in 0..en {
            let e_at = d.offset();
            let kind = d.uv()?;
            if kind == 0 {
                return Err(malformed(e_at, "FileBasisPart extension kind 0 is reserved"));
            }
            if i > 0 && extensions[i - 1].kind >= kind {
                return Err(malformed(
                    e_at,
                    "FileBasisPart extensions are not strictly ascending by kind",
                ));
            }
            let payload = d.bytes()?.to_vec();
            extensions.push(FactRow { kind, payload });
        }
        d.finish()?;
        if blocks.is_empty() && extensions.is_empty() {
            return Err(malformed(0, "FileBasisPart is empty"));
        }
        Ok(FileBasisPart { file, blocks, extensions })
    }

    /// Content digest of the encoded part.
    pub fn content_id(&self) -> Digest {
        content_digest(&self.to_bytes())
    }
}

// ---------------------------------------------------------------------------
// File-scoped local unit keys, consulted digests and lazy BasisLookup (spec/migrate.md §2.2, §6)

/// Computes the file-scoped unit key `H("slip.migrate.local_unit.v1", key ‖ bytes(file))`
/// for a TU-local (internal-linkage or unnamed-namespace) entity declared in `file` (MF-B).
pub fn local_unit_key(key: &Digest, file: &[u8]) -> Digest {
    let mut e = Encoder::new();
    e.digest(key).bytes(file);
    tagged_digest(LOCAL_UNIT_TAG, e.as_bytes())
}

/// Consulted-entry digest for a stay-set lookup of `key`.
pub fn consult_stay_key(key: &Digest) -> Digest {
    tagged_digest(CONSULT_STAY_TAG, key.as_bytes())
}

/// Consulted-entry digest for a program-wide resident lookup of `key`.
pub fn consult_resident_key(key: &Digest) -> Digest {
    tagged_digest(CONSULT_RESIDENT_TAG, key.as_bytes())
}

/// Consulted-entry digest for a file-local resident lookup of `(key, file)`.
pub fn consult_resident_local_key(key: &Digest, file: &[u8]) -> Digest {
    let mut e = Encoder::new();
    e.digest(key).bytes(file);
    tagged_digest(CONSULT_RESIDENT_LOCAL_TAG, e.as_bytes())
}

/// Consulted-entry digest for a pin lookup of `key`.
pub fn consult_pin_key(key: &Digest) -> Digest {
    tagged_digest(CONSULT_PIN_TAG, key.as_bytes())
}

/// Consulted-entry digest for a block disposition lookup of `(file, open_offset)`.
pub fn consult_block_key(file: &[u8], open_offset: u64) -> Digest {
    let mut e = Encoder::new();
    e.bytes(file).uv(open_offset);
    tagged_digest(CONSULT_BLOCK_TAG, e.as_bytes())
}

/// Consulted-entry digest for a per-file extension lookup of `(file, kind)`.
pub fn consult_file_ext_key(file: &[u8], kind: u64) -> Digest {
    let mut e = Encoder::new();
    e.bytes(file).uv(kind);
    tagged_digest(CONSULT_FILE_EXT_TAG, e.as_bytes())
}

/// Consulted-entry digest for a root-level extension lookup of `kind`.
pub fn consult_root_ext_key(kind: u64) -> Digest {
    let mut e = Encoder::new();
    e.uv(kind);
    tagged_digest(CONSULT_ROOT_EXT_TAG, e.as_bytes())
}

/// Loader of content-addressed basis part blobs.
pub trait BasisPartLoader {
    /// Returns the raw bytes of the basis part named by `digest`, verifying
    /// that they exist.
    fn load_part(&self, digest: &Digest) -> Result<Vec<u8>, String>;
}

impl BasisPartLoader for BTreeMap<Digest, Vec<u8>> {
    fn load_part(&self, digest: &Digest) -> Result<Vec<u8>, String> {
        self.get(digest).cloned().ok_or_else(|| format!("missing basis part blob {digest}"))
    }
}

/// Lazy basis query handle used by a map job (`spec/migrate.md` §6).
///
/// Every lookup — **positive or negative** — records its key digest so the
/// next round can determine exactly which observers must be remapped. Per-file
/// parts are loaded on demand only for files actually queried.
pub struct BasisLookup<'a, L: BasisPartLoader> {
    root: &'a BasisRoot,
    loader: &'a L,
    stay_set: Option<StaySetPart>,
    residents: Option<ResidentsPart>,
    pins: Option<PinsPart>,
    files: BTreeMap<Vec<u8>, Option<FileBasisPart>>,
    consulted: BTreeSet<Digest>,
}

impl<L: BasisPartLoader> fmt::Debug for BasisLookup<'_, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BasisLookup")
            .field("basis", &self.root.root_digest())
            .field("loaded_files", &self.files.len())
            .field("consulted", &self.consulted.len())
            .finish_non_exhaustive()
    }
}

impl<'a, L: BasisPartLoader> BasisLookup<'a, L> {
    /// Creates a new lazy lookup handle over `root` backed by `loader`.
    pub fn new(root: &'a BasisRoot, loader: &'a L) -> Self {
        BasisLookup {
            root,
            loader,
            stay_set: None,
            residents: None,
            pins: None,
            files: BTreeMap::new(),
            consulted: BTreeSet::new(),
        }
    }

    /// Loads (once) and returns the stay-set part.
    fn stay_part(&mut self) -> Result<&StaySetPart, String> {
        if self.stay_set.is_none() {
            let bytes = self.loader.load_part(&self.root.stay_set)?;
            if content_digest(&bytes) != self.root.stay_set {
                return Err("basis stay_set part digest mismatch".to_owned());
            }
            let part = StaySetPart::from_bytes(&bytes).map_err(|e| format!("stay_set: {e}"))?;
            self.stay_set = Some(part);
        }
        Ok(self.stay_set.as_ref().expect("just loaded"))
    }

    /// Loads (once) and returns the residents part.
    fn residents_part(&mut self) -> Result<&ResidentsPart, String> {
        if self.residents.is_none() {
            let bytes = self.loader.load_part(&self.root.residents)?;
            if content_digest(&bytes) != self.root.residents {
                return Err("basis residents part digest mismatch".to_owned());
            }
            let part = ResidentsPart::from_bytes(&bytes).map_err(|e| format!("residents: {e}"))?;
            self.residents = Some(part);
        }
        Ok(self.residents.as_ref().expect("just loaded"))
    }

    /// Loads (once) and returns the pins part.
    fn pins_part(&mut self) -> Result<&PinsPart, String> {
        if self.pins.is_none() {
            let bytes = self.loader.load_part(&self.root.pins)?;
            if content_digest(&bytes) != self.root.pins {
                return Err("basis pins part digest mismatch".to_owned());
            }
            let part = PinsPart::from_bytes(&bytes).map_err(|e| format!("pins: {e}"))?;
            self.pins = Some(part);
        }
        Ok(self.pins.as_ref().expect("just loaded"))
    }

    /// Loads (once, only if listed in `root.files`) the per-file part for `file`.
    fn file_part(&mut self, file: &[u8]) -> Result<Option<&FileBasisPart>, String> {
        if !self.files.contains_key(file) {
            let loaded = match self.root.file_part(file) {
                None => None,
                Some(digest) => {
                    let bytes = self.loader.load_part(&digest)?;
                    if content_digest(&bytes) != digest {
                        return Err(format!(
                            "basis file part digest mismatch for {}",
                            String::from_utf8_lossy(file)
                        ));
                    }
                    let part = FileBasisPart::from_bytes(&bytes)
                        .map_err(|e| format!("file basis part: {e}"))?;
                    if part.file != file {
                        return Err("file basis part path does not match root index".to_owned());
                    }
                    Some(part)
                }
            };
            self.files.insert(file.to_vec(), loaded);
        }
        Ok(self.files.get(file).and_then(Option::as_ref))
    }

    /// Queries whether `key` is in the stay set; records the lookup even when `false`.
    pub fn is_stay(&mut self, key: &Digest) -> Result<bool, String> {
        self.consulted.insert(consult_stay_key(key));
        Ok(self.stay_part()?.contains(key))
    }

    /// Queries the stay reasons for `key`; records the lookup even when `None`.
    pub fn stay_reasons(&mut self, key: &Digest) -> Result<Option<Vec<StayReason>>, String> {
        self.consulted.insert(consult_stay_key(key));
        Ok(self.stay_part()?.get(key).map(<[StayReason]>::to_vec))
    }

    /// Queries whether `key` is a program-wide resident; records negative lookups too.
    pub fn is_resident(&mut self, key: &Digest) -> Result<bool, String> {
        self.consulted.insert(consult_resident_key(key));
        Ok(self.residents_part()?.existing.binary_search(key).is_ok())
    }

    /// Queries whether `(key, file)` is a file-local resident; records negative lookups too.
    pub fn is_local_resident(&mut self, key: &Digest, file: &[u8]) -> Result<bool, String> {
        self.consulted.insert(consult_resident_local_key(key, file));
        let part = self.residents_part()?;
        Ok(part
            .existing_local
            .binary_search_by(|r| r.key.cmp(key).then(r.file.as_slice().cmp(file)))
            .is_ok())
    }

    /// Queries whether `key` is pinned; records negative lookups too.
    pub fn is_pinned(&mut self, key: &Digest) -> Result<bool, String> {
        self.consulted.insert(consult_pin_key(key));
        Ok(self.pins_part()?.pins.binary_search(key).is_ok())
    }

    /// Queries the block decision at `(file, open_offset)`, loading ONLY
    /// `file`'s part; records negative lookups too.
    pub fn block_decision(
        &mut self,
        file: &[u8],
        open_offset: u64,
    ) -> Result<Option<BlockDecision>, String> {
        self.consulted.insert(consult_block_key(file, open_offset));
        Ok(self.file_part(file)?.and_then(|p| p.block(open_offset).cloned()))
    }

    /// Queries per-file extension row `kind` of `file`, loading ONLY `file`'s
    /// part; records negative lookups too.
    pub fn file_extension(&mut self, file: &[u8], kind: u64) -> Result<Option<Vec<u8>>, String> {
        self.consulted.insert(consult_file_ext_key(file, kind));
        Ok(self.file_part(file)?.and_then(|p| p.extension(kind).map(<[u8]>::to_vec)))
    }

    /// Queries root-level extension row `kind` of the basis; records negative lookups too.
    pub fn root_extension(&mut self, kind: u64) -> Option<&'a [u8]> {
        self.consulted.insert(consult_root_ext_key(kind));
        self.root.extension(kind)
    }

    /// Returns the paths of files whose `FileBasisPart` was actually loaded.
    pub fn loaded_files(&self) -> Vec<&[u8]> {
        self.files.iter().filter_map(|(p, v)| v.as_ref().map(|_| p.as_slice())).collect()
    }

    /// Consumes the lookup handle and produces the shard's [`Consulted`] section.
    pub fn into_consulted(self) -> Consulted {
        Consulted { basis: self.root.root_digest(), keys: self.consulted.into_iter().collect() }
    }
}

// ---------------------------------------------------------------------------
// Fact kind 40 & root basis extension kind 40: NsWrapMeta (WP-194 / M4-M1b)

/// One namespace inline-ness observation in a file (`FACT_KIND_NS_WRAP_META = 40`,
/// `09` §5.3 `inline_reopening` & `inline_mismatch`).
#[allow(
    clippy::struct_excessive_bools,
    reason = "four independent wire bitflags of NsInlineFactEntry"
)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NsInlineFactEntry {
    /// `false` = namespace under `rule.from`; `true` = namespace under `rule.to`.
    pub is_dest: bool,
    /// Path components relative to `rule.from` or `rule.to` (`[]` = the root itself).
    pub rel_path: Vec<Vec<u8>>,
    /// `true` iff some opening of this namespace in this TU is semantically `inline`.
    pub has_inline: bool,
    /// `true` iff some opening of this namespace in this TU is semantically non-inline.
    pub has_non_inline: bool,
    /// For `is_dest == false`: `true` iff the first opening of this namespace in this TU
    /// lies in a read-only file (`09` §5.3 `inline_reopening`).
    pub first_is_readonly: bool,
}

/// One owned-macro root opening in a file (`FACT_KIND_NS_WRAP_META = 40`,
/// `09` §9.3 row 1).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OwnedMacroSite {
    /// Canonical path of the owned file defining the macro.
    pub def_file: Vec<u8>,
    /// Byte offset of the root name token in `def_file`.
    pub def_lo: u64,
    /// Exclusive byte offset of the root name token in `def_file` (`def_lo < def_hi`).
    pub def_hi: u64,
    /// `open_offset` of the expanded root opening in this `FactBlob`'s file.
    pub open_offset: u64,
    /// `true` iff the macro-written header is exactly `[inline] namespace name {`
    /// (or its nested form) in this TU, so a wrap can respell it (WP-194 fix round 1,
    /// ruling 4). Bit 0 of one flags byte after `open_offset`.
    pub header_exact: bool,
    /// `true` iff this row is not an owned rename point but another expansion of
    /// the definition (WP-194 fix round 2, rulings 1 and 2): the name token
    /// expanded other than as the name of a root opening in an owned file written
    /// through an owned macro chain (`NSNAME::s()`, an opening reached through a
    /// read-only macro, an opening in a file that is not owned). Such a row's
    /// `open_offset` is `0`, its file is the definition's file, and
    /// `header_exact` is `false`. Bit 1 of the flags byte (`0`, `1` or `2`).
    pub foreign: bool,
}

/// Raw per-file fact kind 40 (`FACT_KIND_NS_WRAP_META`): namespace inline metadata
/// and owned-macro root opening sites. Pure function of one TU, rule, and ownership.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NsWrapMetaFact {
    /// Strictly ascending by `(is_dest, rel_path)`.
    pub inline_entries: Vec<NsInlineFactEntry>,
    /// Strictly ascending by `(def_file, def_lo, def_hi, open_offset)`.
    pub owned_macro_sites: Vec<OwnedMacroSite>,
}

impl NsWrapMetaFact {
    /// Validates canonical ordering and invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.inline_entries.is_empty() && self.owned_macro_sites.is_empty() {
            return Err("NsWrapMetaFact must have at least one entry");
        }
        for (i, e) in self.inline_entries.iter().enumerate() {
            for seg in &e.rel_path {
                if seg.is_empty() || seg.contains(&0) {
                    return Err("NsInlineFactEntry rel_path segment empty or contains NUL");
                }
            }
            if !e.has_inline && !e.has_non_inline {
                return Err("NsInlineFactEntry must set has_inline or has_non_inline");
            }
            if e.is_dest && e.first_is_readonly {
                return Err("NsInlineFactEntry dest entry cannot set first_is_readonly");
            }
            if i > 0
                && (self.inline_entries[i - 1].is_dest, &self.inline_entries[i - 1].rel_path)
                    >= (e.is_dest, &e.rel_path)
            {
                return Err("NsWrapMetaFact inline_entries not strictly ascending");
            }
        }
        for (i, s) in self.owned_macro_sites.iter().enumerate() {
            if !is_file_path(&s.def_file) {
                return Err("OwnedMacroSite def_file is not a canonical file path");
            }
            if s.def_lo >= s.def_hi {
                return Err("OwnedMacroSite def range is empty");
            }
            if s.foreign && (s.header_exact || s.open_offset != 0) {
                return Err("OwnedMacroSite foreign row has header_exact or an open_offset");
            }
            if i > 0 && self.owned_macro_sites[i - 1] >= *s {
                return Err("NsWrapMetaFact owned_macro_sites not strictly ascending");
            }
        }
        Ok(())
    }

    /// Encodes `self` into canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        e.count(self.inline_entries.len());
        for ent in &self.inline_entries {
            let flags = u8::from(ent.is_dest)
                | (u8::from(ent.has_inline) << 1)
                | (u8::from(ent.has_non_inline) << 2)
                | (u8::from(ent.first_is_readonly) << 3);
            e.u8(flags).count(ent.rel_path.len());
            for seg in &ent.rel_path {
                e.bytes(seg);
            }
        }
        e.count(self.owned_macro_sites.len());
        for site in &self.owned_macro_sites {
            e.bytes(&site.def_file).uv(site.def_lo).uv(site.def_hi).uv(site.open_offset);
            e.u8(u8::from(site.header_exact) | (u8::from(site.foreign) << 1));
        }
        e.into_bytes()
    }

    /// Decodes and validates from canonical bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<NsWrapMetaFact, Error> {
        let mut d = Decoder::new(bytes);
        let n_inl = d.count()?;
        let mut inline_entries: Vec<NsInlineFactEntry> = Vec::with_capacity(n_inl.min(64));
        for _ in 0..n_inl {
            let at = d.offset();
            let flags = d.u8()?;
            if flags > 0x0f {
                return Err(malformed(at, "NsInlineFactEntry flags byte has reserved bit set"));
            }
            let is_dest = flags & 1 != 0;
            let has_inline = flags & 2 != 0;
            let has_non_inline = flags & 4 != 0;
            let first_is_readonly = flags & 8 != 0;
            if !has_inline && !has_non_inline {
                return Err(malformed(
                    at,
                    "NsInlineFactEntry must set has_inline or has_non_inline",
                ));
            }
            if is_dest && first_is_readonly {
                return Err(malformed(
                    at,
                    "NsInlineFactEntry dest entry cannot set first_is_readonly",
                ));
            }
            let n_seg = d.count()?;
            let mut rel_path = Vec::with_capacity(n_seg.min(16));
            for _ in 0..n_seg {
                let s_at = d.offset();
                let seg = d.bytes()?.to_vec();
                if seg.is_empty() || seg.contains(&0) {
                    return Err(malformed(
                        s_at,
                        "NsInlineFactEntry rel_path segment empty or contains NUL",
                    ));
                }
                rel_path.push(seg);
            }
            if let Some(prev) = inline_entries.last()
                && (prev.is_dest, &prev.rel_path) >= (is_dest, &rel_path)
            {
                return Err(malformed(at, "NsWrapMetaFact inline_entries not strictly ascending"));
            }
            inline_entries.push(NsInlineFactEntry {
                is_dest,
                rel_path,
                has_inline,
                has_non_inline,
                first_is_readonly,
            });
        }
        let n_mac = d.count()?;
        let mut owned_macro_sites = Vec::with_capacity(n_mac.min(64));
        for _ in 0..n_mac {
            let at = d.offset();
            let def_file = d.bytes()?.to_vec();
            if !is_file_path(&def_file) {
                return Err(malformed(at, "OwnedMacroSite def_file is not a canonical file path"));
            }
            let def_lo = d.uv()?;
            let def_hi = d.uv()?;
            if def_lo >= def_hi {
                return Err(malformed(at, "OwnedMacroSite def range is empty"));
            }
            let open_offset = d.uv()?;
            let exact_at = d.offset();
            let (header_exact, foreign) = match d.u8()? {
                0 => (false, false),
                1 => (true, false),
                2 => (false, true),
                _ => return Err(malformed(exact_at, "OwnedMacroSite flags are not 0, 1 or 2")),
            };
            if foreign && open_offset != 0 {
                return Err(malformed(at, "OwnedMacroSite foreign row has a nonzero open_offset"));
            }
            let site =
                OwnedMacroSite { def_file, def_lo, def_hi, open_offset, header_exact, foreign };
            if let Some(prev) = owned_macro_sites.last()
                && *prev >= site
            {
                return Err(malformed(
                    at,
                    "NsWrapMetaFact owned_macro_sites not strictly ascending",
                ));
            }
            owned_macro_sites.push(site);
        }
        if inline_entries.is_empty() && owned_macro_sites.is_empty() {
            return Err(malformed(0, "NsWrapMetaFact must have at least one entry"));
        }
        d.finish()?;
        Ok(NsWrapMetaFact { inline_entries, owned_macro_sites })
    }

    /// Wraps `self` into a [`FactRow`] of kind [`FACT_KIND_NS_WRAP_META`].
    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_NS_WRAP_META, payload: self.to_bytes() }
    }
}

/// Folded namespace inline flags for one relative path (`BASIS_EXT_NS_WRAP_META = 40`).
#[allow(
    clippy::struct_excessive_bools,
    reason = "four independent wire bitflags of NsInlineBasisEntry"
)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NsInlineBasisEntry {
    /// Path components relative to `rule.from` / `rule.to` (`[]` = root).
    pub rel_path: Vec<Vec<u8>>,
    /// `true` iff `rule.from :: rel_path` is semantically inline in some observer.
    pub from_is_inline: bool,
    /// `true` iff the first opening of `rule.from :: rel_path` is in a read-only file
    /// in some observer.
    pub from_first_readonly: bool,
    /// `true` iff `rule.to :: rel_path` is declared inline in some observer.
    pub dest_has_inline: bool,
    /// `true` iff `rule.to :: rel_path` is declared non-inline in some observer.
    pub dest_has_non_inline: bool,
}

/// Owned macro definition whose expanded blocks include at least one block that
/// renames (`AllMovers` or `Mixed`, `09` §9.3 row 1).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RenamingMacroDef {
    /// Canonical path of the owned file defining the macro.
    pub def_file: Vec<u8>,
    /// Byte range `[def_lo, def_hi)` of the root name token in `def_file`.
    pub def_lo: u64,
    pub def_hi: u64,
}

/// A renaming owned macro definition and the movers that make it rename
/// (WP-194 fix round 1, ruling 3).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RenamingMacro {
    /// The definition's root name token.
    pub def: RenamingMacroDef,
    /// The subtree movers, over every observer, of each expansion of `def` that
    /// renames (strictly ascending; may be empty). An expansion of stayers that
    /// no wrap can serve refuses pinning these: once they stay, no expansion
    /// renames the macro (`09` §5.3, "a refusal pins something").
    pub movers: Vec<Digest>,
}

/// Root basis extension kind 40 (`BASIS_EXT_NS_WRAP_META`, WP-194 / M4-M1b).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct NsWrapMetaBasis {
    /// Strictly ascending by `rel_path`.
    pub inline_entries: Vec<NsInlineBasisEntry>,
    /// Strictly ascending by `def` (`(def_file, def_lo, def_hi)`).
    pub renaming_macros: Vec<RenamingMacro>,
}

impl NsWrapMetaBasis {
    /// Looks up folded inline metadata for `rel_path`.
    pub fn inline_entry(&self, rel_path: &[Vec<u8>]) -> Option<&NsInlineBasisEntry> {
        self.inline_entries
            .binary_search_by(|e| e.rel_path.as_slice().cmp(rel_path))
            .ok()
            .map(|i| &self.inline_entries[i])
    }

    /// Returns `true` iff the owned macro definition token `(def_file, def_lo, def_hi)`
    /// opens at least one block that wants rename across the observers (`09` §9.3 row 1).
    pub fn is_renaming_macro(&self, def_file: &[u8], def_lo: u64, def_hi: u64) -> bool {
        self.renaming_macro(def_file, def_lo, def_hi).is_some()
    }

    /// The renaming owned macro whose definition token is `(def_file, def_lo, def_hi)`.
    pub fn renaming_macro(
        &self,
        def_file: &[u8],
        def_lo: u64,
        def_hi: u64,
    ) -> Option<&RenamingMacro> {
        self.renaming_macros
            .binary_search_by(|m| {
                m.def
                    .def_file
                    .as_slice()
                    .cmp(def_file)
                    .then(m.def.def_lo.cmp(&def_lo))
                    .then(m.def.def_hi.cmp(&def_hi))
            })
            .ok()
            .map(|i| &self.renaming_macros[i])
    }

    /// Whether both lists are empty (when empty, the extension row is omitted).
    pub fn is_empty(&self) -> bool {
        self.inline_entries.is_empty() && self.renaming_macros.is_empty()
    }

    /// Encodes `self` into canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut e = Encoder::new();
        e.count(self.inline_entries.len());
        for ent in &self.inline_entries {
            let flags = u8::from(ent.from_is_inline)
                | (u8::from(ent.from_first_readonly) << 1)
                | (u8::from(ent.dest_has_inline) << 2)
                | (u8::from(ent.dest_has_non_inline) << 3);
            e.u8(flags).count(ent.rel_path.len());
            for seg in &ent.rel_path {
                e.bytes(seg);
            }
        }
        e.count(self.renaming_macros.len());
        for m in &self.renaming_macros {
            e.bytes(&m.def.def_file).uv(m.def.def_lo).uv(m.def.def_hi).count(m.movers.len());
            for k in &m.movers {
                e.digest(k);
            }
        }
        e.into_bytes()
    }

    /// Decodes and validates from canonical bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<NsWrapMetaBasis, Error> {
        let mut d = Decoder::new(bytes);
        let n_inl = d.count()?;
        let mut inline_entries: Vec<NsInlineBasisEntry> = Vec::with_capacity(n_inl.min(64));
        for _ in 0..n_inl {
            let at = d.offset();
            let flags = d.u8()?;
            if flags > 0x0f {
                return Err(malformed(at, "NsInlineBasisEntry flags byte has reserved bit set"));
            }
            let from_is_inline = flags & 1 != 0;
            let from_first_readonly = flags & 2 != 0;
            let dest_has_inline = flags & 4 != 0;
            let dest_has_non_inline = flags & 8 != 0;
            let n_seg = d.count()?;
            let mut rel_path = Vec::with_capacity(n_seg.min(16));
            for _ in 0..n_seg {
                let s_at = d.offset();
                let seg = d.bytes()?.to_vec();
                if seg.is_empty() || seg.contains(&0) {
                    return Err(malformed(
                        s_at,
                        "NsInlineBasisEntry rel_path segment empty or contains NUL",
                    ));
                }
                rel_path.push(seg);
            }
            if let Some(prev) = inline_entries.last()
                && prev.rel_path >= rel_path
            {
                return Err(malformed(at, "NsWrapMetaBasis inline_entries not strictly ascending"));
            }
            inline_entries.push(NsInlineBasisEntry {
                rel_path,
                from_is_inline,
                from_first_readonly,
                dest_has_inline,
                dest_has_non_inline,
            });
        }
        let n_mac = d.count()?;
        let mut renaming_macros: Vec<RenamingMacro> = Vec::with_capacity(n_mac.min(64));
        for _ in 0..n_mac {
            let at = d.offset();
            let def_file = d.bytes()?.to_vec();
            if !is_file_path(&def_file) {
                return Err(malformed(
                    at,
                    "RenamingMacroDef def_file is not a canonical file path",
                ));
            }
            let def_lo = d.uv()?;
            let def_hi = d.uv()?;
            if def_lo >= def_hi {
                return Err(malformed(at, "RenamingMacroDef def range is empty"));
            }
            let def = RenamingMacroDef { def_file, def_lo, def_hi };
            let n_movers = d.count()?;
            let mut movers: Vec<Digest> = Vec::with_capacity(n_movers.min(64));
            for _ in 0..n_movers {
                let k_at = d.offset();
                let k = d.digest()?;
                if movers.last().is_some_and(|p| *p >= k) {
                    return Err(malformed(k_at, "RenamingMacro movers not strictly ascending"));
                }
                movers.push(k);
            }
            let m = RenamingMacro { def, movers };
            if let Some(prev) = renaming_macros.last()
                && prev.def >= m.def
            {
                return Err(malformed(
                    at,
                    "NsWrapMetaBasis renaming_macros not strictly ascending",
                ));
            }
            renaming_macros.push(m);
        }
        if inline_entries.is_empty() && renaming_macros.is_empty() {
            return Err(malformed(0, "NsWrapMetaBasis must have at least one entry"));
        }
        d.finish()?;
        Ok(NsWrapMetaBasis { inline_entries, renaming_macros })
    }

    /// Wraps `self` into a root extension [`FactRow`] of kind [`BASIS_EXT_NS_WRAP_META`].
    pub fn into_row(&self) -> FactRow {
        FactRow { kind: BASIS_EXT_NS_WRAP_META, payload: self.to_bytes() }
    }
}

/// One mixed root opening's subtree movers over every observer (kind 41).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MixedRootMoverSet {
    /// The root opening's `open_offset` (its [`BlockDecision`]'s).
    pub open_offset: u64,
    /// Strictly ascending and nonempty: a mixed root has a mover.
    pub movers: Vec<Digest>,
}

/// Per-file basis extension kind 41 ([`BASIS_FILE_EXT_MIXED_ROOT_MOVERS`], WP-194 fix
/// round 2, ruling 3): for each `Mixed` root opening of the file, its subtree movers
/// over every observer. A refusal inside the root that no local mover can pin pins
/// these (`09` §5.3, "a refusal pins something"), so a unit never decides from its
/// own parse to keep a root whole that the basis says is mixed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct MixedRootMovers {
    /// Strictly ascending by `open_offset`; nonempty when encoded.
    pub roots: Vec<MixedRootMoverSet>,
}

impl MixedRootMovers {
    /// The movers of the mixed root at `open_offset`, if any.
    pub fn movers(&self, open_offset: u64) -> Option<&[Digest]> {
        self.roots
            .binary_search_by_key(&open_offset, |r| r.open_offset)
            .ok()
            .map(|i| self.roots[i].movers.as_slice())
    }

    /// Encodes `self` into canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut e = Encoder::new();
        e.count(self.roots.len());
        for r in &self.roots {
            e.uv(r.open_offset).count(r.movers.len());
            for k in &r.movers {
                e.digest(k);
            }
        }
        e.into_bytes()
    }

    /// Decodes and validates from canonical bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<MixedRootMovers, Error> {
        let mut d = Decoder::new(bytes);
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(0, "MixedRootMovers must have at least one root"));
        }
        let mut roots: Vec<MixedRootMoverSet> = Vec::with_capacity(n.min(64));
        for _ in 0..n {
            let at = d.offset();
            let open_offset = d.uv()?;
            if roots.last().is_some_and(|p| p.open_offset >= open_offset) {
                return Err(malformed(at, "MixedRootMovers roots not strictly ascending"));
            }
            let m = d.count()?;
            if m == 0 {
                return Err(malformed(at, "MixedRootMoverSet movers empty"));
            }
            let mut movers: Vec<Digest> = Vec::with_capacity(m.min(64));
            for _ in 0..m {
                let k_at = d.offset();
                let k = d.digest()?;
                if movers.last().is_some_and(|p| *p >= k) {
                    return Err(malformed(k_at, "MixedRootMoverSet movers not strictly ascending"));
                }
                movers.push(k);
            }
            roots.push(MixedRootMoverSet { open_offset, movers });
        }
        d.finish()?;
        Ok(MixedRootMovers { roots })
    }

    /// Wraps `self` into a per-file extension [`FactRow`] of kind
    /// [`BASIS_FILE_EXT_MIXED_ROOT_MOVERS`].
    pub fn into_row(&self) -> FactRow {
        FactRow { kind: BASIS_FILE_EXT_MIXED_ROOT_MOVERS, payload: self.to_bytes() }
    }
}
