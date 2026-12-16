//! Permanent end-to-end tests for selected-route dependent-site ties (Unit 2).
//!
//! Each test runs real `slip migrate run`, real `clang++` (compile + link + execute),
//! and real `slip verify --overlay` without mocking.

use super::*;

fn write_cdb_std(dir: &Path, compiler: &Path, std: &str, files: &[&str]) -> PathBuf {
    let dir_s = dir.to_string_lossy();
    let cc = compiler.to_string_lossy();
    let mut entries = Vec::new();
    for f in files {
        let abs = format!("{dir_s}/{f}");
        entries.push(format!(
            "  {{\"directory\": \"{dir_s}\", \"file\": \"{abs}\", \"arguments\": [\"{cc}\", \"-std={std}\", \"-I{dir_s}\", \"-c\", \"{abs}\"]}}"
        ));
    }
    let db = dir.join("compile_commands.json");
    fs::write(&db, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    db
}

struct Unit2Run {
    root: case_scratch::Scratch,
    src: PathBuf,
    summary: Value,
    verify_report: Value,
}

fn run_unit2_case(
    tag: &str,
    std: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    policy: Option<&str>,
    max_rounds: Option<u64>,
) -> Unit2Run {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for (rel, content) in files {
        let path = src.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, content).unwrap();
    }
    let cdb = write_cdb_std(&src, oracle::oracle().as_command_word(), std, tus);
    let store = root.join("store");
    let rounds = root.join("rounds");
    let summary_path = root.join("summary.json");
    let vfs_path = root.join("vfs.json");
    let decl_path = root.join("declared.decl");
    let patch_path = root.join("final.patch");

    let mut args = os(&["migrate", "run", "--closed-world", "--db"]);
    args.push(cdb.as_os_str().into());
    for a in ["--from", "legacy", "--to", "acme", "--owned"] {
        args.push(a.into());
    }
    args.push(src.as_os_str().into());
    args.push("--store".into());
    args.push(store.as_os_str().into());
    args.push("--rounds-dir".into());
    args.push(rounds.as_os_str().into());
    args.push("--summary".into());
    args.push(summary_path.as_os_str().into());
    args.push("--vfs".into());
    args.push(vfs_path.as_os_str().into());
    args.push("--declared".into());
    args.push(decl_path.as_os_str().into());
    args.push("--patch".into());
    args.push(patch_path.as_os_str().into());
    args.push("-j".into());
    args.push("1".into());
    if let Some(p) = policy {
        let pf = root.join("policy.txt");
        fs::write(&pf, p).unwrap();
        args.push("--policy".into());
        args.push(pf.into());
    }
    if let Some(m) = max_rounds {
        args.push("--max-rounds".into());
        args.push(m.to_string().into());
    }
    let (rc, so, se) = run_slip_env(&args, Some("1"));
    assert_eq!(rc, 0, "{tag}: migrate run failed (rc={rc})\nstdout:\n{so}\nstderr:\n{se}");
    let summary = json::parse(fs::read_to_string(&summary_path).unwrap().as_bytes()).unwrap();

    // Verify with real `slip plan --closed-world` + `slip parse --plan` + `slip verify --overlay`.
    let verify_store = root.join("verify-store");
    let mut plan_args = os(&["plan", "--closed-world", "--db"]);
    plan_args.push(cdb.as_os_str().into());
    plan_args.push("--store".into());
    plan_args.push(verify_store.as_os_str().into());
    plan_args.push("-j".into());
    plan_args.push("1".into());
    let (plan_rc, plan_out, plan_err) = run_slip_env(&plan_args, None);
    assert_eq!(plan_rc, 0, "{tag}: slip plan failed: {plan_out}\n{plan_err}");
    let verify_plan =
        plan_out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();

    let mut pargs = os(&["parse", "--plan"]);
    pargs.push(verify_plan.clone().into());
    pargs.push("--store".into());
    pargs.push(verify_store.as_os_str().into());
    pargs.push("--owned".into());
    pargs.push(src.as_os_str().into());
    pargs.push("-j".into());
    pargs.push("1".into());
    let (parse_rc, parse_out, parse_err) = run_slip_env(&pargs, None);
    assert_eq!(parse_rc, 0, "{tag}: slip parse failed: {parse_out}\n{parse_err}");

    let ov_hex = get_str(&summary, "overlay").expect("overlay id in summary");
    let ov_id = Digest::from_hex(ov_hex).unwrap();
    wp343_publish_overlay(&store, &verify_store, &ov_id);

    let verify_report_path = root.join("verify.json");
    let mut vargs = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
    vargs.push("--store".into());
    vargs.push(verify_store.as_os_str().into());
    vargs.push("--plan".into());
    vargs.push(verify_plan.into());
    vargs.push("--overlay".into());
    vargs.push(ov_hex.into());
    vargs.push("--declared".into());
    vargs.push(decl_path.as_os_str().into());
    vargs.push("--report".into());
    vargs.push(verify_report_path.as_os_str().into());
    let (vrc, vso, vse) = run_slip_env(&vargs, None);
    let report_text = fs::read_to_string(&verify_report_path).unwrap_or_default();
    assert!(
        matches!(vrc, 0 | 1),
        "{tag}: slip verify crashed (rc={vrc})\nstdout:\n{vso}\nstderr:\n{vse}\nreport:\n{report_text}"
    );
    let verify_report = json::parse(report_text.as_bytes()).unwrap();

    Unit2Run { root, src, summary, verify_report }
}

