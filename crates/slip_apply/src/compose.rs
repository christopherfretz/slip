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
use slip_model::overlay::OverlaySpan;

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
/// meet ([`Expansion::merge_runs`]), whatever placed them: the file's own
/// text, a copy's edge, two neighbouring copies (fix round 4, MF-1). The
/// insertions of one source gap are in the claims' `(at, side, rank)`
/// order; the insertions of different gaps, which a copy layout brings
/// together, keep the order the layout writes them in (fix round 5, MF-1).
#[derive(Debug, Default)]
pub(crate) struct Expansion {
    pub bytes: Vec<u8>,
    pub spells: Vec<Landing>,
    marks: Vec<(usize, Mark)>,
    /// Where the bytes were written from (when insertions are present, for
    /// [`check_contexts`]): from each offset on, until the next entry,
    /// what [`Src`] says. Offsets do not decrease; of two entries at one
    /// offset the later one holds.
    src: Vec<(usize, Src)>,
}

/// Where bytes of an [`Expansion`] were written from: a file of the set
/// (its index) and the source offset of the first byte, or `None` for
/// bytes no source text holds (a literal, a spelled, identifier or
/// dependent piece, an insertion's indentation). Two bytes are written
/// from one contiguous source text when they have one file and consecutive
/// offsets, whatever piece wrote each: the file's own text, a copy, two
/// copies meeting (fix round 7, R1; fix round 6 asked for one piece).
/// The flag says the byte is **in place**: written by the file's own text
/// where it lies, or by identity copies ([`Work::identity`]) at every
/// level, and never by a copy an edit makes elsewhere (fix round 7, R3:
/// Kiln's split of a source holds for its bytes in place only).
type Src = Option<(usize, u64, bool)>;

/// A line-structure mark at an offset of an expansion's bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    /// A run of insertions starts.
    Open,
    /// An insertion of the run starts (its indentation follows): its node,
    /// whose order is the claims' `(file, at, side, rank)` order, its file,
    /// its source gap ([`source_gap`]), where its bound token is
    /// ([`Anchor`]), the end of its bound token that faces the insertion
    /// (`token.lo` for `before`, `token.hi` for `after`: [`check_level`]'s
    /// Kiln split) and the line ending of its bound token's line.
    Item { node: usize, file: u64, gap: u64, anchor: Anchor, cut: u64, eol: &'static [u8] },
    /// That insertion ends.
    End,
    /// The run ends.
    Close,
}

/// Where an insertion's bound token is, for [`check_contexts`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Anchor {
    /// A `before` insertion: its bound token follows the run, after the
    /// gap's white space and whole comments.
    Before,
    /// An `after` insertion: its bound token ends `back` bytes before the
    /// run, in the text without runs, and is `len` bytes long; `None` when
    /// that is not known (a replace edit replaces the token, and the
    /// token is not in the file's own text where the run is written: see
    /// [`Own`]). A copy or other edit in the gap is measured by what it
    /// writes.
    After(Option<(u64, u64)>),
}

/// One of Kiln's `>` splits that an insertion of a file is bound at (fix
/// round 7, R2), as the file's source lexing has it under one trigraph
/// reading: the end `cut` of the insertion's bound token that faces it
/// lies strictly inside the punctuator `punct`, a `>>`, `>=` or `>>=` cut
/// right after a leading `>` ([`kiln_split`]), and `prev` is the token (or
/// literal) before that punctuator (`None`: there is none).
///
/// The bound token is the edit set's record of the split: its producer
/// takes a token's end from Kiln (`kiln_lex::token_end_split` with
/// `Ast::split_greaters`, `spec/edits.md` §2.1), so a bound token that ends
/// or starts inside a `>>` says Kiln split it there. Apply sees no other
/// Kiln record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Split {
    trigraphs: bool,
    cut: u64,
    punct: (u64, u64),
    prev: Option<(u64, u64)>,
}

/// The source gap of an offset of `file`: the start of the `[ \t]*` around
/// it. Two insertions of one file have one source gap when only spaces and
/// tabs lie between their offsets: the root writes them as one run, in the
/// claims' order.
fn source_gap(file: &[u8], at: u64) -> u64 {
    let mut s = (at as usize).min(file.len());
    while s > 0 && matches!(file[s - 1], b' ' | b'\t') {
        s -= 1;
    }
    s as u64
}

/// One insertion of a run, for [`Expansion::merge_runs`]: its marks
/// `item..=end` and bytes `lo..hi`, and whether it came from the second
/// run.
#[derive(Clone, Copy, Debug)]
struct Seg {
    marks: (usize, usize),
    bytes: (usize, usize),
    node: usize,
    file: u64,
    gap: u64,
    second: bool,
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

    /// The bytes pushed from here on are written from `src` (see [`Src`]).
    ///
    /// An entry that continues the last one (same file, the next offset, or
    /// `None` after `None`) is not pushed: [`Self::src_at`] gives every
    /// byte the same `(file, offset)` either way, so merging two pieces of
    /// one file that meet at consecutive offsets loses nothing. [`Src`]
    /// names the file, not the piece, and the checks that read it ask only
    /// for consecutive offsets of one file (fix round 7, SF-g3: the
    /// re-check's J3).
    fn origin(&mut self, src: Src) {
        let at = self.bytes.len();
        if let Some(last) = self.src.last_mut() {
            if last.0 == at {
                last.1 = src;
                return;
            }
            let continues = match (last.1, src) {
                (Some((id, off, here)), Some((next_id, next_off, there))) => {
                    id == next_id && here == there && off + (at - last.0) as u64 == next_off
                }
                (None, None) => true,
                _ => false,
            };
            if continues {
                return;
            }
        }
        self.src.push((at, src));
    }

    /// Where byte `r` was written from: its file, source offset and
    /// whether it is in place.
    fn src_at(&self, r: usize) -> Src {
        let k = self.src.partition_point(|e| e.0 <= r).checked_sub(1)?;
        let (at, src) = self.src[k];
        src.map(|(id, off, ip)| (id, off + (r - at) as u64, ip))
    }

    /// The entries of `src` for the bytes `lo..hi`, as if they were at `to`.
    fn src_range(&self, (lo, hi): (usize, usize), to: usize, out: &mut Vec<(usize, Src)>) {
        if lo >= hi {
            return;
        }
        out.push((to, self.src_at(lo)));
        let i0 = self.src.partition_point(|e| e.0 <= lo);
        let i1 = self.src.partition_point(|e| e.0 < hi);
        out.extend(self.src[i0..i1].iter().map(|&(r, s)| (r - lo + to, s)));
    }

