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

mod records;

use std::collections::{BTreeMap, BTreeSet};

use slip_model::FileRef;
use slip_model::edits::{Piece, Place};
use slip_model::editset::{EditSet, SetState};
use slip_model::formats;
use slip_model::hash::content_digest;
use slip_model::landings::{Layout, LayoutError, layout, layout_for_settle};

use crate::build::read_file_checked;
use crate::compose::{PieceTag, Work};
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
/// settling path against `files` (the base image of `set`). Copies that overlap an output edit
/// are frozen to their original bytes.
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
    let original = EditSet::original_image(set.plan, set.transform);
    flatten_with_rungs(&original, set, pass, edit_rungs, insert_rungs, files)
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
    compose(base, next, pass, next_edit_rungs, next_insert_rungs, t0_files, false)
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
    compose(
        base,
        next,
        pass,
        &vec![0; next.edits.len()],
        &vec![0; next.insertions.edits.len()],
        t0_files,
        true,
    )
}

fn compose(
    base: &EditSet,
    next: &EditSet,
    pass: u64,
    edit_rungs: &[u64],
    insert_rungs: &[u64],
    files: &dyn Files,
    force_materialized: bool,
) -> Result<EditSet, ApplyError> {
    if pass == 0 {
        return Err(ApplyError::Invalid("flatten pass must be at least 1".to_owned()));
    }
    if base.state != SetState::Accepted || next.state != SetState::Accepted {
        return Err(ApplyError::NotAccepted);
    }
    if next.is_flat() {
        return Err(ApplyError::Invalid("expected a raw pass, got a flat history".to_owned()));
    }
    if edit_rungs.len() != next.edits.len() || insert_rungs.len() != next.insertions.edits.len() {
        return Err(ApplyError::Invalid(
            "rungs must be parallel to edits and insertions".to_owned(),
        ));
    }
    let lifted;
    let base = if base.is_flat() {
        base
    } else {
        lifted = settle_to_flat(base, 1, files)?;
        &lifted
    };
    let prior = layout(base).map_err(map_layout_err)?;
    let unit;
    let source = if records::is_empty_step(next) {
        unit = EditSet::original_image(next.plan, next.transform);
        &unit
    } else {
        next
    };
    let raw = layout_for_settle(source).map_err(map_layout_err)?;
    let (refs, base_files, pass_files) = unify_files(base, next);
    let mut spans = vec![Vec::new(); refs.len()];
    for (f, &index) in base_files.iter().enumerate() {
        spans[index as usize] = build_root_post_spans(&prior, &prior.children[prior.root(f)]);
    }
    let before: Vec<_> = base
        .edits
        .iter()
        .enumerate()
        .map(|(i, e)| TranslatedEs {
            file: base_files[e.file as usize],
            lo: e.lo,
            hi: e.hi,
            pieces: e.pieces.iter().map(|p| remap_piece(p, &base_files)).collect(),
            members: Members { earlier: vec![i], nodes: vec![] },
        })
        .collect();
    let lifted = lift(base, &raw, &pass_files, refs.len(), files)?;
    let mut roots = Vec::new();
    for (f, mut rows) in lifted.rows.into_iter().enumerate() {
        for e in &mut rows {
            for p in std::mem::take(&mut e.pieces) {
                if let Piece::Copy(c) = p {
                    slice_t1_range(
                        &before,
                        &spans[c.file as usize],
                        c.file,
                        c.lo,
                        c.hi,
                        &mut e.pieces,
                    );
                } else {
                    push_piece(&mut e.pieces, p);
                }
            }
        }
        compose_file_roots(f as u64, &before, &spans[f], &rows, &mut roots);
    }
    let mut roots = normalize(roots);
    freeze_sources(&refs, &mut roots, files, force_materialized)?;
    let context = records::Context {
        base,
        raw: &raw,
        pass,
        edit_rungs,
        insert_rungs,
        base_files: &base_files,
        pass_files: &pass_files,
        spans: &spans,
        inline: &lifted.inline,
    };
    context.assemble(next, refs, roots, lifted.empty)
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

/// Indices only. No records are read while computing the output pieces.
#[derive(Clone, Default)]
struct Members {
    earlier: Vec<usize>,
    nodes: Vec<usize>,
}

#[derive(Clone)]
struct TranslatedEs {
    file: u64,
    lo: u64,
    hi: u64,
    pieces: Vec<Piece>,
    members: Members,
}

struct Lifted {
    rows: Vec<Vec<TranslatedEs>>,
    inline: Vec<BTreeMap<usize, bool>>,
    // Empty root insertions disappear from the overlay. Keep their nodes
    // for cancellation, without manufacturing a span.
    empty: Vec<usize>,
}

fn lift(
    base: &EditSet,
    lay: &Layout<'_>,
    remap: &[u64],
    count: usize,
    files: &dyn Files,
) -> Result<Lifted, ApplyError> {
    let mut out =
        Lifted { rows: vec![vec![]; count], inline: vec![BTreeMap::new(); count], empty: vec![] };
    let mut expanded = expand_copies(lay, remap);
    let previous = if lay.inserts() == 0 { None } else { Some(overlay_files_of(base, files)?) };
    let mut work = Work::new(lay);
    for (f, &file) in remap.iter().enumerate() {
        if lay.post_sizes[f].is_none() {
            continue;
        }
        let rows = &mut out.rows[file as usize];
        let mut symbolic = |node: usize| {
            let e = lay.edit(node);
            TranslatedEs {
                file,
                lo: e.lo,
                hi: e.hi,
                pieces: std::mem::take(&mut expanded[node]),
                members: Members { earlier: vec![], nodes: vec![node] },
            }
        };
        if let Some(prev) = &previous {
            let settled = work.post_image_settled(f, prev)?;
            out.inline[file as usize] = settled.inline_inserts;
            let mut empty: BTreeSet<_> = lay.root_inserts[f].iter().copied().collect();
            for root in settled.spans {
                if root.has_insertions {
                    for n in &root.nodes {
                        empty.remove(n);
                    }
                    let s = root.span;
                    rows.push(TranslatedEs {
                        file,
                        lo: s.pre_lo,
                        hi: s.pre_hi,
                        pieces: slice_settled_pieces(
                            &settled.bytes,
                            &settled.tags,
                            s.post_lo,
                            s.post_hi,
                        ),
                        members: Members { earlier: vec![], nodes: root.nodes },
                    });
                } else {
                    rows.extend(root.nodes.into_iter().map(&mut symbolic));
                }
            }
            out.empty.extend(empty);
        } else {
            rows.extend(lay.children[lay.root(f)].iter().copied().map(symbolic));
        }
    }
    Ok(out)
}

/// Expand carried replacements once in dependency order. A root carrying
/// insertion marks takes its actual settled pieces at its own destination.
fn expand_copies(lay: &Layout<'_>, remap: &[u64]) -> Vec<Vec<Piece>> {
    let mut rows: Vec<Vec<Piece>> = vec![vec![]; lay.edits()];
    for &idx in &lay.order {
        if idx >= lay.edits() {
            continue;
        }
        let mut copies = lay.copy_indices_of(idx);
        let mut pieces = Vec::new();
        for p in &lay.edit(idx).pieces {
            let Piece::Copy(c) = p else {
                push_piece(&mut pieces, p.clone());
                continue;
            };
            let copy = &lay.copies[copies.next().expect("layout has one entry per copy")];
            let file = remap[c.file as usize];
            let mut lo = c.lo;
            for &child in lay.carried(copy) {
                let edit = lay.edit(child);
                push_piece(&mut pieces, Piece::Copy(Place { file, lo, hi: edit.lo }));
                for p in &rows[child] {
                    push_piece(&mut pieces, p.clone());
                }
                lo = edit.hi;
            }
            push_piece(&mut pieces, Piece::Copy(Place { file, lo, hi: c.hi }));
        }
        rows[idx] = pieces;
    }
    rows
}
/// Remaining source slices are raw T(0) bytes. Materialize any that
/// overlap an output edit, including a zero-width one at the low end.
/// Otherwise an ordinary apply could expand the same edit a second time.
fn freeze_sources(
    refs: &[FileRef],
    edits: &mut [TranslatedEs],
    files: &dyn Files,
    force: bool,
) -> Result<(), ApplyError> {
    let ranges: Vec<_> = edits.iter().map(|e| (e.file, e.lo, e.hi)).collect();
    let mut cache = BTreeMap::new();
    for e in edits {
        for p in std::mem::take(&mut e.pieces) {
            if let Piece::Copy(c) = &p {
                let i = ranges.partition_point(|&(f, lo, hi)| {
                    (f, hi) < (c.file, c.lo) || (f == c.file && hi == c.lo && lo < hi)
                });
                if force || ranges.get(i).is_some_and(|&(file, lo, _)| file == c.file && lo < c.hi)
                {
                    let f = c.file as usize;
                    if let std::collections::btree_map::Entry::Vacant(entry) = cache.entry(f) {
                        entry.insert(read_file_checked(&refs[f], files)?);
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

/// Whether `R` (with `pre` and `post` spans) interacts with `E` (with `T(k-1)`
/// range `[e.lo, e.hi)`).
fn spans_interact(r: RootPostSpan, e_lo: u64, e_hi: u64) -> bool {
    let r_zero_pre = r.pre_lo == r.pre_hi;
    let e_zero = e_lo == e_hi;
    if r_zero_pre || e_zero {
        // A zero-width edit on either side interacts whenever its offset
        // touches the other's closed post-interval (Condition 3).
        e_lo <= r.post_hi && r.post_lo <= e_hi
    } else {
        // Strict overlap also handles a deletion's seam.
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
    out: &mut Vec<TranslatedEs>,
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
            out.push(before[r.edit_idx].clone());
            ri += 1;
            continue;
        }
        if ri >= f_spans.len() || !spans_interact(f_spans[ri], es[ei].lo, es[ei].hi) {
            let e = &es[ei];
            let lo = post_to_pre_in_gap(f_spans, e.lo, false);
            let hi = if e.lo == e.hi { lo } else { post_to_pre_in_gap(f_spans, e.hi, true) };
            out.push(TranslatedEs {
                file,
                lo,
                hi,
                pieces: e.pieces.clone(),
                members: e.members.clone(),
            });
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
    out: &mut Vec<TranslatedEs>,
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
    let mut members =
        Members { earlier: base_cluster.iter().map(|r| r.edit_idx).collect(), nodes: vec![] };
    let mut cur = cluster_post_lo;
    for e in next_cluster {
        if cur < e.lo {
            slice_t1_range(before, f_spans, file, cur, e.lo, &mut pieces);
        }
        for p in &e.pieces {
            push_piece(&mut pieces, p.clone());
        }
        members.nodes.extend_from_slice(&e.members.nodes);
        cur = e.hi;
    }
    if cur < cluster_post_hi {
        slice_t1_range(before, f_spans, file, cur, cluster_post_hi, &mut pieces);
    }
    if cluster_pre_lo != cluster_pre_hi || !pieces.is_empty() {
        out.push(TranslatedEs { file, lo: cluster_pre_lo, hi: cluster_pre_hi, pieces, members });
    }
}

/// Slice a range of the previous image into pieces over T(0).
fn slice_t1_range(
    before: &[TranslatedEs],
    f_spans: &[RootPostSpan],
    file: u64,
    post_lo: u64,
    post_hi: u64,
    out: &mut Vec<Piece>,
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
            slice_base_edit(&before[s.edit_idx], sub_lo, sub_hi, out);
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

fn slice_base_edit(edit: &TranslatedEs, sub_lo: u64, sub_hi: u64, out: &mut Vec<Piece>) {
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

/// The overlay has one span for touching deletions, and zero-width
/// neighbours share an edit. Concatenate their members in byte order.
fn normalize(mut items: Vec<TranslatedEs>) -> Vec<TranslatedEs> {
    items.sort_by_key(|e| (e.file, e.lo, e.hi));
    let mut out: Vec<TranslatedEs> = Vec::with_capacity(items.len());
    for mut e in items {
        if let Some(prev) = out.last_mut()
            && prev.file == e.file
            && prev.hi == e.lo
            && (prev.lo == prev.hi
                || e.lo == e.hi
                || (prev.pieces.is_empty() && e.pieces.is_empty()))
        {
            for piece in e.pieces {
                push_piece(&mut prev.pieces, piece);
            }
            prev.hi = e.hi;
            prev.members.earlier.append(&mut e.members.earlier);
            prev.members.nodes.append(&mut e.members.nodes);
        } else {
            out.push(e);
        }
    }
    out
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

fn remap_place(p: Place, remap: &[u64]) -> Place {
    Place { file: remap[p.file as usize], lo: p.lo, hi: p.hi }
}

fn remap_piece(p: &Piece, remap: &[u64]) -> Piece {
    match p {
        Piece::Copy(c) => Piece::Copy(remap_place(*c, remap)),
        other => other.clone(),
    }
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

/// R1's empty-expansion control also needs the inline facts when the
/// destination has no post-image spans to which they could be attached.
#[doc(hidden)]
pub fn settled_inline(
    set: &EditSet,
    files: &dyn Files,
    file: usize,
) -> Result<BTreeMap<usize, bool>, ApplyError> {
    let lay = layout_for_settle(set).map_err(map_layout_err)?;
    if !matches!(lay.post_sizes.get(file), Some(Some(_))) {
        return Err(ApplyError::Invalid("expected an edited destination".into()));
    }
    Ok(Work::new(&lay).post_image_settled(file, files)?.inline_inserts)
}
