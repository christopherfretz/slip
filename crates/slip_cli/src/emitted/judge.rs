//! The comparison for the readers of an image, each with its own compiler
//! (`spec/landed/migrate/WP-713.md` §1, §4 and §6 to §8).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use slip_exec::jobserver::Pool;
use slip_exec::process::Limits;
use slip_exec::progress;
use slip_exec::worker::children_cpu_ns;
use slip_kiln::toolchain::{CompilerDoubt, cxx_library};
use slip_model::hash::content_digest;
use slip_model::wire::Encoder;
use slip_model::{Command, Digest, Observer};
use slip_spelling::real_path;

use super::build::{
    Builder, Compiler, Family, NoSide, OfImage, Side, find_program, library, said_by_name,
};
use super::compare::{Comparison, Slot, Text, Verdict, compare_symbols, from_difference};
use super::identity::{Pair, Symbols, conflicts};
use super::order::{ByOrder, Own, Rule, Seen, blamed, forget_refuted, named_in_vain, unconfirmed};
use super::printed::{Laid, Open, Spaces, of_spaces, of_texts};
use super::{AcceptedTexts, Arguments, Nameless, Sides, SymbolList};

/// A reader of [`Judge::compare_each`]: what the front end read for it, and
/// what the front end or its compiler read.
type Compiled<'a> = (&'a Reader<'a>, &'a BTreeSet<PathBuf>, BTreeSet<PathBuf>);

/// What the command line says of compilers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Compilers {
    /// `--compiler <as written>=<path>`.
    pub named: BTreeMap<Vec<u8>, PathBuf>,
    /// `--allow-not-compiled=<compiler>`, as written.
    pub not_compiled: BTreeSet<Vec<u8>>,
    /// `--allow-not-asked=<compiler>`, as written: its commands that the
    /// front end does not take need not say what they read.
    pub not_asked: BTreeSet<Vec<u8>>,
}

/// Gives the front end's symbols of a command's source and image.
pub(crate) type Record<'a> = dyn Fn(&Observer) -> Result<Sides, String> + Sync + 'a;

/// A command of the database that the front end does not take.
#[derive(Clone, Debug)]
pub(crate) struct Outside {
    /// Its main file, by its real path if it is there.
    pub main: Vec<u8>,
    /// Without what only launches the compiler. An error is why the entry of
    /// the database has no command.
    pub command: Result<Command, String>,
}

/// What the compiler of an [`Outside`] says that it reads of the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Reads(BTreeSet<PathBuf>),
    /// It is not on the machine, as the command line allows.
    NotCompiled,
    /// It does not say it, and why.
    Silent(String),
}

/// One reader of an image.
#[derive(Debug)]
pub(crate) struct Reader<'a> {
    pub observer: &'a Observer,
    /// The files the front end read for it in the image; `None` if it does
    /// not say.
    pub inputs: Option<BTreeSet<PathBuf>>,
}

/// Where the runs of one reader's two texts lead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// Both sides emit the same.
    Same(Same),
    /// Nothing was compared, as the command line allows for this compiler.
    NotCompiled { compiler: String },
    /// The image is not to be published: why, and the first name if there
    /// is one. `movers` are the entities it is about, if the comparison names
    /// any, moved or not, and `nameless` what it is about besides. `differs`: the
    /// two sides are not the same. Otherwise there was no comparison, as for a
    /// command that does not compile or a symbol without a name, and nothing is
    /// known. `failed`: the compiler gave no text for a side. `strings`: the
    /// command's own compiler emits the same code, and the texts of string constants
    /// alone differ.
    Refused {
        why: String,
        first: Option<String>,
        movers: BTreeSet<Digest>,
        nameless: Nameless,
        /// What a report names.
        symbols: SymbolList,
        differs: bool,
        /// The first error line of the compiler, where it rejects the image.
        rejected: Option<String>,
        failed: bool,
        strings: bool,
    },
}

impl Answer {
    /// What a comparison of two texts refuses.
    fn compared(
        why: String,
        first: String,
        (movers, nameless): (BTreeSet<Digest>, Nameless),
        symbols: SymbolList,
        differs: bool,
    ) -> Self {
        let (first, rejected) = (Some(first), None);
        let (failed, strings) = (false, false);
        Self::Refused { why, first, movers, nameless, symbols, differs, rejected, failed, strings }
    }
}

/// What a comparison that found no difference covers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Same {
    pub compiler: String,
    pub version: String,
    /// For another compiler than the command's own, or one that may be
    /// another: `<as written> by <path> (<version>)`.
    pub instead: Option<String>,
    pub entities: u64,
    /// Entities that hold a name that moved.
    pub moved: u64,
    /// How many of the files that the image changes its compile read there
    /// ([`read_of_image`]).
    pub image_files: u64,
    pub library: Option<PathBuf>,
    /// The names of types that the program can read, before and now.
    pub type_names: BTreeSet<(String, String)>,
    /// The texts of string constants that changed, before and now. Verify
    /// accepted each as a printed macro argument.
    pub texts: Vec<Printed>,
}

/// A changed text that is accepted as a printed macro argument.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(Default))]
pub(crate) struct Printed {
    /// For a report, from a little before the first difference on.
    pub before: String,
    pub after: String,
    pair: Option<(Digest, Digest)>,
    /// Files of the source and their lines, from 1, with the printed arguments
    /// of the definitions that verify accepted this text in ([`Arguments`]).
    pub arguments: BTreeMap<PathBuf, BTreeSet<u64>>,
}

