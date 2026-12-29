//! Section 58 (`relaxed`) of a verify shard (`spec/model.md` §8.11; work
//! packages WP-187, WP-713 and WP-891). Ids 42 (before `ChangedSite::flags`,
//! WP-189 FR2), 45 (before the texts and the entity, WP-713) and 54 (before
//! the gaps, WP-891) are retired.
//!
//! Present only when `phase == Verify`, `status == Ok`, `verdict.kind` is
//! `Verified` or `Mismatch`, and at least one pair was accepted by step 2r.

use crate::json::Value;
use crate::relaxed::{
    Accepted, CHANGED_EXPOSED, CHANGED_FLAGS, CHANGED_MAIN_FILE, ChangedSite, Gap,
};
use crate::verdict::VerdictKind;
use crate::wire::{Decoder, Encoder};
use crate::{Digest, Phase, Status};

use super::common::{
    JResult, Result, dec_enum, dec_list, enc_enum, json_bytes, json_digest, json_enum, json_uv,
    object, read_bytes, read_digest, read_enum, read_list, read_record, read_str, read_uv,
};
use super::{At, MESSAGE_MAX};

/// Section 58 (`spec/model.md` §8).
pub(super) const ID: u64 = 58;

/// Where a section 58 invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Entry(usize),
    Changed(usize, usize),
    Name(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.relaxed";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Entry(i) => format!("{S}[{i}]"),
            Loc::Changed(i, j) => format!("{S}[{i}].changed[{j}]"),
            Loc::Name(i) => format!("{S}[{i}].name"),
        }
    }
}

/// Context from the enclosing shard for section 58's placement invariants.
#[derive(Clone, Copy, Debug)]
pub(super) struct Context {
    pub phase: Phase,
    pub status: Status,
    pub verdict_kind: Option<VerdictKind>,
}

/// Section 58's invariants (`spec/model.md` §8):
/// - phase `verify`, status `ok`, verdict `verified` or `mismatch`;
/// - non-empty;
/// - strictly ascending by `(class, key)`;
/// - each entry has `!changed.is_empty() || strings > 0`;
/// - each entry's `changed` is strictly ascending by `index`;
/// - each changed site's `flags` has no bit outside [`CHANGED_FLAGS`], and a
///   string site none of a set site's two;
/// - an entry has no more string sites than `strings`;
/// - each entry's `texts` ascend, and it has no more of them than `strings`;
/// - the same of its `gaps`;
/// - each entry's `name` is at most [`MESSAGE_MAX`] bytes.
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
        let of_sets = CHANGED_EXPOSED | CHANGED_MAIN_FILE;
        if let Some(j) = e.changed.iter().position(|c| c.is_string() && c.flags & of_sets != 0) {
            return Some((Loc::Changed(i, j), "a changed string site has a flag of a set site"));
        }
        if e.changed.iter().filter(|c| c.is_string()).count() as u64 > e.strings {
            return Some((Loc::Entry(i), "a relaxed entry has more string sites than strings"));
        }
        if e.texts.len() as u64 > e.strings || !e.texts.is_sorted() {
            return Some((Loc::Entry(i), "a relaxed entry's texts are not its strings, ascending"));
        }
        if e.gaps.len() as u64 > e.strings || !e.gaps.is_sorted() {
            return Some((
                Loc::Entry(i),
                "a relaxed entry's gaps are not those of its strings, ascending",
            ));
        }
        if e.name.len() > MESSAGE_MAX {
            return Some((Loc::Name(i), "relaxed entry name is longer than 4096 bytes"));
        }
    }
    None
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
        e.uv(a.strings).count(a.texts.len());
        for (before, after) in &a.texts {
            e.digest(before).digest(after);
        }
        e.count(a.gaps.len());
        for gap in a.gaps.iter().flat_map(|(before, after)| [before, after]) {
            e.bytes(&gap.path).uv(gap.offset);
        }
        e.bool(a.entity.is_some());
        if let Some(entity) = &a.entity {
            e.digest(entity);
        }
        e.bytes(&a.file).str(&a.name);
    }
}

/// File offsets of one decoded entry.
#[derive(Debug)]
struct EntryOffsets {
    entry: usize,
    changed: Vec<usize>,
    name: usize,
}

