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
use slip_model::json::{Value, write_compact};
use slip_model::{Digest, Observer};
use slip_spelling::real_path;

use super::build::{Builder, Compiler, OfImage, find_program, library};
use super::compare::{Changed, Comparison, Verdict, compare};
use super::names::Moved;
use super::texts::{Held, Recorded, Text, held_against};
use super::tree::Tree;

/// What the command line says of compilers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Compilers {
    /// `--compiler <as written>=<path>`.
    pub named: BTreeMap<Vec<u8>, PathBuf>,
    /// `--allow-not-compiled=<compiler>`, as written.
    pub not_compiled: BTreeSet<Vec<u8>>,
}

/// Gives the entity map of a command. The files are those that its compiler
/// read and the front end did not.
pub(crate) type Map<'a> =
    dyn Fn(&Observer, &BTreeSet<PathBuf>) -> Result<Moved, String> + Sync + 'a;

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
    pub entities: u64,
    /// Entities that hold a name that moved.
    pub moved: u64,
    pub library: Option<PathBuf>,
    /// The changed texts the entity map explains.
    pub texts: BTreeMap<(String, String), Changed>,
    /// Those accepted by the rule for stringised arguments: verify saw the
    /// change, but not which text it was.
    pub unpaired: BTreeMap<(String, String), Changed>,
    /// See [`Comparison::trusted`].
    pub trusted: Option<String>,
    /// See [`Held::further`].
    pub further: Vec<String>,
    /// TRIAL: the entities of the image.
    pub names: Vec<String>,
}

/// The answer that `found` is, with its changed texts `held` against what
/// verify accepted, function by function: one that verify did not accept
/// refuses the reader, whoever accepted it. `same` names the compiler.
pub(super) fn settle(found: Comparison, held: Held, same: Same) -> Answer {
    let refused = |why, first, movers| Answer::Refused { why, first, movers };
    let open = held.texts.iter().find(|text| !text.proven()).map(Text::why);
    match (found.verdict, open) {
        (Verdict::Equal | Verdict::Strings, Some(why)) => refused(why, None, BTreeSet::new()),
        (Verdict::Equal | Verdict::Strings, None) => Answer::Same(Same {
            entities: found.entities,
            moved: found.moved,
            texts: found.texts,
            unpaired: found.unexplained,
            trusted: found.trusted,
            further: held.further,
            names: found.names,
            ..same
        }),
        (Verdict::Differs { first, why, movers }, _) => {
            refused(format!("the compiler emits something else: {why}"), Some(first), movers)
        }
        (Verdict::NoAnswer { first, why }, _) => {
            let why = format!("what the compiler emits cannot be compared: {why}");
            refused(why, Some(first), BTreeSet::new())
        }
    }
}

