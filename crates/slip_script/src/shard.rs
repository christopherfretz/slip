//! A run of a programmable transform as the `edits` section of a map shard
//! (`spec/edits.md` §4.8, §4.6; `spec/api.md` §7.6). Work package WP-092.
//!
//! The encoding is the specification's, row by row; this module adds none
//! of its own. A run output is canonical (`RunOutput::canonical`), so the
//! section it gives is in §4.7's form already: [`Edits::normalise`] is
//! called and must change nothing.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::edits::{
    Changed, Claim, Edits, Failure, FailureKind, HostRefusal, Piece, Place, Reason, Report, SCHEME,
    Severity, SourcePlace, Stance,
};
use slip_model::transform::Script;
use slip_model::{Counter, Digest, FileRef};

use crate::driver::{self, RunStats};
use crate::output::{self, RunOutput};
use crate::subject::File;
use crate::wire;

/// `spec/edits.md` §4.8: a completed run's output as the `edits` section
/// of the request `request`, and the counters it adds to the shard: the
/// run's (`api.*`, `spec/api.md` §7.6 rule 6), `api.runs` 1 and
/// `api.runs.failed` 0 (`docs/wp/WP-093.md` rule 1), and the `edits.*`
/// counters of §6.3, sorted by name.
///
/// # Errors
///
/// `out.transform` is not `script.id` (§3: the worker compiled another
/// transform than the request names), or the section is not canonical (a
/// defect of the host).
pub fn encode(
    request: Digest,
    script: &Script,
    out: &RunOutput,
) -> Result<(Edits, Vec<Counter>), String> {
    if out.transform != script.id {
        return Err(format!(
            "the run is of the transform {}, and the request names {}",
            out.transform, script.id
        ));
    }
    let mut files = Files::default();
    for e in &out.edits {
        files.add(&e.place.file);
        for p in &e.pieces {
            if let output::Piece::Copy(place) = p {
                files.add(&place.file);
            }
        }
    }
    for r in &out.reports {
        if let Some(place) = &r.place {
            files.add(&place.file);
        }
    }
    for c in &out.changed {
        files.add(&c.place.file);
    }
    let index = files.index();
    let place = |p: &output::Place| Place {
        file: index[&*p.file],
        lo: u64::from(p.lo),
        hi: u64::from(p.hi),
    };
    let claims = out
        .edits
        .iter()
        .map(|e| Claim {
            file: index[&*e.place.file],
            lo: u64::from(e.place.lo),
            hi: u64::from(e.place.hi),
            stance: Stance::Replace,
            pieces: e.pieces.iter().map(|p| piece(p, &place)).collect(),
            subjects: Vec::new(),
            reason: Reason::None,
            tiers: u64::from(e.tiers.bits()),
            macro_site: None,
            votes: 1,
            notes: e.notes.clone(),
        })
        .collect();
    let groups =
        out.groups.iter().map(|g| g.iter().map(|&i| i as u64).collect::<Vec<u64>>()).collect();
    let reports = out
        .reports
        .iter()
        .map(|r| Report {
            place: r.place.as_ref().map(place),
            severity: severity(r.severity),
            message: r.message.clone(),
            attached: r.attached,
        })
        .collect();
    let changed = out
        .changed
        .iter()
        .map(|c| Changed { key: c.key, place: place(&c.place), reason: c.reason.clone() })
        .collect();
    let section = Edits {
        scheme: SCHEME,
        transform: request,
        failure: None,
        files: files.sorted(),
        subjects: Vec::new(),
        links: Vec::new(),
        claims,
        groups,
        reports,
        changed,
        renamed: out.renamed.clone(),
        instances: Vec::new(),
        insertions: Vec::new(),
        insert_groups: Vec::new(),
        free_in: None,
    };
    let section = canonical(section)?;
    let mut counters = out.counters.clone();
    counters.extend(runs(false));
    counters.extend(section.section_counters());
    counters.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((section, counters))
}

