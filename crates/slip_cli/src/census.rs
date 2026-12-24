//! `slip census start-up` (`spec/landed/exec/WP-651.md`): how many units of a
//! compilation database the start-up rule would refuse if it were applied.
//! It is a count and no verdict of any run.
//!
//! The rule is that of `slip_digest::start_up`: a worker reads what a unit
//! starts, and the unit is counted when `why` has a finding for it against
//! itself. Each parse goes through the worker pool, with its time limit,
//! memory guard and job server.
//!
//! Every unit that was read, or that the front end refused, has a file in
//! `<out>/units`. A later run reads again those that were not read. A unit
//! without an answer is failed, never "would not be refused".

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{IsTerminal, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use slip_cdb::database::{Defect, Entry, read_json};
use slip_cdb::normalise::normalise;
use slip_digest::map::with_input;
use slip_digest::start_up::{By, StartUp, Variable, decides, start_up, why};
use slip_exec::pool::{self, PoolError};
use slip_exec::process::ProcSampler;
use slip_exec::signals;
use slip_exec::store::Access;
use slip_kiln::{
    CompilerDoubt, CxxLibrary, ParseOptions, clang_level, cxx_library, parse_observer_with,
};
use slip_model::json::{Value, write_compact};
use slip_model::keys::RuleTable;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, End, Observer, Phase, Plan, Reason, RunRecord, Shard, Status};

use crate::args::{CensusArgs, Db};
use crate::commands::{self, Failure, Result};
use crate::migrate_run::placement::publish_file;
use crate::status;

/// The line of the summary after which text of the user can come: names and
/// paths, and the text of errors. No line before it has any.
const NAMES: &str = "----- NAMES FROM YOUR CODE FROM HERE ON -----";

/// Above this share of units that were not read, the count says little.
const RELIABLE_PER_CENT: u64 = 3;

// ---------------------------------------------------------------------------
// The worker

/// What a worker says of a unit.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Answer {
    library: Option<CxxLibrary>,
    parse: Parse,
}

/// What a parse says of a unit.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Parse {
    Read(StartUp),
    /// The front end ended with an error, or refused the command.
    Unread {
        rejected: bool,
        message: String,
    },
}

impl Answer {
    fn encode(&self) -> Vec<u8> {
        let mut e = Encoder::new();
        e.bool(self.library.is_some());
        if let Some(CxxLibrary { headers, doubt }) = &self.library {
            e.bool(headers.is_some()).str(headers.as_deref().unwrap_or_default());
            e.u8(match doubt {
                None => 0,
                Some(CompilerDoubt::OtherGcc) => 1,
                Some(CompilerDoubt::NotRecognized) => 2,
                Some(CompilerDoubt::NotFound) => 3,
            });
        }
        match &self.parse {
            Parse::Read(starts) => {
                e.u8(0);
                starts.encode(&mut e);
            }
            Parse::Unread { rejected, message } => {
                e.u8(1).bool(*rejected).str(message);
            }
        }
        e.into_bytes()
    }

    /// `None`: the bytes are damaged, so there is no answer.
    fn decode(bytes: &[u8]) -> Option<Answer> {
        let mut d = Decoder::new(bytes);
        let library = if d.bool().ok()? {
            let (some, headers) = (d.bool().ok()?, d.str().ok()?.to_owned());
            let doubt = match d.u8().ok()? {
                0 => None,
                1 => Some(CompilerDoubt::OtherGcc),
                2 => Some(CompilerDoubt::NotRecognized),
                3 => Some(CompilerDoubt::NotFound),
                _ => return None,
            };
            Some(CxxLibrary { headers: some.then_some(headers), doubt })
        } else {
            None
        };
        let parse = match d.u8().ok()? {
            0 => Parse::Read(StartUp::decode(&mut d).ok()?),
            1 => Parse::Unread { rejected: d.bool().ok()?, message: d.str().ok()?.to_owned() },
            _ => return None,
        };
        d.finish().ok()?;
        Some(Answer { library, parse })
    }
}

