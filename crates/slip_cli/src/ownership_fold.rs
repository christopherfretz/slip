//! Bounded-memory cross-observer ownership fold I/O (`spec/verify.md` §9.6;
//! work package WP-150 stage 3).
//!
//! Reads each distinct `OwnershipList` blob from [`Store::read_blob`] at most
//! once, fails closed on any missing, hash-mismatched, or malformed blob
//! (marking every observer that names it `failed` and excluding all of that
//! observer's lists from the fold), partitions entries by the join key's
//! leading bits into temporary files under `<store>/tmp/`, and folds one
//! partition at a time via the pure [`slip_verify::ownership::fold_part`].
//!
//! Bounded-memory discipline (`docs/wp/WP-142.md`): what is held in memory is
//! counted in [`Peak`] (`distinct_lists`, `bad_lists`, `open_files`,
//! `part_entries`, `parts_used`). Peak memory is bounded by the distinct blob
//! id metadata table plus one partition's entries at a time.

use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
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

/// Default partition count (power of two, `1..=256`): top 6 bits of the join
/// key's first byte, so partitions are in global key-ascending order and at
/// most 64 temporary files are open at once.
pub const DEFAULT_PARTS: usize = 64;

const TAG_MADE_BY_KEY: u8 = 0;
const TAG_MADE_BY_POST: u8 = 1;
const TAG_FIXED_T: u8 = 2;
const TAG_FIXED_M: u8 = 3;
const TAG_UNKEYABLE_MADE: u8 = 4;
const TAG_UNKEYABLE_FIXED: u8 = 5;

static NEXT_FOLD_ID: AtomicU64 = AtomicU64::new(0);

/// Exact high-water counts of what [`OwnershipFolder`] held in memory and on
/// disk (`docs/wp/WP-142.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Peak {
    /// Distinct valid `OwnershipList` blob ids read from the store.
    pub distinct_lists: usize,
    /// Distinct invalid/missing blob ids encountered.
    pub bad_lists: usize,
    /// Peak open partition writer files held simultaneously.
    pub open_files: usize,
    /// Peak stream entries held in memory for a single partition during fold.
    pub part_entries: usize,
    /// Number of non-empty partition files written.
    pub parts_used: usize,
}

#[derive(Clone, Copy, Debug)]
struct ListMeta {
    /// Least plan position among folded observers naming this blob id.
    first: u64,
    /// Number of folded observers (`verified` or `mismatch`) naming this blob.
    observers: u64,
}

/// Bounded-memory coordinator for the cross-observer ownership fold.
pub struct OwnershipFolder<'a> {
    store: &'a Store,
    /// Power of two in `1..=256`.
    parts: usize,
    /// Shift applied to `key.0[0]` to obtain the partition index `0..parts`.
    shift: u8,
    /// Temporary directory under `<store>/tmp/<pid>.d/ownership-fold-<id>`,
    /// created lazily on the first entry written and removed on drop.
    temp_dir: Option<PathBuf>,
    /// Distinct valid blob id -> dense index into `list_meta`.
    good_blobs: HashMap<Digest, u32>,
    /// Distinct bad blob id -> failure reason (missing, hash mismatch, decode error).
    bad_blobs: HashMap<Digest, String>,
    /// Per distinct valid blob: `(first_plan_position, folded_observer_count)`.
    list_meta: Vec<ListMeta>,
    /// Lazily opened partition writers, indexed `0..parts`.
    writers: Vec<Option<BufWriter<File>>>,
    /// Currently open writer count.
    open_now: usize,
    /// Number of folded observers (`verified` or `mismatch` with valid blobs).
    folded_observers: u64,
    peak: Peak,
}

