//! Whether each text that an image changes is a printed macro argument
//! (`spec/landed/migrate/WP-713.md` §4).
//!
//! One space at a [`Gap`] changes no token of the program, but the text that a
//! `#` makes of the argument. So the source and the image are compiled once more
//! with such spaces, and a constant that does not change with them is not made
//! of an argument, whatever it reads like. Nothing here reads a text or a file
//! to find a place: the front end gave the gaps.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::relaxed::Gap;

use super::asm::Place;
use super::build::OfImage;
use super::compare::{Comparison, Slot, Verdict};
use super::tree::Tree;
use super::{AcceptedGaps, AcceptedTexts};

/// Why a changed text is not accepted: the first condition of the rule that does
/// not hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Open {
    NoPair,
    TwoWays,
    MoreThanTexts,
    AnotherConstant,
    OneSide,
    NotPrinted,
}

impl Open {
    pub fn why(self) -> &'static str {
        match self {
            Open::NoPair => "no accepted pair",
            Open::TwoWays => "one text printed two ways",
            Open::MoreThanTexts => "the space changes more than texts",
            Open::AnotherConstant => "the image puts another constant there",
            Open::OneSide => "it comes from a printed argument on one side only",
            Open::NotPrinted => "it does not come from a printed argument",
        }
    }
}

/// A condition that does not hold, and the slot whose text the refusal names.
pub(super) type Failed<'a> = (Open, &'a Slot);

/// The conditions that the texts alone decide, for the `slots` in which the source
/// and the image differ.
pub(super) fn of_texts<'a>(slots: &'a [Slot], accepted: &AcceptedTexts) -> Result<(), Failed<'a>> {
    let known = |slot: &&Slot| slot.digests.is_ok_and(|pair| accepted.contains(&pair));
    if let Some(slot) = slots.iter().find(|slot| !known(slot)) {
        return Err((Open::NoPair, slot));
    }
    // The pairs are in the order of the texts before.
    let two = accepted.iter().zip(accepted.iter().skip(1)).find(|(a, b)| a.0 == b.0);
    let Some(((before, _), _)) = two else { return Ok(()) };
    let of_it = |slot: &&Slot| slot.digests.is_ok_and(|pair| pair.0 == *before);
    let slot = slots.iter().find(of_it).or(slots.first());
    slot.map_or(Ok(()), |slot| Err((Open::TwoWays, slot)))
}

/// Whether two sides differ in texts alone, if at all.
fn only_texts(found: &Comparison) -> bool {
    matches!(found.verdict, Verdict::Equal | Verdict::Strings { .. })
}

/// The texts that the image of a comparison has in each place of the source, by
/// their places in the image.
type Texts<'a> = BTreeMap<&'a Place, BTreeMap<&'a Place, &'a str>>;

fn texts(slots: &[Slot]) -> Texts<'_> {
    let mut out = Texts::new();
    for slot in slots {
        out.entry(&slot.place).or_default().insert(&slot.image, &slot.after);
    }
    out
}

/// The conditions about the spaces. `slots` are those in which the source and the
/// image differ. `source` compares the source with the source that has the spaces,
/// and `image` compares it with the image that has them, so that all three name the
/// places of one source.
pub(super) fn of_spaces<'a>(
    slots: &'a [Slot],
    source: &Comparison,
    image: &Comparison,
) -> Result<(), Failed<'a>> {
    let Some(first) = slots.first() else { return Ok(()) };
    if !only_texts(source) || !only_texts(image) {
        return Err((Open::MoreThanTexts, first));
    }
    let (now, spaced) = (texts(slots), texts(&image.slots));
    // One that the image changes and that is as in the source with the space is
    // another one there too: a space does not bring the old text back.
    let another = |slot: &&Slot| {
        let places =
            |of: &Texts<'_>| of.get(&slot.place).map(|b| b.keys().copied().cloned().collect());
        let [a, b]: [Option<Vec<Place>>; 2] = [places(&now), places(&spaced)];
        a != b
    };
    if let Some(slot) = slots.iter().find(another) {
        return Err((Open::AnotherConstant, slot));
    }
    let in_source: BTreeSet<&Place> = source.slots.iter().map(|slot| &slot.place).collect();
    let in_image = spaced.iter().filter(|(place, b)| now.get(*place) != Some(*b));
    let in_image: BTreeSet<&Place> = in_image.map(|(place, _)| *place).collect();
    let one_side: BTreeSet<&Place> = in_source.symmetric_difference(&in_image).copied().collect();
    if !one_side.is_empty() {
        // It can be a constant that the image leaves as it is.
        let slot = slots.iter().find(|slot| one_side.contains(&slot.place));
        return Err((Open::OneSide, slot.unwrap_or(first)));
    }
    match slots.iter().find(|slot| !in_source.contains(&slot.place)) {
        Some(slot) => Err((Open::NotPrinted, slot)),
        None => Ok(()),
    }
}

