//! Recheck the exact published overlay with an independent pre-image.
use super::wp438_judge::run_with_options;
use super::*;

/// The exit code and the report of `slip verify` on the published overlay.
pub(super) fn verify_report(root: &Path, summary: &Value, declared: &str) -> (i32, Value) {
    let src = root.join("src");
    let store = root.join("verify-store");
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", src.join("compile_commands.json")),
        ("--store", store.clone()),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, stdout, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{stdout}\n{err}");
    let plan = stdout.lines().find_map(|l| l.strip_prefix("plan ")).unwrap();
    let overlay = get_str(summary, "overlay").unwrap();
    wp343_publish_overlay(&root.join("store"), &store, &Digest::from_hex(overlay).unwrap());
    let report = root.join("verify.json");
    let mut args = os(&["verify", "--round", "1", "-j", "1", "--plan", plan, "--overlay", overlay]);
    for (flag, path) in
        [("--store", store), ("--declared", root.join(declared)), ("--report", report.clone())]
    {
        args.extend([flag.into(), path.into()]);
    }
    let (code, stdout, err) = run_slip_env(&args, None);
    let raw = fs::read(report).unwrap_or_else(|e| panic!("{e}: {stdout}\n{err}"));
    (code, json::parse(&raw).unwrap())
}

pub(super) fn verify(root: &Path, summary: &Value, count: u64) {
    let (code, doc) = verify_report(root, summary, "declared");
    assert_eq!(code, 0, "{doc:?}");
    assert_eq!(get_str(&doc, "verdict"), Some("verified"));
    assert_eq!(get_u64(doc.get("observers").unwrap(), "verified"), Some(1));
    assert_eq!(get_u64(doc.get("findings").unwrap(), "total"), Some(0));
    let rows = doc.get("exemptions").unwrap().as_array().unwrap();
    let used = rows
        .iter()
        .filter(|v| get_str(v, "list") == Some("created") && get_u64(v, "observers") == Some(1));
    assert_eq!(used.count() as u64, count);
    assert!(doc.get("agreement").unwrap().get("stale").unwrap().as_array().unwrap().is_empty());
}

#[test]
fn wp512_ordinary_driver_keeps_the_callee_without_an_import() {
    let root = test_root("wp512-ordinary-driver");
    let source = "namespace legacy { inline int f(int x) {return x;} }
namespace legacy { template<class T> inline int call(T x) { return f(x); } }
namespace legacy { int unrelated() { return 3; } }
int main() { return legacy::call(3) - legacy::unrelated(); }
";
    let opts = root.join("declared");
    let summary = run_with_options(
        &root,
        "4",
        source,
        "stay legacy::call\n",
        &[],
        &["--declared", opts.to_str().unwrap()],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("using ") && !patch.contains("+namespace acme { inline int f("));
    verify(&root, &summary, 0);
}

// The final withdrawal succeeds. The preceding trial must still carry
// a non-waived reader finding for the call that selected a new overload.
pub(super) fn rejected_call(root: &Path, summary: &Value, trial: &Value) {
    use slip_model::verdict::{FindingKind, VerdictKind};
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let plan = Digest::from_hex(get_str(summary, "plan").unwrap()).unwrap();
    let observer = Digest::from_hex(get_str(unit(summary, "/m.cpp"), "observer").unwrap()).unwrap();
    let round = get_u64(trial, "verify_round").unwrap();
    let bytes = store.read_shard(&plan, Phase::Verify, round, &observer).unwrap().unwrap();
    let shard = slip_model::Shard::from_bytes(&bytes).unwrap();
    let verdict = shard.verdict.unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch);
    assert!(shard.by_outcome.is_none());
    assert!(verdict.findings.iter().any(|f| {
        matches!(f.kind, FindingKind::Changed | FindingKind::DerivedChanged)
            && f.name.contains("legacy::call")
    }));
}
