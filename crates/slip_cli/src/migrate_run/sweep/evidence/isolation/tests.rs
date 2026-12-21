//! These verdicts deliberately omit route links. Judge the writes actually
//! present in each projection, independently of the audit's claimed subset.
use super::*;
mod wp528;
mod wp534;
use slip_model::migrate::MigrateRule;

mod budget;
mod incomplete;

const THIRD: Digest = Digest([31; 32]);
const OTHER: Digest = Digest([32; 32]);
const KEY: Digest = Digest([33; 32]);

fn checked(reverse: bool) -> MigrationReport {
    let mut report = publication_tests::checked();
    report.observers.clear();
    for key in [THIRD, OTHER] {
        let mut reader = publication_tests::checked().observers.remove(0);
        reader.observer = key;
        report.observers.push(reader);
        report.parsed_readers.insert(key);
    }
    if reverse {
        report.observers.reverse();
    }
    report
}

struct Run {
    tracks: Vec<UnitTrack>,
    files: Vec<OverlayFile>,
    p: Projection,
    table: Physical,
    pins: BTreeSet<Digest>,
    reverse: bool,
    extra_live: BTreeSet<Digest>,
    next_map: Option<Ladders>,
    can_probe: bool,
    round: u64,
}

impl Run {
    fn new(mut p: Projection, table: Physical) -> Self {
        let mut before = super::super::tests::image(1, &[]);
        before.accepted.extend([THIRD, OTHER]);
        p.trace.ledger.previous = Some(before);
        Self {
            tracks: vec![],
            files: vec![],
            p,
            table,
            pins: BTreeSet::new(),
            reverse: false,
            extra_live: BTreeSet::new(),
            round: 1,
            next_map: None,
            can_probe: true,
        }
    }

    fn judge(&mut self, rejected: &[Digest]) -> (blame::Round, bool) {
        self.judge_at(rejected, None)
    }
    fn judge_at(&mut self, rejected: &[Digest], failure: Option<Site>) -> (blame::Round, bool) {
        self.judge_rows(rejected, failure, &[])
    }
    fn judge_rows(
        &mut self,
        rejected: &[Digest],
        failure: Option<Site>,
        diagnostics: &[&str],
    ) -> (blame::Round, bool) {
        self.judge_votes(rejected, failure, diagnostics, blame::Round::default())
    }

    fn judge_votes(
        &mut self,
        rejected: &[Digest],
        failure: Option<Site>,
        diagnostics: &[&str],
        blame: blame::Round,
    ) -> (blame::Round, bool) {
        self.compare(rejected, failure, diagnostics, blame, &[])
    }
    fn judge_rows_missing(
        &mut self,
        rejected: &[Digest],
        failure: Option<Site>,
        diagnostics: &[&str],
        missing: &[Digest],
    ) -> (blame::Round, bool) {
        self.compare(rejected, failure, diagnostics, blame::Round::default(), missing)
    }
    fn compare(
        &mut self,
        rejected: &[Digest],
        failure: Option<Site>,
        diagnostics: &[&str],
        mut blame: blame::Round,
        missing: &[Digest],
    ) -> (blame::Round, bool) {
        self.round += 1;
        let p = &mut self.p;
        p.last_round = self.round;
        p.trace.decisions.pass = self.round;
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let cx = Context { table: &self.table, rule: &rule };
        for (ordinal, &message) in diagnostics.iter().enumerate() {
            let d =
                crate::verify_diagnostics::Diagnostic { message: message.into(), sites: vec![] };
            let overlay = Overlay {
                edits: KEY,
                files: vec![],
                spellings: vec![],
                heads: vec![],
                spelling_roles: vec![],
                residue: vec![],
            };
            let row = blame.rejection_rows.diagnostic(THIRD, &d, &overlay);
            *blame.diagnostic_rows.entry((THIRD, row)).or_default() += 1;
            blame.unlocated.insert((THIRD, ordinal), row);
        }
        if let Some(at) = failure {
            blame.binding(at.clone(), false);
            for t in &self.tracks {
                if t.inputs.contains(coordinates(&at).0) {
                    blame.sites.entry(at.clone()).or_default().readers.insert(t.observer);
                }
            }
        }
        let report = checked(self.reverse);
        let mut verdict =
            publication::Verdict { checked: true, verify_round: self.round, ..Default::default() };
        verdict.missing.extend(missing);
        for &reader in rejected {
            verdict.rejected.entry(reader).or_default();
        }
        if self.pins.contains(&KEY) && rejected.contains(&OTHER) {
            blame.finding_keys.insert(OTHER, BTreeSet::from([KEY]));
        }
        let mut live = self.extra_live.clone();
        if !self.tracks.is_empty() {
            live.insert(KEY);
        }
        let comparison = Scheduled {
            map: 1,
            tracks: &self.tracks,
            files: &self.files,
            context: cx,
            pins: &self.pins,
            planned: &self.pins.iter().copied().collect::<Vec<_>>(),
            live: &live,
            checked: &report,
            verdict: &verdict,
            base_readers: &BTreeSet::new(),
            overlay: Digest([self.round as u8; 32]),
            report: &publication_tests::report(),
            pass: self.round,
            choosing: true,
            budget: self.can_probe,
        };
        let more = match p.scheduled_comparison(&comparison, &mut blame) {
            Admission::Reschedule => {
                p.skip_unavailable(&self.pins, &self.table, &live);
                p.withdraw_orphans(&self.pins);
                return (blame, true);
            }
            Admission::Isolating => true,
            Admission::Judged => false,
        };
        if let Some(next) = p.trace.replacement.take() {
            self.pins = next;
            if let Some(ladders) = self.next_map.take() {
                p.ladders = ladders;
            }
            p.project_isolation(&self.pins.iter().copied().collect::<Vec<_>>());
        }
        p.skip_unavailable(&self.pins, &self.table, &live);
        if !more {
            assert_eq!(
                publishable(&report, &verdict, 1, 2),
                rejected.is_empty() && missing.is_empty()
            );
        }
        (blame, more)
    }