/// The offsets of gaps, by their files.
type Offsets = BTreeMap<PathBuf, BTreeSet<u64>>;

/// Where the source and the image get a space.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Spaces {
    source: Offsets,
    image: Offsets,
}

impl Spaces {
    pub fn of(gaps: &AcceptedGaps) -> Self {
        let mut out = Self::default();
        let add = |to: &mut Offsets, gap: &Gap| {
            to.entry(PathBuf::from(OsStr::from_bytes(&gap.path))).or_default().insert(gap.offset);
        };
        for (before, after) in gaps {
            add(&mut out.source, before);
            add(&mut out.image, after);
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.source.is_empty()
    }

    pub fn add(&mut self, other: &Self) {
        for (to, from) in [(&mut self.source, &other.source), (&mut self.image, &other.image)] {
            for (path, offsets) in from {
                to.entry(path.clone()).or_default().extend(offsets);
            }
        }
    }

    /// Whether a reader of `files` with the spaces `own` meets no other space in
    /// these.
    pub fn only(&self, own: &Self, files: &BTreeSet<PathBuf>) -> bool {
        let same = |all: &Offsets, own: &Offsets| {
            all.iter().filter(|(f, _)| files.contains(*f)).all(|(f, at)| own.get(f) == Some(at))
        };
        same(&self.source, &own.source) && same(&self.image, &own.image)
    }

    /// Whether every gap is in its file, given the image's `changed`. An error
    /// names a file for which it is not so.
    pub fn check(&self, changed: &Files) -> Result<(), String> {
        let on_disk = |path: &Path| fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
        let length = |path: &Path| {
            changed.get(path).map_or_else(|| on_disk(path), |bytes| bytes.len() as u64)
        };
        let sides: [(&Offsets, &dyn Fn(&Path) -> u64); 2] =
            [(&self.source, &on_disk), (&self.image, &length)];
        for (offsets, length) in sides {
            let last = |(path, at): (&PathBuf, &BTreeSet<u64>)| Some((path.clone(), *at.last()?));
            let beyond = |(path, at): &(PathBuf, u64)| *at >= length(path);
            if let Some((path, _)) = offsets.iter().filter_map(last).find(beyond) {
                return Err(format!("its place is not in {}", path.display()));
            }
        }
        Ok(())
    }

    /// The files with their spaces: of the source, and of the image that has
    /// `changed`.
    pub fn files(&self, changed: &Files) -> io::Result<[Files; 2]> {
        let read = |path: &Path| {
            fs::read(path).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
        };
        let mut source = Files::new();
        for (path, at) in &self.source {
            source.insert(path.clone(), with_spaces(&read(path)?, at));
        }
        let mut image = changed.clone();
        for (path, at) in &self.image {
            let bytes = image.get(path).map_or_else(|| read(path), |bytes| Ok(bytes.clone()))?;
            image.insert(path.clone(), with_spaces(&bytes, at));
        }
        Ok([source, image])
    }
}

/// Files with their contents.
pub(super) type Files = BTreeMap<PathBuf, Vec<u8>>;

/// `bytes` with a space before each of the offsets `at` that is in it.
fn with_spaces(bytes: &[u8], at: &BTreeSet<u64>) -> Vec<u8> {
    let mut out = bytes.to_vec();
    // From the highest one down, so that those that follow stay right.
    for &offset in at.iter().rev() {
        if let Some(offset) = usize::try_from(offset).ok().filter(|at| *at < bytes.len()) {
            out.insert(offset, b' ');
        }
    }
    out
}

/// An image laid out, with the digests of what it changes.
#[derive(Debug)]
pub(super) struct Laid {
    tree: Tree,
    digests: BTreeMap<PathBuf, Digest>,
}

impl Laid {
    pub fn new(root: PathBuf, files: &Files, dirs: BTreeSet<PathBuf>) -> io::Result<Self> {
        let digests = files.iter().map(|(path, bytes)| (path.clone(), content_digest(bytes)));
        Ok(Self { digests: digests.collect(), tree: Tree::build(root, files, dirs)? })
    }

    /// For a command that reads `inputs`.
    pub fn of<'a>(&'a self, inputs: &'a BTreeSet<PathBuf>) -> OfImage<'a> {
        OfImage { tree: &self.tree, changed: &self.digests, inputs }
    }
}

#[cfg(test)]
mod tests;
