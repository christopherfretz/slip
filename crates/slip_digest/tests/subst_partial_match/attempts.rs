//! WP-318. Pin the failed match even when the other image has no key for it.

use super::*;
use slip_kiln::whole_sets::WholeSets as _;

const LOOKUP: &str = "
namespace NS {
template<class...> using Void = void;
struct X { using first = int; MEMBER using last = long; };
template<class T, class, class> struct Select { static constexpr bool value = false; };
template<class T> struct Select<T, PATTERN> {
  static constexpr bool value = true;
};
bool use() { return Select<X, void, void>::value; }
}";

/// The program of the tests here, C++20. The operator around the failed name is behind the
/// failure and does not count (Kiln WP-5745, `needs-failed-operand`).
fn lookup_source(ns: &str, member: &str) -> String {
    let pattern = "Void<typename T::first, decltype(T::missing + 1)>, void";
    LOOKUP.replace("NS", ns).replace("MEMBER", member).replace("PATTERN", pattern)
}

/// These tests' program before WP-802: another argument stands behind the failed one, and
/// Kiln counts the name in it since WP-5745, so the attempt has no certificate.
fn counted_source(ns: &str) -> String {
    let pattern = "Void<typename T::first, typename T::missing>, Void<typename T::last>";
    LOOKUP.replace("NS", ns).replace("MEMBER", "").replace("PATTERN", pattern)
}

pub(super) fn failed_match(ast: &Ast) -> slip_kiln::kiln::ast::written_refs::SubstKeyId {
    let refs = &ast.written_refs;
    let failed: Vec<_> = refs
        .subst_keys()
        .filter(|(_, k)| k.kind == SubstKind::PartialMatch && k.outcome == SubstOutcome::Failed)
        .collect();
    let [(id, _)] = failed.as_slice() else { panic!("expected one failed match, got {failed:?}") };
    *id
}

fn assert_failed_lookup(ast: &Ast) {
    let refs = &ast.written_refs;
    let id = failed_match(ast);
    assert_eq!(refs.subst_key(id).unaccounted(), Some(0));
    assert!(!refs.subst_diverged(id));
    let failure = refs.subst_fail(id).expect("recorded point of failure");
    assert_eq!(failure.reason.spelling(), "sema_no_member");
    assert_eq!(refs.subst_after_failure(id).len(), 1);
    let row = refs
        .subst_rows(id)
        .iter()
        .find(|row| Some(row.entry) == failure.entry)
        .expect("failed lookup row");
    assert!(row.entity.is_none() && row.naming_class.is_some(), "{row:?}");
}

#[test]
fn failed_lookup_keeps_its_evidence_under_the_edit_map() {
    let (pre, a) =
        inspect_cpp(&lookup_source("n", ""), &RuleTable::empty(), &[], assert_failed_lookup);
    let post_source =
        format!("int unrelated; int read() {{ return unrelated; }}\n{}", lookup_source("m", ""));
    // Shift both the written-reference ids and all positions in the attempted pattern.
    let (post, b) = inspect_cpp(&post_source, &relocate_rule(), &[], assert_failed_lookup);
    assert!(substitution_causes(&pre).is_empty(), "{:?}", causes(&pre));
    assert!(substitution_causes(&post).is_empty(), "{:?}", causes(&post));
    assert_eq!(a.streams.0.keys().collect::<Vec<_>>(), b.streams.0.keys().collect::<Vec<_>>());
    assert!(differing(&a, &b).is_empty(), "{:?}", differing(&a, &b));
    let (post, _) = digest_cpp(&lookup_source("m", ""), &relocate_rule(), &[]);
    let pair = compare(&pre, &post);
    assert_eq!(pair.kind, VerdictKind::Verified, "{pair:?}");
}

