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
#[derive(Debug, Default)]
pub(crate) struct Expansion {
    pub bytes: Vec<u8>,
    pub spells: Vec<Landing>,
    marks: Vec<(usize, Mark)>,
}

/// A line-structure mark at an offset of an expansion's bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    /// A run of insertions at one offset starts; the line ending of its
    /// first insertion's bound token's line.
    Open(&'static [u8]),
    /// An insertion of the run starts (its indentation follows).
    Item,
    /// That insertion ends; the line ending of its bound token's line.
    End(&'static [u8]),
    /// The run ends.
    Close,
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

    /// Appends `other`'s bytes, landings and marks, shifted.
    fn append(&mut self, other: &Expansion, limit: u64, path: &[u8]) -> Result<(), ApplyError> {
        if (self.bytes.len() as u64).saturating_add(other.bytes.len() as u64) > limit {
            return Err(ApplyError::TooLarge(path.to_vec()));
        }
        let shift = self.bytes.len();
        self.spells.extend(
            other.spells.iter().map(|&(lo, hi, k)| (lo + shift as u64, hi + shift as u64, k)),
        );
        self.marks.extend(other.marks.iter().map(|&(at, m)| (at + shift, m)));
        self.bytes.extend_from_slice(&other.bytes);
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
    /// The `[ \t]*` that ended the line before the run, written after it.
    pending_ws: Vec<u8>,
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
///   ending of the last one is left out when the run follows code and the
///   next byte is a line ending (it ends the line), unless its text leaves
///   a splice open.
///
/// Two runs with no byte between them (two copies meeting at one offset)
/// are one run. Landings move with their bytes; none lies in moved white
/// space.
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
            Mark::Open(eol) => {
                let line_start = out.bytes.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
                let keep = out.spells.last().map_or(0, |s| s.1 as usize).max(line_start);
                let mut ws = out.bytes.len();
                while ws > keep && matches!(out.bytes[ws - 1], b' ' | b'\t') {
                    ws -= 1;
                }
                let pending_ws = out.bytes.split_off(ws);
                let after_code = ws > line_start;
                if after_code {
                    out.push_bytes(eol, limit, path)?;
                }
                out.close_splices(eol, limit, path)?;
                runs.push(Run { after_code, pending_ws, eol: None });
            }
            Mark::Item => {
                let run = runs.last_mut().expect("an insertion is inside a run");
                if let Some(eol) = run.eol.take() {
                    out.push_bytes(eol, limit, path)?;
                    out.close_splices(eol, limit, path)?;
                }
            }
            Mark::End(eol) => {
                runs.last_mut().expect("an insertion is inside a run").eol = Some(eol);
            }
            Mark::Close => {
                if matches!(raw.marks.get(k), Some(&(a, Mark::Open(_))) if a == at) {
                    k += 1;
                    continue;
                }
                let run = runs.pop().expect("a run closes once");
                let eol = run.eol.expect("a run holds an insertion");
                let next_ends_line = matches!(raw.marks.get(k), Some(&(a, Mark::End(_))) if a == at)
                    || matches!(raw.bytes.get(at), Some(b'\n' | b'\r'));
                if !(run.after_code && next_ends_line && !splice_open(&out.bytes)) {
                    out.push_bytes(eol, limit, path)?;
                }
                out.close_splices(eol, limit, path)?;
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
    /// Files whose insertions have already passed the directive check.
    checked_directives: Vec<bool>,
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
        Work {
            lay,
            position,
            mark: vec![0; n],
            epoch: 0,
            uses: vec![0; n],
            expansions: (0..n).map(|_| None).collect(),
            checked_directives: vec![false; lay.set.files.len()],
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
            if !self.checked_directives[g] {
                check_file_directives(lay, g, &content)?;
                self.checked_directives[g] = true;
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
    /// and its expansion, between marks that [`settle`] reads.
    fn emit_insertions(
        &mut self,
        out: &mut Expansion,
        file: &[u8],
        batch: &[usize],
        path: &[u8],
    ) -> Result<(), ApplyError> {
        let lay = self.lay;
        let limit = self.post_max;
        let (_, first_eol) = indent_and_eol(file, lay.insert_edit(batch[0]).token.lo);
        out.mark(Mark::Open(first_eol));
        for &node in batch {
            let (indent, eol) = indent_and_eol(file, lay.insert_edit(node).token.lo);
            out.mark(Mark::Item);
            out.push_bytes(indent, limit, path)?;
            let x = self.expansions[node]
                .as_ref()
                .unwrap_or_else(|| unreachable!("insertion {node} is expanded before it is used"));
            out.append(x, limit, path)?;
            self.uses[node] -= 1;
            if self.uses[node] == 0 {
                self.expansions[node] = None;
            }
            out.mark(Mark::End(eol));
        }
        out.mark(Mark::Close);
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

/// Enforces WP-174 decision 4 for every insertion in file `file_idx`: no
/// preprocessing directive may lie between the insertion offset and its bound
/// token, nor may the insertion offset lie strictly inside a directive.
fn check_file_directives(
    lay: &Layout<'_>,
    file_idx: usize,
    bytes: &[u8],
) -> Result<(), ApplyError> {
    let f = file_idx as u64;
    let ins_ed = &lay.set.insertions.edits;
    let lo = ins_ed.partition_point(|ie| ie.file < f);
    let hi = ins_ed.partition_point(|ie| ie.file <= f);
    if lo == hi {
        return Ok(());
    }
    // Apply does not know whether trigraphs are on, so a directive under
    // either reading counts (`??/` then a line ending continues one only
    // when they are).
    let readings = [scan_directives(bytes, false), scan_directives(bytes, true)];
    for dirs in &readings {
        check_directives(dirs, lo, &ins_ed[lo..hi])?;
    }
    Ok(())
}

fn check_directives(dirs: &[(u64, u64)], lo: usize, ins: &[InsertEdit]) -> Result<(), ApplyError> {
    if dirs.is_empty() {
        return Ok(());
    }
    for (idx, ie) in ins.iter().enumerate() {
        let edit_idx = lo + idx;
        let (gap_lo, gap_hi) = match ie.side {
            Side::Before => (ie.at, ie.token.lo),
            Side::After => (ie.token.hi, ie.at),
        };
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

/// Scans `bytes` for C/C++ preprocessing directives, returning their sorted,
/// disjoint byte spans `[dir_lo, dir_hi)` (from `#` or `%:`, up to excluding
/// the terminating `\n`). Skips comments, string literals, raw string
/// literals, char literals and line splices: `\\` (or, with `trigraphs`,
/// `??/`), then `[ \t\f\v]*`, then `\n`, `\r\n` or `\r`, as Kiln and clang
/// read them. A lone `\r` ends a line, as in clang and Kiln; a directive
/// is taken to run to the next `\n`, which only widens it.
#[allow(clippy::too_many_lines, clippy::many_single_char_names)]
fn scan_directives(bytes: &[u8], trigraphs: bool) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    let n = bytes.len();
    let mut i = 0usize;
    let mut at_bol = true;

    let splice_len = |p: usize| -> usize {
        let after = if bytes[p] == b'\\' {
            p + 1
        } else if trigraphs && bytes[p..].starts_with(b"??/") {
            p + 3
        } else {
            return 0;
        };
        let mut q = after;
        while q < n && matches!(bytes[q], b' ' | b'\t' | 0x0b | 0x0c) {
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
    };

    while i < n {
        let sl = splice_len(i);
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
        if matches!(b, b' ' | b'\t' | b'\x0b' | b'\x0c') {
            i += 1;
            continue;
        }
        // Line comment.
        if b == b'/' && i + 1 < n && bytes[i + 1] == b'/' {
            i += 2;
            while i < n {
                let sl = splice_len(i);
                if sl > 0 {
                    i += sl;
                    continue;
                }
                if bytes[i] == b'\n' || bytes[i] == b'\r' {
                    break;
                }
                i += 1;
            }
            continue;
        }
        // Block comment.
        if b == b'/' && i + 1 < n && bytes[i + 1] == b'*' {
            i += 2;
            let mut saw_nl = false;
            while i < n {
                if bytes[i] == b'\n' || bytes[i] == b'\r' {
                    saw_nl = true;
                    i += 1;
                } else if bytes[i] == b'*' && i + 1 < n && bytes[i + 1] == b'/' {
                    i += 2;
                    break;
                } else {
                    i += 1;
                }
            }
            if saw_nl {
                at_bol = true;
            }
            continue;
        }
        // Directive at logical beginning of line: `#` or digraph `%:`.
        if at_bol && (b == b'#' || (b == b'%' && i + 1 < n && bytes[i + 1] == b':')) {
            let dir_lo = i;
            i += if b == b'#' { 1 } else { 2 };
            while i < n {
                let sl = splice_len(i);
                if sl > 0 {
                    i += sl;
                    continue;
                }
                let c = bytes[i];
                if c == b'\n' {
                    break;
                }
                if c == b'/' && i + 1 < n && bytes[i + 1] == b'/' {
                    i += 2;
                    while i < n {
                        let sl = splice_len(i);
                        if sl > 0 {
                            i += sl;
                            continue;
                        }
                        if bytes[i] == b'\n' {
                            break;
                        }
                        i += 1;
                    }
                    break;
                }
                if c == b'/' && i + 1 < n && bytes[i + 1] == b'*' {
                    i += 2;
                    while i < n {
                        if bytes[i] == b'*' && i + 1 < n && bytes[i + 1] == b'/' {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                    continue;
                }
                if c == b'"' || c == b'\'' {
                    let q = c;
                    i += 1;
                    while i < n {
                        let sl = splice_len(i);
                        if sl > 0 {
                            i += sl;
                            continue;
                        }
                        if bytes[i] == b'\\' && i + 1 < n {
                            i += 2;
                        } else if bytes[i] == q {
                            i += 1;
                            break;
                        } else if bytes[i] == b'\n' || bytes[i] == b'\r' {
                            break;
                        } else {
                            i += 1;
                        }
                    }
                    continue;
                }
                i += 1;
            }
            let dir_hi = i;
            out.push((dir_lo as u64, dir_hi as u64));
            if i < n && bytes[i] == b'\n' {
                i += 1;
            }
            at_bol = true;
            continue;
        }

        // Raw string literal `R"delim(...)delim"` (not preceded by an ident char
        // other than encoding prefixes u8/u/U/L).
        if b == b'R' && i + 1 < n && bytes[i + 1] == b'"' {
            let prev_ident = i > 0
                && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_')
                && !matches!(&bytes[..i], [.., b'u' | b'U' | b'L'] | [.., b'u', b'8']);
            if !prev_ident {
                let delim_start = i + 2;
                let mut d = delim_start;
                while d < n
                    && d - delim_start <= 16
                    && !matches!(
                        bytes[d],
                        b'(' | b')' | b'\\' | b' ' | b'\t' | b'\r' | b'\n' | b'\x0b' | b'\x0c'
                    )
                {
                    d += 1;
                }
                if d < n && bytes[d] == b'(' {
                    let delim = &bytes[delim_start..d];
                    i = d + 1;
                    while i < n {
                        if bytes[i] == b')'
                            && i + 1 + delim.len() < n
                            && &bytes[i + 1..i + 1 + delim.len()] == delim
                            && bytes[i + 1 + delim.len()] == b'"'
                        {
                            i += 2 + delim.len();
                            break;
                        }
                        i += 1;
                    }
                    at_bol = false;
                    continue;
                }
            }
        }

        // Normal string or char literal.
        if b == b'"' || b == b'\'' {
            let q = b;
            i += 1;
            while i < n {
                let sl = splice_len(i);
                if sl > 0 {
                    i += sl;
                    continue;
                }
                if bytes[i] == b'\\' && i + 1 < n {
                    i += 2;
                } else if bytes[i] == q {
                    i += 1;
                    break;
                } else if bytes[i] == b'\n' || bytes[i] == b'\r' {
                    break;
                } else {
                    i += 1;
                }
            }
            at_bol = false;
            continue;
        }

        at_bol = false;
        i += 1;
    }
    out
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
