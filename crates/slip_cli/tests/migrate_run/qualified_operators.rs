//! Explicit qualified operator expressions (WP-766): engine, ladders and
//! ordinary runs across operator calls, `<<`, rooted `::ns::operator==`,
//! address-of, user-defined literal operators, dependent template arguments,
//! macro arguments, member/allocation/conversion forms (`()`, `[]`, `->`,
//! `new[]`/`delete[]`, qualified conversion target), inline namespaces,
//! staying read-only operators, trivia preservation, and wrong twins with
//! competing overloads (destination, inline namespace, using-declaration).
//! WP-814: four forms of the name of `operator+` written with macros
//! (`using legacy::OPER +;`, `using legacy::ID(operator) +;`,
//! `I(legacy::ID(operator+)(a, b))`, `legacy::OPER +(a, b)`), which are
//! refused, and the plain using-declarator of an operator and of a literal
//! operator, which is respelled.

use std::fs;
use std::path::Path;

use super::built::with_linker;
use super::emitted_texts::listed_texts;
use super::wp438_judge::run_with_standard;
use super::wp571_split::LADDERS;
use super::wp584_compilers::published;
use super::wp636_stays::{causes, same_value};
use super::*;

const JUDGED: &[&str] = &["--judged-control"];
const ORDINARY: &[&str] = &[];

fn gcc_major(major: &str) -> Option<oracle::Subject> {
    let versioned = format!("g++-{major}");
    oracle::find_subject(&[versioned.as_str(), "g++"]).filter(|gcc| {
        let out = gcc.command().arg("-dumpversion").output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().split('.').next() == Some(major)
    })
}

fn compile_and_exit(
    root: &Path,
    mut cmd: std::process::Command,
    label: &str,
    standard: &str,
    main: &Path,
    include_dir: &Path,
    tag: &str,
) -> i32 {
    let bin = root.join(format!("bin-{tag}"));
    cmd.args([format!("-std={standard}"), format!("-I{}", include_dir.display())])
        .arg(main)
        .arg("-o")
        .arg(&bin);
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{tag} compile failed ({label}): {}",
        String::from_utf8_lossy(&out.stderr)
    );
    proc::built(&bin).status().unwrap().code().unwrap()
}

fn check_values_all_compilers(
    root: &Path,
    standard: &str,
    main: &Path,
    include_dir: &Path,
    expected: i32,
    tag: &str,
) {
    let got_clang = compile_and_exit(
        root,
        oracle::oracle().link(),
        "clang++",
        standard,
        main,
        include_dir,
        &format!("{tag}-c"),
    );
    assert_eq!(got_clang, expected, "{tag} clang {standard}");
    for major in ["13", "14"] {
        if let Some(gcc) = gcc_major(major) {
            let got_gcc = compile_and_exit(
                root,
                with_linker(&gcc),
                &format!("g++-{major}"),
                standard,
                main,
                include_dir,
                &format!("{tag}-g{major}"),
            );
            assert_eq!(got_gcc, expected, "{tag} g++-{major} {standard}");
        }
    }
}

const ALL_FORMS_SOURCE: &str = r#"#define CALL_OP(E) (E)
namespace legacy {
namespace sub { struct T { int v; }; }
inline namespace v1 {
struct Inl { int v; };
inline int operator-(Inl a, Inl b) { return a.v - b.v; }
}
struct C {
    int v;
    static void *operator new(unsigned long n) { return ::operator new(n); }
    static void operator delete(void *p) noexcept { ::operator delete(p); }
    static void *operator new[](unsigned long n) { return ::operator new[](n); }
    static void operator delete[](void *p) noexcept { ::operator delete[](p); }
    int operator+(C o) const { return v + o.v + 1; }
    int operator()(int x) const { return v + x; }
    int operator[](int x) const { return v + x + 1; }
    const C *operator->() const { return this; }
};
struct S { int v; };
struct Holder {
    int v;
    operator sub::T() const { return sub::T{v}; }
};
inline int operator+(C a, C b) { return a.v + b.v; }
inline int operator<<(S &s, int x) { return s.v + x; }
inline bool operator==(C a, C b) { return a.v == b.v; }
inline int operator""_x(unsigned long long n) { return static_cast<int>(n) + 2; }
}
namespace ns2 {
using legacy::operator+;
}
template <class U>
int dep_call(U a, U b) {
    return legacy::operator+(a, b);
}
int main() {
    legacy::C a{3}, b{4};
    legacy::S s{5};
    int r1 = legacy::operator+(a, b);
    int r2 = legacy::operator<<(s, 6);
    int r3 = ::legacy::operator==(a, a) ? 1 : 0;
    int (*fp)(legacy::C, legacy::C) = &legacy::operator+;
    int r4 = fp(a, b);
    int r5 = legacy::operator""_x(4);
    int r6 = dep_call(a, b);
    int r7 = CALL_OP(legacy::operator+(a, b));
    int r8 = a.legacy::C::operator+(b);
    int r8b = a.legacy::C::operator()(1) + a.legacy::C::operator[](1) + a.legacy::C::operator->()->v;
    void *mem = legacy::C::operator new(sizeof(legacy::C));
    legacy::C::operator delete(mem);
    void *arr = legacy::C::operator new[](sizeof(legacy::C) * 2);
    legacy::C::operator delete[](arr);
    legacy::Holder h{2};
    int r9 = h.operator legacy::sub::T().v;
    int r10 = ns2::operator+(a, b);
    int r11 = legacy::operator-(legacy::Inl{5}, legacy::Inl{2})
            + legacy::v1::operator-(legacy::Inl{7}, legacy::Inl{3});
    return r1 + r2 + r3 + r4 + r5 + r6 + r7 + r8 + r8b + r9 + r10 + r11;
}
"#;