    /// Appends `other`'s bytes, landings and marks, shifted; a run that
    /// `other` starts with meets the run `self` ends with when only `[ \t]`
    /// lies between them, and the two become one. Unless `in_place`,
    /// `other`'s bytes are not in place here ([`Src`]): it is written by a
    /// copy an edit makes.
    fn append(
        &mut self,
        other: &Expansion,
        in_place: bool,
        limit: u64,
        path: &[u8],
    ) -> Result<(), ApplyError> {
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
        self.src.extend(
            other
                .src
                .iter()
                .map(|&(at, s)| (at + shift, s.map(|(f, off, ip)| (f, off, ip && in_place)))),
        );
        self.bytes.extend_from_slice(&other.bytes);
        if let Some(a) = meet {
            self.merge_runs(a, b);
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

    /// The offset of the run [`Self::open_at_tail`] finds.
    fn run_at_tail(&self) -> Option<usize> {
        self.open_at_tail().map(|a| self.marks[a].0)
    }

    /// Whether `self` starts with `[ \t]*` (holding no landing) and then a run.
    fn opens_at_head(&self) -> bool {
        matches!(self.marks.first(), Some(&(at, Mark::Open))
            if blank(&self.bytes[..at]) && self.spells.first().is_none_or(|s| s.0 >= at as u64))
    }

    /// The length of the bytes outside its runs of insertions (white space
    /// that meeting runs move stays outside them).
    fn skeleton_len(&self) -> u64 {
        let mut depth = 0usize;
        let mut open = 0;
        let mut runs = 0;
        for &(at, m) in &self.marks {
            match m {
                Mark::Open => {
                    if depth == 0 {
                        open = at;
                    }
                    depth += 1;
                }
                Mark::Close => {
                    depth -= 1;
                    if depth == 0 {
                        runs += at - open;
                    }
                }
                Mark::Item { .. } | Mark::End => {}
            }
        }
        (self.bytes.len() - runs) as u64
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
                Mark::Item { node, file, gap, .. } if depth == 1 => {
                    start = Some((i, at, node, file, gap));
                }
                Mark::End if depth == 1 => {
                    let (item, lo, node, file, gap) = start.take().expect("an insertion ends once");
                    let second = false;
                    items.push(Seg { marks: (item, i), bytes: (lo, at), node, file, gap, second });
                }
                Mark::Item { .. } | Mark::End => {}
            }
        }
        unreachable!("every run that opens is closed")
    }

    /// Makes the run opened at mark `a` and the next run, opened at mark
    /// `b = a`'s `Close` + 1 with only `[ \t]` between them, one run, then
    /// the `[ \t]` that was between them, which [`settle`] writes after the
    /// run as it does the white space after any run. Each insertion keeps
    /// its bytes, landings and inner marks.
    ///
    /// The order (fix round 5, MF-1): the insertions of the two runs in the
    /// order they were written, except that each stretch of insertions of
    /// one source gap of one file ([`source_gap`]) is in node order, which
    /// is the claims' `(at, side, rank)` order: copies split a gap, and the
    /// root writes all of it in claim order. Insertions of different gaps
    /// (and of different files, always different gaps) met because a copy
    /// layout put them side by side, as in an exchange `[copy(b), copy(a)]`
    /// or a duplicate `[copy(a), copy(a)]`; each copy writes its own as the
    /// root does, so they keep the layout's order. The sort is stable: one
    /// insertion reached twice keeps its places.
    fn merge_runs(&mut self, a: usize, b: usize) {
        let mut items = Vec::new();
        let a_close = self.run_items(a, &mut items);
        debug_assert_eq!(a_close + 1, b, "the runs are next to each other");
        let firsts = items.len();
        let b_close = self.run_items(b, &mut items);
        for it in &mut items[firsts..] {
            it.second = true;
        }
        let s = self.marks[a].0;
        let (gap_lo, gap_hi) = (self.marks[a_close].0, self.marks[b].0);
        let moved = (gap_hi - gap_lo) as u64;
        let e = self.marks[b_close].0;
        let mut from = 0;
        while from < items.len() {
            let key = (items[from].file, items[from].gap);
            let to = from + items[from..].iter().take_while(|it| (it.file, it.gap) == key).count();
            items[from..to].sort_by_key(|it| it.node);
            from = to;
        }
        let sp_lo = self.spells.partition_point(|l| l.0 < s as u64);
        let sp_hi = self.spells.partition_point(|l| l.0 < e as u64);
        let mut bytes = Vec::with_capacity(e - s);
        let mut marks = Vec::with_capacity(b_close + 1 - a);
        let mut spells = Vec::with_capacity(sp_hi - sp_lo);
        let mut src = Vec::new();
        marks.push((s, Mark::Open));
        for it in &items {
            let (lo, hi) = it.bytes;
            let at = s + bytes.len();
            self.src_range((lo, hi), at, &mut src);
            let first = marks.len();
            marks
                .extend(self.marks[it.marks.0..=it.marks.1].iter().map(|&(p, m)| (p - lo + at, m)));
            // The second run's insertions now sit `moved` bytes earlier, in
            // the text without runs: an `after` insertion's bound token is
            // that much nearer.
            if it.second
                && let (_, Mark::Item { anchor: Anchor::After(tok), .. }) = &mut marks[first]
            {
                *tok = tok.and_then(|(back, len)| Some((back.checked_sub(moved)?, len)));
            }
            let l0 = self.spells.partition_point(|l| l.0 < lo as u64);
            let l1 = self.spells.partition_point(|l| l.0 < hi as u64);
            let shift = |x: u64| x - lo as u64 + at as u64;
            spells.extend(self.spells[l0..l1].iter().map(|&(x, y, k)| (shift(x), shift(y), k)));
            bytes.extend_from_slice(&self.bytes[lo..hi]);
        }
        marks.push((s + bytes.len(), Mark::Close));
        self.src_range((gap_lo, gap_hi), s + bytes.len(), &mut src);
        bytes.extend_from_slice(&self.bytes[gap_lo..gap_hi]);
        debug_assert_eq!(s + bytes.len(), e, "a run is its insertions");
        debug_assert_eq!(spells.len(), sp_hi - sp_lo, "every landing of the runs is in one");
        // What follows the runs keeps its source.
        src.push((e, self.src_at(e)));
        let src_lo = self.src.partition_point(|x| x.0 < s);
        let src_hi = self.src.partition_point(|x| x.0 < e);
        self.bytes[s..e].copy_from_slice(&bytes);
        self.marks.splice(a..=b_close, marks);
        self.spells.splice(sp_lo..sp_hi, spells);
        self.src.splice(src_lo..src_hi, src);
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

/// What [`settle`] gives: the settled text and the regions it rewrote.
type Settled = (Expansion, Vec<Region>);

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
///
/// Returns the settled text and the [`Region`]s it rewrote: outside them,
/// each byte of `raw` is written as it was, shifted.
fn settle(raw: &Expansion, limit: u64, path: &[u8]) -> Result<Settled, ApplyError> {
    let mut out = Expansion {
        bytes: Vec::with_capacity(raw.bytes.len() + 2 * raw.marks.len()),
        spells: Vec::with_capacity(raw.spells.len()),
        marks: Vec::new(),
        // The checks that read sources are made before.
        src: Vec::new(),
    };
    let mut runs: Vec<Run> = Vec::new();
    let mut regions: Vec<Region> = Vec::new();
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
                Region::open(&mut regions, runs.is_empty(), (k - 1, at), (ws, out.bytes.len()));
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
                Region::close(&mut regions, runs.is_empty(), at, out.bytes.len());
            }
        }
    }
    debug_assert!(runs.is_empty(), "every run of insertions is closed");
    out.copy_raw(raw, &mut next_spell, (cur, raw.bytes.len()), limit, path)?;
    debug_assert_eq!(next_spell, raw.spells.len(), "every landing is moved");
    Ok((out, regions))
}

