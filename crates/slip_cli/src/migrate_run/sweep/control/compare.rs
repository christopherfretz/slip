//! Compare one prepared image, and answer for each reader by itself. A
//! comparison never moves a rung: proposals read its evidence later.
use super::*;
use crate::migrate_run::{UnitTrack, issues};
use crate::verify_diagnostics::Evidence;
use slip_model::Phase;
use slip_model::verdict::{Finding, FindingKind};
use slip_verify::run::migration::{CandidateReading, MigrationVerdict};

pub(super) type Requests = BTreeMap<Site, BTreeMap<protocol::Digest, protocol::Readers>>;
/// Readers that only verify's own acceptance rejected, with its reasons and
/// rows.
pub(super) type Stopped = BTreeMap<Digest, (String, Vec<Value>)>;
pub(super) type Answers = BTreeMap<protocol::Digest, protocol::Reader>;

pub(super) struct Measured {
    pub frame: Frame,
    pub failures: BTreeSet<Site>,
    /// The moving units that a refuted site named before the edits.
    pub before: BTreeMap<Digest, &'static str>,
    /// The moving units that a rejection names without a site, and why.
    pub units: BTreeMap<Digest, &'static str>,
    /// Those around what a rejection names, and why. See [`blame::Round`].
    pub around: BTreeMap<Digest, &'static str>,
    pub errors: BTreeMap<Digest, BTreeSet<Digest>>,
    /// The readers that verify accepts, but for another one that was not
    /// compared. The image is not published. That is not their doing.
    pub bystanders: BTreeSet<Digest>,
    /// The readers that no edit can cure.
    pub unverifiable: BTreeMap<Digest, Unverifiable>,
    /// The rows of each rejected reader that name a site.
    pub requests: Requests,
    pub rows: Rows,
    pub verdict: publication::Verdict,
    pub refutations: Vec<issues::Issue>,
    pub evidence: Evidence,
    pub publishes: bool,
    /// The readers of tier `unverified`, with their reasons, and whether
    /// verify accepts them all the same.
    pub unverified: Vec<(Digest, String, bool)>,
    /// THROWAWAY. The readers accepted for equal undecided rows, and those.
    pub equal_rows: Vec<(Digest, Vec<(String, String, u64)>)>,
    /// The readers of no edited file, whatever verify said of them.
    pub unchanged: slip_verify::run::IdenticalFold,
}

/// How many rows of one unchanged reader the report lists.
const LISTED: usize = 64;

fn reasons(o: &MigrationVerdict) -> String {
    o.reasons.iter().map(|r| r.name()).collect::<Vec<_>>().join(" ")
}

/// The rejection rows, by reader and row identity.
#[derive(Default)]
pub(super) struct Rows {
    /// By reader and row: the reason and its evidence.
    all: BTreeMap<(protocol::Digest, protocol::Digest), (&'static str, Value)>,
    /// The row that a reader got first. The order of the ids says nothing.
    first: BTreeMap<protocol::Digest, protocol::Digest>,
}

impl Rows {
    pub fn add(&mut self, id: Digest, row: Digest, reason: &'static str, detail: Value) {
        self.first.entry(id.0).or_insert(row.0);
        self.all.insert((id.0, row.0), (reason, detail));
    }

