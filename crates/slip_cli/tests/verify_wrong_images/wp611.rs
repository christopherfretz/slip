//! Every body is in a compared unit (`spec/digest.md` §2.2).
//!
//! The moved function changes what the body of a defaulted member of a
//! local class calls, and nothing else that is written: Clang builds and
//! runs both images, 7 before and 50 after. The member's own unit has the
//! row. Each program has a twin whose moved function is no candidate of any
//! call: the same edit, the same value, and it is accepted.

use std::fs;

use super::{Run, case_scratch::Scratch, common, oracle, path_str, proc, run};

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

/// [`image_at`] in C++20.
fn image(tag: &str, head: &str, right: bool, uses: &str) -> Run {
    image_at("c++20", tag, head, right, uses)
}

/// One image pair: Clang's values of the two images, then verify's result.
fn image_at(standard: &str, tag: &str, head: &str, right: bool, uses: &str) -> Run {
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
    judge_at(standard, &tag, &rule(compared), (&pre, 7), (&post, if right { 7 } else { 50 }))
}

/// [`judge_at`] in C++20.
fn judge(tag: &str, rule: &str, pre: (&str, i32), post: (&str, i32)) -> Run {
    judge_at("c++20", tag, rule, pre, post)
}

/// Clang builds and runs each image, which returns its value; verify
/// compares them under `rule`.
fn judge_at(standard: &str, tag: &str, rule: &str, pre: (&str, i32), post: (&str, i32)) -> Run {
    let tag = format!("{tag}-{}", &standard[3..]);
    let work = written(&tag, pre.0, post.0);
    for (side, value) in [("pre", pre.1), ("post", post.1)] {
        let (source, exe) = (work.join(side).join("a.cpp"), work.join(format!("{side}.out")));
        let mut clang = oracle::oracle().link();
        clang.env("TMPDIR", &*work).arg(format!("-std={standard}")).arg("-o").arg(&exe);
        let built = clang.arg(&source).output().unwrap();
        assert!(built.status.success(), "{tag}: {}", String::from_utf8_lossy(&built.stderr));
        let code = proc::built(&exe).status().unwrap().code();
        assert_eq!(code, Some(value), "{tag}: the {side}-image");
    }
    compared(standard, &tag, rule, &work)
}

/// A directory with the two images in it.
fn written(tag: &str, pre: &str, post: &str) -> Scratch {
    let work = Scratch::from_root(common::work_root, &format!("wp611-{tag}"))
        .unwrap()
        .canonicalized()
        .unwrap();
    for (side, text) in [("pre", pre), ("post", post)] {
        let root = work.join(side);
        fs::create_dir_all(&root).unwrap();
        // What a program has before such a line is that file, read-only
        // if it is in `dep`.
        let mut text = text.to_owned();
        for header in ["dep/dep.h", "h.h"] {
            if let Some((file, rest)) = text.split_once(&format!("// end of {header}\n")) {
                fs::create_dir_all(root.join("dep")).unwrap();
                fs::write(root.join(header), file).unwrap();
                text = format!("#include \"{header}\"\n{rest}");
            }
        }
        fs::write(root.join("a.cpp"), text).unwrap();
    }
    work
}

/// What verify says of the images in `work` under `rule`.
fn compared(standard: &str, tag: &str, rule: &str, work: &Scratch) -> Run {
    fs::write(work.join("rule"), rule).unwrap();
    fs::write(work.join("std"), standard).unwrap();
    let r = run(path_str(work), &work.join("verify"));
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

/// `<=>` and `==` select the templates until better functions join them. `P`
/// has no `<=>`: a defaulted one asks for its `==`.
const THREE_WAY: &str = "\
#include <compare>
using Order = std::strong_ordering;
template<class T> struct A { int v; };
struct E : A<int> { }; struct F : A<int> { }; struct P { int v; };
namespace target {
template<class T> inline Order operator<=>(const A<T>&, const A<T>&) { return Order::equal; }
template<class T> inline bool operator==(const T&, const T&) { return true; }
template<class T> inline bool operator<(const T&, const T&) { return false; }
}
";

/// What stands after `struct L` (`@` is a defaulted `auto operator<=>`), what
/// is asked of it, and the member whose body makes the selection.
const THREE_WAY_USES: [(&str, &str, &str); 18] = [
    ("{ E e; Order operator<=>(const L&) const = default; }", "(L{} <=> L{}) == 0", "<=>"),
    ("{ E e; @ }", "(L{} <=> L{}) == 0", "<=>"),
    ("{ E e; std::weak_ordering operator<=>(const L&) const = default; }", "L{} >= L{}", "<=>"),
    ("{ E e; std::partial_ordering operator<=>(const L&) const = default; }", "L{} >= L{}", "<=>"),
    ("{ E e; @ }", "!(L{} < L{})", "<=>"),
    ("{ E e; @ }", "L{} >= L{}", "<=>"),
    ("{ P e; Order operator<=>(const L&) const = default; }", "(L{} <=> L{}) == 0", "<=>"),
    ("{ E e[2]; @ }", "(L{} <=> L{}) == 0", "<=>"),
    ("{ E e[2][2]; @ }", "(L{} <=> L{}) == 0", "<=>"),
    (": E { @ }", "(L{} <=> L{}) == 0", "<=>"),
    ("{ E e; @ bool operator<(const L&) const = default; }", "!(L{} < L{})", "<=>"),
    ("{ E e; @ bool operator>=(const L&) const = default; }", "L{} >= L{}", "<=>"),
    // The `==` that a defaulted `<=>` declares, and a defaulted `!=`.
    ("{ E e; @ }", "L{} == L{}", "=="),
    ("{ E e; @ }", "!(L{} != L{})", "=="),
    ("{ E e[2]; @ }", "L{} == L{}", "=="),
    (": E { @ }", "L{} == L{}", "=="),
    (
        "{ E e; bool operator==(const L&) const = default; bool operator!=(const L&) const = default; }",
        "!(L{} != L{})",
        "==",
    ),
    ("{ E e; @ bool operator!=(const L&) const = default; }", "!(L{} != L{})", "=="),
];

/// Where the class is local: the text around it (`$` is the number of the
/// program, `@` the class and the question), the unit that holds the class,
/// and how a parameter of the member's names it.
const THREE_WAY_PLACES: [(&str, &str, &str); 3] = [
    ("bool g$() { @ }", "g$()", "L"),
    (
        "bool g$() { return [] { @ }(); }",
        "g$()::local(0)::operator()() const",
        "g$()::local(0)::operator()::L",
    ),
    ("struct S$ { bool m() { @ } }; bool g$() { return S${}.m(); }", "S$::m()", "L"),
];

/// A defaulted `<=>`, the `==` that comes with it, and the operators
/// rewritten from the two, as [`wp611_defaulted_comparisons`]: every
/// program is in one image pair, which returns 7 if all the answers are
/// true and 50 if none is, and each has the row of its own class's member.
#[test]
fn wp611_defaulted_three_way_comparisons() {
    let (mut uses, mut members) = (String::new(), Vec::new());
    for (place, holder, class) in THREE_WAY_PLACES {
        for (body, question, operator) in THREE_WAY_USES {
            let n = members.len().to_string();
            let body = body.replace('@', "auto operator<=>(const L&) const = default;");
            let local = format!("struct L {body}; return {question};");
            uses.push_str(&place.replace('$', &n).replace('@', &local));
            uses.push('\n');
            let name = format!("{holder}::local(0)::operator{operator}(const {class} &) const");
            members.push(name.replace('$', &n) + "::<definition>");
        }
    }
    let calls: Vec<_> = (0..members.len()).map(|n| format!("g{n}()")).collect();
    uses.extend([format!(
        "int g() {{ int yes = 0; bool all[] = {{{}}}; for (bool one : all) yes += one; \
         return yes == {} ? 7 : yes == 0 ? 50 : 1; }}",
        calls.join(", "),
        calls.len()
    )]);
    let rule = "\
existing template <class> std::strong_ordering target::operator<=>(const A<type-parameter-0-0> &, const A<type-parameter-0-0> &)
existing template <class> bool target::operator==(const type-parameter-0-0 &, const type-parameter-0-0 &)
existing template <class> bool target::operator<(const type-parameter-0-0 &, const type-parameter-0-0 &)
relocate old => :: target
";
    for standard in ["c++20", "c++23"] {
        let pair = |right: bool| {
            let (e, p) = if right { ("F", "F") } else { ("E", "P") };
            let same =
                |t| format!("inline bool operator==(const {t}&, const {t}&) {{ return false; }}");
            let equal = if right { same(e) } else { same(e) + "\n" + &same(p) };
            let [pre, post] = ["old", "target"].map(|name| {
                format!(
                    "{THREE_WAY}namespace {name} {{\n\
                     inline Order operator<=>(const {e}&, const {e}&) {{ return Order::less; }}\n\
                     {equal}\n}}\nusing namespace target;\n{uses}\nint main() {{ return g(); }}\n"
                )
            });
            let tag = if right { "three-way-right" } else { "three-way" };
            judge_at(standard, tag, rule, (&pre, 7), (&post, if right { 7 } else { 50 }))
        };
        let wrong = pair(false);
        assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0), "{wrong:?}");
        for member in &members {
            changed(&wrong, member);
        }
        accepted("three-way", &pair(true));
    }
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

