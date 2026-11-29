//! The text of a range and expansions (`spec/edits.md` §7.1
//! "What the edits mean", step 5).
//!
//! For one post-image: the edits and insertions it needs (its outermost ones
//! and, through every copy, those each copy carries), the files they read,
//! then each expansion in the layout's order, each held until its last use.
//! When there are no insertions, spelling and dependent landings are computed
//! by [`slip_model::landings`] without retaining per-expansion landing lists.
//! When insertions are present, an expansion carries the ranges, in its own
//! bytes, where spelled text landed, so a landing carried by a copy or shifted
//! by inserted indentation/line endings is exact in the post-image.

use std::collections::BTreeMap;

use slip_model::edits::{KeyId, Piece, Side};
use slip_model::editset::InsertEdit;
use slip_model::landings::{Layout, POST_MAX};

use crate::ApplyError;
use crate::Files;
use crate::build::read_checked;

/// Spelled text that landed: `[lo, hi)` in the bytes it is part of, and its key.
pub(crate) type Landing = (u64, u64, KeyId);

/// An expansion, or the text of a range: its bytes, (when insertions are
/// present) its landings, ascending, and the marks of the runs of insertions
/// written in it.
///
/// The bytes of an expansion hold no line structure of its own around an
/// insertion: each insertion is its bound token's indentation and its text,
/// and [`Mark`]s say where each run of insertions and each insertion of it
/// starts and ends. The line breaks around them, and the indentation moved
/// past them, are decided once, by [`settle`], over the post-image's whole
/// bytes, so an insertion is written alike whether its file's own text or a
/// copy (at any depth, cut anywhere) reaches it (WP-174 decision 7, fix
/// round 3).
///
/// Two runs with only `[ \t]` between them are made one run as soon as they
/// meet ([`Expansion::merge_runs`]), with their insertions in the claims'
/// `(at, side, rank)` order whatever placed them: the file's own text, a
/// copy's edge, two neighbouring copies (fix round 4, MF-1).
#[derive(Debug, Default)]
pub(crate) struct Expansion {
    pub bytes: Vec<u8>,
    pub spells: Vec<Landing>,
    marks: Vec<(usize, Mark)>,
}

/// A line-structure mark at an offset of an expansion's bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    /// A run of insertions starts.
    Open,
    /// An insertion of the run starts (its indentation follows): its node,
    /// whose order is the claims' `(file, at, side, rank)` order, its file,
    /// and the line ending of its bound token's line.
    Item { node: usize, file: u64, eol: &'static [u8] },
    /// That insertion ends.
    End,
    /// The run ends.
    Close,
}

/// One insertion of a run, for [`Expansion::merge_runs`]: its marks
/// `item..=end` and bytes `lo..hi`.
#[derive(Clone, Copy, Debug)]
struct Seg {
    marks: (usize, usize),
    bytes: (usize, usize),
    node: usize,
    file: u64,
}

/// Only spaces and tabs.
fn blank(bytes: &[u8]) -> bool {
    bytes.iter().all(|&b| b == b' ' || b == b'\t')
}

/// Whether text written after `bytes` would continue the last line of
/// `bytes` through a line splice (`spec/edits.md` §7.1): after at most one
/// line ending (`\n`, `\r`, `\r\n` or `\n\r`), `bytes` ends in a `\\` or a
/// `??/` followed by `[ \t\f\v]*`. Clang and Kiln both read `\\`, then
/// horizontal white space, then a line ending as a splice (clang warns);
/// `??/` is one when trigraphs are on, and apply does not know whether
/// they are, so it counts as one. The line ending is any of clang's
/// (which pairs `\n\r` as well as `\r\n` after a backslash) and Kiln's
/// (which reads a lone `\r` as one).
pub(crate) fn splice_open(bytes: &[u8]) -> bool {
    let mut i = bytes.len();
    match bytes {
        [.., b'\r', b'\n'] | [.., b'\n', b'\r'] => i -= 2,
        [.., b'\n' | b'\r'] => i -= 1,
        _ => {}
    }
    while i > 0 && matches!(bytes[i - 1], b' ' | b'\t' | 0x0b | 0x0c) {
        i -= 1;
    }
    bytes[..i].ends_with(b"\\") || bytes[..i].ends_with(b"??/")
}

impl Expansion {
    fn push_bytes(&mut self, slice: &[u8], limit: u64, path: &[u8]) -> Result<(), ApplyError> {
        if (self.bytes.len() as u64).saturating_add(slice.len() as u64) > limit {
            return Err(ApplyError::TooLarge(path.to_vec()));
        }
        self.bytes.extend_from_slice(slice);
        Ok(())
    }

    fn mark(&mut self, mark: Mark) {
        self.marks.push((self.bytes.len(), mark));
    }

    /// Appends `other`'s bytes, landings and marks, shifted; a run that
    /// `other` starts with meets the run `self` ends with when only `[ \t]`
    /// lies between them, and the two become one.
    fn append(&mut self, other: &Expansion, limit: u64, path: &[u8]) -> Result<(), ApplyError> {
        if (self.bytes.len() as u64).saturating_add(other.bytes.len() as u64) > limit {
            return Err(ApplyError::TooLarge(path.to_vec()));
        }
        let meet = if other.opens_at_head() { self.open_at_tail() } else { None };
        let b = self.marks.len();
        let shift = self.bytes.len();
        self.spells.extend(
            other.spells.iter().map(|&(lo, hi, k)| (lo + shift as u64, hi + shift as u64, k)),
        );
        self.marks.extend(other.marks.iter().map(|&(at, m)| (at + shift, m)));
        self.bytes.extend_from_slice(&other.bytes);
        if let Some(a) = meet {
            self.merge_runs(a, b, path)?;
        }
        Ok(())
    }

    /// The mark index of the `Open` of the run whose `Close` is the last
    /// mark, when only `[ \t]` (holding no landing) follows that `Close`: a
    /// run placed next meets it.
    fn open_at_tail(&self) -> Option<usize> {
        let &(at, Mark::Close) = self.marks.last()? else { return None };
        if !blank(&self.bytes[at..]) || self.spells.last().is_some_and(|s| s.1 > at as u64) {
            return None;
        }
        let mut depth = 0usize;
        for (i, &(_, m)) in self.marks.iter().enumerate().rev() {
            match m {
                Mark::Close => depth += 1,
                Mark::Open => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                Mark::Item { .. } | Mark::End => {}
            }
        }
        unreachable!("every run that closes was opened")
    }

    /// Whether `self` starts with `[ \t]*` (holding no landing) and then a run.
    fn opens_at_head(&self) -> bool {
        matches!(self.marks.first(), Some(&(at, Mark::Open))
            if blank(&self.bytes[..at]) && self.spells.first().is_none_or(|s| s.0 >= at as u64))
    }

