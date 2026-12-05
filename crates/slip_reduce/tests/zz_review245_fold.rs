//! Review 245 probe (zz): kind-7 `ord_udir` liveness and repair with a path of TWO
//! directives. Every other fold test builds a one-directive route, so `all` vs `any` over
//! `directives` (and the repair's chain over them) is untested.

use super::*;

/// `found`, the holder and D1 stay by policy; D2 (the other link of the same path)
/// moves. σ(D2) ≠ σ(holder), so the route is dead and the repair keeps D2 (S4Adl).
#[test]
fn zz_review245_ord_udir_two_directives_every_link_held() {
    let (k_h, k_d1, k_d2, k_f) = (d(1), d(2), d(3), d(4));
    let ents = [
        (k_h, "legacy::user"),
        (k_d1, "legacy::udir1"),
        (k_d2, "legacy::udir2"),
        (k_f, "legacy::op"),
    ];
    let row = HoldRow {
        class: HoldClass::HOp,
        site: 88,
        holder: Some(UnitRef::Keyed(k_h)),
        routes: vec![HoldRoute {
            found: UnitRef::Keyed(k_f),
            kind: RouteKind::OrdUdir {
                directives: vec![UnitRef::Keyed(k_d1), UnitRef::Keyed(k_d2)],
            },
        }],
    };
    let out = fold_holds(
        b"/src/ud2.h",
        &ents,
        vec![],
        vec![row.clone()],
        "stay legacy::user\nstay legacy::op\nstay legacy::udir1\n",
    );
    assert_eq!(out.stay_set.get(&k_d2), Some(&[StayReason::S4Adl][..]), "{:?} {:?}", out.notes, out.stay_set);
    // Mirror: D2 stays, D1 moves.
    let out = fold_holds(
        b"/src/ud2.h",
        &ents,
        vec![],
        vec![row],
        "stay legacy::user\nstay legacy::op\nstay legacy::udir2\n",
    );
    assert_eq!(out.stay_set.get(&k_d1), Some(&[StayReason::S4Adl][..]), "{:?}", out.notes);
}

