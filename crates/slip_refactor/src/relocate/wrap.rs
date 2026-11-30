//! Shared namespace wrap & header-copy routine (`docs/design/09-namespace-migration.md`
//! §5.1–§5.5, §8, §9.3, §11.2–§11.3, §17.1 row 9; `docs/design/08-transform-api-v1.md`
//! §4.9 rules 1–4; `spec/migrate.md` §10; work package WP-194 / M4-M1b).
//!
//! Exports one shared wrap & header-copy implementation:
//! - [`build_header_copy_pieces`] — builds the reopening header pieces of one
//!   namespace opening from its own header ranges (`Piece::Copy` around the
//!   replaced root name token as structured `Piece::Identifier`, preserving
//!   `inline`, attributes, and nested-form tails), or from Kiln's AST row for
//!   an owned-macro opening (`09` §9.3 row 1);
//! - [`plan_wrap`] — given an enclosing opening chain (`outermost..=innermost`),
//!   a [`WrapTarget`] (one member or maximal stayer run), `outer_name`, and
//!   `reopen_name`, returns either the insertion halves (one or two, indivisible
//!   when two; M4 omissions when `allow_m4_omissions` holds at the root opening)
//!   or a §5.3 refusal;
//! - [`plan_wrap_member`] — single-member entry point matching what `08` §4.9
//!   `reopen(member, namespace_name)` needs;
//! - [`plan_wraps`] — M4-M1b map-phase claim writer called alongside
//!   [`super::blocks::plan_blocks`] in [`super::blocks::plan_unit`].

use std::collections::{BTreeMap, BTreeSet, HashMap};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::ast::decl_extents::DeclExtent;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::lex::{Interner, LexOptions, Lexer, Punct, Std, TokKind};
use slip_kiln::kiln::pp::{CondIx, CondKind, CondOutcome, DefSource};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager, Span};
use slip_kiln::ranges;
use slip_kiln::sites::{Located, Reason as SiteReason, Sites};
use slip_model::edits::{
    GroupMember, InsertClaim, InsertStance, MacroSite, Piece, Place, Reason, Side, TokenRange,
    tiers,
};
use slip_model::migrate::{
    BASIS_EXT_NS_WRAP_META, BasisLookup, BasisPartLoader, BlockDecision, BlockDisposition,
    BlockRefusalKind, MigrateRule, NsWrapMetaBasis, StayerRun,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, FileRef};

use super::blocks::{
    MigrateClaimBuilder, collect_block_movers, invocation_macro_site, invocation_range,
    opening_anchor, opening_file_span, opening_forbids_multi_component_tail, opening_start,
    owned_macro_body_token, qualified_name_pieces, rule_new_tail,
};
use super::{
    FileCache, FriendTies, NsCache, friend_ties, is_synthetic_or_invalid, namespace_scope_unit,
    unit_key,
};

/// M4 insertion rank for a wrap's closing half (after the stayer run, closing
/// `legacy` and reopening `acme`; `09` §5.4).
pub const WRAP_CLOSE_RANK: u32 = 0;

/// M4 insertion rank for a wrap's reopening half (before the stayer run,
/// closing `acme` and reopening `legacy`; `09` §5.4).
pub const WRAP_REOPEN_RANK: u32 = 1;

// ---------------------------------------------------------------------------
// Public shared wrap & header-copy interface (09 §17.1 row 9; 08 §4.9)

/// One namespace opening in the enclosing chain around a wrapped target,
/// ordered outermost (index 0, the root opening being renamed/reopened) to
/// innermost (last element, the opening directly holding the target).
#[derive(Clone, Debug)]
pub struct ChainOpening {
    /// Innermost `DeclKind::Namespace` for this brace pair (`b` for
    /// `namespace legacy::a::b {`, `legacy` for `namespace legacy {`).
    pub decl: DeclId,
    /// For the root opening (index 0): the `DeclId` of the root component whose
    /// name token is replaced (`legacy` in `namespace legacy::a::b {`).
    /// For nested openings (index > 0): `None`.
    pub root_name_decl: Option<DeclId>,
    /// File containing this opening.
    pub file: FileId,
    /// Byte offset of opening start (`namespace` / `inline` / attribute).
    pub open_offset: u64,
    /// Byte offset immediately after `{`.
    pub body_lo: u64,
    /// Byte offset of `}`.
    pub body_hi: u64,
    /// Byte offset immediately after `}`.
    pub close_offset: u64,
    /// `true` iff this opening's tokens come from an owned macro (`09` §9.3 row 1):
    /// M4 omissions are disabled and reopened headers are spelled from Kiln's row
    /// when braces/header are macro-written.
    pub owned_macro: bool,
}

/// Target range of a run (or single member) to wrap inside the innermost opening
/// of a [`ChainOpening`] chain.
#[derive(Clone, Debug)]
pub struct WrapTarget {
    /// First byte offset of the run or member in `file`.
    pub lo: u64,
    /// Exclusive byte offset past the end of the run or member in `file`.
    pub hi: u64,
    /// Pre-image entity keys served by this wrap (non-empty for `InsertClaim`).
    pub subjects: Vec<Digest>,
    /// `true` iff this target is a member-level `#include` directive (`09` §5.3,
    /// `spec/edits.md` §4.2: trailing `after` binds to the directive's last token
    /// with `at` at the next line's start).
    pub is_include: bool,
}

/// One insertion half produced by [`plan_wrap`] in `FileId` space.
///
/// Every `Piece::Copy(Place { file, .. })` inside `pieces` references `self.file`
/// (with `place.file == 0`, remapped by the caller's file table, e.g.
/// [`MigrateClaimBuilder::push_insertion`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrapHalf {
    pub file: FileId,
    pub at: u64,
    pub side: Side,
    pub rank: u32,
    pub token: TokenRange,
    pub pieces: Vec<Piece>,
    pub subjects: Vec<Digest>,
}

impl WrapHalf {
    /// Converts this half into a [`slip_model::edits::InsertClaim`] (with `file`
    /// set to `0`; callers remap via [`MigrateClaimBuilder::push_insertion`]).
    pub fn into_insert_claim(self) -> InsertClaim {
        InsertClaim {
            file: 0,
            at: self.at,
            side: self.side,
            rank: self.rank,
            stance: InsertStance::Insert,
            token: Some(self.token),
            pieces: self.pieces,
            subjects: self.subjects,
            reason: Reason::None,
            tiers: tiers::T0,
            macro_site: None,
            votes: 1,
            notes: Vec::new(),
        }
    }
}

/// Outcome of [`plan_wrap`] / [`plan_wrap_member`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrapPlan {
    /// Wrap planned cleanly. When both `leading` and `trailing` are `Some`,
    /// callers MUST emit them in one `indivisible` insertion group (`09` §5.1 M3).
    Wrap {
        /// Leading half (`} ... <reopen_name> {`) before the target, or `None`
        /// when M4 omits it at the root opening.
        leading: Option<WrapHalf>,
        /// Trailing half (`} ... <outer_name> {`) after the target, or `None`
        /// when M4 omits it at the root opening.
        trailing: Option<WrapHalf>,
        /// `true` iff M4 omitted `leading`, so the root opening MUST keep
        /// `reopen_name` instead of being renamed to `outer_name`.
        m4_keeps_root_header: bool,
    },
    /// Wrap refused under `09` §5.3 at `(file, lo, hi)` with `reason`.
    Refuse {
        file: FileId,
        lo: u64,
        hi: u64,
        reason: Reason,
        tiers: u64,
        macro_site: Option<MacroSite>,
    },
}

/// Precomputed preprocessor conditional-group map and skipped-group spans for
/// one file, built in one O(C) pass from `unit.pp_record()`.
#[derive(Clone, Debug, Default)]
pub struct FileCondMap {
    /// Sorted transitions `(after_offset, active_cond_stack)` where each stack
    /// entry is `(opener_cond_idx, branch_number)`.
    events: Vec<(u64, Vec<(u32, u32)>)>,
    /// Sorted directive line ranges `[hash_lo, end_hi)` of conditional directives.
    directive_ranges: Vec<(u64, u64)>,
    /// Merged sorted skipped conditional group spans `[lo, hi)`.
    skipped_spans: Vec<(u64, u64)>,
}

impl FileCondMap {
    /// Builds the conditional map for `file` from `unit.pp_record()`.
    pub fn build(unit: &Unit<'_>, file: FileId) -> Self {
        let Some(pp) = unit.pp_record() else {
            return FileCondMap::default();
        };
        let sm = unit.sm();
        let mut raw: Vec<(u64, u64, CondKind, u32, Option<(u64, u64)>)> = Vec::new();
        for (idx, cond) in pp.conds().iter().enumerate() {
            let Some((cf, clo, chi)) = directive_offsets(sm, cond.hash, cond.end) else {
                continue;
            };
            if cf != file {
                continue;
            }
            let skipped =
                if matches!(cond.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated) {
                    pp.group(sm, CondIx::from_index(idx)).and_then(|gspan| {
                        file_span_allow_empty(sm, gspan)
                            .and_then(|(gf, glo, ghi)| (gf == file).then_some((glo, ghi)))
                    })
                } else {
                    None
                };
            raw.push((clo, chi, cond.kind(), idx as u32, skipped));
        }
        raw.sort_unstable_by_key(|&(lo, hi, _, idx, _)| (lo, hi, idx));

        let mut events: Vec<(u64, Vec<(u32, u32)>)> = Vec::with_capacity(raw.len());
        let mut directive_ranges: Vec<(u64, u64)> = Vec::with_capacity(raw.len());
        let mut raw_skipped: Vec<(u64, u64)> = Vec::new();
        let mut stack: Vec<(u32, u32)> = Vec::new();

        for (lo, hi, kind, idx, skipped) in raw {
            directive_ranges.push((lo, hi));
            if let Some((slo, shi)) = skipped
                && slo < shi
            {
                raw_skipped.push((slo, shi));
            }
            match kind {
                CondKind::If | CondKind::Ifdef | CondKind::Ifndef => {
                    stack.push((idx, 0));
                }
                CondKind::Elif | CondKind::Elifdef | CondKind::Elifndef | CondKind::Else => {
                    if let Some(top) = stack.last_mut() {
                        top.1 += 1;
                    }
                }
                CondKind::Endif => {
                    stack.pop();
                }
            }
            events.push((hi, stack.clone()));
        }

        raw_skipped.sort_unstable();
        let mut skipped_spans: Vec<(u64, u64)> = Vec::with_capacity(raw_skipped.len());
        for (lo, hi) in raw_skipped {
            if let Some(last) = skipped_spans.last_mut()
                && lo <= last.1
            {
                last.1 = last.1.max(hi);
            } else {
                skipped_spans.push((lo, hi));
            }
        }

        FileCondMap { events, directive_ranges, skipped_spans }
    }

