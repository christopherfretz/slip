//! Bounded-memory cross-observer ownership fold I/O (`spec/verify.md` §9.6;
//! work package WP-150 stage 3 and follow-up).
//!
//! Reads each distinct `OwnershipList` blob from [`Store::read_blob`] at most
//! once, fails closed on any missing, hash-mismatched, or malformed blob
//! (marking every observer that names it `failed` and excluding all of that
//! observer's lists from the fold), partitions entries by the join key's
//! leading bits into framed temporary files under `<store>/tmp/` (with
//! explicit end-of-part footers and record counts checked fail-closed on read),
//! sizes partition fan-out dynamically from the bytes written when using
//! [`OwnershipFolder::new`], and folds one partition at a time via the pure
//! [`slip_verify::ownership::fold_part`].
//!
//! Bounded-memory discipline (`docs/wp/WP-142.md`): what is held in memory and
//! on disk is measured in deterministic bytes in [`Peak`] (`meta_bytes`,
//! `part_bytes`, `spill_bytes`, `open_files`, `parts_used`, `distinct_lists`,
//! `bad_lists`), exposed as `verify.ownership.peak.*` counters via
//! [`Peak::counters`].

use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use slip_exec::store::{Store, StoreError};
use slip_model::ownership::{FixedAs, OwnershipList};
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, Shard};
use slip_verify::ownership::{
    FixedStreamEntry, MadeStreamEntry, OwnershipConflict, OwnershipFoldResult, UnkeyableEntry,
    UnkeyableKind, UnkeyableStreamEntry, fold_part,
};
use slip_verify::run::{MapShard, Report};

/// Default target on-disk bytes per partition (4 MiB) when
/// [`OwnershipFolder::new`] sizes partition fan-out from the bytes written.
pub const DEFAULT_TARGET_PART_BYTES: u64 = 4 * 1024 * 1024;

/// Maximum fan-out (partitions per split level, power of two).
pub const MAX_PARTS: usize = 256;

/// Explicit end-of-part footer magic written after a zero-length record marker:
/// `[0u32 LE][PART_FOOTER_MAGIC: 8 bytes][record_count: u64 LE]`.
const PART_FOOTER_MAGIC: [u8; 8] = *b"SLIPOF01";
const PART_FOOTER_LEN: u64 = 4 + 8 + 8;

const TAG_MADE_BY_KEY: u8 = 0;
const TAG_MADE_BY_POST: u8 = 1;
const TAG_FIXED_T: u8 = 2;
const TAG_FIXED_M: u8 = 3;
const TAG_UNKEYABLE_MADE: u8 = 4;
const TAG_UNKEYABLE_FIXED: u8 = 5;

static NEXT_FOLD_ID: AtomicU64 = AtomicU64::new(0);

/// Power-of-two partition count in `1..=MAX_PARTS` sized from `bytes` written
/// and `target_part_bytes`.
pub fn parts_for_bytes(bytes: u64, target_part_bytes: u64) -> usize {
    if target_part_bytes == 0 {
        return MAX_PARTS;
    }
    if bytes <= target_part_bytes {
        return 1;
    }
    let needed = bytes.div_ceil(target_part_bytes);
    let capped = usize::try_from(needed).unwrap_or(MAX_PARTS).min(MAX_PARTS);
    capped.next_power_of_two().min(MAX_PARTS)
}

/// Extracts `bits` bits (in `1..=8`) starting at MSB bit offset `bit_offset`
/// (`0..256`) of `key`, preserving global lexicographic `Digest` order.
fn key_slice(key: &Digest, bit_offset: usize, bits: usize) -> usize {
    debug_assert!((1..=8).contains(&bits));
    debug_assert!(bit_offset < 256);
    let byte_idx = bit_offset / 8;
    let bit_in_byte = bit_offset % 8;
    let hi = u16::from(key.0[byte_idx]);
    let lo = u16::from(key.0.get(byte_idx + 1).copied().unwrap_or(0));
    let word = (hi << 8) | lo;
    usize::from((word << bit_in_byte) >> (16 - bits))
}

/// Exact high-water memory and disk usage of [`OwnershipFolder`]
/// (`spec/verify.md` §9.6; `docs/wp/WP-142.md`).
///
/// Memory terms are measured in deterministic **bytes** (not entries), so
/// callers and reports can track the bounded-memory budget independently of
/// allocator slack ([`Peak::counters`]).
#[must_use = "report ownership fold peak counters"]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Peak {
    /// Distinct valid `OwnershipList` blob ids read from the store.
    pub distinct_lists: u64,
    /// Distinct invalid/missing blob ids encountered.
    pub bad_lists: u64,
    /// Peak bytes held in the in-memory blob metadata tables
    /// (`good_blobs`, `list_meta`, and `bad_blobs`).
    pub meta_bytes: u64,
    /// Peak open partition files held simultaneously.
    pub open_files: u64,
    /// Peak bytes held in memory for a single decoded partition during fold
    /// (structs plus heap path/name payloads of all five streams).
    pub part_bytes: u64,
    /// Number of non-empty leaf partitions folded.
    pub parts_used: u64,
    /// Total bytes spilled to temporary partition files on disk (including
    /// framing and end-of-part footers).
    pub spill_bytes: u64,
}

