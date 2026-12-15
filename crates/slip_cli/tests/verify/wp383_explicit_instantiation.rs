//! WP-383: every explicit instantiation's written names reach an operand
//! unit (Kiln `spec/ast.md` §18.3, WP-5011: the directive's written
//! declaration holds them; `spec/landed/digest/WP-383.md`, T6).
//!
//! Each variant relocates `legacy` to `::acme` while the dependency keeps a
//! `legacy::X` of the same size as the owned `::X`. On the bad side the
//! directive's `X` (or `W`) is left as written, so in `acme` it names the
//! owned one: the program clang 19 builds still runs, and the image must
//! not verify. On the good side the name is qualified, `legacy::X`, and
//! the operand comparison succeeds. An extern instantiation without a
//! definition still fails the separate ABI proof (WP-453).

use super::wp327_namespace_operands::{assert_verified, verify_files};
use super::{Value, assert_verdict, groups};

const DEP: &str = "namespace legacy {
    struct X { int a; };
    template <class T> struct W { T t; };
}
";

const OWNED: &str = "struct X { int b; };
template <class T> struct W { T t; };
";

/// The texts of `main.cpp`: pre (`legacy`, `X` as written), bad (`acme`,
/// `X` as written) and good (`acme`, `legacy::X`). `body` names the
/// dependency's entities with `$X` and `$W`.
fn sides(head: &str, body: &str, tail: &str) -> [String; 3] {
    let text = |ns: &str, x: &str, w: &str| {
        let body = body.replace("$X", x).replace("$W", w);
        format!(
            "#include \"dep.h\"\n{OWNED}{head}namespace {ns} {{\n{body}}}\n{tail}int main() {{}}\n"
        )
    };
    [text("legacy", "X", "W"), text("acme", "X", "W"), text("acme", "legacy::X", "legacy::W")]
}

/// The bad image is not verified, with exactly `bad` as its findings'
/// groups (`(kind, name)`), and the good image verifies.
fn check(name: &str, body: &str, bad: &[(&str, &str)]) {
    check_files(name, "", body, "", &[], bad, assert_verified);
}

fn check_files(
    name: &str,
    head: &str,
    body: &str,
    tail: &str,
    extra: &[(&str, &str)],
    bad: &[(&str, &str)],
    check_good: fn(&super::Out, &Value),
) {
    let [pre, post_bad, post_good] = sides(head, body, tail);
    let side = |post: &str, post_x: &str| -> Vec<(String, String, String)> {
        let mut files = vec![("main.cpp".to_owned(), pre.clone(), post.to_owned())];
        for (file, text) in extra {
            let fill = |ns: &str, x: &str| text.replace("$NS", ns).replace("$X", x);
            files.push(((*file).to_owned(), fill("legacy", "X"), fill("acme", post_x)));
        }
        files
    };
    let run = |tag: &str, post: &str| -> (super::Out, Value) {
        let files = side(post, if tag == "good" { "legacy::X" } else { "X" });
        let refs: Vec<(&str, &str, &str)> =
            files.iter().map(|(f, a, b)| (f.as_str(), a.as_str(), b.as_str())).collect();
        verify_files(&format!("wp383-{name}-{tag}"), DEP, &refs)
    };
    let (out, report) = run("bad", &post_bad);
    assert_verdict(&out, &report, "not_verified");
    let want: Vec<(String, String)> =
        bad.iter().map(|&(k, n)| (k.to_owned(), n.to_owned())).collect();
    assert_eq!(groups(&report), want, "{name}: {out:?}");
    let (out, report) = run("good", &post_good);
    check_good(&out, &report);
}

/// WP-453. The fully qualified operand retains its meaning. An extern
/// instantiation alone still leaves the changed symbol without a definition.
pub(super) fn assert_missing_provider(out: &super::Out, report: &Value) {
    assert_verdict(out, report, "not_verified");
    assert_eq!(super::states(report), [1, 0, 0, 0, 0, 0, 0], "{out:?}");
    assert!(groups(report).is_empty(), "{out:?}");
    let findings = super::get(report, "abi_findings").as_array().unwrap();
    assert!(
        !findings.is_empty()
            && findings.iter().all(|r| {
                r.as_str().is_some_and(|s| s.ends_with("no definition in closed world"))
            }),
        "{out:?}"
    );
}

fn changed(unit: &str) -> (&str, &str) {
    ("derived_changed", unit)
}

#[test]
fn wp383_value_argument_sizeof() {
    check(
        "sizeof",
        "template <int N> int at() { return N; }\ntemplate int at<sizeof($X)>();\n",
        &[changed("legacy::at<4>()::<operands>")],
    );
}

#[test]
fn wp383_value_argument_alignof() {
    check(
        "alignof",
        "template <int N> int al() { return N; }\ntemplate int al<alignof($X)>();\n",
        &[changed("legacy::al<4>()::<operands>")],
    );
}

#[test]
fn wp383_value_argument_decltype() {
    check(
        "decltype",
        "template <int N> int dt() { return N; }\ntemplate int dt<sizeof(decltype($X{}))>();\n",
        &[changed("legacy::dt<4>()::<operands>")],
    );
}

