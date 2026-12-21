//! WP-523. The rollback is itself a comparison. Each subset is measured
//! against the last clean control, never against the preceding failed probe.
use super::*;
use std::sync::Arc;
mod dependents;
mod rollback;
use crate::migrate_run::UnitTrack;

fn ids(group: &[usize]) -> Value {
    Value::Array(group.iter().map(|&id| json_u64(id as u64)).collect())
}

pub(super) struct Evidence {
    round: u64,
    uncharged: BTreeSet<Digest>,
    pub(super) state: &'static str,
    control: Option<(u64, Digest)>,
    since: Vec<usize>,
}

impl Evidence {
    pub(super) fn json(&self) -> Value {
        json_obj(vec![
            ("bundle_round", json_u64(self.round)),
            ("uncharged_readers", keys(&self.uncharged)),
            ("state", Value::Str(self.state.into())),
            ("control_round", self.control.map_or(Value::Null, |c| json_u64(c.0))),
            ("control_overlay", self.control.map_or(Value::Null, |c| Value::Str(c.1.to_string()))),
            ("accepted_since", ids(&self.since)),
        ])
    }
}

#[derive(Clone)]
struct Frame {
    // A failed subset can change a sibling's apparent base context.
    // Restore the control's request identities before the next trial.
    bases: BTreeMap<Site, Digest>,
    predecessors: BTreeMap<Site, Vec<Predecessor>>,
    required: BTreeMap<Site, birth::Parents>,
    projected: Ladders,
    trials: Trials,
    local: BTreeSet<Digest>,
    shared: BTreeSet<Digest>,
    guards: BTreeMap<Site, (Digest, String)>,
    paired: BTreeSet<Site>,
}

impl Frame {
    fn capture(p: &Projection) -> Self {
        Self {
            bases: p.trace.cursor.bases.clone(),
            predecessors: p.trace.predecessors.clone(),
            required: p.trace.required.clone(),
            projected: p.ladders.clone(),
            trials: p.trials.clone(),
            local: p.pins.clone(),
            shared: p.shared_writes.clone(),
            guards: p.guards.clone(),
            paired: p
                .trace
                .ledger
                .audit
                .directives
                .keys()
                .filter(|slot| p.ladders.sites.get(*slot).is_some_and(|l| l.number() != 0))
                .cloned()
                .chain(p.paired.iter().cloned())
                .collect(),
        }
    }

    fn restore(&self, p: &mut Projection) {
        p.trace.predecessors.clone_from(&self.predecessors);
        p.trace.required.clone_from(&self.required);
        p.restored = true;
        p.ladders.clone_from(&self.projected);
        self.restore_repairs(p);
    }

    fn restore_repairs(&self, p: &mut Projection) {
        p.trace.cursor.bases.clone_from(&self.bases);
        let history = std::mem::take(&mut p.trials.records);
        p.trials.clone_from(&self.trials);
        p.trials.records = history;
        p.pins.clone_from(&self.local);
        p.shared_writes.clone_from(&self.shared);
        p.guards.clone_from(&self.guards);
        // Only newly nominated pairs are subject to the immediate
        // pair check. The control already judged these fixed edits.
        p.paired.clear();
    }
}

struct Control {
    retained: Option<Box<restore::Judgment>>,
    rows: blame::Rows,
    frame: Frame,
    judged: Baseline,
    pins: BTreeSet<Digest>,
}

pub(in super::super) struct Isolation {
    dependents: Vec<dependents::Dependent>,
    round: u64,
    active: Vec<usize>,
    accepted: Vec<usize>,
    fresh: bool,
    restore_for_fresh: bool,
    sources: BTreeMap<usize, Arc<Frame>>,
    frozen: BTreeMap<usize, Frozen>,
    uncharged: BTreeSet<Digest>,
    original_rows: blame::Rows,
    diagnostic: BTreeSet<Digest>,
    comparisons: u64,
    steps: BTreeMap<Site, Rung>,
    stripped: bool,
    added: BTreeSet<Digest>,
    control: Option<Control>,
    unavailable: BTreeSet<usize>,
}

#[derive(Default)]
struct Frozen {
    prior: Option<Rung>,
    context: Option<Arc<rollback::ContextBeforeStrip>>,
    slots: BTreeSet<Site>,
    pins: BTreeSet<Digest>,
    choices: BTreeSet<ledger::Choice>,
    pin_choices: BTreeMap<Site, Rung>,
}

impl Frozen {
    fn capture(e: &Element, p: &Projection, ids: &ledger::Identities<'_>) -> Self {
        if e.is_pin() {
            let pin_choices = affected(&p.ladders, &e.keys);
            return Self { pins: e.keys.clone(), pin_choices, ..Self::default() };
        }
        let slots = e.slots(&p.trials);
        let choices = slots
            .iter()
            .map(|at| ids.choice(&p.ladders, at, p.ladders.sites[at].chosen()))
            .collect();
        Self { slots, choices, ..Self::default() }
    }
}

