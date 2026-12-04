//! Review-249 probes on the claims (A-applied's fixed point, ViewSplit's claim).

use super::*;

/// A two-step chain: the declarator `a::f` (line 3, in the staying opening) is
/// declined; the global declarator `legacy::f` (line 4) found `f` through its shadow
/// and must refuse `shadow_declined`; `z::f` in `main` (line 5) found through the
/// second declarator's shadow must refuse in turn (the fixed point's second step).
const CHAIN: &str = "namespace a { inline int f(int) { return 2; } }\nnamespace legacy { namespace a { inline int f(int) { return 1; } } }\nnamespace legacy { using a::f; inline int g() { return f(1); } }\nnamespace z { using legacy::f; }\nint main() { return z::f(1); }\n";

#[test]
fn zz_review_249_fixed_point_two_steps() {
    let s = one("zz249-chain", &[("a.cpp", CHAIN)], None, "stay legacy::g\n");
    eprintln!("ZZPROBE chain undeclined:\n{}", dump(&s));
    let s = one_declining("zz249-chaind", &[("a.cpp", CHAIN)], None, "stay legacy::g\n", &["3:a::f"]);
    eprintln!("ZZPROBE chain declined:\n{}", dump(&s));
    assert_refused(&s, "a.cpp", "a::f", Reason::SpellRejected);
    assert_refused(&s, "a.cpp", "legacy::f", Reason::ShadowDeclined);
    assert_refused(&s, "a.cpp", "z::f", Reason::ShadowDeclined);
}

/// The same chain written in the reverse row order: the dependent use comes before
/// the second declarator in the file, so one pass in file order cannot finish.
const CHAIN_REV: &str = "namespace a { inline int f(int) { return 2; } }\nnamespace legacy { namespace a { inline int f(int) { return 1; } } }\nnamespace legacy { using a::f; inline int g() { return f(1); } }\nnamespace z { using legacy::f; }\ninline int u() { return z::f(1); }\nnamespace z { inline int w() { return f(1); } }\nint main() { return u() + z::w(); }\n";

#[test]
fn zz_review_249_fixed_point_rev() {
    let s = one_declining("zz249-chainr", &[("a.cpp", CHAIN_REV)], None, "stay legacy::g\n", &["3:a::f"]);
    eprintln!("ZZPROBE chain_rev declined:\n{}", dump(&s));
    assert_refused(&s, "a.cpp", "legacy::f", Reason::ShadowDeclined);
    assert_refused(&s, "a.cpp", "z::f", Reason::ShadowDeclined);
}

/// A cycle of using-declarations in staying code, one declarator declined: the fixed
/// point terminates and both names through the cycle refuse.
const CYCLE: &str = "namespace legacy { namespace p { inline int f(int) { return 1; } } }\nnamespace a { inline int f(long) { return 3; } }\nnamespace b { inline int f(char) { return 4; } }\nnamespace a { using legacy::p::f; }\nnamespace b { using a::f; }\nnamespace a { using b::f; }\nint main() { return a::f(1) + b::f(1) - 2; }\n";

#[test]
fn zz_review_249_fixed_point_cycle() {
    let s = one("zz249-cycle", &[("a.cpp", CYCLE)], None, "");
    eprintln!("ZZPROBE cycle undeclined:\n{}", dump(&s));
    let s = one_declining("zz249-cycled", &[("a.cpp", CYCLE)], None, "", &["4:legacy::p::f"]);
    eprintln!("ZZPROBE cycle declined:\n{}", dump(&s));
    for text in ["a::f", "b::f"] {
        let got: Vec<_> = s.claims().iter().filter(|c| c.text == text).collect();
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got.iter().all(|c| c.stance == Stance::Refuse && c.reason == Reason::ShadowDeclined && !c.pins.is_empty()), "{got:?}");
    }
}

/// ViewSplit's claim: the dependent call of `rq_spell_view_split_across_namespaces`
/// must be a refusal `view_split`, not only a proposal.
#[test]
fn zz_review_249_view_split_claim() {
    let text = "namespace legacy::a { inline int f(int) { return 1; } }\nnamespace legacy::b { inline int f(long) { return 2; } }\nusing namespace legacy::a;\nusing namespace legacy::b;\ntemplate <class T> int w(T x) { return (f)(x); }\nint u() { return w(1); }\n";
    let s = one("zz249-vs", &[("a.cpp", text)], None, "");
    eprintln!("ZZPROBE view_split:\n{}", dump(&s));
    assert_refused(&s, "a.cpp", "f", Reason::ViewSplit);
}
