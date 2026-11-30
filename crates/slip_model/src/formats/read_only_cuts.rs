//! Section 64 (`read_only_cuts`, ignorable) of a verify shard (`spec/model.md`
//! §8; `spec/verify.md` §9.3, §9.4): read-only files that cut an include chain
//! to owned or rebuilt code (entered directly through them, or WP-180
//! guard-skip tainted by them), regardless of whether the read-only file lies
//! under the observer's command's `directory` or is covered by `--readonly`.
//!
//! ```text
//! ReadOnlyCuts := cuts:      list<ReadOnlyCut>  non-empty, at most 16, strictly ascending by file
//!                 cuts_more: uv                 0 unless cuts has 16
//! ReadOnlyCut  := file:         path            canonical file path of the read-only cutter
//!                 entered:      list<path>      strictly ascending, at most 16
//!                 entered_more: uv              0 unless entered has 16
//!                 tainted:      list<path>      strictly ascending, at most 16
//!                 tainted_more: uv              0 unless tainted has 16
//! ```
//!
//! At least one of `entered` or `tainted` is non-empty. Informational (never
//! affects the verdict). Present only on an `ok` verify shard under a
//! non-empty rule table. Because section 64 is ignorable (`>= FIRST_IGNORABLE`),
//! older readers skip it without refusing the shard.

use crate::json::Value;
use crate::ownership::{ReadOnlyCut, ReadOnlyCuts};
use crate::transform::is_file_path;
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::At;
use super::common::{
    JResult, Result, dec_list, json_bytes, json_uv, object, read_bytes, read_list, read_record,
    read_uv,
};

/// The ignorable section id (`spec/model.md` §8; `>= FIRST_IGNORABLE`).
pub(super) const ID: u64 = 64;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Cuts,
    Entry(usize),
    Entered(usize),
    EnteredItem(usize, usize),
    EnteredMore(usize),
    Tainted(usize),
    TaintedItem(usize, usize),
    TaintedMore(usize),
    CutsMore,
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.read_only_cuts";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Cuts => format!("{S}.cuts"),
            Loc::Entry(i) => format!("{S}.cuts[{i}]"),
            Loc::Entered(i) => format!("{S}.cuts[{i}].entered"),
            Loc::EnteredItem(i, j) => format!("{S}.cuts[{i}].entered[{j}]"),
            Loc::EnteredMore(i) => format!("{S}.cuts[{i}].entered_more"),
            Loc::Tainted(i) => format!("{S}.cuts[{i}].tainted"),
            Loc::TaintedItem(i, j) => format!("{S}.cuts[{i}].tainted[{j}]"),
            Loc::TaintedMore(i) => format!("{S}.cuts[{i}].tainted_more"),
            Loc::CutsMore => format!("{S}.cuts_more"),
        }
    }
}

/// The first violation, in order.
pub(super) fn violation(
    section: &ReadOnlyCuts,
    phase: Phase,
    status: Status,
) -> Option<(Loc, &'static str)> {
    if phase != Phase::Verify {
        return Some((
            Loc::Section,
            "a read_only_cuts section in a shard whose phase is not verify",
        ));
    }
    if status != Status::Ok {
        return Some((Loc::Section, "a read_only_cuts section in a shard whose status is not ok"));
    }
    let entries = &section.cuts;
    if entries.is_empty() {
        return Some((Loc::Cuts, "a read_only_cuts section is empty"));
    }
    if entries.len() > ReadOnlyCut::CUTS_MAX {
        return Some((Loc::Cuts, "more than 16 read_only_cuts entries"));
    }
    for (i, e) in entries.iter().enumerate() {
        if i > 0 && entries[i - 1].file >= e.file {
            return Some((Loc::Entry(i), "entries are not strictly ascending by file"));
        }
        if !is_file_path(&e.file) {
            return Some((Loc::Entry(i), "cutter file is not a canonical file path"));
        }
        if e.entered.is_empty() && e.tainted.is_empty() {
            return Some((Loc::Entry(i), "entry has neither entered nor tainted files"));
        }
        if e.entered.len() > ReadOnlyCut::FILES_MAX {
            return Some((Loc::Entered(i), "more than 16 entered files"));
        }
        for (j, f) in e.entered.iter().enumerate() {
            if j > 0 && e.entered[j - 1] >= *f {
                return Some((Loc::EnteredItem(i, j), "entered is not strictly ascending"));
            }
            if !is_file_path(f) {
                return Some((Loc::EnteredItem(i, j), "entered file is not a canonical file path"));
            }
        }
        if e.entered_more != 0 && e.entered.len() != ReadOnlyCut::FILES_MAX {
            return Some((Loc::EnteredMore(i), "entered_more without 16 entered files"));
        }
        if e.tainted.len() > ReadOnlyCut::FILES_MAX {
            return Some((Loc::Tainted(i), "more than 16 tainted files"));
        }
        for (j, f) in e.tainted.iter().enumerate() {
            if j > 0 && e.tainted[j - 1] >= *f {
                return Some((Loc::TaintedItem(i, j), "tainted is not strictly ascending"));
            }
            if !is_file_path(f) {
                return Some((Loc::TaintedItem(i, j), "tainted file is not a canonical file path"));
            }
        }
        if e.tainted_more != 0 && e.tainted.len() != ReadOnlyCut::FILES_MAX {
            return Some((Loc::TaintedMore(i), "tainted_more without 16 tainted files"));
        }
    }
    if section.cuts_more != 0 && entries.len() != ReadOnlyCut::CUTS_MAX {
        return Some((Loc::CutsMore, "cuts_more without 16 read_only_cuts entries"));
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, section: &ReadOnlyCuts) {
    e.count(section.cuts.len());
    for x in &section.cuts {
        e.bytes(&x.file);
        e.count(x.entered.len());
        for f in &x.entered {
            e.bytes(f);
        }
        e.uv(x.entered_more);
        e.count(x.tainted.len());
        for f in &x.tainted {
            e.bytes(f);
        }
        e.uv(x.tainted_more);
    }
    e.uv(section.cuts_more);
}

/// File offsets of what an invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    cuts: usize,
    entries: Vec<EntryOffsets>,
    cuts_more: usize,
}

