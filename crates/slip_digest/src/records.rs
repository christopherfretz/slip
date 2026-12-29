//! Unit records (`spec/verify.md` §2.3 "Records"): for every unit of a
//! translation unit, its `KeyId`, the `Key` behind it, its kind, class and
//! name, and whether it is indeterminate. What `slip declare` resolves
//! names in. Work package WP-055.
//!
//! Trusted base only in that it must not disturb the walk: the records are
//! read after the walk has produced its `Output` (`walk::run_with`), and
//! the one function called after it that computes anything is
//! `Walk::compute_key`, whose discriminator streams are its own and are
//! hashed into no unit, and `Keys::designator`'s (`224r` §5), which reads
//! Kiln's records of the entity and its namespaces and hashes nothing. A
//! `Key` computed again is checked against the unit's `KeyId`: a record is
//! never guessed.

use std::collections::{BTreeSet, HashSet};

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::pp::PpRecord;
use slip_model::Digest;
use slip_model::declared::{ExistingLocal, ExistingOpening};
use slip_model::designator::Designator;
use slip_model::digests::GroupClass;
use slip_model::keys::{Key, KeyKind, Name, Parent, RuleTable};

use crate::keys::KeyRes;
use crate::units::Written;
use crate::walk::{self, Walk};
use crate::{Detail, Input, Options, Output};

/// One unit of an image, as `slip declare` reads it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Record {
    /// The unit's `KeyId`, as `digest` gives it under `rules`.
    pub id: Digest,
    /// The Key whose id that is; `None` for a fallback key.
    pub key: Option<Key>,
    pub kind: KeyKind,
    pub class: GroupClass,
    /// `spec/verify.md` §6.1.
    pub name: String,
    pub indeterminate: bool,
    /// Whether the unit's entity is local (WP-144: not a namespace and
    /// `!Walk::is_program_wide`): `slip declare`'s `existing` lists a local
    /// entity by `(key, file)` in `Declared.existing_local`.
    pub local: bool,
    /// For a local unit, the sorted, deduplicated subject paths of the files
    /// its declarations lie in (expansion location, matching `Walk::existing`).
    /// Empty when not local, or when a declaration is in no file (or has an
    /// empty subject path).
    pub files: Vec<Vec<u8>>,
    /// Whether the unit is **TU-local** for its unit id (`spec/model.md`
    /// §3.1, design 224r §2): not a part unit, and its entity
    /// [`crate::query::is_tu_local`] (internal linkage or in an unnamed
    /// namespace; a using-declaration in an unnamed namespace is). Every
    /// other unit's unit id is `id`.
    pub tu_local: bool,
    /// The unit's **unit id** (`spec/model.md` §3.1), from
    /// `query::unit_id_of`, the one function the fold's unit keys take
    /// theirs from (review of P-b, finding 1): `id`, or for a TU-local unit
    /// `local_unit_key(id, unit_file)`. `None` for a TU-local unit whose
    /// first declaration is in no file: nothing names it.
    pub unit_id: Option<Digest>,
    /// For a TU-local unit, the file its unit id hashes: the subject path
    /// of the expansion file of its first declaration in the translation
    /// unit (Kiln's declaration order). A header-declared `static` defined
    /// in two `.cpp` files has the header's, in both.
    pub unit_file: Option<Vec<u8>>,
    /// The unit's entity's designator (`224r` §1.1, §5), from
    /// `Keys::designator`, the function the fold's `OwnershipEntry` takes
    /// it from: what a policy name target and `slip units --name` bind by.
    /// `None` for a unit with none (§1.2: a class member, a closure, a
    /// content-keyed unit, a namespace, …).
    pub designator: Option<Designator>,
}

/// One record per unit that `digest(input, …)` has under `rules`, sorted by
/// `(id, name)`. `Err`, naming the unit, if a unit that has no fallback key
/// gets a `Key` whose id is not the unit's `KeyId`: no record is guessed.
///
/// The walk is the ordinary one (detail `none`, names asked for). Units
/// that give the same record (two copies of one content-keyed declaration,
/// two equal namespaces merged by a rule) are one record; units of one key
/// with different names or kinds (a collision) are a record each, sorted
/// further by class, kind, the flag and the `Key`.
///
/// `read_only` is the walk's ([`Options::read_only`]): under a non-empty
/// table the records are the units of the walk that has it.
pub fn records(
    input: &Input<'_>,
    rules: &RuleTable,
    read_only: crate::ReadOnly<'_>,
    existing: &[Digest],
    existing_local: &[ExistingLocal],
    existing_openings: &[ExistingOpening],
) -> Result<Vec<Record>, String> {
    let options = record_options(rules, read_only, existing, existing_local, existing_openings);
    walk::run_with(input, &options, |w, written, output| collect(w, written, &output))
}

fn record_options<'a>(
    rules: &'a RuleTable,
    read_only: crate::ReadOnly<'a>,
    existing: &'a [Digest],
    existing_local: &'a [ExistingLocal],
    existing_openings: &'a [ExistingOpening],
) -> Options<'a> {
    Options {
        rules,
        read_only,
        existing,
        existing_local,
        existing_openings,
        detail: Detail::None,
        names: true,
        rule_use: false,
        reach_net: false,
        tokens: &[],
        owned_lists: false,
        symbols: None,
    }
}

type KeyPairs = BTreeSet<(Digest, Digest)>;

/// Run the ordinary post-image digest. In a ladder judge only, retain the
/// namespace of each declaration under the migration rule, using the same
/// key, file scoping and namespace identities as the judge. A key seen on
/// both sides of a split has not moved in full. Specialisations have their
/// own semantic parent even though their key is formed under a template.
pub fn digest_with_placement(
    input: &Input<'_>,
    options: &Options<'_>,
    kept: &[Digest],
    relax: Option<crate::Relax<'_>>,
    placement: &mut std::collections::BTreeMap<Digest, bool>,
) -> Output {
    digest_with_creations(
        input,
        options,
        kept,
        relax,
        None,
        placement,
        (&[], &mut BTreeSet::new(), None),
    )
}

/// Join the declaration keys of this judgment to the unruled units of
/// the next survey, through the very same post-image entities. A key
/// without an entity cannot establish an identity across passes. `renamed`
/// takes the pair of unruled and ruled key of every unit whose two keys
/// differ, and of every unit that has the key a moving one could get. `pp`
/// is the unit's preprocessing record, as for [`crate::digest_post`].
pub fn digest_with_creations(
    input: &Input<'_>,
    options: &Options<'_>,
    kept: &[Digest],
    relax: Option<crate::Relax<'_>>,
    pp: Option<&PpRecord>,
    placement: &mut std::collections::BTreeMap<Digest, bool>,
    (created, links, mut renamed): (&[Digest], &mut KeyPairs, Option<&mut KeyPairs>),
) -> Output {
    walk::run_relaxed(input, options, kept, relax, pp, |w, written, output| {
        links.clear();
        if let Some(renamed) = &mut renamed {
            renamed.clear();
        }
        if !created.is_empty() || renamed.is_some() {
            let mut raw = crate::query::Keys::new(input);
            // The rules without their exceptions: they rename every unit at
            // a key where a mover can arrive.
            let every = crate::ReadOnly::NO_FILE;
            let mut bare =
                crate::query::Keys::with_rules(input, options.rules, every, &[], &[], &[]);
            for u in written {
                let Some(entity) = u.entity.filter(|_| !is_part(u)) else { continue };
                if created.binary_search(&u.key).is_ok()
                    && let Ok(unit) = raw.unit_id(entity)
                {
                    links.insert((u.key, unit));
                }
                if let Some(renamed) = &mut renamed
                    && let Ok(key) = raw.key_id(entity)
                    && (key != u.key || bare.key_id(entity) != Ok(key))
                {
                    renamed.insert((key, u.key));
                    // A TU-local entity has a second key, by its file.
                    if let (Some(before), Some(file)) = record_unit_id(w, u, false) {
                        renamed.insert((slip_model::migrate::local_unit_key(&key, &file), before));
                    }
                }
            }
        }
        placement.clear();
        let scope = crate::gpat::RuleScope::namespaces(options.rules.rules());
        let mut by_namespace = std::collections::HashMap::new();
        // An instantiated friend is a derived digest unit yet has its
        // own entry in the ownership fold. Retain such keys too. Only
        // the caller's owned inventory contributes to the denominator.
        for u in written {
            if u.kind == KeyKind::Namespace || is_part(u) {
                continue;
            }
            let Some(e) = u.entity else { continue };
            // A unit uses its first declaration. A block-scope function
            // or extern variable has a function as its immediate parent
            // but targets Kiln's innermost enclosing namespace.
            let Some(ns) = crate::ns_refs::enclosing_namespace(w.ast, e).or_else(|| {
                w.is_local_extern(e)
                    .then(|| w.ast.enclosing_namespace_by_ctx(e))
                    .filter(|&ns| ns != w.ast.tu)
            }) else {
                continue;
            };
            let (dest, source) = *by_namespace
                .entry(ns)
                .or_insert_with(|| scope.ns_dest_source(w.ast, options.rules, ns));
            if (dest || source)
                && let (Some(id), _) = record_unit_id(w, u, false)
            {
                // Migration roots are siblings. The fold requires a common
                // parent and RuleScope::namespaces preserves the discriminator.
                // Keep the source check explicit for every occurrence.
                placement
                    .entry(id)
                    .and_modify(|moved| *moved &= dest && !source)
                    .or_insert(dest && !source);
            }
        }
        output
    })
}

/// The part of a pre-image [`Record`] that resolves and covers a stayer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CoverRecord {
    pub id: Digest,
    pub unit_id: Option<Digest>,
    pub key: Option<(KeyKind, Parent)>,
}

/// Reads stayer records from the unruled pre image. Uses the same key and
/// unit id as [`records`], without computing names or policy designators.
pub fn cover_records(input: &Input<'_>) -> Result<Vec<CoverRecord>, String> {
    let rules = RuleTable::empty();
    let mut options = record_options(&rules, crate::ReadOnly::EVERY_FILE, &[], &[], &[]);
    options.names = false;
    walk::run_with(input, &options, |w, written, _| {
        let mut records = Vec::with_capacity(written.len());
        for u in written {
            let key = record_key(w, u, None)?.map(|k| (k.kind, k.parent));
            let (unit_id, _) = record_unit_id(w, u, is_part(u));
            records.push(CoverRecord { id: u.key, unit_id, key });
        }
        records.sort_unstable();
        records.dedup();
        Ok(records)
    })
}

/// What `slip declare` checks its `relocate` lines with
/// (`spec/verify.md` §2.3, WP-111), by unit `KeyId` under the empty table
/// (the ids [`records`] gives with no rule).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// Units whose entity is a dependency entity under the run's files
    /// (`spec/verify.md` §2.1, rule 1: no rule matches it).
    pub dependency: BTreeSet<Digest>,
    /// Units of a friend declaration of a function, or function template,
    /// in a templated class (its own entity, keyed in that class) that
    /// does not define it: such a declaration is not followed to the
    /// function's rule and needs one of its own (`spec/landed/digest/
    /// WP-103.md`, fix round 3, finding 2).
    pub undefined_friends: BTreeSet<Digest>,
    /// Units of `dependency` whose entity has C language linkage and a
    /// declaration lying in a rebuilt file (WP-118 R2.2): the message of
    /// `DependencyEntity` says so.
    pub c_linkage_rebuilt: BTreeSet<Digest>,
}

