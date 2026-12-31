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
use crate::designator::Designator;
use crate::hash::{content_digest, tagged_digest};
use crate::keys::{Key, KeyKind, Name, Parent, Rule};
use crate::transform::{is_file_path, is_plain};
use crate::unit_ref;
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
/// Built-in fact kind 7: lookup holds for calls that cannot be respelled (`spec/migrate.md` §2.2, F1-ADL §3.2).
pub const FACT_KIND_LOOKUP_HOLDS: u64 = 7;
/// Fact kind 32 (WP-193 fix round 2, from WP-193's block 32 to 39): what an
/// observer sees declared at the destination path `--to` and at each of its
/// prefixes (`09` §4 S5 and §5.3 `inline_mismatch`, root form).
pub const FACT_KIND_DESTINATION: u64 = 32;
/// Fact kind 33 (WP-193 package K2, from WP-193's block 32 to 39): how one
/// observer reads an owned file, inclusion by inclusion: the skipped groups and
/// the role each reading gives each namespace opening (`spec/migrate.md` §2.2,
/// [`ReadingFact`]; the reading guard of WA-K1, role rows from WA-K3).
pub const FACT_KIND_READING: u64 = 33;
/// Fact kind 34 (WP-304): the subset of the same blob's primary links
/// whose units share the text of a friend declaration.
pub const FACT_KIND_PHYSICAL_FRIENDS: u64 = 34;
/// Fact kind 35 (WP-316): definition-time ordinary lookup edges for S6.
pub const FACT_KIND_ORDINARY_LOOKUP: u64 = 35;
/// Fact kind 36: every observed fate of a root-name token in an owned macro body.
pub const FACT_KIND_MACRO_OPENINGS: u64 = 36;
pub mod body;
pub mod symbols;
/// Kiln ODR-use evidence for the declared-only entities in this file.
pub const FACT_KIND_ODR_USES: u64 = 37;
/// Root-level basis extension row kind 32 (WP-193 fix round 2): the fold of
/// every observer's [`DestinationFact`] namespaces, a [`DestinationExtension`].
pub const BASIS_EXT_DESTINATION: u64 = 32;
/// Root-level basis extension row kind 33 (WP-361): the plan's directive fallback
/// set, a [`DirectiveFallback`]. Absent while the set is empty.
pub const BASIS_EXT_DIRECTIVE_FALLBACK: u64 = 33;
/// Root-level basis extension row kind 34 (WP-264): the units whose names P0
/// walks without dismissing an argument-dependent route dead at a bringer, a
/// [`BringerHolders`]. Absent while the set is empty.
pub const BASIS_EXT_BRINGER_HOLDERS: u64 = 34;
/// Per-file basis extension row kind 41 (design 194r §2.3, §2.6; WP-300, carried
/// from WP-194 fix round 6): for each root opening of the file that the fold leaves
/// to the map's wraps (`Mixed`, not refused, every stayer of its subtree covered by
/// a run), its subtree movers over every observer (the one refusal's pin set) and
/// the openings of its subtree whose block holds runs ([`RootMovers`]).
pub const BASIS_FILE_EXT_ROOT_MOVERS: u64 = 41;
/// Each root that keeps its macro header and begins moving at a file-text cut.
pub const BASIS_FILE_EXT_MACRO_ROOT_CUTS: u64 = 42;
/// The aliases of the file whose target is not one namespace in all readers ([`SplitAliases`]).
pub const BASIS_FILE_EXT_SPLIT_ALIASES: u64 = 43;

pub use crate::migrate_survey::{
    AdlUseEntry, AdlUseHow, AdlUsesFact, AliasEntry, AliasMove, AliasMoves, AliasesFact,
    BASIS_EXT_ALIASES, BASIS_EXT_DIRECTIVES, DIRECTIVE_BEFORE_SAMPLE_MAX, DestChainWrite,
    DestClosureEdge, DestDecl, DestDeclKind, DirectiveAfter, DirectiveDecision, DirectiveDecisions,
    DirectiveEntry, DirectiveScope, DirectiveTableFact, DirectiveTokenClass, DirectiveTokenEntry,
    DirectiveWitnessGap, DirectiveWitnessRecord, DirectivesFact, FACT_KIND_ADL_USES,
    FACT_KIND_ALIASES, FACT_KIND_DIRECTIVE_TABLE, FACT_KIND_DIRECTIVES, FACT_KIND_GENERATED,
    FACT_KIND_MACRO_NAMES, FACT_KIND_NAMES, FACT_KIND_OWNED_REFS, FACT_KIND_READONLY_REFS,
    FACT_KIND_ROOT_ENTITIES, FACT_KIND_SHADOWS, FACT_KIND_SIGNATURES, FACT_KIND_STRINGS_RTTI,
    FACT_KIND_UNCOVERED, GeneratedFact, MacroBodyToken, MacroExpansionObs, MacroNameEntry,
    MacroNamesFact, NamesFact, OwnedRefsFact, ReadOnlyRefEntry, ReadOnlyRefsFact, RootEntitiesFact,
    RootEntityEntry, ShadowEntry, ShadowScopeKind, ShadowsFact, SignatureEntry, SignaturesFact,
    StringsRttiEntry, StringsRttiFact, StringsRttiKind, TokenTier, UncoveredCause, UncoveredFact,
    UncoveredRange, WrittenIdent,
};

/// A fate of the definition's name token in one observer.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MacroOpeningFate {
    /// Kiln delivered the token as a written opening of the migration root.
    Root {
        /// Canonical file path of the expansion, which can differ from the definition's.
        file: Vec<u8>,
        /// Offset of the opening in that file.
        offset: u64,
    },
    /// Delivered in another role, including an opening of a different namespace.
    OtherRole,
    /// Read by a paste.
    Pasted,
    /// Read by stringizing.
    Stringized,
    /// Dropped during substitution.
    Dropped,
    /// Used during preprocessing to invoke a macro.
    Invoked,
    /// Consumed by a directive.
    Directive,
    /// Kiln did not give a closed account.
    Unrecorded,
    /// The definition was read and its token has no expansion in this observer.
    Unused,
    /// The written root name is in a read-only macro definition. The row's range
    /// belongs to the opening's invocation file.
    ReadOnlyDefinition,
    /// The namespace header or its braces involve a macro, with no body-name edit.
    MacroBraces,
}

/// One distinct fate at a replacement-list token's name range in the fact blob's file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MacroOpeningUse {
    /// Start of the token in the owning definition file.
    pub lo: u64,
    /// End of the token in the owning definition file.
    pub hi: u64,
    /// Kiln's fate, joined with its opening role for a delivered token.
    pub fate: MacroOpeningFate,
}

impl MacroOpeningUse {
    /// Encodes an observer's evidence for one definition file.
    pub fn fact_row(uses: &BTreeSet<Self>) -> FactRow {
        let mut e = Encoder::new();
        e.count(uses.len());
        for row in uses {
            e.uv(row.lo).uv(row.hi);
            match &row.fate {
                MacroOpeningFate::Root { file, offset } => {
                    e.u8(0).bytes(file).uv(*offset);
                }
                MacroOpeningFate::OtherRole => {
                    e.u8(1);
                }
                MacroOpeningFate::Pasted => {
                    e.u8(2);
                }
                MacroOpeningFate::Stringized => {
                    e.u8(3);
                }
                MacroOpeningFate::Dropped => {
                    e.u8(4);
                }
                MacroOpeningFate::Invoked => {
                    e.u8(5);
                }
                MacroOpeningFate::Directive => {
                    e.u8(6);
                }
                MacroOpeningFate::Unrecorded => {
                    e.u8(7);
                }
                MacroOpeningFate::Unused => {
                    e.u8(8);
                }
                MacroOpeningFate::ReadOnlyDefinition => {
                    e.u8(9);
                }
                MacroOpeningFate::MacroBraces => {
                    e.u8(10);
                }
            }
        }
        FactRow { kind: FACT_KIND_MACRO_OPENINGS, payload: e.into_bytes() }
    }

    /// Decodes and validates the evidence from one definition file.
    pub fn read_row(bytes: &[u8]) -> Result<Vec<Self>, Error> {
        let mut d = Decoder::new(bytes);
        let len = d.count()?;
        let mut rows = Vec::with_capacity(len.min(64));
        for _ in 0..len {
            let at = d.offset();
            let lo = d.uv()?;
            let hi = d.uv()?;
            if lo >= hi {
                return Err(malformed(at, "macro opening token has an empty range"));
            }
            let fate = match d.u8()? {
                0 => {
                    let file = d.bytes()?.to_vec();
                    if !is_file_path(&file) {
                        return Err(malformed(at, "macro opening expansion needs a file path"));
                    }
                    MacroOpeningFate::Root { file, offset: d.uv()? }
                }
                1 => MacroOpeningFate::OtherRole,
                2 => MacroOpeningFate::Pasted,
                3 => MacroOpeningFate::Stringized,
                4 => MacroOpeningFate::Dropped,
                5 => MacroOpeningFate::Invoked,
                6 => MacroOpeningFate::Directive,
                7 => MacroOpeningFate::Unrecorded,
                8 => MacroOpeningFate::Unused,
                9 => MacroOpeningFate::ReadOnlyDefinition,
                10 => MacroOpeningFate::MacroBraces,
                _ => return Err(malformed(at, "unknown macro opening fate")),
            };
            let row = MacroOpeningUse { lo, hi, fate };
            if rows.last().is_some_and(|prev| prev >= &row) {
                return Err(malformed(at, "macro opening rows are not strictly ascending"));
            }
            rows.push(row);
        }
        d.finish()?;
        Ok(rows)
    }
}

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

/// The name a policy entry (`stay`, `moves`) names an entity by, from its
/// display `name` and `namespace_path` (`spec/migrate.md` §4.2): the display,
/// unless it carries no `::` outside its template arguments before its
/// parameter list while the entity is in a namespace (a member of an inline
/// root namespace, `f()` for `legacy::f`, `Z<int type-parameter-0-0::*>` for a
/// partial specialisation of `legacy::Z`; an entity first declared at block
/// scope), when it is qualified by the namespace path (`legacy::f()`). The fold
/// indexes the policy by it, and pins render by it, so `stay <pin>` always
/// names the entity (WP-193 FR2, N-B1; fix round 6, N-F1: a `::` inside the
/// template arguments is no qualifier).
pub fn policy_name(name: &str, namespace_path: &[Vec<u8>]) -> String {
    if namespace_path.is_empty() || display_is_qualified(name) {
        return name.to_owned();
    }
    let mut qualified = String::new();
    for seg in namespace_path {
        qualified.push_str(&String::from_utf8_lossy(seg));
        qualified.push_str("::");
    }
    qualified.push_str(name);
    qualified
}

/// The symbols an operator function's name ends in, longest first.
const OPERATOR_SYMBOLS: [&str; 40] = [
    "<<=", ">>=", "<=>", "->*", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "++", "--", "+=",
    "-=", "*=", "/=", "%=", "^=", "&=", "|=", "->", "()", "[]", "<", ">", "+", "-", "*", "/", "%",
    "^", "&", "|", "~", "!", "=", ",", "\"\"",
];

/// Whether a display carries a `::` at depth 0 of its brackets before its
/// parameter list: outside template arguments (`Z<int T::*>`) and parameters
/// (`f(std::string)`). An operator's symbol (`operator<`, `operator->*`,
/// `operator()`) is no bracket.
fn display_is_qualified(name: &str) -> bool {
    let b = name.as_bytes();
    let mut depth = 0i32;
    let mut i = 0;
    while i < b.len() {
        if name[i..].starts_with("operator")
            && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_'))
        {
            i += "operator".len();
            if b.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
                continue;
            }
            // The longest operator symbol: `operator<<<a::B>` is `operator<<` with
            // the template argument `a::B`.
            if let Some(op) = OPERATOR_SYMBOLS.iter().find(|op| name[i..].starts_with(*op)) {
                i += op.len();
            }
            continue;
        }
        match b[i] {
            b'(' if depth == 0 => return false,
            b'(' | b'<' => depth += 1,
            b')' | b'>' => depth -= 1,
            b':' if depth == 0 && b.get(i + 1) == Some(&b':') => return true,
            _ => {}
        }
        i += 1;
    }
    false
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
    /// `only <entity>` or `only <namespace>::*`: an allow-list. With at least one `only`
    /// entry, every owned unit under `--from` that no `only` entry binds stays (S3, arm
    /// `outside_only`); `stay` wins over `only` (`spec/migrate.md` §4.2, §4.3).
    Only = 4,
}

impl PolicyKind {
    /// Whether the directive names entities by the target forms of `stay` (`@<hex>`,
    /// `<namespace>::*`, a name or a label; `spec/migrate.md` §7): `stay` and `only`.
    pub const fn takes_wildcard(self) -> bool {
        matches!(self, PolicyKind::Stay | PolicyKind::Only)
    }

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
            4 => Some(PolicyKind::Only),
            _ => None,
        }
    }

    /// Directive spelling in the policy text format.
    pub const fn directive(self) -> &'static str {
        match self {
            PolicyKind::Stay => "stay",
            PolicyKind::Moves => "moves",
            PolicyKind::AdlHook => "adl-hook",
            PolicyKind::Only => "only",
        }
    }

    /// JSON enumeration name.
    pub const fn name(self) -> &'static str {
        match self {
            PolicyKind::Stay => "stay",
            PolicyKind::Moves => "moves",
            PolicyKind::AdlHook => "adl_hook",
            PolicyKind::Only => "only",
        }
    }
}

