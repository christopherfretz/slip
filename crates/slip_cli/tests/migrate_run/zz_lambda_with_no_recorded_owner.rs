//! Probes: a held name in a lambda Kiln records as the namespace's own, though
//! the lambda is written inside a declaration that has a unit.
use super::*;

const DEP: &str = "#pragma once\nnamespace legacy {\n\
    struct B { static constexpr int k() { return 4; } };\n}\n\
    #define DEPK() B::k()\n";
const MOVED: [&str; 2] = [
    "namespace acme { int unrelated() { return 0; } }",
    "namespace acme { int elsewhere() { return 0; } }",
];

/// Migrates `a.cpp` (`body`, then an unrelated function) and `b.cpp` (another
/// unrelated function). Returns the stop reason, the first round's refusals
/// that pinned nothing, and the added lines.
fn ran(tag: &str, body: &str) -> (String, Option<u64>, Vec<String>) {
    let a = format!(
        "#include \"dep/dep.h\"\n{body}\n// apart\n// apart\n\
         namespace legacy {{ int unrelated() {{ return 0; }} }}\nint main() {{ return 0; }}\n"
    );
    let b = "namespace legacy { int elsewhere() { return 0; } }\n";
    let files = [("a.cpp", a.as_str()), ("b.cpp", b), ("dep/dep.h", DEP)];
    let (patch, _, summary) = wp343_run_image(
        &format!("zz-{tag}"),
        &files,
        &["a.cpp", "b.cpp"],
        false,
        None,
        &[],
        &|_, _| {},
    );
    let lines = patch
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .map(|l| l[1..].to_owned())
        .collect();
    (
        get_str(&summary, "stop_reason").unwrap().to_owned(),
        get_u64(&rounds_of(&summary)[0], "macro_pin_none"),
        lines,
    )
}

fn shape(tag: &str, body: &str) {
    // The control: the same refused name with no lambda around it. It pins the
    // declaration, and everything else moves.
    let plain = ran(&format!("{tag}-plain"), &body.replace("$", "DEPK()"));
    assert_eq!(plain, ("refusal_free".to_owned(), Some(0), MOVED.map(str::to_owned).to_vec()));
    let lambda = ran(&format!("{tag}-lambda"), &body.replace("$", "[] { return DEPK(); }()"));
    assert_eq!(lambda, plain, "{tag}: the lambda costs the whole run");
}

#[test]
fn zz_a_lambda_in_an_enumeration_base_keeps_the_enumeration() {
    shape(
        "enum-base",
        "template <int N> struct Int { using type = int; };\n\
         namespace legacy { enum E : Int<$>::type { e = 4 }; }",
    );
}

#[test]
fn zz_a_lambda_in_an_explicit_instantiation_keeps_it() {
    shape(
        "instantiation",
        "template <int N> struct Arg {};\n\
         namespace legacy { template <class T> struct Q {}; }\n\
         namespace legacy { template struct Q<Arg<$>>; }",
    );
}

#[test]
fn zz_a_lambda_in_a_class_alignment_keeps_the_class() {
    shape("alignas", "namespace legacy { struct alignas($) Aligned { int v = 4; }; }");
}

#[test]
fn zz_a_lambda_in_a_class_attribute_keeps_the_class() {
    shape(
        "attribute",
        "namespace legacy { struct __attribute__((aligned($))) Aligned { int v = 4; }; }",
    );
}

#[test]
fn zz_a_lambda_in_a_specialization_argument_keeps_the_specialization() {
    shape(
        "specialization",
        "namespace legacy { template <int N> struct Q {}; }\n// apart\n// apart\n\
         namespace legacy { template <> struct Q<$> { int v = 1; }; }",
    );
}

/// Two steps up: the innermost lambda is a default argument of a lambda that is
/// itself a default argument of the variable's lambda. Passes; it fails with
/// `unit_unknown` once `holder::unit_holding` stops after the first owner.
#[test]
fn zz_a_lambda_two_owners_deep_keeps_the_variable() {
    shape(
        "two-owners",
        "namespace legacy { inline auto f = [](int v = [](int w = $) { return w; }()) \
         { return v; }; }",
    );
}

/// Here no unit holds the name, with a lambda or without. The site should be
/// listed and the run go on: the other file has nothing to do with it.
#[test]
fn zz_a_site_no_unit_holds_leaves_the_other_file_moving() {
    for (tag, x) in [("assert-lambda", "[] { return DEPK(); }()"), ("assert-plain", "DEPK()")] {
        let (stop, _, lines) =
            ran(tag, &format!("namespace legacy {{ static_assert({x} == 4); }}"));
        assert!(lines.contains(&MOVED[1].to_owned()), "{tag}: {stop}, {lines:?}");
    }
}

/// Found on the way, no lambda and no refused name: a function declared at
/// block scope and nowhere else ends the run in an internal error.
#[test]
fn zz_a_function_declared_only_at_block_scope() {
    let (stop, _, lines) =
        ran("block-only", "namespace legacy { inline int f() { int g(int); return 1; } }");
    assert_eq!(stop, "refusal_free", "{lines:?}");
}

/// Found on the way, no lambda: a name a `using enum` brings, in a function
/// that stays, ends the run with `unit_unknown`.
#[test]
fn zz_a_name_a_using_enum_brings_in_a_function_that_stays() {
    let (stop, _, lines) = ran(
        "using-enum",
        "namespace legacy { enum class E { a = 4 }; using enum E; }\n// apart\n// apart\n\
         namespace legacy { inline int g() { return DEPK() + int(a); } }",
    );
    assert_eq!(stop, "refusal_free", "{lines:?}");
}

/// Found on the way, no held name: Kiln rejects `friend R;` in a class local to
/// a lambda in a template parameter's default. Clang accepts it.
#[test]
fn zz_a_class_befriended_in_a_template_parameter_default() {
    let (stop, _, lines) = ran(
        "friend-default",
        "namespace legacy { struct R { static constexpr int v = 0; }; }\n// apart\n// apart\n\
         namespace legacy { template <int N = [] { struct L { friend R; int v = 4; }; \
         return L().v; }()> int nf() { return N; } }",
    );
    assert_eq!(stop, "refusal_free", "{lines:?}");
}
