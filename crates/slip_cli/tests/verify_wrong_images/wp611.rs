//! Every body is in a compared unit (`spec/digest.md` §2.2).
//!
//! The moved function changes what the body of a defaulted member of a
//! local class calls, and nothing else that is written: Clang builds and
//! runs both images, 7 before and 50 after. The member's own unit has the
//! row. Each program has a twin whose moved function is no candidate of any
//! call: the same edit, the same value, and it is accepted.

use std::fs;

use super::wp291::link_run;
use super::{Run, case_scratch::Scratch, common, oracle, path_str, run};

/// `M()` selects its first constructor while `f(E{}, 0)` is not ambiguous.
/// `u0` and `u4` ask for it both ways in both images, so the deduction rows
/// of the wrong image and of its twin are the same.
const MEMBER: &str = "\
namespace target { struct E { }; template<class T> char f(const T&, long); template<class T> char f(const T&, unsigned); }
struct M {
    int v;
    template<class U = target::E, class V = decltype(f(U{}, 0))> M() : v(7) { }
    template<class... A> M(A...) : v(50) { }
    M(const M&) = default;
};
inline int u0() { M m; return m.v; }
namespace target { template<class T> char f(const T&, int); }
inline int u4() { M m; return m.v; }
";

/// The same for a copy, a move and both assignments.
const COPIED: &str = "\
namespace target { struct E { }; template<class T> char f(const T&, long); template<class T> char f(const T&, unsigned); }
struct M {
    int v = 1;
    M() = default;
    M(const M&) : v(50) { }
    M& operator=(const M&) { v = 50; return *this; }
    template<class X, class U = target::E, class V = decltype(f(U{}, 0))> M(X&&) : v(7) { }
    template<class X, class U = target::E, class V = decltype(f(U{}, 0))> M& operator=(X&&) { v = 7; return *this; }
};
inline int u0() { M a, b(a); b = a; return b.v; }
namespace target { template<class T> char f(const T&, int); }
inline int u4() { M a, b(a); b = a; return b.v; }
";

/// `x == x` selects the template until a better function joins it.
const COMPARED: &str = "\
struct E { int v; }; struct F { int v; };
namespace target { template<class T> inline bool operator==(const T&, const T&) { return true; } }
";

/// The declared text: what stays in the target namespace, and the move.
fn rule(compared: bool) -> String {
    let mut out = String::new();
    if compared {
        out.push_str(
            "existing template <class> bool target::operator==\
             (const type-parameter-0-0 &, const type-parameter-0-0 &)\n",
        );
    } else {
        out.push_str("existing target::E\n");
        for p in ["long", "unsigned int", "int"] {
            out.push_str("existing template <class> char target::f(const type-parameter-0-0 &, ");
            out.push_str(p);
            out.push_str(")\n");
        }
    }
    out.push_str("relocate old => :: target\n");
    out
}

/// One image pair: Clang's values of the two images, then verify's result.
fn image(tag: &str, head: &str, right: bool, uses: &str) -> Run {
    let compared = head == COMPARED;
    let moved = match (compared, right) {
        (true, false) => "inline bool operator==(const E&, const E&) { return false; }",
        (true, true) => "inline bool operator==(const F&, const F&) { return false; }",
        (false, false) => "char f(target::E&&, long);",
        (false, true) => "char f(target::E&&, long, int);",
    };
    let using = if compared { "using namespace target;\n" } else { "" };
    let [pre, post] = ["old", "target"].map(|name| {
        format!(
            "{head}namespace {name} {{ {moved} }}\n{using}{uses}\nint main() {{ return g(); }}\n"
        )
    });
    let tag = format!("{tag}{}", if right { "-right" } else { "" });
    judge(&tag, &rule(compared), (&pre, 7), (&post, if right { 7 } else { 50 }))
}

/// Clang builds and runs each image, which returns its value; verify
/// compares them under `rule`.
fn judge(tag: &str, rule: &str, pre: (&str, i32), post: (&str, i32)) -> Run {
    let work = Scratch::from_root(common::work_root, &format!("wp611-{tag}"))
        .unwrap()
        .canonicalized()
        .unwrap();
    for (side, (text, value)) in [("pre", pre), ("post", post)] {
        let root = work.join(side);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.cpp"), text).unwrap();
        let mut clang = oracle::oracle().link();
        clang.env("TMPDIR", &*work);
        link_run(&mut clang, &root.join("a.cpp"), &work.join(format!("{side}.out")), value);
    }
    fs::write(work.join("rule"), rule).unwrap();
    let r = run(path_str(&work), &work.join("verify"));
    assert!(r.refused.is_empty() && r.declare_error.is_none(), "{tag}: {r:?}");
    r
}

