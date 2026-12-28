//! WP-820. The run's ledger of holds: which rejection made entities stay, and
//! whether it was gone in the plans after that. What the judged engine keeps back
//! in the next plan is read from it and from nothing else.
use slip_model::migrate::UnitRef;
use slip_model::verdict::Finding;

use super::*;
use crate::migrate_run::UnitTrack;
use crate::migrate_run::census::{Follows, Place as Name};
use crate::verify_diagnostics::{Diagnostic, Kind};

/// Where a row is, in the files before the edits.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Place {
    At(Vec<u8>, u64),
    /// Only what the row is about is known.
    Key(Digest),
}

/// One row of a reader, the same in each plan. The ids of `control::rows` also
/// have the message and the digests of both images in them, and those change
/// from plan to plan.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct RowId {
    pub reader: Digest,
    /// The reason of the row, and for a finding its kind.
    pub kind: (&'static str, Option<String>),
    pub place: Option<Place>,
}

/// The offset before the edits of one in the text that a row speaks of. None
/// if that is neither the text of the image nor the one it was made from.
fn original(image: &Overlay, path: &[u8], buffer: Content, offset: u64) -> Option<u64> {
    let Some(file) = image.find(path).map(|i| &image.files[i]) else { return Some(offset) };
    if file.post == buffer {
        return Some(blame::before(image, path, offset));
    }
    (file.pre == buffer).then_some(offset)
}

impl Place {
    /// The first place of the subject of an error, else its first caret.
    pub fn of_error(d: &Diagnostic, image: &Overlay) -> Option<Self> {
        let first = |kind| d.sites.iter().find(|s| s.kind == kind);
        let at = first(Kind::Subject).or_else(|| first(Kind::Caret))?;
        let buffer = Content { size: at.file.size, content: at.file.content };
        let lo = original(image, &at.file.path, buffer, at.lo.into())?;
        Some(Self::At(at.file.path.clone(), lo))
    }

    /// The place before the edits, else the one after them, mapped back. What
    /// is read back from a shard has a line and no offset, and only its key is
    /// left then.
    pub fn of_finding(f: &Finding, image: &Overlay) -> Option<Self> {
        let marks = f.location.iter().flat_map(|at| [(&at.pre, false), (&at.post, true)]);
        let at = marks.filter(|(mark, _)| !mark.file.is_empty()).find_map(|(mark, post)| {
            let source = mark.source?;
            let lo = if post {
                original(image, &mark.file, source.buffer, source.offset)?
            } else {
                source.offset
            };
            Some(Self::At(mark.file.clone(), lo))
        });
        at.or_else(|| f.key.map(Self::Key))
    }

    pub fn of_site(at: &Site) -> Self {
        let (path, lo, ..) = coordinates(at);
        Self::At(path.to_vec(), lo)
    }
}

impl RowId {
    /// A row that has no place yet.
    pub fn bare(reader: Digest, reason: &'static str) -> Self {
        Self { reader, kind: (reason, None), place: None }
    }

    pub fn error(reader: Digest, d: &Diagnostic, image: &Overlay) -> Self {
        Self { place: Place::of_error(d, image), ..Self::bare(reader, "diagnostic") }
    }

    /// `reason` tells what verify alone rejected from what the search did.
    pub fn finding(reader: Digest, reason: &'static str, f: &Finding, image: &Overlay) -> Self {
        let kind = (reason, Some(format!("{:?}", f.kind)));
        Self { reader, kind, place: Place::of_finding(f, image) }
    }

    fn placed(&self) -> bool {
        matches!(self.place, Some(Place::At(..)))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum State {
    /// No image was judged since.
    #[default]
    Proposed,
    Cleared,
    NotCleared,
    /// Given back: it keeps nothing in the plans after that.
    Released,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Cleared => "cleared",
            Self::NotCleared => "not_cleared",
            Self::Released => "released",
        }
    }
}

