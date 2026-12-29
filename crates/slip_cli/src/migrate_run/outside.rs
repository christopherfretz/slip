//! The commands of the database that the front end does not take, before an
//! image is published (`spec/landed/migrate/WP-713.md` §1 and §8): nothing
//! compares them, so none of them may read a file that the image changes.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Instant;

use slip_cdb::database::{Entry, read_json};
use slip_cdb::normalise::LAUNCHERS;
use slip_model::hash::content_digest;
use slip_model::{Command, Digest, Excluded, Observer, Plan};
use slip_spelling::real_path;

use super::super::emitted::{Asked, Judge, Outside};
use super::{Value, json_obj, json_u64};
use crate::args::RunArgs;
use crate::commands;

/// How the command line and the output name the compiler of an entry that has
/// no command.
const NO_COMMAND: &str = "(no command)";

/// What is said of one that nothing compares and that an option releases.
const NOT_COMPARED: &str = "not compared, released by option";

/// One such command.
#[derive(Clone, Debug)]
struct Row {
    main: String,
    /// The identity of its command.
    id: Option<Digest>,
    /// As written.
    compiler: String,
    said: Asked,
    /// The command line publishes in spite of it.
    released: bool,
    /// By the option for its compiler, and not by one for this command.
    with_compiler: bool,
}

impl Row {
    /// The changed file that it reads, if it says what it reads.
    fn reads<'a>(&self, changed: impl IntoIterator<Item = &'a PathBuf>) -> Option<&'a Path> {
        let Asked::Reads(files) = &self.said else { return None };
        changed.into_iter().find(|file| files.contains(*file)).map(PathBuf::as_path)
    }

    /// The option that lets an image pass although nothing compares this.
    fn option(&self) -> Option<String> {
        if self.said == Asked::NotCompiled {
            Some(format!("--allow-not-compiled={}", self.compiler))
        } else if self.with_compiler {
            Some(format!("--allow-not-asked={}", self.compiler))
        } else {
            self.released.then(|| format!("--publish-unconfirmed={}", self.main))
        }
    }
}

/// Those of the run, and what their compilers said once.
#[derive(Clone, Debug, Default)]
pub(super) struct Rows {
    commands: Vec<Row>,
    processes: u64,
    seconds: f64,
}

/// The identity and the main file of each of `outside` that has a command.
pub(super) fn ids(outside: &[Outside]) -> impl Iterator<Item = (Digest, &[u8])> {
    let id = |o: &Outside| o.command.as_ref().ok().map(Command::observer_id);
    outside.iter().filter_map(move |o| Some((id(o)?, o.main.as_slice())))
}

/// Why one of [`Rows`] holds an image: the row, and the changed file that it
/// reads, or `None` if it does not say what it reads.
pub(super) type Held = (usize, Option<PathBuf>);

/// The entries of `plan` that have no observer, apart from those that the
/// selection of the command line leaves out.
pub(super) fn of_plan(plan: &Plan, run: &RunArgs) -> (Vec<Outside>, Vec<String>) {
    let (mut taken, mut left) = (Vec::new(), Vec::new());
    for (at, configuration) in plan.configurations.iter().enumerate() {
        let mut excluded =
            plan.excluded.iter().filter(|row| row.configuration == at as u64).peekable();
        if excluded.peek().is_none() {
            continue;
        }
        let bytes = fs::read(OsStr::from_bytes(&configuration.database.path)).ok();
        // Another database than that of the plan: its entries are not known.
        let bytes = bytes.filter(|b| content_digest(b) == configuration.database.content);
        let entries = bytes.and_then(|b| read_json(&b).ok()).unwrap_or_default();
        for row in excluded {
            let entry = usize::try_from(row.entry).ok().and_then(|at| entries.get(at));
            let outside = of_entry(row, entry.and_then(|entry| entry.as_ref().ok()));
            if run.only.is_empty() || run.only.iter().any(|s| commands::contains(&outside.main, s))
            {
                taken.push(outside);
            } else {
                left.push(String::from_utf8_lossy(&outside.main).into_owned());
            }
        }
    }
    (taken, left)
}

