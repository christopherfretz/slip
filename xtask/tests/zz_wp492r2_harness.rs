//! Review probes (round 2): guards of the harness's cleared-pair check that
//! no existing test exercises. Each case must stay unclassifiable (None).
use super::*;

fn tier_row(
    findings: i64,
    indeterminate: i64,
    keys: Option<i64>,
    sites: Option<Vec<Value>>,
) -> Value {
    let a = "a";
    let row = object(&[
        ("observer", Value::Str(a.into())),
        ("state", Value::Str("mismatch".into())),
        ("message", Value::Str("nomination".into())),
        ("findings", Value::Int(findings.into())),
        ("indeterminate", Value::Int(indeterminate.into())),
    ]);
    let mut report = verify_report(&[a], 1, 0, "not_verified", false, vec![row]);
    *edit_field(edit_field(&mut report, "observers"), "verified_by_outcome") = Value::Int(1);
    let mut entry = vec![("observer", Value::Str(a.into()))];
    if let Some(k) = keys {
        entry.push(("keys", Value::Int(k.into())));
    }
    *edit_field(&mut report, "verified_by_outcome") = Value::Array(vec![object(&entry)]);
    if let Some(sites) = sites {
        add_pair(&mut report, sites);
    }
    report
}

fn parse_a(report: &Value) -> Option<BTreeMap<String, VerifyVerdict>> {
    let a = summary_unit("a");
    parse_fixture_verdicts(report, &[&a])
}

/// A mismatch with no findings at all (state from strict notes only) cannot
/// enter the tier: main required `findings > 0`, the waived arm bypasses it.
#[test]
fn zz_wp492r2_tier_row_with_zero_findings_is_not_accepted() {
    let report = tier_row(0, 0, Some(0), None);
    assert!(parse_a(&report).is_none(), "{:?}", parse_a(&report));
}

/// Two pairs that share their keys crosswise: each key must belong to one pair.
#[test]
fn zz_wp492r2_pairs_sharing_keys_crosswise_are_not_accepted() {
    let mut report = tier_row(4, 2, Some(4), Some(vec![]));
    let Value::Array(tier) = edit_field(&mut report, "verified_by_outcome") else { unreachable!() };
    let mk = |r: u8, a: u8, line: i128| {
        object(&[
            ("removed", Value::Str(Digest([r; 32]).to_string())),
            ("added", Value::Str(Digest([a; 32]).to_string())),
            ("file", Value::Str("a.cpp".into())),
            ("line", Value::Int(line)),
            ("column", Value::Int(1)),
            ("witnesses", Value::Int(0)),
        ])
    };
    *edit_field(&mut tier[0], "nominations") = Value::Array(vec![mk(1, 2, 3), mk(2, 1, 4)]);
    assert!(parse_a(&report).is_none(), "{:?}", parse_a(&report));
}

/// A tier row that lists nominations (empty) while the mismatch has no direct
/// finding and zero nomination counters.
#[test]
fn zz_wp492r2_listed_nominations_without_direct_findings_are_not_accepted() {
    let mut report = tier_row(4, 4, Some(4), Some(vec![]));
    let Value::Array(rows) = edit_field(&mut report, "not_verified") else { unreachable!() };
    *edit_field(&mut rows[0], "nominations") = Value::Int(0);
    *edit_field(&mut rows[0], "nominations_clear") = Value::Int(0);
    assert!(parse_a(&report).is_none(), "{:?}", parse_a(&report));
}