/// An entity that stays because of another one.
struct Tie {
    name: Option<String>,
    /// None if the fold gives no unit that it is tied to.
    from: Option<Digest>,
    edge: &'static str,
}

/// WP-889. The hold is a guess: what a finding on `unit` named stays instead of
/// it. The first judgment after it decides (`control::names`).
struct Trial {
    unit: Digest,
    /// The movers with a name in them that found one of the held.
    users: BTreeSet<Digest>,
    /// No image was judged since.
    open: bool,
}

/// A trial that a judgment decides.
pub(super) struct Tried {
    pub unit: Digest,
    pub names: BTreeSet<Digest>,
    pub users: BTreeSet<Digest>,
}

/// What one step makes stay, and why.
#[derive(Default)]
pub(super) struct StayHold {
    /// Each entity that was asked for, with its name and why.
    keys: BTreeMap<Digest, (Option<String>, String)>,
    tied: BTreeMap<Digest, Tie>,
    /// The rows of the readers that the step answered.
    rows: BTreeSet<RowId>,
    /// The places that were not written, by file and first byte, with the
    /// movers in them, and what is there: an opening or a name.
    openings: BTreeMap<(Vec<u8>, u64), BTreeSet<Digest>>,
    written: &'static str,
    /// The staying entities through which alone the keys are found. None is one
    /// that has no key.
    bringers: BTreeSet<Option<Digest>>,
    /// The first map round in which they stay.
    plan: u64,
    state: State,
    /// The state after each judged plan since, by plan. The last one is `state`.
    states: Vec<(u64, State)>,
    /// How often a row came back after the hold was cleared.
    returned: u64,
    /// An earlier step asked for the same entities for the same origin.
    repeated: bool,
    /// Not in the report.
    trial: Option<Trial>,
}

impl StayHold {
    /// The entities that are asked for, in the first plan where they stay.
    /// `follows` are the other movers that stay in it.
    pub fn new<'k>(
        plan: u64,
        keys: impl IntoIterator<Item = (&'k Digest, String)>,
        follows: &Follows,
        table: &Physical,
    ) -> Self {
        let name = |key: &Digest| table.label(key).map(ToOwned::to_owned);
        let keys: BTreeMap<_, _> =
            keys.into_iter().map(|(&key, why)| (key, (name(&key), why))).collect();
        // The fold says what stays, and the table how it is tied.
        let nearest = table.nearest_ties(&keys.keys().copied().collect());
        let tied = follows.iter().filter(|(key, _)| !keys.contains_key(key)).map(|(key, row)| {
            let (named, of) = row;
            let (from, edge) = match nearest.get(key) {
                Some(&(from, edge)) => (Some(from), edge),
                None => (*of, "fold"),
            };
            let name = name(key).or_else(|| Some(named.clone()).filter(|name| !name.is_empty()));
            (*key, Tie { name, from, edge })
        });
        let tied = tied.collect();
        Self { keys, tied, plan, ..Self::default() }
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = RowId>) -> Self {
        self.rows.extend(rows);
        self
    }

    /// The keys stay instead of `unit`, until a judgment decides.
    pub fn trial(mut self, unit: Digest, users: BTreeSet<Digest>) -> Self {
        self.trial = Some(Trial { unit, users, open: true });
        self
    }

    /// `what` was not written at these places.
    pub fn openings(
        mut self,
        what: &'static str,
        openings: BTreeMap<(Vec<u8>, u64), BTreeSet<Digest>>,
    ) -> Self {
        (self.written, self.openings) = (what, openings);
        self
    }

    fn bringers(mut self, bringers: impl IntoIterator<Item = UnitRef>) -> Self {
        let key = |unit| if let UnitRef::Keyed(key) = unit { Some(key) } else { None };
        self.bringers = bringers.into_iter().map(key).collect();
        self
    }

    /// Whether it still keeps its entities back.
    fn keeps(&self) -> bool {
        self.state != State::Released
    }

