//! Review probe: a Rule S (declared_site) tier row as verify writes it.
//! A Rule S site is a `derived_changed` finding: it counts in `findings`
//! but not in the row's `indeterminate`, so the harness sees it as a
//! direct finding with no nomination pair.
use super::*;

fn declared_site(report: &mut Value, sites: i128) {
    let Value::Array(tier) = edit_field(report, "verified_by_outcome") else { unreachable!() };
    *edit_field(&mut tier[0], "waived") = Value::Array(vec![object(&[
        ("cause", Value::Str("declared_site".into())),
        ("kind", Value::Str("d.h:2:3".into())),
        ("keys", Value::Int(sites)),
    ])]);
}

#[test]
fn zz_wp492r5_rule_s_tier_row_is_not_classified() {
    let a = summary_unit("a");
    // Control: one derived_indeterminate key only is accepted.
    assert!(parse_fixture_verdicts(&nomination_report(1, 1), &[&a]).is_some());
    // Rule S alone: 1 indeterminate + 2 accepted derived_changed sites.
    let mut report = nomination_report(3, 1);
    declared_site(&mut report, 2);
    assert!(parse_fixture_verdicts(&report, &[&a]).is_none());
    // Rule S and one cleared pair in the same observer (run.rs accepts it).
    let mut report = nomination_report(5, 1);
    add_pair(&mut report, vec![directive(1, 2, 3)]);
    declared_site(&mut report, 2);
    assert!(parse_fixture_verdicts(&report, &[&a]).is_none());
}