impl Printed {
    fn of(text: Text) -> Self {
        let Text { before, after, digests, .. } = text;
        Self { before, after, pair: digests.ok(), arguments: BTreeMap::new() }
    }

    /// Looks up where the arguments of `texts` are. This is for the report and
    /// decides nothing, so a file that cannot be read is left out.
    fn locate(texts: &mut [Self], arguments: &Arguments) {
        // By file the offsets behind which a line begins.
        let mut files: BTreeMap<PathBuf, Vec<u64>> = BTreeMap::new();
        for text in texts {
            for gap in text.pair.and_then(|pair| arguments.get(&pair)).into_iter().flatten() {
                let path = PathBuf::from(OsStr::from_bytes(&gap.path));
                if !files.contains_key(&path) {
                    let Ok(bytes) = fs::read(&path) else { continue };
                    let ends = bytes.iter().zip(0..).filter(|(byte, _)| **byte == b'\n');
                    files.insert(path.clone(), ends.map(|(_, at)| at).collect());
                }
                let line = files[&path].partition_point(|end| *end < gap.offset) as u64 + 1;
                text.arguments.entry(path).or_default().insert(line);
            }
        }
    }
}

/// What a comparison comes to.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Settled {
    Said(Answer),
    /// Only texts changed, and verify accepted each pair of them. Whether they are
    /// the printed arguments that it accepted is open.
    Texts(Box<Changed>),
}

/// The changed texts of a reader.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Changed {
    slots: Vec<Slot>,
    movers: BTreeSet<Digest>,
    symbols: BTreeSet<String>,
    /// The answer if they are accepted.
    same: Same,
}

impl Changed {
    fn refuse(&self, slot: &Slot, open: &str) -> Answer {
        Self::refused(self.movers.clone(), &self.symbols, slot, open, &self.same)
    }

    /// The refusal for the text of `slot`, which is not accepted for the reason
    /// `open`. `symbols` are all that have a changed text, and `same` says which
    /// compiler found that only texts changed.
    fn refused(
        movers: BTreeSet<Digest>,
        symbols: &BTreeSet<String>,
        slot: &Slot,
        open: &str,
        same: &Same,
    ) -> Answer {
        let (before, after) = from_difference(&slot.before, &slot.after);
        Self::refused_text((movers, symbols), &slot.place.entity, [&before, &after], open, same)
    }

    /// The same for a text that `user` uses first.
    fn refused_text(
        (movers, symbols): (BTreeSet<Digest>, &BTreeSet<String>),
        user: &str,
        [before, after]: [&str; 2],
        open: &str,
        same: &Same,
    ) -> Answer {
        let why = format!(
            "a string constant changed, \"{before}\" -> \"{after}\", and a changed text is not \
             accepted yet: {open}"
        );
        // A definition without a label has a name in brackets.
        let first = Some(user.to_owned()).filter(|entity| !entity.starts_with('('));
        let symbols = SymbolList::of(symbols, user, true);
        let (nameless, rejected) = (Nameless::new(), None);
        let (differs, failed, strings) = (true, false, same.instead.is_none());
        Answer::Refused {
            why,
            first,
            movers,
            nameless,
            symbols,
            differs,
            rejected,
            failed,
            strings,
        }
    }
}

/// What `found` comes to. `same` names the compiler, and `accepted` has the texts
/// that verify accepted for this reader and this image.
pub(super) fn settle(found: Comparison, same: Same, accepted: &AcceptedTexts) -> Settled {
    let lost = found.without_slot().cloned();
    let (entities, moved, type_names) = (found.entities, found.moved, found.type_names);
    let same = Same { entities, moved, type_names, ..same };
    let (why, first, near, symbols, differs) = match found.verdict {
        Verdict::Equal => return Settled::Said(Answer::Same(same)),
        Verdict::Strings { texts, movers, symbols } => {
            if let Err((open, slot)) = of_texts(&found.slots, accepted) {
                return Settled::Said(Changed::refused(movers, &symbols, slot, open.why(), &same));
            }
            if let Some(text) = lost {
                let user = text.user.as_deref().unwrap_or("(no label)");
                let texts = [&*text.before, &*text.after];
                return Settled::Said(Changed::refused_text(
                    (movers, &symbols),
                    user,
                    texts,
                    Open::NoSlot.why(),
                    &same,
                ));
            }
            let same = Same { texts: texts.into_iter().map(Printed::of).collect(), ..same };
            let slots = found.slots;
            return Settled::Texts(Box::new(Changed { slots, movers, symbols, same }));
        }
        Verdict::Differs { first, why, movers, symbols } => {
            (format!("{DIFFERS}: {why}"), first, (movers, Nameless::new()), symbols, true)
        }
        Verdict::NoAnswer { first, why, movers, nameless, symbols } => {
            (format!("{NO_ANSWER}: {why}"), first, (movers, nameless), symbols, false)
        }
    };
    let symbols = SymbolList::of(&symbols, &first, differs);
    Settled::Said(Answer::compared(why, first, near, symbols, differs))
}

/// How a refusal begins for two sides that are not the same.
const DIFFERS: &str = "the compiler emits something else";

/// The files that a compile read, as one value.
fn files_read(side: &Side) -> Digest {
    let mut e = Encoder::new();
    for path in side.read.keys() {
        e.bytes(path.as_os_str().as_bytes());
    }
    content_digest(e.as_bytes())
}

/// How a refusal begins that is about what the comparison cannot say.
const NO_ANSWER: &str = "what the compiler emits cannot be compared";