    /// The top-level insertions of the run opened at mark `open`, pushed to
    /// `items`; returns the index of its `Close`.
    fn run_items(&self, open: usize, items: &mut Vec<Seg>) -> usize {
        let mut depth = 0usize;
        let mut start = None;
        for i in open..self.marks.len() {
            let (at, m) = self.marks[i];
            match m {
                Mark::Open => depth += 1,
                Mark::Close => {
                    depth -= 1;
                    if depth == 0 {
                        return i;
                    }
                }
                Mark::Item { node, file, .. } if depth == 1 => start = Some((i, at, node, file)),
                Mark::End if depth == 1 => {
                    let (item, lo, node, file) = start.take().expect("an insertion ends once");
                    items.push(Seg { marks: (item, i), bytes: (lo, at), node, file });
                }
                Mark::Item { .. } | Mark::End => {}
            }
        }
        unreachable!("every run that opens is closed")
    }

    /// Makes the run opened at mark `a` and the next run, opened at mark
    /// `b = a`'s `Close` + 1 with only `[ \t]` between them, one run: its
    /// insertions in node order, which is the claims' `(at, side, rank)`
    /// order (a stable sort: one insertion reached twice keeps its places),
    /// each with its bytes, landings and inner marks, then the `[ \t]` that
    /// was between them, which [`settle`] writes after the run as it does
    /// the white space after any run. The insertions of two files have no
    /// order between them: the set is refused.
    fn merge_runs(&mut self, a: usize, b: usize, path: &[u8]) -> Result<(), ApplyError> {
        let mut items = Vec::new();
        let a_close = self.run_items(a, &mut items);
        debug_assert_eq!(a_close + 1, b, "the runs are next to each other");
        let b_close = self.run_items(b, &mut items);
        if items.iter().any(|it| it.file != items[0].file) {
            return Err(ApplyError::Invalid(format!(
                "{}: insertions of two files meet at one place of the post-image, and no claim \
                 orders them (spec/edits.md §7.1)",
                String::from_utf8_lossy(path)
            )));
        }
        let s = self.marks[a].0;
        let (gap_lo, gap_hi) = (self.marks[a_close].0, self.marks[b].0);
        let e = self.marks[b_close].0;
        items.sort_by_key(|it| it.node);
        let sp_lo = self.spells.partition_point(|l| l.0 < s as u64);
        let sp_hi = self.spells.partition_point(|l| l.0 < e as u64);
        let mut bytes = Vec::with_capacity(e - s);
        let mut marks = Vec::with_capacity(b_close + 1 - a);
        let mut spells = Vec::with_capacity(sp_hi - sp_lo);
        marks.push((s, Mark::Open));
        for it in &items {
            let (lo, hi) = it.bytes;
            let at = s + bytes.len();
            marks
                .extend(self.marks[it.marks.0..=it.marks.1].iter().map(|&(p, m)| (p - lo + at, m)));
            let l0 = self.spells.partition_point(|l| l.0 < lo as u64);
            let l1 = self.spells.partition_point(|l| l.0 < hi as u64);
            let shift = |x: u64| x - lo as u64 + at as u64;
            spells.extend(self.spells[l0..l1].iter().map(|&(x, y, k)| (shift(x), shift(y), k)));
            bytes.extend_from_slice(&self.bytes[lo..hi]);
        }
        marks.push((s + bytes.len(), Mark::Close));
        bytes.extend_from_slice(&self.bytes[gap_lo..gap_hi]);
        debug_assert_eq!(s + bytes.len(), e, "a run is its insertions");
        debug_assert_eq!(spells.len(), sp_hi - sp_lo, "every landing of the runs is in one");
        self.bytes[s..e].copy_from_slice(&bytes);
        self.marks.splice(a..=b_close, marks);
        self.spells.splice(sp_lo..sp_hi, spells);
        Ok(())
    }

    /// Writes `eol` again while a line splice is open at the end, so what
    /// follows starts a logical line of its own (at most twice: a lone `\r`
    /// after a backslash takes two).
    fn close_splices(&mut self, eol: &[u8], limit: u64, path: &[u8]) -> Result<(), ApplyError> {
        let mut n = 0;
        while splice_open(&self.bytes) {
            self.push_bytes(eol, limit, path)?;
            n += 1;
            debug_assert!(n <= 2, "a line splice is closed by two line endings at most");
        }
        Ok(())
    }

    /// Copies `raw[from..to]` and the landings that start in it.
    fn copy_raw(
        &mut self,
        raw: &Expansion,
        next_spell: &mut usize,
        (from, to): (usize, usize),
        limit: u64,
        path: &[u8],
    ) -> Result<(), ApplyError> {
        // Signed: white space held back before a run makes `self` shorter.
        let shift = self.bytes.len() as i64 - from as i64;
        self.push_bytes(&raw.bytes[from..to], limit, path)?;
        while let Some(&(lo, hi, k)) = raw.spells.get(*next_spell) {
            if lo >= to as u64 && to < raw.bytes.len() {
                break;
            }
            if hi > to as u64 {
                return Err(ApplyError::Invalid(format!(
                    "{}: spelled text crosses the start or end of an insertion",
                    String::from_utf8_lossy(path)
                )));
            }
            let at = |x: u64| u64::try_from(x as i64 + shift).unwrap_or(u64::MAX);
            self.spells.push((at(lo), at(hi), k));
            *next_spell += 1;
        }
        Ok(())
    }
}

/// One open run of insertions while [`settle`] writes it.
#[derive(Debug)]
struct Run {
    /// The run follows code on its line (a line break was written before it).
    after_code: bool,
    /// The run was at a logical line start: only `[ \t]` since a line ending
    /// that no splice takes. The text after it was then at one too.
    was_bol: bool,
    /// The `[ \t]*` that ended the line before the run, written after it.
    pending_ws: Vec<u8>,
    /// The line ending of the insertion being written.
    item_eol: Option<&'static [u8]>,
    /// The line ending of the insertion that ended last, not yet written.
    eol: Option<&'static [u8]>,
}

