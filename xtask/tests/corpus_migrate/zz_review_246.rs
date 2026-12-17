//! Review probes for `closure_targets` (spec/harness.md §6.6.3).

use super::*;

/// A `closure_targets` entry that fails to build on the BASELINE side makes
/// the baseline unclean: the run ends in an error with `baseline_failed`, the migrated
/// side is not compared, and nothing is cached (a later run must rebuild the
/// baseline rather than reuse a failing one as clean).
#[test]
fn zz_baseline_failing_closure_target_is_not_clean_and_not_cached() {
    let fx = target_fixture();
    set_fixture_moved_above_90(&fx);
    let extra_reg = "\n[mini-extra]\nbase = \"mini-all\"\ntests = [\"T1\"]\n\
                     closure_targets = [\"A\", \"B\"]\ntier = \"manual\"\nstate = \"planned\"\n\
                     [[mini-extra.excluded]]\nunit = \"gen.cpp\"\nwhy = \"w\"\nuntil = \"u\"\n";
    let env = tests_fixture(&fx, "--- a.cpp\n+++ a.cpp\n@@ -1 +1 @@\n-old\n+new\n", extra_reg);
    fs::write(fx.layout.src.join("a.cpp"), "old\n").unwrap();
    // The pristine corpus breaks A: the baseline's build of A fails.
    fs::write(fx.layout.src.join("break_A"), "x\n").unwrap();
    let opts = target_options(&fx, "mini-extra");

    let (r, transcript) = tests_run(&fx, &env, &opts);
    let err = format!("{r:?}");
    assert!(err.contains("the baseline did not build and run cleanly"), "{err}\n{transcript}");
    let tdoc = read_json(&xtask::corpus::target_tests::result_path(&fx.repo, "mini-extra"));
    assert_eq!(
        get_field(&tdoc, "status").and_then(Value::as_str),
        Some("baseline_failed"),
        "{transcript}"
    );
    assert!(!transcript.contains("baseline: cached as"), "{transcript}");

    // A second run with A fixed must rebuild, never reuse a cached baseline.
    fs::remove_file(fx.layout.src.join("break_A")).unwrap();
    fs::write(fx.stage.join("make-calls"), "").unwrap();
    let (r2, t2) = tests_run(&fx, &env, &opts);
    assert!(matches!(r2, Ok(true)), "{r2:?}\n{t2}");
    assert!(!t2.contains("baseline: reused"), "{t2}");
}

/// §6.6.3: the cache key covers `closure_targets` (spec: "any
/// `closure_targets` in order"), so a baseline built for one set of extra
/// targets is never looked up for another.
#[test]
fn zz_cache_key_covers_closure_targets() {
    use xtask::corpus::target_tests::cache_key_with_closure_targets as key;
    let names = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let k = |extra: &[&str]| {
        key("llvm", "commit a", "kiln-a", &[], "clang 19", &names(&["T"]), &names(extra))
    };
    let (none, a, ab, ba) = (k(&[]), k(&["A"]), k(&["A", "B"]), k(&["B", "A"]));
    for (x, y) in [(&none, &a), (&a, &ab), (&ab, &ba), (&none, &ab)] {
        assert_ne!(x.text, y.text);
        assert_ne!(x.dir, y.dir);
    }
}

/// §6.6.3: a cached entry whose `closure_targets.json` names other targets
/// than the run's is not read back as the run's baseline.
#[test]
fn zz_cache_lookup_refuses_other_closure_targets() {
    use xtask::corpus::target_tests::{
        BaselineExtra, ExtraClosure, cache_key_with_closure_targets, cache_lookup_with_extras,
        cache_store_with_extras,
    };
    let root = std::env::temp_dir().join(format!("zz-review-246-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let names = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let key = cache_key_with_closure_targets(
        "llvm",
        "commit a",
        "kiln-a",
        &[],
        "clang 19",
        &[],
        &names(&["A"]),
    );
    let extra = BaselineExtra {
        closure: ExtraClosure {
            name: "A".to_owned(),
            targets: names(&["A"]),
            units: std::collections::BTreeSet::from(["a.cpp".to_owned()]),
        },
        record: Value::Null,
    };
    cache_store_with_extras(&root, &key, &[], &[extra]).unwrap();
    let got = cache_lookup_with_extras(&root, &key, &[], &names(&["A", "B"]));
    assert!(!matches!(got, Ok(Some(_))), "a cache of [A] must not serve a run of [A, B]: {got:?}");
    let _ = fs::remove_dir_all(&root);
}