fn refused(no: impl Into<NoSide>) -> Answer {
    let (first, movers, nameless, symbols) = Default::default();
    let NoSide { why, rejected, failed } = no.into();
    let (differs, strings) = (false, false);
    Answer::Refused { why, first, movers, nameless, symbols, differs, rejected, failed, strings }
}

/// What the log of a run says of an answer.
fn outcome(answer: &Answer) -> String {
    match answer {
        Answer::Same(_) => "equal".to_owned(),
        Answer::NotCompiled { .. } => "not compiled".to_owned(),
        Answer::Refused { why, differs: true, .. } => format!("differs: {why}"),
        Answer::Refused { why, .. } => format!("not compared: {why}"),
    }
}

fn not_compiled(observer: &Observer) -> Answer {
    Answer::NotCompiled { compiler: shown(&named(observer).0) }
}

/// How the program of a command was found.
#[derive(Clone, Debug)]
enum Found {
    Here(Compiler),
    /// This one instead, which is not known to be the same.
    Instead(Compiler),
    /// Not on this machine, or it does not run.
    Missing,
}

/// See [`Judge::reads`].
type ReadList = Result<Option<Arc<BTreeSet<PathBuf>>>, String>;

/// The program a command names. One given by a relative path depends on the
/// directory too.
type Named = (Vec<u8>, Option<PathBuf>);

fn named(observer: &Observer) -> Named {
    named_by(&observer.command)
}

fn named_by(command: &Command) -> Named {
    let argv0 = command.argv.first().cloned().unwrap_or_default();
    let relative = argv0.contains(&b'/') && !argv0.starts_with(b"/");
    let directory = Path::new(OsStr::from_bytes(&command.directory));
    (argv0, relative.then(|| directory.to_owned()))
}

/// Whether `other`, which stands in for the compiler written `written`, may
/// be another one, for nothing says that it is not. An error is why it is
/// another: its family or major version is not that of `own`, or, if there is
/// none, not what the name says.
fn stands_in(written: &str, own: Option<&Compiler>, other: &Compiler) -> Result<bool, String> {
    let Some(own) = own else {
        let (family, major) = said_by_name(written.as_bytes());
        if family.is_some_and(|family| other.family != Some(family))
            || major.is_some_and(|major| other.major() != Some(major))
        {
            return Err(format!("the name says another compiler than {}", other.version));
        }
        return Ok(family.is_none() || major.is_none());
    };
    let what = if own.family != other.family {
        "another compiler"
    } else if own.major() != other.major() {
        "another major version"
    } else {
        // Of a family that nobody knows, only the same line is the same.
        return Ok(own.family.is_none() && own.version != other.version);
    };
    Err(format!("{what} than {} ({} and {})", own.program.display(), other.version, own.version))
}

/// Looks up the programs of `commands`. An error is what the user has to
/// decide before the run is worth its time.
///
/// `idle`: nobody asks the compilers of `readers` anything, so they are not looked up.
fn look_up<'a>(
    readers: impl Iterator<Item = &'a Command>,
    outside: impl Iterator<Item = &'a Command>,
    idle: bool,
    options: &Compilers,
    say: &mut dyn FnMut(&str),
) -> Result<BTreeMap<Named, Found>, String> {
    let mut commands: BTreeMap<Named, (u64, bool)> = BTreeMap::new();
    let readers = readers.map(|command| (command, !idle));
    for (command, asked) in readers.chain(outside.map(|command| (command, true))) {
        let (count, any) = commands.entry(named_by(command)).or_default();
        *count += 1;
        *any |= asked;
    }
    for given in options.named.keys().chain(&options.not_compiled) {
        if !commands.keys().any(|(argv0, _)| argv0 == given) {
            return Err(format!("no command names the compiler `{}`", shown(given)));
        }
    }
    let mut compilers = BTreeMap::new();
    let mut missing = Vec::new();
    let asked = commands.into_iter().filter(|(_, (_, asked))| *asked);
    for (name, (commands, _)) in asked {
        let written = shown(&name.0);
        let own = find_program(
            OsStr::from_bytes(&name.0),
            name.1.as_deref().unwrap_or_else(|| Path::new("/")),
        );
        let allowed = options.not_compiled.contains(&name.0);
        let found = match (options.named.get(&name.0), own) {
            (Some(other), own) => {
                let other = Compiler::ask(other.clone())?;
                say(&format!(
                    "`{written}` is run as {} ({})",
                    other.program.display(),
                    other.version
                ));
                let own = own.and_then(|own| Compiler::ask(own).ok());
                if let Some(own) = &own {
                    say(&format!("{} is {}", own.program.display(), own.version));
                }
                match stands_in(&written, own.as_ref(), &other) {
                    Ok(false) => Found::Here(other),
                    Ok(true) => Found::Instead(other),
                    Err(_) if allowed => Found::Instead(other),
                    Err(why) => {
                        return Err(format!(
                            "`--compiler {written}={}`: {why}; `--allow-not-compiled={written}` \
                             takes it",
                            other.program.display()
                        ));
                    }
                }
            }
            (None, own) => match own.map(Compiler::ask) {
                Some(Ok(own)) => Found::Here(own),
                _ if allowed => Found::Missing,
                Some(Err(why)) => return Err(why),
                None => {
                    missing.push(format!("`{written}` ({commands} commands)"));
                    Found::Missing
                }
            },
        };
        match &found {
            Found::Missing if allowed => {
                say(&format!("NOT COMPILED: {commands} commands, {written}"));
            }
            Found::Instead(other) => {
                let instead = instead(&written, other);
                say(&format!("COMPILED BY ANOTHER: {commands} commands, {instead}"));
            }
            _ => {}
        }
        compilers.insert(name, found);
    }
    if !missing.is_empty() {
        return Err(format!(
            "no compiler on this machine for {}: an image is published only when what the \
             compiler of each command emits is the same. `--compiler <as written>=<path>` \
             names the same compiler at another place; `--allow-not-compiled=<as written>` \
             publishes without the comparison for the commands of one compiler",
            missing.join(", ")
        ));
    }
    Ok(compilers)
}

