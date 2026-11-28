//! The layout of an accepted edit set and where its pieces land in the
//! post-images (`spec/edits.md` §7.1, `spec/landed/edits/WP-154.md` §5.2).
//!
//! One implementation shared by `slip_apply` (for post-image sizes, expansion
//! order and spelled-entity obligations) and `slip_reduce` (for declared
//! dependent tokens). Nothing here reads file bytes or recurses on the call
//! stack.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::fmt;

use crate::edits::{KeyId, Piece};
use crate::editset::{Edit, EditSet, SetState};

/// The largest post-image apply builds, in bytes (`spec/edits.md` §7.1 step 3).
pub const POST_MAX: u64 = 1 << 31;

/// Why an edit set has no layout (`spec/edits.md` §7.1 steps 1–3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    /// The edit set is `Refused`, not `Accepted`.
    NotAccepted,
    /// The edit set does not validate, has a copy cycle, or has an ineffective edit.
    Invalid(String),
    /// A post-image would exceed [`POST_MAX`] bytes; names its path.
    TooLarge(Vec<u8>),
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayoutError::NotAccepted => write!(f, "the edit set is refused, not accepted"),
            LayoutError::Invalid(s) => f.write_str(s),
            LayoutError::TooLarge(p) => {
                write!(
                    f,
                    "post-image of {} would exceed {POST_MAX} bytes",
                    String::from_utf8_lossy(p)
                )
            }
        }
    }
}

impl std::error::Error for LayoutError {}

/// One copy piece, placed among the edits of the file it copies from.
#[derive(Clone, Copy, Debug)]
pub struct CopyRef {
    /// Index into the set's `files`.
    pub file: usize,
    pub lo: u64,
    pub hi: u64,
    /// The container (an edit, or a file's root) whose children `first..end`
    /// are the edits properly inside `[lo, hi)` and within no other edit
    /// properly inside it.
    pub container: usize,
    pub first: usize,
    pub end: usize,
}

/// The layout of an accepted edit set: nesting of edits, where each copy lands
/// among them, topological order of expansions, and expansion / post-image
/// lengths. Containers `0..E` are the edits, `E + f` the root of file `f`.
#[derive(Debug)]
pub struct Layout<'a> {
    pub set: &'a EditSet,
    /// For each container, the edits directly inside it, by `lo`.
    pub children: Vec<Vec<usize>>,
    /// The copy pieces of edit `e` are `copies[copy_at[e]..copy_at[e + 1]]`,
    /// in piece order.
    pub copy_at: Vec<usize>,
    pub copies: Vec<CopyRef>,
    /// Every edit, each after the edits it draws on and those inside it.
    pub order: Vec<usize>,
    /// The length of each edit's expansion (at most [`POST_MAX`]).
    pub lengths: Vec<u64>,
    /// The post-image size of each file with an edit (`None` for files with none).
    pub post_sizes: Vec<Option<u64>>,
}

/// Where a spelled piece (or an identifier piece with a key) lands in a post-image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpelledLanding {
    /// Index into `EditSet::files`.
    pub file: usize,
    pub lo: u64,
    pub hi: u64,
    pub key: KeyId,
}

/// Where a dependent piece lands in a post-image (`spec/landed/edits/WP-154.md` §5.2).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DependentLanding {
    /// Index into `EditSet::files`.
    pub file: usize,
    pub lo: u64,
    pub hi: u64,
    pub was: Vec<u8>,
    pub now: Vec<u8>,
    /// Index into `EditSet::edits` of the edit the piece came from.
    pub edit: usize,
}

/// Every spelled and dependent landing of an edit set, each sorted by `(file, lo)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Landings {
    pub spelled: Vec<SpelledLanding>,
    pub dependent: Vec<DependentLanding>,
}