    fn writes(&self) -> BTreeMap<Site, Rung> {
        self.p
            .ladders
            .sites
            .iter()
            .filter(|(_, l)| l.number() != 0)
            .map(|(at, l)| (at.clone(), l.chosen().clone()))
            .collect()
    }

    fn elements(&self) -> &[Element] {
        &self.p.trace.ledger.audit.elements
    }
}

pub(in crate::migrate_run::sweep) fn twin(
    p: Projection,
    table: Physical,
    kind: &str,
    slots: usize,
    harm: bool,
) {
    let mut run = Run::new(p, table);
    let original = run.writes();
    let [e] = run.elements() else {
        panic!("expected exactly one {kind}");
    };
    assert_eq!(e.kind, kind);
    let (failed, more) = run.judge(&[THIRD]);
    assert!(more);
    assert_eq!(failed.uncharged, BTreeSet::from([THIRD]));
    assert_eq!(run.elements()[0].state, "unattributed");
    let control = run.writes();
    assert_eq!(original.len(), control.len() + slots);
    let (rollback, more) = run.judge(if harm { &[] } else { &[THIRD] });
    assert!(more);
    let evidence = rollback.isolation.unwrap();
    assert_eq!(
        evidence.get("not_caused"),
        Some(&keys(&if harm { BTreeSet::new() } else { BTreeSet::from([THIRD]) }))
    );
    assert_eq!(run.writes(), original);
    let (solo, more) = run.judge(&[THIRD]);
    assert_eq!(more, harm);
    let trial = &run.elements()[0];
    assert_eq!(trial.reapplied, 1);
    assert_eq!(trial.isolation.as_ref().unwrap().control, Some((3, Digest([3; 32]))));
    assert!(solo.uncharged.is_empty());
    if harm {
        assert_eq!(trial.state, "refuted");
        assert_eq!(trial.harmed, BTreeSet::from([THIRD]));
        assert_eq!(run.writes(), control);
        assert!(!run.judge(&[]).1);
    } else {
        assert_eq!(trial.state, "accepted");
        assert!(trial.harmed.is_empty());
        assert_eq!(run.writes(), original);
    }
}

fn pairs(n: usize, pin: bool) -> (Run, Vec<Site>) {
    pairs_from(0, n, pin)
}

