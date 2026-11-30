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
        reach_net: false,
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
        reach_net: false,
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
        reach_net: false,
        owned_lists: false,
    };
    let (memo, all_keys, views) = walk::run_with(input, &options, |w, written, _| {
        let mut memo: Vec<(DeclId, KeyRes)> = w.keys.iter().map(|(&e, &r)| (e, r)).collect();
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
        views.extend(w.owned_state.views.iter().map(|(&(n, b), &r)| (n, b, false, r)));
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
            indeterminate: u.cause().is_some(),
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
            skipped_group_opener: None,
            relaxed: Vec::new(),
            relax_missing: Vec::new(),
            relax_scope: None,
            owned_lists: Vec::new(),
            owned_unkeyed: 0,
            owned_causes: Vec::new(),
            ownership_pending: None,
            cmdline_skipped_groups: Vec::new(),
        }
    }

    // `records` never guesses: a unit written under a `KeyId` that its
    // `Key`, computed again, does not have is an `Err` naming the unit.
    #[test]
    fn a_unit_whose_key_has_another_id_is_err() {
        with_units(|w, [_, m], written| {
            let KeyRes::Key { kind, cause, .. } = w.key(m) else { panic!("m has a key") };
            let wrong = slip_model::Digest([0xee; 32]);
            w.keys.insert(m, KeyRes::Key { id: wrong, kind, cause });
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
                w.keys.insert(m, KeyRes::None(Some(Cause::Unaccounted("key/test"))));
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
                    owned_causes: Vec::new(),
                    ownership_pending: None,
                    cmdline_skipped_groups: Vec::new(),
                    kept: Vec::new(),
                    name_strings: Vec::new(),
                    namespace_parts: Vec::new(),
                    namespace_openings: Vec::new(),
                    namespace_surplus: Vec::new(),
                    made: Vec::new(),
                    fixed: Vec::new(),
                    rebuilt: crate::RebuiltOutput::default(),
                    existing_use: slip_model::ExistingUse::default(),
                    skipped_group_opener: None,
                    relaxed: Vec::new(),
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
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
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
                reach_net: false,
                owned_lists: false,
            };
            let (mut memo, views, acme) = crate::walk::run_with(&input, &opts, |w, _, _| {
                let acme = w.entity(named(w, "acme", DeclKind::Namespace));
                let mut memo: Vec<_> = w.keys.iter().map(|(&e, &r)| (e, r)).collect();
                memo.sort_by_key(|&(e, _)| e.index());
                let views: Vec<_> =
                    w.owned_state.views.iter().map(|(&(n, b), &r)| (n, b, false, r)).collect();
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
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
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
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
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
                reach_net: false,
                owned_lists: false,
            };
            let (mut memo, views, acme) = crate::walk::run_with(&input, &opts, |w, _, _| {
                let acme = w.entity(named(w, "acme", DeclKind::Namespace));
                let f_decl = w.entity(named(w, "f", DeclKind::FunctionTemplate));
                assert_eq!(
                    w.probe_u(f_decl),
                    crate::owned::ProbeKey::Aborted(crate::keys::KEY_CYCLE)
                );
                let mut memo: Vec<_> = w.keys.iter().map(|(&e, &r)| (e, r)).collect();
                memo.sort_by_key(|&(e, _)| e.index());
                let views: Vec<_> =
                    w.owned_state.views.iter().map(|(&(n, b), &r)| (n, b, false, r)).collect();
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
            reach_net: false,
            owned_lists: false,
        };
        crate::walk::run_with(input, &opts, |w, _, _| {
            let mut memo: Vec<_> = w.keys.iter().map(|(&e, &r)| (e, r)).collect();
            memo.sort_by_key(|&(e, _)| e.index());
            let views: Vec<_> =
                w.owned_state.views.iter().map(|(&(n, b), &r)| (n, b, false, r)).collect();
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

    fn deep_acme_prefix(inner: &str) -> String {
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

    fn beyond_16_src() -> String {
        use std::fmt::Write as _;
        let mut inner = String::new();
        for i in 1..=18 {
            writeln!(inner, "namespace t{i} {{ int x{i}(); }}").unwrap();
        }
        let mut src = deep_acme_prefix(&inner);
        src.push_str(
            "namespace acme {\n\
               template <class T> auto mid_warm_caller(T t) -> decltype(acme::mid_warm_mapped(), t);\n\
             }\n\
             namespace gate_only18 {\n\
               template <class T> auto b_only18(T t) -> decltype(acme::t1::x1() + acme::t2::x2() + acme::t18::x18(), t);\n\
             }\n\
             namespace gate_except3 {\n\
               template <class T> auto b_except3(T t) -> decltype(acme::t1::x1() + acme::t2::x2() + acme::t3::x3(), t);\n\
             }\n",
        );
        src
    }

    fn cf_all_union_src() -> String {
        use std::fmt::Write as _;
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
        src.push_str(&deep_acme_prefix(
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
        src
    }

    // WP-144 PR 2c FR1 (SF2 — kills BOTH R11 and R12):
    // 18 nested namespaces `t1..t18` abort cold in Pass 1 (`TOO_DEEP`), while
    // `mid_warm` + `mid_warm_caller` warm depth 100 in both views before
    // `gate_only18::b_only18` and `gate_except3::b_except3` are probed:
    // - `gate_only18` matches `existing` ONLY at `(t1=F, t2=F, t18=T)`, which
    //   is reached ONLY by single-toggle `cf_only(t18)` (index 17 >= 16), NOT
    //   by `cf_all`, `cf_only(t1..t16)`, or any `cf_except` -> kills R11.
    // - `gate_except3` matches `existing` ONLY at `(t1=T, t2=T, t3=F)`, which
    //   is reached ONLY by `cf_except(t3)`, NOT by `cf_all` or any `cf_only`
    //   -> kills R12.
    #[test]
    fn counterfactual_oracle_toggles_beyond_16() {
        use std::collections::HashSet;

        on_walk_stack(|| {
            let src = beyond_16_src();
            let rules = RuleTable::new(vec![
                ns_rule("legacy", "acme"),
                ns_rule("gate_only18_old", "gate_only18"),
                ns_rule("gate_except3_old", "gate_except3"),
            ])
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
                assert_eq!(p.errors, 0, "parse errors");
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let dummy_ex = [slip_model::Digest([1; 32])];
                let probe_none = super::fresh_with_override(
                    &input,
                    crate::ReadOnly::NO_FILE,
                    &rules,
                    &dummy_ex,
                    &dummy_local,
                    (false, HashSet::new()),
                );
                let t3 = probe_none.entity(named(&probe_none, "t3", DeclKind::Namespace));
                let t18 = probe_none.entity(named(&probe_none, "t18", DeclKind::Namespace));
                let b_only18 =
                    probe_none.entity(named(&probe_none, "b_only18", DeclKind::FunctionTemplate));
                let b_except3 =
                    probe_none.entity(named(&probe_none, "b_except3", DeclKind::FunctionTemplate));
                let gate_only18 =
                    probe_none.entity(named(&probe_none, "gate_only18", DeclKind::Namespace));
                let gate_except3 =
                    probe_none.entity(named(&probe_none, "gate_except3", DeclKind::Namespace));
                assert_eq!(probe_none.existing_state.override_hits.len(), 18);
                let pos_t18 = probe_none
                    .existing_state
                    .override_hits
                    .iter()
                    .position(|&d| d == t18)
                    .expect("t18 in aborted");
                assert!(pos_t18 >= 16, "t18 must be beyond index 16, got {pos_t18}");

                let u_only18 =
                    probe_u_under(&input, &rules, &dummy_ex, &dummy_local, false, t18, b_only18);
                let u_except3 =
                    probe_u_under(&input, &rules, &dummy_ex, &dummy_local, true, t3, b_except3);
                let mut existing = vec![u_only18, u_except3];
                existing.sort();
                existing.dedup();

                let (memo, views) = run_memo_views(&input, &rules, &existing, &dummy_local);
                let check = |m: &[(DeclId, KeyRes)]| {
                    super::check_counterfactuals(
                        &input,
                        &rules,
                        crate::ReadOnly::NO_FILE,
                        &existing,
                        &dummy_local,
                        m,
                        &views,
                    )
                };
                assert!(check(&memo).expect("real walk passes"));
                let err_r11 = check(&strip_cause(&memo, gate_only18))
                    .expect_err("stripping gate_only18 cause must be caught by cf_only(t18)");
                assert!(
                    err_r11.contains("t18 existing") && err_r11.contains("gate_only18"),
                    "{err_r11}"
                );
                let err_r12 = check(&strip_cause(&memo, gate_except3))
                    .expect_err("stripping gate_except3 cause must be caught by cf_except(t3)");
                assert!(
                    err_r12.contains("all except ")
                        && err_r12.contains("::t3 existing")
                        && err_r12.contains("gate_except3"),
                    "{err_r12}"
                );
            })
            .expect("beyond-16 snippet parses");
        });
    }

    // WP-144 PR 2c FR1 (N2 — kills R10):
    // `y` probes cleanly in `cf_none` (because `target_a::warm_fn` runs when
    // `listed(target_a) == false` and warms `D150` in `probe_memos.keys`), so
    // `y` is NOT in `cf_none.override_hits`. In `cf_all`, `listed(target_a) == true`
    // short-circuits `warm_fn`, leaving `D150` cold so `probe_u(y)` hits
    // `TOO_DEEP` (`60 + 150 > 200`) and `y` IS in `cf_all.override_hits`.
    // `gate::b` matches `existing` ONLY at `(target_a=T, target_b=T, y=F)`,
    // which is reached ONLY by `cf_except(y)` -> requires unioning `cf_all`'s
    // `override_hits` into `aborted` (kills R10).
    #[test]
    fn counterfactual_oracle_unions_cf_all_hits() {
        use std::collections::HashSet;

        on_walk_stack(|| {
            let src = cf_all_union_src();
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
                assert_eq!(p.errors, 0, "parse errors");
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let dummy_ex = [slip_model::Digest([1; 32])];
                let cf_none = super::fresh_with_override(
                    &input,
                    crate::ReadOnly::NO_FILE,
                    &rules,
                    &dummy_ex,
                    &dummy_local,
                    (false, HashSet::new()),
                );
                let cf_all = super::fresh_with_override(
                    &input,
                    crate::ReadOnly::NO_FILE,
                    &rules,
                    &dummy_ex,
                    &dummy_local,
                    (true, HashSet::new()),
                );
                let y = cf_none.entity(named(&cf_none, "y", DeclKind::Function));
                let b = cf_none.entity(named(&cf_none, "b", DeclKind::FunctionTemplate));
                let gate = cf_none.entity(named(&cf_none, "gate", DeclKind::Namespace));
                assert!(!cf_none.existing_state.override_hits.contains(&y));
                assert!(cf_all.existing_state.override_hits.contains(&y));

                let u_except_y = probe_u_under(&input, &rules, &dummy_ex, &dummy_local, true, y, b);
                let existing = [u_except_y];
                let (memo, views) = run_memo_views(&input, &rules, &existing, &dummy_local);
                let check = |m: &[(DeclId, KeyRes)]| {
                    super::check_counterfactuals(
                        &input,
                        &rules,
                        crate::ReadOnly::NO_FILE,
                        &existing,
                        &dummy_local,
                        m,
                        &views,
                    )
                };
                assert!(check(&memo).expect("real walk passes"));
                let err = check(&strip_cause(&memo, gate))
                    .expect_err("stripping gate cause must be caught via cf_all hit y");
                assert!(
                    err.contains("all except acme::y(")
                        && err.contains(" existing)")
                        && err.contains("gate"),
                    "{err}"
                );
            })
            .expect("cf_all union snippet parses");
        });
    }
}
