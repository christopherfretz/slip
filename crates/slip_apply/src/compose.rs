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
use slip_model::landings::{Layout, POST_MAX};
use slip_model::overlay::OverlaySpan;

use crate::ApplyError;
use crate::Files;
use crate::build::read_checked;

/// Spelled text that landed: `[lo, hi)` in the bytes it is part of, and its key.
pub(crate) type Landing = (u64, u64, KeyId);

/// An expansion, or the text of a range: its bytes and (when insertions are
/// present) its landings, ascending.
#[derive(Debug, Default)]
pub(crate) struct Expansion {
    pub bytes: Vec<u8>,
    pub spells: Vec<Landing>,
    /// When an expansion begins with an insertion (no `\n` and no non-whitespace
    /// byte before that first insertion in the expansion buffer), `(eol, split)`
    /// where `eol` is the line ending to prepend if spliced onto a line that
    /// already has code (or follows a backslash-newline splice), and `split` is
    /// the byte offset in `bytes` immediately after the leading insertion batch
    /// where any displaced leading `[ \t]*` from the enclosing line is restored.
    pub leading_insert: Option<(&'static [u8], usize)>,
}

/// Returns `true` when the line beginning at `line_start` is a continuation of
/// the preceding physical line via a C/C++ backslash-newline splice (`\\\n` or
/// `\\\r\n`).
fn preceded_by_line_splice(bytes: &[u8], line_start: usize) -> bool {
    if line_start == 0 {
        return false;
    }
    let mut prev = line_start - 1;
    if prev > 0 && bytes[prev - 1] == b'\r' {
        prev -= 1;
    }
    prev > 0 && bytes[prev - 1] == b'\\'
}

impl Expansion {
    fn push_bytes(&mut self, slice: &[u8], limit: u64, path: &[u8]) -> Result<(), ApplyError> {
        if (self.bytes.len() as u64).saturating_add(slice.len() as u64) > limit {
            return Err(ApplyError::TooLarge(path.to_vec()));
        }
        self.bytes.extend_from_slice(slice);
        Ok(())
    }

