//! WP-584. The judged control: the engine of `protocol`'s search. Each
//! projection starts from the last image that the search kept: no reader got worse in it, or
//! more gained by a round of several steps than got worse (WP-1157).
//! Nothing that a rejected trial selected reaches the next proposal.
//!
//! The run ends with an image that one comparison accepted whole, or with
//! none. A search never pins, and it never falls back to the ladder loop. If
//! it ends in a rejection, the run ends too and publishes nothing (WP-942).
//! Only with `--back-out` do the moving units that the rejection names stay,
//! and the next search starts from a new plan (`stay`).
use super::*;
use crate::migrate_run::one_pass::{MACRO_SPLIT, NOT_WRITTEN};
use crate::migrate_run::{protocol, spelling_query, waive};
use protocol::{Delta, Unit};
use std::cell::OnceCell;
use std::rc::Rc;
use std::time::Instant;
#[cfg(test)]
mod audit;
mod compare;
pub(in super::super) mod conflicts;
mod frame;
mod front_end;
mod late;
mod past;
mod prepare;
mod proposals;
pub(super) use proposals::directive;
mod rows;
mod stay;
mod written;
use compare::Measured;
pub(in super::super) use compare::stopped;
use frame::Frame;
use image::{Declare, Refused};
pub(super) use late::Failed;
pub(super) use past::LookPast;
use prepare::Prepared;
pub(super) use stay::Narrow;

type Control = protocol::Control<Prepared, Measured>;

struct Engine<'a, 'b> {
    p: &'a mut Projection,
    basis: &'a Basis<'b>,
    offers: &'a Offers,
    context: Context<'b>,
    declare: &'a Declare<'a>,
    driver: &'a mut Driver,
    err: &'a mut dyn Write,
    movers: BTreeSet<Digest>,
    owned: &'a BTreeSet<Digest>,
    counts: Counts,
    judges: u64,
    /// The first image of the search is judged, so the next one is of a batch that it tries.
    trial: bool,
    /// What the searches before this one left of `--judge-rounds`.
    budget: u64,
    /// The site and rung of every step offered so far.
    steps: BTreeMap<Delta, (Site, Rung)>,
    /// Those of them that write the new name of a pair alone ([`Engine::new_alone`]), with a reader
    /// that asks for it.
    alone: BTreeMap<Delta, Option<Digest>>,
    /// The places that step for nobody now: the digest settles what they find (WP-1128).
    withheld: BTreeSet<Site>,
    /// The search ended on an image that its end accepts ([`Engine::next_or_end`]).
    ends_accepted: bool,
    /// Every file that some image changed.
    written: BTreeSet<Vec<u8>>,
    inputs: BTreeMap<Digest, Rc<BTreeSet<Vec<u8>>>>,
    /// Steps that no image can take, with the last reason.
    unavailable: BTreeMap<Delta, String>,
    /// Readers that some whole image lost only because verify does not
    /// accept them, with the reasons and rows of the last time.
    stopped: compare::Stopped,
    /// Rejecting readers that the search did not select.
    outside: BTreeSet<Digest>,
    late: late::Late,
    front_end: front_end::FrontEnd,
    /// What each judged image refuted, for the list of causes.
    tried: conflicts::Tried,
    /// The images that a step of a directive leads to, for the same list.
    turned: BTreeMap<protocol::Digest, conflicts::Turned>,
    /// The number of the judgment of each image, as the lists of the judgments have it.
    numbers: BTreeMap<protocol::Digest, u64>,
    /// The rounds that were kept although readers got worse (WP-1157).
    kept: Vec<conflicts::worse::Round>,
}

impl protocol::Driver for Engine<'_, '_> {
    type Image = Prepared;
    type Evidence = Measured;
    type Error = Failure;

    fn identity(&self, image: &Prepared) -> protocol::ImageId {
        image.id
    }

