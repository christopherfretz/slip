//! Concrete split lookup and retry (`spec/landed/migrate/WP-450.md`).
use super::refused::{TEXTS, refused_for};
use super::wp438_judge::run_with_options;
use super::*;
use std::collections::BTreeSet;

const LOOKUP: &str = "namespace legacy::detail { inline int fixed() { return 0; } }
using namespace legacy;
using namespace detail;
";

// A hypothetical inserted opening can shift the line-number paste. The
// actual block plan renames the entered opening at its written token.
const MOVE: &str = "#include \"dep/lookup.h\"
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy::detail {
struct S {};
int f(S) { return 1; }
}
int CAT(marker_,__LINE__);
";

fn migrate(
    root: &Path,
    body: &str,
    policy: &str,
    files: &[(&str, &str)],
    options: &[&str],
) -> Value {
    let files: Vec<_> =
        std::iter::once(("dep/lookup.h", LOOKUP)).chain(files.iter().copied()).collect();
    run_with_options(root, "0", &format!("{MOVE}{body}"), policy, &files, options)
}

#[test]
fn wp218_uses_the_exact_opening_for_nominal_lookup_refusals() {
    let root = test_root("wp218-exact-opening");
    let summary =
        migrate(&root, "int main() { return detail::f(S{}) - 1 + marker_8; }\n", "", &[], &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme::detail"), "{patch}");
    assert!(patch.contains("::acme::detail::f(::acme::detail::S{})"), "{patch}");
    wp343_compile_image(
        "wp218-exact",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn wp218_reader_disagreement_keeps_the_shared_reference_pinned() {
    let root = test_root("wp218-disagree");
    let summary = migrate(
        &root,
        "#include \"shared.h\"\nint main() { return call() - 1 + marker_8; }\n",
        "",
        &[
            ("shared.h", "inline int call() { return detail::f(S{}); }\n"),
            (
                "other.cpp",
                "namespace other {\nnamespace detail {\nstruct S {};\nint f(S) { return 2; }\n}\nusing namespace detail;\n#include \"shared.h\"\n}\n",
            ),
        ],
        &[],
    );
    assert!(get_u64(&summary, "pins_added").is_some_and(|n| n > 0), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        !patch.contains("+namespace acme::detail") && !patch.contains("+++ b/shared.h"),
        "{patch}"
    );
}

#[test]
fn wp218_certifies_a_stringized_argument_in_the_exact_split() {
    let source = format!(
        "{MOVE}int check(int value, const char *) {{ return value; }}\n\
         #define EXPECT_IMPL(expr, diagnostic) check((expr), diagnostic)\n\
         #define EXPECT(expr) EXPECT_IMPL(expr, #expr)\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 1 + marker_8; }}\n",
    );
    let (patch, report, summary) = wp343_run_summary(
        "wp218-stringized",
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(patch.contains("EXPECT(::acme::detail::f(::acme::detail::S{}))"), "{patch}");
    wp343_verified("wp218-stringized", &report, &patch);
    assert!(
        get_field(&report, "strings").and_then(|v| get_u64(v, "changed")).is_some_and(|n| n > 0)
    );
}

/// How each shape of WP-585 calls the function that takes the literal.
const WP585_SHAPES: [&str; 6] =
    ["plain", "local", "if_init", "call_operator", "template_operator", "static_member"];

/// A use of the literal: its number, its call shape and what it reads.
type Wp585Use<'a> = (usize, &'a str, &'a str);

/// Every call shape with each of `kinds`.
fn wp585_uses<'a>(kinds: &[&'a str]) -> Vec<Wp585Use<'a>> {
    let pairs = WP585_SHAPES.iter().flat_map(|shape| kinds.iter().map(move |kind| (*shape, *kind)));
    pairs.enumerate().map(|(n, (shape, kind))| (n, shape, kind)).collect()
}

/// One function per use, named `<shape>_<kind>`. Each calls a function that
/// takes `#e`, with names of its own to move, and returns 0 for the source as
/// it stands. `entry` returns their sum. The second text is the source with
/// every argument respelled by hand.
fn wp585_program(cases: &[Wp585Use<'_>], entry: &str) -> (String, String) {
    let (mut types, mut calls, mut body, mut uses) =
        (String::new(), String::new(), String::new(), Vec::new());
    for &(n, shape, kind) in cases {
        // One letter each, so every literal has the length `sizeof` 15.
        let lower = char::from(b'a' + u8::try_from(n).unwrap());
        let upper = lower.to_ascii_uppercase();
        write!(types, "struct {upper} {{}}; ").unwrap();
        write!(calls, "int {lower}({upper}) {{ return 1; }} ").unwrap();
        let class = !matches!(shape, "plain" | "local" | "if_init");
        let (value, more) = if matches!(shape, "template_operator" | "static_member") {
            ("T", "class T")
        } else {
            ("int", "")
        };
        // `more`: the bound that the function deduces; `rank`: a last parameter.
        let function = |literal: &str, rank: &str, result: &str, bound: &str| {
            let list: Vec<_> = [more, bound].into_iter().filter(|p| !p.is_empty()).collect();
            let template = if list.is_empty() {
                String::new()
            } else {
                format!("template <{}> ", list.join(", "))
            };
            let declarator = match shape {
                "call_operator" | "template_operator" => {
                    format!("int operator()({value} v, {literal}{rank}) const")
                }
                "static_member" => format!("static int F({value} v, {literal}{rank})"),
                _ => format!("int check{n}({value} v, {literal}{rank})"),
            };
            format!("{template}{declarator} {{ return {result}; }}\n")
        };
        let callee = match shape {
            "call_operator" | "template_operator" => format!("R{n}()"),
            "static_member" => format!("R{n}::F"),
            _ => format!("check{n}"),
        };
        let pointer = function("const char *", "", "v", "");
        let ranked = function("const char *", ", long", "v + 7", "");
        let (functions, value) = match kind {
            "unread" => (pointer, format!("{callee}((e), #e)")),
            "text" => (
                function("const char *s", "", "s[0] == 'd' ? v : v + 5", ""),
                format!("{callee}((e), #e)"),
            ),
            "beside" => (pointer, format!("({callee}((e), #e) + int(sizeof(#e)) - 15)")),
            "inside" => (pointer, format!("{callee}((e) + int(sizeof(#e)) - 15, #e)")),
            "array" => (
                ranked + &function("const char (&)[15]", ", int", "v", ""),
                format!("{callee}((e), #e, 0)"),
            ),
            "deduced" => (
                ranked
                    + &function("const char (&)[N]", ", int", "v + int(N) - 15", "unsigned long N"),
                format!("{callee}((e), #e, 0)"),
            ),
            _ => unreachable!("{kind}"),
        };
        let (open, close) =
            if class { (format!("struct R{n} {{\n"), "};\n") } else { Default::default() };
        write!(body, "{open}{functions}{close}").unwrap();
        let argument = format!("E{n}(detail::{lower}({upper}{{}}))");
        let statement = match shape {
            "local" => format!("int r = {argument}; return r != 1;"),
            "if_init" => format!("if (int r = {argument}; r != 1) return 1; return 0;"),
            _ => format!("return {argument} != 1;"),
        };
        writeln!(body, "#define E{n}(e) {value}\nint {shape}_{kind}() {{ {statement} }}").unwrap();
        uses.push(format!("{shape}_{kind}()"));
    }
    let head = MOVE.replace("struct S {};", types.trim_end());
    let head = head.replace("int f(S) { return 1; }", calls.trim_end());
    // The last line moves whatever the calls do, so there is an image to judge.
    let source = format!(
        "{head}{body}int {entry}() {{ return {} + marker_8; }}\n\
         namespace legacy {{ int apart_{entry}() {{ return 0; }} }}\n",
        uses.join(" + ")
    );
    let mut respelled = source.clone();
    for (n, ..) in cases {
        let lower = char::from(b'a' + u8::try_from(*n).unwrap());
        let upper = lower.to_ascii_uppercase();
        respelled = respelled.replace(
            &format!("(detail::{lower}({upper}{{}}))"),
            &format!("(::legacy::detail::{lower}(::legacy::detail::{upper}{{}}))"),
        );
    }
    (source, respelled)
}

/// The exit code of `text` beside the fixture's headers, the same with Clang
/// and GCC in C++20 and C++23.
fn wp585_result(src: &Path, text: &str) -> i32 {
    let dir = src.join("built");
    fs::create_dir_all(&dir).unwrap();
    let (main, program) = (dir.join("m.cpp"), dir.join("program"));
    fs::write(&main, text).unwrap();
    let mut results = BTreeSet::new();
    for standard in ["-std=c++20", "-std=c++23"] {
        for mut compiler in [oracle::oracle().link(), proc::program("g++")] {
            let output = compiler
                .args([standard, "-w"])
                .arg(format!("-I{}", src.display()))
                .arg(&main)
                .arg("-o")
                .arg(&program)
                .output()
                .unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
            results.insert(proc::program(&program).status().unwrap().code().unwrap());
        }
    }
    assert_eq!(results.len(), 1, "{results:?}\n{text}");
    results.pop_first().unwrap()
}

/// The modes and standards of a run.
const WP585_RUNS: [(&str, &[&str], &str); 4] = [
    ("ordinary-20", &[], "c++20"),
    ("ordinary-23", &[], "c++23"),
    ("ladders-20", &["--site-ladders"], "c++20"),
    ("ladders-23", &["--site-ladders"], "c++23"),
];

/// Migrates [`wp585_program`] of `kinds`. The source returns 0, the source with
/// every argument respelled `by_hand`, the image `after`. Gives the image's
/// changed lines, verify's report and the summary; `root` keeps the files.
fn wp585_run(
    root: &Path,
    tag: &str,
    kinds: &[&str],
    (by_hand, after): (i32, i32),
    (options, standard): (&[&str], &str),
) -> (Vec<String>, Value, Value) {
    let (source, respelled) = wp585_program(&wp585_uses(kinds), "main");
    let (patch, report, summary) = wp343_run_in(
        root,
        tag,
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
        true,
        None,
        options,
        standard,
        &|src, vfs| {
            let overlay = fs::read_to_string(vfs).unwrap();
            let image = overlay.split("\"external-contents\": \"").nth(1).expect("one file");
            let image = fs::read_to_string(image.split('"').next().unwrap()).unwrap();
            assert_eq!(wp585_result(src, &source), 0, "{tag}: before");
            assert_eq!(wp585_result(src, &respelled), by_hand, "{tag}: by hand");
            assert_eq!(wp585_result(src, &image), after, "{tag}: after\n{image}");
        },
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    wp343_verified(tag, &report, &patch);
    assert!(patch.contains("+namespace acme { int apart_main()"), "{tag}: {patch}");
    let lines = patch.lines().filter(|l| l.starts_with('+')).map(str::to_owned).collect();
    (lines, report, summary)
}

/// WP-585 (C++20 and C++23): an argument that is also stringized is respelled
/// when the front end proves that the call uses the literal as a plain
/// `const char *`.
/// The plain call had that proof before the pin `93c1f65b6`; Kiln WP-5520 adds
/// the forms of a local initializer and an init-statement used here and a sole
/// (member template) call operator, Kiln WP-5543 the static member function.
/// The other positions that Kiln WP-5520 adds have a test of their own below.
///
/// Known limit (`spec/verify.md` section 7.4, WP-285): the proof is about the
/// literal's array type. A program that reads its text at run time gives another
/// value after the move, here in every shape. Verify accepts the image and
/// names each function with a changed literal.
#[test]
fn wp585_stringized_argument_is_respelled_and_a_program_that_reads_its_text_changes() {
    let refused = refused_for(TEXTS);
    let kinds = ["unread", "text"];
    for (mode, options, standard) in WP585_RUNS {
        let tag = format!("wp585-text-{mode}");
        let root = test_root(&tag);
        // Six shapes read the text, and each counts one.
        let (lines, report, _) = wp585_run(&root, &tag, &kinds, (6, 6), (options, standard));
        let strings = get_field(&report, "strings").unwrap();
        assert_eq!(get_u64(strings, "changed"), Some(12), "{tag}: {strings:?}");
        let Some(Value::Array(listed)) = get_field(strings, "listed") else { panic!("{tag}") };
        let listed: BTreeSet<_> = listed
            .iter()
            .map(|entry| {
                assert!(get_str(entry, "file").unwrap().ends_with("/src/m.cpp"), "{entry:?}");
                (get_str(entry, "name").unwrap(), get_u64(entry, "count").unwrap())
            })
            .collect();
        let names: Vec<_> = WP585_SHAPES
            .iter()
            .flat_map(|shape| kinds.iter().map(move |kind| format!("{shape}_{kind}()")))
            .collect();
        let expected: BTreeSet<_> = names.iter().map(|name| (name.as_str(), 1)).collect();
        assert_eq!(listed, expected, "{tag}");
        let output = fs::read_to_string(root.join("verify-output.txt")).unwrap();
        let file = root.join("src/m.cpp");
        for name in &names {
            let note = format!("note: stringised argument changed {} {name} (1)", file.display());
            assert!(output.lines().any(|line| line == note), "{tag}: {note}\n{output}");
            assert!(
                lines.iter().any(|l| l.contains(name.as_str())
                    && l.contains("(::acme::detail::")
                    && !l.contains("(detail::")),
                "{tag}: {name}: {lines:#?}"
            );
        }
    }
    refused.runs(2);
}

/// WP-585 (C++20 and C++23): in the same shapes the argument stays where the
/// literal's array type reaches the value: `sizeof` beside the call and inside its
/// argument, an overload that takes the array by reference and one that deduces
/// its bound. Respelled by hand, each of the 24 functions returns 1 for its 0.
#[test]
fn wp585_length_of_the_literal_keeps_the_argument_in_every_shape() {
    for standard in ["c++20", "c++23"] {
        let tag = format!("wp585-length-{standard}");
        let (lines, report, summary) =
            wp585_run(&test_root(&tag), &tag, &WP585_LENGTH, (24, 0), (&[], standard));
        assert!(!lines.iter().any(|l| l.contains("(e)") || l.contains(" E")), "{tag}: {lines:#?}");
        assert!(get_field(&report, "strings").is_none(), "{tag}: {report:?}");
        // Two names in each of 24 arguments.
        let sites = get_field(&rounds_of(&summary)[0], "sites_by_reason").unwrap();
        assert_eq!(
            get_u64(sites, "spell_rejected:admit_image_lookup_failed"),
            Some(48),
            "{tag}: {sites:?}"
        );
    }
}

/// WP-585 (C++20 and C++23): Kiln WP-5520 also proves the calls in these
/// init-statements and conditions of ordinary `if`, `switch`, `for` and `while`
/// statements, so the ordinary run respells them too. The next test has forms
/// that it does not prove. Each program reads the text at run
/// time and changes its value: the known limit of the first test.
#[test]
fn wp585_stringized_argument_in_a_control_statement_is_respelled() {
    for (name, statement) in [
        ("if_init_expression", "int g = 0; if (g = @; g) return g; return 0;"),
        ("if_condition_declaration", "if (int r = @) return r; return 0;"),
        ("switch_init", "switch (int r = @; r) { default: return r; }"),
        ("switch_condition", "switch (@) { case 1: return 1; default: return 6; }"),
        ("switch_condition_declaration", "switch (int r = @) { default: return r; }"),
        ("for_init", "for (int r = @; ;) return r;"),
        ("for_condition_declaration", "for (; int r = @;) return r; return 0;"),
        ("while_condition_declaration", "while (int r = @) return r; return 0;"),
    ] {
        let callee = "int check(int v, const char *s) { return s[0] == 'd' ? v : v + 5; }";
        wp585_one_use(name, callee, statement, (1, 6));
    }
}

/// WP-585 (C++20 and C++23): in these positions the front end does not prove the
/// call (most are exclusions of its rule R1), and the ordinary run keeps the argument.
/// Each has a program of its own, because in this fixture one kept argument keeps
/// the others of its file too.
#[test]
fn wp585_positions_the_front_end_does_not_prove_keep_the_argument() {
    let callee = "int check(int v, const char *s) { return s[0] == 'd' ? v : v + 5; }";
    for (name, statement) in [
        ("range_for_init", "int a[1] = {0}; for (int r = @; int x : a) return r + x; return 0;"),
        (
            "range_for_init_expression",
            "int a[1] = {0}; int g = 0; for (g = @; int x : a) return g + x; return 0;",
        ),
        ("if_constexpr_init", "if constexpr (int r = @; true) return r; return 0;"),
        ("braced", "int r{@}; return r;"),
        ("array", "int r[] = {@}; return r[0];"),
        ("aggregate", "struct P { int a, b; }; P p = {@, 0}; return p.a;"),
        ("structured_binding", "struct P { int a, b; }; auto [a, b] = P{@, 0}; return a + b;"),
        ("converting", "struct W { int v; W(int x) : v(x) {} }; W w = @; return w.v;"),
        ("static_local", "static int r = @; return r;"),
        ("compound_assignment", "int g = 0; g += @; return g;"),
    ] {
        wp585_one_use(name, callee, statement, (1, 1));
    }
    wp585_one_use(
        "constexpr_callee",
        &format!("constexpr {callee}"),
        "int r = @; return r;",
        (1, 1),
    );
}

/// WP-585 (C++20 and C++23): forms near the kept ones that the front end does
/// prove, so the ordinary run respells the argument: `W(E(...))`, a call that
/// returns the class or the aggregate itself, and `+=` of a class. Each program
/// reads the text at run time and changes its value: the known limit of the
/// first test.
#[test]
fn wp585_classes_and_a_class_compound_assignment_are_respelled() {
    let callee = "int check(int v, const char *s) { return s[0] == 'd' ? v : v + 5; }";
    let class = "struct W { int v; W(int x) : v(x) {} };";
    let aggregate = "struct P { int a, b; };";
    for (name, callee, statement) in [
        ("class_cast", format!("{class}\n{callee}"), "W w = W(@); return w.v;"),
        (
            "class_result",
            format!(
                "{class}\nW check(int v, const char *s) {{ return W(s[0] == 'd' ? v : v + 5); }}"
            ),
            "W w = @; return w.v;",
        ),
        (
            "aggregate_result",
            format!(
                "{aggregate}\nP check(int v, const char *s) {{ return P{{s[0] == 'd' ? v : v + 5, 0}}; }}"
            ),
            "P p = @; return p.a;",
        ),
        (
            "class_compound_assignment",
            format!("struct G {{ int v = 0; void operator+=(int x) {{ v += x; }} }};\n{callee}"),
            "G g; g += @; return g.v;",
        ),
    ] {
        wp585_one_use(name, &callee, statement, (1, 6));
    }
}

/// WP-585 (C++20 and C++23), the same known limit: the front end's proof is
/// about the literal's array type. A callee that measures the text at run time
/// (`strlen`) sees its new length.
#[test]
fn wp585_callee_that_measures_the_text_sees_its_new_length() {
    let callee = "int check(int v, const char *s) { return v + int(__builtin_strlen(s)) - 14; }";
    // `::acme::detail::f(::acme::detail::S{})` has 24 characters more.
    wp585_one_use("strlen", callee, "int r = @; return r;", (1, 25));
}

/// One use `@` of the literal in `statement`; the program returns `before`, then
/// `after`. Where they differ, the ordinary run respells the argument and verify
/// lists it. Where they are equal, the run keeps the argument.
fn wp585_one_use(name: &str, callee: &str, statement: &str, (before, after): (i32, i32)) {
    let statement = statement.replace('@', "E(detail::f(S{}))");
    let source = format!(
        "{MOVE}{callee}\n#define E(e) check((e), #e)\nint use() {{ {statement} }}\n\
         int main() {{ return use() + marker_8; }}\nnamespace legacy {{ int apart() {{ return 0; }} }}\n"
    );
    for standard in ["c++20", "c++23"] {
        let tag = format!("wp585-one-{name}-{standard}");
        let (patch, report, _) = wp343_run_in(
            &test_root(&tag),
            &tag,
            &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
            &["m.cpp"],
            true,
            None,
            &[],
            standard,
            &|src, vfs| {
                let overlay = fs::read_to_string(vfs).unwrap();
                let image = overlay.split("\"external-contents\": \"").nth(1).expect("one file");
                let image = fs::read_to_string(image.split('"').next().unwrap()).unwrap();
                assert_eq!(wp585_result(src, &source), before, "{tag}: before");
                assert_eq!(wp585_result(src, &image), after, "{tag}: after\n{image}");
            },
        );
        assert!(patch.contains("+namespace acme { int apart()"), "{tag}: {patch}");
        wp343_verified(&tag, &report, &patch);
        let strings = get_field(&report, "strings");
        if before == after {
            assert!(!patch.contains("+int use()"), "{tag}: {patch}");
            assert!(strings.is_none(), "{tag}: {strings:?}");
        } else {
            assert!(patch.contains("E(::acme::detail::f(::acme::detail::S{}))"), "{tag}: {patch}");
            assert_eq!(get_u64(strings.unwrap(), "changed"), Some(1), "{tag}: {strings:?}");
        }
    }
}

const WP585_LENGTH: [&str; 4] = ["beside", "inside", "array", "deduced"];

/// The uses of the test above with the site ladders, which withdraw a whole
/// translation unit: each use has one of its own, beside one that reads
/// nothing and is migrated.
#[test]
fn wp585_ladders_withdraw_each_unit_where_the_length_of_the_literal_is_read() {
    let refused = refused_for(TEXTS);
    let mut cases = wp585_uses(&WP585_LENGTH);
    cases.push((cases.len(), "local", "unread"));
    let mut files = vec![("dep/lookup.h".to_owned(), LOOKUP.to_owned())];
    for case in &cases {
        let (n, shape, kind) = case;
        let (source, _) = wp585_program(&[*case], &format!("entry{n}"));
        files.push((format!("{shape}_{kind}.cpp"), source));
    }
    let files: Vec<_> = files.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
    let units: Vec<_> = files[1..].iter().map(|(name, _)| *name).collect();
    for standard in ["c++20", "c++23"] {
        let tag = format!("wp585-units-{standard}");
        let (patch, report, _) = wp343_run_in(
            &test_root(&tag),
            &tag,
            &files,
            &units,
            false,
            None,
            &["--site-ladders"],
            standard,
            &|_, _| (),
        );
        let changed: Vec<_> = patch.lines().filter(|l| l.starts_with("+++ ")).collect();
        assert!(matches!(changed[..], [f] if f.ends_with("local_unread.cpp")), "{tag}: {patch}");
        assert!(patch.contains("E24(::acme::detail::y(::acme::detail::Y{}))"), "{tag}: {patch}");
        // The report covers the edited unit alone, so the names the other
        // units keep (five in each) are obligations no observer of it saw.
        let observers = get_field(&report, "observers").unwrap();
        assert_eq!(get_u64(observers, "selected"), Some(1), "{tag}: {report:?}");
        assert_eq!(get_u64(observers, "verified"), Some(1), "{tag}: {report:?}");
        let spellings = get_field(&report, "spellings").unwrap();
        let Some(Value::Array(failed)) = get_field(spellings, "failed") else { panic!("{tag}") };
        assert_eq!(failed.len(), 24 * 5, "{tag}: {failed:?}");
        for name in failed {
            assert_eq!(get_str(name, "why"), Some("unseen"), "{tag}: {name:?}");
            assert!(!get_str(name, "file").unwrap().ends_with("local_unread.cpp"), "{name:?}");
        }
    }
    refused.runs(2);
}

#[test]
fn wp218_sizeof_stringized_argument_keeps_its_original_length() {
    assert_length_sensitive_argument(
        "wp218-str-sizeof",
        "#define EXPECT(expr) ((expr) + int(sizeof(#expr)))\n",
    );
}

#[test]
fn wp218_stringized_argument_keeps_deduced_array_bound() {
    assert_length_sensitive_argument(
        "wp218-str-deduction",
        "template <unsigned long N> int size_of(const char (&)[N]) { return int(N); }\n\
         #define EXPECT(expr) ((expr) + size_of(#expr))\n",
    );
}

#[test]
fn wp218_stringized_argument_keeps_selected_overload() {
    assert_length_sensitive_argument(
        "wp218-str-overload",
        "int sel(const char (&)[15]) { return 15; }\n\
         template <unsigned long N> int sel(const char (&)[N]) { return 99; }\n\
         #define EXPECT(expr) ((expr) + sel(#expr))\n",
    );
}

#[test]
fn wp218_nested_stringization_keeps_its_original_length() {
    assert_length_sensitive_argument(
        "wp218-str-nested-sizeof",
        "#define STR(x) #x\n#define XSTR(x) STR(x)\n\
         #define EXPECT(expr) ((expr) + int(sizeof(XSTR(expr))))\n",
    );
}

fn assert_length_sensitive_argument(tag: &str, prelude: &str) {
    let unrelated = "namespace legacy { int unrelated() { return 0; } }\n";
    let source = format!(
        "{MOVE}{prelude}int main() {{ return EXPECT(detail::f(S{{}})) - 16 + marker_8; }}\n\
         {unrelated}",
    );
    let (patch, report, summary) =
        wp343_run_edited(tag, &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"], false);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let classes =
        get_field(get_field(&summary, "stayer_census").unwrap(), "pinned_by_class").unwrap();
    // Kiln WP-5379 proves runtime pointer decay at plan time and rejects
    // length-observed / non-decaying stringized copies before the judge runs.
    assert_eq!(
        get_u64(classes, "spell_rejected:admit_image_lookup_failed"),
        Some(2),
        "{summary:?}"
    );
    assert!(
        !patch.lines().any(|line| line.starts_with('+') && line.contains("EXPECT(")),
        "{patch}"
    );
    assert!(patch.contains("+namespace acme { int unrelated()"), "{patch}");
    wp343_verified(tag, &report, &patch);
}

const MIXED: &str = "struct Opaque;
#define CONVERSIONS(T) \\
  inline T *unwrap(Opaque *p) { return reinterpret_cast<T *>(p); } \\
  inline Opaque *wrap(const T *p) { return reinterpret_cast<Opaque *>(const_cast<T *>(p)); }
namespace legacy {
struct Buffer {};
CONVERSIONS(Buffer)
}
";

#[test]
fn wp218_reasks_the_lookup_after_the_openings_pin() {
    let root = test_root("wp218-opening-retry");
    let summary = migrate(
        &root,
        "#include \"memory.h\"\nint main() { return detail::f(S{}) - 1 + marker_8; }\n",
        "stay legacy::Buffer\n",
        &[("memory.h", MIXED)],
        &[],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(get_u64(&summary, "rounds_run").is_some_and(|n| n > 1), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("::acme::detail::f(::acme::detail::S{})"), "{patch}");
    assert!(!patch.contains("+++ b/memory.h"), "{patch}");
}

#[test]
fn wp218_repeated_opening_refusal_pins_lookup_after_one_retry() {
    // Place `#include "memory.h"` before `MOVE`'s `CAT(marker_, __LINE__)` paste
    // so Kiln's A7 paste check does not refuse `memory.h` at the opening on
    // round 1. Round 1 refuses the opening on the first `#if 1` conditional
    // envelope (`hold()` stays, pinning only `Tag`), which makes `adl_on_tag(Tag)`
    // stay by ADL in round 2 and turns the second `#if 1` envelope mixed in the
    // SAME opening, exercising the per-opening one-retry cap.
    const HEADER: &str = "#pragma once\n\
namespace legacy {\n\
#if 1\n\
struct Tag {};\n\
int hold() { return 7; }\n\
#endif\n\
int later_hold() { return 1; }\n\
#if 1\n\
int adl_on_tag(Tag) { return 2; }\n\
int move_me() { return 3; }\n\
#endif\n\
}\n";
    let root = test_root("wp218-opening-retry-once");
    let main_src = format!(
        "#include \"memory.h\"\n{MOVE}int main() {{ return detail::f(S{{}}) - 1 + marker_9; }}\n"
    );
    let summary = run_with_options(
        &root,
        "0",
        &main_src,
        "stay legacy::hold()\nstay legacy::later_hold()\n",
        &[("dep/lookup.h", LOOKUP), ("memory.h", HEADER)],
        &[],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(get_u64(&rounds[0], "lookup_retries"), Some(2), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "lookup_retries"), Some(0), "{summary:?}");
    assert!(get_u64(&rounds[1], "pins_added").is_some_and(|n| n >= 3), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("+namespace acme::detail"), "{patch}");
}

/// WP-450: a failed post-image parse has no digest mismatch to attribute.
#[test]
fn wp218_stringized_static_assert_pins_the_argument_and_keeps_the_other_move() {
    let source = format!(
        "{MOVE}template <unsigned long N> constexpr int len_is_15() {{ static_assert(N == 15); return 0; }}\n\
         #define EXPECT(expr) ((expr) + len_is_15<sizeof(#expr)>())\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 1 + marker_8; }}\n\
         namespace legacy {{ int unrelated() {{ return 0; }} }}\n"
    );
    let tag = "wp218-stringized-static-assert";
    let (patch, report, summary) =
        wp343_run_edited(tag, &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"], false);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(2), "{summary:?}");
    assert!(patch.contains("+namespace acme { int unrelated()"), "{patch}");
    assert!(!patch.lines().any(|l| l.starts_with('+') && l.contains("EXPECT(")), "{patch}");
    wp343_verified(tag, &report, &patch);
}

const DIAGNOSTIC: &str = "int check(int value, const char *) { return value; }\n\
    #define EXPECT_IMPL(expr, diagnostic) check((expr), diagnostic)\n\
    #define EXPECT(expr) EXPECT_IMPL(expr, #expr)\n\
    int main() { return EXPECT(detail::f(S{})) - 1 + marker_8; }\n\
    namespace legacy { int unrelated() { return 0; } }\n";

/// WP-450: no judge means no certificate, even for a harmless literal.
#[test]
fn wp218_judge_disabled_stringized_takes_the_ordinary_refusal() {
    let root = test_root("wp218-stringized-disabled");
    let summary = migrate(&root, DIAGNOSTIC, "", &[], &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let classes =
        get_field(get_field(&summary, "stayer_census").unwrap(), "pinned_by_class").unwrap();
    assert_eq!(
        get_u64(classes, "spell_rejected:admit_image_lookup_failed"),
        Some(2),
        "{classes:?}"
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int unrelated()"), "{patch}");
    assert!(!patch.lines().any(|l| l.starts_with('+') && l.contains("EXPECT(")), "{patch}");
}

/// WP-450: at the round cap neither the failed edit nor the rest of the image is published.
#[test]
fn wp218_stringized_last_round_withholds_the_whole_image() {
    let root = test_root("wp218-stringized-last");
    let source = format!(
        "{MOVE}#define EXPECT(expr) ((expr) + int(sizeof(#expr)))\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 16 + marker_8; }}\n\
         namespace legacy {{ int unrelated() {{ return 0; }} }}\n"
    );
    let summary = run_with_options(
        &root,
        "1",
        &source,
        "",
        &[("dep/lookup.h", LOOKUP)],
        &["--max-rounds", "1"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("max_rounds"), "{summary:?}");
    assert_eq!(get_field(&summary, "overlay"), Some(&Value::Null));
    assert!(fs::read_to_string(root.join("final.patch")).unwrap_or_default().is_empty());
}

/// The first reader fails its guard in the judge, spending the single run-wide
/// Verify pass. The next fold still has an independent stringized edit in
/// `other.cpp`, which must pin because the judge budget is spent.
#[test]
fn wp218_spent_budget_pins_the_remaining_argument_on_the_next_fold() {
    let root = test_root("wp218-stringized-spent");
    // Dependent overload set whose move collides with an existing `acme::pick(long)`:
    // round 1 reaches the judge and is refuted there, spending the 1-pass budget.
    let first = "namespace acme { int pick(long) { return 99; } }\n\
                 namespace legacy {\n\
                 template <class T> int pick(T t) { return int(t); }\n\
                 int pick(int t) { return t; }\n\
                 }\n\
                 template <class T> int call(T t) { return legacy::pick(t); }\n\
                 int main() { return call(42L) - 42; }\n";
    let other = format!("{MOVE}{DIAGNOSTIC}")
        .replace("detail", "second")
        .replace("lookup.h", "other.h")
        .replace("marker_", "other_")
        .replace("main()", "helper()");
    let header = LOOKUP.replace("detail", "second");
    let summary = run_with_options(
        &root,
        "1",
        first,
        "",
        &[("dep/lookup.h", LOOKUP), ("dep/other.h", &header), ("other.cpp", &other)],
        &[],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    let pins: Vec<_> = rounds.iter().map(|r| get_u64(r, "pins_added").unwrap()).collect();
    assert_eq!(pins, [2, 2, 0], "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "m4.rq.judge.passes"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "m4.rq.judge.passes"), Some(0), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int unrelated()"), "{patch}");
    assert!(!patch.contains("acme::pick(t)"), "{patch}");
    assert!(!patch.contains("EXPECT(::acme::second::f"), "{patch}");
    // WP-266 review (F3): the second round's pins are the stringized argument's
    // subjects, each with an `adopted` line of that source (`spec/harness.md` §6.6).
    let explain = fs::read_to_string(root.join("store/pins-explain.2")).unwrap();
    let rows = pin_adoption::adopted(&[explain]);
    let keys: BTreeSet<&str> = rows.iter().map(|r| r[1].as_str()).collect();
    assert_eq!(keys.len(), 2, "{rows:?}");
    for key in keys {
        let mine: Vec<_> = rows.iter().filter(|r| r[1] == key).collect();
        assert!(
            mine.iter().any(|r| r[2] == "stringized_argument_mismatch"
                && r[3] == "source=stringized"
                && r[4] == format!("subject={key}")),
            "{rows:?}"
        );
        assert!(!mine.iter().any(|r| r[3] == "source=none"), "{rows:?}");
    }
}
