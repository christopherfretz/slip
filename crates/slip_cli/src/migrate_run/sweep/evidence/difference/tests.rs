use super::*;
use crate::verify_diagnostics::{Diagnostic, inputs::Reading};

const A: Digest = Digest([1; 32]);
const B: Digest = Digest([2; 32]);
const C: Digest = Digest([3; 32]);
const D: Digest = Digest([4; 32]);

fn frame(inputs: &[usize]) -> Frame {
    let paths = [b"/main".to_vec(), b"/header".to_vec(), b"/other".to_vec()]
        .into_iter()
        .enumerate()
        .map(|(i, p)| (p, i))
        .collect();
    let records = [A, B, C, D]
        .into_iter()
        .map(|id| {
            (id, Reading { inputs: Some(inputs.to_vec()), missed: Some(vec![]), verdict: true })
        })
        .collect();
    Frame { records: Arc::new(Readers { paths, records }), ..Frame::default() }
}

fn trial(id: usize) -> Trial {
    Trial {
        undo: false,
        element: Some(id),
        kind: "old_spelling_alias",
        site: None,
        files: BTreeSet::from([b"/header".to_vec()]),
    }
}

fn rows<'a>(v: &'a Value, name: &str) -> &'a [Value] {
    v.get(name).unwrap().as_array().unwrap()
}

#[test]
fn wp544_four_states_preserve_repeated_rows_and_report_overlapping_suspects() {
    let overlay = Overlay {
        edits: A,
        files: vec![],
        spellings: vec![],
        spelling_roles: vec![],
        heads: vec![],
        residue: vec![],
    };
    let d = Diagnostic { message: "unknown name".into(), sites: vec![] };
    let mut before = frame(&[0, 1]);
    before.rejected.extend([B, C, D]);
    let mut after = frame(&[0, 1]);
    after.rejected.extend([A, C, D]);
    for id in [C, D] {
        before.rows.diagnostic(id, &d, &overlay);
        after.rows.diagnostic(id, &d, &overlay);
    }
    after.rows.diagnostic(C, &d, &overlay);
    let doc =
        document(&BTreeSet::from([A, B, C, D]), &after, Some((3, &before)), &[trial(9), trial(10)]);
    assert_eq!(doc.get("control_round"), Some(&Value::Int(3)));
    assert_eq!(doc.get("regressions"), Some(&Value::Int(1)));
    assert_eq!(doc.get("single_suspect"), Some(&Value::Int(0)));
    assert_eq!(doc.get("largest_suspect_set"), Some(&Value::Int(2)));
    let readers = rows(&doc, "readers");
    let changes: Vec<_> =
        readers.iter().map(|r| r.get("change").unwrap().as_str().unwrap()).collect();
    assert_eq!(changes, ["regressed", "improved", "changed", "same"]);
    assert_eq!(rows(&readers[0], "suspects"), [Value::Int(0), Value::Int(1)]);
    assert!(readers[1..].iter().all(|r| r.get("suspects").is_none()));
}

#[test]
fn wp544_only_the_judged_image_reads_the_written_header() {
    let before = frame(&[0]);
    let mut after = frame(&[0, 1]);
    after.rejected.insert(A);
    let doc = document(&BTreeSet::from([A]), &after, Some((1, &before)), &[trial(4)]);
    assert_eq!(doc.get("regressions"), Some(&Value::Int(1)));
    assert_eq!(doc.get("regression_without_difference"), Some(&Value::Int(0)));
    assert_eq!(doc.get("single_suspect"), Some(&Value::Int(1)));
    assert_eq!(doc.get("largest_suspect_set"), Some(&Value::Int(1)));
    let r = &rows(&doc, "readers")[0];
    assert_eq!(rows(r, "inputs"), [Value::Int(0), Value::Int(1)]);
    assert_eq!(rows(r, "suspects"), [Value::Int(0)]);
}

