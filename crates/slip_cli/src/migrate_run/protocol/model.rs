//! WP-583. A model of the whole search (`spec/landed/migrate/WP-583.md`).
//! The driver takes every answer from a tape and logs each whole judgment as
//! it gave it. `check` then replays the trace against that log alone: which
//! image is the control, what each trial says of its readers, and that only
//! an image whose every whole judgment accepted all readers is published.
//! A tape is random with a fixed seed, or one of all short tapes.
use super::*;

fn d(n: u64) -> Digest {
    let mut bytes = [0; 32];
    bytes[..8].copy_from_slice(&n.to_le_bytes());
    bytes
}
/// Readers 0 to 2 are in the set. Two more can answer unasked.
const LISTED: u64 = 3;
const UNLISTED: [u64; 2] = [8, 9];

enum Tape {
    Random(u64),
    /// Each pick with the number of its choices. Beyond `depth` it is 0.
    Walk {
        picks: Vec<(usize, usize)>,
        at: usize,
        depth: usize,
    },
}

impl Tape {
    fn pick(&mut self, n: usize) -> usize {
        match self {
            Self::Random(seed) => {
                *seed ^= *seed << 13;
                *seed ^= *seed >> 7;
                *seed ^= *seed << 17;
                ((*seed >> 11) % n as u64) as usize
            }
            Self::Walk { picks, at, depth } => {
                let i = *at;
                *at += 1;
                if let Some(&(pick, _)) = picks.get(i) {
                    return pick;
                }
                if i < *depth {
                    picks.push((0, n));
                }
                0
            }
        }
    }
}

/// What the readers of a random driver do and which units it proposes.
#[derive(Clone, Copy, PartialEq)]
enum Habit {
    Mixed,
    ReadersOpenEveryFile,
    ProjectionsCostNothing,
    UnitsComeAgain,
    UnitsOfManyParts,
}
const HABITS: [Habit; 5] = [
    Habit::Mixed,
    Habit::ReadersOpenEveryFile,
    Habit::ProjectionsCostNothing,
    Habit::UnitsComeAgain,
    Habit::UnitsOfManyParts,
];

#[derive(Clone, Debug)]
struct Img {
    id: ImageId,
    files: Files,
    /// The steps and inserts it is made of, as `Driver::project` asks.
    parts: UnitId,
}
#[derive(Clone, Debug)]
struct Ev {
    declared: Digest,
    gate: bool,
}
type Raw = BTreeMap<Digest, Reader>;

/// One whole judgment as the driver gave it.
struct Entry {
    id: ImageId,
    image: Img,
    readers: Raw,
    gate: bool,
    units: BTreeSet<UnitId>,
}

struct Model {
    tape: Tape,
    /// Random drivers use every kind of answer, short tapes only a few.
    rich: bool,
    habit: Habit,
    log: Vec<Entry>,
    /// The units of the last projection.
    units: BTreeSet<UnitId>,
    /// Each one-reader check and whether it reconciled.
    checks: Vec<(ImageId, Digest, bool)>,
    seen: Vec<Img>,
    past: Vec<Unit>,
    made: u64,
    calls: u64,
}

fn img(files: Files, plan: u64, declared: u64) -> Img {
    let mix = |hash: u64, n: u64| hash.wrapping_mul(1_000_003) ^ n;
    let overlay = files.iter().fold(7, |hash, (path, bytes)| {
        mix(mix(hash, path[0].into()), u64::from_le_bytes(bytes[..8].try_into().unwrap()))
    });
    Img {
        id: ImageId { plan: d(plan), overlay: d(overlay), declared: d(declared) },
        files,
        parts: UnitId::new(),
    }
}

/// The parts of the control's image once these units are applied to it.
fn applied(mut parts: UnitId, units: &[Unit]) -> UnitId {
    for delta in units.iter().flat_map(|u| &u.deltas) {
        match delta {
            Delta::Withdraw { target } => {
                parts.remove(&**target);
                continue;
            }
            Delta::Step { site, .. } => {
                parts.retain(|p| !matches!(p, Delta::Step { site: s, .. } if s == site));
            }
            Delta::Insert { .. } => (),
        }
        parts.insert(delta.clone());
    }
    parts
}