    fn files<'a>(&self, image: &'a Prepared) -> &'a protocol::Files {
        &image.files
    }

    fn settled(&mut self, image: &mut Prepared) {
        image.settle();
    }

    fn judge(&mut self, image: &Prepared) -> Result<protocol::Judgment<Measured>> {
        let answer = self.evaluate(image, None)?;
        let m = &answer.evidence;
        self.numbers.insert(image.id.overlay, self.driver.judge_passes());
        self.late.judged.insert(image.id, [m.misnamed.clone(), m.failures.clone()]);
        self.front_end.judged(image.id, m);
        if self.basis.args.rounds_dir.is_some() {
            conflicts::refuted(&mut self.tried, m, self.context.table);
            if let Some(turned) = self.turned.get_mut(&image.id.overlay) {
                turned.says(m);
            }
            let untried = self.untried(m)?;
            self.list_judgment(image, &answer, &untried)?;
        }
        self.trial = true;
        Ok(answer)
    }

    fn goes_back(&self, c: &Control, batch: &[Unit]) -> bool {
        self.gives_up_late(&c.judgment.evidence, batch)
    }

    fn refutes(
        &self,
        trial: &protocol::Judgment<Measured>,
        batch: &[Unit],
    ) -> BTreeSet<protocol::UnitId> {
        self.refuted_texts(&trial.evidence, batch)
    }

    /// With `--back-out` the search has to find the units at fault: what they name stays.
    fn ends_when_worse(&self) -> bool {
        !self.basis.args.back_out
    }

    fn kept_worse(&mut self, trial: &protocol::Trial) {
        let number = trial.image.and_then(|id| self.numbers.get(&id.overlay)).copied();
        let round = conflicts::worse::Round::of(trial, &self.steps, number);
        slip_exec::progress::note(|| round.note());
        self.kept.push(round);
    }

    fn gate(&self, answer: &protocol::Judgment<Measured>) -> bool {
        answer.evidence.publishes
    }

    fn retry(
        &mut self,
        image: &Prepared,
        reader: protocol::Digest,
        _: &protocol::Judgment<Measured>,
    ) -> Result<protocol::Retry<Measured>> {
        // The gate folds all readers. A different answer of one of them
        // cannot correct the fold it was part of.
        let again = self.evaluate(image, Some(Digest(reader)))?;
        Ok(if again.readers.get(&reader).is_some_and(|r| r.accepted) {
            protocol::Retry::Disagreed
        } else {
            protocol::Retry::Rejected
        })
    }

    fn propose(&mut self, c: &Control, ledger: &protocol::Ledger) -> Result<Vec<Unit>> {
        #[cfg(test)]
        self.audit(c)?;
        self.next_or_end(c, ledger)
    }

    fn project(&mut self, c: &Control, units: &[Unit]) -> Result<Option<Prepared>> {
        let deltas = units.iter().flat_map(|u| &u.deltas);
        if !self.apply(&c.judgment.evidence.frame, deltas) {
            return Ok(None);
        }
        let image = self.prepare_like(None, Some(&c.judgment.evidence.frame))?.ok();
        self.projected(image.as_ref(), units);
        Ok(image)
    }

    fn project_each(
        &mut self,
        c: &Control,
        units: &[Unit],
        each: protocol::Each<'_, Self, Prepared>,
    ) -> Result<()> {
        self.prepare_each(&c.judgment.evidence.frame, units, each)
    }
}

