//! How each rule was used (`spec/verify.md` §9.1 "Rule use", §9.5). Work
//! package WP-069.
//!
//! With [`Options::rule_use`](crate::Options) and a rule table that is not
//! empty, the walk counts, for each rule `r` (its index in
//! `Declared.rules`, which is [`RuleTable::rules`]' order):
//!
//! - `via(r)`: the entities whose own `(parent, kind, name, disc)`, parent
//!   and discriminator mapped, matched `r` ([`RuleTable::map_traced`]);
//! - `direct(r)`: the entities no rule matched whose key is the key `r`
//!   produces, `(r.to_parent, r.kind, r.to_name, r.disc)`
//!   ([`RuleTable::produces`]: at most one rule does, `spec/verify.md`
//!   §2.1);
//!   for a namespace rule, see below.
//!
//! **One place.** An entity's key is mapped in one place,
//! `Walk::key` (`keys.rs`), which calls [`map`] here; the trace is kept
//! by entity (its first declaration, `Walk::entity`), so an entity is
//! counted once however many declarations it has, however many times its
//! key is asked for, and whether it is declared in the unit's files or
//! only reached through a reference. A key computed again (one not
//! memoised, below a depth limit or a cycle) gives a trace again, and a
//! computation that forms no key, or stops at the depth limit, gives "no
//! trace" ([`forget`]). Of these the entity keeps the one of the
//! computation of least **rank**: 0 for a computation that met no abort
//! (its key is the one every clean computation forms), else 1 + the depth
//! it was entered at; between two of one rank, the greater by `Ord`
//! (WP-208 fix round 2, MF-B). The traces are a join, which does not
//! depend on the order of the computations and absorbs a repeated one: a
//! memo hit, which skips the computation it stands for, skips only traces
//! the walk already joined when it computed what the memo holds, so it
//! needs no replay (`spec/digest.md` §12.1). Before, the last trace won,
//! and an abort-memo hit (which skips the computation) kept a deeper
//! computation's "no trace" where the cold walk recomputed the key.
//!
//! **What is not counted** (`spec/landed/verify/WP-069.md`): the names a
//! key takes from another entity's mapped key without a rule matching it
//! are not a rule's use. A specialisation (its name is its template's,
//! mapped, `spec_key`) and a member of an instantiation (its name is its
//! pattern member's, mapped, `follow_patterns`) are counted by their own
//! mapped key only. No rule matches a specialisation (a rule of kind
//! `specialisation` is refused). A rule matches an instantiated member's
//! own (plain) key only where it produces exactly the key following its
//! pattern gives (WP-119 item 1): `follow_patterns` then returns the plain
//! key, and the one mapping here gives the followed key through that rule,
//! so the member is in `via(r)`, as it is in a unit that does not
//! instantiate its class, and in no rule's `direct`; every other rule on it
//! is `key/rule-on-instantiated-member`. A member no rule matches is in
//! `direct(r)` only if `r` produces its key: for a member of a class's
//! instantiation only a rule whose `to_parent` is that specialisation
//! (one written for the member itself), possibly for an instantiated
//! friend, whose parent is a namespace. An
//! entity with no key (its key is indeterminate with no key formed: under
//! a refused table, a cycle, `key/rule-on-instantiated-member`) is not
//! counted; one whose key is formed and carries a cause is.
//!
//! **No extra work when off.** With the option off, or an empty table,
//! `Walk::rule_use` is `None` and [`map`] is `RuleTable::map`.
//!
//! **A rule of kind `namespace`** (`spec/verify.md` §9.2 "Stale for a
//! namespace rule", WP-111). The namespace merges, its members do not: its
//! `via` is counted as above, but its `direct` and `kept_via` count the
//! owned entities, not namespaces, that are keyed directly under a
//! namespace (their parent, in the owned view of `spec/verify.md` §2.1
//! rule 2, is a namespace: not a class member, not an `extern "C"`
//! entity, not a specialisation, which is keyed under its template). For
//! such an entity the walk keeps its namespace (`Counting::parents`, from
//! `Walk::namespace_parent`) and whether its mapped key is in
//! `Declared.kept`; for each namespace in the owned view, the trace of its
//! own key (an owned namespace's in its entry, a dependency namespace's
//! in `Counting::views`). [`finish`] climbs the chain of namespaces of
//! each such entity, **all** of it:
//!
//! - a level no rule matched whose key a rule `r` produces (its own,
//!   unmapped key is `T(r)`; with no two producers of one key, §2.1, this
//!   is the level being left in the old namespace): the entity is inside the namespace `r` says
//!   the owned members left; it counts in `direct(r)` unless its key is
//!   kept;
//! - a level a rule `r` matched: the entity's namespace chain was mapped
//!   by `r`; it counts in `kept_via(r)` if its key is kept.
//!
//! Each rule once per entity. The levels between the entity and the one
//! that decides do not matter: an inline namespace, the unnamed namespace
//! and a nested namespace another rule maps elsewhere are levels like any
//! other (`spec/landed/verify/WP-111.md` §1). A namespace entity's own
//! `direct` trace is not counted (the merge of §2.1).
//!
//! **A namespace's unit in the owned view** (WP-140, `spec/digest.md`
//! §3.4, `spec/verify.md` §9.2). A dependency namespace that has a unit in
//! the owned view ([`view_unit`], from `units::view_units`, only when that
//! unit is written: its key differs from the own key) counts its
//! owned-view trace in `via`, once per namespace entity however many owned
//! openings it has, as an owned namespace's own key does.
//!
//! **Every kept key's state** (`spec/verify.md` §9.2 "Every kept key is
//! proved", WP-220 fix round 2). Every counted entity, owned or not, whose
//! mapped key is in `Declared.kept` counts for that key in `Output`'s list
//! of kept uses ([`KeptUse`]), in one state, first match wins:
//!
//! - `unfit`: a namespace (its members move with it), or its key's parent
//!   is not a namespace or the root (a class member, a specialisation or
//!   friend keyed under its template or class, a local entity, C language
//!   linkage, builtin): no `kept` line can name it, and the run is not
//!   verified;
//! - `via`: its own key was matched by a rule (any kind), or a level of
//!   its namespace chain was (a namespace rule): it moved, and counts in
//!   each such rule's `kept_via` (the observer is stale);
//! - `held`: otherwise: its own, unmapped key, in the namespace it was in.
//!
//! A kept key no observer held, with every observer of the plan folded,
//! makes the run not verified (`slip_verify::run`).
//!
//! **Rebuilt files** (WP-118 R6.4, `spec/verify.md` §9.1). For each owned
//! entity `e` with a `rebuilt` entry on a declaration's chain or a
//! declaration in a rebuilt file, `owned.rs` gives `R(e)` and `D(e)`
//! ([`through`]); `ns_refs.rs` gives each reference to a namespace written
//! in a rebuilt file with the entries of its chain ([`ns_reference`]).
//! [`rebuilt`] reads them with the traces: per entity the rules that gave
//! it its key (`mapped`) and the rules that produce the key it kept
//! (`left`, or `left_kept` when that key is in `Declared.kept`); `relied`
//! is the entries of `R(e)` of every `e` with a `mapped` rule, and of
//! every reference whose namespace (or a level of its chain) a rule
//! mapped; `declares` one row per rebuilt file of `D(e)` and rule.

use std::collections::hash_map::Entry as Entry_;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_kiln::kiln::ast::NsCounterfactual;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{RefQualifier, RefRole, WrittenRefId, WrittenRefs};
use slip_kiln::kiln::pp::PpRecord;
use slip_kiln::kiln::requal::{RequalReason, RequalSession};
use slip_kiln::kiln::source::FileId;
use slip_model::agreement::{How, KeptUse, Named, RuleUse, Use};
use slip_model::keys::{Key, KeyKind, Parent};
use slip_model::{Counter, Digest};

