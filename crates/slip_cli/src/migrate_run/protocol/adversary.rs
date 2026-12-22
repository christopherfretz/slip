//! WP-583. Drivers that break their word or never run dry
//! (`spec/landed/migrate/WP-583.md` §4 and §5). `Script` plays one written
//! image per generation. `Chaos` answers every call from a seeded stream.
use super::*;
use slip_model::json::Value;

fn digest(n: u32) -> Digest {
    let mut bytes = [0; 32];
    bytes[..4].copy_from_slice(&n.to_le_bytes());
    bytes
}
fn fresh(n: usize) -> Unit {
    Unit::one(Delta::Insert { kind: "import", anchor: digest(n as u32), text: digest(0) })
}
fn id(overlay: u32, declared: u32) -> ImageId {
    ImageId { plan: digest(0), overlay: digest(overlay), declared: digest(declared) }
}
fn answers(accepted: &[bool]) -> BTreeMap<Digest, Reader> {
    let inputs = Rc::new(BTreeSet::from([b"a".to_vec()]));
    let reader = |&accepted| Reader { accepted, inputs: Rc::clone(&inputs), ..Reader::default() };
    (0..).map(digest).zip(accepted.iter().map(reader)).collect()
}

/// One image: its advertised identity, the declaration its judgment ends
/// with, the judgment's readers and what the gate says of it.
#[derive(Clone, Debug)]
struct Shot {
    id: ImageId,
    files: Files,
    judged: Digest,
    readers: BTreeMap<Digest, Reader>,
    gate: bool,
}

fn shot(id: ImageId, accepted: &[bool]) -> Shot {
    Shot {
        id,
        files: Files::from([(b"a".to_vec(), id.overlay)]),
        judged: id.declared,
        readers: answers(accepted),
        gate: true,
    }
}

/// Offers one new unit per generation. Its projection is the next image, or
/// what `forever` returns once the list is used up. More than `LIMIT`
/// generations is reported as a search without an end.
struct Script {
    shots: Vec<Shot>,
    forever: Option<Box<dyn Fn(usize) -> Option<Shot>>>,
    offer: fn(usize) -> Unit,
    /// The answer to the first one-reader check. Later ones are `Rejected`.
    retry: Option<Retry<(Digest, bool)>>,
    generation: usize,
    judged: Vec<ImageId>,
}

const LIMIT: usize = 10_000;

impl Driver for Script {
    type Image = Shot;
    type Evidence = (Digest, bool);
    type Error = &'static str;
    fn identity(&self, i: &Shot) -> ImageId {
        i.id
    }
    fn files<'a>(&self, i: &'a Shot) -> &'a Files {
        &i.files
    }
    fn judge(&mut self, i: &Shot) -> Result<Judgment<(Digest, bool)>, &'static str> {
        self.judged.push(i.id);
        Ok(Judgment { evidence: (i.judged, i.gate), readers: i.readers.clone() })
    }
    fn judged_id(&self, original: ImageId, j: &Judgment<(Digest, bool)>) -> ImageId {
        ImageId { declared: j.evidence.0, ..original }
    }
    fn gate(&self, j: &Judgment<(Digest, bool)>) -> bool {
        j.evidence.1
    }
    fn retry(
        &mut self,
        _: &Shot,
        _: Digest,
        _: &Judgment<(Digest, bool)>,
    ) -> Result<Retry<(Digest, bool)>, &'static str> {
        Ok(self.retry.take().unwrap_or(Retry::Rejected))
    }
    fn propose(
        &mut self,
        _: &Control<Shot, (Digest, bool)>,
        _: &Ledger,
    ) -> Result<Vec<Unit>, &'static str> {
        self.generation += 1;
        if self.generation > LIMIT {
            return Err("the search has no end");
        }
        let more = self.forever.is_some() || self.generation <= self.shots.len();
        Ok(if more { vec![(self.offer)(self.generation)] } else { vec![] })
    }
    fn project(
        &mut self,
        _: &Control<Shot, (Digest, bool)>,
        _: &[Unit],
    ) -> Result<Option<Shot>, &'static str> {
        let n = self.generation - 1;
        Ok(match (self.shots.get(n), &self.forever) {
            (Some(shot), _) => Some(shot.clone()),
            (None, Some(forever)) => forever(n),
            (None, None) => None,
        })
    }
}

