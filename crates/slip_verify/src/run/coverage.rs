//! A failed parse can stop before any particular include. Coverage therefore
//! starts at the complete set of overlay edits, never at a gap's reads.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use slip_model::result::UnparsedObserver;
use slip_model::{Digest, Overlay, Shard, Status};

use super::{FileId, MapShard, Report, State, Value, bytes, digest, obj, path, text, uv};

type Paths = BTreeSet<Vec<u8>>;
type Ids = BTreeMap<Vec<u8>, FileId>;

#[derive(Clone, Default, Debug, Eq, PartialEq)]
pub struct Coverage {
    pub rows: BTreeMap<u64, UnparsedObserver>,
    reasons: BTreeMap<u64, &'static str>,
    parsed_posts: BTreeSet<u64>,
    pub unused: Paths,
    pub unverified: Paths,
    pub(super) blocked_edit: bool,
}

#[derive(Clone, Debug)]
struct Gap {
    observer: Digest,
    main: Vec<u8>,
    status: Status,
    diagnostic: String,
    post_parsed: bool,
}

/// A transform may stop before it can build a report. Keep the map
/// diagnostics and the names of successful mains, without their inputs.
#[derive(Clone, Debug, Default)]
pub struct Gaps {
    rows: BTreeMap<u64, Gap>,
    successful: Paths,
}

impl Gaps {
    pub fn observe(&mut self, position: u64, main: &[u8], map: &Shard, named: &Paths) {
        if map.outcome.status == Status::Ok {
            if named.contains(main) {
                self.successful.insert(main.to_vec());
            }
        } else {
            self.rows.insert(
                position,
                Gap {
                    observer: map.observer,
                    main: main.to_vec(),
                    status: map.outcome.status,
                    diagnostic: map.outcome.message.clone(),
                    post_parsed: false,
                },
            );
        }
    }

    pub fn add_to(&self, report: &mut Report) {
        for main in &self.successful {
            report.allowances.successful_map(main);
        }
        for (&position, g) in &self.rows {
            report.add_gap(position, g.observer, &g.main, g.status, &g.diagnostic, g.post_parsed);
        }
    }

    pub fn refused(&self, named: &Paths, ids: &Ids) -> Coverage {
        decide(self, named, Changed::NoImage(ids), &BTreeSet::new())
    }

    pub fn uncompared(&self, named: &Paths, ids: &Ids, overlay: &Overlay) -> Coverage {
        decide(self, named, Changed::Overlay(overlay, ids), &BTreeSet::new())
    }
}

#[derive(Clone, Copy)]
enum Changed<'a> {
    NoImage(&'a Ids),
    Overlay(&'a Overlay, &'a Ids),
    Tree,
}

/// A main reached through another name still counts as edited. In the
/// other direction, identity cannot substitute for a compared post path.
fn decide(gaps: &Gaps, named: &Paths, changed: Changed<'_>, covered: &BTreeSet<usize>) -> Coverage {
    let mut result = Coverage {
        unused: named.intersection(&gaps.successful).cloned().collect(),
        ..Coverage::default()
    };
    if gaps.rows.is_empty() {
        return result;
    }
    let ids = match changed {
        Changed::Tree => None,
        Changed::NoImage(ids) | Changed::Overlay(_, ids) => Some(ids),
    };
    let mains: BTreeSet<_> = gaps.rows.values().map(|g| g.main.as_slice()).collect();
    let mut edited = Paths::new();
    let mut edited_ids = BTreeSet::new();
    let mut missing_id = false;
    if let Changed::Overlay(overlay, ids) = changed {
        let main_ids: BTreeSet<_> = mains.iter().filter_map(|m| ids.get(*m)).collect();
        for (index, file) in overlay.files.iter().enumerate().filter(|(_, f)| f.pre != f.post) {
            let id = ids.get(&file.path);
            missing_id |= id.is_none();
            if mains.contains(file.path.as_slice()) || id.is_some_and(|i| main_ids.contains(i)) {
                edited.insert(file.path.clone());
                edited_ids.extend(id.copied());
            }
            if edited.contains(&file.path) || !covered.contains(&index) {
                result.unverified.insert(file.path.clone());
            }
        }
    }
    for (&position, gap) in &gaps.rows {
        let id = ids.and_then(|map| map.get(&gap.main));
        let requested =
            named.contains(&gap.main) && matches!(gap.status, Status::Diagnosed | Status::Rejected);
        let reason = if !requested {
            Some("not_named")
        } else if ids.is_none() {
            Some("tree_image")
        } else if edited.contains(&gap.main) || id.is_some_and(|i| edited_ids.contains(i)) {
            Some("main_edited")
        } else if missing_id || id.is_none() {
            Some("no_identity")
        } else if !result.unverified.is_empty() {
            Some("uncovered_edit")
        } else {
            None
        };
        if let Some(reason) = reason {
            result.reasons.insert(position, reason);
            result.blocked_edit |= requested && ids.is_some();
        }
        if gap.post_parsed {
            result.parsed_posts.insert(position);
        }
        result.rows.insert(
            position,
            UnparsedObserver {
                observer: gap.observer,
                main: gap.main.clone(),
                diagnostic: gap.diagnostic.clone(),
                allowed: reason.is_none(),
            },
        );
    }
    result
}