fn instead(written: &str, other: &Compiler) -> String {
    format!("{written} by {} ({})", other.program.display(), other.version)
}

fn shown(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What a [`Judge`] took so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Spent {
    pub elapsed: Duration,
    /// The CPU time of the compilers; `None` where the system does not say it.
    pub compilers: Option<Duration>,
}

#[derive(Debug)]
pub(crate) struct Judge {
    dir: PathBuf,
    builder: Builder,
    compilers: BTreeMap<Named, Found>,
    /// What the compiler of a command said that it reads of the source.
    lists: Mutex<BTreeMap<Digest, ReadList>>,
    spent: Mutex<Spent>,
    pool: Pool,
    /// The memory all compiles together may use, 0 for no limit.
    budget: u64,
}

/// What one compile is taken to need before one was seen, in bytes.
const FIRST_PEAK: u64 = 512 << 20;

impl Judge {
    #[cfg(test)]
    pub fn new(
        dir: PathBuf,
        observers: &[Observer],
        options: &Compilers,
        pool: Pool,
        limits: Limits,
        budget: u64,
        say: &mut dyn FnMut(&str),
    ) -> Result<Self, String> {
        Self::with(dir, (observers, &[]), (options, false), pool, limits, budget, say)
    }

    /// Looks up the compiler of every command, also of those that the front
    /// end does not take. An error is what the user has to decide before the
    /// run is worth its time. `say` gets the lines about programs the command
    /// line speaks of. `idle`: [`Self::compare`] gets no reader in this run, and the
    /// compilers of `observers` need not be there.
    pub fn with(
        dir: PathBuf,
        (observers, outside): (&[Observer], &[Outside]),
        (options, idle): (&Compilers, bool),
        pool: Pool,
        limits: Limits,
        budget: u64,
        say: &mut dyn FnMut(&str),
    ) -> Result<Self, String> {
        let commands = observers.iter().map(|observer| &observer.command);
        let outside = outside.iter().filter_map(|entry| entry.command.as_ref().ok());
        let compilers = look_up(commands, outside, idle, options, say)?;
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let builder = Builder::new(dir.clone(), limits);
        let spent = Spent { elapsed: Duration::ZERO, compilers: Some(Duration::ZERO) };
        let (lists, spent) = (Mutex::default(), Mutex::new(spent));
        Ok(Self { dir, builder, compilers, lists, spent, pool, budget })
    }

    /// What [`Self::ask`] and [`Self::compare`] took so far.
    pub fn spent(&self) -> Spent {
        *self.spent.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Adds what `work` takes. The run has no other children meanwhile that
    /// end: its workers wait for the next job.
    fn timed<T>(&self, work: impl FnOnce() -> T) -> T {
        let (start, before) = (Instant::now(), children_cpu_ns());
        let out = work();
        let compilers = children_cpu_ns().zip(before);
        let mut spent = self.spent.lock().unwrap_or_else(PoisonError::into_inner);
        spent.elapsed += start.elapsed();
        spent.compilers = spent
            .compilers
            .zip(compilers)
            .map(|(all, (now, before))| all + Duration::from_nanos(now.saturating_sub(before)));
        out
    }

    /// The files that the compiler of `observer` reads of the source; `None`
    /// if the command line allows that it is not on the machine. It is asked
    /// once in a run.
    pub fn reads(&self, observer: &Observer) -> ReadList {
        let known = |lists: &BTreeMap<_, _>| lists.get(&observer.id).cloned();
        if let Some(list) = known(&self.lists.lock().unwrap_or_else(PoisonError::into_inner)) {
            return list;
        }
        let list = self.compiler(observer).and_then(|compiler| {
            let read = |compiler| self.builder.reads(&observer.command, compiler).map(Arc::new);
            compiler.map(read).transpose().map_err(|e| format!("the files the compiler reads: {e}"))
        });
        let mut lists = self.lists.lock().unwrap_or_else(PoisonError::into_inner);
        lists.insert(observer.id, list.clone());
        list
    }

    /// Asks the compiler of each of `outside` once which files of the source
    /// it reads, and says how many processes that took.
    pub fn ask(&self, outside: &[Outside]) -> (Vec<Asked>, u64) {
        self.timed(|| self.ask_each(outside))
    }

    fn ask_each(&self, outside: &[Outside]) -> (Vec<Asked>, u64) {
        let runs = AtomicU64::new(0);
        let answers = Mutex::new(BTreeMap::new());
        let items: Vec<_> = outside.iter().enumerate().collect();
        self.each(&items, |(at, entry), _| {
            let asked = match &entry.command {
                Err(why) => Asked::Silent(format!("not asked: {why}")),
                Ok(command) => match self.compiler_of(&named_by(command)) {
                    Err(why) => Asked::Silent(why),
                    Ok(None) => Asked::NotCompiled,
                    Ok(Some(compiler)) => {
                        let (processes, list) = self.builder.asked(command, compiler);
                        runs.fetch_add(processes, Ordering::Relaxed);
                        list.map_or_else(Asked::Silent, Asked::Reads)
                    }
                },
            };
            answers.lock().unwrap_or_else(PoisonError::into_inner).insert(*at, asked);
        });
        let answers = answers.into_inner().unwrap_or_else(PoisonError::into_inner);
        (answers.into_values().collect(), runs.into_inner())
    }

    /// Compares what each of `readers` emits whose compiler reads a file of
    /// `changed`: those are the files the image changes, by their real
    /// paths. The others of `readers` have no answer: the image is not
    /// theirs. The front end's list is enough where it has such a file;
    /// where it has none the compiler is asked, for a branch on one of its
    /// macros can lead it to another file.
    ///
    /// `near` gives the directories that a reader may reach by a relative
    /// path; it is given files too. `known` is asked for each reader that is
    /// compiled. The second part of the answer counts the pairs by order.
    pub fn compare(
        &self,
        readers: &[Reader<'_>],
        changed: &BTreeMap<PathBuf, Vec<u8>>,
        near: &dyn Fn(&Observer, &BTreeSet<PathBuf>) -> BTreeSet<PathBuf>,
        known: &Record<'_>,
    ) -> io::Result<(BTreeMap<Digest, Answer>, ByOrder)> {
        self.timed(|| self.compare_each(readers, changed, near, known))
    }

    #[allow(clippy::too_many_lines)]
    fn compare_each(
        &self,
        readers: &[Reader<'_>],
        changed: &BTreeMap<PathBuf, Vec<u8>>,
        near: &dyn Fn(&Observer, &BTreeSet<PathBuf>) -> BTreeSet<PathBuf>,
        known: &Record<'_>,
    ) -> io::Result<(BTreeMap<Digest, Answer>, ByOrder)> {
        let of_image = |files: &BTreeSet<PathBuf>| changed.keys().any(|f| files.contains(f));
        let answers = Mutex::new(BTreeMap::new());
        let correct = |id, answer| {
            answers.lock().unwrap_or_else(PoisonError::into_inner).insert(id, answer);
        };
        let open: Mutex<Vec<Compiled<'_>>> = Mutex::default();
        progress::next("compiled comparison");
        progress::begin("compiled comparison #", readers.len(), "readers");
        let (jobs, done) = (progress::jobs(), progress::counter());
        let answer = |id, said| {
            done.add();
            correct(id, said);
        };
        self.each(readers, |reader, _| {
            let id = reader.observer.id;
            let Some(inputs) = &reader.inputs else {
                return answer(id, refused("the front end does not say which files it read"));
            };
            let read = if changed.is_empty() || of_image(inputs) {
                None
            } else {
                match self.reads(reader.observer) {
                    Ok(Some(read)) => Some(read).filter(|read| of_image(read)),
                    Ok(None) => return answer(id, not_compiled(reader.observer)),
                    Err(why) => return answer(id, refused(NoSide::of_compiler(why))),
                }
            };
            if read.is_some() || of_image(inputs) {
                let all = read.iter().flat_map(|read| read.iter()).chain(inputs).cloned();
                let all: BTreeSet<PathBuf> = all.collect();
                open.lock().unwrap_or_else(PoisonError::into_inner).push((reader, inputs, all));
            } else {
                done.add();
            }
        });
        let open = open.into_inner().unwrap_or_else(PoisonError::into_inner);
        let mut by_order = ByOrder::default();
        if !open.is_empty() {
            let dirs: BTreeSet<_> =
                open.iter().flat_map(|(reader, _, all)| near(reader.observer, all)).collect();
            let laid = Laid::new(self.dir.join("image"), changed, dirs)?;
            // An answer that a reader has only after its job, or instead of that one.
            let later = |id: Digest, said: &Answer| {
                let mut readers = open.iter().map(|(reader, ..)| reader.observer);
                jobs.note(|| {
                    let main = readers.find(|o| o.id == id).map(|o| o.main.path.as_slice());
                    let main = String::from_utf8_lossy(main.unwrap_or_default());
                    format!("compile {main}, in the end: {}", outcome(said))
                });
            };
            let waiting = Mutex::new(Vec::new());
            let own = Mutex::new(BTreeMap::new());
            let seen = Mutex::new(Seen::default());
            self.each(&open, |compiled, peak| {
                let (reader, front_end, all) = compiled;
                let (id, image) = (reader.observer.id, laid.of(all));
                let job = jobs.begin("compile", &reader.observer.main.path);
                let said = match self.one(reader.observer, &image, front_end, known, (peak, &seen))
                {
                    Ok((said, left)) => {
                        if let Some(left) = left {
                            own.lock().unwrap_or_else(PoisonError::into_inner).insert(id, left);
                        }
                        match said {
                            One::Said(said) => said,
                            One::Waits(waits) => {
                                waiting
                                    .lock()
                                    .unwrap_or_else(PoisonError::into_inner)
                                    .push((compiled, waits));
                                return job.end(false, || "needs two more compiles".to_owned());
                            }
                        }
                    }
                    Err(no) => refused(no),
                };
                job.end(false, || outcome(&said));
                answer(id, said);
            });
            let mut own = own.into_inner().unwrap_or_else(PoisonError::into_inner);
            let waiting = waiting.into_inner().unwrap_or_else(PoisonError::into_inner);
            for (id, said) in self.with_spaces(waiting, changed, near, known)? {
                if let Some(own) = own.get_mut(&id) {
                    own.equal = matches!(said, Answer::Same(_));
                }
                later(id, &said);
                answer(id, said);
            }
            let seen = seen.into_inner().unwrap_or_else(PoisonError::into_inner);
            let pairs = own.values().flat_map(|own| &own.pairs);
            let pairs = pairs.filter(|(_, pair)| pair.by_order).map(|(a, pair)| (a, &pair.now));
            by_order.pairs = pairs.collect::<BTreeSet<_>>().len() as u64;
            let in_vain = own.values().flat_map(|own| &own.in_vain);
            by_order.in_vain = in_vain.collect::<BTreeSet<_>>().len() as u64;
            forget_refuted(&mut own);
            let split: BTreeMap<Digest, (String, (BTreeSet<Digest>, Nameless))> =
                conflicts(own.iter().map(|(id, own)| (*id, &own.pairs)))
                    .into_iter()
                    .map(|(id, symbol)| {
                        let of_it =
                            |(a, pair): &(&String, &Pair)| *a == symbol || pair.now == symbol;
                        let pairs = own[&id].pairs.iter().filter(of_it);
                        (id, (symbol.to_owned(), blamed(pairs)))
                    })
                    .collect();
            for (id, (symbol, (movers, nameless))) in split {
                let why = "two commands do not agree on the name that a symbol has in the image";
                let own = own.get_mut(&id).expect("it has the pair");
                (own.equal, own.rule) = (false, None);
                // They are of other names, which says nothing of what they define.
                let symbols = SymbolList::unknown(&nameless, &symbol);
                let near = (movers, nameless);
                let said = Answer::compared(why.to_owned(), symbol, near, symbols, true);
                later(id, &said);
                correct(id, said);
            }
            let mut rules: Vec<Rule> = own.values().filter_map(|own| own.rule).collect();
            for (id, guess) in unconfirmed(&own, &seen) {
                rules.push(guess.rule);
                let why = format!("{NO_ANSWER}: {}", guess.rule.why());
                let symbols = SymbolList::unknown(&guess.nameless, guess.first);
                let (first, near) = (guess.first.to_owned(), (guess.movers, guess.nameless));
                let said = Answer::compared(why, first, near, symbols, false);
                later(id, &said);
                correct(id, said);
            }
            for rule in rules {
                *by_order.refused.entry(rule).or_default() += 1;
            }
        }
        Ok((answers.into_inner().unwrap_or_else(PoisonError::into_inner), by_order))
    }

    /// Does `work` for each of `items`, as many at once as the run may. It
    /// is given where to note what one compile was seen to need.
    fn each<'t, T: Sync>(&self, items: &'t [T], work: impl Fn(&'t T, &AtomicU64) + Sync) {
        let workers = self.pool.jobs().min(items.len()).max(1);
        let (next, peak) = (AtomicUsize::new(0), AtomicU64::new(FIRST_PEAK));
        let running = Running::default();
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                        running.enter(self.budget, &peak);
                        let token = self.pool.acquire();
                        work(item, &peak);
                        drop(token);
                        running.leave();
                    }
                });
            }
        });
    }

    /// The compiler of `observer`; `None` if the command line allows that it
    /// is not on the machine.
    fn compiler(&self, observer: &Observer) -> Result<Option<&Compiler>, String> {
        self.compiler_of(&named(observer))
    }

    /// The family and the major version of the compiler that runs for
    /// `observer`, as far as both are known.
    pub fn family(&self, observer: &Observer) -> Option<(Family, u32)> {
        let compiler = self.compiler(observer).ok()??;
        Some((compiler.family?, compiler.major()?.parse().ok()?))
    }

    fn compiler_of(&self, name: &Named) -> Result<Option<&Compiler>, String> {
        match self.compilers.get(name) {
            Some(Found::Here(compiler) | Found::Instead(compiler)) => Ok(Some(compiler)),
            // `new` let it pass, so the command line allows it.
            Some(Found::Missing) => Ok(None),
            None => Err(format!("the compiler `{}` was not looked up", shown(&name.0))),
        }
    }

    /// The answer for one reader, and what its texts leave for the others if they
    /// were compared. An error is the reason of a refusal. The symbols of both
    /// texts are noted once there are both.
    fn one(
        &self,
        observer: &Observer,
        image: &OfImage<'_>,
        front_end_read: &BTreeSet<PathBuf>,
        known: &Record<'_>,
        (peak, seen): (&AtomicU64, &Mutex<Seen>),
    ) -> Result<(One, Option<Own>), NoSide> {
        let command = &observer.command;
        let Some(compiler) = self.compiler(observer)? else {
            return Ok((One::Said(not_compiled(observer)), None));
        };
        let front_end = cxx_library(command)
            .ok_or_else(|| "the front end cannot tell which C++ library it read".to_owned())?;
        if front_end.doubt == Some(CompilerDoubt::NotRecognized) {
            let written = shown(&named(observer).0);
            return Err(format!("`{written}` is not known to be a compiler").into());
        }
        let side = |name: &str, image: Option<&OfImage<'_>>| {
            let side = self.builder.side(command, compiler, image);
            side.map_err(|no| NoSide {
                why: format!("{name}: {}", no.why),
                rejected: no.rejected.filter(|_| image.is_some()),
                failed: true,
            })
        };
        let source = side("source", None)?;
        let after = side("image", Some(image))?;
        peak.fetch_max(source.peak.max(after.peak), Ordering::Relaxed);
        let symbols = [Symbols::of(&source.text), Symbols::of(&after.text)];
        seen.lock().unwrap_or_else(PoisonError::into_inner).note(&symbols[0], &symbols[1]);
        self.read_all(observer, compiler, image, [&source, &after])?;
        let read = library(&source.read)?;
        let of_image = library(&after.read)?;
        let own = front_end.headers.map(|h| real_path(h.as_ref()).unwrap_or_else(|_| h.into()));
        for read in [&read, &of_image].into_iter().flatten() {
            if own.as_ref() != Some(read) {
                let own = own.as_ref().map_or("none".into(), |own| own.display().to_string());
                return Err(format!("library mismatch: {own} / {}", read.display()).into());
            }
        }
        let read_too = source.read.keys().chain(after.read.keys());
        let more: BTreeSet<PathBuf> =
            read_too.filter(|f| !front_end_read.contains(*f)).cloned().collect();
        let known = known(observer)?;
        let in_vain = named_in_vain(&known.source, &symbols[0]);
        let mut found = compare_symbols(
            [&source.text, &after.text],
            symbols.each_ref(),
            known.both(),
            &known.owners,
            known.given_objects,
        );
        // The front end names nothing in a file that it did not read.
        if let Verdict::NoAnswer { why, .. } = &mut found.verdict
            && let Some(file) = more.iter().find(|f| image.changed.contains_key(*f))
        {
            *why = format!("only the compiler reads `{}`, and {why}", file.display());
        }
        let differs = matches!(found.verdict, Verdict::Differs { .. });
        let (pairs, rule) = (std::mem::take(&mut found.pairs), found.rule);
        let same = Same {
            image_files: read_of_image(&after, image),
            compiler: compiler.program.display().to_string(),
            version: compiler.version.clone(),
            instead: match self.compilers.get(&named(observer)) {
                Some(Found::Instead(other)) => Some(instead(&shown(&named(observer).0), other)),
                _ => None,
            },
            library: read,
            ..Same::default()
        };
        let said = match settle(found, same, &known.texts) {
            Settled::Said(said) => One::Said(said),
            Settled::Texts(changed) => One::Waits(Waits {
                changed,
                spaces: Spaces::of(&known.gaps),
                read: [&source, &after].map(files_read),
            }),
        };
        let equal = matches!(said, One::Said(Answer::Same(_)));
        Ok((said, Some(Own { pairs, equal, differs, rule, in_vain })))
    }

    /// The answers for readers whose changed texts verify accepted. The source and
    /// the image are laid out once more for all of them, with one space at the
    /// gap of each printed argument. A reader that would meet the space of an
    /// argument that verify accepted for another reader only has two trees of its
    /// own.
    fn with_spaces(
        &self,
        waiting: Vec<(&Compiled<'_>, Waits)>,
        changed: &BTreeMap<PathBuf, Vec<u8>>,
        near: &dyn Fn(&Observer, &BTreeSet<PathBuf>) -> BTreeSet<PathBuf>,
        known: &Record<'_>,
    ) -> io::Result<BTreeMap<Digest, Answer>> {
        let mut answers = BTreeMap::new();
        let mut open = Vec::new();
        let (mut spaces, mut dirs) = (Spaces::default(), BTreeSet::new());
        for (compiled, waits) in waiting {
            let (reader, _, all) = compiled;
            let why = match waits.spaces.check(changed) {
                Ok(()) if waits.spaces.is_empty() => Some(Open::NotPrinted.why().to_owned()),
                checked => checked.err(),
            };
            if let Some(why) = why {
                answers.insert(reader.observer.id, waits.refused(&why));
                continue;
            }
            spaces.add(&waits.spaces);
            dirs.extend(near(reader.observer, all));
            open.push((compiled, waits));
        }
        if open.is_empty() {
            return Ok(answers);
        }
        let lay = |name: String, spaces: &Spaces, dirs: BTreeSet<PathBuf>| -> io::Result<_> {
            let [source, image] = spaces.files(changed)?;
            let root = |side: &str| self.dir.join(format!("{name}-{side}"));
            let source = Laid::new(root("source"), &source, dirs.clone())?;
            Ok([source, Laid::new(root("image"), &image, dirs)?])
        };
        let shared = lay("spaces".to_owned(), &spaces, dirs)?;
        let mut own = BTreeMap::new();
        for ((reader, _, all), waits) in &open {
            if !spaces.only(&waits.spaces, all) {
                let id = reader.observer.id;
                let dirs = near(reader.observer, all);
                own.insert(id, lay(format!("spaces-{id}"), &waits.spaces, dirs)?);
            }
        }
        let said = Mutex::new(answers);
        self.each(&open, |((reader, _, all), waits), peak| {
            let observer = reader.observer;
            let laid = own.get(&observer.id).unwrap_or(&shared).each_ref().map(|l| l.of(all));
            let answer = match self.spaced(observer, waits, laid, known, peak) {
                Ok(same) => Answer::Same(same),
                Err((slot, why)) => waits.changed.refuse(slot, &why),
            };
            said.lock().unwrap_or_else(PoisonError::into_inner).insert(observer.id, answer);
        });
        Ok(said.into_inner().unwrap_or_else(PoisonError::into_inner))
    }

    /// The answer for one reader if its changed texts are printed arguments. An error
    /// is the slot that is not, and why. `laid` are the source and the image with the
    /// spaces.
    fn spaced<'w>(
        &self,
        observer: &Observer,
        waits: &'w Waits,
        laid: [OfImage<'_>; 2],
        known: &Record<'_>,
        peak: &AtomicU64,
    ) -> Result<Same, (&'w Slot, String)> {
        let slots = &waits.changed.slots;
        let command = &observer.command;
        let sides = || -> Result<[Side; 3], String> {
            let compiler = self.compiler(observer)?.ok_or("its compiler is not here")?;
            let source = self.builder.side(command, compiler, None).map_err(|no| no.why)?;
            let [spaced, image] =
                laid.map(|laid| self.builder.side(command, compiler, Some(&laid)));
            let more = |side: &str, why: &str| {
                format!("with it the {side} {why}: {}", Open::MoreThanTexts.why())
            };
            let spaced = spaced.map_err(|e| more("source", &e.why))?;
            let image = image.map_err(|e| more("image", &e.why))?;
            for (side, name, read) in
                [(&spaced, "source", waits.read[0]), (&image, "image", waits.read[1])]
            {
                peak.fetch_max(side.peak, Ordering::Relaxed);
                if files_read(side) != read {
                    return Err(more(name, "is made of other files"));
                }
            }
            Ok([source, spaced, image])
        };
        let first = |why| (&slots[0], why);
        let [source, spaced, image] = sides().map_err(first)?;
        let known = known(observer).map_err(first)?;
        let [a, b, c] = [&source, &spaced, &image].map(|side| Symbols::of(&side.text));
        let of_source = (&*known.source, &*known.source);
        let compare = |side: &Side, symbols, rows| {
            let texts = [&*source.text, &*side.text];
            compare_symbols(texts, [&a, symbols], rows, &known.owners, known.given_objects)
        };
        let source_too = compare(&spaced, &b, of_source);
        let image_too = compare(&image, &c, known.both());
        of_spaces(slots, &source_too, &image_too).map_err(|(open, slot)| {
            let more = [("source", &source_too), ("image", &image_too)].into_iter();
            let more = more.filter(|_| open == Open::MoreThanTexts);
            let detail = more.filter_map(|(side, found)| match &found.verdict {
                Verdict::Differs { why, .. } => {
                    Some(format!("with it in the {side}, {DIFFERS}: {why}: "))
                }
                Verdict::NoAnswer { why, .. } => {
                    Some(format!("with it in the {side}, {NO_ANSWER}: {why}: "))
                }
                Verdict::Equal | Verdict::Strings { .. } => None,
            });
            (slot, format!("{}{}", detail.take(1).collect::<String>(), open.why()))
        })?;
        let mut same = waits.changed.same.clone();
        Printed::locate(&mut same.texts, &known.arguments);
        Ok(same)
    }

    /// Whether the compile of the image read each changed file that the
    /// compiler reads. One that did not says nothing about that file: g++
    /// takes a precompiled header for a header of the source, and lists
    /// neither. The compiler's own list, for which it takes none, tells such
    /// a file from one that only the front end reads.
    fn read_all(
        &self,
        observer: &Observer,
        compiler: &Compiler,
        image: &OfImage<'_>,
        [source, after]: [&Side; 2],
    ) -> Result<(), String> {
        // A header that was not read is missing here too, whatever it holds.
        if image.inputs.iter().all(|file| after.read.contains_key(file)) {
            return Ok(());
        }
        // The list has every file of a compile. A compiler that says less there
        // than while it compiles does not get past this by it.
        let list = self.reads(observer)?.unwrap_or_default();
        let left = image.changed.keys().find(|file| {
            !after.read.contains_key(*file)
                && (list.contains(*file) || source.read.contains_key(*file))
        });
        let Some(file) = left else { return Ok(()) };
        let taken = self.builder.precompiled(&observer.command, compiler, image.tree);
        let why = taken.map_or_else(String::new, |header| {
            format!(
                ": the compiler takes the precompiled header {header} instead. Remove it, or take \
                 its option out of the database, and run again"
            )
        });
        Err(format!("the compile of the image did not read {}{why}", file.display()))
    }
}