fn pairs_from(first: usize, n: usize, pin: bool) -> (Run, Vec<Site>) {
    let mut sweep = Sweep::default();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let table = Physical::default();
    let origin = |i: usize| site(b"/reader", 10 * i as u64, 10 * i as u64 + 1);
    for i in 0..=n {
        sweep.proposals.observe(origin(i), &[Digest([i as u8; 32])], Reason::None);
    }
    let mut p = sweep.finish(&Offers::default(), &ContestTally::default());
    if pin {
        p.trace.ledger.audit.propose(
            1,
            &Source::Site(origin(n)),
            "hard_pin",
            &BTreeSet::from([KEY]),
            &BTreeSet::from([KEY]),
            &Value::Null,
            &table,
            &p.ladders,
        );
    }
    let mut slots = Vec::new();
    for i in first..n {
        let at = origin(i);
        let pair = blame::directives::Split {
            end: 10 * i as u64 + 3,
            key: Digest([i as u8; 32]),
            path: rule.from.clone(),
        };
        let slot = pair.try_pair(&at, &mut p.ladders, &rule).unwrap();
        p.trace.ledger.audit.nomination(1, &at, &slot, "directive_pair", &table, &p.ladders);
        p.paired.insert(slot.clone());
        slots.push(slot);
    }
    let mut run = Run::new(p, table);
    if pin {
        run.pins.insert(KEY);
    }
    (run, slots)
}

#[test]
fn wp523_directive_twins_replay_the_exact_pair() {
    for harm in [false, true] {
        let (run, _) = pairs(1, false);
        twin(run.p, run.table, "directive_pair", 1, harm);
    }
}

#[test]
fn wp523_five_elements_one_or_two_harmful_and_linked_excess() {
    for (pin, bad, expected) in [(false, vec![4], 7), (false, vec![0, 4], 9), (true, vec![3], 5)] {
        for reverse in [false, true] {
            let (mut run, slots) = pairs(5 - usize::from(pin), pin);
            run.reverse = reverse;
            let mut comparisons = 0;
            for step in 0..16 {
                let writes = run.writes();
                let mut rejected = vec![];
                if bad.iter().any(|&idx| writes.contains_key(&slots[idx])) {
                    rejected.push(THIRD);
                }
                if run.pins.contains(&KEY) {
                    rejected.push(OTHER);
                }
                let (pass, more) = run.judge(&rejected);
                let stage = pass.isolation.unwrap();
                if step == 0 {
                    assert_eq!(pass.uncharged, BTreeSet::from([THIRD]));
                    assert!(run.elements().iter().all(|e| e.state != "accepted"));
                } else if stage.get("stage").unwrap().as_str() != Some("restored") {
                    comparisons += 1;
                }
                if !more {
                    break;
                }
            }
            assert!(run.p.trace.isolation.is_none());
            assert_eq!(comparisons, expected);
            assert!(run.pins.is_empty());
            if pin {
                let linked = &run.elements()[0];
                assert_eq!(linked.state, "reverted");
                assert_eq!(linked.harmed, BTreeSet::from([OTHER]));
                assert_eq!(linked.reapplied, 0);
            }
            for (i, slot) in slots.iter().enumerate() {
                let e = &run.elements()[i + usize::from(pin)];
                assert_eq!(run.writes().contains_key(slot), !bad.contains(&i));
                if bad.contains(&i) {
                    assert_eq!(e.state, "refuted");
                    assert_eq!(e.harmed, BTreeSet::from([THIRD]));
                } else {
                    assert_eq!(e.state, "accepted");
                }
            }
        }
    }
}

#[test]
fn wp523_interaction_advances_control_and_publishes_only_first() {
    for reverse in [false, true] {
        let (mut run, slots) = pairs(2, false);
        run.reverse = reverse;
        let original = run.writes();
        // Establish that each exact edit is clean against the empty control.
        // The second edit is only harmful on the advanced control.
        for (i, slot) in slots.iter().enumerate() {
            let (mut solo, _) = pairs_from(i, i + 1, false);
            solo.reverse = reverse;
            assert_eq!(solo.writes(), BTreeMap::from([(slot.clone(), original[slot].clone())]));
            assert!(!solo.judge(&[]).1);
            assert_eq!(solo.elements()[0].state, "accepted");
        }
        let mut seen = Vec::new();
        for _ in 0..6 {
            let writes = run.writes();
            let present = [writes.contains_key(&slots[0]), writes.contains_key(&slots[1])];
            seen.push(present);
            let failed = present == [true, true];
            if !run.judge(if failed { &[THIRD] } else { &[] }).1 {
                break;
            }
        }
        assert_eq!(
            seen,
            [[true, true], [false, false], [true, false], [true, true], [true, false]]
        );
        assert_eq!(run.writes(), BTreeMap::from([(slots[0].clone(), original[&slots[0]].clone())]));
        assert_eq!(run.elements()[0].state, "accepted");
        let second = &run.elements()[1];
        assert_eq!(second.state, "refuted");
        assert_eq!(second.isolation.as_ref().unwrap().since, [0]);
        assert_eq!(second.harmed, BTreeSet::from([THIRD]));
    }
}

