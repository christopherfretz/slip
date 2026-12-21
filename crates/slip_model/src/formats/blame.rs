//! Section 67 (`blame`, ignorable) of a verify shard (`spec/model.md` §8;
//! `spec/verify.md` §4 step 5 "Blame", §7.1; WP-287).
//!
//! ```text
//! Blame   := names:   list<str>     strictly ascending, each 1 to 4096 bytes, each named by
//!                                   some entry of `fields` or `reasons`
//!            fields:  list<Named>   strictly ascending by `finding`; each a determinate
//!                                   finding of the verdict with a key
//!            reasons: list<Named>   strictly ascending by `finding`; each a `derived_changed`
//!                                   finding of the verdict with a key
//!            classes: list<Class>   strictly ascending by `class`; not empty
//! Named   := finding: uv, name: uv  an index of the verdict's findings; an index of `names`
//! Class   := class: str, keys: uv   1 to 4096 bytes; keys not 0
//! ```
//!
//! Present only beside a `mismatch` verdict. Informational: no verdict and
//! no state reads it, so the id is ignorable (`>= FIRST_IGNORABLE`) and an
//! older reader skips it.

use crate::json::Value;
use crate::verdict::{
    AttemptBlame, Blame, BlameClass, FindingKind, FindingName, Verdict, VerdictKind,
};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Shard, Status};

use super::common::{
    JResult, Result, dec_list, dec_opt, json_digest, json_opt, json_uv, object, read_bool,
    read_digest, read_list, read_opt, read_record, read_str, read_uv,
};
use super::{At, MESSAGE_MAX};

/// The ignorable section id (`spec/model.md` §8; `>= FIRST_IGNORABLE`).
pub(super) const ID: u64 = 67;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Name(usize),
    Field(usize),
    Reason(usize),
    Class(usize),
    Attempt(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.blame";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Name(i) => format!("{S}.names[{i}]"),
            Loc::Field(i) => format!("{S}.fields[{i}]"),
            Loc::Reason(i) => format!("{S}.reasons[{i}]"),
            Loc::Attempt(i) => format!("sections.attempt_blame[{i}]"),
            Loc::Class(i) => format!("{S}.classes[{i}]"),
        }
    }
}

/// With no findings a shard may carry only section 70.
pub(super) fn has_finding_data(b: &Blame) -> bool {
    !b.names.is_empty() || !b.fields.is_empty() || !b.reasons.is_empty() || !b.classes.is_empty()
}

/// The first violation, in order: phase `verify`; status `ok`; a
/// `mismatch` verdict; `classes` not empty; `names` strictly ascending,
/// each 1 to 4096 bytes; `fields` strictly ascending, each a determinate
/// finding of the verdict with a key and an index of `names`; `reasons`
/// the same, each a `derived_changed` finding; every name named;
/// `classes` strictly ascending, each 1 to 4096 bytes, `keys` not 0.
pub(super) fn violation(s: &Shard) -> Option<(Loc, &'static str)> {
    let b = s.blame.as_ref()?;
    if s.phase != Phase::Verify {
        return Some((Loc::Section, "a blame section in a shard whose phase is not verify"));
    }
    if s.outcome.status != Status::Ok {
        return Some((Loc::Section, "a blame section in a shard whose status is not ok"));
    }
    for (i, a) in b.attempts.iter().enumerate() {
        if a.place_refused && a.unplaced.is_none() {
            return Some((Loc::Attempt(i), "a place refusal without Kiln's reason"));
        }
        if a.kind.is_empty() || a.unplaced.as_ref().is_some_and(String::is_empty) {
            return Some((Loc::Attempt(i), "empty substitution kind or unplaced reason"));
        }
    }
    if !b.attempts.is_empty() && !has_finding_data(b) {
        return None;
    }
    let Some(v) = s.verdict.as_ref().filter(|v| v.kind == VerdictKind::Mismatch) else {
        return Some((Loc::Section, "a blame section without a mismatch verdict"));
    };
    if b.classes.is_empty() {
        return Some((Loc::Section, "a blame section without classes"));
    }
    for (i, n) in b.names.iter().enumerate() {
        if n.is_empty() || n.len() > MESSAGE_MAX {
            return Some((Loc::Name(i), "empty or longer than 4096 bytes"));
        }
        if i > 0 && b.names[i - 1] >= *n {
            return Some((Loc::Name(i), "names are not strictly ascending"));
        }
    }
    let determinate = |k: FindingKind| {
        !matches!(k, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate)
    };
    if let Some((i, what)) = named_violation(&b.fields, b.names.len(), v, determinate) {
        return Some((Loc::Field(i), what));
    }
    let attempt = |k: FindingKind| k == FindingKind::DerivedChanged;
    if let Some((i, what)) = named_violation(&b.reasons, b.names.len(), v, attempt) {
        return Some((Loc::Reason(i), what));
    }
    let mut named = vec![false; b.names.len()];
    for f in b.fields.iter().chain(&b.reasons) {
        if let Some(n) = usize::try_from(f.name).ok().and_then(|at| named.get_mut(at)) {
            *n = true;
        }
    }
    if let Some(i) = named.iter().position(|n| !n) {
        return Some((Loc::Name(i), "a name no entry names"));
    }
    for (i, c) in b.classes.iter().enumerate() {
        if c.class.is_empty() || c.class.len() > MESSAGE_MAX {
            return Some((Loc::Class(i), "empty or longer than 4096 bytes"));
        }
        if c.keys == 0 {
            return Some((Loc::Class(i), "keys is 0"));
        }
        if i > 0 && b.classes[i - 1].class >= c.class {
            return Some((Loc::Class(i), "classes are not strictly ascending"));
        }
    }
    None
}