/// A place in another argument behind the failure counts one (Kiln WP-5745): the program that
/// the tests of this file used until WP-802, and the one of
/// `failed_matches_compare_the_bindings_reached_before_failure`. Undecided on both images,
/// also where they are the same.
#[test]
fn an_argument_behind_the_failed_one_is_counted() {
    let wp318 = include_str!("../../../../tests/common/wp318_failed_lookup.cpp");
    for source in [counted_source("n"), wp318.replacen("namespace legacy", "namespace n", 1)] {
        let counted = |ast: &Ast| {
            let refs = &ast.written_refs;
            let id = failed_match(ast);
            assert_eq!(refs.subst_key(id).unaccounted(), Some(1));
            assert_eq!(refs.subst_after_failure(id).len(), 1);
        };
        let (pre, _) = inspect_cpp(&source, &RuleTable::empty(), &[], counted);
        let moved = source.replacen("namespace n", "namespace m", 1);
        let (post, _) = inspect_cpp(&moved, &relocate_rule(), &[], counted);
        for out in [&pre, &post] {
            let got = substitution_causes(out);
            assert!(
                matches!(got.as_slice(), [(name, Cause::Unaccounted("substitution/unaccounted"))]
                if name.starts_with(UNIT_NAME)),
                "{got:?}"
            );
        }
        let pair = compare(&pre, &post);
        assert_eq!(pair.kind, VerdictKind::Mismatch, "{pair:?}");
        assert!(
            pair.findings.iter().all(|(kind, _)| *kind == FindingKind::DerivedIndeterminate),
            "{pair:?}"
        );
    }
}

#[test]
fn failed_partial_is_different_from_elaborated_success() {
    let (pre, a) =
        inspect_cpp(&lookup_source("n", ""), &RuleTable::empty(), &[], assert_failed_lookup);
    let (post, b) = inspect_cpp(
        &lookup_source("m", "static constexpr int missing = 1;"),
        &relocate_rule(),
        &[],
        |ast| {
            let keys = ast.written_refs.subst_keys().collect::<Vec<_>>();
            let [(id, key)] = keys.as_slice() else {
                panic!("expected the successful counterpart");
            };
            assert_eq!(key.outcome, SubstOutcome::Substituted);
            assert!(ast.written_refs.subst_fail(*id).is_none());
        },
    );
    assert_eq!(a.streams.0.keys().collect::<Vec<_>>(), b.streams.0.keys().collect::<Vec<_>>());
    let pair = compare(&pre, &post);
    assert_eq!(pair.kind, VerdictKind::Mismatch, "{pair:?}");
    assert!(pair.findings.iter().any(|(kind, name)| *kind == FindingKind::DerivedChanged
        && name.starts_with(UNIT_NAME)), "{pair:?}");
}

#[test]
fn failed_matches_compare_the_bindings_reached_before_failure() {
    let image = |ns, base| {
        include_str!("../../../../tests/common/wp318_failed_lookup.cpp")
            .replacen("namespace legacy", &format!("namespace {ns}"), 1)
            .replacen("struct X : A", &format!("struct X : {base}"), 1)
            .replacen(
                "Void<typename T::first::missing>, Void<typename T::last>",
                "Void<decltype(T::first::missing + 1)>, void",
                1,
            )
    };
    let (pre, a) = inspect_cpp(&image("n", "A"), &RuleTable::empty(), &[], assert_failed_lookup);
    let (post, b) = inspect_cpp(&image("m", "B"), &relocate_rule(), &[], assert_failed_lookup);
    assert!(substitution_causes(&pre).is_empty(), "{:?}", causes(&pre));
    assert!(substitution_causes(&post).is_empty(), "{:?}", causes(&post));
    assert_eq!(a.streams.0.keys().collect::<Vec<_>>(), b.streams.0.keys().collect::<Vec<_>>());
    assert!(differing(&a, &b).contains(&Section::Attempt));
    let pair = compare(&pre, &post);
    assert_eq!(pair.kind, VerdictKind::Mismatch, "{pair:?}");
    let [attempt] = unit_names(&post).try_into().expect("one complete failed attempt");
    let findings: Vec<_> = pair
        .findings
        .iter()
        .filter(|(_, name)| name.starts_with(UNIT_NAME))
        .map(|(kind, name)| (*kind, name.as_str()))
        .collect();
    assert_eq!(findings, [(FindingKind::DerivedChanged, attempt)], "{pair:?}");
}

