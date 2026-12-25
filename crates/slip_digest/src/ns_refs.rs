//! A reference to a namespace under rules (`spec/digest.md` §3.4 "A
//! reference to a namespace"; WP-141, `spec/landed/digest/WP-141.md` and
//! the ruling's addenda in `docs/wp/WP-141.md`).
//!
//! WP-140 gives a namespace that owned code and a dependency both open a
//! unit under the key of each of its **views**. A reference to such a
//! namespace has to say which key it means. Two rules:
//!
//! - **Named to find members** (R1): the scope of a using-declaration in
//!   its key, the namespace qualifier of a name left unresolved (in a
//!   stream or in a profile), and the qualifier of a concept-id. The
//!   namespace is written with the key of the part of it that held each
//!   declaration the lookup found ([`Walk::write_ns_found`]): one key is
//!   `Ref::unit`, several `Ref::views`.
//! - **Named whole** (R2): the namespace a using-directive at namespace
//!   scope nominates, and the target of a namespace alias
//!   ([`Walk::write_ns_whole`]). In an owned file the unit is written
//!   with the reading of the namespace's own key, which is `Ref::unit(k)`
//!   only if the reference is **whole for `k`**: every namespace of
//!   `E(k)` (the namespaces that hold something under `k`) is named, by
//!   the alias, or by the using-directives of the same enclosing namespace
//!   entity in the same file taken together; else `Ref::part(k, view)`.
//!   In a read-only file there is one reading, never `part`.
//!
//! Everything here is order-independent: the table of namespaces
//! ([`Table`]) is built from the AST and from ownership, not from what
//! the walk has keyed so far, so a key or a content digest computed in a
//! fresh walk (`records::key_agreement`, `query::Keys`) is the one the
//! full walk gives.
//!
//! **The guards that keep every digest where it was without two views.**
//! Under the empty table, and under a table with no rule of kind
//! `namespace`, nothing here is read ([`Walk::ns_rules`]): every reference
//! is `write_ref`'s. R1 asks for a route only when the named namespace
//! has two view keys ([`Walk::ns_view_keys`]); with one it is `write_ref`'s
//! too. R2 is asked of every whole-namespace reference under a namespace
//! rule (a namespace with one view key can share it with another one's
//! view, C3), but a namespace alone under its key is whole, and its one
//! reading is the bytes `write_ref` writes (`tests/inert.rs`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, NamespaceData};
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::kiln::source::FileId;
use slip_model::Digest;
use slip_model::agreement::Surplus;
use slip_model::digests::GroupClass;
use slip_model::keys::{Key, KeyKind, Name};

use crate::Cause;
use crate::keys::{KeyRes, Role, info};
use crate::owned::{At, Class};
use crate::refs::{REF_NONE, REF_UNIT};
use crate::stream::{Stream, UNIT_TAG};
use crate::units::REDECL_LIMIT;
use crate::walk::Walk;

/// `Ref::views`, then the count and the keys, ascending (digest §4.1).
pub(crate) const REF_VIEWS: u64 = 6;
/// `Ref::part`, then the key and the view (`true`: owned) (digest §4.1).
pub(crate) const REF_PART: u64 = 7;

/// A namespace's view key could not be formed where a reference needs it.
const NO_VIEW_KEY: Cause = Cause::Unaccounted("ref/namespace-view");

/// The bound on the namespaces a route through using-directives visits.
const ROUTE_LIMIT: usize = 4096;

/// The primary declaration of the namespace entity `d` is a member of,
/// through transparent contexts (`LinkageSpec`, `Export`) via Kiln's
/// `Ast::semantic_parent` and `Ast::primary_context`; `None` for the global
/// namespace or any non-namespace scope (WP-230).
pub(crate) fn enclosing_namespace(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let c = ast.semantic_parent(d)?;
    (ast.decls.get(c).kind() == DeclKind::Namespace).then(|| ast.primary_context(c))
}

/// What the walk keeps for this module: the table, made on first need,
/// and two counters.
#[derive(Default)]
pub(crate) struct NsRefState {
    table: Option<Arc<Table>>,
    /// Guard against re-entering `ns_table` during Pass 1 or Pass 2
    /// (WP-144 amendment 2: probes must never read `ns_table`).
    pub(crate) building: bool,
    by_key: Option<Arc<ByKey>>,
    /// `digest.ref.namespace_no_referent`: references named to find
    /// members that found nothing, written with every view key.
    pub no_referent: u64,
    /// `digest.ref.namespace_route_unknown`: found declarations whose
    /// route through the named namespace is not known (a using-declaration
    /// in it: Kiln keeps no shadow in a found set, addendum 2), each taken
    /// with every view key.
    pub route_unknown: u64,
    /// The using-directives and aliases whose written reading is
    /// `Ref::part`, with the view of the part, for their display name;
    /// filled by [`notes`].
    pub part: HashMap<DeclId, bool>,
    /// What the lookup found, for the next canonical qualifier written
    /// (`Walk::write_canonical_nns`): set by an R1 site just before it
    /// writes its qualifier, taken by that write.
    pub pending: Option<Vec<DeclId>>,
    /// When computing an alternate unit digest (`alternates`, WP-143):
    /// `write_ns_whole` for this declaration writes `Ref::unit(key)` instead
    /// of the written reading.
    pub override_whole: Option<(DeclId, Digest)>,
}

/// One namespace entity.
#[derive(Clone, Copy, Debug, Default)]
#[allow(clippy::struct_excessive_bools, reason = "independent classification bits of a namespace")]
struct NsInfo {
    /// Its own ownership (`Walk::owned`).
    owned: bool,
    /// WP-144 amendment 4: listed whole (directly or through an enclosing
    /// namespace).
    listed: bool,
    /// Probe-abort cause when `listed == false` and `listed_res` aborted.
    listed_cause: Option<Cause>,
    /// WP-144 amendment 3: listed whole, or holds an existing member or a
    /// nested namespace that stays.
    stays: bool,
    /// Probe-abort cause when `stays == false` and an aborted probe could
    /// have made `stays == true`; propagates upward to enclosing namespaces.
    stays_cause: Option<Cause>,
    /// Some declaration of it is `inline`.
    inline: bool,
    /// Its enclosing namespace entity (`None`: the global namespace, or
    /// not at namespace scope).
    parent: Option<DeclId>,
    /// By view (`[unmapped, mapped]`): a member of that view (`mapped(e)`),
    /// or a read-only opening (`!in_owned_file`) or listed namespace for
    /// `[0]`.
    member: [bool; 2],
    /// Cleanly has a member in the mapped view (`[1]`): a member whose
    /// probe succeeded as non-existing (or a C-linkage decl in an owned
    /// file under a cleanly non-listed namespace).
    clean_member_mapped: bool,
    /// By view: it holds something (A4; WP-140 review F3): a member of
    /// that view, or a nested namespace that holds something in that view,
    /// transitively. An opening alone holds nothing (unless read-only or
    /// listed).
    holds: [bool; 2],
    /// Some opening of this namespace lies in an owned file (WP-143 F3):
    /// an empty owned opening holds nothing (`holds[1]` stays `false`, so it
    /// enters no `E(k)` and writes no view unit), yet gives a dependency
    /// namespace its mapped view key for references.
    owned_opening: bool,
    /// Cleanly holds something in the mapped view (`[1]`), transitively.
    clean_holds_mapped: bool,
    /// Probe-abort cause when `holds[0] == false` and an aborted probe
    /// could have made `holds[0] == true`; propagates upward to enclosing
    /// namespaces.
    holds0_cause: Option<Cause>,
    /// Probe-abort cause when `holds[1] == true` solely due to aborted
    /// probe(s) (no clean mapped member or child); propagates upward to
    /// enclosing namespaces.
    holds1_cause: Option<Cause>,
    /// WP-144 W1 / MF1: probe-abort cause for `ns`'s own key, non-`None`
    /// only when `ns`'s own classification (`listed`, or `own_view` via
    /// `stays` when owned) depended on an aborted probe.
    probe_cause: Option<Cause>,
}

impl NsInfo {
    /// WP-144 amendment 3: the namespace's own view (`owned && !stays`):
    /// `true` for the mapped view, `false` for the unmapped (dependency)
    /// view.
    fn own_view(self) -> bool {
        self.owned && !self.stays
    }
}

/// Where a using-directive (or a namespace) is, at namespace scope.
#[derive(Clone, Copy)]
enum NsScope {
    /// The global namespace.
    Global,
    /// The namespace entity.
    In(DeclId),
}

impl NsScope {
    /// The enclosing namespace entity; `None` for the global namespace.
    fn ns(self) -> Option<DeclId> {
        match self {
            NsScope::Global => None,
            NsScope::In(n) => Some(n),
        }
    }
}