/// The steps and inserts of these units. A withdrawal adds nothing.
fn added(units: &BTreeSet<UnitId>) -> UnitId {
    let adds = |delta: &&Delta| !matches!(delta, Delta::Withdraw { .. });
    units.iter().flatten().filter(adds).cloned().collect()
}

impl Model {
    fn tick(&mut self) -> Result<(), &'static str> {
        self.calls += 1;
        if self.calls > 20_000 { Err("the search has no end") } else { Ok(()) }
    }

    fn unit(&mut self) -> Unit {
        if self.habit == Habit::UnitsComeAgain && !self.past.is_empty() && self.tape.pick(2) == 0 {
            let i = self.tape.pick(self.past.len());
            let mut unit = self.past[i].clone();
            if self.tape.pick(3) == 0 {
                let j = self.tape.pick(self.past.len());
                unit.deltas.extend(self.past[j].deltas.iter().cloned());
            }
            return unit;
        }
        let unit = self.new_unit();
        self.past.push(unit.clone());
        unit
    }

    /// One to four parts: inserts, steps at two sites and withdrawals of
    /// either, also of a part of the same unit.
    fn joint_unit(&mut self) -> Unit {
        let mut unit = Unit::default();
        for _ in 0..=self.tape.pick(4) {
            self.made += 1;
            let old = self.tape.pick(3) == 0;
            let n = if old { 1 + self.tape.pick(self.made as usize) as u64 } else { self.made };
            let insert = Delta::Insert { kind: "import", anchor: d(n), text: d(n) };
            let step = Delta::Step { site: d(n % 2), write: d(n) };
            unit.deltas.insert(match self.tape.pick(8) {
                0..=3 => insert,
                4 | 5 => step,
                6 => Delta::Withdraw { target: Box::new(insert) },
                _ => Delta::Withdraw { target: Box::new(step) },
            });
        }
        if self.tape.pick(3) != 0 {
            let row = d(1 + self.tape.pick(2) as u64);
            unit.requesters.insert(d(self.tape.pick(3) as u64), Readers::from([row]));
        }
        unit
    }

    fn new_unit(&mut self) -> Unit {
        if self.habit == Habit::UnitsOfManyParts {
            return self.joint_unit();
        }
        let kind = self.tape.pick(if self.rich { 7 } else { 1 });
        self.made += 1;
        let n = self.made;
        let insert = |kind, n| Delta::Insert { kind, anchor: d(n), text: d(n) };
        let mut unit = Unit::one(match kind {
            4 => Delta::Step { site: d(n % 3), write: d(n) },
            5 => insert("hard_pin", n),
            6 => insert("import", n / 2),
            _ => insert("import", n),
        });
        if self.rich && self.tape.pick(3) == 0 {
            unit.requesters.insert(d(0), Readers::from([d(self.tape.pick(3) as u64)]));
        }
        unit
    }

    /// Accepted, rejected with row 1 or 2, or no answer.
    fn verdict(&mut self, reader: u64) -> Option<u64> {
        let listed = reader < LISTED;
        let choices: &[Option<u64>] = match (listed, self.rich) {
            (true, true) => &[Some(0), Some(0), Some(0), Some(0), Some(1), Some(2), None],
            (true, false) if reader < 2 => &[Some(0), Some(1), Some(2), None],
            (true, false) => return Some(0),
            (false, true) => &[None, None, None, None, None, None, Some(0), Some(1)],
            (false, false) if reader == 9 => &[None, Some(1)],
            (false, false) => return None,
        };
        choices[self.tape.pick(choices.len())]
    }
}

