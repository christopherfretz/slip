use super::{KeyOutcomeMembership, OutcomeFailReason, SubstKeyOutcomeHandles, Walk};
use slip_kiln::kiln::ast::written_refs::{PlaceIncomplete, SubstKind, SubstOutcome};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::keys::RuleTable;

const SOURCE: &str = r"
namespace Lib {}
using namespace Lib;
struct A { using X = int; static constexpr bool gate = true; };
struct B { using X = long; static constexpr bool gate = false; };
template<class T> concept Enabled = T::gate;
static_assert(Enabled<A> && !Enabled<B>);
template <class T> using Id = T;
template <class T> using X = typename T::X;
template <class T> using Z = Id<X<T>>;
using I = Id<int>;
using L = Id<long>;
using XA = Z<A>;
using XB = Z<B>;
template<class T, class U = void> struct P {};
template<class T> struct P<T, typename T::X> { using V = T; };
P<A,int>::V va;
P<B,long>::V vb;
P<int> fail;
template<class T> auto select(T t) -> decltype(t.bad());
int select(...);
int j = select(42);
template<class T> struct Derived : T {};
Derived<A> base;
";
fn with_keys(test: impl FnOnce(&mut Walk<'_>, &[SubstKeyOutcomeHandles])) {
    let files = [("main.cpp", SOURCE)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input = crate::Input {
            ast: p.ast,
            sm: p.sm,
            subject_path: &path,
            inclusions: Some(p.inclusions()),
        };
        let rules = RuleTable::empty();
        let mut w = Walk::new(&input, &rules);
        crate::units::collect(&mut w);
        crate::local::number_all(&mut w);
        w.ensure_ns_table();
        let keys: Vec<_> = p
            .ast
            .written_refs
            .subst_keys()
            .map(|(id, _)| p.ast.subst_key_outcome_handles(id, p.sm))
            .collect();
        test(&mut w, &keys);
    })
    .unwrap();
}

#[test]
fn strict_membership_tags_separate_the_roles_and_the_reasons() {
    use KeyOutcomeMembership::{EvidenceOnly, InOutcome, Unplaced};
    let mut tags = std::collections::BTreeSet::new();
    for m in [InOutcome, EvidenceOnly].into_iter().chain(PlaceIncomplete::ALL.map(Unplaced)) {
        assert!(tags.insert(super::membership_tag(m)), "{m:?}");
    }
}

#[test]
fn a_produced_use_cannot_clear_an_incomplete_place() {
    for reason in PlaceIncomplete::ALL {
        assert_eq!(super::unplaced(KeyOutcomeMembership::InOutcome, Some(reason)), Some(reason));
        assert_eq!(super::unplaced(KeyOutcomeMembership::Unplaced(reason), None), Some(reason));
    }
}

#[test]
fn projected_roles_follow_the_live_index_for_every_key() {
    with_keys(|w, keys| {
        let index = w.ast.subst_outcome_index();
        let mut written = Vec::new();
        crate::subst::write_all(w, &mut written);
        let result = super::feeds(w, &written);
        assert!(!result.is_empty());
        assert_eq!(result.len(), keys.len());
        for unit in written {
            let Some(part) = unit.substitution() else { continue };
            let Some(id) = part.key else { continue };
            let membership = index.key_membership(id);
            let feed =
                result.iter().find(|a| a.key == unit.key && a.digest == unit.digest).unwrap();
            assert_eq!(part.membership, super::membership_tag(membership));
            let selected = !matches!(membership, KeyOutcomeMembership::EvidenceOnly);
            assert_eq!(feed.outcome.is_some(), selected, "{membership:?}");
            let reason = if let KeyOutcomeMembership::Unplaced(r) = membership {
                Some(r)
            } else {
                w.ast.written_refs.subst_place_incomplete(id)
            };
            assert_eq!(feed.unplaced, reason.map(|r| format!("{r:?}")));
        }
    });
}

#[test]
fn only_the_changed_handle_contributes_to_each_key_difference() {
    with_keys(|w, keys| {
        let mut partials =
            keys.iter().filter(|h| h.kind == SubstKind::PartialMatch && h.specialization.is_some());
        let first = partials.next().unwrap();
        let second = partials.next().unwrap();
        let alias = keys.iter().find(|h| h.kind == SubstKind::Alias).unwrap();
        let control = super::project(w, first);
        assert_eq!(control, super::project(w, first));
        for name in ["kind", "template", "converted", "deduced", "specialization", "outcome"] {
            let mut twin = first.clone();
            match name {
                "kind" => twin.kind = SubstKind::Alias,
                "template" => twin.template = alias.template,
                "converted" => twin.converted_args = second.converted_args,
                "deduced" => twin.deduced_args = second.deduced_args,
                "specialization" => twin.specialization = second.specialization,
                "outcome" => twin.outcome = SubstOutcome::Failed,
                _ => unreachable!(),
            }
            assert_ne!(control.head, super::project(w, &twin).head, "{name}");
        }
    });
}

