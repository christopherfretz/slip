//! What the front end's outcome digests say of the readers of an image
//! (`spec/landed/migrate/WP-953.md`): of each what the comparison of the compiled
//! code need not decide, and of all of them the table that compares the digest
//! with verify's records. The digests are the front end's. Nothing here reads
//! more in them than the verdict that it gave.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;

use slip_model::outcome_digest::{
    OutcomeDigest, OutcomeRow, RowCounts, RowKind, RowVerdict, UnitVerdict,
};
use slip_model::{Digest, Observer};
use slip_refactor::relocate::requalify::REFUSED_MOVE;

use super::super::{Value, json_obj, json_u64};
use super::main_of;
use crate::args::DigestUse;
use crate::verify_job::outcome_digest::PANICKED;

/// How many rows of a refused reader its item has, and how many reasons the
/// summary.
const SHOWN: usize = 5;
const REASONS: usize = 20;

/// What the digest holds against a reader, if it is what refuses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Not equal, and no compiler was asked.
    Different,
    /// Not known, and no compiler was asked.
    Unknown,
    /// The reader was accepted on the front end's reading, and the compiled code
    /// of the cross-check differs.
    Disagrees,
    /// The same, and the compiler of the cross-check failed on a side.
    CheckFailed,
    /// The same, and the cross-check cannot say whether the code differs.
    Unanswered,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Different => "digest_different",
            Self::Unknown => "digest_unknown",
            Self::Disagrees => "digest_disagrees",
            Self::CheckFailed => "cross_check_failed",
            Self::Unanswered => "cross_check_unanswered",
        }
    }

    /// Whether an item of the kind `name` is of a digest.
    pub fn is_name(name: &str) -> bool {
        let all =
            [Self::Different, Self::Unknown, Self::Disagrees, Self::CheckFailed, Self::Unanswered];
        all.iter().any(|kind| kind.name() == name)
    }

    /// What a refusal of the cross-check is.
    pub fn of_check(differs: bool, failed: bool) -> Self {
        match (differs, failed) {
            (true, _) => Self::Disagrees,
            (false, true) => Self::CheckFailed,
            (false, false) => Self::Unanswered,
        }
    }

    /// Whether the cross-check refuses the reader. No option releases such a
    /// one: two judges say different things of it.
    pub fn is_of_check(self) -> bool {
        matches!(self, Self::Disagrees | Self::CheckFailed | Self::Unanswered)
    }

    /// The refusal in words. `ground` is what accepted the reader before.
    pub fn check_words(self, ground: &str, why: &str) -> String {
        let end = match self {
            Self::CheckFailed => "and the compiler of the cross-check failed",
            Self::Unanswered => "and the cross-check has no answer",
            _ => "compiled code differs",
        };
        format!("{ground}, {end}: {why}")
    }
}

/// The digest of one reader, as far as a report needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Digested {
    pub unit: UnitVerdict,
    /// `None`: another judge refuses the reader, if one does.
    pub kind: Option<Kind>,
    /// Why the unit has no verdict, or what no row says.
    pub reason: String,
    /// Each reason that [`Table::add`] counts the reader for: that of the unit, if it is
    /// not known, then those of its rows.
    pub reasons: Vec<String>,
    /// Its first live rows that are not equal, and the number of all.
    pub rows: Vec<OutcomeRow>,
    pub unequal: u64,
    /// All of these, if the texts of strings are all that differs in each and the unit
    /// has nothing else against it ([`texts`]); else none.
    pub texts: TextRows,
}

/// The rows of a reader in which only the texts of strings differ. Many readers have
/// the rows of one header, so a row is kept once.
pub type TextRows = Arc<[Arc<OutcomeRow>]>;

/// What it takes to accept a reader for its [`TextRows`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextClass {
    /// The compiler made one of them from a name: the line `waive-class name-text`
    /// (`spec/landed/migrate/WP-963.md`).
    Name,
    /// The preprocessor made each from written tokens, which only the edits of the run
    /// can have changed: nothing (`spec/landed/migrate/WP-982.md`).
    Spelled,
}

impl TextClass {
    /// `None` if there are no rows. One text of a name asks for the line.
    pub fn of(rows: &[Arc<OutcomeRow>]) -> Option<Self> {
        let name = rows.iter().any(|row| Self::Name.is_in(row));
        (!rows.is_empty()).then_some(if name { Self::Name } else { Self::Spelled })
    }

    /// The component of the digest.
    pub fn name(self) -> &'static str {
        match self {
            Self::Name => "name_text",
            Self::Spelled => "spelled_text",
        }
    }

    /// Whether a text of the class differs in `row`.
    pub fn is_in(self, row: &OutcomeRow) -> bool {
        match self {
            Self::Name => row.components.name_text,
            Self::Spelled => row.components.spelled_text,
        }
    }
}

