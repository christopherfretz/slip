//! `plan` and `build` (`spec/edits.md` §7.1): the layout of an accepted
//! edit set (the nesting of its edits, where each copy lands among them,
//! an order in which every expansion follows those it draws on, and the
//! length of every expansion), then the post-images built in that order.
//!
//! Nothing here recurses on the call stack: the nesting is built with a
//! stack of open edits, the order by an iterative depth-first search, and
//! the expansions in that order (`spec/landed/edits/WP-063.md` §1).

use std::cmp::Reverse;
use std::collections::BTreeSet;

use slip_model::Digest;
use slip_model::edits::Piece;
use slip_model::editset::{Edit, EditSet, InsertEdit, SetState};
use slip_model::formats;
use slip_model::hash::content_digest;
use slip_model::overlay::{Content, Obligation, Overlay, OverlayFile};

use crate::compose::Work;
use crate::{ApplyError, Built, Files};

/// The largest post-image apply builds, in bytes (§7.1 step 3).
pub const POST_MAX: u64 = 1 << 31;

/// One copy piece, placed among the edits of the file it copies from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CopyRef {
    /// Index into the set's `files`.
    pub file: usize,
    pub lo: u64,
    pub hi: u64,
    /// The container (an edit, or a file's root) whose children
    /// `first..end` are the edits properly inside `[lo, hi)` and within no
    /// other edit properly inside it.
    pub container: usize,
    pub first: usize,
    pub end: usize,
}

/// The layout of an accepted edit set: what `plan` computes and `build`
/// uses. Node indices `0..E` are the replace edits, `E..E+I` are the
/// insertion edits, and containers `0..E` are replace edits while `E + f`
/// is the root of file `f`.
#[derive(Debug)]
pub(crate) struct Layout<'a> {
    pub set: &'a EditSet,
    /// For each container (`0..E` replace edits, `E..E+F` file roots), the
    /// replace edits directly inside it, by `lo`.
    pub children: Vec<Vec<usize>>,
    /// The copy pieces of node `e` (`0..E+I`) are
    /// `copies[copy_at[e]..copy_at[e + 1]]`, in piece order.
    pub copy_at: Vec<usize>,
    pub copies: Vec<CopyRef>,
    /// For each copy `c`, the insertion nodes (`E + i`) directly carried by
    /// `c`, sorted by `(at.clamp(c.lo, c.hi), side, rank)`.
    pub carried_inserts: Vec<Vec<usize>>,
    /// For each file `f`, the insertion nodes (`E + i`) emitted at the file's
    /// root, sorted by `(at, side, rank)`.
    pub root_inserts: Vec<Vec<usize>>,
    /// Every node (`0..E+I`), each after the nodes it draws on and those
    /// inside it.
    pub order: Vec<usize>,
    /// The length of each node's expansion (exact for replaces when there are
    /// no insertions; lower bound otherwise).
    pub lengths: Vec<u64>,
    /// The post-image size of each file with an edit or insertion (exact when
    /// there are no insertions; lower bound otherwise).
    pub post_sizes: Vec<Option<u64>>,
}

impl Layout<'_> {
    pub fn edits(&self) -> usize {
        self.set.edits.len()
    }

    pub fn inserts(&self) -> usize {
        self.set.insertions.edits.len()
    }

    pub fn nodes(&self) -> usize {
        self.edits() + self.inserts()
    }

    pub fn edit(&self, e: usize) -> &Edit {
        &self.set.edits[e]
    }

    pub fn insert_edit(&self, node: usize) -> &InsertEdit {
        &self.set.insertions.edits[node - self.edits()]
    }

    pub fn pieces_of(&self, node: usize) -> &[Piece] {
        if node < self.edits() {
            &self.set.edits[node].pieces
        } else {
            &self.set.insertions.edits[node - self.edits()].pieces
        }
    }

    pub fn root(&self, file: usize) -> usize {
        self.edits() + file
    }

    pub fn copies_of(&self, e: usize) -> &[CopyRef] {
        &self.copies[self.copy_at[e]..self.copy_at[e + 1]]
    }

    pub fn copy_indices_of(&self, e: usize) -> std::ops::Range<usize> {
        self.copy_at[e]..self.copy_at[e + 1]
    }

    /// The edits a copy carries at its own level: properly inside its
    /// range and within no other edit properly inside it.
    pub fn carried(&self, c: &CopyRef) -> &[usize] {
        &self.children[c.container][c.first..c.end]
    }
}

