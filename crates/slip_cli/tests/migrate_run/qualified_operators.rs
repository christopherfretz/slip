//! Explicit qualified operator expressions (WP-766): engine, ladders and
//! ordinary runs across operator calls, `<<`, rooted `::ns::operator==`,
//! address-of, user-defined literal operators, dependent template arguments,
//! macro arguments, member/allocation/conversion forms (`()`, `[]`, `->`,
//! `new[]`/`delete[]`, qualified conversion target), inline namespaces,
//! staying read-only operators, trivia preservation, and wrong twins with
//! competing overloads (destination, inline namespace, using-declaration).

use std::fs;
use std::path::Path;

use super::built::with_linker;
use super::wp438_judge::run_with_standard;
use super::wp571_split::LADDERS;
use super::wp584_compilers::published;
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

/// C++20/23 qualified `operator<=>` and `operator co_await` expressions plus
/// braced-temporary arguments (`C{C{}}`) publish cleanly in the engine.
#[test]
fn wp766_cxx20_spaceship_co_await_and_braced_temporaries() {
    let src = r"namespace legacy {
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
    // Guaranteed copy elision in C++20/23: C{C{}} has v=2; r1=4, r2=0, r3=3 => 7.
    for standard in ["c++20", "c++23"] {
        let tag = format!("wp766-cxx20-{standard}");
        let root = test_root(&tag);
        let summary = run_with_standard(&root, "40", src, "", &[], JUDGED, standard);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        assert!(patch.contains("acme::operator+("), "{tag}:\n{patch}");
        assert!(patch.contains("acme::operator<=>("), "{tag}:\n{patch}");
        assert!(patch.contains("acme::operator co_await("), "{tag}:\n{patch}");
        assert_eq!(get_u64(&summary, "alias_count"), Some(0), "{tag}:\n{patch}");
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

/// Wrong twins: when the destination namespace already has a competing
/// `operator+` (in a read-only dependency, an owned reopening, an inline
/// namespace, or brought in by a using-declaration) that is a better match or
/// ambiguous (both non-dependent and inside a template), NO mode may publish
/// an image with a changed value or build error.
#[test]
fn wp766_wrong_twins_with_destination_operator_never_change_value() {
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
        ("better-inline-ns", inline_dep, better_src),
        ("better-using-decl", using_dep, better_src),
        ("better-owned-dest", "", owned_dest_src),
    ] {
        for (mode_name, mode) in [("engine", JUDGED), ("ladders", LADDERS), ("ordinary", ORDINARY)]
        {
            let tag = format!("wp766-wrong-{case_name}-{mode_name}");
            let root = test_root(&tag);
            let extra: &[(&str, &str)] = if dep.is_empty() { &[] } else { &[("dep/ro.h", dep)] };
            let summary = run_with_standard(&root, "40", src, "", extra, mode, "c++20");
            // Pre-image value is always 7 on Clang, GCC 13, and GCC 14.
            check_values_all_compilers(
                &root,
                "c++20",
                &root.join("src/m.cpp"),
                &root.join("src"),
                7,
                &format!("{tag}-pre"),
            );
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            if patch.is_empty() {
                assert_ne!(
                    get_str(&summary, "stop_reason"),
                    Some("refusal_free"),
                    "{tag}: empty patch with refusal_free: {summary:?}"
                );
            } else {
                let post = published(&root);
                check_values_all_compilers(
                    &root,
                    "c++20",
                    &post,
                    &root.join("src"),
                    7,
                    &format!("{tag}-post"),
                );
            }
        }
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

/// Trivia inside a qualified operator expression is not rewritten (comment is
/// never dropped): the engine refuses the unedited spelling, holds the file,
/// and publishes nothing (`base_verified`, empty patch).
#[test]
fn wp766_qualified_operator_expr_with_trivia_refuses() {
    let src = r"namespace legacy {
struct C { int v; };
inline int operator+(C a, C b) { return a.v + b.v; }
}
int main() { return legacy::operator /*keep*/ +(legacy::C{3}, legacy::C{4}); }
";
    let tag = "wp766-expr-trivia";
    let root = test_root(tag);
    let summary = run_with_standard(&root, "40", src, "", &[], JUDGED, "c++20");
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert!(patch.is_empty(), "{patch}");
}
