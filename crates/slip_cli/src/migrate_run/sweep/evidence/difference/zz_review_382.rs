// Review probe (WP-544 r1): an empty suspect set is not a single suspect.
use super::*;
use crate::verify_diagnostics::inputs::Reading;

const A: Digest = Digest([1; 32]);

fn frame(inputs: &[usize]) -> Frame {
    let paths = [b"/main".to_vec(), b"/header".to_vec(), b"/other".to_vec()]
        .into_iter()
        .enumerate()
        .map(|(i, p)| (p, i))
        .collect();
    let records = std::iter::once((
        A,
        Reading { inputs: Some(inputs.to_vec()), missed: Some(vec![]), verdict: true },
    ))
    .collect();
    Frame { records: Arc::new(Readers { paths, records }), ..Frame::default() }
}

#[test]
fn zz_review_382_empty_suspect_set_is_not_counted_as_single() {
    let before = frame(&[0]);
    let mut after = frame(&[0, 2]);
    after.rejected.insert(A);
    let trial = Trial {
        undo: false,
        element: Some(4),
        kind: "old_spelling_alias",
        site: None,
        files: BTreeSet::from([b"/header".to_vec()]),
    };
    let doc = document(&BTreeSet::from([A]), &after, Some((1, &before)), &[trial]);
    assert_eq!(doc.get("regressions"), Some(&Value::Int(1)));
    assert_eq!(doc.get("regression_without_difference"), Some(&Value::Int(1)));
    assert_eq!(doc.get("single_suspect"), Some(&Value::Int(0)));
    assert_eq!(doc.get("largest_suspect_set"), Some(&Value::Int(0)));
}
