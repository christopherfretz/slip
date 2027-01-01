//! WP-1084. Where the outcome digest judges and refuses a reader, the item of the reader is
//! that of the digest (`spec/landed/migrate/WP-1084.md`). What verify's records find in such
//! a reader explains it, and is in that item.

use super::*;

/// How many findings, readers and further reasons a line of the text names.
const FIRST: usize = 3;
/// How many findings an item of the list has with their places.
const LISTED: usize = 20;
/// How many of the entities that differ beside the first an item names.
const ALSO: usize = 10;

/// A finding of verify's records in words.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Finding {
    kind: String,
    entity: String,
    pub at: Option<At>,
}

impl Finding {
    pub fn new(kind: &str, entity: &str) -> Self {
        let entity = if entity.is_empty() { "an entity without a name" } else { entity };
        Self { kind: kind.into(), entity: entity.into(), at: None }
    }

    fn json(&self, root: &Root, texts: &mut Texts<'_>) -> Value {
        json_obj(vec![
            ("kind", Value::Str(self.kind.clone())),
            ("entity", Value::Str(self.entity.clone())),
            ("place", place(self.at.as_ref(), None, root, texts)),
        ])
    }
}

/// An entity that differs in a reader (WP-1092).
#[derive(Clone, Debug)]
pub(super) struct Differs {
    kind: &'static str,
    name: String,
    /// [`Judged::keys_of`].
    keys: BTreeSet<Digest>,
    at: Option<At>,
    /// What of the plan moves at its place.
    movers: BTreeSet<Digest>,
}

impl Differs {
    /// What tells it from another one.
    fn is(&self) -> (&str, &str, &BTreeSet<Digest>) {
        (self.kind, &self.name, &self.keys)
    }

    fn json(&self, root: &Root, texts: &mut Texts<'_>) -> Value {
        json_obj(vec![
            ("kind", Value::Str(self.kind.into())),
            ("entity", Value::Str(self.name.clone())),
            ("place", place(self.at.as_ref(), None, root, texts)),
        ])
    }
}

/// The cause for which the digest refuses a reader, with what the reader says beside it.
#[derive(Clone, Debug)]
pub(super) struct OfDigest {
    /// The reason that is not known, or the first row that differs, without a place and a
    /// count.
    cause: String,
    /// The keys of the entity of that row.
    entity: BTreeSet<Digest>,
    /// The entities that differ in the reader, if the item is of a difference.
    differs: Vec<Differs>,
    pub refused_move: bool,
    /// The digest does not know something of the source as it is. A `stay` ends that only if
    /// nothing that the reader reads moves any more.
    pub of_source: bool,
    /// The reasons of the reader that this item is not of.
    also: Vec<String>,
    unequal: u64,
    pub records: BTreeSet<Finding>,
}

impl OfDigest {
    /// Nothing that varies by reader is in it. A refused move is of the declarations that it
    /// names, and a difference of its entity: two files can have one of the same name.
    pub fn id(&self, row: &Row) -> String {
        let mut of = Encoder::new();
        of.str("digest").str(row.class.name()).str(&row.kind).str(&self.cause);
        if self.refused_move {
            let keys = row.subjects.iter().map(|key| row.local.get(key).unwrap_or(key));
            for key in keys.collect::<BTreeSet<_>>() {
                of.digest(key);
            }
        }
        for key in &self.entity {
            of.digest(key);
        }
        id_of(&of)
    }

    /// What moves of the entities that differ in the reader.
    pub fn movers(&self) -> impl Iterator<Item = Digest> + '_ {
        self.differs.iter().flat_map(|of| &of.movers).copied()
    }
}

/// What the readers of an item say beside its cause.
#[derive(Debug)]
pub(super) struct Evidence {
    /// The reason, if the item is of one.
    unknown: Option<String>,
    /// The fewest and the most live rows of a reader that are not equal.
    unequal: [u64; 2],
    also: BTreeSet<String>,
    /// The entities that differ in a reader, without that of the cause. Those of the witness
    /// first.
    differs: Vec<Differs>,
    /// Those of the witness first.
    first: Vec<Finding>,
    records: usize,
}