/// A lambda in a type or a template argument, in twelve places, whose body
/// asks for `M()`.
const IN_A_TYPE: &str = "\
decltype([] { M m; return m.v; }) var;
int var_local() { decltype([] { M m; return m.v; }) x; return x(); }
using Alias = decltype([] { M m; return m.v; });
int alias_local() { using A = decltype([] { M m; return m.v; }); return A{}(); }
struct Field { decltype([] { M m; return m.v; }) x; };
struct StaticField { static inline decltype([] { M m; return m.v; }) y; };
auto ret() -> decltype([] { M m; return m.v; }) { return {}; }
template<auto F> int call() { return F(); }
template<auto F> struct Value { static int go() { return F(); } };
template<class F> int make() { return F{}(); }
template<class F> struct Type { static int go() { return F{}(); } };
int nttp_call() { return call<[] { M m; return m.v; }>(); }
int nttp_class() { return Value<[] { M m; return m.v; }>::go(); }
int targ_call() { return make<decltype([] { M m; return m.v; })>(); }
int targ_class() { return Type<decltype([] { M m; return m.v; })>::go(); }
using TypeAlias = Type<decltype([] { M m; return m.v; })>;
int g() {
    int all[] = {var(), var_local(), Alias{}(), alias_local(), Field{}.x(), StaticField::y(),
                 ret()(), nttp_call(), nttp_class(), targ_call(), targ_class(), TypeAlias::go()};
    for (int one : all) if (one != all[0]) return 1;
    return all[0];
}";

/// Its closure is a unit of its own (digest §4.3 "A local type in an
/// operand"): the row is the closure's, where the operand unit's row alone
/// is evidence of a lookup.
#[test]
fn wp611_a_lambda_in_a_type_has_a_unit() {
    for standard in ["c++20", "c++23"] {
        let wrong = image_at(standard, "in-a-type", MEMBER, false, IN_A_TYPE);
        assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0), "{wrong:?}");
        for user in [
            "var",
            "var_local()",
            "Alias",
            "alias_local()",
            "Field::x",
            "StaticField::y",
            "ret()",
            "nttp_call()",
            "nttp_class()",
            "targ_call()",
            "targ_class()",
            "TypeAlias",
        ] {
            changed(&wrong, &format!("{user}::local(0)"));
        }
        accepted("in-a-type", &image_at(standard, "in-a-type", MEMBER, true, IN_A_TYPE));
    }
}

/// `r` has a row on the unit `name`.
fn changed(r: &Run, name: &str) {
    let row = ("derived_changed".to_owned(), name.to_owned());
    assert!(r.findings.contains(&row), "no row {row:?}: {r:?}");
}

/// The lambda holds another: the inner one in a type of the outer's body,
/// in an expression of it, in a capture; a generic lambda; a local class
/// and a static variable in the body; a member of a local class; a method.
#[test]
fn wp611_what_a_lambda_in_a_type_holds() {
    for (tag, uses, name) in [
        (
            "inner-type",
            "int g() { return decltype([] { return decltype([] { M m; return m.v; }){}(); }){}(); }",
            "g()::local(0)::operator()() const::local(0)",
        ),
        (
            "inner-expression",
            "int g() { return decltype([] { return [] { M m; return m.v; }(); }){}(); }",
            "g()::local(0)",
        ),
        (
            "generic",
            "int g() { return decltype([](auto) { M m; return m.v; }){}(0); }",
            "g()::local(0)",
        ),
        (
            "local-class",
            "int g() { return decltype([] { struct L { int v = M().v; int h() { return v; } }; \
             return L{}.h(); }){}(); }",
            "g()::local(0)",
        ),
        (
            "static",
            "int g() { return decltype([] { static int v = M().v; return v; }){}(); }",
            "g()::local(0)",
        ),
        (
            "default-argument",
            "int g() { return decltype([](int v = M().v) { return v; }){}(); }",
            "g()::local(0)",
        ),
        (
            "of-a-local-class",
            "int g() { struct L { decltype([] { M m; return m.v; }) x; }; return L{}.x(); }",
            "g()::local(0)::x::local(0)",
        ),
        (
            "in-a-method",
            "struct K { int h() { return decltype([] { M m; return m.v; }){}(); } };\n\
             int g() { return K{}.h(); }",
            "K::h()::local(0)",
        ),
    ] {
        let wrong = image(tag, MEMBER, false, uses);
        assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0), "{tag}: {wrong:?}");
        changed(&wrong, name);
        accepted(tag, &image(tag, MEMBER, true, uses));
    }
}

/// Known loss: in a type written in a template the closure of the pattern
/// has no number. The instantiation's own lambda has its unit and its row,
/// but the pattern is indeterminate, so the right twin is refused too, as it
/// was before the lambda had a unit.
#[test]
fn wp611_known_loss_a_lambda_in_a_type_in_a_template() {
    for (tag, local, user, name) in [
        ("in-a-template", "M", "h<int>()", "h<int>()::local(0)"),
        ("of-a-template", "T", "h<M>()", "h<M>()::local(0)"),
    ] {
        let uses = format!(
            "template<class T> int h() {{ return decltype([] {{ {local} m; return m.v; }}){{}}(); }}\n\
             int g() {{ return {user}; }}"
        );
        for standard in ["c++20", "c++23"] {
            let wrong = image_at(standard, tag, MEMBER, false, &uses);
            assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0), "{wrong:?}");
            changed(&wrong, name);
            let right = image_at(standard, tag, MEMBER, true, &uses);
            assert_eq!((right.verdict.as_str(), right.tier.0), ("not_verified", 0), "{right:?}");
            assert!(
                right
                    .findings
                    .contains(&("indeterminate".into(), "template <class> int h()".into())),
                "{right:?}"
            );
            let kinds = ["indeterminate", "derived_indeterminate"];
            assert!(
                right.findings.iter().all(|(kind, _)| kinds.contains(&kind.as_str())),
                "the twin has a row of a change: {right:?}"
            );
        }
    }
}

