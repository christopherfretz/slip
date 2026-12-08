//! Review probes for WP-358: more shapes of a lambda whose text a declaration holds
//! while its closure belongs to a wider scope. Each case: either the moved class is
//! requalified in the kept text, or the plan holds or refuses; never an image clang
//! rejects, never a verify rejection.

use super::{Done, converge, engine, engine_text};

fn run(tag: &str, src: &str, policy: &str) -> Done {
    converge(tag, &[("t.cpp", src)], &[("t.cpp", &[])], policy)
}

/// Sound, and reports what happened (stderr) for the reviewer.
fn sound(tag: &str, done: &Done) -> (bool, String) {
    let e = engine(done);
    let text = engine_text(done, "t.cpp");
    eprintln!(
        "ZZ {tag}: pin_none={} edited={} clang_ok={} verified={:?}\nverify: {:?}\n{}\n----\n{text}\n====",
        e.pin_none,
        e.edited,
        e.clang_ok,
        e.verified,
        e.shared.as_ref().and_then(|s| s.outcome.as_ref()),
        done.summary()
    );
    assert_eq!(e.pin_none, 0, "{tag}: pin_none\n{}", done.summary());
    if e.edited {
        assert!(e.clang_ok, "{tag}: edited image does not compile\n{}\n{text}", done.summary());
        // Verify undecided (indeterminate findings only) is the known digest limit the
        // package's own template cases pin; any other rejection fails.
        let undecided = matches!(
            e.shared.as_ref().and_then(|s| s.outcome.as_ref()),
            Some((super::verify_cli::Outcome::Rejected(r), _))
                if r.lines.iter().any(|l| l.contains("indeterminate_only="))
                    && !r.lines.iter().any(|l| l.contains("derived_changed") || l.starts_with("finding changed"))
        );
        if !undecided {
            assert_ne!(e.verified, Some(false), "{tag}: verify rejects\n{}", done.summary());
        }
    }
    (e.edited, text)
}

/// Kept `kept` and moved `Buf`: sound, and when edited, `Buf` in the kept text is
/// spelled as the moved class.
fn kept_names_mover(tag: &str, src: &str, kept: &str) {
    let done = run(tag, src, &format!("stay {kept}"));
    let (edited, text) = sound(tag, &done);
    if edited && done.stays(kept) && !done.stays("legacy::Buf") {
        assert!(text.contains("acme::Buf *b"), "{tag}: Buf is not requalified:\n{text}");
    }
}

const TAIL: &str = "class Buf { public: int v; };\nint unrelated() { return 42; }\n}\n";

fn src(body: &str) -> String {
    format!("namespace legacy {{\nclass Buf;\n{body}\n{TAIL}")
}

/// A lambda in a parameter's type: `f` has no policy key (`stay legacy::f` names no
/// entity), so every other policy must give a sound image.
#[test]
fn zz_wp358_param_type() {
    let s = src("inline int f(int a, decltype([](Buf *b) { return 1; }) g = {}) { return a + g(nullptr); }");
    for policy in ["", "stay legacy::unrelated", "stay legacy::Buf"] {
        sound("zz358_ptype", &run("zz358_ptype", &s, policy));
    }
}

#[test]
fn zz_wp358_trailing_return() {
    kept_names_mover(
        "zz358_trail",
        &src("inline auto f(int a) -> decltype([](Buf *b) { return 1; }(nullptr)) { return a; }"),
        "legacy::f",
    );
}

#[test]
fn zz_wp358_alias() {
    kept_names_mover(
        "zz358_alias",
        &src("using A = decltype([](Buf *b) { return 1; });"),
        "legacy::A",
    );
}

#[test]
fn zz_wp358_class_template_default_targ() {
    kept_names_mover(
        "zz358_ctarg",
        &src("template<class T, int K = [](Buf *b) { return 1; }(nullptr)> struct S { int k = K; };"),
        "legacy::S",
    );
}

#[test]
fn zz_wp358_static_member_init() {
    kept_names_mover(
        "zz358_static",
        &src("struct S { static constexpr int k = [](Buf *b) { return 1; }(nullptr); };"),
        "legacy::S",
    );
}

#[test]
fn zz_wp358_enumerator() {
    kept_names_mover(
        "zz358_enum",
        &src("enum E { A = [](Buf *b) { return 1; }(nullptr) };"),
        "legacy::E",
    );
}

#[test]
fn zz_wp358_concept() {
    kept_names_mover(
        "zz358_concept",
        &src("template<class T> concept C = [](Buf *b) { return true; }(nullptr);\ntemplate<C T> int g(T t) { return 1; }"),
        "legacy::C",
    );
}

#[test]
fn zz_wp358_friend_default_arg() {
    kept_names_mover(
        "zz358_friend",
        &src("struct S { friend int h(S, int k = [](Buf *b) { return 1; }(nullptr)) { return k; } };"),
        "legacy::S",
    );
}

