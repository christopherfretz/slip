//! The changed stringized macro arguments of one compared image
//! (`spec/verify.md` §4.4, §7.1), as every command names them.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_model::Digest;
use slip_model::json::Value;

use super::{Report, TEXT_MAX, bytes, digest, obj, path, text, uv};

/// The causes one console line gives.
const CAUSES_MAX: usize = 10;

/// A declaration with a changed stringized argument, over the readers that
/// noted it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringNote {
    pub key: Digest,
    pub name: String,
    pub file: Vec<u8>,
    /// The greatest number of its changed literals in one reader.
    pub count: u64,
    /// How many readers noted it.
    pub observers: u64,
    /// The main file of the first of them in plan order.
    pub first: Vec<u8>,
}

/// The declarations that may hold a changed stringized argument no record
/// places in a declaration.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Unknown {
    /// How many there are, each once: an upper bound.
    declarations: u64,
    /// How many of them have each cause, the most frequent first. One with
    /// several causes counts under each.
    causes: Vec<(String, u64)>,
}

/// The string notes of a report, in its order: by name, then key, then file.
/// They outlive the report, so a command can name the strings of the image it
/// publishes (`spec/migrate.md` §8.4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StringNotes {
    named: Vec<StringNote>,
    unknown: Unknown,
}

impl StringNotes {
    /// How many declarations have a changed literal, each once.
    pub fn changed(&self) -> u64 {
        self.named.len() as u64
    }

    /// The sum of their [`StringNote::count`]s. A template and its
    /// instantiation are two declarations with one literal as written.
    pub fn markers(&self) -> u64 {
        self.named.iter().map(|n| n.count).fold(0, u64::saturating_add)
    }

    /// What `slip migrate run`'s end line says of them; empty when no literal
    /// changed.
    pub fn suffix(&self) -> String {
        let mut out = String::new();
        if self.changed() > 0 {
            let _ = write!(out, ", strings changed {}", self.changed());
        }
        if self.unknown.declarations > 0 {
            let _ = write!(
                out,
                ", strings of at most {} declaration(s) not known",
                self.unknown.declarations
            );
        }
        out
    }

    /// The `strings` object, with every declaration.
    pub fn json(&self) -> Value {
        self.json_up_to(usize::MAX)
    }

    pub(super) fn json_up_to(&self, limit: usize) -> Value {
        let row = |n: &StringNote| {
            obj(vec![
                ("key", digest(&n.key)),
                ("name", Value::Str(n.name.clone())),
                ("file", bytes(&n.file)),
                ("count", uv(n.count)),
                ("observers", uv(n.observers)),
                ("first", bytes(&n.first)),
            ])
        };
        let mut members = vec![
            ("changed", uv(self.changed())),
            ("markers", uv(self.markers())),
            ("listed", Value::Array(self.named.iter().take(limit).map(row).collect())),
        ];
        if self.unknown.declarations > 0 {
            let cause = |(cause, n): &(String, u64)| {
                obj(vec![("cause", Value::Str(cause.clone())), ("declarations", uv(*n))])
            };
            members.push((
                "unknown",
                obj(vec![
                    ("declarations", uv(self.unknown.declarations)),
                    ("causes", Value::Array(self.unknown.causes.iter().map(cause).collect())),
                ]),
            ));
        }
        obj(members)
    }

    /// One `note:` line per declaration, at most [`TEXT_MAX`], then how many
    /// more; then one line for the declarations whose strings are not known.
    /// Empty when no literal changed.
    pub fn lines(&self) -> String {
        let mut out = String::new();
        for n in self.named.iter().take(TEXT_MAX) {
            let _ = writeln!(
                out,
                "note: stringised argument changed {} {} ({})",
                path(&n.file),
                text(&n.name),
                n.count,
            );
        }
        if self.named.len() > TEXT_MAX {
            let _ = writeln!(
                out,
                "note: stringised argument changed: {} more",
                self.named.len() - TEXT_MAX
            );
        }
        if self.unknown.declarations > 0 {
            let causes = &self.unknown.causes;
            let _ = write!(
                out,
                "note: a changed stringised argument is in no declaration known to hold it: \
                 strings of at most {} declaration(s) not known (",
                self.unknown.declarations
            );
            for (i, (cause, n)) in causes.iter().take(CAUSES_MAX).enumerate() {
                let _ = write!(out, "{}{} {n}", if i > 0 { ", " } else { "" }, text(cause));
            }
            if causes.len() > CAUSES_MAX {
                let _ = write!(out, ", {} more", causes.len() - CAUSES_MAX);
            }
            out.push_str(")\n");
        }
        out
    }
}

impl Report {
    /// The changed stringized arguments of the readers this run compared.
    pub fn string_notes(&self) -> StringNotes {
        let mut notes: Vec<_> = self
            .strings
            .iter()
            .map(|((key, file), g)| StringNote {
                key: *key,
                name: g.name.clone(),
                file: file.clone(),
                count: g.count,
                observers: g.observers,
                first: g.first.clone(),
            })
            .collect();
        notes.sort_by(|a, b| (&a.name, a.key, &a.file).cmp(&(&b.name, b.key, &b.file)));
        let mut by_cause: BTreeMap<&str, u64> = BTreeMap::new();
        for cause in self.strings_unknown.values().flatten() {
            *by_cause.entry(cause).or_default() += 1;
        }
        let mut causes: Vec<_> = by_cause.into_iter().map(|(c, n)| (c.to_owned(), n)).collect();
        causes.sort_by(|a, b| (b.1, &a.0).cmp(&(a.1, &b.0)));
        StringNotes {
            named: notes,
            unknown: Unknown { declarations: self.strings_unknown.len() as u64, causes },
        }
    }
}