fn invalid_node(lay: &Layout<'_>, node: usize, what: &str) -> ApplyError {
    if node < lay.edits() {
        ApplyError::Invalid(format!("sections.set.edits[{node}]: {what}"))
    } else {
        ApplyError::Invalid(format!("sections.insertions.edits[{}]: {what}", node - lay.edits()))
    }
}

/// Builds the layout and checks §7.1 step 2 and the length rule of step 3.
#[allow(
    clippy::many_single_char_names,
    clippy::too_many_lines,
    reason = "the names of the definitions"
)]
pub(crate) fn layout(set: &EditSet) -> Result<Layout<'_>, ApplyError> {
    if set.state != SetState::Accepted {
        return Err(ApplyError::NotAccepted);
    }
    set.validate().map_err(ApplyError::Invalid)?;
    let n = set.edits.len();
    let ni = set.insertions.edits.len();
    let ed = &set.edits;
    let ins_ed = &set.insertions.edits;
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n + set.files.len()];

    // The copy pieces, in node and piece order (replaces 0..n, then inserts
    // n..n+ni), and their target ranges.
    let mut copy_at = Vec::with_capacity(n + ni + 1);
    let mut copies = Vec::new();
    for e in ed {
        copy_at.push(copies.len());
        for p in &e.pieces {
            if let Piece::Copy(place) = p {
                copies.push(CopyRef {
                    file: place.file as usize,
                    lo: place.lo,
                    hi: place.hi,
                    container: usize::MAX,
                    first: 0,
                    end: 0,
                });
            }
        }
    }
    for ie in ins_ed {
        copy_at.push(copies.len());
        for p in &ie.pieces {
            if let Piece::Copy(place) = p {
                copies.push(CopyRef {
                    file: place.file as usize,
                    lo: place.lo,
                    hi: place.hi,
                    container: usize::MAX,
                    first: 0,
                    end: 0,
                });
            }
        }
    }
    copy_at.push(copies.len());
    let mut by_target: Vec<usize> = (0..copies.len()).collect();
    by_target.sort_by_key(|&c| (copies[c].file, copies[c].lo, Reverse(copies[c].hi)));

    // The nesting of each file's edits, and the innermost edit containing
    // each copied range: one sweep per file over its edits in pre-order
    // (lo ascending, hi descending) merged with the copied ranges in the
    // same order, an edit before a copy of its own range. Validation made
    // the edits of a file disjoint or nested and no copied range crossed
    // by an edit, so the open edits form a chain, and once those that end
    // at or before a start are closed, every open edit contains what
    // starts there.
    let mut next_copy = 0;
    let mut start = 0;
    while start < n || next_copy < by_target.len() {
        let file = match (ed.get(start), by_target.get(next_copy)) {
            (Some(e), Some(&c)) => (e.file as usize).min(copies[c].file),
            (Some(e), None) => e.file as usize,
            (None, Some(&c)) => copies[c].file,
            (None, None) => unreachable!("the loop runs while one list remains"),
        };
        let end = start + ed[start..].partition_point(|e| e.file as usize == file);
        let mut pre: Vec<usize> = (start..end).collect();
        pre.sort_by_key(|&x| (ed[x].lo, Reverse(ed[x].hi)));
        let copy_end =
            next_copy + by_target[next_copy..].partition_point(|&c| copies[c].file == file);
        let root = n + file;
        let mut open: Vec<usize> = Vec::new();
        let (mut i, mut j) = (0, next_copy);
        while i < pre.len() || j < copy_end {
            let take_edit = match (pre.get(i), by_target[..copy_end].get(j)) {
                (Some(&x), Some(&c)) => {
                    (ed[x].lo, Reverse(ed[x].hi)) <= (copies[c].lo, Reverse(copies[c].hi))
                }
                (Some(_), None) => true,
                _ => false,
            };
            let at = if take_edit { ed[pre[i]].lo } else { copies[by_target[j]].lo };
            while open.last().is_some_and(|&t| ed[t].hi <= at) {
                open.pop();
            }
            let container = open.last().copied().unwrap_or(root);
            if take_edit {
                children[container].push(pre[i]);
                open.push(pre[i]);
                i += 1;
            } else {
                copies[by_target[j]].container = container;
                j += 1;
            }
        }
        start = end;
        next_copy = copy_end;
    }
    for c in &mut copies {
        let sibs = &children[c.container];
        c.first = sibs.partition_point(|&m| ed[m].lo < c.lo);
        c.end = sibs.partition_point(|&m| ed[m].lo < c.hi);
        debug_assert!(
            sibs[c.first..c.end].iter().all(|&m| c.lo <= ed[m].lo
                && ed[m].hi <= c.hi
                && (ed[m].lo, ed[m].hi) != (c.lo, c.hi)),
            "a carried edit is properly inside its copy"
        );
    }

    // Place insertions onto the copies that carry them and onto file roots.
    let mut carried_inserts: Vec<Vec<usize>> = vec![Vec::new(); copies.len()];
    let mut root_inserts: Vec<Vec<usize>> = vec![Vec::new(); set.files.len()];
    if ni > 0 {
        let mut carried_anywhere = vec![false; ni];
        for (ci, c) in copies.iter().enumerate() {
            let f = c.file as u64;
            let ilo = ins_ed.partition_point(|ie| ie.file < f);
            let ihi = ins_ed.partition_point(|ie| ie.file <= f);
            let carried_reps = &children[c.container][c.first..c.end];
            for idx in ilo..ihi {
                let ie = &ins_ed[idx];
                if !(c.lo <= ie.token.lo && ie.token.hi <= c.hi) {
                    continue;
                }
                if carried_reps.iter().any(|&m| ed[m].lo < ie.at && ie.at < ed[m].hi) {
                    continue;
                }
                // If a replace edit `m` properly inside `c` replaces `ie.token`
                // and a copy inside `m` already carries `ie.token`, let that
                // inner copy emit `ie` so it is not emitted twice.
                let handled_by_inner_copy = carried_reps.iter().any(|&m| {
                    ed[m].lo <= ie.token.lo
                        && ie.token.hi <= ed[m].hi
                        && copies.iter().any(|c2| {
                            c2.file == c.file
                                && ed[m].lo <= c2.lo
                                && c2.hi <= ed[m].hi
                                && c2.lo <= ie.token.lo
                                && ie.token.hi <= c2.hi
                        })
                });
                if handled_by_inner_copy {
                    continue;
                }
                carried_inserts[ci].push(n + idx);
                carried_anywhere[idx] = true;
            }
            carried_inserts[ci].sort_by_key(|&node| {
                let ie = &ins_ed[node - n];
                (ie.at.clamp(c.lo, c.hi), ie.side, ie.rank)
            });
        }
        for (idx, ie) in ins_ed.iter().enumerate() {
            let f = ie.file as usize;
            let roots = &children[n + f];
            let strictly_inside = roots.iter().any(|&m| ed[m].lo < ie.at && ie.at < ed[m].hi);
            if strictly_inside {
                continue;
            }
            let token_replaced =
                roots.iter().any(|&m| ed[m].lo <= ie.token.lo && ie.token.hi <= ed[m].hi);
            if token_replaced && carried_anywhere[idx] {
                continue;
            }
            root_inserts[f].push(n + idx);
        }
        for list in &mut root_inserts {
            list.sort_by_key(|&node| {
                let ie = &ins_ed[node - n];
                (ie.at, ie.side, ie.rank)
            });
        }
    }

    let mut lay = Layout {
        set,
        children,
        copy_at,
        copies,
        carried_inserts,
        root_inserts,
        order: Vec::with_capacity(n + ni),
        lengths: vec![0; n + ni],
        post_sizes: vec![None; set.files.len()],
    };
    lay.order = order(&lay)?;
    effective(&lay)?;
    lengths(&mut lay)?;
    Ok(lay)
}