/// What [`settle`] rewrote for one or more top-level runs of insertions:
/// the bytes `raw.0..raw.1` of the raw text (the `[ \t]*` it moved, then the
/// runs) became `post.0..post.1`; `opens` are the mark indices of the first
/// and last run's `Open`. Two runs are one region when the white space the
/// second moves reaches into the first's.
#[derive(Clone, Copy, Debug)]
struct Region {
    opens: (usize, usize),
    raw: (usize, usize),
    post: (usize, usize),
}

impl Region {
    /// A run opens at mark `open`, raw offset `at`, where the settled text
    /// is `len` long and the white space it moves starts at `ws`: when it
    /// is a top-level run (`top`), its region starts there. Up to here the
    /// settled text is the raw text shifted since the last region, unless
    /// that white space reaches into the last region (its moved white
    /// space): the two are one region.
    fn open(
        regions: &mut Vec<Region>,
        top: bool,
        (open, at): (usize, usize),
        (ws, len): (usize, usize),
    ) {
        if !top {
            return;
        }
        match regions.last_mut() {
            Some(last) if ws < last.post.1 => last.opens.1 = open,
            _ => regions.push(Region {
                opens: (open, open),
                raw: (at - (len - ws), at),
                post: (ws, ws),
            }),
        }
    }

    /// A run closed at raw offset `at`, the settled text now `len` long:
    /// when it is a top-level run (`top`), its region ends there.
    fn close(regions: &mut [Region], top: bool, at: usize, len: usize) {
        if top {
            let region = regions.last_mut().expect("a top-level run has a region");
            (region.raw.1, region.post.1) = (at, len);
        }
    }
}

/// What the root text of a post-image wrote for one of its top-level edits
/// or batches of insertions (or several, when their runs of insertions met
/// and became one: [`Expansion::merge_runs`]), for its `OVLY` v2 span
/// (`spec/edits.md` §7.1, WP-188): the source bytes `pre.0..pre.1` it
/// replaces, the raw bytes `raw.0..raw.1` it wrote, and the marks
/// `marks.0..marks.1` it wrote. Outside its items, the raw text is the
/// file's own text.
#[derive(Clone, Copy, Debug)]
struct RootItem {
    pre: (u64, u64),
    raw: (usize, usize),
    marks: (usize, usize),
}

/// Records a root item written from `(raw, marks)` (the lengths before it)
/// to the end of `out`. `meet`: the raw offset of the run it met, when its
/// run met one `out` ended with; every item from that run on is part of it.
fn record_item(
    items: &mut Vec<RootItem>,
    pre: (u64, u64),
    (raw, marks): (usize, usize),
    out: &Expansion,
    meet: Option<usize>,
) {
    let mut it = RootItem { pre, raw: (raw, out.bytes.len()), marks: (marks, out.marks.len()) };
    if let Some(s) = meet {
        while let Some(prev) = items.last()
            && prev.raw.1 >= s
        {
            it.pre.0 = prev.pre.0;
            it.raw.0 = prev.raw.0;
            it.marks.0 = prev.marks.0;
            items.pop();
        }
    }
    items.push(it);
}

/// The `OVLY` v2 spans of a post-image (`spec/edits.md` §7.1, WP-188): one
/// per root item ([`RootItem`]) as [`settle`] wrote it (`regions`; none
/// when the post-image has no insertions). An item whose region moved white
/// space from before it starts there; items that one region or moved white
/// space joins are one span.
fn root_spans(items: &[RootItem], regions: &[Region]) -> Vec<OverlaySpan> {
    /// Items joined: their `pre` and `raw`, the raw start `lo` of the white
    /// space their first region moved, the last open of their regions and
    /// their regions' indices.
    struct Group {
        pre: (u64, u64),
        raw: (usize, usize),
        lo: usize,
        reach: Option<usize>,
        regions: Option<(usize, usize)>,
    }
    let mut groups: Vec<Group> = Vec::with_capacity(items.len());
    let mut rp = 0;
    for it in items {
        let mut g = Group { pre: it.pre, raw: it.raw, lo: it.raw.0, reach: None, regions: None };
        while let Some(r) = regions.get(rp)
            && r.opens.0 < it.marks.1
        {
            debug_assert!(r.opens.0 >= it.marks.0, "every region is an item's");
            g.lo = g.lo.min(r.raw.0);
            g.regions = Some((g.regions.map_or(rp, |x| x.0), rp));
            g.reach = Some(r.opens.1);
            rp += 1;
        }
        while let Some(prev) = groups.last() {
            let joined = prev.reach.is_some_and(|k| k >= it.marks.0) || g.lo < prev.raw.1;
            if !joined {
                break;
            }
            let prev = groups.pop().expect("a group is there");
            g = Group {
                pre: (prev.pre.0, g.pre.1),
                raw: (prev.raw.0, g.raw.1),
                lo: prev.lo.min(g.lo),
                reach: g.reach.or(prev.reach),
                regions: match (prev.regions, g.regions) {
                    (Some((a, _)), Some((_, b))) => Some((a, b)),
                    (a, b) => a.or(b),
                },
            };
        }
        groups.push(g);
    }
    debug_assert_eq!(rp, regions.len(), "every region is an item's");
    let mut spans = Vec::with_capacity(groups.len());
    // The settled offset of a raw byte outside the regions, less its own.
    let mut shift = 0i64;
    for g in &groups {
        let lo = g.lo.min(g.raw.0);
        let post_lo = lo as i64 + shift;
        if let Some((_, last)) = g.regions {
            let r = regions[last];
            shift = r.post.1 as i64 - r.raw.1 as i64;
        }
        let post_hi = g.raw.1 as i64 + shift;
        let span = OverlaySpan {
            pre_lo: g.pre.0 - (g.raw.0 - lo) as u64,
            pre_hi: g.pre.1,
            post_lo: post_lo as u64,
            post_hi: post_hi as u64,
        };
        push_span(&mut spans, span);
    }
    spans
}

/// Appends `s` to `spans`, keeping the list strictly ascending and disjoint in
/// both coordinates (merging only if whitespace displacement caused an overlap
/// or identical coordinate endpoint with the previous span).
fn push_span(spans: &mut Vec<OverlaySpan>, s: OverlaySpan) {
    if s.pre_lo == s.pre_hi && s.post_lo == s.post_hi {
        return;
    }
    if let Some(prev) = spans.last_mut() {
        let pre_ok = prev.pre_hi <= s.pre_lo && (prev.pre_lo, prev.pre_hi) < (s.pre_lo, s.pre_hi);
        let post_ok =
            prev.post_hi <= s.post_lo && (prev.post_lo, prev.post_hi) < (s.post_lo, s.post_hi);
        if !pre_ok || !post_ok {
            prev.pre_lo = prev.pre_lo.min(s.pre_lo);
            prev.pre_hi = prev.pre_hi.max(s.pre_hi);
            prev.post_lo = prev.post_lo.min(s.post_lo);
            prev.post_hi = prev.post_hi.max(s.post_hi);
            return;
        }
    }
    spans.push(s);
}

