use super::*;

// Probe: only the message text of one unattributed diagnostic differs
// (same reader, same coordinates, same count). This asserts what the head
// DOES today: the reworded row counts as a new unattributed refutation and
// sends the trial to isolation, so the element is not accepted.
#[test]
fn zz_reworded_unattributed_diagnostic_is_treated_as_new() {
    let (mut run, _) = pairs(1, false);
    let pending = std::mem::take(&mut run.p.trace.ledger.audit.pending);
    assert!(!run.judge_rows(&[THIRD], None, &["earlier"]).1);
    run.p.trace.ledger.audit.pending = pending;
    let (pass, more) = run.judge_rows(&[THIRD], None, &["reworded"]);
    assert!(more);
    assert!(pass.isolation.is_some());
    assert_eq!(run.elements()[0].state, "unattributed");
}
