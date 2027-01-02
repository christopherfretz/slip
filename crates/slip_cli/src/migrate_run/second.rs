//! The comparison of what is emitted as the second judge of a ladder run
//! (`spec/landed/migrate/WP-713.md` §1, §7 and §8): which readers it is
//! asked about, the entities of each, and what it said of each image.

mod decides;
mod digests;
mod over;
mod rows;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::io::Write;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use slip_digest::symbols::{NOT_ASKED, UNLISTED};
use slip_exec::process::{self, Limits};
use slip_exec::store::Store;
use slip_kiln::unit_symbols::Family;
use slip_model::formats::content_id;
use slip_model::migrate::symbols::Owners;
use slip_model::migrate::{
    ClassWaiver, FACT_KIND_OWNERSHIP, FactBlob, OwnershipFact, local_unit_key,
};
use slip_model::outcome_digest::UnitVerdict;
use slip_model::overlay::Overlay;
use slip_model::transform::Ownership;
use slip_model::{Counter, Digest, Observer, Phase, Shard};
use slip_spelling::real_path;
use slip_verify::run::migration::{JudgedRow, MigrationReport, Undecided as OpenRows};
use slip_verify::run::{FOUND_DIFFERS_COUNTER, LITERAL_TABLE_COUNTER};

pub(super) use super::super::emitted::SymbolList;
use super::super::emitted::{Answer, ByOrder, Judge, Nameless, Outside, Reader, Rule, Same, build};
use super::super::symbols::Compilers;
use super::MigrateRunArgs;
use super::judge::{Basis, FIRST_JUDGE_ROUND};
use super::outside::{self, Held, Rows};
use super::publication::Verdict;
use super::waive;
use super::{Failure, Result, Value, commands, json_obj, json_u64};
use crate::args::DigestUse;
use decides::Decides;
pub(super) use digests::Kind as DigestKind;
pub(super) use digests::{Digested, TextClass, TextRows, Use, row_json as digest_row_json};
use digests::{Digests, Records, Table};
pub(super) use over::{Bar, Over, Overruled, Refusing};

/// The count of [`Said::reading_only`] in the summary.
const READING_ONLY: &str = "front_end_reading_only";

/// What the comparison said of one image.
#[derive(Clone, Debug, Default)]
struct Said {
    /// The readers of the run, and those that it was asked about.
    readers: usize,
    asked: BTreeSet<Digest>,
    /// By reader; a reader of nothing that the image changes has none.
    answers: BTreeMap<Digest, Answer>,
    /// By compared reader the rows of its source whose names are proposals,
    /// not of the front end's list: those of classes, for which it is not asked,
    /// and those that it does not have.
    proposed: BTreeMap<Digest, [u64; 2]>,
    /// Of the symbols that the front end does not name.
    by_order: ByOrder,
    /// The refused readers that the command line publishes all the same.
    released: BTreeSet<Digest>,
    /// Those of `asked` that verify cannot decide.
    undecided: BTreeMap<Digest, Undecided>,
    /// The readers whose outcome digest accepts them (WP-953). The compiler was
    /// asked about them only to check the digest.
    by_digest: BTreeSet<Digest>,
    /// Those that it is what refuses, or the cross-check of what the front end
    /// read.
    against: BTreeSet<Digest>,
    /// Those that verify cannot decide and whose digest is equal, but that may not
    /// be accepted for it. No compiler was asked.
    barred: BTreeSet<Digest>,
    /// The accepted readers that only the front end's reading speaks for: an equal
    /// digest, or that it reads no changed file, and no compiled comparison.
    reading_only: BTreeSet<Digest>,
    /// The digests of all readers. `None` if the run asks none.
    digests: Option<Table>,
    /// Of a run that asks the digest also of the readers that verify refuses
    /// (WP-979): those of `asked` that it accepts over the records, and those that
    /// stay refused though it is equal.
    over_records: Option<Overruled>,
    /// Of a run in which the digest judges (WP-984): what it did beside the records.
    decides: Option<Decides>,
    /// In a closed world, the rows of each reader whose digest has nothing against it but
    /// the texts of strings, with a spelled one among them (WP-982), accepted or not.
    texts: BTreeMap<Digest, TextRows>,
    /// Those in which verify leaves a row undecided, accepted or not.
    with_undecided_rows: BTreeSet<Digest>,
    /// Of a run that asks the digest, by reader that verify cannot decide the rows that
    /// differ and have no known place (WP-1104), whether or not it is accepted.
    unplaced: BTreeMap<Digest, Vec<JudgedRow>>,
    /// The readers that are accepted for the texts in their digests.
    for_texts: BTreeSet<Digest>,
    /// The commands that the front end does not take and that may read a file
    /// which the image changes.
    outside: Vec<Held>,
}

impl Said {
    /// The accepted readers: those of which every row is decided, those of
    /// which a row is not, and of the latter those that only this comparison
    /// decides.
    fn accepted(&self) -> [usize; 3] {
        let accepted = self.accepted_readers().filter(|&reader| !self.is_over(*reader));
        let by_compiler = |reader: &&Digest| self.undecided.contains_key(reader);
        let open =
            |reader: &&Digest| by_compiler(reader) || self.with_undecided_rows.contains(reader);
        [
            accepted.clone().filter(|reader| !open(reader)).count(),
            accepted.clone().filter(open).count(),
            accepted.filter(by_compiler).count(),
        ]
    }

    /// Whether the digest accepts the reader over verify's records.
    fn is_over(&self, reader: Digest) -> bool {
        self.over_records.as_ref().is_some_and(|over| over.is(reader))
    }

    /// The readers that an equal digest accepts. One that is accepted over the records for
    /// its texts (WP-990) is none of them.
    fn equal(&self) -> usize {
        let texts = self.over_records.as_ref().map_or(0, |over| over.for_texts.len());
        self.decided(self.readers).digest.unwrap_or_default() + self.overruled() - texts
    }

    /// The rows without a known place of the readers that the digest accepts: an equal
    /// one, or one that is equal but for texts (WP-1104).
    fn released_unplaced(&self) -> impl Iterator<Item = (Digest, &[JudgedRow])> {
        let equal = |id: &Digest| self.by_digest.contains(id) && !self.against.contains(id);
        let accepted = move |id: &Digest| equal(id) || self.for_texts.contains(id);
        self.unplaced.iter().filter(move |(id, _)| accepted(id)).map(|(id, rows)| (*id, &**rows))
    }

    fn overruled(&self) -> usize {
        self.over_records.as_ref().map_or(0, |over| over.accepted.len())
    }

    /// The readers that the digest settles and no compiler was asked about.
    fn digest_alone(&self) -> usize {
        let settled = [&self.by_digest, &self.against, &self.barred].into_iter().flatten();
        let over = self.over_records.iter().flat_map(|over| over.accepted.keys());
        let settled: BTreeSet<_> = settled.chain(over).collect();
        settled.into_iter().filter(|reader| !self.answers.contains_key(reader)).count()
    }

    fn accepted_readers(&self) -> impl Iterator<Item = &Digest> + Clone {
        let refused = |reader: &&Digest| {
            // Whatever the digest or a compiler says of its texts, it is accepted for them.
            if self.is_over(**reader) {
                return false;
            }
            let differs = matches!(self.answers.get(reader), Some(Answer::Refused { .. }));
            let open = self.undecided.get(reader).is_some_and(|u| u.open.is_some());
            let differs = differs || self.against.contains(reader);
            open || differs && !self.released.contains(reader)
        };
        self.asked.iter().filter(move |reader| !refused(reader))
    }

    /// The readers that are accepted for the texts in their digests and by nothing else
    /// (`spec/landed/migrate/WP-1146.md` §2).
    fn texts_alone(&self) -> usize {
        let accepted: BTreeSet<_> = self.accepted_readers().collect();
        self.for_texts.iter().filter(|id| !self.is_over(**id) && !accepted.contains(id)).count()
    }

    /// Takes in a reader that verify refuses and something else accepts, with what its
    /// compiler says if that was asked.
    fn ask_over(&mut self, reader: Digest, answer: Option<Answer>) {
        self.asked.insert(reader);
        if !matches!(answer, Some(Answer::Same(_) | Answer::Refused { .. })) {
            self.reading_only.insert(reader);
        }
        self.answers.extend(answer.map(|answer| (reader, answer)));
    }

    /// Each of `readers` readers in one part: by what it is accepted, or not
    /// at all (WP-942). The command line decides nothing: a reader that it only
    /// publishes all the same is refused.
    fn decided(&self, readers: usize) -> Decided {
        let digest = self.digests.as_ref().map(|_| 0);
        let over_records = self.over_records.as_ref().map(|_| 0);
        let mut by = Decided { nobody: readers, digest, over_records, ..Decided::default() };
        for reader in self.accepted_readers().filter(|&reader| !self.released.contains(reader)) {
            if self.is_over(*reader) {
                by = by.overruled(1);
                continue;
            }
            if let Some(n) = by.digest.as_mut().filter(|_| self.by_digest.contains(reader)) {
                *n += 1;
            }
            by.nobody -= 1;
            match self.undecided.get(reader) {
                None => by.records += 1,
                Some(open) if open.rows.differing.is_empty() => by.compiler_equal_rows += 1,
                Some(_) => by.compiler_differing_rows += 1,
            }
        }
        by
    }

    /// The changed texts of printed arguments that are accepted, once for each
    /// reader, and the readers that have one.
    fn printed(&self) -> [usize; 2] {
        let texts = self.answers.values().map(|answer| match answer {
            Answer::Same(same) => same.texts.len(),
            _ => 0,
        });
        texts.filter(|n| *n > 0).fold([0, 0], |[all, by], n| [all + n, by + 1])
    }

