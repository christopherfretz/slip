//! WP-584. The judged control: the engine of `protocol`'s search. Each
//! projection starts from the last image in which no reader got worse.
//! Nothing that a rejected trial selected reaches the next proposal.
//!
//! The run ends with an image that one comparison accepted whole, or with
//! none. A search never pins, and it never falls back to the ladder loop. If
//! it ends in a rejection that names moving units, those stay, and the next
//! search starts from a new plan (`stay`).
use super::*;
use crate::migrate_run::protocol;
use protocol::{Delta, Unit};
use std::rc::Rc;
mod apart;
#[cfg(test)]
mod audit;
mod compare;
mod prepare;
mod proposals;
mod rows;
mod stay;
use compare::Measured;
use image::{Declare, Refused};
use prepare::Prepared;

type Control = protocol::Control<Prepared, Measured>;

/// All of the projection that a trial can change.
struct Frame {
    splits: BTreeMap<Site, BTreeSet<blame::directives::Split>>,
    paired: BTreeSet<Site>,
    nominations: BTreeMap<Site, BTreeSet<directives::Choice>>,
    guards: BTreeMap<Site, (Digest, String)>,
    ladders: Ladders,
    trials: Trials,
    withdrawal: withdraw::Withdrawal,
    checked_slots: BTreeMap<Site, SiteAnswer>,
    pins: BTreeSet<Digest>,
    held: BTreeMap<Digest, Hold>,
}

impl Frame {
    // No `..`: whoever adds a field to the projection decides here whether a
    // failed trial has to undo it.
    fn capture(p: &Projection) -> Self {
        let Projection {
            splits,
            paired,
            nominations,
            guards,
            ladders,
            trials,
            withdrawal,
            checked_slots,
            pins,
            held,
            // Facts of the map. No comparison writes them.
            declarations: _,
            definitions: _,
            stringized: _,
            refusals: _,
            contested: _,
            // The same, but for `directive_sites` and `alias_slots`, which each
            // comparison fills afresh before it reads them.
            survey: _,
            // Records of the whole run, for the report.
            trace: _,
            blame: _,
            impacts: _,
            evidence: _,
            history: _,
            steps: _,
            explain: _,
            // Only the ladder loop's repairs read or write it.
            exhausted_units: _,
            // Set once, from the published comparison.
            placement: _,
            last_round: _,
        } = p;
        Self {
            splits: splits.clone(),
            paired: paired.clone(),
            nominations: nominations.clone(),
            guards: guards.clone(),
            ladders: ladders.clone(),
            trials: trials.clone(),
            withdrawal: withdrawal.clone(),
            checked_slots: checked_slots.clone(),
            pins: pins.clone(),
            held: held.clone(),
        }
    }

    fn restore(&self, p: &mut Projection) {
        let Self {
            splits,
            paired,
            nominations,
            guards,
            ladders,
            trials,
            withdrawal,
            checked_slots,
            pins,
            held,
        } = self;
        p.splits.clone_from(splits);
        p.paired.clone_from(paired);
        p.nominations.clone_from(nominations);
        p.guards.clone_from(guards);
        p.ladders.clone_from(ladders);
        p.trials.clone_from(trials);
        p.withdrawal.clone_from(withdrawal);
        p.checked_slots.clone_from(checked_slots);
        p.pins.clone_from(pins);
        p.held.clone_from(held);
    }
}

struct Engine<'a, 'b> {
    p: &'a mut Projection,
    basis: &'a Basis<'b>,
    offers: &'a Offers,
    context: Context<'b>,
    declare: &'a Declare<'a>,
    driver: &'a mut Driver,
    err: &'a mut dyn Write,
    movers: BTreeSet<Digest>,
    counts: Counts,
    judges: u64,
    /// What the searches before this one left of `--judge-rounds`.
    budget: u64,
    /// The site and rung of every step offered so far.
    steps: BTreeMap<Delta, (Site, Rung)>,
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

    fn judge(&mut self, image: &Prepared) -> Result<protocol::Judgment<Measured>> {
        self.evaluate(image, None)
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
        self.next_units(&c.judgment.evidence, ledger, false)
    }

    /// The original text of a site whose entity moves. It is right where the
    /// same bytes mean something else in another inclusion.
    fn last_resort(&mut self, c: &Control, ledger: &protocol::Ledger) -> Result<Vec<Unit>> {
        c.judgment.evidence.frame.restore(self.p);
        self.p.remember_refuted(self.context.table, &c.judgment.evidence.failures);
        if self.p.trace.originals_tried {
            return Ok(Vec::new());
        }
        let units = self.next_units(&c.judgment.evidence, ledger, true)?;
        let image = self.project(c, &units)?;
        let units = last_trial(units, image.as_ref());
        self.p.trace.originals_tried = !units.is_empty();
        Ok(units)
    }

    fn project(&mut self, c: &Control, units: &[Unit]) -> Result<Option<Prepared>> {
        let deltas = units.iter().flat_map(|u| &u.deltas);
        if !self.apply(&c.judgment.evidence.frame, deltas) {
            return Ok(None);
        }
        Ok(self.prepare(None)?.ok())
    }
}

