//! Probe: the arms of `rename/less.rs` that no test holds. Each program builds
//! before the rename and must be refused; with its arm off the rename is
//! written and the program prints another value or no longer compiles.
use super::last_state;
use super::wp998::{F, OLD, image, rename, tree_with};

const PRINT: &str = "#include <cstdio>\n";
const OUTER: &str = "template <int N> struct format {};\n\
     struct I { int format = 0; int operator()(int) { return 0; } };\n";
const ONLY_I: &str = "struct I { int format = 0; };\n";

fn asks(expr: &str) -> String {
    format!(
        "namespace legacy {{ template <class T> auto g(T t, int) -> decltype({expr}) \
         {{ return true; }} template <class T> int g(T, long) {{ return 5; }} }}\n"
    )
}

#[track_caller]
fn refused(name: &str, body: &str, value: &str) {
    let text = format!(
        "{PRINT}#include \"src/f.h\"\n{body}int main() {{ std::printf(\"%d\\n\", int({value})); }}\n"
    );
    let text: &'static str = Box::leak(text.into_boxed_str());
    let files = [F, ("src/a.cpp", text)];
    let t = tree_with(name, &files, "");
    let out = rename(&t, &[]);
    assert_eq!((last_state(&out), out.code()), (Some("refused"), Some(1)), "{name}: {out:?}");
    for (path, text) in &files {
        assert_eq!(t.read(path), image(text, OLD), "{name}: {path}");
    }
}

const ASKED: &str = "legacy::g(I{}, 0) + legacy::@::width()";

#[test]
fn zz_less_a_variable_template_of_the_name() {
    let body =
        ["template <int N> constexpr int format = N;\n", ONLY_I, &asks("t.format < 1 > (0), true")]
            .concat();
    refused("zz-var", &body, ASKED);
}

#[test]
fn zz_less_an_alias_template_of_the_name() {
    let body =
        ["template <int N> using format = int;\n", ONLY_I, &asks("t.format < 1 > (0)")].concat();
    refused("zz-alias", &body, ASKED);
}

#[test]
fn zz_less_a_concept_of_the_name() {
    let body = ["template <int N> concept format = N > 0;\n", ONLY_I, &asks("t.format < 1 > (0)")]
        .concat();
    refused("zz-concept", &body, ASKED);
}

#[test]
fn zz_less_an_overloaded_operator_after_a_cast() {
    let body = [
        OUTER,
        "struct X { X(int) {} }; bool operator<(X, int) { return true; }\n",
        &asks("(X)t.format < 1 > (0), true"),
    ]
    .concat();
    refused("zz-cast-operator", &body, ASKED);
}

#[test]
fn zz_less_a_fold_that_nothing_instantiates() {
    let body = format!(
        "{OUTER}namespace legacy {{ template <class... T> bool g(T... t) \
         {{ return (t.format < ... < 1); }} }}\n"
    );
    refused("zz-fold", &body, "legacy::@::width()");
}
