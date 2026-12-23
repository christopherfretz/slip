//! The run's fold of the skipped `#include`s of read-only files
//! (`spec/verify.md` §2.1 limit (iii), §9.4; WP-242): each one that names
//! an owned file, with how many observers skipped it, and the read-only
//! files others name that no observer of the run read. Whether one refuses
//! was decided by the walk; nothing here affects a verdict.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use slip_model::json::Value;
use slip_model::ownership::{SkippedInclude, SkippedIncludes};

use super::{TEXT_MAX, bytes, obj, path, text, uv};

/// Skipped includes of read-only files that name an owned or rebuilt file:
/// the sum over them of the observers that skipped each (§7.2, §9.6).
pub const SKIPPED_INCLUDES_COUNTER: &str = "verify.ownership.skipped_includes";
/// Read-only files that skipped includes name and no observer read (§9.6).
pub const SKIPPED_INCLUDE_UNREAD_COUNTER: &str = "verify.ownership.skipped_include_unread_files";
/// Skipped includes whose operand is a macro, summed over observers (§9.6).
pub const SKIPPED_INCLUDE_MACRO_COUNTER: &str = "verify.ownership.skipped_include_macros";

/// What a skipped include of an owned file does to an observer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Answer {
    /// The observer's order is indeterminate.
    Refused,
    /// The same for a macro operand: what it names is not known.
    Unverified,
    /// The same where no rule matched a key and none is a namespace rule: the
    /// limit `open_configuration` (§9.3).
    Limit,
    /// The run declares its closed world.
    ClosedWorld,
}

impl Answer {
    fn name(self) -> &'static str {
        match self {
            Answer::Refused => "refused",
            Answer::Unverified => "not verified",
            Answer::Limit => "limit open_configuration",
            Answer::ClosedWorld => "closed world declared",
        }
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
    computed: u64,
}

impl Fold {
    /// Adds what the walk of the observer at plan position `position` said.
    /// `limit`: the cause it holds bars nothing.
    pub(super) fn add(&mut self, position: u64, main: &[u8], said: &SkippedIncludes, limit: bool) {
        for x in &said.named {
            let answer = match (x.refused, limit) {
                (false, _) => Answer::ClosedWorld,
                (true, true) => Answer::Limit,
                (true, false) if x.target.is_empty() => Answer::Unverified,
                (true, false) => Answer::Refused,
            };
            let first = (position, main.to_vec());
            let slot = self
                .named
                .entry((answer, x.clone()))
                .or_insert_with(|| Readers { observers: 0, first: first.clone() });
            slot.observers += 1;
            slot.first = slot.first.clone().min(first);
        }
        for p in &said.unread {
            if !self.unread.contains(p) {
                self.unread.insert(p.clone());
            }
        }
        self.computed = self.computed.saturating_add(said.computed);
    }

    /// Adds the subject path of a file an observer of the run read.
    pub(super) fn add_read(&mut self, file: std::borrow::Cow<'_, [u8]>) {
        if !self.read.contains(&*file) {
            self.read.insert(file.into_owned());
        }
    }

    /// Nothing to report.
    pub fn is_empty(&self) -> bool {
        self.named.is_empty() && self.computed == 0 && self.unread_files().next().is_none()
    }

    /// The includes that name an owned file, or have a macro operand in a
    /// group a command decided, each with its observers.
    pub fn named(&self) -> impl Iterator<Item = (Answer, &SkippedInclude, u64)> {
        self.named.iter().map(|((answer, x), r)| (*answer, x, r.observers))
    }

    /// Some include of an owned file made an observer indeterminate.
    pub fn refused(&self) -> bool {
        self.named.keys().any(|(answer, _)| *answer == Answer::Refused)
    }

    /// The read-only files skipped includes name that no observer read.
    pub fn unread_files(&self) -> impl Iterator<Item = &[u8]> {
        self.unread.difference(&self.read).map(Vec::as_slice)
    }

    /// The counters of §9.6 that are not 0.
    pub(super) fn counters(&self) -> impl Iterator<Item = (&'static str, u64)> {
        [
            (SKIPPED_INCLUDES_COUNTER, self.named().map(|(_, _, n)| n).sum()),
            (SKIPPED_INCLUDE_UNREAD_COUNTER, self.unread_files().count() as u64),
            (SKIPPED_INCLUDE_MACRO_COUNTER, self.computed),
        ]
        .into_iter()
        .filter(|&(_, n)| n > 0)
    }

    /// The `skipped include` lines of §9.4: one per include that names an
    /// owned file, at most [`TEXT_MAX`], the refusing ones first; the two
    /// ways out when one refuses; then the counts that refuse nothing.
    pub fn text(&self, out: &mut String) {
        for ((answer, x), readers) in self.named.iter().take(TEXT_MAX) {
            let at = if x.line == 0 {
                "an unknown place".to_owned()
            } else {
                format!("{}:{}:{}", path(&x.file), x.line, x.column)
            };
            let what = match (&*x.target, x.found) {
                ([], _) => "has a macro operand and may name any file".to_owned(),
                (target, true) => format!("names owned {}", path(target)),
                (target, false) => format!("is not found and may name owned {}", path(target)),
            };
            let _ = writeln!(
                out,
                "skipped include {} at {at} {what} in {} observer(s) (first {}): {}",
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
            out.push_str(
                "skipped include: a build of the read-only file with other flags may read the \
                 owned file. Put that library's own build in the run. Or declare the closed \
                 world (`--closed-world`) if every build that uses these files is in the run.\n",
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
        if self.computed > 0 {
            let _ = writeln!(
                out,
                "note: {SKIPPED_INCLUDE_MACRO_COUNTER} {} (a skipped include of a read-only \
                 file has a macro operand; the file it names is not known; not refused, limit \
                 (iii))",
                self.computed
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
                    ("written", Value::Str(x.written.clone())),
                    ("target", if x.target.is_empty() { Value::Null } else { bytes(&x.target) }),
                    ("found", Value::Bool(x.found)),
                    ("answer", Value::Str(answer.name().to_owned())),
                    ("observers", uv(readers.observers)),
                    ("first", bytes(&readers.first.1)),
                ])
            })
            .collect();
        Some(obj(vec![
            ("named", Value::Array(named)),
            ("unread_files", Value::Array(self.unread_files().map(bytes).collect())),
            ("macro_operands", uv(self.computed)),
        ]))
    }
}
