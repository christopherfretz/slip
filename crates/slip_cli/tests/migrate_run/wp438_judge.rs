use super::*;

pub(super) const SOURCE: &str = r#"
#include "dep/lookup.h"
namespace legacy::detail {
struct Number { int n; };
Number &operator+=(Number &, long);
int hash_value(Number);
}
Number &detail::operator+=(Number &a, long b) { a.n += int(b); return a; }
int detail::hash_value(Number a) { return a.n; }
int main() { Number a{1}; return detail::hash_value(a += 3L) - 4; }
// Concrete split lookup certifies the ordinary references. The dependent
// overload set still requires a post-image parse.
namespace legacy {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
template<class T> int call(T t) { return legacy::pick(t); }
int instantiate() { return call(42); }
"#;

fn run(root: &Path, limit: &str, source: &str, policy: &str, additional: &[(&str, &str)]) -> Value {
    run_with_options(root, limit, source, policy, additional, &[])
}

pub(super) fn run_with_options(
    root: &Path,
    limit: &str,
    source: &str,
    policy: &str,
    additional: &[(&str, &str)],
    options: &[&str],
) -> Value {
    run_with_standard(root, limit, source, policy, additional, options, "c++20")
}

pub(super) fn run_with_standard(
    root: &Path,
    limit: &str,
    source: &str,
    policy: &str,
    additional: &[(&str, &str)],
    options: &[&str],
    standard: &str,
) -> Value {
    run_fixture(root, limit, source, policy, additional, (options, standard), |_| {})
}

/// The same, of a run that ends with exit 1.
pub(super) fn run_that_stops(
    root: &Path,
    source: &str,
    policy: &str,
    additional: &[(&str, &str)],
    options: &[&str],
    standard: &str,
) -> Value {
    let (code, said, summary) =
        run_to_end(root, "", source, policy, additional, (options, standard), |_| {});
    assert_eq!(code, 1, "{said}");
    summary
}

pub(super) fn run_configured(
    root: &Path,
    limit: &str,
    source: &str,
    policy: &str,
    additional: &[(&str, &str)],
    options: &[&str],
    configure: impl FnOnce(&Path),
) -> Value {
    run_fixture(root, limit, source, policy, additional, (options, "c++20"), configure)
}

pub(super) fn run_fixture(
    root: &Path,
    limit: &str,
    source: &str,
    policy: &str,
    additional: &[(&str, &str)],
    (options, standard): (&[&str], &str),
    configure: impl FnOnce(&Path),
) -> Value {
    let (code, said, summary) =
        run_to_end(root, limit, source, policy, additional, (options, standard), configure);
    assert_eq!(code, 0, "{said}");
    summary
}

/// The exit code of a run, its output and its summary.
pub(super) fn run_to_end(
    root: &Path,
    limit: &str,
    source: &str,
    policy: &str,
    additional: &[(&str, &str)],
    parse: (&[&str], &str),
    configure: impl FnOnce(&Path),
) -> (i32, String, Value) {
    run_switched(root, limit, source, policy, additional, parse, configure, None)
}

/// The same with the trial switch of WP-827 set to `friend_lines`.
#[allow(clippy::too_many_arguments)]
pub(super) fn run_switched(
    root: &Path,
    limit: &str,
    source: &str,
    policy: &str,
    additional: &[(&str, &str)],
    parse: (&[&str], &str),
    configure: impl FnOnce(&Path),
    friend_lines: Option<&str>,
) -> (i32, String, Value) {
    let (code, said) =
        text_switched(root, limit, source, policy, additional, parse, configure, friend_lines);
    let summary = fs::read(root.join("summary.json"));
    let summary = summary.unwrap_or_else(|_| panic!("no summary: {said}"));
    (code, said, json::parse(&summary).unwrap())
}

/// The exit code of a run and its output. It may end before its summary.
pub(super) fn run_text(
    root: &Path,
    limit: &str,
    source: &str,
    policy: &str,
    additional: &[(&str, &str)],
    parse: (&[&str], &str),
    configure: impl FnOnce(&Path),
) -> (i32, String) {
    text_switched(root, limit, source, policy, additional, parse, configure, None)
}

/// The same with the trial switch of WP-827 set to `friend_lines`.
#[allow(clippy::too_many_arguments)]
fn text_switched(
    root: &Path,
    limit: &str,
    source: &str,
    policy: &str,
    additional: &[(&str, &str)],
    (options, standard): (&[&str], &str),
    configure: impl FnOnce(&Path),
    friend_lines: Option<&str>,
) -> (i32, String) {
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    fs::write(src.join("m.cpp"), source).unwrap();
    fs::write(
        dep.join("lookup.h"),
        "namespace legacy::detail {\n#if 1\ninline int fixed() { return 0; }\n#endif\n}\n\
         using namespace legacy;\nusing namespace detail;\n",
    )
    .unwrap();
    let mut units = vec!["m.cpp"];
    for &(path, text) in additional {
        fs::write(src.join(path), text).unwrap();
        if Path::new(path).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("cpp")) {
            units.push(path);
        }
    }
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &units, standard);
    configure(&cdb);
    let mut args = os(&["migrate", "run"]);
    if !options.contains(&"-j") {
        args.extend(os(&["-j", "1"]));
    }
    if !options.contains(&"--from") {
        args.extend(os(&["--from", "legacy", "--to", "acme"]));
    }
    if !limit.is_empty() {
        args.extend(os(&["--judge-rounds", limit]));
    }
    args.extend(os(options));
    let policy_file = root.join("policy");
    fs::write(&policy_file, policy).unwrap();
    for (flag, path) in [
        ("--policy", policy_file),
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", dep),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_switched(&args, Some("1"), friend_lines);
    fs::write(root.join("stdout"), &out).unwrap();
    fs::write(root.join("exit"), code.to_string()).unwrap();
    (code, format!("{out}\n{err}"))
}

