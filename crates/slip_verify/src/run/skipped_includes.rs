//! The run's fold of the skipped `#include`s and `#embed`s of read-only files
//! (`spec/verify.md` §2.1 limit (iii), §9.4; WP-242): each one that names
//! an owned file or may (a macro operand), with how many observers skipped it, and the read-only
//! files others name that no observer of the run read; and the openers an
//! owned macro decides that a closed world lets through. Whether one refuses
//! was decided by the walk; nothing here affects a verdict.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use slip_model::json::Value;
use slip_model::ownership::{SkippedGroup, SkippedInclude, SkippedIncludes};

use super::world::World;
use super::{TEXT_MAX, bytes, obj, path, text, uv};

/// Skipped includes of read-only files that name an owned or rebuilt file, or
/// have a macro operand: the sum over them of the observers that skipped each (§7.2, §9.6).
pub const SKIPPED_INCLUDES_COUNTER: &str = "verify.ownership.skipped_includes";
/// Read-only files that skipped includes name and no observer read (§9.6).
pub const SKIPPED_INCLUDE_UNREAD_COUNTER: &str = "verify.ownership.skipped_include_unread_files";
/// Of these, the ones with a macro operand (§9.6).
pub const SKIPPED_INCLUDE_MACRO_COUNTER: &str = "verify.ownership.skipped_include_macros";

/// Observers with an indeterminate order because of a skipped include (§9.6).
pub const SKIPPED_INCLUDE_REFUSED_COUNTER: &str =
    "verify.ownership.skipped_include_refused_observers";

/// Openers in a read-only context that an owned macro decides and the closed
/// world lets through: the sum over them of the observers (§9.6).
pub const SKIPPED_GROUPS_COUNTER: &str = "verify.ownership.skipped_groups";

/// What such a skipped include does to an observer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Answer {
    /// The observer's order is indeterminate.
    Refused,
    /// The same where no rule matched a key and none is a namespace rule: the
    /// limit `open_configuration` (§9.3).
    Limit,
    /// The run's closed world holds.
    ClosedWorld,
}

impl Answer {
    fn name(self) -> &'static str {
        match self {
            Answer::Refused => "refused",
            Answer::Limit => "limit open_configuration",
            Answer::ClosedWorld => "closed world",
        }
    }
}

/// The report's word for the directive.
fn directive(x: &SkippedInclude) -> &'static str {
    if x.embed { "embed" } else { "include" }
}

/// The report's words for a place.
fn place(file: &[u8], line: u64, column: u64) -> String {
    if line == 0 {
        "an unknown place".to_owned()
    } else {
        format!("{}:{line}:{column}", path(file))
    }
}

/// The readers of one skipped include.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Readers {
    observers: u64,
    /// The first in plan order: its position and main file.
    first: (u64, Vec<u8>),
}

/// See the module.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fold {
    named: BTreeMap<(Answer, SkippedInclude), Readers>,
    unread: BTreeSet<Vec<u8>>,
    read: BTreeSet<Vec<u8>>,
    /// The plan positions of the observers one refuses.
    refused_observers: BTreeSet<u64>,
    /// The openers a closed world lets through.
    groups: BTreeMap<SkippedGroup, Readers>,
}

/// Counts the observer at `first` as a reader of `key`.
fn read_by<K: Ord>(map: &mut BTreeMap<K, Readers>, key: K, first: &(u64, Vec<u8>)) {
    let slot = map.entry(key).or_insert_with(|| Readers { observers: 0, first: first.clone() });
    slot.observers += 1;
    if *first < slot.first {
        slot.first = first.clone();
    }
}

impl Fold {
    /// Adds what the walk of the observer at plan position `position` said.
    /// `limit`: the cause it holds bars nothing.
    pub(super) fn add(&mut self, position: u64, main: &[u8], said: &SkippedIncludes, limit: bool) {
        let first = (position, main.to_vec());
        for g in &said.groups {
            read_by(&mut self.groups, g.clone(), &first);
        }
        for x in &said.named {
            let answer = match (x.refused, limit) {
                (false, _) => Answer::ClosedWorld,
                (true, true) => Answer::Limit,
                (true, false) => Answer::Refused,
            };
            if answer == Answer::Refused {
                self.refused_observers.insert(position);
            }
            read_by(&mut self.named, (answer, x.clone()), &first);
        }
        for p in &said.unread {
            if !self.unread.contains(p) {
                self.unread.insert(p.clone());
            }
        }
    }

