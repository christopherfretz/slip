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

/// Metadata of a non-literal piece carried through [`Expansion`] and [`settle`]
/// when flattening an edit set with insertions (`spec/edits.md` §8, M4; WP-464).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PieceTag {
    Spelled { key: KeyId },
    Identifier { key: Option<KeyId> },
    Dependent { was: Vec<u8> },
}

/// One tagged non-literal piece landing `[lo, hi)` in an [`Expansion`]'s bytes.
pub(crate) type TaggedPiece = (u64, u64, PieceTag);

/// One settled root span emitted by [`Work::post_image_settled`] for flat-edit
/// construction.
#[derive(Clone, Debug)]
pub(crate) struct SettledSpan {
    pub span: OverlaySpan,
    /// Layout node indices (`< lay.edits()` replace, `>= lay.edits()` insert)
    /// absorbed into this span, in layout order.
    pub nodes: Vec<usize>,
    /// True iff any insertion mark contributed to this span.
    pub has_insertions: bool,
}

/// Internal return tuple of [`Work::post_image_inner`].
type PostImageInner = (Expansion, Vec<SettledSpan>, BTreeMap<usize, bool>);

/// Settled post-image of one file with preserved piece tags and span origins,
/// produced by [`Work::post_image_settled`] through the exact [`settle`] path.
#[derive(Clone, Debug)]
pub(crate) struct SettledFile {
    pub bytes: Vec<u8>,
    pub tags: Vec<TaggedPiece>,
    pub spans: Vec<SettledSpan>,
    /// For each insertion node settled in this file, whether `settle` wrote it inline.
    pub inline_inserts: BTreeMap<usize, bool>,
}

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
    /// Non-literal piece landings tracked only when `Work::track_pieces` is on.
    pub tags: Vec<TaggedPiece>,
    marks: Vec<(usize, Mark)>,
    /// Whether [`Self::push_bytes`] or [`Self::append`] wrote a line break
    /// (`\n` or `\r`). Kept as they write, so an expansion is never scanned
    /// again where it is appended: a chain of copies is linear (§7.1 "Line
    /// breaks in directives"; WP-369 review round 1, F5).
    line_break: bool,
}

/// A line-structure mark at an offset of an expansion's bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    /// A run of insertions starts.
    Open,
    /// An insertion of the run starts (its indentation follows): its node,
    /// whose order is the claims' `(file, at, side, rank)` order, its file,
    /// its source gap ([`source_gap`]), where its bound token is
    /// ([`Anchor`]), the line ending of its bound token's line, the length
    /// of the indentation written before its text, and whether it can be
    /// written on its bound token's line ([`joins`]).
    Item {
        node: usize,
        file: u64,
        gap: u64,
        anchor: Anchor,
        eol: &'static [u8],
        indent: usize,
        join: bool,
    },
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
        self.line_break |= slice.iter().any(|&b| b == b'\n' || b == b'\r');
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
        self.tags.extend(
            other.tags.iter().map(|(lo, hi, t)| (lo + shift as u64, hi + shift as u64, t.clone())),
        );
        self.marks.extend(other.marks.iter().map(|&(at, m)| (at + shift, m)));
        self.bytes.extend_from_slice(&other.bytes);
        self.line_break |= other.line_break;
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
        let tg_lo = self.tags.partition_point(|l| l.0 < s as u64);
        let tg_hi = self.tags.partition_point(|l| l.0 < e as u64);
        let mut bytes = Vec::with_capacity(e - s);
        let mut marks = Vec::with_capacity(b_close + 1 - a);
        let mut spells = Vec::with_capacity(sp_hi - sp_lo);
        let mut tags = Vec::with_capacity(tg_hi - tg_lo);
        marks.push((s, Mark::Open));
        for it in &items {
            let (lo, hi) = it.bytes;
            let at = s + bytes.len();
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
            let t0 = self.tags.partition_point(|l| l.0 < lo as u64);
            let t1 = self.tags.partition_point(|l| l.0 < hi as u64);
            tags.extend(
                self.tags[t0..t1].iter().map(|(x, y, t)| (shift(*x), shift(*y), t.clone())),
            );
            bytes.extend_from_slice(&self.bytes[lo..hi]);
        }
        marks.push((s + bytes.len(), Mark::Close));
        bytes.extend_from_slice(&self.bytes[gap_lo..gap_hi]);
        debug_assert_eq!(s + bytes.len(), e, "a run is its insertions");
        debug_assert_eq!(spells.len(), sp_hi - sp_lo, "every landing of the runs is in one");
        debug_assert_eq!(tags.len(), tg_hi - tg_lo, "every piece tag of the runs is in one");
        self.bytes[s..e].copy_from_slice(&bytes);
        self.marks.splice(a..=b_close, marks);
        self.spells.splice(sp_lo..sp_hi, spells);
        self.tags.splice(tg_lo..tg_hi, tags);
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

    /// Copies `raw[from..to]` and the landings and piece tags that start in it.
    fn copy_raw(
        &mut self,
        raw: &Expansion,
        next_spell: &mut usize,
        next_tag: &mut usize,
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
        while let Some((lo, hi, tag)) = raw.tags.get(*next_tag) {
            let (lo, hi) = (*lo, *hi);
            if lo >= to as u64 && to < raw.bytes.len() {
                break;
            }
            if hi > to as u64 {
                return Err(ApplyError::Invalid(format!(
                    "{}: piece text crosses the start or end of an insertion",
                    String::from_utf8_lossy(path)
                )));
            }
            let at = |x: u64| u64::try_from(x as i64 + shift).unwrap_or(u64::MAX);
            self.tags.push((at(lo), at(hi), tag.clone()));
            *next_tag += 1;
        }
        Ok(())
    }
}

/// What [`settle`] gives: the settled text, the regions it rewrote, `#line`
/// directive count, and inline flags per insertion node.
type Settled = (Expansion, Vec<Region>, u64, BTreeMap<usize, bool>);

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
    /// For a run written on the line it is on, with no line ending
    /// (`spec/landed/edits/WP-390.md` §2: every insertion of it joins),
    /// where its first text starts in the settled text.
    inline: Option<usize>,
}

