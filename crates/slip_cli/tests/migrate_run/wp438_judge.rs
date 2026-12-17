use super::*;

const SOURCE: &str = r#"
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
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &units);
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--judge-rounds",
        limit,
    ]);
    args.extend(os(options));
    let summary = root.join("summary.json");
    let policy_file = root.join("policy");
    fs::write(&policy_file, policy).unwrap();
    for (flag, path) in [
        ("--policy", policy_file),
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", dep),
        ("--store", root.join("store")),
        ("--summary", summary.clone()),
        ("--relative-to", src),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    json::parse(&fs::read(summary).unwrap()).unwrap()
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

/// The moved `scope()` fails its assertion in the post-image, so m.cpp
/// breaks itself. Nothing in the plan can attribute the failure.
const SELF_BREAKING: &str =
    "namespace legacy { void scope() { static_assert(__PRETTY_FUNCTION__[5] == 'l'); } }\n";

/// A healthy unit with a mover of its own.
const HEALTHY: (&str, &str) = (
    "late.cpp",
    "namespace legacy { int late_mover() { return 7; } }\nint use_late() { return legacy::late_mover(); }\n",
);

fn assert_frozen_m_cpp_and_published_late(root: &Path, summary: &Value) {
    assert_ne!(get_str(summary, "stop_reason"), Some("pin_none"), "{summary:?}");
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(summary, "plan_state"), Some("partial"), "{summary:?}");
    let m = unit(summary, "/m.cpp");
    assert_eq!(get_field(m, "frozen"), Some(&Value::Bool(true)), "{summary:?}");
    assert_eq!(get_field(m, "edited"), Some(&Value::Bool(false)), "{summary:?}");
    let changed = strs(summary, "changed_files");
    assert!(!changed.iter().any(|p| p.ends_with("/m.cpp")), "{changed:?}");
    assert!(changed.iter().any(|p| p.ends_with("/late.cpp")), "{changed:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("m.cpp"), "{patch}");
    assert!(patch.contains("namespace acme"), "{patch}");
}

/// WP-453: even when an observer's post-image ABI parse fails in the LAST
/// configured round (`--max-rounds 1`), freezing that observer grants its
/// refold round so it freezes only itself and every healthy unit still
/// publishes instead of stopping `map_incomplete` with zero changed files.
#[test]
fn wp438_last_round_abi_parse_failure_freezes_broken_unit_and_publishes_rest() {
    let root = test_root("wp438-last-round-abi-freeze");
    let summary =
        run_with_options(&root, "4", SELF_BREAKING, "", &[HEALTHY], &["--max-rounds", "1"]);
    let reason = fs::read_to_string(root.join("store/abi-explain.1")).unwrap();
    assert!(reason.contains("post-image ABI parse failed"), "{reason}");
    assert_frozen_m_cpp_and_published_late(&root, &summary);
    let frozen = get_field(&summary, "frozen_observers").unwrap().as_array().unwrap();
    assert_eq!(frozen.len(), 1, "{summary:?}");
}

/// WP-453 F5. m.cpp breaks itself and is frozen (S8). A healthy unit's mover
/// `Y` lives in a header that m.cpp includes but never names, so S8 does
/// not hold it. Moving `Y` makes m.cpp's unedited `Y` ambiguous through its
/// existing `using namespace acme`. The already-frozen observer cannot be
/// frozen again: its replay refusal must pin its own remaining movers
/// (`abi_linkage`) rather than return an empty pin set and stop `pin_none`.
#[test]
fn wp453_frozen_observer_broken_again_by_a_header_mover_pins_it() {
    let root = test_root("wp453-frozen-reparse-pins");
    let source = format!(
        "#include \"h.h\"\n{SELF_BREAKING}namespace acme {{ struct Z {{}}; }}\nusing namespace acme;\nstruct Y {{ int v; }};\nint main() {{ Y y{{0}}; return y.v; }}\n"
    );
    let header = ("h.h", "namespace legacy { struct Y {}; }\n");
    let user = (
        "late.cpp",
        "#include \"h.h\"\nnamespace legacy { int late_mover() { return 7; } }\nint use_late() { legacy::Y y; (void)y; return legacy::late_mover(); }\n",
    );
    let summary = run_with_options(&root, "4", &source, "", &[header, user], &[]);
    assert_ne!(get_str(&summary, "stop_reason"), Some("pin_none"), "{summary:?}");
    let store = root.join("store");
    let rounds = get_u64(&summary, "rounds_run").unwrap();
    let pinned = (1..rounds).find(|&round| {
        let pins = fs::read_to_string(store.join(format!("pins-explain.{round}"))).unwrap();
        let held = fs::read_to_string(store.join(format!("stay-explain.{}", round + 1))).unwrap();
        held.lines()
            .filter_map(|l| l.strip_prefix("S6\tpin\tlegacy::Y\t"))
            .filter_map(|rest| rest.split('\t').next())
            .any(|key| {
                pins.lines().any(|l| {
                    l.starts_with(&format!("pin\t{key}\t")) && l.ends_with("classes=abi_linkage")
                })
            })
    });
    assert!(pinned.is_some(), "legacy::Y must be pinned by abi_linkage: {summary:?}");
    assert_frozen_m_cpp_and_published_late(&root, &summary);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("acme { struct Y"), "{patch}");
}