impl Driver for Model {
    type Image = Img;
    type Evidence = Ev;
    type Error = &'static str;
    fn identity(&self, image: &Img) -> ImageId {
        image.id
    }
    fn files<'a>(&self, image: &'a Img) -> &'a Files {
        &image.files
    }
    fn judge(&mut self, image: &Img) -> Result<Judgment<Ev>, &'static str> {
        self.tick()?;
        let mut readers = Raw::new();
        for n in (0..LISTED).chain(UNLISTED) {
            let Some(row) = self.verdict(n) else { continue };
            let some = self.rich && self.habit == Habit::Mixed;
            let inputs =
                (0..3_u8).filter(|_| !some || self.tape.pick(2) == 0).map(|f| vec![f]).collect();
            let rows: Readers = (row != 0).then(|| d(row)).into_iter().collect();
            let untargeted = rows.clone();
            let reader = Reader {
                accepted: row == 0,
                rows,
                untargeted,
                inputs: Rc::new(inputs),
                overruled: false,
                lost: false,
            };
            readers.insert(d(n), reader);
        }
        let declared = if self.tape.pick(3) == 2 { d(0) } else { image.id.declared };
        let gate = !self.rich || self.tape.pick(8) != 7;
        self.log.push(Entry {
            id: ImageId { declared, ..image.id },
            image: image.clone(),
            readers: readers.clone(),
            gate,
            units: self.units.clone(),
        });
        self.seen.push(image.clone());
        Ok(Judgment { evidence: Ev { declared, gate }, readers })
    }
    fn judged_id(&self, _: ImageId, judgment: &Judgment<Ev>) -> ImageId {
        // Only the declared set may be taken from this.
        ImageId { plan: d(991), overlay: d(992), declared: judgment.evidence.declared }
    }
    fn gate(&self, judgment: &Judgment<Ev>) -> bool {
        judgment.evidence.gate
    }
    fn retry(
        &mut self,
        image: &Img,
        id: Digest,
        judgment: &Judgment<Ev>,
    ) -> Result<Retry<Ev>, &'static str> {
        self.tick()?;
        let before = &judgment.readers[&id];
        assert!(!before.accepted, "an accepted reader is not checked");
        let answer = self.tape.pick(if self.rich { 6 } else { 5 });
        let judged = ImageId { declared: judgment.evidence.declared, ..image.id };
        self.checks.push((judged, id, answer < 2));
        Ok(match answer {
            0..=2 => Retry::Reconciled {
                reader: Reader { accepted: answer < 2, ..before.clone() },
                evidence: judgment.evidence.clone(),
            },
            3 => Retry::Rejected,
            4 => Retry::Disagreed,
            // Accepted, but under another declaration.
            _ => Retry::Reconciled {
                reader: Reader { accepted: true, ..before.clone() },
                evidence: Ev { declared: d(9), ..judgment.evidence },
            },
        })
    }
    fn propose(&mut self, c: &Control<Img, Ev>, _: &Ledger) -> Result<Vec<Unit>, &'static str> {
        self.tick()?;
        assert_eq!((c.image.id.plan, c.image.id.overlay), (c.id.plan, c.id.overlay));
        assert_eq!(added(&c.accepted), c.image.parts, "not what the image has");
        let n = if self.rich {
            [0, 1, 1, 2, 2, 3, 4, 5, 1, 2][self.tape.pick(10)]
        } else {
            1 + self.tape.pick(2)
        };
        Ok((0..n).map(|_| self.unit()).collect())
    }
    fn project(
        &mut self,
        c: &Control<Img, Ev>,
        units: &[Unit],
    ) -> Result<Option<Img>, &'static str> {
        self.tick()?;
        self.units = units.iter().map(|u| u.deltas.clone()).collect();
        let mut kind = self.tape.pick(if self.rich { 14 } else { 4 });
        if self.habit == Habit::ProjectionsCostNothing && self.tape.pick(8) != 0 {
            kind = [1, 2, 4, 5][self.tape.pick(4)];
        }
        let declared = self.tape.pick(if self.rich { 3 } else { 2 }) as u64;
        let image = match kind {
            1 => None,
            // An image that was judged before.
            2 => Some(self.seen[self.tape.pick(self.seen.len())].clone()),
            4 => Some(c.image.clone()),
            5 => Some(img(c.image.files.clone(), 5, 0)),
            _ => {
                let mut files = c.image.files.clone();
                for delta in units.iter().flat_map(|u| &u.deltas) {
                    let (path, bytes) = match delta {
                        Delta::Insert { anchor, .. } => (anchor[0] % 3, anchor[0] % 4),
                        Delta::Step { site, write } => (site[0], write[0]),
                        Delta::Withdraw { .. } => (0, 0),
                    };
                    if bytes == 0 {
                        files.remove(&vec![path]);
                    } else {
                        files.insert(vec![path], d(bytes.into()));
                    }
                }
                Some(img(files, 0, declared))
            }
        };
        let parts = applied(c.image.parts.clone(), units);
        Ok(image.map(|image| Img { parts, ..image }))
    }
    fn compound(
        &mut self,
        _: &Control<Img, Ev>,
        _: &Unit,
        lost: &BTreeMap<Digest, Reader>,
    ) -> Result<Option<Unit>, &'static str> {
        self.tick()?;
        assert!(lost.values().all(|r| !r.accepted));
        Ok(match self.tape.pick(if self.habit == Habit::UnitsComeAgain { 3 } else { 2 }) {
            0 => None,
            1 => Some(self.unit()),
            _ => Some(Unit::default()),
        })
    }
}

