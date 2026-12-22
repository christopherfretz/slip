//! A pin changes the planner's input. Keep exactly the last accepted
//! comparison while the outer loop builds the map for the next trial.
use super::*;
use protocol::Driver as _;
type Keys = BTreeSet<Digest>;
type Readers = BTreeSet<protocol::Digest>;
type Search = protocol::Outcome<Prepared, Measured>;

#[derive(Default)]
pub(super) struct Generated {
    files: BTreeSet<Vec<u8>>,
    openings: BTreeSet<String>,
}

impl Generated {
    // A failed lookup may have a caret but no attributed spelling site.
    // Keep the actual first opening in this reader, never a diagnostic string.
    pub(super) fn record(
        diagnostics: &crate::verify_diagnostics::Diagnostics,
        survey: &blame::Survey,
    ) -> BTreeMap<protocol::Digest, Self> {
        let mut records = BTreeMap::new();
        for (id, unit) in diagnostics {
            let mut record = Self::default();
            for site in unit.diagnostics.iter().flat_map(|d| &d.sites) {
                if site.kind == crate::verify_diagnostics::Kind::Caret
                    && survey.generated.contains_key(&site.file.path)
                {
                    record.files.insert(site.file.path.clone());
                }
            }
            for (name, (file, _)) in &unit.openings {
                if survey.generated.contains_key(file) {
                    record.openings.insert(name.clone());
                }
            }
            if !record.files.is_empty() || !record.openings.is_empty() {
                records.insert(id.0, record);
            }
        }
        records
    }
}

#[derive(Default, Clone)]
struct Family {
    keys: Keys,
    requesters: Readers,
    causes: BTreeSet<&'static str>,
    grown: bool,
}

#[derive(Default)]
pub(super) struct Queue {
    cap: u64,
    original: Keys,
    atomic: Vec<Keys>,
    kept: Keys,
    pending: Vec<Vec<Family>>,
    tried: BTreeSet<Keys>,
    restoring: bool,
}

pub(in crate::migrate_run::sweep) struct Paused {
    search: Search,
    changes: BTreeMap<Delta, Change>,
    report: retreat_report::Report,
    queue: Queue,
    directive_forms: new_only::Forms,
}

pub(super) enum Next {
    Replan(Box<Search>, Keys),
    Finish(Box<Search>),
}

impl Queue {
    pub(super) fn target(&self) -> Option<Keys> {
        let batch = self.pending.last()?;
        Some(
            self.kept
                .iter()
                .copied()
                .chain(batch.iter().flat_map(|f| f.keys.iter().copied()))
                .collect(),
        )
    }

    fn candidates(&self, table: &Physical, requested: BTreeMap<Keys, Family>) -> Vec<Family> {
        let mut unique = BTreeMap::<Keys, Family>::new();
        for (seeds, request) in requested {
            let keys = table.pin_family(&seeds, &self.original, &self.atomic);
            if keys.is_empty() {
                continue;
            }
            let f = unique.entry(keys.clone()).or_default();
            f.keys = keys;
            f.requesters.extend(request.requesters);
            f.causes.extend(request.causes);
        }
        unique.into_values().collect()
    }
}

fn list(keys: &Keys) -> Value {
    Value::Array(keys.iter().map(|k| Value::Str(k.to_string())).collect())
}
fn readers(ids: &Readers) -> Value {
    list(&ids.iter().copied().map(Digest).collect())
}
impl Family {
    fn event(
        &self,
        decision: &str,
        cap: u64,
        round: Option<u64>,
        lost: &BTreeSet<protocol::UnitId>,
        regressed: &Readers,
    ) -> Value {
        json_obj(vec![
            ("keys", list(&self.keys)),
            ("size", json_u64(self.keys.len() as u64)),
            ("cap", json_u64(cap)),
            ("requesters", readers(&self.requesters)),
            ("causes", Value::Array(self.causes.iter().map(|s| Value::Str((*s).into())).collect())),
            ("grown", Value::Bool(self.grown)),
            ("decision", Value::Str(decision.into())),
            ("verify_round", round.map_or(Value::Null, json_u64)),
            ("regressed", readers(regressed)),
            ("not_reapplied", Value::Array(lost.iter().map(protocol::unit_id).collect())),
        ])
    }
}