/// The wrong image is refused with a row on `member`'s body; its twin is
/// accepted, strictly or by outcome.
fn check(tag: &str, head: &str, uses: &str, member: &str) {
    let wrong = image(tag, head, false, uses);
    let row = ("derived_changed".to_owned(), format!("{member}::<definition>"));
    assert_eq!(wrong.verdict, "not_verified", "{tag}: {wrong:?}");
    assert_eq!(wrong.tier.0, 0, "{tag}: accepted by outcome: {wrong:?}");
    assert!(wrong.findings.contains(&row), "{tag}: no row {row:?}: {wrong:?}");
    accepted(tag, &image(tag, head, true, uses));
}

fn accepted(tag: &str, r: &Run) {
    assert!(r.accepted() || r.tier == (1, 1), "{tag}: the right twin is not accepted: {r:?}");
}

const LOCAL: &str = "struct L { M m; L() = default; }; L l; return l.m.v;";

#[test]
fn wp611_defaulted_constructor_in_a_function() {
    check("function", MEMBER, &format!("int g() {{ {LOCAL} }}"), "g()::local(0)::L()");
    let base = "int g() { struct L : M { L() = default; }; L l; return l.v; }";
    check("base", MEMBER, base, "g()::local(0)::L()");
}

#[test]
fn wp611_defaulted_constructor_in_a_nested_local_class() {
    let nested =
        "int g() { struct O { struct L { M m; L() = default; }; L l; }; O o; return o.l.m.v; }";
    check("nested", MEMBER, nested, "g()::local(0)::L::L()");
    let method = format!("int g() {{ struct O {{ int h() {{ {LOCAL} }} }}; return O{{}}.h(); }}");
    check("method", MEMBER, &method, "g()::local(0)::h()::local(0)::L()");
}

#[test]
fn wp611_defaulted_constructor_in_a_lambda() {
    let uses = format!("int g() {{ return [] {{ {LOCAL} }}(); }}");
    check("lambda", MEMBER, &uses, "g()::local(0)::operator()() const::local(0)::L()");
    let uses = format!("int v = [] {{ {LOCAL} }}();\nint g() {{ return v; }}");
    check("variable", MEMBER, &uses, "v::local(0)::operator()() const::local(0)::L()");
    let uses = format!("int g() {{ return [](auto) {{ {LOCAL} }}(0); }}");
    check("generic", MEMBER, &uses, "g()::local(0)::operator()<int>(int) const::local(0)::L()");
}

#[test]
fn wp611_defaulted_constructor_in_a_template() {
    let uses = format!("template<class T> int h(T) {{ {LOCAL} }}\nint g() {{ return h(0); }}");
    check("template", MEMBER, &uses, "h<int>(int)::local(0)::L()");
    let uses = "template<class T> int h() { struct L { T m; L() = default; }; L l; return l.m.v; }\n\
                int g() { return h<M>(); }";
    check("dependent", MEMBER, uses, "h<M>()::local(0)::L()");
    let uses = format!(
        "template<class T> struct O {{ int h() {{ {LOCAL} }} }};\nint g() {{ return O<int>{{}}.h(); }}"
    );
    check("class-template", MEMBER, &uses, "O<int>::h()::local(0)::L()");
}

#[test]
fn wp611_defaulted_copies_and_assignments() {
    for (tag, uses, member) in [
        (
            "copy",
            "int g() { struct L { M m; L() { } L(L&) = default; }; L a, b(a); return b.m.v; }",
            "g()::local(0)::L(L &)",
        ),
        (
            "move",
            "int g() { struct L { M m; L() { } L(L&&) = default; }; \
             L a, b(static_cast<L&&>(a)); return b.m.v; }",
            "g()::local(0)::L(L &&)",
        ),
        (
            "copy-assign",
            "int g() { struct L { M m; L& operator=(L&) = default; }; \
             L a, b; b = a; return b.m.v; }",
            "g()::local(0)::operator=(L &)",
        ),
        (
            "move-assign",
            "int g() { struct L { M m; L& operator=(L&&) = default; }; \
             L a, b; b = static_cast<L&&>(a); return b.m.v; }",
            "g()::local(0)::operator=(L &&)",
        ),
        (
            "copy-template",
            "template<class T> int h(T) { struct L { M m; L() { } L(L&) = default; }; \
             L a, b(a); return b.m.v; }\nint g() { return h(0); }",
            "h<int>(int)::local(0)::L(L &)",
        ),
    ] {
        check(tag, COPIED, uses, member);
    }
}