impl NsInfo {
    /// The view exists: the namespace holds something in it
    /// ([`Walk::ns_holds`], the one predicate).
    fn exists(&self, view: bool) -> bool {
        self.holds[usize::from(view)]
    }
}

/// The namespaces of the image, and the using-directives at namespace
/// scope.
struct Table {
    info: HashMap<DeclId, NsInfo>,
    /// The namespace entities, ascending by id: the order `ByKey` is made
    /// in (any order gives the same sets).
    order: Vec<DeclId>,
    /// By (enclosing namespace entity, `None` for the global one; file of
    /// the directive, `None` for no file): the namespaces nominated there.
    named: HashMap<(Option<DeclId>, Option<FileId>), BTreeSet<DeclId>>,
    /// By enclosing namespace entity: the namespaces its using-directives
    /// nominate, each with the directive's view (`true`: mapped) and any
    /// probe-abort cause from deciding that view.
    dirs: HashMap<DeclId, Vec<(DeclId, bool, Option<Cause>)>>,
    /// By namespace entity: its inline namespaces.
    inline_children: HashMap<DeclId, Vec<DeclId>>,
}

impl Table {
    /// `ns` and its inline namespace set, transitively ([namespace.def];
    /// ledger row 57).
    fn inline_set(&self, ns: DeclId) -> Vec<DeclId> {
        let mut out = vec![ns];
        let mut i = 0;
        while i < out.len() && out.len() < ROUTE_LIMIT {
            if let Some(c) = self.inline_children.get(&out[i]) {
                for &x in c {
                    if !out.contains(&x) {
                        out.push(x);
                    }
                }
            }
            i += 1;
        }
        out
    }

    /// Whether qualified lookup in `t` follows using-directives to
    /// namespace `c` ([namespace.qual]/2): `c` is in the inline set of `t`
    /// or of a namespace nominated, transitively, by the directives of
    /// one visited. `None`: the bound was reached. The route is Slip's, not
    /// the one Kiln's lookup took (ledger row 57).
    fn reaches(&self, t: DeclId, c: DeclId) -> Option<bool> {
        let mut seen: Vec<DeclId> = Vec::new();
        let mut stack = vec![t];
        while let Some(n) = stack.pop() {
            for m in self.inline_set(n) {
                if seen.contains(&m) {
                    continue;
                }
                if seen.len() >= ROUTE_LIMIT {
                    return None;
                }
                seen.push(m);
                if m == c {
                    return Some(true);
                }
                for &(x, _, _) in self.dirs.get(&m).into_iter().flatten() {
                    stack.push(x);
                }
            }
        }
        Some(false)
    }
}

/// `E(k)` for every `k`: the namespaces that hold something under it.
struct ByKey {
    map: HashMap<Digest, Vec<DeclId>>,
    /// A namespace that holds something in a view whose key cannot be
    /// formed: whether it is in some `E(k)` is not known.
    cause: Option<Cause>,
    /// Per-key probe-abort causes: a namespace whose membership in `E(k)`
    /// depended on an aborted probe (`holds0_cause` or `holds1_cause`).
    key_causes: HashMap<Digest, Cause>,
}

/// One reading of a whole-namespace reference that is not whole (the
/// notes of `spec/landed/digest/WP-141.md` §8.6), informational.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NamespacePart {
    /// The key of the unit that holds the reference (a using-directive's,
    /// a namespace alias's).
    pub unit: Digest,
    /// The view key the reading is of.
    pub key: Digest,
    /// The reading is the one written (the namespace's own key); else it
    /// is the reading of the namespace's other view key.
    pub written: bool,
    /// For each namespace of `E(key)` the reference does not name: its
    /// name as a person would write it and the subject path of the file
    /// of its first opening (empty: in no file); ascending.
    pub missing: Vec<(String, Vec<u8>)>,
}

impl NamespacePart {
    /// Human-readable note naming the namespaces of `E(key)` this reference
    /// misses and where each is first opened (`spec/verify.md` §2.1, §6.1).
    pub fn note(&self) -> String {
        let mut items = Vec::with_capacity(self.missing.len());
        for (ns, file) in &self.missing {
            if file.is_empty() {
                items.push(format!("`{ns}`"));
            } else {
                items.push(format!("`{ns}` (opened in {})", String::from_utf8_lossy(file)));
            }
        }
        format!("does not name {}", items.join(", "))
    }
}

/// An owned whole-namespace reference whose target is a dependency namespace
/// with no owned opening in this observer, while a namespace rule maps its
/// owned view to another key (`docs/wp/WP-143.md` F3), informational.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NamespaceOpening {
    /// The key of the unit that holds the reference.
    pub unit: Digest,
    /// The target namespace's name as a person would write it.
    pub namespace: String,
    /// The key the target namespace would have in the owned view.
    pub owned_key: Digest,
}

impl NamespaceOpening {
    /// Human-readable note telling the user to add the empty owned opening.
    pub fn note(&self) -> String {
        format!("add an owned opening `namespace {} {{}}` before the directives", self.namespace)
    }
}

/// What a route gives one found declaration.
enum Route {
    /// The views of the part, or parts, of the named namespace it came
    /// through.
    Views(Vec<bool>),
    /// Not known: every view key.
    Unknown,
}

