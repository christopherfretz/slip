//! The comparison for the readers of an image, each with its own compiler
//! (`spec/landed/migrate/WP-713.md` §1, §4 and §6 to §8).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};

use slip_exec::jobserver::Pool;
use slip_exec::process::{self, Child, GroupSampler, Io, Limits, SAMPLE_INTERVAL};
use slip_kiln::toolchain::{CompilerDoubt, cxx_library};
use slip_model::hash::content_digest;
use slip_model::{Digest, Observer};
use slip_spelling::real_path;

use super::build::{Builder, Compiler, OfImage, find_program, library};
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

/// How the program of a command was found.
#[derive(Clone, Debug)]
enum Found {
    Here(Compiler),
    /// Not on this machine, or it does not run.
    Missing,
}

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
        Ok(Self { dir, builder, compilers, pool, budget, filter })
    }

    /// Compares what each of `readers` that reads a file of `changed` emits.
    /// `changed` are the files the image changes, by their real paths. The
    /// others of `readers` have no answer: the image is not theirs.
    pub fn compare(
        &self,
        readers: &[Reader<'_>],
        changed: &BTreeMap<PathBuf, Vec<u8>>,
        dirs: &BTreeSet<PathBuf>,
        moved: &(dyn Fn(&Observer) -> Result<Moved, String> + Sync),
        stringized: &(dyn Fn(&Observer) -> u64 + Sync),
    ) -> io::Result<BTreeMap<Digest, Answer>> {
        let mut answers = BTreeMap::new();
        let mut open = VecDeque::new();
        for reader in readers {
            match &reader.inputs {
                None => {
                    let why = "the front end does not say which files it read";
                    answers.insert(reader.observer.id, refused(why));
                }
                Some(inputs) if changed.keys().any(|f| inputs.contains(f)) => {
                    open.push_back((reader.observer, inputs));
                }
                Some(_) => {}
            }
        }
        if open.is_empty() {
            return Ok(answers);
        }
        let tree = Tree::build(self.dir.join("image"), changed, dirs.iter().cloned())?;
        let digests: BTreeMap<PathBuf, Digest> =
            changed.iter().map(|(path, bytes)| (path.clone(), content_digest(bytes))).collect();
        let workers = self.pool.jobs().min(open.len()).max(1);
        let open = Mutex::new(open);
        let answers = Mutex::new(answers);
        let peak = AtomicU64::new(FIRST_PEAK);
        let running = Running::default();
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let next = open.lock().unwrap_or_else(PoisonError::into_inner).pop_front();
                        let Some((observer, inputs)) = next else { break };
                        running.enter(self.budget, &peak);
                        let token = self.pool.acquire();
                        let image = OfImage { tree: &tree, changed: &digests, inputs };
                        let answer = self.one(observer, &image, moved, stringized, &peak);
                        drop(token);
                        running.leave();
                        let answer = answer.unwrap_or_else(refused);
                        let mut answers = answers.lock().unwrap_or_else(PoisonError::into_inner);
                        answers.insert(observer.id, answer);
                    }
                });
            }
        });
        Ok(answers.into_inner().unwrap_or_else(PoisonError::into_inner))
    }

    /// An error is the reason of a refusal.
    fn one(
        &self,
        observer: &Observer,
        image: &OfImage<'_>,
        moved: &(dyn Fn(&Observer) -> Result<Moved, String> + Sync),
        stringized: &(dyn Fn(&Observer) -> u64 + Sync),
        peak: &AtomicU64,
    ) -> Result<Answer, String> {
        let command = &observer.command;
        let name = named(observer);
        let written = shown(&name.0);
        let compiler = match self.compilers.get(&name) {
            Some(Found::Here(compiler)) => compiler,
            // `new` let it pass, so the command line allows it.
            Some(Found::Missing) => return Ok(Answer::NotCompiled { compiler: written }),
            None => return Err(format!("the compiler `{written}` was not looked up")),
        };
        let front_end = cxx_library(command)
            .ok_or_else(|| "the front end cannot tell which C++ library it read".to_owned())?;
        if front_end.doubt == Some(CompilerDoubt::NotRecognized) {
            return Err(format!("`{written}` is not known to be a compiler"));
        }
        let source =
            self.builder.side(command, compiler, None).map_err(|e| format!("source: {e}"))?;
        let after =
            self.builder.side(command, compiler, Some(image)).map_err(|e| format!("image: {e}"))?;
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
        let moved = moved(observer)?;
        let found =
            compare(&source.text, &after.text, &moved, |names| demangle(&self.filter, names))?;
        let same = Same {
            compiler: compiler.program.display().to_string(),
            version: compiler.version.clone(),
            library: read,
            ..Same::default()
        };
        Ok(settle(found, stringized(observer), same))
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