impl Engine<'_, '_> {
    fn subjects(
        &self,
        answer: &protocol::Judgment<Measured>,
        failed: &Readers,
    ) -> BTreeMap<Keys, Family> {
        let mut requests = BTreeMap::<Keys, Family>::new();
        for (at, rows) in &answer.evidence.requests {
            let readers: Readers = rows.keys().filter(|id| failed.contains(*id)).copied().collect();
            if readers.is_empty() || !self.p.ladders.sites.contains_key(at) {
                continue;
            }
            let keys = self.p.repair_subjects(at, &self.movers);
            if let Site::Range(r) = at
                && let Some(tie) =
                    self.context
                        .table
                        .smallest_tie(&r.path, r.lo, r.hi, &keys, &|k| !self.movers.contains(k))
            {
                let request = requests.entry(tie.into_iter().collect()).or_default();
                request.requesters.extend(readers);
                request.causes.insert("co_location");
                continue;
            }
            if keys.is_empty() {
                continue;
            }
            let req = requests.entry(keys).or_default();
            req.requesters.extend(readers);
            req.causes.insert("refuted_site");
        }
        for (key, ids) in &answer.evidence.unit_votes {
            let readers: Readers =
                ids.iter().map(|id| id.0).filter(|id| failed.contains(id)).collect();
            if !readers.is_empty() && self.movers.contains(key) {
                let req = requests.entry(Keys::from([*key])).or_default();
                req.requesters.extend(readers);
                req.causes.insert("declaration");
            }
        }
        requests
    }

    // Uneditable definitions retain their original lookup context.
    // Select families by recorded units or an actual namespace opening.
    // A written qualifier on its own is not an opening.
    fn generated_requests(
        &self,
        answer: &protocol::Judgment<Measured>,
        failed: &Readers,
        requests: &mut BTreeMap<Keys, Family>,
    ) {
        let inventory = &self.p.survey.generated;
        let names = &self.context.table.names;
        let rule = self.context.rule;
        for id in failed {
            let inputs = &answer.readers[id].inputs;
            let mut sites: BTreeSet<_> = answer
                .evidence
                .requests
                .iter()
                .filter_map(|(s, rows)| {
                    let Site::Range(r) = s else { return None };
                    (rows.contains_key(id) && inventory.contains_key(&r.path)).then_some(&r.path)
                })
                .collect();
            let record = answer.evidence.generated.get(id);
            if let Some(r) = record {
                sites.extend(r.files.iter().filter(|p| inputs.contains(*p)));
            }
            for path in sites {
                let generated = &inventory[path];
                let mut keys: Keys =
                    generated.declarations.intersection(&self.movers).copied().collect();
                let paths: BTreeSet<_> = generated
                    .declarations
                    .iter()
                    .filter_map(|k| names.get(k).map(|(ns, _)| ns))
                    .collect();
                for key in generated.referenced.intersection(&self.movers) {
                    if names.get(key).is_some_and(|(ns, _)| paths.contains(ns)) {
                        keys.insert(*key);
                    }
                }
                if !keys.is_empty() {
                    let req = requests.entry(keys).or_default();
                    req.causes.insert("uneditable_declaration");
                    req.requesters.insert(*id);
                }
                let mut openings: BTreeSet<_> = inputs
                    .iter()
                    .filter_map(|file| inventory.get(file))
                    .flat_map(|g| &g.openings)
                    .map(Vec::as_slice)
                    .collect();
                if let Some(record) = record {
                    for key in generated.declarations.union(&generated.referenced) {
                        if let Some((ns, _)) = names.get(key) {
                            for n in rule.from.len() + 1..=ns.len() {
                                if record.openings.contains(
                                    &slip_model::migrate::MigrateRule::format_path(&ns[..n]),
                                ) {
                                    openings.insert(&ns[..n]);
                                }
                            }
                        }
                    }
                }
                for opening in openings {
                    if opening.len() <= rule.from.len() || !opening.starts_with(&rule.from) {
                        continue;
                    }
                    if !generated
                        .declarations
                        .union(&generated.referenced)
                        .any(|key| names.get(key).is_some_and(|(ns, _)| ns.starts_with(opening)))
                    {
                        continue;
                    }
                    let family: Keys = names
                        .iter()
                        .filter_map(|(k, (ns, _))| {
                            (ns.starts_with(opening) && self.movers.contains(k)).then_some(*k)
                        })
                        .collect();
                    if !family.is_empty() {
                        let req = requests.entry(family).or_default();
                        req.causes.insert("uneditable_namespace_opening");
                        req.requesters.insert(*id);
                    }
                }
            }
        }
    }

