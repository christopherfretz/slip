//! The declared changes of a run (`spec/verify.md` §2): the rule table,
//! the three exemption lists, `kept`, the run's read-only files,
//! `existing` / `existing_local` (WP-144), respelled dependent tokens
//! (WP-154) and pre-existing owned namespace openings `existing_openings`
//! (WP-223), and namespace function forwarders.
//!
//! Plain data. Its container, kind `DECL`, version 2, 3 when the run's
//! files have a `rebuilt` entry (WP-118), 4 when either `existing` list is
//! not empty (WP-144), 5 when `tokens` is not empty (WP-154), or 6 when
//! `existing_openings` is not empty (WP-223), or 7 when `forwarders` is
//! not empty (versions 1 to 7 are read), one
//! required section `declared` (id 1), and its JSON rendering are
//! implemented in `formats`.

use std::fmt;

use crate::Digest;
use crate::hash::tagged_digest;
use crate::keys::{Name, Rule, RuleError, RuleTable, SortError};
use crate::transform::Ownership;
use crate::wire::Encoder;

/// The tag of `rules_id` when the run's files are given
/// (`spec/verify.md` §2): `H("slip.rules.v2", rules, files)`.
pub const RULES_V2_TAG: &str = "slip.rules.v2";

/// The tag of `rules_id` when the run's files have a `rebuilt` entry
/// (`spec/verify.md` §2, WP-118 R5.5): `H("slip.rules.v3", rules, owned,
/// readonly, rebuilt)`.
pub const RULES_V3_TAG: &str = "slip.rules.v3";

/// The tag of `rules_id` when `existing` or `existing_local` is not empty
/// and `existing_openings` is empty (`spec/verify.md` §2, WP-144):
/// `H("slip.rules.v4", rules, owned, readonly, rebuilt, existing,
/// existing_local)`.
pub const RULES_V4_TAG: &str = "slip.rules.v4";

/// The tag of `rules_id` when `existing_openings` is not empty
/// (`spec/verify.md` §2, WP-223): `H("slip.rules.v5", rules, owned,
/// readonly, rebuilt, existing, existing_local, existing_openings)`.
pub const RULES_V5_TAG: &str = "slip.rules.v5";

/// One added namespace-scope using-declaration. Both namespaces are named
/// by their unmapped post-image keys.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Forwarder {
    pub scope: Digest,
    pub qualifier: Digest,
    pub name: Name,
}

impl Forwarder {
    /// Stable identity shared by the declared changes and Verify reports.
    pub fn id(&self) -> Digest {
        let mut e = Encoder::new();
        self.encode(&mut e);
        tagged_digest("slip.forwarder.v1", e.as_bytes())
    }

    pub(crate) fn encode(&self, e: &mut Encoder) {
        e.digest(&self.scope).digest(&self.qualifier);
        self.name.encode(e);
    }
}

/// Verify-only typed evidence read from a post-image using-declaration
/// unit and its shadows. This is local to the checked parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForwarderEvidence {
    pub forwarder: Forwarder,
    pub file: Vec<u8>,
    pub offset: Option<u64>,
    pub unit: Option<Digest>,
    pub check: Result<ForwarderUnits, (ForwarderReason, &'static str)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ForwarderReason {
    NamesNothing,
    Conflict,
    OutsideMirror,
    NotFunction,
    Hidden,
}

impl ForwarderReason {
    pub fn tag(self) -> &'static str {
        match self {
            Self::NamesNothing => "names_nothing",
            Self::Conflict => "conflict",
            Self::OutsideMirror => "outside_mirror",
            Self::NotFunction => "not_function",
            Self::Hidden => "hidden",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        Some(match tag {
            "names_nothing" => Self::NamesNothing,
            "conflict" => Self::Conflict,
            "outside_mirror" => Self::OutsideMirror,
            "not_function" => Self::NotFunction,
            "hidden" => Self::Hidden,
            _ => return None,
        })
    }
}

/// One physical declaration in the bound post parse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ForwarderPoint {
    pub forwarder: Digest,
    pub file: Digest,
    pub offset: u64,
}

