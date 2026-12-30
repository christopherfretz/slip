//! Section 70 (`uncovered`, ignorable) of a map shard (`spec/model.md` §8;
//! `spec/edits.md` §8.4, WP-947).
//!
//! ```text
//! uncovered := list<Uncovered>   non-empty, strictly ascending by (input, lo)
//! Uncovered := input: uv         an index of `inputs`
//!              lo, hi: uv        lo < hi <= the input's size
//!              class: uv         0 made_operand, 1 dropped_argument, 2 other, 3 received
//! ```
//!
//! Only with phase `map`, status `ok` and `edits`. Because section 70 is
//! ignorable (`>= FIRST_IGNORABLE`), an older reader skips it: its places
//! are then not classified, and nothing is written at them.

use crate::json::Value;
use crate::uncovered::{Uncovered, UncoveredClass};
use crate::wire::{Decoder, Encoder};
use crate::{FileRef, Phase, Shard, Status};

use super::At;
use super::common::{
    Enumeration, JResult, Result, dec_enum, dec_list, json_enum, json_uv, object, read_enum,
    read_list, read_record, read_uv,
};

/// The ignorable section id (`spec/model.md` §8; `>= FIRST_IGNORABLE`).
pub(super) const ID: u64 = 70;

impl Enumeration for UncoveredClass {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (UncoveredClass::MadeOperand, 0, "made_operand"),
        (UncoveredClass::DroppedArgument, 1, "dropped_argument"),
        (UncoveredClass::Other, 2, "other"),
        (UncoveredClass::Received, 3, "received"),
    ];
    const UNLISTED: &'static str = "unlisted uncovered class";
    const EXPECTED: &'static str = "expected made_operand, dropped_argument, other or received";
}

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Entry(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        match self {
            Loc::Section => "sections.uncovered".to_owned(),
            Loc::Entry(i) => format!("sections.uncovered[{i}]"),
        }
    }
}

/// The first violation, in order.
pub(super) fn violation(s: &Shard) -> Option<(Loc, &'static str)> {
    let list = s.uncovered.as_ref()?;
    if s.phase != Phase::Map {
        return Some((Loc::Section, "an uncovered section in a shard whose phase is not map"));
    }
    if s.outcome.status != Status::Ok {
        return Some((Loc::Section, "an uncovered section in a shard whose status is not ok"));
    }
    let (Some(inputs), true) = (&s.inputs, s.edits.is_some()) else {
        return Some((Loc::Section, "an uncovered section in a shard without inputs or edits"));
    };
    if list.is_empty() {
        return Some((Loc::Section, "an uncovered section is empty"));
    }
    list_violation(list, inputs)
}

/// The first violation of a list of places of `inputs`, empty or not.
pub(super) fn list_violation(
    list: &[Uncovered],
    inputs: &[FileRef],
) -> Option<(Loc, &'static str)> {
    for (i, u) in list.iter().enumerate() {
        if i > 0 && (list[i - 1].input, list[i - 1].lo) >= (u.input, u.lo) {
            return Some((
                Loc::Entry(i),
                "uncovered places are not strictly ascending by (input, lo)",
            ));
        }
        let size = usize::try_from(u.input).ok().and_then(|k| inputs.get(k)).map(|f| f.size);
        match size {
            None => return Some((Loc::Entry(i), "an uncovered place names no input")),
            Some(size) if u.lo >= u.hi || u.hi > size => {
                return Some((
                    Loc::Entry(i),
                    "an uncovered place is empty or not within its input",
                ));
            }
            Some(_) => {}
        }
    }
    None
}

pub(super) fn encode(e: &mut Encoder, list: &[Uncovered]) {
    e.count(list.len());
    for u in list {
        e.uv(u.input).uv(u.lo).uv(u.hi).uv(u.class.code());
    }
}

/// File offsets of what an invariant can name.
#[derive(Debug)]
pub(super) struct Offsets {
    section: usize,
    entries: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Entry(i) => self.entries[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Vec<Uncovered>, Offsets)> {
    let mut o = Offsets { section: d.offset(), entries: Vec::new() };
    let list = dec_list(d, Some(&mut o.entries), |d| {
        Ok(Uncovered { input: d.uv()?, lo: d.uv()?, hi: d.uv()?, class: dec_enum(d)? })
    })?;
    Ok((list, o))
}

pub(super) fn render(list: &[Uncovered]) -> Value {
    Value::Array(
        list.iter()
            .map(|u| {
                object(vec![
                    ("input", json_uv(u.input)),
                    ("lo", json_uv(u.lo)),
                    ("hi", json_uv(u.hi)),
                    ("class", json_enum(u.class)),
                ])
            })
            .collect(),
    )
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Vec<Uncovered>> {
    read_list(v, at, |v, at| {
        let [input, lo, hi, class] = read_record(v, at, ["input", "lo", "hi", "class"])?;
        Ok(Uncovered {
            input: read_uv(input, &at.key("input"))?,
            lo: read_uv(lo, &at.key("lo"))?,
            hi: read_uv(hi, &at.key("hi"))?,
            class: read_enum(class, &at.key("class"))?,
        })
    })
}
