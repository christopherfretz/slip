//! What the before image says of the openers that the change could turn
//! (`spec/verify.md` §2.1 rule (2), WP-710). The map shard does not record
//! them, so the before image is preprocessed again, once for a reader and only
//! when its after image has such an opener.

use std::collections::BTreeMap;
use std::os::unix::ffi::OsStrExt as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use slip_digest::{BeforeImage, Edits, Opener};
use slip_kiln::{ParseOptions, observer_frontend_runs};
use slip_model::hash::content_digest;
use slip_model::overlay::{OverlaySpan, kept_pre_offset};
use slip_model::{FileRef, Observer, Phase, Status};

use super::first_difference;
use crate::image::{Image, Side};

/// The changed places of one file.
type Spans = Arc<[OverlaySpan]>;

/// One reader's before image, asked by every walk of its after image.
pub(crate) struct Before<'a> {
    image: &'a Image,
    observer: &'a Observer,
    round: u64,
    /// The inputs of the map shard; `None` without a usable one.
    inputs: Option<&'a [FileRef]>,
    /// The files that an earlier pass changed.
    buffers: Option<&'a BTreeMap<Vec<u8>, Arc<[u8]>>>,
    /// The changed lines of a tree's files, `None` where they are not known.
    lines: Mutex<BTreeMap<Vec<u8>, Option<Spans>>>,
    /// The last question and its answer: a later walk of the same after image
    /// asks the same.
    said: Mutex<Option<(Vec<Opener>, Vec<bool>)>>,
    runs: AtomicU64,
}

impl<'a> Before<'a> {
    pub(crate) fn new(
        image: &'a Image,
        observer: &'a Observer,
        round: u64,
        inputs: Option<&'a [FileRef]>,
        buffers: Option<&'a BTreeMap<Vec<u8>, Arc<[u8]>>>,
    ) -> Self {
        let (lines, said, runs) = (Mutex::default(), Mutex::default(), AtomicU64::new(0));
        Before { image, observer, round, inputs, buffers, lines, said, runs }
    }

    /// The front-end runs made for the answers.
    pub(crate) fn frontend_runs(&self) -> u64 {
        self.runs.load(Ordering::Relaxed)
    }

    fn compare(&self, asked: &[Opener]) -> Option<Vec<bool>> {
        let inputs = self.inputs?;
        let placed: Vec<Option<Opener>> =
            asked.iter().map(|opener| self.unedited(opener)).collect();
        let known: Vec<Opener> = placed.iter().flatten().cloned().collect();
        if known.is_empty() {
            return None;
        }
        let entries: Vec<_> = self
            .buffers
            .into_iter()
            .flatten()
            .map(|(path, bytes)| (path.as_slice(), Arc::clone(bytes)))
            .collect();
        let mut options = ParseOptions::default();
        options.overlay = &entries;
        options.pp_record = true;
        let before = observer_frontend_runs();
        let parsed = self.image.parse_unit(
            self.observer,
            Side::Pre,
            Phase::Map,
            self.round,
            options,
            None,
            |unit, _| {
                let paths = |file| unit.real_path(file).map(<[u8]>::to_vec).unwrap_or_default();
                Some(slip_digest::same_outcomes(unit.inclusions()?, unit.sm(), &paths, &known))
            },
        );
        self.runs.fetch_add(observer_frontend_runs() - before, Ordering::Relaxed);
        let (shard, same) = parsed.ok()?;
        let read = shard.inputs.as_deref()?;
        if shard.outcome.status != Status::Ok || first_difference(read, inputs).is_some() {
            return None;
        }
        let mut same = same.flatten()?.into_iter();
        Some(placed.iter().map(|p| p.is_some() && same.next() == Some(true)).collect())
    }

    /// The opener at its place in the before image, when no edit wrote it.
    fn unedited(&self, opener: &Opener) -> Option<Opener> {
        let mut out = opener.clone();
        out.offset = kept_pre_offset(&self.known_edits(&opener.file)?, opener.offset)?;
        Some(out)
    }

    /// The edits of a file that [`BeforeImage::edits`] was asked for, where
    /// they are known.
    fn known_edits(&self, file: &[u8]) -> Option<Spans> {
        if self.image.overlay_of().is_none() {
            return self.lines.lock().unwrap_or_else(PoisonError::into_inner).get(file)?.clone();
        }
        if let Edits::At(spans) = self.edits(file, "") { Some(spans) } else { None }
    }

    /// The lines that a tree's `file` changed. `None`: the reader did not read
    /// it before, or it is no longer what the map read.
    fn changed_lines(&self, file: &[u8], text: &str) -> Option<Spans> {
        let inputs = self.inputs?;
        let at = inputs.binary_search_by(|f| f.path.as_slice().cmp(file)).ok()?;
        let before = inputs[at].content;
        if before == content_digest(text.as_bytes()) {
            return Some(Arc::from([]));
        }
        let bytes = match self.buffers.and_then(|buffers| buffers.get(file)) {
            Some(bytes) => Arc::clone(bytes),
            None => std::fs::read(std::ffi::OsStr::from_bytes(file)).ok()?.into(),
        };
        (content_digest(&bytes) == before)
            .then(|| slip_apply::line_spans(&bytes, text.as_bytes()).into())
    }
}

impl BeforeImage for Before<'_> {
    fn edits(&self, file: &[u8], text: &str) -> Edits {
        if let Some((_, overlay)) = self.image.overlay_of() {
            return overlay.find(file).map_or_else(
                || Edits::At([].into()),
                |i| match &overlay.files[i] {
                    // Version 1 does not say where.
                    file if file.spans.is_empty() && file.pre != file.post => Edits::Unknown,
                    file => Edits::At(file.spans.as_slice().into()),
                },
            );
        }
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        let known = lines.entry(file.to_vec()).or_insert_with(|| self.changed_lines(file, text));
        known.clone().map_or(Edits::Unknown, Edits::At)
    }

    /// `false` where the two cannot be compared: there is no map shard, the
    /// before image no longer parses or reads other inputs than the shard, or
    /// an edit wrote the opener.
    fn same(&self, asked: &[Opener]) -> Vec<bool> {
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((before, same)) = &*said
            && before == asked
        {
            return same.clone();
        }
        let same = self.compare(asked).unwrap_or_else(|| vec![false; asked.len()]);
        *said = Some((asked.to_vec(), same.clone()));
        same
    }
}
