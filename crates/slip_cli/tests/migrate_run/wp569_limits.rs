//! The limits `spec/landed/migrate/WP-569.md` states, and what the site ladders
//! make of the same programs. Each test pins what the run does today.
use super::*;

const DEP: &str = "#pragma once\nnamespace legacy {\n\
    struct B { static constexpr int k() { return 4; } };\n}\n\
    #define DEPK() B::k()\n";
const LAMBDA: &str = "[] { return DEPK(); }()";
const LADDERS: [&str; 3] = ["--site-ladders", "--judge-rounds", "10"];
const UNRELATED: &str = "namespace acme { int unrelated() { return 0; } }";
const ELSEWHERE: &str = "namespace acme { int elsewhere() { return 0; } }";
const THIRD: &str = "namespace acme { int third() { return 0; } }";

/// What a run gives: the stop reason, the verdict and the changed lines.
type Given = (String, String, Vec<String>);

fn run(tag: &str, files: &[(&str, &str)], options: &[&str]) -> Given {
    run_and_pins(tag, files, options).0
}

/// What the run gives, and the pins of its first round.
fn run_and_pins(tag: &str, files: &[(&str, &str)], options: &[&str]) -> (Given, Option<u64>) {
    run_and_pins_at("c++20", tag, files, options)
}

/// [`run_and_pins`] at the C++ standard `standard`.
fn run_and_pins_at(
    standard: &str,
    tag: &str,
    files: &[(&str, &str)],
    options: &[&str],
) -> (Given, Option<u64>) {
    let (given, summary) = run_and_summary_at(standard, tag, files, options);
    (given, get_u64(&rounds_of(&summary)[0], "pins_added"))
}

/// What the run gives at the C++ standard `standard`, and its summary.
fn run_and_summary_at(
    standard: &str,
    tag: &str,
    files: &[(&str, &str)],
    options: &[&str],
) -> (Given, Value) {
    let mut all = vec![("dep/dep.h", DEP)];
    all.extend(files);
    let is_source = |f: &&str| Path::new(f).extension().is_some_and(|e| e == "cpp");
    let tus: Vec<&str> = files.iter().map(|f| f.0).filter(is_source).collect();
    let tag = format!("wp569-limits-{tag}");
    let root = test_root(&format!("wp343-{tag}"));
    let (patch, report, summary) =
        wp343_run_in(&root, &tag, &all, &tus, false, None, options, standard, &|_, _| ());
    let lines = patch
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .map(|l| l[1..].to_owned())
        .collect();
    let verdict = get_str(&report, "verdict").unwrap_or("no image").to_owned();
    ((get_str(&summary, "stop_reason").unwrap().to_owned(), verdict, lines), summary)
}

/// `a.cpp`: `setup`, `body` in an opening of `legacy`, and an unrelated function
/// in another opening.
fn source(setup: &str, body: &str) -> String {
    format!(
        "#include \"dep/dep.h\"\n{setup}\n// apart\n// apart\nnamespace legacy {{ {body} }}\n\
         // apart\n// apart\nnamespace legacy {{ int unrelated() {{ return 0; }} }}\n"
    )
}

const OTHER: (&str, &str) = ("b.cpp", "namespace legacy { int elsewhere() { return 0; } }\n");

/// Runs [`source`] beside another translation unit.
fn beside(tag: &str, setup: &str, body: &str, options: &[&str]) -> Given {
    run(tag, &[("a.cpp", &source(setup, body)), OTHER], options)
}

fn gives(stop: &str, verdict: &str, lines: &[&str]) -> Given {
    (stop.to_owned(), verdict.to_owned(), lines.iter().map(|l| (*l).to_owned()).collect())
}

