//! The changed stringized macro arguments of one compared image
//! (`spec/verify.md` §4.4, §7.1), as every command names them.

use std::fmt::Write as _;

use slip_model::Digest;
use slip_model::json::Value;

use super::{Report, TEXT_MAX, bytes, digest, obj, path, text, uv};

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

/// The string notes of a report, in its order: by name, then key. They
/// outlive the report, so a command can name the strings of the image it
/// publishes (`spec/migrate.md` §8.4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StringNotes(Vec<StringNote>);

impl StringNotes {
    /// How many declarations have a changed literal, each once.
    pub fn changed(&self) -> u64 {
        self.0.len() as u64
    }

    /// Their changed literals together.
    pub fn markers(&self) -> u64 {
        self.0.iter().map(|n| n.count).fold(0, u64::saturating_add)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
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
        obj(vec![
            ("changed", uv(self.changed())),
            ("markers", uv(self.markers())),
            ("listed", Value::Array(self.0.iter().take(limit).map(row).collect())),
        ])
    }

    /// One `note:` line per declaration, at most [`TEXT_MAX`], then how many
    /// more. Empty when no literal changed.
    pub fn lines(&self) -> String {
        let mut out = String::new();
        for n in self.0.iter().take(TEXT_MAX) {
            let _ = writeln!(
                out,
                "note: stringised argument changed {} {} ({})",
                path(&n.file),
                text(&n.name),
                n.count,
            );
        }
        if self.0.len() > TEXT_MAX {
            let _ = writeln!(
                out,
                "note: stringised argument changed: {} more",
                self.0.len() - TEXT_MAX
            );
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
            .map(|(&key, g)| StringNote {
                key,
                name: g.name.clone(),
                file: g.file.clone(),
                count: g.count,
                observers: g.observers,
                first: g.first.clone(),
            })
            .collect();
        notes.sort_by(|a, b| (&a.name, a.key).cmp(&(&b.name, b.key)));
        StringNotes(notes)
    }
}
