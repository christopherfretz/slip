use super::*;

const BOTH: &str = r"
namespace legacy::leading {
int f(int n) { return n + 1; }
int f(long n) { return int(n) + 4; }
template<class T> int holder(T value) { return f(value); }
int other() { return 2; }
}
namespace legacy::trailing {
int f(int n) { return n + 2; }
template<class T> int holder(T value) { return f(value); }
int other() { return 3; }
}
int main() {
    return legacy::leading::holder(1) + legacy::leading::holder(1L) + legacy::trailing::holder(1) - 10;
}
";

const POLICY: &str =
    "stay legacy::leading::holder\nstay legacy::leading::f(long)\nstay legacy::trailing::f\n";

fn run(root: &Path, mode: &str, policy: &str, files: &[(&str, &str)], units: &[&str]) -> Value {
    run_with(root, mode, policy, files, units, &[])
}

fn run_with(
    root: &Path,
    mode: &str,
    policy: &str,
    files: &[(&str, &str)],
    units: &[&str],
    options: &[&str],
) -> Value {
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for (file, source) in files {
        fs::write(src.join(file), source).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), units);
    let policy_path = root.join("policy");
    fs::write(&policy_path, policy).unwrap();
    let summary = root.join("summary.json");
    let mut args = os(&[
        "migrate",
        "run",
        "--closed-world",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--judge-rounds",
        "0",
        "--worker-stack",
        "33554432",
        mode,
    ]);
    args.extend(os(options));
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src),
        ("--policy", policy_path),
        ("--store", root.join("store")),
        ("--summary", summary.clone()),
        ("--declared", root.join("declared")),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    json::parse(&fs::read(summary).unwrap()).unwrap()
}

// Keep successful fixtures below the production forwarder limit without
// diluting the shape of their split opening or their call sites.
fn padded(source: &str) -> String {
    use std::fmt::Write;
    let mut result = source.to_owned();
    for n in 0..24 {
        writeln!(result, "namespace legacy {{ int padding{n}(); }}").unwrap();
    }
    result
}

fn stage<'a>(summary: &'a Value, name: &str) -> &'a Value {
    get_field(summary, name).unwrap()
}

fn stage_rounds(stage: &Value) -> &[Value] {
    get_field(stage, "round_details").unwrap().as_array().unwrap()
}

fn last_round(rounds: &[Value]) -> u64 {
    get_u64(rounds.last().unwrap(), "round").unwrap()
}

fn forwarders(summary: &Value) -> &Value {
    get_field(summary, "forwarders").unwrap()
}

#[test]
fn d2a_both_w1_halves_preserve_the_selected_calls() {
    let control = test_root("d2a-off");
    let candidate = test_root("d2a-on");
    let source = padded(BOTH);
    let files = [("m.cpp", source.as_str())];
    let off = run(&control, "--forwarders=off", POLICY, &files, &["m.cpp"]);
    let on = run(&candidate, "--forwarders=on", POLICY, &files, &["m.cpp"]);
    assert_eq!(get_u64(forwarders(&off), "declarations"), Some(0), "{off:?}");
    assert_eq!(get_u64(forwarders(&on), "declarations"), Some(2), "{on:?}");
    assert_eq!(get_u64(forwarders(&on), "entities"), Some(2), "{on:?}");
    assert_eq!(get_field(forwarders(&on), "kill"), Some(&Value::Bool(false)), "{on:?}");
    assert_eq!(get_str(&on, "plan_state"), Some("complete"), "{on:?}");
    assert_eq!(get_str(stage(&on, "result"), "stage"), Some("lift"));
    assert!(get_u64(stage(&on, "lift"), "moved") > get_u64(stage(&on, "floor"), "moved"));
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    assert!(patch.contains("using ::acme::leading::f;"), "{patch}");
    assert!(patch.contains("using ::legacy::trailing::f;"), "{patch}");
    let main = candidate.join("src/m.cpp");
    let final_round = last_round(stage_rounds(stage(&on, "lift")));
    let ledger = fs::read_to_string(
        candidate.join("store").join(format!("forwarders-explain.{final_round}")),
    )
    .unwrap();
    assert_eq!(ledger.matches("\tcertified\n").count(), 2, "{ledger}");
    assert_eq!(ledger.lines().filter(|line| line.starts_with("bridge\t")).count(), 2, "{ledger}");
    assert!(
        ledger.lines().filter(|line| line.starts_with("post-route\t")).count() >= 2,
        "{ledger}"
    );
    assert_eq!(clang_runs_fixture(&main, &candidate.join("pre"), None), 0);
    assert_eq!(
        clang_runs_fixture(&main, &candidate.join("post"), Some(&candidate.join("vfs.json"))),
        0
    );
}