use crate::walk::Walk;

/// How far a chain of namespaces is climbed (an AST is far shallower).
const CHAIN_LIMIT: usize = 4096;

/// What one entity's key says of the rules.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Trace {
    /// The rule that matched its own key.
    Via(usize),
    /// No rule matched; the rule that produces its key.
    Direct(usize),
}

/// What the walk keeps of one entity's key: the computation of least
/// rank's (the module's doc). An entry with nothing in it ([`Entry::is_empty`])
/// stands for a "no trace" of its rank, and is read as no entry.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent facts of one entity's key, each read on its own"
)]
struct Entry {
    trace: Option<Trace>,
    /// The index in `kept` of its mapped key.
    kept: Option<usize>,
    /// Its key is of kind `namespace`.
    namespace: bool,
    /// Owned (or a dependency entity by the per-inclusion rule alone), not
    /// a namespace and not a guide of a dependency template: counted for
    /// namespace rules if its parent is a namespace.
    member: bool,
    /// WP-144: this member's key was formed unmapped (existing or
    /// `only_by_inclusion`), so its namespace chain is climbed in the
    /// dependency view (never `via`, only `direct` for a rule producing a
    /// level of its unmapped chain).
    dep_chain: bool,
    /// WP-220 fix round 2: its key is kept and of a kind a `kept` line
    /// cannot name (not a namespace, whose `namespace` says it, but its
    /// key's parent is not a namespace or the root: a class member, a
    /// specialisation or friend keyed under its template or class, a
    /// local entity, `builtin`). Only set with `kept`.
    unfit: bool,
    /// Its mapped key's `KeyId` (WP-220 fix round 2: the entities a
    /// stale or kept count stands for are named, `Named`).
    key: Option<Digest>,
    /// Its key was formed with no cause (`false`: the key is
    /// indeterminate, as a keyless entity's is).
    keyed: bool,
}

impl Entry {
    fn is_empty(&self) -> bool {
        self.trace.is_none() && self.kept.is_none() && !self.member
    }
}

/// How a kept key's entity was found in one walk (`spec/verify.md` §9.2,
/// WP-220 fix round 2), first match wins: `Unfit`, then `Via`, then
/// `Held`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeptState {
    /// A namespace, or its key's parent is not a namespace or the root.
    Unfit,
    /// Its own key, or a level of its namespace chain, was matched by a
    /// rule: counted in that rule's `kept_via`.
    Via,
    /// Its own, unmapped key: it stayed.
    Held,
}

/// What one entity counts for ([`finish`], [`named`]): the rules it is
/// `via`, `direct` and `kept_via` for, and its kept key's index with its
/// state.
#[derive(Default)]
struct Counts {
    via: BTreeSet<usize>,
    direct: BTreeSet<usize>,
    kept_via: BTreeSet<usize>,
    kept: Option<(usize, KeptState)>,
}

/// The traces of one walk, by entity.
#[derive(Debug, Default)]
pub(crate) struct Counting {
    /// Each value with its rank (the module's doc), here and in `views`
    /// and `dep_direct`.
    entries: HashMap<DeclId, (u32, Entry)>,
    /// A dependency (or staying) namespace's own key in the owned view
    /// (`key_in` with `Some(true)`): the trace of the rules along it.
    views: HashMap<DeclId, (u32, Option<Trace>)>,
    /// A namespace's key in the dependency (unmapped) view (`unmapped` for
    /// a namespace, or `key_in` with `Some(false)`): the rule that
    /// produces it, if any (WP-144).
    dep_direct: HashMap<DeclId, (u32, Option<usize>)>,
    /// An entity's namespace in the owned view: the parent its key was
    /// formed under, when that is a namespace.
    parents: HashMap<DeclId, DeclId>,
    /// An unmapped entity's (or unmapped namespace's) parent namespace in
    /// the dependency view (WP-144).
    dep_parents: HashMap<DeclId, DeclId>,
    /// WP-622: an entity with C language linkage is a member of every
    /// namespace that declares it, and its key names none. For each of its
    /// declarations in an owned file, the namespaces around it, innermost
    /// first (none for the global namespace).
    c_homes: HashMap<DeclId, BTreeSet<Vec<DeclId>>>,
    /// The dependency namespaces that have a unit of their own in the
    /// owned view (`units::view_units`, WP-140): the rule that matched
    /// that view's key counts `via` once for each.
    view_units: BTreeSet<DeclId>,
    /// `Declared.kept`, ascending.
    kept: Vec<Digest>,
    /// WP-118: per owned entity, `R(e)` (indices into `Ownership.rebuilt`,
    /// ascending) and `D(e)` (rebuilt files, ascending); only for an
    /// entity with one of them not empty.
    through: HashMap<DeclId, (Vec<u32>, Vec<FileId>)>,
    /// WP-118: each reference to a namespace (its entity) written in a
    /// rebuilt file, with the entries of the file and its chain.
    ns_refs: HashSet<(DeclId, Vec<u32>)>,
}

impl Counting {
    /// Counting with `Declared.kept` (ascending, as `Declared` holds it).
    pub(crate) fn new(kept: &[Digest]) -> Counting {
        Counting { kept: kept.to_vec(), ..Counting::default() }
    }

    /// A computation of rank `rank` gives `e` the trace `t` (`None`: no
    /// trace).
    #[cfg(test)]
    fn record(&mut self, e: DeclId, rank: u32, t: Option<Trace>) {
        self.set(e, rank, Entry { trace: t, ..Entry::default() });
    }

    fn set(&mut self, e: DeclId, rank: u32, entry: Entry) {
        join(&mut self.entries, e, rank, entry);
    }

    /// `e`'s entry, if it has one that is not empty.
    fn entry(&self, e: DeclId) -> Option<&Entry> {
        self.entries.get(&e).map(|(_, x)| x).filter(|x| !x.is_empty())
    }

    fn kept_index_of(&self, id: &Digest) -> Option<usize> {
        self.kept.binary_search(id).ok()
    }

    /// The trace of namespace `ns`'s own key in the owned view.
    fn level(&self, ns: DeclId) -> Option<&Trace> {
        match self.views.get(&ns) {
            Some((_, t)) => t.as_ref(),
            None => self.entry(ns).and_then(|e| e.trace.as_ref()),
        }
    }
}

/// The join of [`Counting`]'s maps: `v`, written by a computation of rank
/// `rank`, replaces what `k` has if that is of a greater rank, or of the
/// same rank and less by `Ord`. Commutative, associative and idempotent:
/// what the maps end with is the same whatever the order of the writes,
/// and however many times one is repeated.
fn join<T: Ord>(map: &mut HashMap<DeclId, (u32, T)>, k: DeclId, rank: u32, v: T) {
    match map.entry(k) {
        Entry_::Vacant(x) => {
            x.insert((rank, v));
        }
        Entry_::Occupied(mut x) => {
            let (r, old) = x.get();
            if rank < *r || (rank == *r && v > *old) {
                x.insert((rank, v));
            }
        }
    }
}

/// The rank of a computation of a key entered at depth `entry_depth`
/// (the module's doc): 0 if it met no abort (`clean`).
pub(crate) fn rank(clean: bool, entry_depth: u32) -> u32 {
    if clean { 0 } else { entry_depth.saturating_add(1) }
}

/// The trace of a key under the table: the rule that matched it, or the
/// rule that produces it.
fn traced(w: &Walk<'_>, key: Key) -> (Key, Option<Trace>) {
    let (mapped, via) = w.map_rule_traced(key);
    let trace = match via {
        Some(r) => Some(Trace::Via(r)),
        None => w.rules.produces(&mapped).map(Trace::Direct),
    };
    (mapped, trace)
}