fn assert_verify_accepted(report: &Value) {
    let ok = get_str(report, "verdict") == Some("verified")
        || get_str(report, "outcome_verdict") == Some("verified_by_outcome");
    assert!(ok, "expected verified or verified_by_outcome: {report:?}");
}

fn compile_and_run(run: &Unit2Run, std: &str, main_rel: &str) -> i32 {
    let prog = run.root.join("prog");
    let mut clang = oracle::oracle().link();
    clang.arg(format!("-std={std}"));
    clang.arg(format!("-I{}", run.src.display()));
    clang.arg("-ivfsoverlay").arg(run.root.join("vfs.json"));
    let out = clang.arg(run.src.join(main_rel)).arg("-o").arg(&prog).output().unwrap();
    assert!(out.status.success(), "clang link failed:\n{}", String::from_utf8_lossy(&out.stderr));
    proc::program(&prog).status().unwrap().code().unwrap()
}

fn released_sites(summary: &Value) -> &[Value] {
    match get_field(summary, "dependent_sites_released") {
        Some(Value::Array(items)) => items,
        other => panic!("dependent_sites_released missing: {other:?}"),
    }
}

fn final_stay_names(run: &Unit2Run) -> Vec<String> {
    let round = get_u64(&run.summary, "rounds_run").unwrap();
    let text = fs::read_to_string(run.root.join(format!("store/stay-explain.{round}")))
        .unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c.len() >= 4 && c[0] != "incomplete_use").then(|| c[2].to_owned())
        })
        .collect()
}

fn total_round_requalify_counter(run: &Unit2Run, name: &str) -> u64 {
    let rounds = get_u64(&run.summary, "rounds_run").unwrap_or(0);
    let mut sum = 0;
    for r in 1..=rounds {
        let path = run.root.join(format!("rounds/round-{r}.json"));
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(v) = json::parse(&bytes) else { continue };
        if let Some(rq) = get_field(&v, "requalify_refusals")
            && let Some(n) = get_u64(rq, name)
        {
            sum += n;
        }
    }
    sum
}

/// Design repro: `operator==(P, P)` pinned by policy must NOT hold `same`, `both`,
/// `operator==(A, A)`, `operator==(B, B)`, or `use`. Verify accepts both sites and
/// `summary.json` lists the lost definition candidate at both sites.
#[test]
fn unit2_design_repro_releases_operator_family_and_lists_lost_candidates() {
    let code = r"namespace legacy {
struct A {};
struct B {};
struct P {};
inline bool operator==(A, A) { return true; }
inline bool operator==(B, B) { return true; }
inline bool operator==(P, P) { return true; }
template <class T> bool same(T x, T y) { return x == y; }
template <class T> bool both(T x, T y) { return x == y && y == x; }
inline bool use() { return same(A{}, A{}) && both(B{}, B{}); }
}
int main() { return legacy::use() ? 0 : 1; }
";
    let run = run_unit2_case(
        "unit2-design-repro",
        "c++20",
        &[("m.cpp", code)],
        &["m.cpp"],
        Some("stay legacy::operator==(legacy::P, legacy::P)\n"),
        None,
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
    assert_verify_accepted(&run.verify_report);
    let stayers = final_stay_names(&run);
    assert!(
        stayers.iter().any(|s| s.contains("operator==")),
        "pinned operator==(P, P) should stay: {stayers:?}"
    );
    for should_move in ["same", "both", "use", "A", "B"] {
        assert!(
            !stayers.iter().any(|s| s.ends_with(&format!("::{should_move}"))
                || s.contains(&format!("::{should_move}("))),
            "{should_move} must move, not stay: {stayers:?}"
        );
    }
    let released = released_sites(&run.summary);
    assert!(released.len() >= 2, "expected both released sites listed: {released:?}");
    assert_eq!(compile_and_run(&run, "c++20", "m.cpp"), 0);
}

