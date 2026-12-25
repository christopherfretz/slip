//! Section 54 (`relaxed`) of a verify shard (`spec/model.md` §8.11; work
//! packages WP-187 and WP-799). Ids 42 (before `ChangedSite::flags`, WP-189
//! FR2) and 45 (before the texts and the differing rows, WP-799) are retired.
//!
//! Present only when `phase == Verify`, `status == Ok`, `verdict.kind` is
//! `Verified` or `Mismatch`, and a pair was accepted by step 2r or, with
//! `Mismatch`, a row that differs is left to the comparison of the compiled
//! code.

use crate::json::Value;
use crate::relaxed::{
    Accepted, CHANGED_EXPOSED, CHANGED_FLAGS, CHANGED_MAIN_FILE, ChangedSite, DifferingRow,
    Relaxed, RowHolder, RowSites,
};
use crate::verdict::VerdictKind;
use crate::wire::{Decoder, Encoder};
use crate::{Digest, Phase, Status};

use super::common::{
    JResult, Result, dec_enum, dec_list, dec_opt, enc_enum, json_bytes, json_digest, json_enum,
    json_opt, json_uv, malformed, object, read_bool, read_bytes, read_digest, read_enum, read_list,
    read_opt, read_record, read_str, read_uv,
};
use super::{At, MESSAGE_MAX};

/// Section 54 (`spec/model.md` §8); 42 and 45 are retired.
pub(super) const ID: u64 = 54;

/// Where a section 54 invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Entry(usize),
    Changed(usize, usize),
    Name(usize),
    Row(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.relaxed";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Entry(i) => format!("{S}.accepted[{i}]"),
            Loc::Changed(i, j) => format!("{S}.accepted[{i}].changed[{j}]"),
            Loc::Name(i) => format!("{S}.accepted[{i}].name"),
            Loc::Row(i) => format!("{S}.rows[{i}]"),
        }
    }
}

/// Context from the enclosing shard for section 54's placement invariants.
#[derive(Clone, Copy, Debug)]
pub(super) struct Context {
    pub phase: Phase,
    pub status: Status,
    pub verdict_kind: Option<VerdictKind>,
}

/// Section 54's invariants (`spec/model.md` §8.11):
/// - phase `verify`, status `ok`, verdict `verified` or `mismatch`;
/// - one of the two lists is non-empty;
/// - the accepted pairs are strictly ascending by `(class, key)`;
/// - each entry has `!changed.is_empty() || strings > 0`;
/// - each entry's `changed` is strictly ascending by `index`;
/// - each changed site's `flags` has no bit outside [`CHANGED_FLAGS`], and a
///   string site none of a set site's two;
/// - an entry has no more string sites and no more texts than `strings`, and
///   its texts are ascending;
/// - each entry's `name` is at most [`MESSAGE_MAX`] bytes;
/// - then the rows, see [`row_violation`].
pub(super) fn violation(x: &Relaxed, cx: Context) -> Option<(Loc, &'static str)> {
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
    let entries = &x.accepted;
    if entries.is_empty() && x.rows.is_empty() {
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
            return Some((
                Loc::Entry(i),
                "a relaxed entry has more texts than strings, or not in ascending order",
            ));
        }
        if e.name.len() > MESSAGE_MAX {
            return Some((Loc::Name(i), "relaxed entry name is longer than 4096 bytes"));
        }
    }
    if !x.rows.is_empty() && cx.verdict_kind != Some(VerdictKind::Mismatch) {
        return Some((Loc::Row(0), "a differing row beside a verdict that is not mismatch"));
    }
    for (i, r) in x.rows.iter().enumerate() {
        if i > 0 && x.rows[i - 1].key >= r.key {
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
        for h in &s.holders {
            if h.units.is_empty() || h.units.windows(2).any(|w| w[0] >= w[1]) {
                return Some("the units of a holder are empty or not strictly ascending");
            }
            if h.symbol.len() > MESSAGE_MAX {
                return Some("the symbol of a holder is longer than 4096 bytes");
            }
        }
    }
    None
}

pub(super) fn encode(e: &mut Encoder, x: &Relaxed) {
    e.count(x.accepted.len());
    for a in &x.accepted {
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
        e.bytes(&a.file).str(&a.name);
    }
    e.count(x.rows.len());
    for r in &x.rows {
        e.digest(&r.key);
        enc_enum(e, r.kind);
        e.bytes(&r.file).str(&r.name);
        for sites in [&r.pre, &r.post] {
            e.u8(u8::from(sites.is_some()));
            if let Some(sites) = sites {
                encode_sites(e, sites);
            }
        }
    }
}

fn encode_sites(e: &mut Encoder, s: &RowSites) {
    e.u8(u8::from(s.further)).str(&s.unknown).count(s.holders.len());
    for h in &s.holders {
        e.count(h.units.len());
        for u in &h.units {
            e.digest(u);
        }
        e.bytes(&h.file).uv(h.line).u8(u8::from(h.compiled)).str(&h.symbol);
    }
}

/// File offsets of one decoded entry.
#[derive(Debug)]
struct EntryOffsets {
    entry: usize,
    changed: Vec<usize>,
    name: usize,
}