impl Engine<'_, '_> {
    /// Search from the image of the first edit set, if there is one.
    fn start(
        &mut self,
        complete: bool,
        first_id: Option<Digest>,
    ) -> Result<std::result::Result<protocol::Outcome<Prepared, Measured>, Refused>> {
        if !complete {
            return Ok(Err("incomplete_verification".into()));
        }
        match self.prepare(first_id)? {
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
    let movers: BTreeSet<_> = plan.mover_units.iter().copied().collect();
    let owned = movers.iter().chain(&plan.stayer_units).copied().collect();
    let complete = complete_map(basis, driver, err)?;
    let mut counts = std::mem::take(&mut p.trace.counts);
    counts.joined = p.ladders.sites.len() as u64;
    let judged = p.trace.judges;
    if complete && p.keep_unwritten(basis, first_id, plan, context.table, driver)? {
        return Ok(p.plan_again(basis.round, basis_id, 0, counts, judged));
    }
    // The plan's own image has the edits that an earlier plan's judgments refuted.
    let first_id = (!p.withhold_refuted()).then_some(first_id);
    let mut engine = Engine {
        counts,
        judges: judged,
        budget: basis.args.judge_rounds.saturating_sub(judged),
        p: &mut p,
        basis,
        offers,
        context,
        declare,
        driver,
        err,
        movers,
        steps: BTreeMap::new(),
        written: BTreeSet::new(),
        inputs: BTreeMap::new(),
        unavailable: BTreeMap::new(),
        stopped: BTreeMap::new(),
        outside: BTreeSet::new(),
    };
    let searched = engine.start(complete, first_id)?;
    let Engine { counts, judges, outside, unavailable, steps, stopped, movers, .. } = engine;
    if let Ok(result) = &searched
        && let Some(round) = p.stay(result, &movers, context.table, basis, driver, judges)
    {
        return Ok(p.plan_again(basis.round, basis_id, round, counts, judges));
    }
    let (mut winner, mut held, mut gate) = (None, BTreeMap::new(), None);
    let mut refutations = Vec::new();
    let mut trace;
    let stop = match searched {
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
            if let Some(c) = result.control.take() {
                let rejected = c.rejected();
                if let Value::Object(fields) = &mut trace {
                    let m = &c.judgment.evidence;
                    fields.extend(m.acceptance(stopped, &rejected, basis.tracks));
                    fields.extend(m.unchanged(basis)?);
                }
                let answer = Rc::into_inner(c.judgment).expect("the search dropped its cache");
                let m = answer.evidence;
                m.frame.restore(&mut p);
                p.last_round = m.verdict.verify_round;
                if result.stop == protocol::Stop::Published {
                    let image = c.image;
                    basis.publish(&image.set, image.set_id)?;
                    p.placement = m.evidence;
                    stop = if image.unchanged { "base_verified" } else { "refusal_free" };
                    held = if image.unchanged { std::mem::take(&mut p.held) } else { image.holds };
                    winner = Some(Winner {
                        carried: None,
                        set_id: image.set_id,
                        set: image.set,
                        final_image: Some((Digest(c.id.overlay), image.overlay, image.lines)),
                        sites: image.choices.into_iter().collect(),
                        rejected: None,
                    });
                } else if let Value::Object(fields) = &mut trace {
                    let why = m.unpublished(&rejected, basis.tracks, &p);
                    fields.push(("unpublished".into(), why));
                }
                gate = Some(m.verdict);
                refutations = m.refutations;
            }
            stop
        }
    };
    if let Value::Object(fields) = &mut trace {
        fields.extend(p.stayed());
    }
    let gate = (gate, refutations);
    let mut pass =
        p.finish(winner, stop, counts, None, gate, context.table, &owned, held, judges, 1);
    if let Value::Object(fields) = &mut pass.report {
        fields.push(("judged_control".into(), trace));
    }
    Ok(Outcome::Done(Box::new(pass)))
}

/// The units of a last trial that has `image`. There is none for an image
/// without any edit: the run would accept that one and end, and what a stay
/// leaves to move would not be published.
fn last_trial(units: Vec<Unit>, image: Option<&Prepared>) -> Vec<Unit> {
    if image.is_some_and(|image| !image.unchanged) { units } else { Vec::new() }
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
    let took = |v: &Value| v.get("original_text_judgments").and_then(Value::as_u64).unwrap_or(0);
    let originals = took(control) + rows(control, "stays").iter().map(took).sum::<u64>();
    if originals > 0 && stop == "budget_exhausted" {
        let _ = writeln!(
            out,
            "{originals} judgment(s) of the budget went to trials of original texts: \
             a larger --judge-rounds may publish"
        );
    }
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
        _ => format!("all that {} reads", field(file, "main")),
    };
    let mut files = Vec::new();
    for stay in rows(control, "stays") {
        let (units, more) = named(&stay);
        for unit in units {
            let _ = writeln!(out, "stays {}: {}", field(&unit, "name"), field(&unit, "reason"));
            for at in rows(&unit, "lookups") {
                let offset = at.get("offset").and_then(Value::as_u64).unwrap_or_default();
                let (path, reader) = (field(&at, "path"), field(&at, "reader"));
                let _ = writeln!(out, "  looked up at {path}:{offset}, in {reader}");
            }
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