/// A shadow's terminal and the exact using declarations it traverses.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ForwarderChain {
    pub entity: Digest,
    pub steps: Vec<ForwarderPoint>,
}

/// A written or specialized site within this reader's exact parse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ForwarderSite {
    pub written: u64,
    pub specialization: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForwarderUnits {
    /// Comparison and unmapped keys of the generated using declaration.
    pub statement_keys: [Digest; 2],
    /// Comparison and unmapped keys of each generated shadow.
    pub shadow_keys: Vec<[Digest; 2]>,
    /// Comparison keys of each namespace function the shadows target.
    pub targets: Vec<Digest>,
    /// Raw keys of targets physically in the migration destination. A
    /// pre-image unit at any of these keys proves a resident.
    pub destination: Vec<Digest>,
    /// Comparison and raw declaration keys for all the other chain steps.
    pub required_new: Vec<Digest>,
    /// Mapped key and digest of each existing using-declaration and shadow
    /// on which the forwarder relies.
    pub required_existing: Vec<(Digest, Digest)>,
    pub chains: Vec<ForwarderChain>,
    /// Kiln answers for uses of this using-declaration in the post parse.
    pub routes: Vec<ForwarderRoute>,
    pub listed: Vec<ForwarderSite>,
    pub unlisted: Vec<ForwarderSite>,
}

/// One forwarder use certified by Kiln's written-reference route table.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ForwarderRoute {
    pub file: Digest,
    pub lo: u64,
    pub hi: u64,
    /// The specialization row number within the bound parse, when present.
    pub specialization: Option<u64>,
    /// The enclosing comparison unit, when the digest walk names one.
    pub holder: Option<Digest>,
    pub entity: Digest,
    pub chain: Vec<Digest>,
}

/// One entry of [`Declared::existing_local`] (`spec/verify.md` §2, WP-144):
/// a local entity that was already in the target namespace before the edit,
/// identified by its key and the canonical absolute subject path of the
/// file a declaration of it lies in.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExistingLocal {
    pub key: Digest,
    pub file: Vec<u8>,
}

/// One entry of [`Declared::existing_openings`] (`spec/verify.md` §2, WP-223):
/// an owned namespace opening that already existed in `file` before the edit,
/// identified by the namespace's pre-image key (`U(ns)`) and the canonical
/// absolute subject path of that file. Presence-only: sets `stays`/`holds[0]`
/// for the namespace when an owned opening of it lies in `file`, never sets
/// `listed` and never makes any entity existing. Enumerate-only.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExistingOpening {
    pub key: Digest,
    pub file: Vec<u8>,
}

/// A dependent name token of the post-image that was spelled otherwise
/// (`spec/verify.md` §2, `spec/landed/edits/WP-154.md` §5.1).
///
/// Ordered by `(file, lo, hi, was, now)`; a valid [`Declared::tokens`] list
/// is strictly ascending by `(file, lo)` and no two tokens in one file share
/// a byte.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Token {
    /// The subject path of the file (`spec/verify.md` §5.1): a canonical
    /// absolute file path.
    pub file: Vec<u8>,
    /// Start byte offset in the post-image file.
    pub lo: u64,
    /// End byte offset in the post-image file (`lo < hi`).
    pub hi: u64,
    /// The name before: one plain identifier (`spec/api.md` §6.1 rule 1).
    pub was: Vec<u8>,
    /// The bytes `[lo, hi)`: one plain identifier, `hi - lo` bytes long,
    /// not equal to `was`.
    pub now: Vec<u8>,
}

/// Declared changes (`spec/verify.md` §2). Every list is strictly
/// ascending: rules by the bytes of their `(parent, kind, name, disc)`,
/// keys by their bytes, `existing_local` and `existing_openings` by
/// `(key, file)`, tokens by `(file, lo)` with no shared byte. A key may
/// be in more than one exemption list.
///
/// A value may hold rules and no `files` (what [`Declared::new`] makes):
/// [`Declared::validate`] refuses it, and no container holds one
/// (`spec/verify.md` §2, "`files` … required when `rules` is not empty").
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Declared {
    rules: RuleTable,
    changed: Vec<Digest>,
    created: Vec<Digest>,
    removed: Vec<Digest>,
    kept: Vec<Digest>,
    files: Option<Ownership>,
    existing: Vec<Digest>,
    existing_local: Vec<ExistingLocal>,
    tokens: Vec<Token>,
    existing_openings: Vec<ExistingOpening>,
    forwarders: Vec<Forwarder>,
}

