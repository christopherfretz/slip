//! Review probes (round 2): namespace-witness order variants the permanent
//! tests do not cover. Each fixture states the C++ answer (the plain-source
//! witness); a fact must give that witness or be incomplete. A complete fact
//! that names a different witness, or none where one exists, is a dropped or
//! wrong witness.

use std::collections::BTreeSet;

use slip_model::Digest;
use slip_model::migrate::{FACT_KIND_OWNED_REFS, OwnedRefsFact};

use super::SurveyFixture;

/// A missing kind-29 row reads as a complete fact naming no unit.
fn owned_refs(survey: &SurveyFixture, file: &str) -> OwnedRefsFact {
    survey
        .row_payload(0, file, FACT_KIND_OWNED_REFS)
        .map(|payload| OwnedRefsFact::from_bytes(&payload).unwrap())
        .unwrap_or(OwnedRefsFact { incomplete: false, units: Vec::new() })
}

fn unit(survey: &SurveyFixture, file: &str, name: &str) -> Digest {
    let found: BTreeSet<_> = survey
        .root_entities(0, file)
        .entities
        .iter()
        .filter(|entity| entity.name == name)
        .map(|entity| entity.unit)
        .collect();
    assert_eq!(found.len(), 1, "expected one unit for {name} in {file}: {found:?}");
    *found.first().unwrap()
}

fn fixture(name: &str, macros: &str, uses: &str) -> SurveyFixture {
    SurveyFixture::build(
        name,
        &[
            ("api.h", "namespace legacy { namespace detail {} }\n"),
            ("mac.h", macros),
            ("use.h", uses),
            ("main.cpp", "#include \"api.h\"\n#include \"mac.h\"\n#include \"use.h\"\n"),
        ],
        &[("main.cpp", &[])],
        false,
    )
}

/// `expected`: the plain-source witness name in use.h, or None for no witness.
/// Returns whether the fact was exact (not incomplete). The directive's
/// row is filed under use.h always and under mac.h only when the
/// directive is written in the macro body (`body_use`).
fn check(name: &str, macros: &str, uses: &str, expected: Option<&str>) -> bool {
    let body_use = !uses.contains("using namespace") && !uses.contains("namespace al =");
    check_in(name, macros, uses, expected, if body_use { &["mac.h", "use.h"] } else { &["use.h"] })
}

fn check_in(name: &str, macros: &str, uses: &str, expected: Option<&str>, files: &[&str]) -> bool {
    let survey = fixture(name, macros, uses);
    let want: Vec<Digest> = expected.map(|n| unit(&survey, "use.h", n)).into_iter().collect();
    let mut exact = true;
    for &file in files {
        let fact = owned_refs(&survey, file);
        eprintln!("{name}: {file}: {fact:?} (want {expected:?})");
        if fact.incomplete {
            exact = false;
            continue;
        }
        // A complete fact must hold exactly the C++ witness among the
        // namespace's units (other names in the file may add units; this
        // fixture has none).
        assert_eq!(fact.units, want, "{name}: {file}: wrong complete witness");
    }
    exact
}

#[test]
fn zz_review_r2_use_in_first_argument_decl_in_second_swapped() {
    // Expansion: namespace legacy::detail { int f(); } using namespace legacy::detail;
    check(
        "swap-decl-first",
        "#define SWAP(a, b) b a\n",
        "SWAP(using namespace legacy::detail;, namespace legacy::detail { int f(); })\n",
        Some("legacy::detail::f()"),
    );
}

#[test]
fn zz_review_r2_use_before_decl_by_argument_swap() {
    // Expansion: using namespace legacy::detail; namespace legacy::detail { int f(); }
    check(
        "swap-use-first",
        "#define SWAP(a, b) b a\n",
        "SWAP(namespace legacy::detail { int f(); }, using namespace legacy::detail;)\n",
        None,
    );
}

#[test]
fn zz_review_r2_decl_and_use_in_one_argument() {
    let exact = check(
        "one-argument",
        "#define ID(x) x\n",
        "ID(namespace legacy::detail { int f(); } using namespace legacy::detail;)\n",
        Some("legacy::detail::f()"),
    );
    eprintln!("one-argument exact={exact}");
}