fn affected(ladders: &Ladders, keys: &BTreeSet<Digest>) -> BTreeMap<Site, Rung> {
    ladders
        .sites
        .iter()
        .filter(|(_, l)| !l.subjects.is_disjoint(keys))
        .map(|(at, l)| (at.clone(), l.chosen().clone()))
        .collect()
}

impl Isolation {
    pub(super) fn failed_projection(&self) -> bool {
        !self.unavailable.is_empty()
    }

    fn compare_rows(&mut self, current: &Baseline, blame: &mut blame::Round) {
        if let Some(control) = &self.control {
            for (&(reader, _), row) in &blame.unlocated {
                if control.judged.rejected.contains(&reader)
                    && blame.rejection_rows.count(&reader, row) > control.rows.count(&reader, row)
                {
                    blame.new_unlocated.insert(reader);
                }
            }
            self.added = current
                .rejected
                .intersection(&control.judged.rejected)
                .filter(|id| blame.rejection_rows.adds(id, &control.rows))
                .copied()
                .collect();
        }
    }

    pub(in super::super) fn trying_pair(&self, slot: &Site) -> bool {
        self.fresh || self.active.iter().any(|id| self.frozen[id].slots.contains(slot))
    }

    // An empty replay is a restore only after a measured control.
    // Never answer a fresh turn, rollback to a new baseline or solo trial.
    pub(in super::super) fn restore(&mut self) -> Option<Box<restore::Judgment>> {
        if self.fresh || !self.active.is_empty() {
            return None;
        }
        self.control.as_mut()?.retained.take()
    }

    // Scheduling may already have installed the next trial. Read the
    // advertisement from the frame whose comparison this control records.
    pub(in super::super) fn retain_control(
        &mut self,
        round: u64,
        capture: impl FnOnce(&Trials) -> Option<Box<restore::Judgment>>,
    ) {
        if let Some(c) = &mut self.control
            && c.judged.verify_round == round
        {
            c.retained = capture(&c.frame.trials);
        }
    }

    // Until the first measured control, rollback and stripping can
    // themselves change a reader. Report only what this transition parks.
    pub(super) fn undone<'a>(
        &'a self,
        audit: &'a Audit,
        round: u64,
    ) -> impl Iterator<Item = (&'a Element, &'a BTreeSet<Site>)> {
        self.frozen.iter().filter_map(move |(&id, frozen)| {
            let element = &audit.elements[id];
            (self.control.is_none() && element.isolation.as_ref()?.round == round)
                .then_some((element, &frozen.slots))
        })
    }

    pub(in super::super) fn control(&self) -> Option<&Baseline> {
        self.control.as_ref().map(|c| &c.judged)
    }

    fn row(&self, p: &Projection, stage: &str, rejected_without: &BTreeSet<Digest>) -> Value {
        let control = self.control();
        let mut result = json_obj(vec![
            ("bundle_round", json_u64(self.round)),
            ("stage", Value::Str(stage.into())),
            ("elements", ids(&self.active)),
            ("accepted_since", ids(&self.accepted)),
            ("control_round", control.map_or(Value::Null, |c| json_u64(c.verify_round))),
            ("control_overlay", control.map_or(Value::Null, |c| Value::Str(c.overlay.to_string()))),
            ("not_caused", keys(rejected_without)),
            ("added_evidence", keys(&self.added)),
            (
                "queued",
                Value::Array(
                    p.trace.decisions.schedule.waiting.iter().map(|v| ids(&v.ids)).collect(),
                ),
            ),
        ]);
        if !self.diagnostic.is_empty()
            && let Value::Object(fields) = &mut result
        {
            fields.push(("cause".into(), Value::Str("unattributed_new_diagnostic".into())));
            fields.push(("diagnostic_readers".into(), keys(&self.diagnostic)));
            fields.push(("diagnostic_comparisons".into(), json_u64(self.comparisons)));
        }
        result
    }
}

// Reuse the original literal, token, side, rank and subjects of every
// repair slot. A collision or a different offer is not a substitute.
fn install(slots: &BTreeSet<Site>, source: &Frame, p: &mut Projection) -> bool {
    let mut writes = Vec::new();
    let mut subject = None;
    for at in slots {
        let Some(saved) = source.projected.sites.get(at) else { return false };
        if saved.number() == 0 || p.ladders.dropped.contains_key(at) {
            return false;
        }
        if let Some(now) = p.ladders.sites.get(at) {
            if now.number() != 0 || now.rungs() != saved.rungs() || now.subjects != saved.subjects {
                return false;
            }
        } else {
            let Site::Insert(slot) = at else { return false };
            let Rung::Write { pieces, token: Some(token) } = saved.chosen() else { return false };
            let [slip_reduce::ladder::Piece::Literal(text)] = pieces.as_slice() else {
                return false;
            };
            let Some(&key) = saved.subjects.first() else { return false };
            if saved.subjects.len() != 1 || subject.is_some_and(|k| k != key) {
                return false;
            }
            subject = Some(key);
            writes.push((slot.clone(), *token, text.clone()));
        }
    }
    if let Some(key) = subject
        && (writes.len() != slots.len() || !p.ladders.insert_repair(&writes, key))
    {
        return false;
    }
    // Commit only after the entire group and every insertion have
    // passed validation. A rejected sibling must not leak a guard.
    for at in slots {
        if subject.is_none() {
            p.ladders.sites.insert(at.clone(), source.projected.sites[at].clone());
        }
        if let Some(guard) = source.guards.get(at) {
            p.guards.insert(at.clone(), guard.clone());
        }
    }
    p.trials.restore_slots(&source.trials, slots, &mut p.pins);
    true
}

