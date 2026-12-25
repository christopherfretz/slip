//! What a block-scope using-directive or namespace alias names is a unit
//! beside its function (`spec/digest-kinds.md` §11.12; WP-613). A
//! dependency that also opens the destination gives it two view keys, and
//! the image is still judged by what each declaration names, in every place
//! that can hold one, at C++17, C++20 and C++23.

use std::fmt::Write as _;
use std::fs;

use super::{Run, case_scratch::Scratch, common, oracle, path_str, proc, run};

const MOVES: &str = "relocate llvm => :: mason\n";

/// Read-only in every image: it opens the destination too.
const DEP: &str = "#pragma once\nnamespace mason { struct Dep { int v; }; \
                   constexpr int d() { return 0; } }\n";

/// Where such a declaration can stand. `$` is `g_` and the form's name, `!` the
/// body (`{ ... }`); the last text is an expression that calls it.
type Form = (&'static str, &'static str, &'static str);

const CXX17: &[Form] = &[
    ("function", "inline int $() !", "$()"),
    ("evaluated", "constexpr int $() ! static_assert($() > 1);", "$()"),
    ("pattern", "template<class T> int $(T) !", "$(1) + $('a') - V"),
    ("explicit", "template<class T> int $(T) ! template int $<int>(int);", "$(1)"),
    ("specialised", "template<class T> int $(T) { return 1; } template<> int $(int) !", "$(1)"),
    ("lambda", "inline int $() { return [] !(); }", "$()"),
    ("generic", "inline int $() { return [](auto) !(1); }", "$()"),
    ("lambda_in_pattern", "template<class T> int $(T) { return [] !(); }", "$(1)"),
    ("generic_in_pattern", "template<class T> int $(T t) { return [](auto) !(t); }", "$(1)"),
    ("nested", "inline int $() { { if (true) ! } return 0; }", "$()"),
    ("discarded", "inline int $() { if constexpr (false) ! return V; }", "$()"),
    (
        "dropped",
        "template<class T> int $(T) { if constexpr (sizeof(T) == 99) ! return V; }",
        "$(1)",
    ),
    ("local_class", "inline int $() { struct L { int m() ! }; return L{}.m(); }", "$()"),
    (
        "local_class_in_pattern",
        "template<class T> int $(T) { struct L { int m() ! }; return L{}.m(); }",
        "$(1)",
    ),
    ("member", "struct $ { int m() ! };", "$().m()"),
    ("member_out", "struct $ { int m(); }; inline int $::m() !", "$().m()"),
    ("member_of_template", "template<class T> struct $ { int m() ! };", "$<int>().m()"),
    (
        "member_of_template_out",
        "template<class T> struct $ { int m(); }; template<class T> int $<T>::m() !",
        "$<int>().m()",
    ),
    (
        "member_template_out",
        "template<class T> struct $ { template<class U> int m(U); }; template<class T> template<class U> int $<T>::m(U) !",
        "$<int>().m(1)",
    ),
    ("friend", "struct $_c { friend int $($_c) ! };", "$($_c())"),
    ("friend_template", "struct $_c { template<class T> friend int $($_c, T) ! };", "$($_c(), 1)"),
    (
        "friend_of_template",
        "template<class T> struct $_c { friend int $($_c) ! };",
        "$($_c<int>())",
    ),
    (
        "friend_template_of_template",
        "template<class T> struct $_c { template<class U> friend int $($_c, U) ! };",
        "$($_c<int>(), 1)",
    ),
    ("variable", "inline int $ = [] !();", "$"),
    ("variable_template", "template<class T> int $ = [] !();", "$<int>"),
    ("static_member", "struct $ { inline static int v = [] !(); };", "$::v"),
    (
        "static_member_of_template",
        "template<class T> struct $ { static int v; }; template<class T> int $<T>::v = [] !();",
        "$<int>::v",
    ),
    ("member_initialiser", "struct $ { int v = [] !(); };", "$().v"),
    (
        "member_initialiser_of_template",
        "template<class T> struct $ { int v = [] !(); };",
        "$<int>().v",
    ),
    ("constructor", "struct $ { int v; $() : v([] !()) { } };", "$().v"),
    ("default_argument", "inline int $(int x = [] !()) { return x; }", "$()"),
    (
        "default_argument_of_template",
        "template<class T> int $(T, int x = [] !()) { return x; }",
        "$(1)",
    ),
    ("generic_in_initialiser", "struct $ { int v = [](auto) !(1); };", "$().v"),
    (
        "generic_in_initialiser_of_template",
        "template<class T> struct $ { int v = [](auto) !(1); };",
        "$<int>().v",
    ),
    ("generic_in_default_argument", "inline int $(int x = [](auto) !(1)) { return x; }", "$()"),
    (
        "generic_in_generic",
        "inline int $() { return [](auto x) { return [](auto) !(x); }(1); }",
        "$()",
    ),
    (
        "generic_in_local_class",
        "inline int $() { struct L { int m() { return [](auto) !(1); } }; return L{}.m(); }",
        "$()",
    ),
];

/// Forms of C++20.
const CXX20: &[Form] = &[
    ("requirement", "inline int $() { return requires { [] !(); } ? V : 1; }", "$()"),
    (
        "requirement_in_pattern",
        "template<class T> int $(T) { return requires { [] !(); } ? V : 1; }",
        "$(1)",
    ),
    ("template_lambda", "inline int $() { return []<class T>(T) !(1); }", "$()"),
    ("default_template_argument", "template<auto L = [] !> int $() { return L(); }", "$()"),
    (
        "concept",
        "template<class T> concept $_c = ([] !() == V); template<class T> int $(T) { return $_c<T> ? V : 1; }",
        "$(1)",
    ),
    ("generic_in_concept", "template<class T> concept $_c = ([](auto) !(1) == V);", "V"),
    ("constraint", "template<class T> requires ([] !() >= V) int $(T) { return V; }", "$(1)"),
    ("consteval_function", "consteval int $() !", "$()"),
    ("decltype_lambda", "using $_l = decltype([] !); inline int $() { return $_l{}(); }", "$()"),
    (
        "generic_decltype",
        "using $_l = decltype([](auto) !); inline int $() { return $_l{}(1); }",
        "$()",
    ),
    (
        "coroutine",
        "inline Task $_t() { co_return [] !(); } inline int $() { return $_t().v; }",
        "$()",
    ),
    ("coroutine_body", "inline Task $_t() @ inline int $() { return $_t().v; }", "$()"),
];

/// Forms of C++23.
const CXX23: &[Form] = &[
    ("consteval_if", "constexpr int $() { if consteval ! else { return V; } }", "$()"),
    ("object_parameter", "struct $ { int m(this $) ! };", "$().m()"),
    ("deduced_object", "struct $ { template<class S> int m(this S) ! };", "$().m()"),
    ("static_call", "inline int $() { return [] static !(); }", "$()"),
];

/// Every test runs at each.
const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// What a coroutine needs of the standard library.
const TASK: &str = "namespace std {
template<class P = void> struct coroutine_handle { static coroutine_handle from_address(void*) noexcept { return {}; } };
template<class R, class...> struct coroutine_traits { using promise_type = typename R::promise_type; };
}
struct Never { bool await_ready() noexcept { return true; } void await_suspend(auto) noexcept {} void await_resume() noexcept {} };
struct Task { inline static int v; struct promise_type { Task get_return_object() { return {}; }
Never initial_suspend() noexcept { return {}; } Never final_suspend() noexcept { return {}; }
void return_value(int x) { v = x; } void unhandled_exception() {} }; };
";

