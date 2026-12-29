//! WP-937 (`spec/landed/digest/WP-937.md` §1 and §2): the unit of a key that holds
//! writes the delegations that its substitution produced, and not the candidates
//! that were tried and dropped.

use slip_kiln::kiln::ast::RawId;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::written_refs::DelegationRole::{self, Attempt, Produced};
use slip_kiln::kiln::ast::written_refs::{FailReason, SubstFail};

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
/// `edges`. The default-argument key has `account`.
fn with_edges(outcome: SubstOutcome, account: u16, edges: &[(To, DelegationRole)]) -> Output {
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
        for (to, unaccounted, root) in
            [(To::Alias, 0, &[RootSlot::ty(ty)]), (To::Default, account, &argument)]
        {
            let SubstDelegation { kind, template, args, extra } = target(to);
            let account = SubstAccountCommit { unaccounted, ..SubstAccountCommit::default() };
            a.written_refs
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
        }
        let (delegations, roles): (Vec<_>, Vec<_>) =
            edges.iter().map(|&(to, role)| (target(to), role)).unzip();
        let other = a
            .decls
            .ids()
            .find(|&d| d != key.template && a.decls.get(d).kind() == DeclKind::ClassTemplate)
            .expect("the primary");
        a.written_refs
            .commit_subst_with_account(
                SubstKind::PartialMatch,
                outcome,
                other,
                key.args,
                key.extra,
                &rows,
                &root,
                SubstAccountCommit {
                    unaccounted: 0,
                    delegations: &delegations,
                    delegation_roles: &roles,
                    failure,
                    ..SubstAccountCommit::default()
                },
            )
            .expect("committed holder");
    })
}

/// The digest of the holder's unit, and its causes.
fn holder(out: &Output) -> (Digest, Vec<Cause>) {
    let named: Vec<_> = out.names.iter().filter(|(_, name)| *name == HOLDER).collect();
    let [(key, _)] = named[..] else { panic!("{:?}", out.names) };
    let units = out.digests.groups.iter().flat_map(|g| g.units.iter().flatten());
    let of: Vec<_> = units.filter(|u| u.key == *key).map(|u| u.digest).collect();
    let [digest] = of[..] else { panic!("{} units of the holder", of.len()) };
    let causes = every_substitution_cause(out).into_iter().filter(|(name, _)| name == HOLDER);
    (digest, causes.flat_map(|(_, causes)| causes).collect())
}

/// §1: one more candidate that was dropped leaves the unit as it is; one more
/// substitution that was produced, of the same target, does not.
#[test]
fn a_key_that_holds_writes_what_it_produced() {
    let of = |edges: &[_]| with_edges(SubstOutcome::Substituted, 0, edges);
    let base = of(&[(To::Alias, Produced)]);
    let dropped = of(&[(To::Alias, Produced), (To::Default, Attempt)]);
    let produced = of(&[(To::Alias, Produced), (To::Default, Produced)]);
    assert_eq!(holder(&base).1, []);
    assert_eq!(holder(&dropped), holder(&base));
    assert_eq!(holder(&produced).1, []);
    assert_ne!(holder(&produced).0, holder(&base).0);
    let edges = |out: &Output| counter(out, "digest.substitution.edges");
    assert_eq!(edges(&dropped), edges(&base));
    assert_eq!(edges(&produced), edges(&base) + 1);
    // The candidate alone is as no delegation at all, and the role is what tells.
    assert_eq!(holder(&of(&[(To::Alias, Attempt)])), holder(&of(&[])));
    assert_ne!(holder(&of(&[])).0, holder(&base).0);
}

/// §1: a match that fails writes each delegation, whatever its role.
#[test]
fn a_key_that_fails_writes_every_delegation() {
    let of = |edges: &[_]| holder(&with_edges(SubstOutcome::Failed, 0, edges)).0;
    let base = of(&[(To::Alias, Produced)]);
    assert_ne!(of(&[(To::Alias, Produced), (To::Default, Attempt)]), base);
    assert_ne!(of(&[(To::Alias, Produced), (To::Default, Produced)]), base);
}

/// §2: a candidate without a whole account, or without a key, still leaves the
/// key that holds undecided, with the digest that it has without the candidate.
#[test]
fn a_dropped_candidate_that_is_not_accounted_leaves_the_key_undecided() {
    let of = |account, edges: &[_]| with_edges(SubstOutcome::Substituted, account, edges);
    let (digest, _) = holder(&of(0, &[(To::Alias, Produced)]));
    let unaccounted = Cause::Unaccounted("substitution/unaccounted");
    let none = Cause::Unaccounted("substitution/no-account");
    let unlinked = Cause::Unaccounted("substitution/delegation-unlinked");
    for (to, account, causes) in [
        (To::Default, 1, vec![unaccounted]),
        (To::Default, SUBST_NO_ACCOUNT, vec![none]),
        (To::Unlinked, 0, vec![unlinked, unaccounted]),
    ] {
        let out = of(account, &[(To::Alias, Produced), (to, Attempt)]);
        assert_eq!(holder(&out), (digest, causes), "{account}");
        assert_eq!(counter(&out, "digest.substitution.account_disagree"), 0, "{account}");
    }
}