#[test]
fn wp523_pin_twins_require_the_original_planned_choices() {
    for changed in [false, true] {
        let (mut run, _) = pairs(0, true);
        let at = site(b"/reader", 0, 1);
        run.p.ladders.sites.get_mut(&at).unwrap().subjects.insert(KEY);
        assert!(run.judge(&[THIRD]).1);
        assert!(run.pins.is_empty());
        // Simulate a plan which no longer offers the affected slot on
        // reapplication. No other key can supply the missing write.
        if changed {
            run.p.ladders.sites.remove(&at);
        }
        assert!(run.judge(&[]).1);
        if changed {
            let e = &run.elements()[0];
            assert_eq!(e.state, "unavailable");
            assert_eq!(e.isolation.as_ref().unwrap().state, "projection_changed");
            assert_eq!(run.p.trace.replacement, Some(BTreeSet::new()));
        } else {
            assert_eq!(run.pins, BTreeSet::from([KEY]));
            assert!(!run.judge(&[]).1);
            assert_eq!(run.elements()[0].state, "accepted");
        }
    }
}

#[test]
fn wp523_solo_restores_control_before_the_next_write() {
    let (mut run, slots) = pairs(2, false);
    let original = run.writes();
    assert!(run.judge(&[THIRD]).1);
    assert!(run.judge(&[]).1);
    assert_eq!(run.writes(), BTreeMap::from([(slots[0].clone(), original[&slots[0]].clone())]));
    // The rejected first trial must not be carried as an extra edit
    // into the second solo, even on the same map.
    assert!(run.judge(&[THIRD]).1);
    assert_eq!(run.writes(), BTreeMap::from([(slots[1].clone(), original[&slots[1]].clone())]));
    assert_eq!(run.p.trace.ledger.audit.pending, [1]);
    assert!(!run.judge(&[]).1);
    assert_eq!(run.elements()[0].state, "refuted");
    assert_eq!(run.elements()[1].state, "accepted");
}

#[test]
fn wp523_stale_slot_does_not_discard_its_sibling() {
    let (mut run, slots) = pairs(4, false);
    assert!(run.judge(&[THIRD]).1);
    run.p.ladders.sites.get_mut(&slots[0]).unwrap().subjects.insert(KEY);
    assert!(run.judge(&[]).1);
    assert_eq!(run.elements()[0].state, "unavailable");
    assert_eq!(run.p.trace.ledger.audit.pending, [1]);
    assert_eq!(run.writes().keys().collect::<Vec<_>>(), [&slots[1]]);
    assert!(run.judge(&[]).1);
    assert!(!run.judge(&[]).1);
    assert!(run.elements()[1..].iter().all(|e| e.state == "accepted"));
}