impl Evidence {
    /// `rows` are those of one item, that of the witness first. None if it is of no digest.
    pub fn of(rows: &[Row]) -> Option<Self> {
        let causes = || rows.iter().filter_map(|row| row.cause.as_ref());
        let cause = causes().next()?;
        let all: BTreeSet<_> = causes().flat_map(|of| &of.records).collect();
        let others = all.iter().filter(|of| !cause.records.contains(of)).copied();
        let first = cause.records.iter().chain(others).take(LISTED).cloned().collect();
        let unequal = || causes().map(|of| of.unequal);
        // The readers of an item have their first one in common.
        let mut seen: BTreeSet<_> = cause.differs.first().map(Differs::is).into_iter().collect();
        let differs = causes().flat_map(|of| &of.differs).filter(|of| seen.insert(of.is()));
        let differs = differs.cloned().collect();
        Some(Self {
            unknown: (rows[0].kind == DigestKind::Unknown.name()).then(|| cause.cause.clone()),
            unequal: [unequal().min(), unequal().max()].map(Option::unwrap_or_default),
            also: causes().flat_map(|of| &of.also).cloned().collect(),
            differs,
            first,
            records: all.len(),
        })
    }

    pub fn fields(&self, root: &Root, texts: &mut Texts<'_>) -> Vec<(&'static str, Value)> {
        let mut out = Vec::new();
        out.extend(self.unknown.clone().map(|why| ("digest_reason", Value::Str(why))));
        let [least, most] = self.unequal.map(json_u64);
        if self.unequal[1] > 0 {
            out.push(("live_rows_not_equal", json_obj(vec![("least", least), ("most", most)])));
        }
        if !self.differs.is_empty() {
            let first = self.differs.iter().take(ALSO).map(|of| of.json(root, texts)).collect();
            let count = json_u64(self.differs.len() as u64);
            let all = json_obj(vec![("count", count), ("first", Value::Array(first))]);
            out.push(("also_differs", all));
        }
        if !self.also.is_empty() {
            let also = self.also.iter().cloned().map(Value::Str).collect();
            out.push(("digest_reasons_beside", Value::Array(also)));
        }
        if self.records > 0 {
            let first = self.first.iter().map(|of| of.json(root, texts)).collect();
            let count = json_u64(self.records as u64);
            out.push(("records", json_obj(vec![("count", count), ("first", Value::Array(first))])));
        }
        out
    }
}

/// The lines of [`Evidence`], and the first readers of the item.
pub(super) fn lines(item: &Value) -> Vec<String> {
    let kind = own_text(item, "kind");
    let digest = [DigestKind::Unknown, DigestKind::Different].map(DigestKind::name);
    if !digest.contains(&kind) {
        return Vec::new();
    }
    let array = |of: Option<&Value>| of.and_then(Value::as_array).unwrap_or_default().to_vec();
    let some = |all: &[Value]| {
        let first: Vec<_> = all.iter().filter_map(Value::as_str).take(FIRST).collect();
        first.join(", ")
    };
    let mut out = Vec::new();
    if let Some(readers) = item.get("readers") {
        let first = some(&array(readers.get("first")));
        out.push(format!("readers: {} ({first})", word(readers, "count")));
    }
    if let Some(rows) = item.get("live_rows_not_equal") {
        let [least, most] = ["least", "most"].map(|key| word(rows, key));
        let to = if least == most { least } else { format!("{least} to {most}") };
        out.push(format!("live rows not equal in a reader: {to}"));
    }
    if let Some(differs) = item.get("also_differs") {
        let one = |of: &Value| format!("also differs: {} {}", word(of, "kind"), word(of, "entity"));
        out.extend(array(differs.get("first")).iter().map(one));
        out.push(format!("also differs: {} in all", word(differs, "count")));
    }
    let also = array(item.get("digest_reasons_beside"));
    if !also.is_empty() {
        let more = if also.len() > FIRST { ", ..." } else { "" };
        out.push(format!("also not known for {} reason(s): {}{more}", also.len(), some(&also)));
    }
    if let Some(records) = item.get("records") {
        let first = array(records.get("first"));
        let one = |of: &Value| format!("records: {} {}", word(of, "kind"), word(of, "entity"));
        out.extend(first.iter().take(FIRST).map(one));
        out.push(format!("records: {} finding(s) in all", word(records, "count")));
    }
    out
}

