//! Section 56 (`differing_rows`) of a verify shard (`spec/model.md` §8.15;
//! WP-799): the rows that are left to the comparison of the compiled code.
//!
//! Present only when `phase == Verify`, `status == Ok`, the verdict is
//! `Mismatch` and there is such a row.

use crate::differing::{DifferingRow, HolderKind, RowHolder, RowSites};
use crate::json::Value;
use crate::verdict::{FindingKind, VerdictKind};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::common::{
    Enumeration, JResult, Result, dec_enum, dec_list, dec_opt, enc_enum, json_bytes, json_digest,
    json_enum, json_opt, json_uv, malformed, object, read_bool, read_bytes, read_digest, read_enum,
    read_list, read_opt, read_record, read_str, read_uv,
};
use super::{At, MESSAGE_MAX};

/// Section 56 (`spec/model.md` §8).
pub(super) const ID: u64 = 56;

impl Enumeration for HolderKind {
    const TABLE: &'static [(Self, u64, &'static str)] = &[
        (HolderKind::Compiled, 0, "compiled"),
        (HolderKind::NotCompiled, 1, "not_compiled"),
        (HolderKind::Class, 2, "class"),
        (HolderKind::NotRecorded, 3, "not_recorded"),
    ];
    const UNLISTED: &'static str = "unlisted HolderKind value";
    const EXPECTED: &'static str =
        "expected one of \"compiled\", \"not_compiled\", \"class\", \"not_recorded\"";
}

/// Where a section 56 invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Row(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.differing_rows";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Row(i) => format!("{S}[{i}]"),
        }
    }
}

/// Section 56's invariants (`spec/model.md` §8.15), with the phase, the status
/// and the verdict of the shard.
pub(super) fn violation(
    rows: &[DifferingRow],
    phase: Phase,
    status: Status,
    verdict: Option<VerdictKind>,
) -> Option<(Loc, &'static str)> {
    let of_shard = if phase != Phase::Verify {
        Some("a differing_rows section in a shard whose phase is not verify")
    } else if status != Status::Ok {
        Some("a differing_rows section in a shard whose status is not ok")
    } else if verdict != Some(VerdictKind::Mismatch) {
        Some("a differing_rows section in a shard whose verdict is not mismatch")
    } else if rows.is_empty() {
        Some("a differing_rows section is empty")
    } else {
        None
    };
    if let Some(what) = of_shard {
        return Some((Loc::Section, what));
    }
    for (i, r) in rows.iter().enumerate() {
        if i > 0 && rows[i - 1].key >= r.key {
            return Some((Loc::Row(i), "differing rows are not strictly ascending by key"));
        }
        if let Some(what) = row_violation(r) {
            return Some((Loc::Row(i), what));
        }
    }
    None
}

/// What is wrong with one row: it stands in an image, and in each the places
/// are known or the reason why not is.
fn row_violation(r: &DifferingRow) -> Option<&'static str> {
    if r.name.len() > MESSAGE_MAX {
        return Some("the name of a differing row is longer than 4096 bytes");
    }
    if r.pre.is_none() && r.post.is_none() {
        return Some("a differing row stands in neither image");
    }
    match r.kind {
        FindingKind::Removed if !r.assertion || r.pre.is_none() || r.post.is_none() => {
            return Some("a removed differing row is no assertion that stands in both images");
        }
        FindingKind::Added => return Some("a differing row is added"),
        FindingKind::Removed | FindingKind::Changed => {}
        _ if r.assertion => return Some("a differing row of its kind is of no assertion"),
        _ => {}
    }
    for s in r.pre.iter().chain(&r.post) {
        if s.unknown.is_empty() == s.holders.is_empty() {
            return Some("a differing row has not either holders or a reason why there are none");
        }
        if s.unknown.len() > MESSAGE_MAX {
            return Some("the reason of a differing row is longer than 4096 bytes");
        }
        if s.holders.windows(2).any(|w| w[0] >= w[1]) {
            return Some("the holders of a differing row are not strictly ascending");
        }
        if s.holders.iter().any(|h| h.units.is_empty() || h.units.windows(2).any(|w| w[0] >= w[1]))
        {
            return Some("the units of a holder are empty or not strictly ascending");
        }
    }
    None
}

pub(super) fn encode(e: &mut Encoder, rows: &Vec<DifferingRow>) {
    e.count(rows.len());
    for r in rows {
        e.digest(&r.key);
        enc_enum(e, r.kind);
        e.bool(r.assertion);
        e.bytes(&r.file).str(&r.name);
        for sites in [&r.pre, &r.post] {
            e.bool(sites.is_some());
            if let Some(sites) = sites {
                encode_sites(e, sites);
            }
        }
    }
}

