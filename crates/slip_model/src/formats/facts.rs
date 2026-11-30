//! The `facts` section, id 40 of a map shard (`spec/migrate.md` §3,
//! `spec/model.md` §8; work package WP-175).

use crate::json::Value;
use crate::migrate::{Facts, MigrateRule};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::common::{
    JResult, Result, dec_list, json_bytes, json_digest, malformed, object, read_bool, read_bytes,
    read_digest, read_list, read_record,
};
use super::{At, JsonFormError};

/// Section id 40 (`spec/model.md` §8; leaves 35..=39 untouched for in-flight WPs).
pub(super) const ID: u64 = 40;

#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    From,
    FromItem(usize),
    To,
    ToItem(usize),
    Rule,
    Blob(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.facts";
        match self {
            Loc::Section => S.to_owned(),
            Loc::From => format!("{S}.rule.from"),
            Loc::FromItem(i) => format!("{S}.rule.from[{i}]"),
            Loc::To => format!("{S}.rule.to"),
            Loc::ToItem(i) => format!("{S}.rule.to[{i}]"),
            Loc::Rule => format!("{S}.rule"),
            Loc::Blob(i) => format!("{S}.blobs[{i}]"),
        }
    }
}

pub(super) struct Offsets {
    section: usize,
    rule: usize,
    from: usize,
    from_items: Vec<usize>,
    to: usize,
    to_items: Vec<usize>,
    blobs: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Rule => self.rule,
            Loc::From => self.from,
            Loc::FromItem(i) => self.from_items[i],
            Loc::To => self.to,
            Loc::ToItem(i) => self.to_items[i],
            Loc::Blob(i) => self.blobs[i],
        }
    }
}

pub(super) fn violation(f: &Facts, phase: Phase, status: Status) -> Option<(Loc, &'static str)> {
    if phase != Phase::Map {
        return Some((Loc::Section, "a facts section in a shard whose phase is not map"));
    }
    if !matches!(status, Status::Ok | Status::Diagnosed) {
        return Some((
            Loc::Section,
            "a facts section in a shard whose status is neither ok nor diagnosed",
        ));
    }
    if let Some((loc, what)) = rule_violation(&f.rule) {
        return Some((loc, what));
    }
    if let Some(i) = (1..f.blobs.len()).find(|&i| f.blobs[i - 1] >= f.blobs[i]) {
        return Some((Loc::Blob(i), "facts blobs are not strictly ascending"));
    }
    None
}

pub(super) fn rule_violation(rule: &MigrateRule) -> Option<(Loc, &'static str)> {
    if rule.from.is_empty() {
        return Some((Loc::From, "migrate rule `from` is empty"));
    }
    if let Some(i) = rule.from.iter().position(|c| !crate::transform::is_plain(c)) {
        return Some((Loc::FromItem(i), "migrate rule `from` component is not a plain identifier"));
    }
    if rule.to.is_empty() {
        return Some((Loc::To, "migrate rule `to` is empty"));
    }
    if let Some(i) = rule.to.iter().position(|c| !crate::transform::is_plain(c)) {
        return Some((Loc::ToItem(i), "migrate rule `to` component is not a plain identifier"));
    }
    if rule.from == rule.to {
        return Some((Loc::Rule, "migrate rule `from` and `to` are equal"));
    }
    None
}

pub(super) fn encode(e: &mut Encoder, f: &Facts) {
    f.rule.encode(e);
    e.u8(u8::from(f.pp_complete)).count(f.blobs.len());
    for b in &f.blobs {
        e.digest(b);
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Facts, Offsets)> {
    let section = d.offset();
    let rule = d.offset();
    let from_at = d.offset();
    let mut from_items = Vec::new();
    let from = dec_list(d, Some(&mut from_items), |d| Ok(d.bytes()?.to_vec()))?;
    let to_at = d.offset();
    let mut to_items = Vec::new();
    let to = dec_list(d, Some(&mut to_items), |d| Ok(d.bytes()?.to_vec()))?;
    let pp_at = d.offset();
    let pp_complete = match d.u8()? {
        0 => false,
        1 => true,
        _ => return Err(malformed(pp_at, "pp_complete byte is not 0 or 1")),
    };
    let mut blobs_at = Vec::new();
    let blobs = dec_list(d, Some(&mut blobs_at), Decoder::digest)?;
    Ok((
        Facts { rule: MigrateRule { from, to }, pp_complete, blobs },
        Offsets { section, rule, from: from_at, from_items, to: to_at, to_items, blobs: blobs_at },
    ))
}

pub(super) fn render_rule(r: &MigrateRule) -> Value {
    object(vec![
        ("from", Value::Array(r.from.iter().map(|c| json_bytes(c)).collect())),
        ("to", Value::Array(r.to.iter().map(|c| json_bytes(c)).collect())),
    ])
}

pub(super) fn read_rule(v: &Value, at: &At<'_>) -> JResult<MigrateRule> {
    let [from, to] = read_record(v, at, ["from", "to"])?;
    Ok(MigrateRule {
        from: read_list(from, &at.key("from"), read_bytes)?,
        to: read_list(to, &at.key("to"), read_bytes)?,
    })
}

pub(super) fn render(f: &Facts) -> Value {
    object(vec![
        ("rule", render_rule(&f.rule)),
        ("pp_complete", Value::Bool(f.pp_complete)),
        ("blobs", Value::Array(f.blobs.iter().map(json_digest).collect())),
    ])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> std::result::Result<Facts, JsonFormError> {
    let [rule, pp_complete, blobs] = read_record(v, at, ["rule", "pp_complete", "blobs"])?;
    Ok(Facts {
        rule: read_rule(rule, &at.key("rule"))?,
        pp_complete: read_bool(pp_complete, &at.key("pp_complete"))?,
        blobs: read_list(blobs, &at.key("blobs"), read_digest)?,
    })
}
