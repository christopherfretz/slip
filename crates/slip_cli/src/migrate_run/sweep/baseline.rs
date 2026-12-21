//! Selection is separate from authorization. Even the best earlier
//! projection is reduced and compared again, including every reader.
use super::*;

pub(super) struct Saved {
    round: u64,
    map_pins: BTreeSet<Digest>,
    projected: Ladders,
    trials: Trials,
    local: BTreeSet<Digest>,
    shared: BTreeSet<Digest>,
    failures: Vec<Site>,
    guards: BTreeMap<Site, (Digest, String)>,
    skipped: BTreeSet<Site>,
}

impl Projection {
    pub(super) fn save_best(&mut self, pins: &BTreeSet<Digest>, blame: &blame::Round) {
        let Some(best) = &self.trace.ledger.best else { return };
        if best.verify_round != self.last_round || self.trace.terminal.is_some() {
            return;
        }
        self.trace.saved = Some(Box::new(Saved {
            round: self.last_round,
            map_pins: pins.clone(),
            projected: self.ladders.clone(),
            trials: self.trials.clone(),
            local: self.pins.clone(),
            shared: self.shared_writes.clone(),
            failures: blame.failures.keys().cloned().collect(),
            guards: self.guards.clone(),
            skipped: self.trace.cursor.skipped.clone(),
        }));
    }

    // Restore the planner inputs first. Only a map made with those pins
    // may consume the projected choices, including its atomic write units.
    pub(super) fn select_best(&mut self, pins: &BTreeSet<Digest>) -> bool {
        let Some(saved) = &self.trace.saved else { return false };
        self.trace.terminal = Some(saved.round);
        if saved.map_pins != *pins {
            self.trace.replacement = Some(saved.map_pins.clone());
        } else {
            self.restore_best();
        }
        true
    }

    pub(super) fn restore_best(&mut self) {
        let Some(saved) = self.trace.saved.take() else { return };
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