impl Frame {
    // Planning supplies all pin-induced choices. Keep the control's other
    // spellings at their judged cursors, and carry exact judge-created slots
    // separately. Do not ask the repair chooser for a new proposal.
    fn onto_map(&self, p: &mut Projection, changes: &BTreeSet<Digest>) -> bool {
        self.restore_repairs(p);
        for (at, l) in &self.projected.sites {
            if let Site::Range(r) = at
                && let Some(&reader) = self.projected.nominations.get(r)
            {
                if p.ladders.sites.get(at).is_some_and(|v| v.number() != 0 || v.unit.is_some()) {
                    return false;
                }
                p.ladders.nominations.insert(r.clone(), reader);
                p.ladders.sites.insert(at.clone(), l.clone());
            } else if l.subjects.is_disjoint(changes)
                && let Some(current) = p.ladders.sites.get(at)
                && current.rungs() == l.rungs()
                && current.subjects == l.subjects
                && !p.ladders.retry(at, l.chosen())
            {
                return false;
            }
        }
        let mut seen = BTreeSet::new();
        for at in self.trials.live_slots().chain(&self.paired) {
            if !matches!(at, Site::Insert(_)) || seen.contains(at) {
                continue;
            }
            let saved = &self.projected.sites[at];
            let slots = saved.unit.map_or_else(
                || BTreeSet::from([at.clone()]),
                |u| self.projected.units[&u].iter().cloned().collect(),
            );
            if !install(&slots, self, p) {
                return false;
            }
            seen.extend(slots);
        }
        true
    }
}

impl Isolation {
    fn pins(&self) -> BTreeSet<Digest> {
        self.active.iter().flat_map(|id| self.frozen[id].pins.iter().copied()).collect()
    }

    fn project(&mut self, p: &mut Projection, pins: &BTreeSet<Digest>, replan: bool) {
        let control = self.control.as_ref().unwrap();
        let changes = self.pins();
        // The first reduction of a map precedes skip_unavailable. Keep
        // this map's actual offers until the replay is known to fit. A
        // control from a different pin set can contain writes for which
        // this map has no claim at all.
        let planned = (replan && pins != &control.pins).then(|| p.ladders.clone());
        let valid = if planned.is_some() {
            control.frame.onto_map(p, &changes)
        } else {
            control.frame.restore(p);
            true
        };
        if !valid || !changes.is_subset(pins) {
            // A planner conflict prevents holding the control fixed. Only
            // the pins need a different map. The other ids can still run.
            self.unavailable
                .extend(self.active.iter().filter(|id| !self.frozen[id].pins.is_empty()));
        }
        for id in &self.active {
            let f = &self.frozen[id];
            if f.pins.is_empty() && !f.replay(&self.sources[id], p) {
                self.unavailable.insert(*id);
            }
        }
        if !self.unavailable.is_empty() {
            if let Some(planned) = planned {
                p.ladders = planned;
                control.frame.restore_repairs(p);
            } else {
                control.frame.restore(p);
            }
        }
    }

    // Check the applied choices with the same participants, opening state
    // and unit identity used by the run-long ledger, before any comparison.
    fn validate(&mut self, p: &Projection, table: &Physical, live: &BTreeSet<Digest>) {
        if self.active.is_empty() || !self.unavailable.is_empty() {
            return;
        }
        let ids = ledger::Identities::new(&p.ladders, table, live);
        for &id in &self.active {
            let f = &self.frozen[&id];
            let matches = if f.pins.is_empty() {
                f.slots
                    .iter()
                    .filter_map(|at| {
                        Some(ids.choice(&p.ladders, at, p.ladders.sites.get(at)?.chosen()))
                    })
                    .collect::<BTreeSet<_>>()
                    == f.choices
            } else {
                affected(&p.ladders, &f.pins) == f.pin_choices
            };
            if !matches {
                self.unavailable.insert(id);
            }
        }
    }