#[test]
fn wp523_fresh_spelling_advances_the_control_before_the_next_solo() {
    use slip_reduce::ladder::{Piece, Proposal};
    let (mut run, slots) = pairs(4, false);
    let at = site(b"/fresh", 5, 6);
    let mut props = Proposals::default();
    props.add(Proposal {
        site: at.clone(),
        rungs: [b'a', b'b']
            .into_iter()
            .map(|c| (0, Rung::replace(vec![Piece::Literal(vec![c])])))
            .collect(),
        subjects: vec![KEY],
        unit: vec![],
    });
    run.p.ladders.sites.extend(props.reduce(|_, _| Base { rank: u32::MAX, start: false }).sites);
    let initial = run.writes()[&at].clone();
    assert!(run.judge(&[THIRD]).1); // rollback
    assert!(run.judge(&[]).1); // [0,1]
    assert!(run.judge(&[THIRD]).1); // split, try [2,3]
    assert_eq!(run.p.trace.ledger.audit.pending, [2, 3]);
    assert!(run.judge_at(&[], Some(at.clone())).1);
    assert!(run.p.trace.ledger.audit.pending.is_empty());
    let stepped = run.writes()[&at].clone();
    assert_ne!(initial, stepped);
    assert!(!run.writes().contains_key(&slots[0]));
    let (turn, more) = run.judge(&[]);
    assert!(more);
    assert_eq!(turn.isolation.unwrap().get("stage").unwrap().as_str(), Some("fresh_turn"));
    assert_eq!(run.p.trace.ledger.audit.pending, [0]);
    assert_eq!(run.writes()[&at], stepped);
    assert!(run.judge(&[THIRD]).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [1]);
    assert_eq!(run.writes()[&at], stepped);
    assert!(!run.judge(&[]).1);
    assert_eq!(run.elements()[0].state, "refuted");
    assert!(run.elements()[1..].iter().all(|e| e.state == "accepted"));
}

#[test]
fn wp534_isolated_new_diagnostic_requires_a_measured_difference() {
    for (rows, harm) in [
        (&["a", "b"][..], false),
        (&["a"][..], false),
        (&["a", "b", "c"][..], true),
        (&["b", "b"][..], true),
    ] {
        let (mut run, _) = pairs(1, false);
        assert!(run.judge_rows(&[THIRD], None, rows).1);
        let (control, more) = run.judge_rows(&[THIRD], None, &["b", "a"]);
        assert!(more);
        let field = |b: &blame::Round, field: &str| {
            b.isolation.as_ref().unwrap().get(field).unwrap().as_array().unwrap().len()
        };
        assert_eq!(field(&control, "not_caused"), usize::from(!harm));
        let (probe, more) = run.judge_rows(&[THIRD], None, rows);
        assert_eq!(field(&probe, "added_evidence"), usize::from(harm));
        assert_eq!(more, harm);
        assert_eq!(run.elements()[0].state, if harm { "refuted" } else { "accepted" });
        assert_eq!(run.elements()[0].harmed.contains(&THIRD), harm);
    }
}

#[test]
fn wp523_accepted_retarget_cannot_restore_an_old_map_over_a_conflicting_pin() {
    use slip_reduce::ladder::{Piece, Proposal};
    let place = site(b"/reader", 10, 16);
    let arg = site(b"/reader", 40, 45);
    let base = |with_pin: bool| {
        let mut proposals = Proposals::default();
        let mut offer = |at: &Site, text: &[u8], key| {
            proposals.add(Proposal {
                site: at.clone(),
                rungs: vec![(1, Rung::replace(vec![Piece::Literal(text.to_vec())]))],
                subjects: vec![key],
                unit: vec![],
            });
        };
        offer(&place, if with_pin { b"::legacy" } else { b"::acme" }, OTHER);
        if with_pin {
            proposals.observe(arg.clone(), &[KEY], Reason::None);
        } else {
            offer(&arg, b"::acme::Value", KEY);
        }
        proposals.reduce(|_, _| Base { rank: u32::MAX, start: false })
    };
    let mut p = Projection { ladders: base(false), ..Projection::default() };
    let Site::Range(r) = &place else { unreachable!() };
    p.ladders.nominations.insert(r.clone(), THIRD);
    let table = Physical::default();
    let audit = &mut p.trace.ledger.audit;
    audit.nomination(1, &place, &place, "directive_retarget", &table, &p.ladders);
    audit.propose(
        1,
        &Source::Site(arg.clone()),
        "hard_pin",
        &BTreeSet::from([KEY]),
        &BTreeSet::from([KEY]),
        &Value::Null,
        &table,
        &p.ladders,
    );
    let mut run = Run::new(p, table);
    run.pins.insert(KEY);
    assert!(run.judge(&[THIRD]).1);
    assert!(run.judge(&[]).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [0]);
    assert_eq!(run.p.ladders.nominations.get(r), Some(&THIRD));
    assert_eq!(run.p.ladders.sites[&place].number(), 1);
    // The next pin's map now owns the nominee and has no write for
    // the argument. The driver reduces this map before skip_unavailable.
    let planned = base(true);
    run.next_map = Some(planned.clone());
    assert!(run.judge(&[]).1);
    assert_eq!(run.elements()[0].state, "accepted");
    assert_eq!(run.elements()[1].state, "unavailable");
    assert_eq!(run.p.trace.replacement, Some(BTreeSet::new()));
    assert_eq!(run.p.ladders, planned);
}