    fn tries(&self) -> Option<Digest> {
        self.trial.as_ref().map(|trial| trial.unit)
    }

    fn same_step(&self, other: &Self) -> bool {
        self.keys.keys().eq(other.keys.keys())
            && self.rows == other.rows
            && self.openings.keys().eq(other.openings.keys())
            && self.bringers == other.bringers
            && self.tries() == other.tries()
    }

    /// What it keeps, for what, and since which plan, in words.
    fn text(&self) -> String {
        let keys = self.keys.iter().map(|(key, (name, why))| {
            let name = name.clone().unwrap_or_else(|| key.to_string());
            format!("{name} ({why})")
        });
        let at = |path: &[u8], lo: u64| format!("{}:{lo}", String::from_utf8_lossy(path));
        let rows = self.rows.iter().map(|row| {
            let place = match &row.place {
                Some(Place::At(path, lo)) => at(path, *lo),
                Some(Place::Key(key)) => key.to_string(),
                None => "no place".into(),
            };
            format!("{} at {place} for reader {}", row.kind.0, row.reader)
        });
        let openings =
            self.openings.keys().map(|(path, lo)| format!("{} at {}", self.written, at(path, *lo)));
        let bringers = self.bringers.iter().map(|key| {
            let key = key.map_or_else(|| "without a key".into(), |key| key.to_string());
            format!("bringer {key}")
        });
        let origin: Vec<_> = rows.chain(openings).chain(bringers).collect();
        let origin = if origin.is_empty() { "nothing".into() } else { origin.join(", ") };
        let keys: Vec<_> = keys.collect();
        format!("the hold of plan {} on {}, whose origin is {origin}", self.plan, keys.join(", "))
    }

    /// `rows` are all rows of the image that the search of `plan` ended on, and
    /// `movers` what moves in it. An image that is `published` has none. A hold
    /// without an origin has nothing that could be gone.
    fn read(
        &mut self,
        plan: u64,
        rows: &BTreeSet<RowId>,
        movers: &BTreeSet<Digest>,
        published: bool,
    ) {
        let no_row = self.rows.is_empty() && self.openings.is_empty();
        if !self.keeps() || no_row && !published {
            return;
        }
        let stay = self.openings.values().all(|units| units.is_disjoint(movers));
        let cleared = published || stay && self.rows.is_disjoint(rows);
        self.returned += u64::from(!cleared && self.state == State::Cleared);
        self.state = if cleared { State::Cleared } else { State::NotCleared };
        self.states.push((plan, self.state));
    }

