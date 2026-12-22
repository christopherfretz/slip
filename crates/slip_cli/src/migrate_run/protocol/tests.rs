//! WP-550 B.1–B.8. File bytes and the oracle are independent of requested
//! delta ids. Each bit is one physical write in a complete projected image.
use super::*;
use std::convert::Infallible;

fn digest(n: u32) -> Digest {
    let mut bytes = [0; 32];
    bytes[..4].copy_from_slice(&n.to_le_bytes());
    bytes
}
fn insert(bit: u8) -> Delta {
    Delta::Insert { kind: "import", anchor: [bit; 32], text: [bit; 32] }
}
fn unit(bit: u8) -> Unit {
    Unit::one(insert(bit))
}
fn flag(delta: &Delta) -> u32 {
    match delta {
        Delta::Insert { anchor, .. } => 1 << anchor[0],
        Delta::Step { site, .. } => 1 << site[0],
        Delta::Withdraw { target } => flag(target),
    }
}
fn reader(accepted: bool, file: u8, row: u32) -> Reader {
    Reader {
        accepted,
        inputs: Rc::new(BTreeSet::from([vec![file]])),
        rows: Readers::from([digest(row)]),
        ..Reader::default()
    }
}
type Answers = BTreeMap<Digest, Reader>;
fn one(answer: Reader) -> Answers {
    BTreeMap::from([(digest(0), answer)])
}

#[derive(Debug)]
struct Image {
    bits: u32,
    files: Files,
    id: ImageId,
}

type TestControl = Control<Image, u32>;
struct Lab {
    oracle: Box<dyn Fn(u32) -> Answers>,
    offers: Vec<Vec<Unit>>,
    files: [u8; 32],
    retreat: Option<u32>,
    soft: Vec<Unit>,
    site_queries: usize,
    file_bits: BTreeMap<Digest, u32>,
    refused: bool,
    retry_answer: Option<Retry<u32>>,
    gate_block: Option<u32>,
    changed_after: Option<ImageId>,
    compounds: Option<Unit>,
    seen: Vec<(u32, Answers, BTreeSet<UnitId>)>,
    judged: Vec<ImageId>,
    discovered: BTreeMap<usize, Digest>,
}

impl Lab {
    fn new(oracle: impl Fn(u32) -> Answers + 'static, offers: Vec<Vec<Unit>>) -> Self {
        Self {
            oracle: Box::new(oracle),
            offers,
            files: [0; 32],
            retreat: None,
            soft: vec![],
            site_queries: 0,
            file_bits: BTreeMap::new(),
            refused: false,
            retry_answer: None,
            gate_block: None,
            changed_after: None,
            compounds: None,
            seen: vec![],
            judged: vec![],
            discovered: BTreeMap::new(),
        }
    }
    fn image(&self, bits: u32) -> Image {
        let mut files = BTreeMap::<Vec<u8>, u32>::new();
        for (bit, path) in self.files.iter().enumerate() {
            if bits & (1 << bit) != 0 {
                *files.entry(vec![*path]).or_default() |= 1 << bit;
            }
        }
        let id = ImageId { plan: digest(0), overlay: digest(bits), declared: digest(0) };
        Image { bits, files: files.into_iter().map(|(k, b)| (k, digest(b))).collect(), id }
    }
    fn go(&mut self) -> Outcome<Image, u32> {
        run(self, self.image(0), (self.oracle)(0).into_keys().collect(), 100, 1).unwrap()
    }
}

impl Driver for Lab {
    type Image = Image;
    type Evidence = u32;
    type Error = Infallible;
    fn identity(&self, i: &Image) -> ImageId {
        if self.judged.contains(&i.id)
            && let Some(id) = self.changed_after
        {
            return id;
        }
        i.id
    }
    fn files<'a>(&self, i: &'a Image) -> &'a Files {
        &i.files
    }
    fn judge(&mut self, i: &Image) -> Result<Judgment<u32>, Infallible> {
        let declared =
            self.discovered.get(&(self.judged.len() + 1)).copied().unwrap_or(i.id.declared);
        let actual = ImageId { declared, ..i.id };
        assert!(!self.judged.contains(&actual), "image judged twice");
        self.judged.push(actual);
        Ok(Judgment { evidence: i.bits, readers: (self.oracle)(i.bits) })
    }
    fn judged_id(&self, original: ImageId, answer: &Judgment<u32>) -> ImageId {
        if answer.evidence == u32::MAX {
            return ImageId { declared: digest(41), ..original };
        }
        let Some(&declared) = self.discovered.get(&self.judged.len()) else { return original };
        // Only the declared set can change on a discovery comparison.
        ImageId { plan: digest(99), overlay: digest(88), declared }
    }
    fn gate(&self, answer: &Judgment<u32>) -> bool {
        self.gate_block != Some(answer.evidence)
    }
    fn retry(
        &mut self,
        image: &Image,
        id: Digest,
        answer: &Judgment<u32>,
    ) -> Result<Retry<u32>, Infallible> {
        assert_eq!(answer.evidence, image.bits);
        assert!(!answer.readers[&id].accepted);
        Ok(self.retry_answer.take().expect("only one reader check was requested"))
    }
    fn propose(&mut self, c: &TestControl, _: &Ledger) -> Result<Vec<Unit>, Infallible> {
        assert!(self.judged.contains(&c.id));
        assert_eq!(c.image.id.overlay, c.id.overlay);
        assert_eq!(c.image.id.plan, c.id.plan);
        assert_eq!(c.judgment.evidence, c.image.bits);
        self.seen.push((c.image.bits, c.judgment.readers.clone(), c.accepted.clone()));
        Ok(self.offers.get(self.seen.len() - 1).cloned().unwrap_or_default())
    }
    fn project(&mut self, c: &TestControl, units: &[Unit]) -> Result<Option<Image>, Infallible> {
        let mut bits = c.image.bits;
        for d in units.iter().flat_map(|u| &u.deltas) {
            match d {
                Delta::Withdraw { .. } => bits &= !flag(d),
                Delta::Step { write, .. } if *write == digest(0) => bits &= !flag(d),
                _ => bits |= flag(d),
            }
        }
        Ok((!self.refused).then(|| self.image(bits)))
    }
    fn site_retreat(&mut self, _: &TestControl) -> Vec<Unit> {
        self.site_queries += 1;
        self.soft.clone()
    }
    fn retreat(
        &mut self,
        c: &TestControl,
        sites: &[Unit],
        readers: &Readers,
    ) -> Result<Option<Image>, Infallible> {
        if !self.file_bits.is_empty() || readers.is_empty() {
            let mut bits = c.image.bits;
            for d in sites.iter().flat_map(|u| &u.deltas) {
                bits |= flag(d);
            }
            for reader in readers {
                bits |= self.file_bits[reader];
            }
            return Ok(Some(self.image(bits)));
        }
        Ok(self.retreat.map(|n| self.image(n)))
    }
    fn compound(
        &mut self,
        _: &TestControl,
        _: &Unit,
        regression: &Answers,
    ) -> Result<Option<Unit>, Infallible> {
        assert!(regression.values().all(|r| !r.accepted));
        Ok(self.compounds.clone())
    }
}