    /// The counts of `accepted` for the summary, with the readers that nothing
    /// accepts, and as a line of the output. There the readers that the records
    /// accept, those of the compiler and the refused ones add up to all.
    fn whose(&self) -> ([(&'static str, usize); 5], String) {
        let [decided, accepted_undecided, by_compiler] = self.accepted();
        let own = accepted_undecided - by_compiler;
        let over = self.overruled();
        let texts = self.texts_alone();
        let refused = self.readers - decided - accepted_undecided - over - texts;
        let part = |n, by| if n == 0 { String::new() } else { format!("; {n} accepted {by}") };
        let over = part(over, "by the outcome digest over the records");
        let texts = part(texts, "for the texts in their outcome digests");
        let line = format!(
            "{} reader(s): {} decided by the records, {own} of them although a row stayed undecided; {by_compiler} accepted by the compiled comparison{over}{texts}; {refused} refused",
            self.readers,
            decided + own,
        );
        let counts = [
            ("undecided", self.undecided.len()),
            ("decided_by_records", decided),
            ("accepted_undecided", accepted_undecided),
            ("decided_by_compiler", by_compiler),
            ("refused", refused),
        ];
        (counts, line)
    }

    /// The main files of the accepted readers for which the compiler emits
    /// nothing that is written with a moved name, sorted (WP-907).
    fn no_moved_name(&self, observers: &[Observer]) -> Vec<String> {
        let accepted = |id: &Digest| self.undecided.get(id).is_some_and(Undecided::no_moved_name);
        let mut mains: Vec<_> = observers.iter().filter(|o| accepted(&o.id)).map(main_of).collect();
        mains.sort();
        mains
    }
}

/// By what the readers of an image are accepted. The parts add up to all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_field_names, reason = "the name of the count in the summary")]
pub(super) struct Decided {
    /// By verify alone. It can leave a row undecided there too (`verify.md`
    /// §7.4).
    records: usize,
    /// By the compiled comparison: each row that verify left to it is undecided
    /// and equal in both images.
    compiler_equal_rows: usize,
    /// By the compiled comparison, with a row that differs between the images.
    compiler_differing_rows: usize,
    /// Refused, or without a verdict.
    nobody: usize,
    /// Those of `records` that the outcome digest accepts, if the run asks for
    /// it (WP-953).
    digest: Option<usize>,
    /// By the outcome digest over verify's records, which refuse them, if the run
    /// asks for it (WP-979). They are in no other part.
    over_records: Option<usize>,
}

impl Decided {
    /// The counts under their names in the summary.
    pub fn counts(self) -> Vec<(&'static str, usize)> {
        let digest = self.digest.map(|n| ("decided_by_digest", n));
        let over = self.over_records.map(|n| ("decided_by_digest_over_records", n));
        self.parts().into_iter().chain(digest).chain(over).collect()
    }

    /// The same with `n` of the readers that nobody accepted accepted by the digest
    /// over the records.
    pub fn overruled(self, n: usize) -> Self {
        let over_records = self.over_records.map(|over| over + n);
        Self { nobody: self.nobody - n, over_records, ..self }
    }

    /// The same with `n` of the readers that verify and their digests accept counted as
    /// accepted over a name that finds another entity (WP-1128).
    pub fn over_names(self, n: usize) -> Self {
        let digest = self.digest.map(|by| by - n);
        Self { records: self.records - n, nobody: self.nobody + n, digest, ..self }.overruled(n)
    }

    fn parts(self) -> [(&'static str, usize); 4] {
        [
            ("decided_by_records", self.records),
            ("decided_by_compiler_equal_rows", self.compiler_equal_rows),
            ("decided_by_compiler_differing_rows", self.compiler_differing_rows),
            ("not_decided", self.nobody),
        ]
    }

    pub fn line(self) -> String {
        let readers: usize = self.parts().iter().map(|(_, n)| n).sum();
        let readers = readers + self.over_records.unwrap_or_default();
        let counts = self.counts().into_iter();
        let parts: Vec<_> = counts.map(|(name, n)| format!("{n} {name}")).collect();
        format!("{readers} reader(s): {}", parts.join(", "))
    }
}

/// A reader against which only rows speak that say what a template could find
/// (WP-794, WP-799).
#[derive(Clone, Debug)]
struct Undecided {
    rows: OpenRows,
    /// How many of its listed findings have which cause.
    causes: BTreeMap<String, u64>,
    /// What the comparison that found it equal covers.
    covers: Option<Covers>,
    /// Why the comparison does not accept it; `None`: it does.
    open: Option<String>,
}

/// What stands behind an `equal`: the emitted entities that are written with a
/// moved name, and the changed files that the compile of the image read.
#[derive(Clone, Copy, Debug)]
struct Covers {
    moved: u64,
    image_files: u64,
}

impl Covers {
    fn of(answer: &Answer) -> Option<Self> {
        let Answer::Same(same) = answer else { return None };
        Some(Self { moved: same.moved, image_files: same.image_files })
    }
}

impl Undecided {
    /// Whether it is accepted although no moved name is emitted (WP-907).
    fn no_moved_name(&self) -> bool {
        self.open.is_none() && self.covers.is_some_and(|covers| covers.moved == 0)
    }
}

/// A reader that verify cannot decide and whose compiler emits the same for
/// the image, or whose outcome digest is equal. Only [`Covered::of`] makes the
/// first, from the answer for this reader and this image, and
/// [`Covered::by_digest`] the other: no option and no other rule accepts such a
/// reader.
#[derive(Clone, Debug)]
pub(super) struct Covered(Digest);

impl Covered {
    /// More is asked than of a reader that verify accepts, as nothing else
    /// speaks for this one: also that no row of `rows` bars it
    /// ([`rows::held`]), and, where the compiler emits nothing that is written
    /// with a moved name, what [`rows::held_without_a_name`] says, that no text
    /// changed (WP-925) and that the image was compiled. The error says what is
    /// missing.
    fn of(
        reader: Digest,
        answer: &Answer,
        rows: &OpenRows,
        hold: bool,
    ) -> std::result::Result<Self, String> {
        match answer {
            Answer::Same(Same { instead: Some(who), .. }) => {
                Err(format!("only the compiler of the command decides it, not {who}"))
            }
            Answer::Same(same) => {
                let unnamed = same.moved == 0;
                let not_read = || {
                    let why = "the compile of the image read no file that the image changes";
                    (unnamed && same.image_files == 0).then(|| why.to_owned())
                };
                // The code is not equal byte for byte then, which is why equal code
                // without a moved name is enough.
                let text_changed = || {
                    let text = same.texts.first().filter(|_| unnamed)?;
                    Some(format!(
                        "the compiler emits nothing that is written with a moved name, and {} text(s) in it changed: `{}` to `{}`",
                        same.texts.len(),
                        text.before,
                        text.after
                    ))
                };
                unnamed
                    .then(|| rows::held_without_a_name(rows))
                    .flatten()
                    .or_else(text_changed)
                    .or_else(not_read)
                    .or_else(|| rows::held(rows, hold))
                    .map_or(Ok(Self(reader)), Err)
            }
            Answer::NotCompiled { compiler } => Err(format!("{compiler} is not on this machine")),
            Answer::Refused { why, .. } => Err(why.clone()),
        }
    }

    /// The front end resolves everything in the reader to the same things
    /// (WP-953). `rows` are those that verify leaves to it. A row of code that
    /// is not live in this reader is not of the digest's verdict, so the
    /// commands have to be all that will ever compile it. With
    /// `--hold-unseen-rows` what [`rows::held`] says holds the reader here too;
    /// without it no row does, also none without a known place (WP-1104). The
    /// error is what bars an equal digest, in the words of the compiled
    /// comparison, or `None` for one that is not equal.
    fn by_digest(
        reader: Digest,
        said: &Digested,
        rows: Left<'_>,
        hold: bool,
    ) -> std::result::Result<Self, Option<String>> {
        if said.unit != UnitVerdict::Equal {
            return Err(None);
        }
        match digest_barred(rows, hold) {
            Some(bar) => Err(Some(bar)),
            None => Ok(Self(reader)),
        }
    }

    pub fn reader(&self) -> Digest {
        self.0
    }
}

/// Whether the digest judges a move: with `only` (`spec/landed/migrate/WP-984.md`). The one
/// place that says it of a run. The look-up of the compilers, the gate and the report ask it. The
/// commands of the plan are all that will ever compile what the run changes
/// (`spec/migrate.md` §1.1), so what no command emits is nowhere.
pub(super) fn digest_judges(uses: DigestUse) -> bool {
    uses == DigestUse::Only
}

/// Why the answer of the cross-check does not confirm a reader that only the digest
/// accepted, where it is no refusal of its own; `None`: it does. Verify cannot decide
/// the reader, or refuses it (WP-979). It ends as without a digest, so the answer has
/// to be [`Covered`], and nothing in `found` against it ([`found_in`]). A command that
/// was not compiled confirms nobody.
fn not_confirmed(
    reader: Digest,
    answer: Option<&Answer>,
    (rows, hold): (&OpenRows, bool),
    found: impl Fn(Digest) -> Option<String>,
) -> Option<String> {
    match answer {
        None => Some("nothing compared what its compiler emits".to_owned()),
        Some(Answer::Refused { .. }) => None,
        Some(answer) => {
            Covered::of(reader, answer, rows, hold).map_or_else(Some, |_| found(reader))
        }
    }
}

/// What verify's records leave to the digest in one reader.
#[derive(Clone, Copy, Debug)]
enum Left<'a> {
    /// These rows, which they cannot decide.
    Rows(&'a OpenRows),
    /// They refuse the reader (WP-979).
    Refused,
}

/// Why verify's own word against a reader holds it under `--hold-unseen-rows`.
const HOLDS_REFUSED: &str = "verify refuses it, and `--hold-unseen-rows` holds each such reader: no record says where all the code of its rows is compiled";

/// Why no outcome digest accepts a reader of which verify leaves `rows` to it,
/// whatever it says; `None`: it can. The digest has the result of each row at its live
/// uses, so it does not matter to it where a row happened
/// (`spec/landed/migrate/WP-1104.md`): only `--hold-unseen-rows` bars.
fn digest_barred(rows: Left<'_>, hold: bool) -> Option<String> {
    if !hold {
        return None;
    }
    match rows {
        Left::Rows(rows) => rows::held(rows, hold),
        Left::Refused => Some(HOLDS_REFUSED.to_owned()),
    }
}

/// The rows for whose texts a refused reader with the digest `said` can be accepted, by
/// what their [`TextClass`] takes (`spec/landed/migrate/WP-963.md` §2,
/// `spec/landed/migrate/WP-982.md` §1); none if it cannot. `rows` are what verify leaves to
/// the digest, `None` of a reader that it accepts, and `answer` is what the compiled
/// comparison says, if it was asked.
fn by_texts(
    said: &Digested,
    (uses, hold): (DigestUse, bool),
    rows: Option<Left<'_>>,
    answer: Option<&Answer>,
) -> TextRows {
    let compiled = match answer {
        Some(Answer::Refused { strings, .. }) => *strings,
        // Here a compiler checks what was accepted, and says nothing against this one.
        _ if uses == DigestUse::Only => true,
        // The emitted code is equal, and no text differs there. The line is about one that does.
        Some(Answer::Same(same)) => {
            TextClass::of(&said.texts) == Some(TextClass::Spelled) && by_own(same)
        }
        Some(Answer::NotCompiled { .. }) | None => false,
    };
    // Of one that verify accepts no row can bar it.
    let barred = rows.is_some_and(|rows| digest_barred(rows, hold).is_some());
    if compiled && !barred { said.texts.clone() } else { TextRows::default() }
}

/// Whether the compiler of the reader's own command said it, of a file that the image
/// changes.
fn by_own(same: &Same) -> bool {
    same.instead.is_none() && same.image_files > 0
}

/// What the comparison said of each image it was asked about.
#[derive(Clone, Debug, Default)]
pub(super) struct Images {
    /// The image that was asked about last.
    last: Option<Digest>,
    /// The image that the last search of the judged control ended on.
    end: Option<Digest>,
    said: BTreeMap<Digest, Said>,
    /// The readers that it refused in some image, and what stays for them.
    doubts: BTreeMap<Digest, Doubt>,
    /// The commands that the front end does not take.
    pub outside: Rows,
}

/// A reader that the comparison refused, and its price.
#[derive(Clone, Debug, Default)]
struct Doubt {
    /// Of the first image that was refused.
    refusal: Refusal,
    /// The movers held back because the difference names them.
    named: BTreeSet<Digest>,
    /// Those held back because the reader is still not confirmed.
    held: BTreeSet<Digest>,
    /// How many stays there were for what a difference names.
    narrow: u64,
}

/// One entity under `--from` in one file.
#[derive(Debug)]
struct Row {
    key: Digest,
    /// What moves it: its own unit, or the one it is part of.
    unit: Digest,
}

/// The entities of each command, from its own parse.
#[derive(Debug, Default)]
pub(super) struct Entities {
    files: HashMap<Digest, Arc<Vec<Row>>>,
    observers: BTreeMap<Digest, Vec<Arc<Vec<Row>>>>,
}

impl Entities {
    /// Reads the round-0 shard of one command.
    pub fn observe(&mut self, store: &Store, shard: &Shard) -> Result<()> {
        let mut own = Vec::new();
        for id in shard.facts.iter().flat_map(|f| &f.blobs) {
            let rows = if let Some(rows) = self.files.get(id) {
                Arc::clone(rows)
            } else {
                let bytes = store
                    .read_blob(id)
                    .map_err(|e| commands::store_failure(store.root(), &e))?
                    .ok_or_else(|| Failure::Input(format!("the facts {id} are missing")))?;
                let rows = rows(&bytes).map_err(|e| Failure::Input(format!("facts {id}: {e}")))?;
                let rows = Arc::new(rows);
                self.files.insert(*id, Arc::clone(&rows));
                rows
            };
            if !rows.is_empty() {
                own.push(rows);
            }
        }
        self.observers.insert(shard.observer, own);
        Ok(())
    }

    /// The units of `moving` that `keys` are or are part of: by the parse of
    /// `reader`, and by all of the run for one that moves nothing there. The
    /// facts have no row of a member: one that leads to nothing is of its unit
    /// in `owners`.
    fn named(
        &self,
        reader: Digest,
        keys: &BTreeSet<Digest>,
        moving: &BTreeSet<Digest>,
        owners: &Owners,
    ) -> BTreeSet<Digest> {
        let moves = |row: &&Row| keys.contains(&row.key) && moving.contains(&row.unit);
        let own = self.observers.get(&reader).into_iter().flatten();
        let own: Vec<&Row> = own.flat_map(|rows| rows.iter()).filter(moves).collect();
        let found: BTreeSet<Digest> = own.iter().map(|row| row.key).collect();
        let all = self.files.values().flat_map(|rows| rows.iter()).filter(moves);
        let others = all.filter(|row| !found.contains(&row.key));
        let rows: Vec<&Row> = own.iter().copied().chain(others).collect();
        let found: BTreeSet<Digest> = rows.iter().map(|row| row.key).collect();
        let members = keys.iter().filter(|key| !found.contains(key));
        let units = members.flat_map(|key| owners.of_member(*key));
        let units = units.filter(|unit| moving.contains(unit));
        rows.iter().map(|row| row.unit).chain(units).collect()
    }

    /// The units of `moving` that a refusal is about: those of its `keys`, and of
    /// each symbol without a name the owners, or its users if none of them moves.
    fn refused(
        &self,
        reader: Digest,
        (keys, nameless): (&BTreeSet<Digest>, &Nameless),
        moving: &BTreeSet<Digest>,
        owners: &Owners,
    ) -> BTreeSet<Digest> {
        let mut keys = keys.clone();
        let mut units = BTreeSet::new();
        for owned in nameless.values() {
            let moving: Vec<Digest> = owned.units.intersection(moving).copied().collect();
            if moving.is_empty() {
                keys.extend(&owned.users);
            }
            units.extend(moving);
        }
        units.extend(self.named(reader, &keys, moving, owners));
        units
    }
}

/// The entities of a fact blob.
fn rows(bytes: &[u8]) -> std::result::Result<Vec<Row>, String> {
    let blob = FactBlob::from_bytes(bytes).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in blob.rows.iter().filter(|r| r.kind == FACT_KIND_OWNERSHIP) {
        let fact = OwnershipFact::from_bytes(&row.payload).map_err(|e| e.to_string())?;
        let own = fact.entities.iter().map(|e| (e.key, e));
        let local = fact.local.iter().map(|e| (local_unit_key(&e.key, &blob.file), e));
        for (key, e) in own.chain(local) {
            let unit = if e.is_unit { key } else { e.unit.unwrap_or(key) };
            out.push(Row { key: e.key, unit });
        }
    }
    Ok(out)
}

/// Why the comparison refuses a reader's image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Refusal {
    pub why: String,
    pub first: Option<String>,
    /// The units that move and that the difference names.
    pub movers: BTreeSet<Digest>,
    /// The symbols that it is about, if one of them has no name.
    pub nameless: BTreeSet<String>,
    /// The symbols that a report names.
    pub symbols: SymbolList,
    /// The changed files that its compiler reads and the front end does not.
    pub unlisted: BTreeSet<Vec<u8>>,
    /// How verify accepts the reader.
    verify: &'static str,
    /// Verify cannot decide the reader, so no option releases it (WP-794).
    undecided: bool,
    /// Verify cannot decide the reader, and the comparison found no
    /// difference and names nothing: the rows of verify stand.
    pub open: bool,
    /// What the outcome digest says of the reader, if the run asks for it.
    pub digest: Option<Digested>,
    /// The first error line of the compiler, where it rejects the image.
    pub rejected: Option<String>,
    /// The rows for whose texts the reader can be accepted, else none ([`by_texts`]).
    pub texts: TextRows,
    /// The digest refuses the reader over verify's records, which accept it (WP-984).
    pub over_records: bool,
}

/// What the message of such a reader ends with.
pub(super) const RECORDS_ACCEPT: &str = "; the records accept this reader";

impl Refusal {
    /// Whether it is the cross-check that refuses the reader. No option releases
    /// such a one.
    fn of_check(&self) -> bool {
        self.digest.as_ref().and_then(|said| said.kind).is_some_and(DigestKind::is_of_check)
    }

    pub fn text(&self) -> String {
        match &self.first {
            Some(first) => format!("{}, first at `{first}`", self.why),
            None => self.why.clone(),
        }
    }
}

#[derive(Debug)]
pub(super) struct Second {
    judge: Judge,
    ownership: Ownership,
    entities: Entities,
    released: BTreeSet<Digest>,
    /// `--hold-unseen-rows`.
    hold: bool,
    digests: Use,
    /// The line `waive-class name-text`, if there is one.
    name_text: Option<ClassWaiver>,
}

fn main_of(observer: &Observer) -> String {
    String::from_utf8_lossy(&observer.main.path).into_owned()
}

/// How the command line names one reader: by its main file, or by its
/// identity where several commands compile that file.
fn reader_name(observer: &Observer, observers: &[Observer], outside: &Rows) -> String {
    let same = observers.iter().filter(|o| o.main.path == observer.main.path);
    let same = same.count() + outside.of_main(&main_of(observer));
    if same == 1 { main_of(observer) } else { observer.id.to_string() }
}

/// The readers of `--publish-unconfirmed`. A name that is not one reader is
/// an error.
pub(super) fn released(
    args: &MigrateRunArgs,
    observers: &[Observer],
    outside: &[Outside],
) -> Result<BTreeSet<Digest>> {
    let all = || {
        let own = observers.iter().map(|o| (o.id, o.main.path.as_slice()));
        own.chain(outside::ids(outside))
    };
    let one = |name: &Vec<u8>| {
        let named: Vec<_> = all()
            .filter(|(id, main)| main == name || id.to_string().as_bytes() == name.as_slice())
            .map(|(id, _)| id)
            .collect();
        let name = String::from_utf8_lossy(name);
        match named[..] {
            [reader] => Ok(reader),
            [] => Err(format!("no command of this run compiles `{name}`")),
            _ => {
                let ids: Vec<_> = named.iter().map(Digest::to_string).collect();
                Err(format!(
                    "{} commands compile `{name}`: name one of {}",
                    ids.len(),
                    ids.join(" ")
                ))
            }
        }
    };
    let readers = args.unconfirmed.iter().map(one).collect::<std::result::Result<_, _>>();
    readers.map_err(|e| Failure::Input(format!("migrate run: --publish-unconfirmed: {e}")))
}

fn path(bytes: &[u8]) -> PathBuf {
    PathBuf::from(OsString::from_vec(bytes.to_vec()))
}

/// A shard of the run and its content id. An error names the shard.
fn shard(
    store: &Store,
    (plan, phase, round): (&Digest, Phase, u64),
    observer: &Observer,
) -> std::result::Result<(Shard, Digest), String> {
    let at = |e: &dyn std::fmt::Display| {
        format!("the {phase:?} shard of {} in round {round}: {e}", observer.id)
    };
    let bytes = store.read_shard(plan, phase, round, &observer.id).map_err(|e| at(&e))?;
    let bytes = bytes.ok_or_else(|| at(&"there is none"))?;
    let id = content_id(&bytes).map_err(|e| at(&e))?;
    Ok((Shard::from_bytes(&bytes).map_err(|e| at(&e))?, id))
}

/// Looks up the compiler of every command, before the run does any work.
pub(super) fn judge(
    args: &MigrateRunArgs,
    store: &Store,
    readers: (&[Observer], &[Outside]),
    err: &mut dyn Write,
) -> Result<Judge> {
    let scratch = store.scratch_dir().map_err(|e| commands::store_failure(store.root(), &e))?;
    let pool = commands::token_pool(args.run.jobs);
    let options = commands::pool_options(&args.run, pool.jobs(), &mut std::io::sink());
    let budget = options.admission.budget;
    let limits = Limits {
        address_space: None,
        timeout: options.observer_timeout,
        rss_cap: options.admission.observer_memory.or((budget > 0).then_some(budget)),
    };
    let mut say = |line: &str| {
        let _ = writeln!(err, "slip: {line}");
    };
    let dir = scratch.join("emitted");
    // Nobody asks the compiler of a reader then, so it need not be there (WP-984).
    let judges = digest_judges(args.outcome_digest);
    let idle = judges && !args.cross_check_compiled;
    Judge::with(dir, readers, (&args.compilers, idle), pool, limits, budget, &mut say)
        .map_err(|e| Failure::Input(format!("migrate run: {e}")))
}

/// Writes which compiler `judge` found for each reader, and names the file to
/// the workers of `args`: they take the names of its symbols from it
/// (`spec/landed/migrate/WP-852.md`).
pub(super) fn name_compilers(
    args: &MigrateRunArgs,
    store: &Store,
    readers: &[Observer],
    judge: &Judge,
) -> Result<MigrateRunArgs> {
    let scratch = store.scratch_dir().map_err(|e| commands::store_failure(store.root(), &e))?;
    let file = scratch.join("symbols-compilers");
    let of = |observer: &Observer| {
        let (family, major) = judge.family(observer)?;
        let family = match family {
            build::Family::Clang => Family::Clang,
            build::Family::Gcc => Family::Gnu,
        };
        Some((observer.id, (family, major)))
    };
    let compilers = Compilers(readers.iter().filter_map(of).collect());
    std::fs::write(&file, compilers.to_bytes())
        .map_err(|e| Failure::Input(format!("migrate run: {}: {e}", file.display())))?;
    let mut args = args.clone();
    args.run.symbols_compilers = Some(file);
    Ok(args)
}

/// Notes that `reader` is refused. The first reason counts. If verify could not
/// decide the reader at first and accepts it now, then this reason does: an
/// option releases the reader from here on. A refusal of the cross-check counts
/// before any other, as no option releases the reader then.
fn doubt(doubts: &mut BTreeMap<Digest, Doubt>, reader: Digest, refusal: &Refusal) {
    let doubt = doubts.entry(reader);
    let doubt = doubt.or_insert_with(|| Doubt { refusal: refusal.clone(), ..Doubt::default() });
    let decided = doubt.refusal.undecided && !refusal.undecided;
    if !doubt.refusal.of_check() && (decided || refusal.of_check()) {
        doubt.refusal = refusal.clone();
    }
}

/// Why equal code does not accept a reader, by the counters of its verify shard;
/// `None`: it does. Equal code says nothing of what a template found, so only a shard
/// that says that no found thing may differ accepts (`spec/landed/migrate/WP-908.md`).
/// One that is not readable, or without the counter, does not say so.
fn found_differs(counters: std::result::Result<Vec<Counter>, String>) -> Option<String> {
    let counters = match counters {
        Ok(counters) => counters,
        Err(why) => return Some(why),
    };
    match counters.iter().find(|c| c.name == FOUND_DIFFERS_COUNTER).map(|c| c.value) {
        Some(0) => None,
        Some(n) => Some(format!(
            "a template may have found something else in {n} row(s) of verify, and equal code \
             does not show that"
        )),
        None => Some("verify does not say whether a template found something else".to_owned()),
    }
}

/// [`found_differs`] of the reader `id` in the verify pass `round` of `plan`.
fn found_in(
    store: &Store,
    (plan, round): (&Digest, u64),
    readers: &[Opened<'_>],
    id: Digest,
) -> Option<String> {
    let reader = readers.iter().find(|r| r.observer.id == id);
    let reader = reader.ok_or_else(|| format!("{id} is no reader of the image"));
    let of = |r: &Opened<'_>| shard(store, (plan, Phase::Verify, round), r.observer);
    found_differs(reader.and_then(of).map(|(shard, _)| shard.counters))
}

/// Accepts in `verdict` those of the readers `marked`, which verify cannot
/// decide, whose answer is [`Covered`] and against which `found` has nothing
/// ([`found_in`]), and says of the others why not. `not_asked` says it of one
/// that no compiler is to decide, whatever its answer is.
fn settle_undecided(
    (marked, hold): (Vec<Digest>, bool),
    found: impl Fn(Digest) -> Option<String>,
    not_asked: impl Fn(Digest) -> Option<String>,
    answers: &BTreeMap<Digest, Answer>,
    said: &mut Said,
    verdict: &mut Verdict,
) {
    for reader in marked {
        let rows = verdict.undecided[&reader].clone();
        let settled = not_asked(reader);
        let answer = answers.get(&reader).filter(|_| settled.is_none());
        let covered = answer.map(|answer| Covered::of(reader, answer, &rows, hold));
        let causes = verdict.why.get(&reader).map(|why| why.findings.causes.clone());
        let open = match covered {
            Some(Ok(covered)) => {
                let why = found(reader);
                if why.is_none() {
                    verdict.accept(&covered);
                }
                why
            }
            Some(Err(why)) => Some(why),
            None => Some(
                settled.unwrap_or_else(|| "it reads no file that the image changes".to_owned()),
            ),
        };
        if let Some(why) = &open {
            let first = answer.and_then(|answer| match answer {
                Answer::Refused { first, .. } => first.as_ref(),
                _ => None,
            });
            verdict.held_back_by.explain(reader, why, first);
        }
        let causes = causes.unwrap_or_default();
        let covers = answer.and_then(Covers::of);
        said.undecided.insert(reader, Undecided { rows, causes, covers, open });
    }
}

impl Second {
    pub fn new(
        judge: Judge,
        ownership: &Ownership,
        entities: Entities,
        released: BTreeSet<Digest>,
        (hold, digests, name_text): (bool, Use, Option<ClassWaiver>),
    ) -> Self {
        let ownership = ownership.clone();
        Self { judge, ownership, entities, released, hold, digests, name_text }
    }

    /// Asks about the readers of an image that moves the units `movers`,
    /// apart from `refused`, those that verify does not accept, and refuses
    /// in `verdict` those whose comparison does not say `equal`. Of the others, a name of
    /// those in `finds` finds another entity: what the digest says of them is noted too. Of those that
    /// verify cannot decide it accepts there the ones that are [`Covered`].
    /// The level at which verify accepts a reader is not asked: a strict
    /// answer is compared too. A pass that edits the image of an earlier one is not
    /// asked about: the last gate compares the flat image with the original
    /// source.
    #[allow(clippy::too_many_lines, reason = "one image, from its files to its refusals")]
    pub fn compare(
        &self,
        images: &mut Images,
        basis: &Basis<'_>,
        (id, overlay, movers): (Digest, &Overlay, &BTreeSet<Digest>),
        inputs: &BTreeMap<Digest, BTreeSet<Vec<u8>>>,
        round: u64,
        (checked, [refused, finds], verdict): (
            &MigrationReport,
            [&BTreeSet<Digest>; 2],
            &mut Verdict,
        ),
    ) -> Result<()> {
        // Only for its cost: a doubt here could hold units back, not publish more.
        if basis.pass.is_some_and(|p| p.bank.is_some()) {
            return Ok(());
        }
        let stored = |e| commands::store_failure(basis.store.root(), &e);
        let edited = || overlay.files.iter().filter(|f| f.pre != f.post);
        let changed: BTreeSet<PathBuf> = edited().map(|f| path(&f.path)).collect();
        let readers = basis
            .selected
            .iter()
            .map(|observer| Opened { observer, inputs: inputs.get(&observer.id) });
        let (readers, against): (Vec<Opened<'_>>, Vec<_>) =
            readers.partition(|r| !refused.contains(&r.observer.id));
        let near = |reader: &Observer, files: &BTreeSet<PathBuf>| self.near(reader, files);
        let (store, plan) = (basis.store, basis.plan_id);
        let mut digests = self.read_digests(basis, round, refused, verdict);
        let how = (self.digests.digest, self.hold);
        let texts = spelled_texts(
            self.digests.digest,
            &digests.of,
            (readers.iter().chain(&against), &changed),
        );
        let settled = settle_by_digest(how, &mut digests.of, (&readers, &changed), verdict);
        let mut over = over_records(how, &mut digests.of, (&against, &changed));
        // WP-1128: each of these goes on as any reader that verify accepts.
        let finds = |r: &&Opened<'_>| {
            let id = &r.observer.id;
            finds.contains(id) && settled.accepted.contains(id)
        };
        let finds: Vec<_> = readers.iter().filter(finds).collect();
        let said = finds.iter().map(|r| r.observer.id);
        let mut said = said.filter_map(|id| Some((id, digests.of.get(&id)?.clone()))).collect();
        let said = over_records(how, &mut said, (finds, &changed)).into_iter();
        over.extend(said.map(|(id, over)| (id, Over { by_records: false, ..over })));
        let to_compile: Vec<_> = readers
            .iter()
            .filter(|r| self.digests.asks_compiler(settled.accepted.contains(&r.observer.id)))
            .chain(against.iter().filter(|r| {
                over.get(&r.observer.id).is_some_and(|over| over.asks_compiler(self.digests))
            }))
            .map(Opened::for_compiler)
            .collect();
        // Only a compiler reads the texts of the image (WP-1050).
        let mut image = BTreeMap::new();
        for file in edited().filter(|_| !to_compile.is_empty()) {
            let bytes = basis.store.read_blob(&file.post.content).map_err(stored)?;
            let bytes = bytes.ok_or_else(|| {
                Failure::Input(format!("the image of {} is missing", path(&file.path).display()))
            })?;
            image.insert(path(&file.path), bytes);
        }
        let asked: BTreeSet<Digest> = to_compile.iter().map(|r| r.observer.id).collect();
        // The walk of the source that verify compared the image with.
        let of_source = basis.pass.map_or(FIRST_JUDGE_ROUND, |_| super::pre_lane(basis.round));
        let proposed = Mutex::new(BTreeMap::new());
        let symbols = |observer: &Observer| {
            let (image, _) = shard(store, (&plan, Phase::Verify, round), observer)?;
            let (source, id) = shard(store, (&plan, Phase::Map, of_source), observer)?;
            crate::symbols::sides(store, (&source, id), &image).map(|sides| (sides, source))
        };
        let known = |observer: &Observer| {
            let (sides, source) = symbols(observer)?;
            let count = |name: &str| source.counters.iter().find(|c| c.name == name);
            let rows = [NOT_ASKED, UNLISTED].map(|name| count(name).map_or(0, |c| c.value));
            proposed.lock().unwrap_or_else(PoisonError::into_inner).insert(observer.id, rows);
            sides.ok_or_else(|| {
                "the front end's symbols of the source and of the image are not there".to_owned()
            })
        };
        let (mut answers, by_order) = self
            .judge
            .compare(&to_compile, &image, &near, &known)
            .map_err(|e| Failure::Input(format!("migrate run: the image for the compiler: {e}")))?;
        if process::shutting_down() {
            return Err(Failure::Interrupted);
        }
        // They are no answers of the image until something accepts the reader.
        for (reader, over) in &mut over {
            over.answer =
                if over.by_records { answers.remove(reader) } else { answers.get(reader).cloned() };
            // Of a reader that it refuses verify lists no undecided row, and it does not
            // write that nothing found differs. What was found is in the equal digest.
            let rows = (&OpenRows::default(), self.hold);
            let unconfirmed = || not_confirmed(*reader, over.answer.as_ref(), rows, |_| None);
            over.unconfirmed = self.digests.cross_check.then(unconfirmed).flatten();
            // Neither a line nor the rule about spelled texts accepts a reader that the
            // cross-check does not confirm.
            if over.unconfirmed.is_none() {
                let left = Some(Left::Refused);
                over.texts = by_texts(&over.digest, how, left, over.answer.as_ref());
            }
        }
        verdict.over = over;
        images.forget(id, basis.selected.iter().map(|o| o.id));
        let said = images.said.entry(id).or_default();
        let over = said.over_records.take().unwrap_or_default();
        said.over_records = (self.digests.digest != DigestUse::Off).then_some(over);
        // An image that is asked about again is asked about as a whole.
        said.by_order = by_order;
        said.proposed.extend(proposed.into_inner().unwrap_or_else(PoisonError::into_inner));
        said.digests = (self.digests.digest != DigestUse::Off).then_some(digests.table);
        said.decides = digest_judges(self.digests.digest).then(|| {
            let main = |id: &Digest| {
                let of = basis.selected.iter().find(|o| o.id == *id);
                of.map_or_else(|| id.to_string(), main_of)
            };
            let named = |of: &BTreeSet<Digest>| {
                let words = |id: &Digest| digests.of.get(id).map(Digested::words);
                of.iter().map(|id| (*id, (main(id), words(id).unwrap_or_default()))).collect()
            };
            Decides::new(named(&settled.over_records), named(&settled.not_known))
        });
        said.texts.extend(texts);
        if self.digests.digest != DigestUse::Off {
            let of = |id: &Digest| Some((*id, rows::unplaced(verdict.undecided.get(id)?)));
            let unplaced = readers.iter().filter_map(|r| of(&r.observer.id));
            said.unplaced.extend(unplaced.filter(|(_, rows)| !rows.is_empty()));
        }
        let mut digests = digests.of;
        let marked = |reader: &&Opened<'_>| {
            let id = &reader.observer.id;
            verdict.undecided.contains_key(id) && !settled.accepted.contains(id)
        };
        let marked: Vec<Digest> = readers.iter().filter(marked).map(|r| r.observer.id).collect();
        let found = |id| found_in(store, (&plan, round), &readers, id);
        let only = self.digests.digest == DigestUse::Only;
        let not_asked = |id| {
            if settled.refused.contains(&id) {
                return Some(digests.get(&id)?.words());
            }
            match answers.get(&id) {
                None => settled.barred.get(&id).cloned(),
                // With `only` a compiler checks what was accepted, and accepts nothing.
                Some(Answer::Same(_) | Answer::NotCompiled { .. })
                    if only && settled.unread.contains(&id) =>
                {
                    Some("the front end reads no file that the image changes".to_owned())
                }
                Some(_) => None,
            }
        };
        let marking = (marked, self.hold);
        settle_undecided(marking, found, not_asked, &answers, said, verdict);
        let to_confirm = settled.accepted.iter().filter(|_| self.digests.cross_check);
        let unconfirmed: BTreeMap<Digest, String> = to_confirm
            .filter_map(|id| {
                let rows = (verdict.undecided.get(id)?, self.hold);
                Some((*id, not_confirmed(*id, answers.get(id), rows, found)?))
            })
            .collect();
        let none = (BTreeSet::new(), Nameless::new());
        let not_asked = settled.refused.iter().chain(settled.barred.keys());
        let not_asked = not_asked.chain(unconfirmed.keys());
        let not_asked = not_asked.filter(|observer| !answers.contains_key(observer));
        let not_asked = not_asked.map(|observer| (observer, None));
        let each = answers.iter().map(|(observer, answer)| (observer, Some(answer)));
        for (observer, answer) in each.chain(not_asked) {
            let undecided = said.undecided.contains_key(observer);
            let open = said.undecided.get(observer).and_then(|u| u.open.as_ref());
            // What the digest refuses stays refused for that, whatever a cross-check says.
            let by_digest = settled.refused.contains(observer);
            let answer = answer.filter(|_| !by_digest);
            let unread = settled.unread.contains(observer);
            let checked_digest = settled.accepted.contains(observer)
                || self.digests.cross_check && unread && !undecided;
            let mut digest = digests.remove(observer);
            let rows = said.undecided.get(observer).map(|u| &u.rows);
            // Nor does either accept this one then.
            let confirmed = !self.digests.cross_check
                || rows.is_none_or(|rows| {
                    let answer = answers.get(observer);
                    not_confirmed(*observer, answer, (rows, self.hold), found).is_none()
                });
            // The digest of a reader that reads no changed file is not asked.
            let texts = digest
                .as_ref()
                .filter(|_| !unread && confirmed)
                .map(|digest| by_texts(digest, how, rows.map(Left::Rows), answers.get(observer)));
            let texts = texts.unwrap_or_default();
            let mut words = digest.as_ref().map(Digested::words).unwrap_or_default();
            let over_records = settled.over_records.contains(observer);
            if over_records {
                words.push_str(RECORDS_ACCEPT);
            }
            let of_check = if let Some(Answer::Refused {
                why,
                first,
                movers,
                nameless,
                differs,
                rejected,
                failed,
                ..
            }) = answer
            {
                let kind = DigestKind::of_check(*differs, *failed);
                Some((kind, (why, first, rejected), (movers, nameless)))
            } else {
                let why = unconfirmed.get(observer);
                why.map(|why| (DigestKind::Unanswered, (why, &None, &None), (&none.0, &none.1)))
            };
            let of_check = of_check.filter(|_| checked_digest);
            let disagrees;
            let list = match answer {
                Some(Answer::Refused { symbols, .. }) => symbols.clone(),
                _ => SymbolList::default(),
            };
            let ((why, first, rejected), (keys, nameless), differs) = match (of_check, answer, open)
            {
                (Some((kind, (why, first, rejected), named)), ..) => {
                    let ground = if unread {
                        // Nobody asked for the digest of such a reader.
                        digest = Some(Digested::unknown(""));
                        "the front end reads no file that the image changes"
                    } else {
                        "the outcome digest is equal"
                    };
                    disagrees = kind.check_words(ground, why);
                    digest.as_mut().expect("the reader has one").kind = Some(kind);
                    ((&disagrees, first, rejected), named, true)
                }
                (_, None, Some(why)) if !by_digest => {
                    ((why, &None, &None), (&none.0, &none.1), false)
                }
                (_, None, _) => ((&words, &None, &None), (&none.0, &none.1), true),
                (
                    _,
                    Some(Answer::Refused {
                        why, first, movers, nameless, differs, rejected, ..
                    }),
                    _,
                ) => ((why, first, rejected), (movers, nameless), *differs),
                (_, _, Some(why)) => ((why, &None, &None), (&none.0, &none.1), false),
                _ => continue,
            };
            if by_digest || checked_digest {
                said.against.insert(*observer);
            }
            let (why, first, rejected) = (why.clone(), first.clone(), rejected.clone());
            let of = Refusal {
                why,
                first,
                symbols: list,
                digest,
                rejected,
                texts,
                over_records,
                ..Refusal::default()
            };
            // No option publishes a reader of which two judges say different things.
            if self.released.contains(observer) && !undecided && !checked_digest {
                said.released.insert(*observer);
                // Nobody asks about it later, and its cell of the table is the same.
                let texts = waive::Refused { judged: true, texts: of.texts, ..Default::default() };
                let class = waive::class_of(*observer, &texts, true, self.name_text.as_ref());
                if let (Some(decides), Some(class)) = (&mut said.decides, class) {
                    decides.by_text(*observer, class);
                }
                continue;
            }
            let reader = basis.selected.iter().find(|o| o.id == *observer);
            let main = reader.map(|o| &o.main.path);
            // Without them the refusal names less, and more stays.
            let owners = reader.and_then(|reader| symbols(reader).ok()?.0);
            let owners = owners.map(|sides| sides.owners).unwrap_or_default();
            let movers = self.entities.refused(*observer, (keys, nameless), movers, &owners);
            let nameless = nameless.keys().cloned().collect();
            // That asks the compiler, so not of a reader that it is not asked about.
            let unlisted = answer.map(|_| self.unlisted(*observer, &to_compile, &changed));
            let unlisted = unlisted.unwrap_or_default();
            let level = checked.observers.iter().find(|o| o.observer == *observer);
            let verify = level.map_or("", |o| o.tier.name());
            let open = undecided && !differs && movers.is_empty();
            let refusal = Refusal { movers, nameless, unlisted, verify, undecided, open, ..of };
            doubt(&mut images.doubts, *observer, &refusal);
            verdict.unaccepted.insert(*observer);
            // Verify's list has it already where verify does not accept it.
            if !undecided {
                let main = main.map_or(&[][..], |m| m.as_slice());
                verdict.held_back_by.add(*observer, main, &refusal);
            }
            verdict.emitted.insert(*observer, refusal);
        }
        let compared =
            |id| asked.contains(id) && !matches!(answers.get(id), Some(Answer::NotCompiled { .. }));
        let of_records = settled.unread.iter().filter(|id| !said.undecided.contains_key(id));
        let on_reading = settled.accepted.iter().chain(of_records).filter(|id| !compared(id));
        let on_reading = on_reading.filter(|id| !said.against.contains(id));
        let on_reading: Vec<_> = on_reading.copied().collect();
        said.reading_only.extend(on_reading);
        said.barred.extend(settled.barred.into_keys());
        said.by_digest.extend(settled.accepted);
        said.outside = images.outside.held(&changed);
        let asked = readers.iter().map(|r| r.observer.id);
        images.add(id, basis.selection.len(), asked, answers);
        Ok(())
    }

    /// The outcome digests in the verify pass `round`, and the table of them.
    fn read_digests(
        &self,
        basis: &Basis<'_>,
        round: u64,
        refused: &BTreeSet<Digest>,
        verdict: &Verdict,
    ) -> Digests {
        let mut out = Digests::default();
        if self.digests.digest == DigestUse::Off {
            return out;
        }
        for observer in basis.selected {
            let id = observer.id;
            let records = if refused.contains(&id) {
                Records::Refused
            } else if verdict.undecided.contains_key(&id) {
                Records::Undecided
            } else {
                Records::Accepted
            };
            let shard = shard(basis.store, (&basis.plan_id, Phase::Verify, round), observer);
            let tells_places = shard.as_ref().is_ok_and(|(shard, _)| {
                shard.counters.iter().any(|c| c.name == LITERAL_TABLE_COUNTER && c.value == 1)
            });
            let said = match shard {
                Ok((shard, _)) => {
                    out.table.count_dropped(&shard.counters);
                    shard.outcome_digest.ok_or("its verify result has no digest")
                }
                Err(_) => Err("this pass has no verify result of it"),
            };
            out.table.add(observer, records, said.as_ref().map_err(|why| *why));
            out.add(id, said, tells_places);
        }
        out
    }

    /// The time that the comparison and the questions took in the run.
    pub fn spent(&self) -> Value {
        let spent = self.judge.spent();
        let compilers = spent.compilers.map_or(Value::Null, |t| Value::Float(t.as_secs_f64()));
        json_obj(vec![
            ("compiler_cpu_seconds", compilers),
            ("seconds", Value::Float(spent.elapsed.as_secs_f64())),
        ])
    }

    /// The changed files that only the compiler of `reader` reads.
    fn unlisted(
        &self,
        reader: Digest,
        readers: &[Reader<'_>],
        changed: &BTreeSet<PathBuf>,
    ) -> BTreeSet<Vec<u8>> {
        let Some(reader) = readers.iter().find(|r| r.observer.id == reader) else {
            return BTreeSet::new();
        };
        let read = self.judge.reads(reader.observer).ok().flatten();
        let listed = |f: &PathBuf| reader.inputs.as_ref().is_some_and(|files| files.contains(f));
        let files = read.iter().flat_map(|read| read.iter());
        let files = files.filter(|f| changed.contains(*f) && !listed(f));
        files.map(|f| f.as_os_str().as_bytes().to_vec()).collect()
    }

    /// The directories a command that reads `files` may reach by a relative
    /// path from a file the image changes, or from its own.
    fn near(&self, observer: &Observer, files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
        let o = &self.ownership;
        let listed: Vec<PathBuf> = o.owned.iter().chain(&o.readonly).map(|p| path(p)).collect();
        let own = files.iter().filter(|f| listed.iter().any(|l| f.starts_with(l)));
        let mut dirs: BTreeSet<_> = own.filter_map(|f| f.parent().map(Path::to_owned)).collect();
        dirs.extend(path(&observer.main.path).parent().map(Path::to_owned));
        dirs.extend(real_path(&path(&observer.command.directory)).ok());
        dirs
    }
}

/// The readers that the outcome digest settles before any compiler.
#[derive(Debug, Default)]
struct Settled {
    accepted: BTreeSet<Digest>,
    refused: BTreeSet<Digest>,
    /// Those of `refused` that verify's records accept, where the digest judges: the
    /// digest is against them.
    over_records: BTreeSet<Digest>,
    /// The same of a digest that is unknown.
    not_known: BTreeSet<Digest>,
    /// With `only`, those that verify cannot decide and whose digest is equal, and
    /// why it does not accept them.
    barred: BTreeMap<Digest, String>,
    /// Those of which the front end reads no changed file. The digest is not asked.
    unread: BTreeSet<Digest>,
}

/// Which of `readers` the digest settles. It accepts in `verdict` those of
/// them that verify cannot decide. A reader of which the front end reads no file
/// of `changed` goes on as without it. Its compiler can read one all the same.
fn settle_by_digest(
    (uses, hold): (DigestUse, bool),
    digests: &mut BTreeMap<Digest, Digested>,
    (readers, changed): (&[Opened<'_>], &BTreeSet<PathBuf>),
    verdict: &mut Verdict,
) -> Settled {
    let mut out = Settled::default();
    if uses == DigestUse::Off {
        return out;
    }
    for reader in readers {
        let id = reader.observer.id;
        if reads_nothing(reader, changed) {
            out.unread.insert(id);
            continue;
        }
        let Some(said) = digests.get_mut(&id) else { continue };
        let undecided = verdict.undecided.get(&id);
        let of_records = undecided.is_none();
        let accepted = if let Some(rows) = undecided {
            let covered = Covered::by_digest(id, said, Left::Rows(rows), hold);
            covered.map(|covered| verdict.accept(&covered))
        } else {
            said.against().map_or(Ok(()), |_| Err(None))
        };
        match accepted {
            Ok(()) => {
                out.accepted.insert(id);
            }
            Err(_) if uses != DigestUse::Only => {}
            Err(Some(bar)) => {
                out.barred.insert(id, bar);
            }
            Err(None) => {
                said.kind = said.against();
                out.refused.insert(id);
                if of_records && digest_judges(uses) {
                    let unknown = said.unit == UnitVerdict::Unknown;
                    let of = if unknown { &mut out.not_known } else { &mut out.over_records };
                    of.insert(id);
                }
            }
        }
    }
    out
}

/// A reader, with the files that the front end opened for it in the image.
struct Opened<'a> {
    observer: &'a Observer,
    /// `None` if it does not say.
    inputs: Option<&'a BTreeSet<Vec<u8>>>,
}

impl<'a> Opened<'a> {
    fn for_compiler(&self) -> Reader<'a> {
        let inputs = self.inputs.map(|files| files.iter().map(|f| path(f)).collect());
        Reader { observer: self.observer, inputs }
    }
}

/// Whether the front end reads no file of `changed` for `reader`. Its digest then
/// says nothing of the image.
fn reads_nothing(reader: &Opened<'_>, changed: &BTreeSet<PathBuf>) -> bool {
    let unread = |files: &BTreeSet<Vec<u8>>| {
        !changed.iter().any(|f| files.contains(f.as_os_str().as_bytes()))
    };
    reader.inputs.is_some_and(unread)
}

/// The rows of those of `readers` in which a spelled text changes and nothing but texts
/// (WP-982).
fn spelled_texts<'a>(
    uses: DigestUse,
    digests: &BTreeMap<Digest, Digested>,
    (readers, changed): (impl Iterator<Item = &'a Opened<'a>>, &BTreeSet<PathBuf>),
) -> Vec<(Digest, TextRows)> {
    if uses == DigestUse::Off {
        return Vec::new();
    }
    let of = |reader: &Opened<'_>| {
        let texts = &digests.get(&reader.observer.id)?.texts;
        let spelled = texts.iter().any(|row| TextClass::Spelled.is_in(row));
        (spelled && !reads_nothing(reader, changed)).then(|| (reader.observer.id, texts.clone()))
    };
    readers.filter_map(of).collect()
}

/// What the digest says of `readers`, which verify refuses (WP-979): it is asked as
/// it is of one that verify cannot decide.
fn over_records<'a>(
    (uses, hold): (DigestUse, bool),
    digests: &mut BTreeMap<Digest, Digested>,
    (readers, changed): (impl IntoIterator<Item = &'a Opened<'a>>, &BTreeSet<PathBuf>),
) -> BTreeMap<Digest, Over> {
    if uses == DigestUse::Off {
        return BTreeMap::new();
    }
    let ask = |reader: &Opened<'_>| {
        let id = reader.observer.id;
        let mut digest = digests.remove(&id)?;
        let unread = reads_nothing(reader, changed);
        if unread {
            digest.texts = TextRows::default();
        }
        let said = Covered::by_digest(id, &digest, Left::Refused, hold);
        let said = said.and_then(|covered| {
            let why = || Some("the front end reads no file that the image changes".to_owned());
            if unread { Err(why()) } else { Ok(covered) }
        });
        let texts = TextRows::default();
        Some((id, Over { digest, said, answer: None, unconfirmed: None, texts, by_records: true }))
    };
    readers.into_iter().filter_map(ask).collect()
}