/// The rows of `said` if they can be accepted (`spec/landed/migrate/WP-963.md` §2,
/// `spec/landed/migrate/WP-982.md` §1): the unit is equal in core, nothing is against it
/// beside its rows, and each live row that is not equal is listed and differs in the
/// texts of strings alone. `tells_places`: a `spelled_text` has no place in it.
fn texts(said: &OutcomeDigest, tells_places: bool) -> &[OutcomeRow] {
    let place = !tells_places && said.rows.iter().any(|row| TextClass::Spelled.is_in(row));
    if said.reason.is_empty() && said.lists_all() && !place { &said.rows } else { &[] }
}

impl Digested {
    /// `tells_places`: the shard has the counter [`LITERAL_TABLE_COUNTER`].
    pub fn of(said: &OutcomeDigest, tells_places: bool) -> Self {
        // The message has the first row alone. In a unit that is not known it is one
        // with a reason; in another one a row that names a difference says more.
        let open = said.unit == UnitVerdict::Unknown;
        let mut rows: Vec<_> = said.rows.iter().collect();
        rows.sort_by_key(|row| (row.verdict == RowVerdict::Unknown) != open);
        Self {
            unit: said.unit,
            kind: None,
            reason: said.reason.clone(),
            reasons: counted(said).map(ToOwned::to_owned).collect(),
            rows: rows.into_iter().take(SHOWN).cloned().collect(),
            unequal: said.live.unequal().unwrap_or(u64::MAX),
            texts: texts(said, tells_places).iter().cloned().map(Arc::new).collect(),
        }
    }

    /// The same with the rows that `pool` has of other readers.
    fn shared(mut self, pool: &mut Pool) -> Self {
        let one = |row: &Arc<OutcomeRow>| {
            let same = pool.entry((row.key, row.offset)).or_insert_with(|| row.clone());
            if same == row { same.clone() } else { row.clone() }
        };
        self.texts = self.texts.iter().map(one).collect();
        self
    }

    pub fn unknown(why: impl Into<String>) -> Self {
        let (unit, reason) = (UnitVerdict::Unknown, why.into());
        let (rows, texts) = (Vec::new(), TextRows::default());
        let reasons = Some(reason.clone()).filter(|why| !why.is_empty()).into_iter().collect();
        Self { unit, kind: None, reason, reasons, rows, unequal: 0, texts }
    }

    /// What the digest has against the reader if no other judge is asked; `None`:
    /// it is equal.
    pub fn against(&self) -> Option<Kind> {
        match self.unit {
            UnitVerdict::Different | UnitVerdict::EqualInCore => Some(Kind::Different),
            UnitVerdict::Unknown => Some(Kind::Unknown),
            UnitVerdict::Equal => None,
        }
    }

    /// The same as evidence beside the reasons of another judge, under the kind of
    /// what it has against the reader.
    pub fn beside(&self) -> Option<Self> {
        let kind = self.kind.or_else(|| self.against())?;
        Some(Self { kind: Some(kind), ..self.clone() })
    }

    /// The refusal, if the front end refuses the move of the source (WP-1047). The rows
    /// are then the declarations that it names, and its text has them too.
    pub fn refused_move(&self) -> Option<&str> {
        refused_move(&self.reason)
    }

    /// The reasons for which something of the reader is not known, each once, as the summary
    /// groups them (`spec/landed/migrate/WP-1084.md` §2). The first is that of the row in
    /// [`Self::words`]. A refused move has no place in it: its declarations tell it.
    pub fn causes(&self) -> Vec<String> {
        if self.refused_move().is_some() {
            let named = self.rows.iter().any(|row| !row.file.is_empty());
            let cut = self.reason.rsplit_once(", at ").filter(|_| named);
            return vec![cut.map_or(&*self.reason, |(what, _)| what).to_owned()];
        }
        let first = self.rows.first().and_then(|row| self.reason_of(row));
        let others = self.reasons.iter().filter(|why| Some(*why) != first);
        first.into_iter().chain(others).cloned().collect()
    }

    /// The reason of `row` as the summary has it, which can say more than the row.
    fn reason_of(&self, row: &OutcomeRow) -> Option<&String> {
        let is = |why: &&String| {
            let more = why.strip_prefix(&*row.reason);
            more.is_some_and(|more| more.is_empty() || more.starts_with(", `"))
        };
        self.reasons.iter().filter(|_| !row.reason.is_empty()).find(is)
    }