/// Writes the line structure of every run of insertions in `raw`, the whole
/// post-image (`spec/edits.md` §7.1, "Insertions"). For each run, in order:
///
/// - The `[ \t]*` that ends the line before it (and holds no spelled text)
///   moves after the run. If code is left on that line, a line break
///   follows it; then line breaks close any open line splice.
/// - Each insertion is its indentation and text, then its line ending,
///   then line breaks closing any splice its text leaves open. The line
///   ending of the last one is left out when the run follows code and,
///   after `[ \t]*`, the next byte is a line ending (it ends the line) or
///   the insertion that holds the run ends, unless its text leaves a
///   splice open.
/// - When the run is written on a line that was not a line start, and text
///   follows it on that new line, that text must not begin a directive
///   ([`starts_directive`]): it would be read as one. The set is refused.
///
/// Runs with only `[ \t]` between them were made one run when they met
/// ([`Expansion::merge_runs`]). Landings move with their bytes; none lies
/// in moved white space.
fn settle(raw: &Expansion, limit: u64, path: &[u8]) -> Result<Expansion, ApplyError> {
    let mut out = Expansion {
        bytes: Vec::with_capacity(raw.bytes.len() + 2 * raw.marks.len()),
        spells: Vec::with_capacity(raw.spells.len()),
        marks: Vec::new(),
    };
    let mut runs: Vec<Run> = Vec::new();
    let mut next_spell = 0;
    let mut cur = 0;
    let mut k = 0;
    while let Some(&(at, mark)) = raw.marks.get(k) {
        out.copy_raw(raw, &mut next_spell, (cur, at), limit, path)?;
        cur = at;
        k += 1;
        match mark {
            Mark::Open => {
                let Some(&(_, Mark::Item { eol: first_eol, .. })) = raw.marks.get(k) else {
                    unreachable!("a run starts with an insertion")
                };
                let line_start = out.bytes.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
                let keep = out.spells.last().map_or(0, |s| s.1 as usize).max(line_start);
                let mut ws = out.bytes.len();
                while ws > keep && matches!(out.bytes[ws - 1], b' ' | b'\t') {
                    ws -= 1;
                }
                let pending_ws = out.bytes.split_off(ws);
                let after_code = ws > line_start;
                let was_bol = !after_code && !splice_open(&out.bytes);
                if after_code {
                    out.push_bytes(first_eol, limit, path)?;
                }
                out.close_splices(first_eol, limit, path)?;
                runs.push(Run { after_code, was_bol, pending_ws, item_eol: None, eol: None });
            }
            Mark::Item { eol, .. } => {
                let run = runs.last_mut().expect("an insertion is inside a run");
                if let Some(prev) = run.eol.take() {
                    out.push_bytes(prev, limit, path)?;
                    out.close_splices(prev, limit, path)?;
                }
                run.item_eol = Some(eol);
            }
            Mark::End => {
                let run = runs.last_mut().expect("an insertion is inside a run");
                run.eol = run.item_eol.take();
            }
            Mark::Close => {
                let run = runs.pop().expect("a run closes once");
                let eol = run.eol.expect("a run holds an insertion");
                // What follows the run on its line: `[ \t]*`, then a byte, the
                // next mark or the end.
                let (next_at, next) =
                    raw.marks.get(k).map_or((raw.bytes.len(), None), |&(a, m)| (a, Some(m)));
                let mut p = at;
                while p < next_at && matches!(raw.bytes[p], b' ' | b'\t') {
                    p += 1;
                }
                if p == next_at
                    && next == Some(Mark::Open)
                    && raw.spells.get(next_spell).is_none_or(|s| s.0 >= p as u64)
                {
                    return Err(ApplyError::Invalid(format!(
                        "{}: two runs of insertions meet unmerged (internal)",
                        String::from_utf8_lossy(path)
                    )));
                }
                let ends_line = if p < next_at {
                    matches!(raw.bytes[p], b'\n' | b'\r')
                } else {
                    next == Some(Mark::End)
                };
                let write_eol = !(run.after_code && ends_line && !splice_open(&out.bytes));
                if write_eol {
                    out.push_bytes(eol, limit, path)?;
                }
                out.close_splices(eol, limit, path)?;
                if write_eol
                    && !run.was_bol
                    && !ends_line
                    && p < next_at
                    && starts_directive(&raw.bytes, p)
                {
                    return Err(ApplyError::Invalid(format!(
                        "{}: an insertion would start a line with text that then begins a \
                         directive (`#`, `%:`, `??=`, or a module or import line), which it did \
                         not before (spec/edits.md §7.1)",
                        String::from_utf8_lossy(path)
                    )));
                }
                out.push_bytes(&run.pending_ws, limit, path)?;
            }
        }
    }
    debug_assert!(runs.is_empty(), "every run of insertions is closed");
    out.copy_raw(raw, &mut next_spell, (cur, raw.bytes.len()), limit, path)?;
    debug_assert_eq!(next_spell, raw.spells.len(), "every landing is moved");
    Ok(out)
}

/// The state kept across the post-images of one build: per-node marks,
/// use counts and expansions, reset by epoch, so one post-image costs what
/// its own edits cost.
#[derive(Debug)]
pub(crate) struct Work<'a, 'b> {
    lay: &'b Layout<'a>,
    position: Vec<usize>,
    mark: Vec<u32>,
    epoch: u32,
    uses: Vec<usize>,
    expansions: Vec<Option<Expansion>>,
    /// Files whose insertions have already passed the source checks.
    checked_files: Vec<bool>,
    /// For each file, the copies of its bytes that carry insertions.
    carrying_copies: Vec<Vec<usize>>,
    /// Maximum permitted post-image size in bytes (defaults to [`POST_MAX`]).
    post_max: u64,
}

impl<'a, 'b> Work<'a, 'b> {
    pub fn new(lay: &'b Layout<'a>) -> Work<'a, 'b> {
        Self::with_max(lay, POST_MAX)
    }

    pub fn with_max(lay: &'b Layout<'a>, post_max: u64) -> Work<'a, 'b> {
        let n = lay.nodes();
        let mut position = vec![0; n];
        for (k, &e) in lay.order.iter().enumerate() {
            position[e] = k;
        }
        let mut carrying_copies = vec![Vec::new(); lay.set.files.len()];
        for (ci, c) in lay.copies.iter().enumerate() {
            if !lay.carried_inserts[ci].is_empty() {
                carrying_copies[c.file].push(ci);
            }
        }
        Work {
            lay,
            position,
            mark: vec![0; n],
            epoch: 0,
            uses: vec![0; n],
            expansions: (0..n).map(|_| None).collect(),
            checked_files: vec![false; lay.set.files.len()],
            carrying_copies,
            post_max,
        }
    }

