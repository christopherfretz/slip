//! Review probe: a key declared in two unwritten openings (a forward
//! declaration and its definition) is held at the first recorded root.
use super::*;
use slip_reduce::fold::DeclarationRoot;

#[test]
fn zz_key_in_two_unwritten_roots_cites_the_first_root() {
    let json = slip_model::json::parse(include_bytes!(
        "../../../../../slip_model/tests/golden/editset.json"
    ))
    .unwrap();
    let mut set = EditSet::from_json(&json).unwrap();
    set.edits.clear();
    set.insertions.edits.clear();
    let root = |lo: u64| DeclarationRoot {
        open: lo,
        sites: BTreeSet::from([(lo + 10, lo + 16)]),
        units: BTreeSet::from([OTHER]),
    };
    let mut table = Physical::default();
    table.roots.insert(FILE.to_vec(), vec![root(0), root(100)]);
    let unchanged = Projection::unchanged_declarations(&table, &set);
    assert_eq!(unchanged[&OTHER], site(FILE, 10, 16));
    let mut p = Projection::default();
    let held = p.base_only(&BTreeSet::from([OTHER]), &unchanged);
    assert_eq!(held[&OTHER].site, site(FILE, 10, 16));
    assert_eq!(held[&OTHER].reason, "base");
}
