use super::super::super::publication_tests;
use super::super::tests::{
    READER, UNIT, ended, held, measured, projection, read, with_engine_over,
};
use super::*;
use crate::migrate_run::judge::tests::with_basis;
use crate::migrate_run::judge_sites::tests::mismatching_reader;
use crate::migrate_run::second;
use slip_model::outcome_digest::UnitVerdict;
use slip_model::verdict::Site as Mark;

/// The rows of a reader with these findings, by what the ledger knows them. One
/// that is not definite rejects no reader, and only verify does not accept it.
pub(in super::super) fn rows_of(findings: &[Finding]) -> Rows {
    let (report, shard) = mismatching_reader(READER, findings.to_vec());
    let mut judged = gate::Judged::default();
    judged.verdict.checked = true;
    judged.verdict.unaccepted.insert(READER);
    if !report.ladder_findings(&READER).is_empty() {
        judged.verdict.rejected.insert(READER, publication::Rejection::default());
    }
    let overlay = Overlay {
        edits: Digest([1; 32]),
        files: vec![],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    let image = gate::Compared {
        round: 1,
        overlay: &overlay,
        report: &report,
        checked: &publication_tests::checked(),
        evidence: &Evidence { inputs: Some([(READER, BTreeSet::new())].into()), ..Evidence::new() },
        slots: &[],
        sites: &[],
    };
    let mut rows = Rows::default();
    with_basis("wp820-unaccepted", |basis| {
        let (plan, bytes) = (&basis.plan_id, shard.to_bytes());
        basis.store.publish_shard(plan, Phase::Verify, 1, &READER, &bytes).unwrap();
        with_engine_over(basis, &[], projection(), &|_, _| panic!("no image is built"), |engine| {
            let mut answers = engine.answers(&image, &judged, &mut Requests::new(), &mut rows);
            engine.reject_unaccepted(&image, &judged.verdict, &mut answers, &mut rows).unwrap();
            assert!(!answers[&READER.0].accepted);
        });
    });
    rows
}

/// WP-820, a limit: the rows of a reader that only verify leaves unaccepted are
/// read while nothing else rejects it; in a later plan where something does, they
/// read as gone. The finding that nobody could decide is in both plans here.
#[test]
fn wp820_limit_an_undecided_finding_beside_a_definite_one_reads_as_gone() {
    let finding = |kind, key, post| Finding {
        kind,
        key: Some(key),
        file: b"/src/m.cpp".to_vec(),
        pre: Some(Digest([4; 32])),
        post: Some(post),
        name: "f".into(),
        location: None,
    };
    let undecided = finding(FindingKind::Indeterminate, UNIT, Digest([4; 32]));
    let definite = finding(FindingKind::Changed, Digest([9; 32]), Digest([5; 32]));
    let readers = protocol::Readers::from([READER.0]);
    let origin: Vec<_> = rows_of(std::slice::from_ref(&undecided)).ids(&readers).collect();
    let row = |reason, kind: &str, key| RowId {
        kind: (reason, Some(kind.into())),
        place: Some(Place::Key(key)),
        ..RowId::bare(READER, reason)
    };
    assert_eq!(origin, [row("unverified", "Indeterminate", UNIT)]);
    for (findings, left, state) in [
        (vec![undecided.clone()], origin[0].clone(), "not_cleared"),
        (vec![definite, undecided], row("finding", "Changed", Digest([9; 32])), "cleared"),
    ] {
        let rows = rows_of(&findings);
        assert_eq!(rows.ids(&readers).collect::<Vec<_>>(), [left]);
        let mut p = held(origin.clone());
        let m = Measured { rows, ..measured(&p, &[], &[]) };
        let mut result = ended(m, protocol::Stop::Rejected, "nothing_to_propose");
        let judgment = Rc::get_mut(&mut result.control.as_mut().unwrap().judgment).unwrap();
        judgment.readers = [(READER.0, protocol::Reader::default())].into();
        p.read_holds(2, &result, &BTreeSet::new());
        assert_eq!(read(&mut p).0, [(2, state.to_owned())]);
    }
}

/// WP-1045: a trial leaves a reader no worse only if all that verify has against it are
/// findings of a directive. One of them excuses neither another finding nor a row of another
/// kind, though its digest is equal.
#[test]
fn wp1045_a_finding_of_a_directive_excuses_nothing_beside_it() {
    let finding = |kind, key, node: &str| {
        let site = Mark { node: node.into(), ..Mark::default() };
        Finding {
            kind,
            key: Some(Digest([key; 32])),
            file: b"/src/n.cpp".to_vec(),
            pre: None,
            post: None,
            name: "f".into(),
            location: Some(Where { pre: site.clone(), post: site }),
        }
    };
    let gone = || finding(FindingKind::Removed, 7, "using_directive");
    let new = || finding(FindingKind::Added, 8, "using_directive");
    let other = || finding(FindingKind::Added, 9, "function");
    let over = second::tests::over(READER, UnitVerdict::Equal, None).unwrap();
    let verdict = publication::Verdict { over: [(READER, over)].into(), ..Default::default() };
    let overruled = |findings: Vec<Finding>, more: Option<&'static str>| {
        let mut rows = Rows::default();
        for (n, reason) in (1..).zip(findings.iter().map(|_| "finding").chain(more)) {
            rows.add(READER, Digest([n; 32]), reason, Value::Null);
        }
        let (_, shard) = mismatching_reader(READER, findings);
        let mut answers = Answers::from([(READER.0, protocol::Reader::default())]);
        with_basis("wp1045-overruled", |basis| {
            let (plan, bytes) = (&basis.plan_id, shard.to_bytes());
            basis.store.publish_shard(plan, Phase::Verify, 1, &READER, &bytes).unwrap();
            let none = |_: &_, _: &_| panic!("no image is built");
            with_engine_over(basis, &[], projection(), &none, |engine| {
                let by_rows = BTreeSet::from([READER]);
                engine.overrule_directives(1, &verdict, &by_rows, &mut answers, &rows).unwrap();
            });
        });
        answers[&READER.0].overruled
    };
    assert!(overruled(vec![gone(), new()], None));
    assert!(!overruled(vec![gone(), new(), other()], None), "another finding");
    assert!(!overruled(vec![gone(), new()], Some("binding")), "a row of another kind");
}