    /// The post-image bytes of file `f`, and its spelled landings when
    /// insertions are present (empty when there are no insertions, as
    /// [`slip_model::landings`] computes them).
    pub fn post_image(
        &mut self,
        f: usize,
        files: &dyn Files,
    ) -> Result<(Vec<u8>, Vec<Landing>), ApplyError> {
        let lay = self.lay;
        self.epoch += 1;
        let epoch = self.epoch;
        // The edits and insertions this post-image needs, and how often each is used.
        let mut needed = Vec::new();
        let mut stack = Vec::new();
        for &r in lay.children[lay.root(f)].iter().chain(&lay.root_inserts[f]) {
            self.mark[r] = epoch;
            self.uses[r] = 1;
            needed.push(r);
            stack.push(r);
        }
        while let Some(e) = stack.pop() {
            for c_idx in lay.copy_indices_of(e) {
                for &m in lay.carried(&lay.copies[c_idx]).iter().chain(&lay.carried_inserts[c_idx])
                {
                    if self.mark[m] != epoch {
                        self.mark[m] = epoch;
                        self.uses[m] = 0;
                        needed.push(m);
                        stack.push(m);
                    }
                    self.uses[m] += 1;
                }
            }
        }
        // The files they read, in path order.
        let mut bytes: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
        for g in lay.files_needed(f, &needed) {
            let content = read_checked(lay.set, g, files)?;
            if !self.checked_files[g] {
                check_file_insertions(lay, g, &content, &self.carrying_copies[g])?;
                self.checked_files[g] = true;
            }
            bytes.insert(g, content);
        }
        let path = &lay.set.files[f].path;
        needed.sort_unstable_by_key(|&e| self.position[e]);
        for &e in &needed {
            let x = self.expand(e, &bytes, path)?;
            if lay.inserts() == 0 {
                debug_assert_eq!(
                    x.bytes.len() as u64,
                    lay.lengths[e],
                    "an expansion has its planned length"
                );
            }
            self.expansions[e] = Some(x);
        }
        let size = lay.set.files[f].size;
        let roots = &lay.children[lay.root(f)];
        let root_ins = &lay.root_inserts[f];
        let mut post = Expansion::default();
        self.text(&mut post, &bytes[&f], roots, root_ins, (0, size), path)?;
        debug_assert!(
            needed.iter().all(|&e| self.expansions[e].is_none()),
            "every expansion was used"
        );
        if !post.marks.is_empty() {
            post = settle(&post, self.post_max, path)?;
        }
        Ok((post.bytes, post.spells))
    }

    /// The expansion of node `e` (replace or insert): its pieces in order.
    fn expand(
        &mut self,
        e: usize,
        bytes: &BTreeMap<usize, Vec<u8>>,
        path: &[u8],
    ) -> Result<Expansion, ApplyError> {
        let lay = self.lay;
        let limit = self.post_max;
        let record_spells = lay.inserts() > 0;
        let mut out = Expansion::default();
        let mut copy = lay.copy_at[e];
        for p in lay.pieces_of(e) {
            match p {
                Piece::Literal(b) => out.push_bytes(b, limit, path)?,
                Piece::Spelled { key, text } => {
                    let lo = out.bytes.len() as u64;
                    out.push_bytes(text, limit, path)?;
                    if record_spells {
                        out.spells.push((lo, out.bytes.len() as u64, *key));
                    }
                }
                Piece::Identifier { text, key } => {
                    let lo = out.bytes.len() as u64;
                    out.push_bytes(text, limit, path)?;
                    if record_spells && let Some(key) = key {
                        out.spells.push((lo, out.bytes.len() as u64, *key));
                    }
                }
                Piece::Dependent { text, .. } => out.push_bytes(text, limit, path)?,
                Piece::Copy(_) => {
                    let ci = copy;
                    copy += 1;
                    let c = lay.copies[ci];
                    self.text(
                        &mut out,
                        &bytes[&c.file],
                        lay.carried(&c),
                        &lay.carried_inserts[ci],
                        (c.lo, c.hi),
                        path,
                    )?;
                }
            }
        }
        Ok(out)
    }

    /// Appends the text of `[lo, hi)` of `file` to `out`: its bytes with
    /// each edit of `carried` replaced by its expansion and each insertion of
    /// `carried_ins` (sorted by `(at, side, rank)`) placed at its offset,
    /// clamped to `[lo, hi)`, as a marked run ([`settle`] writes the line
    /// structure).
    fn text(
        &mut self,
        out: &mut Expansion,
        file: &[u8],
        carried: &[usize],
        carried_ins: &[usize],
        (lo, hi): (u64, u64),
        path: &[u8],
    ) -> Result<(), ApplyError> {
        let lay = self.lay;
        let limit = self.post_max;
        let mut at = lo;
        let mut ins_i = 0;
        let clamped = |node: usize| lay.insert_edit(node).at.clamp(lo, hi);
        for &m in carried {
            let edit = lay.edit(m);
            while ins_i < carried_ins.len() && clamped(carried_ins[ins_i]) <= edit.lo {
                let pos = clamped(carried_ins[ins_i]);
                out.push_bytes(&file[at as usize..pos as usize], limit, path)?;
                at = pos;
                let end = ins_i
                    + carried_ins[ins_i..].iter().take_while(|&&node| clamped(node) == pos).count();
                self.emit_insertions(out, file, &carried_ins[ins_i..end], path)?;
                ins_i = end;
            }
            out.push_bytes(&file[at as usize..edit.lo as usize], limit, path)?;
            let x = self.expansions[m]
                .as_ref()
                .unwrap_or_else(|| unreachable!("edit {m} is expanded before it is used"));
            out.append(x, limit, path)?;
            self.uses[m] -= 1;
            if self.uses[m] == 0 {
                self.expansions[m] = None;
            }
            at = edit.hi;
        }
        while ins_i < carried_ins.len() {
            let pos = clamped(carried_ins[ins_i]);
            out.push_bytes(&file[at as usize..pos as usize], limit, path)?;
            at = pos;
            let end = ins_i
                + carried_ins[ins_i..].iter().take_while(|&&node| clamped(node) == pos).count();
            self.emit_insertions(out, file, &carried_ins[ins_i..end], path)?;
            ins_i = end;
        }
        out.push_bytes(&file[at as usize..hi as usize], limit, path)
    }

    /// Places a non-empty run of insertions at one offset, already sorted by
    /// `(at, side, rank)`: each is the indentation of its bound token's line
    /// and its expansion, between marks that [`settle`] reads. A run that
    /// `out` ends with, with only `[ \t]` after it, meets this one, and the
    /// two become one.
    fn emit_insertions(
        &mut self,
        out: &mut Expansion,
        file: &[u8],
        batch: &[usize],
        path: &[u8],
    ) -> Result<(), ApplyError> {
        let lay = self.lay;
        let limit = self.post_max;
        let meet = out.open_at_tail();
        let b = out.marks.len();
        out.mark(Mark::Open);
        for &node in batch {
            let ie = lay.insert_edit(node);
            let (indent, eol) = indent_and_eol(file, ie.token.lo);
            out.mark(Mark::Item { node, file: ie.file, eol });
            out.push_bytes(indent, limit, path)?;
            let x = self.expansions[node]
                .as_ref()
                .unwrap_or_else(|| unreachable!("insertion {node} is expanded before it is used"));
            out.append(x, limit, path)?;
            self.uses[node] -= 1;
            if self.uses[node] == 0 {
                self.expansions[node] = None;
            }
            out.mark(Mark::End);
        }
        out.mark(Mark::Close);
        if let Some(a) = meet {
            out.merge_runs(a, b, path)?;
        }
        Ok(())
    }
}