impl Facts {
    /// The facts of several images as one: each set the union, so that
    /// an entity that is a dependency entity in any observer is one
    /// (knowing less never accepts more).
    pub fn merge(&mut self, other: Facts) {
        self.dependency.extend(other.dependency);
        self.undefined_friends.extend(other.undefined_friends);
        self.c_linkage_rebuilt.extend(other.c_linkage_rebuilt);
    }
}

/// The [`Facts`] of `input` under the run's files `read_only`. The walk
/// is the one [`records`] runs under the empty table; ownership, which
/// does not depend on the table, is asked after it.
pub fn facts(input: &Input<'_>, read_only: crate::ReadOnly<'_>) -> Facts {
    let empty = RuleTable::empty();
    let options = Options {
        rules: &empty,
        read_only,
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
        detail: Detail::None,
        names: false,
        rule_use: false,
        reach_net: false,
        tokens: &[],
        owned_lists: false,
        symbols: None,
    };
    walk::run_with(input, &options, |w, written, _| {
        w.owned_state.query = true;
        let mut out = Facts::default();
        for u in written {
            let Some(e) = u.entity else { continue };
            if !w.owned(e) {
                out.dependency.insert(u.key);
                if w.chain(e).into_iter().any(|d| w.c_linkage_in_rebuilt(d)) {
                    out.c_linkage_rebuilt.insert(u.key);
                }
            }
            // A friend function or function template (a friend class
            // template keyed in its class, WP-218, declares no function).
            if w.friend_class(e).is_some()
                && w.ast.decls.get(e).kind() != DeclKind::ClassTemplate
                && !crate::units::instantiated_outside_class(w, e)
                && !defines(w, e)
            {
                out.undefined_friends.insert(u.key);
            }
        }
        out
    })
}

/// Whether a declaration of the function `e` (for a function template,
/// of its pattern) has a body.
fn defines(w: &Walk<'_>, e: DeclId) -> bool {
    let ast = w.ast;
    let f = if ast.decls.get(e).kind() == DeclKind::FunctionTemplate {
        ast.template_info(e).and_then(|i| i.pattern)
    } else {
        Some(e)
    };
    f.and_then(|f| ast.definition(f))
        .and_then(|d| ast.decls.function(d))
        .is_some_and(|x| x.body.is_some())
}

/// A property of the walk under ownership (WP-110, `spec/verify.md`
/// §2.1 rule 2), in two parts. `Ok` is the number of keys compared.
///
/// 1. **Order independence.** Every key the walk memoised (each written
///    by some stream that refers to the entity, or by the entity's own
///    unit) is computed again in a fresh walk, set up as `walk::run_with`
///    sets it up, in the reverse order of entities: a key that depended
///    on which reference asked first would differ.
/// 2. **The namespace views against an oracle.** A namespace keyed in
///    the owned view (`true`) is the key a walk with every file owned
///    (`ReadOnly::NO_FILE`) gives it, rules applied along the whole
///    chain; in the dependency view (`false`), the key of the empty
///    table, no rule anywhere on the chain. Checked for every view the
///    walk memoised and for every namespace's own key, by its own
///    ownership. A namespace the oracle does not own (a declaration in a
///    buffer that is no file: read-only under every ownership) is not
///    checked in the owned view. Under a table that holds a refused rule
///    only part 1 runs.
#[allow(
    clippy::too_many_lines,
    reason = "oracle walk, reverse replay, counterfactuals, and view checks"
)]
pub fn key_agreement(
    input: &Input<'_>,
    rules: &RuleTable,
    read_only: crate::ReadOnly<'_>,
    existing: &[Digest],
    existing_local: &[ExistingLocal],
    existing_openings: &[ExistingOpening],
) -> Result<usize, String> {
    let options = Options {
        rules,
        read_only,
        existing,
        existing_local,
        existing_openings,
        detail: Detail::None,
        names: false,
        rule_use: false,
        reach_net: false,
        tokens: &[],
        owned_lists: false,
        symbols: None,
    };
    let (memo, all_keys, views) = walk::run_with(input, &options, |w, written, _| {
        let mut memo: Vec<(DeclId, KeyRes)> = w.keys.iter().map(|(&e, &(r, _))| (e, r)).collect();
        memo.sort_by_key(|&(e, _)| e.index());
        // Include every written unit's entity even when its key was not
        // memoised in `w.keys` (e.g., an aborted probe inside its key bumped
        // `aborts`), so the counterfactual oracle checks every unit's key.
        let mut all_keys = memo.clone();
        let mut seen: HashSet<DeclId> = memo.iter().map(|&(e, _)| e).collect();
        for u in written {
            if u.view.is_none()
                && u.resolved().is_none()
                && u.default_argument().is_none()
                && let Some(e) = u.entity
                && seen.insert(e)
            {
                all_keys.push((e, w.key(e)));
            }
        }
        all_keys.sort_by_key(|&(e, _)| e.index());
        // Every namespace's own key, in its own view (WP-144: `ns_own_view`).
        let mut views: Vec<(DeclId, bool, bool, KeyRes)> = Vec::new();
        if !w.rules.is_empty() {
            for &(e, r) in &memo {
                if w.ast.decls.get(e).kind() == DeclKind::Namespace {
                    let o = w.ns_own_view(e);
                    views.push((e, o, true, r));
                }
            }
        }
        views.extend(w.owned_state.views.iter().map(|(&(n, b), &(r, _))| (n, b, false, r)));
        views.sort_by_key(|&(n, b, own, _)| (n.index(), b, own));
        (memo, all_keys, views)
    });
    let name = |e: DeclId| crate::names::entity_name(input.ast, e, KeyKind::Class);
    let mut w = fresh(input, read_only, rules, existing, existing_local, existing_openings);
    for &(e, r) in memo.iter().rev() {
        let again = w.key(e);
        if again != r {
            return Err(format!(
                "the key of {} ({e:?}) is {r:?} in the walk and {again:?} alone",
                name(e)
            ));
        }
    }
    // Under a table that holds a refused rule nothing is keyed
    // (`RuleTable::refused`): the oracle's walks would key.
    if rules.refused().is_some() {
        return Ok(memo.len());
    }
    let empty = RuleTable::empty();
    let mut all = fresh(input, crate::ReadOnly::NO_FILE, rules, &[], &[], &[]);
    let mut none = fresh(input, crate::ReadOnly::EVERY_FILE, &empty, &[], &[], &[]);
    let has_existing = !rules.is_empty()
        && (!existing.is_empty() || !existing_local.is_empty() || !existing_openings.is_empty());
    let has_aborts = if has_existing {
        check_counterfactuals(
            input,
            rules,
            read_only,
            existing,
            existing_local,
            existing_openings,
            &all_keys,
            &views,
        )?
    } else {
        false
    };
    for &(n, b, _, r) in &views {
        let expected = if b {
            if !all.owned(n) {
                continue;
            }
            all.key(n)
        } else {
            none.key(n)
        };
        let ok = if has_aborts {
            match (expected, r) {
                (
                    KeyRes::Key { id: eid, kind: ekind, cause: ec },
                    KeyRes::Key { id: rid, kind: rkind, cause: rc },
                ) => eid == rid && ekind == rkind && (ec.is_none() || rc.is_some()),
                (a, b) => a == b,
            }
        } else {
            expected == r
        };
        if !ok {
            let view = if b { "owned" } else { "dependency" };
            return Err(format!(
                "the namespace {} ({n:?}) in the {view} view is {r:?} in the walk and {expected:?} by the oracle",
                name(n)
            ));
        }
    }
    Ok(memo.len() + views.len())
}

/// Independent counterfactual oracle for WP-144 probe aborts (including
/// `KEY_CYCLE` aborts in `listed_res`, `existing_res`, and `probe_u`):
/// rebuilds `ns_table` and recomputes keys with aborted entities forced
/// not-existing (`false`), forced existing (`true`), and — when several
/// entities abort — every single-entity toggle (`only a existing`, and
/// `all except a existing` when >2 entities abort), with no cap on the
/// number of aborted entities. Requires a cause on every key or view key
/// whose `(id, kind)` (or presence) differs between the counterfactuals.
/// Returns `true` iff any probe aborted.
#[allow(clippy::too_many_arguments, reason = "oracle inputs mirroring key_agreement")]
fn check_counterfactuals(
    input: &Input<'_>,
    rules: &RuleTable,
    read_only: crate::ReadOnly<'_>,
    existing: &[Digest],
    existing_local: &[ExistingLocal],
    existing_openings: &[ExistingOpening],
    memo: &[(DeclId, KeyRes)],
    views: &[(DeclId, bool, bool, KeyRes)],
) -> Result<bool, String> {
    let name = |e: DeclId| crate::names::entity_name(input.ast, e, KeyKind::Class);
    check_counterfactuals_with(memo, views, &name, |default, flipped| {
        let mut cf = fresh_with_override(
            input,
            read_only,
            rules,
            existing,
            existing_local,
            existing_openings,
            (default, flipped),
        );
        let keys: Vec<KeyRes> = memo.iter().map(|&(e, _)| cf.key(e)).collect();
        let view_keys: Vec<Option<KeyRes>> =
            views.iter().map(|&(n, b, is_own, _)| (!is_own).then(|| cf.view_key(n, b))).collect();
        (keys, view_keys, cf.existing_state.override_hits)
    })
}

/// Core toggle-and-union driver of [`check_counterfactuals`]: runs `eval`
/// with `(false, ∅)`, `(true, ∅)`, every single-entity toggle `(false, {a})`
/// across all aborted entities (`aborted.len() > 1`), and every single-entity
/// exclusion `(true, {a})` (`aborted.len() > 2`), after unioning `cf_all`'s
/// aborted hits into `aborted`.
#[allow(clippy::type_complexity, reason = "internal counterfactual oracle evaluator")]
fn check_counterfactuals_with(
    memo: &[(DeclId, KeyRes)],
    views: &[(DeclId, bool, bool, KeyRes)],
    name: &dyn Fn(DeclId) -> String,
    mut eval: impl FnMut(bool, HashSet<DeclId>) -> (Vec<KeyRes>, Vec<Option<KeyRes>>, BTreeSet<DeclId>),
) -> Result<bool, String> {
    let (none_keys, none_views, mut aborted) = eval(false, HashSet::new());
    if aborted.is_empty() {
        return Ok(false);
    }
    let check_against =
        |label: &str, alt_keys: &[KeyRes], alt_views: &[Option<KeyRes>]| -> Result<(), String> {
            for ((&(e, r), &base), &alt) in memo.iter().zip(&none_keys).zip(alt_keys) {
                if key_identity(base) != key_identity(alt) && !key_has_cause(r) {
                    return Err(format!(
                        "counterfactual ({label}): {} ({e:?}) differs ({base:?} vs {alt:?}) \
                     but the walk's key {r:?} carries no cause",
                        name(e)
                    ));
                }
            }
            for ((&(n, b, is_own, r), base), alt) in views.iter().zip(&none_views).zip(alt_views) {
                if is_own {
                    continue;
                }
                let base = base.expect("non-own view computed");
                let alt = alt.expect("non-own view computed");
                if key_identity(base) != key_identity(alt) && !key_has_cause(r) {
                    let view = if b { "owned" } else { "dependency" };
                    return Err(format!(
                        "counterfactual ({label}): namespace {} ({n:?}) in the {view} view \
                     differs ({base:?} vs {alt:?}) but the walk's key {r:?} carries no cause",
                        name(n)
                    ));
                }
            }
            Ok(())
        };
    let (all_keys, all_views, all_hits) = eval(true, HashSet::new());
    check_against("all existing", &all_keys, &all_views)?;
    aborted.extend(all_hits.iter().copied());
    if aborted.len() > 1 {
        for &a in &aborted {
            let (keys, vkeys, _) = eval(false, HashSet::from([a]));
            check_against(&format!("{} existing", name(a)), &keys, &vkeys)?;
        }
    }
    if aborted.len() > 2 {
        for &a in &aborted {
            let (keys, vkeys, _) = eval(true, HashSet::from([a]));
            check_against(&format!("all except {} existing", name(a)), &keys, &vkeys)?;
        }
    }
    Ok(true)
}

