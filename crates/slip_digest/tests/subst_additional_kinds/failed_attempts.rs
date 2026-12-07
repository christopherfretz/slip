use super::*;

const SOURCE: &str = "namespace NS {
struct A { struct first { MEMBER }; };
struct B { struct first {}; };
struct S : BASE {};
template<class...> using Void = void;
PATTERN
template<class T, class = void> constexpr bool pick = false;
template<class T> constexpr bool pick<T, RESULT> = true;
bool use() { return pick<S>; }
}";

fn attempt_source(kind: SubstKind, ns: &str, base: &str, member: &str) -> String {
    let (pattern, result) = match kind {
        SubstKind::Alias => (
            "template<class T> using Try = Void<typename T::first, typename T::first::missing>;",
            "Try<T>",
        ),
        SubstKind::DefaultArg => (
            "template<class T, class U = Void<typename T::first, typename T::first::missing>> struct Try {};",
            "Void<Try<T>>",
        ),
        _ => panic!("unexpected test kind {kind:?}"),
    };
    SOURCE
        .replace("NS", ns)
        .replace("BASE", base)
        .replace("MEMBER", member)
        .replace("PATTERN", pattern)
        .replace("RESULT", result)
}

#[test]
fn complete_failed_alias_and_default_are_compared() {
    let moved = rules().0;
    let empty = RuleTable::empty();
    for (kind, name) in [
        (SubstKind::Alias, "bindings in alias n::Try<n::S>"),
        (SubstKind::DefaultArg, "bindings in default argument 2 of n::Try for <n::S>"),
    ] {
        let parse = |ns, base, member, rules, outcome| {
            let source = attempt_source(kind, ns, base, member);
            let source = if ns == "m" { format!("\n\n{source}") } else { source };
            let lookup = |ast: &mut Ast| {
                let refs = &ast.written_refs;
                let keys: Vec<_> = refs.subst_keys().filter(|(_, key)| key.kind == kind).collect();
                let &[(id, key)] = keys.as_slice() else {
                    panic!("expected one substitution of {kind:?}: {keys:?}");
                };
                assert_eq!(key.outcome, outcome);
                assert_eq!(key.unaccounted(), Some(0));
                assert!(!refs.subst_diverged(id));
                if outcome == SubstOutcome::Failed {
                    assert_eq!(refs.subst_rows(id).len(), 3);
                    assert!(refs.subst_root(id).is_empty());
                    let failure = refs.subst_fail(id).expect("failure point");
                    assert!(failure.entry.is_some());
                }
            };
            inspect(&source, rules, true, Some(&lookup))
        };
        let pre = parse("n", "A", "", &empty, SubstOutcome::Failed);
        let relocated = parse("m", "A", "", &moved, SubstOutcome::Failed);
        assert_verdict(&pre, &relocated, VerdictKind::Verified, &[]);

        let source = attempt_source(kind, "n", "A", "");
        let incomplete = inspect(
            &source,
            &empty,
            false,
            Some(&|ast| {
                let refs = &mut ast.written_refs;
                let (id, key) = refs
                    .subst_keys()
                    .find(|(_, key)| key.kind == kind && key.outcome == SubstOutcome::Failed)
                    .expect("failed attempt");
                assert_eq!(key.unaccounted(), Some(0));
                refs.note_subst_missing_delegations(id, 1);
                assert_eq!(refs.subst_key(id).unaccounted(), Some(1));
            }),
        );
        // The parent partial match depends on the failed child's account.
        let parent = "bindings in the match of n::pick<type-parameter-0-0, void> for <n::S, void>";
        let cause = Cause::Unaccounted("substitution/outcome");
        assert_eq!(named_causes(&incomplete), [(name, cause), (parent, cause)]);
        let (verdict, mut findings) = compare(&incomplete, &incomplete);
        assert_eq!(verdict, VerdictKind::Mismatch);
        findings.sort_unstable_by(|(_, a), (_, b)| a.cmp(b));
        assert_eq!(
            findings,
            [
                (FindingKind::DerivedIndeterminate, name.to_owned()),
                (FindingKind::DerivedIndeterminate, parent.to_owned()),
            ]
        );

        let rebound = parse("m", "B", "", &moved, SubstOutcome::Failed);
        let sections = changes(&pre, &rebound);
        assert!(sections.contains(&(name, "attempt")), "{sections:?}");
        let success = parse("m", "A", "using missing = int;", &moved, SubstOutcome::Substituted);
        for post in [&rebound, &success] {
            let (verdict, findings) = compare(&pre, post);
            assert_eq!(verdict, VerdictKind::Mismatch, "{findings:?}");
            assert!(
                findings.contains(&(FindingKind::DerivedChanged, name.to_owned())),
                "{findings:?}"
            );
        }
    }
}