impl Engine<'_, '_> {
    /// WP-1091. Write what the image that was just judged shows, before the search goes on: a
    /// run that is stopped has this list. Nothing is accepted here and nothing noted.
    fn list_judgment(
        &self,
        image: &Prepared,
        answer: &protocol::Judgment<Measured>,
        untried: &late::Untried,
    ) -> Result<()> {
        // A plan that looks past a collision starts when the list of the run is written.
        let first = self.p.trace.past.plans == 0;
        let Some(dir) = self.basis.args.rounds_dir.as_ref().filter(|_| first) else {
            return Ok(());
        };
        let number = self.driver.judge_passes();
        if let Some(given) = conflicts::given(dir, number, self.basis.args.policy.as_deref()) {
            slip_exec::progress::note(|| {
                let given = given.display();
                format!("list of judgment {number}: not written, {given} is the given steps file")
            });
            return Ok(());
        }
        let since = Instant::now();
        let (id, images) = (Digest(image.id.overlay), &self.driver.images);
        let equal_by = |reader| images.found_equal(id, reader);
        let refused = answer.readers.iter().filter(|(_, reader)| !reader.accepted);
        let refused = refused.map(|(&id, _)| Digest(id)).collect();
        let mut judged = self.judged(image, &answer.evidence, refused, (untried, &equal_by));
        let in_core = if judged.digest_judges { judged.in_core()? } else { Vec::new() };
        judged.for_texts = &in_core;
        let (path, items) = past::write_judgment(dir, number, self.trial, judged.by_itself()?)?;
        slip_exec::progress::note(|| {
            let (s, path) = (since.elapsed().as_secs_f64(), path.display());
            format!("list of judgment {number}: {items} items, {s:.1} s, {path}")
        });
        Ok(())
    }

    /// What is asked of a judged image that the search can still go on from.
    fn judged<'s>(
        &'s self,
        image: &'s Prepared,
        m: &'s Measured,
        refused: BTreeSet<Digest>,
        (untried, equal_by): (&'s late::Untried, &'s dyn Fn(Digest) -> Option<&'static str>),
    ) -> conflicts::Judged<'s> {
        let (basis, images, id) = (self.basis, &self.driver.images, Digest(image.id.overlay));
        conflicts::Judged {
            m,
            tried: &self.tried,
            untried,
            front_end: basis.args.spelling_query.uses().then_some(&self.front_end),
            accepted: refused.is_empty() && m.publishes,
            refused,
            image: (&image.overlay, &image.movers),
            proposed: &self.movers,
            plan: basis.fold,
            owned: self.owned,
            decided: images.decided(Some(id), basis.selected.len()),
            equal_by,
            table: self.context.table,
            p: self.p,
            basis,
            root: conflicts::Root::of(basis.args),
            for_texts: &[],
            digest_judges: images.digest_judges(id),
            line: self.driver.name_text.as_ref(),
            spaces: OnceCell::new(),
        }
    }

    /// Whether the end of the search would accept this image as it is, without a `waive` line
    /// of the steps file. Nothing is accepted here.
    fn end_accepts(&self, c: &Control) -> Result<bool> {
        let refused = c.rejected().into_iter().map(Digest);
        let refused = refused.chain(self.outside.iter().copied()).collect();
        let untried = late::Untried::default();
        let m = &c.judgment.evidence;
        self.judged(&c.image, m, refused, (&untried, &|_| None)).end_accepts()
    }

    /// Takes note of the image that the projection has now, with these units, if one can hold it.
    fn projected(&mut self, image: Option<&Prepared>, units: &[Unit]) {
        self.late.image = image.map(|image| image.id);
        if let Some(id) = self.late.image {
            self.front_end.projected(id, &self.p.ladders);
            if self.basis.args.rounds_dir.is_some() {
                self.turn(id, units);
            }
        }
    }

    /// Keep what the directives that these units step say in the image.
    fn turn(&mut self, id: protocol::ImageId, units: &[Unit]) {
        let steps = units.iter().flat_map(|unit| &unit.deltas).filter_map(|d| self.steps.get(d));
        let form = |at| proposals::form(self.context.table, |at| self.p.ladders.sites.get(at), at);
        let forms: BTreeMap<_, _> =
            steps.filter_map(|(at, _)| Some((at.clone(), form(at)?))).collect();
        if !forms.is_empty() {
            self.turned.insert(id.overlay, conflicts::Turned::new(forms));
        }
    }

    /// Search from the image of the first edit set, if there is one.
    fn start(
        &mut self,
        complete: bool,
        first_id: Digest,
    ) -> Result<std::result::Result<protocol::Outcome<Prepared, Measured>, Refused>> {
        if !complete {
            return Ok(Err("incomplete_verification".into()));
        }
        match self.prepare(Some(first_id))? {
            Ok(first) => self.search(first).map(Ok),
            Err(why) => Ok(Err(why)),
        }
    }

    fn search(&mut self, first: Prepared) -> Result<protocol::Outcome<Prepared, Measured>> {
        #[cfg(test)]
        audit::start();
        let readers = self.basis.selected.iter().map(|o| o.id.0).collect();
        let result = protocol::run(self, first, readers, self.budget)?;
        #[cfg(test)]
        result.control.iter().try_for_each(|c| self.audit(c))?;
        Ok(result)
    }
}

