//! WP-383 review rounds 1 and 2: explicit-instantiation shapes beyond the
//! package's own variants, kept as permanent tests (`wp383_rv_*` from round
//! 1, `wp383_rv2_*` from round 2: `extern template` alone and after a
//! specialisation, in a header included twice, and function prototypes in
//! arguments and parameter types; `wp383_rv3_*` from round 3: prototypes in
//! member templates' arguments, in a member's qualifier, in an `extern`
//! class's argument and a variable template's). They catch mutants
//! that narrow the holder predicate (`ledger::explicit_instantiation_holder`)
//! or turn off its adopted-parameter branch, each of which lets a bad image
//! verify. Each relocates `legacy` to `::acme` while the
//! dependency keeps a `legacy::X` of the same size as the owned `::X`. The
//! bad image leaves `X` as written (in `acme` it names the owned one), so it
//! must fail comparison. The qualified side preserves the operand. Only a
//! rebuilt definition can also discharge its ABI obligation (WP-453).

use super::wp327_namespace_operands::verify_files;
use super::{Value, groups, str_at};

const DEP: &str = "namespace legacy {
    struct X { int a; };
    template <class T> struct W { T t; };
}
";

const OWNED: &str = "struct X { int b; };
template <class T> struct W { T t; };
";

fn sides(head: &str, body: &str, tail: &str) -> [String; 3] {
    let text = |ns: &str, x: &str, w: &str| {
        let body = body.replace("$X", x).replace("$W", w);
        format!(
            "#include \"dep.h\"\n{OWNED}{head}namespace {ns} {{\n{body}}}\n{tail}int main() {{}}\n"
        )
    };
    [text("legacy", "X", "W"), text("acme", "X", "W"), text("acme", "legacy::X", "legacy::W")]
}

/// The bad image must not verify (a wrong image verifying is the fail-open);
/// the good image must verify.
fn probe(name: &str, head: &str, body: &str, tail: &str, extra: &[(&str, &str)]) {
    probe_pair(name, head, body, tail, extra, false);
}

fn extern_probe(name: &str, head: &str, body: &str, tail: &str, extra: &[(&str, &str)]) {
    probe_pair(name, head, body, tail, extra, true);
}

fn probe_pair(
    name: &str,
    head: &str,
    body: &str,
    tail: &str,
    extra: &[(&str, &str)],
    missing_provider: bool,
) {
    let [pre, post_bad, post_good] = sides(head, body, tail);
    let run = |tag: &str, post: &str| -> (super::Out, Value) {
        let post_x = if tag == "good" { "legacy::X" } else { "X" };
        let mut files = vec![("main.cpp".to_owned(), pre.clone(), post.to_owned())];
        for (file, text) in extra {
            let fill = |ns: &str, x: &str| text.replace("$NS", ns).replace("$X", x);
            files.push(((*file).to_owned(), fill("legacy", "X"), fill("acme", post_x)));
        }
        let refs: Vec<(&str, &str, &str)> =
            files.iter().map(|(f, a, b)| (f.as_str(), a.as_str(), b.as_str())).collect();
        verify_files(&format!("wp383-rv-{name}-{tag}"), DEP, &refs)
    };
    let (out, report) = run("bad", &post_bad);
    let bad_verdict = str_at(&report, "verdict").to_owned();
    eprintln!("PROBE {name} bad: verdict {bad_verdict} groups {:?}", groups(&report));
    let (out_g, report_g) = run("good", &post_good);
    let good_verdict = str_at(&report_g, "verdict").to_owned();
    eprintln!("PROBE {name} good: verdict {good_verdict} groups {:?}", groups(&report_g));
    assert_ne!(bad_verdict, "verified", "{name}: WRONG IMAGE VERIFIED: {out:?}");
    if missing_provider {
        // A global ABI refusal must never mask loss of the operand finding.
        assert!(!groups(&report).is_empty(), "{name}: {out:?}");
        super::wp383_explicit_instantiation::assert_missing_provider(&out_g, &report_g);
    } else {
        assert_eq!(good_verdict, "verified", "{name}: good image not verified: {out_g:?}");
    }
}

