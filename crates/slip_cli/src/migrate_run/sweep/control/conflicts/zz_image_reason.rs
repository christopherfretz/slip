//! Review probe: a closed world must keep a reason against the image whose entity only a
//! left-out item names.
use super::*;

#[test]
fn zz_a_left_out_item_does_not_hide_a_reason_of_the_image() {
    const K: u8 = 2;
    let run = |closed: bool, with_equal: bool, key: u8| {
        let mut other = open_finding(FindingKind::Indeterminate, 9, 5);
        other.post = Some(Digest([5; 32]));
        let mut findings = vec![other];
        if with_equal {
            let mut equal = open_finding(FindingKind::Indeterminate, K, 3);
            let at = equal.location.as_mut().unwrap();
            at.pre.what = "w".into();
            at.post.what = "w".into();
            findings.insert(0, equal);
        }
        let rows = judged_rows(&findings);
        let (_, shard) = mismatching_reader(READER, findings);
        let p = projection();
        let mut m = Measured { rows, ..measured(&p, &[], &[]) };
        m.verdict.verify_round = 1;
        m.verdict.unaccepted.insert(READER);
        m.verdict.issues.push(Issue {
            cause: "ownership",
            source: Source::Missing,
            evidence: Value::Null,
            entity: Some(Digest([key; 32])),
        });
        let overlay = no_edits();
        let none = BTreeSet::new();
        with_basis("zz-left-out", |basis| {
            let bytes = shard.to_bytes();
            basis.store.publish_shard(&basis.plan_id, Phase::Verify, 1, &READER, &bytes).unwrap();
            let mut plan = basis.plan.clone();
            plan.closed_world = closed;
            let basis = Basis { plan: &plan, ..*basis };
            let judged = Judged {
                m: &m,
                refused: BTreeSet::from([READER]),
                image: (&overlay, &none),
                proposed: &none,
                plan: &fold_with_movers(&[]),
                owned: &none,
                decided: Decided::default(),
                equal_by: &|_| None,
                table: &Physical::default(),
                p: &p,
                basis: &basis,
                root: Root::default(),
                tried: &Tried::new(),
                accepted: false,
            };
            let causes = judged.causes(&[]).unwrap();
            let (list, ..) = judged.list(&causes, &BTreeSet::new()).unwrap();
            let items = list.get("items").and_then(Value::as_array).unwrap();
            let s = |i: &Value, k: &str| i.get(k).and_then(Value::as_str).unwrap_or("?").to_owned();
            items.iter().map(|i| s(i, "kind")).collect::<Vec<_>>()
        })
    };
    let owned = |of: &[&str]| of.iter().map(|k| (*k).to_owned()).collect::<Vec<_>>();
    // Controls: the reason is an item when nothing else names the entity.
    assert_eq!(run(true, false, K), owned(&["Indeterminate", "ownership"]));
    assert_eq!(run(true, true, 77), owned(&["Indeterminate", "ownership"]));
    // The equal row names the entity and is left out: the reason has to be listed then.
    assert_eq!(run(true, true, K), owned(&["Indeterminate", "ownership"]));
}
