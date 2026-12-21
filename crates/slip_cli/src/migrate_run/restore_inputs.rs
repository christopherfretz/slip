//! The source tree is fixed for the run (spec/edits.md §2.1). The overlay
//! binds replacement bytes. A map shard binds the reader's pre-image files,
//! negative and found lookups, and any banked image. Recheck the exact
//! content ids used by the comparison, including for diagnosed readers.

use std::collections::BTreeMap;

use slip_exec::store::Store;
use slip_model::container::Reader;
use slip_model::{Digest, Observer, Phase, Shard};

use crate::verify_diagnostics::Evidence;

#[derive(Clone, Debug)]
pub(super) struct Snapshot {
    plan: Digest,
    pre: u64,
    shards: BTreeMap<Digest, Digest>,
}

impl Snapshot {
    pub(super) fn capture(
        plan: Digest,
        pre: u64,
        readers: &[Observer],
        evidence: &Evidence,
    ) -> Option<Self> {
        let shards = &evidence.pre_shards;
        if shards.is_empty()
            || shards.len() != readers.len()
            || !readers.iter().all(|o| shards.contains_key(&o.id))
        {
            return None;
        }
        Some(Self { plan, pre, shards: shards.clone() })
    }

    pub(super) fn matches(&self, store: &Store) -> bool {
        self.shards.iter().all(|(observer, expected)| {
            let Ok(Some(bytes)) = store.read_shard(&self.plan, Phase::Map, self.pre, observer)
            else {
                return false;
            };
            // The original map was decoded in full. Validate the frame
            // and checksum again without decoding the same sections twice.
            Reader::open(&bytes, Shard::KIND, Shard::VERSION)
                .is_ok_and(|r| r.content_id() == *expected)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_exec::store::Access;
    use slip_model::{Found, Plan, Status, json};
    use slip_verify::run::MapShard;
    use std::fs;

    #[test]
    fn wp529_restores_require_the_pre_shards_the_judge_read() {
        let dir = crate::case_scratch::Scratch::in_temp("wp529-pre-shards").unwrap();
        let store = Store::open(&dir, Access::Exclusive).unwrap();
        let plan = Digest([9; 32]);
        let pre = 7;
        let readers = Plan::from_json(
            &json::parse(include_bytes!("../../../slip_model/tests/golden/plan.json")).unwrap(),
        )
        .unwrap()
        .observers;
        let mut shard = Shard::from_json(
            &json::parse(include_bytes!("../../../slip_model/tests/golden/shard.json")).unwrap(),
        )
        .unwrap();
        shard.outcome.status = Status::Ok;
        shard.outcome.errors = 0;
        shard.outcome.message.clear();
        shard.round = pre;
        shard.negatives = Some(Vec::new());
        shard.found = Some(Found::default());
        let mut evidence = Evidence::new();
        let path = |id| store.shard_path(&plan, Phase::Map, pre, &id);
        for reader in &readers {
            assert!(Snapshot::capture(plan, pre, &readers, &evidence).is_none());
            shard.observer = reader.id;
            fs::create_dir_all(path(reader.id).parent().unwrap()).unwrap();
            fs::write(path(reader.id), shard.to_bytes()).unwrap();
            let Some(MapShard::Read { status: Status::Ok, id }) =
                crate::verify_cmd::map_status(&store, &plan, pre, &reader.id, None).unwrap()
            else {
                panic!("missing pre-image");
            };
            evidence.pre_shards.insert(reader.id, id);
        }
        let saved = Snapshot::capture(plan, pre, &readers, &evidence).unwrap();
        assert!(saved.matches(&store));
        let file = path(shard.observer);
        let mut changed = shard.clone();
        changed.inputs.as_mut().unwrap()[0].content = Digest([42; 32]);
        fs::write(&file, changed.to_bytes()).unwrap();
        assert!(!saved.matches(&store));
        changed = shard.clone();
        changed.negatives = Some(vec![b"/absent.h".to_vec()]);
        fs::write(&file, changed.to_bytes()).unwrap();
        assert!(!saved.matches(&store));
        changed = shard.clone();
        changed
            .found
            .as_mut()
            .unwrap()
            .places
            .push(slip_model::FoundPlace { path: b"/alias.h".to_vec(), input: 0 });
        fs::write(&file, changed.to_bytes()).unwrap();
        assert!(!saved.matches(&store));
        let mut corrupt = shard.to_bytes();
        corrupt[20] ^= 1;
        fs::write(&file, corrupt).unwrap();
        assert!(!saved.matches(&store));
        fs::remove_file(file).unwrap();
        assert!(!saved.matches(&store));
    }
}
