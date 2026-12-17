//! Section 49 (`by_outcome`) of a verify shard (`spec/model.md` §8;
//! `spec/verify.md` §4 step 5, §7.1; work package WP-342).
//!
//! ```text
//! ByOutcome := keys:           uv               the waived keys, the verdict's total; not 0
//!              waived:         list<Waived>     not empty, strictly ascending by (cause, kind)
//!              templates:      list<Template>   1 to 16, by keys descending then name; names unique
//!              templates_more: uv               0 unless templates has 16
//! Waived    := cause: str, kind: str, keys: uv  each string 1 to 4096 bytes; keys 1 to `keys`
//! Template  := name: str, keys: uv              name at most 4096 bytes; keys 1 to `keys`
//! ```
//!
//! A critical section (id below 64): a reader that predates it refuses the
//! shard, so no older reader can count the observer without its tier.

use crate::json::Value;
use crate::verdict::{ByOutcome, Verdict, VerdictKind, Waived, WaivedTemplate};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::common::{
    JResult, Result, dec_list, json_uv, object, read_list, read_record, read_str, read_uv,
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
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.by_outcome";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Keys => format!("{S}.keys"),
            Loc::Waived(i) => format!("{S}.waived[{i}]"),
            Loc::Template(i) => format!("{S}.templates[{i}]"),
            Loc::More => format!("{S}.templates_more"),
        }
    }
}

/// The first violation, in order: phase `verify`; status `ok`; a verdict
/// `mismatch` whose `total` is `keys`; `keys` not 0; `waived` not empty,
/// each string 1 to 4096 bytes, `keys` 1 to the section's, strictly
/// ascending by `(cause, kind)`; `templates` 1 to 16, each name at most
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
    // Only a nomination has no template (WP-250).
    let nominations_only = b.waived.iter().all(|w| w.cause == ByOutcome::NOMINATION);
    if (b.templates.is_empty() && !nominations_only) || b.templates.len() > ByOutcome::TEMPLATES_MAX
    {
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
}

/// File offsets of what an invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    waived: Vec<usize>,
    templates: Vec<usize>,
    more: usize,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section | Loc::Keys => self.section,
            Loc::Waived(i) => self.waived[i],
            Loc::Template(i) => self.templates[i],
            Loc::More => self.more,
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
    Ok((ByOutcome { keys, waived, templates, templates_more }, o))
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
    object(vec![
        ("keys", json_uv(b.keys)),
        ("waived", Value::Array(waived)),
        ("templates", Value::Array(templates)),
        ("templates_more", json_uv(b.templates_more)),
    ])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<ByOutcome> {
    let [keys, waived, templates, more] =
        read_record(v, at, ["keys", "waived", "templates", "templates_more"])?;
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
    })
}