impl Walk<'_> {
    /// Whether a namespace may have a second key: the table has a rule of
    /// kind `namespace`. Without one every namespace has one key in every
    /// view and every key is one namespace's.
    pub(crate) fn ns_rules(&self) -> bool {
        !self.rules.is_empty() && self.rules.rules().iter().any(|r| r.kind == KeyKind::Namespace)
    }

    /// The own view of namespace `ns` (WP-144 amendment 3): `true`
    /// (mapped) when owned and not staying, `false` (unmapped/dependency)
    /// otherwise. Without `existing` entries, identical to `Walk::owned`.
    pub(crate) fn ns_own_view(&mut self, ns: DeclId) -> bool {
        self.ns_own_view_res(ns).0
    }

    /// [`Walk::ns_own_view`], returning any probe-abort cause for `ns`.
    pub(crate) fn ns_own_view_res(&mut self, ns: DeclId) -> (bool, Option<Cause>) {
        let ns = self.entity(ns);
        if !self.has_existing() || !self.ns_rules() {
            return (self.owned(ns), None);
        }
        let table = self.ns_table();
        table
            .info
            .get(&ns)
            .map_or_else(|| (self.owned(ns), None), |i| (i.own_view(), i.probe_cause))
    }

    /// Whether namespace `ns` stays (WP-144 amendment 3): listed whole, or
    /// holds an existing member or a nested namespace that stays.
    pub(crate) fn ns_stays(&mut self, ns: DeclId) -> bool {
        if !self.has_existing() || !self.ns_rules() {
            return false;
        }
        let ns = self.entity(ns);
        let table = self.ns_table();
        table.info.get(&ns).is_some_and(|i| i.stays)
    }

    /// The key of namespace `ns` in `view`: its own key in its own view,
    /// else `Walk::view_key` (rule 2, from the point of view of a member
    /// of that view).
    fn ns_view_key(&mut self, ns: DeclId, view: bool) -> KeyRes {
        if self.ns_own_view(ns) == view { self.key(ns) } else { self.view_key(ns, view) }
    }

    /// Writes a reference to namespace `ns` in `view` (`true`: mapped,
    /// `false`: unmapped), absorbing `view_cause` if any (`spec/digest.md`
    /// §3.4, WP-209): used by stream rows that write an enclosing namespace
    /// scope (`ColdDeclData::lexical_ctx`) so the namespace is written in
    /// the same view as the entity's semantic parent chain rather than the
    /// namespace's own view.
    pub(crate) fn write_ns_in_view(
        &mut self,
        s: &mut Stream,
        ns: DeclId,
        view: bool,
        view_cause: Option<Cause>,
    ) {
        if self.probe > 0 || !self.ns_rules() || crate::local::numbering_mode(self) {
            self.write_ref(s, ns);
            return;
        }
        self.op_refs += 1;
        s.absorb(view_cause);
        let ns = self.entity(self.ast.resolve_alias(ns));
        match self.ns_view_key(ns, view) {
            KeyRes::Key { id, cause, .. } => {
                s.uv(REF_UNIT).digest(&id).absorb(cause);
                crate::units::demand(self, ns);
            }
            KeyRes::None(cause) => {
                s.uv(REF_NONE);
                s.indeterminate(cause.unwrap_or(Cause::Unaccounted("ref/no-key")));
            }
        }
    }

    /// R1: `ns` named to find members, `found` what the lookup found
    /// (`spec/digest.md` §3.4, addenda A1 and 2). With one view key (or
    /// under no namespace rule) the reference is `write_ref`'s. Else each
    /// found declaration gives the key of the part of `ns` that held it:
    /// a member of `ns` or of its inline namespace set, its own view; one
    /// reached through using-directives written there, the ownership of
    /// those directives; anything else (a using-declaration in `ns`, whose
    /// shadow Kiln does not keep) every view key, counted. Nothing found
    /// (an ill-formed name, [basic.lookup.qual]) takes every view key,
    /// counted. The keys sorted, duplicates removed: one is `Ref::unit`,
    /// two `Ref::views`.
    pub(crate) fn write_ns_found(&mut self, s: &mut Stream, ns: DeclId, found: &[DeclId]) {
        if self.probe > 0 || crate::local::numbering_mode(self) {
            self.write_ref(s, ns);
            return;
        }
        let Some((ids, cause)) = self.ns_found_ids(ns, found, true) else {
            self.write_ref(s, ns);
            return;
        };
        if let [id] = ids.as_slice() {
            s.uv(REF_UNIT).digest(id);
        } else {
            s.uv(REF_VIEWS).count(ids.len());
            for id in &ids {
                s.digest(id);
            }
        }
        s.absorb(cause);
        let ns = self.entity(self.ast.resolve_alias(ns));
        crate::units::demand(self, ns);
    }

    /// The keys R1 writes for `ns` named to find `found`, ascending and
    /// without duplicates, and the cause of the own key; `None` where the
    /// reference is `write_ref`'s (no namespace rule, or one view key).
    /// `count`: the counters are the walk's (a query does not count).
    fn ns_found_ids(
        &mut self,
        ns: DeclId,
        found: &[DeclId],
        count: bool,
    ) -> Option<(Vec<Digest>, Option<Cause>)> {
        if !self.ns_rules() {
            return None;
        }
        let ns = self.entity(self.ast.resolve_alias(ns));
        let keys = self.ns_view_keys(ns);
        if keys.len() < 2 {
            return None;
        }
        let table = self.ns_table();
        let set = table.inline_set(ns);
        let holds1_cause = table.info.get(&ns).and_then(|i| i.holds1_cause);
        let mut views: Vec<bool> = Vec::new();
        let mut route_cause: Option<Cause> = None;
        let mut every = found.is_empty();
        if every && count {
            self.ns_refs.no_referent += 1;
        }
        for &f in found {
            let (r, c) = self.route(&table, &set, f);
            route_cause = route_cause.or(c);
            match r {
                Route::Views(v) => views.extend(v),
                Route::Unknown => {
                    if count {
                        self.ns_refs.route_unknown += 1;
                    }
                    every = true;
                }
            }
        }
        // Never empty: `keys` holds both views (two keys), every known
        // route gives one, and an empty found set takes every key.
        let mut ids: Vec<Digest> =
            keys.iter().filter(|(v, _)| every || views.contains(v)).map(|&(_, id)| id).collect();
        ids.sort();
        ids.dedup();
        Some((ids, keys_cause(self, ns).or(holds1_cause).or(route_cause)))
    }

    /// The route of found declaration `f` through `set`, the named
    /// namespace's inline set (addendum 2, in its order), together with any
    /// probe-abort cause from a reaching using-directive whose view was not
    /// already shadowed by clean directives in both views.
    fn route(&mut self, table: &Table, set: &[DeclId], f: DeclId) -> (Route, Option<Cause>) {
        let ast = self.ast;
        let e = self.entity(ast.strip_shadow(f));
        let Some(c) = self.enclosing_namespace(e) else { return (Route::Unknown, None) };
        if set.contains(&c) {
            let (view, cause) = self.entity_view_res(e);
            let cause = cause.or_else(|| self.existing_state.probe_causes.get(&e).copied());
            return (Route::Views(vec![view]), cause);
        }
        let mut views = Vec::new();
        let mut clean = [false; 2];
        let mut dir_cause: Option<Cause> = None;
        for &n in set {
            for &(t, own, cause) in table.dirs.get(&n).into_iter().flatten() {
                match table.reaches(t, c) {
                    Some(true) => {
                        views.push(own);
                        if cause.is_none() {
                            clean[usize::from(own)] = true;
                        } else {
                            dir_cause = dir_cause.or(cause);
                        }
                    }
                    Some(false) => {}
                    None => return (Route::Unknown, None),
                }
            }
        }
        let cause = if clean[0] && clean[1] { None } else { dir_cause };
        if views.is_empty() { (Route::Unknown, None) } else { (Route::Views(views), cause) }
    }

    /// The namespace entity `d` is a member of, through transparent
    /// contexts (`LinkageSpec`, `Export`) via Kiln's `Ast::redecl_context`
    /// and `Ast::primary_context`; `None` for the global namespace or any
    /// other scope.
    pub(crate) fn enclosing_namespace(&self, d: DeclId) -> Option<DeclId> {
        enclosing_namespace(self.ast, d)
    }

    /// §3.4 C-linkage membership view for declaration `d` in its semantic
    /// enclosing namespace `n`: mapped iff `d` lies in an owned file and `n`
    /// is not listed whole, with any probe-abort cause from `listed_res(n)`
    /// (merging `probe_causes` when not listed).
    pub(crate) fn c_linkage_ns_view(&mut self, d: DeclId, n: DeclId) -> (bool, Option<Cause>) {
        if !self.in_owned_file(d) {
            return (false, None);
        }
        let (n_listed, n_cause) = self.listed_res(n);
        if n_listed {
            (false, None)
        } else {
            let cause = n_cause.or_else(|| self.existing_state.probe_causes.get(&n).copied());
            (true, cause)
        }
    }

    /// R2: namespace `target` named whole by `d` (a using-directive or a
    /// namespace alias) (`spec/digest.md` §3.4).
    pub(crate) fn write_ns_whole(&mut self, s: &mut Stream, d: DeclId, target: DeclId) {
        if self.probe > 0 || !self.ns_rules() || crate::local::numbering_mode(self) {
            self.write_ref(s, target);
            return;
        }
        if let Some((od, key)) = self.ns_refs.override_whole
            && od == d
        {
            let ns = self.entity(self.ast.resolve_alias(target));
            s.uv(REF_UNIT).digest(&key);
            crate::units::demand(self, ns);
            return;
        }
        let ns = self.entity(self.ast.resolve_alias(target));
        // At namespace scope only: a directive or an alias at block scope
        // written in place (`nominee.rs`) is a plain reference (digest
        // §3.4; WP-602).
        if self.directive_scope(d).is_none() {
            self.write_ref(s, ns);
            return;
        }
        // The guard, by key (Addendum 3): plain iff the namespace has one
        // view key and no other namespace holds something under it.
        if self.ns_r2_plain(ns) {
            self.write_ref(s, ns);
            return;
        }
        match self.whole_reading(d, ns) {
            Reading::Plain => self.write_ref(s, ns),
            Reading::Unit(id, cause) => {
                s.uv(REF_UNIT).digest(&id).absorb(cause);
                crate::units::demand(self, ns);
            }
            Reading::Part(id, view, cause) => {
                s.uv(REF_PART).digest(&id).bool(view).absorb(cause);
                crate::units::demand(self, ns);
            }
            Reading::None(c) => {
                s.uv(REF_NONE).indeterminate(c);
            }
        }
    }

    /// What the block-scope using-directive or alias `d` names, in its
    /// nominee unit (`nominee.rs`): the namespace `target` by its own key,
    /// or in a read-only text by the dependency view's, as at namespace
    /// scope; by `instead` when the unit is written as an alternate.
    pub(crate) fn write_block_nominee(
        &mut self,
        s: &mut Stream,
        d: DeclId,
        target: DeclId,
        instead: Option<Digest>,
    ) {
        let ns = self.entity(self.ast.resolve_alias(target));
        if let Some(id) = instead {
            s.uv(REF_UNIT).digest(&id);
            crate::units::demand(self, ns);
            return;
        }
        if self.probe > 0 || !self.ns_rules() || !self.read_only_by_path(d) {
            self.write_ref(s, ns);
            return;
        }
        match self.whole_reading(d, ns) {
            Reading::Unit(id, cause) => {
                s.uv(REF_UNIT).digest(&id).absorb(cause);
                crate::units::demand(self, ns);
            }
            Reading::None(c) => {
                s.uv(REF_NONE).indeterminate(c);
            }
            // A read-only text has no part reading.
            Reading::Plain | Reading::Part(..) => self.write_ref(s, ns),
        }
    }

    /// The reading `d`'s reference to namespace entity `ns` is written
    /// with.
    fn whole_reading(&mut self, d: DeclId, ns: DeclId) -> Reading {
        let table = self.ns_table();
        let Some(&ni) = table.info.get(&ns) else { return Reading::Plain };
        if self.read_only_by_path(d) {
            // One reading, the dependency view's (its one view key if it
            // has no dependency part); never `part`.
            if ni.own_view() && ni.exists(false) {
                return match self.view_key(ns, false) {
                    KeyRes::Key { id, cause, .. } => Reading::Unit(id, cause),
                    KeyRes::None(c) => Reading::None(c.unwrap_or(NO_VIEW_KEY)),
                };
            }
            return Reading::Plain;
        }
        self.rebuilt_reference(d, ns);
        let (id, cause) = match self.key(ns) {
            KeyRes::Key { id, cause, .. } => (id, cause),
            KeyRes::None(_) => return Reading::Plain,
        };
        let named = self.named_by(&table, d, ns);
        let by_key = self.ns_by_key();
        let by_cause = cause.or(by_key.cause).or_else(|| by_key.key_causes.get(&id).copied());
        if missing(&by_key, &id, &named).next().is_none() {
            Reading::Unit(id, by_cause)
        } else {
            Reading::Part(id, ni.own_view(), by_cause)
        }
    }

    /// The namespaces `d` names together with the other references that
    /// count for "whole": for an alias, its target alone; for a
    /// using-directive, the namespaces nominated by the using-directives
    /// of the same enclosing namespace entity in the same file (A3).
    fn named_by(&mut self, table: &Table, d: DeclId, ns: DeclId) -> BTreeSet<DeclId> {
        if self.ast.decls.get(d).kind() == DeclKind::UsingDirective
            && let Some(scope) = self.directive_scope(d).map(NsScope::ns)
        {
            let file = self.ns_file_of(d);
            if let Some(set) = table.named.get(&(scope, file)) {
                let mut set = set.clone();
                set.insert(ns);
                return set;
            }
        }
        BTreeSet::from([ns])
    }

    /// `d` is in a file that is read-only by the path of the file it is
    /// written in (its expansion location's), however that file was
    /// included (A4). A declaration in no file is not read-only here: its
    /// reference has readings, which is the conservative answer (a reading
    /// that is not whole is `part`).
    fn read_only_by_path(&mut self, d: DeclId) -> bool {
        match self.ns_file_of(d) {
            Some(f) => self.file_read_only(f),
            None => false,
        }
    }

    /// WP-118 R6.4: `d`, a reference to namespace `ns` that has readings
    /// because the file it is written in is not read-only by its own path,
    /// is recorded for `relied` when that file is rebuilt and not
    /// read-only for its inclusion: read-only, it would have had one
    /// reading. Only with the accounting on.
    fn rebuilt_reference(&mut self, d: DeclId, ns: DeclId) {
        if self.rule_use.is_none() {
            return;
        }
        let Some(f) = self.ns_file_of(d) else { return };
        if !matches!(self.file_class(f), Class::Rebuilt(_)) {
            return;
        }
        let loc = self.sm.expansion_loc(self.ast.decls.get(d).loc());
        if let Some(At::Clear { set, .. }) = self.read_only_at(loc) {
            let set = self.owned_state.sets.get(set).to_vec();
            crate::rule_use::ns_reference(self, ns, &set);
        }
    }

    /// The file of `d`'s expansion location, if it is in one.
    fn ns_file_of(&self, d: DeclId) -> Option<FileId> {
        let loc = self.ast.decls.get(d).loc();
        self.buffer_of(self.sm.expansion_loc(loc))
    }

    /// The enclosing namespace of using-directive `d`, through transparent
    /// contexts via Kiln's `Ast::semantic_parent` and `Ast::primary_context`;
    /// `None` if it is not at namespace scope.
    fn directive_scope(&self, d: DeclId) -> Option<NsScope> {
        let ast = self.ast;
        let Some(x) = ast.semantic_parent(d) else { return Some(NsScope::Global) };
        match ast.decls.get(x).kind() {
            DeclKind::TranslationUnit => Some(NsScope::Global),
            DeclKind::Namespace => Some(NsScope::In(ast.primary_context(x))),
            _ => None,
        }
    }

    /// Builds `ns_table` eagerly at depth 0 (WP-144 N1) when namespace rules
    /// are active and the table is not refused, so a table first built deep
    /// inside a walk can never bake depth-limit aborts into the shared table.
    pub(crate) fn ensure_ns_table(&mut self) {
        if self.ns_refs.table.is_none() && self.ns_rules() && self.rules.refused().is_none() {
            let _ = self.ns_table();
        }
    }

    /// The table, made on first need from every declaration of the AST,
    /// in two passes that never re-enter it (WP-144 amendment 2):
    /// 1. Namespaces (`owned`, `listed`, read-only openings).
    /// 2. Members and using-directives (probes).
    #[allow(clippy::too_many_lines, reason = "two passes over the declarations, for every table")]
    fn ns_table(&mut self) -> Arc<Table> {
        if let Some(t) = &self.ns_refs.table {
            return Arc::clone(t);
        }
        assert!(!self.ns_refs.building, "ns_table re-entered during construction");
        debug_assert_eq!(self.depth, 0, "ns_table must be built at depth 0");
        self.ns_refs.building = true;
        let ast = self.ast;
        let mut info_of: HashMap<DeclId, NsInfo> = HashMap::new();
        let mut order = Vec::new();
        let mut named: HashMap<(Option<DeclId>, Option<FileId>), BTreeSet<DeclId>> = HashMap::new();
        let mut dirs: HashMap<DeclId, Vec<(DeclId, bool, Option<Cause>)>> = HashMap::new();
        let mut seen: HashSet<DeclId> = HashSet::new();
        let ids: Vec<DeclId> = ast.decls.ids().collect();
        let mut openings_of: HashMap<DeclId, Vec<DeclId>> = HashMap::new();
        for &d in &ids {
            if ast.decls.get(d).kind() == DeclKind::Namespace {
                openings_of.entry(self.entity(d)).or_default().push(d);
            }
        }
        // Pass 1: namespaces (`owned`, `listed`, `existing_openings`, from chains alone).
        for &d in &ids {
            if ast.decls.get(d).kind() != DeclKind::Namespace {
                continue;
            }
            let e = self.entity(d);
            if info_of.contains_key(&e) {
                continue;
            }
            // WP-251: skip namespace entities whose every declaration is
            // implicit (Kiln's `hidden_namespace` around `AArch64`'s
            // `std::__va_list`, or an unextended `implicit_std` for
            // `std::align_val_t`). Even when a directive nominates an
            // implicitly-defined `std` (which clang accepts with a warning) or
            // a rule targets its key (`relocate std => …`, moving only owned
            // entities), an all-implicit namespace holds no owned entities and
            // is never split, so references to it are `Plain` in any image
            // where it is all-implicit;
            // keeping it out of `info_of` and `E(k)` prevents it from
            // polluting `E(K_std)` for a separate written `namespace std`.
            // Once any written opening extends it, `all_implicit` is `false`
            // and it stays in `E(k)`.
            if crate::units::all_implicit(self, e) {
                continue;
            }
            let owned = self.owned(e);
            let (listed, listed_cause) = self.listed_res(e);
            let (has_opening, opening_cause) = if listed {
                (false, None)
            } else {
                let ops = openings_of.get(&e).map_or(&[][..], Vec::as_slice);
                self.has_existing_opening_res(e, ops)
            };
            let stays = listed || has_opening;
            let stays_cause = if stays { None } else { listed_cause.or(opening_cause) };
            let chain = self.chain(e);
            let mut inline = false;
            if chain.len() <= REDECL_LIMIT {
                for &x in &chain {
                    if let Some(n) = ast.decls.namespace(x) {
                        inline |= n.flags & NamespaceData::INLINE != 0;
                    }
                }
            }
            let parent = self.directive_scope(e).and_then(NsScope::ns);
            // WP-144 amendment 4: a listed namespace holds in the
            // dependency view even when empty, as a read-only opening does.
            // WP-223: an owned opening listed in `Declared.existing_openings`
            // sets `stays` and `member[0]` (presence-only) without setting `listed`.
            info_of.insert(
                e,
                NsInfo {
                    owned,
                    listed,
                    listed_cause,
                    stays,
                    stays_cause,
                    inline,
                    parent,
                    member: [stays, false],
                    clean_member_mapped: false,
                    holds: [false; 2],
                    owned_opening: false,
                    clean_holds_mapped: false,
                    holds0_cause: stays_cause,
                    holds1_cause: None,
                    probe_cause: None,
                },
            );
            order.push(e);
        }
        // Addendum A4 / WP-144: a read-only opening holds, even when empty
        // (an empty owned opening is what a transform leaves behind, and
        // holds nothing). Decided per inclusion (`in_owned_file`), as
        // entity ownership is.
        // WP-143 F3: an owned opening in a file gives a dependency namespace
        // its mapped view key for references even when empty.
        for &d in &ids {
            if ast.decls.get(d).kind() == DeclKind::Namespace {
                let e = self.entity(d);
                if let Some(i) = info_of.get_mut(&e) {
                    if !self.in_owned_file(d) {
                        i.member[0] = true;
                    } else if self.ns_file_of(d).is_some() {
                        i.owned_opening = true;
                    }
                }
            }
        }
        // Pass 2: members and using-directives (probes).
        for &d in &ids {
            if crate::units::in_failed_substitution(ast, d) {
                continue;
            }
            let kind = ast.decls.get(d).kind();
            if kind == DeclKind::UsingDirective
                && let Some(scope) = self.directive_scope(d).map(NsScope::ns)
                && let Some(t) = ast.using_target(d)
            {
                let file = self.ns_file_of(d);
                let t = self.entity(ast.resolve_alias(t));
                named.entry((scope, file)).or_default().insert(t);
                if let Some(n) = scope {
                    if self.in_owned_file(d) {
                        self.rebuilt_reference(d, t);
                    }
                    let (view, dir_cause) = self.mapped_res(d);
                    record_dir(dirs.entry(n).or_default(), t, view, dir_cause);
                }
            }
            if kind == DeclKind::Namespace {
                continue;
            }
            // The ruling's members (spec/verify.md §2.1): (a) an entity,
            // declared by the source or made by the compiler; (b) a
            // content-keyed declaration that is written: the
            // using-directive an unnamed namespace implies is no member.
            match info(kind).role {
                Role::Entity(_) => {}
                Role::Content(_) if !ast.decls.get(d).has(DeclFlags::IMPLICIT) => {}
                Role::Content(_)
                | Role::Unsupported(_)
                | Role::Nothing
                | Role::Transparent
                | Role::Root
                | Role::Local
                | Role::InParent => continue,
            }
            let e = self.entity(d);
            // F1 of the second review: a C-linkage function or variable is
            // keyed under `c_linkage`, but lookup finds it as a member of
            // every namespace a declaration of it is in ([dcl.link],
            // [namespace.udir]). Counted there, per declaration, in the
            // ownership of the declaration's file (or unmapped if the
            // namespace is listed whole, WP-144 limit 5).
            if self.keyed_c_linkage(e) {
                if let Some(n) = self.enclosing_namespace(d)
                    && info_of.contains_key(&n)
                {
                    let (b, n_cause) = self.c_linkage_ns_view(d, n);
                    if let Some(i) = info_of.get_mut(&n) {
                        i.member[usize::from(b)] = true;
                        if b {
                            if let Some(c) = n_cause {
                                i.holds1_cause = i.holds1_cause.or(Some(c));
                            } else {
                                i.clean_member_mapped = true;
                            }
                        }
                    }
                }
                continue;
            }
            if !seen.insert(e) {
                continue;
            }
            let Some(n) = self.key_namespace(e) else { continue };
            if !info_of.contains_key(&n) {
                continue;
            }
            let owned_e = self.owned(e);
            let (ex_e, ex_cause) = if owned_e { self.existing_res(e) } else { (false, None) };
            let b = owned_e && !ex_e;
            if let Some(i) = info_of.get_mut(&n) {
                i.member[usize::from(b)] = true;
                if ex_e {
                    i.stays = true;
                } else if b {
                    if let Some(c) = ex_cause {
                        i.stays_cause = i.stays_cause.or(Some(c));
                        i.holds0_cause = i.holds0_cause.or(Some(c));
                        i.holds1_cause = i.holds1_cause.or(Some(c));
                    } else {
                        i.clean_member_mapped = true;
                    }
                }
            }
        }
        order.sort();
        // A4 / WP-144 amendment 3 / MF1: what a namespace holds, whether it
        // stays, and which classification bits depended on an aborted probe,
        // deepest first, so that a nested namespace's answer is known before
        // its parent's.
        let depth = |n: DeclId| {
            let mut k = 0usize;
            let mut at = info_of.get(&n).and_then(|i| i.parent);
            while let Some(p) = at {
                k += 1;
                if k > ROUTE_LIMIT {
                    break;
                }
                at = info_of.get(&p).and_then(|i| i.parent);
            }
            k
        };
        let mut by_depth: Vec<(usize, DeclId)> = order.iter().map(|&n| (depth(n), n)).collect();
        by_depth.sort_by(|a, b| b.cmp(a));
        let mut inline_children: HashMap<DeclId, Vec<DeclId>> = HashMap::new();
        for &(_, n) in &by_depth {
            let Some(mut i) = info_of.get(&n).copied() else { continue };
            i.holds[0] |= i.member[0];
            i.holds[1] |= i.member[1];
            i.clean_holds_mapped |= i.clean_member_mapped;
            // Clear any uncertainty bit that clean evidence already decided.
            if i.listed {
                i.listed_cause = None;
            }
            if i.stays {
                i.stays_cause = None;
            }
            if i.holds[0] {
                i.holds0_cause = None;
            }
            if !i.holds[1] || i.clean_holds_mapped {
                i.holds1_cause = None;
            }
            // A namespace's own key carries a probe cause iff its own
            // classification (`listed`, or `own_view` via `stays` when owned)
            // depended on an aborted probe.
            let own_view_cause = if i.owned { i.stays_cause } else { None };
            i.probe_cause = i.listed_cause.or(own_view_cause);
            info_of.insert(n, i);
            if let Some(p) = i.parent
                && let Some(pi) = info_of.get_mut(&p)
            {
                pi.holds[0] |= i.holds[0];
                pi.holds[1] |= i.holds[1];
                pi.clean_holds_mapped |= i.clean_holds_mapped;
                pi.stays |= i.stays;
                pi.stays_cause = pi.stays_cause.or(i.stays_cause);
                pi.holds0_cause = pi.holds0_cause.or(i.holds0_cause);
                pi.holds1_cause = pi.holds1_cause.or(i.holds1_cause);
                if i.inline {
                    inline_children.entry(p).or_default().push(n);
                }
            }
        }
        for v in inline_children.values_mut() {
            v.sort();
        }
        let t = Arc::new(Table { info: info_of, order, named, dirs, inline_children });
        self.ns_refs.table = Some(Arc::clone(&t));
        self.ns_refs.building = false;
        t
    }

    /// `E(k)` for every key, made on first need.
    fn ns_by_key(&mut self) -> Arc<ByKey> {
        if let Some(b) = &self.ns_refs.by_key {
            return Arc::clone(b);
        }
        let table = self.ns_table();
        let aborts = self.aborts;
        let mut map: HashMap<Digest, Vec<DeclId>> = HashMap::new();
        let mut cause = None;
        let mut key_causes: HashMap<Digest, Cause> = HashMap::new();
        for &n in &table.order {
            let Some(&ni) = table.info.get(&n) else { continue };
            for view in [false, true] {
                let holds_cause = if view { ni.holds1_cause } else { ni.holds0_cause };
                if !ni.exists(view) && holds_cause.is_none() {
                    continue;
                }
                match self.ns_view_key(n, view) {
                    KeyRes::Key { id, .. } => {
                        if ni.exists(view) {
                            let v = map.entry(id).or_default();
                            if !v.contains(&n) {
                                v.push(n);
                            }
                        }
                        if let Some(c) = holds_cause {
                            key_causes.entry(id).or_insert(c);
                        }
                    }
                    KeyRes::None(c) => cause = cause.or(Some(c.unwrap_or(NO_VIEW_KEY))),
                }
            }
        }
        let b = Arc::new(ByKey { map, cause, key_causes });
        if self.aborts == aborts {
            self.ns_refs.by_key = Some(Arc::clone(&b));
        }
        b
    }

    /// Whether namespace `n` holds something in `view` (`true`: mapped/owned):
    /// an entity of that view keyed under it, or a nested namespace that
    /// holds something in that view, transitively (A4; WP-140 review F3),
    /// together with any probe-abort cause when the existence of `view` on
    /// `n` depended on an aborted probe. Made from every declaration of the
    /// AST (`ns_table`), so it does not depend on the order the walk keys
    /// entities in. The one predicate of a view's existence: `E(k)`, R1's
    /// and R2's view keys, and `units::view_units`.
    pub(crate) fn ns_holds_res(&mut self, n: DeclId, view: bool) -> (bool, Option<Cause>) {
        let n = self.entity(n);
        let table = self.ns_table();
        table.info.get(&n).map_or((false, None), |i| {
            let c = if view { i.holds1_cause } else { i.holds0_cause };
            (i.holds[usize::from(view)], c)
        })
    }

    /// R2's guard, by key (Addendum 3): a reference to `ns` that R2
    /// covers is written plain iff `ns` has exactly one view key `k` and
    /// no other namespace entity holds something under `k` (`E(k)` is `ns`
    /// alone, or empty when `ns` holds nothing: no other reading can
    /// differ from the key). A namespace whose own key has a cause has no
    /// view key and is written plain, with that cause. When a view key of
    /// some namespace cannot be formed, whether it is `k` is not known: not
    /// plain (fails closed). Per reference; no image-wide shortcut.
    pub(crate) fn ns_r2_plain(&mut self, ns: DeclId) -> bool {
        let keys = self.ns_view_keys(ns);
        match keys.as_slice() {
            [] => true,
            [(_, k)] => {
                let by_key = self.ns_by_key();
                by_key.cause.is_none()
                    && !by_key.key_causes.contains_key(k)
                    && by_key.map.get(k).is_none_or(|v| v.iter().all(|&n| n == ns))
            }
            _ => false,
        }
    }

    /// The view keys of namespace `ns` (its own key, and its other view's
    /// where that view exists and the key differs), each with its view;
    /// for R1, A5 (`spelling.rs`) and the notes. Only keys formed without
    /// a cause; empty when its own key has one.
    pub(crate) fn ns_view_keys(&mut self, ns: DeclId) -> Vec<(bool, Digest)> {
        let ns = self.entity(ns);
        let own = match self.key(ns) {
            KeyRes::Key { id, cause: None, .. } => id,
            KeyRes::Key { .. } | KeyRes::None(_) => return Vec::new(),
        };
        let mine = self.ns_own_view(ns);
        if !self.ns_rules() {
            return vec![(mine, own)];
        }
        let table = self.ns_table();
        let Some(&ni) = table.info.get(&ns) else { return vec![(mine, own)] };
        let mut out = vec![(ni.own_view(), own)];
        let has_other = if ni.own_view() {
            ni.exists(false)
        } else {
            ni.exists(true) || (!ni.owned && !ni.listed && ni.owned_opening)
        };
        if has_other
            && let KeyRes::Key { id, cause: None, .. } = self.view_key(ns, !ni.own_view())
            && id != own
        {
            out.push((!ni.own_view(), id));
        }
        out
    }

    /// The single key R1 writes for `ns` named to find `found`, or `None`
    /// when it writes `Ref::views` or cannot form it (A5: an obligation at
    /// an R1 site holds only with that key; `spelling.rs`).
    pub(crate) fn ns_found_key(&mut self, ns: DeclId, found: &[DeclId]) -> Option<Digest> {
        match self.ns_found_ids(ns, found, false) {
            Some((ids, None)) => match ids.as_slice() {
                [id] => Some(*id),
                _ => None,
            },
            Some((_, Some(_))) => None,
            None => match self.key(self.ast.resolve_alias(ns)) {
                KeyRes::Key { id, cause: None, .. } => Some(id),
                KeyRes::Key { .. } | KeyRes::None(_) => None,
            },
        }
    }

    /// The key the reading of `d` (a using-directive or a namespace
    /// alias) is written with for its target, when that reading is whole
    /// and formed without a cause; `None` for a reading that is `part`
    /// (A5: an obligation at a whole-namespace reference holds only with a
    /// whole reading's key).
    pub(crate) fn ns_whole_key(&mut self, d: DeclId) -> Option<Digest> {
        let t = self.ast.using_target(d)?;
        let ns = self.entity(self.ast.resolve_alias(t));
        let plain = |w: &mut Self| match w.key(ns) {
            KeyRes::Key { id, cause: None, .. } => Some(id),
            KeyRes::Key { .. } | KeyRes::None(_) => None,
        };
        if !self.ns_rules() || self.directive_scope(d).is_none() || self.ns_r2_plain(ns) {
            return plain(self);
        }
        match self.whole_reading(d, ns) {
            Reading::Plain => plain(self),
            Reading::Unit(id, None) => Some(id),
            Reading::Unit(_, Some(_)) | Reading::Part(..) | Reading::None(_) => None,
        }
    }

    /// Whether `d` is a block-scope using-directive or namespace alias whose
    /// namespace has two view keys, one of them `want` and formed without a
    /// cause (A5, WP-785): its nominee unit then compares equal by either
    /// ([`nominee_alternates`]).
    pub(crate) fn ns_block_nominee_has(&mut self, d: DeclId, want: &Digest) -> bool {
        if !matches!(
            self.ast.decls.get(d).kind(),
            DeclKind::UsingDirective | DeclKind::NamespaceAlias
        )
            || self.directive_scope(d).is_some()
        {
            return false;
        }
        let Some(t) = self.ast.using_target(d) else { return false };
        let keys = self.ns_view_keys(self.ast.resolve_alias(t));
        keys.len() > 1
            && keys.iter().any(|(_, k)| k == want)
            && !self.ns_by_key().key_causes.contains_key(want)
    }
}