#[test]
fn type_argument_and_expression_roots_distinguish_equal_length_slot_lists() {
    with_keys(|w, keys| {
        for kind in [SubstKind::Alias, SubstKind::PartialMatch, SubstKind::Satisfaction] {
            let mut same =
                keys.iter().filter(|h| h.kind == kind && !h.rows.is_empty() && h.fail.is_none());
            let first = same.next().unwrap();
            let other = same.find(|h| h.template == first.template).unwrap();
            let refs = &w.ast.written_refs;
            assert_eq!(first.root(refs).len(), other.root(refs).len());
            assert_ne!(first.root(refs), other.root(refs));
            let mut twin = first.clone();
            // The key is the handle to root slots. Keep the converted and
            // deduced argument lists and every other selected field fixed.
            twin.key = other.key;
            assert_ne!(super::project(w, first).head, super::project(w, &twin).head, "{kind:?}");
        }
    });
}

#[test]
fn produced_edges_and_failure_children_keep_the_target_identity() {
    with_keys(|w, keys| {
        let mut outers = keys
            .iter()
            .filter(|h| h.kind == SubstKind::Alias && !h.produced_delegations.is_empty());
        let first = outers.next().unwrap();
        let other = outers.next().unwrap();
        let a = first.produced_delegations[0];
        let b = other.produced_delegations[0];
        assert_eq!(a.template, b.template);
        assert_ne!(a.args, b.args);
        let mut twin = first.clone();
        twin.produced_delegations[0] = b;
        assert_ne!(super::project(w, first).head, super::project(w, &twin).head);
        let mut failed = keys.iter().find(|h| h.fail.is_some()).unwrap().clone();
        let f = failed.fail.as_mut().unwrap();
        f.reason = OutcomeFailReason::Child;
        f.child = Some(a);
        let mut twin = failed.clone();
        twin.fail.as_mut().unwrap().child = Some(b);
        assert_ne!(super::project(w, &failed).head, super::project(w, &twin).head);
    });
}

#[test]
fn failure_keeps_the_entry_and_coarse_class_but_ignores_evidence() {
    use OutcomeFailReason::{Child, Constraint, Diagnostic, Memo, Mismatch, NoViableCallee};
    with_keys(|w, keys| {
        let mut failures = keys.iter().filter(|h| h.fail.is_some_and(|f| f.entry_loc.is_some()));
        let first = failures.next().unwrap();
        let other = failures.next().unwrap();
        let mut hashes = std::collections::BTreeSet::new();
        for reason in
            [Mismatch, Constraint, Child, Memo, NoViableCallee, Diagnostic("a"), Diagnostic("b")]
        {
            let mut twin = first.clone();
            twin.fail.as_mut().unwrap().reason = reason;
            assert!(hashes.insert(super::project(w, &twin).head), "{reason:?}");
        }
        let mut twin = first.clone();
        twin.fail.as_mut().unwrap().entry_loc = other.fail.unwrap().entry_loc;
        assert_ne!(super::project(w, first).failure, super::project(w, &twin).failure);
        let mut raw = first.clone();
        raw.fail.as_mut().unwrap().reason = NoViableCallee;
        let mut other_diag = raw.clone();
        other_diag.fail.as_mut().unwrap().diag = other.fail.unwrap().diag;
        assert_ne!(raw.fail.unwrap().diag, other_diag.fail.unwrap().diag);
        assert_eq!(super::project(w, &raw), super::project(w, &other_diag));
    });
}

#[test]
fn projected_rows_keep_the_recorded_target_and_spelling() {
    with_keys(|w, keys| {
        let mut aliases = keys.iter().filter(|h| h.kind == SubstKind::Alias && !h.rows.is_empty());
        let first = aliases.next().unwrap();
        let other = aliases.next().unwrap();
        let mut twin = first.clone();
        twin.rows = other.rows.clone();
        let a = super::project(w, first);
        let b = super::project(w, &twin);
        assert_eq!(a.head, b.head);
        assert_eq!(a.rows[0].lo, b.rows[0].lo);
        assert_eq!(a.rows[0].hi, b.rows[0].hi);
        let (file, lo) = a.rows[0].lo.as_ref().unwrap();
        let (end_file, hi) = a.rows[0].hi.as_ref().unwrap();
        assert_eq!(file, b"main.cpp");
        assert_eq!(file, end_file);
        assert!(hi > lo);
        assert_ne!(a.rows[0].payload, b.rows[0].payload);
    });
}