    /// What rejected this reader first, in one line. An error comes before
    /// those that it may have caused.
    pub fn cause(&self, id: Digest) -> String {
        let first = self.first.get(&id.0).and_then(|row| self.all.get(&(id.0, *row)));
        let Some((reason, detail)) = first else { return String::new() };
        let text = |key| detail.get(key).and_then(Value::as_str);
        match text("message").or_else(|| text("kind")).or_else(|| detail.as_str()) {
            Some(text) => format!("{reason}: {text}"),
            None => (*reason).into(),
        }
    }
}

#[cfg(test)]
impl Rows {
    /// Each row's identity and reason, for the only reader.
    pub fn reasons(self) -> Vec<(protocol::Digest, &'static str)> {
        self.all.into_iter().map(|((_, row), (reason, _))| (row, reason)).collect()
    }
}

pub(super) fn main_of(tracks: &[UnitTrack], id: Digest) -> Value {
    let track = tracks.iter().find(|t| t.observer == id);
    track.map_or(Value::Null, |t| Value::Str(String::from_utf8_lossy(&t.main_path).into_owned()))
}

/// Why no edit can cure a reader.
#[derive(Debug, PartialEq)]
pub(super) struct Unverifiable {
    /// The named cause for which something in the reader has no digest.
    pub why: String,
    /// The reader has a real difference too. That one can be cured by less.
    pub differs: bool,
}

/// `findings` are all rows of the reader, the derived ones too. A cause that is
/// the same in both images is not the edits' doing.
pub(super) fn unverifiable(findings: &[Finding]) -> Option<Unverifiable> {
    let kinds = [FindingKind::Indeterminate, FindingKind::DerivedIndeterminate];
    let differs = findings.iter().any(|f| !kinds.contains(&f.kind));
    let open = findings.iter().filter(|f| kinds.contains(&f.kind));
    let mut causes = open.filter_map(|f| f.location.as_ref()).map(|at| (&at.pre, &at.post));
    let (_, same) = causes.find(|(pre, post)| !pre.what.is_empty() && pre.what == post.what)?;
    let why = &same.what;
    Some(Unverifiable { why: why.clone(), differs })
}

impl Basis<'_> {
    /// All findings of a reader in one round, as the judge wrote them. The
    /// report names a reader only with those that reject it by themselves.
    fn findings(&self, round: u64, id: Digest) -> Result<Vec<Finding>> {
        let bytes = self
            .store
            .read_shard(&self.plan_id, Phase::Verify, round, &id)
            .map_err(|e| commands::store_failure(self.store.root(), &e))?;
        let shard = bytes.map(|b| Shard::from_bytes(&b)).transpose();
        let shard = shard.map_err(|e| Failure::Input(format!("judged control rows: {e}")))?;
        Ok(shard.and_then(|s| s.verdict).map(|v| v.findings).unwrap_or_default())
    }
}

impl Measured {
    /// One step for the readers that asked for another spelling of its site.
    pub(super) fn unit(&self, delta: Delta, at: &Site) -> Unit {
        let mut unit = Unit::one(delta);
        unit.requesters = self.requests.get(at).cloned().unwrap_or_default();
        unit
    }

    /// What verify's own acceptance decided. `unverified` has every reader
    /// that it left so, accepted all the same or not: none is only counted.
    pub(super) fn acceptance(
        &self,
        stopped: Stopped,
        rejected: &BTreeSet<protocol::Digest>,
        tracks: &[UnitTrack],
    ) -> [(String, Value); 3] {
        let stopped = stopped.into_iter().map(|(id, (reasons, rows))| {
            json_obj(vec![
                ("observer", Value::Str(id.to_string())),
                ("main", main_of(tracks, id)),
                ("final", Value::Bool(rejected.contains(&id.0))),
                ("reasons", Value::Str(reasons)),
                ("rows", Value::Array(rows)),
            ])
        });
        let stopped = Value::Array(stopped.collect());
        let rows = self.unverified.iter().map(|(id, reasons, accepted)| {
            json_obj(vec![
                ("observer", Value::Str(id.to_string())),
                ("main", main_of(tracks, *id)),
                ("reasons", Value::Str(reasons.clone())),
                ("accepted", Value::Bool(*accepted)),
            ])
        });
        let unverified = Value::Array(rows.collect());
        let equal = self.equal_rows.iter().map(|(id, rows)| {
            let rows = rows.iter().map(|(cause, kind, n)| {
                json_obj(vec![
                    ("cause", Value::Str(cause.clone())),
                    ("kind", Value::Str(kind.clone())),
                    ("keys", json_u64(*n)),
                ])
            });
            json_obj(vec![
                ("observer", Value::Str(id.to_string())),
                ("main", main_of(tracks, *id)),
                ("rows", Value::Array(rows.collect())),
            ])
        });
        let equal = Value::Array(equal.collect());
        [
            ("unverified".into(), unverified),
            ("stopped_by_verify_alone".into(), stopped),
            ("accepted_for_equal_rows".into(), equal),
        ]
    }

