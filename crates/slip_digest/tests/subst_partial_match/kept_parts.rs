//! WP-937 (`spec/landed/verify/WP-937.md` §1): beside the unit of a substitution
//! that holds, which writes every delegation, the digest of what it keeps, which has
//! only those that it produced.

use slip_kiln::kiln::ast::RawId;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::written_refs::DelegationRole::{self, Attempt, Produced};
use slip_kiln::kiln::ast::written_refs::{FailReason, SubstFail, SubstKeyId};

use super::*;

const HOLDER: &str = "bindings in the match of Base::Z for <n::S, void>";

/// The target of a delegation; `Unlinked` has no key.
#[derive(Clone, Copy, PartialEq, Eq)]
enum To {
    Alias,
    Default,
    Unlinked,
}

/// The V3 case with a match under another template that has `outcome` and
/// `edges`. The accounts are of the match and of the default-argument key.
fn with_edges(outcome: SubstOutcome, accounts: [u16; 2], edges: &[(To, DelegationRole)]) -> Output {
    with_edges_and(outcome, accounts, edges, &|_, _, _| ())
}

/// The same, and `then` is done with the match and the default-argument key.
fn with_edges_and(
    outcome: SubstOutcome,
    [own, account]: [u16; 2],
    edges: &[(To, DelegationRole)],
    then: &dyn Fn(&mut Ast, SubstKeyId, SubstKeyId),
) -> Output {
    digest_after_edit(V3_FAIL_CLOSED_BODY, &|a, _| {
        let (id, key) = a.written_refs.subst_keys().next().expect("the real match");
        let key = *key;
        let rows = a.written_refs.subst_rows(id).to_vec();
        // What an attempt built is not known.
        let holds = outcome == SubstOutcome::Substituted;
        let reason = FailReason::MEMO;
        let failure =
            (!holds).then_some(SubstFail { entry: None, child: SubstFail::NO_CHILD, reason });
        let root = if holds { a.written_refs.subst_root(id).to_vec() } else { Vec::new() };
        let of_kind = |a: &Ast, kind| a.decls.ids().find(|&d| a.decls.get(d).kind() == kind);
        let alias = of_kind(a, DeclKind::TypeAliasTemplate).expect("void_t");
        let parameter = of_kind(a, DeclKind::TemplateTypeParm).expect("a type parameter");
        let ty = a.decls.get(parameter).ty().expect("its type");
        let arg = a.types.args(key.args)[0];
        let argument = [RootSlot::args(a.types.arg_list(&[arg]))];
        let target = |to| {
            let (kind, template, extra) = match to {
                To::Alias => (SubstKind::Alias, alias, 0),
                To::Default => (SubstKind::DefaultArg, key.template, parameter.raw()),
                // No key is committed for it.
                To::Unlinked => (SubstKind::Satisfaction, key.template, 0),
            };
            SubstDelegation { kind, template, args: key.args, extra }
        };
        let mut default = None;
        for (to, unaccounted, root) in
            [(To::Alias, 0, &[RootSlot::ty(ty)]), (To::Default, account, &argument)]
        {
            let SubstDelegation { kind, template, args, extra } = target(to);
            let account = SubstAccountCommit { unaccounted, ..SubstAccountCommit::default() };
            let committed = a
                .written_refs
                .commit_subst_with_account(
                    kind,
                    SubstOutcome::Substituted,
                    template,
                    args,
                    extra,
                    &[],
                    root,
                    account,
                )
                .expect("committed target");
            if to == To::Default {
                default = Some(committed);
            }
        }
        let (delegations, roles): (Vec<_>, Vec<_>) =
            edges.iter().map(|&(to, role)| (target(to), role)).unzip();
        let other = a
            .decls
            .ids()
            .find(|&d| d != key.template && a.decls.get(d).kind() == DeclKind::ClassTemplate)
            .expect("the primary");
        let committed = a
            .written_refs
            .commit_subst_with_account(
                SubstKind::PartialMatch,
                outcome,
                other,
                key.args,
                key.extra,
                &rows,
                &root,
                SubstAccountCommit {
                    unaccounted: own,
                    delegations: &delegations,
                    delegation_roles: &roles,
                    failure,
                    ..SubstAccountCommit::default()
                },
            )
            .expect("committed holder");
        then(a, committed, default.expect("the default-argument key"));
    })
}