    /// The same as something not known for `cause` alone: with the rows that have it.
    pub fn unknown_for(&self, cause: &str) -> Self {
        let has = |row: &&OutcomeRow| self.reason_of(row).is_some_and(|why| why == cause);
        let rows: Vec<_> = self.rows.iter().filter(has).cloned().collect();
        let reason = if rows.is_empty() { cause.into() } else { String::new() };
        Self { kind: Some(Kind::Unknown), reason, rows, ..self.clone() }
    }

    /// The first row that differs, by its kind and its entity; the reason if no row does.
    pub fn difference(&self) -> String {
        let first = self.rows.first().map(|row| format!("{} `{}`", kind_name(row.kind), row.name));
        first.unwrap_or_else(|| self.reason.clone())
    }

    /// The rows that are known to differ, each with the word of its kind.
    pub fn differing(&self) -> impl Iterator<Item = (&'static str, &OutcomeRow)> {
        let known = self.rows.iter().filter(|row| row.verdict != RowVerdict::Unknown);
        known.map(|row| (kind_name(row.kind), row))
    }

    /// The verdict in words, with the first row or the reason.
    pub fn words(&self) -> String {
        let mut out = format!("the outcome digest is {}", self.unit.name().replace('_', " "));
        if self.refused_move().is_some() {
            let _ = write!(out, ": {}", self.reason);
            return out;
        }
        if self.unequal > 0 {
            let _ = write!(out, ": {} live row(s) are not equal", self.unequal);
        }
        if let Some(first) = self.rows.first() {
            let _ = write!(out, ", first {}", row_words(first));
        }
        if !self.reason.is_empty() {
            let _ = write!(out, ": {}", self.reason);
        }
        out
    }
}

/// The rows of [`Digested::texts`] by their key and offset, of all readers.
type Pool = BTreeMap<(Option<u128>, u64), Arc<OutcomeRow>>;

/// How the judge is to use the digests.
#[derive(Clone, Copy, Debug, Default)]
pub struct Use {
    pub digest: DigestUse,
    /// `--cross-check-compiled`.
    pub cross_check: bool,
}

impl Use {
    /// Whether the compiler is asked about a reader that the digest accepts, or
    /// does not. The cross-check asks about each reader that it would be asked
    /// about without a digest.
    pub fn asks_compiler(self, accepted: bool) -> bool {
        match self.digest {
            _ if self.cross_check => true,
            DigestUse::Off => true,
            DigestUse::First => !accepted,
            DigestUse::Only => false,
        }
    }
}

/// What verify's records say of a reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Records {
    Accepted = 0,
    Undecided = 1,
    Refused = 2,
}

const RECORDS: [&str; 3] = ["accepted", "undecided", "refused"];

/// The digests of all readers of one image.
#[derive(Clone, Debug, Default)]
pub struct Table {
    /// The readers by [`Records`] and [`UnitVerdict`].
    counts: [[u64; 4]; 3],
    /// Why a row is not known: the live rows and the readers with it.
    reasons: BTreeMap<String, [u64; 2]>,
    /// Why a whole unit is not known, with its readers.
    units: BTreeMap<String, u64>,
    /// The main files of the readers on which the front end panicked, each with
    /// the message.
    panics: Vec<[String; 2]>,
    /// The entries that the map left to an owner that is no namespace, by the
    /// kind of the owner.
    dropped: BTreeMap<String, u64>,
    /// The readers whose move the front end refuses, by the kind of refusal.
    refusals: BTreeMap<String, u64>,
    /// The rows that live on neither side and are known to be unequal, and the
    /// readers with one. They decide nothing.
    not_live: NotLive,
    /// The first reader that the records accept and the digest calls
    /// different: its main file, and what differs.
    hole: Option<(String, String)>,
}

/// Counts of rows that are not live, by verdict.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct NotLive {
    readers: u64,
    different: u64,
    added: u64,
    removed: u64,
}

impl NotLive {
    fn count(&mut self, of: RowCounts) {
        let RowCounts { different, added, removed, .. } = of;
        if [different, added, removed] == [0; 3] {
            return;
        }
        self.readers += 1;
        self.different = self.different.saturating_add(different);
        self.added = self.added.saturating_add(added);
        self.removed = self.removed.saturating_add(removed);
    }

    fn json(self) -> Value {
        json_obj(vec![
            ("readers", json_u64(self.readers)),
            ("different", json_u64(self.different)),
            ("added", json_u64(self.added)),
            ("removed", json_u64(self.removed)),
        ])
    }
}