/// The last step of mapping entity `e`'s key (`RuleTable::map`), with the
/// trace kept when the walk counts rule use, at `rank` ([`rank`]). `e` is
/// owned.
pub(crate) fn map(w: &mut Walk<'_>, e: DeclId, key: Key, rank: u32, keyed: bool) -> Key {
    if w.rule_use.is_none() {
        return w.map_rule(key);
    }
    let (mapped, trace) = traced(w, key);
    let namespace = mapped.kind == KeyKind::Namespace;
    let member = !namespace && !guide_of_dependency(w, e, &mapped);
    note_c_homes(w, e, &mapped);
    let id = mapped.id();
    let kept = w.rule_use.as_ref().and_then(|c| c.kept_index_of(&id));
    let unfit = kept.is_some() && !namespace && !fit(w, e, &mapped);
    if let Some(c) = w.rule_use.as_mut() {
        let entry =
            Entry { trace, kept, namespace, member, dep_chain: false, unfit, key: Some(id), keyed };
        c.set(e, rank, entry);
    }
    mapped
}

/// Entity `e`, keyed `key`, is of a kind a `kept` line can name
/// (`spec/verify.md` §9.2, WP-220 fix round 2): its key's parent is the
/// root, or a namespace it is keyed directly under (`Walk::key_namespace`:
/// not a class member, not a specialisation or friend keyed under its
/// template or class, not a local entity, not `builtin`), or it has C
/// language linkage, whose namespaces [`note_c_homes`] records (WP-622).
/// Structural: no key is computed. Not asked of a namespace.
pub(crate) fn fit(w: &Walk<'_>, e: DeclId, key: &Key) -> bool {
    match key.parent {
        Parent::Root => true,
        Parent::CLinkage => true,
        Parent::Builtin => false,
        Parent::Unit(_) => w.key_namespace(e).is_some(),
    }
}

/// Records the namespaces around each owned declaration of `e`, an entity
/// with C language linkage ([`Counting::c_homes`]; WP-622). From the front
/// end's declaration contexts: no key is computed.
fn note_c_homes(w: &mut Walk<'_>, e: DeclId, key: &Key) {
    if key.parent != Parent::CLinkage
        || w.rule_use.as_ref().is_none_or(|c| c.c_homes.contains_key(&e))
    {
        return;
    }
    let mut homes = BTreeSet::new();
    for d in w.redecls(e) {
        if !w.in_owned_file(d) {
            continue;
        }
        let mut home = Vec::new();
        // A declaration at block scope is one of the namespace around it.
        let mut at = Some(w.ast.enclosing_namespace_by_ctx(d)).filter(|&ns| ns != w.ast.tu);
        while let Some(ns) = at
            && home.len() < CHAIN_LIMIT
        {
            home.push(w.entity(ns));
            at = w.enclosing_namespace(ns);
        }
        homes.insert(home);
    }
    if let Some(c) = w.rule_use.as_mut() {
        c.c_homes.insert(e, homes);
    }
}

/// `e` is a deduction guide whose template is a dependency entity (N29
/// `good-5`): keyed beside a template the run cannot move, it is not a
/// member a namespace rule counts. A guide of an owned template is
/// counted like any owned member, whatever scope it is in (Kiln accepts a
/// guide left in another scope than its template's, which clang 19
/// rejects: `spec/landed/verify/WP-111.md`, For Kiln). A guide whose
/// template is not found is counted.
fn guide_of_dependency(w: &mut Walk<'_>, e: DeclId, key: &Key) -> bool {
    if key.kind != KeyKind::DeductionGuide {
        return false;
    }
    match w.guide_template(e) {
        Some(t) => !w.owned(t),
        None => false,
    }
}

/// Entity `e`'s key is `key`, which no rule maps (a dependency entity,
/// `spec/verify.md` §2.1 rule 1): counted as `direct` for the rule that
/// produces it, as [`map`] counts a key no rule matches. For a namespace
/// rule's `direct` and `kept_via` (§9.2) it is counted only when it is a
/// dependency entity by the per-inclusion rule alone
/// (`Walk::only_by_inclusion`, WP-111 review F2): every declaration in a
/// file the run's files own, one entered through a read-only file. Such an
/// entity is counted as an owned member is (the observer that leaves it
/// behind is stale unless its key is kept; kept, an observer that moved
/// it is stale by `kept_via`). An entity the dependency itself declares is
/// not counted.
pub(crate) fn unmapped(w: &mut Walk<'_>, e: DeclId, key: Key, rank: u32, keyed: bool) -> Key {
    w.note_key(&key);
    if w.rule_use.is_none() {
        return key;
    }
    let namespace = key.kind == KeyKind::Namespace;
    let member =
        !namespace && (w.owned(e) || w.only_by_inclusion(e)) && !guide_of_dependency(w, e, &key);
    note_c_homes(w, e, &key);
    let produced = w.rules.produces(&key);
    let trace = produced.map(Trace::Direct);
    let id = key.id();
    let kept = w.rule_use.as_ref().and_then(|c| c.kept_index_of(&id));
    let unfit = kept.is_some() && !namespace && !fit(w, e, &key);
    if let Some(c) = w.rule_use.as_mut() {
        if namespace {
            join(&mut c.dep_direct, e, rank, produced);
        }
        let entry =
            Entry { trace, kept, namespace, member, dep_chain: true, unfit, key: Some(id), keyed };
        c.set(e, rank, entry);
    }
    key
}

/// Namespace `e`'s key in the dependency (unmapped) view (`Walk::key_in`
/// with `Some(false)`): record the rule that produces it, if any (WP-144).
///
/// It notes no match (WP-180 fix round 4, SF-D4: the call was redundant,
/// and no test could kill its removal): its one caller passes the key
/// `Walk::map_key` just returned, which noted any match of the key it was
/// given (`note_key` where no rule applies, and the key is returned
/// unchanged; `map_rule` where one does).
pub(crate) fn in_dep_view(w: &mut Walk<'_>, e: DeclId, key: &Key, rank: u32) {
    if w.rule_use.is_none() {
        return;
    }
    let produced = w.rules.produces(key);
    if let Some(c) = w.rule_use.as_mut() {
        join(&mut c.dep_direct, e, rank, produced);
    }
}

/// Namespace `e`'s key in the owned view (`Walk::key_in` with
/// `Some(true)`: a dependency or staying namespace around a mapped
/// member), mapped with its trace kept as a level of the member's chain.
pub(crate) fn in_owned_view(w: &mut Walk<'_>, e: DeclId, key: Key, rank: u32) -> Key {
    if w.rule_use.is_none() {
        return w.map_rule(key);
    }
    let (mapped, trace) = traced(w, key);
    if let Some(c) = w.rule_use.as_mut() {
        join(&mut c.views, e, rank, trace);
    }
    mapped
}

/// Dependency or staying namespace `e` has a unit under its key in the
/// owned/mapped view (`units::view_units`, WP-140, WP-144): the trace of
/// that key (`Counting::views`) counts as the namespace's own, once.
pub(crate) fn view_unit(w: &mut Walk<'_>, e: DeclId) {
    if let Some(c) = w.rule_use.as_mut() {
        c.view_units.insert(e);
    }
}

/// Entity `e`'s parent in the owned view is the namespace `ns`
/// (`Walk::namespace_parent`).
pub(crate) fn namespace_parent(w: &mut Walk<'_>, e: DeclId, ns: DeclId) {
    if let Some(c) = w.rule_use.as_mut() {
        c.parents.insert(e, ns);
    }
}

