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
    /// Whether what only a judgment reads of it is gone.
    settled: bool,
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
    /// Apply the deltas of a unit from the last to the first.
    reversed: bool,
    /// How often it was asked for an extra repair.
    asked: usize,
    /// After so many judgments the search goes back.
    back_after: usize,
    /// The units that the image with these bits refutes by themselves.
    names: fn(u32) -> Vec<u8>,
    /// Make all images of `project_each` before the first is used.
    at_once: bool,
    /// How many units each call of `project_each` had, and all calls of `project`.
    batches: Vec<usize>,
    projected: usize,
    worse: Worse,
    /// The image of each trial that was kept although readers got worse.
    kept_worse: Vec<ImageId>,
}

/// [`Driver::ends_when_worse`].
#[derive(PartialEq)]
enum Worse {
    Charges,
    Ends,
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
            reversed: false,
            asked: 0,
            back_after: usize::MAX,
            names: |_| vec![],
            at_once: false,
            batches: vec![],
            projected: 0,
            worse: Worse::Charges,
            kept_worse: vec![],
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
        let files = files.into_iter().map(|(k, b)| (k, digest(b))).collect();
        Image { bits, files, id, settled: false }
    }
    fn go(&mut self) -> Outcome<Image, u32> {
        self.within(100)
    }
    fn within(&mut self, budget: u64) -> Outcome<Image, u32> {
        run(self, self.image(0), (self.oracle)(0).into_keys().collect(), budget).unwrap()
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
    fn settled(&mut self, i: &mut Image) {
        assert!(!i.settled, "an image becomes the control once");
        i.settled = true;
    }
    fn judge(&mut self, i: &Image) -> Result<Judgment<u32>, Infallible> {
        assert!(!i.settled, "a judgment of the control");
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
    fn goes_back(&self, _: &TestControl, _: &[Unit]) -> bool {
        self.judged.len() >= self.back_after
    }
    fn ends_when_worse(&self) -> bool {
        self.worse == Worse::Ends
    }
    fn kept_worse(&mut self, trial: &Trial) {
        assert!(trial.improved.len() > trial.regressed.len() && !trial.regressed.is_empty());
        self.kept_worse.push(trial.image.unwrap());
    }
    fn refutes(&self, trial: &Judgment<u32>, _: &[Unit]) -> BTreeSet<UnitId> {
        (self.names)(trial.evidence).into_iter().map(|bit| unit(bit).deltas).collect()
    }
    fn retry(
        &mut self,
        image: &Image,
        id: Digest,
        answer: &Judgment<u32>,
    ) -> Result<Retry<u32>, Infallible> {
        assert!(!image.settled, "a check of the control");
        assert_eq!(answer.evidence, image.bits);
        assert!(!answer.readers[&id].accepted);
        Ok(self.retry_answer.take().expect("only one reader check was requested"))
    }
    fn propose(&mut self, c: &TestControl, _: &Ledger) -> Result<Vec<Unit>, Infallible> {
        // WP-1050: every image that was judged before the next step let go of its readers.
        assert!(c.image.settled);
        assert!(self.judged.contains(&c.id));
        assert_eq!(c.image.id.overlay, c.id.overlay);
        assert_eq!(c.image.id.plan, c.id.plan);
        assert_eq!(c.judgment.evidence, c.image.bits);
        self.seen.push((c.image.bits, c.judgment.readers.clone(), c.accepted.clone()));
        Ok(self.offers.get(self.seen.len() - 1).cloned().unwrap_or_default())
    }
    fn project(&mut self, c: &TestControl, units: &[Unit]) -> Result<Option<Image>, Infallible> {
        assert!(c.image.settled);
        self.projected += 1;
        let mut bits = c.image.bits;
        let mut deltas: Vec<_> = units.iter().flat_map(|u| &u.deltas).collect();
        if self.reversed {
            deltas.reverse();
        }
        for d in deltas {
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
    fn project_each(
        &mut self,
        c: &TestControl,
        units: &[Unit],
        each: Each<'_, Self, Image>,
    ) -> Result<(), Infallible> {
        self.batches.push(units.len());
        if self.at_once {
            let images: Result<Vec<_>, _> =
                units.iter().map(|unit| self.project(c, std::slice::from_ref(unit))).collect();
            images?.into_iter().enumerate().for_each(|(n, image)| each(self, n, image));
            return Ok(());
        }
        for (n, unit) in units.iter().enumerate() {
            let image = self.project(c, std::slice::from_ref(unit))?;
            each(self, n, image);
        }
        Ok(())
    }
    fn compound(
        &mut self,
        _: &TestControl,
        refuted: &Unit,
        regression: &Answers,
    ) -> Result<Option<Unit>, Infallible> {
        assert!(regression.values().all(|r| !r.accepted));
        self.asked += 1;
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
            settled: false,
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
fn wp583_judgments_of_a_generation_are_bounded_for_every_harmful_subset() {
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
            settled: false,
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
fn wp583_ineffective_insert_gets_a_judged_withdrawal() {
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
fn wp583_refuted_content_gets_one_retry_only_for_a_changed_input() {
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
fn wp583_extra_repair_only_with_a_useful_refutation_and_only_once() {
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
    // Nor is the control's own judgment looked up and counted as a reuse.
    assert!(!out.generations[0].trials[0].reused);
    assert_eq!(out.reuses, 0);
}

#[test]
fn wp583_extra_repair_does_not_credit_another_units_improvement_or_stale_rows() {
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

fn hex(n: u32) -> String {
    slip_model::Digest(digest(n)).to_string()
}
/// The strings of an array in the trace, such as its readers.
fn strings(v: &slip_model::json::Value, key: &str) -> Vec<String> {
    array(v, key).iter().map(|s| s.as_str().unwrap().to_owned()).collect()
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
    let trace = report(&out);
    let last = trace.get("control").unwrap();
    for (field, value) in [("plan", 0), ("overlay", 1), ("declared", 8)] {
        assert_eq!(last.get(field).unwrap().as_str(), Some(hex(value).as_str()), "{field}");
    }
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

/// What became of a unit, in order.
fn story<'a>(out: &'a Outcome<Image, u32>, unit: &Unit) -> Vec<&'a Decision> {
    out.ledger.history.iter().filter(|(id, _)| *id == unit.deltas).map(|(_, d)| d).collect()
}

/// Unit 0 helps reader 0 and harms reader 1, so the driver is asked for an
/// extra repair. It answers `extra`.
fn with_extra(extra: Unit) -> Outcome<Image, u32> {
    let mut asked = unit(0);
    asked.requesters.insert(digest(0), Readers::from([digest(5)]));
    let mut lab = Lab::new(
        |bits| {
            BTreeMap::from([
                (digest(0), reader(bits & 1 != 0, 0, bits)),
                (digest(1), reader(bits == 0, 0, bits)),
            ])
        },
        vec![vec![asked]],
    );
    lab.compounds = vec![extra];
    lab.go()
}

/// What a driver adds to a refuted unit is no way around the ban on pins.
#[test]
fn wp583_a_pin_is_not_available_as_an_extra_repair() {
    let pin = Delta::Insert { kind: "hard_pin", anchor: [1; 32], text: [1; 32] };
    assert_eq!(with_extra(unit(1)).generations.len(), 2);
    let out = with_extra(Unit::one(pin.clone()));
    assert_eq!(out.generations.len(), 1);
    assert!(out.ledger.history.iter().all(|(deltas, _)| !deltas.contains(&pin)));
}

/// With nothing added it would be the refuted unit once more.
#[test]
fn wp583_an_empty_extra_repair_is_not_offered() {
    let out = with_extra(Unit::default());
    assert_eq!(out.generations.len(), 1);
    assert_eq!(story(&out, &unit(0)).len(), 3, "proposed, in trial, refuted");
}

#[test]
fn wp583_a_compound_keeps_the_requests_of_both_parts() {
    let mut extra = unit(1);
    extra.requesters.insert(digest(1), Readers::from([digest(6)]));
    let out = with_extra(extra);
    let [compound] = out.generations[1].proposed.as_slice() else { panic!("one compound") };
    let row = |n| Readers::from([digest(n)]);
    assert_eq!(compound.requesters, BTreeMap::from([(digest(0), row(5)), (digest(1), row(6))]));
}

/// The refuted unit became available again in the same round, since the
/// next half changed its reader's file. An extra repair must bring other
/// content, so one that contains the refuted insert is no compound.
#[test]
fn wp583_an_extra_repair_that_repeats_the_refuted_unit_is_not_offered() {
    for repeats in [false, true] {
        let mut lab = Lab::new(
            |bits| {
                BTreeMap::from([
                    (digest(0), reader(bits & 1 != 0, 0, bits)),
                    (digest(1), reader(bits & 1 == 0, 0, bits)),
                ])
            },
            vec![(0..3).map(unit).collect()],
        );
        (lab.files[1], lab.files[2], lab.files[3]) = (1, 2, 3);
        // Units 1 and 2 change file 0 only together. Unit 0 overwrites it.
        lab.odd.insert(6, Odd::Bytes(vec![(0, 9), (1, 5), (2, 5)]));
        lab.odd.insert(7, Odd::Bytes(vec![(0, 1), (1, 5), (2, 5)]));
        lab.compounds = vec![if repeats { Unit::new([insert(0), insert(3)]) } else { unit(3) }];
        let out = lab.go();
        assert_eq!(out.generations[0].accepted.len(), 2);
        assert_eq!(out.generations.len(), if repeats { 1 } else { 2 });
        assert_eq!(out.control.unwrap().image.bits, 6);
    }
}

/// Unit 0 writes file 0, which the harmed reader 1 opens, and files 1 and 3,
/// which the helped readers 0 and 2 open. It is refuted alone. Units 2 and 3
/// then pass together and write the file `moved`.
fn refuted_before_a_file_moved(moved: u8, later: Vec<Unit>) -> Lab {
    let mut lab = Lab::new(
        |bits| {
            BTreeMap::from([
                (digest(0), reader(bits & 1 != 0, 1, bits)),
                (digest(1), reader(bits & 1 == 0, 0, bits)),
                (digest(2), reader(bits & 1 != 0, 3, bits)),
            ])
        },
        vec![(0..4).map(unit).collect(), later],
    );
    let both = |extra: Vec<(u8, u32)>| {
        let files = BTreeMap::from([(0, 5), (1, 5), (3, 5)]).into_iter().chain(extra);
        Odd::Bytes(files.collect::<BTreeMap<_, _>>().into_iter().collect())
    };
    lab.odd = BTreeMap::from([
        (1, both(vec![])),
        // Without a projection of its own a unit stays a suspect, so the
        // batch is split and unit 0 is tried alone.
        (2, Odd::Refused),
        (4, Odd::Refused),
        (8, Odd::Refused),
        (3, both(vec![(2, 3)])),
        (12, Odd::Bytes(vec![(moved, 6)])),
        (13, both(vec![(moved, 7)])),
        (15, both(vec![(2, 8)])),
        // Unit 5 puts the file back.
        (44, Odd::Bytes(vec![(2, 9)])),
        (45, both(vec![])),
    ]);
    lab.compounds = vec![unit(4)];
    lab
}

/// The control has moved since the unit was refuted. The compound is offered
/// only if the unit's projection on the new control gives the harmed reader
/// and each helped one the bytes they were judged on.
#[test]
fn wp583_a_compound_needs_the_bytes_of_the_harmed_and_of_every_helped_reader() {
    for (moved, offered) in [(2, true), (0, false), (1, false), (3, false)] {
        let out = refuted_before_a_file_moved(moved, vec![]).go();
        let alone = &out.generations[0].trials[2];
        assert_eq!(alone.exact[&digest(1)], unit(0).deltas);
        assert_eq!(alone.improved, Readers::from([digest(0), digest(2)]));
        assert_eq!(out.control.as_ref().unwrap().image.bits, 12);
        let compound = Unit::new([insert(0), insert(4)]);
        assert_eq!(!story(&out, &compound).is_empty(), offered, "file {moved} moved");
    }
}

/// If a byte moved, the driver is not asked about that trial in a later round
/// either, though its readers would see the bytes of the trial again.
#[test]
fn wp583_a_compound_whose_bytes_moved_is_not_asked_for_later() {
    for moved in [0, 1, 3] {
        let mut lab = refuted_before_a_file_moved(moved, vec![unit(5)]);
        let out = lab.go();
        assert_eq!(out.control.as_ref().unwrap().image.bits, 44);
        assert_eq!((lab.seen.len(), lab.asked), (3, 0), "file {moved} moved");
    }
}

/// On the new control the refuted unit leads to another plan.
#[test]
fn wp583_a_compound_needs_the_plan_of_the_refuted_trial() {
    for other_plan in [false, true] {
        let mut lab = Lab::new(
            |bits| {
                BTreeMap::from([
                    (digest(0), reader(bits & 1 != 0, 0, bits)),
                    (digest(1), reader(bits & 1 == 0, 0, bits)),
                    (digest(2), reader(bits & 4 == 0, 2, bits)),
                ])
            },
            vec![(0..3).map(unit).collect()],
        );
        lab.files[1] = 1;
        lab.files[2] = 2;
        if other_plan {
            lab.odd.insert(3, Odd::OtherPlan);
        }
        lab.compounds = vec![unit(3)];
        let out = lab.go();
        assert_eq!(out.generations[0].trials[0].exact.len(), 2);
        assert_eq!(out.control.as_ref().unwrap().image.bits, 2);
        assert_eq!(out.generations.len(), if other_plan { 1 } else { 2 });
    }
}

/// A new step takes the place of the old one at its site. The old one was
/// accepted once and does not come back, alone or as a part of a unit.
#[test]
fn wp583_a_replaced_step_leaves_the_control_for_good() {
    let old = Delta::Step { site: [0; 32], write: digest(9) };
    let new = Unit::one(Delta::Step { site: [0; 32], write: digest(0) });
    for again in [Unit::one(old.clone()), Unit::new([old.clone(), insert(1)])] {
        let mut lab = Lab::new(
            |bits| one(reader(true, 0, bits)),
            vec![vec![Unit::one(old.clone())], vec![new.clone()], vec![again]],
        );
        let out = lab.go();
        assert_eq!(out.generations.len(), 2);
        assert_eq!(
            story(&out, &Unit::one(old.clone())),
            [&Decision::Proposed, &Decision::InTrial, &Decision::Accepted, &Decision::Withdrawn]
        );
        assert_eq!(out.control.unwrap().accepted, BTreeSet::from([new.deltas.clone()]));
    }
}

/// A part that the control already has is not offered again. The rest is.
#[test]
fn wp583_a_unit_is_offered_without_the_parts_the_control_has() {
    let mut lab = Lab::new(
        |bits| one(reader(true, 0, bits)),
        vec![vec![unit(0)], vec![Unit::new([insert(0), insert(1)])]],
    );
    let out = lab.go();
    assert_eq!(out.generations[1].proposed, vec![unit(1)]);
    assert_eq!(out.control.unwrap().image.bits, 3);
}

#[test]
fn wp583_a_unit_with_one_refuted_part_is_not_tried() {
    let mut lab = Lab::new(
        |bits| one(reader(bits & 1 == 0, 0, bits)),
        vec![vec![unit(0)], vec![Unit::new([insert(0), insert(1)])]],
    );
    let out = lab.go();
    assert_eq!(out.generations.len(), 1);
    assert_eq!(out.judgments, 2);
    assert!(story(&out, &Unit::new([insert(0), insert(1)])).is_empty());
}

/// Declined on one control, a unit can be tried on the next one.
#[test]
fn wp583_a_declined_unit_is_offered_again_after_a_commit() {
    let mut lab = Lab::new(
        |bits| one(reader(true, 0, bits)),
        vec![vec![unit(0)], vec![unit(0), unit(1)], vec![unit(0)]],
    );
    lab.odd.insert(1, Odd::Refused);
    let out = lab.go();
    assert_eq!(out.generations[1].proposed, vec![unit(1)]);
    assert_eq!(
        story(&out, &unit(0)),
        [
            &Decision::Proposed,
            &Decision::InTrial,
            &Decision::Declined("projection_unavailable"),
            &Decision::Proposed,
            &Decision::InTrial,
            &Decision::Accepted,
        ]
    );
}

/// One changed file among those the lost reader read is enough.
#[test]
fn wp583_a_refuted_unit_is_offered_again_after_any_of_its_readers_files_changed() {
    let mut lab = Lab::new(
        |bits| {
            let inputs = Rc::new((0..2_u8).map(|f| vec![f]).collect());
            one(Reader { inputs, ..reader(bits != 1, 0, bits) })
        },
        vec![vec![unit(0)], vec![unit(0), unit(1)], vec![unit(0)]],
    );
    lab.files[1] = 1;
    let out = lab.go();
    assert_eq!(out.generations[1].proposed, vec![unit(1)]);
    assert_eq!(out.generations[2].proposed, vec![unit(0)]);
    assert_eq!(out.control.unwrap().image.bits, 3);
}

/// The second refutation closes the unit at once, before any commit.
#[test]
fn wp583_a_unit_refuted_twice_is_closed() {
    let mut lab = Lab::new(
        |bits| one(reader(bits & 1 == 0, 0, bits)),
        vec![vec![unit(0)], vec![unit(1)], vec![unit(0)], vec![unit(0), unit(2)]],
    );
    let out = lab.go();
    assert_eq!(out.generations[2].proposed, vec![unit(0)]);
    assert_eq!(out.generations[3].proposed, vec![unit(2)]);
    let refuted = |d: &&&Decision| matches!(d, Decision::Refuted { .. });
    assert_eq!(story(&out, &unit(0)).iter().filter(refuted).count(), 2);
}

/// An accepted insert is offered for withdrawal if every row that asked for
/// it, on a reader the control rejected, is still there. A reader that was
/// accepted before asks for nothing. One that is accepted now is satisfied,
/// whatever rows it has.
#[test]
fn wp583_an_insert_is_withdrawn_only_if_all_its_rows_stay() {
    let row = |accepted, n| reader(accepted, 0, n);
    // Reader 0 asks with row 7, reader 1 with row 8.
    let cases = [
        ("both rows stay", [row(false, 7), row(false, 8)], [row(false, 7), row(false, 8)], true),
        ("one row goes", [row(false, 7), row(false, 8)], [row(false, 7), row(false, 9)], false),
        ("one was accepted", [row(false, 7), row(true, 8)], [row(false, 7), row(true, 8)], true),
        ("fixed with its row", [row(false, 7), row(true, 0)], [row(true, 7), row(true, 0)], false),
    ];
    for (name, before, after, withdrawn) in cases {
        let mut asked = unit(0);
        asked.requesters.insert(digest(0), Readers::from([digest(7)]));
        asked.requesters.insert(digest(1), Readers::from([digest(8)]));
        let mut lab = Lab::new(
            move |bits| {
                let answers = if bits == 0 { &before } else { &after };
                (0..).map(digest).zip(answers.iter().cloned()).collect()
            },
            vec![vec![asked]],
        );
        let out = lab.go();
        let withdraw = Unit::one(Delta::Withdraw { target: Box::new(insert(0)) });
        assert_eq!(!story(&out, &withdraw).is_empty(), withdrawn, "{name}");
    }
}

fn withdraw(bit: u8) -> Delta {
    Delta::Withdraw { target: Box::new(insert(bit)) }
}
/// Asked for by row 7 of reader 0.
fn asked(deltas: impl IntoIterator<Item = Delta>) -> Unit {
    let mut unit = Unit::new(deltas);
    unit.requesters.insert(digest(0), Readers::from([digest(7)]));
    unit
}
/// Reader 0 keeps row 7 in every image. Reader 1 accepts those with any of
/// the parts `needed`, or every image if there are none.
fn row_stays(needed: u32, offers: Vec<Vec<Unit>>) -> Lab {
    Lab::new(
        move |bits| {
            BTreeMap::from([
                (digest(0), reader(false, 0, 7)),
                (digest(1), reader(needed == 0 || bits & needed != 0, 0, 0)),
            ])
        },
        offers,
    )
}

/// The row that asked for a unit of a step and two inserts is still there.
/// Both inserts are offered for withdrawal, each on its own and once, and the
/// step is not. If both go, the step is what is left of the unit.
#[test]
fn wp583_every_ineffective_insert_of_a_unit_is_offered_for_withdrawal() {
    let step = Delta::Step { site: [2; 32], write: digest(9) };
    let unit = asked([insert(0), insert(1), step.clone()]);
    let mut lab = row_stays(0, vec![vec![unit.clone()]]);
    let out = lab.go();
    let offered = vec![Unit::one(withdraw(0)), Unit::one(withdraw(1))];
    assert_eq!(out.generations.len(), 2);
    assert_eq!(out.generations[1].proposed, offered);
    assert_eq!(out.judgments, 3, "both together, in one judgment");
    assert_eq!(story(&out, &unit).last(), Some(&&Decision::Withdrawn));
    assert_eq!(story(&out, &Unit::one(step.clone())), [&Decision::Accepted]);
    let control = out.control.as_ref().unwrap();
    assert_eq!(control.image.bits, 4);
    assert_eq!(control.accepted, BTreeSet::from([BTreeSet::from([step])]));
    // Nothing is said of a unit that no image ever held.
    let between = [BTreeSet::from([insert(0)]), BTreeSet::from([insert(1)])];
    assert!(out.ledger.history.iter().all(|(deltas, _)| !between.contains(deltas)));
}

/// Reader 1 needs one of the two inserts. The two withdrawals fail together
/// and are tried apart. The first and the last of these trials give an image
/// judged before, so the offer costs one judgment. A unit all of whose inserts are needed
/// keeps them, and none is offered a second time.
#[test]
fn wp583_two_withdrawals_that_fail_together_are_tried_apart_once() {
    let mut lab = row_stays(3, vec![vec![asked([insert(0), insert(1)])]]);
    let out = lab.go();
    assert_eq!(out.generations.len(), 2);
    let trials = &out.generations[1].trials;
    assert_eq!(trials.len(), 3);
    assert_eq!(trials.iter().map(|t| t.reused).collect::<Vec<_>>(), [true, false, true]);
    assert_eq!((out.generations[1].judgments, out.judgments), (1, 3));
    assert_eq!(out.control.as_ref().unwrap().image.bits, 2);
    let refuted = |bit| story(&out, &Unit::one(withdraw(bit))).last().copied().cloned();
    assert_eq!(refuted(0), Some(Decision::Accepted));
    assert!(matches!(refuted(1), Some(Decision::Refuted { .. })));
}

/// Reader 0 is rejected with row 7 unless insert 2 is in the image and with
/// row 8 unless insert 1 is. Row 7 asks for a unit that has insert 1, alone or
/// with insert 0, which does nothing. Insert 2 comes later.
fn an_insert_removes_another_row(first: Unit) -> Lab {
    Lab::new(
        |bits| {
            let rows: Readers =
                [(4, 7), (2, 8)].iter().filter(|x| bits & x.0 == 0).map(|x| digest(x.1)).collect();
            one(Reader { accepted: rows.is_empty(), rows, ..reader(false, 0, 0) })
        },
        vec![vec![first], vec![], vec![unit(2)]],
    )
}

/// Without insert 1 row 8 comes back to a reader that is rejected before and
/// after, so its withdrawal fails and that of insert 0 passes. The image with
/// inserts 1 and 2 is then found and published.
#[test]
fn wp583_an_insert_that_a_rejected_reader_needs_stays() {
    let out = an_insert_removes_another_row(asked([insert(0), insert(1)])).go();
    let trials = &out.generations[1].trials;
    assert_eq!(trials.len(), 3);
    let regressed: Vec<_> = trials.iter().map(|t| t.regressed.len()).collect();
    assert_eq!(regressed, [1, 0, 1]);
    assert!(trials.iter().all(|t| t.changed.is_empty()));
    assert_eq!(trials[2].exact, BTreeMap::from([(digest(0), BTreeSet::from([withdraw(1)]))]));
    assert_eq!(out.control.as_ref().unwrap().image.bits, 6);
    assert_eq!(out.stop, Stop::Published);
}

/// The same for a unit of one insert.
#[test]
fn wp583_a_lone_insert_that_removed_another_row_stays() {
    let out = an_insert_removes_another_row(asked([insert(1)])).go();
    assert!(matches!(story(&out, &Unit::one(withdraw(1))).last(), Some(Decision::Refuted { .. })));
    assert_eq!(out.control.as_ref().unwrap().image.bits, 6);
    assert_eq!(out.stop, Stop::Published);
}

/// Reader 1 is rejected with and without the insert. Its rows decide, and only
/// one that was not there before counts. Whether a file that it opens changed
/// makes no difference.
#[test]
fn wp583_a_withdrawal_fails_only_if_a_row_comes_back() {
    let rows = |of: &[u32]| of.iter().copied().map(digest).collect::<Readers>();
    for (with, without, passes, changed) in [
        (rows(&[8]), rows(&[8]), true, false),
        (rows(&[8, 9]), rows(&[8]), true, true),
        (rows(&[8]), rows(&[8, 9]), false, false),
        (rows(&[8]), rows(&[9]), false, false),
    ] {
        for file in [0, 1] {
            let name = format!("{with:?} {without:?} file {file}");
            let (with, without) = (with.clone(), without.clone());
            let mut lab = Lab::new(
                move |bits| {
                    let rows = if bits & 1 == 0 { &without } else { &with }.clone();
                    let one = Reader { rows, ..reader(false, file, 0) };
                    BTreeMap::from([(digest(0), reader(false, 0, 7)), (digest(1), one)])
                },
                vec![vec![asked([insert(0)])]],
            );
            let out = lab.go();
            let [trial] = out.generations[1].trials.as_slice() else { panic!("one trial") };
            let one = |is: bool| is.then(|| digest(1)).into_iter().collect::<Readers>();
            assert_eq!(trial.regressed, one(!passes), "{name}");
            assert_eq!(trial.changed, one(changed), "{name}");
            assert_eq!(out.control.unwrap().image.bits, u32::from(!passes), "{name}");
        }
    }
}

/// An insert that uncovers another row passes in the round of a withdrawal
/// too. It is tried first and apart. The withdrawal is compared with the image
/// that has it. There reader 1 is accepted, which counts whatever its rows.
#[test]
fn wp583_a_withdrawal_is_tried_apart_from_the_units_that_may_change_rows() {
    let mut lab = Lab::new(
        |bits| {
            let mut rejected = reader(false, 0, 7);
            rejected.rows.extend((bits & 4 != 0).then(|| digest(9)));
            BTreeMap::from([
                (digest(0), rejected),
                (digest(1), reader(bits == 4, 0, u32::from(bits == 4))),
            ])
        },
        vec![vec![asked([insert(0)])], vec![unit(2)]],
    );
    let out = lab.go();
    let [step, withdrawal] = out.generations[1].trials.as_slice() else { panic!("two trials") };
    assert_eq!(step.units, BTreeSet::from([unit(2).deltas]));
    assert_eq!(step.changed, Readers::from([digest(0)]));
    assert_eq!(withdrawal.units, BTreeSet::from([BTreeSet::from([withdraw(0)])]));
    assert_eq!(withdrawal.improved, Readers::from([digest(1)]));
    assert!(withdrawal.regressed.is_empty());
    assert_eq!(out.control.unwrap().image.bits, 4);
}

/// The rule holds for a unit of the driver that withdraws an insert and brings
/// another.
#[test]
fn wp583_a_unit_that_also_withdraws_fails_if_a_row_comes_back() {
    let swap = Unit::new([withdraw(1), insert(0)]);
    let mut lab = an_insert_removes_another_row(unit(1));
    lab.offers[1] = vec![swap.clone()];
    let out = lab.go();
    assert_eq!(out.generations[1].trials[0].regressed, Readers::from([digest(0)]));
    assert!(matches!(story(&out, &swap).last(), Some(Decision::Refuted { .. })));
    assert_eq!(out.control.unwrap().image.bits, 6);
}

/// The withdrawal of one insert of a unit leaves the other in the image. It
/// stays in the accepted set and in the report, and a later unit is offered
/// without it. The insert that was withdrawn does not come back.
#[test]
fn wp583_a_withdrawal_takes_only_its_target_out_of_the_accepted_unit() {
    let mut lab = row_stays(
        2,
        vec![
            vec![asked([insert(0), insert(1)])],
            vec![],
            vec![Unit::new([insert(1), insert(2)]), Unit::new([insert(0), insert(3)])],
        ],
    );
    let out = lab.go();
    let rest = unit(1).deltas;
    assert_eq!(out.generations[1].accepted, BTreeSet::from([rest.clone()]));
    assert_eq!(lab.seen[2].2, BTreeSet::from([rest.clone()]), "as the driver sees it");
    assert_eq!(out.generations[2].proposed, vec![unit(2)]);
    let control = out.control.as_ref().unwrap();
    assert_eq!(control.image.bits, 6);
    assert_eq!(control.accepted, BTreeSet::from([rest, unit(2).deltas]));
    let trace = report(&out);
    let units = array(&trace, "units");
    let state = |id: &slip_model::json::Value| {
        let entry = units.iter().find(|u| u.get("id") == Some(id)).expect("listed");
        entry.get("state").unwrap().as_str().unwrap().to_owned()
    };
    let accepted = array(&trace, "forward_accepted");
    assert_eq!(accepted.iter().map(state).collect::<Vec<_>>(), ["accepted"; 2]);
    assert_eq!(state(&unit_id(&asked([insert(0), insert(1)]).deltas)), "withdrawn");
}

/// The same rule for a step: the new one takes the place of the old one, and
/// the insert that came with the old one stays.
#[test]
fn wp583_a_step_replaces_only_the_step_of_an_accepted_unit() {
    let at = |write| Delta::Step { site: [0; 32], write: digest(write) };
    let old = Unit::new([at(9), insert(1)]);
    let mut lab = Lab::new(
        |bits| one(reader(true, 0, bits)),
        vec![
            vec![old.clone()],
            vec![Unit::one(at(0))],
            vec![Unit::new([insert(1), insert(2)]), Unit::new([at(9), insert(3)])],
        ],
    );
    let out = lab.go();
    assert_eq!(out.generations[2].proposed, vec![unit(2)]);
    assert_eq!(story(&out, &old).last(), Some(&&Decision::Withdrawn));
    let control = out.control.unwrap();
    assert_eq!(control.image.bits, 6);
    let left = [Unit::one(at(0)), unit(1), unit(2)].map(|u| u.deltas);
    assert_eq!(control.accepted, BTreeSet::from(left));
}

/// A step leaves a step at another site alone.
#[test]
fn wp583_a_step_replaces_no_step_at_another_site() {
    let at = |site, write| Unit::one(Delta::Step { site: [site; 32], write: digest(write) });
    let mut lab =
        Lab::new(|bits| one(reader(true, 0, bits)), vec![vec![at(0, 9), at(1, 9)], vec![at(0, 0)]]);
    let control = lab.go().control.unwrap();
    assert_eq!(control.image.bits, 2);
    assert_eq!(control.accepted, BTreeSet::from([at(0, 0).deltas, at(1, 9).deltas]));
}

/// A unit that brings an insert and withdraws it leaves nothing of its own in
/// the image, so it is no accepted unit. Its other withdrawal counts.
#[test]
fn wp583_a_unit_that_withdraws_its_own_insert_is_not_accepted() {
    let mut lab = Lab::new(
        |bits| one(reader(true, 0, bits)),
        vec![vec![unit(1)], vec![Unit::new([insert(0), withdraw(0), withdraw(1)])]],
    );
    let out = lab.go();
    assert_eq!(out.generations[1].trials[0].declined, None);
    let control = out.control.unwrap();
    assert_eq!((control.image.bits, control.accepted), (0, BTreeSet::new()));
}

/// A step that a unit writes and withdraws has still taken the old step at its
/// site out of the image.
#[test]
fn wp583_a_step_that_its_own_unit_withdraws_still_replaces_the_old_one() {
    let at = |write| Delta::Step { site: [0; 32], write: digest(write) };
    let undone = Unit::new([at(8), Delta::Withdraw { target: Box::new(at(8)) }]);
    let old = Unit::one(at(9));
    let mut lab =
        Lab::new(|bits| one(reader(true, 0, bits)), vec![vec![old.clone()], vec![undone]]);
    let out = lab.go();
    assert_eq!(story(&out, &old).last(), Some(&&Decision::Withdrawn));
    let control = out.control.unwrap();
    assert_eq!((control.image.bits, control.accepted), (0, BTreeSet::new()));
}

/// Two units write one site and pass together. The second takes the place of
/// the first, whose last entry in the ledger says so.
#[test]
fn wp583_of_two_steps_at_one_site_in_a_batch_the_last_is_accepted() {
    let at = |write| Unit::one(Delta::Step { site: [0; 32], write: digest(write) });
    let mut lab = Lab::new(|bits| one(reader(true, 0, bits)), vec![vec![at(8), at(9)]]);
    let out = lab.go();
    assert_eq!(out.judgments, 2);
    assert_eq!(story(&out, &at(8)).last(), Some(&&Decision::Withdrawn));
    assert_eq!(story(&out, &at(9)).last(), Some(&&Decision::Accepted));
    assert_eq!(out.control.unwrap().accepted, BTreeSet::from([at(9).deltas]));
}

/// Two units with a common insert are tried as one, also if they write one
/// site differently. The image has the last write, and so has the control. The
/// other write is not taken for a part that the control has.
#[test]
fn wp583_a_joined_unit_that_writes_a_site_twice_keeps_the_last_write() {
    let at = |write| Delta::Step { site: [0; 32], write: digest(write) };
    let mut lab = Lab::new(
        |bits| one(reader(true, 0, bits)),
        vec![
            vec![Unit::new([at(8), insert(1)]), Unit::new([at(9), insert(1)])],
            vec![Unit::new([at(8), insert(2)])],
        ],
    );
    let out = lab.go();
    assert_eq!(out.generations.len(), 1);
    assert_eq!(out.generations[0].proposed, vec![Unit::new([at(8), at(9), insert(1)])]);
    let kept = Unit::new([at(9), insert(1)]);
    assert_eq!(story(&out, &kept).last(), Some(&&Decision::Accepted));
    assert_eq!(out.control.unwrap().accepted, BTreeSet::from([kept.deltas]));
}

/// Joined over insert 1, two units write site 0 twice. The search takes the
/// greater write for the last. That is in the image of a driver that applies
/// the deltas in the order of the set, and not of one that goes backwards.
#[test]
fn wp583_the_deltas_of_one_unit_apply_in_the_order_of_the_set() {
    let at = |write| Delta::Step { site: [0; 32], write: digest(write) };
    for reversed in [false, true] {
        let mut lab = Lab::new(
            |bits| one(reader(true, 0, bits)),
            vec![vec![Unit::new([at(0), insert(1)]), Unit::new([at(9), insert(1)])]],
        );
        lab.reversed = reversed;
        let control = lab.go().control.unwrap();
        assert_eq!(control.accepted, BTreeSet::from([BTreeSet::from([at(9), insert(1)])]));
        // Write 9 sets bit 0 and write 0 clears it.
        assert_eq!(control.image.bits, if reversed { 2 } else { 3 });
    }
}

/// A withdrawal has no part of its own in the image. If it was accepted with
/// an insert and that insert goes too, nothing is left of the unit.
#[test]
fn wp583_a_unit_with_only_withdrawals_left_is_not_in_the_accepted_set() {
    let swap = asked([withdraw(0), insert(1)]);
    let mut lab = row_stays(0, vec![vec![unit(0)], vec![swap.clone()]]);
    let out = lab.go();
    assert_eq!(out.generations[1].accepted, BTreeSet::from([swap.deltas.clone()]));
    assert_eq!(out.generations[2].proposed, vec![Unit::one(withdraw(1))]);
    assert_eq!(story(&out, &swap).last(), Some(&&Decision::Withdrawn));
    let control = out.control.unwrap();
    assert_eq!((control.image.bits, control.accepted), (0, BTreeSet::new()));
}

/// Without a budget nothing is judged, and no reader is accepted.
#[test]
fn wp583_without_a_budget_the_search_stops_unpublished_and_names_every_reader() {
    let mut lab = Lab::new(|bits| one(reader(true, 0, bits)), vec![vec![unit(0)]]);
    let first = lab.image(0);
    let set = Readers::from([digest(0), digest(1)]);
    let out = run(&mut lab, first, set.clone(), 0).unwrap();
    assert_eq!(out.judgments, 0);
    assert!(lab.judged.is_empty() && out.control.is_none());
    assert_eq!(out.stop, Stop::BudgetExhausted);
    assert_eq!(out.failure_readers, set);
    assert_eq!(out.states, [State::First, State::Stopped]);
}

/// Two units break reader 0 together, so the batch is split. In the first
/// half reader 1 is rejected though nothing it reads changed, and its check
/// fails. That ends the search: the half and the one still pending are
/// declined, and the trial names the reader without a suspect.
#[test]
fn wp583_a_failed_check_declines_its_batch_and_the_pending_half() {
    let mut lab = Lab::new(
        |bits| {
            BTreeMap::from([
                (digest(0), reader(bits != 3, 0, bits)),
                (digest(1), reader(bits != 1, 9, 0)),
            ])
        },
        vec![vec![unit(0), unit(1)]],
    );
    lab.retry_answer = Some(Retry::Rejected);
    let out = lab.go();
    let declined = Decision::Declined("regression_without_difference");
    let tried = [&Decision::Proposed, &Decision::InTrial, &Decision::InTrial, &declined];
    assert_eq!(story(&out, &unit(0)), tried);
    assert_eq!(story(&out, &unit(1)), [&Decision::Proposed, &Decision::InTrial, &declined]);
    let last = &out.generations[0].trials[1];
    assert_eq!(last.regressed, Readers::from([digest(1)]));
    assert_eq!(last.suspects, BTreeMap::from([(digest(1), BTreeSet::new())]));

    let trace = report(&out);
    let states = strings(&trace, "states").join(" ");
    assert_eq!(states, "first generation trial charge bisect trial charge publish");
    assert_eq!(trace.get("reader_retries"), Some(&slip_model::json::Value::Int(1)));
    assert_eq!(trace.get("reuses"), Some(&slip_model::json::Value::Int(0)));
    assert_eq!(trace.get("stop").unwrap().as_str(), Some("published"));
    let why = Some("regression_without_difference");
    assert_eq!(trace.get("forward_stop").unwrap().as_str(), why);
    for entry in array(&trace, "units") {
        assert_eq!(array(entry, "history").last().unwrap().get("reason").unwrap().as_str(), why);
    }
}

/// The unit that is a suspect of two lost readers is tried first.
#[test]
fn wp583_a_split_puts_the_unit_with_the_most_charges_first() {
    let mut lab = Lab::new(
        |bits| {
            BTreeMap::from([
                (digest(0), reader(bits & 5 != 5, 0, bits)),
                (digest(1), reader(bits & 6 != 6, 1, bits)),
            ])
        },
        vec![(0..3).map(unit).collect()],
    );
    lab.files[1] = 1;
    lab.odd.insert(4, Odd::Bytes(vec![(0, 4), (1, 4)]));
    lab.odd.insert(7, Odd::Bytes(vec![(0, 5), (1, 6)]));
    let out = lab.go();
    let trial = &out.generations[0].trials[0];
    assert_eq!(trial.suspects[&digest(0)], BTreeSet::from([unit(0).deltas, unit(2).deltas]));
    assert_eq!(trial.suspects[&digest(1)], BTreeSet::from([unit(1).deltas, unit(2).deltas]));
    let first = BTreeSet::from([unit(0).deltas, unit(2).deltas]);
    assert_eq!(trial.split, Some([first, BTreeSet::from([unit(1).deltas])]));
}

/// The trace gives each trial its own sets of readers and its reason.
#[test]
fn wp583_trace_names_the_readers_and_the_reason_of_each_trial() {
    // Unit 0 helps reader 0 and harms reader 1. Unit 1 has no projection.
    let mut lab = Lab::new(
        |bits| {
            BTreeMap::from([
                (digest(0), reader(bits & 1 != 0, 0, bits)),
                (digest(1), reader(bits & 1 == 0, 0, bits)),
            ])
        },
        vec![vec![unit(0)], vec![unit(1)]],
    );
    lab.odd.insert(2, Odd::Refused);
    let trace = report(&lab.go());
    let generations = array(&trace, "generations");
    let [judged] = array(&generations[0], "trials") else { panic!("one trial") };
    assert_eq!(strings(judged, "regressed"), [hex(1)]);
    assert_eq!(strings(judged, "improved"), [hex(0)]);
    assert_eq!(judged.get("declined"), Some(&slip_model::json::Value::Null));
    let [refused] = array(&generations[1], "trials") else { panic!("one trial") };
    assert_eq!(refused.get("declined").unwrap().as_str(), Some("projection_unavailable"));
    assert_eq!(strings(&trace, "failure_readers"), [hex(0)]);
}

/// `rounds_without_judgment` is the number at the end of the search, not of
/// the whole search, and a last round with a judgment has no reason.
#[test]
fn wp583_trace_counts_only_the_last_rounds_without_a_judgment() {
    use slip_model::json::Value;
    for (rounds, reason) in [(0, None), (1, Some("projection_unavailable"))] {
        let mut offers = vec![vec![unit(0)], vec![unit(1)]];
        if rounds == 1 {
            offers.push(vec![unit(2)]);
        }
        let mut lab = Lab::new(|bits| one(reader(true, 0, bits)), offers);
        lab.odd.insert(1, Odd::Refused);
        lab.odd.insert(6, Odd::Refused);
        let trace = report(&lab.go());
        assert_eq!(trace.get("rounds_without_judgment"), Some(&Value::Int(rounds)));
        assert_eq!(trace.get("last_round_reason").unwrap().as_str(), reason);
        assert_eq!(trace.get("forward_stop").unwrap().as_str(), Some("nothing_to_propose"));
        assert_eq!(trace.get("stop").unwrap().as_str(), Some("published"));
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

/// WP-896. A refuted choice says nothing of its parts, so another choice of them is
/// tried. Any other refuted unit takes its parts with it.
#[test]
fn wp896_the_parts_of_a_refuted_choice_come_back_in_another() {
    // The reader accepts bit 1 alone.
    let two = |bits| {
        let ok = bits == 0b010;
        let other = reader(bits & 1 == 0, 0, 7);
        BTreeMap::from([(digest(0), reader(ok, 0, 3)), (digest(1), other)])
    };
    let of = |bits: &[u8], whole| Unit { whole, ..Unit::new(bits.iter().map(|&b| insert(b))) };
    for (whole, stop, judged) in [(true, Stop::Published, 3), (false, Stop::Rejected, 2)] {
        let offers = vec![vec![of(&[0, 1], whole)], vec![of(&[1], whole)]];
        let out = Lab::new(two, offers).go();
        assert_eq!((out.stop, out.judgments), (stop, judged), "{whole}");
    }
    // The same choice is not tried again.
    let offers = vec![vec![of(&[0, 1], true)], vec![of(&[0, 1], true)]];
    let out = Lab::new(two, offers).go();
    assert_eq!((out.stop, out.judgments), (Stop::Rejected, 2));
}

/// WP-896. The control from before the first accepted choice comes back whole, though
/// the choice had cured a reader, and what the choice brought up is left.
#[test]
fn wp896_the_search_goes_back_to_the_control_before_a_choice() {
    // Bit 0 is no choice and cures reader 0. Bit 1 is one and cures reader 1. After it
    // reader 2 has a row for each of the bits 2 to 5, and only all four cure it.
    let oracle = |bits: u32| {
        BTreeMap::from([
            (digest(0), reader(bits & 1 != 0, 0, 1)),
            (digest(1), reader(bits & 2 != 0, 0, 2)),
            (digest(2), reader(bits & 0b11_1100 == 0b11_1100, 0, 100 + (bits >> 2))),
        ])
    };
    let run = |back_after| {
        let choice = Unit { whole: true, ..unit(1) };
        let mut offers =
            vec![vec![unit(0)], vec![choice], vec![unit(2)], (3..6).map(unit).collect()];
        // This driver offers by turn. Nothing comes after the one that goes back.
        offers.truncate(back_after);
        let mut lab = Lab { back_after, ..Lab::new(oracle, offers) };
        lab.go()
    };
    let out = run(usize::MAX);
    assert_eq!((out.stop, out.judgments), (Stop::Published, 5));
    for (back_after, judged) in [(3, 3), (4, 4)] {
        let out = run(back_after);
        let control = out.control.unwrap();
        assert_eq!((out.stop, out.judgments), (Stop::Rejected, judged));
        assert_eq!((control.image.bits, control.judgment.evidence), (1, 1));
        assert_eq!(control.accepted, BTreeSet::from([unit(0).deltas]));
        let gone = |(_, d): &&(UnitId, Decision)| *d == Decision::Withdrawn;
        assert!(out.ledger.history.iter().any(|row| gone(&row)));
    }
}

/// WP-987. The image of a failed trial names the units that it refutes. They go at once
/// and the rest is one trial, where a search for them would take many.
#[test]
fn wp987_what_a_trial_refutes_by_itself_is_not_searched_for() {
    // Reader 0 wants the even bits. Any odd one harms reader 1.
    let oracle = |bits: u32| {
        BTreeMap::from([
            (digest(0), reader(bits & 0x5555 == 0x5555, 0, 1)),
            (digest(1), reader(bits & 0xaaaa == 0, 0, 2)),
        ])
    };
    let run = |names| Lab { names, ..Lab::new(oracle, vec![(0..16).map(unit).collect()]) }.go();
    let odd = |bits| (0..16).filter(|bit| bit % 2 == 1 && bits & (1 << bit) != 0).collect();
    let out = run(odd);
    assert_eq!((out.stop, out.judgments), (Stop::Published, 3));
    assert_eq!(out.control.unwrap().image.bits, 0x5555);
    let refuted = |(_, d): &&(UnitId, Decision)| matches!(d, Decision::Refuted { .. });
    assert_eq!(out.ledger.history.iter().filter(refuted).count(), 8);
    // One of them named: the others are found as before.
    let first = |bits| if bits == 0xffff { vec![1] } else { vec![] };
    for names in [first, |_| vec![]] {
        let out = run(names);
        assert_eq!(out.control.unwrap().image.bits, 0x5555);
        assert!(out.judgments > 10, "{}", out.judgments);
    }
}

/// WP-1048: the proof of a refuted batch asks for all its solo images in one call.
/// What the driver does at once there changes nothing of the search.
#[test]
fn wp1048_a_refuted_batch_is_projected_in_one_call() {
    // One reader for each unit, one that reads the file of two units, and one that
    // every image regresses in which two units are together.
    let file = |i: usize| if i == 4 || i == 5 { 20 } else { i as u8 };
    let oracle = |harm: u32| {
        move |bits: u32| {
            let own = (0..16)
                .map(|i| (digest(i), reader(harm & bits & (1 << i) == 0, file(i as usize), 0)));
            let pair = (digest(16), reader(bits & 0b11 << 4 != 0b11 << 4, 20, bits));
            own.chain([pair]).collect()
        }
    };
    let run = |harm: u32, at_once: bool, odd: Option<Odd>| {
        let mut lab = Lab::new(oracle(harm), vec![(0..16).map(unit).collect()]);
        lab.files = std::array::from_fn(file);
        lab.odd.extend(odd.map(|odd| (1 << 9, odd)));
        lab.at_once = at_once;
        let out = lab.go();
        assert_eq!(out.stop, Stop::Published);
        (format!("{out:?}"), lab.judged, lab.batches, lab.projected)
    };
    for harm in [0, 1 << 7, 1 << 7 | 1 << 9, (1 << 16) - 1] {
        for odd in [|| None, || Some(Odd::Refused), || Some(Odd::OtherPlan)] {
            let (single, batched) = (run(harm, false, odd()), run(harm, true, odd()));
            assert_eq!(single, batched, "{harm:x}");
            // The first charge has all sixteen units, and asks once.
            assert_eq!(batched.2[0], 16, "{harm:x}");
            assert!(batched.2.iter().all(|&units| units > 1), "{:?}", batched.2);
        }
    }
}

/// A reader for which verify compared nothing.
fn without_a_verdict(file: u8, row: u32) -> Reader {
    Reader { lost: true, ..reader(false, file, row) }
}

/// The state that the ledger keeps of the unit with this bit.
fn kept(out: &Outcome<Image, u32>, bit: u8) -> (bool, Option<&Readers>) {
    out.ledger.kept(&insert(bit))
}

/// `spec/landed/migrate/WP-1072.md` §2: an edit whose only reader has no verdict is in the
/// image, and it is not settled. The edit before it, which another reader reads, is.
#[test]
fn wp1072_an_edit_whose_only_reader_has_no_verdict_is_not_settled() {
    let mut lab = Lab::new(
        |bits| {
            BTreeMap::from([
                (digest(0), reader(bits & 1 != 0, 0, 0)),
                (digest(1), without_a_verdict(1, 1)),
            ])
        },
        vec![vec![unit(0)], vec![unit(1)], vec![unit(0), unit(1), unit(2)]],
    );
    (lab.files[0], lab.files[1], lab.files[2]) = (0, 1, 2);
    let out = lab.go();
    let lost = Readers::from([digest(1)]);
    assert_eq!(kept(&out, 0), (true, None));
    assert_eq!(kept(&out, 1), (false, Some(&lost)));
    // Neither is offered again: the second trial would say no more than the first.
    assert_eq!(out.generations[2].proposed, vec![unit(2)]);
    let unconfirmed = Decision::Unconfirmed { readers: lost };
    assert_eq!(story(&out, &unit(1)), [&Decision::Proposed, &Decision::InTrial, &unconfirmed]);
    assert_eq!(out.stop, Stop::Rejected);
    assert_eq!(out.control.as_ref().unwrap().image.bits, 7);
}

/// §2: once the reader has a verdict in the control, that verdict confirms the edit.
#[test]
fn wp1072_the_verdict_of_a_later_judgment_confirms_the_edit() {
    let mut lab = Lab::new(
        |bits| {
            let second = if bits & 4 == 0 { without_a_verdict(1, 1) } else { reader(true, 1, 1) };
            BTreeMap::from([(digest(0), reader(true, 0, 0)), (digest(1), second)])
        },
        vec![vec![unit(1)], vec![unit(2)]],
    );
    (lab.files[1], lab.files[2]) = (1, 1);
    let out = lab.go();
    assert_eq!(kept(&out, 1), (true, None));
    let unconfirmed = Decision::Unconfirmed { readers: Readers::from([digest(1)]) };
    let said = [&Decision::Proposed, &Decision::InTrial, &unconfirmed, &Decision::Accepted];
    assert_eq!(story(&out, &unit(1)), said);
    assert_eq!(out.stop, Stop::Published);
}

/// §2: a trial that loses a reader refutes nothing and accepts nothing. The unit is set
/// aside, and what was tried with it goes on.
#[test]
fn wp1072_a_unit_whose_trial_loses_a_reader_is_set_aside_and_not_refuted() {
    let mut lab = Lab::new(
        |bits| {
            let second = if bits & 2 == 0 { reader(true, 1, 1) } else { without_a_verdict(1, 1) };
            BTreeMap::from([(digest(0), reader(bits & 1 != 0, 0, 0)), (digest(1), second)])
        },
        vec![vec![unit(0), unit(1)]],
    );
    lab.files[1] = 1;
    let out = lab.go();
    assert_eq!(out.stop, Stop::Published);
    assert_eq!(out.control.as_ref().unwrap().image.bits, 1);
    let story = story(&out, &unit(1));
    assert_eq!(story.last(), Some(&&Decision::Declined("no_verdict")));
    assert!(!story.iter().any(|d| matches!(d, Decision::Refuted { .. } | Decision::Accepted)));
    assert_eq!((kept(&out, 0), kept(&out, 1)), ((true, None), (false, None)));
}

/// §2: beside a unit that another reader refutes, the one that loses a reader is still set
/// aside, and the third goes on.
#[test]
fn wp1072_a_refuted_unit_and_one_that_loses_a_reader_are_told_apart() {
    for n in [3, 9] {
        let mut lab = Lab::new(
            |bits| {
                let lost = if bits & 2 == 0 { reader(true, 1, 1) } else { without_a_verdict(1, 1) };
                let one = reader(bits & 1 == 0, 0, bits & 1);
                BTreeMap::from([(digest(0), one), (digest(1), lost)])
            },
            vec![(0..n).map(unit).collect()],
        );
        lab.files = std::array::from_fn(|i| i as u8);
        let out = lab.go();
        assert_eq!((out.stop, out.judgments), (Stop::Published, 3));
        assert_eq!(out.control.as_ref().unwrap().image.bits, ((1 << n) - 1) ^ 3);
        let last = |bit| (*story(&out, &unit(bit)).last().unwrap()).clone();
        assert!(
            matches!(last(0), Decision::Refuted { readers, .. } if readers == Readers::from([digest(0)]))
        );
        assert_eq!(last(1), Decision::Declined("no_verdict"));
    }
}

/// §2: if the projections do not tell which unit loses the reader, the batch is halved.
#[test]
fn wp1072_a_batch_that_loses_a_reader_is_halved_to_the_end() {
    let mut lab = Lab::new(
        |bits| one(if bits & 16 == 0 { reader(true, 0, 0) } else { without_a_verdict(0, 0) }),
        vec![(0..8).map(unit).collect()],
    );
    let out = lab.go();
    assert_eq!(out.stop, Stop::Published);
    assert_eq!(out.control.as_ref().unwrap().image.bits, 0xef);
    assert_eq!(story(&out, &unit(4)).last(), Some(&&Decision::Declined("no_verdict")));
}

/// WP-1110. A batch of sixteen units, each with a file and a reader of its own. Those of `harm`
/// make their reader `worse`, and the others cure theirs. `names` are refuted by a text.
fn a_round(harm: u32, worse: fn(u8, u32) -> Reader, names: fn(u32) -> Vec<u8>) -> Lab {
    let oracle = move |bits: u32| {
        let one = |i: u32| {
            let (file, has, harms) = (i as u8, bits >> i & 1 == 1, harm >> i & 1 == 1);
            let answer = if has && harms { worse(file, 1) } else { reader(has || harms, file, 0) };
            (digest(i), answer)
        };
        (0..16).map(one).collect()
    };
    let mut lab = Lab::new(oracle, vec![(0..16).map(unit).collect()]);
    lab.files = std::array::from_fn(|i| i as u8);
    (lab.names, lab.worse) = (names, Worse::Ends);
    lab
}

fn rejects(file: u8, row: u32) -> Reader {
    reader(false, file, row)
}

/// `spec/landed/migrate/WP-1110.md` §1 and `WP-1157.md` §1: of a round that made readers worse no
/// unit is projected alone, whether the loss is a rejection or a missing verdict. Its image is
/// kept if more readers gained by it than lost, and the search goes on. Here it has nothing more
/// to propose. Otherwise the search ends on the image before. Neither image is published.
#[test]
fn wp1110_a_round_that_makes_a_reader_worse_is_kept_or_the_last() {
    let all = (1_u32 << 16) - 1;
    for worse in [rejects, without_a_verdict] {
        // The last one is a tie.
        for (harm, kept) in [(1 << 7, true), (0x7f, true), (0x1ff, false), (0xff, false)] {
            let mut lab = a_round(harm, worse, |_| vec![]);
            let out = lab.go();
            let tag = format!("{harm:x} {kept}");
            let end = if kept {
                (Stop::Rejected, "nothing_to_propose")
            } else {
                (Stop::ReadersWorse, "readers_worse")
            };
            assert_eq!((out.stop, out.forward_stop), end, "{tag}");
            assert_eq!(lab.seen.len(), 1 + usize::from(kept), "{tag}");
            // The one projection is that of the whole batch.
            assert_eq!((lab.projected, &*lab.batches, out.judgments), (1, &[][..], 2), "{tag}");
            let [round] = &out.generations[..] else { panic!("{tag}: {out:?}") };
            let [trial] = &round.trials[..] else { panic!("{tag}: {round:?}") };
            assert_eq!(trial.declined, (!kept).then_some("readers_worse"), "{tag}");
            assert!(trial.split.is_none() && trial.exact.is_empty(), "{tag}: {trial:?}");
            let lost: Readers = (0..16).filter(|i| harm >> i & 1 == 1).map(digest).collect();
            assert_eq!(trial.regressed, lost, "{tag}");

            let control = out.control.as_ref().unwrap();
            let batch: BTreeSet<_> = (0..16).map(|bit| unit(bit).deltas).collect();
            let (bits, accepted) = if kept { (all, batch) } else { (0, BTreeSet::new()) };
            assert_eq!((control.image.bits, &control.accepted), (bits, &accepted), "{tag}");
            let told: Vec<_> = kept.then_some(control.id).into_iter().collect();
            assert_eq!(lab.kept_worse, told, "{tag}");
            assert!(control.image.settled, "{tag}");
            assert_eq!(control.judgment.readers, (lab.oracle)(bits), "{tag}");
            assert_eq!((round.control, &round.accepted), (Some(control.id), &accepted), "{tag}");
            assert_eq!(out.failure_readers, control.rejected(), "{tag}");
            let end = story(&out, &unit(0)).pop().unwrap();
            let declined = Decision::Declined("readers_worse");
            assert_eq!(*end == declined, !kept, "{tag}: {end:?}");
        }
    }
}

/// §1: what a text names is refuted as before, and so is a batch of one unit. Neither builds an
/// image of a unit alone. Without the flag every unit is found as before.
#[test]
fn wp1110_a_named_unit_and_a_batch_of_one_do_not_end_the_search() {
    let named = |bits: u32| if bits >> 7 & 1 == 1 { vec![7] } else { vec![] };
    let mut lab = a_round(1 << 7, rejects, named);
    let out = lab.go();
    assert_eq!((out.stop, out.judgments, lab.batches.len()), (Stop::Published, 3, 0));
    assert_eq!(out.control.unwrap().image.bits, 0xffff ^ 1 << 7);

    let mut lab = a_round(1, rejects, |_| vec![]);
    lab.offers = vec![vec![unit(0)], (1..16).map(unit).collect()];
    let out = lab.go();
    assert_eq!((out.stop, out.judgments, lab.batches.len()), (Stop::Published, 3, 0));
    assert_eq!(out.control.unwrap().image.bits, 0xfffe);

    let mut lab = a_round(1 << 7, rejects, |_| vec![]);
    lab.worse = Worse::Charges;
    let out = lab.go();
    assert_eq!((out.stop, &*lab.batches), (Stop::Published, &[16][..]));
}

/// §1: at any number of harmed readers, `Published` is an end at which no reader is rejected: here
/// the image before the round, where the first image was accepted whole.
#[test]
fn wp1110_no_end_is_published_while_a_reader_is_rejected() {
    for harmed in 0..=16 {
        let harm = (1_u32 << harmed) - 1;
        for worse in [rejects, without_a_verdict] {
            let out = a_round(harm, worse, |_| vec![]).go();
            let rejected = out.control.as_ref().unwrap().rejected();
            assert_eq!(out.stop == Stop::Published, rejected.is_empty(), "{harmed}: {out:?}");
            assert_eq!(out.stop == Stop::Published, harmed == 0 || harmed == 16, "{harmed}");
        }
    }
}

/// WP-1157. The step at the site `bit` that writes its first form, or the next one, with which
/// the image has the bit no more.
fn form(bit: u8, next: bool) -> Unit {
    let write = if next { digest(0) } else { digest(1) };
    Unit::one(Delta::Step { site: [bit; 32], write })
}

/// Readers 0 and 1 are cured by the bit of their number, and reader 2 accepts only an image
/// without bit 2. The first round has all three bits. `next` are the rounds after it.
fn cures_two_harms_one(next: Vec<Vec<Unit>>) -> Lab {
    let oracle = |bits: u32| {
        let answer = |i: u32| (digest(i), reader((bits >> i & 1 == 1) == (i < 2), i as u8, 0));
        (0..3).map(answer).collect()
    };
    let first = (0..3).map(|bit| form(bit, false)).collect();
    let mut lab = Lab::new(oracle, [vec![first], next].concat());
    lab.files = std::array::from_fn(|i| i as u8);
    lab.worse = Worse::Ends;
    lab
}

/// `spec/landed/migrate/WP-1157.md` §1: the search goes on from the image of a round by which
/// more readers gained than got worse. The next form at the site of the worse reader cures it,
/// and that image is published. At a limit of two judgments there is no third, and nothing is.
#[test]
fn wp1157_the_search_goes_on_from_a_round_that_more_readers_gain_by() {
    let mut lab = cures_two_harms_one(vec![vec![form(2, true)]]);
    let out = lab.within(3);
    assert_eq!((out.stop, out.forward_stop, out.judgments), (Stop::Published, "budget", 3));
    let control = out.control.as_ref().unwrap();
    assert_eq!((control.image.bits, control.rejected()), (0b011, Readers::new()));
    let steps = [form(0, false), form(1, false), form(2, true)].map(|unit| unit.deltas);
    assert_eq!(control.accepted, BTreeSet::from(steps));
    // The second proposal is asked of the image of the round, whose worse reader is rejected.
    let (bits, readers, _) = &lab.seen[1];
    assert_eq!((*bits, readers[&digest(2)].accepted), (0b111, false));
    let said = [Decision::Proposed, Decision::InTrial, Decision::Accepted, Decision::Withdrawn];
    assert_eq!(story(&out, &form(2, false)), said.iter().collect::<Vec<_>>());
    assert!(lab.batches.is_empty());
    assert_eq!(lab.kept_worse, [lab.judged[1]]);

    let mut lab = cures_two_harms_one(vec![vec![form(2, true)]]);
    let out = lab.within(2);
    assert_eq!((out.stop, out.forward_stop), (Stop::BudgetExhausted, "budget"));
    assert_eq!(out.failure_readers, Readers::from([digest(2)]));
    let control = out.control.as_ref().unwrap();
    assert_eq!((control.image.bits, control.rejected()), (0b111, Readers::from([digest(2)])));
}

/// §1: a later round that no more readers gain by than get worse is still the last one. The
/// search ends on the image of the round that was kept before it.
#[test]
fn wp1157_a_later_round_that_gains_no_more_ends_on_the_image_kept_before() {
    for harmed in [1, 2] {
        // The second round cures reader 2, and its bits 4 and up harm a reader each.
        let harms: Vec<_> = (0..harmed).map(|i| unit(4 + i)).collect();
        let mut lab = cures_two_harms_one(vec![[vec![form(2, true)], harms].concat()]);
        let two = std::mem::replace(&mut lab.oracle, Box::new(|_| Answers::new()));
        lab.oracle = Box::new(move |bits| {
            let more = |i: u32| (digest(i), reader(bits >> i & 1 == 0, i as u8, 0));
            two(bits).into_iter().chain((4..6).map(more)).collect()
        });
        let out = lab.go();
        assert_eq!((out.stop, out.forward_stop), (Stop::ReadersWorse, "readers_worse"));
        assert_eq!((out.judgments, lab.batches.len(), lab.kept_worse.len()), (3, 0, 1));
        let control = out.control.as_ref().unwrap();
        assert_eq!((control.image.bits, control.id), (0b111, lab.judged[1]));
        assert_eq!(out.failure_readers, Readers::from([digest(2)]));
        let end = Decision::Declined("readers_worse");
        assert_eq!(story(&out, &form(2, true)).last(), Some(&&end));
    }
}

/// A place with four forms: bits 0 to 3, of which the highest is what the image has. Each form
/// harms the reader of its number. The round of each has two units more, which cure a reader.
fn each_form_harms_another() -> Lab {
    let oracle = |bits: u32| {
        let form = (bits & 0xf).checked_ilog2();
        let harmed = |i: u32| (digest(i), reader(form != Some(i), 0, 0));
        let cured = |i: u32| (digest(i), reader(bits >> i & 1 == 1, i as u8, 0));
        (0..4).map(harmed).chain((8..16).map(cured)).collect()
    };
    let round = |k: u8| vec![unit(k), unit(8 + 2 * k), unit(9 + 2 * k)];
    let mut lab = Lab::new(oracle, (0..4).map(round).collect());
    lab.files = std::array::from_fn(|i| if i < 8 { 0 } else { i as u8 });
    lab.worse = Worse::Ends;
    lab
}

/// §1: where each form of a place makes another reader worse and each round gains more, every
/// round is kept. The search ends at its limit, or with nothing to propose, and never publishes.
#[test]
fn wp1157_forms_that_harm_one_reader_in_turn_end_at_the_limit_unpublished() {
    for limit in 2..=6 {
        let mut lab = each_form_harms_another();
        let out = lab.within(limit);
        let end = if limit < 6 {
            (Stop::BudgetExhausted, "budget")
        } else {
            (Stop::Rejected, "nothing_to_propose")
        };
        assert_eq!((out.stop, out.forward_stop), end, "{limit}");
        let rounds = (limit - 1).min(4);
        assert_eq!((out.judgments, lab.kept_worse.len() as u64), (1 + rounds, rounds), "{limit}");
        assert_eq!(&lab.kept_worse[..], &lab.judged[1..], "{limit}");
        // The reader of the last form, and those that no round came to.
        let left = (8 + 2 * rounds as u32..16).chain([rounds as u32 - 1]);
        let left: Readers = left.map(digest).collect();
        assert_eq!(out.control.as_ref().unwrap().rejected(), left, "{limit}");
        assert_eq!(out.failure_readers, left, "{limit}");
    }
}

/// §1, the guard: after a kept round, an end publishes only if no reader of its image is
/// rejected. The ends are the limit, nothing to propose, and rounds without a judgment.
#[test]
fn wp1157_no_end_after_a_kept_round_publishes_a_rejected_reader() {
    let idle: Vec<_> = (10..20).map(|bit| vec![form(bit, true)]).collect();
    let cures = vec![form(2, true)];
    let ends = [
        (vec![], 100, "nothing_to_propose", Stop::Rejected),
        (vec![], 2, "budget", Stop::BudgetExhausted),
        (vec![cures.clone()], 2, "budget", Stop::BudgetExhausted),
        (idle.clone(), 100, "rounds_without_judgment", Stop::Rejected),
        (vec![cures.clone()], 3, "budget", Stop::Published),
        ([vec![cures], idle].concat(), 100, "rounds_without_judgment", Stop::Published),
    ];
    for (next, limit, forward, stop) in ends {
        let mut lab = cures_two_harms_one(next);
        let out = lab.within(limit);
        assert_eq!((out.forward_stop, out.stop), (forward, stop));
        assert_eq!(lab.kept_worse.len(), 1, "{forward}");
        let rejected = out.control.as_ref().unwrap().rejected();
        assert_eq!(out.stop == Stop::Published, rejected.is_empty(), "{forward}");
        assert_eq!(out.states.contains(&State::Publish), rejected.is_empty(), "{forward}");
        assert_eq!(out.failure_readers, rejected, "{forward}");
    }
}

/// §1: a kept round with a choice ([`Unit::whole`]) is one that the search can go back from, as
/// after a trial that passed.
#[test]
fn wp1157_the_search_goes_back_from_a_kept_choice() {
    let mut lab = cures_two_harms_one(vec![vec![form(2, true)]]);
    lab.offers[0][0].whole = true;
    lab.back_after = 2;
    let out = lab.go();
    assert_eq!((out.judgments, lab.kept_worse.len()), (2, 1));
    let control = out.control.as_ref().unwrap();
    assert_eq!((control.image.bits, control.id), (0, lab.judged[0]));
    assert!(control.accepted.is_empty());
    assert_eq!(out.stop, Stop::Rejected);
}
