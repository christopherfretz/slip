//! WP-991: a function or a variable with C language linkage that is declared in
//! an unnamed namespace (`spec/landed/migrate/WP-991.md`). It has external
//! linkage, so it is one entity for every file that declares it, and its unit id
//! has no file. The declaration has no definition under `--from`, so it stays.
//! With a file in the id the fold did not find the unit and refused the plan, and
//! with the right id the caller that moves needs a path to the declaration.
use super::unplanned_reader::{apply, value_of};
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "gnu++23"];
const ENGINE: &[&str] = &[
    "--closed-world",
    "--placement-assumptions",
    "--judged-control",
    "--max-rounds",
    "12",
    "--unlisted-readonly",
];

const BLOCK: &str = "extern \"C\" {\nint ext_count_(int);\n}\n";
const USE: &str = "int use() { return ext_count_(3); }\n";
const DEFINITION: &str = "extern \"C\" int ext_count_(int x) { return x; }\n";
const MAIN: &str = "int main() { return legacy::proj::run(); }\n";
const FUNCTION: &str = "legacy::proj::(anonymous namespace)::ext_count_(int)";

/// `before`, then `unnamed` in an unnamed namespace of `legacy::proj` that
/// follows `near`, and a function `run` that calls `use`.
fn program(before: &str, near: &str, unnamed: &str, after: &str) -> String {
    format!(
        "{before}namespace legacy::proj {{\n{near}namespace {{\n{unnamed}}}\n\
         int run() {{ return use(); }}\n}}\n{after}{MAIN}"
    )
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
    let parse = (ENGINE, standard);
    let (code, said, summary) = run_to_end(&root, "", main, policy, files, parse, |_| ());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    Ran { root, code, said, summary, patch }
}

/// The declaration stays in an opening of the old namespace, and the call that
/// moves names it with its path, which has no component for the unnamed one.
#[test]
fn declared_function_stays_and_its_caller_moves() {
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
            assert_eq!(ran.stayers(), [(FUNCTION, "S2:declared_only")], "{at}");
            let call = "int use() { return legacy::proj::ext_count_(3); }\n";
            assert!(ran.patch.contains(call), "{at}: {}", ran.patch);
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
        assert_eq!(ran.stayers(), [(FUNCTION, "S2:declared_only")], "{standard}");
        apply(&ran.root);
        // The definition in a file of its own is what the image lacks.
        fs::write(ran.root.join("src/d.cpp"), DEFINITION).unwrap();
        let value = value_of(&ran.root, "src", &["m.cpp", "d.cpp"], standard);
        assert_eq!(value, 3, "{standard}: {}", ran.patch);
    }
}

/// Two sources that declare it, each in its own unnamed namespace, declare one
/// unit: the census has one row. The definition is in a third.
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
        assert_eq!(ran.stayers(), [(FUNCTION, "S2:declared_only")], "{standard}");
        ran.is_published(standard, &["m.cpp", "b.cpp", "c.cpp"], standard, 6);
    }
}

/// The declaration and an inline function that calls it are in a header that two
/// sources read. Both readers judge the one new name.
#[test]
fn call_in_a_header_that_two_sources_read() {
    let header = format!(
        "#pragma once\nnamespace legacy::proj {{\nnamespace {{\n{BLOCK}}}\n\
         inline int via() {{ return ext_count_(3); }}\n}}\n"
    );
    let main = format!(
        "#include \"h.h\"\nnamespace legacy::proj {{ int of_b(); \
         int run() {{ return via() + of_b(); }} }}\n{MAIN}"
    );
    let b = "#include \"h.h\"\nnamespace legacy::proj { int of_b() { return via(); } }\n";
    let files = [("h.h", &*header), ("b.cpp", b), ("c.cpp", DEFINITION)];
    for standard in STANDARDS {
        let ran = run("header", standard, &main, &files);
        assert_eq!(ran.stayers(), [(FUNCTION, "S2:declared_only")], "{standard}");
        let call = "+inline int via() { return legacy::proj::ext_count_(3); }\n";
        assert!(ran.patch.contains(call), "{standard}: {}", ran.patch);
        ran.is_published(standard, &["m.cpp", "b.cpp", "c.cpp"], standard, 6);
    }
}