#[test]
fn binding_fields_and_selected_routes_are_independent() {
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::ast::written_refs::{
        ROUTES_COMPLETE, RefLookup, RefRole, Route, RouteKind,
    };
    let files = [("main.cpp", SOURCE)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        // Vary one field of an actual dependent row at a time, before
        // committing a private test key. Other rows retain their handles.
        let refs = &p.ast.written_refs;
        let mut bindings = refs
            .subst_keys()
            .filter(|(_, k)| k.kind == SubstKind::Alias)
            .flat_map(|(id, _)| refs.subst_rows(id).iter());
        let first = *bindings.next().unwrap();
        let second = *bindings.next().unwrap();
        let directive = p
            .ast
            .decls
            .ids()
            .find(|&d| p.ast.decls.get(d).kind() == DeclKind::UsingDirective)
            .unwrap();
        let mut ast: slip_kiln::kiln::ast::Ast =
            slip_kiln::kiln::snap::from_bytes(&slip_kiln::kiln::snap::to_bytes(p.ast)).unwrap();
        let template =
            refs.subst_keys().find(|(_, k)| k.kind == SubstKind::Alias).unwrap().1.template;
        let args = refs.subst_keys().find(|(_, k)| k.kind == SubstKind::Deduction).unwrap().1.args;
        let winner = Route {
            found: first.entity.unwrap(),
            kind: RouteKind::AdlFriend { class: first.naming_class.unwrap() },
        };
        let other = Route {
            found: second.entity.unwrap(),
            kind: RouteKind::AdlFriend { class: second.naming_class.unwrap() },
        };
        let alternate = Route {
            found: winner.found,
            kind: RouteKind::Member { class: first.naming_class.unwrap() },
        };
        let encode = |change: &str| {
            ast.written_refs = refs.clone();
            let wr = &mut ast.written_refs;
            let mut row = first;
            match change {
                "control" => {}
                "role" => wr.set_role(first.entry, RefRole::Expr),
                "how" => row.how = RefLookup::Unqualified,
                "flags" => row.flags ^= 1,
                "entity" => row.entity = second.entity,
                "found" => row.found = first.entity,
                "other_found" => row.found = second.entity,
                "class" => row.naming_class = second.naming_class,
                "directive" => row.udir = Some(directive),
                "unread" => row.routes = Some(wr.intern_routes(&[], &[], 0)),
                "empty" => row.routes = Some(wr.intern_routes(&[], &[], ROUTES_COMPLETE)),
                "winner" | "evidence" => {
                    row.routes = Some(wr.intern_routes(&[], &[winner], ROUTES_COMPLETE));
                }
                "alternate" => {
                    row.routes = Some(wr.intern_routes(&[], &[alternate], ROUTES_COMPLETE));
                }
                "mixed" => {
                    row.routes = Some(wr.intern_routes(&[], &[winner, other], ROUTES_COMPLETE));
                }
                _ => unreachable!(),
            }
            let id = wr
                .commit_subst(
                    SubstKind::Alias,
                    SubstOutcome::Substituted,
                    template,
                    args,
                    0,
                    &[row],
                    &[],
                )
                .unwrap();
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = crate::Input {
                ast: &ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let rules = RuleTable::empty();
            let mut w = Walk::new(&input, &rules);
            crate::units::collect(&mut w);
            crate::local::number_all(&mut w);
            w.ensure_ns_table();
            let mut selected = ast.subst_key_outcome_handles(id, p.sm).rows[0];
            if change == "evidence" {
                selected.routes_in_outcome = false;
            }
            let mut incomplete = false;
            let projected = super::row(&mut w, selected, &mut incomplete);
            (projected, incomplete)
        };
        check_binding_fields(encode);
    })
    .unwrap();
}

fn check_binding_fields(mut encode: impl FnMut(&str) -> (super::OutcomeRow, bool)) {
    let base = encode("control");
    for change in ["role", "how", "flags", "entity", "found", "class", "empty"] {
        assert_ne!(base.0.payload, encode(change).0.payload, "{change}");
    }
    assert_ne!(encode("found").0.payload, encode("other_found").0.payload);
    assert_ne!(encode("winner").0.payload, encode("empty").0.payload);
    assert_ne!(encode("winner").0.payload, encode("alternate").0.payload);
    assert_eq!(encode("winner"), encode("mixed"));
    assert_eq!(base, encode("evidence"));
    assert!(!base.1);
    assert!(encode("unread").1);
    assert!(encode("directive").0.directive.is_some());
}

#[test]
fn changing_only_membership_breaks_the_strict_digest_tie() {
    use KeyOutcomeMembership::{EvidenceOnly, InOutcome, Unplaced};
    with_keys(|w, keys| {
        let id = keys.iter().find(|h| h.kind == SubstKind::Alias).unwrap().key;
        let mut digests = std::collections::BTreeSet::new();
        for membership in [InOutcome, EvidenceOnly, Unplaced(PlaceIncomplete::ClassDefinition)] {
            let tag = super::membership_tag(membership);
            let unit = crate::subst::write_key(w, id, false, tag);
            assert!(digests.insert(unit.digest), "{membership:?}");
        }
    });
}
