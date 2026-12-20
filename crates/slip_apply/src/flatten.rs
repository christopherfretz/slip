//! Multi-pass flat edit set composition (`spec/edits.md` §8, M4; WP-464).
//!
//! Composes a base flat edit set `F` (in `T(0)` coordinates) with a subsequent
//! pass's edit set `ES` (in `T(k-1) = apply(F, T(0))` coordinates) into a
//! single flat edit set `F(k)` against `T(0)`'s files, preserving per-edit
//! provenance across all four cases of §4.1 and satisfying Invariant I4:
//!
//! `apply(flatten(F, ES), T(0)) == apply(ES, apply(F, T(0)))` byte for byte.
//!
//! Settling of [`InsertEdit`]s happens **exactly once**, through
//! [`crate::compose`]'s existing settling pipeline, when an insertion enters a
//! flat set. No program text is interpreted here: everything is byte-range
//! algebra over pieces through [`slip_model::landings::Layout`] and
//! [`crate::compose::Work`].

use std::collections::{BTreeMap, BTreeSet};

use slip_model::edits::{Piece, Place, tiers};
use slip_model::editset::{
    Edit, EditProvenance, EditSet, FIRST_MAX, FlatSet, SetInsertions, SetState,
};
use slip_model::formats;
use slip_model::hash::content_digest;
use slip_model::landings::{Layout, LayoutError, layout, layout_for_settle};
use slip_model::{Digest, FileRef};

use crate::build::read_checked;
use crate::compose::{PieceTag, SettledFile, Work};
use crate::{ApplyError, Files};

fn map_layout_err(e: LayoutError) -> ApplyError {
    match e {
        LayoutError::NotAccepted => ApplyError::NotAccepted,
        LayoutError::Invalid(s) => ApplyError::Invalid(s),
        LayoutError::TooLarge(p) => ApplyError::TooLarge(p),
        LayoutError::DependentWithInsertions => ApplyError::Invalid(e.to_string()),
    }
}

/// Overlay view over a base [`Files`] provider: serves edited post-image bytes
/// from `overrides` and delegates untouched files to `base`.
struct OverlayFiles<'a> {
    base: &'a dyn Files,
    overrides: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Files for OverlayFiles<'_> {
    fn read(&self, path: &[u8]) -> std::io::Result<Vec<u8>> {
        if let Some(bytes) = self.overrides.get(path) {
            return Ok(bytes.clone());
        }
        self.base.read(path)
    }

    fn identity(&self, path: &[u8]) -> std::io::Result<Option<(u64, u64)>> {
        if self.overrides.contains_key(path) {
            return Ok(None);
        }
        self.base.identity(path)
    }
}

/// Converts a single pass's accepted edit set `set` into a flat edit set
/// (`flat: Some(...)`, `insertions.edits` empty) using default rung `0` for
/// every edit and insertion.
///
/// Settling of [`InsertEdit`]s runs once through [`crate::compose`]'s existing
/// settling path against `files` (the base image of `set`). When `set` has no
/// insertion edits, no file bytes are read.
pub fn settle_to_flat(set: &EditSet, pass: u64, files: &dyn Files) -> Result<EditSet, ApplyError> {
    let edit_rungs = vec![0u64; set.edits.len()];
    let insert_rungs = vec![0u64; set.insertions.edits.len()];
    settle_to_flat_with_rungs(set, pass, &edit_rungs, &insert_rungs, files)
}

/// [`settle_to_flat`] with explicit ladder rung numbers parallel to
/// `set.edits` and `set.insertions.edits`.
pub fn settle_to_flat_with_rungs(
    set: &EditSet,
    pass: u64,
    edit_rungs: &[u64],
    insert_rungs: &[u64],
    files: &dyn Files,
) -> Result<EditSet, ApplyError> {
    settle(set, pass, edit_rungs, insert_rungs, files, false)
}

fn settle(
    set: &EditSet,
    pass: u64,
    edit_rungs: &[u64],
    insert_rungs: &[u64],
    files: &dyn Files,
    force_materialized: bool,
) -> Result<EditSet, ApplyError> {
    if pass == 0 {
        return Err(ApplyError::Invalid("flatten pass must be at least 1".to_owned()));
    }
    if set.state != SetState::Accepted {
        return Err(ApplyError::NotAccepted);
    }
    set.validate().map_err(ApplyError::Invalid)?;
    if let Some(existing) = &set.flat {
        if existing.provenance.len() != set.edits.len() {
            return Err(ApplyError::Invalid("flat edit set provenance length mismatch".to_owned()));
        }
        return Ok(set.clone());
    }
    if edit_rungs.len() != set.edits.len() {
        return Err(ApplyError::Invalid(format!(
            "edit_rungs length {} does not match edits length {}",
            edit_rungs.len(),
            set.edits.len()
        )));
    }
    if insert_rungs.len() != set.insertions.edits.len() {
        return Err(ApplyError::Invalid(format!(
            "insert_rungs length {} does not match insertions.edits length {}",
            insert_rungs.len(),
            set.insertions.edits.len()
        )));
    }
    if set.insertions.edits.is_empty() && !force_materialized {
        // Validate layout (acyclic, effective, size bounds) without reading bytes.
        let _ = layout(set).map_err(map_layout_err)?;
        let provenance: Vec<EditProvenance> = set
            .edits
            .iter()
            .enumerate()
            .map(|(i, e)| EditProvenance::from_edit(pass, edit_rungs[i], e))
            .collect();
        let mut out = set.clone();
        out.flat = Some(FlatSet { cancelled: Vec::new(), provenance });
        out.validate().map_err(ApplyError::Invalid)?;
        return Ok(out);
    }

    // Settle insertions once through `compose`'s existing settling path.
    let lay = layout_for_settle(set).map_err(map_layout_err)?;
    let mut work = Work::new(&lay);
    let mut raw_edits: Vec<(Edit, EditProvenance)> = Vec::new();

    for f in 0..set.files.len() {
        if lay.post_sizes[f].is_none() {
            continue;
        }
        let settled = work.post_image_settled(f, files)?;
        emit_settled_file_edits(
            &lay,
            set,
            f as u64,
            pass,
            edit_rungs,
            insert_rungs,
            &settled,
            &mut raw_edits,
        );
    }

    // Every copy has already been expanded at its own destination by
    // Work, while binding and spacing were still known.
    raw_edits.sort_by_key(|(e, _)| (e.file, e.lo, e.hi));
    let (edits, provenance) = normalize_zero_width_adjacency(raw_edits);

    let mut out = set.clone();
    out.edits = edits;
    out.groups.clear();
    out.insertions = SetInsertions {
        edits: Vec::new(),
        groups: Vec::new(),
        kept: set.insertions.kept.clone(),
        unresolved: set.insertions.unresolved.clone(),
        refusals: set.insertions.refusals.clone(),
    };
    out.flat = Some(FlatSet { cancelled: Vec::new(), provenance });
    recompute_changed_in_force(&mut out);
    prune_unmatched_instances(&mut out);
    prune_unused_files(&mut out);
    out.validate().map_err(ApplyError::Invalid)?;
    Ok(out)
}

