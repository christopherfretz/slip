//! The comparison of what is emitted as the second judge of a ladder run
//! (`spec/landed/migrate/WP-713.md` §1, §7 and §8): which readers it is
//! asked about, the entity map of each, and what it said of each image.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::io::Write;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use slip_exec::process::{self, Limits};
use slip_exec::store::Store;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    FACT_KIND_OWNERSHIP, FactBlob, MigrateRule, OwnershipFact, local_unit_key,
};
use slip_model::overlay::Overlay;
use slip_model::transform::Ownership;
use slip_model::{Digest, Observer, Phase, Shard};
use slip_spelling::real_path;
use slip_verify::run::migration::MigrationReport;

use super::super::emitted::{Answer, Changed, Entity, Judge, Moved, Open, Reader, Recorded, Same};
use super::MigrateRunArgs;
use super::judge::Basis;
use super::publication::Verdict;
use super::{Failure, Result, Value, commands, json_obj, json_u64};

/// What the comparison said of one image.
#[derive(Debug, Default)]
struct Said {
    /// The readers of the run, and those that it was asked about.
    readers: usize,
    asked: BTreeSet<Digest>,
    /// By reader; a reader of nothing that the image changes has none.
    answers: BTreeMap<Digest, Answer>,
    /// The refused readers that the command line publishes all the same.
    released: BTreeSet<Digest>,
    /// Those of `asked` that verify cannot decide.
    undecided: BTreeMap<Digest, Undecided>,
}

/// A reader that only equal undecided rows speak against (WP-794).
#[derive(Debug)]
struct Undecided {
    rows: u64,
    /// How many of its listed findings have which cause.
    causes: BTreeMap<String, u64>,
    /// Why the comparison does not accept it; `None`: it does.
    open: Option<String>,
}

/// A reader that verify cannot decide and whose compiler emits the same for
/// the image. Only [`Covered::of`] makes one, from the answer for this reader
/// and this image: no option and no other rule accepts such a reader.
#[derive(Debug)]
pub(super) struct Covered(Digest);

impl Covered {
    /// More is asked than of a reader that verify accepts, as nothing else
    /// speaks for this one. The error says what is missing.
    fn of(reader: Digest, answer: &Answer) -> std::result::Result<Self, String> {
        match answer {
            Answer::Same(Same { trusted: Some(why), .. }) => {
                Err(format!("what is emitted is the same only on trust: {why}"))
            }
            Answer::Same(same) if same.moved == 0 => {
                Err("the compiler emits nothing that is written with a moved name".to_owned())
            }
            Answer::Same(_) => Ok(Self(reader)),
            Answer::NotCompiled { compiler } => Err(format!("{compiler} is not on this machine")),
            Answer::Refused { why, .. } => Err(why.clone()),
        }
    }

    pub fn reader(&self) -> Digest {
        self.0
    }
}

/// What the comparison said of each image it was asked about.
#[derive(Debug, Default)]
pub(super) struct Images {
    /// The image that was asked about last.
    last: Option<Digest>,
    said: BTreeMap<Digest, Said>,
    /// The readers that it refused in some image, and what stays for them.
    doubts: BTreeMap<Digest, Doubt>,
}

/// A reader that the comparison refused, and its price.
#[derive(Debug, Default)]
struct Doubt {
    /// Of the first image that was refused.
    refusal: Refusal,
    /// The movers held back because the difference names them.
    named: BTreeSet<Digest>,
    /// Those held back because the reader is still not confirmed.
    held: BTreeSet<Digest>,
}

/// One entity under `--from` in one file.
#[derive(Debug)]
struct Row {
    /// What moves it: its own unit, or the one it is part of.
    unit: Digest,
    kind: KeyKind,
    path: String,
    display: String,
}

/// The entities of each command, from its own parse.
#[derive(Debug, Default)]
pub(super) struct Entities {
    files: HashMap<Digest, Arc<Vec<Row>>>,
    /// The same by the path of the file. Two commands may see it in two ways.
    paths: BTreeMap<PathBuf, BTreeSet<Digest>>,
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
                let (file, rows) =
                    rows(&bytes).map_err(|e| Failure::Input(format!("facts {id}: {e}")))?;
                let rows = Arc::new(rows);
                self.paths.entry(path(&file)).or_default().insert(*id);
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

    /// What the parses of the run found in `file`.
    fn in_file(&self, file: &Path) -> impl Iterator<Item = &Row> {
        let ids = self.paths.get(file).into_iter().flatten();
        ids.filter_map(|id| self.files.get(id)).flat_map(|rows| rows.iter())
    }

