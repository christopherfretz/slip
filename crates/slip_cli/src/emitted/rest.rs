//! What the commands emit that an image does not reach
//! (`spec/landed/migrate/WP-862.md` §2, rule 2).
//!
//! No edit changes their text, so the text of the source is that of the image
//! too, and each symbol in it is kept. One compile of a command is enough for
//! the run: its symbols stay here, also while an image reaches it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use slip_model::Digest;

use super::identity::Symbols;

/// The symbols of the sources of commands.
#[derive(Debug, Default)]
pub(super) struct Sources {
    /// The place of each symbol in the lists of `of`.
    numbers: HashMap<Box<str>, u32>,
    /// By command. An error is why there is no text.
    of: BTreeMap<Digest, Result<Box<[u32]>, String>>,
}

impl Sources {
    pub fn has(&self, command: &Digest) -> bool {
        self.of.contains_key(command)
    }

    pub fn add(&mut self, command: Digest, symbols: Result<&Symbols<'_>, String>) {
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
    pub fn silent(&self, command: &Digest) -> Option<&str> {
        self.of.get(command)?.as_ref().err().map(String::as_str)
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
    /// The CPU time of these; `None` where the system does not say it.
    pub cpu: Option<Duration>,
    /// The commands without a text, by their main files and ids, and why.
    pub silent: BTreeMap<(String, Digest), String>,
}
