//! The commands that the plan left out (`spec/migrate.md` §1.1): what
//! the user says about them, and the end of a run that has no answer without
//! them. Which they are, `World` decides.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use slip_cdb::check::{FrontEndCheck as _, Rejection};
use slip_cdb::database::{Entry, read_json};
use slip_cdb::normalise::{Normalised, normalise};
use slip_kiln::KilnCheck;
use slip_model::{Origin, Plan};
use slip_verify::run::world::{LeftOut, World};

use crate::commands::{Failure, Result};

/// A C++ command of the database was not read, and nobody accepted that.
pub(super) const STOP_REASON: &str = "left_out_commands";

const ACCEPT: &str = "--accept-unread";

/// The commands that one message names.
const SHOWN: usize = 50;

/// The databases of a plan, each read when it is first asked: the plan keeps
/// a left-out command's file as spelled, and not the rest of its entry.
pub(super) struct Databases<'a> {
    plan: &'a Plan,
    entries: BTreeMap<u64, Vec<Option<Entry>>>,
}

impl<'a> Databases<'a> {
    pub(super) fn new(plan: &'a Plan) -> Databases<'a> {
        Databases { plan, entries: BTreeMap::new() }
    }

    /// The entry of a command. `None` when it is malformed or its database is
    /// gone.
    fn entry(&mut self, origin: Origin) -> Option<&Entry> {
        let plan = self.plan;
        let entries = self.entries.entry(origin.configuration).or_insert_with(|| {
            let of = |i: u64| plan.configurations.get(usize::try_from(i).ok()?);
            let database = of(origin.configuration).map(|c| OsStr::from_bytes(&c.database.path));
            let bytes = database.and_then(|path| std::fs::read(path).ok());
            let entries = bytes.and_then(|bytes| read_json(&bytes).ok()).unwrap_or_default();
            entries.into_iter().map(std::result::Result::ok).collect()
        });
        entries.get(usize::try_from(origin.entry).ok()?)?.as_ref()
    }

    /// `file` of the command `origin`, joined to the command's directory. As
    /// it is when it is absolute or its entry is not there.
    pub(super) fn path(&mut self, origin: Origin, file: &[u8]) -> PathBuf {
        let file = Path::new(OsStr::from_bytes(file));
        let directory = if file.is_absolute() { None } else { self.entry(origin) };
        directory.map_or_else(|| file.to_path_buf(), |e| Path::new(&e.directory).join(file))
    }

    /// Every option for which the front end refuses the command: it names the
    /// first, so the command is asked again without that one.
    fn refused_options(&mut self, origin: Origin) -> BTreeSet<String> {
        let mut options = BTreeSet::new();
        let entry = self.entry(origin);
        let normalised = entry.map(|e| normalise(&e.directory, &e.arguments, &e.file));
        let Some(Ok(Normalised { mut command, main, .. })) = normalised else { return options };
        while let Err(Rejection::UnsupportedFlag(option)) =
            KilnCheck.check(&command, main.as_os_str().as_bytes())
        {
            let before = command.argv.len();
            command.argv.retain(|word| word != option.as_bytes());
            options.insert(option);
            if command.argv.len() == before {
                break;
            }
        }
        options
    }
}

/// `--accept-unread`: each name is a file, or `@` and a file that lists one
/// on every line. It accepts every left-out command of that file. One that no
/// left-out command has is an error, so a misspelling cannot pass.
pub(super) fn accept(world: &mut World, plan: &Plan, words: &[OsString]) -> Result<()> {
    let mut databases = Databases::new(plan);
    for word in words {
        let names: Vec<Vec<u8>> = match word.as_bytes().strip_prefix(b"@") {
            None => vec![word.as_bytes().to_vec()],
            Some(list) => {
                let list = Path::new(OsStr::from_bytes(list));
                let text = std::fs::read(list)
                    .map_err(|e| Failure::Input(format!("{}: {e}", list.display())))?;
                let lines = text.split(|b| *b == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l));
                lines.filter(|l| !l.is_empty()).map(<[u8]>::to_vec).collect()
            }
        };
        for name in names {
            let path = Path::new(OsStr::from_bytes(&name));
            let real = slip_spelling::real_path(path).ok();
            let absolute = std::path::absolute(path).ok();
            let found = world.accept(|command| {
                let file = databases.path(command.origin, &command.file);
                command.file == name
                    || absolute.as_ref() == Some(&file)
                    || real.is_some() && slip_spelling::real_path(&file).ok() == real
            });
            if !found {
                return Err(Failure::Usage(format!(
                    "`{ACCEPT} {}` names no C++ command that the plan left out",
                    path.display()
                )));
            }
        }
    }
    Ok(())
}

/// Says which commands keep the run from an answer, if any do: one line for
/// each option that the front end refuses, and one for each command that is
/// left out for another reason.
pub(super) fn report(world: &World, plan: &Plan, err: &mut dyn Write) -> bool {
    let count = world.unanswered().count();
    if count == 0 {
        return false;
    }
    let mut databases = Databases::new(plan);
    let mut options: BTreeMap<String, (u64, &LeftOut)> = BTreeMap::new();
    let mut others = Vec::new();
    for command in world.unanswered() {
        let refused = databases.refused_options(command.origin);
        if refused.is_empty() {
            others.push(command);
        }
        for option in refused {
            options.entry(option).or_insert((0, command)).0 += 1;
        }
    }
    let _ = writeln!(
        err,
        "slip: migrate run: {STOP_REASON}: {count} C++ command(s) of the database not read, so \
         nothing is published:"
    );
    for (option, (count, first)) in &options {
        let file = String::from_utf8_lossy(&first.file);
        let _ = writeln!(
            err,
            "  option {option}: {count} command(s), the first {file}; the front end cannot read \
             the option: go on with `{ACCEPT}`, or use a front end that reads it"
        );
    }
    for command in others.iter().take(SHOWN) {
        let file = String::from_utf8_lossy(&command.file);
        let _ = writeln!(err, "  {file} ({})", command.why);
    }
    if others.len() > SHOWN {
        let _ = writeln!(err, "  ... and {} more, all in the summary", others.len() - SHOWN);
    }
    let _ = writeln!(
        err,
        "`{ACCEPT} <file or @list>` goes on without the commands of a file: what the change does \
         to them is then not checked, and the rest of the run is checked as with `--open-world`"
    );
    true
}
