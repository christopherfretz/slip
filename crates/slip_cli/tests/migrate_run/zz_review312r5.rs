//! Review probe (WP-474 brief item 4): the same fixture with --site-ladders.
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


fn ladders(tag: &str, files: &[(&str, &str)], extra: &[&str]) {
    let (root, summary, _) = migrate(tag, files, extra);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    eprintln!("ZZ {tag} stop_reason={:?} plan_state={:?} overlay={:?} rounds={} patch_bytes={}",
        get_str(&summary, "stop_reason"), get_str(&summary, "plan_state"),
        get_field(&summary, "overlay"), rounds_of(&summary).len(), patch.len());
    for r in rounds_of(&summary) {
        eprintln!("ZZ {tag} round={:?} stop={:?} ladder={:?} judge_passes={:?} publication={:?}",
            get_u64(r, "round"), get_str(r, "stop_reason"), get_field(r, "ladder_report"),
            get_field(r, "judge_passes"), get_field(r, "publication"));
    }
    for k in ["refutations", "frozen_observers", "carried_pending", "ladders", "ladder", "site_ladders"] {
        eprintln!("ZZ {tag} {k}={:?}", get_field(&summary, k));
    }
    eprintln!("ZZ {tag} patch:\n{patch}");
    // Brief item 4: the run publishes, and g() still selects legacy::f(int).
    assert!(get_str(&summary, "overlay").is_some(), "{tag}: nothing published");
    let exe = root.join("run");
    let src = root.join("check.cpp");
    fs::write(&src, "#include \"a.cpp\"\nint main() { return (client::g() == 1 && use_a() == 3) ? 0 : 1; }\n").unwrap();
    assert_eq!(clang_runs_fixture(&src, &exe, Some(&root.join("vfs.json"))), 0, "{patch}");
}

#[test]
fn zz_review312r5_new_root_same_named_function_with_site_ladders_publishes() {
    ladders("zz312r5-ladders", &[("n.h", EXISTING), ("t.h", USING), ("a.cpp", MAIN)], &["--site-ladders"]);
}

#[test]
fn zz_review312r5_new_root_same_named_function_with_site_ladders_judge10_publishes() {
    ladders("zz312r5-ladders-j10", &[("n.h", EXISTING), ("t.h", USING), ("a.cpp", MAIN)],
        &["--site-ladders", "--judge-rounds", "10"]);
}
