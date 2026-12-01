//! Enumerating owned pre-image entities already in a rule's target namespace
//! (`docs/wp/WP-172.md` item 7; `spec/verify.md` §2.1, §2.3).
//!
//! Pure function over decoded [`OwnedList`]s and a [`RuleTable`]: no I/O,
//! two passes over the lists for bounded memory, and order-independent (a
//! function of the set of lists and the table).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use slip_model::Digest;
use slip_model::declared::{ExistingLocal, ExistingOpening};
use slip_model::digests::SCHEME;
use slip_model::hash::Hasher;
use slip_model::keys::{Key, KeyKind, Name, Parent, RuleTable};
use slip_model::owned_lists::{OwnedList, Space};
use slip_model::transform::is_file_path;

/// Tag for deduplicating `(key, file)` entries counted under a `whole` space.
const LOCAL_COUNT_TAG: &str = "slip.existing.local_count.v1";

/// Why the enumeration refused its input lists (`docs/wp/WP-172.md` item 7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// Content id of the list that triggered the error.
    pub list: Digest,
    /// Space key id involved, if any.
    pub space: Option<Digest>,
    /// Human-readable description.
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.space {
            Some(sp) => write!(f, "list {} (space {}): {}", self.list, sp, self.message),
            None => write!(f, "list {}: {}", self.list, self.message),
        }
    }
}

impl std::error::Error for Error {}

/// Amendments and hand-written `existing` entries supplied alongside
/// `enumerate` (`docs/wp/WP-172.md` items 7 & 8).
#[derive(Clone, Debug, Default)]
pub struct Amend<'a> {
    /// Program-wide entities and whole namespaces from `existing` lines.
    pub given: &'a [Digest],
    /// Local entities from `existing` lines.
    pub given_local: &'a [ExistingLocal],
    /// Namespaces from `members` lines (never listed whole; their members are).
    /// An explicit `members` line in a produced space's scope (a produced space
    /// or a descendant whose scope has not been reset at a matched target)
    /// overrides `produced`: the space's own members are enumerated and the
    /// override is reported ([`ReviewLine::Members`]; WP-172 Stage 2 follow-ups
    /// round 2, S2; round 3, N1).
    pub members: &'a [Digest],
    /// Entities or namespaces from `unlisted` lines (`enumerate` does not list them).
    pub unlisted: &'a [Digest],
    /// The enclosing namespace of each non-namespace `unlisted` entity: never
    /// listed whole (W5), so that only the named entity is omitted. Unlike
    /// [`Amend::members`] it never overrides `produced`, and one under a
    /// hand-written whole `given` space is refused (F3).
    pub unlisted_parents: &'a [Digest],
    /// W6: when true, no namespace is listed whole automatically (a namespace
    /// explicitly listed in `given` stays whole).
    pub members_only: bool,
}

/// Counts held during the enumeration (`docs/wp/WP-172.md` item 7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Peak {
    /// Distinct list ids folded in pass 1.
    pub lists: usize,
    /// Distinct spaces in the union `T`.
    pub spaces: usize,
    /// Entries kept in the result (`existing.len() + existing_local.len()`).
    pub entries: usize,
}

/// One entry of the review list (`--existing-list`, `docs/wp/WP-172.md` item 8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewLine {
    /// `whole <key, 16 hex> <name> <spaces under it> <entries under it>`.
    Whole { key: Digest, name: String, spaces: u64, entries: u64 },
    /// `entity <key, 16 hex> <name> <file>:<line>:<column>`.
    Entity { key: Digest, name: String, file: Vec<u8>, line: u64, column: u64 },
    /// `local <key, 16 hex> <name> @ <file>:<line>:<column>`.
    Local { key: Digest, name: String, file: Vec<u8>, line: u64, column: u64 },
    /// `unlisted <key, 16 hex> <name>` for each amendment that changed the answer.
    Unlisted { key: Digest, name: String },
    /// `given <key, 16 hex> <name>` for an entry an `existing` line adds that
    /// the enumeration did not list itself (whether or not a list holds it).
    Given { key: Digest, name: String, file: Option<Vec<u8>> },
    /// `members <key, 16 hex> <name> <entries>` for each explicit `members`
    /// line in a produced space's scope; `entries` counts the entries it gave
    /// from that space itself, and is `0` when the space is not moved, is
    /// `unlisted`, or is a moved overridden space whose members are all
    /// produced or `unlisted` (or has no direct members) (WP-172 Stage 2
    /// follow-ups round 2, S2; round 3, N1; round 4, N2).
    Members { key: Digest, name: String, entries: u64 },
    /// `opening <key, 16 hex> <name> @ <file>` for a pre-existing empty owned
    /// namespace opening enumerated into `Declared.existing_openings` (WP-223).
    Opening { key: Digest, name: String, file: Vec<u8> },
}

impl ReviewLine {
    /// The entry's display name (empty for [`ReviewLine::Given`] until filled
    /// by the caller from its pre-image records).
    pub fn name(&self) -> &str {
        match self {
            ReviewLine::Whole { name, .. }
            | ReviewLine::Entity { name, .. }
            | ReviewLine::Local { name, .. }
            | ReviewLine::Unlisted { name, .. }
            | ReviewLine::Given { name, .. }
            | ReviewLine::Members { name, .. }
            | ReviewLine::Opening { name, .. } => name,
        }
    }