/// Writes what `observer` starts to `dir`.
pub(crate) fn job(
    dir: &Path,
    observer: &Observer,
    round: u64,
) -> std::result::Result<Shard, String> {
    let rules = RuleTable::new(Vec::new()).map_err(|e| format!("rule table: {e}"))?;
    let mut options = ParseOptions::default();
    options.start_up = true;
    let (mut shard, read) = parse_observer_with(observer, Phase::Map, round, options, |unit| {
        with_input(unit, &<[u8]>::to_vec, |input| start_up(input, &rules))
    })?;
    let parse = match (shard.outcome.status, read) {
        (Status::Ok, Some(read)) => Parse::Read(read??),
        (Status::Diagnosed | Status::Rejected, _) => Parse::Unread {
            rejected: shard.outcome.status == Status::Rejected,
            message: shard.outcome.message.clone(),
        },
        _ => return Err("the parse gave no answer".to_owned()),
    };
    let answer = Answer { library: cxx_library(&observer.command), parse };
    publish_file(dir, &observer.id.to_string(), answer.encode())?;
    // The files of every unit would be most of the output.
    shard.inputs = None;
    Ok(shard)
}

// ---------------------------------------------------------------------------
// The command

fn io_failure(path: &Path, e: &std::io::Error) -> Failure {
    Failure::Input(format!("{}: {e}", path.display()))
}

pub(crate) fn main(a: &CensusArgs, out: &mut dyn Write, err: &mut dyn Write) -> Result<u8> {
    let root = std::path::absolute(&a.out).map_err(|e| io_failure(&a.out, &e))?;
    let units = root.join("units");
    fs::create_dir_all(&units).map_err(|e| io_failure(&units, &e))?;
    let store = commands::open_store(&root.join("store"), Access::Exclusive)?;
    signals::install(Box::new(pool::cleanup_on_signal(&store)));
    same_build(&root)?;

    let (plan, id, _) = commands::build_and_publish(&a.dbs, false, a.run.jobs, &store, out)?;
    let selected = commands::select_for_phase(&plan, &a.run, err);
    let answer = |o: &Observer| {
        fs::read(units.join(o.id.to_string())).ok().and_then(|bytes| Answer::decode(&bytes))
    };
    let is_read =
        |o: &Observer| answer(o).is_some_and(|answer| matches!(answer.parse, Parse::Read(_)));
    let open: Vec<Observer> = selected.iter().filter(|o| !is_read(o)).cloned().collect();
    // What made a unit fail may be repaired, so its old answer does not count.
    for o in &open {
        let path = units.join(o.id.to_string());
        match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(io_failure(&path, &e));
            }
            _ => {}
        }
    }
    let done = selected.len() - open.len();
    if done > 0 {
        let _ = writeln!(err, "slip: census: {done} unit(s) are counted already");
    }

    if let Some(form) = other_job_server(&std::env::var("MAKEFLAGS").unwrap_or_default()) {
        let _ = writeln!(
            err,
            "slip: warning: only a job server `--jobserver-auth=fifo:<path>` is followed, not \
             `{form}`; -j is the only limit"
        );
    }
    let tokens = commands::token_pool(a.run.jobs);
    let options = commands::pool_options(&a.run, tokens.jobs(), err);
    let mut worker = commands::worker_command(&a.run)?;
    worker.args.push("--start-up-census".into());
    worker.args.push(units.as_os_str().to_owned());
    let run = std::thread::scope(|scope| {
        let (stop, stopped) = channel::<()>();
        let all = selected.len();
        let units = &units;
        scope.spawn(move || progress(&stopped, units, done, all));
        let run =
            pool::run(&store, &id, &open, Phase::Map, 0, &worker, &options, &tokens, &ProcSampler);
        drop(stop);
        run
    });
    let summary = run.map_err(|e| match e {
        PoolError::Cancelled => Failure::Interrupted,
        PoolError::Store(e) => commands::store_failure(store.root(), &e),
        PoolError::Io(e) => Failure::Input(format!("census: {e}")),
        PoolError::Refused(what) => Failure::Input(format!("census: {what}")),
    })?;

    let messages: HashMap<Digest, &str> =
        summary.outcomes.iter().map(|x| (x.observer, x.message.as_str())).collect();
    // The last attempt at a unit counts.
    let ends: HashMap<Digest, End> = summary.run.jobs.iter().map(|j| (j.observer, j.end)).collect();
    let databases = databases(&a.dbs);
    let mut count = Count {
        selected: selected.len() < plan.observers.len(),
        directories: plan.observers.iter().filter_map(|o| directory(&o.main.path)).collect(),
        ..Count::default()
    };
    for o in &selected {
        let message = messages.get(&o.id).copied().unwrap_or_default();
        let object = object_of(&databases, o);
        count.add(o, object, answer(o), message, ends.get(&o.id).copied());
    }
    let left_out = left_out(&databases, &plan);
    let text = count.text(&plan, &left_out, &summary.run);
    write(&root.join("units.jsonl"), &count.refused)?;
    write(&root.join("starts.jsonl"), &count.starts)?;
    write(&root.join("failed.jsonl"), &count.failed)?;
    fs::write(root.join("summary.txt"), &text)
        .map_err(|e| io_failure(&root.join("summary.txt"), &e))?;
    let _ = write!(out, "\n{text}\n{}\n", root.join("summary.txt").display());
    Ok(status::OK)
}

