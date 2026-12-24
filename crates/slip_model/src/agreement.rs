//! The records of agreement between observers (`spec/verify.md` §9.1):
//! sections 23, `surplus` (WP-143), 24, `binding`, 48, `rule_use`, 33,
//! `rebuilt_use` (WP-118), and 34, `existing_use` (WP-144), of a verify shard.
//! Work package WP-060.
//!
//! Plain data. The binary and JSON forms and the invariants are in
//! `formats` (`spec/landed/edits/WP-060.md`).

use crate::Digest;

/// How one rule was used by a walk (`spec/verify.md` §9.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Use {
    /// The rule's index in `Declared.rules`.
    pub rule: u64,
    /// Entities the rule gave their key.
    pub via: u64,
    /// For a rule not of kind `namespace`: entities whose mapped key is the
    /// key the rule produces, and whose own key no rule was applied to.
    /// For a namespace rule: owned entities, not namespaces, inside the
    /// unmapped namespace the rule produces, whose key is not kept
    /// (`spec/verify.md` §9.2).
    pub direct: u64,
    /// For a namespace rule: entities whose namespace chain the rule
    /// mapped and whose key is in `Declared.kept`; 0 for any other rule
    /// (`spec/verify.md` §9.2, WP-111).
    pub kept_via: u64,
}

/// What one walk saw of one key of `Declared.kept` (`spec/verify.md`
/// §9.2, WP-220 fix round 2): the entities whose mapped key it is, by the
/// first state that holds of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeptUse {
    /// The key's index in `Declared.kept`.
    pub index: u64,
    /// Entities that have the key as their own, unmapped key, of a kind
    /// that can stay (`fit`: not a namespace, parent a namespace or the
    /// root).
    pub held: u64,
    /// Fit entities a rule reached: their own key, or a level of their
    /// namespace chain, was matched by a rule (they are counted in that
    /// rule's `kept_via`).
    pub via: u64,
    /// Entities of a kind a `kept` line cannot name: a namespace, or one
    /// whose key's parent is not a namespace or the root.
    pub unfit: u64,
}

/// A namespace import that counted in a rule's direct names. Kiln
/// selected its shadow in this reader and the target moved under this
/// rule iff `resolved`. Entries are independent of the named sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CreatedImport {
    pub rule: u64,
    pub declaration: Digest,
    pub shadow: Digest,
    pub resolved: bool,
}

/// Section 48, `rule_use` (`spec/verify.md` §9.1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RuleUse {
    /// The `rules_id` of the table the walk had.
    pub rules: Digest,
    /// Sorted by `rule`, no two equal; only rules with a count not 0.
    pub uses: Vec<Use>,
    /// The keys of `Declared.kept` some entity of the walk has, strictly
    /// ascending by `index`, none with all three counts 0
    /// (`spec/verify.md` §9.2: every kept key is held by some observer,
    /// never reached through a rule, never of an unfit kind).
    pub kept: Vec<KeptUse>,
    /// The entities the counts stand for (WP-220 fix round 2): per
    /// [`How`], the first [`RuleUse::NAMED_MAX`] by `(how, rule, key,
    /// keyed, name)`, those with no ownership row last (WP-571), then
    /// ascending (one row per entity: two of one key and name are two
    /// rows).
    pub named: Vec<Named>,
    /// Per [`How`] (indexed by [`How::index`]), how many more there were
    /// than `named` lists; not 0 only when `named` lists
    /// [`RuleUse::NAMED_MAX`] of that how.
    pub named_more: [u64; 3],
    /// Direct imports whose two keys were declared created, in key order.
    pub created: Vec<CreatedImport>,
}

impl RuleUse {
    /// The most entities `named` lists of one [`How`].
    pub const NAMED_MAX: usize = 64;
    /// The most bytes of a [`Named::name`] (as a finding's name is clipped,
    /// `spec/verify.md` §9.6).
    pub const NAME_MAX: usize = 4096;
    /// The counter `<UNLISTED_ROWLESS>.<rule>`, written when it is not 0:
    /// the entities of the rule's `direct` and `kept_via` that `named` does
    /// not list and that have no ownership row, so no plan moves them
    /// (`spec/verify.md` §9.1, WP-571).
    pub const UNLISTED_ROWLESS: &'static str = "digest.rule_use.unlisted_rowless";

    /// The entities `named` lists of `how`.
    pub fn named_of(&self, how: How) -> impl Iterator<Item = &Named> {
        self.named.iter().filter(move |n| n.how == how)
    }
}

/// What a named entity counts for (`spec/verify.md` §9.1, WP-220 fix
/// round 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum How {
    /// Counted in rule `rule`'s `direct`: left where the rule says the
    /// owned entities left.
    Direct,
    /// Counted in rule `rule`'s `kept_via`: a kept key's entity a rule
    /// reached.
    KeptVia,
    /// Counted in the `unfit` of the kept key of index `rule`.
    KeptUnfit,
}

