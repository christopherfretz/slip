//! Probes of the review of WP-800.
use super::wp438_judge::run_with_standard;
use super::*;

const ZZ: [&[&str]; 3] = [&[], &["--site-ladders"], &["--judged-control"]];

/// A block-scope declaration of a function that nothing else declares. On main
/// too the run ends with `internal error: … reported movers, … covered`.
#[test]
fn zz_a_block_scope_declaration_does_not_stop_the_run() {
    let main = "namespace legacy { inline int f() { int g(); return 1; } }
int main() { return legacy::f(); }
";
    for (i, o) in ZZ.iter().enumerate() {
        for std in ["c++17", "c++20", "c++23"] {
            let root = test_root(&format!("zz-wp800-block-scope-{i}-{std}"));
            run_with_standard(&root, "", main, "", &[], o, std);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            assert!(patch.contains("+namespace acme { inline int f() { int g();"), "{patch}");
        }
    }
}

/// Two programs in one run. The destination of the first has a template `pick`
/// that drops out; `f` calls `pick` in a default argument of a block-scope
/// declaration. The second is a right reader with no such call. Main refuses
/// the first and publishes the second; here the run ends with the internal
/// error and publishes neither.
#[test]
fn zz_a_block_scope_declaration_does_not_stop_the_other_readers() {
    let first = r#"#include "dep/one.h"
namespace legacy { namespace one {
struct A { char c; };
constexpr int pick(const A &, long) { return 1; }
inline int f() { int g(int = pick(A{}, 1)); return 1; }
} }
int main() { return legacy::one::f(); }
"#;
    let second = "namespace legacy { namespace two {
struct A { char c; };
constexpr int pick(const A &, long) { return 1; }
inline int f() { return pick(A{}, 1); }
} }
int main() { return legacy::two::f(); }
";
    let one = "#pragma once
namespace acme { namespace one {
template <bool> struct when { };
template <> struct when<true> { using type = int; };
template <class T, class = typename when<sizeof(T) == 99>::type>
constexpr int pick(const T &, int) { return 2; }
} }
";
    for (i, o) in ZZ.iter().enumerate() {
        for std in ["c++17", "c++20", "c++23"] {
            let root = test_root(&format!("zz-wp800-two-readers-{i}-{std}"));
            let additional = [("dep/one.h", one), ("n.cpp", second)];
            run_with_standard(&root, "", first, "", &additional, o, std);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            assert!(patch.contains("n.cpp") && patch.contains("m.cpp"), "{patch}");
        }
    }
}

/// The spec sentence of this change (`spec/migrate.md`, kind 4) says that a
/// function whose body declares `int g();` stays when `g` is defined in no file
/// of the run. It stays only if `g` is used: here it is not, or only in an
/// unevaluated operand, and `f` moves. The last row uses it, and `f` stays.
#[test]
fn zz_a_body_that_declares_a_function_no_file_defines() {
    let second = "namespace legacy { inline int h() { return 1; } }
int k() { return legacy::h(); }
";
    for (name, value, moves) in
        [("unused", "1", true), ("unevaluated", "sizeof(g()) == 4", true), ("used", "g()", false)]
    {
        let main = format!(
            "namespace legacy {{ inline int f() {{ int g(); return {value}; }} }}
int main() {{ return legacy::f(); }}
"
        );
        for (i, o) in ZZ.iter().enumerate() {
            for std in ["c++17", "c++20", "c++23"] {
                let root = test_root(&format!("zz-wp800-no-file-{name}-{i}-{std}"));
                run_with_standard(&root, "", &main, "", &[("n.cpp", second)], o, std);
                let patch = fs::read_to_string(root.join("final.patch")).unwrap();
                assert!(patch.contains("n.cpp"), "{name}: {patch}");
                assert_eq!(patch.contains("m.cpp"), moves, "{name}: {patch}");
            }
        }
    }
}

/// A function template whose body declares a function that stays. The template
/// should stay and the other reader move. The run ends without a summary, on main
/// too: `declared: no unit: no unit of the pre-images has a unit id`.
#[test]
fn zz_a_template_that_declares_a_function_that_stays() {
    let main = "namespace legacy { template <class T> int f(T t) { int g(T); return g(t); } }
int main() { return legacy::f(1); }
";
    let second = "namespace legacy { inline int h() { return 1; } }
int k() { return legacy::h(); }
";
    let root = test_root("zz-wp800-template-stays");
    run_with_standard(&root, "", main, "", &[("n.cpp", second)], &[], "c++17");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("n.cpp") && !patch.contains("m.cpp"), "{patch}");
}
