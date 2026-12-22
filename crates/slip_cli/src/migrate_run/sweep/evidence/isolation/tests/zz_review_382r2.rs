//! Review probes (round 2): diagnostic rows through the projection, and a
//! spelling step's files limited to the step's own file.
use super::*;
use crate::verify_diagnostics::{
    self, Diagnostic, UnitEvidence,
    inputs::{Readers, Reading},
};
use slip_model::{Command, FileRef, Language, Observer};

const SECOND: &[u8] = b"/second";

#[allow(clippy::too_many_arguments)]
fn observe(
    p: &mut Projection,
    round: u64,
    post: Digest,
    second_post: Option<Digest>,
    rejected: bool,
    message: Option<&str>,
    inputs: Vec<usize>,
) -> Value {
    let reader = Observer {
        id: THIRD,
        command: Command { directory: b"/".to_vec(), argv: vec![b"clang++".to_vec()], env: vec![] },
        language: Language::Cxx,
        main: FileRef { path: b"/reader".to_vec(), size: 40, content: KEY },
        cost_hint: 0,
        origins: vec![],
    };
    let mut files = vec![OverlayFile {
        path: reader.main.path.clone(),
        pre: Content { size: 40, content: KEY },
        post: Content { size: 40, content: post },
        spans: vec![],
    }];
    if let Some(second) = second_post {
        files.push(OverlayFile {
            path: SECOND.to_vec(),
            pre: Content { size: 40, content: KEY },
            post: Content { size: 40, content: second },
            spans: vec![],
        });
    }
    let overlay = Overlay {
        edits: post,
        files,
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    let reading = Reading { inputs: Some(inputs), missed: Some(vec![]), verdict: true };
    let records = Readers {
        paths: BTreeMap::from([(reader.main.path.clone(), 0), (SECOND.to_vec(), 1)]),
        records: BTreeMap::from([(THIRD, reading)]),
    };
    let mut evidence =
        verify_diagnostics::Evidence { inputs: Some(Arc::new(records)), ..Default::default() };
    if let Some(m) = message {
        let unit = UnitEvidence {
            diagnostics: vec![Diagnostic { message: m.into(), sites: vec![] }],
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
        &publication_tests::report(),
        &evidence,
    );
    p.trace.differences.latest.clone().unwrap()
}

fn rows<'a>(doc: &'a Value, name: &str) -> &'a [Value] {
    doc.get(name).unwrap().as_array().unwrap()
}

// Kills dropping `frame.rows.diagnostic(..)` in Projection::differences:
// a reader rejected in both images by a different Kiln diagnostic is
// `changed`, by the same one `same`.
#[test]
fn zz_review_382r2_diagnostic_alone_distinguishes_changed_and_same() {
    for (message, change) in [("unknown name 'b'", "changed"), ("unknown name 'a'", "same")] {
        let (mut run, _) = pairs(0, false);
        let p = &mut run.p;
        observe(p, 1, KEY, None, true, Some("unknown name 'a'"), vec![0]);
        let doc = observe(p, 2, OTHER, None, true, Some(message), vec![0]);
        assert_eq!(doc.get("control_round"), Some(&Value::Int(1)));
        let [one] = rows(&doc, "readers") else { panic!("{doc:?}") };
        assert_eq!(one.get("change").unwrap().as_str(), Some(change), "{doc:?}");
    }
}

// Kills `files: changed.clone()` for an immediate spelling step: the step
// wrote /reader only, so a reader that opened only /second (changed by
// something else) must not have the step as a suspect.
#[test]
fn zz_review_382r2_step_trial_lists_only_its_own_file() {
    let (mut run, _) = pairs(0, false);
    let p = &mut run.p;
    observe(p, 1, KEY, None, false, None, vec![1]);
    let at = site(b"/reader", 0, 1);
    p.trace.ledger.audit.stepping.insert(at, Rung::Base);
    let doc = observe(p, 2, OTHER, Some(OTHER), true, None, vec![1]);
    let [trial] = rows(&doc, "trials") else { panic!("{doc:?}") };
    assert_eq!(trial.get("kind").unwrap().as_str(), Some("spelling_step"));
    assert_eq!(rows(trial, "files"), [Value::Int(0)], "{doc:?}");
    let [one] = rows(&doc, "readers") else { panic!("{doc:?}") };
    assert_eq!(one.get("change").unwrap().as_str(), Some("regressed"));
    assert!(rows(one, "suspects").is_empty(), "{doc:?}");
    assert_eq!(doc.get("regression_without_difference"), Some(&Value::Int(1)));
}