    /// Adds the subject path of a file an observer of the run read.
    pub(super) fn add_read(&mut self, file: std::borrow::Cow<'_, [u8]>) {
        if !self.read.contains(&*file) {
            self.read.insert(file.into_owned());
        }
    }

    /// Nothing to report.
    pub fn is_empty(&self) -> bool {
        self.named.is_empty() && self.groups.is_empty() && self.unread_files().next().is_none()
    }

    /// The includes that name an owned file or have a macro operand, each
    /// with its observers.
    pub fn named(&self) -> impl Iterator<Item = (Answer, &SkippedInclude, u64)> {
        self.named.iter().map(|((answer, x), r)| (*answer, x, r.observers))
    }

    /// The openers a closed world lets through, each with its observers.
    pub fn groups(&self) -> impl Iterator<Item = (&SkippedGroup, u64)> {
        self.groups.iter().map(|(g, r)| (g, r.observers))
    }

    /// The places that rest on the declaration that no other build exists,
    /// each once however many observers skip it: the openers of
    /// [`Self::groups`], and the includes answered with the closed world that
    /// are none of these (a macro operand can be both, for two observers).
    fn on_the_declaration(&self) -> (usize, usize) {
        let groups: BTreeSet<_> = self.groups.keys().map(|g| (&g.file, g.line, g.column)).collect();
        let includes: BTreeSet<_> = self
            .named()
            .filter(|(answer, ..)| *answer == Answer::ClosedWorld)
            .map(|(_, x, _)| (&x.file, x.line, x.column))
            .filter(|place| !groups.contains(place))
            .collect();
        (groups.len(), includes.len())
    }

    /// Some include made an observer indeterminate.
    pub fn refused(&self) -> bool {
        !self.refused_observers.is_empty()
    }

    /// The read-only files skipped includes name that no observer read.
    pub fn unread_files(&self) -> impl Iterator<Item = &[u8]> {
        self.unread.difference(&self.read).map(Vec::as_slice)
    }

    /// The counters of §9.6 that are not 0.
    pub(super) fn counters(&self) -> impl Iterator<Item = (&'static str, u64)> {
        [
            (SKIPPED_INCLUDES_COUNTER, self.named().map(|(_, _, n)| n).sum()),
            (
                SKIPPED_INCLUDE_MACRO_COUNTER,
                self.named().filter(|(_, x, _)| x.target.is_empty()).map(|(_, _, n)| n).sum(),
            ),
            (SKIPPED_INCLUDE_UNREAD_COUNTER, self.unread_files().count() as u64),
            (SKIPPED_INCLUDE_REFUSED_COUNTER, self.refused_observers.len() as u64),
            (SKIPPED_GROUPS_COUNTER, self.groups().map(|(_, n)| n).sum()),
        ]
        .into_iter()
        .filter(|&(_, n)| n > 0)
    }