/// The digest of the holder's unit, and that of what it keeps.
fn holder(out: &Output) -> (Digest, Option<Digest>) {
    let named: Vec<_> = out.names.iter().filter(|(_, name)| *name == HOLDER).collect();
    let [(key, _)] = named[..] else { panic!("{:?}", out.names) };
    let units = out.digests.groups.iter().flat_map(|g| g.units.iter().flatten());
    let of: Vec<_> = units.filter(|u| u.key == *key).map(|u| u.digest).collect();
    let [digest] = of[..] else { panic!("{} units of the holder", of.len()) };
    assert!(out.kept_parts.is_sorted());
    let rows: Vec<_> = out.kept_parts.iter().filter(|r| r.key == *key).collect();
    assert!(rows.len() < 2 && rows.iter().all(|r| r.digest == digest), "{rows:?}");
    (digest, rows.first().map(|r| r.kept))
}

/// One more candidate that was dropped is in the unit and not in what it keeps; one
/// more substitution that was produced, of the same target, is in both.
#[test]
fn what_a_match_keeps_has_no_dropped_candidate() {
    let of = |edges: &[_]| {
        let (digest, kept) = holder(&with_edges(SubstOutcome::Substituted, [0, 0], edges));
        (digest, kept.expect("a row of a match that holds"))
    };
    let base = of(&[(To::Alias, Produced)]);
    let dropped = of(&[(To::Alias, Produced), (To::Default, Attempt)]);
    let produced = of(&[(To::Alias, Produced), (To::Default, Produced)]);
    assert_eq!(dropped.1, base.1);
    assert_ne!(dropped.0, base.0);
    assert_ne!(produced.1, base.1);
    // The unit does not say the role, and what the match keeps is by the role alone.
    assert_eq!(produced.0, dropped.0);
    let none = of(&[]);
    assert_eq!(of(&[(To::Alias, Attempt)]).1, none.1);
    assert_ne!(none.1, base.1);
    // The same target tried and produced is produced.
    assert_eq!(of(&[(To::Alias, Attempt), (To::Alias, Produced)]), base);
    // A candidate without a key says no more.
    assert_eq!(of(&[(To::Alias, Produced), (To::Unlinked, Attempt)]).1, base.1);
}

/// A match that fails has no such row: it is compared as an attempt.
#[test]
fn a_match_that_fails_keeps_nothing() {
    for edges in [&[(To::Alias, Produced)][..], &[(To::Alias, Attempt)]] {
        let (_, kept) = holder(&with_edges(SubstOutcome::Failed, [0, 0], edges));
        assert_eq!(kept, None);
    }
}

/// The account, which no digest of a unit has, is in what a match keeps: its own,
/// and that of each substitution that it produced.
#[test]
fn what_a_match_keeps_has_its_account() {
    let of = |accounts, role| {
        holder(&with_edges(SubstOutcome::Substituted, accounts, &[(To::Default, role)]))
    };
    for role in [Produced, Attempt] {
        let (digest, kept) = of([0, 0], role);
        for account in [1, 2, SUBST_NO_ACCOUNT] {
            let own = of([account, 0], role);
            assert_eq!(own.0, digest);
            assert_ne!(own.1, kept, "{account}");
            let target = of([0, account], role);
            assert_eq!(target.0, digest);
            assert_eq!(target.1 == kept, role == Attempt, "{account}");
        }
    }
}

/// So are its causes, which write no byte of a unit: a selection that the front end
/// says it did not record, and that the match or what it produced diverged.
#[test]
fn what_a_match_keeps_has_its_causes() {
    type Then = fn(&mut Ast, SubstKeyId, SubstKeyId);
    let missed: Then = |a, holder, _| {
        let spec = a.written_refs.subst_key(holder).template;
        let at = a.decls.get(spec).loc();
        a.written_refs.note_spec_miss(SpecMiss { spec, at, frame: SpecMissFrame::Instantiation });
    };
    let diverged: Then = |a, holder, _| a.written_refs.mark_subst_diverged(holder);
    let target_diverged: Then = |a, _, target| a.written_refs.mark_subst_diverged(target);
    for role in [Produced, Attempt] {
        let of = |then: Then| {
            let edges = [(To::Default, role)];
            holder(&with_edges_and(SubstOutcome::Substituted, [0, 0], &edges, &then))
        };
        let (digest, kept) = of(|_, _, _| ());
        for (then, counts) in
            [(missed, true), (diverged, true), (target_diverged, role == Produced)]
        {
            let after = of(then);
            assert_eq!(after.0, digest);
            assert_eq!(after.1 != kept, counts);
        }
    }
}
