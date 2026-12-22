//! Round 3 of the review model of the judged search. The driver takes every
//! answer from a tape (random with a fixed seed, or an exhaustive walk of short
//! tapes) and logs the raw whole judgments. Everything is checked from that log.
//! `Honest` is a second driver whose image and verdicts are functions of the
//! parts the image is made of. The `zz_r3_text_*` scripts FAIL at the reviewed
//! head: each asserts a sentence of the text as it is written there.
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
    // the steps and inserts it is made of
    parts: UnitId,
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
    Img {
        id: ImageId { plan: d(plan), overlay: d(o), declared: d(declared) },
        files,
        parts: UnitId::new(),
    }
}
impl Model {
    fn tick(&mut self) -> Result<(), &'static str> {
        self.calls += 1;
        if self.calls > 20_000 { Err("no end") } else { Ok(()) }
    }
    fn unit(&mut self) -> Unit {
        if self.profile >= 3 && !self.past.is_empty() && self.tape.pick(2) == 0 {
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
        if self.profile == 4 {
            return self.joint_unit();
        }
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
impl Model {
    /// One to four parts: inserts, steps at two sites, withdrawals of either.
    fn joint_unit(&mut self) -> Unit {
        let mut u = Unit::default();
        for _ in 0..1 + self.tape.pick(4) {
            self.fresh += 1;
            let n = if self.tape.pick(3) == 0 {
                1 + self.tape.pick(self.fresh as usize) as u64
            } else {
                self.fresh
            };
            let insert = Delta::Insert { kind: "import", anchor: d(n), text: d(n) };
            let step = Delta::Step { site: d(n % 2), write: d(n) };
            u.deltas.insert(match self.tape.pick(8) {
                0..=3 => insert,
                4 | 5 => step,
                6 => Delta::Withdraw { target: Box::new(insert) },
                _ => Delta::Withdraw { target: Box::new(step) },
            });
        }
        if self.tape.pick(3) != 0 {
            let row = d(1 + self.tape.pick(2) as u64);
            u.requesters.insert(d(self.tape.pick(3) as u64), BTreeSet::from([row]));
        }
        u
    }
}
/// The parts once these units are applied, in order, and the deltas of one
/// unit in the order of the set.
fn applied(mut parts: UnitId, units: &[Unit]) -> UnitId {
    for x in units.iter().flat_map(|u| &u.deltas) {
        match x {
            Delta::Withdraw { target } => {
                parts.remove(&**target);
            }
            Delta::Step { site, .. } => {
                parts.retain(|p| !matches!(p, Delta::Step { site: s, .. } if s == site));
                parts.insert(x.clone());
            }
            Delta::Insert { .. } => {
                parts.insert(x.clone());
            }
        }
    }
    parts
}
fn adds(units: &BTreeSet<UnitId>) -> UnitId {
    units.iter().flatten().filter(|x| !matches!(x, Delta::Withdraw { .. })).cloned().collect()
}
/// What the trace must say of the units, whatever the driver did.
fn check_units<I, E>(out: &Outcome<I, E>, parts: &UnitId, tag: &str) {
    let c = out.control.as_ref().unwrap();
    assert_eq!(&adds(&c.accepted), parts, "{tag}: accepted is not the image");
    assert_eq!(c.accepted.iter().flatten().count(), {
        let all: UnitId = c.accepted.iter().flatten().cloned().collect();
        all.len()
    });
    let mut last: BTreeMap<&UnitId, &Decision> = BTreeMap::new();
    let mut entered: BTreeSet<&Delta> = BTreeSet::new();
    let mut refuted: BTreeMap<&Delta, u32> = BTreeMap::new();
    for (u, x) in &out.ledger.history {
        last.insert(u, x);
        if matches!(x, Decision::Refuted { .. }) {
            u.iter().for_each(|x| *refuted.entry(x).or_default() += 1);
        }
    }
    let _ = entered.len();
    for u in &c.accepted {
        assert_eq!(last.get(u), Some(&&Decision::Accepted), "{tag}: state of an accepted unit");
    }
    for (u, x) in &last {
        if **x == Decision::Accepted && !c.accepted.contains(*u) {
            // nothing of its own is left
            let own = applied(UnitId::new(), &[Unit::new((*u).iter().cloned())]);
            assert!(own.is_empty(), "{tag}: {u:?} is accepted in the ledger alone");
        }
    }
    // no part passes a trial twice, none is refuted three times
    for t in out.generations.iter().flat_map(|g| &g.trials) {
        if t.declined.is_none() && t.regressed.is_empty() {
            for x in t.units.iter().flatten() {
                assert!(entered.insert(x), "{tag}: {x:?} passed twice");
            }
        }
    }
    assert!(refuted.values().all(|n| *n <= 3), "{tag}: {refuted:?}");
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
        assert_eq!(adds(&c.accepted), c.image.parts, "accepted is not the image");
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
        let made = match k {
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
        };
        let parts = applied(c.image.parts.clone(), us);
        Ok(made.map(|i| Img { parts, ..i }))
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
    withdrawals: u64,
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
        let mut named = now;
        for l in &of {
            named.extend(normal(&l.2).iter().filter(|(_, r)| !r.accepted).map(|(i, _)| *i));
        }
        named.extend(&ended_by);
        assert_eq!(named, out.failure_readers, "{tag}: {}", out.forward_stop);
        s.names_exact += 1;
    }
    check_units(out, &c.image.parts, tag);
    let left = |u: &UnitId| u.iter().any(|x| matches!(x, Delta::Withdraw { .. }));
    s.withdrawals += trials
        .iter()
        .filter(|t| t.declined.is_none() && t.regressed.is_empty() && t.units.iter().any(left))
        .count() as u64;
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
    let from: u64 = std::env::var("ZZ_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let mut s = Stats::default();
    for seed in from..from + n {
        let budget = seed % 17;
        let (m, out) = one(
            Tape::Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x4220_0001 | 1),
            true,
            seed % 5,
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
    println!("random seeds {from}..{} {s:?}", from + n);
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
        Ok(self.answers.get(self.plays).map(|a| Img {
            id: a.0,
            files: Files::from([(b"a".to_vec(), a.0.overlay)]),
            parts: UnitId::new(),
        }))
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
    let first = Img { id: answers[0].0, files: Files::new(), parts: UnitId::new() };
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
    let first = Img { id: at(0, 0), files: Files::new(), parts: UnitId::new() };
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
            seed % 5,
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

/// A driver that keeps its word. An image is the parts it is made of. Reader r
/// opens some files and its verdict and rows are a function of their bytes.
struct Honest {
    seed: u64,
    rolls: u64,
    inputs: Vec<Rc<BTreeSet<Vec<u8>>>>,
    fresh: u64,
    judged: BTreeMap<ImageId, UnitId>,
    calls: u64,
    offers: usize,
}
fn mix(seed: u64, text: &str) -> u64 {
    let h = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64 ^ seed, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    (h ^ (h >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9) >> 20
}
impl Honest {
    fn roll(&mut self, n: u64) -> u64 {
        self.rolls += 1;
        mix(self.seed, &format!("roll {}", self.rolls)) % n
    }
    fn build(parts: UnitId) -> Img {
        let mut text = BTreeMap::<Vec<u8>, String>::new();
        for x in &parts {
            let (Delta::Insert { anchor: at, .. } | Delta::Step { site: at, .. }) = x else {
                unreachable!()
            };
            *text.entry(vec![at[0] % 4]).or_default() += &format!("{x:?}");
        }
        let files: Files = text.into_iter().map(|(k, t)| (k, d(mix(1, &t)))).collect();
        Img { parts, ..img(files, 0, 0) }
    }
}
impl Driver for Honest {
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
        assert!(self.judged.insert(i.id, i.parts.clone()).is_none(), "judged twice");
        let mut readers = Raw::new();
        for (n, inputs) in (0..).zip(&self.inputs) {
            let seen: Vec<_> = inputs.iter().map(|p| i.files.get(p)).collect();
            let mut rows = BTreeSet::new();
            for row in 1..=3 {
                if mix(self.seed, &format!("{n} {row} {seen:?}")) % 5 < 2 {
                    rows.insert(d(row));
                }
            }
            let accepted = rows.is_empty();
            let inputs = Rc::clone(inputs);
            readers.insert(d(n), Reader { accepted, rows, inputs, ..Reader::default() });
        }
        Ok(Judgment { evidence: Ev { declared: d(0), gate: true }, readers })
    }
    fn gate(&self, _: &Judgment<Ev>) -> bool {
        true
    }
    fn retry(&mut self, _: &Img, _: Digest, _: &Judgment<Ev>) -> Result<Retry<Ev>, &'static str> {
        Err("a verdict changed without its bytes")
    }
    fn propose(&mut self, c: &Control<Img, Ev>, _: &Ledger) -> Result<Vec<Unit>, &'static str> {
        self.calls += 1;
        if self.calls > 5_000 {
            return Err("no end");
        }
        assert_eq!(adds(&c.accepted), c.image.parts, "accepted is not the image");
        if self.offers == 0 {
            return Ok(vec![]);
        }
        self.offers -= 1;
        let n = 1 + self.roll(3);
        let rows: Vec<_> = c
            .judgment
            .readers
            .iter()
            .flat_map(|(r, x)| x.rows.iter().map(move |row| (*r, *row)))
            .collect();
        Ok((0..n)
            .map(|_| {
                let mut u = Unit::default();
                for _ in 0..=self.roll(3) {
                    self.fresh += 1;
                    let n = if self.roll(4) == 0 { 1 + self.roll(self.fresh) } else { self.fresh };
                    u.deltas.insert(if self.roll(3) == 0 {
                        Delta::Step { site: d(n % 3), write: d(n) }
                    } else {
                        Delta::Insert { kind: "import", anchor: d(n), text: d(n) }
                    });
                }
                if !rows.is_empty() {
                    let (r, row) = rows[self.roll(rows.len() as u64) as usize];
                    u.requesters.insert(r, BTreeSet::from([row]));
                }
                u
            })
            .collect())
    }
    fn project(&mut self, c: &Control<Img, Ev>, us: &[Unit]) -> Result<Option<Img>, &'static str> {
        Ok(Some(Self::build(applied(c.image.parts.clone(), us))))
    }
    fn compound(
        &mut self,
        _: &Control<Img, Ev>,
        _: &Unit,
        _: &BTreeMap<Digest, Reader>,
    ) -> Result<Option<Unit>, &'static str> {
        self.fresh += 1;
        Ok((self.roll(2) == 0).then(|| Unit::one(ins(self.fresh))))
    }
}

