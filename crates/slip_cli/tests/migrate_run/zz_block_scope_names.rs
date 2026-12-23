//! Site ladders publish a block-scope name of another entity. Each test
//! asserts the wanted result.
use super::block_scope_names::{LL, run};

/// `g` is indeterminate for a reason that has nothing to do with the directive.
#[test]
fn zz_a_directive_in_an_indeterminate_function_is_not_published() {
    let mut wrong = Vec::new();
    for (tag, function) in [
        ("vla", "void g(int n) { int a[n]; using namespace sys; }"),
        ("bound", "void g(int n) { (void)sizeof(int[n]); using namespace sys; }"),
        (
            "enum",
            "enum class K { k }; template<class T> void g() { using enum K; using namespace sys; }",
        ),
        (
            "requires",
            "template<class T> requires ([] { using namespace sys; return true; }()) void g();",
        ),
        ("enumerator", "enum Q { q = [] { using namespace sys; return 7; }() };"),
    ] {
        let source = format!(
            "namespace llvm {{\nnamespace sys {{ inline int f() {{ return 7; }} }}\nnamespace w {{\n\
             namespace msys {{ inline int f() {{ return 9; }} }}\n{function}\n}}\n}}\nint main() {{ return 7; }}\n"
        );
        let files = [("m.cpp", source.as_str())];
        let ran = run(&format!("zz-ind-{tag}"), LL, &files, None, true);
        if ran.published() && ran.image("m.cpp").contains("using namespace msys;") {
            wrong.push(tag);
        }
    }
    assert!(wrong.is_empty(), "published with llvm::w::msys named: {wrong:?}");
}

/// The same with a value. The directive rebinds a comparison in the body,
/// not an operator in the bound: the image returns 50.
#[test]
fn zz_a_rebound_comparison_beside_an_array_bound_is_not_published() {
    let source = "struct E { int v; };\nnamespace llvm {\nnamespace sys { inline bool operator==(E, E) { return true; } }\n\
        namespace w {\nnamespace msys { inline bool operator==(E, E) { return false; } }\n\
        inline int g(int n) { int a[n]; using namespace sys; struct L { E e; bool operator==(const L&) const = default; }; \
        return L{} == L{} ? 7 : 50; }\n}\n}\nint main() { return llvm::w::g(3); }\n";
    // `run` asserts that a published image returns 7.
    run("zz-ind-value", LL, &[("m.cpp", source)], None, true);
}

/// No policy: every owned member moves. A dependency opens the old namespace,
/// the directive keeps naming it, and the image returns 50.
#[test]
fn zz_a_directive_left_at_a_dependency_s_part_is_not_published() {
    let dep = "#pragma once\nnamespace llvm { namespace sys { struct Dep { }; } }\n";
    let source = "#include \"dep.h\"\nstruct E { int v; };\n\
        namespace fb { template<class T> bool operator==(const T&, const T&) { return false; } }\n\
        namespace llvm { namespace sys { inline bool operator==(E, E) { return true; } } }\n\
        int g() { using namespace fb; using namespace llvm::sys; \
        struct L { E e; bool operator==(const L&) const = default; }; return L{} == L{} ? 7 : 50; }\n\
        int main() { return g(); }\n";
    run("zz-dep", LL, &[("dep.h", dep), ("m.cpp", source)], None, true);
}

