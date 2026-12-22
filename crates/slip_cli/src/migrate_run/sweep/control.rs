//! WP-584. The judged control: the engine of `protocol`'s search. Each
//! projection starts from the last image in which no reader got worse.
//! Nothing that a rejected trial selected reaches the next proposal.
//!
//! The run ends with an image that one comparison accepted whole, or with
//! none. It never pins, and it never falls back to the ladder loop.
use super::*;
use crate::migrate_run::protocol;
use protocol::{Delta, Unit};
use std::rc::Rc;
mod compare;
mod prepare;
mod proposals;
mod rows;
use compare::Measured;
use image::Refused;
use prepare::Prepared;

type Control = protocol::Control<Prepared, Measured>;
pub(super) type Declare<'a> = dyn Fn(&BTreeSet<Digest>, &BTreeSet<Digest>) -> Result<Declared> + 'a;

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
        self.next_units(&c.judgment.evidence, ledger)
    }

    fn project(&mut self, c: &Control, units: &[Unit]) -> Result<Option<Prepared>> {
        c.judgment.evidence.frame.restore(self.p);
        if !self.apply_units(units) {
            return Ok(None);
        }
        Ok(self.prepare(None)?.ok())
    }
}

// The caller plans again as often as it is asked to, and a search starts
// afresh with each plan. The return type leaves no way to ask.
#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    mut p: Projection,
    basis: &Basis<'_>,
    first_id: Digest,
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
    let mut engine = Engine {
        counts: Counts { joined: p.ladders.sites.len() as u64, ..Counts::default() },
        p: &mut p,
        basis,
        offers,
        context,
        declare,
        driver,
        err,
        movers: movers.clone(),
        judges: 0,
        steps: BTreeMap::new(),
        written: BTreeSet::new(),
        inputs: BTreeMap::new(),
        unavailable: BTreeMap::new(),
        stopped: BTreeMap::new(),
        outside: BTreeSet::new(),
    };
    let left = basis.args.judge_rounds.saturating_sub(engine.driver.engine_spent);
    let first = if complete {
        engine.prepare(Some(first_id))?
    } else {
        Err("incomplete_verification".into())
    };
    let searched = match first {
        Ok(first) => {
            let readers = basis.selected.iter().map(|o| o.id.0).collect();
            Ok(protocol::run(&mut engine, first, readers, left)?)
        }
        Err(why) => Err(why),
    };
    let Engine { counts, judges, outside, unavailable, steps, stopped, .. } = engine;
    if std::env::var_os("M604C").is_some() {
        driver.engine_spent += judges;
        eprintln!("DBG judgments {judges} total {} left {}", driver.engine_spent, left - judges.min(left));
    }
    if std::env::var_os("M604C").is_some()
        && let Ok(result) = &searched
        && result.stop != protocol::Stop::Published
    {
        eprintln!("DBG end stop={} forward={}", result.stop.as_str(), result.forward_stop);
        if result.forward_stop == "nothing_to_propose"
            && let Some(c) = &result.control
        {
            let pins = judged_pins(basis, &movers, c);
            if pins.is_empty() {
                eprintln!("DBG repin none: end");
            } else if driver.engine_spent >= basis.args.judge_rounds {
                eprintln!("DBG repin {} but BUDGET spent: end", pins.len());
            } else {
                eprintln!("DBG repin {}", pins.len());
                c.judgment.evidence.frame.restore(&mut p);
                return Ok(Outcome::Replan(Box::new(Replan { survey: p.survey, pins, trace: p.trace })));
            }
        }
    }
    let (mut winner, mut held, mut gate) = (None, BTreeMap::new(), None);
    let mut refutations = Vec::new();
    let mut trace;
    let stop = match searched {
        Err(Refused { stop, why }) => {
            let fields = vec![
                ("stop", Value::Str(stop.into())),
                ("judgments", json_u64(0)),
                ("why", Value::Str(why)),
            ];
            trace = json_obj(fields);
            stop
        }
        Ok(mut result) => {
            trace = protocol::report(&result);
            if let Value::Object(fields) = &mut trace {
                let outside = outside.iter().map(|id| Value::Str(id.to_string())).collect();
                fields.push(("outside_readers".into(), Value::Array(outside)));
                let steps = unavailable.iter().map(|(delta, why)| {
                    let (at, _) = &steps[delta];
                    json_obj(vec![("site", blame::location(at)), ("why", Value::Str(why.clone()))])
                });
                fields.push(("unavailable_steps".into(), Value::Array(steps.collect())));
            }
            let mut stop = result.stop.as_str();
            if let Some(c) = result.control.take() {
                let rejected = c.rejected();
                if let Value::Object(fields) = &mut trace {
                    let m = &c.judgment.evidence;
                    fields.extend(m.acceptance(stopped, &rejected, basis.tracks));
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
    let gate = (gate, refutations);
    let mut pass =
        p.finish(winner, stop, counts, None, gate, context.table, &owned, held, judges, 1);
    if let Value::Object(fields) = &mut pass.report {
        fields.push(("judged_control".into(), trace));
    }
    Ok(Outcome::Done(Box::new(pass)))
}

/// MUTANT. The pins that the ordinary gate's own repair names for this image.
fn judged_pins(basis: &Basis<'_>, movers: &BTreeSet<Digest>, c: &Control) -> BTreeSet<Digest> {
    let (m, image) = (&c.judgment.evidence, &c.image);
    let mains: BTreeMap<_, _> =
        basis.tracks.iter().map(|t| (t.observer, t.main_path.clone())).collect();
    let fixed = (BTreeSet::new(), publication::Trials::new(), publication::BroughtKeeps::new());
    let ask = |v: &publication::Verdict, held: bool| -> BTreeSet<Digest> {
        let frozen = v.rejected.keys().filter(|_| held).map(|id| {
            let main_file = mains.get(id).cloned().unwrap_or_default();
            (*id, slip_reduce::fold::FrozenMapFailure { main_file, round: 0, cause: publication::FROZEN_CAUSE.to_owned() })
        });
        let got = publication::repairs(
            &image.set, &image.overlay, v,
            (&fixed.0, &basis.fold.stay_set, &fixed.1),
            &frozen.collect(), (&mains, &fixed.2), (0, false),
        );
        got.pins.intersection(movers).copied().collect()
    };
    let v = &m.verdict;
    let show = |id: &Digest| String::from_utf8_lossy(mains.get(id).map_or(b"?", |p| p)).into_owned();
    for issue in &v.issues {
        eprintln!("DBG issue {} entity={:?}", issue.cause, issue.entity.map(|e| e.to_string()));
    }
    for id in c.rejected() {
        if !v.rejected.contains_key(&Digest(id)) {
            eprintln!("DBG engine-only rejection {} rows={}", show(&Digest(id)), c.judgment.readers[&id].rows.len());
        }
    }
    let pins = ask(v, false);
    let mut declared = BTreeSet::new();
    if pins.is_empty() && std::env::var_os("M604D").is_some() {
        let table = basis.fold.physical.as_ref().expect("ladder fold");
        for (id, rejection) in &v.rejected {
            for &(file, at) in &rejection.points {
                let Some(file) = image.overlay.files.get(file) else { continue };
                let before = file.spans.iter().filter(|s| s.post_hi <= at).max_by_key(|s| s.post_hi);
                let pre = before.map_or(at, |s| at - s.post_hi + s.pre_hi);
                let rows = table.declarations.get(&file.path).into_iter().flatten();
                let Some(least) = rows.filter(|w| w.lo <= pre && pre < w.hi).min_by_key(|w| w.hi - w.lo) else {
                    eprintln!("DBG nodecl reader={} row={}:{pre}", show(id), String::from_utf8_lossy(&file.path));
                    continue;
                };
                for key in least.keys.intersection(movers) {
                    eprintln!("DBG cause decl {key} reader={} row={}:{pre}", show(id), String::from_utf8_lossy(&file.path));
                    declared.insert(*key);
                }
            }
        }
    }
    let named = !declared.is_empty();
    let pins = if named { declared } else { pins };
    let held = pins.is_empty();
    let pins = if held { ask(v, true) } else { pins };
    for (id, rejection) in v.rejected.iter().filter(|_| !named) {
        let mut one = v.clone();
        one.issues.clear();
        one.rejected.retain(|o, _| o == id);
        if held {
            eprintln!("DBG cause tier2 {} pins={}", show(id), ask(&one, true).len());
            continue;
        }
        for &(file, at) in &rejection.points {
            one.rejected.get_mut(id).unwrap().points = vec![(file, at)];
            let path = image.overlay.files.get(file).map(|f| String::from_utf8_lossy(&f.path).into_owned());
            for key in ask(&one, false) {
                eprintln!("DBG cause tier1 {key} reader={} row={path:?}:{at}", show(id));
            }
        }
    }
    pins
}

/// Name the readers that kept the image from being published.
pub(in super::super) fn text(out: &mut dyn Write, ladders: &Value) {
    let Some(control) = ladders.get("judged_control") else { return };
    let field = |v: &Value, key| v.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let rows = |v: &Value, key| {
        v.get(key).and_then(Value::as_array).map(<[Value]>::to_vec).unwrap_or_default()
    };
    let judgments = control.get("judgments").and_then(Value::as_u64).unwrap_or_default();
    let _ = writeln!(out, "judged control: {}, {judgments} judgment(s)", field(control, "stop"));
    if control.get("why").is_some() {
        let _ = writeln!(out, "no image: {}", field(control, "why"));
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