// Not `cfg(debug_assertions)`: `debug_assert!` type-checks its argument in
// release builds too, so the function must exist there.
fn spans_match_bytes(pre: &[u8], post: &[u8], spans: &[OverlaySpan]) -> bool {
    let mut pre_cur = 0usize;
    let mut post_cur = 0usize;
    for s in spans {
        let (pre_lo, pre_hi, post_lo, post_hi) =
            (s.pre_lo as usize, s.pre_hi as usize, s.post_lo as usize, s.post_hi as usize);
        if pre_lo < pre_cur || pre_lo > pre_hi || pre_hi > pre.len() {
            return false;
        }
        if post_lo < post_cur || post_lo > post_hi || post_hi > post.len() {
            return false;
        }
        if pre[pre_cur..pre_lo] != post[post_cur..post_lo] {
            return false;
        }
        pre_cur = pre_hi;
        post_cur = post_hi;
    }
    pre[pre_cur..] == post[post_cur..]
}

/// A run of a [`Level`]: its offset in the text, its range of `afters` and
/// its range of `cuts`.
type LevelRun = (usize, (usize, usize), (usize, usize));

/// The text of one level of a post-image without its runs of insertions,
/// for [`check_contexts`]: the whole post-image, or one insertion's text.
#[derive(Debug, Default)]
struct Level {
    /// The ranges of the raw bytes this level's text is made of, in order.
    segs: Vec<(usize, usize)>,
    /// The raw offset up to which this level's bytes are taken.
    cur: usize,
    /// The length of the text so far.
    len: usize,
    /// Each run of the level.
    runs: Vec<LevelRun>,
    /// The bound tokens of the runs' `after` insertions, in the text
    /// (`None`: not known).
    afters: Vec<Option<(usize, usize)>>,
    /// The file and the facing end of the bound token of each insertion
    /// of the runs (`Mark::Item`'s `cut`).
    cuts: Vec<(u64, u64)>,
}

impl Level {
    fn at(cur: usize) -> Level {
        Level { cur, ..Level::default() }
    }

    fn take(&mut self, to: usize) {
        if to > self.cur {
            self.segs.push((self.cur, to));
            self.len += to - self.cur;
        }
        self.cur = to;
    }
}

/// `spec/edits.md` §7.1 (fix round 5, MF-2): a run of insertions never
/// lands inside a directive, a comment, a literal or a token of the
/// post-image. A copy can carry an insertion to a place a literal piece or
/// another copy puts inside one (a `#define` line, a `//` comment, a string),
/// where the line breaks [`settle`] writes would end it, or the text would
/// be read as part of it.
///
/// Each level (the post-image, and each insertion's own text, which holds
/// runs when a copy in it carries insertions) is lexed without its runs,
/// under both trigraph readings ([`scan`]), and each run's offset `p` in it
/// is looked at. The set is refused, as `Invalid`, when:
///
/// - a directive holds `p` after its first byte: `lo < p < hi`, the
///   directive's continuation lines included;
/// - a comment, a literal or a token holds `p` strictly inside, except at
///   one of Kiln's `>` splits of the source, kept whole ([`split_kept`]);
/// - a comment, a literal or a directive ends at `p` (a line comment, an
///   unterminated literal, a directive at its line's end; a block comment
///   or a literal before its closer) and an `after` insertion's bound token
///   ends inside it, or where that token is is not known. The token is
///   then commented out, in a string or in a directive, and the text would
///   not be.
///
/// An `after` insertion whose bound token is before such an element, with
/// the element in its gap (`int a; // c` and the insertion after `;`), and
/// a `before` insertion (its bound token follows the run and its gap's
/// white space) are not refused for an element that ends at `p`.
fn check_contexts(raw: &Expansion, splits: &[Vec<Split>], path: &[u8]) -> Result<(), ApplyError> {
    let mut levels = vec![Level::at(0)];
    for &(at, mark) in &raw.marks {
        match mark {
            Mark::Open => {
                let l = levels.last_mut().expect("a level is open");
                l.take(at);
                let (n, c) = (l.afters.len(), l.cuts.len());
                l.runs.push((l.len, (n, n), (c, c)));
            }
            Mark::Item { anchor, file, cut, .. } => {
                let l = levels.last_mut().expect("a level is open");
                l.cuts.push((file, cut));
                l.runs.last_mut().expect("an insertion is in a run").2.1 += 1;
                if let Anchor::After(tok) = anchor {
                    let run = l.runs.last_mut().expect("an insertion is in a run");
                    let p = run.0 as u64;
                    let tok = tok.and_then(|(back, len)| {
                        let hi = p.checked_sub(back)?;
                        Some((hi.checked_sub(len)? as usize, hi as usize))
                    });
                    l.afters.push(tok);
                    run.1.1 += 1;
                }
                levels.push(Level::at(at));
            }
            Mark::End => {
                let mut l = levels.pop().expect("an insertion is a level");
                l.take(at);
                check_level(raw, &l, splits, path)?;
            }
            Mark::Close => levels.last_mut().expect("a level is open").cur = at,
        }
    }
    let mut top = levels.pop().expect("the post-image is a level");
    debug_assert!(levels.is_empty(), "every insertion ends");
    top.take(raw.bytes.len());
    check_level(raw, &top, splits, path)
}

