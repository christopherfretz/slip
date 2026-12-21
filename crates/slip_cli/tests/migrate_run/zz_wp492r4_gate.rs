//! Review probe (WP-492 round 4). The strict-rollback twins with the
//! skipped include stop on an ownership refutation of a group that no
//! edit touches: a.cpp is withdrawn, so a.cpp, own.h and the read-only
//! dep/observe.h are unchanged in the checked image. WP-477 carries an
//! unchanged group; here it is refuted and nothing is carried.
use super::*;

#[test]
fn zz_wp492r4_withdrawn_reader_unchanged_group_is_refuted_not_carried() {
    let root = test_root("zz-wp492r4-pending");
    let summary = strict_run(
        &root,
        &pending(),
        "0",
        wp438_judge::SOURCE,
        "using namespace yaml;\n",
        Q,
        &["--max-rounds", "20"],
    );
    let refutations = summary.get("refutations").unwrap().as_array().unwrap();
    eprintln!("refutations: {refutations:?}");
    assert_eq!(refutations.len(), 1);
    let row = &refutations[0];
    assert_eq!(get_str(row, "cause"), Some("ownership_pending"));
    assert_eq!(row.get("pin"), Some(&Value::Null));
    let place = row.get("place").unwrap();
    assert!(get_str(place, "file").unwrap().ends_with("/dep/observe.h"));
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    let a = frozen.iter().find(|r| get_str(r, "main_path").unwrap().ends_with("/a.cpp")).unwrap();
    // The refuted observer is the withdrawn reader itself.
    assert_eq!(get_str(row, "observer"), get_str(a, "observer"));
    assert_eq!(get_u64(&summary, "carried_pending_count"), Some(0));
    assert_eq!(get_str(&summary, "stop_reason"), Some("unattributed_ownership"));
}

/// The same reader on the ordinary gate: the run publishes, and the
/// skipped group is not listed as carried either.
#[test]
fn zz_wp492r4_ordinary_gate_lists_no_carried_row() {
    let (_, summary) = run(
        "zz-wp492r4-ordinary",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            ("a.cpp", &pending()),
            ("dep/observe.h", SKIPPED),
            ("b.cpp", B),
        ],
        &["a.cpp", "b.cpp"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(summary.get("refutations").unwrap().as_array().unwrap().is_empty());
    assert_eq!(get_u64(&summary, "carried_pending_count"), Some(0));
}