/// All six blind forms of explicit qualified namespace operator expressions plus
/// macro argument, member/allocation/conversion forms (`()`, `[]`, `->`,
/// `new[]`, `delete[]`, nested conversion target), inline namespace, and
/// `using` in a second namespace publish cleanly in the engine without any
/// forwarder, and preserve exact values under Clang, GCC 13, and GCC 14 across
/// C++17, C++20, and C++23.
#[test]
fn wp766_explicit_qualified_operator_forms_publish_without_forwarder() {
    // 7 + 11 + 1 + 7 + 6 + 7 + 7 + 8 + (4+5+3=12) + 2 + 7 + (3+4=7) = 82.
    let expected = 82;

    for standard in ["c++17", "c++20", "c++23"] {
        for (mode_name, mode) in [("engine", JUDGED), ("ladders", LADDERS), ("ordinary", ORDINARY)]
        {
            let tag = format!("wp766-forms-{standard}-{mode_name}");
            let root = test_root(&tag);
            let summary = run_with_standard(&root, "40", ALL_FORMS_SOURCE, "", &[], mode, standard);
            assert_eq!(
                get_str(&summary, "stop_reason"),
                Some("refusal_free"),
                "{tag}: {summary:?}"
            );
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            assert!(!patch.is_empty(), "{tag}: empty patch");
            if mode_name == "engine" {
                assert_eq!(
                    get_u64(&summary, "alias_count"),
                    Some(0),
                    "{tag}: engine must not emit a forwarder:\n{patch}"
                );
                assert!(
                    !patch.contains("+namespace legacy"),
                    "{tag}: engine must not reopen legacy for a forwarder:\n{patch}"
                );
                assert!(patch.contains("acme::operator+(a, b)"), "{tag}:\n{patch}");
                assert!(patch.contains("using ::acme::operator+;"), "{tag}:\n{patch}");
                assert!(patch.contains("acme::operator<<(s, 6)"), "{tag}:\n{patch}");
                assert!(patch.contains("::acme::operator==(a, a)"), "{tag}:\n{patch}");
                assert!(patch.contains("&acme::operator+"), "{tag}:\n{patch}");
                assert!(patch.contains("acme::operator\"\"_x(4)"), "{tag}:\n{patch}");
                assert!(patch.contains("CALL_OP(acme::operator+(a, b))"), "{tag}:\n{patch}");
                assert!(patch.contains("a.acme::C::operator()(1)"), "{tag}:\n{patch}");
                assert!(patch.contains("a.acme::C::operator[](1)"), "{tag}:\n{patch}");
                assert!(patch.contains("a.acme::C::operator->()->v"), "{tag}:\n{patch}");
                assert!(patch.contains("acme::C::operator new[]("), "{tag}:\n{patch}");
                assert!(patch.contains("h.operator acme::sub::T().v"), "{tag}:\n{patch}");
                assert!(
                    patch.contains("acme::operator-(acme::Inl{5}, acme::Inl{2})"),
                    "{tag}:\n{patch}"
                );
                assert!(
                    patch.contains("acme::v1::operator-(acme::Inl{7}, acme::Inl{3})"),
                    "{tag}:\n{patch}"
                );
            }
            check_values_all_compilers(
                &root,
                standard,
                &root.join("src/m.cpp"),
                &root.join("src"),
                expected,
                &format!("{tag}-pre"),
            );
            let post = published(&root);
            check_values_all_compilers(
                &root,
                standard,
                &post,
                &root.join("src"),
                expected,
                &format!("{tag}-post"),
            );
        }
    }
}

/// Braced-temporary arguments (`C{C{}}`) across C++17/20/23 and all three
/// modes, plus C++20/23 `operator<=>` and `operator co_await` across all three
/// modes.
#[test]
fn wp766_cxx20_spaceship_co_await_and_braced_temporaries() {
    let braced_src = r"namespace legacy {
struct C {
    int v;
    C() : v(2) {}
    C(const C &o) : v(o.v + 3) {}
};
inline int operator+(C a, C b) { return a.v + b.v; }
}
int main() {
    return legacy::operator+(legacy::C{legacy::C{}}, legacy::C{legacy::C{}});
}
";
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode_name, mode) in [("engine", JUDGED), ("ladders", LADDERS), ("ordinary", ORDINARY)]
        {
            let tag = format!("wp766-braced-{standard}-{mode_name}");
            let root = test_root(&tag);
            let summary = run_with_standard(&root, "40", braced_src, "", &[], mode, standard);
            assert_eq!(
                get_str(&summary, "stop_reason"),
                Some("refusal_free"),
                "{tag}: {summary:?}"
            );
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            assert!(patch.contains("acme::operator+("), "{tag}:\n{patch}");
            if mode_name == "engine" {
                assert_eq!(get_u64(&summary, "alias_count"), Some(0), "{tag}:\n{patch}");
            }
            // Guaranteed copy elision in C++17+: C{C{}} has v=2; 2 + 2 = 4.
            check_values_all_compilers(
                &root,
                standard,
                &root.join("src/m.cpp"),
                &root.join("src"),
                4,
                &format!("{tag}-pre"),
            );
            check_values_all_compilers(
                &root,
                standard,
                &published(&root),
                &root.join("src"),
                4,
                &format!("{tag}-post"),
            );
        }
    }

    let cxx20_src = r"namespace legacy {