/// The leading `[ \t]*` indentation and line ending (`\r\n` or `\n`) of the
/// line containing byte offset `offset` in `file`.
fn indent_and_eol(file: &[u8], offset: u64) -> (&[u8], &'static [u8]) {
    let off = (offset as usize).min(file.len());
    let line_start = file[..off].iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
    let mut indent_end = line_start;
    while indent_end < file.len() && matches!(file[indent_end], b' ' | b'\t') {
        indent_end += 1;
    }
    let line_end =
        file[line_start..].iter().position(|&b| b == b'\n').map_or(file.len(), |i| line_start + i);
    let eol: &'static [u8] =
        if line_end > line_start && file[line_end - 1] == b'\r' { b"\r\n" } else { b"\n" };
    (&file[line_start..indent_end], eol)
}

/// The bytes between an insertion's offset and its bound token: `[at,
/// token.lo)` before it, `[token.hi, at)` after it.
fn gap(ie: &InsertEdit) -> (u64, u64) {
    match ie.side {
        Side::Before => (ie.at, ie.token.lo),
        Side::After => (ie.token.hi, ie.at),
    }
}

/// The source checks of the insertions of file `file_idx`, made where its
/// bytes are read (`spec/edits.md` §4.2, §7.1), under both trigraph
/// readings (apply does not know whether trigraphs are on; either reading's
/// finding counts):
///
/// - WP-174 decision 4: no preprocessing directive lies between the offset
///   and the bound token, nor strictly contains the offset
///   ([`check_directives`]);
/// - the bytes between the offset and the bound token are white space:
///   no token or literal, and no comment or literal across either end
///   ([`check_gaps`]);
/// - a copy of `file_idx` that carries an insertion whose offset lies
///   outside it (the insertion is written at the copy's nearer edge) leaves
///   only spaces and tabs, outside any comment or literal, between the
///   offset and that edge ([`check_clamps`]).
fn check_file_insertions(
    lay: &Layout<'_>,
    file_idx: usize,
    bytes: &[u8],
    copies: &[usize],
) -> Result<(), ApplyError> {
    let f = file_idx as u64;
    let ins_ed = &lay.set.insertions.edits;
    let lo = ins_ed.partition_point(|ie| ie.file < f);
    let hi = ins_ed.partition_point(|ie| ie.file <= f);
    if lo == hi {
        return Ok(());
    }
    let n = lay.edits();
    let mut clamps = Vec::new();
    for &ci in copies {
        let c = &lay.copies[ci];
        for &node in &lay.carried_inserts[ci] {
            let ie = lay.insert_edit(node);
            debug_assert_eq!(ie.file, f, "a copy carries insertions of its own file");
            let between = match ie.side {
                Side::Before if ie.at < c.lo => (ie.at, c.lo),
                Side::After if ie.at > c.hi => (c.hi, ie.at),
                Side::Before | Side::After => continue,
            };
            clamps.push((node - n, between));
        }
    }
    // The lexical elements worth keeping: those that meet a gap (a clamp's
    // bytes lie in its insertion's gap), with its ends.
    let mut keep: Vec<(u64, u64)> = ins_ed[lo..hi].iter().map(gap).collect();
    keep.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(keep.len());
    for (a, b) in keep {
        match merged.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    for trigraphs in [false, true] {
        let lexed = scan(bytes, trigraphs, &merged);
        check_directives(&lexed.directives, lo, &ins_ed[lo..hi])?;
        check_gaps(&lexed.near, lo, &ins_ed[lo..hi])?;
        check_clamps(bytes, &lexed.near, &clamps)?;
    }
    Ok(())
}

fn check_directives(dirs: &[(u64, u64)], lo: usize, ins: &[InsertEdit]) -> Result<(), ApplyError> {
    if dirs.is_empty() {
        return Ok(());
    }
    for (idx, ie) in ins.iter().enumerate() {
        let edit_idx = lo + idx;
        let (gap_lo, gap_hi) = gap(ie);
        let hits_gap = gap_lo < gap_hi && {
            // Any directive `(d_lo, d_hi)` with `d_lo < gap_hi && gap_lo < d_hi`.
            let k = dirs.partition_point(|d| d.1 <= gap_lo);
            dirs.get(k).is_some_and(|d| d.0 < gap_hi)
        };
        let inside_dir = {
            let k = dirs.partition_point(|d| d.1 <= ie.at);
            dirs.get(k).is_some_and(|d| d.0 < ie.at && ie.at < d.1)
        };
        if hits_gap || inside_dir {
            return Err(ApplyError::Invalid(format!(
                "sections.insertions.edits[{edit_idx}]: a preprocessing directive lies between \
                 the insertion offset and its bound token"
            )));
        }
    }
    Ok(())
}

/// `spec/edits.md` §4.2: the bytes between each insertion's offset and its
/// bound token are white space (spaces, tabs, form feeds, vertical tabs,
/// line endings, line splices, whole comments). A token or literal there,
/// or a comment, literal or token across either end of the gap (the
/// offset inside one), refuses the set.
fn check_gaps(near: &[(u64, u64, Lex)], lo: usize, ins: &[InsertEdit]) -> Result<(), ApplyError> {
    for (idx, ie) in ins.iter().enumerate() {
        let (g_lo, g_hi) = gap(ie);
        let first = near.partition_point(|e| e.1 <= g_lo);
        for &(e_lo, e_hi, kind) in near[first..].iter().take_while(|e| e.0 <= g_hi) {
            let in_gap = e_lo < g_hi && e_hi > g_lo;
            let across = |x: u64| e_lo < x && x < e_hi;
            if across(g_lo) || across(g_hi) {
                return Err(ApplyError::Invalid(format!(
                    "sections.insertions.edits[{}]: the insertion offset or its bound token lies \
                     inside a comment, a literal or a token (spec/edits.md §4.2)",
                    lo + idx
                )));
            }
            if in_gap && kind != Lex::Comment {
                return Err(ApplyError::Invalid(format!(
                    "sections.insertions.edits[{}]: a token lies between the insertion offset \
                     and its bound token (spec/edits.md §4.2)",
                    lo + idx
                )));
            }
        }
    }
    Ok(())
}

/// `spec/edits.md` §7.1: the bytes between an insertion's offset and the
/// edge of a copy that carries it from outside are spaces and tabs, none
/// in a comment or literal; otherwise (a token, part of a comment or of a
/// literal, a line ending, a splice) the set is refused.
fn check_clamps(
    bytes: &[u8],
    near: &[(u64, u64, Lex)],
    clamps: &[(usize, (u64, u64))],
) -> Result<(), ApplyError> {
    for &(idx, (c_lo, c_hi)) in clamps {
        let first = near.partition_point(|e| e.1 <= c_lo);
        let in_element = near.get(first).is_some_and(|e| e.0 < c_hi);
        if in_element || !blank(&bytes[c_lo as usize..c_hi as usize]) {
            return Err(ApplyError::Invalid(format!(
                "sections.insertions.edits[{idx}]: a copy carries the insertion from outside its \
                 range, and the bytes between the insertion offset and the copy's edge are not \
                 only spaces and tabs outside comments and literals (spec/edits.md §7.1)"
            )));
        }
    }
    Ok(())
}

/// A lexical element [`scan`] reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lex {
    Comment,
    Literal,
    Token,
}

