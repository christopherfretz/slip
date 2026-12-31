//! Review probe (WP-1050): a place is held once and the verdicts of the readers
//! that refuse it name it.

use std::sync::Arc;

use super::*;

#[test]
fn zz_wp1050_the_verdicts_of_two_readers_name_one_place() {
    let mut report = report(false, false);
    add_parse(&mut report, 0, verified(2));
    add_parse(&mut report, 1, unparsed_shard(1, Status::Diagnosed, "invalid declarator"));
    let sites = [site(&[(1, SiteAnswer::Refuted), (2, SiteAnswer::Confirmed)])];
    let judged = report.migration_verdicts(input(&sites)).unwrap();
    let places: Vec<_> =
        judged.observers.iter().map(|row| row.sites.get(&sites[0].location).unwrap()).collect();
    assert_eq!(places.len(), 2);
    assert!(Arc::ptr_eq(places[0], places[1]), "each reader holds its own copy of the place");
}