#[test]
fn wp550_many_regressions_restore_every_unit_and_only_control_rows_propose() {
    let mut lab = Lab::new(
        |bits| (0..24).map(|i| (digest(i), reader(bits != 3, 0, bits))).collect(),
        vec![vec![unit(0)], vec![unit(1)]],
    );
    let out = lab.go();
    assert_eq!(out.stop, Stop::Published);
    assert_eq!(out.judgments, 3);
    assert_eq!(out.generations[1].trials[0].exact.len(), 24);
    assert_eq!(lab.seen[1], lab.seen[2]);
    let c = out.control.unwrap();
    assert_eq!(c.accepted, BTreeSet::from([unit(0).deltas]));
    assert_eq!(c.image.bits, 1);
    assert_eq!(c.id, lab.judged[1]);
    assert_eq!(Rc::try_unwrap(c.judgment).unwrap().readers, (lab.oracle)(1));
}

#[test]
fn wp550_difference_uses_real_bytes_including_restoration_to_base() {
    // The anchor of bit 1 suggests file 1. It actually writes file 0.
    // Bit 0 is the converse. Restoring bit 1 to base must still count.
    let mut lab = Lab::new(
        |bits| one(reader(bits & 2 != 0, 0, bits)),
        vec![vec![unit(0), Unit::one(Delta::Step { site: [1; 32], write: digest(0) })]],
    );
    lab.files[0] = 1;
    let out = run(
        &mut lab,
        Image {
            bits: 2,
            files: Files::from([(vec![0], digest(2))]),
            id: ImageId { plan: digest(0), overlay: digest(2), declared: digest(0) },
        },
        Readers::from([digest(0)]),
        40,
        6,
    )
    .unwrap();
    let charge = &out.generations[0].trials[0];
    let target =
        out.generations[0].proposed.iter().find(|u| !u.deltas.contains(&insert(0))).unwrap();
    assert_eq!(charge.suspects[&digest(0)], BTreeSet::from([target.deltas.clone()]));
    assert_eq!(charge.exact[&digest(0)], target.deltas);
    assert_eq!(out.control.unwrap().image.bits, 3);
}

#[test]
fn wp550_independent_imports_and_exact_reader_only() {
    for harm in [0, 1 << 7] {
        let mut lab = Lab::new(
            move |bits| {
                (0..26)
                    .map(|i| (digest(i), reader(harm & bits & (1 << i) == 0, i as u8, 0)))
                    .collect()
            },
            vec![(0..26).map(unit).collect()],
        );
        lab.files = std::array::from_fn(|i| i as u8);
        let out = lab.go();
        assert_eq!(out.stop, Stop::Published);
        assert_eq!(out.judgments, if harm == 0 { 2 } else { 3 });
        assert_eq!(out.control.unwrap().image.bits, ((1 << 26) - 1) ^ harm);
        if harm != 0 {
            assert_eq!(
                out.generations[0].trials[0].exact,
                BTreeMap::from([(digest(7), unit(7).deltas)])
            );
        }
    }
}

#[test]
fn wp550_two_harmful_only_together_reuse_the_failed_whole_after_accepting_a() {
    let mut lab = Lab::new(|bits| one(reader(bits != 3, 0, bits)), vec![vec![unit(1), unit(0)]]);
    let out = lab.go();
    assert_eq!(out.judgments, 3);
    assert_eq!(out.reuses, 1);
    let trials = &out.generations[0].trials;
    assert_eq!(trials[0].suspects[&digest(0)].len(), 2);
    assert!(trials[0].exact.is_empty());
    assert!(trials[2].reused);
    assert_eq!(trials[2].exact[&digest(0)], unit(1).deltas);
    assert!(out.ledger.history.contains(&(
        unit(1).deltas,
        Decision::Refuted { control: lab.judged[2], readers: Readers::from([digest(0)]) }
    )));
    assert_eq!(out.control.unwrap().image.bits, 1);
}

#[test]
fn wp550_b8_generation_bound_over_harm_subsets() {
    for n in 1_u8..=8 {
        for mask in 0_u32..(1 << n) {
            let mut lab = Lab::new(
                move |bits| one(reader(bits & mask == 0, 0, 0)),
                vec![(0..n).rev().map(unit).collect()],
            );
            let out = lab.go();
            let g = &out.generations[0];
            let exact = g.trials.iter().filter(|t| !t.exact.is_empty()).count() as u64;
            let depth = u64::from(n.next_power_of_two().ilog2());
            assert!(
                g.judgments <= 1 + exact + 2 * u64::from(mask.count_ones()) * depth,
                "{n} {mask}"
            );
            assert_eq!(out.control.unwrap().image.bits, ((1 << n) - 1) ^ mask);
            assert_eq!(out.generations.len(), 1);
        }
    }
}