/// [`check_contexts`] for one level.
fn check_level(
    raw: &Expansion,
    l: &Level,
    splits: &[Vec<Split>],
    path: &[u8],
) -> Result<(), ApplyError> {
    if l.runs.is_empty() {
        return Ok(());
    }
    let mut text = Vec::with_capacity(l.len);
    for &(lo, hi) in &l.segs {
        text.extend_from_slice(&raw.bytes[lo..hi]);
    }
    let mut keep = Vec::with_capacity(l.runs.len() + l.afters.len());
    for &(p, _, _) in &l.runs {
        keep.push((p.saturating_sub(1) as u64, p as u64));
    }
    keep.extend(l.afters.iter().flatten().map(|&(lo, hi)| (lo as u64, hi as u64)));
    let keep = merged(keep);
    // Where each segment of `text` starts in it.
    let mut starts = Vec::with_capacity(l.segs.len());
    let mut len = 0;
    for &(lo, hi) in &l.segs {
        starts.push(len);
        len += hi - lo;
    }
    // Where `text[lo..hi]` was written from, when it was written from one
    // contiguous source text: one file, its bytes at consecutive offsets,
    // from any pieces (fix round 7, R1).
    // The flag: every byte in place (fix round 7, R3).
    let src_run = |lo: u64, hi: u64| -> Src {
        let mut first: Src = None;
        for i in lo as usize..hi as usize {
            let k = starts.partition_point(|&s| s <= i) - 1;
            let (f, off, ip) = raw.src_at(l.segs[k].0 + (i - starts[k]))?;
            match first {
                None => first = Some((f, off, ip)),
                Some((f0, o0, ip0)) if (f0, o0 + (i - lo as usize) as u64) == (f, off) => {
                    first = Some((f0, o0, ip0 && ip));
                }
                Some(_) => return None,
            }
        }
        first
    };
    let refuse = |what: &str| {
        Err(ApplyError::Invalid(format!(
            "{}: a run of insertions would land {what} of the post-image, which its line \
             breaks would end or where its text would not be code (spec/edits.md §7.1)",
            String::from_utf8_lossy(path)
        )))
    };
    for trigraphs in [false, true] {
        let lexed = scan(&text, trigraphs, &keep);
        for &(p, (a0, a1), (c0, c1)) in &l.runs {
            let p = p as u64;
            // The bound token of an `after` insertion of the run ends inside
            // `(lo, hi]` and is not the whole element, or is not known.
            let token_in = |lo: u64, hi: u64| {
                l.afters[a0..a1].iter().any(|t| {
                    t.is_none_or(|(t_lo, t_hi)| {
                        lo < t_hi as u64 && (t_lo as u64, t_hi as u64) != (lo, hi)
                    })
                })
            };
            let k = lexed.directives.partition_point(|d| d.1 < p);
            if let Some(&(d_lo, d_hi)) = lexed.directives.get(k)
                && d_lo < p
                && (p < d_hi || token_in(d_lo, d_hi))
            {
                return refuse("inside a preprocessing directive");
            }
            let first = lexed.near.partition_point(|e| e.1 < p);
            let near = lexed.near[first..].iter().zip(&lexed.prev[first..]);
            for (&(lo, hi, kind), &prev) in near.take_while(|e| e.0.0 < p) {
                // Kiln splits a `>>` it reads in a source text, in its
                // context: not one the post-image forms or cuts.
                let inside = if p < hi {
                    let kept = || {
                        split_kept(SplitAt {
                            splits,
                            cuts: &l.cuts[c0..c1],
                            trigraphs,
                            punct: (lo, hi),
                            prev,
                            p,
                            src_run: &src_run,
                        })
                    };
                    kind != Lex::Token
                        || !kiln_split(&text, lo, p, trigraphs)
                        || match kept() {
                            Kept::Yes => false,
                            Kept::No => true,
                            Kept::Displaced => {
                                return Err(ApplyError::Invalid(format!(
                                    "{}: a run of insertions would land at a `>` split of the source \
                                 written through a copy an edit makes, where Kiln's split may not \
                                 hold; only the source in place or an identity copy keeps it \
                                 (spec/edits.md §7.1)",
                                    String::from_utf8_lossy(path)
                                )));
                            }
                        }
                } else {
                    kind != Lex::Token && token_in(lo, hi)
                };
                if inside {
                    return refuse("inside a comment, a literal or a token");
                }
            }
        }
    }
    Ok(())
}

/// A run strictly inside a punctuator of a level's text, right after one of
/// its leading `>`s, for [`split_kept`]: the files' splits, the run's
/// insertions' cuts (`Level::cuts`), the trigraph reading, the punctuator
/// and the token before it in the text, the run's offset, and where text
/// was written from (`check_level`'s `src_run`).
#[derive(Clone, Copy)]
struct SplitAt<'a> {
    splits: &'a [Vec<Split>],
    cuts: &'a [(u64, u64)],
    trigraphs: bool,
    punct: (u64, u64),
    prev: Option<(u64, u64)>,
    p: u64,
    src_run: &'a dyn Fn(u64, u64) -> Src,
}

/// Whether a run at `p`, strictly inside the punctuator `punct` of a
/// level's text right after one of its leading `>`s, is at one of Kiln's
/// splits of the source, kept (fix round 7, R1 and R2; `spec/edits.md`
/// §7.1, *Context*):
///
/// - the token before it, what lies between, and the punctuator were
///   written from one contiguous source text: one file, its bytes at
///   consecutive offsets, every byte, from any pieces (R1);
/// - Kiln split it there: every insertion of the run is of that file and
///   bound at that offset ([`Split`]: the bound token is the edit set's
///   record of Kiln's split), and the file's source lexing has exactly
///   this punctuator there, whole: no edit cut it, nor joined anything to
///   it;
/// - the token before it is the source's token before it, written with
///   it from the same consecutive source bytes: no edit cut, replaced or
///   deleted it, nor put the punctuator after another token (a copy of a
///   `>>` alone placed elsewhere).
///
/// - and those bytes are in place ([`Src`]): the file's own text, or
///   identity copies. Through a copy an edit makes the bytes reach another
///   context, where only a parse could say the split holds (a copied `n>>`
///   in an expression is a shift): [`Kept::Displaced`], refused with its
///   own cause (fix round 7, R3, fail closed).
///
/// Apply does not see the `<` the split closes: an edit that changes the
/// context before the token before, the bytes staying in place, is not
/// refused by this rule.
fn split_kept(at: SplitAt<'_>) -> Kept {
    let SplitAt { splits, cuts, trigraphs, punct: (lo, hi), prev, p, src_run } = at;
    // The token before, what lies between, and the punctuator: one run of
    // one file's bytes at consecutive offsets, whatever the pieces.
    let Some((u_lo, u_hi)) = prev else {
        return Kept::No;
    };
    let Some((f, t, in_place)) = src_run(u_lo, hi) else {
        return Kept::No;
    };
    let s = t + (lo - u_lo);
    let cut = s + (p - lo);
    // Every insertion of the run is bound at that cut of that file. Where
    // runs land makes this hold already: a run between bytes `x - 1` and
    // `x` of one file holds only insertions carried at offset `x` of that
    // file (a copy is never empty), and an insertion carried at a split is
    // at its bound token's edge there: a split has no gap but a splice,
    // and an `at` in the splice or past it is refused before
    // (`check_gaps`; `fr7_split_through_a_splice`). It is kept as the
    // statement of the rule (mutant K2b is equivalent).
    if cuts.is_empty() || cuts.iter().any(|&c| c != (f as u64, cut)) {
        return Kept::No;
    }
    let Some(split) = splits[f].iter().find(|x| (x.trigraphs, x.cut) == (trigraphs, cut)) else {
        return Kept::No;
    };
    if split.punct != (s, s + (hi - lo)) || split.prev != Some((t, t + (u_hi - u_lo))) {
        Kept::No
    } else if !in_place {
        Kept::Displaced
    } else {
        Kept::Yes
    }
}

/// What [`split_kept`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kept {
    /// One of Kiln's splits of the source, kept.
    Yes,
    /// Not a split of the source, or not kept whole.
    No,
    /// A split of the source, kept whole, written through a copy an edit
    /// makes: refused with its own cause (R3).
    Displaced,
}