#[derive(Clone, Default, Debug)]
pub(super) struct Allowances {
    pub(super) enabled: bool,
    named: Paths,
    ids: Ids,
    gaps: Gaps,
    covered: BTreeSet<usize>,
}

impl Allowances {
    pub(super) fn successful_map(&mut self, main: &[u8]) {
        if self.named.contains(main) {
            self.gaps.successful.insert(main.to_vec());
        }
    }

    pub(super) fn compared(&mut self, overlay: &Overlay, post: &Shard) {
        for input in post.inputs.iter().flatten() {
            if let Some(index) = overlay.find(&input.path) {
                let file = &overlay.files[index];
                if file.pre != file.post
                    && file.post.size == input.size
                    && file.post.content == input.content
                {
                    self.covered.insert(index);
                }
            }
        }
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
            reasons: BTreeMap::new(),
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
        for (position, why) in &self.reasons {
            let _ = write!(line, "; unparsed_reason {} {why}", path(&self.rows[position].main));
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
            let mut fields = vec![
                ("position", uv(position)),
                ("observer", digest(&r.observer)),
                ("main", bytes(&r.main)),
                ("state", Value::Str(label.into())),
                ("tier", if r.allowed { Value::Null } else { Value::Str("not_accepted".into()) }),
                ("diagnostic", Value::Str(r.diagnostic.clone())),
                ("reasons", Value::Array(reasons)),
            ];
            if let Some(why) = self.reasons.get(&position) {
                fields.push(("reason", Value::Str((*why).into())));
            }
            observers.insert(position, obj(fields));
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
        observer: &Digest,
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

    /// A map can have succeeded even when the verify job subsequently
    /// fails before it can be added (for example a missing ownership list).
    pub fn record_map_status(&mut self, main: &[u8], map: Option<MapShard>) {
        if map.is_some_and(MapShard::is_ok) {
            self.allowances.successful_map(main);
        }
    }

    /// Supply identities for allowance checks independently of Rule U.
    /// An absent identity is unknown, never proof of a distinct file.
    pub fn allowances(&mut self, named: &Paths, ids: Ids) {
        assert_eq!(self.selected, 0);
        self.allowances.enabled = true;
        self.allowances.named.clone_from(named);
        self.allowances.ids = ids;
    }

    /// An unparsed map contributes a state and a diagnostic, never a comparison.
    pub fn add_gap(
        &mut self,
        position: u64,
        observer: Digest,
        main: &[u8],
        status: Status,
        diagnostic: &str,
        post_parsed: bool,
    ) {
        assert_ne!(status, Status::Ok);
        assert!(position < self.header.plan_observers);
        assert!(!self.positions.contains(&position) && !self.observers.contains(&observer));
        self.positions.insert(position);
        self.observers.insert(observer);
        self.selected += 1;
        self.invalidate_aggregate_caches();
        let state = if post_parsed { State::Unverifiable } else { State::NeverParsed };
        self.states[state.index()] += 1;
        self.allowances.gaps.rows.insert(
            position,
            Gap {
                observer,
                main: main.to_vec(),
                status,
                diagnostic: diagnostic.to_owned(),
                post_parsed,
            },
        );
    }

    /// Recompute at the point of use so a gap may precede its covering reader.
    pub fn coverage(&self) -> Coverage {
        let a = &self.allowances;
        let changed = self.overlay_given().map_or(Changed::Tree, |o| Changed::Overlay(o, &a.ids));
        decide(&a.gaps, &a.named, changed, &a.covered)
    }

    pub(crate) fn map_gaps(&self) -> impl Iterator<Item = Digest> + '_ {
        self.allowances.gaps.rows.values().map(|r| r.observer)
    }

    pub fn unparsed_count(&self) -> u64 {
        self.allowances.gaps.rows.len() as u64
    }
}