    pub(super) fn start_pins(&mut self, answer: &protocol::Judgment<Measured>) -> bool {
        if !answer.evidence.verdict.missing.is_empty()
            || !answer.evidence.verdict.no_pre_image.is_empty()
        {
            return false;
        }
        let rejected =
            answer.readers.iter().filter_map(|(id, r)| (!r.accepted).then_some(*id)).collect();
        answer.evidence.frame.restore(self.p);
        let mut requests = self.subjects(answer, &rejected);
        self.generated_requests(answer, &rejected, &mut requests);
        let args = self.basis.args;
        self.pins.cap = args
            .retreat_pin_cap
            .unwrap_or(self.owned.len() as u64 / 100)
            .min(args.max_pins.unwrap_or(u64::MAX));
        self.pins.original = self.movers.clone();
        let l = &self.p.ladders;
        self.pins.atomic = l
            .units
            .values()
            .filter(|g| g.iter().any(|s| l.sites[s].number() != 0))
            .map(|g| g.iter().flat_map(|s| l.sites[s].subjects.iter().copied()).collect())
            .collect();
        let batch = self
            .pins
            .candidates(self.context.table, requests)
            .into_iter()
            .filter(|f| {
                if f.keys.len() as u64 <= self.pins.cap {
                    return true;
                }
                self.retreat_report.pins.push(f.event(
                    "closure_over_cap",
                    self.pins.cap,
                    None,
                    &BTreeSet::new(),
                    &Readers::new(),
                ));
                false
            })
            .collect::<Vec<_>>();
        if batch.is_empty() {
            return false;
        }
        self.pins.pending.push(batch);
        true
    }

    pub(super) fn pause(self, search: Search, keys: Keys) -> Outcome {
        let p = self.p;
        p.trace.counts = self.counts;
        p.trace.judges = self.judges;
        p.trace.blame = std::mem::take(&mut p.blame);
        p.trace.evidence = std::mem::take(&mut p.evidence);
        p.trace.pin_retreat = Some(Box::new(Paused {
            search,
            changes: self.changes,
            report: self.retreat_report,
            queue: self.pins,
            directive_forms: self.directive_forms,
        }));
        Outcome::Replan(Box::new(Replan {
            pins: keys,
            survey: std::mem::take(&mut p.survey),
            trace: std::mem::take(&mut p.trace),
        }))
    }
}