    /// Returns the active conditional-group nesting stack at byte `offset`.
    pub fn cond_group(&self, offset: u64) -> &[(u32, u32)] {
        let idx = self.events.partition_point(|(after, _)| *after <= offset);
        match idx.checked_sub(1) {
            Some(i) => &self.events[i].1,
            None => &[],
        }
    }

    /// Returns `true` iff `offset` lies strictly inside a conditional directive line.
    pub fn strictly_in_directive(&self, offset: u64) -> bool {
        let idx = self.directive_ranges.partition_point(|&(lo, _)| lo < offset);
        idx.checked_sub(1).is_some_and(|i| offset < self.directive_ranges[i].1)
    }

    /// Returns `true` iff `[lo, hi)` lies wholly inside a skipped conditional group.
    pub fn is_skipped(&self, lo: u64, hi: u64) -> bool {
        let idx = self.skipped_spans.partition_point(|&(slo, _)| slo <= lo);
        idx.checked_sub(1).is_some_and(|i| hi <= self.skipped_spans[i].1)
    }
}

/// Returns `true` iff `09` §5.1 M4 keeps the root opening's own header under
/// `rule.from` (omitting the leading wrap half for its first direct stayer run).
///
/// Shared by [`super::blocks::plan_blocks`] and [`plan_wraps`] so both always
/// agree on whether the root opening is kept or renamed.
pub(crate) fn m4_leading_omitted_for_root(
    file_bytes: &[u8],
    decision: &BlockDecision,
    owned_macro: bool,
    cond_map: &FileCondMap,
) -> bool {
    if owned_macro
        || decision.disposition != BlockDisposition::Mixed
        || decision.runs.is_empty()
        || decision.body_lo <= decision.open_offset
    {
        return false;
    }
    if decision.refusals.iter().any(|r| r.lo == decision.open_offset) {
        return false;
    }
    let first_run = &decision.runs[0];
    let lo = usize::try_from(decision.body_lo).unwrap_or(usize::MAX);
    let hi = usize::try_from(first_run.lo).unwrap_or(usize::MAX);
    hi <= file_bytes.len()
        && lo <= hi
        && is_only_ws_and_comments(&file_bytes[lo..hi])
        && cond_map.cond_group(decision.body_lo) == cond_map.cond_group(first_run.lo)
}

/// Builds the reopening header `Piece`s for one namespace opening in a wrap
/// chain (`09` §5.1, §9.3; `08` §4.9 rule 2).
///
/// - For a file-written opening with `name_override = Some(comps)`, emits
///   `Piece::Copy` of `[open_offset, name_lo)`, structured `Piece::Identifier`
///   (interleaved with `Piece::Literal("::")`) for `comps`, and `Piece::Copy`
///   of `[name_hi, body_lo)` — preserving `inline`, attributes, and nested-form
///   tails as written.
/// - For a file-written nested opening with `name_override = None`, emits a
///   single `Piece::Copy` of `[open_offset, body_lo)`.
/// - For an owned-macro opening whose braces/header are macro-written
///   (`opening.owned_macro` and `body_lo == open_offset` or macro braces),
///   synthesises the header from Kiln's AST row (`09` §9.3 row 1).
///
/// Every `Piece::Copy(Place)` uses `file = 0` (denoting `opening.file`).
///
/// # Errors
///
/// Returns `Err` if `opening`'s AST declaration extent is missing or malformed.
pub fn build_header_copy_pieces(
    unit: &Unit<'_>,
    opening: &ChainOpening,
    name_override: Option<&[Vec<u8>]>,
) -> Result<Vec<Piece>, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let ext = ast
        .decl_extents
        .get(opening.decl)
        .ok_or_else(|| format!("missing DeclExtent for namespace {:?}", opening.decl))?;

    let macro_braces =
        opening.body_lo <= opening.open_offset || ext.body.lo.is_macro() || ext.full.lo.is_macro();
    if opening.owned_macro && macro_braces {
        return build_synthetic_header_pieces(ast, opening, name_override);
    }

    if opening.open_offset >= opening.body_lo {
        return Err(format!(
            "cannot copy empty header range {}..{} for opening {:?}",
            opening.open_offset, opening.body_lo, opening.decl
        ));
    }

    let mut pieces: Vec<Piece> = Vec::new();
    match name_override {
        Some(comps) => {
            let name_decl = opening.root_name_decl.unwrap_or(opening.decl);
            let name_ext = ast
                .decl_extents
                .get(name_decl)
                .ok_or_else(|| format!("missing DeclExtent for root name {:?}", name_decl))?;
            let (nf, nlo, nhi) = opening_file_span(sm, name_ext.name).ok_or_else(|| {
                format!("root name token of {:?} has no file range", name_decl)
            })?;
            if nf != opening.file || nlo < opening.open_offset || nhi > opening.body_lo {
                return Err(format!(
                    "root name range {nlo}..{nhi} lies outside header {}..{}",
                    opening.open_offset, opening.body_lo
                ));
            }
            if opening.open_offset < nlo {
                pieces.push(Piece::Copy(Place { file: 0, lo: opening.open_offset, hi: nlo }));
            }
            for p in qualified_name_pieces(comps) {
                push_piece(&mut pieces, p);
            }
            if nhi < opening.body_lo {
                pieces.push(Piece::Copy(Place { file: 0, lo: nhi, hi: opening.body_lo }));
            }
        }
        None => {
            pieces.push(Piece::Copy(Place {
                file: 0,
                lo: opening.open_offset,
                hi: opening.body_lo,
            }));
        }
    }
    Ok(pieces)
}