    /// The entry's `KeyId`.
    pub fn key(&self) -> Digest {
        match self {
            ReviewLine::Whole { key, .. }
            | ReviewLine::Entity { key, .. }
            | ReviewLine::Local { key, .. }
            | ReviewLine::Unlisted { key, .. }
            | ReviewLine::Given { key, .. }
            | ReviewLine::Members { key, .. }
            | ReviewLine::Opening { key, .. } => *key,
        }
    }

    fn kind_rank(&self) -> u8 {
        match self {
            ReviewLine::Whole { .. } => 0,
            ReviewLine::Entity { .. } => 1,
            ReviewLine::Local { .. } => 2,
            ReviewLine::Given { .. } => 3,
            ReviewLine::Unlisted { .. } => 4,
            ReviewLine::Members { .. } => 5,
            ReviewLine::Opening { .. } => 6,
        }
    }

    fn place(&self) -> (&[u8], u64, u64) {
        match self {
            ReviewLine::Entity { file, line, column, .. }
            | ReviewLine::Local { file, line, column, .. } => (file.as_slice(), *line, *column),
            ReviewLine::Given { file: Some(f), .. } | ReviewLine::Opening { file: f, .. } => {
                (f.as_slice(), 0, 0)
            }
            ReviewLine::Whole { .. }
            | ReviewLine::Unlisted { .. }
            | ReviewLine::Members { .. }
            | ReviewLine::Given { file: None, .. } => (&[], 0, 0),
        }
    }

    /// Total deterministic sort order: `(name, key)`, then kind and place.
    pub fn cmp_review(&self, other: &Self) -> Ordering {
        self.name()
            .cmp(other.name())
            .then_with(|| self.key().cmp(&other.key()))
            .then_with(|| self.kind_rank().cmp(&other.kind_rank()))
            .then_with(|| self.place().cmp(&other.place()))
    }
}

/// The result of the two-pass enumeration (`docs/wp/WP-172.md` item 7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enumerated {
    /// Strictly ascending `Declared.existing` keys (whole namespaces and
    /// program-wide entities), in normal form.
    pub existing: Vec<Digest>,
    /// Strictly ascending `Declared.existing_local` entries, in normal form.
    pub existing_local: Vec<ExistingLocal>,
    /// Strictly ascending `Declared.existing_openings` entries (WP-223):
    /// empty pre-existing owned namespace openings `(ns_key, file)` in
    /// `Members` spaces. Presence-only; `slip declare` writes it only from `enumerate`.
    pub existing_openings: Vec<ExistingOpening>,
    /// Review lines sorted by `(name, key)`.
    pub review: Vec<ReviewLine>,
    /// Counts held by the enumeration.
    pub peak: Peak,
}

impl Enumerated {
    /// Number of namespaces listed whole in `existing`.
    pub fn whole_count(&self) -> usize {
        self.review.iter().filter(|r| matches!(r, ReviewLine::Whole { .. })).count()
    }
}

/// One space in the pass-1 union `T`.
#[derive(Clone, Debug)]
struct SpaceInfo {
    key: Key,
    opened: bool,
    /// Least list id that contributed this space (deterministic error reporting).
    list_id: Digest,
}

/// Pass 1: union of the spaces of all [`OwnedList`]s (`T`).
///
/// Order-independent: `add` and `merge` are associative, commutative and
/// idempotent.
#[derive(Clone, Debug, Default)]
pub struct Spaces {
    lists: BTreeSet<Digest>,
    spaces: HashMap<Digest, SpaceInfo>,
}

impl Spaces {
    /// An empty union.
    pub fn new() -> Spaces {
        Spaces::default()
    }

    /// Folds the spaces of `list` (content id `id`) into `T`.
    ///
    /// # Errors
    ///
    /// - `list.scheme != slip_model::digests::SCHEME`
    /// - a space whose `kind` is not `namespace`, whose `name` is neither an
    ///   identifier nor anonymous, or whose `disc` is present
    /// - two spaces with the same `KeyId` and different `Key`s
    pub fn add(&mut self, id: &Digest, list: &OwnedList) -> Result<(), Error> {
        if list.scheme != SCHEME {
            return Err(Error {
                list: *id,
                space: None,
                message: format!(
                    "key scheme is {}, expected {SCHEME}; rebuild the map shards with this slip",
                    list.scheme
                ),
            });
        }
        self.lists.insert(*id);
        for sp in &list.spaces {
            let sid = sp.space.id();
            if sp.space.kind != KeyKind::Namespace {
                return Err(Error {
                    list: *id,
                    space: Some(sid),
                    message: format!(
                        "space key has kind `{}`, not `namespace`",
                        sp.space.kind.name()
                    ),
                });
            }
            if !matches!(sp.space.name, Name::Identifier(_) | Name::Anonymous) {
                return Err(Error {
                    list: *id,
                    space: Some(sid),
                    message: "space name is neither an identifier nor anonymous".to_owned(),
                });
            }
            if sp.space.disc.is_some() {
                return Err(Error {
                    list: *id,
                    space: Some(sid),
                    message: "space key has a discriminator".to_owned(),
                });
            }
            match self.spaces.get_mut(&sid) {
                Some(existing) => {
                    if existing.key != sp.space {
                        return Err(Error {
                            list: *id,
                            space: Some(sid),
                            message: "two spaces with one key id have different keys".to_owned(),
                        });
                    }
                    existing.opened |= sp.opened;
                    if *id < existing.list_id {
                        existing.list_id = *id;
                    }
                }
                None => {
                    self.spaces.insert(
                        sid,
                        SpaceInfo { key: sp.space.clone(), opened: sp.opened, list_id: *id },
                    );
                }
            }
        }
        Ok(())
    }

