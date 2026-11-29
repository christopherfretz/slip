//! Refusal pin sets: shard section **45** (`pins`, `spec/model.md` §8) and
//! edit-set section **EDTS 3** (`pins`, `spec/edits.md` §6, `spec/migrate.md` §8;
//! work package WP-193).

use std::collections::BTreeSet;

use crate::edits::{Edits, InsertStance, PinEntry, PinSite, Place, Stance};
use crate::editset::{EditSet, InsertSite};
use crate::json::Value;
use crate::wire::{Decoder, Encoder};
use crate::{Digest, FileRef, Phase, Status};

use super::At;
use super::common::{
    JResult, Result, dec_list, malformed, object, read_digest, read_list, read_record,
};
use super::edits::{dec_place, enc_place, json_digests, json_place, read_place, within};
use super::insertions::{dec_site, enc_site, json_site, offset_within, read_site};

/// The section id in a map shard (`spec/model.md` §8).
pub(super) const SHARD_ID: u64 = 45;

/// The section id in an edit set (`spec/edits.md` §6).
pub(super) const EDITSET_ID: u64 = 3;

// ---------------------------------------------------------------------------
// Invariants

#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Entry(usize),
    Site(usize),
    Pin(usize, usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.pins";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Entry(i) => format!("{S}[{i}]"),
            Loc::Site(i) => format!("{S}[{i}].site"),
            Loc::Pin(i, j) => format!("{S}[{i}].pins[{j}]"),
        }
    }
}

fn site_within(files: &[FileRef], site: PinSite) -> bool {
    match site {
        PinSite::Range(p) => within(files, &p),
        PinSite::Insert(s) => offset_within(files, s.file, s.at),
    }
}

fn entries_violation(files: &[FileRef], entries: &[PinEntry]) -> Option<(Loc, &'static str)> {
    if entries.is_empty() {
        return Some((Loc::Section, "a pins section is empty"));
    }
    for (i, entry) in entries.iter().enumerate() {
        if !site_within(files, entry.site) {
            return Some((Loc::Site(i), "a pin entry's site is not within its file"));
        }
        if i > 0 && entries[i - 1].site >= entry.site {
            return Some((Loc::Entry(i), "pin entries are not strictly ascending by site"));
        }
        if let Some(j) = (1..entry.pins.len()).find(|&j| entry.pins[j - 1] >= entry.pins[j]) {
            return Some((Loc::Pin(i, j), "a pin entry's pins are not strictly ascending"));
        }
    }
    None
}

/// Validates shard section 45 (`pins`) against the shard's phase, status and
/// `edits` section.
pub(super) fn shard_violation(
    entries: &[PinEntry],
    phase: Phase,
    status: Status,
    edits: Option<&Edits>,
) -> Option<(Loc, &'static str)> {
    if phase != Phase::Map {
        return Some((Loc::Section, "a pins section in a shard whose phase is not map"));
    }
    if status != Status::Ok {
        return Some((Loc::Section, "a pins section in a shard whose status is not ok"));
    }
    let Some(e) = edits else {
        return Some((Loc::Section, "a pins section in a shard with no edits section"));
    };
    if e.failure.is_some() {
        return Some((Loc::Section, "a failed run has a pins section"));
    }
    if let Some(v) = entries_violation(&e.files, entries) {
        return Some(v);
    }
    let subject_ids: BTreeSet<Digest> = e.subjects.iter().map(|s| s.id).collect();
    for (i, entry) in entries.iter().enumerate() {
        for (j, key) in entry.pins.iter().enumerate() {
            if !subject_ids.contains(key) {
                return Some((Loc::Pin(i, j), "a pin key is not a subject of edits"));
            }
        }
    }
    let mut refuse_sites: BTreeSet<PinSite> = BTreeSet::new();
    for c in &e.claims {
        if c.stance == Stance::Refuse {
            refuse_sites.insert(PinSite::Range(Place { file: c.file, lo: c.lo, hi: c.hi }));
        }
    }
    for c in &e.insertions {
        if c.stance == InsertStance::Refuse {
            refuse_sites.insert(PinSite::Insert(InsertSite {
                file: c.file,
                at: c.at,
                side: c.side,
                rank: c.rank,
            }));
        }
    }
    for (i, entry) in entries.iter().enumerate() {
        if !refuse_sites.contains(&entry.site) {
            return Some((Loc::Site(i), "a pin entry's site has no refuse claim in edits"));
        }
    }
    if entries.len() != refuse_sites.len() {
        return Some((Loc::Section, "a refuse claim in edits has no pin entry"));
    }
    None
}

