//! Review probe (WP-1050): a copy of a ladder shares its rungs and subjects.

use super::*;

#[test]
fn zz_wp1050_a_copy_of_a_ladder_shares_its_rungs_and_subjects() {
    let ladder = Ladder {
        rungs: Arc::default(),
        proposed: 0,
        chosen_late: 0,
        subjects: Arc::default(),
        reasons: BTreeSet::new(),
        unit: None,
        current: 0,
    };
    let copy = ladder.clone();
    assert!(Arc::ptr_eq(&ladder.rungs, &copy.rungs), "the rungs were copied");
    assert!(Arc::ptr_eq(&ladder.subjects, &copy.subjects), "the subjects were copied");
}