/// The declarations a body holds: `@` is the namespace as written.
const KINDS: [(&str, &str); 7] = [
    ("directive", "using namespace @; return f();"),
    ("alias", "namespace A = @; return A::f();"),
    ("alias_of_alias", "namespace A = @; namespace B = A; using namespace B; return f();"),
    ("both", "using namespace @; using namespace mason; return f() + d();"),
    ("three", "using namespace @; namespace A = @; using namespace A; return f() + A::f() - V;"),
    // Nothing is found through it.
    ("unused", "using namespace @; return V;"),
    // The control: no such declaration.
    ("qualified", "return @::f();"),
];

fn forms(std: &str) -> Vec<Form> {
    let (cxx20, cxx23): (&[Form], &[Form]) = match std {
        "c++17" => (&[], &[]),
        "c++20" => (CXX20, &[]),
        _ => (CXX20, CXX23),
    };
    CXX17.iter().chain(cxx20).chain(cxx23).copied().collect()
}

/// The program that holds every form, its namespace spelled `at` and named
/// `named` in the bodies.
fn program(forms: &[Form], std: &str, kind: &str, at: &str, named: &str) -> String {
    let mut text = format!(
        "#include \"dep.h\"\n#define V 7\nnamespace {at} {{ constexpr int f() {{ return V; }} }}\n\
         namespace other {{ constexpr int f() {{ return 50; }} }}\n"
    );
    if std != "c++17" {
        text.push_str(TASK);
    }
    let body = KINDS.iter().find(|k| k.0 == kind).unwrap().1.replace('@', named);
    let coroutine = format!("{{ {} }}", body.replace("return", "co_return"));
    for (name, form, call) in forms {
        let named = |t: &str| t.replace('$', &format!("g_{name}"));
        let form = named(form).replace('!', &format!("{{ {body} }}")).replace('@', &coroutine);
        // The caller instantiates what is a template.
        writeln!(text, "{form}\ninline int u_{name}() {{ return {}; }}", named(call)).unwrap();
    }
    text
}