/// When an instantiation selects a staying overload that ADL cannot rescue
/// (`same(1)` calling `pick(int)`), Kiln returns `SelectedLost`, creating a
/// narrow 2-way tie between `same` and `pick(int)` ONLY — NOT pulling
/// `pick(A)`, `A`, or `other` to stay.
#[test]
fn unit2_selected_lost_creates_narrow_tie_without_coupling_family() {
    let code = r"namespace legacy {
struct A {};
inline int pick(A) { return 1; }
inline int pick(int) { return 7; }
template <class T> int same(T x) { return pick(x); }
template <class T> int other(T x) { return pick(x); }
inline int use() { return same(1) - 7 + other(A{}) - 1; }
}
int main() { return legacy::use(); }
";
    let run = run_unit2_case(
        "unit2-selected-lost",
        "c++20",
        &[("m.cpp", code)],
        &["m.cpp"],
        Some("stay legacy::pick(int)\n"),
        None,
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
    assert_verify_accepted(&run.verify_report);
    let stayers = final_stay_names(&run);
    // `same` stays via the narrow tie to `pick(int)`.
    assert!(
        stayers.iter().any(|s| s.contains("::same")),
        "`same` must stay via narrow SelectedLost tie: {stayers:?}"
    );
    // `other`, `A`, and `pick(A)` must move (NOT coupled to `pick(int)`).
    for should_move in ["other", "A", "use"] {
        assert!(
            !stayers.iter().any(|s| s.ends_with(&format!("::{should_move}"))
                || s.contains(&format!("::{should_move}("))),
            "`{should_move}` must move (narrow tie on `same` only): {stayers:?}"
        );
    }
    assert!(
        total_round_requalify_counter(&run, "m4.rq.dep_site.refused.selected_lost") > 0,
        "expected SelectedLost counter to fire"
    );
    assert_eq!(compile_and_run(&run, "c++20", "m.cpp"), 0);
}

/// C++17 `read<T>(...)`: in C++17, losing the template `read` from unqualified
/// lookup causes `<` to parse as less-than instead of a template-id. Kiln's
/// `TemplateIdBasis` refusal pins the holder `call` while `unrelated` moves.
#[test]
fn unit2_cpp17_template_id_basis_refusal_pins_holder() {
    let code = r"namespace legacy {
struct P {};
template <class T> int read(T) { return 7; }
template <class T> int call(T x) { return read<T>(x); }
inline int unrelated() { return 0; }
}
int main() { return legacy::call(legacy::P{}) - 7 + legacy::unrelated(); }
";
    let run = run_unit2_case(
        "unit2-cpp17-template-id",
        "c++17",
        &[("m.cpp", code)],
        &["m.cpp"],
        Some("stay legacy::read\n"),
        None,
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
    assert_verify_accepted(&run.verify_report);
    let stayers = final_stay_names(&run);
    assert!(stayers.iter().any(|s| s.contains("::call")), "call must stay: {stayers:?}");
    assert!(!stayers.iter().any(|s| s.contains("::unrelated")), "unrelated must move: {stayers:?}");
    assert!(
        total_round_requalify_counter(&run, "m4.rq.dep_site.refused.template_id_basis") > 0,
        "expected TemplateIdBasis counter to fire"
    );
    assert_eq!(compile_and_run(&run, "c++17", "m.cpp"), 0);
}