/// In the site ladders nothing is published, and the readers verify does not
/// accept are those of `unaccepted`, each for one finding of the kind `kind` (WP-571).
fn withheld(tag: &str, files: &[(&str, &str)], kind: &str, unaccepted: &[&str]) {
    let (given, summary) = run_and_summary_at("c++20", tag, files, &LADDERS);
    assert_eq!(given, gives("reader_not_accepted", "no image", &[]), "{tag}");
    let listed = get_field(&summary, "not_accepted").unwrap();
    let Some(Value::Array(readers)) = get_field(listed, "readers") else {
        panic!("{tag}: {listed:?}");
    };
    let mut names = Vec::new();
    for reader in readers {
        let main = Path::new(get_str(reader, "main").unwrap());
        names.push(main.file_name().unwrap().to_str().unwrap());
        assert_eq!(get_str(reader, "state"), Some("mismatch"), "{tag}: {reader:?}");
        let reason = get_field(reader, "reason").unwrap();
        assert_eq!(get_str(reason, "reason"), Some("finding"), "{tag}: {reader:?}");
        assert_eq!(get_str(reason, "kind"), Some(kind), "{tag}: {reader:?}");
        assert_eq!(get_u64(reason, "n"), Some(1), "{tag}: {reader:?}");
    }
    assert_eq!(names, unaccepted, "{tag}");
}

/// Without the site ladders a name in a class head keeps the class and all else
/// moves. In them the rest of its file stays too.
#[test]
fn wp569_a_name_in_a_class_head_keeps_its_whole_file_in_the_ladders() {
    let body = "struct alignas(DEPK()) A { int v; };";
    let ordinary = beside("head-ordinary", "", body, &[]);
    assert_eq!(ordinary, gives("refusal_free", "verified", &[UNRELATED, ELSEWHERE]));
    let ladders = beside("head-ladders", "", body, &LADDERS);
    assert_eq!(ladders, gives("refusal_free", "verified", &[ELSEWHERE]));
}

/// In the site ladders an explicit instantiation of a function whose argument
/// holds the lambda withholds the whole run, also the function of the other
/// file. Verify does not account for this lambda (`unsupported
/// local/closure-owner`, equal before and after), and a ladder run publishes
/// only what verify accepts for every reader (WP-571). Before that rule it
/// published a right image with both functions moved, as `not_verified`.
/// WP-643 is to let verify read the unit; WP-616 is to stop a row that is
/// equal before and after from withholding a run.
#[test]
fn wp569_ladder_limit_the_file_of_an_explicitly_instantiated_function() {
    let body = format!(
        "template <int N> int f() {{ return N; }} }}\n// apart\n// apart\n\
         namespace legacy {{ template int f<{LAMBDA}>();"
    );
    let files = [("a.cpp", &*source("", &body)), OTHER];
    withheld("instantiation", &files, "derived_indeterminate", &["a.cpp"]);
}

/// A refused name in a header, in the site ladders. The files that include the
/// header stay, and a file that does not include it moves. With the name in a
/// lambda of its `static_assert` nothing is published: verify accepts neither of the files
/// that include it (`unsupported local/closure-owner`, equal before and after),
/// though the run edits neither (WP-571). Before that rule the third file's
/// function moved here too, in a right image. WP-643 and WP-616 are to treat
/// it, as in the test above.
#[test]
fn wp569_ladder_limit_the_files_that_include_a_refused_name() {
    for (tag, value) in [("header-name", "DEPK()"), ("header-lambda", LAMBDA)] {
        let own = format!(
            "#pragma once\n#include \"dep/dep.h\"\n\
             namespace legacy {{ static_assert({value} == 4); }}\n"
        );
        let files = [
            ("own.h", own.as_str()),
            ("a.cpp", "#include \"own.h\"\nnamespace legacy { int unrelated() { return 0; } }\n"),
            ("b.cpp", "#include \"own.h\"\nnamespace legacy { int elsewhere() { return 0; } }\n"),
            ("c.cpp", "namespace legacy { int third() { return 0; } }\n"),
        ];
        if value == LAMBDA {
            withheld(tag, &files, "indeterminate", &["a.cpp", "b.cpp"]);
        } else {
            let (stop, _, lines) = run(tag, &files, &LADDERS);
            assert_eq!((stop.as_str(), lines), ("refusal_free", vec![THIRD.to_owned()]), "{tag}");
        }
    }
}

/// A lambda in the default of a template parameter or in a concept is
/// `not_verified` once something uses the default or the concept, and verifies
/// while nothing does. A generic lambda gives the same.
#[test]
fn wp569_a_use_not_the_kind_of_lambda_decides_the_verdict_of_a_default() {
    let generic = "[](auto) { return DEPK(); }(0)";
    for (kind, lambda) in [("plain", LAMBDA), ("generic", generic)] {
        let default = format!("template <int N = {lambda}> int df() {{ return N; }}");
        let concept = format!("template <class T> concept C = {lambda} == 4;");
        for (place, declaration, used) in [
            ("default", &default, "int u() { return df<>(); }"),
            ("concept", &concept, "int u() { return C<int> ? 1 : 0; }"),
        ] {
            let tag = format!("{place}-{kind}");
            let unused = beside(&format!("{tag}-unused"), "", declaration, &[]);
            assert_eq!(unused.1, "verified", "{tag}");
            let used = beside(&format!("{tag}-used"), "", &format!("{declaration} {used}"), &[]);
            assert_eq!(used.1, "not_verified", "{tag}");
        }
    }
}