    /// Merges another pass-1 union into `self` (for parallel pass 1).
    ///
    /// # Errors
    ///
    /// Two spaces with one `KeyId` and different `Key`s.
    pub fn merge(&mut self, other: Spaces) -> Result<(), Error> {
        self.lists.extend(other.lists);
        // Iterate in deterministic order so any conflict error is deterministic.
        let mut items: Vec<(Digest, SpaceInfo)> = other.spaces.into_iter().collect();
        items.sort_by_key(|(sid, _)| *sid);
        for (sid, info) in items {
            match self.spaces.get_mut(&sid) {
                Some(existing) => {
                    if existing.key != info.key {
                        return Err(Error {
                            list: existing.list_id.min(info.list_id),
                            space: Some(sid),
                            message: "two spaces with one key id have different keys".to_owned(),
                        });
                    }
                    existing.opened |= info.opened;
                    if info.list_id < existing.list_id {
                        existing.list_id = info.list_id;
                    }
                }
                None => {
                    self.spaces.insert(sid, info);
                }
            }
        }
        Ok(())
    }

    /// Computes each space's state under `rules` and `amend` (item 7,
    /// parents first), returning [`Decided`] for pass 2.
    ///
    /// # Errors
    ///
    /// A space whose parent is neither `root` nor a space of `T`, or a cycle
    /// in the space parent chain.
    #[allow(clippy::too_many_lines, reason = "single clear topological state computation")]
    pub fn decide(self, rules: &RuleTable, amend: &Amend<'_>) -> Result<Decided, Error> {
        let list_count = self.lists.len();
        let spaces_count = self.spaces.len();

        // Check parent closure in deterministic order and build the parent->children tree.
        let mut all_ids: Vec<Digest> = self.spaces.keys().copied().collect();
        all_ids.sort_unstable();

        let mut roots: Vec<Digest> = Vec::new();
        let mut children: HashMap<Digest, Vec<Digest>> = HashMap::new();
        let mut parent_err: Option<(Digest, Digest, String)> = None;
        for &sid in &all_ids {
            let info = &self.spaces[&sid];
            match info.key.parent {
                Parent::Root => roots.push(sid),
                Parent::Unit(pid) => {
                    if self.spaces.contains_key(&pid) {
                        children.entry(pid).or_default().push(sid);
                    } else {
                        let cand = (info.list_id, sid, format!("space parent {pid} is in no list"));
                        if parent_err.as_ref().is_none_or(|e| (cand.0, cand.1) < (e.0, e.1)) {
                            parent_err = Some(cand);
                        }
                    }
                }
                Parent::CLinkage | Parent::Builtin => {
                    let cand = (
                        info.list_id,
                        sid,
                        "space parent is neither root nor a namespace".to_owned(),
                    );
                    if parent_err.as_ref().is_none_or(|e| (cand.0, cand.1) < (e.0, e.1)) {
                        parent_err = Some(cand);
                    }
                }
            }
        }
        if let Some((list, space, message)) = parent_err {
            return Err(Error { list, space: Some(space), message });
        }

        // Topological order (parents before children) via BFS from roots.
        let mut order: Vec<Digest> = Vec::with_capacity(spaces_count);
        let mut idx = 0;
        order.extend_from_slice(&roots);
        while idx < order.len() {
            let cur = order[idx];
            idx += 1;
            if let Some(ch) = children.get(&cur) {
                order.extend_from_slice(ch);
            }
        }
        if order.len() != spaces_count {
            let visited: HashSet<Digest> = order.iter().copied().collect();
            let (list, space) = all_ids
                .iter()
                .filter(|id| !visited.contains(id))
                .map(|&id| (self.spaces[&id].list_id, id))
                .min()
                .expect("unvisited space exists when order is short");
            return Err(Error {
                list,
                space: Some(space),
                message: "space parent chain has a cycle".to_owned(),
            });
        }

        // Compute display names, `m(n)`, `moved(n)` and `matched(n)` parents-first.
        let mut names: HashMap<Digest, String> = HashMap::with_capacity(spaces_count);
        let mut m_id: HashMap<Digest, Digest> = HashMap::with_capacity(spaces_count);
        let mut moved: HashMap<Digest, bool> = HashMap::with_capacity(spaces_count);
        let mut matched: HashMap<Digest, bool> = HashMap::with_capacity(spaces_count);

        for &sid in &order {
            let info = &self.spaces[&sid];
            let own = match &info.key.name {
                Name::Identifier(b) => String::from_utf8_lossy(b).into_owned(),
                Name::Anonymous => "(anonymous namespace)".to_owned(),
                _ => unreachable!("validated in add"),
            };
            let full_name = match info.key.parent {
                Parent::Root => own,
                Parent::Unit(pid) => format!("{}::{own}", names[&pid]),
                _ => unreachable!("validated above"),
            };
            names.insert(sid, full_name);

            let mapped_parent = match info.key.parent {
                Parent::Root => Parent::Root,
                Parent::Unit(pid) => Parent::Unit(m_id[&pid]),
                _ => unreachable!("validated above"),
            };
            let probe = Key { parent: mapped_parent, ..info.key.clone() };
            let (mapped_key, matched_rule) = rules.map_traced(probe);
            let mapped_id = mapped_key.id();
            m_id.insert(sid, mapped_id);
            moved.insert(sid, mapped_id != sid);
            matched.insert(sid, matched_rule.is_some());
        }

        // Produced keys (item 7: `(to_parent, kind, to_name, disc)`).
        let produced: HashSet<Digest> = rules
            .rules()
            .iter()
            .map(|r| {
                Key { kind: r.kind, parent: r.to_parent, name: r.to_name.clone(), disc: r.disc }
                    .id()
            })
            .collect();

        // W4: any rule's `parent` or `to_parent` that is `Parent::Unit(x)`.
        let mut rule_parents: HashSet<Digest> = HashSet::new();
        for r in rules.rules() {
            if let Parent::Unit(x) = r.parent {
                rule_parents.insert(x);
            }
            if let Parent::Unit(x) = r.to_parent {
                rule_parents.insert(x);
            }
        }

        let given_set: HashSet<Digest> = amend.given.iter().copied().collect();
        let given_local_set: HashSet<(Digest, Vec<u8>)> =
            amend.given_local.iter().map(|g| (g.key, g.file.clone())).collect();
        let members_set: HashSet<Digest> = amend.members.iter().copied().collect();
        let unlisted_set: HashSet<Digest> = amend.unlisted.iter().copied().collect();
        let unlisted_parent_set: HashSet<Digest> = amend.unlisted_parents.iter().copied().collect();
        // W5: a space named by `members`, or holding an `unlisted` entity.
        let not_whole_set: HashSet<Digest> =
            members_set.union(&unlisted_parent_set).copied().collect();

        // Bottom-up pass over `order` for W4 (`under(n)`) and descendant
        // `members`/`unlisted` spaces (a parent namespace must not become
        // `whole` if a nested space below it is named by `members` or
        // `unlisted`, otherwise `listed(parent)` in `slip_digest` would
        // cover the nested space and silently defeat the amendment).
        let mut subtree_w4_hit: HashMap<Digest, bool> = HashMap::with_capacity(spaces_count);
        let mut descendant_amended: HashMap<Digest, bool> = HashMap::with_capacity(spaces_count);
        for &sid in order.iter().rev() {
            let mut w4_hit = rule_parents.contains(&sid) || rule_parents.contains(&m_id[&sid]);
            let mut desc_amend = false;
            if let Some(ch) = children.get(&sid) {
                for c in ch {
                    w4_hit |= subtree_w4_hit[c];
                    desc_amend |= descendant_amended[c]
                        || not_whole_set.contains(c)
                        || unlisted_set.contains(c);
                }
            }
            subtree_w4_hit.insert(sid, w4_hit);
            descendant_amended.insert(sid, desc_amend);
        }

        // Compute states parents-first (`order`).
        let mut states: HashMap<Digest, State> = HashMap::with_capacity(spaces_count);
        let mut in_unlisted_scope: HashMap<Digest, bool> = HashMap::with_capacity(spaces_count);
        let mut in_produced_scope: HashMap<Digest, bool> = HashMap::with_capacity(spaces_count);
        let mut whole_ancestor: HashMap<Digest, Digest> = HashMap::new();
        let mut whole_descendant_spaces: HashMap<Digest, u64> = HashMap::new();
        let mut unlisted_root: HashMap<Digest, Digest> = HashMap::new();
        let mut unlisted_space_would_be_whole: HashSet<Digest> = HashSet::new();
        let mut produced_members: HashSet<Digest> = HashSet::new();

        for &sid in &order {
            let info = &self.spaces[&sid];
            let (
                parent_state,
                parent_unlisted_scope,
                parent_produced_scope,
                parent_whole,
                parent_unlisted_root,
            ) = match info.key.parent {
                Parent::Root => (None, false, false, None, None),
                Parent::Unit(pid) => (
                    Some(states[&pid]),
                    in_unlisted_scope[&pid],
                    in_produced_scope[&pid],
                    whole_ancestor.get(&pid).copied(),
                    unlisted_root.get(&pid).copied(),
                ),
                _ => unreachable!(),
            };
            let scope_unlisted = parent_unlisted_scope || unlisted_set.contains(&sid);
            // A space whose own key a rule produces, and every descendant under
            // it, is not listed — except a descendant that is itself a rule's
            // target (`matched[&sid]` and not itself produced), as in an
            // expanding move `relocate outer => outer :: inner` where `outer`
            // is the source and `outer::inner` is the target.
            let scope_produced = if produced.contains(&sid) {
                true
            } else if matched[&sid] {
                false
            } else {
                parent_produced_scope
            };
            in_produced_scope.insert(sid, scope_produced);

            let parent_covered = matches!(parent_state, Some(State::Whole | State::Covered));

            // WP-172 Stage 2 S1 (F4): refuse `unlisted` (or `members`) naming a
            // hand-written whole `existing` space or any space beneath it.
            if unlisted_set.contains(&sid) && (given_set.contains(&sid) || parent_covered) {
                let whole_name =
                    parent_whole.map_or_else(|| names[&sid].as_str(), |w| names[&w].as_str());
                return Err(Error {
                    list: info.list_id,
                    space: Some(sid),
                    message: format!(
                        "space `{}` is `unlisted` under hand-written whole `existing` space `{whole_name}`",
                        names[&sid]
                    ),
                });
            }
            if members_set.contains(&sid) && (given_set.contains(&sid) || parent_covered) {
                let whole_name =
                    parent_whole.map_or_else(|| names[&sid].as_str(), |w| names[&w].as_str());
                return Err(Error {
                    list: info.list_id,
                    space: Some(sid),
                    message: format!(
                        "space `{}` is marked `members` under hand-written whole `existing` space `{whole_name}`",
                        names[&sid]
                    ),
                });
            }
            // F3: an `unlisted` entity of this space, which is (or is beneath)
            // a hand-written whole `existing` space.
            if unlisted_parent_set.contains(&sid) && (given_set.contains(&sid) || parent_covered) {
                let whole_name =
                    parent_whole.map_or_else(|| names[&sid].as_str(), |w| names[&w].as_str());
                return Err(Error {
                    list: info.list_id,
                    space: Some(sid),
                    message: format!(
                        "an `unlisted` entity of space `{}` is under hand-written whole `existing` space `{whole_name}`",
                        names[&sid]
                    ),
                });
            }

            let w1_to_w6 = |check_w5_w6: bool| -> bool {
                let w1 = info.key.name != Name::Anonymous && info.opened;
                let w2 = !matched[&sid];
                let w3 = !self.spaces.contains_key(&m_id[&sid]);
                let w4 = !subtree_w4_hit[&sid];
                let w5 =
                    !check_w5_w6 || (!not_whole_set.contains(&sid) && !descendant_amended[&sid]);
                let w6 = !check_w5_w6 || !amend.members_only;
                w1 && w2 && w3 && w4 && w5 && w6
            };

            let state = if parent_covered {
                State::Covered
            } else if given_set.contains(&sid) {
                // Item 7: "a namespace an `existing` line lists whole is `whole`
                // before the states are computed."
                State::Whole
            } else if scope_produced && !members_set.contains(&sid) {
                // WP-172 Stage 2 S2: a space whose own key a rule produces, and
                // everything under it, is not listed — unless an explicit
                // `members` line names this space (round 2, S2): that line
                // overrides `produced` for this space alone (its descendants
                // stay produced), and the override is reported.
                State::Produced
            } else if !moved[&sid] {
                State::Plain
            } else if scope_unlisted {
                State::Unlisted
            } else if w1_to_w6(true) {
                State::Whole
            } else {
                State::Members
            };

            // A hand-written `given` whole space resets any inherited `unlisted`
            // scope from an ancestor so its own children are `Covered` by it
            // (unless a child itself is directly named `unlisted`, caught above).
            in_unlisted_scope.insert(sid, state != State::Whole && scope_unlisted);
            if scope_produced && members_set.contains(&sid) {
                produced_members.insert(sid);
            }

            states.insert(sid, state);
            match state {
                State::Whole => {
                    whole_ancestor.insert(sid, sid);
                    whole_descendant_spaces.insert(sid, 0);
                }
                State::Covered => {
                    let w = parent_whole.expect("covered space has whole ancestor");
                    whole_ancestor.insert(sid, w);
                    *whole_descendant_spaces.entry(w).or_insert(0) += 1;
                }
                State::Unlisted => {
                    let root_u = if let Some(pu) = parent_unlisted_root {
                        pu
                    } else {
                        // Top-most unlisted moved space: record if it would have been whole
                        // even without any entries inside it.
                        if w1_to_w6(true) {
                            unlisted_space_would_be_whole.insert(sid);
                        }
                        sid
                    };
                    unlisted_root.insert(sid, root_u);
                }
                State::Plain | State::Produced | State::Members => {}
            }
        }

        let mut given_sorted: Vec<Digest> = amend.given.to_vec();
        given_sorted.sort_unstable();
        given_sorted.dedup();
        let mut given_local_sorted: Vec<ExistingLocal> = amend.given_local.to_vec();
        given_local_sorted.sort();
        given_local_sorted.dedup();

        Ok(Decided {
            list_count,
            spaces_count,
            names,
            states,
            whole_ancestor,
            whole_descendant_spaces,
            unlisted_root,
            unlisted_space_would_be_whole,
            produced,
            produced_members,
            given: given_set,
            given_sorted,
            given_local: given_local_set,
            given_local_sorted,
            unlisted: unlisted_set,
        })
    }
}

