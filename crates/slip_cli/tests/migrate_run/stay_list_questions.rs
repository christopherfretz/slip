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
        (
            "plain-asm",
            "asm(\".globl other\"); int f() { return 4; }",
            "int main() { return legacy::f(); }\n",
        ),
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
        let causes = ["Changed a.cpp:9", "digest_different a.cpp:9"];
        assert_eq!(refuses(tag, policy, &source, SPELLS_A), causes, "{tag}");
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
    assert_eq!(refuses("collides", "stay legacy::f\n", source, ""), ["digest_unknown a.cpp:5"]);
}

/// §1. An `asm` in the namespace names the symbol of a function that moves. The image does
/// not link, and it is the text that refuses it.
#[test]
fn wp1037_an_asm_that_names_what_moves_is_refused() {
    let source = "namespace legacy { asm(\".globl _ZN6legacy1fEv\"); int f() { return 4; } }\n\
                  int main() { return legacy::f(); }\n";
    assert_eq!(refuses("asm-names", "", source, ""), ["digest_unknown"]);
}

/// Texts in which the assembler makes the symbol of `legacy::f` of pieces, for `al`.
const MAKES_THE_SYMBOL: [(&str, &str); 2] = [
    ("irp", r#"asm(".globl al\n.irp p,legacy\n.set al, _ZN6\\p\\()1fEv\n.endr");"#),
    (
        "macro",
        r#"asm(".macro bind ns, len\n.globl al\n.set al, _ZN\\len\\ns\\()1fEv\n.endm\nbind legacy, 6");"#,
    ),
];
const CALLS_AL: &str = "extern \"C\" int al();\nint main() { return al(); }\n";

/// §1. The assembler makes the name of a function that moves, so no text spells it. The
/// image does not link. The `asm` is in the namespace, and nothing says whether it moves.
#[test]
fn wp1037_an_asm_in_the_namespace_that_makes_a_name_is_refused() {
    for (tag, text) in MAKES_THE_SYMBOL {
        let source = format!("namespace legacy {{ int f() {{ return 4; }}\n{text} }}\n{CALLS_AL}");
        let root = test_root(&format!("stay-list-makes-{tag}"));
        let rounds = root.join("rounds");
        let options = ["--rounds-dir", rounds.to_str().unwrap()];
        let ended = wp343_migrate(&root, "c++20", &[("a.cpp", &source)], &["a.cpp"], &options);
        let (main, program) = (root.join("src/a.cpp"), root.join("program"));
        assert_eq!(clang_runs_standard("c++20", &main, &program, None), 4, "{tag}");
        assert_eq!(causes_of(&root, &ended), ["digest_unknown"], "{tag}");
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        let reasons = get_field(&summary, "digest_unknown_reasons").and_then(Value::as_array);
        let reasons = reasons.unwrap().iter().map(|of| get_str(of, "reason").unwrap());
        let reasons: Vec<_> = reasons.collect();
        let [reason] = reasons[..] else { panic!("{tag}: {reasons:?}") };
        assert!(reason.contains("moves: ContentKeyed"), "{tag}: {reason}");
    }
}

/// `legacy::f` moves in `source` and is published. The program returned 4. Gives what
/// the image returns, or what the linker says if it does not link.
fn publishes_unseen(tag: &str, source: &str) -> Result<Option<i32>, String> {
    let root = test_root(&format!("stay-list-unseen-{tag}"));
    let (code, said) = wp343_migrate(&root, "c++20", &[("a.cpp", source)], &["a.cpp"], &[]);
    assert_eq!(code, 0, "{tag}: {said}");
    let (main, program) = (root.join("src/a.cpp"), root.join("program"));
    assert_eq!(clang_runs_standard("c++20", &main, &program, None), 4, "{tag}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("\n+namespace acme { int f() { return 4; }"), "{tag}: {patch}");
    let mut link = oracle::oracle().link();
    link.arg("-std=c++20").arg("-ivfsoverlay").arg(root.join("vfs.json"));
    let linked = link.arg(&main).arg("-o").arg(&program).output().unwrap();
    if !linked.status.success() {
        return Err(String::from_utf8_lossy(&linked.stderr).into_owned());
    }
    Ok(proc::program(&program).status().unwrap().code())
}

/// [`publishes_unseen`], and the image does not link: the `asm` still makes the old symbol,
/// and the reference to it is strong.
fn publishes_what_does_not_link(tag: &str, source: &str) {
    let said = publishes_unseen(tag, source).unwrap_err();
    assert!(said.contains("legacy::f()"), "{tag}: {said}");
}

/// [`publishes_unseen`], and the image links and returns 9 where the program returned 4: the
/// reference to the old symbol is weak, so `al` is null.
fn publishes_what_returns_another_value(tag: &str, source: &str) {
    assert_eq!(publishes_unseen(tag, source), Ok(Some(9)), "{tag}");
}

/// Returns 9 where `al` is null.
const CALLS_WEAK_AL: &str = "extern \"C\" int al() __attribute__((weak));\n\
                             int main() { return al ? al() : 9; }\n";

/// A name that the assembler composes is not seen by the text check at global scope:
/// decided a stated limit (§1). A strong reference to the old name then fails to link. A
/// weak one, as through `.weakref`, links and reads null, and the image returns another
/// value.
#[test]
fn known_limit_asm_composed_name_at_global_scope() {
    for (tag, text) in MAKES_THE_SYMBOL {
        let source = format!("namespace legacy {{ int f() {{ return 4; }} }}\n{text}\n{CALLS_AL}");
        publishes_what_does_not_link(tag, &source);
    }
    let weak = r#"asm(".irp p,legacy\n.weakref al, _ZN6\\p\\()1fEv\n.endr");"#;
    let source = format!("namespace legacy {{ int f() {{ return 4; }} }}\n{weak}\n{CALLS_WEAK_AL}");
    publishes_what_returns_another_value("irp-weak", &source);
}

/// The `asm` in the namespace only uses a macro that one at global scope defines, so its own
/// text makes no name: decided a stated limit (§1), with the same two ends. A strong
/// reference to the old name fails to link. With a weak one the program returns 4 and its
/// image 9.
#[test]
fn known_limit_asm_in_the_namespace_uses_a_macro_of_global_scope() {
    let defines = r#"asm(".macro bind ns, len\n.globl al\n.set al, _ZN\\len\\ns\\()1fEv\n.endm");"#;
    let source = format!(
        "{defines}\nnamespace legacy {{ int f() {{ return 4; }} asm(\"bind legacy, 6\"); }}\n{CALLS_AL}"
    );
    publishes_what_does_not_link("macro-of-global", &source);

    let defines = r#"asm(".macro bind ns, len\n.weakref al, _ZN\\len\\ns\\()1fEv\n.endm");"#;
    let source = format!(
        "{defines}\nnamespace legacy {{ int f() {{ return 4; }} asm(\"bind legacy, 6\"); }}\n{CALLS_WEAK_AL}"
    );
    publishes_what_returns_another_value("macro-of-global-weak", &source);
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
