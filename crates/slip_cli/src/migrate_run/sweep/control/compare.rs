//! Compare one prepared image. Proposals may consume this evidence, but a
//! comparison never changes a cursor, chooses a repair or records a vote.
use super::*;
use crate::verify_diagnostics::Evidence;
use slip_model::hash::tagged_digest;
use slip_model::wire::Encoder;
use slip_verify::run::Report;

type Requests = BTreeMap<Site, BTreeMap<protocol::Digest, BTreeSet<protocol::Digest>>>;

pub(super) struct Measured {
    pub(super) frame: Frame,
    pub(super) failures: BTreeMap<Site, &'static str>,
    pub(super) refutations: Vec<crate::migrate_run::issues::Issue>,
    pub(super) verdict: publication::Verdict,
    pub(super) refuted: withdraw::Refuted,
    pub(super) evidence: Evidence,
    pub(super) ready: bool,
    pub(super) requests: Requests,
    pub(super) missing_roots: BTreeSet<Site>,
    pub(super) declared_id: Digest,
    pub(super) generated: BTreeMap<protocol::Digest, pins::Generated>,
    pub(super) unit_votes: BTreeMap<Digest, BTreeSet<Digest>>,
}

struct Comparison {
    round: u64,
    declared_id: Digest,
    report: Report,
    evidence: Evidence,
    cpu: u64,
}

impl Prepared {
    fn judge_input(
        &self,
        plan: Digest,
        declared: Digest,
        round: u64,
    ) -> slip_verify::run::migration::JudgeInput<'_> {
        slip_verify::run::migration::JudgeInput {
            plan,
            declared,
            round,
            overlay: Digest(self.id.overlay),
            sites: &self.sites,
        }
    }
}

impl Engine<'_, '_> {
    fn compare_prepared(
        &mut self,
        image: &Prepared,
        retry: Option<(Digest, &Measured)>,
    ) -> Result<Comparison> {
        let selected = if let Some((id, previous)) = retry {
            previous.frame.restore(self.p);
            let observer = self
                .basis
                .selected
                .iter()
                .find(|o| o.id == id)
                .ok_or_else(|| Failure::Input("retry reader was not selected".into()))?;
            std::slice::from_ref(observer)
        } else {
            image.frame.restore(self.p);
            self.basis.selected
        };
        let basis = Basis { selected, ..*self.basis };
        let overlay_id = Digest(image.id.overlay);
        let overlay = Image::overlay(overlay_id, Arc::clone(&image.overlay));
        let created = if retry.is_some() {
            // Replay the advertisement of the original whole judgment,
            // including shadows discovered there, not a later projection.
            self.p.trials.created(&image.set)
        } else {
            self.discovered
                .get(&overlay_id)
                .cloned()
                .unwrap_or_else(|| self.p.trials.created(&image.set))
        };
        let mut cpu = 0;
        let round = if retry.is_some() {
            self.driver.take_gate_round()?
        } else {
            self.driver.take_round()?
        };
        let result = self.driver.compare_imports(overlay_id, round, created, |round, keys| {
            let declaration = (self.declare)(&image.applied, keys)?;
            let declared_id = basis
                .store
                .publish_declared(&declaration.to_bytes())
                .map_err(|e| commands::store_failure(basis.store.root(), &e))?;
            if retry.is_some_and(|(_, prior)| prior.declared_id != declared_id) {
                return Err(Failure::Input("retry changed the judged declarations".into()));
            }
            let mut evidence = Evidence { inputs: Some(Arc::default()), ..Default::default() };
            let (report, _, cost) = basis.compare(
                round,
                (overlay_id, &overlay),
                (&declaration, declared_id),
                &image.sites,
                Some(&mut evidence),
                self.err,
            )?;
            self.judges += 1;
            cpu += cost;
            // A reader retry cannot remove shadows observed by other readers.
            let actual = if retry.is_some() {
                keys.clone()
            } else {
                self.p.trials.read_imports(
                    basis.store,
                    &image.set,
                    &image.overlay,
                    &evidence.imports,
                );
                self.p.trials.created(&image.set)
            };
            Ok((Comparison { round, declared_id, report, evidence, cpu }, actual))
        })?;
        match result {
            std::ops::ControlFlow::Continue((_, measured)) => {
                if retry.is_none() {
                    self.discovered.insert(overlay_id, self.p.trials.created(&image.set));
                }
                Ok(measured)
            }
            std::ops::ControlFlow::Break(reason) => Err(Failure::Input(reason.into())),
        }
    }