/// The job server of `flags` (`MAKEFLAGS`) that is not followed: the forms
/// with descriptors.
fn other_job_server(flags: &str) -> Option<&str> {
    let server = |w: &&str| w.starts_with("--jobserver-auth=") || w.starts_with("--jobserver-fds=");
    let last = flags.split_ascii_whitespace().rfind(server)?;
    (!last.starts_with("--jobserver-auth=fifo:")).then_some(last)
}

/// Refuses a directory that another build of Slip has counted in.
fn same_build(root: &Path) -> Result<()> {
    let path = root.join("tool");
    let image = crate::survey_key::running_image().map(|d| d.to_string()).unwrap_or_default();
    let tool = format!("{}\n{image}\n", crate::version_line());
    match fs::read_to_string(&path) {
        Ok(text) if text == tool => Ok(()),
        Ok(_) => Err(Failure::Input(format!(
            "{}: another build of slip has counted here; give a new directory to --out",
            root.display()
        ))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::write(&path, tool).map_err(|e| io_failure(&path, &e))
        }
        Err(e) => Err(io_failure(&path, &e)),
    }
}

/// Says how far the run is until `stopped` ends: on one line of a terminal,
/// else once a minute.
fn progress(stopped: &Receiver<()>, units: &Path, done: usize, all: usize) {
    let files = || fs::read_dir(units).map_or(0, Iterator::count);
    let (before, t0) = (files(), Instant::now());
    let terminal = std::io::stderr().is_terminal();
    let step = Duration::from_secs(if terminal { 5 } else { 60 });
    while stopped.recv_timeout(step) == Err(RecvTimeoutError::Timeout) {
        let now = files().saturating_sub(before);
        let minutes = t0.elapsed().as_secs() / 60;
        let line = format!("slip: census: {} of {all} unit(s), {minutes} min", done + now);
        let mut err = std::io::stderr();
        let _ = if terminal { write!(err, "\r{line}  ") } else { writeln!(err, "{line}") };
    }
    if terminal {
        let _ = writeln!(std::io::stderr());
    }
}

fn write(path: &Path, rows: &[Value]) -> Result<()> {
    let mut text = String::new();
    for row in rows {
        text += &write_compact(row).map_err(|e| Failure::Input(format!("census: {e}")))?;
        text.push('\n');
    }
    fs::write(path, text).map_err(|e| io_failure(path, &e))
}

fn object(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// The entries of each database, for what the plan does not say of them.
type Databases = Vec<Vec<std::result::Result<Entry, Defect>>>;

fn databases(dbs: &[Db]) -> Databases {
    let read = |db: &Db| fs::read(&db.path).ok().and_then(|bytes| read_json(&bytes).ok());
    dbs.iter().map(|db| read(db).unwrap_or_default()).collect()
}

fn entry(databases: &Databases, configuration: u64, entry: u64) -> Option<&Entry> {
    let of = databases.get(usize::try_from(configuration).ok()?)?;
    of.get(usize::try_from(entry).ok()?)?.as_ref().ok()
}

/// The file that the first entry of `o` writes: absolute, without `.` and `..`,
/// which are taken from the text alone, as `scripts/census-objects.py` does.
fn object_of(databases: &Databases, o: &Observer) -> Option<String> {
    let first = o.origins.first()?;
    let e = entry(databases, first.configuration, first.entry)?;
    let output = normalise(&e.directory, &e.arguments, &e.file).ok()?.output?;
    let mut path = PathBuf::new();
    for part in Path::new(&e.directory).join(output).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                path.pop();
            }
            part => path.push(part),
        }
    }
    Some(path.to_string_lossy().into_owned())
}

/// The directory of a path.
fn directory(path: &[u8]) -> Option<Vec<u8>> {
    path.iter().rposition(|&b| b == b'/').map(|at| path[..at].to_vec())
}