#[test]
fn only_failed_attempts_require_a_counterpart() {
    for member in ["", "static constexpr int missing = 1;"] {
        let (out, table) = digest_cpp(&lookup_source("n", member), &RuleTable::empty(), &[]);
        let key = *table.streams.0.keys().next().expect("partial match unit");
        let unit = *out
            .digests
            .groups
            .iter()
            .flat_map(|g| g.units.iter().flatten())
            .find(|u| u.key == key)
            .expect("match in detailed output");
        assert!(!unit.is_indeterminate(), "{:?}", causes(&out));
        assert_eq!(unit.is_substitution_attempt(), member.is_empty());
        let group = Group {
            class: GroupClass::Derived,
            file: b"main.cpp".to_vec(),
            count: 1,
            indeterminate: 0,
            digest: group_digest(&[unit]),
            units: Some(vec![unit]),
        };
        for (pre, post) in [(&[&group][..], &[][..]), (&[][..], &[&group][..])] {
            let got = compare_groups(pre, post, &Exemptions::default()).expect("comparable");
            let z = Digest([0; 32]);
            let v = verdict(got, z, z, 64);
            if member.is_empty() {
                assert_eq!(v.kind, VerdictKind::Mismatch, "{:?}", v.findings);
                assert_eq!(v.findings.len(), 1, "{:?}", v.findings);
                assert_eq!(v.findings[0].kind, FindingKind::DerivedChanged);
                assert_eq!(v.findings[0].key, Some(key));
            } else {
                assert_eq!(v.kind, VerdictKind::Verified, "{:?}", v.findings);
            }
        }
    }
}

#[test]
fn failed_attempt_divergence_refuses() {
    let body = lookup_source("check", "");
    let got = fail_closed_case(&body, &|ast, _| {
        let id = failed_match(ast);
        assert_eq!(ast.written_refs.subst_key(id).unaccounted(), Some(0));
        ast.written_refs.mark_subst_diverged(id);
        assert!(ast.written_refs.subst_diverged(id));
    });
    assert!(has(&got, "substitution/diverged"), "{got:?}");
}

#[test]
fn failed_attempt_must_have_a_zero_account() {
    let got = fail_closed_case(&lookup_source("check", ""), &|ast, _| {
        let id = failed_match(ast);
        assert_eq!(ast.written_refs.subst_key(id).unaccounted(), Some(0));
        ast.written_refs.adjust_subst_unaccounted(id, 1);
        assert_eq!(ast.written_refs.subst_key(id).unaccounted(), Some(1));
    });
    // The incomplete account is named as such, not as an outcome (WP-341).
    assert!(
        matches!(got.as_slice(), [(name, Cause::Unaccounted("substitution/unaccounted"))]
        if name.starts_with(UNIT_NAME)),
        "{got:?}"
    );
}

#[test]
fn account_complete_failed_attempt_preserves_the_row_miss() {
    let got = fail_closed_case(&lookup_source("check", ""), &|ast, _| {
        let id = failed_match(ast);
        let refs = &mut ast.written_refs;
        let key = refs.subst_key(id);
        assert_eq!(key.unaccounted(), Some(0));
        let entry = refs.subst_fail(id).and_then(|failure| failure.entry).expect("failure entry");
        refs.note_spec_miss(SpecMiss {
            spec: key.template,
            at: refs.get(entry).range.lo,
            frame: SpecMissFrame::Instantiation,
        });
    });
    assert!(
        matches!(got.as_slice(), [(name, Cause::Unaccounted("substitution/row-miss"))]
        if name.starts_with(UNIT_NAME)),
        "{got:?}"
    );
}