    pub(super) fn evaluate(
        &mut self,
        image: &Prepared,
        retry: Option<(Digest, &Measured)>,
    ) -> Result<protocol::Judgment<Measured>> {
        let Comparison { round, declared_id, report, evidence, cpu } =
            self.compare_prepared(image, retry)?;
        let overlay = &image.overlay;
        let (checked, verdict) = crate::migrate_run::pending::judge(
            self.basis.store,
            |id| self.p.survey.pending_sites.get(&id).copied().flatten(),
            &report,
            overlay,
            image.judge_input(self.basis.plan_id, declared_id, round),
            BTreeSet::new(),
        )?;
        let mut base_readers = report.migration_base_readers();
        withdraw::retain_original_base_readers(&mut base_readers, self.basis.tracks, overlay);
        let mut blame = blame::Round::default();
        let mut refuted = withdraw::Refuted::default();
        let p = &mut *self.p;
        p.last_round = round;
        p.checked_slots.clear();
        let whole = retry.is_none();
        if verdict.missing.is_empty() {
            p.tag_diagnostics(self.context.table, &verdict, overlay, &evidence.diagnosed);
            p.directive_diagnostics(self.context, &verdict, overlay, &evidence.diagnosed);
            blame.failed_bindings = report.migration_refuted_bindings();
            if whole {
                refuted = record_bindings(p, image, &checked, &base_readers, &mut blame);
            }
            attribute(p, overlay, &self.movers, &verdict, &report, &evidence, &mut blame);
        }
        let mut ready = whole
            && gate(
                p,
                image,
                &evidence,
                &checked,
                &verdict,
                self.basis.plan.observers.len(),
                &base_readers,
                &mut blame,
            );
        let mut requests = Requests::new();
        let mut readers = answers(
            &report,
            &checked,
            &verdict,
            &evidence,
            &blame,
            image,
            &mut requests,
            retry.map(|r| r.0),
        );
        if whole {
            self.directive_forms.note_macros(p);
            for o in self.basis.selected {
                readers.entry(o.id.0).or_default();
            }
            ready &= readers.values().all(|r| r.accepted);
            let id = Digest(image.id.overlay);
            record(&mut self.counts, &checked, round, cpu, id, &blame);
            p.blame.push(blame.json(round, &id, &checked, &report));
            if self.basis.args.rounds_dir.is_some() {
                p.differences(
                    self.basis.selected,
                    &verdict,
                    overlay,
                    &image.set,
                    &report,
                    &evidence,
                );
                p.flush(self.basis, round, &self.counts, p.withdrawal.start)?;
            }
        }
        let frame = Frame::cached(p, &self.initial);
        share_inputs(&mut readers, &mut self.input_sets);
        let generated = pins::Generated::record(&evidence.diagnosed, &p.survey);
        let old = new_only::old_name(self.context.rule);
        let missing_roots = new_only::refuted(&verdict, overlay, &evidence.diagnosed, old);
        let evidence = placement(evidence);
        let evidence = Measured {
            missing_roots,
            frame,
            generated,
            unit_votes: votes(&mut blame),
            failures: blame.failures,
            refutations: blame.refutations,
            verdict,
            refuted,
            evidence,
            ready,
            requests,
            declared_id,
        };
        Ok(protocol::Judgment { evidence, readers })
    }
}

