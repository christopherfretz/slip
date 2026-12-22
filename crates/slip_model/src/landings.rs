//! The layout of an accepted edit set and where its pieces land in the
//! post-images (`spec/edits.md` §7.1, `spec/landed/edits/WP-154.md` §5.2).
//!
//! One implementation shared by `slip_apply` (for post-image sizes, expansion
//! order and spelled-entity obligations) and `slip_reduce` (for declared
//! dependent tokens). Nothing here reads file bytes or recurses on the call
//! stack.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};
use std::fmt;

use crate::edits::{KeyId, Piece};
use crate::editset::{Edit, EditSet, InsertEdit, SetState};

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
    /// The edit set combines insertions with `Piece::Dependent`: with
    /// insertions, post-image landings depend on file bytes (indentation and
    /// line endings) and cannot be computed from the edit set alone
    /// (`spec/edits.md` §6.2, `spec/landed/edits/WP-154.md` §5.2).
    DependentWithInsertions,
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
            LayoutError::DependentWithInsertions => write!(
                f,
                "edit set combines insertions with dependent pieces: dependent landings \
                 cannot be computed from the edit set alone when insertions are present"
            ),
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
/// among them, carried and root insertions (WP-174), topological order of
/// expansions, and expansion / post-image lengths. Node indices `0..E` are the
/// replace edits, `E..E+I` are the insertion edits, and containers `0..E` are
/// replace edits while `E + f` is the root of file `f`.
#[derive(Debug)]
pub struct Layout<'a> {
    pub set: &'a EditSet,
    /// For each container (`0..E` replace edits, `E..E+F` file roots), the
    /// replace edits directly inside it, by `lo`.
    pub children: Vec<Vec<usize>>,
    /// The copy pieces of node `e` (`0..E+I`) are
    /// `copies[copy_at[e]..copy_at[e + 1]]`, in piece order.
    pub copy_at: Vec<usize>,
    pub copies: Vec<CopyRef>,
    /// For each copy `c`, the insertion nodes (`E + i`) directly carried by
    /// `c`, sorted by `(at, side, rank)`: the claims' order. An offset outside
    /// the copy is clamped to its range only when the text is written.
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
    /// The post-image size of each file with an edit or insertion (`None` for
    /// files with none; exact when there are no insertions; lower bound
    /// otherwise).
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
    /// an edit, without reading any file bytes. Refuses a layout with
    /// insertions, as [`landings`] does: their landings depend on file bytes.
    pub fn landings(&self) -> Result<Landings, LayoutError> {
        self.refuse_insertions()?;
        let mut spelled = Vec::new();
        let mut dependent = Vec::new();
        self.collect_landings(true, true, |s| spelled.push(s), |d| dependent.push(d));
        Ok(Landings { spelled, dependent })
    }

    /// Streams every spelled landing across all files that have an edit,
    /// without allocating or cloning dependent landings. Refuses a layout
    /// with insertions, before calling `on_spelled`, as [`landings`] does.
    pub fn for_each_spelled(
        &self,
        on_spelled: impl FnMut(SpelledLanding),
    ) -> Result<(), LayoutError> {
        self.refuse_insertions()?;
        self.collect_landings(true, false, on_spelled, |_| {});
        Ok(())
    }

    /// `Invalid` when the layout has insertions (WP-174 FR3, N-3): landings
    /// computed from the edit set alone would be pre-insertion offsets.
    fn refuse_insertions(&self) -> Result<(), LayoutError> {
        if self.inserts() == 0 {
            return Ok(());
        }
        if has_dependent(self.set) {
            return Err(LayoutError::DependentWithInsertions);
        }
        Err(LayoutError::Invalid(WITH_INSERTIONS.into()))
    }

    /// Computes every dependent landing across all files that have an edit,
    /// without allocating spelled landings.
    pub fn dependent_landings(&self) -> Vec<DependentLanding> {
        if self.inserts() > 0 {
            debug_assert!(
                !has_dependent(self.set),
                "layout rejects edit sets combining insertions with dependent pieces"
            );
            return Vec::new();
        }
        let mut dependent = Vec::new();
        self.collect_landings(false, true, |_| {}, |d| dependent.push(d));
        dependent
    }

    /// Shared landing traversal: visits each edited file in file order,
    /// expands carried edits lazily in post-order, and releases each edit's
    /// cached landings at its last use (matching `slip_apply::compose::Work`).
    /// Returns the peak number of simultaneously cached edit expansions.
    #[allow(
        clippy::too_many_lines,
        reason = "iterative post-order expansion with release-on-last-use"
    )]
    fn collect_landings(
        &self,
        want_spelled: bool,
        want_dependent: bool,
        mut on_spelled: impl FnMut(SpelledLanding),
        mut on_dependent: impl FnMut(DependentLanding),
    ) -> usize {
        // Intermediate dependent landing: (lo, hi, edit_idx, piece_idx), Copy
        // with no heap allocations until final emission.
        type ExpDep = (u64, u64, usize, usize);
        if !want_spelled && !want_dependent {
            return 0;
        }

        // Fast path: when no edit has any `Piece::Copy`, every effective edit
        // is a root edit used once. Stream directly with zero scratch memory.
        if self.copies.is_empty() {
            for f in 0..self.set.files.len() {
                let Some(post_size) = self.post_sizes[f] else { continue };
                let mut pos = 0u64;
                let mut at = 0u64;
                for &m in &self.children[self.root(f)] {
                    let me = self.edit(m);
                    pos += me.lo - at;
                    let start = pos;
                    for p in &me.pieces {
                        match p {
                            Piece::Literal(b) => pos += b.len() as u64,
                            Piece::Spelled { key, text } => {
                                let hi = pos + text.len() as u64;
                                if want_spelled {
                                    on_spelled(SpelledLanding { file: f, lo: pos, hi, key: *key });
                                }
                                pos = hi;
                            }
                            Piece::Identifier { text, key } => {
                                let hi = pos + text.len() as u64;
                                if want_spelled && let Some(key) = key {
                                    on_spelled(SpelledLanding { file: f, lo: pos, hi, key: *key });
                                }
                                pos = hi;
                            }
                            Piece::Dependent { text, was } => {
                                let hi = pos + text.len() as u64;
                                if want_dependent {
                                    on_dependent(DependentLanding {
                                        file: f,
                                        lo: pos,
                                        hi,
                                        was: was.clone(),
                                        now: text.clone(),
                                        edit: m,
                                    });
                                }
                                pos = hi;
                            }
                            Piece::Copy(_) => unreachable!("copies is empty"),
                        }
                    }
                    debug_assert_eq!(
                        pos - start,
                        self.lengths[m],
                        "expansion landing length matches planned length"
                    );
                    at = me.hi;
                }
                pos += self.set.files[f].size - at;
                debug_assert_eq!(pos, post_size, "post-image landing length matches planned size");
            }
            return 0;
        }

        let n = self.edits();
        let mut mark = vec![0u32; n];
        let mut epoch = 0u32;
        let mut uses = vec![0usize; n];
        let mut exp_spelled: HashMap<usize, Vec<(u64, u64, KeyId)>> = HashMap::new();
        let mut exp_dep: HashMap<usize, Vec<ExpDep>> = HashMap::new();
        let mut stack: Vec<usize> = Vec::new();
        let mut dfs: Vec<(usize, bool)> = Vec::new();
        let mut peak_live = 0usize;

        let is_cached = |e: usize,
                         es: &HashMap<usize, Vec<(u64, u64, KeyId)>>,
                         ed: &HashMap<usize, Vec<ExpDep>>| {
            (want_spelled && es.contains_key(&e)) || (want_dependent && ed.contains_key(&e))
        };

        for f in 0..self.set.files.len() {
            let Some(post_size) = self.post_sizes[f] else { continue };
            epoch += 1;
            let roots = &self.children[self.root(f)];
            for &r in roots {
                mark[r] = epoch;
                uses[r] = 1;
                stack.push(r);
            }
            while let Some(e) = stack.pop() {
                for c in self.copies_of(e) {
                    for &m in self.carried(c) {
                        if mark[m] != epoch {
                            mark[m] = epoch;
                            uses[m] = 0;
                            stack.push(m);
                        }
                        uses[m] += 1;
                    }
                }
            }

            let ensure_expanded = |target: usize,
                                   uses: &mut [usize],
                                   exp_spelled: &mut HashMap<usize, Vec<(u64, u64, KeyId)>>,
                                   exp_dep: &mut HashMap<usize, Vec<ExpDep>>,
                                   dfs: &mut Vec<(usize, bool)>,
                                   peak_live: &mut usize| {
                if is_cached(target, exp_spelled, exp_dep) {
                    return;
                }
                dfs.clear();
                dfs.push((target, false));
                while let Some((e, ready)) = dfs.pop() {
                    if is_cached(e, exp_spelled, exp_dep) {
                        continue;
                    }
                    if !ready {
                        dfs.push((e, true));
                        for c in self.copies_of(e).iter().rev() {
                            for &m in self.carried(c).iter().rev() {
                                if !is_cached(m, exp_spelled, exp_dep) {
                                    dfs.push((m, false));
                                }
                            }
                        }
                        continue;
                    }
                    let mut pos = 0u64;
                    let mut sp = Vec::new();
                    let mut dp = Vec::new();
                    let mut copy = self.copy_at[e];
                    for (pi, p) in self.set.edits[e].pieces.iter().enumerate() {
                        match p {
                            Piece::Literal(b) => pos += b.len() as u64,
                            Piece::Spelled { key, text } => {
                                let hi = pos + text.len() as u64;
                                if want_spelled {
                                    sp.push((pos, hi, *key));
                                }
                                pos = hi;
                            }
                            Piece::Identifier { text, key } => {
                                let hi = pos + text.len() as u64;
                                if want_spelled && let Some(key) = key {
                                    sp.push((pos, hi, *key));
                                }
                                pos = hi;
                            }
                            Piece::Dependent { text, .. } => {
                                let hi = pos + text.len() as u64;
                                if want_dependent {
                                    dp.push((pos, hi, e, pi));
                                }
                                pos = hi;
                            }
                            Piece::Copy(_) => {
                                let c = &self.copies[copy];
                                copy += 1;
                                let mut at = c.lo;
                                for &m in self.carried(c) {
                                    let me = self.edit(m);
                                    pos += me.lo - at;
                                    debug_assert!(uses[m] > 0, "edit {m} used after last use");
                                    uses[m] -= 1;
                                    let release = uses[m] == 0;
                                    if want_spelled {
                                        if release {
                                            let ms = exp_spelled.remove(&m).unwrap_or_else(|| {
                                                unreachable!("edit {m} expanded before use")
                                            });
                                            sp.extend(
                                                ms.into_iter()
                                                    .map(|(lo, hi, key)| (lo + pos, hi + pos, key)),
                                            );
                                        } else {
                                            let ms = exp_spelled.get(&m).unwrap_or_else(|| {
                                                unreachable!("edit {m} expanded before use")
                                            });
                                            sp.extend(
                                                ms.iter().map(|&(lo, hi, key)| {
                                                    (lo + pos, hi + pos, key)
                                                }),
                                            );
                                        }
                                    }
                                    if want_dependent {
                                        if release {
                                            let md = exp_dep.remove(&m).unwrap_or_else(|| {
                                                unreachable!("edit {m} expanded before use")
                                            });
                                            dp.extend(md.into_iter().map(
                                                |(lo, hi, edit, piece)| {
                                                    (lo + pos, hi + pos, edit, piece)
                                                },
                                            ));
                                        } else {
                                            let md = exp_dep.get(&m).unwrap_or_else(|| {
                                                unreachable!("edit {m} expanded before use")
                                            });
                                            dp.extend(md.iter().map(|&(lo, hi, edit, piece)| {
                                                (lo + pos, hi + pos, edit, piece)
                                            }));
                                        }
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
                    if want_spelled {
                        exp_spelled.insert(e, sp);
                    }
                    if want_dependent {
                        exp_dep.insert(e, dp);
                    }
                    *peak_live = (*peak_live).max(exp_spelled.len().max(exp_dep.len()));
                }
            };

            let emit_cached =
                |m: usize,
                 pos: u64,
                 uses: &mut [usize],
                 exp_spelled: &mut HashMap<usize, Vec<(u64, u64, KeyId)>>,
                 exp_dep: &mut HashMap<usize, Vec<ExpDep>>,
                 on_spelled: &mut dyn FnMut(SpelledLanding),
                 on_dependent: &mut dyn FnMut(DependentLanding)| {
                    debug_assert!(uses[m] > 0, "edit {m} used after last use");
                    uses[m] -= 1;
                    let release = uses[m] == 0;
                    if want_spelled {
                        if release {
                            let ms = exp_spelled
                                .remove(&m)
                                .unwrap_or_else(|| unreachable!("edit {m} expanded before use"));
                            for (lo, hi, key) in ms {
                                on_spelled(SpelledLanding {
                                    file: f,
                                    lo: lo + pos,
                                    hi: hi + pos,
                                    key,
                                });
                            }
                        } else {
                            let ms = exp_spelled
                                .get(&m)
                                .unwrap_or_else(|| unreachable!("edit {m} expanded before use"));
                            for &(lo, hi, key) in ms {
                                on_spelled(SpelledLanding {
                                    file: f,
                                    lo: lo + pos,
                                    hi: hi + pos,
                                    key,
                                });
                            }
                        }
                    }
                    if want_dependent {
                        let mut emit_one = |(lo, hi, edit, piece): ExpDep| {
                            let Piece::Dependent { text, was } =
                                &self.set.edits[edit].pieces[piece]
                            else {
                                unreachable!("exp_dep points to a dependent piece");
                            };
                            on_dependent(DependentLanding {
                                file: f,
                                lo: lo + pos,
                                hi: hi + pos,
                                was: was.clone(),
                                now: text.clone(),
                                edit,
                            });
                        };
                        if release {
                            let md = exp_dep
                                .remove(&m)
                                .unwrap_or_else(|| unreachable!("edit {m} expanded before use"));
                            for item in md {
                                emit_one(item);
                            }
                        } else {
                            let md = exp_dep
                                .get(&m)
                                .unwrap_or_else(|| unreachable!("edit {m} expanded before use"));
                            for &item in md {
                                emit_one(item);
                            }
                        }
                    }
                };

            let mut pos = 0u64;
            let mut at = 0u64;
            for &r in roots {
                let re = self.edit(r);
                pos += re.lo - at;
                debug_assert!(uses[r] > 0, "root edit {r} used after last use");
                if uses[r] == 1 && !is_cached(r, &exp_spelled, &exp_dep) {
                    // Single-use root edit: stream its pieces directly without
                    // caching `r` itself in `exp_spelled`/`exp_dep`.
                    uses[r] = 0;
                    let start = pos;
                    let mut copy = self.copy_at[r];
                    for p in &re.pieces {
                        match p {
                            Piece::Literal(b) => pos += b.len() as u64,
                            Piece::Spelled { key, text } => {
                                let hi = pos + text.len() as u64;
                                if want_spelled {
                                    on_spelled(SpelledLanding { file: f, lo: pos, hi, key: *key });
                                }
                                pos = hi;
                            }
                            Piece::Identifier { text, key } => {
                                let hi = pos + text.len() as u64;
                                if want_spelled && let Some(key) = key {
                                    on_spelled(SpelledLanding { file: f, lo: pos, hi, key: *key });
                                }
                                pos = hi;
                            }
                            Piece::Dependent { text, was } => {
                                let hi = pos + text.len() as u64;
                                if want_dependent {
                                    on_dependent(DependentLanding {
                                        file: f,
                                        lo: pos,
                                        hi,
                                        was: was.clone(),
                                        now: text.clone(),
                                        edit: r,
                                    });
                                }
                                pos = hi;
                            }
                            Piece::Copy(_) => {
                                let c = &self.copies[copy];
                                copy += 1;
                                let mut cat = c.lo;
                                for &m in self.carried(c) {
                                    let me = self.edit(m);
                                    pos += me.lo - cat;
                                    ensure_expanded(
                                        m,
                                        &mut uses,
                                        &mut exp_spelled,
                                        &mut exp_dep,
                                        &mut dfs,
                                        &mut peak_live,
                                    );
                                    emit_cached(
                                        m,
                                        pos,
                                        &mut uses,
                                        &mut exp_spelled,
                                        &mut exp_dep,
                                        &mut on_spelled,
                                        &mut on_dependent,
                                    );
                                    pos += self.lengths[m];
                                    cat = me.hi;
                                }
                                pos += c.hi - cat;
                            }
                        }
                    }
                    debug_assert_eq!(
                        pos - start,
                        self.lengths[r],
                        "expansion landing length matches planned length"
                    );
                } else {
                    ensure_expanded(
                        r,
                        &mut uses,
                        &mut exp_spelled,
                        &mut exp_dep,
                        &mut dfs,
                        &mut peak_live,
                    );
                    emit_cached(
                        r,
                        pos,
                        &mut uses,
                        &mut exp_spelled,
                        &mut exp_dep,
                        &mut on_spelled,
                        &mut on_dependent,
                    );
                    pos += self.lengths[r];
                }
                at = re.hi;
            }
            pos += self.set.files[f].size - at;
            debug_assert_eq!(pos, post_size, "post-image landing length matches planned size");
            debug_assert!(
                exp_spelled.is_empty() && exp_dep.is_empty(),
                "every cached expansion was released at its last use"
            );
        }
        peak_live
    }
}

fn invalid_node(lay: &Layout<'_>, node: usize, what: &str) -> LayoutError {
    if node < lay.edits() {
        LayoutError::Invalid(format!("sections.set.edits[{node}]: {what}"))
    } else {
        LayoutError::Invalid(format!("sections.insertions.edits[{}]: {what}", node - lay.edits()))
    }
}

/// Returns `true` when any replace edit or insertion edit in `set` contains a
/// [`Piece::Dependent`].
pub fn has_dependent(set: &EditSet) -> bool {
    set.edits.iter().any(|e| e.pieces.iter().any(|p| matches!(p, Piece::Dependent { .. })))
        || set
            .insertions
            .edits
            .iter()
            .any(|e| e.pieces.iter().any(|p| matches!(p, Piece::Dependent { .. })))
}

/// Builds the layout of an accepted edit set and checks §7.1 step 2 (no cycle,
/// every edit and insertion effective) and step 3 (post-image sizes within
/// [`POST_MAX`]).
///
/// Refuses fail-closed (`LayoutError::DependentWithInsertions`) whenever an
/// edit set combines any insertion with any [`Piece::Dependent`] (whether in a
/// replace edit or inside an insertion), because with insertions post-image
/// landings depend on file bytes (indentation and line endings) and are not a
/// function of the edit set alone (`spec/edits.md` §6.2,
/// `spec/landed/edits/WP-154.md` §5.2).
#[allow(
    clippy::many_single_char_names,
    clippy::too_many_lines,
    reason = "the names of the definitions"
)]
pub fn layout(set: &EditSet) -> Result<Layout<'_>, LayoutError> {
    layout_inner(set, false)
}

/// Builds the layout of an accepted edit set for single-pass settling into a
/// flat edit set (`spec/edits.md` §8, M4; WP-464). Unlike [`layout`], permits
/// combining `InsertEdit` with [`Piece::Dependent`] because the settler runs
/// with the base image's file bytes and eliminates `InsertEdit`s before any
/// landing query runs on the resulting flat set.
pub fn layout_for_settle(set: &EditSet) -> Result<Layout<'_>, LayoutError> {
    layout_inner(set, true)
}