    // Parked requests reserve their exact writes. A spelling step reserves
    // the replacement, not an independent repair of the judged base text.
    fn try_fresh(
        &mut self,
        p: &mut Projection,
        blame: &mut blame::Round,
        cx: Context<'_>,
        live: &BTreeSet<Digest>,
    ) -> bool {
        let mut batch = Batch {
            failures: blame.failures.clone(),
            units: blame.units.clone(),
            evidence_round: Some(p.last_round),
            ..Default::default()
        };
        let mut reserved = BTreeSet::new();
        for d in &self.dependents {
            batch.failures.remove(&d.site);
        }
        for id in p.trace.decisions.schedule.waiting.iter().flat_map(|group| &group.ids) {
            let e = &p.trace.ledger.audit.elements[*id];
            let frozen = &self.frozen[id];
            // Only a plain range at base can ask for a repair without
            // advancing the reserved cursor. Nominations and atomic units
            // may replace that range themselves. Keep their reservation.
            if e.kind == "spelling_step"
                && let Some(at @ Site::Range(_)) = frozen.slots.first()
                && p.ladders.sites.get(at).is_some_and(|l| l.unit.is_none() && l.number() == 0)
                && !p.nominations.contains_key(at)
            {
                continue;
            }
            for origin in e.requesters.keys().chain(std::iter::once(&e.origin)) {
                match origin {
                    Origin::Site(SiteId::Range(r)) => {
                        batch.failures.remove(&Site::Range(r.clone()));
                    }
                    Origin::Unit(k) => {
                        batch.units.remove(k);
                    }
                    _ => {}
                }
            }
            for at in &frozen.slots {
                batch.failures.remove(at);
                reserved.extend(self.sources[id].trials.reservation(at));
            }
        }
        if !reserved.is_empty() {
            batch.failures.retain(|at, _| {
                !Trials::reserved_import(
                    cx,
                    at,
                    &p.ladders,
                    &p.repair_subjects(at, live),
                    live,
                    &reserved,
                )
            });
        }
        self.defer_missing(p, blame, &mut batch);
        if batch.failures.is_empty() && batch.units.is_empty() {
            return false;
        }
        self.fresh = Transition::default().apply(p, &batch, p.last_round, cx, live);
        if self.fresh {
            self.active.clear();
        }
        self.fresh
    }

    fn schedule(&mut self, p: &mut Projection, pins: &BTreeSet<Digest>) {
        let control = self.control.as_ref().unwrap();
        self.active.clear();
        if let Some(group) = p.trace.decisions.schedule.pop() {
            self.active.clone_from(&group.ids);
            p.trace.decisions.schedule.dispatch(group);
        }
        let target = control.pins.union(&self.pins()).copied().collect();
        for &id in &self.active {
            let e = &mut p.trace.ledger.audit.elements[id];
            e.reapplied += 1;
            e.harmed.clear();
            e.state = "trial";
            let evidence = e.isolation.as_mut().unwrap();
            evidence.state = "isolating";
            evidence.control = Some((control.judged.verify_round, control.judged.overlay));
            evidence.since.clone_from(&self.accepted);
        }
        p.trace.ledger.audit.pending.clone_from(&self.active);
        p.trace.ledger.audit.solo = self.active.len() == 1;
        // Equal targets after dropping an unavailable sibling do not
        // make the control's map current. Rebuild that subset on its
        // own map rather than restoring the control's range choices.
        if *pins == target && *pins == control.pins {
            self.project(p, pins, false);
        } else {
            p.trace.replacement = Some(target);
        }
    }
}

impl Audit {
    // A direct singleton vote already advances the original repair order.
    // No sibling needs protecting and another rollback repeats the comparison.
    pub(super) fn spent_single(&self, round: u64) -> bool {
        matches!(self.measured.as_slice(), [id] if
            self.elements[*id].requesters.values().any(|r| r.spent == Some(round)))
    }
}

impl Projection {
    pub(in crate::migrate_run) fn project_isolation(&mut self, pins: &[Digest]) -> bool {
        let Some(mut q) = self.trace.isolation.take() else { return false };
        let replay = q.control.is_some() && !q.fresh;
        if replay {
            q.project(self, &pins.iter().copied().collect(), true);
        }
        self.trace.isolation = Some(q);
        replay
    }
}

impl Element {
    fn reject(&mut self, round: u64, readers: &BTreeSet<Digest>, state: &'static str) {
        self.state = if self.is_pin() { "reverted" } else { "refuted" };
        self.harmed.extend(readers);
        self.isolation.as_mut().unwrap().state = state;
        // Preserve an existing WP-517 request vote. A solo delta with
        // no route discharges the creator, not all shared requesters.
        if self.requesters.values().all(|r| r.spent.is_none()) {
            if let Some(owner) = self.requesters.get_mut(&self.origin) {
                owner.spent = Some(round);
            } else {
                // A routed directive need not have a local diagnostic.
                // Reject the pair, without spending any per-name alias.
                debug_assert_eq!(self.kind, "directive_pair");
                for r in self.requesters.values_mut() {
                    r.spent = Some(round);
                }
            }
        }
    }
}