#[test]
fn wp544_regression_without_difference_even_if_the_control_read_the_write() {
    let before = frame(&[0, 1]);
    let mut after = frame(&[0, 2]);
    after.rejected.insert(A);
    let doc = document(&BTreeSet::from([A]), &after, Some((1, &before)), &[trial(4)]);
    assert_eq!(doc.get("regressions"), Some(&Value::Int(1)));
    assert_eq!(doc.get("regression_without_difference"), Some(&Value::Int(1)));
    assert_eq!(doc.get("single_suspect"), Some(&Value::Int(0)));
    assert_eq!(doc.get("largest_suspect_set"), Some(&Value::Int(0)));
    let r = &rows(&doc, "readers")[0];
    assert_eq!(r.get("error").unwrap().as_str(), Some("regression_without_difference"));
    assert!(rows(r, "suspects").is_empty());
}

#[test]
fn wp544_no_verdict_is_rejected_even_without_a_finding() {
    let mut after = frame(&[0]);
    let verdict = publication::Verdict::default();
    assert!(!after.rejected(&A, &verdict));
    Arc::get_mut(&mut after.records).unwrap().records.get_mut(&A).unwrap().verdict = false;
    assert!(after.rejected(&A, &verdict));
    assert!(after.rejected(&Digest([5; 32]), &verdict));
}

fn pin(id: usize, key: Digest) -> Element {
    Element {
        retained: None,
        unavailable: None,
        birth: BTreeSet::new(),
        requesters: BTreeMap::new(),
        change: None,
        id,
        round: 1,
        origin: Origin::Reader(A),
        source: Value::Null,
        evidence_round: 1,
        kind: "pin",
        keys: BTreeSet::from([key]),
        edges: BTreeMap::new(),
        signals: blame::Signals::default(),
        skipped: Value::Array(vec![]),
        text: Value::Null,
        generation: 0,
        cause: None,
        state: "trial",
        harmed: BTreeSet::new(),
        grew: false,
        progress: false,
        deferred: false,
        reapplied: 0,
        isolation: None,
    }
}

#[test]
fn wp544_pin_trial_lists_only_files_with_its_keys() {
    let files = [b"/main".to_vec(), b"/header".to_vec()];
    let changed = Paths::from(files.clone());
    let pins = [pin(5, B), pin(6, C)];
    for input in [0, 1] {
        let before = frame(&[input]);
        let mut after = frame(&[input]);
        after.rejected.insert(A);
        after.subjects.insert(files[0].clone(), BTreeSet::from([B]));
        after.subjects.insert(files[1].clone(), BTreeSet::from([C]));
        let trials = pins.each_ref().map(|e| {
            assert!(e.is_pin());
            Trial::ledger(e, &BTreeSet::new(), false, &changed, &after, &before)
        });
        for (trial, file) in trials.iter().zip(&files) {
            assert_eq!(trial.files, Paths::from([file.clone()]));
        }

        // The other pin alone cannot explain this reader's regression.
        let report =
            |batch: &[Trial]| document(&BTreeSet::from([A]), &after, Some((1, &before)), batch);
        let other = report(std::slice::from_ref(&trials[1 - input]));
        assert_eq!(other.get("regressions"), Some(&Value::Int(1)));
        assert_eq!(other.get("regression_without_difference"), Some(&Value::Int(1)));
        assert_eq!(other.get("single_suspect"), Some(&Value::Int(0)));
        assert_eq!(other.get("largest_suspect_set"), Some(&Value::Int(0)));
        assert!(rows(&rows(&other, "readers")[0], "suspects").is_empty());

        // With both pins in the batch, only the one writing this input qualifies.
        let both = report(&trials);
        assert_eq!(both.get("regressions"), Some(&Value::Int(1)));
        assert_eq!(both.get("regression_without_difference"), Some(&Value::Int(0)));
        assert_eq!(both.get("single_suspect"), Some(&Value::Int(1)));
        assert_eq!(both.get("largest_suspect_set"), Some(&Value::Int(1)));
        assert_eq!(rows(&rows(&both, "readers")[0], "suspects"), [json_u64(input as u64)]);
    }
}
