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
