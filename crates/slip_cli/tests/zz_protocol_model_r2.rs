//! Round 2 of the review model of the judged search. The driver takes every
//! answer from a tape (random with a fixed seed, or an exhaustive walk of short
//! tapes) and logs the raw whole judgments. Everything is checked from that log.
//! The four `zz_r2_*` scripts FAIL at the reviewed head. Each asserts a sentence
//! of the spec text as it is written there.
use slip_cli::migrate_run::protocol::*;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

fn d(n: u64) -> Digest {
    let mut b = [0; 32];
    b[..8].copy_from_slice(&n.to_le_bytes());
    b
}
const LISTED: u64 = 3;
const UNLISTED: [u64; 2] = [8, 9];

enum Tape {
    Random(u64),
    Walk { prefix: Vec<(usize, usize)>, at: usize, depth: usize },
}
impl Tape {
    fn pick(&mut self, n: usize) -> usize {
        match self {
            Tape::Random(s) => {
                *s ^= *s << 13;
                *s ^= *s >> 7;
                *s ^= *s << 17;
                (*s >> 11) as usize % n
            }
            Tape::Walk { prefix, at, depth } => {
                let i = *at;
                *at += 1;
                if i < prefix.len() {
                    return prefix[i].0;
                }
                if i < *depth {
                    prefix.push((0, n));
                }
                0
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Img {
    id: ImageId,
    files: Files,
}
#[derive(Clone, Debug, PartialEq)]
struct Ev {
    declared: Digest,
    gate: bool,
}
type Raw = BTreeMap<Digest, Reader>;
struct Model {
    tape: Tape,
    log: Vec<(ImageId, Img, Raw, bool, BTreeSet<UnitId>)>,
    units: BTreeSet<UnitId>,
    retries: Vec<(ImageId, Digest, bool)>,
    seen: Vec<Img>,
    fresh: u64,
    past: Vec<Unit>,
    calls: u64,
    rich: bool,
    // 0 mixed, 1 readers open every file, 2 projections that cost nothing,
    // 3 units offered again, joined and compounded in every way
    profile: u64,
}
fn img(files: Files, plan: u64, declared: u64) -> Img {
    let mut o = 7_u64;
    for (k, v) in &files {
        o = o.wrapping_mul(1_000_003) ^ u64::from(k[0]);
        o = o.wrapping_mul(1_000_003) ^ u64::from_le_bytes(v[..8].try_into().unwrap());
    }
    Img { id: ImageId { plan: d(plan), overlay: d(o), declared: d(declared) }, files }
}
impl Model {
    fn tick(&mut self) -> Result<(), &'static str> {
        self.calls += 1;
        if self.calls > 20_000 { Err("no end") } else { Ok(()) }
    }
    fn unit(&mut self) -> Unit {
        if self.profile == 3 && !self.past.is_empty() && self.tape.pick(2) == 0 {
            let i = self.tape.pick(self.past.len());
            let mut u = self.past[i].clone();
            if self.tape.pick(3) == 0 {
                let j = self.tape.pick(self.past.len());
                u.deltas.extend(self.past[j].deltas.clone());
            }
            return u;
        }
        let u = self.new_unit();
        self.past.push(u.clone());
        u
    }
    fn new_unit(&mut self) -> Unit {
        let k = self.tape.pick(if self.rich { 7 } else { 1 });
        self.fresh += 1;
        let n = self.fresh;
        let mut u = match k {
            0..=3 => Unit::one(Delta::Insert { kind: "import", anchor: d(n), text: d(n) }),
            4 => Unit::one(Delta::Step { site: d(n % 3), write: d(n) }),
            5 => Unit::one(Delta::Insert { kind: "hard_pin", anchor: d(n), text: d(n) }),
            _ => Unit::one(Delta::Insert { kind: "import", anchor: d(n / 2), text: d(n / 2) }),
        };
        if self.rich && self.tape.pick(3) == 0 {
            u.requesters.insert(d(0), BTreeSet::from([d(self.tape.pick(3) as u64)]));
        }
        u
    }
}
impl Driver for Model {
    type Image = Img;
    type Evidence = Ev;
    type Error = &'static str;
    fn identity(&self, i: &Img) -> ImageId {
        i.id
    }
    fn files<'a>(&self, i: &'a Img) -> &'a Files {
        &i.files
    }
    fn judge(&mut self, i: &Img) -> Result<Judgment<Ev>, &'static str> {
        self.tick()?;
        let mut raw = Raw::new();
        for n in (0..LISTED).chain(UNLISTED) {
            // 0 accept, 1 reject, 2 reject other rows, 3 missing
            let k = if n < LISTED {
                if self.rich {
                    [0, 0, 0, 0, 1, 2, 3][self.tape.pick(7)]
                } else if n < 2 {
                    self.tape.pick(4)
                } else {
                    0
                }
            } else if self.rich {
                [3, 3, 3, 3, 3, 3, 0, 1][self.tape.pick(8)]
            } else if n == 9 {
                [3, 1][self.tape.pick(2)]
            } else {
                3
            };
            if k == 3 {
                continue;
            }
            let inputs = if self.rich && self.profile == 0 {
                (0..3_u8).filter(|_| self.tape.pick(2) == 0).map(|f| vec![f]).collect()
            } else {
                (0..3_u8).map(|f| vec![f]).collect()
            };
            let rows = if k == 0 { BTreeSet::new() } else { BTreeSet::from([d(k as u64)]) };
            raw.insert(
                d(n),
                Reader {
                    accepted: k == 0,
                    untargeted: rows.clone(),
                    rows,
                    inputs: Rc::new(inputs),
                },
            );
        }
        let declared = if self.tape.pick(3) == 2 { d(0) } else { i.id.declared };
        let gate = if self.rich { self.tape.pick(8) != 7 } else { true };
        self.log.push((
            ImageId { declared, ..i.id },
            i.clone(),
            raw.clone(),
            gate,
            self.units.clone(),
        ));
        self.seen.push(i.clone());
        Ok(Judgment { evidence: Ev { declared, gate }, readers: raw })
    }
    fn judged_id(&self, o: ImageId, j: &Judgment<Ev>) -> ImageId {
        // plan and overlay are garbage on purpose: only declared may be taken
        ImageId {
            plan: d(991),
            overlay: d(992),
            declared: {
                let _ = o;
                j.evidence.declared
            },
        }
    }
    fn gate(&self, j: &Judgment<Ev>) -> bool {
        j.evidence.gate
    }
    fn retry(&mut self, i: &Img, r: Digest, j: &Judgment<Ev>) -> Result<Retry<Ev>, &'static str> {
        self.tick()?;
        assert!(!j.readers[&r].accepted, "retry of an accepted reader");
        let k = self.tape.pick(5);
        let id = ImageId { declared: j.evidence.declared, ..i.id };
        self.retries.push((id, r, k < 2));
        let ok = |a| Reader { accepted: a, ..j.readers[&r].clone() };
        Ok(match k {
            0 | 1 => Retry::Reconciled { reader: ok(true), evidence: j.evidence.clone() },
            2 => Retry::Reconciled { reader: ok(false), evidence: j.evidence.clone() },
            3 => Retry::Rejected,
            _ => Retry::Disagreed,
        })
    }
    fn propose(&mut self, c: &Control<Img, Ev>, _: &Ledger) -> Result<Vec<Unit>, &'static str> {
        self.tick()?;
        assert_eq!((c.image.id.plan, c.image.id.overlay), (c.id.plan, c.id.overlay));
        let n = if self.rich {
            [0, 1, 1, 2, 2, 3, 4, 5, 1, 2][self.tape.pick(10)]
        } else {
            1 + self.tape.pick(2)
        };
        Ok((0..n).map(|_| self.unit()).collect())
    }
    fn project(&mut self, c: &Control<Img, Ev>, us: &[Unit]) -> Result<Option<Img>, &'static str> {
        self.tick()?;
        self.units = us.iter().map(|u| u.deltas.clone()).collect();
        let k = self.tape.pick(if self.rich { 14 } else { 4 });
        let k = if self.profile == 2 && self.tape.pick(8) != 0 {
            [1, 2, 4, 5][self.tape.pick(4)]
        } else {
            k
        };
        let declared = if self.rich { self.tape.pick(3) as u64 } else { self.tape.pick(2) as u64 };
        Ok(match k {
            1 => None,
            2 => Some(self.seen[self.tape.pick(self.seen.len())].clone()), // an image judged before
            4 => Some(c.image.clone()),
            5 => Some(img(c.image.files.clone(), 5, 0)),
            _ => {
                let mut files = c.image.files.clone();
                for x in us.iter().flat_map(|u| &u.deltas) {
                    let (p, v) = match x {
                        Delta::Insert { anchor, .. } => (anchor[0] % 3, u64::from(anchor[0] % 4)),
                        Delta::Step { site, write } => (site[0], u64::from(write[0])),
                        Delta::Withdraw { .. } => (0, 0),
                    };
                    if v == 0 {
                        files.remove(&vec![p]);
                    } else {
                        files.insert(vec![p], d(v));
                    }
                }
                Some(img(files, 0, declared))
            }
        })
    }
    fn compound(
        &mut self,
        _: &Control<Img, Ev>,
        _: &Unit,
        bad: &BTreeMap<Digest, Reader>,
    ) -> Result<Option<Unit>, &'static str> {
        self.tick()?;
        assert!(bad.values().all(|r| !r.accepted));
        Ok(match self.tape.pick(if self.profile == 3 { 3 } else { 2 }) {
            0 => None,
            1 => Some(self.unit()),
            _ => Some(Unit::default()),
        })
    }
}

