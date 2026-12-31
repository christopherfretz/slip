//! The operand of a feature test (`__has_attribute(format)`) is no use of the
//! name, so it does not refuse the rename of an entity with the same letters
//! (`spec/landed/verify/WP-1079.md`). What is written is built and run. The
//! program is reduced from real code. Work package WP-1079.

use slip_model::json::Value;

use super::wp957::{End, Run, report};
use super::{Tree, proc, run_bounded};

const STD: &str = "gnu++23";
const TO: (&str, &str) = ("clang::format", "format_clang");
const KIND: &[&str] = &["--kind", "namespace", "--free-in", "llvm"];

/// A reader with keys that the front end leaves undecided; it returns 3. The
/// renamed namespace is written at each `@`.
const PROGRAM: &str = "#include <memory>\n#include <string>\n\
    namespace clang {\nnamespace @ {\nstruct Style { std::string name = \"abc\"; };\n\
    inline std::unique_ptr<Style> make() { return std::make_unique<Style>(); }\n}\n}\n\
    namespace llvm {}\n";
const MAIN: &str = "int main() { return static_cast<int>(clang::@::make()->name.size()); }\n";

const DIRECTIVE: &str = "a directive names it";
const MACRO: &str = "a macro has the name";
const WRITTEN: &str = "a feature test asks for a token of the rename";
const UNTOLD: &str = "the preprocessing record does not say what became of the name";

/// `head` before the program, with the namespace called `name`.
fn text(head: &str, name: &str) -> String {
    format!("{head}{}", format!("{PROGRAM}{MAIN}").replace('@', name))
}

fn end_of(name: &str, head: &str) -> End {
    let text = text(head, "format");
    let files = [("src/a.cpp", text.as_str())];
    let name = format!("wp1079-{name}");
    Run { name: &name, std: STD, files: &files, rename: TO, more: KIND, ..Run::default() }.end()
}

fn feature_tests(row: &Value) -> u64 {
    row.get("feature_test").unwrap().as_u64().unwrap()
}

/// The rule decides the reader, exactly the namespace is renamed, `count`
/// operands are counted, and the image returns what the source does.
#[track_caller]
fn accepted(name: &str, head: &str, count: u64) -> End {
    let end = end_of(name, head);
    end.released();
    end.written();
    assert_eq!(end.t.read("src/a.cpp"), text(head, "format_clang"), "{name}");
    assert_eq!(feature_tests(end.row()), count, "{name}: {:?}", end.out);
    let line = format!("\n  operand of a feature test: {count}\n");
    assert_eq!(end.out.stdout.contains(&line), count > 0, "{name}: {:?}", end.out);
    let before = Tree::new(&format!("wp1079-{name}-before"));
    before.write("src/a.cpp", &text(head, "format"));
    for t in [&before, &end.t] {
        let out = Run { name: "built", std: STD, ..Run::default() }.links(t);
        assert_eq!(out.code(), Some(0), "{name}: {out:?}");
        assert_eq!(run_bounded(proc::built(&t.path("m"))).code(), Some(3), "{name}");
    }
    end
}

/// The rule refuses the reader for this alone, and nothing is written.
#[track_caller]
fn refused(name: &str, head: &str, why: &str, of: &str) {
    let end = end_of(name, head);
    end.unreleased();
    assert!(end.keys() > 0, "{name}: {:?}", end.out);
    assert_eq!(end.condition("records"), ["fails", why, of], "{name}: {:?}", end.out);
}

/// `#if <condition>` around a macro.
fn asks(condition: &str) -> String {
    format!("#if {condition}\n#define PRINTF_LIKE 1\n#endif\n")
}

// Test (a).
#[test]
fn wp1079_the_operand_of_has_attribute() {
    let head = format!("#if defined(__has_attribute)\n{}#endif\n", asks("__has_attribute(format)"));
    accepted("attribute", &head, 1);
}

// Test (b).
#[test]
fn wp1079_a_scoped_attribute() {
    accepted("scoped", &asks("__has_cpp_attribute(gnu::format)"), 1);
}

#[test]
fn wp1079_the_operand_of_has_builtin() {
    accepted("builtin", &asks("__has_builtin(format)"), 1);
}

// Test (c).
#[test]
fn wp1079_an_operand_that_a_macro_makes() {
    let head = format!("#define ATTR format\n{}", asks("__has_attribute(ATTR)"));
    accepted("made", &head, 1);
}

#[test]
fn wp1079_a_macro_of_the_name_before_the_test_is_refused() {
    let head = format!("#define format other\n{}#undef format\n", asks("__has_attribute(format)"));
    refused("macro", &head, MACRO, "format");
}

// Test (d).
#[test]
fn wp1079_a_condition_on_a_macro_of_the_name_is_refused() {
    refused("ifdef", "#ifdef format\n#endif\n", DIRECTIVE, "format");
    refused("defined", &asks("defined(format)"), DIRECTIVE, "format");
}

