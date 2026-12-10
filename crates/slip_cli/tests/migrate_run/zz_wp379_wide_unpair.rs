//! Review probe (WP-379), an attack that did not land. The `rebuilt` unpair
//! fires for every `rebuilt` refusal whose routes go through a pair, also one a
//! pin would cure. The attack: a generated file names `Sub::k` (a mover) and
//! `g()` (a mover reached through the directive and its pair); an unpair in
//! round 1 would refuse `g()` too and pin `g`. On the PR head the plan already
//! keeps `g` and the run is refusal-free in round 1, so no unpair happens.
use super::*;

const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n}\n";
const OWN: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint g();\n\
    namespace Sub {\nint k();\n}\n}\n";
const GEN: &str = "int h1() { return Sub::k(); }\nint h2() { return g(); }\n";
const A: &str = "#include \"own.h\"\nusing namespace legacy;\n\
    namespace legacy { int g() { return 1; } namespace Sub { int k() { return 2; } } }\n\
    #include \"gen/x.inc\"\nint user() { return h1() + h2() + dep_anchor(); }\n";

#[test]
fn zz_wp379_curable_rebuilt_refusal_keeps_the_pair() {
    let (patch, _report, summary) = wp343_run_rebuilt(
        "zz-wp379-wide",
        &[("dep/keep.h", DEP), ("own.h", OWN), ("gen/x.inc", GEN), ("a.cpp", A)],
        &["a.cpp"],
        false,
        Some("gen"),
    );
    // Observed on the PR head: the plan keeps `g` (named unqualified from the
    // generated file) and moves `Sub`; round 1 is refusal-free, so the shape
    // never reaches the `rebuilt` unpair. Kept as a record of the attack.
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    assert!(patch.contains("} namespace acme {\n namespace Sub {"), "{patch}");
    assert!(patch.contains("} namespace legacy {\n int g()"), "{patch}");
}