#[test]
fn zz_wp358_variable_template() {
    kept_names_mover(
        "zz358_vtmpl",
        &src("template<class T> inline int v = [](Buf *b) { return 1; }(nullptr);\ninline int use_v() { return v<int>; }"),
        "legacy::v",
    );
}

#[test]
fn zz_wp358_explicit_bool() {
    kept_names_mover(
        "zz358_explicit",
        &src("struct S { explicit([](Buf *b) { return true; }(nullptr)) S(int) {} };"),
        "legacy::S",
    );
}

#[test]
fn zz_wp358_lambda_param_default_in_default_arg() {
    kept_names_mover(
        "zz358_lparam",
        &src("inline int f(int a, int k = [](int j = [](Buf *b) { return 1; }(nullptr)) { return j; }()) { return a + k; }"),
        "legacy::f",
    );
}

#[test]
fn zz_wp358_constructor_default_arg() {
    kept_names_mover(
        "zz358_ctor",
        &src("struct S { int k; S(int a = [](Buf *b) { return 1; }(nullptr)) : k(a) {} };"),
        "legacy::S",
    );
}

#[test]
fn zz_wp358_declaration_then_definition() {
    kept_names_mover(
        "zz358_redecl",
        &src("inline int f(int a, int k = [](Buf *b) { return 1; }(nullptr));\ninline int f(int a, int k) { return a + k; }"),
        "legacy::f",
    );
}

#[test]
fn zz_wp358_nested_namespace() {
    let s = "namespace legacy {
class Buf;
namespace in {
inline int f(int a, int k = [](Buf *b) { return 1; }(nullptr)) { return a + k; }
}
class Buf { public: int v; };
int unrelated() { return 42; }
}
";
    kept_names_mover("zz358_nested_ns", s, "legacy::in::f");
}

/// An out-of-line member definition in a second opening of the namespace.
#[test]
fn zz_wp358_out_of_line_second_opening() {
    let s = "namespace legacy {
class Buf;
struct S { int g(int a, int k); };
class Buf { public: int v; };
int unrelated() { return 42; }
}
namespace legacy {
int S::g(int a, int k = [](Buf *b) { return 1; }(nullptr)) { return a + k; }
}
";
    kept_names_mover("zz358_ool2", s, "legacy::S");
    let done = run("zz358_ool2_m", s, "stay legacy::Buf");
    let (edited, text) = sound("zz358_ool2_m", &done);
    if edited && !done.stays("legacy::S") {
        assert!(text.contains("legacy::Buf *b"), "Buf is not requalified:\n{text}");
    }
}

/// A moving function (not a type) called from the kept function's default argument.
#[test]
fn zz_wp358_moved_function_in_default_arg() {
    let s = "namespace legacy {
int g();
inline int f(int a, int k = [] { return g(); }()) { return a + k; }
int g() { return 1; }
int unrelated() { return 42; }
}
";
    let done = run("zz358_fn", s, "stay legacy::f");
    let (edited, text) = sound("zz358_fn", &done);
    if edited && done.stays("legacy::f") && !done.stays("legacy::g") {
        assert!(text.contains("acme::g()"), "g is not requalified:\n{text}");
    }
}

/// Mirrors: the holder moves, `Buf` stays.
#[test]
fn zz_wp358_mirrors() {
    for (tag, body) in [
        ("zz358_m_nsdmi", "struct S { int k = [](Buf *b) { return 1; }(nullptr); };"),
        ("zz358_m_tmplarg", "template<class T, int K = [](Buf *b) { return 1; }(nullptr)> int f(T a) { return a + K; }\ninline int use_f() { return f(1); }"),
        ("zz358_m_noexcept", "inline int f(int a) noexcept([](Buf *b) { return true; }(nullptr)) { return a; }"),
        ("zz358_m_var", "inline int v = [](Buf *b) { return 1; }(nullptr);"),
    ] {
        let done = run(tag, &src(body), "stay legacy::Buf");
        let (edited, text) = sound(tag, &done);
        if edited {
            assert!(text.contains("legacy::Buf *b"), "{tag}: Buf is not requalified:\n{text}");
        }
    }
}

/// Follow-up repro, pre-existing on main: verify rejects (`derived_changed` on the
/// moved template's operands) a correct image where a constrained template moves and
/// its concept stays, with or without a lambda in the concept.
/// Controls for `zz_wp358_concept`: a constrained template moves while its concept
/// stays; the concept holds no lambda, then a lambda naming no moved entity.
#[test]
fn zz_wp358_concept_controls() {
    for (tag, body) in [
        ("zz358_cc_plain", "template<class T> concept C = sizeof(T) > 0;\ntemplate<C T> int g(T t) { return 1; }"),
        ("zz358_cc_lambda", "template<class T> concept C = [] { return true; }();\ntemplate<C T> int g(T t) { return 1; }"),
        ("zz358_cc_lambda_t", "template<class T> concept C = [](T *p) { return true; }(nullptr);\ntemplate<C T> int g(T t) { return 1; }"),
    ] {
        sound(tag, &run(tag, &src(body), "stay legacy::C"));
    }
}