struct C {
    int v;
    C() : v(2) {}
    C(const C &o) : v(o.v + 3) {}
};
inline int operator+(C a, C b) { return a.v + b.v; }
inline int operator<=>(C a, C b) { return a.v - b.v; }
inline int operator co_await(C a) { return a.v + 1; }
}
int main() {
    int r1 = legacy::operator+(legacy::C{legacy::C{}}, legacy::C{legacy::C{}});
    int r2 = legacy::operator<=>(legacy::C{legacy::C{}}, legacy::C{});
    int r3 = legacy::operator co_await(legacy::C{});
    return r1 + r2 + r3;
}
";
    // r1=4, r2=0, r3=3 => 7.
    for standard in ["c++20", "c++23"] {
        for (mode_name, mode) in [("engine", JUDGED), ("ladders", LADDERS), ("ordinary", ORDINARY)]
        {
            let tag = format!("wp766-cxx20-{standard}-{mode_name}");
            let root = test_root(&tag);
            let summary = run_with_standard(&root, "40", cxx20_src, "", &[], mode, standard);
            assert_eq!(
                get_str(&summary, "stop_reason"),
                Some("refusal_free"),
                "{tag}: {summary:?}"
            );
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            assert!(patch.contains("acme::operator+("), "{tag}:\n{patch}");
            assert!(patch.contains("acme::operator<=>("), "{tag}:\n{patch}");
            assert!(patch.contains("acme::operator co_await("), "{tag}:\n{patch}");
            if mode_name == "engine" {
                assert_eq!(get_u64(&summary, "alias_count"), Some(0), "{tag}:\n{patch}");
            }
            check_values_all_compilers(
                &root,
                standard,
                &root.join("src/m.cpp"),
                &root.join("src"),
                7,
                &format!("{tag}-pre"),
            );
            check_values_all_compilers(
                &root,
                standard,
                &published(&root),
                &root.join("src"),
                7,
                &format!("{tag}-post"),
            );
        }
    }
}

fn check_wrong_twin(case_name: &str, dep: &str, src: &str, standard: &str) {
    for (mode_name, mode) in [("engine", JUDGED), ("ladders", LADDERS), ("ordinary", ORDINARY)] {
        let tag = format!("wp766-wrong-{case_name}-{standard}-{mode_name}");
        let root = test_root(&tag);
        let extra: &[(&str, &str)] = if dep.is_empty() { &[] } else { &[("dep/ro.h", dep)] };
        let summary = run_with_standard(&root, "40", src, "", extra, mode, standard);
        // Pre-image value is always 7 on Clang, GCC 13, and GCC 14.
        check_values_all_compilers(
            &root,
            standard,
            &root.join("src/m.cpp"),
            &root.join("src"),
            7,
            &format!("{tag}-pre"),
        );
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        if patch.is_empty() {
            let movers =
                summary.get("stayer_census").and_then(|c| c.get("movers")).and_then(Value::as_u64);
            assert_eq!(movers, Some(0), "{tag}: empty patch must report 0 movers: {summary:?}");
        } else {
            let post = published(&root);
            check_values_all_compilers(
                &root,
                standard,
                &post,
                &root.join("src"),
                7,
                &format!("{tag}-post"),
            );
        }
    }
}

/// Wrong twins: when the destination namespace already has a competing
/// `operator+` (in a read-only dependency, an owned reopening, an inline
/// namespace, or brought in by a using-declaration) that is a better match or
/// ambiguous (non-dependent, dependent single function, dependent overload set,
/// and dependent operator template), NO mode may publish an image with a
/// changed value or build error across C++17, C++20, and C++23.
#[test]
fn wp766_wrong_twins_with_destination_operator_never_change_value() {
    let _back_out = back_out::back_out();
    let better_dep = "struct Tag { int v; };\nnamespace acme { inline int operator+(Tag, int) { return 99; } }\n";
    let better_src = r#"#include "dep/ro.h"
namespace legacy {
inline int operator+(Tag a, long b) { return a.v + static_cast<int>(b); }
}
int main() { return legacy::operator+(Tag{3}, 4); }
"#;

    let ambig_dep = "struct Tag { int v; };\nnamespace acme { inline int operator+(Tag, long) { return 99; } }\n";
    let ambig_src = r#"#include "dep/ro.h"
namespace legacy {
inline int operator+(Tag a, double b) { return a.v + static_cast<int>(b); }
}
int main() { return legacy::operator+(Tag{3}, 4); }
"#;

    let dep_tmpl_src = r#"#include "dep/ro.h"
namespace legacy {
inline int operator+(Tag a, long b) { return a.v + static_cast<int>(b); }
}
template <class T>
int go(T a, int b) { return legacy::operator+(a, b); }
int main() { return go(Tag{3}, 4); }
"#;

    // Dependent overload set with competing overload in destination.
    let dep_overload_src = r#"#include "dep/ro.h"
struct Other { int w; };
namespace legacy {
inline int operator+(Tag a, long b) { return a.v + static_cast<int>(b); }
inline int operator+(Other a, long b) { return a.w + static_cast<int>(b); }
}
template <class T>
int go(T a, int b) { return legacy::operator+(a, b); }
int main() { return go(Tag{3}, 4); }
"#;

    // Dependent operator template with better non-template overload in destination.
    let dep_op_tmpl_src = r#"#include "dep/ro.h"
namespace legacy {
template <class Q>
inline int operator+(Tag a, Q b) { return a.v + static_cast<int>(b); }
}
template <class T>
int go(T a, int b) { return legacy::operator+(a, b); }
int main() { return go(Tag{3}, 4); }
"#;

    // Competing overload inside an inline namespace of the destination.
    let inline_dep = "struct Tag { int v; };\nnamespace acme { inline namespace ext { inline int operator+(Tag, int) { return 99; } } }\n";
    // Competing overload introduced into destination by a using-declaration.
    let using_dep = "struct Tag { int v; };\nnamespace other { inline int operator+(Tag, int) { return 99; } }\nnamespace acme { using other::operator+; }\n";
    // Competing overload in owned code (destination already exists in owned file).
    let owned_dest_src = r"struct Tag { int v; };
namespace acme { inline int operator+(Tag, int) { return 99; } }
namespace legacy {
inline int operator+(Tag a, long b) { return a.v + static_cast<int>(b); }
}
int main() { return legacy::operator+(Tag{3}, 4); }
";

    for (case_name, dep, src) in [
        ("better-direct", better_dep, better_src),
        ("ambig-direct", ambig_dep, ambig_src),
        ("better-dependent", better_dep, dep_tmpl_src),
        ("better-dep-overload-set", better_dep, dep_overload_src),
        ("better-dep-op-template", better_dep, dep_op_tmpl_src),
        ("better-inline-ns", inline_dep, better_src),
        ("better-using-decl", using_dep, better_src),
        ("better-owned-dest", "", owned_dest_src),
    ] {
        for standard in ["c++17", "c++20", "c++23"] {
            check_wrong_twin(case_name, dep, src, standard);
        }
    }
}

