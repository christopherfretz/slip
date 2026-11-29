//! Section 44 (`ownership_pending`) of a verify shard (`spec/model.md` §8;
//! `spec/verify.md` §2.1 rule (2), §9.3; work package WP-180 fix round 4,
//! MF-D1).
//!
//! ```text
//! Pending := causes: list<str>   strictly ascending, not empty, each 1 to 4096 bytes
//!            file:   bytes       subject path of the opener; empty if unknown
//!            line:   uv          0 iff column is 0
//!            column: uv
//! ```
//!
//! A critical section (id below 64): a reader that predates it refuses the
//! shard ("unknown critical section"), so no older reader can take a run
//! that carries the finding as verified.

use crate::json::Value;
use crate::ownership::Pending;
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::common::{
    JResult, Result, dec_list, json_bytes, json_uv, object, read_bytes, read_list, read_record,
    read_str, read_uv,
};
use super::{At, MESSAGE_MAX};

/// The section id (`spec/model.md` §8).
pub(super) const ID: u64 = 44;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Cause(usize),
    Line,
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.ownership_pending";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Cause(i) => format!("{S}.causes[{i}]"),
            Loc::Line => format!("{S}.line"),
        }
    }
}

/// The first violation, in order: phase `verify`; status `ok`; `causes`
/// not empty, each 1 to 4096 bytes, strictly ascending; `line` 0 iff
/// `column` 0.
pub(super) fn violation(p: &Pending, phase: Phase, status: Status) -> Option<(Loc, &'static str)> {
    if phase != Phase::Verify {
        return Some((
            Loc::Section,
            "an ownership_pending section in a shard whose phase is not verify",
        ));
    }
    if status != Status::Ok {
        return Some((
            Loc::Section,
            "an ownership_pending section in a shard whose status is not ok",
        ));
    }
    if p.causes.is_empty() {
        return Some((Loc::Section, "an ownership_pending section with no cause"));
    }
    if let Some(i) = p.causes.iter().position(|c| c.is_empty()) {
        return Some((Loc::Cause(i), "an empty cause"));
    }
    if let Some(i) = p.causes.iter().position(|c| c.len() > MESSAGE_MAX) {
        return Some((Loc::Cause(i), "longer than 4096 bytes"));
    }
    if let Some(i) = (1..p.causes.len()).find(|&i| p.causes[i - 1] >= p.causes[i]) {
        return Some((Loc::Cause(i), "causes are not strictly ascending"));
    }
    if (p.line == 0) != (p.column == 0) {
        return Some((Loc::Line, "line is 0 and column is not, or column is 0 and line is not"));
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, p: &Pending) {
    e.count(p.causes.len());
    for c in &p.causes {
        e.str(c);
    }
    e.bytes(&p.file);
    e.uv(p.line);
    e.uv(p.column);
}

/// File offsets of what an invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    causes: Vec<usize>,
    line: usize,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Cause(i) => self.causes[i],
            Loc::Line => self.line,
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Pending, Offsets)> {
    let mut o = Offsets { section: d.offset(), ..Offsets::default() };
    let causes = dec_list(d, Some(&mut o.causes), |d| d.str().map(str::to_owned))?;
    let file = d.bytes()?.to_vec();
    o.line = d.offset();
    let line = d.uv()?;
    let column = d.uv()?;
    Ok((Pending { causes, file, line, column }, o))
}

// ---------------------------------------------------------------------------
// JSON

pub(super) fn render(p: &Pending) -> Value {
    object(vec![
        ("causes", Value::Array(p.causes.iter().map(|c| Value::Str(c.clone())).collect())),
        ("file", json_bytes(&p.file)),
        ("line", json_uv(p.line)),
        ("column", json_uv(p.column)),
    ])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Pending> {
    let [causes, file, line, column] = read_record(v, at, ["causes", "file", "line", "column"])?;
    Ok(Pending {
        causes: read_list(causes, &at.key("causes"), |v, at| Ok(read_str(v, at)?.to_owned()))?,
        file: read_bytes(file, &at.key("file"))?,
        line: read_uv(line, &at.key("line"))?,
        column: read_uv(column, &at.key("column"))?,
    })
}
