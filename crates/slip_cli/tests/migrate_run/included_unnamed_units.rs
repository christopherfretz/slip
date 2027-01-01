//! WP-988: a header writes an unnamed unit (a using-directive, a
//! `static_assert`, the object of an anonymous union) of an unnamed namespace,
//! and another file includes it inside a namespace opening
//! (`spec/landed/migrate/WP-988.md`). The unit is recorded in that opening and
//! its id is made with the header's file. The extract took this for an error,
//! and one such translation unit ended the whole run with `fold_error`.
use super::unplanned_reader::{apply, value_of};
use super::wp438_judge::run_to_end;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
/// [`ONE_PASS`](super::one_pass::ONE_PASS) with what these programs need.
const ENGINE: &[&str] = &[
    "--placement-assumptions",
    "--judged-control",
    "--outcome-digest",
    "only",
    "--unlisted-readonly",
];

const REG: &str = "namespace reg { int registered = 0; \
                   int add(int code) { registered += code; return code; } }";
const PART: &str = "namespace {\nusing namespace reg;\nint alpha_entry = add(1);\n}\n";
const LIST: &str = "ENTRY(alpha, 1)\nENTRY(beta, 2)\n";
/// The entries of the list where both namespaces around them have no name.
const IN_UNNAMED: [&str; 2] = [
    "legacy::proj::(anonymous namespace)::(anonymous namespace)::alpha_entry",
    "legacy::proj::(anonymous namespace)::(anonymous namespace)::beta_entry",
];

/// `body` inside `legacy::proj`, after `reg`. The program's value is 0 when the
/// objects of `body` have added `sum` before `main` starts.
fn program(body: &str, sum: i32) -> String {
    format!(
        "namespace legacy {{ namespace proj {{ {REG}\n{body}}} }}\n\
         int main() {{ return legacy::proj::reg::registered == {sum} ? 0 : 1; }}\n"
    )
}

/// The list inside an unnamed namespace, or directly in `legacy::proj`, each
/// entry in an unnamed namespace that the macro writes around `entry`.
fn listed(entry: &str, around: bool) -> String {
    let (open, close) = if around { ("namespace {\n", "}\n") } else { ("", "") };
    let define = format!("#define ENTRY(NAME, CODE) namespace {{ {entry} }}\n");
    program(&format!("{open}{define}#include \"list.h\"\n#undef ENTRY\n{close}"), 3)
}

/// The patch of a [`program`] that moves whole: its first line and its last.
fn moved_whole(main: &str) -> String {
    let n = main.lines().count();
    let lines = main.lines().map(|line| {
        if line.contains("legacy") {
            format!("-{line}\n+{}\n", line.replace("legacy", "acme"))
        } else {
            format!(" {line}\n")
        }
    });
    format!("--- m.cpp\n+++ m.cpp\n@@ -1,{n} +1,{n} @@\n{}", lines.collect::<Vec<_>>().concat())
}

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    summary: Value,
    patch: String,
}

impl Ran {
    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    /// The rules that keep a unit, each with how many it keeps.
    fn kept(&self) -> Vec<(String, u64)> {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        let Some(Value::Object(rules)) = get_field(census, "by_rule") else { panic!("{census:?}") };
        rules.iter().map(|(rule, n)| (rule.clone(), n.as_u64().unwrap())).collect()
    }

    /// The run publishes, and the program has the value 0 before and after.
    fn is_published(&self, at: &str, units: &[&str], standard: &str) {
        assert_eq!((self.code, self.stop()), (0, "refusal_free"), "{at}: {}", self.said);
        assert_eq!(value_of(&self.root, "src", units, standard), 0, "{at}");
        apply(&self.root);
        assert_eq!(value_of(&self.root, "src", units, standard), 0, "{at}: {}", self.patch);
    }
}