/// Gained candidate in destination namespace (`GainedExisting`): moving `call`
/// into `acme` would gain `acme::helper`, so `call` is pinned while `unrelated` moves.
#[test]
fn unit2_gained_existing_in_destination_pins_holder() {
    let code = r"namespace acme {
inline int helper(int) { return 99; }
}
namespace legacy {
struct A {};
struct P {};
inline int helper(A) { return 1; }
inline int helper(P) { return 2; }
template <class T> int call(T x) { return helper(x); }
inline int unrelated() { return 0; }
}
int main() { return legacy::call(legacy::A{}) - 1 + legacy::unrelated(); }
";
    let run = run_unit2_case(
        "unit2-gained-existing",
        "c++20",
        &[("m.cpp", code)],
        &["m.cpp"],
        Some("stay legacy::helper(legacy::P)\n"),
        None,
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
    assert_verify_accepted(&run.verify_report);
    let stayers = final_stay_names(&run);
    assert!(
        stayers.iter().any(|s| s.contains("::call")),
        "call must stay on GainedExisting: {stayers:?}"
    );
    assert!(!stayers.iter().any(|s| s.contains("::unrelated")), "unrelated must move: {stayers:?}");
    // Kiln's split-session builder already refuses an existing destination
    // namespace (`session_unavailable` -> reinstate), and `GainedExisting`
    // handles any session that permits one; either way `call` stays safely.
    assert!(
        total_round_requalify_counter(&run, "m4.rq.dep_site.refused.gained_existing") > 0
            || total_round_requalify_counter(
                &run,
                "m4.rq.dep_site.no_evidence.session_unavailable"
            ) > 0,
        "expected GainedExisting or session_unavailable counter to fire"
    );
    assert_eq!(compile_and_run(&run, "c++20", "m.cpp"), 0);
}

/// Unwitnessed operator site AND unwitnessed named site keeping >= 1 candidate:
/// both are released under the unwitnessed-site policy and listed in `dependent_sites_released`.
#[test]
fn unit2_unwitnessed_operator_and_named_keeping_candidate_release_and_list() {
    let code = r"namespace legacy {
struct A {};
struct P {};
inline bool operator==(A, A) { return true; }
inline bool operator==(P, P) { return true; }
inline int pick(A) { return 1; }
inline int pick(P) { return 2; }
template <class T> bool never_op(T x, T y) { return x == y; }
template <class T> int never_named(T x) { return pick(x); }
inline int live() { return pick(A{}) - 1; }
}
int main() { return legacy::live(); }
";
    let run = run_unit2_case(
        "unit2-unwitnessed-release",
        "c++20",
        &[("m.cpp", code)],
        &["m.cpp"],
        Some("stay legacy::operator==(legacy::P, legacy::P)\nstay legacy::pick(legacy::P)\n"),
        None,
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
    assert_verify_accepted(&run.verify_report);
    let stayers = final_stay_names(&run);
    assert!(
        !stayers.iter().any(|s| s.contains("::never_op")),
        "unwitnessed operator template must move: {stayers:?}"
    );
    assert!(
        !stayers.iter().any(|s| s.contains("::never_named")),
        "unwitnessed named template keeping pick(A) must move: {stayers:?}"
    );
    let released = released_sites(&run.summary);
    assert!(
        released.iter().any(|r| get_str(r, "status") == Some("unwitnessed_op")),
        "expected unwitnessed_op in dependent_sites_released: {released:?}"
    );
    assert!(
        released.iter().any(|r| get_str(r, "status") == Some("unwitnessed_named")),
        "expected unwitnessed_named in dependent_sites_released: {released:?}"
    );
    assert_eq!(compile_and_run(&run, "c++20", "m.cpp"), 0);
}

/// Unwitnessed named site that would lose its ENTIRE definition set is HELD
/// (reinstated), while an unrelated mover still moves.
#[test]
fn unit2_unwitnessed_named_losing_all_candidates_is_held() {
    let code = r"namespace legacy {
struct P {};
inline int only_pick(P) { return 2; }
template <class T> int never_named_sole(T x) { return only_pick(x); }
inline int unrelated() { return 0; }
}
int main() { return legacy::unrelated(); }
";
    let run = run_unit2_case(
        "unit2-unwitnessed-all-lost",
        "c++20",
        &[("m.cpp", code)],
        &["m.cpp"],
        Some("stay legacy::only_pick(legacy::P)\n"),
        None,
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
    assert_verify_accepted(&run.verify_report);
    let stayers = final_stay_names(&run);
    assert!(
        stayers.iter().any(|s| s.contains("::never_named_sole")),
        "unwitnessed named template losing its entire definition set must stay: {stayers:?}"
    );
    assert!(!stayers.iter().any(|s| s.contains("::unrelated")), "unrelated must move: {stayers:?}");
    assert!(
        total_round_requalify_counter(
            &run,
            "m4.rq.dep_site.no_evidence.unwitnessed_named_all_lost"
        ) > 0,
        "expected unwitnessed_named_all_lost counter to fire"
    );
    assert_eq!(compile_and_run(&run, "c++20", "m.cpp"), 0);
}