impl Judged<'_> {
    /// What the digest says of `reader`, if it is the judge and refuses it. One that differs
    /// in texts alone it accepts, and something else is against the reader.
    fn refused_by_digest(&self, reader: &Digest) -> Option<Digested> {
        let verdict = &self.m.verdict;
        let of_records = || verdict.over.get(reader).map(|over| &over.digest);
        let emitted = verdict.emitted.get(reader).and_then(|refusal| refusal.digest.as_ref());
        let asked = emitted.filter(|said| said.kind.is_some_and(|kind| !kind.is_of_check()));
        let said = asked.or_else(of_records).filter(|said| said.texts.is_empty())?;
        Some(Digested { kind: Some(said.against()?), ..said.clone() })
    }

    /// Whether a name finds another entity than it did and a step ends that: the two collide, or
    /// one of them alone moves, so that a rename or a `stay` of it does. The class does not say
    /// the second where no record has the unit of the other one.
    fn compete(&self, row: &Row) -> bool {
        let moves = || row.subjects.iter().filter(|unit| self.image.1.contains(unit)).count();
        row.class == Class::Binding || row.kind == DENOTES_OTHER && moves() == 1
    }

    /// The keys by which an item tells the entity of `row` from another one of its name, none
    /// with the directory of the tree in it: those of what the plan owns at its place, whether
    /// it moves or not, else that of its name. `row` is one of [`Self::in_real_files`].
    fn keys_of(&self, row: &OutcomeRow) -> BTreeSet<Digest> {
        let at = self.before(row);
        let owned = at.map(|(path, lo)| self.p.survey.enclosing(&path, lo, self.owned));
        let mut keys = owned.unwrap_or_default();
        if keys.is_empty() {
            let known = self.table.named(&row.name, &row.file);
            keys.insert(known.unwrap_or_else(|| self.keyless(row)));
        }
        keys.iter().map(|key| self.without_root(key)).collect()
    }

    /// `said` with the real path of each file, for units can reach one header by different
    /// spellings, and a command can name a directory from its own.
    fn in_real_files(&self, reader: &Digest, said: &Digested) -> Digested {
        let mut said = said.clone();
        let Some(directory) = self.directory(reader) else { return said };
        for row in &mut said.rows {
            if let Some(path) = real_file(directory, &row.file) {
                row.file = path;
            }
        }
        said
    }

    /// The entities that differ in the reader of `said`, as far as its first rows name them.
    fn differing(&self, said: &Digested) -> Vec<Differs> {
        let one = |(kind, row): (&'static str, &OutcomeRow)| {
            let at = self.before(row);
            let movers = at.as_ref().map(|(path, lo)| self.enclosing(path, *lo));
            Differs {
                kind,
                name: row.name.clone(),
                keys: self.keys_of(row),
                at: at.map(|(path, lo)| self.at(&path, lo)),
                movers: movers.unwrap_or_default(),
            }
        };
        said.differing().map(one).collect()
    }

    /// Gives each reader that the digest refuses its rows of the digest in place of those of
    /// the records. The result has the rows as they were; `None`: nothing changed. A reader
    /// that did not parse keeps its errors, and one that only a name's text refuses its line.
    /// Two entities that compete for a name ([`Self::compete`]) keep their item, and that of the
    /// digest comes after it.
    pub(super) fn under_digest(
        &self,
        refused: &BTreeSet<Digest>,
        rows: &mut Vec<Row>,
    ) -> Option<Vec<Row>> {
        if !self.digest_judges {
            return None;
        }
        // A unit without a plan, and a reader without a verdict, have no image to judge.
        let no_image = |row: &Row| row.class == Class::Plan || row.kind == NO_VERDICT;
        let apart =
            |row: &&Row| row.error.is_some() || row.class == Class::NameText || no_image(row);
        let apart: BTreeSet<_> = rows.iter().filter(apart).filter_map(|row| row.reader).collect();
        let judged = refused.difference(&apart);
        let judged: BTreeMap<_, _> =
            judged.filter_map(|reader| Some((*reader, self.refused_by_digest(reader)?))).collect();
        if judged.is_empty() {
            return None;
        }
        let whole = rows.clone();
        let (mut findings, mut own) = (BTreeMap::<_, BTreeSet<_>>::new(), BTreeMap::new());
        let mut bound = BTreeSet::new();
        rows.retain(|row| {
            let Some(reader) = row.reader.filter(|reader| judged.contains_key(reader)) else {
                return true;
            };
            if self.compete(row) {
                bound.insert(reader);
                return true;
            }
            if let Some(finding) = &row.finding {
                let entity = self.root.without(&finding.entity);
                let finding = Finding { entity, at: row.at.clone(), ..finding.clone() };
                findings.entry(reader).or_default().insert(finding);
                return false;
            }
            let digest = !row.digest.is_empty() || row.no_digest.is_some();
            if digest {
                own.insert(reader, row.clone());
            }
            !digest
        });
        // The other entity is what differs, and the reader has the item of the two.
        let in_other: BTreeSet<_> = judged
            .iter()
            .filter(|(reader, said)| {
                let differs = said.kind == Some(DigestKind::Different);
                differs && bound.contains(*reader) && !findings.contains_key(*reader)
            })
            .map(|(reader, _)| *reader)
            .collect();
        let causes = causes(&judged);
        for (reader, said) in &judged {
            let files = self.in_real_files(reader, said);
            let records = findings.remove(reader).unwrap_or_default();
            let differs = said.kind == Some(DigestKind::Different);
            let made = |said: &Digested| {
                let mut row = Row::new(Some(*reader), Class::Proof, "");
                row.message = said.words();
                self.by_digest(&mut row, said);
                self.name_locals(&mut row);
                row
            };
            let all = said.causes();
            let listed: Vec<_> = all.iter().filter(|why| causes.contains(*why)).collect();
            let mut out = Vec::new();
            if differs && !in_other.contains(reader) {
                let row = own.remove(reader).unwrap_or_else(|| made(said));
                out.push((row, self.root.without(&said.difference())));
            }
            for why in listed {
                let first = !differs && all.first() == Some(why);
                let row = own.remove(reader).filter(|_| first);
                let row = row.unwrap_or_else(|| {
                    if first { made(said) } else { made(&said.unknown_for(why)) }
                });
                out.push((row, self.root.without(why)));
            }
            rows.extend(out.into_iter().map(|(mut row, cause)| {
                let of_difference = differs && row.kind == DigestKind::Different.name();
                let is_of = |why: &&String| **why != cause || of_difference;
                let also = all.iter().map(|why| self.root.without(why));
                let also: Vec<_> = also.collect();
                let also: Vec<_> = also.iter().filter(is_of).cloned().collect();
                let refused_move = said.refused_move().is_some();
                // The rows of the source are the same whatever moves.
                let of_source = !refused_move
                    && row.kind == DigestKind::Unknown.name()
                    && all.iter().any(|why| why.starts_with("source: "));
                let records = records.clone();
                let unequal = said.unequal;
                let first = files.rows.first().filter(|_| of_difference);
                let differs = if of_difference { self.differing(&files) } else { Vec::new() };
                // What moves in a file that the reader spells in a way of its own is of it too.
                row.subjects.extend(differs.iter().flat_map(|of| &of.movers));
                row.cause = Some(OfDigest {
                    cause,
                    entity: first.map(|row| self.keys_of(row)).unwrap_or_default(),
                    differs,
                    refused_move,
                    of_source,
                    also,
                    unequal,
                    records,
                });
                row
            }));
        }
        Some(whole)
    }
}

/// The reasons that are causes of the list. Each reader whose digest is not known is of the
/// one that most readers have, so that what follows from a cause makes no item of its own.
fn causes(judged: &BTreeMap<Digest, Digested>) -> BTreeSet<String> {
    let of: Vec<_> = judged.values().map(|said| (said.kind, said.causes())).collect();
    let mut readers = BTreeMap::<&str, usize>::new();
    for why in of.iter().flat_map(|(_, all)| all) {
        *readers.entry(why).or_default() += 1;
    }
    let unknown = of.iter().filter(|(kind, _)| *kind == Some(DigestKind::Unknown));
    let most = |all: &Vec<String>| {
        // The first of those that as many readers have.
        all.iter().rev().max_by_key(|why| readers[why.as_str()]).cloned()
    };
    unknown.filter_map(|(_, all)| most(all)).collect()
}
