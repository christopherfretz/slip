//! WP-474. A using-declaration that is respelled to a namespace with a
//! function of the same name can select that one. Nothing is published then.
use super::*;

const EXISTING: &str = "#pragma once\nnamespace acme {\ninline int f(long) { return 2; }\n}\n";
const USING: &str = "#pragma once\n#include \"n.h\"\nnamespace legacy {\ninline int f(int) { return 1; }\n}\n\
                    namespace client {\nusing legacy::f;\ninline int g() { return f(1L); }\n}\n";
const MAIN: &str = "#include \"t.h\"\nint use_a() { return client::g() + acme::f(1L); }\n";

/// The call of `g` finds the function of `acme`. The digest is different at its body, and
/// verify's records of `t.h` have the using-declaration and what it brings.
const CAPTURED: [&str; 5] = [
    "Added t.h:7",
    "Added t.h:7",
    "Removed t.h:7",
    "denotes_other t.h:8",
    "digest_different t.h:8",
];

/// The causes for which the header `t.h` that `a.cpp` reads is not published.
fn refused(tag: &str, files: &[(&str, &str)]) -> Vec<String> {
    wp343_refused(tag, files, &["a.cpp"])
}

/// The run publishes an image, and `check` holds for the program built from it.
fn run(tag: &str, files: &[(&str, &str)], options: &[&str], check: &str) -> (String, Value) {
    let root = test_root(tag);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    args.extend(os(options));
    for (name, source) in files {
        fs::write(root.join(name), source).unwrap();
        args.extend(["--owned".into(), root.join(name).into()]);
    }
    let policy = root.join("policy");
    fs::write(&policy, "").unwrap();
    for (flag, path) in [
        ("--policy", policy),
        ("--db", write_cdb(&root, oracle::oracle().as_command_word(), &["a.cpp"])),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
        ("--declared", root.join("declared.decl")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert!(get_str(&summary, "overlay").is_some(), "{tag}: {summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let exe = root.join("run");
    let src = root.join("check.cpp");
    fs::write(&src, format!("#include \"a.cpp\"\nint main() {{ return ({check}) ? 0 : 1; }}\n"))
        .unwrap();
    assert_eq!(clang_runs_fixture(&src, &exe, Some(&root.join("vfs.json"))), 0, "{patch}");
    (patch, summary)
}

#[test]
fn wp474_new_root_same_named_function_is_not_accepted() {
    let causes = refused("wp474-new-root", &[("n.h", EXISTING), ("t.h", USING), ("a.cpp", MAIN)]);
    assert_eq!(causes, CAPTURED);
}

/// Another opening of the same file could move alone. It is not published.
#[test]
fn wp474_independent_opening_in_the_same_file_is_not_published() {
    let t = format!("{USING}namespace legacy {{ inline int independent() {{ return 4; }} }}\n");
    let causes = refused("wp474-same-file", &[("n.h", EXISTING), ("t.h", &t), ("a.cpp", MAIN)]);
    assert_eq!(causes, CAPTURED);
}

#[test]
fn wp474_exact_match_cannot_merge_the_two_definitions() {
    let n = EXISTING.replace("f(long)", "f(int)");
    let causes = refused("wp474-exact", &[("n.h", &n), ("t.h", USING), ("a.cpp", MAIN)]);
    assert_eq!(causes, ["sema_redefinition t.h:4"]);
}

#[test]
fn wp474_block_scope_using_cannot_select_another_function() {
    let t =
        USING.replace("using legacy::f;\ninline int g() {", "inline int g() { using legacy::f;");
    let causes = refused("wp474-block", &[("n.h", EXISTING), ("t.h", &t), ("a.cpp", MAIN)]);
    assert_eq!(causes, ["Changed t.h:7", "digest_different t.h:7"]);
}

#[test]
fn wp474_new_root_template_does_not_capture_the_call() {
    let n = EXISTING.replace("inline int f(long)", "template<class T> inline int f(T)");
    let causes = refused("wp474-template", &[("n.h", &n), ("t.h", USING), ("a.cpp", MAIN)]);
    assert_eq!(causes, CAPTURED);
}

#[test]
fn wp474_two_headers_are_both_listed() {
    let n = format!("{EXISTING}namespace acme {{ inline int h(long) {{ return 3; }} }}\n");
    let other = USING.replace("client", "second").replace("f(", "h(").replace("::f;", "::h;");
    let main = format!(
        "#include \"other.h\"\n{MAIN}int other() {{ return second::g() + acme::h(1L); }}\n"
    );
    let files = [("n.h", &*n), ("t.h", USING), ("other.h", &*other), ("a.cpp", &*main)];
    assert_eq!(
        refused("wp474-two", &files),
        [
            "Added other.h:7",
            "Added other.h:7",
            "Added t.h:7",
            "Added t.h:7",
            "Removed other.h:7",
            "Removed t.h:7",
            "denotes_other other.h:8",
            "denotes_other t.h:8",
            "digest_different t.h:8"
        ]
    );
}

#[test]
fn wp474_no_competitor_still_moves() {
    let n = EXISTING.replace("f(long)", "x(long)");
    let a = MAIN.replace("acme::f", "acme::x");
    let (patch, summary) = run(
        "wp474-control",
        &[("n.h", &n), ("t.h", USING), ("a.cpp", &a)],
        &ONE_PASS,
        "client::g() == 1 && acme::f(1) == 1",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(patch.contains("acme::f;"), "{patch}");
}

fn judged_capture(tag: &str, options: &[&str]) {
    let options = [options, &["--placement-assumptions"]].concat();
    let files = [("n.h", EXISTING), ("t.h", USING), ("a.cpp", MAIN)];
    let (_, summary) = run(tag, &files, &options, "client::g() == 1 && use_a() == 3");
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{summary:?}");
    let round = &rounds_of(&summary)[0];
    let passes = round.get("judge_passes").unwrap().as_array().unwrap();
    let first = &passes[0];
    assert!(get_u64(first, "m4.rq.judge.refuted").unwrap_or(0) > 0, "{first:?}");
}

#[test]
fn wp532_same_named_function_is_refuted_with_site_ladders() {
    judged_capture("wp532-ladders", &["--site-ladders"]);
}

#[test]
fn wp532_same_named_function_is_refuted_with_ten_judge_rounds() {
    judged_capture("wp532-ladders-ten", &["--site-ladders", "--judge-rounds", "10"]);
}
