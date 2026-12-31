//! `spec/landed/migrate/WP-1037.md`: what the front end is told of a `using enum`, of an
//! `asm`, and of a function with C linkage that another namespace declares first. Each
//! program returns 4 before the move.
use super::wp567_member_qualifier::refused_whole;
use super::wp630_known_base::{both_gcc, migrated_with};
use super::*;

const APART: &str = "// apart\n// apart\n";

/// The one pass publishes the image of `source`, in which `added` are the lines that
/// change. The program returns 4 before and after, with Clang and each GCC of the host.
/// Gives the report of `slip verify`.
fn publishes(
    tag: &str,
    standard: &str,
    policy: &str,
    source: &str,
    dependency: &str,
    added: &[&str],
) -> Value {
    let tag = format!("stay-list-{tag}-{standard}");
    let policies = test_root(&format!("{tag}-policy"));
    let file = policies.join("policy");
    fs::write(&file, policy).unwrap();
    let options = ["--policy", file.to_str().unwrap()];
    let (patch, report, summary, values) =
        migrated_with(&both_gcc(), &tag, standard, &options, source, dependency);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    let lines = patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++"));
    assert_eq!(lines.map(|l| &l[1..]).collect::<Vec<_>>(), added, "{tag}");
    assert_eq!(values.len(), 2, "{tag}: the program and its image");
    assert!(values.iter().flatten().all(|&value| value == 4), "{tag}: {values:?}");
    report
}

/// [`publishes`] where all of `legacy` moves, and each line that names it changes.
fn moves_whole(tag: &str, standard: &str, source: &str, dependency: &str) {
    let moved = source.replace("legacy", "acme");
    let changed = source.lines().zip(moved.lines()).filter(|(old, new)| old != new);
    let added: Vec<_> = changed.map(|(_, new)| new).collect();
    publishes(tag, standard, "", source, dependency, &added);
}

/// The causes for which the one pass refuses the program and writes nothing.
fn refuses(tag: &str, policy: &str, source: &str, dependency: &str) -> Vec<String> {
    let tag = format!("stay-list-{tag}");
    let policies = test_root(&format!("{tag}-policy"));
    let file = policies.join("policy");
    fs::write(&file, policy).unwrap();
    let options = ["--policy", file.to_str().unwrap()];
    let files = [("a.cpp", source), ("dep/dep.h", dependency)];
    refused_whole(&tag, "c++20", &files, &options, Some(4))
}

/// §1. A `using enum` and an `asm` that move with their namespace.
#[test]
fn wp1037_a_using_enum_and_an_asm_move_with_their_namespace() {
    let main = "int main() { return static_cast<int>(legacy::a); }\n";
    for (tag, body, main) in [
        ("scoped", "enum class E { a = 4 }; using enum E;", main),
        ("plain", "enum E { a = 4 }; using enum E;", main),
        ("asm", "asm(\"\"); int f() { return 4; }", "int main() { return legacy::f(); }\n"),
    ] {
        let source = format!("namespace legacy {{ {body} }}\n{main}");
        for standard in ["c++20", "c++23"] {
            moves_whole(tag, standard, &source, "");
        }
    }
}

/// The enumeration, a `using enum` beside `f`, and `g`, each in a part of its own. A
/// global `a` is 7.
fn in_three_parts(g: &str) -> String {
    format!(
        "#include \"dep/dep.h\"\ninline constexpr int a = 7;\n\
         namespace legacy {{ enum class E {{ a = 4 }}; }}\n{APART}\
         namespace legacy {{ using enum E; int f() {{ return 0; }} }}\n{APART}\
         namespace legacy {{ int g() {{ return {g}; }} }}\n\
         int main() {{ return legacy::g() + legacy::f(); }}\n"
    )
}

/// The read-only macro whose text spells the enumerator, which no edit can respell.
const SPELLS_A: &str = "#pragma once\n#define A static_cast<int>(a)\n";

/// §1. The `using enum` stays and `g`, which finds the enumerator through it, moves. A name
/// that can be respelled is, and the image is right.
#[test]
fn wp1037_a_name_found_through_a_using_enum_that_stays_is_respelled() {
    let source = in_three_parts("static_cast<int>(a)");
    let added = [
        "namespace acme { enum class E { a = 4 }; }",
        "namespace legacy { using enum ::acme::E; int f() { return 0; } }",
        "namespace acme { int g() { return static_cast<int>(::legacy::a); } }",
        "int main() { return acme::g() + legacy::f(); }",
    ];
    publishes("respelled", "c++20", "stay legacy::f\n", &source, SPELLS_A, &added);
}

/// §1. The same where a macro spells the name, so that the image finds the global `a` and
/// returns 7. The front end is not told that the `using enum` stays, and the image is
/// refused all the same, by the name. So it is where the `using enum` moves away from a `g`
/// that stays. Without the global `a` the name finds nothing.
#[test]
fn wp1037_a_name_that_loses_its_using_enum_is_refused() {
    let source = in_three_parts("A");
    let wrong = source
        .replace("namespace legacy { enum", "namespace acme { enum")
        .replace("using enum E", "using enum ::acme::E")
        .replace("namespace legacy { int g", "namespace acme { int g")
        .replace("legacy::g", "acme::g");
    let root = test_root("stay-list-wrong-image");
    fs::create_dir(root.join("dep")).unwrap();
    fs::write(root.join("dep/dep.h"), SPELLS_A).unwrap();
    fs::write(root.join("a.cpp"), wrong).unwrap();
    let returned = clang_runs_standard("c++20", &root.join("a.cpp"), &root.join("program"), None);
    assert_eq!(returned, 7, "the image that is refused");

    let alone = source.replace("inline constexpr int a = 7;\n", "\n");
    for (tag, policy) in [
        ("stays", "stay legacy::f\n"),
        ("moves", "stay legacy::g\n"),
        ("moves-alone", "stay legacy::g\nstay legacy::E\n"),
    ] {
        assert_eq!(refuses(tag, policy, &source, SPELLS_A), ["Changed a.cpp:9"], "{tag}");
        let causes = refuses(&format!("{tag}-unfound"), policy, &alone, SPELLS_A);
        assert_eq!(causes, ["sema_undeclared_var_use dep/dep.h:2"], "{tag}");
    }
}