fn attribute(
    p: &mut Projection,
    overlay: &Overlay,
    movers: &BTreeSet<Digest>,
    verdict: &publication::Verdict,
    report: &Report,
    evidence: &Evidence,
    blame: &mut blame::Round,
) {
    p.survey.alias_slots = p.trials.alias_slots();
    blame.attribute(&p.survey, overlay, &p.ladders, movers, verdict, report, evidence);
    p.splits.clone_from(&blame.splits);
}

fn votes(blame: &mut blame::Round) -> BTreeMap<Digest, BTreeSet<Digest>> {
    std::mem::take(&mut blame.declarations)
        .into_iter()
        .filter_map(|(key, sig)| blame.units.contains_key(&key).then_some((key, sig.readers)))
        .collect()
}

fn record_bindings(
    p: &mut Projection,
    image: &Prepared,
    checked: &MigrationReport,
    base_readers: &BTreeSet<Digest>,
    blame: &mut blame::Round,
) -> withdraw::Refuted {
    let mut refuted = withdraw::Refuted::default();
    for ((at, candidate), answer) in image.choices.iter().zip(&image.sites).zip(&checked.sites) {
        p.checked_slots.insert(at.clone(), *answer);
        if *answer == SiteAnswer::Refuted {
            blame.binding(at.clone(), p.ladders.sites[at].number() != 0);
            refuted.observe(
                at,
                candidate,
                &blame.failed_bindings,
                base_readers,
                &p.ladders,
                &mut blame.sites.entry(at.clone()).or_default().helped,
            );
        }
    }
    refuted
}

// A delivery order is not a row identity. Preserve multiplicity by numbering
// only equal normalized rows, independently within each reader.
fn add_row<'a>(
    reader: &mut protocol::Reader,
    requests: &mut Requests,
    id: Digest,
    row: Digest,
    count: usize,
    targets: impl IntoIterator<Item = &'a Site>,
) {
    let row = if count == 0 {
        row
    } else {
        let mut e = Encoder::new();
        e.digest(&row).count(count);
        tagged_digest("slip.control.repeat.v1", e.as_bytes())
    };
    reader.rows.insert(row.0);
    let mut targeted = false;
    for at in targets {
        requests.entry(at.clone()).or_default().entry(id.0).or_default().insert(row.0);
        targeted = true;
    }
    if !targeted {
        reader.untargeted.insert(row.0);
    }
}

fn diagnostic_rows(
    blame: &blame::Round,
    id: Digest,
    reader: &mut protocol::Reader,
    requests: &mut Requests,
) {
    for (&(_, row), &count) in
        blame.diagnostic_rows.range((id, Digest([0; 32]))..=(id, Digest([255; 32])))
    {
        for n in 0..count {
            add_row(
                reader,
                requests,
                id,
                row,
                n,
                blame.diagnostic_sites.get(&(id, row)).into_iter().flatten(),
            );
        }
    }
}

fn site_row(image: &Prepared, at: &Site, reason: &str) -> Digest {
    let ladders = &image.frame.ladders;
    let mut e = Encoder::new();
    e.str(reason);
    ledger::SiteId::new(ladders, at, ladders.sites[at].chosen()).encode(&mut e);
    tagged_digest("slip.control.site.v1", e.as_bytes())
}