    fn json(&self, mains: &BTreeMap<Digest, Vec<u8>>) -> Value {
        let text = |name: Option<&String>| name.map_or(Value::Null, |n| Value::Str(n.clone()));
        let hex = |key: &Digest| Value::Str(key.to_string());
        let keys = self.keys.iter().map(|(key, (name, why))| {
            let row = vec![("name", text(name.as_ref())), ("key", hex(key))];
            row.into_iter().chain([("why", Value::Str(why.clone()))]).collect()
        });
        let tied = self.tied.iter().map(|(key, tie)| {
            let of = tie.from.as_ref();
            let named = of.and_then(|of| {
                let asked = self.keys.get(of).map(|(name, _)| name);
                asked.or_else(|| self.tied.get(of).map(|tie| &tie.name))?.as_ref()
            });
            vec![
                ("name", text(tie.name.as_ref())),
                ("key", hex(key)),
                ("from_name", text(named)),
                ("from", of.map_or(Value::Null, hex)),
                ("edge", Value::Str(tie.edge.into())),
            ]
        });
        let rows = self.rows.iter().map(|row| {
            let (path, offset, key) = match &row.place {
                Some(Place::At(path, lo)) => (path_text(path), json_u64(*lo), Value::Null),
                Some(Place::Key(key)) => (Value::Null, Value::Null, hex(key)),
                None => (Value::Null, Value::Null, Value::Null),
            };
            let main = mains.get(&row.reader).map_or(Value::Null, |main| path_text(main));
            let (reason, finding) = &row.kind;
            vec![
                ("reader", main),
                ("kind", Value::Str((*reason).into())),
                ("finding", text(finding.as_ref())),
                ("path", path),
                ("offset", offset),
                ("key", key),
            ]
        });
        let openings = self.openings.keys().map(|(path, lo)| {
            vec![
                ("reader", Value::Null),
                ("kind", Value::Str(self.written.into())),
                ("finding", Value::Null),
                ("path", path_text(path)),
                ("offset", json_u64(*lo)),
                ("key", Value::Null),
            ]
        });
        let bringers = self.bringers.iter().map(|key| {
            vec![
                ("reader", Value::Null),
                ("kind", Value::Str("bringer".into())),
                ("finding", Value::Null),
                ("path", Value::Null),
                ("offset", Value::Null),
                ("key", key.as_ref().map_or(Value::Null, hex)),
            ]
        });
        let states = self.states.iter().map(|&(plan, state)| {
            json_obj(vec![("plan", json_u64(plan)), ("state", Value::Str(state.name().into()))])
        });
        json_obj(vec![
            ("plan", json_u64(self.plan)),
            ("state", Value::Str(self.state.name().into())),
            ("states", Value::Array(states.collect())),
            ("returned", json_u64(self.returned)),
            ("repeated", Value::Bool(self.repeated)),
            ("keys", sorted(keys)),
            ("tied", sorted(tied)),
            ("origin", sorted(rows.chain(openings).chain(bringers))),
        ])
    }
}

fn path_text(path: &[u8]) -> Value {
    Value::Str(String::from_utf8_lossy(path).into_owned())
}