type Played = (Outcome<Shot, (Digest, bool)>, Script);

fn play_with(first: Shot, shots: Vec<Shot>, retry: Option<Retry<(Digest, bool)>>) -> Played {
    let mut script =
        Script { shots, forever: None, offer: fresh, retry, generation: 0, judged: vec![] };
    let out = run(&mut script, first, Readers::from([digest(0)]), 40).unwrap();
    (out, script)
}
fn play(first: Shot, shots: Vec<Shot>) -> Played {
    play_with(first, shots, None)
}

/// Advertised as `id`, judged under the declaration `judged`.
fn renamed(id: ImageId, judged: u32, accepted: &[bool]) -> Shot {
    Shot { judged: digest(judged), ..shot(id, accepted) }
}
/// The readers open a file that no image changes, so a rejection leads to a
/// one-reader check.
fn elsewhere(mut shot: Shot) -> Shot {
    for reader in shot.readers.values_mut() {
        reader.inputs = Rc::new(BTreeSet::from([b"b".to_vec()]));
    }
    shot
}
/// The check of reader 0 accepts it.
fn put_right() -> Option<Retry<(Digest, bool)>> {
    let reader = elsewhere(shot(id(0, 0), &[true])).readers.remove(&digest(0)).unwrap();
    Some(Retry::Reconciled { reader, evidence: (digest(0), true) })
}

/// The third image is judged under the identity of the first trial, which
/// was accepted, and is rejected (or fails the gate). The older acceptance
/// must not publish it. In the second script that identity is the control's.
#[test]
fn wp583_a_fresh_answer_that_contradicts_the_cached_one_is_never_published() {
    for on_control in [false, true] {
        for gate_only in [false, true] {
            let mut again = shot(id(1, 7), &[gate_only]);
            again.judged = digest(0);
            again.gate = !gate_only;
            let mut shots = vec![shot(id(1, 0), &[true])];
            if !on_control {
                shots.push(shot(id(2, 0), &[true]));
            }
            shots.push(again);
            let (out, script) = play(shot(id(0, 0), &[true]), shots);
            assert_eq!(script.judged.last(), Some(&id(1, 7)), "judged under its own name");
            let stop = if gate_only { Stop::GateRejected } else { Stop::Rejected };
            assert_eq!(out.stop, stop, "{on_control} {gate_only}");
            assert_eq!(out.forward_stop, "judgments_disagreed");
            assert_eq!(out.failure_readers.is_empty(), gate_only);
            assert!(!out.states.contains(&State::Publish));
            let last = out.generations.last().unwrap().trials.last().unwrap();
            assert_eq!(last.declined, Some("judgments_disagreed"));
            let entry = out.ledger.history.last().unwrap();
            let unit = fresh(out.generations.len()).deltas;
            assert_eq!(*entry, (unit, Decision::Declined("judgments_disagreed")));
        }
    }
}

/// Rejected first, accepted when judged again under the same identity: the
/// newer answer publishes no more than the older one.
#[test]
fn wp583_an_acceptance_cannot_overrule_an_earlier_rejection_of_the_same_image() {
    let mut again = shot(id(1, 7), &[true]);
    again.judged = digest(0);
    let (out, _) = play(shot(id(0, 0), &[true]), vec![shot(id(1, 0), &[false]), again]);
    assert_eq!(out.stop, Stop::Rejected);
    assert_eq!(out.failure_readers, Readers::from([digest(0)]));
}

/// Equal answers under one identity are no contradiction.
#[test]
fn wp583_the_same_answer_twice_ends_nothing() {
    let mut again = shot(id(1, 7), &[true]);
    again.judged = digest(0);
    let (out, script) = play(shot(id(0, 0), &[true]), vec![shot(id(1, 0), &[true]), again]);
    assert_eq!(script.judged.len(), 3);
    assert_eq!(out.generations[1].trials[0].declined, Some("unchanged"));
    let declined = (fresh(2).deltas, Decision::Declined("unchanged"));
    assert_eq!(out.ledger.history.last(), Some(&declined));
    assert_eq!(out.stop, Stop::Published);
    assert_eq!(out.control.unwrap().id, id(1, 0));
}