/// One parsed entry of a migration policy file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PolicyEntry {
    pub kind: PolicyKind,
    /// Canonical target spelling (leading `::` stripped, trimmed, non-empty;
    /// `@<16..=64 lower-case hex digits>` for a unit-id prefix target).
    pub target: String,
}

impl PolicyEntry {
    /// If this entry targets a unit by id prefix (`@<16..=64 lower-case hex digits>`),
    /// returns the hex prefix string (without `@`).
    pub fn target_key_prefix(&self) -> Option<&str> {
        self.target.strip_prefix('@').filter(|h| unit_ref::is_valid_hex_prefix(h))
    }
}

impl fmt::Display for PolicyEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.kind.directive(), self.target)
    }
}

/// A parsed migration policy (`spec/migrate.md` §7).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Policy {
    /// Strictly ascending by `(kind, target)`.
    pub entries: Vec<PolicyEntry>,
}

impl fmt::Display for Policy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for entry in &self.entries {
            writeln!(f, "{entry}")?;
        }
        Ok(())
    }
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

/// Whether a policy target is a wildcard: a trailing `::*` outside a parameter
/// list (`spec/migrate.md` §7; WP-193 fix round 5, SF-K1). Any other `*` is
/// part of a name (`legacy::operator*`, `legacy::P<type-parameter-0-0 *>`,
/// `legacy::f(int *)`).
pub fn is_wildcard_target(target: &str) -> bool {
    !target.contains('(') && target.ends_with("::*")
}

impl Policy {
    /// An empty policy.
    pub fn empty() -> Policy {
        Policy { entries: Vec::new() }
    }

    /// Parses the line-oriented policy file format (`spec/migrate.md` §7,
    /// `09-namespace-migration.md` §3.1).
    ///
    /// Comments start with `#` and run to end of line; blank lines are ignored.
    /// Only `stay` (including `stay <namespace>::*`), `moves`, `adl-hook` and `only`
    /// (including `only <namespace>::*`) are accepted; any other directive fails with `policy: <trimmed-line>: unknown entry`.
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
                "only" => PolicyKind::Only,
                _ => {
                    return Err(PolicyParseError {
                        line: line_no,
                        text: Some(trimmed.to_owned()),
                        message: "unknown entry".to_owned(),
                    });
                }
            };
            let canonical_target = parse_policy_target(kind, directive, rest, line_no)?;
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
                || e.target.bytes().any(|b| matches!(b, 0 | b'\r' | b'\n' | b'#'))
            {
                return Err((i, "policy entry target is not canonical"));
            }
            if let Some(hex) = e.target.strip_prefix('@') {
                if e.kind == PolicyKind::AdlHook {
                    return Err((
                        i,
                        "key target `@<key>` is only supported on `stay`, `moves` and `only`",
                    ));
                }
                if !unit_ref::is_valid_hex_prefix(hex) {
                    return Err((
                        i,
                        "key target `@<key>` must be 16 to 64 lower-case hexadecimal digits",
                    ));
                }
            } else if is_wildcard_target(&e.target) {
                if !e.kind.takes_wildcard() {
                    return Err((i, "wildcard `*` is only supported on `stay` and `only`"));
                }
                if parse_namespace_path(&e.target[..e.target.len() - 3]).is_err() {
                    return Err((i, "wildcard namespace path is not valid"));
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

/// The four kinds of line of a steps file that decide nothing about the plan
/// (`spec/landed/migrate/WP-952.md`), so they are no [`PolicyEntry`] and not in the
/// basis.
const STEPS: [&str; 4] = ["rename", "waive", "accept-change", ClassWaiver::DIRECTIVE];

/// `rename <qualified> <identifier> [kind]`: a rename that was done before the run.
/// The run checks that it was, and never does it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameStep {
    /// 1-based line number.
    pub line: usize,
    /// The qualified name before, without a leading `::`.
    pub from: String,
    /// The new unqualified name.
    pub to: String,
    pub kind: Option<RenameKind>,
}

/// What a `rename` line is about, where two entities share a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenameKind {
    Class,
    Function,
    Variable,
    Namespace,
}

impl RenameKind {
    pub const ALL: [Self; 4] = [Self::Class, Self::Function, Self::Variable, Self::Namespace];

    pub fn name(self) -> &'static str {
        match self {
            Self::Class => "class",
            Self::Function => "function",
            Self::Variable => "variable",
            Self::Namespace => "namespace",
        }
    }

    /// Whether an entity of kind `key` is of this kind, a template too.
    pub fn has(self, key: KeyKind) -> bool {
        match self {
            Self::Class => matches!(key, KeyKind::Class | KeyKind::ClassTemplate),
            Self::Function => matches!(key, KeyKind::Function | KeyKind::FunctionTemplate),
            Self::Variable => matches!(key, KeyKind::Variable | KeyKind::VariableTemplate),
            Self::Namespace => key == KeyKind::Namespace,
        }
    }
}

/// `waive` or `accept-change <id> <evidence> "<reason>"`: someone decided that a
/// cause of the list of WP-945 is no reason against its readers. A run accepts nothing
/// by an `accept-change` yet: it ends on the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaiverStep {
    /// 1-based line number.
    pub line: usize,
    /// `accept-change`: the rows differ. `waive`: they are equal in both images
    /// and only not certified.
    pub differs: bool,
    /// The `id` of the item, 16 digits.
    pub id: String,
    /// The first digits of its `evidence`, at least [`WaiverStep::EVIDENCE_MIN`].
    pub evidence: String,
    pub reason: String,
}

impl WaiverStep {
    pub const ID: usize = 16;
    pub const EVIDENCE_MIN: usize = 8;
    pub const EVIDENCE_MAX: usize = 64;

    pub fn directive(&self) -> &'static str {
        if self.differs { "accept-change" } else { "waive" }
    }
}

/// `waive-class name-text "<reason>"`: someone decided that a string which the
/// compiler makes from a name may change with the name, wherever nothing else of a
/// reader does (`spec/landed/migrate/WP-963.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassWaiver {
    /// 1-based line number.
    pub line: usize,
    pub reason: String,
}

impl ClassWaiver {
    pub const DIRECTIVE: &str = "waive-class";
    /// The one class that a line can accept.
    pub const CLASS: &str = "name-text";
}

/// A steps file: the policy, and what was decided besides it. In the order of
/// the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Steps {
    pub policy: Policy,
    pub renames: Vec<RenameStep>,
    pub waivers: Vec<WaiverStep>,
    /// The one line `waive-class name-text`.
    pub name_text: Option<ClassWaiver>,
}

impl Steps {
    /// Parses a steps file (`spec/landed/migrate/WP-952.md` §1). A policy file is one
    /// without the four kinds of line, and [`Policy::parse`] reads all the others.
    pub fn parse(text: &str) -> Result<Steps, PolicyParseError> {
        let (mut renames, mut waivers) = (Vec::<RenameStep>::new(), Vec::<WaiverStep>::new());
        let mut name_text = None;
        // The lines keep their numbers.
        let mut policy = String::with_capacity(text.len());
        for (idx, raw) in text.lines().enumerate() {
            let line = idx + 1;
            let written = raw.trim();
            let end = written.find(|c: char| c.is_whitespace() || c == '#');
            let (word, rest) = written.split_at(end.unwrap_or(written.len()));
            let failed = |message: String| PolicyParseError { line, text: None, message };
            if !STEPS.contains(&word) {
                policy.push_str(raw);
            } else if word == "rename" {
                let step = parse_rename(line, rest).map_err(failed)?;
                if renames.iter().any(|r| r.from == step.from && r.kind == step.kind) {
                    return Err(failed(format!("a second `rename` of `{}`", step.from)));
                }
                renames.push(step);
            } else if word == ClassWaiver::DIRECTIVE {
                let step = parse_class_waiver(line, rest);
                let step = step.map_err(|e| failed(format!("`{word}` {e}")))?;
                if name_text.replace(step).is_some() {
                    return Err(failed(format!("a second `{word} {}`", ClassWaiver::CLASS)));
                }
            } else {
                let step = parse_waiver(line, word == "accept-change", rest);
                let step = step.map_err(|e| failed(format!("`{word}` {e}")))?;
                if waivers.iter().any(|w| w.id == step.id) {
                    return Err(failed(format!("a second line for the item `{}`", step.id)));
                }
                waivers.push(step);
            }
            policy.push('\n');
        }
        Ok(Steps { policy: Policy::parse(&policy)?, renames, waivers, name_text })
    }
}

/// Reads the file of `slip rename --renames` (`spec/landed/edits/WP-1005.md`
/// §1): the `rename` lines of a steps file, with comments and empty lines and
/// nothing else, in the order of the file.
///
/// # Errors
///
/// The number of the first line that is none of these, and why.
pub fn rename_lines(text: &str) -> Result<Vec<RenameStep>, (usize, String)> {
    let mut out = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = idx + 1;
        let written = raw.trim();
        let end = written.find(|c: char| c.is_whitespace() || c == '#');
        let (word, rest) = written.split_at(end.unwrap_or(written.len()));
        match word {
            "" => {}
            "rename" => out.push(parse_rename(line, rest).map_err(|why| (line, why))?),
            _ => {
                let why = "not `rename <qualified> <identifier> [kind]`, a comment or empty";
                return Err((line, format!("`{word}`: {why}")));
            }
        }
    }
    Ok(out)
}

fn parse_rename(line: usize, rest: &str) -> Result<RenameStep, String> {
    let rest = rest.find('#').map_or(rest, |at| &rest[..at]);
    let words: Vec<_> = rest.split_whitespace().collect();
    let (from, to, kind) = match words[..] {
        [from, to] => (from, to, None),
        [from, to, kind] => (from, to, Some(kind)),
        _ => return Err("`rename` needs `<qualified> <identifier> [kind]`".to_owned()),
    };
    let from = from.strip_prefix("::").unwrap_or(from);
    parse_namespace_path(from).map_err(|e| format!("`rename` of `{from}`: {e}"))?;
    if parse_namespace_path(to).map_err(|e| format!("`rename` to `{to}`: {e}"))?.len() != 1 {
        return Err(format!("`rename` to `{to}`: the new name is one identifier"));
    }
    if from.rsplit("::").next() == Some(to) {
        return Err(format!("`rename` of `{from}` to its own name"));
    }
    let known = |word: &str| RenameKind::ALL.into_iter().find(|kind| kind.name() == word);
    let kind = kind
        .map(|word| {
            known(word).ok_or_else(|| {
                format!(
                    "`rename` of a `{word}`: the kind is `class`, `function`, \
                         `variable` or `namespace`"
                )
            })
        })
        .transpose()?;
    Ok(RenameStep { line, from: from.to_owned(), to: to.to_owned(), kind })
}

fn parse_waiver(line: usize, differs: bool, rest: &str) -> Result<WaiverStep, String> {
    let form = "needs `<id> <evidence> \"<reason>\"`";
    let (words, reason) = parse_reason(rest, form)?;
    let [id, evidence] = words[..] else { return Err(form.to_owned()) };
    let hex = |word: &str| word.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if !hex(id) || id.len() != WaiverStep::ID {
        return Err(format!("needs the 16 lower-case hexadecimal digits of an id, not `{id}`"));
    }
    if !hex(evidence)
        || !(WaiverStep::EVIDENCE_MIN..=WaiverStep::EVIDENCE_MAX).contains(&evidence.len())
    {
        return Err(format!(
            "needs 8 to 64 lower-case hexadecimal digits of the evidence, not `{evidence}`"
        ));
    }
    let [id, evidence, reason] = [id, evidence, checked_reason(reason)?].map(str::to_owned);
    Ok(WaiverStep { line, differs, id, evidence, reason })
}

fn parse_class_waiver(line: usize, rest: &str) -> Result<ClassWaiver, String> {
    let form = "needs `name-text \"<reason>\"`";
    let (words, reason) = parse_reason(rest, form)?;
    let [class] = words[..] else { return Err(form.to_owned()) };
    if class != ClassWaiver::CLASS {
        return Err(format!("of `{class}`: the one class is `{}`", ClassWaiver::CLASS));
    }
    Ok(ClassWaiver { line, reason: checked_reason(reason)?.to_owned() })
}

/// The words before the reason in double quotes, and the reason. After it only a
/// comment can come. `form` is the error for a line that has no such reason.
fn parse_reason<'a>(rest: &'a str, form: &str) -> Result<(Vec<&'a str>, &'a str), String> {
    // The reason can hold a `#`, so nothing is cut before it is read.
    let (head, quoted) = rest.split_once('"').ok_or(form)?;
    let (reason, after) = quoted.split_once('"').ok_or(form)?;
    let after = after.trim();
    if !after.is_empty() && !after.starts_with('#') {
        return Err(format!("has `{after}` after its reason"));
    }
    Ok((head.split_whitespace().collect(), reason))
}

fn checked_reason(reason: &str) -> Result<&str, String> {
    if reason.trim().is_empty() {
        return Err("needs a reason that is not empty".to_owned());
    }
    if reason.chars().any(char::is_control) {
        return Err("has a control character in its reason".to_owned());
    }
    Ok(reason.trim())
}

