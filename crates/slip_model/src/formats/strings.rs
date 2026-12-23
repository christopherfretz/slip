//! Section 71 (`strings`, ignorable) of a verify shard: the changed string
//! literals of declarations the comparison does not decide, and the
//! declarations that may hold one no record places (`spec/verify.md`
//! §4.4).
//!
//! ```text
//! Strings        := named:   list<ChangedStrings>   strictly ascending by (key, file)
//!                   unknown: list<UnknownStrings>   strictly ascending by (key, file)
//! ChangedStrings := key: digest, file: bytes, name: str (at most 4096 bytes), count: uv (not 0)
//! UnknownStrings := key: digest, file: bytes, causes: list<str>   not empty, each 1 to 4096 bytes
//!                                                   and once, the declaration's first cause first
//! ```
//!
//! Report-only: no verdict reads it, except that a `named` entry is a finding
//! under `--strict-strings`, like every other changed string. Present only on an `ok` verify
//! shard with a `Verified` or `Mismatch` verdict, and not empty. An entry of
//! either list is identified by `(key, file)`.

use crate::json::Value;
use crate::verdict::{ChangedStrings, Strings, UnknownStrings, VerdictKind};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Shard, Status};

use super::common::{
    JResult, Result, dec_list, json_bytes, json_digest, json_uv, object, read_bytes, read_digest,
    read_list, read_record, read_str, read_uv,
};
use super::{At, MESSAGE_MAX};

/// The ignorable section id (`spec/model.md` §8; `>= FIRST_IGNORABLE`).
pub(super) const ID: u64 = 71;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Named(usize),
    Unknown(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.strings";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Named(i) => format!("{S}.named[{i}]"),
            Loc::Unknown(i) => format!("{S}.unknown[{i}]"),
        }
    }
}

/// The first violation, in order.
pub(super) fn violation(s: &Shard) -> Option<(Loc, &'static str)> {
    let x = s.strings.as_ref()?;
    if s.phase != Phase::Verify {
        return Some((Loc::Section, "a strings section in a shard whose phase is not verify"));
    }
    if s.outcome.status != Status::Ok {
        return Some((Loc::Section, "a strings section in a shard whose status is not ok"));
    }
    if !s
        .verdict
        .as_ref()
        .is_some_and(|v| matches!(v.kind, VerdictKind::Verified | VerdictKind::Mismatch))
    {
        return Some((Loc::Section, "a strings section without a verified or mismatch verdict"));
    }
    if x.named.is_empty() && x.unknown.is_empty() {
        return Some((Loc::Section, "an empty strings section"));
    }
    for (i, n) in x.named.iter().enumerate() {
        if i > 0 && (x.named[i - 1].key, &x.named[i - 1].file) >= (n.key, &n.file) {
            return Some((Loc::Named(i), "named is not strictly ascending by (key, file)"));
        }
        if n.name.len() > MESSAGE_MAX {
            return Some((Loc::Named(i), "a name longer than 4096 bytes"));
        }
        if n.count == 0 {
            return Some((Loc::Named(i), "count is 0"));
        }
    }
    for (i, u) in x.unknown.iter().enumerate() {
        if i > 0 && (x.unknown[i - 1].key, &x.unknown[i - 1].file) >= (u.key, &u.file) {
            return Some((Loc::Unknown(i), "unknown is not strictly ascending by (key, file)"));
        }
        if u.causes.is_empty() {
            return Some((Loc::Unknown(i), "no cause"));
        }
        if u.causes.iter().any(|c| c.is_empty() || c.len() > MESSAGE_MAX) {
            return Some((Loc::Unknown(i), "a cause empty or longer than 4096 bytes"));
        }
        if u.causes.iter().enumerate().any(|(j, c)| u.causes[..j].contains(c)) {
            return Some((Loc::Unknown(i), "a cause given twice"));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, x: &Strings) {
    e.count(x.named.len());
    for n in &x.named {
        e.digest(&n.key).bytes(&n.file).str(&n.name).uv(n.count);
    }
    e.count(x.unknown.len());
    for u in &x.unknown {
        e.digest(&u.key).bytes(&u.file).count(u.causes.len());
        for c in &u.causes {
            e.str(c);
        }
    }
}

/// File offsets of what an invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    named: Vec<usize>,
    unknown: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Named(i) => self.named[i],
            Loc::Unknown(i) => self.unknown[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Strings, Offsets)> {
    let mut o = Offsets { section: d.offset(), ..Offsets::default() };
    let named = dec_list(d, Some(&mut o.named), |d| {
        Ok(ChangedStrings {
            key: d.digest()?,
            file: d.bytes()?.to_vec(),
            name: d.str()?.to_owned(),
            count: d.uv()?,
        })
    })?;
    let unknown = dec_list(d, Some(&mut o.unknown), |d| {
        Ok(UnknownStrings {
            key: d.digest()?,
            file: d.bytes()?.to_vec(),
            causes: dec_list(d, None, |d| Ok(d.str()?.to_owned()))?,
        })
    })?;
    Ok((Strings { named, unknown }, o))
}

// ---------------------------------------------------------------------------
// JSON

pub(super) fn render(x: &Strings) -> Value {
    let named = x
        .named
        .iter()
        .map(|n| {
            object(vec![
                ("key", json_digest(&n.key)),
                ("file", json_bytes(&n.file)),
                ("name", Value::Str(n.name.clone())),
                ("count", json_uv(n.count)),
            ])
        })
        .collect();
    let unknown = x
        .unknown
        .iter()
        .map(|u| {
            let causes = u.causes.iter().map(|c| Value::Str(c.clone())).collect();
            object(vec![
                ("key", json_digest(&u.key)),
                ("file", json_bytes(&u.file)),
                ("causes", Value::Array(causes)),
            ])
        })
        .collect();
    object(vec![("named", Value::Array(named)), ("unknown", Value::Array(unknown))])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Strings> {
    let [named, unknown] = read_record(v, at, ["named", "unknown"])?;
    Ok(Strings {
        named: read_list(named, &at.key("named"), |v, at| {
            let [key, file, name, count] = read_record(v, at, ["key", "file", "name", "count"])?;
            Ok(ChangedStrings {
                key: read_digest(key, &at.key("key"))?,
                file: read_bytes(file, &at.key("file"))?,
                name: read_str(name, &at.key("name"))?.to_owned(),
                count: read_uv(count, &at.key("count"))?,
            })
        })?,
        unknown: read_list(unknown, &at.key("unknown"), |v, at| {
            let [key, file, causes] = read_record(v, at, ["key", "file", "causes"])?;
            Ok(UnknownStrings {
                key: read_digest(key, &at.key("key"))?,
                file: read_bytes(file, &at.key("file"))?,
                causes: read_list(causes, &at.key("causes"), |v, at| {
                    Ok(read_str(v, at)?.to_owned())
                })?,
            })
        })?,
    })
}