/// A lambda in an argument list that the user's own stream writes in full
/// (a concept-id's, a template's own call) is held there: the user has the
/// row, and the right twin has none.
#[test]
fn wp611_a_lambda_in_an_argument_list_is_held() {
    const HEAD: &str = "\
namespace a { struct E { }; template<class T> char f(const T&, ...); }
template<class T, auto F> concept C = F(0) == 7;
template<auto F> int call() { return F(0); }
";
    const LAMBDA: &str = "[](int) { return sizeof(f(a::E{}, 0)) == 1 ? 7 : 50; }";
    for (tag, uses, user) in [
        ("concept", "int g() { return C<int, #> ? 7 : 50; }", ("changed", "g()")),
        (
            "concept-of-a-variable",
            "constexpr bool v = C<int, #>;\nint g() { return v ? 7 : 50; }",
            ("changed", "v"),
        ),
        (
            "call-in-a-template",
            "template<class T> int h() { return call<#>(); }\nint g() { return h<int>(); }",
            ("derived_changed", "h<int>()::local(0)"),
        ),
        (
            "concept-in-a-template",
            "template<class T> int h() { return C<T, #> ? 7 : 50; }\nint g() { return h<int>(); }",
            ("derived_changed", "h<int>()::<definition>"),
        ),
    ] {
        let uses = uses.replace('#', LAMBDA);
        let [pre, post] = ["a", "b"].map(|name| {
            format!(
                "{HEAD}namespace {name} {{ int f(const a::E&, int); }}\n{uses}\n\
                 int main() {{ return g(); }}\n"
            )
        });
        for standard in ["c++20", "c++23"] {
            let r = judge_at(standard, tag, "", (&pre, 50), (&post, 7));
            assert_eq!((r.verdict.as_str(), r.tier.0), ("not_verified", 0), "{tag}: {r:?}");
            let row = (user.0.to_owned(), user.1.to_owned());
            assert!(r.findings.contains(&row), "{tag}: no row {row:?}: {r:?}");
            let same = judge_at(standard, tag, "", (&pre, 50), (&pre, 50));
            let unheld = same.causes.iter().any(|(cause, _)| cause.contains("body-unheld"));
            assert!(!unheld, "{tag}: {same:?}");
        }
    }
}

/// `f(target::E{}, 0)` selects the function when its namespace is `target`.
const MOVED: &str = "\
namespace target { struct E { }; template<class T> char f(const T&, ...); }
namespace NAME { int FUNCTION(const target::E&, int); }
";
const MOVED_RULE: &str = "\
existing target::E
existing template <class> char target::f(const type-parameter-0-0 &, ...)
relocate old => :: target
";
const ASKS: &str = "[](int) { return sizeof(f(target::E{}, 0)) == 1 ? 7 : 50; }";

/// The images of `uses`, where `#` is the lambda [`ASKS`], before and after
/// the move of `function`: `f`, or another name for the right twin.
fn moved(standard: &str, tag: &str, uses: &str, function: &str, values: (i32, i32)) -> Run {
    let [pre, post] = ["old", "target"].map(|name| {
        let head = MOVED.replace("NAME", name).replace("FUNCTION", function);
        format!("{head}{}\nint main() {{ return g(); }}\n", uses.replace('#', ASKS))
    });
    let tag = format!("{tag}-{function}");
    judge_at(standard, &tag, MOVED_RULE, (&pre, values.0), (&post, values.1))
}

/// What a variable without an initialiser is constructed by, where its type
/// depends on a template's parameter: the front end adds the call when it
/// instantiates the definition, and `spec/digest-kinds.md` §11.9 does not
/// write it. The class decides it, and the class has the row: of the
/// constructors' deduction, of a default argument, of a default member
/// initialiser.
const ADDED: [(&str, &str, &str); 3] = [
    (
        "constructor",
        "template<bool> struct on { }; template<> struct on<true> { using type = int; };
template<class T> struct M {
    int v;
    template<class U = T, typename on<sizeof(f(U{}, 0)) == 1>::type = 0> M() : v(7) { }
    template<class U = T, typename on<sizeof(f(U{}, 0)) != 1>::type = 0> M() : v(50) { }
};",
        "bindings in deduction of template <class, typename on<sizeof (f(U{}, 0)) == 1>::type> \
         M<target::E>::M()<target::E>",
    ),
    (
        "argument",
        "template<class T> struct M { int v; M(int k = sizeof(f(T{}, 0)) == 1 ? 7 : 50) : v(k) { } };",
        "M<target::E>::M(int)::<default_argument 0>",
    ),
    (
        "member",
        "template<class T> struct M { int v = sizeof(f(T{}, 0)) == 1 ? 7 : 50; };",
        "M<target::E>::v::<default_argument 0>",
    ),
];

/// The variables, and an expression for the value of each.
const VARIABLES: [(&str, &str); 6] = [
    ("template<class T> M<T> plain;", "plain<target::E>.v"),
    (
        "template<class T> struct S { static M<T> out; }; template<class T> M<T> S<T>::out;",
        "S<target::E>::out.v",
    ),
    ("template<class T> struct I { static inline M<T> in; };", "I<target::E>::in.v"),
    ("template<class T> M<T> array[2];", "array<target::E>[1].v"),
    ("template<class T> thread_local M<T> each;", "each<target::E>.v"),
    ("template<template<class> class C, class T> C<T> named;", "named<M, target::E>.v"),
];

#[test]
fn wp611_an_initialiser_added_on_use() {
    for standard in ["c++17", "c++20", "c++23"] {
        for (what, class, row) in ADDED {
            // Every variable in one program: nothing stands against the twin.
            let variables = VARIABLES.map(|(variable, _)| variable).join("\n");
            let values = VARIABLES.map(|(_, value)| value).join(" == 7 && ");
            let all = format!("{class}\n{variables}\nint g() {{ return {values} == 7 ? 7 : 50; }}");
            accepted(what, &moved(standard, what, &all, "k", (7, 7)));
            for (i, (variable, value)) in VARIABLES.into_iter().enumerate() {
                // One variable is enough for the other two classes.
                if i > 0 && what != "constructor" {
                    break;
                }
                let uses = format!("{class}\n{variable}\nint g() {{ return {value}; }}");
                let r = moved(standard, &format!("{what}-{i}"), &uses, "f", (7, 50));
                assert_eq!(
                    (r.verdict.as_str(), r.tier.0),
                    ("not_verified", 0),
                    "{what} {i}: {r:?}"
                );
                changed(&r, row);
            }
        }
    }
}

/// Refused: the only cause is a body in no unit, a row on the unit of the
/// order. It is what WP-681 has to remove.
fn lost(r: &Run) {
    assert_eq!((r.verdict.as_str(), r.tier.0), ("not_verified", 0), "{r:?}");
    let only = r.causes.iter().all(|(cause, _)| cause == "unaccounted digest/body-unheld");
    assert!(only && !r.causes.is_empty(), "{r:?}");
    let row = ("indeterminate".to_owned(), "<order>".to_owned());
    assert!(r.findings.contains(&row), "{r:?}");
}

