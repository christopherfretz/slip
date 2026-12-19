//! Section 68 (`one_sided_derived`, ignorable) of a verify shard: the listed
//! unmarked one-sided derived keys counted by `spec/verify.md` §4 step 3
//! (`Verdict::only_pre` and `Verdict::only_post`), with their side, display
//! name, and first-mark position.
//!
//! ```text
//! OneSidedDerivedSection := entries: list<OneSidedDerived>  non-empty, strictly ascending by (side, file, key)
//! OneSidedDerived        := side:      enum<OneSidedSide>   0 = only_pre, 1 = only_post
//!                           key:       digest
//!                           file:      bytes
//!                           name:      str                  at most 4096 bytes
//!                           site_file: bytes
//!                           line:      uv                   0 iff column is 0
//!                           column:    uv
//! ```
//!
//! Report-only: never affects a verdict. Present only on an `ok` verify shard
//! with a `Verified` or `Mismatch` verdict, and the counts of `only_pre` /
//! `only_post` entries never exceed `Verdict::only_pre` / `Verdict::only_post`.
//! Because section 68 is ignorable (`>= FIRST_IGNORABLE`), older readers skip
//! it without refusing the shard.

use crate::json::Value;
use crate::verdict::{OneSidedDerived, OneSidedDerivedSection, OneSidedSide, Verdict, VerdictKind};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::At;
use super::MESSAGE_MAX;
use super::common::{
    Enumeration, JResult, Result, dec_enum, dec_list, enc_enum, json_bytes, json_digest, json_enum,
    json_uv, object, read_bytes, read_digest, read_enum, read_list, read_record, read_str, read_uv,
};

/// The ignorable section id (`spec/model.md` §8; `>= FIRST_IGNORABLE`).
pub(super) const ID: u64 = 68;

impl Enumeration for OneSidedSide {
    const TABLE: &'static [(Self, u64, &'static str)] =
        &[(OneSidedSide::Pre, 0, "only_pre"), (OneSidedSide::Post, 1, "only_post")];
    const UNLISTED: &'static str = "unlisted OneSidedSide value";
    const EXPECTED: &'static str = "expected one of \"only_pre\", \"only_post\"";
}

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Entries,
    Entry(usize),
    Name(usize),
    Line(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.one_sided_derived";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Entries => format!("{S}.entries"),
            Loc::Entry(i) => format!("{S}.entries[{i}]"),
            Loc::Name(i) => format!("{S}.entries[{i}].name"),
            Loc::Line(i) => format!("{S}.entries[{i}].line"),
        }
    }
}

/// The first violation, in order.
pub(super) fn violation(
    section: &OneSidedDerivedSection,
    phase: Phase,
    status: Status,
    verdict: Option<&Verdict>,
) -> Option<(Loc, &'static str)> {
    if phase != Phase::Verify {
        return Some((
            Loc::Section,
            "a one_sided_derived section in a shard whose phase is not verify",
        ));
    }
    if status != Status::Ok {
        return Some((
            Loc::Section,
            "a one_sided_derived section in a shard whose status is not ok",
        ));
    }
    let Some(v) = verdict else {
        return Some((Loc::Section, "a one_sided_derived section in a shard with no verdict"));
    };
    if !matches!(v.kind, VerdictKind::Verified | VerdictKind::Mismatch) {
        return Some((
            Loc::Section,
            "a one_sided_derived section in a shard whose verdict is neither verified nor mismatch",
        ));
    }
    if section.entries.is_empty() {
        return Some((Loc::Entries, "a one_sided_derived section is empty"));
    }
    let (mut pre, mut post) = (0u64, 0u64);
    for (i, e) in section.entries.iter().enumerate() {
        if i > 0 {
            let prev = &section.entries[i - 1];
            if (prev.side, &prev.file, prev.key) >= (e.side, &e.file, e.key) {
                return Some((
                    Loc::Entry(i),
                    "one_sided_derived entries are not strictly ascending by (side, file, key)",
                ));
            }
        }
        if e.name.len() > MESSAGE_MAX {
            return Some((Loc::Name(i), "one_sided_derived name is longer than 4096 bytes"));
        }
        if (e.line == 0) != (e.column == 0) {
            return Some((
                Loc::Line(i),
                "one_sided_derived line and column must both be 0 or both be non-zero",
            ));
        }
        match e.side {
            OneSidedSide::Pre => pre += 1,
            OneSidedSide::Post => post += 1,
        }
    }
    if pre > v.only_pre {
        return Some((Loc::Entries, "more only_pre entries than verdict.only_pre"));
    }
    if post > v.only_post {
        return Some((Loc::Entries, "more only_post entries than verdict.only_post"));
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, section: &OneSidedDerivedSection) {
    e.count(section.entries.len());
    for x in &section.entries {
        enc_enum(e, x.side);
        e.digest(&x.key).bytes(&x.file).str(&x.name).bytes(&x.site_file).uv(x.line).uv(x.column);
    }
}

/// File offsets of what an invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    entries_list: usize,
    entries: Vec<EntryOffsets>,
}

#[derive(Debug, Default)]
struct EntryOffsets {
    entry: usize,
    name: usize,
    line: usize,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Entries => self.entries_list,
            Loc::Entry(i) => self.entries[i].entry,
            Loc::Name(i) => self.entries[i].name,
            Loc::Line(i) => self.entries[i].line,
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(OneSidedDerivedSection, Offsets)> {
    let mut o = Offsets { section: d.offset(), entries_list: d.offset(), ..Offsets::default() };
    let entries = dec_list(d, None, |d| {
        let mut eo = EntryOffsets { entry: d.offset(), ..EntryOffsets::default() };
        let side = dec_enum(d)?;
        let key = d.digest()?;
        let file = d.bytes()?.to_vec();
        eo.name = d.offset();
        let name = d.str()?.to_owned();
        let site_file = d.bytes()?.to_vec();
        eo.line = d.offset();
        let line = d.uv()?;
        let column = d.uv()?;
        o.entries.push(eo);
        Ok(OneSidedDerived { side, key, file, name, site_file, line, column })
    })?;
    Ok((OneSidedDerivedSection { entries }, o))
}

// ---------------------------------------------------------------------------
// JSON

pub(super) fn render(section: &OneSidedDerivedSection) -> Value {
    let entries = section
        .entries
        .iter()
        .map(|x| {
            object(vec![
                ("side", json_enum(x.side)),
                ("key", json_digest(&x.key)),
                ("file", json_bytes(&x.file)),
                ("name", Value::Str(x.name.clone())),
                ("site_file", json_bytes(&x.site_file)),
                ("line", json_uv(x.line)),
                ("column", json_uv(x.column)),
            ])
        })
        .collect();
    object(vec![("entries", Value::Array(entries))])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<OneSidedDerivedSection> {
    let [entries] = read_record(v, at, ["entries"])?;
    let entries = read_list(entries, &at.key("entries"), |e, at| {
        let [side, key, file, name, site_file, line, column] =
            read_record(e, at, ["side", "key", "file", "name", "site_file", "line", "column"])?;
        Ok(OneSidedDerived {
            side: read_enum(side, &at.key("side"))?,
            key: read_digest(key, &at.key("key"))?,
            file: read_bytes(file, &at.key("file"))?,
            name: read_str(name, &at.key("name"))?.to_owned(),
            site_file: read_bytes(site_file, &at.key("site_file"))?,
            line: read_uv(line, &at.key("line"))?,
            column: read_uv(column, &at.key("column"))?,
        })
    })?;
    Ok(OneSidedDerivedSection { entries })
}