impl Table {
    pub fn count_dropped(&mut self, counters: &[slip_model::Counter]) {
        for counter in counters {
            if let Some(kind) =
                counter.name.strip_prefix("map_entries_dropped_not_at_namespace_scope.")
            {
                *self.dropped.entry(kind.to_owned()).or_default() += counter.value;
            }
        }
    }

    pub fn add(
        &mut self,
        observer: &Observer,
        records: Records,
        said: Result<&OutcomeDigest, &str>,
    ) {
        let unit = said.map_or(UnitVerdict::Unknown, |said| said.unit);
        self.counts[records as usize][unit as usize] += 1;
        let whole = said.map_or_else(Some, unit_reason);
        let refused = whole.and_then(refused_move);
        if let Some(reason) = refused {
            *self.refusals.entry(refusal_kind(reason).to_owned()).or_default() += 1;
        }
        if let Ok(said) = said {
            self.not_live.count(said.not_live);
        }
        let rows = said.ok().map_or(&[][..], row_reasons);
        for (why, n) in rows {
            let [rows, readers] = self.reasons.entry(why.clone()).or_default();
            *rows += n;
            *readers += 1;
        }
        if let Some(why) = whole {
            *self.units.entry(why.to_owned()).or_default() += 1;
            if let Some(message) = why.strip_prefix(PANICKED) {
                self.panics.push([main_of(observer), message.to_owned()]);
            }
        }
        if records == Records::Accepted && unit == UnitVerdict::Different && self.hole.is_none() {
            let words =
                said.map_or_else(|_| String::new(), |said| Digested::of(said, false).words());
            self.hole = Some((main_of(observer), words));
        }
    }

    /// The readers that verify's records accept and the digest calls different.
    fn holes(&self) -> u64 {
        self.counts[Records::Accepted as usize][UnitVerdict::Different as usize]
    }

    fn summary_counts(counts: &BTreeMap<String, u64>) -> Value {
        Value::Array(
            counts
                .iter()
                .map(|(kind, count)| {
                    json_obj(vec![("kind", Value::Str(kind.clone())), ("count", json_u64(*count))])
                })
                .collect(),
        )
    }

    /// The fields of the summary.
    pub fn json(&self) -> Vec<(&'static str, Value)> {
        let counts = RECORDS.into_iter().zip(self.counts).map(|(records, of)| {
            let of = UnitVerdict::ALL.map(|unit| (unit.name(), json_u64(of[unit as usize])));
            (records, json_obj(of.to_vec()))
        });
        let mut reasons: Vec<_> = self.reasons.iter().map(|(why, n)| (why, *n)).collect();
        reasons.sort_by_key(|&(why, [rows, readers])| (Reverse((rows, readers)), why));
        // A unit that is not known has no row to say so, and there are few such
        // reasons: the list has them all, before those of rows.
        let mut units: Vec<_> = self.units.iter().map(|(why, n)| (why, [0, *n])).collect();
        units.sort_by_key(|&(why, [_, readers])| (Reverse(readers), why));
        let reasons = units.into_iter().chain(reasons.into_iter().take(REASONS));
        let reasons = reasons.map(|(why, [rows, readers])| {
            json_obj(vec![
                ("reason", Value::Str(why.clone())),
                ("rows", json_u64(rows)),
                ("readers", json_u64(readers)),
            ])
        });
        let first = self.hole.as_ref().map_or(Value::Null, |(main, words)| {
            json_obj(vec![
                ("main", Value::Str(main.clone())),
                ("digest", Value::Str(words.clone())),
            ])
        });
        let holes = json_obj(vec![("readers", json_u64(self.holes())), ("first", first)]);
        let mut fields = vec![
            ("digest_table", json_obj(counts.collect())),
            ("digest_rows_not_live_unequal", self.not_live.json()),
            ("map_entries_dropped_not_at_namespace_scope", json_u64(self.dropped.values().sum())),
            ("map_entries_dropped_by_owner", Self::summary_counts(&self.dropped)),
            ("map_refusals", Self::summary_counts(&self.refusals)),
            ("digest_unknown_reasons", Value::Array(reasons.collect())),
            ("accepted_by_records_digest_different", holes),
        ];
        if !self.panics.is_empty() {
            let of = |[main, message]: &[String; 2]| {
                json_obj(vec![
                    ("main", Value::Str(main.clone())),
                    ("message", Value::Str(message.clone())),
                ])
            };
            let panics = self.panics.iter().map(of).collect();
            fields.push(("digest_panics", Value::Array(panics)));
        }
        fields
    }

