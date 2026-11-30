//! The `consulted` section, id 41 of a map shard (`spec/migrate.md` §6,
//! `spec/model.md` §8; work package WP-175).

use crate::json::Value;
use crate::migrate::Consulted;
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::common::{Result, dec_list, json_digest, object, read_digest, read_list, read_record};
use super::{At, JsonFormError};

/// Section id 41 (`spec/model.md` §8).
pub(super) const ID: u64 = 41;

#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Key(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.consulted";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Key(i) => format!("{S}.keys[{i}]"),
        }
    }
}

pub(super) struct Offsets {
    section: usize,
    keys: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Key(i) => self.keys[i],
        }
    }
}

pub(super) fn violation(
    c: &Consulted,
    phase: Phase,
    status: Status,
) -> Option<(Loc, &'static str)> {
    if phase != Phase::Map {
        return Some((Loc::Section, "a consulted section in a shard whose phase is not map"));
    }
    if status != Status::Ok {
        return Some((Loc::Section, "a consulted section in a shard whose status is not ok"));
    }
    if let Some(i) = (1..c.keys.len()).find(|&i| c.keys[i - 1] >= c.keys[i]) {
        return Some((Loc::Key(i), "consulted keys are not strictly ascending"));
    }
    None
}

pub(super) fn encode(e: &mut Encoder, c: &Consulted) {
    e.digest(&c.basis).count(c.keys.len());
    for k in &c.keys {
        e.digest(k);
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Consulted, Offsets)> {
    let section = d.offset();
    let basis = d.digest()?;
    let mut keys_at = Vec::new();
    let keys = dec_list(d, Some(&mut keys_at), Decoder::digest)?;
    Ok((Consulted { basis, keys }, Offsets { section, keys: keys_at }))
}

pub(super) fn render(c: &Consulted) -> Value {
    object(vec![
        ("basis", json_digest(&c.basis)),
        ("keys", Value::Array(c.keys.iter().map(json_digest).collect())),
    ])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> std::result::Result<Consulted, JsonFormError> {
    let [basis, keys] = read_record(v, at, ["basis", "keys"])?;
    Ok(Consulted {
        basis: read_digest(basis, &at.key("basis"))?,
        keys: read_list(keys, &at.key("keys"), read_digest)?,
    })
}
