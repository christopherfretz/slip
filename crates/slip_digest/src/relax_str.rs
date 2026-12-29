//! G-str: stringised macro-argument site predicate (`m4-trusted-base-gaps.md`
//! §4.2, `spec/digest.md` §9; work package WP-188).
//!
//! Trusted base: admits a `StringLiteral` candidate as a string site (byte `2`,
//! marked content) iff all five conditions of §4.2 hold with KG1 & KG5
//! interims:
//!
//! 1. **Use:** a same-stream decay or an exact deferred-pattern proof from
//!    Kiln, in either case outside a by-value context.
//! 2. **Origin:** ordinary `StringKind`; following zero or more plain
//!    `Origin::Arg` hops (each with `ParamUse::Plain` and not `REGROUPED`,
//!    bounded and cycle-checked) reaches
//!    `Origin::Made { exp: Some(e), kind: MadeKind::Stringize, .. }` at
//!    `made_loc`; `pp.made(sm, made_loc)` has `arg` and `!va_opt` and
//!    `!invalid`, and `e` is not `REGROUPED`.
//! 3. **Literal pieces:** Kiln records the location of every token of the
//!    literal. Exactly one of them is stringized. Its decoded bytes and the
//!    surrounding ordinary pieces must reconstruct the complete AST value.
//! 4. **Alignment:** the generated piece must contain exactly the argument
//!    tokens and their separators from Kiln's stringization record.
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
use slip_kiln::kiln::ast::{Ast, ExprId, NsCounterfactual, StringLitId};
use slip_kiln::kiln::lex::literal::{CodeUnits, LiteralOptions, decode_string};
use slip_kiln::kiln::lex::{Encoding, Interner, LexOptions, token_end};
use slip_kiln::kiln::pp::{ExpFlags, ExpIx, MadeKind, Origin, ParamUse, PpRecord};
use slip_kiln::kiln::requal::{RequalSession, StringizedKind, stringized_literal_holders};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};
use slip_model::Digest;
use slip_model::overlay::Overlay;
use slip_model::relaxed::Gap;
use slip_model::wire::Encoder;

use crate::relax::{MarkedPart, SiteDecision, SiteKind, StringSiteData};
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
/// Derived from an `OVLY` v2 [`Overlay`], with or without a namespace rule
/// (WP-285): a span with a non-empty pre range (`pre_lo < pre_hi`) whose post range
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
/// The caller contract (`m4-trusted-base-gaps.md` §4.2, §5.1; WP-285): the
/// list is the same whatever the rules. Without a namespace rule the caller
/// also requires each claim's range to be exactly one name on both sides
/// (`spelling::exact_name_claims`); failed attempts are decided with or
/// without one (WP-289).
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

/// Maximum number of plain `Origin::Arg` hops followed when tracing a
/// stringised token back to its `MadeKind::Stringize` origin.
const MAX_ARG_HOPS: usize = 256;

/// Walks zero or more plain `Origin::Arg` hops from `loc` back to the
/// `Origin::Made { exp: Some(e), kind: MadeKind::Stringize, .. }` token that
/// made it (SF-a: real gtest `EXPECT_EQ` / `EXPECT_TRUE` pass `#arg` through
/// `GTEST_ASSERT_` / `GTEST_TEST_BOOLEAN_` / `GTEST_NONFATAL_FAILURE_` /
/// `GTEST_MESSAGE_`).
///
/// Fails closed (`None`) on any non-`Arg` hop (including `MadeKind::Paste`,
/// `Origin::Body`, `Origin::File`, `Origin::Imported`, `Origin::Unknown`), on
/// any `Arg` hop whose parameter use is not `ParamUse::Plain` (such as a
/// placemarker paste `a ## b` with empty `b`), on any `REGROUPED` hop
/// expansion, on any cycle, or if the chain exceeds `MAX_ARG_HOPS`.
fn resolve_stringize_origin(sm: &SourceManager, pp: &PpRecord, loc: Loc) -> Option<(Loc, ExpIx)> {
    let mut cur = loc;
    let mut visited: Vec<Loc> = Vec::new();
    for _ in 0..=MAX_ARG_HOPS {
        match pp.origin(sm, cur) {
            Origin::Made { exp: Some(e), kind: MadeKind::Stringize, .. } => {
                return Some((cur, e));
            }
            Origin::Arg { exp, arg, use_tok, from, .. } => {
                if pp.flags(exp).contains(ExpFlags::REGROUPED) {
                    return None;
                }
                let def = pp.exp(exp).def;
                let plain = pp
                    .param_uses(def, arg as usize)
                    .iter()
                    .any(|u| u.tok == use_tok && u.kind == ParamUse::Plain);
                if !plain {
                    return None;
                }
                if from == cur || visited.contains(&from) {
                    return None;
                }
                visited.push(cur);
                cur = from;
            }
            _ => return None,
        }
    }
    None
}

