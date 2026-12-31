//! Concrete split lookup and retry (`spec/landed/migrate/WP-450.md`).
use super::emitted_texts::listed_texts;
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

fn migrate(root: &Path, body: &str, policy: &str, files: &[(&str, &str)]) -> Value {
    let files: Vec<_> =
        std::iter::once(("dep/lookup.h", LOOKUP)).chain(files.iter().copied()).collect();
    run_with_options(root, "40", &format!("{MOVE}{body}"), policy, &files, &ONE_PASS)
}

#[test]
fn wp218_uses_the_exact_opening_for_nominal_lookup_refusals() {
    let root = test_root("wp218-exact-opening");
    let summary = migrate(&root, "int main() { return detail::f(S{}) - 1 + marker_8; }\n", "", &[]);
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

/// Two readers find another `f` for one text, so no spelling is right for both.
#[test]
fn wp218_readers_that_disagree_on_a_shared_reference_are_a_conflict() {
    let shared = "inline int call() { return detail::f(S{}); }\n";
    let main = "#include \"shared.h\"\nint main() { return call() - 1 + marker_8; }\n";
    let other = "namespace other {\nnamespace detail {\nstruct S {};\nint f(S) { return 2; }\n}\n\
                 using namespace detail;\n#include \"shared.h\"\n}\n";
    let files = [
        ("m.cpp", &*format!("{MOVE}{main}")),
        ("dep/lookup.h", LOOKUP),
        ("shared.h", shared),
        ("other.cpp", other),
    ];
    let causes = wp343_refused("wp218-disagree", &files, &["m.cpp", "other.cpp"]);
    assert_eq!(causes, ["sema_no_member shared.h:1"]);
}

#[test]
fn wp218_certifies_a_stringized_argument_in_the_exact_split() {
    let source = format!(
        "{MOVE}int check(int value, const char *) {{ return value; }}\n\
         #define EXPECT_IMPL(expr, diagnostic) check((expr), diagnostic)\n\
         #define EXPECT(expr) EXPECT_IMPL(expr, #expr)\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 1 + marker_8; }}\n",
    );
    let (patch, report, summary) = wp343_run_image(
        "wp218-stringized",
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
        true,
        &ONE_PASS,
        &|_, _| (),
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

/// Migrates [`wp585_program`] of `kinds` with the site ladders. The source returns
/// 0, and `after` is what the source with every argument respelled by hand
/// returns, and the image. Gives the image's changed lines, verify's report and the
/// summary; `root` keeps the files.
fn wp585_run(
    root: &Path,
    tag: &str,
    kinds: &[&str],
    after: i32,
    standard: &str,
) -> (Vec<String>, Value, Value) {
    let (source, respelled) = wp585_program(&wp585_uses(kinds), "main");
    let (patch, report, summary) = wp343_run_in(
        root,
        tag,
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
        true,
        &["--site-ladders"],
        standard,
        &|src, vfs| {
            let overlay = fs::read_to_string(vfs).unwrap();
            let image = overlay.split("\"external-contents\": \"").nth(1).expect("one file");
            let image = fs::read_to_string(image.split('"').next().unwrap()).unwrap();
            assert_eq!(wp585_result(src, &source), 0, "{tag}: before");
            assert_eq!(wp585_result(src, &respelled), after, "{tag}: by hand");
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
/// Known limit (`spec/verify.md` section 8, WP-285): the proof is about the
/// literal's array type. A program that reads its text at run time gives another
/// value after the move, here in every shape. Verify accepts the image and
/// names each function with a changed literal.
#[test]
fn wp585_a_printed_argument_read_at_run_time_is_published_stated_limit() {
    let kinds = ["unread", "text"];
    for standard in ["c++20", "c++23"] {
        let tag = format!("wp585-text-{standard}");
        let root = test_root(&tag);
        // Six shapes read the text, and each counts one.
        let (lines, report, summary) = wp585_run(&root, &tag, &kinds, 6, standard);
        assert_eq!(listed_texts(&summary).len(), 12, "{tag}");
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
}

/// WP-585 (C++20 and C++23): in the same shapes nothing is published where the
/// literal's array type reaches the value: `sizeof` beside the call and inside its
/// argument, an overload that takes the array by reference and one that deduces
/// its bound. Respelled by hand, each of the 24 functions returns 1 for its 0.
#[test]
fn wp585_length_of_the_literal_is_a_conflict_in_every_shape() {
    let (source, respelled) = wp585_program(&wp585_uses(&WP585_LENGTH), "main");
    for (standard, digest) in [("c++20", true), ("c++23", true), ("c++20", false), ("c++23", false)]
    {
        // The compared code lists each call, the digest the reader with verify's records.
        let judge = (!digest).then(one_pass::by_compiler);
        let root = test_root(&format!("wp585-length-{standard}-{digest}"));
        let rounds = root.join("rounds");
        let options = [&ONE_PASS[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
        let files = [("m.cpp", &*source), ("dep/lookup.h", LOOKUP)];
        let ended = wp343_migrate(&root, standard, &files, &["m.cpp"], &options);
        // The line of each call, and nothing else.
        let calls = source.lines().zip(1..).filter(|(line, _)| line.contains("(detail::"));
        let calls: BTreeSet<_> = calls.map(|(_, n)| format!("Changed m.cpp:{n}")).collect();
        if digest {
            assert_eq!(ended.0, 1, "{standard}: {}", ended.1);
            let list = json::parse(&fs::read(rounds.join("conflicts.json")).unwrap()).unwrap();
            let items = get_field(&list, "items").and_then(Value::as_array).unwrap();
            let [item] = &items[..] else { panic!("{standard}: {list:?}") };
            assert_eq!(get_str(item, "kind"), Some("digest_different"), "{standard}: {item:?}");
            let records = get_field(item, "records").unwrap();
            assert_eq!(get_u64(records, "count"), Some(24), "{standard}: {item:?}");
            // The list has the first 20 of them.
            let first = get_field(records, "first").and_then(Value::as_array).unwrap();
            let first = first.iter().map(|record| {
                let line = get_u64(get_field(record, "place").unwrap(), "line").unwrap();
                format!("{} m.cpp:{line}", get_str(record, "kind").unwrap())
            });
            let first: BTreeSet<_> = first.collect();
            assert_eq!((first.len(), first.is_subset(&calls)), (20, true), "{standard}: {first:?}");
            assert!(!root.join("final.patch").exists(), "{standard}");
        } else {
            let causes = causes_of(&root, &ended);
            assert_eq!(causes.len(), 24, "{standard}: {causes:?}");
            assert_eq!(BTreeSet::from_iter(causes), calls, "{standard}");
        }
        drop(judge);
        let src = root.join("src");
        assert_eq!(wp585_result(&src, &source), 0, "{standard}: before");
        assert_eq!(wp585_result(&src, &respelled), 24, "{standard}: by hand");
    }
}

/// WP-585 (C++20 and C++23): Kiln WP-5520 also proves the calls in these
/// init-statements and conditions of ordinary `if`, `switch`, `for` and `while`
/// statements, so the run respells them too. The next test has forms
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
        wp585_one_use(name, callee, statement, (1, 6), &ONE_PASS);
    }
}

/// The same positions in one pass that the outcome digest decides: the argument is
/// respelled, and a callee that reads the text at run time returns another value. A
/// stated limit (`spec/landed/migrate/WP-982.md` §3); the report names the text.
#[test]
fn limit_an_argument_in_a_position_that_is_not_proved_is_respelled_in_one_pass() {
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
        wp585_one_use(name, callee, statement, (1, 6), &ONE_PASS);
    }
    wp585_one_use(
        "constexpr_callee",
        &format!("constexpr {callee}"),
        "int r = @; return r;",
        (1, 6),
        &ONE_PASS,
    );
}

/// WP-585 (C++20 and C++23): forms near the kept ones that the front end does
/// prove, so the run respells the argument: `W(E(...))`, a call that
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
        wp585_one_use(name, &callee, statement, (1, 6), &ONE_PASS);
    }
}

/// WP-585 (C++20 and C++23), the same known limit: the front end's proof is
/// about the literal's array type. A callee that measures the text at run time
/// (`strlen`) sees its new length.
#[test]
fn wp585_callee_that_measures_the_text_sees_its_new_length() {
    let callee = "int check(int v, const char *s) { return v + int(__builtin_strlen(s)) - 14; }";
    // `::acme::detail::f(::acme::detail::S{})` has 24 characters more.
    wp585_one_use("strlen", callee, "int r = @; return r;", (1, 25), &ONE_PASS);
}

/// One use `@` of the literal in `statement`; the program returns `before`, then
/// `after`. Where they differ, the run respells the argument and verify
/// lists it. Where they are equal, the run keeps the argument.
fn wp585_one_use(
    name: &str,
    callee: &str,
    statement: &str,
    (before, after): (i32, i32),
    options: &[&str],
) {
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
            options,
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
}

#[test]
fn wp218_sizeof_a_stringized_argument_is_a_conflict() {
    assert_length_sensitive_argument(
        ("wp218-str-sizeof", ["Changed m.cpp:10", "digest_different m.cpp:10"]),
        "#define EXPECT(expr) ((expr) + int(sizeof(#expr)))\n",
    );
}

#[test]
fn wp218_array_bound_deduced_from_a_stringized_argument_is_a_conflict() {
    assert_length_sensitive_argument(
        ("wp218-str-deduction", ["Changed m.cpp:11", "digest_different m.cpp:9"]),
        "template <unsigned long N> int size_of(const char (&)[N]) { return int(N); }\n\
         #define EXPECT(expr) ((expr) + size_of(#expr))\n",
    );
}

#[test]
fn wp218_overload_selected_by_a_stringized_argument_is_a_conflict() {
    assert_length_sensitive_argument(
        ("wp218-str-overload", ["Changed m.cpp:12", "digest_different m.cpp:10"]),
        "int sel(const char (&)[15]) { return 15; }\n\
         template <unsigned long N> int sel(const char (&)[N]) { return 99; }\n\
         #define EXPECT(expr) ((expr) + sel(#expr))\n",
    );
}

#[test]
fn wp218_sizeof_a_nested_stringization_is_a_conflict() {
    assert_length_sensitive_argument(
        ("wp218-str-nested-sizeof", ["Changed m.cpp:12", "digest_different m.cpp:12"]),
        "#define STR(x) #x\n#define XSTR(x) STR(x)\n\
         #define EXPECT(expr) ((expr) + int(sizeof(XSTR(expr))))\n",
    );
}

/// The new name is longer, so an image with it returns another value. Kiln WP-5379
/// proves runtime pointer decay at plan time and rejects these copies before the
/// judge runs.
fn assert_length_sensitive_argument((tag, expected): (&str, [&str; 2]), prelude: &str) {
    let source = format!(
        "{MOVE}{prelude}int main() {{ return EXPECT(detail::f(S{{}})) - 16 + marker_8; }}\n\
         namespace legacy {{ int unrelated() {{ return 0; }} }}\n",
    );
    let causes = wp343_refused(tag, &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"]);
    assert_eq!(causes, expected, "{tag}");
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
fn wp218_moves_the_lookup_beside_an_opening_that_cannot_be_cut() {
    let root = test_root("wp218-opening-uncut");
    let summary = migrate(
        &root,
        "#include \"memory.h\"\nint main() { return detail::f(S{}) - 1 + marker_8; }\n",
        "stay legacy::Buffer\n",
        &[("memory.h", MIXED)],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+int main() { return acme::detail::f(acme::detail::S{})"), "{patch}");
    assert_eq!(patch.matches("\n+++ ").count(), 1, "{patch}");
    let (src, vfs) = (root.join("src"), root.join("vfs.json"));
    wp343_compile_image("wp218-opening-uncut", &src, &vfs, &["m.cpp"], &patch);
}

#[test]
fn wp218_moves_the_lookup_beside_an_opening_with_two_mixed_conditionals() {
    // `hold()` stays in the first `#if 1` of the opening. `adl_on_tag(Tag)` is
    // in the second one, beside `move_me()`.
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
    let root = test_root("wp218-opening-mixed");
    let main_src = format!(
        "#include \"memory.h\"\n{MOVE}int main() {{ return detail::f(S{{}}) - 1 + marker_9; }}\n"
    );
    let summary = run_with_options(
        &root,
        "40",
        &main_src,
        "stay legacy::hold()\nstay legacy::later_hold()\n",
        &[("dep/lookup.h", LOOKUP), ("memory.h", HEADER)],
        &ONE_PASS,
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+int main() { return acme::detail::f(acme::detail::S{})"), "{patch}");
    assert_eq!(patch.matches("\n+++ ").count(), 1, "{patch}");
    let (src, vfs) = (root.join("src"), root.join("vfs.json"));
    wp343_compile_image("wp218-opening-mixed", &src, &vfs, &["m.cpp"], &patch);
}

/// WP-450: an image with the new name does not parse.
#[test]
fn wp218_static_assert_of_a_stringized_length_is_a_conflict() {
    let source = format!(
        "{MOVE}template <unsigned long N> constexpr int len_is_15() {{ static_assert(N == 15); return 0; }}\n\
         #define EXPECT(expr) ((expr) + len_is_15<sizeof(#expr)>())\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 1 + marker_8; }}\n\
         namespace legacy {{ int unrelated() {{ return 0; }} }}\n"
    );
    let tag = "wp218-stringized-static-assert";
    let causes = wp343_refused(tag, &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"]);
    assert_eq!(causes, ["sema_static_assert_requirement_failed m.cpp:9"]);
}

const DIAGNOSTIC: &str = "int check(int value, const char *) { return value; }\n\
    #define EXPECT_IMPL(expr, diagnostic) check((expr), diagnostic)\n\
    #define EXPECT(expr) EXPECT_IMPL(expr, #expr)\n\
    int main() { return EXPECT(detail::f(S{})) - 1 + marker_8; }\n\
    namespace legacy { int unrelated() { return 0; } }\n";

/// One reader's image finds another overload, and nothing is published. The
/// other reader has a stringized argument that moves alone
/// (`wp218_certifies_a_stringized_argument_in_the_exact_split`).
#[test]
fn wp218_a_refuted_overload_beside_a_stringized_argument_is_a_conflict() {
    // Dependent overload set whose move collides with an existing `acme::pick(long)`:
    // the judge refutes it.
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
    let files = [
        ("m.cpp", first),
        ("dep/lookup.h", LOOKUP),
        ("dep/other.h", &header),
        ("other.cpp", &other),
    ];
    let causes = wp343_refused("wp218-stringized-refuted", &files, &["m.cpp", "other.cpp"]);
    assert_eq!(causes, ["denotes_other m.cpp:6", "digest_different m.cpp:6"]);
}
