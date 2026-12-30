//! The limits `spec/landed/migrate/WP-569.md` states, and what the site ladders
//! make of the same programs. Each test pins what the run does today.
use super::*;

pub(super) const DEP: &str = "#pragma once\nnamespace legacy {\n\
    struct B { static constexpr int k() { return 4; } };\n}\n\
    #define DEPK() B::k()\n";
pub(super) const LAMBDA: &str = "[] { return DEPK(); }()";
const LADDERS: [&str; 3] = ["--site-ladders", "--judge-rounds", "10"];
const UNRELATED: &str = "namespace acme { int unrelated() { return 0; } }";
const ELSEWHERE: &str = "namespace acme { int elsewhere() { return 0; } }";
const THIRD: &str = "namespace acme { int third() { return 0; } }";

/// What a run gives: the stop reason, the verdict and the changed lines.
type Given = (String, String, Vec<String>);

/// Why no comparison decides a reader that no edit reaches.
pub(super) const NOT_REACHED: &str = "it reads no file that the image changes";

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

/// An explicit instantiation whose argument holds the lambda, and a function in
/// another file.
pub(super) fn instantiation() -> [(&'static str, String); 2] {
    let body = format!(
        "template <int N> int f() {{ return N; }} }}\n// apart\n// apart\n\
         namespace legacy {{ template int f<{LAMBDA}>();"
    );
    [("a.cpp", source("", &body)), (OTHER.0, OTHER.1.to_owned())]
}

/// `value` in a `static_assert` of a header that two files include, and a file
/// that does not include it.
pub(super) fn header_with(value: &str) -> [(&'static str, String); 4] {
    let own = format!(
        "#pragma once\n#include \"dep/dep.h\"\n\
         namespace legacy {{ static_assert({value} == 4); }}\n"
    );
    let unit = |name| format!("namespace legacy {{ int {name}() {{ return 0; }} }}\n");
    let with = |name| format!("#include \"own.h\"\n{}", unit(name));
    [
        ("own.h", own),
        ("a.cpp", with("unrelated")),
        ("b.cpp", with("elsewhere")),
        ("c.cpp", unit("third")),
    ]
}

/// The files as the runs here take them.
fn texts<'a>(files: &'a [(&'static str, String)]) -> Vec<(&'a str, &'a str)> {
    files.iter().map(|(path, text)| (*path, text.as_str())).collect()
}

/// Runs [`source`] beside another translation unit.
fn beside(tag: &str, setup: &str, body: &str, options: &[&str]) -> Given {
    run(tag, &[("a.cpp", &source(setup, body)), OTHER], options)
}

fn gives(stop: &str, verdict: &str, lines: &[&str]) -> Given {
    (stop.to_owned(), verdict.to_owned(), lines.iter().map(|l| (*l).to_owned()).collect())
}

/// In the site ladders nothing is published, and the readers verify does not
/// accept are those of `unaccepted`. Only undecided rows that are equal in both
/// images speak against each, and `detail` says why the comparison does not decide them
/// (WP-794).
fn withheld(
    tag: &str,
    files: &[(&str, &str)],
    options: &[&str],
    detail: Option<&str>,
    unaccepted: &[&str],
) {
    let options = [&LADDERS[..], options].concat();
    let (given, summary) = run_and_summary_at("c++20", tag, files, &options);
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
        // On the records alone the row itself is the reason.
        let (why, kind) = match detail {
            Some(_) => ("undecided", None),
            None => ("finding", Some("derived_indeterminate")),
        };
        assert_eq!(get_str(reason, "reason"), Some(why), "{tag}: {reader:?}");
        assert_eq!(get_str(reason, "detail"), detail, "{tag}: {reader:?}");
        if kind.is_some() {
            assert_eq!(get_str(reason, "kind"), kind, "{tag}: {reader:?}");
        }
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
/// That is so with `--records-only`: otherwise the comparison decides the
/// row (`closed_world_limits.rs`). WP-643 is to let verify read the unit.
#[test]
fn wp569_ladder_limit_the_file_of_an_explicitly_instantiated_function() {
    let files = instantiation();
    withheld("instantiation", &texts(&files), &["--records-only"], None, &["a.cpp"]);
}

/// A refused name in a header, in the site ladders. The files that include the
/// header stay, and a file that does not include it moves. With the name in a
/// lambda of its `static_assert` nothing is published: verify accepts neither of the files
/// that include it (`unsupported local/closure-owner`, equal before and after),
/// though the run edits neither (WP-571). Before that rule the third file's
/// function moved here too, in a right image. The comparison does
/// not decide them (WP-794, `closed_world_limits.rs`), as no edit
/// reaches the two files. WP-643 is to let verify read them.
#[test]
fn wp569_ladder_limit_the_files_that_include_a_refused_name() {
    for (tag, value) in [("header-name", "DEPK()"), ("header-lambda", LAMBDA)] {
        let files = header_with(value);
        let files = texts(&files);
        if value == LAMBDA {
            withheld(tag, &files, &[], Some(NOT_REACHED), &["a.cpp", "b.cpp"]);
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

/// A use through a namespace-scope `using enum E;` stopped the ordinary run with
/// `unit_unknown` until WP-580, which no longer pins the name the `using enum`
/// introduces. A use from inside, in the same opening or in another, moves with
/// the enumeration. So does one from outside (`legacy::a`), which is respelled. Until
/// Kiln's WP-5578 gave the owner of that name it was held, and the enumeration and
/// the `using enum` stayed with it.
#[test]
fn wp569_a_use_through_a_using_enum_at_namespace_scope_does_not_stop_the_run() {
    let scoped = "enum class E { a = 4 }; using enum E;";
    let inside = "int g() { return static_cast<int>(a); }";
    let outside = "}\nint g() { return static_cast<int>(legacy::a); }\nnamespace legacy {";
    let same = format!("namespace acme {{ {scoped} {inside} }}");
    let first = format!("namespace acme {{ {scoped} }}");
    let used = "int g() { return static_cast<int>(acme::a); }";
    let second = format!("namespace acme {{ {inside} }}");
    let reopened = format!("}}\n// apart\n// apart\nnamespace legacy {{ {inside}");
    for (tag, user, moved) in [
        ("use-outside", outside, vec![first.as_str(), used, "namespace acme { }"]),
        ("use-inside", inside, vec![same.as_str()]),
        ("use-inside-reopened", &reopened, vec![&first, &second]),
    ] {
        let a = source("", &format!("{scoped} {user}"));
        let lines = [&moved[..], &[UNRELATED, ELSEWHERE]].concat();
        for standard in ["c++20", "c++23"] {
            let tag = format!("{tag}-{standard}");
            let (run, pins) = run_and_pins_at(standard, &tag, &[("a.cpp", &a), OTHER], &[]);
            assert_eq!(run, gives("refusal_free", "verified", &lines), "{tag}");
            assert_eq!(pins, Some(0), "{tag}");
        }
    }
}