    /// How many readers are `unchanged`, and the rows of those that verify
    /// did not verify all the same.
    pub(super) fn unchanged(&self, basis: &Basis<'_>) -> Result<[(String, Value); 2]> {
        let mut readers = Vec::new();
        for id in self.unchanged.overruled.values() {
            let rows = basis.findings(self.verdict.verify_round, *id)?;
            let listed = rows.iter().take(LISTED).map(blame::finding_detail).collect();
            readers.push(json_obj(vec![
                ("observer", Value::Str(id.to_string())),
                ("main", main_of(basis.tracks, *id)),
                ("omitted", json_u64(rows.len().saturating_sub(LISTED) as u64)),
                ("rows", Value::Array(listed)),
            ]));
        }
        let unchanged = json_u64(self.unchanged.unchanged);
        Ok([("unchanged".into(), unchanged), ("overruled".into(), Value::Array(readers))])
    }

    /// Everything that kept this image back.
    pub(super) fn unpublished(
        &self,
        rejected: &protocol::Readers,
        tracks: &[UnitTrack],
        p: &Projection,
    ) -> Value {
        let mut sites = BTreeMap::<_, Vec<Value>>::new();
        for (at, readers) in &self.requests {
            for (&reader, rows) in readers {
                for &row in rows {
                    sites.entry((reader, row)).or_default().push(blame::location(at));
                }
            }
        }
        let mut listed = BTreeMap::<_, Vec<Value>>::new();
        for (key, (reason, detail)) in &self.rows.all {
            listed.entry(key.0).or_default().push(json_obj(vec![
                ("row", Value::Str(Digest(key.1).to_string())),
                ("reason", Value::Str((*reason).into())),
                ("evidence", detail.clone()),
                ("sites", Value::Array(sites.remove(key).unwrap_or_default())),
            ]));
        }
        let readers = rejected.iter().map(|id| {
            json_obj(vec![
                ("observer", Value::Str(Digest(*id).to_string())),
                ("main", main_of(tracks, Digest(*id))),
                ("rows", Value::Array(listed.remove(id).unwrap_or_default())),
            ])
        });
        let round = self.verdict.verify_round;
        let slots = p.checked_slots.iter().filter(|(_, a)| **a != SiteAnswer::Confirmed);
        json_obj(vec![
            ("readers", Value::Array(readers.collect())),
            ("publishable", Value::Bool(self.publishes)),
            // These hold back the image, whatever each reader says.
            (
                "issues",
                Value::Array(self.verdict.issues.iter().map(|i| i.json(round, false)).collect()),
            ),
            ("slots", Value::Array(slots.map(|(at, _)| blame::location(at)).collect())),
        ])
    }
}

