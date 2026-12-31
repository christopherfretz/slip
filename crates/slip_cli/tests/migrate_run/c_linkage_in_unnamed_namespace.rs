//! WP-991: a function or a variable with C language linkage that is declared in
//! an unnamed namespace (`spec/landed/migrate/WP-991.md`). It has external
//! linkage, so it is one entity for every file that declares it, and its unit id
//! has no file. With a file in the id the fold did not find the unit and refused the
//! plan.
//!
//! The declaration has no definition under `--from`, and it stayed for that until
//! WP-1075 (`spec/landed/migrate/WP-1075.md`): a caller that moved got a path to it. No
//! namespace is in its symbol, so it moves now and the callers keep their text. The
//! digest judges every program here.
//!
//! Every run of this module goes through [`run_with`], which has the property of the
//! package: a program that the build before it published is published ([`BEFORE`]).
use super::conflict_list::{items, what};
use super::one_pass::{ONE_PASS, by_compiler};
use super::unplanned_reader::{apply, value_of};
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "gnu++23"];
const ENGINE: &[&str] = &["--placement-assumptions", "--unlisted-readonly"];

const BLOCK: &str = "extern \"C\" {\nint ext_count_(int);\n}\n";
const USE: &str = "int use() { return ext_count_(3); }\n";
const DEFINITION: &str = "extern \"C\" int ext_count_(int x) { return x; }\n";
const MAIN: &str = "int main() { return legacy::proj::run(); }\n";

const VIA: &str = "inline int via() { return ext_count_(3); }\n";
/// The same function, declared at global scope.
const GLOBAL: &str = "extern \"C\" int ext_count_(int);\n";
const UNITS: &[&str] = &["m.cpp", "b.cpp", "c.cpp"];

/// Every program of this module, and whether the build before WP-991 published it.
/// The ends are those of a run of these programs with that build.
const BEFORE: &[(&str, bool)] = &[
    ("block", false),
    ("nested", false),
    ("single", false),
    ("undefined", false),
    ("two", false),
    ("header", false),
    ("global-first", true),
    ("c-header-first", true),
    ("read-only-first", true),
    ("variable-first", true),
    ("first-elsewhere", true),
    ("first-in-the-parent", true),
    ("written-path", true),
    ("default-argument", true),
    ("nested-block", true),
    ("caller-in-the-block", true),
    ("moving-pointer", true),
    ("moving-char", true),
    ("moving-long", true),
    ("read-only-reader", true),
    ("two-calls", true),
    ("every-use", true),
    ("every-use-in-a-header", true),
    ("no-path", true),
    ("own-one", true),
    ("own-both", true),
    ("variable", false),
    ("beside", false),
    ("destination", false),
    ("destination-long", false),
    ("other", false),
    ("body", false),
    ("kept-char", true),
    ("kept-long", true),
    ("outside", false),
    ("direct", true),
    ("uncalled", true),
    ("ordinary", true),
    ("handler", true),
    ("first", true),
    ("macro-body", true),
    ("macro-argument", true),
    ("stringized-argument", true),
    ("macro-for-the-name", true),
    ("dependent-call", true),
    ("using-declaration", true),
    ("kept-overload", true),
    ("declared-beside-too", true),
    ("macro-body-step", true),
    ("macro-argument-step", true),
    ("stringized-argument-step", true),
    ("macro-for-the-name-step", true),
    ("dependent-call-step", true),
    ("using-declaration-step", true),
    ("kept-overload-step", true),
    ("caller-alone", true),
];
/// Published by that build, and an item of the list since WP-1075. The digest refused it
/// before too, since the function stayed in an unnamed namespace.
const TURNED: &[&str] = &["caller-alone"];

/// `before`, then `unnamed` in an unnamed namespace of `legacy::proj` that
/// follows `near`, and a function `run` that calls `use`.
fn program(before: &str, near: &str, unnamed: &str, after: &str) -> String {
    format!(
        "{before}namespace legacy::proj {{\n{near}namespace {{\n{unnamed}}}\n\
         int run() {{ return use(); }}\n}}\n{after}{MAIN}"
    )
}