#[test]
fn wp383_rv_parameter_type_sizeof() {
    probe(
        "param",
        "",
        "template <int N> int pa(int (&)[N]) { return N; }\ntemplate int pa(int (&)[sizeof($X)]);\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv_member_parameter_type_sizeof() {
    probe(
        "member-param",
        "",
        "template <int N> struct Q { int f(int (*)[N]) { return N; } };\n\
         template int Q<4>::f(int (*)[sizeof($X)]);\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv_trailing_return_only() {
    probe(
        "trailing",
        "",
        "template <int N> auto rt() -> int (*)[N] { return nullptr; }\n\
         template auto rt<4>() -> int (*)[sizeof($X)];\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv_macro_expanded_directive() {
    probe(
        "macro",
        "#define INST(T) template int at<sizeof(T)>();\n",
        "template <int N> int at() { return N; }\nINST($X)\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv_linkage_spec() {
    probe(
        "linkage",
        "",
        "extern \"C++\" {\ntemplate <int N> int at() { return N; }\ntemplate int at<sizeof($X)>();\n}\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv_extern_then_definition_class() {
    probe(
        "extern-class",
        "",
        "template <int N> struct C { int f() { return N; } };\n\
         extern template struct C<sizeof($X)>;\ntemplate struct C<sizeof($X)>;\n",
        "",
        &[],
    );
}

/// Two directives of one specialisation, only one spelled with `X`.
#[test]
fn wp383_rv_two_directives_one_written() {
    probe(
        "two-directives",
        "",
        "template <int N> struct C { int f() { return N; } };\n\
         extern template struct C<sizeof($X)>;\ntemplate struct C<4>;\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv_class_after_explicit_specialisation() {
    probe(
        "after-spec",
        "",
        "template <int N> struct C { int f() { return N; } };\n\
         template <> struct C<4> { int f() { return 9; } };\ntemplate struct C<sizeof($X)>;\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv_member_class_of_a_specialisation() {
    probe(
        "member-class",
        "",
        "template <int N> struct O { struct In { int h() { return N; } }; };\n\
         template struct O<sizeof($X)>::In;\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv_constructor() {
    probe(
        "ctor",
        "",
        "template <int N> struct K { K() {} int n = N; };\ntemplate K<sizeof($X)>::K();\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv_nested_namespace_target() {
    probe(
        "nested-ns",
        "",
        "namespace inner { template <int N> int at() { return N; } }\n\
         template int inner::at<sizeof($X)>();\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv_static_member_of_extern_class() {
    probe(
        "static-member",
        "",
        "template <int N> struct S { static int s; };\ntemplate <int N> int S<N>::s = N;\n\
         template int S<sizeof($X)>::s;\n",
        "",
        &[],
    );
}

/// A non-extern directive in an owned header included once.
#[test]
fn wp383_rv_directive_in_a_header() {
    probe(
        "header",
        "",
        "template <int N> int at() { return N; }\n",
        "#include \"inst.h\"\n",
        &[("inst.h", "namespace $NS { template int at<sizeof($X)>(); }\n")],
    );
}

/// A variable template's directive with the value in its type.
#[test]
fn wp383_rv_variable_template_array_type() {
    probe(
        "var-type",
        "",
        "template <int N> int va[N] = {};\ntemplate int va<sizeof($X)>[sizeof($X)];\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv2_extern_class_alone() {
    extern_probe(
        "r2-extern_class_alone",
        "",
        "template <int N> struct C { int f() { return N; } };\nextern template struct C<sizeof($X)>;\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv2_extern_function_alone() {
    extern_probe(
        "r2-extern_function_alone",
        "",
        "template <int N> int at() { return N; }\nextern template int at<sizeof($X)>();\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv2_extern_variable_alone() {
    extern_probe(
        "r2-extern_variable_alone",
        "",
        "template <int N> int va = N;\nextern template int va<sizeof($X)>;\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv2_extern_member_class_alone() {
    extern_probe(
        "r2-extern_member_class_alone",
        "",
        "template <int N> struct O { struct In { int h() { return N; } }; };\nextern template struct O<sizeof($X)>::In;\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv2_extern_class_after_spec() {
    probe(
        "r2-extern_class_after_spec",
        "",
        "template <int N> struct C { int f() { return N; } };\ntemplate <> struct C<4> { int f() { return 9; } };\nextern template struct C<sizeof($X)>;\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv2_nested_prototype_argument() {
    probe(
        "r2-nested_prototype_argument",
        "",
        "template <class F> void cb(F) {}\ntemplate void cb<void (*)(void (*)($X))>(void (*)(void (*)($X)));\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv2_prototype_in_parameter_type() {
    probe(
        "r2-prototype_in_parameter_type",
        "",
        "template <int N> int pf(void (*)(int (&)[N])) { return N; }\ntemplate int pf(void (*)(int (&)[sizeof($X)]));\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv2_member_prototype_in_parameter_type() {
    probe(
        "r2-member_prototype_in_parameter_type",
        "",
        "template <int N> struct QP { int g(void (*)(int (&)[N])) { return N; } };\ntemplate int QP<4>::g(void (*)(int (&)[sizeof($X)]));\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv2_prototype_param_default_free() {
    probe(
        "r2-prototype_param_default_free",
        "",
        "template <int N> int pd(int (*)(int (&)[N])) { return N; }\ntemplate int pd<sizeof($X)>(int (*)(int (&)[sizeof($X)]));\n",
        "",
        &[],
    );
}

/// An `extern template` of a function in an owned header included twice.
#[test]
fn wp383_rv2_extern_function_header_twice() {
    extern_probe(
        "r2-extern_function_header_twice",
        "",
        "template <int N> int at() { return N; }\n",
        "#include \"inst.h\"\n#include \"inst.h\"\n",
        &[("inst.h", "namespace $NS { extern template int at<sizeof($X)>(); }\n")],
    );
}

/// An `extern template` of a class in an owned header included twice.
#[test]
fn wp383_rv2_extern_class_header_twice() {
    extern_probe(
        "r2-extern_class_header_twice",
        "",
        "template <int N> struct C { int f() { return N; } };\n",
        "#include \"inst.h\"\n#include \"inst.h\"\n",
        &[("inst.h", "namespace $NS { extern template struct C<sizeof($X)>; }\n")],
    );
}

#[test]
fn wp383_rv3_member_template_prototype_argument() {
    probe(
        "r3-mt-proto",
        "",
        "template <class T> struct M { template <class F> void m(F) {} };\ntemplate void M<int>::m<void (*)($X)>(void (*)($X));\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv3_member_template_prototype_no_args() {
    probe(
        "r3-mt-proto-noargs",
        "",
        "template <class T> struct M { template <class F> int g() { return 0; } };\ntemplate int M<int>::g<void (*)(void (*)($X))>();\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv3_static_member_prototype_qualifier() {
    probe(
        "r3-sm-proto",
        "",
        "template <class T> struct S { static int v; };\ntemplate <class T> int S<T>::v = 0;\ntemplate int S<void (*)($X)>::v;\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv3_member_class_prototype_qualifier() {
    probe(
        "r3-mc-proto",
        "",
        "template <class F> struct O { struct In { int h() { return 1; } }; };\ntemplate struct O<void (*)($X)>::In;\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv3_member_function_prototype_qualifier_and_param() {
    probe(
        "r3-mf-proto",
        "",
        "template <class F> struct P { int g(F) { return 0; } };\ntemplate int P<void (*)($X)>::g(void (*)($X));\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv3_class_prototype_argument() {
    probe(
        "r3-class-proto",
        "",
        "template <class F> struct K { int f() { return 0; } };\ntemplate struct K<void (*)($X)>;\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv3_extern_class_prototype_argument() {
    extern_probe(
        "r3-extern-class-proto",
        "",
        "template <class F> struct K { int f() { return 0; } };\nextern template struct K<void (*)($X)>;\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv3_extern_class_decltype() {
    extern_probe(
        "r3-extern-class-decltype",
        "",
        "template <int N> struct C { int f() { return N; } };\nextern template struct C<sizeof(decltype($X{}))>;\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv3_variable_prototype_argument() {
    probe(
        "r3-var-proto",
        "",
        "template <class F> int vf = 0;\ntemplate int vf<void (*)($X)>;\n",
        "",
        &[],
    );
}

#[test]
fn wp383_rv3_member_function_prototype_param_of_class_param() {
    probe(
        "r3-mf-nested-proto",
        "",
        "template <int N> struct R { int g(void (*)(void (*)(int (&)[N]))) { return N; } };\ntemplate int R<sizeof($X)>::g(void (*)(void (*)(int (&)[sizeof($X)])));\n",
        "",
        &[],
    );
}
