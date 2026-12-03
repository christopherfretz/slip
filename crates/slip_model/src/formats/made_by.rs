//! Section 65 (`made_by`, ignorable) of a map shard (`spec/model.md` §8.13;
//! `spec/migrate.md` §10; design 254r2 §1.2, WP-254 fix round 3).
//!
//! ```text
//! MadeBy := tool:  digest   content digest of the image of the process that wrote the shard
//!           files: digest   content id of the `Ownership` blob the map job carried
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
    s.made_by.as_ref()?;
    if s.phase != Phase::Map {
        return Some((Loc::Section, "a made_by section in a shard whose phase is not map"));
    }
    if s.facts.is_none() {
        return Some((Loc::Section, "a made_by section in a shard with no facts section"));
    }
    None
}

pub(super) fn encode(e: &mut Encoder, x: &MadeBy) {
    e.digest(&x.tool).digest(&x.files);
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
    Ok((MadeBy { tool, files }, o))
}

pub(super) fn render(x: &MadeBy) -> Value {
    object(vec![("tool", json_digest(&x.tool)), ("files", json_digest(&x.files))])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<MadeBy> {
    let [tool, files] = read_record(v, at, ["tool", "files"])?;
    Ok(MadeBy {
        tool: read_digest(tool, &at.key("tool"))?,
        files: read_digest(files, &at.key("files"))?,
    })
}
