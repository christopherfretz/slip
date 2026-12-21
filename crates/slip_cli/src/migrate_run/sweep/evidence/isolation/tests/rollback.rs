//! A spelling retained by the rollback has not yet been cleared.
use super::*;

fn fresh_site(run: &mut Run) -> Site {
    spelling(run, 5)
}

fn spelling(run: &mut Run, offset: u64) -> Site {
    use slip_reduce::ladder::{Piece, Proposal};
    let at = site(b"/fresh", offset, offset + 1);
    let mut props = Proposals::default();
    props.add(Proposal {
        site: at.clone(),
        rungs: [b'a', b'b', b'c']
            .into_iter()
            .map(|c| (0, Rung::replace(vec![Piece::Literal(vec![c])])))
            .collect(),
        subjects: vec![KEY],
        unit: vec![],
    });
    run.p.ladders.sites.extend(props.reduce(|_, _| Base { rank: u32::MAX, start: false }).sites);
    at
}

// A new reader and the same reader with an unchanged rejection both
// require a stripped comparison. Neither blames the retained step yet.
#[test]
fn wp523_rollback_replays_the_step_once_against_the_stripped_image() {
    for (reader, harmful) in [(OTHER, true), (THIRD, true), (THIRD, false)] {
        let (mut run, slots) = pairs(2, false);
        let at = fresh_site(&mut run);
        let original = run.writes()[&at].clone();
        assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
        let schedule = run.p.trace.decisions.schedule.report(run.round, false).unwrap();
        let first = &schedule.as_array().unwrap()[0];
        assert_eq!(first.get("latest_pass"), Some(&json_u64(5)));
        let step = run.writes()[&at].clone();
        assert_ne!(original, step);
        let (rollback, more) = run.judge(&[reader]);
        assert!(more);
        let queued = rollback.isolation.unwrap();
        assert_eq!(queued.get("stage").unwrap().as_str(), Some("steps_queued"));
        assert_eq!(queued.get("not_caused"), Some(&keys(&BTreeSet::new())));
        assert_eq!(run.writes().get(&at), Some(&original));
        let e = &run.elements()[2];
        assert_eq!(e.kind, "spelling_step");
        assert_eq!(e.state, "unattributed");
        let evidence = e.isolation.as_ref().unwrap();
        assert_eq!(evidence.round, 3);
        assert_eq!(evidence.uncharged, BTreeSet::from([reader]));
        assert_eq!(evidence.state, "queued");
        assert!(e.harmed.is_empty());
        let (control, more) = run.judge(&[]);
        assert!(more);
        assert_eq!(control.isolation.unwrap().get("stage").unwrap().as_str(), Some("control"));
        for slot in &slots {
            assert!(run.writes().contains_key(slot));
            assert_eq!(run.writes().get(&at), Some(&original));
            assert!(run.judge(&[]).1);
        }
        assert_eq!(run.writes().get(&at), Some(&step));
        let mut rejected = Vec::new();
        if harmful {
            rejected.push(reader);
        }
        let (_, more) = run.judge(&rejected);
        assert_eq!(more, harmful);
        if more {
            assert!(!run.judge(&[]).1);
        }
        assert_eq!(run.round - 1, if harmful { 7 } else { 6 });
        assert!(slots.iter().all(|s| run.writes().contains_key(s)));
        let e = &run.elements()[2];
        assert_eq!(e.reapplied, 1);
        assert_eq!(e.state, if harmful { "refuted" } else { "accepted" });
        assert_eq!(e.harmed, rejected.into_iter().collect());
        assert_eq!(run.writes()[&at], if harmful { original } else { step });
    }
}

#[test]
fn wp523_bundle_step_is_not_evidence_that_the_reader_rejects_without_it() {
    let (mut run, _) = pairs(1, false);
    let at = fresh_site(&mut run);
    let original = run.writes()[&at].clone();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &run.table, rule: &rule };
    run.p.step(&BTreeMap::from([(at.clone(), "binding")]), 1, false, &BTreeSet::new(), Some(cx));
    assert_ne!(run.writes()[&at], original);
    assert!(run.judge(&[THIRD]).1);
    let (rollback, more) = run.judge(&[THIRD]);
    assert!(more);
    assert_eq!(rollback.isolation.unwrap().get("not_caused"), Some(&keys(&BTreeSet::new())));
    assert_eq!(run.writes()[&at], original);
    assert!(run.judge(&[THIRD]).1);
    assert!(run.judge(&[THIRD]).1);
    assert!(!run.judge(&[THIRD]).1);
    assert_eq!(run.elements()[1].state, "accepted");
}