/// C++20. The front end diagnoses a defaulted comparison of a local class
/// in a function template or a generic lambda, so those have no image.
#[test]
fn wp611_defaulted_comparisons() {
    const CLASS: &str = "struct L { E e; bool operator==(const L&) const = default; };";
    let uses = format!("int g() {{ {CLASS} return L{{}} == L{{}} ? 7 : 50; }}");
    check("equal", COMPARED, &uses, "g()::local(0)::operator==(const L &) const");
    let uses = format!("int g() {{ {CLASS} return L{{}} != L{{}} ? 50 : 7; }}");
    check("unequal", COMPARED, &uses, "g()::local(0)::operator==(const L &) const");
    let uses = format!("int g() {{ return [] {{ {CLASS} return L{{}} == L{{}} ? 7 : 50; }}(); }}");
    let name = "g()::local(0)::operator()() const::local(0)::operator==\
                (const g()::local(0)::operator()::L &) const";
    check("equal-lambda", COMPARED, &uses, name);
}

/// The default arguments a block-scope function declaration and a
/// constructor deduced through a guide have: the declaring function and the
/// constructor hold them. The twin in a template was refused for a body
/// no unit was recorded to hold.
#[test]
fn wp611_default_arguments() {
    let block = "int later(int);\nint g() { int later(int = M().v); return later(); }\n\
                 int later(int x) { return x; }";
    let template = "int later(int);\n\
                    template<class T> int h(T) { int later(int = M().v); return later(); }\n\
                    int g() { return h(0); }\nint later(int x) { return x; }";
    let guide = "struct T0 { };\n\
                 template<class T> struct G { int v; G(T, int x = M().v) : v(x) { } };\n\
                 int g() { return G(T0{}).v; }";
    for (tag, uses, name) in [
        ("block", block, "g()"),
        ("block-template", template, "h<int>(int)"),
        ("guide", guide, "G<T0>::G(T0, int)::<default_argument 1>"),
    ] {
        let wrong = image(tag, MEMBER, false, uses);
        assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0), "{tag}: {wrong:?}");
        assert!(
            wrong.findings.iter().any(|(k, n)| k.ends_with("changed") && n.starts_with(name)),
            "{tag}: no row on {name}: {wrong:?}"
        );
        accepted(tag, &image(tag, MEMBER, true, uses));
    }
}

/// The class no unit can hold (`digest.bodies.unnumbered`, digest §4.3): the
/// closure of a lambda in a concept, a template's signature or a default
/// template argument has no number, so its body is in no unit. What uses the
/// closure is indeterminate, and the image is refused. The two users change
/// places around the function that decides which constructor `M()` selects.
#[test]
fn wp611_a_body_in_an_unnumbered_closure_is_refused() {
    const HEAD: &str = "\
namespace e { struct E { }; }
template<bool C> struct en { }; template<> struct en<true> { using t = int; };
struct M {
    int v;
    template<class U = e::E, typename en<sizeof(f(U{}, 0)) == 1>::t = 0> constexpr M() : v(7) { }
    template<class U = e::E, typename en<sizeof(f(U{}, 0)) != 1>::t = 0> constexpr M() : v(50) { }
    M(const M&) = default;
};
namespace e { template<class T> char f(const T&, ...); }
";
    const BETWEEN: &str = "namespace e { template<class T> int f(const T&, long); }\n";
    for (tag, user, row) in [
        (
            "concept",
            "struct T# { using N = M; };\n\
             template<class T> concept C# = [] { typename T::N m; return m.v == 7; }();\n\
             int u#() { return C#<T#> ? 7 : 50; }\n",
            ("derived_indeterminate", "bindings in the satisfaction of C1<T1>"),
        ),
        (
            "signature",
            "struct T# { using N = M; };\n\
             template<class T> auto r#() -> decltype([](int) { typename T::N m; return m.v; }) \
             { return {}; }\n\
             int u#() { return r#<T#>()(0); }\n",
            ("indeterminate", "template <class> decltype(...) r1()"),
        ),
        (
            "template-argument",
            "struct T# { using N = M; };\n\
             template<class T, class F = decltype([](int) { typename T::N m; return m.v; })> \
             struct D# { static int v() { return F{}(0); } };\n\
             int u#() { return D#<T#>::v(); }\n",
            ("indeterminate", "D1"),
        ),
    ] {
        let [one, two] = ["1", "2"].map(|n| user.replace('#', n));
        let end = "int main() { return u1(); }\n";
        let pre = format!("{HEAD}{one}{BETWEEN}{two}{end}");
        let post = format!("{HEAD}{two}{BETWEEN}{one}{end}");
        let r = judge(tag, "", (&pre, 7), (&post, 50));
        assert_eq!((r.verdict.as_str(), r.tier.0), ("not_verified", 0), "{tag}: {r:?}");
        let row = (row.0.to_owned(), row.1.to_owned());
        assert!(r.findings.contains(&row), "{tag}: no row {row:?}: {r:?}");
    }
}
