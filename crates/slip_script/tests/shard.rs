//! `slip_script::shard`: a run of a programmable transform as the `edits`
//! section of a map shard (`spec/edits.md` §4.8, §4.6), the counters it
//! adds (`docs/wp/WP-093.md` rule 1, §6.3). Work package WP-092, "Tests".

#![forbid(unsafe_code)]

use std::sync::Arc;

use slip_model::edits::{self, FailureKind, Stance};
use slip_model::hash::content_digest;
use slip_model::transform::Script;
use slip_model::{Counter, Digest, FileRef};
use slip_script::driver::{self, RunStats};
use slip_script::host;
use slip_script::output::{Changed, Edit, Piece, Place, Report, RunOutput, Severity, Tiers};
use slip_script::shard::{encode, encode_failure};
use slip_script::subject::{File, Range};
use slip_script::wire;

fn file(path: &str) -> Arc<FileRef> {
    Arc::new(FileRef {
        path: path.as_bytes().to_vec(),
        size: 100,
        content: content_digest(path.as_bytes()),
    })
}

fn at(f: &Arc<FileRef>, lo: u32, hi: u32) -> Place {
    Place { file: Arc::clone(f), lo, hi }
}

fn script() -> Script {
    Script {
        id: content_digest(b"transform"),
        file: b"t.cpp".to_vec(),
        options: Vec::new(),
        steps: 1000,
        bytes: 1000,
        depth: 100,
    }
}

fn request() -> Digest {
    content_digest(b"request")
}

fn value(counters: &[Counter], name: &str) -> Option<u64> {
    counters.iter().find(|c| c.name == name).map(|c| c.value)
}

/// Two files, edits in both, a copy from the other file, a group, a
/// report, a changed entity and a rename: the swap of §10.1 and the
/// rename of §10.2 at once.
fn output() -> RunOutput {
    let (a, h) = (file("/s/a.cpp"), file("/s/h.h"));
    let key = content_digest(b"entity");
    let mut out = RunOutput::empty(script().id);
    out.edits = vec![
        Edit {
            place: at(&a, 10, 13),
            pieces: vec![Piece::Spelled { key, text: b"bar".to_vec() }],
            tiers: Tiers::ONE,
            notes: Vec::new(),
        },
        Edit {
            place: at(&a, 14, 15),
            pieces: vec![Piece::Copy(at(&h, 3, 4))],
            tiers: Tiers::ONE,
            notes: vec![b"a note".to_vec()],
        },
        Edit {
            place: at(&h, 3, 4),
            pieces: vec![Piece::Identifier { text: b"new_name".to_vec(), key: Some(key) }],
            tiers: Tiers::ZERO,
            notes: Vec::new(),
        },
    ];
    out.groups = vec![vec![0, 1]];
    out.reports = vec![Report {
        place: Some(at(&h, 0, 2)),
        severity: Severity::Review,
        message: b"look".to_vec(),
        attached: false,
    }];
    out.changed = vec![Changed { key, place: at(&a, 0, 20), reason: b"why".to_vec() }];
    out.counters = vec![
        Counter { name: "api.edits".to_owned(), value: 3 },
        Counter { name: "api.host_calls".to_owned(), value: 7 },
        Counter { name: "api.steps".to_owned(), value: 99 },
    ];
    out
}

/// §4.8: one `replace` claim per edit, the files sorted and indexed, the
/// group, report and changed entry kept; nothing for `normalise` to do.
#[test]
fn s4_8_a_completed_run() {
    let out = output();
    let (section, counters) = encode(request(), &script(), &out).unwrap();
    assert_eq!(section.transform, request());
    assert!(section.failure.is_none());
    let paths: Vec<&[u8]> = section.files.iter().map(|f| f.path.as_slice()).collect();
    assert_eq!(paths, [b"/s/a.cpp".as_slice(), b"/s/h.h"]);
    assert_eq!(section.claims.len(), 3);
    for c in &section.claims {
        assert_eq!(c.stance, Stance::Replace);
        assert!(c.subjects.is_empty() && c.macro_site.is_none());
        assert_eq!(c.votes, 1);
    }
    assert_eq!((section.claims[0].file, section.claims[0].tiers), (0, 0b10));
    assert_eq!(
        section.claims[1].pieces,
        [edits::Piece::Copy(edits::Place { file: 1, lo: 3, hi: 4 })]
    );
    assert_eq!(section.claims[1].notes, [b"a note".to_vec()]);
    // §7.2 rule 6: the identifier's key goes into the claim.
    assert!(matches!(
        &section.claims[2].pieces[..],
        [edits::Piece::Identifier { key: Some(_), .. }]
    ));
    assert_eq!(section.groups, [vec![0, 1]]);
    assert_eq!(section.reports.len(), 1);
    assert_eq!(section.changed.len(), 1);
    let mut normal = section.clone();
    normal.normalise();
    assert_eq!(normal, section);
    // WP-093 rule 1 and §6.3: the run's counters, one run, none failed.
    assert_eq!(value(&counters, "api.runs"), Some(1));
    assert_eq!(value(&counters, "api.runs.failed"), Some(0));
    assert_eq!(value(&counters, "api.host_calls"), Some(7));
    assert_eq!(value(&counters, "api.edits"), Some(3));
    assert_eq!(value(&counters, "edits.claims"), Some(3));
    assert_eq!(value(&counters, "edits.claims.replace"), Some(3));
    assert_eq!(value(&counters, "edits.files"), Some(2));
    assert_eq!(value(&counters, "edits.groups"), Some(1));
    assert!(counters.windows(2).all(|w| w[0].name < w[1].name), "{counters:?}");
}