impl Images {
    /// A run of `readers` readers asked about those of `asked`, perhaps
    /// again about one that verify did not accept at first.
    pub fn add(
        &mut self,
        image: Digest,
        readers: usize,
        asked: impl IntoIterator<Item = Digest>,
        answers: BTreeMap<Digest, Answer>,
    ) {
        self.last = Some(image);
        let said = self.said.entry(image).or_default();
        said.readers = readers;
        said.asked.extend(asked);
        said.answers.extend(answers);
    }

    /// Notes the image that a search of the judged control ended on. The last
    /// one that was judged can be a trial that it went back from.
    pub fn ends_on(&mut self, image: Digest) {
        self.end = Some(image);
    }

    /// By what each of `readers` readers of `image` is accepted, or of the image
    /// that the search ended on if the run publishes none.
    pub fn decided(&self, image: Option<Digest>, readers: usize) -> Decided {
        let said = image.or(self.end).and_then(|image| self.said.get(&image));
        said.map_or(Decided { nobody: readers, ..Decided::default() }, |s| s.decided(readers))
    }

    /// The image of a run with `--records-only`: nothing is compared, and
    /// what verify accepts is accepted. `verdict` stays as verify left it.
    pub fn by_records(&mut self, image: Digest, readers: &[Observer], verdict: &Verdict) {
        self.last = Some(image);
        let accepted = readers.iter().filter(|o| !verdict.unaccepted.contains(&o.id));
        let undecided = verdict.undecided.iter().map(|(&reader, rows)| {
            let open = Some("the comparison of what is emitted is off".to_owned());
            let (rows, causes) = (rows.clone(), BTreeMap::new());
            (reader, Undecided { rows, causes, covers: None, open })
        });
        let said = Said {
            readers: readers.len(),
            asked: accepted.map(|o| o.id).collect(),
            undecided: undecided.collect(),
            ..Said::default()
        };
        self.said.insert(image, said);
    }