fn of_entry(row: &Excluded, entry: Option<&Entry>) -> Outside {
    let Some(entry) = entry else {
        return Outside { main: row.file.clone(), command: Err(row.detail.clone()) };
    };
    let directory = Path::new(&entry.directory);
    let main = directory.join(&entry.file);
    let main = real_path(&main).unwrap_or(main).as_os_str().as_bytes().to_vec();
    // The words as they stand: what the compiler makes of them is its own.
    let command = slip_cdb::rsp::expand(directory, &entry.arguments).map_err(|e| e.detail);
    let command = command.map(|words| {
        let launcher = |word: &String| {
            let name = word.rsplit('/').next().unwrap_or_default();
            LAUNCHERS.contains(&name)
        };
        let last = words.len().saturating_sub(1);
        let first = words.iter().take(last).take_while(|word| launcher(word)).count();
        Command {
            directory: entry.directory.as_bytes().to_vec(),
            argv: words[first..].iter().map(|word| word.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        }
    });
    Outside { main, command }
}

impl Rows {
    /// Asks the compiler of each of `outside` what it reads.
    pub fn ask(judge: &Judge, outside: &[Outside], err: &mut dyn Write) -> Self {
        if outside.is_empty() {
            return Self::default();
        }
        let start = Instant::now();
        let (said, processes) = judge.ask(outside);
        let seconds = start.elapsed().as_secs_f64();
        let rows = outside.iter().zip(said).map(|(entry, said)| {
            let argv0 = entry.command.as_ref().ok().and_then(|command| command.argv.first());
            Row {
                main: String::from_utf8_lossy(&entry.main).into_owned(),
                id: entry.command.as_ref().ok().map(Command::observer_id),
                compiler: argv0
                    .map_or(NO_COMMAND.into(), |word| String::from_utf8_lossy(word).into_owned()),
                said,
                released: false,
                with_compiler: false,
            }
        });
        let rows = Self { commands: rows.collect(), processes, seconds };
        let _ = writeln!(err, "slip: {}", rows.line());
        for (compiler, group) in rows.silent(|_| true) {
            let _ = writeln!(
                err,
                "slip: {}; an image that changes a file is not published without \
                 `--allow-not-asked={compiler}`",
                group.text(compiler)
            );
        }
        rows
    }

    /// Notes what the command line releases: readers by `ids`, and those that
    /// do not say what they read by their `compilers`. The error is one of
    /// these that no command names.
    pub fn release(
        &mut self,
        ids: &BTreeSet<Digest>,
        compilers: &BTreeSet<Vec<u8>>,
    ) -> Result<(), String> {
        let named =
            |given: &&Vec<u8>| self.commands.iter().any(|r| r.compiler.as_bytes() == **given);
        if let Some(given) = compilers.iter().find(|given| !named(given)) {
            return Err(format!(
                "--allow-not-asked: the front end takes every command of `{}`",
                String::from_utf8_lossy(given)
            ));
        }
        for row in &mut self.commands {
            let group =
                matches!(row.said, Asked::Silent(_)) && compilers.contains(row.compiler.as_bytes());
            row.with_compiler = group;
            row.released = group || row.id.is_some_and(|id| ids.contains(&id));
        }
        Ok(())
    }

    /// How many of the commands compile `main`.
    pub fn of_main(&self, main: &str) -> usize {
        self.commands.iter().filter(|row| row.main == main).count()
    }

    /// What holds an image that changes `changed`, released or not.
    pub fn held(&self, changed: &BTreeMap<PathBuf, Vec<u8>>) -> Vec<Held> {
        if changed.is_empty() {
            return Vec::new();
        }
        let held = self.commands.iter().enumerate().filter_map(|(at, row)| match &row.said {
            Asked::Reads(_) => Some((at, Some(row.reads(changed.keys())?.to_owned()))),
            Asked::Silent(_) | Asked::NotCompiled => Some((at, None)),
        });
        held.collect()
    }

    /// Whether `held` lets an image pass: each of them is released.
    pub fn passes(&self, held: &[Held]) -> bool {
        held.iter().all(|(at, _)| {
            self.commands
                .get(*at)
                .is_some_and(|row| row.released || matches!(row.said, Asked::NotCompiled))
        })
    }

    fn silent(&self, which: impl Fn(&Row) -> bool) -> BTreeMap<&str, Silent<'_>> {
        let mut groups: BTreeMap<&str, Silent<'_>> = BTreeMap::new();
        for row in self.commands.iter().filter(|row| which(row)) {
            if let Asked::Silent(why) = &row.said {
                let group = groups.entry(&row.compiler).or_insert(Silent {
                    commands: 0,
                    first: &row.main,
                    why,
                });
                group.commands += 1;
            }
        }
        groups
    }

    fn line(&self) -> String {
        let not = self.commands.iter().filter(|r| !matches!(r.said, Asked::Reads(_))).count();
        format!(
            "the front end does not take {} command(s) of the database: the compiler says of {} \
             which files it reads, not of {not}; {} process(es), {:.1} s",
            self.commands.len(),
            self.commands.len() - not,
            self.processes,
            self.seconds
        )
    }

    /// Why nothing is published with `held`, by command, or by compiler for
    /// those that do not say what they read.
    /// `observers` are the readers of the run.
    pub fn refusals(&self, held: &[Held], observers: &[Observer]) -> Vec<String> {
        let name = |row: &Row| {
            let same = observers.iter().filter(|o| o.main.path == row.main.as_bytes()).count();
            let only = same + self.of_main(&row.main) == 1;
            row.id.filter(|_| !only).map_or(row.main.clone(), |id| id.to_string())
        };
        let open = |at: &usize| self.commands.get(*at).filter(|row| !row.released);
        let mut lines: Vec<String> = held
            .iter()
            .filter_map(|(at, file)| {
                let (row, file) = (open(at)?, file.as_ref()?);
                Some(format!(
                    "not confirmed {}: the front end does not take this command of {}, whose \
                     compiler reads {}, which the image changes; nothing is published, \
                     --publish-unconfirmed={} publishes it as it is",
                    row.main,
                    row.compiler,
                    file.display(),
                    name(row)
                ))
            })
            .collect();
        if held.iter().any(|(_, file)| file.is_none()) {
            let groups = self.silent(|row| !row.released);
            lines.extend(groups.into_iter().map(|(compiler, group)| {
                format!(
                    "not confirmed {}; nothing is published. Build first what the commands need, \
                     or --allow-not-asked={compiler} publishes without their answer",
                    group.text(compiler)
                )
            }));
        }
        lines
    }

    /// A line for each command, or compiler, that is published in spite of
    /// `held`.
    pub fn not_confirmed(&self, held: &[Held], compilers: &BTreeSet<Vec<u8>>) -> Vec<String> {
        let mut mains: BTreeMap<&str, u64> = BTreeMap::new();
        let mut groups: BTreeMap<&str, u64> = BTreeMap::new();
        for row in held.iter().filter_map(|(at, _)| self.commands.get(*at)).filter(|r| r.released) {
            let group =
                matches!(row.said, Asked::Silent(_)) && compilers.contains(row.compiler.as_bytes());
            let (to, name) =
                if group { (&mut groups, &row.compiler) } else { (&mut mains, &row.main) };
            *to.entry(name).or_default() += 1;
        }
        let mains = mains.iter().map(|(main, n)| format!("NOT CONFIRMED: {n} commands, {main}"));
        let groups = groups.iter().map(|(compiler, n)| {
            format!(
                "NOT CONFIRMED: {n} commands, {compiler}, which does not say what files they read"
            )
        });
        mains.chain(groups).collect()
    }

    /// The compilers of `held` that are not on the machine, one per command.
    pub fn not_compiled<'a>(&'a self, held: &'a [Held]) -> impl Iterator<Item = &'a str> {
        let rows = held.iter().filter_map(|(at, _)| self.commands.get(*at));
        rows.filter(|row| row.said == Asked::NotCompiled).map(|row| row.compiler.as_str())
    }

    /// Those of `held` that an option releases, each with that option. Nothing
    /// compares them, and none of them speaks for or against a reader (WP-794).
    fn not_compared<'a>(&'a self, held: &'a [Held]) -> impl Iterator<Item = (&'a Row, String)> {
        let rows = held.iter().filter_map(|(at, _)| self.commands.get(*at));
        rows.filter_map(|row| Some((row, row.option()?)))
    }

    /// The same for the record of an image.
    pub fn not_compared_json<'a>(&'a self, held: &'a [Held]) -> impl Iterator<Item = Value> + 'a {
        self.not_compared(held).map(|(row, option)| {
            json_obj(vec![
                ("observer", row.id.map_or(Value::Null, |id| Value::Str(id.to_string()))),
                ("main", Value::Str(row.main.clone())),
                ("result", Value::Str(NOT_COMPARED.into())),
                ("compiler", Value::Str(row.compiler.clone())),
                ("option", Value::Str(option)),
            ])
        })
    }

    /// The same as a line of the output.
    pub fn not_compared_line(&self, held: &[Held]) -> Option<String> {
        let mut options: BTreeMap<String, u64> = BTreeMap::new();
        for (_, option) in self.not_compared(held) {
            *options.entry(option).or_default() += 1;
        }
        let all: u64 = options.values().sum();
        let each: Vec<String> = options.iter().map(|(o, n)| format!("{n} by {o}")).collect();
        (all > 0).then(|| {
            format!(
                "{NOT_COMPARED}: {all} command(s) that the front end does not take, {}",
                each.join(", ")
            )
        })
    }

    /// For the summary: the counts, the commands that read a file which the
    /// image changes, and the groups that do not say what they read.
    pub fn json(&self, held: &[Held]) -> Value {
        let text = |s: &str| Value::Str(s.to_owned());
        let reads = held.iter().filter_map(|(at, file)| {
            let (row, file) = (self.commands.get(*at)?, file.as_ref()?);
            Some(json_obj(vec![
                ("observer", row.id.map_or(Value::Null, |id| Value::Str(id.to_string()))),
                ("main", text(&row.main)),
                ("compiler", text(&row.compiler)),
                ("file", Value::Str(file.display().to_string())),
                ("released", Value::Bool(row.released)),
            ]))
        });
        let groups = self.silent(|_| true).into_iter().map(|(compiler, group)| {
            let of = |row: &&Row| row.compiler == compiler && matches!(row.said, Asked::Silent(_));
            let rows = self.commands.iter().filter(of);
            json_obj(vec![
                ("compiler", text(compiler)),
                ("commands", json_u64(group.commands)),
                ("reason", text(group.why)),
                ("released", Value::Bool(rows.clone().all(|row| row.released))),
                ("mains", Value::Array(rows.map(|row| text(&row.main)).collect())),
            ])
        });
        json_obj(vec![
            ("commands", json_u64(self.commands.len() as u64)),
            ("processes", json_u64(self.processes)),
            ("seconds", Value::Float(self.seconds)),
            ("read_changed", Value::Array(reads.collect())),
            ("not_asked", Value::Array(groups.collect())),
            ("not_compared", json_u64(self.not_compared(held).count() as u64)),
        ])
    }

    /// The line of the output, if there is any such command.
    pub fn output(&self) -> Option<String> {
        (!self.commands.is_empty()).then(|| self.line())
    }
}

/// Commands of one compiler that does not say what they read.
#[derive(Debug)]
struct Silent<'a> {
    commands: u64,
    /// The main file of the first, and its reason.
    first: &'a str,
    why: &'a str,
}

impl Silent<'_> {
    fn text(&self, compiler: &str) -> String {
        format!(
            "{} command(s) of {compiler}, which the front end does not take: it is not known what \
             files they read, first {}: {}",
            self.commands, self.first, self.why
        )
    }
}

/// The readers that the selection of the command line leaves out, which are
/// not compared.
pub(super) fn not_selected(plan: &Plan, selected: &[Observer], outside: &[String]) -> Vec<String> {
    let taken: BTreeSet<Digest> = selected.iter().map(|o| o.id).collect();
    let left = plan.observers.iter().filter(|o| !taken.contains(&o.id));
    let mut mains: Vec<String> = left
        .map(|o| String::from_utf8_lossy(&o.main.path).into_owned())
        .chain(outside.iter().cloned())
        .collect();
    mains.sort();
    mains
}

#[cfg(test)]
mod tests;