#[test]
fn wp550_missing_verdict_is_rejected_and_no_proposal_spends_nothing() {
    let mut lab = Lab::new(|_| Answers::new(), vec![]);
    let out = run(
        &mut lab,
        Image {
            bits: 0,
            files: Files::new(),
            id: ImageId { plan: digest(0), overlay: digest(0), declared: digest(0) },
        },
        Readers::from([digest(0)]),
        40,
        6,
    )
    .unwrap();
    assert_eq!(out.stop, Stop::Rejected);
    assert_eq!(out.failure_readers, Readers::from([digest(0)]));
    assert_eq!(out.forward_stop, "nothing_to_propose");
    assert!(out.generations.is_empty());
    assert_eq!(out.judgments, 1);
}

#[test]
fn wp550_unexplained_regression_reruns_that_reader_once_or_stops() {
    for fixed in [false, true] {
        let mut lab = Lab::new(|bits| one(reader(bits == 0, 2, 0)), vec![vec![unit(1)]]);
        lab.retry_answer = Some(if fixed {
            Retry::Reconciled { reader: reader(true, 2, 0), evidence: 2 }
        } else {
            Retry::Rejected
        });
        let out = lab.go();
        assert_eq!(out.reader_retries, 1);
        assert_eq!(out.judgments, 2);
        assert_eq!(lab.judged.len(), 2);
        assert_eq!(out.stop, Stop::Published);
        assert_eq!(
            out.forward_stop,
            if fixed { "nothing_to_propose" } else { "regression_without_difference" }
        );
        assert!(out.failure_readers.is_empty());
        assert_eq!(out.control.unwrap().image.bits, if fixed { 2 } else { 0 });
    }
}

#[test]
fn wp550_reserve_always_keeps_the_last_judgment_for_withdrawal() {
    for (budget, reserve) in [(2, 0), (2, 1), (7, 6)] {
        let mut lab = Lab::new(|bits| one(reader(bits == 2, 0, bits)), vec![vec![unit(0)]]);
        lab.retreat = Some(2);
        let first = lab.image(0);
        let out = run(&mut lab, first, Readers::from([digest(0)]), budget, reserve).unwrap();
        assert_eq!(out.stop, Stop::Published);
        assert_eq!(out.judgments, 2);
        assert!(lab.seen.is_empty());
        assert_eq!(out.forward_stop, "reserve");
        assert_eq!(out.control.unwrap().judgment.evidence, 2);
    }
}

#[test]
#[should_panic(expected = "control regressed")]
fn wp550_injected_regression_trips_the_commit_invariant() {
    let lab = Lab::new(|n| one(reader(n == 0, 0, n)), vec![]);
    let answer = |n| Rc::new(Judgment { evidence: n, readers: (lab.oracle)(n) });
    let mut c = Control {
        image: lab.image(0),
        id: lab.image(0).id,
        judgment: answer(0),
        accepted: BTreeSet::new(),
    };
    search::replace(&mut c, lab.image(1), lab.image(1).id, answer(1));
}

#[test]
fn wp550_atomic_pair_changes_rejected_rows_but_never_regresses_a_reader() {
    let mut pair = Unit::new([insert(0), Delta::Step { site: [1; 32], write: digest(9) }]);
    pair.requesters.insert(digest(0), Readers::from([digest(0)]));
    for harm in [false, true] {
        let mut lab = Lab::new(
            move |bits| {
                let mut changed = reader(false, 0, bits);
                changed.untargeted.insert(digest(bits));
                BTreeMap::from([
                    (digest(0), changed),
                    (digest(1), reader(!harm || bits == 0, 0, 0)),
                ])
            },
            vec![vec![pair.clone()]],
        );
        let out = lab.go();
        let g = &out.generations[0];
        assert_eq!(g.trials[0].changed, Readers::from([digest(0)]));
        assert_eq!(g.untargeted, u64::from(!harm));
        assert_eq!(out.judgments, 2);
        assert_eq!(out.generations.len(), 1);
        assert_eq!(out.stop, Stop::Rejected);
        assert_eq!(out.failure_readers, Readers::from([digest(0)]));
        assert_eq!(out.control.unwrap().image.bits, if harm { 0 } else { 3 });
        if harm {
            assert_eq!(g.trials[0].exact[&digest(1)], pair.deltas);
        }
    }
}

#[test]
fn wp550_g4_ineffective_insert_gets_a_judged_withdrawal() {
    let mut proposal = unit(0);
    proposal.requesters.insert(digest(0), Readers::from([digest(7)]));
    for needed in [false, true] {
        let mut lab = Lab::new(
            move |bits| {
                BTreeMap::from([
                    (digest(0), reader(false, 0, 7)),
                    (digest(1), reader(!needed || bits != 0, 0, 2)),
                ])
            },
            vec![vec![proposal.clone()]],
        );
        let out = lab.go();
        assert_eq!(out.judgments, 2);
        assert_eq!(out.reuses, 1);
        assert_eq!(
            out.generations[1].proposed[0],
            Unit::one(Delta::Withdraw { target: Box::new(insert(0)) })
        );
        assert_eq!(
            out.ledger.history.contains(&(proposal.deltas.clone(), Decision::Withdrawn)),
            !needed
        );
        let c = out.control.unwrap();
        assert_eq!(c.accepted.contains(&proposal.deltas), needed);
        assert_eq!(c.image.bits, u32::from(needed));
    }
}

