//! A call for which another compiler searches a namespace or a class that the front end
//! does not (`spec/migrate.md` §2.2, kind 7, item (8)). Such a place keeps the run from
//! publishing only if the move can change what it holds, and it holds a function of the name
//! (WP-1006).

use super::emitted_images::{Compiler, clang, gccs};
use super::equal_undecided::{Case, ENGINE, LADDERS, moved, value};
use super::wp463_ladders::rows;
use super::*;

#[path = "unsearched_places/by_name.rs"]
mod by_name;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const CLOSED: [&str; 2] = [ENGINE, "--closed-world"];
const IN_X: [&str; 4] = ["--from", "x::legacy", "--to", "x::acme"];
const NOT_WHOLE: &str = "has an argument-dependent lookup that is not whole (not-searched;";

fn compilers() -> Vec<Compiler> {
    let mut all = gccs("lookups with unsearched places");
    all.push(clang());
    all
}

fn each(mut check: impl FnMut(&Compiler, &str)) {
    for compiler in &compilers() {
        for standard in STANDARDS {
            check(compiler, standard);
        }
    }
}

/// The program moves, and returns 7 before and after.
fn published(tag: &str, files: &[(&'static str, &str)], more: &[&str]) {
    let case = Case::new(tag, files);
    each(|compiler, standard| {
        let ran = case.run(compiler, standard, &[&CLOSED, more].concat());
        moved(&ran, compiler, standard, [7, 7]);
    });
}

/// The plan is made without the unit, which is an item of the list for its lookup (WP-1007).
fn refused(tag: &str, files: &[(&'static str, &str)], more: &[&str]) {
    let case = Case::new(tag, files);
    each(|compiler, standard| {
        let options = [&CLOSED, more].concat();
        let (code, said, ran) = case.run_beside(compiler, standard, &options, "\"-c\"", &[]);
        assert_eq!(value(compiler, standard, &ran.root.join("src"), "-O0"), 7, "{}", ran.at);
        assert_eq!(code, 1, "{}: {said}", ran.at);
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("conflicts"), "{}", ran.at);
        assert_eq!(get_u64(&ran.summary, "plan_gaps"), Some(1), "{}", ran.at);
        assert!(said.contains("lookup_unknown: ") && said.contains(NOT_WHOLE), "{said}");
        assert_eq!(ran.patch, "", "{}", ran.at);
    });
}

/// As [`refused`], and what the program would return if the move were made all the same:
/// with g++, and with clang++. `None`: the compiler does not accept it.
fn refused_image(tag: &str, main: &str, more: &[&str], returns: [Option<i32>; 2]) {
    refused(tag, &[("m.cpp", main)], more);
    each(|compiler, standard| {
        let tree = test_root(&format!("wp1006-{tag}-{}-{standard}", compiler.name));
        fs::write(tree.join("m.cpp"), moved_by_hand(main)).unwrap();
        let want = returns[usize::from(compiler.name.contains("clang"))];
        let mut check = (compiler.build)();
        check.arg(format!("-std={standard}")).args(["-w", "-fsyntax-only"]);
        let accepted = check.arg(tree.join("m.cpp")).output().unwrap().status.success();
        assert_eq!(accepted, want.is_some(), "{}", tree.display());
        if let Some(want) = want {
            assert_eq!(value(compiler, standard, &tree, "-O0"), want, "{}", tree.display());
        }
    });
}

fn moved_by_hand(main: &str) -> String {
    main.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::")
}

/// `lib::endl` names `lib` in its type alone. g++ searches `lib` for `operator<<` too.
#[test]
fn a_manipulator_of_a_library_moves() {
    let dep = "#pragma once
namespace lib {
template <class T> struct Stream { int n = 0; };
template <class T> Stream<T>& endl(Stream<T>& s) { ++s.n; return s; }
inline Stream<char>& out() { static Stream<char> s; return s; }
}
";
    let main = "#include \"dep/lib.h\"
namespace legacy { struct Log { int v = 0;
  Log& operator<<(lib::Stream<char>& (*f)(lib::Stream<char>&)) { f(lib::out()); v = 6 + lib::out().n; return *this; } }; }
int main() { legacy::Log l; l << lib::endl; return l.v; }
";
    published("unsearched-endl", &[("dep/lib.h", dep), ("m.cpp", main)], &[]);
}

#[test]
fn std_endl_moves() {
    let main = "#include <ostream>
#include <sstream>
namespace legacy { struct Log { int v = 0; std::ostringstream o;
  Log& operator<<(std::ostream& (*f)(std::ostream&)) { f(o); v = 6 + (int)o.str().size(); return *this; } }; }
int main() { legacy::Log l; l << std::endl; return l.v; }
";
    published("unsearched-std-endl", &[("m.cpp", main)], &[]);
}

/// The same for a named function of `legacy`, which only its argument brings: written in a
/// function, in a template, and where a template's type is formed.
#[test]
fn an_overloaded_function_of_a_library_as_argument_moves() {
    let dep = "#pragma once
namespace lib {
template <class T> struct Stream { int n = 0; };
inline int man(int n) { return n + 1; }
template <class T> Stream<T>& man(Stream<T>& s) { return s; }
}
";
    for (tag, call) in [
        ("plain", "int main() { return touch(legacy::X{}, lib::man); }"),
        (
            "template",
            "template <class T> int go(T t) { return touch(t, lib::man); }
int main() { return go(legacy::X{}); }",
        ),
        (
            "type",
            "template <class T> auto go(T t) -> decltype(touch(t, lib::man)) { return touch(t, lib::man); }
int go(...);
int main() { return go(legacy::X{}); }",
        ),
    ] {
        let main = format!(
            "#include \"dep/lib.h\"
namespace legacy {{ struct X {{}}; inline int touch(X, int (*f)(int)) {{ return f(6); }} }}
{call}
"
        );
        let tag = format!("unsearched-touch-{tag}");
        published(&tag, &[("dep/lib.h", dep), ("m.cpp", &main)], &[]);
    }
}

/// The lookup of `begin` for a range that is not written as a call. A friend declaration
/// names a function of `o`.
#[test]
fn a_range_for_with_a_friend_of_a_library_moves() {
    let dep = "#pragma once
namespace o { struct A {}; inline int *begin(A &, long); }
";
    let main = "#include \"dep/lib.h\"
namespace legacy {
struct R { int a[1] = {7}; friend int *o::begin(o::A &, long); };
inline int *begin(R &r) { return r.a; }
inline int *end(R &r) { return r.a + 1; }
}
int main() { legacy::R r; for (int i : r) return i; return 0; }
";
    published("unsearched-range-for", &[("dep/lib.h", dep), ("m.cpp", main)], &[]);
}

/// `P << man`, where `man` is a template on `B` of a namespace that the move touches, and
/// what the program ends with.
fn under_either_root() -> [(&'static str, String, String); 4] {
    let user = |b: &str, man: &str, member: &str| {
        format!(
            "struct P {{ {member} P& operator<<({b}<int>& (*)({b}<int>&)) {{ v = 7; return *this; }} }}; }}
int main() {{ o::P p; p << {man}; return p.v; }}
"
        )
    };
    let man = |b: &str| format!("template <class T> {b}<T>& man({b}<T>& b) {{ return b; }}\n");
    let own = "int v = 0;";
    let rival = |ns: &str, b: &str| {
        format!(
            "namespace {ns} {{ inline o::P& operator<<(o::P& p, {b}<int>& (*)({b}<int>&)) {{ p.v = 50; return p; }} }}\n"
        )
    };
    [
        (
            "from",
            "namespace legacy { template <class T> struct B {}; template <class T> B<T>& man(B<T>& b) { return b; } }
namespace o { "
                .to_owned()
                + &user("legacy::B", "legacy::man", own),
            rival("acme", "legacy::B"),
        ),
        (
            "nested",
            "namespace legacy { namespace in { template <class T> struct B {}; } }\nnamespace o { "
                .to_owned()
                + &man("legacy::in::B")
                + &user("legacy::in::B", "o::man", own),
            rival("acme { namespace in", "legacy::in::B").replace("} }\n", "} } }\n"),
        ),
        (
            "inline",
            "namespace legacy { inline namespace v1 { template <class T> struct B {}; } }
namespace o { "
                .to_owned()
                + &man("legacy::B")
                + &user("legacy::B", "o::man", own),
            rival("acme", "legacy::B"),
        ),
        (
            "to",
            "namespace legacy { struct M { int v = 0; }; }
namespace acme { template <class T> struct B {}; }
namespace o { "
                .to_owned()
                + &man("acme::B")
                + &user("acme::B", "o::man", "legacy::M m; int& v = m.v;"),
            rival("legacy", "acme::B"),
        ),
    ]
}

/// The other root has an `operator<<` for the same arguments, which the move brings into the
/// place. For the image g++ 13 then says that `p << man` is ambiguous; clang++ does not
/// search there, and its program returns 7.
#[test]
fn a_place_under_either_root_stops_the_run() {
    for (tag, main, rival) in &under_either_root() {
        // The rival stands before `main`, which is the last line.
        let (before, call) = main.split_once("int main()").unwrap();
        let main = format!("{before}{rival}int main(){call}");
        refused_image(&format!("unsearched-under-{tag}"), &main, &[], [None, Some(7)]);
    }
}

/// `x` is searched together with its inline namespaces, so it is touched if the old root
/// is one of them.
fn around_a_root(inline: &str, rival: &str) -> String {
    format!(
        "namespace x {{ template <class T> struct B {{}}; {inline}namespace legacy {{ struct M {{ int v = 0; }}; }} }}
namespace o {{ template <class T> x::B<T>& man(x::B<T>& b) {{ return b; }}
struct P {{ x::legacy::M m; P& operator<<(x::B<int>& (*)(x::B<int>&)) {{ m.v = 7; return *this; }} }}; }}
{rival}int main() {{ o::P p; p << o::man; return p.m.v; }}
"
    )
}

/// `x::acme` has an `operator<<` for the same arguments, and is a part of `x` once `legacy`,
/// which is inline, has become it. For the image g++ 13 says that the call is ambiguous,
/// clang++ returns 7. Where `legacy` is not inline `x` is not touched.
#[test]
fn a_place_around_an_inline_root_stops_the_run() {
    let rival = "namespace x { namespace acme { inline o::P& operator<<(o::P& p, x::B<int>& (*)(x::B<int>&)) { return p; } } }\n";
    let main = around_a_root("inline ", rival);
    refused_image("unsearched-inline-root", &main, &IN_X, [None, Some(7)]);
    published("unsearched-plain-root", &[("m.cpp", &around_a_root("", ""))], &IN_X);
}

/// After the move the using-declaration of `lib` also brings the `touch` that `acme` has.
#[test]
fn a_place_with_a_using_declaration_of_a_mover_stops_the_run() {
    let program = |using: &str| {
        format!(
            "namespace legacy {{ struct M {{}}; inline int touch(M, int) {{ return 1; }} }}
namespace acme {{ inline int touch(int, int) {{ return 2; }} }}
namespace lib {{ {using} template <class T> struct B {{}}; template <class T> void man(B<T>) {{}} inline void man(int) {{}} }}
struct X {{}};
int touch(X, void (*)(int)) {{ return 7; }}
int main() {{ return touch(X{{}}, lib::man); }}
"
        )
    };
    refused("unsearched-using", &[("m.cpp", &program("using legacy::touch;"))], &[]);
    published("unsearched-no-using", &[("m.cpp", &program(""))], &[]);
}

/// The place is the class `S`, for its friends, and its namespace.
fn a_member_of_a_class(ns: &str, friend: &str, rival: &str) -> String {
    format!(
        "namespace legacy {{ struct M {{ int v = 7; }}; }}
struct X {{}};
namespace {ns} {{ struct S {{ {friend}void m(int) {{}} template <class T> void m(T*) {{}} }}; }}
{rival}int touch(X, void ({ns}::S::*)(int)) {{ return legacy::M{{}}.v; }}
int main() {{ return touch(X{{}}, &{ns}::S::m); }}
"
    )
}

/// `S` has a friend `touch`, which g++ 13 finds but cannot call, before the move and after
/// it: the image returns 7. The rule goes by the name and does not ask which function the
/// call would take. With a `touch` of `acme` for the same arguments g++ 13 says that the
/// image's call is ambiguous.
#[test]
fn a_class_of_the_old_root_as_place_stops_the_run() {
    let friend = a_member_of_a_class("legacy", "friend int touch(S, int) { return 50; } ", "");
    refused_image("unsearched-class", &friend, &[], [Some(7), Some(7)]);
    let rival = "namespace acme { inline int touch(X, void (legacy::S::*)(int)) { return 50; } }\n";
    let rival = a_member_of_a_class("legacy", "", rival);
    refused_image("unsearched-class-rival", &rival, &[], [None, Some(7)]);
    let outside = a_member_of_a_class("o", "", "");
    published("unsearched-class-outside", &[("m.cpp", &outside)], &[]);
}

/// The programs of the three tests above without the function that each adds. They were
/// refused before WP-1006, since the move touches a place that g++ searches. That protected
/// nothing: neither root has a function of the name, so g++ finds there what clang++ finds,
/// none, and each returns 7 before the move and after it.
#[test]
fn a_touched_place_without_a_function_of_the_name_moves() {
    for (tag, main, _) in &under_either_root() {
        published(&format!("unnamed-under-{tag}"), &[("m.cpp", main)], &[]);
    }
    published("unnamed-inline-root", &[("m.cpp", &around_a_root("inline ", ""))], &IN_X);
    let class = a_member_of_a_class("legacy", "", "");
    published("unnamed-class", &[("m.cpp", &class)], &[]);
}

/// Only the image's lookup has a touched place: `legacy` was searched for `Log`, which
/// stays, and `B` takes its namespace along. With g++ the image returns 50, with clang++ 7.
/// So also where the lookup before the move leaves no place out (no `ext::S`).
#[test]
fn a_place_that_the_move_itself_brings_holds_the_file() {
    let _back_out = back_out::back_out();
    let dep = "#pragma once
namespace ext { template <class T> struct S {}; }
namespace legacy { struct Log {}; }
struct Any { template <class T> Any(const T&) {} };
namespace acme { inline int touch(legacy::Log, void (*)(int)) { return 50; } }
";
    for (tag, first) in [("open", "ext::S<T>, "), ("twin", "")] {
        let main = format!(
            "#include \"dep/lib.h\"
namespace legacy {{ template <class T> struct B {{}}; }}
void man(int) {{}}
template <class T> void man({first}legacy::B<T>) {{}}
int touch(Any, void (*)(int)) {{ return 7; }}
int main() {{ return touch(legacy::Log{{}}, man); }}
"
        );
        let case =
            Case::new(&format!("unsearched-image-{tag}"), &[("dep/lib.h", dep), ("m.cpp", &main)]);
        each(|compiler, standard| {
            let (code, said, ran) = case.run_beside(compiler, standard, &CLOSED, "\"-c\"", &[]);
            assert_eq!(code, 0, "{}: {said}", ran.at);
            assert_eq!(get_str(&ran.summary, "stop_reason"), Some("base_verified"), "{}", ran.at);
            assert_eq!(ran.patch, "", "{}", ran.at);
            assert!(rows(&ran.summary, "unconfirmed").is_empty(), "{}: {}", ran.at, ran.said);
            let held = said.lines().any(|line| {
                line.starts_with("first rejected ")
                    && line.contains(": no_verdict: lookup_unknown: ")
                    && line.contains(NOT_WHOLE)
            });
            assert!(held, "{}: {said}", ran.at);
            // The two compilers do not agree on the image.
            let image = ran.root.join("by-hand");
            fs::create_dir_all(image.join("dep")).unwrap();
            fs::write(image.join("dep/lib.h"), dep).unwrap();
            let text = main
                .replace("namespace legacy {", "namespace acme {")
                .replace("legacy::B", "acme::B");
            fs::write(image.join("m.cpp"), text).unwrap();
            let want = if compiler.name.contains("clang") { 7 } else { 50 };
            assert_eq!(value(compiler, standard, &ran.root.join("src"), "-O0"), 7, "{}", ran.at);
            assert_eq!(value(compiler, standard, &image, "-O0"), want, "{}", ran.at);
        });
    }
}

/// Programs with the closure type of `legacy::L`, an alias template: g++ takes `legacy` for
/// its namespace, the front end the one that uses the alias.
fn behind_an_alias(before: &str, functions: &str, call: &str) -> [(&'static str, String); 2] {
    let dep = "#pragma once
namespace two { template <class T, class U = int> struct Q {}; }
struct X {};
struct Any { template <class T> Any(const T&) {} };
namespace acme { inline int touch(X, void (*)(int)) { return 50; } }
";
    let main = format!(
        "#include \"dep/lib.h\"
namespace legacy {{ template <class T> using L = decltype([] {{}}); }}
{before}{functions}
int touch(Any, void (*)(int)) {{ return 7; }}
int main() {{ return touch(X{{}}, {call}); }}
"
    );
    [("dep/lib.h", dep.to_owned()), ("m.cpp", main)]
}

/// The front end lists `legacy`, however the closure type is reached: from the associated
/// set, or only through a type with dependent arguments or the class of a member function.
/// The image of each returns 50 with g++, so none may be published.
#[test]
fn wp905_a_closure_type_behind_an_alias_stops_the_run() {
    let two = |arguments: &str| {
        format!("void man(int) {{}}\ntemplate <class T> void man({arguments}) {{}}")
    };
    let member =
        "template <class T> struct N { static void man(int) {} void man(two::Q<int>) {} };";
    let base = "struct B : legacy::L<int> {};\n";
    for (tag, files) in [
        ("listed", behind_an_alias("", &two("two::Q<T>, legacy::L<int>"), "man")),
        ("argument", behind_an_alias("", &two("two::Q<T, legacy::L<int>>"), "man")),
        ("base", behind_an_alias(base, &two("two::Q<T, B>"), "man")),
        ("member", behind_an_alias("", member, "&N<legacy::L<int>>::man")),
    ] {
        let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
        let case = Case::new(&format!("closure-{tag}"), &files);
        for compiler in &compilers() {
            for options in [&[LADDERS][..], &[ENGINE], &CLOSED] {
                let (code, said, ran) = case.run_beside(compiler, "c++20", options, "\"-c\"", &[]);
                assert_eq!(ran.patch, "", "{}", ran.at);
                assert_eq!(code, 1, "{}: {said}", ran.at);
                assert!(said.contains("lookup_unknown: ") && said.contains(NOT_WHOLE), "{said}");
            }
        }
    }
}

/// A LOSS: a local class of a lambda in a constraint. The place is the global namespace, and
/// without a directive in the lambda nothing of `acme` reaches the call, so the image is
/// right. One pass publishes nothing, but for the constraint of a function that only another
/// constraint asks for.
#[test]
fn a_lambda_in_a_constraint_of_the_global_namespace_is_a_conflict() {
    let call = "f(L{})";
    let plus = "(L{} + 1) ? 2 : 1";
    let head =
        |call: &str| format!("requires ([] {{ struct L {{ int v; }}; return {call}; }}() == 1)");
    let other = "template <class T> int h(...) { return 50; }\nint main() { return h<int>(0); }";
    let before =
        |call: &str| format!("template <class T> {} int h(T) {{ return 7; }}\n{other}", head(call));
    let asked = format!(
        "template <class T> {} int k(T) {{ return 7; }}
template <class T> int ask(T t) {{ if constexpr (requires {{ k(t); }}) return 7; else return 50; }}
int main() {{ return ask(0); }}",
        head(call)
    );
    let after = format!("template <class T> int h(T) {} {{ return 7; }}\n{other}", head(call));
    let using = "using namespace legacy;";
    let same = "template <class X> constexpr int g(X) { return 2; }";
    let others = "template <class X> constexpr int f(X) { return 2; }
template <class X> constexpr bool operator+(X, int) { return true; }";
    for (tag, acme, using, text) in [
        ("outer", same, using, before(call)),
        ("operator", same, using, before(plus)),
        ("asked", same, using, asked),
        ("trailing", same, using, after),
        ("none", same, "", before(call)),
        ("none-other", others, "", before(call)),
    ] {
        let dep = format!("#pragma once\nnamespace acme {{ {acme} }}\n");
        let main = format!(
            "#include \"dep/lib.h\"
constexpr int f(...) {{ return 1; }}
struct Any {{ template <class T> constexpr Any(const T&) {{}} }};
constexpr bool operator+(Any, Any) {{ return false; }}
namespace legacy {{ inline int other() {{ return 0; }} }}
{using}
{text}
"
        );
        let case = Case::new(&format!("lambda-{tag}"), &[("dep/lib.h", &dep), ("m.cpp", &main)]);
        for compiler in &compilers() {
            let (code, said, ran) = case.run_beside(compiler, "c++20", &ONE_PASS, "\"-c\"", &[]);
            if tag == "asked" {
                moved(&ran, compiler, "c++20", [7, 7]);
                continue;
            }
            assert_eq!(value(compiler, "c++20", &ran.root.join("src"), "-O0"), 7, "{}", ran.at);
            assert_eq!((code, &*ran.patch), (1, ""), "{}: {said}", ran.at);
            let stop = get_str(&ran.summary, "stop_reason");
            assert_eq!(stop, Some("conflicts"), "{}: {said}", ran.at);
        }
    }
}