fn parse_policy_target(
    kind: PolicyKind,
    directive: &str,
    rest: &str,
    line_no: usize,
) -> Result<String, PolicyParseError> {
    if rest.is_empty() {
        return Err(PolicyParseError {
            line: line_no,
            text: None,
            message: format!("directive `{directive}` is missing a target"),
        });
    }
    if let Some(hex) = rest.strip_prefix('@') {
        if kind == PolicyKind::AdlHook {
            return Err(PolicyParseError {
                line: line_no,
                text: None,
                message: "key target `@<key>` is only supported on `stay`, `moves` and `only`"
                    .to_owned(),
            });
        }
        if !unit_ref::is_valid_hex_prefix(hex) {
            return Err(PolicyParseError {
                line: line_no,
                text: None,
                message: format!(
                    "invalid key target `{rest}`: expected `@` followed by 16 to 64 lower-case hexadecimal digits"
                ),
            });
        }
        return Ok(rest.to_owned());
    }
    let had_leading_colons = rest.starts_with("::");
    let target = rest.strip_prefix("::").unwrap_or(rest).trim();
    if target.is_empty() {
        return Err(PolicyParseError {
            line: line_no,
            text: None,
            message: format!("directive `{directive}` has an empty target"),
        });
    }
    if had_leading_colons && target.starts_with('@') {
        return Err(PolicyParseError {
            line: line_no,
            text: None,
            message: "key target `@<key>` must not have a leading `::`".to_owned(),
        });
    }
    if target.bytes().any(|b| matches!(b, 0 | b'\r' | b'\n' | b'#')) {
        return Err(PolicyParseError {
            line: line_no,
            text: None,
            message: "policy target contains a control character or `#`".to_owned(),
        });
    }
    // A `*` is a wildcard only as a trailing `::*` outside a parameter list
    // (WP-193 fix round 5, SF-K1; `224r` §1.3 step 2): displays such as
    // `legacy::operator*` and `legacy::P<type-parameter-0-0 *>` are names a `stay`
    // can name.
    if is_wildcard_target(target) {
        if !kind.takes_wildcard() {
            return Err(PolicyParseError {
                line: line_no,
                text: None,
                message: "wildcard `*` is only supported as `stay <namespace>::*` or \
                          `only <namespace>::*`"
                    .to_owned(),
            });
        }
        let ns_part = &target[..target.len() - 3];
        let path = parse_namespace_path(ns_part).map_err(|e| PolicyParseError {
            line: line_no,
            text: None,
            message: e,
        })?;
        Ok(format!("{}::*", MigrateRule::format_path(&path)))
    } else {
        Ok(target.to_owned())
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
        FACT_KIND_PRIMARIES | FACT_KIND_PHYSICAL_FRIENDS => {
            PrimariesFact::from_bytes(payload)?;
        }
        FACT_KIND_EXISTING => {
            ExistingFact::from_bytes(payload)?;
        }
        FACT_KIND_USED_DECLARED_ONLY => {
            UsedDeclaredOnlyFact::from_bytes(payload)?;
        }
        FACT_KIND_ODR_USES => {
            OdrUsesFact::from_bytes(payload)?;
        }
        FACT_KIND_LOOKUP_HOLDS => {
            LookupHoldsFact::from_bytes(payload)?;
        }
        FACT_KIND_ORDINARY_LOOKUP => {
            LookupHoldsFact::from_ordinary_lookup_bytes(payload)?;
        }
        FACT_KIND_SIGNATURES..=FACT_KIND_OWNED_REFS => {
            crate::migrate_survey::validate_survey_fact_row_wire(kind, payload)?;
        }
        FACT_KIND_DESTINATION => {
            DestinationFact::from_bytes(payload)?;
        }
        FACT_KIND_READING => {
            ReadingFact::from_bytes(payload)?;
        }
        body::FACT_KIND_BODY => {
            body::BodyUse::read(payload)?;
        }
        symbols::FACT_KIND_SYMBOLS => {
            symbols::SymbolRow::read(payload)?;
        }
        symbols::FACT_KIND_OWNERS => {
            symbols::Owners::read(payload)?;
        }
        FACT_KIND_MACRO_OPENINGS => {
            MacroOpeningUse::read_row(payload)?;
        }
        // Unknown future fact kinds (`8..=15`, `30..=31`, `37..=40`, `43..`) are admitted without error
        // so later packages never require a FactBlob version change.
        _ => {}
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Fact kind 1: OwnershipFact

/// One entity observed in a file under `--from`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[allow(clippy::struct_excessive_bools, reason = "independent wire flag bits of OwnershipEntry")]
pub struct OwnershipEntry {
    /// Pre-image `KeyId` of the entity.
    pub key: Digest,
    /// `KeyKind` of the entity.
    pub kind: KeyKind,
    /// `true` iff this declaration makes the entity a dependency entity (S1).
    pub dependency: bool,
    /// `true` iff this declaration makes the entity a member of a root opening
    /// written in a `--rebuilt` file (or a qualified file-scope declaration in
    /// a `--rebuilt` file outside any owned `--from` opening), held as `S1g`
    /// while derived edits are unwired (`spec/migrate.md` §2.2 kind 1, §4.3;
    /// OWN-G3). Mutually exclusive with `dependency`. Encoded as bit 5 of the
    /// flags byte (`0` on blobs written before WP-254).
    pub rebuilt_opening: bool,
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
    /// Structured designator of this entity (`224r` §1.1, `spec/migrate.md` §2.2 kind 1).
    /// `Some(d)` when wire bit 3 (`has_designator`) is set; `None` when wire bit 4
    /// (`no_designator`) is set or on an old blob written before designators.
    pub designator: Option<Designator>,
    /// True iff this entry came from a writer that records designators (wire bit 3 or
    /// bit 4 set). False only for old blobs written before designators, which fail closed
    /// (`FoldError::BlobWithoutDesignators`) under any non-`@`, non-wildcard policy target.
    pub designator_known: bool,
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
        if e.dependency && e.rebuilt_opening {
            return Err("OwnershipEntry sets both dependency and rebuilt_opening");
        }
        if e.is_unit && e.unit.is_some() {
            return Err("OwnershipEntry names a unit for an entity that is one");
        }
        if e.designator.is_some() && !e.designator_known {
            return Err("OwnershipEntry carries a designator with designator_known false");
        }
        if let Some(des) = &e.designator {
            des.validate()?;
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
            | (u8::from(ent.unit.is_some()) << 2)
            | (u8::from(ent.designator.is_some()) << 3)
            | (u8::from(ent.designator_known && ent.designator.is_none()) << 4)
            | (u8::from(ent.rebuilt_opening) << 5);
        e.u8(flags);
        if let Some(unit) = &ent.unit {
            e.digest(unit);
        }
        if let Some(des) = &ent.designator {
            des.encode(e);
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
        if flags > 63 {
            return Err(malformed(dep_at, "OwnershipEntry flags byte has a bit above 5 set"));
        }
        let dependency = flags & 1 != 0;
        let rebuilt_opening = flags & 32 != 0;
        if dependency && rebuilt_opening {
            return Err(malformed(
                dep_at,
                "OwnershipEntry sets both dependency and rebuilt_opening",
            ));
        }
        let is_unit = flags & 2 == 0;
        if is_unit && flags & 4 != 0 {
            return Err(malformed(dep_at, "OwnershipEntry names a unit for an entity that is one"));
        }
        let has_designator = flags & 8 != 0;
        let no_designator = flags & 16 != 0;
        if has_designator && no_designator {
            return Err(malformed(
                dep_at,
                "OwnershipEntry sets both has_designator and no_designator",
            ));
        }
        let unit = if flags & 4 != 0 { Some(d.digest()?) } else { None };
        let (designator, designator_known) = if has_designator {
            (Some(Designator::decode(d)?), true)
        } else if no_designator {
            (None, true)
        } else {
            (None, false)
        };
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
        list.push(OwnershipEntry {
            key,
            kind,
            dependency,
            rebuilt_opening,
            is_unit,
            unit,
            name,
            namespace_path,
            designator,
            designator_known,
        });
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
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeclaredOnlyMember {
    /// Pre-image `KeyId` of the class member (method, ctor, dtor, conversion or static var).
    pub member: Digest,
    /// Pre-image `KeyId` of its enclosing namespace-scope class unit (`09` §2).
    pub unit: Digest,
    /// `true` iff the member is virtual (explicitly or overriding a base virtual).
    pub is_virtual: bool,
    /// The member's qualified display name, for the stay explanation only (WP-406);
    /// never compared, so a name that differs between observers changes nothing.
    pub name: String,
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
            e.digest(&m.member).digest(&m.unit).u8(u8::from(m.is_virtual)).str(&m.name);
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
            let name = d.str()?.to_owned();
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
            declared_only_members.push(DeclaredOnlyMember { member, unit, is_virtual, name });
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
    /// Checked cuts enclosing a complete conditional chain.
    ConditionalEnvelope = 7,
    /// Checked cuts enclosing a complete inclusion directive.
    IncludeEnvelope = 8,
    /// Checked cuts enclosing a shared macro invocation.
    MacroEnvelope = 9,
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
            7 => Some(BarrierKind::ConditionalEnvelope),
            8 => Some(BarrierKind::IncludeEnvelope),
            9 => Some(BarrierKind::MacroEnvelope),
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

/// One keyed unit of an opening that is never a stayer by itself (`09` M6; WP-232,
/// design 232r §3.1): a namespace-scope using-directive, `static_assert`, file-scope
/// `asm`, consteval block, or the unnamed object of an anonymous union.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnnamedUnit {
    /// File byte offset of the start of the member span that writes it.
    pub lo: u64,
    /// File byte offset immediately after that span (`lo < hi`).
    pub hi: u64,
    /// The unit's raw pre-image `KeyId` (for a TU-local unit, before
    /// `local_unit_key(key, file)` scopes it by [`UnnamedUnit::scope_file`]).
    pub key: Digest,
    /// [`UnnamedUnit::USING_DIRECTIVE`] | [`UnnamedUnit::TU_LOCAL`]; bits 2..7 zero.
    pub flags: u8,
    /// The file that scopes the unit id of a TU-local unit
    /// (`slip_digest::query::Keys::unit_id_and_file`) where it is not this blob's file:
    /// a header included inside the opening writes the unit (WP-988). `None` when it is
    /// this blob's file, and for a unit that is not TU-local.
    pub scope: Option<Vec<u8>>,
}

impl UnnamedUnit {
    /// Bit 0: Kiln's declaration kind is a using-directive.
    pub const USING_DIRECTIVE: u8 = 1;
    /// Bit 1: `slip_digest::query::is_tu_local` of the unit: its unit id is
    /// `local_unit_key(key, file)`, `file` its [`UnnamedUnit::scope_file`].
    pub const TU_LOCAL: u8 = 2;
    /// Bit 2 of the stored byte only: [`UnnamedUnit::scope`] follows it. A reader from
    /// before the bit rejects the row (the bit was reserved zero).
    const SCOPED: u8 = 4;
    /// Every flag bit defined; any other bit set is malformed.
    pub const KNOWN: u8 = Self::USING_DIRECTIVE | Self::TU_LOCAL;

    /// Whether Kiln's declaration kind is a using-directive.
    #[must_use]
    pub fn using_directive(&self) -> bool {
        self.flags & Self::USING_DIRECTIVE != 0
    }

    /// Whether the unit is TU-local (its unit id is scoped by a file).
    #[must_use]
    pub fn tu_local(&self) -> bool {
        self.flags & Self::TU_LOCAL != 0
    }

    /// The file that scopes the unit id, for a unit of the blob of `file`: `None` exactly
    /// for a unit that is not TU-local.
    #[must_use]
    pub fn scope_file<'a>(&'a self, file: &'a [u8]) -> Option<&'a [u8]> {
        self.tu_local().then(|| self.scope.as_deref().unwrap_or(file))
    }

    /// The unit id (`spec/model.md` §3.1) of a unit of the blob of `file`.
    #[must_use]
    pub fn unit_id(&self, file: &[u8]) -> Digest {
        self.scope_file(file).map_or(self.key, |scope| local_unit_key(&self.key, scope))
    }

    /// Checks the flags and the scoping file, and the place after `prior`.
    fn check(&self, prior: Option<&UnnamedUnit>) -> Result<(), &'static str> {
        if self.flags & !Self::KNOWN != 0 {
            return Err("NamespaceOpening unnamed unit flags have a bit above 1 set");
        }
        if let Some(scope) = &self.scope {
            if !self.tu_local() {
                return Err("NamespaceOpening unnamed unit has a scope and is not TU-local");
            }
            if !is_file_path(scope) {
                return Err("NamespaceOpening unnamed unit scope is not a canonical file path");
            }
        }
        let Some(prior) = prior else { return Ok(()) };
        if unnamed_order(prior) >= unnamed_order(self) {
            return Err("NamespaceOpening unnamed units are not strictly ascending");
        }
        if (prior.lo, prior.hi, prior.key) == (self.lo, self.hi, self.key)
            && prior.flags != self.flags
        {
            return Err("NamespaceOpening unnamed units of one key and span differ in flags");
        }
        Ok(())
    }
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

/// Kiln's two file-paste answers for a member span with a macro-written edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MemberPlacement {
    pub lo: u64,
    pub hi: u64,
    pub paste_before: bool,
    pub paste_after: bool,
}

impl MemberPlacement {
    fn range(self) -> (u64, u64) {
        (self.lo, self.hi)
    }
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
    /// File byte offsets `[name_lo, name_hi)` of the opening's name token, as
    /// Kiln's declaration extent records it (WP-193 K2: one term of the tuple
    /// every reading of the opening must agree on); `None` for an anonymous
    /// namespace ("no name"), and in a blob written before K2. Encoded after
    /// `close_offset` when bit 2 of the flags byte is set.
    pub name: Option<(u64, u64)>,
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
    /// Keyed units written at member level that are never stayers by themselves (`09`
    /// M6: a namespace-scope using-directive, `static_assert`, file-scope `asm`,
    /// consteval block, the unnamed object of an anonymous union), strictly ascending by
    /// `(lo, hi, key, scope)` (WP-232, design 232r §3.1). They change no disposition; a unit
    /// stays iff its text stays, and the fold exports a staying one (`StaySetPart.kept`
    /// by key, or `local_kept` by `(key, scope_file)` when TU-local). Encoded after `unkeyed`
    /// when bit 3 of the flags byte is set (empty in blobs written before WP-232).
    pub unnamed: Vec<UnnamedUnit>,
    /// File-paste evidence for macro-spelled members of this opening, ordered by range.
    pub macro_placements: Vec<MemberPlacement>,
}

/// The order of [`NamespaceOpening::unnamed`]: `(lo, hi, key, scope)`; two entries equal
/// in it (whatever their flags) are malformed.
fn unnamed_order(u: &UnnamedUnit) -> (u64, u64, &Digest, Option<&[u8]>) {
    (u.lo, u.hi, &u.key, u.scope.as_deref())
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

/// The key of [`opening_order`]: `(open_offset, namespace_path,
/// in_included_root, name)`.
type OpeningKey<'a> = (u64, &'a [Vec<u8>], bool, Option<(u64, u64)>);

/// Ordering key of a [`NamespaceOpening`] inside a [`MembersFact`]: one entry
/// per distinct `(open_offset, view, name)` (WP-193 K2: two inclusions that
/// put the name token at different places stay two entries).
fn opening_order(op: &NamespaceOpening) -> OpeningKey<'_> {
    (op.open_offset, op.namespace_path.as_slice(), op.in_included_root, op.name)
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
            if op.name.is_some_and(|(lo, hi)| lo > hi) {
                return Err("NamespaceOpening name range is reversed");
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
            for (j, placement) in op.macro_placements.iter().enumerate() {
                let (lo, hi) = placement.range();
                if !(op.body_lo <= lo && lo < hi && hi <= op.body_hi) {
                    return Err("MemberPlacement range is empty or outside opening body");
                }
                if j > 0 && op.macro_placements[j - 1].range() >= placement.range() {
                    return Err("MemberPlacement ranges are not strictly ascending");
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
            for (j, u) in op.unnamed.iter().enumerate() {
                if !(op.body_lo <= u.lo && u.lo < u.hi && u.hi <= op.body_hi) {
                    return Err(
                        "NamespaceOpening unnamed unit range is empty or outside opening body",
                    );
                }
                u.check(j.checked_sub(1).map(|prior| &op.unnamed[prior]))?;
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
            e.u8(u8::from(op.is_inline)
                | (u8::from(op.owned_macro) << 1)
                | (u8::from(op.name.is_some()) << 2)
                | (u8::from(!op.unnamed.is_empty()) << 3)
                | (u8::from(!op.macro_placements.is_empty()) << 4))
                .uv(op.open_offset)
                .uv(op.body_lo)
                .uv(op.body_hi)
                .uv(op.close_offset);
            if let Some((lo, hi)) = op.name {
                e.uv(lo).uv(hi);
            }
            e.count(op.members.len());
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
            if !op.unnamed.is_empty() {
                e.count(op.unnamed.len());
                for u in &op.unnamed {
                    let scoped = if u.scope.is_some() { UnnamedUnit::SCOPED } else { 0 };
                    e.uv(u.lo).uv(u.hi).digest(&u.key).u8(u.flags | scoped);
                    if let Some(scope) = &u.scope {
                        e.bytes(scope);
                    }
                }
            }
            if !op.macro_placements.is_empty() {
                e.count(op.macro_placements.len());
                for placement in &op.macro_placements {
                    let flags =
                        u8::from(placement.paste_before) | (u8::from(placement.paste_after) << 1);
                    e.uv(placement.lo).uv(placement.hi).u8(flags);
                }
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
            if opening_flags > 31 {
                return Err(malformed(inl_at, "NamespaceOpening flags byte has a bit above 4 set"));
            }
            let is_inline = opening_flags & 1 != 0;
            let owned_macro = opening_flags & 2 != 0;
            let has_unnamed = opening_flags & 8 != 0;
            let open_offset = d.uv()?;
            let body_lo = d.uv()?;
            let body_hi = d.uv()?;
            let close_offset = d.uv()?;
            if !(open_offset <= body_lo && body_lo <= body_hi && body_hi <= close_offset) {
                return Err(malformed(op_at, "NamespaceOpening offsets are out of order"));
            }
            let name = if opening_flags & 4 != 0 {
                let name_at = d.offset();
                let (lo, hi) = (d.uv()?, d.uv()?);
                if lo > hi {
                    return Err(malformed(name_at, "NamespaceOpening name range is reversed"));
                }
                Some((lo, hi))
            } else {
                None
            };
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
            let unnamed = if has_unnamed {
                let u_list_at = d.offset();
                let u_len = d.count()?;
                if u_len == 0 {
                    return Err(malformed(
                        u_list_at,
                        "NamespaceOpening has unnamed flag set with empty unnamed list",
                    ));
                }
                let mut list: Vec<UnnamedUnit> = Vec::with_capacity(u_len.min(256));
                for _ in 0..u_len {
                    let u_at = d.offset();
                    let lo = d.uv()?;
                    let hi = d.uv()?;
                    let key = d.digest()?;
                    let stored = d.u8()?;
                    let scope = if stored & UnnamedUnit::SCOPED == 0 {
                        None
                    } else {
                        Some(d.bytes()?.to_vec())
                    };
                    if !(body_lo <= lo && lo < hi && hi <= body_hi) {
                        return Err(malformed(
                            u_at,
                            "NamespaceOpening unnamed unit range is empty or outside opening body",
                        ));
                    }
                    let flags = stored & !UnnamedUnit::SCOPED;
                    let unit = UnnamedUnit { lo, hi, key, flags, scope };
                    unit.check(list.last()).map_err(|what| malformed(u_at, what))?;
                    list.push(unit);
                }
                list
            } else {
                Vec::new()
            };
            let macro_placements = if opening_flags & 16 != 0 {
                read_member_placements(&mut d, body_lo, body_hi)?
            } else {
                Vec::new()
            };
            let op = NamespaceOpening {
                namespace_path,
                is_inline,
                owned_macro,
                open_offset,
                body_lo,
                body_hi,
                close_offset,
                name,
                members,
                barriers,
                has_skipped_group,
                in_included_root,
                unkeyed,
                unnamed,
                macro_placements,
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

fn read_member_placements(
    d: &mut Decoder<'_>,
    body_lo: u64,
    body_hi: u64,
) -> Result<Vec<MemberPlacement>, Error> {
    let start = d.offset();
    let count = d.count()?;
    if count == 0 {
        return Err(malformed(start, "NamespaceOpening has placement flag set with empty list"));
    }
    let mut placements: Vec<MemberPlacement> = Vec::with_capacity(count.min(256));
    for _ in 0..count {
        let at = d.offset();
        let lo = d.uv()?;
        let hi = d.uv()?;
        let flags = d.u8()?;
        if !(body_lo <= lo && lo < hi && hi <= body_hi) || flags > 3 {
            return Err(malformed(at, "invalid MemberPlacement range or flags"));
        }
        if placements.last().is_some_and(|p| p.range() >= (lo, hi)) {
            return Err(malformed(at, "MemberPlacement ranges are not strictly ascending"));
        }
        placements.push(MemberPlacement {
            lo,
            hi,
            paste_before: flags & 1 != 0,
            paste_after: flags & 2 != 0,
        });
    }
    Ok(placements)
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

    /// Annotates links also present in this blob's ordinary primaries row.
    pub fn into_physical_friends_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_PHYSICAL_FRIENDS, payload: self.to_bytes() }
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
// Fact kind 37: OdrUsesFact (S2, WP-429)

/// A recorded ODR use and the declaration's display name for the T2 report.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OdrUsed {
    pub key: Digest,
    pub name: String,
}

/// Per-observer evidence covering the accompanying `DefinedFact`'s declared-only keys.
/// A covered key absent from both lists is known unused. A file with an old
/// `DefinedFact` and no ODR-use row has only the legacy use evidence.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OdrUsesFact {
    /// Keys for which Kiln recorded an ODR use, in ascending order.
    pub used: Vec<OdrUsed>,
    /// Keys with incomplete ODR-use evidence, in ascending order, disjoint from used.
    pub unknown: Vec<Digest>,
    /// The keys of `used` for which Kiln records no other kind than `ClassAllocation`,
    /// in ascending order (WP-780). The definition of a constructor or destructor uses
    /// them, and no code refers to them.
    pub class_allocation: Vec<Digest>,
}

impl OdrUsesFact {
    /// Decodes and validates the two canonical key lists.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let mut d = Decoder::new(bytes);
        let count = d.count()?;
        let mut used: Vec<OdrUsed> = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            let at = d.offset();
            let key = d.digest()?;
            let name = d.str()?.to_owned();
            if used.last().is_some_and(|prev| prev.key >= key) {
                return Err(malformed(at, "OdrUsesFact used keys are not strictly ascending"));
            }
            used.push(OdrUsed { key, name });
        }
        let count = d.count()?;
        let mut unknown = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            let at = d.offset();
            let key = d.digest()?;
            if unknown.last().is_some_and(|prev| *prev >= key)
                || used.binary_search_by_key(&key, |entry| entry.key).is_ok()
            {
                return Err(malformed(at, "OdrUsesFact unknown key repeated or out of order"));
            }
            unknown.push(key);
        }
        let count = d.count()?;
        let mut class_allocation = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            let at = d.offset();
            let key = d.digest()?;
            if class_allocation.last().is_some_and(|prev| *prev >= key)
                || used.binary_search_by_key(&key, |entry| entry.key).is_err()
            {
                return Err(malformed(
                    at,
                    "OdrUsesFact class_allocation key out of order or not a used key",
                ));
            }
            class_allocation.push(key);
        }
        d.finish()?;
        Ok(Self { used, unknown, class_allocation })
    }

    /// Encodes as a canonical fact row.
    pub fn into_row(&self) -> FactRow {
        let mut e = Encoder::new();
        e.count(self.used.len());
        for used in &self.used {
            e.digest(&used.key).str(&used.name);
        }
        e.count(self.unknown.len());
        for key in &self.unknown {
            e.digest(key);
        }
        e.count(self.class_allocation.len());
        for key in &self.class_allocation {
            e.digest(key);
        }
        FactRow { kind: FACT_KIND_ODR_USES, payload: e.into_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Fact kind 7: LookupHoldsFact (`spec/migrate.md` §2.2, F1-ADL §3.2)

/// Why a lookup gets a hold rather than a respelling (`spec/migrate.md` §2.2 kind 7, F1-ADL §3.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum HoldClass {
    /// Role `Operator` and `UdSuffix` rows, `co_await`.
    HOp = 1,
    /// Implicit lookups (range-`for` `begin`/`end`, structured-binding `get`).
    HImp = 2,
    /// Per-specialisation rows and dependent entries.
    HDep = 3,
    /// Rows in read-only text or a macro body.
    HRo = 4,
    /// Keyless entity or hidden friend.
    HEnt = 5,
    /// Named call found by `Adl` alone (applied by default; fail-closed).
    HNamed = 6,
    /// A non-member function's potential argument-dependent reach from its parameter
    /// types (WP-346), not a use: forward-only. The function follows its bringers; a
    /// staying function holds none of them, and the fold reports the reach as lost
    /// (WP-407).
    HReach = 7,
}

impl HoldClass {
    /// Wire code (`1..=7`).
    pub const fn code(self) -> u64 {
        self as u64
    }

    /// Decodes a wire code.
    pub const fn from_code(code: u64) -> Option<HoldClass> {
        match code {
            1 => Some(HoldClass::HOp),
            2 => Some(HoldClass::HImp),
            3 => Some(HoldClass::HDep),
            4 => Some(HoldClass::HRo),
            5 => Some(HoldClass::HEnt),
            6 => Some(HoldClass::HNamed),
            7 => Some(HoldClass::HReach),
            _ => None,
        }
    }

    /// Canonical name used in reports and diagnostics.
    pub const fn name(self) -> &'static str {
        match self {
            HoldClass::HOp => "h_op",
            HoldClass::HImp => "h_imp",
            HoldClass::HDep => "h_dep",
            HoldClass::HRo => "h_ro",
            HoldClass::HEnt => "h_ent",
            HoldClass::HNamed => "h_named",
            HoldClass::HReach => "h_reach",
        }
    }
}

/// Reference to a declaration's unit in a [`HoldRow`] (`spec/migrate.md` §2.2 kind 7, F1-ADL §3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitRef {
    /// A keyed namespace-scope unit under `--from` (raw `KeyId` for program-wide,
    /// [`local_unit_key`] for TU-local).
    Keyed(Digest),
    /// A keyless unit under `--from`: always stays (`σ = S`).
    Pinned,
    /// A declaration outside `--from`: fixed (`σ = S`, never moves).
    Fixed,
}

impl UnitRef {
    fn encode(self, e: &mut Encoder) {
        match self {
            UnitRef::Keyed(k) => {
                e.uv(1).digest(&k);
            }
            UnitRef::Pinned => {
                e.uv(2);
            }
            UnitRef::Fixed => {
                e.uv(3);
            }
        }
    }

    fn decode(d: &mut Decoder<'_>) -> Result<UnitRef, Error> {
        let at = d.offset();
        match d.uv()? {
            1 => Ok(UnitRef::Keyed(d.digest()?)),
            2 => Ok(UnitRef::Pinned),
            3 => Ok(UnitRef::Fixed),
            _ => Err(malformed(at, "unlisted UnitRef tag")),
        }
    }
}

/// How lookup found the selected function on one [`HoldRoute`]
/// (`spec/migrate.md` §2.2 kind 7, F1-ADL §3.2).
///
/// Variants are ordered ADL-first (`AdlNs < OrdNs < OrdUdir`) so canonical
/// route lists and tie-breaking match F1-ADL §3.3.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RouteKind {
    /// ADL in an associated namespace (`σ(found) ∈ σ(bringers)`).
    /// `bringers` is non-empty and strictly ascending.
    AdlNs { bringers: Vec<UnitRef> },
    /// Ordinary namespace-scope lookup (`σ(found) = σ(holder)`).
    OrdNs,
    /// Ordinary lookup through using-directives: the units of every directive of the
    /// route's path (Kiln `route_udirs`, entry first), as a set
    /// (`σ(found) = σ(d) = σ(holder)` for every `d`; WP-245). Non-empty and strictly
    /// ascending. Wire tag 4 (tag 3, the single-directive form, is retired).
    OrdUdir { directives: Vec<UnitRef> },
}

impl RouteKind {
    /// Returns `true` iff this route kind is an ordinary route requiring a `holder`.
    pub const fn needs_holder(&self) -> bool {
        matches!(self, RouteKind::OrdNs | RouteKind::OrdUdir { .. })
    }

    fn validate(&self) -> Result<(), &'static str> {
        match self {
            RouteKind::AdlNs { bringers } => {
                if bringers.is_empty() {
                    return Err("AdlNs route has no bringers");
                }
                if bringers.windows(2).any(|w| w[0] >= w[1]) {
                    return Err("AdlNs bringers are not strictly ascending");
                }
            }
            RouteKind::OrdUdir { directives } => {
                if directives.is_empty() {
                    return Err("OrdUdir route has no directives");
                }
                if directives.windows(2).any(|w| w[0] >= w[1]) {
                    return Err("OrdUdir directives are not strictly ascending");
                }
            }
            RouteKind::OrdNs => {}
        }
        Ok(())
    }

    fn encode(&self, e: &mut Encoder) {
        match self {
            RouteKind::AdlNs { bringers } => {
                e.uv(1).count(bringers.len());
                for &b in bringers {
                    b.encode(e);
                }
            }
            RouteKind::OrdNs => {
                e.uv(2);
            }
            RouteKind::OrdUdir { directives } => {
                e.uv(4).count(directives.len());
                for &d in directives {
                    d.encode(e);
                }
            }
        }
    }

    fn decode(d: &mut Decoder<'_>) -> Result<RouteKind, Error> {
        let at = d.offset();
        match d.uv()? {
            1 => {
                let count_at = d.offset();
                let n = d.count()?;
                if n == 0 {
                    return Err(malformed(count_at, "AdlNs route has no bringers"));
                }
                let mut bringers = Vec::with_capacity(n.min(64));
                for i in 0..n {
                    let item_at = d.offset();
                    let b = UnitRef::decode(d)?;
                    if i > 0 && bringers[i - 1] >= b {
                        return Err(malformed(
                            item_at,
                            "AdlNs bringers are not strictly ascending",
                        ));
                    }
                    bringers.push(b);
                }
                Ok(RouteKind::AdlNs { bringers })
            }
            2 => Ok(RouteKind::OrdNs),
            3 => Err(malformed(at, "retired RouteKind tag 3 (single-directive ord_udir, WP-245)")),
            4 => {
                let count_at = d.offset();
                let n = d.count()?;
                if n == 0 {
                    return Err(malformed(count_at, "OrdUdir route has no directives"));
                }
                let mut directives = Vec::with_capacity(n.min(64));
                for i in 0..n {
                    let item_at = d.offset();
                    let u = UnitRef::decode(d)?;
                    if i > 0 && directives[i - 1] >= u {
                        return Err(malformed(
                            item_at,
                            "OrdUdir directives are not strictly ascending",
                        ));
                    }
                    directives.push(u);
                }
                Ok(RouteKind::OrdUdir { directives })
            }
            _ => Err(malformed(at, "unlisted RouteKind tag")),
        }
    }
}

/// One route by which lookup found the selected function (`spec/migrate.md` §2.2 kind 7).
///
/// Ordered by `(kind, found)` so ADL routes precede ordinary routes canonically.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HoldRoute {
    /// Unit of the declaration lookup found (the using-declaration shadow if any).
    pub found: UnitRef,
    /// How lookup reached `found`.
    pub kind: RouteKind,
}

impl HoldRoute {
    /// Returns `true` iff this route requires a `holder` on its [`HoldRow`].
    pub const fn needs_holder(&self) -> bool {
        self.kind.needs_holder()
    }
}

impl Ord for HoldRoute {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.kind.cmp(&other.kind).then_with(|| self.found.cmp(&other.found))
    }
}