#[derive(Default, Debug)]
struct Stats {
    runs: u64,
    published: u64,
    published_after: u64,
    disagreed: u64,
    budget_mid_split: u64,
    budget_published: u64,
    rounds: u64,
    retry_stop: u64,
    reconciled_control: u64,
    unlisted: u64,
    changed: u64,
    hidden_disagreement: u64,
    false_disagreement: u64,
    gate: u64,
    max_rounds: u64,
    names_exact: u64,
    reconciled_not_named: u64,
}

fn accepted(raw: &Raw, r: &Digest) -> bool {
    raw.get(r).is_some_and(|x| x.accepted)
}

fn check(m: &Model, out: &Outcome<Img, Ev>, budget: u64, s: &mut Stats, tag: &str) {
    s.runs += 1;
    assert_eq!(out.judgments, m.log.len() as u64, "{tag}");
    assert!(out.judgments <= budget, "{tag}: over budget");
    assert!(out.generations.len() as u64 <= 8 * budget, "{tag}: rounds");
    s.max_rounds = s.max_rounds.max(out.generations.len() as u64);
    let Some(c) = &out.control else {
        assert_eq!(budget, 0);
        assert_ne!(out.stop, Stop::Published);
        return;
    };
    // the reader set: the listed ones and those that reject the first image
    let mut set: BTreeSet<Digest> = (0..LISTED).map(d).collect();
    set.extend(m.log[0].2.iter().filter(|(_, r)| !r.accepted).map(|(&i, _)| i));
    let whole = |raw: &Raw| {
        set.iter().all(|r| accepted(raw, r))
            && raw.values().zip(raw.keys()).all(|(x, id)| {
                x.accepted || {
                    let _ = id;
                    false
                }
            })
    };
    let of: Vec<_> = m.log.iter().filter(|l| l.0 == c.id).collect();
    assert!(!of.is_empty(), "{tag}: control never judged");
    assert!(
        of.iter().any(|l| l.1.files == c.image.files && l.1.id.overlay == c.image.id.overlay),
        "{tag}: other bytes"
    );
    let good = of.iter().all(|l| whole(&l.2) && l.3);
    let disagreed = out.forward_stop == "judgments_disagreed";
    // (a), (c), (d), (e): publication exactly when every whole judgment of the
    // control's identity accepted every reader and the gate; never otherwise.
    if out.stop == Stop::Published {
        assert!(good, "{tag}: WRONG IMAGE PUBLISHED {:?}", of);
        assert!(!disagreed);
        s.published += 1;
        s.published_after += u64::from(
            out.generations
                .iter()
                .any(|g| g.trials.iter().any(|t| t.regressed.is_empty() && t.declined.is_none())),
        );
        assert!(out.failure_readers.is_empty());
    } else if !disagreed {
        assert!(!good, "{tag}: a good control was withheld: {:?} {}", out.stop, out.forward_stop);
        assert!(!out.states.contains(&State::Publish));
    }
    s.disagreed += u64::from(disagreed);
    s.gate += u64::from(out.stop == Stop::GateRejected);
    if out.forward_stop == "budget" {
        let split = out.ledger.history.iter().any(|(_, x)| *x == Decision::Declined("budget"));
        s.budget_mid_split += u64::from(split);
        s.budget_published += u64::from(split && out.stop == Stop::Published);
    }
    s.rounds += u64::from(out.forward_stop == "rounds_without_judgment");
    s.retry_stop += u64::from(matches!(
        out.forward_stop,
        "regression_without_difference" | "reader_retry_disagreed"
    ));
    // replay the trace against the raw log
    let normal = |raw: &Raw| -> Raw {
        let mut n: Raw = raw
            .iter()
            .filter(|(i, r)| !r.accepted || set.contains(*i))
            .map(|(i, r)| (*i, r.clone()))
            .collect();
        for r in &set {
            n.entry(*r).or_default();
        }
        n
    };
    let mut at = m.log[0].0;
    let mut held = normal(&m.log[0].2);
    let mut cache: BTreeMap<ImageId, Raw> = BTreeMap::from([(at, held.clone())]);
    let mut whole_of: BTreeMap<ImageId, (Raw, bool)> =
        BTreeMap::from([(at, (held.clone(), m.log[0].3))]);
    let mut next = 1;
    let mut hidden = false;
    let mut ended_by = Readers::new();
    let trials: Vec<_> = out.generations.iter().flat_map(|g| &g.trials).collect();
    for (i, t) in trials.iter().enumerate() {
        assert_eq!(t.control, Some(at), "{tag}: trial {i} started elsewhere");
        assert!(
            t.units.iter().flatten().all(|x| !matches!(x, Delta::Insert { kind: "hard_pin", .. })),
            "{tag}: pin"
        );
        if matches!(t.declined, Some("projection_unavailable" | "plan_changed")) {
            continue;
        }
        let id = t.image.unwrap();
        let mine = m.log.get(next).is_some_and(|l| l.0 == id && l.4 == t.units);
        if t.declined == Some("unchanged") && (t.reused || !mine) {
            continue;
        }
        if !t.reused {
            assert!(mine, "{tag}: trial {i} without its judgment");
            let (_, _, raw, gate, _) = &m.log[next];
            next += 1;
            let fresh = normal(raw);
            let differs = whole_of.get(&id).is_some_and(|(r, g)| *r != fresh || g != gate);
            if t.declined == Some("judgments_disagreed") {
                s.false_disagreement += u64::from(!differs);
                let old = &cache[&id];
                ended_by.extend(
                    old.keys().chain(fresh.keys()).filter(|r| old.get(*r) != fresh.get(*r)),
                );
                assert_eq!(i, trials.len() - 1);
                break;
            }
            hidden |= differs;
            whole_of.insert(id, (fresh.clone(), *gate));
            cache.insert(id, fresh);
        }
        if t.declined == Some("unchanged") {
            continue;
        }
        let mut now = cache[&id].clone();
        let lost: BTreeSet<Digest> = now
            .iter()
            .filter(|(r, x)| !x.accepted && held.get(*r).is_none_or(|h| h.accepted))
            .map(|(r, _)| *r)
            .collect();
        // what the one-reader checks put right for this identity
        for r in &lost {
            if !t.regressed.contains(r)
                && m.retries.iter().any(|(ri, rr, ok)| *ri == id && rr == r && *ok)
            {
                if set.contains(r) {
                    now.get_mut(r).unwrap().accepted = true;
                } else {
                    now.remove(r);
                }
            }
        }
        let left: BTreeSet<Digest> = now
            .iter()
            .filter(|(r, x)| !x.accepted && held.get(*r).is_none_or(|h| h.accepted))
            .map(|(r, _)| *r)
            .collect();
        s.unlisted += u64::from(left.iter().any(|r| !set.contains(r)));
        let stopped = i == trials.len() - 1
            && matches!(
                out.forward_stop,
                "regression_without_difference" | "reader_retry_disagreed"
            );
        if stopped {
            assert!(!t.regressed.is_empty() && t.regressed.is_subset(&left), "{tag}");
            ended_by.extend(&t.regressed);
            break;
        }
        assert_eq!(t.regressed, left, "{tag}: trial {i} regressions");
        let improved: BTreeSet<Digest> =
            held.iter().filter(|(r, h)| !h.accepted && now[*r].accepted).map(|(r, _)| *r).collect();
        let changed: BTreeSet<Digest> = held
            .iter()
            .filter(|(r, h)| !h.accepted && !now[*r].accepted && now[*r].rows != h.rows)
            .map(|(r, _)| *r)
            .collect();
        assert_eq!(t.improved, improved, "{tag}");
        assert_eq!(t.changed, changed, "{tag}");
        s.changed += u64::from(!changed.is_empty());
        cache.insert(id, now.clone());
        if left.is_empty() {
            at = id;
            held = now;
        }
    }
    assert_eq!(c.id, at, "{tag}: final control");
    if !disagreed {
        assert_eq!(next, m.log.len(), "{tag}: every judgment is in the trace");
    }
    s.hidden_disagreement += u64::from(hidden);
    // `failure_readers` as documented: nobody if published, else those the
    // control's whole judgments reject and those that ended the search.
    if out.stop != Stop::Published {
        let now: Readers = held.iter().filter(|(_, r)| !r.accepted).map(|(&i, _)| i).collect();
        let mut named = now.clone();
        for l in &of {
            named.extend(normal(&l.2).iter().filter(|(_, r)| !r.accepted).map(|(i, _)| *i));
        }
        named.extend(&ended_by);
        if named == out.failure_readers {
            s.names_exact += 1;
        } else {
            // Only a contradicted search may leave out a reconciled reader.
            assert!(disagreed, "{tag}: {named:?} {:?}", out.failure_readers);
            assert_eq!(out.failure_readers, &now | &ended_by, "{tag}");
            s.reconciled_not_named += 1;
        }
    }
    s.reconciled_control += u64::from(m.retries.iter().any(|(i, _, ok)| *ok && *i == c.id));
}

