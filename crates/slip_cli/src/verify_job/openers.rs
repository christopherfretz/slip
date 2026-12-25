//! What the before image says of the openers that the change could turn
//! (`spec/verify.md` §2.1 rule (2), WP-710). The map shard does not record
//! them, so the before image is preprocessed again, once for a reader and only
//! when its after image has such an opener.

use std::collections::BTreeMap;
use std::os::unix::ffi::OsStrExt as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use slip_digest::{BeforeImage, Edits, Opener, directive_edits};
use slip_kiln::{ParseOptions, observer_frontend_runs};
use slip_model::hash::content_digest;
use slip_model::overlay::{OverlaySpan, kept_pre_offset};
use slip_model::transform::{FileClass, Ownership};
use slip_model::{FileRef, Observer, Phase, Status};

use super::first_difference;
use crate::image::{Image, Side};

/// One reader's before image, asked by every walk of its after image.
pub(crate) struct Before<'a> {
    image: &'a Image,
    observer: &'a Observer,
    round: u64,
    /// The inputs of the map shard, none where it does not record them: then
    /// no opener is the same. `None` without an `ok` map shard.
    inputs: Option<&'a [FileRef]>,
    /// The files that an earlier pass changed.
    buffers: Option<&'a BTreeMap<Vec<u8>, Arc<[u8]>>>,
    /// Whose files are read-only.
    ownership: Option<&'a Ownership>,
    /// The edits of every file asked for.
    known: Mutex<BTreeMap<Vec<u8>, Edits>>,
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
        ownership: Option<&'a Ownership>,
    ) -> Self {
        let (known, said, runs) = (Mutex::default(), Mutex::default(), AtomicU64::new(0));
        Before { image, observer, round, inputs, buffers, ownership, known, said, runs }
    }

    /// The before image to compare openers with; `None` without an `ok` map
    /// shard, where verify compares nothing.
    pub(crate) fn usable(&self) -> Option<&dyn BeforeImage> {
        self.inputs.is_some().then_some(self as &dyn BeforeImage)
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
            return Some(asked.iter().map(|o| !o.must_match()).collect());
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
                let owned = |path: &[u8]| {
                    self.ownership.is_none_or(|o| o.class(path) != FileClass::ReadOnly)
                };
                let (inc, sm) = (unit.inclusions()?, unit.sm());
                Some(slip_digest::same_outcomes(inc, sm, &paths, &owned, &known))
            },
        );
        self.runs.fetch_add(observer_frontend_runs() - before, Ordering::Relaxed);
        let (shard, same) = parsed.ok()?;
        let read = shard.inputs.as_deref()?;
        if shard.outcome.status != Status::Ok || first_difference(read, inputs).is_some() {
            return None;
        }
        let mut same = same.flatten()?.into_iter();
        // An opener that the edit itself wrote has no outcome before.
        let same = |(p, o): (&Option<Opener>, &Opener)| match p {
            Some(_) => same.next() == Some(true),
            None => !o.must_match(),
        };
        Some(placed.iter().zip(asked).map(same).collect())
    }

    /// The opener at its place in the before image, when no edit wrote it.
    fn unedited(&self, opener: &Opener) -> Option<Opener> {
        let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let Edits::At { spans, .. } = known.get(&opener.file)? else { return None };
        let mut out = opener.clone();
        out.offset = kept_pre_offset(spans, opener.offset)?;
        Some(out)
    }

    /// The edits of `file`, whose after image is `text`. `None`: the reader did
    /// not read it before, or it is no longer what the map read.
    fn changed(&self, file: &[u8], text: &str) -> Option<Edits> {
        let listed = self.image.overlay_of().map(|(_, o)| o.find(file).map(|i| &o.files[i]));
        if matches!(listed, Some(None)) {
            return Some(Edits::none());
        }
        let inputs = self.inputs?;
        let at = inputs.binary_search_by(|f| f.path.as_slice().cmp(file)).ok()?;
        let before = inputs[at].content;
        if before == content_digest(text.as_bytes()) {
            return Some(Edits::none());
        }
        let bytes = match self.buffers.and_then(|buffers| buffers.get(file)) {
            Some(bytes) => Arc::clone(bytes),
            None => std::fs::read(std::ffi::OsStr::from_bytes(file)).ok()?.into(),
        };
        if content_digest(&bytes) != before {
            return None;
        }
        let spans: Arc<[OverlaySpan]> = match listed.flatten() {
            // Version 1 does not say where.
            Some(file) if file.spans.is_empty() && file.pre != file.post => return None,
            Some(file) => file.spans.as_slice().into(),
            None => slip_apply::line_spans(&bytes, text.as_bytes()).into(),
        };
        let directives = directive_edits(&bytes, text.as_bytes(), &spans);
        Some(Edits::At { spans, directives })
    }
}

impl BeforeImage for Before<'_> {
    fn edits(&self, file: &[u8], text: &str) -> Edits {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let edits = || self.changed(file, text).unwrap_or(Edits::Unknown);
        known.entry(file.to_vec()).or_insert_with(edits).clone()
    }

    /// `false` where the two cannot be compared: the before image no longer
    /// parses or reads other inputs than the shard, or an edit wrote the
    /// opener.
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
