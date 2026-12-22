//! The final census describes the published image. Round attempts remain
//! useful for pin diagnostics even when all their writes are withheld.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::migrate::{
    FACT_KIND_OWNERSHIP, FactBlob, MigrateRule, OwnershipFact, local_unit_key,
};
use slip_model::{Digest, Shard, Status};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, FoldOutput};

use super::{
    EditSet, Failure, Result, RoundSummary, Value, json_obj, json_u64, map_to_json, moved_pct_json,
};

/// Subjects on the actual writes, independent of the subject table, votes
/// and exemptions. Other subjects may legitimately receive writes too.
pub(super) fn check_mover_writes(movers: &[Digest], set: &EditSet) -> Result<()> {
    let written: BTreeSet<_> = set
        .edits
        .iter()
        .flat_map(|e| &e.subjects)
        .chain(set.insertions.edits.iter().flat_map(|e| &e.subjects))
        .copied()
        .collect();
    let covered = movers.iter().filter(|id| written.contains(*id)).count();
    if covered != movers.len() {
        return Err(Failure::Input(format!(
            "migrate run: internal error: {} reported movers, {covered} covered by final writes ({} distinct write subjects)",
            movers.len(),
            written.len()
        )));
    }
    Ok(())
}

/// Only needed on a fold error. Count the same owned units as the fold
/// from available survey evidence, once per key (file-scoped for locals).
/// A reader which never supplied valid facts contributes no invented keys.
fn survey_units(
    shards: &dyn Shards,
    blobs: &dyn BlobStore,
    rule: &MigrateRule,
) -> BTreeSet<Digest> {
    let mut ids = BTreeSet::new();
    for i in 0..shards.len() {
        if let Ok(Some(bytes)) = shards.open(i)
            && let Ok(s) = Shard::from_bytes(&bytes)
            && s.observer == shards.observer(i)
            && s.outcome.status == Status::Ok
            && let Some(facts) = s.facts
            && facts.rule == *rule
        {
            ids.extend(facts.blobs);
        }
    }
    let mut keys = BTreeMap::<Digest, (bool, bool)>::new();
    for id in ids {
        let Ok(Some(bytes)) = blobs.get(&id) else { continue };
        if slip_model::hash::content_digest(&bytes) != id {
            continue;
        }
        let Ok(blob) = FactBlob::from_bytes(&bytes) else { continue };
        for row in blob.rows.iter().filter(|r| r.kind == FACT_KIND_OWNERSHIP) {
            let Ok(fact) = OwnershipFact::from_bytes(&row.payload) else { continue };
            for (k, ent) in fact
                .entities
                .iter()
                .map(|e| (e.key, e))
                .chain(fact.local.iter().map(|e| (local_unit_key(&e.key, &blob.file), e)))
            {
                let (owned, unit) = keys.entry(k).or_default();
                *owned |= !ent.dependency;
                *unit |= ent.is_unit;
            }
        }
    }
    keys.into_iter().filter_map(|(k, (owned, unit))| (owned && unit).then_some(k)).collect()
}

pub(super) struct Unpublished<'a> {
    pub(super) owned: BTreeSet<Digest>,
    pub(super) stop: &'a str,
}

impl<'a> Unpublished<'a> {
    pub(super) fn new(
        stop: &'a str,
        fold: Option<&FoldOutput>,
        shards: &dyn Shards,
        blobs: &dyn BlobStore,
        rule: &MigrateRule,
    ) -> Self {
        let owned = fold.map_or_else(
            || survey_units(shards, blobs, rule),
            |f| f.mover_units.iter().chain(&f.stayer_units).copied().collect(),
        );
        Self { owned, stop }
    }

    pub(super) fn project(&self, last: &mut RoundSummary, attempted: Option<StayerCensus>) {
        last.attempted = attempted;
        last.movers = 0;
        last.stayers = self.owned.len() as u64;
    }