/// Shared wrap routine (`09` §5.1–§5.4, §9.3; `08` §4.9 rules 1–4).
///
/// Given an enclosing opening chain `chain` (outermost-to-innermost, all in one
/// owned file), a `target` (single member or maximal stayer run inside
/// `chain.last()`), `outer_name` (the surrounding block's root name components,
/// e.g. `["acme"]`), and `reopen_name` (the wrapped target's root name
/// components, e.g. `["legacy"]`), returns [`WrapPlan::Wrap`] with the leading
/// and/or trailing [`WrapHalf`] insertions, or [`WrapPlan::Refuse`] for a §5.3
/// refusal (`macro_body`, `crossing`, `conditional_split`, `directive`).
///
/// # Errors
///
/// Returns `Err` on invalid inputs (empty chain, empty names, missing AST
/// extents, or openings in different files).
#[allow(clippy::too_many_lines)]
pub fn plan_wrap(
    unit: &Unit<'_>,
    chain: &[ChainOpening],
    target: &WrapTarget,
    outer_name: &[Vec<u8>],
    reopen_name: &[Vec<u8>],
    allow_m4_omissions: bool,
    cond_map: &FileCondMap,
) -> Result<WrapPlan, String> {
    if chain.is_empty() {
        return Err("plan_wrap: opening chain is empty".to_owned());
    }
    if outer_name.is_empty() || reopen_name.is_empty() {
        return Err("plan_wrap: outer_name and reopen_name must be non-empty".to_owned());
    }
    let root = &chain[0];
    let inner = chain.last().expect("non-empty chain");
    let file = root.file;
    if chain.iter().any(|o| o.file != file) {
        return Err("plan_wrap: opening chain spans multiple files".to_owned());
    }
    let sm = unit.sm();
    if !sm.load_report(file).is_clean() {
        return Ok(WrapPlan::Refuse {
            file,
            lo: target.lo,
            hi: target.hi,
            reason: Reason::FileRecoded,
            tiers: tiers::T0,
            macro_site: None,
        });
    }
    let text = sm.text(file);
    let bytes = text.as_bytes();

    // Precondition (08 §4.9 rule 4, 09 §5.3): non-owned-macro openings in the
    // chain must have file-written braces and headers.
    let ast = unit.ast();
    for op in chain {
        if op.owned_macro {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(op.decl) else {
            return Err(format!("plan_wrap: missing DeclExtent for {:?}", op.decl));
        };
        if op.body_lo <= op.open_offset
            || op.body_hi >= op.close_offset
            || ext.body.lo.is_macro()
            || ext.body.hi.is_macro()
        {
            let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
                opening_anchor(unit, ext.full.lo, op.file, op.open_offset, Some(op.close_offset));
            return Ok(WrapPlan::Refuse {
                file: anc_file,
                lo: anc_lo,
                hi: anc_hi,
                reason: Reason::MacroBody,
                tiers: anc_tier,
                macro_site: anc_macro,
            });
        }
    }

    // Target must lie within the innermost opening's body.
    if target.lo >= target.hi
        || target.lo < inner.body_lo
        || target.hi > inner.body_hi
        || (target.hi as usize) > bytes.len()
    {
        return Ok(WrapPlan::Refuse {
            file,
            lo: target.lo.min(bytes.len() as u64),
            hi: target.hi.min(bytes.len() as u64),
            reason: Reason::Crossing,
            tiers: tiers::T0,
            macro_site: None,
        });
    }

    // Lex the target slice to locate exact first and last bound tokens.
    let Some((first_tok, last_tok)) = run_boundary_tokens(text, target.lo, target.hi) else {
        return Ok(WrapPlan::Refuse {
            file,
            lo: target.lo,
            hi: target.hi,
            reason: Reason::Crossing,
            tiers: tiers::T0,
            macro_site: None,
        });
    };

    let lead_at = first_tok.lo;
    let trail_at = if target.is_include {
        // `spec/edits.md` §4.2: an `after` insertion bound to a directive's last
        // token MUST place `at` at the next line's start (past the line ending).
        let Some(next_line) = next_line_after_directive(bytes, last_tok.hi) else {
            return Ok(WrapPlan::Refuse {
                file,
                lo: first_tok.lo,
                hi: first_tok.hi,
                reason: Reason::Directive,
                tiers: tiers::T0,
                macro_site: None,
            });
        };
        next_line
    } else {
        last_tok.hi
    };

    // `09` §5.3 `conditional_split`: the two insertion points of a wrap MUST lie
    // in the exact same conditional group (and neither inside a conditional line).
    if cond_map.strictly_in_directive(lead_at)
        || cond_map.strictly_in_directive(trail_at)
        || cond_map.cond_group(lead_at) != cond_map.cond_group(trail_at)
    {
        return Ok(WrapPlan::Refuse {
            file,
            lo: first_tok.lo,
            hi: first_tok.hi,
            reason: Reason::ConditionalSplit,
            tiers: tiers::T0,
            macro_site: None,
        });
    }

    // `09` §5.1 M4: omit leading/trailing half ONLY when `allow_m4_omissions`,
    // the innermost opening IS the root opening (`chain.len() == 1`), the root
    // is NOT an owned macro opening (`09` §9.3), and nothing but whitespace and
    // comments lies between the brace and the run (with matching cond group).
    let m4_eligible = allow_m4_omissions && chain.len() == 1 && !root.owned_macro;
    let omit_leading = m4_eligible && {
        let lo = usize::try_from(root.body_lo).unwrap_or(usize::MAX);
        let hi = usize::try_from(lead_at).unwrap_or(usize::MAX);
        hi <= bytes.len()
            && lo <= hi
            && is_only_ws_and_comments(&bytes[lo..hi])
            && cond_map.cond_group(root.body_lo) == cond_map.cond_group(lead_at)
    };
    let omit_trailing = m4_eligible && {
        let lo = usize::try_from(trail_at).unwrap_or(usize::MAX);
        let hi = usize::try_from(root.body_hi).unwrap_or(usize::MAX);
        hi <= bytes.len()
            && lo <= hi
            && is_only_ws_and_comments(&bytes[lo..hi])
            && cond_map.cond_group(trail_at) == cond_map.cond_group(root.body_hi)
    };

    let mut subjects = target.subjects.clone();
    subjects.sort();
    subjects.dedup();

    let leading = if omit_leading {
        None
    } else {
        let pieces = build_wrap_half_pieces(unit, chain, reopen_name)?;
        Some(WrapHalf {
            file,
            at: lead_at,
            side: Side::Before,
            rank: WRAP_REOPEN_RANK,
            token: first_tok,
            pieces,
            subjects: subjects.clone(),
        })
    };

    let trailing = if omit_trailing {
        None
    } else {
        let pieces = build_wrap_half_pieces(unit, chain, outer_name)?;
        Some(WrapHalf {
            file,
            at: trail_at,
            side: Side::After,
            rank: WRAP_CLOSE_RANK,
            token: last_tok,
            pieces,
            subjects,
        })
    };

    Ok(WrapPlan::Wrap { leading, trailing, m4_keeps_root_header: omit_leading })
}

/// Convenience entry point for `08` §4.9 `reopen(member, namespace_name)`:
/// builds the opening chain from `root_opening` down to `member`'s enclosing
/// namespace opening, checks linkage-block and macro-crossing preconditions,
/// and delegates to [`plan_wrap`].
///
/// # Errors
///
/// Returns `Err` if `member` is not lexically enclosed by `root_opening` or
/// `unit` lacks declaration extents.
pub fn plan_wrap_member(
    unit: &Unit<'_>,
    member: DeclId,
    root_opening: DeclId,
    outer_name: &[Vec<u8>],
    reopen_name: &[Vec<u8>],
    subjects: Vec<Digest>,
    allow_m4_omissions: bool,
) -> Result<WrapPlan, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    if !ast.decl_extents.is_on() {
        return Err("plan_wrap_member requires ParseOptions::written".to_owned());
    }

    // Walk lexical contexts from `member` up to `root_opening`.
    let mut ns_chain_decls: Vec<DeclId> = Vec::new();
    let mut in_linkage: Option<DeclId> = None;
    let mut cur = ast.decls.lexical_ctx(member).or_else(|| ast.decls.get(member).ctx());
    let mut reached_root = false;
    for _ in 0..128 {
        let Some(c) = cur else { break };
        match ast.decls.get(c).kind() {
            DeclKind::LinkageSpec | DeclKind::Export => {
                in_linkage.get_or_insert(c);
            }
            DeclKind::Namespace => {
                ns_chain_decls.push(c);
                if c == root_opening {
                    reached_root = true;
                    break;
                }
            }
            DeclKind::TranslationUnit => break,
            _ => {}
        }
        cur = ast.decls.lexical_ctx(c).or_else(|| ast.decls.get(c).ctx());
    }
    if !reached_root || ns_chain_decls.is_empty() {
        return Err(format!(
            "plan_wrap_member: member {member:?} is not lexically inside {root_opening:?}"
        ));
    }
    ns_chain_decls.reverse();

    // Check `08` §4.9 rule 4 / `09` §5.3: member inside a braced linkage block
    // (`extern "C" { ... }`) cannot be wrapped inside the linkage block.
    if let Some(lk) = in_linkage
        && let Some(lk_ext) = ast.decl_extents.get(lk)
        && lk_ext.body.lo.is_valid()
        && let Some((lf, llo, lhi)) = opening_file_span(sm, lk_ext.full)
    {
        let first_hi = first_token_hi(sm.text(lf), llo, lhi).unwrap_or(lhi);
        return Ok(WrapPlan::Refuse {
            file: lf,
            lo: llo,
            hi: first_hi,
            reason: Reason::LinkageBlock,
            tiers: tiers::T0,
            macro_site: None,
        });
    }

    // Collapse nested-form components (`namespace legacy::a::b {`) that share
    // one brace pair (`open_offset`) into one `ChainOpening` each.
    let mut chain: Vec<ChainOpening> = Vec::new();
    for &d in &ns_chain_decls {
        let ext = ast
            .decl_extents
            .get(d)
            .ok_or_else(|| format!("missing DeclExtent for namespace {d:?}"))?;
        let Some((file, open_offset, close_offset)) = opening_file_span(sm, ext.full) else {
            return Err(format!("namespace opening {d:?} has no file span"));
        };
        let (body_lo, body_hi) = opening_body_bounds(sm, file, ext.body, open_offset, close_offset);
        if let Some(prev) = chain.last_mut()
            && prev.file == file
            && prev.open_offset == open_offset
        {
            prev.decl = d;
            continue;
        }
        let is_root = chain.is_empty();
        let owned_macro =
            ext.full.lo.is_macro() || ext.body.lo.is_macro() || ext.body.hi.is_macro();
        chain.push(ChainOpening {
            decl: d,
            root_name_decl: is_root.then_some(d),
            file,
            open_offset,
            body_lo,
            body_hi,
            close_offset,
            owned_macro,
        });
    }

    let root_file = chain[0].file;
    let m_ext = ast
        .decl_extents
        .get(member)
        .ok_or_else(|| format!("missing DeclExtent for member {member:?}"))?;
    let Some((mf, mlo, mhi)) = tier0_member_file_range(sm, m_ext.full) else {
        let (rf, rlo, rhi, rtier, rmacro) =
            member_macro_refusal_anchor(unit, m_ext.full, root_file);
        let reason = classify_member_macro_refusal(sm, m_ext.full);
        return Ok(WrapPlan::Refuse {
            file: rf,
            lo: rlo,
            hi: rhi,
            reason,
            tiers: rtier,
            macro_site: rmacro,
        });
    };
    if mf != root_file {
        return Err("plan_wrap_member: member lies in a different file than root_opening".to_owned());
    }

    let cond_map = FileCondMap::build(unit, root_file);
    let target = WrapTarget { lo: mlo, hi: mhi, subjects, is_include: false };
    plan_wrap(unit, &chain, &target, outer_name, reopen_name, allow_m4_omissions, &cond_map)
}

// ---------------------------------------------------------------------------
// M4-M1b map-phase claim writer (`plan_wraps`)