fn one(
    tape: Tape,
    rich: bool,
    profile: u64,
    budget: u64,
) -> (Model, Result<Outcome<Img, Ev>, &'static str>) {
    let mut m = Model {
        tape,
        log: vec![],
        units: BTreeSet::new(),
        retries: vec![],
        seen: vec![],
        fresh: 0,
        past: vec![],
        calls: 0,
        rich,
        profile,
    };
    let first = img(Files::new(), 0, 0);
    let out = run(&mut m, first, (0..LISTED).map(d).collect(), budget);
    (m, out)
}

#[test]
fn zz_random_drivers() {
    let n: u64 = std::env::var("ZZ_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(200_000);
    let mut s = Stats::default();
    for seed in 1..=n {
        let budget = seed % 17;
        let (m, out) = one(
            Tape::Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x4220_0001 | 1),
            true,
            seed % 4,
            budget,
        );
        check(
            &m,
            &out.unwrap_or_else(|e| panic!("seed {seed}: {e}")),
            budget,
            &mut s,
            &format!("seed {seed}"),
        );
    }
    println!("random seeds 1..={n} {s:?}");
    assert!(
        s.published_after > 100 && s.budget_mid_split > 100 && s.disagreed > 100 && s.rounds > 100
    );
}

#[test]
fn zz_every_short_tape() {
    let depth: usize = std::env::var("ZZ_DEPTH").ok().and_then(|v| v.parse().ok()).unwrap_or(13);
    let mut s = Stats::default();
    for budget in 0..=4 {
        let mut prefix: Vec<(usize, usize)> = vec![];
        loop {
            let (m, out) = one(Tape::Walk { prefix, at: 0, depth }, false, 1, budget);
            let Tape::Walk { prefix: p, .. } = &m.tape else { unreachable!() };
            let mut p = p.clone();
            check(
                &m,
                &out.unwrap_or_else(|e| panic!("{p:?}: {e}")),
                budget,
                &mut s,
                &format!("{p:?}"),
            );
            while let Some((v, n)) = p.pop() {
                if v + 1 < n {
                    p.push((v + 1, n));
                    break;
                }
            }
            if p.is_empty() {
                break;
            }
            prefix = p;
        }
    }
    println!("walk depth {depth} {s:?}");
}

