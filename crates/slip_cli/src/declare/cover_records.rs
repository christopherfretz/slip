//! The round-0 pre-image records that `migrate run --declared` uses
//! (`spec/landed/migrate/WP-322.md`).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use slip_digest::records::CoverRecord;
use slip_exec::store::Store;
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

/// Both maps use untouched values of the unruled records. Keep bindings
/// only for the fold's requested unit IDs, and merge parent keys before
/// following any chain because a parent can come from another observer.
#[derive(Default)]
struct PreImage {
    keys: HashMap<Digest, (KeyKind, Parent)>,
    bindings: HashMap<Digest, (Digest, bool)>,
}

impl PreImage {
    fn add(&mut self, bytes: &[u8], stayers: &BTreeSet<Digest>) -> std::result::Result<(), Error> {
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
    fn kept(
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
                    return Err(declare_error(unit_fallback(&id.to_string(), "pre-images")));
                }
                None if owners.get(id).is_some_and(|unit| stayers.contains(unit)) => continue,
                None => return Err(declare_error(unit_missing(&id.to_string(), "pre-images"))),
            };
            let covered = cover(key, self.keys.len(), |key| self.keys.get(&key).copied()).0;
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

pub(crate) fn kept(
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
                shards.observer_file(index).unwrap_or_else(|| shards.observer(index).to_string())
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
        let graph = shard
            .made_by
            .and_then(|made| made.cover_records)
            .ok_or_else(|| input("cover records are missing from the round-0 shard".to_owned()))?;
        let contents = store
            .read_blob(&graph)
            .map_err(|e| input(e.to_string()))?
            .ok_or_else(|| input(format!("cover records blob {graph} is missing")))?;
        let records = Decoder::new(&contents).bytes().map_err(|e| input(e.to_string()))?;
        pre.add(records, stayers).map_err(|e| input(e.to_string()))?;
    }
    pre.kept(stayers, owners, rules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::migrate::MigrateRule;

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
        records.add(&encode(&[member]), &stayers).unwrap();
        records
            .add(
                &encode(&[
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
                ]),
                &stayers,
            )
            .unwrap();
        assert_eq!(records.kept(&stayers, &BTreeMap::new(), &rules()).unwrap(), [parent, unfit]);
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
            pre.add(&encode(&records), &stayers).unwrap();
            let Err(Failure::Input(message)) = pre.kept(&stayers, &BTreeMap::new(), &rules())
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
            pre.add(&encode(records), stayers).unwrap();
            pre.kept(stayers, owners, &rules())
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
}
