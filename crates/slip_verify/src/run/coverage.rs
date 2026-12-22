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
    // A gap that was never allowed already makes a run incomplete.
    // Only an edit blocking a requested allowance changes that verdict.
    pub(super) blocked_edit: bool,
}

/// Evidence about changes at a selected observer. A refused transform
/// has no post-image. An identity image is a tree with no root maps.
#[derive(Clone, Copy)]
pub enum ImageReads<'a> {
    NoImage,
    Overlay { overlay: &'a Overlay, post: Option<&'a Shard> },
    Tree { post: Option<&'a Shard>, to_subject: &'a dyn Fn(&[u8]) -> Vec<u8> },
}

impl std::fmt::Debug for ImageReads<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NoImage => "NoImage",
            Self::Overlay { .. } => "Overlay",
            Self::Tree { .. } => "Tree",
        })
    }
}

/// Keep the readers of each affected path until both images have been
/// folded. Only a parsed reader can discharge an input, and never a gap's
/// own changed main, even if another configuration reads that main.
#[derive(Default, Debug)]
pub struct MapCoverage {
    result: Coverage,
    parsed: BTreeSet<Vec<u8>>,
    gaps: BTreeMap<Vec<u8>, BTreeSet<u64>>,
    unproven: BTreeSet<u64>,
}

// Failed parses still expose a gap's own input changes. Only successful
// parses can supply coverage for another observer's changed input.
fn parsed(shard: &Shard) -> bool {
    shard.outcome.status == Status::Ok
}

impl MapCoverage {
    pub fn gap_post(&mut self, position: u64, post: Option<&Shard>) {
        if post.is_some_and(parsed) {
            self.result.parsed_posts.insert(position);
        }
    }

    pub fn observe(
        &mut self,
        position: u64,
        main: &[u8],
        map: &Shard,
        allowed: &BTreeSet<Vec<u8>>,
        image: ImageReads<'_>,
    ) {
        let ok = parsed(map);
        let named = allowed.contains(main);
        let mut proven = true;
        match image {
            ImageReads::NoImage => {}
            ImageReads::Overlay { overlay, post } => {
                // A transform does not schedule a post job for a gap.
                // Any parse that did run must account for its reads.
                if map.inputs.is_none() || post.is_some_and(|s| s.inputs.is_none()) {
                    proven = overlay.files.iter().all(|file| file.pre == file.post);
                }
                let post = post.filter(|s| !ok || parsed(s));
                for path in map
                    .inputs
                    .iter()
                    .flatten()
                    .chain(post.into_iter().flat_map(|s| s.inputs.iter().flatten()))
                    .map(|f| f.path.as_slice())
                    .chain(std::iter::once(main))
                {
                    if overlay
                        .find(path)
                        .is_some_and(|i| overlay.files[i].pre != overlay.files[i].post)
                    {
                        if ok {
                            self.parsed.insert(path.to_vec());
                        } else {
                            self.gaps.entry(path.to_vec()).or_default().insert(position);
                        }
                    }
                }
            }
            ImageReads::Tree { post, to_subject } => {
                if ok {
                    self.parsed.extend(map.inputs.iter().flatten().map(|f| f.path.clone()));
                    if let Some(shard) = post.filter(|s| parsed(s)) {
                        self.parsed
                            .extend(shard.inputs.iter().flatten().map(|f| to_subject(&f.path)));
                    }
                } else {
                    proven = self.tree_changes(position, main, map, post, to_subject);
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
        if !proven {
            self.unproven.insert(position);
        }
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

    /// Compare the records from the two parses, without reading live files.
    /// A one-sided input has no equal counterpart. A missing input table or
    /// ambiguous subject path cannot prove that the allowance is safe.
    fn tree_changes(
        &mut self,
        position: u64,
        main: &[u8],
        map: &Shard,
        post: Option<&Shard>,
        to_subject: &dyn Fn(&[u8]) -> Vec<u8>,
    ) -> bool {
        let (Some(before), Some(after)) = (&map.inputs, post.and_then(|s| s.inputs.as_ref()))
        else {
            return false;
        };
        let mut old: BTreeMap<_, _> =
            before.iter().map(|f| (f.path.as_slice(), (f.size, f.content))).collect();
        let has_main = old.contains_key(main);
        let mut seen = BTreeSet::new();
        for f in after {
            let path = to_subject(&f.path);
            if old.remove(path.as_slice()) != Some((f.size, f.content)) {
                self.gaps.entry(path.clone()).or_default().insert(position);
            }
            if !seen.insert(path) {
                return false;
            }
        }
        for path in old.keys() {
            self.gaps.entry(path.to_vec()).or_default().insert(position);
        }
        has_main && seen.contains(main)
    }

    /// A parsed observer may first read an overlaid file in the post-image.
    /// Only paths already at issue need to be checked when the map fold is complete.
    pub fn parsed_post(&mut self, post: &Shard) {
        if !self.gaps.is_empty() && parsed(post) {
            for input in post.inputs.iter().flatten() {
                if self.gaps.contains_key(&input.path) {
                    self.parsed.insert(input.path.clone());
                }
            }
        }
    }

    pub fn finish(&self) -> Coverage {
        let mut result = self.result.clone();
        for (path, readers) in &self.gaps {
            for position in readers {
                let row = result.rows.get_mut(position).expect("recorded map gap");
                if row.main == *path || !self.parsed.contains(path) {
                    result.blocked_edit |= row.allowed;
                    row.allowed = false;
                    result.unverified.insert(path.clone());
                }
            }
        }
        for position in &self.unproven {
            result.rows.get_mut(position).expect("recorded map gap").allowed = false;
        }
        result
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
            blocked_edit: false,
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