impl std::fmt::Debug for OwnershipFolder<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OwnershipFolder")
            .field("parts", &self.parts)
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
    /// Creates a new folder using [`DEFAULT_PARTS`] partitions under `store`'s
    /// scratch directory.
    pub fn new(store: &'a Store) -> Self {
        Self::with_parts(store, DEFAULT_PARTS)
    }

    /// Creates a new folder with `parts` partitions (must be a power of two in
    /// `1..=256`).
    ///
    /// # Panics
    ///
    /// If `parts` is not a power of two in `1..=256`.
    pub fn with_parts(store: &'a Store, parts: usize) -> Self {
        assert!(
            (1..=256).contains(&parts) && parts.is_power_of_two(),
            "ownership fold parts must be a power of two in 1..=256, got {parts}"
        );
        let bits = parts.trailing_zeros() as u8;
        let shift = 8 - bits;
        let mut writers = Vec::with_capacity(parts);
        writers.resize_with(parts, || None);
        OwnershipFolder {
            store,
            parts,
            shift,
            temp_dir: None,
            good_blobs: HashMap::new(),
            bad_blobs: HashMap::new(),
            list_meta: Vec::new(),
            writers,
            open_now: 0,
            folded_observers: 0,
            peak: Peak::default(),
        }
    }

    /// Partition index for `key` (top bits of `key.0[0]`, so partitions are in
    /// global key-ascending order).
    fn part_of(&self, key: &Digest) -> usize {
        if self.parts == 1 { 0 } else { usize::from(key.0[0] >> self.shift) }
    }

    fn part_path(dir: &Path, part: usize) -> PathBuf {
        dir.join(format!("part-{part:03}.bin"))
    }

    fn writer_for(&mut self, part: usize) -> Result<&mut BufWriter<File>, String> {
        if self.writers[part].is_none() {
            let dir = if let Some(d) = &self.temp_dir {
                d.clone()
            } else {
                let scratch = self
                    .store
                    .scratch_dir()
                    .map_err(|e| format!("ownership fold scratch dir: {e}"))?;
                let id = NEXT_FOLD_ID.fetch_add(1, Ordering::Relaxed);
                let dir = scratch.join(format!("ownership-fold-{id}"));
                fs::create_dir_all(&dir)
                    .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
                self.temp_dir = Some(dir.clone());
                dir
            };
            let path = Self::part_path(&dir, part);
            let file = File::create(&path)
                .map_err(|e| format!("cannot create {}: {e}", path.display()))?;
            self.writers[part] = Some(BufWriter::new(file));
            self.open_now += 1;
            self.peak.open_files = self.peak.open_files.max(self.open_now);
            self.peak.parts_used += 1;
        }
        Ok(self.writers[part].as_mut().expect("writer just opened"))
    }

    fn write_record(&mut self, part: usize, payload: &[u8]) -> Result<(), String> {
        let len = u32::try_from(payload.len())
            .map_err(|_| "ownership fold record exceeds u32::MAX bytes".to_owned())?;
        let w = self.writer_for(part)?;
        w.write_all(&len.to_le_bytes())
            .and_then(|()| w.write_all(payload))
            .map_err(|e| format!("cannot write ownership fold partition {part}: {e}"))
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
                self.bad_blobs.insert(*blob_id, msg.clone());
                self.peak.bad_lists = self.bad_blobs.len();
                return Ok(Err(msg));
            }
            Err(StoreError::Invalid(why)) => {
                let msg = format!("ownership list {blob_id}: {why}");
                self.bad_blobs.insert(*blob_id, msg.clone());
                self.peak.bad_lists = self.bad_blobs.len();
                return Ok(Err(msg));
            }
            Err(e) => {
                let msg = format!("cannot read ownership list {blob_id}: {e}");
                self.bad_blobs.insert(*blob_id, msg.clone());
                self.peak.bad_lists = self.bad_blobs.len();
                return Ok(Err(msg));
            }
        };
        let list = match OwnershipList::from_bytes(&bytes) {
            Ok(l) => l,
            Err(e) => {
                let msg = format!("ownership list {blob_id} does not decode: {e}");
                self.bad_blobs.insert(*blob_id, msg.clone());
                self.peak.bad_lists = self.bad_blobs.len();
                return Ok(Err(msg));
            }
        };
        let list_id = u32::try_from(self.list_meta.len())
            .map_err(|_| "more than u32::MAX distinct ownership lists".to_owned())?;
        self.list_meta.push(ListMeta { first: u64::MAX, observers: 0 });
        self.good_blobs.insert(*blob_id, list_id);
        self.peak.distinct_lists = self.list_meta.len();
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
                self.write_record(part, enc.as_bytes())?;
            }
            match m.post {
                Some(post) => {
                    if seen_made_post.insert(post) {
                        let mut enc = Encoder::new();
                        enc.u8(TAG_MADE_BY_POST)
                            .digest(&post)
                            .uv(u64::from(list_id))
                            .uv(m.rule)
                            .uv(m.line)
                            .uv(m.column)
                            .bytes(&list.file);
                        let part = self.part_of(&post);
                        self.write_record(part, enc.as_bytes())?;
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
                        self.write_record(part, enc.as_bytes())?;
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
            self.write_record(part, enc.as_bytes())?;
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
        let Some(will_fold) = report.preview_ownership(observer, verify, map) else {
            report.add_at(position, observer, main, verify, map);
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
            report.add_failed_at(position, observer, main, reason);
            return Ok(());
        }
        report.add_at(position, observer, main, verify, map);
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

    /// Runs the per-partition sort and pure fold (`slip_verify::ownership::fold_part`),
    /// attaches the [`OwnershipFoldResult`] to `report` (when `report.has_rules()`),
    /// removes all temporary partition files, and returns the exact [`Peak`]
    /// memory/file counts.
    ///
    /// # Errors
    ///
    /// Fatal temporary-file I/O error while flushing or reading partitions.
    pub fn finish(
        mut self,
        report: &mut Report,
        limit: usize,
        main_of: &dyn Fn(u64) -> Vec<u8>,
    ) -> Result<Peak, String> {
        // Flush and close every open partition writer before reading.
        let mut written_parts: Vec<usize> = Vec::new();
        for (p, slot) in self.writers.iter_mut().enumerate() {
            if let Some(mut w) = slot.take() {
                w.flush().map_err(|e| format!("cannot flush ownership fold partition {p}: {e}"))?;
                self.open_now -= 1;
                written_parts.push(p);
            }
        }
        if !report.has_rules() {
            return Ok(self.peak);
        }

        let mut total_conflicts: u64 = 0;
        let mut conflicts: Vec<OwnershipConflict> = Vec::new();
        let mut total_unkeyable: u64 = 0;
        let mut unkeyable: Vec<UnkeyableEntry> = Vec::new();

        if let Some(dir) = &self.temp_dir {
            for p in written_parts {
                let path = Self::part_path(dir, p);
                let mut part = read_part(&path, &self.list_meta)?;
                let part_count = part.made_by_key.len()
                    + part.made_by_post.len()
                    + part.fixed_t.len()
                    + part.fixed_m.len()
                    + part.unkeyable.len();
                self.peak.part_entries = self.peak.part_entries.max(part_count);

                part.made_by_key.sort_by_key(|e| e.join_key);
                part.made_by_post.sort_by_key(|e| e.join_key);
                part.fixed_t.sort_by_key(|e| e.key);
                part.fixed_m.sort_by_key(|e| e.key);
                part.unkeyable.sort_by_key(|e| (e.key, e.kind));

                let (part_conflicts, part_unkeyable) = fold_part(
                    &part.made_by_key,
                    &part.made_by_post,
                    &part.fixed_t,
                    &part.fixed_m,
                    &part.unkeyable,
                    self.folded_observers,
                    main_of,
                );
                total_conflicts = total_conflicts.saturating_add(part_conflicts.len() as u64);
                if conflicts.len() < limit {
                    let take = limit - conflicts.len();
                    conflicts.extend(part_conflicts.into_iter().take(take));
                }
                total_unkeyable = total_unkeyable.saturating_add(part_unkeyable.len() as u64);
                if unkeyable.len() < limit {
                    let take = limit - unkeyable.len();
                    unkeyable.extend(part_unkeyable.into_iter().take(take));
                }
            }
        }

        report.set_ownership(OwnershipFoldResult {
            folded_observers: self.folded_observers,
            total_conflicts,
            conflicts,
            total_unkeyable,
            unkeyable,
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

fn read_part(path: &Path, list_meta: &[ListMeta]) -> Result<PartStreams, String> {
    let file = File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut reader = BufReader::new(file);
    let mut out = PartStreams::default();
    let mut len_buf = [0u8; 4];
    let mut buf = Vec::new();

    loop {
        match reader.read_exact(&mut len_buf) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
        }
        let len = u32::from_le_bytes(len_buf) as usize;
        buf.resize(len, 0);
        reader
            .read_exact(&mut buf)
            .map_err(|e| format!("truncated record in {}: {e}", path.display()))?;
        decode_record(&buf, list_meta, &mut out)?;
    }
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
    let meta = list_meta[list_id];
    if meta.observers == 0 {
        return Ok(());
    }
    match tag {
        TAG_MADE_BY_KEY | TAG_MADE_BY_POST => {
            let entry = MadeStreamEntry {
                join_key: key,
                rule: d.uv().map_err(bad)?,
                line: d.uv().map_err(bad)?,
                column: d.uv().map_err(bad)?,
                file: d.bytes().map_err(bad)?.to_vec(),
                first: meta.first,
                observers: meta.observers,
            };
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
            out.unkeyable.push(UnkeyableStreamEntry {
                key,
                kind: UnkeyableKind::Made,
                file,
                through: Vec::new(),
                rule: Some(rule),
                line,
                column,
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
