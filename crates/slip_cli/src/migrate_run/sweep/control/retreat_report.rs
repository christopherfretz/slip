//! Costs belong to the withdrawal attempted against the forward control.
//! Shared files and physical ties are charged to every reader that required
//! them. The aggregate comes from the single joint reset, never a row sum.
use super::{
    BTreeMap, BTreeSet, Control, Digest, Physical, Projection, ResultOfPass, Value, census,
    json_obj, json_u64,
};
use crate::migrate_run::moved_pct_json;
use std::io::Write;

#[derive(Default)]
pub(super) struct Report {
    control: Option<Value>,
    pub(super) pins: Vec<Value>,
    tier3: Option<Value>,
    kept: Option<Value>,
    offers: BTreeMap<super::Delta, Vec<Value>>,
    tried: Vec<Value>,
    sites: Vec<Value>,
}

fn movement(moved: usize, owned: &BTreeSet<Digest>) -> Value {
    let movers = moved as u64;
    let stayers = (owned.len() - moved) as u64;
    json_obj(vec![
        ("movers", json_u64(movers)),
        ("stayers", json_u64(stayers)),
        ("moved_pct", moved_pct_json(movers, stayers)),
    ])
}

fn path(bytes: &[u8]) -> Value {
    Value::Str(String::from_utf8_lossy(bytes).into_owned())
}

fn cost(files: &[&[u8]], entities: &BTreeSet<Digest>, writes: u64) -> Vec<(&'static str, Value)> {
    vec![
        ("files", Value::Array(files.iter().map(|f| path(f)).collect())),
        ("entities", Value::Array(entities.iter().map(|k| Value::Str(k.to_string())).collect())),
        ("writes", json_u64(writes)),
    ]
}

impl Report {
    pub(super) fn offer(
        &mut self,
        d: &super::Delta,
        at: &super::Site,
        slot: &super::Site,
        text: &str,
        readers: &BTreeMap<[u8; 32], BTreeSet<[u8; 32]>>,
    ) {
        for &id in readers.keys() {
            self.offers.entry(d.clone()).or_default().push(json_obj(vec![
                ("observer", Value::Str(Digest(id).to_string())),
                ("site", super::blame::location(at)),
                ("insertion", super::blame::location(slot)),
                ("text", Value::Str(text.to_owned())),
            ]));
        }
    }

    pub(super) fn reset(&mut self, units: &[super::Unit]) {
        self.tier3 = None;
        self.tried = units
            .iter()
            .flat_map(|u| &u.deltas)
            .filter_map(|d| self.offers.get(d))
            .flatten()
            .cloned()
            .collect();
    }

    pub(super) fn keep(&mut self) {
        self.kept = self.tier3.take();
        self.sites = std::mem::take(&mut self.tried);
    }

    pub(super) fn begin(&mut self, c: &Control, owned: &BTreeSet<Digest>) {
        self.control.get_or_insert_with(|| {
            // Reconcile uses the uncapped placement evidence for applied
            // keys. Span and rung history only explain the other side.
            let mut census = census::Census::default();
            if !c.image.unchanged {
                census.reconcile(
                    &c.judgment.evidence.evidence,
                    owned,
                    &super::Ladders::default(),
                    &BTreeMap::new(),
                );
            }
            movement(census.applied.len(), owned)
        });
    }

    pub(super) fn tier3(
        &mut self,
        c: &Control,
        p: &mut Projection,
        table: &Physical,
        movers: &BTreeSet<Digest>,
    ) {
        let w = &mut p.withdrawal;
        let selected = w.cost_files.take().unwrap_or_default();
        let files: Vec<_> = selected.keys().map(Vec::as_slice).collect();
        let writes =
            w.events.last().and_then(|r| r.get("writes")).and_then(Value::as_u64).unwrap_or(0);
        let mut fields = cost(&files, &w.entities, writes);
        let mut readers = Vec::new();
        let mut scratch = None;
        for (&observer, row) in &w.readers {
            let inputs: Vec<_> = selected
                .iter()
                .filter(|(_, ids)| ids.contains(&observer))
                .map(|(f, _)| f.as_slice())
                .collect();
            let mut reader = if inputs.is_empty() {
                cost(&[], &BTreeSet::new(), 0)
            } else if inputs.len() == files.len() {
                cost(&files, &w.entities, writes)
            } else {
                // Only a proper subset needs another closure. Use the same
                // physical groups and trial origins, never another judgment.
                let copy = scratch.get_or_insert_with(|| {
                    let mut q = Projection::default();
                    q.survey.openings.clone_from(&p.survey.openings);
                    c.judgment.evidence.frame.restore(&mut q);
                    q
                });
                let subset = inputs.iter().map(|&f| (f, BTreeSet::from([observer]))).collect();
                let (keys, removed, _) = copy.close_writes(&subset, table, movers, BTreeSet::new());
                let (halves, _) = copy.trials.settle_openings(&mut copy.ladders);
                // Undo only the reporting copy's resets before the next reader.
                let base = &c.judgment.evidence.frame;
                for (at, ladder) in &mut copy.ladders.sites {
                    if ladder.number() == 0
                        && let Some(original) =
                            base.ladders.sites.get(at).or_else(|| base.initial.as_ref()?.get(at))
                        && original.number() != 0
                    {
                        ladder.clone_from(original);
                    }
                }
                copy.trials.clone_from(&base.trials);
                cost(&inputs, &keys, (removed + halves) as u64)
            };
            reader.extend([
                ("observer", Value::Str(observer.to_string())),
                ("main", path(&row.failure.main_file)),
                ("tier", json_u64(3)),
            ]);
            readers.push(json_obj(reader));
        }
        fields.push(("readers", Value::Array(readers)));
        self.tier3 = Some(json_obj(fields));
    }