/// By what the rows say. The id of a reader and the key of an entity of one
/// file have the directory of the tree in them, so their order is not used
/// where the words differ.
fn sorted(rows: impl Iterator<Item = Vec<(&'static str, Value)>>) -> Value {
    let word = |value: &Value| match value {
        Value::Str(text) => (1, text.clone(), 0),
        Value::Int(n) => (2, String::new(), *n),
        _ => (0, String::new(), 0),
    };
    let words = |row: &Vec<(&str, Value)>| {
        let (keys, rest): (Vec<_>, Vec<_>) =
            row.iter().partition(|(field, _)| ["key", "from"].contains(field));
        rest.into_iter().chain(keys).map(|(_, value)| word(value)).collect::<Vec<_>>()
    };
    let mut rows: Vec<_> = rows.collect();
    rows.sort_by_cached_key(words);
    Value::Array(rows.into_iter().map(json_obj).collect())
}

/// Every hold of the run, in the order in which they were made.
#[derive(Default)]
pub(super) struct RunLedger {
    /// What stayed before the first search of the engine, for another cause than
    /// a hold. It is stored once and does not change.
    base: Option<BTreeSet<Digest>>,
    holds: Vec<StayHold>,
    /// The main file of each reader in an origin.
    mains: BTreeMap<Digest, Vec<u8>>,
    /// The rows read so far for which no file and offset is known.
    without_place: u64,
    /// An image was judged.
    judged: bool,
    /// The rows of the last judgment, and those that the one before did not have.
    last: BTreeSet<RowId>,
    new: BTreeSet<RowId>,
    /// The names whose hold made something else fail. They are not tried again.
    spoiled: BTreeSet<Digest>,
}

impl RunLedger {
    /// Every entity that the engine keeps back in the next plan.
    pub fn pins(&self) -> BTreeSet<Digest> {
        self.pins_with([])
    }

    /// The same, if there were also a hold on `more`.
    pub fn pins_with(&self, more: impl IntoIterator<Item = Digest>) -> BTreeSet<Digest> {
        let held = self.keeping().flat_map(|hold| hold.keys.keys());
        self.base.iter().flatten().chain(held).copied().chain(more).collect()
    }

    fn keeping(&self) -> impl Iterator<Item = &StayHold> {
        self.holds.iter().filter(|hold| hold.keeps())
    }

    /// Why each entity stays in the words of the census, by the first hold that
    /// has it, and what each of those that are tied to one is tied to. The base
    /// set has causes of its own.
    fn causes(&self) -> Causes {
        let mut kept = Causes::default();
        let base = |key: &Digest| self.base.as_ref().is_some_and(|base| base.contains(key));
        for (&key, (_, why)) in self.keeping().flat_map(|hold| &hold.keys) {
            if !base(&key) {
                kept.causes.entry(key).or_insert_with(|| format!("hold:{why}"));
            }
        }
        for (&key, tie) in self.keeping().flat_map(|hold| &hold.tied) {
            if !base(&key) && !kept.causes.contains_key(&key) {
                kept.causes.insert(key, format!("hold:tie:{}", tie.edge));
                kept.follows.insert(key, tie.from);
            }
        }
        kept
    }

    /// Add what a step asked for. A step that an earlier hold is for already
    /// would lead to the same plan again.
    pub fn push(&mut self, mut hold: StayHold, tracks: &[UnitTrack]) -> Result<()> {
        if let Some(earlier) = self.keeping().find(|earlier| earlier.same_step(&hold)) {
            return Err(Failure::Input(format!(
                "migrate run: internal error: a step for plan {} repeats {}",
                hold.plan,
                earlier.text()
            )));
        }
        hold.repeated = self.holds.iter().any(|earlier| earlier.same_step(&hold));
        let readers: BTreeSet<_> = hold.rows.iter().map(|row| row.reader).collect();
        let tracks = tracks.iter().filter(|t| readers.contains(&t.observer));
        self.mains.extend(tracks.map(|t| (t.observer, t.main_path.clone())));
        self.holds.push(hold);
        Ok(())
    }

    /// Read the rows of the image that the search of one plan ended on. Holds that answer this
    /// image are made after that.
    pub fn read(
        &mut self,
        plan: u64,
        rows: impl IntoIterator<Item = RowId>,
        movers: &BTreeSet<Digest>,
        published: bool,
    ) {
        self.judged = true;
        let mut seen = BTreeSet::new();
        for row in rows {
            self.without_place += u64::from(!row.placed());
            seen.insert(row);
        }
        self.new = seen.difference(&self.last).cloned().collect();
        for hold in &mut self.holds {
            hold.read(plan, &seen, movers, published);
        }
        self.last = seen;
    }

    pub fn new_rows(&self) -> &BTreeSet<RowId> {
        &self.new
    }

    /// Whether `names` may stay instead of `unit`. Each unit has one trial.
    pub fn may_try<'k>(&self, unit: &Digest, names: impl IntoIterator<Item = &'k Digest>) -> bool {
        self.holds.iter().all(|hold| hold.tries() != Some(*unit))
            && names.into_iter().all(|name| !self.spoiled.contains(name))
    }

    /// The trials that no judgment decided before this one, and whether no other
    /// hold is as new as they are.
    pub fn judge_trials(&mut self) -> (Vec<Tried>, bool) {
        let (mut open, mut plans) = (Vec::new(), BTreeSet::new());
        for hold in self.holds.iter_mut().filter(|hold| hold.keeps()) {
            let Some(trial) = hold.trial.as_mut().filter(|trial| trial.open) else { continue };
            trial.open = false;
            plans.insert(hold.plan);
            let names = hold.keys.keys().copied().collect();
            open.push(Tried { unit: trial.unit, names, users: trial.users.clone() });
        }
        let other = |hold: &StayHold| hold.trial.is_none() && plans.contains(&hold.plan);
        let alone = !self.holds.iter().any(other);
        (open, alone)
    }

    pub fn spoil(&mut self, names: &BTreeSet<Digest>) {
        self.spoiled.extend(names);
    }

    /// `units` stay after the judgment of `plan`, so what stayed instead of one of
    /// them moves again. The result is what these holds kept.
    pub fn give_back<'k>(
        &mut self,
        plan: u64,
        units: impl IntoIterator<Item = &'k Digest>,
    ) -> BTreeSet<Digest> {
        let units: BTreeSet<_> = units.into_iter().copied().collect();
        let mut back = BTreeSet::new();
        for hold in self.holds.iter_mut().filter(|hold| hold.keeps()) {
            if hold.tries().is_some_and(|unit| units.contains(&unit)) {
                hold.state = State::Released;
                hold.states.push((plan, State::Released));
                back.extend(hold.keys.keys());
            }
        }
        back
    }

    /// Null if the run judged nothing and held nothing back.
    pub fn report(&self) -> [(String, Value); 2] {
        let ran = self.judged || !self.holds.is_empty();
        let holds = self.holds.iter().map(|hold| hold.json(&self.mains)).collect();
        let [holds, rows] = if ran {
            [Value::Array(holds), json_u64(self.without_place)]
        } else {
            [Value::Null, Value::Null]
        };
        [("holds".into(), holds), ("rows_without_place".into(), rows)]
    }
}

