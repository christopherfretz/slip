//! An overlay with the roles of one reader (`spec/landed/exec/WP-1090.md`).
//!
//! The table `spelling_roles` has a row for every place and every reader of it, and a verify
//! job asks for the rows of its own reader only. This read goes through a file once, front to
//! back. It never holds the file, and of the table one [`WINDOW`] and the rows that it keeps.
//! Every row is checked, also one that is dropped, and so is the trailer over all bytes.

use std::io::{self, Read};

use super::{
    HEADS, NO_ROLE, OVERLAY, RESIDUE, RoleRows, SPELLING_ROLES, dec_role, decode_parts, malformed,
    violation,
};
use crate::container::{FIRST_IGNORABLE, HEADER_LEN, MAGIC, TRAILER_LEN};
use crate::hash::Hasher;
use crate::overlay::{Overlay, SpellingRole};
use crate::wire::{Decoder, Error, ErrorKind};
use crate::{Digest, formats::common::Result as FormatResult};

/// How much of the table is in memory at a time.
const WINDOW: usize = 1 << 20;
/// No row is longer: three `uv`, a digest and two bytes.
const ROW_MAX: usize = 3 * 10 + 32 + 2;

/// Why an overlay could not be read.
#[derive(Debug)]
pub enum ReadError {
    Io(io::Error),
    Format(Error),
}

impl From<Error> for ReadError {
    fn from(e: Error) -> Self {
        ReadError::Format(e)
    }
}

type Result<T> = std::result::Result<T, ReadError>;

/// What [`Overlay::read_one_reader`] gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OneReader {
    /// The overlay. Of `spelling_roles` it has the rows of the reader, in their order.
    pub overlay: Overlay,
    /// The content id of the whole file.
    pub id: Digest,
    /// No row was dropped: the overlay is the one of the file, for every reader.
    pub whole: bool,
}

impl Overlay {
    /// The overlay in `input` with the roles of `observer` only.
    ///
    /// # Errors
    ///
    /// What [`Overlay::from_bytes`] refuses is refused. The error can be another one: this
    /// read meets the trailer last.
    pub fn read_one_reader(input: impl Read, observer: Digest) -> Result<OneReader> {
        let mut input = Source { input, hasher: Hasher::new(), at: 0 };
        let version = input.header()?;
        let mut sections: [Option<(usize, Vec<u8>)>; 3] = [None, None, None];
        let mut read: Option<(Overlay, bool)> = None;
        let mut last = 0;
        let end = loop {
            let at = input.at;
            let id = input.uv()?;
            if id == 0 {
                break at;
            }
            if id <= last {
                return Err(malformed(at, "section ids not strictly ascending").into());
            }
            last = id;
            let len = input.uv()?;
            match id {
                OVERLAY | HEADS | RESIDUE => {
                    let slot = [OVERLAY, HEADS, RESIDUE].iter().position(|&known| known == id);
                    let start = input.at;
                    sections[slot.expect("one of the three")] = Some((start, input.payload(len)?));
                }
                SPELLING_ROLES => {
                    // The ids ascend, so the sections that the rows refer to were read.
                    let mut x = parts(version, at, &std::mem::take(&mut sections))?;
                    let whole = input.roles(len, &mut x, observer)?;
                    read = Some((x, whole));
                }
                FIRST_IGNORABLE.. => drop(input.payload(len)?),
                _ => {
                    let what = "unknown critical section";
                    return Err(Error::new(ErrorKind::UnknownSection, at, what).into());
                }
            }
        };
        let id = input.trailer()?;
        let (overlay, whole) = match read {
            Some(read) => read,
            None => (parts(version, end, &sections)?, true),
        };
        Ok(OneReader { overlay, id, whole })
    }
}

/// The overlay without its roles, checked.
fn parts(
    version: u32,
    end: usize,
    sections: &[Option<(usize, Vec<u8>)>; 3],
) -> FormatResult<Overlay> {
    let decoders = sections.each_ref().map(|section| {
        section.as_ref().map(|(start, payload)| Decoder::with_base(payload, *start))
    });
    let (x, at) = decode_parts(version, end, decoders)?;
    match violation(&x, version) {
        Some((l, what)) => Err(malformed(at.of(l), what)),
        None => Ok(x),
    }
}