#[test]
fn zz_review_r2_use_in_argument_decl_in_body() {
    check(
        "use-arg-decl-body",
        "#define M(u) namespace legacy::detail { int f(); } u\n",
        "M(using namespace legacy::detail;)\n",
        Some("legacy::detail::f()"),
    );
}

#[test]
fn zz_review_r2_use_in_argument_before_body_decl() {
    check(
        "use-arg-before-body-decl",
        "#define M(u) u namespace legacy::detail { int f(); }\n",
        "M(using namespace legacy::detail;)\n",
        None,
    );
}

#[test]
fn zz_review_r2_argument_expanded_twice() {
    check(
        "twice",
        "#define TWICE(x) x x\n",
        "TWICE(namespace legacy::detail { int f(); })\nusing namespace legacy::detail;\n",
        Some("legacy::detail::f()"),
    );
}

#[test]
fn zz_review_r2_inner_macro_decl_in_body() {
    check(
        "inner-macro",
        "#define D() int f();\n#define M() namespace legacy::detail { D() } using namespace legacy::detail;\n",
        "M()\n",
        Some("legacy::detail::f()"),
    );
}

#[test]
fn zz_review_r2_earlier_file_witness_beats_uncertified_macro_candidate() {
    // g in plain source precedes the macro, so it precedes both the use and
    // the same-expansion candidate f: the exact answer {g} must hold.
    let exact = check(
        "file-first-then-macro",
        "#define M(d) namespace legacy::detail { d } using namespace legacy::detail;\n",
        "namespace legacy::detail { int g(); }\nM(int f();)\n",
        Some("legacy::detail::g()"),
    );
    assert!(exact, "plain-source-ordered first witness became incomplete");
}

#[test]
fn zz_review_r2_later_file_candidate_with_uncertified_macro_candidate() {
    check(
        "macro-then-later-file",
        "#define M(d) namespace legacy::detail { d } using namespace legacy::detail;\n",
        "M(int f();)\nnamespace legacy::detail { int g(); }\n",
        Some("legacy::detail::f()"),
    );
}

#[test]
fn zz_review_r2_alias_use_in_argument_swapped() {
    check(
        "alias-swap",
        "#define SWAP(a, b) b a\n",
        "SWAP(namespace al = legacy::detail;, namespace legacy::detail { int f(); })\n",
        Some("legacy::detail::f()"),
    );
}

#[test]
fn zz_review_r2_variadic_reorder() {
    check(
        "variadic",
        "#define LAST(a, ...) __VA_ARGS__ a\n",
        "LAST(using namespace legacy::detail;, namespace legacy::detail { int f(); int g(); })\n",
        Some("legacy::detail::f()"),
    );
}

fn twice_included(name: &str, x: &str) -> SurveyFixture {
    SurveyFixture::build(
        name,
        &[
            ("api.h", "namespace legacy { namespace detail {} }\n"),
            ("x.h", x),
            ("main.cpp", "#include \"api.h\"\n#include \"x.h\"\n#define SECOND\n#include \"x.h\"\n"),
        ],
        &[("main.cpp", &[])],
        false,
    )
}

#[test]
fn zz_review_r2_header_included_twice_decl_in_first_inclusion() {
    // First inclusion declares f (later offset), second uses it (earlier
    // offset): the witness is f.
    let survey = twice_included(
        "twice-included-decl-first",
        "#ifdef SECOND\nusing namespace legacy::detail;\n#else\nnamespace legacy::detail { int f(); }\n#endif\n",
    );
    let want = vec![unit(&survey, "x.h", "legacy::detail::f()")];
    let fact = owned_refs(&survey, "x.h");
    eprintln!("twice-included-decl-first: {fact:?}");
    assert!(fact.incomplete || fact.units == want, "{fact:?}");
}

#[test]
fn zz_review_r2_header_included_twice_use_in_first_inclusion() {
    // First inclusion uses (later offset), second declares f (earlier
    // offset): no witness precedes the use.
    let survey = twice_included(
        "twice-included-use-first",
        "#ifdef SECOND\nnamespace legacy::detail { int f(); }\n#else\nusing namespace legacy::detail;\n#endif\n",
    );
    let fact = owned_refs(&survey, "x.h");
    eprintln!("twice-included-use-first: {fact:?}");
    assert!(fact.incomplete || fact.units.is_empty(), "{fact:?}");
}
