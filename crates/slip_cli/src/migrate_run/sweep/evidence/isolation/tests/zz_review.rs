//! Review probes (not permanent tests).
use super::*;

fn spelling_at(run: &mut Run, offset: u64) -> Site {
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

fn fresh_site(run: &mut Run) -> Site {
    spelling_at(run, 5)
}

fn stage(b: &blame::Round) -> String {
    b.isolation
        .as_ref()
        .and_then(|v| v.get("stage").and_then(|s| s.as_str().map(str::to_string)))
        .unwrap_or_else(|| "-".into())
}

fn not_caused(b: &blame::Round) -> Option<Value> {
    b.isolation.as_ref().and_then(|v| v.get("not_caused").cloned())
}

fn dump(run: &Run, tag: &str, b: &blame::Round, more: bool) -> String {
    let states: Vec<_> = run
        .elements()
        .iter()
        .map(|e| {
            format!(
                "{}:{}:{}:{:?}",
                e.kind,
                e.state,
                e.isolation.as_ref().map_or("-", |i| i.state),
                e.harmed.iter().map(|d| d.0[0]).collect::<Vec<_>>()
            )
        })
        .collect();
    let line = format!(
        "{tag}: more={more} uncharged={:?} stage={} not_caused={:?} states={states:?} writes={}",
        b.uncharged.iter().map(|d| d.0[0]).collect::<Vec<_>>(),
        stage(b),
        not_caused(b).map(|v| format!("{v:?}").len()),
        run.writes().len()
    );
    eprintln!("{line}");
    line
}

// Drive the run with an oracle until it stops; return (passes, last rejected, trace).
fn drive(
    run: &mut Run,
    oracle: &dyn Fn(&BTreeMap<Site, Rung>) -> Vec<Digest>,
    first: (blame::Round, bool),
) -> (u64, Vec<Digest>, Vec<String>) {
    let mut trace = vec![dump(run, "first", &first.0, first.1)];
    let mut last = first;
    let mut rejected = vec![];
    for step in 0..24 {
        if !last.1 {
            break;
        }
        rejected = oracle(&run.writes());
        last = run.judge(&rejected);
        trace.push(dump(run, &format!("j{step}"), &last.0, last.1));
    }
    assert!(!last.1, "isolation did not end within 24 judgments");
    (run.round - 1, rejected, trace)
}

// r1 F1 at head: the rollback's independent step newly rejects OTHER with no link.
#[test]
fn zz_rollback_independent_step_harm_is_judged() {
    let (mut run, slots) = pairs(2, false);
    let at = fresh_site(&mut run);
    let initial = run.writes().get(&at).cloned();
    let first = run.judge_at(&[THIRD], Some(at.clone()));
    let init = initial.clone();
    let a = at.clone();
    let oracle = move |w: &BTreeMap<Site, Rung>| {
        if w.get(&a) != init.as_ref() { vec![OTHER] } else { vec![] }
    };
    let (passes, rejected, _) = drive(&mut run, &oracle, first);
    let w = run.writes();
    eprintln!(
        "final passes={passes} rejected={rejected:?} step kept={} pairs kept={:?}",
        w.get(&at) != initial.as_ref(),
        slots.iter().map(|s| w.contains_key(s)).collect::<Vec<_>>()
    );
    assert!(w.get(&at) == initial.as_ref(), "harmful independent step kept");
    assert!(slots.iter().all(|s| w.contains_key(s)), "harmless pairs lost");
    assert!(rejected.is_empty(), "run ends with a rejected reader");
    let step = run.elements().iter().find(|e| e.kind == "spelling_step").expect("step element");
    assert_eq!(step.state, "refuted");
    assert_eq!(step.harmed, BTreeSet::from([OTHER]));
}

// r1 F2 at head: the rollback's step reproduces THIRD's exact rejection.
#[test]
fn zz_not_caused_on_a_rollback_with_an_independent_step() {
    let (mut run, slots) = pairs(1, false);
    let at = fresh_site(&mut run);
    let initial = run.writes().get(&at).cloned();
    let (b, more) = run.judge_at(&[THIRD], Some(at.clone()));
    dump(&run, "bundle", &b, more);
    let (rollback, more) = run.judge(&[THIRD]);
    dump(&run, "rollback", &rollback, more);
    assert_eq!(not_caused(&rollback), Some(keys(&BTreeSet::new())));
    assert_eq!(stage(&rollback), "steps_queued");
    // THIRD rejects iff the pair or the step is present.
    let init = initial.clone();
    let a = at.clone();
    let s0 = slots[0].clone();
    let oracle = move |w: &BTreeMap<Site, Rung>| {
        if w.get(&a) != init.as_ref() || w.contains_key(&s0) { vec![THIRD] } else { vec![] }
    };
    let (passes, rejected, trace) = drive(&mut run, &oracle, (rollback, more));
    eprintln!("passes={passes} rejected={rejected:?}");
    // not_caused is printed as the length of its Debug text: 9 == "Array([])".
    assert!(trace.iter().all(|l| !l.contains("not_caused=Some(") || l.contains("not_caused=Some(9)")), "{trace:#?}");
    let step = run.elements().iter().find(|e| e.kind == "spelling_step").expect("step element");
    assert_eq!(step.state, "refuted");
    assert_eq!(run.elements()[0].state, "refuted");
    assert!(rejected.is_empty());
}

// A step adopted with the bundle (not the rollback) is the only cause of THIRD.
#[test]
fn zz_bundle_pass_step_is_isolated_and_pairs_kept() {
    for reverse in [false, true] {
        let (mut run, slots) = pairs(2, false);
        run.reverse = reverse;
        let at = fresh_site(&mut run);
        let initial = run.writes()[&at].clone();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let cx = Context { table: &run.table, rule: &rule };
        run.p.step(&BTreeMap::from([(at.clone(), "binding")]), 1, false, &BTreeSet::new(), Some(cx));
        assert_ne!(run.writes()[&at], initial);
        let a = at.clone();
        let init = initial.clone();
        let oracle =
            move |w: &BTreeMap<Site, Rung>| if w[&a] != init { vec![THIRD] } else { vec![] };
        let first = run.judge(&[THIRD]);
        let (passes, rejected, _) = drive(&mut run, &oracle, first);
        eprintln!("reverse={reverse} passes={passes} rejected={rejected:?}");
        assert!(slots.iter().all(|s| run.writes().contains_key(s)));
        assert_eq!(run.writes()[&at], initial);
        assert!(rejected.is_empty());
    }
}

// Interaction: THIRD rejects only when the pair AND the rollback step are together.
#[test]
fn zz_pair_and_step_interaction_ends_fail_closed() {
    for reverse in [false, true] {
        let (mut run, slots) = pairs(1, false);
        run.reverse = reverse;
        let at = fresh_site(&mut run);
        let initial = run.writes()[&at].clone();
        let first = run.judge_at(&[THIRD], Some(at.clone()));
        let a = at.clone();
        let init = initial.clone();
        let s0 = slots[0].clone();
        let oracle = move |w: &BTreeMap<Site, Rung>| {
            if w[&a] != init && w.contains_key(&s0) { vec![THIRD] } else { vec![] }
        };
        let (passes, rejected, _) = drive(&mut run, &oracle, first);
        let w = run.writes();
        eprintln!(
            "reverse={reverse} passes={passes} rejected={rejected:?} step={} pair={}",
            w[&at] != initial,
            w.contains_key(&slots[0])
        );
        assert!(rejected.is_empty());
        assert!(!(w[&at] != initial && w.contains_key(&slots[0])));
    }
}

// Two retained steps (one with the bundle, one on the rollback); only `b` harms OTHER.
#[test]
fn zz_two_retained_steps_only_the_harmful_one_is_refuted() {
    for reverse in [false, true] {
        let (mut run, slots) = pairs(2, false);
        run.reverse = reverse;
        let a = fresh_site(&mut run);
        let b = spelling_at(&mut run, 12);
        let (ia, ib) = (run.writes()[&a].clone(), run.writes()[&b].clone());
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let cx = Context { table: &run.table, rule: &rule };
        run.p.step(&BTreeMap::from([(a.clone(), "binding")]), 1, false, &BTreeSet::new(), Some(cx));
        let first = run.judge_at(&[THIRD], Some(b.clone()));
        let s0 = slots[0].clone();
        let bb = b.clone();
        let ib2 = ib.clone();
        let oracle = move |w: &BTreeMap<Site, Rung>| {
            let mut r = vec![];
            if w.contains_key(&s0) {
                r.push(THIRD);
            }
            if w[&bb] != ib2 {
                r.push(OTHER);
            }
            r
        };
        let (passes, rejected, _) = drive(&mut run, &oracle, first);
        let w = run.writes();
        eprintln!(
            "reverse={reverse} passes={passes} rejected={rejected:?} a_kept={} b_kept={} pairs={:?}",
            w[&a] != ia,
            w[&b] != ib,
            slots.iter().map(|s| w.contains_key(s)).collect::<Vec<_>>()
        );
        for e in run.elements() {
            eprintln!("  {} {} {:?}", e.kind, e.state, e.harmed.iter().map(|d| d.0[0]).collect::<Vec<_>>());
        }
        assert!(rejected.is_empty());
        assert_eq!(w[&b], ib, "harmful step b kept");
        assert_ne!(w[&a], ia, "harmless step a lost");
    }
}

// The stripped image gains a NEW uncharged rejection (OTHER) that neither the
// pre-bundle image nor the rollback had. What does the checkpoint say?
#[test]
fn zz_new_uncharged_reader_on_the_stripped_control() {
    let (mut run, slots) = pairs(1, false);
    let at = fresh_site(&mut run);
    let first = run.judge_at(&[THIRD], Some(at.clone()));
    dump(&run, "bundle", &first.0, first.1);
    let (rollback, more) = run.judge(&[THIRD]);
    dump(&run, "rollback", &rollback, more);
    assert_eq!(stage(&rollback), "steps_queued");
    let (stripped, more) = run.judge(&[OTHER]);
    dump(&run, "stripped", &stripped, more);
    eprintln!("stripped row: {:?}", stripped.isolation);
    let s0 = slots[0].clone();
    let oracle = move |w: &BTreeMap<Site, Rung>| {
        let mut r = vec![OTHER];
        if w.contains_key(&s0) {
            r.push(THIRD);
        }
        r
    };
    let (passes, rejected, trace) = drive(&mut run, &oracle, (stripped, more));
    eprintln!("passes={passes} rejected={rejected:?}\n{trace:#?}");
    for e in run.elements() {
        eprintln!("  {} {} {:?}", e.kind, e.state, e.harmed.iter().map(|d| d.0[0]).collect::<Vec<_>>());
    }
}

// An incomplete stripped judgment (OTHER missing) must not become the control.
#[test]
fn zz_incomplete_stripped_judgment_is_not_a_control() {
    let (mut run, _slots) = pairs(1, false);
    let at = fresh_site(&mut run);
    let first = run.judge_at(&[THIRD], Some(at.clone()));
    dump(&run, "bundle", &first.0, first.1);
    let (rollback, more) = run.judge(&[THIRD]);
    dump(&run, "rollback", &rollback, more);
    assert_eq!(stage(&rollback), "steps_queued");
    let (stripped, more) = run.judge_rows_missing(&[], None, &[], &[OTHER]);
    dump(&run, "stripped-incomplete", &stripped, more);
    assert_eq!(stage(&stripped), "incomplete");
    assert!(run.p.trace.isolation.as_ref().is_none_or(|q| q.control.is_none()));
    for e in run.elements() {
        eprintln!("  {} {} {:?}", e.kind, e.state, e.isolation.as_ref().map(|i| i.state));
        assert_ne!(e.state, "accepted");
    }
}

fn drive_failing(
    run: &mut Run,
    oracle: &dyn Fn(&BTreeMap<Site, Rung>) -> (Vec<Digest>, Option<Site>),
    first: (blame::Round, bool),
    cap: usize,
) -> (u64, Vec<Digest>, Vec<String>, bool) {
    let mut trace = vec![dump(run, "first", &first.0, first.1)];
    let mut last = first;
    let mut rejected = vec![];
    for step in 0..cap {
        if !last.1 {
            break;
        }
        let (r, f) = oracle(&run.writes());
        rejected = r;
        last = run.judge_at(&rejected, f);
        trace.push(dump(run, &format!("j{step}"), &last.0, last.1));
    }
    (run.round - 1, rejected, trace, last.1)
}

// Attack 5: a fresh turn whose only change is a spelling step (no element)
// that newly rejects OTHER with no link. The failure at `at` is reported on
// every judgment where `at` is still at its initial rung. Does isolation end?
#[test]
fn zz_fresh_turn_with_only_a_harmful_step() {
    for reverse in [false, true] {
        let (mut run, slots) = pairs(4, false);
        run.reverse = reverse;
        let at = fresh_site(&mut run);
        let initial = run.writes().get(&at).cloned();
        let s0 = slots[0].clone();
        let a = at.clone();
        let init = initial.clone();
        let oracle = move |w: &BTreeMap<Site, Rung>| {
            let mut r = vec![];
            if w.contains_key(&s0) {
                r.push(THIRD);
            }
            let stepped = w.get(&a) != init.as_ref();
            if stepped {
                r.push(OTHER);
            }
            (r, if stepped { None } else { Some(a.clone()) })
        };
        let first = run.judge(&[THIRD]);
        let (passes, rejected, trace, more) = drive_failing(&mut run, &oracle, first, 40);
        let w = run.writes();
        eprintln!(
            "reverse={reverse} passes={passes} more={more} rejected={rejected:?} step={} pairs={:?}",
            w.get(&at) != initial.as_ref(),
            slots.iter().map(|s| w.contains_key(s)).collect::<Vec<_>>()
        );
        for e in run.elements() {
            eprintln!("  {} {} {:?}", e.kind, e.state, e.harmed.iter().map(|d| d.0[0]).collect::<Vec<_>>());
        }
        assert!(!more, "isolation still running after 40 judgments\n{trace:#?}");
        assert!(!(w.get(&at) != initial.as_ref() && rejected.contains(&OTHER)), "harmful step kept, OTHER rejected and uncharged\n{trace:#?}");
    }
}
