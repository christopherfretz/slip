//! Section 16 (`coverage`) of a verify shard: the edit spans whose text this
//! observer's front end compiled (`spec/verify.md` §7.4; WP-545).
//!
//! ```text
//! Coverage  := files: list<FileCover>   not empty, strictly ascending by file
//! FileCover := file: uv                 index in the overlay's files
//!              pre:  list<uv>           spans whose pre range was compiled in the pre-image
//!              post: list<uv>           spans whose post range was compiled in the post-image
//! ```
//!
//! `pre` and `post` are strictly ascending and not both empty. The shard does
//! not hold the overlay, so the report checks the indices against it.

use crate::json::Value;
use crate::shard::{Coverage, FileCover};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::At;
use super::common::{JResult, Result, dec_list, json_uv, object, read_list, read_record, read_uv};

/// The critical section id (`spec/model.md` §8).
pub(super) const ID: u64 = 16;

/// Where an invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    File(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        match self {
            Loc::Section => "sections.coverage".to_owned(),
            Loc::File(i) => format!("sections.coverage.files[{i}]"),
        }
    }
}

fn ascending(spans: &[u64]) -> bool {
    spans.windows(2).all(|w| w[0] < w[1])
}

/// The first violation, in order.
pub(super) fn violation(c: &Coverage, phase: Phase, status: Status) -> Option<(Loc, &'static str)> {
    if phase != Phase::Verify || status != Status::Ok {
        return Some((Loc::Section, "a coverage section in a shard that is not verify and ok"));
    }
    if c.files.is_empty() {
        return Some((Loc::Section, "a coverage section is empty"));
    }
    for (i, f) in c.files.iter().enumerate() {
        if i > 0 && c.files[i - 1].file >= f.file {
            return Some((Loc::File(i), "coverage files are not strictly ascending"));
        }
        if f.pre.is_empty() && f.post.is_empty() {
            return Some((Loc::File(i), "a coverage file has no span"));
        }
        if !ascending(&f.pre) || !ascending(&f.post) {
            return Some((Loc::File(i), "coverage spans are not strictly ascending"));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(e: &mut Encoder, c: &Coverage) {
    e.count(c.files.len());
    for f in &c.files {
        e.uv(f.file);
        for spans in [&f.pre, &f.post] {
            e.count(spans.len());
            for &span in spans {
                e.uv(span);
            }
        }
    }
}

/// File offsets of what an invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    files: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::File(i) => self.files[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(Coverage, Offsets)> {
    let mut o = Offsets { section: d.offset(), files: Vec::new() };
    let files = dec_list(d, Some(&mut o.files), |d| {
        Ok(FileCover {
            file: d.uv()?,
            pre: dec_list(d, None, Decoder::uv)?,
            post: dec_list(d, None, Decoder::uv)?,
        })
    })?;
    Ok((Coverage { files }, o))
}

// ---------------------------------------------------------------------------
// JSON

pub(super) fn render(c: &Coverage) -> Value {
    let spans = |list: &[u64]| Value::Array(list.iter().map(|&s| json_uv(s)).collect());
    let files = c
        .files
        .iter()
        .map(|f| {
            object(vec![
                ("file", json_uv(f.file)),
                ("pre", spans(&f.pre)),
                ("post", spans(&f.post)),
            ])
        })
        .collect();
    object(vec![("files", Value::Array(files))])
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<Coverage> {
    let [files] = read_record(v, at, ["files"])?;
    let files = read_list(files, &at.key("files"), |v, at| {
        let [file, pre, post] = read_record(v, at, ["file", "pre", "post"])?;
        Ok(FileCover {
            file: read_uv(file, &at.key("file"))?,
            pre: read_list(pre, &at.key("pre"), read_uv)?,
            post: read_list(post, &at.key("post"), read_uv)?,
        })
    })?;
    Ok(Coverage { files })
}
