//! Section 45 (`relaxed`) of a verify shard (`spec/model.md` §8; work package
//! WP-187). WP-189 FR2 gave `ChangedSite` its `flags` and moved the section
//! from id 42, now retired, to 45 (44 is `ownership_pending`).
//!
//! Present only when `phase == Verify`, `status == Ok`, `verdict.kind` is
//! `Verified` or `Mismatch`, and at least one pair was accepted by step 2r.

use crate::json::Value;
use crate::relaxed::{
    Accepted, CHANGED_EXPOSED, CHANGED_FLAGS, CHANGED_MAIN_FILE, CHANGED_PREMISE, ChangedSite,
    DECLARATIONS, Declarations, Uninstantiated,
};
use crate::verdict::VerdictKind;
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::common::{
    JResult, Result, dec_enum, dec_list, enc_enum, json_bytes, json_digest, json_enum, json_uv,
    malformed, object, read_bytes, read_digest, read_enum, read_list, read_record, read_str,
    read_uv,
};
use super::{At, MESSAGE_MAX};

/// Section 45 (`spec/model.md` §8); 42 is retired (WP-189 FR2).
pub(super) const ID: u64 = 45;

/// Where a section 45 invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Entry(usize),
    Changed(usize, usize),
    Name(usize),
    Uninstantiated(usize, usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.relaxed";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Entry(i) => format!("{S}[{i}]"),
            Loc::Changed(i, j) => format!("{S}[{i}].changed[{j}]"),
            Loc::Name(i) => format!("{S}[{i}].name"),
            Loc::Uninstantiated(i, j) => format!("{S}[{i}].uninstantiated[{j}]"),
        }
    }
}

/// Context from the enclosing shard for section 45's placement invariants.
#[derive(Clone, Copy, Debug)]
pub(super) struct Context {
    pub phase: Phase,
    pub status: Status,
    pub verdict_kind: Option<VerdictKind>,
}

/// Section 45's invariants (`spec/model.md` §8):
/// - phase `verify`, status `ok`, verdict `verified` or `mismatch`;
/// - non-empty;
/// - strictly ascending by `(class, key)`;
/// - each entry has `!changed.is_empty() || strings > 0`;
/// - each entry's `changed` is strictly ascending by `index`;
/// - each changed site's `flags` has no bit outside [`CHANGED_FLAGS`], and a
///   string site none of a set site's three;
/// - an entry has no more string sites than `strings`;
/// - each entry's `name` is at most [`MESSAGE_MAX`] bytes;
/// - `uninstantiated` is strictly ascending by `index`, each a set site of
///   `changed` with no row, with names as [`Declarations`] says.
pub(super) fn violation(entries: &[Accepted], cx: Context) -> Option<(Loc, &'static str)> {
    if cx.phase != Phase::Verify {
        return Some((Loc::Section, "a relaxed section in a shard whose phase is not verify"));
    }
    if cx.status != Status::Ok {
        return Some((Loc::Section, "a relaxed section in a shard whose status is not ok"));
    }
    if !matches!(cx.verdict_kind, Some(VerdictKind::Verified | VerdictKind::Mismatch)) {
        return Some((
            Loc::Section,
            "a relaxed section in a shard whose verdict is not verified or mismatch",
        ));
    }
    if entries.is_empty() {
        return Some((Loc::Section, "a relaxed section is empty"));
    }
    for (i, e) in entries.iter().enumerate() {
        if i > 0 && (entries[i - 1].class, entries[i - 1].key) >= (e.class, e.key) {
            return Some((
                Loc::Entry(i),
                "relaxed entries are not strictly ascending by (class, key)",
            ));
        }
        if e.changed.is_empty() && e.strings == 0 {
            return Some((
                Loc::Entry(i),
                "a relaxed entry has no changed set site and strings is 0",
            ));
        }
        if let Some(j) =
            (1..e.changed.len()).find(|&j| e.changed[j - 1].index >= e.changed[j].index)
        {
            return Some((
                Loc::Changed(i, j),
                "changed set sites are not strictly ascending by index",
            ));
        }
        if let Some(j) = e.changed.iter().position(|c| c.flags & !CHANGED_FLAGS != 0) {
            return Some((Loc::Changed(i, j), "a changed set site has an unknown flag"));
        }
        let of_sets = CHANGED_EXPOSED | CHANGED_MAIN_FILE | CHANGED_PREMISE;
        if let Some(j) = e.changed.iter().position(|c| c.is_string() && c.flags & of_sets != 0) {
            return Some((Loc::Changed(i, j), "a changed string site has a flag of a set site"));
        }
        if e.changed.iter().filter(|c| c.is_string()).count() as u64 > e.strings {
            return Some((Loc::Entry(i), "a relaxed entry has more string sites than strings"));
        }
        if e.name.len() > MESSAGE_MAX {
            return Some((Loc::Name(i), "relaxed entry name is longer than 4096 bytes"));
        }
        for (j, u) in e.uninstantiated.iter().enumerate() {
            let at = Loc::Uninstantiated(i, j);
            if j > 0 && e.uninstantiated[j - 1].index >= u.index {
                return Some((at, "uninstantiated sites are not strictly ascending by index"));
            }
            if !e.changed.iter().any(|c| c.index == u.index && c.rows == 0 && !c.is_string()) {
                return Some((at, "an uninstantiated site is no changed set site without a row"));
            }
            if ![&u.lost, &u.gained].into_iter().all(well_formed) {
                return Some((at, "the declarations of an uninstantiated site are malformed"));
            }
        }
    }
    None
}

