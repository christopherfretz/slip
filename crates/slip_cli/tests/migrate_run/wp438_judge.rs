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

#[test]
fn wp438_refolds_the_guarded_pair_named_by_an_ambiguity_note() {
    let root = test_root("wp438-guarded-pair");
    let summary = run_with_options(&root, "2", PAIR_SOURCE, "", PAIR_FILES, &["--max-rounds", "1"]);
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    let [trial, recheck] = rounds else {
        panic!("expected one fallback and one recheck: {summary:?}")
    };
    assert_eq!(get_str(trial, "stop_reason"), Some("continue"), "{trial:?}");
    assert_eq!(get_u64(trial, "fallback_added"), Some(1), "{trial:?}");
    assert_eq!(get_u64(trial, "pins_added"), Some(0), "{trial:?}");
    assert_eq!(get_u64(recheck, "fallback_total"), Some(1), "{recheck:?}");
    assert_eq!(get_u64(recheck, "fallback_added"), Some(0), "{recheck:?}");
    assert_eq!(get_u64(&summary, "m4.rq.judge.pair_fallback"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&summary, "m4.rq.judge.pair_pins"), Some(0), "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.judge.blinded"), 1, "{summary:?}");
    assert!(count(&summary, "m4.rq.judge.passes") >= 2, "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("using namespace ::acme;"), "{patch}");
    assert!(!patch.contains("using namespace ::acme::yaml;"), "{patch}");
    wp343_compile_image(
        "wp438-guarded-pair",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "late.cpp"],
        &patch,
    );
}