/// File offsets of what a section 58 invariant can name.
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
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Vec<Accepted>, Offsets)> {
    let section = d.offset();
    let mut entry_offsets = Vec::new();
    let entries = dec_list(d, None, |d| {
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
        let texts = dec_list(d, None, |d| Ok((d.digest()?, d.digest()?)))?;
        let gap = |d: &mut Decoder<'_>| Ok(Gap { path: d.bytes()?.to_vec(), offset: d.uv()? });
        let gaps = dec_list(d, None, |d| Ok((gap(d)?, gap(d)?)))?;
        let entity = if d.bool()? { Some(d.digest()?) } else { None };
        let file = d.bytes()?.to_vec();
        let name_at = d.offset();
        let name = d.str()?.to_owned();
        entry_offsets.push(EntryOffsets { entry, changed: changed_offsets, name: name_at });
        Ok(Accepted {
            class,
            key,
            relaxed,
            pattern,
            changed,
            strings,
            texts,
            gaps,
            entity,
            file,
            name,
        })
    })?;
    Ok((entries, Offsets { section, entries: entry_offsets }))
}

pub(super) fn render(entries: &[Accepted]) -> Value {
    let text = |(before, after): &(Digest, Digest)| {
        object(vec![("before", json_digest(before)), ("after", json_digest(after))])
    };
    let gap = |g: &Gap| object(vec![("path", json_bytes(&g.path)), ("offset", json_uv(g.offset))]);
    let gaps =
        |(before, after): &(Gap, Gap)| object(vec![("before", gap(before)), ("after", gap(after))]);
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
            object(vec![
                ("class", json_enum(a.class)),
                ("key", json_digest(&a.key)),
                ("relaxed", json_digest(&a.relaxed)),
                ("pattern", json_digest(&a.pattern)),
                ("changed", Value::Array(changed)),
                ("strings", json_uv(a.strings)),
                ("texts", Value::Array(a.texts.iter().map(text).collect())),
                ("gaps", Value::Array(a.gaps.iter().map(gaps).collect())),
                ("entity", a.entity.as_ref().map_or(Value::Null, json_digest)),
                ("file", json_bytes(&a.file)),
                ("name", Value::Str(a.name.clone())),
            ])
        })
        .collect();
    Value::Array(items)
}

fn read_gap(v: &Value, at: &At<'_>) -> JResult<Gap> {
    let [path, offset] = read_record(v, at, ["path", "offset"])?;
    Ok(Gap {
        path: read_bytes(path, &at.key("path"))?,
        offset: read_uv(offset, &at.key("offset"))?,
    })
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Vec<Accepted>> {
    read_list(v, at, |v, at| {
        let [class, key, relaxed, pattern, changed, strings, texts, gaps, entity, file, name] =
            read_record(
                v,
                at,
                [
                    "class", "key", "relaxed", "pattern", "changed", "strings", "texts", "gaps",
                    "entity", "file", "name",
                ],
            )?;
        let changed = read_list(changed, &at.key("changed"), |v, at| {
            let [index, rows, flags] = read_record(v, at, ["index", "rows", "flags"])?;
            Ok(ChangedSite {
                index: read_uv(index, &at.key("index"))?,
                rows: read_uv(rows, &at.key("rows"))?,
                flags: read_uv(flags, &at.key("flags"))?,
            })
        })?;
        let texts = read_list(texts, &at.key("texts"), |v, at| {
            let [before, after] = read_record(v, at, ["before", "after"])?;
            Ok((read_digest(before, &at.key("before"))?, read_digest(after, &at.key("after"))?))
        })?;
        let gaps = read_list(gaps, &at.key("gaps"), |v, at| {
            let [before, after] = read_record(v, at, ["before", "after"])?;
            Ok((read_gap(before, &at.key("before"))?, read_gap(after, &at.key("after"))?))
        })?;
        Ok(Accepted {
            class: read_enum(class, &at.key("class"))?,
            key: read_digest(key, &at.key("key"))?,
            relaxed: read_digest(relaxed, &at.key("relaxed"))?,
            pattern: read_digest(pattern, &at.key("pattern"))?,
            changed,
            strings: read_uv(strings, &at.key("strings"))?,
            texts,
            gaps,
            entity: match entity {
                Value::Null => None,
                v => Some(read_digest(v, &at.key("entity"))?),
            },
            file: read_bytes(file, &at.key("file"))?,
            name: read_str(name, &at.key("name"))?.to_owned(),
        })
    })
}