#[test]
fn wp550_g5_content_allows_one_retry_only_for_a_changed_input() {
    for related in [false, true] {
        let mut repeated = unit(0);
        repeated.requesters.insert(digest(0), Readers::from([digest(333)]));
        let mut lab = Lab::new(
            |bits| one(reader(bits & 1 == 0, 0, bits)),
            vec![
                vec![unit(0)],
                vec![repeated.clone(), unit(1)],
                vec![repeated.clone(), unit(2)],
                vec![repeated],
            ],
        );
        if !related {
            lab.files[1] = 1;
            lab.files[2] = 2;
        }
        let out = lab.go();
        assert_eq!(out.generations[1].proposed, vec![unit(1)]);
        let refuted = out
            .ledger
            .history
            .iter()
            .filter(|(id, d)| *id == unit(0).deltas && matches!(d, Decision::Refuted { .. }))
            .count();
        assert_eq!(refuted, if related { 2 } else { 1 });
        assert_eq!(out.ledger.requesters[&insert(0)][&digest(0)], Readers::from([digest(333)]));
        assert_eq!(out.control.unwrap().image.bits, 6);
    }
}

#[test]
fn wp550_b4_extra_repair_only_with_a_useful_refutation_and_only_once() {
    for (useful, fixed) in [(true, true), (true, false), (false, true)] {
        let mut lab = Lab::new(
            move |bits| {
                BTreeMap::from([
                    (digest(0), reader(useful && bits & 1 != 0, 0, bits)),
                    (digest(1), reader(bits == 0 || fixed && bits == 3, 0, bits)),
                ])
            },
            vec![vec![unit(0)]],
        );
        lab.compounds = Some(unit(1));
        let out = lab.go();
        assert_eq!(out.generations.len(), if useful { 2 } else { 1 });
        if useful {
            assert_eq!(out.generations[1].proposed, vec![Unit::new([insert(0), insert(1)])]);
        }
        assert_eq!(out.stop == Stop::Published, useful && fixed);
        assert_eq!(out.control.unwrap().image.bits, if useful && fixed { 3 } else { 0 });
    }
}

#[test]
fn wp550_duplicate_request_is_one_unit_and_forward_pins_are_never_proposed() {
    let mut a = unit(0);
    let mut b = unit(0);
    a.requesters.insert(digest(0), Readers::from([digest(7)]));
    b.requesters.insert(digest(1), Readers::from([digest(8)]));
    let pin = Unit::one(Delta::Insert { kind: "hard_pin", anchor: digest(2), text: digest(0) });
    let mut lab = Lab::new(|_| one(reader(true, 0, 1)), vec![vec![a, b, pin]]);
    let out = lab.go();
    assert_eq!(out.generations[0].proposed.len(), 1);
    assert_eq!(out.generations[0].proposed[0].requesters.len(), 2);
    assert_eq!(out.control.unwrap().image.bits, 1);
}

#[test]
fn wp550_declined_projection_and_identical_image_are_never_judged_or_retried() {
    let mut lab = Lab::new(|_| one(reader(true, 0, 0)), vec![vec![unit(0)]; 3]);
    lab.refused = true;
    let out = lab.go();
    assert_eq!(out.generations.len(), 1);
    assert_eq!(out.generations[0].trials[0].declined, Some("projection_unavailable"));
    assert_eq!(out.judgments, 1);
    let mut lab = Lab::new(
        |_| one(reader(true, 0, 0)),
        vec![vec![Unit::one(Delta::Step { site: digest(0), write: digest(0) })]; 3],
    );
    let out = lab.go();
    assert_eq!(out.generations[0].trials[0].declined, Some("unchanged"));
    assert_eq!(out.generations.len(), 1);
    assert_eq!(out.judgments, 1);
}

#[test]
fn wp550_withdrawal_rejection_cannot_publish_or_replace_control() {
    let mut lab = Lab::new(
        |bits| {
            BTreeMap::from([
                (digest(0), reader(bits == 1, 0, bits)),
                (digest(1), reader(bits == 0, 0, bits)),
            ])
        },
        vec![],
    );
    lab.retreat = Some(1);
    let out = lab.go();
    assert_eq!(out.judgments, 2);
    assert_eq!(out.stop, Stop::Rejected);
    assert_eq!(out.failure_readers, Readers::from([digest(1)]));
    let trace = report(&out, &Publication::default());
    let trial = trace.get("withdrawal_trial").unwrap();
    assert_eq!(trial.get("control"), trace.get("control"));
    assert_ne!(trial.get("image"), trace.get("control"));
    assert_eq!(trial.get("rejected_after"), trace.get("failure_readers"));
    assert_eq!(array(trial, "rejected_before")[0].as_str(), Some("0".repeat(64).as_str()));
    assert_eq!(out.control.unwrap().image.bits, 0);
}

#[test]
fn wp550_b4_does_not_credit_another_units_improvement_or_stale_rows() {
    for shared in [true, false] {
        // Shared file: the first solo trial helps reader 0 and harms reader 1.
        // By the next generation the accepted second half changed its inputs.
        // Separate files: only the other unit improved reader 0 in the bundle.
        let mut lab = Lab::new(
            move |bits| {
                BTreeMap::from([
                    (
                        digest(0),
                        if shared {
                            reader(bits & 1 != 0, 0, bits)
                        } else {
                            reader(bits & 2 != 0, 1, bits)
                        },
                    ),
                    (digest(1), reader(bits & 1 == 0, 0, bits)),
                ])
            },
            vec![vec![unit(0), unit(1)]],
        );
        if !shared {
            lab.files[1] = 1;
        }
        lab.compounds = Some(unit(2));
        let out = lab.go();
        assert_eq!(out.generations.len(), 1);
        assert_eq!(out.control.unwrap().image.bits, 2);
    }
}