    pub(super) fn census(&self, fold: Option<&FoldOutput>) -> StayerCensus {
        let stayers = self.owned.len() as u64;
        StayerCensus {
            written: fold
                .and_then(|f| f.physical.as_ref())
                .map(|t| t.census(&[], &self.owned.iter().copied().collect::<Vec<_>>())),
            movers: 0,
            stayers,
            by_rule: BTreeMap::from([(format!("stop:{}", self.stop), stayers)]),
            pinned: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct StayerCensus {
    pub(super) written: Option<(u64, u64)>,
    pub(super) movers: u64,
    pub(super) stayers: u64,
    pub(super) by_rule: BTreeMap<String, u64>,
    pub(super) pinned: BTreeMap<String, u64>,
}

impl StayerCensus {
    pub(super) fn json(&self) -> Value {
        let mut fields = vec![
            ("movers", json_u64(self.movers)),
            ("stayers", json_u64(self.stayers)),
            ("moved_pct", moved_pct_json(self.movers, self.stayers)),
            ("by_rule", map_to_json(&self.by_rule)),
            ("pinned_by_class", map_to_json(&self.pinned)),
        ];
        if let Some((yes, no)) = self.written {
            fields.push((
                "written_declarations",
                json_obj(vec![
                    ("movers", json_u64(yes)),
                    ("stayers", json_u64(no)),
                    ("moved_pct", moved_pct_json(yes, no)),
                ]),
            ));
        }
        json_obj(fields)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::edits::{Piece, Side, TokenRange, tiers};
    use slip_model::editset::InsertEdit;

    #[test]
    fn wp496_mover_must_be_on_a_write_even_when_the_counts_agree() {
        let json = slip_model::json::parse(include_bytes!(
            "../../../slip_model/tests/golden/editset.json"
        ))
        .unwrap();
        let mut set = EditSet::from_json(&json).unwrap();
        let replace = set.edits[0].subjects[0];
        let insert = slip_model::hash::content_digest(b"insertion");
        let absent = slip_model::hash::content_digest(b"unwritten");
        set.edits.truncate(1);
        set.edits[0].subjects = vec![replace];
        set.insertions.edits = vec![InsertEdit {
            file: 0,
            at: 1,
            side: Side::After,
            rank: 0,
            token: TokenRange { lo: 0, hi: 1 },
            pieces: vec![Piece::Literal(b"ns".to_vec())],
            subjects: vec![insert],
            tiers: tiers::T0,
            macro_site: None,
            notes: vec![],
            observers: 1,
            votes: 1,
            first: vec![],
        }];
        check_mover_writes(&[insert, replace], &set).unwrap();
        check_mover_writes(&[insert], &set).unwrap();
        set.subjects[0].id = absent;
        let Err(Failure::Input(message)) = check_mover_writes(&[replace, absent], &set) else {
            panic!("the subject table is not a write");
        };
        assert!(message.contains("internal error: 2 reported movers, 1 covered"), "{message}");
    }

    // These stops can withhold an already reduced set. Neither the state
    // of that set nor the stop label can authorize a moved count.
    fn withheld(stop: &str) {
        let stopped = Unpublished { owned: BTreeSet::from([Digest([1; 32])]), stop };
        let mut last =
            RoundSummary { movers: 1, stop_reason: stop.into(), ..RoundSummary::default() };
        let attempted = StayerCensus {
            written: None,
            movers: 1,
            stayers: 0,
            by_rule: BTreeMap::new(),
            pinned: BTreeMap::new(),
        };
        stopped.project(&mut last, Some(attempted));
        assert_eq!((last.movers, last.stayers), (0, 1));
        assert_eq!(stopped.census(None).by_rule[&format!("stop:{stop}")], 1);
        assert_eq!(super::super::PinBudget::of(&[last]).budget, 1);
    }

    #[test]
    fn wp496_stuck() {
        withheld("stuck");
    }
    #[test]
    fn wp496_verify_rejected() {
        withheld("verify_rejected");
    }
    #[test]
    fn wp496_rq_unemitted_without_publication() {
        withheld("rq_unemitted");
    }
}