impl PartialOrd for HoldRoute {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// One lookup-hold constraint in a [`LookupHoldsFact`] (`spec/migrate.md` §2.2 kind 7,
/// F1-ADL §3.2).
///
/// A row is a disjunction over `routes`: at least one route must stay alive under `σ`.
/// `holder` is `Some` iff at least one route in `routes` is `OrdNs` or `OrdUdir`; an
/// ADL-only row carries `holder: None`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HoldRow {
    pub class: HoldClass,
    /// File byte offset of the token or construct (reports only).
    pub site: u64,
    /// Unit holding the lookup site; present iff any route is ordinary (`OrdNs`/`OrdUdir`).
    pub holder: Option<UnitRef>,
    /// Non-empty, strictly ascending list of routes (ADL routes first).
    pub routes: Vec<HoldRoute>,
}

impl HoldRow {
    /// Checks the invariants of one row.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.routes.is_empty() {
            return Err("HoldRow routes is empty");
        }
        let mut has_ord = false;
        for (i, r) in self.routes.iter().enumerate() {
            r.kind.validate()?;
            has_ord |= r.needs_holder();
            if i > 0 && self.routes[i - 1] >= *r {
                return Err("HoldRow routes are not strictly ascending");
            }
        }
        if has_ord && self.holder.is_none() {
            return Err("HoldRow has an ordinary route without a holder");
        }
        if !has_ord && self.holder.is_some() {
            return Err("ADL-only HoldRow must not carry a holder");
        }
        Ok(())
    }

    fn dedup_key(&self) -> (&[HoldRoute], &Option<UnitRef>) {
        (&self.routes, &self.holder)
    }

    fn encode(&self, e: &mut Encoder) {
        e.uv(self.class.code()).uv(self.site);
        match self.holder {
            None => {
                e.u8(0);
            }
            Some(h) => {
                e.u8(1);
                h.encode(e);
            }
        }
        e.count(self.routes.len());
        for r in &self.routes {
            r.found.encode(e);
            r.kind.encode(e);
        }
    }

    fn decode(d: &mut Decoder<'_>) -> Result<HoldRow, Error> {
        let class_at = d.offset();
        let class = HoldClass::from_code(d.uv()?)
            .ok_or_else(|| malformed(class_at, "unlisted HoldClass value"))?;
        let site = d.uv()?;
        let holder_at = d.offset();
        let holder = match d.u8()? {
            0 => None,
            1 => Some(UnitRef::decode(d)?),
            _ => return Err(malformed(holder_at, "boolean byte is not 0 or 1")),
        };
        let routes_at = d.offset();
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(routes_at, "HoldRow routes is empty"));
        }
        let mut routes = Vec::with_capacity(n.min(32));
        let mut has_ord = false;
        for i in 0..n {
            let item_at = d.offset();
            let found = UnitRef::decode(d)?;
            let kind = RouteKind::decode(d)?;
            has_ord |= kind.needs_holder();
            let route = HoldRoute { found, kind };
            if i > 0 && routes[i - 1] >= route {
                return Err(malformed(item_at, "HoldRow routes are not strictly ascending"));
            }
            routes.push(route);
        }
        if has_ord && holder.is_none() {
            return Err(malformed(holder_at, "HoldRow has an ordinary route without a holder"));
        }
        if !has_ord && holder.is_some() {
            return Err(malformed(holder_at, "ADL-only HoldRow must not carry a holder"));
        }
        Ok(HoldRow { class, site, holder, routes })
    }
}

