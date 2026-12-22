//! Review probe: a pin trial's written files are the changed files whose
//! edits carry the pin's own keys, not every changed file with any subject.
use super::*;
use crate::verify_diagnostics::inputs::Reading;

const READER: Digest = Digest([1; 32]);
const OWN: Digest = Digest([7; 32]);
const OTHER_KEY: Digest = Digest([8; 32]);

fn pin(keys: &[Digest]) -> Element {
    Element {
        retained: None,
        unavailable: None,
        birth: BTreeSet::new(),
        requesters: BTreeMap::new(),
        change: None,
        id: 0,
        round: 1,
        origin: Origin::Reader(READER),
        source: Value::Null,
        evidence_round: 1,
        kind: "pin",
        keys: keys.iter().copied().collect(),
        edges: BTreeMap::new(),
        signals: Default::default(),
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

fn frame(rejected: bool) -> Frame {
    let paths = BTreeMap::from([(b"/a".to_vec(), 0), (b"/b".to_vec(), 1)]);
    let reading = Reading { inputs: Some(vec![1]), missed: Some(vec![]), verdict: true };
    let records = BTreeMap::from([(READER, reading)]);
    let mut f = Frame { records: Arc::new(Readers { paths, records }), ..Frame::default() };
    if rejected {
        f.rejected.insert(READER);
    }
    f
}

#[test]
fn zz_review_382r3_pin_trial_lists_only_files_with_its_keys() {
    // Both files changed. /a carries the pin's key, /b another element's key.
    let mut after = frame(true);
    after.subjects.insert(b"/a".to_vec(), BTreeSet::from([OWN]));
    after.subjects.insert(b"/b".to_vec(), BTreeSet::from([OTHER_KEY]));
    let before = frame(false);
    let changed: Paths = [b"/a".to_vec(), b"/b".to_vec()].into();
    let e = pin(&[OWN]);
    assert!(e.is_pin());
    let t = Trial::ledger(&e, &BTreeSet::new(), false, &changed, &after, &before);
    assert_eq!(t.files, Paths::from([b"/a".to_vec()]));
    // The reader opened only /b, so the pin is not its suspect.
    let doc = document(&BTreeSet::from([READER]), &after, Some((1, &before)), &[t]);
    assert_eq!(doc.get("regressions"), Some(&Value::Int(1)));
    assert_eq!(doc.get("regression_without_difference"), Some(&Value::Int(1)));
    assert_eq!(doc.get("single_suspect"), Some(&Value::Int(0)));
}