/// Unmapped entity (or unmapped namespace) `e`'s parent in the dependency
/// view is the namespace `ns` (`Walk::namespace_parent`, WP-144).
pub(crate) fn dep_namespace_parent(w: &mut Walk<'_>, e: DeclId, ns: DeclId) {
    if let Some(c) = w.rule_use.as_mut() {
        c.dep_parents.insert(e, ns);
    }
}

/// A computation of entity `e`'s key of rank `rank` ([`rank`]) formed
/// none (or stopped at the depth limit): "no trace" at that rank, which
/// leaves `e` counted for no rule unless a computation of a lesser rank
/// gave a trace. `view` is the view it was computed in: a namespace's key
/// in the owned view is forgotten as a level, its own key as the
/// entity's.
pub(crate) fn forget(w: &mut Walk<'_>, e: DeclId, view: Option<bool>, rank: u32) {
    if let Some(c) = w.rule_use.as_mut() {
        c.forget(e, view, rank);
    }
}

impl Counting {
    /// [`forget`]'s change: an empty entry, or no level in the owned view
    /// (a level forgotten is `None`, not absent, so that
    /// [`Counting::level`] does not fall back to the namespace's own
    /// entry), at `rank`.
    fn forget(&mut self, e: DeclId, view: Option<bool>, rank: u32) {
        match view {
            None => self.set(e, rank, Entry::default()),
            Some(true) => join(&mut self.views, e, rank, None),
            Some(false) => join(&mut self.dep_direct, e, rank, None),
        }
    }
}

/// The order harness's view of [`Counting`] (`wp208_tests.rs`, WP-208 fix
/// round 2, ruling 6).
#[cfg(test)]
impl Counting {
    /// Joins `o` into `self`, as the walk would have had it written the
    /// traces of both; the maps whose value is not joined (a namespace
    /// parent, `R(e)` and `D(e)`) must agree, and each disagreement is
    /// returned.
    pub(crate) fn absorb(&mut self, o: &Counting) -> Vec<String> {
        let mut conflicts = Vec::new();
        for (&e, (r, x)) in &o.entries {
            join(&mut self.entries, e, *r, x.clone());
        }
        for (&e, (r, x)) in &o.views {
            join(&mut self.views, e, *r, x.clone());
        }
        for (&e, (r, x)) in &o.dep_direct {
            join(&mut self.dep_direct, e, *r, *x);
        }
        for (name, mine, theirs) in [
            ("parents", &mut self.parents, &o.parents),
            ("dep_parents", &mut self.dep_parents, &o.dep_parents),
        ] {
            for (&e, &n) in theirs {
                if let Some(&m) = mine.get(&e)
                    && m != n
                {
                    conflicts.push(format!("{name} {e:?}: {m:?} and {n:?}"));
                }
                mine.insert(e, n);
            }
        }
        for (&e, x) in &o.through {
            if let Some(m) = self.through.get(&e)
                && m != x
            {
                conflicts.push(format!("through {e:?}: {m:?} and {x:?}"));
            }
            self.through.insert(e, x.clone());
        }
        for (&e, x) in &o.c_homes {
            if let Some(m) = self.c_homes.get(&e)
                && m != x
            {
                conflicts.push(format!("c_homes {e:?}: {m:?} and {x:?}"));
            }
            self.c_homes.insert(e, x.clone());
        }
        self.view_units.extend(o.view_units.iter().copied());
        self.ns_refs.extend(o.ns_refs.iter().cloned());
        conflicts
    }

    /// Everything `Counting` holds, ranks included, in a fixed order.
    pub(crate) fn dump(&self) -> String {
        let sorted = |m: Vec<String>| {
            let mut m = m;
            m.sort();
            m.join(";")
        };
        format!(
            "entries[{}] views[{}] dep_direct[{}] parents[{}] dep_parents[{}] c_homes[{}] view_units{:?} through[{}] ns_refs[{}] uses{:?}",
            sorted(self.entries.iter().map(|(e, x)| format!("{e:?}={x:?}")).collect()),
            sorted(self.views.iter().map(|(e, x)| format!("{e:?}={x:?}")).collect()),
            sorted(self.dep_direct.iter().map(|(e, x)| format!("{e:?}={x:?}")).collect()),
            sorted(self.parents.iter().map(|(e, x)| format!("{e:?}={x:?}")).collect()),
            sorted(self.dep_parents.iter().map(|(e, x)| format!("{e:?}={x:?}")).collect()),
            sorted(self.c_homes.iter().map(|(e, x)| format!("{e:?}={x:?}")).collect()),
            self.view_units,
            sorted(self.through.iter().map(|(e, x)| format!("{e:?}={x:?}")).collect()),
            sorted(self.ns_refs.iter().map(|x| format!("{x:?}")).collect()),
            finish_ref(self).0,
        )
    }
}

/// [`finish`] of a borrowed `Counting` (the harness's).
#[cfg(test)]
fn finish_ref(c: &Counting) -> (Vec<Use>, Vec<KeptUse>) {
    let copy = Counting {
        entries: c.entries.clone(),
        views: c.views.clone(),
        dep_direct: c.dep_direct.clone(),
        parents: c.parents.clone(),
        dep_parents: c.dep_parents.clone(),
        c_homes: c.c_homes.clone(),
        view_units: c.view_units.clone(),
        kept: c.kept.clone(),
        through: c.through.clone(),
        ns_refs: c.ns_refs.clone(),
    };
    let f = finish(Some(copy), &|e| format!("{e:?}"), &|_| false);
    (f.uses, f.kept)
}

/// The rule that made owned entity `e`'s key (WP-146 stage 1,
/// `own_lists.rs`): the rule its own key matched; else, for a member a
/// namespace rule counts (its parent a namespace), the least rule that
/// matched a level of its chain of namespaces in the owned view (the
/// rules it would count in `kept_via` were its key kept). `None` when no
/// rule did.
pub(crate) fn made_by(c: &Counting, e: DeclId) -> Option<usize> {
    let entry = c.entry(e)?;
    debug_assert!(!entry.dep_chain, "made_by called on an unmapped entry");
    if let Some(Trace::Via(r)) = entry.trace {
        return Some(r);
    }
    if !entry.member {
        return None;
    }
    chain(c, e, false).and_then(|(_, via)| via.first().copied())
}

/// The owned entities whose key a rule made ([`made_by`]): the moved
/// declarations of this image (WP-255), ascending.
pub(crate) fn moved(c: &Counting) -> Vec<DeclId> {
    let mut out: Vec<DeclId> = c
        .entries
        .iter()
        .filter(|(_, (_, e))| !e.is_empty() && !e.dep_chain)
        .map(|(&d, _)| d)
        .filter(|&d| made_by(c, d).is_some())
        .collect();
    out.sort_unstable();
    out
}

/// Owned entity `e` has `rebuilt` entries `set` on its declarations'
/// chains and files, and declarations lying in the rebuilt files `lies`
/// (WP-118 R6.4: `R(e)`, `D(e)`).
pub(crate) fn through(w: &mut Walk<'_>, e: DeclId, set: Vec<u32>, lies: Vec<FileId>) {
    if let Some(c) = w.rule_use.as_mut() {
        c.through.insert(e, (set, lies));
    }
}

/// A reference to namespace `ns` (its entity) is written in a rebuilt
/// file whose entry and chain hold the entries `set` (WP-118 R6.4).
pub(crate) fn ns_reference(w: &mut Walk<'_>, ns: DeclId, set: &[u32]) {
    if let Some(c) = w.rule_use.as_mut()
        && !set.is_empty()
    {
        c.ns_refs.insert((ns, set.to_vec()));
    }
}