    pub(super) fn finish(self, report: &mut Value, pass: &ResultOfPass, owned: &BTreeSet<Digest>) {
        let Value::Object(fields) = report else { return };
        let published = pass.winner.is_some();
        let moved = if published { pass.census.applied.len() } else { 0 };
        let mut tier3 = if published { self.kept } else { self.tier3.or(self.kept) }
            .unwrap_or_else(|| {
                let mut empty = cost(&[], &BTreeSet::new(), 0);
                empty.push(("readers", Value::Array(Vec::new())));
                json_obj(empty)
            });
        if let Value::Object(rows) = &mut tier3 {
            rows.push(("kept".into(), Value::Bool(published && pass.withdrawal_start.is_some())));
        }
        let retreat = json_obj(vec![
            ("control", self.control.unwrap_or(Value::Null)),
            ("published", movement(moved, owned)),
            ("published_image", Value::Bool(published)),
            ("tier1", Value::Array(self.sites)),
            ("tier2", Value::Array(self.pins)),
            ("tier3", tier3),
        ]);
        fields.push(("retreat".into(), retreat));
    }
}

fn rows<'a>(value: &'a Value, field: &str) -> &'a [Value] {
    value.get(field).and_then(Value::as_array).unwrap_or_default()
}

fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn count(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or_default()
}

pub(in crate::migrate_run) fn text(out: &mut dyn Write, report: &Value) {
    let Some(retreat) = report.get("retreat") else { return };
    for name in ["control", "published"] {
        let Some(image) = retreat.get(name) else { continue };
        let pct = match image.get("moved_pct") {
            Some(Value::Float(p)) => format!("{p:.1}%"),
            _ => "n/a".to_owned(),
        };
        let _ = writeln!(
            out,
            "retreat {name} movers={} stayers={} moved={pct}",
            count(image, "movers"),
            count(image, "stayers")
        );
    }
    for row in rows(retreat, "tier1") {
        if let Some(site) = row.get("site") {
            let _ = writeln!(
                out,
                "retreat tier=1 observer={} site={}..{}..{} import={}",
                field(row, "observer"),
                field(site, "path"),
                count(site, "lo"),
                count(site, "hi"),
                field(row, "text")
            );
        }
    }
    for row in rows(retreat, "tier2") {
        let _ = writeln!(
            out,
            "retreat tier=2 decision={} keys={} cap={} requesters={} regressed={} not_reapplied={}",
            field(row, "decision"),
            count(row, "size"),
            count(row, "cap"),
            rows(row, "requesters").len(),
            rows(row, "regressed").len(),
            rows(row, "not_reapplied").len()
        );
    }
    if let Some(tier) = retreat.get("tier3") {
        let kept = tier.get("kept").and_then(Value::as_bool).unwrap_or(false);
        let _ = writeln!(
            out,
            "retreat tier=3 kept={kept} readers={} entities={} writes={}",
            rows(tier, "readers").len(),
            rows(tier, "entities").len(),
            count(tier, "writes")
        );
        for row in rows(tier, "readers") {
            let _ = writeln!(
                out,
                "retreat tier=3 observer={} main={} entities={} writes={}",
                field(row, "observer"),
                field(row, "main"),
                rows(row, "entities").len(),
                count(row, "writes")
            );
            for key in ["files", "entities"] {
                for item in rows(row, key).iter().filter_map(Value::as_str) {
                    let _ = writeln!(out, "  {key} {item}");
                }
            }
        }
    }
    for unit in rows(report, "units") {
        for decision in rows(unit, "history") {
            if field(decision, "state") == "declined" {
                let _ = writeln!(
                    out,
                    "declined unit={} reason={}",
                    field(unit, "id"),
                    field(decision, "reason")
                );
            }
        }
    }
}
