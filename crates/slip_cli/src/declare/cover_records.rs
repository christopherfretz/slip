//! The round-0 pre-image records that `migrate run --declared` uses
//! (`spec/landed/migrate/WP-322.md`).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use slip_digest::records::CoverRecord;
use slip_model::keys::{KeyKind, Parent, RuleTable};
use slip_model::wire::{Decoder, Encoder, Error, ErrorKind as WireError};
use slip_model::{Digest, Shard, Status};
use slip_reduce::Shards as _;

use crate::commands::{Failure, Result};
use crate::survey_key::KeyedShards;

use super::{ErrorKind, cover, kept_against, unit_fallback, unit_missing};

pub(crate) fn encode(records: &[CoverRecord]) -> Vec<u8> {
    let mut e = Encoder::new();
    e.count(records.len());
    for record in records {
        e.digest(&record.id);
        match record.unit_id {
            None => {
                e.u8(0);
            }
            Some(id) if id == record.id => {
                e.u8(1);
            }
            Some(id) => {
                e.u8(2).digest(&id);
            }
        }
        if let Some((kind, parent)) = record.key {
            kind.encode(&mut e);
            parent.encode(&mut e);
        } else {
            e.uv(0);
        }
    }
    e.into_bytes()
}

/// The strict survey stores these together. A warm survey must answer an
/// excluded reader with exactly the definitions its cold parse saw.
pub(crate) fn encode_survey(
    records: &[CoverRecord],
    definitions: Option<BTreeSet<(String, Vec<u8>)>>,
) -> Vec<u8> {
    let mut e = Encoder::new();
    e.bytes(&encode(records)).bool(definitions.is_some());
    if let Some(rows) = definitions {
        e.count(rows.len());
        for (name, file) in rows {
            e.str(&name).bytes(&file);
        }
    }
    e.into_bytes()
}

pub(crate) fn definitions(
    bytes: &[u8],
    out: &mut BTreeSet<(String, Vec<u8>)>,
) -> std::result::Result<bool, Error> {
    let mut d = Decoder::new(bytes);
    d.bytes()?;
    let complete = d.bool()?;
    if complete {
        for _ in 0..d.count()? {
            out.insert((d.str()?.to_owned(), d.bytes()?.to_vec()));
        }
    }
    d.finish()?;
    Ok(complete)
}

fn decode_record(d: &mut Decoder<'_>) -> std::result::Result<CoverRecord, Error> {
    let id = d.digest()?;
    let at = d.offset();
    let unit_id = match d.u8()? {
        0 => None,
        1 => Some(id),
        2 => {
            let scoped = d.digest()?;
            if scoped == id {
                return Err(Error::new(WireError::Malformed, at, "cover unit id repeats its key"));
            }
            Some(scoped)
        }
        _ => return Err(Error::new(WireError::Malformed, at, "invalid cover record unit tag")),
    };
    let at = d.offset();
    let kind = d.uv()?;
    let key = if kind == 0 {
        None
    } else {
        let kind = KeyKind::from_code(kind)
            .ok_or_else(|| Error::new(WireError::Malformed, at, "unlisted KeyKind value"))?;
        Some((kind, Parent::decode(d)?))
    };
    Ok(CoverRecord { id, unit_id, key })
}

/// Both maps use untouched values of the unruled records, of every observer: parent keys
/// are merged before any chain is followed because a parent can come from another observer.
#[derive(Default)]
struct PreImage {
    keys: HashMap<Digest, (KeyKind, Parent)>,
    /// The key of the first record that binds the unit id, and whether any record that
    /// binds it has a fallback key.
    bindings: HashMap<Digest, (Digest, bool)>,
}

