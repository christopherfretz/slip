//! WP-550. Each projection starts from the last accepted whole image.
//! Nothing selected by a rejected trial is carried to the next proposal.
use super::*;
use crate::migrate_run::protocol;
use protocol::{Delta, Unit};
use std::rc::Rc;
mod compare;
mod new_only;
mod pins;
mod prepare;
pub(super) use pins::Paused;
mod proposals;
pub(in crate::migrate_run) mod retreat_report;
use compare::Measured;
use proposals::Change;
type Control = protocol::Control<Prepared, Measured>;
type Declare<'a> = dyn Fn(&BTreeSet<Digest>, &BTreeSet<Digest>) -> Result<Declared> + 'a;

struct Prepared {
    id: protocol::ImageId,
    files: BTreeMap<Vec<u8>, protocol::Digest>,
    overlay: Arc<Overlay>,
    lines: LineCounts,
    set_id: Digest,
    set: EditSet,
    sites: Vec<slip_verify::run::migration::CandidateSite>,
    choices: Vec<Site>,
    ordinary_sites: BTreeSet<judge_sites::Site>,
    frame: Frame,
    applied: BTreeSet<Digest>,
    unchanged: bool,
}

// Every field here can change when trying a different half of a bundle.
// The judgment cache, run counters and declaration discoveries are shared.
type InitialSites = BTreeMap<Site, slip_reduce::ladder::Ladder>;
type ReaderFiles = Rc<BTreeSet<Vec<u8>>>;

struct Frame {
    initial: Option<Rc<InitialSites>>,
    removed: BTreeSet<Site>,
    ladders: Ladders,
    trials: Trials,
    local: BTreeSet<Digest>,
    shared: BTreeSet<Digest>,
    withdrawal: withdraw::Withdrawal,
    guards: BTreeMap<Site, (Digest, String)>,
    paired: BTreeSet<Site>,
    splits: BTreeMap<Site, BTreeSet<blame::directives::Split>>,
    nominations: BTreeMap<Site, BTreeSet<directives::Choice>>,
    missing_view: BTreeMap<Site, Site>,
    checked: BTreeMap<Site, SiteAnswer>,
    initial_answers: Vec<Option<SiteAnswer>>,
}
impl Frame {
    fn capture(p: &Projection) -> Self {
        Self {
            initial: None,
            removed: BTreeSet::new(),
            ladders: p.ladders.clone(),
            trials: p.trials.clone(),
            local: p.pins.clone(),
            shared: p.shared_writes.clone(),
            withdrawal: p.withdrawal.clone(),
            guards: p.guards.clone(),
            paired: p.paired.clone(),
            splits: p.splits.clone(),
            nominations: p.nominations.clone(),
            missing_view: p.missing_view.clone(),
            checked: p.checked_slots.clone(),
            initial_answers: vec![],
        }
    }
    // Prepared projections are short lived. Judgments, by contrast, are
    // retained to the end of the sweep. Store their sites relative to one
    // immutable initial map, including a tombstone for any removed site.
    fn cached(p: &Projection, initial: &Rc<InitialSites>) -> Self {
        let mut frame = Self::capture(p);
        frame.removed =
            initial.keys().filter(|s| !p.ladders.sites.contains_key(*s)).cloned().collect();
        frame.ladders.sites.retain(|at, l| initial.get(at) != Some(l));
        frame.initial_answers = initial.keys().map(|at| frame.checked.remove(at)).collect();
        frame.initial = Some(initial.clone());
        frame
    }
    fn restore(&self, p: &mut Projection) {
        p.ladders.clone_from(&self.ladders);
        if let Some(initial) = &self.initial {
            p.ladders.sites.extend(
                initial
                    .iter()
                    .filter(|(s, _)| {
                        !self.removed.contains(*s) && !self.ladders.sites.contains_key(*s)
                    })
                    .map(|(s, l)| (s.clone(), l.clone())),
            );
        }
        p.trials.clone_from(&self.trials);
        p.pins.clone_from(&self.local);
        p.shared_writes.clone_from(&self.shared);
        p.withdrawal.clone_from(&self.withdrawal);
        p.guards.clone_from(&self.guards);
        p.paired.clone_from(&self.paired);
        p.splits.clone_from(&self.splits);
        p.nominations.clone_from(&self.nominations);
        p.missing_view.clone_from(&self.missing_view);
        p.checked_slots.clone_from(&self.checked);
        if let Some(initial) = &self.initial {
            p.checked_slots.extend(
                initial
                    .keys()
                    .zip(&self.initial_answers)
                    .filter_map(|(at, v)| v.map(|v| (at.clone(), v))),
            );
        }
        p.nomination_votes.clear();
        p.directive_skips.clear();
    }
}