/// What [`scan`] finds: every directive, and the elements that meet the
/// kept intervals.
#[derive(Debug, Default)]
struct Lexed {
    directives: Vec<(u64, u64)>,
    near: Vec<(u64, u64, Lex)>,
}

/// The elements of a scan worth keeping: those that meet one of `keep`'s
/// closed intervals (sorted, disjoint). Elements come in ascending order.
struct Near<'k> {
    keep: &'k [(u64, u64)],
    k: usize,
    out: Vec<(u64, u64, Lex)>,
}

impl Near<'_> {
    fn emit(&mut self, kind: Lex, lo: usize, hi: usize) {
        let (lo, hi) = (lo as u64, hi as u64);
        while self.keep.get(self.k).is_some_and(|u| u.1 < lo) {
            self.k += 1;
        }
        if self.keep.get(self.k).is_some_and(|u| u.0 < hi) {
            self.out.push((lo, hi, kind));
        }
    }
}

/// The length of the line splice at `p` (`\\` or, with `trigraphs`,
/// `??/`, then `[ \t\f\v]*`, then `\r\n`, `\n` or `\r`, as Kiln and clang
/// read them), or 0.
fn splice_len(bytes: &[u8], p: usize, trigraphs: bool) -> usize {
    let after = if bytes.get(p) == Some(&b'\\') {
        p + 1
    } else if trigraphs && bytes[p..].starts_with(b"??/") {
        p + 3
    } else {
        return 0;
    };
    let mut q = after;
    while q < bytes.len() && matches!(bytes[q], b' ' | b'\t' | 0x0b | 0x0c) {
        q += 1;
    }
    match (bytes.get(q), bytes.get(q + 1)) {
        // Not `\n\r`: clang pairs it, Kiln reads the `\r` as a line
        // ending that a directive may follow, and the narrower splice is
        // the one that finds every directive.
        (Some(b'\r'), Some(b'\n')) => q + 2 - p,
        (Some(b'\n' | b'\r'), _) => q + 1 - p,
        _ => 0,
    }
}

/// The first index at or after `i` that does not start a line splice.
fn skip_splices(bytes: &[u8], mut i: usize, trigraphs: bool) -> usize {
    while i < bytes.len() {
        let n = splice_len(bytes, i, trigraphs);
        if n == 0 {
            break;
        }
        i += n;
    }
    i
}

/// The logical byte at `i` (after any splices) and the index after it.
fn logical(bytes: &[u8], i: usize, trigraphs: bool) -> Option<(u8, usize)> {
    let i = skip_splices(bytes, i, trigraphs);
    bytes.get(i).map(|&b| (b, i + 1))
}

fn ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$' || b >= 0x80
}

fn ident_char(b: u8) -> bool {
    ident_start(b) || b.is_ascii_digit()
}

/// The identifier starting at `i` (an [`ident_start`] byte), read through
/// splices: its end, and its first 8 logical bytes with its logical length.
fn identifier(bytes: &[u8], i: usize, trigraphs: bool) -> (usize, [u8; 8], usize) {
    let (mut word, mut len, mut end) = ([0u8; 8], 0usize, i);
    while let Some((c, next)) = logical(bytes, end, trigraphs) {
        if !ident_char(c) {
            break;
        }
        if len < word.len() {
            word[len] = c;
        }
        len += 1;
        end = next;
    }
    (end, word, len)
}

/// The end of the comment starting at `i`, if one does (`//` or `/*`,
/// read through splices), and whether it holds a line ending. A line
/// comment ends before its line ending; a block comment that is not closed
/// runs to the end.
fn comment_at(bytes: &[u8], i: usize, trigraphs: bool) -> Option<(usize, bool)> {
    if bytes.get(i) != Some(&b'/') {
        return None;
    }
    let (second, mut j) = logical(bytes, i + 1, trigraphs)?;
    match second {
        b'/' => {
            while j < bytes.len() {
                let sl = splice_len(bytes, j, trigraphs);
                if sl > 0 {
                    j += sl;
                } else if matches!(bytes[j], b'\n' | b'\r') {
                    break;
                } else {
                    j += 1;
                }
            }
            Some((j, false))
        }
        b'*' => {
            let mut saw_eol = false;
            while j < bytes.len() {
                match bytes[j] {
                    b'\n' | b'\r' => {
                        saw_eol = true;
                        j += 1;
                    }
                    b'*' => match logical(bytes, j + 1, trigraphs) {
                        Some((b'/', after)) => return Some((after, saw_eol)),
                        _ => j += 1,
                    },
                    _ => j += 1,
                }
            }
            Some((j, saw_eol))
        }
        _ => None,
    }
}

/// The end of the string or character literal whose quote is at `i`: its
/// closing quote, or the line ending that ends it unclosed.
fn quoted_end(bytes: &[u8], i: usize, trigraphs: bool) -> usize {
    let q = bytes[i];
    let mut j = i + 1;
    while j < bytes.len() {
        let sl = splice_len(bytes, j, trigraphs);
        if sl > 0 {
            j += sl;
        } else if bytes[j] == b'\\' && j + 1 < bytes.len() {
            j += 2;
        } else if bytes[j] == q {
            return j + 1;
        } else if matches!(bytes[j], b'\n' | b'\r') {
            return j;
        } else {
            j += 1;
        }
    }
    j
}

/// The end of the raw string literal whose `"` is at `q`
/// (`"delim( ... )delim"`), or `None` when no valid delimiter and `(`
/// follow. Splices are not read inside a raw string.
fn raw_string_end(bytes: &[u8], q: usize) -> Option<usize> {
    let d0 = q + 1;
    let mut d = d0;
    while d < bytes.len()
        && d - d0 < 16
        && !matches!(bytes[d], b'(' | b')' | b'\\' | b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c)
    {
        d += 1;
    }
    if bytes.get(d) != Some(&b'(') {
        return None;
    }
    let delim = &bytes[d0..d];
    let mut j = d + 1;
    while j < bytes.len() {
        if bytes[j] == b')'
            && bytes[j + 1..].starts_with(delim)
            && bytes.get(j + 1 + delim.len()) == Some(&b'"')
        {
            return Some(j + 2 + delim.len());
        }
        j += 1;
    }
    Some(bytes.len())
}