/// Every pair of an older and a fresh answer under one identity, on an
/// accepted and on a rejected first image, with and without another image
/// between them. Any difference ends the search: verdict, rows or gate.
#[test]
fn wp583_two_answers_under_one_identity_agree_in_full_or_end_the_search() {
    // The verdict, the row and the gate.
    let kinds = [(true, 0, true), (false, 1, true), (false, 2, true), (true, 0, false)];
    let answer = |mut shot: Shot, (accepted, row, gate): (bool, u32, bool)| {
        let reader = shot.readers.get_mut(&digest(0)).unwrap();
        reader.accepted = accepted;
        reader.rows = (!accepted).then(|| digest(row)).into_iter().collect();
        shot.gate = gate;
        shot
    };
    for case in 0..64_usize {
        let (first, between) = (case & 1 != 0, case & 2 != 0);
        let (old, fresh) = (case >> 2 & 3, case >> 4);
        let mut shots = vec![answer(shot(id(1, 0), &[true]), kinds[old])];
        if between {
            shots.push(shot(id(2, 0), &[true]));
        }
        shots.push(answer(renamed(id(1, 7), 0, &[true]), kinds[fresh]));
        let (out, _) = play(answer(shot(id(0, 0), &[true]), (first, 5, true)), shots);
        let name = format!("first {first}, between {between}, {old} then {fresh}");
        assert_eq!(out.forward_stop == "judgments_disagreed", old != fresh, "{name}");
        if old != fresh {
            assert_ne!(out.stop, Stop::Published, "{name}");
        } else if out.stop == Stop::Published {
            assert!(old == 0 || out.control.unwrap().id != id(1, 0), "{name}");
        }
    }
}

/// One of the two answers also has a rejection by a reader outside the set.
/// They differ, whichever of the two has it, and nothing is published.
#[test]
fn wp583_an_unlisted_rejection_in_either_of_two_answers_is_a_contradiction() {
    let with = [true, false];
    // The control's identity again, now with the rejection.
    let fresh = play(shot(id(1, 0), &[true]), vec![renamed(id(1, 7), 0, &with)]);
    // A refused trial's identity again, now without it.
    let older =
        play(shot(id(0, 0), &[true]), vec![shot(id(1, 0), &with), renamed(id(1, 7), 0, &[true])]);
    for (out, _) in [fresh, older] {
        assert_eq!((out.stop, out.forward_stop), (Stop::Rejected, "judgments_disagreed"));
        assert_eq!(out.failure_readers, Readers::from([digest(1)]));
    }
}

/// The readers that the control rejects are named beside the reader whose
/// two answers differ.
#[test]
fn wp583_a_contradicted_search_names_the_controls_rejected_readers_too() {
    let (out, _) = play(
        shot(id(0, 0), &[true, false]),
        vec![shot(id(1, 0), &[true, false]), renamed(id(1, 7), 0, &[false, false])],
    );
    assert_eq!(out.forward_stop, "judgments_disagreed");
    assert_eq!(out.failure_readers, Readers::from([digest(0), digest(1)]));
}

/// A one-reader check corrects the answer of record, not only the trial. The
/// image comes back from the cache accepted, without a second check.
#[test]
fn wp583_a_reconciled_answer_is_the_one_the_cache_returns() {
    let (out, _) = play_with(
        shot(id(0, 0), &[true]),
        vec![
            elsewhere(shot(id(1, 0), &[false])),
            elsewhere(shot(id(2, 0), &[true])),
            elsewhere(shot(id(1, 0), &[false])),
        ],
        put_right(),
    );
    assert_eq!((out.judgments, out.reuses, out.reader_retries), (3, 1, 1));
    let last = &out.generations[2].trials[0];
    assert!(last.reused && last.regressed.is_empty());
    assert_eq!(out.forward_stop, "nothing_to_propose");
    assert_eq!(out.control.unwrap().id, id(1, 0));
}

/// Image 1 is rejected whole and put right by a check of its reader. Then an
/// image advertised otherwise turns out to be image 1 and is judged whole
/// with the verdict `again`. Image 2 is accepted whole, if it comes to that.
fn reconciled_then_judged_again(again: bool, more: bool) -> Played {
    let mut shots = vec![shot(id(1, 0), &[false]), renamed(id(1, 7), 0, &[again])];
    if more {
        shots.push(shot(id(2, 0), &[true]));
    }
    let shots = shots.into_iter().map(elsewhere).collect();
    play_with(elsewhere(shot(id(0, 0), &[true])), shots, put_right())
}

