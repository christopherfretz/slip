//! Every body is in a compared unit (`spec/digest.md` §2.2).
//!
//! The moved function changes what the body of a defaulted member of a
//! local class calls, and nothing else that is written: Clang builds and
//! runs both images, 7 before and 50 after. The member's own unit has the
//! row. Each program has a twin whose moved function is no candidate of any
//! call: the same edit, the same value, and it is accepted.
//!
//! Programs that share a head are in one image pair, each with a row of its
//! own. Forms that C++20 brought run at C++20 and C++23 ([`NEWER`]), older
//! ones at C++23: verify gave the same result for a program at each of
//! C++17, C++20 and C++23 at which it ran.

use std::fs;

use super::{Run, case_scratch::Scratch, common, oracle, path_str, proc, run};

const STANDARD: &str = "c++23";

/// Where a program with a form of C++20 runs.
const NEWER: [&str; 2] = ["c++20", "c++23"];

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
fn image(standard: &str, tag: &str, head: &str, right: bool, uses: &str) -> Run {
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
    judge(standard, &tag, &rule(compared), (&pre, 7), (&post, if right { 7 } else { 50 }))
}

/// Clang builds and runs each image, which returns its value; verify
/// compares them under `rule`.
fn judge(standard: &str, tag: &str, rule: &str, pre: (&str, i32), post: (&str, i32)) -> Run {
    let tag = format!("{tag}-{}", &standard[3..]);
    let work = written(&tag, pre.0, post.0);
    for (side, value) in [("pre", pre.1), ("post", post.1)] {
        if side == "post" && post == pre {
            continue;
        }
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

/// `g()`, which returns the value that all of `values` have, or 1.
fn agree(values: &[String]) -> String {
    format!(
        "int g() {{ int all[] = {{{}}}; for (int one : all) if (one != all[0]) return 1; \
         return all[0]; }}",
        values.join(", ")
    )
}

/// A program of an image pair, and the kind and the name of its row: `$` is
/// the program's number, and `g$()` returns its value.
type Program<'a> = (&'a str, &'a str, &'a str);

/// `programs` in one text, whose `g()` returns the value of each, and their
/// rows.
fn together(programs: &[Program<'_>]) -> (String, Vec<(String, String)>) {
    let (mut text, mut rows) = (String::new(), Vec::new());
    for (n, (program, kind, name)) in programs.iter().enumerate() {
        text += &(program.replace('$', &n.to_string()) + "\n");
        rows.push(((*kind).to_owned(), name.replace('$', &n.to_string())));
    }
    let values: Vec<_> = (0..programs.len()).map(|n| format!("g{n}()")).collect();
    (text + &agree(&values), rows)
}

/// The wrong image is refused, with each of `rows`.
fn refused(r: &Run, rows: &[(String, String)]) {
    assert_eq!((r.verdict.as_str(), r.tier.0), ("not_verified", 0), "{r:?}");
    for row in rows {
        assert!(r.findings.contains(row), "no row {row:?}: {r:?}");
    }
}

/// The wrong image is refused with a row for each program; its twin is
/// accepted, strictly or by outcome.
fn check(standards: &[&str], tag: &str, head: &str, programs: &[Program<'_>]) {
    let (uses, rows) = together(programs);
    for standard in standards {
        refused(&image(standard, tag, head, false, &uses), &rows);
        accepted(tag, &image(standard, tag, head, true, &uses));
    }
}

fn accepted(tag: &str, r: &Run) {
    assert!(r.accepted() || r.tier == (1, 1), "{tag}: the right twin is not accepted: {r:?}");
}

/// A defaulted constructor of a local class in a function, a lambda and a
/// template.
#[test]
fn wp611_defaulted_constructors() {
    const LOCAL: &str = "struct L { M m; L() = default; }; L l; return l.m.v;";
    let programs = [
        ("int g$() { @ }", "g$()::local(0)::L()"),
        ("int g$() { struct L : M { L() = default; }; L l; return l.v; }", "g$()::local(0)::L()"),
        (
            "int g$() { struct O { struct L { M m; L() = default; }; L l; }; O o; return o.l.m.v; }",
            "g$()::local(0)::L::L()",
        ),
        (
            "int g$() { struct O { int h() { @ } }; return O{}.h(); }",
            "g$()::local(0)::h()::local(0)::L()",
        ),
        ("int g$() { return [] { @ }(); }", "g$()::local(0)::operator()() const::local(0)::L()"),
        (
            "int v$ = [] { @ }();\nint g$() { return v$; }",
            "v$::local(0)::operator()() const::local(0)::L()",
        ),
        (
            "int g$() { return [](auto) { @ }(0); }",
            "g$()::local(0)::operator()<int>(int) const::local(0)::L()",
        ),
        (
            "template<class T> int h$(T) { @ }\nint g$() { return h$(0); }",
            "h$<int>(int)::local(0)::L()",
        ),
        (
            "template<class T> int h$() { struct L { T m; L() = default; }; L l; return l.m.v; }\n\
             int g$() { return h$<M>(); }",
            "h$<M>()::local(0)::L()",
        ),
        (
            "template<class T> struct O$ { int h() { @ } };\nint g$() { return O$<int>{}.h(); }",
            "O$<int>::h()::local(0)::L()",
        ),
    ];
    let programs = programs
        .map(|(uses, member)| (uses.replace('@', LOCAL), format!("{member}::<definition>")));
    let programs: Vec<_> =
        programs.iter().map(|(u, n)| (u.as_str(), "derived_changed", n.as_str())).collect();
    check(&[STANDARD], "constructors", MEMBER, &programs);
}

#[test]
fn wp611_defaulted_copies_and_assignments() {
    let programs = [
        (
            "int g$() { struct L { M m; L() { } L(L&) = default; }; L a, b(a); return b.m.v; }",
            "derived_changed",
            "g$()::local(0)::L(L &)::<definition>",
        ),
        (
            "int g$() { struct L { M m; L() { } L(L&&) = default; }; \
             L a, b(static_cast<L&&>(a)); return b.m.v; }",
            "derived_changed",
            "g$()::local(0)::L(L &&)::<definition>",
        ),
        (
            "int g$() { struct L { M m; L& operator=(L&) = default; }; \
             L a, b; b = a; return b.m.v; }",
            "derived_changed",
            "g$()::local(0)::operator=(L &)::<definition>",
        ),
        (
            "int g$() { struct L { M m; L& operator=(L&&) = default; }; \
             L a, b; b = static_cast<L&&>(a); return b.m.v; }",
            "derived_changed",
            "g$()::local(0)::operator=(L &&)::<definition>",
        ),
        (
            "template<class T> int h$(T) { struct L { M m; L() { } L(L&) = default; }; \
             L a, b(a); return b.m.v; }\nint g$() { return h$(0); }",
            "derived_changed",
            "h$<int>(int)::local(0)::L(L &)::<definition>",
        ),
    ];
    check(&[STANDARD], "copies", COPIED, &programs);
}

/// C++20. The front end diagnoses a defaulted comparison of a local class
/// in a function template or a generic lambda, so those have no image.
#[test]
fn wp611_defaulted_comparisons() {
    const CLASS: &str = "struct L { E e; bool operator==(const L&) const = default; };";
    let uses = [
        "int g$() { @ return L{} == L{} ? 7 : 50; }",
        "int g$() { @ return L{} != L{} ? 50 : 7; }",
        "int g$() { return [] { @ return L{} == L{} ? 7 : 50; }(); }",
    ]
    .map(|uses| uses.replace('@', CLASS));
    let own = "g$()::local(0)::operator==(const L &) const::<definition>";
    let lambdas = "g$()::local(0)::operator()() const::local(0)::operator==\
                   (const g$()::local(0)::operator()::L &) const::<definition>";
    let programs = [(&uses[0], own), (&uses[1], own), (&uses[2], lambdas)]
        .map(|(uses, name)| (uses.as_str(), "derived_changed", name));
    check(&NEWER, "comparisons", COMPARED, &programs);
}

/// `<=>` and `==` select the templates until better functions join them. `P`
/// has no `<=>`: a defaulted one asks for its `==`.
const THREE_WAY: &str = "\
using Order = std::strong_ordering;
template<class T> struct A { int v; };
struct E : A<int> { }; struct F : A<int> { }; struct P { int v; };
namespace target {
template<class T> inline Order operator<=>(const A<T>&, const A<T>&) { return Order::equal; }
template<class T> inline bool operator==(const T&, const T&) { return true; }
template<class T> inline bool operator<(const T&, const T&) { return false; }
}
";

/// The three types of `<compare>` that a defaulted `<=>` returns. The header
/// is most of what its pair costs, so one standard has it and one has these.
const ORDERINGS: &str = "\
namespace std {
struct partial_ordering {
    int n;
    friend constexpr bool operator==(partial_ordering a, int) { return a.n == 0; }
    friend constexpr bool operator<(partial_ordering a, int) { return a.n < 0; }
    friend constexpr bool operator>(partial_ordering a, int) { return a.n > 0; }
    friend constexpr bool operator>=(partial_ordering a, int) { return a.n >= 0; }
};
struct weak_ordering {
    int n;
    constexpr operator partial_ordering() const { return {n}; }
    friend constexpr bool operator==(weak_ordering a, int) { return a.n == 0; }
    friend constexpr bool operator<(weak_ordering a, int) { return a.n < 0; }
    friend constexpr bool operator>(weak_ordering a, int) { return a.n > 0; }
    friend constexpr bool operator>=(weak_ordering a, int) { return a.n >= 0; }
};
struct strong_ordering {
    int n;
    static const strong_ordering less, equal, equivalent, greater;
    constexpr operator weak_ordering() const { return {n}; }
    constexpr operator partial_ordering() const { return {n}; }
    friend constexpr bool operator==(strong_ordering a, int) { return a.n == 0; }
    friend constexpr bool operator<(strong_ordering a, int) { return a.n < 0; }
    friend constexpr bool operator>(strong_ordering a, int) { return a.n > 0; }
    friend constexpr bool operator>=(strong_ordering a, int) { return a.n >= 0; }
};
inline constexpr strong_ordering strong_ordering::less{-1}, strong_ordering::equal{0},
    strong_ordering::equivalent{0}, strong_ordering::greater{1};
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
    three_way("c++20", ORDERINGS);
    three_way("c++23", "#include <compare>\n");
}

fn three_way(standard: &str, orderings: &str) {
    let (mut uses, mut members) = (String::new(), Vec::new());
    for (place, holder, class) in THREE_WAY_PLACES {
        for (body, question, operator) in THREE_WAY_USES {
            let n = members.len().to_string();
            let body = body.replace('@', "auto operator<=>(const L&) const = default;");
            let local = format!("struct L {body}; return {question};");
            uses.push_str(&place.replace('$', &n).replace('@', &local));
            uses.push('\n');
            let name = format!("{holder}::local(0)::operator{operator}(const {class} &) const");
            let name = name.replace('$', &n) + "::<definition>";
            members.push(("derived_changed".to_owned(), name));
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
    let pair = |right: bool| {
        let (e, p) = if right { ("F", "F") } else { ("E", "P") };
        let same =
            |t| format!("inline bool operator==(const {t}&, const {t}&) {{ return false; }}");
        let equal = if right { same(e) } else { same(e) + "\n" + &same(p) };
        let [pre, post] = ["old", "target"].map(|name| {
            format!(
                "{orderings}{THREE_WAY}namespace {name} {{\n\
                 inline Order operator<=>(const {e}&, const {e}&) {{ return Order::less; }}\n\
                 {equal}\n}}\nusing namespace target;\n{uses}\nint main() {{ return g(); }}\n"
            )
        });
        let tag = if right { "three-way-right" } else { "three-way" };
        judge(standard, tag, rule, (&pre, 7), (&post, if right { 7 } else { 50 }))
    };
    refused(&pair(false), &members);
    accepted("three-way", &pair(true));
}

/// The default arguments a block-scope function declaration and a
/// constructor deduced through a guide have: the declaring function and the
/// constructor hold them. The twin in a template was refused for a body
/// no unit was recorded to hold.
#[test]
fn wp611_default_arguments() {
    let programs = [
        (
            "int later$(int);\nint g$() { int later$(int = M().v); return later$(); }\n\
             int later$(int x) { return x; }",
            "changed",
            "g$()",
        ),
        (
            "int later$(int);\n\
             template<class T> int h$(T) { int later$(int = M().v); return later$(); }\n\
             int g$() { return h$(0); }\nint later$(int x) { return x; }",
            "derived_changed",
            "h$<int>(int)::<definition>",
        ),
        (
            "struct T$ { };\n\
             template<class T> struct G$ { int v; G$(T, int x = M().v) : v(x) { } };\n\
             int g$() { return G$(T${}).v; }",
            "derived_changed",
            "G$<T$>::G$(T$, int)::<default_argument 1>",
        ),
    ];
    check(&[STANDARD], "default-arguments", MEMBER, &programs);
}

/// `@` is a lambda in a type or a template argument, whose body asks for
/// `M()`, and the user of it. Its closure is a unit of its own (digest §4.3
/// "A local type in an operand"): the row is the closure's, where the operand
/// unit's row alone is evidence of a lookup.
#[test]
fn wp611_a_lambda_in_a_type_has_a_unit() {
    let programs = [
        ("decltype(@) v$;\nint g$() { return v$(); }", "v$"),
        ("int g$() { decltype(@) x; return x(); }", "g$()"),
        ("using A$ = decltype(@);\nint g$() { return A${}(); }", "A$"),
        ("int g$() { using A = decltype(@); return A{}(); }", "g$()"),
        ("struct S$ { decltype(@) x; };\nint g$() { return S${}.x(); }", "S$::x"),
        ("struct S$ { static inline decltype(@) y; };\nint g$() { return S$::y(); }", "S$::y"),
        ("auto r$() -> decltype(@) { return {}; }\nint g$() { return r$()(); }", "r$()"),
        ("template<auto F> int call$() { return F(); }\nint g$() { return call$<@>(); }", "g$()"),
        (
            "template<auto F> struct V$ { static int go() { return F(); } };\n\
             int g$() { return V$<@>::go(); }",
            "g$()",
        ),
        (
            "template<class F> int make$() { return F{}(); }\n\
             int g$() { return make$<decltype(@)>(); }",
            "g$()",
        ),
        (
            "template<class F> struct T$ { static int go() { return F{}(); } };\n\
             int g$() { return T$<decltype(@)>::go(); }",
            "g$()",
        ),
        (
            "template<class F> struct T$ { static int go() { return F{}(); } };\n\
             using A$ = T$<decltype(@)>;\nint g$() { return A$::go(); }",
            "A$",
        ),
    ];
    let programs = programs.map(|(uses, user)| {
        (uses.replace('@', "[] { M m; return m.v; }"), format!("{user}::local(0)"))
    });
    let mut programs: Vec<_> =
        programs.iter().map(|(u, n)| (u.as_str(), "derived_changed", n.as_str())).collect();
    // The lambda holds another: the inner one in a type of the outer's body,
    // in an expression of it, in a capture; a generic lambda; a local class
    // and a static variable in the body; a member of a local class; a method.
    let holders = [
        (
            "int g$() { return decltype([] { return decltype([] { M m; return m.v; }){}(); }){}(); }",
            "g$()::local(0)::operator()() const::local(0)",
        ),
        (
            "int g$() { return decltype([] { return [] { M m; return m.v; }(); }){}(); }",
            "g$()::local(0)",
        ),
        ("int g$() { return decltype([](auto) { M m; return m.v; }){}(0); }", "g$()::local(0)"),
        (
            "int g$() { return decltype([] { struct L { int v = M().v; int h() { return v; } }; \
             return L{}.h(); }){}(); }",
            "g$()::local(0)",
        ),
        (
            "int g$() { return decltype([] { static int v = M().v; return v; }){}(); }",
            "g$()::local(0)",
        ),
        ("int g$() { return decltype([](int v = M().v) { return v; }){}(); }", "g$()::local(0)"),
        (
            "int g$() { struct L { decltype([] { M m; return m.v; }) x; }; return L{}.x(); }",
            "g$()::local(0)::x::local(0)",
        ),
        (
            "struct K$ { int h() { return decltype([] { M m; return m.v; }){}(); } };\n\
             int g$() { return K${}.h(); }",
            "K$::h()::local(0)",
        ),
    ];
    programs.extend(holders.map(|(uses, name)| (uses, "derived_changed", name)));
    check(&NEWER, "in-a-type", MEMBER, &programs);
}

/// `r` has a row on the unit `name`.
fn changed(r: &Run, name: &str) {
    let row = ("derived_changed".to_owned(), name.to_owned());
    assert!(r.findings.contains(&row), "no row {row:?}: {r:?}");
}

/// Known loss: in a type written in a template the closure of the pattern
/// has no number. The instantiation's own lambda has its unit and its row,
/// but the pattern is indeterminate, so the right twin is refused too, as it
/// was before the lambda had a unit.
#[test]
fn wp611_known_loss_a_lambda_in_a_type_in_a_template() {
    let (uses, rows) = together(&[
        (
            "template<class T> int h$() { return decltype([] { M m; return m.v; }){}(); }\n\
             int g$() { return h$<int>(); }",
            "derived_changed",
            "h$<int>()::local(0)",
        ),
        (
            "template<class T> int h$() { return decltype([] { T m; return m.v; }){}(); }\n\
             int g$() { return h$<M>(); }",
            "derived_changed",
            "h$<M>()::local(0)",
        ),
    ]);
    for standard in NEWER {
        refused(&image(standard, "in-a-template", MEMBER, false, &uses), &rows);
        let right = image(standard, "in-a-template", MEMBER, true, &uses);
        let pattern =
            |n: usize| ("indeterminate".to_owned(), format!("template <class> int h{n}()"));
        refused(&right, &[pattern(0), pattern(1)]);
        let kinds = ["indeterminate", "derived_indeterminate"];
        assert!(
            right.findings.iter().all(|(kind, _)| kinds.contains(&kind.as_str())),
            "the twin has a row of a change: {right:?}"
        );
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
    let (uses, rows) = together(&[
        ("int g$() { return C<int, #> ? 7 : 50; }", "changed", "g$()"),
        ("constexpr bool v$ = C<int, #>;\nint g$() { return v$ ? 7 : 50; }", "changed", "v$"),
        (
            "template<class T> int h$() { return call<#>(); }\nint g$() { return h$<int>(); }",
            "derived_changed",
            "h$<int>()::local(0)",
        ),
        (
            "template<class T> int h$() { return C<T, #> ? 7 : 50; }\n\
             int g$() { return h$<int>(); }",
            "derived_changed",
            "h$<int>()::<definition>",
        ),
    ]);
    let uses = uses.replace('#', LAMBDA);
    let [pre, post] = ["a", "b"].map(|name| {
        format!(
            "{HEAD}namespace {name} {{ int f(const a::E&, int); }}\n{uses}\n\
             int main() {{ return g(); }}\n"
        )
    });
    for standard in NEWER {
        refused(&judge(standard, "argument-list", "", (&pre, 50), (&post, 7)), &rows);
        let same = judge(standard, "argument-list-same", "", (&pre, 50), (&pre, 50));
        let unheld = same.causes.iter().any(|(cause, _)| cause.contains("body-unheld"));
        assert!(!unheld, "{same:?}");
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
    judge(standard, &tag, MOVED_RULE, (&pre, values.0), (&post, values.1))
}

/// What a variable without an initialiser is constructed by, where its type
/// depends on a template's parameter: the front end adds the call when it
/// instantiates the definition, and `spec/digest-kinds.md` §11.9 does not
/// write it. The class decides it, and the class has the row: of the
/// constructors' deduction, of a default argument, of a default member
/// initialiser. `$` is the number of the program.
const ADDED: [(&str, &str); 3] = [
    (
        "template<class T> struct M$ {
    int v;
    template<class U = T, typename on<sizeof(f(U{}, 0)) == 1>::type = 0> M$() : v(7) { }
    template<class U = T, typename on<sizeof(f(U{}, 0)) != 1>::type = 0> M$() : v(50) { }
};",
        "bindings in deduction of template <class, typename on<sizeof (f(U{}, 0)) == 1>::type> \
         M$<target::E>::M$()<target::E>",
    ),
    (
        "template<class T> struct M$ { int v; \
         M$(int k = sizeof(f(T{}, 0)) == 1 ? 7 : 50) : v(k) { } };",
        "M$<target::E>::M$(int)::<default_argument 0>",
    ),
    (
        "template<class T> struct M$ { int v = sizeof(f(T{}, 0)) == 1 ? 7 : 50; };",
        "M$<target::E>::v::<default_argument 0>",
    ),
];

/// The variables, and an expression for the value of each.
const VARIABLES: [(&str, &str); 6] = [
    ("template<class T> M$<T> plain$;", "plain$<target::E>.v"),
    (
        "template<class T> struct S$ { static M$<T> out; }; template<class T> M$<T> S$<T>::out;",
        "S$<target::E>::out.v",
    ),
    ("template<class T> struct I$ { static inline M$<T> in; };", "I$<target::E>::in.v"),
    ("template<class T> M$<T> array$[2];", "array$<target::E>[1].v"),
    ("template<class T> thread_local M$<T> each$;", "each$<target::E>.v"),
    ("template<template<class> class C, class T> C<T> named$;", "named$<M$, target::E>.v"),
];

/// Every variable of every class, each with a class of its own.
#[test]
fn wp611_an_initialiser_added_on_use() {
    let mut programs = Vec::new();
    for (class, row) in ADDED {
        for (variable, value) in VARIABLES {
            programs.push((format!("{class}\n{variable}\nint g$() {{ return {value}; }}"), row));
        }
    }
    let programs: Vec<_> =
        programs.iter().map(|(u, row)| (u.as_str(), "derived_changed", *row)).collect();
    let (uses, rows) = together(&programs);
    let on = "template<bool> struct on { }; template<> struct on<true> { using type = int; };";
    let uses = format!("{on}\n{uses}");
    accepted("added", &moved(STANDARD, "added", &uses, "k", (7, 7)));
    refused(&moved(STANDARD, "added", &uses, "f", (7, 50)), &rows);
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
    for (function, after) in [("f", 50), ("k", 7)] {
        lost(&moved(STANDARD, "second-default", uses, function, (7, after)));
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
        format!("int g$() {{ decltype(({{ int k = 3; k; }})) n = {asks}; return n; }}"),
        format!(
            "int g$() {{ decltype(({{ struct L {{ int v = 7; }}; 7; }})) n = {asks}; return n; }}"
        ),
        format!("int g$() {{ return sizeof(({{ int k = 3; k; }})) * 0 + ({asks}); }}"),
        format!("int g$() {{ decltype(({{ 3; }})) n = {asks}; return n; }}"),
    ];
    let programs = forms.each_ref().map(|form| (form.as_str(), "changed", "g$()"));
    let right = |tag: &str, programs| moved(STANDARD, tag, &together(programs).0, "k", (7, 7));
    lost(&right("statement-variable", &programs[..1]));
    lost(&right("statement-type", &programs[1..2]));
    accepted("statement", &right("statement", &programs[2..]));
    let (uses, rows) = together(&programs);
    refused(&moved(STANDARD, "statement", &uses, "f", (7, 50)), &rows);
}

/// A variable with its initialiser in source inside something Kiln
/// instantiates: a member of a partial specialisation written for one implicit
/// specialisation, by itself, in a nested class, or a variable template's
/// partial specialisation; and what uses it. It has no pattern, and its
/// `definition` has the initialiser. The values are clang++ 19's; g++ 14 takes
/// the primary template in all four and gives 1 for each image. `$` is the
/// number of the program.
const SOURCE: [(&str, &str, &str); 4] = [
    (
        "template<> template<class U> struct P$<long>::B<U*, 3> { static constexpr int w = sizeof(U) - 1 + INIT; };",
        "P$<long>::B<char*, 3>::w",
        "P$<long>::B<type-parameter-0-0 *, 3>::w::<definition>",
    ),
    (
        "template<> template<class U> struct P$<long>::B<U*, 3> { struct N { static constexpr int w = sizeof(U) - 1 + INIT; }; };",
        "P$<long>::B<char*, 3>::N::w",
        "P$<long>::B<type-parameter-0-0 *, 3>::N::w::<definition>",
    ),
    (
        "template<> template<class U> struct P$<long>::B<U*, 3> { static inline int w = INIT; };",
        "P$<long>::B<char*, 3>::w",
        "P$<long>::B<type-parameter-0-0 *, 3>::w::<definition>",
    ),
    (
        "template<> template<class U> constexpr int P$<long>::v<U*> = sizeof(U) * 0 + INIT;",
        "P$<long>::v<char*>",
        "P$<long>::v<type-parameter-0-0 *>::<definition>",
    ),
];
const PRIMARY: &str = "\
template<class T> struct P$ {
    template<class U, int n> struct B { static constexpr int w = 1; struct N { static constexpr int w = 1; }; };
    template<class U> static constexpr int v = 1;
};";
const INIT: &str = "(sizeof(f(target::E{}, 0)) == 1 ? 7 : 50)";

/// The right image of `text` with [`INIT`], and the two wrong ones: the
/// move changes the initialiser of a used variable from 7 to 50, and an edit
/// its text alone.
fn initialised(tag: &str, text: &str) -> (Run, [Run; 2]) {
    let edited = "(sizeof(f(target::E{}, 0)) == 1 ? 7 : 9)";
    let run = |of: &str, function: &str, after: (&str, i32)| {
        let [pre, post] = [("old", INIT), ("target", after.0)].map(|(name, init)| {
            let head = MOVED.replace("NAME", name).replace("FUNCTION", function);
            format!("{head}{}\nint main() {{ return g(); }}\n", text.replace("INIT", init))
        });
        judge(STANDARD, &format!("{tag}-{of}"), MOVED_RULE, (&pre, 7), (&post, after.1))
    };
    (run("right", "k", (INIT, 7)), [run("moved", "f", (INIT, 50)), run("edited", "k", (edited, 7))])
}

/// `forms` (the text, the variable, its row) twice each, used and unused.
fn used_and_unused(forms: &[(String, &str, &str)]) -> (String, Vec<(String, String)>) {
    let (mut text, mut values, mut rows) = (String::new(), Vec::new(), Vec::new());
    for (i, (form, variable, row)) in forms.iter().enumerate() {
        for used in [true, false] {
            let n = (2 * i + usize::from(used)).to_string();
            text += &(form.replace('$', &n) + "\n");
            if used {
                values.push(variable.replace('$', &n));
            }
            rows.push(("derived_changed".to_owned(), row.replace('$', &n)));
        }
    }
    (text + &agree(&values), rows)
}

/// Used or not, the right program is verified, and one whose initialiser the
/// move or an edit changes is refused, by the variable's own row. Without a
/// use the edit had no row before this package, and the image was accepted.
#[test]
fn wp611_an_initialiser_in_source_without_a_pattern() {
    let forms = SOURCE.map(|(form, variable, row)| (format!("{PRIMARY}\n{form}"), variable, row));
    let (text, rows) = used_and_unused(&forms);
    let (right, wrong) = initialised("source", &text);
    assert_eq!(right.verdict, "verified", "{right:?}");
    for r in &wrong {
        refused(r, &rows);
    }
}

/// The same of a member of a class specialised in its class, defined outside
/// it (g++ 14 takes no specialisation there). Main verifies no program with
/// one, for the arguments of the specialisation have no account
/// (`spelling/specialisation-arguments`), and neither does this: the right
/// program has that cause alone, and the changed ones have the variable's row.
#[test]
fn wp611_an_initialiser_of_a_member_specialised_in_its_class() {
    let class = "template<class T> struct O$ { \
                 template<class U> struct I; template<> struct I<int> { static int s; }; };\n\
                 int O$<char>::I<int>::s = INIT;";
    let row = "O$<char>::I<int>::s::<definition>";
    let (text, rows) = used_and_unused(&[(class.to_owned(), "O$<char>::I<int>::s", row)]);
    let (right, wrong) = initialised("source-member", &text);
    refused(&right, &[]);
    assert!(
        right.causes.iter().all(|(c, _)| c.contains("spelling/specialisation-arguments")),
        "{right:?}"
    );
    for r in &wrong {
        refused(r, &rows);
    }
}

/// The images of `uses`, whose `f` (`k` in the right twin) moves next to
/// `target::E`. The compilers of these tests have no expansion statements, so none
/// is built here; g++ 16.1 has them. C++26: at C++23 verify says the same.
fn expanded(tag: &str, uses: &str, function: &str) -> Run {
    let [pre, post] = ["old", "target"].map(|name| {
        format!(
            "namespace target {{ struct E {{ }}; \
             template<class T> constexpr char f(const T&, ...) {{ return 0; }} }}\n\
             namespace {name} {{ constexpr int {function}(const target::E&, int) {{ return 0; }} }}\n\
             {}\n",
            uses.replace('#', "sizeof(f(target::E{}, 0))")
        )
    });
    let tag = format!("{tag}-{function}-26");
    compared("c++26", &tag, MOVED_RULE, &written(&tag, &pre, &post))
}

/// An expansion statement over a pack, or over a tuple-like object that is
/// not `constexpr` or is static, has every variable in a statement: the right
/// program is verified, the wrong one has its row.
const EXPANDED: &str = "\
namespace std {
using size_t = decltype(sizeof 0);
template<class T> struct tuple_size;
template<size_t I, class T> struct tuple_element;
}
template<class... T> int h(T... t) {
    int s = 0;
    template for (auto x : {t...}) s += # == 1 ? x : 25;
    return s;
}
int pack() { return h(3, 4); }
struct P { int a, b; template<std::size_t I> constexpr int get() const { return I == 0 ? a : b; } };
template<> struct std::tuple_size<P> { static constexpr std::size_t value = 2; };
template<std::size_t I> struct std::tuple_element<I, P> { using type = int; };
int tuple() {
    P p{3, 4};
    int s = 0;
    template for (auto x : p) s += # == 1 ? x : 25;
    return s;
}
struct Q {
    int a, b;
    template<std::size_t I> constexpr const int& get() const { return I == 0 ? a : b; }
};
template<> struct std::tuple_size<const Q> { static constexpr std::size_t value = 2; };
template<std::size_t I> struct std::tuple_element<I, const Q> { using type = const int; };
int fixed() {
    static constexpr Q q{3, 4};
    int s = 0;
    template for (constexpr auto x : q) s += # == 1 ? x : 25;
    return s;
}
constexpr Q outside{3, 4};
int global() {
    int s = 0;
    template for (constexpr auto x : outside) s += # == 1 ? x : 25;
    return s;
}
";

/// `constexpr` elements of a local `constexpr` tuple-like object, C++26: the
/// front end first binds them by a `static` reference, which such an object
/// does not allow, and the `__u` variables of that attempt were declared by no
/// statement until Kiln WP-5619. Of an object at namespace scope the first
/// attempt is the declaration. g++ 16.1 wants `static` here, and then the
/// program is accepted (`fixed` in [`EXPANDED`]).
const LOCAL_TUPLE: &str = "\
int local() {
    constexpr Q q{3, 4};
    int s = 0;
    template for (constexpr auto x : q) s += # == 1 ? x : 25;
    return s;
}
";

/// An expansion statement over a range has two variables that no statement
/// declares: `__end`, and where the elements are counted one by one the last
/// `__iter`, made only to count. They were bodies in no unit until Kiln
/// WP-5619, so the right program was refused too.
const RANGE: &str = "\
struct A {
    int v[4];
    constexpr const int* begin() const { return v; }
    constexpr const int* end() const { return v + #; }
};
constexpr A a{{7, 43, 0, 0}};
int range() { int s = 0; template for (constexpr int x : a) s += x; return s; }
";

#[test]
fn wp611_expansion_statements() {
    accepted("expansion", &expanded("expansion", EXPANDED, "k"));
    let all = format!("{EXPANDED}{LOCAL_TUPLE}{RANGE}");
    let changed = |user: &str| ("changed".to_owned(), format!("{user}()"));
    let mut rows = ["tuple", "fixed", "global", "local", "range"].map(changed).to_vec();
    let pack = "h<int, int>(int, int)::<definition>";
    rows.push(("derived_changed".to_owned(), pack.to_owned()));
    refused(&expanded("expansion", &all, "f"), &rows);
}

/// Both right images were lost until WP-802: a variable of the expansion was a
/// body in no unit. Kiln WP-5619 keeps the count's loop instead, which is a unit.
#[test]
fn wp611_an_expansion_statement_with_a_variable_in_no_statement() {
    let uses = format!("{EXPANDED}{LOCAL_TUPLE}");
    accepted("expansion-local", &expanded("expansion-local", &uses, "k"));
    accepted("expansion-range", &expanded("expansion-range", RANGE, "k"));
}

/// A `std::meta` function that reads a range by iterating it (C++26): the front
/// end builds a body for its own evaluation, which collects the elements into a
/// `std::vector`, and no declaration has it. Its five variables were bodies in
/// no unit until WP-802; Kiln WP-5619 has the body now, and the range has no
/// cause that the array lacks, which is read by layout. Both images are refused
/// still: `^^` in the type of `std::meta::info` is refused by itself. WP-617 has
/// the evidence of reflection.
#[test]
fn wp611_a_range_that_a_reflection_function_iterates() {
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
    let run = |tag: &str, arg, function| expanded(tag, &library.replace("ARG", arg), function);
    let causes = |r: &Run| -> std::collections::BTreeSet<String> {
        assert_eq!((r.verdict.as_str(), r.tier.0), ("not_verified", 0), "{r:?}");
        r.causes.iter().map(|(cause, _)| cause.clone()).collect()
    };
    let layout = causes(&run("meta-layout", "v", "k"));
    assert!(layout.iter().all(|c| c.contains("CXXReflectExpr")), "{layout:?}");
    let iterated = causes(&run("meta-iterated", "R{}", "k"));
    assert_eq!(iterated, layout);
    let wrong = run("meta-iterated", "R{}", "f");
    causes(&wrong);
    let row = ("derived_changed".to_owned(), "first::<value>".to_owned());
    assert!(wrong.findings.contains(&row), "{wrong:?}");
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
int places() {
    int all[] = {param(), bound(), sizeof(BoundField), bound_type(), width(), aligned(),
                 noexcept(except()) ? 7 : 50, converted(), cased(), chosen(), asserted(),
                 required(), Member{}.x, argument(), n<int>, pointer(), value()};
    for (int one : all) if (one != all[0]) return 1;
    return all[0];
}
";

/// A lambda in the type of an inline variable of a shared header.
const IN_A_HEADER: &str = "\
inline decltype(#) shared;
inline int through() { return shared(0); }
// end of h.h
";

/// The body of a lambda in a constant bound is in no unit, for the array has
/// the bound's value alone. What that body instantiates runs, and is compared:
/// a variable's initialiser that the bound's lambda alone names.
const IN_A_BOUND: &str = "\
int out = 1;
template<class T> struct R { static int x; };
template<class T> int R<T>::x = (out = sizeof(f(T{}, 0)) == 1 ? 7 : 50);
char b[([] { return &R<target::E>::x != nullptr ? 7 : 3; }())];
";

/// Known loss: a lambda that is only called in an unevaluated operand. The
/// value cannot depend on what its body calls, and the image is refused, for
/// the body is compared as any other (`sizeof(#(0))` in an expression always
/// was: its row is on the user).
const UNEVALUATED: &str = "int unevaluated() { decltype(#(0)) x = 7; return x; }\n";

/// Every place in one program, and no unit of it is indeterminate.
#[test]
fn wp611_a_lambda_in_another_place_is_its_users() {
    let values = ["places()", "through()", "out"].map(str::to_owned);
    let uses = format!(
        "{IN_A_HEADER}{IN_A_PLACE}{IN_A_BOUND}{UNEVALUATED}\
         {}\nint also() {{ return unevaluated(); }}",
        agree(&values)
    );
    let mut rows = [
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
    ]
    .map(|user| ("changed".to_owned(), user.to_owned()))
    .to_vec();
    for unit in ["shared::local(0)", "R<target::E>::x::<definition>", "unevaluated()::local(0)"] {
        rows.push(("derived_changed".to_owned(), unit.to_owned()));
    }
    for standard in NEWER {
        let wrong = moved(standard, "in-a-place", &uses, "f", (7, 50));
        refused(&wrong, &rows);
        // At Kiln's pin of WP-802 the check of a concept that calls a lambda
        // given as its argument has no certificate any more.
        let undecided: Vec<_> = wrong
            .findings
            .iter()
            .filter(|(kind, _)| kind.contains("indeterminate"))
            .map(|(_, name)| name.as_str())
            .collect();
        assert_eq!(undecided, ["bindings in the satisfaction of C<int, (lambda){}>"], "{wrong:?}");
        accepted("in-a-place", &moved(standard, "in-a-place", &uses, "k", (7, 7)));
    }
}

/// Known loss: a local class in a lambda in a constant bound or in the
/// argument of an attribute. The front end keeps the value alone, so the
/// closure has no number, and a member that is a unit of its own, supplied
/// implicitly or by `= default`, is keyed under it: indeterminate. The gate
/// does not count the rows.
#[test]
fn wp611_known_loss_a_defaulted_member_in_a_bound() {
    let lambda =
        |member: &str| format!("[] {{ struct L {{ N m; {member} }}; L l; return l.m.v; }}()");
    let (defaulted, implicit) = (lambda("constexpr L() = default;"), lambda(""));
    let programs = [
        (format!("int g$() {{ char b[({defaulted})]; return sizeof(b); }}"), "g$()"),
        (format!("int g$() {{ char b[({implicit})]; return sizeof(b); }}"), "g$()"),
        (
            format!(
                "typedef char K$ __attribute__((vector_size({defaulted} == 7 ? 8 : 64)));\n\
                 int g$() {{ return sizeof(K$) == 8 ? 7 : 50; }}"
            ),
            "K$",
        ),
    ]
    .map(|(uses, user)| (uses, format!("{user}::local(?)::operator()() const::local(0)::L()")));
    let programs: Vec<_> =
        programs.iter().map(|(u, n)| (u.as_str(), "derived_indeterminate", n.as_str())).collect();
    let (uses, rows) = together(&programs);
    let head = "struct N { int v; constexpr N() : v(7) { } };";
    let r = moved(STANDARD, "bound-class", &format!("{head}\n{uses}"), "k", (7, 7));
    refused(&r, &rows);
    for (kind, name) in &r.findings {
        let of_a_member = rows.iter().any(|(_, member)| name.starts_with(member.as_str()));
        assert!(kind == "derived_indeterminate" && of_a_member, "{r:?}");
    }
}

/// A lambda in the lambda of a constant bound is the argument of what the
/// bound instantiates: it has no number, and the variable's units are
/// indeterminate, in the right image too.
#[test]
fn wp611_known_loss_a_lambda_in_the_lambda_of_a_bound() {
    let nested = "int out = 1;\n\
         template<class F> struct R { static int x; };\n\
         template<class F> int R<F>::x = (out = F{}(0));\n\
         char b[([] { auto l = #; return &R<decltype(l)>::x != nullptr ? 7 : 3; }())];\n\
         int g() { return out; }";
    for standard in NEWER {
        for (function, values) in [("f", (7, 50)), ("k", (7, 7))] {
            let r = moved(standard, "bound-nested", nested, function, values);
            assert_eq!(r.verdict, "not_verified", "{r:?}");
            let row = |(kind, name): &(String, String)| {
                kind == "derived_indeterminate" && name.ends_with("::x::<definition>")
            };
            assert!(r.findings.iter().any(row), "{r:?}");
        }
    }
}

/// A directive for the moved namespace inside a lambda in a type. The
/// destination is open in a read-only dependency already, with a better
/// The dependency's `k(char)` is what the lambda finds after the move. In `OPENED` the moved
/// function loses to it, in `BESIDE` a global one does. `#` is the lambda.
const OPENED: &str = "namespace NAME { constexpr int k(int) { return 7; } }\n";
const BESIDE: &str = "\
namespace NAME { inline int other() { return 0; } }
constexpr int k(int) { return 7; }
";

/// The lambda, which finds `k` by a directive.
const ASKS_K: &str = "[] { using namespace NAME; return k('a'); }";

/// What the dependency has: a better `k` in the destination, another function
/// there, or `k` in a namespace that no program names.
#[derive(Clone, Copy)]
enum Theirs {
    Better,
    Other,
    Elsewhere,
}

/// The images of `uses` after `head`.
fn opened(standard: &str, tag: &str, head: &str, uses: &str, theirs: Theirs) -> Run {
    let (space, name, value, end) = match theirs {
        Theirs::Better => ("target", "k", 50, "wrong"),
        Theirs::Other => ("target", "z", 7, "right"),
        Theirs::Elsewhere => ("elsewhere", "k", 7, "control"),
    };
    let [pre, post] = ["old", "target"].map(|moved| {
        let program = format!("{head}{}", uses.replace('#', ASKS_K)).replace("NAME", moved);
        format!(
            "namespace {space} {{ struct Dep {{ int v; }}; \
             constexpr int {name}(char) {{ return 50; }} }}\n// end of dep/dep.h\n\
             {program}\nint main() {{ return g(); }}\n"
        )
    });
    let tag = format!("opened-{tag}-{end}");
    judge(standard, &tag, "relocate old => :: target\n", (&pre, 7), (&post, value))
}

/// A lambda with a directive in a type, `#`, and its row where it calls
/// another function.
const ASKING: [Program<'static>; 7] = [
    ("using L$ = decltype(#);\nint g$() { return L${}(); }", "derived_changed", "L$::local(0)"),
    (
        "struct S$ { decltype(#) m; };\nint g$() { return S$().m(); }",
        "derived_changed",
        "S$::m::local(0)",
    ),
    (
        "struct S$ { decltype(#) m = {}; };\nint g$() { return S$().m(); }",
        "derived_changed",
        "S$::m::local(0)",
    ),
    (
        "template<class F> struct Z$ { int v = F{}(); };\n\
         int g$() { return Z$<decltype(#)>().v; }",
        "derived_changed",
        "g$()::local(0)",
    ),
    (
        "inline decltype(#) r$() { return {}; }\nint g$() { return r$()(); }",
        "derived_changed",
        "r$()::local(0)",
    ),
    (
        "inline void e$() noexcept(decltype(#){}() == 7) { }\n\
         int g$() { return noexcept(e$()) ? 7 : 50; }",
        "derived_changed",
        "e$()::local(0)",
    ),
    // In a requires-expression the user's own stream has the lambda.
    ("int g$() { return requires { requires #() == 7; } ? 7 : 50; }", "changed", "g$()"),
];

/// The first of them with a using-declaration.
const DECLARES: Program<'_> = (
    "using L$ = decltype([] { using NAME::k; return k('a'); });\nint g$() { return L${}(); }",
    "derived_changed",
    "L$::local(0)",
);

#[test]
fn wp611_a_directive_in_a_lambda_in_a_type() {
    for standard in NEWER {
        for (tag, head, programs) in
            [("own", OPENED, &[ASKING[0], DECLARES][..]), ("beside", BESIDE, &ASKING[..])]
        {
            let (uses, rows) = together(programs);
            refused(&opened(standard, tag, head, &uses, Theirs::Better), &rows);
            accepted(tag, &opened(standard, tag, head, &uses, Theirs::Elsewhere));
        }
        let (uses, _) = together(&[DECLARES]);
        accepted("declares", &opened(standard, "declares", OPENED, &uses, Theirs::Other));
    }
}

/// RIGHT PROGRAMS LOST: the dependency opens the destination already, so the
/// directive names another namespace after the move, though the lambda calls
/// the same function. The loss is WP-602's (`spec/verify.md` §8), and WP-613
/// is to cure it.
#[test]
fn wp611_known_loss_a_directive_into_a_namespace_that_a_dependency_opens() {
    for standard in NEWER {
        for (tag, head, programs) in
            [("own", OPENED, &ASKING[..1]), ("beside", BESIDE, &ASKING[..])]
        {
            let (uses, mut rows) = together(programs);
            for (kind, unit) in &mut rows {
                if let Some(user) = unit.strip_suffix("::local(0)") {
                    *unit = format!("{user}::<using_directive 0>");
                    "changed".clone_into(kind);
                }
            }
            refused(&opened(standard, tag, head, &uses, Theirs::Other), &rows);
        }
    }
}

/// Known loss: where the closure has no number its user is indeterminate,
/// so the right twin is refused with the same rows as the wrong image.
#[test]
fn wp611_known_loss_a_directive_in_a_lambda_without_a_number() {
    let (uses, rows) = together(&[
        ("struct D$ : decltype(#) { };\nint g$() { return D${}(); }", "indeterminate", "D$"),
        (
            "template<class T> using L$ = decltype(#);\nint g$() { return L$<int>{}(); }",
            "indeterminate",
            "g$()",
        ),
        (
            "template<class T> requires (#() == 7) int r$(T) { return 7; }\n\
             template<class T> int r$(T) { return 50; }\nint g$() { return r$(0); }",
            "indeterminate",
            "int r$(type-parameter-0-0)",
        ),
    ]);
    for standard in NEWER {
        for theirs in [Theirs::Better, Theirs::Other] {
            let r = opened(standard, "no-number", BESIDE, &uses, theirs);
            refused(&r, &[]);
            for (kind, user) in &rows {
                let row = |(k, name): &(String, String)| k == kind && name.contains(user.as_str());
                assert!(r.findings.iter().any(row), "{user}: {r:?}");
            }
        }
    }
}

/// Two lambdas in one type have a key each, and an exchange of them is
/// seen, also of two that are equal but for what they call.
#[test]
fn wp611_two_lambdas_in_one_type() {
    let two = |pairs: &[[&str; 2]]| {
        let mut text = "int one() { return 7; }\nint two() { return 50; }\n\
             template<class A, class B> struct P { static int go() { return A{}(); } };\n"
            .to_owned();
        for (n, [a, b]) in pairs.iter().enumerate() {
            text.extend([format!(
                "int g{n}() {{ return P<decltype([] {{ return {a}; }}), \
                 decltype([] {{ return {b}; }})>::go(); }}\n"
            )]);
        }
        let values: Vec<_> = (0..pairs.len()).map(|n| format!("g{n}()")).collect();
        text + &agree(&values) + "\nint main() { return g(); }\n"
    };
    let same = two(&[["7", "50"], ["one()", "two()"], ["7", "7"]]);
    let one_way = two(&[["7", "50"], ["one()", "two()"]]);
    let exchanged = two(&[["50", "7"], ["two()", "one()"]]);
    for standard in NEWER {
        let twin = judge(standard, "two-same", "", (&same, 7), (&same, 7));
        assert!(twin.accepted(), "{twin:?}");
        let r = judge(standard, "two-exchanged", "", (&one_way, 7), (&exchanged, 50));
        refused(&r, &[]);
        for unit in ["g0()::local(0)", "g0()::local(1)", "g1()::local(0)", "g1()::local(1)"] {
            changed(&r, unit);
        }
    }
}

/// `main()` of an image pair with changes in both directions: 7 where `lost`
/// return 7 and `new` 50, and 50 the other way round.
fn both_ways(lost: &[String], new: &[String]) -> String {
    let all = |values: &[String], value| {
        values.iter().map(|v| format!("{v} == {value}")).collect::<Vec<_>>().join(" && ")
    };
    format!(
        "int main() {{ return {} && {} ? 7 : {} && {} ? 50 : 1; }}\n",
        all(lost, 7),
        all(new, 50),
        all(lost, 50),
        all(new, 7)
    )
}

/// A lambda in a type that one image alone has: the user names its closure,
/// so the user has the row, in either direction.
#[test]
fn wp611_a_lambda_in_a_type_in_one_image() {
    let with = |n: u32| format!("int g{n}() {{ decltype([] {{ return 7; }}) x; return x(); }}\n");
    let without = |n: u32| {
        format!("int g{n}() {{ struct {{ int operator()() {{ return 50; }} }} x; return x(); }}\n")
    };
    let main = both_ways(&["g0()".to_owned()], &["g1()".to_owned()]);
    let (pre, post) = (with(0) + &without(1) + &main, without(0) + &with(1) + &main);
    let row = |user: &str| ("changed".to_owned(), user.to_owned());
    for standard in NEWER {
        refused(
            &judge(standard, "one-sided", "", (&pre, 7), (&post, 50)),
            &[row("g0()"), row("g1()")],
        );
    }
}

/// `S$<target::E>::ok` holds in one image alone, and there `go()` makes a
/// local class whose defaulted constructor exists in that image alone.
const ONE_SIDED: &str = "\
template<class T, bool Y = (sizeof(f(T{}, 0)) COND 1)> struct S$ {
    static constexpr bool ok = false;
    static constexpr int go() { return 50; }
};
template<class T> struct S$<T, true> {
    static constexpr bool ok = true;
    static constexpr int go() { struct L { M m; constexpr L() = default; }; L l; return l.m.v; }
};
";

/// A defaulted body that one image alone has gives no row, and what uses it
/// does (digest §2.2). The body is reached through a standard library
/// template, a virtual call, a conversion in a caller whose text does not
/// change and a constant expression, in either direction, all in one image
/// pair. `<memory>` would cost more than the ten programs, so the library's
/// template is `std::pair`.
#[test]
fn wp611_a_body_in_one_image_is_refused_through_its_user() {
    const HEAD: &str = "\
#include <utility>
namespace target { struct E { }; template<class T> char f(const T&, ...); }
namespace NAME { int f(const target::E&, int); }
struct M {
    int v;
    constexpr M() : v(7) { }
    constexpr M(int x) : v(x) { }
    constexpr M(const M& o) : v(o.v) { }
};
template<bool> struct en { }; template<> struct en<true> { using t = int; };
struct Base { virtual int go() { return 1; } virtual ~Base() { } };
";
    const COPIED: &str =
        "struct L { using Q = target::E; M m; L() { } L(const L&) = default; }; L l;";
    // The user whose row refuses the program, and the program.
    let programs = [
        (
            "std::pair<Box$<target::E, L>, int>::pair<L &, int, true>(L &, int &&)::<definition>",
            "template<class T, class X> struct Box$ {
    int v;
    template<class Q = T, typename en<S$<Q>::ok>::t = 0> Box$(const X& x) : v(0) { X c(x); v = c.m.v; }
    template<class Q = T, typename en<!S$<Q>::ok>::t = 0> Box$(const X&) : v(50) { }
};
int g$() { @ return std::pair<Box$<target::E, L>, int>(l, 0).first.v; }",
        ),
        (
            "make$<target::E>()::<definition>",
            "template<class T, bool Y = S$<T>::ok> struct V$ : Base { int go() override { return 50; } };
template<class T> struct V$<T, true> : Base {
    int go() override { struct L { M m; L() = default; }; L l; return l.m.v; }
};
template<class T> Base& make$() { static V$<T> v; return v; }
int g$() { return make$<target::E>().go(); }",
        ),
        (
            "g$()",
            "struct Box$ {
    int v;
    template<class X, class Q = typename X::Q, typename en<S$<Q>::ok>::t = 0>
    Box$(const X& x) : v(0) { X c(x); v = c.m.v; }
    template<class X, class Q = typename X::Q, typename en<!S$<Q>::ok>::t = 0>
    Box$(const X&) : v(50) { }
};
int take$(Box$ b) { return b.v; }
int g$() { @ return take$(l); }",
        ),
        ("g$()", "int g$() { char a[S$<target::E>::go()]; return sizeof(a); }"),
        ("A$", "using A$ = char[S$<target::E>::go()];\nint g$() { return sizeof(A$); }"),
    ];
    let (mut text, mut users, mut values) = (HEAD.to_owned(), Vec::new(), [vec![], vec![]]);
    for (side, cond) in ["==", "!="].into_iter().enumerate() {
        for (user, program) in programs {
            let n = users.len().to_string();
            let class = ONE_SIDED.replace("COND", cond);
            let program = format!("{class}{program}\n").replace('@', COPIED);
            text += &program.replace('$', &n);
            users.push(user.replace('$', &n));
            values[side].push(format!("g{n}()"));
        }
    }
    text += &both_ways(&values[0], &values[1]);
    let [pre, post] = ["old", "target"].map(|name| text.replace("NAME", name));
    let rule = "existing target::E\n\
         existing template <class> char target::f(const type-parameter-0-0 &, ...)\n\
         relocate old => :: target\n";
    let r = judge("c++17", "one-image", rule, (&pre, 7), (&post, 50));
    refused(&r, &[]);
    for user in &users {
        assert!(
            r.findings.iter().any(|(kind, name)| {
                matches!(kind.as_str(), "changed" | "derived_changed") && name == user
            }),
            "no row of {user}: {r:?}"
        );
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
    // Every program's user 1 before the function between, and user 2 after.
    let users = |n: u32| -> String {
        let user = |(i, (user, _)): (usize, &Unnumbered)| {
            format!("struct T# {{ using N = M; }};\n{user}\n").replace('#', &format!("{n}_{i}"))
        };
        programs.iter().enumerate().map(user).collect()
    };
    let values: Vec<_> = (0..programs.len()).map(|i| format!("u1_{i}()")).collect();
    let end = format!("{}\nint main() {{ return g(); }}\n", agree(&values));
    let (one, two) = (users(1), users(2));
    let pre = format!("{HEAD}{one}{BETWEEN}{two}{end}");
    let post = format!("{HEAD}{two}{BETWEEN}{one}{end}");
    let rows: Vec<_> = programs
        .iter()
        .enumerate()
        .map(|(i, (_, (kind, name)))| ((*kind).to_owned(), name.replace('#', &format!("1_{i}"))))
        .collect();
    for standard in NEWER {
        refused(&judge(standard, "unnumbered", "", (&pre, 7), (&post, 50)), &rows);
    }
}

