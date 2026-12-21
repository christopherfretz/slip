//! Map failures are selected but never compared. Keep the map's first
//! diagnostic as recorded, including its source location when available.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use slip_model::result::UnparsedObserver;
use slip_model::{Overlay, Shard, Status};

use super::{MapShard, Report, State, Value, bytes, digest, obj, path, text, uv};

#[derive(Clone, Default, Debug, Eq, PartialEq)]
pub struct Coverage {
    pub rows: BTreeMap<u64, UnparsedObserver>,
    // Standalone verify can parse the post image even when the map
    // diagnosed the pre image. Preserve its original §7 state.
    parsed_posts: BTreeSet<u64>,
    pub unused: BTreeSet<Vec<u8>>,
    pub unverified: BTreeSet<Vec<u8>>,
}

/// Intersect only the actual edit paths with the inputs recorded by map.
/// A file read by even one parsed observer has a separate comparison path.
#[derive(Default, Debug)]
pub struct MapCoverage {
    pub result: Coverage,
    parsed: BTreeSet<Vec<u8>>,
}

impl MapCoverage {
    /// Record the post side of a gap after checking its job identity.
    pub fn gap_post(&mut self, position: u64, post: Option<&Shard>) {
        if post.is_some_and(|s| s.outcome.status == Status::Ok) {
            self.result.parsed_posts.insert(position);
        }
    }

    pub fn observe(
        &mut self,
        position: u64,
        main: &[u8],
        map: &Shard,
        allowed: &BTreeSet<Vec<u8>>,
        overlay: Option<&Overlay>,
    ) {
        let ok = map.outcome.status == Status::Ok;
        let named = allowed.contains(main);
        if let Some(overlay) = overlay {
            for input in map.inputs.iter().flatten() {
                if overlay
                    .find(&input.path)
                    .is_none_or(|i| overlay.files[i].pre == overlay.files[i].post)
                {
                    continue;
                }
                if ok {
                    self.parsed.insert(input.path.clone());
                    self.result.unverified.remove(&input.path);
                } else if !self.parsed.contains(&input.path) {
                    self.result.unverified.insert(input.path.clone());
                }
            }
        }
        if ok {
            if named {
                self.result.unused.insert(main.to_vec());
            }
            return;
        }
        let allowed = named && matches!(map.outcome.status, Status::Diagnosed | Status::Rejected);
        self.result.rows.insert(
            position,
            UnparsedObserver {
                observer: map.observer,
                main: main.to_vec(),
                diagnostic: map.outcome.message.clone(),
                allowed,
            },
        );
    }
}

impl Coverage {
    fn state(&self, position: u64) -> State {
        if self.parsed_posts.contains(&position) { State::Unverifiable } else { State::NeverParsed }
    }

    pub fn covers(&self, requested: bool) -> bool {
        requested
            && (!self.rows.is_empty() || !self.unused.is_empty())
            && self.rows.values().all(|row| row.allowed)
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.unused.is_empty() && self.unverified.is_empty()
    }

    pub(super) fn denied(&self) -> u64 {
        self.rows.values().filter(|row| !row.allowed).count() as u64
    }

    /// Replay the same limits when apply reads a stored result or the
    /// transform stopped before producing a verification report.
    pub fn stored_lines(result: &slip_model::result::TransformResult) -> String {
        let coverage = Self {
            parsed_posts: BTreeSet::new(),
            rows: (0..).zip(result.unparsed_observers.iter().cloned()).collect(),
            unused: result.allowance_unused.iter().cloned().collect(),
            unverified: result.unverified_by_unparsed.iter().cloned().collect(),
        };
        if coverage.is_empty() {
            return String::new();
        }
        let mut line = String::from("map coverage");
        coverage.summary(&mut line);
        line.push('\n');
        for row in coverage.rows.values() {
            let _ = writeln!(line, "map diagnostic {}: {}", path(&row.main), text(&row.diagnostic));
        }
        line
    }