impl Engine<'_, '_> {
    /// Judge the image with every reader, or with the one that is retried.
    pub(super) fn evaluate(
        &mut self,
        image: &Prepared,
        only: Option<Digest>,
    ) -> Result<protocol::Judgment<Measured>> {
        image.frame.restore(self.p);
        let selected = match only {
            None => self.basis.selected,
            Some(id) => {
                let i = self.basis.selected.iter().position(|o| o.id == id);
                let i = i.ok_or_else(|| Failure::Input("retry reader was not selected".into()))?;
                &self.basis.selected[i..=i]
            }
        };
        let basis = Basis { selected, ..*self.basis };
        let round = if only.is_some() {
            self.driver.take_gate_round()?
        } else {
            self.driver.take_ladder_round(basis.store)?
        };
        let overlay_id = Digest(image.id.overlay);
        let mut evidence = Evidence { inputs: Some(BTreeMap::new()), ..Evidence::new() };
        // The search counts its retries by itself.
        self.judges += u64::from(only.is_none());
        let (report, checked, verdict, cpu) = basis.compare(
            (&mut *self.driver, round),
            (overlay_id, &Image::overlay(overlay_id, Arc::clone(&image.overlay))),
            (&image.declared, Digest(image.id.declared)),
            (&image.sites, |id| self.p.survey.pending(id)),
            Some(&mut evidence),
            self.err,
        )?;
        let slots: Vec<_> = image.choices.iter().map(judge_sites::Site::physical).collect();
        let compared = gate::Compared {
            round,
            overlay: &image.overlay,
            report: &report,
            checked: &checked,
            evidence: &evidence,
            slots: &slots,
            sites: &image.sites,
        };
        let mut judged = self.p.judge(&basis, self.context, &self.movers, &compared, verdict);
        let (mut requests, mut rows) = (Requests::new(), Rows::default());
        let held_back_by = &judged.verdict.held_back_by;
        self.driver.record(overlay_id, judged.publishes(), held_back_by);
        let mut readers = self.answers(&compared, &judged, &mut requests, &mut rows);
        let (unverifiable, bystanders) =
            self.reject_unaccepted(&compared, &judged.verdict, &mut readers, &mut rows)?;
        #[cfg(test)]
        self.fault(only.is_some(), &mut readers);
        // The search drops a reader that it did not ask for. The gate folds
        // every reader and holds back the image; say which one it was.
        let asked = |id: &Digest| selected.iter().any(|o| o.id == *id);
        let outside = readers.iter().filter(|(id, r)| !r.accepted && !asked(&Digest(**id)));
        self.outside.extend(outside.map(|(id, _)| Digest(*id)));
        for o in selected {
            // A reader without an answer may read anything.
            let id = o.id;
            readers.entry(id.0).or_insert_with(|| protocol::Reader {
                inputs: self.reads(id, None),
                ..Default::default()
            });
        }
        if only.is_none() {
            record(&mut self.counts, &checked, round, cpu, overlay_id, &judged.blame);
            let mut judgment = judged.blame.json(round, &overlay_id, &checked, &report);
            let aside = self.set_aside(&compared, &readers)?;
            if let Value::Object(fields) = &mut judgment {
                fields.push(("accepted_readers".into(), aside));
            }
            self.p.blame.push(judgment);
            self.p.flush(self.basis, round, &self.counts, None)?;
        }
        let publishes = only.is_none() && judged.publishes();
        let unverified = checked.observers.iter().filter(|o| o.tier == MigrationTier::Unverified);
        let unaccepted = &judged.verdict.unaccepted;
        let unverified = unverified
            .map(|o| (o.observer, reasons(o), !unaccepted.contains(&o.observer)))
            .collect();
        let equal_rows: Vec<_> = report
            .equal_rows()
            .map(|(id, rows)| {
                let rows = rows.iter().map(|w| (w.cause.clone(), w.kind.clone(), w.keys));
                (id, rows.collect::<Vec<_>>())
            })
            .collect();
        for (id, rows) in &equal_rows {
            let main = self.basis.tracks.iter().find(|t| t.observer == *id);
            let main = main.map_or("?".into(), |t| String::from_utf8_lossy(&t.main_path));
            let rows: Vec<_> = rows.iter().map(|(c, k, n)| format!("{c} ({k}) x{n}")).collect();
            let line = format!("equal rows accepted, round {round}: {main}: {}", rows.join("; "));
            let _ = writeln!(self.err, "{line}");
        }
        let named = judged.bindings.iter().flat_map(|(at, readers)| self.offers.named(at, readers));
        let written = judged.blame.refutations.iter().filter_map(issues::Issue::named);
        let named = named.chain(written).filter_map(|key| self.p.survey.unit(key));
        let before = named.filter(|key| self.movers.contains(key)).map(|key| (key, "binding"));
        let before = before.collect();
        let evidence = Measured {
            before,
            frame: Frame::capture(self.p),
            failures: judged.blame.failures.into_keys().collect(),
            units: judged.blame.units,
            around: judged.blame.around,
            errors: judged.blame.errors,
            bystanders,
            unverifiable,
            requests,
            rows,
            refutations: judged.blame.refutations,
            verdict: judged.verdict,
            // The diagnostics are rows by now.
            evidence: Evidence { diagnosed: BTreeMap::new(), inputs: None, ..evidence },
            publishes,
            unverified,
            equal_rows,
            unchanged: report.identical().clone(),
        };
        Ok(protocol::Judgment { evidence, readers })
    }