/// The operand is counted, and the same word beside it still refuses.
#[test]
fn wp1079_a_condition_beside_a_feature_test_is_refused() {
    refused("beside", &asks("__has_attribute(format) && defined(format)"), DIRECTIVE, "format");
}

// Test (e).
#[test]
fn wp1079_the_new_name_as_the_operand() {
    accepted("new", &asks("__has_attribute(format_clang)"), 1);
}

// Test (f).
#[test]
fn wp1079_a_feature_test_in_a_header_of_two_readers() {
    let header = |name: &str| {
        format!("#pragma once\n{}{}", asks("__has_attribute(format)"), PROGRAM.replace('@', name))
    };
    let a = |name: &str| format!("#include \"h.h\"\n{}", MAIN.replace('@', name));
    let b = |name: &str| {
        format!(
            "#include \"h.h\"\nbool named() {{ return !clang::{name}::make()->name.empty(); }}\n"
        )
    };
    let t = Tree::new("wp1079-two");
    t.write("src/h.h", &header("format"));
    t.write("src/a.cpp", &a("format"));
    t.write("src/b.cpp", &b("format"));
    t.db(&["src/a.cpp", "src/b.cpp"]);
    t.write("cdb.json", &t.read("cdb.json").replace("c++17", STD));
    let plan = t.plan("store");
    let mut args = vec!["rename", "--plan", &plan, "--from", TO.0, "--to", TO.1];
    args.extend(["--owned", "src", "--store", "store", "--report", "report.json", "--write"]);
    args.extend(KIND);
    let out = t.slip(&args);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(out.has_line("decided by records: 2, of which fresh_name: 2 readers"), "{out:?}");
    let report = report(&t);
    let rows = report.get("fresh_name").unwrap().as_array().unwrap();
    assert_eq!(rows.iter().map(feature_tests).collect::<Vec<_>>(), [1, 1], "{out:?}");
    assert_eq!(t.read("src/h.h"), header("format_clang"));
    assert_eq!(t.read("src/a.cpp"), a("format_clang"));
    assert_eq!(t.read("src/b.cpp"), b("format_clang"));
}

// Test (g).
#[test]
fn wp1079_a_function_like_macro_of_the_name_is_refused() {
    let head = "#define format(x) x\nint v = format(3);\n#undef format\n";
    refused("invoked", head, MACRO, "format");
}

/// The rename writes the argument that also is the operand: the image asks
/// another question than the source.
#[test]
fn wp1079_an_operand_that_the_rename_writes_is_refused() {
    let head = "#define OPEN(n) namespace n { inline int known() { return __has_attribute(n); }\n\
                namespace clang { OPEN(format) } }\n";
    let end = end_of("written", head);
    end.unreleased();
    assert_eq!(end.condition("records"), ["fails", WRITTEN, "format_clang"], "{:?}", end.out);
}

/// §3, a limit: a macro makes the name of the test.
#[test]
fn limit_wp1079_an_operand_of_a_test_whose_name_a_macro_makes() {
    let head = format!("#define H __has_attribute\n{}", asks("H(format)"));
    refused("named", &head, DIRECTIVE, "format");
}

/// §3, a limit: a macro makes the operand of a test that is written in the
/// argument of another macro.
#[test]
fn limit_wp1079_a_made_operand_of_a_test_in_an_argument() {
    let made = asks("W(__has_attribute(ATTR))");
    let head = format!("#define W(x) x\n#define ATTR format\n{made}");
    refused("argument", &head, UNTOLD, "format");
}

/// §5, a limit: the front end defines every feature test of its list, whatever
/// compiler the database names, so it never reads the fallback below, and the
/// operand is no use of the name for it. A compiler without `__has_feature` reads
/// the fallback, where the operand is the namespace: it does not build what is
/// written here. This pins today's answer and runs no compiler.
#[test]
fn limit_other_compiler_wp1079_a_fallback_for_a_feature_test() {
    let text = |name: &str| {
        "#include <cstdio>\n#include <memory>\n#include <string>\n\
         #ifndef __has_feature\n#define __has_feature(x) clang::x::on\n#endif\n\
         namespace clang { namespace @ {\n\
         struct Style { std::string name = \"abc\"; };\n\
         inline std::unique_ptr<Style> make() { return std::make_unique<Style>(); }\n\
         inline constexpr int on = 7;\n} }\nnamespace llvm {}\n\
         int main() { std::printf(\"%d %d\", \
         static_cast<int>(clang::@::make()->name.size()), \
         static_cast<int>(__has_feature(format))); }\n"
            .replace('@', name)
    };
    let source = text("format");
    let files = [("src/a.cpp", source.as_str())];
    let run = Run { name: "wp1079-other-compiler", std: STD, files: &files, ..Run::default() };
    let end = Run { rename: TO, more: KIND, ..run }.end();
    end.released();
    end.written();
    assert_eq!(end.t.read("src/a.cpp"), text("format_clang"));
    assert_eq!(feature_tests(end.row()), 1, "{:?}", end.out);
    assert!(end.out.has_line("  operand of a feature test: 1"), "{:?}", end.out);
}