/// The first entry of `list` that is not strictly ascending, not a finding
/// of the verdict with a key whose kind `kind` holds of, or not an index
/// of the `names` names.
fn named_violation(
    list: &[FindingName],
    names: usize,
    v: &Verdict,
    kind: impl Fn(FindingKind) -> bool,
) -> Option<(usize, &'static str)> {
    for (i, f) in list.iter().enumerate() {
        if i > 0 && list[i - 1].finding >= f.finding {
            return Some((i, "not strictly ascending by finding"));
        }
        let Some(listed) = usize::try_from(f.finding).ok().and_then(|at| v.findings.get(at)) else {
            return Some((i, "not a finding of the verdict"));
        };
        if !kind(listed.kind) || listed.key.is_none() {
            return Some((i, "a finding of another kind, or without a key"));
        }
        if usize::try_from(f.name).ok().is_none_or(|at| at >= names) {
            return Some((i, "name is not an index of names"));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, b: &Blame) {
    e.count(b.names.len());
    for n in &b.names {
        e.str(n);
    }
    for list in [&b.fields, &b.reasons] {
        e.count(list.len());
        for f in list {
            e.uv(f.finding).uv(f.name);
        }
    }
    e.count(b.classes.len());
    for c in &b.classes {
        e.str(&c.class).uv(c.keys);
    }
}

/// File offsets of what an invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    names: Vec<usize>,
    fields: Vec<usize>,
    reasons: Vec<usize>,
    classes: Vec<usize>,
    attempts: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Name(i) => self.names[i],
            Loc::Field(i) => self.fields[i],
            Loc::Reason(i) => self.reasons[i],
            Loc::Class(i) => self.classes[i],
            Loc::Attempt(i) => self.attempts[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Blame, Offsets)> {
    let mut o = Offsets { section: d.offset(), ..Offsets::default() };
    let names = dec_list(d, Some(&mut o.names), |d| Ok(d.str()?.to_owned()))?;
    let entry = |d: &mut Decoder<'_>| Ok(FindingName { finding: d.uv()?, name: d.uv()? });
    let fields = dec_list(d, Some(&mut o.fields), entry)?;
    let reasons = dec_list(d, Some(&mut o.reasons), entry)?;
    let classes = dec_list(d, Some(&mut o.classes), |d| {
        Ok(BlameClass { class: d.str()?.to_owned(), keys: d.uv()? })
    })?;
    Ok((Blame { names, fields, reasons, classes, attempts: Vec::new() }, o))
}

// ---------------------------------------------------------------------------
// JSON

pub(super) fn render(b: &Blame) -> Value {
    let names = b.names.iter().map(|n| Value::Str(n.clone())).collect();
    let entries = |list: &[FindingName]| {
        Value::Array(
            list.iter()
                .map(|f| object(vec![("finding", json_uv(f.finding)), ("name", json_uv(f.name))]))
                .collect(),
        )
    };
    let classes = b
        .classes
        .iter()
        .map(|c| object(vec![("class", Value::Str(c.class.clone())), ("keys", json_uv(c.keys))]))
        .collect();
    object(vec![
        ("names", Value::Array(names)),
        ("fields", entries(&b.fields)),
        ("reasons", entries(&b.reasons)),
        ("classes", Value::Array(classes)),
    ])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Blame> {
    let [names, fields, reasons, classes] =
        read_record(v, at, ["names", "fields", "reasons", "classes"])?;
    let entry = |v: &Value, at: &At<'_>| {
        let [finding, name] = read_record(v, at, ["finding", "name"])?;
        Ok(FindingName {
            finding: read_uv(finding, &at.key("finding"))?,
            name: read_uv(name, &at.key("name"))?,
        })
    };
    Ok(Blame {
        attempts: Vec::new(),
        names: read_list(names, &at.key("names"), |v, at| Ok(read_str(v, at)?.to_owned()))?,
        fields: read_list(fields, &at.key("fields"), entry)?,
        reasons: read_list(reasons, &at.key("reasons"), entry)?,
        classes: read_list(classes, &at.key("classes"), |v, at| {
            let [class, keys] = read_record(v, at, ["class", "keys"])?;
            Ok(BlameClass {
                class: read_str(class, &at.key("class"))?.to_owned(),
                keys: read_uv(keys, &at.key("keys"))?,
            })
        })?,
    })
}

// Section 70 carries whole-command records. Section 69 was indexed by
// listed finding and remains ignorable for stores that still contain it.
pub(super) fn encode_attempts(e: &mut Encoder, b: &Blame) {
    e.count(b.attempts.len());
    for a in &b.attempts {
        e.digest(&a.key).str(&a.kind).bool(a.pre).bool(a.place_refused);
        for value in [&a.unplaced, &a.failure, &a.diagnostic] {
            e.bool(value.is_some());
            if let Some(s) = value {
                e.str(s);
            }
        }
        e.count(a.places.len());
        for p in &a.places {
            e.str(p);
        }
    }
}

pub(super) fn decode_attempts(d: &mut Decoder<'_>, b: &mut Blame, o: &mut Offsets) -> Result<()> {
    if !has_finding_data(b) {
        o.section = d.offset();
    }
    let string = |d: &mut Decoder<'_>| Ok(d.str()?.to_owned());
    b.attempts = dec_list(d, Some(&mut o.attempts), |d| {
        Ok(AttemptBlame {
            key: d.digest()?,
            kind: string(d)?,
            pre: d.bool()?,
            place_refused: d.bool()?,
            unplaced: dec_opt(d, string)?,
            failure: dec_opt(d, string)?,
            diagnostic: dec_opt(d, string)?,
            places: dec_list(d, None, string)?,
        })
    })?;
    Ok(())
}

pub(super) fn render_attempts(b: &Blame) -> Value {
    let string = |s: &String| Value::Str(s.clone());
    Value::Array(
        b.attempts
            .iter()
            .map(|a| {
                object(vec![
                    ("key", json_digest(&a.key)),
                    ("kind", string(&a.kind)),
                    ("pre", Value::Bool(a.pre)),
                    ("place_refused", Value::Bool(a.place_refused)),
                    ("unplaced", json_opt(a.unplaced.as_ref(), string)),
                    ("failure", json_opt(a.failure.as_ref(), string)),
                    ("diagnostic", json_opt(a.diagnostic.as_ref(), string)),
                    ("places", Value::Array(a.places.iter().map(string).collect())),
                ])
            })
            .collect(),
    )
}

pub(super) fn read_attempts(v: &Value, at: &At<'_>) -> JResult<Vec<AttemptBlame>> {
    let string = |v: &Value, at: &At<'_>| Ok(read_str(v, at)?.to_owned());
    read_list(v, at, |v, at| {
        let [key, kind, pre, place_refused, unplaced, failure, diagnostic, places] = read_record(
            v,
            at,
            ["key", "kind", "pre", "place_refused", "unplaced", "failure", "diagnostic", "places"],
        )?;
        Ok(AttemptBlame {
            key: read_digest(key, &at.key("key"))?,
            kind: string(kind, &at.key("kind"))?,
            pre: read_bool(pre, &at.key("pre"))?,
            place_refused: read_bool(place_refused, &at.key("place_refused"))?,
            unplaced: read_opt(unplaced, &at.key("unplaced"), string)?,
            failure: read_opt(failure, &at.key("failure"), string)?,
            diagnostic: read_opt(diagnostic, &at.key("diagnostic"), string)?,
            places: read_list(places, &at.key("places"), string)?,
        })
    })
}