/// Known lost (WP-681).
/// One function with C linkage, and a default argument in each of two
/// namespaces: the function has one unit, which writes one of them. The
/// other is in no unit, so an image that changes it is refused, and so is the
/// right twin, for `unaccounted digest/body-unheld`. The declarations stay in
/// their namespaces, so the rule of WP-622 for that says nothing here. WP-681
/// is to give the right twin back: every declaration's default argument in the
/// function's unit, and in a call the declaration whose argument it uses. The
/// wrong image has to stay refused.
#[test]
fn wp611_known_loss_a_default_argument_in_a_second_namespace() {
    let uses = "namespace a { extern \"C\" int c(int = 5); }
namespace b { extern \"C\" int c(int = (sizeof(f(target::E{}, 0)) == 1 ? 7 : 50)); }
extern \"C\" int c(int x) { return x; }
int g() { return b::c(); }";
    for standard in ["c++17", "c++20", "c++23"] {
        for (function, after) in [("f", 50), ("k", 7)] {
            let r = moved(standard, "second-default", uses, function, (7, after));
            lost(&r);
        }
    }
}

/// Known lost (WP-681).
/// A statement expression in a `decltype`, which declares an initialised
/// variable or a local type: what it declares is in an operand unit or in
/// none, so no image is accepted, a right one neither, for
/// `unaccounted digest/body-unheld`. The wrong image has its row besides, and has
/// to stay refused when WP-681 gives the right one back. In `sizeof`, and without a declaration, the program is
/// accepted. g++ 13 and g++ 14 do not build the one with a type. Whole
/// migrations of such programs, with the causes: `migrate_run`,
/// `derived_rows/statement_expressions.txt`.
#[test]
fn wp611_known_loss_a_statement_expression_in_a_type() {
    let asks = "sizeof(f(target::E{}, 0)) == 1 ? 7 : 50";
    let forms = [
        ("variable", format!("decltype(({{ int k = 3; k; }})) n = {asks}; return n;")),
        ("type", format!("decltype(({{ struct L {{ int v = 7; }}; 7; }})) n = {asks}; return n;")),
        ("sizeof", format!("return sizeof(({{ int k = 3; k; }})) * 0 + ({asks});")),
        ("plain", format!("decltype(({{ 3; }})) n = {asks}; return n;")),
    ];
    for standard in ["c++17", "c++20", "c++23"] {
        for (i, (tag, body)) in forms.iter().enumerate() {
            let tag = format!("statement-{tag}");
            let uses = format!("int g() {{ {body} }}");
            let right = moved(standard, &tag, &uses, "k", (7, 7));
            if i < 2 {
                lost(&right);
            } else {
                accepted(&tag, &right);
            }
            let wrong = moved(standard, &tag, &uses, "f", (7, 50));
            assert!(
                wrong.findings.contains(&("changed".to_owned(), "g()".to_owned())),
                "{wrong:?}"
            );
        }
    }
}

/// A variable with its initialiser in source inside something Kiln
/// instantiates: a member of a partial specialisation written for one implicit
/// specialisation, by itself, in a nested class, or a variable template's
/// partial specialisation; and what uses it. It has no pattern, and its
/// `definition` has the initialiser. The values are clang++ 19's; g++ 14 takes
/// the primary template in all four and gives 1 for each image.
const SOURCE: [(&str, &str, &str); 4] = [
    (
        "constexpr",
        "template<> template<class U> struct P<long>::B<U*, 3> { static constexpr int w = sizeof(U) - 1 + INIT; };",
        "P<long>::B<char*, 3>::w",
    ),
    (
        "nested",
        "template<> template<class U> struct P<long>::B<U*, 3> { struct N { static constexpr int w = sizeof(U) - 1 + INIT; }; };",
        "P<long>::B<char*, 3>::N::w",
    ),
    (
        "inline",
        "template<> template<class U> struct P<long>::B<U*, 3> { static inline int w = INIT; };",
        "P<long>::B<char*, 3>::w",
    ),
    (
        "variable",
        "template<> template<class U> constexpr int P<long>::v<U*> = sizeof(U) * 0 + INIT;",
        "P<long>::v<char*>",
    ),
];
const PRIMARY: &str = "\
template<class T> struct P {
    template<class U, int n> struct B { static constexpr int w = 1; struct N { static constexpr int w = 1; }; };
    template<class U> static constexpr int v = 1;
};";
const INIT: &str = "(sizeof(f(target::E{}, 0)) == 1 ? 7 : 50)";

/// The images of `text` with [`INIT`], before the move of `function` and
/// after it, where the initialiser is `after`.
fn initialised(standard: &str, tag: &str, text: &str, function: &str, after: (&str, i32)) -> Run {
    let [pre, post] = [("old", INIT), ("target", after.0)].map(|(name, init)| {
        let head = MOVED.replace("NAME", name).replace("FUNCTION", function);
        format!("{head}{}\nint main() {{ return g(); }}\n", text.replace("INIT", init))
    });
    judge_at(standard, tag, MOVED_RULE, (&pre, 7), (&post, after.1))
}

/// Used or not, the right program is verified, and one whose initialiser the
/// move or an edit changes is refused, by the variable's own row. Without a
/// use the edit had no row before this package, and the image was accepted.
#[test]
fn wp611_an_initialiser_in_source_without_a_pattern() {
    let edited = "(sizeof(f(target::E{}, 0)) == 1 ? 7 : 9)";
    for standard in ["c++17", "c++20", "c++23"] {
        for (name, declared, used) in SOURCE {
            for (tag, value, after) in [("used", used, 50), ("unused", "7", 7)] {
                let text = format!("{PRIMARY}\n{declared}\nint g() {{ return {value}; }}");
                let tag = format!("source-{name}-{tag}");
                let run = |of: &str, function, init: (&str, i32)| {
                    initialised(standard, &format!("{tag}-{of}"), &text, function, init)
                };
                let right = run("right", "k", (INIT, 7));
                assert_eq!(right.verdict, "verified", "{tag} {standard}: {right:?}");
                for wrong in [run("moved", "f", (INIT, after)), run("edited", "k", (edited, 7))] {
                    assert_eq!(wrong.verdict, "not_verified", "{tag} {standard}: {wrong:?}");
                    assert_eq!(wrong.tier.0, 0, "{tag} {standard}: {wrong:?}");
                    assert!(
                        wrong.findings.iter().any(|(kind, name)| {
                            kind == "derived_changed" && name.contains("type-parameter-0-0")
                        }),
                        "{tag} {standard}: no row of the declaration in source: {wrong:?}"
                    );
                }
            }
        }
    }
}

/// The same of a member of a class specialised in its class, defined outside
/// it (g++ 14 takes no specialisation there). Main verifies no program with
/// one, for the arguments of the specialisation have no account
/// (`spelling/specialisation-arguments`), and neither does this: the right
/// program has that cause alone, and the changed ones have the variable's row.
#[test]
fn wp611_an_initialiser_of_a_member_specialised_in_its_class() {
    let edited = "(sizeof(f(target::E{}, 0)) == 1 ? 7 : 9)";
    let class = "template<class T> struct O { \
                 template<class U> struct I; template<> struct I<int> { static int s; }; };\n\
                 int O<char>::I<int>::s = INIT;";
    for standard in ["c++17", "c++20", "c++23"] {
        for (tag, value, after) in [("used", "O<char>::I<int>::s", 50), ("unused", "7", 7)] {
            let text = format!("{class}\nint g() {{ return {value}; }}");
            let tag = format!("source-member-{tag}");
            let run = |of: &str, function, init: (&str, i32)| {
                initialised(standard, &format!("{tag}-{of}"), &text, function, init)
            };
            let right = run("right", "k", (INIT, 7));
            assert_eq!((right.verdict.as_str(), right.tier.0), ("not_verified", 0), "{right:?}");
            assert!(
                right.causes.iter().all(|(c, _)| c.contains("spelling/specialisation-arguments")),
                "{tag} {standard}: {right:?}"
            );
            let row = ("derived_changed".to_owned(), "O<char>::I<int>::s::<definition>".to_owned());
            for wrong in [run("moved", "f", (INIT, after)), run("edited", "k", (edited, 7))] {
                assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0));
                assert!(wrong.findings.contains(&row), "{tag} {standard}: {wrong:?}");
            }
        }
    }
}

/// The images of `uses`, whose `f` (`k` in the right twin) moves next to
/// `target::E`. The compilers of these tests have no expansion statements, so none
/// is built here; g++ 16.1 has them.
fn expanded(standard: &str, tag: &str, uses: &str, function: &str) -> Run {
    let [pre, post] = ["old", "target"].map(|name| {
        format!(
            "namespace target {{ struct E {{ }}; \
             template<class T> constexpr char f(const T&, ...) {{ return 0; }} }}\n\
             namespace {name} {{ constexpr int {function}(const target::E&, int) {{ return 0; }} }}\n\
             {}\n",
            uses.replace('#', "sizeof(f(target::E{}, 0))")
        )
    });
    let tag = format!("{tag}-{function}-{}", &standard[3..]);
    compared(standard, &tag, MOVED_RULE, &written(&tag, &pre, &post))
}