    /// Notes the readers of `image` in which `report` leaves a row undecided.
    /// Verify can accept such a reader too (`verify.md` §7.4). One that no edit
    /// reaches is not of them.
    pub fn note_undecided_rows(&mut self, image: Digest, report: &slip_verify::run::Report) {
        let Some(said) = self.said.get_mut(&image) else { return };
        said.with_undecided_rows = report.migration_with_undecided_rows();
    }

    /// Drops what was said of `readers`, which are judged anew: an answer that
    /// a later comparison does not give again is not to stand for it.
    fn forget(&mut self, image: Digest, readers: impl IntoIterator<Item = Digest>) {
        let said = self.said.entry(image).or_default();
        for reader in readers {
            said.asked.remove(&reader);
            said.answers.remove(&reader);
            said.released.remove(&reader);
            said.undecided.remove(&reader);
            said.by_digest.remove(&reader);
            said.against.remove(&reader);
            said.barred.remove(&reader);
            said.reading_only.remove(&reader);
            said.texts.remove(&reader);
            said.unplaced.remove(&reader);
            said.for_texts.remove(&reader);
            if let Some(over) = &mut said.over_records {
                over.accepted.remove(&reader);
                over.for_texts.remove(&reader);
                over.refused.remove(&reader);
            }
        }
    }