fn key_identity(r: KeyRes) -> Option<(Digest, KeyKind)> {
    match r {
        KeyRes::Key { id, kind, .. } => Some((id, kind)),
        KeyRes::None(_) => None,
    }
}

fn key_has_cause(r: KeyRes) -> bool {
    match r {
        KeyRes::Key { cause, .. } => cause.is_some(),
        KeyRes::None(_) => true,
    }
}

/// A walk of `input` under `table`, `ro`, and `existing` lists, its units
/// collected and its locals numbered, as `key_agreement` recomputes keys in.
fn fresh<'a>(
    input: &Input<'a>,
    ro: crate::ReadOnly<'a>,
    table: &'a RuleTable,
    existing: &'a [Digest],
    existing_local: &'a [ExistingLocal],
    existing_openings: &'a [ExistingOpening],
) -> Walk<'a> {
    let mut w = Walk::new(input, table);
    w.read_only = ro;
    w.existing = existing;
    w.existing_local = existing_local;
    w.existing_openings = existing_openings;
    crate::units::collect(&mut w);
    crate::local::number_all(&mut w);
    w.ensure_ns_table();
    w
}

/// [`fresh`] with a counterfactual `probe_override` active from the start
/// (before `ensure_ns_table` runs).
fn fresh_with_override<'a>(
    input: &Input<'a>,
    ro: crate::ReadOnly<'a>,
    table: &'a RuleTable,
    existing: &'a [Digest],
    existing_local: &'a [ExistingLocal],
    existing_openings: &'a [ExistingOpening],
    probe_override: (bool, HashSet<DeclId>),
) -> Walk<'a> {
    let mut w = Walk::new(input, table);
    w.read_only = ro;
    w.existing = existing;
    w.existing_local = existing_local;
    w.existing_openings = existing_openings;
    w.existing_state.probe_override = Some(probe_override);
    crate::units::collect(&mut w);
    crate::local::number_all(&mut w);
    w.ensure_ns_table();
    w
}

fn is_part(u: &Written) -> bool {
    u.default_argument().is_some()
        || u.resolved().is_some()
        || u.operands.is_some()
        || u.substitution().is_some()
        || u.nominee().is_some()
}

fn record_unit_id(w: &mut Walk<'_>, u: &Written, part: bool) -> (Option<Digest>, Option<Vec<u8>>) {
    match u.entity {
        Some(e) if !part => match crate::query::unit_id_of(w, e, u.key) {
            Some((id, file)) => (Some(id), file),
            None => (None, None),
        },
        _ => (Some(u.key), None),
    }
}

/// A written unit's designator, whether it is TU-local, its unit id and the file
/// that id hashes (`Record::designator`, `Record::tu_local`, `Record::unit_id`,
/// `Record::unit_file`). A part unit (a resolved, `default_argument` or operand
/// unit, `demand::part_key`) is no entity of its entity's name, and a derived
/// unit (`spec/digest.md` §2.2: an implicit instantiation, an implicit special
/// member, a builtin; no declaration written in source) is no declaration of it:
/// neither has a designator (`224r` §1.2), as the fold has no ownership entry for
/// either, so that `slip units --name` lists exactly what the fold binds (§5); and
/// a part unit is never TU-local, as its unit id is its key's. Every other unit's
/// unit id is `query::unit_id_of`'s, the fold's.
fn designation(w: &mut Walk<'_>, ns_segs: &mut crate::query::NsSegs, u: &Written) -> Designation {
    let part = is_part(u);
    let designator = match u.entity {
        Some(e) if !part && u.class != GroupClass::Derived => {
            crate::query::Keys::designator_in(w, ns_segs, e)
        }
        _ => None,
    };
    let (unit_id, unit_file) = record_unit_id(w, u, part);
    let tu_local = !part && u.entity.is_some_and(|e| crate::query::is_tu_local(w.ast, w.entity(e)));
    Designation { designator, tu_local, unit_id, unit_file }
}

/// What [`designation`] gives.
struct Designation {
    designator: Option<Designator>,
    tu_local: bool,
    unit_id: Option<Digest>,
    unit_file: Option<Vec<u8>>,
}

/// `Record::local` and `Record::files` of `u`: whether its entity is not
/// program-wide, and then the files of its redeclaration chain (none when
/// a declaration is in no file or the chain is too long).
fn local_files(w: &mut Walk<'_>, u: &Written) -> (bool, Vec<Vec<u8>>) {
    match u.entity {
        Some(e) if u.kind != KeyKind::Namespace && !w.is_program_wide(e, u.kind) => {
            let chain = w.chain(e);
            let mut files = BTreeSet::new();
            if !chain.is_empty() && chain.len() <= crate::units::REDECL_LIMIT {
                for decl in chain {
                    let Some(path) = w.decl_file(decl) else {
                        files.clear();
                        break;
                    };
                    files.insert(path);
                }
            }
            (true, files.into_iter().collect())
        }
        _ => (false, Vec::new()),
    }
}

fn record_key(w: &mut Walk<'_>, u: &Written, name: Option<&str>) -> Result<Option<Key>, String> {
    let label = || name.map_or_else(|| u.key.to_string(), |name| format!("`{name}`"));
    let key = match u.entity {
        // A sentinel substitution unit (`subst.rs`): keyed under the
        // root.
        None if u.substitution().is_some() => {
            u.substitution().map(|part| crate::subst::key_of(w, None, part))
        }
        // A friend an instantiation defines, keyed under it.
        None if u.kind == KeyKind::InjectedFriend => {
            u.read.and_then(|d| crate::injected::key_of(w, d))
        }
        // The order unit: the key `units::order_unit` builds, mapped;
        // its operand unit (`operands::order`) is keyed under it.
        None => {
            let k = w.map_rule(Key {
                kind: KeyKind::Order,
                parent: Parent::Root,
                name: Name::Order,
                disc: None,
            });
            Some(crate::demand::part_key(w, k.clone(), u).unwrap_or(k))
        }
        Some(e) => match w.key(e) {
            // No key at all: the unit was written under a fallback key.
            KeyRes::None(_) => None,
            KeyRes::Key { .. } => match key_again(w, e, u.view) {
                // A resolved or `default_argument` unit is keyed
                // under its entity's key (digest-kinds §11.1, §11.4).
                Some(k) => Some(crate::demand::part_key(w, k.clone(), u).unwrap_or(k)),
                None => {
                    return Err(format!(
                        "the unit {} ({} {}) has a key, but computed again it has none",
                        label(),
                        u.kind.name(),
                        u.key
                    ));
                }
            },
        },
    };
    if let Some(k) = &key {
        let id = k.id();
        if id != u.key {
            return Err(format!(
                "the unit {} ({} {}) has a key whose id, computed again, is {id}",
                label(),
                u.kind.name(),
                u.key
            ));
        }
    }
    Ok(key)
}

fn collect(w: &mut Walk<'_>, written: &[Written], output: &Output) -> Result<Vec<Record>, String> {
    let mut out = Vec::with_capacity(written.len());
    let mut ns_segs = crate::query::NsSegs::new();
    for u in written {
        let name = name_of(w, u, output)?;
        let key = record_key(w, u, Some(&name))?;
        let (local, files) = local_files(w, u);
        let Designation { designator, tu_local, unit_id, unit_file } =
            designation(w, &mut ns_segs, u);
        out.push(Record {
            id: u.key,
            key,
            kind: u.kind,
            class: u.class,
            name,
            indeterminate: u.cause().is_some(),
            local,
            files,
            tu_local,
            unit_id,
            unit_file,
            designator,
        });
    }
    out.sort_by(|a, b| {
        (
            a.id,
            &a.name,
            a.class,
            a.kind,
            a.indeterminate,
            a.local,
            &a.files,
            a.tu_local,
            a.unit_id,
            &a.unit_file,
            &a.key,
            &a.designator,
        )
            .cmp(&(
                b.id,
                &b.name,
                b.class,
                b.kind,
                b.indeterminate,
                b.local,
                &b.files,
                b.tu_local,
                b.unit_id,
                &b.unit_file,
                &b.key,
                &b.designator,
            ))
    });
    out.dedup();
    Ok(out)
}

/// The unit's name, as `Output::names` has it: the names of the walk are
/// computed per unit, so the one of this unit is computed alone and must
/// be among them.
fn name_of(w: &Walk<'_>, u: &Written, output: &Output) -> Result<String, String> {
    let one = crate::names::names(w, std::slice::from_ref(u));
    let Some((_, name)) = one.into_iter().next() else {
        return Err(format!("the unit {} has no name", u.key));
    };
    if output
        .names
        .binary_search_by(|(k, n)| (k, n.as_str()).cmp(&(&u.key, name.as_str())))
        .is_err()
    {
        return Err(format!(
            "the name `{name}` of the unit {} is not among the walk's names",
            u.key
        ));
    }
    Ok(name)
}

/// The mapped `Key` of entity `e`, computed again inside the wrapper
/// `Walk::key` uses: the depth guard, the entity marked in progress, the
/// unit's state put aside, `in_key`, and the entity's representative as
/// the declaration read. `None` when it has none (or the depth guard
/// refuses).
///
/// A namespace's unit in a view that is not its own (`view`,
/// `units::view_units`, WP-140) has the key of that view, computed again
/// the same way.
pub(crate) fn key_again(w: &mut Walk<'_>, d: DeclId, view: Option<bool>) -> Option<Key> {
    let e = w.entity(d);
    if !w.enter() {
        return None;
    }
    let fresh = w.keys_in_progress.insert(e);
    let saved = w.take_unit();
    w.in_key += 1;
    let r = w.representative(e);
    let computed = match view {
        None => w.compute_key(r),
        Some(owned_view) => w.compute_view_key(r, owned_view),
    };
    w.in_key -= 1;
    w.unit = saved;
    if fresh {
        w.keys_in_progress.remove(e);
    }
    w.leave();
    computed.ok().map(|(key, _)| w.map_key(e, view, key))
}

#[cfg(test)]
mod tests {
    //! digest §10, `spec/verify.md` §2.3 `Fallback`: no source in the pair
    //! tests gives a unit a fallback key (the walk keys every unit it
    //! writes), so the case is made as `tests::a_unit_without_a_key_is_kept`
    //! makes it: the key of `m` is put in the memo as none.

    use slip_kiln::kiln::ast::DeclId;
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::ast::names::DeclNameView;
    use slip_model::digests::Digests;
    use slip_model::keys::{Key, KeyKind, Name, Parent, RuleTable};

    use super::collect;
    use crate::keys::KeyRes;
    use crate::units::{self, UnitClass};
    use crate::walk::Walk;
    use crate::{Cause, Input, Output};