#[test]
fn wp550_e1_uses_plan_and_declared_set_even_with_identical_overlay() {
    for variation in 0..3 {
        let mut lab = Lab::new(|_| one(reader(false, 0, 0)), vec![]);
        let mut first = lab.image(0);
        if variation == 1 {
            first.id.plan = digest(1);
        }
        if variation == 2 {
            first.id.declared = digest(1);
        }
        lab.retreat = Some(0);
        let out = run(&mut lab, first, Readers::from([digest(0)]), 40, 6).unwrap();
        assert_eq!(out.stop, Stop::Rejected);
        assert_eq!(out.reuses, u64::from(variation == 0));
        assert_eq!(out.judgments, if variation == 0 { 1 } else { 2 });
    }
}

#[test]
fn wp550_plan_change_is_declined_before_judgment() {
    let step = Unit::one(Delta::Insert { kind: "co_location", anchor: digest(1), text: digest(1) });
    let mut lab = Lab::new(|_| one(reader(true, 0, 0)), vec![vec![step]]);
    let mut first = lab.image(0);
    first.id.plan = digest(1);
    let out = run(&mut lab, first, Readers::from([digest(0)]), 40, 6).unwrap();
    assert_eq!(out.generations[0].trials[0].declined, Some("plan_changed"));
    assert_eq!(out.judgments, 1);
    assert_eq!(out.control.unwrap().image.bits, 0);
}

#[test]
fn wp550_reserve_during_a_split_keeps_the_last_passing_control() {
    let mut lab = Lab::new(|bits| one(reader(bits != 3, 0, bits)), vec![vec![unit(0), unit(1)]]);
    let first = lab.image(0);
    let out = run(&mut lab, first, Readers::from([digest(0)]), 3, 1).unwrap();
    assert_eq!(out.judgments, 2);
    assert_eq!(out.forward_stop, "reserve");
    assert_eq!(out.stop, Stop::Published);
    let c = out.control.unwrap();
    assert!(c.accepted.is_empty());
    assert_eq!(c.image.bits, 0);
    assert_eq!(
        out.ledger.history.iter().filter(|(_, d)| *d == Decision::Declined("reserve")).count(),
        2
    );
}

fn array<'a>(v: &'a slip_model::json::Value, key: &str) -> &'a [slip_model::json::Value] {
    v.get(key).unwrap().as_array().unwrap()
}

#[test]
fn wp550_trace_links_split_and_exact_refutation_to_their_controls() {
    use slip_model::json::{Value, parse, write_compact};
    let mut lab = Lab::new(|bits| one(reader(bits != 3, 0, bits)), vec![vec![unit(1), unit(0)]]);
    let trace = report(&lab.go(), &Publication::default());
    let encoded = write_compact(&trace).unwrap();
    assert_eq!(trace, parse(encoded.as_bytes()).unwrap());
    assert_eq!(trace.get("stop").unwrap().as_str(), Some("published"));
    assert_eq!(trace.get("judgments"), Some(&Value::Int(3)));
    assert_eq!(trace.get("reuses"), Some(&Value::Int(1)));
    assert!(array(&trace, "states").iter().any(|s| s.as_str() == Some("bisect")));
    let g = &array(&trace, "generations")[0];
    assert_eq!(g.get("judgments"), Some(&Value::Int(2)));
    let proposed = array(g, "proposed");
    let trials = array(g, "trials");
    let a = &proposed[0];
    let b = &proposed[1];
    assert_ne!(a, b);
    assert_eq!(a.as_str().unwrap().len(), 64);
    assert_eq!(array(g, "accepted"), std::slice::from_ref(a));
    assert_eq!(array(&trace, "forward_accepted"), std::slice::from_ref(a));
    assert!(array(g, "rejected").is_empty());
    let split = array(&trials[0], "split");
    assert_eq!(split[0].as_array(), Some(std::slice::from_ref(a)));
    assert_eq!(split[1].as_array(), Some(std::slice::from_ref(b)));
    let r = slip_model::Digest(digest(0)).to_string();
    assert_eq!(array(trials[0].get("suspects").unwrap(), &r), proposed);
    assert_eq!(trials[2].get("exact").unwrap().get(&r), Some(b));
    assert_eq!(trials[2].get("reused"), Some(&Value::Bool(true)));
    assert_eq!(trials[0].get("image"), trials[2].get("image"));
    assert_eq!(trials[1].get("image"), trials[2].get("control"));
    assert_eq!(trials[1].get("image"), g.get("control"));
    assert_eq!(g.get("control"), trace.get("control"));
    let units = array(&trace, "units");
    assert_eq!(units[0].get("id"), Some(a));
    assert_eq!(units[1].get("id"), Some(b));
    assert_eq!(units[1].get("state").unwrap().as_str(), Some("refuted"));
    let last = array(&units[1], "history").last().unwrap();
    assert_eq!(last.get("control"), g.get("control"));
    assert_eq!(array(last, "readers"), &[Value::Str(r)]);
}

#[test]
fn wp550_trace_unit_id_tracks_only_canonical_delta_content() {
    let site = digest(1);
    let step = Delta::Step { site, write: digest(2) };
    let id = |mut u: Unit| {
        u.requesters.insert(digest(0), Readers::from([digest(11)]));
        let mut lab = Lab::new(|_| one(reader(true, 0, 0)), vec![vec![u]]);
        let trace = report(&lab.go(), &Publication::default());
        array(&trace, "units")[0].get("id").unwrap().clone()
    };
    let mut reordered = Unit::new([step.clone(), insert(0)]);
    reordered.requesters.insert(digest(1), Readers::from([digest(12)]));
    let original = id(Unit::new([insert(0), step.clone()]));
    assert_eq!(original, id(reordered));
    assert_ne!(original, id(Unit::new([Delta::Step { site, write: digest(3) }, insert(0)])));
    assert_ne!(
        original,
        id(Unit::new([
            step.clone(),
            Delta::Insert { kind: "forwarder", anchor: digest(0), text: digest(0) }
        ]))
    );
    assert_ne!(
        original,
        id(Unit::new([
            step.clone(),
            Delta::Insert { kind: "import", anchor: digest(0), text: digest(9) }
        ]))
    );
    assert_ne!(
        original,
        id(Unit::new([
            step.clone(),
            Delta::Insert { kind: "import", anchor: digest(3), text: digest(0) }
        ]))
    );
    assert_ne!(original, id(Unit::one(step)));
}