/// What an honest driver publishes is what it judged, with every reader
/// accepted. `accepted` is the image in every round. An insert is offered for
/// withdrawal once. Once the driver has nothing more to propose, the search
/// ends within as many rounds as there are withdrawals and extra repairs.
#[test]
fn zz_r3_honest_drivers() {
    let n: u64 = std::env::var("ZZ_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(20_000);
    let from: u64 = std::env::var("ZZ_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let (mut published, mut pairs, mut taken, mut back, mut most, mut tail) = (0, 0, 0, 0, 0, 0);
    let mut worse = 0;
    for seed in from..from + n {
        let mut h = Honest {
            seed: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15),
            rolls: 0,
            inputs: vec![],
            fresh: 0,
            judged: BTreeMap::new(),
            calls: 0,
            offers: 6,
        };
        for _ in 0..3 {
            let some = (0..4_u8).filter(|_| h.roll(2) == 0).map(|p| vec![p]).collect();
            h.inputs.push(Rc::new(some));
        }
        let tag = format!("honest seed {seed}");
        let budget = if seed % 3 == 0 { seed % 17 } else { 1_000 };
        let out = run(&mut h, Honest::build(UnitId::new()), (0..3).map(d).collect(), budget)
            .unwrap_or_else(|e| panic!("{tag}: {e}"));
        let Some(c) = &out.control else { continue };
        assert_eq!(h.judged[&c.id], c.image.parts, "{tag}");
        assert_eq!(out.stop == Stop::Published, c.rejected().is_empty(), "{tag}");
        assert!(out.judgments <= budget);
        published += u64::from(out.stop == Stop::Published);
        check_units(&out, &c.image.parts, &tag);
        most = most.max(out.judgments);
        tail = tail.max(out.generations.len());
        let mut offered = BTreeSet::new();
        let mut rows = BTreeMap::new();
        for g in &out.generations {
            let w: Vec<_> = g
                .proposed
                .iter()
                .filter(|u| u.deltas.iter().any(|x| matches!(x, Delta::Withdraw { .. })))
                .collect();
            pairs += u64::from(w.len() > 1);
            // a refuted withdrawal can come back once, joined with a repair
            for u in w.iter().filter(|u| u.deltas.len() == 1) {
                assert!(offered.insert(u.deltas.clone()), "{tag}: offered twice");
            }
            for t in &g.trials {
                let (Some(a), Some(b)) = (t.control, t.image) else { continue };
                rows.insert((a, b), ());
                let only_out =
                    t.units.iter().flatten().all(|x| matches!(x, Delta::Withdraw { .. }));
                if only_out && t.declined.is_none() && t.regressed.is_empty() {
                    taken += 1;
                    back += u64::from(t.reused);
                    worse += u64::from(!t.changed.is_empty());
                }
            }
        }
    }
    println!(
        "honest {from}..{}: published {published}, rounds with several withdrawals {pairs}, \
         withdrawals passed {taken}, onto a judged image {back}, with other rows on a rejected \
         reader {worse}, most judgments {most}, most rounds {tail}",
        from + n
    );
}
fn ins(n: u64) -> Delta {
    Delta::Insert { kind: "import", anchor: d(n), text: d(n) }
}
/// One written image per round, any number of readers, and scripted
/// answers for `retry` and `compound`.
struct Script {
    shots: Vec<(Img, Raw)>,
    /// What each round proposes.
    units: Vec<Vec<Unit>>,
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
        Ok(self.units.get(self.round - 1).cloned().unwrap_or_default())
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
fn all(answers: &[(bool, u64, &str)]) -> Raw {
    (0..).zip(answers).map(|(n, a)| (d(n), says(a.0, a.1, a.2).remove(&d(0)).unwrap())).collect()
}
fn bytes(id: ImageId, files: &[(&str, u64)]) -> Img {
    Img {
        id,
        files: files.iter().map(|(p, n)| (p.as_bytes().to_vec(), d(*n))).collect(),
        parts: UnitId::new(),
    }
}

fn both() -> Unit {
    let mut both = Unit::new([ins(0), ins(1)]);
    both.requesters.insert(d(0), Readers::from([d(7)]));
    both
}
fn rows(of: &[u64]) -> Raw {
    let rows: Readers = of.iter().map(|&n| d(n)).collect();
    let inputs = Rc::new(BTreeSet::from([b"a".to_vec()]));
    Raw::from([(d(0), Reader { accepted: rows.is_empty(), rows, inputs, ..Reader::default() })])
}

/// Spec section 1, withdrawals: "An insert that a reader needs stays." Row 7
/// asks for the unit {0, 1}. Insert 1 removes row 8 of the same reader, insert
/// 2 removes row 7, insert 0 does nothing. Both withdrawals pass together,
/// because the reader is rejected before and after. Insert 1 is then closed, so
/// the image {1, 2}, which every reader accepts, is never reached. With only the
/// first insert offered (the head of round 2) the search publishes {1, 2}.
#[test]
fn zz_r3_text_an_insert_that_a_reader_needs_stays() {
    let shots: Vec<_> = (0..8_u64)
        .map(|n| {
            let left: Vec<u64> =
                [(4, 7), (2, 8)].iter().filter(|(bit, _)| n & bit == 0).map(|x| x.1).collect();
            (bytes(at(n, 0), &[("a", n + 1)]), rows(&left))
        })
        .collect();
    let first = shots[0].0.clone();
    let units = vec![vec![both()], vec![], vec![Unit::one(ins(2))]];
    let mut s = Script { shots, units, by_units: true, extra: None, asked: 0, round: 0 };
    let out = run(&mut s, first, Readers::from([d(0)]), 40).unwrap();
    let t = &out.generations[1].trials[0];
    println!(
        "bits {} stop {:?} changed {} judgments {}",
        out.control.as_ref().unwrap().id.overlay[0],
        out.stop,
        t.changed.len(),
        out.judgments
    );
    assert!(out.control.as_ref().unwrap().id.overlay[0] & 2 != 0, "insert 1 is gone");
    assert_eq!(out.stop, Stop::Published);
}

/// The same loss with a unit of one insert, which the head of round 2 has too.
#[test]
fn zz_r3_a_lone_insert_that_removed_another_row_is_withdrawn_for_good() {
    let shots: Vec<_> = (0..8_u64)
        .map(|n| {
            let left: Vec<u64> =
                [(4, 7), (2, 8)].iter().filter(|(bit, _)| n & bit == 0).map(|x| x.1).collect();
            (bytes(at(n, 0), &[("a", n + 1)]), rows(&left))
        })
        .collect();
    let first = shots[0].0.clone();
    let mut lone = Unit::one(ins(1));
    lone.requesters.insert(d(0), Readers::from([d(7)]));
    let units = vec![vec![lone], vec![], vec![Unit::one(ins(2))]];
    let mut s = Script { shots, units, by_units: true, extra: None, asked: 0, round: 0 };
    let out = run(&mut s, first, Readers::from([d(0)]), 40).unwrap();
    assert_eq!(out.stop, Stop::Published);
}

/// Spec section 3, of an image that a one-reader check reconciled: "The outcome
/// lists that reader, however the search ends." If a later image is accepted,
/// the search ends as published (or on a later control) and nobody is listed.
#[test]
fn zz_r3_text_the_outcome_lists_a_reconciled_reader_however_the_search_ends() {
    let shots = vec![
        (bytes(at(0, 3), &[]), all(&[(true, 0, "b"), (true, 0, "a")])),
        (bytes(at(1, 3), &[("a", 1)]), all(&[(false, 1, "b"), (true, 0, "a")])),
        (bytes(at(2, 3), &[("a", 2)]), all(&[(true, 0, "b"), (true, 0, "a")])),
    ];
    let first = shots[0].0.clone();
    let units = vec![vec![Unit::one(ins(1))], vec![Unit::one(ins(2))]];
    let mut s = Script { shots, units, by_units: false, extra: None, asked: 0, round: 0 };
    let out = run(&mut s, first, Readers::from([d(0), d(1)]), 40).unwrap();
    assert_eq!((out.reader_retries, out.stop), (1, Stop::Published));
    assert_eq!(out.generations[0].control, Some(at(1, 3)), "the search went on from it");
    assert!(out.failure_readers.contains(&d(0)), "{:?}", out.failure_readers);
}

/// The doc of `wp583_two_withdrawals_that_fail_together_are_tried_apart_once`:
/// "the offer costs two judgments in all". Same shape: it costs one, since the
/// image without both inserts was judged as well.
#[test]
fn zz_r3_text_two_withdrawals_tried_apart_cost_two_judgments() {
    let shots = (0..4_u64)
        .map(|n| (bytes(at(n, 0), &[("a", n + 1)]), all(&[(false, 7, "a"), (n != 0, 1, "a")])))
        .collect::<Vec<_>>();
    // the first image has neither insert and reader 1 rejects it
    let first = shots[0].0.clone();
    let mut s = Script {
        shots,
        units: vec![vec![both()]],
        by_units: true,
        extra: None,
        asked: 0,
        round: 0,
    };
    let out = run(&mut s, first, Readers::from([d(0), d(1)]), 40).unwrap();
    assert_eq!(out.generations[1].trials.len(), 3);
    assert_eq!(out.control.as_ref().unwrap().id, at(2, 0));
    assert_eq!(out.generations[1].judgments, 2);
}

/// docs/wp/WP-583.md: an unpublished end is "`gate_rejected` if the control's
/// readers are all accepted but the gate or its identity is not". Two answers
/// that differ in the gate alone end as `gate_rejected` on a rejected control.
#[test]
fn zz_r3_text_gate_rejected_means_that_all_readers_are_accepted() {
    let out = two(
        vec![
            (at(0, 0), d(0), says(false, 5, "a"), true),
            (at(1, 3), d(3), says(false, 1, "a"), true),
            (at(1, 7), d(3), says(false, 1, "a"), false),
        ],
        None,
    );
    assert_eq!((out.stop, out.forward_stop), (Stop::GateRejected, "judgments_disagreed"));
    assert!(out.control.unwrap().rejected().is_empty());
}

/// Spec section 1: if a byte moved, the driver is not asked about that trial,
/// "then or later". Unit 0 is refuted, units 2 and 3 move a byte of a helped
/// reader, unit 5 puts it back. Passes at the reviewed head. No test of the pull
/// request holds it: keeping the request for a later round passes them all.
#[test]
fn zz_r3_a_repair_whose_bytes_moved_is_not_asked_for_later() {
    let says0 = |ok0, h| all(&[(ok0, 1, "a"), (h, 2, "one"), (h, 3, "two")]);
    let solo = [("a", 1), ("one", 1), ("two", 1)];
    let shots = vec![
        (bytes(at(0, 0), &[]), says0(true, false)),
        (bytes(at(1, 0), &solo), says0(false, true)),
        (bytes(at(3, 0), &solo), says0(false, true)),
        (bytes(at(12, 0), &[("one", 6)]), says0(true, false)),
        (bytes(at(13, 0), &[("a", 1), ("one", 7), ("two", 1)]), says0(false, true)),
        (bytes(at(15, 0), &[("a", 1), ("one", 8), ("two", 1)]), says0(false, true)),
        (bytes(at(44, 0), &[("one", 2)]), says0(true, false)),
        (bytes(at(45, 0), &solo), says0(false, true)),
    ];
    let first = shots[0].0.clone();
    let units = vec![(0..4).map(|n| Unit::one(ins(n))).collect(), vec![Unit::one(ins(5))]];
    let extra = Some(Unit::one(ins(4)));
    let mut s = Script { shots, units, by_units: true, extra, asked: 0, round: 0 };
    let out = run(&mut s, first, (0..3).map(d).collect(), 40).unwrap();
    assert_eq!(out.control.as_ref().unwrap().id, at(44, 0));
    assert_eq!(s.round, 3);
    assert_eq!(s.asked, 0);
}

/// A unit that inserts and withdraws the same thing leaves nothing of its own
/// in the image, so it is no accepted unit. Passes at the reviewed head. No test
/// of the pull request holds it: asking `only_withdraws` of the whole unit, not
/// of the parts that are kept, passes them all.
#[test]
fn zz_r3_a_unit_that_withdraws_its_own_insert_is_not_accepted() {
    let shots = (0..4)
        .map(|n| (bytes(at(n, 0), &[("a", n + 1)]), all(&[(true, 0, "a")])))
        .collect::<Vec<_>>();
    let first = shots[0].0.clone();
    let out_of = |n| Delta::Withdraw { target: Box::new(ins(n)) };
    let units = vec![vec![Unit::one(ins(1))], vec![Unit::new([ins(0), out_of(0), out_of(1)])]];
    let mut s = Script { shots, units, by_units: true, extra: None, asked: 0, round: 0 };
    let out = run(&mut s, first, Readers::from([d(0)]), 40).unwrap();
    let c = out.control.as_ref().unwrap();
    assert_eq!(c.id, at(0, 0));
    assert!(c.accepted.is_empty(), "{:?}", c.accepted);
}

/// The docs of `Driver::project` order the units, not the deltas of one unit.
/// Two units with a common insert are joined, and the joined unit then writes
/// one site twice. The search counts the greater write as the last one. A
/// driver that applies the deltas of a unit in another order has the other
/// write in its image, and `accepted` names one that the image has not.
struct Backwards(Vec<Vec<Unit>>);
impl Driver for Backwards {
    type Image = Img;
    type Evidence = Ev;
    type Error = &'static str;
    fn identity(&self, i: &Img) -> ImageId {
        i.id
    }
    fn files<'a>(&self, i: &'a Img) -> &'a Files {
        &i.files
    }
    fn judge(&mut self, _: &Img) -> Result<Judgment<Ev>, &'static str> {
        Ok(Judgment { evidence: Ev { declared: d(0), gate: true }, readers: rows(&[]) })
    }
    fn gate(&self, _: &Judgment<Ev>) -> bool {
        true
    }
    fn retry(&mut self, _: &Img, _: Digest, _: &Judgment<Ev>) -> Result<Retry<Ev>, &'static str> {
        Ok(Retry::Rejected)
    }
    fn propose(&mut self, _: &Control<Img, Ev>, _: &Ledger) -> Result<Vec<Unit>, &'static str> {
        Ok(if self.0.is_empty() { vec![] } else { self.0.remove(0) })
    }
    fn project(&mut self, c: &Control<Img, Ev>, us: &[Unit]) -> Result<Option<Img>, &'static str> {
        let mut parts = c.image.parts.clone();
        for u in us {
            for x in u.deltas.iter().rev() {
                parts = applied(parts, &[Unit::one(x.clone())]);
            }
        }
        Ok(Some(Honest::build(parts)))
    }
}
#[test]
fn zz_r3_a_joined_unit_that_writes_a_site_twice_in_another_order() {
    let step = |n| Delta::Step { site: d(0), write: d(n) };
    let offer = vec![Unit::new([step(8), ins(1)]), Unit::new([step(9), ins(1)])];
    let first = Honest::build(UnitId::new());
    let out = run(&mut Backwards(vec![offer]), first, Readers::from([d(0)]), 9).unwrap();
    let c = out.control.unwrap();
    assert_eq!(out.stop, Stop::Published);
    assert_eq!(adds(&c.accepted), c.image.parts);
}