/// An iterative depth-first search over "is inside" and "carries in a
/// copy": its post-order puts each node after everything it draws on.
/// "Draws on" (§5.4) is "carries" followed by any number of "is inside",
/// so a cycle of it is exactly a cycle of this graph (`spec/landed/edits/
/// WP-063.md` §1); the first node found on one is reported.
fn order(lay: &Layout<'_>) -> Result<Vec<usize>, ApplyError> {
    let total = lay.nodes();
    let n = lay.edits();
    let mut color = vec![0u8; total]; // 0 unseen, 1 on the path, 2 done
    let mut out = Vec::with_capacity(total);
    // Frame: (node, stage, pos) where stage 0 = children (for replaces),
    // 1 + 2*k = carried replaces of k-th copy, 2 + 2*k = carried inserts of k-th copy.
    let mut stack: Vec<(usize, usize, usize)> = Vec::new();
    for s in 0..total {
        if color[s] != 0 {
            continue;
        }
        color[s] = 1;
        stack.push((s, 0, 0));
        while let Some(top) = stack.last_mut() {
            let e = top.0;
            let ncopies = lay.copy_at[e + 1] - lay.copy_at[e];
            let max_stage = 2 * ncopies;
            let next = loop {
                let list: &[usize] = if top.1 == 0 {
                    if e < n { &lay.children[e] } else { &[] }
                } else {
                    let c_idx = lay.copy_at[e] + (top.1 - 1) / 2;
                    if (top.1 - 1) % 2 == 0 {
                        lay.carried(&lay.copies[c_idx])
                    } else {
                        &lay.carried_inserts[c_idx]
                    }
                };
                if let Some(&m) = list.get(top.2) {
                    top.2 += 1;
                    break Some(m);
                }
                if top.1 == max_stage {
                    break None;
                }
                top.1 += 1;
                top.2 = 0;
            };
            match next {
                Some(m) if color[m] == 1 => {
                    return Err(invalid_node(
                        lay,
                        m,
                        "the edit draws on itself, directly or through a chain of copies",
                    ));
                }
                Some(m) if color[m] == 0 => {
                    color[m] = 1;
                    stack.push((m, 0, 0));
                }
                Some(_) => {}
                None => {
                    color[e] = 2;
                    out.push(e);
                    stack.pop();
                }
            }
        }
    }
    Ok(out)
}