    /// The units of `movers` that `names` name for `reader`: by its own
    /// parse, and by all of the run for a name that moves nothing there.
    fn named(
        &self,
        reader: Digest,
        names: &BTreeSet<String>,
        moving: &BTreeSet<Digest>,
    ) -> BTreeSet<Digest> {
        let moves = |row: &&Row| names.contains(&row.path) && moving.contains(&row.unit);
        let own = self.observers.get(&reader).into_iter().flatten();
        let own: Vec<&Row> = own.flat_map(|rows| rows.iter()).filter(moves).collect();
        let found: BTreeSet<&str> = own.iter().map(|row| row.path.as_str()).collect();
        let all = self.files.values().flat_map(|rows| rows.iter()).filter(moves);
        let others = all.filter(|row| !found.contains(row.path.as_str()));
        own.iter().copied().chain(others).map(|row| row.unit).collect()
    }
}

/// The path of the file of a fact blob, and its entities.
fn rows(bytes: &[u8]) -> std::result::Result<(Vec<u8>, Vec<Row>), String> {
    let blob = FactBlob::from_bytes(bytes).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in blob.rows.iter().filter(|r| r.kind == FACT_KIND_OWNERSHIP) {
        let fact = OwnershipFact::from_bytes(&row.payload).map_err(|e| e.to_string())?;
        let own = fact.entities.iter().map(|e| (e.key, e));
        let local = fact.local.iter().map(|e| (local_unit_key(&e.key, &blob.file), e));
        for (key, e) in own.chain(local) {
            // What has no path is followed by no name.
            let (kind, path) = match &e.designator {
                Some(d) => (e.kind, d.full_rendering_string()),
                None => (KeyKind::Field, e.name.clone()),
            };
            let unit = if e.is_unit { key } else { e.unit.unwrap_or(key) };
            out.push(Row { unit, kind, path, display: e.name.clone() });
        }
    }
    Ok((blob.file, out))
}

/// Why the comparison refuses a reader's image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Refusal {
    pub why: String,
    pub first: Option<String>,
    /// The units that move and that the difference names.
    pub movers: BTreeSet<Digest>,
    /// The changed files that its compiler reads and the front end does not.
    pub unlisted: BTreeSet<Vec<u8>>,
    /// How verify accepts the reader.
    verify: &'static str,
    /// Verify cannot decide the reader, so no option releases it (WP-794).
    undecided: bool,
    /// It found no difference, but not enough to decide the reader either:
    /// the rows of verify stand.
    pub open: bool,
}

impl Refusal {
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
    from: String,
    to: String,
    ownership: Ownership,
    entities: Entities,
    released: BTreeSet<Digest>,
}

fn main_of(observer: &Observer) -> String {
    String::from_utf8_lossy(&observer.main.path).into_owned()
}

/// How the command line names one reader: by its main file, or by its
/// identity where several commands compile that file.
fn reader_name(observer: &Observer, observers: &[Observer]) -> String {
    let same = observers.iter().filter(|o| o.main.path == observer.main.path);
    if same.count() == 1 { main_of(observer) } else { observer.id.to_string() }
}

