//! G-str: stringised macro-argument site predicate (`m4-trusted-base-gaps.md`
//! §4.2, `spec/digest.md` §9; work package WP-188).
//!
//! Trusted base: admits a `StringLiteral` candidate as a string site (byte `2`,
//! marked content) iff all five conditions of §4.2 hold with KG1 & KG5
//! interims:
//!
//! 1. **Decayed:** the literal is the operand (through parentheses only) of an
//!    `ArrayToPointerDecay` written in the same stream (`decayed && by_value == 0`).
//! 2. **Origin:** ordinary `StringKind`, `pp.origin(sm, loc)` is
//!    `Origin::Made { exp: Some(e), kind: MadeKind::Stringize, .. }`,
//!    `pp.made(sm, loc)` has `arg` and `!va_opt` and `!invalid`, and `e` is not
//!    `REGROUPED`.
//! 3. **One token (KG1):** no concatenated second token (`end_loc` absent or
//!    equal to `loc`), and the literal's AST bytes equal `decode_string` of
//!    `pp.made_text(sm, loc)`.
//! 4. **Alignment (KG5):** with `t_1 … t_n` the tokens of `args(e)[arg]`
//!    (`n >= 1`) and `sp_j` the raw bytes at each token's spelling location,
//!    the literal's bytes are uniquely `sp_1 s_2 sp_2 … s_n sp_n` with each
//!    `s_j` empty or one ASCII space.
//! 5. **Edited tokens & run boundaries:** each `t_j` spelled in a real,
//!    un-recoded file matching a [`MarkableEdit`] whose range for `side`
//!    contains `t_j` completely is edited by it; a partly covered token fails
//!    closed; every maximal monotonic run of tokens edited by one edit must
//!    start at the edit's `lo` and end at its `hi`; at least one marked run.
//!
//! Claim kind 1 only in WP-188 (`uv 1, K` for a spelled obligation); kinds 2
//! and 3 come with WP-190.

use std::collections::HashMap;

use slip_kiln::kiln::ast::expr::StringKind;
use slip_kiln::kiln::ast::{Ast, ExprId, StringLitId};
use slip_kiln::kiln::lex::literal::{CodeUnits, LiteralOptions, decode_string};
use slip_kiln::kiln::lex::{Encoding, Interner, LexOptions, token_end};
use slip_kiln::kiln::pp::{ExpFlags, MadeKind, Origin, PpRecord};
use slip_kiln::kiln::source::{FileId, SourceManager};
use slip_model::Digest;
use slip_model::overlay::Overlay;
use slip_model::wire::Encoder;

use crate::relax::{MarkedPart, SiteDecision, StringSiteData};
use crate::tables::string_kind;

/// Which image of a verify comparison a relaxed walk is digesting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelaxSide {
    /// Step 4 pre-image walk: reads `MarkableEdit::pre_lo..pre_hi`.
    Pre,
    /// Step 1 post-image walk: reads `MarkableEdit::post_lo..post_hi`.
    Post,
}

/// One markable edit for G-str (`m4-trusted-base-gaps.md` §4.2; WP-188: claim
/// kind 1 — spelled obligations only).
///
/// Derived from an `OVLY` v2 [`Overlay`] when the declaration has a namespace
/// rule: a span with a non-empty pre range (`pre_lo < pre_hi`) whose post range
/// `[post_lo, post_hi)` is **exact**ly the range of one spelled obligation
/// `(file, lo, hi, key)`, and no second obligation at that range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkableEdit {
    /// Claim id: the obligation's index in `Overlay::spellings`.
    pub claim_id: u64,
    /// Subject path of the edited file.
    pub file: Vec<u8>,
    /// Pre-image byte range (`pre_lo < pre_hi`).
    pub pre_lo: u64,
    pub pre_hi: u64,
    /// Post-image byte range (`post_lo < post_hi`).
    pub post_lo: u64,
    pub post_hi: u64,
    /// Claim kind 1: the spelled obligation's pre-image entity key `K`.
    pub key: Digest,
}

impl MarkableEdit {
    /// Byte range `[lo, hi)` for `side`.
    pub const fn range(&self, side: RelaxSide) -> (u64, u64) {
        match side {
            RelaxSide::Pre => (self.pre_lo, self.pre_hi),
            RelaxSide::Post => (self.post_lo, self.post_hi),
        }
    }