/// §5.5: an edit or insertion is effective if it is at root, or carried by a
/// copy of an effective edit or insertion. Every edit and insertion must be.
fn effective(lay: &Layout<'_>) -> Result<(), ApplyError> {
    let total = lay.nodes();
    let mut eff = vec![false; total];
    let mut queue: Vec<usize> = Vec::new();
    for f in 0..lay.set.files.len() {
        for &r in &lay.children[lay.root(f)] {
            eff[r] = true;
            queue.push(r);
        }
        for &r in &lay.root_inserts[f] {
            eff[r] = true;
            queue.push(r);
        }
    }
    while let Some(e) = queue.pop() {
        for c_idx in lay.copy_indices_of(e) {
            for &m in lay.carried(&lay.copies[c_idx]) {
                if !eff[m] {
                    eff[m] = true;
                    queue.push(m);
                }
            }
            for &m in &lay.carried_inserts[c_idx] {
                if !eff[m] {
                    eff[m] = true;
                    queue.push(m);
                }
            }
        }
    }
    match eff.iter().position(|&x| !x) {
        Some(e) => Err(invalid_node(
            lay,
            e,
            "the edit is not effective: it is inside another edit and no copy carries it",
        )),
        None => Ok(()),
    }
}

/// The length of a copy's text: its range less the edits it carries, plus
/// their expansions and carried insertions' expansions (lower bound when
/// insertions add indentation/newlines).
fn copy_length(lay: &Layout<'_>, c: &CopyRef, carried_ins: &[usize]) -> u64 {
    let mut len = c.hi - c.lo;
    let mut grown = 0u64;
    for &m in lay.carried(c) {
        let e = lay.edit(m);
        len -= e.hi - e.lo;
        grown = grown.saturating_add(lay.lengths[m]);
    }
    for &m in carried_ins {
        grown = grown.saturating_add(lay.lengths[m]);
    }
    len.saturating_add(grown)
}

