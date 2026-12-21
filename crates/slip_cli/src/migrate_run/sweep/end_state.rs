//! WP-543. Keep the search control separate from the image authorized for
//! publication. A replan can intervene between selecting it and judging it.
use super::*;
use crate::migrate_run::moved_pct_json;
use crate::verify_diagnostics::Evidence;

pub(super) const RESERVE: u64 = 2;
pub(super) const NO_RESERVE: &str = "judge_budget_without_reserve";

#[derive(Default)]
pub(super) struct EndState {
    pub entered: bool,
    pub checks: Option<u64>,
    best: Option<Value>,
    before: BTreeMap<Vec<u8>, Digest>,
    readers: BTreeSet<Digest>,
    files: BTreeSet<Vec<u8>>,
    entities: BTreeSet<Digest>,
}

impl Trace {
    // Count placements on the judgment that supplied the best control.
    // The withdrawal may place a different set even if its map is identical.
    pub(super) fn remember_control(
        &mut self,
        round: u64,
        plan: &slip_reduce::fold::FoldOutput,
        evidence: &Evidence,
    ) {
        let Some(best) = &self.ledger.best else { return };
        if best.verify_round != round {
            return;
        }
        let owned = plan.mover_units.len() + plan.stayer_units.len();
        let moved = plan
            .mover_units
            .iter()
            .chain(&plan.stayer_units)
            .filter(|key| evidence.placement.get(key) == Some(&true))
            .count();
        self.end.best = Some(json_obj(vec![
            ("verify_round", json_u64(round)),
            ("overlay", Value::Str(best.overlay.to_string())),
            ("publishable", Value::Bool(false)),
            ("movers", json_u64(moved as u64)),
            ("owned", json_u64(owned as u64)),
            ("moved_pct", moved_pct_json(moved as u64, (owned - moved) as u64)),
        ]));
    }
}

impl EndState {
    pub(super) fn observe(&mut self, image: &Overlay, withdrawal: &withdraw::Withdrawal) {
        if let Some(left) = &mut self.checks {
            *left -= 1;
        }
        if !withdrawal.active() {
            self.before = image
                .files
                .iter()
                .filter(|f| f.pre != f.post)
                .map(|f| (f.path.clone(), f.post.content))
                .collect();
            return;
        }
        // Save the attempted reset before its verdict can revert it.
        // Include changes in another file through a tied opening or unit.
        self.readers.extend(withdrawal.readers.keys());
        self.entities.extend(&withdrawal.entities);
        self.files.extend(withdrawal.last_files.keys().cloned());
        for (path, post) in std::mem::take(&mut self.before) {
            if image.find(&path).is_none_or(|i| image.files[i].post.content != post) {
                self.files.insert(path);
            }
        }
    }

    pub(super) fn report(
        &self,
        report: &mut Value,
        stop: &str,
        gate: Option<&publication::Verdict>,
        moved: Option<usize>,
        owned: usize,
    ) {
        if self.checks.is_none() && stop != NO_RESERVE {
            return;
        }
        let rejected =
            gate.into_iter().flat_map(|v| v.rejected.keys().chain(&v.missing)).copied().collect();
        let files = self
            .files
            .iter()
            .map(|f| Value::Str(String::from_utf8_lossy(f).into_owned()))
            .collect();
        let row = json_obj(vec![
            ("published", Value::Bool(moved.is_some())),
            ("reason", Value::Str(stop.into())),
            (
                "published_moved_pct",
                moved.map_or(Value::Null, |n| moved_pct_json(n as u64, (owned - n) as u64)),
            ),
            ("best_control", self.best.clone().unwrap_or(Value::Null)),
            ("withdrawn_readers", evidence::keys(&self.readers)),
            ("withdrawn_files", Value::Array(files)),
            ("withdrawn_entities", evidence::keys(&self.entities)),
            ("rejected_readers", evidence::keys(&rejected)),
        ]);
        if let Value::Object(fields) = report {
            fields.push(("end_state".into(), row));
        }
    }
}