#[test]
fn deduction_attempt_compares_its_typed_step_and_outcome() {
    const SRC: &str = "template<int N> struct Box {};
        template<class T> using R = Box<sizeof(T)>;
        template<class T> void candidate(T);
        R<int> r;";
    let rules = RuleTable::empty();
    let attempted = |step, outcome, unaccounted| {
        inspect(
            SRC,
            &rules,
            false,
            Some(&|ast| {
                let template = ast
                    .decls
                    .ids()
                    .find(|&d| ast.decls.get(d).kind() == DeclKind::FunctionTemplate)
                    .expect("candidate");
                let refs = &mut ast.written_refs;
                let (_, target) = refs.subst_keys().next().expect("committed alias substitution");
                let edge = SubstDelegation {
                    kind: target.kind,
                    template: target.template,
                    args: target.args,
                    extra: 0,
                };
                let failure = (outcome == SubstOutcome::Failed).then_some(SubstFail {
                    entry: None,
                    child: SubstFail::NO_CHILD,
                    reason: FailReason::MISMATCH,
                });
                refs.commit_subst_with_account(
                    SubstKind::Deduction,
                    outcome,
                    template,
                    edge.args,
                    DeductionExtra::new(step, 0, 0).encode(),
                    &[],
                    &[],
                    SubstAccountCommit {
                        unaccounted,
                        delegations: &[edge],
                        failure,
                        ..SubstAccountCommit::default()
                    },
                )
                .expect("attempt with a linked delegation and no standalone lookup rows");
            }),
        )
    };
    let rejected = attempted(DeductionStep::Deduce, SubstOutcome::Rejected, 0);
    let failed = attempted(DeductionStep::Deduce, SubstOutcome::Failed, 0);
    let different_step = attempted(DeductionStep::Post, SubstOutcome::Rejected, 0);
    let success = image(SRC, &rules, false);
    for image in [&rejected, &failed, &different_step] {
        assert_eq!(image.count("units.deduction"), 1);
        assert!(named_causes(image).is_empty(), "{:?}", named_causes(image));
        assert_verdict(image, image, VerdictKind::Verified, &[]);
        assert_eq!(deduction_changes(image, &success), 1, "one-sided attempt");
        assert_eq!(deduction_changes(&success, image), 1, "one-sided attempt");
    }
    assert_eq!(deduction_changes(&rejected, &failed), 1, "same identity, changed outcome");
    assert_eq!(deduction_changes(&rejected, &different_step), 2, "distinct step identities");

    for outcome in [SubstOutcome::Failed, SubstOutcome::Rejected] {
        let incomplete = attempted(DeductionStep::Deduce, outcome, 1);
        let causes = named_causes(&incomplete);
        let [(name, cause)] = causes.as_slice() else { panic!("{causes:?}") };
        assert!(name.starts_with("bindings in deduction of "), "{causes:?}");
        assert_eq!(*cause, Cause::Unaccounted("substitution/outcome"));
        assert_verdict(
            &incomplete,
            &incomplete,
            VerdictKind::Mismatch,
            &[(FindingKind::DerivedIndeterminate, name)],
        );
    }
}

fn deduction_changes(pre: &Image, post: &Image) -> usize {
    let (verdict, findings) = compare(pre, post);
    assert_eq!(verdict, VerdictKind::Mismatch, "{findings:?}");
    assert!(
        findings.iter().all(|(kind, name)| *kind == FindingKind::DerivedChanged
            && name.starts_with("bindings in deduction of ")),
        "{findings:?}"
    );
    findings.len()
}

/// Kiln WP-4742 is the missing typed coordinate for reached and failing
/// occurrences in deduction. A numeric zero does not supply that identity.
#[test]
fn known_limit_deduction_lookup_has_no_attempt_coordinate() {
    const FAILED: &str = "struct X {};
        template<class T> typename T::member pick(T) { return 1; }
        long pick(...) { return 0; }
        int use() { return pick(X{}); }";
    const REJECTED: &str = "template<class T> struct Strip { using type = T; };
        template<class T> struct Strip<T&> { using type = T; };
        template<class T> T&& forward(typename Strip<T>::type& x) {
            return static_cast<T&&>(x);
        }
        template<class T> T&& forward(typename Strip<T>::type&& x) {
            return static_cast<T&&>(x);
        }
        struct X {};
        X& use(X& x) { return forward<X&>(x); }";
    let rules = RuleTable::empty();
    for (source, outcome) in [(FAILED, SubstOutcome::Failed), (REJECTED, SubstOutcome::Rejected)] {
        let image = inspect(
            source,
            &rules,
            false,
            Some(&|ast| {
                let refs = &ast.written_refs;
                let (id, key) = refs
                    .subst_keys()
                    .find(|(_, key)| key.kind == SubstKind::Deduction && key.outcome == outcome)
                    .expect("PR4 deduction attempt with a reached lookup");
                assert_eq!(key.unaccounted(), Some(0));
                assert_eq!(refs.subst_fail(id).is_some(), outcome == SubstOutcome::Failed);
                assert!(!refs.subst_rows(id).is_empty());
                assert_eq!(refs.subst_region(ast, id).count(), 0);
            }),
        );
        let causes = named_causes(&image);
        assert!(
            causes.iter().any(|(name, cause)| name.starts_with("bindings in deduction of ")
                && *cause == Cause::Unaccounted("substitution/attempt-entry")),
            "{outcome:?}: {causes:?}"
        );
        assert_eq!(compare(&image, &image).0, VerdictKind::Mismatch);
    }
}
