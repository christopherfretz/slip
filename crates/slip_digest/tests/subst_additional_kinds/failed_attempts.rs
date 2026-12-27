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
        SubstKind::NttpType => (
            "template<class T, Void<typename T::first, typename T::first::missing>* N> struct Try {};",
            "Void<Try<T, nullptr>>",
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

/// Complete failed `Alias`, `DefaultArg` and `NttpType` attempts (Kiln §18.14.12)
/// compare under a move, a rebound lookup and a later success. An
/// incomplete account refuses the attempt and its parent.
#[test]
fn complete_failed_alias_default_and_nttp_type_are_compared() {
    let moved = rules().0;
    let empty = RuleTable::empty();
    for (kind, name) in [
        (SubstKind::Alias, "bindings in alias n::Try<n::S>"),
        (SubstKind::DefaultArg, "bindings in default argument 2 of n::Try for <n::S>"),
        // Kiln §18.14.12 (WP-4720): a failed NTTP type substitution.
        (SubstKind::NttpType, "bindings in a non-type parameter type of n::Try<n::S>"),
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
                refs.adjust_subst_unaccounted(id, 1);
                assert_eq!(refs.subst_key(id).unaccounted(), Some(1));
            }),
        );
        // The parent partial match depends on the failed child's account.
        let parent = "bindings in the match of n::pick<type-parameter-0-0, void> for <n::S, void>";
        let cause = Cause::Unaccounted("substitution/unaccounted");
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
    let attempted_for = |step, outcome, unaccounted, reason| {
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
                    reason,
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
    let attempted = |step, outcome, unaccounted| {
        attempted_for(step, outcome, unaccounted, FailReason::MISMATCH)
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
    // WP-630: another reason is another digest, also for two diagnostics that are
    // neighbours in Kiln's list, by whose position Kiln records them.
    let because = |reason| {
        let reason = FailReason::from_raw(reason).expect("a diagnostic");
        attempted_for(DeductionStep::Deduce, SubstOutcome::Failed, 0, reason)
    };
    let [first, second] = [0, 1].map(because);
    assert_verdict(&first, &because(0), VerdictKind::Verified, &[]);
    assert_eq!(deduction_changes(&first, &second), 1, "same identity, another diagnostic");
    assert_eq!(deduction_changes(&failed, &first), 1, "same identity, no diagnostic");

    for outcome in [SubstOutcome::Failed, SubstOutcome::Rejected] {
        let incomplete = attempted(DeductionStep::Deduce, outcome, 1);
        let causes = named_causes(&incomplete);
        let [(name, cause)] = causes.as_slice() else { panic!("{causes:?}") };
        assert!(name.starts_with("bindings in deduction of "), "{causes:?}");
        assert_eq!(*cause, Cause::Unaccounted("substitution/unaccounted"));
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

const FAILED_DEDUCTION: &str = "namespace NS {
struct A { struct first { MEMBER }; };
struct B { struct first {}; };
struct S : BASE {};
template<class T> typename T::first::missing pick(T);
long pick(...);
long use() { return pick(S{}); }
}";

const REJECTED_DEDUCTION: &str = "namespace NS {
template<class T> struct Strip { using type = T; };
template<class T> struct Strip<T&> { using type = T; };
template<class T> T&& forward(typename Strip<T>::type& x) {
    return static_cast<T&&>(x);
}
template<class T> T&& forward(typename Strip<T>::type&& x) {
    return static_cast<T&&>(x);
}
struct X {};
X& use(X& x) { return forward<X&>(x); }
}";

/// The attempt units of `outcome`'s Deduction keys whose lookup rows Kiln
/// places in the function template's declaration pattern (Kiln §18.14.12,
/// WP-4742: `subst_region` covers every Deduction key).
fn deduction_attempt(source: &str, rules: &RuleTable, outcome: SubstOutcome) -> Image {
    inspect(
        source,
        rules,
        true,
        Some(&|ast| {
            let refs = &ast.written_refs;
            let (id, key) = refs
                .subst_keys()
                .find(|(_, key)| key.kind == SubstKind::Deduction && key.outcome == outcome)
                .expect("PR4 deduction attempt with a reached lookup");
            assert_eq!(key.unaccounted(), Some(0));
            assert!(!refs.subst_diverged(id));
            let region: Vec<_> = refs.subst_region(ast, id).map(|(entry, ..)| entry).collect();
            assert!(!region.is_empty(), "WP-4742 pattern coordinates");
            let rows = refs.subst_rows(id);
            assert!(!rows.is_empty());
            assert!(rows.iter().all(|row| region.contains(&row.entry)), "rows in the region");
            let failure = refs.subst_fail(id);
            assert_eq!(failure.is_some(), outcome == SubstOutcome::Failed);
            if let Some(entry) = failure.and_then(|failure| failure.entry) {
                assert!(region.contains(&entry), "failure entry in the region");
            }
            // Kiln keeps Deduction's not-reached lists empty (§18.14.12).
            assert!(refs.subst_not_reached(id).is_empty());
        }),
    )
}

fn deduction_name(image: &Image) -> &str {
    let names: Vec<_> = image
        .output
        .names
        .iter()
        .map(|(_, name)| name.as_str())
        .filter(|name| name.starts_with("bindings in deduction of "))
        .collect();
    let &[name] = names.as_slice() else { panic!("one deduction attempt: {names:?}") };
    name
}

/// Kiln WP-4742 gives each reached and failing occurrence of a Deduction
/// attempt its pattern-relative coordinate (Kiln §18.14.12). Verify compares
/// the failed and the rejected attempt as any other attempt (`spec/digest.md`
/// §2.5 "Failed and rejected attempts"): an equal move verifies, and no
/// `substitution/attempt-entry` refusal remains.
#[test]
fn deduction_lookup_compares_at_its_pattern_coordinate() {
    let moved = rules().0;
    let empty = RuleTable::empty();
    for (source, outcome) in
        [(FAILED_DEDUCTION, SubstOutcome::Failed), (REJECTED_DEDUCTION, SubstOutcome::Rejected)]
    {
        let source = source.replace("BASE", "A").replace("MEMBER", "");
        let pre = deduction_attempt(&source.replace("NS", "n"), &empty, outcome);
        let relocated =
            deduction_attempt(&format!("\n\n{}", source.replace("NS", "m")), &moved, outcome);
        assert_eq!(pre.count("units.deduction"), 1, "{outcome:?}");
        assert!(named_causes(&pre).is_empty(), "{outcome:?}: {:?}", named_causes(&pre));
        assert_verdict(&pre, &pre, VerdictKind::Verified, &[]);
        assert_verdict(&pre, &relocated, VerdictKind::Verified, &[]);
        assert_eq!(changes(&pre, &relocated), []);
    }
}

/// A Deduction attempt that reaches a different binding before it fails,
/// or that succeeds after the move, changes the attempt (Kiln §18.14.12,
/// WP-4742; `spec/digest.md` §2.5). Successful deductions commit no key.
#[test]
fn deduction_attempt_rebinding_or_success_is_a_finding() {
    let moved = rules().0;
    let source = |ns: &str, base, member| {
        FAILED_DEDUCTION.replace("NS", ns).replace("BASE", base).replace("MEMBER", member)
    };
    let pre = deduction_attempt(&source("n", "A", ""), &RuleTable::empty(), SubstOutcome::Failed);
    let name = deduction_name(&pre);
    let rebound = deduction_attempt(&source("m", "B", ""), &moved, SubstOutcome::Failed);
    assert!(changes(&pre, &rebound).contains(&(name, "attempt")));
    let success = image(&source("m", "A", "using missing = long;"), &moved, false);
    assert_eq!(success.count("keys.deduction"), 0, "a successful deduction commits no key");
    for post in [&rebound, &success] {
        let (verdict, findings) = compare(&pre, post);
        assert_eq!(verdict, VerdictKind::Mismatch, "{findings:?}");
        assert!(findings.contains(&(FindingKind::DerivedChanged, name.to_owned())), "{findings:?}");
    }
}

/// A Deduction failure entry outside the function template's declaration
/// pattern has no coordinate in `subst_region` (Kiln §18.14.12, WP-4742).
/// It refuses by name (`spec/digest.md` §2.5 "Failed and rejected
/// attempts"), even on identical images.
#[test]
fn deduction_entry_outside_the_pattern_refuses() {
    const SRC: &str = "template<class T> struct Box { using type = typename T::type; };
        struct S { using type = int; };
        template<class T> using R = typename Box<T>::type;
        template<class T> void candidate(T);
        R<S> r;";
    let image = inspect(
        SRC,
        &RuleTable::empty(),
        false,
        Some(&|ast| {
            let template = ast
                .decls
                .ids()
                .find(|&d| ast.decls.get(d).kind() == DeclKind::FunctionTemplate)
                .expect("candidate");
            let refs = &ast.written_refs;
            let (alias, key) = refs.subst_keys().next().expect("committed alias substitution");
            let args = key.args;
            let pattern: Vec<_> = refs.subst_region_for(template, SubstKind::Deduction).collect();
            let (foreign, ..) = refs
                .subst_region(ast, alias)
                .find(|(entry, ..)| pattern.iter().all(|(own, ..)| own != entry))
                .expect("an entry of the alias pattern");
            let id = ast
                .written_refs
                .commit_subst_with_account(
                    SubstKind::Deduction,
                    SubstOutcome::Failed,
                    template,
                    args,
                    DeductionExtra::new(DeductionStep::Signature, 0, 0).encode(),
                    &[],
                    &[],
                    SubstAccountCommit {
                        unaccounted: 0,
                        failure: Some(SubstFail {
                            entry: Some(foreign),
                            child: SubstFail::NO_CHILD,
                            reason: FailReason::MISMATCH,
                        }),
                        ..SubstAccountCommit::default()
                    },
                )
                .expect("attempt with a foreign failure entry");
            assert!(ast.written_refs.subst_region(ast, id).all(|(entry, ..)| entry != foreign));
        }),
    );
    let causes = named_causes(&image);
    let [(name, cause)] = causes.as_slice() else { panic!("{causes:?}") };
    assert!(name.starts_with("bindings in deduction of "), "{causes:?}");
    assert_eq!(*cause, Cause::Unaccounted("substitution/attempt-entry"));
    assert_verdict(
        &image,
        &image,
        VerdictKind::Mismatch,
        &[(FindingKind::DerivedIndeterminate, name)],
    );
}

/// WP-802: the parts of a pattern that Kiln's selection coverage alone reads
/// (`EnclosingNttpType` 19 to `EnclosingArgs` 23, §18.19) are recorded, and none is in
/// the region of a key, whose entries an attempt writes with their part. So no two
/// images differ in one of them there. If this fails, a key has such a part: write its
/// `differ` pair.
#[test]
fn wp802_no_key_has_a_part_of_the_selection_coverage() {
    use RegionPart as P;
    const KINDS: [SubstKind; 9] = [
        SubstKind::PartialMatch,
        SubstKind::Alias,
        SubstKind::DefaultArg,
        SubstKind::Satisfaction,
        SubstKind::Deduction,
        SubstKind::NttpType,
        SubstKind::BaseClause,
        SubstKind::VarInit,
        SubstKind::ConstexprBody,
    ];
    let parts: Vec<P> = (19..=u8::MAX).map_while(P::from_u8).collect();
    let enclosing = [P::EnclosingNttpType, P::EnclosingTtpParams, P::EnclosingConstraint];
    let known = [&enclosing[..], &[P::AbbreviatedConstraint, P::EnclosingArgs]].concat();
    assert_eq!(parts, known, "a new part: does a key read it?");
    for part in parts {
        assert!(!KINDS.iter().any(|&kind| part.belongs_to(kind)), "{part:?}");
    }
    // A failed constraint, a failed deduction and a failed partial match stand beside
    // each repeated head, so the unit has keys whose regions are read.
    let keys = "namespace k { template <class T> struct Q { using type = typename T::type; };
template <class T> concept Has = requires { typename T::type; };
template <class T> requires Has<T> int f(T); int f(...);
template <class T> int g(T, typename T::type * = nullptr); int g(...);
template <class T, class = void> struct S {};
template <class T> struct S<T, typename T::type> {};
int all = f(1) + g(1) + sizeof(S<int>); }
constexpr bool ok(int) { return true; }
template <class T> struct Id { using type = T; };
template <class T> struct P {};
";
    for (part, head) in [
        (
            P::EnclosingNttpType,
            "template <class T, typename Id<T>::type N> struct G { void m(); };
             template <class T, typename Id<T>::type N> void G<T, N>::m() {}
             void use() { G<int, 1>().m(); }",
        ),
        (
            P::EnclosingTtpParams,
            "struct V { using type = int; }; template <int> struct X {};
             template <class T, template <typename T::type> class C> struct G { void m(); };
             template <class T, template <typename T::type> class C> void G<T, C>::m() {}
             void use() { G<V, X>().m(); }",
        ),
        (
            P::EnclosingConstraint,
            "template <class T> requires (ok(T{})) struct G { void m(); };
             template <class T> requires (ok(T{})) void G<T>::m() {}
             void use() { G<int>().m(); }",
        ),
        (
            P::EnclosingArgs,
            "template <class T, class U> struct G {};
             template <class T> struct G<T, P<T>> { struct N; };
             template <class T> struct G<T, P<T>>::N {};
             G<int, P<int>>::N use;",
        ),
    ] {
        let source = format!("{keys}{head}");
        inspect(
            &source,
            &RuleTable::empty(),
            false,
            Some(&|ast: &mut Ast| {
                let refs = &ast.written_refs;
                let written = refs.subst_regions().flat_map(|(_, spans)| spans);
                assert!(written.into_iter().any(|s| s.part == part), "{part:?} is recorded");
                let mut read = 0;
                for (id, key) in refs.subst_keys() {
                    for (_, of_key, _) in refs.subst_region(ast, id) {
                        assert!((of_key as u8) < 19, "{of_key:?} in a key of {:?}", key.kind);
                        read += 1;
                    }
                }
                assert!(read > 0, "no key has a region");
            }),
        );
    }
}
