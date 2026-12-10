//! Review probes for WP-380 (Kiln pin with WP-4963): namespace-scope operator
//! declarators written through a directive pair, in shapes beside the PR's two
//! new tests. Each runs `migrate run` end to end; the helper compiles every
//! post-image with Clang, and verify judges the image. A probe fails when a
//! post-image does not compile, or when verify accepts an image whose
//! declarator is not the one the fixture names.
use super::*;

const OWN: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
    namespace detail { int moving_detail(); }\n}\n";
const HEAD: &str = "#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n\
    namespace legacy { int owned_fn() { return 1; } \
    namespace detail { int moving_detail() { return 2; } } }\n";

fn run(tag: &str, dep: &str, own: &str, body: &str) -> (String, Value, Value) {
    let a = format!("{HEAD}{body}");
    let (patch, report, summary) = wp343_run_edited(
        tag,
        &[("dep/keep.h", dep), ("own.h", own), ("a.cpp", a.as_str())],
        &["a.cpp"],
        false,
    );
    eprintln!(
        "== {tag}\n{patch}\nsummary stop={:?} rounds={:?} plan={:?}\nverdict={:?}",
        get_str(&summary, "stop_reason"),
        get_u64(&summary, "rounds_run"),
        get_str(&summary, "plan_state"),
        get_str(&report, "verdict")
    );
    assert_ne!(get_str(&summary, "stop_reason"), Some("pin_none"), "{tag}: {summary:?}");
    (patch, report, summary)
}

/// The rooted line the patch adds for `needle`, if any.
fn added_with<'a>(patch: &'a str, needle: &str) -> Vec<&'a str> {
    patch.lines().filter(|l| l.starts_with('+') && l.contains(needle)).collect()
}

/// Trailing-return spelling of the WP-4963 operator.
#[test]
fn zz_review_105_trailing_return_namespace_operator() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nBig operator+(const Big &a, long b);\n}\n}\n";
    let body = "auto detail::operator+(const Big &a, long b) -> Big { return Big{a.v + int(b)}; }\n\
        int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2).v; }\n";
    let (patch, report, _) = run("zz105-trailing", dep, OWN, body);
    for l in added_with(&patch, "operator+") {
        assert!(l.contains("::legacy::detail::operator+"), "{l}\n{patch}");
    }
    if report != Value::Null {
        assert!(matches!(get_str(&report, "verdict"), Some("verified" | "rejected")), "{report:?}");
    }
}

/// A literal operator through the pair (WP-4963 also admits literal-operator-ids).
/// Fails on main and at this pin: the run stops `pin_none` (`spell_rejected`).
#[test]
fn zz_review_105_literal_operator() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nBig operator\"\"_big(unsigned long long v);\n}\n}\n";
    let body = "Big detail::operator\"\"_big(unsigned long long v) { return Big{int(v)}; }\n\
        int user() { return owned_fn() + dep_anchor() + moving_detail() + (2_big).v; }\n";
    let (patch, _, _) = run("zz105-literal", dep, OWN, body);
    for l in added_with(&patch, "operator\"\"") {
        assert!(l.contains("::legacy::detail::operator\"\"_big"), "{l}\n{patch}");
    }
}

/// An operator template through the pair.
#[test]
fn zz_review_105_operator_template() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\ntemplate <class T> Big operator+(const Big &a, T b);\n}\n}\n";
    let body = "template <class T> Big detail::operator+(const Big &a, T b) { return Big{a.v + int(b)}; }\n\
        int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2).v; }\n";
    let (patch, _, _) = run("zz105-template", dep, OWN, body);
    for l in added_with(&patch, "operator+") {
        assert!(l.contains("::legacy::detail::operator+"), "{l}\n{patch}");
    }
}

/// The operator is declared in the owned `legacy::detail` and defined through
/// the pair. It stays with its parameter type (`legacy::detail::Big`), so the
/// image must keep declaration and rooted definition in one namespace.
#[test]
fn zz_review_105_moving_namespace_operator() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nint stays_detail();\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace detail { int moving_detail(); Big operator+(const Big &a, long b); }\n}\n";
    let body = "Big detail::operator+(const Big &a, long b) { return Big{a.v + int(b)}; }\n\
        int user() { return owned_fn() + dep_anchor() + moving_detail() + stays_detail() + (Big{1} + 2).v; }\n";
    let (patch, report, _) = run("zz105-moving", dep, own, body);
    // The operator stays with its parameter type's namespace: own.h keeps its
    // declaration in `legacy::detail` and a.cpp names it from the root there.
    assert!(
        patch.contains(
            "}} namespace legacy { namespace detail {\n+ Big operator+(const Big &a, long b);"
        ),
        "{patch}"
    );
    assert!(
        patch.contains("\n+Big (::legacy::detail::operator+)(const Big &a, long b) {"),
        "{patch}"
    );
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{report:?}");
}

/// Two overloads, one declared in the read-only `legacy::detail`, one in the
/// owned part; both stay with their parameter types, and both definitions
/// through the pair are rooted in `legacy::detail`.
#[test]
fn zz_review_105_overload_split_stay_and_move() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nstruct Small { int v; };\nBig operator+(const Big &a, long b);\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace detail { int moving_detail(); Small operator+(const Small &a, long b); }\n}\n";
    let body = "Big detail::operator+(const Big &a, long b) { return Big{a.v + int(b)}; }\n\
        Small detail::operator+(const Small &a, long b) { return Small{a.v - int(b)}; }\n\
        static_assert(sizeof(Big{1} + 2) == sizeof(Big));\n\
        int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2).v + (Small{1} + 2).v; }\n";
    let (patch, report, _) = run("zz105-split", dep, own, body);
    for l in added_with(&patch, "operator+)(const") {
        assert!(l.contains("(::legacy::detail::operator+)"), "{l}\n{patch}");
    }
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{report:?}");
}

/// The literal operator's definition through the pair, with no use of the suffix.
/// Fails on main and at this pin: the run stops `pin_none` (`spell_rejected`).
#[test]
fn zz_review_105_literal_operator_definition_only() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nBig operator\"\"_big(unsigned long long v);\n}\n}\n";
    let body = "Big detail::operator\"\"_big(unsigned long long v) { return Big{int(v)}; }\n\
        int user() { return owned_fn() + dep_anchor() + moving_detail(); }\n";
    let (patch, _, _) = run("zz105-literal-def", dep, OWN, body);
    for l in added_with(&patch, "operator\"\"") {
        assert!(l.contains("::legacy::detail::operator\"\"_big"), "{l}\n{patch}");
    }
}

/// A use of the stayer's literal suffix found through the pair, no definition
/// in the unit.
#[test]
fn zz_review_105_literal_suffix_use_only() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nBig operator\"\"_big(unsigned long long v);\n}\n}\n";
    let body = "int user() { return owned_fn() + dep_anchor() + moving_detail() + (2_big).v; }\n";
    run("zz105-literal-use", dep, OWN, body);
}
