//! WP-988: a header writes an unnamed unit (a using-directive, a
//! `static_assert`, the object of an anonymous union) of an unnamed namespace,
//! and another file includes it inside a namespace opening
//! (`spec/landed/migrate/WP-988.md`). The unit is recorded in that opening and
//! its id is made with the header's file. The extract took this for an error,
//! and one such translation unit ended the whole run with `fold_error`.
use super::conflict_list::{at, items, what};
use super::conflict_resolutions::file;
use super::unplanned_reader::{apply, value_of};
use super::wp438_judge::run_to_end;
use super::wp571_split::listed_first;
use super::*;
use std::collections::BTreeSet;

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

/// The run of a list whose opening is not written. The `entries` stay for it, so the
/// first run publishes nothing and proposes a line for each (WP-980). This is the run
/// with these lines.
fn declared(name: &str, standard: &str, main: &str, entries: &[&str]) -> Ran {
    let files = [("list.h", LIST)];
    let tag = format!("included-unnamed-{name}-{}", &standard[3..]);
    let (_, lines) = listed_first(standard, &tag, main, &files, "", ENGINE, entries);
    let proposed: BTreeSet<_> = lines.lines().collect();
    let stays: Vec<_> = entries.iter().map(|entry| format!("stay {entry}")).collect();
    assert_eq!(proposed, stays.iter().map(String::as_str).collect(), "{tag}");
    run(name, standard, &lines, main, &files)
}