    fn append(
        &mut self,
        other: &Expansion,
        in_expansion: bool,
        limit: u64,
        path: &[u8],
    ) -> Result<usize, ApplyError> {
        let mut pending_ws = Vec::new();
        let mut split = 0usize;
        if let Some((eol, other_split)) = other.leading_insert {
            let line_start = self.bytes.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
            let tail = &self.bytes[line_start..];
            let at_bol = tail.is_empty();
            let only_ws_no_spell = !at_bol
                && tail.iter().all(|&b| b == b' ' || b == b'\t')
                && self.spells.last().is_none_or(|s| s.1 <= line_start as u64);
            let spliced = preceded_by_line_splice(&self.bytes, line_start);
            if only_ws_no_spell {
                pending_ws = self.bytes.split_off(line_start);
                split = other_split;
            }
            let started_after_code = !at_bol && !only_ws_no_spell;
            if spliced || started_after_code {
                self.push_bytes(eol, limit, path)?;
            }
            if in_expansion && !started_after_code {
                if !spliced && line_start == 0 {
                    debug_assert!(self.bytes.is_empty());
                    self.leading_insert.get_or_insert((eol, other_split));
                } else if let Some((prev_eol, prev_split)) = self.leading_insert
                    && prev_split == line_start
                {
                    self.leading_insert = Some((prev_eol, self.bytes.len() + other_split));
                }
            }
        }
        let ws_len = pending_ws.len();
        if (self.bytes.len() as u64)
            .saturating_add(other.bytes.len() as u64)
            .saturating_add(ws_len as u64)
            > limit
        {
            return Err(ApplyError::TooLarge(path.to_vec()));
        }
        if pending_ws.is_empty() {
            if !other.spells.is_empty() {
                let shift = self.bytes.len() as u64;
                self.spells
                    .extend(other.spells.iter().map(|&(lo, hi, k)| (lo + shift, hi + shift, k)));
            }
            self.bytes.extend_from_slice(&other.bytes);
        } else {
            let shift1 = self.bytes.len() as u64;
            let shift2 = shift1 + ws_len as u64;
            let split_u64 = split as u64;
            if !other.spells.is_empty() {
                self.spells.extend(other.spells.iter().map(|&(lo, hi, k)| {
                    debug_assert!(hi <= split_u64 || lo >= split_u64);
                    let shift = if hi <= split_u64 { shift1 } else { shift2 };
                    (lo + shift, hi + shift, k)
                }));
            }
            self.bytes.extend_from_slice(&other.bytes[..split]);
            self.bytes.extend_from_slice(&pending_ws);
            self.bytes.extend_from_slice(&other.bytes[split..]);
        }
        Ok(ws_len)
    }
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
        let mut spans = Vec::new();
        self.text(
            &mut post,
            &bytes[&f],
            roots,
            root_ins,
            (0, size),
            false,
            path,
            Some(&mut spans),
        )?;
        debug_assert!(
            needed.iter().all(|&e| self.expansions[e].is_none()),
            "every expansion was used"
        );
        debug_assert!(
            spans_match_bytes(&bytes[&f], &post.bytes, &spans),
            "compose emitted OVLY v2 spans that do not match pre/post bytes"
        );
        Ok((post.bytes, post.spells, spans))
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
                        true,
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
    /// `carried_ins` written on a line of its own in `(side, rank)` order
    /// (`after` before `before`) with its bound token's indentation.
    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        out: &mut Expansion,
        file: &[u8],
        carried: &[usize],
        carried_ins: &[usize],
        (lo, hi): (u64, u64),
        in_expansion: bool,
        path: &[u8],
        mut spans: Option<&mut Vec<OverlaySpan>>,
    ) -> Result<(), ApplyError> {
        let lay = self.lay;
        let limit = self.post_max;
        let mut at = lo;
        let mut ins_i = 0;
        for &m in carried {
            let edit = lay.edit(m);
            while ins_i < carried_ins.len() {
                let pos = lay.insert_edit(carried_ins[ins_i]).at.clamp(lo, hi);
                if pos > edit.lo {
                    break;
                }
                out.push_bytes(&file[at as usize..pos as usize], limit, path)?;
                at = pos;
                let end = ins_i
                    + carried_ins[ins_i..]
                        .iter()
                        .take_while(|&&node| lay.insert_edit(node).at.clamp(lo, hi) == pos)
                        .count();
                let next_byte = if pos < edit.lo {
                    file.get(pos as usize).copied()
                } else {
                    self.expansions[m]
                        .as_ref()
                        .and_then(|x| x.bytes.first().copied())
                        .or_else(|| file.get(edit.hi as usize).copied())
                };
                let post_before = out.bytes.len() as u64;
                let ws = self.emit_insertions(
                    out,
                    file,
                    &carried_ins[ins_i..end],
                    next_byte,
                    in_expansion,
                    path,
                )? as u64;
                let post_after = out.bytes.len() as u64;
                if let Some(spans) = spans.as_deref_mut() {
                    record_insert_span(spans, pos, post_before, post_after, ws);
                }
                ins_i = end;
            }
            out.push_bytes(&file[at as usize..edit.lo as usize], limit, path)?;
            let x = self.expansions[m]
                .as_ref()
                .unwrap_or_else(|| unreachable!("edit {m} is expanded before it is used"));
            let post_before = out.bytes.len() as u64;
            let ws = out.append(x, in_expansion, limit, path)? as u64;
            let post_after = out.bytes.len() as u64;
            if let Some(spans) = spans.as_deref_mut() {
                record_replace_span(spans, edit.lo, edit.hi, post_before, post_after, ws);
            }
            self.uses[m] -= 1;
            if self.uses[m] == 0 {
                self.expansions[m] = None;
            }
            at = edit.hi;
        }
        while ins_i < carried_ins.len() {
            let pos = lay.insert_edit(carried_ins[ins_i]).at.clamp(lo, hi);
            out.push_bytes(&file[at as usize..pos as usize], limit, path)?;
            at = pos;
            let end = ins_i
                + carried_ins[ins_i..]
                    .iter()
                    .take_while(|&&node| lay.insert_edit(node).at.clamp(lo, hi) == pos)
                    .count();
            let next_byte = if pos < hi { file.get(pos as usize).copied() } else { None };
            let post_before = out.bytes.len() as u64;
            let ws = self.emit_insertions(
                out,
                file,
                &carried_ins[ins_i..end],
                next_byte,
                in_expansion,
                path,
            )? as u64;
            let post_after = out.bytes.len() as u64;
            if let Some(spans) = spans.as_deref_mut() {
                record_insert_span(spans, pos, post_before, post_after, ws);
            }
            ins_i = end;
        }
        out.push_bytes(&file[at as usize..hi as usize], limit, path)
    }