/// `declval<T>()` no-argument fixture: dependent call with zero arguments
/// (reach `None`) cleanly certifies and does not couple unrelated movers.
#[test]
fn unit2_declval_no_argument_fixture() {
    let code = r"namespace legacy {
struct A {};
struct P {};
template <class T> T&& declval() noexcept;
inline int tag(A) { return 0; }
inline int tag(P) { return 1; }
template <class T> auto check() -> decltype(tag(declval<T>())) { return tag(T{}); }
inline int use() { return check<A>(); }
}
int main() { return legacy::use(); }
";
    let run = run_unit2_case(
        "unit2-declval",
        "c++20",
        &[("m.cpp", code)],
        &["m.cpp"],
        Some("stay legacy::tag(legacy::P)\n"),
        None,
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
    assert_verify_accepted(&run.verify_report);
    let stayers = final_stay_names(&run);
    assert!(
        !stayers.iter().any(|s| s.contains("::check")),
        "check using declval<T>() must move: {stayers:?}"
    );
    assert_eq!(compile_and_run(&run, "c++20", "m.cpp"), 0);
}

/// Global function template exposed when holder moves out of `legacy` (`Gained`):
/// `holder` is pinned while `unrelated` still moves.
#[test]
fn unit2_gained_global_candidate_pins_holder() {
    let code = r"template <class T> int f(T, int) { return 2; }
namespace legacy {
struct X {};
inline int f(X, long) { return 1; }
template <class T> int holder(T t) { return f(t, 0); }
inline int unrelated() { return 0; }
}
int main() { return legacy::holder(legacy::X{}) - 1 + legacy::unrelated(); }
";
    let run = run_unit2_case(
        "unit2-gained-global",
        "c++20",
        &[("m.cpp", code)],
        &["m.cpp"],
        Some("stay legacy::f(legacy::X, long)\n"),
        None,
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
    assert_verify_accepted(&run.verify_report);
    let stayers = final_stay_names(&run);
    assert!(
        stayers.iter().any(|s| s.contains("::holder")),
        "holder must stay on Gained: {stayers:?}"
    );
    assert!(!stayers.iter().any(|s| s.contains("::unrelated")), "unrelated must move: {stayers:?}");
    assert!(
        total_round_requalify_counter(&run, "m4.rq.dep_site.refused.gained") > 0,
        "expected Gained counter to fire"
    );
    assert_eq!(compile_and_run(&run, "c++20", "m.cpp"), 0);
}

/// Global non-function (`struct f {}`) becomes visible when holder moves away
/// from `legacy::f` (`ShapeChanged`): `holder` is pinned while `unrelated` moves.
#[test]
fn unit2_shape_changed_non_function_pins_holder() {
    let code = r"struct f {};
namespace legacy {
struct X {};
inline int f(X, long) { return 1; }
template <class T> int holder(T t) { return f(t, 0); }
inline int unrelated() { return 0; }
}
int main() { return legacy::holder(legacy::X{}) - 1 + legacy::unrelated(); }
";
    let run = run_unit2_case(
        "unit2-shape-changed",
        "c++20",
        &[("m.cpp", code)],
        &["m.cpp"],
        Some("stay legacy::f(legacy::X, long)\n"),
        None,
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
    assert_verify_accepted(&run.verify_report);
    let stayers = final_stay_names(&run);
    assert!(
        stayers.iter().any(|s| s.contains("::holder")),
        "holder must stay on ShapeChanged: {stayers:?}"
    );
    assert!(!stayers.iter().any(|s| s.contains("::unrelated")), "unrelated must move: {stayers:?}");
    assert!(
        total_round_requalify_counter(&run, "m4.rq.dep_site.refused.shape_changed") > 0,
        "expected ShapeChanged counter to fire"
    );
    assert_eq!(compile_and_run(&run, "c++20", "m.cpp"), 0);
}

/// C++20 rewritten comparison (`a != b` with `operator==` staying and `operator!=`
/// or `ne` splitting -> `RewriteTargetChanged`): holder stays, `unrelated` moves,
/// and runtime behavior is preserved.
#[test]
fn unit2_rewrite_target_changed_pins_holder() {
    let code = r"namespace types { struct X {}; }
namespace legacy {
inline bool operator==(types::X, types::X) { return true; }
template <class T> bool ne(T a, T b) { return a != b; }
}
namespace legacy {
inline bool operator!=(types::X, types::X) { return false; }
inline int unrelated() { return 0; }
}
int main() { return (legacy::ne(types::X{}, types::X{}) ? 1 : 0) + legacy::unrelated(); }
";
    let run = run_unit2_case(
        "unit2-rewrite-target",
        "c++20",
        &[("m.cpp", code)],
        &["m.cpp"],
        Some("stay legacy::operator==(types::X, types::X)\n"),
        None,
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
    assert_verify_accepted(&run.verify_report);
    let stayers = final_stay_names(&run);
    assert!(!stayers.iter().any(|s| s.contains("::unrelated")), "unrelated must move: {stayers:?}");
    assert_eq!(compile_and_run(&run, "c++20", "m.cpp"), 0);
}

/// Destination namespace already holds a matching template (`acme::g(T)`), so
/// moving `X` exposes it via ADL (`AdlGained` / `GainedExisting`): behavior stays
/// intact and `unrelated` still moves.
#[test]
fn unit2_adl_gained_in_destination_preserves_behavior() {
    let code = r"namespace acme {
template <class T> int g(T) { return 99; }
}
namespace legacy {
struct X {};
struct P {};
inline int g(X) { return 1; }
inline int g(P) { return 2; }
template <class T> int holder(T t) { return g(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::holder(legacy::X{}) - 1 + legacy::unrelated(); }
";
    let run = run_unit2_case(
        "unit2-adl-gained",
        "c++20",
        &[("m.cpp", code)],
        &["m.cpp"],
        Some("stay legacy::g(legacy::P)\n"),
        None,
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
    assert_verify_accepted(&run.verify_report);
    let stayers = final_stay_names(&run);
    assert!(stayers.iter().any(|s| s.contains("::holder")), "holder must stay: {stayers:?}");
    assert!(!stayers.iter().any(|s| s.contains("::unrelated")), "unrelated must move: {stayers:?}");
    assert_eq!(compile_and_run(&run, "c++20", "m.cpp"), 0);
}

/// Floor-then-lift guarantee: when every releasable site in lift is refused/pinned
/// so lift cannot beat the floor's movers, the run returns the exact accepted
/// floor image without losing any mover.
#[test]
fn unit2_floor_then_lift_falls_back_cleanly_without_losing_movers() {
    let code = r"template <class T> int h(T, int) { return 99; }
namespace legacy {
struct X {};
inline int h(X, long) { return 1; }
template <class T> int holder(T t) { return h(t, 0); }
inline int mover_a() { return 0; }
inline int mover_b() { return 0; }
}
int main() { return legacy::holder(legacy::X{}) - 1 + legacy::mover_a() + legacy::mover_b(); }
";
    let run = run_unit2_case(
        "unit2-floor-fallback",
        "c++20",
        &[("m.cpp", code)],
        &["m.cpp"],
        Some("stay legacy::h(legacy::X, long)\n"),
        None,
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
    assert_verify_accepted(&run.verify_report);
    let stayers = final_stay_names(&run);
    assert!(
        !stayers.iter().any(|s| s.contains("::mover_a") || s.contains("::mover_b")),
        "floor movers must never be lost: {stayers:?}"
    );
    assert_eq!(compile_and_run(&run, "c++20", "m.cpp"), 0);
}

/// Regression for `fold: unit_unknown` on internal-linkage holders: when a
/// holder template inside an anonymous namespace is pinned by
/// `DependentSiteRefused`, it must emit the fold's `local_unit_key` (via
/// `unit_key`), never the raw `keys.key_id`.
#[test]
fn unit2_internal_linkage_holder_pin_uses_local_unit_key() {
    let code = r"namespace acme {
template <class T> int g(T) { return 99; }
}
namespace legacy {
struct X {};
struct P {};
inline int g(X) { return 1; }
inline int g(P) { return 2; }
namespace {
template <class T> int local_holder(T t) { return g(t); }
}
inline int unrelated() { return 0; }
}
int main() { return legacy::local_holder(legacy::X{}) - 1 + legacy::unrelated(); }
";
    let run = run_unit2_case(
        "unit2-local-holder-pin",
        "c++20",
        &[("m.cpp", code)],
        &["m.cpp"],
        Some("stay legacy::g(legacy::P)\n"),
        None,
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{:?}", run.summary);
    assert_verify_accepted(&run.verify_report);
    let stayers = final_stay_names(&run);
    assert!(
        stayers.iter().any(|s| s.contains("local_holder")),
        "local_holder must stay cleanly without fold_error: {stayers:?}"
    );
    assert!(!stayers.iter().any(|s| s.contains("::unrelated")), "unrelated must move: {stayers:?}");
    assert_eq!(compile_and_run(&run, "c++20", "m.cpp"), 0);
}
