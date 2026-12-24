//! WP-622. Declarations of one function in different scopes have default
//! arguments of their own ([dcl.fct.default]/4), so a call that moves can
//! take another one than before (`spec/landed/digest-kinds/WP-622.md`). A
//! program returns the same before and after, with Clang and with GCC, and
//! with equal defaults nothing is held back.
use super::wp463_ladders::rows;
use super::wp571_split::migrate_flags;
use super::wp622_c_linkage::{MODES, STANDARDS, gcc};
use super::*;

/// Migrates each of `programs` (its name, `dep/d.h`, `m.cpp`, and whether
/// the whole of `legacy` must have moved), each returning `code`.
fn right_or_nothing(programs: &[(&str, String, String, bool)], code: i32) {
    for (name, dep, main, moves) in programs {
        let main = format!("#include \"dep/d.h\"\n{main}");
        for standard in STANDARDS {
            for (mode, options) in MODES {
                let tag = format!("wp622-{name}-{}-{mode}", &standard[5..]);
                let files = [("dep/d.h", dep.as_str())];
                let run = migrate_flags(&[standard], &tag, &main, &files, "", options);
                assert_eq!(run.code, code, "{tag}: {:?}", run.summary);
                if *moves {
                    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                    let moved = run.patch.contains("\n-namespace legacy")
                        && !run.patch.contains("\n namespace legacy");
                    assert!(moved, "{tag}: {}", run.patch);
                }
                if let Some(codes) = gcc(&run, &tag, standard, &["m.cpp"]) {
                    assert_eq!(codes, [code; 2], "{tag}: {}", run.patch);
                }
            }
        }
    }
}

/// The root declares `c` with the default 7, the destination with `other`.
fn two(other: i32, inner: &str) -> String {
    let (open, close) = if inner.is_empty() { ("", "") } else { (inner, " }") };
    format!(
        "extern \"C\" int c(int = 7);\n\
         namespace acme {{ {open}extern \"C\" int c(int = {other}); }}{close}\n"
    )
}

/// digest-kinds §7, "Which default a call uses": the moved call finds the
/// destination's declaration. It returned 5 for 7, and was published.
#[test]
fn wp622_a_moved_call_keeps_its_default_argument() {
    let body = "extern \"C\" int c(int v) { return v; }\n";
    for (other, moves) in [(5, false), (7, true)] {
        let global = format!(
            "{body}namespace legacy {{ int g() {{ return c(); }} }}\n\
             int main() {{ return legacy::g(); }}\n"
        );
        let inner = format!(
            "{body}namespace legacy {{ namespace d {{ inline int g() {{ return c(); }} }} }}\n\
             int main() {{ return legacy::d::g(); }}\n"
        );
        let template = format!(
            "{body}namespace legacy {{ template <class T> int g(T) {{ return c(); }} }}\n\
             int main() {{ return legacy::g(1); }}\n"
        );
        let programs = [
            (&*format!("default-global-{other}"), two(other, ""), global, moves),
            (&*format!("default-inner-{other}"), two(other, "namespace d { "), inner, moves),
            (&*format!("default-template-{other}"), two(other, ""), template, moves),
        ];
        right_or_nothing(&programs, 7);
    }
}

/// A default that is evaluated at the call, `__builtin_LINE()`, against a
/// value and against itself. The call is on line 3.
#[test]
fn wp622_a_source_location_default_is_a_default_of_its_own() {
    let main = "extern \"C\" int c(int v) { return v; }\n\
                namespace legacy { int g() { return c(); } }\nint main() { return legacy::g(); }\n";
    let programs = [("line-value", "5", false), ("line-line", "__builtin_LINE()", true)].map(
        |(name, other, moves)| {
            let dep = format!(
                "extern \"C\" int c(int = __builtin_LINE());\n\
                 namespace acme {{ extern \"C\" int c(int = {other}); }}\n"
            );
            (name, dep, main.to_owned(), moves)
        },
    );
    right_or_nothing(&programs, 3);
}

/// The default the call takes, not the one the unit of `c` writes, names a
/// variable that moves, holds a closure, or calls the function itself.
#[test]
fn wp622_a_default_that_names_what_moves() {
    let programs = [
        ("default-name", "legacy::k"),
        ("default-closure", "[] { return 6; }()"),
        ("default-nested", "::c(5) + 1"),
    ]
    .map(|(name, other)| {
        let main = format!(
            "extern \"C\" int c(int v) {{ return v; }}\n\
             namespace legacy {{ inline constexpr int k = 6; }}\n\
             namespace other {{ extern \"C\" int c(int = {other}); }}\n\
             namespace legacy {{ int g() {{ return other::c(); }} }}\n\
             int main() {{ return legacy::g(); }}\n"
        );
        (name, "extern \"C\" int c(int = 7);\n".to_owned(), main, true)
    });
    right_or_nothing(&programs, 6);
}

/// No C language linkage: a declaration at block scope has a default
/// argument of its own, and one that names a local type and a static.
#[test]
fn wp622_a_block_scope_default_argument() {
    let dep = "#pragma once\n".to_owned();
    let two = "namespace legacy {\nint c(int v = 5) { return v; }\n\
               int g() { int c(int = 7); return c(); }\nint h() { return c(); }\n}\n\
               int main() { return legacy::g() * 10 + legacy::h(); }\n";
    right_or_nothing(&[("default-block", dep.clone(), two.to_owned(), true)], 75);
    let local = "namespace legacy {\nint c(int v = 5) { return v; }\n\
                 int g() {\n  enum E { a = 7 };\n  static int s = 2;\n\
                 \x20 int c(int = a + int(sizeof(s)));\n  return c();\n}\n}\n\
                 int main() { return legacy::g(); }\n";
    right_or_nothing(&[("default-block-local", dep, local.to_owned(), true)], 11);
}

/// digest §4.3, "Numbering an owner": two namespaces, each with a closure as
/// its default argument. The call that takes the second has the number of
/// its closure, so its reader is decided. The other two modes find no place
/// for a declarator with a closure in it, and publish nothing.
#[test]
fn wp622_closures_as_default_arguments_of_two_namespaces() {
    let main = "namespace legacy { extern \"C\" int hv(int a = [] { return 5; }());\n\
                int g() { return hv(); } }\n\
                namespace other { extern \"C\" int hv(int a = [] { return 7; }());\n\
                int h() { return hv(); } }\n\
                namespace legacy { extern \"C\" int hv(int a) { return a; } }\n\
                int main() { return legacy::g() * 10 + other::h(); }\n";
    for standard in STANDARDS {
        for (mode, options) in MODES {
            let tag = format!("wp622-default-closures-{}-{mode}", &standard[5..]);
            let run = migrate_flags(&[standard], &tag, main, &[], "", options);
            assert_eq!(run.code, 57, "{tag}: {:?}", run.summary);
            if mode == "ladders" {
                assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                assert!(run.patch.contains("+namespace acme"), "{tag}: {}", run.patch);
                let last = rows(&run.summary, "rounds").last().unwrap();
                let gate = get_field(last, "publication").unwrap();
                assert_eq!(get_u64(gate, "unverified"), Some(0), "{tag}: {gate:?}");
            } else {
                assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
            }
            if let Some(codes) = gcc(&run, &tag, standard, &["m.cpp"]) {
                assert_eq!(codes, [57; 2], "{tag}: {}", run.patch);
            }
        }
    }
}
