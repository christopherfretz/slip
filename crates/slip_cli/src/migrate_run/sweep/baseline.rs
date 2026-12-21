//! Selection is separate from authorization. Even the best earlier
//! projection is reduced and compared again, including every reader.
use super::*;

pub(super) struct Saved {
    required: BTreeMap<Site, evidence::birth::Parents>,
    predecessors: BTreeMap<Site, Vec<Predecessor>>,
    round: u64,
    map_pins: BTreeSet<Digest>,
    projected: Ladders,
    trials: Trials,
    local: BTreeSet<Digest>,
    shared: BTreeSet<Digest>,
    failures: Vec<Site>,
    exhausted: Vec<TerminalPin>,
    resets: Vec<(TerminalPin, Vec<ledger::Choice>)>,
    guards: BTreeMap<Site, (Digest, String)>,
    skipped: BTreeSet<Site>,
}

struct TerminalPin {
    origin: Source,
    reason: &'static str,
    classes: Value,
    direct: BTreeSet<Digest>,
    keys: BTreeSet<Digest>,
}

impl Trace {
    fn direct_refutation(&self, choice: &ledger::Choice) -> bool {
        matches!(self.quality(choice), Some(ledger::Quality::Vote | ledger::Quality::Root))
    }

    fn update_resets(&mut self) {
        // A later judgment can exhaust a saved site's alternatives even
        // if it loses the score comparison. Update before ranking the
        // terminal projection, including the harmful-trial check.
        let Some(mut saved) = self.saved.take() else { return };
        for (pin, _) in saved.resets.extract_if(.., |(_, missing)| {
            missing.iter().all(|choice| self.direct_refutation(choice))
        }) {
            saved.exhausted.push(pin);
        }
        self.saved = Some(saved);
    }
}

impl Projection {
    pub(super) fn save_best(
        &mut self,
        pins: &BTreeSet<Digest>,
        blame: &blame::Round,
        table: &Physical,
        live: &BTreeSet<Digest>,
    ) {
        if !self.trace.ledger.complete || self.trace.terminal.is_some() {
            return;
        }
        self.trace.update_resets();
        let ledger = &mut self.trace.ledger;
        let Some(current) = &ledger.previous else { return };
        // If this is the earlier candidate's terminal plan we already
        // know its verdict. A kept pin that cleared its origin is not
        // a cost. Do not spend the terminal comparison on it again.
        let prior_terminal = self.trace.saved.as_ref().is_some_and(|saved| {
            !saved.exhausted.is_empty()
                && saved
                    .map_pins
                    .iter()
                    .chain(saved.exhausted.iter().flat_map(|pin| &pin.keys))
                    .copied()
                    .collect::<BTreeSet<_>>()
                    == *pins
        });
        if self.trace.replacement.is_some() {
            if prior_terminal && let Some(saved) = &mut self.trace.saved {
                // Never silently re-adopt a harmful trial at the limit.
                saved.exhausted.clear();
            }
            return;
        }
        if !prior_terminal
            && ledger.best.as_ref().is_some_and(|b| {
                // Judgments arrive in order. Keep the first on a tie.
                (b.score.0, b.score.1) <= (current.score.0, current.score.1)
            })
        {
            return;
        }
        ledger.best = Some(current.clone());
        let mut resets = Vec::new();
        let exhausted = self.terminal_pins(blame, table, live, &mut resets);
        self.trace.saved = Some(Box::new(Saved {
            required: self.trace.required.clone(),
            predecessors: self.trace.predecessors.clone(),
            exhausted,
            resets,
            round: self.last_round,
            map_pins: pins.clone(),
            projected: self.ladders.clone(),
            trials: self.trials.clone(),
            local: self.pins.clone(),
            shared: self.shared_writes.clone(),
            failures: blame
                .failures
                .keys()
                .chain(self.checked_slots.iter().filter_map(|(at, answer)| {
                    let l = &self.ladders.sites[at];
                    (*answer == SiteAnswer::Unobserved && l.number() != 0 && l.unit.is_none())
                        .then_some(at)
                }))
                .cloned()
                .collect(),
            guards: self.guards.clone(),
            skipped: self.trace.cursor.skipped.clone(),
        }));
    }