/// The state of a space in `T` (item 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Plain,
    Produced,
    Unlisted,
    Covered,
    Whole,
    Members,
}

/// Decided space states from pass 1, ready for parallel pass-2 selection.
#[derive(Clone, Debug)]
pub struct Decided {
    list_count: usize,
    spaces_count: usize,
    names: HashMap<Digest, String>,
    states: HashMap<Digest, State>,
    whole_ancestor: HashMap<Digest, Digest>,
    whole_descendant_spaces: HashMap<Digest, u64>,
    unlisted_root: HashMap<Digest, Digest>,
    unlisted_space_would_be_whole: HashSet<Digest>,
    produced: HashSet<Digest>,
    /// Produced spaces an explicit `members` line overrode (round 2, S2).
    produced_members: HashSet<Digest>,
    given: HashSet<Digest>,
    given_sorted: Vec<Digest>,
    given_local: HashSet<(Digest, Vec<u8>)>,
    given_local_sorted: Vec<ExistingLocal>,
    unlisted: HashSet<Digest>,
}

/// Location and display name of a selected program-wide entry.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct WidePlace {
    file: Vec<u8>,
    line: u64,
    column: u64,
    name: String,
}

/// Location and display name of a selected local entry (within its file).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct LocalPlace {
    line: u64,
    column: u64,
    name: String,
}

