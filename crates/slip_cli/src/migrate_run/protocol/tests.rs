//! WP-583. File bytes and the oracle are independent of requested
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

/// What a projection onto these bits gives in place of the ordinary image.
enum Odd {
    Refused,
    OtherPlan,
    Bytes(Vec<(u8, u32)>),
}

type TestControl = Control<Image, u32>;
struct Lab {
    oracle: Box<dyn Fn(u32) -> Answers>,
    offers: Vec<Vec<Unit>>,
    files: [u8; 32],
    refused: bool,
    retry_answer: Option<Retry<u32>>,
    gate_block: Option<u32>,
    changed_after: Option<ImageId>,
    /// The answers to a refuted unit of one delta, of two, and so on.
    compounds: Vec<Unit>,
    odd: BTreeMap<u32, Odd>,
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
            refused: false,
            retry_answer: None,
            gate_block: None,
            changed_after: None,
            compounds: vec![],
            odd: BTreeMap::new(),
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
        run(self, self.image(0), (self.oracle)(0).into_keys().collect(), 100).unwrap()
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
        let mut image = self.image(bits);
        match self.odd.get(&bits) {
            Some(Odd::Refused) => return Ok(None),
            Some(Odd::OtherPlan) => image.id.plan = digest(77),
            Some(Odd::Bytes(files)) => {
                image.files = files.iter().map(|&(path, n)| (vec![path], digest(n))).collect();
            }
            None => (),
        }
        Ok((!self.refused).then_some(image))
    }
    fn compound(
        &mut self,
        _: &TestControl,
        refuted: &Unit,
        regression: &Answers,
    ) -> Result<Option<Unit>, Infallible> {
        assert!(regression.values().all(|r| !r.accepted));
        Ok(self.compounds.get(refuted.deltas.len() - 1).or(self.compounds.last()).cloned())
    }
}