#[test]
fn skipped_after_failure_is_not_an_empty_expansion() {
    let make = |skipped_after_failure| {
        digest_after_edit(&lookup_source("check", ""), &|ast, _| {
            let id = failed_match(ast);
            let refs = &mut ast.written_refs;
            let key = *refs.subst_key(id);
            let root = refs.subst_root(id).to_vec();
            let rows = refs.subst_rows(id).to_vec();
            let skipped = refs.subst_after_failure(id).to_vec();
            assert_eq!(skipped.len(), 1);
            let (not_reached, after_failure) = if skipped_after_failure {
                (&[][..], skipped.as_slice())
            } else {
                (skipped.as_slice(), &[][..])
            };
            let other = ast
                .decls
                .ids()
                .find(|&d| {
                    d != key.template
                        && ast.decls.get(d).kind()
                            == slip_kiln::kiln::ast::decl::DeclKind::ClassTemplate
                })
                .expect("the primary");
            refs.commit_subst_with_account(
                key.kind,
                key.outcome,
                other,
                key.args,
                key.extra,
                &rows,
                &root,
                SubstAccountCommit {
                    unaccounted: 0,
                    region_decl: Some(key.template),
                    not_reached,
                    after_failure,
                    failure: refs.subst_fail(id),
                    ..SubstAccountCommit::default()
                },
            )
            .expect("the additional attempt");
        })
    };
    let pre = make(true);
    let post = make(false);
    assert!(substitution_causes(&pre).is_empty(), "{:?}", causes(&pre));
    assert!(substitution_causes(&post).is_empty(), "{:?}", causes(&post));
    let pair = compare(&pre, &post);
    assert_eq!(pair.kind, VerdictKind::Mismatch, "{pair:?}");
    assert!(
        matches!(pair.findings.as_slice(), [(FindingKind::DerivedChanged, name)]
        if name.starts_with(UNIT_NAME)),
        "{pair:?}"
    );
}

#[test]
fn failed_adl_lookup_carries_the_associated_namespace() {
    let text = "
namespace NS { struct X {}; }
template<class...> using Void = void;
template<class T, class> constexpr bool result = false;
template<class T> constexpr bool result<T, Void<decltype(pick(T{}))>> = true;
bool use() { return result<NS::X, void>; }";
    let inspect = |ast: &Ast| {
        let refs = &ast.written_refs;
        let id = failed_match(ast);
        assert_eq!(refs.subst_key(id).unaccounted(), Some(0));
        let [row] = refs.subst_rows(id) else { panic!("expected the failed call row") };
        assert!(row.entity.is_none());
        let adl = refs.whole_adl(row.adl.expect("recorded ADL set")).unwrap();
        assert_eq!(adl.namespaces().len(), 1);
        assert_eq!(adl.classes().len(), 1);
    };
    let (pre, _) = inspect_cpp(&text.replace("NS", "n"), &RuleTable::empty(), &[], inspect);
    let (post, _) = inspect_cpp(&text.replace("NS", "m"), &relocate_rule(), &[], inspect);
    let pair = compare(&pre, &post);
    assert_eq!(
        pair.kind,
        VerdictKind::Verified,
        "{pair:?}: {:?} / {:?}",
        causes(&pre),
        causes(&post)
    );
}

#[test]
fn failed_child_is_linked_after_kiln_wp4670_pr3() {
    let text = "
template<bool, class T> struct Enable {};
template<class T> struct Enable<true, T> { using type = T; };
template<bool B> using En = typename Enable<B, void>::type;
struct X { static constexpr bool ok = false; };
template<class T, class> struct Select { static constexpr bool value = false; };
template<class T> struct Select<T, En<T::ok>> { static constexpr bool value = true; };
bool use() { return Select<X, void>::value; }";
    let (out, _) = inspect_cpp(text, &RuleTable::empty(), &[], |ast| {
        let refs = &ast.written_refs;
        let id = failed_match(ast);
        assert_eq!(refs.subst_misses(id), 0);
        let [edge] = refs.subst_delegations(id) else { panic!("expected one alias edge") };
        assert_eq!(edge.kind, SubstKind::Alias);
        let child = refs.subst_delegation_key(*edge).expect("recorded failed alias key");
        assert_eq!(refs.subst_key(child).outcome, SubstOutcome::Failed);
        assert_eq!(refs.subst_key(child).unaccounted(), Some(0));
        assert_eq!(refs.subst_key(id).unaccounted(), Some(0));
    });
    assert!(substitution_causes(&out).is_empty(), "{:?}", causes(&out));
    let pair = compare(&out, &out);
    assert_eq!(pair.kind, VerdictKind::Verified, "{pair:?}");
}