/// Dependent calls to qualified operator overload sets, operator templates,
/// stream overload sets, and template-argument operator calls inside macro
/// arguments publish cleanly in engine, ladders, and ordinary across
/// C++17, C++20, and C++23.
#[test]
fn wp766_dependent_operator_overload_sets_and_templates() {
    let overloads_src = r"namespace legacy {
struct C { int v; };
struct E { int w; };
inline int operator+(C a, C b) { return a.v * 10 + b.v; }
inline int operator+(E a, E b) { return a.w + b.w; }
}
template <class T>
int go(T a, T b) { return legacy::operator+(a, b); }
int main() { return go(legacy::C{3}, legacy::C{4}); }
";
    let template_op_src = r"namespace legacy {
template <class T> struct P { T v; };
template <class T> bool operator==(P<T> a, P<T> b) { return a.v == b.v; }
}
template <class T>
bool same(legacy::P<T> a, legacy::P<T> b) { return legacy::operator==(a, b); }
int main() { return same(legacy::P<int>{3}, legacy::P<int>{3}) ? 5 : 6; }
";
    let stream_set_src = r#"namespace legacy {
struct OS { int n; };
inline OS &operator<<(OS &o, int k) { o.n += k; return o; }
inline OS &operator<<(OS &o, const char *) { o.n += 9; return o; }
}
template <class T>
int put(T t) { legacy::OS o{1}; legacy::operator<<(o, t); return o.n; }
int main() { return put(5) * 10 + put("a"); }
"#;
    let macro_tmpl_args_src = r"#define I(...) (__VA_ARGS__)
struct Tag { int v; };
namespace legacy {
template <class Q>
int operator+(Tag a, Q b) { return a.v + static_cast<int>(sizeof(Q)) + static_cast<int>(b) - 4; }
}
template <class T>
int go(T t) { return I(legacy::operator+<long>(t, 4)); }
int main() { return go(Tag{3}); }
";

    for (name, src, expected, needle) in [
        ("overloads", overloads_src, 34, "acme::operator+(a, b)"),
        ("template-op", template_op_src, 5, "acme::operator==(a, b)"),
        ("stream-set", stream_set_src, 70, "acme::operator<<(o, t)"),
        ("macro-tmpl-args", macro_tmpl_args_src, 11, "I(acme::operator+<long>(t, 4))"),
    ] {
        for standard in ["c++17", "c++20", "c++23"] {
            for (mode_name, mode) in
                [("engine", JUDGED), ("ladders", LADDERS), ("ordinary", ORDINARY)]
            {
                let tag = format!("wp766-dep-{name}-{standard}-{mode_name}");
                let root = test_root(&tag);
                let summary = run_with_standard(&root, "40", src, "", &[], mode, standard);
                assert_eq!(
                    get_str(&summary, "stop_reason"),
                    Some("refusal_free"),
                    "{tag}: {summary:?}"
                );
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                if mode_name == "engine" {
                    assert!(patch.contains(needle), "{tag}:\n{patch}");
                    assert_eq!(get_u64(&summary, "alias_count"), Some(0), "{tag}:\n{patch}");
                } else if name != "macro-tmpl-args" || mode_name != "ordinary" {
                    assert!(!patch.is_empty(), "{tag}: empty patch");
                }
                check_values_all_compilers(
                    &root,
                    standard,
                    &root.join("src/m.cpp"),
                    &root.join("src"),
                    expected,
                    &format!("{tag}-pre"),
                );
                if !patch.is_empty() {
                    check_values_all_compilers(
                        &root,
                        standard,
                        &published(&root),
                        &root.join("src"),
                        expected,
                        &format!("{tag}-post"),
                    );
                }
            }
        }
    }
}

