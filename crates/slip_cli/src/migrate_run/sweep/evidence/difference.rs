//! WP-544. Observe each actual comparison before the scheduler consumes the
//! trial. Neither the reader classification nor a suspect is a vote.
use super::*;
use crate::verify_diagnostics::{Evidence, inputs::Readers};
use slip_verify::run::Report;

type Paths = BTreeSet<Vec<u8>>;

#[derive(Default)]
struct Frame {
    records: Arc<Readers>,
    rejected: BTreeSet<Digest>,
    rows: blame::Rows,
    // Omission from an overlay means original bytes. Retain both sides of
    // the difference so an undo, including a complete file reset, counts.
    files: BTreeMap<Vec<u8>, Digest>,
    subjects: BTreeMap<Vec<u8>, BTreeSet<Digest>>,
}

impl Frame {
    fn new(overlay: &Overlay, set: &EditSet, records: Arc<Readers>) -> Self {
        let files = overlay
            .files
            .iter()
            .filter(|f| f.pre != f.post)
            .map(|f| (f.path.clone(), f.post.content))
            .collect();
        let mut out = Self { records, files, ..Self::default() };
        for (file, subjects) in set
            .edits
            .iter()
            .map(|e| (e.file, &e.subjects))
            .chain(set.insertions.edits.iter().map(|e| (e.file, &e.subjects)))
        {
            let path = &set.files[file as usize].path;
            out.subjects.entry(path.clone()).or_default().extend(subjects);
        }
        out
    }

    fn changed(&self, other: &Self) -> Paths {
        self.files
            .keys()
            .chain(other.files.keys())
            .filter(|f| self.files.get(*f) != other.files.get(*f))
            .cloned()
            .collect()
    }

    fn rejected(&self, id: &Digest, verdict: &publication::Verdict) -> bool {
        !self.records.records.get(id).is_some_and(|r| r.verdict)
            || verdict.rejected.contains_key(id)
            || verdict.missing.contains(id)
            || verdict.no_pre_image.contains(id)
    }

    fn change(&self, id: &Digest, control: Option<&Self>) -> &'static str {
        let Some(before) = control else { return "same" };
        match (before.rejected.contains(id), self.rejected.contains(id)) {
            (false, true) => "regressed",
            (true, false) => "improved",
            (true, true) if !self.rows.same(id, &before.rows) => "changed",
            _ => "same",
        }
    }
}

// A path table keeps a large transitive include tree from being repeated
// for each reader. All joins use raw bytes, including non-UTF-8 names.
fn path_value(path: &[u8]) -> Value {
    std::str::from_utf8(path).map_or_else(
        |_| Value::Array(path.iter().map(|&x| json_u64(x.into())).collect()),
        |s| Value::Str(s.into()),
    )
}

struct Trial {
    undo: bool,
    element: Option<usize>,
    kind: &'static str,
    site: Option<Site>,
    files: Paths,
}

impl Trial {
    fn ledger(
        e: &Element,
        slots: &BTreeSet<Site>,
        undo: bool,
        changed: &Paths,
        current: &Frame,
        before: &Frame,
    ) -> Self {
        let mut files = Paths::new();
        if e.kind == "withdrawal" {
            // The withdrawal recheck has exactly one trial. Its dependent
            // resets can extend beyond the initially selected files.
            files.clone_from(changed);
        } else if e.is_pin() {
            for path in changed {
                if [before, current].iter().any(|frame| {
                    frame.subjects.get(path).is_some_and(|keys| !keys.is_disjoint(&e.keys))
                }) {
                    files.insert(path.clone());
                }
            }
        } else {
            for at in slots {
                if let Some(path) = changed.get(coordinates(at).0) {
                    files.insert(path.clone());
                }
            }
        }
        let site = e.change.clone().or_else(|| slots.first().cloned());
        Self { element: Some(e.id), kind: e.kind, site, files, undo }
    }
}

#[derive(Default)]
pub(in super::super) struct History {
    // A saved isolation control can outlive the preceding failed probe.
    frames: BTreeMap<u64, Frame>,
    pub(in super::super) latest: Option<Value>,
}