/// Rejected, then accepted, are two whole judgments that differ. The fresh
/// one equals the corrected answer, so the search goes on. It publishes the
/// next image, which was judged whole, and never image 1 itself.
#[test]
fn wp583_a_fresh_acceptance_agrees_with_a_reconciled_answer_and_the_search_goes_on() {
    for more in [false, true] {
        let (out, _) = reconciled_then_judged_again(true, more);
        assert_eq!(out.judgments, if more { 4 } else { 3 });
        assert_eq!(out.generations[1].trials[0].declined, Some("unchanged"));
        assert_eq!(out.forward_stop, "nothing_to_propose");
        assert_eq!(out.stop, if more { Stop::Published } else { Stop::Rejected });
        assert_eq!(out.failure_readers.is_empty(), more);
        assert_eq!(out.control.unwrap().id, id(if more { 2 } else { 1 }, 0));
    }
}

/// Rejected twice with equal rows are two equal whole judgments. The fresh
/// one differs from the corrected answer, so the search ends.
#[test]
fn wp583_a_second_equal_rejection_differs_from_a_reconciled_answer_and_ends_the_search() {
    let (out, _) = reconciled_then_judged_again(false, true);
    assert_eq!(out.judgments, 3);
    assert_eq!((out.stop, out.forward_stop), (Stop::Rejected, "judgments_disagreed"));
    assert_eq!(out.failure_readers, Readers::from([digest(0)]));
    assert_eq!(out.control.unwrap().id, id(1, 0));
}

/// The check of reader 0 fails on a control that is not published, since it
/// rejects reader 1 or its gate is shut. The outcome names reader 0 with the
/// control's own. A published outcome names nobody.
#[test]
fn wp583_an_unpublished_outcome_names_the_reader_whose_check_ended_the_search() {
    for (other, gate) in [(false, true), (true, false), (true, true)] {
        let mut first = elsewhere(shot(id(0, 0), &[true, other]));
        first.gate = gate;
        let (out, _) = play(first, vec![elsewhere(shot(id(1, 0), &[false, other]))]);
        assert_eq!(out.forward_stop, "regression_without_difference");
        let (stop, named): (_, &[u32]) = match (other, gate) {
            (false, _) => (Stop::RegressionWithoutDifference, &[0, 1]),
            (true, false) => (Stop::GateRejected, &[0]),
            (true, true) => (Stop::Published, &[]),
        };
        assert_eq!(out.stop, stop);
        assert_eq!(out.failure_readers, named.iter().copied().map(digest).collect());
    }
}

/// A reader that stays rejected is `changed` only if its rows are others.
#[test]
fn wp583_a_rejected_reader_with_the_same_rows_is_not_changed() {
    for row in [1, 2] {
        let mut images = [shot(id(0, 0), &[false]), shot(id(1, 0), &[false])];
        for (image, row) in images.iter_mut().zip([1, row]) {
            image.readers.get_mut(&digest(0)).unwrap().rows = Readers::from([digest(row)]);
        }
        let [first, next] = images;
        let (out, _) = play(first, vec![next]);
        let trial = &out.generations[0].trials[0];
        assert!(trial.regressed.is_empty() && trial.improved.is_empty());
        assert_eq!(trial.changed.contains(&digest(0)), row != 1);
        assert_eq!(out.control.unwrap().id, id(1, 0), "the trial passes either way");
    }
}

/// The judge answers for a command outside the fixed set and rejects it. In
/// the first image nothing is published. A trial is rejected, reported and
/// charged, and the control stays what it was.
#[test]
fn wp583_a_rejection_by_an_unlisted_reader_is_never_published() {
    let (out, _) = play(shot(id(0, 0), &[true, false]), vec![]);
    assert_eq!(out.stop, Stop::Rejected);
    assert_eq!(out.failure_readers, Readers::from([digest(1)]));

    let (out, _) = play(shot(id(0, 0), &[true]), vec![shot(id(1, 0), &[true, false])]);
    assert_eq!(out.generations[0].trials[0].regressed, Readers::from([digest(1)]));
    let refuted = Decision::Refuted { control: id(0, 0), readers: Readers::from([digest(1)]) };
    assert!(out.ledger.history.contains(&(fresh(1).deltas, refuted)));
    assert_eq!(out.stop, Stop::Published);
    assert_eq!(out.control.unwrap().id, id(0, 0));

    // Its silence in a later image is no acceptance. Its acceptance is.
    for (second, stop) in [(vec![true], Stop::Rejected), (vec![true, true], Stop::Published)] {
        let (out, _) = play(shot(id(0, 0), &[true, false]), vec![shot(id(1, 0), &second)]);
        assert_eq!(out.stop, stop);
    }
}