/// The proof-of-judgment rule on both orders of an old and a fresh answer
/// under one key, for each difference a judgment can have.
struct Two {
    answers: Vec<(ImageId, Digest, Raw, bool)>,
    at: usize,
    retry: Option<bool>,
    more: usize,
    plays: usize,
}
impl Driver for Two {
    type Image = Img;
    type Evidence = Ev;
    type Error = &'static str;
    fn identity(&self, i: &Img) -> ImageId {
        i.id
    }
    fn files<'a>(&self, i: &'a Img) -> &'a Files {
        &i.files
    }
    fn judge(&mut self, i: &Img) -> Result<Judgment<Ev>, &'static str> {
        let a = &self.answers[self.at];
        self.at += 1;
        assert_eq!(a.0, i.id);
        Ok(Judgment { evidence: Ev { declared: a.1, gate: a.3 }, readers: a.2.clone() })
    }
    fn judged_id(&self, o: ImageId, j: &Judgment<Ev>) -> ImageId {
        ImageId { declared: j.evidence.declared, ..o }
    }
    fn gate(&self, j: &Judgment<Ev>) -> bool {
        j.evidence.gate
    }
    fn retry(&mut self, _: &Img, r: Digest, j: &Judgment<Ev>) -> Result<Retry<Ev>, &'static str> {
        if self.retry.take() != Some(true) {
            return Ok(Retry::Rejected);
        }
        Ok(Retry::Reconciled {
            reader: Reader { accepted: true, rows: BTreeSet::new(), ..j.readers[&r].clone() },
            evidence: j.evidence.clone(),
        })
    }
    fn propose(&mut self, _: &Control<Img, Ev>, _: &Ledger) -> Result<Vec<Unit>, &'static str> {
        self.plays += 1;
        Ok(if self.plays <= self.more {
            vec![Unit::one(Delta::Insert {
                kind: "import",
                anchor: d(self.plays as u64),
                text: d(0),
            })]
        } else {
            vec![]
        })
    }
    fn project(&mut self, _: &Control<Img, Ev>, _: &[Unit]) -> Result<Option<Img>, &'static str> {
        Ok(self
            .answers
            .get(self.plays)
            .map(|a| Img { id: a.0, files: Files::from([(b"a".to_vec(), a.0.overlay)]) }))
    }
}
fn at(o: u64, decl: u64) -> ImageId {
    ImageId { plan: d(0), overlay: d(o), declared: d(decl) }
}
fn says(accepted: bool, row: u64, file: &str) -> Raw {
    let rows = if accepted { BTreeSet::new() } else { BTreeSet::from([d(row)]) };
    Raw::from([(
        d(0),
        Reader {
            accepted,
            untargeted: BTreeSet::new(),
            rows,
            inputs: Rc::new(BTreeSet::from([file.as_bytes().to_vec()])),
        },
    )])
}
fn two(answers: Vec<(ImageId, Digest, Raw, bool)>, retry: Option<bool>) -> Outcome<Img, Ev> {
    let more = answers.len() - 1;
    let first = Img { id: answers[0].0, files: Files::new() };
    run(&mut Two { answers, at: 0, retry, more, plays: 0 }, first, BTreeSet::from([d(0)]), 40)
        .unwrap()
}