/// A rejected attempt needs a zero account, and its incomplete account is
/// `substitution/unaccounted` (WP-341). A successful deduction must still
/// come through Kiln's ordinary specialization rows.
#[test]
fn rejected_deduction_refuses_with_the_account_cause() {
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::ast::written_refs::{DeductionExtra, DeductionStep};

    let body = format!("{}\ntemplate<class T> void forward(T&&);", lookup_source("check", ""));
    for include_success in [false, true] {
        let mut got = fail_closed_case(&body, &|ast, _| {
            let template = ast
                .decls
                .ids()
                .find(|&d| ast.decls.get(d).kind() == DeclKind::FunctionTemplate)
                .expect("forward template");
            let args =
                first_key(ast).deduced().expect("canonical argument of the attempted partial");
            let refs = &mut ast.written_refs;
            for (outcome, step) in [
                (SubstOutcome::Rejected, DeductionStep::Deduce),
                (SubstOutcome::Substituted, DeductionStep::Post),
            ] {
                if !include_success && outcome == SubstOutcome::Substituted {
                    continue;
                }
                let id = refs
                    .commit_subst_with_account(
                        SubstKind::Deduction,
                        outcome,
                        template,
                        args,
                        DeductionExtra::new(step, 0, 0).encode(),
                        &[],
                        &[],
                        SubstAccountCommit {
                            unaccounted: u16::from(outcome == SubstOutcome::Rejected),
                            ..SubstAccountCommit::default()
                        },
                    )
                    .expect("deduction record");
                assert_eq!(refs.subst_key(id).outcome, outcome);
            }
        });
        got.sort_unstable_by(|(a, _), (b, _)| a.cmp(b));
        let outcome = got.last().expect("rejected deduction unit");
        assert!(outcome.0.starts_with("bindings in deduction of "), "{outcome:?}");
        assert_eq!(outcome.1, Cause::Unaccounted("substitution/unaccounted"));
        if include_success {
            let kind = (
                "<substitution kind deduction>".to_owned(),
                Cause::Unaccounted("substitution/kind"),
            );
            assert_eq!(got[..got.len() - 1], [kind]);
        } else {
            assert_eq!(got.len(), 1);
        }
    }
}

/// WP-341 masking on the attempt path (design verified-by-outcome S1): a
/// failed attempt marked diverged, with a positive account and a
/// `SpecMiss` on its template, keeps `substitution/diverged` first and
/// then the row miss and the account. Before WP-341 the unit kept
/// `diverged` alone.
#[test]
fn diverged_attempt_keeps_every_cause_behind_it() {
    let out = digest_after_edit(&lookup_source("check", ""), &|ast, _| {
        let id = failed_match(ast);
        let refs = &mut ast.written_refs;
        refs.mark_subst_diverged(id);
        refs.adjust_subst_unaccounted(id, 1);
        let key = refs.subst_key(id);
        let entry = refs.subst_fail(id).and_then(|f| f.entry).expect("failure entry");
        refs.note_spec_miss(SpecMiss {
            spec: key.template,
            at: refs.get(entry).range.lo,
            frame: SpecMissFrame::Instantiation,
        });
    });
    let first = substitution_causes(&out);
    assert!(
        matches!(first.as_slice(), [(name, Cause::Unaccounted("substitution/diverged"))]
        if name.starts_with(UNIT_NAME)),
        "{first:?}"
    );
    let every = every_substitution_cause(&out);
    assert_eq!(every.len(), 1, "{every:?}");
    assert_eq!(
        every[0].1,
        [
            Cause::Unaccounted("substitution/diverged"),
            Cause::Unaccounted("substitution/row-miss"),
            Cause::Unaccounted("substitution/unaccounted"),
        ],
        "{every:?}"
    );
}