#[test]
fn d2r1_an_over_limit_lift_keeps_the_exact_floor() {
    let root = test_root("d2r1-floor");
    let files = [("m.cpp", BOTH)];
    let off = run(&root, "--forwarders=off", POLICY, &files, &["m.cpp"]);
    let patch = fs::read(root.join("final.patch")).unwrap();
    let declared = fs::read(root.join("declared")).unwrap();
    let on = run(&root, "--forwarders=on", POLICY, &files, &["m.cpp"]);
    let floor = stage(&on, "floor");
    let lift = stage(&on, "lift");
    assert_eq!(get_str(stage(&on, "result"), "stage"), Some("floor"));
    assert_eq!(get_field(forwarders(lift), "kill"), Some(&Value::Bool(true)), "{lift:?}");
    assert_eq!(get_field(lift, "accepted"), Some(&Value::Bool(false)));
    assert!(get_u64(lift, "moved") > get_u64(floor, "moved"));
    assert_eq!(get_field(floor, "accepted"), Some(&Value::Bool(true)));
    assert_eq!(get_str(floor, "overlay"), get_str(&off, "overlay"));
    assert_eq!(get_str(&on, "overlay"), get_str(&off, "overlay"));
    assert_eq!(get_field(&off, "sides"), get_field(&on, "sides"));
    assert_eq!(patch, fs::read(root.join("final.patch")).unwrap());
    assert_eq!(declared, fs::read(root.join("declared")).unwrap());
    let saved =
        root.join("store").join(format!("migrate-floor.{}.json", get_str(&on, "plan").unwrap()));
    assert_eq!(json::parse(&fs::read(saved).unwrap()).unwrap(), *floor);
}

#[test]
fn d2a_existing_using_routes_keep_their_ties() {
    let source = r"
namespace legacy {
namespace target { int f(int n) { return n; } }
using ::legacy::target::f;
template<class T> int user(T n) { return f(n); }
int other() { return 0; }
}
int main() { return legacy::other(); }
";
    let candidate = test_root("d2a-using");
    let summary =
        run(&candidate, "--forwarders=on", "stay legacy::user\n", &[("m.cpp", source)], &["m.cpp"]);
    assert_eq!(get_u64(forwarders(&summary), "declarations"), Some(0), "{summary:?}");
    let lift = stage(&summary, "lift");
    assert_eq!(get_u64(lift, "moved"), get_u64(stage(&summary, "floor"), "moved"));
    assert_eq!(get_field(lift, "accepted"), Some(&Value::Bool(true)));
    assert_eq!(get_str(stage(&summary, "result"), "stage"), Some("floor"));
    let rounds = stage_rounds(lift);
    let pass = rounds.last().unwrap();
    assert_eq!(get_u64(pass, "m4.rq.judge.passes"), Some(1));
    assert_eq!(get_u64(pass, "judge_ladder_passes"), Some(0));
    let round = last_round(rounds);
    let why =
        fs::read_to_string(candidate.join("store").join(format!("stay-explain.{round}"))).unwrap();
    assert!(why.contains("ordinary_lookup:using_declaration"), "{why}");
}

#[test]
fn d2a_a_whole_staying_opening_has_no_w1_anchor() {
    let source = r"
namespace legacy { int f(int n) { return n; } }
namespace legacy { template<class T> int holder(T n) { return f(n); } }
namespace legacy { int other() { return 1; } }
int main() { return legacy::holder(0); }
";
    let candidate = test_root("d2a-no-anchor");
    let summary = run(
        &candidate,
        "--forwarders=on",
        "stay legacy::holder\n",
        &[("m.cpp", source)],
        &["m.cpp"],
    );
    assert_eq!(get_u64(forwarders(&summary), "declarations"), Some(0), "{summary:?}");
    let reinstated = get_field(forwarders(stage(&summary, "lift")), "reinstated").unwrap();
    assert_eq!(get_u64(reinstated, "no_anchor"), Some(1), "{summary:?}");
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    assert!(patch.contains("namespace acme { int other()"), "{patch}");
}