#[test]
fn wp438_pins_the_guarded_pair_when_its_refold_still_does_not_parse() {
    let root = test_root("wp438-pair-recheck-fails");
    let source = pair_with_failed_recheck();
    let summary = run_with_options(&root, "2", &source, "", PAIR_FILES, &["--max-pins", "0"]);
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    let [trial, recheck] = rounds else {
        panic!("expected one fallback and one recheck: {summary:?}")
    };
    assert_eq!(get_u64(trial, "m4.rq.judge.pair_fallback"), Some(1), "{trial:?}");
    assert_eq!(get_u64(recheck, "m4.rq.judge.passes"), Some(1), "{recheck:?}");
    let passes = get_field(recheck, "judge_passes").unwrap().as_array().unwrap();
    let [pass] = passes else { panic!("expected one fresh parse: {recheck:?}") };
    let verify_round = get_u64(pass, "verify_round").unwrap();
    let units = get_field(&summary, "units").unwrap().as_array().unwrap();
    let main =
        units.iter().find(|unit| get_str(unit, "main_path").unwrap().ends_with("/m.cpp")).unwrap();
    let observer = Digest::from_hex(get_str(main, "observer").unwrap()).unwrap();
    let plan = Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let post = store.read_shard(&plan, Phase::Verify, verify_round, &observer).unwrap().unwrap();
    let shard = slip_model::Shard::from_bytes(&post).unwrap();
    assert_eq!(shard.outcome.status, slip_model::Status::Diagnosed);
    assert!(shard.outcome.errors > 0);
    assert_eq!(get_u64(recheck, "judge_unattributed"), Some(1), "{recheck:?}");
    assert!(get_u64(recheck, "m4.rq.judge.pair_pins").unwrap() > 0, "{recheck:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("max_pins"), "{summary:?}");
    assert!(get_str(&summary, "overlay").is_none(), "{summary:?}");
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn wp438_default_limits_keep_an_unchecked_pair_out_of_the_final_patch() {
    let root = test_root("wp438-default-limits-pair-patch");
    let summary = run(&root, "2", &pair_with_failed_recheck(), "", PAIR_FILES);
    // WP-453 checks the remaining candidate after the guarded pair pins
    // `late_mover()`. The deliberately failing assertion in m.cpp freezes only
    // m.cpp via S8, leaving zero edits and a clean `partial` / `refusal_free` stop.
    let held = fs::read_to_string(root.join("store/stay-explain.3")).unwrap();
    assert!(held.contains("S6\tpin\tlegacy::yaml::late_mover()\t"), "{held}");
    let reason = fs::read_to_string(root.join("store/abi-explain.3")).unwrap();
    assert!(reason.contains("post-image ABI parse failed"), "{reason}");
    assert_eq!(get_str(&summary, "plan_state"), Some("partial"), "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(get_str(&summary, "overlay").is_none(), "{summary:?}");
    assert!(strs(&summary, "changed_files").is_empty(), "{summary:?}");
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    let frozen = get_field(&summary, "frozen_observers").unwrap().as_array().unwrap();
    assert_eq!(frozen.len(), 1, "{summary:?}");
    assert_eq!(get_u64(&summary, "m4.rq.judge.pair_fallback"), Some(1), "{summary:?}");
    assert!(count(&summary, "m4.rq.judge.pair_pins") > 0, "{summary:?}");
}

#[test]
fn wp438_pending_pair_requires_every_reader_to_reparse_before_publication() {
    let root = test_root("wp438-unparsed-pair-reader");
    // The fallback removes yaml's ambiguity. The moved function still fails
    // its assertion, so the recheck cannot name a second guarded pair to repair.
    let source = r#"#include "dep/yaml.h"
namespace legacy {
struct Moved {};
void scope() { static_assert(__PRETTY_FUNCTION__[5] == 'l'); }
}
using namespace legacy;
using namespace yaml;
Moved *moved;
Node *old;
void yaml::retained() {}
"#;
    // Keep the spelling offer in a healthy reader so it is confirmed on the
    // recheck, even though the reader of the pending pair is still diagnosed.
    let other = r"namespace legacy::yaml { int late_mover() { return 7; } }
namespace legacy {
template<class T> int pick(T t) { return int(t); }
}
template<class T> int call(T t) { return legacy::pick(t); }
int use_pick() { return call(42); }
";
    let summary = run_with_options(
        &root,
        "2",
        source,
        "",
        &[PAIR_FILES[0], ("late.cpp", other)],
        &["--max-pins", "0"],
    );
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    let [trial, recheck] = rounds else {
        panic!("expected one fallback and one recheck: {summary:?}")
    };
    assert_eq!(get_u64(trial, "m4.rq.judge.pair_fallback"), Some(1), "{trial:?}");
    let passes = get_field(recheck, "judge_passes").unwrap().as_array().unwrap();
    let [pass] = passes else { panic!("expected one fresh parse: {recheck:?}") };
    assert_eq!(get_field(pass, "preview"), Some(&Value::Bool(false)), "{pass:?}");
    assert_eq!(get_u64(pass, "m4.rq.cert.post"), Some(1), "{pass:?}");
    for counter in ["m4.rq.judge.refuted", "m4.rq.judge.unobserved", "m4.rq.judge.blinded"] {
        assert_eq!(get_u64(pass, counter), Some(0), "{pass:?}");
    }

    let units = get_field(&summary, "units").unwrap().as_array().unwrap();
    let reader =
        units.iter().find(|unit| get_str(unit, "main_path").unwrap().ends_with("/m.cpp")).unwrap();
    let observer = Digest::from_hex(get_str(reader, "observer").unwrap()).unwrap();
    let plan = Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let round = get_u64(pass, "verify_round").unwrap();
    let post = store.read_shard(&plan, Phase::Verify, round, &observer).unwrap().unwrap();
    let shard = slip_model::Shard::from_bytes(&post).unwrap();
    assert_eq!(shard.outcome.status, slip_model::Status::Diagnosed);
    assert_eq!(shard.outcome.errors, 1);
    assert!(shard.outcome.message.contains("static assertion failed"), "{:?}", shard.outcome);

    assert!(
        get_str(&summary, "overlay").is_none(),
        "an unparsed reader of the pending pair must prevent publication: {summary:?}"
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("max_pins"), "{summary:?}");
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn wp438_pins_the_guarded_pair_when_its_recheck_does_not_fit() {
    let root = test_root("wp438-pair-budget");
    let summary = run(&root, "1", PAIR_SOURCE, "", PAIR_FILES);
    assert_eq!(count(&summary, "fallback_added"), 0, "{summary:?}");
    assert!(count(&summary, "m4.rq.judge.pair_pins") > 0, "{summary:?}");
    assert!(count(&summary, "pins_added") > 0, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.judge.passes"), 1, "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("using namespace ::acme;"), "{patch}");
    assert!(!patch.contains("using namespace ::acme::yaml;"), "{patch}");
    wp343_compile_image(
        "wp438-pair-budget",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "late.cpp"],
        &patch,
    );
}

#[test]
fn wp438_leaves_the_pair_image_unapplied_if_its_pins_exceed_the_limit() {
    let root = test_root("wp438-pair-pin-limit");
    let summary = run_with_options(&root, "1", PAIR_SOURCE, "", PAIR_FILES, &["--max-pins", "0"]);
    assert!(count(&summary, "m4.rq.judge.pair_pins") > 0, "{summary:?}");
    assert_eq!(count(&summary, "pins_added"), 0, "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("max_pins"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("incomplete"), "{summary:?}");
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    assert!(get_str(&summary, "overlay").is_none(), "{summary:?}");
}

#[test]
fn wp438_pins_a_blinded_refusal_when_the_judge_stops() {
    // The old candidate's macro caret and spelling are different physical
    // points. The remaining note alone cannot prove what to roll back.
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
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    let blinded = rounds
        .iter()
        .find(|round| get_u64(round, "m4.rq.judge.blinded") == Some(1))
        .unwrap_or_else(|| panic!("expected a blinded site: {summary:?}"));
    assert_eq!(get_u64(blinded, "m4.rq.judge.refuted"), Some(0), "{blinded:?}");
    assert_eq!(get_u64(blinded, "m4.rq.judge.unobserved"), Some(0), "{blinded:?}");
    assert_eq!(get_u64(blinded, "judge_unattributed"), Some(1), "{blinded:?}");
    assert_eq!(get_u64(blinded, "pins_added"), Some(1), "{blinded:?}");
    assert_eq!(count(&summary, "fallback_added"), 0, "{summary:?}");
    // The judge still pins pick. ABI replay cannot certify the remaining
    // ambiguous post-image and contains the broken observer via S8 freeze
    // rather than halting the run with pin_none (WP-453).
    let held = fs::read_to_string(root.join("store/stay-explain.2")).unwrap();
    assert!(held.contains("S6\tpin\tlegacy::pick\t"), "{held}");
    let reason = fs::read_to_string(root.join("store/abi-explain.2")).unwrap();
    assert!(reason.contains("post-image ABI parse failed"), "{reason}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_ne!(get_str(&summary, "stop_reason"), Some("pin_none"));
    let changed = strs(&summary, "changed_files");
    assert!(
        !changed.iter().any(|p| p.ends_with("/m.cpp")),
        "broken m.cpp must not be edited in the published overlay: {changed:?}"
    );
    assert!(
        changed.iter().any(|p| p.ends_with("/late.cpp")),
        "unrelated late.cpp must still migrate: {changed:?}"
    );
    let frozen = get_field(&summary, "frozen_observers").unwrap().as_array().unwrap();
    assert_eq!(frozen.len(), 1, "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("m.cpp"), "broken m.cpp must not appear in final.patch:\n{patch}");
    assert!(patch.contains("late.cpp"), "late.cpp should migrate in final.patch:\n{patch}");
}

/// WP-453: even when an observer's post-image ABI parse fails in the LAST
/// configured round (`--max-rounds 2`), freezing that observer grants its
/// refold round so it freezes only itself and every healthy unit still
/// publishes instead of stopping `map_incomplete` with zero changed files.
#[test]
fn wp438_last_round_abi_parse_failure_freezes_broken_unit_and_publishes_rest() {
    let root = test_root("wp438-last-round-abi-freeze");
    let summary = run_with_options(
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
        &["--max-rounds", "2"],
    );
    let reason = fs::read_to_string(root.join("store/abi-explain.2")).unwrap();
    assert!(reason.contains("post-image ABI parse failed"), "{reason}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("partial"), "{summary:?}");
    let changed = strs(&summary, "changed_files");
    assert!(
        !changed.iter().any(|p| p.ends_with("/m.cpp")),
        "broken m.cpp must stay frozen and unedited: {changed:?}"
    );
    assert!(
        changed.iter().any(|p| p.ends_with("/late.cpp")),
        "healthy late.cpp must still publish even when m.cpp froze in the last round: {changed:?}"
    );
    let frozen = get_field(&summary, "frozen_observers").unwrap().as_array().unwrap();
    assert_eq!(frozen.len(), 1, "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("m.cpp"), "{patch}");
    assert!(patch.contains("late.cpp"), "{patch}");
}