/// The directive stands in a closure that only a type holds. The closure is
/// callable through the type, so the wrong nominee changes the result.
#[test]
fn zz_a_directive_in_a_closure_of_a_type_is_not_published() {
    const CLOSURE: &str =
        "decltype([] { using namespace fb; using namespace sys; return E{} == E{} ? 7 : 50; })";
    let mut wrong = Vec::new();
    for (tag, declared, call) in [
        ("local-base", "", "struct L : # { }; return L{}();"),
        (
            "local-base-argument",
            "template<class F> struct W { int m() { return F{}(); } };",
            "struct L : W<#> { }; return L{}.m();",
        ),
        (
            "local-field-pointer",
            "template<class F> int call(void (*)(F*)) { return F{}(); }",
            "struct L { void (*p)(#*); }; return call(L{}.p);",
        ),
        (
            "alias-function-pointer",
            "using P = void (*)(#*); template<class F> int call(void (*)(F*)) { return F{}(); }",
            "return call(P{});",
        ),
        (
            "alias-member-pointer",
            "struct S; using P = int (S::*)(#*);\n\
             template<class F> int call(int (S::*)(F*)) { return F{}(); }",
            "return call(P{});",
        ),
        (
            "variable-function-pointer",
            "inline void (*p)(#*) = nullptr; template<class F> int call(void (*)(F*)) { return F{}(); }",
            "return call(p);",
        ),
        (
            "argument-function-type",
            "template<class> struct W; template<class F> struct W<int(F)> { int m() { return F{}(); } };\n\
             using A = W<int(#)>;",
            "return A{}.m();",
        ),
        (
            "return-function-pointer",
            "template<class F> int call(void (*)(F*)) { return F{}(); }\n\
             inline auto o() -> void (*)(#*) { return nullptr; }",
            "return call(o());",
        ),
    ] {
        let source = format!(
            "struct E {{ int v; }};\n\
             namespace fb {{ template<class T> constexpr bool operator==(const T&, const T&) {{ return false; }} }}\n\
             namespace llvm {{\nnamespace sys {{ constexpr bool operator==(E, E) {{ return true; }} }}\nnamespace w {{\n\
             namespace msys {{ constexpr bool operator==(E, E) {{ return false; }} }}\n{declared}\n\
             inline int g() {{ {call} }}\n}}\n}}\nint main() {{ return llvm::w::g(); }}\n"
        )
        .replace('#', CLOSURE);
        let files = [("m.cpp", source.as_str())];
        for ladders in [false, true] {
            // `run` asserts that the image, if there is one, returns 7 too.
            if std::panic::catch_unwind(|| {
                run(&format!("zz-type-{tag}"), LL, &files, None, ladders)
            })
            .is_err()
            {
                wrong.push((tag, ladders));
            }
        }
    }
    assert!(wrong.is_empty(), "the image returns 50 (tag, ladders): {wrong:?}");
}

/// The same directive where no value depends on it: it still names another
/// namespace, which the brief says is not published.
#[test]
fn zz_a_directive_in_a_closure_measured_by_a_type_is_not_published() {
    let mut wrong = Vec::new();
    for (tag, declaration) in [
        ("static-assert", "static_assert(sizeof(#) == 1);"),
        ("alignas", "struct alignas(sizeof(#) * 8) S { };"),
        ("enumerator", "enum class Q { q = sizeof(#) };"),
        ("enum-base", "enum Q : decltype(#{}()) { q };"),
        ("specialization", "template<class T> struct W { }; template<> struct W<#> { };"),
        ("instantiation", "template<class T> struct W { }; template struct W<#>;"),
        (
            "partial",
            "template<class T, int> struct W { }; template<class T> struct W<T, sizeof(#)> { };",
        ),
    ] {
        let declaration =
            declaration.replace('#', "decltype([] { using namespace sys; return 7; })");
        let source = format!(
            "namespace llvm {{\nnamespace sys {{ inline int f() {{ return 7; }} }}\nnamespace w {{\n\
             namespace msys {{ inline int f() {{ return 9; }} }}\n{declaration}\n}}\n}}\nint main() {{ return 7; }}\n"
        );
        let files = [("m.cpp", source.as_str())];
        let ran = run(&format!("zz-measured-{tag}"), LL, &files, None, true);
        if ran.published() && ran.image("m.cpp").contains("using namespace msys;") {
            wrong.push(tag);
        }
    }
    assert!(wrong.is_empty(), "published with llvm::w::msys named: {wrong:?}");
}

/// Two assertions with the same text have one key. Their nominee units
/// collide, so the wrong directive has an `indeterminate` row alone.
#[test]
fn zz_a_directive_in_a_repeated_assertion_is_not_published() {
    let assertion = "static_assert([] { using namespace sys; return true; }());";
    let source = format!(
        "namespace llvm {{\nnamespace sys {{ inline int f() {{ return 7; }} }}\nnamespace w {{\n\
         namespace msys {{ inline int f() {{ return 9; }} }}\n{assertion}\n{assertion}\n}}\n}}\nint main() {{ return 7; }}\n"
    );
    let files = [("m.cpp", source.as_str())];
    let ran = run("zz-repeated-assertion", LL, &files, None, true);
    assert!(
        !(ran.published() && ran.image("m.cpp").contains("using namespace msys;")),
        "published with llvm::w::msys named"
    );
}