#[test]
fn wp550_trace_generations_keep_their_own_accepted_set_and_row_count() {
    use slip_model::json::Value;
    let mut request = unit(0);
    request.requesters.insert(digest(0), Readers::from([digest(6)]));
    let mut lab = Lab::new(
        |bits| {
            let mut r = reader(false, 0, 6);
            r.untargeted.insert(digest(bits));
            one(r)
        },
        vec![vec![request]],
    );
    let trace = report(&lab.go(), &Publication::default());
    let gs = array(&trace, "generations");
    assert_eq!(gs.len(), 2);
    assert_eq!(array(&gs[0], "accepted"), array(&gs[0], "proposed"));
    assert_eq!(gs[0].get("untargeted"), Some(&Value::Int(1)));
    assert!(array(&gs[1], "accepted").is_empty());
    assert_eq!(gs[1].get("untargeted"), Some(&Value::Int(0)));
    assert_eq!(gs[1].get("judgments"), Some(&Value::Int(0)));
    assert_eq!(gs[1].get("rejected"), trace.get("failure_readers"));
    let entries = array(&trace, "units");
    assert_eq!(entries[0].get("state").unwrap().as_str(), Some("withdrawn"));
    assert_eq!(entries[1].get("forward_state").unwrap().as_str(), Some("accepted"));
    for row in entries {
        assert_eq!(row.get("state").unwrap().as_str(), Some("withdrawn"));
        assert!(row.get("withdrawn_by").is_none());
        assert!(row.get("withdrawal_verify_round").is_none());
    }
    assert!(array(&trace, "accepted_units").is_empty());
    assert_eq!(
        array(&entries[1], "deltas")[0].get("target"),
        Some(&array(&entries[0], "deltas")[0])
    );
    assert_eq!(trace.get("stop").unwrap().as_str(), Some("rejected"));
}

#[test]
fn wp550_e1_discovery_caches_only_the_declaration_actually_judged() {
    for known in [false, true] {
        let mut lab = Lab::new(|_| one(reader(false, 0, 7)), vec![]);
        let mut first = lab.image(0);
        first.id.declared = digest(u32::from(known));
        lab.discovered.insert(1, digest(u32::from(!known)));
        // The terminal projection uses declared 0. In one run this is the
        // judged declaration, in its twin only the preliminary declaration.
        lab.retreat = Some(0);
        let out = run(&mut lab, first, Readers::from([digest(0)]), 40, 6).unwrap();
        assert_eq!(out.reuses, u64::from(known));
        assert_eq!(out.judgments, if known { 1 } else { 2 });
        assert_eq!(out.control.unwrap().id, lab.judged[0]);
    }
}

#[test]
fn wp550_discovery_updates_trial_control_and_retreat_trace() {
    let mut lab = Lab::new(|bits| one(reader(bits == 2, 0, bits)), vec![vec![unit(0)]]);
    lab.discovered = BTreeMap::from([(1, digest(7)), (2, digest(8)), (3, digest(9))]);
    lab.retreat = Some(2);
    let out = lab.go();
    let g = &out.generations[0];
    assert_eq!(g.trials[0].control, Some(lab.judged[0]));
    assert_eq!(g.trials[0].image, Some(lab.judged[1]));
    assert_eq!(g.control, Some(lab.judged[1]));
    assert_eq!(out.stop, Stop::Published);
    assert_eq!(out.control.unwrap().id, lab.judged[2]);
}

#[test]
fn wp551_contradictory_retry_or_changed_declaration_keeps_the_verified_original_control() {
    for reply in
        [Retry::Disagreed, Retry::Reconciled { reader: reader(true, 2, 0), evidence: u32::MAX }]
    {
        let mut lab = Lab::new(|bits| one(reader(bits == 0, 2, 0)), vec![vec![unit(1)]]);
        lab.retry_answer = Some(reply);
        let out = lab.go();
        assert_eq!(out.stop, Stop::Published);
        assert_eq!(out.forward_stop, "reader_retry_disagreed");
        assert_eq!(out.reader_retries, 1);
        assert_eq!(out.judgments, 2);
        assert_eq!(lab.judged.len(), 2);
        assert!(out.failure_readers.is_empty());
        assert_eq!(out.control.as_ref().unwrap().id, lab.judged[0]);
        assert!(out.states.contains(&State::Retreat));
        assert_eq!(out.states.last(), Some(&State::Publish));
    }
}

#[test]
fn wp550_aggregate_gate_failure_never_invents_a_regression_or_a_reader_retry() {
    for clear in [false, true] {
        let mut offers = vec![vec![unit(0)]];
        if clear {
            offers.push(vec![unit(1)]);
        }
        let mut lab = Lab::new(|_| one(reader(true, 2, 0)), offers);
        lab.gate_block = Some(1);
        let out = lab.go();
        assert_eq!(out.stop, if clear { Stop::Published } else { Stop::GateRejected });
        assert_eq!(out.reader_retries, 0);
        assert_eq!(out.judgments, if clear { 3 } else { 2 });
        assert!(out.failure_readers.is_empty());
        assert!(out.generations[0].trials[0].regressed.is_empty());
        assert_eq!(out.states.contains(&State::Publish), clear);
        assert_eq!(out.control.unwrap().image.bits, if clear { 3 } else { 1 });
    }
}

