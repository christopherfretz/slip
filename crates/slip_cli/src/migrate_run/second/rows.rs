//! The rows that differ in a reader and that the comparison of its compiled
//! code decides (WP-799): which of them hold the reader all the same, and the
//! list of the released ones.
//!
//! LIMIT: the comparison sees what the commands of the run compile. A row in
//! code that none of them compiles is released and listed. A later
//! instantiation, or a build with other macros, can choose otherwise there.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_model::Digest;
use slip_verify::run::migration::{JudgedRow, RowClass, Undecided};

use super::super::{Value, json_obj, json_u64};

/// Why the rows of a reader bar its acceptance although its compiled code is
/// equal; `None`: they do not. A row without a known place always does. With
/// `hold` (`--hold-unseen-rows`) so does each row of which the reader's own
/// code may not show everything.
pub(super) fn held(rows: &Undecided, hold: bool) -> Option<String> {
    let first = |bars: &dyn Fn(&&JudgedRow) -> bool| {
        let mut found = rows.differing.iter().filter(bars);
        found.next().map(|row| (row, found.count() + 1))
    };
    if let Some((row, n)) = first(&|row| row.class == RowClass::Unknown) {
        return Some(format!(
            "{n} row(s) that differ have no known place: `{}`, {}",
            row.name, row.why
        ));
    }
    let (row, n) = first(&|row| hold && (row.class != RowClass::Compiled || row.further))?;
    Some(format!(
        "--hold-unseen-rows: {n} row(s) that differ are not wholly in code that it compiles: `{}` at {}, {}{}",
        row.name,
        place(row),
        row.class.name(),
        if row.further { ", further places may exist" } else { "" },
    ))
}

fn place(row: &JudgedRow) -> String {
    format!("{}:{}", String::from_utf8_lossy(&row.file), row.line)
}

pub(super) fn json(row: &JudgedRow) -> Value {
    json_obj(vec![
        ("key", Value::Str(row.key.to_string())),
        ("name", Value::Str(row.name.clone())),
        ("row", Value::Str(row.kind_name().to_owned())),
        ("class", Value::Str(row.class.name().to_owned())),
        ("file", Value::Str(String::from_utf8_lossy(&row.file).into_owned())),
        ("line", json_u64(row.line)),
        ("further_places_may_exist", Value::Bool(row.further)),
        ("why", if row.why.is_empty() { Value::Null } else { Value::Str(row.why.clone()) }),
    ])
}

/// The released rows of the accepted readers of one image.
#[derive(Debug, Default)]
pub(super) struct Released<'a> {
    /// The readers with such a row: only the comparison accepts them.
    readers: usize,
    classes: BTreeMap<RowClass, u64>,
    /// By main file, the readers of which a row may have further places, and
    /// how many of their rows.
    further: Vec<(String, u64)>,
    /// What is not wholly in code that its reader compiles, with its readers.
    unseen: BTreeMap<(RowClass, String, &'a str, &'a str), Vec<String>>,
}

impl<'a> Released<'a> {
    /// `readers`: each with its main file.
    pub fn of(
        accepted: impl IntoIterator<Item = (Digest, &'a Undecided)>,
        main: impl Fn(Digest) -> String,
    ) -> Self {
        let mut out = Self::default();
        for (id, rows) in accepted.into_iter().filter(|(_, u)| !u.differing.is_empty()) {
            out.readers += 1;
            let main = main(id);
            for row in &rows.differing {
                *out.classes.entry(row.class).or_default() += 1;
                if row.class != RowClass::Compiled {
                    let at = (row.class, place(row), row.kind_name(), row.name.as_str());
                    out.unseen.entry(at).or_default().push(main.clone());
                }
            }
            let further = rows.differing.iter().filter(|row| row.further).count() as u64;
            if further > 0 {
                out.further.push((main, further));
            }
        }
        out.further.sort();
        out
    }

    pub fn json(&self) -> Value {
        let classes = RowClass::ALL.into_iter().filter(|c| *c != RowClass::Unknown);
        let count = |class| json_u64(self.classes.get(&class).copied().unwrap_or(0));
        let further = self.further.iter().map(|(main, rows)| {
            json_obj(vec![("main", Value::Str(main.clone())), ("rows", json_u64(*rows))])
        });
        json_obj(vec![
            ("readers", json_u64(self.readers as u64)),
            ("rows", json_obj(classes.map(|class| (class.name(), count(class))).collect())),
            ("further_places_may_exist", Value::Array(further.collect())),
        ])
    }

    pub fn lines(&self) -> Vec<String> {
        if self.readers == 0 {
            return Vec::new();
        }
        let n = |class| self.classes.get(&class).copied().unwrap_or(0);
        let mut lines = vec![format!(
            "released by the code comparison alone: {} row(s) that differ, in {} reader(s); {} in code that the reader compiles, {} at a class, {} in code that another reader compiles, {} in code that no reader compiles",
            self.classes.values().sum::<u64>(),
            self.readers,
            n(RowClass::Compiled),
            n(RowClass::Class),
            n(RowClass::OtherReader),
            n(RowClass::NotCompiled),
        )];
        if !self.further.is_empty() {
            let mut line = "further places may exist (front end WP-6645) for rows of".to_owned();
            for (i, (main, rows)) in self.further.iter().enumerate() {
                let _ = write!(line, "{} {main} ({rows})", if i == 0 { "" } else { "," });
            }
            lines.push(line);
        }
        for ((class, at, kind, name), readers) in &self.unseen {
            lines.push(format!(
                "released, {}: {at}: {kind} `{name}`, in {} reader(s), first {}",
                class.name(),
                readers.len(),
                readers[0]
            ));
        }
        lines
    }
}