/// One thread's pass-2 selection state, merged by [`Decided::finish`].
#[derive(Clone, Debug, Default)]
pub struct Selected {
    wide: HashMap<Digest, WidePlace>,
    local: HashMap<(Digest, Vec<u8>), LocalPlace>,
    /// Distinct program-wide keys under each `whole` space (for review counts).
    whole_wide: HashMap<Digest, HashSet<Digest>>,
    /// Distinct `(key, file)` hashes under each `whole` space (for review counts).
    whole_local: HashMap<Digest, HashSet<Digest>>,
    /// Keys from `amend.given` whose space is `Whole` or `Covered` (dropped in normal form).
    covered_given: HashSet<Digest>,
    /// Entries from `amend.given_local` whose space is `Whole` or `Covered` (dropped in normal form).
    covered_given_local: HashSet<(Digest, Vec<u8>)>,
    /// Unlisted root spaces that held at least one non-produced entry.
    unlisted_spaces_hit: HashSet<Digest>,
    /// Unlisted non-space entities dropped from `Members` spaces, with least name.
    unlisted_entities: HashMap<Digest, String>,
    /// Distinct entries (wide keys and `(key, file)` hashes) listed from each
    /// produced space an explicit `members` line overrode (review counts).
    produced_members_hit: HashMap<Digest, HashSet<Digest>>,
    /// Empty pre-existing owned namespace openings `(ns_key, file)` (WP-223).
    openings: HashSet<(Digest, Vec<u8>)>,
}