/// WP-341 masking on the attempt path: behind `substitution/diverged`,
/// causes the tier never waives (design verified-by-outcome §4 R3) are
/// kept. The attempt delegates, as its failed child, to a template Slip
/// cannot key (`ref/no-key`, the edited table names the translation
/// unit) and Kiln links no key to that edge
/// (`substitution/delegation-unlinked`), so the failure has no child to
/// read (`substitution/failure`). Every cause of the edge's own stream
/// reaches the unit, then the account.
#[test]
fn diverged_attempt_keeps_the_failure_and_edge_causes_behind_it() {
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::ast::written_refs::SubstFail;
    let out = digest_after_edit(&lookup_source("check", ""), &|ast, _| {
        let id = failed_match(ast);
        let key = *ast.written_refs.subst_key(id);
        let unkeyed = ast
            .decls
            .ids()
            .find(|&d| ast.decls.get(d).kind() == DeclKind::TranslationUnit)
            .expect("the translation unit");
        let other = ast
            .decls
            .ids()
            .find(|&d| d != key.template && ast.decls.get(d).kind() == DeclKind::ClassTemplate)
            .expect("a primary");
        let refs = &mut ast.written_refs;
        let root = refs.subst_root(id).to_vec();
        let rows = refs.subst_rows(id).to_vec();
        let failure = refs.subst_fail(id).expect("failure");
        let edge =
            SubstDelegation { kind: SubstKind::Alias, template: unkeyed, args: key.args, extra: 0 };
        refs.commit_subst_with_account(
            key.kind,
            key.outcome,
            other,
            key.args,
            key.extra,
            &rows,
            &root,
            SubstAccountCommit {
                unaccounted: 1,
                diverged: true,
                region_decl: Some(key.template),
                delegations: &[edge],
                failure: Some(SubstFail { child: 0, ..failure }),
                ..SubstAccountCommit::default()
            },
        )
        .expect("the diverged attempt");
    });
    let first = substitution_causes(&out);
    assert!(
        matches!(first.as_slice(), [(name, Cause::Unaccounted("substitution/diverged"))]
        if name.starts_with(UNIT_NAME)),
        "{first:?}"
    );
    let every = every_substitution_cause(&out);
    assert_eq!(every.len(), 1, "{every:?}");
    assert_eq!(
        every[0].1,
        [
            Cause::Unaccounted("substitution/diverged"),
            Cause::Unaccounted("ref/no-key"),
            Cause::Unaccounted("substitution/delegation-unlinked"),
            Cause::Unaccounted("substitution/failure"),
            Cause::Unaccounted("substitution/unaccounted"),
        ],
        "{every:?}"
    );
}

/// WP-802: a failed attempt whose lookup Kiln marks as not whole is undecided, on one side
/// and on both. `E` befriends a function of a namespace that is not associated: g++ 16
/// searches it, the other compilers do not. Without the friend the same attempt compares.
#[test]
fn failed_attempt_with_a_lookup_that_is_not_whole_is_undecided() {
    let source = |friend: &str| {
        format!(
            "namespace o {{ int touch(const int &, ...); }}
namespace n {{
struct E {{ {friend} }};
int touch(...);
template <class...> using Void = void;
template <class T, class> struct Select {{ static constexpr bool value = false; }};
template <class T> struct Select<T, Void<decltype(touch(T{{}}).none)>> {{
  static constexpr bool value = true;
}};
bool use() {{ return Select<E, void>::value; }}
}}"
        )
    };
    let marked = |want: bool| {
        move |ast: &Ast| {
            let refs = &ast.written_refs;
            let sets = refs.subst_rows(failed_match(ast)).iter().filter_map(|r| r.adl);
            assert_eq!(sets.map(|id| refs.whole_adl(id)).any(|s| s.is_err()), want);
        }
    };
    let lookup = Cause::Unaccounted("substitution/lookup-incomplete");
    let friend = "friend int o::touch(const int &, ...);";
    for std in ["c++17", "c++20", "c++23"] {
        for (friend, undecided) in [("", false), (friend, true)] {
            let (out, _) = inspect_std(
                &source(friend),
                std,
                &RuleTable::empty(),
                &Extra::default(),
                marked(undecided),
            );
            let got = substitution_causes(&out).iter().any(|(_, c)| *c == lookup);
            assert_eq!(got, undecided, "{std}, {friend:?}: {:?}", causes(&out));
        }
    }
}