/// The expansion lengths in `order`, then each post-image's size;
/// `TooLarge` for the first file, by path, whose post-image passes
/// [`POST_MAX`]. Every edit is effective, so every expansion is part of
/// some post-image, and one that passes the bound makes its file pass it.
fn lengths(lay: &mut Layout<'_>) -> Result<(), ApplyError> {
    for k in 0..lay.order.len() {
        let e = lay.order[k];
        let mut len = 0u64;
        let mut copy = lay.copy_at[e];
        for p in lay.pieces_of(e) {
            let add = match p {
                Piece::Literal(b) => b.len() as u64,
                Piece::Spelled { text, .. } | Piece::Identifier { text, .. } => text.len() as u64,
                Piece::Copy(_) => {
                    let ci = copy;
                    copy += 1;
                    copy_length(lay, &lay.copies[ci], &lay.carried_inserts[ci])
                }
            };
            len = len.saturating_add(add);
        }
        lay.lengths[e] = len;
    }
    for f in 0..lay.set.files.len() {
        let roots = &lay.children[lay.root(f)];
        let root_ins = &lay.root_inserts[f];
        if roots.is_empty() && root_ins.is_empty() {
            continue;
        }
        let file = &lay.set.files[f];
        let size = copy_length(
            lay,
            &CopyRef {
                file: f,
                lo: 0,
                hi: file.size,
                container: lay.root(f),
                first: 0,
                end: roots.len(),
            },
            root_ins,
        );
        if size > POST_MAX {
            return Err(ApplyError::TooLarge(file.path.clone()));
        }
        lay.post_sizes[f] = Some(size);
    }
    Ok(())
}

/// §7.1 steps 2 and 3 without the files' bytes.
pub fn plan(set: &EditSet) -> Result<Vec<u64>, ApplyError> {
    let lay = layout(set)?;
    Ok(lay.lengths[..lay.edits()].to_vec())
}

/// An overlay names a file once (`spec/edits.md` §7.1; WP-074's second
/// review, F1): two files of `set` that are one file now (the same device
/// and inode: two hard links) would give it two post-images. `Invalid`
/// naming both paths, in path order, for the first such pair; a path that
/// finds nothing is left to the reads after (`StaleFile`). One `stat` per
/// file of the set. What the builder asks first, before any post-image is
/// made or handed to its sink, and what `slip reduce` asks of the edit
/// set it makes before publishing it.
pub fn one_name_per_file(set: &EditSet, files: &dyn Files) -> Result<(), ApplyError> {
    let mut seen: std::collections::HashMap<(u64, u64), usize> = std::collections::HashMap::new();
    for (f, file) in set.files.iter().enumerate() {
        let id = files
            .identity(&file.path)
            .map_err(|e| ApplyError::Io(file.path.clone(), e.to_string()))?;
        let Some(id) = id else { continue };
        if let Some(&g) = seen.get(&id) {
            return Err(ApplyError::Invalid(format!(
                "{} and {} are one file (device {}, inode {}): an overlay names a file once \
                 (spec/edits.md §7.1)",
                String::from_utf8_lossy(&set.files[g].path),
                String::from_utf8_lossy(&file.path),
                id.0,
                id.1
            )));
        }
        seen.insert(id, f);
    }
    Ok(())
}