impl How {
    /// Every value, in code order.
    pub const ALL: [How; 3] = [How::Direct, How::KeptVia, How::KeptUnfit];

    /// The word of the JSON form and the report (`direct`, `kept_via`,
    /// `kept_unfit`).
    pub fn word(self) -> &'static str {
        match self {
            How::Direct => "direct",
            How::KeptVia => "kept_via",
            How::KeptUnfit => "kept_unfit",
        }
    }

    /// Its index in [`RuleUse::named_more`].
    pub fn index(self) -> usize {
        match self {
            How::Direct => 0,
            How::KeptVia => 1,
            How::KeptUnfit => 2,
        }
    }
}

/// One entity a count of `rule_use` stands for (WP-220 fix round 2).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Named {
    pub how: How,
    /// The rule's index in `Declared.rules` (`direct`, `kept_via`), or the
    /// kept key's index in `Declared.kept` (`kept_unfit`).
    pub rule: u64,
    /// The entity's mapped key.
    pub key: Digest,
    /// Its key was formed with no cause (`false`: a fallback or
    /// indeterminate key, which names no entity a line could name).
    pub keyed: bool,
    /// The entity as a person would write it, at most
    /// [`RuleUse::NAME_MAX`] bytes.
    pub name: String,
}

/// Section 24, `binding` (`spec/verify.md` §9.1): what a verify shard was
/// made with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Binding {
    /// Content id of the `OVLY` container, for an image of the overlay
    /// form; absent for a tree.
    pub overlay: Option<Digest>,
    /// Content id of the `DECL` container the job was given.
    pub declared: Digest,
    /// The round of the pre shard (`spec/verify.md` §5.2 step 0).
    pub pre: u64,
}

/// Section 33, `rebuilt_use` (`spec/verify.md` §9.1, WP-118 R6.4): what
/// one observer's walk under rules said of the run's `rebuilt` entries,
/// and the read-only files that cut an include chain (the hint, R1.3).
/// Present only in an `ok` verify shard under a rule table that is not
/// empty, and only when not every list is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct RebuiltUse {
    /// The entries relied on, as indices into `Declared.files.rebuilt`;
    /// strictly ascending.
    pub relied: Vec<u64>,
    /// Strictly ascending by `(file, rule)`.
    pub declares: Vec<Declares>,
    /// Subject paths of the read-only files that cut an include chain and
    /// pass the job's filter (R1.3 rules 2 and 4); strictly ascending, at
    /// most [`RebuiltUse::HINTS_MAX`].
    pub hints: Vec<Vec<u8>>,
    /// How many more there were; 0 unless `hints` has
    /// [`RebuiltUse::HINTS_MAX`].
    pub hints_more: u64,
}

impl RebuiltUse {
    /// The most hints a shard keeps (R1.3).
    pub const HINTS_MAX: usize = 16;

    /// Every list empty and `hints_more` 0: the section is not written.
    pub fn is_empty(&self) -> bool {
        self.relied.is_empty()
            && self.declares.is_empty()
            && self.hints.is_empty()
            && self.hints_more == 0
    }
}

/// One row of [`RebuiltUse::declares`]: how many entities one rebuilt file
/// declares that rule `rule` gave their key (`mapped`), or whose key is the
/// one the rule produces, kept by the walk (`left`, not in
/// `Declared.kept`; `left_kept`, in it).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Declares {
    /// The rebuilt file's subject path.
    pub file: Vec<u8>,
    /// The rule's index in `Declared.rules`.
    pub rule: u64,
    pub mapped: u64,
    pub left: u64,
    pub left_kept: u64,
}

/// One row of section 23, `surplus` (`spec/verify.md` §8, §9.1, §9.4;
/// WP-143): for one namespace rule, how many owned whole-namespace
/// references in this observer name a namespace that holds both an owned
/// part the rule maps and a dependency part (the surplus, T1 and T2).
/// Purely informational; never affects the verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Surplus {
    /// The rule's index in `Declared.rules`.
    pub rule: u64,
    /// Owned whole-namespace references in this observer with a surplus from
    /// this rule (at least 1).
    pub references: u64,
}

/// Section 34, `existing_use` (`spec/verify.md` §9.1, WP-144): which
/// entries of `Declared.existing` and `Declared.existing_local` some
/// entity of this observer's walk matched. Present only in an `ok` verify
/// shard, and only when at least one list is not empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ExistingUse {
    /// Indices into `Declared.existing`; strictly ascending.
    pub existing: Vec<u64>,
    /// Indices into `Declared.existing_local`; strictly ascending.
    pub local: Vec<u64>,
}

impl ExistingUse {
    /// Both lists empty: the section is not written.
    pub fn is_empty(&self) -> bool {
        self.existing.is_empty() && self.local.is_empty()
    }
}