/// A driver that never runs dry and never earns a judgment. The first two
/// images are judged, with two readers rejected in each, and every later
/// round proposes again. A twin of each script has all readers accepted.
#[test]
fn wp583_rounds_without_a_judgment_come_to_an_end() {
    type Next = fn(usize, bool) -> Option<Shot>;
    fn image(overlay: u32, ok: bool) -> Shot {
        shot(id(overlay, 0), &[true, ok, ok])
    }
    let cases: [(&str, &str, Next); 6] = [
        ("unavailable", "projection_unavailable", |_, _| None),
        ("equal to the control", "unchanged", |_, ok| Some(image(1, ok))),
        // The replan changed the plan's identity and nothing else.
        ("another inventory", "plan_changed", |n, ok| {
            let mut next = image(1, ok);
            next.id.plan = digest(n as u32 + 1);
            Some(next)
        }),
        // New units each round for an image judged before. No reader is
        // worse in it, so the control goes to and fro between the two.
        ("judged before, to and fro", "already_judged", |n, ok| Some(image(n as u32 % 2, ok))),
        ("unavailable and unchanged in turn", "unchanged", |n, ok| {
            (n % 2 == 0).then(|| image(1, ok))
        }),
        // Two judged images, one of them refused every time.
        ("judged before and refuted", "already_judged", |n, ok| {
            let mut next = image(1 + n as u32 % 2, ok);
            if next.id.overlay == digest(2) {
                next.readers = answers(&[false, ok, ok]);
            }
            Some(next)
        }),
    ];
    for (name, reason, forever) in cases {
        for ok in [false, true] {
            let mut script = Script {
                shots: vec![image(1, ok)],
                forever: Some(Box::new(move |n| forever(n, ok))),
                offer: fresh,
                retry: None,
                generation: 0,
                judged: vec![],
            };
            let set = (0..3).map(digest).collect();
            let out =
                run(&mut script, image(0, ok), set, 40).unwrap_or_else(|e| panic!("{name}: {e}"));
            let refuted = u64::from(name.ends_with("refuted"));
            assert_eq!(out.judgments, 2 + refuted, "{name}");
            assert_eq!(out.generations.len() as u64, 1 + refuted + 8, "{name}");
            assert_eq!(out.forward_stop, "rounds_without_judgment", "{name}");
            let trace = report(&out);
            assert_eq!(trace.get("rounds_without_judgment"), Some(&Value::Int(8)), "{name}");
            assert_eq!(trace.get("last_round_reason").unwrap().as_str(), Some(reason), "{name}");
            // Published only on a control that was accepted whole.
            assert_eq!(out.stop, if ok { Stop::Published } else { Stop::Rejected }, "{name}");
            assert_eq!(out.states.contains(&State::Publish), ok, "{name}");
            assert_eq!(out.failure_readers.len(), if ok { 0 } else { 2 }, "{name}");
        }
    }
}

/// Two units offered in turn for ever, and one that was refuted offered for
/// ever. Neither is available a second time, so there is nothing to propose.
#[test]
fn wp583_the_same_units_in_turn_or_again_after_refutation_end_at_once() {
    for refuted in [false, true] {
        let mut script = Script {
            shots: vec![shot(id(1, 0), &[true, false])],
            forever: Some(Box::new(move |_| refuted.then(|| shot(id(2, 0), &[false, false])))),
            offer: if refuted { |n| fresh(n.min(2)) } else { |n| fresh(n % 2) },
            retry: None,
            generation: 0,
            judged: vec![],
        };
        let set = Readers::from([digest(0), digest(1)]);
        let out = run(&mut script, shot(id(0, 0), &[true, false]), set, 40).unwrap();
        assert_eq!(out.judgments, if refuted { 3 } else { 2 });
        assert_eq!(out.generations.len(), 2);
        assert_eq!(out.forward_stop, "nothing_to_propose");
        assert_eq!(out.stop, Stop::Rejected);
    }
}