// The caller plans again as often as it is asked to, and a search starts
// afresh with each plan. Each time more units stay, so that ends.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_lines, reason = "one loop: judge, publish or list, propose")]
pub(super) fn run(
    mut p: Projection,
    basis: &Basis<'_>,
    (first_id, basis_id): (Digest, Digest),
    offers: &Offers,
    plan: &FoldOutput,
    context: Context<'_>,
    declare: &Declare<'_>,
    driver: &mut Driver,
    err: &mut dyn Write,
) -> Result<Outcome> {
    // The caller can plan again. A list is of the last plan alone, and of those
    // that only look past what it shows.
    let looks_past = p.trace.past.plans > 0;
    // WP-992: a plan with a gap is listed as well, whoever accepts its image.
    let lists = looks_past || !basis.plan_gaps.is_empty();
    let mut next = None;
    if let Some(dir) = basis.args.rounds_dir.as_ref().filter(|_| !looks_past) {
        conflicts::clear(dir, basis.args.policy.as_deref(), Some(basis.given))?;
    }
    let movers: BTreeSet<_> = plan.mover_units.iter().copied().collect();
    let owned = movers.iter().chain(&plan.stayer_units).copied().collect();
    let complete = complete_map(basis, driver, err)?;
    let mut counts = std::mem::take(&mut p.trace.counts);
    counts.joined = p.ladders.sites.len() as u64;
    let judged = p.trace.judges;
    if complete && p.keep_unwritten(basis, first_id, (context.table, &plan.stay_why))? {
        let pins = Pins::Exactly(p.trace.pins_with([]));
        return Ok(p.plan_again((basis.round, basis_id, 0), counts, judged, pins));
    }
    let mut engine = Engine {
        counts,
        judges: judged,
        trial: false,
        budget: basis.args.judge_rounds.saturating_sub(judged),
        p: &mut p,
        basis,
        offers,
        context,
        declare,
        driver,
        err,
        movers,
        owned: &owned,
        steps: BTreeMap::new(),
        alone: BTreeMap::new(),
        withheld: BTreeSet::new(),
        ends_accepted: false,
        written: BTreeSet::new(),
        inputs: BTreeMap::new(),
        unavailable: BTreeMap::new(),
        stopped: BTreeMap::new(),
        outside: BTreeSet::new(),
        late: late::Late::default(),
        front_end: front_end::FrontEnd::default(),
        tried: conflicts::Tried::new(),
        turned: BTreeMap::new(),
        numbers: BTreeMap::new(),
        kept: Vec::new(),
    };
    let searched = engine.start(complete, first_id)?;
    let end = searched.as_ref().ok().and_then(|result| result.control.as_ref());
    let end = end.map(|c| &c.judgment.evidence);
    engine.front_end.count(end, &mut engine.driver.spelling_query.uses);
    let untried = match end.filter(|_| basis.args.rounds_dir.is_some()) {
        Some(m) => engine.untried(m)?,
        None => late::Untried::default(),
    };
    // Another end of the search comes again, whatever its limit.
    let limited = |end: &str| matches!(end, "budget" | "nothing_to_propose");
    let goes_on =
        engine.late_is_over() && searched.as_ref().is_ok_and(|result| limited(result.forward_stop));
    let untried = late::Untried { goes_on, ..untried };
    let left = goes_on && !untried.at.is_empty();
    let Engine {
        counts,
        judges,
        outside,
        unavailable,
        steps,
        stopped,
        movers,
        mut tried,
        turned,
        front_end,
        ends_accepted,
        kept,
        ..
    } = engine;
    let ended = searched.as_ref().ok().and_then(|r| conflicts::worse::Round::last(r, &steps));
    if let Some(round) = &ended {
        slip_exec::progress::note(|| round.note());
    }
    let worse = conflicts::worse::Worse { kept, last: ended };
    if let Ok(result) = &searched {
        conflicts::lost(&mut tried, &turned, &steps, &result.generations);
        p.read_holds(basis.round, result, &movers);
        // Nothing has to stay for an image that is accepted below (WP-1128).
        if !ends_accepted
            && let Some(round) =
                p.back_out(result, &movers, context.table, basis, driver, judges)?
        {
            let pins = Pins::Exactly(p.trace.run.pins());
            return Ok(p.plan_again((basis.round, basis_id, round), counts, judges, pins));
        }
    }
    let (mut winner, mut held, mut gate) = (None, BTreeMap::new(), None);
    let mut refutations = Vec::new();
    let mut trace;
    let stop = match searched {
        // WP-992: the units without a plan are listed also if there is nothing to judge.
        Err(Refused { why, .. }) if !basis.plan_gaps.is_empty() && !looks_past => {
            slip_exec::progress::next("list");
            slip_exec::progress::begin_uncounted("list #", "items");
            let (m, image) = (Measured::nothing(Frame::capture(&p)), BTreeSet::new());
            let judged = conflicts::Judged {
                m: &m,
                tried: &tried,
                untried: &untried,
                front_end: basis.args.spelling_query.uses().then_some(&front_end),
                refused: basis.selected.iter().map(|o| o.id).collect(),
                image: (&m.image, &image),
                proposed: &movers,
                plan,
                owned: &owned,
                decided: driver.images.decided(None, basis.selected.len()),
                equal_by: &|_| None,
                table: context.table,
                p: &p,
                basis,
                root: conflicts::Root::of(basis.args),
                accepted: false,
                for_texts: &[],
                digest_judges: false,
                line: driver.name_text.as_ref(),
                spaces: OnceCell::new(),
            };
            let list = judged.unjudged()?;
            p.list_alone(list, basis)?;
            trace = no_image(crate::migrate_run::one_pass::CONFLICTS, why);
            crate::migrate_run::one_pass::CONFLICTS
        }
        Err(Refused { stop, why }) => {
            trace = no_image(stop, why);
            stop
        }
        Ok(mut result) => {
            trace = protocol::report(&result);
            if let Value::Object(fields) = &mut trace {
                let unavailable = unavailable.iter().map(|(delta, why)| (&steps[delta].0, &**why));
                fields.extend(left_out(&outside, unavailable));
            }
            let mut stop = result.stop.as_str();
            let accepted = result.stop == protocol::Stop::Published;
            // Such an image has stays that nobody declared (WP-980). A plan with a gap
            // ends as one, whatever else is not written (WP-992).
            let split = conflicts::splits(&p, basis, plan).next().is_some();
            let publishes = accepted && !lists && p.trace.gaps.is_empty() && !split;
            if accepted && !publishes && !lists {
                stop = if split { MACRO_SPLIT } else { NOT_WRITTEN };
                set_stop(&mut trace, stop);
            }
            if let Some(why) = waive::no_list(&driver.waivers).filter(|_| publishes) {
                return Err(Failure::Input(why));
            }
            if let Some(c) = result.control.take() {
                let rejected = c.rejected();
                if let Value::Object(fields) = &mut trace {
                    let m = &c.judgment.evidence;
                    fields.extend(m.acceptance(stopped, &rejected, basis.tracks));
                    fields.extend(m.unchanged(basis)?);
                }
                let answer = Rc::into_inner(c.judgment).expect("the search dropped its cache");
                let mut m = answer.evidence;
                driver.images.ends_on(Digest(c.id.overlay));
                m.frame.restore(&mut p);
                p.last_round = m.verdict.verify_round;
                let mut unpublished = None;
                if !publishes {
                    slip_exec::progress::next("list");
                    slip_exec::progress::begin_uncounted("list #", "items");
                    let mut judged = conflicts::Judged {
                        m: &m,
                        tried: &tried,
                        untried: &untried,
                        front_end: basis.args.spelling_query.uses().then_some(&front_end),
                        refused: rejected.iter().map(|&id| Digest(id)).chain(outside).collect(),
                        image: (&c.image.overlay, &c.image.movers),
                        proposed: &movers,
                        plan,
                        owned: &owned,
                        decided: driver.images.decided(None, basis.selected.len()),
                        equal_by: &|id| driver.images.found_equal(Digest(c.id.overlay), id),
                        table: context.table,
                        p: &p,
                        basis,
                        root: conflicts::Root::of(basis.args),
                        accepted,
                        for_texts: &[],
                        digest_judges: driver.images.digest_judges(Digest(c.id.overlay)),
                        line: driver.name_text.as_ref(),
                        spaces: OnceCell::new(),
                    };
                    // No plan that looks past a collision is published, so no item is of it.
                    let waivers = if looks_past { &[][..] } else { &driver.waivers[..] };
                    // The report counts each reader by itself, also where no line is asked.
                    let image = Digest(c.id.overlay);
                    let by_digest = driver.images.digest_judges(image);
                    let in_core = if by_digest { judged.in_core()? } else { Vec::new() };
                    judged.for_texts = &in_core;
                    let applied = judged.apply(waivers, result.stop)?;
                    let mut held = rejected.clone();
                    match &applied {
                        conflicts::Applied::Accepted(..) => held.clear(),
                        conflicts::Applied::Refused(_, over, by_texts) => {
                            // They hold nothing back.
                            let texts = by_texts.readers();
                            let accepted = |id| over.is(id) || texts.contains(&id);
                            held.retain(|id| !accepted(Digest(*id)));
                        }
                        conflicts::Applied::Wrong(.., refused) => {
                            held.retain(|id| refused.contains(&Digest(*id)));
                        }
                    }
                    let got_worse = judged.got_worse(&worse, &held);
                    if let conflicts::Applied::Refused(list, ..)
                    | conflicts::Applied::Wrong(list, ..) = &applied
                        && !looks_past
                    {
                        driver.spelling_query.uses.gaps_by_word =
                            conflicts::front_end_words(&list.0);
                    }
                    let in_core = in_core.iter().map(|(id, class, _)| (*id, *class));
                    driver.images.note_in_core(image, in_core);
                    match applied {
                        conflicts::Applied::Accepted(waived, over) => {
                            for reader in waived.each() {
                                m.verdict.waive(reader);
                            }
                            m.verdict.overrule(&over);
                            driver.accept_over(image, over, &mut m.verdict.over);
                            driver.waive(image, waived);
                        }
                        conflicts::Applied::Refused(mut list, over, by_texts) => {
                            let end = (result.stop, result.forward_stop);
                            let mut why = m.why_stopped(end, &held, left);
                            why.extend(got_worse);
                            let again = driver.again.field();
                            let told = why.iter().cloned().chain(again).collect();
                            conflicts::say_why(&mut list.0, told);
                            if let Value::Object(fields) = &mut trace {
                                fields.extend(why);
                            }
                            let why = m.unpublished(&held, basis.tracks, &p);
                            driver.images.overrule(image, over, &mut m.verdict.over);
                            driver.note_waived(image, by_texts);
                            unpublished = Some((why, list));
                        }
                        conflicts::Applied::Wrong(mut list, why, _) => {
                            let end = (result.stop, result.forward_stop);
                            let mut said = m.why_stopped(end, &held, left);
                            said.extend(got_worse);
                            said.extend(driver.again.field());
                            conflicts::say_why(&mut list.0, said);
                            p.list_alone(list, basis)?;
                            return Err(Failure::Input(why));
                        }
                    }
                }
                if let Some((why, list)) = unpublished {
                    if let Value::Object(fields) = &mut trace {
                        fields.push(("unpublished".into(), why));
                    }
                    if accepted && !basis.plan_gaps.is_empty() {
                        // Every reader accepts it, and the plan alone holds it back.
                        stop = crate::migrate_run::one_pass::CONFLICTS;
                        set_stop(&mut trace, stop);
                    }
                    if p.look_past(list, basis, context.table, judges)? {
                        let pins = Pins::Exactly(p.trace.pins_with([]));
                        if looks_past {
                            let at = (basis.round, basis_id, p.last_round);
                            p.trace.past.searched.push(trace);
                            return Ok(p.plan_again(at, counts, judges, pins));
                        }
                        let mut trace = Trace { counts: counts.clone(), judges, ..p.trace.clone() };
                        // The list has them already.
                        trace.gaps.clear();
                        let survey = std::mem::take(&mut p.survey);
                        next = Some(Replan { survey, pins, trace, end: None });
                    }
                } else {
                    let image = c.image;
                    basis.publish(&image.set, image.set_id)?;
                    let overlay = image.stored_overlay(basis.store)?;
                    p.placement = m.evidence;
                    stop = if image.unchanged { "base_verified" } else { "refusal_free" };
                    held = if image.unchanged { std::mem::take(&mut p.held) } else { image.holds };
                    winner = Some(Winner {
                        set_id: image.set_id,
                        set: image.set,
                        final_image: Some((Digest(c.id.overlay), overlay, image.lines)),
                    });
                }
                gate = Some(m.verdict);
                refutations = m.refutations;
            }
            stop
        }
    };
    if looks_past {
        p.trace.past.searched.push(trace);
        return Ok(Outcome::LookedPast(Box::new(p.trace.past)));
    }
    if let Value::Object(fields) = &mut trace {
        fields.extend(p.trace.past.written().map(|at| (conflicts::FIELD.into(), at)));
        fields.extend(p.stayed());
        fields.extend(driver.again.field());
        if !p.trace.gaps.is_empty() {
            fields.push((unwritten::GAPS.into(), p.trace.gaps(context.table)));
        }
    }
    let gate = (gate, refutations);
    let mut pass =
        p.finish(winner, stop, counts, None, gate, context.table, &owned, held, judges, 1);
    if let Value::Object(fields) = &mut pass.report {
        fields.push(("judged_control".into(), trace));
    }
    let pass = Box::new(pass);
    Ok(match next {
        Some(next) => Outcome::Replan(Box::new(Replan { end: Some(pass), ..next })),
        None => Outcome::Done(pass),
    })
}