/// The rules each way of one entity (WP-118 R6.4).
#[derive(Default)]
struct Ways {
    /// The rules that gave it its key.
    mapped: BTreeSet<usize>,
    /// The rules that produce the key it kept, its key not in
    /// `Declared.kept`.
    left: BTreeSet<usize>,
    /// The same, its key in `Declared.kept` or of kind `namespace`.
    left_kept: BTreeSet<usize>,
}

/// The rules each way of entity `e` (R6.4): `mapped`, its own trace
/// `Via(r)`, a member whose chain's levels `r` matched, a namespace whose
/// owned-view unit counts `via(r)`; produced, its own trace `Direct(r)` (a
/// namespace's included), a member whose chain has a level `r` produces.
fn ways(c: &Counting, e: DeclId, entry: &Entry) -> Ways {
    let mut w = Ways::default();
    let mut produced = BTreeSet::new();
    match &entry.trace {
        Some(Trace::Via(r)) => {
            w.mapped.insert(*r);
        }
        Some(Trace::Direct(r)) => {
            produced.insert(*r);
        }
        None => {}
    }
    if entry.member
        && let Some((d, v)) = chain(c, e, entry.dep_chain)
    {
        w.mapped.extend(v);
        produced.extend(d);
    }
    if c.view_units.contains(&e)
        && let Some((_, Some(Trace::Via(r)))) = c.views.get(&e)
    {
        w.mapped.insert(*r);
    }
    // A namespace is never `left` (ruling on R6.4, merge review): its own
    // `Direct` rows are accounting, in `left_kept`; its members count by
    // their own rows.
    if entry.kept.is_some() || entry.namespace {
        w.left_kept = produced;
    } else {
        w.left = produced;
    }
    w
}

/// A rule matched namespace `ns`'s own key in the owned view, or a level
/// of its chain of namespaces.
fn ns_mapped(c: &Counting, ns: DeclId) -> bool {
    let mut ns = ns;
    for _ in 0..CHAIN_LIMIT {
        if let Some(Trace::Via(_)) = c.level(ns) {
            return true;
        }
        match c.parents.get(&ns) {
            Some(&p) => ns = p,
            None => return false,
        }
    }
    false
}

/// One `declares` row of the walk (WP-118 R6.4): a rebuilt file (its
/// subject path), a rule, and how many entities declared in the file the
/// rule gave their key (`mapped`) or left on the key it produces (`left`,
/// `left_kept`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Declares {
    pub file: Vec<u8>,
    pub rule: usize,
    pub mapped: u64,
    pub left: u64,
    pub left_kept: u64,
}

/// One read-only cutter file and the non-read-only files it made read-only
/// (directly entered boundary files and/or WP-180 guard-skip tainted files),
/// for section 64 (`read_only_cuts`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CutDetail {
    /// Subject path of the read-only cutter file.
    pub file: Vec<u8>,
    /// Subject paths of non-read-only boundary files entered directly through
    /// `file`, strictly ascending.
    pub entered: Vec<Vec<u8>>,
    /// Subject paths of non-read-only files WP-180 guard-skip tainted by
    /// `file`, strictly ascending.
    pub tainted: Vec<Vec<u8>>,
}

/// What the walk says of the rebuilt files (WP-118, `Output::rebuilt`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RebuiltOutput {
    /// The entries of `Ownership.rebuilt` relied on, ascending.
    pub relied: Vec<u32>,
    /// Strictly ascending by `(file, rule)`; no row counts nothing.
    pub declares: Vec<Declares>,
    /// The subject paths of the read-only files that cut an include chain
    /// (R1.3 rule 3), strictly ascending; for the hints.
    pub cutters: Vec<Vec<u8>>,
    /// Detailed read-only cuts (cutter -> entered boundary files and WP-180
    /// tainted files), strictly ascending by `file`; for section 64.
    pub cut_details: Vec<CutDetail>,
}

/// `Output::rebuilt` (R6.4), from the traces and what `owned.rs` and
/// `ns_refs.rs` recorded; with `cutters` and `cut_details`, the walk's. Empty
/// without the accounting.
/// Files are given by their subject paths (`path`); two buffers of one
/// path (which a unit should not have) have their rows summed, which can
/// only count more.
pub(crate) fn rebuilt(
    c: Option<&Counting>,
    cutters: &BTreeSet<FileId>,
    cut_details: &BTreeMap<FileId, (BTreeSet<FileId>, BTreeSet<FileId>)>,
    path: &dyn Fn(FileId) -> Vec<u8>,
) -> RebuiltOutput {
    type PathCutMap = BTreeMap<Vec<u8>, (BTreeSet<Vec<u8>>, BTreeSet<Vec<u8>>)>;
    let Some(c) = c else { return RebuiltOutput::default() };
    let mut relied: BTreeSet<u32> = BTreeSet::new();
    let mut rows: BTreeMap<(Vec<u8>, usize), Declares> = BTreeMap::new();
    let mut paths: HashMap<FileId, Vec<u8>> = HashMap::new();
    for (e, (set, lies)) in &c.through {
        let Some(entry) = c.entry(*e) else { continue };
        let w = ways(c, *e, entry);
        if !w.mapped.is_empty() {
            relied.extend(set.iter().copied());
        }
        for &id in lies {
            let file = paths.entry(id).or_insert_with(|| path(id)).clone();
            for (rules, way) in [(&w.mapped, 0), (&w.left, 1), (&w.left_kept, 2)] {
                for &r in rules {
                    let row = rows.entry((file.clone(), r)).or_insert(Declares {
                        file: file.clone(),
                        rule: r,
                        mapped: 0,
                        left: 0,
                        left_kept: 0,
                    });
                    match way {
                        0 => row.mapped += 1,
                        1 => row.left += 1,
                        _ => row.left_kept += 1,
                    }
                }
            }
        }
    }
    for (ns, set) in &c.ns_refs {
        if ns_mapped(c, *ns) {
            relied.extend(set.iter().copied());
        }
    }
    let mut detail_map: PathCutMap = BTreeMap::new();
    for (&cutter_id, (ent, tnt)) in cut_details {
        let cp = paths.entry(cutter_id).or_insert_with(|| path(cutter_id)).clone();
        if cp.is_empty() {
            continue;
        }
        let slot = detail_map.entry(cp).or_default();
        for &id in ent {
            let fp = paths.entry(id).or_insert_with(|| path(id)).clone();
            if !fp.is_empty() {
                slot.0.insert(fp);
            }
        }
        for &id in tnt {
            let fp = paths.entry(id).or_insert_with(|| path(id)).clone();
            if !fp.is_empty() {
                slot.1.insert(fp);
            }
        }
    }
    let cut_details: Vec<CutDetail> = detail_map
        .into_iter()
        .filter(|(_, (e, t))| !e.is_empty() || !t.is_empty())
        .map(|(file, (e, t))| CutDetail {
            file,
            entered: e.into_iter().collect(),
            tainted: t.into_iter().collect(),
        })
        .collect();
    RebuiltOutput {
        relied: relied.into_iter().collect(),
        declares: rows.into_values().collect(),
        cutters: cutters
            .iter()
            .map(|&f| path(f))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect(),
        cut_details,
    }
}