impl Selected {
    /// Empty pass-2 accumulator.
    pub fn new() -> Selected {
        Selected::default()
    }

    fn merge(&mut self, other: Selected) {
        for (k, place) in other.wide {
            match self.wide.get_mut(&k) {
                Some(cur) if place < *cur => *cur = place,
                Some(_) => {}
                None => {
                    self.wide.insert(k, place);
                }
            }
        }
        for (k, place) in other.local {
            match self.local.get_mut(&k) {
                Some(cur) if place < *cur => *cur = place,
                Some(_) => {}
                None => {
                    self.local.insert(k, place);
                }
            }
        }
        for (w, set) in other.whole_wide {
            self.whole_wide.entry(w).or_default().extend(set);
        }
        for (w, set) in other.whole_local {
            self.whole_local.entry(w).or_default().extend(set);
        }
        self.covered_given.extend(other.covered_given);
        self.covered_given_local.extend(other.covered_given_local);
        self.unlisted_spaces_hit.extend(other.unlisted_spaces_hit);
        for (sid, set) in other.produced_members_hit {
            self.produced_members_hit.entry(sid).or_default().extend(set);
        }
        self.openings.extend(other.openings);
        for (k, name) in other.unlisted_entities {
            match self.unlisted_entities.get_mut(&k) {
                Some(cur) if name < *cur => *cur = name,
                Some(_) => {}
                None => {
                    self.unlisted_entities.insert(k, name);
                }
            }
        }
    }
}

fn local_entry_hash(key: &Digest, file: &[u8]) -> Digest {
    let mut h = Hasher::new();
    h.update(LOCAL_COUNT_TAG.as_bytes());
    h.update(&[0]);
    h.update(&key.0);
    h.update(file);
    h.finalize()
}

impl Decided {
    /// Pass 2: selects entries from `list` into `out` according to the
    /// decided space states. Safe to call in any order and on any thread.
    pub fn select(&self, list: &OwnedList, out: &mut Selected) {
        for sp in &list.spaces {
            let sid = sp.space.id();
            let Some(&state) = self.states.get(&sid) else {
                continue;
            };
            match state {
                State::Plain | State::Produced => {}
                State::Whole | State::Covered => {
                    let w = self.whole_ancestor[&sid];
                    if !sp.wide.is_empty() {
                        let wide_set = out.whole_wide.entry(w).or_default();
                        for e in &sp.wide {
                            wide_set.insert(e.key);
                            if self.given.contains(&e.key) {
                                out.covered_given.insert(e.key);
                            }
                        }
                    }
                    if !sp.local.is_empty() {
                        let local_set = out.whole_local.entry(w).or_default();
                        for e in &sp.local {
                            local_set.insert(local_entry_hash(&e.key, &list.file));
                            if !self.given_local.is_empty()
                                && self.given_local.contains(&(e.key, list.file.clone()))
                            {
                                out.covered_given_local.insert((e.key, list.file.clone()));
                            }
                        }
                    }
                }
                State::Unlisted => {
                    if let Some(&u) = self.unlisted_root.get(&sid)
                        && !out.unlisted_spaces_hit.contains(&u)
                        && (sp.wide.iter().any(|e| !self.produced.contains(&e.key))
                            || sp.local.iter().any(|e| !self.produced.contains(&e.key)))
                    {
                        out.unlisted_spaces_hit.insert(u);
                    }
                }
                State::Members => self.select_members(sid, &list.file, sp, out),
            }
        }
        self.select_empty_openings(list, out);
    }

