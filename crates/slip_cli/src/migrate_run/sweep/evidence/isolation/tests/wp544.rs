//! WP-544, reader inputs and trial writes. Observe each projection before
//! the scheduler consumes it, including after a failed isolation probe.
use super::*;
use crate::verify_diagnostics::{
    self, Diagnostic, UnitEvidence,
    inputs::{Readers, Reading},
};
use slip_model::{Binding, Command, Counter, FileRef, Language, Observer};
use slip_verify::run::{MapShard, Report};

fn observe(p: &mut Projection, round: u64, post: Digest, rejected: bool, report: &Report) -> Value {
    observe_case(p, round, post, rejected, report, ReadingCase::Ordinary)
}

#[derive(Clone, Copy)]
enum ReadingCase<'a> {
    Ordinary,
    Diagnostic(&'a str),
    OnlySecond { post: Option<Digest> },
}

fn observe_case(
    p: &mut Projection,
    round: u64,
    post: Digest,
    rejected: bool,
    report: &Report,
    case: ReadingCase<'_>,
) -> Value {
    let reader = Observer {
        id: THIRD,
        command: Command { directory: b"/".to_vec(), argv: vec![b"clang++".to_vec()], env: vec![] },
        language: Language::Cxx,
        main: FileRef { path: b"/reader".to_vec(), size: 40, content: KEY },
        cost_hint: 0,
        origins: vec![],
    };
    let mut overlay = Overlay {
        edits: post,
        files: vec![OverlayFile {
            path: reader.main.path.clone(),
            pre: Content { size: 40, content: KEY },
            post: Content { size: 40, content: post },
            spans: vec![],
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    let mut paths = BTreeMap::from([(reader.main.path.clone(), 0)]);
    let input = if let ReadingCase::OnlySecond { post } = case {
        let path = b"/second".to_vec();
        if let Some(content) = post {
            overlay.files.push(OverlayFile {
                path: path.clone(),
                pre: Content { size: 40, content: KEY },
                post: Content { size: 40, content },
                spans: vec![],
            });
        }
        paths.insert(path, 1);
        1
    } else {
        0
    };
    let reading = Reading { inputs: Some(vec![input]), missed: Some(vec![]), verdict: true };
    let inputs = Readers { paths, records: BTreeMap::from([(THIRD, reading)]) };
    let mut evidence =
        verify_diagnostics::Evidence { inputs: Some(Arc::new(inputs)), ..Default::default() };
    if let ReadingCase::Diagnostic(message) = case {
        let unit = UnitEvidence {
            diagnostics: vec![Diagnostic { message: message.into(), sites: vec![] }],
            ..UnitEvidence::default()
        };
        evidence.diagnosed.insert(THIRD, unit);
    }
    let mut verdict =
        publication::Verdict { checked: true, verify_round: round, ..Default::default() };
    if rejected {
        verdict.rejected.entry(THIRD).or_default();
    }
    p.differences(
        &[reader],
        &verdict,
        &overlay,
        &crate::migrate_run::original_image(KEY, KEY),
        report,
        &evidence,
    );
    p.trace.differences.latest.clone().unwrap()
}

fn rows<'a>(doc: &'a Value, name: &str) -> &'a [Value] {
    doc.get(name).unwrap().as_array().unwrap()
}

fn reader<'a>(doc: &'a Value, change: &str) -> &'a Value {
    let [one] = rows(doc, "readers") else { panic!("{doc:?}") };
    assert_eq!(one.get("reader"), Some(&Value::Str(THIRD.to_string())));
    assert_eq!(one.get("change").unwrap().as_str(), Some(change));
    one
}