fn well_formed(d: &Declarations) -> bool {
    d.names.len() <= DECLARATIONS
        && (d.more == 0 || d.names.len() == DECLARATIONS)
        && d.names.is_sorted()
        && d.names.iter().all(|n| (1..=MESSAGE_MAX).contains(&n.len()))
}

pub(super) fn encode(e: &mut Encoder, entries: &[Accepted]) {
    e.count(entries.len());
    for a in entries {
        enc_enum(e, a.class);
        e.digest(&a.key).digest(&a.relaxed).digest(&a.pattern);
        e.count(a.changed.len());
        for c in &a.changed {
            e.uv(c.index).uv(c.rows).uv(c.flags);
        }
        e.uv(a.strings).bytes(&a.file).str(&a.name);
    }
    // An optional last list: a section without one is as it was before WP-730.
    let rows = entries.iter().map(|a| a.uninstantiated.len()).sum();
    if rows == 0 {
        return;
    }
    e.count(rows);
    for (i, a) in entries.iter().enumerate() {
        for u in &a.uninstantiated {
            e.count(i).uv(u.index).uv(u.line);
            for d in [&u.lost, &u.gained] {
                e.count(d.names.len());
                for name in &d.names {
                    e.str(name);
                }
                e.uv(d.more);
            }
        }
    }
}

/// File offsets of one decoded entry.
#[derive(Debug)]
struct EntryOffsets {
    entry: usize,
    changed: Vec<usize>,
    name: usize,
    uninstantiated: Vec<usize>,
}

/// File offsets of what a section 45 invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    entries: Vec<EntryOffsets>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Entry(i) => self.entries[i].entry,
            Loc::Changed(i, j) => self.entries[i].changed[j],
            Loc::Name(i) => self.entries[i].name,
            Loc::Uninstantiated(i, j) => self.entries[i].uninstantiated[j],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Vec<Accepted>, Offsets)> {
    let section = d.offset();
    let mut entry_offsets = Vec::new();
    let mut entries = dec_list(d, None, |d| {
        let entry = d.offset();
        let class = dec_enum(d)?;
        let key = d.digest()?;
        let relaxed = d.digest()?;
        let pattern = d.digest()?;
        let mut changed_offsets = Vec::new();
        let changed = dec_list(d, Some(&mut changed_offsets), |d| {
            Ok(ChangedSite { index: d.uv()?, rows: d.uv()?, flags: d.uv()? })
        })?;
        let strings = d.uv()?;
        let file = d.bytes()?.to_vec();
        let name_at = d.offset();
        let name = d.str()?.to_owned();
        entry_offsets.push(EntryOffsets {
            entry,
            changed: changed_offsets,
            name: name_at,
            uninstantiated: Vec::new(),
        });
        let uninstantiated = Vec::new();
        Ok(Accepted { class, key, relaxed, pattern, changed, strings, file, name, uninstantiated })
    })?;
    if d.remaining() != 0 {
        let start = d.offset();
        let mut previous = 0;
        let rows = dec_list(d, None, |d| {
            let at = d.offset();
            let i = d.count()?;
            if i < previous || i >= entries.len() {
                return Err(malformed(at, "an uninstantiated site names no entry, or is late"));
            }
            previous = i;
            let index = d.uv()?;
            let line = d.uv()?;
            let mut declarations = || {
                let names = dec_list(d, None, |d| Ok(d.str()?.to_owned()))?;
                Ok(Declarations { names, more: d.uv()? })
            };
            let (lost, gained) = (declarations()?, declarations()?);
            entries[i].uninstantiated.push(Uninstantiated { index, line, lost, gained });
            entry_offsets[i].uninstantiated.push(at);
            Ok(())
        })?;
        if rows.is_empty() {
            return Err(malformed(start, "empty list of uninstantiated sites"));
        }
    }
    Ok((entries, Offsets { section, entries: entry_offsets }))
}