/// What entity `e` counts for (`entry` its entry), the module's doc and
/// `spec/verify.md` §9.2: its own trace; for a member whose parent is a
/// namespace, the levels of its chain; for a dependency namespace with a
/// unit in the owned view, that view's trace. A kept key's entity is
/// `Unfit` (a namespace, or `entry.unfit`), else `Via` (its own key, or a
/// level of its chain, matched by a rule: those rules' `kept_via`, WP-220
/// fix round 2: for any rule kind), else `Held`; it is never `direct`.
fn counts(c: &Counting, e: DeclId, entry: &Entry) -> Counts {
    let mut out = Counts::default();
    match &entry.trace {
        Some(Trace::Via(r)) => {
            out.via.insert(*r);
        }
        // A namespace that keeps the key a rule maps another onto is
        // the merge of §2.1; its members are counted below.
        // A kept entity left on the key a rule produces is still `direct`
        // (the reader refuses that kept key, `spec/verify.md` §2 row 3a; a
        // hand-made list fails closed).
        Some(Trace::Direct(r)) if !entry.namespace => {
            out.direct.insert(*r);
        }
        Some(Trace::Direct(_)) | None => {}
    }
    let chain = levels(c, e, entry);
    match entry.kept {
        Some(k) if entry.namespace || entry.unfit => out.kept = Some((k, KeptState::Unfit)),
        Some(k) => {
            if let Some(Trace::Via(r)) = &entry.trace {
                out.kept_via.insert(*r);
            }
            if let Some((_, v)) = chain {
                out.kept_via.extend(v);
            }
            let state = if out.kept_via.is_empty() { KeptState::Held } else { KeptState::Via };
            out.kept = Some((k, state));
        }
        None => {
            if let Some((d, _)) = chain {
                out.direct.extend(d);
            }
        }
    }
    // A dependency namespace with a unit in the owned view (WP-140):
    // the rule that matched that view's key is used by it, once.
    if c.view_units.contains(&e)
        && let Some((_, Some(Trace::Via(r)))) = c.views.get(&e)
    {
        out.via.insert(*r);
    }
    out
}

/// Every entity [`finish`] and [`named`] count, with its entry: those
/// with an entry that is not empty, and a namespace with a unit in the
/// owned view and no entry of its own (its own key, unmapped, traces
/// nothing), as one with an empty entry.
fn counted(c: &Counting) -> impl Iterator<Item = (DeclId, &Entry)> {
    static EMPTY: Entry = Entry {
        trace: None,
        kept: None,
        namespace: false,
        member: false,
        dep_chain: false,
        unfit: false,
        key: None,
        keyed: false,
    };
    let viewed = c.view_units.iter().filter(|&&e| c.entry(e).is_none()).map(|&e| (e, &EMPTY));
    let entries = c.entries.iter().map(|(&e, (_, x))| (e, x)).filter(|(_, x)| !x.is_empty());
    entries.chain(viewed)
}

/// Which names' routes are no evidence that an import is used.
///
/// **Kiln workaround** (`docs/requests/kiln-workarounds.md` row 122). In
/// `this->Name::m()` with a dependent base, `Name` is looked up in the
/// object's class when the template is instantiated
/// (`[basic.lookup.qual.general]`), but Kiln gives it the route its
/// definition finds, as for an ordinary name.
struct Bypass<'a> {
    refs: &'a WrittenRefs,
    session: Option<RequalSession<'a, 'static>>,
}

impl<'a> Bypass<'a> {
    fn new(w: &Walk<'a>, pp: Option<&'a PpRecord>) -> Bypass<'a> {
        let refs = &w.ast.written_refs;
        let session = pp
            .filter(|_| !refs.ns_layout_declined())
            .map(|pp| RequalSession::new(w.ast, w.sm, pp, &NsCounterfactual::NONE));
        Bypass { refs, session }
    }

    /// Whether the lookup of `id` may happen in the class of a dependent
    /// object, by Kiln's requalification answer. That answer is for the whole
    /// written name, and only its first component is looked up there: `Name`
    /// in `t.legacy::Name::m()` is looked up in `legacy`. Where Kiln cannot
    /// be asked (no preprocessing record, a declined layout), every first
    /// component that can be such a qualifier may.
    fn may_bypass(&self, id: WrittenRefId) -> bool {
        let row = self.refs.get(id);
        if row.qualifier != RefQualifier::NONE {
            return false;
        }
        match &self.session {
            Some(session) => {
                session.projected_ref_owner(id) == Err(RequalReason::DependentMemberQualifier)
            }
            None => matches!(row.role, RefRole::Nns | RefRole::Type),
        }
    }
}

/// Read Kiln's selected routes. A candidate present in an overload set
/// is not evidence that the call chose it. A dependent call has a separate
/// selection for each instantiation.
fn selected_shadows(w: &Walk<'_>, pp: Option<&PpRecord>) -> BTreeSet<DeclId> {
    let wr = &w.ast.written_refs;
    let bypass = Bypass::new(w, pp);
    let mut selected = BTreeSet::new();
    for (id, _) in wr.iter() {
        for route in wr.routes(id) {
            if w.ast.shadow_using(route.found).is_some() && wr.route_selected(id, route) {
                let shadow = w.entity(route.found);
                if !selected.contains(&shadow) && !bypass.may_bypass(id) {
                    selected.insert(shadow);
                }
            }
        }
    }
    // No entry here is the first name of a member access on a dependent
    // object: Kiln records the member found, not its qualifier.
    for (_, spec) in wr.specs() {
        for route in wr.spec_routes(spec) {
            if w.ast.shadow_using(route.found).is_some() && wr.spec_route_selected(spec, route) {
                selected.insert(w.entity(route.found));
            }
        }
    }
    selected
}

/// Read the same entity keys and namespace traces as the agreement
/// count. Never form a new key here. A shadow's mapped key already
/// incorporates the target key, and its introducing declaration is a
/// Kiln link. A resident or unmapped target supplies no moving route.
pub(crate) fn imports(
    c: Option<&Counting>,
    w: &Walk<'_>,
    pp: Option<&PpRecord>,
) -> Vec<slip_model::agreement::CreatedImport> {
    use slip_model::agreement::CreatedImport;
    let Some(c) = c else { return Vec::new() };
    let mut selected = None;
    let mut rows = BTreeSet::new();
    for (shadow, entry) in counted(c) {
        let Some(intro) = w.ast.shadow_using(shadow) else { continue };
        let intro = w.entity(intro);
        let Some(outer) = c.entry(intro) else { continue };
        let (Some(declaration), Some(key)) = (outer.key, entry.key) else { continue };
        if !entry.keyed || !outer.keyed {
            continue;
        }
        let direct = counts(c, shadow, entry).direct;
        if direct.is_empty() {
            continue;
        }
        let selected = selected.get_or_insert_with(|| selected_shadows(w, pp));
        let moved = w.ast.using_target(shadow).and_then(|target| {
            let target = w.entity(target);
            let target_entry = c.entry(target)?;
            if !target_entry.keyed || !target_entry.member {
                return None;
            }
            // An injected enumerator has its own key under the enum.
            // Its enclosing enum carries the namespace move trace.
            let node = w.ast.decls.get(target);
            if node.kind() == DeclKind::EnumConstant {
                let owner = w.entity(node.ctx()?);
                let entry = c.entry(owner)?;
                if !entry.keyed || !entry.member || target_entry.dep_chain {
                    return None;
                }
                return chain(c, owner, entry.dep_chain);
            }
            levels(c, target, target_entry)
        });
        for rule in direct.intersection(&counts(c, intro, outer).direct) {
            rows.insert(CreatedImport {
                rule: *rule as u64,
                declaration,
                shadow: key,
                resolved: selected.contains(&shadow)
                    && moved.as_ref().is_some_and(|(_, via)| via.contains(rule)),
            });
        }
    }
    rows.into_iter().collect()
}

/// What [`finish`] gives `Output`.
#[derive(Default)]
pub(crate) struct Finished {
    /// `Output::rule_use`.
    pub(crate) uses: Vec<Use>,
    /// `Output::kept`.
    pub(crate) kept: Vec<KeptUse>,
    /// `Output::named`.
    pub(crate) named: Vec<Named>,
    /// `Output::named_more`.
    pub(crate) named_more: [u64; 3],
    /// Per rule, the counters `RuleUse::UNLISTED_ROWLESS`.
    pub(crate) rowless: Vec<Counter>,
}