    /// Encoded marker payload for claim kind 1: `uv 1, K`
    /// (`m4-trusted-base-gaps.md` §4.2).
    pub fn payload(&self) -> Vec<u8> {
        let mut e = Encoder::new();
        e.uv(1).digest(&self.key);
        e.into_bytes()
    }
}

/// Derives the G-str [`MarkableEdit`] list from an [`Overlay`] (claim kind 1
/// only, WP-188).
///
/// Returns an empty list for a version 1 overlay (`!overlay.has_spans()`).
/// Callers must pass an empty list whenever the declaration has no namespace
/// rule (`m4-trusted-base-gaps.md` §4.2, §5.1).
pub fn markable_edits_from_overlay(overlay: &Overlay) -> Vec<MarkableEdit> {
    if !overlay.has_spans() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (file_idx, file) in overlay.files.iter().enumerate() {
        let obs = overlay.obligations_of(file_idx);
        if obs.is_empty() {
            continue;
        }
        for span in &file.spans {
            // §4.2: non-empty pre range required (an insertion is not markable).
            if span.pre_lo >= span.pre_hi || span.post_lo >= span.post_hi {
                continue;
            }
            let mut matched: Option<(usize, Digest)> = None;
            let mut count = 0usize;
            for idx in obs.clone() {
                let ob = &overlay.spellings[idx];
                if ob.lo == span.post_lo && ob.hi == span.post_hi {
                    count += 1;
                    matched = Some((idx, ob.key));
                    if count > 1 {
                        break;
                    }
                }
            }
            if count == 1
                && let Some((idx, key)) = matched
            {
                out.push(MarkableEdit {
                    claim_id: idx as u64,
                    file: file.path.clone(),
                    pre_lo: span.pre_lo,
                    pre_hi: span.pre_hi,
                    post_lo: span.post_lo,
                    post_hi: span.post_hi,
                    key,
                });
            }
        }
    }
    out
}

/// One aligned argument token of `args(e)[arg]`.
struct AlignedTok<'a> {
    sp_bytes: &'a [u8],
    tok_lo: u32,
    tok_hi: u32,
    /// Index into `edits` if this token lies completely inside that markable
    /// edit's range for `side`; `None` if untouched by any markable edit.
    edited_by: Option<usize>,
}