/// §3: a run of another transform than the request names is not encoded.
#[test]
fn s3_a_run_of_another_transform() {
    let mut out = output();
    out.transform = content_digest(b"another");
    assert!(encode(request(), &script(), &out).unwrap_err().contains("the request names"));
}

/// §4.8: a run with no edit is a section with no claim and no file.
#[test]
fn s4_8_a_run_that_edits_nothing() {
    let out = RunOutput::empty(script().id);
    let (section, counters) = encode(request(), &script(), &out).unwrap();
    assert!(section.claims.is_empty() && section.files.is_empty());
    assert_eq!(value(&counters, "api.runs"), Some(1));
    assert_eq!(value(&counters, "edits.claims"), Some(0));
}

/// §4.6: a failed run is its record, no claims, and the file of the
/// refusal's subject place alone; `api.runs.failed` is 1.
#[test]
fn s4_6_a_failed_run() {
    let failure = driver::Failure {
        kind: driver::FailureKind::Uncaught,
        message: "not editable".to_owned(),
        place: Some(driver::SourcePlace { file: b"t.cpp".to_vec(), line: 3, column: 5 }),
        rendered: "t.cpp:3:5: error: not editable".to_owned(),
        refusal: Some(host::Failure {
            ordinal: 1,
            op: wire::OP_REPLACE,
            errc: wire::Errc::NotEditable.status(),
            message: "the range is in a file that is not owned".to_owned(),
            place: Some(Range { file: File(4), lo: 2, hi: 9 }),
        }),
    };
    let stats = RunStats { steps: 12, host_calls: 3, peak_bytes: 64, wall_ns: 1 };
    let h = file("/s/h.h");
    let file_ref = |f: File| {
        assert_eq!(f, File(4));
        (*h).clone()
    };
    let (section, counters) = encode_failure(request(), &failure, &stats, &file_ref).unwrap();
    let record = section.failure.as_ref().unwrap();
    assert_eq!(record.kind, FailureKind::Uncaught);
    let refusal = record.refusal.as_ref().unwrap();
    assert_eq!(refusal.function, "replace");
    assert_eq!(refusal.errc, "not_editable");
    assert_eq!(refusal.subject, Some(edits::Place { file: 0, lo: 2, hi: 9 }));
    assert_eq!(section.files, [(*h).clone()]);
    assert!(section.claims.is_empty() && section.reports.is_empty());
    assert_eq!(value(&counters, "api.runs"), Some(1));
    assert_eq!(value(&counters, "api.runs.failed"), Some(1));
    assert_eq!(value(&counters, "api.steps"), Some(12));
    assert_eq!(value(&counters, "api.host_calls"), Some(3));
}

/// §4.6: a failure with no refusal (a budget) names no file.
#[test]
fn s4_6_a_budget_names_no_file() {
    let failure = driver::Failure {
        kind: driver::FailureKind::StepBudget,
        message: "the step budget is spent".to_owned(),
        place: None,
        rendered: String::new(),
        refusal: None,
    };
    let stats = RunStats { steps: 1000, host_calls: 0, peak_bytes: 0, wall_ns: 1 };
    let (section, _) =
        encode_failure(request(), &failure, &stats, &|_| unreachable!("no subject place")).unwrap();
    assert!(section.files.is_empty());
    assert_eq!(section.failure.unwrap().kind, FailureKind::StepBudget);
}