#[test]
fn wp383_noexcept_operand() {
    check(
        "noexcept",
        "template <class T> void ne(T) noexcept(true) {}\n\
         template void ne(int) noexcept(sizeof($X) == 4);\n",
        &[changed("legacy::ne<int>(int)::<operands>")],
    );
}

/// A type argument is the specialisation's identity: the bad image
/// instantiates another specialisation.
#[test]
fn wp383_type_argument() {
    check(
        "type",
        "template <class T> int ty() { return 0; }\ntemplate int ty<$X>();\n",
        &[("removed", "legacy::ty<legacy::X>()"), ("added", "acme::ty<X>()")],
    );
}

/// A template-template argument is the specialisation's identity too.
#[test]
fn wp383_template_template_argument() {
    check(
        "template-template",
        "template <template <class> class TT> int tt() { return 0; }\ntemplate int tt<$W>();\n",
        &[("removed", "legacy::tt<legacy::W>()"), ("added", "acme::tt<W>()")],
    );
}

#[test]
fn wp383_nested_template_id() {
    check(
        "nested",
        "template <int N> int at() { return N; }\ntemplate int at<sizeof($W<$X>)>();\n",
        &[changed("legacy::at<4>()::<operands>")],
    );
}

#[test]
fn wp383_member_template() {
    check(
        "member-template",
        "template <class T> struct Q { template <int N> int g() { return N; } };\n\
         template int Q<int>::g<sizeof($X)>();\n",
        &[changed("legacy::Q<int>::g<4>()::<operands>")],
    );
}

#[test]
fn wp383_extern_template() {
    check_files(
        "extern",
        "",
        "template <int N> int at() { return N; }\nextern template int at<sizeof($X)>();\n",
        "",
        &[],
        &[changed("legacy::at<4>()::<operands>")],
        assert_missing_provider,
    );
}

#[test]
fn wp383_class_template() {
    check(
        "class",
        "template <int N> struct C { int f() { return N; } };\ntemplate struct C<sizeof($X)>;\n",
        &[changed("legacy::C<4>::<operands>")],
    );
}

#[test]
fn wp383_variable_template() {
    check(
        "variable",
        "template <int N> int vt = N;\ntemplate int vt<sizeof($X)>;\n",
        &[changed("legacy::vt<4>::<operands>")],
    );
}

#[test]
fn wp383_member_function_and_static_member() {
    check(
        "member",
        "template <int N> struct Q { int f() { return N; } static int s; };\n\
         template <int N> int Q<N>::s = N;\n\
         template int Q<sizeof($X)>::f();\n\
         template int Q<sizeof($X)>::s;\n",
        &[changed("legacy::Q<4>::f()::<operands>"), changed("legacy::Q<4>::s::<operands>")],
    );
}

#[test]
fn wp383_nested_member_class() {
    check(
        "nested-class",
        "template <class T> struct O { template <int N> struct In { int f() { return N; } }; };\n\
         template struct O<int>::In<sizeof($X)>;\n",
        &[changed("legacy::O<int>::In<4>::<operands>")],
    );
}

#[test]
fn wp383_partial_specialisation() {
    check(
        "partial",
        "template <class T, int N> struct P { int f() { return 0; } };\n\
         template <class T> struct P<T, 4> { int f() { return 1; } };\n\
         template struct P<int, sizeof($X)>;\n",
        &[changed("legacy::P<int, 4>::<operands>")],
    );
}

#[test]
fn wp383_inline_namespace() {
    check(
        "inline",
        "inline namespace in { template <int N> int ii() { return N; } }\n\
         template int ii<sizeof($X)>();\n",
        &[changed("legacy::in::ii<4>()::<operands>")],
    );
}

/// A friend specialisation is not an explicit instantiation: T5 writes its
/// names (WP-241), as before.
#[test]
fn wp383_friend_specialisation() {
    check(
        "friend",
        "template <int N> int fr() { return N; }\n\
         struct F { friend int fr<sizeof($X)>(); };\n",
        &[changed("legacy::F::<friend legacy::fr<4>()>::<operands>")],
    );
}

/// An `extern template` in an owned header included twice: one directive
/// per inclusion, each its own written declaration.
#[test]
fn wp383_extern_template_in_a_header_included_twice() {
    check_files(
        "header-twice",
        "",
        "template <int N> int at() { return N; }\n",
        "#include \"inst.h\"\n#include \"inst.h\"\n",
        &[("inst.h", "namespace $NS { extern template int at<sizeof($X)>(); }\n")],
        &[changed("legacy::at<4>()::<operands>")],
        assert_missing_provider,
    );
}

/// An owned `X` moves with the directive: as written it still names the
/// same entity, so the image verifies with no edit; the dependency's `X`
/// is the bad variants'.
#[test]
fn wp383_an_owned_x_moves_with_the_directive() {
    let pre = "#include \"dep.h\"\nnamespace legacy {\nstruct Y { int b; };\n\
               template <int N> int at() { return N; }\ntemplate int at<sizeof(Y)>();\n}\n\
               int main() {}\n";
    let post = pre.replace("namespace legacy", "namespace acme");
    let (out, report) = verify_files("wp383-owned-x", DEP, &[("main.cpp", pre, &post)]);
    assert_verified(&out, &report);
}
