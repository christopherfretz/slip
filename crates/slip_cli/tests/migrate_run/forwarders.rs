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
fn d2r2_both_w1_halves_preserve_the_selected_calls() {
    let control = test_root("d2a-off");
    let candidate = test_root("d2a-on");
    let source = padded(BOTH);
    let files = [("m.cpp", source.as_str())];
    let options = ["--placement-assumptions"];
    let off = run_with(&control, "--forwarders=off", POLICY, &files, &["m.cpp"], &options);
    let on = run_with(&candidate, "--forwarders=on", POLICY, &files, &["m.cpp"], &options);
    for summary in [&off, &on] {
        let a6 = stage(stage(summary, "assumptions"), "a6");
        assert_eq!(get_field(a6, "enabled"), Some(&Value::Bool(true)));
    }
    assert_eq!(get_u64(forwarders(&off), "declarations"), Some(0), "{off:?}");
    assert_eq!(get_u64(forwarders(&on), "declarations"), Some(2), "{on:?}");
    assert_eq!(get_u64(forwarders(&on), "entities"), Some(2), "{on:?}");
    assert_eq!(get_field(forwarders(&on), "kill"), Some(&Value::Bool(false)), "{on:?}");
    assert_eq!(get_str(&on, "plan_state"), Some("complete"), "{on:?}");
    assert_eq!(get_str(stage(&on, "result"), "stage"), Some("lift"));
    assert!(get_u64(stage(&on, "lift"), "moved") > get_u64(stage(&on, "floor"), "moved"));
    let lift = stage(&on, "lift");
    assert!(!get_field(lift, "verdicts").unwrap().as_array().unwrap().is_empty());
    assert_eq!(get_field(lift, "regressed"), Some(&Value::Array(Vec::new())));
    let tsv = fs::read_to_string(candidate.join("store/forwarders.tsv")).unwrap();
    assert_eq!(tsv.lines().count(), 3, "{tsv}");
    assert!(tsv.contains("\tinto_old\tlegacy::leading\tf\t"), "{tsv}");
    assert!(tsv.contains("\tinto_new\tlegacy::trailing\tf\t"), "{tsv}");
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
fn d2r3_existing_using_routes_can_be_forwarded() {
    let source = padded(
        r"
namespace source { int f(int n) { return n; } }
namespace legacy {
using ::source::f;
template<class T> int user(T n) { return f(n); }
}
int main() { return legacy::user(0); }
",
    );
    let candidate = test_root("d2r3-using");
    let summary = run(
        &candidate,
        "--forwarders=on",
        "stay legacy::user\n",
        &[("m.cpp", &source)],
        &["m.cpp"],
    );
    assert_eq!(get_str(stage(&summary, "result"), "stage"), Some("lift"), "{summary:?}");
    assert_eq!(get_u64(forwarders(&summary), "declarations"), Some(1));
    assert!(get_u64(stage(&summary, "lift"), "moved") > get_u64(stage(&summary, "floor"), "moved"));
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    assert!(patch.contains("using ::acme::f;"), "{patch}");
    wp343_compile_image(
        "d2r3-using",
        &candidate.join("src"),
        &candidate.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn d2r3_adl_bridges_a_function_to_its_staying_associated_type() {
    let source = padded(
        r"
namespace legacy {
struct T {};
int operator+(T, int value) { return value; }
}
int main() { return legacy::T{} + 0; }
",
    );
    let candidate = test_root("d2r3-adl");
    let summary =
        run(&candidate, "--forwarders=on", "stay legacy::T\n", &[("m.cpp", &source)], &["m.cpp"]);
    assert_eq!(get_str(stage(&summary, "result"), "stage"), Some("lift"), "{summary:?}");
    assert_eq!(get_u64(forwarders(&summary), "declarations"), Some(1));
    assert!(get_u64(stage(&summary, "lift"), "moved") > get_u64(stage(&summary, "floor"), "moved"));
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    assert!(patch.contains("using ::acme::operator+;"), "{patch}");
    let tsv = fs::read_to_string(candidate.join("store/forwarders.tsv")).unwrap();
    assert!(tsv.contains("\tinto_old\tlegacy\toperator+\t"), "{tsv}");
    wp343_compile_image(
        "d2r3-adl",
        &candidate.join("src"),
        &candidate.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn d2r3_adl_needs_no_bridge_when_a_natural_route_survives() {
    let source = padded(
        r"
namespace legacy {
struct Held {
    friend int hidden(Held) { return 0; }
};
struct Moving {};
int combine(Held, Moving) { return 0; }
}
int main() { return hidden(legacy::Held{}) + combine(legacy::Held{}, legacy::Moving{}); }
",
    );
    let candidate = test_root("d2r3-adl-natural");
    let summary = run(
        &candidate,
        "--forwarders=on",
        "stay legacy::Held\n",
        &[("m.cpp", &source)],
        &["m.cpp"],
    );
    assert_eq!(get_str(stage(&summary, "result"), "stage"), Some("floor"));
    assert_eq!(get_u64(forwarders(stage(&summary, "lift")), "declarations"), Some(0));
    assert_eq!(
        get_u64(stage(&summary, "lift"), "moved"),
        get_u64(stage(&summary, "floor"), "moved")
    );
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    assert!(patch.contains("namespace acme"), "{patch}");
    wp343_compile_image(
        "d2r3-adl-natural",
        &candidate.join("src"),
        &candidate.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn d2r3_records_adl_instantiation_before_the_forwarder_seam() {
    let source = padded(
        r"
template<class T> int apply(T value) { return value + 0; }
namespace legacy {
struct T {};
int operator+(T, int value) { return value; }
int early() { return apply(T{}); }
}
int main() { return legacy::early(); }
",
    );
    let candidate = test_root("d2r3-early-poi");
    let summary =
        run(&candidate, "--forwarders=on", "stay legacy::T\n", &[("m.cpp", &source)], &["m.cpp"]);
    let lift = stage(&summary, "lift");
    assert!(
        stage_rounds(lift)
            .iter()
            .any(|round| get_u64(round, "forwarders.poi_before_seam") == Some(1)),
        "{lift:?}"
    );
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    wp343_compile_image(
        "d2r3-early-poi",
        &candidate.join("src"),
        &candidate.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// Spec migrate §4.4, A-next can use the candidate's closing cut when the
/// holder stays in an entirely separate namespace opening.
#[test]
fn d2r2_whole_moving_opening_uses_closing_cut() {
    let source = padded(
        r"
#ifdef CLOSING_CUT_SCOPE
#define WRAP namespace hidden {
WRAP
#undef WRAP
#define WRAP }
WRAP
#endif
namespace legacy { int f(int n) { return n; } }
namespace legacy { template<class T> int holder(T n) { return f(n); } }
namespace legacy { int other() { return 1; } }
int main() { return legacy::holder(0); }
",
    );
    let candidate = test_root("d2r2-end");
    let summary = run_with(
        &candidate,
        "--forwarders=on",
        "stay legacy::holder\n",
        &[("m.cpp", &source)],
        &["m.cpp"],
        &["--placement-assumptions"],
    );
    assert_eq!(get_u64(forwarders(&summary), "declarations"), Some(1), "{summary:?}");
    assert_eq!(get_str(stage(&summary, "result"), "stage"), Some("lift"));
    let lift = stage(&summary, "lift");
    let final_round = stage_rounds(lift).last().unwrap();
    assert_eq!(
        get_u64(stage(final_round, "placement_assumptions"), "A6-observed-configurations"),
        Some(1),
        "{lift:?}"
    );
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    assert!(patch.contains("using ::acme::f;"), "{patch}");
    let tsv = fs::read_to_string(candidate.join("store/forwarders.tsv")).unwrap();
    assert!(tsv.contains("\tinto_old\tlegacy\tf\t"), "{tsv}");
    wp343_compile_image(
        "d2r2-end",
        &candidate.join("src"),
        &candidate.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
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
fn d2r2_candidate_side_needs_no_holder_file_reader_witness() {
    let header = r"
namespace legacy {
template<class T> int holder(T n) { return f(n); }
int other() { return 1; }
}
";
    let initial = padded(
        r#"
namespace legacy { int f(int n) { return n; } }
#include "h.h"
int main() { return legacy::holder(0); }
"#,
    );
    let other = r#"
#include "h.h"
int other_tu() { return legacy::other(); }
"#;
    let candidate = test_root("d2a-unequal-readers");
    let summary = run(
        &candidate,
        "--forwarders=on",
        "stay legacy::holder\n",
        &[("h.h", header), ("m.cpp", &initial), ("other.cpp", other)],
        &["m.cpp", "other.cpp"],
    );
    assert_eq!(get_u64(forwarders(&summary), "declarations"), Some(1), "{summary:?}");
    let tsv = fs::read_to_string(candidate.join("store/forwarders.tsv")).unwrap();
    assert!(tsv.lines().nth(1).unwrap().split('\t').next().unwrap().ends_with("m.cpp"), "{tsv}");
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
    let rounds = stage_rounds(stage(&summary, "lift"));
    assert_eq!(rounds.len(), 1, "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(0));
    let why = fs::read_to_string(
        candidate.join("store").join(format!("stay-explain.{}", last_round(rounds))),
    )
    .unwrap();
    assert!(why.contains("ordinary_lookup:destination_resident"), "{why}");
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
    let rounds = stage_rounds(stage(&summary, "lift"));
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(0));
    let why = fs::read_to_string(
        candidate.join("store").join(format!("stay-explain.{}", last_round(rounds))),
    )
    .unwrap();
    assert!(why.contains("ordinary_lookup:destination_resident"), "{why}");
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    wp343_compile_image(
        "d2a-resident-type",
        &candidate.join("src"),
        &candidate.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// Spec migrate §4.4, the candidate's name is also a class name. Kiln sees
/// the hidden tag in the exact namespace table, so the pair remains a tie.
#[test]
fn d2r2_non_function_name_is_a_static_limit() {
    let source = padded(
        r"
namespace legacy {
struct f {};
int f(int n) { return n; }
template<class T> int holder(T n) { return f(n); }
}
int main() { return legacy::holder(0); }
",
    );
    let root = test_root("d2r2-non-function-name");
    let summary =
        run(&root, "--forwarders=on", "stay legacy::holder\n", &[("m.cpp", &source)], &["m.cpp"]);
    assert_eq!(get_u64(forwarders(&summary), "declarations"), Some(0), "{summary:?}");
    let round = last_round(stage_rounds(stage(&summary, "lift")));
    let why = fs::read_to_string(root.join("store").join(format!("stay-explain.{round}"))).unwrap();
    assert!(why.contains("ordinary_lookup:not_function"), "{why}");
}

/// Spec migrate §11.9. A candidate's conditional introduction leaves a second
/// reader without a target. The exact lift can retry within its own budget.
#[test]
fn d2r2_typed_missing_member_uses_forwarder_budget() {
    let initial = padded(BOTH);
    let source = r#"
#define WITH_F 1
#include "h.h"
int check() { return legacy::conditional::holder(0); }
"#;
    let other = "#include \"h.h\"\nint no_call() { return 0; }\n";
    let header = r"
namespace legacy::conditional {
#if defined(WITH_F)
inline int f(int n) { return n; }
#endif
}
namespace legacy::conditional {
template<class T> int holder(T n) { return f(n); }
}
";
    let policy = format!("{POLICY}stay legacy::conditional::holder\n");
    let files =
        [("m.cpp", initial.as_str()), ("one.cpp", source), ("two.cpp", other), ("h.h", header)];
    let units = ["m.cpp", "one.cpp", "two.cpp"];
    let candidate = test_root("d2r2-typed-budget");
    let on = run_with(
        &candidate,
        "--forwarders=on",
        &policy,
        &files,
        &units,
        &["--max-rounds=1", "--forwarder-rounds=1"],
    );
    let lift = stage(&on, "lift");
    let rounds = stage_rounds(lift);
    let why = get_field(forwarders(lift), "reinstated").unwrap();
    assert_eq!(get_u64(why, "names_nothing"), Some(1), "{lift:?}");
    assert_eq!(rounds.len(), 2, "{lift:?}");
    assert_eq!(get_u64(&rounds[0], "judge_forwarder_passes"), Some(1), "{rounds:?}");
    assert_eq!(get_str(&rounds[1], "stop_reason"), Some("refusal_free"), "{rounds:?}");
    let patch = fs::read_to_string(candidate.join("final.patch")).unwrap();
    wp343_compile_image(
        "d2r2-typed-budget",
        &candidate.join("src"),
        &candidate.join("vfs.json"),
        &units,
        &patch,
    );
}
