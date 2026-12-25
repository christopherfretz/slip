//! The comparison for the readers of an image, each with its own compiler
//! (`spec/landed/migrate/WP-713.md` §1, §4 and §6 to §8).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use slip_exec::jobserver::Pool;
use slip_exec::process::{self, Child, GroupSampler, Io, Limits, SAMPLE_INTERVAL};
use slip_kiln::toolchain::{CompilerDoubt, cxx_library};
use slip_model::hash::content_digest;
use slip_model::{Command, Digest, Observer};
use slip_spelling::real_path;

use super::build::{Builder, Compiler, OfImage, Side, find_program, library, said_by_name};
use super::compare::{Changed, Comparison, Verdict, compare};
use super::names::Moved;
use super::tree::Tree;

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

/// Gives the entity map of a command. The files are those that its compiler
/// read and the front end did not.
pub(crate) type Map<'a> =
    dyn Fn(&Observer, &BTreeSet<PathBuf>) -> Result<Moved, String> + Sync + 'a;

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
    /// is one. `movers` are the paths of the moved entities it is about, if
    /// the comparison names any.
    Refused { why: String, first: Option<String>, movers: BTreeSet<String> },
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
    /// The changed texts the entity map explains.
    pub texts: BTreeMap<(String, String), Changed>,
    /// Those accepted by the rule for stringised arguments: verify saw the
    /// change, but not which text it was.
    pub unpaired: BTreeMap<(String, String), Changed>,
}

/// The answer that `found` is, for a reader of which verify accepted
/// `stringized` changes of a stringised argument. `same` names the compiler.
pub(super) fn settle(found: Comparison, stringized: u64, same: Same) -> Answer {
    let refused = |why, first, movers| Answer::Refused { why, first, movers };
    match found.verdict {
        Verdict::Strings if (found.unexplained.len() as u64) > stringized => {
            let (a, b) = found.unexplained.keys().next().cloned().unwrap_or_default();
            let why = format!(
                "only string constants changed, {} of them: \"{a}\" -> \"{b}\"; verify accepted \
                 {stringized} changes of a stringised argument",
                found.unexplained.len()
            );
            refused(why, None, BTreeSet::new())
        }
        Verdict::Equal | Verdict::Strings => Answer::Same(Same {
            entities: found.entities,
            moved: found.moved,
            texts: found.texts,
            unpaired: found.unexplained,
            ..same
        }),
        Verdict::Differs { first, why, movers } => {
            refused(format!("the compiler emits something else: {why}"), Some(first), movers)
        }
        Verdict::NoAnswer { first, why } => {
            let why = format!("what the compiler emits cannot be compared: {why}");
            refused(why, Some(first), BTreeSet::new())
        }
    }
}