/// The end of the search is not that of the run.
fn set_stop(trace: &mut Value, stop: &str) {
    let Value::Object(fields) = trace else { return };
    if let Some((_, old)) = fields.iter_mut().find(|(key, _)| key == "stop") {
        *old = Value::Str(stop.into());
    }
}

/// The report of a search that had no first image.
fn no_image(stop: &str, why: String) -> Value {
    json_obj(vec![
        ("stop", Value::Str(stop.into())),
        ("judgments", json_u64(0)),
        ("why", Value::Str(why)),
    ])
}

/// The readers that no trial asked for, and the steps that had no image.
fn left_out<'a>(
    outside: &BTreeSet<Digest>,
    unavailable: impl Iterator<Item = (&'a Site, &'a str)>,
) -> [(String, Value); 2] {
    let outside = outside.iter().map(|id| Value::Str(id.to_string())).collect();
    let steps = unavailable.map(|(at, why)| {
        json_obj(vec![("site", blame::location(at)), ("why", Value::Str(why.into()))])
    });
    [
        ("outside_readers".into(), Value::Array(outside)),
        ("unavailable_steps".into(), Value::Array(steps.collect())),
    ]
}

/// Name the readers that kept the image from being published. An accepted
/// image without an edit (`unchanged`) is no publication. If it has none
/// because of what stays, the first reader that was rejected is named. First
/// is by path: the summary orders readers by an id that differs with the
/// directory of the tree.
pub(in super::super) fn text(out: &mut dyn Write, ladders: &Value, unchanged: bool) {
    let Some(control) = ladders.get("judged_control") else { return };
    let field = |v: &Value, key| v.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let rows = |v: &Value, key| {
        v.get(key).and_then(Value::as_array).map(<[Value]>::to_vec).unwrap_or_default()
    };
    let judgments = control.get("judgments").and_then(Value::as_u64).unwrap_or_default();
    let nothing = unchanged && field(control, "stop") == "published";
    let stop = if nothing { "nothing to publish".into() } else { field(control, "stop") };
    let _ = writeln!(out, "judged control: {stop}, {judgments} judgment(s)");
    if nothing
        && let Some(stay) = rows(control, "stays").first()
        && let Some(why) = stay.get("unpublished")
        && let Some(reader) =
            rows(why, "readers").into_iter().min_by_key(|reader| field(reader, "main"))
    {
        let main = field(&reader, "main");
        // Only a whole file has its cause in words.
        let file = rows(stay, "files").into_iter().find(|file| field(file, "main") == main);
        let row = rows(&reader, "rows").first().map(|row| field(row, "reason"));
        let why = file.map(|file| field(&file, "why")).or(row).unwrap_or_default();
        let _ = writeln!(out, "first rejected {main}: {why}");
    }
    if control.get("why").is_some() {
        let _ = writeln!(out, "no image: {}", field(control, "why"));
    }
    // For a whole file its count is enough here. The report has the units.
    let named = |stay: &Value| {
        let files = rows(stay, "files");
        if files.is_empty() { (rows(stay, "units"), files) } else { (Vec::new(), files) }
    };
    let whole = |file: &Value| match &*field(file, "reason") {
        "file" => format!("all of {}", field(file, "main")),
        written::REASON => {
            format!("all that is written for in what {} reads", field(file, "main"))
        }
        _ => format!("all that {} reads", field(file, "main")),
    };
    let (mut files, mut kept) = (Vec::new(), Vec::new());
    for stay in rows(control, "stays") {
        kept.extend(rows(&stay, "sites"));
        let (units, more) = named(&stay);
        for unit in units {
            let _ = writeln!(out, "stays {}: {}", field(&unit, "name"), field(&unit, "reason"));
        }
        files.extend(more);
    }
    let held = |file: &Value| file.get("held").and_then(Value::as_u64).unwrap_or_default();
    files.sort_by_key(|file| (std::cmp::Reverse(held(file)), field(file, "main")));
    for file in files {
        let _ = writeln!(
            out,
            "stays {}: {} mover(s) held back, {}",
            whole(&file),
            held(&file),
            field(&file, "why")
        );
    }
    let place = |site: &Value| {
        let line = site.get("line").and_then(Value::as_u64);
        (field(site, "file"), line, field(site, "main"))
    };
    kept.sort_by_key(place);
    for (file, line, main) in kept.iter().map(place) {
        let line = line.map_or_else(String::new, |line| format!(":{line}"));
        let _ = writeln!(out, "kept as written {file}{line}: for {main}");
    }
    if let Some(stay) = control.get("refused_stay") {
        let (units, files) = named(stay);
        let what = units.iter().map(|unit| field(unit, "name")).chain(files.iter().map(whole));
        for what in what {
            let _ = writeln!(out, "cannot stay {what}: {}", field(stay, "why"));
        }
    }
    for reader in rows(control, "overruled") {
        let omitted = reader.get("omitted").and_then(Value::as_u64).unwrap_or_default();
        let found = rows(&reader, "rows").len() as u64 + omitted;
        let _ = writeln!(out, "unchanged, not decided {} rows={found}", field(&reader, "main"));
    }
    let Some(why) = control.get("unpublished") else { return };
    for reader in rows(why, "readers") {
        let listed = rows(&reader, "rows");
        let _ = writeln!(out, "rejected {} rows={}", field(&reader, "main"), listed.len());
        for row in listed {
            for site in rows(&row, "sites") {
                let lo = site.get("lo").and_then(Value::as_u64).unwrap_or_default();
                let _ =
                    writeln!(out, "  {} at {}:{lo}", field(&row, "reason"), field(&site, "path"));
            }
        }
    }
    for issue in rows(why, "issues") {
        let _ = writeln!(out, "blocked by {} {}", field(&issue, "cause"), field(&issue, "why"));
    }
}

#[cfg(test)]
mod tests;
