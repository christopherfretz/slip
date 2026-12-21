//! WP-471. A comparison can invalidate the preceding choice. Retain just
//! that transition, and never attribute a refutation by diagnostic text.
use super::*;
use slip_model::migrate::{RouteKind, UnitRef};
use slip_reduce::fold::Physical;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum Source {
    Site(Site),
    Unit(Digest),
}

impl Source {
    pub(super) fn json(&self) -> Value {
        match self {
            Self::Site(at) => blame::location(at),
            Self::Unit(key) => json_obj(vec![("unit", Value::Str(key.to_string()))]),
        }
    }
}

pub(super) struct Impact {
    pub source: Source,
    pub kind: &'static str,
    pub keys: BTreeSet<Digest>,
}

#[derive(Clone, Default)]
pub(super) struct Batch {
    pub failures: BTreeMap<Site, &'static str>,
    pub units: BTreeMap<Digest, &'static str>,
    pub limit: bool,
    pub evidence_round: Option<u64>,
}

// Only restore mutable choices. Comparison evidence belongs to the image
// that was actually judged and remains in the per-pass report.
struct Before {
    ladders: Ladders,
    pins: BTreeSet<Digest>,
    shared_writes: BTreeSet<Digest>,
    trials: Trials,
    evidence: usize,
    explain: usize,
    batch: Batch,
}

#[derive(Default)]
pub(super) struct Transition {
    before: Option<Before>,
    confirmed: BTreeSet<Site>,
}

pub(super) fn participants(ladders: &Ladders, table: &Physical, at: &Site) -> BTreeSet<Digest> {
    let mut keys = ladders.sites[at].subjects.clone();
    if let Some(unit) = ladders.sites[at].unit {
        for peer in &ladders.units[&unit] {
            keys.extend(&ladders.sites[peer].subjects);
        }
    }
    if let Site::Range(r) = at
        && let Some(rows) = table.lookups.get(&r.path)
    {
        let mut add = |u: &UnitRef| {
            if let UnitRef::Keyed(key) = u {
                keys.insert(*key);
            }
        };
        for row in rows.range(r.lo..r.hi).flat_map(|(_, rows)| rows) {
            if let Some(holder) = &row.holder {
                add(holder);
            }
            for route in &row.routes {
                add(&route.found);
                if let RouteKind::AdlNs { bringers } = &route.kind {
                    for b in bringers {
                        add(b);
                    }
                }
            }
        }
    }
    keys
}

impl Transition {
    pub fn compare(
        &mut self,
        p: &mut Projection,
        failures: &BTreeMap<Site, &'static str>,
        table: &Physical,
        choosing: bool,
    ) -> Option<Batch> {
        let mut undo = BTreeSet::new();
        let mut rows = Vec::new();
        let mut implicated = BTreeSet::new();
        for at in failures.keys().filter(|at| self.confirmed.contains(*at)) {
            let keys = participants(&p.ladders, table, at);
            let mut links = Vec::new();
            for impact in &p.impacts {
                for key in keys.intersection(&impact.keys) {
                    implicated.insert(*key);
                    undo.insert((impact.source.clone(), impact.kind));
                    links.push(json_obj(vec![
                        ("key", Value::Str(key.to_string())),
                        ("source", impact.source.json()),
                        ("kind", Value::Str(impact.kind.into())),
                    ]));
                }
            }
            rows.push(json_obj(vec![("site", blame::location(at)), ("pins", Value::Array(links))]));
        }
        p.impacts.clear();
        let rollback = choosing && !undo.is_empty() && self.before.is_some();
        // A replay applies its replacement to the restored image. Keep
        // that image's confirmations across every discarded choice.
        if !rollback {
            self.confirmed = p
                .checked_slots
                .iter()
                .filter(|&(at, answer)| {
                    *answer == SiteAnswer::Confirmed && !failures.contains_key(at)
                })
                .map(|(at, _)| at.clone())
                .collect();
        }
        if let Some(Value::Object(pass)) = p.blame.last_mut() {
            pass.extend([
                ("sites_newly_refuted".into(), json_u64(rows.len() as u64)),
                ("newly_refuted".into(), Value::Array(rows)),
                ("implicated_pins".into(), json_u64(implicated.len() as u64)),
                ("undone_repairs".into(), json_u64(if rollback { undo.len() as u64 } else { 0 })),
            ]);
        }
        let before = self.before.take()?;
        if !rollback {
            return None;
        }
        for (at, &why) in failures {
            let rung = p.ladders.sites[at].number();
            p.history.entry(at.clone()).or_default().push((p.last_round, rung, why));
        }
        if let Some(round) = before.batch.evidence_round {
            p.trace.ledger.audit.rollback(round);
        }
        p.restored = true;
        p.ladders = before.ladders;
        p.pins = before.pins;
        p.shared_writes = before.shared_writes;
        p.trials = before.trials;
        p.evidence.truncate(before.evidence);
        p.explain.truncate(before.explain);
        for (source, kind) in undo {
            match source {
                Source::Site(at) => p.trials.advance_past(&at, kind),
                Source::Unit(key) => {
                    p.exhausted_units.insert(key);
                }
            }
        }
        Some(before.batch)
    }

