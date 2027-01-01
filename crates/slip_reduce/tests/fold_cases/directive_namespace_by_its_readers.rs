//! WP-1120 (`spec/landed/migrate/WP-1120.md`): a namespace that is found through a
//! using-directive, and who declares the stayer in it.
use super::*;
use slip_model::migrate::{
    BASIS_EXT_DIRECTIVES, DirectiveAfter, DirectiveDecisions, DirectiveEntry, DirectiveScope,
    DirectiveWitnessRecord, DirectivesFact, local_unit_key,
};

const USE: &str = "/src/use.cpp";
const MOVER: u8 = 1;
const STAYER: u8 = 2;
/// Found through a using-declaration, and declared outside the old root.
const ELSEWHERE: u8 = 9;

fn path(names: &str) -> Vec<Vec<u8>> {
    names.split("::").map(|name| name.as_bytes().to_vec()).collect()
}

/// The facts of a file that declares the unit `key` in `namespace`: a class of a header
/// that is not owned stays. `local` is the file of a unit that only that file has.
fn declares(key: u8, namespace: &str, stays: bool, local: Option<&str>) -> Vec<FactRow> {
    let mut entry = owned(d(key), KeyKind::Class, &format!("{namespace}::C{key}"), stays);
    entry.namespace_path = path(namespace);
    let (unit, entities, local) = match local {
        None => (d(key), vec![entry], vec![]),
        Some(file) => (local_unit_key(&d(key), file.as_bytes()), vec![], vec![entry]),
    };
    vec![OwnershipFact { entities, local }.into_row(), members_row(&[unit])]
}

fn stayer(namespace: &str) -> Vec<FactRow> {
    declares(STAYER, namespace, true, None)
}

/// The facts of the file with `using namespace legacy;`, through which the namespace
/// `legacy::sub` is found, with a unit that moves.
fn directive() -> Vec<FactRow> {
    let directive = DirectiveEntry {
        file_offset: 40,
        unit_pos: 0,
        scope: DirectiveScope::Namespace(Vec::new()),
        nominated: rule().from,
        reached: vec![d(ELSEWHERE)],
        before_sample: vec![],
        has_more_before: false,
        reached_unkeyed: false,
        before_unkeyed: false,
        before_nested_sample: vec![d(MOVER)],
        has_more_before_nested: false,
        before_nested_unkeyed: false,
        witnesses: DirectiveWitnessRecord::Exact {
            keys: vec![],
            namespaces: vec![path("legacy::sub")],
            unkeyed: false,
        },
        after_sample: Vec::new(),
        has_more_after: false,
        after_unkeyed: false,
    };
    let mut rows = declares(MOVER, "legacy::sub", false, None);
    rows.push(DirectivesFact { entries: vec![directive] }.into_row());
    rows
}

/// What a judged fold beside a resident decides for the directive. Each reader has the facts
/// of some files. `None` is a directive that is kept.
fn decided(readers: &[&[(&str, Vec<FactRow>)]]) -> Option<DirectiveAfter> {
    let there = ExistingEntry { key: d(7), kind: KeyKind::Class, name: "acme::There".into() };
    let resident = ExistingFact { program_wide: vec![there], local: vec![] }.into_row();
    let mut store = BTreeMap::new();
    let mut items = Vec::new();
    for (observer, files) in (20u8..).zip(readers) {
        let mut blobs = vec![put_blob(
            &mut store,
            &FactBlob::new(b"/src/res.h".to_vec(), vec![resident.clone()]),
        )];
        for (file, rows) in *files {
            let mut rows = rows.clone();
            rows.sort_by_key(|row| row.kind);
            blobs.push(put_blob(&mut store, &FactBlob::new(file.as_bytes().to_vec(), rows)));
        }
        items.push((d(observer), Some(make_shard(d(observer), true, blobs))));
    }
    let mut options = FoldOptions::new(rule(), no_owned(), Wraps::Wired);
    options.physical_only = true;
    let out = fold(&VecShards { items }, &store, &NoFiles, &mut options).unwrap();
    let part = out.file_parts.get(USE.as_bytes()).unwrap();
    let row = part.extensions.iter().find(|row| row.kind == BASIS_EXT_DIRECTIVES)?;
    let decisions = DirectiveDecisions::from_bytes(&row.payload).unwrap();
    Some(decisions.at(40).unwrap().after)
}

const RETARGET: Option<DirectiveAfter> = Some(DirectiveAfter::Retarget);

/// A stayer in the namespace, or below it, keeps the directive where its reader declares it,
/// and not where another reader does.
#[test]
fn wp1120_a_stayer_keeps_the_directive_of_the_reader_that_declares_it() {
    for namespace in ["legacy::sub", "legacy::sub::deep"] {
        let old = || ("/dep/old.h", stayer(namespace));
        let other: &[_] = &[old()];
        assert_eq!(decided(&[&[(USE, directive())], other]), RETARGET, "{namespace}");
        assert_eq!(decided(&[other, &[(USE, directive())]]), RETARGET, "{namespace}");
        assert_eq!(decided(&[&[(USE, directive()), old()], other]), None, "{namespace}");
        assert_eq!(decided(&[&[(USE, directive()), old()]]), None, "{namespace}");
    }
    // One beside the namespace is not in it.
    let beside = [(USE, directive()), ("/dep/old.h", stayer("legacy::subway"))];
    assert_eq!(decided(&[&beside]), RETARGET);
}

/// A directive of two readers, with the same facts or with different ones, is kept for both
/// where either declares the stayer.
#[test]
fn wp1120_one_reader_that_declares_the_stayer_keeps_the_directive_for_all() {
    let old = || ("/dep/old.h", stayer("legacy::sub::deep"));
    let mut differs = directive();
    differs.extend([ExistingFact {
        program_wide: vec![ExistingEntry {
            key: d(8),
            kind: KeyKind::Class,
            name: "acme::Too".into(),
        }],
        local: vec![],
    }
    .into_row()]);
    // Each of two different records is once the one whose reader declares the stayer.
    for (one, other) in
        [(directive(), directive()), (directive(), differs.clone()), (differs, directive())]
    {
        let alone: &[_] = &[(USE, one)];
        let without: &[_] = &[(USE, other.clone())];
        let with: &[_] = &[(USE, other), old()];
        assert_eq!(decided(&[alone, without, &[old()]]), RETARGET);
        assert_eq!(decided(&[alone, with]), None);
        assert_eq!(decided(&[with, alone]), None);
    }
}

/// Two readings of one file are two things: only the one that has the stayer counts. And a
/// key of a file is a unit of that file: the same key in another file is another unit.
#[test]
fn wp1120_who_declares_a_stayer_is_asked_by_reading_and_by_unit() {
    let without = || ("/dep/old.h", declares(5, "legacy::other", true, None));
    let old = || ("/dep/old.h", stayer("legacy::sub"));
    assert_eq!(decided(&[&[(USE, directive()), without()], &[old()]]), RETARGET);

    let local = |file, stays| (file, declares(STAYER, "legacy::sub", stays, Some(file)));
    let stays = || local("/dep/old.h", true);
    let moves = || local("/src/own.h", false);
    assert_eq!(decided(&[&[(USE, directive()), moves()], &[stays()]]), RETARGET);
    assert_eq!(decided(&[&[(USE, directive()), moves(), stays()]]), None);
}