    /// The `skipped include` lines of §9.4: one per include that names an
    /// owned file, at most [`TEXT_MAX`], the refusing ones first; the two
    /// ways out when one refuses; then a line per opener the closed world
    /// lets through, at most [`TEXT_MAX`], the number of places that rest on
    /// the declaration, and the count that refuses nothing.
    pub fn text(&self, world: &World, out: &mut String) {
        for ((answer, x), readers) in self.named.iter().take(TEXT_MAX) {
            let at = place(&x.file, x.line, x.column);
            let what = match (&*x.target, x.found) {
                ([], _) => "has a macro operand and may name any file".to_owned(),
                (target, true) => format!("names owned {}", path(target)),
                (target, false) => format!("is not found and may name owned {}", path(target)),
            };
            let _ = writeln!(
                out,
                "skipped {} {} at {at} {what} in {} observer(s) (first {}): {}",
                directive(x),
                text(&x.written),
                readers.observers,
                path(&readers.first.1),
                answer.name(),
            );
        }
        if let Some(more) = self.named.len().checked_sub(TEXT_MAX).filter(|&n| n > 0) {
            let _ = writeln!(out, "skipped include: {more} more (see the report)");
        }
        if self.refused() {
            let _ = writeln!(
                out,
                "skipped include: {} observer(s) refused for one ({SKIPPED_INCLUDE_REFUSED_COUNTER})",
                self.refused_observers.len(),
            );
        }
        let lacks = world.lacks();
        if self.refused() && lacks.is_empty() {
            out.push_str(
                "skipped include: a build of the read-only file with other flags may read \
                 owned code. If every build that uses these files is in the run, leave out \
                 `--open-world`: the closed world says that no other build exists. If that \
                 library's own build is not in the \
                 run, put it there first.\n",
            );
        } else if self.refused() {
            let _ = writeln!(
                out,
                "skipped include: a build of the read-only file with other flags may read \
                 owned code, and the closed world does not hold: {}. Let the run read every \
                 command of the database (no `--only` or `--limit`, each command one that Slip \
                 can read), or take the entry out of the database.",
                lacks.join("; "),
            );
        }
        for (g, readers) in self.groups.iter().take(TEXT_MAX) {
            let _ = writeln!(
                out,
                "skipped group at {} turns on an owned macro in {} observer(s) (first {}): {}",
                place(&g.file, g.line, g.column),
                readers.observers,
                path(&readers.first.1),
                Answer::ClosedWorld.name(),
            );
        }
        if let Some(more) = self.groups.len().checked_sub(TEXT_MAX).filter(|&n| n > 0) {
            let _ = writeln!(out, "skipped group: {more} more (see the report)");
        }
        let (groups, includes) = self.on_the_declaration();
        if groups + includes > 0 {
            let _ = writeln!(
                out,
                "closed world: {} place(s) rest on the declaration ({groups} skipped group(s), \
                 {includes} skipped include(s))",
                groups + includes,
            );
        }
        let unread = self.unread_files().count();
        if unread > 0 {
            let _ = writeln!(
                out,
                "note: {SKIPPED_INCLUDE_UNREAD_COUNTER} {unread} (a skipped include of a \
                 read-only file names it and no observer reads it; what it includes is not \
                 known; not refused, limit (iii))"
            );
        }
    }

    /// The `skipped_includes` member of the JSON report (§9.4); `None` when
    /// there is nothing to say.
    pub fn to_json(&self) -> Option<Value> {
        if self.is_empty() {
            return None;
        }
        let named = self
            .named
            .iter()
            .map(|((answer, x), readers)| {
                obj(vec![
                    ("file", bytes(&x.file)),
                    ("line", uv(x.line)),
                    ("column", uv(x.column)),
                    ("directive", Value::Str(directive(x).to_owned())),
                    ("written", Value::Str(x.written.clone())),
                    ("target", if x.target.is_empty() { Value::Null } else { bytes(&x.target) }),
                    ("found", Value::Bool(x.found)),
                    ("answer", Value::Str(answer.name().to_owned())),
                    ("observers", uv(readers.observers)),
                    ("first", bytes(&readers.first.1)),
                ])
            })
            .collect();
        let groups = self
            .groups
            .iter()
            .map(|(g, readers)| {
                obj(vec![
                    ("file", bytes(&g.file)),
                    ("line", uv(g.line)),
                    ("column", uv(g.column)),
                    ("answer", Value::Str(Answer::ClosedWorld.name().to_owned())),
                    ("observers", uv(readers.observers)),
                    ("first", bytes(&readers.first.1)),
                ])
            })
            .collect();
        let (g, i) = self.on_the_declaration();
        Some(obj(vec![
            ("named", Value::Array(named)),
            ("groups", Value::Array(groups)),
            ("closed_world_places", uv((g + i) as u64)),
            ("refused_observers", uv(self.refused_observers.len() as u64)),
            ("unread_files", Value::Array(self.unread_files().map(bytes).collect())),
        ]))
    }
}