impl Projection {
    // Diagnostic nominations do not exist in the planner's fresh map.
    // Recover just the offer for this step from the judged control. The
    // insertion slots must still be built and matched on the new map.
    fn restore_nomination(&mut self, frame: &Frame, table: &Physical, change: &Change) {
        let at = match change {
            Change::Step(at, ..) => at,
            Change::NewOnly(write) => &write.at,
            _ => return,
        };
        let Site::Range(r) = at else { return };
        let Some(&reader) = frame.ladders.nominations.get(r) else { return };
        // As in directive_diagnostics, the planner may have recorded
        // the name without offering a write. Its ordinary lookup key
        // is not the directive owner. Revalidate that owner below.
        let current = &mut self.ladders;
        if current.dropped.contains_key(at)
            || current.nominations.contains_key(r)
            || current
                .sites
                .get(at)
                .is_some_and(|l| l.unit.is_some() || l.number() != 0 || l.rungs().len() > 1)
        {
            return;
        }
        let Some(saved) = frame.ladders.sites.get(at) else { return };
        let Some(rows) = table.directives.get(&r.path) else { return };
        let Some((&extent, owners)) = rows.range(..=(r.lo, u64::MAX)).next_back() else {
            return;
        };
        let Some(&(lo, hi, key, _)) = owners.first() else { return };
        if owners.len() != 1
            || (lo, hi) != (r.lo, r.hi)
            || saved.unit.is_some()
            || saved.subjects != Keys::from([key])
            || !table
                .nominees
                .get(&r.path)
                .and_then(|rows| rows.get(&extent))
                .is_some_and(|rows| rows.contains_key(&reader))
        {
            return;
        }
        let offer = match change {
            Change::NewOnly(write) if saved == &write.after => write.before.clone(),
            Change::Step(..) => saved.clone(),
            _ => return,
        };
        current.sites.insert(at.clone(), offer);
        if matches!(change, Change::Step(..)) {
            current.undo(at);
        }
        current.nominations.insert(r.clone(), reader);
        if let Some(guard) = frame.guards.get(at) {
            self.guards.insert(at.clone(), guard.clone());
        }
    }
}

impl Engine<'_, '_> {
    // Apply every accepted unit atomically by content on the new map.
    // A disappeared placement may not leave the first half of a repair.
    fn reapply(&mut self, c: &Control) -> BTreeSet<protocol::UnitId> {
        let mut lost = BTreeSet::new();
        for id in &c.accepted {
            let before = Frame::cached(self.p, &self.initial);
            for delta in id {
                if let Some(change) = self.changes.get(delta) {
                    self.p.restore_nomination(&c.image.frame, self.context.table, change);
                }
            }
            let present = id.iter().all(|d| match self.changes.get(d) {
                Some(
                    Change::Step(at, ..)
                    | Change::Soft { at, .. }
                    | Change::Anchor(at, ..)
                    | Change::FileAnchor(at)
                    | Change::Pair(at, ..),
                ) => self.p.ladders.sites.contains_key(at),
                Some(Change::NewOnly(write)) => self.p.ladders.sites.contains_key(&write.at),
                None => matches!(d, Delta::Withdraw { .. }),
            });
            if !present || !self.apply_units(c, &[Unit::new(id.clone())]) {
                before.restore(self.p);
                lost.insert(id.clone());
            }
        }
        lost
    }
}

