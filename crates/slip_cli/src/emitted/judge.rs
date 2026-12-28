//! The comparison for the readers of an image, each with its own compiler
//! (`spec/landed/migrate/WP-713.md` §1, §4 and §6 to §8).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use slip_exec::jobserver::Pool;
use slip_exec::process::Limits;
use slip_exec::worker::children_cpu_ns;
use slip_kiln::toolchain::{CompilerDoubt, cxx_library};
use slip_model::hash::content_digest;
use slip_model::{Command, Digest, Observer};
use slip_spelling::real_path;

use super::Sides;
use super::asm::hides;
use super::build::{Builder, Compiler, Family, OfImage, Side, find_program, library, said_by_name};
use super::compare::{Comparison, Verdict, compare_symbols};
use super::identity::{Pair, Symbols, conflicts};
use super::order::{
    ByOrder, Own, Rule, Seen, forget_refuted, named_in_vain, relied_on, unconfirmed,
};
use super::rest::{Commands, Cover, DO_NOT_ADD_UP, Kind, NoText, Outside, Rest, Sources};
use super::tree::{Tree, read_as_written, writes_no_object};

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
    /// any, moved or not. `together`: it is refused for what the commands emit
    /// together, so another command's files can be the reason.
    Refused { why: String, first: Option<String>, movers: BTreeSet<Digest>, together: bool },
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
    pub library: Option<PathBuf>,
    /// The names of types that the program can read, before and now.
    pub type_names: BTreeSet<(String, String)>,
}

/// The answer that `found` is. `same` names the compiler.
pub(super) fn settle(found: Comparison, same: Same) -> Answer {
    let refused = |why, first, movers| Answer::Refused { why, first, movers, together: false };
    match found.verdict {
        Verdict::Equal => Answer::Same(Same {
            entities: found.entities,
            moved: found.moved,
            type_names: found.type_names,
            ..same
        }),
        // How a text reads does not prove which one of the program it is.
        Verdict::Strings { first, before, after } => {
            let why = format!(
                "a string constant changed, \"{before}\" -> \"{after}\", and a changed text is \
                 not accepted yet"
            );
            refused(why, first, BTreeSet::new())
        }
        Verdict::Differs { first, why, movers } => {
            refused(format!("the compiler emits something else: {why}"), Some(first), movers)
        }
        Verdict::NoAnswer { first, why, movers } => {
            let why = format!("{NO_ANSWER}: {why}");
            refused(why, Some(first), movers)
        }
    }
}

/// Why a reader has no answer and no text.
const UNREAD: &str = "the front end does not say which files it read";

/// How a refusal begins that is about what the comparison cannot say.
const NO_ANSWER: &str = "what the compiler emits cannot be compared";