    /// WP-223: records `(ns_key, list.file)` in `out.openings` for any
    /// `State::Members` space (excluding `produced_members` overrides) that
    /// has an owned opening in `list.file` (`sp.opened`), holds no wide or
    /// local candidate in `list`, and has no descendant space in `list` that
    /// already covers it (`Whole`, `Covered`, `Unlisted`, non-empty, or itself
    /// recorded in `out.openings`). Evaluated bottom-up within `list`.
    fn select_empty_openings(&self, list: &OwnedList, out: &mut Selected) {
        if !is_file_path(&list.file) || list.spaces.is_empty() {
            return;
        }
        let ids: Vec<Digest> = list.spaces.iter().map(|sp| sp.space.id()).collect();
        let by_id: HashMap<Digest, usize> =
            ids.iter().enumerate().map(|(i, &sid)| (sid, i)).collect();
        let mut children: HashMap<Digest, Vec<Digest>> = HashMap::new();
        for (i, sp) in list.spaces.iter().enumerate() {
            if let Parent::Unit(pid) = sp.space.parent
                && by_id.contains_key(&pid)
            {
                children.entry(pid).or_default().push(ids[i]);
            }
        }
        let depth = |start: Digest| -> usize {
            let mut d = 0usize;
            let mut cur = start;
            while let Some(&idx) = by_id.get(&cur) {
                match list.spaces[idx].space.parent {
                    Parent::Unit(pid) if by_id.contains_key(&pid) => {
                        d += 1;
                        cur = pid;
                        if d > list.spaces.len() {
                            break;
                        }
                    }
                    _ => break,
                }
            }
            d
        };
        let mut order: Vec<(usize, usize)> =
            (0..list.spaces.len()).map(|i| (depth(ids[i]), i)).collect();
        order.sort_by(|a, b| b.cmp(a));

        let mut covered: HashSet<Digest> = HashSet::new();
        for (_, idx) in order {
            let sid = ids[idx];
            let sp = &list.spaces[idx];
            let Some(&state) = self.states.get(&sid) else {
                continue;
            };
            let child_covered =
                children.get(&sid).is_some_and(|ch| ch.iter().any(|c| covered.contains(c)));
            let non_empty = !sp.wide.is_empty() || !sp.local.is_empty();
            match state {
                State::Whole | State::Covered | State::Unlisted => {
                    covered.insert(sid);
                }
                State::Members => {
                    if non_empty || child_covered {
                        covered.insert(sid);
                    } else if sp.opened && !self.produced_members.contains(&sid) {
                        out.openings.insert((sid, list.file.clone()));
                        covered.insert(sid);
                    }
                }
                State::Plain | State::Produced => {
                    if non_empty || child_covered {
                        covered.insert(sid);
                    }
                }
            }
        }
    }

    fn select_members(&self, sid: Digest, file: &[u8], sp: &Space, out: &mut Selected) {
        let overridden = self.produced_members.contains(&sid);
        for e in &sp.wide {
            if self.produced.contains(&e.key) {
                continue;
            }
            if self.unlisted.contains(&e.key) {
                match out.unlisted_entities.get_mut(&e.key) {
                    Some(cur) if e.name < *cur => cur.clone_from(&e.name),
                    Some(_) => {}
                    None => {
                        out.unlisted_entities.insert(e.key, e.name.clone());
                    }
                }
                continue;
            }
            if overridden {
                out.produced_members_hit.entry(sid).or_default().insert(e.key);
            }
            let place = WidePlace {
                file: file.to_vec(),
                line: e.line,
                column: e.column,
                name: e.name.clone(),
            };
            match out.wide.get_mut(&e.key) {
                Some(cur) if place < *cur => *cur = place,
                Some(_) => {}
                None => {
                    out.wide.insert(e.key, place);
                }
            }
        }
        for e in &sp.local {
            if self.produced.contains(&e.key) {
                continue;
            }
            if self.unlisted.contains(&e.key) {
                match out.unlisted_entities.get_mut(&e.key) {
                    Some(cur) if e.name < *cur => cur.clone_from(&e.name),
                    Some(_) => {}
                    None => {
                        out.unlisted_entities.insert(e.key, e.name.clone());
                    }
                }
                continue;
            }
            if overridden {
                out.produced_members_hit
                    .entry(sid)
                    .or_default()
                    .insert(local_entry_hash(&e.key, file));
            }
            let key = (e.key, file.to_vec());
            let place = LocalPlace { line: e.line, column: e.column, name: e.name.clone() };
            match out.local.get_mut(&key) {
                Some(cur) if place < *cur => *cur = place,
                Some(_) => {}
                None => {
                    out.local.insert(key, place);
                }
            }
        }
    }