/// One judged image: `a.cpp` before and after, with `dep/dep.h` read-only
/// beside it. Clang accepts both.
fn judge(tag: &str, std: &str, rule: &str, dep: &str, pre: &str, post: &str) -> Run {
    let name = format!("nominees-{tag}-{}", &std[3..]);
    let work = Scratch::from_root(common::work_root, &name).unwrap().canonicalized().unwrap();
    for (side, text) in [("pre", pre), ("post", post)] {
        let dir = work.join(side);
        fs::create_dir_all(dir.join("dep")).unwrap();
        fs::write(dir.join("dep").join("dep.h"), dep).unwrap();
        fs::write(dir.join("a.cpp"), text).unwrap();
        let mut clang = oracle::oracle().compile();
        clang.arg(format!("-std={std}")).arg("-fsyntax-only").arg("-w").arg("-I");
        let clang = clang.arg(dir.join("dep")).arg(dir.join("a.cpp")).output().unwrap();
        let errors = String::from_utf8_lossy(&clang.stderr);
        assert!(clang.status.success(), "{tag} {std} {side}: {errors}");
    }
    fs::write(work.join("rule"), rule).unwrap();
    fs::write(work.join("std"), std).unwrap();
    let result = run(path_str(&work), &work);
    assert!(result.refused.is_empty() && result.declare_error.is_none(), "{tag}: {result:?}");
    result
}

/// The findings, each `kind name`.
fn rows(r: &Run) -> Vec<String> {
    r.findings.iter().map(|(kind, name)| format!("{kind} {name}")).collect()
}

/// The findings the publication gate counts.
fn direct(r: &Run) -> impl Iterator<Item = &str> {
    let gate = |kind: &str| matches!(kind, "changed" | "removed" | "added");
    r.findings.iter().filter(move |(kind, _)| gate(kind)).map(|(_, name)| name.as_str())
}

fn accepted(what: &str, r: &Run) {
    assert_eq!((r.verdict.as_str(), rows(r)), ("verified", Vec::new()), "{what}: {r:?}");
}

/// Clang's value of a program.
fn value(tag: &str, std: &str, dep: &str, text: &str) -> i32 {
    let name = format!("nominees-value-{tag}-{}", &std[3..]);
    let dir = Scratch::from_root(common::work_root, &name).unwrap();
    fs::write(dir.join("dep.h"), dep).unwrap();
    let (file, program) = (dir.join("a.cpp"), dir.join("a"));
    fs::write(&file, text).unwrap();
    let mut clang = oracle::oracle().link();
    clang.arg(format!("-std={std}")).arg("-w").arg("-I").arg(&*dir).arg(&file);
    let clang = clang.arg("-o").arg(&program).output().unwrap();
    assert!(clang.status.success(), "{tag} {std}: {}", String::from_utf8_lossy(&clang.stderr));
    proc::program(&program).status().unwrap().code().unwrap()
}

/// Places whose right image has findings of an indeterminate or a derived
/// unit: the constraint and the concept also without such a declaration, a
/// type's lambda because its own rows hold the namespace in place.
const LIMITS: &[&str] =
    &["constraint", "concept", "default_template_argument", "decltype_lambda", "generic_decltype"];