#[derive(Debug, Default)]
struct EntryOffsets {
    entry: usize,
    entered_list: usize,
    entered: Vec<usize>,
    entered_more: usize,
    tainted_list: usize,
    tainted: Vec<usize>,
    tainted_more: usize,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Cuts => self.cuts,
            Loc::Entry(i) => self.entries[i].entry,
            Loc::Entered(i) => self.entries[i].entered_list,
            Loc::EnteredItem(i, j) => self.entries[i].entered[j],
            Loc::EnteredMore(i) => self.entries[i].entered_more,
            Loc::Tainted(i) => self.entries[i].tainted_list,
            Loc::TaintedItem(i, j) => self.entries[i].tainted[j],
            Loc::TaintedMore(i) => self.entries[i].tainted_more,
            Loc::CutsMore => self.cuts_more,
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(ReadOnlyCuts, Offsets)> {
    let mut o = Offsets { section: d.offset(), cuts: d.offset(), ..Offsets::default() };
    let cuts = dec_list(d, None, |d| {
        let mut eo = EntryOffsets { entry: d.offset(), ..EntryOffsets::default() };
        let file = d.bytes()?.to_vec();
        eo.entered_list = d.offset();
        let entered = dec_list(d, Some(&mut eo.entered), |d| Ok(d.bytes()?.to_vec()))?;
        eo.entered_more = d.offset();
        let entered_more = d.uv()?;
        eo.tainted_list = d.offset();
        let tainted = dec_list(d, Some(&mut eo.tainted), |d| Ok(d.bytes()?.to_vec()))?;
        eo.tainted_more = d.offset();
        let tainted_more = d.uv()?;
        o.entries.push(eo);
        Ok(ReadOnlyCut { file, entered, entered_more, tainted, tainted_more })
    })?;
    o.cuts_more = d.offset();
    let cuts_more = d.uv()?;
    Ok((ReadOnlyCuts { cuts, cuts_more }, o))
}

// ---------------------------------------------------------------------------
// JSON

pub(super) fn render(section: &ReadOnlyCuts) -> Value {
    let cuts = section
        .cuts
        .iter()
        .map(|x| {
            object(vec![
                ("file", json_bytes(&x.file)),
                ("entered", Value::Array(x.entered.iter().map(|f| json_bytes(f)).collect())),
                ("entered_more", json_uv(x.entered_more)),
                ("tainted", Value::Array(x.tainted.iter().map(|f| json_bytes(f)).collect())),
                ("tainted_more", json_uv(x.tainted_more)),
            ])
        })
        .collect();
    object(vec![("cuts", Value::Array(cuts)), ("cuts_more", json_uv(section.cuts_more))])
}

pub(super) fn read(v: &Value, at: &At) -> JResult<ReadOnlyCuts> {
    let [cuts, cuts_more] = read_record(v, at, ["cuts", "cuts_more"])?;
    let cuts = read_list(cuts, &at.key("cuts"), |e, at| {
        let [file, entered, entered_more, tainted, tainted_more] =
            read_record(e, at, ["file", "entered", "entered_more", "tainted", "tainted_more"])?;
        Ok(ReadOnlyCut {
            file: read_bytes(file, &at.key("file"))?,
            entered: read_list(entered, &at.key("entered"), read_bytes)?,
            entered_more: read_uv(entered_more, &at.key("entered_more"))?,
            tainted: read_list(tainted, &at.key("tainted"), read_bytes)?,
            tainted_more: read_uv(tainted_more, &at.key("tainted_more"))?,
        })
    })?;
    let cuts_more = read_uv(cuts_more, &at.key("cuts_more"))?;
    Ok(ReadOnlyCuts { cuts, cuts_more })
}