impl Peak {
    /// The counters by name, in ascending name order (`spec/verify.md` §9.6,
    /// matching `reduce.peak.*` in `docs/wp/WP-142.md`).
    pub fn counters(&self) -> [(&'static str, u64); 7] {
        [
            ("verify.ownership.peak.bad_lists", self.bad_lists),
            ("verify.ownership.peak.distinct_lists", self.distinct_lists),
            ("verify.ownership.peak.meta_bytes", self.meta_bytes),
            ("verify.ownership.peak.open_files", self.open_files),
            ("verify.ownership.peak.part_bytes", self.part_bytes),
            ("verify.ownership.peak.parts_used", self.parts_used),
            ("verify.ownership.peak.spill_bytes", self.spill_bytes),
        ]
    }
}

#[derive(Clone, Copy, Debug)]
struct ListMeta {
    /// Least plan position among folded observers naming this blob id.
    first: u64,
    /// Number of folded observers (`verified` or `mismatch`) naming this blob.
    observers: u64,
}

struct PartWriter {
    path: PathBuf,
    writer: BufWriter<File>,
    records: u64,
    bytes: u64,
    first_key: Option<Digest>,
    all_same_key: bool,
}

struct ClosedPart {
    path: PathBuf,
    records: u64,
    bytes: u64,
    all_same_key: bool,
}

impl PartWriter {
    fn create(path: PathBuf) -> Result<Self, String> {
        let file =
            File::create(&path).map_err(|e| format!("cannot create {}: {e}", path.display()))?;
        Ok(PartWriter {
            path,
            writer: BufWriter::new(file),
            records: 0,
            bytes: 0,
            first_key: None,
            all_same_key: true,
        })
    }

    fn write_record(&mut self, key: Digest, payload: &[u8]) -> Result<u64, String> {
        if payload.is_empty() {
            return Err("ownership fold record cannot be empty".to_owned());
        }
        let len = u32::try_from(payload.len())
            .map_err(|_| "ownership fold record exceeds u32::MAX bytes".to_owned())?;
        self.writer
            .write_all(&len.to_le_bytes())
            .and_then(|()| self.writer.write_all(payload))
            .map_err(|e| format!("cannot write {}: {e}", self.path.display()))?;
        match self.first_key {
            None => self.first_key = Some(key),
            Some(first) if first != key => self.all_same_key = false,
            Some(_) => {}
        }
        let written = 4 + payload.len() as u64;
        self.records += 1;
        self.bytes += written;
        Ok(written)
    }

    fn close(mut self) -> Result<ClosedPart, String> {
        self.writer
            .write_all(&0u32.to_le_bytes())
            .and_then(|()| self.writer.write_all(&PART_FOOTER_MAGIC))
            .and_then(|()| self.writer.write_all(&self.records.to_le_bytes()))
            .and_then(|()| self.writer.flush())
            .map_err(|e| format!("cannot flush {}: {e}", self.path.display()))?;
        Ok(ClosedPart {
            path: self.path,
            records: self.records,
            bytes: self.bytes + PART_FOOTER_LEN,
            all_same_key: self.all_same_key,
        })
    }
}

struct FoldAccum {
    limit: usize,
    total_conflicts: u64,
    conflicts: Vec<OwnershipConflict>,
    total_unkeyable: u64,
    unkeyable: Vec<UnkeyableEntry>,
}

/// Bounded-memory coordinator for the cross-observer ownership fold.
pub struct OwnershipFolder<'a> {
    store: &'a Store,
    /// Initial partition count (power of two in `1..=MAX_PARTS`).
    parts: usize,
    /// Initial key prefix bits used (`parts.trailing_zeros()`).
    initial_bits: usize,
    /// Target on-disk bytes per partition; oversized partitions are split in
    /// `finish` sized by [`parts_for_bytes`]. `u64::MAX` disables splitting
    /// (used by [`Self::with_parts`]).
    target_part_bytes: u64,
    /// Temporary directory under `<store>/tmp/<pid>.d/ownership-fold-<id>`,
    /// created lazily on the first entry written and removed on drop.
    temp_dir: Option<PathBuf>,
    /// Monotonic counter for unique temporary partition filenames.
    next_file_seq: u64,
    /// Distinct valid blob id -> dense index into `list_meta`.
    good_blobs: HashMap<Digest, u32>,
    /// Distinct bad blob id -> failure reason (missing, hash mismatch, decode error).
    bad_blobs: HashMap<Digest, String>,
    /// Deterministic byte count of `bad_blobs` entries.
    bad_blobs_bytes: u64,
    /// Per distinct valid blob: `(first_plan_position, folded_observer_count)`.
    list_meta: Vec<ListMeta>,
    /// Lazily opened initial partition writers, indexed `0..parts`.
    writers: Vec<Option<PartWriter>>,
    /// Currently open writer count.
    open_now: u64,
    /// Number of folded observers (`verified` or `mismatch` with valid blobs).
    folded_observers: u64,
    peak: Peak,
}

impl std::fmt::Debug for OwnershipFolder<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OwnershipFolder")
            .field("parts", &self.parts)
            .field("target_part_bytes", &self.target_part_bytes)
            .field("temp_dir", &self.temp_dir)
            .field("good_blobs", &self.good_blobs.len())
            .field("bad_blobs", &self.bad_blobs.len())
            .field("open_now", &self.open_now)
            .field("folded_observers", &self.folded_observers)
            .field("peak", &self.peak)
            .finish_non_exhaustive()
    }
}