/// The tape and the budget of a search, written out only if it fails.
enum Name {
    Random(u64, u64),
    Walk(Vec<(usize, usize)>, u64),
}
impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Random(seed, budget) => write!(f, "seed {seed:#x}, budget {budget}"),
            Self::Walk(picks, budget) => write!(f, "picks {picks:?}, budget {budget}"),
        }
    }
}

/// How often the searches reached what the check is about.
#[derive(Default, Debug)]
struct Reached {
    searches: u64,
    published: u64,
    /// Published on another image than the first.
    published_later: u64,
    contradicted: u64,
    /// Published although the budget ended in the middle of a split.
    cut_short: u64,
    rounds: u64,
    failed_check: u64,
    reconciled_control: u64,
    unlisted: u64,
    changed: u64,
    /// Refused for a row that came back to a rejected reader, and for nothing
    /// else.
    kept_for_a_row: u64,
}

fn withdraws(unit: &UnitId) -> bool {
    unit.iter().any(|delta| matches!(delta, Delta::Withdraw { .. }))
}

fn lost(held: &Raw, now: &Raw) -> Readers {
    let was = |r: &Digest| held.get(r).is_none_or(|h| h.accepted);
    now.iter().filter(|(r, x)| !x.accepted && was(r)).map(|(r, _)| *r).collect()
}

/// Every command that must accept: the set and those that reject the first
/// image.
fn asked(m: &Model) -> Readers {
    let first = m.log[0].readers.iter().filter(|(_, r)| !r.accepted).map(|(&id, _)| id);
    (0..LISTED).map(d).chain(first).collect()
}

/// The answers the search has to work with: silence is a rejection, and an
/// acceptance by a reader outside the set is nothing.
fn normal(readers: &Raw, set: &Readers) -> Raw {
    let mut all: Raw = set.iter().map(|&id| (id, Reader::default())).collect();
    let heard = readers.iter().filter(|(id, r)| !r.accepted || set.contains(*id));
    all.extend(heard.map(|(&id, r)| (id, r.clone())));
    all
}

fn check(m: &Model, out: &Outcome<Img, Ev>, budget: u64, reached: &mut Reached, name: &Name) {
    reached.searches += 1;
    assert_eq!(out.judgments, m.log.len() as u64, "{name}");
    assert!(out.judgments <= budget, "{name}: over budget");
    assert!(out.generations.len() as u64 <= ROUNDS_WITHOUT_JUDGMENT * budget, "{name}: rounds");
    let Some(control) = &out.control else {
        assert_eq!((budget, out.stop), (0, Stop::BudgetExhausted), "{name}");
        return;
    };
    let set = asked(m);
    let judged: Vec<_> = m.log.iter().filter(|e| e.id == control.id).collect();
    assert!(judged.iter().any(|e| e.image.files == control.image.files), "{name}: other bytes");
    // Published exactly if every whole judgment of this identity accepted
    // every reader and the gate, unless two answers disagreed.
    let good =
        judged.iter().all(|e| e.gate && normal(&e.readers, &set).values().all(|r| r.accepted));
    let contradicted = out.forward_stop == "judgments_disagreed";
    let published = out.stop == Stop::Published;
    assert!(good || !published, "{name}: a wrong image is published");
    assert!(published || !good || contradicted, "{name}: a good control is withheld");
    assert!(!published || !contradicted, "{name}: published on a contradiction");
    assert!(!published || out.failure_readers.is_empty(), "{name}");
    assert_eq!(out.states.contains(&State::Publish), published, "{name}");
    let cut = out.ledger.history.iter().any(|(_, x)| *x == Decision::Declined("budget"));
    reached.published += u64::from(published);
    reached.published_later += u64::from(published && control.id != m.log[0].id);
    reached.contradicted += u64::from(contradicted);
    reached.cut_short += u64::from(cut && published);
    reached.rounds += u64::from(out.forward_stop == "rounds_without_judgment");
    let checks = m.checks.iter().filter(|(id, _, ok)| *ok && *id == control.id);
    let checked: Readers = checks.map(|&(_, reader, _)| reader).collect();
    reached.reconciled_control += u64::from(!checked.is_empty());
    assert_eq!(added(&control.accepted), control.image.parts, "{name}: not what the image has");
    let ended = replay(m, out, &set, reached, name);
    if !published {
        // The readers that kept the control back and those that ended it.
        let named = [control.rejected(), checked, ended].into_iter().flatten().collect();
        assert_eq!(out.failure_readers, named, "{name}");
    }
}