/// Built-in fact kind 7 (`FACT_KIND_LOOKUP_HOLDS`): σ-free lookup holds for calls that
/// cannot be respelled (`spec/migrate.md` §2.2, F1-ADL §3.2).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LookupHoldsFact {
    /// Non-empty, deduplicated and strictly ascending by `(routes, holder)`.
    pub rows: Vec<HoldRow>,
}

impl LookupHoldsFact {
    /// Canonicalises and deduplicates `rows` into a valid `LookupHoldsFact`
    /// (`spec/migrate.md` §2.2 kind 7).
    ///
    /// Within each row, `bringers`, `directives` and `routes` are sorted and deduplicated. Rows sharing
    /// `(routes, holder)` are deduplicated by keeping the row with the **least `(class, site)`**
    /// (least [`HoldClass`] wire code first, so mandatory hold classes `h_op..=h_ent` take
    /// precedence over `h_named`, then least `site` offset). The resulting rows are strictly
    /// ascending by `(routes, holder)`.
    pub fn from_rows(rows: Vec<HoldRow>) -> Result<LookupHoldsFact, &'static str> {
        if rows.is_empty() {
            return Err("LookupHoldsFact is empty");
        }
        let mut deduped: BTreeMap<(Vec<HoldRoute>, Option<UnitRef>), (HoldClass, u64)> =
            BTreeMap::new();
        for mut row in rows {
            if row.routes.is_empty() {
                return Err("HoldRow routes is empty");
            }
            let mut has_ord = false;
            for route in &mut row.routes {
                match &mut route.kind {
                    RouteKind::AdlNs { bringers } => {
                        if bringers.is_empty() {
                            return Err("AdlNs route has no bringers");
                        }
                        bringers.sort();
                        bringers.dedup();
                    }
                    RouteKind::OrdUdir { directives } => {
                        if directives.is_empty() {
                            return Err("OrdUdir route has no directives");
                        }
                        directives.sort();
                        directives.dedup();
                    }
                    RouteKind::OrdNs => {}
                }
                has_ord |= route.needs_holder();
            }
            if has_ord && row.holder.is_none() {
                return Err("HoldRow has an ordinary route without a holder");
            }
            if !has_ord && row.holder.is_some() {
                return Err("ADL-only HoldRow must not carry a holder");
            }
            row.routes.sort();
            row.routes.dedup();
            let meta = (row.class, row.site);
            deduped
                .entry((row.routes, row.holder))
                .and_modify(|cur| {
                    if meta < *cur {
                        *cur = meta;
                    }
                })
                .or_insert(meta);
        }
        let rows: Vec<HoldRow> = deduped
            .into_iter()
            .map(|((routes, holder), (class, site))| HoldRow { class, site, holder, routes })
            .collect();
        let fact = LookupHoldsFact { rows };
        fact.validate()?;
        Ok(fact)
    }

    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.rows.is_empty() {
            return Err("LookupHoldsFact is empty");
        }
        for (i, row) in self.rows.iter().enumerate() {
            row.validate()?;
            if i > 0 && self.rows[i - 1].dedup_key() >= row.dedup_key() {
                return Err("LookupHoldsFact rows are not strictly ascending by (routes, holder)");
            }
        }
        Ok(())
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok(), "invalid LookupHoldsFact: {:?}", self.validate());
        let mut e = Encoder::new();
        e.count(self.rows.len());
        for row in &self.rows {
            row.encode(&mut e);
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<LookupHoldsFact, Error> {
        let mut d = Decoder::new(bytes);
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(0, "LookupHoldsFact is empty"));
        }
        let mut rows: Vec<HoldRow> = Vec::with_capacity(n.min(1024));
        for i in 0..n {
            let at = d.offset();
            let row = HoldRow::decode(&mut d)?;
            if i > 0 && rows[i - 1].dedup_key() >= row.dedup_key() {
                return Err(malformed(
                    at,
                    "LookupHoldsFact rows are not strictly ascending by (routes, holder)",
                ));
            }
            rows.push(row);
        }
        d.finish()?;
        Ok(LookupHoldsFact { rows })
    }

    /// Decodes an S6 fact. Each row has one direct ordinary route and holder,
    /// making the row a same-side requirement for that candidate.
    pub fn from_ordinary_lookup_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let fact = Self::from_bytes(bytes)?;
        if fact.rows.iter().any(|row| {
            row.class != HoldClass::HDep
                || !matches!(row.routes.as_slice(), [HoldRoute { kind: RouteKind::OrdNs, .. }])
        }) {
            return Err(malformed(0, "ordinary_lookup row needs one direct dependent route"));
        }
        Ok(fact)
    }

    /// Wraps a definition-time ordinary lookup fact for S6.
    pub fn into_ordinary_lookup_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_ORDINARY_LOOKUP, payload: self.to_bytes() }
    }

    /// Wraps as a [`FactRow`].
    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_LOOKUP_HOLDS, payload: self.to_bytes() }
    }
}