fn count(summary: &Value, name: &str) -> u64 {
    get_field(summary, "rounds")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .filter_map(|round| get_u64(round, name))
        .sum()
}

#[test]
fn wp438_judges_a_dependent_call_after_static_conditional_lookup() {
    let disabled = test_root("wp438-judge-disabled");
    let summary = run(&disabled, "0", SOURCE, "", &[]);
    assert_eq!(count(&summary, "m4.rq.judge.passes"), 0, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.cert.post"), 0, "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(get_u64(&summary, "pins_added").is_some_and(|count| count > 0), "{summary:?}");
    let patch = fs::read_to_string(disabled.join("final.patch")).unwrap();
    assert!(!patch.contains("acme::pick") && !patch.contains("namespace acme {"), "{patch}");
    let enabled = test_root("wp438-judge-enabled");
    let summary = run(&enabled, "4", SOURCE, "", &[]);
    let passes = count(&summary, "m4.rq.judge.passes");
    assert!((1..=4).contains(&passes), "{summary:?}");
    assert!(count(&summary, "m4.rq.cert.post") > 0, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.judge.unobserved"), 0, "{summary:?}");
    let records: Vec<_> = get_field(&summary, "rounds")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .filter_map(|round| get_field(round, "judge_passes").and_then(Value::as_array))
        .flatten()
        .collect();
    assert_eq!(records.len() as u64, passes);
    let final_pass = records.last().unwrap();
    assert_eq!(get_str(final_pass, "overlay"), get_str(&summary, "overlay"));
    assert_eq!(get_u64(final_pass, "m4.rq.cert.post"), Some(count(&summary, "m4.rq.cert.post")));
    assert_eq!(get_u64(final_pass, "judge_unattributed"), Some(0));
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let patch = fs::read_to_string(enabled.join("final.patch")).unwrap();
    assert!(patch.contains("acme::detail::hash_value"), "{patch}");
    assert!(
        !patch.lines().any(|line| {
            (line.starts_with("--- ") || line.starts_with("+++ ")) && line.contains("dep/lookup.h")
        }),
        "{patch}"
    );
    wp343_compile_image(
        "wp438",
        &enabled.join("src"),
        &enabled.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn wp438_post_parse_certifies_a_dependent_overload_set() {
    let source = "namespace legacy {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
template<class T> int call(T t) { return legacy::pick(t); }
int main() { return call(42) - 42; }
";
    let disabled = test_root("wp438-kj1-disabled");
    let baseline = run(&disabled, "0", source, "", &[]);
    assert_eq!(count(&baseline, "m4.rq.cert.post"), 0, "{baseline:?}");

    let enabled = test_root("wp438-kj1-enabled");
    let summary = run(&enabled, "4", source, "", &[]);
    assert_eq!(count(&summary, "m4.rq.cert.post"), 1, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.judge.refuted"), 0, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.judge.unobserved"), 0, "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    let [round] = rounds else {
        panic!("{summary:?}");
    };
    let passes = get_field(round, "judge_passes").unwrap().as_array().unwrap();
    let [pass] = passes else {
        panic!("{summary:?}");
    };
    let classes = get_field(pass, "sites_by_class").unwrap();
    assert_eq!(get_u64(classes, "spell_rejected:anchor_unnamed"), Some(1), "{summary:?}");
    let id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    let store = Store::open(&enabled.join("store"), Access::Shared).unwrap();
    let overlay =
        Overlay::from_bytes(&store.read_object(Object::Overlay, &id).unwrap().unwrap()).unwrap();
    let [binding] = overlay.spelling_roles.as_slice() else {
        panic!("expected one definition-time obligation, got {:?}", overlay.spelling_roles);
    };
    assert_eq!(binding.role, slip_model::overlay::SpellingRole::DEFINITION_CANDIDATES);
    assert!(binding.candidate_only);
    assert_eq!(&source[binding.pre_lo as usize..binding.pre_hi as usize], "legacy::pick");
    let patch = fs::read_to_string(enabled.join("final.patch")).unwrap();
    assert!(patch.contains("return acme::pick(t);"), "{patch}");
    wp343_compile_image(
        "wp438-kj1",
        &enabled.join("src"),
        &enabled.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn wp438_partial_move_preserves_a_retained_signature_type() {
    let source = "namespace legacy { struct Stay { int value; }; }
namespace legacy {
template<class T> Stay pick(T t) { return {int(t)}; }
Stay pick(int t) { return {t}; }
}
template<class T> int call(T t) { return legacy::pick(t).value; }
int main() { return call(42) - 42; }
";
    let root = test_root("wp438-kj1-split");
    let summary = run(
        &root,
        "4",
        source,
        "stay legacy::Stay
",
        &[],
    );
    assert_eq!(count(&summary, "m4.rq.judge.passes"), 1, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.cert.post"), 1, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.judge.refuted"), 0, "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("return acme::pick(t).value;"), "{patch}");
    assert!(patch.contains("legacy::Stay pick("), "{patch}");
    wp343_compile_image(
        "wp438-partial",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn wp438_pins_a_nonoffered_shared_refusal_before_judging_spellings() {
    let enabled = test_root("wp438-early-judge-enabled");
    let shared = r#"#include "own.h"
INSTREG(legacy::GCRegistry)
inline int user() { return legacy::Registry<legacy::GCS>::Head ? 1 : 0; }
"#;
    let source = format!("#include \"registry-user.h\"\n{SOURCE}");
    let summary = run(
        &enabled,
        "4",
        &source,
        "",
        &[
            ("own.h", wp378_namespace_pin::WP378_REGISTRY),
            ("registry-user.h", shared),
            ("r.cpp", "#include \"registry-user.h\"\n"),
        ],
    );
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    let first = rounds.first().unwrap();
    assert_eq!(get_u64(first, "m4.rq.judge.passes"), Some(0), "{summary:?}");
    assert!(get_u64(first, "pins_added").is_some_and(|n| n > 0), "{summary:?}");
    assert!(
        get_u64(get_field(first, "m4.rq.judge.pre_pin").unwrap(), "macro_body")
            .is_some_and(|n| n > 0),
        "{summary:?}"
    );
    assert!(rounds.iter().skip(1).any(|r| get_u64(r, "m4.rq.cert.post") == Some(1)), "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.judge.blinded"), 0, "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    let patch = fs::read_to_string(enabled.join("final.patch")).unwrap();
    assert!(patch.contains("acme::detail::hash_value"), "{patch}");
    wp343_compile_image(
        "wp438-pre-pin",
        &enabled.join("src"),
        &enabled.join("vfs.json"),
        &["m.cpp", "r.cpp"],
        &patch,
    );
}

const PAIR_SOURCE: &str = r#"#include "dep/yaml.h"
namespace legacy { struct Moved {}; }
using namespace legacy;
using namespace yaml;
Moved *moved;
Node *old;
void yaml::retained() {}
namespace legacy {
template<class T> int pick(T t) { return int(t); }
}
template<class T> int call(T t) { return legacy::pick(t); }
int main() { return call(42) - 42; }
"#;

const PAIR_FILES: &[(&str, &str)] = &[
    ("dep/yaml.h", "namespace legacy::yaml { struct Node {}; void retained(); }\n"),
    ("late.cpp", "namespace legacy::yaml { int late_mover() { return 7; } }\n"),
];

fn pair_with_failed_recheck() -> String {
    // Removing the ambiguous pair still leaves the moved function's assertion false.
    PAIR_SOURCE.replace(
        "struct Moved {};",
        "struct Moved {}; void scope() { static_assert(__PRETTY_FUNCTION__[5] == 'l'); }",
    )
}

fn assert_plan_time_pair_resolution(tag: &str, root: &Path, summary: &Value, tus: &[&str]) {
    assert_eq!(get_u64(summary, "rounds_run"), Some(1), "{tag}: {summary:?}");
    assert_eq!(get_u64(summary, "pins_added"), Some(0), "{tag}: {summary:?}");
    assert_eq!(count(summary, "fallback_added"), 0, "{tag}: {summary:?}");
    assert_eq!(get_u64(summary, "m4.rq.judge.pair_fallback"), Some(0), "{tag}: {summary:?}");
    assert_eq!(get_u64(summary, "m4.rq.judge.pair_pins"), Some(0), "{tag}: {summary:?}");
    assert_eq!(count(summary, "m4.rq.judge.blinded"), 0, "{tag}: {summary:?}");
    assert_eq!(count(summary, "m4.rq.cert.post"), 1, "{tag}: {summary:?}");
    assert_eq!(get_str(summary, "plan_state"), Some("complete"), "{tag}: {summary:?}");
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("using namespace ::acme::yaml;"), "{tag}: {patch}");
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), tus, &patch);
}

#[test]
fn wp438_guarded_pair_resolves_at_plan_time_without_ambiguity() {
    let root = test_root("wp438-guarded-pair");
    let summary = run_with_options(&root, "2", PAIR_SOURCE, "", PAIR_FILES, &["--max-rounds", "1"]);
    assert_plan_time_pair_resolution("wp438-guarded-pair", &root, &summary, &["m.cpp", "late.cpp"]);

    // Verify the strict `slip verify` verdict on the plan-time result.
    let (patch, report, verify_summary) = wp343_run_summary(
        "wp438-guarded-pair-verify",
        &[PAIR_FILES[0], PAIR_FILES[1], ("m.cpp", PAIR_SOURCE)],
        &["m.cpp", "late.cpp"],
    );
    assert_eq!(get_u64(&verify_summary, "pins_added"), Some(0), "{verify_summary:?}");
    wp343_verified("wp438-guarded-pair-verify", &report, &patch);
}

#[test]
fn wp438_guarded_pair_with_macro_declared_old_namespace_resolves_at_plan_time() {
    let root = test_root("wp438-blinded-pin");
    let summary = run(
        &root,
        "4",
        PAIR_SOURCE,
        "",
        &[
            (
                "dep/yaml.h",
                "#define OLD_YAML legacy::yaml\nnamespace OLD_YAML { struct Node {}; void retained(); }\n",
            ),
            PAIR_FILES[1],
        ],
    );
    assert_plan_time_pair_resolution("wp438-macro-old-ns", &root, &summary, &["m.cpp", "late.cpp"]);
}

#[test]
fn wp438_guarded_pair_with_broken_moved_assertion_stays_unapplied() {
    let root = test_root("wp438-pair-recheck-fails");
    let source = pair_with_failed_recheck();
    let summary = run_with_options(&root, "2", &source, "", PAIR_FILES, &["--max-pins", "0"]);
    assert_eq!(get_u64(&summary, "m4.rq.judge.pair_fallback"), Some(0), "{summary:?}");
    assert_eq!(get_u64(&summary, "m4.rq.judge.pair_pins"), Some(0), "{summary:?}");
    assert_eq!(get_u64(&summary, "judge_unattributed"), Some(1), "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("max_pins"), "{summary:?}");
    assert!(get_str(&summary, "overlay").is_none(), "{summary:?}");
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

#[cfg(target_os = "linux")]
fn snapshot_passes(tag: &str, source: &str, options: &[&str]) -> Vec<Vec<slip_model::VerifyWork>> {
    let root = test_root(tag);
    // The second reader's default argument (the WP-342 control) needs
    // a detailed walk on every pass, even after the other calls are repaired.
    let other = "namespace legacy::support {
inline int g() { return 1; }
}
template<class T> constexpr bool empty_v() { return __is_empty(T); }
template<class T> struct is_empty { static constexpr bool value = empty_v<T>(); };
template<class H, bool = is_empty<H>::value> struct Head { H head; };
struct X { int n; };
int use() { Head<X> h{{1}}; return h.head.n + legacy::support::g(); }
";
    // Leave the default budget in effect, even for a one-pass run.
    let s = run_with_options(&root, "", source, "", &[("other.cpp", other)], options);
    assert_eq!(get_str(&s, "stop_reason"), Some("refusal_free"), "{tag}");
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let plan = Digest::from_hex(get_str(&s, "plan").unwrap()).unwrap();
    let passes = get_field(&s, "judge_passes").unwrap().as_array().unwrap();
    assert!(!store.root().join("verify-pre").exists());
    assert!(fs::read_dir(store.root().join("tmp")).unwrap().next().is_none());
    passes
        .iter()
        .map(|pass| {
            let round = get_u64(pass, "verify_round").unwrap();
            let bytes = store.latest_run_of_round(&plan, Phase::Verify, round).unwrap().unwrap();
            let run = RunRecord::from_bytes(&bytes).unwrap();
            assert_eq!(run.jobs.len(), 2);
            run.jobs.iter().map(|job| job.verify.unwrap()).collect()
        })
        .collect()
}

#[test]
#[cfg(target_os = "linux")]
fn wp483_ordinary_snapshots_start_on_the_second_actual_pass() {
    let source = "namespace legacy::detail {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
namespace first {
struct acme {};
template<class T> int call(T t) { return legacy::detail::pick(t); }
}
namespace second {
namespace acme::detail { inline int pick(int t) { return t + 1; } }
template<class T> int call(T t) { return legacy::detail::pick(t); }
}
int main() { return first::call(21) + second::call(21) - 42; }
";
    let two = source.replace("struct acme {};", "");
    let one =
        two.replace("namespace acme::detail { inline int pick(int t) { return t + 1; } }", "");
    for (tag, src, n) in [
        ("wp483-once", one.as_str(), 1),
        ("wp483-twice", two.as_str(), 2),
        ("wp483-judge", source, 3),
    ] {
        let jobs = snapshot_passes(tag, src, &[]);
        assert_eq!(jobs.len(), n, "{tag}: {jobs:?}");
        assert!(jobs[0].iter().any(|w| w.frontend_runs == 2));
        assert!(jobs[0].iter().all(|w| w.snapshot_bytes == 0 && !w.pre_cached), "{tag}: {jobs:?}");
        if n >= 2 {
            assert!(jobs[1].iter().any(|w| w.snapshot_bytes > 32));
            assert!(jobs[1].iter().all(|w| !w.pre_cached));
        }
        if n == 3 {
            assert_eq!(jobs[2].iter().filter(|w| w.pre_cached).count(), 1);
            assert!(jobs[2].iter().all(|w| w.snapshot_bytes == 0));
        }
    }
}

#[cfg(target_os = "linux")]
const LADDER_CACHE: &str = r"namespace legacy { int f() { return 0; } }
#define XX(x) (#x, x)
int main() { return XX(legacy::f()); }
namespace legacy { struct S {}; int other(S) { return 1; } }
";

#[test]
#[cfg(target_os = "linux")]
fn wp483_ladder_unpasted_reuses_the_snapshot_on_both_retries() {
    let jobs = snapshot_passes("wp483-unpasted", LADDER_CACHE, &["--site-ladders"]);
    assert_eq!(jobs.len(), 3, "{jobs:?}");
    assert!(jobs[0].iter().any(|w| w.snapshot_bytes > 32 && !w.pre_cached));
    for retry in &jobs[1..] {
        assert!(
            retry.iter().any(|w| w.pre_cached && w.frontend_runs == 1 && w.snapshot_bytes == 0)
        );
    }
}

#[test]
#[cfg(target_os = "linux")]
fn wp483_ladder_second_pass_reuses_the_first_snapshot() {
    let source = wp463_ladders::paste_trigger(LADDER_CACHE);
    let jobs = snapshot_passes("wp483-ladder", &source, &["--site-ladders"]);
    assert_eq!(jobs.len(), 2, "{jobs:?}");
    assert!(jobs[0].iter().any(|w| w.snapshot_bytes > 32 && !w.pre_cached));
    assert!(jobs[1].iter().any(|w| w.pre_cached && w.frontend_runs == 1 && w.snapshot_bytes == 0));
}
