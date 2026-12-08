//! Review probe for WP-349: dumps both sides' units of the member-order
//! pair, with the units whose digests differ and every cause.

mod common;

#[test]
fn zz_review_349_dump_member_order_inst() {
    for slug in ["differ/_/zz-review-349-owner-member-order-inst", "differ/_/dependent-using-owner-moved"] {
        let dir = common::manifest().join(format!("tests/{slug}"));
        let a = common::digest_side(&dir, common::Side::A).unwrap();
        let b = common::digest_side(&dir, common::Side::B).unwrap();
        eprintln!("== {slug}: errors A {} B {}; tu equal {}", a.errors, b.errors, a.output.digests.tu == b.output.digests.tu);
        for (side, d) in [("A", &a), ("B", &b)] {
            for (k, us) in &d.units {
                for u in us {
                    let other = if side == "A" { &b } else { &a };
                    let same = other.units.get(k).is_some_and(|o| o.iter().any(|x| x.digest == u.digest));
                    eprintln!("{side} {:?} {} same={same} cause={:?}", u.class, u.name, u.cause);
                }
            }
            eprintln!("{side} causes {:?}", d.output.causes);
        }
    }
}
