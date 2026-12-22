//! What a block-scope using-directive or namespace alias names is a unit
//! beside its function (`spec/digest-kinds.md` §11.12; WP-613). A
//! dependency that also opens the destination gives it two view keys, and
//! the image is still judged by what each declaration names, in every place
//! that can hold one, at C++17 and at C++23.

use std::fmt::Write as _;
use std::fs;

use super::{Run, case_scratch::Scratch, common, oracle, path_str, proc, run};

const MOVES: &str = "relocate llvm => mason\n";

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
    ("dropped", "template<class T> int $(T) { if constexpr (sizeof(T) == 99) ! return V; }", "$(1)"),
    ("local_class", "inline int $() { struct L { int m() ! }; return L{}.m(); }", "$()"),
    ("local_class_in_pattern", "template<class T> int $(T) { struct L { int m() ! }; return L{}.m(); }", "$(1)"),
    ("member", "struct $ { int m() ! };", "$().m()"),
    ("member_out", "struct $ { int m(); }; inline int $::m() !", "$().m()"),
    ("member_of_template", "template<class T> struct $ { int m() ! };", "$<int>().m()"),
    ("member_of_template_out", "template<class T> struct $ { int m(); }; template<class T> int $<T>::m() !", "$<int>().m()"),
    ("member_template_out", "template<class T> struct $ { template<class U> int m(U); }; template<class T> template<class U> int $<T>::m(U) !", "$<int>().m(1)"),
    ("friend", "struct $_c { friend int $($_c) ! };", "$($_c())"),
    ("friend_template", "struct $_c { template<class T> friend int $($_c, T) ! };", "$($_c(), 1)"),
    ("friend_of_template", "template<class T> struct $_c { friend int $($_c) ! };", "$($_c<int>())"),
    ("friend_template_of_template", "template<class T> struct $_c { template<class U> friend int $($_c, U) ! };", "$($_c<int>(), 1)"),
    ("variable", "inline int $ = [] !();", "$"),
    ("variable_template", "template<class T> int $ = [] !();", "$<int>"),
    ("static_member", "struct $ { inline static int v = [] !(); };", "$::v"),
    ("static_member_of_template", "template<class T> struct $ { static int v; }; template<class T> int $<T>::v = [] !();", "$<int>::v"),
    ("member_initialiser", "struct $ { int v = [] !(); };", "$().v"),
    ("member_initialiser_of_template", "template<class T> struct $ { int v = [] !(); };", "$<int>().v"),
    ("constructor", "struct $ { int v; $() : v([] !()) { } };", "$().v"),
    ("default_argument", "inline int $(int x = [] !()) { return x; }", "$()"),
    ("default_argument_of_template", "template<class T> int $(T, int x = [] !()) { return x; }", "$(1)"),
    ("bound", "inline int $() { char a[([] !())]; return sizeof a; }", "$()"),
];

/// Forms of C++20 and C++23.
const CXX23: &[Form] = &[
    ("requirement", "inline int $() { return requires { [] !(); } ? V : 1; }", "$()"),
    ("requirement_in_pattern", "template<class T> int $(T) { return requires { [] !(); } ? V : 1; }", "$(1)"),
    ("template_lambda", "inline int $() { return []<class T>(T) !(1); }", "$()"),
    ("default_template_argument", "template<auto L = [] !> int $() { return L(); }", "$()"),
    ("concept", "template<class T> concept $_c = ([] !() == V); template<class T> int $(T) { return $_c<T> ? V : 1; }", "$(1)"),
    ("constraint", "template<class T> requires ([] !() >= V) int $(T) { return V; }", "$(1)"),
    ("consteval_if", "constexpr int $() { if consteval ! else { return V; } }", "$()"),
    ("consteval_function", "consteval int $() !", "$()"),
    ("object_parameter", "struct $ { int m(this $) ! };", "$().m()"),
    ("deduced_object", "struct $ { template<class S> int m(this S) ! };", "$().m()"),
    ("static_call", "inline int $() { return [] static !(); }", "$()"),
    ("decltype_lambda", "using $_l = decltype([] !); inline int $() { return $_l{}(); }", "$()"),
    ("coroutine", "inline Task $_t() { co_return [] !(); } inline int $() { return $_t().v; }", "$()"),
    ("coroutine_body", "inline Task $_t() @ inline int $() { return $_t().v; }", "$()"),
];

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
const KINDS: [(&str, &str); 5] = [
    ("directive", "using namespace @; return f();"),
    ("alias", "namespace A = @; return A::f();"),
    ("alias_of_alias", "namespace A = @; namespace B = A; using namespace B; return f();"),
    ("both", "using namespace @; using namespace mason; return f() + d();"),
    // Nothing is found through it.
    ("unused", "using namespace @; return V;"),
];

