//! Section 70 (`sites`, ignorable) of a verify shard (`spec/model.md` §8;
//! WP-799): where the substitutions of the findings with two different
//! digests were made.
//!
//! ```text
//! Sites             := list<SubstitutionSites>
//! SubstitutionSites := key:        digest
//!                      holders:    optional<list<str>>   absent: not every place is known
//!                      further: bool
//! ```
//!
//! Informational: it never affects the verdict. A reader without it knows no
//! place.

use crate::json::Value;
use crate::relaxed::SubstitutionSites;
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Shard};

use super::At;
use super::common::{
    JResult, Result, dec_list, json_digest, object, read_bool, read_digest, read_list, read_record,
    read_str,
};

/// The ignorable section id (`spec/model.md` §8; `>= FIRST_IGNORABLE`).
pub(super) const ID: u64 = 70;

/// Whether the section is where it may not be.
pub(super) fn violation(s: &Shard) -> Option<&'static str> {
    (s.sites.is_some() && s.phase != Phase::Verify)
        .then_some("a sites section in a shard whose phase is not verify")
}

pub(super) fn encode(e: &mut Encoder, x: &Vec<SubstitutionSites>) {
    e.uv(x.len() as u64);
    for s in x {
        e.digest(&s.key).bool(s.holders.is_some());
        if let Some(holders) = &s.holders {
            e.uv(holders.len() as u64);
            for name in holders {
                e.str(name);
            }
        }
        e.bool(s.further);
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<Vec<SubstitutionSites>> {
    dec_list(d, None, |d| {
        let key = d.digest()?;
        let known = d.bool()?;
        let holders =
            known.then(|| dec_list(d, None, |d| Ok(d.str()?.to_owned()))).transpose()?;
        Ok(SubstitutionSites { key, holders, further: d.bool()? })
    })
}

pub(super) fn render(x: &[SubstitutionSites]) -> Value {
    let one = |s: &SubstitutionSites| {
        let names = |names: &Vec<String>| {
            Value::Array(names.iter().map(|n| Value::Str(n.clone())).collect())
        };
        object(vec![
            ("key", json_digest(&s.key)),
            ("holders", s.holders.as_ref().map_or(Value::Null, names)),
            ("further", Value::Bool(s.further)),
        ])
    };
    Value::Array(x.iter().map(one).collect())
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Vec<SubstitutionSites>> {
    read_list(v, at, |v, at| {
        let [key, holders, further] = read_record(v, at, ["key", "holders", "further"])?;
        let of = at.key("holders");
        let names = |v| read_list(v, &of, |v, at| Ok(read_str(v, at)?.to_owned()));
        Ok(SubstitutionSites {
            key: read_digest(key, &at.key("key"))?,
            holders: (!matches!(holders, Value::Null)).then(|| names(holders)).transpose()?,
            further: read_bool(further, &at.key("further"))?,
        })
    })
}