fn refused(why: impl Into<String>) -> Answer {
    Answer::Refused { why: why.into(), first: None, movers: BTreeSet::new() }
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

/// Why `other`, which stands in for the compiler written `written`, may not
/// be the same: an error if it is another family or major version than
/// `own`, or than the name says; and whether nothing says that it is not.
fn stands_in(written: &str, own: Option<&Compiler>, other: &Compiler) -> Result<bool, String> {
    if let Some(own) = own {
        let family = own.family != other.family
            || own.family.is_none() && own.version != other.version && own.program != other.program;
        let what = match (family, own.major() != other.major()) {
            (true, _) if own.family.is_some() || other.family.is_some() => "another compiler",
            (_, true) => "another major version",
            _ => return Ok(false),
        };
        return Err(format!(
            "{what} than {} ({} and {})",
            own.program.display(),
            other.version,
            own.version
        ));
    }
    let (family, major) = said_by_name(written.as_bytes());
    let other_family = family.is_some_and(|family| other.family != Some(family));
    if other_family || major.is_some_and(|major| other.major() != Some(major)) {
        return Err(format!("the name says another compiler than {}", other.version));
    }
    Ok(family.is_none() || major.is_none())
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

#[derive(Debug)]
pub(crate) struct Judge {
    dir: PathBuf,
    builder: Builder,
    compilers: BTreeMap<Named, Found>,
    /// What the compiler of a command said that it reads of the source.
    lists: Mutex<BTreeMap<Digest, ReadList>>,
    pool: Pool,
    /// The memory all compiles together may use, 0 for no limit.
    budget: u64,
    filter: PathBuf,
}

/// The program that reads mangled names.
pub(super) const FILTER: &str = "c++filt";

/// Pairs of functions that only the kind or the constraint of a template
/// parameter tells apart, as clang 19 writes them. A demangler may leave a
/// symbol as it is, but not print one name for both: a call that took the
/// other overload would not be seen. `llvm-cxxfilt` 19 does so with all but
/// the last.
const APART: [[&str; 2]; 8] = [
    // `template <Cx T> int f(T)` and `Cy T`; `auto N` and `int N`.
    ["_Z1fITk2CxiEiT_", "_Z1fITk2CyiEiT_"],
    ["_Z1pITnDaLi1EEiv", "_Z1pILi1EEiv"],
    ["_Z1rIiQ2CxIT_EEiS0_", "_Z1rIiQ2CyIT_EEiS0_"],
    // `template <class...> class T` and `template <class> class T`.
    ["_Z1tITtTpTyE1SEiv", "_Z1tI1SEiv"],
    // The same with packs.
    ["_Z1vITpTnDaJLi1EEEiv", "_Z1vIJLi1EEEiv"],
    ["_Z1wIJiEEiDpT_", "_Z1wITpTk2CxJiEEiDpT_"],
    ["_Z1xITpTk2CxJiEEiDpT_", "_Z1xITpTk2CzIiEJiEEiDpT_"],
    ["_Z1yIiEiT_Q2CxIS0_E", "_Z1yIiEiT_Q2CyIS0_E"],
];

/// Refuses a demangler that prints one name for two functions of [`APART`].
pub(super) fn tells_apart(filter: &Path) -> Result<(), String> {
    let read = demangle(filter, APART.as_flattened())?;
    for ([a, b], read) in APART.iter().zip(read.chunks(2)) {
        if read[0] == read[1] {
            return Err(format!(
                "{} prints `{}` for both `{a}` and `{b}`: with it a call that takes the other \
                 overload in the image is not seen. The comparison of what is emitted needs a \
                 `{FILTER}` that keeps them apart, as that of binutils 2.44 does",
                filter.display(),
                read[0]
            ));
        }
    }
    Ok(())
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
        Self::with(dir, (observers, &[]), options, pool, limits, budget, say)
    }

    /// Looks up the compiler of every command, also of those that the front
    /// end does not take. An error is what the user has to decide before the
    /// run is worth its time. `say` gets the lines about programs the command
    /// line speaks of.
    pub fn with(
        dir: PathBuf,
        (observers, outside): (&[Observer], &[Outside]),
        options: &Compilers,
        pool: Pool,
        limits: Limits,
        budget: u64,
        say: &mut dyn FnMut(&str),
    ) -> Result<Self, String> {
        let filter = find_program(OsStr::new(FILTER), Path::new("/"))
            .ok_or_else(|| format!("the comparison of what is emitted needs `{FILTER}`"))?;
        tells_apart(&filter)?;
        let commands = observers.iter().map(|observer| &observer.command);
        let outside = outside.iter().filter_map(|entry| entry.command.as_ref().ok());
        let compilers = look_up(commands.chain(outside), options, say)?;
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let builder = Builder::new(dir.clone(), limits);
        Ok(Self { dir, builder, compilers, pool, budget, filter, lists: Mutex::default() })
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
    /// path, and `moved` its entity map; both are given files too, the
    /// second those that the compiler read and the front end did not.
    pub fn compare(
        &self,
        readers: &[Reader<'_>],
        changed: &BTreeMap<PathBuf, Vec<u8>>,
        near: &dyn Fn(&Observer, &BTreeSet<PathBuf>) -> BTreeSet<PathBuf>,
        moved: &Map<'_>,
        stringized: &(dyn Fn(&Observer) -> u64 + Sync),
    ) -> io::Result<BTreeMap<Digest, Answer>> {
        let of_image = |files: &BTreeSet<PathBuf>| changed.keys().any(|f| files.contains(f));
        let answers = Mutex::new(BTreeMap::new());
        let answer = |id, answer| {
            answers.lock().unwrap_or_else(PoisonError::into_inner).insert(id, answer);
        };
        let open = Mutex::new(Vec::new());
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
        if !open.is_empty() {
            let dirs: BTreeSet<_> =
                open.iter().flat_map(|(reader, _, all)| near(reader.observer, all)).collect();
            let tree = Tree::build(self.dir.join("image"), changed, dirs)?;
            let digests: BTreeMap<PathBuf, Digest> =
                changed.iter().map(|(path, bytes)| (path.clone(), content_digest(bytes))).collect();
            self.each(&open, |(reader, front_end, all), peak| {
                let image = OfImage { tree: &tree, changed: &digests, inputs: all };
                let found = self.one(reader.observer, &image, front_end, moved, stringized, peak);
                answer(reader.observer.id, found.unwrap_or_else(refused));
            });
        }
        Ok(answers.into_inner().unwrap_or_else(PoisonError::into_inner))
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

    fn compiler_of(&self, name: &Named) -> Result<Option<&Compiler>, String> {
        match self.compilers.get(name) {
            Some(Found::Here(compiler) | Found::Instead(compiler)) => Ok(Some(compiler)),
            // `new` let it pass, so the command line allows it.
            Some(Found::Missing) => Ok(None),
            None => Err(format!("the compiler `{}` was not looked up", shown(&name.0))),
        }
    }

    /// An error is the reason of a refusal.
    fn one(
        &self,
        observer: &Observer,
        image: &OfImage<'_>,
        front_end_read: &BTreeSet<PathBuf>,
        moved: &Map<'_>,
        stringized: &(dyn Fn(&Observer) -> u64 + Sync),
        peak: &AtomicU64,
    ) -> Result<Answer, String> {
        let command = &observer.command;
        let Some(compiler) = self.compiler(observer)? else { return Ok(not_compiled(observer)) };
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
        let more = read_too.filter(|f| !front_end_read.contains(*f)).cloned().collect();
        let moved = moved(observer, &more)?;
        let found =
            compare(&source.text, &after.text, &moved, |names| demangle(&self.filter, names))?;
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
        Ok(settle(found, stringized(observer), same))
    }
}

impl Judge {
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

/// What `filter` makes of each of `names`.
pub(super) fn demangle(filter: &Path, names: &[&str]) -> Result<Vec<String>, String> {
    let failed = |e: io::Error| format!("cannot run {}: {e}", filter.display());
    let mut process = process::command(filter);
    process.env("LC_ALL", "C");
    let io = Io { stdin: Stdio::piped(), stdout: Stdio::piped(), stderr: Stdio::null() };
    let mut child = Child::spawn_command(&mut process, io, &Limits::default()).map_err(failed)?;
    let (stdin, stdout) = (child.take_stdin(), child.take_stdout());
    let text = std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut lines = names.join("\n");
            lines.push('\n');
            // It says by its answer what it did not get.
            let _ = stdin.map(|mut to| io::Write::write_all(&mut to, lines.as_bytes()));
        });
        let mut text = String::new();
        stdout.map(|mut from| io::Read::read_to_string(&mut from, &mut text)).transpose()?;
        Ok(text)
    })
    .map_err(failed)?;
    let exit = child.wait_supervised(&GroupSampler, SAMPLE_INTERVAL).map_err(failed)?;
    let read: Vec<String> = text.lines().map(str::to_owned).collect();
    if !exit.status.success() || read.len() != names.len() {
        return Err(format!("{} did not read every name", filter.display()));
    }
    Ok(read)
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
