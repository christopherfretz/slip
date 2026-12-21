//! Judge a file withdrawal, undo it on a new rejection and judge the restored
//! image. Vary the evidence for widening without changing the initial trial.
use super::*;
use slip_model::FileRef;
use slip_verify::run::{Header, MapShard, Report};

const HARMED: Digest = Digest([1; 32]);
const REQUESTER: Digest = Digest([2; 32]);
const RESTORED: Digest = Digest([3; 32]);
const INPUT: &[u8] = b"/input.h";
const WRITER: &[u8] = b"/writer.cpp";
const INDEPENDENT: &[u8] = b"/other.cpp";

fn judge(
    p: &mut Projection,
    round: u64,
    image: Digest,
    rejected: &[Digest],
) -> publication::Verdict {
    let verdict = publication::Verdict {
        verify_round: round,
        checked: true,
        rejected: rejected.iter().map(|&id| (id, publication::Rejection::default())).collect(),
        ..publication::Verdict::default()
    };
    let mut checked = publication_tests::checked();
    checked.observers[0].observer = HARMED;
    let mut writer = checked.observers[0].clone();
    writer.observer = REQUESTER;
    checked.observers.push(writer);
    checked.parsed_readers.insert(REQUESTER);
    p.observe_judgment(
        1,
        &Physical::default(),
        &[],
        &BTreeSet::new(),
        &checked,
        &verdict,
        &BTreeSet::new(),
        &mut blame::Round::default(),
        image,
    );
    verdict
}

fn propose(p: &mut Projection, verdict: &publication::Verdict) -> bool {
    p.propose_withdrawal(
        &[track(REQUESTER, WRITER.to_vec()), track(HARMED, INPUT.to_vec())],
        verdict,
        &Physical::default(),
        &BTreeSet::new(),
        1,
        Refuted::default(),
    )
}

fn restored() -> Projection {
    let mut sweep = Sweep::default();
    for (i, path) in [WRITER, INPUT, INDEPENDENT].into_iter().enumerate() {
        sweep.proposals.add(Proposal {
            site: site(path, 0, 1),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"x".to_vec())]))],
            subjects: vec![Digest([10 + u8::try_from(i).unwrap(); 32])],
            unit: vec![],
        });
    }
    let mut p = sweep.finish(&Offers::default(), &ContestTally::default());
    let first = judge(&mut p, 3, RESTORED, &[REQUESTER]);
    assert!(propose(&mut p, &first));
    assert_eq!(p.ladders.sites[&site(WRITER, 0, 1)].number(), 0);
    judge(&mut p, 4, Digest([4; 32]), &[HARMED]);
    assert!(p.decide_withdrawal());
    assert_eq!(p.ladders.sites[&site(WRITER, 0, 1)].number(), 1);
    assert!(p.withdrawal.start.is_none());
    p
}

fn evidence(input_edited: bool, independent_edited: bool) -> (Overlay, Report) {
    let pre = Content { size: 1, content: Digest([8; 32]) };
    let edited = Content { size: 1, content: Digest([9; 32]) };
    let overlay = Overlay {
        edits: Digest([10; 32]),
        files: [(INPUT, input_edited), (INDEPENDENT, independent_edited), (WRITER, true)]
            .map(|(path, changed)| OverlayFile {
                path: path.to_vec(),
                pre,
                post: if changed { edited } else { pre },
                spans: vec![],
            })
            .into(),
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    let header = Header {
        plan: Digest([5; 32]),
        round: 5,
        declared: Digest([6; 32]),
        rules: Digest([7; 32]),
        image: vec![],
        limit: 64,
        locate: 16,
        plan_observers: 1,
        run: b"/run".to_vec(),
    };
    let mut report = Report::new(header.clone(), &Declared::none());
    report.enable_migration_verdicts();
    report.overlay(RESTORED, &overlay);
    let input = FileRef { path: INPUT.to_vec(), size: 1, content: overlay.files[0].post.content };
    let mut shard = judge_sites::tests::verified_reader(HARMED, &header, RESTORED, &input, true);
    shard.spellings = None;
    shard.validate().unwrap();
    report.add_at(
        0,
        &HARMED,
        INPUT,
        Some(&shard),
        Some(MapShard::Read { status: Status::Ok, id: Digest([7; 32]) }),
    );
    assert_eq!(report.migration_file_readers(INPUT).collect::<Vec<_>>(), [HARMED]);
    (overlay, report)
}

#[test]
fn wp518_retry_stops_when_the_harmed_reader_adds_no_file() {
    let mut p = restored();
    let (overlay, report) = evidence(true, true);
    assert!(p.can_widen(RESTORED, &overlay, &report));
    // The same input is covered and a separate changed file still exists.
    assert!(!p.can_widen(RESTORED, &overlay, &report));
}

#[test]
fn wp518_retry_requires_the_exact_restored_overlay() {
    let mut p = restored();
    let (overlay, report) = evidence(true, true);
    assert!(!p.can_widen(Digest([4; 32]), &overlay, &report));
    assert!(p.can_widen(RESTORED, &overlay, &report));
}

#[test]
fn wp518_unchanged_base_files_neither_grow_nor_justify_a_retry() {
    for (input, independent) in [(false, true), (true, false), (true, true)] {
        let mut p = restored();
        let (overlay, report) = evidence(input, independent);
        assert_eq!(p.can_widen(RESTORED, &overlay, &report), input && independent);
        let retry = p.trace.ledger.retry.as_ref().unwrap();
        assert_eq!(retry.files.contains_key(INPUT), input);
    }
}

fn widened() -> Projection {
    let mut p = restored();
    let (overlay, report) = evidence(true, true);
    assert!(p.can_widen(RESTORED, &overlay, &report));
    p
}

#[test]
fn wp518_retry_requires_the_same_requesters() {
    let mut p = widened();
    let changed = judge(&mut p, 5, RESTORED, &[REQUESTER, HARMED]);
    assert!(!propose(&mut p, &changed));
    assert_eq!(p.withdrawal.events.len(), 1);
    assert_eq!(p.ladders.sites[&site(WRITER, 0, 1)].number(), 1);
    let original = judge(&mut p, 6, RESTORED, &[REQUESTER]);
    assert!(propose(&mut p, &original));
}

#[test]
fn wp518_accepted_retry_keeps_the_first_request_round() {
    let mut p = widened();
    let original = judge(&mut p, 5, RESTORED, &[REQUESTER]);
    assert!(propose(&mut p, &original));
    judge(&mut p, 6, Digest([6; 32]), &[]);
    assert!(!p.decide_withdrawal());
    let elements = p.trace.ledger.audit.json();
    assert_eq!(elements.as_array().unwrap()[1].get("state"), Some(&Value::Str("accepted".into())));
    assert_eq!(p.withdrawal.readers.keys().copied().collect::<Vec<_>>(), [REQUESTER]);
    assert_eq!(p.withdrawal.start, Some(3));
    assert_eq!(p.ladders.sites[&site(INPUT, 0, 1)].number(), 0);
    assert_eq!(p.ladders.sites[&site(INDEPENDENT, 0, 1)].number(), 1);
}
