//! Review probes for WP-821: a shard that is not this reader's plan of this
//! round must not be read as its claims. Both tests fail at the reviewed head.
use super::*;

/// The store holds, at the reader's place, the plan of another reader.
#[test]
fn zz_review_a_swapped_shard_is_not_this_readers_claims() {
    const OTHER: Digest = Digest([9; 32]);
    let got = with_basis("wp821-zz-swap", |basis| {
        let mut other = shard(basis.round, &[Said(10, 20, Stance::Replace, tiers::T0, &[STAYS])]);
        other.observer = OTHER;
        let (id, bytes) = (&basis.plan_id, other.to_bytes());
        basis.store.publish_shard(id, Phase::Map, basis.round, &OTHER, &bytes).unwrap();
        let path = basis.store.shard_path(&basis.plan_id, Phase::Map, basis.round, &OTHER);
        let mine = basis.store.shard_path(&basis.plan_id, Phase::Map, basis.round, &READER);
        std::fs::create_dir_all(mine.parent().unwrap()).unwrap();
        std::fs::rename(path, mine).unwrap();
        let rows = vec![(RowId::bare(READER, "diagnostic"), places(&[12]))];
        let readers = [(READER, rows)].into_iter();
        let (survey, table) = (Survey::default(), Physical::default());
        let mut all = relate(readers, &survey, &table, basis, &BTreeSet::from([FOUND, AROUND]));
        all.remove(0)
    });
    assert!(got.flags.unreadable, "found {:?} via {:?} flags {:?}", got.found, got.via, got.flags);
}

/// A shard of an earlier round at this round's place.
#[test]
fn zz_review_a_shard_of_another_round_is_not_this_plans_claims() {
    let got = with_basis("wp821-zz-round", |basis| {
        let old = shard(basis.round + 7, &[Said(10, 20, Stance::Replace, tiers::T0, &[STAYS])]);
        let (id, bytes) = (&basis.plan_id, old.to_bytes());
        basis.store.publish_shard(id, Phase::Map, basis.round + 7, &READER, &bytes).unwrap();
        let path = basis.store.shard_path(&basis.plan_id, Phase::Map, basis.round + 7, &READER);
        let mine = basis.store.shard_path(&basis.plan_id, Phase::Map, basis.round, &READER);
        std::fs::create_dir_all(mine.parent().unwrap()).unwrap();
        std::fs::rename(path, mine).unwrap();
        let rows = vec![(RowId::bare(READER, "diagnostic"), places(&[12]))];
        let readers = [(READER, rows)].into_iter();
        let (survey, table) = (Survey::default(), Physical::default());
        let mut all = relate(readers, &survey, &table, basis, &BTreeSet::from([FOUND, AROUND]));
        all.remove(0)
    });
    assert!(got.flags.unreadable, "found {:?} via {:?} flags {:?}", got.found, got.via, got.flags);
}
