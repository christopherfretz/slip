//! All commands of the database, and what those emit that an image does not
//! reach (`spec/landed/migrate/WP-862.md` §2, rule 2).
//!
//! No edit changes their text, so the text of the source is that of the image
//! too, and each symbol in it is kept. One compile of a command is enough for
//! the run: its symbols stay here, also while an image reaches it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use slip_model::{Command, Digest, Observer};

use super::identity::Symbols;

/// A command of the database that the front end does not take.
#[derive(Clone, Debug)]
pub(crate) struct Outside {
    /// Its main file, by its real path if it is there.
    pub main: Vec<u8>,
    /// Without what only launches the compiler. An error is why the entry of
    /// the database has no command.
    pub command: Result<Command, NoText>,
}

/// How a run that stops says that commands are missing.
pub(crate) const DO_NOT_ADD_UP: &str = "commands_do_not_add_up";

/// Every command of every database of a plan. What is asked of all of them is
/// asked of this, and not of those that somebody hands in.
#[derive(Clone, Debug, Default)]
pub(crate) struct Commands {
    observers: Vec<Observer>,
    outside: Vec<Outside>,
    entries: u64,
    changed: Vec<String>,
}

impl Commands {
    /// Those of a plan whose databases have `entries` entries, and the
    /// databases that changed since. The entries are counted apart from the
    /// commands: [`Cover::adds_up`] compares the two. Outside of tests only
    /// `migrate_run::outside::of_plan` calls this.
    pub fn of(
        observers: Vec<Observer>,
        outside: Vec<Outside>,
        entries: u64,
        changed: Vec<String>,
    ) -> Self {
        Self { observers, outside, entries, changed }
    }

    pub fn observers(&self) -> &[Observer] {
        &self.observers
    }

    /// Those that the front end does not take.
    pub fn outside(&self) -> &[Outside] {
        &self.outside
    }

    pub fn entries(&self) -> u64 {
        self.entries
    }

    /// The databases that are not what they were for the plan.
    pub fn changed(&self) -> &[String] {
        &self.changed
    }
}

/// Why nothing is known of the symbols that a command emits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    DoesNotCompile,
    CompilerNotKnown,
    CompilerNotOnMachine,
    NoTextWritten,
    OutOfTimeOrMemory,
    /// The front end does not say which files the reader has.
    NotListed,
    /// The assembler makes names that the text does not show.
    MakesNames,
    /// The assembler reads a file that the text does not show.
    ReadsAnotherFile,
    /// The entry of the database is no command.
    NoCommand,
    DatabaseChanged,
}

impl Kind {
    /// Its name in the summary.
    pub fn name(self) -> &'static str {
        match self {
            Kind::DoesNotCompile => "does_not_compile",
            Kind::CompilerNotKnown => "compiler_not_known",
            Kind::CompilerNotOnMachine => "compiler_not_on_machine",
            Kind::NoTextWritten => "no_text_written",
            Kind::OutOfTimeOrMemory => "out_of_time_or_memory",
            Kind::NotListed => "not_listed",
            Kind::MakesNames => "makes_names",
            Kind::ReadsAnotherFile => "reads_another_file",
            Kind::NoCommand => "no_command",
            Kind::DatabaseChanged => "database_changed",
        }
    }

    pub fn because(self, why: impl Into<String>) -> NoText {
        NoText { kind: self, why: why.into() }
    }
}

/// Why a command has no text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NoText {
    pub kind: Kind,
    pub why: String,
}

impl std::fmt::Display for NoText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.why)
    }
}

impl From<NoText> for String {
    fn from(none: NoText) -> Self {
        none.why
    }
}

/// The entries of the databases, each in one part, by what became of its
/// command when an answer rested on a pair by order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Cover {
    pub entries: u64,
    /// Its two texts were compared.
    pub compared: u64,
    /// The image does not reach it: the text of its source is noted.
    pub noted: u64,
    /// It writes no object.
    pub no_object: u64,
    pub without_text: BTreeMap<Kind, u64>,
    /// A reader that nobody asked about.
    pub not_judged: u64,
}

impl Cover {
    pub fn adds_up(&self) -> bool {
        let parts = [self.compared, self.noted, self.no_object, self.not_judged];
        parts.iter().chain(self.without_text.values()).sum::<u64>() == self.entries
    }
}

/// The symbols of the sources of commands.
#[derive(Debug, Default)]
pub(super) struct Sources {
    /// The place of each symbol in the lists of `of`.
    numbers: HashMap<Box<str>, u32>,
    /// By command. An error is why there is no text.
    of: BTreeMap<Digest, Result<Box<[u32]>, NoText>>,
}

impl Sources {
    pub fn has(&self, command: &Digest) -> bool {
        self.of.contains_key(command)
    }

    pub fn add(&mut self, command: Digest, symbols: Result<&Symbols<'_>, NoText>) {
        let of = symbols.map(|symbols| {
            let number = |symbol: &&str| {
                if let Some(number) = self.numbers.get(*symbol) {
                    return *number;
                }
                let next = u32::try_from(self.numbers.len()).expect("fewer symbols than that");
                self.numbers.insert((*symbol).into(), next);
                next
            };
            symbols.all.iter().map(number).collect()
        });
        self.of.insert(command, of);
    }

    /// Why `command` has no text, if it has none.
    pub fn silent(&self, command: &Digest) -> Option<&NoText> {
        self.of.get(command)?.as_ref().err()
    }

    /// Those of `names` that a source of `commands` holds.
    pub fn hold<'n>(
        &self,
        commands: impl Iterator<Item = Digest>,
        names: impl Iterator<Item = &'n str>,
    ) -> Vec<&'n str> {
        let numbered = names.filter_map(|name| Some((*self.numbers.get(name)?, name)));
        let mut names: HashMap<u32, &str> = numbered.collect();
        let mut held = HashSet::new();
        for symbols in commands.filter_map(|id| self.of.get(&id)?.as_ref().ok()) {
            held.extend(symbols.iter().filter_map(|number| names.remove(number)));
        }
        held.into_iter().collect()
    }
}

/// What the run compiled for the pairs by order alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rest {
    /// The compiles of commands that were not compiled before.
    pub compiled: u64,
    /// The assembler files that were read as they are written.
    pub as_written: u64,
    /// The CPU time of the compiles; `None` where the system does not say it.
    pub cpu: Option<Duration>,
    /// The commands without a text, by their main files and ids, and why.
    pub silent: BTreeMap<(String, Digest), NoText>,
}
