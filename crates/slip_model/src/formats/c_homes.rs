//! The `c_homes` section, id 53 of a map shard (`spec/model.md` §8; work
//! package WP-622).
//!
//! ```text
//! CEntity := key:   digest
//!            homes: list<CHome>       not empty, not the global namespace alone
//! CHome   := namespace: opt<digest>   absent: the global namespace
//!            defines:   bool
//! ```
//!
//! The section is a list of `CEntity`, strictly ascending by `key` and not
//! empty.

use crate::c_homes::{CEntity, CHome};
use crate::json::Value;
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::At;
use super::common::{
    JResult, Result, dec_list, dec_opt, json_digest, json_opt, object, read_bool, read_digest,
    read_list, read_opt, read_record,
};

/// The section id (`spec/model.md` §8; critical).
pub(super) const ID: u64 = 53;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Entity(usize),
    Homes(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.c_homes";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Entity(i) => format!("{S}[{i}]"),
            Loc::Homes(i) => format!("{S}[{i}].homes"),
        }
    }
}

/// The first violation, in order: phase `map`; status `ok`; not empty;
/// strictly ascending by `key`; each entity with a home that is not the
/// global namespace.
pub(super) fn violation(
    c: &[CEntity],
    phase: Phase,
    status: Status,
) -> Option<(Loc, &'static str)> {
    if phase != Phase::Map {
        return Some((Loc::Section, "a c_homes section in a shard whose phase is not map"));
    }
    if status != Status::Ok {
        return Some((Loc::Section, "a c_homes section in a shard whose status is not ok"));
    }
    if c.is_empty() {
        return Some((Loc::Section, "an empty c_homes"));
    }
    for (i, e) in c.iter().enumerate() {
        if i > 0 && c[i - 1].key >= e.key {
            return Some((Loc::Entity(i), "entities are not strictly ascending by key"));
        }
        if e.homes.iter().all(|h| h.namespace.is_none()) {
            return Some((Loc::Homes(i), "no home is a namespace"));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, c: &Vec<CEntity>) {
    e.count(c.len());
    for entity in c {
        e.digest(&entity.key).count(entity.homes.len());
        for h in &entity.homes {
            match &h.namespace {
                None => e.u8(0),
                Some(ns) => e.u8(1).digest(ns),
            };
            e.bool(h.defines);
        }
    }
}

/// File offsets of what an invariant can name.
#[derive(Debug)]
pub(super) struct Offsets {
    section: usize,
    entities: Vec<usize>,
    homes: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Entity(i) => self.entities[i],
            Loc::Homes(i) => self.homes[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Vec<CEntity>, Offsets)> {
    let section = d.offset();
    let (mut entities, mut homes_at) = (Vec::new(), Vec::new());
    let c = dec_list(d, Some(&mut entities), |d| {
        let key = d.digest()?;
        homes_at.push(d.offset());
        let homes = dec_list(d, None, |d| {
            let namespace = dec_opt(d, Decoder::digest)?;
            Ok(CHome { namespace, defines: d.bool()? })
        })?;
        Ok(CEntity { key, homes })
    })?;
    Ok((c, Offsets { section, entities, homes: homes_at }))
}

// ---------------------------------------------------------------------------
// JSON

pub(super) fn render(c: &[CEntity]) -> Value {
    let home = |h: &CHome| {
        object(vec![
            ("namespace", json_opt(h.namespace.as_ref(), json_digest)),
            ("defines", Value::Bool(h.defines)),
        ])
    };
    let entity = |e: &CEntity| {
        object(vec![
            ("key", json_digest(&e.key)),
            ("homes", Value::Array(e.homes.iter().map(home).collect())),
        ])
    };
    Value::Array(c.iter().map(entity).collect())
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Vec<CEntity>> {
    read_list(v, at, |v, at| {
        let [key, homes] = read_record(v, at, ["key", "homes"])?;
        Ok(CEntity {
            key: read_digest(key, &at.key("key"))?,
            homes: read_list(homes, &at.key("homes"), |v, at| {
                let [namespace, defines] = read_record(v, at, ["namespace", "defines"])?;
                Ok(CHome {
                    namespace: read_opt(namespace, &at.key("namespace"), read_digest)?,
                    defines: read_bool(defines, &at.key("defines"))?,
                })
            })?,
        })
    })
}