/// `Output::rule_use`: one `Use` per rule with a count that is not 0,
/// sorted by rule; one `KeptUse` per key of `kept` some entity has,
/// ascending by index, counting its entities by [`KeptState`]; and the
/// entities each `direct`, `kept_via` and `unfit` count stands for (WP-220
/// fix round 2, `spec/verify.md` §9.1): per [`How`], the first
/// `RuleUse::NAMED_MAX` by `(how, rule, key, name)` (`name` gives an
/// entity's name), and how many more. The entities `rowless` tells have
/// no ownership row are listed after all others (WP-571).
pub(crate) fn finish(
    c: Option<Counting>,
    name: &dyn Fn(DeclId) -> String,
    rowless: &dyn Fn(DeclId) -> bool,
) -> Finished {
    let Some(c) = c else { return Finished::default() };
    let mut by_rule: BTreeMap<usize, Use> = BTreeMap::new();
    let mut kept: BTreeMap<usize, KeptUse> = BTreeMap::new();
    let mut named: Vec<(How, u64, Digest, bool, DeclId)> = Vec::new();
    for (e, entry) in counted(&c) {
        // Each rule counts once per entity and count.
        let n = counts(&c, e, entry);
        let key = entry.key.unwrap_or(Digest([0; 32]));
        let keyed = entry.key.is_some() && entry.keyed;
        for r in n.via {
            at(&mut by_rule, r).via += 1;
        }
        for r in n.direct {
            at(&mut by_rule, r).direct += 1;
            named.push((How::Direct, r as u64, key, keyed, e));
        }
        for r in n.kept_via {
            at(&mut by_rule, r).kept_via += 1;
            named.push((How::KeptVia, r as u64, key, keyed, e));
        }
        if let Some((k, state)) = n.kept {
            let u = kept.entry(k).or_insert(KeptUse { index: k as u64, held: 0, via: 0, unfit: 0 });
            match state {
                KeptState::Unfit => {
                    u.unfit += 1;
                    named.push((How::KeptUnfit, k as u64, key, keyed, e));
                }
                KeptState::Via => u.via += 1,
                KeptState::Held => u.held += 1,
            }
        }
    }
    let mut named: Vec<(bool, Named)> = named
        .into_iter()
        .map(|(how, rule, key, keyed, e)| {
            (rowless(e), Named { how, rule, key, keyed, name: clip(name(e)) })
        })
        .collect();
    // Two entities of one key and name each count, and each is listed.
    named.sort();
    let mut named_more = [0u64; 3];
    let mut unlisted = BTreeMap::<u64, u64>::new();
    let mut listed = [0usize; 3];
    let mut out = Vec::with_capacity(named.len().min(3 * RuleUse::NAMED_MAX));
    for (rowless, n) in named {
        let i = n.how.index();
        if listed[i] < RuleUse::NAMED_MAX {
            listed[i] += 1;
            out.push(n);
        } else {
            named_more[i] += 1;
            if rowless && n.how != How::KeptUnfit {
                *unlisted.entry(n.rule).or_default() += 1;
            }
        }
    }
    out.sort();
    let rowless = unlisted
        .into_iter()
        .map(|(rule, value)| Counter {
            name: format!("{}.{rule}", RuleUse::UNLISTED_ROWLESS),
            value,
        })
        .collect();
    Finished {
        uses: by_rule.into_values().collect(),
        kept: kept.into_values().collect(),
        named: out,
        named_more,
        rowless,
    }
}

/// `s` clipped to `RuleUse::NAME_MAX` bytes at a character boundary.
fn clip(mut s: String) -> String {
    if s.len() > RuleUse::NAME_MAX {
        let mut end = RuleUse::NAME_MAX;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
    }
    s
}

/// The `Use` of rule `r`, made with every count 0 if it has none.
fn at(by_rule: &mut BTreeMap<usize, Use>, r: usize) -> &mut Use {
    by_rule.entry(r).or_insert(Use { rule: r as u64, via: 0, direct: 0, kept_via: 0 })
}

/// For an entity whose parent is a namespace: when `dep_chain` is `false`
/// (a mapped member), climbs the owned-view parent chain and returns the
/// rules producing unmapped levels (`direct`) and matching mapped levels
/// (`via`). When `dep_chain` is `true` (an existing or `only_by_inclusion`
/// member, WP-144), climbs the dependency-view parent chain and returns
/// only the rules producing unmapped levels (`direct`, never `via`).
fn chain(c: &Counting, e: DeclId, dep_chain: bool) -> Option<(BTreeSet<usize>, BTreeSet<usize>)> {
    let (mut direct, mut via) = (BTreeSet::new(), BTreeSet::new());
    if dep_chain {
        let mut ns = *c.dep_parents.get(&e)?;
        for _ in 0..CHAIN_LIMIT {
            if let Some((_, Some(r))) = c.dep_direct.get(&ns) {
                direct.insert(*r);
            }
            match c.dep_parents.get(&ns) {
                Some(&p) => ns = p,
                None => break,
            }
        }
        return Some((direct, via));
    }
    let mut ns = *c.parents.get(&e)?;
    for _ in 0..CHAIN_LIMIT {
        match c.level(ns) {
            Some(Trace::Via(r)) => {
                via.insert(*r);
            }
            Some(Trace::Direct(r)) => {
                direct.insert(*r);
            }
            None => {}
        }
        match c.parents.get(&ns) {
            Some(&p) => ns = p,
            None => break,
        }
    }
    Some((direct, via))
}

/// The rules that produce (`direct`) and that matched (`via`) a namespace
/// around entity `e`. For a member of one namespace, its [`chain`]. For an
/// entity with C language linkage, every namespace around one of its owned
/// declarations (WP-622), so that one the rule moved and one it left both
/// count; asked of a kept one whoever owns its first declaration.
fn levels(c: &Counting, e: DeclId, entry: &Entry) -> Option<(BTreeSet<usize>, BTreeSet<usize>)> {
    let Some(homes) = c.c_homes.get(&e) else {
        return if entry.member { chain(c, e, entry.dep_chain) } else { None };
    };
    if !entry.member && entry.kept.is_none() {
        return None;
    }
    let (mut direct, mut via) = (BTreeSet::new(), BTreeSet::new());
    for ns in homes.iter().flatten() {
        match c.level(*ns) {
            Some(Trace::Via(r)) => {
                via.insert(*r);
            }
            Some(Trace::Direct(r)) => {
                direct.insert(*r);
            }
            None => {}
        }
    }
    Some((direct, via))
}

#[cfg(test)]
mod tests {
    use super::{Counting, Entry, Trace, finish};
    use slip_kiln::kiln::ast::ids::DeclId;
    use slip_model::agreement::Use;