// ---------------------------------------------------------------------------
// Fact kind 32: DestinationFact (WP-193 FR2, `09` §4 S5 and §5.3 `inline_mismatch`)

/// What a declaration at a prefix of `--to` is (`DestinationDecl::what`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum DestinationKind {
    /// A declaration of the namespace the prefix resolves to in Kiln's tables
    /// (predicate (a), `spec/migrate.md` §2.2), which is not inline (Kiln's
    /// entity flag).
    Namespace = 1,
    /// As [`DestinationKind::Namespace`], for an inline namespace.
    InlineNamespace = 2,
    /// An entry of the prefix's parent's table that is not one namespace
    /// declared in the parent itself: a class, a typedef or alias, a variable,
    /// a function, an enumerator, a namespace alias, a using-declaration, a
    /// hidden friend, a second namespace, or a namespace reached through an
    /// inline namespace (predicate (a); the fold refuses the rule,
    /// `to_not_namespace`).
    NotNamespace = 3,
    /// Anything else bearing a component the rename writes (predicate (b),
    /// WP-193 package K1; fix round 4's lookup model until then): a
    /// declaration of any kind and scope named so, a dependent name Kiln
    /// records with that name, or a macro definition of it (by membership in
    /// the preprocessing record, cause `kiln/macro-state` when the record
    /// cannot list them all). The fold refuses every renamed opening
    /// `to_ambiguous`.
    Ambiguous = 4,
}

impl DestinationKind {
    pub const fn code(self) -> u64 {
        self as u64
    }

    pub const fn from_code(code: u64) -> Option<DestinationKind> {
        match code {
            1 => Some(DestinationKind::Namespace),
            2 => Some(DestinationKind::InlineNamespace),
            3 => Some(DestinationKind::NotNamespace),
            4 => Some(DestinationKind::Ambiguous),
            _ => None,
        }
    }
}

/// One declaration at a prefix of `--to`, in the blob's file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DestinationDecl {
    /// How many leading components of `--to` the declaration names (`1..=to.len()`).
    pub depth: u64,
    pub kind: DestinationKind,
    /// Byte offset of the declaration's first token in the blob's file.
    pub offset: u64,
    /// What the declaration is, for a person (`namespace`, `struct`, `typedef`,
    /// `namespace alias`, …); not empty.
    pub what: String,
}

/// One opening of `rule.from` in the blob's file that the destination's checks
/// read (WP-193 fix round 3): the opening's first token is at `offset` (the
/// fold's block `open_offset`), its closing brace ends at `close` (the block's
/// `close_offset`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DestinationOpening {
    /// Byte offset of the opening's first token (expansion location) in the file.
    pub offset: u64,
    /// Byte offset just past the opening's closing brace (expansion location) in
    /// the file; `offset + 2 <= close` (the opening's text holds at least its `{`
    /// and `}`), so `close` encodes with a first byte of 2 or more, which a fix
    /// round 3 reader takes for `forbids_tail` and rejects. The fold keys the opening by it (WP-193 fix
    /// round 4, WD4): every reading of one opening text ends at the same brace,
    /// while a reading in which a macro before `namespace` expands to nothing
    /// (`INL namespace legacy {`) starts later than one in which it is `inline`.
    pub close: u64,
    /// The opening is `inline` (the namespace is inline in this observer) or has a
    /// written attribute, and `--to` writes more than one component there (WC3,
    /// `nested_opening`).
    pub forbids_tail: bool,
    /// `0`, or the 1-based index of the least component of `--to` that an
    /// object-like macro defined at the opening's name token names (WC1,
    /// `to_is_macro`).
    pub macro_depth: u64,
}

/// Built-in fact kind 32 (`FACT_KIND_DESTINATION`): the declarations at a prefix
/// of `--to` written in the blob's file, and the openings of `rule.from` there
/// that a destination check refuses, as one observer reads them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DestinationFact {
    /// Strictly ascending.
    pub decls: Vec<DestinationDecl>,
    /// Strictly ascending by `offset`; each with `forbids_tail || macro_depth > 0`.
    /// `decls` and `openings` are not both empty.
    pub openings: Vec<DestinationOpening>,
}

impl DestinationFact {
    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.decls.is_empty() && self.openings.is_empty() {
            return Err("DestinationFact is empty");
        }
        for (i, o) in self.openings.iter().enumerate() {
            if !o.forbids_tail && o.macro_depth == 0 {
                return Err("DestinationOpening records nothing");
            }
            if o.close < o.offset.saturating_add(2) {
                return Err("DestinationOpening closes before its `{` and `}`");
            }
            if i > 0 && self.openings[i - 1].offset >= o.offset {
                return Err("DestinationFact openings are not strictly ascending");
            }
        }
        for (i, d) in self.decls.iter().enumerate() {
            if d.depth == 0 {
                return Err("DestinationDecl depth is 0");
            }
            if d.what.is_empty() {
                return Err("DestinationDecl has an empty description");
            }
            if i > 0 && self.decls[i - 1] >= *d {
                return Err("DestinationFact decls are not strictly ascending");
            }
        }
        Ok(())
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        e.count(self.decls.len());
        for d in &self.decls {
            e.uv(d.depth).uv(d.kind.code()).uv(d.offset).str(&d.what);
        }
        e.count(self.openings.len());
        for o in &self.openings {
            e.uv(o.offset).uv(o.close).u8(u8::from(o.forbids_tail)).uv(o.macro_depth);
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<DestinationFact, Error> {
        let mut d = Decoder::new(bytes);
        let n = d.count()?;
        let mut decls: Vec<DestinationDecl> = Vec::with_capacity(n.min(1024));
        for i in 0..n {
            let at = d.offset();
            let depth = d.uv()?;
            if depth == 0 {
                return Err(malformed(at, "DestinationDecl depth is 0"));
            }
            let kind_at = d.offset();
            let kind = DestinationKind::from_code(d.uv()?)
                .ok_or_else(|| malformed(kind_at, "unknown DestinationKind"))?;
            let offset = d.uv()?;
            let what_at = d.offset();
            let what = d.str()?.to_owned();
            if what.is_empty() {
                return Err(malformed(what_at, "DestinationDecl has an empty description"));
            }
            let decl = DestinationDecl { depth, kind, offset, what };
            if i > 0 && decls[i - 1] >= decl {
                return Err(malformed(at, "DestinationFact decls are not strictly ascending"));
            }
            decls.push(decl);
        }
        let n = d.count()?;
        let mut openings: Vec<DestinationOpening> = Vec::with_capacity(n.min(1024));
        for i in 0..n {
            let at = d.offset();
            let offset = d.uv()?;
            let close_at = d.offset();
            let close = d.uv()?;
            if close < offset.saturating_add(2) {
                return Err(malformed(
                    close_at,
                    "DestinationOpening closes before its `{` and `}`",
                ));
            }
            let flag_at = d.offset();
            let forbids_tail = match d.u8()? {
                0 => false,
                1 => true,
                _ => {
                    return Err(malformed(
                        flag_at,
                        "DestinationOpening forbids_tail is not 0 or 1",
                    ));
                }
            };
            let macro_depth = d.uv()?;
            if !forbids_tail && macro_depth == 0 {
                return Err(malformed(at, "DestinationOpening records nothing"));
            }
            if i > 0 && openings[i - 1].offset >= offset {
                return Err(malformed(at, "DestinationFact openings are not strictly ascending"));
            }
            openings.push(DestinationOpening { offset, close, forbids_tail, macro_depth });
        }
        d.finish()?;
        if decls.is_empty() && openings.is_empty() {
            return Err(malformed(0, "DestinationFact is empty"));
        }
        Ok(DestinationFact { decls, openings })
    }

    /// Wraps as a [`FactRow`].
    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_DESTINATION, payload: self.to_bytes() }
    }
}

/// The inline-ness the observers give the namespace at one prefix of `--to`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DestinationPrefix {
    /// Leading components of `--to` (`1..=to.len()`).
    pub depth: u64,
    /// Some observer declares the namespace and it is inline there.
    pub inline: bool,
    /// Some observer declares the namespace and it is not inline there.
    pub non_inline: bool,
}

/// Root-level basis extension row kind 32 ([`BASIS_EXT_DESTINATION`]): for each
/// prefix of `--to` that some observer declares as a namespace, whether it is
/// inline (WP-193 FR2). Absent when no observer declares any.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DestinationExtension {
    /// Strictly ascending by `depth`; each with `inline || non_inline`; not empty.
    pub prefixes: Vec<DestinationPrefix>,
}

impl DestinationExtension {
    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.prefixes.is_empty() {
            return Err("DestinationExtension is empty");
        }
        for (i, p) in self.prefixes.iter().enumerate() {
            if p.depth == 0 {
                return Err("DestinationPrefix depth is 0");
            }
            if !p.inline && !p.non_inline {
                return Err("DestinationPrefix declares nothing");
            }
            if i > 0 && self.prefixes[i - 1].depth >= p.depth {
                return Err("DestinationExtension prefixes are not strictly ascending");
            }
        }
        Ok(())
    }

    /// The prefix of `depth` components, if some observer declares it.
    pub fn prefix(&self, depth: u64) -> Option<&DestinationPrefix> {
        self.prefixes.binary_search_by_key(&depth, |p| p.depth).ok().map(|i| &self.prefixes[i])
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        e.count(self.prefixes.len());
        for p in &self.prefixes {
            e.uv(p.depth).u8(u8::from(p.inline) | (u8::from(p.non_inline) << 1));
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<DestinationExtension, Error> {
        let mut d = Decoder::new(bytes);
        let n = d.count()?;
        let mut prefixes: Vec<DestinationPrefix> = Vec::with_capacity(n.min(64));
        for i in 0..n {
            let at = d.offset();
            let depth = d.uv()?;
            if depth == 0 {
                return Err(malformed(at, "DestinationPrefix depth is 0"));
            }
            let flags_at = d.offset();
            let flags = d.u8()?;
            if flags == 0 || flags > 3 {
                return Err(malformed(flags_at, "DestinationPrefix flags are not 1, 2 or 3"));
            }
            if i > 0 && prefixes[i - 1].depth >= depth {
                return Err(malformed(
                    at,
                    "DestinationExtension prefixes are not strictly ascending",
                ));
            }
            prefixes.push(DestinationPrefix {
                depth,
                inline: flags & 1 != 0,
                non_inline: flags & 2 != 0,
            });
        }
        d.finish()?;
        if prefixes.is_empty() {
            return Err(malformed(0, "DestinationExtension is empty"));
        }
        Ok(DestinationExtension { prefixes })
    }
}

/// Root-level basis extension row kind 33 ([`BASIS_EXT_DIRECTIVE_FALLBACK`],
/// WP-361): the namespace-scope using-directives whose image a contest between
/// includers left to the fallback, each by its file and the offset of its place
/// as the survey records it (kind 21's `file_offset`). Every includer keeps such
/// a directive as written: a follower is not written from the global namespace,
/// and a pair is not written. The run only ever adds to it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct DirectiveFallback {
    /// Strictly ascending by `(file, offset)`; not empty when encoded.
    pub sites: Vec<(Vec<u8>, u64)>,
}

impl DirectiveFallback {
    /// Whether the directive at `offset` of `file` is in the set.
    pub fn contains(&self, file: &[u8], offset: u64) -> bool {
        self.sites.binary_search_by(|(f, o)| f.as_slice().cmp(file).then(o.cmp(&offset))).is_ok()
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(!self.sites.is_empty() && self.sites.windows(2).all(|w| w[0] < w[1]));
        let mut e = Encoder::new();
        e.count(self.sites.len());
        for (file, offset) in &self.sites {
            e.bytes(file).uv(*offset);
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<DirectiveFallback, Error> {
        let mut d = Decoder::new(bytes);
        let n = d.count()?;
        let mut sites: Vec<(Vec<u8>, u64)> = Vec::with_capacity(n.min(64));
        for _ in 0..n {
            let at = d.offset();
            let file = d.bytes()?.to_vec();
            let offset = d.uv()?;
            if !is_file_path(&file) {
                return Err(malformed(at, "DirectiveFallback file is not a file path"));
            }
            if sites.last().is_some_and(|last| *last >= (file.clone(), offset)) {
                return Err(malformed(at, "DirectiveFallback sites are not strictly ascending"));
            }
            sites.push((file, offset));
        }
        d.finish()?;
        if sites.is_empty() {
            return Err(malformed(0, "DirectiveFallback is empty"));
        }
        Ok(DirectiveFallback { sites })
    }
}

/// Root-level basis extension row kind 34 ([`BASIS_EXT_BRINGER_HOLDERS`],
/// WP-264): the units for which verify rejected an image that kept a name
/// past a bringer, by unit key. In their text P0 reads every bringer as
/// before WP-264: a route dead at a bringer kills the anchor. The run only
/// ever adds to it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BringerHolders {
    /// Strictly ascending; not empty when encoded.
    pub units: Vec<Digest>,
}

impl BringerHolders {
    /// Whether `unit` is in the set.
    pub fn contains(&self, unit: &Digest) -> bool {
        self.units.binary_search(unit).is_ok()
    }

