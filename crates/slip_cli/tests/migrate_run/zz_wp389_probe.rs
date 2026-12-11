//! Review probes for WP-389 (an instantiated definition with no text takes its
//! pattern's segment). Each case runs `slip migrate run` (`legacy` to `acme`)
//! over `own.h` and `a.cpp` with a template kept and movers beside it in the
//! same opening, so the root is renamed with wraps, and judges the image with
//! Clang and `slip verify` when the run changed files.
use super::*;

fn zz_case(tag: &str, own: &str, a: &str, policy: &str) {
    let (root, summary, _pins) = wp378_run_in(tag, own, a, None, policy);
    let Some(Value::Array(frozen)) = get_field(&summary, "frozen_observers") else { panic!() };
    assert!(frozen.is_empty(), "{tag}: frozen {summary:?}");
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!() };
    for r in rounds {
        assert_eq!(get_u64(r, "h_violation"), Some(0), "{tag}: {summary:?}");
    }
    let patch = wp389_judge(tag, &root);
    eprintln!(
        "{tag}: {:?} {:?}\n{patch}",
        get_str(&summary, "stop_reason"),
        get_str(&summary, "plan_state")
    );
}

/// Hidden friend, member function definition and static member of an
/// instantiation used from a mover in the same opening.
#[test]
fn zz_wp389_friend_member_fn_and_static_from_a_mover() {
    let own = "#pragma once\nnamespace legacy {\n\
        template<class T> struct R { static int h; int f(); friend int g(R) { return 2; } };\n\
        template<class T> int R<T>::h = 0;\n\
        template<class T> int R<T>::f() { return h; }\n\
        struct G {};\n\
        inline int m() { R<G> r; return g(r) + R<G>::h + r.f(); }\n}\n";
    let a = "#include \"own.h\"\nint user() { return legacy::m() + legacy::R<legacy::G>::h; }\n";
    zz_case("zz389-friend", own, a, "stay legacy::R\n");
}

/// A nested class's static member and an enumerator of an instantiation.
#[test]
fn zz_wp389_nested_class_static_and_enumerator() {
    let own = "#pragma once\nnamespace legacy {\n\
        template<class T> struct R { struct I { static int k; }; enum E { e0, e1 }; };\n\
        template<class T> int R<T>::I::k = 0;\n\
        struct G {};\n\
        inline int m() { return R<G>::I::k + R<G>::e1; }\n}\n";
    let a = "#include \"own.h\"\nint user() { return legacy::m() + legacy::R<int>::I::k; }\n";
    zz_case("zz389-nested", own, a, "stay legacy::R\n");
}

/// The `Chrono` shape: a nested namespace's template kept, its static member
/// instantiated by use from a mover.
#[test]
fn zz_wp389_nested_namespace_unit_by_use() {
    let own = "#pragma once\nnamespace legacy {\nnamespace detail {\n\
        template<class P> struct unit { static const char value[]; };\n\
        template<class P> const char unit<P>::value[] = \"s\";\n}\n\
        struct G {};\n\
        inline const char* m() { return detail::unit<G>::value; }\n}\n";
    let a = "#include \"own.h\"\nint user() { return legacy::m()[0] + legacy::detail::unit<int>::value[0]; }\n";
    zz_case("zz389-chrono", own, a, "stay legacy::detail::unit\n");
}

/// The `PassManager` shape: a class directive in `a.cpp`'s own opening instantiates a
/// kept template whose static member is defined in `own.h`.
#[test]
fn zz_wp389_class_directive_beside_a_mover() {
    let own = "#pragma once\nnamespace legacy {\n\
        template<class T> struct P { static int key; int f() { return key; } };\n\
        template<class T> int P<T>::key;\n\
        struct G {};\n}\n";
    let a = "#include \"own.h\"\nnamespace legacy {\ntemplate struct P<G>;\n\
        int m() { return P<G>().f(); }\n}\nint user() { return legacy::m(); }\n";
    zz_case("zz389-classdir", own, a, "stay legacy::P\n");
}

/// The template moves and its argument stays: the instance's pattern is in a
/// mover run.
#[test]
fn zz_wp389_template_moves_argument_stays() {
    let own = "#pragma once\nnamespace legacy {\n\
        template<class T> struct R { static int h; };\n\
        template<class T> int R<T>::h = 0;\n\
        struct G {};\n\
        inline int m() { return R<G>::h; }\n}\n";
    let a = "#include \"own.h\"\nint user() { return legacy::m() + legacy::R<legacy::G>::h; }\n";
    zz_case("zz389-tmoves", own, a, "stay legacy::G\n");
}
