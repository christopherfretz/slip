//! The `watched_rows` section, id 37 of a map shard (`spec/model.md` §8,
//! `spec/landed/edits/WP-154.md` §5.5).

use crate::json::Value;
use crate::transform::{is_file_path, is_plain};
use crate::watched::{Seat, Watched, WatchedRows, WatchedSpec};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::At;
use super::common::{
    JResult, Result, dec_enum, dec_list, dec_opt, enc_enum, json_bytes, json_digest, json_enum,
    json_opt, json_uv, object, read_bytes, read_digest, read_enum, read_list, read_opt,
    read_record, read_uv,
};
use super::edits::enc_opt;

/// The section id (`spec/model.md` §8; assigned by WP-154 Stage 2).
pub(super) const ID: u64 = 37;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    String(usize),
    Entry(usize),
    EntryFile(usize),
    EntryName(usize),
    EntrySeat(usize, usize),
    EntrySpec(usize, usize),
    EntrySpecDisplay(usize, usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.watched_rows";
        match self {
            Loc::Section => S.to_owned(),
            Loc::String(i) => format!("{S}.strings[{i}]"),
            Loc::Entry(i) => format!("{S}.entries[{i}]"),
            Loc::EntryFile(i) => format!("{S}.entries[{i}].file"),
            Loc::EntryName(i) => format!("{S}.entries[{i}].name"),
            Loc::EntrySeat(i, k) => format!("{S}.entries[{i}].seats[{k}]"),
            Loc::EntrySpec(i, k) => format!("{S}.entries[{i}].specs[{k}]"),
            Loc::EntrySpecDisplay(i, k) => format!("{S}.entries[{i}].specs[{k}].display"),
        }
    }
}