/// The cause the own key of `ns` was formed with, if any.
fn keys_cause(w: &mut Walk<'_>, ns: DeclId) -> Option<Cause> {
    match w.key(ns) {
        KeyRes::Key { cause, .. } => cause,
        KeyRes::None(c) => c,
    }
}

/// What a whole-namespace reference is written as.
enum Reading {
    /// As `write_ref` writes it.
    Plain,
    Unit(Digest, Option<Cause>),
    Part(Digest, bool, Option<Cause>),
    None(Cause),
}

/// The namespaces of `E(k)` that `named` does not hold.
fn missing<'b>(
    by_key: &'b ByKey,
    k: &Digest,
    named: &'b BTreeSet<DeclId>,
) -> impl Iterator<Item = DeclId> + 'b {
    by_key.map.get(k).into_iter().flatten().copied().filter(move |n| !named.contains(n))
}

/// The notes record (`Output::namespace_parts`) and the part set for the
/// display names, over the units written: for each owned using-directive
/// at namespace scope and each namespace alias, each of its target's view
/// keys whose reading is not whole. Run once, after the walk.
pub(crate) fn notes(w: &mut Walk<'_>, written: &[crate::units::Written]) -> Vec<NamespacePart> {
    if !w.ns_rules() {
        return Vec::new();
    }
    let ast = w.ast;
    let mut out = Vec::new();
    for u in written {
        let Some(d) = u.entity else { continue };
        if u.view.is_some()
            || u.resolved().is_some()
            || u.default_argument().is_some()
            || u.operands.is_some()
            || u.substitution().is_some()
        {
            continue;
        }
        let kind = ast.decls.get(d).kind();
        let whole_kind = match kind {
            DeclKind::UsingDirective => w.directive_scope(d).is_some(),
            DeclKind::NamespaceAlias => true,
            _ => false,
        };
        if !whole_kind || w.read_only_by_path(d) {
            continue;
        }
        let Some(t) = ast.using_target(d) else { continue };
        let ns = w.entity(ast.resolve_alias(t));
        let table = w.ns_table();
        let Some(&ni) = table.info.get(&ns) else { continue };
        if w.ns_r2_plain(ns) {
            // One reading (the guard of `write_ns_whole`).
            continue;
        }
        let named = w.named_by(&table, d, ns);
        let by_key = w.ns_by_key();
        let own = match w.key(ns) {
            KeyRes::Key { id, .. } => Some(id),
            KeyRes::None(_) => None,
        };
        for (_, k) in w.ns_view_keys(ns) {
            let gone: Vec<DeclId> = missing(&by_key, &k, &named).collect();
            if gone.is_empty() {
                continue;
            }
            let written_reading = Some(k) == own;
            if written_reading {
                w.ns_refs.part.insert(d, ni.own_view());
            }
            let mut miss: Vec<(String, Vec<u8>)> = gone
                .into_iter()
                .map(|m| {
                    let path = w.first_file(m).map(|f| (w.subject_path)(f)).unwrap_or_default();
                    (crate::names::display_name(ast, m), path)
                })
                .collect();
            miss.sort();
            out.push(NamespacePart {
                unit: u.key,
                key: k,
                written: written_reading,
                missing: miss,
            });
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Computes the alternates offered by each written whole-namespace
/// declaration (`spec/digest.md` §3.4, §11; WP-143), after collisions are
/// marked so an indeterminate unit never gets an alternate.
///
/// Each other view key `alt_ns_key` of the target namespace whose reading is
/// whole for `alt_ns_key` yields an alternate `(alt_key, alt_digest)` of the
/// declaration's unit. Only owned declarations (`Walk::owned`) offer
/// alternates: a declaration in a read-only file, or entered through a
/// read-only includer (F6 shape 1), has one reading and no alternate.
/// `groups::build` intersects the alternates of declarations that share a
/// `(class, file, key, digest)` (F6).
pub(crate) fn alternates(w: &mut Walk<'_>, written: &mut [crate::units::Written]) {
    if !w.ns_rules() {
        return;
    }
    let ast = w.ast;
    for u in written.iter_mut() {
        if u.cause().is_some()
            || u.class == GroupClass::Derived
            || u.view.is_some()
            || u.resolved().is_some()
            || u.default_argument().is_some()
        {
            continue;
        }
        if let Some((_, d)) = u.nominee() {
            nominee_alternates(w, u, d);
            continue;
        }
        let Some(d) = u.entity else { continue };
        let kind = ast.decls.get(d).kind();
        if !matches!(kind, DeclKind::UsingDirective | DeclKind::NamespaceAlias)
            || w.directive_scope(d).is_none()
        {
            continue;
        }
        if !w.owned(d) {
            continue;
        }
        let Some(target) = ast.using_target(d) else { continue };
        let ns = w.entity(ast.resolve_alias(target));
        if w.ns_r2_plain(ns) {
            continue;
        }
        let KeyRes::Key { id: own, cause: None, .. } = w.key(ns) else { continue };
        let by_key = w.ns_by_key();
        if by_key.cause.is_some() {
            continue;
        }
        let table = w.ns_table();
        let named = w.named_by(&table, d, ns);
        let view_keys = w.ns_view_keys(ns);
        let from = u.read.unwrap_or_else(|| crate::units::read_decl(w, d));
        for (_, alt_ns_key) in view_keys {
            if alt_ns_key == own {
                continue;
            }
            if by_key.key_causes.contains_key(&alt_ns_key) {
                continue;
            }
            if missing(&by_key, &alt_ns_key, &named).next().is_some() {
                continue;
            }
            let Some(alt) = whole_unit(w, u, d, from, alt_ns_key) else { continue };
            if alt != (u.key, u.digest) {
                u.alternates_mut().push(alt);
            }
        }
        if !u.alternates().is_empty() {
            let alts = u.alternates_mut();
            alts.sort_unstable();
            alts.dedup();
        }
    }
}

/// The alternates of the nominee unit `u` of the block-scope declaration
/// `d` (`nominee.rs`, WP-613): one for each other view key of its
/// namespace, whether or not a reading by that key is whole, since a
/// block-scope reading is never written as a part (`spec/digest.md` §3.4).
fn nominee_alternates(w: &mut Walk<'_>, u: &mut crate::units::Written, d: DeclId) {
    let kind = w.ast.decls.get(d).kind();
    if !matches!(kind, DeclKind::UsingDirective | DeclKind::NamespaceAlias)
        || w.read_only_by_path(d)
        || !w.owned(d)
    {
        return;
    }
    let Some(target) = w.ast.using_target(d) else { return };
    let ns = w.entity(w.ast.resolve_alias(target));
    let keys = w.ns_view_keys(ns);
    if keys.len() < 2 {
        return;
    }
    let by_key = w.ns_by_key();
    for (_, id) in keys {
        if by_key.key_causes.contains_key(&id) {
            continue;
        }
        if let Some(digest) = crate::nominee::naming(w, u.entity, d, id)
            && digest != u.digest
        {
            let alternate = (u.key, digest);
            u.alternates_mut().push(alternate);
        }
    }
    if !u.alternates().is_empty() {
        u.alternates_mut().sort_unstable();
    }
}

/// Write the existing unit and key with exactly one substitution: the
/// nominee's reading is `Ref::unit(alt_ns_key)`. Keep the directive's own
/// parent and all other rows. Shared by alternates and R1 identity.
fn whole_unit(
    w: &mut Walk<'_>,
    u: &crate::units::Written,
    d: DeclId,
    from: DeclId,
    alt_ns_key: Digest,
) -> Option<(Digest, Digest)> {
    let kind = w.ast.decls.get(d).kind();
    let saved_unit = w.take_unit();
    let saved_types = w.take_types();
    let saved_names = w.names_off();
    let saved_bytes = w.bytes;
    w.dropped += 1;
    w.ns_refs.override_whole = Some((from, alt_ns_key));
    let mut stream = Stream::new();
    w.decl_stream(&mut stream, from, d);
    if kind == DeclKind::NamespaceAlias {
        crate::enclosing::write(w, &mut stream, d);
    }
    crate::own_spelling::write_unit_list(w, &mut stream);
    let hashed = stream.finish(UNIT_TAG);
    w.ns_refs.override_whole = None;
    w.dropped -= 1;
    w.names_end(saved_names);
    w.restore_types(saved_types);
    w.unit = saved_unit;
    w.bytes = saved_bytes;
    if hashed.cause.is_some() {
        return None;
    }
    let alt_key = if kind == DeclKind::UsingDirective {
        let Ok((parent, None)) = w.parent_in(d, None) else { return None };
        w.map_key(
            d,
            None,
            Key {
                kind: KeyKind::UsingDirective,
                parent,
                name: Name::Content,
                disc: Some(hashed.digest),
            },
        )
        .id()
    } else {
        u.key
    };
    Some((alt_key, hashed.digest))
}

/// Every occurrence matters, including repeated directives of one key
/// and repeats introduced by including the same file more than once.
pub(crate) fn directives(
    w: &mut Walk<'_>,
    written: &[crate::units::Written],
) -> BTreeMap<Digest, Option<Vec<crate::DirectiveOccurrence>>> {
    let mut out = BTreeMap::new();
    for u in written.iter().filter(|u| u.kind == KeyKind::UsingDirective) {
        let list = out.entry(u.key).or_insert_with(|| Some(Vec::new()));
        if let Some(items) = list {
            if let Some(occurrence) = directive_occurrence(w, u) {
                items.push(occurrence);
            } else {
                *list = None;
            }
        }
    }
    out
}

fn directive_occurrence(
    w: &mut Walk<'_>,
    u: &crate::units::Written,
) -> Option<crate::DirectiveOccurrence> {
    let d = u.entity?;
    if u.cause().is_some()
        || u.class != GroupClass::Declared
        || w.ast.decls.get(d).has(DeclFlags::IMPLICIT)
    {
        return None;
    }
    w.directive_scope(d)?;
    let pos = w.sm.line_col(w.sm.expansion_loc(w.ast.decls.get(d).loc()))?;
    let file = (w.subject_path)(pos.file);
    if file.is_empty() || pos.line == 0 || pos.col == 0 {
        return None;
    }
    let site = slip_model::verdict::DirectiveSite {
        file,
        line: u64::from(pos.line),
        column: u64::from(pos.col),
    };
    let (whole, moved_parent) = if w.ns_refs.part.contains_key(&d) {
        let ns = w.entity(w.ast.resolve_alias(w.ast.using_target(d)?));
        // A rule can map a *different* namespace to the old key. Only
        // the original namespace's staying view is a dropped nomination.
        let KeyRes::Key { id, cause: None, .. } = w.key(ns) else { return None };
        let KeyRes::Key { id: staying, cause: None, .. } = w.view_key(ns, false) else {
            return None;
        };
        if id != staying {
            return None;
        }
        let (mapped, None) = w.parent_in(d, None).ok()? else { return None };
        let (raw, None) = w.parent_in(d, Some(false)).ok()? else { return None };
        (whole_unit(w, u, d, u.read?, id)?.0, mapped != raw)
    } else {
        (u.key, false)
    };
    Some(crate::DirectiveOccurrence { whole, moved_parent, site })
}

/// F3 notes (`Output::namespace_openings`, WP-143): owned whole-namespace
/// references whose target is a dependency namespace with no owned opening
/// here, where a namespace rule maps its owned view to another key and the
/// reference would be whole for that key.
pub(crate) fn openings(
    w: &mut Walk<'_>,
    written: &[crate::units::Written],
) -> Vec<NamespaceOpening> {
    if !w.ns_rules() {
        return Vec::new();
    }
    let ast = w.ast;
    let table = w.ns_table();
    let by_key = w.ns_by_key();
    let mut out = Vec::new();
    for u in written {
        let Some(d) = u.entity else { continue };
        if u.view.is_some() || u.resolved().is_some() || u.default_argument().is_some() {
            continue;
        }
        let kind = ast.decls.get(d).kind();
        if !matches!(kind, DeclKind::UsingDirective | DeclKind::NamespaceAlias)
            || w.directive_scope(d).is_none()
            || !w.owned(d)
        {
            continue;
        }
        let Some(t) = ast.using_target(d) else { continue };
        let ns = w.entity(ast.resolve_alias(t));
        let Some(&ni) = table.info.get(&ns) else { continue };
        if ni.owned || ni.listed || ni.holds[1] || ni.owned_opening {
            continue;
        }
        let KeyRes::Key { id: own, cause: None, .. } = w.key(ns) else { continue };
        let KeyRes::Key { id: owned_key, cause: None, .. } = w.view_key(ns, true) else {
            continue;
        };
        if owned_key == own {
            continue;
        }
        if by_key.cause.is_some() || by_key.key_causes.contains_key(&owned_key) {
            continue;
        }
        let named = w.named_by(&table, d, ns);
        if missing(&by_key, &owned_key, &named).next().is_some() {
            continue;
        }
        out.push(NamespaceOpening {
            unit: u.key,
            namespace: crate::names::display_name(ast, ns),
            owned_key,
        });
    }
    out.sort();
    out.dedup();
    out
}

/// Per-rule surplus reference counts (`Output::namespace_surplus`,
/// `spec/verify.md` §8, §9.4; WP-143 Item 5): owned whole-namespace
/// references that name a namespace holding both an owned part mapped by
/// rule `r` and a dependency part (the surplus, T1 and T2). Counted only
/// when `rule_use` is on; runs after counters so `digest.bytes` is untouched.
pub(crate) fn surplus(w: &mut Walk<'_>, written: &[crate::units::Written]) -> Vec<Surplus> {
    if w.rule_use.is_none() || !w.ns_rules() {
        return Vec::new();
    }
    let ast = w.ast;
    let table = w.ns_table();
    let mut counts: BTreeMap<u64, u64> = BTreeMap::new();
    for u in written {
        let Some(d) = u.entity else { continue };
        if u.view.is_some() || u.resolved().is_some() || u.default_argument().is_some() {
            continue;
        }
        let kind = ast.decls.get(d).kind();
        if !matches!(kind, DeclKind::UsingDirective | DeclKind::NamespaceAlias)
            || w.directive_scope(d).is_none()
            || !w.owned(d)
        {
            continue;
        }
        let Some(target) = ast.using_target(d) else { continue };
        let ns = w.entity(ast.resolve_alias(target));
        let Some(&ni) = table.info.get(&ns) else { continue };
        let has_mapped = ni.holds[1] || (!ni.owned && !ni.listed && ni.owned_opening);
        if !ni.holds[0] || !has_mapped {
            continue;
        }
        let (KeyRes::Key { id: dep_key, .. }, KeyRes::Key { id: own_key, .. }) =
            (w.ns_view_key(ns, false), w.ns_view_key(ns, true))
        else {
            continue;
        };
        if dep_key == own_key {
            continue;
        }
        let mut cur = Some(ns);
        let mut matched: Vec<u64> = Vec::new();
        for _ in 0..ROUTE_LIMIT {
            let Some(ns_cur) = cur else { break };
            if let Ok((key, _)) = w.compute_view_key(ns_cur, true)
                && let (_, Some(rule_idx)) = w.map_rule_traced(key)
            {
                let rule_idx = rule_idx as u64;
                if !matched.contains(&rule_idx) {
                    matched.push(rule_idx);
                }
            }
            cur = table.info.get(&ns_cur).and_then(|i| i.parent);
        }
        for rule_idx in matched {
            *counts.entry(rule_idx).or_default() += 1;
        }
    }
    counts.into_iter().map(|(rule, references)| Surplus { rule, references }).collect()
}

impl Walk<'_> {
    /// The file of the first opening of namespace entity `n` (in chain
    /// order) that is in a file.
    fn first_file(&self, n: DeclId) -> Option<FileId> {
        self.chain(n).into_iter().find_map(|x| self.ns_file_of(x))
    }
}

/// `Output::directive_nominees` (WP-255): for each using-directive unit at
/// namespace scope, its scope and the namespace it nominates, by Kiln's
/// declarations (their display names, `\0`-separated; the global scope is
/// empty), ascending. Verify pairs the pre-image directive a dropped
/// nomination removes with the post-image one it adds by this, never a
/// lookup: the two are one directive, written once in each image.
pub(crate) fn directive_nominees(
    w: &Walk<'_>,
    written: &[crate::units::Written],
) -> Vec<(Digest, String)> {
    let ast = w.ast;
    let mut out = BTreeSet::new();
    for u in written.iter().filter(|u| u.kind == KeyKind::UsingDirective) {
        let Some(d) = u.entity else { continue };
        let Some(t) = ast.using_target(d) else { continue };
        let scope = match w.directive_scope(d) {
            Some(NsScope::Global) => String::new(),
            Some(NsScope::In(x)) => crate::names::display_name(ast, x),
            None => continue,
        };
        let ns = w.entity(ast.resolve_alias(t));
        out.insert((u.key, format!("{scope}\0{}", crate::names::display_name(ast, ns))));
    }
    out.into_iter().collect()
}

/// The display name of a using-directive whose written reading is
/// `Ref::part` says which part it names (`spec/landed/digest/WP-141.md`
/// §8.6, provisional): `<using_directive legacy (the part the rule
/// leaves)>` for a namespace that is the dependency's, `(the part the
/// rule moves)` for an owned one. Applied per unit by `names::names`,
/// so that a unit's name alone is the one among the walk's (two
/// directives can share a key, one naming a part and one not).
pub(crate) fn part_name(w: &Walk<'_>, u: &crate::units::Written, name: &mut String) {
    let Some(d) = u.entity else { return };
    let Some(&owned) = w.ns_refs.part.get(&d) else { return };
    if u.view.is_some() || w.ast.decls.get(d).kind() != DeclKind::UsingDirective {
        return;
    }
    let what = if owned { " (the part the rule moves)" } else { " (the part the rule leaves)" };
    if name.ends_with('>') {
        name.insert_str(name.len() - 1, what);
    } else {
        name.push_str(what);
    }
}

/// `digest.ref.namespace_no_referent` and
/// `digest.ref.namespace_route_unknown`, each only when not 0 (so that no
/// output under a table that gives no namespace a second view changes),
/// kept sorted by name.
pub(crate) fn counters(w: &Walk<'_>, counters: &mut Vec<slip_model::Counter>) {
    for (name, value) in [
        ("digest.ref.namespace_no_referent", w.ns_refs.no_referent),
        ("digest.ref.namespace_route_unknown", w.ns_refs.route_unknown),
    ] {
        if value != 0 {
            counters.push(slip_model::Counter { name: name.to_owned(), value });
        }
    }
    counters.sort_by(|a, b| a.name.cmp(&b.name));
}

/// What the lookup of expression `e` found, for R1 at its qualifier: an
/// unresolved name's set (`UnresolvedLookupExpr.b`), a concept-id's
/// concept (A2); `None` for any other expression (its qualifier is no R1
/// site: a dependent destructor name, a dependent member).
pub(crate) fn found_of(w: &Walk<'_>, e: slip_kiln::kiln::ast::ExprId) -> Option<Vec<DeclId>> {
    found_list(w.ast, e)
}

/// [`found_of`] on an AST (for `spelling.rs`).
pub(crate) fn found_list(ast: &Ast, e: slip_kiln::kiln::ast::ExprId) -> Option<Vec<DeclId>> {
    use slip_kiln::kiln::ast::ListId;
    use slip_kiln::kiln::ast::expr::ExprKind;
    let n = ast.exprs.get(e);
    match n.kind() {
        ExprKind::UnresolvedLookupExpr => Some(
            ListId::try_new(n.b())
                .map(|l| ast.lists.iter::<DeclId>(l).collect())
                .unwrap_or_default(),
        ),
        ExprKind::ConceptSpecializationExpr => DeclId::try_new(n.a()).map(|c| vec![c]),
        _ => None,
    }
}

/// Inserts a using-directive `(target, view, cause)` into `dirs[n]`, merging
/// any probe-abort cause into an existing `(target, view)` slot so a clean
/// directive never masks an aborted directive to the same target and view.
fn record_dir(
    v: &mut Vec<(DeclId, bool, Option<Cause>)>,
    t: DeclId,
    view: bool,
    dir_cause: Option<Cause>,
) {
    if let Some(slot) = v.iter_mut().find(|(et, ev, _)| *et == t && *ev == view) {
        slot.2 = slot.2.or(dir_cause);
    } else {
        v.push((t, view, dir_cause));
    }
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::ast::DeclId;

    use super::record_dir;
    use crate::walk::TOO_DEEP;

    /// WP-144 3rd-review N6: a clean directive `(t, true, None)` followed by
    /// an aborted directive `(t, true, Some(c))` to the same target must
    /// merge `c` into the existing slot (and vice versa), never dropping it.
    #[test]
    fn record_dir_merges_probe_cause_in_both_orders() {
        let t = DeclId::try_new(1).unwrap();
        let mut clean_first = Vec::new();
        record_dir(&mut clean_first, t, true, None);
        record_dir(&mut clean_first, t, true, Some(TOO_DEEP));
        assert_eq!(clean_first, vec![(t, true, Some(TOO_DEEP))]);

        let mut aborted_first = Vec::new();
        record_dir(&mut aborted_first, t, true, Some(TOO_DEEP));
        record_dir(&mut aborted_first, t, true, None);
        assert_eq!(aborted_first, vec![(t, true, Some(TOO_DEEP))]);
    }
}
