//! Review probe (zz): the lost-reach report of keyless functions.

use super::*;

/// Two keyless (`pinned`) functions in one file lose their reach: `g(B)` (row at 5) and
/// `h(B, C)` (row at 81). "One entry per function and type" should give three entries;
/// the report's dedup keys on `(function, from)`, and every keyless function is the same
/// `UnitRef::Pinned`, so `h`'s reach from `B` has no entry.
#[test]
fn zz_wp407_two_keyless_functions_each_listed() {
    let (k_b, k_c) = (d(1), d(2));
    let ents = [(k_b, "legacy::B"), (k_c, "legacy::C")];
    let row = |site: u64, bringers: Vec<UnitRef>| HoldRow {
        class: HoldClass::HReach,
        site,
        holder: None,
        routes: vec![adl_route(UnitRef::Pinned, bringers)],
    };
    let out = fold_holds(
        b"/src/f.h",
        &ents,
        vec![],
        vec![
            row(5, vec![UnitRef::Keyed(k_b)]),
            row(81, vec![UnitRef::Keyed(k_b), UnitRef::Keyed(k_c)]),
        ],
        "",
    );
    let lost: Vec<_> = out
        .adl_reach_lost
        .iter()
        .map(|r| (r.function, r.function_name.clone(), r.from, r.site))
        .collect();
    eprintln!("zz407 keyless: {lost:?}");
    assert_eq!(
        lost.iter().map(|l| (l.2, l.3)).collect::<Vec<_>>(),
        vec![(k_b, 5), (k_b, 81), (k_c, 81)],
        "{lost:?}"
    );
}