/// The readers of `--publish-unconfirmed`. A name that is not one reader is
/// an error.
pub(super) fn released(args: &MigrateRunArgs, observers: &[Observer]) -> Result<BTreeSet<Digest>> {
    let one = |name: &Vec<u8>| {
        let named: Vec<_> = observers
            .iter()
            .filter(|o| o.main.path == *name || o.id.to_string().as_bytes() == name.as_slice())
            .collect();
        let name = String::from_utf8_lossy(name);
        match named[..] {
            [reader] => Ok(reader.id),
            [] => Err(format!("no command of this run compiles `{name}`")),
            _ => {
                let ids: Vec<_> = named.iter().map(|o| o.id.to_string()).collect();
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

fn joined(path: &[Vec<u8>]) -> String {
    path.iter().map(|p| String::from_utf8_lossy(p)).collect::<Vec<_>>().join("::")
}

fn path(bytes: &[u8]) -> PathBuf {
    PathBuf::from(OsString::from_vec(bytes.to_vec()))
}

/// Looks up the compiler of every command, before the run does any work.
pub(super) fn judge(
    args: &MigrateRunArgs,
    store: &Store,
    observers: &[Observer],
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
    Judge::new(dir, observers, &args.compilers, pool, limits, budget, &mut say)
        .map_err(|e| Failure::Input(format!("migrate run: {e}")))
}

/// TRIAL: adds one line to the file that `SLIP_TRIAL_ROWS` names.
pub(super) fn trial_line(row: &Value) {
    let Some(file) = std::env::var_os("SLIP_TRIAL_ROWS") else { return };
    let file = std::fs::OpenOptions::new().create(true).append(true).open(file);
    let _ = file.map(|mut file| {
        writeln!(file, "{}", slip_model::json::write_compact(row).unwrap_or_default())
    });
}

/// TRIAL: the three places at which most of the undecided rows of `readers`
/// are, as far as their records list them.
pub(super) fn largest_places(
    basis: &Basis<'_>,
    round: u64,
    readers: &BTreeSet<Digest>,
) -> Vec<(String, u64)> {
    let mut places: BTreeMap<String, u64> = BTreeMap::new();
    for reader in readers {
        let bytes = basis.store.read_shard(&basis.plan_id, Phase::Verify, round, reader);
        let shard = bytes.ok().flatten().and_then(|b| Shard::from_bytes(&b).ok());
        let findings = shard.and_then(|s| s.verdict).map(|v| v.findings).unwrap_or_default();
        for f in findings {
            let at = f.location.as_ref().map(|at| &at.pre).filter(|at| !at.file.is_empty());
            let (file, line) = at.map_or((&f.file, 0), |at| (&at.file, at.line));
            *places.entry(format!("{}:{line}", String::from_utf8_lossy(file))).or_default() += 1;
        }
    }
    let mut places: Vec<_> = places.into_iter().collect();
    places.sort_by_key(|(place, n)| (std::cmp::Reverse(*n), place.clone()));
    places.truncate(3);
    places
}

/// TRIAL: every row of a reader that the comparison released, and the entities
/// that its compiler emits for the image.
fn trial_rows(
    basis: &Basis<'_>,
    (image, round): (Digest, u64),
    reader: Digest,
    names: &[String],
) -> Result<()> {
    if std::env::var_os("SLIP_TRIAL_ROWS").is_none() {
        return Ok(());
    }
    let bytes = basis.store.read_shard(&basis.plan_id, Phase::Verify, round, &reader);
    let shard = bytes.ok().flatten().and_then(|b| Shard::from_bytes(&b).ok());
    let findings = shard.and_then(|s| s.verdict).map(|v| v.findings).unwrap_or_default();
    let text = |bytes: &[u8]| Value::Str(String::from_utf8_lossy(bytes).into_owned());
    let site = |at: &slip_model::verdict::Site| {
        json_obj(vec![
            ("file", text(&at.file)),
            ("line", json_u64(at.line)),
            ("node", Value::Str(at.node.clone())),
            ("what", Value::Str(at.what.clone())),
        ])
    };
    let rows = findings.iter().map(|f| {
        let at = f.location.as_ref();
        json_obj(vec![
            ("kind", Value::Str(format!("{:?}", f.kind))),
            ("key", f.key.map_or(Value::Null, |key| Value::Str(key.to_string()))),
            ("equal", Value::Bool(f.pre.is_some() && f.pre == f.post)),
            ("file", text(&f.file)),
            ("name", Value::Str(f.name.clone())),
            ("pre", at.map_or(Value::Null, |at| site(&at.pre))),
            ("post", at.map_or(Value::Null, |at| site(&at.post))),
        ])
    });
    let main = basis.selected.iter().find(|o| o.id == reader);
    trial_line(&json_obj(vec![
        ("image", Value::Str(image.to_string())),
        ("round", json_u64(round)),
        ("reader", main.map_or(Value::Null, |o| text(&o.main.path))),
        ("rows", Value::Array(rows.collect())),
        ("emitted", Value::Array(names.iter().cloned().map(Value::Str).collect())),
    ]));
    Ok(())
}

impl Second {
    pub fn new(
        judge: Judge,
        rule: &MigrateRule,
        ownership: &Ownership,
        entities: Entities,
        released: BTreeSet<Digest>,
    ) -> Self {
        Self {
            judge,
            from: joined(&rule.from),
            to: joined(&rule.to),
            ownership: ownership.clone(),
            entities,
            released,
        }
    }

    /// Asks about the readers of an image that moves the units `movers`,
    /// apart from `refused`, those that verify does not accept, and refuses
    /// in `verdict` those whose comparison does not say `equal`. Of those that
    /// verify cannot decide it accepts there the ones that are [`Covered`].
    /// The level at which verify accepts a reader is not asked: a strict
    /// answer is compared too. A pass that edits the image of an earlier one is not
    /// asked about: the last gate compares the flat image with the original
    /// source.
    pub fn compare(
        &self,
        images: &mut Images,
        basis: &Basis<'_>,
        (id, overlay, movers): (Digest, &Overlay, &BTreeSet<Digest>),
        inputs: &BTreeMap<Digest, BTreeSet<Vec<u8>>>,
        round: u64,
        (checked, refused, verdict): (&MigrationReport, &BTreeSet<Digest>, &mut Verdict),
        barred: &BTreeMap<Digest, BTreeSet<String>>,
    ) -> Result<()> {
        if basis.pass.is_some_and(|p| p.bank.is_some()) {
            return Ok(());
        }
        let stored = |e| commands::store_failure(basis.store.root(), &e);
        let mut changed = BTreeMap::new();
        for file in overlay.files.iter().filter(|f| f.pre != f.post) {
            let bytes = basis.store.read_blob(&file.post.content).map_err(stored)?;
            let bytes = bytes.ok_or_else(|| {
                Failure::Input(format!("the image of {} is missing", path(&file.path).display()))
            })?;
            changed.insert(path(&file.path), bytes);
        }
        let readers: Vec<Reader<'_>> = basis
            .selected
            .iter()
            .filter(|o| !refused.contains(&o.id))
            .map(|observer| Reader {
                observer,
                inputs: inputs
                    .get(&observer.id)
                    .map(|files| files.iter().map(|f| path(f)).collect()),
            })
            .collect();
        let near = |reader: &Observer, files: &BTreeSet<PathBuf>| self.near(reader, files);
        let moved = |observer: &Observer, more: &BTreeSet<PathBuf>| {
            let rows = self.entities.observers.get(&observer.id);
            let rows = rows.ok_or_else(|| "the survey has no entities for it".to_owned())?;
            let own = rows.iter().flat_map(|rows| rows.iter());
            // What the front end did not read for this command, other
            // commands know.
            let more: Vec<&Row> =
                more.iter().flat_map(|file| self.entities.in_file(file)).collect();
            let entities = own.clone().chain(more.iter().copied()).map(|row| Entity {
                kind: row.kind,
                path: &row.path,
                display: &row.display,
                moved: movers.contains(&row.unit),
            });
            if let Some(dir) = std::env::var_os("SLIP_PROBE_SECOND") {
                let main = path(&observer.main.path);
                let name = format!("{}-{round}", main.file_name().unwrap().to_string_lossy());
                let dir = PathBuf::from(dir).join(name);
                std::fs::create_dir_all(&dir).unwrap();
                let mut text = String::new();
                for e in own.clone().chain(more.iter().copied()) {
                    use std::fmt::Write as _;
                    let moved = movers.contains(&e.unit);
                    writeln!(text, "{}\u{1}{}\u{1}{}\u{1}{moved}", e.kind.code(), e.path, e.display).unwrap();
                }
                std::fs::write(dir.join("entities"), text).unwrap();
            }
            Ok(Moved::new(&self.from, &self.to, entities))
        };
        let (store, plan) = (basis.store, basis.plan_id);
        let recorded = |observer: &Observer| {
            let bytes = store.read_shard(&plan, Phase::Verify, round, &observer.id).ok();
            let shard = bytes.flatten().and_then(|b| Shard::from_bytes(&b).ok());
            let Some(shard) = shard else { return Recorded::default() };
            let units = shard.relaxed.into_iter().flatten().filter(|a| a.strings > 0);
            let verdict = shard.verdict;
            let more = verdict.as_ref().is_none_or(|v| v.total > v.findings.len() as u64);
            let open = verdict.into_iter().flat_map(|v| v.findings).filter(|f| f.pre != f.post);
            let sites = shard.sites.unwrap_or_default();
            let open = open.map(|f| {
                let of = sites.iter().find(|s| Some(s.key) == f.key);
                Open {
                    name: f.name,
                    sites: of.and_then(|s| s.holders.clone()),
                    further: of.is_some_and(|s| s.further),
                }
            });
            Recorded {
                units: units.map(|a| (a.class as u8, a.name, a.texts)).collect(),
                open: open.collect(),
                more,
            }
        };
        let began = std::time::Instant::now();
        super::super::emitted::PROBE_ROUND.store(round, std::sync::atomic::Ordering::Relaxed);
        let answers = self
            .judge
            .compare(&readers, &changed, &near, &moved, &recorded)
            .map_err(|e| Failure::Input(format!("migrate run: the image for the compiler: {e}")))?;
        if process::shutting_down() {
            return Err(Failure::Interrupted);
        }
        trial_line(&json_obj(vec![
            ("image", Value::Str(id.to_string())),
            ("round", json_u64(round)),
            ("asked", json_u64(readers.len() as u64)),
            ("answers", json_u64(answers.len() as u64)),
            ("ms", json_u64(began.elapsed().as_millis() as u64)),
        ]));
        for reader in &verdict.unaccepted {
            if verdict.undecided.contains_key(reader) {
                continue;
            }
            let main = basis.selected.iter().find(|o| o.id == *reader);
            let main = main.map_or_else(String::new, |o| path(&o.main.path).display().to_string());
            let reasons = verdict.why.get(reader).map(|why| format!("{:?}", why.reasons));
            trial_line(&json_obj(vec![
                ("image", Value::Str(id.to_string())),
                ("round", json_u64(round)),
                ("reader", Value::Str(main)),
                ("not_asked", Value::Str(reasons.unwrap_or_default())),
            ]));
        }
        images.forget(id, basis.selected.iter().map(|o| o.id));
        let said = images.said.entry(id).or_default();
        let marked = |reader: &&Reader<'_>| verdict.undecided.contains_key(&reader.observer.id);
        let marked: Vec<Digest> = readers.iter().filter(marked).map(|r| r.observer.id).collect();
        for reader in marked {
            let covered = answers.get(&reader).map(|answer| Covered::of(reader, answer));
            let causes = verdict.why.get(&reader).map(|why| why.findings.causes.clone());
            let open = match covered {
                Some(Ok(_)) if !every_build_is_seen(basis) => Some(
                    "the plan is not of a closed world, and another build may use what no \
                     command here emits"
                        .to_owned(),
                ),
                Some(Ok(_)) if barred.contains_key(&reader) => {
                    let places: Vec<_> = barred[&reader].iter().cloned().collect();
                    Some(format!(
                        "TRIAL: the compiler emits the same, but {} site(s) are in a template of \
                         a file that is not owned, which nothing instantiates: {}",
                        places.len(),
                        places.join("; ")
                    ))
                }
                Some(Ok(covered)) => {
                    verdict.accept(&covered);
                    if let Some(Answer::Same(same)) = answers.get(&reader) {
                        trial_rows(basis, (id, round), reader, &same.names)?;
                    }
                    None
                }
                Some(Err(why)) => Some(why),
                None => Some("it reads no file that the image changes".to_owned()),
            };
            if let Some(why) = &open {
                let main = basis.selected.iter().find(|o| o.id == reader);
                let main =
                    main.map_or_else(String::new, |o| path(&o.main.path).display().to_string());
                trial_line(&json_obj(vec![
                    ("image", Value::Str(id.to_string())),
                    ("round", json_u64(round)),
                    ("reader", Value::Str(main)),
                    ("held", Value::Str(why.clone())),
                    ("definite", Value::Bool(verdict.rejected.contains_key(&reader))),
                    ("rows_held", json_u64(verdict.undecided[&reader])),
                ]));
                let first = answers.get(&reader).and_then(|answer| match answer {
                    Answer::Refused { first, .. } => first.as_ref(),
                    _ => None,
                });
                verdict.held_back_by.explain(reader, why, first);
            }
            let (rows, causes) = (verdict.undecided[&reader], causes.unwrap_or_default());
            said.undecided.insert(reader, Undecided { rows, causes, open });
        }
        let none = BTreeSet::new();
        for (observer, answer) in &answers {
            let undecided = said.undecided.contains_key(observer);
            let open = said.undecided.get(observer).and_then(|u| u.open.as_ref());
            let (why, first, names) = match (answer, open) {
                (Answer::Refused { why, first, movers }, _) => (why, first, movers),
                (_, Some(why)) => (why, &None, &none),
                _ => continue,
            };
            if self.released.contains(observer) && !undecided {
                said.released.insert(*observer);
                continue;
            }
            let main = basis.selected.iter().find(|o| o.id == *observer).map(|o| &o.main.path);
            let movers = self.entities.named(*observer, names, movers);
            let unlisted = self.unlisted(*observer, &readers, &changed);
            let level = checked.observers.iter().find(|o| o.observer == *observer);
            let verify = level.map_or("", |o| o.tier.name());
            let (why, first) = (why.clone(), first.clone());
            let open = !matches!(answer, Answer::Refused { .. });
            let refusal = Refusal { why, first, movers, unlisted, verify, undecided, open };
            images
                .doubts
                .entry(*observer)
                .or_insert_with(|| Doubt { refusal: refusal.clone(), ..Doubt::default() });
            verdict.unaccepted.insert(*observer);
            // Verify's list has it already where verify does not accept it.
            if !undecided {
                let main = main.map_or(&[][..], |m| m.as_slice());
                verdict.held_back_by.add(*observer, main, &refusal);
            }
            verdict.emitted.insert(*observer, refusal);
        }
        let asked = readers.iter().map(|r| r.observer.id);
        images.add(id, basis.selection.len(), asked, answers);
        Ok(())
    }

    /// The changed files that only the compiler of `reader` reads.
    fn unlisted(
        &self,
        reader: Digest,
        readers: &[Reader<'_>],
        changed: &BTreeMap<PathBuf, Vec<u8>>,
    ) -> BTreeSet<Vec<u8>> {
        let Some(reader) = readers.iter().find(|r| r.observer.id == reader) else {
            return BTreeSet::new();
        };
        let read = self.judge.reads(reader.observer).ok().flatten();
        let listed = |f: &PathBuf| reader.inputs.as_ref().is_some_and(|files| files.contains(f));
        let files = read.iter().flat_map(|read| read.iter());
        let files = files.filter(|f| changed.contains_key(*f) && !listed(f));
        files.map(|f| f.as_os_str().as_bytes().to_vec()).collect()
    }

    /// The directories a command that reads `files` may reach by a relative
    /// path from a file the image changes, or from its own.
    fn near(&self, observer: &Observer, files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
        let o = &self.ownership;
        let listed: Vec<PathBuf> =
            o.owned.iter().chain(&o.readonly).chain(&o.rebuilt).map(|p| path(p)).collect();
        let own = files.iter().filter(|f| listed.iter().any(|l| f.starts_with(l)));
        let mut dirs: BTreeSet<_> = own.filter_map(|f| f.parent().map(Path::to_owned)).collect();
        dirs.extend(path(&observer.main.path).parent().map(Path::to_owned));
        dirs.extend(real_path(&path(&observer.command.directory)).ok());
        dirs
    }
}

/// Whether the commands of the run are all that will ever compile what it
/// changes. Only then may this comparison accept what verify cannot decide:
/// it does not see what no command emits (`spec/landed/migrate/WP-794.md`
/// §6). The one place that asks. WP-710 answers it from the plan's world,
/// which also wants no command left out and none unselected.
fn every_build_is_seen(basis: &Basis<'_>) -> bool {
    basis.plan.closed_world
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

    /// Drops what was said of `readers`, which are judged anew: an answer that
    /// a later comparison does not give again is not to stand for it.
    fn forget(&mut self, image: Digest, readers: impl IntoIterator<Item = Digest>) {
        let said = self.said.entry(image).or_default();
        for reader in readers {
            said.asked.remove(&reader);
            said.answers.remove(&reader);
            said.released.remove(&reader);
            said.undecided.remove(&reader);
        }
    }

    /// TRIAL: what the comparison found of the code of `reader`.
    pub fn found(&self, image: Digest, reader: Digest) -> &'static str {
        match self.said.get(&image).and_then(|said| said.answers.get(&reader)) {
            Some(Answer::Same(same)) if same.moved > 0 => "compared, the same",
            Some(Answer::Same(_)) => "compared, the same, no moved name in it",
            Some(Answer::Refused { .. }) => "compared, not the same",
            Some(Answer::NotCompiled { .. }) => "not compiled",
            None => "not compared: it reads no changed file",
        }
    }

    /// TRIAL: those that this comparison released, with the number of rows.
    pub fn undecided_rows(&self, image: Digest) -> impl Iterator<Item = (Digest, u64)> {
        let said = self.said.get(&image).into_iter();
        said.flat_map(|said| said.undecided.iter())
            .filter(|(_, u)| u.open.is_none())
            .map(|(id, u)| (*id, u.rows))
    }

    /// The readers of `image` that verify cannot decide, each with whether
    /// this comparison accepts it.
    pub fn undecided(&self, image: Digest) -> impl Iterator<Item = (Digest, bool)> {
        let said = self.said.get(&image).into_iter();
        said.flat_map(|said| said.undecided.iter().map(|(id, u)| (*id, u.open.is_none())))
    }

    /// Whether the comparison was asked about every reader of `image`.
    pub fn compared(&self, image: Digest) -> bool {
        self.said.get(&image).is_some_and(|said| said.asked.len() == said.readers)
    }

    /// Whether `reader` was compiled for `image` and the comparison says
    /// `equal`. A command that was not compiled, or a reader that was not
    /// asked about, is no `equal`.
    pub fn same(&self, image: Digest, reader: Digest) -> bool {
        let said = self.said.get(&image).and_then(|said| said.answers.get(&reader));
        matches!(said, Some(Answer::Same(_)))
    }

    /// Notes the movers that stay because of `reader`: those that the
    /// difference names, or all that stay while it is not confirmed.
    pub fn hold(&mut self, reader: Digest, named: bool, movers: impl IntoIterator<Item = Digest>) {
        if let Some(doubt) = self.doubts.get_mut(&reader) {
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
        let mut readers: Vec<_> = observers
            .iter()
            .filter_map(|observer| {
                let doubt = self.doubts.get(&observer.id)?;
                let now = match said.map(|s| (s.asked.contains(&observer.id), s)) {
                    None | Some((false, _)) => "not compared",
                    Some((_, said)) => match said.answers.get(&observer.id) {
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
                        Some(Answer::Refused { .. }) => "refused",
                    },
                };
                let stays = !doubt.named.is_empty() || !doubt.held.is_empty();
                let refused = matches!(now, "refused" | "undecided");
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
            let option = format!("--publish-unconfirmed={}", reader_name(observer, observers));
            let option = (!doubt.refusal.undecided).then_some(option);
            let (named, held) = (doubt.named.len(), doubt.held.len());
            rows.push(json_obj(vec![
                ("observer", Value::Str(observer.id.to_string())),
                ("main", Value::Str(main_of(observer))),
                ("verify", Value::Str(doubt.refusal.verify.into())),
                ("reason", Value::Str(doubt.refusal.why.clone())),
                ("first", doubt.refusal.first.clone().map_or(Value::Null, Value::Str)),
                ("named_movers", json_u64(named as u64)),
                ("held_movers", json_u64(held as u64)),
                ("now", Value::Str(now.into())),
                ("release", option.clone().map_or(Value::Null, Value::Str)),
            ]));
            let all = named + held;
            let end = match option {
                Some(option) if now == "refused" => {
                    format!("nothing is published, {option} publishes it as it is")
                }
                None if matches!(now, "refused" | "undecided") => {
                    "nothing is published; verify cannot decide it, so no option does".to_owned()
                }
                _ if held == 0 => {
                    format!("{named} mover(s) that the difference names stay, now {now}")
                }
                Some(option) => {
                    format!("its price: {all} mover(s) held back, {option} releases them")
                }
                None => format!(
                    "its price: {all} mover(s) held back; verify cannot decide it, so no option releases them"
                ),
            };
            let (main, why) = (main_of(observer), doubt.refusal.text());
            lines.push(format!("not confirmed {main}: {why}; {end}"));
        }
        (Value::Array(rows), lines)
    }

    /// A line for each file whose commands are published although the
    /// comparison refuses them.
    pub fn not_confirmed(&self, image: Digest, observers: &[Observer]) -> Vec<String> {
        let released = self.said.get(&image).map(|said| &said.released);
        let mut mains: BTreeMap<&[u8], u64> = BTreeMap::new();
        for id in released.into_iter().flatten() {
            let main = observers.iter().find(|o| o.id == *id).map(|o| o.main.path.as_slice());
            *mains.entry(main.unwrap_or_default()).or_default() += 1;
        }
        let line = |(main, n): (&[u8], u64)| {
            format!("NOT CONFIRMED: {n} commands, {}", String::from_utf8_lossy(main))
        };
        mains.into_iter().map(line).collect()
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
            ("no_changed_file", said.asked.len() - said.answers.len()),
            ("not_accepted_by_verify", said.readers - said.asked.len()),
            ("not_compiled", not_compiled),
        ])
    }

    /// The counts for the summary, and as a line of the output: those of
    /// `image`, or of the last one if the run ends with none. An image that
    /// changes no file of any reader gets no line.
    pub fn readers(&self, image: Option<Digest>) -> (Value, Option<String>) {
        let image = image.or(self.last);
        let Some(counts) = image.and_then(|image| self.counts(image)) else {
            return (Value::Null, None);
        };
        let [readers, compared, unread, unaccepted, missing] = counts.map(|(_, n)| n);
        let line = format!(
            "compared what is emitted for {compared} of {readers} reader(s); not for {unread} that read no changed file, {unaccepted} that verify does not accept, {missing} not compiled"
        );
        let undecided = || image.into_iter().flat_map(|image| self.undecided(image));
        let accepted = undecided().filter(|(_, covered)| *covered).count();
        // These are parts of `compared`, or were not compiled.
        let answers = image.and_then(|image| self.said.get(&image)).map(|said| &said.answers);
        let further = |a: &&Answer| matches!(a, Answer::Same(s) if !s.further.is_empty());
        let further = answers.into_iter().flat_map(BTreeMap::values).filter(further).count();
        let more = [
            ("undecided", undecided().count()),
            ("accepted_undecided", accepted),
            ("further_places_possible", further),
        ];
        let fields = counts.into_iter().chain(more).map(|(name, n)| (name, json_u64(n as u64)));
        let mut line = line;
        if accepted > 0 {
            line.push_str(&format!("; it decides {accepted} that verify cannot decide"));
        }
        if further > 0 {
            line.push_str(&format!(
                "; for {further} of them the front end may not list every place of a row that differs"
            ));
        }
        (json_obj(fields.collect()), (unread < readers).then_some(line))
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
        Value::Array(rows.collect())
    }
}

/// The equal rows that verify could not decide, and what the comparison lacks
/// to accept their reader.
fn undecided_json(undecided: &Undecided) -> Value {
    let Undecided { rows, causes, open } = undecided;
    let causes = causes.iter().map(|(cause, n)| (cause.clone(), json_u64(*n)));
    json_obj(vec![
        ("rows", json_u64(*rows)),
        ("causes", Value::Object(causes.collect())),
        ("accepted", Value::Bool(open.is_none())),
        ("reason", open.clone().map_or(Value::Null, Value::Str)),
    ])
}

fn same_json(same: &Same) -> Vec<(&'static str, Value)> {
    let text = |((a, b), changed): (&(String, String), &Changed), paired: bool| {
        let mut fields = vec![
            ("before", Value::Str(a.clone())),
            ("after", Value::Str(b.clone())),
            ("uses", json_u64(changed.uses)),
        ];
        let lengths = changed.lengths.iter();
        let lengths: Vec<_> =
            lengths.map(|&(a, b)| Value::Array(vec![json_u64(a), json_u64(b)])).collect();
        if !lengths.is_empty() {
            fields.push(("lengths", Value::Array(lengths)));
        }
        if !paired {
            let how = "a changed stringized argument that verify accepts in the same function";
            fields.push(("note", Value::Str(how.into())));
        }
        json_obj(fields)
    };
    let texts = same.texts.iter().map(|t| text(t, true));
    let texts = texts.chain(same.unpaired.iter().map(|t| text(t, false))).collect();
    let library = same.library.as_ref().map(|l| Value::Str(l.display().to_string()));
    vec![
        ("result", Value::Str("equal".into())),
        ("compiler", Value::Str(same.compiler.clone())),
        ("version", Value::Str(same.version.clone())),
        ("library", library.unwrap_or(Value::Null)),
        ("entities", json_u64(same.entities)),
        ("moved_entities", json_u64(same.moved)),
        ("texts", Value::Array(texts)),
        ("further_places_possible", Value::Array(same.further.iter().cloned().map(Value::Str).collect())),
    ]
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// An answer: `equal`, `no compiler`, or a refusal.
    pub fn said(what: &str) -> Answer {
        match what {
            "equal" => Answer::Same(Same { version: "a compiler 1.0".into(), ..Same::default() }),
            "no compiler" => Answer::NotCompiled { compiler: "/no/c++".into() },
            why => Answer::Refused { why: why.into(), first: None, movers: BTreeSet::new() },
        }
    }

    /// An `equal` in which `moved` entities are written with a moved name.
    pub fn same(moved: u64, trusted: Option<&str>) -> Answer {
        Answer::Same(Same { moved, trusted: trusted.map(str::to_owned), ..Same::default() })
    }

    pub fn covered(reader: Digest) -> Covered {
        Covered::of(reader, &same(1, None)).unwrap()
    }

    /// Accepts the undecided `reader` of an image by `answer`, as
    /// [`Second::compare`] does, and notes the answer.
    pub fn decide(images: &mut Images, image: Digest, reader: Digest, answer: Answer) {
        images.forget(image, [reader]);
        let open = Covered::of(reader, &answer).err();
        let undecided = Undecided { rows: 1, causes: BTreeMap::new(), open };
        images.said.entry(image).or_default().undecided.insert(reader, undecided);
        images.add(image, 1, [reader], [(reader, answer)].into());
    }

    /// WP-794: only a real comparison of something that moved, with nothing
    /// taken on trust, decides a reader that verify cannot.
    #[test]
    fn wp794_only_a_full_comparison_decides_a_reader() {
        let reader = Digest([1; 32]);
        let open = |answer| Covered::of(reader, &answer).map(|c| c.reader()).err();
        assert_eq!(open(same(1, None)), None);
        for (answer, part) in [
            (same(0, None), "nothing that is written with a moved name"),
            (same(3, Some("a length")), "on trust: a length"),
            (said("no compiler"), "/no/c++ is not on this machine"),
            (said("it differs"), "it differs"),
        ] {
            let why = open(answer).unwrap();
            assert!(why.contains(part), "{why}");
        }
    }

    /// WP-794: a reader that verify cannot decide is named with the reason,
    /// and with no option that would release it.
    #[test]
    fn wp794_no_option_releases_an_undecided_reader() {
        let (image, id) = (Digest([9; 32]), Digest([1; 32]));
        let main = slip_model::FileRef { path: b"a.cpp".to_vec(), size: 0, content: image };
        let command = slip_model::Command { directory: vec![], argv: vec![], env: vec![] };
        let language = slip_model::Language::Cxx;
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
            decide(&mut images, image, id, same(1, None));
            let (_, lines) = images.unconfirmed(Some(image), true, &readers);
            assert_eq!(lines.is_empty(), held == 0, "{lines:?}");
            assert!(lines.iter().all(|line| line.contains("so no option releases them")));
            let (counts, line) = images.readers(Some(image));
            assert_eq!(counts.get("accepted_undecided"), Some(&json_u64(1)));
            assert!(line.unwrap().ends_with("; it decides 1 that verify cannot decide"));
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
        assert!(images.readers(Some(image)).1.is_some());
        // Everything stayed: the counts are in the summary, and no line.
        images.add(id(7), 2, [1, 2].map(id), BTreeMap::new());
        let (counts, line) = images.readers(Some(id(7)));
        assert_eq!(counts.get("no_changed_file"), Some(&json_u64(2)));
        assert_eq!(line, None);
        // The same for a run that ends without an image: the last one counts.
        assert_eq!(images.readers(None), (counts, None));
    }
}