#[test]
fn zz_both_orders_of_two_answers_under_one_key() {
    // 0 accepted, 1 rejected row 1, 2 rejected row 2, 3 accepted but the gate is shut
    let kinds = [(true, 0, true), (false, 1, true), (false, 2, true), (true, 0, false)];
    for first_ok in [true, false] {
        for old in 0..4 {
            for fresh in 0..4 {
                for between in [false, true] {
                    let ans = |k: usize| says(kinds[k].0, kinds[k].1, "a");
                    let mut a = vec![
                        (at(0, 0), d(0), says(first_ok, 5, "a"), true),
                        (at(1, 3), d(3), ans(old), kinds[old].2),
                    ];
                    if between {
                        a.push((at(2, 3), d(3), says(true, 0, "a"), true));
                    }
                    a.push((at(1, 7), d(3), ans(fresh), kinds[fresh].2));
                    let out = two(a, None);
                    let c = out.control.as_ref().unwrap();
                    if old != fresh {
                        assert_eq!(
                            out.forward_stop, "judgments_disagreed",
                            "{first_ok} {old} {fresh} {between}"
                        );
                        assert_ne!(out.stop, Stop::Published);
                    } else {
                        assert_ne!(out.forward_stop, "judgments_disagreed");
                        if out.stop == Stop::Published {
                            assert!(c.id != at(1, 3) || old == 0);
                        }
                    }
                }
            }
        }
    }
}