/// The end of the pp-number starting at `i` (a digit, or `.` before one):
/// digits, letters, `_`, `.`, `'` before a digit or letter (a digit
/// separator, not a character literal), and `e`, `E`, `p` or `P` with a
/// sign.
fn pp_number_end(bytes: &[u8], i: usize, trigraphs: bool) -> usize {
    let mut end = i + 1;
    while let Some((c, next)) = logical(bytes, end, trigraphs) {
        if matches!(c, b'e' | b'E' | b'p' | b'P')
            && let Some((b'+' | b'-', after)) = logical(bytes, next, trigraphs)
        {
            end = after;
        } else if ident_char(c) || c == b'.' {
            end = next;
        } else if c == b'\''
            && let Some((d, after)) = logical(bytes, next, trigraphs)
            && (d.is_ascii_alphanumeric() || d == b'_')
        {
            end = after;
        } else {
            break;
        }
    }
    end
}

/// The index of the first byte of the next token at or after `i` on its
/// logical line, past `[ \t\f\v]`, splices and block comments; `None` at
/// a line ending, a line comment or the end.
fn next_token(bytes: &[u8], mut i: usize, trigraphs: bool) -> Option<usize> {
    loop {
        i = skip_splices(bytes, i, trigraphs);
        match *bytes.get(i)? {
            b' ' | b'\t' | 0x0b | 0x0c => i += 1,
            b'\n' | b'\r' => return None,
            b'/' => match comment_at(bytes, i, trigraphs) {
                Some((end, _)) if logical(bytes, i + 1, trigraphs).map(|c| c.0) == Some(b'*') => {
                    i = end;
                }
                Some(_) => return None,
                None => return Some(i),
            },
            _ => return Some(i),
        }
    }
}

/// Whether a logical line whose first token starts at `i` is a
/// preprocessing directive ([cpp.pre]): it starts with `#`, `%:` or (with
/// `trigraphs`) `??=`; or with `import` followed by `<`, a string, an
/// identifier or `:`; or with `module` followed by an identifier, `:` or
/// `;`; or with `export` followed by `import` or `module` (taken as a
/// directive whatever follows: the wider reading).
fn introduces_directive(bytes: &[u8], i: usize, trigraphs: bool) -> bool {
    match bytes.get(i) {
        Some(b'#') => return true,
        Some(b'%') if logical(bytes, i + 1, trigraphs).is_some_and(|c| c.0 == b':') => {
            return true;
        }
        Some(b'?') if trigraphs && bytes[i..].starts_with(b"??=") => return true,
        Some(&b) if ident_start(b) => {}
        _ => return false,
    }
    let (end, word, len) = identifier(bytes, i, trigraphs);
    let word = &word[..len.min(8)];
    let next = next_token(bytes, end, trigraphs).map(|j| (j, bytes[j]));
    match word {
        b"import" => {
            matches!(next, Some((_, c)) if c == b'<' || c == b'"' || c == b':' || ident_start(c))
        }
        b"module" => matches!(next, Some((_, c)) if c == b':' || c == b';' || ident_start(c)),
        b"export" => next.is_some_and(|(j, c)| {
            ident_start(c) && {
                let (_, w, l) = identifier(bytes, j, trigraphs);
                matches!(&w[..l.min(8)], b"import" | b"module")
            }
        }),
        _ => false,
    }
}

/// Whether text that starts a line at `i` would begin a directive under
/// either trigraph reading (WP-174 fix round 4, N-2).
fn starts_directive(bytes: &[u8], i: usize) -> bool {
    [false, true].into_iter().any(|trigraphs| {
        next_token(bytes, i, trigraphs).is_some_and(|j| introduces_directive(bytes, j, trigraphs))
    })
}

/// The end of the directive starting at `i`: the next `\n` (a lone `\r`
/// is taken not to end it, which only widens it), read through splices,
/// comments and quotes.
fn directive_end(bytes: &[u8], mut i: usize, trigraphs: bool) -> usize {
    while i < bytes.len() {
        let sl = splice_len(bytes, i, trigraphs);
        if sl > 0 {
            i += sl;
            continue;
        }
        match bytes[i] {
            b'\n' => break,
            b'/' => i = comment_at(bytes, i, trigraphs).map_or(i + 1, |c| c.0),
            b'"' | b'\'' => i = quoted_end(bytes, i, trigraphs),
            _ => i += 1,
        }
    }
    i
}

/// Scans `bytes` as C/C++ under one trigraph reading: every preprocessing
/// directive, as sorted, disjoint spans `[lo, hi)` (from its first token to
/// its line's `\n`), and the comments, literals and tokens that meet one of
/// `keep`'s closed intervals. A directive starts at a logical line start
/// ([`introduces_directive`]); a line splice (`\\` or, with `trigraphs`,
/// `??/`, then `[ \t\f\v]*`, then `\n`, `\r\n` or `\r`) joins lines, and a
/// lone `\r` ends one, as Kiln and clang read them. Comments, string,
/// character and raw string literals and pp-numbers (with digit
/// separators) are read whole, two-byte openers and closers through
/// splices.
fn scan(bytes: &[u8], trigraphs: bool, keep: &[(u64, u64)]) -> Lexed {
    let n = bytes.len();
    let mut directives = Vec::new();
    let mut near = Near { keep, k: 0, out: Vec::new() };
    let mut i = 0usize;
    let mut at_bol = true;
    while i < n {
        let sl = splice_len(bytes, i, trigraphs);
        if sl > 0 {
            i += sl;
            continue;
        }
        let b = bytes[i];
        if b == b'\n' || b == b'\r' {
            i += 1;
            at_bol = true;
            continue;
        }
        if matches!(b, b' ' | b'\t' | 0x0b | 0x0c) {
            i += 1;
            continue;
        }
        if let Some((end, saw_eol)) = comment_at(bytes, i, trigraphs) {
            near.emit(Lex::Comment, i, end);
            at_bol |= saw_eol;
            i = end;
            continue;
        }
        if at_bol && introduces_directive(bytes, i, trigraphs) {
            let end = directive_end(bytes, i, trigraphs);
            directives.push((i as u64, end as u64));
            i = end;
            continue;
        }
        at_bol = false;
        if ident_start(b) {
            let (end, word, len) = identifier(bytes, i, trigraphs);
            let raw_prefix = matches!(&word[..len.min(8)], b"R" | b"uR" | b"UR" | b"LR" | b"u8R");
            if raw_prefix
                && let Some((b'"', after)) = logical(bytes, end, trigraphs)
                && let Some(lit_end) = raw_string_end(bytes, after - 1)
            {
                near.emit(Lex::Literal, i, lit_end);
                i = lit_end;
                continue;
            }
            near.emit(Lex::Token, i, end);
            i = end;
            continue;
        }
        if b.is_ascii_digit()
            || (b == b'.' && logical(bytes, i + 1, trigraphs).is_some_and(|c| c.0.is_ascii_digit()))
        {
            let end = pp_number_end(bytes, i, trigraphs);
            near.emit(Lex::Token, i, end);
            i = end;
            continue;
        }
        if b == b'"' || b == b'\'' {
            let end = quoted_end(bytes, i, trigraphs);
            near.emit(Lex::Literal, i, end);
            i = end;
            continue;
        }
        near.emit(Lex::Token, i, i + 1);
        i += 1;
    }
    Lexed { directives, near: near.out }
}

