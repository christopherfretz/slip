//! FIFO across splits, including a split of a previously scheduled half.
//! A rollback establishes a new comparison baseline. It cannot double as
//! the isolated judgment of another batch.
use super::{Value, json_obj, json_u64};
use std::collections::VecDeque;

const BURST: u64 = 2;

pub(super) struct Group {
    pub ids: Vec<usize>,
    pub split: u64,
    retry: bool,
    queued: u64,
    latest: u64,
}

#[derive(Default)]
pub(super) struct Schedule {
    pub(super) waiting: VecDeque<Group>,
    pub running: Option<Group>,
    consecutive: u64,
    rollback: bool,
    previous: &'static str,
}

impl Schedule {
    pub(super) fn observed(&mut self) -> Option<Group> {
        let trial = self.running.take();
        let rollback = std::mem::take(&mut self.rollback);
        self.previous = if trial.is_some() {
            "isolated_trial"
        } else if rollback {
            "rollback"
        } else {
            "fresh_turn"
        };
        trial
    }

    pub(super) fn enqueue(&mut self, pass: u64, ids: &[usize]) {
        // A failed isolated group can require one restore. A fresh
        // turn can require both the rollback and its stripped control.
        let ahead = self.waiting.len() as u64;
        let fresh = (self.consecutive + ahead) / BURST;
        let latest = pass + u64::from(self.rollback) + 2 * ahead + 3 * fresh + 1;
        self.waiting.push_back(Group {
            ids: ids.to_vec(),
            split: pass,
            retry: false,
            queued: pass,
            latest,
        });
    }

    pub(super) fn rollback(&mut self) {
        self.rollback = true;
    }

    pub(super) fn due(&mut self) -> bool {
        if self.waiting.is_empty() || self.consecutive == BURST {
            self.consecutive = 0;
            return false;
        }
        true
    }

    pub(super) fn split_rollback(&mut self, pass: u64, ids: &[usize], retained: bool) {
        let first = self.waiting.len();
        self.rollback();
        self.split(pass, ids);
        // Reserve one more judgment only when the initial rollback
        // carries steps. Never change an older group's deadline.
        if retained {
            for group in self.waiting.iter_mut().skip(first) {
                group.latest += 1;
            }
        }
    }

    pub(super) fn split(&mut self, pass: u64, ids: &[usize]) {
        let (left, right) = ids.split_at(ids.len() / 2);
        for group in [left, right].into_iter().filter(|g| !g.is_empty()) {
            self.enqueue(pass, group);
        }
    }

    // The planned group did not reach the judge. Keep the original
    // deadline for every participant whose exact write still applies.
    pub(super) fn unavailable(&mut self, retry: Vec<usize>) {
        let mut group = self.running.take().expect("unavailable isolated projection");
        self.consecutive -= 1;
        if !retry.is_empty() {
            group.ids = retry;
            self.waiting.push_front(group);
        }
    }

    pub(super) fn pop(&mut self) -> Option<Group> {
        self.waiting.pop_front()
    }

    // An ordinary deferred pin has no split predecessors. Its reservation
    // protects the map rebuild but does not start a burst of split groups.
    pub(super) fn reserve_solo(&mut self, pass: u64, id: usize) {
        debug_assert!(self.waiting.is_empty() && self.running.is_none());
        self.consecutive = 0;
        // A rollback still due can take one judgment. A restored map
        // has already observed it and needs only the solo judgment.
        let latest = pass + 1 + u64::from(self.rollback);
        self.dispatch(Group { ids: vec![id], split: pass, retry: true, queued: pass, latest });
    }

    pub(super) fn dispatch(&mut self, group: Group) {
        self.consecutive += 1;
        self.running = Some(group);
    }

    pub(super) fn report(&self, pass: u64, budget: bool) -> Option<Value> {
        if self.running.is_none() && self.waiting.is_empty() {
            return None;
        }
        // Project the earliest slots. A later rollback moves them back
        // within their fixed deadlines. A covered group frees its slot.
        let mut rows = Vec::new();
        let mut slot = pass + 1;
        let mut streak = self.consecutive;
        if self.running.is_some() {
            streak -= 1;
        } else if self.rollback || !budget {
            // The next judgment is either rollback or the fresh turn.
            slot += 1;
        }
        for group in self.running.iter().chain(&self.waiting) {
            if streak == BURST {
                streak = 0;
                slot += 1;
            }
            let reason = if budget {
                "judge_budget"
            } else if group.queued == pass {
                if group.retry { "deferred" } else { "split" }
            } else {
                self.previous
            };
            rows.push(json_obj(vec![
                (
                    "elements",
                    Value::Array(group.ids.iter().map(|&id| json_u64(id as u64)).collect()),
                ),
                ("split_pass", json_u64(group.split)),
                ("scheduled_pass", json_u64(slot)),
                ("latest_pass", json_u64(group.latest)),
                ("reason", Value::Str(reason.into())),
            ]));
            streak += 1;
            slot += 1;
        }
        Some(Value::Array(rows))
    }
}