/// A reader rejected with the same rows before and after is not `changed`.
/// Passes at the reviewed head. No test of the pull request asserts it.
#[test]
fn zz_a_rejected_reader_with_the_same_rows_is_not_changed() {
    let out = two(
        vec![
            (at(0, 0), d(0), says(false, 1, "a"), true),
            (at(1, 0), d(0), says(false, 1, "a"), true),
        ],
        None,
    );
    let trial = &out.generations[0].trials[0];
    assert!(trial.regressed.is_empty() && trial.improved.is_empty());
    assert!(trial.changed.is_empty());
}

/// A search that ends on a failed one-reader check, on a control that rejects
/// another reader. Fixed in round 2: passes.
#[test]
fn zz_the_outcome_names_the_reader_whose_check_ended_the_search() {
    let bad = says(false, 4, "a").remove(&d(0)).unwrap();
    let mut before = says(true, 0, "b");
    let mut after = says(false, 1, "b");
    before.insert(d(1), bad.clone());
    after.insert(d(1), bad);
    let answers = vec![(at(0, 0), d(0), before, true), (at(1, 0), d(0), after, true)];
    let mut driver = Two { answers, at: 0, retry: None, more: 1, plays: 0 };
    let first = Img { id: at(0, 0), files: Files::new() };
    let out = run(&mut driver, first, BTreeSet::from([d(0), d(1)]), 40).unwrap();
    assert_eq!(out.stop, Stop::RegressionWithoutDifference);
    assert!(out.failure_readers.contains(&d(0)));
}

/// Every field of the report over many drivers, for comparing two builds.
#[test]
#[ignore = "writes a file"]
fn zz_dump() {
    use std::io::Write;
    let mut f =
        std::io::BufWriter::new(std::fs::File::create(std::env::var("ZZ_DUMP").unwrap()).unwrap());
    for seed in 1..=60_000_u64 {
        let budget = seed % 17;
        let (_, out) = one(
            Tape::Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x4220_0001 | 1),
            true,
            seed % 4,
            budget,
        );
        let text = match out {
            Ok(out) => format!(
                "{:?} {:?} {}",
                out.stop,
                out.failure_readers,
                slip_model::json::write_compact(&report(&out)).unwrap()
            ),
            Err(e) => e.to_owned(),
        };
        // FNV-1a, stable across builds
        let h = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
        writeln!(f, "{seed} {h:016x}").unwrap();
    }
}

/// One of the two answers under a key also has a rejection by a reader
/// outside the set. They differ, so nothing is published. Passes at the
/// reviewed head. Comparing the readers of one answer only publishes here.
#[test]
fn zz_an_unlisted_rejection_in_either_of_two_answers_is_a_contradiction() {
    let plain = says(true, 0, "a");
    let mut more = plain.clone();
    more.insert(d(9), says(false, 1, "a").remove(&d(0)).unwrap());
    // the control's identity is judged again, now with the rejection
    let out = two(
        vec![(at(1, 3), d(3), plain.clone(), true), (at(1, 7), d(3), more.clone(), true)],
        None,
    );
    assert_eq!((out.stop, out.forward_stop), (Stop::Rejected, "judgments_disagreed"));
    // a refused trial's identity is judged again, now without the rejection
    let out = two(
        vec![
            (at(0, 0), d(0), plain.clone(), true),
            (at(1, 3), d(3), more, true),
            (at(1, 7), d(3), plain, true),
        ],
        None,
    );
    assert_eq!((out.stop, out.forward_stop), (Stop::Rejected, "judgments_disagreed"));
}