/// An expansion statement over a range has two variables that no statement
/// declares: `__end`, and where the elements are counted one by one the last
/// `__iter`, made only to count. They are bodies in no unit, so the right
/// program is refused too. Kiln WP-5619 has the cause; WP-617 has the
/// evidence of an expansion statement.
#[test]
fn wp611_known_loss_an_expansion_statement_over_a_range() {
    let range = "\
struct A {
    int v[4];
    constexpr const int* begin() const { return v; }
    constexpr const int* end() const { return v + #; }
};
constexpr A a{{7, 43, 0, 0}};
int g() { int s = 0; template for (constexpr int x : a) s += x; return s; }";
    for standard in ["c++23", "c++26"] {
        let right = expanded(standard, "expansion-range", range, "k");
        assert_eq!((right.verdict.as_str(), right.tier.0), ("not_verified", 0), "{right:?}");
        assert!(
            right.causes.iter().all(|(cause, _)| cause.contains("body-unheld")),
            "{standard}: {right:?}"
        );
        let wrong = expanded(standard, "expansion-range", range, "f");
        let row = ("changed".to_owned(), "g()".to_owned());
        assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0), "{wrong:?}");
        assert!(wrong.findings.contains(&row), "{standard}: {wrong:?}");
    }
}

/// A `std::meta` function that reads a range by iterating it (C++26): the front
/// end builds a body for its own evaluation, which collects the elements into a
/// `std::vector`, and no declaration has it. Its five variables are bodies in no
/// unit. This costs no program that main accepts: `^^` in the type of
/// `std::meta::info` is refused by itself, as the array shows, which is read by
/// layout. Kiln WP-5619 has the body; WP-617 the evidence of reflection.
#[test]
fn wp611_known_loss_a_range_that_a_reflection_function_iterates() {
    let library = "\
namespace std {
using size_t = decltype(sizeof 0);
template<class T> struct vector {
    T *b = nullptr, *e = nullptr;
    constexpr vector() = default;
    constexpr ~vector() { delete[] b; }
    template<class U> constexpr T& emplace_back(U&& u) {
        size_t n = e - b;
        T* m = new T[n + 1];
        for (size_t i = 0; i < n; ++i) m[i] = b[i];
        m[n] = static_cast<U&&>(u);
        delete[] b;
        b = m;
        e = m + n + 1;
        return m[n];
    }
    constexpr T* begin() const { return b; }
    constexpr T* end() const { return e; }
    constexpr T* data() const { return b; }
    constexpr size_t size() const { return e - b; }
};
template<class T> struct plain { using type = T; };
template<class T> struct plain<T&> { using type = T; };
template<class T> struct plain<T&&> { using type = T; };
namespace ranges { template<class R> using range_value_t = typename plain<R>::type::value_type; }
namespace meta {
using info = decltype(^^int);
template<class T> consteval T extract(info);
template<class R> consteval info __kiln_reflect_constant_array(R&&);
}
}
struct It {
    int i;
    constexpr int operator*() const { return i; }
    constexpr It& operator++() { ++i; return *this; }
    constexpr bool operator==(const It& o) const { return i == o.i; }
};
struct R {
    using value_type = int;
    constexpr It begin() const { return {# == 1 ? 7 : 50}; }
    constexpr It end() const { return {# == 1 ? 9 : 52}; }
};
constexpr int v[]{7, 8};
constexpr int first = std::meta::extract<const int*>(std::meta::__kiln_reflect_constant_array(ARG))[0];
int g() { return first; }";
    let run =
        |tag: &str, arg, function| expanded("c++26", tag, &library.replace("ARG", arg), function);
    let causes = |r: &Run| -> std::collections::BTreeSet<String> {
        assert_eq!((r.verdict.as_str(), r.tier.0), ("not_verified", 0), "{r:?}");
        r.causes.iter().map(|(cause, _)| cause.clone()).collect()
    };
    let layout = causes(&run("meta-layout", "v", "k"));
    assert!(layout.iter().all(|c| c.contains("CXXReflectExpr")), "{layout:?}");
    let iterated = causes(&run("meta-iterated", "R{}", "k"));
    let more: Vec<&String> = iterated.difference(&layout).collect();
    assert!(layout.is_subset(&iterated), "{iterated:?}");
    assert!(more.len() == 1 && more[0].contains("body-unheld"), "{more:?}");
    let wrong = run("meta-iterated", "R{}", "f");
    causes(&wrong);
    let row = ("derived_changed".to_owned(), "first::<value>".to_owned());
    assert!(wrong.findings.contains(&row), "{wrong:?}");
}

/// `constexpr` elements of a local `constexpr` tuple-like object, C++26: the
/// front end first binds them by a `static` reference, which such an object
/// does not allow, and the `__u` variables of that attempt stay, declared by no
/// statement (Kiln WP-5619, WP-617). Of an object at namespace scope the first
/// attempt is the declaration.
#[test]
fn wp611_known_loss_an_expansion_statement_over_a_local_constexpr_tuple() {
    let tuple = "\
namespace std {
using size_t = decltype(sizeof 0);
template<class T> struct tuple_size;
template<size_t I, class T> struct tuple_element;
}
struct P {
    int a, b;
    template<std::size_t I> constexpr const int& get() const { return I == 0 ? a : b; }
};
template<> struct std::tuple_size<const P> { static constexpr std::size_t value = 2; };
template<std::size_t I> struct std::tuple_element<I, const P> { using type = const int; };
";
    let uses = "int s = 0; template for (constexpr auto x : p) s += # == 1 ? x : 25; return s; }";
    let object = "constexpr P p{3, 4};";
    let local = format!("{tuple}int g() {{ {object} {uses}");
    let global = format!("{tuple}{object} int g() {{ {uses}");
    // g++ 16.1 wants `static` here, and then the program is accepted.
    let fixed = local.replace("constexpr P p{3", "static constexpr P p{3");
    accepted("expansion-static-tuple", &expanded("c++26", "expansion-static-tuple", &fixed, "k"));
    let right = expanded("c++26", "expansion-local-tuple", &local, "k");
    assert_eq!((right.verdict.as_str(), right.tier.0), ("not_verified", 0), "{right:?}");
    assert!(right.causes.iter().all(|(cause, _)| cause.contains("body-unheld")), "{right:?}");
    accepted("expansion-global-tuple", &expanded("c++26", "expansion-global-tuple", &global, "k"));
    for (tag, uses) in [("expansion-local-tuple", &local), ("expansion-global-tuple", &global)] {
        let wrong = expanded("c++26", tag, uses, "f");
        let row = ("changed".to_owned(), "g()".to_owned());
        assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0), "{wrong:?}");
        assert!(wrong.findings.contains(&row), "{tag}: {wrong:?}");
    }
}

/// An expansion statement over a pack, or over a tuple-like object whose
/// elements are not `constexpr`, has every variable in a statement: the right
/// program is verified, the wrong one has its row.
#[test]
fn wp611_expansion_statements_over_a_pack_and_a_tuple() {
    let pack = "\
template<class... T> int h(T... t) {
    int s = 0;
    template for (auto x : {t...}) s += # == 1 ? x : 25;
    return s;
}
int g() { return h(3, 4); }";
    let tuple = "\
namespace std {
using size_t = decltype(sizeof 0);
template<class T> struct tuple_size;
template<size_t I, class T> struct tuple_element;
}
struct P { int a, b; template<std::size_t I> constexpr int get() const { return I == 0 ? a : b; } };
template<> struct std::tuple_size<P> { static constexpr std::size_t value = 2; };
template<std::size_t I> struct std::tuple_element<I, P> { using type = int; };
int g() {
    P p{3, 4};
    int s = 0;
    template for (auto x : p) s += # == 1 ? x : 25;
    return s;
}";
    for standard in ["c++23", "c++26"] {
        for (tag, uses, row) in [
            ("expansion-pack", pack, ("derived_changed", "h<int, int>(int, int)::<definition>")),
            ("expansion-tuple", tuple, ("changed", "g()")),
        ] {
            accepted(tag, &expanded(standard, tag, uses, "k"));
            let wrong = expanded(standard, tag, uses, "f");
            let row = (row.0.to_owned(), row.1.to_owned());
            assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0), "{wrong:?}");
            assert!(wrong.findings.contains(&row), "{tag} {standard}: {wrong:?}");
        }
    }
}

