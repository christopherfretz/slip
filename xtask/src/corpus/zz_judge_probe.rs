//! Review probes for the build/link/test judge (target run).

use super::*;
use crate::corpus::support_tests::BuildFailure;

fn failure(target: &str, is_link: bool) -> (BuildFailure, Option<String>) {
    (
        BuildFailure {
            target: target.to_owned(),
            first_error: Some("error".to_owned()),
            is_link,
            undefined_symbols: if is_link { vec!["acme::f()".to_owned()] } else { Vec::new() },
        },
        None,
    )
}

/// A run that built nothing (the migration changed nothing, or the
/// baseline was not clean) must not report `build=fail` with no error:
/// nothing failed to build.
#[test]
fn zz_judge_nothing_built_is_not_a_build_failure() {
    let v = JudgeVerdict::from_builds(
        &[],
        JudgeTestCounts { clean: true, ..JudgeTestCounts::default() },
        Some(95.0),
        0,
    );
    let j = v.json();
    let build = j.get("build").and_then(Value::as_str).unwrap();
    assert!(
        build != "fail" || !v.build_errors.is_empty(),
        "build=fail with no build error when nothing was built: {v:?}"
    );
}

/// `met` reads `movers`/`stayers` from the migration's result file
/// (`bench/results/targets/<t>.json`). That file, as `corpus migrate`
/// writes it, carries `moved_pct` and per-round `movers`/`stayers`, but no
/// top-level `movers`/`stayers` (those go to the history point only). A
/// 95% run must give a moved % to `is_met`.
#[test]
fn zz_judge_moved_pct_reads_the_result_files_shape() {
    let doc = json::parse(
        br#"{"target":"t","status":"ok","moved_pct":95.0,
             "rounds":[{"movers":95,"stayers":5}],"totals":{"total":1}}"#,
    )
    .unwrap();
    assert_eq!(moved_owned_pct_of(&doc), Some(95.0), "met can never be true");
}

/// A build whose only failures are link steps reports build=ok link=fail.
#[test]
fn zz_judge_link_only_failure_is_build_ok_link_fail() {
    let b = Built { ok: false, failures: vec![failure("bin/app", true)], ..Built::default() };
    let v = JudgeVerdict::from_builds(
        &[("app".to_owned(), &b)],
        JudgeTestCounts { clean: true, ..JudgeTestCounts::default() },
        Some(95.0),
        0,
    );
    assert!(v.build_ok && !v.link_ok && !v.met, "{v:?}");
    assert_eq!(v.undefined_symbols, vec!["acme::f()".to_owned()]);
    let c = Built {
        ok: false,
        failures: vec![failure("lib/x.o", false), failure("bin/app", true)],
        ..Built::default()
    };
    let v = JudgeVerdict::from_builds(
        &[("app".to_owned(), &c)],
        JudgeTestCounts { clean: true, ..JudgeTestCounts::default() },
        Some(95.0),
        0,
    );
    assert!(!v.build_ok && !v.link_ok && !v.met, "{v:?}");
}

/// Two matched targets where one links the other: only the top one is built.
#[test]
fn zz_judge_slice_closures_drops_a_subsumed_target() {
    let t = |name: &str, deps: &[&str], src: &[&str]| TargetInfo {
        name: name.to_owned(),
        dependencies: deps.iter().map(|s| (*s).to_owned()).collect(),
        compiled: src.iter().map(|s| (*s).to_owned()).collect(),
        artifacts: vec![format!("lib/lib{name}.a")],
    };
    let model: BTreeMap<String, TargetInfo> = [
        ("sup#".to_owned(), t("LLVMSupport", &["dem#"], &["lib/Support/A.cpp"])),
        ("dem#".to_owned(), t("LLVMDemangle", &[], &["lib/Support/B.cpp"])),
    ]
    .into();
    let src = Path::new("/w/src");
    let selected: BTreeSet<String> =
        ["lib/Support/A.cpp", "lib/Support/B.cpp"].iter().map(|s| (*s).to_owned()).collect();
    let slice = closure::slice_closures(&model, src, src, &selected).unwrap();
    let names: Vec<&str> = slice.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["LLVMSupport"]);
}