/// What the census says of the entities that the holds keep back.
#[derive(Default)]
pub(in super::super) struct Causes {
    pub causes: BTreeMap<Digest, String>,
    pub follows: BTreeMap<Digest, Option<Digest>>,
}

/// Where a name is that no edit writes.
pub(in super::super) const UNWRITTEN_NAME: &str = "unwritten_name";

/// The ledger, for the loop that folds and plans. Only the judged engine has
/// one.
impl Trace {
    /// Before each search. What is kept back at the first one is the base set,
    /// but for what a hold has already.
    pub(in super::super) fn begin(&mut self, kept: &BTreeSet<Digest>) {
        if self.run.base.is_none() {
            let held = self.run.pins();
            self.run.base = Some(kept.difference(&held).copied().collect());
        }
    }

    /// Whether the engine has searched, so that only a hold can keep more back.
    pub(in super::super) fn began(&self) -> bool {
        self.run.base.is_some()
    }

    pub(in super::super) fn causes(&self) -> Causes {
        self.run.causes()
    }

    /// WP-819, a trial: what a trial keeps back in the first plan, as the hold of
    /// the staying entities that bring it. The result is all that stays then, with
    /// what stayed before.
    pub(in super::super) fn hold_reached(
        &mut self,
        reached: &BTreeMap<Digest, BTreeSet<UnitRef>>,
        (follows, table): (&Follows, &Physical),
        kept: &BTreeSet<Digest>,
    ) -> Result<BTreeSet<Digest>> {
        if !reached.is_empty() {
            let keys = reached.keys().map(|key| (key, crate::migrate_run::reach::REASON.into()));
            let hold = StayHold::new(1, keys, follows, table);
            self.run.push(hold.bringers(reached.values().flatten().copied()), &[])?;
        }
        Ok(self.run.pins_with(kept.iter().copied()))
    }

    /// The movers that no edit writes in `plan`, after the engine's first search.
    /// The fold of the next plan is still to come, so no tie is known. The result
    /// is all that stays then.
    pub(in super::super) fn hold_names(
        &mut self,
        plan: u64,
        names: &BTreeMap<Digest, Name>,
        table: &Physical,
    ) -> Result<BTreeSet<Digest>> {
        let keys = names.keys().map(|key| (key, UNWRITTEN_NAME.to_owned()));
        let hold = StayHold::new(plan + 1, keys, &Follows::new(), table);
        let mut places = BTreeMap::new();
        for (&key, (path, lo, _)) in names {
            places.entry((path.clone(), *lo)).or_insert_with(BTreeSet::new).insert(key);
        }
        self.run.push(hold.openings("name", places), &[])?;
        Ok(self.run.pins())
    }
}

#[cfg(test)]
mod tests;