#[test]
fn wp544_failed_probes_share_the_measured_control_and_only_rollback_reports_undo() {
    let (mut run, slots) = pairs(2, false);
    let report = publication_tests::report();
    observe(&mut run.p, 2, OTHER, true, &report);
    assert!(run.judge(&[THIRD]).1);
    assert!(run.writes().is_empty());
    let rollback = observe(&mut run.p, 3, KEY, false, &report);
    assert_eq!(rollback.get("control_round"), Some(&Value::Int(2)));
    reader(&rollback, "improved");
    let undo = rows(&rollback, "trials");
    assert_eq!(undo.len(), 2);
    for (index, row) in undo.iter().enumerate() {
        assert_eq!(row.get("element"), Some(&json_u64(index as u64)));
        assert_eq!(row.get("undo"), Some(&Value::Bool(true)));
        assert_eq!(row.get("site"), Some(&blame::location(&slots[index])));
        assert_eq!(rows(row, "files"), [Value::Int(0)]);
    }
    assert!(run.judge(&[]).1);
    for (i, slot) in slots.iter().enumerate() {
        assert_eq!(run.writes().keys().collect::<Vec<_>>(), [slot]);
        let probe = observe(&mut run.p, 4 + i as u64, Digest([40 + i as u8; 32]), true, &report);
        assert_eq!(probe.get("control_round"), Some(&Value::Int(3)));
        let [trial] = rows(&probe, "trials") else { panic!("{probe:?}") };
        assert_eq!(trial.get("site"), Some(&blame::location(slot)));
        assert_eq!(trial.get("element"), Some(&json_u64(i as u64)));
        assert_eq!(trial.get("undo"), Some(&Value::Bool(false)));
        assert_eq!(rows(trial, "files"), [Value::Int(0)]);
        assert_eq!(rows(reader(&probe, "regressed"), "suspects"), [Value::Int(0)]);
        run.judge(&[THIRD]);
    }
}

#[test]
fn wp544_a_matching_bundle_round_cannot_report_undo_after_a_measured_control() {
    let (mut run, _) = pairs(2, false);
    let report = publication_tests::report();
    observe(&mut run.p, 2, OTHER, true, &report);
    assert!(run.judge(&[THIRD]).1);
    observe(&mut run.p, 3, KEY, false, &report);
    assert!(run.judge(&[]).1);
    // Hold the matching round fixed so the measured-control guard is
    // independent of the round comparison. The second pair is still parked.
    let p = &mut run.p;
    let control = p.trace.isolation.as_ref().unwrap().control().unwrap().verify_round;
    p.trace.ledger.audit.elements[1].isolation.as_mut().unwrap().round = control;
    let probe = observe(p, 4, OTHER, true, &report);
    let [trial] = rows(&probe, "trials") else { panic!("{probe:?}") };
    assert_eq!(trial.get("element"), Some(&Value::Int(0)));
    assert_eq!(trial.get("undo"), Some(&Value::Bool(false)));
    assert_eq!(rows(reader(&probe, "regressed"), "suspects"), [Value::Int(0)]);
}

#[test]
fn wp544_immediate_and_isolated_spelling_steps_report_only_changed_files() {
    let report = publication_tests::report();
    for isolated in [false, true] {
        for changed in [true, false] {
            let (mut run, _) = pairs(0, false);
            let p = &mut run.p;
            observe(p, 1, KEY, false, &report);
            let at = site(b"/reader", 0, 1);
            let audit = &mut p.trace.ledger.audit;
            let element = if isolated {
                let id = audit.propose(
                    1,
                    &Source::Site(at.clone()),
                    "spelling_step",
                    &BTreeSet::new(),
                    &BTreeSet::new(),
                    &Value::Null,
                    &run.table,
                    &p.ladders,
                );
                json_u64(id as u64)
            } else {
                audit.stepping.insert(at.clone(), Rung::Base);
                Value::Null
            };
            let post = if changed { OTHER } else { KEY };
            let doc = observe(p, 2, post, changed, &report);
            let [trial] = rows(&doc, "trials") else { panic!("{doc:?}") };
            assert_eq!(trial.get("kind").unwrap().as_str(), Some("spelling_step"));
            assert_eq!(trial.get("element"), Some(&element));
            assert_eq!(trial.get("site"), Some(&blame::location(&at)));
            assert_eq!(trial.get("undo"), Some(&Value::Bool(false)));
            assert_eq!(doc.get("regression_without_difference"), Some(&Value::Int(0)));
            if changed {
                assert_eq!(rows(trial, "files"), [Value::Int(0)]);
                assert_eq!(rows(reader(&doc, "regressed"), "suspects"), [Value::Int(0)]);
            } else {
                assert!(rows(trial, "files").is_empty());
                assert!(reader(&doc, "same").get("suspects").is_none());
            }
        }
    }
}

