//! WP-1088 (`spec/landed/migrate/WP-1088.md`): entities already in the destination, and
//! the directive that names the old root.
use super::*;
use slip_model::migrate::{
    BASIS_EXT_DIRECTIVES, DirectiveAfter, DirectiveDecisions, DirectiveEntry, DirectiveScope,
    DirectiveWitnessRecord, DirectivesFact,
};

const FILE: &[u8] = b"/src/use.cpp";

/// What the fold decides for `using namespace legacy;`, through which one unit is found.
/// The unit moves. `None` is a directive that is kept.
fn decided(existing: ExistingFact, physical_only: bool) -> Option<DirectiveAfter> {
    let unit = d(1);
    let directive = DirectiveEntry {
        file_offset: 40,
        unit_pos: 0,
        scope: DirectiveScope::Namespace(Vec::new()),
        nominated: rule().from,
        reached: vec![unit],
        before_sample: vec![unit],
        has_more_before: false,
        reached_unkeyed: false,
        before_unkeyed: false,
        before_nested_sample: Vec::new(),
        has_more_before_nested: false,
        before_nested_unkeyed: false,
        witnesses: DirectiveWitnessRecord::none(),
        after_sample: Vec::new(),
        has_more_after: false,
        after_unkeyed: false,
    };
    let entities = vec![owned(unit, KeyKind::Class, "legacy::Widget", false)];
    let mut rows = vec![
        OwnershipFact { entities, local: vec![] }.into_row(),
        members_row(&[unit]),
        DirectivesFact { entries: vec![directive] }.into_row(),
    ];
    if !(existing.program_wide.is_empty() && existing.local.is_empty()) {
        rows.push(existing.into_row());
    }
    rows.sort_by_key(|row| row.kind);
    let mut store = BTreeMap::new();
    let blob = put_blob(&mut store, &FactBlob::new(FILE.to_vec(), rows));
    let shards = VecShards { items: vec![(d(20), Some(make_shard(d(20), true, vec![blob])))] };
    let mut options = FoldOptions::new(rule(), no_owned(), Wraps::Wired);
    options.physical_only = physical_only;
    let out = fold(&shards, &store, &NoFiles, &mut options).unwrap();
    assert_eq!(out.mover_units, [unit]);
    let part = out.file_parts.get(FILE).unwrap();
    let row = part.extensions.iter().find(|row| row.kind == BASIS_EXT_DIRECTIVES)?;
    let decisions = DirectiveDecisions::from_bytes(&row.payload).unwrap();
    Some(decisions.at(40).unwrap().after)
}

/// A resident keeps the directive only in a fold that nothing judges.
#[test]
fn wp1088_a_resident_keeps_a_directive_only_where_nothing_judges_the_image() {
    let resident =
        || vec![ExistingEntry { key: d(7), kind: KeyKind::Class, name: "acme::There".into() }];
    let none = || ExistingFact { program_wide: vec![], local: vec![] };
    let wide = || ExistingFact { program_wide: resident(), local: vec![] };
    let local = || ExistingFact { program_wide: vec![], local: resident() };
    for (existing, unjudged) in
        [(none(), Some(DirectiveAfter::Retarget)), (wide(), None), (local(), None)]
    {
        assert_eq!(decided(existing.clone(), false), unjudged, "{existing:?}");
        assert_eq!(decided(existing.clone(), true), Some(DirectiveAfter::Retarget), "{existing:?}");
    }
}
