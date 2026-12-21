//! Section 49 (`by_outcome`) of a verify shard (`spec/model.md` §8;
//! `spec/verify.md` §4 step 5, §7.1; work package WP-342).
//!
//! ```text
//! ByOutcome := keys:           uv               the waived keys, the verdict's total; not 0
//!              waived:         list<Waived>     not empty, strictly ascending by (cause, kind)
//!              templates:      list<Template>   0 to 16, by keys descending then name; names unique
//!              templates_more: uv               0 unless templates has 16
//!              nominations: list<Pair>         absent when empty
//! Pair      := removed: digest, added: digest, sites: list<DirectiveSite>
//! If any pair is witnessed, append witnesses: uv and widened: list<digest> for each site in order.
//! DirectiveSite := file: bytes, line: uv, column: uv
//! Waived    := cause: str, kind: str, keys: uv  each string 1 to 4096 bytes; keys 1 to `keys`
//! Template  := name: str, keys: uv              name at most 4096 bytes; keys 1 to `keys`
//! ```
//!
//! A critical section (id below 64): a reader that predates it refuses the
//! shard, so no older reader can count the observer without its tier.

use crate::json::Value;
use crate::verdict::{
    ByOutcome, ClearedNomination, DirectiveSite, Verdict, VerdictKind, Waived, WaivedTemplate,
};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::common::{
    JResult, Result, dec_list, json_bytes, json_digest, json_uv, malformed, object, read_bytes,
    read_digest, read_list, read_record, read_str, read_uv,
};
use super::{At, MESSAGE_MAX};

/// The section id (`spec/model.md` §8).
pub(super) const ID: u64 = 49;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Keys,
    Waived(usize),
    Template(usize),
    More,
    Nomination(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.by_outcome";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Keys => format!("{S}.keys"),
            Loc::Waived(i) => format!("{S}.waived[{i}]"),
            Loc::Template(i) => format!("{S}.templates[{i}]"),
            Loc::Nomination(i) => format!("{S}.nominations[{i}]"),
            Loc::More => format!("{S}.templates_more"),
        }
    }
}

/// The first violation, in order: phase `verify`; status `ok`; a verdict
/// `mismatch` whose `total` is `keys`; `keys` not 0; `waived` not empty,
/// each string 1 to 4096 bytes, `keys` 1 to the section's, strictly
/// ascending by `(cause, kind)`; `templates` 0 to 16 (empty only when
/// all keys are cleared nominations), each name at most
/// 4096 bytes, `keys` 1 to the section's, ordered by keys descending then
/// name strictly ascending; `templates_more` 0 unless `templates` is full.
pub(super) fn violation(
    b: &ByOutcome,
    phase: Phase,
    status: Status,
    verdict: Option<&Verdict>,
) -> Option<(Loc, &'static str)> {
    if phase != Phase::Verify {
        return Some((Loc::Section, "a by_outcome section in a shard whose phase is not verify"));
    }
    if status != Status::Ok {
        return Some((Loc::Section, "a by_outcome section in a shard whose status is not ok"));
    }
    match verdict {
        Some(v) if v.kind == VerdictKind::Mismatch => {
            if v.total != b.keys {
                return Some((Loc::Keys, "keys is not the verdict's total"));
            }
        }
        _ => return Some((Loc::Section, "a by_outcome section without a mismatch verdict")),
    }
    if b.keys == 0 {
        return Some((Loc::Keys, "no waived key"));
    }
    if b.waived.is_empty() {
        return Some((Loc::Section, "a by_outcome section with no waived cause"));
    }
    for (i, w) in b.waived.iter().enumerate() {
        if w.cause.is_empty() || w.kind.is_empty() {
            return Some((Loc::Waived(i), "an empty cause or kind"));
        }
        if w.cause.len() > MESSAGE_MAX || w.kind.len() > MESSAGE_MAX {
            return Some((Loc::Waived(i), "longer than 4096 bytes"));
        }
        if w.keys == 0 || w.keys > b.keys {
            return Some((Loc::Waived(i), "keys is 0 or more than the section's"));
        }
        if i > 0 && (&b.waived[i - 1].cause, &b.waived[i - 1].kind) >= (&w.cause, &w.kind) {
            return Some((Loc::Waived(i), "waived is not strictly ascending by (cause, kind)"));
        }
    }
    let direct = 2 * b.nominations.len() as u64;
    if let Some(failure) = nomination_violation(b, direct) {
        return Some(failure);
    }
    if (direct < b.keys && b.templates.is_empty()) || b.templates.len() > ByOutcome::TEMPLATES_MAX {
        return Some((Loc::Section, "templates is empty or has more than 16 entries"));
    }
    for (i, t) in b.templates.iter().enumerate() {
        if t.name.len() > MESSAGE_MAX {
            return Some((Loc::Template(i), "longer than 4096 bytes"));
        }
        if t.keys == 0 || t.keys > b.keys {
            return Some((Loc::Template(i), "keys is 0 or more than the section's"));
        }
        if i > 0 {
            let p = &b.templates[i - 1];
            if (std::cmp::Reverse(p.keys), &p.name) >= (std::cmp::Reverse(t.keys), &t.name) {
                return Some((
                    Loc::Template(i),
                    "templates are not ordered by keys descending, then name strictly ascending",
                ));
            }
        }
    }
    let mut names: Vec<(&str, usize)> =
        b.templates.iter().enumerate().map(|(i, t)| (t.name.as_str(), i)).collect();
    names.sort_unstable();
    if let Some(w) = names.windows(2).find(|w| w[0].0 == w[1].0) {
        return Some((Loc::Template(w[0].1.max(w[1].1)), "a template is listed twice"));
    }
    if b.templates_more != 0 && b.templates.len() < ByOutcome::TEMPLATES_MAX {
        return Some((Loc::More, "templates_more is not 0 and templates is not full"));
    }
    None
}