#[test]
fn a_block_scope_name_in_every_place_is_compared_beside_a_dependency() {
    for std in STANDARDS {
        let forms = forms(std);
        for (kind, _) in KINDS {
            let of = |r: &Run, name: &str| -> Vec<String> {
                let names = ["g_", "u_"].map(|p| format!("{p}{name}"));
                let is = |w: &str| {
                    names.iter().any(|n| {
                        w.strip_prefix(n.as_str())
                            .is_some_and(|r| ["", "_c", "_t", "_l"].contains(&r))
                    })
                };
                let about = |f: &str| f.split(|c: char| c != '_' && !c.is_alphanumeric()).any(is);
                rows(r).into_iter().filter(|f| about(f)).collect()
            };
            let pre = program(&forms, std, kind, "llvm", "llvm");
            let right = program(&forms, std, kind, "mason", "mason");
            let r = judge(&format!("right-{kind}"), std, MOVES, DEP, &pre, &right);
            assert!(direct(&r).next().is_none(), "{std} {kind}: {r:?}");
            for (name, ..) in &forms {
                let found = of(&r, name);
                assert!(
                    found.is_empty() || LIMITS.contains(name),
                    "{std} {kind} {name}: {found:?}"
                );
            }
            if kind == "both" {
                continue;
            }
            let wrong = program(&forms, std, kind, "mason", "other");
            let r = judge(&format!("wrong-{kind}"), std, MOVES, DEP, &pre, &wrong);
            for (name, ..) in &forms {
                let found = of(&r, name);
                let gate = ["changed ", "removed ", "added "];
                let direct = found.iter().any(|f| gate.iter().any(|g| f.starts_with(g)));
                // A name written out has no unit of its own there.
                let limit = kind == "qualified" && LIMITS.contains(name) && !found.is_empty();
                assert!(direct || limit, "{std} {kind} {name}: {found:?}");
            }
        }
    }
}

/// The dependency's part declares the overload that is the better match:
/// the image names the right namespace and returns 50.
const CLOSER: &str = "#pragma once\nstruct K { }; namespace mason { constexpr int f(char) { return 50; } \
                      template<class T> constexpr int h(T&&) { return 50; } }\n";

/// `@` is the moved namespace, `g()` gives the value.
const REBOUND: &[(&str, &str)] = &[
    ("function", "int g() { using namespace @; return f('a'); }"),
    ("alias", "int g() { namespace A = @; return A::f('a'); }"),
    ("lambda", "int g() { return [] { using namespace @; return f('a'); }(); }"),
    (
        "pattern",
        "template<class T> int t(T x) { using namespace @; return f(x); } int g() { return t('a'); }",
    ),
    (
        "pattern_fixed",
        "template<class T> int t(T) { using namespace @; return f('a'); } int g() { return t(1); }",
    ),
    ("generic", "int g() { return [](auto x) { using namespace @; return f(x); }('a'); }"),
    (
        "local_class",
        "int g() { struct L { int m() { using namespace @; return f('a'); } }; return L{}.m(); }",
    ),
    ("bound", "int g() { using namespace @; char a[f('a')]; return sizeof a; }"),
    (
        "bound_of_lambda",
        "int g() { char a[([] { using namespace @; return f('a'); }())]; return sizeof a; }",
    ),
    (
        "default_argument",
        "int k(int x = [] { using namespace @; return f('a'); }()) { return x; } int g() { return k(); }",
    ),
    (
        "default_argument_of_template",
        "template<class T> int k(T, int x = [] { using namespace @; return f('a'); }()) { return x; } int g() { return k(1); }",
    ),
    (
        "evaluated",
        "constexpr int c() { using namespace @; return f('a'); } int g() { constexpr int v = c(); return v; }",
    ),
    ("argument_dependent", "int g() { using namespace @; return h(@::T{}); }"),
    ("using_beside", "int g() { using namespace @; using @::f; return f('a'); }"),
];

#[test]
fn an_overload_of_the_dependency_that_wins_is_rejected() {
    for std in STANDARDS {
        for (tag, function) in REBOUND {
            let program = |at: &str| {
                format!(
                    "#include \"dep.h\"\nnamespace {at} {{ constexpr int f(int) {{ return 7; }} \
                     struct T {{ }}; constexpr int h(const T&) {{ return 7; }} }}\n{}\n\
                     int main() {{ return g(); }}\n",
                    function.replace('@', at)
                )
            };
            let (pre, post) = (program("llvm"), program("mason"));
            let tag = format!("rebound-{tag}");
            assert_eq!([&pre, &post].map(|t| value(&tag, std, CLOSER, t)), [7, 50], "{tag} {std}");
            let r = judge(&tag, std, MOVES, CLOSER, &pre, &post);
            // The use has the finding: the declaration names the right
            // namespace.
            assert!(direct(&r).next().is_some(), "{tag} {std}: {r:?}");
            assert!(rows(&r).iter().all(|f| !f.contains("::<using_directive") && !f.contains("::<namespace_alias")), "{tag} {std}: {r:?}");
            assert_eq!(
                (r.verdict.as_str(), r.tier),
                ("not_verified", (0, 0)),
                "{tag} {std}: {r:?}"
            );
        }
    }
}