/// TRIAL: each changed text with the function it is in, whether proven or not.
pub(crate) static PROBE_ROUND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn trial_texts(observer: &Observer, held: &[Text]) {
    let Some(file) = std::env::var_os("SLIP_TRIAL_ROWS").filter(|_| !held.is_empty()) else {
        return;
    };
    let object = |fields: Vec<(&str, Value)>| {
        Value::Object(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    };
    let count = |n: u64| Value::Int(i128::from(n));
    let texts = held.iter().map(|t| {
        object(vec![
            ("function", Value::Str(t.function.clone())),
            ("before", Value::Str(t.before.clone())),
            ("after", Value::Str(t.after.clone())),
            ("emitted", count(t.emitted)),
            ("accepted", count(t.accepted)),
            ("doubt", t.doubt.clone().map_or(Value::Null, Value::Str)),
            ("proven", Value::Bool(t.proven())),
        ])
    });
    let row = object(vec![
        ("reader", Value::Str(String::from_utf8_lossy(&observer.main.path).into_owned())),
        ("changed_texts", Value::Array(texts.collect())),
    ]);
    let file = fs::OpenOptions::new().create(true).append(true).open(file);
    let line = write_compact(&row).unwrap_or_default() + "\n";
    let _ = file.map(|mut file| io::Write::write_all(&mut file, line.as_bytes()));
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
    /// Not on this machine, or it does not run.
    Missing,
}

/// See [`Judge::reads`].
type ReadList = Result<Option<Arc<BTreeSet<PathBuf>>>, String>;

/// The program a command names. One given by a relative path depends on the
/// directory too.
type Named = (Vec<u8>, Option<PathBuf>);

fn named(observer: &Observer) -> Named {
    let argv0 = observer.command.argv.first().cloned().unwrap_or_default();
    let relative = argv0.contains(&b'/') && !argv0.starts_with(b"/");
    let directory = Path::new(OsStr::from_bytes(&observer.command.directory));
    (argv0, relative.then(|| directory.to_owned()))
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
    /// Looks up the compiler of every command. An error is what the user has
    /// to decide before the run is worth its time. `say` gets the lines
    /// about programs the command line speaks of.
    pub fn new(
        dir: PathBuf,
        observers: &[Observer],
        options: &Compilers,
        pool: Pool,
        limits: Limits,
        budget: u64,
        say: &mut dyn FnMut(&str),
    ) -> Result<Self, String> {
        let filter = find_program(OsStr::new(FILTER), Path::new("/"))
            .ok_or_else(|| format!("the comparison of what is emitted needs `{FILTER}`"))?;
        tells_apart(&filter)?;
        let mut commands: BTreeMap<Named, u64> = BTreeMap::new();
        for observer in observers {
            *commands.entry(named(observer)).or_default() += 1;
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
                    if let Some(own) = own.and_then(|own| Compiler::ask(own).ok()) {
                        say(&format!("{} is {}", own.program.display(), own.version));
                        if own.major() != other.major() && !allowed {
                            return Err(format!(
                                "`--compiler {written}={}`: another major version than {} \
                                 ({} and {}); `--allow-not-compiled={written}` takes it",
                                other.program.display(),
                                own.program.display(),
                                other.version,
                                own.version
                            ));
                        }
                    }
                    Found::Here(other)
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
            if allowed && matches!(found, Found::Missing) {
                say(&format!("NOT COMPILED: {commands} commands, {written}"));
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
        recorded: &(dyn Fn(&Observer) -> Recorded + Sync),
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
                let found = self.one(reader.observer, &image, front_end, moved, recorded, peak);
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
        let name = named(observer);
        match self.compilers.get(&name) {
            Some(Found::Here(compiler)) => Ok(Some(compiler)),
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
        recorded: &(dyn Fn(&Observer) -> Recorded + Sync),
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
        let source = self
            .builder
            .side(command, compiler, None, Vec::new())
            .map_err(|e| format!("source: {e}"))?;
        let after = self
            .builder
            .side(command, compiler, Some(image), Vec::new())
            .map_err(|e| format!("image: {e}"))?;
        peak.fetch_max(source.peak.max(after.peak), Ordering::Relaxed);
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
            library: read,
            ..Same::default()
        };
        if let Some(dir) = std::env::var_os("SLIP_PROBE_SECOND") {
            let main = PathBuf::from(OsStr::from_bytes(&observer.main.path));
            let round = PROBE_ROUND.load(Ordering::Relaxed);
            let name = format!("{}-{round}", main.file_name().unwrap().to_string_lossy());
            let dir = PathBuf::from(dir).join(name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("source.s"), &source.text).unwrap();
            fs::write(dir.join("image.s"), &after.text).unwrap();
            let added = compiler.as_written().unwrap();
            for (image, name) in [(None, "plain-source.s"), (Some(image), "plain-image.s")] {
                match self.builder.side(command, compiler, image, added.to_vec()) {
                    Ok(side) => fs::write(dir.join(name), side.text).unwrap(),
                    Err(e) => fs::write(dir.join(format!("{name}.error")), e).unwrap(),
                }
            }
            let r = recorded(observer);
            fs::write(dir.join("record"), format!("{:#?}\n{:#?}\nmore {}\n", r.units, r.open, r.more)).unwrap();
        }
        // Only without optimisation does a text stand in the function it is
        // written in: a compiler moves it with the code it copies into a
        // caller, or, as an argument that is always the same, into the callee.
        let held = if found.uses.is_empty() {
            Held::default()
        } else {
            let as_written = compiler.as_written().ok_or_else(|| {
                let version = &compiler.version;
                format!("a stringized argument changed, and only clang shows in which function: {version}")
            })?;
            let plain = |image, side: &str| {
                let text = self.builder.side(command, compiler, image, as_written.to_vec());
                text.map(|s| s.text).map_err(|e| format!("{side} without optimisation: {e}"))
            };
            let (source, after) = (plain(None, "source")?, plain(Some(image), "image")?);
            let plain = compare(&source, &after, &moved, |names| demangle(&self.filter, names))?;
            if let Verdict::Differs { first, why, .. } | Verdict::NoAnswer { first, why } =
                &plain.verdict
            {
                return Err(format!("without optimisation, `{first}`: {why}"));
            }
            held_against(&found.uses, &plain.uses, &recorded(observer), &moved)
        };
        trial_texts(observer, &held.texts);
        Ok(settle(found, held, same))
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