    pub fn apply(
        &mut self,
        p: &mut Projection,
        batch: &Batch,
        round: u64,
        context: Context<'_>,
        movers: &BTreeSet<Digest>,
    ) -> bool {
        let snapshot = (!p.deferred_units.is_empty()
            || !p.deferred_sites.is_empty()
            || !batch.units.is_empty()
            || batch.failures.keys().any(|at| {
                let l = &p.ladders.sites[at];
                l.unit.is_some() || l.number() == 0
            }))
        .then(|| Before {
            ladders: p.ladders.clone(),
            pins: p.pins.clone(),
            shared_writes: p.shared_writes.clone(),
            trials: p.trials.clone(),
            evidence: p.evidence.len(),
            explain: p.explain.len(),
            batch: batch.clone(),
        });
        let old_pins = p.evidence.len();
        let old_repairs = p.trials.records.len();
        // A replay is a new choice, not a second observation of the
        // preceding failures. Link it to the original comparison.
        let evidence_round = batch.evidence_round.unwrap_or(round);
        let replay = evidence_round != round;
        let history = replay.then(|| std::mem::take(&mut p.history));
        p.trace.ledger.audit.replay = Some(evidence_round);
        let site = p.step(&batch.failures, round, batch.limit, movers, Some(context));
        let unit = p.offer_units(&batch.units, round, evidence_round, context, movers);
        if unit {
            p.undo_pinned(round, &BTreeMap::new(), BTreeMap::new());
            p.hold_ties(context.table, movers, round);
        }
        if site && !batch.limit && !batch.failures.is_empty() {
            let live = movers
                .difference(&p.pins)
                .filter(|k| !p.shared_writes.contains(k))
                .copied()
                .collect();
            p.skip_known(context.table, &live, batch.failures.keys());
        }
        p.trace.ledger.audit.replay = None;
        if let Some(history) = history {
            p.history = history;
            for item in
                p.evidence[old_pins..].iter_mut().chain(&mut p.trials.records[old_repairs..])
            {
                if let Value::Object(fields) = item {
                    fields.push(("evidence_round".into(), json_u64(evidence_round)));
                }
            }
        }
        p.steps += u64::from(unit && !site);
        if let Some(before) = snapshot
            && before.pins != p.pins
        {
            for impact in &mut p.impacts {
                impact.keys.retain(|k| !before.pins.contains(k));
            }
            self.before = Some(before);
        } else {
            p.impacts.clear();
        }
        p.summarize(old_pins, old_repairs);
        unit || site
    }
}

impl Projection {
    pub(super) fn summarize(&mut self, old_pins: usize, old_repairs: usize) {
        fn counts(rows: &[Value], field: &str) -> Value {
            let mut values = BTreeMap::new();
            for row in rows {
                if let Some(key) = row.get(field).and_then(Value::as_str) {
                    *values.entry(key.to_owned()).or_default() += 1;
                }
            }
            map_to_json(&values)
        }
        let pins = &self.evidence[old_pins..];
        let repairs = &self.trials.records[old_repairs..];
        if let Some(Value::Object(pass)) = self.blame.last_mut() {
            pass.extend([
                ("repairs".into(), counts(repairs, "kind")),
                ("pins_by_repair".into(), counts(pins, "repair")),
                ("pins_by_reason".into(), counts(pins, "reason")),
                ("pins".into(), Value::Array(pins.to_vec())),
                ("attempts".into(), Value::Array(repairs.to_vec())),
            ]);
        }
    }
}