const ENUMERATION: &str = "template <int N> struct Q { enum class E { ea = 4 }; };";

/// A refused name inside a `using enum` declaration in a class or a block pins
/// its holder, and all else moves. At namespace scope it does not
/// ([`wp569_a_using_enum_at_namespace_scope_and_a_deduction_guide`]).
#[test]
fn wp569_a_name_in_a_using_enum_in_a_class_or_a_block_pins_its_holder() {
    for (tag, body) in [
        ("using-enum-class", "struct K { using enum Q<DEPK()>::E; };"),
        ("using-enum-block", "int f() { using enum Q<DEPK()>::E; return static_cast<int>(ea); }"),
    ] {
        let kept = beside(tag, ENUMERATION, body, &[]);
        assert_eq!(kept, gives("refusal_free", "verified", &[UNRELATED, ELSEWHERE]), "{tag}");
    }
}

/// `migrate run` over [`source`] ends with exit 1, no patch and an error that has
/// `error` in it.
fn stops(tag: &str, setup: &str, body: &str, error: &str) {
    let root = test_root(&format!("wp569-limits-{tag}"));
    let (src, patch) = (root.join("src"), root.join("final.patch"));
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    fs::write(dep.join("dep.h"), DEP).unwrap();
    fs::write(src.join("a.cpp"), source(setup, body)).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    let store = root.join("store");
    for (flag, path) in [
        ("--db", &cdb),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &store),
        ("--patch", &patch),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, _, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 1, "{tag}: {err}");
    assert!(err.contains("unit_unknown") && err.contains(error), "{tag}: {err}");
    let text = fs::read_to_string(&patch).unwrap_or_default();
    assert_eq!(text, "", "{tag}");
}

/// Without the site ladders:
/// - a refused name inside a `using enum` declaration at namespace scope gives no
///   pin, and the run ends without an image, in a lambda or not;
/// - a lambda with a refused name in a parameter's type of a deduction guide
///   that is no template keeps the guide, and the run is `not_verified` where the
///   name alone verifies;
/// - a lambda there in a guide template stops the run, with a refused name or
///   without one.
#[test]
fn wp569_a_using_enum_at_namespace_scope_and_a_deduction_guide() {
    for (tag, name) in [("using-enum-plain", "DEPK()"), ("using-enum-lambda", LAMBDA)] {
        let a = source(ENUMERATION, &format!("using enum Q<{name}>::E;"));
        let (run, pins) = run_and_pins(tag, &[("a.cpp", &a), OTHER], &[]);
        assert_eq!(run, gives("verify_rejected", "no image", &[]), "{tag}");
        assert_eq!(pins, Some(0), "{tag}");
    }
    let argument = "template <int> struct Arg {};";
    let class = "template <class T> struct Dg { Dg(T *, int) {} };";
    for (tag, name, verdict) in
        [("guide-plain", "DEPK()", "verified"), ("guide-lambda", LAMBDA, "not_verified")]
    {
        let guide = format!("{class} Dg(Arg<{name}>) -> Dg<int>;");
        let run = beside(tag, argument, &guide, &[]);
        assert_eq!(run, gives("refusal_free", verdict, &[UNRELATED, ELSEWHERE]), "{tag}");
    }
    for (tag, lambda) in
        [("guide-template", LAMBDA), ("guide-template-no-name", "[] { return 4; }()")]
    {
        let guide = format!("{class} template <class T> Dg(T *, Arg<{lambda}>) -> Dg<T>;");
        stops(
            tag,
            argument,
            &guide,
            "ownership_unkeyed: made entity legacy::<deduction guide for Dg>",
        );
    }
}

