//! The comparison of what is emitted as the second judge of a ladder run
//! (`spec/landed/migrate/WP-713.md` §1, §7 and §8): which readers it is
//! asked about, the entities of each, and what it said of each image.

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
use slip_model::migrate::{FACT_KIND_OWNERSHIP, FactBlob, OwnershipFact, local_unit_key};
use slip_model::overlay::Overlay;
use slip_model::transform::Ownership;
use slip_model::{Digest, Observer, Phase, Shard};
use slip_spelling::real_path;
use slip_verify::run::migration::MigrationReport;

use super::super::emitted::{
    Answer, ByOrder, Commands, Cover, Judge, Outside, Reader, Rest, Rule, Same, build,
};
use super::super::symbols::Compilers;
use super::MigrateRunArgs;
use super::judge::{Basis, FIRST_JUDGE_ROUND};
use super::outside::{self, Held, Rows};
use super::publication::Verdict;
use super::{Failure, Result, Value, commands, json_obj, json_u64};

/// What the comparison said of one image, when it was asked about all readers
/// of the run the last time.
#[derive(Debug, Default)]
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
    /// The commands that the front end does not take and that may read a file
    /// which the image changes.
    outside: Vec<Held>,
}

/// Why a reader has no answer when it is asked about alone.
const NOT_IN_THE_WHOLE: &str = "the question about all readers did not have this reader";