    /// Merges all pass-2 [`Selected`] parts with `amend.given` /
    /// `amend.given_local` in normal form, returning strictly ascending
    /// `existing` and `existing_local` lists, sorted review lines, and
    /// peak counts.
    #[allow(clippy::too_many_lines, reason = "seven ordered normal-form assembly sections")]
    pub fn finish(self, parts: Vec<Selected>) -> Enumerated {
        let mut merged = Selected::new();
        for part in parts {
            merged.merge(part);
        }

        let mut existing: BTreeSet<Digest> = BTreeSet::new();
        let mut existing_local: BTreeSet<ExistingLocal> = BTreeSet::new();
        let mut review: Vec<ReviewLine> = Vec::new();

        // 1. Whole namespaces.
        let mut whole_ids: Vec<Digest> = self
            .states
            .iter()
            .filter_map(|(&sid, &st)| (st == State::Whole).then_some(sid))
            .collect();
        whole_ids.sort_unstable();
        for sid in whole_ids {
            existing.insert(sid);
            let spaces = self.whole_descendant_spaces.get(&sid).copied().unwrap_or(0);
            let wide_n = merged.whole_wide.get(&sid).map_or(0, HashSet::len) as u64;
            let local_n = merged.whole_local.get(&sid).map_or(0, HashSet::len) as u64;
            review.push(ReviewLine::Whole {
                key: sid,
                name: self.names[&sid].clone(),
                spaces,
                entries: wide_n + local_n,
            });
        }

        // 2. Program-wide entities from `Members` spaces.
        let wide_sorted: BTreeMap<Digest, WidePlace> = merged.wide.into_iter().collect();
        for (key, place) in wide_sorted {
            existing.insert(key);
            review.push(ReviewLine::Entity {
                key,
                name: place.name,
                file: place.file,
                line: place.line,
                column: place.column,
            });
        }

        // 3. Local entities from `Members` spaces.
        let local_sorted: BTreeMap<(Digest, Vec<u8>), LocalPlace> =
            merged.local.into_iter().collect();
        for ((key, file), place) in local_sorted {
            existing_local.insert(ExistingLocal { key, file: file.clone() });
            review.push(ReviewLine::Local {
                key,
                name: place.name,
                file,
                line: place.line,
                column: place.column,
            });
        }

        // 4. Union with hand-written `existing` lines, in normal form.
        for &k in &self.given_sorted {
            if matches!(self.states.get(&k), Some(State::Whole | State::Covered)) {
                continue;
            }
            if merged.covered_given.contains(&k) {
                continue;
            }
            if existing.insert(k) {
                review.push(ReviewLine::Given { key: k, name: String::new(), file: None });
            }
        }
        for gl in &self.given_local_sorted {
            if merged.covered_given_local.contains(&(gl.key, gl.file.clone())) {
                continue;
            }
            if existing_local.insert(gl.clone()) {
                review.push(ReviewLine::Given {
                    key: gl.key,
                    name: String::new(),
                    file: Some(gl.file.clone()),
                });
            }
        }

        // 5. `unlisted` amendments that changed the answer.
        let mut unlisted_spaces: BTreeSet<Digest> =
            self.unlisted_space_would_be_whole.into_iter().collect();
        unlisted_spaces.extend(merged.unlisted_spaces_hit);
        for u in unlisted_spaces {
            if let Some(name) = self.names.get(&u) {
                review.push(ReviewLine::Unlisted { key: u, name: name.clone() });
            }
        }
        let unlisted_entities: BTreeMap<Digest, String> =
            merged.unlisted_entities.into_iter().collect();
        for (key, name) in unlisted_entities {
            review.push(ReviewLine::Unlisted { key, name });
        }

        // 6. Produced spaces an explicit `members` line overrode (round 2, S2).
        let mut overrides: Vec<Digest> = self.produced_members.iter().copied().collect();
        overrides.sort_unstable();
        for sid in overrides {
            let entries = merged.produced_members_hit.get(&sid).map_or(0, HashSet::len) as u64;
            review.push(ReviewLine::Members { key: sid, name: self.names[&sid].clone(), entries });
        }

        // 7. Pre-existing empty owned namespace openings (`Declared.existing_openings`, WP-223).
        let mut openings_sorted: Vec<(Digest, Vec<u8>)> = merged.openings.into_iter().collect();
        openings_sorted.sort();
        let mut existing_openings: Vec<ExistingOpening> = Vec::with_capacity(openings_sorted.len());
        for (key, file) in openings_sorted {
            review.push(ReviewLine::Opening {
                key,
                name: self.names.get(&key).cloned().unwrap_or_default(),
                file: file.clone(),
            });
            existing_openings.push(ExistingOpening { key, file });
        }

        review.sort_by(ReviewLine::cmp_review);

        let existing: Vec<Digest> = existing.into_iter().collect();
        let existing_local: Vec<ExistingLocal> = existing_local.into_iter().collect();
        let peak = Peak {
            lists: self.list_count,
            spaces: self.spaces_count,
            entries: existing.len() + existing_local.len() + existing_openings.len(),
        };

        Enumerated { existing, existing_local, existing_openings, review, peak }
    }
}
