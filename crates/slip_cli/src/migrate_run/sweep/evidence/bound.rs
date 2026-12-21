//! Generate planner offers and judge answers. Only a comparison advances
//! the clock. In particular the number and order of maps, retries and
//! withdrawal rechecks are outputs of the controller.
use super::*;
use slip_model::migrate::MigrateRule;
use slip_reduce::ladder::{Piece, Proposal};

const BAD: Digest = Digest([10; 32]);
const READER: Digest = Digest([1; 32]);

#[derive(Debug)]
struct Case {
    // Strong or provisional failure for each non-base spelling.
    strong: Vec<bool>,
    units: BTreeSet<Digest>,
    harm: bool,
    limit: u64,
    private: Vec<Digest>,
}

impl Case {
    fn plan(&self) -> Projection {
        let mut sweep = Sweep::default();
        let mut offer = |site, count: usize, subjects| {
            sweep.proposals.add(Proposal {
                site,
                rungs: (0..count)
                    .map(|i| (i as u32, Rung::replace(vec![Piece::Literal(vec![b'a' + i as u8])])))
                    .collect(),
                subjects,
                unit: vec![],
            });
        };
        offer(site(b"/choice", 0, 1), self.strong.len(), vec![]);
        for (i, &key) in self.private.iter().enumerate() {
            offer(site(b"/private", i as u64, i as u64 + 1), 1, vec![key]);
        }
        sweep.finish(&Offers::default(), &ContestTally::default())
    }

    fn remap(&self, p: Projection, changes: u64) -> Projection {
        // A split tree has fewer than 2n nodes for n pins, plus at most
        // n deferred trials. Allow adoption and rollback for each, then
        // one terminal map.
        assert!(changes <= 6 * self.units.len() as u64 + 1);
        let mut next = self.plan();
        next.resume(p.trace);
        next
    }

    fn recheck(
        &self,
        p: &mut Projection,
        verdict: &publication::Verdict,
        table: &Physical,
        live: &BTreeSet<Digest>,
        map: u64,
    ) -> bool {
        // Withdrawing the preceding write loses the next private target.
        let mut slots = withdraw::Refuted::default();
        if let Some(key) = self.private.iter().find(|k| !p.withdrawal.entities.contains(k)) {
            slots.keys.insert(*key);
        }
        p.withdraw(&[], verdict, table, live, map, slots)
    }

    fn judge(
        &self,
        p: &mut Projection,
        pins: &BTreeSet<Digest>,
        live: &BTreeSet<Digest>,
        table: &Physical,
        map: u64,
        round: u64,
    ) -> (blame::Round, publication::Verdict) {
        let mut blame = blame::Round::default();
        let mut verdict =
            publication::Verdict { checked: true, verify_round: round, ..Default::default() };
        let at = site(b"/choice", 0, 1);
        let rung = p.ladders.sites[&at].number();
        if rung != 0 || self.units.is_empty() {
            blame.failures.insert(at.clone(), "diagnostic");
            // A lone follow becomes the first diagnostic on its retry.
            // With competing follows the retry remains inconclusive.
            let promoted = round > self.strong.len() as u64 + 1
                && self.strong.iter().filter(|&&root| !root).count() == 1;
            blame.sites.entry(at).or_default().first =
                Some(rung == 0 || self.strong[rung - 1] || promoted);
        } else {
            // With the spelling back at base the remaining diagnostics
            // are at declarations. These generate the actual pin trials.
            for &k in self.units.difference(pins) {
                blame.units.insert(k, "diagnostic");
                blame.declarations.entry(k).or_default().first = Some(true);
            }
        }
        if self.harm && pins.contains(&BAD) {
            verdict.rejected.insert(READER, publication::Rejection::default());
            // Ambiguous on a bundle, chargeable on the isolated trial.
            if pins.len() == 1 {
                blame.first.insert(READER, blame::Target::Unit(BAD));
            }
        }
        p.last_round = round;
        p.observe_judgment(
            map,
            table,
            &pins.iter().copied().collect::<Vec<_>>(),
            live,
            &publication_tests::checked(),
            &verdict,
            &BTreeSet::new(),
            &mut blame,
            Digest([round as u8; 32]),
        );
        (blame, verdict)
    }
}

#[derive(Default, Debug)]
struct Coverage {
    judgments: u64,
    changes: u64,
    retries: u64,
    halves: u64,
    deferred: u64,
    at_limit: u64,
    best: u64,
    rechecks: u64,
    tight_with_rechecks: u64,
}