pub(super) fn render(entries: &[Accepted]) -> Value {
    let items = entries
        .iter()
        .map(|a| {
            let changed = a
                .changed
                .iter()
                .map(|c| {
                    object(vec![
                        ("index", json_uv(c.index)),
                        ("rows", json_uv(c.rows)),
                        ("flags", json_uv(c.flags)),
                    ])
                })
                .collect();
            let mut members = vec![
                ("class", json_enum(a.class)),
                ("key", json_digest(&a.key)),
                ("relaxed", json_digest(&a.relaxed)),
                ("pattern", json_digest(&a.pattern)),
                ("changed", Value::Array(changed)),
                ("strings", json_uv(a.strings)),
                ("file", json_bytes(&a.file)),
                ("name", Value::Str(a.name.clone())),
            ];
            if !a.uninstantiated.is_empty() {
                let rows = a.uninstantiated.iter().map(render_uninstantiated).collect();
                members.push((UNINSTANTIATED, Value::Array(rows)));
            }
            object(members)
        })
        .collect();
    Value::Array(items)
}

const UNINSTANTIATED: &str = "uninstantiated";

fn render_uninstantiated(u: &Uninstantiated) -> Value {
    let declarations = |d: &Declarations| {
        let names = d.names.iter().map(|n| Value::Str(n.clone())).collect();
        object(vec![("names", Value::Array(names)), ("more", json_uv(d.more))])
    };
    object(vec![
        ("index", json_uv(u.index)),
        ("line", json_uv(u.line)),
        ("lost", declarations(&u.lost)),
        ("gained", declarations(&u.gained)),
    ])
}

fn read_uninstantiated(v: &Value, at: &At<'_>) -> JResult<Vec<Uninstantiated>> {
    let rows = read_list(v, at, |v, at| {
        let [index, line, lost, gained] = read_record(v, at, ["index", "line", "lost", "gained"])?;
        let declarations = |v, at: &At<'_>| {
            let [names, more] = read_record(v, at, ["names", "more"])?;
            let names =
                read_list(names, &at.key("names"), |v, at| Ok(read_str(v, at)?.to_owned()))?;
            Ok(Declarations { names, more: read_uv(more, &at.key("more"))? })
        };
        Ok(Uninstantiated {
            index: read_uv(index, &at.key("index"))?,
            line: read_uv(line, &at.key("line"))?,
            lost: declarations(lost, &at.key("lost"))?,
            gained: declarations(gained, &at.key("gained"))?,
        })
    })?;
    if rows.is_empty() { Err(at.error("empty list of uninstantiated sites")) } else { Ok(rows) }
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Vec<Accepted>> {
    read_list(v, at, |v, at| {
        const FIELDS: [&str; 9] = [
            "class",
            "key",
            "relaxed",
            "pattern",
            "changed",
            "strings",
            "file",
            "name",
            UNINSTANTIATED,
        ];
        let mut uninstantiated = Vec::new();
        let fields = if v.get(UNINSTANTIATED).is_some() {
            let [fields @ .., rows] = read_record(v, at, FIELDS)?;
            uninstantiated = read_uninstantiated(rows, &at.key(UNINSTANTIATED))?;
            fields
        } else {
            let [fields @ .., _] = FIELDS;
            read_record(v, at, fields)?
        };
        let [class, key, relaxed, pattern, changed, strings, file, name] = fields;
        let changed = read_list(changed, &at.key("changed"), |v, at| {
            let [index, rows, flags] = read_record(v, at, ["index", "rows", "flags"])?;
            Ok(ChangedSite {
                index: read_uv(index, &at.key("index"))?,
                rows: read_uv(rows, &at.key("rows"))?,
                flags: read_uv(flags, &at.key("flags"))?,
            })
        })?;
        Ok(Accepted {
            class: read_enum(class, &at.key("class"))?,
            key: read_digest(key, &at.key("key"))?,
            relaxed: read_digest(relaxed, &at.key("relaxed"))?,
            pattern: read_digest(pattern, &at.key("pattern"))?,
            changed,
            strings: read_uv(strings, &at.key("strings"))?,
            file: read_bytes(file, &at.key("file"))?,
            name: read_str(name, &at.key("name"))?.to_owned(),
            uninstantiated,
        })
    })
}
