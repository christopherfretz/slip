//! The blobs of an overlay image, loaded for one observer
//! (`spec/verify.md` §5.1 "Loading"; `spec/exec.md` §8.4). Work package
//! WP-074, item 2.
//!
//! A verify job through an overlay gives the front end the post-image
//! bytes of the overlay files the observer reads, and no others: those of
//! the pre shard's `inputs` first, then, while a parse read an overlay
//! file that was not given, those too. [`Loaded`] is that state: the
//! overlay, the blobs read so far (each checked against its name and its
//! size when it is read), and the questions the loop and the guards ask
//! about a parse's inputs.
//!
//! **Which input is an overlay file.** Kiln matches an overlay entry to a
//! file by identity, and an input keeps the path the unit reached the file
//! by (`slip_kiln::Unit::overlaid`; WP-066's F8). Here an input *is* the
//! entry whose path is the input's path, or, failing that, whose identity
//! (device, inode, read when first asked, once per job) is the identity of
//! the file at the input's path now. Whether the unit read it through the
//! overlay is never decided here from the path: the caller says, per
//! input, how the unit read it ([`Read`], from `Unit::overlaid`).
//!
//! **One file, one entry.** Before anything is loaded, [`Loaded::index`]
//! reads the identity of every entry's file (one `stat` per entry per job)
//! and refuses an overlay two of whose entries are one file now (hard
//! links, or two spellings of one name on a volume that ignores case): such
//! an overlay gives the file two post-images, and which one an observer
//! read would depend on its spelling. The refusal is a failure of the job,
//! as a blob that does not match is: the run's input is wrong for every
//! observer. The same `stat` says which entries have no file now: those are
//! never given to the front end (it cannot replace a file that is not
//! there), and the guards say why the job is not verified.

use std::collections::HashMap;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::sync::{Arc, OnceLock};

use slip_digest::spelling::{HeadObligation, Obligation};
use slip_exec::store::Store;
use slip_model::{Digest, FileRef, Overlay};

/// How the unit read one of its inputs (`slip_kiln::Unit::overlaid` for a
/// buffer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// A buffer the unit read through the overlay.
    Overlay,
    /// A buffer the unit read from the file system.
    Disk,
    /// A path the unit consulted without entering it (`__has_include`):
    /// Kiln gives it the overlay's bytes when the overlay replaces it.
    Consulted,
}

/// The overlay of a job and the blobs loaded so far for one observer.
#[derive(Debug)]
pub struct Loaded<'o> {
    overlay: &'o Overlay,
    id: Digest,
    /// The entries given so far, `(path, post-image bytes)`, sorted by
    /// path: what `ParseOptions::overlay` takes.
    entries: Vec<(&'o [u8], Arc<[u8]>)>,
    /// By index in the overlay's `files`: whether it is in `entries`.
    given: Vec<bool>,
    /// The bytes of the blobs loaded (the test of "no others").
    bytes: u64,
    /// The identity of each entry's file now, by identity; made by
    /// [`Loaded::index`], or else once, when an input's path is not an
    /// entry's.
    identities: OnceLock<HashMap<(u64, u64), usize>>,
    /// By index in the overlay's `files`: whether a regular file is at its
    /// path (links followed), as [`Loaded::index`] found it; all `true`
    /// until then.
    present: Vec<bool>,
}

/// The identity (device, inode) of the file at `path`, links followed.
pub(crate) fn identity(path: &[u8]) -> Option<(u64, u64)> {
    std::fs::metadata(std::ffi::OsStr::from_bytes(path)).ok().map(|m| (m.dev(), m.ino()))
}