impl Drop for OwnershipFolder<'_> {
    fn drop(&mut self) {
        for w in &mut self.writers {
            w.take();
        }
        if let Some(dir) = self.temp_dir.take() {
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

impl<'a> OwnershipFolder<'a> {
    /// Creates a new folder under `store`'s scratch directory that sizes its
    /// partition count dynamically from the bytes written using
    /// [`DEFAULT_TARGET_PART_BYTES`].
    pub fn new(store: &'a Store) -> Self {
        Self::with_target_part_bytes(store, DEFAULT_TARGET_PART_BYTES)
    }

    /// Creates a new folder that sizes its partition count dynamically from
    /// the bytes written, aiming for at most `target_part_bytes` on disk per
    /// folded partition.
    ///
    /// # Panics
    ///
    /// If `target_part_bytes == 0`.
    pub fn with_target_part_bytes(store: &'a Store, target_part_bytes: u64) -> Self {
        assert!(target_part_bytes > 0, "ownership fold target_part_bytes must be > 0");
        Self::new_inner(store, 1, target_part_bytes)
    }

    /// Creates a new folder with a fixed `parts` partition count (must be a
    /// power of two in `1..=256`).
    ///
    /// # Panics
    ///
    /// If `parts` is not a power of two in `1..=256`.
    pub fn with_parts(store: &'a Store, parts: usize) -> Self {
        assert!(
            (1..=MAX_PARTS).contains(&parts) && parts.is_power_of_two(),
            "ownership fold parts must be a power of two in 1..={MAX_PARTS}, got {parts}"
        );
        Self::new_inner(store, parts, u64::MAX)
    }

    fn new_inner(store: &'a Store, parts: usize, target_part_bytes: u64) -> Self {
        let initial_bits = parts.trailing_zeros() as usize;
        let mut writers = Vec::with_capacity(parts);
        writers.resize_with(parts, || None);
        OwnershipFolder {
            store,
            parts,
            initial_bits,
            target_part_bytes,
            temp_dir: None,
            next_file_seq: 0,
            good_blobs: HashMap::new(),
            bad_blobs: HashMap::new(),
            bad_blobs_bytes: 0,
            list_meta: Vec::new(),
            writers,
            open_now: 0,
            folded_observers: 0,
            peak: Peak::default(),
        }
    }

    fn update_meta_bytes(&mut self) {
        let good = self.good_blobs.len() as u64 * (size_of::<Digest>() + size_of::<u32>()) as u64;
        let meta = self.list_meta.len() as u64 * size_of::<ListMeta>() as u64;
        let total = good + meta + self.bad_blobs_bytes;
        self.peak.meta_bytes = self.peak.meta_bytes.max(total);
    }

    fn record_bad_blob(&mut self, blob_id: Digest, msg: String) -> String {
        self.bad_blobs_bytes += (size_of::<Digest>() + size_of::<String>() + msg.len()) as u64;
        self.bad_blobs.insert(blob_id, msg.clone());
        self.peak.bad_lists = self.bad_blobs.len() as u64;
        self.update_meta_bytes();
        msg
    }

    /// Initial partition index for `key` (in global key-ascending order).
    fn part_of(&self, key: &Digest) -> usize {
        if self.initial_bits == 0 { 0 } else { key_slice(key, 0, self.initial_bits) }
    }

    fn ensure_temp_dir(&mut self) -> Result<PathBuf, String> {
        if let Some(d) = &self.temp_dir {
            return Ok(d.clone());
        }
        let scratch =
            self.store.scratch_dir().map_err(|e| format!("ownership fold scratch dir: {e}"))?;
        let id = NEXT_FOLD_ID.fetch_add(1, Ordering::Relaxed);
        let dir = scratch.join(format!("ownership-fold-{id}"));
        fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        self.temp_dir = Some(dir.clone());
        Ok(dir)
    }

    fn next_part_path(&mut self, dir: &Path) -> PathBuf {
        let seq = self.next_file_seq;
        self.next_file_seq += 1;
        dir.join(format!("part-{seq:06}.bin"))
    }

    fn write_record(&mut self, part: usize, key: Digest, payload: &[u8]) -> Result<(), String> {
        if self.writers[part].is_none() {
            let dir = self.ensure_temp_dir()?;
            let path = self.next_part_path(&dir);
            let pw = PartWriter::create(path)?;
            self.writers[part] = Some(pw);
            self.open_now += 1;
            self.peak.open_files = self.peak.open_files.max(self.open_now);
        }
        let w = self.writers[part].as_mut().expect("writer just opened");
        let written = w.write_record(key, payload)?;
        self.peak.spill_bytes += written;
        Ok(())
    }

    /// Reads, verifies, and partitions `blob_id` on first sight. Returns
    /// `Ok(Ok(list_id))` if the blob is valid, `Ok(Err(reason))` if the blob is
    /// missing / hash-mismatched / undecodable (fail-closed observer failure),
    /// or `Err(io_err)` on a fatal temporary-file I/O error.
    fn ensure_blob(&mut self, blob_id: &Digest) -> Result<Result<u32, String>, String> {
        if let Some(&list_id) = self.good_blobs.get(blob_id) {
            return Ok(Ok(list_id));
        }
        if let Some(reason) = self.bad_blobs.get(blob_id) {
            return Ok(Err(reason.clone()));
        }
        let bytes = match self.store.read_blob(blob_id) {
            Ok(Some(b)) => b,
            Ok(None) => {
                let msg = format!("ownership list {blob_id} is missing from the store");
                return Ok(Err(self.record_bad_blob(*blob_id, msg)));
            }
            Err(StoreError::Invalid(why)) => {
                let msg = format!("ownership list {blob_id}: {why}");
                return Ok(Err(self.record_bad_blob(*blob_id, msg)));
            }
            Err(e) => {
                let msg = format!("cannot read ownership list {blob_id}: {e}");
                return Ok(Err(self.record_bad_blob(*blob_id, msg)));
            }
        };
        let list = match OwnershipList::from_bytes(&bytes) {
            Ok(l) => l,
            Err(e) => {
                let msg = format!("ownership list {blob_id} does not decode: {e}");
                return Ok(Err(self.record_bad_blob(*blob_id, msg)));
            }
        };
        let list_id = u32::try_from(self.list_meta.len())
            .map_err(|_| "more than u32::MAX distinct ownership lists".to_owned())?;
        self.list_meta.push(ListMeta { first: u64::MAX, observers: 0 });
        self.good_blobs.insert(*blob_id, list_id);
        self.peak.distinct_lists = self.list_meta.len() as u64;
        self.update_meta_bytes();
        self.partition_list(list_id, &list)?;
        Ok(Ok(list_id))
    }

    fn partition_list(&mut self, list_id: u32, list: &OwnershipList) -> Result<(), String> {
        let mut seen_made_key: BTreeSet<Digest> = BTreeSet::new();
        let mut seen_made_post: BTreeSet<Digest> = BTreeSet::new();
        let mut seen_unkeyable_made: BTreeSet<Digest> = BTreeSet::new();

        for m in &list.made {
            if seen_made_key.insert(m.key) {
                let mut enc = Encoder::new();
                enc.u8(TAG_MADE_BY_KEY)
                    .digest(&m.key)
                    .uv(u64::from(list_id))
                    .uv(m.rule)
                    .uv(m.line)
                    .uv(m.column)
                    .bytes(&list.file);
                let part = self.part_of(&m.key);
                self.write_record(part, m.key, enc.as_bytes())?;
            }
            match m.post {
                Some(post) => {
                    if seen_made_post.insert(post) {
                        let mut enc = Encoder::new();
                        enc.u8(TAG_MADE_BY_POST)
                            .digest(&post)
                            .uv(u64::from(list_id))
                            .digest(&m.key)
                            .uv(m.rule)
                            .uv(m.line)
                            .uv(m.column)
                            .bytes(&list.file);
                        let part = self.part_of(&post);
                        self.write_record(part, post, enc.as_bytes())?;
                    }
                }
                None => {
                    if seen_unkeyable_made.insert(m.key) {
                        let mut enc = Encoder::new();
                        enc.u8(TAG_UNKEYABLE_MADE)
                            .digest(&m.key)
                            .uv(u64::from(list_id))
                            .uv(m.rule)
                            .uv(m.line)
                            .uv(m.column)
                            .bytes(&list.file);
                        let part = self.part_of(&m.key);
                        self.write_record(part, m.key, enc.as_bytes())?;
                    }
                }
            }
        }
        for f in &list.fixed {
            let tag = match f.as_ {
                FixedAs::T => TAG_FIXED_T,
                FixedAs::M => TAG_FIXED_M,
                FixedAs::Unkeyable => TAG_UNKEYABLE_FIXED,
            };
            let mut enc = Encoder::new();
            enc.u8(tag)
                .digest(&f.key)
                .uv(u64::from(list_id))
                .uv(f.line)
                .uv(f.column)
                .bytes(&list.file)
                .bytes(&list.through)
                .str(&f.name);
            let part = self.part_of(&f.key);
            self.write_record(part, f.key, enc.as_bytes())?;
        }
        Ok(())
    }

    /// Processes one selected observer at `position`, adding it to `report` and
    /// recording its ownership lists if it is an accepted `ok` shard of this
    /// run (`spec/verify.md` §9.3, §9.6).
    ///
    /// If any `OwnershipList` blob named by an accepted `ok` shard is missing,
    /// fails its hash check, or fails to decode, the observer is added to
    /// `report` as `Failed` (via [`Report::add_failed_at`]) and NONE of its
    /// lists are folded.
    ///
    /// # Errors
    ///
    /// Fatal temporary-file I/O error while partitioning.
    pub fn add_observer(
        &mut self,
        report: &mut Report,
        position: u64,
        observer: &Digest,
        main: &[u8],
        verify: Option<&Shard>,
        map: Option<MapShard>,
    ) -> Result<(), String> {
        self.add_observer_with_pre(report, position, observer, main, verify, map, None)
    }

    /// [`OwnershipFolder::add_observer`] with `pre`, the observer's map
    /// shard of the pre round as read for `map`, when the caller asks for
    /// Rule U (`spec/verify.md` §5.5): the report is given the observer by
    /// [`Report::add_unchanged_with_job_at`]. The ownership lists are
    /// folded exactly as without it.
    ///
    /// # Errors
    ///
    /// As [`OwnershipFolder::add_observer`].
    #[allow(clippy::too_many_arguments)]
    pub fn add_observer_with_pre(
        &mut self,
        report: &mut Report,
        position: u64,
        observer: &Digest,
        main: &[u8],
        verify: Option<&Shard>,
        map: Option<MapShard>,
        pre: Option<&Shard>,
    ) -> Result<(), String> {
        let add = |report: &mut Report| match pre {
            Some(pre) => {
                report.add_unchanged_with_job_at(position, observer, main, verify, map, pre);
            }
            None => report.add_at(position, observer, main, verify, map),
        };
        // The skipped includes its walk named, whatever becomes of its lists.
        if let Some(shard) = verify {
            match crate::migrate_run::pending::skipped_includes(self.store, shard.pending_sites) {
                Ok(said) => {
                    let pending = shard.ownership_pending.is_some();
                    report.add_skipped_includes(position, main, &said, pending);
                }
                Err(reason) => {
                    report.add_failed_at(position, observer, main, reason);
                    return Ok(());
                }
            }
        }
        let Some(will_fold) = report.preview_ownership(observer, verify, map) else {
            add(report);
            return Ok(());
        };
        let ids = verify
            .and_then(|s| s.ownership.as_deref())
            .expect("preview_ownership returned Some only with section 35 present");
        let mut resolved: Vec<u32> = Vec::with_capacity(ids.len());
        let mut bad_reason: Option<String> = None;
        for id in ids {
            match self.ensure_blob(id)? {
                Ok(list_id) => resolved.push(list_id),
                Err(why) => {
                    if bad_reason.is_none() {
                        bad_reason = Some(why);
                    }
                }
            }
        }
        if let Some(reason) = bad_reason {
            if let Some(shard) = verify {
                report.record_residue_inputs(observer, shard);
            }
            report.add_failed_at(position, observer, main, reason);
            return Ok(());
        }
        add(report);
        if will_fold {
            self.folded_observers += 1;
            for list_id in resolved {
                let m = &mut self.list_meta[list_id as usize];
                m.first = m.first.min(position);
                m.observers += 1;
            }
        }
        Ok(())
    }

    /// Splits an oversized partition file into `sub_parts` child partition
    /// files on key bits `[bit_offset..bit_offset + sub_bits)`, verifying the
    /// parent's fail-closed framing as it streams and deleting the parent file
    /// once split.
    fn split_part(
        &mut self,
        dir: &Path,
        parent: &ClosedPart,
        bit_offset: usize,
        sub_bits: usize,
    ) -> Result<Vec<ClosedPart>, String> {
        let sub_parts = 1usize << sub_bits;
        let mut children: Vec<Option<PartWriter>> = Vec::with_capacity(sub_parts);
        children.resize_with(sub_parts, || None);
        let mut open_children: u64 = 0;

        read_framed_part(&parent.path, parent.records, |payload| {
            if payload.len() < 33 {
                return Err("corrupt partition record: shorter than tag + digest".to_owned());
            }
            let key =
                Digest(payload[1..33].try_into().expect("slice length checked to be at least 33"));
            let idx = key_slice(&key, bit_offset, sub_bits);
            if children[idx].is_none() {
                let path = self.next_part_path(dir);
                children[idx] = Some(PartWriter::create(path)?);
                open_children += 1;
                // 1 open parent reader + `open_children` open writers.
                self.peak.open_files = self.peak.open_files.max(1 + open_children);
            }
            let w = children[idx].as_mut().expect("child writer just opened");
            let written = w.write_record(key, payload)?;
            self.peak.spill_bytes += written;
            Ok(())
        })?;

        let _ = fs::remove_file(&parent.path);

        let mut closed = Vec::new();
        for w in children.into_iter().flatten() {
            closed.push(w.close()?);
            self.peak.spill_bytes += PART_FOOTER_LEN;
        }
        Ok(closed)
    }

    /// Folds `part` directly if within `target_part_bytes` (or unsplittable),
    /// otherwise splits it on the next key bits sized by [`parts_for_bytes`]
    /// and folds each child in global key-ascending order.
    fn fold_or_split_part(
        &mut self,
        dir: &Path,
        part: &ClosedPart,
        bit_offset: usize,
        accum: &mut FoldAccum,
        main_of: &dyn Fn(u64) -> Vec<u8>,
    ) -> Result<(), String> {
        if part.bytes > self.target_part_bytes && !part.all_same_key && bit_offset < 256 {
            let wanted = parts_for_bytes(part.bytes, self.target_part_bytes).max(2);
            let sub_bits = (wanted.trailing_zeros() as usize).min(256 - bit_offset);
            if sub_bits >= 1 {
                let children = self.split_part(dir, part, bit_offset, sub_bits)?;
                for child in &children {
                    self.fold_or_split_part(dir, child, bit_offset + sub_bits, accum, main_of)?;
                }
                return Ok(());
            }
        }

        self.peak.open_files = self.peak.open_files.max(1);
        self.peak.parts_used += 1;

        let mut streams = read_part(&part.path, part.records, &self.list_meta)?;
        let _ = fs::remove_file(&part.path);

        self.peak.part_bytes = self.peak.part_bytes.max(streams.bytes());

        streams.made_by_key.sort_by_key(|e| e.join_key);
        streams.made_by_post.sort_by_key(|e| e.join_key);
        streams.fixed_t.sort_by_key(|e| e.key);
        streams.fixed_m.sort_by_key(|e| e.key);
        streams.unkeyable.sort_by_key(|e| (e.key, e.kind));

        let (part_conflicts, part_unkeyable) = fold_part(
            &streams.made_by_key,
            &streams.made_by_post,
            &streams.fixed_t,
            &streams.fixed_m,
            &streams.unkeyable,
            self.folded_observers,
            main_of,
        );
        accum.total_conflicts = accum.total_conflicts.saturating_add(part_conflicts.len() as u64);
        if accum.conflicts.len() < accum.limit {
            let take = accum.limit - accum.conflicts.len();
            accum.conflicts.extend(part_conflicts.into_iter().take(take));
        }
        accum.total_unkeyable = accum.total_unkeyable.saturating_add(part_unkeyable.len() as u64);
        if accum.unkeyable.len() < accum.limit {
            let take = accum.limit - accum.unkeyable.len();
            accum.unkeyable.extend(part_unkeyable.into_iter().take(take));
        }
        Ok(())
    }

    /// Runs the per-partition sort and pure fold (`slip_verify::ownership::fold_part`),
    /// attaches the [`OwnershipFoldResult`] to `report` (when `report.has_rules()`),
    /// removes all temporary partition files, and returns the exact [`Peak`]
    /// byte/file counts.
    ///
    /// # Errors
    ///
    /// Fatal temporary-file I/O error or fail-closed partition corruption error
    /// while flushing, splitting, or reading partitions.
    pub fn finish(
        mut self,
        report: &mut Report,
        limit: usize,
        main_of: &dyn Fn(u64) -> Vec<u8>,
    ) -> Result<Peak, String> {
        // Write explicit end-of-part footers, flush, and close every open
        // partition writer before reading.
        let mut written_parts: Vec<ClosedPart> = Vec::new();
        for slot in &mut self.writers {
            if let Some(w) = slot.take() {
                written_parts.push(w.close()?);
                self.peak.spill_bytes += PART_FOOTER_LEN;
                self.open_now -= 1;
            }
        }
        if !report.has_rules() {
            return Ok(self.peak);
        }

        let mut accum = FoldAccum {
            limit,
            total_conflicts: 0,
            conflicts: Vec::new(),
            total_unkeyable: 0,
            unkeyable: Vec::new(),
        };

        if let Some(dir) = self.temp_dir.clone() {
            let initial_bits = self.initial_bits;
            for part in &written_parts {
                self.fold_or_split_part(&dir, part, initial_bits, &mut accum, main_of)?;
            }
        }

        report.set_ownership(OwnershipFoldResult {
            folded_observers: self.folded_observers,
            total_conflicts: accum.total_conflicts,
            conflicts: accum.conflicts,
            total_unkeyable: accum.total_unkeyable,
            unkeyable: accum.unkeyable,
        });

        let peak = self.peak;
        if let Some(dir) = self.temp_dir.take() {
            let _ = fs::remove_dir_all(&dir);
        }
        Ok(peak)
    }
}

#[derive(Default)]
struct PartStreams {
    made_by_key: Vec<MadeStreamEntry>,
    made_by_post: Vec<MadeStreamEntry>,
    fixed_t: Vec<FixedStreamEntry>,
    fixed_m: Vec<FixedStreamEntry>,
    unkeyable: Vec<UnkeyableStreamEntry>,
}

impl PartStreams {
    /// Deterministic byte size of all decoded stream entries held in memory
    /// for this partition (struct footprints plus heap path/name byte lengths,
    /// independent of allocator capacity slack).
    fn bytes(&self) -> u64 {
        let made = |s: &[MadeStreamEntry]| -> u64 {
            s.iter().map(|e| (size_of::<MadeStreamEntry>() + e.file.len()) as u64).sum()
        };
        let fixed = |s: &[FixedStreamEntry]| -> u64 {
            s.iter()
                .map(|e| {
                    (size_of::<FixedStreamEntry>() + e.file.len() + e.through.len() + e.name.len())
                        as u64
                })
                .sum()
        };
        let unkeyable: u64 = self
            .unkeyable
            .iter()
            .map(|e| {
                (size_of::<UnkeyableStreamEntry>() + e.file.len() + e.through.len() + e.name.len())
                    as u64
            })
            .sum();
        made(&self.made_by_key)
            + made(&self.made_by_post)
            + fixed(&self.fixed_t)
            + fixed(&self.fixed_m)
            + unkeyable
    }
}

/// Fail-closed reader for a framed partition file: requires an explicit
/// zero-length end-of-part footer carrying [`PART_FOOTER_MAGIC`] and a record
/// count matching both the records read and `expected_records`, with no
/// trailing garbage bytes after the footer.
fn read_framed_part(
    path: &Path,
    expected_records: u64,
    mut on_record: impl FnMut(&[u8]) -> Result<(), String>,
) -> Result<(), String> {
    let file = File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let file_len =
        file.metadata().map_err(|e| format!("cannot stat {}: {e}", path.display()))?.len();
    let mut reader = BufReader::new(file);
    let mut len_buf = [0u8; 4];
    let mut buf = Vec::new();
    let mut records_read: u64 = 0;

    loop {
        reader.read_exact(&mut len_buf).map_err(|e| {
            format!(
                "truncated ownership fold partition {} (missing end-of-part footer): {e}",
                path.display()
            )
        })?;
        let len = u32::from_le_bytes(len_buf);
        if len == 0 {
            let mut magic = [0u8; 8];
            reader
                .read_exact(&mut magic)
                .map_err(|e| format!("truncated end-of-part footer in {}: {e}", path.display()))?;
            if magic != PART_FOOTER_MAGIC {
                return Err(format!("corrupt end-of-part footer magic in {}", path.display()));
            }
            let mut count_buf = [0u8; 8];
            reader.read_exact(&mut count_buf).map_err(|e| {
                format!("truncated end-of-part record count in {}: {e}", path.display())
            })?;
            let footer_count = u64::from_le_bytes(count_buf);
            if records_read != footer_count {
                return Err(format!(
                    "corrupt ownership fold partition {}: read {records_read} record(s), footer says {footer_count}",
                    path.display()
                ));
            }
            if records_read != expected_records {
                return Err(format!(
                    "corrupt ownership fold partition {}: read {records_read} record(s), expected {expected_records}",
                    path.display()
                ));
            }
            let mut trailing = [0u8; 1];
            let extra = reader
                .read(&mut trailing)
                .map_err(|e| format!("cannot check end of {}: {e}", path.display()))?;
            if extra != 0 {
                return Err(format!(
                    "corrupt ownership fold partition {}: trailing bytes after end-of-part footer",
                    path.display()
                ));
            }
            return Ok(());
        }
        if u64::from(len) > file_len {
            return Err(format!(
                "truncated record in {}: length {len} exceeds file size {file_len}",
                path.display()
            ));
        }
        buf.resize(len as usize, 0);
        reader
            .read_exact(&mut buf)
            .map_err(|e| format!("truncated record in {}: {e}", path.display()))?;
        on_record(&buf)?;
        records_read += 1;
    }
}

fn read_part(
    path: &Path,
    expected_records: u64,
    list_meta: &[ListMeta],
) -> Result<PartStreams, String> {
    let mut out = PartStreams::default();
    read_framed_part(path, expected_records, |buf| decode_record(buf, list_meta, &mut out))?;
    Ok(out)
}

fn decode_record(buf: &[u8], list_meta: &[ListMeta], out: &mut PartStreams) -> Result<(), String> {
    fn bad(e: impl std::fmt::Display) -> String {
        format!("corrupt partition record: {e}")
    }
    let mut d = Decoder::new(buf);
    let tag = d.u8().map_err(bad)?;
    let key = d.digest().map_err(bad)?;
    let list_id = usize::try_from(d.uv().map_err(bad)?).map_err(bad)?;
    let meta = *list_meta.get(list_id).ok_or_else(|| {
        format!(
            "corrupt partition record: list id {list_id} out of range (have {})",
            list_meta.len()
        )
    })?;
    if meta.observers == 0 {
        return Ok(());
    }
    match tag {
        TAG_MADE_BY_KEY | TAG_MADE_BY_POST => {
            let entry = MadeStreamEntry {
                made_key: if tag == TAG_MADE_BY_POST { d.digest().map_err(bad)? } else { key },
                join_key: key,
                rule: d.uv().map_err(bad)?,
                line: d.uv().map_err(bad)?,
                column: d.uv().map_err(bad)?,
                file: d.bytes().map_err(bad)?.to_vec(),
                first: meta.first,
                observers: meta.observers,
            };
            d.finish().map_err(bad)?;
            if tag == TAG_MADE_BY_KEY {
                out.made_by_key.push(entry);
            } else {
                out.made_by_post.push(entry);
            }
        }
        TAG_FIXED_T | TAG_FIXED_M => {
            let entry = FixedStreamEntry {
                key,
                line: d.uv().map_err(bad)?,
                column: d.uv().map_err(bad)?,
                file: d.bytes().map_err(bad)?.to_vec(),
                through: d.bytes().map_err(bad)?.to_vec(),
                name: d.str().map_err(bad)?.to_owned(),
                first: meta.first,
                observers: meta.observers,
            };
            d.finish().map_err(bad)?;
            if tag == TAG_FIXED_T {
                out.fixed_t.push(entry);
            } else {
                out.fixed_m.push(entry);
            }
        }
        TAG_UNKEYABLE_MADE => {
            let rule = d.uv().map_err(bad)?;
            let line = d.uv().map_err(bad)?;
            let column = d.uv().map_err(bad)?;
            let file = d.bytes().map_err(bad)?.to_vec();
            d.finish().map_err(bad)?;
            out.unkeyable.push(UnkeyableStreamEntry {
                key,
                kind: UnkeyableKind::Made,
                file,
                through: Vec::new(),
                rule: Some(rule),
                line,
                column,
                // `MadeEntry` in `OwnershipList` v2 intentionally carries no
                // name field; the line identifies the entity by key, file:line:col,
                // and rule.
                name: String::new(),
                first: meta.first,
                observers: meta.observers,
            });
        }
        TAG_UNKEYABLE_FIXED => {
            let line = d.uv().map_err(bad)?;
            let column = d.uv().map_err(bad)?;
            let file = d.bytes().map_err(bad)?.to_vec();
            let through = d.bytes().map_err(bad)?.to_vec();
            let name = d.str().map_err(bad)?.to_owned();
            d.finish().map_err(bad)?;
            out.unkeyable.push(UnkeyableStreamEntry {
                key,
                kind: UnkeyableKind::Fixed,
                file,
                through,
                rule: None,
                line,
                column,
                name,
                first: meta.first,
                observers: meta.observers,
            });
        }
        other => return Err(format!("unknown ownership partition record tag {other}")),
    }
    Ok(())
}

#[cfg(test)]
use crate::case_scratch;

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_dir(name: &str) -> case_scratch::Scratch {
        case_scratch::Scratch::in_test_root_or_temp(&format!("wp150-part-{name}")).unwrap()
    }

    fn made_record(key: Digest, list_id: u64, rule: u64, file: &[u8]) -> Vec<u8> {
        let mut enc = Encoder::new();
        enc.u8(TAG_MADE_BY_KEY).digest(&key).uv(list_id).uv(rule).uv(10).uv(5).bytes(file);
        enc.into_bytes()
    }

    #[test]
    fn read_part_fail_closed_on_truncation_and_trailing_bytes() {
        let dir = scratch_dir("framing");
        let path = dir.join("part.bin");
        let k1 = Digest([0x11; 32]);
        let k2 = Digest([0x22; 32]);
        let r1 = made_record(k1, 0, 0, b"/s/a.cpp");
        let r2 = made_record(k2, 0, 1, b"/s/b.cpp");

        let mut pw = PartWriter::create(path.clone()).unwrap();
        pw.write_record(k1, &r1).unwrap();
        pw.write_record(k2, &r2).unwrap();
        let closed = pw.close().unwrap();
        assert_eq!(closed.records, 2);

        let full = fs::read(&path).unwrap();
        let meta = [ListMeta { first: 0, observers: 1 }];

        // Baseline valid read succeeds.
        let ok = read_part(&path, 2, &meta).unwrap();
        assert_eq!(ok.made_by_key.len(), 2);

        // 1. Truncate at exact record boundary after record 1 (drops record 2 + footer) -> Err (kills R16).
        let rec1_end = 4 + r1.len();
        fs::write(&path, &full[..rec1_end]).unwrap();
        let err = read_part(&path, 2, &meta).err().expect("record-boundary truncation must fail");
        assert!(err.contains("truncated"), "{err}");
        // Even if caller expected 1 record, missing end-of-part footer still fails (kills R16)!
        let err = read_part(&path, 1, &meta)
            .err()
            .expect("missing footer after record 1 must fail even with expected_records=1");
        assert!(err.contains("truncated"), "{err}");

        // 2. Truncate right after record 2 (drops only the footer) -> Err (kills R16).
        let rec2_end = rec1_end + 4 + r2.len();
        fs::write(&path, &full[..rec2_end]).unwrap();
        let err =
            read_part(&path, 2, &meta).err().expect("missing footer after record 2 must fail");
        assert!(err.contains("truncated"), "{err}");

        // 3. Empty file (0 bytes) -> Err.
        fs::write(&path, b"").unwrap();
        assert!(read_part(&path, 0, &meta).is_err());

        // 4. Truncated mid-length-prefix (2 bytes into record 2's length) -> Err.
        fs::write(&path, &full[..rec1_end + 2]).unwrap();
        assert!(read_part(&path, 2, &meta).is_err());

        // 5. Truncated mid-record (halfway through record 2 payload) -> Err.
        fs::write(&path, &full[..rec1_end + 4 + r2.len() / 2]).unwrap();
        assert!(read_part(&path, 2, &meta).is_err());

        // 6. Truncated inside footer -> Err.
        fs::write(&path, &full[..full.len() - 4]).unwrap();
        assert!(read_part(&path, 2, &meta).is_err());

        // 7. Corrupted footer magic -> Err.
        let mut bad_magic = full.clone();
        bad_magic[rec2_end + 4] ^= 0xff;
        fs::write(&path, &bad_magic).unwrap();
        let err = read_part(&path, 2, &meta).err().expect("bad footer magic must fail");
        assert!(err.contains("magic"), "{err}");

        // 8. Corrupted footer record count -> Err.
        let mut bad_count = full.clone();
        let count_off = full.len() - 8;
        bad_count[count_off..].copy_from_slice(&1u64.to_le_bytes());
        fs::write(&path, &bad_count).unwrap();
        let err = read_part(&path, 2, &meta).err().expect("footer count mismatch must fail");
        assert!(err.contains("footer says"), "{err}");

        // 9. Expected record count mismatch -> Err.
        fs::write(&path, &full).unwrap();
        let err = read_part(&path, 3, &meta).err().expect("expected_records mismatch must fail");
        assert!(err.contains("expected 3"), "{err}");

        // 10. Trailing garbage byte after valid footer -> Err.
        let mut trailing = full.clone();
        trailing.push(0x42);
        fs::write(&path, &trailing).unwrap();
        let err = read_part(&path, 2, &meta).err().expect("trailing bytes after footer must fail");
        assert!(err.contains("trailing bytes"), "{err}");

        // 11. Trailing garbage byte inside a record -> Err.
        let mut bad_rec = r1.clone();
        bad_rec.push(0x99);
        let mut pw = PartWriter::create(path.clone()).unwrap();
        pw.write_record(k1, &bad_rec).unwrap();
        pw.close().unwrap();
        assert!(read_part(&path, 1, &meta).is_err(), "trailing byte inside record must fail");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_list_id_returns_error_not_panic() {
        let dir = scratch_dir("bad-list-id");
        let path = dir.join("part.bin");
        let k = Digest([0x55; 32]);
        let meta = [ListMeta { first: 0, observers: 1 }];

        for bad_id in [1u64, 9999u64] {
            let rec = made_record(k, bad_id, 0, b"/s/a.cpp");
            let mut pw = PartWriter::create(path.clone()).unwrap();
            pw.write_record(k, &rec).unwrap();
            pw.close().unwrap();

            let err = read_part(&path, 1, &meta)
                .err()
                .expect("out-of-range list_id must return Err, not panic");
            assert!(err.contains("out of range"), "{err}");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parts_for_bytes_and_key_slice_boundaries() {
        assert_eq!(parts_for_bytes(0, 4096), 1);
        assert_eq!(parts_for_bytes(4096, 4096), 1);
        assert_eq!(parts_for_bytes(4097, 4096), 2);
        assert_eq!(parts_for_bytes(10_000, 4096), 4);
        assert_eq!(parts_for_bytes(16 * 4096, 4096), 16);
        assert_eq!(parts_for_bytes(1000 * 4096, 4096), MAX_PARTS);

        let mut raw = [0u8; 32];
        raw[0] = 0b1011_0100;
        raw[1] = 0b0110_1001;
        raw[31] = 0b1101_0011;
        let d = Digest(raw);
        assert_eq!(key_slice(&d, 0, 2), 0b10);
        assert_eq!(key_slice(&d, 0, 6), 0b10_1101);
        assert_eq!(key_slice(&d, 6, 4), 0b00_01);
        assert_eq!(key_slice(&d, 0, 8), 0b1011_0100);
        assert_eq!(key_slice(&d, 252, 4), 0b0011);
        assert_eq!(key_slice(&d, 255, 1), 0b1);
    }
}