/// Closed intervals, sorted and with those that meet made one.
fn merged(mut keep: Vec<(u64, u64)>) -> Vec<(u64, u64)> {
    keep.sort_unstable();
    let mut out: Vec<(u64, u64)> = Vec::with_capacity(keep.len());
    for (a, b) in keep {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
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
    /// For each file, Kiln's `>` splits its insertions are bound at
    /// ([`Split`]), found where its bytes are read.
    splits: Vec<Vec<Split>>,
}

/// Result of [`Work::post_image`]: post-image bytes, spelled landings, and
/// applied `OVLY` v2 spans.
pub type PostImage = (Vec<u8>, Vec<Landing>, Vec<OverlaySpan>);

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
            splits: vec![Vec::new(); lay.set.files.len()],
        }
    }

    /// The post-image bytes of file `f`, its spelled landings (when
    /// insertions are present; empty otherwise, as [`slip_model::landings`]
    /// computes them), and its applied edit spans (`OVLY` v2; `spec/edits.md`
    /// §7.1, WP-188).
    pub fn post_image(&mut self, f: usize, files: &dyn Files) -> Result<PostImage, ApplyError> {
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
                self.splits[g] = check_file_insertions(lay, g, &content, &self.carrying_copies[g])?;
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
        let mut items = Vec::new();
        self.text(
            &mut post,
            (f, &bytes[&f], true),
            (roots, root_ins),
            (0, size),
            path,
            Some(&mut items),
        )?;
        debug_assert!(
            needed.iter().all(|&e| self.expansions[e].is_none()),
            "every expansion was used"
        );
        let mut regions = Vec::new();
        if !post.marks.is_empty() {
            check_contexts(&post, &self.splits, path)?;
            (post, regions) = settle(&post, self.post_max, path)?;
        }
        let spans = root_spans(&items, &regions);
        debug_assert!(
            spans_match_bytes(&bytes[&f], &post.bytes, &spans),
            "compose emitted OVLY v2 spans that do not match pre/post bytes"
        );
        Ok((post.bytes, post.spells, spans))
    }

    /// Whether node `e` is an identity copy: a replace edit whose pieces are
    /// all copies of its own file that, in order, write exactly the bytes
    /// it replaces (`spec/edits.md` §7.1; cut anywhere). Its copies write
    /// their bytes in place ([`Src`]). An insertion never is one.
    fn identity(&self, e: usize) -> bool {
        let lay = self.lay;
        if e >= lay.edits() {
            return false;
        }
        let edit = lay.edit(e);
        let copies = lay.copies_of(e);
        let mut at = edit.lo;
        copies.len() == edit.pieces.len()
            && copies.iter().all(|c| {
                let ok = c.file as u64 == edit.file && c.lo == at;
                at = c.hi;
                ok
            })
            && at == edit.hi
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
        let identity = record_spells && self.identity(e);
        for p in lay.pieces_of(e) {
            if record_spells && !matches!(p, Piece::Copy(_)) {
                out.origin(None);
            }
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
                        (c.file, &bytes[&c.file], identity),
                        (lay.carried(&c), &lay.carried_inserts[ci]),
                        (c.lo, c.hi),
                        path,
                        None,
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
    /// structure). `in_place`: the text is written where it lies (the
    /// root, or an identity copy's), as [`Src`] records. `items`, for the
    /// root text only: what each edit and batch of insertions wrote
    /// ([`RootItem`], for the `OVLY` v2 spans).
    fn text(
        &mut self,
        out: &mut Expansion,
        (fi, file, in_place): (usize, &[u8], bool),
        (carried, carried_ins): (&[usize], &[usize]),
        (lo, hi): (u64, u64),
        path: &[u8],
        mut items: Option<&mut Vec<RootItem>>,
    ) -> Result<(), ApplyError> {
        let lay = self.lay;
        let limit = self.post_max;
        let mut at = lo;
        // Where the file's own text is in what this call writes, for the
        // bound tokens of `after` insertions.
        let mut own = Own::default();
        // Where the file's own text written here is from (fix round 7, R1).
        let track = lay.inserts() > 0;
        let from = |out: &mut Expansion, x: u64| {
            if track {
                out.origin(Some((fi, x, in_place)));
            }
        };
        let mut ins_i = 0;
        let clamped = |node: usize| lay.insert_edit(node).at.clamp(lo, hi);
        for &m in carried {
            let edit = lay.edit(m);
            while ins_i < carried_ins.len() && clamped(carried_ins[ins_i]) <= edit.lo {
                let pos = clamped(carried_ins[ins_i]);
                from(out, at);
                out.push_bytes(&file[at as usize..pos as usize], limit, path)?;
                own.text(at, pos);
                let end = ins_i
                    + carried_ins[ins_i..].iter().take_while(|&&node| clamped(node) == pos).count();
                let (before, meet) = ((out.bytes.len(), out.marks.len()), out.run_at_tail());
                self.emit_insertions(out, file, &carried_ins[ins_i..end], &own, path)?;
                if let Some(items) = items.as_deref_mut() {
                    record_item(items, (pos, pos), before, out, meet);
                }
                at = pos;
                ins_i = end;
            }
            from(out, at);
            out.push_bytes(&file[at as usize..edit.lo as usize], limit, path)?;
            own.text(at, edit.lo);
            let x = self.expansions[m]
                .as_ref()
                .unwrap_or_else(|| unreachable!("edit {m} is expanded before it is used"));
            let before = (out.bytes.len(), out.marks.len());
            let meet = if x.opens_at_head() { out.run_at_tail() } else { None };
            out.append(x, in_place, limit, path)?;
            if let Some(items) = items.as_deref_mut() {
                record_item(items, (edit.lo, edit.hi), before, out, meet);
            }
            own.skeleton += x.skeleton_len();
            self.uses[m] -= 1;
            if self.uses[m] == 0 {
                self.expansions[m] = None;
            }
            at = edit.hi;
        }
        while ins_i < carried_ins.len() {
            let pos = clamped(carried_ins[ins_i]);
            from(out, at);
            out.push_bytes(&file[at as usize..pos as usize], limit, path)?;
            own.text(at, pos);
            let end = ins_i
                + carried_ins[ins_i..].iter().take_while(|&&node| clamped(node) == pos).count();
            let (before, meet) = ((out.bytes.len(), out.marks.len()), out.run_at_tail());
            self.emit_insertions(out, file, &carried_ins[ins_i..end], &own, path)?;
            if let Some(items) = items.as_deref_mut() {
                record_item(items, (pos, pos), before, out, meet);
            }
            at = pos;
            ins_i = end;
        }
        from(out, at);
        out.push_bytes(&file[at as usize..hi as usize], limit, path)
    }

    /// Places a non-empty run of insertions at one offset, already sorted by
    /// `(at, side, rank)`: each is the indentation of its bound token's line
    /// and its expansion, between marks that [`settle`] reads. `own` says
    /// where `file`'s own text is in what [`Self::text`] has written so far.
    /// A run that `out` ends with, with only `[ \t]` after it, meets this
    /// one, and the two become one.
    fn emit_insertions(
        &mut self,
        out: &mut Expansion,
        file: &[u8],
        batch: &[usize],
        own: &Own,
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
            let anchor = match ie.side {
                Side::Before => Anchor::Before,
                Side::After => Anchor::After(
                    own.back(ie.token.lo, ie.token.hi)
                        .map(|back| (back, ie.token.hi - ie.token.lo)),
                ),
            };
            let gap = source_gap(file, ie.at);
            let cut = match ie.side {
                Side::Before => ie.token.lo,
                Side::After => ie.token.hi,
            };
            out.mark(Mark::Item { node, file: ie.file, gap, anchor, cut, eol });
            out.origin(None);
            out.push_bytes(indent, limit, path)?;
            let x = self.expansions[node]
                .as_ref()
                .unwrap_or_else(|| unreachable!("insertion {node} is expanded before it is used"));
            out.append(x, true, limit, path)?;
            self.uses[node] -= 1;
            if self.uses[node] == 0 {
                self.expansions[node] = None;
            }
            out.mark(Mark::End);
        }
        out.mark(Mark::Close);
        if let Some(a) = meet {
            out.merge_runs(a, b);
        }
        Ok(())
    }
}

