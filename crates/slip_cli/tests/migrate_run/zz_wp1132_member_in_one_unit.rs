//! Probe: a member reading that only one of the two units has.
use super::*;

#[test]
fn zz_wp1132_a_member_reading_in_one_unit_only_is_published() {
    run("zz-member-in-one-unit", 5).published(1).prints("1 1 7\n");
}
