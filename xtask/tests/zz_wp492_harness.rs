//! Review probe: an observer verify accepts by outcome through a cleared
//! dropped-nomination pair has 2 direct findings (removed + added) beside
//! its indeterminate ones. The corpus harness must still count it as
//! `verified_by_outcome` and keep reading the rest of the report.

use super::*;

#[test]
fn zz_wp492_tier_row_with_a_cleared_pair_is_counted_by_the_harness() {
    let fx = MigrateFixture::new(false);
    list_by_outcome(&fx, &["verify_rejected_tu.cpp"]);
    // The pair adds two direct findings to the row (as the real slice's
    // Signals.cpp row: findings 411, indeterminate 409).
    let path = fx.stage.join("verify-report.json");
    let mut report = read_json(&path);
    let Value::Array(rows) = edit_field(&mut report, "not_verified") else { unreachable!() };
    for row in rows.iter_mut() {
        let main = get_field(row, "main").and_then(Value::as_str).unwrap_or("").to_owned();
        if main.ends_with("verify_rejected_tu.cpp") {
            *edit_field(row, "findings") = Value::Int(4);
        }
    }
    write_json(&path, &report);
    let mut out = Vec::new();
    let ok = migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap();
    let transcript = String::from_utf8_lossy(&out);
    assert!(ok, "{transcript}");
    let res = fixture_result(&fx);
    let row = row_named(&res, "main", "verify_rejected_tu.cpp");
    let totals = get_field(&res, "totals").unwrap();
    assert_eq!(
        get_field(row, "outcome").and_then(Value::as_str),
        Some("verified_by_outcome"),
        "{transcript}"
    );
    assert_eq!(get_u64(totals, "verified"), Some(1), "{transcript}");
}
