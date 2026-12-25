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

use slip_exec::jobserver::Pool;
use slip_exec::process::Limits;
use slip_kiln::toolchain::{CompilerDoubt, cxx_library};
use slip_model::hash::content_digest;
use slip_model::{Digest, Observer};
use slip_spelling::real_path;

use super::build::{Builder, Compiler, OfImage, find_program, library};
use super::compare::{Comparison, Text, Verdict, compare};
use super::identity::conflicts;
use super::names::Moved;
use super::texts::Recorded;
use super::tree::Tree;
use crate::symbols::Sides;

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

/// What the front end and verify say of one command and its image.
#[derive(Debug)]
pub(crate) struct Known {
    /// The changed texts that verify accepted.
    pub texts: Recorded,
    /// The symbols of the source and of the image.
    pub symbols: Sides,
}

/// Gives that for a command.
pub(crate) type Record<'a> = dyn Fn(&Observer) -> Result<Known, String> + Sync + 'a;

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
    /// any, moved or not.
    Refused { why: String, first: Option<String>, movers: BTreeSet<Digest> },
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
    /// The changed texts and how often each is used.
    pub texts: BTreeMap<Text, u64>,
    /// The names of types that the program can read, before and now.
    pub type_names: BTreeSet<(String, String)>,
}

/// The answer that `found` is, whose changed texts, if there are any, were
/// proven. `same` names the compiler.
pub(super) fn settle(found: Comparison, same: Same) -> Answer {
    let refused = |why, first, movers| Answer::Refused { why, first, movers };
    match found.verdict {
        Verdict::Equal | Verdict::Strings => {
            let mut texts: BTreeMap<Text, u64> = BTreeMap::new();
            for (text, uses) in found.texts.into_values().flatten() {
                *texts.entry(text).or_default() += uses;
            }
            Answer::Same(Same {
                entities: found.entities,
                moved: found.moved,
                texts,
                type_names: found.type_names,
                ..same
            })
        }
        Verdict::Differs { first, why, movers } => {
            refused(format!("the compiler emits something else: {why}"), Some(first), movers)
        }
        Verdict::NoAnswer { first, why, movers } => {
            let why = format!("what the compiler emits cannot be compared: {why}");
            refused(why, Some(first), movers)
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
        Ok(Self { dir, builder, compilers, pool, budget, lists: Mutex::default() })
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
    /// `known` is asked for each reader that is compiled.
    pub fn compare(
        &self,
        readers: &[Reader<'_>],
        changed: &BTreeMap<PathBuf, Vec<u8>>,
        near: &dyn Fn(&Observer, &BTreeSet<PathBuf>) -> BTreeSet<PathBuf>,
        moved: &Map<'_>,
        known: &Record<'_>,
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
            let pairs = Mutex::new(BTreeMap::new());
            self.each(&open, |(reader, front_end, all), peak| {
                let (id, image) =
                    (reader.observer.id, OfImage { tree: &tree, changed: &digests, inputs: all });
                let found = self.one(reader.observer, &image, front_end, moved, known, peak);
                answer(
                    id,
                    match found {
                        Ok((said, own)) => {
                            pairs.lock().unwrap_or_else(PoisonError::into_inner).insert(id, own);
                            said
                        }
                        Err(why) => refused(why),
                    },
                );
            });
            let pairs = pairs.into_inner().unwrap_or_else(PoisonError::into_inner);
            for (id, symbol) in conflicts(pairs.iter().map(|(id, own)| (*id, own))) {
                let why = "two commands do not agree on the name that a symbol has in the image";
                let (why, first) = (why.to_owned(), Some(symbol.to_owned()));
                answer(id, Answer::Refused { why, first, movers: BTreeSet::new() });
            }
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

    /// The answer for one reader and [`Comparison::pairs`]. An error is the
    /// reason of a refusal.
    fn one(
        &self,
        observer: &Observer,
        image: &OfImage<'_>,
        front_end_read: &BTreeSet<PathBuf>,
        moved: &Map<'_>,
        known: &Record<'_>,
        peak: &AtomicU64,
    ) -> Result<(Answer, BTreeMap<String, String>), String> {
        let command = &observer.command;
        let Some(compiler) = self.compiler(observer)? else {
            return Ok((not_compiled(observer), BTreeMap::new()));
        };
        let front_end = cxx_library(command)
            .ok_or_else(|| "the front end cannot tell which C++ library it read".to_owned())?;
        if front_end.doubt == Some(CompilerDoubt::NotRecognized) {
            let written = shown(&named(observer).0);
            return Err(format!("`{written}` is not known to be a compiler"));
        }
        let source =
            self.builder.side(command, compiler, None, &[]).map_err(|e| format!("source: {e}"))?;
        let after = self
            .builder
            .side(command, compiler, Some(image), &[])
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
        let more: BTreeSet<PathBuf> =
            read_too.filter(|f| !front_end_read.contains(*f)).cloned().collect();
        let moved = moved(observer, &more)?;
        let known = known(observer)?;
        let mut found = compare(&source.text, &after.text, known.symbols.both(), &moved);
        // The front end names nothing in a file that it did not read.
        if let Verdict::NoAnswer { why, .. } = &mut found.verdict
            && let Some(file) = more.iter().find(|f| image.changed.contains_key(*f))
        {
            *why = format!("only the compiler reads `{}`, and {why}", file.display());
        }
        let pairs = std::mem::take(&mut found.pairs);
        let same = Same {
            compiler: compiler.program.display().to_string(),
            version: compiler.version.clone(),
            library: read,
            ..Same::default()
        };
        if found.verdict == Verdict::Strings {
            let refused = self.texts(&found, (observer, compiler, image), &moved, &known)?;
            if let Some(refused) = refused {
                return Ok((refused, pairs));
            }
        }
        Ok((settle(found, same), pairs))
    }

    /// The refusal of `found`, whose texts changed, unless each change is one
    /// that verify accepted in the same function or variable, or the compiler
    /// made the text of the name of a function. Only a compiler that does not
    /// optimise writes a text where the program has it.
    fn texts(
        &self,
        found: &Comparison,
        (observer, compiler, image): (&Observer, &Compiler, &OfImage<'_>),
        moved: &Moved,
        known: &Known,
    ) -> Result<Option<Answer>, String> {
        let all = || found.texts.iter().flat_map(|(at, texts)| texts.keys().map(move |t| (at, t)));
        let refused = |why, first: &Option<String>| {
            Some(Answer::Refused { why, first: first.clone(), movers: BTreeSet::new() })
        };
        let Some(as_written) = compiler.as_written() else {
            let Some((at, text)) = all().find(|(_, text)| !text.of_function) else {
                return Ok(None);
            };
            let why = format!(
                "a string constant changed, \"{}\" -> \"{}\", and `{}` does not show which text \
                 of the source it is",
                text.before, text.after, compiler.version
            );
            return Ok(refused(why, at));
        };
        let side = |image, of: &str| {
            let side = self.builder.side(&observer.command, compiler, image, &as_written);
            side.map_err(|e| format!("{of} without optimisation: {e}"))
        };
        let (source, after) = (side(None, "source")?, side(Some(image), "image")?);
        let plain = compare(&source.text, &after.text, known.symbols.both(), moved);
        if !matches!(plain.verdict, Verdict::Equal | Verdict::Strings) {
            return Ok(Some(match settle(plain, Same::default()) {
                Answer::Refused { why, first, movers } => {
                    Answer::Refused { why: format!("without optimisation {why}"), first, movers }
                }
                other => other,
            }));
        }
        let proven = match known.texts.proven(&plain.texts) {
            Ok(proven) => proven,
            Err((why, first)) => return Ok(refused(why, &first)),
        };
        let other = all().find(|(_, t)| !proven.contains(&(&*t.before, &*t.after)));
        Ok(other.and_then(|(at, text)| {
            let why = format!(
                "a string constant changed, \"{}\" -> \"{}\", that the program does not have \
                 without optimisation",
                text.before, text.after
            );
            refused(why, at)
        }))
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