    /// The files the reader opened. When that is not known, every file it
    /// read before and every file that an image has changed.
    pub(super) fn reads(
        &mut self,
        id: Digest,
        opened: Option<&BTreeSet<Vec<u8>>>,
    ) -> Rc<BTreeSet<Vec<u8>>> {
        let Some(opened) = opened else {
            let before = self.basis.tracks.iter().find(|t| t.observer == id);
            let before = before.into_iter().flat_map(|t| &t.inputs);
            return Rc::new(before.chain(&self.written).cloned().collect());
        };
        let last = self.inputs.entry(id).or_default();
        if **last != *opened {
            *last = Rc::new(opened.clone());
        }
        Rc::clone(last)
    }

    // A site's answer and the ownership fold stand for all readers of a
    // file. They hold back the image, but reject no reader. What a reader
    // itself found at a slot, or left split, does.
    pub(super) fn answers(
        &mut self,
        image: &gate::Compared<'_>,
        judged: &gate::Judged,
        requests: &mut Requests,
        rows: &mut Rows,
    ) -> Answers {
        let &gate::Compared { overlay, report, checked, evidence, slots, sites, .. } = image;
        let gate::Judged { verdict, blame, bindings, .. } = judged;
        let mut refused = BTreeMap::<Digest, BTreeSet<&Site>>::new();
        for (at, readers) in bindings {
            for &id in readers {
                refused.entry(id).or_default().insert(at);
            }
        }
        for (at, candidate) in slots.iter().zip(sites) {
            for (&id, reading) in candidate.readers.iter().flatten() {
                if *reading == CandidateReading::Answer(SiteAnswer::Refuted) {
                    refused.entry(id).or_default().insert(at);
                }
            }
        }
        let splits = issues::split_movers(report, self.basis.fold, self.basis.tracks);
        let parts = self.split_sites(&splits.values().flatten().copied().collect());
        let mut answers = Answers::new();
        for o in &checked.observers {
            let id = o.observer;
            let opened = evidence.inputs.as_ref().and_then(|read| read.get(&id));
            // A reader without a plan has no edits and offers no step. The
            // other readers go on, but no image can satisfy this one.
            let track = self.basis.tracks.iter().find(|t| t.observer == id);
            let unplanned = track.and_then(UnitTrack::final_map_failure);
            // Three conditions are a second line: `missing`, `no_verdict` and
            // the parse of a changed reader. The gate asks each of them, and
            // verify accepts no such reader, which `reject_unaccepted` says.
            let mut reader = protocol::Reader {
                accepted: opened.is_some()
                    && unplanned.is_none()
                    && !verdict.rejected.contains_key(&id)
                    && !verdict.missing.contains(&id)
                    && !verdict.no_pre_image.contains(&id)
                    && !blame.no_verdict.contains(&id)
                    && !refused.contains_key(&id)
                    && !splits.contains_key(&id)
                    && (o.tier == MigrationTier::Unchanged || checked.parsed_readers.contains(&id)),
                inputs: self.reads(id, opened),
                ..Default::default()
            };
            let mut add = |row: Digest, reason, detail, at: &mut dyn Iterator<Item = &Site>| {
                let mut key = row;
                let mut n = 0;
                while !reader.rows.insert(key.0) {
                    n += 1;
                    key = rows::repeat(row, n);
                }
                let mut targeted = false;
                for at in at {
                    targeted = true;
                    let asked = requests.entry(at.clone()).or_default();
                    asked.entry(id.0).or_default().insert(key.0);
                }
                if !targeted {
                    reader.untargeted.insert(key.0);
                }
                rows.add(id, key, reason, detail);
            };
            if verdict.rejected.contains_key(&id) {
                let unit = evidence.diagnosed.get(&id);
                for (i, d) in unit.iter().flat_map(|u| &u.diagnostics).enumerate() {
                    let at = blame.diagnostic_sites.get(&(id, i)).into_iter().flatten();
                    let detail = blame::diagnostic_detail(d);
                    add(rows::diagnostic(d, overlay), "diagnostic", detail, &mut { at });
                }
                for (i, f) in report.ladder_findings(&id).iter().enumerate() {
                    let at = blame.finding_sites.get(&(id, i)).into_iter();
                    add(rows::finding(f, overlay), "finding", blame::finding_detail(f), &mut {
                        at
                    });
                }
            }
            for &at in refused.get(&id).into_iter().flatten() {
                let ladders = &self.p.ladders;
                let slot = proposals::site_id(ladders, at, ladders.sites[at].chosen());
                add(rows::named("binding", slot), "binding", Value::Null, &mut [at].into_iter());
            }
            for unit in splits.get(&id).into_iter().flatten() {
                let detail = Value::Str(unit.to_string());
                let mut at = parts.get(unit).into_iter().flatten();
                add(rows::named(issues::SPLIT, *unit), issues::SPLIT, detail, &mut at);
            }
            if let Some(why) = unplanned {
                let row = rows::named("map_failed", Digest([0; 32]));
                add(row, "map_failed", Value::Str(why.into()), &mut std::iter::empty());
            }
            if !reader.accepted && reader.rows.is_empty() {
                let why = reasons(o);
                let row = rows::named(&why, Digest([0; 32]));
                rows.add(id, row, "no_verdict", Value::Str(why));
                reader.rows.insert(row.0);
                reader.untargeted.insert(row.0);
            }
            answers.insert(id.0, reader);
        }
        answers
    }