/// `spec/edits.md` §4.6: the record of a failed run as the section of the
/// request `request`, with no claims and `files` at most the file of the
/// refusal's subject place; and the counters it adds to the shard: the
/// run's evaluator counters up to the failure (`spec/api.md` §7.6,
/// `RunFailure.counters`), `api.runs` 1, `api.runs.failed` 1, and the
/// `edits.*` counters of §6.3, sorted by name.
///
/// `failure.place` is §4.6's `place` (the transform's source), never the
/// refusal's: the refusal's place is the subject's, and `file_ref` names
/// the subject's file it is in.
///
/// # Errors
///
/// The section is not canonical (a defect of the host).
pub fn encode_failure(
    request: Digest,
    failure: &driver::Failure,
    stats: &RunStats,
    file_ref: &dyn Fn(File) -> FileRef,
) -> Result<(Edits, Vec<Counter>), String> {
    let mut files = Vec::new();
    let refusal = failure.refusal.as_ref().map(|r| {
        let subject = r.place.map(|range| {
            files.push(file_ref(range.file));
            Place { file: 0, lo: u64::from(range.lo), hi: u64::from(range.hi) }
        });
        HostRefusal {
            function: wire::operation(r.op)
                .map_or_else(|| format!("op {}", r.op), |o| o.name.to_owned()),
            errc: driver::status_name(r.errc),
            message: r.message.clone(),
            subject,
        }
    });
    let section = Edits {
        scheme: SCHEME,
        transform: request,
        failure: Some(Failure {
            kind: failure_kind(failure.kind),
            message: failure.message.clone(),
            place: failure.place.as_ref().map(|p| SourcePlace {
                file: p.file.clone(),
                line: u64::from(p.line),
                column: u64::from(p.column),
            }),
            rendered: failure.rendered.clone(),
            refusal,
        }),
        files,
        subjects: Vec::new(),
        links: Vec::new(),
        claims: Vec::new(),
        groups: Vec::new(),
        reports: Vec::new(),
        changed: Vec::new(),
        renamed: Vec::new(),
        instances: Vec::new(),
        insertions: Vec::new(),
        insert_groups: Vec::new(),
        free_in: None,
    };
    let section = canonical(section)?;
    let mut counters: Vec<Counter> = [
        ("api.host_calls", stats.host_calls),
        ("api.peak_bytes", stats.peak_bytes),
        ("api.steps", stats.steps),
    ]
    .into_iter()
    .map(|(name, value)| Counter { name: name.to_owned(), value })
    .collect();
    counters.extend(runs(true));
    counters.extend(section.section_counters());
    counters.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((section, counters))
}

/// `api.runs` and `api.runs.failed` of one run (`docs/wp/WP-093.md` rule 1).
fn runs(failed: bool) -> [Counter; 2] {
    [
        Counter { name: "api.runs".to_owned(), value: 1 },
        Counter { name: "api.runs.failed".to_owned(), value: u64::from(failed) },
    ]
}

/// The section as [`Edits::normalise`] leaves it, which must be as given.
fn canonical(section: Edits) -> Result<Edits, String> {
    let mut normal = section.clone();
    normal.normalise();
    if normal != section {
        return Err("internal error: the run's edits section is not canonical \
                    (spec/edits.md §4.7)"
            .to_owned());
    }
    Ok(section)
}

/// The files a section names, by `FileRef`'s order (path first): a run
/// output's places are ordered by the same, so the claims keep their order.
#[derive(Default)]
struct Files<'a> {
    seen: BTreeSet<&'a FileRef>,
}

impl<'a> Files<'a> {
    fn add(&mut self, f: &'a FileRef) {
        self.seen.insert(f);
    }

    /// Each file's index in [`Files::sorted`].
    fn index(&self) -> BTreeMap<&'a FileRef, u64> {
        self.seen.iter().enumerate().map(|(i, f)| (*f, i as u64)).collect()
    }

    fn sorted(&self) -> Vec<FileRef> {
        self.seen.iter().map(|f| (*f).clone()).collect()
    }
}

fn piece(p: &output::Piece, place: &dyn Fn(&output::Place) -> Place) -> Piece {
    match p {
        output::Piece::Literal(bytes) => Piece::Literal(bytes.clone()),
        output::Piece::Copy(from) => Piece::Copy(place(from)),
        output::Piece::Spelled { key, text } => Piece::Spelled { key: *key, text: text.clone() },
        output::Piece::Identifier { text, key } => {
            Piece::Identifier { text: text.clone(), key: *key }
        }
    }
}

fn severity(s: output::Severity) -> Severity {
    match s {
        output::Severity::Note => Severity::Note,
        output::Severity::Review => Severity::Review,
        output::Severity::Error => Severity::Error,
    }
}

fn failure_kind(k: driver::FailureKind) -> FailureKind {
    match k {
        driver::FailureKind::Uncaught => FailureKind::Uncaught,
        driver::FailureKind::NotConstant => FailureKind::NotConstant,
        driver::FailureKind::StepBudget => FailureKind::StepBudget,
        driver::FailureKind::MemoryBudget => FailureKind::MemoryBudget,
        driver::FailureKind::DepthLimit => FailureKind::DepthLimit,
        driver::FailureKind::HostFailure => FailureKind::HostFailure,
    }
}