/// Non-canonical written operator spellings (`operator +`, line break after
/// `operator`, alternative tokens like `operator and`, `operator"" _x`, and
/// comments inside the operator-id) copy the terminal bytes verbatim from
/// Kiln's recorded range and publish cleanly across C++17/20/23 and all modes.
#[test]
fn wp766_written_operator_spellings_and_trivia_publish() {
    let src = r#"namespace legacy {
struct C { int v; };
inline int f() { return 1; }
inline int operator+(C a, C b) { return a.v * 10 + b.v; }
inline int operator&&(C a, C b) { return a.v + b.v; }
inline int operator""_x(unsigned long long n) { return static_cast<int>(n) + 2; }
}
int main() {
    legacy::C a{3}, b{4};
    int r1 = legacy::operator +(a, b);
    int r2 = legacy::operator
+(a, b);
    int r3 = legacy::operator and(a, b);
    int r4 = legacy::operator"" _x(4);
    int r5 = legacy::operator /*keep*/ +(a, b);
    return (r1 - 30) + (r2 - 30) + r3 + r4 + (r5 - 30) + legacy::f();
}
"#;
    // (34-30) + (34-30) + 7 + 6 + (34-30) + 1 = 4 + 4 + 7 + 6 + 4 + 1 = 26.
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode_name, mode) in [("engine", JUDGED), ("ladders", LADDERS), ("ordinary", ORDINARY)]
        {
            let tag = format!("wp766-spellings-{standard}-{mode_name}");
            let root = test_root(&tag);
            let summary = run_with_standard(&root, "40", src, "", &[], mode, standard);
            assert_eq!(
                get_str(&summary, "stop_reason"),
                Some("refusal_free"),
                "{tag}: {summary:?}"
            );
            let post = published(&root);
            let post_src = fs::read_to_string(&post).unwrap_or_default();
            if mode_name == "engine" {
                assert!(post_src.contains("acme::operator +(a, b)"), "{tag}:\n{post_src}");
                assert!(post_src.contains("acme::operator\n+(a, b)"), "{tag}:\n{post_src}");
                assert!(post_src.contains("acme::operator and(a, b)"), "{tag}:\n{post_src}");
                assert!(post_src.contains("acme::operator\"\" _x(4)"), "{tag}:\n{post_src}");
                assert!(post_src.contains("acme::operator /*keep*/ +(a, b)"), "{tag}:\n{post_src}");
                assert_eq!(get_u64(&summary, "alias_count"), Some(0), "{tag}:\n{post_src}");
            }
            check_values_all_compilers(
                &root,
                standard,
                &root.join("src/m.cpp"),
                &root.join("src"),
                26,
                &format!("{tag}-pre"),
            );
            check_values_all_compilers(
                &root,
                standard,
                &post,
                &root.join("src"),
                26,
                &format!("{tag}-post"),
            );
        }
    }
}

/// Literal operator inside a macro argument and out-of-line qualified literal
/// operator definition publish cleanly across C++17/20/23 and all three modes.
#[test]
fn wp766_literal_operator_macro_arg_and_out_of_line_redecl() {
    let src = r#"#define T(E) (E)
namespace legacy {
int operator""_x(unsigned long long n);
}
int legacy::operator""_x(unsigned long long n) { return static_cast<int>(n) + 2; }
int main() { return T(legacy::operator""_x(4)) + legacy::operator""_x(3); }
"#;
    // 6 + 5 = 11.
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode_name, mode) in [("engine", JUDGED), ("ladders", LADDERS), ("ordinary", ORDINARY)]
        {
            let tag = format!("wp766-litop-{standard}-{mode_name}");
            let root = test_root(&tag);
            let summary = run_with_standard(&root, "40", src, "", &[], mode, standard);
            assert_eq!(
                get_str(&summary, "stop_reason"),
                Some("refusal_free"),
                "{tag}: {summary:?}"
            );
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            assert!(patch.contains("int acme::operator\"\"_x("), "{tag}:\n{patch}");
            assert!(patch.contains("T(acme::operator\"\"_x(4))"), "{tag}:\n{patch}");
            if mode_name == "engine" {
                assert_eq!(get_u64(&summary, "alias_count"), Some(0), "{tag}:\n{patch}");
            }
            check_values_all_compilers(
                &root,
                standard,
                &root.join("src/m.cpp"),
                &root.join("src"),
                11,
                &format!("{tag}-pre"),
            );
            check_values_all_compilers(
                &root,
                standard,
                &published(&root),
                &root.join("src"),
                11,
                &format!("{tag}-post"),
            );
        }
    }
}