fn nomination_violation(b: &ByOutcome, direct: u64) -> Option<(Loc, &'static str)> {
    let mut seen = std::collections::BTreeSet::new();
    for (i, n) in b.nominations.iter().enumerate() {
        if (i > 0 && b.nominations[i - 1].removed >= n.removed)
            || !seen.insert(n.removed)
            || !seen.insert(n.added)
        {
            return Some((Loc::Nomination(i), "nomination keys repeated or out of order"));
        }
        if n.sites.is_empty()
            || !n.sites.is_sorted()
            || n.sites.iter().any(|s| {
                s.file.is_empty()
                    || s.line == 0
                    || s.column == 0
                    || s.widened.len() as u64 > s.witnesses
            })
        {
            return Some((Loc::Nomination(i), "missing, invalid or unordered directive sites"));
        }
    }
    let witnessed = 2 * b.nominations.iter().filter(|n| n.witnessed_same()).count() as u64;
    let mut causes = 0;
    for (cause, expected) in
        [("nomination/clear", direct - witnessed), ("nomination/witnessed_same", witnessed)]
    {
        let actual = b
            .waived
            .iter()
            .find(|w| w.cause == cause && w.kind == "using_directive")
            .map_or(0, |w| w.keys);
        if direct > b.keys || actual != expected {
            return Some((Loc::Section, "nomination pairs disagree with waived keys"));
        }
        causes += usize::from(actual != 0);
    }
    if direct == b.keys && (!b.templates.is_empty() || b.waived.len() != causes) {
        return Some((Loc::Section, "other waivers beside a nomination-only census"));
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, b: &ByOutcome) {
    e.uv(b.keys);
    e.count(b.waived.len());
    for w in &b.waived {
        e.str(&w.cause);
        e.str(&w.kind);
        e.uv(w.keys);
    }
    e.count(b.templates.len());
    for t in &b.templates {
        e.str(&t.name);
        e.uv(t.keys);
    }
    e.uv(b.templates_more);
    if !b.nominations.is_empty() {
        e.count(b.nominations.len());
        for n in &b.nominations {
            e.digest(&n.removed).digest(&n.added).count(n.sites.len());
            for s in &n.sites {
                e.bytes(&s.file).uv(s.line).uv(s.column);
            }
        }
        if b.nominations.iter().any(ClearedNomination::witnessed_same) {
            for site in b.nominations.iter().flat_map(|n| &n.sites) {
                e.uv(site.witnesses).count(site.widened.len());
                for key in &site.widened {
                    e.digest(key);
                }
            }
        }
    }
}

/// File offsets of what an invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    waived: Vec<usize>,
    templates: Vec<usize>,
    more: usize,
    nominations: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section | Loc::Keys => self.section,
            Loc::Waived(i) => self.waived[i],
            Loc::Template(i) => self.templates[i],
            Loc::More => self.more,
            Loc::Nomination(i) => self.nominations[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(ByOutcome, Offsets)> {
    let mut o = Offsets { section: d.offset(), ..Offsets::default() };
    let keys = d.uv()?;
    let waived = dec_list(d, Some(&mut o.waived), |d| {
        Ok(Waived { cause: d.str()?.to_owned(), kind: d.str()?.to_owned(), keys: d.uv()? })
    })?;
    let templates = dec_list(d, Some(&mut o.templates), |d| {
        Ok(WaivedTemplate { name: d.str()?.to_owned(), keys: d.uv()? })
    })?;
    o.more = d.offset();
    let templates_more = d.uv()?;
    let mut nominations = Vec::new();
    if d.remaining() != 0 {
        let at = d.offset();
        nominations = dec_list(d, Some(&mut o.nominations), |d| {
            Ok(ClearedNomination {
                removed: d.digest()?,
                added: d.digest()?,
                sites: dec_list(d, None, |d| {
                    Ok(DirectiveSite {
                        witnesses: 0,
                        widened: Vec::new(),
                        file: d.bytes()?.to_vec(),
                        line: d.uv()?,
                        column: d.uv()?,
                    })
                })?,
            })
        })?;
        if nominations.is_empty() {
            return Err(malformed(at, "empty nominations must be omitted"));
        }
    }
    if d.remaining() != 0 {
        let at = d.offset();
        for site in nominations.iter_mut().flat_map(|n| &mut n.sites) {
            site.witnesses = d.uv()?;
            site.widened = dec_list(d, None, Decoder::digest)?;
        }
        if !nominations.iter().any(ClearedNomination::witnessed_same) {
            return Err(malformed(at, "empty witness evidence must be omitted"));
        }
    }
    Ok((ByOutcome { keys, waived, templates, templates_more, nominations }, o))
}

// ---------------------------------------------------------------------------
// JSON

pub(super) fn render(b: &ByOutcome) -> Value {
    let waived = b
        .waived
        .iter()
        .map(|w| {
            object(vec![
                ("cause", Value::Str(w.cause.clone())),
                ("kind", Value::Str(w.kind.clone())),
                ("keys", json_uv(w.keys)),
            ])
        })
        .collect();
    let templates = b
        .templates
        .iter()
        .map(|t| object(vec![("name", Value::Str(t.name.clone())), ("keys", json_uv(t.keys))]))
        .collect();
    let mut fields = vec![
        ("keys", json_uv(b.keys)),
        ("waived", Value::Array(waived)),
        ("templates", Value::Array(templates)),
        ("templates_more", json_uv(b.templates_more)),
    ];
    if !b.nominations.is_empty() {
        fields.push((
            "nominations",
            Value::Array(
                b.nominations
                    .iter()
                    .map(|n| {
                        object(vec![
                            ("removed", json_digest(&n.removed)),
                            ("added", json_digest(&n.added)),
                            (
                                "sites",
                                Value::Array(
                                    n.sites
                                        .iter()
                                        .map(|s| {
                                            let mut fields = vec![
                                                ("file", json_bytes(&s.file)),
                                                ("line", json_uv(s.line)),
                                                ("column", json_uv(s.column)),
                                            ];
                                            if s.witnesses > 0 {
                                                fields.push(("witnesses", json_uv(s.witnesses)));
                                                fields.push((
                                                    "widened",
                                                    Value::Array(
                                                        s.widened.iter().map(json_digest).collect(),
                                                    ),
                                                ));
                                            }
                                            object(fields)
                                        })
                                        .collect(),
                                ),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ));
    }
    object(fields)
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<ByOutcome> {
    let mut nominations = Vec::new();
    let [keys, waived, templates, more] = if v.get("nominations").is_some() {
        let [keys, waived, templates, more, ns] =
            read_record(v, at, ["keys", "waived", "templates", "templates_more", "nominations"])?;
        nominations = read_list(ns, &at.key("nominations"), |v, at| {
            let [removed, added, sites] = read_record(v, at, ["removed", "added", "sites"])?;
            Ok(ClearedNomination {
                removed: read_digest(removed, &at.key("removed"))?,
                added: read_digest(added, &at.key("added"))?,
                sites: read_list(sites, &at.key("sites"), |v, at| {
                    let (file, line, column, witnesses, widened) = if v.get("witnesses").is_some() {
                        let [file, line, column, count, keys] =
                            read_record(v, at, ["file", "line", "column", "witnesses", "widened"])?;
                        let count = read_uv(count, &at.key("witnesses"))?;
                        if count == 0 {
                            return Err(at
                                .key("witnesses")
                                .error("zero witnesses must be omitted"));
                        }
                        (
                            file,
                            line,
                            column,
                            count,
                            read_list(keys, &at.key("widened"), read_digest)?,
                        )
                    } else {
                        let [file, line, column] = read_record(v, at, ["file", "line", "column"])?;
                        (file, line, column, 0, Vec::new())
                    };
                    Ok(DirectiveSite {
                        witnesses,
                        widened,
                        file: read_bytes(file, &at.key("file"))?,
                        line: read_uv(line, &at.key("line"))?,
                        column: read_uv(column, &at.key("column"))?,
                    })
                })?,
            })
        })?;
        if nominations.is_empty() {
            return Err(at.key("nominations").error("empty nominations must be omitted"));
        }
        [keys, waived, templates, more]
    } else {
        read_record(v, at, ["keys", "waived", "templates", "templates_more"])?
    };
    Ok(ByOutcome {
        keys: read_uv(keys, &at.key("keys"))?,
        waived: read_list(waived, &at.key("waived"), |v, at| {
            let [cause, kind, keys] = read_record(v, at, ["cause", "kind", "keys"])?;
            Ok(Waived {
                cause: read_str(cause, &at.key("cause"))?.to_owned(),
                kind: read_str(kind, &at.key("kind"))?.to_owned(),
                keys: read_uv(keys, &at.key("keys"))?,
            })
        })?,
        templates: read_list(templates, &at.key("templates"), |v, at| {
            let [name, keys] = read_record(v, at, ["name", "keys"])?;
            Ok(WaivedTemplate {
                name: read_str(name, &at.key("name"))?.to_owned(),
                keys: read_uv(keys, &at.key("keys"))?,
            })
        })?,
        templates_more: read_uv(more, &at.key("templates_more"))?,
        nominations,
    })
}