    fn terminal_pins(
        &self,
        blame: &blame::Round,
        table: &Physical,
        live: &BTreeSet<Digest>,
        resets: &mut Vec<(TerminalPin, Vec<ledger::Choice>)>,
    ) -> Vec<TerminalPin> {
        // Evidence is about this map. A later map may have a different
        // opening, a different family, or no such site at all.
        let ids =
            ledger::Identities::new(&self.ladders, table, live).with_context(&self.trace.context);
        let mut exhausted = Vec::new();
        for at in blame.failures.keys() {
            let l = &self.ladders.sites[at];
            let mut missing = Vec::new();
            let direct: BTreeSet<_> = if let Some(unit) = l.unit
                && l.chosen() != &Rung::Base
            {
                if !self.trace.direct_refutation(&ids.choice(&self.ladders, at, l.chosen())) {
                    continue;
                }
                // Atomic definition edits may carry actual declarations.
                // A reference in the same unit is not itself a declaration.
                self.ladders.units[&unit]
                    .iter()
                    .filter_map(|s| self.survey.deliveries.get(s))
                    .flatten()
                    .map(|(_, _, key)| *key)
                    .filter(|key| live.contains(key))
                    .collect()
            } else {
                // An independent write resets to base. Keep the saved
                // map's identities for any alternatives still awaiting a vote.
                missing.extend(
                    l.rungs()
                        .iter()
                        .map(|(_, r)| ids.choice(&self.ladders, at, r))
                        .filter(|choice| !self.trace.direct_refutation(choice)),
                );
                l.subjects.intersection(live).copied().collect()
            };
            if direct.is_empty() {
                continue;
            }
            let keys = table.close(direct.iter().copied()).intersection(live).copied().collect();
            let pin = TerminalPin {
                origin: Source::Site(at.clone()),
                reason: blame.failures[at],
                classes: self.class_json(at),
                direct,
                keys,
            };
            if missing.is_empty() {
                exhausted.push(pin);
            } else {
                resets.push((pin, missing));
            }
        }
        for (&key, &reason) in &blame.units {
            if !live.contains(&key)
                || blame
                    .declarations
                    .get(&key)
                    .is_none_or(|s| s.quality() == ledger::Quality::Follow)
            {
                continue;
            }
            exhausted.push(TerminalPin {
                origin: Source::Unit(key),
                reason,
                classes: Value::Array(vec![Value::Str("unit".into())]),
                direct: BTreeSet::from([key]),
                keys: table.close([key]).intersection(live).copied().collect(),
            });
        }
        exhausted
    }

    // At J a refuted base with no remaining write can only be reset
    // by restoring its subjects. Go through the same planner as an
    // up-front pin so no dependent respelling or shared opening is lost.
    pub(super) fn select_at_limit(&mut self, pins: &BTreeSet<Digest>, table: &Physical) {
        let Some(saved) = self.trace.saved.take() else { return };
        if saved.exhausted.is_empty() {
            self.trace.saved = Some(saved);
            self.select_best(pins);
            return;
        }
        let mut target = saved.map_pins;
        self.trace.terminal = Some(saved.round);
        let old = self.evidence.len();
        for pin in saved.exhausted {
            let id = self.trace.ledger.audit.propose(
                saved.round,
                &pin.origin,
                "terminal",
                &pin.direct,
                &pin.keys,
                &Value::Null,
                table,
                &saved.projected,
            );
            if !self.trace.ledger.audit.adoptable(id) {
                continue;
            }
            for key in pin.keys {
                if !target.insert(key) {
                    continue;
                }
                let (mut record, line) = match &pin.origin {
                    Source::Site(at) => PinCause {
                        at,
                        round: saved.round,
                        rung: saved.projected.sites[at].number(),
                        kind: "terminal",
                        reason: "terminal",
                    }
                    .record(key, pin.classes.clone()),
                    Source::Unit(subject) => (
                        json_obj(vec![
                            ("key", Value::Str(key.to_string())),
                            ("verify_round", json_u64(saved.round)),
                            ("reason", Value::Str("terminal".into())),
                            ("repair", Value::Str("terminal".into())),
                            ("unit", Value::Bool(true)),
                            ("target", Value::Str(subject.to_string())),
                            ("classes", pin.classes.clone()),
                        ]),
                        format!("adopted\t{key}\tjudge\t{}\tterminal\tunit\n", saved.round),
                    ),
                };
                if let Value::Object(fields) = &mut record {
                    fields.push(("refuted_by".into(), Value::Str(pin.reason.into())));
                }
                self.trace.ledger.audit.pin(id, key, &mut record);
                self.evidence.push(record);
                self.explain.push_str(&line);
            }
        }
        self.summarize(old, self.trials.records.len());
        for at in saved.failures {
            let l = &saved.projected.sites[&at];
            if l.number() != 0 {
                self.trace.terminal_resets.insert(at, l.chosen().clone());
            }
        }
        self.trace.replacement = Some(target);
    }