/// Lists that cannot be declared changes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DeclaredError {
    /// Element `index` of `list` (`"rules"`, `"changed"`, `"created"`,
    /// `"removed"` or `"kept"`) is not above the one before it. For `rules`, an equal
    /// one is [`RuleError::Duplicate`] instead.
    NotAscending { list: &'static str, index: usize },
    /// The rules' error.
    Rules(RuleError),
}

impl fmt::Display for DeclaredError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DeclaredError::NotAscending { list, index } => {
                write!(f, "`{list}` is not strictly ascending at index {index}")
            }
            DeclaredError::Rules(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for DeclaredError {}

/// The index of the first element of `list` not above the one before it.
pub(crate) fn first_not_ascending(list: &[Digest]) -> Option<usize> {
    (1..list.len()).find(|&i| list[i - 1] >= list[i])
}

/// The index of the first element of `list` not above the one before it,
/// by `(key, file)`.
pub(crate) fn first_local_not_ascending(list: &[ExistingLocal]) -> Option<usize> {
    (1..list.len())
        .find(|&i| (&list[i - 1].key, &list[i - 1].file) >= (&list[i].key, &list[i].file))
}

/// The index of the first element of `list` not above the one before it,
/// by `(key, file)`.
pub(crate) fn first_opening_not_ascending(list: &[ExistingOpening]) -> Option<usize> {
    (1..list.len())
        .find(|&i| (&list[i - 1].key, &list[i - 1].file) >= (&list[i].key, &list[i].file))
}

impl Declared {
    /// No declared change: the claim is plain equality (`spec/verify.md` §2).
    pub fn none() -> Declared {
        Declared::default()
    }

    /// Sorts nothing: every list must already be strictly ascending. `Err`
    /// names the list and the index that is not, or the rules' error (a
    /// name no reader accepts; two rules with one match, as indices `i - 1`
    /// and `i`). Checked in the order rules, changed, created, removed.
    pub fn new(
        rules: Vec<Rule>,
        changed: Vec<Digest>,
        created: Vec<Digest>,
        removed: Vec<Digest>,
    ) -> Result<Declared, DeclaredError> {
        let rules = RuleTable::from_sorted(rules).map_err(|(index, e)| match e {
            SortError::Invalid(what) => {
                DeclaredError::Rules(RuleError::InvalidName { index, what })
            }
            SortError::Duplicate => {
                DeclaredError::Rules(RuleError::Duplicate { first: index - 1, second: index })
            }
            SortError::Unsorted => DeclaredError::NotAscending { list: "rules", index },
            SortError::SameProduced { first } => {
                DeclaredError::Rules(RuleError::SameProduced { first, second: index })
            }
        })?;
        for (list, keys) in [("changed", &changed), ("created", &created), ("removed", &removed)] {
            if let Some(index) = first_not_ascending(keys) {
                return Err(DeclaredError::NotAscending { list, index });
            }
        }
        Ok(Declared {
            rules,
            changed,
            created,
            removed,
            kept: Vec::new(),
            files: None,
            existing: Vec::new(),
            existing_local: Vec::new(),
            tokens: Vec::new(),
            existing_openings: Vec::new(),
            forwarders: Vec::new(),
        })
    }

    /// The same, with `kept` (`spec/verify.md` §2, §9.2): strictly
    /// ascending, or `NotAscending { list: "kept", .. }`.
    pub fn with_kept(self, kept: Vec<Digest>) -> Result<Declared, DeclaredError> {
        if let Some(index) = first_not_ascending(&kept) {
            return Err(DeclaredError::NotAscending { list: "kept", index });
        }
        Ok(Declared { kept, ..self })
    }

    /// The same, with the run's files (`spec/verify.md` §2,
    /// `spec/edits.md` §2.1). Whether they are well formed, and present
    /// exactly when there are rules, is [`Declared::validate`]'s.
    #[must_use]
    pub fn with_files(self, files: Option<Ownership>) -> Declared {
        Declared { files, ..self }
    }

    /// The same, with `existing` and `existing_local` (`spec/verify.md` §2,
    /// WP-144): each strictly ascending, or `NotAscending`. Whether
    /// `existing_local` files are canonical and a namespace rule is present
    /// is [`Declared::validate`]'s.
    pub fn with_existing(
        self,
        existing: Vec<Digest>,
        existing_local: Vec<ExistingLocal>,
    ) -> Result<Declared, DeclaredError> {
        if let Some(index) = first_not_ascending(&existing) {
            return Err(DeclaredError::NotAscending { list: "existing", index });
        }
        if let Some(index) = first_local_not_ascending(&existing_local) {
            return Err(DeclaredError::NotAscending { list: "existing_local", index });
        }
        Ok(Declared { existing, existing_local, ..self })
    }

    /// The same, with the respelled dependent tokens of the post-image
    /// (`spec/verify.md` §2, `spec/landed/edits/WP-154.md` §5.1). Their
    /// invariants are [`Declared::validate`]'s.
    #[must_use]
    pub fn with_tokens(self, tokens: Vec<Token>) -> Declared {
        Declared { tokens, ..self }
    }

    /// The same, with `existing_openings` (`spec/verify.md` §2, WP-223):
    /// strictly ascending by `(key, file)`, or `NotAscending`. Whether
    /// `file` is a canonical absolute file path and a namespace rule is
    /// present is [`Declared::validate`]'s.
    pub fn with_existing_openings(
        self,
        existing_openings: Vec<ExistingOpening>,
    ) -> Result<Declared, DeclaredError> {
        if let Some(index) = first_opening_not_ascending(&existing_openings) {
            return Err(DeclaredError::NotAscending { list: "existing_openings", index });
        }
        Ok(Declared { existing_openings, ..self })
    }

    /// The same, with forwarders strictly ascending by their three fields.
    pub fn with_forwarders(self, forwarders: Vec<Forwarder>) -> Result<Self, DeclaredError> {
        if let Some(index) = forwarders.windows(2).position(|pair| pair[0] >= pair[1]) {
            return Err(DeclaredError::NotAscending { list: "forwarders", index: index + 1 });
        }
        Ok(Declared { forwarders, ..self })
    }

    /// A value whose lists the caller has checked.
    #[allow(clippy::too_many_arguments, reason = "the fields of the DECL container")]
    pub(crate) fn from_checked(
        rules: RuleTable,
        [changed, created, removed, kept]: [Vec<Digest>; 4],
        files: Option<Ownership>,
        existing: Vec<Digest>,
        existing_local: Vec<ExistingLocal>,
        tokens: Vec<Token>,
        existing_openings: Vec<ExistingOpening>,
        forwarders: Vec<Forwarder>,
    ) -> Declared {
        Declared {
            rules,
            changed,
            created,
            removed,
            kept,
            files,
            existing,
            existing_local,
            tokens,
            existing_openings,
            forwarders,
        }
    }

    /// The rule table. The run's `rules_id` is [`Declared::rules_id`],
    /// which is this table's `id()` only when `files` is absent and
    /// `existing` / `existing_local` / `existing_openings` are empty.
    pub fn rules(&self) -> &RuleTable {
        &self.rules
    }

    /// The run's `rules_id` (`spec/verify.md` §2): `H("slip.rules.v1",
    /// rules)` without `files` (and no existing entry), `H("slip.rules.v2",
    /// rules, files)` with them and empty `rebuilt` and existing lists,
    /// `H("slip.rules.v3", rules, owned, readonly, rebuilt)` when `rebuilt`
    /// is not empty and existing lists are empty (WP-118 R5.5),
    /// `H("slip.rules.v4", rules, owned, readonly, rebuilt, existing,
    /// existing_local)` when `existing` or `existing_local` is not empty
    /// and `existing_openings` is empty (WP-144), and
    /// `H("slip.rules.v5", rules, owned, readonly, rebuilt, existing,
    /// existing_local, existing_openings)` when `existing_openings` is not
    /// empty (WP-223).
    pub fn rules_id(&self) -> Digest {
        let v5 = !self.existing_openings.is_empty();
        let v4 = !self.existing.is_empty() || !self.existing_local.is_empty();
        if v5 || v4 {
            let mut e = Encoder::new();
            e.count(self.rules.rules().len());
            for rule in self.rules.rules() {
                rule.encode(&mut e);
            }
            let empty = Vec::new();
            let (owned, readonly, rebuilt) = match &self.files {
                Some(f) => (&f.owned, &f.readonly, &f.rebuilt),
                None => (&empty, &empty, &empty),
            };
            for list in [owned, readonly, rebuilt] {
                e.count(list.len());
                for path in list {
                    e.bytes(path);
                }
            }
            e.count(self.existing.len());
            for key in &self.existing {
                e.digest(key);
            }
            e.count(self.existing_local.len());
            for entry in &self.existing_local {
                e.digest(&entry.key).bytes(&entry.file);
            }
            if v5 {
                e.count(self.existing_openings.len());
                for entry in &self.existing_openings {
                    e.digest(&entry.key).bytes(&entry.file);
                }
                return tagged_digest(RULES_V5_TAG, e.as_bytes());
            }
            return tagged_digest(RULES_V4_TAG, e.as_bytes());
        }
        let Some(files) = &self.files else {
            return self.rules.id();
        };
        let mut e = Encoder::new();
        e.count(self.rules.rules().len());
        for rule in self.rules.rules() {
            rule.encode(&mut e);
        }
        let v3 = !files.rebuilt.is_empty();
        let lists: &[&Vec<Vec<u8>>] = if v3 {
            &[&files.owned, &files.readonly, &files.rebuilt]
        } else {
            &[&files.owned, &files.readonly]
        };
        for list in lists {
            e.count(list.len());
            for path in *list {
                e.bytes(path);
            }
        }
        tagged_digest(if v3 { RULES_V3_TAG } else { RULES_V2_TAG }, e.as_bytes())
    }

    /// Program-wide entities and whole namespaces that were already in the
    /// target namespace before the edit (`spec/verify.md` §2, WP-144).
    pub fn existing(&self) -> &[Digest] {
        &self.existing
    }

    /// Local entities that were already in the target namespace before the
    /// edit, each paired with the file a declaration of it lies in
    /// (`spec/verify.md` §2, WP-144).
    pub fn existing_local(&self) -> &[ExistingLocal] {
        &self.existing_local
    }

    /// Owned entities that are, on purpose, members of a namespace a rule
    /// maps onto (`spec/verify.md` §9.2). Carried only: its check is
    /// WP-111's.
    pub fn kept(&self) -> &[Digest] {
        &self.kept
    }

    /// Which files of the run are owned, read-only or rebuilt
    /// (`spec/edits.md` §2.1); present exactly when the rules are not
    /// empty, in a valid value.
    pub fn files(&self) -> Option<&Ownership> {
        self.files.as_ref()
    }

    /// Units whose digest may differ.
    pub fn changed(&self) -> &[Digest] {
        &self.changed
    }

    /// Units that may exist only in the post-image.
    pub fn created(&self) -> &[Digest] {
        &self.created
    }

    /// Units that may exist only in the pre-image.
    pub fn removed(&self) -> &[Digest] {
        &self.removed
    }

    /// Dependent name tokens of the post-image that were spelled otherwise
    /// (`spec/verify.md` §2, WP-154 §5.1). Not part of [`Self::rules_id`].
    pub fn tokens(&self) -> &[Token] {
        &self.tokens
    }

    /// Pre-existing owned namespace openings (`spec/verify.md` §2, WP-223):
    /// `(ns_key, file)` entries enumerated from map shards. Presence-only.
    pub fn existing_openings(&self) -> &[ExistingOpening] {
        &self.existing_openings
    }

    /// Added namespace function forwarders. The enclosing Declared content
    /// ID binds the list to the exact Verify attempt.
    pub fn forwarders(&self) -> &[Forwarder] {
        &self.forwarders
    }
}
