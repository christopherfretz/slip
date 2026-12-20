//! The relocation emitter uses seeds. Feed the reducer explicit follower
//! records as a rename map would, then exercise the same rollback, reduce
//! and overlay builder as a migration.
use super::*;
use slip_model::edits::{Piece, Role, Subject};
struct Source;
const INPUT: &[u8] = b"int f();\n";

impl slip_apply::Files for Source {
    fn read(&self, _: &[u8]) -> std::io::Result<Vec<u8>> {
        Ok(INPUT.to_vec())
    }
    fn identity(&self, _: &[u8]) -> std::io::Result<Option<(u64, u64)>> {
        Ok(None)
    }
}

const FOLLOWER: Digest = Digest([0x66; 32]);

fn shard(index: u8, transform: Digest) -> Shard {
    let json = json::parse(include_bytes!("../../../../slip_model/tests/golden/shard-edits.json"))
        .unwrap();
    let mut shard = Shard::from_json(&json).unwrap();
    shard.observer = Digest([index; 32]);
    let edits = shard.edits.as_mut().unwrap();
    edits.transform = transform;
    edits.files.truncate(1);
    edits.files[0].path = format!("/s/{index}.cc").into_bytes();
    edits.files[0].size = INPUT.len() as u64;
    edits.files[0].content = content_digest(INPUT);
    shard.inputs = Some(edits.files.clone());
    edits.links.clear();
    edits.groups.clear();
    edits.reports.clear();
    edits.changed.clear();
    edits.renamed.clear();
    edits.instances.clear();
    edits.claims.truncate(1);
    edits.claims[0].lo = 4;
    edits.claims[0].hi = 5;
    edits.claims[0].pieces = vec![Piece::Literal(b"g".to_vec())];
    edits.subjects.truncate(1);
    if index < 10 {
        let other = Digest([0x55; 32]);
        let seed = edits.subjects[0].id;
        edits.subjects.push(Subject {
            id: other,
            role: Role::Candidate,
            of: vec![],
            flags: 0,
            display: "b::f".to_owned(),
            rule: None,
        });
        edits.subjects.push(Subject {
            id: FOLLOWER,
            role: Role::Follower,
            of: vec![seed, other],
            flags: 0,
            display: "c::f".to_owned(),
            rule: None,
        });
    }
    edits.normalise();
    shard
}

#[test]
fn wp474_mixed_follower_outside_the_selected_subjects_keeps_all_nine_readers() {
    let dir = crate::case_scratch::Scratch::in_test_root_or_temp("wp474-mixed").unwrap();
    let store = Store::open(dir.as_ref(), Access::Exclusive).unwrap();
    let request = Transform::from_json(
        &json::parse(include_bytes!("../../../../slip_model/tests/golden/transform-rename.json"))
            .unwrap(),
    )
    .unwrap();
    let id = content_digest(&request.to_bytes());
    let plan_id = Digest([99; 32]);
    let mut plan = slip_model::Plan::from_json(
        &json::parse(include_bytes!("../../../../slip_model/tests/golden/plan.json")).unwrap(),
    )
    .unwrap();
    plan.observers = (1..=10)
        .map(|index| {
            let map = shard(index, id);
            store.publish_shard(&plan_id, Phase::Map, 0, &map.observer, &map.to_bytes()).unwrap();
            Observer { id: map.observer, ..plan.observers[0].clone() }
        })
        .collect();
    let selected = &plan.observers;
    let indices: Vec<_> = (0..selected.len()).collect();
    let maps = StoreShards::new(&store, plan_id, &plan, 0, &indices);
    let tracks: Vec<_> = selected
        .iter()
        .map(|obs| UnitTrack { observer: obs.id, ..super::super::tests::track() })
        .collect();
    let reduce = |withheld: &BTreeSet<Digest>| {
        reduce_round_with_residue(
            &store,
            plan_id,
            &plan,
            0,
            &indices,
            (id, &request),
            1,
            None,
            Some(withheld),
        )
        .unwrap()
    };
    let (_, set, _) = reduce(&BTreeSet::new());
    assert_eq!(set.state, SetState::Refused);
    assert!(set.subjects.iter().all(|s| s.id != FOLLOWER));
    let [r] = set.refusals.as_slice() else {
        panic!("{:?}", set.refusals);
    };
    assert_eq!(r.cause, Cause::MixedFollower);
    assert_eq!(r.observers, 9);
    assert_eq!(r.first.len(), 8);
    let mut bounds = Bounds::default();
    bounds.collect(&set, selected, &maps).unwrap();
    let retry = Rollback::default()
        .retry(&set, &tracks, &[], &Step::Stop("pin_none"), &bounds, &BTreeSet::new())
        .unwrap();
    assert_eq!(retry.readers.len(), 9);
    let (id, set, _) = reduce(&retry.readers.into_keys().collect());
    assert_eq!(set.state, SetState::Accepted);
    let built = slip_apply::build(&set, id, &Source).unwrap();
    let post = store.publish_blob(&built.blobs[0].1).unwrap();
    let overlay = store.publish_object(Object::Overlay, &built.overlay.to_bytes()).unwrap();
    let raw = store.read_object(Object::Overlay, &overlay).unwrap().unwrap();
    let published = Overlay::from_bytes(&raw).unwrap();
    assert_eq!(published.files[0].post.content, post);
    assert_eq!(published.files.len(), 1);
    assert_eq!(published.files[0].path, b"/s/10.cc");
    assert_eq!(built.blobs[0].1, b"int g();\n");
}