struct Engine<'a, 'b> {
    p: &'a mut Projection,
    basis: &'a Basis<'b>,
    offers: &'a mut Offers,
    context: Context<'b>,
    declare: &'a Declare<'a>,
    driver: &'a mut Driver,
    err: &'a mut dyn Write,
    movers: BTreeSet<Digest>,
    owned: BTreeSet<Digest>,
    retreat_report: retreat_report::Report,
    pins: pins::Queue,
    counts: Counts,
    judges: u64,
    discovered: BTreeMap<Digest, BTreeSet<Digest>>,
    changes: BTreeMap<Delta, Change>,
    directive_forms: new_only::Forms,
    initial: Rc<InitialSites>,
    input_sets: BTreeMap<protocol::Digest, ReaderFiles>,
}
impl protocol::Driver for Engine<'_, '_> {
    type Image = Prepared;
    type Evidence = Measured;
    type Error = Failure;
    fn identity(&self, image: &Prepared) -> protocol::ImageId {
        image.id
    }
    fn files<'a>(&self, image: &'a Prepared) -> &'a BTreeMap<Vec<u8>, protocol::Digest> {
        &image.files
    }
    fn judge(&mut self, image: &Prepared) -> Result<protocol::Judgment<Measured>> {
        self.evaluate(image, None)
    }
    fn judged_id(
        &self,
        original: protocol::ImageId,
        answer: &protocol::Judgment<Measured>,
    ) -> protocol::ImageId {
        protocol::ImageId { declared: answer.evidence.declared_id.0, ..original }
    }
    fn gate(&self, answer: &protocol::Judgment<Measured>) -> bool {
        answer.evidence.ready
    }
    fn retry(
        &mut self,
        image: &Prepared,
        reader: protocol::Digest,
        answer: &protocol::Judgment<Measured>,
    ) -> Result<protocol::Retry<Measured>> {
        let retry = self.evaluate(image, Some((Digest(reader), &answer.evidence)))?;
        // The publication evidence is folded across observers. A different
        // result for just one of them cannot certify that original fold.
        if retry.readers.get(&reader).is_some_and(|r| r.accepted) {
            Ok(protocol::Retry::Disagreed)
        } else {
            Ok(protocol::Retry::Rejected)
        }
    }
    fn propose(&mut self, c: &Control, ledger: &protocol::Ledger) -> Result<Vec<Unit>> {
        Ok(self.next_units(c, ledger))
    }
    fn project(&mut self, c: &Control, units: &[Unit]) -> Result<Option<Prepared>> {
        c.judgment.evidence.frame.restore(self.p);
        if !self.apply_units(c, units) {
            return Ok(None);
        }
        self.prepare(None)
    }
    fn site_retreat(&mut self, c: &Control) -> Vec<Unit> {
        self.retreat_report.begin(c, &self.owned);
        self.site_offers(c)
    }

    fn queue_pins(&mut self, answer: &protocol::Judgment<Measured>, _sites: &[Unit]) -> bool {
        self.start_pins(answer)
    }
    fn keep_retreat(&mut self) {
        self.retreat_report.keep();
    }

    fn retreat(
        &mut self,
        c: &Control,
        sites: &[Unit],
        readers: &BTreeSet<protocol::Digest>,
    ) -> Result<Option<Prepared>> {
        self.retreat_report.begin(c, &self.owned);
        let m = &c.judgment.evidence;
        if !m.verdict.missing.is_empty() || !m.verdict.no_pre_image.is_empty() {
            return Ok(None);
        }
        m.frame.restore(self.p);
        self.retreat_report.reset(sites);
        if !self.apply_units(c, sites) {
            return Ok(None);
        }
        if readers.is_empty() {
            return self.prepare(None);
        }
        // A binding failure can reject an otherwise clean reader. Use the
        // protocol's full rejection set for this single file withdrawal.
        let mut verdict = m.verdict.clone();
        verdict.rejected.retain(|id, _| readers.contains(&id.0));
        for &id in readers {
            verdict.rejected.entry(Digest(id)).or_default();
        }
        self.p.withdrawal.cost_files = Some(BTreeMap::new());
        if !self.p.withdraw(
            self.basis.tracks,
            &verdict,
            self.context.table,
            &self.movers,
            self.basis.round,
            m.refuted.clone(),
        ) {
            return Ok(None);
        }
        self.retreat_report.tier3(c, self.p, self.context.table, &self.movers);
        self.prepare(None)
    }
}