/// How many entries became no unit, by the reason, the first word of the
/// command and the flag that is not known.
type LeftOut = BTreeMap<(&'static str, String), u64>;

fn left_out(databases: &Databases, plan: &Plan) -> LeftOut {
    let mut out = LeftOut::new();
    for x in &plan.excluded {
        let mut program = match entry(databases, x.configuration, x.entry) {
            Some(e) => e.arguments.first().cloned().unwrap_or_default(),
            None => "(no command)".to_owned(),
        };
        if x.reason == Reason::UnsupportedFlag {
            let _ = write!(program, " {}", x.detail);
        }
        *out.entry((x.reason.name(), program)).or_default() += 1;
    }
    out
}

/// The counts of a run. Every unit is in exactly one of `refused`,
/// `not_refused` and `failed`.
#[derive(Default)]
struct Count {
    refused: Vec<Value>,
    /// What starts in each read unit, in numbers.
    starts: Vec<Value>,
    /// How many are refused in any case and have an instantiated start whose
    /// pattern is declared outside `directories`.
    outside: u64,
    /// Those that hold a main file of the database.
    directories: HashSet<Vec<u8>>,
    /// How many of `refused` are so only because of undeclared constants.
    by_constants: u64,
    /// How many of these are so only because one that no template makes counts.
    by_ordinary: u64,
    /// The undeclared constants that templates make in the units of
    /// `by_constants`, by the name of the template or of its member, with the
    /// number of units.
    constants: BTreeMap<String, u64>,
    not_refused: u64,
    failed: Vec<Value>,
    /// How many failed for each kind of reason.
    classes: BTreeMap<String, u64>,
    /// Read units in which an instantiated variable or function starts, also
    /// alone.
    instantiated: u64,
    /// Read units in which any variable or function starts.
    any: u64,
    levels: BTreeMap<Option<u32>, u64>,
    /// The C++ libraries that were read.
    libraries: BTreeMap<String, u64>,
    /// The programs of the commands that may read another one, and why.
    doubts: BTreeMap<String, u64>,
    /// `--only` or `--limit` left units out.
    selected: bool,
}

impl Count {
    /// Whether `file` is in none of the `directories` or of those below them.
    fn is_outside(&self, file: &[u8]) -> bool {
        let mut above = (0..file.len()).filter(|&at| file[at] == b'/').map(|at| &file[..at]);
        !above.any(|d| self.directories.contains(d))
    }

    fn add(
        &mut self,
        o: &Observer,
        writes: Option<String>,
        answer: Option<Answer>,
        message: &str,
        end: Option<End>,
    ) {
        let file = ("file", Value::Str(String::from_utf8_lossy(&o.main.path).into_owned()));
        let level = clang_level(&o.command);
        *self.levels.entry(level).or_default() += 1;
        let mut parse = None;
        if let Some(answer) = answer {
            if let Some(library) = answer.library {
                self.add_library(library, o);
            }
            parse = Some(answer.parse);
        }
        let (class, message) = match parse {
            Some(Parse::Read(starts)) => {
                let mut refused_for = None;
                let names: BTreeSet<&str> = starts.instantiated().collect();
                self.instantiated += u64::from(!names.is_empty());
                self.any += u64::from(!names.is_empty() || starts.ordinary() > 0);
                // The rule for an image after the move that starts the same.
                if why(&starts, &starts).is_some() {
                    let by_constants = decides(&starts, &starts, By::Undeclared);
                    let mut rest = starts.clone();
                    rest.starts.retain(|v| v.instantiated || v.by != By::Undeclared);
                    let by_ordinary = why(&rest, &rest).is_none();
                    let reason = match (by_constants, by_ordinary) {
                        (false, _) => "any_case",
                        (true, false) => "constants",
                        (true, true) => "ordinary_constants",
                    };
                    refused_for = Some(reason);
                    if !by_constants {
                        let made = |v: &&Variable| v.instantiated;
                        let outside =
                            starts.starts.iter().filter(made).any(|v| self.is_outside(&v.file));
                        self.outside += u64::from(outside);
                    }
                    if by_constants {
                        self.by_constants += 1;
                        self.by_ordinary += u64::from(by_ordinary);
                        let made = |v: &&Variable| v.instantiated && v.by == By::Undeclared;
                        let constants = starts.starts.iter().filter(made);
                        for name in constants.map(|v| v.entity().0).collect::<BTreeSet<_>>() {
                            *self.constants.entry(name.to_owned()).or_default() += 1;
                        }
                    }
                    let names = names.iter().map(|n| Value::Str((*n).to_owned())).collect();
                    self.refused.push(object(vec![
                        file.clone(),
                        ("variables", Value::Array(names)),
                        ("ordinary", Value::Int(starts.ordinary().into())),
                        ("clang_level", level.map_or(Value::Null, |l| Value::Int(l.into()))),
                        ("reason", Value::Str(reason.to_owned())),
                    ]));
                } else {
                    self.not_refused += 1;
                }
                let number = |instantiated: bool, undeclared: bool| {
                    let of = |v: &&Variable| {
                        v.instantiated == instantiated && (v.by == By::Undeclared) == undeclared
                    };
                    Value::Int(starts.starts.iter().filter(of).count() as i128)
                };
                let text = |t: Option<String>| t.map_or(Value::Null, Value::Str);
                self.starts.push(object(vec![
                    file,
                    ("object", text(writes)),
                    ("inst_runs", number(true, false)),
                    ("inst_undeclared", number(true, true)),
                    ("other_runs", number(false, false)),
                    ("other_undeclared", number(false, true)),
                    ("reason", text(refused_for.map(str::to_owned))),
                ]));
                return;
            }
            Some(Parse::Unread { rejected: true, message }) => {
                (format!("command refused: {}", class(&message)), message)
            }
            Some(Parse::Unread { message, .. }) => (class(&message), message),
            None => {
                let class = match end {
                    Some(End::KilledMemory) => "killed: the memory limit",
                    Some(End::KilledTime) => "killed: the time limit",
                    _ => "the parser ended without an answer",
                };
                (class.to_owned(), message.to_owned())
            }
        };
        self.failed.push(object(vec![
            file,
            ("class", Value::Str(class.clone())),
            ("message", Value::Str(message)),
        ]));
        *self.classes.entry(class).or_default() += 1;
    }

    fn add_library(&mut self, library: CxxLibrary, o: &Observer) {
        let headers = library.headers.unwrap_or_else(|| "none found, or none wanted".to_owned());
        if let Some(doubt) = library.doubt {
            let why = match doubt {
                CompilerDoubt::OtherGcc => "may take another GCC",
                CompilerDoubt::NotRecognized => "not known as a GCC or clang (a script?)",
                CompilerDoubt::NotFound => "no such program here",
            };
            let program = o.command.argv.first().map(|p| String::from_utf8_lossy(p));
            let row = format!("{}: {why}; read: {headers}", program.unwrap_or_default());
            *self.doubts.entry(row).or_default() += 1;
        }
        *self.libraries.entry(headers).or_default() += 1;
    }

    fn text(&self, plan: &Plan, left_out: &LeftOut, run: &RunRecord) -> String {
        let lost = plan.excluded.iter().filter(|x| x.reason != Reason::NotACompile).count() as u64;
        let mut t = String::new();
        self.warnings(&mut t, plan, lost);
        self.numbers(&mut t, plan, lost);
        self.clang_levels(&mut t);
        run_line(&mut t, run);
        let _ = writeln!(
            t,
            "\n{NAMES}\n\
             The lines above have none, and no path and no text of an error."
        );
        self.tables(&mut t, left_out);
        if !self.constants.is_empty() {
            let _ = writeln!(
                t,
                "\n\
                 The undeclared constants that templates make in the {} units that would be refused\n\
                 only because of undeclared constants, each with its number of these units. Those\n\
                 that no template makes are not named:",
                self.by_constants
            );
            table(&mut t, self.constants.iter().map(|(name, n)| (name.clone(), *n)));
        }
        t
    }

    /// The units that were read, and those that failed.
    fn parsed_and_failed(&self) -> (u64, u64) {
        (self.refused.len() as u64 + self.not_refused, self.failed.len() as u64)
    }

    fn warnings(&self, t: &mut String, plan: &Plan, lost: u64) {
        let (parsed, failed) = self.parsed_and_failed();
        let units = parsed + failed;
        let foreign = plan.excluded.iter().filter(|x| x.reason == Reason::UnsupportedCompiler);
        let foreign = foreign.count();
        if foreign > 0 {
            let _ = writeln!(
                t,
                "WARNING: {foreign} entries were left out because of their compiler. The table of\n\
                 entries below names the programs. If one is a GCC or clang under another name, or a\n\
                 wrapper, put the name of the compiler in its place in a copy of the database.\n"
            );
        }
        if parsed == 0 {
            let _ = writeln!(t, "WARNING: no unit was read. This census says nothing.\n");
        } else if (lost + failed) * 100 > (lost + units) * RELIABLE_PER_CENT {
            let _ = writeln!(
                t,
                "WARNING: the share is NOT RELIABLE. {} of {} units were not read: {lost} were left\n\
                 out and {failed} failed. Nothing is known of these.\n",
                lost + failed,
                lost + units
            );
        }
        let doubted: u64 = self.doubts.values().sum();
        if doubted > 0 {
            let _ = writeln!(
                t,
                "WARNING: the compiler of {doubted} units may take the C++ headers of another GCC than\n\
                 the one that was read, and then their count is that of other headers. Both are\n\
                 named below. docs/census-startup.md says how to choose the GCC that is read.\n"
            );
        }
        if self.selected {
            let _ = writeln!(
                t,
                "WARNING: only {units} of the {} units of the database were selected (--limit, --only).\n\
                 The entries LEFT OUT are those of the whole database.\n",
                plan.observers.len()
            );
        }
        if self.levels.len() > 1 {
            let _ = writeln!(t, "WARNING: the units ran at different clang levels, see below.\n");
        }
    }

    fn numbers(&self, t: &mut String, plan: &Plan, lost: u64) {
        let (parsed, failed) = self.parsed_and_failed();
        let (units, refused) = (parsed + failed, self.refused.len() as u64);
        let share = |n: u64, of: u64| {
            if of == 0 {
                return "no share".to_owned();
            }
            let tenths = (n * 1000 + of / 2) / of;
            format!("{}.{} %", tenths / 10, tenths % 10)
        };
        let _ = writeln!(
            t,
            "Census of the start-up rule, {}\n\
             The program has the BLAKE3 digest\n{}\n\
             and does not know the commit that it was built from.\n",
            crate::version_line(),
            crate::survey_key::running_image()
                .map_or_else(|| "(not readable)".to_owned(), |d| d.to_string())
        );
        let _ = writeln!(t, "{units:>9}  units (would be refused + would not be refused + FAILED)");
        let _ = writeln!(
            t,
            "{refused:>9}  would be refused: {} of the {parsed} units that were read, IF the start-up\n\
             {:>9}  rule were applied to all of them. This is a count, not a verdict of a run.\n\
             {:>9}  For one move it is neither an upper nor a lower bound.",
            share(refused, parsed),
            "",
            ""
        );
        let _ = writeln!(
            t,
            "{:>9}  of these in any case: {}\n\
             {:>9}  of these only because of undeclared constants: {}\n\
             {:>9}  of the last ones only because an undeclared constant that NO template makes\n\
             {:>9}  counts too: {}",
            refused - self.by_constants,
            share(refused - self.by_constants, parsed),
            self.by_constants,
            share(self.by_constants, parsed),
            self.by_ordinary,
            "",
            share(self.by_ordinary, parsed)
        );
        let _ = writeln!(t, "{:>9}  would not be refused", self.not_refused);
        let _ = writeln!(t, "{failed:>9}  FAILED to parse: nothing is known of them");
        let _ = writeln!(t, "{lost:>9}  entries LEFT OUT of the units: nothing is known of them");
        let entries: usize = plan.observers.iter().map(|o| o.origins.len()).sum();
        let _ = writeln!(
            t,
            "\nThe database has {} entries: {} units, {} more that differ from one of these only\n\
             in the output, {} that are no compilation and {lost} LEFT OUT.",
            entries + plan.excluded.len(),
            plan.observers.len(),
            entries - plan.observers.len(),
            plan.excluded.len() as u64 - lost
        );
        let _ = writeln!(
            t,
            "{} units have more than one entry. `starts.jsonl` names the object of the first.",
            plan.observers.iter().filter(|o| o.origins.len() > 1).count()
        );
        let _ = writeln!(t, "\nWider readings, of the {parsed} units that were read:");
        let _ = writeln!(
            t,
            "{:>9}  an instantiated variable or function starts, also if it is the only one: {}",
            self.instantiated,
            share(self.instantiated, parsed)
        );
        let _ = writeln!(
            t,
            "{:>9}  any variable or function starts: {}",
            self.any,
            share(self.any, parsed)
        );
        let _ = writeln!(
            t,
            "{:>9}  refused in any case, and a template that starts something is declared outside\n\
             {:>9}  every directory with a source file of the database (a library?): {}",
            self.outside,
            "",
            share(self.outside, parsed)
        );
        what_counts(t);
    }

    fn clang_levels(&self, t: &mut String) {
        let _ = writeln!(t, "\nClang level of the units:");
        for (level, n) in &self.levels {
            let level = level.map_or_else(|| "unknown".to_owned(), |l| l.to_string());
            let _ = writeln!(t, "{n:>9}  {level}");
        }
    }

    /// The tables whose rows can have text of the user.
    fn tables(&self, t: &mut String, left_out: &LeftOut) {
        if !self.libraries.is_empty() {
            let _ = writeln!(t, "\nC++ headers that were read, for each unit with an answer:");
            table(t, self.libraries.iter().map(|(headers, n)| (headers.clone(), *n)));
        }
        if !self.doubts.is_empty() {
            let _ = writeln!(t, "\nCompilers of the commands that may take others:");
            table(t, self.doubts.iter().map(|(program, n)| (program.clone(), *n)));
        }
        if !self.classes.is_empty() {
            let _ = writeln!(t, "\nFAILED units by their first error (the units: failed.jsonl):");
            table(t, self.classes.iter().map(|(class, n)| (class.clone(), *n)));
        }
        if !left_out.is_empty() {
            let _ = writeln!(t, "\nEntries of the database that are no unit, by the first word:");
            table(t, left_out.iter().map(|((why, what), n)| (format!("{why}: {what}"), *n)));
        }
    }
}

/// What the numbers count, and what they do not see.
fn what_counts(t: &mut String) {
    let _ = writeln!(
        t,
        "\nWhat is counted: the units that the start-up rule that Slip is to have refuses, not\n\
         what your compiler starts. The rule takes a variable outside a function as fixed only\n\
         if it is just zeroed or the program demands it: `constexpr`, `constinit`, or a `const`\n\
         integral or enumeration member with its value in the class. A unit is refused only if\n\
         something that a template makes starts in it, and something else does.\n\
         - \"In any case\": refused whatever the constants do.\n\
         - \"Only because of undeclared constants\": the program does not demand that these are\n\
         \x20 constants, as `int x = 5;`, or `int X<T>::m = 3;` outside the class.\n\
         Functions with the attribute `constructor` or `destructor` count, except a member of a\n\
         class template that has it only on its definition outside the class, and a function that\n\
         has it only on a declaration after its definition.\n\n\
         What a compiler starts can differ. There are two open classes, each with examples:\n\
         1. Only a compiler makes the variable of a template. The count is too low there, mostly\n\
         with GCC, which makes and starts it for\n\
         - a member of an ordinary class with its value in the class, as `struct S {{ F f = 1; }};`,\n\
         \x20 also if no constructor uses the value;\n\
         - a default argument that makes an object or calls a template, as `void h(F f = F(1));` or\n\
         \x20 `void h(int a = g<int>());`, also if no call takes the argument;\n\
         - `template struct X<int>;` before the definition of a member of `X`;\n\
         - `typeid(X<int>::m)`.\n\
         2. A compiler finds or runs a constant otherwise. The count can be too high or too low.\n\
         An undeclared constant is NOT shown to be harmless: g++ 13 and 14 run at start-up\n\
         - one whose value depends on a constant that the file defines only later, for a template\n\
         \x20 after its first use (clang 19 runs it too, except for a template that is only used);\n\
         - floating arithmetic whose result is not finite, as `1.0 / 0.0`;\n\
         - an array of objects that measure a string literal, as\n\
         \x20 `const std::string_view names[] = {{\"a\", \"b\"}};`;\n\
         - a constexpr loop of more than 262144 turns, also in a `const` integral member with its\n\
         \x20 value in the class of a template, which is taken as fixed.\n\
         clang runs `double d = __builtin_sqrt(2.0);`. g++ and clang ran nothing at start-up for\n\
         the constants of templates that we checked in LLVM.\n\n\
         Known to be too high, also \"in any case\": a variable of a template that is named only in\n\
         a template that nothing instantiates counts, and no compiler starts it. A member that is\n\
         marked `used` and not `constexpr` counts once its class is instantiated: g++ starts it,\n\
         clang does not, and no compiler does if its value is a constant or if it has no\n\
         definition.\n\n\
         scripts/census-objects.py asks the objects of your build what your compiler starts, and\n\
         compares them with `starts.jsonl` unit by unit."
    );
}

/// What the run of this command did.
fn run_line(t: &mut String, run: &RunRecord) {
    // A killed unit is tried again, so a unit can have more than one job.
    let read: HashSet<Digest> = run.jobs.iter().map(|j| j.observer).collect();
    let peaks: Vec<u64> = run.jobs.iter().map(|j| j.peak_rss).filter(|p| *p > 0).collect();
    let mib = |bytes: u64| bytes >> 20;
    let cpu: u64 = run.jobs.iter().map(|j| j.cpu_ns).sum();
    let _ = writeln!(
        t,
        "\nThis run tried {} unit(s), with {} process(es) in {} s, at most {} at once: {} s of\n\
         CPU, memory of a parser {} MiB on average and {} MiB at most.",
        read.len(),
        run.jobs.len(),
        run.run.wall_ns / 1_000_000_000,
        run.run.workers_max,
        cpu / 1_000_000_000,
        mib(peaks.iter().sum::<u64>() / (peaks.len() as u64).max(1)),
        mib(peaks.iter().copied().max().unwrap_or(0))
    );
}

/// A line for each of the 20 most frequent `rows`, and one for the rest.
fn table(t: &mut String, rows: impl Iterator<Item = (String, u64)>) {
    let mut rows: Vec<_> = rows.collect();
    rows.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    for (what, n) in rows.iter().take(20) {
        let _ = writeln!(t, "{n:>9}  {what}");
    }
    let rest = rows.get(20..).unwrap_or_default();
    if !rest.is_empty() {
        let n: u64 = rest.iter().map(|(_, n)| n).sum();
        let _ = writeln!(t, "{n:>9}  {} other kinds", rest.len());
    }
}

/// The kind of an error: its text without the place, the quoted names and
/// the numbers. It can still have text of the user, as that of `#error`.
fn class(message: &str) -> String {
    let line = message.lines().next().unwrap_or_default();
    let text = unplaced(line);
    let text = text.split_once("error: ").map_or(text, |(_, text)| text);
    let mut out = String::new();
    let mut quote = None;
    for c in text.chars() {
        match quote {
            Some(end) if c == end => {
                quote = None;
                out.push_str("...");
                out.push(c);
            }
            Some(_) => {}
            None => {
                if c == '\'' || c == '"' || c == '`' {
                    quote = Some(c);
                }
                if !c.is_ascii_digit() {
                    out.push(c);
                } else if !out.ends_with('N') {
                    out.push('N');
                }
            }
        }
    }
    out.chars().take(100).collect()
}

/// `line` without the `<file>:<line>:<column>: ` before it.
fn unplaced(line: &str) -> &str {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    for (at, _) in line.match_indices(": ") {
        let mut place = line[..at].rsplitn(3, ':');
        if place.next().is_some_and(number) && place.next().is_some_and(number) {
            return &line[at + 2..];
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_has_no_place_no_quoted_name_and_no_number() {
        for (message, expected) in [
            ("/a/b.cpp:3:10: fatal error: 'c/d.h' file not found", "'...' file not found"),
            ("b.cpp:3:10: error: expected 12 arguments, have 3", "expected N arguments, have N"),
            ("/a: b/c.cpp:3:10: use of 'x' in 'y'", "use of '...' in '...'"),
            ("no place: at all", "no place: at all"),
            ("", ""),
        ] {
            assert_eq!(class(message), expected);
        }
    }

    #[test]
    fn a_damaged_answer_is_none() {
        let unread = Parse::Unread { rejected: false, message: "m".to_owned() };
        let answer = Answer { library: None, parse: unread };
        let bytes = answer.encode();
        assert_eq!(Answer::decode(&bytes), Some(answer));
        assert_eq!(Answer::decode(&bytes[..bytes.len() - 1]), None);
        assert_eq!(Answer::decode(&[]), None);
        assert_eq!(Answer::decode(&[7]), None);
        for doubt in [
            None,
            Some(CompilerDoubt::OtherGcc),
            Some(CompilerDoubt::NotRecognized),
            Some(CompilerDoubt::NotFound),
        ] {
            for headers in [None, Some("/usr/include/c++/14".to_owned())] {
                let library = Some(CxxLibrary { headers, doubt });
                let read = Answer { library, parse: Parse::Read(StartUp::default()) };
                assert_eq!(Answer::decode(&read.encode()), Some(read));
            }
        }
    }

    #[test]
    fn a_job_server_with_descriptors_is_named() {
        for (flags, expected) in [
            ("", None),
            ("-j8", None),
            ("-j --jobserver-auth=fifo:/tmp/f", None),
            ("-j --jobserver-auth=3,4", Some("--jobserver-auth=3,4")),
            ("--jobserver-fds=3,4 -j", Some("--jobserver-fds=3,4")),
            ("--jobserver-auth=3,4 --jobserver-auth=fifo:/tmp/f", None),
        ] {
            assert_eq!(other_job_server(flags), expected, "{flags}");
        }
    }
}