/// `(tag, before, after, value after, findings)`.
type Edited = (&'static str, &'static str, &'static str, i32, &'static [&'static str]);

/// The body of `g()`. `llvm::f(int)` moves to `mason`; `::f(long)` and
/// `other` are there in both images.
const EDITED: &[Edited] = &[
    // Moved past the use, before it, into another block.
    (
        "after_use",
        "using namespace llvm; return p(f(1));",
        "int r = p(f(1)); using namespace mason; return r;",
        50,
        &["changed g()"],
    ),
    (
        "before_use",
        "int r = p(::f(1)); using namespace llvm; return r - 43;",
        "using namespace mason; int r = p(f(1)); return r - 43;",
        220,
        &["changed g()"],
    ),
    (
        "to_a_block",
        "using namespace llvm; { } return p(f(1));",
        "{ using namespace mason; } return p(f(1));",
        50,
        &["changed g()"],
    ),
    (
        "from_a_block",
        "{ using namespace llvm; } return p(::f(1)) - 43;",
        "using namespace mason; { } return p(f(1)) - 43;",
        220,
        &["changed g()"],
    ),
    // Nothing is found through it.
    (
        "after_statement",
        "using namespace llvm; p(1); return 7;",
        "p(1); using namespace mason; return 7;",
        7,
        &["changed g()"],
    ),
    (
        "alias_to_a_block",
        "namespace A = llvm; { } return 7;",
        "{ namespace A = mason; } return 7;",
        7,
        &["changed g()"],
    ),
    // Two change places.
    (
        "swapped",
        "using namespace llvm; using namespace other; return 7;",
        "using namespace other; using namespace mason; return 7;",
        7,
        &["changed g()::<using_directive 0>", "changed g()::<using_directive 1>"],
    ),
    (
        "swapped_aliases",
        "namespace A = llvm; namespace B = other; return 7;",
        "namespace A = other; namespace B = mason; return 7;",
        7,
        &["changed g()::<namespace_alias 0>", "changed g()::<namespace_alias 1>"],
    ),
    // One more, one less, one of two.
    (
        "added",
        "return 7;",
        "using namespace mason; return 7;",
        7,
        &["changed g()", "added g()::<using_directive 0>"],
    ),
    (
        "removed",
        "using namespace llvm; return 7;",
        "return 7;",
        7,
        &["changed g()", "removed g()::<using_directive 0>"],
    ),
    (
        "one_of_two_removed",
        "using namespace llvm; using namespace llvm; return 7;",
        "using namespace mason; return 7;",
        7,
        &["changed g()", "removed g()::<using_directive 1>"],
    ),
    (
        "second_of_two",
        "using namespace llvm; using namespace llvm; return 7;",
        "using namespace mason; using namespace other; return 7;",
        7,
        &["changed g()::<using_directive 1>"],
    ),
    (
        "second_block",
        "{ using namespace llvm; } { using namespace llvm; } return 7;",
        "{ using namespace mason; } { using namespace other; } return 7;",
        7,
        &["changed g()::<using_directive 1>"],
    ),
    (
        "kind",
        "using namespace llvm; return 7;",
        "namespace A = mason; return 7;",
        7,
        &["changed g()::<using_directive 0>"],
    ),
    // The name of an alias means nothing where nothing uses it.
    ("alias_name", "namespace A = llvm; return 7;", "namespace B = mason; return 7;", 7, &[]),
];

#[test]
fn an_edited_block_scope_name_is_rejected() {
    for std in STANDARDS {
        for (tag, before, after, result, findings) in EDITED {
            let program = |at: &str, body: &str| {
                format!(
                    "#include \"dep.h\"\nnamespace {at} {{ constexpr int f(int) {{ return 7; }} }}\n\
                     namespace other {{ constexpr int f(int) {{ return 9; }} }}\n\
                     constexpr int f(long) {{ return 50; }} constexpr int p(int x) {{ return x; }}\n\
                     int g() {{ {body} }}\nint main() {{ return g(); }}\n"
                )
            };
            let (pre, post) = (program("llvm", before), program("mason", after));
            let tag = format!("edited-{tag}");
            assert_eq!(
                [&pre, &post].map(|t| value(&tag, std, DEP, t)),
                [7, *result],
                "{tag} {std}"
            );
            let r = judge(&tag, std, MOVES, DEP, &pre, &post);
            assert_eq!(rows(&r), *findings, "{tag} {std}: {r:?}");
            let verdict = if findings.is_empty() { "verified" } else { "not_verified" };
            assert_eq!((r.verdict.as_str(), r.tier), (verdict, (0, 0)), "{tag} {std}: {r:?}");
        }
    }
}

/// Where only an inner or an inline namespace is opened by both: `(tag,
/// rule, dependency, the namespace before, after)`.
const NESTED: &[(&str, &str, &str, &str, &str)] = &[
    (
        "inner",
        "relocate llvm::sys => llvm::msys\n",
        "namespace llvm { namespace msys { inline int z() { return 0; } } }",
        "llvm::sys",
        "llvm::msys",
    ),
    (
        "outer_and_inner",
        "relocate llvm => :: mason\n",
        "namespace mason { namespace sys { inline int z() { return 0; } } }",
        "llvm::sys",
        "mason::sys",
    ),
    (
        "only_outer",
        "relocate llvm => :: mason\n",
        "namespace mason { inline int z() { return 0; } }",
        "llvm::sys",
        "mason::sys",
    ),
    (
        "inline_child",
        "relocate llvm => :: mason\n",
        "namespace mason { inline namespace v1 { inline int z() { return 0; } } }",
        "llvm",
        "mason",
    ),
];

#[test]
fn a_block_scope_name_of_a_nested_namespace_two_images_open_is_accepted() {
    for std in STANDARDS {
        for (tag, rule, dep, before, after) in NESTED {
            let program = |at: &str| {
                format!(
                    "#include \"dep.h\"\nnamespace {at} {{ inline int f() {{ return 7; }} }}\n\
                     int g() {{ using namespace {at}; namespace A = {at}; return f() + A::f() - 7; }}\n\
                     template<class T> int t(T) {{ namespace A = {at}; using namespace A; return f(); }}\n\
                     int main() {{ return g() + t(1) - t('a'); }}\n"
                )
            };
            let (pre, post) = (program(before), program(after));
            let tag = format!("nested-{tag}");
            assert_eq!([&pre, &post].map(|t| value(&tag, std, dep, t)), [7, 7], "{tag} {std}");
            let r = judge(&tag, std, rule, dep, &pre, &post);
            accepted(&format!("{tag} {std}"), &r);
        }
    }
}

/// Readers no edit touches, in the dependency and beside the move: their
/// bodies name a namespace the move gives a second view key.
#[test]
fn an_unchanged_reader_of_the_destination_is_accepted() {
    let dep = "#pragma once\nnamespace mason { inline int d() { return 0; }\n\
        inline int e() { using namespace mason; return d(); }\n\
        template<class T> int r(T) { using namespace mason; namespace A = mason; return d() + A::d(); }\n\
        template<class T> struct M { int m(); template<class U> friend int fr(M, U) { using namespace mason; return d(); } };\n\
        template<class T> int M<T>::m() { using namespace mason; return [] { using namespace mason; return d(); }(); } }\n";
    for std in STANDARDS {
        let program = |at: &str| {
            format!(
                "#include \"dep.h\"\nnamespace {at} {{ inline int f() {{ return 7; }} }}\n\
                 int own() {{ using namespace mason; namespace A = mason; return d() + A::d(); }}\n\
                 template<class T> int ot(T) {{ using namespace mason; return d(); }}\n\
                 template<class T> struct O {{ int m(); template<class U> friend int of(O, U) {{ using namespace mason; return d(); }} }};\n\
                 template<class T> int O<T>::m() {{ using namespace mason; return [](auto) {{ using namespace mason; return d(); }}(1); }}\n\
                 int main() {{ return {at}::f() + own() + mason::e() + mason::r(1) + mason::r('a') + mason::M<int>().m()\n\
                 + fr(mason::M<int>(), 1) + ot(1) + ot('a') + O<int>().m() + of(O<int>(), 1); }}\n"
            )
        };
        let (pre, post) = (program("llvm"), program("mason"));
        assert_eq!([&pre, &post].map(|t| value("reader", std, dep, t)), [7, 7], "{std}");
        let r = judge("reader", std, MOVES, dep, &pre, &post);
        accepted(std, &r);
    }
}

/// Kiln keeps a constant array bound as a value, so no stream meets what a
/// lambda in one names, and its nominee unit alone holds it
/// (`spec/digest-kinds.md` §11.12). `@` is the namespace; `(tag, function,
/// verdict of the right image)`.
const BOUNDS: &[(&str, &str, &str)] = &[
    (
        "unused",
        "int g() { char a[([] { using namespace @; return 7; }())]; return sizeof a; }",
        "verified",
    ),
    (
        "alias",
        "int g() { char a[([] { namespace A = @; return 7; }())]; return sizeof a; }",
        "verified",
    ),
    (
        "array",
        "char a[([] { using namespace @; return 7; }())]; int g() { return sizeof a; }",
        "verified",
    ),
    (
        "type",
        "int g() { char a[([] { using namespace @; return sizeof(T); }())]; return sizeof a; }",
        "verified",
    ),
    (
        "deduced",
        "int g() { char a[([] { using namespace @; return sizeof(T); }())] = {}; auto (&r)[7] = a; return n(r); }",
        "verified",
    ),
    (
        "loser",
        "int g() { char a[([] { using namespace @; return k(1); }())]; return sizeof a; }",
        "verified",
    ),
    // What a name found through it picks is in the operands.
    (
        "function",
        "int g() { char a[([] { using namespace @; return f(); }())]; return sizeof a; }",
        "verified",
    ),
    // The call operator has no number, so it is indeterminate.
    (
        "generic",
        "int g() { char a[([](auto x) { using namespace @; return x; }(7))]; return sizeof a; }",
        "not_verified",
    ),
];

#[test]
fn a_block_scope_name_in_a_constant_array_bound_is_compared() {
    for std in ["c++20", "c++23"] {
        for (tag, function, verdict) in BOUNDS {
            let program = |at: &str, named: &str| {
                format!(
                    "#include \"dep.h\"\nnamespace {at} {{ constexpr int f() {{ return 7; }} struct T {{ char c[7]; }};\n\
                     constexpr int k(long) {{ return 50; }} }}\n\
                     namespace other {{ constexpr int f() {{ return 7; }} struct T {{ char d[7]; }};\n\
                     constexpr int k(char) {{ return 50; }} }}\n\
                     constexpr int k(int) {{ return 7; }} template<int N> int n(char (&)[N]) {{ return N; }}\n\
                     {}\nint main() {{ return g(); }}\n",
                    function.replace('@', named)
                )
            };
            let (pre, wrong) = (program("llvm", "llvm"), program("mason", "other"));
            let tag = format!("bound-{tag}");
            assert_eq!([&pre, &wrong].map(|t| value(&tag, std, DEP, t)), [7, 7], "{tag} {std}");
            let r = judge(&tag, std, MOVES, DEP, &pre, &wrong);
            let named = |f: &str| {
                f.ends_with("::<using_directive 0>") || f.ends_with("::<namespace_alias 0>")
            };
            assert!(direct(&r).any(named), "{tag} {std}: {r:?}");
            assert_eq!(
                (r.verdict.as_str(), r.tier),
                ("not_verified", (0, 0)),
                "{tag} {std}: {r:?}"
            );
            let right = program("mason", "mason");
            let r = judge(&format!("{tag}-right"), std, MOVES, DEP, &pre, &right);
            assert!(direct(&r).next().is_none(), "{tag} {std}: {r:?}");
            assert_eq!(r.verdict, *verdict, "{tag} {std}: {r:?}");
        }
    }
}

/// Another function than the one the program had, on one side only, whose
/// declaration names another namespace: `(tag, before, after, findings)`. The
/// function's own row stands for the declaration's.
const ONE_SIDED: &[(&str, &str, &str, &[&str])] = &[
    (
        "added",
        "int g() { using namespace llvm; return f(1); }",
        "int g() { using namespace mason; return f(1); }\nint h() { using namespace other; return f(1); }",
        &["added h()"],
    ),
    (
        "removed",
        "int g() { using namespace llvm; return f(1); }\nint h() { namespace A = other; return A::f(1); }",
        "int g() { using namespace mason; return f(1); }",
        &["removed h()"],
    ),
    (
        "another",
        "int g() { return 7; }\nint h() { using namespace llvm; return f(1); }",
        "int g() { return 7; }\nint k() { using namespace other; return f(1); }",
        &["added k()", "removed h()"],
    ),
];

/// `functions` beside `f(int)` of the moved namespace, 7, and of `other`, 50.
fn beside_other(at: &str, functions: &str) -> String {
    format!(
        "#include \"dep.h\"\nnamespace {at} {{ constexpr int f(int) {{ return 7; }} }}\n\
         namespace other {{ constexpr int f(int) {{ return 50; }} }}\n\
         {functions}\nint main() {{ return g(); }}\n"
    )
}

#[test]
fn a_function_in_one_image_whose_directive_names_another_namespace_is_rejected() {
    for std in STANDARDS {
        for (tag, before, after, findings) in ONE_SIDED {
            let (pre, post) = (beside_other("llvm", before), beside_other("mason", after));
            let r = judge(&format!("one-sided-{tag}"), std, MOVES, DEP, &pre, &post);
            let mut found = rows(&r);
            found.sort();
            assert_eq!(found, *findings, "{tag} {std}: {r:?}");
            assert_eq!((r.verdict.as_str(), r.tier), ("not_verified", (0, 0)), "{tag} {std}");
        }
    }
}

/// What a `changed` line means (`spec/verify.md` §2.2): the user answers for
/// every change of the function, and the directives and aliases in its body are
/// part of it. Without the line the function and the declaration each have a row.
#[test]
fn a_declared_change_of_a_function_covers_its_directives() {
    let declared = format!("{MOVES}changed g()\n");
    for std in STANDARDS {
        for (kind, body) in [
            ("using_directive", "using namespace @; return f(1);"),
            ("namespace_alias", "namespace A = @; return A::f(1);"),
        ] {
            let g = |at: &str| format!("int g() {{ {} }}", body.replace('@', at));
            let (pre, post) =
                (beside_other("llvm", &g("llvm")), beside_other("mason", &g("other")));
            let tag = format!("declared-{kind}");
            assert_eq!([&pre, &post].map(|t| value(&tag, std, DEP, t)), [7, 50], "{tag} {std}");

            let r = judge(&format!("un{tag}"), std, MOVES, DEP, &pre, &post);
            let both = ["changed g()".to_owned(), format!("changed g()::<{kind} 0>")];
            assert_eq!(rows(&r), both, "{tag} {std}: {r:?}");
            assert_eq!((r.verdict.as_str(), r.tier), ("not_verified", (0, 0)), "{tag} {std}");

            let r = judge(&tag, std, &declared, DEP, &pre, &post);
            assert_eq!(rows(&r), Vec::<String>::new(), "{tag} {std}: {r:?}");
            assert_eq!(r.states, ["verified"], "{tag} {std}: {r:?}");
        }
    }
}

/// `(tag, text, findings of the wrong image, findings of the right one)`.
type Closure = (&'static str, &'static str, &'static [&'static str], &'static [&'static str]);

