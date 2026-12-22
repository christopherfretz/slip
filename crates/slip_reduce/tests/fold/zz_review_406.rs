//! Review probes: which names at an opening a root records as its sites.
use super::*;

/// Review probe: `/src/n.cpp` with one opening `namespace outer::legacy { x y }`,
/// one blob per entry of `observers`, each the reading instances of one observer.
fn zz_406_sites(from: &str, to: &str, observers: Vec<Vec<TInst>>) -> BTreeSet<(u64, u64)> {
    let rule = MigrateRule::parse(from, to).unwrap();
    let path = ["outer", "legacy"];
    let opening = NamespaceOpening {
        body_lo: 25,
        body_hi: 36,
        close_offset: 37,
        name: Some((17, 23)),
        ..x_opening(&path, false, &[(26, 32, d(1)), (33, 35, d(2))])
    };
    let namespace_path: Vec<_> = path.iter().map(|c| c.as_bytes().to_vec()).collect();
    let entities = [(1, "x"), (2, "y")]
        .map(|(n, name)| OwnershipEntry {
            namespace_path: namespace_path.clone(),
            ..owned(d(n), KeyKind::Variable, &format!("outer::legacy::{name}"), false)
        })
        .to_vec();
    let file = b"/src/n.cpp".to_vec();
    let mut store = BTreeMap::new();
    let mut items = Vec::new();
    for (i, insts) in observers.into_iter().enumerate() {
        let mut rows = vec![OwnershipFact { entities: entities.clone(), local: vec![] }.into_row()];
        if i == 0 {
            rows.push(MembersFact { openings: vec![opening.clone()], outside: vec![] }.into_row());
        }
        rows.push(build_reading(&[], insts).into_row());
        let blob = put_blob(&mut store, &FactBlob::new(file.clone(), rows));
        let facts = Facts { rule: rule.clone(), pp_complete: true, blobs: vec![blob] };
        let id = d(20 + u8::try_from(i).unwrap());
        items.push((id, Some(make_shard_full(id, Phase::Map, Some(facts), None))));
    }
    let mut opts = FoldOptions::new(rule, no_owned(), Wraps::Wired, Derived::Unwired);
    opts.physical_only = true;
    let table = fold(&VecShards { items }, &store, &NoFiles, &mut opts).unwrap().physical.unwrap();
    let [root] = table.roots[&file].as_slice() else { panic!("{:?}", table.roots) };
    root.sites.clone()
}

fn zz_406_plain(name: (u64, u64)) -> TInst {
    inst_roles(vec![
        role(&["outer"], 0, (0, 2), Some((10, 15))),
        role(&["outer", "legacy"], 0, (1, 2), Some(name)),
    ])
}

/// `inst` read through a linkage block: it records no opening of its own.
fn zz_406_gap(mut inst: TInst) -> TInst {
    for (_, row) in &mut inst.roles {
        row.complete = Some(RoleGap::LinkageBlock);
    }
    inst
}

/// A name another instance or another observer writes at the opening is a site too.
#[test]
fn zz_406_root_sites_join_every_instance_and_observer() {
    let (a, b) = (zz_406_plain((17, 23)), zz_406_gap(zz_406_plain((16, 22))));
    let both = BTreeSet::from([(16, 22), (17, 23)]);
    let (from, to) = ("outer::legacy", "outer::acme");
    assert_eq!(zz_406_sites(from, to, vec![vec![a.clone(), b.clone()]]), both);
    assert_eq!(zz_406_sites(from, to, vec![vec![a], vec![b]]), both);
}

/// The same bytes included inside `wrap` open `wrap::outer::legacy`: neither of its
/// components is the rule's, though its first has the rule's depth.
#[test]
fn zz_406_root_sites_leave_out_another_path_of_the_rules_depth() {
    let wrapped = inst_roles(vec![
        role(&["wrap", "outer"], 0, (0, 2), Some((10, 15))),
        role(&["wrap", "outer", "legacy"], 0, (1, 2), Some((17, 23))),
    ]);
    let sites = zz_406_sites(
        "outer::legacy",
        "outer::acme",
        vec![vec![zz_406_plain((17, 23)), zz_406_gap(wrapped)]],
    );
    assert_eq!(sites, BTreeSet::from([(17, 23)]));
}