    /// THROWAWAY. The readers of this judgment that verify accepts, by its
    /// own word on each, and those of them whose derived rows differ, with
    /// those rows by place and kind. The engine passes none for its outcome
    /// while a reader does not parse, so its number is given beside it.
    fn set_aside(
        &mut self,
        &gate::Compared { report, round, .. }: &gate::Compared<'_>,
        readers: &Answers,
    ) -> Result<Value> {
        let counts = report.trial_counts();
        let passed = readers.values().filter(|r| r.accepted).count();
        let mut places = BTreeMap::<(String, &str), (u64, BTreeSet<Digest>)>::new();
        let mut listed = Vec::new();
        for (id, waived) in report.equal_rows() {
            let counted = |w: &&slip_model::verdict::Waived| {
                w.cause == slip_verify::outcome::EQUAL_ASIDE
            };
            let counted: u64 = waived.iter().filter(counted).map(|w| w.keys).sum();
            if counted == 0 {
                continue;
            }
            for f in self.basis.findings(round, id)? {
                let Some(kind) = slip_verify::outcome::aside_name(f.kind) else { continue };
                if f.pre.is_some() && f.pre == f.post {
                    continue;
                }
                let at = f.location.as_ref();
                let at = at.map(|w| if w.post.line > 0 { &w.post } else { &w.pre });
                let place = at.filter(|at| at.line > 0).map_or_else(
                    || format!("{}:?", String::from_utf8_lossy(&f.file)),
                    |at| format!("{}:{}", String::from_utf8_lossy(&at.file), at.line),
                );
                let row = places.entry((place, kind)).or_default();
                row.0 += 1;
                row.1.insert(id);
            }
            listed.push(json_obj(vec![
                ("main", main_of(self.basis.tracks, id)),
                ("rows", json_u64(counted)),
            ]));
        }
        let _ = writeln!(
            self.err,
            "round {round}: accepted {} of {} ({} of them with derived rows set aside, at {} \
             place(s)), refused {}, not parsed {}, no answer {}; the engine passes {passed}",
            counts.accepted,
            readers.len(),
            listed.len(),
            places.len(),
            counts.refused,
            counts.not_parsed,
            counts.no_answer
        );
        let mut rows = Vec::new();
        for ((place, kind), (n, by)) in places {
            let _ = writeln!(self.err, "  {place} {kind} x{n} in {} reader(s)", by.len());
            rows.push(json_obj(vec![
                ("at", Value::Str(place)),
                ("kind", Value::Str(kind.into())),
                ("rows", json_u64(n)),
                ("readers", json_u64(by.len() as u64)),
            ]));
        }
        Ok(json_obj(vec![
            ("readers", json_u64(readers.len() as u64)),
            ("accepted", json_u64(counts.accepted)),
            ("accepted_with_derived_rows", json_u64(listed.len() as u64)),
            ("refused", json_u64(counts.refused)),
            ("not_parsed", json_u64(counts.not_parsed)),
            ("no_answer", json_u64(counts.no_answer)),
            ("passed_by_the_engine", json_u64(passed as u64)),
            ("by_place", Value::Array(rows)),
            ("by_reader", Value::Array(listed)),
        ]))
    }