    fn named(w: &Walk<'_>, name: &str, kind: DeclKind) -> DeclId {
        let ast = w.ast;
        let found = ast.decls.ids().find(|&d| {
            let n = ast.decls.get(d);
            let is = matches!(ast.names.view(n.name()), DeclNameView::Identifier(s) if ast.symbols().as_str(s) == name);
            n.kind() == kind && is
        });
        found.expect("the declaration")
    }

    /// Parses `struct S { int m; };`, writes the units of `m` and `S`, and
    /// gives `f` the walk, the ids of `S` and `m`, and the written units.
    fn with_units<R>(
        f: impl FnOnce(&mut Walk<'_>, [DeclId; 2], &mut Vec<units::Written>) -> R,
    ) -> R {
        let files = [("main.cpp", "struct S { int m; };\n")];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let mut w = Walk::new(&input, &rules);
                let s = w.entity(named(&w, "S", DeclKind::CXXRecord));
                let m = w.entity(named(&w, "m", DeclKind::Field));
                let mut written = Vec::new();
                f(&mut w, [s, m], &mut written)
            },
        )
        .expect("the snippet parses")
    }

    fn output_of(w: &Walk<'_>, written: &[units::Written]) -> Output {
        let mut names = crate::names::names(w, written);
        names.sort();
        Output {
            symbols: Vec::new(),
            owners: slip_model::migrate::symbols::Owners::default(),
            digests: Digests {
                scheme: 0,
                tu: slip_model::Digest([0; 32]),
                groups: Vec::new(),
                alt: None,
            },
            counters: Vec::new(),
            causes: Vec::new(),
            all_causes: Vec::new(),
            outcome_keys: Vec::new(),
            nomination_keys: Vec::new(),
            nomination_witnesses: Vec::new(),
            directive_nominees: Vec::new(),
            directives: std::collections::BTreeMap::new(),
            aliases: std::collections::BTreeMap::new(),
            names,
            rule_use: Vec::new(),
            kept: Vec::new(),
            named: Vec::new(),
            named_more: [0; 3],
            imports: Vec::new(),
            name_strings: Vec::new(),
            namespace_parts: Vec::new(),
            namespace_openings: Vec::new(),
            namespace_surplus: Vec::new(),
            made: Vec::new(),
            fixed: Vec::new(),
            rebuilt: crate::RebuiltOutput::default(),
            existing_use: slip_model::ExistingUse::default(),
            token_homes: Vec::new(),
            skipped_group_opener: None,
            relaxed: Vec::new(),
            attempts: Vec::new(),
            contents: Vec::new(),
            kept_parts: Vec::new(),
            relax_missing: Vec::new(),
            relax_scope: None,
            owned_lists: Vec::new(),
            owned_unkeyed: 0,
            owned_causes: Vec::new(),
            ownership_pending: None,
            applied_pending: None,
            cmdline_skipped_groups: Vec::new(),
            skipped_includes: slip_model::ownership::SkippedIncludes::default(),
            cmdline_once_guard_skips: 0,
        }
    }

    // `records` never guesses: a unit written under a `KeyId` that its
    // `Key`, computed again, does not have is an `Err` naming the unit.
    #[test]
    fn a_unit_whose_key_has_another_id_is_err() {
        with_units(|w, [_, m], written| {
            let KeyRes::Key { kind, cause, .. } = w.key(m) else { panic!("m has a key") };
            let wrong = slip_model::Digest([0xee; 32]);
            w.keys.insert(m, (KeyRes::Key { id: wrong, kind, cause }, 1));
            written.push(units::write(w, m, UnitClass::Declared).expect("m written"));
            assert_eq!(written[0].key, wrong);
            let output = output_of(w, written);
            let e = collect(w, written, &output).expect_err("a wrong id is an error");
            assert!(e.contains("`S::m`") && e.contains(&wrong.to_string()), "{e}");
            assert!(e.contains("computed again, is"), "{e}");
        });
    }

    // And one whose `Key` cannot be computed again (here: the key of its
    // parent is in progress, a cycle) is an `Err` naming it.
    #[test]
    fn a_unit_whose_key_cannot_be_computed_again_is_err() {
        with_units(|w, [s, m], written| {
            written.push(units::write(w, m, UnitClass::Declared).expect("m written"));
            let output = output_of(w, written);
            w.keys.remove(&s);
            w.keys_in_progress.insert(s);
            let e = collect(w, written, &output).expect_err("no key computed again is an error");
            assert!(e.contains("`S::m`") && e.contains("computed again it has none"), "{e}");
        });
    }

    #[test]
    fn a_fallback_key_has_no_key() {
        let files = [("main.cpp", "struct S { int m; };\n")];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let mut w = Walk::new(&input, &rules);
                let s = w.entity(named(&w, "S", DeclKind::CXXRecord));
                let m = w.entity(named(&w, "m", DeclKind::Field));
                let KeyRes::Key { id: parent, .. } = w.key(s) else { panic!("S has a key") };
                w.keys.insert(m, (KeyRes::None(Some(Cause::Unaccounted("key/test"))), 1));
                let um = units::write(&mut w, m, UnitClass::Declared).expect("m written");
                let us = units::write(&mut w, s, UnitClass::Declared).expect("S written");
                let written = [um, us];
                let mut names = crate::names::names(&w, &written);
                names.sort();
                let output = Output {
                    symbols: Vec::new(),
                    owners: slip_model::migrate::symbols::Owners::default(),
                    digests: Digests {
                        scheme: 0,
                        tu: slip_model::Digest([0; 32]),
                        groups: Vec::new(),
                        alt: None,
                    },
                    counters: Vec::new(),
                    causes: Vec::new(),
                    all_causes: Vec::new(),
                    outcome_keys: Vec::new(),
                    nomination_keys: Vec::new(),
                    nomination_witnesses: Vec::new(),
                    directive_nominees: Vec::new(),
                    directives: std::collections::BTreeMap::new(),
                    aliases: std::collections::BTreeMap::new(),
                    names,
                    rule_use: Vec::new(),
                    owned_lists: Vec::new(),
                    owned_unkeyed: 0,
                    owned_causes: Vec::new(),
                    ownership_pending: None,
                    applied_pending: None,
                    cmdline_skipped_groups: Vec::new(),
                    skipped_includes: slip_model::ownership::SkippedIncludes::default(),
                    cmdline_once_guard_skips: 0,
                    kept: Vec::new(),
                    named: Vec::new(),
                    named_more: [0; 3],
                    imports: Vec::new(),
                    name_strings: Vec::new(),
                    namespace_parts: Vec::new(),
                    namespace_openings: Vec::new(),
                    namespace_surplus: Vec::new(),
                    made: Vec::new(),
                    fixed: Vec::new(),
                    rebuilt: crate::RebuiltOutput::default(),
                    existing_use: slip_model::ExistingUse::default(),
                    token_homes: Vec::new(),
                    skipped_group_opener: None,
                    relaxed: Vec::new(),
                    attempts: Vec::new(),
                    contents: Vec::new(),
                    kept_parts: Vec::new(),
                    relax_missing: Vec::new(),
                    relax_scope: None,
                };
                let recs = collect(&mut w, &written, &output).expect("records");
                assert_eq!(recs.len(), 2, "{recs:#?}");
                let rm = recs.iter().find(|r| r.kind == KeyKind::Field).expect("m");
                assert_eq!(rm.key, None, "a fallback key is no Key");
                assert!(rm.indeterminate);
                let want = Key {
                    kind: KeyKind::Field,
                    parent: Parent::Unit(parent),
                    name: Name::Content,
                    disc: Some(written[0].digest),
                };
                assert_eq!(rm.id, want.id(), "its id is the unit's (fallback) key");
                let rs = recs.iter().find(|r| r.kind == KeyKind::Class).expect("S");
                assert_eq!(rs.key.as_ref().map(Key::id), Some(parent));
            },
        )
        .expect("the snippet parses");
    }

    #[test]
    fn wp530_a_written_default_argument_cannot_claim_its_function_as_a_creation() {
        let files = [(
            "main.cpp",
            "template<class T> int f(T n = 42) { return n; } int g() { return f<int>(); }",
        )];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse(&snippet, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let rules = RuleTable::empty();
            let opts = super::record_options(&rules, crate::ReadOnly::NO_FILE, &[], &[], &[]);
            // The Part and the declaration have distinct keys but point
            // to the same written entity. Only the latter can own a link.
            let (part, owner) = crate::walk::run_with(&input, &opts, |_, written, _| {
                let arg = written
                    .iter()
                    .find(|u| u.default_argument().is_some() && u.kind == KeyKind::DefaultArgument)
                    .unwrap();
                let entity = arg.entity.unwrap();
                let function = written
                    .iter()
                    .find(|u| u.entity == Some(entity) && !super::is_part(u))
                    .unwrap();
                (arg.key, function.key)
            });
            assert_ne!(part, owner);
            let mut created = [part, owner];
            created.sort_unstable();
            let mut links = std::collections::BTreeSet::new();
            super::digest_with_creations(
                &input,
                &opts,
                &[],
                None,
                None,
                &mut std::collections::BTreeMap::new(),
                (&created, &mut links, None),
            );
            assert_eq!(links, [(owner, owner)].into());
        })
        .unwrap();
    }

    /// `Z` was in `acme` before `Arg` came there from `legacy`. Its key does
    /// not change, and it is written because a unit of `legacy` could get it.
    /// `other` has a key that no rule gives. `local` has two keys, and a pair
    /// for each.
    #[test]
    fn wp610_a_unit_at_a_key_of_the_destination_is_written_with_the_renamed_ones() {
        let files = [(
            "main.cpp",
            "namespace acme { struct Z {}; struct Arg {}; static void local(Arg) {} } \
             struct other {};",
        )];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++17",
        };
        slip_kiln::snippet::parse(&snippet, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path =
                |f| p.path(f).map(|s: &str| format!("/{s}").into_bytes()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let named = |kind, parent, name: &str| Key {
                kind,
                parent,
                name: Name::Identifier(name.as_bytes().to_vec()),
                disc: None,
            };
            let space = |name| named(KeyKind::Namespace, Parent::Root, name).id();
            let class = |parent, name| named(KeyKind::Class, parent, name).id();
            let rules = RuleTable::new(vec![ns_rule("legacy", "acme")]).unwrap();
            let [acme, legacy] = ["acme", "legacy"].map(|name| Parent::Unit(space(name)));
            let existing = [class(acme, "Z")];
            let opts = super::record_options(&rules, crate::ReadOnly::NO_FILE, &existing, &[], &[]);
            let mut renamed = std::collections::BTreeSet::new();
            super::digest_with_creations(
                &input,
                &opts,
                &[],
                None,
                None,
                &mut std::collections::BTreeMap::new(),
                (&[], &mut std::collections::BTreeSet::new(), Some(&mut renamed)),
            );
            let pair = |post, pre, name| (class(post, name), class(pre, name));
            assert!(renamed.contains(&pair(acme, acme, "Z")), "{renamed:?}");
            assert!(renamed.contains(&pair(acme, legacy, "Arg")), "{renamed:?}");
            let local = |key| slip_model::migrate::local_unit_key(key, b"/main.cpp");
            let pairs = renamed.iter().filter(|(k, pre)| renamed.contains(&(local(k), local(pre))));
            assert_eq!(pairs.count(), 1, "{renamed:?}");
            let other = class(Parent::Root, "other");
            assert!(renamed.iter().all(|&(post, pre)| post != other && pre != other));
        })
        .expect("the snippet parses");
    }

    // WP-144: the independent counterfactual oracle in `key_agreement`
    // catches a missing probe-abort cause on any key that differs between
    // the two counterfactual resolutions (aborted entity forced existing vs
    // not existing), without calling `ns_own_view_res`.
    #[test]
    #[allow(clippy::too_many_lines, reason = "one program and its two resolutions")]
    fn counterfactual_oracle_catches_missing_cause() {
        use slip_model::keys::Rule;
        let files = [(
            "main.cpp",
            "namespace other { int y() { return 1; } }\n\
             namespace acme {\n\
               template <class T> auto f(T t) -> decltype([] { return 1; }(), t.size());\n\
               int g() { return 2; }\n\
             }\n",
        )];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::new(vec![Rule {
            kind: KeyKind::Namespace,
            parent: Parent::Root,
            name: Name::Identifier(b"acme".to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(b"legacy".to_vec()),
        }])
        .unwrap();
        slip_kiln::snippet::parse(&snippet, |p| {
            assert_eq!(p.errors, 0, "parse errors");
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let plain = super::records(
                &input,
                &RuleTable::empty(),
                crate::ReadOnly::EVERY_FILE,
                &[],
                &[],
                &[],
            )
            .unwrap();
            let existing = [plain.iter().find(|r| r.name == "other::y()").expect("other::y()").id];
            // Normal walk passes `key_agreement` (including counterfactuals).
            super::key_agreement(&input, &rules, crate::ReadOnly::NO_FILE, &existing, &[], &[])
                .expect("real walk passes counterfactual oracle");

            // Collect `memo` and `views`, strip the cause from `acme`'s key,
            // and verify `check_counterfactuals` rejects it.
            let opts = crate::Options {
                rules: &rules,
                read_only: crate::ReadOnly::NO_FILE,
                existing: &existing,
                existing_local: &[],
                existing_openings: &[],
                detail: crate::Detail::None,
                names: false,
                rule_use: false,
                reach_net: false,
                tokens: &[],
                owned_lists: false,
                symbols: None,
            };
            let (mut memo, views, acme) = crate::walk::run_with(&input, &opts, |w, _, _| {
                let acme = w.entity(named(w, "acme", DeclKind::Namespace));
                let mut memo: Vec<_> = w.keys.iter().map(|(&e, &(r, _))| (e, r)).collect();
                memo.sort_by_key(|&(e, _)| e.index());
                let mut views: Vec<_> =
                    w.owned_state.views.iter().map(|(&(n, b), &(r, _))| (n, b, false, r)).collect();
                views.sort_by_key(|&(n, b, own, _)| (n.index(), b, own));
                (memo, views, acme)
            });
            let had = super::check_counterfactuals(
                &input,
                &rules,
                crate::ReadOnly::NO_FILE,
                &existing,
                &[],
                &[],
                &memo,
                &views,
            )
            .expect("real memo passes");
            assert!(had, "expected aborted probe to be detected");
            for (e, r) in &mut memo {
                if *e == acme
                    && let KeyRes::Key { id, kind, .. } = *r
                {
                    *r = KeyRes::Key { id, kind, cause: None };
                }
            }
            let err = super::check_counterfactuals(
                &input,
                &rules,
                crate::ReadOnly::NO_FILE,
                &existing,
                &[],
                &[],
                &memo,
                &views,
            )
            .expect_err("stripping acme's cause must be caught by counterfactual oracle");
            assert!(err.contains("acme") && err.contains("carries no cause"), "{err}");
        })
        .expect("the snippet parses");
    }

    // WP-144 PR 2c (oracle upgrade): `probe_override` toggles `KEY_CYCLE`
    // aborts in `listed_res` and `existing_res` (recording `override_hits` and
    // returning the forced value with no cause instead of aborting).
    #[test]
    fn counterfactual_oracle_toggles_key_cycle() {
        use slip_model::keys::Rule;
        use std::collections::HashSet;

        let cyc_files = [(
            "main.cpp",
            "namespace other { int y() { return 1; } }\n\
             namespace acme { int g() { return 2; } }\n",
        )];
        let cyc_snippet = slip_kiln::snippet::Snippet {
            files: &cyc_files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let acme_rule = Rule {
            kind: KeyKind::Namespace,
            parent: Parent::Root,
            name: Name::Identifier(b"acme".to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(b"legacy".to_vec()),
        };
        let cyc_rules = RuleTable::new(vec![acme_rule]).unwrap();
        slip_kiln::snippet::parse(&cyc_snippet, |p| {
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let plain = super::records(
                &input,
                &RuleTable::empty(),
                crate::ReadOnly::EVERY_FILE,
                &[],
                &[],
                &[],
            )
            .unwrap();
            let other_y = plain.iter().find(|r| r.name == "other::y()").expect("other::y()").id;
            let existing = [other_y];
            for default in [false, true] {
                let mut w = Walk::new(&input, &cyc_rules);
                w.read_only = crate::ReadOnly::NO_FILE;
                w.existing = &existing;
                w.existing_state.probe_override = Some((default, HashSet::new()));
                let acme = w.entity(named(&w, "acme", DeclKind::Namespace));
                let g = w.entity(named(&w, "g", DeclKind::Function));
                // Simulate in-progress KEY_CYCLE on `listed_res(acme)` and `existing_res(g)`.
                w.existing_state.listed_in_progress.insert(acme);
                w.existing_state.in_progress.insert(g);
                assert_eq!(w.listed_res(acme), (default, None));
                assert_eq!(w.existing_res(g), (default, None));
                assert!(w.existing_state.override_hits.contains(&acme));
                assert!(w.existing_state.override_hits.contains(&g));
                // Flipping `acme` and `g` reverses both cycle answers.
                w.existing_state.probe_override = Some((default, HashSet::from([acme, g])));
                assert_eq!(w.listed_res(acme), (!default, None));
                assert_eq!(w.existing_res(g), (!default, None));
            }
        })
        .expect("cycle snippet parses");
    }

    // WP-144 PR 2c FR1 (SF3): real C++20 constrained function template
    // `template <class T> void f(T) requires requires { [] {}; };` triggers a
    // genuine `KEY_CYCLE` probe abort in `probe_u(f)` -> `existing_res(f)` ->
    // `resolve_probe_abort` (closure class's parent is `f`), passes
    // `key_agreement`, and catches a stripped cause on `acme`.
    #[test]
    #[allow(clippy::too_many_lines, reason = "sets up real key cycle and verifies oracle checks")]
    fn counterfactual_oracle_real_key_cycle() {
        use slip_model::keys::Rule;

        let files = [(
            "main.cpp",
            "namespace other { int y() { return 1; } }\n\
             namespace acme {\n\
               template <class T> void f(T) requires requires { [] {}; };\n\
               int g() { return 2; }\n\
             }\n",
        )];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::new(vec![Rule {
            kind: KeyKind::Namespace,
            parent: Parent::Root,
            name: Name::Identifier(b"acme".to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(b"legacy".to_vec()),
        }])
        .unwrap();
        slip_kiln::snippet::parse(&snippet, |p| {
            assert_eq!(p.errors, 0, "parse errors");
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let plain = super::records(
                &input,
                &RuleTable::empty(),
                crate::ReadOnly::EVERY_FILE,
                &[],
                &[],
                &[],
            )
            .unwrap();
            let other_y = plain.iter().find(|r| r.name == "other::y()").expect("other::y()").id;
            let existing = [other_y];
            super::key_agreement(&input, &rules, crate::ReadOnly::NO_FILE, &existing, &[], &[])
                .expect("real KEY_CYCLE walk passes key_agreement");

            let opts = crate::Options {
                rules: &rules,
                read_only: crate::ReadOnly::NO_FILE,
                existing: &existing,
                existing_local: &[],
                existing_openings: &[],
                detail: crate::Detail::None,
                names: false,
                rule_use: false,
                reach_net: false,
                tokens: &[],
                owned_lists: false,
                symbols: None,
            };
            let (mut memo, views, acme) = crate::walk::run_with(&input, &opts, |w, _, _| {
                let acme = w.entity(named(w, "acme", DeclKind::Namespace));
                let f_decl = w.entity(named(w, "f", DeclKind::FunctionTemplate));
                assert_eq!(
                    w.probe_u(f_decl),
                    crate::owned::ProbeKey::Aborted(crate::keys::KEY_CYCLE)
                );
                let mut memo: Vec<_> = w.keys.iter().map(|(&e, &(r, _))| (e, r)).collect();
                memo.sort_by_key(|&(e, _)| e.index());
                let mut views: Vec<_> =
                    w.owned_state.views.iter().map(|(&(n, b), &(r, _))| (n, b, false, r)).collect();
                views.sort_by_key(|&(n, b, own, _)| (n.index(), b, own));
                (memo, views, acme)
            });
            assert!(
                super::check_counterfactuals(
                    &input,
                    &rules,
                    crate::ReadOnly::NO_FILE,
                    &existing,
                    &[],
                    &[],
                    &memo,
                    &views,
                )
                .expect("real KEY_CYCLE memo passes")
            );
            for (e, r) in &mut memo {
                if *e == acme
                    && let KeyRes::Key { id, kind, .. } = *r
                {
                    *r = KeyRes::Key { id, kind, cause: None };
                }
            }
            let err = super::check_counterfactuals(
                &input,
                &rules,
                crate::ReadOnly::NO_FILE,
                &existing,
                &[],
                &[],
                &memo,
                &views,
            )
            .expect_err("stripping acme's KEY_CYCLE cause must be caught");
            assert!(err.contains("acme") && err.contains("carries no cause"), "{err}");
        })
        .expect("real key cycle snippet parses");
    }

    fn placement_of(src: &str) -> std::collections::BTreeMap<slip_model::Digest, bool> {
        let rules = RuleTable::new(vec![ns_rule("legacy", "acme")]).unwrap();
        let files = [("main.cpp", src)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse(&snippet, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |f| p.path(f).map(|s| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let options = super::record_options(&rules, crate::ReadOnly::NO_FILE, &[], &[], &[]);
            let mut placement = std::collections::BTreeMap::new();
            super::digest_with_placement(&input, &options, &[], None, &mut placement);
            placement
        })
        .unwrap()
    }

    #[test]
    fn wp501_placement_requires_every_declaration_in_a_single_judge_walk() {
        let judge = |src: &str| {
            let placement = placement_of(src);
            assert_eq!(placement.len(), 1, "{src}: {placement:?}");
            placement.into_iter().next().unwrap()
        };
        let (key, moved) = judge("namespace acme { int f(); }");
        assert!(moved);
        for src in [
            "namespace legacy { int f(); }",
            "namespace legacy { int f(); } namespace acme { int f(); }",
            "namespace acme { int f(); } namespace legacy { int f(); }",
        ] {
            assert_eq!(judge(src), (key, false), "{src}");
        }
    }

    #[test]
    fn wp501_block_first_source_declaration_prevents_full_movement() {
        // The two namespace entities have the same mapped key. Evidence
        // from the moved declaration must not hide a declaration still in
        // the source namespace, even when the latter is first seen in w.
        for (decl, definition) in
            [("int t();", "int t() { return 0; }"), ("extern int v;", "int v;")]
        {
            let moved = format!("namespace acme {{ {decl} }}");
            let stayed = format!("namespace legacy {{ void w() {{ {decl} }} {definition} }}");
            let alone = placement_of(&moved);
            assert_eq!(alone.len(), 1);
            let (&key, &dest) = alone.first_key_value().unwrap();
            assert!(dest);
            for src in [format!("{stayed} {moved}"), format!("{moved} {stayed}")] {
                let placement = placement_of(&src);
                assert_eq!(placement.get(&key), Some(&false), "{src}: {placement:?}");
            }
        }
    }

    fn ns_rule(from: &str, to: &str) -> slip_model::keys::Rule {
        slip_model::keys::Rule {
            kind: KeyKind::Namespace,
            parent: Parent::Root,
            name: Name::Identifier(to.as_bytes().to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(from.as_bytes().to_vec()),
        }
    }

    fn on_walk_stack(f: impl FnOnce() + Send + 'static) {
        std::thread::Builder::new()
            .stack_size(crate::STACK_SIZE)
            .spawn(f)
            .expect("spawn stack thread")
            .join()
            .unwrap_or_else(|p| std::panic::resume_unwind(p));
    }

    type MemoViews = (Vec<(DeclId, KeyRes)>, Vec<(DeclId, bool, bool, KeyRes)>);

    fn run_memo_views(
        input: &Input<'_>,
        rules: &RuleTable,
        existing: &[slip_model::Digest],
        existing_local: &[slip_model::declared::ExistingLocal],
    ) -> MemoViews {
        let opts = crate::Options {
            rules,
            read_only: crate::ReadOnly::NO_FILE,
            existing,
            existing_local,
            existing_openings: &[],
            detail: crate::Detail::None,
            names: false,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
            symbols: None,
        };
        crate::walk::run_with(input, &opts, |w, _, _| {
            let mut memo: Vec<_> = w.keys.iter().map(|(&e, &(r, _))| (e, r)).collect();
            memo.sort_by_key(|&(e, _)| e.index());
            let mut views: Vec<_> =
                w.owned_state.views.iter().map(|(&(n, b), &(r, _))| (n, b, false, r)).collect();
            views.sort_by_key(|&(n, b, own, _)| (n.index(), b, own));
            (memo, views)
        })
    }

    fn strip_cause(memo: &[(DeclId, KeyRes)], target: DeclId) -> Vec<(DeclId, KeyRes)> {
        memo.iter()
            .map(|&(e, r)| {
                if e == target
                    && let KeyRes::Key { id, kind, .. } = r
                {
                    (e, KeyRes::Key { id, kind, cause: None })
                } else {
                    (e, r)
                }
            })
            .collect()
    }

    fn beyond_16_src() -> String {
        use std::fmt::Write as _;
        let mut src = String::from("namespace other { int keep() { return 0; } }\n");
        for i in 1..=18 {
            writeln!(
                src,
                "namespace t{i} {{\n  template <class T> void f{i}(T) requires requires {{ [] {{}}; }};\n}}"
            )
            .unwrap();
        }
        src
    }

    // WP-144 PR 2c FR1 (SF2 — kills BOTH R11 and R12), made depth- and
    // memo-warmth-independent in WP-208:
    // Part 1 (end-to-end C++20): 18 namespaces `t1..t18` each hold a function
    // template `f{i}` whose `requires`-clause contains a lambda, triggering 18
    // genuine `KEY_CYCLE` probe aborts (`override_hits.len() == 18`, index of
    // `f18` >= 16); full `key_agreement` passes and stripping `t18`'s cause is
    // caught by `check_counterfactuals`.
    // Part 2 (R11 & R12 on `check_counterfactuals_with`): 18 aborted entities
    // `a0..a17` with `gate_only18` differing ONLY at `(default=false, {a17})`
    // (index 17 >= 16 -> kills R11) and `gate_except3` differing ONLY at
    // `(default=true, {a2})` (-> kills R12).
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "end-to-end 18-entity KEY_CYCLE plus R11/R12 oracle test"
    )]
    fn counterfactual_oracle_toggles_beyond_16() {
        use std::collections::{BTreeSet, HashSet};

        // Part 1: real C++20 18-entity KEY_CYCLE end-to-end.
        on_walk_stack(|| {
            let src = beyond_16_src();
            let files = [("main.cpp", src.as_str())];
            let snippet = slip_kiln::snippet::Snippet {
                files: &files,
                main: "main.cpp",
                include: &[""],
                std: "c++20",
            };
            slip_kiln::snippet::parse(&snippet, |p| {
                assert_eq!(p.errors, 0, "parse errors");
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let plain = super::records(
                    &input,
                    &RuleTable::empty(),
                    crate::ReadOnly::EVERY_FILE,
                    &[],
                    &[],
                    &[],
                )
                .unwrap();
                let other_keep =
                    plain.iter().find(|r| r.name == "other::keep()").expect("other::keep()").id;
                let rule_list: Vec<_> =
                    (1..=18).map(|i| ns_rule(&format!("t{i}_old"), &format!("t{i}"))).collect();
                let rules = RuleTable::new(rule_list).unwrap();
                let existing = vec![other_keep];

                let probe_none = super::fresh_with_override(
                    &input,
                    crate::ReadOnly::NO_FILE,
                    &rules,
                    &existing,
                    &[],
                    &[],
                    (false, HashSet::new()),
                );
                let f18 = probe_none.entity(named(&probe_none, "f18", DeclKind::FunctionTemplate));
                let t18 = probe_none.entity(named(&probe_none, "t18", DeclKind::Namespace));
                assert_eq!(probe_none.existing_state.override_hits.len(), 18);
                let pos_f18 = probe_none
                    .existing_state
                    .override_hits
                    .iter()
                    .position(|&d| d == f18)
                    .expect("f18 in aborted");
                assert!(pos_f18 >= 16, "f18 must be beyond index 16, got {pos_f18}");

                let (memo, views) = run_memo_views(&input, &rules, &existing, &[]);
                assert!(
                    super::check_counterfactuals(
                        &input,
                        &rules,
                        crate::ReadOnly::NO_FILE,
                        &existing,
                        &[],
                        &[],
                        &memo,
                        &views,
                    )
                    .expect("real walk passes")
                );
                super::key_agreement(&input, &rules, crate::ReadOnly::NO_FILE, &existing, &[], &[])
                    .expect("full key_agreement passes");
                let err = super::check_counterfactuals(
                    &input,
                    &rules,
                    crate::ReadOnly::NO_FILE,
                    &existing,
                    &[],
                    &[],
                    &strip_cause(&memo, t18),
                    &views,
                )
                .expect_err("stripping t18 cause must be caught");
                assert!(err.contains("t18"), "{err}");
            })
            .expect("beyond-16 snippet parses");
        });

        // Part 2: `check_counterfactuals_with` toggles beyond index 16 (R11)
        // and runs `cf_except` (R12).
        let ids: Vec<DeclId> = (1..=20u32).map(DeclId::new).collect();
        let aborted_18: BTreeSet<DeclId> = ids[..18].iter().copied().collect();
        let a2 = ids[2];
        let a17 = ids[17];
        let gate_only18 = ids[18];
        let gate_except3 = ids[19];
        let key_a = KeyRes::Key {
            id: slip_model::Digest([1; 32]),
            kind: KeyKind::Namespace,
            cause: Some(crate::keys::KEY_CYCLE),
        };
        let key_b =
            KeyRes::Key { id: slip_model::Digest([2; 32]), kind: KeyKind::Namespace, cause: None };
        let base_memo = vec![(gate_only18, key_a), (gate_except3, key_a)];
        let name = |d: DeclId| match d {
            x if x == gate_only18 => "gate_only18".to_owned(),
            x if x == gate_except3 => "gate_except3".to_owned(),
            x => format!("t{}", x.index()),
        };
        let eval = |default: bool, flipped: HashSet<DeclId>| {
            let k_only18 = if !default && flipped.len() == 1 && flipped.contains(&a17) {
                key_b
            } else {
                key_a
            };
            let k_except3 =
                if default && flipped.len() == 1 && flipped.contains(&a2) { key_b } else { key_a };
            (vec![k_only18, k_except3], Vec::new(), aborted_18.clone())
        };
        assert!(
            super::check_counterfactuals_with(&base_memo, &[], &name, eval)
                .expect("with causes passes")
        );
        let err_r11 = super::check_counterfactuals_with(
            &strip_cause(&base_memo, gate_only18),
            &[],
            &name,
            eval,
        )
        .expect_err("stripping gate_only18 cause must be caught by cf_only(t18)");
        assert!(err_r11.contains("t18 existing") && err_r11.contains("gate_only18"), "{err_r11}");
        let err_r12 = super::check_counterfactuals_with(
            &strip_cause(&base_memo, gate_except3),
            &[],
            &name,
            eval,
        )
        .expect_err("stripping gate_except3 cause must be caught by cf_except(t3)");
        assert!(
            err_r12.contains("all except t3 existing") && err_r12.contains("gate_except3"),
            "{err_r12}"
        );
    }

    // WP-144 PR 2c FR1 (N2 — kills R10), made depth- and memo-warmth-
    // independent in WP-208:
    // `cf_none` reports `{a0, a1}` in `override_hits`; `cf_all` also discovers
    // `y` (`{a0, a1, y}`). `ns_y` differs ONLY under `cf_except(y)`
    // (`default = true`, `flipped = {y}`). Catching a stripped cause on `ns_y`
    // therefore requires unioning `cf_all`'s `override_hits` into `aborted`
    // (kills R10).
    #[test]
    fn counterfactual_oracle_unions_cf_all_hits() {
        use std::collections::{BTreeSet, HashSet};

        let a0 = DeclId::new(1);
        let a1 = DeclId::new(2);
        let y = DeclId::new(3);
        let ns_y = DeclId::new(4);
        let none_hits: BTreeSet<DeclId> = [a0, a1].into_iter().collect();
        let all_hits: BTreeSet<DeclId> = [a0, a1, y].into_iter().collect();
        let key_stay = KeyRes::Key {
            id: slip_model::Digest([1; 32]),
            kind: KeyKind::Namespace,
            cause: Some(crate::keys::KEY_CYCLE),
        };
        let key_moved =
            KeyRes::Key { id: slip_model::Digest([2; 32]), kind: KeyKind::Namespace, cause: None };
        let base_memo = vec![(ns_y, key_stay)];
        let name = |d: DeclId| match d {
            x if x == y => "ns_y::y".to_owned(),
            x if x == ns_y => "ns_y".to_owned(),
            x => format!("a{}", x.index()),
        };
        let eval = |default: bool, flipped: HashSet<DeclId>| {
            let hits = if default { all_hits.clone() } else { none_hits.clone() };
            let k = if default && flipped.len() == 1 && flipped.contains(&y) {
                key_moved
            } else {
                key_stay
            };
            (vec![k], Vec::new(), hits)
        };
        assert!(
            super::check_counterfactuals_with(&base_memo, &[], &name, eval)
                .expect("with cause passes")
        );
        let err =
            super::check_counterfactuals_with(&strip_cause(&base_memo, ns_y), &[], &name, eval)
                .expect_err("stripping ns_y cause must be caught via cf_all hit y");
        assert!(err.contains("all except ns_y::y existing") && err.contains("ns_y"), "{err}");
    }

    // WP-208 (Deliverable 3): walking a deep-nesting input under ascending,
    // descending, middle-out, and pseudo-random entity/view orders produces
    // identical `KeyRes` for every entity and every namespace view (warmth-
    // and order-independent `DEPTH_LIMIT`), and `key_agreement` passes.
    #[test]
    #[allow(clippy::too_many_lines, reason = "multi-order walk-order determinism test for WP-208")]
    fn wp208_deep_nesting_order_independent() {
        use std::fmt::Write as _;

        on_walk_stack(|| {
            let mut src = String::from("namespace acme {\n");
            for _ in 0..100 {
                src.push_str("namespace {\n");
            }
            src.push_str("int mid();\n");
            for _ in 0..101 {
                src.push_str("namespace {\n");
            }
            for i in 1..=4 {
                writeln!(src, "namespace t{i} {{ int x{i}(); }}").unwrap();
            }
            for _ in 0..201 {
                src.push_str("}\n");
            }
            src.push_str("}\nnamespace other { int y() { return 1; } }\n");

            let rules = RuleTable::new(vec![ns_rule("legacy", "acme")]).unwrap();
            let files = [("main.cpp", src.as_str())];
            let snippet = slip_kiln::snippet::Snippet {
                files: &files,
                main: "main.cpp",
                include: &[""],
                std: "c++20",
            };
            slip_kiln::snippet::parse(&snippet, |p| {
                assert_eq!(p.errors, 0, "parse errors");
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let plain = super::records(
                    &input,
                    &RuleTable::empty(),
                    crate::ReadOnly::EVERY_FILE,
                    &[],
                    &[],
                    &[],
                )
                .unwrap();
                let other_y = plain.iter().find(|r| r.name == "other::y()").expect("other::y()").id;
                let existing = [other_y];

                // Full `key_agreement` (forward vs reverse + counterfactual oracle) passes.
                super::key_agreement(&input, &rules, crate::ReadOnly::NO_FILE, &existing, &[], &[])
                    .expect("deep nesting passes key_agreement");

                // Collect every namespace entity in AST order.
                let mut ns_ids: Vec<DeclId> = p
                    .ast
                    .decls
                    .ids()
                    .filter(|&d| p.ast.decls.get(d).kind() == DeclKind::Namespace)
                    .map(|d| p.ast.first(d))
                    .collect();
                ns_ids.sort_by_key(|d| d.index());
                ns_ids.dedup();

                let eval_order = |order: &[DeclId]| -> Vec<(DeclId, KeyRes, KeyRes, KeyRes)> {
                    let mut w =
                        super::fresh(&input, crate::ReadOnly::NO_FILE, &rules, &existing, &[], &[]);
                    let mut out: Vec<_> = order
                        .iter()
                        .map(|&n| (n, w.key(n), w.view_key(n, false), w.view_key(n, true)))
                        .collect();
                    out.sort_by_key(|&(n, _, _, _)| n.index());
                    out
                };

                // 1. Ascending (warms shallow ancestors first).
                let asc = eval_order(&ns_ids);
                // 2. Descending (coldest / deepest first).
                let mut desc_ids = ns_ids.clone();
                desc_ids.reverse();
                let desc = eval_order(&desc_ids);
                assert_eq!(asc, desc, "ascending vs descending walk orders must agree");

                // 3. Middle-out (warms depth ~100 first, then deep, then shallow).
                let mid = ns_ids.len() / 2;
                let mut mid_ids = Vec::with_capacity(ns_ids.len());
                mid_ids.extend_from_slice(&ns_ids[mid..]);
                mid_ids.extend_from_slice(&ns_ids[..mid]);
                let mid_out = eval_order(&mid_ids);
                assert_eq!(asc, mid_out, "middle-out walk order must agree");

                // 4. Five fixed-seed shuffles (simulating HashMap RandomState orders).
                for seed in 1u64..=5 {
                    let mut shuf = ns_ids.clone();
                    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                    for i in (1..shuf.len()).rev() {
                        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                        let j = usize::try_from(state >> 33).unwrap() % (i + 1);
                        shuf.swap(i, j);
                    }
                    assert_eq!(
                        asc,
                        eval_order(&shuf),
                        "shuffled order (seed {seed}) must match ascending"
                    );
                }

                // Verify `t1` (depth > 200) is `TOO_DEEP` even in ascending (warm) order!
                let t1 = p
                    .ast
                    .decls
                    .ids()
                    .find(|&d| {
                        let n = p.ast.decls.get(d);
                        n.kind() == DeclKind::Namespace
                            && matches!(
                                p.ast.names.view(n.name()),
                                DeclNameView::Identifier(s) if p.ast.symbols().as_str(s) == "t1"
                            )
                    })
                    .expect("t1");
                let (_, t1_own, t1_dep, t1_owned) =
                    asc.iter().find(|&&(n, _, _, _)| n == t1).copied().expect("t1 result");
                assert_eq!(t1_own, KeyRes::None(Some(crate::walk::TOO_DEEP)));
                assert_eq!(t1_dep, KeyRes::None(Some(crate::walk::TOO_DEEP)));
                assert_eq!(t1_owned, KeyRes::None(Some(crate::walk::TOO_DEEP)));
            })
            .expect("deep nesting snippet parses");
        });
    }

    // WP-208 (Deliverable 4): adversarial variants covering under/at/over
    // `DEPTH_LIMIT` (200), named/anonymous/inline namespaces, class nesting,
    // template argument nesting, pure pointer type depth, and mixed type+key
    // depth — each verified under both cold (deep-first) and warm
    // (shallow-first / mid-warmed) walk orders.
    #[test]
    #[allow(clippy::too_many_lines, reason = "adversarial matrix covering all 6 WP-208 variants")]
    fn wp208_adversarial_depth_variants() {
        use std::fmt::Write as _;

        fn check_keys_cold_vs_warm(
            src: &str,
            warm_first: &[(&str, DeclKind)],
            expect_ok: &[(&str, DeclKind)],
            expect_deep: &[(&str, DeclKind)],
        ) {
            let files = [("main.cpp", src)];
            let snippet = slip_kiln::snippet::Snippet {
                files: &files,
                main: "main.cpp",
                include: &[""],
                std: "c++20",
            };
            let rules = RuleTable::empty();
            slip_kiln::snippet::parse(&snippet, |p| {
                assert_eq!(p.errors, 0, "parse errors in variant");
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };

                let run = |warm: bool| {
                    if !warm {
                        // True cold (deep-first): each target on a fresh `Walk`,
                        // checking `expect_deep` before `expect_ok`.
                        let mut deep_res = Vec::new();
                        for &(nm, kd) in expect_deep {
                            let mut w = Walk::new(&input, &rules);
                            let d = w.entity(named(&w, nm, kd));
                            let r = w.key(d);
                            assert_eq!(
                                r,
                                KeyRes::None(Some(crate::walk::TOO_DEEP)),
                                "cold: expected TOO_DEEP for {nm}, got {r:?}"
                            );
                            deep_res.push(r);
                        }
                        let mut ok_res = Vec::new();
                        for &(nm, kd) in expect_ok {
                            let mut w = Walk::new(&input, &rules);
                            let d = w.entity(named(&w, nm, kd));
                            let r = w.key(d);
                            assert!(
                                matches!(r, KeyRes::Key { cause: None, .. }),
                                "cold: expected clean key for {nm}, got {r:?}"
                            );
                            ok_res.push(r);
                        }
                        return (ok_res, deep_res);
                    }
                    let mut w = Walk::new(&input, &rules);
                    for &(nm, kd) in warm_first {
                        let d = w.entity(named(&w, nm, kd));
                        let _ = w.key(d);
                    }
                    let mut ok_res = Vec::new();
                    for &(nm, kd) in expect_ok {
                        let d = w.entity(named(&w, nm, kd));
                        let r = w.key(d);
                        assert!(
                            matches!(r, KeyRes::Key { cause: None, .. }),
                            "warm: expected clean key for {nm}, got {r:?}"
                        );
                        ok_res.push(r);
                    }
                    let mut deep_res = Vec::new();
                    for &(nm, kd) in expect_deep {
                        let d = w.entity(named(&w, nm, kd));
                        let r = w.key(d);
                        assert_eq!(
                            r,
                            KeyRes::None(Some(crate::walk::TOO_DEEP)),
                            "warm: expected TOO_DEEP for {nm}, got {r:?}"
                        );
                        deep_res.push(r);
                    }
                    (ok_res, deep_res)
                };
                let cold = run(false);
                let warm = run(true);
                assert_eq!(cold, warm, "cold vs warm key results must be identical");
            })
            .expect("variant snippet parses");
        }

        fn check_var_types_cold_vs_warm(
            src: &str,
            warm_vars: &[&str],
            expect_ok: &[&str],
            expect_deep: &[&str],
        ) {
            let files = [("main.cpp", src)];
            let snippet = slip_kiln::snippet::Snippet {
                files: &files,
                main: "main.cpp",
                include: &[""],
                std: "c++20",
            };
            let rules = RuleTable::empty();
            slip_kiln::snippet::parse(&snippet, |p| {
                assert_eq!(p.errors, 0, "parse errors in type variant");
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };

                let run = |warm: bool| {
                    if !warm {
                        // True cold (deep-first): each target on a fresh `Walk`,
                        // checking `expect_deep` before `expect_ok`.
                        let mut deep_res = Vec::new();
                        for &nm in expect_deep {
                            let mut w = Walk::new(&input, &rules);
                            let d = named(&w, nm, DeclKind::Var);
                            let q = w.ast.decls.get(d).ty().expect("var type");
                            let t = w.type_digest(q, false);
                            assert_eq!(
                                t.cause,
                                Some(crate::walk::TOO_DEEP),
                                "cold: expected TOO_DEEP type for {nm}, got {t:?}"
                            );
                            deep_res.push(t);
                        }
                        let mut ok_res = Vec::new();
                        for &nm in expect_ok {
                            let mut w = Walk::new(&input, &rules);
                            let d = named(&w, nm, DeclKind::Var);
                            let q = w.ast.decls.get(d).ty().expect("var type");
                            let t = w.type_digest(q, false);
                            assert_eq!(
                                t.cause, None,
                                "cold: expected clean type for {nm}, got {t:?}"
                            );
                            ok_res.push(t);
                        }
                        return (ok_res, deep_res);
                    }
                    let mut w = Walk::new(&input, &rules);
                    for &nm in warm_vars {
                        let d = named(&w, nm, DeclKind::Var);
                        let q = w.ast.decls.get(d).ty().expect("var type");
                        let _ = w.type_digest(q, false);
                    }
                    let mut ok_res = Vec::new();
                    for &nm in expect_ok {
                        let d = named(&w, nm, DeclKind::Var);
                        let q = w.ast.decls.get(d).ty().expect("var type");
                        let t = w.type_digest(q, false);
                        assert_eq!(t.cause, None, "warm: expected clean type for {nm}, got {t:?}");
                        ok_res.push(t);
                    }
                    let mut deep_res = Vec::new();
                    for &nm in expect_deep {
                        let d = named(&w, nm, DeclKind::Var);
                        let q = w.ast.decls.get(d).ty().expect("var type");
                        let t = w.type_digest(q, false);
                        assert_eq!(
                            t.cause,
                            Some(crate::walk::TOO_DEEP),
                            "warm: expected TOO_DEEP type for {nm}, got {t:?}"
                        );
                        deep_res.push(t);
                    }
                    (ok_res, deep_res)
                };
                let cold = run(false);
                let warm = run(true);
                assert_eq!(cold, warm, "cold vs warm type results must be identical");
            })
            .expect("type variant snippet parses");
        }

        on_walk_stack(|| {
            // Variant 1: Named namespaces — under (199), at (200), over (201) DEPTH_LIMIT.
            let mut named_ns = String::new();
            for i in 1..=201 {
                writeln!(named_ns, "namespace n{i} {{").unwrap();
            }
            for _ in 1..=201 {
                named_ns.push_str("}\n");
            }
            check_keys_cold_vs_warm(
                &named_ns,
                &[
                    ("n100", DeclKind::Namespace),
                    ("n199", DeclKind::Namespace),
                    ("n200", DeclKind::Namespace),
                ],
                &[("n199", DeclKind::Namespace), ("n200", DeclKind::Namespace)],
                &[("n201", DeclKind::Namespace)],
            );

            // Variant 2: Anonymous namespaces — markers at key height 199, 200, 201.
            let mut anon_ns = String::new();
            for i in 1..=200 {
                anon_ns.push_str("namespace {\n");
                match i {
                    100 => anon_ns.push_str("int mid;\n"),
                    198 => anon_ns.push_str("int under;\n"),
                    199 => anon_ns.push_str("int exact;\n"),
                    200 => anon_ns.push_str("int over;\n"),
                    _ => {}
                }
            }
            for _ in 1..=200 {
                anon_ns.push_str("}\n");
            }
            check_keys_cold_vs_warm(
                &anon_ns,
                &[("mid", DeclKind::Var), ("under", DeclKind::Var), ("exact", DeclKind::Var)],
                &[("under", DeclKind::Var), ("exact", DeclKind::Var)],
                &[("over", DeclKind::Var)],
            );

            // Variant 3: Inline namespaces — under (199), at (200), over (201) DEPTH_LIMIT.
            let mut inline_ns = String::new();
            for i in 1..=201 {
                writeln!(inline_ns, "inline namespace i{i} {{").unwrap();
            }
            for _ in 1..=201 {
                inline_ns.push_str("}\n");
            }
            check_keys_cold_vs_warm(
                &inline_ns,
                &[
                    ("i100", DeclKind::Namespace),
                    ("i199", DeclKind::Namespace),
                    ("i200", DeclKind::Namespace),
                ],
                &[("i199", DeclKind::Namespace), ("i200", DeclKind::Namespace)],
                &[("i201", DeclKind::Namespace)],
            );

            // Variant 4: Class nesting — under (199), at (200), over (201) DEPTH_LIMIT.
            let mut nested_cls = String::new();
            for i in 1..=201 {
                writeln!(nested_cls, "struct C{i} {{").unwrap();
            }
            for _ in 1..=201 {
                nested_cls.push_str("};\n");
            }
            check_keys_cold_vs_warm(
                &nested_cls,
                &[
                    ("C100", DeclKind::CXXRecord),
                    ("C199", DeclKind::CXXRecord),
                    ("C200", DeclKind::CXXRecord),
                ],
                &[("C199", DeclKind::CXXRecord), ("C200", DeclKind::CXXRecord)],
                &[("C201", DeclKind::CXXRecord)],
            );

            // Variant 5: Template argument nesting (W^k<int>, height = 3*k + 1):
            // k=66 -> height 199 (under), k=67 -> height 202 (over).
            let mut templ_src = String::from("template <class T> struct W {};\n");
            let mut w = String::from("int");
            for k in 1..=67 {
                w = format!("W<{w}>");
                if k == 33 {
                    writeln!(templ_src, "{w} w_mid;").unwrap();
                } else if k == 66 {
                    writeln!(templ_src, "{w} w_under;").unwrap();
                } else if k == 67 {
                    writeln!(templ_src, "{w} w_over;").unwrap();
                }
            }
            check_var_types_cold_vs_warm(
                &templ_src,
                &["w_mid", "w_under"],
                &["w_under"],
                &["w_over"],
            );

            // Variant 6a: Pure type depth (pointer nesting): 198* (199), 199* (200), 200* (201).
            let ptr_src = format!(
                "int {}p_mid;\nint {}p_under;\nint {}p_exact;\nint {}p_over;\n",
                "*".repeat(100),
                "*".repeat(198),
                "*".repeat(199),
                "*".repeat(200),
            );
            check_var_types_cold_vs_warm(
                &ptr_src,
                &["p_mid", "p_under", "p_exact"],
                &["p_under", "p_exact"],
                &["p_over"],
            );

            // Variant 6b: Mixed type + key depth (D1..D150 class key height 150
            // wrapped in W^16 -> 3*16 + 1 + 150 = 199 vs W^17 -> 3*17 + 1 + 150 = 202):
            // warming D150 (key height 150) and W^16<D150> must NOT rescue W^17<D150>.
            let mut mixed_src = String::from("template <class T> struct W {};\n");
            for i in 1..=150 {
                writeln!(mixed_src, "struct D{i} {{").unwrap();
            }
            for _ in 1..=150 {
                mixed_src.push_str("};\n");
            }
            let mut d150 = String::from("D1");
            for i in 2..=150 {
                write!(d150, "::D{i}").unwrap();
            }
            writeln!(mixed_src, "{d150} d_warm;").unwrap();
            let mut mw = d150;
            for k in 1..=17 {
                mw = format!("W<{mw}>");
                if k == 16 {
                    writeln!(mixed_src, "{mw} m_under;").unwrap();
                } else if k == 17 {
                    writeln!(mixed_src, "{mw} m_over;").unwrap();
                }
            }
            check_var_types_cold_vs_warm(
                &mixed_src,
                &["d_warm", "m_under"],
                &["d_warm", "m_under"],
                &["m_over"],
            );
        });
    }

    /// WP-208 re-check d, SF-D1 (Q7: the `cf_all` flake on main). Beyond
    /// the depth limit a warm namespace key memo was served whatever its
    /// height, so the counterfactual verdict depended on the order the views
    /// were asked in (a `HashMap` order on main). The verdict must be the same
    /// in every order, and every namespace's dependency-view key must be the
    /// same asked warm (outside-in, one walk) and cold (a fresh walk each).
    #[test]
    #[allow(clippy::too_many_lines)]
    fn counterfactual_verdict_does_not_depend_on_view_order() {
        use std::fmt::Write as _;

        fn prefix(inner: &str) -> String {
            let mut src = String::from("namespace acme {\n");
            for _ in 0..100 {
                src.push_str("namespace {\n");
            }
            src.push_str("int mid_warm();\nint mid_warm_mapped();\n");
            for _ in 0..101 {
                src.push_str("namespace {\n");
            }
            src.push_str(inner);
            for _ in 0..201 {
                src.push_str("}\n");
            }
            src.push_str("}\n");
            src
        }
        let mut src = String::from("template <class T> struct W {};\n");
        for i in 0..=150 {
            writeln!(src, "struct D{i} {{").unwrap();
        }
        for _ in 0..=150 {
            src.push_str("};\n");
        }
        let mut d150 = String::from("D0");
        for i in 1..=150 {
            write!(d150, "::D{i}").unwrap();
        }
        let mut w60 = d150.clone();
        for _ in 0..60 {
            w60 = format!("W<{w60}>");
        }
        writeln!(src, "using D150_t = {d150};\nusing W60_t = {w60};").unwrap();
        src.push_str(&prefix(
            "namespace target_a { int x_a(); int warm_fn(D150_t); }\n\
             namespace target_b { int x_b(); }\n",
        ));
        src.push_str(
            "namespace acme {\n\
               int y(W60_t);\n\
               int late_warm(D150_t);\n\
               template <class T> auto mid_warm_caller(T t) -> decltype(acme::mid_warm_mapped(), t);\n\
             }\n\
             namespace gate {\n\
               template <class T> auto b(T t) -> decltype(acme::target_a::x_a() + acme::target_b::x_b() + acme::y(W60_t{}), t);\n\
             }\n",
        );
        on_walk_stack(move || {
            let rules =
                RuleTable::new(vec![ns_rule("legacy", "acme"), ns_rule("gate_old", "gate")])
                    .unwrap();
            let files = [("main.cpp", src.as_str())];
            let snippet = slip_kiln::snippet::Snippet {
                files: &files,
                main: "main.cpp",
                include: &[""],
                std: "c++20",
            };
            let dummy_local = [slip_model::declared::ExistingLocal {
                key: slip_model::Digest([9; 32]),
                file: b"/dummy.cpp".to_vec(),
            }];
            slip_kiln::snippet::parse(&snippet, |p| {
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let existing = [slip_model::Digest([1; 32])];
                let (memo, views) = run_memo_views(&input, &rules, &existing, &dummy_local);
                let mut views = views;
                views.sort_by_key(|&(n, bb, own, _)| (n.index(), bb, own));
                let run = |v: &[(DeclId, bool, bool, KeyRes)]| {
                    super::check_counterfactuals(
                        &input,
                        &rules,
                        crate::ReadOnly::NO_FILE,
                        &existing,
                        &dummy_local,
                        &[],
                        &memo,
                        v,
                    )
                };
                let mut orders: Vec<(String, Vec<_>)> = vec![
                    ("asc".to_owned(), views.clone()),
                    ("desc".to_owned(), views.iter().rev().copied().collect()),
                ];
                for seed in 1..=2u64 {
                    let mut v = views.clone();
                    let mut st = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
                    for i in (1..v.len()).rev() {
                        st = st.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                        let j = usize::try_from(st >> 33).unwrap() % (i + 1);
                        v.swap(i, j);
                    }
                    orders.push((format!("shuf{seed}"), v));
                }
                for (name, v) in &orders {
                    match run(v) {
                        Ok(r) => assert!(r, "order {name}: the oracle answered false"),
                        Err(e) => panic!("order {name}: the verdict depends on the order the views are asked in: {e}"),
                    }
                }
                // The deep namespaces' dependency-view keys: cold, against
                // after every namespace outside-in, in fresh walks.
                let ns: Vec<DeclId> = input
                    .ast
                    .decls
                    .ids()
                    .filter(|&d| input.ast.decls.get(d).kind() == DeclKind::Namespace)
                    .collect();
                let mut warm = super::fresh(
                    &input,
                    crate::ReadOnly::NO_FILE,
                    &rules,
                    &existing,
                    &dummy_local,
                    &[],
                );
                let mut differ = 0;
                let mut first = String::new();
                let mut kinds = (0, 0);
                for &n in &ns {
                    let w = warm.view_key(n, false);
                    let mut c = super::fresh(
                        &input,
                        crate::ReadOnly::NO_FILE,
                        &rules,
                        &existing,
                        &dummy_local,
                        &[],
                    );
                    let cold = c.view_key(n, false);
                    if matches!(cold, KeyRes::None(_)) { kinds.0 += 1; } else { kinds.1 += 1; }
                    if format!("{w:?}") != format!("{cold:?}") {
                        differ += 1;
                        if first.is_empty() {
                            first = format!("{} warm {w:?} cold {cold:?}", n.index());
                        }
                    }
                }
                assert!(kinds.0 > 0 && kinds.1 > 0, "the source must hold namespaces on both sides of the depth limit: {kinds:?}");
                assert_eq!(
                    differ, 0,
                    "a namespace's dependency-view key depends on what was asked before it ({} of {}); first: {first}",
                    differ,
                    ns.len()
                );
            })
            .expect("parses");
        });
    }
}