/// Round 2. One written image per round, any number of readers, and scripted
/// answers for `retry` and `compound`.
struct Script {
    shots: Vec<(Img, Raw)>,
    units: Vec<Unit>,
    by_units: bool,
    extra: Option<Unit>,
    asked: usize,
    round: usize,
}
impl Driver for Script {
    type Image = Img;
    type Evidence = Ev;
    type Error = &'static str;
    fn identity(&self, i: &Img) -> ImageId {
        i.id
    }
    fn files<'a>(&self, i: &'a Img) -> &'a Files {
        &i.files
    }
    fn judge(&mut self, i: &Img) -> Result<Judgment<Ev>, &'static str> {
        let raw = self.shots.iter().find(|s| s.0.id == i.id).unwrap().1.clone();
        // "advertised as 7" is judged as declaration 3
        let declared = if i.id.declared == d(7) { d(3) } else { i.id.declared };
        Ok(Judgment { evidence: Ev { declared, gate: true }, readers: raw })
    }
    fn judged_id(&self, o: ImageId, j: &Judgment<Ev>) -> ImageId {
        ImageId { declared: j.evidence.declared, ..o }
    }
    fn gate(&self, _: &Judgment<Ev>) -> bool {
        true
    }
    fn retry(&mut self, _: &Img, r: Digest, j: &Judgment<Ev>) -> Result<Retry<Ev>, &'static str> {
        Ok(Retry::Reconciled {
            reader: Reader { accepted: true, rows: BTreeSet::new(), ..j.readers[&r].clone() },
            evidence: j.evidence.clone(),
        })
    }
    fn propose(&mut self, _: &Control<Img, Ev>, _: &Ledger) -> Result<Vec<Unit>, &'static str> {
        self.round += 1;
        Ok(if self.by_units {
            if self.round == 1 { self.units.clone() } else { vec![] }
        } else {
            self.units.get(self.round - 1).cloned().into_iter().collect()
        })
    }
    fn project(&mut self, c: &Control<Img, Ev>, u: &[Unit]) -> Result<Option<Img>, &'static str> {
        if !self.by_units {
            return Ok(Some(self.shots[self.round].0.clone()));
        }
        // the overlay is a set of bits, one per delta
        let mut bits = u64::from_le_bytes(c.id.overlay[..8].try_into().unwrap());
        for x in u.iter().flat_map(|u| &u.deltas) {
            match x {
                Delta::Insert { anchor, .. } => bits |= 1 << anchor[0],
                Delta::Withdraw { target } => {
                    let Delta::Insert { anchor, .. } = &**target else { unreachable!() };
                    bits &= !(1 << anchor[0]);
                }
                Delta::Step { .. } => unreachable!(),
            }
        }
        Ok(self.shots.iter().find(|s| s.0.id.overlay == d(bits)).map(|s| s.0.clone()))
    }
    fn compound(
        &mut self,
        _: &Control<Img, Ev>,
        _: &Unit,
        _: &BTreeMap<Digest, Reader>,
    ) -> Result<Option<Unit>, &'static str> {
        self.asked += 1;
        Ok(self.extra.clone())
    }
}
fn ins(n: u64) -> Delta {
    Delta::Insert { kind: "import", anchor: d(n), text: d(n) }
}
fn all(answers: &[(bool, u64, &str)]) -> Raw {
    (0..).zip(answers).map(|(n, a)| (d(n), says(a.0, a.1, a.2).remove(&d(0)).unwrap())).collect()
}
fn bytes(id: ImageId, files: &[(&str, u64)]) -> Img {
    Img { id, files: files.iter().map(|(p, n)| (p.as_bytes().to_vec(), d(*n))).collect() }
}

/// Spec section 3: a reconciled image is not published and "the outcome lists
/// that reader". It does if the search ends in any other way, but not if two
/// answers for ANOTHER image contradict each other: reader 0 kept the control
/// from being published and `failure_readers` holds only reader 1.
#[test]
fn zz_r2_a_contradicted_search_names_the_reader_of_a_reconciled_control() {
    let shots = vec![
        (bytes(at(0, 3), &[]), all(&[(true, 0, "b"), (true, 0, "a")])),
        // whole: reader 0 rejects; the one-reader check accepts it
        (bytes(at(1, 3), &[("a", 1)]), all(&[(false, 1, "b"), (true, 0, "a")])),
        // refused: reader 1 gets worse
        (bytes(at(2, 3), &[("a", 2)]), all(&[(true, 0, "b"), (false, 1, "a")])),
        // the same image again, now accepted
        (bytes(at(2, 7), &[("a", 2)]), all(&[(true, 0, "b"), (true, 0, "a")])),
    ];
    for last in [3, 4] {
        let first = shots[0].0.clone();
        let mut s = Script {
            shots: shots[..last].to_vec(),
            units: (1..last as u64).map(|n| Unit::one(ins(n))).collect(),
            by_units: false,
            extra: None,
            asked: 0,
            round: 0,
        };
        let out = run(&mut s, first, Readers::from([d(0), d(1)]), 40).unwrap();
        assert_ne!(out.stop, Stop::Published);
        assert_eq!(out.control.as_ref().unwrap().id, at(1, 3));
        println!(
            "{} {:?}",
            out.forward_stop,
            out.failure_readers.iter().map(|r| r[0]).collect::<Vec<_>>()
        );
        assert!(out.failure_readers.contains(&d(0)), "{}", out.forward_stop);
    }
}