impl<'o> Loaded<'o> {
    /// Nothing loaded yet. `id` is the overlay's content id (for messages).
    pub fn new(overlay: &'o Overlay, id: Digest) -> Loaded<'o> {
        Loaded {
            overlay,
            id,
            entries: Vec::new(),
            given: vec![false; overlay.files.len()],
            bytes: 0,
            identities: OnceLock::new(),
            present: vec![true; overlay.files.len()],
        }
    }

    /// Reads the identity of every entry's file, once per job and before
    /// anything is loaded (the module documentation): the index
    /// [`Loaded::entry_of`] uses, and which entries have no file now.
    ///
    /// # Errors
    ///
    /// Two entries are one file now (the same device and inode): the
    /// overlay gives it two post-images, a failure of the job naming both
    /// paths.
    pub fn index(&mut self) -> Result<(), String> {
        let mut index: HashMap<(u64, u64), usize> = HashMap::new();
        for (i, f) in self.overlay.files.iter().enumerate() {
            let meta = std::fs::metadata(std::ffi::OsStr::from_bytes(&f.path)).ok();
            self.present[i] = meta.as_ref().is_some_and(std::fs::Metadata::is_file);
            let Some(m) = meta else { continue };
            if let Some(&j) = index.get(&(m.dev(), m.ino())) {
                return Err(format!(
                    "the overlay {} names one file twice: {} and {} are the same file",
                    self.id,
                    crate::image::show_path(&self.overlay.files[j].path),
                    crate::image::show_path(&f.path)
                ));
            }
            index.insert((m.dev(), m.ino()), i);
        }
        // `index` runs once, first; an `entry_of` before it made the same
        // map, without the check.
        let _ = self.identities.set(index);
        Ok(())
    }

    /// Whether the entry at `i` had no regular file at its path when
    /// [`Loaded::index`] ran.
    pub fn is_gone(&self, i: usize) -> bool {
        !self.present[i]
    }

    /// The overlay.
    pub fn overlay(&self) -> &'o Overlay {
        self.overlay
    }

    /// Loads the blobs of the overlay files at `indices` (into the
    /// overlay's `files`) that are not loaded yet; returns how many it
    /// loaded.
    ///
    /// # Errors
    ///
    /// A failure of the run, never a shard (`spec/exec.md` §5.4): an index
    /// that is not the overlay's, a blob that cannot be read, is not in
    /// the store, does not hash to its name, or is not of the size the
    /// overlay gives.
    pub fn load_indices(
        &mut self,
        store: &Store,
        indices: &mut dyn Iterator<Item = usize>,
    ) -> Result<usize, String> {
        let mut n = 0;
        for i in indices {
            let Some(file) = self.overlay.files.get(i) else {
                return Err(format!("the overlay {} has no file {i}", self.id));
            };
            if self.given[i] {
                continue;
            }
            let blob = file.post.content;
            let path = store.blob_path(&blob);
            let bytes = store
                .read_blob(&blob)
                .map_err(|e| format!("cannot read the overlay's blob {blob}: {e}"))?
                .ok_or_else(|| {
                    format!(
                        "the blob {blob} of {} (overlay {}) is not in the store ({})",
                        crate::image::show_path(&file.path),
                        self.id,
                        path.display()
                    )
                })?;
            if bytes.len() as u64 != file.post.size {
                return Err(format!(
                    "the blob {} has {} bytes; the overlay {} gives {} for {}",
                    path.display(),
                    bytes.len(),
                    self.id,
                    file.post.size,
                    crate::image::show_path(&file.path)
                ));
            }
            self.bytes += bytes.len() as u64;
            self.given[i] = true;
            self.entries.push((&file.path, Arc::from(bytes)));
            n += 1;
        }
        if n > 0 {
            self.entries.sort_by(|a, b| a.0.cmp(b.0));
        }
        Ok(n)
    }

    /// Loads the blobs of the overlay files among `paths` (by path: those
    /// the overlay names) that are not loaded yet; returns how many it
    /// loaded. A path the overlay does not name is skipped, and so is an
    /// entry [`Loaded::index`] found gone.
    ///
    /// # Errors
    ///
    /// As [`Loaded::load_indices`].
    pub fn load(
        &mut self,
        store: &Store,
        paths: &mut dyn Iterator<Item = &[u8]>,
    ) -> Result<usize, String> {
        let indices: Vec<usize> =
            paths.filter_map(|p| self.overlay.find(p)).filter(|&i| self.present[i]).collect();
        self.load_indices(store, &mut indices.into_iter())
    }