#[test]
fn wp583_many_regressions_restore_every_unit_and_only_control_rows_propose() {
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
fn wp583_difference_uses_real_bytes_including_restoration_to_base() {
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
fn wp583_independent_imports_and_exact_reader_only() {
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
fn wp583_two_harmful_only_together_reuse_the_failed_whole_after_accepting_a() {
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
fn wp583_b8_generation_bound_over_harm_subsets() {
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
fn wp583_missing_verdict_is_rejected_and_no_proposal_spends_nothing() {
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
    )
    .unwrap();
    assert_eq!(out.stop, Stop::Rejected);
    assert_eq!(out.failure_readers, Readers::from([digest(0)]));
    assert_eq!(out.forward_stop, "nothing_to_propose");
    assert!(out.generations.is_empty());
    assert_eq!(out.judgments, 1);
}

#[test]
fn wp583_unexplained_regression_reruns_that_reader_once_and_never_publishes_on_it() {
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
        // The trial may become the control. Its whole judgment still rejected
        // a reader, and a check of that reader alone publishes nothing.
        assert_eq!(out.stop, if fixed { Stop::Rejected } else { Stop::Published });
        assert_eq!(
            out.forward_stop,
            if fixed { "nothing_to_propose" } else { "regression_without_difference" }
        );
        assert_eq!(out.failure_readers.contains(&digest(0)), fixed);
        assert_eq!(out.control.unwrap().image.bits, if fixed { 2 } else { 0 });
    }
}

#[test]
#[should_panic(expected = "control regressed")]
fn wp583_injected_regression_trips_the_commit_invariant() {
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
fn wp583_atomic_pair_changes_rejected_rows_but_never_regresses_a_reader() {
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
fn wp583_g4_ineffective_insert_gets_a_judged_withdrawal() {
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
fn wp583_g5_content_allows_one_retry_only_for_a_changed_input() {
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
fn wp583_b4_extra_repair_only_with_a_useful_refutation_and_only_once() {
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
        lab.compounds = vec![unit(1)];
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
fn wp583_duplicate_request_is_one_unit_and_forward_pins_are_never_proposed() {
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
fn wp583_declined_projection_and_identical_image_are_never_judged_or_retried() {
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
fn wp583_b4_does_not_credit_another_units_improvement_or_stale_rows() {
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
        lab.compounds = vec![unit(2)];
        let out = lab.go();
        assert_eq!(out.generations.len(), 1);
        assert_eq!(out.control.unwrap().image.bits, 2);
    }
}

#[test]
fn wp583_plan_change_is_declined_before_judgment() {
    let step = Unit::one(Delta::Insert { kind: "co_location", anchor: digest(1), text: digest(1) });
    let mut lab = Lab::new(|_| one(reader(true, 0, 0)), vec![vec![step]]);
    let mut first = lab.image(0);
    first.id.plan = digest(1);
    let out = run(&mut lab, first, Readers::from([digest(0)]), 40).unwrap();
    assert_eq!(out.generations[0].trials[0].declined, Some("plan_changed"));
    assert_eq!(out.judgments, 1);
    assert_eq!(out.control.unwrap().image.bits, 0);
}

#[test]
fn wp583_budget_ending_in_a_split_keeps_the_last_passing_control() {
    let mut lab = Lab::new(|bits| one(reader(bits != 3, 0, bits)), vec![vec![unit(0), unit(1)]]);
    let first = lab.image(0);
    let out = run(&mut lab, first, Readers::from([digest(0)]), 2).unwrap();
    assert_eq!(out.judgments, 2);
    assert_eq!(out.forward_stop, "budget");
    assert_eq!(out.stop, Stop::Published);
    let c = out.control.unwrap();
    assert!(c.accepted.is_empty());
    assert_eq!(c.image.bits, 0);
    assert_eq!(
        out.ledger.history.iter().filter(|(_, d)| *d == Decision::Declined("budget")).count(),
        2
    );
}

fn array<'a>(v: &'a slip_model::json::Value, key: &str) -> &'a [slip_model::json::Value] {
    v.get(key).unwrap().as_array().unwrap()
}

#[test]
fn wp583_trace_links_split_and_exact_refutation_to_their_controls() {
    use slip_model::json::{Value, parse, write_compact};
    let mut lab = Lab::new(|bits| one(reader(bits != 3, 0, bits)), vec![vec![unit(1), unit(0)]]);
    let trace = report(&lab.go());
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
fn wp583_trace_unit_id_tracks_only_canonical_delta_content() {
    let site = digest(1);
    let step = Delta::Step { site, write: digest(2) };
    let id = |mut u: Unit| {
        u.requesters.insert(digest(0), Readers::from([digest(11)]));
        let mut lab = Lab::new(|_| one(reader(true, 0, 0)), vec![vec![u]]);
        let trace = report(&lab.go());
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
fn wp583_trace_generations_keep_their_own_accepted_set_and_row_count() {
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
    let trace = report(&lab.go());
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
    assert_eq!(
        array(&entries[1], "deltas")[0].get("target"),
        Some(&array(&entries[0], "deltas")[0])
    );
    assert_eq!(trace.get("stop").unwrap().as_str(), Some("rejected"));
}

#[test]
fn wp583_discovery_updates_trial_and_control_trace() {
    let mut lab = Lab::new(|bits| one(reader(bits == 1, 0, bits)), vec![vec![unit(0)]]);
    lab.discovered = BTreeMap::from([(1, digest(7)), (2, digest(8))]);
    let out = lab.go();
    let g = &out.generations[0];
    assert_eq!(g.trials[0].control, Some(lab.judged[0]));
    assert_eq!(g.trials[0].image, Some(lab.judged[1]));
    assert_eq!(g.control, Some(lab.judged[1]));
    assert_eq!(out.stop, Stop::Published);
    assert_eq!(out.control.unwrap().id, lab.judged[1]);
}

#[test]
fn wp583_contradictory_retry_or_changed_declaration_keeps_the_verified_original_control() {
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
        assert_eq!(out.states.last(), Some(&State::Publish));
    }
}

#[test]
fn wp583_aggregate_gate_failure_never_invents_a_regression_or_a_reader_retry() {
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
fn wp583_publication_rechecks_plan_overlay_and_declaration_after_judgment() {
    for field in 0..3 {
        let mut lab = Lab::new(|bits| one(reader(true, 0, bits)), vec![]);
        let mut altered = lab.image(0).id;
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

/// Two rejected readers change their rows in every trial. That is `changed`
/// and passes. A third reader that such a trial breaks is still a regression.
#[test]
fn wp583_a_chain_of_changed_trials_cannot_hide_another_readers_regression() {
    for breaks_at in 0..4_u32 {
        let mut lab = Lab::new(
            move |bits| {
                BTreeMap::from([
                    (digest(0), reader(false, 0, bits)),
                    (digest(1), reader(false, 0, bits + 100)),
                    (digest(2), reader(bits & (1 << breaks_at) == 0, 0, 0)),
                ])
            },
            (0..4).map(|n| vec![unit(n)]).collect(),
        );
        let out = lab.go();
        let trace = report(&out);
        for (n, g) in out.generations.iter().enumerate() {
            let trial = &g.trials[0];
            assert_eq!(trial.changed, Readers::from([digest(0), digest(1)]));
            let listed = array(&array(&array(&trace, "generations")[n], "trials")[0], "changed");
            assert_eq!(listed.len(), 2);
            let broken = n as u32 == breaks_at;
            assert_eq!(trial.regressed.contains(&digest(2)), broken);
            assert_eq!(g.control == trial.image, !broken);
        }
        assert_eq!(out.control.unwrap().image.bits, 15 ^ (1 << breaks_at));
        // The rows never publish anything: both readers are still rejected.
        assert_eq!(out.stop, Stop::Rejected);
        assert_eq!(out.failure_readers, Readers::from([digest(0), digest(1)]));
    }
}

/// Every verdict table of two readers over four images, offered at once or
/// one by one, under every budget that matters. A trial in which one reader
/// gets worse is never the control, whatever the other one gains.
#[test]
fn wp583_a_trial_in_which_one_reader_gets_worse_is_never_the_control() {
    let verdict = |table: u32, bits: u32, r: u32| table & (1 << (2 * bits + r)) != 0;
    let mut mixed = 0;
    for table in 0..256_u32 {
        for (at_once, budget) in
            [true, false].into_iter().flat_map(|o| (1..=6).map(move |b| (o, b)))
        {
            let mut lab = Lab::new(
                move |bits| {
                    (0..2).map(|r| (digest(r), reader(verdict(table, bits, r), 0, bits))).collect()
                },
                if at_once {
                    vec![vec![unit(0), unit(1)]]
                } else {
                    vec![vec![unit(0)], vec![unit(1)]]
                },
            );
            let first = lab.image(0);
            let set = Readers::from([digest(0), digest(1)]);
            let out = run(&mut lab, first, set, budget).unwrap();
            assert!(out.judgments <= budget);
            let bits_of = |id: ImageId| u32::from(id.overlay[0]);
            let worse = |a: ImageId, b: ImageId| {
                (0..2).any(|r| verdict(table, bits_of(a), r) && !verdict(table, bits_of(b), r))
            };
            let last = out.control.as_ref().unwrap();
            for g in &out.generations {
                for t in &g.trials {
                    let (Some(from), Some(image)) = (t.control, t.image) else { unreachable!() };
                    assert_eq!(!t.regressed.is_empty(), worse(from, image), "{table:08b}");
                    // Each set is exactly its definition. The rows of these
                    // readers differ in every image.
                    let set = |before: bool, after: bool| -> Readers {
                        let at = |r: &u32| {
                            verdict(table, bits_of(from), *r) == before
                                && verdict(table, bits_of(image), *r) == after
                        };
                        if from == image {
                            return Readers::new();
                        }
                        (0..2).filter(at).map(digest).collect()
                    };
                    assert_eq!(t.regressed, set(true, false), "{table:08b}");
                    assert_eq!(t.improved, set(false, true), "{table:08b}");
                    assert_eq!(t.changed, set(false, false), "{table:08b}");
                    assert!(t.suspects.keys().eq(&t.regressed), "{table:08b}");
                    mixed += u32::from(!t.regressed.is_empty() && !t.improved.is_empty());
                }
                for pair in g.trials.windows(2) {
                    let next = pair[1].control.unwrap();
                    let kept =
                        if pair[0].regressed.is_empty() { pair[0].image } else { pair[0].control };
                    assert_eq!(Some(next), kept, "{table:08b}");
                }
            }
            assert!(!worse(lab.image(0).id, last.id), "{table:08b}");
            let whole = (0..2).all(|r| verdict(table, last.image.bits, r));
            assert_eq!(out.stop == Stop::Published, whole, "{table:08b}");
            assert!(lab.judged.contains(&last.id));
        }
    }
    assert!(mixed > 0, "a gain beside a loss was tried");
}

/// A budget that ends at every point of a bisection: five units, every set
/// of harmful ones, a reader each half can fix or break.
#[test]
fn wp583_every_budget_ends_the_search_on_a_control_judged_whole() {
    for harm in 0..32_u32 {
        for cure in [0, 1, 16] {
            let accepts = move |bits: u32| [bits & harm == 0, cure == 0 || bits & cure != 0];
            let mut cut_short = 0;
            for budget in 0..=14 {
                let mut lab = Lab::new(
                    move |bits| {
                        let both = accepts(bits);
                        (0..2).map(|r| (digest(r), reader(both[r as usize], 0, bits))).collect()
                    },
                    vec![(0..5).map(unit).collect()],
                );
                let first = lab.image(0);
                let set = Readers::from([digest(0), digest(1)]);
                let out = run(&mut lab, first, set, budget).unwrap();
                assert!(out.judgments <= budget);
                assert_eq!(out.judgments, lab.judged.len() as u64);
                let Some(control) = out.control else {
                    assert_eq!((budget, out.stop), (0, Stop::BudgetExhausted));
                    continue;
                };
                assert!(lab.judged.contains(&control.id));
                assert_eq!(control.image.bits & harm, 0);
                let whole = accepts(control.image.bits) == [true; 2];
                assert_eq!(out.stop == Stop::Published, whole, "{harm:b} {cure} {budget}");
                if out.forward_stop == "budget" {
                    assert_eq!(whole, out.stop != Stop::BudgetExhausted);
                    cut_short += u32::from(out.states.contains(&State::Bisect));
                }
            }
            assert!(harm.count_ones() < 2 || cut_short > 0, "{harm:b} {cure}");
        }
    }
}

/// A unit whose own projection is refused, or is of another plan, is not
/// exonerated and not convicted.
#[test]
fn wp583_a_unit_without_a_projection_of_its_own_stays_a_suspect_without_proof() {
    for other_plan in [false, true] {
        for shared in [false, true] {
            let mut lab = Lab::new(
                |bits| one(reader(bits & 1 == 0, 0, bits)),
                vec![(0..3).map(unit).collect()],
            );
            // Unit 0 writes file 0, alone or beside unit 1. Unit 2 does not.
            lab.files[1] = u8::from(!shared);
            lab.files[2] = 2;
            lab.odd.insert(1, if other_plan { Odd::OtherPlan } else { Odd::Refused });
            let out = lab.go();
            let trial = &out.generations[0].trials[0];
            let clean = if shared { Some(unit(2).deltas) } else { None };
            let suspects = trial.units.iter().filter(|u| Some(*u) != clean.as_ref());
            assert!(trial.suspects[&digest(0)].iter().eq(suspects), "{other_plan} {shared}");
            assert!(trial.exact.is_empty(), "{other_plan} {shared}");
            let split = trial.split.as_ref().expect("a group without proof is split");
            assert_eq!(split[0].len() + split[1].len(), 3);
            assert_eq!(out.control.unwrap().image.bits, 6);
        }
    }
}

/// One unit alone changes the reader's file, but not to the bytes that
/// failed: those need both. It is not charged alone, and a third unit that
/// touches another file goes with the first half.
#[test]
fn wp583_bytes_made_only_by_two_units_together_convict_neither_alone() {
    let mut lab =
        Lab::new(|bits| one(reader(bits & 3 != 3, 0, bits)), vec![(0..3).map(unit).collect()]);
    lab.odd = BTreeMap::from([
        (1, Odd::Bytes(vec![(0, 5)])),
        (2, Odd::Bytes(vec![(1, 5)])),
        (7, Odd::Bytes(vec![(0, 6), (1, 5), (2, 5)])),
    ]);
    lab.files[2] = 2;
    let out = lab.go();
    let trial = &out.generations[0].trials[0];
    assert!(trial.exact.is_empty());
    assert_eq!(trial.suspects[&digest(0)], trial.units);
    let bits = out.control.unwrap().image.bits;
    assert!(bits == 5 || bits == 6, "one of the two is kept: {bits}");
}

/// Two units that each write the failing bytes are both suspects, so
/// neither is charged before the batch is split.
#[test]
fn wp583_two_units_with_the_same_failing_bytes_are_split_before_either_is_charged() {
    let mut lab = Lab::new(
        |bits| one(reader(bits & 1 == 0 && bits & 2 == 0, 0, bits)),
        vec![vec![unit(0), unit(1), unit(2)]],
    );
    lab.files[2] = 3;
    lab.odd = BTreeMap::from([
        (1, Odd::Bytes(vec![(0, 5), (1, 5)])),
        (2, Odd::Bytes(vec![(0, 5), (2, 5)])),
        (7, Odd::Bytes(vec![(0, 5), (1, 5), (2, 5), (3, 5)])),
    ]);
    let out = lab.go();
    let trial = &out.generations[0].trials[0];
    assert!(trial.exact.is_empty());
    let pair = BTreeSet::from([unit(0).deltas, unit(1).deltas]);
    assert_eq!(trial.suspects[&digest(0)], pair);
    // The unit that is no suspect rides with the first half.
    let half = |bits: [u8; 2]| BTreeSet::from(bits.map(|b| unit(b).deltas));
    let single = |b: u8| BTreeSet::from([unit(b).deltas]);
    assert_eq!(trial.split, Some([half([0, 2]), single(1)]));
    assert_eq!(out.control.unwrap().image.bits, 4);
}

/// One changed file among several is a changed input: the unit is charged
/// and the reader is not checked again.
#[test]
fn wp583_one_changed_file_of_many_is_a_changed_input() {
    let mut lab = Lab::new(
        |bits| {
            let inputs = Rc::new((0..4_u8).map(|f| vec![f]).collect());
            one(Reader { inputs, ..reader(bits == 0, 0, bits) })
        },
        vec![vec![unit(0)]],
    );
    lab.files[0] = 3;
    let out = lab.go();
    assert_eq!(out.reader_retries, 0);
    assert_eq!(out.generations[0].trials[0].exact[&digest(0)], unit(0).deltas);
    assert_eq!(out.stop, Stop::Published);
}

/// The compound of a refuted unit is refuted too, and helps a reader as the
/// first did. It does not grow a second time.
#[test]
fn wp583_a_refuted_compound_is_not_compounded_again() {
    let mut lab = Lab::new(
        |bits| {
            BTreeMap::from([
                (digest(0), reader(bits & 1 != 0, 0, bits)),
                (digest(1), reader(bits == 0, 0, bits)),
            ])
        },
        vec![vec![unit(0)]],
    );
    lab.compounds = vec![unit(1), unit(2)];
    let out = lab.go();
    assert_eq!(out.generations.len(), 2);
    assert_eq!(out.generations[1].proposed, vec![Unit::new([insert(0), insert(1)])]);
    assert_eq!(out.control.unwrap().image.bits, 0);
}

/// What a driver adds to a refuted unit is no way around the ban on pins.
#[test]
fn wp583_a_pin_is_not_available_as_an_extra_repair() {
    let pin = Delta::Insert { kind: "hard_pin", anchor: [1; 32], text: [1; 32] };
    for (extra, rounds) in [(insert(1), 2), (pin.clone(), 1)] {
        let mut lab = Lab::new(
            |bits| {
                BTreeMap::from([
                    (digest(0), reader(bits & 1 != 0, 0, bits)),
                    (digest(1), reader(bits == 0, 0, bits)),
                ])
            },
            vec![vec![unit(0)]],
        );
        lab.compounds = vec![Unit::one(extra)];
        let out = lab.go();
        assert_eq!(out.generations.len(), rounds);
        assert!(out.ledger.history.iter().all(|(deltas, _)| !deltas.contains(&pin)));
    }
}

/// A check that comes back rejected reconciles nothing, whatever it is
/// called.
#[test]
fn wp583_a_reconciled_answer_that_is_a_rejection_ends_the_search() {
    let mut lab = Lab::new(|bits| one(reader(bits == 0, 2, 0)), vec![vec![unit(1)]]);
    lab.retry_answer = Some(Retry::Reconciled { reader: reader(false, 2, 0), evidence: 2 });
    let out = lab.go();
    assert_eq!(out.forward_stop, "regression_without_difference");
    assert_eq!(out.control.unwrap().image.bits, 0);
}