/// One aligned argument token of `args(e)[arg]` produced by conditions 2–4.
struct RawAlignedTok<'a> {
    sp_loc: Loc,
    file: FileId,
    tok_lo: u32,
    tok_hi: u32,
    sp_bytes: &'a [u8],
    sep_before: bool,
}

struct AlignedLiteral<'a> {
    prefix: Vec<u8>,
    argument: Vec<RawAlignedTok<'a>>,
    suffix: Vec<u8>,
}

/// Outcome of evaluating §4.2 conditions 2, 3 (KG1), and 4 (KG5) on one
/// `StringLiteral` AST node. Shared by both [`eval_string_site`] and
/// [`kg5_alignment_counts`] (SF-c: single source of truth).
enum AlignOutcome<'a> {
    /// Not a stringised macro-argument literal (origin did not resolve to
    /// `Origin::Made { exp: Some(_), kind: MadeKind::Stringize, .. }` through
    /// zero or more plain `Origin::Arg` hops).
    NotStringize,
    /// Failed condition 2 (non-ordinary kind, missing/invalid/`va_opt` made
    /// token, missing `arg`, or `REGROUPED` expansion).
    Cond2Fail,
    /// Failed condition 3 (multiple stringized pieces, unrecognized
    /// adjacent pieces, or the decoded tokens do not match the AST value).
    Cond3Fail,
    /// Condition 4: the stringised argument has zero tokens (`S()`).
    EmptyArg,
    /// Failed condition 4 (KG5) with a diagnostic reason and lossy literal text.
    AlignFail(&'static str, String),
    /// Conditions 2–4 succeeded with the uniquely aligned argument tokens.
    Aligned(AlignedLiteral<'a>),
}

/// Evaluates §4.2 conditions 2, 3 (KG1), and 4 (KG5) on a `StringLiteral`
/// expression `expr`.
///
/// When `interner` is `None`, a fresh local [`Interner`] is created lazily
/// only if condition 4 is reached, so non-stringised literals allocate nothing
/// and `ast.interner` is never mutated.
#[allow(clippy::too_many_lines)]
fn align_stringize_literal<'a>(
    ast: &'a Ast,
    sm: &'a SourceManager,
    pp: &PpRecord,
    expr: ExprId,
    interner: Option<&Interner>,
    lex_opts: LexOptions,
) -> AlignOutcome<'a> {
    let node = ast.exprs.get(expr);
    let mut stringized = ast.string_token_locs(expr).enumerate().filter_map(|(i, loc)| {
        resolve_stringize_origin(sm, pp, loc).map(|(made, exp)| (i, made, exp))
    });
    let Some((piece, made_loc, e)) = stringized.next() else {
        return AlignOutcome::NotStringize;
    };
    if stringized.next().is_some() {
        return AlignOutcome::Cond3Fail;
    }

    // Condition 2 (continued): ordinary kind, `made(made_loc)` has `arg` and is
    // not `va_opt` or `invalid`, and `e` is not `REGROUPED`.
    let Some(StringKind::Ordinary) = StringKind::from_u8(node.aux()) else {
        return AlignOutcome::Cond2Fail;
    };
    let Some(lit_id) = StringLitId::try_new(node.a()) else {
        return AlignOutcome::Cond2Fail;
    };
    let lit_bytes = ast.strings.get(lit_id).1;
    let lit_str = || String::from_utf8_lossy(lit_bytes).into_owned();

    let Some(made) = pp.made(sm, made_loc) else {
        return AlignOutcome::Cond2Fail;
    };
    if made.kind != MadeKind::Stringize || made.exp != Some(e) || made.va_opt || made.invalid {
        return AlignOutcome::Cond2Fail;
    }
    if made.arg.is_none() || pp.flags(e).contains(ExpFlags::REGROUPED) {
        return AlignOutcome::Cond2Fail;
    }

    let Some(piece_bytes) = pp.made_text(sm, made_loc).and_then(decode_ordinary_piece) else {
        return AlignOutcome::Cond3Fail;
    };
    let Some(toks) = pp.stringized_tokens(sm, made_loc) else {
        return AlignOutcome::AlignFail("missing_arg", lit_str());
    };
    if toks.len() == 0 {
        return AlignOutcome::EmptyArg;
    }

    let local_interner;
    let interner = if let Some(i) = interner {
        i
    } else {
        local_interner = Interner::new();
        &local_interner
    };

    let mut prefix = Vec::new();
    let mut suffix = Vec::new();
    for (index, loc) in ast.string_token_locs(expr).enumerate() {
        if index == piece {
            continue;
        }
        let Some((_, _, bytes)) = spelling_token(sm, interner, loc, lex_opts) else {
            return AlignOutcome::Cond3Fail;
        };
        let Some(decoded) = std::str::from_utf8(bytes).ok().and_then(decode_ordinary_piece) else {
            return AlignOutcome::Cond3Fail;
        };
        if index < piece {
            prefix.extend_from_slice(&decoded);
        } else {
            suffix.extend_from_slice(&decoded);
        }
    }
    if lit_bytes
        .strip_prefix(prefix.as_slice())
        .and_then(|rest| rest.strip_suffix(suffix.as_slice()))
        != Some(piece_bytes.as_slice())
    {
        return AlignOutcome::Cond3Fail;
    }

    let mut raw = Vec::with_capacity(toks.len());
    let mut cursor = 0;
    for (loc, sep_before) in toks {
        let sp_loc = sm.spelling_loc(loc);
        let Some((file, (lo, hi), sp_bytes)) = spelling_token(sm, interner, loc, lex_opts) else {
            return AlignOutcome::AlignFail("no_token_spelling", lit_str());
        };
        if sep_before {
            if piece_bytes.get(cursor) != Some(&b' ') {
                return AlignOutcome::AlignFail("byte_mismatch", lit_str());
            }
            cursor += 1;
        }
        if !piece_bytes.get(cursor..).is_some_and(|rest| rest.starts_with(sp_bytes)) {
            return AlignOutcome::AlignFail("byte_mismatch", lit_str());
        }
        cursor += sp_bytes.len();
        raw.push(RawAlignedTok { sp_loc, file, tok_lo: lo, tok_hi: hi, sp_bytes, sep_before });
    }
    if cursor != piece_bytes.len() {
        return AlignOutcome::AlignFail("byte_mismatch", lit_str());
    }

    AlignOutcome::Aligned(AlignedLiteral { prefix, argument: raw, suffix })
}