impl PreImage {
    fn add(&mut self, bytes: &[u8]) -> std::result::Result<(), Error> {
        let mut d = Decoder::new(bytes);
        let mut previous = None;
        for _ in 0..d.count()? {
            let at = d.offset();
            let record = decode_record(&mut d)?;
            if previous.is_some_and(|p| p >= record) {
                return Err(Error::new(
                    WireError::Malformed,
                    at,
                    "cover records are not ascending",
                ));
            }
            previous = Some(record);
            if let Some(key) = record.key {
                self.keys.entry(record.id).or_insert(key);
            }
            if let Some(unit) = record.unit_id {
                let fallback = record.key.is_none();
                self.bindings
                    .entry(unit)
                    .and_modify(|(_, any)| *any |= fallback)
                    .or_insert((record.id, fallback));
            }
        }
        d.finish()
    }

    fn covers(self) -> Covers {
        let PreImage { keys, bindings } = self;
        let covered = |key| cover(key, keys.len(), |key| keys.get(&key).copied()).0;
        let mut units: Vec<_> = bindings
            .into_iter()
            .map(|(unit, (key, fallback))| (unit, (!fallback).then(|| covered(key))))
            .collect();
        units.sort_unstable();
        Covers { units }
    }
}

/// The cover of every unit that the pre-images of one set of survey shards bind (WP-1013).
/// It holds one entry for each unit id and none of the records, because it lives as long
/// as the set ([`KeyedShards::covers`]).
pub(crate) struct Covers {
    /// Ascending by unit id. A unit with a fallback key has no cover.
    units: Vec<(Digest, Option<Digest>)>,
}

impl Covers {
    /// Reads the cover records of every `ok` shard of the set.
    pub(crate) fn read(shards: &KeyedShards<'_>) -> Result<Covers> {
        let mut pre = PreImage::default();
        for index in 0..shards.len() {
            let input = |why| {
                Failure::Input(format!(
                    "migrate run: declared: {}: {why}",
                    shards
                        .observer_file(index)
                        .unwrap_or_else(|| shards.observer(index).to_string())
                ))
            };
            let Some(bytes) = shards.open(index).map_err(input)? else {
                if shards.expects(index) {
                    return Err(input("the adopted round-0 shard is unavailable".to_owned()));
                }
                continue;
            };
            let shard = Shard::from_bytes(&bytes).map_err(|e| input(e.to_string()))?;
            if shard.outcome.status != Status::Ok {
                continue;
            }
            let graph = shard.made_by.and_then(|made| made.cover_records).ok_or_else(|| {
                input("cover records are missing from the round-0 shard".to_owned())
            })?;
            let contents = shards
                .store()
                .read_blob(&graph)
                .map_err(|e| input(e.to_string()))?
                .ok_or_else(|| input(format!("cover records blob {graph} is missing")))?;
            let records = Decoder::new(&contents).bytes().map_err(|e| input(e.to_string()))?;
            pre.add(records).map_err(|e| input(e.to_string()))?;
        }
        Ok(pre.covers())
    }

    /// `owners` names the unit of each entity that is no unit of its own. No pre-image may
    /// have a record of such an entity: a deduction guide that the front end made has no
    /// text (WP-993). Its unit is a stayer too, and that one's cover is what is kept.
    fn kept(
        &self,
        stayers: &BTreeSet<Digest>,
        owners: &BTreeMap<Digest, Digest>,
        rules: &RuleTable,
    ) -> Result<Vec<Digest>> {
        let mut kept = BTreeSet::new();
        for (line, id) in (1..).zip(stayers) {
            let covered = match self.units.binary_search_by_key(id, |&(unit, _)| unit) {
                Ok(at) => self.units[at]
                    .1
                    .ok_or_else(|| declare_error(unit_fallback(&id.to_string(), "pre-images")))?,
                Err(_) if owners.get(id).is_some_and(|unit| stayers.contains(unit)) => continue,
                Err(_) => return Err(declare_error(unit_missing(&id.to_string(), "pre-images"))),
            };
            kept_against(line, "stayer", &format!("@{id}"), covered, rules, &[])
                .map_err(|e| declare_error((e.kind, e.detail)))?;
            kept.insert(covered);
        }
        Ok(kept.into_iter().collect())
    }
}

