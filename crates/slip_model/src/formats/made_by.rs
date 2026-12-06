//! Section 65 (`made_by`, ignorable) of a map shard (`spec/model.md` §8.13;
//! `spec/migrate.md` §10; design 254r2 §1.2, WP-254 fix round 3).
//!
//! ```text
//! MadeBy := tool:  digest   content digest of the image of the process that wrote the shard
//!           files: digest   content id of the `Ownership` blob the map job carried
//!           cover_records: optional digest of the pre-image record blob, absent if unrequested
//! ```
//!
//! Written by the worker, in the same publish as section 40 (`facts`), from its own
//! running image: the producer's half of the round-0 reuse key. Present only with
//! `facts` (phase `map`). Because section 65 is ignorable (`>= FIRST_IGNORABLE`), an
//! older reader skips it without refusing the shard; such a reader never reuses a
//! shard under it either.

use crate::json::Value;
use crate::shard::MadeBy;
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Shard};

use super::At;
use super::common::{JResult, Result, json_digest, object, read_digest, read_record};

/// The ignorable section id (`spec/model.md` §8; `>= FIRST_IGNORABLE`).
pub(super) const ID: u64 = 65;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
}

impl Loc {
    pub(super) fn path(self) -> String {
        match self {
            Loc::Section => "sections.made_by".to_owned(),
        }
    }
}

/// Section 65's invariants: phase `map`, then `facts` present.
pub(super) fn violation(s: &Shard) -> Option<(Loc, &'static str)> {
    let made_by = s.made_by.as_ref()?;
    if s.phase != Phase::Map {
        return Some((Loc::Section, "a made_by section in a shard whose phase is not map"));
    }
    if s.facts.is_none() {
        return Some((Loc::Section, "a made_by section in a shard with no facts section"));
    }
    if made_by.cover_records.is_some() && (s.round != 0 || s.outcome.status != crate::Status::Ok) {
        return Some((Loc::Section, "cover records require an ok round-0 map shard"));
    }
    None
}

pub(super) fn encode(e: &mut Encoder, x: &MadeBy) {
    e.digest(&x.tool).digest(&x.files);
    if let Some(records) = x.cover_records {
        e.digest(&records);
    }
}

/// File offsets of what an invariant can name.
#[derive(Debug)]
pub(super) struct Offsets {
    section: usize,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(MadeBy, Offsets)> {
    let o = Offsets { section: d.offset() };
    let tool = d.digest()?;
    let files = d.digest()?;
    let cover_records = (d.remaining() != 0).then(|| d.digest()).transpose()?;
    Ok((MadeBy { tool, files, cover_records }, o))
}

pub(super) fn render(x: &MadeBy) -> Value {
    let mut members = vec![("tool", json_digest(&x.tool)), ("files", json_digest(&x.files))];
    if let Some(records) = x.cover_records {
        members.push(("cover_records", json_digest(&records)));
    }
    object(members)
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<MadeBy> {
    let has_records = v.as_object().is_some_and(|members| members.len() == 3);
    let (tool, files, cover_records) = if has_records {
        let [tool, files, records] = read_record(v, at, ["tool", "files", "cover_records"])?;
        (tool, files, Some(read_digest(records, &at.key("cover_records"))?))
    } else {
        let [tool, files] = read_record(v, at, ["tool", "files"])?;
        (tool, files, None)
    };
    Ok(MadeBy {
        tool: read_digest(tool, &at.key("tool"))?,
        files: read_digest(files, &at.key("files"))?,
        cover_records,
    })
}