/// §1. Known limit: the image is right and is refused. `acme` has an `a` of its own, and the
/// `using enum` stays. The front end takes it along and finds two `a` in `acme`.
#[test]
fn wp1037_limit_a_using_enum_that_stays_collides_in_the_target() {
    let source = "namespace acme { int a() { return 9; } }\n\
                  namespace legacy { enum class E { a = 4 }; }\n// apart\n// apart\n\
                  namespace legacy { using enum E; int f() { return 0; } }\n\
                  int main() { return static_cast<int>(legacy::a) + legacy::f(); }\n";
    let image =
        source.replace("legacy { enum", "acme { enum").replace("enum E;", "enum ::acme::E;");
    let root = test_root("stay-list-right-image");
    fs::write(root.join("a.cpp"), image).unwrap();
    let returned = clang_runs_standard("c++20", &root.join("a.cpp"), &root.join("program"), None);
    assert_eq!(returned, 4, "the image that is refused");
    assert_eq!(refuses("collides", "stay legacy::f\n", source, ""), ["digest_unknown"]);
}

/// §1. An `asm` in the namespace names the symbol of a function that moves. The image does
/// not link, and it is the text that refuses it.
#[test]
fn wp1037_an_asm_that_names_what_moves_is_refused() {
    let source = "namespace legacy { asm(\".globl _ZN6legacy1fEv\"); int f() { return 4; } }\n\
                  int main() { return legacy::f(); }\n";
    assert_eq!(refuses("asm-names", "", source, ""), ["digest_unknown"]);
}

/// `app::f` tells whether `legacy::cf` can be called with one argument.
const ASKS: &str = "namespace app { template <class T> int f(T t) \
     { if constexpr (requires { legacy::cf(t); }) return 3; else return 4; } }\n\
     int main() { return app::f(1); }\n";
const ADDS: &str = "namespace legacy { extern \"C\" int cf(int x, int y) { return x + y; } }\n";

/// §2. `cf` has C linkage, and a read-only namespace declares it first. The declaration in
/// `legacy` moves.
#[test]
fn wp1037_a_c_linkage_function_first_declared_elsewhere_moves() {
    let one = "namespace legacy { extern \"C\" int cf(int x) { return x; } }\n\
               int main() { return legacy::cf(4); }\n";
    let sum = format!("{ADDS}int main() {{ return legacy::cf(1, 3); }}\n");
    let asked = format!("{ADDS}{ASKS}");
    for (tag, dependency, body) in [
        ("redeclared", "namespace acme { extern \"C\" int cf(int); }", one),
        ("no-default", "namespace acme { extern \"C\" int cf(int, int); }", &asked),
        ("default-unused", "namespace acme { extern \"C\" int cf(int, int = 3); }", &sum),
        ("elsewhere", "namespace lib { extern \"C\" int cf(int, int = 3); }", &asked),
    ] {
        let dependency = format!("#pragma once\n{dependency}\n");
        let source = format!("#include \"dep/dep.h\"\n{body}");
        moves_whole(&format!("c-{tag}"), "c++20", &source, &dependency);
    }
    // Both namespaces declare it in the header. That of `legacy` stays, with its name.
    let dependency = "#pragma once\nnamespace acme { extern \"C\" int cf(int); }\n\
                      namespace legacy { extern \"C\" int cf(int); }\n";
    let source = "#include \"dep/dep.h\"\nextern \"C\" int cf(int x) { return x; }\n\
                  namespace legacy { int g() { return 0; } }\n\
                  int main() { return legacy::cf(4); }\n";
    let added = ["namespace acme { int g() { return 0; } }"];
    publishes("c-both", "c++20", "", source, dependency, &added);
}

/// §2. The declaration in `acme` has a default argument, so `acme::cf(t)` is valid where
/// `legacy::cf(t)` is not, and the image returns 3. The digest says so.
#[test]
fn wp1037_a_default_argument_of_the_target_refuses_a_c_linkage_function() {
    let dependency = "#pragma once\nnamespace acme { extern \"C\" int cf(int, int = 3); }\n";
    let minimal = format!("#include \"dep/dep.h\"\n{ADDS}{ASKS}");
    let apart = format!(
        "#include \"dep/dep.h\"\n{ADDS}// apart\n{ASKS}{APART}\
         namespace legacy {{ int unrelated() {{ return 0; }} }}\n"
    );
    for (tag, source, line) in [("minimal", minimal, 3), ("apart", apart, 4)] {
        let causes = refuses(&format!("c-default-{tag}"), "", &source, dependency);
        let expected = ["DerivedChanged", "digest_different"].map(|k| format!("{k} a.cpp:{line}"));
        assert_eq!(causes, expected, "{tag}");
    }
}