/// A program of [`wp611_a_body_in_an_unnumbered_closure_is_refused`]: its
/// user (`#` is its number) and the row that says so.
type Unnumbered = (String, (&'static str, &'static str));

fn unnumbered() -> Vec<Unnumbered> {
    const ASKS: &str = "[] { typename T::N m; return m.v == 7; }()";
    const VALUE: &str = "[](int) { typename T::N m; return m.v; }";
    let concept = |body: &str| {
        format!("template<class T> concept C# = {body};\nint u#() {{ return C#<T#> ? 7 : 50; }}")
    };
    let satisfied = ("derived_indeterminate", "bindings in the satisfaction of C#<T#>");
    let mut out = vec![
        (concept(ASKS), satisfied),
        (
            concept(
                "[] { struct L { typename T::N m; constexpr L() = default; }; \
                 L l; return l.m.v == 7; }()",
            ),
            satisfied,
        ),
        (concept("[] { struct L { typename T::N m; }; L l; return l.m.v == 7; }()"), satisfied),
        (concept(&format!("requires {{ requires {ASKS}; }}")), satisfied),
        (
            "template<class T, int I = [] { typename T::N m; return m.v; }()> \
             struct D# { static const int v = I; };\nint u#() { return D#<T#>::v; }"
                .to_owned(),
            ("derived_indeterminate", "bindings in default argument 2 of D# for <T#>"),
        ),
        (
            format!(
                "template<class T> int w#() requires ({ASKS}) {{ return 7; }}\n\
                 template<class T> int w#() {{ return 50; }}\nint u#() {{ return w#<T#>(); }}"
            ),
            ("indeterminate", "u#()"),
        ),
    ];
    out.extend([
        (
            format!(
                "template<class T, class F = decltype({VALUE})> \
                 struct D# {{ static int v() {{ return F{{}}(0); }} }};\n\
                 int u#() {{ return D#<T#>::v(); }}"
            ),
            ("indeterminate", "D#"),
        ),
        (
            format!(
                "template<class T, auto F = {VALUE}> \
                 struct D# {{ static int v() {{ return F(0); }} }};\n\
                 int u#() {{ return D#<T#>::v(); }}"
            ),
            ("indeterminate", "u#()"),
        ),
        (
            format!(
                "template<class T> using A# = decltype({VALUE});\n\
                 int u#() {{ return A#<T#>{{}}(0); }}"
            ),
            ("indeterminate", "A#"),
        ),
        (
            format!(
                "template<class T> auto r#() -> decltype({VALUE}) {{ return {{}}; }}\n\
                 int u#() {{ return r#<T#>()(0); }}"
            ),
            ("indeterminate", "template <class> decltype(...) r#()"),
        ),
        (
            format!(
                "template<class T> struct D# : decltype({VALUE}) {{ }};\n\
                 int u#() {{ return D#<T#>{{}}(0); }}"
            ),
            ("indeterminate", "D#"),
        ),
        (
            format!(
                "template<class T, class F = decltype({VALUE})> int w#() {{ return F{{}}(0); }}\n\
                 int u#() {{ return w#<T#>(); }}"
            ),
            ("indeterminate", "template <class, class> int w#()"),
        ),
        (
            "template<class T, class F = decltype([] { struct L { typename T::N m; L() = default; }; \
             L l; return l.m.v; })> struct D# { static int v() { return F{}(); } };\n\
             int u#() { return D#<T#>::v(); }"
                .to_owned(),
            ("indeterminate", "D#"),
        ),
    ]);
    out
}