/// A header with the block in an unnamed namespace and then `via`, which is or has an
/// inline function `via()`. `m.cpp` reads it, and `b.cpp` reads it after `first`.
fn header(near: &str, unnamed: &str, via: &str, first: &str) -> [(&'static str, String); 3] {
    let header = format!(
        "#pragma once\nnamespace legacy::proj {{\n{near}namespace {{\n{unnamed}}}\n{via}}}\n"
    );
    let main = format!(
        "#include \"h.h\"\nnamespace legacy::proj {{ int of_b(); \
         int run() {{ return via() + of_b(); }} }}\n{MAIN}"
    );
    let b = format!(
        "{first}#include \"h.h\"\nnamespace legacy::proj {{ int of_b() {{ return via(); }} }}\n"
    );
    [("m.cpp", main), ("h.h", header), ("b.cpp", b)]
}

/// [`run_with`] for the files of [`header`], `definition` in a source of its own, and `more`.
fn run_header(
    name: &str,
    standard: &str,
    policy: &str,
    [main, h, b]: &[(&'static str, String); 3],
    definition: &str,
    more: &[(&str, &str)],
) -> Ran {
    let own = [(h.0, &*h.1), (b.0, &*b.1), ("c.cpp", definition)];
    run_with(name, standard, policy, &main.1, &[&own[..], more].concat())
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

    /// Every unit that stays, with its rule.
    fn stayers(&self) -> Vec<(&str, &str)> {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        rows(census, "rows")
            .iter()
            .map(|row| (get_str(row, "name").unwrap(), get_str(row, "rule").unwrap()))
            .collect()
    }

    /// Nothing stays, and no edit touches a line with the C function or variable, except
    /// for the name of the opening on it: no use gets a path, and no opening is cut around
    /// the block.
    fn all_moves(&self, at: &str) {
        assert_eq!(self.stayers(), [], "{at}: {}", self.patch);
        let of = |sign: char, root: &str| -> Vec<String> {
            let lines = self.patch.lines().filter_map(|line| line.strip_prefix(sign));
            lines.filter(|line| line.contains("ext_")).map(|l| l.replace(root, "")).collect()
        };
        assert_eq!(of('-', "namespace legacy"), of('+', "namespace acme"), "{at}: {}", self.patch);
        assert!(!self.patch.contains("namespace legacy::proj { namespace {"), "{}", self.patch);
    }

    /// The run publishes, and the program has `value` before and after.
    fn is_published(&self, at: &str, units: &[&str], standard: &str, value: i32) {
        assert_eq!((self.code, self.stop()), (0, "refusal_free"), "{at}: {}", self.said);
        assert_eq!(value_of(&self.root, "src", units, standard), value, "{at}");
        apply(&self.root);
        assert_eq!(value_of(&self.root, "src", units, standard), value, "{at}: {}", self.patch);
    }
}

fn run(name: &str, standard: &str, main: &str, files: &[(&str, &str)]) -> Ran {
    run_with(name, standard, "", main, files)
}

fn run_with(name: &str, standard: &str, policy: &str, main: &str, files: &[(&str, &str)]) -> Ran {
    let version = standard.rsplit('+').next().unwrap();
    let root = test_root(&format!("c-linkage-unnamed-{name}-{version}"));
    let rounds = root.join("rounds");
    let options = [ONE_PASS, ENGINE, &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let parse = (&options[..], standard);
    let (code, said, summary) = run_to_end(&root, "", main, policy, files, parse, |_| ());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let ran = Ran { root, code, said, summary, patch };
    let known = BEFORE.iter().find(|(program, _)| *program == name);
    let (_, published) = known.unwrap_or_else(|| panic!("{name}: no end of the build before"));
    if *published && !TURNED.contains(&name) {
        let end = (ran.code, ran.stop());
        assert_eq!(end, (0, "refusal_free"), "{name} {standard} was published: {}", ran.said);
    }
    ran
}

/// The declaration moves with its opening, and the caller keeps its text. Before WP-1075
/// the declaration stayed, and the call got the path `legacy::proj::ext_count_`.
#[test]
fn declared_function_moves_with_its_caller() {
    let nested = program("", "", &[BLOCK, USE].concat(), DEFINITION)
        .replace("namespace legacy::proj {", "namespace legacy { namespace proj {")
        .replace("use(); }\n}", "use(); }\n} }");
    for standard in STANDARDS {
        for (name, main) in [
            ("block", program("", "", &[BLOCK, USE].concat(), DEFINITION)),
            ("nested", nested.clone()),
            ("single", program("", "", &[&BLOCK.replace('\n', " "), USE].concat(), DEFINITION)),
        ] {
            let at = format!("{name} {standard}");
            let ran = run(name, standard, &main, &[]);
            ran.all_moves(&at);
            ran.is_published(&at, &["m.cpp"], standard, 3);
        }
    }
}

/// Without a definition the program does not link, before or after. The image
/// compiles, and it is the same image but for the definition.
#[test]
fn declared_function_without_a_definition_is_published() {
    for standard in STANDARDS {
        let main = program("", "", &[BLOCK, USE].concat(), "");
        let ran = run("undefined", standard, &main, &[]);
        assert_eq!((ran.code, ran.stop()), (0, "refusal_free"), "{standard}: {}", ran.said);
        ran.all_moves(standard);
        apply(&ran.root);
        // The definition in a file of its own is what the image lacks.
        fs::write(ran.root.join("src/d.cpp"), DEFINITION).unwrap();
        let value = value_of(&ran.root, "src", &["m.cpp", "d.cpp"], standard);
        assert_eq!(value, 3, "{standard}: {}", ran.patch);
    }
}

/// Two sources that declare it, each in its own unnamed namespace, declare one
/// unit, and it moves in both. The definition is in a third.
#[test]
fn two_sources_declare_one_unit() {
    let source = |name: &str| {
        format!(
            "namespace legacy::proj {{\nnamespace {{\n{BLOCK}{USE}}}\n\
             int {name}() {{ return use(); }}\n}}\n"
        )
    };
    let main = source("of_m")
        + "namespace legacy::proj { int of_b(); }\n\
           int main() { return legacy::proj::of_m() + legacy::proj::of_b(); }\n";
    let files = [("b.cpp", &*source("of_b")), ("c.cpp", DEFINITION)];
    for standard in STANDARDS {
        let ran = run("two", standard, &main, &files);
        ran.all_moves(standard);
        ran.is_published(standard, UNITS, standard, 6);
    }
}

/// The declaration and an inline function that calls it are in a header that two
/// sources read. Both readers judge the call as it is written.
#[test]
fn call_in_a_header_that_two_sources_read() {
    let files = header("", BLOCK, VIA, "");
    for standard in STANDARDS {
        let ran = run_header("header", standard, "", &files, DEFINITION, &[]);
        ran.all_moves(standard);
        ran.is_published(standard, UNITS, standard, 6);
    }
}

/// One of the two readers of the header declares the function at global scope first,
/// itself or through a C header, which can be read-only. For the other reader the
/// block is the first declaration. The block moves for both.
#[test]
fn global_declaration_that_one_reader_of_the_header_has_first() {
    let c_header = "#include \"c_api.h\"\n";
    let read_only = "#include \"dep/c_api.h\"\n";
    let flag = "extern \"C\" {\nextern int ext_flag_;\n}\n";
    let flag_via = "inline int via() { return ext_flag_; }\n";
    let flag_definition = "extern \"C\" { int ext_flag_ = 3; }\n";
    let function = (BLOCK, VIA, DEFINITION);
    let variable = (flag, flag_via, flag_definition);
    for standard in STANDARDS {
        for (name, (block, via, definition), first, api) in [
            ("global-first", function, GLOBAL, None),
            ("c-header-first", function, c_header, Some("c_api.h")),
            ("read-only-first", function, read_only, Some("dep/c_api.h")),
            ("variable-first", variable, "extern \"C\" int ext_flag_;\n", None),
        ] {
            let at = format!("{name} {standard}");
            let files = header("", block, via, first);
            let api: Vec<_> = api.map(|path| (path, GLOBAL)).into_iter().collect();
            let ran = run_header(name, standard, "", &files, definition, &api);
            ran.all_moves(&at);
            // The whole patch, which has nothing in the C header.
            let expected = SHARED.replace("@FIRST@", first.trim_end());
            let expected = if name == "variable-first" {
                expected.replace("int ext_count_(int)", "extern int ext_flag_")
            } else {
                expected
            };
            assert_eq!(ran.patch, expected, "{at}");
            ran.is_published(&at, UNITS, standard, 6);
        }
    }
}

const SHARED: &str = r#"--- b.cpp
+++ b.cpp
@@ -1,3 +1,3 @@
 @FIRST@
 #include "h.h"
-namespace legacy::proj { int of_b() { return via(); } }
+namespace acme::proj { int of_b() { return via(); } }
--- h.h
+++ h.h
@@ -1,5 +1,5 @@
 #pragma once
-namespace legacy::proj {
+namespace acme::proj {
 namespace {
 extern "C" {
 int ext_count_(int);
--- m.cpp
+++ m.cpp
@@ -1,3 +1,3 @@
 #include "h.h"
-namespace legacy::proj { int of_b(); int run() { return via() + of_b(); } }
-int main() { return legacy::proj::run(); }
+namespace acme::proj { int of_b(); int run() { return via() + of_b(); } }
+int main() { return acme::proj::run(); }
"#;

/// Each kind of use after a declaration at global scope, in one source and in a header.
/// Each keeps its text. With a declaration that stayed, each of the seven had the path.
#[test]
fn every_kind_of_use_after_a_global_declaration_keeps_its_text() {
    let uses = "inline int call(int (*f)(int)) { return f(3); }\n\
        struct Has { int v; Has() : v(ext_count_(3)) {} int g() const { return ext_count_(v); } };\n\
        template <int (*F)(int)> struct Of { static int g() { return F(3); } };\n\
        inline int given(int x = ext_count_(3)) { return x; }\n\
        template <class T> inline int in(T x) { return ext_count_(3) + (x - x); }\n";
    let sum = "return call(&ext_count_) + Has().g() + Of<ext_count_>::g() + given() + in(3) \
               + [] { return ext_count_(3); }();";
    for standard in STANDARDS {
        let block = [BLOCK, uses, "int use() { ", sum, " }\n"].concat();
        let main = program(GLOBAL, "", &block, DEFINITION);
        let one = run("every-use", standard, &main, &[]);
        let via = format!("{uses}inline int via() {{ {sum} }}\n");
        let files = header("", BLOCK, &via, GLOBAL);
        let two = run_header("every-use-in-a-header", standard, "", &files, DEFINITION, &[]);
        for (ran, units, value) in [(&one, &["m.cpp"][..], 18), (&two, UNITS, 36)] {
            ran.all_moves(standard);
            ran.is_published(standard, units, standard, value);
        }
    }
}

/// Two calls after the block, with one more declaration at global scope between them.
/// Both keep their text.
#[test]
fn call_after_one_more_global_declaration_keeps_its_text_too() {
    let main = format!(
        "{GLOBAL}namespace legacy::proj {{\nnamespace {{\n{BLOCK}}}\n\
         int one() {{ return ext_count_(1); }}\n}}\n{GLOBAL}namespace legacy::proj {{\n\
         int run() {{ return one() + ext_count_(2); }}\n}}\n{DEFINITION}{MAIN}"
    );
    for standard in STANDARDS {
        let ran = run("two-calls", standard, &main, &[]);
        assert!(!ran.patch.contains("legacy::proj::ext_count_"), "{standard}: {}", ran.patch);
        ran.is_published(standard, &["m.cpp"], standard, 3);
    }
}

/// The uses that no edit could give a path, in a source that has the declaration at global
/// scope first. They were published before the declaration moved too.
#[test]
fn uses_without_a_path_keep_their_name_after_a_global_declaration() {
    let uses = "#define CALL(x) ext_count_(x)\n#define ID(x) x\n#define AS(x) ((void)#x, (x))\n\
                #define NAME ext_count_\n\
                template <class T> inline int in(T x) { return ext_count_(x); }\n\
                int use() { return CALL(3) + ID(ext_count_(3)) + AS(ext_count_(3)) + NAME(3) + in(3); }\n";
    for standard in STANDARDS {
        let main = program(GLOBAL, "", &[BLOCK, uses].concat(), DEFINITION);
        let ran = run("no-path", standard, &main, &[]);
        assert!(!ran.patch.contains("legacy::proj::ext_count_"), "{standard}: {}", ran.patch);
        ran.is_published(standard, &["m.cpp"], standard, 15);
    }
}

/// More headers that one reader reads after a declaration of the function. `via` moves
/// with the line that is written there. With a declaration that stayed, it had the path.
#[test]
fn inline_caller_moves_whatever_one_reader_declares_first() {
    let written = "inline int via() { return legacy::proj::ext_count_(3); }\n";
    let given = BLOCK.replace("(int)", "(int = 3)");
    let nested = format!("namespace d {{\n{BLOCK}}}\n");
    let user = format!("{BLOCK}inline int in() {{ return ext_count_(3); }}\n");
    let [pointer, char, long] = ["char *", "char", "long"]
        .map(|kind| format!("inline int ext_count_({kind}) {{ return 7; }}\n"));
    let elsewhere = format!("namespace zoo {{ {} }}\n", GLOBAL.trim_end());
    let parent = format!("namespace legacy {{ {} }}\n", GLOBAL.trim_end());
    let reader = format!("{GLOBAL}int read_only() {{ return ext_count_(4); }}\n");
    let reader = [("dep/r.cpp", &*reader)];
    for standard in STANDARDS {
        for (name, first, near, block, via, more) in [
            ("first-elsewhere", &*elsewhere, "", BLOCK, VIA, &[][..]),
            ("first-in-the-parent", &parent, "", BLOCK, VIA, &[]),
            ("written-path", GLOBAL, "", BLOCK, written, &[]),
            (
                "default-argument",
                GLOBAL,
                "",
                &given,
                "inline int via() { return ext_count_(); }\n",
                &[],
            ),
            (
                "nested-block",
                GLOBAL,
                "",
                &nested,
                "inline int via() { return d::ext_count_(3); }\n",
                &[],
            ),
            ("caller-in-the-block", GLOBAL, "", &user, "inline int via() { return in(); }\n", &[]),
            ("moving-pointer", GLOBAL, &pointer, BLOCK, VIA, &[]),
            ("moving-char", GLOBAL, &char, BLOCK, VIA, &[]),
            ("moving-long", GLOBAL, &long, BLOCK, VIA, &[]),
            ("read-only-reader", GLOBAL, "", BLOCK, VIA, &reader),
        ] {
            let at = format!("{name} {standard}");
            let files = header(near, block, via, first);
            let ran = run_header(name, standard, "", &files, DEFINITION, more);
            let path = "+inline int via() { return acme::proj::ext_count_(3); }\n";
            if name == "written-path" {
                assert!(ran.patch.contains(path), "{at}: {}", ran.patch);
                assert_eq!(ran.stayers(), [], "{at}");
            } else {
                ran.all_moves(&at);
            }
            let b = "\n+namespace acme::proj { int of_b() { return via(); } }\n";
            assert!(ran.patch.contains(b), "{at}: {}", ran.patch);
            ran.is_published(&at, UNITS, standard, 6);
        }
    }
}

/// The header declares the function in the block and again beside it, and the use found
/// both. Both move.
#[test]
fn use_that_found_a_second_declaration_beside_the_block_keeps_its_text() {
    let twice = format!("{BLOCK}}}\n{GLOBAL}namespace {{\n");
    for standard in STANDARDS {
        let files = header("", &twice, VIA, GLOBAL);
        let ran = run_header("declared-beside-too", standard, "", &files, DEFINITION, &[]);
        ran.all_moves(standard);
        ran.is_published(standard, UNITS, standard, 6);
    }
}

/// Two sources with a block each, and one or both read the C header first. Each block
/// moves with its source.
#[test]
fn own_blocks_after_a_c_header_move_in_both_sources() {
    let source = |first: &str, name: &str| {
        format!(
            "{first}namespace legacy::proj {{\nnamespace {{\n{BLOCK}{USE}}}\n\
             int {name}() {{ return use(); }}\n}}\n"
        )
    };
    let api = "#include \"c_api.h\"\n";
    let run_of_both =
        "namespace legacy::proj { int of_b(); int run() { return of_m() + of_b(); } }\n";
    for standard in STANDARDS {
        for (name, first) in [("own-one", ""), ("own-both", api)] {
            let at = format!("{name} {standard}");
            let main = [&source(first, "of_m"), run_of_both, MAIN].concat();
            let b = source(api, "of_b");
            let files = [("b.cpp", &*b), ("c.cpp", DEFINITION), ("c_api.h", GLOBAL)];
            let ran = run(name, standard, &main, &files);
            ran.all_moves(&at);
            assert_eq!(ran.patch.matches(OWN).count(), 2, "{at}: {}", ran.patch);
            ran.is_published(&at, UNITS, standard, 6);
        }
    }
}

const OWN: &str = r#"
-namespace legacy::proj {
+namespace acme::proj {
 namespace {
 extern "C" {
 int ext_count_(int);
"#;

/// In a header of two readers, one of which declares the function at global scope first, a
/// use that no edit can give a path. While the declaration stayed, the judge refused each
/// name, and the program was published only with the `stay` that its item offered. The
/// declaration moves with the use now, and no step is needed. A person who keeps the use
/// keeps the function with a second `stay`; the first alone leaves a name that nothing
/// declares, and the item of the list offers the second.
#[test]
fn uses_in_a_header_that_can_get_no_path_need_no_step() {
    let kept = "stay legacy::proj::ext_count_(char)\n";
    let overload = "inline int ext_count_(char) { return 7; }\n";
    let via = |help: &str, value: &str| format!("{help}inline int via() {{ return {value}; }}\n");
    let stay_via = "stay legacy::proj::via()";
    for standard in STANDARDS {
        for (name, policy, near, via, stay) in [
            ("macro-body", "", "", via("#define CALL(x) ext_count_(x)\n", "CALL(3)"), stay_via),
            ("macro-argument", "", "", via("#define ID(x) x\n", "ID(ext_count_(3))"), stay_via),
            (
                "stringized-argument",
                "",
                "",
                via("#define AS(x) ((void)#x, (x))\n", "AS(ext_count_(3))"),
                stay_via,
            ),
            ("macro-for-the-name", "", "", via("#define NAME ext_count_\n", "NAME(3)"), stay_via),
            (
                "dependent-call",
                "",
                "",
                via("template <class T> inline int t(T x) { return ext_count_(x); }\n", "t(3)"),
                "stay legacy::proj::t",
            ),
            (
                "using-declaration",
                "",
                "",
                via("namespace q { using proj::ext_count_; }\n", "q::ext_count_(3)"),
                "stay legacy::proj::q::ext_count_",
            ),
            ("kept-overload", kept, overload, VIA.to_owned(), stay_via),
        ] {
            let at = format!("{name} {standard}");
            let files = header(near, BLOCK, &via, GLOBAL);
            let ran = run_header(name, standard, policy, &files, DEFINITION, &[]);
            assert!(!ran.patch.contains("::ext_count_(3)"), "{at}: {}", ran.patch);
            let stays: Vec<_> = ran.stayers().iter().map(|(name, _)| *name).collect();
            let expected: &[_] =
                if policy.is_empty() { &[] } else { &["legacy::proj::ext_count_(char)"] };
            assert_eq!(stays, expected, "{at}: {}", ran.patch);
            ran.is_published(&at, UNITS, standard, 6);

            let function = "stay legacy::proj::(anonymous namespace)::ext_count_(int)";
            let both = format!("{policy}{stay}\n{function}\n");
            let step = format!("{name}-step");
            // digest unknown, `StayInUnnamedNamespace`: see WP-1064.
            let judge = by_compiler();
            let ran = run_header(&step, standard, &both, &files, DEFINITION, &[]);
            drop(judge);
            assert_eq!(get_str(&ran.summary, "plan_state"), Some("declared_partial"), "{at}");
            ran.is_published(&at, UNITS, standard, 6);
            if name == "macro-body" {
                let alone = format!("{stay}\n");
                let ran = run_header("caller-alone", standard, &alone, &files, DEFINITION, &[]);
                assert_eq!(ran.stop(), "conflicts", "{at}: {}", ran.said);
                let list = fs::read(ran.root.join("rounds/conflicts.json")).unwrap();
                let list = json::parse(&list).unwrap();
                let [item] = items(&list) else { panic!("{at}: {list:?}") };
                assert_eq!(what(item)[..2], ["spelling", "sema_undeclared_var_use"], "{at}");
                // It offers the line that is missing.
                let offered = ran.root.join("rounds/steps.proposed");
                assert_eq!(fs::read_to_string(offered).unwrap(), format!("{function}\n"), "{at}");
            }
        }
    }
}

/// An overload that the policy keeps beside the block, and a declaration at global
/// scope before it. The call keeps its text. While the C function stayed, a path was tried
/// first, which names the overload and which the judge refused.
#[test]
fn call_beside_an_overload_that_stays_keeps_its_text() {
    for standard in STANDARDS {
        for (name, kind) in [("kept-char", "char"), ("kept-long", "long")] {
            let at = format!("{name} {standard}");
            let beside = format!("inline int ext_count_({kind}) {{ return 7; }}\n");
            let policy = format!("stay legacy::proj::ext_count_({kind})\n");
            let main = program(GLOBAL, &beside, &[BLOCK, USE].concat(), DEFINITION);
            let ran = run_with(name, standard, &policy, &main, &[]);
            assert!(!ran.patch.contains("+int use()"), "{at}: {}", ran.patch);
            ran.is_published(&at, &["m.cpp"], standard, 3);
        }
    }
}

/// A name of a namespace outside `--from`, found through an unnamed namespace, gets no
/// path: that is for a name of the namespace that moves. `acme::a` hides `a` where the
/// caller goes, so the name as written finds the function that returns 7.
#[test]
fn outside_name_through_an_unnamed_namespace_gets_no_path() {
    let main = format!(
        "namespace {{ namespace a {{ {GLOBAL}}} }}\n\
         namespace acme::a {{ inline int ext_count_(int) {{ return 7; }} }}\n\
         namespace legacy::proj {{ int run() {{ return a::ext_count_(3); }} }}\n\
         {DEFINITION}{MAIN}"
    );
    for standard in STANDARDS {
        let ran = run("outside", standard, &main, &[]);
        assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{standard}: {}", ran.said);
        assert_eq!(ran.patch, "", "{standard}");
    }
}

/// A variable is declared this way too.
#[test]
fn declared_variable_moves_with_its_reader() {
    let unnamed = "extern \"C\" {\nextern int ext_flag_;\n}\nint use() { return ext_flag_; }\n";
    for standard in STANDARDS {
        let main = program("", "", unnamed, "extern \"C\" { int ext_flag_ = 3; }\n");
        let ran = run("variable", standard, &main, &[]);
        ran.all_moves(standard);
        ran.is_published(standard, &["m.cpp"], standard, 3);
    }
}

/// Other functions of that name, which return 7: beside the unnamed namespace, from
/// where it moves away, and in the destination, where the name as it is written
/// leads. The call still reaches the C function.
#[test]
fn call_reaches_the_same_function_past_its_namesakes() {
    let there = "namespace acme::proj { inline int ext_count_(int) { return 7; } }\n";
    let there_long = there.replace("(int)", "(long)");
    let beside = "int ext_count_(long);\n";
    let defined = format!("int legacy::proj::ext_count_(long) {{ return 7; }}\n{DEFINITION}");
    let unnamed = [BLOCK, USE].concat();
    for standard in STANDARDS {
        for (name, main) in [
            ("beside", program("", beside, &unnamed, &defined)),
            ("destination", program(there, "", &unnamed, DEFINITION)),
            ("destination-long", program(&there_long, "", &unnamed, DEFINITION)),
        ] {
            let at = format!("{name} {standard}");
            let ran = run(name, standard, &main, &[]);
            assert_eq!(ran.stayers(), [], "{at}: {}", ran.patch);
            ran.is_published(&at, &["m.cpp"], standard, 3);
        }
    }
}

/// The overload beside the unnamed namespace stays there. The call moves with the C
/// function, which it finds in its own namespace first. While the function stayed, the
/// offered path named the overload, which takes the argument too, and the judge refused it.
/// The definition at global scope keeps its text: it declares where it stands.
#[test]
fn overload_that_stays_beside_the_block_is_not_called() {
    let beside = "inline int ext_count_(char) { return 7; }\n";
    let policy = "stay legacy::proj::ext_count_(char)\n";
    for standard in STANDARDS {
        let main = program("", beside, &[BLOCK, USE].concat(), DEFINITION);
        let ran = run_with("other", standard, policy, &main, &[]);
        let stays = [("legacy::proj::ext_count_(char)", "S3:policy")];
        assert_eq!(ran.stayers(), stays, "{standard}: {}", ran.patch);
        assert!(!ran.patch.contains("::ext_count_"), "{standard}: {}", ran.patch);
        ran.is_published(standard, &["m.cpp"], standard, 3);
    }
}

/// A name in a macro's body could get no path, so the judge refused the image while the
/// declaration stayed. It needs none now.
#[test]
fn call_in_a_macro_body_is_published() {
    let call = "#define CALL(x) ext_count_(x)\nint use() { return CALL(3); }\n";
    for standard in STANDARDS {
        let main = program("", "", &[BLOCK, call].concat(), DEFINITION);
        let ran = run("body", standard, &main, &[]);
        ran.all_moves(standard);
        ran.is_published(standard, &["m.cpp"], standard, 3);
    }
}

/// Programs that were published before WP-991 are still published and return the same.
/// Three have the patch of then, byte for byte: a declaration that nothing calls, a
/// function that is local, and a handler that is defined there and passed by its address.
/// The other two have a declaration that stayed until WP-1075, and whose opening was cut
/// for it: a block that is directly in the namespace (`DIRECT`), and one after a
/// declaration at global scope (`FIRST`).
#[test]
fn programs_that_were_published_are_still_published_and_return_the_same() {
    let direct = format!(
        "namespace legacy::proj {{\n{BLOCK}int run() {{ return ext_count_(3); }}\n}}\n\
         {DEFINITION}{MAIN}"
    );
    let uncalled = [BLOCK, "int use() { return 3; }\n"].concat();
    let ordinary = "int helper() { return 3; }\nint use() { return helper(); }\n";
    let handler = "extern \"C\" int on_sig(int x) { return x; }\n\
                   int install(int (*f)(int)) { return f(3); }\n\
                   int use() { return install(on_sig); }\n";
    for standard in STANDARDS {
        for (name, main, patch) in [
            ("direct", direct.clone(), DIRECT),
            ("uncalled", program("", "", &uncalled, DEFINITION), UNCALLED),
            ("ordinary", program("", "", ordinary, ""), ORDINARY),
            ("handler", program("", "", handler, ""), HANDLER),
            ("first", program(GLOBAL, "", &[BLOCK, USE].concat(), DEFINITION), FIRST),
        ] {
            let at = format!("{name} {standard}");
            let ran = run(name, standard, &main, &[]);
            assert_eq!(ran.patch, format!("--- m.cpp\n+++ m.cpp\n{patch}"), "{at}");
            ran.is_published(&at, &["m.cpp"], standard, 3);
        }
    }
}

const DIRECT: &str = r#"@@ -1,8 +1,8 @@
-namespace legacy::proj {
+namespace acme::proj {
 extern "C" {
 int ext_count_(int);
 }
 int run() { return ext_count_(3); }
 }
 extern "C" int ext_count_(int x) { return x; }
-int main() { return legacy::proj::run(); }
+int main() { return acme::proj::run(); }
"#;

const UNCALLED: &str = r#"@@ -1,4 +1,4 @@
-namespace legacy::proj {
+namespace acme::proj {
 namespace {
 extern "C" {
 int ext_count_(int);
@@ -8,4 +8,4 @@
 int run() { return use(); }
 }
 extern "C" int ext_count_(int x) { return x; }
-int main() { return legacy::proj::run(); }
+int main() { return acme::proj::run(); }
"#;

const ORDINARY: &str = r"@@ -1,8 +1,8 @@
-namespace legacy::proj {
+namespace acme::proj {
 namespace {
 int helper() { return 3; }
 int use() { return helper(); }
 }
 int run() { return use(); }
 }
-int main() { return legacy::proj::run(); }
+int main() { return acme::proj::run(); }
";

const HANDLER: &str = r#"@@ -1,4 +1,4 @@
-namespace legacy::proj {
+namespace acme::proj {
 namespace {
 extern "C" int on_sig(int x) { return x; }
 int install(int (*f)(int)) { return f(3); }
@@ -6,4 +6,4 @@
 }
 int run() { return use(); }
 }
-int main() { return legacy::proj::run(); }
+int main() { return acme::proj::run(); }
"#;

const FIRST: &str = r#"@@ -1,5 +1,5 @@
 extern "C" int ext_count_(int);
-namespace legacy::proj {
+namespace acme::proj {
 namespace {
 extern "C" {
 int ext_count_(int);
@@ -9,4 +9,4 @@
 int run() { return use(); }
 }
 extern "C" int ext_count_(int x) { return x; }
-int main() { return legacy::proj::run(); }
+int main() { return acme::proj::run(); }
"#;