fn encode_sites(e: &mut Encoder, s: &RowSites) {
    e.bool(s.further).str(&s.unknown).count(s.holders.len());
    for h in &s.holders {
        enc_enum(e, h.kind);
        e.count(h.units.len());
        for u in &h.units {
            e.digest(u);
        }
        e.bytes(&h.file).uv(h.line);
    }
}

/// File offsets of what a section 56 invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    rows: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Row(i) => self.rows[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Vec<DifferingRow>, Offsets)> {
    let mut at = Offsets { section: d.offset(), rows: Vec::new() };
    let rows = dec_list(d, Some(&mut at.rows), |d| {
        Ok(DifferingRow {
            key: d.digest()?,
            kind: dec_enum(d)?,
            assertion: decode_bool(d)?,
            file: d.bytes()?.to_vec(),
            name: d.str()?.to_owned(),
            pre: dec_opt(d, decode_sites)?,
            post: dec_opt(d, decode_sites)?,
        })
    })?;
    Ok((rows, at))
}

fn decode_bool(d: &mut Decoder<'_>) -> Result<bool> {
    let at = d.offset();
    match d.u8()? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(malformed(at, "bool is not 0 or 1")),
    }
}

fn decode_sites(d: &mut Decoder<'_>) -> Result<RowSites> {
    Ok(RowSites {
        further: decode_bool(d)?,
        unknown: d.str()?.to_owned(),
        holders: dec_list(d, None, |d| {
            Ok(RowHolder {
                kind: dec_enum(d)?,
                units: dec_list(d, None, Decoder::digest)?,
                file: d.bytes()?.to_vec(),
                line: d.uv()?,
            })
        })?,
    })
}

pub(super) fn render(rows: &[DifferingRow]) -> Value {
    let row = |r: &DifferingRow| {
        object(vec![
            ("key", json_digest(&r.key)),
            ("kind", json_enum(r.kind)),
            ("assertion", Value::Bool(r.assertion)),
            ("file", json_bytes(&r.file)),
            ("name", Value::Str(r.name.clone())),
            ("pre", json_opt(r.pre.as_ref(), render_sites)),
            ("post", json_opt(r.post.as_ref(), render_sites)),
        ])
    };
    Value::Array(rows.iter().map(row).collect())
}

fn render_sites(s: &RowSites) -> Value {
    let holder = |h: &RowHolder| {
        object(vec![
            ("kind", json_enum(h.kind)),
            ("units", Value::Array(h.units.iter().map(json_digest).collect())),
            ("file", json_bytes(&h.file)),
            ("line", json_uv(h.line)),
        ])
    };
    object(vec![
        ("further", Value::Bool(s.further)),
        ("unknown", Value::Str(s.unknown.clone())),
        ("holders", Value::Array(s.holders.iter().map(holder).collect())),
    ])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Vec<DifferingRow>> {
    read_list(v, at, |v, at| {
        let [key, kind, assertion, file, name, pre, post] =
            read_record(v, at, ["key", "kind", "assertion", "file", "name", "pre", "post"])?;
        Ok(DifferingRow {
            key: read_digest(key, &at.key("key"))?,
            kind: read_enum(kind, &at.key("kind"))?,
            assertion: read_bool(assertion, &at.key("assertion"))?,
            file: read_bytes(file, &at.key("file"))?,
            name: read_str(name, &at.key("name"))?.to_owned(),
            pre: read_opt(pre, &at.key("pre"), read_sites)?,
            post: read_opt(post, &at.key("post"), read_sites)?,
        })
    })
}

fn read_sites(v: &Value, at: &At<'_>) -> JResult<RowSites> {
    let [further, unknown, holders] = read_record(v, at, ["further", "unknown", "holders"])?;
    Ok(RowSites {
        further: read_bool(further, &at.key("further"))?,
        unknown: read_str(unknown, &at.key("unknown"))?.to_owned(),
        holders: read_list(holders, &at.key("holders"), |v, at| {
            let [kind, units, file, line] = read_record(v, at, ["kind", "units", "file", "line"])?;
            Ok(RowHolder {
                kind: read_enum(kind, &at.key("kind"))?,
                units: read_list(units, &at.key("units"), read_digest)?,
                file: read_bytes(file, &at.key("file"))?,
                line: read_uv(line, &at.key("line"))?,
            })
        })?,
    })
}