    /// Every file of the overlay (the pre shard is not usable) but those
    /// [`Loaded::index`] found gone.
    ///
    /// # Errors
    ///
    /// As [`Loaded::load_indices`].
    pub fn load_all(&mut self, store: &Store) -> Result<usize, String> {
        let present: Vec<usize> =
            (0..self.overlay.files.len()).filter(|&i| self.present[i]).collect();
        self.load_indices(store, &mut present.into_iter())
    }

    /// The overlay file `path` is, by path or else by identity (the module
    /// documentation): its index in the overlay's `files`.
    pub fn entry_of(&self, path: &[u8]) -> Option<usize> {
        if let Some(i) = self.overlay.find(path) {
            return Some(i);
        }
        let id = identity(path)?;
        let index = self.identities.get_or_init(|| {
            self.overlay
                .files
                .iter()
                .enumerate()
                .filter_map(|(i, f)| identity(&f.path).map(|id| (id, i)))
                .collect()
        });
        index.get(&id).copied()
    }

    /// The path of the overlay entry that `path` is another name of: the
    /// entry `path` is by identity when the overlay does not name `path`.
    pub fn alias_of(&self, path: &[u8]) -> Option<&'o [u8]> {
        if self.overlay.find(path).is_some() {
            return None;
        }
        let overlay: &'o Overlay = self.overlay;
        self.entry_of(path).map(|i| overlay.files[i].path.as_slice())
    }

    /// The overlay files that a parse with `inputs` (each read as `read`
    /// says, parallel) read from the file system although the overlay
    /// names them, and that are not loaded: the files to give and parse
    /// again for. Ascending by index (by path), no two equal.
    pub fn missing(&self, inputs: &[FileRef], read: &[Read]) -> Vec<usize> {
        let mut out: Vec<usize> = inputs
            .iter()
            .zip(read)
            .filter(|(_, r)| **r != Read::Overlay)
            .filter_map(|(f, _)| self.entry_of(&f.path))
            .filter(|&i| !self.given[i])
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Guard O1's part that only the unit can answer (§5.3): the first
    /// input, in path order, that is an overlay file and was not read
    /// through the overlay: a buffer read from the file system, or a path
    /// consulted that is an overlay file not given (Kiln gives a consulted
    /// path the overlay's bytes when it is given).
    pub fn not_overlaid<'a>(&self, inputs: &'a [FileRef], read: &[Read]) -> Option<&'a [u8]> {
        inputs
            .iter()
            .zip(read)
            .find(|(f, r)| match r {
                Read::Overlay => false,
                Read::Disk => self.entry_of(&f.path).is_some(),
                Read::Consulted => self.entry_of(&f.path).is_some_and(|i| !self.given[i]),
            })
            .map(|(f, _)| f.path.as_slice())
    }

    /// The entries given so far, sorted by path, as
    /// `slip_kiln::ParseOptions::overlay` takes them.
    pub fn entries(&self) -> &[(&'o [u8], Arc<[u8]>)] {
        &self.entries
    }

    /// `slip_kiln::ParseOptions` with the entries given so far, and
    /// `written_refs`: the digest's ledger of written names reads Kiln's
    /// written-reference table (WP-156 fix round 3, L0), never `decl_extents`
    /// (WP-482; `overlay_walk` turns `decl_extents_only` on only when the
    /// overlay has spelling/head obligations).
    pub fn parse_options(&self) -> slip_kiln::ParseOptions<'_> {
        let mut options = slip_kiln::ParseOptions::default();
        options.overlay = &self.entries;
        options.written_refs = true;
        options
    }

    /// The obligations of the overlay files in `inputs` (by path, as the
    /// fold counts `seen`, `spec/verify.md` §10.4), as `check_spellings`
    /// takes them (the file by its subject path, which in the overlay form
    /// is the real path), with each one's index in the overlay's
    /// `spellings`. Ascending by index.
    ///
    /// # Errors
    ///
    /// An obligation whose bounds do not fit the checker's `u32` (a file of
    /// 4 GiB or more): a failure of the job, never an obligation dropped.
    pub fn obligations(&self, inputs: &[FileRef]) -> Result<(Vec<Obligation>, Vec<u64>), String> {
        let mut out = Vec::new();
        let mut indices = Vec::new();
        let mut files: Vec<usize> =
            inputs.iter().filter_map(|f| self.overlay.find(&f.path)).collect();
        files.sort_unstable();
        files.dedup();
        for file in files {
            for index in self.overlay.obligations_of(file) {
                let o = &self.overlay.spellings[index];
                let bound = |n: u64| {
                    u32::try_from(n).map_err(|_| {
                        format!("an obligation of the overlay {} ends past 4 GiB", self.id)
                    })
                };
                out.push(Obligation {
                    file: self.overlay.files[file].path.clone(),
                    lo: bound(o.lo)?,
                    hi: bound(o.hi)?,
                    key: o.key,
                });
                indices.push(index as u64);
            }
        }
        Ok((out, indices))
    }

    /// The head obligations of the overlay files in `inputs` (WP-385), as
    /// [`Loaded::obligations`] gives the spellings: as
    /// `check_spellings_and_heads` takes them, each with the obligation
    /// numbers of its members (after the `spellings`,
    /// `Overlay::head_bases`). Ascending by number.
    ///
    /// # Errors
    ///
    /// A head obligation whose end does not fit the checker's `u32`.
    pub fn heads(&self, inputs: &[FileRef]) -> Result<(Vec<HeadObligation>, Vec<u64>), String> {
        let mut out = Vec::new();
        let mut indices = Vec::new();
        let bases = self.overlay.head_bases();
        let mut files: Vec<usize> =
            inputs.iter().filter_map(|f| self.overlay.find(&f.path)).collect();
        files.sort_unstable();
        files.dedup();
        for file in files {
            for index in self.overlay.heads_of(file) {
                let h = &self.overlay.heads[index];
                let hi = u32::try_from(h.hi).map_err(|_| {
                    format!("a head obligation of the overlay {} ends past 4 GiB", self.id)
                })?;
                out.push(HeadObligation {
                    file: self.overlay.files[file].path.clone(),
                    hi,
                    members: h.members.iter().map(|m| (m.ident.clone(), m.key)).collect(),
                });
                indices.extend((0..h.members.len()).map(|m| (bases[index] + m) as u64));
            }
        }
        Ok((out, indices))
    }

    /// The bytes of the blobs loaded so far.
    pub fn bytes_loaded(&self) -> u64 {
        self.bytes
    }

    /// The number of overlay files loaded so far.
    pub fn files_loaded(&self) -> usize {
        self.entries.len()
    }
}

/// How `unit` read each of its inputs (parallel to `unit.inputs()`): a
/// buffer through the overlay or from the file system, as
/// `slip_kiln::Unit::overlaid` says, else a path consulted. A path that is
/// two buffers, one read from the file system, is read from it.
pub fn reads(unit: &slip_kiln::Unit<'_>) -> Vec<Read> {
    let inputs = unit.inputs();
    let mut read = vec![Read::Consulted; inputs.len()];
    for file in unit.sm().file_ids() {
        let Some(path) = unit.real_path(file) else { continue };
        let Ok(i) = inputs.binary_search_by(|f| f.path.as_slice().cmp(path)) else { continue };
        read[i] = match (read[i], unit.overlaid(file)) {
            (Read::Disk, _) | (_, false) => Read::Disk,
            (_, true) => Read::Overlay,
        };
    }
    read
}