/// How many files that the image changes its compile read as they are in the
/// image, by the compiler's own list and the digests noted with it. So it says
/// that the image was compiled, also where nothing that the compile emits does
/// (`spec/landed/migrate/WP-907.md` §2). A kept side has the list of its compile.
fn read_of_image(after: &Side, image: &OfImage<'_>) -> u64 {
    let read = |(file, digest): &(&PathBuf, &Digest)| after.read.get(*file) == Some(*digest);
    image.changed.iter().filter(read).count() as u64
}

/// What the source and the image of one reader come to.
enum One {
    Said(Answer),
    /// Its texts changed as verify accepted, and it needs two more compiles.
    Waits(Waits),
}

struct Waits {
    changed: Box<Changed>,
    /// The gaps of the printed arguments that verify accepted for the reader.
    spaces: Spaces,
    /// See [`files_read`], for the source and for the image.
    read: [Digest; 2],
}

impl Waits {
    /// The refusal for the first of its texts.
    fn refused(&self, open: &str) -> Answer {
        self.changed.refuse(&self.changed.slots[0], open)
    }
}

/// How many compiles run, held to the memory they may use.
#[derive(Default)]
struct Running {
    now: Mutex<u64>,
    less: Condvar,
}

impl Running {
    fn enter(&self, budget: u64, peak: &AtomicU64) {
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        while *now > 0
            && budget > 0
            && (*now + 1).saturating_mul(peak.load(Ordering::Relaxed)) > budget
        {
            now = self.less.wait(now).unwrap_or_else(PoisonError::into_inner);
        }
        *now += 1;
    }

    fn leave(&self) {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        self.less.notify_all();
    }
}

#[cfg(test)]
mod tests;