    /// Emits a non-empty batch of insertions landing at one offset, already
    /// sorted by `(side, rank)` (`After` before `Before`), each on a line of
    /// its own with the indentation of the line of its bound token.
    /// Returns the length of any leading `[ \t]*` whitespace moved across the
    /// insertion batch.
    fn emit_insertions(
        &mut self,
        out: &mut Expansion,
        file: &[u8],
        batch: &[usize],
        next_byte: Option<u8>,
        in_expansion: bool,
        path: &[u8],
    ) -> Result<usize, ApplyError> {
        let lay = self.lay;
        let limit = self.post_max;
        let line_start = out.bytes.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        let tail = &out.bytes[line_start..];
        let at_bol = tail.is_empty();
        let only_ws_no_spell = !at_bol
            && tail.iter().all(|&b| b == b' ' || b == b'\t')
            && out.spells.last().is_none_or(|s| s.1 <= line_start as u64);
        let spliced = preceded_by_line_splice(&out.bytes, line_start);

        let pending_ws =
            if only_ws_no_spell { out.bytes.split_off(line_start) } else { Vec::new() };
        let ws_len = pending_ws.len();
        let started_after_code = !at_bol && !only_ws_no_spell;
        let need_leading_eol = spliced || started_after_code;
        let (_, first_eol) = indent_and_eol(file, lay.insert_edit(batch[0]).token.lo);
        let prev_leading_eol = out.leading_insert.map(|(e, _)| e);
        let extend_leading = in_expansion
            && !started_after_code
            && ((!spliced && line_start == 0)
                || out.leading_insert.is_some_and(|(_, s)| s == line_start));
        if need_leading_eol {
            out.push_bytes(first_eol, limit, path)?;
        }

        for (idx, &node) in batch.iter().enumerate() {
            let ie = lay.insert_edit(node);
            let (indent, eol) = indent_and_eol(file, ie.token.lo);
            if idx > 0 && preceded_by_line_splice(&out.bytes, out.bytes.len()) {
                out.push_bytes(eol, limit, path)?;
            }
            out.push_bytes(indent, limit, path)?;
            let x = self.expansions[node]
                .as_ref()
                .unwrap_or_else(|| unreachable!("insertion {node} is expanded before it is used"));
            let _ = out.append(x, in_expansion, limit, path)?;
            self.uses[node] -= 1;
            if self.uses[node] == 0 {
                self.expansions[node] = None;
            }
            let is_last = idx + 1 == batch.len();
            if !is_last || !started_after_code || !matches!(next_byte, Some(b'\n' | b'\r')) {
                out.push_bytes(eol, limit, path)?;
            }
        }
        if extend_leading {
            // An expansion buffer starts empty, so `at_bol` inside it does not
            // know whether the outer post-image is at beginning of line.
            // Remember (or extend) the line ending and the end of the leading
            // insertion prefix so `Expansion::append` breaks the line after
            // code/splice and restores any displaced leading indentation after
            // the entire leading insertion block.
            out.leading_insert = Some((prev_leading_eol.unwrap_or(first_eol), out.bytes.len()));
        }
        if !pending_ws.is_empty() {
            out.push_bytes(&pending_ws, limit, path)?;
        }
        Ok(ws_len)
    }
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

fn record_replace_span(
    spans: &mut Vec<OverlaySpan>,
    pre_lo: u64,
    pre_hi: u64,
    post_before: u64,
    post_after: u64,
    ws: u64,
) {
    let can_shift = pre_lo >= ws
        && post_before >= ws
        && spans.last().is_none_or(|p| p.pre_hi <= pre_lo - ws && p.post_hi <= post_before - ws);
    if can_shift {
        push_span(
            spans,
            OverlaySpan {
                pre_lo: pre_lo - ws,
                pre_hi,
                post_lo: post_before - ws,
                post_hi: post_after,
            },
        );
    } else if let Some(prev) = spans.last_mut() {
        prev.pre_hi = prev.pre_hi.max(pre_hi);
        prev.post_hi = prev.post_hi.max(post_after);
    } else {
        push_span(spans, OverlaySpan { pre_lo, pre_hi, post_lo: post_before, post_hi: post_after });
    }
}

fn record_insert_span(
    spans: &mut Vec<OverlaySpan>,
    pos: u64,
    post_before: u64,
    post_after: u64,
    ws: u64,
) {
    let can_shift = pos >= ws
        && post_before >= ws
        && post_after >= ws
        && spans.last().is_none_or(|p| p.pre_hi <= pos - ws && p.post_hi <= post_before - ws);
    if can_shift {
        push_span(
            spans,
            OverlaySpan {
                pre_lo: pos - ws,
                pre_hi: pos - ws,
                post_lo: post_before - ws,
                post_hi: post_after - ws,
            },
        );
    } else if let Some(prev) = spans.last_mut() {
        prev.pre_hi = prev.pre_hi.max(pos);
        prev.post_hi = prev.post_hi.max(post_after);
    } else {
        push_span(
            spans,
            OverlaySpan { pre_lo: pos, pre_hi: pos, post_lo: post_before, post_hi: post_after },
        );
    }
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
    let dirs = scan_directives(bytes);
    if dirs.is_empty() {
        return Ok(());
    }
    for (idx, ie) in ins_ed[lo..hi].iter().enumerate() {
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
/// literals, char literals and backslash-newline splices.
#[allow(clippy::too_many_lines, clippy::many_single_char_names)]
fn scan_directives(bytes: &[u8]) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    let n = bytes.len();
    let mut i = 0usize;
    let mut at_bol = true;

    let splice_len = |p: usize| -> usize {
        if p + 1 < n && bytes[p] == b'\\' {
            if bytes[p + 1] == b'\n' {
                return 2;
            }
            if p + 2 < n && bytes[p + 1] == b'\r' && bytes[p + 2] == b'\n' {
                return 3;
            }
        }
        0
    };

    while i < n {
        let sl = splice_len(i);
        if sl > 0 {
            i += sl;
            continue;
        }
        let b = bytes[i];
        if b == b'\n' {
            i += 1;
            at_bol = true;
            continue;
        }
        if matches!(b, b' ' | b'\t' | b'\r' | b'\x0b' | b'\x0c') {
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
                if bytes[i] == b'\n' {
                    i += 1;
                    at_bol = true;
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
                if bytes[i] == b'\n' {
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
                        } else if bytes[i] == b'\n' {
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
                } else if bytes[i] == b'\n' {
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
        };
        let lay = layout(&set).unwrap();
        let files = OneFile(pre.into_bytes());
        // Limit below formatted size (40 indent + 2 + 1 + 40 + 7 = 90) fails immediately.
        let mut work = Work::with_max(&lay, 60);
        assert!(matches!(work.post_image(0, &files), Err(ApplyError::TooLarge(_))));
    }
}