/// Evaluates the G-str string-site predicate (§4.2 conditions 1–5) on a
/// `StringLiteral` candidate `expr`.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn eval_string_site(
    ast: &Ast,
    sm: &SourceManager,
    pp: &PpRecord,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    expr: ExprId,
    can_decay: bool,
    elem_type_digest: Option<Digest>,
    side: RelaxSide,
    edits: &[MarkableEdit],
) -> SiteDecision {
    if edits.is_empty() {
        return SiteDecision::NotSite;
    }

    let node = ast.exprs.get(expr);
    let loc = node.loc();

    // Condition 2 (origin): check Stringize origin first so ordinary non-macro
    // string literals stay `NotSite` without inflating `not_admitted`.
    let Origin::Made { exp: Some(e), kind: MadeKind::Stringize, .. } = pp.origin(sm, loc) else {
        return SiteDecision::NotSite;
    };

    // Condition 1: operand through parentheses only of ArrayToPointerDecay in
    // the same stream (`decayed && by_value == 0`).
    if !can_decay {
        return SiteDecision::NotAdmitted;
    }

    // Condition 2 (continued): ordinary kind, `made(loc)` has `arg` and is not
    // `va_opt` or `invalid`, and `e` is not `REGROUPED`.
    let Some(StringKind::Ordinary) = StringKind::from_u8(node.aux()) else {
        return SiteDecision::NotAdmitted;
    };
    let Some(lit_id) = StringLitId::try_new(node.a()) else {
        return SiteDecision::NotAdmitted;
    };
    let lit_bytes = ast.strings.get(lit_id).1;

    let Some(made) = pp.made(sm, loc) else {
        return SiteDecision::NotAdmitted;
    };
    if made.kind != MadeKind::Stringize || made.exp != Some(e) || made.va_opt || made.invalid {
        return SiteDecision::NotAdmitted;
    }
    let Some(arg_ix) = made.arg else {
        return SiteDecision::NotAdmitted;
    };
    if pp.flags(e).contains(ExpFlags::REGROUPED) {
        return SiteDecision::NotAdmitted;
    }

    // Element type digest (without array bound) must be available and determinate.
    let Some(elem_type_digest) = elem_type_digest else {
        return SiteDecision::NotAdmitted;
    };

    // Condition 3 (One token, KG1): no concatenated second token (catches even
    // `#x ""`), and decoded `made_text` equals the AST literal's bytes.
    if ast.exprs.end_loc(expr).is_some_and(|end| end != loc) {
        return SiteDecision::NotAdmitted;
    }
    let Some(made_text) = pp.made_text(sm, loc) else {
        return SiteDecision::NotAdmitted;
    };
    let decoded = decode_string(made_text, LiteralOptions::default());
    if decoded.has_error
        || decoded.had_error
        || decoded.encoding != Encoding::Ordinary
        || decoded.ud_suffix.is_some()
    {
        return SiteDecision::NotAdmitted;
    }
    let CodeUnits::U8(decoded_bytes) = decoded.units else {
        return SiteDecision::NotAdmitted;
    };
    if decoded_bytes.as_slice() != lit_bytes {
        return SiteDecision::NotAdmitted;
    }

    // Condition 4 (Alignment, KG5): tokens of `args(e)[arg]` (`n >= 1`).
    let Some(arg) = pp.args(e).nth(arg_ix as usize) else {
        return SiteDecision::NotAdmitted;
    };
    let toks = arg.toks;
    if toks.is_empty() {
        return SiteDecision::NotAdmitted;
    }

    // Fresh local interner so lexing spelling locations has zero side effects
    // on `ast.interner`.
    let interner = Interner::new();
    let lex_opts = LexOptions::default();
    let mut paths: HashMap<FileId, Vec<u8>> = HashMap::new();
    let mut aligned: Vec<AlignedTok<'_>> = Vec::with_capacity(toks.len());

    for &tok_loc in toks {
        let sp_loc = sm.spelling_loc(tok_loc);
        let Some((file, lo)) = sm.offset_of(sp_loc) else {
            return SiteDecision::NotAdmitted;
        };
        let Some(end_loc) = token_end(sm, &interner, sp_loc, lex_opts) else {
            return SiteDecision::NotAdmitted;
        };
        let Some((end_file, hi)) = sm.offset_of(end_loc) else {
            return SiteDecision::NotAdmitted;
        };
        if end_file != file || lo >= hi {
            return SiteDecision::NotAdmitted;
        }
        let Some(sp_bytes) = sm.text(file).as_bytes().get(lo as usize..hi as usize) else {
            return SiteDecision::NotAdmitted;
        };
        // Uniqueness guard: no C++ pp-token begins with an ASCII space.
        if sp_bytes.is_empty() || sp_bytes[0] == b' ' {
            return SiteDecision::NotAdmitted;
        }

        // Condition 5 (Edited tokens): determine whether this token is covered
        // by a markable edit in a clean, non-scratch file.
        let mut edited_by: Option<usize> = None;
        if !sm.is_written_in_scratch_space(sp_loc) && sm.load_report(file).is_clean() {
            let path = paths.entry(file).or_insert_with(|| subject_path(file));
            if !path.is_empty() {
                let tok_lo_u64 = u64::from(lo);
                let tok_hi_u64 = u64::from(hi);
                for (m_idx, m) in edits.iter().enumerate() {
                    if m.file.as_slice() != path.as_slice() {
                        continue;
                    }
                    let (edit_lo, edit_hi) = m.range(side);
                    if tok_lo_u64 >= edit_lo && tok_hi_u64 <= edit_hi {
                        if edited_by.is_some() {
                            return SiteDecision::NotAdmitted;
                        }
                        edited_by = Some(m_idx);
                    } else if tok_lo_u64 < edit_hi && edit_lo < tok_hi_u64 {
                        // Partly covered token: fail closed (strict).
                        return SiteDecision::NotAdmitted;
                    }
                }
            }
        }

        aligned.push(AlignedTok { sp_bytes, tok_lo: lo, tok_hi: hi, edited_by });
    }

    // Condition 4 (continued): unique alignment of `lit_bytes` to
    // `sp_1 s_2 sp_2 … s_n sp_n` where each `s_j` is `""` or `" "`.
    let mut cursor = 0usize;
    let mut sep_before: Vec<bool> = Vec::with_capacity(aligned.len());
    for (j, tok) in aligned.iter().enumerate() {
        let sp = tok.sp_bytes;
        if j == 0 {
            if !lit_bytes.get(cursor..).is_some_and(|rest| rest.starts_with(sp)) {
                return SiteDecision::NotAdmitted;
            }
            sep_before.push(false);
            cursor += sp.len();
        } else if lit_bytes.get(cursor..).is_some_and(|rest| rest.starts_with(sp)) {
            sep_before.push(false);
            cursor += sp.len();
        } else if lit_bytes.get(cursor) == Some(&b' ')
            && lit_bytes.get(cursor + 1..).is_some_and(|rest| rest.starts_with(sp))
        {
            sep_before.push(true);
            cursor += 1 + sp.len();
        } else {
            return SiteDecision::NotAdmitted;
        }
    }
    if cursor != lit_bytes.len() {
        return SiteDecision::NotAdmitted;
    }

    // Condition 5 (continued): partition into unmarked stretches and marked
    // runs, verifying each marked run starts at `edit_lo` and ends at `edit_hi`.
    // Every separator `s_j` outside a marked run (between unmarked tokens,
    // immediately before or after a marked run, or between two adjacent marked
    // runs) is written as unmarked content so no byte outside the markable
    // spans is ever dropped (WA1/MF1).
    let mut parts: Vec<MarkedPart> = Vec::new();
    let mut marks: Vec<u64> = Vec::new();
    let mut unmarked: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i < aligned.len() {
        if let Some(m_idx) = aligned[i].edited_by {
            // Separator immediately before this marked run (either after an
            // unmarked token or between two adjacent marked runs).
            if sep_before[i] {
                unmarked.push(b' ');
            }
            if !unmarked.is_empty() {
                parts.push(MarkedPart::Unmarked(std::mem::take(&mut unmarked)));
            }
            let start = i;
            i += 1;
            // Stay in the same run while consecutive tokens belong to the
            // same edit and advance monotonically in file offsets (splits
            // repeated expansions like `DUP(legacy::f)` cleanly).
            while i < aligned.len()
                && aligned[i].edited_by == Some(m_idx)
                && aligned[i].tok_lo >= aligned[i - 1].tok_hi
            {
                i += 1;
            }
            let m = &edits[m_idx];
            let (edit_lo, edit_hi) = m.range(side);
            if u64::from(aligned[start].tok_lo) != edit_lo
                || u64::from(aligned[i - 1].tok_hi) != edit_hi
            {
                return SiteDecision::NotAdmitted;
            }
            parts.push(MarkedPart::Marked(m.payload()));
            marks.push(m.claim_id);
        } else {
            // Separator immediately before this unmarked token (either after
            // another unmarked token or immediately after a marked run).
            if sep_before[i] {
                unmarked.push(b' ');
            }
            unmarked.extend_from_slice(aligned[i].sp_bytes);
            i += 1;
        }
    }
    if !unmarked.is_empty() {
        parts.push(MarkedPart::Unmarked(unmarked));
    }

    // Require at least one marked run; untouched stringised literals stay strict.
    if marks.is_empty() {
        return SiteDecision::NotSite;
    }

    let kind_tag = u64::from(string_kind::row(&StringKind::Ordinary).tag);
    SiteDecision::String(StringSiteData { kind_tag, elem_type_digest, parts, marks })
}