impl Engine<'_, '_> {
    fn forward(&mut self, first: Prepared) -> Result<protocol::Outcome<Prepared, Measured>> {
        protocol::run(
            self,
            first,
            self.basis.selected.iter().map(|o| o.id.0).collect(),
            self.basis.args.judge_rounds,
            6,
        )
    }
}

fn complete_map(basis: &Basis<'_>, driver: &mut Driver, err: &mut dyn Write) -> Result<bool> {
    Ok(basis.selected.len() == basis.plan.observers.len()
        && basis
            .tracks
            .iter()
            .all(|t| t.round0_status == Status::Ok && t.final_map_failure().is_none())
        && basis.pre_image_gaps(driver, err)?.is_empty())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    mut p: Projection,
    basis: &Basis<'_>,
    first_id: Digest,
    offers: &mut Offers,
    plan: &slip_reduce::fold::FoldOutput,
    context: Context<'_>,
    declare: &Declare<'_>,
    driver: &mut Driver,
    err: &mut dyn Write,
) -> Result<Outcome> {
    let movers: BTreeSet<_> = plan.mover_units.iter().copied().collect();
    let owned: BTreeSet<_> = movers.iter().chain(&plan.stayer_units).copied().collect();
    let complete = complete_map(basis, driver, err)?;
    let counts = Counts { joined: p.ladders.sites.len() as u64, ..Counts::default() };
    let pause = p.trace.pin_retreat.take();
    let mut engine = Engine {
        initial: Rc::new(p.ladders.sites.clone()),
        input_sets: BTreeMap::new(),
        p: &mut p,
        basis,
        offers,
        context,
        declare,
        driver,
        err,
        movers,
        owned: owned.clone(),
        retreat_report: retreat_report::Report::default(),
        pins: pins::Queue::default(),
        counts,
        judges: 0,
        discovered: BTreeMap::new(),
        changes: BTreeMap::new(),
        directive_forms: new_only::Forms::default(),
    };
    let mut result = if let Some(state) = pause {
        match engine.resume_pins(*state, complete)? {
            pins::Next::Replan(state, keys) => return Ok(engine.pause(*state, keys)),
            pins::Next::Finish(state) => {
                protocol::resume_files(&mut engine, *state, basis.args.judge_rounds)?
            }
        }
    } else {
        let first = engine.prepare(Some(first_id))?;
        let Some(first) = first.filter(|_| complete) else {
            let why = if complete { "pass_abandoned" } else { "incomplete_verification" };
            let counts = engine.counts;
            return Ok(Outcome::Done(Box::new(p.finish(
                None,
                why,
                counts,
                None,
                None,
                context.table,
                &owned,
                0,
                1,
                vec![],
            ))));
        };
        let result = engine.forward(first)?;
        if let Some(keys) = engine.pins.target() {
            return Ok(engine.pause(result, keys));
        }
        result
    };
    let mut report = protocol::report(&result);
    if let Some(c) = &result.control {
        engine.directive_forms.observe(c);
    }
    engine.directive_forms.report(&mut report, &result.ledger);
    let Engine { counts, judges, mut retreat_report, .. } = engine;
    if let Some(c) = &result.control {
        retreat_report.begin(c, &owned);
    }
    let mut winner = None;
    let mut stop = result.stop.as_str();
    let mut gate = None;
    let mut refutations = Vec::new();
    if let Some(c) = result.control.take() {
        let m = Rc::into_inner(c.judgment).expect("search released judgment cache").evidence;
        m.frame.restore(&mut p);
        p.placement = m.evidence;
        p.last_round = m.verdict.verify_round;
        if p.withdrawal.active() {
            p.withdrawal.rechecks.push(p.last_round);
        }
        if result.stop == protocol::Stop::Published {
            if !m.ready {
                return Err(Failure::Input("control failed the publication gate".into()));
            }
            let image = c.image;
            basis.publish(&image.set, image.set_id)?;
            winner = Some(Winner {
                carried: None,
                set_id: image.set_id,
                set: image.set,
                final_image: Some((Digest(c.id.overlay), image.overlay, image.lines)),
                sites: image.ordinary_sites,
                rejected: None,
            });
            stop = if image.unchanged { "base_verified" } else { "refusal_free" };
        }
        gate = Some(m.verdict);
        refutations = m.refutations;
    }
    let mut pass =
        p.finish(winner, stop, counts, None, gate, context.table, &owned, judges, 1, refutations);
    retreat_report.finish(&mut report, &pass, &owned);
    if let Value::Object(fields) = &mut pass.report {
        fields.push(("judged_control".into(), report));
    }
    Ok(Outcome::Done(Box::new(pass)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_reduce::ladder::{Piece, Proposal};

    #[test]
    fn wp550_cached_frame_restores_added_removed_and_replaced_sites() {
        let mut p = Projection::default();
        let at = |i| site(b"/h", i, i + 1);
        let mut offers = Proposals::default();
        for i in 0..100 {
            offers.add(Proposal {
                site: at(i),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"x".to_vec())]))],
                subjects: vec![Digest([1; 32])],
                unit: vec![],
            });
            p.checked_slots.insert(at(i), SiteAnswer::Confirmed);
        }
        p.ladders = offers.reduce(|_, _| Base { rank: 1, start: false });
        let initial = Rc::new(p.ladders.sites.clone());
        let original = Frame::cached(&p, &initial);
        assert!(original.ladders.sites.is_empty() && original.checked.is_empty());
        p.ladders.undo(&at(1));
        let moved = p.ladders.sites.remove(&at(2)).unwrap();
        p.ladders.sites.insert(at(101), moved);
        p.checked_slots.remove(&at(2));
        p.checked_slots.insert(at(101), SiteAnswer::Refuted);
        let changed = Frame::cached(&p, &initial);
        assert_eq!(changed.ladders.sites.len(), 2);
        assert_eq!(changed.checked.len(), 1);
        let captured = (p.ladders.clone(), p.checked_slots.clone());
        original.restore(&mut p);
        assert_eq!(p.ladders.sites, *initial);
        assert_eq!(p.checked_slots.len(), 100);
        assert!(p.checked_slots.values().all(|a| *a == SiteAnswer::Confirmed));
        changed.restore(&mut p);
        assert_eq!((p.ladders, p.checked_slots), captured);
    }
}
