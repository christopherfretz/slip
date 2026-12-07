//! Review probes for WP-332: Deduction attempts that end at the `Default`
//! step and NTTP-type failures under explicit template arguments, read from
//! real Kiln records (Kiln §18.14.12).

use super::*;

/// A function template whose default template argument fails in SFINAE:
/// the attempt ends at `DeductionStep::Default` (Kiln §18.14.12).
const DEFAULT_STEP: &str = "namespace NS {
struct A { struct first { MEMBER }; };
struct B { struct first {}; };
struct S : BASE {};
template<class T, class U = typename T::first::missing> int pick(T);
long pick(...);
long use() { return pick(S{}); }
}";

/// An explicitly specified class argument whose dependent NTTP type fails.
const NTTP_EXPLICIT: &str = "namespace NS {
struct A { struct first { MEMBER }; };
struct B { struct first {}; };
struct S : BASE {};
template<class T, typename T::first::missing* N = nullptr> int pick(int);
template<class T> long pick(long);
long use() { return pick<S>(0); }
}";

fn source(pattern: &str, ns: &str, base: &str, member: &str) -> String {
    let s = pattern.replace("NS", ns).replace("BASE", base).replace("MEMBER", member);
    if ns == "m" { format!("\n\n{s}") } else { s }
}

type KeyFact = (SubstKind, SubstOutcome, Option<u16>, bool, usize, Option<u32>);

fn keys_of(ast: &Ast) -> Vec<KeyFact> {
    let refs = &ast.written_refs;
    let mut v: Vec<_> = refs
        .subst_keys()
        .map(|(id, k)| {
            (
                k.kind,
                k.outcome,
                k.unaccounted(),
                refs.subst_diverged(id),
                refs.subst_rows(id).len(),
                k.deduction().map(|e| e.step as u32),
            )
        })
        .collect();
    v.sort_by_key(|f| format!("{f:?}"));
    v
}

fn probe(pattern: &str, ns: &str, base: &str, member: &str, rules: &RuleTable) -> (Image, Vec<KeyFact>) {
    let facts = std::cell::RefCell::new(Vec::new());
    let img = inspect(
        &source(pattern, ns, base, member),
        rules,
        false,
        Some(&|ast| *facts.borrow_mut() = keys_of(ast)),
    );
    (img, facts.into_inner())
}

fn run(label: &str, pattern: &str) {
    let moved = rules().0;
    let empty = RuleTable::empty();
    let (pre, pre_keys) = probe(pattern, "n", "A", "", &empty);
    let (moved_img, _) = probe(pattern, "m", "A", "", &moved);
    let (rebound, rebound_keys) = probe(pattern, "m", "B", "", &moved);
    let (success, success_keys) = probe(pattern, "m", "A", "using missing = long;", &moved);
    eprintln!("{label} pre keys: {pre_keys:?}");
    eprintln!("{label} pre causes: {:?}", named_causes(&pre));
    eprintln!("{label} rebound keys: {rebound_keys:?}");
    eprintln!("{label} success keys: {success_keys:?}");
    let equal = compare(&pre, &moved_img);
    eprintln!("{label} equal move: {equal:?}");
    let attempt = pre_keys.iter().any(|f| matches!(f.1, SubstOutcome::Failed | SubstOutcome::Rejected));
    assert!(attempt, "{label}: expected a committed attempt key");
    // An equal move verifies when the attempt is complete, or refuses by name.
    if named_causes(&pre).is_empty() {
        assert_eq!(equal.0, VerdictKind::Verified, "{label} equal move: {equal:?}");
    } else {
        assert_eq!(equal.0, VerdictKind::Mismatch, "{label} equal move: {equal:?}");
    }
    // WA: a rebound lookup before the failure, and a later success, must not verify.
    for (what, post) in [("rebound", &rebound), ("success", &success)] {
        let got = compare(&pre, post);
        eprintln!("{label} {what}: {got:?}");
        assert_eq!(got.0, VerdictKind::Mismatch, "{label} {what}: {got:?}");
        assert!(
            got.1.iter().any(|(_, n)| n.starts_with("bindings in ")),
            "{label} {what}: the attempt unit must carry the change: {got:?}"
        );
    }
}

#[test]
fn zz_default_step_deduction_attempt() {
    run("default-step", DEFAULT_STEP);
}

#[test]
fn zz_nttp_type_failure_under_explicit_arguments() {
    run("nttp-explicit", NTTP_EXPLICIT);
}