fn declare_error((kind, detail): (ErrorKind, String)) -> Failure {
    Failure::Input(format!("migrate run: declared: {}: {detail}", kind.name()))
}

/// The covers of `stayers` in the pre-images of `shards`. The records are read at the first
/// call for this set that has a stayer.
pub(crate) fn kept(
    shards: &KeyedShards<'_>,
    stayers: &BTreeSet<Digest>,
    owners: &BTreeMap<Digest, Digest>,
    rules: &RuleTable,
) -> Result<Vec<Digest>> {
    if stayers.is_empty() {
        return Ok(Vec::new());
    }
    shards.covers()?.kept(stayers, owners, rules)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::survey_key::tests::{TestStore, map_shard, observer, plan_of};
    use slip_model::migrate::MigrateRule;
    use slip_model::{MadeBy, Phase, Plan};

    fn rules() -> RuleTable {
        let rule = MigrateRule::parse("acme", "legacy").unwrap().to_key_rule();
        RuleTable::new(vec![rule]).unwrap()
    }

    #[test]
    fn covering_a_scoped_stayer_uses_a_parent_from_another_observer() {
        let raw = Digest([1; 32]);
        let scoped = Digest([2; 32]);
        let parent = Digest([3; 32]);
        let unfit = Digest([4; 32]);
        let stayers = BTreeSet::from([scoped, unfit]);
        let member = CoverRecord {
            id: raw,
            unit_id: Some(scoped),
            key: Some((KeyKind::Function, Parent::Unit(parent))),
        };
        let mut records = PreImage::default();
        records.add(&encode(&[member])).unwrap();
        records
            .add(&encode(&[
                CoverRecord {
                    id: parent,
                    unit_id: Some(parent),
                    key: Some((KeyKind::Class, Parent::Root)),
                },
                CoverRecord {
                    id: unfit,
                    unit_id: Some(unfit),
                    key: Some((KeyKind::Function, Parent::CLinkage)),
                },
            ]))
            .unwrap();
        assert_eq!(
            records.covers().kept(&stayers, &BTreeMap::new(), &rules()).unwrap(),
            [parent, unfit]
        );
    }

    #[test]
    fn an_unbound_or_fallback_stayer_is_not_omitted() {
        let id = Digest([1; 32]);
        let stayers = BTreeSet::from([id]);
        for (records, error) in [
            (vec![], ErrorKind::NoUnit),
            (vec![CoverRecord { id, unit_id: Some(id), key: None }], ErrorKind::Fallback),
        ] {
            let mut pre = PreImage::default();
            pre.add(&encode(&records)).unwrap();
            let Err(Failure::Input(message)) =
                pre.covers().kept(&stayers, &BTreeMap::new(), &rules())
            else {
                panic!("missing refusal for {records:?}");
            };
            assert!(
                message.contains(error.name()) && message.contains(&format!("@{id}")),
                "{message}"
            );
        }
    }

    /// WP-993: an entity with no unit of its own and no record is kept through its unit.
    /// It is refused as before when its unit does not stay, or has no record either.
    #[test]
    fn a_stayer_without_a_record_is_kept_through_its_unit() {
        let (guide, template) = (Digest([1; 32]), Digest([2; 32]));
        let key = Some((KeyKind::ClassTemplate, Parent::Root));
        let record = CoverRecord { id: template, unit_id: Some(template), key };
        let owned = BTreeMap::from([(guide, template)]);
        let both = BTreeSet::from([guide, template]);
        let kept = |stayers: &BTreeSet<Digest>, owners, records: &[CoverRecord]| {
            let mut pre = PreImage::default();
            pre.add(&encode(records)).unwrap();
            pre.covers().kept(stayers, owners, &rules())
        };
        assert_eq!(kept(&both, &owned, &[record]).unwrap(), [template]);
        for (stayers, owners, records, missing) in [
            (&both, &BTreeMap::new(), vec![record], guide),
            (&BTreeSet::from([guide]), &owned, vec![record], guide),
            (&both, &owned, vec![], template),
        ] {
            let Err(Failure::Input(message)) = kept(stayers, owners, &records) else {
                panic!("missing refusal");
            };
            assert!(message.contains(&format!("@{missing}")), "{message}");
        }
    }

    /// The function before WP-1013, unchanged: every call reads every record again.
    mod reference {
        use super::super::*;
        use slip_exec::store::Store;

        /// Both maps use untouched values of the unruled records. Keep bindings
        /// only for the fold's requested unit IDs, and merge parent keys before
        /// following any chain because a parent can come from another observer.
        #[derive(Default)]
        pub(super) struct PreImage {
            keys: HashMap<Digest, (KeyKind, Parent)>,
            bindings: HashMap<Digest, (Digest, bool)>,
        }

        impl PreImage {
            pub(crate) fn add(
                &mut self,
                bytes: &[u8],
                stayers: &BTreeSet<Digest>,
            ) -> std::result::Result<(), Error> {
                let mut d = Decoder::new(bytes);
                let mut previous = None;
                for _ in 0..d.count()? {
                    let at = d.offset();
                    let record = decode_record(&mut d)?;
                    if previous.is_some_and(|p| p >= record) {
                        return Err(Error::new(
                            WireError::Malformed,
                            at,
                            "cover records are not ascending",
                        ));
                    }
                    previous = Some(record);
                    if let Some(key) = record.key {
                        self.keys.entry(record.id).or_insert(key);
                    }
                    if let Some(unit) = record.unit_id.filter(|id| stayers.contains(id)) {
                        let fallback = record.key.is_none();
                        self.bindings
                            .entry(unit)
                            .and_modify(|(_, any)| *any |= fallback)
                            .or_insert((record.id, fallback));
                    }
                }
                d.finish()
            }

            /// `owners` names the unit of each entity that is no unit of its own. No pre-image may
            /// have a record of such an entity: a deduction guide that the front end made has no
            /// text (WP-993). Its unit is a stayer too, and that one's cover is what is kept.
            pub(crate) fn kept(
                self,
                stayers: &BTreeSet<Digest>,
                owners: &BTreeMap<Digest, Digest>,
                rules: &RuleTable,
            ) -> Result<Vec<Digest>> {
                let mut kept = BTreeSet::new();
                for (line, id) in (1..).zip(stayers) {
                    let key = match self.bindings.get(id) {
                        Some(&(key, false)) => key,
                        Some(&(_, true)) => {
                            return Err(declare_error(unit_fallback(
                                &id.to_string(),
                                "pre-images",
                            )));
                        }
                        None if owners.get(id).is_some_and(|unit| stayers.contains(unit)) => {
                            continue;
                        }
                        None => {
                            return Err(declare_error(unit_missing(&id.to_string(), "pre-images")));
                        }
                    };
                    let covered = cover(key, self.keys.len(), |key| self.keys.get(&key).copied()).0;
                    kept_against(line, "stayer", &format!("@{id}"), covered, rules, &[])
                        .map_err(|e| declare_error((e.kind, e.detail)))?;
                    kept.insert(covered);
                }
                Ok(kept.into_iter().collect())
            }
        }

        pub(super) fn kept(
            store: &Store,
            shards: &KeyedShards<'_>,
            stayers: &BTreeSet<Digest>,
            owners: &BTreeMap<Digest, Digest>,
            rules: &RuleTable,
        ) -> Result<Vec<Digest>> {
            if stayers.is_empty() {
                return Ok(Vec::new());
            }
            let mut pre = PreImage::default();
            for index in 0..shards.len() {
                let input = |why| {
                    Failure::Input(format!(
                        "migrate run: declared: {}: {why}",
                        shards
                            .observer_file(index)
                            .unwrap_or_else(|| shards.observer(index).to_string())
                    ))
                };
                let Some(bytes) = shards.open(index).map_err(input)? else {
                    if shards.expects(index) {
                        return Err(input("the adopted round-0 shard is unavailable".to_owned()));
                    }
                    continue;
                };
                let shard = Shard::from_bytes(&bytes).map_err(|e| input(e.to_string()))?;
                if shard.outcome.status != Status::Ok {
                    continue;
                }
                let graph = shard.made_by.and_then(|made| made.cover_records).ok_or_else(|| {
                    input("cover records are missing from the round-0 shard".to_owned())
                })?;
                let contents = store
                    .read_blob(&graph)
                    .map_err(|e| input(e.to_string()))?
                    .ok_or_else(|| input(format!("cover records blob {graph} is missing")))?;
                let records = Decoder::new(&contents).bytes().map_err(|e| input(e.to_string()))?;
                pre.add(records, stayers).map_err(|e| input(e.to_string()))?;
            }
            pre.kept(stayers, owners, rules)
        }
    }

    const PLAN: Digest = Digest([0x11; 32]);

    /// Survey shards in a store, one for each list of records.
    struct Survey {
        test: TestStore,
        plan: Plan,
        round: u64,
        expected: Vec<Option<Digest>>,
        blobs: Vec<Digest>,
    }

    impl Survey {
        fn new(tag: &str, round: u64, units: &[Vec<CoverRecord>]) -> Survey {
            let mut survey = Survey {
                test: TestStore::new(tag),
                plan: plan_of((1..).zip(units).map(|(n, _)| observer(n)).collect()),
                round,
                expected: Vec::new(),
                blobs: Vec::new(),
            };
            for (index, records) in units.iter().enumerate() {
                let bytes = encode_survey(records, None);
                let blob = survey.test.store.publish_blob(&bytes).unwrap();
                survey.expected.push(Some(survey.publish(index, Some(blob))));
                survey.blobs.push(blob);
            }
            survey
        }

        fn publish(&self, index: usize, cover_records: Option<Digest>) -> Digest {
            let id = self.plan.observers[index].id;
            let made =
                MadeBy { tool: Digest([0xa1; 32]), files: Digest([0xf1; 32]), cover_records };
            let mut shard = map_shard(id, Some(made), 0x40);
            shard.round = self.round;
            let store = &self.test.store;
            store.publish_shard(&PLAN, Phase::Map, self.round, &id, &shard.to_bytes()).unwrap()
        }

        fn shards(&self) -> KeyedShards<'_> {
            let selected: Vec<_> = (0..self.plan.observers.len()).collect();
            let expected = self.expected.clone();
            KeyedShards::new(&self.test.store, PLAN, &self.plan, &selected, expected)
                .with_round(self.round)
        }

        fn lose_blob(&self, index: usize) {
            fs::remove_file(self.test.store.blob_path(&self.blobs[index])).unwrap();
        }

        /// The answer of `shards`, which has to be the reference's.
        fn same(
            &self,
            shards: &KeyedShards<'_>,
            stayers: &BTreeSet<Digest>,
            owners: &BTreeMap<Digest, Digest>,
        ) -> std::result::Result<Vec<Digest>, String> {
            let text = |answer: Result<Vec<Digest>>| {
                answer.map_err(|failure| match failure {
                    Failure::Input(message) => message,
                    other => panic!("{other:?}"),
                })
            };
            let now = text(kept(shards, stayers, owners, &rules()));
            let before = reference::kept(&self.test.store, shards, stayers, owners, &rules());
            assert_eq!(now, text(before), "{stayers:?} {owners:?}");
            now
        }
    }

    fn id(n: u8) -> Digest {
        Digest([n; 32])
    }

    fn unit(n: u8, parent: Parent) -> CoverRecord {
        CoverRecord { id: id(n), unit_id: Some(id(n)), key: Some((KeyKind::Class, parent)) }
    }

    /// WP-1013: one read answers every stayer set, with parents and bindings merged over
    /// all observers, and no later call needs the store.
    #[test]
    fn the_records_of_a_set_are_read_once() {
        let member = CoverRecord {
            id: id(1),
            unit_id: Some(id(2)),
            key: Some((KeyKind::Function, Parent::Unit(id(3)))),
        };
        let fallback = CoverRecord { id: id(5), unit_id: Some(id(5)), key: None };
        let units =
            [vec![member, unit(5, Parent::Root)], vec![unit(3, Parent::Root), fallback], vec![]];
        let survey = Survey::new("wp1013-once", 0, &units);
        let shards = survey.shards();
        let (none, owned) = (BTreeMap::new(), BTreeMap::from([(id(9), id(3))]));
        let ask = |ids: &[u8], owners| {
            survey.same(&shards, &ids.iter().map(|&n| id(n)).collect(), owners)
        };
        assert_eq!(ask(&[2], &none).unwrap(), [id(3)], "a parent from another observer");
        assert_eq!(ask(&[2, 3], &none).unwrap(), [id(3)]);
        assert_eq!(ask(&[3, 9], &owned).unwrap(), [id(3)], "owned by a staying unit");
        for (ids, owners, error) in [
            (&[2, 5][..], &none, ErrorKind::Fallback),
            (&[3, 9], &none, ErrorKind::NoUnit),
            (&[2, 9], &owned, ErrorKind::NoUnit),
        ] {
            let message = ask(ids, owners).unwrap_err();
            assert!(message.contains(error.name()), "{message}");
        }

        for index in 0..units.len() {
            survey.lose_blob(index);
        }
        let again = kept(&shards, &BTreeSet::from([id(2)]), &none, &rules());
        assert_eq!(again.unwrap(), [id(3)], "the second read of the records");
        let fresh = survey.same(&survey.shards(), &BTreeSet::from([id(2)]), &none).unwrap_err();
        assert!(fresh.contains("is missing"), "another set reads for itself: {fresh}");
    }

    /// WP-1013: without a stayer nothing is read. A read that fails gives the error of
    /// every call before, for the first observer that has one, and is made again.
    #[test]
    fn a_failed_read_is_not_kept() {
        let units = [vec![unit(1, Parent::Root)], vec![unit(2, Parent::Root)]];
        let survey = Survey::new("wp1013-failed", 0, &units);
        let (none, stayers) = (BTreeMap::new(), BTreeSet::from([id(1)]));
        let shards = survey.shards();
        survey.lose_blob(0);
        survey.lose_blob(1);
        assert_eq!(survey.same(&shards, &BTreeSet::new(), &none), Ok(vec![]));
        let missing = |n: usize| {
            format!(
                "migrate run: declared: /src/{}.cpp: cover records blob {} is missing",
                n + 1,
                survey.blobs[n]
            )
        };
        assert_eq!(survey.same(&shards, &stayers, &none), Err(missing(0)));
        survey.test.store.publish_blob(&encode_survey(&units[0], None)).unwrap();
        assert_eq!(survey.same(&shards, &stayers, &none), Err(missing(1)));
        survey.test.store.publish_blob(&encode_survey(&units[1], None)).unwrap();
        assert_eq!(survey.same(&shards, &stayers, &none), Ok(vec![id(1)]));

        // The other errors of a read: a blob of another form, no records, another shard.
        let mut survey = survey;
        let bad = survey.test.store.publish_blob(b"\x05").unwrap();
        for (blob, words) in [(Some(bad), ""), (None, "cover records are missing from")] {
            survey.expected[1] = Some(survey.publish(1, blob));
            let message = survey.same(&survey.shards(), &stayers, &none).unwrap_err();
            assert!(message.contains("/src/2.cpp: ") && message.contains(words), "{message}");
        }
        survey.expected[1] = Some(id(7));
        let message = survey.same(&survey.shards(), &stayers, &none).unwrap_err();
        assert!(message.contains("the adopted round-0 shard is unavailable"), "{message}");
        survey.expected[1] = None;
        assert_eq!(survey.same(&survey.shards(), &stayers, &none), Ok(vec![id(1)]));
    }

    /// WP-1013: a set never answers with the records of another one, also when it is made
    /// from a set that was read.
    #[test]
    fn every_set_of_shards_has_its_own_covers() {
        let first = Survey::new("wp1013-first", 0, &[vec![unit(1, Parent::Root)]]);
        let nested = vec![unit(1, Parent::Unit(id(2))), unit(2, Parent::Root)];
        let second = Survey::new("wp1013-second", 0, &[nested]);
        let (none, stayers) = (BTreeMap::new(), BTreeSet::from([id(1)]));
        let (a, b) = (first.shards(), second.shards());
        for _ in 0..2 {
            assert_eq!(first.same(&a, &stayers, &none), Ok(vec![id(1)]));
            assert_eq!(second.same(&b, &stayers, &none), Ok(vec![id(2)]));
        }
        let moved = b.with_round(1);
        let message = second.same(&moved, &stayers, &none).unwrap_err();
        assert!(message.contains("unavailable"), "round 1 has no shard: {message}");
        let moved = a.with_observations(first.test.store.root().join("nowhere"));
        assert!(first.same(&moved, &stayers, &none).is_err(), "no observation there");
    }

    /// WP-1013: small record sets of every shape (chains, cycles, parents without a record,
    /// namespaces, fallback keys, several bindings of a unit) against the reference.
    #[test]
    fn covers_are_those_of_the_reference() {
        let mut state = 1013_u64;
        let mut pick = |n: u8| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            u8::try_from((state >> 33) % u64::from(n)).unwrap()
        };
        let kinds =
            [KeyKind::Namespace, KeyKind::Class, KeyKind::Function, KeyKind::Class, KeyKind::Class];
        let (mut answers, mut errors) = (0, 0);
        for _ in 0..400 {
            let mut observers = [BTreeSet::new(), BTreeSet::new()];
            for _ in 0..pick(14) {
                let record = CoverRecord {
                    id: id(pick(8)),
                    unit_id: (pick(5) != 0).then(|| id(pick(8))),
                    key: (pick(9) != 0).then(|| {
                        let parent = match pick(8) {
                            0 | 1 => Parent::Root,
                            2 => Parent::CLinkage,
                            _ => Parent::Unit(id(pick(8))),
                        };
                        (kinds[usize::from(pick(5))], parent)
                    }),
                };
                observers[usize::from(pick(2))].insert(record);
            }
            let bytes = observers.map(|records| encode(&records.into_iter().collect::<Vec<_>>()));
            let mut pre = PreImage::default();
            for bytes in &bytes {
                pre.add(bytes).unwrap();
            }
            let covers = pre.covers();
            for stayer in 0..9 {
                let stayers = BTreeSet::from([id(stayer), id(pick(9))]);
                let owners = BTreeMap::from([(id(pick(9)), id(pick(9)))]);
                let mut pre = reference::PreImage::default();
                for bytes in &bytes {
                    pre.add(bytes, &stayers).unwrap();
                }
                let before = pre.kept(&stayers, &owners, &rules());
                let now = covers.kept(&stayers, &owners, &rules());
                match (now, before) {
                    (Ok(now), Ok(before)) => {
                        assert_eq!(now, before);
                        answers += 1;
                    }
                    (Err(Failure::Input(now)), Err(Failure::Input(before))) => {
                        assert_eq!(now, before);
                        errors += 1;
                    }
                    (now, before) => panic!("{now:?} is not {before:?}"),
                }
            }
        }
        assert!(answers > 500 && errors > 500, "{answers} answers, {errors} errors");
    }
}