    // Restore the planner inputs first. Only a map made with those pins
    // may consume the projected choices, including its atomic write units.
    pub(super) fn select_best(&mut self, pins: &BTreeSet<Digest>) -> bool {
        let Some(saved) = &self.trace.saved else { return false };
        self.trace.terminal = Some(saved.round);
        if saved.map_pins == *pins {
            self.restore_best();
        } else {
            self.trace.replacement = Some(saved.map_pins.clone());
        }
        true
    }

    pub(super) fn restore_best(&mut self) {
        let Some(saved) = self.trace.saved.take() else { return };
        self.trace.required = saved.required;
        self.trace.predecessors = saved.predecessors;
        self.restored = true;
        self.ladders = saved.projected;
        self.pins = saved.local;
        self.shared_writes = saved.shared;
        self.guards = saved.guards;
        self.trace.cursor.skipped = saved.skipped;
        let log = std::mem::take(&mut self.trials.records);
        self.trials = saved.trials;
        self.trials.records = log;
        for at in saved.failures {
            self.ladders.undo(&at);
        }
        self.settle_reset(saved.round, "terminal", "refuted");
    }
}

#[test]
fn wp510_terminal_reset_needs_every_direct_vote_in_the_saved_context() {
    use ledger::{Identities, Quality, Refutation};
    use slip_reduce::ladder::{Piece, Proposal};
    let table = Physical::default();
    let key = Digest([14; 32]);
    let live = BTreeSet::from([key]);
    let pins = BTreeSet::new();
    let at = site(b"/file", 7, 8);
    for (count, same, quality, pin) in [
        (1, true, Quality::Root, true),
        (1, true, Quality::Follow, false),
        (1, false, Quality::Vote, false),
        (2, true, Quality::Vote, false),
    ] {
        let mut sweep = Sweep::default();
        sweep.proposals.add(Proposal {
            site: at.clone(),
            rungs: (0..count)
                .map(|i| (u32::from(i), Rung::replace(vec![Piece::Literal(vec![b'x' + i])])))
                .collect(),
            subjects: vec![key],
            unit: vec![],
        });
        let mut p = sweep.finish(&Offers::default(), &ContestTally::default());
        let mut blame = blame::Round::default();
        blame.binding(at.clone(), true);
        p.last_round = 1;
        p.observe_judgment(
            1,
            &table,
            &[],
            &live,
            &publication_tests::checked(),
            &publication::Verdict {
                verify_round: 1,
                checked: true,
                ..publication::Verdict::default()
            },
            &pins,
            &mut blame,
            key,
        );
        p.save_best(&pins, &blame, &table, &live);
        let ids = Identities::new(&p.ladders, &table, if same { &live } else { &pins });
        let base = ids.choice(&p.ladders, &at, &Rung::Base);
        p.trace.ledger.refuted.insert(base, Refutation { verify_round: 2, quality });
        p.trace.update_resets();
        p.select_at_limit(&pins, &table);
        assert_eq!(p.trace.replacement, pin.then(|| live.clone()));
    }
}
