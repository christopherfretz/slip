//! Probes of `spec/landed/harness/WP-586.md` §1, §2 and §4: conditions no test
//! reaches.

use super::*;

/// §1: an entry is a plain path; a control character is not.
#[test]
fn zz_an_entry_with_a_control_character_is_refused() {
    for bad in ["build/a\nb.inc", "build/a\u{7f}.inc", "build/a\t.inc"] {
        assert_eq!(check_entries(&strings(&[bad]), &[], &[], &[], &[]).len(), 1, "{bad:?}");
    }
}

/// §2: the map in a unit's place that is another unit's says nothing of it.
#[test]
fn zz_another_unit_s_map_is_an_error() {
    let mut tree = Tree::with_unit();
    tree.unit("src/lib/v.cpp", &[]);
    let [a, b] = [0, 1].map(|i| tree.store.shard_path(&PLAN, Phase::Map, 0, &tree.observers[i].id));
    fs::remove_file(&b).unwrap();
    fs::copy(&a, &b).unwrap();
    assert!(tree.run(None).is_err());
}

/// §4: a definition in a hand-written file makes the unit hand-written.
#[test]
fn zz_a_unit_a_hand_written_file_defines_is_hand_written() {
    let (tree, _) = audited(vec![(GENERATED, owns(&[1, 2]))]);
    let fact = DefinedFact {
        defined: vec![key(2)],
        declared_only: Vec::new(),
        declared_only_members: Vec::new(),
    };
    let file = tree.path(HAND).into_os_string().into_encoded_bytes();
    let blob = tree.store.publish_blob(&FactBlob::new(file, vec![fact.into_row()]).to_bytes());
    tree.edit(|s| {
        let blobs = &mut s.facts.as_mut().unwrap().blobs;
        blobs.push(blob.unwrap());
        blobs.sort();
    });
    let run = tree.run(None).unwrap();
    let census = run.census(&tree.store, &sides(&[key(1), key(2)], &[]), true, (2, 0)).unwrap();
    assert_eq!(split(&census), ((1, 0), (1, 0), 1));
}