fn spelling_token<'a>(
    sm: &'a SourceManager,
    interner: &Interner,
    loc: Loc,
    lex_opts: LexOptions,
) -> Option<(FileId, (u32, u32), &'a [u8])> {
    let loc = sm.spelling_loc(loc);
    let (file, lo) = sm.offset_of(loc)?;
    let end = token_end(sm, interner, loc, lex_opts)?;
    let (end_file, hi) = sm.offset_of(end)?;
    if lo >= hi || file != end_file {
        return None;
    }
    let bytes = sm.text(file).as_bytes().get(lo as usize..hi as usize)?;
    Some((file, (lo, hi), bytes))
}

fn decode_ordinary_piece(text: &str) -> Option<Vec<u8>> {
    let decoded = decode_string(text, LiteralOptions::default());
    if decoded.has_error
        || decoded.had_error
        || decoded.encoding != Encoding::Ordinary
        || decoded.ud_suffix.is_some()
    {
        return None;
    }
    let CodeUnits::U8(bytes) = decoded.units else { return None };
    Some(bytes)
}

/// One aligned argument token of `args(e)[arg]` annotated with Condition 5
/// edit membership.
struct AlignedTok<'a> {
    sp_bytes: &'a [u8],
    tok_lo: u32,
    tok_hi: u32,
    sep_before: bool,
    /// Index into `edits` if this token lies completely inside that markable
    /// edit's range for `side`; `None` if untouched by any markable edit.
    edited_by: Option<usize>,
}