/// Composes a base edit set `base` (against `T(0)`) with a subsequent pass's
/// edit set `next` (against `T(k-1) = apply(base, T(0))`) into one flat edit
/// set `F(k)` against `T(0)`'s files (`spec/edits.md` §8, M4; §4.1).
///
/// If `base` is not yet flat, it is settled as pass 1 first. `pass` is the
/// 1-based pass number of `next` (typically `>= 2`).
pub fn flatten(
    base: &EditSet,
    next: &EditSet,
    pass: u64,
    t0_files: &dyn Files,
) -> Result<EditSet, ApplyError> {
    let next_edit_rungs = vec![0u64; next.edits.len()];
    let next_insert_rungs = vec![0u64; next.insertions.edits.len()];
    flatten_with_rungs(base, next, pass, &next_edit_rungs, &next_insert_rungs, t0_files)
}

/// [`flatten`] with explicit ladder rung numbers for `next`'s replace edits
/// and insertion edits.
pub fn flatten_with_rungs(
    base: &EditSet,
    next: &EditSet,
    pass: u64,
    next_edit_rungs: &[u64],
    next_insert_rungs: &[u64],
    t0_files: &dyn Files,
) -> Result<EditSet, ApplyError> {
    if pass == 0 {
        return Err(ApplyError::Invalid("flatten pass must be at least 1".to_owned()));
    }
    if base.state != SetState::Accepted || next.state != SetState::Accepted {
        return Err(ApplyError::NotAccepted);
    }

    // 1. Ensure `base` is flat (in `T(0)` coordinates).
    let base_flat = if base.is_flat() {
        base.validate().map_err(ApplyError::Invalid)?;
        base.clone()
    } else {
        settle_to_flat(base, 1, t0_files)?
    };

    // 2. Build `T(k-1)` overlay view if `next` needs file bytes to settle
    //    insertions.
    let next_flat = if next.is_flat() {
        next.validate().map_err(ApplyError::Invalid)?;
        next.clone()
    } else if next.insertions.edits.is_empty() {
        settle_to_flat_with_rungs(next, pass, next_edit_rungs, next_insert_rungs, t0_files)?
    } else {
        let t_prev = overlay_files_of(&base_flat, t0_files)?;
        settle_to_flat_with_rungs(next, pass, next_edit_rungs, next_insert_rungs, &t_prev)?
    };

    let materialized = (!next.insertions.edits.is_empty()).then_some(next);
    compose_flat(&base_flat, &next_flat, materialized, t0_files)
}

/// R2b test hook. Exercise the materialized route even on passes
/// without insertions, with the same default rungs as `flatten`.
#[doc(hidden)]
pub fn flatten_materialized(
    base: &EditSet,
    next: &EditSet,
    pass: u64,
    t0_files: &dyn Files,
) -> Result<EditSet, ApplyError> {
    let prev = overlay_files_of(base, t0_files)?;
    let settled = settle(
        next,
        pass,
        &vec![0; next.edits.len()],
        &vec![0; next.insertions.edits.len()],
        &prev,
        true,
    )?;
    compose_flat(base, &settled, Some(next), t0_files)
}

/// Builds an [`OverlayFiles`] view representing `apply(flat, t0_files)`.
fn overlay_files_of<'a>(
    flat: &EditSet,
    t0_files: &'a dyn Files,
) -> Result<OverlayFiles<'a>, ApplyError> {
    let lay = layout(flat).map_err(map_layout_err)?;
    let mut work = Work::new(&lay);
    let mut overrides = BTreeMap::new();
    for f in 0..flat.files.len() {
        if lay.post_sizes[f].is_some() {
            let (post, _, _) = work.post_image(f, t0_files)?;
            overrides.insert(flat.files[f].path.clone(), post);
        }
    }
    Ok(OverlayFiles { base: t0_files, overrides })
}

/// Verifies Invariant I4 (`spec/edits.md` §8, M4): for every file named by
/// `base`, `next`, or `flat`, the bytes of `apply(flat, T(0))` are
/// byte-identical to `apply(next, apply(base, T(0)))`.
///
/// Returns `Ok(())` when every file matches, or `Err(ApplyError::Invalid(_))`
/// naming the first differing file and byte offset.
pub fn assert_i4(
    base: &EditSet,
    next: &EditSet,
    flat: &EditSet,
    t0_files: &dyn Files,
) -> Result<(), ApplyError> {
    let seq_mid = apply_all_files(base, t0_files)?;
    let mid_view = OverlayFiles { base: t0_files, overrides: seq_mid.clone() };
    let seq_after_next = apply_all_files(next, &mid_view)?;
    let mut sequential = seq_mid;
    for (path, bytes) in seq_after_next {
        sequential.insert(path, bytes);
    }

    let flattened = apply_all_files(flat, t0_files)?;

    let mut all_paths: BTreeSet<&[u8]> = BTreeSet::new();
    for f in &base.files {
        all_paths.insert(&f.path);
    }
    for f in &next.files {
        all_paths.insert(&f.path);
    }
    for f in &flat.files {
        all_paths.insert(&f.path);
    }
    for path in all_paths {
        let seq_bytes = match sequential.get(path) {
            Some(b) => b.clone(),
            None => {
                t0_files.read(path).map_err(|e| ApplyError::Io(path.to_vec(), e.to_string()))?
            }
        };
        let flat_bytes = match flattened.get(path) {
            Some(b) => b.clone(),
            None => {
                t0_files.read(path).map_err(|e| ApplyError::Io(path.to_vec(), e.to_string()))?
            }
        };
        if seq_bytes != flat_bytes {
            let diff = seq_bytes
                .iter()
                .zip(&flat_bytes)
                .position(|(a, b)| a != b)
                .unwrap_or_else(|| seq_bytes.len().min(flat_bytes.len()));
            return Err(ApplyError::Invalid(format!(
                "I4 violated on {}: sequential len {}, flattened len {}, first diff at byte {diff}",
                String::from_utf8_lossy(path),
                seq_bytes.len(),
                flat_bytes.len()
            )));
        }
    }
    Ok(())
}

/// Applies `set` to `files` (supporting `InsertEdit` + `Piece::Dependent` via
/// [`layout_for_settle`] so sequential `apply(ES, apply(F, T0))` can be
/// checked even when a single pass combines both).
fn apply_all_files(
    set: &EditSet,
    files: &dyn Files,
) -> Result<BTreeMap<Vec<u8>, Vec<u8>>, ApplyError> {
    let lay = layout_for_settle(set).map_err(map_layout_err)?;
    let mut work = Work::new(&lay);
    let mut out = BTreeMap::new();
    for f in 0..set.files.len() {
        if lay.post_sizes[f].is_some() {
            let (post, _, _) = work.post_image(f, files)?;
            out.insert(set.files[f].path.clone(), post);
        }
    }
    Ok(out)
}

/// Builds a [`Built`] overlay from a flat edit set, computing its content id
/// automatically (convenience for multi-pass callers and tests).
pub fn build_flat(set: &EditSet, files: &dyn Files) -> Result<crate::Built, ApplyError> {
    let id = formats::content_id(&set.to_bytes())
        .map_err(|e| ApplyError::Invalid(format!("flat edit set failed encode: {e}")))?;
    crate::build(set, id, files)
}