impl Projection {
    fn take_trial_ids(&mut self) -> Vec<usize> {
        let mut ids = std::mem::take(&mut self.trace.ledger.audit.measured);
        ids.sort_unstable();
        let audit = &self.trace.ledger.audit;
        let mut pins_by_size: Vec<_> =
            ids.iter().copied().filter(|&i| audit.elements[i].is_pin()).collect();
        pins_by_size.sort_by_key(|&i| (audit.elements[i].keys.len(), i));
        for (dst, src) in ids.iter_mut().filter(|i| audit.elements[**i].is_pin()).zip(pins_by_size)
        {
            *dst = src;
        }
        ids
    }

    // Carry the ordinary nomination continuation into a rollback. A
    // rejected retarget may still have a split guard to try first.
    fn rollback_nomination(&mut self, id: usize, blame: &blame::Round) -> Option<Site> {
        let e = &self.trace.ledger.audit.elements[id];
        let slot = e.change.as_ref()?;
        if let Some(origin) = self.missing_view.remove(slot) {
            return Some(origin);
        }
        let guard =
            self.guards.contains_key(slot) && self.splits.get(slot).is_some_and(|p| p.len() == 1);
        let spent = e.kind == "directive_retarget"
            && e.requesters.values().any(|r| r.spent == Some(self.last_round));
        (matches!(slot, Site::Range(_))
            && (blame.failures.get(slot) == Some(&"directive_pair") || spent && !guard))
            .then(|| slot.clone())
    }

    fn next_isolation(&mut self, blame: &mut blame::Round) -> Isolation {
        let mut q = Isolation {
            dependents: Vec::new(),
            round: self.last_round,
            active: vec![],
            accepted: vec![],
            fresh: false,
            restore_for_fresh: false,
            sources: BTreeMap::new(),
            frozen: BTreeMap::new(),
            uncharged: blame.uncharged.clone(),
            original_rows: std::mem::take(&mut blame.rejection_rows),
            diagnostic: blame.new_unlocated.clone(),
            comparisons: 0,
            steps: std::mem::take(&mut self.trace.ledger.audit.stepped),
            stripped: false,
            added: BTreeSet::new(),
            control: None,
            unavailable: BTreeSet::new(),
        };
        if let Some(old) = self.trace.isolation.take() {
            q.diagnostic.extend(old.diagnostic);
            q.comparisons = old.comparisons;
            q.dependents = old.dependents;
            q.sources = old.sources;
            q.frozen = old.frozen;
            q.accepted = old.accepted;
            q.added = old.added;
        }
        q
    }

    fn begin_isolation(
        &mut self,
        blame: &mut blame::Round,
        pins: &BTreeSet<Digest>,
        cx: Context<'_>,
        live: &BTreeSet<Digest>,
    ) {
        let ids = self.take_trial_ids();
        let original = Arc::new(Frame::capture(self));
        let mut q = self.next_isolation(blame);
        let identity = ledger::Identities::new(&self.ladders, cx.table, live);
        let mut candidates = Vec::new();
        let mut target = pins.clone();
        let mut parked = BTreeSet::new();
        let mut independent = blame.failures.clone();
        let mut missing = BTreeSet::new();
        for &id in &ids {
            let f = Frozen::capture(&self.trace.ledger.audit.elements[id], self, &identity);
            let missing_view = self.rollback_nomination(id, blame);
            let e = &mut self.trace.ledger.audit.elements[id];
            e.isolation = Some(Evidence {
                round: self.last_round,
                uncharged: blame.uncharged.clone(),
                state: "queued",
                control: None,
                since: vec![],
            });
            if e.is_pin() {
                self.trace.decisions.decided.insert((e.origin.clone(), e.kind));
                target.retain(|k| !e.keys.contains(k));
            }
            let direct = missing_view.is_some() || e.direct_rejection(blame, &original.projected);
            for slot in &f.slots {
                self.ladders.undo(slot);
                self.paired.remove(slot);
                independent.remove(slot);
                parked.insert(slot.clone());
            }
            for origin in e.requesters.keys() {
                if let Origin::Site(SiteId::Range(r)) = origin {
                    independent.remove(&Site::Range(r.clone()));
                }
            }
            if e.grew || !e.useful() && (direct || e.harmed.len() > e.signals.helped.len()) {
                e.reject(self.last_round, &BTreeSet::new(), "direct_or_excess_harm");
                if let Some(at) = missing_view {
                    e.state = "reverted";
                    independent.remove(&at);
                    missing.insert(at);
                }
            } else {
                e.state = "unattributed";
                candidates.push(id);
            }
            q.sources.insert(id, original.clone());
            q.frozen.insert(id, f);
        }
        for e in &self.trace.ledger.audit.elements {
            if e.state == "accepted" && e.is_pin() {
                target.extend(e.keys.intersection(pins).copied());
            }
        }
        self.trials.park(&parked, &mut self.pins);
        self.trace.decisions.removed += pins.difference(&target).count();
        q.active.clone_from(&ids);
        // WP-517's independent advances belong to the rollback. They are
        // never recomputed or advanced while testing an isolated subset.
        for at in missing {
            if !self.after_nomination(&at, cx, self.last_round) {
                independent.insert(at, "directive_pair");
            }
        }
        q.park_dependents(self, &mut independent, cx, live);
        q.retire_dependents(self, false);
        blame.failures = independent;
        self.step_before_replan(blame, self.last_round, cx, live);
        let audit = &self.trace.ledger.audit;
        let retained =
            !q.steps.is_empty() || !audit.stepping.is_empty() || !audit.pending.is_empty();
        let first = self.trace.decisions.schedule.waiting.len();
        self.trace.decisions.schedule.rollback();
        audit.split(&mut self.trace.decisions, &candidates);
        self.trace.decisions.schedule.split_rollback(first, retained);
        if &target != pins {
            self.trace.replacement = Some(target);
        }
        blame.isolation = Some(q.row(self, "unattributed", &BTreeSet::new()));
        q.active.clear();
        self.trace.isolation = Some(Box::new(q));
    }