/// Qualified operators in a stringized macro argument join the accepted G-str
/// rule (`spec/verify.md` §4.4): a runtime string-reading macro publishes as
/// its identifier twin does, while a length-dependent `sizeof(#E)` keeps the
/// text and with it the operator (WP-884), in the engine at C++17, C++20 and
/// C++23.
#[test]
fn wp766_an_operator_in_a_printed_argument_read_at_run_time_is_published_stated_limit() {
    let _back_out = back_out::back_out();
    let g_str_src = r"#define T(E) (sum(#E) + (E))
inline int sum(const char *s) { int n = 0; while (*s) n += *s++; return n % 97; }
namespace legacy {
struct C { int v; };
inline int operator+(C a, C b) { return a.v * 10 + b.v; }
}
int main() { legacy::C a{3}, b{4}; return T(legacy::operator+(a, b)); }
";
    // When stringized length affects a type (`sizeof(#E)`), verify refuses the
    // changed text. The operator that it names stays, and only `C` moves.
    let sizeof_src = r"#define S(E) (static_cast<int>(sizeof(#E)) + (E))
namespace legacy {
struct C { int v; };
inline int operator+(C a, C b) { return a.v + b.v; }
}
int main() { legacy::C a{3}, b{4}; return S(legacy::operator+(a, b)); }
";
    for standard in ["c++17", "c++20", "c++23"] {
        let root = test_root(&format!("wp766-g-str-engine-{standard}"));
        let summary = run_with_standard(&root, "40", g_str_src, "", &[], JUDGED, standard);
        assert_eq!(
            get_str(&summary, "stop_reason"),
            Some("refusal_free"),
            "{standard}: {summary:?}"
        );
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        assert!(patch.contains("T(acme::operator+(a, b))"), "{standard}:\n{patch}");
        let moved = [("legacy::operator+(a, b)", "acme::operator+(a, b)")];
        assert_eq!(listed_texts(&summary), moved, "{standard}");

        let root2 = test_root(&format!("wp766-g-str-sizeof-{standard}"));
        let summary2 = run_with_standard(&root2, "40", sizeof_src, "", &[], JUDGED, standard);
        let patch2 = fs::read_to_string(root2.join("final.patch")).unwrap_or_default();
        let kept = "refuted_name: legacy::operator+(legacy::C, legacy::C)";
        assert_eq!(causes(&root2, &summary2), [kept], "{standard}");
        assert_eq!(get_str(&summary2, "stop_reason"), Some("refusal_free"), "{standard}");
        assert!(!patch2.contains("acme::operator+"), "{standard}: sizeof(#E):\n{patch2}");
        same_value(standard, &root2, &summary2, 31);
    }
}

/// A staying operator declared in a read-only dependency keeps its `legacy::`
/// qualifier while a moving operator in owned code moves to `acme::`.
#[test]
fn wp766_readonly_staying_operator_keeps_qualifier_beside_mover() {
    let ro_h = "namespace legacy { struct Ro { int v; }; inline int operator+(Ro a, Ro b) { return a.v + b.v; } }\n";
    let src = r#"#include "dep/ro.h"
namespace legacy {
struct Own { int v; };
inline int operator+(Own a, Own b) { return a.v * 10 + b.v; }
}
int main() {
    int r1 = legacy::operator+(legacy::Ro{2}, legacy::Ro{3});
    int r2 = legacy::operator+(legacy::Own{4}, legacy::Own{1});
    return r1 + r2;
}
"#;
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode_name, mode) in [("engine", JUDGED), ("ladders", LADDERS), ("ordinary", ORDINARY)]
        {
            let tag = format!("wp766-ro-stay-{standard}-{mode_name}");
            let root = test_root(&tag);
            let summary =
                run_with_standard(&root, "40", src, "", &[("dep/ro.h", ro_h)], mode, standard);
            assert_eq!(
                get_str(&summary, "stop_reason"),
                Some("refusal_free"),
                "{tag}: {summary:?}"
            );
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            assert!(
                patch.contains("acme::operator+(acme::Own{4}, acme::Own{1})"),
                "{tag}:\n{patch}"
            );
            assert!(!patch.contains("acme::operator+(legacy::Ro"), "{tag}:\n{patch}");
            if mode_name == "engine" {
                assert_eq!(get_u64(&summary, "alias_count"), Some(0), "{tag}:\n{patch}");
            }
            check_values_all_compilers(
                &root,
                standard,
                &root.join("src/m.cpp"),
                &root.join("src"),
                46,
                &format!("{tag}-pre"),
            );
            check_values_all_compilers(
                &root,
                standard,
                &published(&root),
                &root.join("src"),
                46,
                &format!("{tag}-post"),
            );
        }
    }
}