/// File offsets of what a section 54 invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    entries: Vec<EntryOffsets>,
    rows: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Entry(i) => self.entries[i].entry,
            Loc::Changed(i, j) => self.entries[i].changed[j],
            Loc::Name(i) => self.entries[i].name,
            Loc::Row(i) => self.rows[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Relaxed, Offsets)> {
    let section = d.offset();
    let mut entry_offsets = Vec::new();
    let accepted = dec_list(d, None, |d| {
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
        let file = d.bytes()?.to_vec();
        let name_at = d.offset();
        let name = d.str()?.to_owned();
        entry_offsets.push(EntryOffsets { entry, changed: changed_offsets, name: name_at });
        Ok(Accepted { class, key, relaxed, pattern, changed, strings, texts, file, name })
    })?;
    let mut row_offsets = Vec::new();
    let rows = dec_list(d, Some(&mut row_offsets), |d| {
        Ok(DifferingRow {
            key: d.digest()?,
            kind: dec_enum(d)?,
            file: d.bytes()?.to_vec(),
            name: d.str()?.to_owned(),
            pre: dec_opt(d, decode_sites)?,
            post: dec_opt(d, decode_sites)?,
        })
    })?;
    Ok((Relaxed { accepted, rows }, Offsets { section, entries: entry_offsets, rows: row_offsets }))
}

fn decode_sites(d: &mut Decoder<'_>) -> Result<RowSites> {
    Ok(RowSites {
        further: dec_bool(d)?,
        unknown: d.str()?.to_owned(),
        holders: dec_list(d, None, |d| {
            Ok(RowHolder {
                units: dec_list(d, None, Decoder::digest)?,
                file: d.bytes()?.to_vec(),
                line: d.uv()?,
                compiled: dec_bool(d)?,
                symbol: d.str()?.to_owned(),
            })
        })?,
    })
}

fn dec_bool(d: &mut Decoder<'_>) -> Result<bool> {
    let at = d.offset();
    match d.u8()? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(malformed(at, "bool is not 0 or 1")),
    }
}

pub(super) fn render(x: &Relaxed) -> Value {
    let accepted = x
        .accepted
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
                ("texts", Value::Array(a.texts.iter().map(render_text).collect())),
                ("file", json_bytes(&a.file)),
                ("name", Value::Str(a.name.clone())),
            ])
        })
        .collect();
    let rows = x
        .rows
        .iter()
        .map(|r| {
            object(vec![
                ("key", json_digest(&r.key)),
                ("kind", json_enum(r.kind)),
                ("file", json_bytes(&r.file)),
                ("name", Value::Str(r.name.clone())),
                ("pre", json_opt(r.pre.as_ref(), render_sites)),
                ("post", json_opt(r.post.as_ref(), render_sites)),
            ])
        })
        .collect();
    object(vec![("accepted", Value::Array(accepted)), ("rows", Value::Array(rows))])
}

fn render_text((before, after): &(Digest, Digest)) -> Value {
    object(vec![("before", json_digest(before)), ("after", json_digest(after))])
}

fn render_sites(s: &RowSites) -> Value {
    let holder = |h: &RowHolder| {
        object(vec![
            ("units", Value::Array(h.units.iter().map(json_digest).collect())),
            ("file", json_bytes(&h.file)),
            ("line", json_uv(h.line)),
            ("compiled", Value::Bool(h.compiled)),
            ("symbol", Value::Str(h.symbol.clone())),
        ])
    };
    object(vec![
        ("further", Value::Bool(s.further)),
        ("unknown", Value::Str(s.unknown.clone())),
        ("holders", Value::Array(s.holders.iter().map(holder).collect())),
    ])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Relaxed> {
    let [accepted, rows] = read_record(v, at, ["accepted", "rows"])?;
    Ok(Relaxed {
        accepted: read_accepted(accepted, &at.key("accepted"))?,
        rows: read_list(rows, &at.key("rows"), |v, at| {
            let [key, kind, file, name, pre, post] =
                read_record(v, at, ["key", "kind", "file", "name", "pre", "post"])?;
            Ok(DifferingRow {
                key: read_digest(key, &at.key("key"))?,
                kind: read_enum(kind, &at.key("kind"))?,
                file: read_bytes(file, &at.key("file"))?,
                name: read_str(name, &at.key("name"))?.to_owned(),
                pre: read_opt(pre, &at.key("pre"), read_sites)?,
                post: read_opt(post, &at.key("post"), read_sites)?,
            })
        })?,
    })
}

fn read_sites(v: &Value, at: &At<'_>) -> JResult<RowSites> {
    let [further, unknown, holders] = read_record(v, at, ["further", "unknown", "holders"])?;
    Ok(RowSites {
        further: read_bool(further, &at.key("further"))?,
        unknown: read_str(unknown, &at.key("unknown"))?.to_owned(),
        holders: read_list(holders, &at.key("holders"), |v, at| {
            let [units, file, line, compiled, symbol] =
                read_record(v, at, ["units", "file", "line", "compiled", "symbol"])?;
            Ok(RowHolder {
                units: read_list(units, &at.key("units"), read_digest)?,
                file: read_bytes(file, &at.key("file"))?,
                line: read_uv(line, &at.key("line"))?,
                compiled: read_bool(compiled, &at.key("compiled"))?,
                symbol: read_str(symbol, &at.key("symbol"))?.to_owned(),
            })
        })?,
    })
}

fn read_accepted(v: &Value, at: &At<'_>) -> JResult<Vec<Accepted>> {
    read_list(v, at, |v, at| {
        let [class, key, relaxed, pattern, changed, strings, texts, file, name] = read_record(
            v,
            at,
            ["class", "key", "relaxed", "pattern", "changed", "strings", "texts", "file", "name"],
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
        Ok(Accepted {
            class: read_enum(class, &at.key("class"))?,
            key: read_digest(key, &at.key("key"))?,
            relaxed: read_digest(relaxed, &at.key("relaxed"))?,
            pattern: read_digest(pattern, &at.key("pattern"))?,
            changed,
            strings: read_uv(strings, &at.key("strings"))?,
            texts,
            file: read_bytes(file, &at.key("file"))?,
            name: read_str(name, &at.key("name"))?.to_owned(),
        })
    })
}