#[test]
fn wp550_withdrawal_cannot_publish_with_a_failed_global_gate() {
    let mut lab = Lab::new(|bits| one(reader(bits == 1, 0, 0)), vec![]);
    lab.retreat = Some(1);
    lab.gate_block = Some(1);
    let out = lab.go();
    assert_eq!(out.stop, Stop::GateRejected);
    assert_eq!(out.stop.as_str(), "gate_rejected");
    assert_eq!(out.judgments, 2);
    assert!(out.failure_readers.is_empty());
    assert!(!out.states.contains(&State::Publish));
    assert_eq!(out.states.last(), Some(&State::Stopped));
}

#[test]
fn wp551_every_forward_stop_tries_the_control_minus_its_rejected_readers() {
    for (answer, reason) in [
        (None, "nothing_to_propose"),
        (Some(Retry::Rejected), "regression_without_difference"),
        (Some(Retry::Disagreed), "reader_retry_disagreed"),
    ] {
        let offers = if answer.is_none() { vec![] } else { vec![vec![unit(1)]] };
        let mut lab = Lab::new(
            |bits| {
                BTreeMap::from([
                    // Only the failed trial breaks the first reader. Its
                    // failure is not a reason to withdraw that reader.
                    (digest(0), reader(bits != 2, 2, 0)),
                    (digest(1), reader(bits == 4, 0, bits)),
                ])
            },
            offers,
        );
        lab.retry_answer = answer;
        lab.retreat = Some(4);
        let out = lab.go();
        assert_eq!(out.forward_stop, reason);
        assert_eq!(out.stop, Stop::Published);
        assert!(out.failure_readers.is_empty());
        let trial = out.withdrawal_trial.unwrap();
        assert_eq!(trial.control, lab.judged[0]);
        assert_eq!(trial.before, Readers::from([digest(1)]));
        assert!(trial.after.is_empty());
        assert_eq!(trial.image, *lab.judged.last().unwrap());
        assert_eq!(out.control.unwrap().id, trial.image);
    }
}

#[test]
fn wp551_reserve_inside_a_split_withdraws_both_readers_in_one_judgment() {
    let mut lab = Lab::new(
        |bits| {
            BTreeMap::from([
                (digest(0), reader(bits != 3, 0, bits)),
                (digest(1), reader(bits == 4, 0, bits)),
                (digest(2), reader(bits == 4, 0, bits)),
            ])
        },
        vec![vec![unit(0), unit(1)]],
    );
    lab.retreat = Some(4);
    let first = lab.image(0);
    let out = run(&mut lab, first, Readers::from([digest(0), digest(1), digest(2)]), 3, 1).unwrap();
    assert!(out.states.contains(&State::Bisect));
    assert_eq!(out.forward_stop, "reserve");
    assert_eq!(out.judgments, 3);
    assert_eq!(out.stop, Stop::Published);
    let trial = out.withdrawal_trial.unwrap();
    assert_eq!(trial.before, Readers::from([digest(1), digest(2)]));
    assert_eq!(trial.control, lab.judged[0]);
    assert_eq!(trial.image, lab.judged[2]);
    assert_eq!(out.control.unwrap().image.bits, 4);
}

#[test]
fn wp551_publication_rechecks_plan_overlay_and_declaration_after_judgment() {
    for withdraw in [false, true] {
        for field in 0..3 {
            let mut lab =
                Lab::new(move |bits| one(reader(!withdraw || bits == 1, 0, bits)), vec![]);
            lab.retreat = Some(1);
            let mut altered = lab.image(u32::from(withdraw)).id;
            match field {
                0 => altered.plan = digest(11),
                1 => altered.overlay = digest(12),
                _ => altered.declared = digest(13),
            }
            lab.changed_after = Some(altered);
            let out = lab.go();
            assert_eq!(out.stop, Stop::GateRejected);
            assert!(!out.states.contains(&State::Publish));
            assert_eq!(out.control.unwrap().id, lab.judged[0]);
        }
    }
}

#[test]
fn wp551_site_before_file_and_last_judgment_for_files() {
    for budget in [2, 3, 40] {
        let mut lab = Lab::new(|bits| one(reader(bits != 0, 0, bits)), vec![]);
        lab.soft = vec![unit(0)];
        lab.file_bits.insert(digest(0), 2);
        let first = lab.image(0);
        let out = run(&mut lab, first, Readers::from([digest(0)]), budget, 6).unwrap();
        assert_eq!(out.stop, Stop::Published);
        assert_eq!(out.judgments, 2);
        assert_eq!(out.withdrawal_trial.is_some(), budget == 2);
        assert_eq!(lab.site_queries, usize::from(budget > 2));
        assert_eq!(out.control.unwrap().image.bits, if budget == 2 { 2 } else { 1 });
    }
}

#[test]
fn wp551_regressing_site_is_isolated_and_file_withdrawal_keeps_the_safe_half() {
    let mut lab = Lab::new(
        |bits| {
            BTreeMap::from([
                (digest(0), reader(bits & 1 != 0, 0, bits)),
                (digest(1), reader(bits & (2 | 8) != 0, 1, bits)),
                (digest(2), reader(bits & 2 == 0, 2, bits)),
            ])
        },
        vec![],
    );
    lab.soft = vec![unit(0), unit(1)];
    lab.file_bits = BTreeMap::from([(digest(0), 4), (digest(1), 8)]);
    let out = lab.go();
    assert_eq!(out.stop, Stop::Published);
    assert_eq!(out.retreat_trials[0].decision, "regression");
    assert_eq!(out.retreat_trials[1].decision, "kept");
    let files = out.retreat_trials.iter().find(|t| t.stage == "file").unwrap();
    assert_eq!(files.files, Readers::from([digest(1)]));
    assert_eq!(files.before, files.files);
    assert_eq!(out.control.unwrap().image.bits, 9);
}