/// Whether `b` is white space that separates tokens: no space is written
/// between it and an inline run.
fn separates(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// The line breaks of `bytes[lo..hi]` as clang counts lines: `\n`, and a
/// `\r` not followed by `\n` in `bytes`.
fn line_breaks(bytes: &[u8], lo: usize, hi: usize) -> u64 {
    (lo..hi)
        .filter(|&i| bytes[i] == b'\n' || (bytes[i] == b'\r' && bytes.get(i + 1) != Some(&b'\n')))
        .count() as u64
}

/// Where the run opened at mark `open` closes, when every insertion of it
/// joins ([`joins`]); `None` when one does not.
fn run_joins(marks: &[(usize, Mark)], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for &(at, m) in &marks[open..] {
        match m {
            Mark::Open => depth += 1,
            Mark::Close => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            Mark::Item { join, .. } if depth == 1 => {
                if !join {
                    return None;
                }
            }
            Mark::Item { .. } | Mark::End => {}
        }
    }
    unreachable!("every run that opens is closed")
}

/// Whether the run opened at mark `open` is written inline: every
/// insertion of it joins, and the directive rule of `spec/edits.md` §7.1
/// (the same [`starts_directive`] reading) does not forbid its line:
///
/// - it is not at a line start before text that begins a directive (`#`,
///   `%:`, `??=`, or a module or import line), which its text would push
///   off the line start;
/// - it is not on a directive's line (through splices), where its text
///   would be read into the directive.
///
/// No insertion a migration writes is on either line (its bound tokens are
/// code tokens); a hand-written set's may be. `out` is what is written
/// before the run.
fn inline_run(raw: &Expansion, open: usize, out: &[u8], readings: &[Reading]) -> bool {
    let Some(close) = run_joins(&raw.marks, open) else {
        return false;
    };
    let first = if out.starts_with(BOM) { BOM.len() } else { 0 };
    let line_start = |end: usize| {
        out[..end]
            .iter()
            .rposition(|&b| b == b'\n' || b == b'\r')
            .map_or(first, |i| (i + 1).max(first))
    };
    let physical = line_start(out.len());
    let at_line_start = out[physical..].iter().all(|&b| matches!(b, b' ' | b'\t'));
    if at_line_start && starts_directive(&raw.bytes, close, readings) {
        return false;
    }
    // The logical line the run is on: back over the splices that end the
    // lines before it.
    let mut logical = physical;
    while logical > first && splice_open(&out[..logical]) {
        let mut brk = logical - 1;
        if brk > 0 && out[brk] == b'\n' && out[brk - 1] == b'\r' {
            brk -= 1;
        }
        logical = line_start(brk);
    }
    !starts_directive(out, logical, readings)
}

/// Writes the line structure of every run of insertions in `raw`, the whole
/// post-image (`spec/edits.md` §7.1, "Insertions"; line-neutral since
/// `spec/landed/edits/WP-390.md`). A run every insertion of which joins
/// ([`joins`]: it is written right at its bound token, which Kiln recorded,
/// and its text holds no line break) is written **inline**, on the line
/// it is on:
///
/// - its insertions' texts, without indentation, one space between two;
/// - a space before it when the byte before is not white space, and one
///   after it when the byte after is not; no line ending, and no white
///   space moved.
///
/// Every other run is written on lines of its own, as before WP-390, and a
/// top-level one is then followed by a `#line` directive that gives the
/// text after it its line in the text without runs (the fallback;
/// counted):
///
/// - The `[ \t]*` that ends the line before it (and holds no spelled text)
///   moves after the run. If code is left on that line, a line break
///   follows it; then line breaks close any open line splice.
/// - Each insertion is its indentation and text, then its line ending,
///   then line breaks closing any splice its text leaves open. The line
///   ending of the last one is left out when the run follows code and,
///   after `[ \t]*`, the next byte is a line ending (it ends the line) or
///   the insertion that holds the run ends, unless its text leaves a
///   splice open, or the run is a top-level one (its `#line` follows).
/// - When the run is written on a line that was not a line start, and text
///   follows it on that new line, that text must not begin a directive
///   ([`starts_directive`]): it would be read as one. The set is refused.
///
/// Runs with only `[ \t]` between them were made one run when they met
/// ([`Expansion::merge_runs`]). Landings move with their bytes; none lies
/// in moved white space or in skipped indentation.
///
/// Returns the settled text, the [`Region`]s it rewrote (outside them, each
/// byte of `raw` is written as it was, shifted) and the number of `#line`
/// directives it wrote.
#[allow(clippy::too_many_lines, reason = "one pass over the post-image, one arm per mark")]
fn settle(raw: &Expansion, limit: u64, path: &[u8]) -> Result<Settled, ApplyError> {
    let readings = Reading::of(&raw.bytes);
    let mut out = Expansion {
        bytes: Vec::with_capacity(raw.bytes.len() + 2 * raw.marks.len()),
        spells: Vec::with_capacity(raw.spells.len()),
        tags: Vec::with_capacity(raw.tags.len()),
        ..Expansion::default()
    };
    let mut runs: Vec<Run> = Vec::new();
    let mut regions: Vec<Region> = Vec::new();
    let mut inline_inserts: BTreeMap<usize, bool> = BTreeMap::new();
    let mut next_spell = 0;
    let mut next_tag = 0;
    let mut cur = 0;
    let mut k = 0;
    // The line breaks of the text without runs before `cur`.
    let mut lines = 0u64;
    let mut directives = 0u64;
    while let Some(&(at, mark)) = raw.marks.get(k) {
        if runs.is_empty() {
            lines += line_breaks(&raw.bytes, cur, at);
        }
        out.copy_raw(raw, &mut next_spell, &mut next_tag, (cur, at), limit, path)?;
        cur = at;
        k += 1;
        match mark {
            Mark::Open if inline_run(raw, k - 1, &out.bytes, readings) => {
                let len = out.bytes.len();
                Region::open(&mut regions, runs.is_empty(), (k - 1, at), (len, len));
                if out.bytes.last().is_some_and(|&b| !separates(b)) && out.bytes != BOM {
                    out.push_bytes(b" ", limit, path)?;
                }
                runs.push(Run {
                    after_code: false,
                    was_bol: false,
                    pending_ws: Vec::new(),
                    item_eol: None,
                    eol: None,
                    inline: Some(out.bytes.len()),
                });
            }
            Mark::Open => {
                let Some(&(_, Mark::Item { eol: first_eol, .. })) = raw.marks.get(k) else {
                    unreachable!("a run starts with an insertion")
                };
                // A BOM at the start of the file is no code (fix round 10,
                // OR-j1).
                let first = if out.bytes.starts_with(BOM) { BOM.len() } else { 0 };
                let line_start =
                    out.bytes.iter().rposition(|&b| b == b'\n').map_or(first, |i| i + 1);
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
                runs.push(Run {
                    after_code,
                    was_bol,
                    pending_ws,
                    item_eol: None,
                    eol: None,
                    inline: None,
                });
            }
            Mark::Item { node, eol, indent, .. } => {
                let run = runs.last_mut().expect("an insertion is inside a run");
                inline_inserts.insert(node, run.inline.is_some());
                if let Some(start) = run.inline {
                    if out.bytes.len() > start {
                        out.push_bytes(b" ", limit, path)?;
                    }
                    // The indentation is not written: no landing is in it.
                    cur = at + indent;
                } else if let Some(prev) = run.eol.take() {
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
                if run.inline.is_some() {
                    // At the end of the insertion that holds the run, what
                    // follows that insertion is its own run's to separate.
                    let holder_ends =
                        raw.marks.get(k).is_some_and(|&(a, m)| a == at && m == Mark::End);
                    if !holder_ends && raw.bytes.get(at).is_some_and(|&b| !separates(b)) {
                        out.push_bytes(b" ", limit, path)?;
                    }
                    Region::close(&mut regions, runs.is_empty(), at, out.bytes.len());
                    continue;
                }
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
                let natural = !(run.after_code && ends_line && !splice_open(&out.bytes));
                // A top-level run is followed by its `#line`, on a line of its
                // own. When the run ends its line, the line ending after it
                // ends the directive too, which numbers the line after.
                let top = runs.is_empty();
                if top && !natural {
                    out.push_bytes(eol, limit, path)?;
                    out.push_bytes(format!("#line {}", lines + 2).as_bytes(), limit, path)?;
                    directives += 1;
                    out.push_bytes(&run.pending_ws, limit, path)?;
                    Region::close(&mut regions, runs.is_empty(), at, out.bytes.len());
                    continue;
                }
                let write_eol = top || natural;
                if write_eol {
                    out.push_bytes(eol, limit, path)?;
                }
                out.close_splices(eol, limit, path)?;
                if write_eol
                    && !run.was_bol
                    && !ends_line
                    && p < next_at
                    && starts_directive(&raw.bytes, p, readings)
                {
                    return Err(ApplyError::Invalid(format!(
                        "{}: an insertion would start a line with text that then begins a \
                         directive (`#`, `%:`, `??=`, or a module or import line), which it did \
                         not before (spec/edits.md §7.1)",
                        String::from_utf8_lossy(path)
                    )));
                }
                if top {
                    // The text after the run is on line `lines + 1` of the
                    // text without runs.
                    out.push_bytes(format!("#line {}", lines + 1).as_bytes(), limit, path)?;
                    out.push_bytes(eol, limit, path)?;
                    directives += 1;
                }
                out.push_bytes(&run.pending_ws, limit, path)?;
                Region::close(&mut regions, runs.is_empty(), at, out.bytes.len());
            }
        }
    }
    debug_assert!(runs.is_empty(), "every run of insertions is closed");
    out.copy_raw(raw, &mut next_spell, &mut next_tag, (cur, raw.bytes.len()), limit, path)?;
    debug_assert_eq!(next_spell, raw.spells.len(), "every landing is moved");
    debug_assert_eq!(next_tag, raw.tags.len(), "every piece tag is moved");
    Ok((out, regions, directives, inline_inserts))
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
#[derive(Clone, Debug)]
struct RootItem {
    pre: (u64, u64),
    raw: (usize, usize),
    marks: (usize, usize),
    nodes: Vec<usize>,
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
    nodes: &[usize],
) {
    let mut it = RootItem {
        pre,
        raw: (raw, out.bytes.len()),
        marks: (marks, out.marks.len()),
        nodes: nodes.to_vec(),
    };
    if let Some(s) = meet {
        let mut prefix_nodes: Vec<Vec<usize>> = Vec::new();
        while let Some(prev) = items.last()
            && prev.raw.1 >= s
        {
            let prev = items.pop().expect("items is non-empty");
            it.pre.0 = prev.pre.0;
            it.raw.0 = prev.raw.0;
            it.marks.0 = prev.marks.0;
            prefix_nodes.push(prev.nodes);
        }
        if !prefix_nodes.is_empty() {
            let mut merged = Vec::new();
            for ns in prefix_nodes.into_iter().rev() {
                merged.extend(ns);
            }
            merged.extend(it.nodes);
            it.nodes = merged;
        }
    }
    items.push(it);
}

/// The `OVLY` v2 spans of a post-image (`spec/edits.md` §7.1, WP-188), along
/// with the layout nodes absorbed into each span for flat-edit settling.
fn root_spans_settled(items: &[RootItem], regions: &[Region]) -> Vec<SettledSpan> {
    struct Group {
        pre: (u64, u64),
        raw: (usize, usize),
        lo: usize,
        reach: Option<usize>,
        regions: Option<(usize, usize)>,
        nodes: Vec<usize>,
        has_insertions: bool,
    }
    let mut groups: Vec<Group> = Vec::with_capacity(items.len());
    let mut rp = 0;
    for it in items {
        let mut g = Group {
            pre: it.pre,
            raw: it.raw,
            lo: it.raw.0,
            reach: None,
            regions: None,
            nodes: it.nodes.clone(),
            has_insertions: it.marks.0 < it.marks.1,
        };
        while let Some(r) = regions.get(rp)
            && r.opens.0 < it.marks.1
        {
            debug_assert!(r.opens.0 >= it.marks.0, "every region is an item's");
            g.lo = g.lo.min(r.raw.0);
            g.regions = Some((g.regions.map_or(rp, |x| x.0), rp));
            g.reach = Some(r.opens.1);
            g.has_insertions = true;
            rp += 1;
        }
        while let Some(prev) = groups.last() {
            let joined = prev.reach.is_some_and(|k| k >= it.marks.0) || g.lo < prev.raw.1;
            if !joined {
                break;
            }
            let mut prev = groups.pop().expect("a group is there");
            prev.nodes.extend(g.nodes);
            g = Group {
                pre: (prev.pre.0, g.pre.1),
                raw: (prev.raw.0, g.raw.1),
                lo: prev.lo.min(g.lo),
                reach: g.reach.or(prev.reach),
                regions: match (prev.regions, g.regions) {
                    (Some((a, _)), Some((_, b))) => Some((a, b)),
                    (a, b) => a.or(b),
                },
                nodes: prev.nodes,
                has_insertions: prev.has_insertions || g.has_insertions,
            };
        }
        groups.push(g);
    }
    debug_assert_eq!(rp, regions.len(), "every region is an item's");
    let mut spans = Vec::with_capacity(groups.len());
    // The settled offset of a raw byte outside the regions, less its own.
    let mut shift = 0i64;
    for g in groups {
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
        push_settled_span(
            &mut spans,
            SettledSpan { span, nodes: g.nodes, has_insertions: g.has_insertions },
        );
    }
    spans
}

fn push_settled_span(spans: &mut Vec<SettledSpan>, s: SettledSpan) {
    if s.span.pre_lo == s.span.pre_hi && s.span.post_lo == s.span.post_hi {
        return;
    }
    if let Some(prev) = spans.last_mut() {
        let pre_ok = prev.span.pre_hi <= s.span.pre_lo
            && (prev.span.pre_lo, prev.span.pre_hi) < (s.span.pre_lo, s.span.pre_hi);
        let post_ok = prev.span.post_hi <= s.span.post_lo
            && (prev.span.post_lo, prev.span.post_hi) < (s.span.post_lo, s.span.post_hi);
        if !pre_ok || !post_ok {
            prev.span.pre_lo = prev.span.pre_lo.min(s.span.pre_lo);
            prev.span.pre_hi = prev.span.pre_hi.max(s.span.pre_hi);
            prev.span.post_lo = prev.span.post_lo.min(s.span.post_lo);
            prev.span.post_hi = prev.span.post_hi.max(s.span.post_hi);
            prev.nodes.extend(s.nodes);
            prev.has_insertions |= s.has_insertions;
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

/// A run of a [`Level`]: its offset in the text and its range of `afters`.
type LevelRun = (usize, (usize, usize));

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
/// under both trigraph readings and both splice readings
/// ([`Reading::ALL`], [`scan`]: `\n\r` after a backslash is one splice for
/// clang, and two line endings for Kiln and GCC; fix round 9, WA-i1), and
/// each run's offset `p` in it is looked at. The set is refused, as
/// `Invalid`, when any reading finds that:
///
/// - a directive holds `p` after its first byte: `lo < p < hi`, the
///   directive's continuation lines included;
/// - a comment, a literal or a token holds `p` strictly inside. A run
///   right after one of the leading `>`s of a `>>`, `>=` or `>>=` of the
///   post-image is refused with its own cause, whatever the source said
///   there (fix round 8, rule (A)): Kiln splits such a punctuator only
///   when its `>` closes a template argument list, which depends on a
///   parse of the post-image that apply does not make, and which any edit
///   or insertion of the set, on any line of any file, can change;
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
fn check_contexts(raw: &Expansion, path: &[u8]) -> Result<(), ApplyError> {
    let mut levels = vec![Level::at(0)];
    for &(at, mark) in &raw.marks {
        match mark {
            Mark::Open => {
                let l = levels.last_mut().expect("a level is open");
                l.take(at);
                let n = l.afters.len();
                l.runs.push((l.len, (n, n)));
            }
            Mark::Item { anchor, .. } => {
                let l = levels.last_mut().expect("a level is open");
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
                check_level(raw, &l, false, path)?;
            }
            Mark::Close => levels.last_mut().expect("a level is open").cur = at,
        }
    }
    let mut top = levels.pop().expect("the post-image is a level");
    debug_assert!(levels.is_empty(), "every insertion ends");
    top.take(raw.bytes.len());
    check_level(raw, &top, true, path)
}

/// [`check_contexts`] for one level; `top`: the post-image, a whole buffer
/// ([`scan`]), and not an insertion's text.
fn check_level(raw: &Expansion, l: &Level, top: bool, path: &[u8]) -> Result<(), ApplyError> {
    if l.runs.is_empty() {
        return Ok(());
    }
    let mut text = Vec::with_capacity(l.len);
    for &(lo, hi) in &l.segs {
        text.extend_from_slice(&raw.bytes[lo..hi]);
    }
    let mut keep = Vec::with_capacity(l.runs.len() + l.afters.len());
    for &(p, _) in &l.runs {
        keep.push((p.saturating_sub(1) as u64, p as u64));
    }
    keep.extend(l.afters.iter().flatten().map(|&(lo, hi)| (lo as u64, hi as u64)));
    let keep = merged(keep);
    let refuse = |what: &str| {
        Err(ApplyError::Invalid(format!(
            "{}: a run of insertions would land {what} of the post-image, which its line \
             breaks would end or where its text would not be code (spec/edits.md §7.1)",
            String::from_utf8_lossy(path)
        )))
    };
    for &rd in Reading::of(&text) {
        let lexed = scan(&text, rd, &keep, top);
        for &(p, (a0, a1)) in &l.runs {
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
            if blind_meets(&lexed.blind, p, p) {
                return refuse("where apply follows too many readings at once");
            }
            let Some(before) = p.checked_sub(1) else { continue };
            // The directives and elements that hold `p` or end at it.
            if lexed
                .directives
                .meeting(before, p)
                .any(|(d_lo, d_hi, _)| d_lo < p && (p < d_hi || token_in(d_lo, d_hi)))
            {
                return refuse("inside a preprocessing directive");
            }
            for (lo, hi, kind) in lexed.near.meeting(before, p).filter(|e| e.0 < p) {
                if p < hi && kind == Lex::Token && kiln_split(&text, lo, p, rd) {
                    return Err(ApplyError::Invalid(format!(
                        "{}: a run of insertions would land inside a `>>`, `>=` or `>>=` of the \
                         post-image, right after one of its `>`s, where a Kiln split is never \
                         honoured: whether that `>` closes a template argument list depends on \
                         a parse apply does not make (spec/edits.md §7.1, Context)",
                        String::from_utf8_lossy(path)
                    )));
                }
                if p < hi || (kind != Lex::Token && token_in(lo, hi)) {
                    return refuse("inside a comment, a literal or a token");
                }
            }
        }
    }
    Ok(())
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
    /// For each file an edit writing a line break into was scanned for
    /// ([`Work::check_line_breaks`]): its scans, one per reading.
    line_scans: BTreeMap<usize, Vec<Lexed>>,
    /// What the post-images did to line numbers (`spec/landed/edits/WP-390.md`
    /// §3, §4).
    pub line_counts: LineCounts,
    /// When true, [`Self::expand`] records non-literal piece tags so
    /// [`Self::post_image_settled`] can preserve `Spelled`, `Identifier`, and
    /// `Dependent` pieces through [`settle`].
    track_pieces: bool,
}

/// What apply did to line numbers over one build (`spec/landed/edits/WP-390.md`
/// §3, §4): the `#line` directives it wrote after runs of insertions no line
/// could take, and the uses of replace edits whose text holds another number of
/// line breaks than the bytes they replace (each shifts the lines after it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LineCounts {
    pub directives: u64,
    pub shifted_edits: u64,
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
            line_scans: BTreeMap::new(),
            line_counts: LineCounts::default(),
            track_pieces: false,
        }
    }

    /// The post-image bytes of file `f`, its spelled landings (when
    /// insertions are present; empty otherwise, as [`slip_model::landings`]
    /// computes them), and its applied edit spans (`OVLY` v2; `spec/edits.md`
    /// §7.1, WP-188).
    pub fn post_image(&mut self, f: usize, files: &dyn Files) -> Result<PostImage, ApplyError> {
        let (post, settled_spans, _) = self.post_image_inner(f, files, false)?;
        let spans = settled_spans.into_iter().map(|s| s.span).collect();
        Ok((post.bytes, post.spells, spans))
    }

    /// Settled post-image of file `f` with preserved non-literal piece tags,
    /// absorbed span nodes, and inline insertion flags, produced by the exact
    /// same [`settle`] pipeline as [`Self::post_image`].
    pub fn post_image_settled(
        &mut self,
        f: usize,
        files: &dyn Files,
    ) -> Result<SettledFile, ApplyError> {
        let (post, spans, inline_inserts) = self.post_image_inner(f, files, true)?;
        Ok(SettledFile { bytes: post.bytes, tags: post.tags, spans, inline_inserts })
    }

    fn post_image_inner(
        &mut self,
        f: usize,
        files: &dyn Files,
        track_pieces: bool,
    ) -> Result<PostImageInner, ApplyError> {
        self.track_pieces = track_pieces;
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
            if e < lay.edits() && x.line_break {
                self.check_line_breaks(e, &bytes, &x.bytes)?;
            }
            if e < lay.edits() {
                let edit = lay.edit(e);
                let range = &bytes[&(edit.file as usize)];
                let (lo, hi) = (edit.lo as usize, edit.hi as usize);
                let was = line_breaks(&range[..hi], lo, hi);
                if line_breaks(&x.bytes, 0, x.bytes.len()) != was {
                    self.line_counts.shifted_edits += 1;
                }
            }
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
        self.text(&mut post, &bytes[&f], (roots, root_ins), (0, size), path, Some(&mut items))?;
        debug_assert!(
            needed.iter().all(|&e| self.expansions[e].is_none()),
            "every expansion was used"
        );
        let mut regions = Vec::new();
        let mut inline_inserts = BTreeMap::new();
        if !post.marks.is_empty() {
            check_contexts(&post, path)?;
            let directives;
            (post, regions, directives, inline_inserts) = settle(&post, self.post_max, path)?;
            self.line_counts.directives += directives;
        }
        let settled_spans = root_spans_settled(&items, &regions);
        debug_assert!(
            {
                let ovly: Vec<OverlaySpan> = settled_spans.iter().map(|s| s.span).collect();
                spans_match_bytes(&bytes[&f], &post.bytes, &ovly)
            },
            "compose emitted OVLY v2 spans that do not match pre/post bytes"
        );
        Ok((post, settled_spans, inline_inserts))
    }

    /// `spec/edits.md` §7.1 (WP-369): an edit whose expansion `x` holds a
    /// line break (whatever piece writes it: spelled, literal, identifier,
    /// dependent or copy) and that ends inside a preprocessing directive of
    /// its file, under any reading ([`scan`]), must leave the rest of that
    /// directive in it: the file's bytes before the edit, `x`, then the
    /// directive's bytes after the edit, read by the same [`scan`], must
    /// hold one directive that runs to their end (from the directive's own
    /// start when the edit starts inside it). A line splice in `x` keeps the
    /// directive going; any other line break would end it there (a
    /// `#define`'s replacement list: a tier-2 edit) and change the
    /// directive structure of the file, which no edit may. An edit that
    /// takes in the directive's line ending writes where the directive
    /// ends itself. Refused too where apply follows too many readings at
    /// once ([`Lexed::blind`]).
    fn check_line_breaks(
        &mut self,
        e: usize,
        bytes: &BTreeMap<usize, Vec<u8>>,
        x: &[u8],
    ) -> Result<(), ApplyError> {
        let edit = self.lay.edit(e);
        let file = edit.file as usize;
        let text = &bytes[&file];
        let readings = Reading::of(text);
        let scans = self
            .line_scans
            .entry(file)
            .or_insert_with(|| readings.iter().map(|&rd| scan(text, rd, &[], true)).collect());
        let (lo, hi) = (edit.lo, edit.hi);
        let refused = |l: &Lexed, rd: Reading| {
            if blind_meets(&l.blind, lo, hi) {
                return true;
            }
            l.directives.meeting(lo, hi).any(|d| {
                // Only an edit that ends inside the directive's line, and
                // does not hold its start and its end both. A zero-width flat
                // edit at `d.1` follows the directive without splitting it.
                let ends_inside =
                    if lo < hi { d.0 < hi && hi <= d.1 } else { d.0 < hi && hi < d.1 };
                if !ends_inside || (lo <= d.0 && hi >= d.1) {
                    return false;
                }
                let mut t = Vec::with_capacity(lo as usize + x.len() + (d.1 - hi) as usize);
                t.extend_from_slice(&text[..lo as usize]);
                t.extend_from_slice(x);
                t.extend_from_slice(&text[hi as usize..d.1 as usize]);
                let end = t.len() as u64;
                let after = scan(&t, rd, &[], true);
                let at = lo + x.len() as u64;
                !after
                    .directives
                    .meeting(end.saturating_sub(1), end)
                    .any(|p| p.1 == end && if lo > d.0 { p.0 == d.0 } else { p.0 < at.max(lo + 1) })
            })
        };
        if scans.iter().zip(readings.iter()).any(|(l, &rd)| refused(l, rd)) {
            return Err(ApplyError::Invalid(format!(
                "{}: edit {e} writes a line break into a preprocessing directive, which would \
                 end it (spec/edits.md §7.1)",
                String::from_utf8_lossy(&self.lay.set.files[file].path)
            )));
        }
        Ok(())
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
                    let hi = out.bytes.len() as u64;
                    if record_spells {
                        out.spells.push((lo, hi, *key));
                    }
                    if self.track_pieces {
                        out.tags.push((lo, hi, PieceTag::Spelled { key: *key }));
                    }
                }
                Piece::Identifier { text, key } => {
                    let lo = out.bytes.len() as u64;
                    out.push_bytes(text, limit, path)?;
                    let hi = out.bytes.len() as u64;
                    if record_spells && let Some(key) = key {
                        out.spells.push((lo, hi, *key));
                    }
                    if self.track_pieces {
                        out.tags.push((lo, hi, PieceTag::Identifier { key: *key }));
                    }
                }
                Piece::Dependent { text, was } => {
                    let lo = out.bytes.len() as u64;
                    out.push_bytes(text, limit, path)?;
                    let hi = out.bytes.len() as u64;
                    if self.track_pieces {
                        out.tags.push((lo, hi, PieceTag::Dependent { was: was.clone() }));
                    }
                }
                Piece::Copy(_) => {
                    let ci = copy;
                    copy += 1;
                    let c = lay.copies[ci];
                    self.text(
                        &mut out,
                        &bytes[&c.file],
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
    /// structure). `items`, for the root text only: what each edit and batch of insertions wrote
    /// ([`RootItem`], for the `OVLY` v2 spans).
    fn text(
        &mut self,
        out: &mut Expansion,
        file: &[u8],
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
        let mut ins_i = 0;
        let clamped = |node: usize| lay.insert_edit(node).at.clamp(lo, hi);
        for &m in carried {
            let edit = lay.edit(m);
            while ins_i < carried_ins.len() && clamped(carried_ins[ins_i]) <= edit.lo {
                let pos = clamped(carried_ins[ins_i]);
                out.push_bytes(&file[at as usize..pos as usize], limit, path)?;
                own.text(at, pos);
                let end = ins_i
                    + carried_ins[ins_i..].iter().take_while(|&&node| clamped(node) == pos).count();
                let (before, meet) = ((out.bytes.len(), out.marks.len()), out.run_at_tail());
                let batch = &carried_ins[ins_i..end];
                self.emit_insertions(out, file, batch, &own, path)?;
                if let Some(items) = items.as_deref_mut() {
                    record_item(items, (pos, pos), before, out, meet, batch);
                }
                at = pos;
                ins_i = end;
            }
            out.push_bytes(&file[at as usize..edit.lo as usize], limit, path)?;
            own.text(at, edit.lo);
            let x = self.expansions[m]
                .as_ref()
                .unwrap_or_else(|| unreachable!("edit {m} is expanded before it is used"));
            let before = (out.bytes.len(), out.marks.len());
            let meet = if x.opens_at_head() { out.run_at_tail() } else { None };
            out.append(x, limit, path)?;
            if let Some(items) = items.as_deref_mut() {
                record_item(items, (edit.lo, edit.hi), before, out, meet, &[m]);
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
            out.push_bytes(&file[at as usize..pos as usize], limit, path)?;
            own.text(at, pos);
            let end = ins_i
                + carried_ins[ins_i..].iter().take_while(|&&node| clamped(node) == pos).count();
            let (before, meet) = ((out.bytes.len(), out.marks.len()), out.run_at_tail());
            let batch = &carried_ins[ins_i..end];
            self.emit_insertions(out, file, batch, &own, path)?;
            if let Some(items) = items.as_deref_mut() {
                record_item(items, (pos, pos), before, out, meet, batch);
            }
            at = pos;
            ins_i = end;
        }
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
            let x = self.expansions[node]
                .as_ref()
                .unwrap_or_else(|| unreachable!("insertion {node} is expanded before it is used"));
            let join = joins(ie, x);
            out.mark(Mark::Item {
                node,
                file: ie.file,
                gap,
                anchor,
                eol,
                indent: indent.len(),
                join,
            });
            out.push_bytes(indent, limit, path)?;
            out.append(x, limit, path)?;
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

/// Whether insertion `ie`, whose text is `x`, can be written on its bound
/// token's line (`spec/landed/edits/WP-390.md` §2):
///
/// - it is written right at that token, whose range the claim carries
///   from Kiln's token record (`at` is the token's start for a `before`
///   insertion and its end for an `after` one): the text is next to code,
///   never at the end of a `//` comment or of a directive line, and never
///   inside a raw string, whatever the line holds; and
/// - its text is plain ([`plain_text`]): tokens that cannot open a
///   comment, a literal, a directive or a line splice, so the rest of the
///   line reads as it did.
///
/// Nothing here reads the file's bytes.
fn joins(ie: &InsertEdit, x: &Expansion) -> bool {
    let at_token = match ie.side {
        Side::Before => ie.at == ie.token.lo,
        Side::After => ie.at == ie.token.hi,
    };
    at_token && x.marks.is_empty() && plain_text(&x.bytes)
}

/// Whether an insertion's own text is plain: only identifier characters,
/// spaces, tabs and the punctuator characters `{}[]()<>;:,.+-*&|^!~=`
/// (no `#`, `%`, `/`, `\`, `?`, quote, line break or other byte, so no
/// comment, literal, directive, digraph or trigraph `#`, or splice can
/// start in it), and its first word is not `import`, `module` or `export`
/// (a module or import line when it lands at a line start).
fn plain_text(text: &[u8]) -> bool {
    let chars = text
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || b"_ \t{}[]()<>;:,.+-*&|^!~=".contains(&b));
    let start = text.iter().position(|&b| b != b' ' && b != b'\t').unwrap_or(text.len());
    let word_end =
        text[start..].iter().position(|&b| !ident_char(b)).map_or(text.len(), |i| start + i);
    chars && !matches!(&text[start..word_end], b"import" | b"module" | b"export")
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
/// readings (apply does not know whether trigraphs are on), both splice
/// readings, and with and without raw strings and digit separators
/// ([`Reading::of`]); any reading's finding counts:
///
/// - no offset lies between the `\r` and the `\n` of a line ending (fix
///   round 12, SF-l1);
/// - WP-174 decision 4: no preprocessing directive lies between the offset
///   and the bound token, nor strictly contains the offset
///   ([`check_directives`]; fix round 9 part b: under every reading, so
///   a directive only clang sees is found too);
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
    // A `\r\n` is one line ending (fix round 12, SF-l1): an offset between
    // its bytes would leave a lone `\r` line before the run.
    for (idx, ie) in ins_ed[lo..hi].iter().enumerate() {
        let at = ie.at as usize;
        if at > 0 && bytes.get(at - 1) == Some(&b'\r') && bytes.get(at) == Some(&b'\n') {
            return Err(ApplyError::Invalid(format!(
                "sections.insertions.edits[{}]: the insertion offset lies between the `\\r` and \
                 the `\\n` of a line ending (spec/edits.md §4.2)",
                lo + idx
            )));
        }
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
    for &rd in Reading::of(bytes) {
        let lexed = scan(bytes, rd, &keep, true);
        check_blind(&lexed.blind, lo, &ins_ed[lo..hi])?;
        check_directives(&lexed.directives, lo, &ins_ed[lo..hi])?;
        check_gaps(bytes, rd, &lexed.near, lo, &ins_ed[lo..hi])?;
        check_clamps(bytes, &lexed.near, &clamps)?;
    }
    Ok(())
}

/// [`Lexed::blind`]: an insertion whose offset, bound token or the bytes
/// between them meet a stretch where [`scan`] followed more than
/// [`LIVE_BOUND`] states refuses the set (fix round 13).
fn check_blind(blind: &[(u64, u64)], lo: usize, ins: &[InsertEdit]) -> Result<(), ApplyError> {
    for (idx, ie) in ins.iter().enumerate() {
        let (g_lo, g_hi) = gap(ie);
        if blind_meets(blind, g_lo.min(ie.token.lo), g_hi.max(ie.token.hi)) {
            return Err(ApplyError::Invalid(format!(
                "sections.insertions.edits[{}]: the insertion lies where apply follows more \
                 than {LIVE_BOUND} readings of the file at once (spec/edits.md §4.2)",
                lo + idx
            )));
        }
    }
    Ok(())
}

///
/// The bound token's own directive is not "between" for an `after`
/// insertion whose offset lies after that directive's end (a line ending
/// between them) when the bound token is the directive's last token:
/// on every path of it, only white space, comments and splices follow the
/// token (the path's last element ends at the token's end; [`scan`] does
/// not lex inside a directive, so [`check_gaps`] does not see its tail).
/// Fix round 11: `#include <a.h> // c⏎` bound to `>`, `at` at the next
/// line's start, had been refused.
fn check_directives(dirs: &Spans<u64>, lo: usize, ins: &[InsertEdit]) -> Result<(), ApplyError> {
    for (idx, ie) in ins.iter().enumerate() {
        let edit_idx = lo + idx;
        let (gap_lo, gap_hi) = gap(ie);
        let own = |d: &(u64, u64, u64)| {
            ie.side == Side::After
                && d.0 <= ie.token.lo
                && ie.token.hi <= d.1
                && d.1 < ie.at
                && d.2 == ie.token.hi
        };
        // Any directive path `(d_lo, d_hi)` with `d_lo < gap_hi && gap_lo <
        // d_hi` other than the bound token's own.
        let hits_gap =
            gap_lo < gap_hi && dirs.meeting(gap_lo, gap_hi).any(|d| d.0 < gap_hi && !own(&d));
        let inside_dir = dirs.meeting(ie.at, ie.at).any(|d| d.0 < ie.at);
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
/// punctuator is one of Kiln's own splits ([`kiln_split`]) and is not
/// refused here. A run written there is refused by [`check_level`] while
/// the post-image still holds that punctuator (fix round 8: a split is
/// never honoured in the post-image).
fn check_gaps(
    bytes: &[u8],
    rd: Reading,
    near: &Spans<Lex>,
    lo: usize,
    ins: &[InsertEdit],
) -> Result<(), ApplyError> {
    for (idx, ie) in ins.iter().enumerate() {
        let (g_lo, g_hi) = gap(ie);
        let (h_lo, h_hi) = (g_lo.min(ie.token.lo), g_hi.max(ie.token.hi));
        for (e_lo, e_hi, kind) in near.meeting(h_lo, h_hi) {
            // An empty gap is never in an element: one around it is across.
            let in_gap = e_lo < g_hi && e_hi > g_lo && g_lo < g_hi;
            let across = |x: u64| {
                e_lo < x && x < e_hi && !(kind == Lex::Token && kiln_split(bytes, e_lo, x, rd))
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
    near: &Spans<Lex>,
    clamps: &[(usize, (u64, u64))],
) -> Result<(), ApplyError> {
    for &(idx, (c_lo, c_hi)) in clamps {
        let in_element = near.meeting(c_lo, c_hi).any(|e| e.0 < c_hi);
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

/// What [`scan`] finds, over all its states (fix round 13).
#[derive(Debug, Default)]
struct Lexed {
    /// Every directive a state reads: its span `[lo, hi)` from its first
    /// token to its line ending, and the end of its last element that is
    /// not a comment, one entry per path ([`directive_paths`]).
    directives: Spans<u64>,
    /// The elements that meet the kept intervals.
    near: Spans<Lex>,
    /// Where more than [`LIVE_BOUND`] states were live: closed intervals
    /// in which every offset is refused.
    blind: Vec<(u64, u64)>,
}

/// Spans `[lo, hi)` with a value each, by their start, which may overlap:
/// the states of a [`scan`] read the same bytes differently.
#[derive(Debug)]
struct Spans<T> {
    items: Vec<(u64, u64, T)>,
    /// `reach[k]`: the latest end of `items[..=k]`.
    reach: Vec<u64>,
}

impl<T> Default for Spans<T> {
    fn default() -> Self {
        Spans { items: Vec::new(), reach: Vec::new() }
    }
}

impl<T: Copy> Spans<T> {
    fn push(&mut self, lo: u64, hi: u64, value: T) {
        debug_assert!(self.items.last().is_none_or(|e| e.0 <= lo), "spans come by their start");
        let reach = self.reach.last().map_or(hi, |&r| r.max(hi));
        self.items.push((lo, hi, value));
        self.reach.push(reach);
    }

    /// The spans that end after `x` and start at or before `y`.
    fn meeting(&self, x: u64, y: u64) -> impl Iterator<Item = (u64, u64, T)> + '_ {
        let k = self.reach.partition_point(|&r| r <= x);
        self.items[k..].iter().take_while(move |e| e.0 <= y).filter(move |e| e.1 > x).copied()
    }
}

/// Whether a closed interval of `blind` meets the closed interval `[lo,
/// hi]`.
fn blind_meets(blind: &[(u64, u64)], lo: u64, hi: u64) -> bool {
    blind.iter().any(|&(b_lo, b_hi)| b_lo <= hi && lo <= b_hi)
}

/// The elements of a scan worth keeping: those that meet one of `keep`'s
/// closed intervals (sorted, disjoint). Elements come by their start.
struct Near<'k> {
    keep: &'k [(u64, u64)],
    k: usize,
    out: Spans<Lex>,
}

impl Near<'_> {
    fn emit(&mut self, kind: Lex, lo: usize, hi: usize) {
        let (lo, hi) = (lo as u64, hi as u64);
        while self.keep.get(self.k).is_some_and(|u| u.1 < lo) {
            self.k += 1;
        }
        if self.keep.get(self.k).is_some_and(|u| u.0 < hi) {
            self.out.push(lo, hi, kind);
        }
    }
}

/// How the lexer reads the bytes: with or without trigraphs, and as clang
/// reads them (the wide reading) or as Kiln does (the narrow one).
/// Apply does not know whether trigraphs are on, nor which compiler reads
/// the image, so a check counts the finding of each reading it is made
/// under. GCC reads neither way in one case: it also splices `\`, NUL,
/// newline (`#define X 1 \<NUL>` then `+ 2` on the next line is `1 + 2`
/// to g++), which neither reading does; that needs a NUL in a source
/// file, and is out of scope (spec/edits.md §4.2).
///
/// Two dialect features clang 19 lexes in some dialects only are readings
/// too (fix round 12), since apply does not know which dialects compile a
/// file (a header is read by C and C++ translation units alike): raw
/// string literals (C++11 and later, and the GNU C modes from gnu99; not
/// ISO C, where `R"x(a" /* ")x"` is `R`, a string and a comment), and
/// digit separators (C++14 and later, and C23; in C++11 and C17, `1'0 '`
/// is `1` and the character literal `'0 '`). A reading reads its own
/// dialect throughout, in directives too (fix round 13: round 12 read each
/// element of a directive in every dialect, which gave ends no dialect
/// gives).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "four independent lexer switches, one per reading dimension"
)]
struct Reading {
    trigraphs: bool,
    /// Clang's reading. `\n\r` after a backslash is one splice (fix round
    /// 9, WA-i1), and a NUL may lie in the white space of a splice between
    /// the `*` and the `/` that close a block comment (fix round 10,
    /// WA-j3: clang's `isEndOfBlockCommentWithEscapedNewLine`). Otherwise
    /// the splice ends at the `\n`, as Kiln reads it, and the `\r`
    /// is a line ending of its own; and a NUL there keeps the comment open.
    wide: bool,
    /// Raw string literals are read (`R"(…)"` and its prefixed kin).
    raw: bool,
    /// Digit separators are read in pp-numbers.
    separators: bool,
}

/// The readings of [`Reading::of`] for one choice of its three questions
/// (are wide, raw-strings-off and separators-off readings worth making),
/// in the order of the reading's bits: trigraphs, wide, raw off,
/// separators off.
const fn readings<const N: usize>(wide: bool, raw_off: bool, sep_off: bool) -> [Reading; N] {
    let mut out = [Reading::CXX; N];
    let (mut n, mut k) = (0, 0);
    while k < 16 {
        let r = Reading {
            trigraphs: k & 1 != 0,
            wide: k & 2 != 0,
            raw: k & 4 == 0,
            separators: k & 8 == 0,
        };
        if (wide || !r.wide) && (raw_off || r.raw) && (sep_off || r.separators) {
            out[n] = r;
            n += 1;
        }
        k += 1;
    }
    assert!(n == N, "the table's size");
    out
}

impl Reading {
    /// Trigraphs off, the narrow reading, raw strings and digit separators
    /// on (C++14 and later).
    const CXX: Reading = Reading { trigraphs: false, wide: false, raw: true, separators: true };
    /// The narrow readings, trigraphs off and on, with raw strings and
    /// separators: those made of bytes with no `\n\r`, NUL, raw string
    /// or `'` after a pp-number's character ([`Reading::of`]).
    const NARROW: [Reading; 2] = readings(false, false, false);
    /// Trigraphs and both splice readings, with raw strings and separators.
    const ALL: [Reading; 4] = readings(true, false, false);
    /// Every set of readings [`Reading::of`] returns, by its three answers.
    const TABLES: [&'static [Reading]; 8] = [
        &Reading::NARROW,
        &Reading::ALL,
        &readings::<4>(false, true, false),
        &readings::<8>(true, true, false),
        &readings::<4>(false, false, true),
        &readings::<8>(true, false, true),
        &readings::<8>(false, true, true),
        &readings::<16>(true, true, true),
    ];

    /// The readings worth making of `bytes`, where a set is refused when
    /// any reading refuses it: the source checks
    /// ([`check_file_insertions`]), the post-image check ([`check_level`])
    /// and [`starts_directive`]. The narrow readings (Kiln's) find a
    /// directive after a `\r` that ends a splice's line; the wide ones
    /// (clang's) one that a narrow comment hides (`*\\`, `\n\r`, `/`
    /// closes a comment for clang only). Each is made with trigraphs off
    /// and on; the wide one only when `bytes` hold a `\n\r` or a NUL
    /// (otherwise it is the narrow one); one without raw strings only when
    /// an `R` may be followed by a `"` ([`may_raw`]); and one without
    /// digit separators only when a `'` may follow a pp-number's character
    /// ([`may_separate`]).
    fn of(bytes: &[u8]) -> &'static [Reading] {
        let wide = bytes.contains(&0) || bytes.windows(2).any(|w| w == b"\n\r");
        let k = usize::from(wide) | usize::from(may_raw(bytes)) << 1;
        Reading::TABLES[k | usize::from(may_separate(bytes)) << 2]
    }
}

/// Whether some `R` in `bytes` is followed by a `"`, through any splices
/// (trigraphs and the wide reading taken): where a raw string reading and
/// one without raw strings may differ.
fn may_raw(bytes: &[u8]) -> bool {
    let any = Reading { trigraphs: true, wide: true, ..Reading::CXX };
    bytes
        .iter()
        .enumerate()
        .any(|(i, &b)| b == b'R' && bytes.get(skip_splices(bytes, i + 1, any)) == Some(&b'"'))
}

/// Whether some `'` in `bytes` follows a byte that a pp-number can end
/// with (an identifier character, `.`, `+`, `-`, a UCN's `}`) or a line
/// ending (a splice's): where readings with and without digit separators
/// may differ.
fn may_separate(bytes: &[u8]) -> bool {
    bytes.windows(2).any(|w| {
        w[1] == b'\''
            && (ident_char(w[0]) || matches!(w[0], b'.' | b'+' | b'-' | b'}' | b'\n' | b'\r'))
    })
}

/// The length of the line splice at `p` (`\\` or, with `rd.trigraphs`,
/// `??/`, then `[ \t\f\v]*`, then `\r\n`, `\n` or `\r`, as Kiln and clang
/// read them, and with `rd.wide` `\n\r` too, as clang reads it), or 0.
fn splice_len(bytes: &[u8], p: usize, rd: Reading) -> usize {
    splice_len_in(bytes, p, rd, false)
}

/// [`splice_len`], with NULs in the white space when `nul` is set: the
/// splices between the `*` and the `/` that close a block comment, under
/// clang's reading ([`comment_close`]).
fn splice_len_in(bytes: &[u8], p: usize, rd: Reading, nul: bool) -> usize {
    let after = if bytes.get(p) == Some(&b'\\') {
        p + 1
    } else if rd.trigraphs && bytes[p..].starts_with(b"??/") {
        p + 3
    } else {
        return 0;
    };
    let mut q = after;
    while q < bytes.len()
        && (matches!(bytes[q], b' ' | b'\t' | 0x0b | 0x0c) || nul && bytes[q] == 0)
    {
        q += 1;
    }
    match (bytes.get(q), bytes.get(q + 1)) {
        // `\n\r` only in the wide reading: clang pairs it, Kiln reads the
        // `\r` as a line ending that a directive may follow.
        (Some(b'\r'), Some(b'\n')) => q + 2 - p,
        (Some(b'\n'), Some(b'\r')) if rd.wide => q + 2 - p,
        (Some(b'\n' | b'\r'), _) => q + 1 - p,
        _ => 0,
    }
}

/// The first index at or after `i` that does not start a line splice.
fn skip_splices(bytes: &[u8], mut i: usize, rd: Reading) -> usize {
    while i < bytes.len() {
        let n = splice_len(bytes, i, rd);
        if n == 0 {
            break;
        }
        i += n;
    }
    i
}

/// The logical byte at `i` (after any splices) and the index after it.
fn logical(bytes: &[u8], i: usize, rd: Reading) -> Option<(u8, usize)> {
    let i = skip_splices(bytes, i, rd);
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
/// `rd.trigraphs` is on.
fn pchar(bytes: &[u8], i: usize, rd: Reading) -> Option<(u8, usize)> {
    let i = skip_splices(bytes, i, rd);
    if rd.trigraphs && bytes[i..].starts_with(b"??") {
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

/// The end of the universal character name at `i` ([`ucn`]), or `None`.
fn ucn_end(bytes: &[u8], i: usize, rd: Reading) -> Option<usize> {
    ucn(bytes, i, rd).map(|u| u.0)
}

/// The universal character name at `i` (`\u` and 4 hex digits, `\U` and
/// 8, `\u{…}` or `\N{…}`), read through splices: its end, and the code
/// point it names where apply reads it (hex digits, or a name of
/// [`SPACE_NAMES`]); or `None`.
fn ucn(bytes: &[u8], i: usize, rd: Reading) -> Option<(usize, Option<u32>)> {
    let (b'\\', j) = pchar(bytes, i, rd)? else { return None };
    let (k, mut j) = pchar(bytes, j, rd)?;
    let digits = match k {
        b'u' => 4,
        b'U' => 8,
        b'N' => 0,
        _ => return None,
    };
    if k != b'U'
        && let Some((b'{', after)) = pchar(bytes, j, rd)
    {
        j = after;
        let (mut name, mut len, mut value) = ([0u8; 32], 0usize, Some(0u32));
        while let Some((c, next)) = pchar(bytes, j, rd) {
            j = next;
            match c {
                b'}' if k == b'N' => {
                    let name = &name[..len.min(name.len())];
                    let named = SPACE_NAMES.iter().find(|n| n.1 == name);
                    return Some((j, named.map(|n| n.0)));
                }
                b'}' => return Some((j, value)),
                b'\n' | b'\r' => return None,
                _ => {
                    if len < name.len() {
                        name[len] = c;
                    }
                    len += 1;
                    value = value
                        .and_then(|v| v.checked_mul(16)?.checked_add(char::from(c).to_digit(16)?));
                }
            }
        }
        return None;
    }
    if digits == 0 {
        return None;
    }
    let mut value = 0u32;
    for _ in 0..digits {
        let (c, next) = pchar(bytes, j, rd)?;
        value = value << 4 | char::from(c).to_digit(16)?;
        j = next;
    }
    Some((j, Some(value)))
}

/// Clang 19's Unicode white space (`UnicodeWhitespaceCharRanges` in
/// clang/lib/Lex/UnicodeCharSets.h; Kiln's `is_unicode_whitespace` is the
/// same set). Outside literals and comments clang and Kiln skip it as
/// white space ("treating Unicode character as whitespace"), in UTF-8 or
/// as a universal character name (fix round 10, WA-j2).
fn unicode_space(c: u32) -> bool {
    matches!(
        c,
        0x85 | 0xa0 | 0x1680 | 0x180e | 0x2000
            ..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000
    )
}

/// The names `\N{…}` spells the characters of [`unicode_space`] with
/// (U+0085 has none), as clang matches them: exactly.
const SPACE_NAMES: [(u32, &[u8]); 19] = [
    (0xa0, b"NO-BREAK SPACE"),
    (0x1680, b"OGHAM SPACE MARK"),
    (0x180e, b"MONGOLIAN VOWEL SEPARATOR"),
    (0x2000, b"EN QUAD"),
    (0x2001, b"EM QUAD"),
    (0x2002, b"EN SPACE"),
    (0x2003, b"EM SPACE"),
    (0x2004, b"THREE-PER-EM SPACE"),
    (0x2005, b"FOUR-PER-EM SPACE"),
    (0x2006, b"SIX-PER-EM SPACE"),
    (0x2007, b"FIGURE SPACE"),
    (0x2008, b"PUNCTUATION SPACE"),
    (0x2009, b"THIN SPACE"),
    (0x200a, b"HAIR SPACE"),
    (0x2028, b"LINE SEPARATOR"),
    (0x2029, b"PARAGRAPH SEPARATOR"),
    (0x202f, b"NARROW NO-BREAK SPACE"),
    (0x205f, b"MEDIUM MATHEMATICAL SPACE"),
    (0x3000, b"IDEOGRAPHIC SPACE"),
];

/// The code point of the UTF-8 sequence at `i` and its length, or `None`.
/// Invalid UTF-8 outside a literal or comment is an error for clang, so
/// how apply reads an overlong form does not matter.
fn utf8_at(bytes: &[u8], i: usize) -> Option<(u32, usize)> {
    let b = *bytes.get(i)?;
    let (n, mut c) = match b {
        0xc0..=0xdf => (2, u32::from(b & 0x1f)),
        0xe0..=0xef => (3, u32::from(b & 0x0f)),
        0xf0..=0xf7 => (4, u32::from(b & 0x07)),
        _ => return None,
    };
    for &t in bytes.get(i + 1..i + n)? {
        if t & 0xc0 != 0x80 {
            return None;
        }
        c = c << 6 | u32::from(t & 0x3f);
    }
    Some((c, n))
}

/// The length of the white space at `i` that clang and Kiln skip between
/// tokens besides `[ \t\f\v]`, line endings and splices, or 0: a NUL
/// ("null character ignored"), or a [`unicode_space`] character, in UTF-8
/// or as a universal character name read through splices (fix round 10,
/// WA-j2).
fn other_space(bytes: &[u8], i: usize, rd: Reading) -> usize {
    match bytes.get(i) {
        Some(0) => 1,
        Some(b'\\' | b'?') => match ucn(bytes, i, rd) {
            Some((end, Some(c))) if unicode_space(c) => end - i,
            _ => 0,
        },
        Some(0x80..) => utf8_at(bytes, i).filter(|c| unicode_space(c.0)).map_or(0, |c| c.1),
        _ => 0,
    }
}

/// A UTF-8 byte order mark: skipped at the start of a buffer by clang and
/// Kiln, and an unexpected character anywhere else.
const BOM: &[u8] = b"\xef\xbb\xbf";

/// The identifier starting at `i` (an [`ident_start`] byte or a UCN), read
/// through splices up to white space ([`other_space`] included): its end,
/// and its first 8 logical bytes (a UCN is a 0) with its logical length.
fn identifier(bytes: &[u8], i: usize, rd: Reading) -> (usize, [u8; 8], usize) {
    let (mut word, mut len, mut end) = ([0u8; 8], 0usize, i);
    loop {
        // Unicode white space ends an identifier (clang's
        // `tryConsumeIdentifierUCN` and `tryConsumeIdentifierUTF8Char`).
        if other_space(bytes, skip_splices(bytes, end, rd), rd) > 0 {
            break;
        }
        let (c, next) = match logical(bytes, end, rd) {
            Some((c, next)) if ident_char(c) => (c, next),
            _ => match ucn_end(bytes, end, rd) {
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
/// maximally through splices and, with `rd.trigraphs`, trigraphs ([lex.pptoken]
/// /3, with its `<::` rule: `<` alone when `<::` is followed by neither `:`
/// nor `>`).
fn punctuator_end(bytes: &[u8], i: usize, rd: Reading) -> usize {
    let mut chars = [(0u8, 0usize); 4];
    let (mut n, mut j) = (0, i);
    while n < chars.len()
        && let Some(c) = pchar(bytes, j, rd)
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
/// parse, so a cut there is taken for such a split: allowed as a bound
/// token's end in the source ([`check_gaps`]), and the named cause of a
/// run refused there in the post-image ([`check_level`]).
fn kiln_split(bytes: &[u8], lo: u64, x: u64, rd: Reading) -> bool {
    let (x, mut i) = (x as usize, lo as usize);
    while let Some((b'>', next)) = pchar(bytes, i, rd) {
        if next > x {
            return false;
        }
        if x <= skip_splices(bytes, next, rd) {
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
fn comment_at(bytes: &[u8], i: usize, rd: Reading) -> Option<(usize, bool)> {
    if bytes.get(i) != Some(&b'/') {
        return None;
    }
    let (second, mut j) = logical(bytes, i + 1, rd)?;
    match second {
        b'/' => {
            while j < bytes.len() {
                let sl = splice_len(bytes, j, rd);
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
                    b'*' => match comment_close(bytes, j + 1, rd) {
                        Some(after) => return Some((after, saw_eol)),
                        None => j += 1,
                    },
                    _ => j += 1,
                }
            }
            Some((j, saw_eol))
        }
        _ => None,
    }
}

/// The end of a block comment whose `*` lies right before `i`: after the
/// `/` that follows it through splices, or `None`. Under clang's reading
/// (`rd.wide`) the white space of those splices may hold NULs, as clang's
/// `isEndOfBlockCommentWithEscapedNewLine` reads it (fix round 10, WA-j3);
/// Kiln's `block_comment` does not take them.
fn comment_close(bytes: &[u8], mut i: usize, rd: Reading) -> Option<usize> {
    loop {
        let n = splice_len_in(bytes, i, rd, rd.wide);
        if n == 0 {
            break;
        }
        i += n;
    }
    (bytes.get(i) == Some(&b'/')).then_some(i + 1)
}

/// The end of the ud-suffix that may follow a string or character literal
/// ending at `i`: the identifier there, read through splices, or `i` when
/// none starts there. For clang, in C++11 and later, it is one token with
/// the literal ([lex.ext]; fix round 10, WA-j1); in C, or where clang takes
/// it for a macro, it is a token of its own, and the wider element only
/// refuses more. An encoding or raw prefix right before a quote is no
/// suffix for clang but the start of the next literal (`"a"R"(…)"`, whose
/// raw string may span lines): that literal is read, and kept in the one
/// element (fix round 11).
fn ud_suffix_end(bytes: &[u8], mut i: usize, rd: Reading) -> usize {
    loop {
        if logical(bytes, i, rd).is_some_and(|c| c.0.is_ascii_digit()) {
            return i;
        }
        let (end, word, len) = identifier(bytes, i, rd);
        match prefixed_literal_end(bytes, end, &word[..len.min(8)], rd) {
            Some(lit_end) => i = lit_end,
            None => return end,
        }
    }
}

/// The end, without its ud-suffix, of the literal that an identifier
/// `word` ending at `end` begins as its prefix: a raw string after `R`,
/// `uR`, `UR`, `LR` or `u8R` and a `"`; a string or character literal
/// after `L`, `u`, `U` or `u8` and a quote (fix round 10, WA-j1); or
/// `None`. Without `rd.raw` (ISO C; fix round 12, WA-l2) a raw prefix and
/// the `"` after it begin an ordinary string literal, kept one element
/// with the prefix (clang reads an identifier and a string: the wider
/// element only refuses more).
fn prefixed_literal_end(bytes: &[u8], end: usize, word: &[u8], rd: Reading) -> Option<usize> {
    match logical(bytes, end, rd) {
        Some((b'"', after)) if matches!(word, b"R" | b"uR" | b"UR" | b"LR" | b"u8R") => {
            Some(if rd.raw {
                raw_string_end(bytes, after - 1)
            } else {
                quoted_end(bytes, after - 1, rd)
            })
        }
        Some((b'"' | b'\'', after)) if matches!(word, b"L" | b"u" | b"U" | b"u8") => {
            Some(quoted_end(bytes, after - 1, rd))
        }
        _ => None,
    }
}

/// The end of the string or character literal whose quote is at `i`: its
/// closing quote, or the line ending that ends it unclosed. An escape
/// (`\`, or `??/` with `rd.trigraphs`) takes the next character.
fn quoted_end(bytes: &[u8], i: usize, rd: Reading) -> usize {
    let q = bytes[i];
    let mut j = i + 1;
    loop {
        let at = skip_splices(bytes, j, rd);
        let Some((c, next)) = pchar(bytes, at, rd) else {
            return at;
        };
        j = match c {
            b'\\' => match pchar(bytes, next, rd) {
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
/// (`"delim( ... )delim"`), as clang's `LexRawStringLiteral` reads it: a
/// delimiter of at most 16 of `isRawStringDelimBody`'s characters
/// (printable ASCII but space, `(`, `)` and `\\`), then `(`; or else, as
/// clang and Kiln recover, one bad token to the next `"` after the opening
/// one (fix round 11). Splices are not read inside a raw string; an
/// unclosed one runs to the end.
fn raw_string_end(bytes: &[u8], q: usize) -> usize {
    let d0 = q + 1;
    let mut d = d0;
    while d < bytes.len()
        && d - d0 < 16
        && matches!(bytes[d], 0x21..=0x7e)
        && !matches!(bytes[d], b'(' | b')' | b'\\')
    {
        d += 1;
    }
    if bytes.get(d) != Some(&b'(') {
        return bytes[d0..].iter().position(|&b| b == b'"').map_or(bytes.len(), |k| d0 + k + 1);
    }
    let delim = &bytes[d0..d];
    let mut j = d + 1;
    while j < bytes.len() {
        if bytes[j] == b')'
            && bytes[j + 1..].starts_with(delim)
            && bytes.get(j + 1 + delim.len()) == Some(&b'"')
        {
            return j + 2 + delim.len();
        }
        j += 1;
    }
    bytes.len()
}

/// The end of the pp-number starting at `i` (a digit, or `.` before one):
/// digits, letters, `_`, `.`, `'` before a digit or letter (a digit
/// separator, not a character literal), `e`, `E`, `p` or `P` with a sign,
/// and universal character names, up to white space ([`other_space`]
/// included), as clang's `LexNumericConstant` reads them. Without
/// `rd.separators` (C++11 and C before C23), `'` ends it.
fn pp_number_end(bytes: &[u8], i: usize, rd: Reading) -> usize {
    let mut end = i + 1;
    while let Some((c, next)) = logical(bytes, end, rd) {
        if other_space(bytes, skip_splices(bytes, end, rd), rd) > 0 {
            break;
        } else if let Some(after) = ucn_end(bytes, end, rd) {
            end = after;
        } else if matches!(c, b'e' | b'E' | b'p' | b'P')
            && let Some((b'+' | b'-', after)) = logical(bytes, next, rd)
        {
            end = after;
        } else if ident_char(c) || c == b'.' {
            end = next;
        } else if c == b'\''
            && rd.separators
            && let Some((d, after)) = logical(bytes, next, rd)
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
/// logical line, past `[ \t\f\v]`, the white space of [`other_space`],
/// splices and block comments; `None` at a line ending, a line comment or
/// the end.
fn next_token(bytes: &[u8], mut i: usize, rd: Reading) -> Option<usize> {
    loop {
        i = skip_splices(bytes, i, rd);
        match *bytes.get(i)? {
            b' ' | b'\t' | 0x0b | 0x0c => i += 1,
            b'\n' | b'\r' => return None,
            b'/' => match comment_at(bytes, i, rd) {
                Some((end, _)) if logical(bytes, i + 1, rd).map(|c| c.0) == Some(b'*') => {
                    i = end;
                }
                Some(_) => return None,
                None => return Some(i),
            },
            _ => match other_space(bytes, i, rd) {
                0 => return Some(i),
                n => i += n,
            },
        }
    }
}

/// Whether a logical line whose first token starts at `i` is a
/// preprocessing directive ([cpp.pre]): it starts with `#`, `%:` or (with
/// `rd.trigraphs`) `??=`; or with `import` followed by `<`, a string, an
/// identifier or `:`; or with `module` followed by an identifier, `:` or
/// `;`; or with `export` followed by `import` or `module` (taken as a
/// directive whatever follows: the wider reading).
fn introduces_directive(bytes: &[u8], i: usize, rd: Reading) -> bool {
    match bytes.get(i) {
        Some(b'#') => return true,
        Some(b'%') if logical(bytes, i + 1, rd).is_some_and(|c| c.0 == b':') => {
            return true;
        }
        Some(b'?') if rd.trigraphs && bytes[i..].starts_with(b"??=") => return true,
        Some(&b) if ident_start(b) => {}
        _ => return false,
    }
    let (end, word, len) = identifier(bytes, i, rd);
    let word = &word[..len.min(8)];
    let next = next_token(bytes, end, rd).map(|j| (j, bytes[j]));
    match word {
        b"import" => {
            matches!(next, Some((_, c)) if c == b'<' || c == b'"' || c == b':' || ident_start(c))
        }
        b"module" => matches!(next, Some((_, c)) if c == b':' || c == b';' || ident_start(c)),
        b"export" => next.is_some_and(|(j, c)| {
            ident_start(c) && {
                let (_, w, l) = identifier(bytes, j, rd);
                matches!(&w[..l.min(8)], b"import" | b"module")
            }
        }),
        _ => false,
    }
}

/// Whether text that starts a line at `i` would begin a directive under
/// either trigraph reading (WP-174 fix round 4, N-2) and either splice
/// reading of `readings` ([`Reading::of`] the whole text: fix round 9
/// part b, a directive clang sees after `\\`, `\n\r`).
fn starts_directive(bytes: &[u8], i: usize, readings: &[Reading]) -> bool {
    readings
        .iter()
        .any(|&rd| next_token(bytes, i, rd).is_some_and(|j| introduces_directive(bytes, j, rd)))
}

/// From `p` in a directive, the start of its next element past white
/// space, splices and comments (`Ok`), or the directive's end (`Err`): a
/// `\n`, a `\r` (alone or in `\r\n`) or the end of `bytes`. Fix round
/// 13: a lone `\r` ends a directive, as it ends a line for clang and Kiln.
/// Round 6 read on past it, taking a later end to refuse only more; but
/// clang reads the next line as code, or as a directive of its own whose
/// rest may be read raw (`#define X 1`, `\r`, `#warning w /* x`), so a
/// comment or literal apply read across the line ending was not clang's.
fn directive_next(bytes: &[u8], mut p: usize, rd: Reading) -> Result<usize, usize> {
    loop {
        let sl = splice_len(bytes, p, rd);
        if sl > 0 {
            p += sl;
            continue;
        }
        match bytes.get(p) {
            None | Some(b'\n' | b'\r') => return Err(p),
            Some(b' ' | b'\t' | 0x0b | 0x0c) => {
                p += 1;
                continue;
            }
            Some(_) => {}
        }
        let w = other_space(bytes, p, rd);
        if w > 0 {
            p += w;
            continue;
        }
        match comment_at(bytes, p, rd) {
            Some((end, _)) => p = end,
            None => return Ok(p),
        }
    }
}

/// What a directive's first words tell about how clang reads the rest of
/// it (fix round 13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DirKind {
    /// `#define`: clang lexes its body as tokens, never a header name
    /// (`HandleDefineDirective`; in a skipped group, raw lexing).
    Define,
    /// `#error`, `#warning` or `#pragma mark`: in a group clang takes,
    /// clang reads the line's rest raw from this index to its line ending
    /// (`ReadToEndOfLine`: no comments, no literals); in a skipped group,
    /// as tokens.
    RawFrom(usize),
    /// Any other directive.
    Other,
}

/// The [`DirKind`] of the directive starting at `i`.
fn directive_kind(bytes: &[u8], i: usize, rd: Reading) -> DirKind {
    if !matches!(bytes[i], b'#' | b'%' | b'?') {
        return DirKind::Other;
    }
    let Some((word, end)) = directive_word(bytes, element_end(bytes, i, rd).1, rd) else {
        return DirKind::Other;
    };
    match &word[..] {
        b"define" => DirKind::Define,
        b"warning" | b"error" => DirKind::RawFrom(end),
        b"pragma" => match directive_word(bytes, end, rd) {
            Some((mark, mark_end)) if mark == b"mark" => DirKind::RawFrom(mark_end),
            _ => DirKind::Other,
        },
        _ => DirKind::Other,
    }
}

/// The identifier that is a directive's next element after `p`, read
/// through splices (its first 8 logical bytes, all of them when it has no
/// more), and its end; or `None`.
fn directive_word(bytes: &[u8], p: usize, rd: Reading) -> Option<(Vec<u8>, usize)> {
    let q = directive_next(bytes, p, rd).ok()?;
    if !ident_start(bytes[q]) {
        return None;
    }
    let (end, word, len) = identifier(bytes, q, rd);
    Some((word[..len.min(word.len())].to_vec(), end))
}

/// Every way clang may read the directive starting at `i` under the
/// reading `rd` (fix round 13): one `(end, last)` pair per path, sorted
/// and distinct, where `end` is the directive's end (its line ending) and
/// `last` the end of its last element that is not a comment.
///
/// The paths fork where clang reads the same bytes one way or another by
/// context apply does not know:
///
/// - a `<` with a `>` later on its logical line is a header name to that
///   `>` ([`header_name_end`]) or a punctuator. Clang lexes a header name
///   wherever `include` (and its kin), `__has_include` (and its kin) or
///   their `(` came before it, from the file or from a macro, with an
///   empty macro or none between (`#define HI __has_include` then `#if
///   HI(<a'b.h>)`); apply does not expand macros, so each such `<` is
///   read both ways, which also covers a skipped group, where clang reads
///   `<` as a punctuator (fix round 12, WA-l1). Not in a `#define`, whose
///   body clang never reads a header name in ([`DirKind::Define`]);
/// - the rest of an `#error`, `#warning` or `#pragma mark` line is read
///   raw to its line ending ([`raw_line_end`]) and as elements
///   ([`DirKind::RawFrom`]; re-check m, WA-m2).
///
/// Each path keeps its own end: the latest end over the paths is not
/// conservative. Clang reads the bytes between an earlier end and a later
/// one as code, where a comment or literal it opens can run past the later
/// end (re-check m, WA-m1 and WA-m3), so [`scan`] follows each end as its
/// own state. The dialect is the reading's own throughout (fix round 13:
/// round 12 mixed every dialect's element ends here). The paths are
/// walked as a set of element ends, each read once; [`header_name_end`]'s
/// scans are shared, so the walk is linear in the directive's length.
/// Exact work counters for directive scanning (test and diagnostic use only, WP-235).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirectiveScanWork {
    /// Element-end pops in [`directive_paths`].
    pub directive_pops: u64,
    /// Character-scan iterations inside [`header_name_end`].
    pub header_name_chars: u64,
}

thread_local! {
    static DIRECTIVE_POPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static HEADER_NAME_CHARS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Resets and returns the calling thread's accumulated [`DirectiveScanWork`].
#[doc(hidden)]
pub fn take_directive_scan_work() -> DirectiveScanWork {
    DirectiveScanWork {
        directive_pops: DIRECTIVE_POPS.with(|c| c.replace(0)),
        header_name_chars: HEADER_NAME_CHARS.with(|c| c.replace(0)),
    }
}

#[inline]
fn count_directive_pop() {
    DIRECTIVE_POPS.with(|c| c.set(c.get().saturating_add(1)));
}

#[inline]
fn count_header_name_char() {
    HEADER_NAME_CHARS.with(|c| c.set(c.get().saturating_add(1)));
}

fn directive_paths(bytes: &[u8], i: usize, rd: Reading, out: &mut Vec<(usize, usize)>) {
    out.clear();
    let kind = directive_kind(bytes, i, rd);
    let mut todo = std::collections::BTreeSet::from([i]);
    let mut memo = None;
    while let Some(e) = todo.pop_first() {
        count_directive_pop();
        if kind == DirKind::RawFrom(e) {
            out.push(raw_line_end(bytes, e, rd));
        }
        let q = match directive_next(bytes, e, rd) {
            Ok(q) => q,
            Err(end) => {
                out.push((end, e));
                continue;
            }
        };
        todo.insert(element_end(bytes, q, rd).1);
        if kind != DirKind::Define
            && bytes[q] == b'<'
            && let Some(h) = header_name_end(bytes, q, rd, &mut memo)
        {
            todo.insert(h);
        }
    }
    out.sort_unstable();
    out.dedup();
}

/// The end of a line clang reads raw from `p` (`Lexer::ReadToEndOfLine`):
/// the first `\n` or `\r` that is not part of a splice, or the end of
/// `bytes`; and the end of its last byte that is not `[ \t\f\v]` or a
/// splice (`p` when it has none).
fn raw_line_end(bytes: &[u8], mut p: usize, rd: Reading) -> (usize, usize) {
    let mut last = p;
    loop {
        let sl = splice_len(bytes, p, rd);
        if sl > 0 {
            p += sl;
            continue;
        }
        match bytes.get(p) {
            None | Some(b'\n' | b'\r') => return (p, last),
            Some(b' ' | b'\t' | 0x0b | 0x0c) => p += 1,
            Some(_) => {
                p += 1;
                last = p;
            }
        }
    }
}

/// A scan of [`header_name_end`] that later `<`s share: `(from, stop,
/// end)`.
type HeaderScan = (usize, usize, Option<usize>);

/// The end of the header name whose `<` is at `i`, read as clang's
/// `LexAngledStringLiteral` reads it (through splices and, with
/// `rd.trigraphs`, trigraphs; a `\\` takes the next character): after its
/// `>`, or `None` when a line ending or the end comes first (then it is a
/// `<`).
///
/// A scan from a `<` at `from` reads every later `<` before the index
/// `stop` where it ended as one of its characters, and goes on from the
/// index right after it, as a scan from that `<` does; so their header
/// names end alike, and `memo` keeps the last scan for them (re-check m,
/// SF-m1: a directive with many `<` and a far `>` was quadratic).
fn header_name_end(
    bytes: &[u8],
    i: usize,
    rd: Reading,
    memo: &mut Option<HeaderScan>,
) -> Option<usize> {
    if let Some((from, stop, end)) = *memo
        && from < i
        && i < stop
    {
        return end;
    }
    let mut j = i + 1;
    let (stop, end) = loop {
        count_header_name_char();
        let Some((c, next)) = pchar(bytes, j, rd) else { break (j, None) };
        j = match c {
            b'>' => break (j, Some(next)),
            b'\n' | b'\r' => break (j, None),
            b'\\' => match pchar(bytes, next, rd) {
                None | Some((b'\n' | b'\r', _)) => break (j, None),
                Some((_, after)) => after,
            },
            _ => next,
        };
    };
    *memo = Some((i, stop, end));
    end
}

/// The element that starts at `i` (a byte that is no white space, splice,
/// line ending or comment opener) as [`scan`] reads it: its kind and end.
/// An identifier, or a literal with its encoding or raw prefix (raw ones
/// when `rd.raw`) and its ud-suffix; a pp-number (with digit separators
/// when `rd.separators`); a string or character literal with its
/// ud-suffix; or a punctuator.
fn element_end(bytes: &[u8], i: usize, rd: Reading) -> (Lex, usize) {
    let b = bytes[i];
    if ident_start(b) || ucn_end(bytes, i, rd).is_some() {
        let (end, word, len) = identifier(bytes, i, rd);
        return match prefixed_literal_end(bytes, end, &word[..len.min(8)], rd) {
            Some(lit_end) => (Lex::Literal, ud_suffix_end(bytes, lit_end, rd)),
            None => (Lex::Token, end),
        };
    }
    if b.is_ascii_digit()
        || (b == b'.' && logical(bytes, i + 1, rd).is_some_and(|c| c.0.is_ascii_digit()))
    {
        return (Lex::Token, pp_number_end(bytes, i, rd));
    }
    if b == b'"' || b == b'\'' {
        return (Lex::Literal, ud_suffix_end(bytes, quoted_end(bytes, i, rd), rd));
    }
    (Lex::Token, punctuator_end(bytes, i, rd))
}

/// More states than this live at once in [`scan`] (fix round 13): every
/// offset from the earliest of them to the latest, once they are this many
/// or fewer again, is refused ([`Lexed::blind`]). Each state is a whole
/// reading of the bytes that a directive's paths gave
/// ([`directive_paths`]); in real code they rejoin at the next line
/// ending outside a comment or literal, so two or three are live at once.
/// More than 16 takes a directive with that many paths whose ends lie
/// apart, or as many such directives whose ends lie inside each other's
/// literals: no code apply was measured on (the migration sample, the
/// differentials) comes near it.
const LIVE_BOUND: usize = 16;

/// More states than this live at once in [`scan`]: every offset from the
/// earliest of them to the end of the bytes is refused, and the scan stops
/// (fix round 13). It bounds the work at this many scans of the bytes.
const LIVE_CEILING: usize = 64;

/// `bytes[i..end]` is the punctuator `<=>` and a `=` follows it: the end of
/// that `=` (fix round 13, re-check m's Q4). Before C++20, `<=>=` is `<=`
/// and `>=`, so an offset between the `<=>` and the `=` is inside a
/// token there.
fn spaceship_then_equals(bytes: &[u8], i: usize, end: usize, rd: Reading) -> Option<usize> {
    let (b'<', j) = pchar(bytes, i, rd)? else { return None };
    let (b'=', j) = pchar(bytes, j, rd)? else { return None };
    let (b'>', j) = pchar(bytes, j, rd)? else { return None };
    if j != end {
        return None;
    }
    match pchar(bytes, end, rd)? {
        (b'=', after) => Some(after),
        _ => None,
    }
}

/// Scans `bytes` as C/C++ under one [`Reading`]: every preprocessing
/// directive (from its first token to its line's `\n`), and the comments,
/// literals and tokens that meet one of `keep`'s closed intervals. A
/// directive starts at a logical line start ([`introduces_directive`]); a
/// line splice (`\\` or, with `rd.trigraphs`, `??/`, then `[ \t\f\v]*`,
/// then `\n`, `\r\n` or `\r`, and with `rd.wide` `\n\r`: [`splice_len`])
/// joins lines, and a lone `\r` ends one, as Kiln and clang read them.
/// White space is `[ \t\f\v]`, a NUL and Unicode white space
/// ([`other_space`]), and, when `buffer` is set (`bytes` are a whole file
/// or post-image), a BOM at offset 0, which keeps the line start and is
/// reported as a token. Comments, string, character and raw string
/// literals (with their encoding prefixes and ud-suffixes) and pp-numbers
/// (with digit separators) are read whole, two-byte openers and closers
/// through splices. A `<=>` with a `=` right after it is also reported as
/// one token with it ([`spaceship_then_equals`]).
///
/// Fix round 13: one scan per reading, as a set of states. A state is a
/// position at which the scan reads code (comments and literals are read
/// whole, so it is never inside one) and whether a line starts there; the
/// reading's dialect is the same for all of them. A directive whose paths
/// end apart ([`directive_paths`]) forks the state, one per end, and
/// states at the same position with the same line start are one, so they
/// rejoin. The earliest state is always stepped first, so the elements
/// and directives come by their start. What every state reads is
/// reported, and the checks refuse an offset that any of them reads
/// inside an element or a directive: an offset is accepted only where
/// every state reads it as code at the same boundary. More than
/// [`LIVE_BOUND`] states refuse every offset until they collapse to it,
/// and more than [`LIVE_CEILING`] the rest of the bytes ([`Lexed::blind`]).
fn scan(bytes: &[u8], rd: Reading, keep: &[(u64, u64)], buffer: bool) -> Lexed {
    let n = bytes.len();
    let mut directives = Spans::default();
    let mut near = Near { keep, k: 0, out: Spans::default() };
    let mut blind = Vec::new();
    let mut start = 0;
    if buffer && bytes.starts_with(BOM) {
        // Skipped by clang and Kiln, the line start kept (fix round 10,
        // OR-j1). An element of its own: text written before it or inside
        // it would move it off the start, where clang rejects it.
        near.emit(Lex::Token, 0, BOM.len());
        start = BOM.len();
    }
    // The states besides the one being stepped, distinct, by position.
    let mut others = std::collections::BTreeSet::new();
    let mut cur = Some((start, true));
    let mut blind_from = None;
    let mut ends = Vec::new();
    while let Some((mut i, mut at_bol)) = cur.take().or_else(|| others.pop_first()) {
        // Step the earliest state; two states alike are one.
        while let Some(&first) = others.first()
            && first <= (i, at_bol)
        {
            others.pop_first();
            if first < (i, at_bol) {
                others.insert((i, at_bol));
                (i, at_bol) = first;
            }
        }
        let live = 1 + others.len();
        match blind_from {
            None if live > LIVE_BOUND => blind_from = Some(i),
            Some(from) if live <= LIVE_BOUND => {
                let latest = others.last().map_or(i, |s: &(usize, bool)| s.0.max(i));
                blind.push((from as u64, latest as u64));
                blind_from = None;
            }
            _ => {}
        }
        if live > LIVE_CEILING {
            break;
        }
        if i >= n {
            continue;
        }
        let sl = splice_len(bytes, i, rd);
        if sl > 0 {
            cur = Some((i + sl, at_bol));
            continue;
        }
        let b = bytes[i];
        if b == b'\n' || b == b'\r' {
            cur = Some((i + 1, true));
            continue;
        }
        if matches!(b, b' ' | b'\t' | 0x0b | 0x0c) {
            cur = Some((i + 1, at_bol));
            continue;
        }
        let w = other_space(bytes, i, rd);
        if w > 0 {
            cur = Some((i + w, at_bol));
            continue;
        }
        if let Some((end, saw_eol)) = comment_at(bytes, i, rd) {
            near.emit(Lex::Comment, i, end);
            cur = Some((end, at_bol || saw_eol));
            continue;
        }
        if at_bol && introduces_directive(bytes, i, rd) {
            directive_paths(bytes, i, rd, &mut ends);
            for &(end, last) in &ends {
                directives.push(i as u64, end as u64, last as u64);
                others.insert((end, true));
            }
            continue;
        }
        // A raw string literal, and a string or character literal after an
        // encoding prefix, are one literal with the prefix and any
        // ud-suffix (fix round 10, WA-j1).
        let (kind, end) = element_end(bytes, i, rd);
        near.emit(kind, i, end);
        if kind == Lex::Token
            && b == b'<'
            && let Some(after) = spaceship_then_equals(bytes, i, end, rd)
        {
            near.emit(Lex::Token, i, after);
        }
        cur = Some((end, false));
    }
    if let Some(from) = blind_from {
        blind.push((from as u64, n as u64));
    }
    Lexed { directives, near: near.out, blind }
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
            pins: Vec::new(),
            residue: Vec::new(),
            flat: None,
        };
        let lay = layout(&set).unwrap();
        let files = OneFile(pre.into_bytes());
        // Limit below formatted size (40 indent + 2 + 1 + 8 + 40 + 7 = 98) fails
        // immediately. `//` is no plain text, so the run takes a line of its
        // own and a `#line 1` (WP-390).
        let mut work = Work::with_max(&lay, 60);
        assert!(matches!(work.post_image(0, &files), Err(ApplyError::TooLarge(_))));
        // The bytes before line structure are 89; the line ending and the
        // `#line` `settle` writes after the insertion make 98, and count
        // (FR3: the mutation sweep's N2).
        let mut work = Work::with_max(&lay, 97);
        assert!(matches!(work.post_image(0, &files), Err(ApplyError::TooLarge(_))));
        let mut work = Work::with_max(&lay, 98);
        assert_eq!(work.post_image(0, &files).unwrap().0.len(), 98);
    }

    /// Fix round 9 (WA-i1): the wide reading takes `\n\r` after `\\` (or
    /// `??/` with trigraphs) and `[ \t\f\v]*` as one splice, as clang
    /// does, so a punctuator, an identifier and a number continue through
    /// it; the narrow reading takes it as a splice then a line ending, as
    /// Kiln and GCC do. Other line endings are read alike, and only bytes
    /// with a `\n\r` are read both ways.
    #[test]
    fn wide_reading_pairs_lf_cr_after_a_splice() {
        let tokens = |b: &[u8], rd: Reading| -> Vec<Vec<u8>> {
            let lexed = scan(b, rd, &[(0, b.len() as u64)], true);
            lexed
                .near
                .items
                .iter()
                .map(|&(lo, hi, _)| b[lo as usize..hi as usize].to_vec())
                .collect()
        };
        for (s, trigraphs) in [("\\", false), ("\\", true), ("\\ \t", false), ("??/", true)] {
            for e in ["\n", "\r\n", "\n\r", "\r"] {
                let sp = format!("{s}{e}");
                let src = format!("z = n>{sp}>1 + a{sp}b + 1{sp}0;\n");
                let joined: Vec<Vec<u8>> = ["z", "=", "n", &format!(">{sp}>"), "1", "+"]
                    .into_iter()
                    .chain([&*format!("a{sp}b"), "+", &format!("1{sp}0"), ";"])
                    .map(|t| t.as_bytes().to_vec())
                    .collect();
                let split: Vec<Vec<u8>> =
                    ["z", "=", "n", ">", ">", "1", "+", "a", "b", "+", "1", "0", ";"]
                        .into_iter()
                        .map(|t| t.as_bytes().to_vec())
                        .collect();
                let b = src.as_bytes();
                let wide = tokens(b, Reading { trigraphs, wide: true, ..Reading::CXX });
                let narrow = tokens(b, Reading { trigraphs, wide: false, ..Reading::CXX });
                assert_eq!(wide, joined, "{src:?} wide");
                assert_eq!(narrow, if e == "\n\r" { split } else { joined }, "{src:?} narrow");
                let readings = if e == "\n\r" { &Reading::ALL[..] } else { &Reading::NARROW[..] };
                assert_eq!(Reading::of(b), readings, "{src:?}");
            }
        }
    }

    /// `k` directives whose two paths end apart, each read where the one
    /// before it ended its header-name path: `#include <R"dj(>` ends after
    /// its `>` read as a header name, and after the line of `)dj"` read as
    /// a `<` and a raw string literal. After the last directive `k + 1`
    /// states are live, and `int tail;` is read where they have rejoined.
    fn forks(k: usize) -> String {
        let lines = (0..k).map(|j| format!("#include <R\"d{j}(>\n"));
        let closers = (0..k).map(|j| format!(")d{j}\"\n"));
        lines.chain(closers).collect::<String>() + "int tail;\n"
    }

    /// Fix round 13: more than [`LIVE_BOUND`] live states refuse every
    /// offset from the earliest to the latest of them until they collapse,
    /// and more than [`LIVE_CEILING`] the rest of the bytes, where the
    /// scan stops.
    #[test]
    fn live_states_past_the_bound_are_blind() {
        let lex = |k: usize| {
            let s = forks(k);
            let lexed = scan(s.as_bytes(), Reading::CXX, &[(0, s.len() as u64)], true);
            let tail = s.find("tail").unwrap() as u64;
            let read_tail = lexed.near.items.iter().any(|&(lo, _, _)| lo == tail);
            (s, lexed, read_tail)
        };
        let (_, lexed, read_tail) = lex(LIVE_BOUND - 1);
        assert!(lexed.blind.is_empty(), "{:?}", lexed.blind);
        assert!(read_tail);
        assert_eq!(lexed.directives.items.len(), 2 * (LIVE_BOUND - 1));

        let (s, lexed, read_tail) = lex(LIVE_BOUND);
        let last_directive = s.rfind("#include").unwrap();
        let closers = s.find(")d0").unwrap();
        let tail = s.find("tail").unwrap();
        assert_eq!(lexed.blind.len(), 1, "{:?}", lexed.blind);
        let (lo, hi) = lexed.blind[0];
        assert!(lo as usize > last_directive && (lo as usize) < closers, "{lo} {s:?}");
        assert!(hi as usize >= closers && (hi as usize) < tail, "{hi} {s:?}");
        assert!(read_tail, "the scan goes on once the states collapse");

        let (s, lexed, read_tail) = lex(LIVE_CEILING);
        assert_eq!(lexed.blind.last().map(|b| b.1), Some(s.len() as u64));
        assert!(!read_tail, "the scan stops past the ceiling");
    }

    /// Fix round 13 (re-check m, SF-m1): a scan of [`header_name_end`]
    /// shared through its memo ends every header name where a scan of its
    /// own does, over every string of up to six bytes of an alphabet that
    /// holds `<`, `>`, escapes, line endings and the `??/` trigraph, in
    /// both orders.
    #[test]
    fn header_name_scans_are_shared_soundly() {
        let alphabet = b"<>\\a\n?/";
        let mut buf = Vec::new();
        for len in 1..=6u32 {
            for code in 0..alphabet.len().pow(len) {
                buf.clear();
                let mut c = code;
                for _ in 0..len {
                    buf.push(alphabet[c % alphabet.len()]);
                    c /= alphabet.len();
                }
                let lts: Vec<usize> = (0..buf.len()).filter(|&i| buf[i] == b'<').collect();
                for trigraphs in [false, true] {
                    let rd = Reading { trigraphs, ..Reading::CXX };
                    let fresh: Vec<_> =
                        lts.iter().map(|&i| header_name_end(&buf, i, rd, &mut None)).collect();
                    let mut memo = None;
                    let up: Vec<_> =
                        lts.iter().map(|&i| header_name_end(&buf, i, rd, &mut memo)).collect();
                    let mut memo = None;
                    let mut down: Vec<_> = lts
                        .iter()
                        .rev()
                        .map(|&i| header_name_end(&buf, i, rd, &mut memo))
                        .collect();
                    down.reverse();
                    assert_eq!(up, fresh, "{buf:?} {trigraphs}");
                    assert_eq!(down, fresh, "{buf:?} {trigraphs}");
                }
            }
        }
    }

    /// Fix round 13: whether a line starts at a state's position is part
    /// of the state. In `#if 1 </*>`, the punctuator way opens a comment to
    /// the `*/` two lines down, and the header-name way reads a raw string
    /// from the next line to `)x"`, then `*` and `/`. Both stand after
    /// `/*)x"*/` on the fourth line, one at a line start (after a comment)
    /// and one not, and only the first reads the `#define` after it as a
    /// directive. Clang takes the punctuator way here (`#if` reads no
    /// header name), so merging the two drops its directive.
    #[test]
    fn a_line_start_is_part_of_a_state() {
        let s = "#if 1 </*>\nR\"x(\n*/ 2\n/*)x\"*/ #define Z 1\nint tail;\n";
        let lexed = scan(s.as_bytes(), Reading::CXX, &[(0, s.len() as u64)], true);
        let define = s.find("#define").unwrap() as u64;
        let tail = s.find("int tail").unwrap() as u64;
        let starts: Vec<u64> = lexed.directives.items.iter().map(|d| d.0).collect();
        assert_eq!(starts, [0, 0, define], "{:?}", lexed.directives.items);
        assert!(lexed.near.items.iter().any(|&(lo, _, _)| lo == define), "the token reading");
        assert!(lexed.near.items.iter().any(|&(lo, _, _)| lo == tail));
    }
}