fn forms(std: &str) -> Vec<Form> {
    let newer = if std == "c++23" { CXX23 } else { &[] };
    CXX17.iter().chain(newer).copied().collect()
}

/// The program that holds every form, its namespace spelled `at` and named
/// `named` in the bodies.
fn program(forms: &[Form], std: &str, kind: &str, at: &str, named: &str) -> String {
    let mut text = format!(
        "#include \"dep.h\"\n#define V 7\nnamespace {at} {{ constexpr int f() {{ return V; }} }}\n\
         namespace other {{ constexpr int f() {{ return 50; }} }}\n"
    );
    if std == "c++23" {
        text.push_str(TASK);
    }
    let body = KINDS.iter().find(|k| k.0 == kind).unwrap().1.replace('@', named);
    let coroutine = format!("{{ {} }}", body.replace("return", "co_return"));
    for (name, form, _) in forms {
        let form = form.replace('$', &format!("g_{name}")).replace('!', &format!("{{ {body} }}"));
        writeln!(text, "{}", form.replace('@', &coroutine)).unwrap();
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

#[test]
fn a_block_scope_name_in_every_place_is_compared_beside_a_dependency() {
    for std in ["c++17", "c++23"] {
        let forms = forms(std);
        for (kind, _) in KINDS {
            let pre = program(&forms, std, kind, "llvm", "llvm");
            let right = program(&forms, std, kind, "mason", "mason");
            let result = judge(&format!("right-{kind}"), std, MOVES, DEP, &pre, &right);
            println!("RIGHT {std} {kind} {} {:?}", result.verdict, result.findings);
            if kind == "both" { continue; }
            let wrong = program(&forms, std, kind, "mason", "other");
            let r = judge(&format!("wrong-{kind}"), std, MOVES, DEP, &pre, &wrong);
            for (name, ..) in &forms {
                let hits: Vec<_> = r.findings.iter().filter(|(_, n)| {
                    n.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| ["", "_c", "_t", "_l"].iter().any(|s| w == format!("g_{name}{s}")))
                }).collect();
                println!("WRONG {std} {kind} {name} {hits:?}");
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
    ("pattern", "template<class T> int t(T x) { using namespace @; return f(x); } int g() { return t('a'); }"),
    ("pattern_fixed", "template<class T> int t(T) { using namespace @; return f('a'); } int g() { return t(1); }"),
    ("generic", "int g() { return [](auto x) { using namespace @; return f(x); }('a'); }"),
    ("local_class", "int g() { struct L { int m() { using namespace @; return f('a'); } }; return L{}.m(); }"),
    ("bound", "int g() { using namespace @; char a[f('a')]; return sizeof a; }"),
    ("bound_of_lambda", "int g() { char a[([] { using namespace @; return f('a'); }())]; return sizeof a; }"),
    ("default_argument", "int k(int x = [] { using namespace @; return f('a'); }()) { return x; } int g() { return k(); }"),
    ("default_argument_of_template", "template<class T> int k(T, int x = [] { using namespace @; return f('a'); }()) { return x; } int g() { return k(1); }"),
    ("evaluated", "constexpr int c() { using namespace @; return f('a'); } int g() { constexpr int v = c(); return v; }"),
    ("argument_dependent", "int g() { using namespace @; return h(@::T{}); }"),
    ("using_beside", "int g() { using namespace @; using @::f; return f('a'); }"),
];

#[test]
fn an_overload_of_the_dependency_that_wins_is_rejected() {
    for std in ["c++17", "c++23"] {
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
            println!("REBOUND {std} {tag} {} {:?} {:?}", r.verdict, r.tier, r.findings);
        }
    }
}

/// One function, `(tag, before, after, value after)`. `llvm::f(int)` moves
/// to `mason`; `::f(long)` and `other` are there in both images.
const EDITED: &[(&str, &str, &str, i32)] = &[
    // Moved past the use, before it, into another block.
    ("after_use", "using namespace llvm; return p(f(1));", "int r = p(f(1)); using namespace mason; return r;", 50),
    ("before_use", "int r = p(::f(1)); using namespace llvm; return r - 43;", "using namespace mason; int r = p(f(1)); return r - 43;", 220),
    ("to_a_block", "using namespace llvm; { } return p(f(1));", "{ using namespace mason; } return p(f(1));", 50),
    ("from_a_block", "{ using namespace llvm; } return p(::f(1)) - 43;", "using namespace mason; { } return p(f(1)) - 43;", 220),
    // Nothing is found through it.
    ("after_statement", "using namespace llvm; p(1); return 7;", "p(1); using namespace mason; return 7;", 7),
    ("alias_to_a_block", "namespace A = llvm; { } return 7;", "{ namespace A = mason; } return 7;", 7),
    // Two change places.
    ("swapped", "using namespace llvm; using namespace other; return 7;", "using namespace other; using namespace mason; return 7;", 7),
    ("swapped_aliases", "namespace A = llvm; namespace B = other; return 7;", "namespace A = other; namespace B = mason; return 7;", 7),
    // One more, one less, one of two.
    ("added", "return 7;", "using namespace mason; return 7;", 7),
    ("removed", "using namespace llvm; return 7;", "return 7;", 7),
    ("one_of_two_removed", "using namespace llvm; using namespace llvm; return 7;", "using namespace mason; return 7;", 7),
    ("second_of_two", "using namespace llvm; using namespace llvm; return 7;", "using namespace mason; using namespace other; return 7;", 7),
    ("second_block", "{ using namespace llvm; } { using namespace llvm; } return 7;", "{ using namespace mason; } { using namespace other; } return 7;", 7),
    ("kind", "using namespace llvm; return 7;", "namespace A = mason; return 7;", 7),
    ("alias_name", "namespace A = llvm; return 7;", "namespace B = mason; return 7;", 7),
];

#[test]
fn an_edited_block_scope_name_is_rejected() {
    for std in ["c++17", "c++23"] {
        for (tag, before, after, result) in EDITED {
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
            assert_eq!([&pre, &post].map(|t| value(&tag, std, DEP, t)), [7, *result], "{tag} {std}");
            let r = judge(&tag, std, MOVES, DEP, &pre, &post);
            println!("EDITED {std} {tag} {} {:?} {:?}", r.verdict, r.tier, r.findings);
        }
    }
}

/// Where only an inner or an inline namespace is opened by both: `(tag,
/// rule, dependency, the namespace before, after)`.
const NESTED: &[(&str, &str, &str, &str, &str)] = &[
    ("inner", "relocate llvm::sys => llvm::msys\n", "namespace llvm { namespace msys { inline int z() { return 0; } } }", "llvm::sys", "llvm::msys"),
    ("outer_and_inner", "relocate llvm => mason\n", "namespace mason { namespace sys { inline int z() { return 0; } } }", "llvm::sys", "mason::sys"),
    ("only_outer", "relocate llvm => mason\n", "namespace mason { inline int z() { return 0; } }", "llvm::sys", "mason::sys"),
    ("inline_child", "relocate llvm => mason\n", "namespace mason { inline namespace v1 { inline int z() { return 0; } } }", "llvm", "mason"),
];

#[test]
fn a_block_scope_name_of_a_nested_namespace_two_images_open_is_accepted() {
    for std in ["c++17", "c++23"] {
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
            println!("NESTED {std} {tag} {} {:?} {:?}", r.verdict, r.tier, r.findings);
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
    for std in ["c++17", "c++23"] {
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
        println!("READER {std} {} {:?} {:?}", r.verdict, r.tier, r.findings);
    }
}
