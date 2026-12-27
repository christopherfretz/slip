//! WP-820. The run's ledger of holds: which rejection made entities stay, and
//! whether it was gone in the plans after that. It is a record and nothing
//! more: no step of the engine reads it.
use slip_model::verdict::Finding;

use super::*;
use crate::migrate_run::UnitTrack;
use crate::migrate_run::census::Follows;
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
}

impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Cleared => "cleared",
            Self::NotCleared => "not_cleared",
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

/// What one step makes stay, and why.
#[derive(Default)]
pub(super) struct StayHold {
    /// Each entity that was asked for, with its name and why.
    keys: BTreeMap<Digest, (Option<String>, String)>,
    tied: BTreeMap<Digest, Tie>,
    /// The rows of the readers that the step answered.
    rows: BTreeSet<RowId>,
    /// The openings that were not written, by file and first byte, with the
    /// movers in them.
    openings: BTreeMap<(Vec<u8>, u64), BTreeSet<Digest>>,
    /// The first map round in which they stay.
    plan: u64,
    state: State,
    /// The state after each judged plan since, by plan. The last one is `state`.
    states: Vec<(u64, State)>,
    /// How often a row came back after the hold was cleared.
    returned: u64,
    /// An earlier step asked for the same entities for the same origin.
    repeated: bool,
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

    pub fn openings(mut self, openings: BTreeMap<(Vec<u8>, u64), BTreeSet<Digest>>) -> Self {
        self.openings = openings;
        self
    }

    fn same_step(&self, other: &Self) -> bool {
        self.keys.keys().eq(other.keys.keys())
            && self.rows == other.rows
            && self.openings.keys().eq(other.openings.keys())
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
        if self.rows.is_empty() && self.openings.is_empty() && !published {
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
                ("kind", Value::Str("opening".into())),
                ("finding", Value::Null),
                ("path", path_text(path)),
                ("offset", json_u64(*lo)),
                ("key", Value::Null),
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
            ("origin", sorted(rows.chain(openings))),
        ])
    }
}

pub(super) fn path_text(path: &[u8]) -> Value {
    Value::Str(String::from_utf8_lossy(path).into_owned())
}

/// By what the rows say. The id of a reader and the key of an entity of one
/// file have the directory of the tree in them, so their order is not used
/// where the words differ.
pub(super) fn sorted(rows: impl Iterator<Item = Vec<(&'static str, Value)>>) -> Value {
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
    holds: Vec<StayHold>,
    /// The main file of each reader in an origin.
    mains: BTreeMap<Digest, Vec<u8>>,
    /// The rows read so far for which no file and offset is known.
    without_place: u64,
    /// An image was judged.
    judged: bool,
}

impl RunLedger {
    pub fn push(&mut self, mut hold: StayHold, tracks: &[UnitTrack]) {
        hold.repeated = self.holds.iter().any(|earlier| earlier.same_step(&hold));
        let readers: BTreeSet<_> = hold.rows.iter().map(|row| row.reader).collect();
        let tracks = tracks.iter().filter(|t| readers.contains(&t.observer));
        self.mains.extend(tracks.map(|t| (t.observer, t.main_path.clone())));
        self.holds.push(hold);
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
        for hold in &mut self.holds {
            hold.read(plan, &seen, movers, published);
        }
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

#[cfg(test)]
mod tests;