/// Plans all M4-M1b stayer wraps, member-level §5.3 refusals (`mixed_expansion`,
/// `mixed_declaration`, `include_split`, `linkage_block`, `conditional_split`,
/// `crossing`, `macro_body`), and namespace-level inline refusals
/// (`inline_reopening`, `inline_mismatch`) for `unit` under `basis`, appending
/// to `builder`.
///
/// # Errors
///
/// Returns `Err` if the rule is invalid, `unit` lacks declaration extents,
/// a basis part fails to load, or a claim references an unknown file.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn plan_wraps<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    builder: &mut MigrateClaimBuilder,
) -> Result<(), String> {
    rule.validate().map_err(|e| format!("invalid migrate rule: {e}"))?;
    let ast = unit.ast();
    let sm = unit.sm();
    if !ast.decl_extents.is_on() {
        return Err("plan_wraps requires a unit parsed with ParseOptions::written".to_owned());
    }

    let new_tail = rule_new_tail(rule)?;
    let old_tail = &rule.from[rule.from.len() - 1..];
    let old_ident = rule.from.last().ok_or("migrate rule `from` is empty")?.as_slice();

    let sites = Sites::new(unit, ownership);
    let mut ns_cache = NsCache::new(rule);
    let mut file_cache = FileCache::new(ownership, subject_path);
    let ties = friend_ties(unit, keys, &mut ns_cache, &mut file_cache);

    // Consult root extension kind 40 (records positive & negative lookup in section 41!).
    let meta_basis: NsWrapMetaBasis = match basis.root_extension(BASIS_EXT_NS_WRAP_META) {
        Some(bytes) => {
            NsWrapMetaBasis::from_bytes(bytes).map_err(|e| format!("ns_wrap_meta basis: {e}"))?
        }
        None => NsWrapMetaBasis::default(),
    };

    let mut runs_planned = 0u64;
    let mut wraps_emitted = 0u64;
    let mut insertions_emitted = 0u64;
    let mut m4_omissions = 0u64;
    let mut refused = 0u64;

    // Pass 1: check `inline_reopening` and `inline_mismatch` (`09` §5.3) on every
    // owned namespace opening under `rule.from`, and collect all owned openings by
    // `(FileId, open_offset)` so we can build outermost-to-innermost chains.
    #[derive(Clone)]
    struct OpeningRec {
        chain_op: ChainOpening,
        file_path: Vec<u8>,
        /// True iff `path == rule.from` (the root opening of a migration block).
        is_root: bool,
        /// True iff `plan_blocks` can rename this root opening (tier-0 owned name
        /// or owned macro body token, and not W2-forbidden). When false (e.g. a
        /// read-only macro opening kept by W4), `plan_wraps` must NOT emit wraps
        /// inside it.
        root_can_rename: bool,
        /// For owned-macro root openings: `(def_file_path, def_lo, def_hi)`.
        owned_macro_def: Option<(Vec<u8>, u64, u64)>,
    }

    let mut openings_by_key: BTreeMap<(FileId, u64), OpeningRec> = BTreeMap::new();
    let mut inline_checked_anchors: BTreeSet<(FileId, u64, Reason)> = BTreeSet::new();

    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != DeclKind::Namespace || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        if !ns_cache.under_from(ast, d) {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let Some((open_file, open_offset)) = opening_start(sm, ext.full) else {
            continue;
        };
        if !file_cache.is_owned(open_file) {
            continue;
        }
        let Some(file_path) = file_cache.path(open_file).map(<[u8]>::to_vec) else {
            continue;
        };
        let close_offset = opening_file_span(sm, ext.full).map(|(_, _, hi)| hi);

        // 1a. Inline checks (`09` §5.3: `inline_reopening` and `inline_mismatch`).
        if let Some(canon) = ns_cache.canonical_path(ast, d)
            && canon.len() >= rule.from.len()
        {
            let rel_path = &canon[rule.from.len()..];
            let first = ast.first(d);
            let sem_inline = ast.decls.namespace(first).is_some_and(NamespaceData::is_inline);
            let meta = meta_basis.inline_entry(rel_path);
            let from_is_inline = sem_inline || meta.is_some_and(|m| m.from_is_inline);
            let from_first_readonly = meta.is_some_and(|m| m.from_first_readonly);
            let dest_has_inline = meta.is_some_and(|m| m.dest_has_inline);
            let dest_has_non_inline = meta.is_some_and(|m| m.dest_has_non_inline);

            let is_mismatch =
                (from_is_inline && dest_has_non_inline) || (!from_is_inline && dest_has_inline);
            let is_reopening = from_is_inline
                && from_first_readonly
                && !opening_wrote_inline_keyword(sm, ast, d, ext, open_file, open_offset);

            if is_mismatch || is_reopening {
                let movers =
                    collect_block_movers(ast, sm, d, keys, &mut file_cache, &ties, basis)?;
                if !movers.is_empty() {
                    for (&k, disp) in &movers {
                        builder.ensure_subject(k, disp.clone());
                    }
                    let mover_keys: Vec<Digest> = movers.keys().copied().collect();
                    let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
                        opening_anchor(unit, ext.full.lo, open_file, open_offset, close_offset);
                    if is_mismatch
                        && inline_checked_anchors.insert((
                            anc_file,
                            anc_lo,
                            Reason::InlineMismatch,
                        ))
                    {
                        builder.push_refuse(
                            anc_file,
                            anc_lo,
                            anc_hi,
                            Reason::InlineMismatch,
                            mover_keys.clone(),
                            mover_keys.clone(),
                            anc_tier,
                            anc_macro.clone(),
                            files,
                        )?;
                        refused += 1;
                    }
                    if is_reopening
                        && inline_checked_anchors.insert((
                            anc_file,
                            anc_lo,
                            Reason::InlineReopening,
                        ))
                    {
                        builder.push_refuse(
                            anc_file,
                            anc_lo,
                            anc_hi,
                            Reason::InlineReopening,
                            mover_keys.clone(),
                            mover_keys,
                            anc_tier,
                            anc_macro,
                            files,
                        )?;
                        refused += 1;
                    }
                }
            }
        }

        // 1b. Collect every owned opening with a single-file span into `openings_by_key`,
        // collapsing nested-form components (`namespace legacy::a::b {`) that share
        // `(open_file, open_offset)` into one record with `decl` = innermost and
        // `root_name_decl` = the `rule.from` component (if any).
        let Some((sf, s_open, s_close)) = opening_file_span(sm, ext.full) else {
            continue;
        };
        if sf != open_file {
            continue;
        }
        let (body_lo, body_hi) = opening_body_bounds(sm, open_file, ext.body, s_open, s_close);
        let path_here = ns_cache.path_with_anon(ast, d);
        let is_root = path_here == rule.from;
        let owned_macro =
            is_owned_macro_opening(sm, ast.decls.get(d).loc(), ext.full, ext.body, &mut file_cache);
        let owned_macro_def = if is_root && owned_macro {
            owned_macro_body_token(sm, ext.name, old_ident, &mut file_cache).and_then(
                |(df, dlo, dhi)| {
                    file_cache.path(df).map(|p| (p.to_vec(), dlo, dhi))
                },
            )
        } else {
            None
        };
        let root_can_rename = if !is_root {
            false
        } else if new_tail.len() > 1
            && opening_forbids_multi_component_tail(ast, sm, d, ext.body, open_file, s_open)
        {
            false
        } else {
            match sites.name_token(ext.name, old_ident) {
                Located::At { tier: tiers::T0, macro_site: None, .. } => true,
                Located::Refused { reason: SiteReason::MacroBody, .. } => {
                    owned_macro_def.is_some()
                }
                _ => false,
            }
        };

        let key = (open_file, s_open);
        match openings_by_key.get_mut(&key) {
            Some(prev) => {
                // Keep innermost `decl` (longest path) and preserve root metadata.
                if path_here.len() >= ns_cache.path_with_anon(ast, prev.chain_op.decl).len() {
                    prev.chain_op.decl = d;
                }
                if is_root {
                    prev.is_root = true;
                    prev.root_can_rename |= root_can_rename;
                    prev.chain_op.root_name_decl = Some(d);
                    if prev.owned_macro_def.is_none() {
                        prev.owned_macro_def = owned_macro_def;
                    }
                }
                prev.chain_op.owned_macro |= owned_macro;
            }
            None => {
                openings_by_key.insert(
                    key,
                    OpeningRec {
                        chain_op: ChainOpening {
                            decl: d,
                            root_name_decl: is_root.then_some(d),
                            file: open_file,
                            open_offset: s_open,
                            body_lo,
                            body_hi,
                            close_offset: s_close,
                            owned_macro,
                        },
                        file_path,
                        is_root,
                        root_can_rename,
                        owned_macro_def,
                    },
                );
            }
        }
    }

    if openings_by_key.is_empty() {
        record_m1b_counters(builder, 0, 0, 0, 0, refused);
        return Ok(());
    }

    // Group openings by `FileId` (already ascending by `open_offset`).
    let mut by_file: BTreeMap<FileId, Vec<OpeningRec>> = BTreeMap::new();
    for ((fid, _), rec) in openings_by_key {
        by_file.entry(fid).or_default().push(rec);
    }

    // Pre-bucket `#include` spans per owned file so we can identify include runs
    // and include-split member refusals in O(log I).
    let include_spans_by_file = bucket_include_spans(unit, &by_file);

    // Pass 2: per file, build enclosing chains and plan wraps / member refusals.
    for (file, recs) in by_file {
        let n = recs.len();
        let mut parent: Vec<Option<usize>> = vec![None; n];
        for i in 0..n {
            let ai = &recs[i].chain_op;
            for j in (i + 1)..n {
                let aj = &recs[j].chain_op;
                if aj.open_offset >= ai.body_hi {
                    break;
                }
                if ai.body_lo <= aj.open_offset && aj.close_offset <= ai.body_hi {
                    parent[j] = Some(i);
                }
            }
        }

        // Lazy conditional map built at most once per file when needed.
        let mut cond_map_cache: Option<FileCondMap> = None;
        let file_incs: &[(u64, u64)] =
            include_spans_by_file.get(&file).map_or(&[], Vec::as_slice);

        // Cache block decisions queried from `basis` (so we query each opening once).
        let mut decisions: Vec<Option<BlockDecision>> = Vec::with_capacity(n);
        for rec in &recs {
            let dec = basis.block_decision(&rec.file_path, rec.chain_op.open_offset)?;
            decisions.push(dec);
        }

        for i in 0..n {
            let rec = &recs[i];
            let Some(decision) = &decisions[i] else {
                continue;
            };

            // Build outermost-to-innermost chain up to the root opening (`is_root == true`).
            let mut chain_indices: Vec<usize> = Vec::new();
            let mut cur = Some(i);
            let mut found_root = false;
            while let Some(idx) = cur {
                chain_indices.push(idx);
                if recs[idx].is_root {
                    found_root = true;
                    break;
                }
                cur = parent[idx];
            }
            if !found_root {
                // Included-root nested opening (`in_included_root == true`): already refused
                // as `include_split` at block level by `plan_blocks` / fold.
                continue;
            }
            chain_indices.reverse();
            let root_idx = chain_indices[0];
            let root_rec = &recs[root_idx];
            let root_dec = decisions[root_idx].as_ref();

            // If the root opening cannot be renamed (read-only macro / crossing / W2)
            // or has a block-level refusal, `plan_blocks` did not rename it; do not
            // emit wraps inside an unrenamed root opening.
            if !root_rec.root_can_rename
                || root_dec
                    .is_some_and(|rd| rd.refusals.iter().any(|r| r.lo == root_rec.chain_op.open_offset))
                || decision.refusals.iter().any(|r| r.lo == rec.chain_op.open_offset)
            {
                continue;
            }

            // Check whether this opening is an `AllStayers` block under a renaming
            // owned macro (`09` §9.3 row 1, `p05b`).
            let whole_wrap_for_renaming_macro = decision.disposition == BlockDisposition::AllStayers
                && root_rec.chain_op.owned_macro
                && root_rec
                    .owned_macro_def
                    .as_ref()
                    .is_some_and(|(df, dlo, dhi)| meta_basis.is_renaming_macro(df, *dlo, *dhi));

            if decision.disposition != BlockDisposition::Mixed && !whole_wrap_for_renaming_macro {
                continue;
            }

            let cond_map = cond_map_cache.get_or_insert_with(|| FileCondMap::build(unit, file));
            let text = sm.text(file);

            // 2a. Emit member-level basis refusals (`rf.lo > open_offset`, i.e., inside body).
            let mut member_refused_spans: BTreeSet<(u64, u64)> = BTreeSet::new();
            for rf in &decision.refusals {
                if rf.lo == rec.chain_op.open_offset || rf.pins.is_empty() {
                    continue;
                }
                if cond_map.is_skipped(rf.lo, rf.hi) {
                    continue;
                }
                member_refused_spans.insert((rf.lo, rf.hi));
                let (reason, r_tier, r_macro) = classify_member_basis_refusal(
                    unit,
                    ast,
                    sm,
                    rec.chain_op.decl,
                    file,
                    rf.lo,
                    rf.hi,
                    rf.kind,
                    file_incs,
                    keys,
                    &mut file_cache,
                );
                let first_hi = first_token_hi(text, rf.lo, rf.hi).unwrap_or(rf.hi);
                for &k in &rf.pins {
                    builder.ensure_subject(k, format!("{k}"));
                }
                builder.push_refuse(
                    file,
                    rf.lo,
                    first_hi,
                    reason,
                    rf.pins.clone(),
                    rf.pins.clone(),
                    r_tier,
                    r_macro,
                    files,
                )?;
                refused += 1;
            }

            // 2b. Check direct stayer declarations of this opening for member-level
            // `crossing` / `macro_body` (non-file-range extent, `09` §5.3).
            // A whole macro invocation that expands to multiple stayer declarations
            // (e.g. `#define TWO() int s1(); int s2();`) covers `[macro_start, macro_end]`
            // collectively when every member at `(lo, hi)` is a stayer in that invocation
            // and the group hits both `file_loc_at_macro_start` and `file_loc_at_macro_end`.
            let mut crossing_refused_spans: BTreeSet<(u64, u64)> = BTreeSet::new();
            let direct_members = collect_direct_members_with_spans(
                ast,
                sm,
                rec.chain_op.decl,
                file,
                rec.chain_op.body_lo,
                rec.chain_op.body_hi,
                keys,
                &mut file_cache,
                &ties,
                basis,
            )?;
            // Compute `(lo, hi)` spans covered completely by all-stayer macro invocations.
            let mut macro_span_cov: BTreeMap<(u64, u64), (bool, bool, bool)> = BTreeMap::new();
            for dm in &direct_members {
                let entry = macro_span_cov.entry((dm.lo, dm.hi)).or_insert((true, false, false));
                if !dm.is_stay
                    || !dm.full_span.lo.is_macro()
                    || !dm.full_span.hi.is_macro()
                    || sm.expansion_loc(dm.full_span.lo) != sm.expansion_loc(dm.full_span.hi)
                {
                    entry.0 = false;
                } else {
                    if sm.file_loc_at_macro_start(dm.full_span.lo).is_some() {
                        entry.1 = true;
                    }
                    if sm.file_loc_at_macro_end(dm.full_span.hi).is_some() {
                        entry.2 = true;
                    }
                }
            }
            let whole_macro_stayer_spans: BTreeSet<(u64, u64)> = macro_span_cov
                .into_iter()
                .filter_map(|(k, (all_ok, has_start, has_end))| {
                    (all_ok && has_start && has_end).then_some(k)
                })
                .collect();

            let mut stayer_displays: BTreeMap<Digest, String> = BTreeMap::new();
            for dm in &direct_members {
                if dm.is_stay {
                    stayer_displays.entry(dm.key).or_insert_with(|| dm.display.clone());
                    if !dm.is_tier0_range
                        && !whole_macro_stayer_spans.contains(&(dm.lo, dm.hi))
                        && !member_refused_spans.contains(&(dm.lo, dm.hi))
                        && crossing_refused_spans.insert((dm.lo, dm.hi))
                    {
                        let movers = collect_block_movers_or_root(
                            ast,
                            sm,
                            rec.chain_op.decl,
                            root_rec.chain_op.decl,
                            keys,
                            &mut file_cache,
                            &ties,
                            basis,
                        )?;
                        for (&k, disp) in &movers {
                            builder.ensure_subject(k, disp.clone());
                        }
                        let mover_keys: Vec<Digest> = movers.keys().copied().collect();
                        let (rf, rlo, rhi, rtier, rmacro) =
                            member_macro_refusal_anchor(unit, dm.full_span, file);
                        let reason = classify_member_macro_refusal(sm, dm.full_span);
                        builder.push_refuse(
                            rf,
                            rlo,
                            rhi,
                            reason,
                            mover_keys.clone(),
                            mover_keys,
                            rtier,
                            rmacro,
                            files,
                        )?;
                        refused += 1;
                    }
                }
            }

            // 2c. Determine stayer runs to wrap: read from `decision.runs` for `Mixed`
            // blocks (`WP-194` Deliverable 1), or compute maximal runs for an
            // `AllStayers` block under a renaming owned macro (`09` §9.3 row 1).
            let runs_owned: Vec<StayerRun>;
            let runs: &[StayerRun] = if whole_wrap_for_renaming_macro {
                runs_owned = compute_all_stayers_runs(
                    &direct_members,
                    &recs,
                    &parent,
                    i,
                    file_incs,
                    text.as_bytes(),
                );
                &runs_owned
            } else {
                &decision.runs
            };

            if runs.is_empty() {
                continue;
            }

            let chain: Vec<ChainOpening> =
                chain_indices.iter().map(|&idx| recs[idx].chain_op.clone()).collect();
            let allow_m4 = !root_rec.chain_op.owned_macro && !whole_wrap_for_renaming_macro;

            for run in runs {
                // `09` §5.2 (`move-two-observers-agree`): an observer that did not parse
                // a run because it lies in a skipped conditional group writes nothing at
                // that run; the observer that parsed it writes the wrap.
                if cond_map.is_skipped(run.lo, run.hi) {
                    continue;
                }
                if crossing_refused_spans.iter().any(|&(lo, hi)| lo < run.hi && hi > run.lo) {
                    continue;
                }
                runs_planned += 1;

                for &k in &run.keys {
                    let disp = stayer_displays
                        .get(&k)
                        .cloned()
                        .unwrap_or_else(|| format!("{k}"));
                    builder.ensure_subject(k, disp);
                }

                let is_include = file_incs.binary_search(&(run.lo, run.hi)).is_ok()
                    || (text.as_bytes().get(run.lo as usize) == Some(&b'#')
                        && file_incs.iter().any(|&(ilo, ihi)| ilo == run.lo && ihi >= run.hi));

                let target = WrapTarget {
                    lo: run.lo,
                    hi: run.hi,
                    subjects: run.keys.clone(),
                    is_include,
                };

                match plan_wrap(unit, &chain, &target, new_tail, old_tail, allow_m4, cond_map)? {
                    WrapPlan::Wrap { leading, trailing, .. } => {
                        let mut group_members: Vec<GroupMember> = Vec::with_capacity(2);
                        if let Some(lead) = leading {
                            let idx = builder.push_insertion(
                                lead.file,
                                lead.into_insert_claim(),
                                None,
                                files,
                            )?;
                            group_members.push(GroupMember::Insert(idx));
                            insertions_emitted += 1;
                        } else {
                            m4_omissions += 1;
                        }
                        if let Some(trail) = trailing {
                            let idx = builder.push_insertion(
                                trail.file,
                                trail.into_insert_claim(),
                                None,
                                files,
                            )?;
                            group_members.push(GroupMember::Insert(idx));
                            insertions_emitted += 1;
                        } else {
                            m4_omissions += 1;
                        }
                        if group_members.len() == 2 {
                            builder.push_insert_group(group_members);
                            wraps_emitted += 1;
                        } else if !group_members.is_empty() {
                            wraps_emitted += 1;
                        }
                    }
                    WrapPlan::Refuse { file: rf, lo, hi, reason, tiers: rtier, macro_site } => {
                        let movers = collect_block_movers_or_root(
                            ast,
                            sm,
                            rec.chain_op.decl,
                            root_rec.chain_op.decl,
                            keys,
                            &mut file_cache,
                            &ties,
                            basis,
                        )?;
                        for (&k, disp) in &movers {
                            builder.ensure_subject(k, disp.clone());
                        }
                        let mover_keys: Vec<Digest> = movers.keys().copied().collect();
                        builder.push_refuse(
                            rf,
                            lo,
                            hi,
                            reason,
                            mover_keys.clone(),
                            mover_keys,
                            rtier,
                            macro_site,
                            files,
                        )?;
                        refused += 1;
                    }
                }
            }
        }
    }

    record_m1b_counters(
        builder,
        runs_planned,
        wraps_emitted,
        insertions_emitted,
        m4_omissions,
        refused,
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Internal helpers

fn record_m1b_counters(
    builder: &mut MigrateClaimBuilder,
    runs: u64,
    wraps: u64,
    insertions: u64,
    m4_omissions: u64,
    refused: u64,
) {
    builder.add_counter("m4.m1b.runs", runs);
    builder.add_counter("m4.m1b.wraps", wraps);
    builder.add_counter("m4.m1b.insertions", insertions);
    builder.add_counter("m4.m1b.m4_omissions", m4_omissions);
    builder.add_counter("m4.m1b.refused", refused);
}

/// Appends `piece` to `out`, merging adjacent `Piece::Literal`s so `spec/edits.md`
/// §4.7 ("no two literals adjacent") always holds.
fn push_piece(out: &mut Vec<Piece>, piece: Piece) {
    if let Piece::Literal(bytes) = piece {
        if bytes.is_empty() {
            return;
        }
        if let Some(Piece::Literal(prev)) = out.last_mut() {
            prev.extend_from_slice(&bytes);
            return;
        }
        out.push(Piece::Literal(bytes));
    } else {
        out.push(piece);
    }
}

/// Builds one wrap half's complete `Piece` sequence: `"} "` * `chain.len()`
/// followed by each opening's header copy (with `root_name` on `chain[0]`),
/// separated by `" "`.
fn build_wrap_half_pieces(
    unit: &Unit<'_>,
    chain: &[ChainOpening],
    root_name: &[Vec<u8>],
) -> Result<Vec<Piece>, String> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut closes = Vec::with_capacity(chain.len() * 2);
    for _ in chain {
        closes.extend_from_slice(b"} ");
    }
    push_piece(&mut pieces, Piece::Literal(closes));

    for (idx, op) in chain.iter().enumerate() {
        if idx > 0 {
            push_piece(&mut pieces, Piece::Literal(b" ".to_vec()));
        }
        let override_name = (idx == 0).then_some(root_name);
        for p in build_header_copy_pieces(unit, op, override_name)? {
            push_piece(&mut pieces, p);
        }
    }
    Ok(pieces)
}

/// Builds header pieces from Kiln's AST row for an owned-macro opening whose
/// header/braces live inside a macro body (`09` §9.3 row 1).
fn build_synthetic_header_pieces(
    ast: &Ast,
    opening: &ChainOpening,
    name_override: Option<&[Vec<u8>]>,
) -> Result<Vec<Piece>, String> {
    let inner_ext = ast
        .decl_extents
        .get(opening.decl)
        .ok_or_else(|| format!("missing DeclExtent for {:?}", opening.decl))?;
    // Collect nested-form components sharing this brace pair, outermost first.
    let mut comps: Vec<DeclId> = vec![opening.decl];
    let mut cur = ast.decls.get(opening.decl).ctx();
    while let Some(p) = cur {
        if ast.decls.get(p).kind() != DeclKind::Namespace {
            break;
        }
        let Some(pext) = ast.decl_extents.get(p) else { break };
        if pext.body != inner_ext.body {
            break;
        }
        comps.push(p);
        if opening.root_name_decl == Some(p) {
            break;
        }
        cur = ast.decls.get(p).ctx();
    }
    comps.reverse();

    let mut pieces: Vec<Piece> = Vec::new();
    for (i, &c) in comps.iter().enumerate() {
        let ns = ast.decls.namespace(c);
        let is_inline = ns.is_some_and(NamespaceData::is_inline);
        let is_anon =
            ns.is_some_and(|n| n.flags & NamespaceData::ANONYMOUS != 0) || ast.decls.get(c).name().is_empty();
        if i == 0 {
            if is_inline {
                push_piece(&mut pieces, Piece::Literal(b"inline namespace ".to_vec()));
            } else {
                push_piece(&mut pieces, Piece::Literal(b"namespace ".to_vec()));
            }
            if let Some(over) = name_override {
                for p in qualified_name_pieces(over) {
                    push_piece(&mut pieces, p);
                }
                push_piece(&mut pieces, Piece::Literal(b" ".to_vec()));
            } else if !is_anon {
                let mut name = String::new();
                ast.write_decl_name(c, false, &mut name);
                push_piece(
                    &mut pieces,
                    Piece::Identifier { text: name.into_bytes(), key: None },
                );
                push_piece(&mut pieces, Piece::Literal(b" ".to_vec()));
            }
        } else {
            // Trim trailing space emitted after component 0 before `::`.
            if let Some(Piece::Literal(prev)) = pieces.last_mut()
                && prev.ends_with(b" ")
            {
                prev.pop();
                if prev.is_empty() {
                    pieces.pop();
                }
            }
            if is_inline {
                push_piece(&mut pieces, Piece::Literal(b"::inline ".to_vec()));
            } else {
                push_piece(&mut pieces, Piece::Literal(b"::".to_vec()));
            }
            let mut name = String::new();
            ast.write_decl_name(c, false, &mut name);
            push_piece(&mut pieces, Piece::Identifier { text: name.into_bytes(), key: None });
            push_piece(&mut pieces, Piece::Literal(b" ".to_vec()));
        }
    }
    push_piece(&mut pieces, Piece::Literal(b"{".to_vec()));
    Ok(pieces)
}

/// Lexes `&text[lo..hi]` to find the file byte ranges of its first and last
/// preprocessing tokens.
fn run_boundary_tokens(text: &str, lo: u64, hi: u64) -> Option<(TokenRange, TokenRange)> {
    let slice = text.get(lo as usize..hi as usize)?;
    let vsm = SourceManager::new();
    let vfile = vsm.add_virtual("<wrap-run>", slice.to_owned()).ok()?;
    let interner = Interner::new();
    let base = vsm.loc(vfile, 0);
    let mut lx = Lexer::new(&vsm, &interner, vfile, base, LexOptions::new(Std::Cxx26));
    let mut first: Option<TokenRange> = None;
    let mut last: Option<TokenRange> = None;
    loop {
        let tok = lx.next();
        if tok.kind == TokKind::Eof {
            break;
        }
        let (_, tlo) = vsm.offset_of(tok.span.lo)?;
        let (_, thi) = vsm.offset_of(tok.span.hi)?;
        if tlo < thi {
            let tr = TokenRange { lo: lo + u64::from(tlo), hi: lo + u64::from(thi) };
            if first.is_none() {
                first = Some(tr);
            }
            last = Some(tr);
        }
    }
    Some((first?, last?))
}

/// Byte offset immediately after the first token starting at `lo` in `&text[lo..hi]`.
fn first_token_hi(text: &str, lo: u64, hi: u64) -> Option<u64> {
    let slice = text.get(lo as usize..hi as usize)?;
    let vsm = SourceManager::new();
    let vfile = vsm.add_virtual("<anchor>", slice.to_owned()).ok()?;
    let interner = Interner::new();
    let base = vsm.loc(vfile, 0);
    let mut lx = Lexer::new(&vsm, &interner, vfile, base, LexOptions::new(Std::Cxx26));
    let tok = lx.next();
    if tok.kind == TokKind::Eof {
        return None;
    }
    let (_, thi) = vsm.offset_of(tok.span.hi)?;
    (thi > 0).then_some(lo + u64::from(thi))
}

/// Given `after_last_tok` on a preprocessing directive line (`#include ...`),
/// scans across trailing horizontal whitespace, comments, and line splices to
/// the byte offset immediately after the directive's terminating line ending
/// (`spec/edits.md` §4.2).
fn next_line_after_directive(bytes: &[u8], after_last_tok: u64) -> Option<u64> {
    let mut i = usize::try_from(after_last_tok).ok()?;
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | 0x0b | 0x0c => i += 1,
            b'\r' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    return Some((i + 2) as u64);
                }
                return Some((i + 1) as u64);
            }
            b'\n' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\r' {
                    return Some((i + 2) as u64);
                }
                return Some((i + 1) as u64);
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    i += 1;
                }
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                i += 2;
                let mut closed = false;
                while i + 1 < bytes.len() {
                    if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        i += 2;
                        closed = true;
                        break;
                    }
                    i += 1;
                }
                if !closed {
                    return None;
                }
            }
            b'\\' => {
                // Line splice: `\` + `[ \t\f\v]*` + line ending.
                let mut j = i + 1;
                while j < bytes.len() && matches!(bytes[j], b' ' | b'\t' | 0x0b | 0x0c) {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'\r' {
                    i = if j + 1 < bytes.len() && bytes[j + 1] == b'\n' { j + 2 } else { j + 1 };
                } else if j < bytes.len() && bytes[j] == b'\n' {
                    i = if j + 1 < bytes.len() && bytes[j + 1] == b'\r' { j + 2 } else { j + 1 };
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    }
    None
}

/// Returns `true` iff namespace opening `d` explicitly wrote the `inline`
/// keyword in its own header (`inline namespace v1 {` or `namespace a::inline v1 {`).
fn opening_wrote_inline_keyword(
    sm: &SourceManager,
    ast: &Ast,
    d: DeclId,
    ext: &DeclExtent,
    open_file: FileId,
    open_offset: u64,
) -> bool {
    let text = sm.text(open_file);
    // If `ext.qual` is valid, `d` is a later component of a C++20 nested-form
    // opening (`namespace a::inline b {`): check for `inline` between the last
    // `::` before `ext.name` and `ext.name`.
    if ext.qual.is_valid() {
        let Some((nf, nlo, _)) = opening_file_span(sm, ext.name) else {
            return ast.decls.namespace(d).is_some_and(NamespaceData::is_inline);
        };
        if nf != open_file || nlo <= open_offset {
            return false;
        }
        let Some(slice) = text.get(open_offset as usize..nlo as usize) else {
            return false;
        };
        return slice_has_inline_after_last_coloncolon(slice);
    }

    // First/only component (`inline namespace v1 {`): check before `namespace`
    // (or in `[open_offset, name_lo)`).
    let end = opening_file_span(sm, ext.name)
        .filter(|&(nf, nlo, _)| nf == open_file && nlo > open_offset)
        .map(|(_, nlo, _)| nlo)
        .or_else(|| {
            opening_file_span(sm, ext.body)
                .filter(|&(bf, blo, _)| bf == open_file && blo > open_offset)
                .map(|(_, blo, _)| blo)
        });
    if let Some(end) = end
        && let Some(slice) = text.get(open_offset as usize..end as usize)
        && slice_has_inline_before_namespace(slice)
    {
        return true;
    }
    // Also check macro-spelled `inline` at `ext.full.lo` (`#define INLINE inline`).
    if ext.full.lo.is_macro() {
        let sp = sm.spelling_loc(ext.full.lo);
        if let Some((sf, slo)) = sm.offset_of(sp)
            && sm.text(sf).get(slo as usize..).is_some_and(|s| s.starts_with("inline"))
        {
            return true;
        }
    }
    false
}

fn slice_has_inline_before_namespace(slice: &str) -> bool {
    let vsm = SourceManager::new();
    let Ok(vfile) = vsm.add_virtual("<ns-inline>", slice.to_owned()) else {
        return false;
    };
    let interner = Interner::new();
    let base = vsm.loc(vfile, 0);
    let mut lx = Lexer::new(&vsm, &interner, vfile, base, LexOptions::new(Std::Cxx26));
    loop {
        let tok = lx.next();
        match tok.kind {
            TokKind::Eof => return false,
            _ => {
                if let (Some((_, lo)), Some((_, hi))) =
                    (vsm.offset_of(tok.span.lo), vsm.offset_of(tok.span.hi))
                {
                    match slice.get(lo as usize..hi as usize) {
                        Some("namespace") => return false,
                        Some("inline") => return true,
                        _ => {}
                    }
                }
            }
        }
    }
}

fn slice_has_inline_after_last_coloncolon(slice: &str) -> bool {
    let vsm = SourceManager::new();
    let Ok(vfile) = vsm.add_virtual("<ns-nested-inline>", slice.to_owned()) else {
        return false;
    };
    let interner = Interner::new();
    let base = vsm.loc(vfile, 0);
    let mut lx = Lexer::new(&vsm, &interner, vfile, base, LexOptions::new(Std::Cxx26));
    let mut seen_inline_since_cc = false;
    loop {
        let tok = lx.next();
        match tok.kind {
            TokKind::Eof => return seen_inline_since_cc,
            TokKind::Punct(Punct::ColonColon) => seen_inline_since_cc = false,
            _ => {
                if let (Some((_, lo)), Some((_, hi))) =
                    (vsm.offset_of(tok.span.lo), vsm.offset_of(tok.span.hi))
                    && slice.get(lo as usize..hi as usize) == Some("inline")
                {
                    seen_inline_since_cc = true;
                }
            }
        }
    }
}

fn opening_body_bounds(
    sm: &SourceManager,
    file: FileId,
    body: Span,
    open_offset: u64,
    close_offset: u64,
) -> (u64, u64) {
    let Some((bf, brace_lo, brace_hi)) = opening_file_span(sm, body) else {
        return (open_offset, close_offset);
    };
    if bf != file || brace_hi <= brace_lo {
        return (open_offset, close_offset);
    }
    let text = sm.text(file).as_bytes();
    let body_lo = if (brace_lo as usize) < text.len() && text[brace_lo as usize] == b'{' {
        brace_lo + 1
    } else {
        brace_lo
    };
    let body_hi = if brace_hi > 0
        && (brace_hi as usize) <= text.len()
        && text[brace_hi as usize - 1] == b'}'
    {
        brace_hi - 1
    } else {
        brace_hi
    };
    if open_offset <= body_lo && body_lo <= body_hi && body_hi <= close_offset {
        (body_lo, body_hi)
    } else {
        (open_offset, close_offset)
    }
}

fn is_owned_macro_opening(
    sm: &SourceManager,
    decl_loc: Loc,
    full: Span,
    body: Span,
    file_cache: &mut FileCache<'_>,
) -> bool {
    let mut macro_tokens = 0u32;
    for l in [decl_loc, full.lo, body.lo, body.hi] {
        if !l.is_macro() {
            continue;
        }
        macro_tokens += 1;
        let sp = sm.spelling_loc(l);
        let owned = sp.is_valid() && sm.offset_of(sp).is_some_and(|(f, _)| file_cache.is_owned(f));
        if !owned {
            return false;
        }
    }
    macro_tokens > 0
}

fn directive_offsets(sm: &SourceManager, hash: Loc, end: Loc) -> Option<(FileId, u64, u64)> {
    if !hash.is_valid() || !end.is_valid() || hash.is_macro() || end.is_macro() {
        return None;
    }
    let (f1, lo) = sm.offset_of(hash)?;
    let (f2, hi) = sm.offset_of(end)?;
    (f1 == f2 && lo <= hi).then_some((f1, u64::from(lo), u64::from(hi)))
}

fn file_span_allow_empty(sm: &SourceManager, span: Span) -> Option<(FileId, u64, u64)> {
    if !span.lo.is_valid() || !span.hi.is_valid() {
        return None;
    }
    let lo_loc = if span.lo.is_macro() { sm.expansion_span(span.lo).lo } else { span.lo };
    let hi_loc = if span.hi.is_macro() { sm.expansion_span(span.hi).hi } else { span.hi };
    let (f1, lo) = sm.offset_of(lo_loc)?;
    let (f2, hi) = sm.offset_of(hi_loc)?;
    (f1 == f2 && lo <= hi).then_some((f1, u64::from(lo), u64::from(hi)))
}

fn bucket_include_spans<V>(
    unit: &Unit<'_>,
    wanted: &BTreeMap<FileId, V>,
) -> HashMap<FileId, Vec<(u64, u64)>> {
    let mut out: HashMap<FileId, Vec<(u64, u64)>> = HashMap::new();
    let Some(pp) = unit.pp_record() else {
        return out;
    };
    let sm = unit.sm();
    for inc in pp.incs() {
        if inc.source != DefSource::File {
            continue;
        }
        if let Some((f, lo, hi)) = directive_offsets(sm, inc.hash, inc.end)
            && wanted.contains_key(&f)
        {
            out.entry(f).or_default().push((lo, hi));
        }
    }
    for v in out.values_mut() {
        v.sort_unstable();
        v.dedup();
    }
    out
}

/// Returns `Some((file, lo, hi))` iff `span` is a clean tier-0 file range (a
/// plain declaration or whole macro invocation whose start is at the start of
/// every expansion it is in and whose end is at the end of every expansion it
/// is in; `09` §5.3).
fn tier0_member_file_range(sm: &SourceManager, span: Span) -> Option<(FileId, u64, u64)> {
    if !span.lo.is_valid() || !span.hi.is_valid() {
        return None;
    }
    let lo_file = sm.file_loc_at_macro_start(span.lo)?;
    let hi_file = sm.file_loc_at_macro_end(span.hi)?;
    sm.same_entry_distance(lo_file, hi_file)?;
    let (f1, lo) = sm.offset_of(lo_file)?;
    let (f2, hi) = sm.offset_of(hi_file)?;
    (f1 == f2 && lo < hi).then_some((f1, u64::from(lo), u64::from(hi)))
}

/// Distinguishes `crossing` (starts in one expansion and ends outside it, or
/// vice versa) from `macro_body` (both ends lie inside the same macro body
/// without covering the whole invocation).
fn classify_member_macro_refusal(sm: &SourceManager, span: Span) -> Reason {
    if span.lo.is_macro()
        && span.hi.is_macro()
        && sm.expansion_loc(span.lo) == sm.expansion_loc(span.hi)
    {
        Reason::MacroBody
    } else {
        Reason::Crossing
    }
}

fn member_macro_refusal_anchor(
    unit: &Unit<'_>,
    span: Span,
    fallback_file: FileId,
) -> (FileId, u64, u64, u64, Option<MacroSite>) {
    if span.lo.is_macro()
        && let Some((inv_f, inv_lo, inv_hi)) = invocation_range(unit, span.lo)
    {
        let ms = invocation_macro_site(unit, span.lo, inv_f);
        return (inv_f, inv_lo, inv_hi, tiers::T2, ms);
    }
    if let Some(r) = ranges::file_range(unit, span.lo, span.lo) {
        return (r.file, u64::from(r.lo), u64::from(r.hi), tiers::T0, None);
    }
    if span.hi.is_macro()
        && let Some((inv_f, inv_lo, inv_hi)) = invocation_range(unit, span.hi)
    {
        let ms = invocation_macro_site(unit, span.hi, inv_f);
        return (inv_f, inv_lo, inv_hi, tiers::T2, ms);
    }
    (fallback_file, 0, 0, tiers::T0, None)
}

/// Classifies a member-level basis refusal (`rf.lo > open_offset`) into its
/// exact `09` §5.3 `Reason` (`mixed_expansion`, `linkage_block`, `include_split`,
/// or `mixed_declaration`).
#[allow(clippy::too_many_arguments)]
fn classify_member_basis_refusal(
    unit: &Unit<'_>,
    ast: &Ast,
    sm: &SourceManager,
    ns_decl: DeclId,
    file: FileId,
    lo: u64,
    hi: u64,
    kind: BlockRefusalKind,
    file_incs: &[(u64, u64)],
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
) -> (Reason, u64, Option<MacroSite>) {
    if kind == BlockRefusalKind::MacroBody {
        // Member-level `BlockRefusalKind::MacroBody` comes from a mixed macro
        // expansion (`09` §5.3 `mixed_expansion`).
        for m in ast.decls.members(ns_decl) {
            if let Some(ext) = ast.decl_extents.get(m)
                && ext.full.lo.is_macro()
                && opening_file_span(sm, ext.full) == Some((file, lo, hi))
            {
                let ms = invocation_macro_site(unit, ext.full.lo, file);
                return (Reason::MixedExpansion, tiers::T2, ms);
            }
        }
        return (Reason::MixedExpansion, tiers::T0, None);
    }
    if kind == BlockRefusalKind::UnkeyedUnit {
        return (Reason::UnkeyedUnit, tiers::T0, None);
    }

    // `BlockRefusalKind::IncludeSplit` at member level covers four cases:
    // 1. Linkage specification / export block (`extern "C" { ... }`) -> `linkage_block`.
    for m in ast.decls.members(ns_decl) {
        if matches!(ast.decls.get(m).kind(), DeclKind::LinkageSpec | DeclKind::Export)
            && let Some(ext) = ast.decl_extents.get(m)
            && opening_file_span(sm, ext.full) == Some((file, lo, hi))
        {
            return (Reason::LinkageBlock, tiers::T0, None);
        }
    }

    // 2. Member-level `#include` directive -> `include_split`.
    if file_incs.binary_search(&(lo, hi)).is_ok() {
        return (Reason::IncludeSplit, tiers::T0, None);
    }

    // 3. Multi-declarator declaration in the same inclusion declaring >= 2 distinct
    //    units at `(lo, hi)` (`constexpr int stayer = 1, mover = 2;`) -> `mixed_declaration`.
    let mut by_incl: HashMap<Loc, BTreeSet<Digest>> = HashMap::new();
    for m in ast.decls.members(ns_decl) {
        if is_synthetic_or_invalid(ast, m)
            || matches!(
                ast.decls.get(m).kind(),
                DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export
            )
        {
            continue;
        }
        for ext in ast.decl_extents.rows_of(m) {
            if opening_file_span(sm, ext.full) != Some((file, lo, hi)) {
                continue;
            }
            let exp_lo =
                if ext.full.lo.is_macro() { sm.expansion_loc(ext.full.lo) } else { ext.full.lo };
            let incl = sm.entry_bounds(exp_lo).map_or(exp_lo, |(b, _)| b);
            let ent = namespace_scope_unit(ast, keys, m);
            if let Some(k) = unit_key(ast, sm, keys, file_cache, ent) {
                let set = by_incl.entry(incl).or_default();
                set.insert(k);
                if set.len() >= 2 {
                    return (Reason::MixedDeclaration, tiers::T0, None);
                }
            }
        }
    }

    // 4. Otherwise: one text read two ways across observers or inclusions -> `include_split`.
    (Reason::IncludeSplit, tiers::T0, None)
}

struct DirectMemberInfo {
    lo: u64,
    hi: u64,
    key: Digest,
    display: String,
    is_stay: bool,
    is_tier0_range: bool,
    full_span: Span,
}

#[allow(clippy::too_many_arguments)]
fn collect_direct_members_with_spans<L: BasisPartLoader>(
    ast: &Ast,
    sm: &SourceManager,
    ns_decl: DeclId,
    file: FileId,
    body_lo: u64,
    body_hi: u64,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    ties: &FriendTies,
    basis: &mut BasisLookup<'_, L>,
) -> Result<Vec<DirectMemberInfo>, String> {
    let mut out = Vec::new();
    for m in ast.decls.members(ns_decl) {
        if is_synthetic_or_invalid(ast, m) {
            continue;
        }
        let mk = ast.decls.get(m).kind();
        if matches!(
            mk,
            DeclKind::Namespace
                | DeclKind::UsingDirective
                | DeclKind::Using
                | DeclKind::UsingShadow
                | DeclKind::UsingEnum
                | DeclKind::NamespaceAlias
                | DeclKind::StaticAssert
                | DeclKind::AccessSpec
                | DeclKind::Empty
        ) {
            continue;
        }
        if matches!(mk, DeclKind::LinkageSpec | DeclKind::Export) {
            // Braceless or braced linkage spec at member level.
            if let Some(ext) = ast.decl_extents.get(m)
                && let Some((mf, mlo, mhi)) = opening_file_span(sm, ext.full)
                && mf == file
                && body_lo <= mlo
                && mlo < mhi
                && mhi <= body_hi
            {
                let is_t0 = tier0_member_file_range(sm, ext.full).is_some();
                let mut stack = vec![m];
                while let Some(c) = stack.pop() {
                    for sub in ast.decls.members(c) {
                        if is_synthetic_or_invalid(ast, sub) {
                            continue;
                        }
                        if matches!(
                            ast.decls.get(sub).kind(),
                            DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export
                        ) {
                            stack.push(sub);
                            continue;
                        }
                        let ent = namespace_scope_unit(ast, keys, sub);
                        if let Some(k) = unit_key(ast, sm, keys, file_cache, ent) {
                            let is_stay = basis.is_stay(&k)?;
                            let mut disp = slip_digest::display_name(ast, ent);
                            if disp.is_empty() {
                                disp = format!("{k}");
                            }
                            out.push(DirectMemberInfo {
                                lo: mlo,
                                hi: mhi,
                                key: k,
                                display: disp,
                                is_stay,
                                is_tier0_range: is_t0,
                                full_span: ext.full,
                            });
                        }
                    }
                }
            }
            continue;
        }

        let ent = namespace_scope_unit(ast, keys, m);
        let Some(k) = unit_key(ast, sm, keys, file_cache, ent) else {
            continue;
        };
        let is_stay = basis.is_stay(&k)?;
        let mut disp = slip_digest::display_name(ast, ent);
        if disp.is_empty() {
            disp = format!("{k}");
        }
        for ext in ast.decl_extents.rows_of(m) {
            if let Some((mf, mlo, mhi)) = opening_file_span(sm, ext.full)
                && mf == file
                && body_lo <= mlo
                && mlo < mhi
                && mhi <= body_hi
            {
                let is_t0 = tier0_member_file_range(sm, ext.full).is_some();
                out.push(DirectMemberInfo {
                    lo: mlo,
                    hi: mhi,
                    key: k,
                    display: disp.clone(),
                    is_stay,
                    is_tier0_range: is_t0,
                    full_span: ext.full,
                });
                if let Some(friends) = ties.by_class.get(&k) {
                    for &fk in friends {
                        let f_stay = basis.is_stay(&fk)?;
                        out.push(DirectMemberInfo {
                            lo: mlo,
                            hi: mhi,
                            key: fk,
                            display: format!("{fk}"),
                            is_stay: f_stay,
                            is_tier0_range: is_t0,
                            full_span: ext.full,
                        });
                    }
                }
            }
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn collect_block_movers_or_root<L: BasisPartLoader>(
    ast: &Ast,
    sm: &SourceManager,
    block_decl: DeclId,
    root_decl: DeclId,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    ties: &FriendTies,
    basis: &mut BasisLookup<'_, L>,
) -> Result<BTreeMap<Digest, String>, String> {
    let movers = collect_block_movers(ast, sm, block_decl, keys, file_cache, ties, basis)?;
    if !movers.is_empty() || block_decl == root_decl {
        return Ok(movers);
    }
    collect_block_movers(ast, sm, root_decl, keys, file_cache, ties, basis)
}

/// Computes maximal stayer runs for an `AllStayers` opening under a renaming
/// owned macro (`09` §9.3 row 1, `p05b`).
fn compute_all_stayers_runs<T>(
    members: &[DirectMemberInfo],
    _recs: &[T],
    _parent: &[Option<usize>],
    _idx: usize,
    file_incs: &[(u64, u64)],
    file_bytes: &[u8],
) -> Vec<StayerRun> {
    let mut stayers: Vec<(u64, u64, Digest)> =
        members.iter().filter(|m| m.is_stay).map(|m| (m.lo, m.hi, m.key)).collect();
    if stayers.is_empty() {
        return Vec::new();
    }
    stayers.sort_unstable();
    stayers.dedup();

    let mut runs: Vec<StayerRun> = Vec::new();
    let mut cur_lo = stayers[0].0;
    let mut cur_hi = stayers[0].1;
    let mut cur_is_inc = file_incs.binary_search(&(cur_lo, cur_hi)).is_ok();
    let mut cur_keys: BTreeSet<Digest> = BTreeSet::from([stayers[0].2]);

    for &(lo, hi, key) in &stayers[1..] {
        let next_is_inc = file_incs.binary_search(&(lo, hi)).is_ok();
        let merges = if lo == cur_lo && hi == cur_hi {
            true
        } else if cur_is_inc || next_is_inc {
            false
        } else if lo <= cur_hi {
            true
        } else {
            let g_lo = usize::try_from(cur_hi).unwrap_or(usize::MAX);
            let g_hi = usize::try_from(lo).unwrap_or(usize::MAX);
            g_hi <= file_bytes.len() && is_only_ws_and_comments(&file_bytes[g_lo..g_hi])
        };
        if merges {
            cur_hi = cur_hi.max(hi);
            cur_keys.insert(key);
        } else {
            runs.push(StayerRun { lo: cur_lo, hi: cur_hi, keys: cur_keys.into_iter().collect() });
            cur_lo = lo;
            cur_hi = hi;
            cur_is_inc = next_is_inc;
            cur_keys = BTreeSet::from([key]);
        }
    }
    runs.push(StayerRun { lo: cur_lo, hi: cur_hi, keys: cur_keys.into_iter().collect() });
    runs
}

/// Returns `true` iff `slice` consists solely of ASCII whitespace and C++ comments.
fn is_only_ws_and_comments(slice: &[u8]) -> bool {
    let mut i = 0;
    while i < slice.len() {
        match slice[i] {
            b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c => {
                i += 1;
            }
            b'/' if i + 1 < slice.len() && slice[i + 1] == b'/' => {
                i += 2;
                while i < slice.len() && slice[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < slice.len() && slice[i + 1] == b'*' => {
                i += 2;
                let mut closed = false;
                while i + 1 < slice.len() {
                    if slice[i] == b'*' && slice[i + 1] == b'/' {
                        i += 2;
                        closed = true;
                        break;
                    }
                    i += 1;
                }
                if !closed {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}