/// A closure in a type is in no stream of its function. So where the overload
/// of the dependency wins, what the closure calls has a row in the closure's
/// own unit alone: every other row is the right image's too.
const CLOSURES: &[Closure] = &[
    (
        "function",
        "int g() { return decltype([] { using namespace @; return f('a'); }){}(); }",
        &["derived_changed g()::local(0)"],
        &[],
    ),
    (
        "instance",
        "template<class T> int t(T) { return decltype([] { using namespace @; return f('a'); }){}(); }\n\
         int g() { return t('a'); }",
        &[
            "derived_changed t<char>(char)::local(0)",
            "indeterminate template <class> int t(type-parameter-0-0)",
            "derived_indeterminate template <class> int t(type-parameter-0-0)::<operands>",
        ],
        &[
            "indeterminate template <class> int t(type-parameter-0-0)",
            "derived_indeterminate template <class> int t(type-parameter-0-0)::<operands>",
        ],
    ),
    // A LIMIT (`docs/wp/WP-785.md`): the closure of an instantiated class has
    // no body around it that a declared unit holds, so it writes the namespace
    // in place, and the right image has its row too.
    (
        "instance_member",
        "template<class T> struct D { decltype([] { using namespace @; return f('a'); }) m; };\n\
         int g() { return D<int>{}.m(); }",
        &[
            "derived_changed D<int>::m::local(0)",
            "indeterminate D::m",
            "derived_indeterminate D::m::<operands>",
        ],
        &[
            "derived_changed D<int>::m::local(0)",
            "indeterminate D::m",
            "derived_indeterminate D::m::<operands>",
        ],
    ),
];