/// Diagnostic counts from evaluating §4.2 conditions 2, 3 (KG1), and 4 (KG5)
/// over every `StringLiteral` AST node of a parsed unit (WP-188 STOP 1 / SF2).
#[doc(hidden)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kg5Counts {
    pub stringize_total: usize,
    pub cond2_fail: usize,
    pub cond3_fail: usize,
    pub empty_arg: usize,
    pub aligned_ok: usize,
    pub failures: Vec<(&'static str, String)>,
}

/// Evaluates §4.2 conditions 2, 3 (KG1), and 4 (KG5) on every `StringLiteral`
/// AST node of `unit` (used by the WP-188 KG5 corpus alignment test).
#[doc(hidden)]
#[allow(clippy::too_many_lines)]
pub fn kg5_alignment_counts(unit: &slip_kiln::Unit<'_>) -> Kg5Counts {
    use slip_kiln::kiln::ast::expr::ExprKind;

    let ast = unit.ast();
    let sm = unit.sm();
    let Some(pp) = unit.pp_record() else {
        return Kg5Counts::default();
    };
    let interner = Interner::new();
    let lex_opts = LexOptions::default();

    let mut out = Kg5Counts::default();
    for raw in 1..=ast.exprs.len() {
        let Ok(raw_u32) = u32::try_from(raw) else {
            break;
        };
        let expr = ExprId::new(raw_u32);
        let node = ast.exprs.get(expr);
        if node.kind() != ExprKind::StringLiteral {
            continue;
        }
        let loc = node.loc();
        let Origin::Made { exp: Some(e), kind: MadeKind::Stringize, .. } = pp.origin(sm, loc)
        else {
            continue;
        };
        out.stringize_total += 1;

        // Condition 2
        let Some(StringKind::Ordinary) = StringKind::from_u8(node.aux()) else {
            out.cond2_fail += 1;
            continue;
        };
        let Some(lit_id) = StringLitId::try_new(node.a()) else {
            out.cond2_fail += 1;
            continue;
        };
        let lit_bytes = ast.strings.get(lit_id).1;
        let lit_str = || String::from_utf8_lossy(lit_bytes).into_owned();
        let Some(made) = pp.made(sm, loc) else {
            out.cond2_fail += 1;
            continue;
        };
        if made.kind != MadeKind::Stringize || made.exp != Some(e) || made.va_opt || made.invalid {
            out.cond2_fail += 1;
            continue;
        }
        let Some(arg_ix) = made.arg else {
            out.cond2_fail += 1;
            continue;
        };
        if pp.flags(e).contains(ExpFlags::REGROUPED) {
            out.cond2_fail += 1;
            continue;
        }

        // Condition 3 (KG1)
        if ast.exprs.end_loc(expr).is_some_and(|end| end != loc) {
            out.cond3_fail += 1;
            continue;
        }
        let Some(made_text) = pp.made_text(sm, loc) else {
            out.cond3_fail += 1;
            continue;
        };
        let decoded = decode_string(made_text, LiteralOptions::default());
        if decoded.has_error
            || decoded.had_error
            || decoded.encoding != Encoding::Ordinary
            || decoded.ud_suffix.is_some()
        {
            out.cond3_fail += 1;
            continue;
        }
        let CodeUnits::U8(decoded_bytes) = decoded.units else {
            out.cond3_fail += 1;
            continue;
        };
        if decoded_bytes.as_slice() != lit_bytes {
            out.cond3_fail += 1;
            continue;
        }

        // Condition 4 (KG5)
        let Some(arg) = pp.args(e).nth(arg_ix as usize) else {
            out.failures.push(("missing_arg", lit_str()));
            continue;
        };
        if arg.toks.is_empty() {
            out.empty_arg += 1;
            continue;
        }

        let mut sp_list: Vec<&[u8]> = Vec::with_capacity(arg.toks.len());
        let mut tok_err: Option<&'static str> = None;
        for &tok_loc in arg.toks {
            let sp_loc = sm.spelling_loc(tok_loc);
            let Some((file, lo)) = sm.offset_of(sp_loc) else {
                tok_err = Some("no_offset");
                break;
            };
            let Some(end_loc) = token_end(sm, &interner, sp_loc, lex_opts) else {
                tok_err = Some("no_token_end");
                break;
            };
            let Some((end_file, hi)) = sm.offset_of(end_loc) else {
                tok_err = Some("no_end_offset");
                break;
            };
            if end_file != file || lo >= hi {
                tok_err = Some("bad_span");
                break;
            }
            let Some(sp_bytes) = sm.text(file).as_bytes().get(lo as usize..hi as usize) else {
                tok_err = Some("oob_bytes");
                break;
            };
            if sp_bytes.is_empty() || sp_bytes[0] == b' ' {
                tok_err = Some("leading_space_tok");
                break;
            }
            sp_list.push(sp_bytes);
        }
        if let Some(reason) = tok_err {
            out.failures.push((reason, lit_str()));
            continue;
        }

        let mut cursor = 0usize;
        let mut aligned = true;
        for (j, sp) in sp_list.iter().enumerate() {
            if j == 0 {
                if !lit_bytes.get(cursor..).is_some_and(|rest| rest.starts_with(sp)) {
                    aligned = false;
                    break;
                }
                cursor += sp.len();
            } else if lit_bytes.get(cursor..).is_some_and(|rest| rest.starts_with(sp)) {
                cursor += sp.len();
            } else if lit_bytes.get(cursor) == Some(&b' ')
                && lit_bytes.get(cursor + 1..).is_some_and(|rest| rest.starts_with(sp))
            {
                cursor += 1 + sp.len();
            } else {
                aligned = false;
                break;
            }
        }
        if !aligned || cursor != lit_bytes.len() {
            out.failures.push(("byte_mismatch", lit_str()));
        } else {
            out.aligned_ok += 1;
        }
    }

    out
}