#[test]
fn d2a_unnamed_namespace_functions_keep_their_ties() {
    let source = r"
namespace legacy {
namespace { int f(int n) { return n; } }
template<class T> int holder(T n) { return f(n); }
int other() { return 0; }
}
int main() { return legacy::other(); }
";
    let candidate = test_root("d2a-unnamed");
    let summary = run(
        &candidate,
        "--forwarders=on",
        "stay legacy::holder\n",
        &[("m.cpp", source)],
        &["m.cpp"],
    );
    assert_eq!(get_u64(forwarders(&summary), "declarations"), Some(0), "{summary:?}");
    let round = last_round(stage_rounds(stage(&summary, "lift")));
    let why =
        fs::read_to_string(candidate.join("store").join(format!("stay-explain.{round}"))).unwrap();
    assert!(why.contains("ordinary_lookup:unnamed_namespace"), "{why}");
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    wp343_compile_image(
        "d2a-unnamed",
        &candidate.join("src"),
        &candidate.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn d2a_a_pin_does_not_hold_a_chain_of_callers() {
    let source = r"
namespace legacy::chain {
int seed(int n) { return n; }
template<class T> int middle(T n) { return seed(n); }
template<class T> int tail(T n) { return middle(n); }
}
int main() { return legacy::chain::tail(0); }
";
    let candidate = test_root("d2a-chain");
    let source = padded(source);
    let summary = run(
        &candidate,
        "--forwarders=on",
        "stay legacy::chain::seed\n",
        &[("m.cpp", &source)],
        &["m.cpp"],
    );
    assert_eq!(get_u64(forwarders(&summary), "declarations"), Some(1), "{summary:?}");
    let final_round = last_round(stage_rounds(stage(&summary, "lift")));
    let ledger =
        fs::read_to_string(candidate.join("store").join(format!("stay-explain.{final_round}")))
            .unwrap();
    assert!(ledger.contains("legacy::chain::seed"), "{ledger}");
    assert!(!ledger.contains("legacy::chain::middle"), "{ledger}");
    assert!(!ledger.contains("legacy::chain::tail"), "{ledger}");
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    assert!(patch.contains("using ::legacy::chain::seed;"), "{patch}");
    wp343_compile_image(
        "d2a-chain",
        &candidate.join("src"),
        &candidate.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn d2a_an_extra_reader_without_the_forwarded_overload_reinstates_the_pair() {
    let header = r"
namespace legacy {
template<class T> int holder(T n) { return f(n); }
int other() { return 1; }
}
";
    let initial = r#"
namespace legacy { int f(int n) { return n; } }
#include "h.h"
int main() { return legacy::holder(0); }
"#;
    let other = r#"
#include "h.h"
int other_tu() { return legacy::other(); }
"#;
    let candidate = test_root("d2a-unequal-readers");
    let summary = run(
        &candidate,
        "--forwarders=on",
        "stay legacy::holder\n",
        &[("h.h", header), ("m.cpp", initial), ("other.cpp", other)],
        &["m.cpp", "other.cpp"],
    );
    assert_eq!(get_u64(forwarders(&summary), "declarations"), Some(0), "{summary:?}");
    let reinstated = get_field(forwarders(stage(&summary, "lift")), "reinstated").unwrap();
    assert_eq!(get_u64(reinstated, "not_declared_before"), Some(1), "{summary:?}");
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    wp343_compile_image(
        "d2a-two-readers",
        &candidate.join("src"),
        &candidate.join("vfs.json"),
        &["m.cpp", "other.cpp"],
        &patch,
    );
}

#[test]
fn d2a_destination_resident_reinstates_without_taking_a_pin() {
    let source = r"
namespace acme::leading { int f(long n) { return int(n) + 10; } }
namespace legacy::leading {
int f(int n) { return n; }
template<class T> int holder(T n) { return f(n); }
int other() { return 1; }
}

int main() { return legacy::leading::holder(0); }
";
    let candidate = test_root("d2a-resident");
    let summary = run(
        &candidate,
        "--forwarders=on",
        "stay legacy::leading::holder\n",
        &[("m.cpp", source)],
        &["m.cpp"],
    );
    assert_eq!(get_u64(forwarders(&summary), "declarations"), Some(0), "{summary:?}");
    let reinstated = get_field(forwarders(stage(&summary, "lift")), "reinstated").unwrap();
    assert_eq!(get_u64(reinstated, "post_image"), Some(1), "{summary:?}");
    let first = &stage_rounds(stage(&summary, "lift"))[0];
    assert_eq!(get_u64(first, "pins_added"), Some(0), "{first:?}");
    assert_eq!(get_u64(first, "forwarder_reinstated"), Some(1), "{first:?}");
    let rounds = stage_rounds(stage(&summary, "lift"));
    assert!(rounds.len() >= 2, "{summary:?}");
    let final_round = last_round(rounds);
    assert_eq!(
        get_field(rounds.last().unwrap(), "basis_verified"),
        Some(&Value::Bool(true)),
        "{rounds:?}"
    );
    let basis = BasisRoot::from_bytes(
        &fs::read(candidate.join("store").join(format!("basis.{final_round}"))).unwrap(),
    )
    .unwrap();
    let extension = basis
        .extensions
        .iter()
        .find(|ext| ext.kind == slip_model::forwarders::BASIS_EXT_FORWARDER_STATE)
        .unwrap();
    let reinstated =
        slip_model::forwarders::ForwarderState::from_bytes(&extension.payload).unwrap();
    assert_eq!(reinstated.reinstated.len(), 1);
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    assert!(!patch.contains("using ::acme::leading::f;"), "{patch}");
    wp343_compile_image(
        "d2a-resident",
        &candidate.join("src"),
        &candidate.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn d2a_a_colliding_destination_class_alias_reinstates_without_taking_a_pin() {
    let source = r"
namespace acme::trailing { struct Data {}; using f = Data; }
namespace legacy::trailing {
int f(int n) { return n; }
template<class T> int holder(T n) { return f(n); }
int other() { return 0; }
}
int main() { return legacy::trailing::other(); }
";
    let candidate = test_root("d2a-resident-type");
    let summary = run(
        &candidate,
        "--forwarders=on",
        "stay legacy::trailing::f\n",
        &[("m.cpp", source)],
        &["m.cpp"],
    );
    assert_eq!(get_u64(forwarders(&summary), "declarations"), Some(0), "{summary:?}");
    let reinstated = get_field(forwarders(stage(&summary, "lift")), "reinstated").unwrap();
    assert_eq!(get_u64(reinstated, "post_image"), Some(1), "{summary:?}");
    let first = &stage_rounds(stage(&summary, "lift"))[0];
    assert_eq!(get_u64(first, "pins_added"), Some(0), "{first:?}");
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    wp343_compile_image(
        "d2a-resident-type",
        &candidate.join("src"),
        &candidate.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// Spec migrate §11.9, D-2r-1. A refuted statement and its rechecked
/// image use the separate forwarder and ordinary fold budgets.
#[test]
fn d2r1_refuted_forwarder_refolds_within_its_own_budget() {
    let source = padded(&format!(
        "{BOTH}\n{}",
        r"
namespace acme::resident { int f(long n) { return int(n) + 10; } }
namespace legacy::resident {
int f(int n) { return n; }
template<class T> int holder(T n) { return f(n); }
int other() { return 1; }
}
"
    ));
    let policy = format!("{POLICY}stay legacy::resident::holder\n");
    let files = [("m.cpp", source.as_str())];
    let control = test_root("d2r1-forwarder-budget-zero");
    let off =
        run_with(&control, "--forwarders=off", &policy, &files, &["m.cpp"], &["--max-rounds=1"]);
    let patch = fs::read(control.join("final.patch")).unwrap();
    let capped = run_with(
        &control,
        "--forwarders=on",
        &policy,
        &files,
        &["m.cpp"],
        &["--max-rounds=1", "--forwarder-rounds=0"],
    );
    assert_eq!(get_str(stage(&capped, "result"), "stage"), Some("floor"));
    assert_eq!(get_str(stage(&capped, "lift"), "stop_reason"), Some("max_rounds"));
    assert_eq!(get_str(&capped, "overlay"), get_str(&off, "overlay"));
    assert_eq!(fs::read(control.join("final.patch")).unwrap(), patch);

    let candidate = test_root("d2r1-forwarder-budget-one");
    let on = run_with(
        &candidate,
        "--forwarders=on",
        &policy,
        &files,
        &["m.cpp"],
        &["--max-rounds=1", "--forwarder-rounds=1"],
    );
    assert_eq!(get_str(stage(&on, "result"), "stage"), Some("lift"), "{on:?}");
    let [refused, rechecked] = stage_rounds(stage(&on, "lift")) else {
        panic!("expected one repair and one exact recheck: {on:?}");
    };
    assert_eq!(get_u64(refused, "forwarder_reinstated"), Some(1), "{refused:?}");
    assert_eq!(get_u64(refused, "judge_forwarder_passes"), Some(1), "{refused:?}");
    assert_eq!(get_u64(rechecked, "m4.rq.judge.passes"), Some(1), "{rechecked:?}");
    assert_eq!(get_str(rechecked, "stop_reason"), Some("refusal_free"), "{rechecked:?}");
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    assert!(patch.contains("using ::acme::leading::f;"), "{patch}");
    assert!(patch.contains("using ::legacy::trailing::f;"), "{patch}");
    assert!(!patch.contains("using ::acme::resident::f;"), "{patch}");
    wp343_compile_image(
        "d2r1-forwarder-budget",
        &candidate.join("src"),
        &candidate.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}