#[test]
fn wp523_rollback_pair_is_retried_after_the_older_group() {
    let (mut run, slots) = pairs(1, false);
    let at = fresh_site(&mut run);
    let split = blame::directives::Split {
        end: 8,
        key: KEY,
        path: MigrateRule::parse("legacy", "acme").unwrap().from,
    };
    run.p.splits.entry(at.clone()).or_default().insert(split);
    assert!(run.judge_at(&[THIRD], Some(at)).1);
    let pair = run.elements()[1].change.clone().unwrap();
    let write = run.writes()[&pair].clone();
    assert!(run.judge(&[OTHER]).1);
    assert!(!run.writes().contains_key(&pair));
    assert!(!run.p.paired.contains(&pair));
    assert_eq!(run.elements()[1].state, "unattributed");
    assert!(run.judge(&[]).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [0]);
    assert!(!run.writes().contains_key(&pair));
    assert!(run.judge(&[]).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [1]);
    assert_eq!(run.writes()[&pair], write);
    assert!(run.judge(&[OTHER]).1);
    assert_eq!(run.elements()[1].state, "refuted");
    assert_eq!(run.elements()[1].harmed, BTreeSet::from([OTHER]));
    assert!(run.writes().contains_key(&slots[0]));
    assert!(!run.writes().contains_key(&pair));
    assert!(!run.judge(&[]).1);
    assert_eq!(run.round - 1, 6);
}

#[test]
fn wp523_deferred_failure_still_rejects_after_the_pair_returns() {
    let (mut run, _) = pairs(2, false);
    let at = fresh_site(&mut run);
    let later = spelling(&mut run, 12);
    let original = run.writes()[&later].clone();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    run.p.splits.entry(at.clone()).or_default().insert(blame::directives::Split {
        end: 8,
        key: KEY,
        path: rule.from.clone(),
    });
    run.tracks.push(UnitTrack {
        observer: THIRD,
        pending_sites: None,
        main_path: b"/fresh".to_vec(),
        round0_status: Status::Ok,
        inputs: BTreeSet::from([b"/fresh".to_vec()]),
        refusal_reasons: BTreeSet::new(),
        proposed_edits_last_round: false,
        survey_indeterminate: BTreeMap::new(),
        paired_routes: 0,
        udir_witness: BTreeMap::new(),
        rounds: vec![],
    });
    assert!(run.judge_at(&[THIRD], Some(at)).1);
    let slot = run.elements()[2].change.clone().unwrap();
    assert!(run.judge(&[THIRD]).1);
    assert!(run.judge_at(&[THIRD], Some(later.clone())).1);
    assert!(run.judge_at(&[THIRD], Some(later.clone())).1);
    let (before, more) = run.judge_at(&[THIRD], Some(later.clone()));
    assert!(more);
    let row = before.isolation.unwrap();
    let [wait] = row.get("deferred_failures").unwrap().as_array().unwrap() else { panic!() };
    assert_eq!(wait.get("elements"), Some(&ids(&[2])));
    assert_eq!(wait.get("reader"), Some(&Value::Str(THIRD.to_string())));
    assert!(run.writes().contains_key(&slot));
    assert_eq!(run.writes()[&later], original);
    let (settled, more) = run.judge_at(&[THIRD], Some(later.clone()));
    assert!(!more);
    assert_eq!(run.round - 1, 6);
    assert_eq!(run.elements()[2].state, "accepted");
    assert!(settled.failures.contains_key(&later));
    assert!(run.p.trace.ledger.previous.as_ref().unwrap().rejected.contains(&THIRD));
    let cx = Context { table: &run.table, rule: &rule };
    run.p.step(&settled.failures, run.round, false, &BTreeSet::new(), Some(cx));
    assert_ne!(run.writes()[&later], original);
}
