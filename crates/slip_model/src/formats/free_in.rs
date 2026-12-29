//! Section 60 (`free_in`) of a map shard (`spec/model.md` §8,
//! `spec/edits.md` §9.5; WP-943): what one observer says of the `free_in`
//! of a rename request.
//!
//! ```text
//! FreeIn := declared: list<uv>   indices in the request's `free_in`, strictly ascending
//!           taken:    bool
//! ```
//!
//! Present, on an `ok` map shard of a run that did not fail, exactly when
//! the request has the list; whether an index is within it is reduce's to
//! check (`spec/edits.md` §5.1). A critical section: a reader that predates
//! it refuses the shard, so none can miss a name that is taken.

use crate::edits::{Edits, FreeIn};
use crate::json::Value;
use crate::wire::{Decoder, Encoder};

use super::At;
use super::common::{
    JResult, Result, dec_list, json_uv, object, read_bool, read_list, read_record, read_uv,
};

/// The section id (`spec/model.md` §8).
pub(super) const ID: u64 = 60;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Declared(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.free_in";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Declared(i) => format!("{S}.declared[{i}]"),
        }
    }
}

/// The first violation, in order.
pub(super) fn violation(e: &Edits) -> Option<(Loc, &'static str)> {
    let f = e.free_in.as_ref()?;
    if e.failure.is_some() {
        return Some((Loc::Section, "a free_in section of a failed run"));
    }
    (1..f.declared.len())
        .find(|&i| f.declared[i - 1] >= f.declared[i])
        .map(|i| (Loc::Declared(i), "declared is not strictly ascending"))
}

pub(super) fn encode(e: &mut Encoder, f: &FreeIn) {
    e.count(f.declared.len());
    for &i in &f.declared {
        e.uv(i);
    }
    e.bool(f.taken);
}

/// The offsets of a decoded section, for a violation found after it.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    pub(super) section: usize,
    declared: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Declared(i) => self.declared[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(FreeIn, Offsets)> {
    let mut at = Offsets { section: d.offset(), declared: Vec::new() };
    let declared = dec_list(d, Some(&mut at.declared), Decoder::uv)?;
    Ok((FreeIn { declared, taken: d.bool()? }, at))
}

pub(super) fn render(f: &FreeIn) -> Value {
    object(vec![
        ("declared", Value::Array(f.declared.iter().map(|&i| json_uv(i)).collect())),
        ("taken", Value::Bool(f.taken)),
    ])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<FreeIn> {
    let [declared, taken] = read_record(v, at, ["declared", "taken"])?;
    Ok(FreeIn {
        declared: read_list(declared, &at.key("declared"), read_uv)?,
        taken: read_bool(taken, &at.key("taken"))?,
    })
}
