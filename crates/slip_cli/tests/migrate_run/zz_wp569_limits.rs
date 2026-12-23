//! Behaviour that the limits sections of `spec/landed/migrate/WP-569.md` state
//! otherwise. Each test pins what the run does today.
use super::*;

const DEP: &str = "#pragma once\nnamespace legacy {\n\
    struct B { static constexpr int k() { return 4; } };\n}\n\
    #define DEPK() B::k()\n";
const LAMBDA: &str = "[] { return DEPK(); }()";
const LADDERS: [&str; 3] = ["--site-ladders", "--judge-rounds", "10"];
const UNRELATED: &str = "namespace acme { int unrelated() { return 0; } }";
const ELSEWHERE: &str = "namespace acme { int elsewhere() { return 0; } }";
const THIRD: &str = "namespace acme { int third() { return 0; } }";

/// The stop reason, the verdict and the changed lines.
fn run(tag: &str, files: &[(&str, &str)], options: &[&str]) -> (String, String, Vec<String>) {
    let mut all = vec![("dep/dep.h", DEP)];
    all.extend(files);
    let tus: Vec<&str> = files.iter().map(|f| f.0).filter(|f| f.ends_with(".cpp")).collect();
    let (patch, report, summary) =
        wp343_run_image(&format!("zz-limits-{tag}"), &all, &tus, false, None, options, &|_, _| ());
    let lines = patch
        .lines()
        .filter(|l| l.starts_with("+namespace acme { int "))
        .map(|l| l[1..].to_owned())
        .collect();
    let verdict = get_str(&report, "verdict").unwrap_or("no image").to_owned();
    (get_str(&summary, "stop_reason").unwrap().to_owned(), verdict, lines)
}

fn beside(tag: &str, setup: &str, body: &str, options: &[&str]) -> (String, String, Vec<String>) {
    let a = format!(
        "#include \"dep/dep.h\"\n{setup}\n// apart\n// apart\nnamespace legacy {{ {body} }}\n\
         // apart\n// apart\nnamespace legacy {{ int unrelated() {{ return 0; }} }}\n"
    );
    let b = "namespace legacy { int elsewhere() { return 0; } }\n";
    run(tag, &[("a.cpp", &a), ("b.cpp", b)], options)
}

fn gives(stop: &str, verdict: &str, lines: &[&str]) -> (String, String, Vec<String>) {
    (stop.to_owned(), verdict.to_owned(), lines.iter().map(|l| (*l).to_owned()).collect())
}

/// "the name pins it, and all else moves": not in the site ladders, where the
/// rest of the file stays too.
#[test]
fn zz_a_name_in_a_class_head_keeps_its_whole_file_in_the_ladders() {
    let body = "struct alignas(DEPK()) A { int v; };";
    let ordinary = beside("head-ordinary", "", body, &[]);
    assert_eq!(ordinary, gives("refusal_free", "verified", &[UNRELATED, ELSEWHERE]));
    let ladders = beside("head-ladders", "", body, &LADDERS);
    assert_eq!(ladders, gives("refusal_free", "verified", &[ELSEWHERE]));
}

/// "in the site ladders only the file with the name stays": the rest of the file
/// moves beside an explicit instantiation of a function.
#[test]
fn zz_the_file_of_an_explicitly_instantiated_function_moves_in_the_ladders() {
    let body = format!(
        "template <int N> int f() {{ return N; }} }}\n// apart\n// apart\n\
         namespace legacy {{ template int f<{LAMBDA}>();"
    );
    let ladders = beside("instantiation", "", &body, &LADDERS);
    assert_eq!(ladders, gives("refusal_free", "not_verified", &[UNRELATED, ELSEWHERE]));
}

/// "the file with the refused name stays as it is and the others move": the
/// files that include a header with the refused name stay as well.
#[test]
fn zz_the_files_that_include_a_refused_name_stay_in_the_ladders() {
    let own = format!(
        "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {{ static_assert({LAMBDA} == 4); }}\n"
    );
    let files = [
        ("own.h", own.as_str()),
        ("a.cpp", "#include \"own.h\"\nnamespace legacy { int unrelated() { return 0; } }\n"),
        ("b.cpp", "#include \"own.h\"\nnamespace legacy { int elsewhere() { return 0; } }\n"),
        ("c.cpp", "namespace legacy { int third() { return 0; } }\n"),
    ];
    let (stop, _, lines) = run("header", &files, &LADDERS);
    assert_eq!((stop.as_str(), lines), ("refusal_free", vec![THIRD.to_owned()]));
}

/// `template <int N = [] { … }()>` and `concept C = [] { … }() == 4` "verify with
/// a lambda that is not generic": only while nothing uses them, and then a
/// generic lambda verifies as well.
#[test]
fn zz_a_use_not_the_kind_of_lambda_decides_the_verdict_of_a_default() {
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

/// "A refused name inside the `using enum` declaration itself gives no pin … The
/// run ends without an image": only at namespace scope. In a class or a block the
/// holder is pinned and all else moves.
#[test]
fn zz_a_name_in_a_using_enum_in_a_class_or_a_block_pins_its_holder() {
    let setup = "template <int N> struct Q { enum class E { ea = 4 }; };";
    for (tag, body) in [
        ("using-enum-class", "struct K { using enum Q<DEPK()>::E; };"),
        ("using-enum-block", "int f() { using enum Q<DEPK()>::E; return static_cast<int>(ea); }"),
    ] {
        let kept = beside(tag, setup, body, &[]);
        assert_eq!(kept, gives("refusal_free", "verified", &[UNRELATED, ELSEWHERE]), "{tag}");
    }
}