/// Spec section 1: after the control moved an extra repair "needs the same
/// bytes for the harmed and the helped readers as in the refuted trial". Unit
/// 0 helps readers 1 and 2. Units 2 and 3 then
/// change the file of one reader, or a file nobody opens.
#[test]
fn zz_r2_an_extra_repair_needs_the_bytes_of_every_helped_reader() {
    for moved in ["free", "one", "two"] {
        // reader 0 opens a, reader 1 opens one, reader 2 opens two
        let says0 = |ok0, h| all(&[(ok0, 1, "a"), (h, 2, "one"), (h, 3, "two")]);
        let with = |mut f: Vec<(&'static str, u64)>, n| {
            f.retain(|x| x.0 != moved);
            f.push((moved, n));
            f
        };
        let solo = vec![("a", 1), ("one", 1), ("two", 1)];
        // Units 1 to 3 have no projection of their own, so unit 0 is tried
        // alone. Units 2 and 3 then pass together and write the file `moved`.
        let shots = vec![
            (bytes(at(0, 0), &[]), says0(true, false)),
            (bytes(at(1, 0), &solo), says0(false, true)),
            (bytes(at(3, 0), &solo), says0(false, true)),
            (bytes(at(12, 0), &with(vec![], 6)), says0(true, false)),
            (bytes(at(13, 0), &with(solo.clone(), 7)), says0(false, true)),
            (bytes(at(15, 0), &with(solo.clone(), 8)), says0(false, true)),
        ];
        let first = shots[0].0.clone();
        let mut s = Script {
            shots,
            units: (0..4).map(|n| Unit::one(ins(n))).collect(),
            by_units: true,
            extra: Some(Unit::one(ins(4))),
            asked: 0,
            round: 0,
        };
        let out = run(&mut s, first, (0..3).map(d).collect(), 40).unwrap();
        let g = &out.generations[0];
        println!(
            "{moved}: asked {} accepted {} trials {}",
            s.asked,
            g.accepted.len(),
            g.trials.len()
        );
        assert_eq!(out.control.as_ref().unwrap().id, at(12, 0));
        assert_eq!(s.asked, usize::from(moved == "free"), "{moved} moved");
    }
}

/// Spec section 1: "An insert that was accepted is itself offered for
/// withdrawal if rows ... had asked for it and all of them are still there."
/// Of a unit with two inserts, asked for by one row that stays, only the first
/// is offered.
#[test]
fn zz_r2_every_ineffective_insert_of_a_unit_is_offered_for_withdrawal() {
    let shots = (0..4)
        .map(|n| (bytes(at(n, 0), &[("a", n + 1)]), all(&[(false, 7, "a")])))
        .collect::<Vec<_>>();
    let mut both = Unit::new([ins(0), ins(1)]);
    both.requesters.insert(d(0), Readers::from([d(7)]));
    let first = shots[0].0.clone();
    let mut s =
        Script { shots, units: vec![both], by_units: true, extra: None, asked: 0, round: 0 };
    let out = run(&mut s, first, Readers::from([d(0)]), 40).unwrap();
    let c = out.control.as_ref().unwrap();
    println!("image bits {} accepted units {:?}", c.id.overlay[0], c.accepted.len());
    for n in 0..2 {
        let w = Unit::one(Delta::Withdraw { target: Box::new(ins(n)) }).deltas;
        assert!(out.ledger.history.iter().any(|(u, _)| *u == w), "insert {n}");
    }
}

/// The same search with the withdrawal accepted: the control's image still has
/// insert 1, but the control's set of accepted units and `forward_accepted` in
/// the report are empty, and a unit that contains insert 1 is never offered.
#[test]
fn zz_r2_a_part_that_stays_in_the_image_stays_in_the_accepted_set() {
    let shots = (0..8)
        .map(|n| (bytes(at(n, 0), &[("a", n + 1)]), all(&[(n > 3, 7, "a")])))
        .collect::<Vec<_>>();
    let mut both = Unit::new([ins(0), ins(1)]);
    both.requesters.insert(d(0), Readers::from([d(7)]));
    let first = shots[0].0.clone();
    let mut s =
        Script { shots, units: vec![both], by_units: true, extra: None, asked: 0, round: 0 };
    let out = run(&mut s, first, Readers::from([d(0)]), 40).unwrap();
    let c = out.control.as_ref().unwrap();
    assert_eq!(c.id, at(2, 0), "insert 1 is in the image");
    assert!(c.accepted.iter().flatten().any(|x| *x == ins(1)), "accepted: {:?}", c.accepted);
}