impl Layout<'_> {
    pub fn edits(&self) -> usize {
        self.set.edits.len()
    }

    pub fn edit(&self, e: usize) -> &Edit {
        &self.set.edits[e]
    }

    pub fn root(&self, file: usize) -> usize {
        self.edits() + file
    }

    pub fn copies_of(&self, e: usize) -> &[CopyRef] {
        &self.copies[self.copy_at[e]..self.copy_at[e + 1]]
    }

    /// The edits a copy carries at its own level: properly inside its range
    /// and within no other edit properly inside it.
    pub fn carried(&self, c: &CopyRef) -> &[usize] {
        &self.children[c.container][c.first..c.end]
    }

    /// The files a post-image needs: its own and those its edits copy from,
    /// through every carried edit.
    pub fn files_needed(&self, f: usize, needed: &[usize]) -> BTreeSet<usize> {
        let mut out = BTreeSet::from([f]);
        for &e in needed {
            out.extend(self.copies_of(e).iter().map(|c| c.file));
        }
        out
    }

    /// Computes every spelled and dependent landing across all files that have
    /// an edit, without reading any file bytes.
    pub fn landings(&self) -> Landings {
        type ExpDep = (u64, u64, Vec<u8>, Vec<u8>, usize);
        let n = self.edits();
        let mut exp_spelled: Vec<Vec<(u64, u64, KeyId)>> = vec![Vec::new(); n];
        let mut exp_dep: Vec<Vec<ExpDep>> = vec![Vec::new(); n];

        for &e in &self.order {
            let mut pos = 0u64;
            let mut sp = Vec::new();
            let mut dp = Vec::new();
            let mut copy = self.copy_at[e];
            for p in &self.set.edits[e].pieces {
                match p {
                    Piece::Literal(b) => {
                        pos += b.len() as u64;
                    }
                    Piece::Spelled { key, text } => {
                        let hi = pos + text.len() as u64;
                        sp.push((pos, hi, *key));
                        pos = hi;
                    }
                    Piece::Identifier { text, key } => {
                        let hi = pos + text.len() as u64;
                        if let Some(key) = key {
                            sp.push((pos, hi, *key));
                        }
                        pos = hi;
                    }
                    Piece::Dependent { text, was } => {
                        let hi = pos + text.len() as u64;
                        dp.push((pos, hi, was.clone(), text.clone(), e));
                        pos = hi;
                    }
                    Piece::Copy(_) => {
                        let c = &self.copies[copy];
                        copy += 1;
                        let mut at = c.lo;
                        for &m in self.carried(c) {
                            let me = self.edit(m);
                            pos += me.lo - at;
                            for &(lo, hi, key) in &exp_spelled[m] {
                                sp.push((lo + pos, hi + pos, key));
                            }
                            for (lo, hi, was, now, edit) in &exp_dep[m] {
                                dp.push((lo + pos, hi + pos, was.clone(), now.clone(), *edit));
                            }
                            pos += self.lengths[m];
                            at = me.hi;
                        }
                        pos += c.hi - at;
                    }
                }
            }
            debug_assert_eq!(
                pos, self.lengths[e],
                "expansion landing length matches planned length"
            );
            exp_spelled[e] = sp;
            exp_dep[e] = dp;
        }

        let mut spelled = Vec::new();
        let mut dependent = Vec::new();
        for f in 0..self.set.files.len() {
            let Some(post_size) = self.post_sizes[f] else { continue };
            let mut pos = 0u64;
            let mut at = 0u64;
            for &m in &self.children[self.root(f)] {
                let me = self.edit(m);
                pos += me.lo - at;
                for &(lo, hi, key) in &exp_spelled[m] {
                    spelled.push(SpelledLanding { file: f, lo: lo + pos, hi: hi + pos, key });
                }
                for (lo, hi, was, now, edit) in &exp_dep[m] {
                    dependent.push(DependentLanding {
                        file: f,
                        lo: lo + pos,
                        hi: hi + pos,
                        was: was.clone(),
                        now: now.clone(),
                        edit: *edit,
                    });
                }
                pos += self.lengths[m];
                at = me.hi;
            }
            pos += self.set.files[f].size - at;
            debug_assert_eq!(pos, post_size, "post-image landing length matches planned size");
        }
        Landings { spelled, dependent }
    }
}

fn invalid_edit(e: usize, what: &str) -> LayoutError {
    LayoutError::Invalid(format!("sections.set.edits[{e}]: {what}"))
}

