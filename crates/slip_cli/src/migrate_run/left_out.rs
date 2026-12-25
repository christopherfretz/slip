//! The commands that the plan left out (`spec/migrate.md` §1.1, WP-453): what
//! the user says about them, and the end of a run that has no answer without
//! them. Which they are, `World` decides.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use slip_cdb::database::{Entry, read_json};
use slip_model::{Origin, Plan};
use slip_verify::run::world::World;

use crate::commands::{Failure, Result};

/// A C++ command of the database was not read, and nobody accepted that.
pub(super) const STOP_REASON: &str = "left_out_commands";

/// The commands that one message names.
const SHOWN: usize = 50;

/// The databases of a plan, each read when it is first asked: the plan keeps
/// a left-out command's file as spelled, and not its directory.
pub(super) struct Databases<'a> {
    plan: &'a Plan,
    directories: BTreeMap<u64, Vec<Option<PathBuf>>>,
}

impl<'a> Databases<'a> {
    pub(super) fn new(plan: &'a Plan) -> Databases<'a> {
        Databases { plan, directories: BTreeMap::new() }
    }

    /// `file` of the command `origin`, joined to the command's directory. As
    /// it is when it is absolute or its database is gone.
    pub(super) fn path(&mut self, origin: Origin, file: &[u8]) -> PathBuf {
        let file = Path::new(OsStr::from_bytes(file));
        if file.is_absolute() {
            return file.to_path_buf();
        }
        let plan = self.plan;
        let directories = self.directories.entry(origin.configuration).or_insert_with(|| {
            let of = |i: u64| plan.configurations.get(usize::try_from(i).ok()?);
            let database = of(origin.configuration).map(|c| OsStr::from_bytes(&c.database.path));
            let bytes = database.and_then(|path| std::fs::read(path).ok());
            let entries = bytes.and_then(|bytes| read_json(&bytes).ok()).unwrap_or_default();
            let directory = |entry: Entry| PathBuf::from(entry.directory);
            entries.into_iter().map(|entry| entry.ok().map(directory)).collect()
        });
        let index = usize::try_from(origin.entry).ok();
        let directory = index.and_then(|i| directories.get(i)?.as_ref());
        directory.map_or_else(|| file.to_path_buf(), |d| d.join(file))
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
                    "`--accept-unread {}` names no C++ command that the plan left out",
                    path.display()
                )));
            }
        }
    }
    Ok(())
}

/// Says which commands keep the run from an answer, if any do.
pub(super) fn report(world: &World, err: &mut dyn Write) -> bool {
    let count = world.unanswered().count();
    if count == 0 {
        return false;
    }
    let _ = writeln!(
        err,
        "slip: migrate run: {STOP_REASON}: {count} C++ command(s) of the database not read, so \
         nothing is published:"
    );
    for command in world.unanswered().take(SHOWN) {
        let file = String::from_utf8_lossy(&command.file);
        let _ = writeln!(err, "  {file} ({})", command.why);
    }
    if count > SHOWN {
        let _ = writeln!(err, "  ... and {} more, all in the summary", count - SHOWN);
    }
    let _ = writeln!(
        err,
        "make them readable, or go on without them with `--accept-unread <file or @list>`: what \
         the change does to them is then not checked, and the rest of the run is checked as with \
         `--open-world`"
    );
    true
}