    /// Notes what came of the digest for the readers of `image` that verify refuses:
    /// those of `over` that it accepts, with what their compiler says, are asked
    /// about now. A run that asks no digest over the records notes nothing.
    pub fn overrule(
        &mut self,
        image: Digest,
        over: Overruled,
        verdict: &mut BTreeMap<Digest, Over>,
    ) {
        let said = self.said.get_mut(&image).filter(|said| said.over_records.is_some());
        let Some(said) = said else { return };
        for reader in over.accepted.keys() {
            // Of one that verify cannot decide the comparison was asked before (WP-990).
            if let Some(over) = verdict.get_mut(reader) {
                said.ask_over(*reader, over.answer.take());
            }
        }
        said.over_records = Some(over);
    }

    /// The readers of `image` that verify cannot decide, each with whether
    /// this comparison accepts it.
    pub fn undecided(&self, image: Digest) -> impl Iterator<Item = (Digest, bool)> {
        let said = self.said.get(&image).into_iter();
        said.flat_map(|said| said.undecided.iter().map(|(id, u)| (*id, u.open.is_none())))
    }

    /// Notes that `readers` of `image` are accepted for the changed texts in their
    /// digests (WP-963, WP-982). No compiler was asked about some of them.
    /// [`Images::overrule`] has noted those that verify refuses before (WP-990).
    pub fn note_texts(&mut self, image: Digest, readers: impl Iterator<Item = Digest>) {
        let Some(said) = self.said.get_mut(&image) else { return };
        let asked = |id: &Digest| {
            matches!(said.answers.get(id), Some(Answer::Same(_) | Answer::Refused { .. }))
        };
        let (asked, alone): (Vec<_>, Vec<_>) = readers.partition(asked);
        said.reading_only.extend(&alone);
        said.for_texts.extend(asked.into_iter().chain(alone));
    }

    /// Whether the digest judged the readers of `image` ([`digest_judges`]).
    pub fn digest_judges(&self, image: Digest) -> bool {
        self.said.get(&image).is_some_and(|said| said.decides.is_some())
    }

    /// Notes the readers of `image` that are accepted for the texts in their digests,
    /// whoever else holds the image back, and of which class these are (WP-984). It is for
    /// the report.
    pub fn note_in_core(
        &mut self,
        image: Digest,
        readers: impl IntoIterator<Item = (Digest, TextClass)>,
    ) {
        let decides = self.said.get_mut(&image).and_then(|said| said.decides.as_mut());
        let Some(decides) = decides else { return };
        for (reader, class) in readers {
            decides.by_text(reader, class);
        }
    }

    /// Whether the comparison was asked about every reader of `image`.
    pub fn compared(&self, image: Digest) -> bool {
        self.said.get(&image).is_some_and(|said| said.asked.len() == said.readers)
    }

    fn held(&self, image: Option<Digest>) -> &[Held] {
        image.and_then(|image| self.said.get(&image)).map_or(&[], |said| &said.outside)
    }

    /// Whether no command that the front end does not take holds `image`.
    pub fn outside_passes(&self, image: Digest) -> bool {
        self.outside.passes(self.held(Some(image)))
    }

    /// Whether `reader` was compiled for `image` and the comparison says
    /// `equal`, or its outcome digest does. A command that was not compiled, or a
    /// reader that was not asked about, is no `equal`, nor is one that the digest or
    /// its cross-check refuses.
    pub fn same(&self, image: Digest, reader: Digest) -> bool {
        let Some(said) = self.said.get(&image) else { return false };
        !said.against.contains(&reader)
            && (said.by_digest.contains(&reader)
                || matches!(said.answers.get(&reader), Some(Answer::Same(_))))
    }

    /// The outcome digests of the readers of `image`, or of the one that the
    /// search ended on, which have the main files that `observers` say: the fields of
    /// the summary, and lines of the output. Both are empty if the run asks for none.
    pub fn digests(
        &self,
        image: Option<Digest>,
        observers: &[Observer],
    ) -> (Vec<(&'static str, Value)>, Vec<String>) {
        let said = image.or(self.end).and_then(|image| self.said.get(&image));
        let table = said.and_then(|said| Some((said, said.digests.as_ref()?)));
        let Some((said, table)) = table else { return Default::default() };
        let mut fields = vec![(READING_ONLY, json_u64(said.reading_only.len() as u64))];
        fields.extend(table.json());
        let mut lines = table.lines();
        let main = |id| observers.iter().find(|o| o.id == id).map_or_else(String::new, main_of);
        let unplaced = rows::Unplaced::of(said.released_unplaced(), main);
        fields.push((rows::BY_DIGEST, unplaced.json()));
        lines.extend(unplaced.lines());
        if let Some(over) = &said.over_records {
            fields.extend(over.json());
            lines.extend(over.lines());
        }
        if let Some(decides) = &said.decides {
            fields.extend(decides.json(said.equal()));
            lines.extend(decides.lines());
        }
        (fields, lines)
    }

    /// The image that [`Self::digests`] is about, if a reader of it can be accepted by the
    /// rule about spelled texts (WP-982): the digest is asked, in a closed world.
    pub fn asks_texts(&self, image: Option<Digest>) -> Option<Digest> {
        let image = image.or(self.end)?;
        self.said.get(&image)?.over_records.as_ref().map(|_| image)
    }

    /// The readers of `image` in which a spelled text changes and that are accepted without
    /// the rule about these: by verify or a comparison, or by a line about their items
    /// (`by_item`). Each with its main file and its rows. `by_texts` are accepted for them.
    pub fn told_texts(
        &self,
        image: Digest,
        observers: &[Observer],
        accepted: Option<&waive::Accepted>,
    ) -> Vec<(String, TextRows)> {
        let Some(said) = self.said.get(&image).filter(|said| !said.texts.is_empty()) else {
            return Vec::new();
        };
        let mut own: BTreeSet<Digest> = said.accepted_readers().copied().collect();
        own.retain(|id| !said.released.contains(id));
        if let Some(accepted) = accepted {
            own.extend(accepted.readers());
            let by_texts: BTreeSet<_> = accepted.by_texts().collect();
            own.retain(|id| !by_texts.contains(id));
        }
        let of = |o: &Observer| {
            let texts = said.texts.get(&o.id).filter(|_| own.contains(&o.id))?;
            Some((main_of(o), texts.clone()))
        };
        observers.iter().filter_map(of).collect()
    }

    /// How many readers of `image` the digest accepts over verify's records.
    pub fn overruled(&self, image: Option<Digest>) -> usize {
        image.and_then(|image| self.said.get(&image)).map_or(0, Said::overruled)
    }

    /// The same image: what the first line of the output says of the readers that
    /// were accepted and about which no compiler was asked, if there are any, and
    /// where the digest judges, who decided.
    pub fn reading_only(&self, image: Option<Digest>) -> String {
        let said = image.or(self.end).and_then(|image| self.said.get(&image));
        let alone = match said.map_or(0, |said| said.reading_only.len()) {
            0 => String::new(),
            n => format!(
                "; {n} reader(s) accepted on the front end's reading alone; the command's \
                 compiler was not asked"
            ),
        };
        let decides = said.and_then(|said| Some(said.decides.as_ref()?.line(said.equal())));
        alone + &decides.unwrap_or_default()
    }

    /// The outcome judge that found `reader` equal in `image`: the one question
    /// that a `waive` line asks (`spec/landed/migrate/WP-952.md`). The compiler of the
    /// reader's own command compiled a file that the image changes, and nothing it
    /// emits differs. Another compiler, or a changed text, is no such answer.
    pub fn found_equal(&self, image: Digest, reader: Digest) -> Option<&'static str> {
        match self.said.get(&image)?.answers.get(&reader)? {
            Answer::Same(same) => {
                let own = by_own(same) && same.texts.is_empty();
                own.then_some("the compiled comparison")
            }
            _ => None,
        }
    }

    /// Notes the movers that stay because of `reader`: those that the
    /// difference names, or all that stay while it is not confirmed.
    pub fn hold(&mut self, reader: Digest, named: bool, movers: impl IntoIterator<Item = Digest>) {
        if let Some(doubt) = self.doubts.get_mut(&reader) {
            doubt.narrow += u64::from(named);
            if named { &mut doubt.named } else { &mut doubt.held }.extend(movers);
        }
    }

