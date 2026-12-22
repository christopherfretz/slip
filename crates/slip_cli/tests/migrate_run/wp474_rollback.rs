//! WP-474. A reader that rejects an edited using-declaration still has
//! evidence for the next round. Check the actual program on the published VFS.
use super::*;

const EXISTING: &str = "#pragma once\nnamespace acme {\ninline int f(long) { return 2; }\n}\n";
const USING: &str = "#pragma once\n#include \"n.h\"\nnamespace legacy {\ninline int f(int) { return 1; }\n}\n\
                    namespace client {\nusing legacy::f;\ninline int g() { return f(1L); }\n}\n";
const MAIN: &str = "#include \"t.h\"\nint use_a() { return client::g() + acme::f(1L); }\n";

fn migrate(
    tag: &str,
    files: &[(&str, &str)],
    options: &[&str],
) -> (case_scratch::Scratch, Value, usize) {
    let root = test_root(tag);
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--closed-world",
        "--placement-assumptions",
    ]);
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
    // A single-target function using-declaration can be intentionally
    // unkeyed (WP-469). Inspect the first gate's actual evidence rather
    // than infer it from whether the repair happened to pin a subject.
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let plan = Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap();
    let first = get_field(&rounds_of(&summary)[0], "publication");
    let failed = first
        .and_then(|gate| {
            let round = get_u64(gate, "verify_round")?;
            let row = gate.get("rejected")?.as_array()?.first()?;
            let observer = Digest::from_hex(get_str(row, "observer")?).unwrap();
            let bytes = store.read_shard(&plan, Phase::Verify, round, &observer).unwrap().unwrap();
            slip_model::Shard::from_bytes(&bytes).unwrap().spellings
        })
        .map_or(0, |s| s.failed.iter().filter(|f| f.found.is_some()).count());
    drop(store);
    (root, summary, failed)
}