    /// Encodes to canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(!self.units.is_empty() && self.units.windows(2).all(|w| w[0] < w[1]));
        let mut e = Encoder::new();
        e.count(self.units.len());
        for unit in &self.units {
            e.digest(unit);
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<BringerHolders, Error> {
        let mut d = Decoder::new(bytes);
        let n = d.count()?;
        let mut units: Vec<Digest> = Vec::with_capacity(n.min(64));
        for _ in 0..n {
            let at = d.offset();
            let unit = d.digest()?;
            if units.last().is_some_and(|last| *last >= unit) {
                return Err(malformed(at, "BringerHolders units are not strictly ascending"));
            }
            units.push(unit);
        }
        d.finish()?;
        if units.is_empty() {
            return Err(malformed(0, "BringerHolders is empty"));
        }
        Ok(BringerHolders { units })
    }
}

// ---------------------------------------------------------------------------
// Fact kind 33: ReadingFact (WP-193 K2, the reading guard of WA-K1; role rows
// from WP-193 K3, the design revisit of 2026-12-01 §3.1)

/// The payload version of kind 33 written from WP-193 K3 (role rows). A K2
/// payload (version 1, offsets only) starts with its instance count, never 0,
/// so this payload starts with a 0 byte and then the version: the reader
/// rejects the old payload rather than misread it.
pub const READING_PAYLOAD_VERSION: u64 = 2;

/// Why a reading's role row did not write its block row (`MembersFact`):
/// [`OpeningRole::complete`] (WP-193 K3, design revisit §3.1). Each is one
/// place the members writer declined an opening; the fold refuses a block at
/// whose offset any lexing reading has such a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum RoleGap {
    /// The name token is not in this reading (in another file or inclusion).
    NameElsewhere = 1,
    /// A brace of the body is not in this reading's file.
    BraceElsewhere = 2,
    /// The definition's two ends lie in different inclusions or files.
    SpansInclusions = 3,
    /// The opening is written inside a linkage specification or `export`
    /// block under `--from` (that block, not this opening, is the member).
    LinkageBlock = 4,
    /// A nested opening written wholly by one macro invocation (`W2`): its
    /// units are members of the enclosing opening.
    WholeMacroNested = 5,
    /// The body's bounds are not inside the definition's bounds.
    Bounds = 6,
    /// No namespace path.
    NoPath = 7,
    /// Another opening of this reading at the same offset (not a component
    /// of a nested-name definition) wrote the block row.
    OffsetShared = 8,
}

impl RoleGap {
    /// The wire code (non-zero).
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// Decodes a non-zero code.
    pub const fn from_code(code: u8) -> Option<RoleGap> {
        Some(match code {
            1 => RoleGap::NameElsewhere,
            2 => RoleGap::BraceElsewhere,
            3 => RoleGap::SpansInclusions,
            4 => RoleGap::LinkageBlock,
            5 => RoleGap::WholeMacroNested,
            6 => RoleGap::Bounds,
            7 => RoleGap::NoPath,
            8 => RoleGap::OffsetShared,
            _ => return None,
        })
    }

    /// The reason as a note prints it.
    pub const fn name(self) -> &'static str {
        match self {
            RoleGap::NameElsewhere => "name_elsewhere",
            RoleGap::BraceElsewhere => "brace_elsewhere",
            RoleGap::SpansInclusions => "spans_inclusions",
            RoleGap::LinkageBlock => "linkage_block",
            RoleGap::WholeMacroNested => "whole_macro_nested",
            RoleGap::Bounds => "bounds",
            RoleGap::NoPath => "no_path",
            RoleGap::OffsetShared => "offset_shared",
        }
    }
}

/// The role one reading gives one namespace-definition whose keyword lies in
/// it: one row per `Namespace` declaration (each component of `namespace
/// a::b {` has its own), written by the members writer for every opening it
/// considers, the ones it declines included (WP-193 K3, design revisit §3.1).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[allow(clippy::struct_excessive_bools, reason = "independent wire facts of one role row")]
pub struct OpeningRole {
    /// The offset blocks are keyed by ([`NamespaceOpening::open_offset`]); for
    /// a declined opening, the offset of its first token's expansion.
    pub open: u64,
    /// `(index, count)`: the component of a nested-name definition this row
    /// is (`(0, 1)` for a plain one); `index < count`.
    pub component: (u64, u64),
    /// Index into [`ReadingFact::paths`]: the namespace's absolute path, every
    /// enclosing namespace counted (inline and unnamed ones included).
    pub path: u64,
    /// The name token's range `[lo, hi)` in this reading's file; `None`: the
    /// namespace is unnamed, or the name is not in this reading.
    pub name: Option<(u64, u64)>,
    /// The name token's location is a file location (not a macro's): the token
    /// is spelled there. `false` when `name` is `None`.
    pub spelled: bool,
    /// The namespace is inline (Kiln's entity flag).
    pub inline: bool,
    /// [`NamespaceOpening::in_included_root`].
    pub in_included_root: bool,
    /// The path starts with `rule.from`.
    pub under_from: bool,
    /// `None`: this reading wrote the opening's block row (or is an outer
    /// component of a definition that did); else why not.
    pub complete: Option<RoleGap>,
}

/// One reading of the blob's file by the observer: the main file, or one
/// inclusion of it (an `Entered`, `Imported` or `Embedded` row of Kiln's
/// preprocessing record), in entry order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ReadInstance {
    /// Nothing is recorded for this reading (an import, an `#embed`, a record
    /// with a gap): every byte counts as lexed and no opening as recorded, so a
    /// block in the file refuses (cause `kiln/per-inclusion-reading`). Then
    /// `skipped` and `roles` are empty.
    pub opaque: bool,
    /// The groups this reading skips, `[lo, hi)` file byte offsets, ascending
    /// and disjoint, each non-empty: from the end of a not-taken or
    /// not-evaluated conditional directive's line to the `#` of the next
    /// directive of its conditional (to end of file when unterminated).
    pub skipped: Vec<(u64, u64)>,
    /// One role row per namespace-definition whose first token lies in this
    /// reading, of any namespace, ascending (`OpeningRole`'s order).
    pub roles: Vec<OpeningRole>,
}

impl ReadInstance {
    /// Whether this reading lexes any byte of `[lo, hi)` (`lo < hi`): `false`
    /// iff the range lies inside one skipped group. An opaque reading lexes
    /// every byte.
    pub fn lexes(&self, lo: u64, hi: u64) -> bool {
        if self.opaque {
            return true;
        }
        let at = self.skipped.partition_point(|&(_, h)| h <= lo);
        !self.skipped.get(at).is_some_and(|&(l, h)| l <= lo && hi <= h)
    }

    /// The role rows at offset `open`, in order.
    pub fn roles_at(&self, open: u64) -> &[OpeningRole] {
        let lo = self.roles.partition_point(|r| r.open < open);
        let hi = self.roles.partition_point(|r| r.open <= open);
        &self.roles[lo..hi]
    }
}

/// Built-in fact kind 33 (`FACT_KIND_READING`): every reading of the blob's
/// file by one observer (`spec/migrate.md` §2.2). Written for every owned file
/// the observer reads or probes, whether or not it has another fact: the fold
/// accounts for each block in every reading that lexes it by the role rows
/// at its offset (WA-K1, WA-K3).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ReadingFact {
    /// The namespace paths [`OpeningRole::path`] indexes, strictly ascending.
    pub paths: Vec<Vec<Vec<u8>>>,
    /// The file was only probed (`__has_include`; not yet `__has_embed`, whose
    /// query row Kiln writes with no file): no reading lexed a byte of it. Then
    /// `instances` is empty; otherwise it is not.
    pub probed_only: bool,
    /// In entry order.
    pub instances: Vec<ReadInstance>,
}

fn check_read_instance(r: &ReadInstance, paths: usize) -> Result<(), &'static str> {
    if r.opaque && !(r.skipped.is_empty() && r.roles.is_empty()) {
        return Err("ReadInstance is opaque and records something");
    }
    let mut prev_hi = 0u64;
    for (i, &(lo, hi)) in r.skipped.iter().enumerate() {
        if lo >= hi {
            return Err("ReadInstance skipped group is empty");
        }
        if i > 0 && lo < prev_hi {
            return Err("ReadInstance skipped groups are not ascending and disjoint");
        }
        prev_hi = hi;
    }
    if r.roles.windows(2).any(|w| w[0] > w[1]) {
        return Err("ReadInstance roles are not ascending");
    }
    for role in &r.roles {
        if role.component.0 >= role.component.1 {
            return Err("OpeningRole component index is not below its count");
        }
        if role.path >= paths as u64 {
            return Err("OpeningRole path index is out of range");
        }
        if role.name.is_some_and(|(lo, hi)| hi < lo) {
            return Err("OpeningRole name range is reversed");
        }
        if role.name.is_none() && role.spelled {
            return Err("OpeningRole is spelled with no name");
        }
    }
    Ok(())
}

impl ReadingFact {
    /// Checks invariants.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.probed_only != self.instances.is_empty() {
            return Err("ReadingFact has no instance and is not probed only, or both");
        }
        if self.paths.windows(2).any(|w| w[0] >= w[1]) {
            return Err("ReadingFact paths are not strictly ascending");
        }
        self.instances.iter().try_for_each(|r| check_read_instance(r, self.paths.len()))
    }

    /// The path of `role`.
    pub fn path_of(&self, role: &OpeningRole) -> &[Vec<u8>] {
        usize::try_from(role.path).ok().and_then(|i| self.paths.get(i)).map_or(&[], Vec::as_slice)
    }

    /// Encodes to canonical bytes: `u8 0`, `uv` version, the path table, then
    /// per instance `u8 opaque`, the skipped groups as deltas, and the roles,
    /// each `open` as a delta from the previous row's.
    pub fn to_bytes(&self) -> Vec<u8> {
        debug_assert!(self.validate().is_ok());
        let mut e = Encoder::new();
        e.u8(0).uv(READING_PAYLOAD_VERSION);
        e.count(self.paths.len());
        for p in &self.paths {
            e.count(p.len());
            for seg in p {
                e.bytes(seg);
            }
        }
        e.bool(self.probed_only);
        e.count(self.instances.len());
        for r in &self.instances {
            e.u8(u8::from(r.opaque));
            e.count(r.skipped.len());
            let mut at = 0u64;
            for &(lo, hi) in &r.skipped {
                e.uv(lo - at).uv(hi - lo);
                at = hi;
            }
            e.count(r.roles.len());
            let mut at = 0u64;
            for role in &r.roles {
                e.uv(role.open - at).uv(role.component.0).uv(role.component.1).uv(role.path);
                at = role.open;
                match role.name {
                    None => {
                        e.u8(0);
                    }
                    Some((lo, hi)) => {
                        e.u8(1).uv(lo).uv(hi - lo);
                    }
                }
                let flags = u8::from(role.spelled)
                    | (u8::from(role.inline) << 1)
                    | (u8::from(role.in_included_root) << 2)
                    | (u8::from(role.under_from) << 3);
                e.u8(flags).u8(role.complete.map_or(0, RoleGap::code));
            }
        }
        e.into_bytes()
    }

    /// Decodes and validates from bytes. A payload of another version (K2's
    /// offsets-only rows included) is malformed.
    pub fn from_bytes(bytes: &[u8]) -> Result<ReadingFact, Error> {
        let mut d = Decoder::new(bytes);
        if d.u8()? != 0 || d.uv()? != READING_PAYLOAD_VERSION {
            return Err(malformed(0, "ReadingFact payload version is not 2 (role rows)"));
        }
        let np = d.count()?;
        let mut paths = Vec::with_capacity(np.min(1024));
        for _ in 0..np {
            let k = d.count()?;
            let mut p = Vec::with_capacity(k.min(64));
            for _ in 0..k {
                p.push(d.bytes()?.to_vec());
            }
            paths.push(p);
        }
        let probed_only = d.bool()?;
        let n = d.count()?;
        let mut instances = Vec::with_capacity(n.min(256));
        for _ in 0..n {
            let at = d.offset();
            let opaque = match d.u8()? {
                0 => false,
                1 => true,
                _ => return Err(malformed(at, "boolean byte is not 0 or 1")),
            };
            let k = d.count()?;
            let mut skipped = Vec::with_capacity(k.min(4096));
            let mut prev = 0u64;
            for _ in 0..k {
                let g_at = d.offset();
                let lo = prev
                    .checked_add(d.uv()?)
                    .ok_or_else(|| malformed(g_at, "ReadInstance offset overflows"))?;
                let len = d.uv()?;
                if len == 0 {
                    return Err(malformed(g_at, "ReadInstance skipped group is empty"));
                }
                let hi = lo
                    .checked_add(len)
                    .ok_or_else(|| malformed(g_at, "ReadInstance offset overflows"))?;
                skipped.push((lo, hi));
                prev = hi;
            }
            let k = d.count()?;
            let mut roles = Vec::with_capacity(k.min(4096));
            let mut prev = 0u64;
            for _ in 0..k {
                let r_at = d.offset();
                let open = prev
                    .checked_add(d.uv()?)
                    .ok_or_else(|| malformed(r_at, "OpeningRole offset overflows"))?;
                prev = open;
                let component = (d.uv()?, d.uv()?);
                let path = d.uv()?;
                let name = match d.u8()? {
                    0 => None,
                    1 => {
                        let lo = d.uv()?;
                        let hi = lo
                            .checked_add(d.uv()?)
                            .ok_or_else(|| malformed(r_at, "OpeningRole offset overflows"))?;
                        Some((lo, hi))
                    }
                    _ => return Err(malformed(r_at, "OpeningRole name tag is not 0 or 1")),
                };
                let flags = d.u8()?;
                if flags & !0x0f != 0 {
                    return Err(malformed(r_at, "OpeningRole flags has unknown bits"));
                }
                let complete =
                    match d.u8()? {
                        0 => None,
                        c => Some(RoleGap::from_code(c).ok_or_else(|| {
                            malformed(r_at, "OpeningRole complete code is unknown")
                        })?),
                    };
                roles.push(OpeningRole {
                    open,
                    component,
                    path,
                    name,
                    spelled: flags & 1 != 0,
                    inline: flags & 2 != 0,
                    in_included_root: flags & 4 != 0,
                    under_from: flags & 8 != 0,
                    complete,
                });
            }
            instances.push(ReadInstance { opaque, skipped, roles });
        }
        d.finish()?;
        let rf = ReadingFact { paths, probed_only, instances };
        rf.validate().map_err(|w| malformed(0, w))?;
        Ok(rf)
    }

    /// Wraps as a [`FactRow`].
    pub fn into_row(&self) -> FactRow {
        FactRow { kind: FACT_KIND_READING, payload: self.to_bytes() }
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

/// Why an entity is in the stay set (`09-namespace-migration.md` §4,
/// `docs/design/notes/195ka-h-at-fold-names-macros.md` §5).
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
    /// OWN-G3: unit with a declaration in a root opening written in a `--rebuilt`
    /// file, held until derived edits (M4-G1) are wired.
    S1gGenerated = 8,
    /// The entity and the class that physically writes its friend declaration stay together.
    PhysicalFriend = 9,
    /// Unit declared or named by an unvouched owned file (Design 11 §1.1).
    S8Frozen = 10,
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
            8 => Some(StayReason::S1gGenerated),
            9 => Some(StayReason::PhysicalFriend),
            10 => Some(StayReason::S8Frozen),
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
    /// M2: every parsed member stays in every observer -> untouched. A skipped
    /// group decides no disposition (WP-252 D-skip, design 195-Ka §2.3).
    AllStayers = 2,
    /// M3: parsed stayers and movers -> rename and wrap runs (with wraps `Wired`), or
    /// the root refuses `stay_not_honoured` (rule H-F; always with `Unwired`).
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

/// One root opening of a file whose stayer runs the map wraps (kind 41).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RootMoverSet {
    /// The root opening's `open_offset` (its [`BlockDecision`]'s).
    pub open_offset: u64,
    /// The root's subtree movers over every observer, strictly ascending. The pin
    /// set of the one refusal (`stay_not_honoured`, design 194r §2.6). The fold
    /// never writes it empty (after D-skip a root with a stayer has a mover); the
    /// map fails `wrap_pins_empty` on an empty one.
    pub movers: Vec<Digest>,
    /// The `open_offset`s of the openings of the root's subtree in this file whose
    /// [`BlockDecision::runs`] is not empty (the root's own included), strictly
    /// ascending and not empty for kind 41.
    pub blocks: Vec<u64>,
}