/// A variable is declared this way too.
#[test]
fn declared_variable_stays_and_its_reader_moves() {
    let unnamed = "extern \"C\" {\nextern int ext_flag_;\n}\nint use() { return ext_flag_; }\n";
    let name = "legacy::proj::(anonymous namespace)::ext_flag_";
    for standard in STANDARDS {
        let main = program("", "", unnamed, "extern \"C\" { int ext_flag_ = 3; }\n");
        let ran = run("variable", standard, &main, &[]);
        assert_eq!(ran.stayers(), [(name, "S2:declared_only")], "{standard}");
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
            assert_eq!(ran.stayers(), [(FUNCTION, "S2:declared_only")], "{at}");
            ran.is_published(&at, &["m.cpp"], standard, 3);
        }
    }
}

/// The overload beside the unnamed namespace stays there, and a qualified name does
/// not look into the unnamed namespace past it. So the offered path names the
/// overload, which takes the argument too. The judge sees that the call is bound to
/// another function, and nothing is published.
#[test]
fn path_that_names_another_function_is_refused_by_the_judge() {
    let beside = "inline int ext_count_(char) { return 7; }\n";
    let policy = "stay legacy::proj::ext_count_(char)\n";
    for standard in STANDARDS {
        let main = program("", beside, &[BLOCK, USE].concat(), DEFINITION);
        let ran = run_with("other", standard, policy, &main, &[]);
        assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{standard}: {}", ran.said);
        assert_eq!(ran.patch, "", "{standard}");
        let rounds = rows(&ran.summary, "rounds");
        let ladders = get_field(&rounds[0], "site_ladders").unwrap();
        let control = get_field(ladders, "judged_control").unwrap();
        let readers = rows(get_field(control, "unpublished").unwrap(), "readers");
        let reasons: Vec<_> =
            rows(&readers[0], "rows").iter().map(|row| get_str(row, "reason").unwrap()).collect();
        assert!(reasons.contains(&"binding"), "{standard}: {reasons:?}");
    }
}

/// A name in a macro's body gets no path, as for every other view in an unnamed
/// namespace. The judge refuses the image, and nothing is published.
#[test]
fn call_in_a_macro_body_is_refused_by_the_judge() {
    let call = "#define CALL(x) ext_count_(x)\nint use() { return CALL(3); }\n";
    for standard in STANDARDS {
        let main = program("", "", &[BLOCK, call].concat(), DEFINITION);
        let ran = run("body", standard, &main, &[]);
        assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{standard}: {}", ran.said);
        assert_eq!(ran.patch, "", "{standard}");
    }
}

/// Programs that were published before, byte for byte as they were: a block that
/// is directly in the namespace, a declaration that nothing calls, a function that
/// is local, a handler that is defined there and passed by its address, and a
/// function whose first declaration is outside. The last one stays, and its name
/// needs no path.
#[test]
fn programs_that_were_published_keep_their_patches() {
    let direct = format!(
        "namespace legacy::proj {{\n{BLOCK}int run() {{ return ext_count_(3); }}\n}}\n\
         {DEFINITION}{MAIN}"
    );
    let uncalled = [BLOCK, "int use() { return 3; }\n"].concat();
    let ordinary = "int helper() { return 3; }\nint use() { return helper(); }\n";
    let handler = "extern \"C\" int on_sig(int x) { return x; }\n\
                   int install(int (*f)(int)) { return f(3); }\n\
                   int use() { return install(on_sig); }\n";
    let first = "extern \"C\" int ext_count_(int);\n";
    for standard in STANDARDS {
        for (name, main, patch) in [
            ("direct", direct.clone(), DIRECT),
            ("uncalled", program("", "", &uncalled, DEFINITION), UNCALLED),
            ("ordinary", program("", "", ordinary, ""), ORDINARY),
            ("handler", program("", "", handler, ""), HANDLER),
            ("first", program(first, "", &[BLOCK, USE].concat(), DEFINITION), FIRST),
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
-extern "C" {
+namespace acme::proj {
+} namespace legacy::proj { extern "C" {
 int ext_count_(int);
-}
-int run() { return ext_count_(3); }
+} } namespace acme::proj {
+int run() { return ::legacy::proj::ext_count_(3); }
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

const FIRST: &str = r#"@@ -1,12 +1,12 @@
 extern "C" int ext_count_(int);
-namespace legacy::proj {
+namespace acme::proj {
 namespace {
-extern "C" {
+}} namespace legacy::proj { namespace { extern "C" {
 int ext_count_(int);
-}
+} }} namespace acme::proj { namespace {
 int use() { return ext_count_(3); }
 }
 int run() { return use(); }
 }
 extern "C" int ext_count_(int x) { return x; }
-int main() { return legacy::proj::run(); }
+int main() { return acme::proj::run(); }
"#;