impl Engine<'_, '_> {
    // A rejected trial cannot modify the stored control. Once the queue
    // drains on the wrong map, re-fold the last kept set before tier 3.
    pub(super) fn resume_pins(&mut self, state: Paused, complete: bool) -> Result<Next> {
        let Paused { mut search, changes, report, queue, directive_forms } = state;
        self.directive_forms = directive_forms;
        self.counts = std::mem::take(&mut self.p.trace.counts);
        self.judges = self.p.trace.judges;
        self.changes = changes;
        self.retreat_report = report;
        self.pins = queue;
        if self.pins.restoring {
            if !complete {
                return Err(Failure::Input("incomplete map restoring pin control".into()));
            }
            return Ok(Next::Finish(Box::new(search)));
        }
        let target = self.pins.target().expect("requested pin map");
        let batch = self.pins.pending.pop().expect("pin batch");
        let c = search.control.as_mut().expect("retreat follows a control");
        let before = c.rejected();
        let lost = self.reapply(c);
        let mut regressed = Readers::new();
        let mut round = None;
        let mut decision = "unavailable";
        let mut growth = Keys::new();
        if complete && let Some(image) = self.prepare(None)? {
            let advertised = image.id;
            let mut answer = self.evaluate(&image, None)?;
            search.judgments += 1;
            round = Some(answer.evidence.verdict.verify_round);
            let id = self.judged_id(advertised, &answer);
            for reader in c.judgment.readers.keys() {
                answer.readers.entry(*reader).or_default();
            }
            let after: Readers =
                answer.readers.iter().filter_map(|(id, r)| (!r.accepted).then_some(*id)).collect();
            regressed = after.difference(&before).copied().collect();
            if regressed.is_empty() && after == before {
                regressed.extend(
                    after
                        .iter()
                        .filter(|id| {
                            !answer.readers[*id].rows.is_subset(&c.judgment.readers[*id].rows)
                        })
                        .copied(),
                );
            }
            if !regressed.is_empty() {
                decision = "regression";
                if batch.len() == 1 && !batch[0].grown {
                    answer.evidence.frame.restore(self.p);
                    growth = self.subjects(&answer, &regressed).into_keys().flatten().collect();
                }
            } else if after == before {
                decision = "no_improvement";
            } else if id.plan != c.id.plan || (after.is_empty() && !answer.evidence.ready) {
                decision = "gate_rejected";
            } else {
                c.id = id;
                c.judgment = Rc::new(answer);
                c.image = image;
                c.accepted.retain(|id| !lost.contains(id));
                self.pins.kept.clone_from(&target);
                decision = "kept";
            }
        }
        for f in &batch {
            self.retreat_report.pins.push(f.event(
                decision,
                self.pins.cap,
                round,
                &lost,
                &regressed,
            ));
        }
        self.pins.tried.insert(target.clone());
        if decision != "kept" {
            self.split_or_grow(batch, growth);
        }
        Ok(self.next_map(search, &target))
    }

    fn split_or_grow(&mut self, mut batch: Vec<Family>, mut growth: Keys) {
        if batch.len() > 1 {
            let tail = batch.split_off(batch.len().div_ceil(2));
            self.pins.pending.push(tail);
            self.pins.pending.push(batch);
        } else if !growth.is_empty() {
            let mut family = batch.pop().unwrap();
            growth.extend(&family.keys);
            let keys =
                self.context.table.pin_family(&growth, &self.pins.original, &self.pins.atomic);
            if keys == family.keys {
                return;
            }
            family.keys = keys;
            family.grown = true;
            family.causes.insert("regression");
            if family.keys.len() as u64 > self.pins.cap {
                self.retreat_report.pins.push(family.event(
                    "closure_over_cap",
                    self.pins.cap,
                    None,
                    &BTreeSet::new(),
                    &Readers::new(),
                ));
            } else {
                self.pins.pending.push(vec![family]);
            }
        }
    }

    fn next_map(&mut self, search: Search, current: &Keys) -> Next {
        let rejected = search.control.as_ref().unwrap().rejected();
        let budget = self.basis.args.judge_rounds;
        while !rejected.is_empty() && search.judgments + 1 < budget {
            let Some(batch) = self.pins.pending.last_mut() else { break };
            batch.retain(|f| {
                !f.requesters.is_disjoint(&rejected) && !f.keys.is_subset(&self.pins.kept)
            });
            if !batch.is_empty()
                && let Some(next) = self.pins.target()
                && !self.pins.tried.contains(&next)
            {
                return Next::Replan(Box::new(search), next);
            }
            self.pins.pending.pop();
        }
        if self.pins.kept == *current {
            Next::Finish(Box::new(search))
        } else {
            self.pins.restoring = true;
            Next::Replan(Box::new(search), self.pins.kept.clone())
        }
    }
}

#[cfg(test)]
mod tests;