fn run(tag: &str, files: &[(&str, &str)], check: &str) -> (String, Value, usize) {
    let (root, summary, failed) = migrate(tag, files, &[]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        matches!(get_str(&summary, "stop_reason"), Some("base_verified" | "refusal_free")),
        "{tag}: {summary:?}"
    );
    assert!(get_str(&summary, "overlay").is_some(), "{tag}: {summary:?}");
    let gate = get_field(rounds_of(&summary).last().unwrap(), "publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)), "{gate:?}");
    assert_eq!(gate.get("rejected").unwrap().as_array().unwrap().len(), 0);
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    let exe = root.join("run");
    let src = root.join("check.cpp");
    fs::write(&src, format!("#include \"a.cpp\"\nint main() {{ return ({check}) ? 0 : 1; }}\n"))
        .unwrap();
    assert_eq!(clang_runs_fixture(&src, &exe, Some(&root.join("vfs.json"))), 0, "{patch}");
    (patch, summary, failed)
}

#[test]
fn wp474_gate_cannot_exceed_an_explicit_pin_limit() {
    let files = [("n.h", EXISTING), ("t.h", USING), ("a.cpp", MAIN)];
    let (root, summary, slots) = migrate("wp474-pin-limit", &files, &["--max-pins", "0"]);
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    if slots > 0 {
        assert_eq!(get_str(&summary, "stop_reason"), Some("max_pins"));
        assert_eq!(get_field(&summary, "overlay"), Some(&Value::Null));
    } else {
        // An unkeyed slot needs only a reader freeze.
        assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    }
}

#[test]
fn wp474_last_round_freeze_can_still_verify_the_unchanged_tree() {
    let files = [("n.h", EXISTING), ("t.h", USING), ("a.cpp", MAIN)];
    let (_, summary, _) = migrate("wp474-last", &files, &["--max-rounds", "1"]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert_eq!(get_u64(&rounds_of(&summary)[0], "frozen_added"), Some(1));
    assert!(get_str(&summary, "overlay").is_some());
}

#[test]
fn wp474_new_root_same_named_function_is_not_accepted() {
    let (patch, summary, slots) = run(
        "wp474-new-root",
        &[("n.h", EXISTING), ("t.h", USING), ("a.cpp", MAIN)],
        "client::g() == 1 && use_a() == 3",
    );
    assert!(patch.is_empty(), "{patch}");
    let first = get_field(&rounds_of(&summary)[0], "publication").unwrap();
    assert_eq!(get_u64(first, "pins_added"), Some(slots as u64), "{first:?}");
    assert_eq!(get_u64(first, "frozen_added"), Some(u64::from(slots == 0)));
}

#[test]
fn wp474_independent_opening_in_the_same_file_moves() {
    let t = format!("{USING}namespace legacy {{ inline int independent() {{ return 4; }} }}\n");
    let (patch, _, slots) = run(
        "wp474-same-file",
        &[("n.h", EXISTING), ("t.h", &t), ("a.cpp", MAIN)],
        "client::g() == 1",
    );
    assert_eq!(patch.contains("namespace acme { inline int independent"), slots != 0, "{patch}");
    assert!(!patch.contains("-using legacy::f;"), "{patch}");
}

#[test]
fn wp474_exact_match_cannot_merge_the_two_definitions() {
    let n = EXISTING.replace("f(long)", "f(int)");
    let (patch, _, _) = run(
        "wp474-exact",
        &[("n.h", &n), ("t.h", USING), ("a.cpp", MAIN)],
        "client::g() == 1 && use_a() == 3",
    );
    assert!(patch.is_empty(), "{patch}");
}

#[test]
fn wp474_block_scope_using_keeps_the_selected_function() {
    let t =
        USING.replace("using legacy::f;\ninline int g() {", "inline int g() { using legacy::f;");
    run(
        "wp474-block",
        &[("n.h", EXISTING), ("t.h", &t), ("a.cpp", MAIN)],
        "client::g() == 1 && use_a() == 3",
    );
}

#[test]
fn wp474_new_root_template_does_not_capture_the_call() {
    let n = EXISTING.replace("inline int f(long)", "template<class T> inline int f(T)");
    run(
        "wp474-template",
        &[("n.h", &n), ("t.h", USING), ("a.cpp", MAIN)],
        "client::g() == 1 && use_a() == 3",
    );
}

#[test]
fn wp474_two_headers_keep_both_selections() {
    let n = format!("{EXISTING}namespace acme {{ inline int h(long) {{ return 3; }} }}\n");
    let other = USING.replace("client", "second").replace("f(", "h(").replace("::f;", "::h;");
    let main = format!(
        "#include \"other.h\"\n{MAIN}int other() {{ return second::g() + acme::h(1L); }}\n"
    );
    let (_, summary, slots) = run(
        "wp474-two",
        &[("n.h", &n), ("t.h", USING), ("other.h", &other), ("a.cpp", &main)],
        "use_a() == 3 && other() == 4",
    );
    assert!(slots == 0 || slots == 2);
    assert_eq!(get_u64(&summary, "pins_added"), Some(slots as u64), "{summary:?}");
}

#[test]
fn wp474_no_competitor_still_moves() {
    let n = EXISTING.replace("f(long)", "x(long)");
    let a = MAIN.replace("acme::f", "acme::x");
    let (patch, summary, _) = run(
        "wp474-control",
        &[("n.h", &n), ("t.h", USING), ("a.cpp", &a)],
        "client::g() == 1 && acme::f(1) == 1",
    );
    assert!(patch.contains("acme::f;"), "{patch}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
}

fn judged_capture(tag: &str, options: &[&str]) {
    let (root, summary, _) =
        migrate(tag, &[("n.h", EXISTING), ("t.h", USING), ("a.cpp", MAIN)], options);
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{summary:?}");
    assert!(get_str(&summary, "overlay").is_some());
    let round = &rounds_of(&summary)[0];
    let passes = round.get("judge_passes").unwrap().as_array().unwrap();
    let first = &passes[0];
    assert!(get_u64(first, "m4.rq.judge.refuted").unwrap_or(0) > 0, "{first:?}");
    let exe = root.join("run");
    let src = root.join("check.cpp");
    fs::write(
        &src,
        "#include \"a.cpp\"\nint main() { return (client::g() == 1 && use_a() == 3) ? 0 : 1; }\n",
    )
    .unwrap();
    assert_eq!(clang_runs_fixture(&src, &exe, Some(&root.join("vfs.json"))), 0);
}

#[test]
fn wp532_same_named_function_is_refuted_with_site_ladders() {
    judged_capture("wp532-ladders", &["--site-ladders"]);
}

#[test]
fn wp532_same_named_function_is_refuted_with_ten_judge_rounds() {
    judged_capture("wp532-ladders-ten", &["--site-ladders", "--judge-rounds", "10"]);
}
