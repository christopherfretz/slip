//! Section 45 (`cmdline_skipped`) of a verify shard (`spec/model.md` §8;
//! `spec/verify.md` §2.1 limit (iii), §9.3, §9.4; work package WP-180
//! limit (iii) follow-up, option (c)).
//!
//! ```text
//! CmdlineSkippedList := list<CmdlineSkipped>   non-empty, strictly ascending by (file, line, column)
//! CmdlineSkipped     := file:   bytes          subject path of the opener; empty if unknown
//!                       line:   uv             0 iff column is 0
//!                       column: uv
//!                       count:  uv             occurrences at this site in this observer (>= 1)
//!                       macros: list<str>      strictly ascending, not empty, each 1 to 4096 bytes
//! ```
//!
//! Informational (does not refuse the run). Present on an `ok` verify shard
//! under a non-empty rule table iff at least one read-only skipped conditional
//! group read a command-line `-D` or `-U` macro (and was not already refused
//! by rule (2)).

use crate::json::Value;
use crate::ownership::CmdlineSkipped;
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::common::{
    JResult, Result, dec_list, json_bytes, json_uv, object, read_bytes, read_list, read_record,
    read_str, read_uv,
};
use super::{At, MESSAGE_MAX};

/// The section id (`spec/model.md` §8).
pub(super) const ID: u64 = 45;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Entry(usize),
    Line(usize),
    Count(usize),
    Macros(usize),
    Macro(usize, usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.cmdline_skipped";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Entry(i) => format!("{S}[{i}]"),
            Loc::Line(i) => format!("{S}[{i}].line"),
            Loc::Count(i) => format!("{S}[{i}].count"),
            Loc::Macros(i) => format!("{S}[{i}].macros"),
            Loc::Macro(i, j) => format!("{S}[{i}].macros[{j}]"),
        }
    }
}

/// The first violation, in order.
pub(super) fn violation(
    entries: &[CmdlineSkipped],
    phase: Phase,
    status: Status,
) -> Option<(Loc, &'static str)> {
    if phase != Phase::Verify {
        return Some((
            Loc::Section,
            "a cmdline_skipped section in a shard whose phase is not verify",
        ));
    }
    if status != Status::Ok {
        return Some((Loc::Section, "a cmdline_skipped section in a shard whose status is not ok"));
    }
    if entries.is_empty() {
        return Some((Loc::Section, "a cmdline_skipped section is empty"));
    }
    for (i, e) in entries.iter().enumerate() {
        if i > 0 {
            let p = &entries[i - 1];
            if (&p.file, p.line, p.column) >= (&e.file, e.line, e.column) {
                return Some((
                    Loc::Entry(i),
                    "entries are not strictly ascending by (file, line, column)",
                ));
            }
        }
        if (e.line == 0) != (e.column == 0) {
            return Some((
                Loc::Line(i),
                "line is 0 and column is not, or column is 0 and line is not",
            ));
        }
        if e.count == 0 {
            return Some((Loc::Count(i), "count is 0"));
        }
        if e.macros.is_empty() {
            return Some((Loc::Macros(i), "macros is empty"));
        }
        for (j, m) in e.macros.iter().enumerate() {
            if m.is_empty() {
                return Some((Loc::Macro(i, j), "an empty macro name"));
            }
            if m.len() > MESSAGE_MAX {
                return Some((Loc::Macro(i, j), "longer than 4096 bytes"));
            }
            if j > 0 && e.macros[j - 1] >= *m {
                return Some((Loc::Macro(i, j), "macros are not strictly ascending"));
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, entries: &[CmdlineSkipped]) {
    e.count(entries.len());
    for x in entries {
        e.bytes(&x.file);
        e.uv(x.line);
        e.uv(x.column);
        e.uv(x.count);
        e.count(x.macros.len());
        for m in &x.macros {
            e.str(m);
        }
    }
}

/// File offsets of what an invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    entries: Vec<EntryOffsets>,
}

#[derive(Debug, Default)]
struct EntryOffsets {
    entry: usize,
    line: usize,
    count: usize,
    macros_list: usize,
    macros: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Entry(i) => self.entries[i].entry,
            Loc::Line(i) => self.entries[i].line,
            Loc::Count(i) => self.entries[i].count,
            Loc::Macros(i) => self.entries[i].macros_list,
            Loc::Macro(i, j) => self.entries[i].macros[j],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Vec<CmdlineSkipped>, Offsets)> {
    let mut o = Offsets { section: d.offset(), entries: Vec::new() };
    let entries = dec_list(d, None, |d| {
        let mut eo = EntryOffsets { entry: d.offset(), ..EntryOffsets::default() };
        let file = d.bytes()?.to_vec();
        eo.line = d.offset();
        let line = d.uv()?;
        let column = d.uv()?;
        eo.count = d.offset();
        let count = d.uv()?;
        eo.macros_list = d.offset();
        let macros = dec_list(d, Some(&mut eo.macros), |d| d.str().map(str::to_owned))?;
        o.entries.push(eo);
        Ok(CmdlineSkipped { file, line, column, count, macros })
    })?;
    Ok((entries, o))
}

// ---------------------------------------------------------------------------
// JSON

pub(super) fn render(entries: &[CmdlineSkipped]) -> Value {
    Value::Array(
        entries
            .iter()
            .map(|x| {
                object(vec![
                    ("file", json_bytes(&x.file)),
                    ("line", json_uv(x.line)),
                    ("column", json_uv(x.column)),
                    ("count", json_uv(x.count)),
                    (
                        "macros",
                        Value::Array(x.macros.iter().map(|m| Value::Str(m.clone())).collect()),
                    ),
                ])
            })
            .collect(),
    )
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Vec<CmdlineSkipped>> {
    read_list(v, at, |v, at| {
        let [file, line, column, count, macros] =
            read_record(v, at, ["file", "line", "column", "count", "macros"])?;
        Ok(CmdlineSkipped {
            file: read_bytes(file, &at.key("file"))?,
            line: read_uv(line, &at.key("line"))?,
            column: read_uv(column, &at.key("column"))?,
            count: read_uv(count, &at.key("count"))?,
            macros: read_list(macros, &at.key("macros"), |v, at| Ok(read_str(v, at)?.to_owned()))?,
        })
    })
}