    /// Reject the readers that every rule above lets pass and verify does
    /// not accept: `Judged::publishes` says no because of them. The ordinary
    /// gate counts them as `unverified`. No row of theirs has a site. Give
    /// those that no edit can cure.
    fn reject_unaccepted(
        &mut self,
        image: &gate::Compared<'_>,
        verdict: &publication::Verdict,
        answers: &mut Answers,
        rows: &mut Rows,
    ) -> Result<(BTreeMap<Digest, Unverifiable>, BTreeSet<Digest>)> {
        let (mut past_cure, mut bystanders) = (BTreeMap::new(), BTreeSet::new());
        let unaccepted = &verdict.unaccepted;
        for o in image.checked.observers.iter().filter(|o| unaccepted.contains(&o.observer)) {
            let id = o.observer;
            let Some(reader) = answers.get_mut(&id.0).filter(|r| r.accepted) else { continue };
            reader.accepted = false;
            let why = reasons(o);
            let found = self.basis.findings(image.round, id)?;
            if image.report.accepted_but_for_the_run(&id) {
                bystanders.insert(id);
            } else {
                past_cure.extend(unverifiable(&found).map(|why| (id, why)));
            }
            let mut listed: Vec<_> = found
                .iter()
                .map(|f| (rows::finding(f, image.overlay), blame::finding_detail(f)))
                .collect();
            if listed.is_empty() {
                listed.push((rows::named(&why, Digest([0; 32])), Value::Str(why.clone())));
            }
            for (n, (row, detail)) in listed.iter().enumerate() {
                let earlier = listed[..n].iter().filter(|(other, _)| other == row).count();
                let key = if earlier == 0 { *row } else { rows::repeat(*row, earlier) };
                reader.rows.insert(key.0);
                reader.untargeted.insert(key.0);
                rows.add(id, key, "unverified", detail.clone());
            }
            let listed = listed.into_iter().map(|(_, detail)| detail).collect();
            self.stopped.insert(id, (why, listed));
        }
        Ok((past_cure, bystanders))
    }

    /// The sites that still have a choice to offer a split entity.
    fn split_sites(&self, units: &BTreeSet<Digest>) -> BTreeMap<Digest, Vec<Site>> {
        let mut out = BTreeMap::<_, Vec<_>>::new();
        if units.is_empty() {
            return out;
        }
        for (at, l) in self.p.ladders.sites.iter().filter(|(_, l)| l.rungs().len() > 1) {
            for &unit in l.subjects.intersection(units) {
                out.entry(unit).or_default().push(at.clone());
            }
        }
        out
    }
}