    // `spec/verify.md` §9.1 (WP-571): the entities with no ownership row
    // are listed after the others, and the unlisted ones are counted.
    #[test]
    fn wp571_entities_with_no_row_are_listed_last() {
        let run = |rowless: usize, others: usize| {
            let mut c = Counting::default();
            for i in 0..rowless + others {
                let rule = usize::from(i % 2 == 1);
                c.record(DeclId::new(u32::try_from(i + 1).unwrap()), 0, Some(Trace::Direct(rule)));
            }
            let row = |e: DeclId| e.index() as usize <= rowless;
            finish(Some(c), &|e| format!("{}", row(e)), &row)
        };
        let others = |f: &super::Finished| f.named.iter().filter(|n| n.name == "false").count();
        let counts = |f: &super::Finished| -> Vec<_> {
            f.rowless.iter().map(|c| (c.name.clone(), c.value)).collect()
        };
        let name = |rule| format!("digest.rule_use.unlisted_rowless.{rule}");
        let few = run(60, 4);
        assert_eq!((few.named.len(), few.named_more), (64, [0; 3]));
        assert!(few.rowless.is_empty());
        let some = run(100, 4);
        assert_eq!((others(&some), some.named.len(), some.named_more), (4, 64, [40, 0, 0]));
        assert!(some.named.is_sorted());
        let total: u64 = some.rowless.iter().map(|c| c.value).sum();
        assert_eq!(total, 40);
        assert_eq!(counts(&run(2, 70)), [(name(0), 1), (name(1), 1)]);
        assert!(run(0, 70).rowless.is_empty());
        // An unfit kept key's `rule` is an index of `kept`, not a rule.
        let mut c = Counting::default();
        for i in 1..=70 {
            c.set(DeclId::new(i), 0, Entry { kept: Some(0), unfit: true, ..Entry::default() });
        }
        let unfit = finish(Some(c), &|_| String::new(), &|_| true);
        assert_eq!(unfit.named_more, [0, 0, 6]);
        assert!(unfit.rowless.is_empty());
    }

    // The trace is the one of least rank, whatever the order (WP-208 fix
    // round 2, MF-B; before, the last trace won: WP-069 review, F3), and
    // `None` at a lesser rank removes one (mutation D of WP-069, the first
    // trace wins, is the order of writes again).
    #[test]
    fn the_least_rank_wins_in_any_order() {
        let finish = |c: Option<Counting>| finish(c, &|e| format!("{e:?}"), &|_| false).uses;
        let (e, other) = (DeclId::new(1), DeclId::new(2));
        let writes = [
            (e, 3, Some(Trace::Via(0))),
            (e, 1, Some(Trace::Via(1))),
            (other, 0, Some(Trace::Direct(2))),
        ];
        for order in [[0, 1, 2], [1, 0, 2], [2, 1, 0], [1, 2, 0]] {
            let mut c = Counting::default();
            for i in order {
                let (entity, rank, trace) = writes[i].clone();
                c.record(entity, rank, trace);
            }
            assert_eq!(
                finish(Some(c)),
                [
                    Use { rule: 1, via: 1, direct: 0, kept_via: 0 },
                    Use { rule: 2, via: 0, direct: 1, kept_via: 0 },
                ],
                "{order:?}"
            );
        }

        // One rank: the greater trace, in either order.
        for (a, b) in [(Trace::Via(0), Trace::Direct(1)), (Trace::Direct(1), Trace::Via(0))] {
            let mut c = Counting::default();
            c.record(e, 5, Some(a));
            c.record(e, 5, Some(b));
            assert_eq!(finish(Some(c)), [Use { rule: 1, via: 0, direct: 1, kept_via: 0 }]);
        }

        // "No trace" of a lesser rank, before or after.
        for forget_first in [false, true] {
            let mut c = Counting::default();
            if forget_first {
                c.record(e, 0, None);
            }
            c.record(e, 7, Some(Trace::Via(0)));
            c.record(other, 0, Some(Trace::Via(0)));
            if !forget_first {
                c.record(e, 0, None);
            }
            assert_eq!(finish(Some(c)), [Use { rule: 0, via: 1, direct: 0, kept_via: 0 }]);
        }
        // Of a greater rank, it does not: the deep stop of the WP-208
        // re-check's `rule_use` reproduction.
        for forget_first in [false, true] {
            let mut c = Counting::default();
            if forget_first {
                c.record(e, 200, None);
            }
            c.record(e, 1, Some(Trace::Via(0)));
            if !forget_first {
                c.record(e, 200, None);
            }
            assert_eq!(finish(Some(c)), [Use { rule: 0, via: 1, direct: 0, kept_via: 0 }]);
        }

        let mut c = Counting::default();
        c.record(e, 0, None);
        assert_eq!(finish(Some(c)), []);
        assert_eq!(finish(None), []);
    }

    // A computation that met an abort entered at depth 0 is of a greater
    // rank than any clean one (WP-208 fix round 3, SF-C2: mutant K1, the
    // `+ 1` dropped, tied them, and the greater trace won). One is
    // possible: `alias_due` writes at depth 0 with keys in progress, so a
    // key entered there can meet a cycle.
    #[test]
    fn an_abort_at_depth_0_loses_to_a_clean_computation() {
        use super::rank;
        let e = DeclId::new(1);
        assert!(rank(false, 0) > rank(true, 0));
        assert!(rank(false, 0) > rank(true, 200));
        for clean_first in [false, true] {
            let mut c = Counting::default();
            if clean_first {
                c.record(e, rank(true, 0), Some(Trace::Via(0)));
            }
            c.record(e, rank(false, 0), Some(Trace::Direct(1)));
            if !clean_first {
                c.record(e, rank(true, 0), Some(Trace::Via(0)));
            }
            assert_eq!(
                finish(Some(c), &|e| format!("{e:?}"), &|_| false).uses,
                [Use { rule: 0, via: 1, direct: 0, kept_via: 0 }],
                "clean first: {clean_first}"
            );
        }
    }

    // A namespace's level in the owned view, forgotten, is no level: not
    // the trace it had, and not its own entry's (WP-111 review, mutant D3:
    // forgetting a view did nothing).
    #[test]
    fn a_forgotten_view_is_no_level() {
        let (ns, member) = (DeclId::new(1), DeclId::new(2));
        let mut c = Counting::default();
        c.set(ns, 1, Entry { trace: Some(Trace::Direct(3)), namespace: true, ..Entry::default() });
        c.views.insert(ns, (1, Some(Trace::Direct(0))));
        c.set(member, 0, Entry { member: true, ..Entry::default() });
        c.parents.insert(member, ns);
        assert_eq!(c.level(ns), Some(&Trace::Direct(0)));
        c.forget(ns, Some(true), 0);
        assert_eq!(c.level(ns), None);
        c.forget(ns, Some(false), 0);
        assert_eq!(c.level(ns), None);
        assert_eq!(finish(Some(c), &|e| format!("{e:?}"), &|_| false).uses, []);
        // Forgetting the dependency view clears `dep_direct` (WP-144).
        let mut c = Counting::default();
        c.dep_direct.insert(ns, (1, Some(2)));
        c.dep_parents.insert(member, ns);
        c.set(member, 0, Entry { member: true, dep_chain: true, ..Entry::default() });
        assert_eq!(
            finish(Some(c), &|e| format!("{e:?}"), &|_| false).uses,
            [Use { rule: 2, via: 0, direct: 1, kept_via: 0 }]
        );
        let mut c = Counting::default();
        c.dep_direct.insert(ns, (1, Some(2)));
        c.dep_parents.insert(member, ns);
        c.set(member, 0, Entry { member: true, dep_chain: true, ..Entry::default() });
        c.forget(ns, Some(false), 0);
        assert_eq!(finish(Some(c), &|e| format!("{e:?}"), &|_| false).uses, []);
        let mut c = Counting::default();
        c.set(member, 1, Entry { trace: Some(Trace::Via(1)), member: true, ..Entry::default() });
        c.forget(member, None, 0);
        assert_eq!(finish(Some(c), &|e| format!("{e:?}"), &|_| false).uses, []);
        // Forgotten at a greater rank, the level and the entry stay.
        let mut c = Counting::default();
        c.set(ns, 0, Entry { trace: Some(Trace::Direct(3)), namespace: true, ..Entry::default() });
        c.views.insert(ns, (0, Some(Trace::Direct(0))));
        c.forget(ns, Some(true), 9);
        c.forget(ns, None, 9);
        assert_eq!(c.level(ns), Some(&Trace::Direct(0)));
        c.views.clear();
        assert_eq!(c.level(ns), Some(&Trace::Direct(3)));
    }
}
