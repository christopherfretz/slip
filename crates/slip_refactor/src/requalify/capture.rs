//! Basis-backed [`CaptureSource`] reading per-file `BASIS_KIND_CAPTURE` (kind 57)
//! extension rows lazily from `FileBasisPart`s and recording every positive and
//! negative lookup into shard section 41 (`consulted`) (`docs/wp/WP-196.md`,
//! `docs/design/09-namespace-migration.md` §3.3, §6.2 R5/R10/R11, §14.3).

use std::collections::{BTreeSet, HashMap};

use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::migrate::{
    ArrivalMover, BASIS_KIND_CAPTURE, BasisPartLoader, BasisRoot, CapturePart, FileBasisPart,
    consult_file_ext_key,
};

use super::{CaptureSource, CaptureStatus};

/// Production [`CaptureSource`] backed by the folded migration [`BasisRoot`].
///
/// Loads each queried file's [`FileBasisPart`] at most once via `loader`,
/// verifies its content digest, decodes `BASIS_KIND_CAPTURE` (kind 57), and
/// records `consult_file_ext_key(file, BASIS_KIND_CAPTURE)` for EVERY lookup —
/// positive and negative alike — so pin rounds remap observers whenever
/// `capture(F)` changes (`09` §3.2, §14.3).
pub struct BasisCaptureSource<'a, L: BasisPartLoader> {
    root: &'a BasisRoot,
    loader: &'a L,
    files: HashMap<Vec<u8>, usize>,
    parts: Vec<Option<CapturePart>>,
    last_file: Vec<u8>,
    last_idx: Option<usize>,
    consulted: BTreeSet<Digest>,
    max_capture_entries: u64,
}

impl<L: BasisPartLoader> std::fmt::Debug for BasisCaptureSource<'_, L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BasisCaptureSource")
            .field("cached_files", &self.parts.len())
            .field("consulted", &self.consulted.len())
            .field("max_capture_entries", &self.max_capture_entries)
            .finish()
    }
}

impl<'a, L: BasisPartLoader> BasisCaptureSource<'a, L> {
    /// Creates a new lazy capture source over `root` and `loader`.
    pub fn new(root: &'a BasisRoot, loader: &'a L) -> Self {
        BasisCaptureSource {
            root,
            loader,
            files: HashMap::new(),
            parts: Vec::new(),
            last_file: Vec::new(),
            last_idx: None,
            consulted: BTreeSet::new(),
            max_capture_entries: 0,
        }
    }

    /// Returns all consulted entry digests recorded by this source (to be
    /// merged into `BasisLookup::record_consulted` before building section 41).
    pub fn consulted(&self) -> impl Iterator<Item = Digest> + '_ {
        self.consulted.iter().copied()
    }

    /// Largest single-file `capture(F)` entry count seen among files queried
    /// through this source (`m4.r1b.capture_entries`).
    pub fn max_capture_entries(&self) -> u64 {
        self.max_capture_entries
    }

    fn load_capture_part(&mut self, file: &[u8]) -> Result<Option<&CapturePart>, String> {
        if let Some(idx) = self.last_idx
            && self.last_file.as_slice() == file
        {
            return Ok(self.parts[idx].as_ref());
        }
        let idx = if let Some(&idx) = self.files.get(file) {
            idx
        } else {
            self.consulted.insert(consult_file_ext_key(file, BASIS_KIND_CAPTURE));
            let loaded = match self.root.file_part(file) {
                None => None,
                Some(digest) => {
                    let bytes = self.loader.load_part(&digest)?;
                    if content_digest(&bytes) != digest {
                        return Err(format!(
                            "basis file part digest mismatch for {}",
                            String::from_utf8_lossy(file)
                        ));
                    }
                    let part = FileBasisPart::from_bytes(&bytes)
                        .map_err(|e| format!("file basis part: {e}"))?;
                    if part.file != file {
                        return Err("file basis part path does not match root index".to_owned());
                    }
                    match part.extension(BASIS_KIND_CAPTURE) {
                        None => None,
                        Some(payload) => {
                            let cap = CapturePart::from_bytes(payload)
                                .map_err(|e| format!("capture basis part: {e}"))?;
                            self.max_capture_entries =
                                self.max_capture_entries.max(cap.entries.len() as u64);
                            Some(cap)
                        }
                    }
                }
            };
            let idx = self.parts.len();
            self.parts.push(loaded);
            self.files.insert(file.to_vec(), idx);
            idx
        };
        self.last_file.clear();
        self.last_file.extend_from_slice(file);
        self.last_idx = Some(idx);
        Ok(self.parts[idx].as_ref())
    }
}

impl<L: BasisPartLoader> CaptureSource for BasisCaptureSource<'_, L> {
    fn capture_status(&mut self, file: &[u8], ident: &[u8]) -> Result<CaptureStatus, String> {
        let Some(part) = self.load_capture_part(file)? else {
            return Ok(CaptureStatus::Free);
        };
        let Some(entry) = part.entry(ident) else {
            return Ok(CaptureStatus::Free);
        };
        if entry.is_merge_only() {
            Ok(CaptureStatus::MergeOnly)
        } else if entry.is_arrival_only() {
            Ok(CaptureStatus::Arrival)
        } else {
            Ok(CaptureStatus::Captured)
        }
    }

    fn root_shadowed(&mut self, file: &[u8], root_ident: &[u8]) -> Result<bool, String> {
        let Some(part) = self.load_capture_part(file)? else {
            return Ok(false);
        };
        Ok(part.is_root_shadowed(root_ident))
    }

    fn arrival_movers(
        &mut self,
        file: &[u8],
        ident: &[u8],
    ) -> Result<Option<Vec<ArrivalMover>>, String> {
        let Some(part) = self.load_capture_part(file)? else {
            return Ok(None);
        };
        Ok(part.arrival(ident).map(|a| a.movers.clone()))
    }
}