/// A judgment starts the count again: a ladder can be walked past more
/// unavailable steps in all than the bound on those in a row.
#[test]
fn wp583_a_judgment_starts_the_count_of_empty_rounds_again() {
    let mut script = Script {
        shots: vec![],
        forever: Some(Box::new(|n| (n % 8 == 7).then(|| shot(id(n as u32, 0), &[n >= 39])))),
        offer: fresh,
        retry: None,
        generation: 0,
        judged: vec![],
    };
    let out = run(&mut script, shot(id(0, 0), &[false]), Readers::from([digest(0)]), 6).unwrap();
    assert_eq!(out.judgments, 6);
    assert_eq!(out.generations.len(), 40);
    assert_eq!(out.stop, Stop::Published);
}

/// Equal plan and overlay, different declared entities: two images.
#[test]
fn wp583_the_declared_set_alone_tells_two_images_apart_in_the_cache() {
    let first = shot(id(0, 0), &[false]);
    let worse = shot(id(1, 1), &[false]);
    let better = shot(id(1, 2), &[true]);
    let (out, script) = play(first, vec![worse, better]);
    assert_eq!(script.judged, [id(0, 0), id(1, 1), id(1, 2)]);
    assert_eq!(out.reuses, 0);
    assert_eq!(out.stop, Stop::Published);
    assert_eq!(out.control.unwrap().id, id(1, 2));
    // The converse: the second image is not accepted on the first one's word.
    let (out, script) =
        play(shot(id(0, 0), &[true]), vec![shot(id(1, 1), &[true]), shot(id(1, 2), &[false])]);
    assert_eq!(script.judged.len(), 3);
    assert_eq!(out.reuses, 0);
    assert_eq!(out.control.unwrap().id, id(1, 1));
}

/// Every call is answered from a seeded stream: verdicts that change from
/// one judgment to the next, unlisted readers, declarations that move,
/// projections that fail, repeated and new units, gates that flip.
struct Chaos {
    seed: u64,
    calls: u32,
    /// Every whole judgment: the final identity, the commands it rejected
    /// and what the gate says of it.
    log: Vec<(ImageId, Readers, bool)>,
    controls: Vec<(ImageId, BTreeMap<Digest, Reader>)>,
}

#[derive(Debug)]
struct Told {
    declared: Digest,
    gate: bool,
}

impl Chaos {
    fn roll(&mut self, n: u64) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) % n
    }
}

impl Driver for Chaos {
    type Image = (ImageId, Files);
    type Evidence = Told;
    type Error = &'static str;
    fn identity(&self, i: &Self::Image) -> ImageId {
        i.0
    }
    fn files<'a>(&self, i: &'a Self::Image) -> &'a Files {
        &i.1
    }
    fn judge(&mut self, i: &Self::Image) -> Result<Judgment<Told>, &'static str> {
        let mut readers = BTreeMap::new();
        for n in 0..4 {
            // Command 3 is not in the set. Any command can be left out.
            if self.roll(8) == 0 || n == 3 && self.roll(4) != 0 {
                continue;
            }
            let inputs = (0..3_u8).filter(|_| self.roll(2) == 0).map(|f| vec![f]).collect();
            let rows = Readers::from([digest(self.roll(3) as u32)]);
            let accepted = self.roll(6) != 0;
            let reader = Reader { accepted, rows, inputs: Rc::new(inputs), ..Reader::default() };
            readers.insert(digest(n), reader);
        }
        let declared = if self.roll(4) == 0 { digest(0) } else { i.0.declared };
        let gate = self.roll(8) != 0;
        let mut rejected: Readers =
            (0..3).map(digest).filter(|id| !readers.contains_key(id)).collect();
        rejected.extend(readers.iter().filter(|(_, r)| !r.accepted).map(|(&id, _)| id));
        self.log.push((ImageId { declared, ..i.0 }, rejected, gate));
        Ok(Judgment { evidence: Told { declared, gate }, readers })
    }
    fn judged_id(&self, original: ImageId, j: &Judgment<Told>) -> ImageId {
        ImageId { declared: j.evidence.declared, ..original }
    }
    fn gate(&self, j: &Judgment<Told>) -> bool {
        j.evidence.gate
    }
    fn retry(
        &mut self,
        _: &Self::Image,
        reader: Digest,
        old: &Judgment<Told>,
    ) -> Result<Retry<Told>, &'static str> {
        let declared = if self.roll(4) == 0 { digest(9) } else { old.evidence.declared };
        Ok(match self.roll(4) {
            0 => Retry::Rejected,
            1 => Retry::Disagreed,
            _ => Retry::Reconciled {
                reader: Reader { accepted: self.roll(4) != 0, ..old.readers[&reader].clone() },
                evidence: Told { declared, gate: old.evidence.gate },
            },
        })
    }
    fn propose(
        &mut self,
        c: &Control<Self::Image, Told>,
        _: &Ledger,
    ) -> Result<Vec<Unit>, &'static str> {
        self.controls.push((c.id, c.judgment.readers.clone()));
        self.calls += 1;
        if self.calls > 10_000 {
            return Err("the search has no end");
        }
        let n = if self.roll(20) == 0 { 0 } else { 1 + self.roll(6) };
        Ok((0..n).map(|_| fresh(self.roll(200) as usize)).collect())
    }
    fn project(
        &mut self,
        c: &Control<Self::Image, Told>,
        units: &[Unit],
    ) -> Result<Option<Self::Image>, &'static str> {
        if self.roll(8) == 0 {
            return Ok(None);
        }
        let mut files = c.image.1.clone();
        for delta in units.iter().flat_map(|u| &u.deltas) {
            if let Delta::Insert { anchor, .. } = delta {
                files.insert(vec![anchor[0] % 3], digest(u32::from(anchor[0] % 4)));
            }
        }
        Ok(Some(named(files, self.roll(3) as u32)))
    }
    fn compound(
        &mut self,
        _: &Control<Self::Image, Told>,
        _: &Unit,
        _: &BTreeMap<Digest, Reader>,
    ) -> Result<Option<Unit>, &'static str> {
        Ok((self.roll(2) == 0).then(|| fresh(200 + self.roll(50) as usize)))
    }
}