    pub(super) fn summary(&self, line: &mut String) {
        for (label, allowed) in [("unparsed", false), ("unparsed_allowed", true)] {
            let list: Vec<_> = self.rows.values().filter(|r| r.allowed == allowed).collect();
            if !list.is_empty() {
                let _ = write!(line, "; {label} {}", list.len());
                for row in list {
                    let _ = write!(line, " {}", path(&row.main));
                }
                if allowed {
                    line.push_str(" (these files were not edited and not checked)");
                }
            }
        }
        for (label, paths) in
            [("allowance_unused", &self.unused), ("unverified_by_unparsed", &self.unverified)]
        {
            if !paths.is_empty() {
                let _ = write!(line, "; {label} {}", paths.len());
                for p in paths {
                    let _ = write!(line, " {}", path(p));
                }
            }
        }
    }

    pub(super) fn add_json(&self, observers: &mut BTreeMap<u64, Value>, limits: &mut Vec<Value>) {
        for (&position, r) in &self.rows {
            let label = if r.allowed { "unparsed_allowed" } else { "unparsed" };
            let mut reasons = Vec::new();
            if r.allowed {
                limits.push(obj(vec![
                    ("limit", Value::Str(label.into())),
                    ("position", uv(position)),
                    ("observer", digest(&r.observer)),
                    ("main", bytes(&r.main)),
                ]));
            } else {
                reasons.push(obj(vec![("reason", Value::Str(label.into()))]));
            }
            observers.insert(
                position,
                obj(vec![
                    ("position", uv(position)),
                    ("observer", digest(&r.observer)),
                    ("main", bytes(&r.main)),
                    ("state", Value::Str(label.into())),
                    (
                        "tier",
                        if r.allowed { Value::Null } else { Value::Str("not_accepted".into()) },
                    ),
                    ("diagnostic", Value::Str(r.diagnostic.clone())),
                    ("reasons", Value::Array(reasons)),
                ]),
            );
        }
    }

    pub(super) fn errors(&self, out: &mut String) {
        for (&position, r) in &self.rows {
            let label = if r.allowed { "unparsed_allowed" } else { self.state(position).name() };
            let _ = writeln!(out, "slip: {label}: {}: {}", path(&r.main), text(&r.diagnostic));
        }
    }
}

impl Report {
    /// Only a matching job can be reported as a gap in the map. A missing,
    /// failed or stale job takes its ordinary failure path instead.
    pub fn map_gap(
        &self,
        observer: &slip_model::Digest,
        map: Option<MapShard>,
        verify: Option<&Shard>,
    ) -> bool {
        let Some(MapShard::Read { status: Status::Diagnosed | Status::Rejected, id }) = map else {
            return false;
        };
        verify.is_some_and(|v| {
            self.verify_identity(v, observer).is_ok()
                && match v.outcome.status {
                    Status::Failed => false,
                    Status::Diagnosed | Status::Rejected => true,
                    Status::Ok => v.verdict.as_ref().is_some_and(|verdict| {
                        verdict.kind == slip_model::verdict::VerdictKind::Unverifiable
                            && verdict.pre == id
                    }),
                }
        })
    }

    /// Install separately from the compared positions. These positions are never jobs
    /// contributing to stale, ownership, spelling or closed-world evidence.
    pub fn map_coverage(&mut self, coverage: Coverage) {
        assert!(self.coverage.is_empty());
        for (&position, r) in &coverage.rows {
            assert!(position < self.header.plan_observers);
            assert!(self.positions.insert(position));
            assert!(self.observers.insert(r.observer));
            self.selected += 1;
            self.states[coverage.state(position).index()] += 1;
            self.all_good &= r.allowed;
        }
        self.coverage = coverage;
    }

    /// Membership in plan order, independent of the permission on each row.
    pub(crate) fn map_gaps(&self) -> impl Iterator<Item = slip_model::Digest> + '_ {
        self.coverage.rows.values().map(|r| r.observer)
    }

    pub fn unparsed_count(&self) -> u64 {
        self.coverage.rows.len() as u64
    }
}