#[cfg(test)]
mod tests {
    use std::io;

    use slip_model::edits::{Piece, Side, TokenRange, tiers};
    use slip_model::editset::{EditSet, InsertEdit, SCHEME, SetInsertions, SetState};
    use slip_model::hash::content_digest;
    use slip_model::landings::layout;
    use slip_model::{Digest, FileRef};

    use super::*;

    struct OneFile(Vec<u8>);
    impl Files for OneFile {
        fn read(&self, _: &[u8]) -> io::Result<Vec<u8>> {
            Ok(self.0.clone())
        }
        fn identity(&self, _: &[u8]) -> io::Result<Option<(u64, u64)>> {
            Ok(None)
        }
    }

    /// Whether a byte written after `b` starts a logical line (only white
    /// space since the last line ending that no splice takes), read as
    /// clang reads (`\\`, `[ \t\f\v]*`, then `\n`, `\r`, `\r\n` or `\n\r`)
    /// or as Kiln reads (the same without `\n\r`), with or without
    /// trigraphs (`??/` for `\\`).
    fn reads_bol(b: &[u8], clang: bool, trigraphs: bool) -> bool {
        reads(b, clang, trigraphs).0
    }

    /// [`reads_bol`], and whether the last byte of `b` is part of a splice.
    fn reads(b: &[u8], clang: bool, trigraphs: bool) -> (bool, bool) {
        let (mut i, mut bol, mut last_spliced) = (0, true, false);
        while i < b.len() {
            let after = if b[i] == b'\\' {
                Some(i + 1)
            } else if trigraphs && b[i..].starts_with(b"??/") {
                Some(i + 3)
            } else {
                None
            };
            if let Some(a) = after {
                let mut q = a;
                while q < b.len() && matches!(b[q], b' ' | b'\t' | 0x0b | 0x0c) {
                    q += 1;
                }
                if q < b.len() && matches!(b[q], b'\n' | b'\r') {
                    let pair = q + 1 < b.len()
                        && ((b[q] == b'\r' && b[q + 1] == b'\n')
                            || (clang && b[q] == b'\n' && b[q + 1] == b'\r'));
                    i = q + 1 + usize::from(pair);
                    last_spliced = true;
                    continue;
                }
            }
            match b[i] {
                b'\n' | b'\r' => bol = true,
                b' ' | b'\t' | 0x0b | 0x0c => {}
                _ => bol = false,
            }
            last_spliced = false;
            i += 1;
        }
        (bol, last_spliced)
    }

    /// FR3 (SF-B, SF-C and the lone `\r`): every buffer over an alphabet of
    /// code, `\\`, `??/`, horizontal white space and line endings, up to 6
    /// bytes, once broken (a line ending when it does not end in one) and
    /// with its splices closed, is at the start of a logical line for clang
    /// and Kiln, trigraphs on and off; and `splice_open` is false when no
    /// reader takes the final line ending into a splice, so no line ending
    /// is added there.
    #[test]
    fn splice_open_matches_clang_and_kiln_readers() {
        const ALPHABET: &[u8] = b"x\\ \x0c\r\n?/";
        let readers = [(true, false), (true, true), (false, false), (false, true)];
        let mut b = Vec::new();
        let mut checked = 0u64;
        for len in 0..=6u32 {
            for mut code in 0..(ALPHABET.len() as u64).pow(len) {
                b.clear();
                for _ in 0..len {
                    b.push(ALPHABET[(code % ALPHABET.len() as u64) as usize]);
                    code /= ALPHABET.len() as u64;
                }
                for eol in [&b"\n"[..], b"\r\n"] {
                    let mut x = Expansion { bytes: b.clone(), ..Expansion::default() };
                    if !matches!(x.bytes.last(), None | Some(b'\n' | b'\r')) {
                        x.push_bytes(eol, u64::MAX, b"t").unwrap();
                    }
                    x.close_splices(eol, u64::MAX, b"t").unwrap();
                    for &(clang, tri) in &readers {
                        assert!(
                            reads_bol(&x.bytes, clang, tri),
                            "{:?} then {:?}: not at a line start (clang {clang}, trigraphs {tri})",
                            String::from_utf8_lossy(&b),
                            String::from_utf8_lossy(&x.bytes)
                        );
                    }
                    checked += 1;
                }
                if matches!(b.last(), Some(b'\n' | b'\r'))
                    && readers.iter().all(|&(c, t)| !reads(&b, c, t).1)
                {
                    assert!(!splice_open(&b), "{:?}", String::from_utf8_lossy(&b));
                }
            }
        }
        assert!(checked > 500_000, "{checked}");
    }

    #[test]
    fn post_max_enforced_incrementally_before_allocating_past_limit() {
        let pre = format!("{}int x;\n", " ".repeat(40));
        let tok_lo = 40u64;
        let set = EditSet {
            scheme: SCHEME,
            plan: Digest([1; 32]),
            round: 1,
            transform: Digest([2; 32]),
            basis: Digest([3; 32]),
            state: SetState::Accepted,
            files: vec![FileRef {
                path: b"/src/a.cc".to_vec(),
                size: pre.len() as u64,
                content: content_digest(pre.as_bytes()),
            }],
            subjects: vec![],
            rules: vec![],
            edits: vec![],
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
            insertions: SetInsertions {
                edits: vec![InsertEdit {
                    file: 0,
                    at: tok_lo,
                    side: Side::Before,
                    rank: 0,
                    token: TokenRange { lo: tok_lo, hi: tok_lo + 3 },
                    pieces: vec![Piece::Literal(b"//".to_vec())],
                    subjects: vec![Digest([0x10; 32])],
                    tiers: tiers::T0,
                    macro_site: None,
                    notes: vec![],
                    observers: 1,
                    votes: 1,
                    first: vec![Digest([0xa0; 32])],
                }],
                groups: vec![],
                kept: vec![],
                unresolved: vec![],
                refusals: vec![],
            },
        };
        let lay = layout(&set).unwrap();
        let files = OneFile(pre.into_bytes());
        // Limit below formatted size (40 indent + 2 + 1 + 40 + 7 = 90) fails immediately.
        let mut work = Work::with_max(&lay, 60);
        assert!(matches!(work.post_image(0, &files), Err(ApplyError::TooLarge(_))));
        // The bytes before line structure are 89; the line ending `settle`
        // writes after the insertion makes 90, and counts (FR3: the
        // mutation sweep's N2).
        let mut work = Work::with_max(&lay, 89);
        assert!(matches!(work.post_image(0, &files), Err(ApplyError::TooLarge(_))));
        let mut work = Work::with_max(&lay, 90);
        assert_eq!(work.post_image(0, &files).unwrap().0.len(), 90);
    }
}