impl Projection {
    pub(in super::super) fn differences(
        &mut self,
        readers: &[slip_model::Observer],
        verdict: &publication::Verdict,
        overlay: &Overlay,
        set: &EditSet,
        report: &Report,
        evidence: &Evidence,
    ) {
        let Some(records) = &evidence.inputs else { return };
        let ledger = &self.trace.ledger;
        let baseline =
            self.trace.isolation.as_ref().and_then(|q| q.control()).or(ledger.previous.as_ref());
        let control = baseline.map(|b| b.verify_round);
        let before = control.and_then(|r| self.trace.differences.frames.get(&r));
        let mut frame = Frame::new(overlay, set, Arc::clone(records));
        let ids: BTreeSet<_> = readers.iter().map(|o| o.id).collect();
        for id in &ids {
            if frame.rejected(id, verdict) {
                frame.rejected.insert(*id);
                if let Some(unit) = evidence.diagnosed.get(id) {
                    for d in &unit.diagnostics {
                        frame.rows.diagnostic(*id, d, overlay);
                    }
                }
                for finding in report.ladder_findings(id) {
                    frame.rows.finding(*id, finding, overlay);
                }
            }
        }
        let mut trials = Vec::new();
        if let Some((round, old)) = control.zip(before) {
            let changed = frame.changed(old);
            let audit = &ledger.audit;
            for &id in &audit.pending {
                let element = &audit.elements[id];
                let mut slots = element.slots(&self.trials);
                if element.kind == "spelling_step"
                    && let Origin::Site(SiteId::Range(r)) = &element.origin
                {
                    slots.insert(Site::Range(r.clone()));
                }
                trials.push(Trial::ledger(element, &slots, false, &changed, &frame, old));
            }
            if let Some(queue) = &self.trace.isolation {
                for (element, slots) in queue.undone(audit, round) {
                    trials.push(Trial::ledger(element, slots, true, &changed, &frame, old));
                }
            }
            for at in audit.stepping.keys() {
                trials.push(Trial {
                    undo: false,
                    element: None,
                    kind: "spelling_step",
                    site: Some(at.clone()),
                    files: changed.get(coordinates(at).0).cloned().into_iter().collect(),
                });
            }
        }
        let latest = document(&ids, &frame, control.zip(before), &trials);
        let history = &mut self.trace.differences;
        history.latest = Some(latest);
        // A later comparison needs only the rows and writes of its
        // control. Drop the file dictionary once it has been reported.
        frame.records = Arc::default();
        history.frames.retain(|&round, _| Some(round) == control);
        history.frames.insert(verdict.verify_round, frame);
    }
}

fn document(
    ids: &BTreeSet<Digest>,
    frame: &Frame,
    control: Option<(u64, &Frame)>,
    trials: &[Trial],
) -> Value {
    let records = &frame.records;
    let mut paths = vec![Value::Null; records.paths.len()];
    for (path, &i) in &records.paths {
        paths[i] = path_value(path);
    }
    let mut extra = BTreeMap::new();
    let mut by_file: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    let elements = trials
        .iter()
        .enumerate()
        .map(|(index, trial)| {
            let files = trial
                .files
                .iter()
                .map(|path| {
                    let id = records.paths.get(path).copied().unwrap_or_else(|| {
                        *extra.entry(path).or_insert_with(|| {
                            paths.push(path_value(path));
                            paths.len() - 1
                        })
                    });
                    by_file.entry(id).or_default().insert(index);
                    json_u64(id as u64)
                })
                .collect();
            json_obj(vec![
                ("trial", json_u64(index as u64)),
                ("element", trial.element.map_or(Value::Null, |i| json_u64(i as u64))),
                ("kind", Value::Str(trial.kind.into())),
                ("undo", Value::Bool(trial.undo)),
                ("site", trial.site.as_ref().map_or(Value::Null, blame::location)),
                ("files", Value::Array(files)),
            ])
        })
        .collect();
    let mut empty = 0;
    let mut single = 0;
    let mut largest = 0;
    let mut regressions = 0;
    let indexes =
        |paths: &[usize]| Value::Array(paths.iter().map(|&i| json_u64(i as u64)).collect());
    let readers = ids
        .iter()
        .map(|id| {
            let data = records.records.get(id);
            let inputs = data.and_then(|r| r.inputs.as_deref());
            let missed = data.and_then(|r| r.missed.as_deref());
            let change = frame.change(id, control.map(|c| c.1));
            let mut fields = vec![
                ("reader", Value::Str(id.to_string())),
                ("accepted", Value::Bool(!frame.rejected.contains(id))),
                ("has_verdict", Value::Bool(data.is_some_and(|r| r.verdict))),
                ("inputs", inputs.map_or(Value::Null, indexes)),
                ("missed", missed.map_or(Value::Null, indexes)),
                ("change", Value::Str(change.into())),
            ];
            if change == "regressed" {
                let suspects: BTreeSet<_> = inputs
                    .into_iter()
                    .flatten()
                    .filter_map(|i| by_file.get(i))
                    .flatten()
                    .copied()
                    .collect();
                regressions += 1;
                if suspects.is_empty() {
                    empty += 1;
                    fields.push(("error", Value::Str("regression_without_difference".into())));
                }
                single += u64::from(suspects.len() == 1);
                largest = largest.max(suspects.len());
                fields.push(("suspects", birth::ids(&suspects)));
            }
            json_obj(fields)
        })
        .collect();
    json_obj(vec![
        ("control_round", control.map_or(Value::Null, |(round, _)| json_u64(round))),
        ("paths", Value::Array(paths)),
        ("readers", Value::Array(readers)),
        ("trials", Value::Array(elements)),
        ("regressions", json_u64(regressions)),
        ("regression_without_difference", json_u64(empty)),
        ("single_suspect", json_u64(single)),
        ("largest_suspect_set", json_u64(largest as u64)),
        // Every OverlayFile has a pre-image. The worker uses Overlay::replace,
        // which cannot create a file, including for a zero-length pre-image.
        ("created_files", Value::Array(Vec::new())),
    ])
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod zz_review_382r3;