fn refused(why: impl Into<String>) -> Answer {
    Answer::Refused { why: why.into(), first: None, movers: BTreeSet::new(), together: false }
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
fn look_up<'a>(
    all: impl Iterator<Item = &'a Command>,
    options: &Compilers,
    say: &mut dyn FnMut(&str),
) -> Result<BTreeMap<Named, Found>, String> {
    let mut commands: BTreeMap<Named, u64> = BTreeMap::new();
    for command in all {
        *commands.entry(named_by(command)).or_default() += 1;
    }
    for given in options.named.keys().chain(&options.not_compiled) {
        if !commands.keys().any(|(argv0, _)| argv0 == given) {
            return Err(format!("no command names the compiler `{}`", shown(given)));
        }
    }
    let mut compilers = BTreeMap::new();
    let mut missing = Vec::new();
    for (name, commands) in commands {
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
    commands: Commands,
    /// What the commands emit that some image did not reach.
    sources: Mutex<Sources>,
    rest: Mutex<Rest>,
    pool: Pool,
    /// The memory all compiles together may use, 0 for no limit.
    budget: u64,
}

/// What one compile is taken to need before one was seen, in bytes.
const FIRST_PEAK: u64 = 512 << 20;

/// A command of the database whose two texts were not compared.
struct Other<'a> {
    id: Digest,
    main: &'a [u8],
    /// How many entries it is.
    entries: u64,
    /// Its words, or why there are none.
    command: Result<&'a Command, NoText>,
}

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
        let entries = observers.iter().map(|observer| observer.origins.len() as u64).sum();
        let commands = Commands::of(observers.to_vec(), Vec::new(), entries, Vec::new());
        Self::with(dir, observers, &commands, options, pool, limits, budget, say)
    }

    /// Looks up the compiler of each of `readers`, which are compared, and of
    /// every one of `commands` that the front end does not take. An error is
    /// what the user has to decide before the run is worth its time. `say` gets
    /// the lines about programs the command line speaks of.
    #[allow(clippy::too_many_arguments)]
    pub fn with(
        dir: PathBuf,
        readers: &[Observer],
        commands: &Commands,
        options: &Compilers,
        pool: Pool,
        limits: Limits,
        budget: u64,
        say: &mut dyn FnMut(&str),
    ) -> Result<Self, String> {
        let own = readers.iter().map(|observer| &observer.command);
        let others = commands.outside().iter().filter_map(|entry| entry.command.as_ref().ok());
        let compilers = look_up(own.chain(others), options, say)?;
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let builder = Builder::new(dir.clone(), limits);
        let spent = Spent { elapsed: Duration::ZERO, compilers: Some(Duration::ZERO) };
        let (lists, spent, commands) = (Mutex::default(), Mutex::new(spent), commands.clone());
        let rest = Mutex::new(Rest { cpu: Some(Duration::ZERO), ..Rest::default() });
        let sources = Mutex::default();
        Ok(Self { dir, builder, compilers, lists, spent, commands, sources, rest, pool, budget })
    }

    /// What was compiled for the pairs by order alone so far.
    pub fn rest(&self) -> Rest {
        self.rest.lock().unwrap_or_else(PoisonError::into_inner).clone()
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
                Err(none) => Asked::Silent(format!("not asked: {}", none.why)),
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
    /// compiled. The second part of the answer counts the pairs by order. An
    /// error ends the run: there is no image to compile, or the commands are
    /// not the entries of the databases.
    pub fn compare(
        &self,
        readers: &[Reader<'_>],
        changed: &BTreeMap<PathBuf, Vec<u8>>,
        near: &dyn Fn(&Observer, &BTreeSet<PathBuf>) -> BTreeSet<PathBuf>,
        known: &Record<'_>,
    ) -> Result<(BTreeMap<Digest, Answer>, ByOrder), String> {
        self.timed(|| self.compare_each(readers, changed, near, known))
    }

    fn compare_each(
        &self,
        readers: &[Reader<'_>],
        changed: &BTreeMap<PathBuf, Vec<u8>>,
        near: &dyn Fn(&Observer, &BTreeSet<PathBuf>) -> BTreeSet<PathBuf>,
        known: &Record<'_>,
    ) -> Result<(BTreeMap<Digest, Answer>, ByOrder), String> {
        let of_image = |files: &BTreeSet<PathBuf>| changed.keys().any(|f| files.contains(f));
        let answers = Mutex::new(BTreeMap::new());
        let answer = |id, answer| {
            answers.lock().unwrap_or_else(PoisonError::into_inner).insert(id, answer);
        };
        let open = Mutex::new(Vec::new());
        self.each(readers, |reader, _| {
            let id = reader.observer.id;
            let Some(inputs) = &reader.inputs else {
                return answer(id, refused(UNREAD));
            };
            let read = if changed.is_empty() || of_image(inputs) {
                None
            } else {
                match self.reads(reader.observer) {
                    Ok(Some(read)) => Some(read).filter(|read| of_image(read)),
                    Ok(None) => return answer(id, not_compiled(reader.observer)),
                    Err(why) => return answer(id, refused(why)),
                }
            };
            if read.is_some() || of_image(inputs) {
                let all = read.iter().flat_map(|read| read.iter()).chain(inputs).cloned();
                let all: BTreeSet<PathBuf> = all.collect();
                open.lock().unwrap_or_else(PoisonError::into_inner).push((reader, inputs, all));
            }
        });
        let open = open.into_inner().unwrap_or_else(PoisonError::into_inner);
        let mut by_order = ByOrder::default();
        if !open.is_empty() {
            let dirs: BTreeSet<_> =
                open.iter().flat_map(|(reader, _, all)| near(reader.observer, all)).collect();
            let tree = Tree::build(self.dir.join("image"), changed, dirs)
                .map_err(|e| format!("the image for the compiler: {e}"))?;
            let digests: BTreeMap<PathBuf, Digest> =
                changed.iter().map(|(path, bytes)| (path.clone(), content_digest(bytes))).collect();
            let own = Mutex::new(BTreeMap::new());
            let seen = Mutex::new(Seen::default());
            self.each(&open, |(reader, front_end, all), peak| {
                let (id, image) =
                    (reader.observer.id, OfImage { tree: &tree, changed: &digests, inputs: all });
                let found = self.one(reader.observer, &image, front_end, known, (peak, &seen));
                answer(
                    id,
                    match found {
                        Ok((said, None)) => said,
                        Ok((said, Some(left))) => {
                            own.lock().unwrap_or_else(PoisonError::into_inner).insert(id, left);
                            said
                        }
                        Err(why) => refused(why),
                    },
                );
            });
            let own = own.into_inner().unwrap_or_else(PoisonError::into_inner);
            let seen = seen.into_inner().unwrap_or_else(PoisonError::into_inner);
            by_order = self.confirm(readers, own, seen, &answer)?;
        }
        Ok((answers.into_inner().unwrap_or_else(PoisonError::into_inner), by_order))
    }

    /// Refuses through `answer` the readers whose pairs all the commands of the
    /// database together do not confirm, and counts the pairs by order. `own`
    /// is what each compared reader left.
    fn confirm(
        &self,
        readers: &[Reader<'_>],
        mut own: BTreeMap<Digest, Own>,
        mut seen: Seen,
        answer: &dyn Fn(Digest, Answer),
    ) -> Result<ByOrder, String> {
        let mut by_order = ByOrder::default();
        let pairs = own.values().flat_map(|own| &own.pairs);
        let pairs = pairs.filter(|(_, pair)| pair.by_order).map(|(a, pair)| (a, &pair.now));
        by_order.pairs = pairs.collect::<BTreeSet<_>>().len() as u64;
        let in_vain = own.values().flat_map(|own| &own.in_vain);
        by_order.in_vain = in_vain.collect::<BTreeSet<_>>().len() as u64;
        forget_refuted(&mut own);
        let split: BTreeMap<Digest, (String, BTreeSet<Digest>)> =
            conflicts(own.iter().map(|(id, own)| (*id, &own.pairs)))
                .into_iter()
                .map(|(id, symbol)| {
                    let named = |(a, pair): &(&String, &Pair)| *a == symbol || pair.now == symbol;
                    let pairs = own[&id].pairs.iter().filter(named);
                    let movers = pairs.flat_map(|(_, pair)| pair.users.iter().copied());
                    (id, (symbol.to_owned(), movers.collect()))
                })
                .collect();
        let together = |why, first, movers| Answer::Refused {
            why,
            first: Some(first),
            movers,
            together: true,
        };
        for (id, (symbol, movers)) in split {
            let why = "two commands do not agree on the name that a symbol has in the image";
            let own = own.get_mut(&id).expect("it has the pair");
            (own.equal, own.rule) = (false, None);
            answer(id, together(why.to_owned(), symbol, movers));
        }
        let relied_on = relied_on(&own);
        if !relied_on.is_empty() {
            by_order.commands = Some(self.note_rest(readers, &relied_on, &mut seen)?);
        }
        let mut rules: Vec<Rule> = own.values().filter_map(|own| own.rule).collect();
        for (id, guess) in unconfirmed(&own, &seen) {
            rules.push(guess.rule);
            if let Some(name) = guess.named_by {
                *by_order.named_by.entry(name.to_owned()).or_default() += 1;
                if by_order.named_first.is_none() {
                    let reader = readers.iter().find(|reader| reader.observer.id == id);
                    let main = reader.map(|reader| shown(&reader.observer.main.path));
                    by_order.named_first = main.map(|main| format!("{main}: {name}"));
                }
            }
            let named =
                guess.named_by.map(|name| format!("; `{name}` names it, a form that is not read"));
            let more = named.or_else(|| Some(format!(": {}", guess.silent?))).unwrap_or_default();
            let why = format!("{NO_ANSWER}: {}{more}", guess.rule.why());
            answer(id, together(why, guess.first.to_owned(), guess.movers));
        }
        for rule in rules {
            *by_order.refused.entry(rule).or_default() += 1;
        }
        Ok(by_order)
    }

    /// Notes in `seen` which symbols of `pairs` the commands of the database
    /// have whose texts were not compared, those that the front end does not
    /// take too. Each is compiled once in a run, and only for this. It walks
    /// all commands of the plan and not `readers`: one that nobody handed in
    /// is counted, and [`Cover::not_judged`] says so. The error is that the
    /// commands are not the entries of the databases.
    fn note_rest(
        &self,
        readers: &[Reader<'_>],
        pairs: &BTreeSet<(&str, &str)>,
        seen: &mut Seen,
    ) -> Result<Cover, String> {
        let handed: BTreeMap<Digest, &Reader<'_>> =
            readers.iter().map(|reader| (reader.observer.id, reader)).collect();
        let mut cover = Cover { entries: self.commands.entries(), ..Cover::default() };
        let mut compared = 0;
        let mut rest: Vec<Other<'_>> = Vec::new();
        for observer in self.commands.observers() {
            let (id, entries) = (observer.id, observer.origins.len() as u64);
            if seen.compared.contains(&id) {
                compared += 1;
                cover.compared += entries;
            } else if self.writes_no_object(&observer.command) {
                cover.no_object += entries;
            } else if let Some(reader) = handed.get(&id) {
                let unread = || Kind::NotListed.because(UNREAD);
                let command = reader.inputs.as_ref().map(|_| &observer.command);
                let command = command.ok_or_else(unread);
                rest.push(Other { id, main: &observer.main.path, entries, command });
            } else {
                cover.not_judged += entries;
            }
        }
        for entry in self.commands.outside() {
            let command = entry.command.as_ref().map_err(Clone::clone);
            if command.as_ref().is_ok_and(|command| self.writes_no_object(command)) {
                cover.no_object += 1;
                continue;
            }
            let id =
                command.as_ref().map_or_else(|_| content_digest(&entry.main), |c| c.observer_id());
            rest.push(Other { id, main: &entry.main, entries: 1, command });
        }
        let sources = || self.sources.lock().unwrap_or_else(PoisonError::into_inner);
        let new: Vec<_> = {
            let sources = sources();
            let new = rest.iter().filter_map(|o| Some((o.id, *o.command.as_ref().ok()?)));
            let new: BTreeMap<_, _> = new.filter(|(id, _)| !sources.has(id)).collect();
            new.into_iter().collect()
        };
        let (compiled, before) = (self.builder.compiled(), children_cpu_ns());
        let as_written = AtomicU64::new(0);
        self.each(&new, |(id, command), peak| {
            let text = self.source_text(command, peak, &as_written);
            let symbols = text.as_ref().map(|text| Symbols::of(text));
            sources().add(*id, symbols.as_ref().map_err(|none| (*none).clone()));
        });
        let cpu = children_cpu_ns().zip(before);
        let sources = sources();
        let mut silent: BTreeMap<(String, Digest), NoText> = BTreeMap::new();
        for Other { id, main, entries, command } in &rest {
            match command.as_ref().map_or_else(Some, |_| sources.silent(id)) {
                None => cover.noted += entries,
                Some(none) => {
                    *cover.without_text.entry(none.kind).or_default() += entries;
                    silent.insert((shown(main), *id), none.clone());
                }
            }
        }
        // A compared reader that is no command of the plan is in no part.
        if !cover.adds_up() || compared != seen.compared.len() {
            return Err(format!(
                "the commands of the database do not add up: {cover:?} ({DO_NOT_ADD_UP})"
            ));
        }
        seen.silent =
            silent.iter().next().map(|((main, _), none)| (main.clone(), none.why.clone()));
        let names = pairs.iter().flat_map(|(a, now)| [*a, *now]);
        for symbol in sources.hold(rest.iter().map(|other| other.id), names) {
            seen.add(symbol, true);
        }
        let mut all = self.rest.lock().unwrap_or_else(PoisonError::into_inner);
        all.compiled += self.builder.compiled() - compiled;
        all.as_written += as_written.into_inner();
        all.cpu = all
            .cpu
            .zip(cpu)
            .map(|(all, (now, before))| all + Duration::from_nanos(now.saturating_sub(before)));
        all.silent.extend(silent);
        Ok(cover)
    }

    /// Whether `command` writes no object. Only the words of GCC and clang are
    /// known.
    fn writes_no_object(&self, command: &Command) -> bool {
        let compiler = self.compiler_of(&named_by(command)).ok().flatten();
        compiler.is_some_and(|compiler| compiler.family.is_some()) && writes_no_object(command)
    }

    /// What `command` emits for the source, as the one text of a command that
    /// no edit reaches. An assembler file that is not preprocessed is this text
    /// itself, and is counted in `as_written`. `peak` takes what a compile was
    /// seen to need.
    fn source_text(
        &self,
        command: &Command,
        peak: &AtomicU64,
        as_written: &AtomicU64,
    ) -> Result<String, NoText> {
        let compiler = self.compiler_of(&named_by(command));
        let compiler = compiler.map_err(|why| Kind::CompilerNotKnown.because(why))?;
        let missing = || Kind::CompilerNotOnMachine.because("its compiler is not on this machine");
        let compiler = compiler.ok_or_else(missing)?;
        let file = compiler.family.and_then(|_| read_as_written(command));
        let text = if let Some(file) = file {
            let none = |why: String| Kind::NoTextWritten.because(why);
            let text = fs::read(&file)
                .map_err(|e| none(format!("{} cannot be read: {e}", file.display())))?;
            as_written.fetch_add(1, Ordering::Relaxed);
            String::from_utf8(text).map_err(|_| none(format!("{} is not UTF-8", file.display())))?
        } else {
            let side = self.builder.side(command, compiler, None)?;
            peak.fetch_max(side.peak, Ordering::Relaxed);
            side.text
        };
        hides(&text).map_or(Ok(text), Err)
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
    ) -> Result<(Answer, Option<Own>), String> {
        let command = &observer.command;
        let Some(compiler) = self.compiler(observer)? else {
            return Ok((not_compiled(observer), None));
        };
        let front_end = cxx_library(command)
            .ok_or_else(|| "the front end cannot tell which C++ library it read".to_owned())?;
        if front_end.doubt == Some(CompilerDoubt::NotRecognized) {
            let written = shown(&named(observer).0);
            return Err(format!("`{written}` is not known to be a compiler"));
        }
        let source =
            self.builder.side(command, compiler, None).map_err(|e| format!("source: {e}"))?;
        let after =
            self.builder.side(command, compiler, Some(image)).map_err(|e| format!("image: {e}"))?;
        peak.fetch_max(source.peak.max(after.peak), Ordering::Relaxed);
        let symbols = [Symbols::of(&source.text), Symbols::of(&after.text)];
        seen.lock().unwrap_or_else(PoisonError::into_inner).note(
            observer.id,
            &symbols[0],
            &symbols[1],
        );
        self.read_all(observer, compiler, image, [&source, &after])?;
        let read = library(&source.read)?;
        let of_image = library(&after.read)?;
        let own = front_end.headers.map(|h| real_path(h.as_ref()).unwrap_or_else(|_| h.into()));
        for read in [&read, &of_image].into_iter().flatten() {
            if own.as_ref() != Some(read) {
                let own = own.as_ref().map_or("none".into(), |own| own.display().to_string());
                return Err(format!("library mismatch: {own} / {}", read.display()));
            }
        }
        let read_too = source.read.keys().chain(after.read.keys());
        let more: BTreeSet<PathBuf> =
            read_too.filter(|f| !front_end_read.contains(*f)).cloned().collect();
        let known = known(observer)?;
        let in_vain = named_in_vain(&known.source, &symbols[0]);
        let mut found =
            compare_symbols([&source.text, &after.text], symbols.each_ref(), known.both());
        // The front end names nothing in a file that it did not read.
        if let Verdict::NoAnswer { why, .. } = &mut found.verdict
            && let Some(file) = more.iter().find(|f| image.changed.contains_key(*f))
        {
            *why = format!("only the compiler reads `{}`, and {why}", file.display());
        }
        let equal = found.verdict == Verdict::Equal;
        let differs = matches!(found.verdict, Verdict::Differs { .. });
        let own = Own {
            pairs: std::mem::take(&mut found.pairs),
            equal,
            differs,
            rule: found.rule,
            in_vain,
        };
        let same = Same {
            compiler: compiler.program.display().to_string(),
            version: compiler.version.clone(),
            instead: match self.compilers.get(&named(observer)) {
                Some(Found::Instead(other)) => Some(instead(&shown(&named(observer).0), other)),
                _ => None,
            },
            library: read,
            ..Same::default()
        };
        Ok((settle(found, same), Some(own)))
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