#[allow(
    clippy::many_single_char_names,
    clippy::too_many_lines,
    reason = "the names of the definitions"
)]
fn layout_inner(
    set: &EditSet,
    allow_dependent_with_insertions: bool,
) -> Result<Layout<'_>, LayoutError> {
    if set.state != SetState::Accepted {
        return Err(LayoutError::NotAccepted);
    }
    set.validate().map_err(LayoutError::Invalid)?;
    if !allow_dependent_with_insertions && !set.insertions.edits.is_empty() && has_dependent(set) {
        return Err(LayoutError::DependentWithInsertions);
    }
    let n = set.edits.len();
    let ni = set.insertions.edits.len();
    let ed = &set.edits;
    let ins_ed = &set.insertions.edits;
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n + set.files.len()];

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
                if ed[pre[i]].lo < ed[pre[i]].hi {
                    open.push(pre[i]);
                }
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
                // and a copy belonging to `m` itself already carries `ie.token`,
                // let that inner copy emit `ie` so it is not emitted twice.
                let handled_by_inner_copy = carried_reps.iter().any(|&m| {
                    ed[m].lo <= ie.token.lo
                        && ie.token.hi <= ed[m].hi
                        && copies[copy_at[m]..copy_at[m + 1]].iter().any(|c2| {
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
            // The root's order (WP-174 FR3, SF-D): by offset, then side and
            // rank, never by the clamped offset, which puts two offsets a copy
            // clamps together in rank order. Clamping keeps this order, so
            // the insertions at one clamped offset stay together.
            carried_inserts[ci].sort_by_key(|&node| {
                let ie = &ins_ed[node - n];
                (ie.at, ie.side, ie.rank)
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

/// Computes all spelled and dependent landings of an accepted edit set without
/// reading any file bytes. Refuses sets with insertions (when dependent pieces
/// are present, with [`LayoutError::DependentWithInsertions`]; otherwise with
/// [`LayoutError::Invalid`]) because post-image offsets with insertions depend
/// on file bytes.
pub fn landings(set: &EditSet) -> Result<Landings, LayoutError> {
    layout(set)?.landings()
}

/// The refusal of landings computed from an edit set with insertions.
const WITH_INSERTIONS: &str = "post-image landings with insertions depend on file bytes and \
                               cannot be computed from the edit set alone";

/// Computes all dependent landings of an accepted edit set without reading any
/// file bytes or allocating spelled landings. Refuses with
/// [`LayoutError::DependentWithInsertions`] when the edit set combines any
/// insertion with any [`Piece::Dependent`].
pub fn dependent_landings(set: &EditSet) -> Result<Vec<DependentLanding>, LayoutError> {
    Ok(layout(set)?.dependent_landings())
}

fn order(lay: &Layout<'_>) -> Result<Vec<usize>, LayoutError> {
    let total = lay.nodes();
    let n = lay.edits();
    let mut color = vec![0u8; total];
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
                    if (top.1 - 1).is_multiple_of(2) {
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

fn effective(lay: &Layout<'_>) -> Result<(), LayoutError> {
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

fn copy_length(lay: &Layout<'_>, c: &CopyRef, carried_ins: &[usize]) -> u64 {
    let mut len = c.hi - c.lo;
    let mut grown = 0u64;
    for &m in lay.carried(c) {
        let e = lay.edit(m);
        len -= e.hi - e.lo;
        grown = grown.saturating_add(lay.lengths[m]);
    }
    for &m in carried_ins {
        // Each emitted insertion contributes its expansion plus at least one
        // line-ending byte (`\n`).
        grown = grown.saturating_add(lay.lengths[m].saturating_add(1));
    }
    len.saturating_add(grown)
}

fn lengths(lay: &mut Layout<'_>) -> Result<(), LayoutError> {
    for k in 0..lay.order.len() {
        let e = lay.order[k];
        let mut len = 0u64;
        let mut copy = lay.copy_at[e];
        for p in lay.pieces_of(e) {
            let add = match p {
                Piece::Literal(b) => b.len() as u64,
                Piece::Spelled { text, .. }
                | Piece::Identifier { text, .. }
                | Piece::Dependent { text, .. } => text.len() as u64,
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
            return Err(LayoutError::TooLarge(file.path.clone()));
        }
        lay.post_sizes[f] = Some(size);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::{Place, tiers};
    use crate::editset::SCHEME;
    use crate::{Digest, FileRef};

    /// WP-154 FR1 (SF2): on a deep chain of copies, each carried edit's cached
    /// landings are released at its last use, so peak live cached expansions
    /// stays O(1) (at most 2) rather than O(depth).
    #[test]
    fn copy_chain_releases_cached_landings_at_last_use() {
        let depth = 200usize;
        let d = |b: u8| Digest([b; 32]);
        let mut files = Vec::with_capacity(depth);
        let mut edits = Vec::with_capacity(depth * 2);
        for f in 0..depth {
            files.push(FileRef {
                path: format!("/c/f{f:03}.cpp").into_bytes(),
                size: 100,
                content: d((f & 0xff) as u8),
            });
            if f + 1 < depth {
                edits.push(Edit {
                    file: f as u64,
                    lo: 0,
                    hi: 100,
                    pieces: vec![Piece::Literal(b"x".to_vec())],
                    subjects: vec![],
                    tiers: tiers::T0,
                    macro_site: None,
                    notes: vec![],
                    observers: 1,
                    votes: 1,
                    first: vec![],
                });
            }
            let mut pieces = Vec::new();
            if f > 0 {
                pieces.push(Piece::Copy(Place { file: (f - 1) as u64, lo: 5, hi: 95 }));
            }
            pieces.push(Piece::Spelled { key: d(0x22), text: b"s".to_vec() });
            pieces.push(Piece::Dependent { text: b"h".to_vec(), was: b"f".to_vec() });
            edits.push(Edit {
                file: f as u64,
                lo: 10,
                hi: 20,
                pieces,
                subjects: vec![],
                tiers: tiers::T0,
                macro_site: None,
                notes: vec![],
                observers: 1,
                votes: 1,
                first: vec![],
            });
        }
        let set = EditSet {
            scheme: SCHEME,
            plan: d(1),
            round: 1,
            transform: d(2),
            basis: d(3),
            state: SetState::Accepted,
            files,
            subjects: vec![],
            rules: vec![],
            edits,
            groups: vec![],
            changed: vec![],
            kept: vec![],
            unresolved: vec![],
            refusals: vec![],
            reports: vec![],
            failures: vec![],
            unparsed: vec![],
            counters: vec![],
            instances: vec![],
            unresolved_reasons: vec![],
            insertions: crate::editset::SetInsertions::default(),
            pins: Vec::new(),
            residue: Vec::new(),
            flat: None,
        };
        let lay = layout(&set).unwrap();
        let mut spelled = 0usize;
        let mut dep = 0usize;
        let peak_live = lay.collect_landings(true, true, |_| spelled += 1, |_| dep += 1);
        assert_eq!(spelled, depth);
        assert_eq!(dep, depth);
        assert!(
            peak_live <= 2,
            "expected peak_live <= 2 with release-on-last-use, got {peak_live}"
        );
    }
}
