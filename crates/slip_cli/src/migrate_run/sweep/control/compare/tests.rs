use super::super::super::publication_tests;
use super::super::tests::{
    READER, UNIT, ended, held, measured, projection, read, with_engine_over,
};
use super::*;
use crate::migrate_run::judge::tests::with_basis;
use crate::migrate_run::judge_sites::tests::mismatching_reader;

/// The rows of a reader with these findings, by what the ledger knows them. One
/// that is not definite rejects no reader, and only verify does not accept it.
fn rows_of(findings: &[Finding], movers: &[Digest]) -> Rows {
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
        with_engine_over(
            basis,
            movers,
            projection(),
            &|_, _| panic!("no image is built"),
            |engine| {
                let mut answers = engine.answers(&image, &judged, &mut Requests::new(), &mut rows);
                engine.reject_unaccepted(&image, &judged.verdict, &mut answers, &mut rows).unwrap();
                assert!(!answers[&READER.0].accepted);
            },
        );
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
    let origin: Vec<_> = rows_of(std::slice::from_ref(&undecided), &[]).ids(&readers).collect();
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
        let rows = rows_of(&findings, &[]);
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

/// WP-821. A finding is kept with the moving unit that it names, one that nobody
/// could decide too.
#[test]
fn wp821_a_finding_is_kept_with_the_mover_that_it_names() {
    for (kind, post, reason) in [
        (FindingKind::Changed, Digest([5; 32]), "finding"),
        (FindingKind::Indeterminate, Digest([4; 32]), "unverified"),
    ] {
        let finding = Finding {
            kind,
            key: Some(UNIT),
            file: b"/src/m.cpp".to_vec(),
            pre: Some(Digest([4; 32])),
            post: Some(post),
            name: "f".into(),
            location: None,
        };
        for (movers, named) in [(vec![UNIT], Some(UNIT)), (vec![], None)] {
            let rows = rows_of(std::slice::from_ref(&finding), &movers);
            let [(id, about)] = &*rows.told(READER.0) else { panic!("{reason}") };
            assert_eq!((id.kind.0, about.named), (reason, named));
        }
    }
}

/// WP-821. Two findings that nobody could decide: each row has what its own
/// finding names.
#[test]
fn wp821_each_undecided_finding_is_kept_with_its_own_mover() {
    let other = Digest([9; 32]);
    let undecided = |key| Finding {
        kind: FindingKind::Indeterminate,
        key: Some(key),
        file: b"/src/m.cpp".to_vec(),
        pre: Some(Digest([4; 32])),
        post: Some(Digest([4; 32])),
        name: "f".into(),
        location: None,
    };
    let rows = rows_of(&[undecided(UNIT), undecided(other)], &[UNIT, other]);
    let told = rows.told(READER.0);
    let named: BTreeMap<_, _> =
        told.into_iter().map(|(id, about)| (id.place, about.named)).collect();
    let of = |key| (Some(Place::Key(key)), Some(key));
    assert_eq!(named, BTreeMap::from([of(UNIT), of(other)]));
}
