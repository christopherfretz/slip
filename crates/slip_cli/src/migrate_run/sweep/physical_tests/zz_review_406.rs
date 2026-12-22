//! Review probe: an edit that writes a site other than a root's first moves the root.
use super::*;
use slip_reduce::fold::DeclarationRoot;

#[test]
fn zz_406_a_root_is_written_at_a_later_site() {
    let json = slip_model::json::parse(include_bytes!(
        "../../../../../slip_model/tests/golden/editset.json"
    ))
    .unwrap();
    let mut set = EditSet::from_json(&json).unwrap();
    set.edits.truncate(1);
    set.insertions.edits.clear();
    let write = &set.edits[0];
    let (path, at) = (set.files[write.file as usize].path.clone(), (write.lo, write.hi));
    let mut table = Physical::default();
    table.roots.insert(
        path,
        vec![DeclarationRoot {
            open: 0,
            end: at.1 + 60,
            sites: BTreeSet::from([(at.0 - 1, at.0), at]),
            units: BTreeSet::from([OTHER]),
        }],
    );
    assert!(Projection::unchanged_declarations(&table, &set).is_empty());
}