/// §7.1: the overlay and the post-image bytes, collected.
pub fn build(set: &EditSet, set_id: Digest, files: &dyn Files) -> Result<Built, ApplyError> {
    let mut blobs = Vec::new();
    let overlay = build_into(set, set_id, files, &mut |f, bytes| {
        blobs.push((f.post.content, bytes.to_vec()));
        Ok(())
    })?;
    Ok(Built { overlay, blobs })
}

/// `build` with a sink: called once per overlay file, in path order, with
/// the post-image bytes. On an error the sink may have been called for
/// the files before (`spec/landed/edits/WP-063.md` §2); never for a set
/// two of whose files are one file ([`one_name_per_file`], asked first).
pub fn build_into(
    set: &EditSet,
    set_id: Digest,
    files: &dyn Files,
    sink: &mut dyn FnMut(&OverlayFile, &[u8]) -> std::io::Result<()>,
) -> Result<Overlay, ApplyError> {
    let lay = layout(set)?;
    match formats::content_id(&set.to_bytes()) {
        Ok(id) if id == set_id => {}
        _ => {
            return Err(ApplyError::Invalid(
                "the edit set id is not the content id of the edit set".to_string(),
            ));
        }
    }
    one_name_per_file(set, files)?;
    let mut work = Work::new(&lay);
    let mut out_files = Vec::new();
    let mut spellings = Vec::new();
    for f in 0..set.files.len() {
        let Some(planned_size) = lay.post_sizes[f] else { continue };
        let (post, spells) = work.post_image(f, files)?;
        let size = post.len() as u64;
        if size > POST_MAX {
            return Err(ApplyError::TooLarge(set.files[f].path.clone()));
        }
        if set.insertions.edits.is_empty() {
            assert_eq!(size, planned_size, "a post-image has the length plan computed");
        }
        let file = &set.files[f];
        let entry = OverlayFile {
            path: file.path.clone(),
            pre: Content { size: file.size, content: file.content },
            post: Content { size, content: content_digest(&post) },
        };
        sink(&entry, &post).map_err(|e| ApplyError::Io(file.path.clone(), e.to_string()))?;
        let index = out_files.len() as u64;
        spellings.extend(spells.into_iter().map(|(lo, hi, key)| Obligation {
            file: index,
            lo,
            hi,
            key,
        }));
        out_files.push(entry);
    }
    spellings.sort_unstable();
    assert!(
        spellings.windows(2).all(|w| w[0] < w[1]),
        "two landings of spelled text are distinct ranges of a post-image"
    );
    let overlay = Overlay { edits: set_id, files: out_files, spellings };
    debug_assert_eq!(overlay.validate(), Ok(()), "build makes a valid overlay");
    Ok(overlay)
}

/// Reads one file of the pre-image and checks it against its `FileRef`.
pub(crate) fn read_checked(
    set: &EditSet,
    f: usize,
    files: &dyn Files,
) -> Result<Vec<u8>, ApplyError> {
    let file = &set.files[f];
    match files.read(&file.path) {
        Ok(bytes) if bytes.len() as u64 == file.size && content_digest(&bytes) == file.content => {
            Ok(bytes)
        }
        _ => Err(ApplyError::StaleFile(file.path.clone())),
    }
}

/// The files a post-image needs: its own and those its edits and insertions
/// copy from, through every carried edit and insertion.
pub(crate) fn files_needed(lay: &Layout<'_>, f: usize, needed: &[usize]) -> BTreeSet<usize> {
    let mut out = BTreeSet::from([f]);
    for &e in needed {
        out.extend(lay.copies_of(e).iter().map(|c| c.file));
    }
    out
}