/// The overlay digest is made of the bytes, as the contract asks.
fn named(files: Files, declared: u32) -> (ImageId, Files) {
    let overlay = (0..3_u8).fold(0, |n, f| 5 * n + files.get(&vec![f]).map_or(0, |d| 1 + d[0]));
    (id(u32::from(overlay), declared), files)
}

/// Over many random drivers and every small budget: the search ends inside
/// its budget, and what it publishes was judged whole, every time with every
/// command accepted and the gate open. No control loses an accepted reader.
#[test]
fn wp583_no_sequence_of_answers_publishes_an_image_not_judged_whole_and_accepted() {
    let (mut published, mut after_trials, mut contradicted) = (0, 0, 0);
    for seed in 1..=20_000_u64 {
        let budget = seed % 13;
        let mut chaos = Chaos {
            seed: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1,
            calls: 0,
            log: vec![],
            controls: vec![],
        };
        let listed: Readers = (0..3).map(digest).collect();
        let out = run(&mut chaos, named(Files::new(), 0), listed.clone(), budget)
            .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        assert_eq!(out.judgments, chaos.log.len() as u64, "seed {seed}");
        assert!(out.judgments <= budget, "seed {seed}");
        assert!(out.generations.len() as u64 <= ROUNDS_WITHOUT_JUDGMENT * budget, "seed {seed}");
        contradicted += u32::from(out.forward_stop == "judgments_disagreed");
        assert_eq!(out.stop == Stop::Published, out.states.contains(&State::Publish));
        let Some(control) = out.control else {
            assert_eq!((budget, out.stop), (0, Stop::BudgetExhausted));
            continue;
        };
        chaos.controls.push((control.id, control.judgment.readers.clone()));
        for pair in chaos.controls.windows(2) {
            for (reader, before) in &pair[0].1 {
                assert!(!before.accepted || pair[1].1[reader].accepted, "seed {seed}");
            }
        }
        if out.stop != Stop::Published {
            continue;
        }
        published += 1;
        after_trials += u32::from(out.judgments > 1);
        let judged: Vec<_> = chaos.log.iter().filter(|(id, ..)| *id == control.id).collect();
        assert!(!judged.is_empty(), "seed {seed}: never judged");
        for (_, rejected, gate) in judged {
            assert!(rejected.is_empty() && *gate, "seed {seed}: {rejected:?} {gate}");
        }
        assert!(listed.iter().all(|r| control.judgment.readers[r].accepted), "seed {seed}");
    }
    // The property is not empty: all three ends are reached often.
    assert!(published > 500 && after_trials > 200 && contradicted > 200);
}