/// Computes the `FileRef` of every file in `set` after applying `set` to
/// `t0_files` (for constructing pass `k+1` fixtures and checks).
pub fn post_file_refs(set: &EditSet, t0_files: &dyn Files) -> Result<Vec<FileRef>, ApplyError> {
    let post = apply_all_files(set, t0_files)?;
    let mut out = Vec::with_capacity(set.files.len());
    for f in &set.files {
        if let Some(bytes) = post.get(&f.path) {
            out.push(FileRef {
                path: f.path.clone(),
                size: bytes.len() as u64,
                content: content_digest(bytes),
            });
        } else {
            out.push(f.clone());
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Step A: extracting settled pieces from `compose::SettledFile`

#[allow(clippy::too_many_arguments)]
fn emit_settled_file_edits(
    lay: &Layout<'_>,
    set: &EditSet,
    file: u64,
    pass: u64,
    edit_rungs: &[u64],
    insert_rungs: &[u64],
    settled: &SettledFile,
    out: &mut Vec<(Edit, EditProvenance)>,
) {
    for sp in &settled.spans {
        if !sp.has_insertions
            && let [idx] = sp.nodes.as_slice()
            && *idx < lay.edits()
            && lay.copy_indices_of(*idx).next().is_none()
            && (sp.span.pre_lo, sp.span.pre_hi) == (set.edits[*idx].lo, set.edits[*idx].hi)
        {
            let edit = &set.edits[*idx];
            out.push((edit.clone(), EditProvenance::from_edit(pass, edit_rungs[*idx], edit)));
            continue;
        }
        let pieces =
            slice_settled_pieces(&settled.bytes, &settled.tags, sp.span.post_lo, sp.span.post_hi);
        if sp.span.pre_lo == sp.span.pre_hi && pieces.is_empty() {
            continue;
        }
        let mut prov = EditProvenance::default();
        let mut observers = 0u64;
        let mut votes = 0u64;
        let mut first: Vec<Digest> = Vec::new();
        for &node in &sp.nodes {
            absorb_node_provenance(
                lay,
                set,
                node,
                pass,
                edit_rungs,
                insert_rungs,
                &settled.inline_inserts,
                &mut prov,
                &mut observers,
                &mut votes,
                &mut first,
            );
        }
        if prov.tiers == 0 {
            prov.tiers = tiers::T0;
        }
        if observers == 0 {
            observers = 1;
        }
        votes = votes.max(observers);
        first.truncate(FIRST_MAX.min(observers as usize));
        let edit = edit_from_provenance(
            file,
            sp.span.pre_lo,
            sp.span.pre_hi,
            pieces,
            &prov,
            observers,
            votes,
            first,
        );
        out.push((edit, prov));
    }
}

#[allow(clippy::too_many_arguments)]
fn absorb_node_provenance(
    lay: &Layout<'_>,
    set: &EditSet,
    node: usize,
    pass: u64,
    edit_rungs: &[u64],
    insert_rungs: &[u64],
    inline_inserts: &BTreeMap<usize, bool>,
    prov: &mut EditProvenance,
    observers: &mut u64,
    votes: &mut u64,
    first: &mut Vec<Digest>,
) {
    let n_edits = lay.edits();
    if node < n_edits {
        let e = &set.edits[node];
        prov.merge(&EditProvenance::from_edit(pass, edit_rungs[node], e));
        *observers = (*observers).max(e.observers);
        *votes = (*votes).max(e.votes);
        merge_first(first, &e.first);
    } else {
        let ie = &set.insertions.edits[node - n_edits];
        let inline = inline_inserts.get(&node).copied().unwrap_or(false);
        prov.merge(&EditProvenance::from_insert_edit(
            pass,
            insert_rungs[node - n_edits],
            ie,
            inline,
        ));
        *observers = (*observers).max(ie.observers);
        *votes = (*votes).max(ie.votes);
        merge_first(first, &ie.first);
    }
    // Also union provenance of any edits/insertions carried inside copies of `node`.
    for ci in lay.copy_indices_of(node) {
        for &child in lay.carried(&lay.copies[ci]).iter().chain(&lay.carried_inserts[ci]) {
            absorb_node_provenance(
                lay,
                set,
                child,
                pass,
                edit_rungs,
                insert_rungs,
                inline_inserts,
                prov,
                observers,
                votes,
                first,
            );
        }
    }
}

fn slice_settled_pieces(
    bytes: &[u8],
    tags: &[(u64, u64, PieceTag)],
    post_lo: u64,
    post_hi: u64,
) -> Vec<Piece> {
    if post_lo >= post_hi {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut cur = post_lo;
    let start = tags.partition_point(|t| t.1 <= post_lo);
    for (t_lo, t_hi, tag) in &tags[start..] {
        if *t_lo >= post_hi {
            break;
        }
        let lo = (*t_lo).max(cur);
        let hi = (*t_hi).min(post_hi);
        if lo > cur {
            push_piece(&mut out, Piece::Literal(bytes[cur as usize..lo as usize].to_vec()));
        }
        if lo == *t_lo && hi == *t_hi && lo < hi {
            let text = bytes[lo as usize..hi as usize].to_vec();
            let piece = match tag {
                PieceTag::Spelled { key } => Piece::Spelled { key: *key, text },
                PieceTag::Identifier { key } => Piece::Identifier { text, key: *key },
                PieceTag::Dependent { was } => Piece::Dependent { text, was: was.clone() },
            };
            push_piece(&mut out, piece);
        } else if lo < hi {
            push_piece(&mut out, Piece::Literal(bytes[lo as usize..hi as usize].to_vec()));
        }
        cur = hi;
    }
    if cur < post_hi {
        push_piece(&mut out, Piece::Literal(bytes[cur as usize..post_hi as usize].to_vec()));
    }
    out
}

fn unify_files(base: &EditSet, next: &EditSet) -> (Vec<FileRef>, Vec<u64>, Vec<u64>) {
    let mut files_by_path: BTreeMap<Vec<u8>, FileRef> = BTreeMap::new();
    for f in &base.files {
        files_by_path.insert(f.path.clone(), f.clone());
    }
    for f in &next.files {
        files_by_path.entry(f.path.clone()).or_insert_with(|| f.clone());
    }
    let unified_files: Vec<FileRef> = files_by_path.into_values().collect();
    let idx_of = |path: &[u8]| -> u64 {
        unified_files
            .binary_search_by(|f| f.path.as_slice().cmp(path))
            .expect("unified file present") as u64
    };
    let base_remap: Vec<u64> = base.files.iter().map(|f| idx_of(&f.path)).collect();
    let next_remap: Vec<u64> = next.files.iter().map(|f| idx_of(&f.path)).collect();
    (unified_files, base_remap, next_remap)
}

/// Expand the copies in their original layout, in dependency order.
/// A remaining Copy denotes raw source bytes only. In particular, a
/// later edit must never be carried into such a slice. Merge even a
/// zero-length child's provenance before a later pass can overwrite it.
fn expand_copies(lay: &Layout<'_>, remap: &[u64]) -> Vec<TranslatedEs> {
    let provenance = &lay.set.flat.as_ref().expect("settled").provenance;
    let mut rows: Vec<_> = lay
        .set
        .edits
        .iter()
        .zip(provenance)
        .map(|(e, p)| TranslatedEs {
            lo: e.lo,
            hi: e.hi,
            pieces: Vec::new(),
            prov: p.remap_files(remap),
            observers: e.observers,
            votes: e.votes,
            first: e.first.clone(),
        })
        .collect();
    for &idx in &lay.order {
        let mut copies = lay.copy_indices_of(idx);
        let mut pieces = Vec::new();
        let mut prov = rows[idx].prov.clone();
        for p in &lay.edit(idx).pieces {
            let Piece::Copy(c) = p else {
                push_piece(&mut pieces, p.clone());
                continue;
            };
            let copy = &lay.copies[copies.next().expect("layout has one entry per copy")];
            let file = remap[c.file as usize];
            let mut lo = c.lo;
            for &child in lay.carried(copy) {
                let row = &rows[child];
                push_piece(&mut pieces, Piece::Copy(Place { file, lo, hi: row.lo }));
                for piece in &row.pieces {
                    push_piece(&mut pieces, piece.clone());
                }
                prov.merge(&row.prov);
                lo = row.hi;
            }
            push_piece(&mut pieces, Piece::Copy(Place { file, lo, hi: c.hi }));
        }
        rows[idx].pieces = pieces;
        rows[idx].prov = prov;
    }
    rows
}

/// Remaining source slices are raw T(0) bytes. Materialize any that
/// overlap an output edit, including a zero-width one at the low end.
/// Otherwise an ordinary apply could expand the same edit a second time.
fn freeze_sources(set: &EditSet, edits: &mut [Edit], files: &dyn Files) -> Result<(), ApplyError> {
    let ranges: Vec<_> = edits.iter().map(|e| (e.file, e.lo, e.hi)).collect();
    let mut cache = BTreeMap::new();
    for e in edits {
        for p in std::mem::take(&mut e.pieces) {
            if let Piece::Copy(c) = &p {
                let i = ranges.partition_point(|&(f, lo, hi)| {
                    (f, hi) < (c.file, c.lo) || (f == c.file && hi == c.lo && lo < hi)
                });
                if ranges.get(i).is_some_and(|&(file, lo, _)| file == c.file && lo < c.hi) {
                    let f = c.file as usize;
                    if let std::collections::btree_map::Entry::Vacant(entry) = cache.entry(f) {
                        entry.insert(read_checked(set, f, files)?);
                    }
                    let bytes = &cache[&f][c.lo as usize..c.hi as usize];
                    push_piece(&mut e.pieces, Piece::Literal(bytes.to_vec()));
                    continue;
                }
            }
            push_piece(&mut e.pieces, p);
        }
    }
    Ok(())
}

/// Settlement materializes every copy in a pass with insertions. Its
/// recorded origins still identify the original copy nodes. Recover the
/// writers of their source bytes, excluding bytes replaced by carried
/// children (each child has an origin and supplies its own sources).
fn include_settled_writers(
    raw: &EditSet,
    files: &[FileRef],
    spans: &[Vec<RootPostSpan>],
    before: &[TranslatedEs],
    after: &mut [TranslatedEs],
) -> Result<(), ApplyError> {
    let lay = layout_for_settle(raw).map_err(map_layout_err)?;
    let mut sources = BTreeMap::new();
    for node in 0..lay.nodes() {
        if lay.copies_of(node).is_empty() {
            continue;
        }
        let key = if node < lay.edits() {
            let e = lay.edit(node);
            (e.file, e.lo, e.hi, None)
        } else {
            let i = lay.insert_edit(node);
            (i.file, i.at, i.at, Some((i.side, i.rank)))
        };
        let mut writers = EditProvenance::default();
        for c in lay.copies_of(node) {
            let path = &raw.files[c.file].path;
            // A source absent from the unified table was never edited.
            let Ok(file) = files.binary_search_by_key(&path, |f| &f.path) else { continue };
            let mut lo = c.lo;
            for (hi, next) in lay
                .carried(c)
                .iter()
                .map(|&i| {
                    let e = lay.edit(i);
                    (e.lo, e.hi)
                })
                .chain(std::iter::once((c.hi, c.hi)))
            {
                if lo < hi {
                    let roots = &spans[file];
                    let start = roots.partition_point(|s| s.post_hi <= lo);
                    for span in roots[start..].iter().take_while(|s| s.post_lo < hi) {
                        if span.post_lo < span.post_hi {
                            writers.merge(&before[span.edit_idx].prov);
                        }
                    }
                }
                lo = next;
            }
        }
        if !writers.origins.is_empty() {
            sources.insert(key, writers);
        }
    }
    for row in after {
        let mut writers = EditProvenance::default();
        for o in &row.prov.origins {
            let file = raw.file_index(&files[o.file as usize].path).expect("settled origin");
            let key = (file, o.lo, o.hi, o.insertion.map(|i| (i.side, i.rank)));
            if let Some(p) = sources.get(&key) {
                writers.merge(p);
            }
        }
        row.prov.merge(&writers);
    }
    Ok(())
}

fn compose_flat(
    base: &EditSet,
    next: &EditSet,
    materialized: Option<&EditSet>,
    t0_files: &dyn Files,
) -> Result<EditSet, ApplyError> {
    let (files, base_remap, next_remap) = unify_files(base, next);
    let mut base_u = remap_editset_files(base, &files, &base_remap);
    let base_lay = layout(base).map_err(map_layout_err)?;
    let next_lay = layout(next).map_err(map_layout_err)?;
    let before = expand_copies(&base_lay, &base_remap);
    let mut after = expand_copies(&next_lay, &next_remap);
    let mut spans = vec![Vec::new(); files.len()];
    for (f, &mapped) in base_remap.iter().enumerate() {
        let roots = &base_lay.children[base_lay.root(f)];
        spans[mapped as usize] = build_root_post_spans(&base_lay, roots);
    }
    if !before.is_empty()
        && let Some(raw) = materialized
    {
        include_settled_writers(raw, &files, &spans, &before, &mut after)?;
    }
    let mut root_edits = Vec::new();
    let mut cancelled = base_u.flat.as_ref().expect("base is flat").cancelled.clone();
    cancelled.extend(
        next.flat
            .as_ref()
            .expect("next is flat")
            .cancelled
            .iter()
            .map(|p| p.remap_files(&next_remap)),
    );
    for (f, file) in files.iter().enumerate() {
        let mut translated = Vec::new();
        if let Some(nf) = next.file_index(&file.path) {
            for &ei in &next_lay.children[next_lay.root(nf as usize)] {
                let mut e = after[ei].clone();
                for p in std::mem::take(&mut e.pieces) {
                    if let Piece::Copy(c) = p {
                        slice_t1_range(
                            &before,
                            &spans[c.file as usize],
                            c.file,
                            c.lo,
                            c.hi,
                            &mut e.pieces,
                            &mut e.prov,
                        );
                    } else {
                        push_piece(&mut e.pieces, p);
                    }
                }
                translated.push(e);
            }
        }
        compose_file_roots(
            f as u64,
            &before,
            &spans[f],
            &translated,
            &mut root_edits,
            &mut cancelled,
        );
    }
    root_edits.sort_by_key(|(e, _)| (e.file, e.lo, e.hi));
    let (mut edits, provenance) = normalize_zero_width_adjacency(root_edits);
    freeze_sources(&base_u, &mut edits, t0_files)?;
    carry_residue(&mut base_u, next, &next_remap, &spans);
    assemble_flat_set(base_u, next, edits, FlatSet { provenance, cancelled })
}

/// A refused range in the previous image names the corresponding original
/// bytes, including the whole pre-image of any replacement it intersects.
/// A point inside new text anchors to that replacement's start. A deletion
/// touching a boundary from outside contributes no bytes to the range.
fn original_range(roots: &[RootPostSpan], lo: u64, hi: u64) -> (u64, u64) {
    let i = roots.partition_point(|s| s.post_hi <= lo);
    let start = match roots.get(i) {
        Some(s) if s.post_lo <= lo => s.pre_lo,
        _ if i == 0 => lo,
        _ => roots[i - 1].pre_hi + (lo - roots[i - 1].post_hi),
    };
    if lo == hi {
        return (start, start);
    }
    let j = roots.partition_point(|s| s.post_lo < hi);
    let end = if j == 0 {
        hi
    } else {
        let s = roots[j - 1];
        s.pre_hi + hi.saturating_sub(s.post_hi)
    };
    (start, end)
}

/// Residue and its supporting refusals share a coordinate system and must
/// move together. Repeated observations of the same original site share a
/// single residue row, with all the evidence from every pass.
fn carry_residue(out: &mut EditSet, next: &EditSet, remap: &[u64], spans: &[Vec<RootPostSpan>]) {
    fn union<T: Ord>(old: &mut Vec<T>, new: &mut Vec<T>) {
        old.append(new);
        old.sort();
        old.dedup();
    }
    if next.residue.is_empty() {
        return;
    }
    let project = |p: Place| {
        let file = remap[p.file as usize];
        let (lo, hi) = original_range(&spans[file as usize], p.lo, p.hi);
        Place { file, lo, hi }
    };
    for mut r in next.refusals.iter().cloned() {
        let file = r.file.expect("admitted refusal has a site");
        let p = project(Place { file, lo: r.lo, hi: r.hi });
        (r.file, r.lo, r.hi) = (Some(p.file), p.lo, p.hi);
        r.other = r.other.map(project);
        out.refusals.push(r);
    }
    out.refusals.sort_by(slip_model::editset::Refusal::cmp_key);
    out.refusals.dedup_by(|a, b| a.cmp_key(b).is_eq());
    for mut r in next.insertions.refusals.iter().cloned() {
        let p = project(Place { file: r.file, lo: r.at, hi: r.at });
        (r.file, r.at) = (p.file, p.lo);
        r.other = r.other.map(project);
        out.insertions.refusals.push(r);
    }
    out.insertions.refusals.sort_by(slip_model::editset::InsertRefusal::cmp_key);
    out.insertions.refusals.dedup_by(|a, b| a.cmp_key(b).is_eq());

    for mut site in next.residue.iter().cloned() {
        let file = next.file_index(&site.path).expect("validated residue file");
        let p = project(Place { file, lo: site.lo, hi: site.hi });
        (site.lo, site.hi) = (p.lo, p.hi);
        out.residue.push(site);
    }
    out.residue.sort_by(|a, b| (&a.path, a.lo, a.hi).cmp(&(&b.path, b.lo, b.hi)));
    out.residue.dedup_by(|new, old| {
        if (&new.path, new.lo, new.hi) != (&old.path, old.lo, old.hi) {
            return false;
        }
        union(&mut old.expected_entities, &mut new.expected_entities);
        union(&mut old.reasons, &mut new.reasons);
        union(&mut old.observers, &mut new.observers);
        true
    });
}

fn assemble_flat_set(
    mut out: EditSet,
    next: &EditSet,
    edits: Vec<Edit>,
    flat: FlatSet,
) -> Result<EditSet, ApplyError> {
    out.round = next.round.max(out.round);
    out.basis = next.basis;
    out.edits = edits;
    out.groups.clear();
    out.insertions.edits.clear();
    out.insertions.groups.clear();
    out.flat = Some(flat);
    for s in &next.subjects {
        if let Err(pos) = out.subjects.binary_search_by_key(&s.id, |x| x.id) {
            out.subjects.insert(pos, s.clone());
        }
    }
    if out.rules.is_empty() && !next.rules.is_empty() {
        out.rules.clone_from(&next.rules);
    }
    recompute_changed_in_force(&mut out);
    prune_unmatched_instances(&mut out);
    prune_unused_files(&mut out);
    out.validate().map_err(ApplyError::Invalid)?;
    let _ = layout(&out).map_err(map_layout_err)?;
    Ok(out)
}

#[derive(Clone, Copy, Debug)]
struct RootPostSpan {
    edit_idx: usize,
    pre_lo: u64,
    pre_hi: u64,
    post_lo: u64,
    post_hi: u64,
}

fn build_root_post_spans(lay: &Layout<'_>, roots: &[usize]) -> Vec<RootPostSpan> {
    let mut out = Vec::with_capacity(roots.len());
    let mut pre_cur = 0u64;
    let mut post_cur = 0u64;
    for &r in roots {
        let e = lay.edit(r);
        post_cur += e.lo - pre_cur;
        let len = lay.lengths[r];
        out.push(RootPostSpan {
            edit_idx: r,
            pre_lo: e.lo,
            pre_hi: e.hi,
            post_lo: post_cur,
            post_hi: post_cur + len,
        });
        pre_cur = e.hi;
        post_cur += len;
    }
    out
}

/// Maps a post-image offset `p` in `T(k-1)` that lies in an original gap
/// (outside every strictly-interior `RootPostSpan`) back to its exact `T(0)`
/// byte offset.
fn post_to_pre_in_gap(spans: &[RootPostSpan], p: u64, prefer_before: bool) -> u64 {
    let mut pre_cur = 0u64;
    let mut post_cur = 0u64;
    for s in spans {
        if p < s.post_lo {
            return pre_cur + (p - post_cur);
        }
        if p == s.post_lo && prefer_before {
            return s.pre_lo;
        }
        if p < s.post_hi {
            return if prefer_before { s.pre_lo } else { s.pre_hi };
        }
        pre_cur = s.pre_hi;
        post_cur = s.post_hi;
    }
    pre_cur + (p - post_cur)
}

#[derive(Clone)]
struct TranslatedEs {
    lo: u64,
    hi: u64,
    pieces: Vec<Piece>,
    prov: EditProvenance,
    observers: u64,
    votes: u64,
    first: Vec<Digest>,
}

/// Whether `R` (with `pre` and `post` spans) interacts with `E` (with `T(k-1)`
/// range `[e.lo, e.hi)`).
fn spans_interact(r: RootPostSpan, e_lo: u64, e_hi: u64) -> bool {
    let r_zero_pre = r.pre_lo == r.pre_hi;
    let r_zero_post = r.post_lo == r.post_hi;
    let e_zero = e_lo == e_hi;
    if r_zero_pre || e_zero {
        // A zero-width edit on either side interacts whenever its offset
        // touches the other's closed post-interval (Condition 3).
        e_lo <= r.post_hi && r.post_lo <= e_hi
    } else if r_zero_post {
        // Pure deletion (`pre_lo < pre_hi`, `post_lo == post_hi == P`):
        // strictly straddled by a non-empty `E` (`e_lo < P < e_hi`).
        e_lo < r.post_lo && r.post_lo < e_hi
    } else {
        // Both non-empty in post coordinates: strictly overlap.
        e_lo < r.post_hi && r.post_lo < e_hi
    }
}

/// Connected-component composition of `F`'s root edits (`f_spans`) and `ES`'s
/// translated root edits (`es`) for one file `file`.
fn compose_file_roots(
    file: u64,
    before: &[TranslatedEs],
    f_spans: &[RootPostSpan],
    es: &[TranslatedEs],
    out: &mut Vec<(Edit, EditProvenance)>,
    cancelled: &mut Vec<EditProvenance>,
) {
    let mut ri = 0usize;
    let mut ei = 0usize;
    while ri < f_spans.len() || ei < es.len() {
        // Decide whether the next event is an untouched `R`, an isolated `E`,
        // or a connected cluster of interacting `R`s and `E`s.
        let take_r_first = match (f_spans.get(ri), es.get(ei)) {
            (Some(r), Some(e)) => {
                if spans_interact(*r, e.lo, e.hi) {
                    // Start a cluster!
                    false
                } else {
                    // Compare post positions: whoever finishes strictly before
                    // (or is earlier at equal boundary) goes first.
                    (r.post_lo, r.post_hi) < (e.lo, e.hi)
                }
            }
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => break,
        };

        if take_r_first {
            let r = f_spans[ri];
            // This base root survives untouched.
            let e = &before[r.edit_idx];
            let edit = edit_from_provenance(
                file,
                e.lo,
                e.hi,
                e.pieces.clone(),
                &e.prov,
                e.observers,
                e.votes,
                e.first.clone(),
            );
            out.push((edit, e.prov.clone()));
            ri += 1;
            continue;
        }

        // Check if `es[ei]` interacts with `f_spans[ri]`.
        if ri >= f_spans.len() || !spans_interact(f_spans[ri], es[ei].lo, es[ei].hi) {
            // Case 1 of §4.1: `es[ei]` lies wholly in untouched original bytes!
            let e = &es[ei];
            let pre_lo = post_to_pre_in_gap(f_spans, e.lo, false);
            let pre_hi =
                if e.lo == e.hi { pre_lo } else { post_to_pre_in_gap(f_spans, e.hi, true) };
            if !(pre_lo == pre_hi && e.pieces.is_empty()) {
                let edit = edit_from_provenance(
                    file,
                    pre_lo,
                    pre_hi,
                    e.pieces.clone(),
                    &e.prov,
                    e.observers,
                    e.votes,
                    e.first.clone(),
                );
                out.push((edit, e.prov.clone()));
            }
            ei += 1;
            continue;
        }

        // Build the connected cluster starting from `f_spans[ri]` and `es[ei]`.
        let r_start = ri;
        let e_start = ei;
        let mut r_end = ri + 1;
        let mut e_end = ei + 1;
        loop {
            let mut grew = false;
            // Absorb any further `E` that interacts with the current last `R`
            // (or touches the cluster's post span).
            while e_end < es.len() {
                let last_r = f_spans[r_end - 1];
                if spans_interact(last_r, es[e_end].lo, es[e_end].hi) {
                    e_end += 1;
                    grew = true;
                } else {
                    break;
                }
            }
            // Absorb any further `R` that interacts with the current last `E`.
            while r_end < f_spans.len() {
                let last_e = &es[e_end - 1];
                if spans_interact(f_spans[r_end], last_e.lo, last_e.hi) {
                    r_end += 1;
                    grew = true;
                } else {
                    break;
                }
            }
            if !grew {
                break;
            }
        }

        // Emit the connected cluster `[r_start..r_end)` + `[e_start..e_end)`.
        emit_root_cluster(
            file,
            before,
            f_spans,
            &f_spans[r_start..r_end],
            &es[e_start..e_end],
            out,
            cancelled,
        );

        ri = r_end;
        ei = e_end;
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_root_cluster(
    file: u64,
    before: &[TranslatedEs],
    f_spans: &[RootPostSpan],
    base_cluster: &[RootPostSpan],
    next_cluster: &[TranslatedEs],
    out: &mut Vec<(Edit, EditProvenance)>,
    cancelled: &mut Vec<EditProvenance>,
) {
    let first_r = base_cluster[0];
    let last_r = base_cluster[base_cluster.len() - 1];
    let first_e = &next_cluster[0];
    let last_e = &next_cluster[next_cluster.len() - 1];

    let cluster_post_lo = first_r.post_lo.min(first_e.lo);
    let cluster_post_hi = last_r.post_hi.max(last_e.hi);
    let cluster_pre_lo = if first_e.lo < first_r.post_lo {
        post_to_pre_in_gap(f_spans, first_e.lo, false)
    } else {
        first_r.pre_lo
    };
    let cluster_pre_hi = if last_e.hi > last_r.post_hi {
        post_to_pre_in_gap(f_spans, last_e.hi, true)
    } else {
        last_r.pre_hi
    };

    let mut pieces = Vec::new();
    let mut prov = EditProvenance::default();
    let mut observers = 0u64;
    let mut votes = 0u64;
    let mut first = Vec::new();

    for r in base_cluster {
        let re = &before[r.edit_idx];
        prov.merge(&re.prov);
        observers = observers.max(re.observers);
        votes = votes.max(re.votes);
        merge_first(&mut first, &re.first);
    }

    let mut cur = cluster_post_lo;
    for e in next_cluster {
        if cur < e.lo {
            slice_t1_range(before, f_spans, file, cur, e.lo, &mut pieces, &mut prov);
        }
        for p in &e.pieces {
            push_piece(&mut pieces, p.clone());
        }
        prov.merge(&e.prov);
        observers = observers.max(e.observers);
        votes = votes.max(e.votes);
        merge_first(&mut first, &e.first);
        cur = e.hi;
    }
    if cur < cluster_post_hi {
        slice_t1_range(before, f_spans, file, cur, cluster_post_hi, &mut pieces, &mut prov);
    }

    if cluster_pre_lo == cluster_pre_hi && pieces.is_empty() {
        cancelled.push(prov);
    } else {
        if prov.tiers == 0 {
            prov.tiers = tiers::T0;
        }
        observers = observers.max(1);
        votes = votes.max(observers);
        first.truncate(FIRST_MAX.min(observers as usize));
        let edit = edit_from_provenance(
            file,
            cluster_pre_lo,
            cluster_pre_hi,
            pieces,
            &prov,
            observers,
            votes,
            first,
        );
        out.push((edit, prov));
    }
}

/// Slices a `T(k-1)` byte range `[post_lo, post_hi)` of `file` through
/// `base_lay`, appending `T(0)` pieces to `out` and unioning provenance of any
/// touched `base` edits into `prov`.
#[allow(clippy::too_many_arguments)]
fn slice_t1_range(
    before: &[TranslatedEs],
    f_spans: &[RootPostSpan],
    file: u64,
    post_lo: u64,
    post_hi: u64,
    out: &mut Vec<Piece>,
    prov: &mut EditProvenance,
) {
    if post_lo >= post_hi {
        return;
    }
    let mut pre_cur = 0u64;
    let mut post_cur = 0u64;
    for s in f_spans {
        let gap_len = s.pre_lo - pre_cur;
        let gap_post_lo = post_cur;
        let gap_post_hi = post_cur + gap_len;
        if gap_post_hi > post_lo && gap_post_lo < post_hi {
            let lo = gap_post_lo.max(post_lo);
            let hi = gap_post_hi.min(post_hi);
            let pre_a = pre_cur + (lo - gap_post_lo);
            let pre_b = pre_cur + (hi - gap_post_lo);
            if pre_a < pre_b {
                push_piece(out, Piece::Copy(Place { file, lo: pre_a, hi: pre_b }));
            }
        }
        if s.post_hi > post_lo && s.post_lo < post_hi {
            let sub_lo = post_lo.saturating_sub(s.post_lo);
            let sub_hi = post_hi.min(s.post_hi) - s.post_lo;
            slice_base_edit(&before[s.edit_idx], sub_lo, sub_hi, out, prov);
        }
        pre_cur = s.pre_hi;
        post_cur = s.post_hi;
        if post_cur >= post_hi {
            return;
        }
    }
    // The caller's validated post-image range bounds the final gap.
    let lo = post_cur.max(post_lo);
    if lo < post_hi {
        push_piece(
            out,
            Piece::Copy(Place {
                file,
                lo: pre_cur + (lo - post_cur),
                hi: pre_cur + (post_hi - post_cur),
            }),
        );
    }
}

fn slice_base_edit(
    edit: &TranslatedEs,
    sub_lo: u64,
    sub_hi: u64,
    out: &mut Vec<Piece>,
    prov: &mut EditProvenance,
) {
    prov.merge(&edit.prov);
    let mut cur = 0u64;
    for p in &edit.pieces {
        let piece_len = match p {
            Piece::Literal(b) => b.len() as u64,
            Piece::Spelled { text, .. }
            | Piece::Identifier { text, .. }
            | Piece::Dependent { text, .. } => text.len() as u64,
            Piece::Copy(c) => c.hi - c.lo,
        };
        let p_lo = cur;
        let p_hi = cur + piece_len;
        cur = p_hi;
        if p_hi <= sub_lo || p_lo >= sub_hi {
            continue;
        }
        let cut_lo = sub_lo.saturating_sub(p_lo);
        let cut_hi = sub_hi.min(p_hi) - p_lo;
        if cut_lo == 0 && cut_hi == piece_len {
            push_piece(out, p.clone());
            continue;
        }
        match p {
            Piece::Literal(b) => {
                push_piece(out, Piece::Literal(b[cut_lo as usize..cut_hi as usize].to_vec()));
            }
            Piece::Spelled { text, .. }
            | Piece::Identifier { text, .. }
            | Piece::Dependent { text, .. } => {
                // Partial slice of a tagged piece becomes literal bytes.
                push_piece(out, Piece::Literal(text[cut_lo as usize..cut_hi as usize].to_vec()));
            }
            Piece::Copy(c) => push_piece(
                out,
                Piece::Copy(Place { file: c.file, lo: c.lo + cut_lo, hi: c.lo + cut_hi }),
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers: adjacency normalization, piece coalescing, file remapping & pruning

/// Condition 3: merges any zero-width edit `(p, p)` that meets a replace edit
/// `(a, p)` or `(p, b)` (or another zero-width edit at `p`) into one flat edit
/// over the union, preserving exact piece order and unioning provenance.
fn normalize_zero_width_adjacency(
    items: Vec<(Edit, EditProvenance)>,
) -> (Vec<Edit>, Vec<EditProvenance>) {
    let mut out: Vec<(Edit, EditProvenance)> = Vec::with_capacity(items.len());
    for (e, p) in items {
        if e.lo == e.hi && e.pieces.is_empty() {
            continue;
        }
        if let Some((prev, prev_p)) = out.last_mut()
            && prev.file == e.file
        {
            let merge = if prev.lo == prev.hi && e.lo == e.hi && prev.lo == e.lo {
                // Two zero-width edits at the same offset: concatenate in order.
                true
            } else if prev.lo < prev.hi && e.lo == e.hi && prev.hi == e.lo {
                // Replace `[a, p)` followed by zero-width `[p, p)`: append pieces.
                true
            } else {
                // Zero-width `[p, p)` followed by replace `[p, b)`: prepend pieces.
                prev.lo == prev.hi && e.lo < e.hi && prev.lo == e.lo
            };
            if merge {
                for piece in e.pieces {
                    push_piece(&mut prev.pieces, piece);
                }
                prev.hi = prev.hi.max(e.hi);
                prev_p.merge(&p);
                prev.subjects.clone_from(&prev_p.subjects);
                prev.tiers = prev_p.tiers;
                prev.macro_site = prev_p.macro_sites.first().cloned();
                prev.notes = prev_p.notes.iter().take(FIRST_MAX).cloned().collect();
                prev.observers = prev.observers.max(e.observers).max(1);
                prev.votes = prev.votes.max(e.votes).max(prev.observers);
                merge_first(&mut prev.first, &e.first);
                prev.first.truncate(FIRST_MAX.min(prev.observers as usize));
                continue;
            }
        }
        out.push((e, p));
    }
    let (edits, prov): (Vec<_>, Vec<_>) = out.into_iter().unzip();
    (edits, prov)
}

fn push_piece(pieces: &mut Vec<Piece>, p: Piece) {
    match p {
        Piece::Literal(b) if b.is_empty() => {}
        Piece::Literal(b) => {
            if let Some(Piece::Literal(prev)) = pieces.last_mut() {
                prev.extend_from_slice(&b);
            } else {
                pieces.push(Piece::Literal(b));
            }
        }
        Piece::Copy(c) if c.lo >= c.hi => {}
        other => pieces.push(other),
    }
}

fn merge_first(dst: &mut Vec<Digest>, src: &[Digest]) {
    for d in src {
        if !dst.contains(d) {
            dst.push(*d);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn edit_from_provenance(
    file: u64,
    lo: u64,
    hi: u64,
    pieces: Vec<Piece>,
    prov: &EditProvenance,
    observers: u64,
    votes: u64,
    mut first: Vec<Digest>,
) -> Edit {
    let observers = observers.max(1);
    let votes = votes.max(observers);
    first.truncate(FIRST_MAX.min(observers as usize));
    Edit {
        file,
        lo,
        hi,
        pieces,
        subjects: prov.subjects.clone(),
        tiers: prov.tiers,
        macro_site: prov.macro_sites.first().cloned(),
        notes: prov.notes.iter().take(FIRST_MAX).cloned().collect(),
        observers,
        votes,
        first,
    }
}

fn remap_place(p: Place, remap: &[u64]) -> Place {
    Place { file: remap[p.file as usize], lo: p.lo, hi: p.hi }
}

fn remap_piece(p: &Piece, remap: &[u64]) -> Piece {
    match p {
        Piece::Copy(c) => Piece::Copy(remap_place(*c, remap)),
        other => other.clone(),
    }
}

fn remap_editset_files(set: &EditSet, new_files: &[FileRef], remap: &[u64]) -> EditSet {
    let mut out = set.clone();
    out.files = new_files.to_vec();
    for e in &mut out.edits {
        e.file = remap[e.file as usize];
        e.pieces = e.pieces.iter().map(|p| remap_piece(p, remap)).collect();
    }
    if let Some(flat) = &mut out.flat {
        let mut pairs: Vec<(Edit, EditProvenance)> = out
            .edits
            .into_iter()
            .zip(flat.provenance.iter().map(|p| p.remap_files(remap)))
            .collect();
        pairs.sort_by_key(|(e, _)| (e.file, e.lo, e.hi));
        let (edits, provenance): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
        out.edits = edits;
        flat.provenance = provenance;
        for row in &mut flat.cancelled {
            *row = row.remap_files(remap);
        }
    } else {
        out.edits.sort_by_key(|e| (e.file, e.lo, e.hi));
    }
    for c in &mut out.changed {
        c.place = remap_place(c.place, remap);
    }
    out.changed.sort_by(|a, b| (&a.key, &a.place, &a.reason).cmp(&(&b.key, &b.place, &b.reason)));
    for p in &mut out.kept {
        *p = remap_place(*p, remap);
    }
    out.kept.sort();
    for p in &mut out.unresolved {
        *p = remap_place(*p, remap);
    }
    out.unresolved.sort();
    for r in &mut out.unresolved_reasons {
        r.place = remap_place(r.place, remap);
    }
    out.unresolved_reasons
        .sort_by(|a, b| (&a.place, a.reason, &a.text).cmp(&(&b.place, b.reason, &b.text)));
    for r in &mut out.refusals {
        r.file = r.file.map(|f| remap[f as usize]);
        r.other = r.other.map(|p| remap_place(p, remap));
    }
    out.refusals.sort_by(slip_model::editset::Refusal::cmp_key);
    for rep in &mut out.reports {
        rep.report.place = rep.report.place.map(|p| remap_place(p, remap));
    }
    out.reports.sort_by(|a, b| a.report.cmp(&b.report));
    for f in &mut out.failures {
        if let Some(r) = &mut f.failure.refusal {
            r.subject = r.subject.map(|p| remap_place(p, remap));
        }
    }
    for s in &mut out.instances {
        s.instance.place = remap_place(s.instance.place, remap);
    }
    out.instances.sort_by(|a, b| a.instance.cmp(&b.instance));
    for s in &mut out.insertions.kept {
        s.file = remap[s.file as usize];
    }
    out.insertions.kept.sort();
    for s in &mut out.insertions.unresolved {
        s.file = remap[s.file as usize];
    }
    out.insertions.unresolved.sort();
    for r in &mut out.insertions.refusals {
        r.file = remap[r.file as usize];
        r.other = r.other.map(|p| remap_place(p, remap));
        if let Some(s) = &mut r.other_insert {
            s.file = remap[s.file as usize];
        }
    }
    out.insertions.refusals.sort_by(slip_model::editset::InsertRefusal::cmp_key);
    for p in &mut out.pins {
        match &mut p.site {
            slip_model::edits::PinSite::Range(pl) => *pl = remap_place(*pl, remap),
            slip_model::edits::PinSite::Insert(s) => s.file = remap[s.file as usize],
        }
    }
    out.pins.sort_by_key(|p| p.site);
    out
}

fn recompute_changed_in_force(set: &mut EditSet) {
    let e = &set.edits;
    let mut reach: Vec<u64> = Vec::with_capacity(e.len());
    for i in 0..e.len() {
        let before = if i > 0 && e[i - 1].file == e[i].file { reach[i - 1] } else { 0 };
        let hi = if e[i].lo < e[i].hi { e[i].hi } else { 0 };
        reach.push(before.max(hi));
    }
    for c in &mut set.changed {
        let p = &c.place;
        let n = e.partition_point(|t| (t.file, t.lo) < (p.file, p.hi));
        c.in_force = n > 0 && e[n - 1].file == p.file && reach[n - 1] > p.lo;
    }
}

fn prune_unmatched_instances(set: &mut EditSet) {
    let refusal_sites: BTreeSet<(u64, u64, u64)> =
        set.refusals.iter().filter_map(|r| Some((r.file?, r.lo, r.hi))).collect();
    let edit_sites: BTreeSet<(u64, u64, u64)> =
        set.edits.iter().map(|e| (e.file, e.lo, e.hi)).collect();
    set.instances.retain(|s| {
        let k = (s.instance.place.file, s.instance.place.lo, s.instance.place.hi);
        edit_sites.contains(&k) || refusal_sites.contains(&k)
    });
}

fn prune_unused_files(set: &mut EditSet) {
    let mut named = vec![false; set.files.len()];
    let mut mark = |f: u64| {
        if let Some(slot) = usize::try_from(f).ok().and_then(|i| named.get_mut(i)) {
            *slot = true;
        }
    };
    for e in &set.edits {
        mark(e.file);
        for p in &e.pieces {
            if let Piece::Copy(c) = p {
                mark(c.file);
            }
        }
    }
    for c in &set.changed {
        mark(c.place.file);
    }
    for p in set.kept.iter().chain(&set.unresolved) {
        mark(p.file);
    }
    for r in &set.refusals {
        if let Some(f) = r.file {
            mark(f);
        }
        if let Some(p) = &r.other {
            mark(p.file);
        }
    }
    for rep in &set.reports {
        if let Some(p) = &rep.report.place {
            mark(p.file);
        }
    }
    for f in &set.failures {
        if let Some(p) = f.failure.refusal.as_ref().and_then(|r| r.subject.as_ref()) {
            mark(p.file);
        }
    }
    for s in set.insertions.kept.iter().chain(&set.insertions.unresolved) {
        mark(s.file);
    }
    for r in &set.insertions.refusals {
        mark(r.file);
        if let Some(p) = &r.other {
            mark(p.file);
        }
        if let Some(s) = &r.other_insert {
            mark(s.file);
        }
    }
    if let Some(flat) = &set.flat {
        for p in flat.provenance.iter().chain(&flat.cancelled) {
            for o in &p.origins {
                mark(o.file);
            }
        }
    }
    if named.iter().all(|&n| n) {
        return;
    }
    let mut new_files = Vec::new();
    let mut remap = vec![0u64; set.files.len()];
    for (i, f) in set.files.iter().enumerate() {
        if named[i] {
            remap[i] = new_files.len() as u64;
            new_files.push(f.clone());
        }
    }
    *set = remap_editset_files(set, &new_files, &remap);
}

/// Settlement facts for the independent record oracle. Only the line-mode
/// destination span and inline decisions require the byte-stage implementation.
#[doc(hidden)]
pub type RootFacts = (slip_model::overlay::OverlaySpan, Vec<usize>, BTreeMap<usize, bool>);

#[doc(hidden)]
pub fn settled_roots(set: &EditSet, files: &dyn Files) -> Result<Vec<Vec<RootFacts>>, ApplyError> {
    let lay = layout_for_settle(set).map_err(map_layout_err)?;
    let mut work = Work::new(&lay);
    let mut facts = vec![Vec::new(); set.files.len()];
    for (file, dst) in facts.iter_mut().enumerate() {
        if lay.post_sizes[file].is_some() {
            let settled = work.post_image_settled(file, files)?;
            for root in settled.spans {
                dst.push((root.span, root.nodes, settled.inline_inserts.clone()));
            }
        }
    }
    Ok(facts)
}