/// Validates edit-set section EDTS 3 (`pins`) when `x.pins` is non-empty.
pub(super) fn editset_violation(x: &EditSet) -> Option<(Loc, &'static str)> {
    if x.pins.is_empty() {
        return None;
    }
    if let Some(v) = entries_violation(&x.files, &x.pins) {
        return Some(v);
    }
    let subject_ids: BTreeSet<Digest> = x.subjects.iter().map(|s| s.id).collect();
    for (i, entry) in x.pins.iter().enumerate() {
        for (j, key) in entry.pins.iter().enumerate() {
            if !subject_ids.contains(key) {
                return Some((Loc::Pin(i, j), "a pin key is not a subject of the edit set"));
            }
        }
    }
    let mut refusal_sites: BTreeSet<PinSite> = BTreeSet::new();
    for r in &x.refusals {
        if let Some(file) = r.file {
            refusal_sites.insert(PinSite::Range(Place { file, lo: r.lo, hi: r.hi }));
        }
    }
    for r in &x.insertions.refusals {
        refusal_sites.insert(PinSite::Insert(InsertSite {
            file: r.file,
            at: r.at,
            side: r.side,
            rank: r.rank,
        }));
    }
    for (i, entry) in x.pins.iter().enumerate() {
        if !refusal_sites.contains(&entry.site) {
            return Some((Loc::Site(i), "a pin entry's site has no refusal in the edit set"));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn enc_pin_site(e: &mut Encoder, site: PinSite) {
    match site {
        PinSite::Range(p) => {
            e.uv(0);
            enc_place(e, &p);
        }
        PinSite::Insert(s) => {
            e.uv(1);
            enc_site(e, &s);
        }
    }
}

pub(super) fn dec_pin_site(d: &mut Decoder<'_>) -> Result<PinSite> {
    let at = d.offset();
    match d.uv()? {
        0 => Ok(PinSite::Range(dec_place(d)?)),
        1 => Ok(PinSite::Insert(dec_site(d)?)),
        _ => Err(malformed(at, "unlisted PinSite value")),
    }
}

pub(super) fn encode(e: &mut Encoder, entries: &[PinEntry]) {
    e.count(entries.len());
    for entry in entries {
        enc_pin_site(e, entry.site);
        e.count(entry.pins.len());
        for k in &entry.pins {
            e.digest(k);
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Offsets {
    pub(super) section: usize,
    entry: Vec<EntryOffsets>,
}

#[derive(Debug, Default)]
struct EntryOffsets {
    start: usize,
    site: usize,
    pins: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Entry(i) => self.entry[i].start,
            Loc::Site(i) => self.entry[i].site,
            Loc::Pin(i, j) => self.entry[i].pins[j],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Vec<PinEntry>, Offsets)> {
    let mut o = Offsets { section: d.offset(), entry: Vec::new() };
    let entries = dec_list(d, None, |d| {
        let start = d.offset();
        let site_at = d.offset();
        let site = dec_pin_site(d)?;
        let mut pin_offsets = Vec::new();
        let pins = dec_list(d, None, |d| {
            pin_offsets.push(d.offset());
            d.digest()
        })?;
        o.entry.push(EntryOffsets { start, site: site_at, pins: pin_offsets });
        Ok(PinEntry { site, pins })
    })?;
    Ok((entries, o))
}

// ---------------------------------------------------------------------------
// JSON

fn json_pin_site(site: PinSite) -> Value {
    match site {
        PinSite::Range(p) => object(vec![("range", json_place(&p))]),
        PinSite::Insert(s) => object(vec![("insert", json_site(&s))]),
    }
}

fn read_pin_site(v: &Value, at: &At<'_>) -> JResult<PinSite> {
    let Value::Object(entries) = v else {
        return Err(at.error("expected an object"));
    };
    if entries.len() != 1 {
        return Err(at.error("expected a single-key object (\"range\" or \"insert\")"));
    }
    let (tag, body) = &entries[0];
    match tag.as_str() {
        "range" => Ok(PinSite::Range(read_place(body, &at.key("range"))?)),
        "insert" => Ok(PinSite::Insert(read_site(body, &at.key("insert"))?)),
        _ => Err(at.error("expected \"range\" or \"insert\"")),
    }
}

pub(super) fn render(entries: &[PinEntry]) -> Value {
    Value::Array(
        entries
            .iter()
            .map(|e| object(vec![("site", json_pin_site(e.site)), ("pins", json_digests(&e.pins))]))
            .collect(),
    )
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Vec<PinEntry>> {
    read_list(v, at, |v, at| {
        let [site, pins] = read_record(v, at, ["site", "pins"])?;
        Ok(PinEntry {
            site: read_pin_site(site, &at.key("site"))?,
            pins: read_list(pins, &at.key("pins"), read_digest)?,
        })
    })
}