/// Walk the trials of the trace beside the log of judgments. Returns the
/// readers of a failed check or of two different answers that ended the
/// search.
fn replay(
    m: &Model,
    out: &Outcome<Img, Ev>,
    set: &Readers,
    reached: &mut Reached,
    name: &Name,
) -> Readers {
    let mut ended = Readers::new();
    let mut at = m.log[0].id;
    let mut held = normal(&m.log[0].readers, set);
    // The answers of record, with what the one-reader checks put right.
    let mut record = BTreeMap::from([(at, (held.clone(), m.log[0].gate))]);
    let mut entries = m.log[1..].iter().peekable();
    let failed =
        matches!(out.forward_stop, "regression_without_difference" | "reader_retry_disagreed");
    let mut trials = out.generations.iter().flat_map(|g| &g.trials).peekable();
    while let Some(trial) = trials.next() {
        let last = trials.peek().is_none();
        assert_eq!(trial.control, Some(at), "{name}: started elsewhere");
        let pin = |delta: &Delta| matches!(delta, Delta::Insert { kind: "hard_pin", .. });
        assert!(!trial.units.iter().flatten().any(pin), "{name}: a pin is tried");
        if matches!(trial.declined, Some("projection_unavailable" | "plan_changed")) {
            continue;
        }
        let id = trial.image.unwrap();
        let entry = entries.peek().filter(|e| e.id == id && e.units == trial.units);
        if trial.declined == Some("unchanged") && (trial.reused || entry.is_none()) {
            continue;
        }
        if !trial.reused {
            assert!(entry.is_some(), "{name}: a trial without its judgment");
            let Entry { readers, gate, .. } = entries.next().unwrap();
            let fresh = (normal(readers, set), *gate);
            let differs = record.get(&id).is_some_and(|old| *old != fresh);
            assert_eq!(trial.declined == Some("judgments_disagreed"), differs, "{name}");
            if differs {
                assert!(last, "{name}: the search went on from a contradiction");
                let (old, _) = &record[&id];
                let differs = |r: &&Digest| old.get(*r) != fresh.0.get(*r);
                ended.extend(old.keys().chain(fresh.0.keys()).filter(differs));
                break;
            }
            record.insert(id, fresh);
        }
        if trial.declined == Some("unchanged") {
            continue;
        }
        let (now, _) = record.get_mut(&id).unwrap();
        for reader in lost(&held, now) {
            let reconciled = m.checks.contains(&(id, reader, true));
            if reconciled && !trial.regressed.contains(&reader) {
                if set.contains(&reader) {
                    now.get_mut(&reader).unwrap().accepted = true;
                } else {
                    now.remove(&reader);
                }
            }
        }
        let mut regressed = lost(&held, now);
        reached.unlisted += u64::from(!regressed.is_subset(set));
        if last && failed {
            assert!(!trial.regressed.is_empty() && trial.regressed.is_subset(&regressed), "{name}");
            ended.clone_from(&trial.regressed);
            reached.failed_check += 1;
            break;
        }
        let of = |keep: &dyn Fn(&Reader, &Reader) -> bool| -> Readers {
            held.iter().filter(|(r, old)| keep(old, &now[*r])).map(|(r, _)| *r).collect()
        };
        let withdrawal = trial.units.iter().any(withdraws);
        assert!(!withdrawal || trial.units.iter().all(withdraws), "{name}: tried with others");
        let back = |old: &Reader, new: &Reader| {
            withdrawal && !old.accepted && !new.accepted && !new.rows.is_subset(&old.rows)
        };
        reached.kept_for_a_row += u64::from(regressed.is_empty() && !of(&back).is_empty());
        regressed.extend(of(&back));
        assert_eq!(trial.regressed, regressed, "{name}");
        assert_eq!(trial.improved, of(&|old, new| !old.accepted && new.accepted), "{name}");
        let changed = of(&|old, new| {
            !old.accepted && !new.accepted && old.rows != new.rows && !back(old, new)
        });
        assert_eq!(trial.changed, changed, "{name}");
        reached.changed += u64::from(!changed.is_empty());
        if regressed.is_empty() {
            at = id;
            held = now.clone();
        }
    }
    assert_eq!(out.control.as_ref().unwrap().id, at, "{name}: another final control");
    assert!(entries.next().is_none(), "{name}: a judgment is missing in the trace");
    ended
}