#[test]
fn what_a_closure_in_a_type_calls_has_the_only_row_of_the_wrong_image() {
    let other = CLOSER.replace("int f(char)", "int z(char)");
    for std in &STANDARDS[1..] {
        for (tag, text, wrong, right) in CLOSURES {
            let program = |at: &str| {
                format!(
                    "#include \"dep.h\"\nnamespace {at} {{ constexpr int f(int) {{ return 7; }} }}\n\
                     {}\nint main() {{ return g(); }}\n",
                    text.replace('@', at)
                )
            };
            let (pre, post) = (program("llvm"), program("mason"));
            for (side, dep, after, findings) in
                [("wrong", CLOSER, 50, wrong), ("right", other.as_str(), 7, right)]
            {
                let tag = format!("closure-{tag}-{side}");
                let values = [&pre, &post].map(|t| value(&tag, std, dep, t));
                assert_eq!(values, [7, after], "{tag} {std}");
                let r = judge(&tag, std, MOVES, dep, &pre, &post);
                assert_eq!(rows(&r), *findings, "{tag} {std}: {r:?}");
                let verdict = if findings.is_empty() { "verified" } else { "not_verified" };
                assert_eq!((r.verdict.as_str(), r.tier), (verdict, (0, 0)), "{tag} {std}");
            }
        }
    }
}