type HolderQuery<'a> = Box<dyn Fn(ExprId) -> Option<SiteKind> + 'a>;

/// One lazy Kiln index per image. An `ExprId` shared with a specialization
/// must be queried in this AST, never matched to another image by position.
// Keep the session behind its query so that a shorter borrow of the walk
// does not also shorten the invariant lifetime of Kiln's internal cache.
#[derive(Default)]
pub(crate) struct Holders<'a>(Option<HolderQuery<'a>>);

impl<'a> Holders<'a> {
    pub(crate) fn deferred(
        &mut self,
        ast: &'a Ast,
        sm: &'a SourceManager,
        pp: &'a PpRecord,
        expr: ExprId,
    ) -> Option<SiteKind> {
        let query = self.0.get_or_insert_with(|| {
            let session = RequalSession::new(ast, sm, pp, &NsCounterfactual::NONE);
            Box::new(move |expr| deferred_use(&session, expr))
        });
        query(expr)
    }
}

fn deferred_use(session: &RequalSession<'_, '_>, expr: ExprId) -> Option<SiteKind> {
    let proof = stringized_literal_holders(session, expr);
    // Kiln's aggregate Deferred requires a pattern and excludes every
    // Unknown or LengthObserved holder, including direct lambda bodies.
    if !proof.exact || proof.holders.is_empty() || proof.verdict != StringizedKind::Deferred {
        return None;
    }
    Some(if proof.holders.iter().any(|h| h.kind == StringizedKind::Decays) {
        SiteKind::DeferredString
    } else {
        SiteKind::UnwitnessedString
    })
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
    prove_use: impl FnOnce() -> Option<SiteKind>,
    elem_type_digest: Option<Digest>,
    side: RelaxSide,
    edits: &[MarkableEdit],
) -> SiteDecision {
    if edits.is_empty() {
        return SiteDecision::NotSite;
    }

    // Conditions 2, 3 (KG1), and 4 (KG5) via the single shared production path.
    // Ordinary non-stringised literals return `NotStringize` -> `NotSite`
    // without inflating `not_admitted` or allocating an `Interner`.
    let literal = match align_stringize_literal(ast, sm, pp, expr, None, LexOptions::default()) {
        AlignOutcome::NotStringize => return SiteDecision::NotSite,
        AlignOutcome::Cond2Fail
        | AlignOutcome::Cond3Fail
        | AlignOutcome::EmptyArg
        | AlignOutcome::AlignFail(..) => return SiteDecision::NotAdmitted,
        AlignOutcome::Aligned(raw) => raw,
    };

    // Ask about use only after Kiln has proven stringization.
    let Some(kind) = prove_use() else { return SiteDecision::NotAdmitted };

    // Element type digest (without array bound) must be available and determinate.
    let Some(elem_type_digest) = elem_type_digest else {
        return SiteDecision::NotAdmitted;
    };

    // Condition 5 (Edited tokens): determine whether each aligned token is
    // covered by a markable edit in a clean, non-scratch file.
    let mut paths: HashMap<FileId, Vec<u8>> = HashMap::new();
    let mut aligned: Vec<AlignedTok<'_>> = Vec::with_capacity(literal.argument.len());
    let mut gap = None;
    // Where the token before ends, if a real file has it.
    let mut before = None;
    for tok in literal.argument {
        let mut edited_by: Option<usize> = None;
        let mut end = None;
        if !sm.is_written_in_scratch_space(tok.sp_loc) && sm.load_report(tok.file).is_clean() {
            let path = paths.entry(tok.file).or_insert_with(|| subject_path(tok.file));
            // A buffer that is no file, as the macros of the command line, has a
            // name in angle brackets for a path (`map::with_input`).
            if !path.is_empty() && !path.starts_with(b"<") {
                if gap.is_none() && !tok.sep_before && before == Some((tok.file, tok.tok_lo)) {
                    gap = Some(Gap { path: path.clone(), offset: u64::from(tok.tok_lo) });
                }
                end = Some((tok.file, tok.tok_hi));
            }
            if !path.is_empty() {
                let tok_lo_u64 = u64::from(tok.tok_lo);
                let tok_hi_u64 = u64::from(tok.tok_hi);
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
        before = end;
        aligned.push(AlignedTok {
            sp_bytes: tok.sp_bytes,
            tok_lo: tok.tok_lo,
            tok_hi: tok.tok_hi,
            sep_before: tok.sep_before,
            edited_by,
        });
    }

    // Condition 5 (continued): partition into unmarked stretches and marked
    // runs, verifying each marked run starts at `edit_lo` and ends at `edit_hi`.
    // Every separator `s_j` outside a marked run (between unmarked tokens,
    // immediately before or after a marked run, or between two adjacent marked
    // runs) is written as unmarked content so no byte outside the markable
    // spans is ever dropped (WA1/MF1).
    let mut parts: Vec<MarkedPart> = Vec::new();
    let mut marks: Vec<u64> = Vec::new();
    // The separators inside the marked runs, which the marker stands for. Step 2r
    // compares them (WP-929). They are counted from the end of a run: an edit can
    // change how many components stand before the name's last one.
    let mut spaces: Vec<(u64, u64)> = Vec::new();
    let mut unmarked = literal.prefix;
    let mut i = 0usize;
    while i < aligned.len() {
        if let Some(m_idx) = aligned[i].edited_by {
            // Separator immediately before this marked run (either after an
            // unmarked token or between two adjacent marked runs).
            if aligned[i].sep_before {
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
            let run = marks.len() as u64;
            let inside = (start + 1..i).filter(|&at| aligned[at].sep_before);
            spaces.extend(inside.map(|at| (run, (i - 1 - at) as u64)));
            parts.push(MarkedPart::Marked(m.payload()));
            marks.push(m.claim_id);
        } else {
            // Separator immediately before this unmarked token (either after
            // another unmarked token or immediately after a marked run).
            if aligned[i].sep_before {
                unmarked.push(b' ');
            }
            unmarked.extend_from_slice(aligned[i].sp_bytes);
            i += 1;
        }
    }
    unmarked.extend_from_slice(&literal.suffix);
    if !unmarked.is_empty() {
        parts.push(MarkedPart::Unmarked(unmarked));
    }

    // Require at least one marked run; untouched stringised literals stay strict.
    if marks.is_empty() {
        return SiteDecision::NotSite;
    }

    let kind_tag = u64::from(string_kind::row(&StringKind::Ordinary).tag);
    SiteDecision::String(StringSiteData {
        kind,
        kind_tag,
        elem_type_digest,
        parts,
        marks,
        spaces,
        gap,
    })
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
/// AST node of `unit` via the shared production path [`align_stringize_literal`]
/// (WP-188 SF-c).
#[doc(hidden)]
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
        if ast.exprs.get(expr).kind() != ExprKind::StringLiteral {
            continue;
        }
        match align_stringize_literal(ast, sm, pp, expr, Some(&interner), lex_opts) {
            AlignOutcome::NotStringize => {}
            AlignOutcome::Cond2Fail => {
                out.stringize_total += 1;
                out.cond2_fail += 1;
            }
            AlignOutcome::Cond3Fail => {
                out.stringize_total += 1;
                out.cond3_fail += 1;
            }
            AlignOutcome::EmptyArg => {
                out.stringize_total += 1;
                out.empty_arg += 1;
            }
            AlignOutcome::AlignFail(reason, text) => {
                out.stringize_total += 1;
                out.failures.push((reason, text));
            }
            AlignOutcome::Aligned(_) => {
                out.stringize_total += 1;
                out.aligned_ok += 1;
            }
        }
    }

    out
}

/// Where Kiln's record says one token of a stringised argument came from
/// (WP-365 test diagnostic, not read by the walk).
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringisedToken {
    /// The token's bytes at its spelling location.
    pub spelling: Vec<u8>,
    /// The macros whose arguments the token was a copy of on its way to the
    /// stringising invocation, innermost first: one name per `Origin::Arg`
    /// hop.
    pub hops: Vec<String>,
    /// Whether the last hop reached `Origin::File` (the token is written in
    /// a file there), rather than a body or made token.
    pub from_file: bool,
}

/// For every `StringLiteral` of `unit` whose bytes are `text` and whose
/// origin condition 2 resolves (the production path,
/// `resolve_stringize_origin`): the name of the macro whose `#` made it and
/// the tokens of the stringised argument, each with its `Origin::Arg` hops
/// as Kiln records them (WP-365: a fixture's chain is the one the test
/// names). A test diagnostic: read from `PpRecord` only, not used by the
/// walk.
#[doc(hidden)]
pub fn stringised_arg_hops(
    unit: &slip_kiln::Unit<'_>,
    text: &[u8],
) -> Vec<(String, Vec<StringisedToken>)> {
    use slip_kiln::kiln::ast::expr::ExprKind;

    let ast = unit.ast();
    let sm = unit.sm();
    let Some(pp) = unit.pp_record() else {
        return Vec::new();
    };
    let interner = Interner::new();
    let name = |e: ExpIx| pp.def(pp.exp(e).def).def.name().as_str(unit.interner()).to_owned();
    let mut out = Vec::new();
    for raw in 1..=ast.exprs.len() {
        let Ok(raw_u32) = u32::try_from(raw) else {
            break;
        };
        let expr = ExprId::new(raw_u32);
        let node = ast.exprs.get(expr);
        if node.kind() != ExprKind::StringLiteral {
            continue;
        }
        let Some(id) = StringLitId::try_new(node.a()) else {
            continue;
        };
        if ast.strings.get(id).1 != text {
            continue;
        }
        let Some((made_loc, e)) = resolve_stringize_origin(sm, pp, node.loc()) else {
            continue;
        };
        let Some(arg) = pp.made(sm, made_loc).and_then(|m| m.arg) else {
            continue;
        };
        let Some(arg) = pp.args(e).nth(arg as usize) else {
            continue;
        };
        let mut toks = Vec::with_capacity(arg.toks.len());
        for &t in arg.toks {
            let sp = sm.spelling_loc(t);
            let spelling =
                match (sm.offset_of(sp), token_end(sm, &interner, sp, LexOptions::default())) {
                    (Some((file, lo)), Some(end)) => match sm.offset_of(end) {
                        Some((f, hi)) if f == file && lo < hi => sm
                            .text(file)
                            .as_bytes()
                            .get(lo as usize..hi as usize)
                            .unwrap_or(&[])
                            .to_vec(),
                        _ => Vec::new(),
                    },
                    _ => Vec::new(),
                };
            let mut hops = Vec::new();
            let mut cur = t;
            let mut from_file = false;
            for _ in 0..=MAX_ARG_HOPS {
                match pp.origin(sm, cur) {
                    Origin::Arg { exp, from, .. } if from != cur => {
                        hops.push(name(exp));
                        cur = from;
                    }
                    Origin::File(_) => {
                        from_file = true;
                        break;
                    }
                    _ => break,
                }
            }
            toks.push(StringisedToken { spelling, hops, from_file });
        }
        out.push((name(e), toks));
    }
    out
}