/// Where one call of [`Work::text`] has written its file's own text, in the
/// text it has written without runs of insertions (the text
/// [`check_contexts`] lexes): each stretch `[src_lo, src_hi)` of the file
/// and its offset there. An `after` insertion's bound token is known when
/// it lies in one stretch: copies and other edits between it and the run
/// are measured by what they write ([`Expansion::skeleton_len`]).
#[derive(Debug, Default)]
struct Own {
    stretches: Vec<(u64, u64, u64)>,
    /// The length written so far, without runs.
    skeleton: u64,
}

impl Own {
    /// The file's `[lo, hi)` was written as it is.
    fn text(&mut self, lo: u64, hi: u64) {
        if lo >= hi {
            return;
        }
        match self.stretches.last_mut() {
            Some(last) if last.1 == lo && last.2 + (last.1 - last.0) == self.skeleton => {
                last.1 = hi;
            }
            _ => self.stretches.push((lo, hi, self.skeleton)),
        }
        self.skeleton += hi - lo;
    }

    /// How far before the end of what is written the file's `[lo, hi)`
    /// ends, in the text without runs, when it was written as it is.
    fn back(&self, lo: u64, hi: u64) -> Option<u64> {
        let k = self.stretches.partition_point(|s| s.1 < hi);
        let &(s_lo, s_hi, at) = self.stretches.get(k)?;
        (s_lo <= lo && hi <= s_hi).then(|| self.skeleton - (at + hi - s_lo))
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
///
/// Returns the Kiln splits the insertions are bound at ([`Split`]), sorted.
fn check_file_insertions(
    lay: &Layout<'_>,
    file_idx: usize,
    bytes: &[u8],
    copies: &[usize],
) -> Result<Vec<Split>, ApplyError> {
    let f = file_idx as u64;
    let ins_ed = &lay.set.insertions.edits;
    let lo = ins_ed.partition_point(|ie| ie.file < f);
    let hi = ins_ed.partition_point(|ie| ie.file <= f);
    let mut splits = Vec::new();
    if lo == hi {
        return Ok(splits);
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
    // The lexical elements worth keeping: those that meet a gap or its
    // bound token (a clamp's bytes lie in its insertion's gap), with their
    // ends.
    let keep = merged(
        ins_ed[lo..hi]
            .iter()
            .map(|ie| {
                let (g_lo, g_hi) = gap(ie);
                (g_lo.min(ie.token.lo), g_hi.max(ie.token.hi))
            })
            .collect(),
    );
    for trigraphs in [false, true] {
        let lexed = scan(bytes, trigraphs, &keep);
        check_directives(&lexed.directives, lo, &ins_ed[lo..hi])?;
        check_gaps(bytes, trigraphs, &lexed.near, lo, &ins_ed[lo..hi])?;
        check_clamps(bytes, &lexed.near, &clamps)?;
        for ie in &ins_ed[lo..hi] {
            for cut in [ie.token.lo, ie.token.hi] {
                let k = lexed.near.partition_point(|e| e.1 <= cut);
                if let Some(&(e_lo, e_hi, Lex::Token)) = lexed.near.get(k)
                    && e_lo < cut
                    && kiln_split(bytes, e_lo, cut, trigraphs)
                {
                    let prev = lexed.prev[k];
                    splits.push(Split { trigraphs, cut, punct: (e_lo, e_hi), prev });
                }
            }
        }
    }
    splits.sort_unstable();
    splits.dedup();
    Ok(splits)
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
/// offset inside one) or across either end of the bound token (a
/// multi-character punctuator, an identifier or a UCN cut: fix round 5,
/// SF-1), refuses the set; a cut right after a leading `>` of a
/// punctuator is one of Kiln's own splits ([`kiln_split`]) and is not.
fn check_gaps(
    bytes: &[u8],
    trigraphs: bool,
    near: &[(u64, u64, Lex)],
    lo: usize,
    ins: &[InsertEdit],
) -> Result<(), ApplyError> {
    for (idx, ie) in ins.iter().enumerate() {
        let (g_lo, g_hi) = gap(ie);
        let (h_lo, h_hi) = (g_lo.min(ie.token.lo), g_hi.max(ie.token.hi));
        let first = near.partition_point(|e| e.1 <= h_lo);
        for &(e_lo, e_hi, kind) in near[first..].iter().take_while(|e| e.0 <= h_hi) {
            // An empty gap is never in an element: one around it is across.
            let in_gap = e_lo < g_hi && e_hi > g_lo && g_lo < g_hi;
            let across = |x: u64| {
                e_lo < x
                    && x < e_hi
                    && !(kind == Lex::Token && kiln_split(bytes, e_lo, x, trigraphs))
            };
            if across(g_lo) || across(g_hi) || across(ie.token.lo) || across(ie.token.hi) {
                return Err(ApplyError::Invalid(format!(
                    "sections.insertions.edits[{}]: the insertion offset or an end of its bound \
                     token lies inside a comment, a literal or a token (spec/edits.md §4.2)",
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

/// What [`scan`] finds: every directive, the elements that meet the kept
/// intervals, and for each of those the token or literal before it (`None`
/// at the start; a comment is not one, nor is a directive's text).
#[derive(Debug, Default)]
struct Lexed {
    directives: Vec<(u64, u64)>,
    near: Vec<(u64, u64, Lex)>,
    prev: Vec<Option<(u64, u64)>>,
}

/// The elements of a scan worth keeping: those that meet one of `keep`'s
/// closed intervals (sorted, disjoint). Elements come in ascending order.
struct Near<'k> {
    keep: &'k [(u64, u64)],
    k: usize,
    out: Vec<(u64, u64, Lex)>,
    prev: Vec<Option<(u64, u64)>>,
    /// The last token or literal emitted.
    last: Option<(u64, u64)>,
}

impl Near<'_> {
    fn emit(&mut self, kind: Lex, lo: usize, hi: usize) {
        let (lo, hi) = (lo as u64, hi as u64);
        while self.keep.get(self.k).is_some_and(|u| u.1 < lo) {
            self.k += 1;
        }
        if self.keep.get(self.k).is_some_and(|u| u.0 < hi) {
            self.out.push((lo, hi, kind));
            self.prev.push(self.last);
        }
        if kind != Lex::Comment {
            self.last = Some((lo, hi));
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

/// The logical character at `i`: [`logical`], with a trigraph (`??=` for
/// `#`, `??/` for `\`, and the other seven) read as its character when
/// `trigraphs` is on.
fn pchar(bytes: &[u8], i: usize, trigraphs: bool) -> Option<(u8, usize)> {
    let i = skip_splices(bytes, i, trigraphs);
    if trigraphs && bytes[i..].starts_with(b"??") {
        let c = match bytes.get(i + 2) {
            Some(b'=') => b'#',
            Some(b'/') => b'\\',
            Some(b'\'') => b'^',
            Some(b'(') => b'[',
            Some(b')') => b']',
            Some(b'!') => b'|',
            Some(b'<') => b'{',
            Some(b'>') => b'}',
            Some(b'-') => b'~',
            _ => b'?',
        };
        if c != b'?' {
            return Some((c, i + 3));
        }
    }
    bytes.get(i).map(|&b| (b, i + 1))
}

/// The end of the universal character name at `i` (`\u` and 4 hex
/// digits, `\U` and 8, `\u{…}` or `\N{…}`), read through splices,
/// or `None`.
fn ucn_end(bytes: &[u8], i: usize, trigraphs: bool) -> Option<usize> {
    let (b'\\', j) = pchar(bytes, i, trigraphs)? else { return None };
    let (k, mut j) = pchar(bytes, j, trigraphs)?;
    let digits = match k {
        b'u' => 4,
        b'U' => 8,
        b'N' => 0,
        _ => return None,
    };
    if k != b'U'
        && let Some((b'{', after)) = pchar(bytes, j, trigraphs)
    {
        j = after;
        while let Some((c, next)) = pchar(bytes, j, trigraphs) {
            j = next;
            match c {
                b'}' => return Some(j),
                b'\n' | b'\r' => return None,
                _ => {}
            }
        }
        return None;
    }
    if digits == 0 {
        return None;
    }
    for _ in 0..digits {
        let (c, next) = pchar(bytes, j, trigraphs)?;
        if !c.is_ascii_hexdigit() {
            return None;
        }
        j = next;
    }
    Some(j)
}

/// The identifier starting at `i` (an [`ident_start`] byte or a UCN), read
/// through splices: its end, and its first 8 logical bytes (a UCN is a 0)
/// with its logical length.
fn identifier(bytes: &[u8], i: usize, trigraphs: bool) -> (usize, [u8; 8], usize) {
    let (mut word, mut len, mut end) = ([0u8; 8], 0usize, i);
    loop {
        let (c, next) = match logical(bytes, end, trigraphs) {
            Some((c, next)) if ident_char(c) => (c, next),
            _ => match ucn_end(bytes, end, trigraphs) {
                Some(next) => (0, next),
                None => break,
            },
        };
        if len < word.len() {
            word[len] = c;
        }
        len += 1;
        end = next;
    }
    (end, word, len)
}

/// The punctuators of [lex.operators] longer than one character, digraphs
/// included (`%:%:` is `##`).
const PUNCTUATORS: &[&[u8]] = &[
    b"%:%:", b"...", b"<=>", b"->*", b"<<=", b">>=", b"::", b".*", b"->", b"++", b"--", b"<<",
    b">>", b"<=", b">=", b"==", b"!=", b"&&", b"||", b"+=", b"-=", b"*=", b"/=", b"%=", b"^=",
    b"&=", b"|=", b"##", b"<:", b":>", b"<%", b"%>", b"%:",
];

/// The end of the punctuator (or other single character) at `i`, read
/// maximally through splices and, with `trigraphs`, trigraphs ([lex.pptoken]
/// /3, with its `<::` rule: `<` alone when `<::` is followed by neither `:`
/// nor `>`).
fn punctuator_end(bytes: &[u8], i: usize, trigraphs: bool) -> usize {
    let mut chars = [(0u8, 0usize); 4];
    let (mut n, mut j) = (0, i);
    while n < chars.len()
        && let Some(c) = pchar(bytes, j, trigraphs)
    {
        chars[n] = c;
        j = c.1;
        n += 1;
    }
    if n == 0 {
        return i + 1;
    }
    let mut best = 1;
    for p in PUNCTUATORS {
        if p.len() > best
            && p.len() <= n
            && chars[..p.len()].iter().map(|c| c.0).eq(p.iter().copied())
        {
            best = p.len();
        }
    }
    let lt_colons = n >= 3 && chars[0].0 == b'<' && chars[1].0 == b':' && chars[2].0 == b':';
    if best == 2 && lt_colons && !(n == 4 && matches!(chars[3].0, b':' | b'>')) {
        best = 1;
    }
    chars[best - 1].1
}

/// Whether `x`, inside the punctuator that starts at `lo`, is right after
/// one of its leading `>`s (or in a splice there): where Kiln splits a
/// `>>`, `>=` or `>>=` that closes a template into two tokens ([temp.names]
/// /4; Kiln's `a_split_greater_greater_is_two_tokens`). Apply does not
/// parse, so a cut there is taken for such a split.
fn kiln_split(bytes: &[u8], lo: u64, x: u64, trigraphs: bool) -> bool {
    let (x, mut i) = (x as usize, lo as usize);
    while let Some((b'>', next)) = pchar(bytes, i, trigraphs) {
        if next > x {
            return false;
        }
        if x <= skip_splices(bytes, next, trigraphs) {
            return true;
        }
        i = next;
    }
    false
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
/// closing quote, or the line ending that ends it unclosed. An escape
/// (`\`, or `??/` with `trigraphs`) takes the next character.
fn quoted_end(bytes: &[u8], i: usize, trigraphs: bool) -> usize {
    let q = bytes[i];
    let mut j = i + 1;
    loop {
        let at = skip_splices(bytes, j, trigraphs);
        let Some((c, next)) = pchar(bytes, at, trigraphs) else {
            return at;
        };
        j = match c {
            b'\\' => match pchar(bytes, next, trigraphs) {
                Some((escaped, after)) if !matches!(escaped, b'\n' | b'\r') => after,
                _ => next,
            },
            b'\n' | b'\r' => return at,
            _ if c == q => return next,
            _ => next,
        };
    }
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

/// The end of the directive starting at `i`: its line ending, `\n` or
/// `\r\n` (one line ending, as `\n` is: fix round 6, SF-2), read through
/// splices, comments and quotes. A lone `\r` is taken not to end it,
/// which only widens it.
fn directive_end(bytes: &[u8], mut i: usize, trigraphs: bool) -> usize {
    while i < bytes.len() {
        let sl = splice_len(bytes, i, trigraphs);
        if sl > 0 {
            i += sl;
            continue;
        }
        match bytes[i] {
            b'\n' => break,
            b'\r' if bytes.get(i + 1) == Some(&b'\n') => break,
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
    let mut near = Near { keep, k: 0, out: Vec::new(), prev: Vec::new(), last: None };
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
        if ident_start(b) || ucn_end(bytes, i, trigraphs).is_some() {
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
        let end = punctuator_end(bytes, i, trigraphs);
        near.emit(Lex::Token, i, end);
        i = end;
    }
    Lexed { directives, near: near.out, prev: near.prev }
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