    /// The readers that were refused in the image the run ends with, or for
    /// which something stays, in the order of their main files. `published`:
    /// the run publishes that image. A run that ends without one ends with the
    /// last image that was judged.
    fn doubtful<'a>(
        &'a self,
        image: Option<Digest>,
        published: bool,
        observers: &'a [Observer],
    ) -> impl Iterator<Item = (&'a Observer, &'a Doubt, &'static str)> {
        let said = image.or(self.last).and_then(|image| self.said.get(&image));
        // One that is accepted for its texts in the image of the list holds nothing back
        // (`spec/landed/migrate/WP-1146.md` §2).
        let ends_on = image.or(self.end).and_then(|image| self.said.get(&image));
        let for_texts = |id| ends_on.is_some_and(|said| said.for_texts.contains(id));
        let mut readers: Vec<_> = observers
            .iter()
            .filter_map(|observer| {
                let doubt = self.doubts.get(&observer.id)?;
                let now = match said.map(|s| (s.asked.contains(&observer.id), s)) {
                    None | Some((false, _)) => "not compared",
                    Some((_, said)) if said.against.contains(&observer.id) => {
                        let released = said.released.contains(&observer.id);
                        if released { "not confirmed" } else { "refused" }
                    }
                    Some((_, said)) => match said.answers.get(&observer.id) {
                        None if said.barred.contains(&observer.id) => "undecided",
                        None => "unchanged",
                        Some(Answer::Same(_) | Answer::NotCompiled { .. })
                            if said
                                .undecided
                                .get(&observer.id)
                                .is_some_and(|u| u.open.is_some()) =>
                        {
                            "undecided"
                        }
                        Some(Answer::Same(_)) => "equal",
                        Some(Answer::NotCompiled { .. }) => "not compiled",
                        Some(Answer::Refused { .. }) if said.released.contains(&observer.id) => {
                            "not confirmed"
                        }
                        Some(Answer::Refused { .. }) => "refused",
                    },
                };
                let stays = !doubt.named.is_empty() || !doubt.held.is_empty();
                let refused = matches!(now, "refused" | "undecided") && !for_texts(&observer.id);
                (stays || !published && refused).then_some((observer, doubt, now))
            })
            .collect();
        readers.sort_by(|a, b| a.0.main.path.cmp(&b.0.main.path));
        readers.into_iter()
    }

    /// The readers that are not confirmed, or were not at first: what stays
    /// for each, what the comparison says in the end, and what releases it.
    pub fn unconfirmed(
        &self,
        image: Option<Digest>,
        published: bool,
        observers: &[Observer],
    ) -> (Value, Vec<String>) {
        let (mut rows, mut lines) = (Vec::new(), Vec::new());
        for (observer, doubt, now) in self.doubtful(image, published, observers) {
            let name = reader_name(observer, observers, &self.outside);
            let option = format!("--publish-unconfirmed={name}");
            let checked = doubt.refusal.of_check();
            let option = (!doubt.refusal.undecided && !checked).then_some(option);
            let ground =
                if checked { "the cross-check refuses it" } else { "verify cannot decide it" };
            let (named, held) = (doubt.named.len(), doubt.held.len());
            rows.push(json_obj(vec![
                ("observer", Value::Str(observer.id.to_string())),
                ("main", Value::Str(main_of(observer))),
                ("verify", Value::Str(doubt.refusal.verify.into())),
                ("reason", Value::Str(doubt.refusal.why.clone())),
                ("first", doubt.refusal.first.clone().map_or(Value::Null, Value::Str)),
                ("named_movers", json_u64(named as u64)),
                ("held_movers", json_u64(held as u64)),
                ("narrow_steps", json_u64(doubt.narrow)),
                ("now", Value::Str(now.into())),
                ("release", option.clone().map_or(Value::Null, Value::Str)),
            ]));
            let all = named + held;
            let end = match option {
                Some(option) if now == "refused" => {
                    format!("nothing is published, {option} publishes it as it is")
                }
                None if matches!(now, "refused" | "undecided") => {
                    format!("nothing is published; {ground}, so no option does")
                }
                _ if held == 0 => {
                    format!("{named} mover(s) that the difference names stay, now {now}")
                }
                Some(option) => {
                    format!("its price: {all} mover(s) held back, {option} releases them")
                }
                None => format!(
                    "its price: {all} mover(s) held back; {ground}, so no option releases them"
                ),
            };
            let (main, why) = (main_of(observer), doubt.refusal.text());
            lines.push(format!("not confirmed {main}: {why}; {end}"));
        }
        if !published {
            let held = self.held(image.or(self.last));
            lines.extend(self.outside.refusals(held, observers));
        }
        (Value::Array(rows), lines)
    }

    /// A line for each file whose commands are published although the
    /// comparison refuses them.
    /// `compilers` are those whose commands need not say what they read.
    pub fn not_confirmed(
        &self,
        image: Digest,
        observers: &[Observer],
        compilers: &BTreeSet<Vec<u8>>,
    ) -> Vec<String> {
        let released = self.said.get(&image).map(|said| &said.released);
        let mut mains: BTreeMap<&[u8], u64> = BTreeMap::new();
        for id in released.into_iter().flatten() {
            let main = observers.iter().find(|o| o.id == *id).map(|o| o.main.path.as_slice());
            *mains.entry(main.unwrap_or_default()).or_default() += 1;
        }
        let line = |(main, n): (&[u8], u64)| {
            format!("NOT CONFIRMED: {n} commands, {}", String::from_utf8_lossy(main))
        };
        let mut lines: Vec<String> = mains.into_iter().map(line).collect();
        lines.extend(self.outside.not_confirmed(self.held(Some(image)), compilers));
        lines
    }

    /// A line for each compiler that stood in for that of a command and is not
    /// known to be the same.
    pub fn compiled_by_another(&self, image: Digest) -> Vec<String> {
        let mut commands: BTreeMap<&str, u64> = BTreeMap::new();
        for answer in self.said.get(&image).into_iter().flat_map(|s| s.answers.values()) {
            if let Answer::Same(Same { instead: Some(instead), .. }) = answer {
                *commands.entry(instead).or_default() += 1;
            }
        }
        let line = |(who, n): (&str, u64)| format!("COMPILED BY ANOTHER: {n} commands, {who}");
        commands.into_iter().map(line).collect()
    }

    /// A line for each compiler whose commands were not compiled for a
    /// published image.
    pub fn not_compiled(&self, image: Digest) -> Vec<String> {
        let mut commands: BTreeMap<&str, u64> = BTreeMap::new();
        for answer in self.said.get(&image).into_iter().flat_map(|s| s.answers.values()) {
            if let Answer::NotCompiled { compiler } = answer {
                *commands.entry(compiler).or_default() += 1;
            }
        }
        for compiler in self.outside.not_compiled(self.held(Some(image))) {
            *commands.entry(compiler).or_default() += 1;
        }
        let line = |(compiler, n): (&str, u64)| format!("NOT COMPILED: {n} commands, {compiler}");
        commands.into_iter().map(line).collect()
    }

    /// The readers of the run by what became of them in `image`. The parts add
    /// up to the first number.
    fn counts(&self, image: Digest) -> Option<[(&'static str, usize); 5]> {
        let said = self.said.get(&image)?;
        let missing = |answer: &&Answer| matches!(answer, Answer::NotCompiled { .. });
        let not_compiled = said.answers.values().filter(missing).count();
        Some([
            ("readers", said.readers),
            ("compared", said.answers.len() - not_compiled),
            ("no_changed_file", said.asked.len() - said.answers.len() - said.digest_alone()),
            ("not_accepted_by_verify", said.readers - said.asked.len()),
            ("not_compiled", not_compiled),
        ])
    }

    /// The counts for the summary, and as a line of the output: those of
    /// `image`, or if the run publishes none of the one that its search ended on
    /// (`spec/landed/migrate/WP-1146.md` §2), or of the last one without a search. An
    /// image that changes no file of any reader gets no line. `observers` are all readers.
    pub fn readers(
        &self,
        image: Option<Digest>,
        records_only: bool,
        observers: &[Observer],
    ) -> (Value, Option<String>) {
        let image = image.or(self.end).or(self.last);
        if records_only {
            return self.records(image);
        }
        let said = image.and_then(|image| Some((self.counts(image)?, self.said.get(&image)?)));
        let Some((counts, said)) = said else {
            return (Value::Null, None);
        };
        let [readers, compared, unread, unaccepted, missing] = counts.map(|(_, n)| n);
        let (more, whose) = said.whose();
        let [printed, printing] = said.printed();
        let mut line = format!(
            "compared what is emitted for {compared} of {readers} reader(s); not for {unread} that read no changed file, {unaccepted} that verify does not accept, {missing} not compiled\n{whose}"
        );
        if said.digests.is_some() {
            use std::fmt::Write as _;
            let n = said.digest_alone();
            let _ = write!(line, "\nnot compared: {n} reader(s) that the outcome digest settles");
        }
        if printed > 0 {
            use std::fmt::Write as _;
            let _ = write!(
                line,
                "\naccepted {printed} changed text(s) of printed macro arguments in {printing} reader(s): a program that reads one while it runs sees the new name; `texts` in `emitted` of the summary lists them"
            );
        }
        let fields = counts.into_iter().chain(more).map(|(name, n)| (name, json_u64(n as u64)));
        let mut fields: Vec<_> = fields.collect();
        let (by, [of_classes, unlisted]) = self.proposed(image);
        let without = json_obj(vec![
            ("readers", json_u64(by as u64)),
            ("not_asked", json_u64(of_classes)),
            ("not_listed", json_u64(unlisted)),
        ]);
        if said.digests.is_some() {
            fields.push(("settled_by_digest", json_u64(said.digest_alone() as u64)));
        }
        fields.push(("printed_texts", json_u64(printed as u64)));
        fields.push(("proposed_without_row", without));
        fields.push(("paired_by_order", self.by_order(image)));
        let unnamed = said.no_moved_name(observers);
        fields.push(("no_moved_name", json_u64(unnamed.len() as u64)));
        let mains = unnamed.into_iter().map(Value::Str).collect();
        fields.push(("no_moved_name_readers", Value::Array(mains)));
        (json_obj(fields), (unread < readers).then_some(line))
    }

    /// The pairs of symbols that the front end does not name, in `image`, and
    /// the refusals for such a symbol by each rule, in every image of the run:
    /// a reader that is refused makes names stay, and the next image has none.
    fn by_order(&self, image: Option<Digest>) -> Value {
        let said = image.and_then(|image| self.said.get(&image));
        let (pairs, in_vain) = said.map_or((0, 0), |s| (s.by_order.pairs, s.by_order.in_vain));
        let count = |rule: Rule| {
            let images = self.said.values();
            json_u64(images.filter_map(|said| said.by_order.refused.get(&rule)).sum())
        };
        let rules = Rule::ALL.map(|rule| (rule.name(), count(rule))).to_vec();
        json_obj(vec![
            ("pairs", json_u64(pairs)),
            ("refused", json_obj(rules)),
            ("named_not_in_text", json_u64(in_vain)),
        ])
    }

    /// The compared readers with a name in the rows of their source that is not
    /// of the front end's list, and the numbers of these names.
    fn proposed(&self, image: Option<Digest>) -> (usize, [u64; 2]) {
        let said = image.or(self.last).and_then(|image| self.said.get(&image));
        let rows = said.into_iter().flat_map(|said| said.proposed.values());
        let rows = rows.filter(|rows| **rows != [0, 0]);
        rows.fold((0, [0, 0]), |(by, [a, b]), [c, d]| (by + 1, [a + c, b + d]))
    }

    /// The same as a line of the output, if there is one.
    pub fn proposed_line(&self, image: Option<Digest>) -> Option<String> {
        let (by, [of_classes, unlisted]) = self.proposed(image);
        let rows = of_classes + unlisted;
        (rows > 0).then(|| {
            format!(
                "{rows} name(s) of {by} compared reader(s) are proposed without a row of the front end's list: not_asked {of_classes}, not_listed {unlisted}"
            )
        })
    }

    /// Lines for the readers of `image` that are accepted although their
    /// compiler emits nothing that is written with a moved name: their number,
    /// and each of them (WP-907).
    pub fn no_moved_name_lines(&self, image: Digest, observers: &[Observer]) -> Vec<String> {
        let said = self.said.get(&image);
        let mains = said.map_or_else(Vec::new, |said| said.no_moved_name(observers));
        if mains.is_empty() {
            return mains;
        }
        let count =
            format!("accepted by equal code that holds no moved name: {} reader(s)", mains.len());
        let each = mains.into_iter().map(|main| format!("no moved name is emitted: {main}"));
        std::iter::once(count).chain(each).collect()
    }

    /// The rows that differ in the readers of `image` that this comparison
    /// alone accepts, for the summary and as lines of the output.
    pub fn released_rows(&self, image: Digest, observers: &[Observer]) -> (Value, Vec<String>) {
        let said = self.said.get(&image).into_iter().flat_map(|said| &said.undecided);
        let accepted = said.filter(|(_, u)| u.open.is_none()).map(|(id, u)| (*id, &u.rows));
        let main = |id| observers.iter().find(|o| o.id == id).map_or_else(String::new, main_of);
        let released = rows::Released::of(accepted, main);
        (released.json(), released.lines())
    }

    /// The same for a run with `--records-only`.
    fn records(&self, image: Option<Digest>) -> (Value, Option<String>) {
        let off = "compared nothing that is emitted (--records-only)";
        let Some(said) = image.and_then(|image| self.said.get(&image)) else {
            return (Value::Null, Some(off.to_owned()));
        };
        let (more, whose) = said.whose();
        let refused = said.readers - said.asked.len();
        let counts = [("readers", said.readers), ("not_accepted_by_verify", refused)];
        let fields = counts.into_iter().chain(more).map(|(name, n)| (name, json_u64(n as u64)));
        (json_obj(fields.collect()), Some(format!("{off}\n{whose}")))
    }

    /// A line for the commands of `image`, or of the last one, that nothing
    /// compares and that the command line releases.
    pub fn not_compared(&self, image: Option<Digest>) -> Option<String> {
        self.outside.not_compared_line(self.held(image.or(self.last)))
    }

    /// The commands that the front end does not take, for the summary.
    pub fn outside_json(&self, image: Option<Digest>) -> Value {
        self.outside.json(self.held(image.or(self.last)))
    }

    /// What the comparison said of `image`, for the summary.
    pub fn json(&self, image: Digest, observers: &[Observer]) -> Value {
        let Some(Said { answers, released, undecided, .. }) = self.said.get(&image) else {
            return Value::Null;
        };
        let rows = observers.iter().filter_map(|o| Some((o, answers.get(&o.id)?)));
        let rows = rows.map(|(observer, answer)| {
            let mut fields = vec![
                ("observer", Value::Str(observer.id.to_string())),
                ("main", Value::Str(String::from_utf8_lossy(&observer.main.path).into_owned())),
            ];
            match answer {
                Answer::Same(same) => fields.extend(same_json(same)),
                Answer::NotCompiled { compiler } => {
                    fields.push(("result", Value::Str("not compiled".into())));
                    fields.push(("compiler", Value::Str(compiler.clone())));
                }
                Answer::Refused { why, first, .. } => {
                    let released = released.contains(&observer.id);
                    let result = if released { "not confirmed" } else { "refused" };
                    fields.push(("result", Value::Str(result.into())));
                    fields.push(("reason", Value::Str(why.clone())));
                    fields.push(("first", first.clone().map_or(Value::Null, Value::Str)));
                }
            }
            fields.extend(undecided.get(&observer.id).map(|u| ("undecided", undecided_json(u))));
            json_obj(fields)
        });
        let outside = self.outside.not_compared_json(self.held(Some(image)));
        Value::Array(rows.chain(outside).collect())
    }
}

/// The rows that verify could not decide, those that differ one by one, and
/// what the comparison lacks to accept their reader.
fn undecided_json(undecided: &Undecided) -> Value {
    let Undecided { rows, causes, covers, open } = undecided;
    let covers = |n: fn(&Covers) -> u64| covers.as_ref().map_or(Value::Null, |c| json_u64(n(c)));
    let causes = causes.iter().map(|(cause, n)| (cause.clone(), json_u64(*n)));
    json_obj(vec![
        ("rows", json_u64(rows.rows())),
        ("equal", json_u64(rows.equal)),
        ("differing", Value::Array(rows.differing.iter().map(rows::json).collect())),
        ("causes", Value::Object(causes.collect())),
        ("moved", covers(|c| c.moved)),
        ("image_files", covers(|c| c.image_files)),
        ("accepted", Value::Bool(open.is_none())),
        ("reason", open.clone().map_or(Value::Null, Value::Str)),
    ])
}

fn same_json(same: &Same) -> Vec<(&'static str, Value)> {
    let type_name = |(a, b): &(String, String)| {
        json_obj(vec![("before", Value::Str(a.clone())), ("after", Value::Str(b.clone()))])
    };
    let type_names = same.type_names.iter().map(type_name).collect();
    let texts = same.texts.iter().map(|text| {
        let argument = |(file, lines): (&PathBuf, &BTreeSet<u64>)| {
            let file = Value::Str(file.display().to_string());
            let lines = lines.iter().map(|line| json_u64(*line)).collect();
            json_obj(vec![("file", file), ("lines", Value::Array(lines))])
        };
        json_obj(vec![
            ("before", Value::Str(text.before.clone())),
            ("after", Value::Str(text.after.clone())),
            ("arguments", Value::Array(text.arguments.iter().map(argument).collect())),
        ])
    });
    let texts = texts.collect();
    let library = same.library.as_ref().map(|l| Value::Str(l.display().to_string()));
    vec![
        ("result", Value::Str("equal".into())),
        ("compiler", Value::Str(same.compiler.clone())),
        ("version", Value::Str(same.version.clone())),
        ("instead", same.instead.clone().map_or(Value::Null, Value::Str)),
        ("library", library.unwrap_or(Value::Null)),
        ("entities", json_u64(same.entities)),
        ("moved_entities", json_u64(same.moved)),
        ("type_names", Value::Array(type_names)),
        ("texts", Value::Array(texts)),
    ]
}

#[cfg(test)]
pub(super) mod tests {
    use slip_exec::store::Access;
    use slip_model::outcome_digest::{OutcomeDigest, UnitVerdict};
    use slip_model::verdict::FindingKind;
    use slip_model::{Command, FileRef, Language, Origin};
    use slip_verify::run::migration::{JudgedRow, RowClass};

    use super::super::super::emitted::Owned;
    use super::*;

    /// An answer: `equal`, `no compiler`, or a refusal.
    pub fn said(what: &str) -> Answer {
        match what {
            "equal" => Answer::Same(Same { version: "a compiler 1.0".into(), ..Same::default() }),
            "no compiler" => Answer::NotCompiled { compiler: "/no/c++".into() },
            why => {
                let (movers, nameless, symbols) = Default::default();
                let (why, first, rejected) = (why.into(), None, None);
                Answer::Refused {
                    why,
                    first,
                    movers,
                    nameless,
                    symbols,
                    differs: true,
                    rejected,
                    failed: false,
                    strings: false,
                }
            }
        }
    }

