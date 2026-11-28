//! The declared changes of a run (`spec/verify.md` §2): the rule table,
//! the three exemption lists, `kept`, the run's read-only files and
//! respelled dependent tokens. Work packages WP-022, WP-110, WP-118 and
//! WP-154.
//!
//! Plain data. Its container, kind `DECL`, version 2, 3 when the run's
//! files have a `rebuilt` entry (WP-118), or 4 when `tokens` is not empty
//! (WP-154; versions 1 to 4 are read), one required section `declared`
//! (id 1), and its JSON rendering are implemented in `formats`.

use std::fmt;

use crate::Digest;
use crate::hash::tagged_digest;
use crate::keys::{Rule, RuleError, RuleTable, SortError};
use crate::transform::Ownership;
use crate::wire::Encoder;

/// The tag of `rules_id` when the run's files are given
/// (`spec/verify.md` §2): `H("slip.rules.v2", rules, files)`.
pub const RULES_V2_TAG: &str = "slip.rules.v2";

/// The tag of `rules_id` when the run's files have a `rebuilt` entry
/// (`spec/verify.md` §2, WP-118 R5.5): `H("slip.rules.v3", rules, owned,
/// readonly, rebuilt)`.
pub const RULES_V3_TAG: &str = "slip.rules.v3";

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
/// keys by their bytes, tokens by `(file, lo)` with no shared byte. A key
/// may be in more than one exemption list.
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
    tokens: Vec<Token>,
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
            tokens: Vec::new(),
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

    /// The same, with the respelled dependent tokens of the post-image
    /// (`spec/verify.md` §2, `spec/landed/edits/WP-154.md` §5.1). Their
    /// invariants are [`Declared::validate`]'s.
    #[must_use]
    pub fn with_tokens(self, tokens: Vec<Token>) -> Declared {
        Declared { tokens, ..self }
    }

    /// A value whose lists the caller has checked.
    pub(crate) fn from_checked(
        rules: RuleTable,
        [changed, created, removed, kept]: [Vec<Digest>; 4],
        files: Option<Ownership>,
        tokens: Vec<Token>,
    ) -> Declared {
        Declared { rules, changed, created, removed, kept, files, tokens }
    }

    /// The rule table. The run's `rules_id` is [`Declared::rules_id`],
    /// which is this table's `id()` only when `files` is absent.
    pub fn rules(&self) -> &RuleTable {
        &self.rules
    }

    /// The run's `rules_id` (`spec/verify.md` §2): `H("slip.rules.v1",
    /// rules)` without `files`, `H("slip.rules.v2", rules, files)` with
    /// them and an empty `rebuilt`, `files` encoded as in the container
    /// (`owned`, then `readonly`, each a `list<bytes>`), and
    /// `H("slip.rules.v3", rules, owned, readonly, rebuilt)` when
    /// `rebuilt` is not empty (WP-118 R5.5).
    pub fn rules_id(&self) -> Digest {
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
}