#[test]
fn wp551_shrink_keeps_a_needed_unit_and_returns_a_redundant_one_only_after_judgment() {
    for needed in [true, false] {
        let mut lab = Lab::new(
            move |bits| one(reader(bits & 1 != 0 && (!needed || bits & 2 != 0), 0, bits)),
            vec![],
        );
        lab.soft = vec![unit(0), unit(1)];
        let out = lab.go();
        assert_eq!(out.stop, Stop::Published);
        let trials = &out.retreat_trials;
        assert_eq!(trials[0].stage, "site");
        assert_eq!(trials[1].stage, "shrink");
        assert_eq!(trials[1].decision, "regression");
        assert_eq!(trials[2].decision, if needed { "regression" } else { "kept" });
        assert_eq!(out.judgments, 4);
        let c = out.control.unwrap();
        assert_eq!(c.image.bits, if needed { 3 } else { 1 });
        assert_eq!(c.id, lab.judged[if needed { 1 } else { 3 }]);
    }
}

#[test]
fn wp551_withdrawal_that_regresses_a_reader_with_no_improvement_is_discarded() {
    let mut lab = Lab::new(
        |bits| {
            BTreeMap::from([
                (digest(0), reader(false, 0, bits)),
                (digest(1), reader(bits == 0, 1, bits)),
            ])
        },
        vec![],
    );
    lab.file_bits.insert(digest(0), 1);
    let out = lab.go();
    assert_eq!(out.stop, Stop::Rejected);
    let trial = &out.retreat_trials[0];
    assert_eq!(trial.decision, "regression");
    assert_eq!(trial.before, Readers::from([digest(0)]));
    assert_eq!(trial.after, Readers::from([digest(0), digest(1)]));
    assert_ne!(trial.image, Some(trial.control));
    assert_eq!(out.control.unwrap().id, trial.control);
}

#[test]
fn wp551_whole_file_tier_names_every_reader_and_keeps_no_harmful_subset() {
    let mut lab = Lab::new(
        |bits| {
            BTreeMap::from([
                (digest(0), reader(bits & 1 != 0, 0, bits)),
                (digest(1), reader(bits & 2 != 0, 1, bits)),
                (digest(2), reader(bits & 2 == 0, 2, bits)),
            ])
        },
        vec![],
    );
    lab.file_bits = BTreeMap::from([(digest(0), 1), (digest(1), 2)]);
    let answer = lab.go();
    assert_eq!(answer.stop, Stop::Rejected);
    assert_eq!(answer.control.as_ref().unwrap().image.bits, 0);
    let trace = report(&answer, &Publication::default());
    let rows = array(&trace, "retreat_trials");
    assert_eq!(rows.len(), 3);
    for (row, (count, decision)) in
        rows.iter().zip([(2, "regression"), (1, "kept"), (2, "regression")])
    {
        assert_eq!(array(row, "files").len(), count);
        assert_eq!(row.get("decision").unwrap().as_str(), Some(decision));
    }
    assert_eq!(array(&rows[0], "files"), array(&rows[0], "rejected_before"));
    assert_eq!(rows[1].get("image"), rows[2].get("control"));
}

#[test]
fn wp551_site_split_cannot_spend_the_last_file_judgment() {
    let mut lab = Lab::new(
        |bits| {
            BTreeMap::from([
                (digest(0), reader(bits & 4 != 0, 0, bits)),
                (digest(1), reader(bits & 3 != 3, 1, bits)),
            ])
        },
        vec![],
    );
    lab.soft = vec![unit(0), unit(1)];
    lab.file_bits.insert(digest(0), 4);
    let first = lab.image(0);
    let out = run(&mut lab, first, Readers::from([digest(0), digest(1)]), 4, 6).unwrap();
    assert_eq!(out.stop, Stop::Published);
    assert_eq!(out.judgments, 4);
    assert_eq!(out.retreat_trials[0].decision, "regression");
    assert_eq!(out.retreat_trials[1].decision, "no_improvement");
    assert_eq!(out.retreat_trials[2].stage, "file");
    assert_eq!(out.control.unwrap().image.bits, 4);
}

#[test]
fn wp551_replaced_member_withdraws_the_compound_without_claiming_a_reader_reset() {
    use slip_model::json::Value;
    let pair = Unit::new([insert(0), insert(1)]);
    let mut lab = Lab::new(|_| one(reader(true, 0, 0)), vec![vec![pair]]);
    let outcome = lab.go();
    let live = report(&outcome, &Publication::default());
    assert_eq!(live.get("accepted_count"), Some(&Value::Int(1)));
    let mut image = Publication { verify_round: 17, ..Publication::default() };
    image.absent.insert(insert(1), Readers::new());
    let changed = report(&outcome, &image);
    let [row] = array(&changed, "units") else { panic!() };
    assert_eq!(row.get("forward_state").unwrap().as_str(), Some("accepted"));
    assert_eq!(row.get("state").unwrap().as_str(), Some("withdrawn"));
    assert!(row.get("withdrawn_by").is_none());
    assert!(row.get("withdrawal_verify_round").is_none());
    assert!(array(&changed, "accepted_units").is_empty());
    assert_eq!(live.get("forward_accepted"), changed.get("forward_accepted"));
    image.absent.insert(insert(0), Readers::from([digest(4)]));
    let reset = report(&outcome, &image);
    let [row] = array(&reset, "units") else { panic!() };
    assert_eq!(row.get("withdrawal_verify_round"), Some(&Value::Int(17)));
    assert_eq!(
        array(row, "withdrawn_by"),
        &[Value::Str(slip_model::Digest(digest(4)).to_string())]
    );
}