/// Checks every invariant of `watched_rows` (`spec/model.md` §8, WP-154 §5.5).
pub(super) fn violation(
    w: &WatchedRows,
    phase: Phase,
    status: Status,
) -> Option<(Loc, &'static str)> {
    if phase != Phase::Map {
        return Some((Loc::Section, "a watched_rows section in a shard whose phase is not map"));
    }
    if status != Status::Ok {
        return Some((Loc::Section, "a watched_rows section in a shard whose status is not ok"));
    }
    for i in 1..w.strings.len() {
        if w.strings[i - 1] >= w.strings[i] {
            return Some((Loc::String(i), "strings are not strictly ascending"));
        }
    }
    let mut referenced = vec![false; w.strings.len()];
    for (i, e) in w.entries.iter().enumerate() {
        let Some(file_idx) = usize::try_from(e.file).ok().filter(|&x| x < w.strings.len()) else {
            return Some((Loc::EntryFile(i), "file index is past strings"));
        };
        if !is_file_path(&w.strings[file_idx]) {
            return Some((Loc::EntryFile(i), super::editset::path_what(&w.strings[file_idx])));
        }
        referenced[file_idx] = true;
        if e.lo >= e.hi {
            return Some((Loc::Entry(i), "lo is not below hi"));
        }
        let Some(name_idx) = usize::try_from(e.name).ok().filter(|&x| x < w.strings.len()) else {
            return Some((Loc::EntryName(i), "name index is past strings"));
        };
        if !is_plain(&w.strings[name_idx]) {
            return Some((Loc::EntryName(i), "name is not a plain identifier"));
        }
        referenced[name_idx] = true;
        for k in 1..e.seats.len() {
            if e.seats[k - 1] >= e.seats[k] {
                return Some((Loc::EntrySeat(i, k), "seats are not strictly ascending"));
            }
        }
        for (k, sp) in e.specs.iter().enumerate() {
            let Some(disp_idx) = usize::try_from(sp.display).ok().filter(|&x| x < w.strings.len())
            else {
                return Some((Loc::EntrySpecDisplay(i, k), "display index is past strings"));
            };
            if std::str::from_utf8(&w.strings[disp_idx]).is_err() {
                return Some((Loc::EntrySpecDisplay(i, k), "display is not UTF-8"));
            }
            referenced[disp_idx] = true;
            if k > 0 && e.specs[k - 1] >= *sp {
                return Some((Loc::EntrySpec(i, k), "specs are not strictly ascending"));
            }
        }
        if i > 0 {
            let p = &w.entries[i - 1];
            if (p.file, p.lo, p.hi, p.name, &p.seats) >= (e.file, e.lo, e.hi, e.name, &e.seats) {
                return Some((
                    Loc::Entry(i),
                    "entries are not strictly ascending by (file, lo, hi, name, seats)",
                ));
            }
        }
    }
    if let Some(i) = referenced.iter().position(|&r| !r) {
        return Some((Loc::String(i), "an unreferenced string in strings"));
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, w: &WatchedRows) {
    e.count(w.strings.len());
    for s in &w.strings {
        e.bytes(s);
    }
    e.count(w.entries.len());
    for entry in &w.entries {
        e.uv(entry.file).uv(entry.lo).uv(entry.hi).uv(entry.name);
        e.count(entry.seats.len());
        for seat in &entry.seats {
            enc_enum(e, seat.class);
            e.digest(&seat.key).digest(&seat.digest).uv(seat.off);
        }
        e.count(entry.specs.len());
        for sp in &entry.specs {
            enc_opt(e, sp.spec.as_ref(), |e, d| {
                e.digest(d);
            });
            e.uv(sp.display);
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    strings: Vec<usize>,
    entries: Vec<EntryOffsets>,
}

#[derive(Debug, Default)]
struct EntryOffsets {
    start: usize,
    file: usize,
    name: usize,
    seats: Vec<usize>,
    specs: Vec<[usize; 2]>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::String(i) => self.strings[i],
            Loc::Entry(i) => self.entries[i].start,
            Loc::EntryFile(i) => self.entries[i].file,
            Loc::EntryName(i) => self.entries[i].name,
            Loc::EntrySeat(i, k) => self.entries[i].seats[k],
            Loc::EntrySpec(i, k) => self.entries[i].specs[k][0],
            Loc::EntrySpecDisplay(i, k) => self.entries[i].specs[k][1],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(WatchedRows, Offsets)> {
    let mut o = Offsets { section: d.offset(), ..Offsets::default() };
    let strings = dec_list(d, Some(&mut o.strings), |d| Ok(d.bytes()?.to_vec()))?;
    let entries = dec_list(d, None, |d| {
        let mut eo = EntryOffsets { start: d.offset(), file: d.offset(), ..EntryOffsets::default() };
        let file = d.uv()?;
        let lo = d.uv()?;
        let hi = d.uv()?;
        eo.name = d.offset();
        let name = d.uv()?;
        let seats = dec_list(d, Some(&mut eo.seats), |d| {
            Ok(Seat {
                class: dec_enum(d)?,
                key: d.digest()?,
                digest: d.digest()?,
                off: d.uv()?,
            })
        })?;
        let specs = dec_list(d, None, |d| {
            let start = d.offset();
            let spec = dec_opt(d, Decoder::digest)?;
            let disp_at = d.offset();
            let display = d.uv()?;
            eo.specs.push([start, disp_at]);
            Ok(WatchedSpec { spec, display })
        })?;
        o.entries.push(eo);
        Ok(Watched { file, lo, hi, name, seats, specs })
    })?;
    Ok((WatchedRows { strings, entries }, o))
}

// ---------------------------------------------------------------------------
// JSON

const ENTRY_FIELDS: [&str; 6] = ["file", "lo", "hi", "name", "seats", "specs"];
const SEAT_FIELDS: [&str; 4] = ["class", "key", "digest", "off"];
const SPEC_FIELDS: [&str; 2] = ["spec", "display"];

pub(super) fn render(w: &WatchedRows) -> Value {
    let strings = w.strings.iter().map(|s| json_bytes(s)).collect();
    let entries = w
        .entries
        .iter()
        .map(|e| {
            let seats = e
                .seats
                .iter()
                .map(|s| {
                    object(vec![
                        ("class", json_enum(s.class)),
                        ("key", json_digest(&s.key)),
                        ("digest", json_digest(&s.digest)),
                        ("off", json_uv(s.off)),
                    ])
                })
                .collect();
            let specs = e
                .specs
                .iter()
                .map(|sp| {
                    object(vec![
                        ("spec", json_opt(sp.spec.as_ref(), json_digest)),
                        ("display", json_uv(sp.display)),
                    ])
                })
                .collect();
            object(vec![
                ("file", json_uv(e.file)),
                ("lo", json_uv(e.lo)),
                ("hi", json_uv(e.hi)),
                ("name", json_uv(e.name)),
                ("seats", Value::Array(seats)),
                ("specs", Value::Array(specs)),
            ])
        })
        .collect();
    object(vec![("strings", Value::Array(strings)), ("entries", Value::Array(entries))])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<WatchedRows> {
    let [strings, entries] = read_record(v, at, ["strings", "entries"])?;
    Ok(WatchedRows {
        strings: read_list(strings, &at.key("strings"), read_bytes)?,
        entries: read_list(entries, &at.key("entries"), |v, at| {
            let [file, lo, hi, name, seats, specs] = read_record(v, at, ENTRY_FIELDS)?;
            Ok(Watched {
                file: read_uv(file, &at.key("file"))?,
                lo: read_uv(lo, &at.key("lo"))?,
                hi: read_uv(hi, &at.key("hi"))?,
                name: read_uv(name, &at.key("name"))?,
                seats: read_list(seats, &at.key("seats"), |v, at| {
                    let [class, key, digest, off] = read_record(v, at, SEAT_FIELDS)?;
                    Ok(Seat {
                        class: read_enum(class, &at.key("class"))?,
                        key: read_digest(key, &at.key("key"))?,
                        digest: read_digest(digest, &at.key("digest"))?,
                        off: read_uv(off, &at.key("off"))?,
                    })
                })?,
                specs: read_list(specs, &at.key("specs"), |v, at| {
                    let [spec, display] = read_record(v, at, SPEC_FIELDS)?;
                    Ok(WatchedSpec {
                        spec: read_opt(spec, &at.key("spec"), read_digest)?,
                        display: read_uv(display, &at.key("display"))?,
                    })
                })?,
            })
        })?,
    })
}