    fn spend_isolated(&mut self, id: usize) {
        let e = &self.trace.ledger.audit.elements[id];
        for (origin, request) in &e.requesters {
            if request.spent.is_some()
                && let Origin::Site(SiteId::Range(r)) = origin
            {
                let at = Site::Range(r.clone());
                self.trace.cursor.spend(&at, e.kind);
                self.trials.skip(&at, e.kind);
                if e.is_pin() {
                    self.trials.advance_past(&at, e.kind);
                }
            }
        }
    }

    // Reinstall only missing writes of this very reservation, once. An
    // absent pin or failed replay needs the ordinary unavailable path.
    // Outside isolation the orphan sweep restores the prior cursors.
    pub(in super::super) fn restore_context(
        &mut self,
        missing: &birth::Parents,
        recheck: bool,
    ) -> bool {
        let Some(mut q) = self.trace.isolation.take() else { return false };
        let mut restored = false;
        for id in q.active.iter().filter(|id| missing.contains(id)) {
            let f = &q.frozen[id];
            if !recheck && f.pins.is_empty() && f.replay(&q.sources[id], self) {
                restored = true;
            } else {
                q.unavailable.insert(*id);
            }
        }
        self.trace.isolation = Some(q);
        restored
    }

    // A different planned slot is not evidence about the parked write.
    pub(in super::super) fn skip_unavailable(
        &mut self,
        pins: &BTreeSet<Digest>,
        table: &Physical,
        movers: &BTreeSet<Digest>,
    ) -> bool {
        let Some(mut q) = self.trace.isolation.take() else { return false };
        let mut changed = false;
        loop {
            let live = movers.difference(&self.pins).copied().collect();
            q.validate(self, table, &live);
            if q.unavailable.is_empty() {
                changed |= q.project_dependents(self);
                break;
            }
            changed = true;
            let mut retry = Vec::new();
            for &id in &q.active {
                if !q.unavailable.contains(&id) {
                    retry.push(id);
                    continue;
                }
                let e = &mut self.trace.ledger.audit.elements[id];
                e.state = "unavailable";
                e.isolation.as_mut().unwrap().state = "projection_changed";
                self.spend_isolated(id);
            }
            q.retire_dependents(self, false);
            self.trace.decisions.schedule.unavailable(retry);
            q.unavailable.clear();
            q.schedule(self, pins);
            if self.trace.replacement.is_some() {
                break;
            }
        }
        self.trace.isolation = Some(q);
        changed
    }

    fn cancel_incomplete_trials(&mut self, remaining: &[usize]) {
        let schedule = &mut self.trace.decisions.schedule;
        for &id in remaining.iter().chain(schedule.waiting.iter().flat_map(|g| &g.ids)) {
            self.trace.ledger.audit.elements[id].isolation.as_mut().unwrap().state = "incomplete";
        }
        schedule.waiting.clear();
    }