/// A macro-opened root with a leading transition and optional stayer runs.
#[derive(Clone, Debug)]
pub struct MacroRootCut {
    /// First mover's file offset, after the macro-written header.
    pub first_mover: u64,
    /// Root opening, shared mover pins and blocks with stayer runs.
    pub root: RootMoverSet,
}

/// Kind 42, sorted by the file offset of the root openings.
#[derive(Debug)]
pub struct MacroRootCuts(pub Vec<MacroRootCut>);

impl MacroRootCuts {
    /// Encodes the leading cuts and their shared pin and run sets.
    pub fn into_row(&self) -> FactRow {
        let mut e = Encoder::new();
        e.count(self.0.len());
        for cut in &self.0 {
            e.uv(cut.first_mover);
            cut.root.encode(&mut e);
        }
        FactRow { kind: BASIS_FILE_EXT_MACRO_ROOT_CUTS, payload: e.into_bytes() }
    }

    /// Decodes the canonical, ascending entries.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let mut d = Decoder::new(bytes);
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(0, "MacroRootCuts must have at least one root"));
        }
        let mut rows: Vec<MacroRootCut> = Vec::with_capacity(n.min(64));
        for _ in 0..n {
            let at = d.offset();
            let first_mover = d.uv()?;
            let root = RootMoverSet::decode(&mut d)?;
            if first_mover <= root.open_offset
                || root.movers.is_empty()
                || rows.last().is_some_and(|prev| prev.root.open_offset >= root.open_offset)
            {
                return Err(malformed(at, "invalid MacroRootCuts entry"));
            }
            rows.push(MacroRootCut { first_mover, root });
        }
        d.finish()?;
        Ok(Self(rows))
    }

    /// Returns the cut and pins for this root opening.
    pub fn into_cut(self, open_offset: u64) -> Option<MacroRootCut> {
        self.0.into_iter().find(|entry| entry.root.open_offset == open_offset)
    }
}

/// Kind 43 (WP-1036): [`AliasEntry::lo`] of each alias for which two observers recorded two
/// targets, and of its re-declarations in the file, strictly ascending. No one spelling is right for both, so each keeps the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitAliases(pub Vec<u64>);

impl SplitAliases {
    /// Encodes the offsets.
    pub fn into_row(&self) -> FactRow {
        let mut e = Encoder::new();
        e.count(self.0.len());
        for &lo in &self.0 {
            e.uv(lo);
        }
        FactRow { kind: BASIS_FILE_EXT_SPLIT_ALIASES, payload: e.into_bytes() }
    }

    /// Decodes the canonical, ascending offsets, of which there is at least one.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let mut d = Decoder::new(bytes);
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(0, "SplitAliases must have at least one alias"));
        }
        let mut aliases: Vec<u64> = Vec::with_capacity(n.min(64));
        for _ in 0..n {
            let at = d.offset();
            let lo = d.uv()?;
            if aliases.last().is_some_and(|&prev| prev >= lo) {
                return Err(malformed(at, "SplitAliases not strictly ascending"));
            }
            aliases.push(lo);
        }
        d.finish()?;
        Ok(Self(aliases))
    }
}

impl RootMoverSet {
    fn encode(&self, e: &mut Encoder) {
        e.uv(self.open_offset).count(self.movers.len());
        for key in &self.movers {
            e.digest(key);
        }
        e.count(self.blocks.len());
        for &block in &self.blocks {
            e.uv(block);
        }
    }

    fn decode(d: &mut Decoder<'_>) -> Result<Self, Error> {
        let open_offset = d.uv()?;
        let m = d.count()?;
        let mut movers = Vec::with_capacity(m.min(64));
        for _ in 0..m {
            let at = d.offset();
            let key = d.digest()?;
            if movers.last().is_some_and(|p| *p >= key) {
                return Err(malformed(at, "RootMoverSet movers not strictly ascending"));
            }
            movers.push(key);
        }
        let b = d.count()?;
        let mut blocks = Vec::with_capacity(b.min(64));
        for _ in 0..b {
            let at = d.offset();
            let off = d.uv()?;
            if blocks.last().is_some_and(|p| *p >= off) {
                return Err(malformed(at, "RootMoverSet blocks not strictly ascending"));
            }
            blocks.push(off);
        }
        Ok(Self { open_offset, movers, blocks })
    }
}

/// Per-file basis extension kind 41 ([`BASIS_FILE_EXT_ROOT_MOVERS`], design 194r
/// §2.3 and §2.6, WP-300): for each root opening of the file that the fold leaves
/// to the map's wraps, the pin set of the one refusal and the blocks whose runs
/// the map certifies. Decided from the basis only, so every observer reads the
/// same runs and the same pins.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct RootMovers {
    /// Strictly ascending by `open_offset`; not empty when encoded.
    pub roots: Vec<RootMoverSet>,
}

impl RootMovers {
    /// The entry of the root opening at `open_offset`, if any.
    pub fn root(&self, open_offset: u64) -> Option<&RootMoverSet> {
        self.roots
            .binary_search_by_key(&open_offset, |r| r.open_offset)
            .ok()
            .map(|i| &self.roots[i])
    }

    /// Encodes `self` into canonical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut e = Encoder::new();
        e.count(self.roots.len());
        for root in &self.roots {
            root.encode(&mut e);
        }
        e.into_bytes()
    }

    /// Decodes and validates from canonical bytes.
    ///
    /// # Errors
    /// Malformed or non-canonical bytes: no root, roots, movers or blocks not
    /// strictly ascending, an empty block list.
    pub fn from_bytes(bytes: &[u8]) -> Result<RootMovers, Error> {
        let mut d = Decoder::new(bytes);
        let n = d.count()?;
        if n == 0 {
            return Err(malformed(0, "RootMovers must have at least one root"));
        }
        let mut roots: Vec<RootMoverSet> = Vec::with_capacity(n.min(64));
        for _ in 0..n {
            let at = d.offset();
            let root = RootMoverSet::decode(&mut d)?;
            if roots.last().is_some_and(|p| p.open_offset >= root.open_offset) {
                return Err(malformed(at, "RootMovers roots not strictly ascending"));
            }
            if root.blocks.is_empty() {
                return Err(malformed(at, "RootMoverSet blocks empty"));
            }
            // The map rejects empty movers (design 194r §2.6).
            roots.push(root);
        }
        d.finish()?;
        Ok(RootMovers { roots })
    }

    /// Wraps `self` into a per-file extension [`FactRow`] of kind
    /// [`BASIS_FILE_EXT_ROOT_MOVERS`].
    pub fn into_row(&self) -> FactRow {
        FactRow { kind: BASIS_FILE_EXT_ROOT_MOVERS, payload: self.to_bytes() }
    }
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
    /// The opening is `inline` (the namespace is inline in some observer) or carries
    /// a written attribute, and `--to` writes more than one component there:
    /// `inline namespace a::b {` and `namespace [[x]] a::b {` are ill-formed
    /// (`09` §5.3 `nested_opening`). Pins the block's movers across every observer
    /// (WP-193 fix round 3, WC3).
    NestedOpening = 4,
    /// Some observer declares the last component of a prefix of `--to` in a
    /// scope where the new namespace would also be found, or that it would
    /// hide (`DestinationKind::Ambiguous`): renaming any opening of the root
    /// declares the new name, so every opening the plan would rename refuses,
    /// pinning its subtree's movers across every observer (WP-193 fix round 4,
    /// WD1, `to_ambiguous`).
    ToAmbiguous = 5,
    // 6 is reserved (`content_key_split`, WP-232 fix rounds 1 and 2): a content-key
    // collision is a fold error now (design 232r §5.5), never a refusal. Not reused.
    /// Rule H-F (design 195-Ka §2.2, WP-252): a root opening the plan would rename
    /// holds, in its subtree, a stayer that no stayer run covers (with wraps
    /// `Unwired`, every stayer: every `Mixed` root). Recorded at the root's extent,
    /// pinning the root's subtree movers across every view; no block of the subtree
    /// has runs. Staying the pins makes the root `AllStayers`
    /// (`spec/migrate.md` §4.4, `stay_not_honoured`).
    StayNotHonoured = 7,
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
            4 => Some(BlockRefusalKind::NestedOpening),
            5 => Some(BlockRefusalKind::ToAmbiguous),
            7 => Some(BlockRefusalKind::StayNotHonoured),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            BlockRefusalKind::IncludeSplit => "include_split",
            BlockRefusalKind::MacroBody => "macro_body",
            BlockRefusalKind::UnkeyedUnit => "unkeyed_unit",
            BlockRefusalKind::NestedOpening => "nested_opening",
            BlockRefusalKind::ToAmbiguous => "to_ambiguous",
            BlockRefusalKind::StayNotHonoured => "stay_not_honoured",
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
    /// Empty for `AllMovers` and `AllStayers`; maximal stayer runs for `Mixed`.
    /// Empty too for every block under a root refused `stay_not_honoured`, which is
    /// every `Mixed` root when the fold runs with wraps `Unwired` (WP-252).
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
            if b.disposition != BlockDisposition::Mixed && !b.runs.is_empty() {
                return Err("non-Mixed BlockDecision carries runs");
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
            if disposition != BlockDisposition::Mixed && rn > 0 {
                return Err(malformed(runs_at, "non-Mixed BlockDecision carries runs"));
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

    /// Runs `f` with the lookups it makes left out of the consulted set: for an
    /// observer that reads the basis beside the plan (the refusal-chain census,
    /// `spec/harness.md` §6.6) and must not change what the plan consulted.
    pub fn unrecorded<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let consulted = self.consulted.clone();
        let out = f(self);
        self.consulted = consulted;
        out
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