    /// The same as lines of the output.
    pub fn lines(&self) -> Vec<String> {
        let part = |(records, of): (&str, [u64; 4])| {
            let of = UnitVerdict::ALL
                .map(|unit| format!("{} {}", of[unit as usize], unit.name().replace('_', " ")));
            format!("{records} {}", of.join(", "))
        };
        let parts: Vec<_> = RECORDS.into_iter().zip(self.counts).map(part).collect();
        let first = self.hole.as_ref();
        let first = first.map_or_else(String::new, |(main, why)| format!(", first {main}: {why}"));
        vec![
            format!("outcome digest by the word of the records: {}", parts.join("; ")),
            format!("accepted by records, digest different: {} reader(s){first}", self.holes()),
        ]
    }
}

/// Why the whole unit is not known.
fn unit_reason(said: &OutcomeDigest) -> Option<&str> {
    let open = said.unit == UnitVerdict::Unknown && !said.reason.is_empty();
    open.then_some(said.reason.as_str())
}

/// The reasons of its rows. Those of a refused move are what the refusal names, and its
/// text has them.
fn row_reasons(said: &OutcomeDigest) -> &[(String, u64)] {
    if unit_reason(said).and_then(refused_move).is_some() { &[] } else { &said.reasons }
}

/// The reasons that the summary counts a reader for.
fn counted(said: &OutcomeDigest) -> impl Iterator<Item = &str> {
    unit_reason(said).into_iter().chain(row_reasons(said).iter().map(|(why, _)| why.as_str()))
}

/// What the front end says against the move of a source, if that is the `reason`.
fn refused_move(reason: &str) -> Option<&str> {
    reason.strip_prefix("source: ")?.strip_prefix(REFUSED_MOVE)
}

/// The word of a refused move under which the summary counts it: the kind of a
/// collision without what it carries, or the name of another error.
fn refusal_kind(reason: &str) -> &str {
    let kind = reason.strip_prefix("DestinationCollision ").unwrap_or(reason);
    kind.split([':', '(']).next().unwrap_or(kind)
}

fn kind_name(kind: RowKind) -> &'static str {
    match kind {
        RowKind::Function => "function",
        RowKind::Variable => "variable",
        RowKind::MemberInitializer => "member initializer",
        RowKind::Class => "class",
        RowKind::Enumeration => "enumeration",
        RowKind::Declared => "declared",
    }
}

fn verdict_name(verdict: RowVerdict) -> &'static str {
    match verdict {
        RowVerdict::Equal => "equal",
        RowVerdict::EqualInCore => "equal_in_core",
        RowVerdict::Different => "different",
        RowVerdict::Unknown => "unknown",
        RowVerdict::Added => "added",
        RowVerdict::Removed => "removed",
    }
}

fn row_words(row: &OutcomeRow) -> String {
    let more = if row.verdict == RowVerdict::EqualInCore {
        format!(" but for {}", row.components.names().join(", "))
    } else if row.reason.is_empty() {
        String::new()
    } else {
        format!(": {}", row.reason)
    };
    let verdict = verdict_name(row.verdict).replace('_', " ");
    format!("{} `{}` {verdict}{more}", kind_name(row.kind), row.name)
}

/// A row in the evidence of an item.
pub fn row_json(row: &OutcomeRow) -> Value {
    let components = row.components.names().into_iter().map(|name| Value::Str(name.into()));
    let reason = (!row.reason.is_empty()).then(|| Value::Str(row.reason.clone()));
    let file =
        (!row.file.is_empty()).then(|| Value::Str(String::from_utf8_lossy(&row.file).into_owned()));
    let offset = file.as_ref().map(|_| json_u64(row.offset));
    json_obj(vec![
        ("row", Value::Str(kind_name(row.kind).into())),
        ("verdict", Value::Str(verdict_name(row.verdict).into())),
        ("components", Value::Array(components.collect())),
        ("reason", reason.unwrap_or(Value::Null)),
        ("name", Value::Str(row.name.clone())),
        ("file", file.unwrap_or(Value::Null)),
        ("offset", offset.unwrap_or(Value::Null)),
        ("key", row.key.map_or(Value::Null, |key| Value::Str(format!("{key:032x}")))),
    ])
}

/// The digests of the readers that a comparison is asked about, and the table
/// of all.
#[derive(Debug, Default)]
pub struct Digests {
    pub of: BTreeMap<Digest, Digested>,
    pub table: Table,
    pool: Pool,
}

impl Digests {
    /// What the front end says of `reader`, and whether it tells places from texts.
    pub fn add(&mut self, reader: Digest, said: Result<OutcomeDigest, &str>, tells_places: bool) {
        let said = said.map_or_else(Digested::unknown, |said| Digested::of(&said, tells_places));
        self.of.insert(reader, said.shared(&mut self.pool));
    }
}

#[cfg(test)]
mod tests;