fn run(case: &Case, coverage: &mut Coverage) {
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let table = Physical::default();
    let context = Context { table: &table, rule: &rule };
    let mut pins = BTreeSet::new();
    let mut p = case.plan();
    let longest = p.ladders.sites.values().map(|l| l.rungs().len()).max().unwrap() as u64;
    let mut progress = Progress::default();
    let mut transition = Transition::default();
    let mut queued = BTreeSet::new();
    let (mut round, mut changes, mut rechecks) = (0, 0, 0);
    loop {
        let target =
            p.trace.replacement.take().unwrap_or_else(|| pins.union(&p.pins).copied().collect());
        if target != pins {
            changes += 1;
            pins = target;
            p = case.remap(p, changes);
            progress = Progress::default();
            transition = Transition::default();
        }
        let live =
            case.units.difference(&pins).copied().chain(case.private.iter().copied()).collect();
        if p.last_round == 0 {
            p.read_ledger(&table, &live, None, None, changes + 1).unwrap();
        }
        p.project_isolation(&pins.iter().copied().collect::<Vec<_>>());
        assert!(!p.skip_unavailable(&pins, &table, &live));
        round += 1;
        let (mut blame, verdict) = case.judge(&mut p, &pins, &live, &table, changes + 1, round);
        assert!(
            round <= (longest + 2) * (1 + changes) + rechecks + 1,
            "{case:?} judgments={round} L={longest} B={changes} R={rechecks}"
        );
        if p.trace.terminal.is_some() {
            if !case.recheck(&mut p, &verdict, &table, &live, changes + 1) {
                break;
            }
            rechecks += 1;
            assert!(rechecks <= case.private.len() as u64);
            continue;
        }
        p.trace.decisions.pass = round;
        if p.isolate(&mut blame, &pins, context, &live, (&[], &[]), round < case.limit) {
            if let Some(group) = &p.trace.decisions.schedule.running {
                assert!(queued.insert((true, group.ids.clone())), "requeued half in {case:?}");
                coverage.halves += 1;
            }
            progress = Progress::default();
            transition = Transition::default();
            continue;
        }
        let t = &mut p.trace;
        t.replacement = t.ledger.audit.decide(&mut t.decisions, &pins, &blame, &p.ladders);
        p.save_best(&pins, &blame, &table, &live);
        if round >= case.limit {
            p.trace.replacement = None;
            p.select_at_limit(&pins, &table);
            coverage.at_limit += 1;
            continue;
        }
        if p.trace.replacement.is_some() {
            continue;
        }
        let fresh = progress.observe(&p.ladders, &blame, &verdict);
        // These plans have no in-map cut or opening to roll back.
        assert!(transition.compare(&mut p, &blame.failures, &table, true).is_none());
        let retry = p.prepare_retries(&mut blame, &table, &live);
        coverage.retries += u64::from(retry);
        if fresh || retry {
            let batch = Batch {
                failures: blame.failures.clone(),
                units: blame.units.clone(),
                limit: false,
                evidence_round: Some(round),
            };
            let advanced = transition.apply(&mut p, &batch, round, context, &live);
            if blame.retry(advanced || retry) {
                continue;
            }
        }
        let t = &mut p.trace;
        if let Some(target) = t.ledger.audit.next_batch(&mut t.decisions, &pins) {
            // A repeated queue entry would increase B as well as the
            // judgment count. Each half and deferred retry is unique.
            assert!(
                queued.insert((false, t.ledger.audit.pending.clone())),
                "requeued batch in {case:?}"
            );
            coverage.deferred += 1;
            t.replacement = Some(target);
            continue;
        }
        assert!(p.select_best(&pins));
        coverage.best += 1;
    }
    coverage.tight_with_rechecks +=
        u64::from(rechecks > 0 && round == (longest + 2) * (1 + changes) + rechecks + 1);
    coverage.judgments += round;
    coverage.changes += changes;
    coverage.rechecks += rechecks;
}

#[test]
fn wp510_generated_judgments_obey_controller_bound() {
    let mut seed = 0x0510_ba5eu32;
    let mut draw = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed >> 16
    };
    let mut coverage = Coverage::default();
    for _ in 0..256 {
        let n = 1 + draw() % 7;
        let units = draw() % 6;
        let case = Case {
            strong: (0..n).map(|_| units != 0 || draw() % 3 != 0).collect(),
            units: (0..units).map(|i| Digest([10 + i as u8; 32])).collect(),
            harm: draw() % 2 == 0,
            limit: if draw() % 4 == 0 { 1 + u64::from(draw() % (n + 2)) } else { u64::MAX },
            private: (0..draw() % 4).map(|i| Digest([40 + i as u8; 32])).collect(),
        };
        run(&case, &mut coverage);
    }
    eprintln!("{coverage:?}");
    assert!(coverage.tight_with_rechecks > 0);
    assert!(coverage.retries > 0 && coverage.halves > 0 && coverage.deferred > 0);
    assert!(coverage.at_limit > 0 && coverage.best > 0 && coverage.rechecks > 0);
}

// The split bound counts only comparisons of a fixed family of components.
// With k harmful components, each depth has at most k failed groups,
// each sending two children to the queue. Restores, new repairs and
// replans retain the independent controller bound exercised above.
#[test]
fn wp541_bisection_bound_includes_helpful_components() {
    for n in 2_usize..=33 {
        let mut audit = Audit::default();
        let table = Physical::default();
        let ladders = Sweep::default().finish(&Offers::default(), &ContestTally::default()).ladders;
        for i in 0..n {
            let key = Digest([i as u8; 32]);
            let keys = BTreeSet::from([key]);
            let id = audit.propose(
                1,
                &Source::Unit(key),
                "hard_pin",
                &keys,
                &keys,
                &Value::Null,
                &table,
                &ladders,
            );
            audit.elements[id].progress = i % 2 == 1;
        }
        for k in [1, 2, n] {
            let mut queue = Decisions::default();
            let ids: Vec<_> = (0..n).collect();
            audit.split(&mut queue, &ids);
            assert_eq!(queue.schedule.waiting.len(), 2);
            assert_eq!(queue.schedule.waiting[0].ids, (1..n).step_by(2).collect::<Vec<_>>());
            let mut comparisons = 1;
            let mut found = BTreeSet::new();
            while let Some(group) = queue.schedule.waiting.pop_front() {
                comparisons += 1;
                if group.ids.iter().all(|&i| i >= k) {
                    continue;
                }
                if group.ids.len() == 1 {
                    assert!(found.insert(group.ids[0]));
                } else {
                    audit.split(&mut queue, &group.ids);
                }
            }
            assert_eq!(found, (0..k).collect());
            let depth = n.next_power_of_two().ilog2() as usize;
            assert!(comparisons <= (1 + 2 * k * depth).min(2 * n - 1));
        }
    }
}
