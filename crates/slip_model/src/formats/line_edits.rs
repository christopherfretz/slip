//! Section 62 (`line_edits`) of a map shard (`spec/model.md` §8;
//! `spec/landed/edits/WP-1005.md` §3): what the second and every later
//! rename of a batch asks for in this observer. The first rename's are the
//! sections `edits`, `free_in` and `uncovered`, as a single rename's are.
//!
//! ```text
//! line_edits := list<Line>        not empty
//! Line := edits: Edits            the form of section 32, without insertions
//!         free_in: opt<FreeIn>    the form of section 60
//!         uncovered: list<Uncovered>   the form of section 70, empty or not
//! ```
//!
//! Only with phase `map`, status `ok` and `edits`; every `edits` names the
//! request of that section. A critical section: a reader that predates it
//! refuses the shard, so none can take one rename of a batch for all.

use crate::edits::Edits;
use crate::json::Value;
use crate::shard::LineEdits;
use crate::wire::{Decoder, Encoder};
use crate::{Shard, Status};

use super::At;
use super::common::{
    JResult, Result, dec_list, dec_opt, json_opt, object, read_list, read_opt, read_record,
};
use super::{edits, free_in, uncovered};

/// The section id (`spec/model.md` §8).
pub(super) const ID: u64 = 62;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Line(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        match self {
            Loc::Section => "sections.line_edits".to_owned(),
            Loc::Line(i) => format!("sections.line_edits[{i}]"),
        }
    }
}

/// The first violation, in order.
pub(super) fn violation(s: &Shard) -> Option<(Loc, &'static str)> {
    let list = s.line_edits.as_ref()?;
    let Some(first) = s.edits.as_ref().filter(|_| s.outcome.status == Status::Ok) else {
        return Some((Loc::Section, "a line_edits section in a shard with no edits section"));
    };
    if list.is_empty() {
        return Some((Loc::Section, "a line_edits section is empty"));
    }
    let of = |e: &Edits, line: &LineEdits| {
        if e.transform != first.transform {
            return Some("the edits of a line are of another request");
        }
        if e.has_insertions() {
            return Some("the edits of a line have insertions");
        }
        let cx = edits::Context { phase: s.phase, status: s.outcome.status };
        edits::violation(e, cx)
            .map(|(_, what)| what)
            .or_else(|| free_in::violation(e).map(|(_, what)| what))
            .or_else(|| {
                let inputs = s.inputs.as_deref().unwrap_or(&[]);
                uncovered::list_violation(&line.uncovered, inputs).map(|(_, what)| what)
            })
    };
    list.iter().enumerate().find_map(|(i, l)| of(&l.edits, l).map(|what| (Loc::Line(i), what)))
}

pub(super) fn encode(e: &mut Encoder, list: &[LineEdits]) {
    e.count(list.len());
    for line in list {
        edits::encode(e, &line.edits);
        match &line.edits.free_in {
            None => {
                e.u8(0);
            }
            Some(f) => {
                e.u8(1);
                free_in::encode(e, f);
            }
        }
        uncovered::encode(e, &line.uncovered);
    }
}

/// File offsets of what an invariant can name.
#[derive(Debug)]
pub(super) struct Offsets {
    section: usize,
    lines: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Line(i) => self.lines[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Vec<LineEdits>, Offsets)> {
    let mut o = Offsets { section: d.offset(), lines: Vec::new() };
    let list = dec_list(d, Some(&mut o.lines), |d| {
        let (mut edits, _) = edits::decode(d)?;
        edits.free_in = dec_opt(d, |d| Ok(free_in::decode(d)?.0))?;
        Ok(LineEdits { edits, uncovered: uncovered::decode(d)?.0 })
    })?;
    Ok((list, o))
}

pub(super) fn render(list: &[LineEdits]) -> Value {
    let line = |l: &LineEdits| {
        object(vec![
            ("edits", edits::render(&l.edits)),
            ("free_in", json_opt(l.edits.free_in.as_ref(), free_in::render)),
            ("uncovered", uncovered::render(&l.uncovered)),
        ])
    };
    Value::Array(list.iter().map(line).collect())
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Vec<LineEdits>> {
    read_list(v, at, |v, at| {
        let [edits, free_in, uncovered] = read_record(v, at, ["edits", "free_in", "uncovered"])?;
        let mut edits = edits::read(edits, &at.key("edits"))?;
        edits.free_in = read_opt(free_in, &at.key("free_in"), free_in::read)?;
        Ok(LineEdits { edits, uncovered: uncovered::read(uncovered, &at.key("uncovered"))? })
    })
}