#[test]
fn wp534_only_new_unattributed_rows_isolate_the_current_writes() {
    for reverse in [false, true] {
        let (mut run, slots) = pairs(2, false);
        run.reverse = reverse;
        let before = run.p.trace.ledger.previous.as_mut().unwrap();
        before.accepted.remove(&THIRD);
        before.rejected.insert(THIRD);
        let mut comparisons = 0;
        for _ in 0..6 {
            let bad = run.writes().contains_key(&slots[1]);
            let rows: &[&str] = if bad { &["ambiguous"] } else { &[] };
            let (pass, more) = run.judge_rows(&[THIRD], None, rows);
            assert!(pass.newly_rejected.is_empty());
            let row = pass.isolation.unwrap();
            assert_eq!(row.get("cause").unwrap().as_str(), Some("unattributed_new_diagnostic"));
            assert_eq!(row.get("diagnostic_readers"), Some(&keys(&BTreeSet::from([THIRD]))));
            if matches!(row.get("stage").unwrap().as_str(), Some("control" | "accepted" | "harm")) {
                comparisons += 1;
            }
            assert_eq!(row.get("diagnostic_comparisons"), Some(&json_u64(comparisons)));
            if !more {
                break;
            }
        }
        assert_eq!(comparisons, 3);
        assert_eq!(run.elements()[0].state, "accepted");
        assert_eq!(run.elements()[1].state, "refuted");
        assert_eq!(run.elements()[1].harmed, BTreeSet::from([THIRD]));
        assert!(run.writes().contains_key(&slots[0]));
        assert!(!run.writes().contains_key(&slots[1]));
    }
}

#[test]
fn wp534_repeated_diagnostic_requires_an_additional_occurrence() {
    for extra in [false, true] {
        let (mut run, _) = pairs(1, false);
        let pending = std::mem::take(&mut run.p.trace.ledger.audit.pending);
        assert!(!run.judge_rows(&[THIRD], None, &["earlier"]).1);
        run.p.trace.ledger.audit.pending = pending;
        let rows: &[&str] = if extra { &["earlier", "earlier"] } else { &["earlier"] };
        let (pass, more) = run.judge_rows(&[THIRD], None, rows);
        assert_eq!(more, extra);
        assert_eq!(pass.isolation.is_some(), extra);
        assert_eq!(run.elements()[0].state, if extra { "unattributed" } else { "accepted" });
    }
}
mod rollback;

#[test]
fn wp541_isolation_uses_the_accepted_sibling_as_control_for_the_next_pair() {
    let (mut run, slots) = pairs(2, false);
    let ([mut track], mut file) = super::super::tests::wp541::retry_inputs();
    track.observer = THIRD;
    track.inputs = BTreeSet::from([b"/reader".to_vec()]);
    file.path = b"/reader".to_vec();
    run.tracks.push(track);
    // Neither change hurts alone. After the first half advances the
    // control, the second loses when applied on top of it.
    run.files.push(file.clone());
    assert!(run.judge(&[THIRD]).1);
    run.files.clear();
    assert!(run.judge(&[]).1);
    assert_eq!(run.writes().keys().collect::<Vec<_>>(), [&slots[0]]);
    file.post.content = KEY;
    run.files.push(file.clone());
    assert!(run.judge(&[]).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [1]);
    run.files[0].post.content = OTHER;
    assert!(run.judge(&[THIRD]).1);
    assert_eq!(run.elements()[1].state, "refuted");
    let audit = &mut run.p.trace.ledger.audit;
    assert!(!audit.owners.eligible(&audit.elements[1]), "the losing image cannot advance");
    audit.control_inputs(&run.tracks, &[file]);
    assert!(!audit.owners.eligible(&audit.elements[1]), "same accepted sibling");
    audit.control_inputs(&run.tracks, &[]);
    assert!(audit.owners.eligible(&audit.elements[1]), "the sibling left the control");
}
