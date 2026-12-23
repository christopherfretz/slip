//! Positions that two sentences of `spec/landed/migrate/WP-569.md` cover and that do
//! not stop the run. Each test pins what the run does today.
use super::*;

/// The stop reason of `body` in `legacy`, and whether an unrelated function in another
/// translation unit moves.
fn moves(tag: &str, setup: &str, body: &str) -> (String, bool) {
    let a = format!("{setup}\n// apart\n// apart\nnamespace legacy {{ {body} }}\n");
    let b = "namespace legacy { int elsewhere() { return 0; } }\n";
    let files = [("a.cpp", a.as_str()), ("b.cpp", b)];
    let (patch, _, summary) = wp343_run_image(
        &format!("zz-positions-{tag}"),
        &files,
        &["a.cpp", "b.cpp"],
        false,
        None,
        &[],
        &|_, _| (),
    );
    let stop = get_str(&summary, "stop_reason").unwrap().to_owned();
    (stop, patch.contains("+namespace acme { int elsewhere() { return 0; } }"))
}

/// "A block-scope `extern` declaration …, in a lambda in an `alignas` of a class head or
/// in a `static_assert`, fails the extract": not where a declaration owns the lambda.
#[test]
fn zz_a_block_scope_extern_in_a_lambda_a_declaration_owns_moves() {
    let lambda = "[] { extern int gv; return 8; }()";
    for (tag, body) in [
        ("template-head", "template <class T> struct alignas($) A { T v; };"),
        ("nested-head", "struct O { struct alignas($) I { int v; }; };"),
        ("local-head", "int f() { struct alignas($) I { int v; }; return 0; }"),
        ("variable-head", "struct alignas($) A { int v; } a;"),
        ("class-assert", "struct S { static_assert($ == 8); };"),
        ("block-assert", "int f() { static_assert($ == 8); return 0; }"),
    ] {
        let run = moves(tag, "namespace legacy { int gv = 1; }", &body.replace('$', lambda));
        assert_eq!(run, ("refusal_free".to_owned(), true), "{tag}");
    }
}

/// "a lambda in a guide template's parameter stops the run": not in a guide template of
/// a member class template, nor in a parameter's default argument.
#[test]
fn zz_a_lambda_in_a_guide_template_that_does_not_stop_the_run() {
    let class = "template <class T> struct Dg { Dg(T *, int) {} };";
    for (tag, body) in [
        (
            "member-guide",
            format!(
                "struct O {{ {class} \
                 template <class T> Dg(T *, Arg<[] {{ return 4; }}()>) -> Dg<T>; }};"
            ),
        ),
        (
            "default-argument",
            format!(
                "{class} template <class T> Dg(T *, char, int = [] {{ return 4; }}()) -> Dg<T>;"
            ),
        ),
    ] {
        let run = moves(tag, "template <int> struct Arg {};", &body);
        assert_eq!(run, ("refusal_free".to_owned(), true), "{tag}");
    }
}