    /// What an outcome digest with the verdict `unit` says of `reader`, which verify
    /// refuses, and what its compiler does.
    pub fn over(reader: Digest, unit: UnitVerdict, answer: Option<Answer>) -> Option<Over> {
        let said = OutcomeDigest { unit, ..OutcomeDigest::unknown("a made reason") };
        let how = (DigestUse::First, false);
        over_of(reader, &said, how, true).map(|over| Over { answer, ..over })
    }

    /// `changes`: the reader reads a file that the image changes.
    pub fn over_of(
        reader: Digest,
        said: &OutcomeDigest,
        how: (DigestUse, bool),
        changes: bool,
    ) -> Option<Over> {
        let observer = Observer { id: reader, ..observer() };
        let edits = BTreeSet::from(["/s/a.h".into()]);
        let inputs = BTreeSet::from([if changes { b"/s/a.h" } else { b"/s/b.h" }.to_vec()]);
        let readers = [Opened { observer: &observer, inputs: Some(&inputs) }];
        let mut digests = BTreeMap::from([(reader, Digested::of(said, true))]);
        over_records(how, &mut digests, (&readers, &edits)).remove(&reader)
    }

    /// An `equal` in which `moved` entities are written with a moved name.
    pub fn same(moved: u64) -> Answer {
        Answer::Same(Same { moved, image_files: 1, ..Same::default() })
    }

    /// An `equal` without a moved name of a compile that read no changed file.
    pub fn not_read() -> Answer {
        Answer::Same(Same::default())
    }

    /// No answer: a symbol that changed has no name.
    fn nameless(movers: impl IntoIterator<Item = Digest>) -> Answer {
        let why = "what the compiler emits cannot be compared: the front end has no name for \
                   the symbol";
        let first = Some("_ZThn16_N4acme1S1bEv".to_owned());
        Answer::Refused {
            why: why.into(),
            first,
            movers: movers.into_iter().collect(),
            nameless: Nameless::new(),
            symbols: SymbolList::default(),
            differs: false,
            rejected: None,
            failed: false,
            strings: false,
        }
    }

    /// An `equal` of a compiler that is not known to be the command's.
    fn by_another() -> Answer {
        let instead = Some("c++ by /other/c++ (another 1.0)".to_owned());
        Answer::Same(Same { moved: 1, instead, ..Same::default() })
    }

    pub fn covered(reader: Digest) -> Covered {
        Covered::of(reader, &same(1), &OpenRows::default(), false).unwrap()
    }

    /// Accepts the undecided `reader` of an image by `answer`, as
    /// [`Second::compare`] does, and notes the answer.
    pub fn decide(images: &mut Images, image: Digest, reader: Digest, answer: Answer) {
        images.forget(image, [reader]);
        let rows = OpenRows { equal: 1, differing: Vec::new() };
        let open = Covered::of(reader, &answer, &rows, false).err();
        let covers = Covers::of(&answer);
        let undecided = Undecided { rows, causes: BTreeMap::new(), covers, open };
        images.said.entry(image).or_default().undecided.insert(reader, undecided);
        images.add(image, 1, [reader], [(reader, answer)].into());
    }

    /// A row of a reader that differs, under `key`.
    pub fn differing_row(key: Digest) -> JudgedRow {
        JudgedRow {
            key,
            kind: FindingKind::DerivedChanged,
            assertion: false,
            name: "f<int>".into(),
            class: RowClass::Compiled,
            file: b"/s/a.h".to_vec(),
            line: 7,
            why: String::new(),
            further: false,
        }
    }

    /// WP-952: a judge that found the reader equal ran on this image of this reader, with
    /// the command's own compiler, and found no difference at all.
    #[test]
    fn wp952_only_an_equal_of_the_own_compiler_is_an_outcome() {
        let [reader, other, image, before] = [1, 2, 8, 9].map(|n| Digest([n; 32]));
        let found = |answer| {
            let mut images = Images::default();
            images.add(image, 1, [reader], [(reader, answer)].into());
            assert_eq!(images.found_equal(image, other), None);
            assert_eq!(images.found_equal(before, reader), None);
            images.found_equal(image, reader)
        };
        let equal = |change: fn(&mut Same)| {
            let mut same = Same { moved: 1, image_files: 1, ..Same::default() };
            change(&mut same);
            Answer::Same(same)
        };
        assert_eq!(found(equal(|_| ())), Some("the compiled comparison"));
        assert_eq!(found(equal(|same| same.moved = 0)), Some("the compiled comparison"));
        for (what, answer) in [
            ("another compiler", equal(|same| same.instead = Some("c++ (another 1.0)".into()))),
            ("a changed text", equal(|same| same.texts.resize_with(1, Default::default))),
            ("no changed file was read", equal(|same| same.image_files = 0)),
            ("no compiler", said("no compiler")),
            ("another code", said("it differs")),
            ("no name for a symbol", nameless([])),
        ] {
            assert_eq!(found(answer), None, "{what}");
        }
        assert_eq!(Images::default().found_equal(image, reader), None);
    }

    /// WP-908: only a shard that says 0 accepts. One without the counter, as each
    /// that was written before it was there, says nothing, and neither does one that
    /// cannot be read.
    #[test]
    fn wp908_a_shard_that_does_not_say_what_was_found_is_no_zero() {
        let count = |name: &str, value| Counter { name: name.to_owned(), value };
        let other = || count("verify.relaxed.refused.no_unit", 0);
        let said = |n| found_differs(Ok(vec![other(), count(FOUND_DIFFERS_COUNTER, n)]));
        assert_eq!(said(0), None);
        assert!(said(2).unwrap().contains("found something else in 2 row(s) of verify"));
        for old in [vec![], vec![other()]] {
            assert!(found_differs(Ok(old)).unwrap().starts_with("verify does not say"));
        }
        assert_eq!(found_differs(Err("no shard".to_owned())).unwrap(), "no shard");
    }

    /// WP-925 §2: the reader is accepted if and only if nothing that was found
    /// differs, also where the compiler emits nothing with a moved name.
    #[test]
    fn wp925_what_was_found_holds_a_reader_without_a_moved_name() {
        let reader = Digest([1; 32]);
        let open = |found: Option<&str>| {
            let mut verdict = Verdict::default();
            verdict.undecided.insert(reader, OpenRows { equal: 1, differing: Vec::new() });
            let mut said = Said::default();
            let answers = [(reader, same(0))].into();
            let found = |_| found.map(str::to_owned);
            let marked = (vec![reader], false);
            settle_undecided(marked, found, |_| None, &answers, &mut said, &mut verdict);
            said.undecided.remove(&reader).unwrap().open
        };
        for found in [Some("it found something else"), None] {
            assert_eq!(open(found).as_deref(), found);
        }
    }

    /// WP-794: only a real comparison of the image decides a reader that verify
    /// cannot.
    #[test]
    fn wp794_only_a_full_comparison_decides_a_reader() {
        let reader = Digest([1; 32]);
        let rows = OpenRows::default();
        let open = |answer| Covered::of(reader, &answer, &rows, false).map(|c| c.reader()).err();
        assert_eq!(open(same(1)), None);
        // WP-907: nor does it need a moved name, if the image was compiled.
        assert_eq!(open(same(0)), None);
        for (answer, part) in [
            (not_read(), "the compile of the image read no file that the image changes"),
            (said("no compiler"), "/no/c++ is not on this machine"),
            (said("it differs"), "it differs"),
            (nameless([]), "the front end has no name for the symbol"),
            (nameless([Digest([7; 32])]), "the front end has no name for the symbol"),
            (by_another(), "not c++ by /other/c++ (another 1.0)"),
        ] {
            let why = open(answer).unwrap();
            assert!(why.contains(part), "{why}");
        }
    }

    /// WP-799: a row that differs asks for no less. Its known place accepts it
    /// only with the comparison by the command's own compiler, and a row without
    /// one bars the reader whatever the comparison says.
    #[test]
    fn a_row_that_differs_needs_the_full_comparison_and_a_place() {
        let reader = Digest([1; 32]);
        let rows = |class| {
            let row = JudgedRow {
                key: Digest([3; 32]),
                kind: FindingKind::DerivedChanged,
                assertion: false,
                name: "f<int>".into(),
                class,
                file: b"/s/a.h".to_vec(),
                line: 7,
                why: String::new(),
                further: false,
            };
            OpenRows { equal: 0, differing: vec![row] }
        };
        for class in RowClass::ALL {
            let open = |answer| Covered::of(reader, &answer, &rows(class), false).err();
            assert_eq!(open(same(1)).is_none(), class != RowClass::Unknown, "{class:?}");
            for (answer, part) in [
                (same(0), "nothing that is written with a moved name, and 1 row(s) differ in more"),
                (
                    not_read(),
                    "nothing that is written with a moved name, and 1 row(s) differ in more",
                ),
                (by_another(), "not c++ by /other/c++ (another 1.0)"),
                (nameless([]), "the front end has no name for the symbol"),
                (said("no compiler"), "/no/c++ is not on this machine"),
                (said("it differs"), "it differs"),
            ] {
                let why = open(answer).unwrap();
                assert!(why.contains(part), "{class:?}: {why}");
            }
        }
    }

    /// The answer for a reader with two rows of `kind` behind a `changed` one,
    /// if the code is equal. With a moved name the reader is accepted, also where
    /// the compile lists no changed file.
    fn without_a_moved_name(kind: FindingKind) -> Option<String> {
        let reader = Digest([1; 32]);
        let row = |kind, name: &str| JudgedRow {
            key: Digest([3; 32]),
            kind,
            assertion: false,
            name: name.into(),
            class: RowClass::Class,
            file: b"/s/a.h".to_vec(),
            line: 7,
            why: String::new(),
            further: false,
        };
        let changed = row(FindingKind::Changed, "S");
        let differing = vec![changed, row(kind, "f<int>"), row(kind, "g<int>")];
        let rows = OpenRows { equal: 1, differing };
        let open = |answer| Covered::of(reader, &answer, &rows, false).err();
        assert_eq!(open(same(1)), None, "{kind:?}");
        let listed_nothing = Same { moved: 1, ..Same::default() };
        assert_eq!(open(Answer::Same(listed_nothing)), None, "{kind:?}");
        open(same(0))
    }

    /// How a reader is refused for two rows of a kind that `name` names.
    fn barred_by(name: &str) -> String {
        format!(
            "the compiler emits nothing that is written with a moved name, and 2 row(s) differ in more than the sets of lookups: {name} `f<int>` at /s/a.h:7"
        )
    }

    /// WP-907 §1 rule 1: a declaration that differs only in what its lookups
    /// could find does not bar a reader without a moved name.
    #[test]
    fn wp907_a_changed_row_does_not_bar_a_reader_without_a_moved_name() {
        assert_eq!(without_a_moved_name(FindingKind::Changed), None);
    }

    /// The same of one assertion under two keys.
    #[test]
    fn wp907_a_removed_row_does_not_bar_a_reader_without_a_moved_name() {
        assert_eq!(without_a_moved_name(FindingKind::Removed), None);
    }

    /// WP-907 §1 rule 1: a decided row of an instantiation bars it.
    #[test]
    fn wp907_a_derived_changed_row_bars_a_reader_without_a_moved_name() {
        let why = without_a_moved_name(FindingKind::DerivedChanged);
        assert_eq!(why, Some(barred_by("derived_changed")));
    }

    /// So does an undecided one: it can hide a decided change.
    #[test]
    fn wp907_a_derived_indeterminate_row_bars_a_reader_without_a_moved_name() {
        let why = without_a_moved_name(FindingKind::DerivedIndeterminate);
        assert_eq!(why, Some(barred_by("derived_indeterminate")));
    }

    /// WP-907: a run counts the accepted readers without a moved name, and names
    /// them in the order of their main files.
    #[test]
    fn wp907_the_accepted_readers_without_a_moved_name_are_listed() {
        let image = Digest([9; 32]);
        let mut images = Images::default();
        // The compile of `e.cpp` read no changed file: equal, and refused.
        let answers =
            [("e", not_read()), ("d", same(0)), ("c", said("no")), ("b", same(0)), ("a", same(1))];
        let mut readers = Vec::new();
        for (n, (name, answer)) in (1..).zip(answers) {
            let main = FileRef { path: format!("{name}.cpp").into(), ..observer().main };
            readers.push(Observer { id: Digest([n; 32]), main, ..observer() });
            decide(&mut images, image, Digest([n; 32]), answer);
        }
        images.add(image, readers.len(), [], BTreeMap::new());
        let (counts, _) = images.readers(Some(image), false, &readers);
        assert_eq!(counts.get("no_moved_name"), Some(&json_u64(2)));
        assert_eq!(counts.get("decided_by_compiler"), Some(&json_u64(3)));
        let mains = ["b.cpp", "d.cpp"].map(|main| Value::Str(main.into()));
        assert_eq!(counts.get("no_moved_name_readers"), Some(&Value::Array(mains.into())));
        assert_eq!(
            images.no_moved_name_lines(image, &readers),
            [
                "accepted by equal code that holds no moved name: 2 reader(s)",
                "no moved name is emitted: b.cpp",
                "no moved name is emitted: d.cpp",
            ]
        );
        assert!(images.no_moved_name_lines(Digest([8; 32]), &readers).is_empty());
    }

    /// WP-794: what an earlier comparison said of a reader does not stand for a
    /// later one of the same image, which can end without an answer for it.
    #[test]
    fn wp794_a_reader_judged_anew_has_no_answer_from_before() {
        let (image, reader, other) = (Digest([9; 32]), Digest([1; 32]), Digest([2; 32]));
        let mut images = Images::default();
        for id in [reader, other] {
            decide(&mut images, image, id, same(1));
        }
        images.forget(image, [reader]);
        assert!(!images.same(image, reader));
        assert!(images.same(image, other));
        assert_eq!(images.undecided(image).collect::<Vec<_>>(), [(other, true)]);
        assert!(images.said[&image].asked.iter().eq([&other]));
    }

    /// WP-794: a reader that verify cannot decide is named with the reason,
    /// and with no option that would release it.
    #[test]
    fn wp794_no_option_releases_an_undecided_reader() {
        let (image, id) = (Digest([9; 32]), Digest([1; 32]));
        let main = FileRef { path: b"a.cpp".to_vec(), size: 0, content: image };
        let command = Command { directory: vec![], argv: vec![], env: vec![] };
        let language = Language::Cxx;
        let readers = [Observer { id, command, language, main, cost_hint: 1, origins: vec![] }];
        for (held, end) in [
            (0, "a.cpp: no; nothing is published; verify cannot decide it, so no option does"),
            (2, "price: 2 mover(s) held back; verify cannot decide it, so no option releases them"),
        ] {
            let mut images = Images::default();
            decide(&mut images, image, id, said("no"));
            let refusal = Refusal { why: "no".into(), undecided: true, ..Refusal::default() };
            images.doubts.insert(id, Doubt { refusal, ..Doubt::default() });
            images.hold(id, false, (0..held).map(|n| Digest([20 + n; 32])));
            let (rows, lines) = images.unconfirmed(Some(image), false, &readers);
            assert_eq!(rows.as_array().unwrap()[0].get("release"), Some(&Value::Null));
            // What is refused now is not published, whatever stays.
            let end = if held == 0 { end } else { "verify cannot decide it, so no option does" };
            assert!(lines[0].ends_with(end), "{lines:?}");
            decide(&mut images, image, id, same(1));
            let (_, lines) = images.unconfirmed(Some(image), true, &readers);
            assert_eq!(lines.is_empty(), held == 0, "{lines:?}");
            assert!(lines.iter().all(|line| line.contains("so no option releases them")));
            let (counts, line) = images.readers(Some(image), false, &readers);
            assert_eq!(counts.get("accepted_undecided"), Some(&json_u64(1)));
            let whose = "\n1 reader(s): 0 decided by the records, 0 of them although a row stayed undecided; 1 accepted by the compiled comparison; 0 refused";
            assert!(line.as_ref().unwrap().ends_with(whose), "{line:?}");
        }
    }

