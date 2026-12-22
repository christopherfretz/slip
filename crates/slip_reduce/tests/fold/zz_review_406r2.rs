//! Review probes: another path of the rule's length at the opening.
use super::*;

/// The sites of `namespace <a>::<b> { int x, y; }` for the rule `<a>::<b>`, read
/// once as written and once inside `parent`.
fn zz_406r2_sites(from: &str, to: &str, path: [&str; 2], parent: &str) -> BTreeSet<(u64, u64)> {
    let [outer, inner] = nested_names(path);
    let wrapped = through_linkage_block(inst_roles(vec![
        role(&[parent, path[0]], 0, (0, 2), Some(outer)),
        role(&[parent, path[0], path[1]], 0, (1, 2), Some(inner)),
    ]));
    let plain = nested_name_instance(path, [outer, inner]);
    let roots = nested_name_root(from, to, path, vec![vec![plain, wrapped]]);
    let [root] = roots.as_slice() else { panic!("{roots:?}") };
    root.sites.clone()
}

/// `outer::outer` has the rule's length and its first component.
#[test]
fn zz_406r2_root_sites_leave_out_a_path_with_the_rules_length_and_first_name() {
    let sites = zz_406r2_sites("outer::legacy", "outer::acme", ["outer", "legacy"], "outer");
    assert_eq!(sites, BTreeSet::from([(17, 23)]));
}

/// `wrap::legacy` has the rule's length and its last component.
#[test]
fn zz_406r2_root_sites_leave_out_a_path_with_the_rules_length_and_last_name() {
    let sites = zz_406r2_sites("legacy::legacy", "legacy::acme", ["legacy", "legacy"], "wrap");
    assert_eq!(sites, BTreeSet::from([(18, 24)]));
}