fn run(name: &str, standard: &str, policy: &str, main: &str, files: &[(&str, &str)]) -> Ran {
    let root = test_root(&format!("included-unnamed-{name}-{}", &standard[3..]));
    let rounds = root.join("rounds");
    let options = [ENGINE, &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let parse = (&options[..], standard);
    let (code, said, summary) = run_to_end(&root, "", main, policy, files, parse, |_| ());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    Ran { root, code, said, summary, patch }
}

#[test]
fn header_that_writes_an_unnamed_namespace_is_published() {
    let assertion = "namespace {\nstatic_assert(sizeof(int) >= 2, \"int has at least 16 bits\");\n\
                     int alpha_entry = reg::add(1);\n}\n";
    let inside = "using namespace reg;\nstatic_assert(sizeof(int) >= 2, \"16 bits\");\n";
    let around = program("namespace {\n#include \"part.h\"\nint alpha_entry = add(1);\n}\n", 1);
    let direct = program("#include \"part.h\"\n", 1);
    let twice = "namespace {\nusing namespace reg;\n}\n";
    let again = "#include \"part.h\"\n#include \"part.h\"\nint alpha_entry = add(1);\n";
    for standard in STANDARDS {
        for (name, main, part) in [
            ("directive", &direct, PART),
            ("assertion", &direct, assertion),
            ("inside", &around, inside),
            ("twice", &program(again, 1), twice),
        ] {
            let at = format!("{name} {standard}");
            let ran = run(name, standard, "", main, &[("part.h", part)]);
            // The header has no old name: its text moves with the opening around it.
            assert!(!ran.patch.contains("part.h\n"), "{at}: {}", ran.patch);
            assert!(ran.patch.contains("+namespace acme { namespace proj {"), "{at}");
            assert_eq!(ran.kept(), [], "{at}");
            ran.is_published(&at, &["m.cpp"], standard);
        }
    }
}

/// One `#include` brings in two headers with one directive each. The two have one
/// key at one span and two files, so they are two units.
#[test]
fn two_headers_of_one_include_write_two_units() {
    let other = "namespace {\nusing namespace reg;\nint beta_entry = add(2);\n}\n";
    let files = [
        ("all.h", "#include \"part.h\"\n#include \"other.h\"\n"),
        ("part.h", PART),
        ("other.h", other),
    ];
    for standard in STANDARDS {
        let ran = run("two", standard, "", &program("#include \"all.h\"\n", 3), &files);
        assert_eq!(ran.kept(), [], "{standard}");
        ran.is_published(standard, &["m.cpp"], standard);
    }
}

/// Two sources include one header inside openings of one namespace. Its unnamed
/// unit has one id, as each named entity of its unnamed namespace has: both are
/// made with the header's file.
#[test]
fn two_sources_of_one_header_have_one_unit() {
    let reg = "#pragma once\nnamespace legacy { namespace proj { namespace reg {\n\
               inline int registered = 0;\n\
               inline int add(int code) { registered += code; return code; }\n} } }\n";
    let source = |name: &str| {
        format!(
            "#include \"reg.h\"\nnamespace legacy {{ namespace proj {{\n#include \"part.h\"\n\
             int {name}() {{ return alpha_entry; }}\n}} }}\n"
        )
    };
    let main = source("of_m")
        + "namespace legacy { namespace proj { int of_b(); } }\n\
           int main() { return legacy::proj::of_m() + legacy::proj::of_b() == 2\n\
           \x20   && legacy::proj::reg::registered == 2 ? 0 : 1; }\n";
    let files = [("reg.h", reg), ("part.h", PART), ("b.cpp", &source("of_b"))];
    for standard in STANDARDS {
        let ran = run("sources", standard, "", &main, &files);
        assert_eq!(ran.kept(), [], "{standard}");
        ran.is_published(standard, &["m.cpp", "b.cpp"], standard);
    }
}

/// The unnamed namespace is written in the included header, whose `namespace {` no edit
/// touches. The opening around the `#include` moves its member. Before WP-1077 the control
/// listed the member as kept, and the digest refused this image.
#[test]
fn a_header_inside_an_opening_that_moves_moves_with_its_unnamed_namespace() {
    let main = "namespace legacy {\n#include \"part.h\"\nint g() { return f(); }\n}\n\
                int main() { return legacy::g() - 1; }\n";
    let part = "namespace {\nint f() { return 1; }\n}\n";
    for standard in STANDARDS {
        let ran = run("inside", standard, "", main, &[("part.h", part)]);
        ran.is_published(standard, &["m.cpp"], standard);
        let text = |file: &str| fs::read_to_string(ran.root.join("src").join(file)).unwrap();
        assert_eq!(text("m.cpp"), main.replace("legacy", "acme"), "{standard}");
        assert_eq!(text("part.h"), part, "{standard}");
    }
}

/// One unit whose copies end on two sides, of a header that is included in both openings.
/// Until WP-1074 the fold failed. Now each copy goes with the opening around it, also if
/// the header's unit is not local to a translation unit.
#[test]
fn copies_of_one_unit_on_two_sides_go_with_their_openings() {
    let assertion = "static_assert(sizeof(int) >= 2, \"16 bits\");\n";
    let local = format!("namespace {{\n{assertion}}}\n");
    let source = |name: &str, value: i32| {
        format!(
            "namespace legacy {{ namespace proj {{\n#include \"part.h\"\n\
             int {name}() {{ return {value}; }}\n}} }}\n"
        )
    };
    let main = source("of_m", 1) + "int main() { return legacy::proj::of_m() - 1; }\n";
    for (name, part) in [("split-shared", assertion), ("split-local", &local)] {
        let files = [("part.h", part), ("b.cpp", &source("of_b", 2))];
        let ran = run(name, "c++17", "stay legacy::proj::of_b()\n", &main, &files);
        let round = &get_field(&ran.summary, "rounds").unwrap().as_array().unwrap()[0];
        assert_eq!(get_u64(round, "unnamed_splits"), Some(1), "{name}: {}", ran.said);
        assert!(ran.patch.contains("+namespace acme { namespace proj {"), "{}", ran.patch);
        assert!(!ran.patch.contains("b.cpp"), "{name}: {}", ran.patch);
        ran.is_published(name, &["m.cpp", "b.cpp"], "c++17");
    }
}

/// The header's namespace has a name, so its units are not local to the translation
/// unit and their ids have no file. They move with the opening around the include, as
/// those of an unnamed namespace do (WP-1077). The plan held them for an opening that no
/// edit writes, and the run ended with the one reader split.
#[test]
fn unit_that_is_not_local_moves_too() {
    let part = "namespace named {\nusing namespace reg;\nstatic_assert(sizeof(int) >= 2, \"x\");\n\
                int alpha_entry = add(1);\n}\n";
    for standard in STANDARDS {
        let main = program("#include \"part.h\"\n", 1);
        let ran = run("not-local", standard, "", &main, &[("part.h", part)]);
        assert_eq!(ran.patch, moved_whole(&main), "{standard}");
        assert_eq!(ran.kept(), [], "{standard}");
        ran.is_published(standard, &["m.cpp"], standard);
    }
}

/// A list of macro calls in a header. A macro writes the braces of each entry, and the
/// opening that has the name is around the include, so the text of the list moves whole
/// with it and is not edited (WP-1077). The plan refused these braces (`macro_body`), and
/// with a line for what stays for them the run ended with no edit.
#[test]
fn macro_list_with_an_unnamed_unit_moves_whole() {
    let named = "#define ENTRY(NAME, CODE) namespace in { static_assert(CODE > 0, \"positive\"); \
                 int NAME##_entry = reg::add(CODE); }\n#include \"list.h\"\n#undef ENTRY\n";
    let directive = "using namespace reg; int NAME##_entry = add(CODE);";
    let assertion = "static_assert(CODE > 0, \"positive\"); int NAME##_entry = reg::add(CODE);";
    for standard in STANDARDS {
        for (name, main) in [
            ("list-in-unnamed", listed(directive, true)),
            ("list", listed(directive, false)),
            ("list-assertion", listed(assertion, true)),
            ("list-named", program(named, 3)),
        ] {
            let at = format!("{name} {standard}");
            let ran = run(name, standard, "", &main, &[("list.h", LIST)]);
            assert_eq!(ran.patch, moved_whole(&main), "{at}");
            assert_eq!(ran.kept(), [], "{at}");
            ran.is_published(&at, &["m.cpp"], standard);
        }
    }
}

/// What a step keeps is kept whole: one entry of the list cannot stay while the other
/// moves. With a line for each entry the run ends without an edit, as it did.
#[test]
fn macro_list_whose_entries_stay_stays_whole() {
    let directive = "using namespace reg; int NAME##_entry = add(CODE);";
    let main = listed(directive, true);
    let reg = ["legacy::proj::reg::add(int)", "legacy::proj::reg::registered"];
    let stays: Vec<_> =
        IN_UNNAMED.iter().chain(&reg).map(|entry| format!("stay {entry}\n")).collect();
    let lines = stays.concat();
    for standard in STANDARDS {
        let ran = run("list-stays", standard, &lines, &main, &[("list.h", LIST)]);
        assert_eq!((ran.code, ran.stop()), (0, "base_verified"), "{standard}: {}", ran.said);
        assert_eq!(ran.patch, "", "{standard}");
        assert_eq!(ran.kept(), [("S3:policy".to_owned(), 4)], "{standard}");
        assert_eq!(value_of(&ran.root, "src", &["m.cpp"], standard), 0, "{standard}");
    }
}

/// Two programs with no such unit. That of one source has the patch it had. In the list
/// the opening around the include moves, and no cut is made around the include and no
/// name is written in the macro any more (WP-1077).
#[test]
fn program_with_no_included_unnamed_unit_keeps_its_patch() {
    for standard in STANDARDS {
        for (name, main, files) in [
            (
                "same-list",
                listed("int NAME##_entry = reg::add(CODE);", true),
                &[("list.h", LIST)][..],
            ),
            ("same-source", program(PART, 1), &[]),
        ] {
            let ran = run(name, standard, "", &main, files);
            assert_eq!(ran.patch, moved_whole(&main), "{name} {standard}");
            ran.is_published(standard, &["m.cpp"], standard);
        }
    }
}

/// Two macros write the braces of a namespace that moves whole, inside an opening of the
/// file (`spec/migrate.md` §4.3). Only the opening around it has the old name, so the
/// macros keep their text and hold nothing (`macro_body`).
#[test]
fn braces_that_macros_write_inside_an_opening_hold_nothing() {
    let main = "#define OPEN namespace a {\n#define CLOSE }\nnamespace legacy {\nOPEN\n\
                int one() { return 1; }\nCLOSE\n}\n\
                int main() { return legacy::a::one() - 1; }\n";
    let root = test_root("included-unnamed-macro-braces");
    let options = (&["--judged-control", "--outcome-digest", "only"][..], "c++23");
    let (code, said, summary) = run_to_end(&root, "3", main, "", &[], options, |_| ());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let ran = Ran { root, code, said, summary, patch };
    assert_eq!(ran.kept(), [], "{}", ran.said);
    assert_eq!(ran.patch, moved_whole(main));
    ran.is_published("macro braces", &["m.cpp"], "c++23");
}