    /// The first reason against a reader stands. Only a reader that verify
    /// could not decide, and accepts now, gets the reason of now: with it an
    /// option releases the reader.
    #[test]
    fn wp794_a_reader_that_verify_accepts_later_gets_the_later_reason() {
        let reader = Digest([1; 32]);
        let no =
            |why: &str, undecided| Refusal { why: why.into(), undecided, ..Refusal::default() };
        for (first, then, stands) in [
            (no("a", true), no("b", false), "b"),
            (no("a", true), no("b", true), "a"),
            (no("a", false), no("b", true), "a"),
            (no("a", false), no("b", false), "a"),
        ] {
            let mut doubts = BTreeMap::new();
            doubt(&mut doubts, reader, &first);
            doubts.get_mut(&reader).unwrap().held.insert(Digest([7; 32]));
            doubt(&mut doubts, reader, &then);
            let doubt = &doubts[&reader];
            assert_eq!(doubt.refusal.why, stands);
            assert_eq!(doubt.refusal.undecided, first.undecided && then.undecided);
            // What it holds back is not forgotten with the reason.
            assert_eq!(doubt.held.len(), 1);
        }
    }

    /// WP-971: the refusal of the cross-check counts before a plain one, whichever
    /// comes first: no option releases the reader then.
    #[test]
    fn wp971_a_refusal_of_the_cross_check_counts_before_any_other() {
        let reader = Digest([1; 32]);
        let plain = Refusal { why: "plain".into(), ..Refusal::default() };
        let digest = Digested { kind: Some(DigestKind::Disagrees), ..Digested::unknown("") };
        let check = Refusal { why: "check".into(), digest: Some(digest), ..Refusal::default() };
        for order in [[&plain, &check], [&check, &plain]] {
            let mut doubts = BTreeMap::new();
            for refusal in order {
                doubt(&mut doubts, reader, refusal);
            }
            assert_eq!(doubts[&reader].refusal, check);
        }
    }

    /// WP-971: what confirms a reader that only the digest accepted. A command that
    /// was not compiled confirms nobody, and an answer has to be one that would accept
    /// the reader without a digest.
    #[test]
    fn wp971_what_the_cross_check_does_not_confirm() {
        let reader = Digest([1; 32]);
        let rows = OpenRows::default();
        let lacks = |answer: Option<Answer>, found: Option<&str>| {
            not_confirmed(reader, answer.as_ref(), (&rows, false), |_| found.map(str::to_owned))
        };
        assert_eq!(lacks(Some(same(1)), None), None);
        // It is a refusal by itself, with its own kind.
        assert_eq!(lacks(Some(said("it differs")), None), None);
        for (answer, found, part) in [
            (None, None, "nothing compared what its compiler emits"),
            (Some(said("no compiler")), None, "/no/c++ is not on this machine"),
            (Some(by_another()), None, "not c++ by /other/c++ (another 1.0)"),
            (Some(not_read()), None, "the compile of the image read no file that the image"),
            (Some(same(1)), Some("it found something else"), "it found something else"),
        ] {
            let why = lacks(answer, found).unwrap();
            assert!(why.contains(part), "{why}");
        }
    }

    /// WP-1104, which turns what WP-971 had: an equal digest accepts a reader with a row
    /// that differs and has no known place, as with one of every other class. Equal
    /// code does not, and neither does a digest that is not equal.
    /// `--hold-unseen-rows` holds the reader against both.
    #[test]
    fn wp1104_a_row_of_no_known_place_bars_equal_code_and_no_equal_digest() {
        let reader = Digest([1; 32]);
        let of = |unit| Digested { unit, ..Digested::unknown("") };
        for class in RowClass::ALL {
            let row = JudgedRow {
                key: Digest([3; 32]),
                kind: FindingKind::DerivedChanged,
                assertion: false,
                name: "f<int>".into(),
                class,
                file: b"/s/a.h".to_vec(),
                line: 7,
                why: "place/none".into(),
                further: false,
            };
            let rows = OpenRows { equal: 0, differing: vec![row] };
            let by_digest = |unit, hold| {
                let covered = Covered::by_digest(reader, &of(unit), Left::Rows(&rows), hold);
                covered.map(|covered| covered.reader())
            };
            let by_code = |hold| Covered::of(reader, &same(1), &rows, hold).err();
            assert_eq!(by_digest(UnitVerdict::Equal, false), Ok(reader), "{class:?}");
            assert_eq!(by_code(false).is_some(), class == RowClass::Unknown, "{class:?}");
            for unit in UnitVerdict::ALL.into_iter().filter(|unit| *unit != UnitVerdict::Equal) {
                assert_eq!(by_digest(unit, false), Err(None), "{class:?} {unit:?}");
            }
            let held = by_digest(UnitVerdict::Equal, true).err();
            assert_eq!(held, by_code(true).map(Some), "{class:?}");
            assert_eq!(held.is_some(), class != RowClass::Compiled, "{class:?}");
        }
    }

    pub fn observer() -> Observer {
        let argv = [&b"c++"[..], b"a.cpp"].map(<[u8]>::to_vec).into();
        Observer {
            id: Digest([3; 32]),
            command: Command { directory: b"/".to_vec(), argv, env: Vec::new() },
            language: Language::Cxx,
            main: FileRef { path: b"/a.cpp".to_vec(), size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        }
    }

    /// WP-863 §3: a key without a mover is of its unit, and a symbol without a
    /// name of its owners, or of its users if no owner moves.
    #[test]
    fn wp863_a_refusal_names_the_unit_that_owns() {
        let id = |n| Digest([n; 32]);
        let ids = |ns: &[u8]| ns.iter().copied().map(id).collect::<BTreeSet<_>>();
        let reader = id(99);
        // A function and a class, each its own unit.
        let own = [1, 2].map(|n| Row { key: id(n), unit: id(n) });
        let entities = Entities {
            files: HashMap::new(),
            observers: [(reader, vec![Arc::new(own.into())])].into(),
        };
        // 3 is a member of the class, and 4 of a unit that stays.
        let owners = Owners {
            members: [(id(3), id(2)), (id(4), id(5)), (id(1), id(6))].into(),
            symbols: BTreeSet::new(),
        };
        let moving = ids(&[1, 2, 6]);
        let named = |keys: &[u8], nameless: &[(&str, &[u8], &[u8])]| {
            let owned = |(symbol, units, users): &(&str, &[u8], &[u8])| {
                let owned = Owned { units: ids(units), users: ids(users) };
                ((*symbol).to_owned(), owned)
            };
            let nameless = nameless.iter().map(owned).collect();
            entities.refused(reader, (&ids(keys), &nameless), &moving, &owners)
        };
        assert_eq!(named(&[3], &[]), ids(&[2]));
        assert_eq!(named(&[4], &[]), ids(&[]));
        // The facts of the parse come first.
        assert_eq!(named(&[1], &[]), ids(&[1]));
        assert_eq!(named(&[], &[("s", &[6], &[1])]), ids(&[6]));
        assert_eq!(named(&[], &[("s", &[5], &[1])]), ids(&[1]));
        assert_eq!(named(&[1], &[("s", &[5, 6], &[3]), ("t", &[5], &[3])]), ids(&[1, 2, 6]));
    }

    /// WP-713 §2: the front end's symbols are those of two shards. One that is
    /// not there or cannot be read is no shard without symbols.
    #[test]
    fn wp713_a_shard_that_is_not_there_is_an_error_that_names_it() {
        let dir = crate::case_scratch::Scratch::in_test_root_or_temp("wp713-no-shard").unwrap();
        let store = Store::open(&dir.join("store"), Access::Shared).unwrap();
        let observer = observer();
        let plan = Digest([1; 32]);
        let read = |bytes: Option<&[u8]>| {
            let path = store.shard_path(&plan, Phase::Verify, 7, &observer.id);
            if let Some(bytes) = bytes {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, bytes).unwrap();
            }
            shard(&store, (&plan, Phase::Verify, 7), &observer).unwrap_err()
        };
        let at = format!("the Verify shard of {} in round 7: ", observer.id);
        assert_eq!(read(None), format!("{at}there is none"));
        for bytes in [&b""[..], b"no shard"] {
            let why = read(Some(bytes));
            assert!(why.starts_with(&at) && why.len() > at.len(), "{why}");
        }
    }

    /// WP-713 §8: what was not compiled is listed by compiler.
    #[test]
    fn wp713_the_listing_counts_what_was_not_compiled() {
        let image = Digest([9; 32]);
        let answers = ["equal", "no compiler", "no compiler", "no"].into_iter().zip(1..);
        let answers: BTreeMap<_, _> =
            answers.map(|(what, n)| (Digest([n; 32]), said(what))).collect();
        let mut images = Images::default();
        images.add(image, 4, answers.keys().copied().collect::<Vec<_>>(), answers);
        assert_eq!(images.not_compiled(image), ["NOT COMPILED: 2 commands, /no/c++"]);
        assert!(images.not_compiled(Digest([8; 32])).is_empty());
    }

    /// §7: every reader is accepted on somebody's word or refused, and the
    /// numbers add up, of the summary as of the sentence.
    #[test]
    fn wp794_the_words_that_readers_are_accepted_on_add_up() {
        let image = Digest([9; 32]);
        let id = |n| Digest([n; 32]);
        let mut images = Images::default();
        // Verify accepts 1 to 4, of which 2 and 3 have an undecided row and the
        // compiler refuses 3. It cannot decide 5 and 6, and refuses 7.
        decide(&mut images, image, id(5), same(1));
        decide(&mut images, image, id(6), said("no"));
        images.add(image, 7, (1..=4).map(id), [(id(3), said("no"))].into());
        let readers = images.said.get_mut(&image).unwrap();
        readers.with_undecided_rows = [2, 3, 5, 6].map(id).into();
        let (counts, line) = images.readers(Some(image), false, &[]);
        let names = [
            "decided_by_records",
            "accepted_undecided",
            "decided_by_compiler",
            "refused",
            "readers",
        ];
        let [decided, undecided, by_compiler, refused, all] =
            names.map(|name| counts.get(name).and_then(Value::as_u64).unwrap());
        assert_eq!([decided, undecided, by_compiler, refused, all], [2, 2, 1, 3, 7]);
        assert_eq!(decided + undecided + refused, all);
        let whose = "\n7 reader(s): 3 decided by the records, 1 of them although a row stayed undecided; 1 accepted by the compiled comparison; 3 refused";
        assert!(line.as_ref().unwrap().ends_with(whose), "{line:?}");
        // With `--records-only` no reader is the compiler's.
        images.said.get_mut(&image).unwrap().undecided.get_mut(&id(5)).unwrap().open =
            Some("off".into());
        let (_, line) = images.readers(Some(image), true, &[]);
        let whose = "7 reader(s): 3 decided by the records, 1 of them although a row stayed undecided; 0 accepted by the compiled comparison; 4 refused";
        assert!(line.as_ref().unwrap().ends_with(whose), "{line:?}");
    }

    /// Each reader is in one part, by whose word it is accepted, and by whether a
    /// row differs. Without an image of its own the run counts the one that the
    /// search ended on, and not the last trial.
    #[test]
    fn wp942_each_reader_is_in_one_part() {
        let [image, trial] = [9, 8].map(|n| Digest([n; 32]));
        let id = |n| Digest([n; 32]);
        let mut images = Images::default();
        // Verify accepts 1 to 3 and refuses 7. Of 2 it leaves a row undecided, and the
        // compiler refuses 3. Of 4 the row left is equal, of 5 one differs, 6 is open.
        for (n, answer) in [(4, same(1)), (5, same(1)), (6, said("no"))] {
            decide(&mut images, image, id(n), answer);
        }
        images.add(image, 7, (1..=3).map(id), [(id(3), said("no"))].into());
        let readers = images.said.get_mut(&image).unwrap();
        readers.with_undecided_rows = [2, 4, 5, 6].map(id).into();
        for n in [4, 5] {
            let undecided = readers.undecided.get_mut(&id(n)).unwrap();
            undecided.rows = OpenRows { equal: 1, differing: Vec::new() };
        }
        let differs = JudgedRow {
            key: id(1),
            kind: FindingKind::DerivedChanged,
            assertion: false,
            name: "f<int>".into(),
            class: RowClass::Compiled,
            file: b"/s/a.h".to_vec(),
            line: 7,
            why: String::new(),
            further: false,
        };
        readers.undecided.get_mut(&id(5)).unwrap().rows.differing.push(differs);
        images.add(trial, 7, (1..=7).map(id), BTreeMap::new());
        let parts = |images: &Images, image| images.decided(image, 7).parts().map(|(_, n)| n);
        assert_eq!(parts(&images, Some(image)), [2, 1, 1, 3]);
        assert_eq!(parts(&images, None), [0, 0, 0, 7]);
        images.ends_on(image);
        assert_eq!(parts(&images, None), [2, 1, 1, 3]);
        assert_eq!(
            images.decided(None, 7).line(),
            "7 reader(s): 2 decided_by_records, 1 decided_by_compiler_equal_rows, 1 decided_by_compiler_differing_rows, 3 not_decided"
        );
    }

    /// WP-713 §9: every reader of the run is in one part, also one that was
    /// asked about again.
    #[test]
    fn wp713_the_parts_of_the_readers_add_up() {
        let image = Digest([9; 32]);
        let id = |n| Digest([n; 32]);
        let mut images = Images::default();
        let first = [(id(1), said("equal")), (id(2), said("no compiler"))].into();
        images.add(image, 5, [1, 2, 3].map(id), first);
        images.add(image, 5, [1, 4].map(id), [(id(1), said("no"))].into());
        let counts = images.counts(image).unwrap();
        assert_eq!(counts.map(|(_, n)| n), [5, 1, 2, 1, 1]);
        assert!(images.counts(id(8)).is_none());
        assert!(images.readers(Some(image), false, &[]).1.is_some());
        // Everything stayed: the counts are in the summary, and no line.
        images.add(id(7), 2, [1, 2].map(id), BTreeMap::new());
        let (counts, line) = images.readers(Some(id(7)), false, &[]);
        assert_eq!(counts.get("no_changed_file"), Some(&json_u64(2)));
        assert_eq!(line, None);
        // The same for a run that ends without an image: the last one counts.
        assert_eq!(images.readers(None, false, &[]), (counts, None));
    }
}