/// Builds the layout of an accepted edit set and checks §7.1 step 2 (no cycle,
/// every edit effective) and step 3 (post-image sizes within [`POST_MAX`]).
#[allow(clippy::many_single_char_names, reason = "the names of the definitions")]
pub fn layout(set: &EditSet) -> Result<Layout<'_>, LayoutError> {
    if set.state != SetState::Accepted {
        return Err(LayoutError::NotAccepted);
    }
    set.validate().map_err(LayoutError::Invalid)?;
    let n = set.edits.len();
    let ed = &set.edits;
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n + set.files.len()];

    let mut copy_at = Vec::with_capacity(n + 1);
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
    copy_at.push(copies.len());
    let mut by_target: Vec<usize> = (0..copies.len()).collect();
    by_target.sort_by_key(|&c| (copies[c].file, copies[c].lo, Reverse(copies[c].hi)));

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
    let mut lay = Layout {
        set,
        children,
        copy_at,
        copies,
        order: Vec::with_capacity(n),
        lengths: vec![0; n],
        post_sizes: vec![None; set.files.len()],
    };
    lay.order = order(&lay)?;
    effective(&lay)?;
    lengths(&mut lay)?;
    Ok(lay)
}

/// Computes all spelled and dependent landings of an accepted edit set without
/// reading any file bytes.
pub fn landings(set: &EditSet) -> Result<Landings, LayoutError> {
    Ok(layout(set)?.landings())
}

fn order(lay: &Layout<'_>) -> Result<Vec<usize>, LayoutError> {
    let n = lay.edits();
    let mut color = vec![0u8; n];
    let mut out = Vec::with_capacity(n);
    let mut stack: Vec<(usize, usize, usize)> = Vec::new();
    for s in 0..n {
        if color[s] != 0 {
            continue;
        }
        color[s] = 1;
        stack.push((s, 0, 0));
        while let Some(top) = stack.last_mut() {
            let e = top.0;
            let ncopies = lay.copy_at[e + 1] - lay.copy_at[e];
            let next = loop {
                let list: &[usize] = if top.1 == 0 {
                    &lay.children[e]
                } else {
                    lay.carried(&lay.copies[lay.copy_at[e] + top.1 - 1])
                };
                if let Some(&m) = list.get(top.2) {
                    top.2 += 1;
                    break Some(m);
                }
                if top.1 == ncopies {
                    break None;
                }
                top.1 += 1;
                top.2 = 0;
            };
            match next {
                Some(m) if color[m] == 1 => {
                    return Err(invalid_edit(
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

fn effective(lay: &Layout<'_>) -> Result<(), LayoutError> {
    let n = lay.edits();
    let mut eff = vec![false; n];
    let mut queue: Vec<usize> = Vec::new();
    for f in 0..lay.set.files.len() {
        for &r in &lay.children[lay.root(f)] {
            eff[r] = true;
            queue.push(r);
        }
    }
    while let Some(e) = queue.pop() {
        for c in lay.copies_of(e) {
            for &m in lay.carried(c) {
                if !eff[m] {
                    eff[m] = true;
                    queue.push(m);
                }
            }
        }
    }
    match eff.iter().position(|&x| !x) {
        Some(e) => Err(invalid_edit(
            e,
            "the edit is not effective: it is inside another edit and no copy carries it",
        )),
        None => Ok(()),
    }
}

fn copy_length(lay: &Layout<'_>, c: &CopyRef) -> u64 {
    let mut len = c.hi - c.lo;
    let mut grown = 0u64;
    for &m in lay.carried(c) {
        let e = lay.edit(m);
        len -= e.hi - e.lo;
        grown = grown.saturating_add(lay.lengths[m]);
    }
    len.saturating_add(grown)
}

fn lengths(lay: &mut Layout<'_>) -> Result<(), LayoutError> {
    for k in 0..lay.order.len() {
        let e = lay.order[k];
        let mut len = 0u64;
        let mut copy = lay.copy_at[e];
        for p in &lay.set.edits[e].pieces {
            let add = match p {
                Piece::Literal(b) => b.len() as u64,
                Piece::Spelled { text, .. }
                | Piece::Identifier { text, .. }
                | Piece::Dependent { text, .. } => text.len() as u64,
                Piece::Copy(_) => {
                    copy += 1;
                    copy_length(lay, &lay.copies[copy - 1])
                }
            };
            len = len.saturating_add(add);
        }
        lay.lengths[e] = len;
    }
    for f in 0..lay.set.files.len() {
        let roots = &lay.children[lay.root(f)];
        if roots.is_empty() {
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
        );
        if size > POST_MAX {
            return Err(LayoutError::TooLarge(file.path.clone()));
        }
        lay.post_sizes[f] = Some(size);
    }
    Ok(())
}