/// Unqualified operator calls (`operator+(Tag{3}, 4)`, plain and inside a
/// macro argument) stay outside WP-766's qualified-name admission: each mode's
/// end is pinned as a known cost (the engine keeps the caller, of the call in the
/// macro since WP-898), and dropping `RouteKind::Qualified` in
/// either `anchor_piece` or `qualified_operator_anchor` fails this test. All
/// three modes run at C++17, C++20 and C++23.
#[test]
fn wp766_unqualified_operator_call_stays_unadmitted() {
    let _back_out = back_out::back_out();
    let ro_h = "struct Tag { int v; };\n\
                namespace legacy { inline int operator+(Tag a, int b) { return a.v + b; } }\n";
    let plain_src = r#"#include "dep/ro.h"
namespace legacy { inline int mv() { return 1; } int go(); }
int legacy::go() { return operator+(Tag{3}, 4) + mv(); }
int main() { return legacy::go(); }
"#;
    let macro_src = r#"#define M(...) (__VA_ARGS__)
#include "dep/ro.h"
namespace legacy { inline int mv() { return 1; } int go(); }
int legacy::go() { return M(operator+(Tag{3}, 4)) + mv(); }
int main() { return legacy::go(); }
"#;

    for standard in ["c++17", "c++20", "c++23"] {
        for (variant, src) in [("plain", plain_src), ("macro", macro_src)] {
            for (mode_name, mode) in
                [("engine", JUDGED), ("ladders", LADDERS), ("ordinary", ORDINARY)]
            {
                let tag = format!("wp766-unqual-op-{variant}-{standard}-{mode_name}");
                let root = test_root(&tag);
                let summary =
                    run_with_standard(&root, "40", src, "", &[("dep/ro.h", ro_h)], mode, standard);
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                let census = summary.get("stayer_census").expect("stayer_census");
                let movers = census.get("movers").and_then(Value::as_u64);
                let pinned_by_class = census.get("pinned_by_class");

                check_values_all_compilers(
                    &root,
                    standard,
                    &root.join("src/m.cpp"),
                    &root.join("src"),
                    8,
                    &format!("{tag}-pre"),
                );

                match (variant, mode_name) {
                    ("plain" | "macro", "engine") => {
                        // `go` holds the call, and `mv` moves (WP-884).
                        assert_eq!(
                            causes(&root, &summary),
                            ["refuted_name: legacy::go()"],
                            "{tag}"
                        );
                        assert_eq!(
                            get_str(&summary, "stop_reason"),
                            Some("refusal_free"),
                            "{tag}: {summary:?}"
                        );
                        assert_eq!(movers, Some(1), "{tag}: {summary:?}");
                        same_value(standard, &root, &summary, 8);
                    }
                    ("macro", "ladders") => {
                        assert_eq!(
                            get_str(&summary, "stop_reason"),
                            Some("base_verified"),
                            "{tag}: {summary:?}"
                        );
                        assert!(patch.is_empty(), "{tag}: expected empty patch:\n{patch}");
                        assert_eq!(movers, Some(0), "{tag}: {summary:?}");
                    }
                    ("plain", "ladders" | "ordinary") | ("macro", "ordinary") => {
                        assert_eq!(
                            get_str(&summary, "stop_reason"),
                            Some("refusal_free"),
                            "{tag}: {summary:?}"
                        );
                        assert_eq!(movers, Some(1), "{tag}: only mv() moves: {summary:?}");
                        assert!(!patch.contains("::legacy::operator+"), "{tag}:\n{patch}");
                        if mode_name == "ordinary" {
                            let expected_pin = if variant == "plain" {
                                "spell_rejected:operator_not_qualified_redecl"
                            } else {
                                "crossing"
                            };
                            assert_eq!(
                                pinned_by_class
                                    .and_then(|m| m.get(expected_pin))
                                    .and_then(Value::as_u64),
                                Some(1),
                                "{tag}: expected pin {expected_pin}: {summary:?}"
                            );
                        }
                        check_values_all_compilers(
                            &root,
                            standard,
                            &published(&root),
                            &root.join("src"),
                            8,
                            &format!("{tag}-post"),
                        );
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
}

/// What the four refused programs share: the macros, and an operator that is
/// declared in `legacy` and defined outside it.
const MACRO_WRITTEN_COMMON: &str = r"#define OPER operator
#define ID(x) x
#define I(...) (__VA_ARGS__)
namespace legacy { struct C { int v; }; int operator+(C a, C b); }
int legacy::operator+(C a, C b) { return a.v + b.v; }
";

/// Runs `MACRO_WRITTEN_COMMON` and `form`, a name of `legacy::operator+` that
/// the requalifier refuses with `code`, at C++17, C++20 and C++23. In both
/// modes the operator stays, `form` stays as written, and `C` moves: in the
/// engine for the refuted name (WP-884), in the ordinary mode pinned by that
/// code alone. `caller`, given the namespace that holds `C`, is a `main` appended to
/// the compiled copies where `form` has none; the program returns 7 before and
/// after.
fn check_macro_written_name(
    case: &str,
    form: &str,
    code: &str,
    caller: Option<fn(&str) -> String>,
) {
    let src = format!("{MACRO_WRITTEN_COMMON}{form}\n");
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode_name, mode) in [("engine", JUDGED), ("ordinary", ORDINARY)] {
            let tag = format!("wp814-{case}-{standard}-{mode_name}");
            let root = test_root(&tag);
            let summary = run_with_standard(&root, "40", &src, "", &[], mode, standard);
            let stop = get_str(&summary, "stop_reason");
            let census = summary.get("stayer_census").expect("stayer_census");
            let movers = get_u64(census, "movers");
            if mode_name == "engine" {
                let kept = "refuted_name: legacy::operator+(legacy::C, legacy::C)";
                assert_eq!(causes(&root, &summary), [kept], "{tag}");
            } else {
                assert_eq!(
                    get_u64(
                        census.get("pinned_by_class").expect("pinned_by_class"),
                        &format!("spell_rejected:{code}")
                    ),
                    Some(1),
                    "{tag}: expected pin {code}: {summary:?}"
                );
            }
            assert_eq!(stop, Some("refusal_free"), "{tag}: {summary:?}");
            assert_eq!(movers, Some(1), "{tag}: only C moves: {summary:?}");
            assert_eq!(get_u64(census, "stayers"), Some(1), "{tag}: {summary:?}");
            let image = fs::read_to_string(published(&root)).unwrap();
            assert!(image.contains("int legacy::operator+(::acme::C a"), "{tag}:\n{image}");
            let written = form.rsplit("legacy::").next().unwrap();
            assert!(image.contains(&format!("legacy::{written}")), "{tag}:\n{image}");
            for (text, namespace, when) in [(&src, "legacy", "pre"), (&image, "acme", "post")] {
                let main = root.join(format!("{when}.cpp"));
                let calls = caller.map(|caller| caller(namespace)).unwrap_or_default();
                fs::write(&main, format!("{text}{calls}")).unwrap();
                let tag = format!("{tag}-{when}");
                check_values_all_compilers(&root, standard, &main, &root.join("src"), 7, &tag);
            }
        }
    }
}

/// A `main` that calls the operator through the using-declaration of `ns2`.
fn call_through_ns2(namespace: &str) -> String {
    format!("int main() {{ {namespace}::C a{{3}}, b{{4}}; return ns2::operator+(a, b); }}\n")
}

/// `using legacy::OPER +;`: an object-like macro writes the keyword of a
/// using-declarator, so the keyword is no plain file token
/// (`using_operator_anchor`, `spec/landed/harness/WP-404.md`).
#[test]
fn wp814_macro_keyword_in_a_using_declarator_is_refused() {
    let _back_out = back_out::back_out();
    check_macro_written_name(
        "using-object-macro",
        "namespace ns2 { using legacy::OPER +; }",
        "operator_range_mismatch",
        Some(call_through_ns2),
    );
}

/// `using legacy::ID(operator) +;`: the keyword of a using-declarator is a macro
/// argument (`using_operator_anchor`, `spec/landed/harness/WP-404.md`).
#[test]
fn wp814_macro_argument_keyword_in_a_using_declarator_is_refused() {
    let _back_out = back_out::back_out();
    check_macro_written_name(
        "using-macro-argument",
        "namespace ns2 { using legacy::ID(operator) +; }",
        "operator_range_mismatch",
        Some(call_through_ns2),
    );
}

/// `I(legacy::ID(operator+)(a, b))`: inside one macro argument, the operator's
/// whole name is the argument of a second macro, so the name does not end where
/// the site does (`operator_anchor`, `spec/landed/harness/WP-404.md`).
#[test]
fn wp814_macro_argument_operator_name_in_a_call_is_refused() {
    let _back_out = back_out::back_out();
    check_macro_written_name(
        "call-macro-argument",
        "int main() { legacy::C a{3}, b{4}; return I(legacy::ID(operator+)(a, b)); }",
        "operator_range_mismatch",
        None,
    );
}

/// `legacy::OPER +(a, b)`: an object-like macro writes the keyword of a called
/// operator, so the keyword is no plain file token (`operator_anchor`,
/// `spec/landed/harness/WP-404.md`).
#[test]
fn wp814_macro_keyword_in_a_call_is_refused() {
    let _back_out = back_out::back_out();
    check_macro_written_name(
        "call-object-macro",
        "int main() { legacy::C a{3}, b{4}; return legacy::OPER +(a, b); }",
        "operator_keyword_unlocated",
        None,
    );
}

/// Runs `src` in the engine, then in the ordinary mode, at C++17, C++20 and
/// C++23: all `movers` declarations move, nothing is pinned, the image holds
/// `declarator`, no `legacy` is left, and the program returns `value` before and
/// after.
fn check_using_declarator_publishes(
    case: &str,
    src: &str,
    declarator: &str,
    movers: u64,
    value: i32,
) {
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode_name, mode) in [("engine", JUDGED), ("ordinary", ORDINARY)] {
            let tag = format!("wp814-{case}-{standard}-{mode_name}");
            let root = test_root(&tag);
            let summary = run_with_standard(&root, "40", src, "", &[], mode, standard);
            assert_eq!(
                get_str(&summary, "stop_reason"),
                Some("refusal_free"),
                "{tag}: {summary:?}"
            );
            let census = summary.get("stayer_census").expect("stayer_census");
            assert_eq!(get_u64(census, "movers"), Some(movers), "{tag}: {summary:?}");
            assert_eq!(get_u64(census, "stayers"), Some(0), "{tag}: {summary:?}");
            assert_eq!(
                census.get("pinned_by_class"),
                Some(&Value::Object(Vec::new())),
                "{tag}: {summary:?}"
            );
            if mode_name == "engine" {
                assert_eq!(get_u64(&summary, "alias_count"), Some(0), "{tag}: {summary:?}");
            }
            let post = published(&root);
            let image = fs::read_to_string(&post).unwrap();
            assert!(image.contains(declarator), "{tag}:\n{image}");
            assert!(!image.contains("legacy"), "{tag}:\n{image}");
            for (main, when) in [(root.join("src/m.cpp"), "pre"), (post, "post")] {
                let tag = format!("{tag}-{when}");
                check_values_all_compilers(&root, standard, &main, &root.join("src"), value, &tag);
            }
        }
    }
}

/// `using legacy::operator+;` in another namespace becomes
/// `using ::acme::operator+;` (`using_operator_anchor`).
#[test]
fn wp814_using_declarator_of_an_operator_publishes() {
    let src = r"namespace legacy { struct C { int v; }; int operator+(C a, C b); }
int legacy::operator+(C a, C b) { return a.v + b.v; }
namespace ns2 { using legacy::operator+; }
int main() { legacy::C a{3}, b{4}; return legacy::operator+(a, b); }
";
    check_using_declarator_publishes("using-operator", src, "using ::acme::operator+;", 2, 7);
}

/// `using legacy::operator""_x;` in another namespace becomes
/// `using ::acme::operator""_x;` (`using_operator_anchor`).
#[test]
fn wp814_using_declarator_of_a_literal_operator_publishes() {
    let src = r#"namespace legacy { int operator""_x(unsigned long long); }
int legacy::operator""_x(unsigned long long n) { return static_cast<int>(n) + 2; }
namespace ns2 { using legacy::operator""_x; }
int main() { return legacy::operator""_x(4) + ns2::operator""_x(3); }
"#;
    let declarator = r#"using ::acme::operator""_x;"#;
    check_using_declarator_publishes("using-literal", src, declarator, 1, 11);
}
