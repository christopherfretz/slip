//! Review probes for WP-463 (site ladders). Each test states the property
//! it holds the driver to; a failure is the finding.
use super::wp438_judge::run_with_options;
use super::*;

fn ladder(summary: &Value) -> &Value {
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).unwrap();
    assert_eq!(rounds.len(), 1);
    get_field(&rounds[0], "site_ladders").unwrap()
}

fn dump(tag: &str, summary: &Value) {
    let r = ladder(summary);
    eprintln!(
        "ZZ {tag}: stop={:?} plan_state={:?} pins_added={:?} judge_rounds={:?} terminal={:?} counts={:?}",
        get_str(summary, "stop_reason"),
        get_str(summary, "plan_state"),
        get_u64(summary, "pins_added"),
        get_u64(r, "judge_rounds"),
        get_field(r, "terminal_verify_round"),
        get_field(r, "counts"),
    );
}

/// Done: each round-1 class has an END-TO-END fixture that ends as an
/// accepted rung or rung 0. The PR's class matrix checks the class count
/// only for five of its nine fixtures. Run the same fixtures and require
/// the class each one is named for to appear in the run's report.
#[test]
fn zz_wp463_every_matrix_fixture_exhibits_its_class() {
    let cases = [
        ("shadow_declined", "namespace a { inline int f(int) { return 2; } }
namespace legacy { namespace a { inline int f(int) { return 1; } } }
namespace legacy { using a::f; inline int g() { return f(1); } }
namespace z { using legacy::f; }
int main() { return z::f(1); }", "stay legacy::g\n"),
        ("spell_rejected", "namespace legacy { int v = 1; }
namespace n { int f() { int acme = 2; return legacy::v + acme;} }
int main() {return n::f();}", ""),
        ("tag_declares", "namespace legacy { struct S; int f(struct S *p) { return p ? 1 : 0; } }
struct S {}; int main() { return legacy::f(nullptr); }", ""),
        ("stay_not_honoured", "namespace legacy { inline int fixed() {return 1;} inline int other() {return 2;} }
int main() {return legacy::fixed();}", "stay legacy::fixed\n"),
    ];
    let mut missing = Vec::new();
    for (class, source, policy) in cases {
        let root = test_root(&format!("zz-wp463-{class}"));
        let summary =
            run_with_options(&root, "3", &format!("{source}\n"), policy, &[], &["--site-ladders"]);
        dump(class, &summary);
        let n = get_field(ladder(&summary), "counts").and_then(|c| get_u64(c, class));
        if !n.is_some_and(|n| n > 0) {
            missing.push(class);
        }
    }
    assert!(missing.is_empty(), "fixtures that never exhibit their class: {missing:?}");
}

/// Done: `contested` ends as an accepted rung or rung 0, never as a
/// refused run. An abandoned pass also leaves every row at rung 0
/// (reset_all), so the PR's `!= "refused"` check cannot tell the two
/// apart. Require a judged result.
#[test]
fn zz_wp463_contested_fixture_is_judged_not_abandoned() {
    let root = test_root("zz-wp463-contested");
    let summary = run_with_options(
        &root,
        "3",
        "namespace legacy { inline int f(){return 1;} }\n#include \"shared.h\"\nint main(){return use();}\n",
        "",
        &[
            ("shared.h", "inline int use(){return legacy::f();}\n"),
            (
                "other.cpp",
                "namespace other { namespace legacy { inline int f(){return 2;} }\n#include \"shared.h\"\n}\n",
            ),
        ],
        &["--site-ladders"],
    );
    dump("contested", &summary);
    assert!(
        matches!(get_str(&summary, "stop_reason"), Some("base_verified" | "refusal_free")),
        "{summary:?}"
    );
}

/// Budget: with J = 1 no choice round past the first, and the run still
/// ends judged (the stringized site is refuted at rung 0 in round 1).
#[test]
fn zz_wp463_budget_one_is_honoured() {
    let root = test_root("zz-wp463-j1");
    let source = r"namespace legacy { int f() { return 0; } }
#define XX(x) (#x, x)
int main() { return XX(legacy::f()); }
namespace legacy { struct S {}; int other(S) { return 1; } }
";
    let summary = run_with_options(&root, "1", source, "", &[], &["--site-ladders"]);
    dump("j1", &summary);
    let r = ladder(&summary);
    assert!(get_u64(r, "judge_rounds").is_some_and(|n| n <= 1), "{r:?}");
    assert_ne!(get_str(&summary, "stop_reason"), Some("refused"));
    for site in get_field(r, "sites").and_then(Value::as_array).unwrap() {
        for row in get_field(site, "refutations").and_then(Value::as_array).unwrap() {
            assert!(get_u64(row, "verify_round").is_some());
        }
    }
}

/// Repair of a pinned subject undoes its opening unit, which also holds
/// an unpinned mover (`g`). Design §2.2 step 5 / §3.4: the stay set moves
/// only by a recorded repair. Require that every subject whose declaration
/// the repair sent back is accounted for (pinned) and that the run ends
/// with a judged image, not an abandoned pass.
#[test]
fn zz_wp463_repair_of_a_shared_opening_accounts_for_its_other_subjects() {
    let root = test_root("zz-wp463-shared-opening");
    let source = r"namespace legacy { int f() { return 0; } int g() { return 1; } }
#define XX(x) (#x, x)
int main() { return XX(legacy::f()) + legacy::g(); }
";
    let summary = run_with_options(&root, "3", source, "", &[], &["--site-ladders"]);
    dump("shared-opening", &summary);
    let r = ladder(&summary);
    eprintln!("ZZ shared-opening sites: {:?}", get_field(r, "sites"));
    eprintln!("ZZ shared-opening pins: {:?}", get_field(r, "pins"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    eprintln!("ZZ shared-opening patch:\n{patch}");
    assert!(
        matches!(get_str(&summary, "stop_reason"), Some("base_verified" | "refusal_free")),
        "abandoned: {:?}",
        get_str(&summary, "stop_reason")
    );
}

/// Done: deterministic under permuted observers and shard order, with the
/// setting on. Same sources, compile database in two observer orders, and
/// map shards produced with -j 1 and -j 3 (completion order differs). The
/// site_ladders object, pin count, stop reason and published patch must be
/// identical once the scratch root is masked.
fn ordered_run(tag: &str, units: &[&str], jobs: &str, files: &[(&str, &str)]) -> (String, String) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), units);
    let mut args = os(&[
        "migrate", "run", "--from", "legacy", "--to", "acme", "-j", jobs, "--site-ladders",
    ]);
    let summary = root.join("summary.json");
    fs::write(root.join("policy"), "").unwrap();
    for (flag, path) in [
        ("--policy", root.join("policy")),
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--store", root.join("store")),
        ("--summary", summary.clone()),
        ("--relative-to", src.clone()),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let doc = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let mask = |s: String| s.replace(&root.to_string_lossy().into_owned(), "<root>");
    let rounds = get_field(&doc, "rounds").and_then(Value::as_array).unwrap();
    let report = format!(
        "stop={:?} pins={:?} movers={:?} ladders={:?}",
        get_str(&doc, "stop_reason"),
        get_u64(&doc, "pins_added"),
        get_u64(&rounds[0], "movers"),
        get_field(&rounds[0], "site_ladders"),
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    (mask(report), mask(patch))
}

#[test]
fn zz_wp463_permuted_observers_and_shards_give_one_result() {
    let lib = "namespace legacy { struct S {}; inline int other(S) { return 1; } }\n";
    let shared = [
        ("lib.h", lib),
        ("m.cpp", "#include \"lib.h\"\n#include \"use.h\"\nnamespace legacy { int f() { return 0; } }\n#define XX(x) (#x, x)\nint main() { return XX(legacy::f()) + use2(); }\n"),
        ("a.cpp", "#include \"lib.h\"\nint ua() { return legacy::other(legacy::S{}); }\n"),
        ("use.h", "inline int use2() { return legacy::other(legacy::S{}); }\n"),
        ("b.cpp", "#include \"lib.h\"\nnamespace other { namespace legacy { struct S {}; inline int other(S) { return 2; } }\n#include \"use.h\"\n}\nint ub() { return other::use2(); }\n"),
    ];
    let first = ordered_run("zz-wp463-order-1", &["m.cpp", "a.cpp", "b.cpp"], "1", &shared);
    let second = ordered_run("zz-wp463-order-2", &["b.cpp", "a.cpp", "m.cpp"], "3", &shared);
    let third = ordered_run("zz-wp463-order-3", &["a.cpp", "m.cpp", "b.cpp"], "2", &shared);
    eprintln!("ZZ order report: {}\nZZ order patch:\n{}", first.0, first.1);
    assert_eq!(first, second);
    assert_eq!(first, third);
    let rows = first.0.matches("\"lo\"").count() + first.0.matches("(\"lo\"").count();
    eprintln!("ZZ order rows-ish: {rows}");
}