/// What the comparison said of each image it was asked about.
#[derive(Debug, Default)]
pub(super) struct Images {
    /// The image that was asked about last.
    last: Option<Digest>,
    said: BTreeMap<Digest, Said>,
    /// The readers that it refused in some image, and what stays for them.
    doubts: BTreeMap<Digest, Doubt>,
    /// The commands that the front end does not take.
    pub outside: Rows,
    /// The databases that are not what they were for the plan.
    pub databases_changed: Vec<String>,
    /// The parts of the commands that were asked about pairs by order the last
    /// time. A reader that is refused makes names stay, and the image that the
    /// run ends with has no such pair then.
    commands: Option<Cover>,
    /// What was compiled for the pairs by order alone.
    rest: Rest,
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
    /// `reader`, and by all of the run for one that moves nothing there.
    fn named(
        &self,
        reader: Digest,
        keys: &BTreeSet<Digest>,
        moving: &BTreeSet<Digest>,
    ) -> BTreeSet<Digest> {
        let moves = |row: &&Row| keys.contains(&row.key) && moving.contains(&row.unit);
        let own = self.observers.get(&reader).into_iter().flatten();
        let own: Vec<&Row> = own.flat_map(|rows| rows.iter()).filter(moves).collect();
        let found: BTreeSet<Digest> = own.iter().map(|row| row.key).collect();
        let all = self.files.values().flat_map(|rows| rows.iter()).filter(moves);
        let others = all.filter(|row| !found.contains(&row.key));
        own.iter().copied().chain(others).map(|row| row.unit).collect()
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
    /// The changed files that its compiler reads and the front end does not.
    pub unlisted: BTreeSet<Vec<u8>>,
    /// What other commands emit is part of the reason.
    pub together: bool,
    /// How verify accepts the reader.
    verify: &'static str,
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
    ownership: Ownership,
    entities: Entities,
    released: BTreeSet<Digest>,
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
    (readers, all): (&[Observer], &Commands),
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
    Judge::with(dir, readers, all, &args.compilers, pool, limits, budget, &mut say)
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

impl Second {
    pub fn new(
        judge: Judge,
        ownership: &Ownership,
        entities: Entities,
        released: BTreeSet<Digest>,
    ) -> Self {
        Self { judge, ownership: ownership.clone(), entities, released }
    }

    /// Asks about the readers of an image that moves the units `movers`,
    /// apart from `refused`, those that verify does not accept, and refuses
    /// in `verdict` those whose comparison does not say `equal`. The level at
    /// which verify accepts a reader is not asked: a strict answer is
    /// compared too. A pass that edits the image of an earlier one is not
    /// asked about: the last gate compares the flat image with the original
    /// source.
    ///
    /// Only the question about all the readers of a run is put to the
    /// compilers. What one emits can hold another back, so a question about
    /// fewer gets what that one said of them, and changes no count of it
    /// (WP-862 §2).
    pub fn compare(
        &self,
        images: &mut Images,
        basis: &Basis<'_>,
        (id, overlay, movers): (Digest, &Overlay, &BTreeSet<Digest>),
        inputs: &BTreeMap<Digest, BTreeSet<Vec<u8>>>,
        round: u64,
        (checked, refused, verdict): (&MigrationReport, &BTreeSet<Digest>, &mut Verdict),
    ) -> Result<()> {
        // Only for its cost: a doubt here could hold units back, not publish more.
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
        if basis.selected.len() < basis.selection.len() {
            let answers = readers.iter().map(|r| r.observer.id);
            let answers = answers.filter_map(|r| Some((r, images.answer_again(id, r)?))).collect();
            self.refuse(
                images,
                basis,
                (id, movers),
                (&readers, &changed),
                &answers,
                (checked, verdict),
            );
            return Ok(());
        }
        let near = |reader: &Observer, files: &BTreeSet<PathBuf>| self.near(reader, files);
        let (store, plan) = (basis.store, basis.plan_id);
        // The walk of the source that verify compared the image with.
        let of_source = basis.pass.map_or(FIRST_JUDGE_ROUND, |_| super::pre_lane(basis.round));
        let proposed = Mutex::new(BTreeMap::new());
        let known = |observer: &Observer| {
            let (image, _) = shard(store, (&plan, Phase::Verify, round), observer)?;
            let (source, id) = shard(store, (&plan, Phase::Map, of_source), observer)?;
            let sides = crate::symbols::sides(store, (&source, id), &image)?;
            let count = |name: &str| source.counters.iter().find(|c| c.name == name);
            let rows = [NOT_ASKED, UNLISTED].map(|name| count(name).map_or(0, |c| c.value));
            proposed.lock().unwrap_or_else(PoisonError::into_inner).insert(observer.id, rows);
            sides.ok_or_else(|| {
                "the front end's symbols of the source and of the image are not there".to_owned()
            })
        };
        let (answers, by_order) = self
            .judge
            .compare(&readers, &changed, &near, &known)
            .map_err(|e| Failure::Input(format!("migrate run: {e}")))?;
        if process::shutting_down() {
            return Err(Failure::Interrupted);
        }
        images.rest = self.judge.rest();
        let asked = readers.iter().map(|r| r.observer.id);
        let said = Said {
            readers: basis.selection.len(),
            asked: asked.collect(),
            answers: answers.clone(),
            proposed: proposed.into_inner().unwrap_or_else(PoisonError::into_inner),
            by_order,
            released: BTreeSet::new(),
            outside: images.outside.held(&changed),
        };
        images.add(id, said);
        self.refuse(
            images,
            basis,
            (id, movers),
            (&readers, &changed),
            &answers,
            (checked, verdict),
        );
        Ok(())
    }

    /// Refuses in `verdict` the readers of `image` that `answers` refuses.
    fn refuse(
        &self,
        images: &mut Images,
        basis: &Basis<'_>,
        (image, movers): (Digest, &BTreeSet<Digest>),
        (readers, changed): (&[Reader<'_>], &BTreeMap<PathBuf, Vec<u8>>),
        answers: &BTreeMap<Digest, Answer>,
        (checked, verdict): (&MigrationReport, &mut Verdict),
    ) {
        for (observer, answer) in answers {
            let Answer::Refused { why, first, movers: keys, together } = answer else { continue };
            if self.released.contains(observer) {
                images.said.entry(image).or_default().released.insert(*observer);
                continue;
            }
            let main = basis.selected.iter().find(|o| o.id == *observer).map(|o| &o.main.path);
            let movers = self.entities.named(*observer, keys, movers);
            let unlisted = self.unlisted(*observer, readers, changed);
            let level = checked.observers.iter().find(|o| o.observer == *observer);
            let verify = level.map_or("", |o| o.tier.name());
            let (why, first) = (why.clone(), first.clone());
            let refusal = Refusal { why, first, movers, unlisted, together: *together, verify };
            images
                .doubts
                .entry(*observer)
                .or_insert_with(|| Doubt { refusal: refusal.clone(), ..Doubt::default() });
            verdict.unaccepted.insert(*observer);
            verdict.held_back_by.add(*observer, main.map_or(&[], |m| m.as_slice()), &refusal);
            verdict.emitted.insert(*observer, refusal);
        }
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

impl Images {
    /// Notes what one question about all readers says of `image`. It takes the
    /// place of an earlier one: each answer holds for the readers that were
    /// asked together, so two questions do not add up to one.
    fn add(&mut self, image: Digest, said: Said) {
        self.last = Some(image);
        if let Some(commands) = &said.by_order.commands {
            self.commands = Some(commands.clone());
        }
        self.said.insert(image, said);
    }

    /// The answer about `reader` that the question about all readers gave, for
    /// one about it alone. `None`: it reads nothing that the image changes.
    fn answer_again(&self, image: Digest, reader: Digest) -> Option<Answer> {
        match self.said.get(&image) {
            Some(said) if said.asked.contains(&reader) => said.answers.get(&reader).cloned(),
            _ => Some(Answer::Refused {
                why: NOT_IN_THE_WHOLE.into(),
                first: None,
                movers: BTreeSet::new(),
                together: true,
            }),
        }
    }

    /// Whether one question had every reader of `image`, and every command of
    /// the database if an answer rests on a pair by order.
    pub fn compared(&self, image: Digest) -> bool {
        self.said.get(&image).is_some_and(|said| {
            let commands = said.by_order.commands.as_ref();
            said.asked.len() == said.readers && commands.is_none_or(|c| c.not_judged == 0)
        })
    }

    fn held(&self, image: Option<Digest>) -> &[Held] {
        image.and_then(|image| self.said.get(&image)).map_or(&[], |said| &said.outside)
    }

    /// Whether no command that the front end does not take holds `image`.
    pub fn outside_passes(&self, image: Digest) -> bool {
        self.outside.passes(self.held(Some(image)))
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
                        Some(Answer::Same(_)) => "equal",
                        Some(Answer::NotCompiled { .. }) => "not compiled",
                        Some(Answer::Refused { .. }) => "refused",
                    },
                };
                let stays = !doubt.named.is_empty() || !doubt.held.is_empty();
                (stays || !published && now == "refused").then_some((observer, doubt, now))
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
            let option = format!(
                "--publish-unconfirmed={}",
                reader_name(observer, observers, &self.outside)
            );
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
                ("release", Value::Str(option.clone())),
            ]));
            let end = if now == "refused" {
                format!("nothing is published, {option} publishes it as it is")
            } else if held == 0 {
                format!("{named} mover(s) that the difference names stay, now {now}")
            } else {
                format!("its price: {} mover(s) held back, {option} releases them", named + held)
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
        let mut fields = counts.map(|(name, n)| (name, json_u64(n as u64))).to_vec();
        let (by, [of_classes, unlisted]) = self.proposed(image);
        let without = json_obj(vec![
            ("readers", json_u64(by as u64)),
            ("not_asked", json_u64(of_classes)),
            ("not_listed", json_u64(unlisted)),
        ]);
        fields.push(("proposed_without_row", without));
        fields.push(("paired_by_order", self.by_order(image)));
        fields.push(("compiled_for_pairs", self.compiled_for_pairs()));
        let changed = self.databases_changed.iter().cloned().map(Value::Str);
        fields.push(("databases_changed", Value::Array(changed.collect())));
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
        let mut named_by: BTreeMap<&str, u64> = BTreeMap::new();
        for (name, n) in self.said.values().flat_map(|said| &said.by_order.named_by) {
            *named_by.entry(name).or_default() += n;
        }
        let first = self.said.values().filter_map(|said| said.by_order.named_first.as_ref()).min();
        let mut named_by: Vec<_> =
            named_by.into_iter().map(|(name, n)| (name, json_u64(n))).collect();
        named_by.extend(first.map(|first| ("first", Value::Str(first.clone()))));
        json_obj(vec![
            ("pairs", json_u64(pairs)),
            ("refused", json_obj(rules)),
            ("undefined_named_by", json_obj(named_by)),
            ("named_not_in_text", json_u64(in_vain)),
            ("commands", self.commands.as_ref().map_or(Value::Null, cover)),
        ])
    }

    /// The commands of the run that were compiled only to see which symbols
    /// they have, and those that give no text.
    fn compiled_for_pairs(&self) -> Value {
        let silent = self.rest.silent.iter().map(|((main, id), none)| {
            json_obj(vec![
                ("main", Value::Str(main.clone())),
                ("command", Value::Str(id.to_string())),
                ("kind", Value::Str(none.kind.name().into())),
                ("reason", Value::Str(none.why.clone())),
            ])
        });
        let cpu = self.rest.cpu.map_or(Value::Null, |t| Value::Float(t.as_secs_f64()));
        json_obj(vec![
            ("commands", json_u64(self.rest.compiled)),
            ("read_as_written", json_u64(self.rest.as_written)),
            ("compiler_cpu_seconds", cpu),
            ("without_text", Value::Array(silent.collect())),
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

    /// The commands that the front end does not take, for the summary.
    pub fn outside_json(&self, image: Option<Digest>) -> Value {
        self.outside.json(self.held(image.or(self.last)))
    }

    /// What the comparison said of `image`, for the summary.
    pub fn json(&self, image: Digest, observers: &[Observer]) -> Value {
        let Some(Said { answers, released, .. }) = self.said.get(&image) else {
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
            json_obj(fields)
        });
        Value::Array(rows.collect())
    }
}

/// The parts of the entries of the database, which add up to the first number.
fn cover(of: &Cover) -> Value {
    let without = of.without_text.iter().map(|(kind, n)| (kind.name(), json_u64(*n)));
    json_obj(vec![
        ("entries", json_u64(of.entries)),
        ("compared", json_u64(of.compared)),
        ("noted_from_one_text", json_u64(of.noted)),
        ("no_object", json_u64(of.no_object)),
        ("without_text", json_obj(without.collect())),
        ("not_judged", json_u64(of.not_judged)),
        ("adds_up", Value::Bool(of.adds_up())),
    ])
}

fn same_json(same: &Same) -> Vec<(&'static str, Value)> {
    let type_name = |(a, b): &(String, String)| {
        json_obj(vec![("before", Value::Str(a.clone())), ("after", Value::Str(b.clone()))])
    };
    let type_names = same.type_names.iter().map(type_name).collect();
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
    ]
}

#[cfg(test)]
pub(super) mod tests {
    use slip_exec::store::Access;
    use slip_model::{Command, FileRef, Language, Origin};

    use super::*;

    /// An answer: `equal`, `no compiler`, or a refusal.
    pub fn said(what: &str) -> Answer {
        match what {
            "equal" => Answer::Same(Same { version: "a compiler 1.0".into(), ..Same::default() }),
            "no compiler" => Answer::NotCompiled { compiler: "/no/c++".into() },
            why => Answer::Refused {
                why: why.into(),
                first: None,
                movers: BTreeSet::new(),
                together: false,
            },
        }
    }

    impl Images {
        /// One question about all of `readers` readers that had `asked`.
        pub fn tell(
            &mut self,
            image: Digest,
            readers: usize,
            asked: impl IntoIterator<Item = Digest>,
            answers: BTreeMap<Digest, Answer>,
        ) {
            let asked = asked.into_iter().collect();
            self.add(image, Said { readers, asked, answers, ..Said::default() });
        }
    }

    fn observer() -> Observer {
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
        images.tell(image, 4, answers.keys().copied().collect::<Vec<_>>(), answers);
        assert_eq!(images.not_compiled(image), ["NOT COMPILED: 2 commands, /no/c++"]);
        assert!(images.not_compiled(Digest([8; 32])).is_empty());
    }

    /// WP-713 §9: every reader of the run is in one part, by the last question
    /// about all of them.
    #[test]
    fn wp713_the_parts_of_the_readers_add_up() {
        let image = Digest([9; 32]);
        let id = |n| Digest([n; 32]);
        let mut images = Images::default();
        let first = [(id(1), said("equal")), (id(2), said("no compiler"))].into();
        images.tell(image, 5, [1, 2, 3].map(id), first);
        images.tell(image, 5, [1, 4].map(id), [(id(1), said("no"))].into());
        let counts = images.counts(image).unwrap();
        assert_eq!(counts.map(|(_, n)| n), [5, 1, 1, 3, 0]);
        assert!(images.counts(id(8)).is_none());
        assert!(images.readers(Some(image)).1.is_some());
        // Everything stayed: the counts are in the summary, and no line.
        images.tell(id(7), 2, [1, 2].map(id), BTreeMap::new());
        let (counts, line) = images.readers(Some(id(7)));
        assert_eq!(counts.get("no_changed_file"), Some(&json_u64(2)));
        assert_eq!(line, None);
        // The same for a run that ends without an image: the last one counts.
        assert_eq!(images.readers(None), (counts, None));
    }

    /// WP-862 §2: what one question about all readers left out is not made up
    /// by another one, whose answers rest on other readers. The commands of
    /// the database are asked of it too, if it had a pair by order.
    #[test]
    fn wp862_one_question_has_to_have_every_reader() {
        let [image, a, b, c] = [9, 1, 2, 3].map(|n| Digest([n; 32]));
        let equal = |of: &[Digest]| of.iter().map(|id| (*id, said("equal"))).collect();
        let mut images = Images::default();
        images.tell(image, 3, [a, b], equal(&[a, b]));
        assert!(!images.compared(image));
        images.tell(image, 3, [b, c], equal(&[b, c]));
        assert!(!images.compared(image) && !images.same(image, a) && images.same(image, c));
        for (not_judged, compared) in [(0, true), (1, false)] {
            let commands =
                Cover { entries: 3 + not_judged, compared: 3, not_judged, ..Cover::default() };
            assert!(commands.adds_up());
            let by_order = ByOrder { commands: Some(commands), ..ByOrder::default() };
            let (asked, answers) = ([a, b, c].into(), equal(&[a, b, c]));
            images.add(image, Said { readers: 3, asked, answers, by_order, ..Said::default() });
            assert_eq!(images.compared(image), compared);
        }
        images.tell(image, 3, [a, b, c], equal(&[a, b, c]));
        assert!(images.compared(image));
    }

    /// WP-862 §2: a question about one reader gets what the one about all said
    /// of it. One that this did not have is refused.
    #[test]
    fn wp862_a_reader_the_whole_question_did_not_have_is_refused_alone() {
        let [image, same, unread, late] = [9, 1, 2, 3].map(|n| Digest([n; 32]));
        let mut images = Images::default();
        let not_there = |images: &Images, reader| {
            let Some(Answer::Refused { why, .. }) = images.answer_again(image, reader) else {
                return false;
            };
            why == "the question about all readers did not have this reader"
        };
        assert!(not_there(&images, same));
        images.tell(image, 3, [same, unread], [(same, said("equal"))].into());
        assert_eq!(images.answer_again(image, same), Some(said("equal")));
        assert_eq!(images.answer_again(image, unread), None);
        assert!(not_there(&images, late));
    }
}
