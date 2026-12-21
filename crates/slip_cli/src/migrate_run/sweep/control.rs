//! WP-550. Each projection starts from the last accepted whole image.
//! Nothing selected by a rejected trial is carried to the next proposal.
use super::*;
use crate::migrate_run::protocol;
use protocol::{Delta, Unit};
use std::rc::Rc;
mod compare;
mod prepare;
mod proposals;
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
struct Frame {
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
}
impl Frame {
    fn capture(p: &Projection) -> Self {
        Self {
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
        }
    }
    fn restore(&self, p: &mut Projection) {
        p.ladders.clone_from(&self.ladders);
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
    counts: Counts,
    judges: u64,
    discovered: BTreeMap<Digest, BTreeSet<Digest>>,
    changes: BTreeMap<Delta, Change>,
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
    fn retry(
        &mut self,
        image: &Prepared,
        reader: protocol::Digest,
        answer: &mut protocol::Judgment<Measured>,
    ) -> Result<()> {
        let retry = self.evaluate(image, Some((Digest(reader), &answer.evidence)))?;
        if retry.readers.get(&reader).is_some_and(|r| r.accepted) {
            // A one-reader comparison cannot authorize publication. The
            // verdict and all claims must refer to a single complete pass.
            *answer = self.evaluate(image, None)?;
        }
        Ok(())
    }
    fn propose(&mut self, c: &Control, ledger: &protocol::Ledger) -> Result<Vec<Unit>> {
        self.next_units(c, ledger)
    }
    fn project(&mut self, c: &Control, units: &[Unit]) -> Result<Option<Prepared>> {
        c.judgment.evidence.frame.restore(self.p);
        if !self.apply_units(c, units) {
            return Ok(None);
        }
        self.prepare(None)
    }
    fn retreat(&mut self, c: &Control) -> Result<Option<Prepared>> {
        let m = &c.judgment.evidence;
        if !m.verdict.missing.is_empty() || !m.verdict.no_pre_image.is_empty() {
            return Ok(None);
        }
        m.frame.restore(self.p);
        if !self.p.withdraw(
            self.basis.tracks,
            &m.verdict,
            self.context.table,
            &self.movers,
            self.basis.round,
            m.refuted.clone(),
        ) {
            return Ok(None);
        }
        self.prepare(None)
    }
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
    let owned = movers.iter().chain(&plan.stayer_units).copied().collect();
    let complete = basis.selected.len() == basis.plan.observers.len()
        && basis
            .tracks
            .iter()
            .all(|t| t.round0_status == Status::Ok && t.final_map_failure().is_none())
        && basis.pre_image_gaps(driver, err)?.is_empty();
    let counts = Counts { joined: p.ladders.sites.len() as u64, ..Counts::default() };
    let mut engine = Engine {
        p: &mut p,
        basis,
        offers,
        context,
        declare,
        driver,
        err,
        movers,
        counts,
        judges: 0,
        discovered: BTreeMap::new(),
        changes: BTreeMap::new(),
    };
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
    let mut result = protocol::run(
        &mut engine,
        first,
        basis.selected.iter().map(|o| o.id.0).collect(),
        basis.args.judge_rounds,
        6,
    )?;
    let report = protocol::report(&result);
    let Engine { counts, judges, .. } = engine;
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
        refutations = m.blame.refutations;
    }
    let mut pass =
        p.finish(winner, stop, counts, None, gate, context.table, &owned, judges, 1, refutations);
    if let Value::Object(fields) = &mut pass.report {
        fields.push(("judged_control".into(), report));
    }
    Ok(Outcome::Done(Box::new(pass)))
}