#[allow(clippy::too_many_arguments)]
fn answers(
    report: &Report,
    checked: &MigrationReport,
    verdict: &publication::Verdict,
    evidence: &Evidence,
    blame: &blame::Round,
    image: &Prepared,
    requests: &mut Requests,
    retry: Option<Digest>,
) -> BTreeMap<protocol::Digest, protocol::Reader> {
    use slip_verify::run::migration::CandidateReading;
    let mut readers = BTreeMap::<_, protocol::Reader>::new();
    let Some(input) = evidence.inputs.as_deref() else { return readers };
    let paths: BTreeMap<_, _> = input.paths.iter().map(|(path, &index)| (index, path)).collect();
    let mut normalized = blame::Rows::default();
    let choices: BTreeMap<_, _> = image
        .sites
        .iter()
        .zip(&image.choices)
        .map(|(candidate, at)| (&candidate.location, (candidate, at)))
        .collect();
    for o in &checked.observers {
        let id = o.observer;
        if retry.is_some_and(|only| only != id) {
            continue;
        }
        let reader = readers.entry(id.0).or_default();
        let record = input.records.get(&id);
        let opened = record.and_then(|r| r.inputs.as_ref()).and_then(|indices| {
            indices.iter().map(|i| paths.get(i).copied().cloned()).collect::<Option<BTreeSet<_>>>()
        });
        // Coverage, ownership and a site's aggregate answer may be
        // propagated to every reader of a header. They gate publication,
        // but do not identify a new rejection in this particular reader.
        reader.accepted = opened.is_some()
            && record.is_some_and(|r| r.verdict)
            && !verdict.rejected.contains_key(&id)
            && !verdict.missing.contains(&id)
            && !verdict.no_pre_image.contains(&id)
            && !blame.no_verdict.contains(&id)
            && (o.tier == MigrationTier::Unchanged || checked.parsed_readers.contains(&id));
        reader.inputs = Rc::new(opened.unwrap_or_default());
        diagnostic_rows(blame, id, reader, requests);
        if verdict.rejected.contains_key(&id) {
            for f in report.ladder_findings(&id) {
                let row = normalized.finding(id, f, &image.overlay);
                let n = normalized.count(&id, &row) - 1;
                add_row(
                    reader,
                    requests,
                    id,
                    row,
                    n,
                    blame.sites.iter().filter_map(|(at, signals)| {
                        (signals
                            .counts
                            .get(&(id, blame::Vote::Finding(row)))
                            .copied()
                            .unwrap_or_default()
                            > n)
                            .then_some(at)
                    }),
                );
            }
        }
        if retry.is_none() {
            for site in &o.sites {
                let Some(&(candidate, at)) = choices.get(site) else { continue };
                let direct = candidate.readers.as_ref().and_then(|r| r.get(&id));
                if matches!(direct, Some(CandidateReading::Answer(SiteAnswer::Refuted)))
                    || blame
                        .sites
                        .get(at)
                        .is_some_and(|s| s.counts.contains_key(&(id, blame::Vote::Binding)))
                {
                    reader.accepted = false;
                    add_row(reader, requests, id, site_row(image, at, "binding"), 0, [at]);
                }
            }
        }
        if !reader.accepted && reader.rows.is_empty() {
            let mut e = Encoder::new();
            for reason in &o.reasons {
                e.str(reason.name());
            }
            add_row(
                reader,
                requests,
                id,
                tagged_digest("slip.control.unserved.v1", e.as_bytes()),
                0,
                [],
            );
        }
    }
    readers
}

// Retain only what the census and published creation list consume. The
// per-image diagnostic records have already been reduced to reader rows.
fn placement(evidence: Evidence) -> Evidence {
    Evidence {
        placement: evidence.placement,
        created: evidence.created,
        missing: evidence.missing,
        ..Default::default()
    }
}

fn share_inputs(
    readers: &mut BTreeMap<protocol::Digest, protocol::Reader>,
    input_sets: &mut BTreeMap<protocol::Digest, ReaderFiles>,
) {
    for (&id, r) in readers {
        if let Some(paths) = input_sets.get(&id).filter(|p| **p == r.inputs) {
            r.inputs = paths.clone();
        } else {
            input_sets.insert(id, r.inputs.clone());
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn gate(
    p: &Projection,
    image: &Prepared,
    evidence: &Evidence,
    checked: &MigrationReport,
    verdict: &publication::Verdict,
    observers: usize,
    base_readers: &BTreeSet<Digest>,
    blame: &mut blame::Round,
) -> bool {
    if evidence.incomplete
        || image.choices.len() != image.sites.len()
        || !publishable(checked, verdict, image.choices.len(), observers)
        || !p.withdrawal.retired.values().all(|set| set.is_subset(base_readers))
    {
        return false;
    }
    for slot in p.trials.missing_imports(&image.set) {
        blame.missing_import(slot);
    }
    blame.can_accept()
}
