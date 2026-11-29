//! Unit records (`spec/verify.md` §2.3 "Records"): for every unit of a
//! translation unit, its `KeyId`, the `Key` behind it, its kind, class and
//! name, and whether it is indeterminate. What `slip declare` resolves
//! names in. Work package WP-055.
//!
//! Trusted base only in that it must not disturb the walk: the records are
//! read after the walk has produced its `Output` (`walk::run_with`), and
//! the one function called after it that computes anything is
//! `Walk::compute_key`, whose discriminator streams are its own and are
//! hashed into no unit. A `Key` computed again is checked against the
//! unit's `KeyId`: a record is never guessed.

use std::collections::{BTreeSet, HashSet};

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_model::Digest;
use slip_model::declared::ExistingLocal;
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
) -> Result<Vec<Record>, String> {
    let options = Options {
        rules,
        read_only,
        existing,
        existing_local,
        detail: Detail::None,
        names: true,
        rule_use: false,
        owned_lists: false,
    };
    walk::run_with(input, &options, |w, written, output| collect(w, written, &output))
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
        detail: Detail::None,
        names: false,
        rule_use: false,
        owned_lists: false,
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
            if w.friend_class(e).is_some()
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
pub fn key_agreement(
    input: &Input<'_>,
    rules: &RuleTable,
    read_only: crate::ReadOnly<'_>,
    existing: &[Digest],
    existing_local: &[ExistingLocal],
) -> Result<usize, String> {
    let options = Options {
        rules,
        read_only,
        existing,
        existing_local,
        detail: Detail::None,
        names: false,
        rule_use: false,
        owned_lists: false,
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
                && u.resolved.is_none()
                && u.default_argument.is_none()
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
    let mut w = fresh(input, read_only, rules, existing, existing_local);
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
    let mut all = fresh(input, crate::ReadOnly::NO_FILE, rules, &[], &[]);
    let mut none = fresh(input, crate::ReadOnly::EVERY_FILE, &empty, &[], &[]);
    let has_existing = !rules.is_empty() && (!existing.is_empty() || !existing_local.is_empty());
    let has_aborts = if has_existing {
        check_counterfactuals(input, rules, read_only, existing, existing_local, &all_keys, &views)?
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
    memo: &[(DeclId, KeyRes)],
    views: &[(DeclId, bool, bool, KeyRes)],
) -> Result<bool, String> {
    let mut cf_none = fresh_with_override(
        input,
        read_only,
        rules,
        existing,
        existing_local,
        (false, HashSet::new()),
    );
    let none_keys: Vec<KeyRes> = memo.iter().map(|&(e, _)| cf_none.key(e)).collect();
    let none_views: Vec<Option<KeyRes>> =
        views.iter().map(|&(n, b, is_own, _)| (!is_own).then(|| cf_none.view_key(n, b))).collect();
    let mut aborted: BTreeSet<DeclId> = cf_none.existing_state.override_hits.clone();
    if aborted.is_empty() {
        return Ok(false);
    }
    let name = |e: DeclId| crate::names::entity_name(input.ast, e, KeyKind::Class);
    let check_against = |label: &str, cf: &mut Walk<'_>| -> Result<(), String> {
        for (&(e, r), &base) in memo.iter().zip(&none_keys) {
            let alt = cf.key(e);
            if key_identity(base) != key_identity(alt) && !key_has_cause(r) {
                return Err(format!(
                    "counterfactual ({label}): {} ({e:?}) differs ({base:?} vs {alt:?}) \
                     but the walk's key {r:?} carries no cause",
                    name(e)
                ));
            }
        }
        for (&(n, b, is_own, r), base) in views.iter().zip(&none_views) {
            if is_own {
                continue;
            }
            let base = base.expect("non-own view computed");
            let alt = cf.view_key(n, b);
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
    let mut cf_all = fresh_with_override(
        input,
        read_only,
        rules,
        existing,
        existing_local,
        (true, HashSet::new()),
    );
    check_against("all existing", &mut cf_all)?;
    aborted.extend(cf_all.existing_state.override_hits.iter().copied());
    if aborted.len() > 1 {
        for &a in &aborted {
            let mut cf_only = fresh_with_override(
                input,
                read_only,
                rules,
                existing,
                existing_local,
                (false, HashSet::from([a])),
            );
            check_against(&format!("{} existing", name(a)), &mut cf_only)?;
        }
    }
    if aborted.len() > 2 {
        for &a in &aborted {
            let mut cf_except = fresh_with_override(
                input,
                read_only,
                rules,
                existing,
                existing_local,
                (true, HashSet::from([a])),
            );
            check_against(&format!("all except {} existing", name(a)), &mut cf_except)?;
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
) -> Walk<'a> {
    let mut w = Walk::new(input, table);
    w.read_only = ro;
    w.existing = existing;
    w.existing_local = existing_local;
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
    probe_override: (bool, HashSet<DeclId>),
) -> Walk<'a> {
    let mut w = Walk::new(input, table);
    w.read_only = ro;
    w.existing = existing;
    w.existing_local = existing_local;
    w.existing_state.probe_override = Some(probe_override);
    crate::units::collect(&mut w);
    crate::local::number_all(&mut w);
    w.ensure_ns_table();
    w
}

fn collect(w: &mut Walk<'_>, written: &[Written], output: &Output) -> Result<Vec<Record>, String> {
    let mut out = Vec::with_capacity(written.len());
    for u in written {
        let name = name_of(w, u, output)?;
        let key = match u.entity {
            // The order unit: the key `units::order_unit` builds, mapped;
            // its operand unit (`operands::order`) is keyed under it.
            None => {
                let k = w.rules.map(Key {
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
                            "the unit `{name}` ({} {}) has a key, but computed again it has none",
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
                    "the unit `{name}` ({} {}) has a key whose id, computed again, is {id}",
                    u.kind.name(),
                    u.key
                ));
            }
        }
        let (local, files) = match u.entity {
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
        };
        out.push(Record {
            id: u.key,
            key,
            kind: u.kind,
            class: u.class,
            name,
            indeterminate: u.cause.is_some(),
            local,
            files,
        });
    }
    out.sort_by(|a, b| {
        (a.id, &a.name, a.class, a.kind, a.indeterminate, a.local, &a.files, &a.key).cmp(&(
            b.id,
            &b.name,
            b.class,
            b.kind,
            b.indeterminate,
            b.local,
            &b.files,
            &b.key,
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
        w.keys_in_progress.remove(&e);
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
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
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
            digests: Digests {
                scheme: 0,
                tu: slip_model::Digest([0; 32]),
                groups: Vec::new(),
                alt: None,
            },
            counters: Vec::new(),
            causes: Vec::new(),
            names,
            rule_use: Vec::new(),
            kept: Vec::new(),
            name_strings: Vec::new(),
            namespace_parts: Vec::new(),
            namespace_openings: Vec::new(),
            namespace_surplus: Vec::new(),
            made: Vec::new(),
            fixed: Vec::new(),
            rebuilt: crate::RebuiltOutput::default(),
            existing_use: slip_model::ExistingUse::default(),
            relaxed: Vec::new(),
            relax_missing: Vec::new(),
            owned_lists: Vec::new(),
            owned_unkeyed: 0,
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
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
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
                    digests: Digests {
                        scheme: 0,
                        tu: slip_model::Digest([0; 32]),
                        groups: Vec::new(),
                        alt: None,
                    },
                    counters: Vec::new(),
                    causes: Vec::new(),
                    names,
                    rule_use: Vec::new(),
                    owned_lists: Vec::new(),
                    owned_unkeyed: 0,
                    kept: Vec::new(),
                    name_strings: Vec::new(),
                    namespace_parts: Vec::new(),
                    namespace_openings: Vec::new(),
                    namespace_surplus: Vec::new(),
                    made: Vec::new(),
                    fixed: Vec::new(),
                    rebuilt: crate::RebuiltOutput::default(),
                    existing_use: slip_model::ExistingUse::default(),
                    relaxed: Vec::new(),
                    relax_missing: Vec::new(),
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

    // WP-144: the independent counterfactual oracle in `key_agreement`
    // catches a missing probe-abort cause on any key that differs between
    // the two counterfactual resolutions (aborted entity forced existing vs
    // not existing), without calling `ns_own_view_res`.
    #[test]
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
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            let plain =
                super::records(&input, &RuleTable::empty(), crate::ReadOnly::EVERY_FILE, &[], &[])
                    .unwrap();
            let other_y = plain.iter().find(|r| r.name == "other::y()").expect("other::y()").id;
            let existing = [other_y];
            // Normal walk passes `key_agreement` (including counterfactuals).
            super::key_agreement(&input, &rules, crate::ReadOnly::NO_FILE, &existing, &[])
                .expect("real walk passes counterfactual oracle");

            // Collect `memo` and `views`, strip the cause from `acme`'s key,
            // and verify `check_counterfactuals` rejects it.
            let opts = crate::Options {
                rules: &rules,
                read_only: crate::ReadOnly::NO_FILE,
                existing: &existing,
                existing_local: &[],
                detail: crate::Detail::None,
                names: false,
                rule_use: false,
                owned_lists: false,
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
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            let plain =
                super::records(&input, &RuleTable::empty(), crate::ReadOnly::EVERY_FILE, &[], &[])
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
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            let plain =
                super::records(&input, &RuleTable::empty(), crate::ReadOnly::EVERY_FILE, &[], &[])
                    .unwrap();
            let other_y = plain.iter().find(|r| r.name == "other::y()").expect("other::y()").id;
            let existing = [other_y];
            super::key_agreement(&input, &rules, crate::ReadOnly::NO_FILE, &existing, &[])
                .expect("real KEY_CYCLE walk passes key_agreement");

            let opts = crate::Options {
                rules: &rules,
                read_only: crate::ReadOnly::NO_FILE,
                existing: &existing,
                existing_local: &[],
                detail: crate::Detail::None,
                names: false,
                rule_use: false,
                owned_lists: false,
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
                &memo,
                &views,
            )
            .expect_err("stripping acme's KEY_CYCLE cause must be caught");
            assert!(err.contains("acme") && err.contains("carries no cause"), "{err}");
        })
        .expect("real key cycle snippet parses");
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
            detail: crate::Detail::None,
            names: false,
            rule_use: false,
            owned_lists: false,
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

    fn probe_u_under(
        input: &Input<'_>,
        rules: &RuleTable,
        existing: &[slip_model::Digest],
        existing_local: &[slip_model::declared::ExistingLocal],
        default: bool,
        flip: DeclId,
        target: DeclId,
    ) -> slip_model::Digest {
        let mut w = super::fresh_with_override(
            input,
            crate::ReadOnly::NO_FILE,
            rules,
            existing,
            existing_local,
            (default, std::collections::HashSet::from([flip])),
        );
        match w.probe_u(target) {
            crate::owned::ProbeKey::Key(u) => u,
            crate::owned::ProbeKey::Aborted(c) => panic!("expected clean probe key, got {c:?}"),
        }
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
        let mut src = String::from("namespace acme {\n");
        for i in 1..=18 {
            writeln!(
                src,
                "  int f{i}();\n  template <class T> struct Box{i} {{ friend int f{i}() {{ return {i}; }} }};\n  inline Box{i}<int> box{i};"
            )
            .unwrap();
        }
        src.push_str(
            "}\n\
             namespace gate_only18 {\n\
               template <class T> auto b_only18(T t) -> decltype(acme::f1() + acme::f2() + acme::f18(), t);\n\
             }\n\
             namespace gate_except3 {\n\
               template <class T> auto b_except3(T t) -> decltype(acme::f1() + acme::f2() + acme::f3(), t);\n\
             }\n",
        );
        src
    }

    fn friend_rules_and_existing(
        plain: &[super::Record],
        mapped_ns: &[super::Record],
        names: &[String],
    ) -> (Vec<slip_model::keys::Rule>, Vec<slip_model::Digest>) {
        let acme_plain =
            Parent::Unit(plain.iter().find(|r| r.name == "acme").expect("plain acme").id);
        let acme_mapped =
            Parent::Unit(mapped_ns.iter().find(|r| r.name == "acme").expect("mapped acme").id);
        let mut rules = Vec::new();
        let mut existing = Vec::new();
        for fname in names {
            let new_name = format!("{fname}_new");
            let plain_rec = plain
                .iter()
                .find(|r| {
                    r.key.as_ref().is_some_and(|k| {
                        k.kind == KeyKind::Function
                            && k.name == Name::Identifier(fname.as_bytes().to_vec())
                            && k.parent == acme_plain
                    })
                })
                .unwrap_or_else(|| panic!("missing acme::{fname}()"));
            let plain_key = plain_rec.key.as_ref().expect("plain key");
            let pat_rec = mapped_ns
                .iter()
                .find(|r| {
                    !r.name.contains("Tag")
                        && r.key.as_ref().is_some_and(|k| {
                            k.kind == KeyKind::Function
                                && k.name == Name::Identifier(fname.as_bytes().to_vec())
                                && k.parent != acme_mapped
                        })
                })
                .unwrap_or_else(|| panic!("missing pattern for {fname}"));
            let pat_key = pat_rec.key.as_ref().expect("pattern key");
            rules.push(slip_model::keys::Rule {
                kind: pat_key.kind,
                parent: pat_key.parent,
                name: pat_key.name.clone(),
                disc: pat_key.disc,
                to_parent: pat_key.parent,
                to_name: Name::Identifier(new_name.as_bytes().to_vec()),
            });
            rules.push(slip_model::keys::Rule {
                kind: plain_key.kind,
                parent: plain_key.parent,
                name: plain_key.name.clone(),
                disc: plain_key.disc,
                to_parent: plain_key.parent,
                to_name: Name::Identifier(new_name.as_bytes().to_vec()),
            });
            let renamed =
                Key { name: Name::Identifier(new_name.as_bytes().to_vec()), ..plain_key.clone() };
            existing.push(renamed.id());
        }
        (rules, existing)
    }

    fn cf_all_union_src() -> String {
        String::from(
            "template <auto P> struct Tag {};\n\
             template <class A, class B> struct BoxY { static int m(); };\n\
             namespace acme {\n\
               int f1();\n\
               template <class T> struct Box1 { friend int f1() { return 1; } };\n\
               inline Box1<int> box1;\n\
               int f2();\n\
               template <class T> struct Box2 { friend int f2() { return 2; } };\n\
               inline Box2<int> box2;\n\
             }\n\
             namespace ns_y {\n\
               template <class T> auto y(T t) -> decltype(BoxY<Tag<&acme::f1>, Tag<&acme::f2>>::m(), t);\n\
             }\n",
        )
    }

    // WP-144 PR 2c FR1 (SF2 — kills BOTH R11 and R12), made depth- and
    // memo-warmth-independent in WP-208:
    // 18 namespace-scope functions `acme::f1..f18` befriended+defined by
    // instantiated class templates `Box1<int>..Box18<int>` trigger a genuine
    // `existing_res` `in_progress` `KEY_CYCLE` inside `follow_patterns` during
    // `probe_u` (independent of depth or memo warmth):
    // - Under `probe_override`, `forced(f_i) == false` keeps `acme::f_i`
    //   not-existing (`legacy::f_i_new`), while `forced(f_i) == true` matches
    //   `acme::f_i_new` in `existing` (`acme::f_i_new`), both cleanly.
    // - `gate_only18` matches `existing` ONLY at `(f1=F, f2=F, f18=T)`, which
    //   is reached ONLY by single-toggle `cf_only(f18)` (index 17 >= 16), NOT
    //   by `cf_all`, `cf_only(f1..f16)`, or any `cf_except` -> kills R11.
    // - `gate_except3` matches `existing` ONLY at `(f1=T, f2=T, f3=F)`, which
    //   is reached ONLY by `cf_except(f3)`, NOT by `cf_all` or any `cf_only`
    //   -> kills R12.
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "end-to-end 18-entity oracle test killing R11 and R12"
    )]
    fn counterfactual_oracle_toggles_beyond_16() {
        use std::collections::HashSet;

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
                let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
                let plain = super::records(
                    &input,
                    &RuleTable::empty(),
                    crate::ReadOnly::EVERY_FILE,
                    &[],
                    &[],
                )
                .unwrap();
                let ns_only = RuleTable::new(vec![
                    ns_rule("legacy", "acme"),
                    ns_rule("gate_only18_old", "gate_only18"),
                    ns_rule("gate_except3_old", "gate_except3"),
                ])
                .unwrap();
                let mapped_ns =
                    super::records(&input, &ns_only, crate::ReadOnly::NO_FILE, &[], &[]).unwrap();
                let fnames: Vec<String> = (1..=18).map(|i| format!("f{i}")).collect();
                let (mut rule_list, mut base_existing) =
                    friend_rules_and_existing(&plain, &mapped_ns, &fnames);
                rule_list.push(ns_rule("legacy", "acme"));
                rule_list.push(ns_rule("gate_only18_old", "gate_only18"));
                rule_list.push(ns_rule("gate_except3_old", "gate_except3"));
                let rules = RuleTable::new(rule_list).unwrap();
                base_existing.sort();
                base_existing.dedup();

                let probe_none = super::fresh_with_override(
                    &input,
                    crate::ReadOnly::NO_FILE,
                    &rules,
                    &base_existing,
                    &[],
                    (false, HashSet::new()),
                );
                let f3 = probe_none.entity(named(&probe_none, "f3", DeclKind::Function));
                let f18 = probe_none.entity(named(&probe_none, "f18", DeclKind::Function));
                let b_only18 =
                    probe_none.entity(named(&probe_none, "b_only18", DeclKind::FunctionTemplate));
                let b_except3 =
                    probe_none.entity(named(&probe_none, "b_except3", DeclKind::FunctionTemplate));
                let gate_only18 =
                    probe_none.entity(named(&probe_none, "gate_only18", DeclKind::Namespace));
                let gate_except3 =
                    probe_none.entity(named(&probe_none, "gate_except3", DeclKind::Namespace));
                assert_eq!(probe_none.existing_state.override_hits.len(), 18);
                let pos_f18 = probe_none
                    .existing_state
                    .override_hits
                    .iter()
                    .position(|&d| d == f18)
                    .expect("f18 in aborted");
                assert!(pos_f18 >= 16, "f18 must be beyond index 16, got {pos_f18}");

                let u_only18 =
                    probe_u_under(&input, &rules, &base_existing, &[], false, f18, b_only18);
                let u_except3 =
                    probe_u_under(&input, &rules, &base_existing, &[], true, f3, b_except3);
                let mut existing = base_existing;
                existing.push(u_only18);
                existing.push(u_except3);
                existing.sort();
                existing.dedup();

                let (memo, views) = run_memo_views(&input, &rules, &existing, &[]);
                let check = |m: &[(DeclId, KeyRes)]| {
                    super::check_counterfactuals(
                        &input,
                        &rules,
                        crate::ReadOnly::NO_FILE,
                        &existing,
                        &[],
                        m,
                        &views,
                    )
                };
                assert!(check(&memo).expect("real walk passes"));
                super::key_agreement(&input, &rules, crate::ReadOnly::NO_FILE, &existing, &[])
                    .expect("full key_agreement passes");
                let err_r11 = check(&strip_cause(&memo, gate_only18))
                    .expect_err("stripping gate_only18 cause must be caught by cf_only(f18)");
                assert!(
                    err_r11.contains("f18() existing") && err_r11.contains("gate_only18"),
                    "{err_r11}"
                );
                let err_r12 = check(&strip_cause(&memo, gate_except3))
                    .expect_err("stripping gate_except3 cause must be caught by cf_except(f3)");
                assert!(
                    err_r12.contains("all except ")
                        && err_r12.contains("::f3() existing")
                        && err_r12.contains("gate_except3"),
                    "{err_r12}"
                );
            })
            .expect("beyond-16 snippet parses");
        });
    }

    // WP-144 PR 2c FR1 (N2 — kills R10), made depth- and memo-warmth-
    // independent in WP-208:
    // `ns_y::y` references `BoxY<Tag<&acme::f1>, Tag<&acme::f2>>::m()`.
    // A rule matching `BoxY<Tag<&acme::f1_new>, Tag<&acme::f2_new>>::m`
    // triggers `RULE_ON_INSTANTIATED_MEMBER` ONLY when `f1 == T && f2 == T`
    // (`cf_all` and `cf_except(y)`), NOT for `(F,F)`, `(T,F)`, or `(F,T)`.
    // Putting all three clean probe keys of `y` (`(F,F)`, `(T,F)`, `(F,T)`)
    // into `existing` makes `y` cleanly existing (and `ns_y` stay) in
    // `cf_none`, `cf_only(*)`, `cf_except(f1)`, and `cf_except(f2)` — so `y`
    // is NOT in `cf_none.override_hits`, IS in `cf_all.override_hits` (where
    // `forced(y) == T`, so `ns_y` still stays), and `ns_y` moves ONLY in
    // `cf_except(y)` (`f1 == T && f2 == T && forced(y) == F`).
    // Catching a stripped cause on `ns_y` therefore requires unioning
    // `cf_all.override_hits` into `aborted` (kills R10).
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "end-to-end cf_all override_hits union test killing R10"
    )]
    fn counterfactual_oracle_unions_cf_all_hits() {
        use std::collections::HashSet;

        on_walk_stack(|| {
            let src = cf_all_union_src();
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
                let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
                let plain = super::records(
                    &input,
                    &RuleTable::empty(),
                    crate::ReadOnly::EVERY_FILE,
                    &[],
                    &[],
                )
                .unwrap();
                let ns_only =
                    RuleTable::new(vec![ns_rule("legacy", "acme"), ns_rule("ns_y_moved", "ns_y")])
                        .unwrap();
                let mapped_ns =
                    super::records(&input, &ns_only, crate::ReadOnly::NO_FILE, &[], &[]).unwrap();
                let fnames = vec!["f1".to_owned(), "f2".to_owned()];
                let (mut rule_list, mut base_existing) =
                    friend_rules_and_existing(&plain, &mapped_ns, &fnames);
                rule_list.push(ns_rule("legacy", "acme"));
                rule_list.push(ns_rule("ns_y_moved", "ns_y"));
                let base_rules = RuleTable::new(rule_list.clone()).unwrap();
                base_existing.sort();
                base_existing.dedup();

                // Compute `BoxY<Tag<&acme::f1_new>, Tag<&acme::f2_new>>::m`'s
                // key under `cf_all` so a rule on it triggers
                // `RULE_ON_INSTANTIATED_MEMBER` ONLY when `f1 == T && f2 == T`.
                let mut probe_m = super::fresh_with_override(
                    &input,
                    crate::ReadOnly::NO_FILE,
                    &base_rules,
                    &base_existing,
                    &[],
                    (true, HashSet::new()),
                );
                let f1 = probe_m.entity(named(&probe_m, "f1", DeclKind::Function));
                let f2 = probe_m.entity(named(&probe_m, "f2", DeclKind::Function));
                let y = probe_m.entity(named(&probe_m, "y", DeclKind::FunctionTemplate));
                let ns_y = probe_m.entity(named(&probe_m, "ns_y", DeclKind::Namespace));
                let box_m = probe_m
                    .ast
                    .decls
                    .ids()
                    .find(|&d| {
                        let n = probe_m.ast.decls.get(d);
                        n.kind() == DeclKind::CXXMethod
                            && matches!(
                                probe_m.ast.names.view(n.name()),
                                DeclNameView::Identifier(s)
                                    if probe_m.ast.symbols().as_str(s) == "m"
                            )
                            && probe_m.ast.instantiated_from(d).is_some()
                    })
                    .expect("instantiated BoxY<...>::m");
                let box_m_key = super::key_again(&mut probe_m, box_m, None)
                    .expect("BoxY<...>::m key under cf_all");
                rule_list.push(slip_model::keys::Rule {
                    kind: box_m_key.kind,
                    parent: box_m_key.parent,
                    name: box_m_key.name,
                    disc: box_m_key.disc,
                    to_parent: box_m_key.parent,
                    to_name: Name::Identifier(b"m_bad".to_vec()),
                });
                let rules = RuleTable::new(rule_list).unwrap();

                // Compute `y`'s three clean probe keys (`(F,F)`, `(T,F)`,
                // `(F,T)`) and include them in `existing`.
                let probe_neither = {
                    let mut w = super::fresh_with_override(
                        &input,
                        crate::ReadOnly::NO_FILE,
                        &rules,
                        &base_existing,
                        &[],
                        (false, HashSet::new()),
                    );
                    match w.probe_u(y) {
                        crate::owned::ProbeKey::Key(u) => u,
                        crate::owned::ProbeKey::Aborted(c) => panic!("(F,F) aborted: {c:?}"),
                    }
                };
                let probe_only_f1 =
                    probe_u_under(&input, &rules, &base_existing, &[], false, f1, y);
                let probe_only_f2 =
                    probe_u_under(&input, &rules, &base_existing, &[], false, f2, y);
                let mut existing = base_existing;
                existing.extend([probe_neither, probe_only_f1, probe_only_f2]);
                existing.sort();
                existing.dedup();

                let cf_none = super::fresh_with_override(
                    &input,
                    crate::ReadOnly::NO_FILE,
                    &rules,
                    &existing,
                    &[],
                    (false, HashSet::new()),
                );
                let cf_all = super::fresh_with_override(
                    &input,
                    crate::ReadOnly::NO_FILE,
                    &rules,
                    &existing,
                    &[],
                    (true, HashSet::new()),
                );
                assert!(!cf_none.existing_state.override_hits.contains(&y));
                assert!(cf_all.existing_state.override_hits.contains(&y));

                let (memo, views) = run_memo_views(&input, &rules, &existing, &[]);
                let check = |m: &[(DeclId, KeyRes)]| {
                    super::check_counterfactuals(
                        &input,
                        &rules,
                        crate::ReadOnly::NO_FILE,
                        &existing,
                        &[],
                        m,
                        &views,
                    )
                };
                assert!(check(&memo).expect("real walk passes"));
                super::key_agreement(&input, &rules, crate::ReadOnly::NO_FILE, &existing, &[])
                    .expect("full key_agreement passes");
                let err = check(&strip_cause(&memo, ns_y))
                    .expect_err("stripping ns_y cause must be caught via cf_all hit y");
                assert!(
                    err.contains("all except ns_y::y existing") && err.contains("ns_y"),
                    "{err}"
                );
            })
            .expect("cf_all union snippet parses");
        });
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
                let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
                let plain = super::records(
                    &input,
                    &RuleTable::empty(),
                    crate::ReadOnly::EVERY_FILE,
                    &[],
                    &[],
                )
                .unwrap();
                let other_y = plain.iter().find(|r| r.name == "other::y()").expect("other::y()").id;
                let existing = [other_y];

                // Full `key_agreement` (forward vs reverse + counterfactual oracle) passes.
                super::key_agreement(&input, &rules, crate::ReadOnly::NO_FILE, &existing, &[])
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
                        super::fresh(&input, crate::ReadOnly::NO_FILE, &rules, &existing, &[]);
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
                let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };

                let run = |warm: bool| {
                    let mut w = Walk::new(&input, &rules);
                    if warm {
                        for &(nm, kd) in warm_first {
                            let d = w.entity(named(&w, nm, kd));
                            let _ = w.key(d);
                        }
                    }
                    let mut ok_res = Vec::new();
                    for &(nm, kd) in expect_ok {
                        let d = w.entity(named(&w, nm, kd));
                        let r = w.key(d);
                        assert!(
                            matches!(r, KeyRes::Key { cause: None, .. }),
                            "warm={warm}: expected clean key for {nm}, got {r:?}"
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
                            "warm={warm}: expected TOO_DEEP for {nm}, got {r:?}"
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
                let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };

                let run = |warm: bool| {
                    let mut w = Walk::new(&input, &rules);
                    if warm {
                        for &nm in warm_vars {
                            let d = named(&w, nm, DeclKind::Var);
                            let q = w.ast.decls.get(d).ty().expect("var type");
                            let _ = w.type_digest(q, false);
                        }
                    }
                    let mut ok_res = Vec::new();
                    for &nm in expect_ok {
                        let d = named(&w, nm, DeclKind::Var);
                        let q = w.ast.decls.get(d).ty().expect("var type");
                        let t = w.type_digest(q, false);
                        assert_eq!(
                            t.cause, None,
                            "warm={warm}: expected clean type for {nm}, got {t:?}"
                        );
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
                            "warm={warm}: expected TOO_DEEP type for {nm}, got {t:?}"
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
}