fn search(tape: Tape, habit: Option<Habit>, budget: u64, reached: &mut Reached) -> Model {
    let name = match &tape {
        Tape::Random(seed) => Name::Random(*seed, budget),
        Tape::Walk { picks, .. } => Name::Walk(picks.clone(), budget),
    };
    let mut model = Model {
        tape,
        rich: habit.is_some(),
        habit: habit.unwrap_or(Habit::ReadersOpenEveryFile),
        log: vec![],
        units: BTreeSet::new(),
        checks: vec![],
        seen: vec![],
        past: vec![],
        made: 0,
        calls: 0,
    };
    let out = run(&mut model, img(Files::new(), 0, 0), (0..LISTED).map(d).collect(), budget)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    check(&model, &out, budget, reached, &name);
    model
}

/// Random drivers of five habits, with budgets from 0 to 16.
#[test]
fn wp583_random_drivers_publish_no_wrong_image_and_their_trace_is_true() {
    const SEEDS: u64 = 4_000;
    let mut reached = Reached::default();
    for seed in 1..=SEEDS {
        let tape = Tape::Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x4220_0001 | 1);
        search(tape, Some(HABITS[(seed % 5) as usize]), seed % 17, &mut reached);
    }
    let Reached { published_later, contradicted, cut_short, rounds, .. } = reached;
    let Reached { failed_check, reconciled_control, unlisted, changed, kept_for_a_row, .. } =
        reached;
    for count in [published_later, contradicted, cut_short, rounds] {
        assert!(count > 5, "{reached:?}");
    }
    for count in [failed_check, reconciled_control, unlisted, changed, kept_for_a_row] {
        assert!(count > 20, "{reached:?}");
    }
}

/// Every driver of a small kind that differs in its first nine picks: 5,857
/// searches with budgets from 0 to 3.
#[test]
fn wp583_every_short_script_publishes_no_wrong_image_and_its_trace_is_true() {
    const DEPTH: usize = 9;
    let mut reached = Reached::default();
    for budget in 0..=3 {
        let mut next = Some(vec![]);
        while let Some(picks) = next {
            let tape = Tape::Walk { picks, at: 0, depth: DEPTH };
            let Tape::Walk { mut picks, .. } = search(tape, None, budget, &mut reached).tape else {
                unreachable!("a walk stays a walk")
            };
            // The next tape in order: raise the last pick that can be.
            while picks.last().is_some_and(|&(pick, n)| pick + 1 == n) {
                picks.pop();
            }
            next = picks.pop().map(|(pick, n)| {
                picks.push((pick + 1, n));
                picks
            });
        }
    }
    let Reached { searches, published, published_later, .. } = reached;
    assert!(searches > 5_000 && published > published_later, "{reached:?}");
    for count in [published_later, reached.reconciled_control, reached.changed] {
        assert!(count > 20, "{reached:?}");
    }
}