// Bind the golden mismatch shard to publication_tests::report. Keep only
// the direct change, varying just its post-image digest across comparisons.
fn finding(post: Digest) -> Report {
    let json = slip_model::json::parse(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../slip_model/tests/golden/shard-verdict.json"
    )))
    .unwrap();
    let mut shard = Shard::from_json(&json).unwrap();
    shard.observer = THIRD;
    shard.binding = Some(Binding { overlay: None, declared: Digest([3; 32]), pre: 0 });
    let v = shard.verdict.as_mut().unwrap();
    v.rules = Digest([4; 32]);
    v.only_post = 0;
    v.used.clear();
    v.total = 1;
    v.findings.truncate(1);
    v.findings[0].post = Some(post);
    let map = MapShard::Read { id: v.pre, status: Status::Ok };
    shard.counters = [
        "verify.findings",
        "verify.findings.added",
        "verify.findings.changed",
        "verify.findings.derived_changed",
        "verify.findings.derived_indeterminate",
        "verify.findings.derived_only_post",
        "verify.findings.derived_only_pre",
        "verify.findings.indeterminate",
        "verify.findings.removed",
    ]
    .into_iter()
    .map(|name| Counter {
        name: name.into(),
        value: u64::from(matches!(name, "verify.findings" | "verify.findings.changed")),
    })
    .collect();
    shard.validate().unwrap();
    let mut report = publication_tests::report();
    report.enable_ladder_findings();
    report.add(&THIRD, b"/reader", Some(&shard), Some(map));
    assert_eq!(report.ladder_findings(&THIRD), shard.verdict.unwrap().findings);
    report
}

#[test]
fn wp544_finding_alone_distinguishes_changed_and_same_rejections() {
    for (post, change) in [(OTHER, "changed"), (KEY, "same")] {
        let (mut run, _) = pairs(0, false);
        let p = &mut run.p;
        observe(p, 1, KEY, true, &finding(KEY));
        let doc = observe(p, 2, OTHER, true, &finding(post));
        assert_eq!(doc.get("control_round"), Some(&Value::Int(1)));
        let rejected = reader(&doc, change);
        assert_eq!(rejected.get("accepted"), Some(&Value::Bool(false)));
        assert!(rejected.get("suspects").is_none());
        assert_eq!(doc.get("regressions"), Some(&Value::Int(0)));
    }
}

#[test]
fn wp544_step_trial_lists_only_its_own_file() {
    let (mut run, _) = pairs(0, false);
    let p = &mut run.p;
    let report = publication_tests::report();
    observe_case(p, 1, KEY, false, &report, ReadingCase::OnlySecond { post: None });
    // Both files change. The immediate step writes /reader, but the
    // regressed reader only opened /second, changed by another write.
    let at = site(b"/reader", 0, 1);
    p.trace.ledger.audit.stepping.insert(at, Rung::Base);
    let doc =
        observe_case(p, 2, OTHER, true, &report, ReadingCase::OnlySecond { post: Some(OTHER) });
    assert_eq!(doc.get("control_round"), Some(&Value::Int(1)));
    assert_eq!(rows(&doc, "paths"), [Value::Str("/reader".into()), Value::Str("/second".into())]);
    let [trial] = rows(&doc, "trials") else { panic!("{doc:?}") };
    assert_eq!(trial.get("kind").unwrap().as_str(), Some("spelling_step"));
    assert_eq!(rows(trial, "files"), [Value::Int(0)], "{doc:?}");
    let one = reader(&doc, "regressed");
    assert_eq!(rows(one, "inputs"), [Value::Int(1)]);
    assert!(rows(one, "suspects").is_empty(), "{doc:?}");
    assert_eq!(doc.get("regression_without_difference"), Some(&Value::Int(1)));
    assert_eq!(doc.get("single_suspect"), Some(&Value::Int(0)));
}

#[test]
fn wp544_diagnostic_alone_distinguishes_changed_and_same_rejections() {
    let report = publication_tests::report();
    for (message, change) in [("unknown name 'b'", "changed"), ("unknown name 'a'", "same")] {
        let (mut run, _) = pairs(0, false);
        let p = &mut run.p;
        observe_case(p, 1, KEY, true, &report, ReadingCase::Diagnostic("unknown name 'a'"));
        let doc = observe_case(p, 2, OTHER, true, &report, ReadingCase::Diagnostic(message));
        assert_eq!(doc.get("control_round"), Some(&Value::Int(1)));
        let rejected = reader(&doc, change);
        assert_eq!(rejected.get("accepted"), Some(&Value::Bool(false)));
        assert!(rejected.get("suspects").is_none());
        assert_eq!(doc.get("regressions"), Some(&Value::Int(0)));
    }
}