/// `body` in an opening of `legacy` runs through at C++20 and C++23, and the
/// unrelated functions of both translation units move.
fn runs_through(tag: &str, setup: &str, body: &str) {
    for standard in ["c++20", "c++23"] {
        let tag = format!("{tag}-{standard}");
        let ((stop, _, lines), _) =
            run_and_pins_at(standard, &tag, &[("a.cpp", &source(setup, body)), OTHER], &[]);
        assert_eq!(stop, "refusal_free", "{tag}");
        for line in [UNRELATED, ELSEWHERE] {
            assert!(lines.iter().any(|l| l == line), "{tag}: {lines:?}");
        }
    }
}

/// A block-scope `extern` declaration in a lambda fails the extract only where Kiln
/// gives the lambda to the namespace, not where a declaration owns it.
#[test]
fn wp569_a_block_scope_extern_in_a_lambda_a_declaration_owns_moves() {
    let lambda = "[] { extern int gv; return 8; }()";
    for (tag, body) in [
        ("template-head", "template <class T> struct alignas($) A { T v; };"),
        ("nested-head", "struct O { struct alignas($) I { int v; }; };"),
        ("local-head", "int f() { struct alignas($) I { int v; }; return 0; }"),
        ("variable-head", "struct alignas($) A { int v; } a;"),
        ("class-assert", "struct S { static_assert($ == 8); };"),
        ("block-assert", "int f() { static_assert($ == 8); return 0; }"),
    ] {
        runs_through(tag, "namespace legacy { int gv = 1; }", &body.replace('$', lambda));
    }
}

/// A lambda in a parameter's type of a guide template at namespace scope stops the run
/// ([`wp569_a_using_enum_at_namespace_scope_and_a_deduction_guide`]). One in a guide
/// template of a member class template, or in a parameter's default argument, does not.
#[test]
fn wp569_a_lambda_in_a_guide_template_that_does_not_stop_the_run() {
    let class = "template <class T> struct Dg { Dg(T *, int) {} };";
    let member = format!(
        "struct O {{ {class} template <class T> Dg(T *, Arg<[] {{ return 4; }}()>) -> Dg<T>; }};"
    );
    let default =
        format!("{class} template <class T> Dg(T *, char, int = [] {{ return 4; }}()) -> Dg<T>;");
    for (tag, body) in [("member-guide", member), ("default-argument", default)] {
        runs_through(tag, "template <int> struct Arg {};", &body);
    }
}

/// A use through a namespace-scope `using enum E;` stopped the ordinary run with
/// `unit_unknown` until WP-580, which no longer pins the name the `using enum`
/// introduces. A use from inside, in the same opening or in another, moves with
/// the enumeration. The name in a use from outside (`legacy::a`) is held, so the
/// enumeration and the `using enum` stay and the rest moves. Verify accepts both
/// files of that image and has no finding, the use included. The image is
/// `not_verified` for two stale rows, `legacy::E` of the `using enum` that stays
/// and the `legacy::a` it introduces: they are in no kept list
/// (`spec/landed/migrate/WP-580.md`, "Limits").
#[test]
fn wp569_a_use_through_a_using_enum_at_namespace_scope_does_not_stop_the_run() {
    let scoped = "enum class E { a = 4 }; using enum E;";
    let inside = "int g() { return static_cast<int>(a); }";
    let outside = "}\nint g() { return static_cast<int>(legacy::a); }\nnamespace legacy {";
    let same = format!("namespace acme {{ {scoped} {inside} }}");
    let first = format!("namespace acme {{ {scoped} }}");
    let second = format!("namespace acme {{ {inside} }}");
    let reopened = format!("}}\n// apart\n// apart\nnamespace legacy {{ {inside}");
    for (tag, user, verdict, moved, pinned) in [
        ("use-outside", outside, "not_verified", vec!["namespace acme { }"], 1),
        ("use-inside", inside, "verified", vec![same.as_str()], 0),
        ("use-inside-reopened", &reopened, "verified", vec![&first, &second], 0),
    ] {
        let a = source("", &format!("{scoped} {user}"));
        let lines = [&moved[..], &[UNRELATED, ELSEWHERE]].concat();
        for standard in ["c++20", "c++23"] {
            let tag = format!("{tag}-{standard}");
            let (run, pins) = run_and_pins_at(standard, &tag, &[("a.cpp", &a), OTHER], &[]);
            assert_eq!(run, gives("refusal_free", verdict, &lines), "{tag}");
            assert_eq!(pins, Some(pinned), "{tag}");
        }
    }
}