#[test]
fn header_that_writes_an_unnamed_namespace_is_published() {
    // digest unknown, `StayInUnnamedNamespace`: see WP-1064.
    let _judge = one_pass::by_compiler();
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
    // digest unknown, `StayInUnnamedNamespace`: see WP-1064.
    let _judge = one_pass::by_compiler();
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
    // digest unknown, `StayInUnnamedNamespace`: see WP-1064.
    let _judge = one_pass::by_compiler();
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
/// unit and their ids have no file. The run ends as it did, with the one reader split.
#[test]
fn unit_that_is_not_local_ends_as_before() {
    let part = "namespace named {\nusing namespace reg;\nstatic_assert(sizeof(int) >= 2, \"x\");\n\
                int alpha_entry = add(1);\n}\n";
    for standard in STANDARDS {
        let main = program("#include \"part.h\"\n", 1);
        let ran = run("not-local", standard, "", &main, &[("part.h", part)]);
        assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{standard}: {}", ran.said);
        let split = "/src/m.cpp:10\nblocked by split kept_via\n";
        assert!(ran.said.contains(split), "{standard}: {}", ran.said);
        assert_eq!(ran.patch, "", "{standard}");
    }
}

/// A list of macro calls in a header. The braces that a macro writes in a header
/// are not edited (`macro_body`), so the text of each entry stays. An entry finds `reg`
/// through its directive, so `reg` stays with it, and an assertion gets no wrap. The first
/// run publishes nothing and lists the openings. Once what stays for them is declared, all
/// of it stays, and the run ends without a refusal. The directive itself holds nothing
/// (WP-1074): with one the run ended so before, without a line.
#[test]
fn macro_list_with_an_unnamed_unit_stays_whole() {
    let named = "#define ENTRY(NAME, CODE) namespace in { static_assert(CODE > 0, \"positive\"); \
                 int NAME##_entry = reg::add(CODE); }\n#include \"list.h\"\n#undef ENTRY\n";
    let directive = "using namespace reg; int NAME##_entry = add(CODE);";
    let assertion = "static_assert(CODE > 0, \"positive\"); int NAME##_entry = reg::add(CODE);";
    let all_named: &[(&str, u64)] = &[("S3:policy", 4)];
    let reg = ["legacy::proj::reg::add(int)", "legacy::proj::reg::registered"];
    let in_list = [
        "legacy::proj::(anonymous namespace)::alpha_entry",
        "legacy::proj::(anonymous namespace)::beta_entry",
    ];
    let found_by = |entries: [&'static str; 2]| [entries, reg].concat();
    let no_wrap: &[(&str, u64)] = &[("-:stay_not_honoured", 2), ("S3:policy", 2)];
    let in_named = ["legacy::proj::in::alpha_entry", "legacy::proj::in::beta_entry"];
    for standard in STANDARDS {
        for (name, main, entries, kept) in [
            ("list-in-unnamed", listed(directive, true), found_by(IN_UNNAMED), all_named),
            ("list", listed(directive, false), found_by(in_list), all_named),
            ("list-assertion", listed(assertion, true), IN_UNNAMED.to_vec(), no_wrap),
            ("list-named", program(named, 3), in_named.to_vec(), no_wrap),
        ] {
            let at_name = format!("{name} {standard}");
            let first = run(&format!("{name}-listed"), standard, "", &main, &[("list.h", LIST)]);
            let list = json::parse(file(&first.root, "conflicts.json").as_bytes()).unwrap();
            let listed: Vec<_> = items(&list).iter().map(|item| (what(item), at(item))).collect();
            let opening = ["spelling", "opening_not_written", "gap", "refused"];
            assert_eq!(listed, [1, 2].map(|line| (opening, ("list.h", line, 1))), "{at_name}");
            for item in items(&list) {
                assert_eq!(get_str(item, "message"), Some("macro_body"), "{at_name}: {item:?}");
            }
            let ran = declared(name, standard, &main, &entries);
            assert_eq!((ran.code, ran.stop()), (0, "base_verified"), "{at_name}: {}", ran.said);
            assert_eq!(ran.patch, "", "{at_name}");
            let kept: Vec<_> = kept.iter().map(|&(rule, n)| (rule.to_owned(), n)).collect();
            assert_eq!(ran.kept(), kept, "{at_name}");
            assert_eq!(value_of(&ran.root, "src", &["m.cpp"], standard), 0, "{at_name}");
        }
    }
}

/// The patches of two programs with no such unit, byte for byte as they were.
#[test]
fn program_with_no_included_unnamed_unit_keeps_its_patch() {
    // digest unknown, `StayInUnnamedNamespace`: see WP-1064.
    let _judge = one_pass::by_compiler();
    let moved = "--- m.cpp\n+++ m.cpp\n";
    for standard in STANDARDS {
        let main = listed("int NAME##_entry = reg::add(CODE);", true);
        let ran = declared("same-list", standard, &main, &IN_UNNAMED);
        assert_eq!(ran.patch, format!("{moved}{SAME_LIST}"), "{standard}");
        ran.is_published(standard, &["m.cpp"], standard);
        let ran = run("same-source", standard, "", &program(PART, 1), &[]);
        assert_eq!(ran.patch, format!("{moved}{SAME_SOURCE}"), "{standard}");
        ran.is_published(standard, &["m.cpp"], standard);
    }
}

const SAME_LIST: &str = r#"@@ -1,8 +1,16 @@
-namespace legacy { namespace proj { namespace reg { int registered = 0; int add(int code) { registered += code; return code; } }
+namespace acme { namespace proj { namespace reg { int registered = 0; int add(int code) { registered += code; return code; } }
 namespace {
-#define ENTRY(NAME, CODE) namespace { int NAME##_entry = reg::add(CODE); }
+#define ENTRY(NAME, CODE) namespace { int NAME##_entry = ::acme::proj::reg::add(CODE); }
+
+}}} namespace legacy { namespace proj { namespace {
+
+#line 4
 #include "list.h"
+
+}}} namespace acme { namespace proj { namespace {
+
+#line 5
 #undef ENTRY
 }
 } }
-int main() { return legacy::proj::reg::registered == 3 ? 0 : 1; }
+int main() { return acme::proj::reg::registered == 3 ? 0 : 1; }
"#;

const SAME_SOURCE: &str = r"@@ -1,7 +1,7 @@
-namespace legacy { namespace proj { namespace reg { int registered = 0; int add(int code) { registered += code; return code; } }
+namespace acme { namespace proj { namespace reg { int registered = 0; int add(int code) { registered += code; return code; } }
 namespace {
 using namespace reg;
 int alpha_entry = add(1);
 }
 } }
-int main() { return legacy::proj::reg::registered == 1 ? 0 : 1; }
+int main() { return acme::proj::reg::registered == 1 ? 0 : 1; }
";