    // A successful probe becomes the reference image. On failure the
    // remaining ids keep the last measured control and go to the FIFO tail.
    fn judge_subset(
        &mut self,
        q: &mut Isolation,
        blame: &mut blame::Round,
        pins: &BTreeSet<Digest>,
        cx: Context<'_>,
        live: &BTreeSet<Digest>,
        fresh: bool,
    ) -> bool {
        let current = self.trace.ledger.previous.as_ref().unwrap().clone();
        let mut advance = true;
        if let Some(control) = &q.control
            && (fresh || !q.active.is_empty())
        {
            let harm: BTreeSet<_> = current
                .rejected
                .intersection(&control.judged.accepted)
                .chain(&blame.new_unlocated)
                .copied()
                .collect();
            let active = &q.active;
            let inseparable = self.trace.ledger.audit.groups(active).len() == 1;
            let mut remaining = Vec::new();
            let mut reject = Vec::new();
            for &id in active {
                let e = &mut self.trace.ledger.audit.elements[id];
                if e.grew
                    || (inseparable || !e.useful())
                        && (e.direct_rejection(blame, &self.ladders)
                            || e.harmed.len() > e.signals.helped.len())
                    || (inseparable && !harm.is_empty())
                {
                    let readers = if inseparable { harm.clone() } else { e.harmed.clone() };
                    e.reject(current.verify_round, &readers, "refuted");
                    reject.push(id);
                } else {
                    remaining.push(id);
                }
            }
            advance = harm.is_empty() && reject.is_empty() && self.trace.ledger.complete;
            blame.isolation = Some(q.row(
                self,
                if advance && fresh {
                    "fresh_turn"
                } else if advance {
                    "accepted"
                } else if !self.trace.ledger.complete {
                    "incomplete"
                } else {
                    "harm"
                },
                &BTreeSet::new(),
            ));
            for &id in &remaining {
                let e = &mut self.trace.ledger.audit.elements[id];
                (e.state, e.isolation.as_mut().unwrap().state) =
                    if advance { ("accepted", "accepted") } else { ("unattributed", "queued") };
            }
            if advance {
                q.accepted.extend(&remaining);
            } else {
                if self.trace.ledger.complete {
                    self.trace.ledger.audit.split(&mut self.trace.decisions, &remaining);
                } else {
                    self.cancel_incomplete_trials(&remaining);
                }
                for id in reject {
                    self.spend_isolated(id);
                }
            }
        }
        q.retire_dependents(self, advance);
        if q.restore_for_fresh {
            blame.isolation = Some(q.row(self, "restored", &BTreeSet::new()));
        }
        if advance {
            self.retain_accepted(cx.table, live);
            // Isolated writes bypass the ordinary replay chooser. Carry
            // the base observation that nominated each retained write so
            // a later fresh pin can reproduce it on the next map.
            let ids = ledger::Identities::new(&self.ladders, cx.table, live)
                .with_context(&self.trace.context);
            for (at, _) in self.trials.active_writes() {
                if let Some(l) = self.ladders.sites.get(at) {
                    let choice = ids.choice(&self.ladders, at, l.chosen());
                    if self.trace.quality(&choice).is_some() {
                        Self::remember_base(&mut self.trace.cursor, at, &choice);
                    }
                }
            }
            let rollback = q.control.is_none();
            let independent = q
                .uncharged
                .intersection(&current.rejected)
                .filter(|id| !q.original_rows.adds(id, &blame.rejection_rows))
                .copied()
                .collect();
            q.control = Some(Control {
                retained: None,
                rows: std::mem::take(&mut blame.rejection_rows),
                frame: Frame::capture(self),
                judged: current,
                pins: pins.clone(),
            });
            if rollback {
                blame.isolation = Some(q.row(self, "control", &independent));
            }
        }
        advance
    }

    pub(in super::super) fn finish_reservation(&mut self, pins: &BTreeSet<Digest>, budget: bool) {
        if !budget {
            for e in &mut self.trace.ledger.audit.elements {
                if e.state == "unattributed"
                    && let Some(iso) = e.isolation.as_mut()
                {
                    iso.state = "judge_budget";
                }
            }
            self.trace.isolation = None;
            self.trace.replacement = None;
            self.select_best(pins);
        }
    }

    fn start_subset(&mut self, q: &mut Isolation) -> bool {
        // Count actual controls and probes, excluding restores and unrelated fresh turns.
        if !q.fresh && (q.control.is_none() || !q.active.is_empty()) {
            q.comparisons += 1;
        }
        let fresh = std::mem::take(&mut q.fresh);
        if fresh {
            q.active = std::mem::take(&mut self.trace.ledger.audit.measured);
            for &id in &q.active {
                self.trace.ledger.audit.elements[id].isolation = Some(Evidence {
                    round: self.last_round,
                    uncharged: BTreeSet::new(),
                    state: "fresh_turn",
                    control: q.control().map(|c| (c.verify_round, c.overlay)),
                    since: q.accepted.clone(),
                });
            }
        }
        self.trace.ledger.audit.measured.clear();
        fresh
    }

    fn rollback_trial(
        &mut self,
        blame: &mut blame::Round,
        pins: &BTreeSet<Digest>,
        cx: Context<'_>,
        live: &BTreeSet<Digest>,
        budget: bool,
    ) -> bool {
        self.begin_isolation(blame, pins, cx, live);
        self.finish_reservation(pins, budget);
        true
    }

    fn end_at_budget(&mut self, pins: &BTreeSet<Digest>, advance: bool) -> bool {
        for &id in self.trace.decisions.schedule.waiting.iter().flat_map(|g| &g.ids) {
            self.trace.ledger.audit.elements[id].isolation.as_mut().unwrap().state = "judge_budget";
        }
        if advance && self.trace.decisions.schedule.waiting.is_empty() {
            return false;
        }
        self.trace.replacement = None;
        self.select_best(pins);
        true
    }

    fn incomplete_control(
        &mut self,
        ongoing: Option<&Isolation>,
        blame: &mut blame::Round,
    ) -> bool {
        if !self.trace.ledger.complete
            && let Some(q) = ongoing
            && q.active.is_empty()
            && !q.fresh
        {
            self.trace.ledger.audit.measured.clear();
            self.cancel_incomplete_trials(&[]);
            blame.isolation = Some(q.row(self, "incomplete", &BTreeSet::new()));
            return true;
        }
        false
    }

