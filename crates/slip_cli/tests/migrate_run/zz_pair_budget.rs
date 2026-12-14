//! Review probe: a guarded-pair refold whose fresh parse has no judge pass left.
use super::*;

fn run(root: &Path, limit: &str, source: &str, policy: &str, additional: &[(&str, &str)]) -> Value {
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

/// `migrate.md` 11.10: "If no eligible rung or budget remains for a site
/// without a certificate, follow 11.9." With one judge pass, the pass that
/// finds the guarded-pair ambiguity leaves no budget for the fresh parse of
/// the re-folded image. Expect the run to complete (pins or the ordinary
/// refusal), not to fail with an input error.
#[test]
fn zz_pair_refold_with_no_judge_pass_left_completes() {
    let root = test_root("zz-wp438-pair-budget-1");
    let summary = run(&root, "1", PAIR_SOURCE, "", PAIR_FILES);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
}

/// Same fixture with two passes: the fresh parse fits in the budget.
#[test]
fn zz_pair_refold_with_two_judge_passes_completes() {
    let root = test_root("zz-wp438-pair-budget-2");
    let summary = run(&root, "2", PAIR_SOURCE, "", PAIR_FILES);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
}

/// The PR's own guarded-pair fixture ran with --judge-rounds 4 (the default)
/// before this round; head changed it to 2. Check the default budget still
/// takes the clean fallback path (pair_fallback 1, pair_pins 0).
#[test]
fn zz_pair_refold_with_the_default_four_passes_takes_the_fallback() {
    for limit in ["3", "4"] {
        let root = test_root(&format!("zz-wp438-pair-budget-{limit}"));
        let summary = run(&root, limit, PAIR_SOURCE, "", PAIR_FILES);
        eprintln!("limit {limit}: {summary:?}");
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{limit} {summary:?}");
        assert_eq!(get_u64(&summary, "m4.rq.judge.pair_fallback"), Some(1), "{limit} {summary:?}");
        assert_eq!(get_u64(&summary, "m4.rq.judge.pair_pins"), Some(0), "{limit} {summary:?}");
        assert_eq!(count(&summary, "fallback_added"), 1, "{limit} {summary:?}");
    }
}
fn count(summary: &Value, name: &str) -> u64 {
    get_field(summary, "rounds")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .filter_map(|round| get_u64(round, name))
        .sum()
}