/// The input, with the digest of what was read of it.
struct Source<R> {
    input: R,
    hasher: Hasher,
    /// The offset of the next byte.
    at: usize,
}

impl<R: Read> Source<R> {
    fn truncated(&self) -> ReadError {
        Error::new(ErrorKind::Truncated, self.at, "the overlay ends early").into()
    }

    fn fill(&mut self, out: &mut [u8]) -> Result<()> {
        match self.input.read_exact(out) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Err(self.truncated()),
            Err(e) => return Err(ReadError::Io(e)),
        }
        self.hasher.update(out);
        self.at += out.len();
        Ok(())
    }

    fn header(&mut self) -> Result<u32> {
        let mut header = [0; HEADER_LEN];
        self.fill(&mut header)?;
        let (magic, rest) = header.split_at(MAGIC.len());
        let (kind, version) = rest.split_at(Overlay::KIND.len());
        if magic != MAGIC || kind != Overlay::KIND {
            return Err(Error::new(ErrorKind::BadMagic, 0, "not an overlay").into());
        }
        let version = u32::from_le_bytes([version[0], version[1], version[2], version[3]]);
        if !(1..=Overlay::VERSION).contains(&version) {
            let what = "container version not supported";
            return Err(Error::new(ErrorKind::UnsupportedVersion, 12, what).into());
        }
        Ok(version)
    }

    fn uv(&mut self) -> Result<u64> {
        let start = self.at;
        let mut word = [0; 10];
        let mut n = 0;
        while n < word.len() {
            self.fill(&mut word[n..=n])?;
            n += 1;
            if word[n - 1] & 0x80 == 0 {
                break;
            }
        }
        Ok(Decoder::with_base(&word[..n], start).uv()?)
    }

    /// The next `len` bytes. A wrong length allocates no more than the file has.
    fn payload(&mut self, len: u64) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.input.by_ref().take(len).read_to_end(&mut out).map_err(ReadError::Io)?;
        if out.len() as u64 != len {
            return Err(self.truncated());
        }
        self.hasher.update(&out);
        self.at += out.len();
        Ok(out)
    }

    /// Reads the section of the roles, `len` bytes, and gives `x` the rows of `observer`:
    /// whether these are all.
    fn roles(&mut self, len: u64, x: &mut Overlay, observer: Digest) -> Result<bool> {
        let start = self.at;
        let count = self.uv()?;
        if count == 0 {
            return Err(malformed(start, NO_ROLE).into());
        }
        let mut unread = len
            .checked_sub((self.at - start) as u64)
            .ok_or_else(|| malformed(start, "the count of the roles is past their section"))?;
        let mut kept: Vec<SpellingRole> = Vec::new();
        let mut rows = RoleRows::default();
        let mut left = count;
        let mut window = Vec::new();
        while left > 0 {
            // `window` has the bytes of a row that the last one did not end.
            let base = self.at - window.len();
            let old = window.len();
            let more = unread.min((WINDOW - old) as u64);
            window.resize(old + more as usize, 0);
            self.fill(&mut window[old..])?;
            unread -= more;
            let mut d = Decoder::with_base(&window, base);
            while left > 0 && (d.remaining() >= ROW_MAX || unread == 0) {
                let at = d.offset();
                let role = dec_role(&mut d)?;
                if let Some(what) = rows.violation(x, &role) {
                    return Err(malformed(at, what).into());
                }
                if role.observer == observer {
                    kept.push(role);
                }
                left -= 1;
            }
            let rest = d.remaining();
            window.drain(..window.len() - rest);
        }
        if unread > 0 || !window.is_empty() {
            return Err(malformed(self.at, "bytes after the roles").into());
        }
        kept.shrink_to_fit();
        x.spelling_roles = kept;
        Ok(x.spelling_roles.len() as u64 == count)
    }

    /// The content id, which must be the digest of every byte before it and end the file.
    fn trailer(mut self) -> Result<Digest> {
        let (found, at) = (self.hasher.finalize(), self.at);
        let mut trailer = [0; TRAILER_LEN];
        self.fill(&mut trailer)?;
        if found != Digest(trailer) {
            return Err(
                Error::new(ErrorKind::Corrupt, at, "integrity trailer does not match").into()
            );
        }
        if self.input.read(&mut [0]).map_err(ReadError::Io)? != 0 {
            return Err(malformed(self.at, "bytes after the trailer").into());
        }
        Ok(found)
    }
}