    pub(in super::super) fn isolate(
        &mut self,
        blame: &mut blame::Round,
        pins: &BTreeSet<Digest>,
        cx: Context<'_>,
        live: &BTreeSet<Digest>,
        (tracks, files): (&[UnitTrack], &[OverlayFile]),
        budget: bool,
    ) -> bool {
        self.trace.decisions.schedule.observed();
        let mut ongoing = self.trace.isolation.take();
        if self.incomplete_control(ongoing.as_deref(), blame) {
            return false;
        }
        if let Some(q) = ongoing.as_mut() {
            q.compare_rows(self.trace.ledger.previous.as_ref().unwrap(), blame);
        }
        let steps = self.surfaced(blame, live);
        blame.new_unlocated.retain(|reader| !steps.contains_key(reader));
        // A bundle going back to the control has not advanced the reader.
        // Its isolated replay may surface the same request for the first time.
        let keep = ongoing.is_none() && !self.requires_split(blame, false, false);
        let ledger = &mut self.trace.ledger;
        let mut steps = Some(steps);
        if keep
            && blame.uncharged.is_empty()
            && let Some(current) = ledger.previous.as_ref()
        {
            ledger.audit.advance_readers(current, steps.take().unwrap(), blame);
        }
        if self.requires_split(blame, ongoing.is_some(), ongoing.as_ref().is_some_and(|q| q.fresh))
        {
            // The fresh turn made its own changes. Freeze those, too,
            // without overtaking reservations from the earlier split.
            self.trace.isolation = ongoing.take();
            return self.rollback_trial(blame, pins, cx, live, budget);
        }
        let Some(mut q) = ongoing else {
            return false;
        };
        if q.strip(self, blame, cx.table, live, tracks) {
            self.trace.isolation = Some(q);
            self.finish_reservation(pins, budget);
            return true;
        }
        let fresh = self.start_subset(&mut q);
        if q.control.is_some()
            && q.active.is_empty()
            && !fresh
            && self.trace.decisions.schedule.waiting.is_empty()
        {
            blame.isolation = Some(q.row(self, "restored", &BTreeSet::new()));
            return false;
        }
        if !fresh && q.remove_failed_children(self, blame) {
            // This trial did not judge the image after undoing the child.
            // Compare that image before accepting a new control.
            blame.isolation = Some(q.row(self, "dependent_refuted", &BTreeSet::new()));
            if budget {
                self.trace.isolation = Some(q);
            } else {
                self.select_best(pins);
            }
            return true;
        }
        let advance = self.judge_subset(&mut q, blame, pins, cx, live, fresh);
        if advance && !q.active.is_empty() {
            let ledger = &mut self.trace.ledger;
            ledger.audit.advance_readers(ledger.previous.as_ref().unwrap(), steps.unwrap(), blame);
            // start_subset consumed the active trials. Only stalled provisional
            // writes can have returned to measured. Keep the cleared sibling
            // on the control and isolate those writes before leaving the queue.
            let stalled = &ledger.audit.measured;
            if !stalled.is_empty() {
                q.accepted.retain(|id| !stalled.contains(id));
                blame.rejection_rows = q.control.take().unwrap().rows;
                self.trace.isolation = Some(q);
                return self.rollback_trial(blame, pins, cx, live, budget);
            }
        }
        if advance && !self.trace.decisions.schedule.waiting.is_empty() {
            // This comparison established the next control. Capture its
            // writes before a sibling or a fresh turn changes the image.
            self.save_best(pins, blame, cx.table, live);
        }
        if !budget {
            return self.end_at_budget(pins, advance);
        }
        if self.trace.decisions.schedule.waiting.is_empty() && advance {
            self.trace.decisions.schedule.due();
            return false;
        }
        // A fresh request must see the newly accepted control. A rejected
        // subset cannot itself qualify its proposal for another attempt.
        if advance && self.trace.ledger.complete {
            self.trace.ledger.audit.control_inputs(tracks, files);
        }
        if (std::mem::take(&mut q.restore_for_fresh) || !self.trace.decisions.schedule.due())
            && !self.trace.decisions.schedule.waiting.is_empty()
        {
            if !advance {
                self.trace.decisions.schedule.rollback();
                q.active.clear();
                let c = q.control.as_ref().unwrap();
                c.frame.restore(self);
                if pins != &c.pins {
                    self.trace.replacement = Some(c.pins.clone());
                }
                q.restore_for_fresh = true;
                self.trace.isolation = Some(q);
                return true;
            }
            if q.try_fresh(self, blame, cx, live) {
                self.trace.isolation = Some(q);
                return true;
            }
        }
        q.schedule(self, pins);
        self.trace.isolation = Some(q);
        true
    }
}

#[cfg(test)]
pub(in crate::migrate_run::sweep) mod tests;