/// The other places a lambda can stand in, with its value used: the user's
/// own stream has the lambda, or the value the front end kept of it, and the
/// user has a row of its own.
const IN_A_PLACE: &str = "\
int param(int x = #(0)) { return x; }
int bound() { char b[(#(0))]; return sizeof(b); }
struct BoundField { char b[(#(0))]; };
int bound_type() { return sizeof(char[(#(0))]); }
struct Width { int a : (#(0) == 7 ? 7 : 3); };
int width() { Width k{}; k.a = 5; return k.a == 5 ? 7 : 50; }
int aligned() { alignas(#(0) == 7 ? 8 : 64) char k[1]; return alignof(k) == 8 ? 7 : 50; }
void except() noexcept(#(0) == 7) { }
struct Explicit { int v; explicit(#(0) == 7) Explicit(int) : v(50) { } Explicit(long) : v(7) { } };
int converted() { Explicit a = 0; return a.v; }
int cased() { switch (7) { case #(0): return 7; default: return 50; } }
int chosen() { if constexpr (#(0) == 7) return 7; else return 50; }
int asserted() { static_assert(#(0) == 7 || #(0) == 50); return #(0); }
int required() { return requires { requires #(0) == 7; } ? 7 : 50; }
struct Member { int x = #(0); };
template<class T, auto F> concept C = F(0) == 7;
int argument() { return C<int, #> ? 7 : 50; }
template<class T> constexpr int n = #(0);
int pointer() { auto p = +#; return p(0); }
template<int N> int count() { return N; }
int value() { return count<sizeof(char[(#(0))])>(); }
int g() {
    int all[] = {param(), bound(), sizeof(BoundField), bound_type(), width(), aligned(),
                 noexcept(except()) ? 7 : 50, converted(), cased(), chosen(), asserted(),
                 required(), Member{}.x, argument(), n<int>, pointer(), value()};
    for (int one : all) if (one != all[0]) return 1;
    return all[0];
}";

#[test]
fn wp611_a_lambda_in_another_place_is_its_users() {
    for standard in ["c++20", "c++23"] {
        let wrong = moved(standard, "in-a-place", IN_A_PLACE, "f", (7, 50));
        assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0), "{wrong:?}");
        for user in [
            "param(int)",
            "bound()",
            "BoundField::b",
            "bound_type()",
            "Width::a",
            "aligned()",
            "except()",
            "Explicit::Explicit(int)",
            "cased()",
            "chosen()",
            "asserted()",
            "required()",
            "Member::x",
            "argument()",
            "n",
            "pointer()",
            "value()",
        ] {
            let row = ("changed".to_owned(), user.to_owned());
            assert!(wrong.findings.contains(&row), "no row {row:?}: {wrong:?}");
        }
        accepted("in-a-place", &moved(standard, "in-a-place", IN_A_PLACE, "k", (7, 7)));
    }
}

/// Known loss: a lambda that is only called in an unevaluated operand. The
/// value cannot depend on what its body calls, and the image is refused, for
/// the body is compared as any other (`sizeof(#(0))` in an expression always
/// was: its row is on the user). No unit is indeterminate.
#[test]
fn wp611_known_loss_a_lambda_called_in_an_unevaluated_operand() {
    let uses = "int g() { decltype(#(0)) x = 7; return x; }";
    for standard in ["c++20", "c++23"] {
        let r = moved(standard, "unevaluated", uses, "f", (7, 7));
        assert_eq!(r.verdict, "not_verified", "{r:?}");
        changed(&r, "g()::local(0)");
        assert!(r.findings.iter().all(|(kind, _)| !kind.contains("indeterminate")), "{r:?}");
        accepted("unevaluated", &moved(standard, "unevaluated", uses, "k", (7, 7)));
    }
}

/// Known loss: a local class in a lambda in a constant bound. The front end
/// keeps the bound's value alone, so the closure has no number, and a
/// member that is a unit of its own, supplied implicitly or by `= default`,
/// is keyed under it: indeterminate. The gate does not count the rows.
#[test]
fn wp611_known_loss_a_defaulted_member_in_a_bound() {
    for (tag, member) in [("bound-defaulted", "constexpr L() = default;"), ("bound-implicit", "")] {
        let uses = format!(
            "struct N {{ int v; constexpr N() : v(7) {{ }} }};\n\
             int g() {{ char b[([] {{ struct L {{ N m; {member} }}; L l; return l.m.v; }}())]; \
             return sizeof(b); }}"
        );
        let r = moved("c++17", tag, &uses, "k", (7, 7));
        assert_eq!(r.verdict, "not_verified", "{tag}: {r:?}");
        for (kind, name) in &r.findings {
            let of_the_member =
                name.starts_with("g()::local(?)::operator()() const::local(0)::L()");
            assert!(kind == "derived_indeterminate" && of_the_member, "{tag}: {r:?}");
        }
    }
}

/// The body of a lambda in a constant bound is in no unit, for the array has
/// the bound's value alone. What that body instantiates runs, and is compared:
/// a variable's initialiser that the bound's lambda alone names.
#[test]
fn wp611_what_a_bound_instantiates_is_compared() {
    const OUT: &str = "int out = 1;\n";
    let named = format!(
        "{OUT}template<class T> struct R {{ static int x; }};\n\
         template<class T> int R<T>::x = (out = sizeof(f(T{{}}, 0)) == 1 ? 7 : 50);\n\
         char b[([] {{ return &R<target::E>::x != nullptr ? 7 : 3; }}())];\n\
         int g() {{ return out; }}"
    );
    for standard in ["c++17", "c++20", "c++23"] {
        let wrong = moved(standard, "bound-instantiates", &named, "f", (7, 50));
        assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0), "{wrong:?}");
        changed(&wrong, "R<target::E>::x::<definition>");
        let right = moved(standard, "bound-instantiates", &named, "k", (7, 7));
        accepted("bound-instantiates", &right);
    }
    // A lambda in the bound's lambda is the argument: it has no number, and
    // the variable's units are indeterminate, in the right image too.
    let nested = format!(
        "{OUT}template<class F> struct R {{ static int x; }};\n\
         template<class F> int R<F>::x = (out = F{{}}(0));\n\
         char b[([] {{ auto l = #; return &R<decltype(l)>::x != nullptr ? 7 : 3; }}())];\n\
         int g() {{ return out; }}"
    );
    for standard in ["c++20", "c++23"] {
        for (function, values) in [("f", (7, 50)), ("k", (7, 7))] {
            let r = moved(standard, "bound-nested", &nested, function, values);
            assert_eq!(r.verdict, "not_verified", "{r:?}");
            let row = |(kind, name): &(String, String)| {
                kind == "derived_indeterminate" && name.ends_with("::x::<definition>")
            };
            assert!(r.findings.iter().any(row), "{r:?}");
        }
    }
}

/// A lambda in the type of an inline variable of a shared header.
#[test]
fn wp611_a_lambda_in_a_type_in_a_header() {
    let uses = "inline decltype(#) shared;\ninline int through() { return shared(0); }\n\
                // end of h.h\nint g() { return through(); }";
    for standard in ["c++20", "c++23"] {
        let wrong = moved(standard, "header", uses, "f", (7, 50));
        assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0), "{wrong:?}");
        changed(&wrong, "shared::local(0)");
        accepted("header", &moved(standard, "header", uses, "k", (7, 7)));
    }
}

/// A directive for the moved namespace inside a lambda in a type. The
/// destination is open in a read-only dependency already, with a better
/// `k(char)`, which the lambda finds after the move. In `OPENED` the moved
/// function loses to it, in `BESIDE` a global one does. `#` is the lambda.
const OPENED: &str = "namespace NAME { constexpr int k(int) { return 7; } }\n";
const BESIDE: &str = "\
namespace NAME { inline int other() { return 0; } }
constexpr int k(int) { return 7; }
";

/// The images of `uses` after `head`, whose lambda has `opens` before its
/// call. The right twin's dependency has another name for its function.
fn opened(standard: &str, tag: &str, (head, opens): (&str, &str), uses: &str, right: bool) -> Run {
    let theirs = if right { "z" } else { "k" };
    let [pre, post] = ["old", "target"].map(|name| {
        let lambda = format!("[] {{ {opens} return k('a'); }}");
        let program = format!("{head}{}", uses.replace('#', &lambda)).replace("NAME", name);
        format!(
            "namespace target {{ struct Dep {{ int v; }}; \
             constexpr int {theirs}(char) {{ return 50; }} }}\n// end of dep/dep.h\n\
             {program}\nint main() {{ return g(); }}\n"
        )
    });
    let tag = format!("opened-{tag}-{}", if right { "right" } else { "wrong" });
    let value = if right { 7 } else { 50 };
    judge_at(standard, &tag, "relocate old => :: target\n", (&pre, 7), (&post, value))
}

const DIRECTIVE: &str = "using namespace NAME;";

#[test]
fn wp611_a_directive_in_a_lambda_in_a_type() {
    const ALIAS: &str = "using L = decltype(#);\nint g() { return L{}(); }";
    let using = (OPENED, "using NAME::k;");
    for (tag, form, uses, owner) in [
        ("moved", (OPENED, DIRECTIVE), ALIAS, "L"),
        ("global", (BESIDE, DIRECTIVE), ALIAS, "L"),
        ("declaration", using, ALIAS, "L"),
        (
            "member",
            (BESIDE, DIRECTIVE),
            "struct S { decltype(#) m; };\nint g() { return S().m(); }",
            "S::m",
        ),
        (
            "initialised-member",
            (BESIDE, DIRECTIVE),
            "struct S { decltype(#) m = {}; };\nint g() { return S().m(); }",
            "S::m",
        ),
        (
            "argument",
            (BESIDE, DIRECTIVE),
            "template<class F> struct Z { int v = F{}(); };\n\
             int g() { return Z<decltype(#)>().v; }",
            "g()",
        ),
        (
            "return",
            (BESIDE, DIRECTIVE),
            "inline decltype(#) r() { return {}; }\nint g() { return r()(); }",
            "r()",
        ),
        (
            "noexcept",
            (BESIDE, DIRECTIVE),
            "inline void e() noexcept(decltype(#){}() == 7) { }\n\
             int g() { return noexcept(e()) ? 7 : 50; }",
            "e()",
        ),
    ] {
        for standard in ["c++20", "c++23"] {
            let wrong = opened(standard, tag, form, uses, false);
            assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0), "{wrong:?}");
            changed(&wrong, &format!("{owner}::local(0)"));
            accepted(tag, &opened(standard, tag, form, uses, true));
        }
    }
}

/// In a requires-expression the user's own stream has the lambda.
#[test]
fn wp611_a_directive_in_a_lambda_in_a_requires() {
    let uses = "int g() { return requires { requires #() == 7; } ? 7 : 50; }";
    for standard in ["c++20", "c++23"] {
        let wrong = opened(standard, "requires", (BESIDE, DIRECTIVE), uses, false);
        assert_eq!((wrong.verdict.as_str(), wrong.tier.0), ("not_verified", 0), "{wrong:?}");
        assert!(wrong.findings.contains(&("changed".into(), "g()".into())), "{wrong:?}");
        accepted("requires", &opened(standard, "requires", (BESIDE, DIRECTIVE), uses, true));
    }
}

/// Known loss: where the closure has no number its user is indeterminate,
/// so the right twin is refused with the same rows as the wrong image.
#[test]
fn wp611_known_loss_a_directive_in_a_lambda_without_a_number() {
    for (tag, uses, user) in [
        ("base", "struct D : decltype(#) { };\nint g() { return D{}(); }", "D"),
        (
            "alias-template",
            "template<class T> using L = decltype(#);\nint g() { return L<int>{}(); }",
            "g()",
        ),
        (
            "constraint",
            "template<class T> requires (#() == 7) int r(T) { return 7; }\n\
             template<class T> int r(T) { return 50; }\nint g() { return r(0); }",
            "int r(type-parameter-0-0)",
        ),
    ] {
        for standard in ["c++20", "c++23"] {
            for right in [false, true] {
                let r = opened(standard, tag, (BESIDE, DIRECTIVE), uses, right);
                assert_eq!((r.verdict.as_str(), r.tier.0), ("not_verified", 0), "{tag}: {r:?}");
                let row = |(kind, name): &(String, String)| {
                    kind == "indeterminate" && name.contains(user)
                };
                assert!(r.findings.iter().any(row), "{tag}, right {right}: {r:?}");
            }
        }
    }
}

/// Two lambdas in one type have a key each, and an exchange of them is
/// seen, also of two that are equal but for what they call.
#[test]
fn wp611_two_lambdas_in_one_type() {
    let two = |one: &str, two: &str| {
        format!(
            "int one() {{ return 7; }}\nint two() {{ return 50; }}\n\
             template<class A, class B> struct P {{ static int go() {{ return A{{}}(); }} }};\n\
             int g() {{ return P<decltype([] {{ return {one}; }}), decltype([] {{ return {two}; }})>\
             ::go(); }}\nint main() {{ return g(); }}\n"
        )
    };
    for (tag, a, b) in [("two-values", "7", "50"), ("two-calls", "one()", "two()")] {
        let same = judge(tag, "", (&two(a, b), 7), (&two(a, b), 7));
        assert!(same.accepted(), "{tag}: {same:?}");
        let r = judge(&format!("{tag}-exchanged"), "", (&two(a, b), 7), (&two(b, a), 50));
        assert_eq!((r.verdict.as_str(), r.tier.0), ("not_verified", 0), "{tag}: {r:?}");
        changed(&r, "g()::local(0)");
        changed(&r, "g()::local(1)");
    }
    let equal = two("7", "7");
    let same = judge("two-equal", "", (&equal, 7), (&equal, 7));
    assert!(same.accepted(), "{same:?}");
}

/// A lambda in a type that one image alone has: the user names its closure,
/// so the user has the row, in either direction.
#[test]
fn wp611_a_lambda_in_a_type_in_one_image() {
    let with =
        "int g() { decltype([] { return 7; }) x; return x(); }\nint main() { return g(); }\n";
    let without = "int g() { struct { int operator()() { return 50; } } x; return x(); }\n\
         int main() { return g(); }\n";
    for (tag, pre, post) in
        [("one-sided-lost", (with, 7), (without, 50)), ("one-sided-new", (without, 50), (with, 7))]
    {
        let r = judge(tag, "", pre, post);
        assert_eq!((r.verdict.as_str(), r.tier.0), ("not_verified", 0), "{tag}: {r:?}");
        let row = ("changed".to_owned(), "g()".to_owned());
        assert!(r.findings.contains(&row), "{tag}: {r:?}");
    }
}

/// `S<target::E>::ok` holds in one image alone, and there `go()` makes a
/// local class whose defaulted constructor exists in that image alone.
const ONE_SIDED: &str = "\
namespace target { struct E { }; template<class T> char f(const T&, ...); }
namespace NAME { int f(const target::E&, int); }
struct M {
    int v;
    constexpr M() : v(7) { }
    constexpr M(int x) : v(x) { }
    constexpr M(const M& o) : v(o.v) { }
};
template<class T, bool Y = (sizeof(f(T{}, 0)) COND 1)> struct S {
    static constexpr bool ok = false;
    static constexpr int go() { return 50; }
};
template<class T> struct S<T, true> {
    static constexpr bool ok = true;
    static constexpr int go() { struct L { M m; constexpr L() = default; }; L l; return l.m.v; }
};
template<bool> struct en { }; template<> struct en<true> { using t = int; };
struct Base { virtual int go() { return 1; } virtual ~Base() { } };
";

/// A defaulted body that one image alone has gives no row, and what uses it
/// does (digest §2.2). The body is reached through a standard library
/// template, a virtual call, a conversion in a caller whose text does not
/// change and a constant expression, in either direction.
#[test]
fn wp611_a_body_in_one_image_is_refused_through_its_user() {
    // The program, and the user whose row refuses it.
    let copied = "struct L { using Q = target::E; M m; L() { } L(const L&) = default; }; L l;";
    let programs = [
        (
            "library",
            "std::make_unique<Box<target::E, L>, L &>(L &)::<definition>",
            format!(
                "template<class T, class X> struct Box {{\n    int v;\n    \
                 template<class Q = T, typename en<S<Q>::ok>::t = 0> Box(const X& x) : v(0) \
                 {{ X c(x); v = c.m.v; }}\n    \
                 template<class Q = T, typename en<!S<Q>::ok>::t = 0> Box(const X&) : v(50) {{ }}\n\
                 }};\nint g() {{ {copied} return std::make_unique<Box<target::E, L>>(l)->v; }}"
            ),
        ),
        (
            "virtual",
            "make<target::E>()::<definition>",
            "template<class T, bool Y = S<T>::ok> struct V : Base { int go() override { return 50; } };\n\
             template<class T> struct V<T, true> : Base {\n    \
             int go() override { struct L { M m; L() = default; }; L l; return l.m.v; }\n};\n\
             template<class T> Base& make() { static V<T> v; return v; }\n\
             int g() { return make<target::E>().go(); }"
                .to_owned(),
        ),
        (
            "conversion",
            "g()",
            format!(
                "struct Box {{\n    int v;\n    \
                 template<class X, class Q = typename X::Q, typename en<S<Q>::ok>::t = 0> \
                 Box(const X& x) : v(0) {{ X c(x); v = c.m.v; }}\n    \
                 template<class X, class Q = typename X::Q, typename en<!S<Q>::ok>::t = 0> \
                 Box(const X&) : v(50) {{ }}\n}};\n\
                 int take(Box b) {{ return b.v; }}\nint g() {{ {copied} return take(l); }}"
            ),
        ),
        ("bound", "g()", "int g() { char a[S<target::E>::go()]; return sizeof(a); }".to_owned()),
        (
            "alias",
            "A",
            "using A = char[S<target::E>::go()];\nint g() { return sizeof(A); }".to_owned(),
        ),
    ];
    for (tag, user, uses) in &programs {
        for (side, cond, values) in [("lost", "==", (7, 50)), ("new", "!=", (50, 7))] {
            let [pre, post] = ["old", "target"].map(|name| {
                let head = ONE_SIDED.replace("NAME", name).replace("COND", cond);
                format!("#include <memory>\n{head}{uses}\nint main() {{ return g(); }}\n")
            });
            let rule = "existing target::E\n\
                 existing template <class> char target::f(const type-parameter-0-0 &, ...)\n\
                 relocate old => :: target\n";
            let tag = format!("one-{tag}-{side}");
            let r = judge_at("c++17", &tag, rule, (&pre, values.0), (&post, values.1));
            assert_eq!((r.verdict.as_str(), r.tier.0), ("not_verified", 0), "{tag}: {r:?}");
            assert!(
                r.findings.iter().any(|(kind, name)| {
                    matches!(kind.as_str(), "changed" | "derived_changed") && name == user
                }),
                "{tag}: no row of {user}: {r:?}"
            );
        }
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
    let programs = unnumbered();
    assert_eq!(programs.len(), 13);
    for standard in ["c++20", "c++23"] {
        for (tag, user, row) in &programs {
            let [one, two] = ["1", "2"]
                .map(|n| format!("struct T# {{ using N = M; }};\n{user}\n").replace('#', n));
            let end = "int main() { return u1(); }\n";
            let pre = format!("{HEAD}{one}{BETWEEN}{two}{end}");
            let post = format!("{HEAD}{two}{BETWEEN}{one}{end}");
            let r = judge_at(standard, tag, "", (&pre, 7), (&post, 50));
            assert_eq!((r.verdict.as_str(), r.tier.0), ("not_verified", 0), "{tag}: {r:?}");
            let row = (row.0.to_owned(), row.1.to_owned());
            assert!(r.findings.contains(&row), "{tag}: no row {row:?}: {r:?}");
        }
    }
}

/// A program of [`wp611_a_body_in_an_unnumbered_closure_is_refused`]: its
/// name, its user (`#` is its number) and the row that says so.
type Unnumbered = (&'static str, String, (&'static str, &'static str));

fn unnumbered() -> Vec<Unnumbered> {
    const ASKS: &str = "[] { typename T::N m; return m.v == 7; }()";
    const VALUE: &str = "[](int) { typename T::N m; return m.v; }";
    let concept = |body: &str| {
        format!("template<class T> concept C# = {body};\nint u#() {{ return C#<T#> ? 7 : 50; }}")
    };
    let satisfied = ("derived_indeterminate", "bindings in the satisfaction of C1<T1>");
    let mut out = vec![
        ("concept", concept(ASKS), satisfied),
        (
            "concept-defaulted",
            concept(
                "[] { struct L { typename T::N m; constexpr L() = default; }; \
                 L l; return l.m.v == 7; }()",
            ),
            satisfied,
        ),
        (
            "concept-implicit",
            concept("[] { struct L { typename T::N m; }; L l; return l.m.v == 7; }()"),
            satisfied,
        ),
        ("concept-nested", concept(&format!("requires {{ requires {ASKS}; }}")), satisfied),
        (
            "default-value",
            "template<class T, int I = [] { typename T::N m; return m.v; }()> \
             struct D# { static const int v = I; };\nint u#() { return D#<T#>::v; }"
                .to_owned(),
            ("derived_indeterminate", "bindings in default argument 2 of D1 for <T1>"),
        ),
        (
            "requires-clause",
            format!(
                "template<class T> int w#() requires ({ASKS}) {{ return 7; }}\n\
                 template<class T> int w#() {{ return 50; }}\nint u#() {{ return w#<T#>(); }}"
            ),
            ("indeterminate", "u1()"),
        ),
    ];
    out.extend([
        (
            "default-type",
            format!(
                "template<class T, class F = decltype({VALUE})> \
                 struct D# {{ static int v() {{ return F{{}}(0); }} }};\n\
                 int u#() {{ return D#<T#>::v(); }}"
            ),
            ("indeterminate", "D1"),
        ),
        (
            "default-lambda",
            format!(
                "template<class T, auto F = {VALUE}> \
                 struct D# {{ static int v() {{ return F(0); }} }};\n\
                 int u#() {{ return D#<T#>::v(); }}"
            ),
            ("indeterminate", "u1()"),
        ),
        (
            "alias",
            format!(
                "template<class T> using A# = decltype({VALUE});\n\
                 int u#() {{ return A#<T#>{{}}(0); }}"
            ),
            ("indeterminate", "A1"),
        ),
        (
            "signature",
            format!(
                "template<class T> auto r#() -> decltype({VALUE}) {{ return {{}}; }}\n\
                 int u#() {{ return r#<T#>()(0); }}"
            ),
            ("indeterminate", "template <class> decltype(...) r1()"),
        ),
        (
            "base",
            format!(
                "template<class T> struct D# : decltype({VALUE}) {{ }};\n\
                 int u#() {{ return D#<T#>{{}}(0); }}"
            ),
            ("indeterminate", "D1"),
        ),
        (
            "function-default",
            format!(
                "template<class T, class F = decltype({VALUE})> int w#() {{ return F{{}}(0); }}\n\
                 int u#() {{ return w#<T#>(); }}"
            ),
            ("indeterminate", "template <class, class> int w1()"),
        ),
        (
            "default-defaulted",
            "template<class T, class F = decltype([] { struct L { typename T::N m; L() = default; }; \
             L l; return l.m.v; })> struct D# { static int v() { return F{}(); } };\n\
             int u#() { return D#<T#>::v(); }"
                .to_owned(),
            ("indeterminate", "D1"),
        ),
    ]);
    out
}

#[path = "zz_wp611_places.rs"]
mod zz_wp611_places;

#[path = "zz_wp611_sided.rs"]
mod zz_wp611_sided;
