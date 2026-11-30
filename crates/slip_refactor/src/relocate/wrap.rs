//! Shared namespace wrap & header-copy routine (`docs/design/09-namespace-migration.md`
//! §5.1–§5.5, §8, §9.3, §11.2–§11.3, §17.1 row 9; `docs/design/08-transform-api-v1.md`
//! §4.9 rules 1–4; `spec/migrate.md` §10; work package WP-194 / M4-M1b).
//!
//! Exports one shared wrap & header-copy implementation:
//! - [`build_header_copy_pieces`] — builds the reopening header pieces of one
//!   namespace opening from its own header ranges (`Piece::Copy` around the
//!   replaced root name token as structured `Piece::Identifier`, preserving
//!   `inline`, attributes, and nested-form tails), or, for an opening written by
//!   an owned macro whose header is exactly `[inline] namespace name {`, from
//!   the macro's written tokens (`09` §9.3 row 1; WP-194 fix round 1, ruling 4);
//! - [`plan_wrap`] — given an enclosing opening chain (`outermost..=innermost`),
//!   a [`WrapTarget`] (one member or maximal stayer run), `outer_name`, and
//!   `reopen_name`, returns either the insertion halves (one or two, indivisible
//!   when two; which may be moved or omitted is the [`EmptyBlocks`] mode) or a
//!   §5.3 refusal;
//! - [`plan_wrap_member`] — single-member entry point matching what `08` §4.9
//!   `reopen(member, namespace_name)` needs;
//! - [`plan_wraps`] — M4-M1b map-phase claim writer called alongside
//!   [`super::blocks::plan_blocks`] in [`super::blocks::plan_unit`].

use std::collections::{BTreeMap, BTreeSet, HashMap};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::lex::{Interner, LexOptions, Lexer, Std, TokKind};
use slip_kiln::kiln::pp::{CondIx, CondKind, CondOutcome, DefSource, IncContext, StackKind};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager, Span};
use slip_kiln::ranges;
use slip_kiln::sites::{Located, Reason as SiteReason, Sites};
use slip_model::edits::{
    GroupMember, InsertClaim, InsertStance, KeyId, MacroSite, Piece, Place, Reason, Side,
    TokenRange, tiers,
};
use slip_model::migrate::{
    BASIS_EXT_NS_WRAP_META, BASIS_FILE_EXT_MIXED_ROOT_MOVERS, BasisLookup, BasisPartLoader,
    BlockDecision, BlockDisposition, BlockRefusalKind, MigrateRule, MixedRootMovers,
    NsWrapMetaBasis, StayerRun,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, FileRef};

use super::blocks::{
    MigrateClaimBuilder, collect_block_movers, invocation_macro_site, invocation_range,
    opening_anchor, opening_file_span, opening_forbids_multi_component_tail, opening_start,
    owned_macro_body_token, rule_new_tail,
};
use super::opening::{
    HeaderTok, OpeningWriter, header_has_directive, name_copy_range, opening_writer,
    opening_writes_inline, owned_macro_header,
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
    /// Who writes this opening's name, first token and braces (WP-194 fix round 1,
    /// ruling 1: one predicate for every site). M4 omits a half only at a
    /// [`OpeningWriter::File`] opening; a header that is not bytes of the file is
    /// respelled only for an [`OpeningWriter::OwnedMacro`] opening whose header is
    /// exactly `[inline] namespace name {` (ruling 4), and refused otherwise.
    pub writer: OpeningWriter,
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

/// One component of a namespace name a wrap writes (`08` §4.9 rule 2): an
/// identifier piece, with the key of the namespace it is meant to denote when the
/// caller has one (the piece then carries that key and verify checks the name).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameComponent {
    /// The identifier; not empty.
    pub text: Vec<u8>,
    /// The namespace the component denotes, if the caller keys it.
    pub key: Option<KeyId>,
}

impl NameComponent {
    /// The unkeyed components of `path` (`[b"acme"]` for `acme`).
    pub fn unkeyed(path: &[Vec<u8>]) -> Vec<NameComponent> {
        path.iter().map(|t| NameComponent { text: t.clone(), key: None }).collect()
    }
}

/// How a wrap treats a block the run would leave empty (`09` §5.1 M4;
/// `08` §4.9 rule 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyBlocks {
    /// Always write both halves (M3), whatever they leave empty.
    Keep,
    /// `09` §5.1 M4: omit a half only when the run is the first (or last) thing
    /// in the root's own opening, a file-written one; a deeper run always gets
    /// the full wrap (an empty inner block declares nothing). The migration's
    /// mode.
    RootOnly,
    /// `08` §4.9 rule 1: at any depth, a run at the start (end) of an opening
    /// moves the half before that opening's header (after its closing brace),
    /// closing and reopening one level fewer; at the root the half is omitted.
    /// Only file-written openings are moved past. The routine's mode.
    Avoid,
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
    /// Every expansion whose outermost invocation is written in the file, as
    /// `(inclusion base, offset, ExpIx)` sorted, made on first use (class D,
    /// [`FileCondMap::header_macros_change`]).
    macro_rows: std::cell::OnceCell<Vec<(u32, u64, u32)>>,
}

impl FileCondMap {
    /// Builds the conditional map for `file` from `unit.pp_record()`.
    pub fn build(unit: &Unit<'_>, file: FileId) -> Self {
        type RawCond = (u64, u64, CondKind, u32, Option<(u64, u64)>);
        let Some(pp) = unit.pp_record() else {
            return FileCondMap::default();
        };
        let sm = unit.sm();
        let mut raw: Vec<RawCond> = Vec::new();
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

        FileCondMap {
            events,
            directive_ranges,
            skipped_spans,
            macro_rows: std::cell::OnceCell::new(),
        }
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

    /// The expansions written in the header of `op` (`op.open_offset..op.body_lo` of
    /// this map's file, in the inclusion holding the opening), with every expansion
    /// nested in them, and that inclusion's base: from Kiln's preprocessing record
    /// (class D). `None` without a record or an opening location.
    pub fn header_expansions(
        &self,
        unit: &Unit<'_>,
        op: &ChainOpening,
    ) -> Option<(u32, Vec<slip_kiln::kiln::pp::ExpIx>)> {
        let pp = unit.pp_record()?;
        let sm = unit.sm();
        let ext = unit.ast().decl_extents.get(op.decl)?;
        let hl = sm.expansion_loc(ext.full.lo);
        let (hf, hoff) = sm.offset_of(hl)?;
        if hf != op.file {
            return None;
        }
        let hb = hl.to_raw() - hoff;
        let rows = self.macro_rows.get_or_init(|| {
            let mut rows: Vec<(u32, u64, u32)> = Vec::new();
            for (i, e) in pp.exps().iter().enumerate() {
                let l = sm.expansion_loc(e.name);
                if let Some((f, off)) = sm.offset_of(l)
                    && f == op.file
                {
                    rows.push((l.to_raw() - off, u64::from(off), i as u32));
                }
            }
            rows.sort_unstable();
            rows
        });
        let start = rows.partition_point(|&(b, off, _)| (b, off) < (hb, op.open_offset));
        let exps = rows[start..]
            .iter()
            .take_while(|&&(b, off, _)| b == hb && off < op.body_lo)
            .map(|&(_, _, e)| slip_kiln::kiln::pp::ExpIx::from_index(e as usize))
            .collect();
        Some((hb, exps))
    }

    /// Class D (WP-194 fix round 2, ruling 7): whether a copy at byte `at` of the
    /// header of `op` (in this map's file, `op.open_offset..op.body_lo`) would not
    /// mean what the header means. Read from Kiln's preprocessing record alone,
    /// never by lexing: every expansion whose outermost invocation is written in
    /// the header (and every expansion nested in it) must
    ///
    /// - not be a builtin's (`_Pragma`, `__LINE__`, `__COUNTER__`, ...: R-D2), and
    /// - expand a definition still in effect at `at`: no `#define`, `#undef` or
    ///   `pop_macro` of its name lies between the header's end and `at`, in this
    ///   inclusion of the file or in one it includes there (R-D1).
    ///
    /// `true` (refuse) also when the unit has no record, or a record with gaps
    /// while the header holds an expansion.
    pub fn header_macros_change(&self, unit: &Unit<'_>, op: &ChainOpening, at: u64) -> bool {
        let Some(pp) = unit.pp_record() else { return true };
        let sm = unit.sm();
        let Some((hb, exps)) = self.header_expansions(unit, op) else { return true };
        let mut names = BTreeSet::new();
        for &e in &exps {
            let def = pp.def(pp.exp(e).def);
            if def.source == DefSource::Builtin {
                return true;
            }
            names.insert(def.def.name());
        }
        if exps.is_empty() {
            return false;
        }
        if !pp.is_complete() {
            return true;
        }
        // Whether the event at `l` happens between the header's end and `at` in this
        // inclusion: walked out through the inclusions holding it to this one.
        let between = |mut l: Loc| -> bool {
            for _ in 0..4096 {
                let fl = sm.expansion_loc(l);
                let Some((f, off)) = sm.offset_of(fl) else { return true };
                if f == op.file && fl.to_raw() - off == hb {
                    return op.body_lo <= u64::from(off) && u64::from(off) < at;
                }
                match pp.inclusion_of(sm, fl) {
                    IncContext::Inclusion(i) => l = pp.inc(i).hash,
                    _ => return false,
                }
            }
            true
        };
        pp.defs().iter().any(|d| {
            d.source == DefSource::File && names.contains(&d.def.name()) && between(d.hash)
        }) || pp
            .undefs()
            .iter()
            .any(|u| u.source == DefSource::File && names.contains(&u.name) && between(u.hash))
            || pp
                .stack_events()
                .iter()
                .any(|ev| ev.kind() == StackKind::Pop && names.contains(&ev.name) && between(ev.at))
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
    writer: OpeningWriter,
    cond_map: &FileCondMap,
) -> bool {
    if writer != OpeningWriter::File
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

/// How one opening's header is written into a wrap half.
enum HeaderSource {
    /// A copy of the file's bytes `[open_offset, body_lo)`, the root's name token
    /// (if renamed) replaced by identifier pieces.
    Copy,
    /// Respelled from the owned macro's exact header tokens (ruling 4).
    Synth(Vec<HeaderTok>),
}

/// Decides how `opening`'s header is written, or `None` when no wrap may write it
/// (`macro_body`; `08` §4.9 rule 4 as amended by WP-194 fix round 1): an opening
/// some token of which a macro outside the owned files writes (ruling 1), or a
/// header that is neither bytes of its file nor an owned macro's exact
/// `[inline] namespace name {` (ruling 4).
fn header_source(unit: &Unit<'_>, opening: &ChainOpening, renamed: bool) -> Option<HeaderSource> {
    if opening.writer == OpeningWriter::OtherMacro {
        return None;
    }
    let ast = unit.ast();
    let sm = unit.sm();
    let ext = ast.decl_extents.get(opening.decl)?;
    let name_is_file = !renamed || {
        let name_decl = opening.root_name_decl.unwrap_or(opening.decl);
        ast.decl_extents.get(name_decl).is_some_and(|ne| {
            name_copy_range(sm, ne.name).is_some_and(|(nf, nlo, nhi)| {
                nf == opening.file && opening.open_offset <= nlo && nhi <= opening.body_lo
            })
        })
    };
    let brace_is_file = opening.body_lo > opening.open_offset
        && !ext.body.lo.is_macro()
        && sm.text(opening.file).as_bytes().get(opening.body_lo as usize - 1) == Some(&b'{');
    if brace_is_file && name_is_file {
        return Some(HeaderSource::Copy);
    }
    let root = if renamed { opening.root_name_decl.or(Some(opening.decl)) } else { None };
    owned_macro_header(sm, ast, ext, root).map(HeaderSource::Synth)
}

/// Builds the reopening header `Piece`s for one namespace opening in a wrap
/// chain (`09` §5.1, §9.3; `08` §4.9 rule 2).
///
/// - For an opening whose header and `{` are bytes of its file, with
///   `name_override = Some(comps)`: `Piece::Copy` of `[open_offset, name_lo)`,
///   identifier pieces (interleaved with `Piece::Literal("::")`) for `comps`, each
///   carrying its key, and `Piece::Copy` of `[name_hi, body_lo)` — `inline`,
///   attributes, nested-form tails and macros written in the header are repeated
///   as written.
/// - The same with `name_override = None`: one `Piece::Copy` of
///   `[open_offset, body_lo)`.
/// - For an opening written by an owned macro (`09` §9.3 row 1) whose header is
///   exactly `[inline] namespace name {` or its nested form: the header respelled
///   from the macro's written tokens, `inline` included (WP-194 fix round 1,
///   ruling 4); nothing is synthesised from the AST.
///
/// Every `Piece::Copy(Place)` uses `file = 0` (denoting `opening.file`).
///
/// # Errors
///
/// Returns `Err` if `opening`'s AST declaration extent is missing, or its header
/// is neither of the above (a wrap of it refuses `macro_body`; [`plan_wrap`]
/// checks this first).
pub fn build_header_copy_pieces(
    unit: &Unit<'_>,
    opening: &ChainOpening,
    name_override: Option<&[NameComponent]>,
) -> Result<Vec<Piece>, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    match header_source(unit, opening, name_override.is_some()) {
        None => Err(format!(
            "header of opening {:?} is neither file bytes nor an exact owned-macro header",
            opening.decl
        )),
        Some(HeaderSource::Synth(toks)) => Ok(synth_header_pieces(&toks, name_override)),
        Some(HeaderSource::Copy) => {
            let mut pieces: Vec<Piece> = Vec::new();
            match name_override {
                Some(comps) => {
                    let name_decl = opening.root_name_decl.unwrap_or(opening.decl);
                    let name_ext = ast
                        .decl_extents
                        .get(name_decl)
                        .ok_or_else(|| format!("missing DeclExtent for root name {name_decl:?}"))?;
                    let (_, nlo, nhi) = opening_file_span(sm, name_ext.name).ok_or_else(|| {
                        format!("root name token of {name_decl:?} has no file range")
                    })?;
                    if opening.open_offset < nlo {
                        pieces.push(Piece::Copy(Place {
                            file: 0,
                            lo: opening.open_offset,
                            hi: nlo,
                        }));
                    }
                    for p in name_component_pieces(comps) {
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
    }
}

/// Identifier pieces for `comps`, interleaved with `::`, each with its key.
fn name_component_pieces(comps: &[NameComponent]) -> Vec<Piece> {
    let mut pieces = Vec::with_capacity(comps.len().saturating_mul(2));
    for (i, c) in comps.iter().enumerate() {
        if i > 0 {
            pieces.push(Piece::Literal(b"::".to_vec()));
        }
        pieces.push(Piece::Identifier { text: c.text.clone(), key: c.key });
    }
    pieces
}

/// The pieces of an owned macro's exact header, the root token replaced by
/// `name_override` when given.
fn synth_header_pieces(toks: &[HeaderTok], name_override: Option<&[NameComponent]>) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    for t in toks {
        match t {
            HeaderTok::Inline => push_piece(&mut pieces, Piece::Literal(b"inline ".to_vec())),
            HeaderTok::Namespace => push_piece(&mut pieces, Piece::Literal(b"namespace ".to_vec())),
            HeaderTok::ColonColon => {
                // `a :: b` reads as `a::b`; drop the space written after a name.
                if let Some(Piece::Literal(prev)) = pieces.last_mut()
                    && prev.ends_with(b" ")
                {
                    prev.pop();
                    if prev.is_empty() {
                        pieces.pop();
                    }
                }
                push_piece(&mut pieces, Piece::Literal(b"::".to_vec()));
            }
            HeaderTok::LBrace => push_piece(&mut pieces, Piece::Literal(b"{".to_vec())),
            HeaderTok::Name { text, is_root } => {
                match name_override {
                    Some(comps) if *is_root => {
                        for p in name_component_pieces(comps) {
                            push_piece(&mut pieces, p);
                        }
                    }
                    _ => {
                        push_piece(
                            &mut pieces,
                            Piece::Identifier { text: text.clone(), key: None },
                        );
                    }
                }
                push_piece(&mut pieces, Piece::Literal(b" ".to_vec()));
            }
        }
    }
    pieces
}

/// `true` iff nothing but white space and comments lies in `bytes[lo..hi)`, and
/// `lo` and `hi` are in one conditional group.
fn only_ws_between(bytes: &[u8], cond_map: &FileCondMap, lo: u64, hi: u64) -> bool {
    let (l, h) =
        (usize::try_from(lo).unwrap_or(usize::MAX), usize::try_from(hi).unwrap_or(usize::MAX));
    l <= h
        && h <= bytes.len()
        && is_only_ws_and_comments(&bytes[l..h])
        && cond_map.cond_group(lo) == cond_map.cond_group(hi)
}

/// Shared wrap routine (`09` §5.1–§5.4, §9.3; `08` §4.9 rules 1–4).
///
/// Given an enclosing opening chain `chain` (outermost-to-innermost, all in one
/// owned file), a `target` (single member or maximal stayer run inside
/// `chain.last()`), `outer_name` (the surrounding block's root name components,
/// e.g. `acme`), and `reopen_name` (the wrapped target's root name components,
/// e.g. `legacy`), returns [`WrapPlan::Wrap`] with the leading and/or trailing
/// [`WrapHalf`] insertions, or [`WrapPlan::Refuse`] for a §5.3 refusal
/// (`macro_body`, `crossing`, `conditional_split`, `directive`, `file_recoded`).
/// `empty_blocks` says which halves may be moved or omitted ([`EmptyBlocks`]).
///
/// The names' identifier pieces carry the components' keys (`08` §4.9 rule 2).
/// The outer name is the caller's: the routine does not compose it with another
/// rename of the block (see `08` §4.9 rule 2, as amended by WP-194 fix round 1).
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
    outer_name: &[NameComponent],
    reopen_name: &[NameComponent],
    empty_blocks: EmptyBlocks,
    cond_map: &FileCondMap,
) -> Result<WrapPlan, String> {
    if chain.is_empty() {
        return Err("plan_wrap: opening chain is empty".to_owned());
    }
    if outer_name.is_empty()
        || reopen_name.is_empty()
        || outer_name.iter().chain(reopen_name).any(|c| c.text.is_empty())
    {
        return Err("plan_wrap: outer_name and reopen_name must be non-empty".to_owned());
    }
    let inner = chain.last().expect("non-empty chain");
    let file = chain[0].file;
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

    // Preconditions (`08` §4.9 rule 4 as amended by WP-194 fix round 1, `09` §5.3):
    // every opening's header is either bytes of the file or an owned macro's exact
    // `[inline] namespace name {` (`macro_body` otherwise), its closing brace is a
    // file byte or an owned macro's, and a header copied from the file holds no
    // directive (`directive`, ruling 5: a copy would repeat it).
    let ast = unit.ast();
    for (idx, op) in chain.iter().enumerate() {
        let Some(ext) = ast.decl_extents.get(op.decl) else {
            return Err(format!("plan_wrap: missing DeclExtent for {:?}", op.decl));
        };
        let source = header_source(unit, op, idx == 0);
        if source.is_none() {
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
        if matches!(source, Some(HeaderSource::Copy))
            && header_has_directive(text, op.open_offset, op.body_lo)
        {
            let hi = first_token_hi(text, op.open_offset, op.body_lo).unwrap_or(op.body_lo);
            return Ok(WrapPlan::Refuse {
                file,
                lo: op.open_offset,
                hi,
                reason: Reason::Directive,
                tiers: tiers::T0,
                macro_site: None,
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

    let run_lead = first_tok.lo;
    let run_trail = if target.is_include {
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

    // Which openings each half closes and reopens: `chain[..levels]`, the half
    // bound before `lead_tok` (after `trail_tok`). `09` §5.1 M4 (`RootOnly`) or
    // `08` §4.9 rule 1 (`Avoid`) lower `levels` for a run that is the first (last)
    // thing in an opening, read on the file's bytes; `levels == 0` omits the half.
    let n = chain.len();
    let movable = |o: &ChainOpening, depth: usize| match empty_blocks {
        EmptyBlocks::Keep => false,
        EmptyBlocks::RootOnly => n == 1 && depth == 0 && o.writer == OpeningWriter::File,
        EmptyBlocks::Avoid => o.writer == OpeningWriter::File,
    };
    let (mut lead_levels, mut lead_at, mut lead_tok) = (n, run_lead, first_tok);
    while lead_levels > 0 {
        let o = &chain[lead_levels - 1];
        if !movable(o, lead_levels - 1) || !only_ws_between(bytes, cond_map, o.body_lo, lead_at) {
            break;
        }
        lead_levels -= 1;
        if lead_levels > 0 {
            let hi = first_token_hi(text, o.open_offset, o.body_lo).unwrap_or(o.body_lo);
            lead_at = o.open_offset;
            lead_tok = TokenRange { lo: o.open_offset, hi };
        }
    }
    let (mut trail_levels, mut trail_at, mut trail_tok) = (n, run_trail, last_tok);
    while trail_levels > 0 {
        let o = &chain[trail_levels - 1];
        if !movable(o, trail_levels - 1)
            || !only_ws_between(bytes, cond_map, trail_at, o.body_hi)
            || o.close_offset != o.body_hi + 1
        {
            break;
        }
        trail_levels -= 1;
        if trail_levels > 0 {
            trail_at = o.close_offset;
            trail_tok = TokenRange { lo: o.body_hi, hi: o.close_offset };
        }
    }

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

    // Class D (WP-194 fix round 2, ruling 7): a header copied from the file at an
    // insertion point must mean there what it meant where it is written.
    for (levels, at) in [(lead_levels, lead_at), (trail_levels, trail_at)] {
        for (idx, op) in chain[..levels].iter().enumerate() {
            if matches!(header_source(unit, op, idx == 0), Some(HeaderSource::Copy))
                && cond_map.header_macros_change(unit, op, at)
            {
                let hi = first_token_hi(text, op.open_offset, op.body_lo).unwrap_or(op.body_lo);
                return Ok(WrapPlan::Refuse {
                    file,
                    lo: op.open_offset,
                    hi,
                    reason: Reason::Directive,
                    tiers: tiers::T0,
                    macro_site: None,
                });
            }
        }
    }

    let mut subjects = target.subjects.clone();
    subjects.sort();
    subjects.dedup();

    // Ranks: the leading half is `before` and the trailing half `after`. Two
    // halves at one offset (the trailing half after an `#include` and the next
    // run's leading half, both at the next line's start) differ in side, and
    // apply writes `after` before `before` there (`spec/edits.md` §4.2), so the
    // closing `} namespace acme {` precedes the next `} namespace legacy {`. Two
    // halves of one side never share an offset: each binds to a token of its
    // own run (or to an opening's first token or closing brace, which one run
    // reaches), and two runs never share a token. So the ranks never order two
    // claims at one site; they are fixed values for the site key (`09` §5.4).
    let leading = if lead_levels == 0 {
        None
    } else {
        let pieces = build_wrap_half_pieces(unit, &chain[..lead_levels], reopen_name)?;
        Some(WrapHalf {
            file,
            at: lead_at,
            side: Side::Before,
            rank: WRAP_REOPEN_RANK,
            token: lead_tok,
            pieces,
            subjects: subjects.clone(),
        })
    };

    let trailing = if trail_levels == 0 {
        None
    } else {
        let pieces = build_wrap_half_pieces(unit, &chain[..trail_levels], outer_name)?;
        Some(WrapHalf {
            file,
            at: trail_at,
            side: Side::After,
            rank: WRAP_CLOSE_RANK,
            token: trail_tok,
            pieces,
            subjects,
        })
    };

    Ok(WrapPlan::Wrap { leading, trailing, m4_keeps_root_header: lead_levels == 0 })
}

/// Entry point for `08` §4.9 `reopen(member, namespace_name)`: builds the opening
/// chain from `root_opening` down to `member`'s enclosing namespace opening,
/// checks the linkage-block, ownership and macro preconditions, and delegates to
/// [`plan_wrap`] with `empty_blocks` (`08` §4.9 rule 1 is
/// [`EmptyBlocks::Avoid`]).
///
/// `ownership` and `subject_path` classify files: an opening is accepted only in
/// an owned file, written there or by an owned macro whose header is exact
/// (`08` §4.9 rule 4, as amended; `macro_body` otherwise, `not_owned` for an
/// opening in a file that is not owned).
///
/// # Errors
///
/// Returns `Err` if `member` is not lexically enclosed by `root_opening` or
/// `unit` lacks declaration extents.
#[allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "walks lexical chain, checks linkage/macro bounds, delegates to plan_wrap"
)]
pub fn plan_wrap_member(
    unit: &Unit<'_>,
    member: DeclId,
    root_opening: DeclId,
    ownership: &Ownership,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    outer_name: &[NameComponent],
    reopen_name: &[NameComponent],
    subjects: Vec<Digest>,
    empty_blocks: EmptyBlocks,
) -> Result<WrapPlan, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    if !ast.decl_extents.is_on() {
        return Err("plan_wrap_member requires ParseOptions::written".to_owned());
    }
    let mut file_cache = FileCache::new(ownership, subject_path);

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
        if !file_cache.is_owned(file) {
            let hi =
                first_token_hi(sm.text(file), open_offset, close_offset).unwrap_or(close_offset);
            return Ok(WrapPlan::Refuse {
                file,
                lo: open_offset,
                hi,
                reason: Reason::NotOwned,
                tiers: tiers::T0,
                macro_site: None,
            });
        }
        let is_root = chain.is_empty();
        let writer = opening_writer(sm, ast.decls.get(d).loc(), ext, &mut file_cache);
        chain.push(ChainOpening {
            decl: d,
            root_name_decl: is_root.then_some(d),
            file,
            open_offset,
            body_lo,
            body_hi,
            close_offset,
            writer,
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
        return Err(
            "plan_wrap_member: member lies in a different file than root_opening".to_owned()
        );
    }

    let cond_map = FileCondMap::build(unit, root_file);
    let target = WrapTarget { lo: mlo, hi: mhi, subjects, is_include: false };
    plan_wrap(unit, &chain, &target, outer_name, reopen_name, empty_blocks, &cond_map)
}

// ---------------------------------------------------------------------------
// M4-M1b map-phase claim writer (`plan_wraps`)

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

/// One claim `plan_wraps` has decided for a root opening's block, held until
/// every opening under that root is planned (WP-194 fix round 1, ruling 3).
enum Staged {
    /// A `refuse` claim pinning `pins` (never empty), each with its display.
    Refuse {
        file: FileId,
        lo: u64,
        hi: u64,
        reason: Reason,
        pins: Vec<(Digest, String)>,
        tier: u64,
        macro_site: Option<MacroSite>,
    },
    /// A planned wrap and the displays of the stayers it serves.
    Wrap { leading: Option<WrapHalf>, trailing: Option<WrapHalf>, subjects: Vec<(Digest, String)> },
}

/// The staged claims of one root opening's block.
#[derive(Default)]
struct RootStage {
    ops: Vec<Staged>,
    /// Runs planned (wrapped or refused) in the block.
    runs: u64,
}

/// Plans all M4-M1b stayer wraps, member-level §5.3 refusals (`mixed_expansion`,
/// `mixed_declaration`, `include_split`, `linkage_block`, `conditional_split`,
/// `crossing`, `macro_body`, `directive`), and namespace-level inline refusals
/// (`inline_reopening`, `inline_mismatch`) for `unit` under `basis`, appending
/// to `builder`.
///
/// Whether a root is renamed and kept whole is the basis's decision alone (WP-194
/// fix round 2, ruling 3): a refusal in a block with no mover in this unit pins
/// the root's movers over every observer (per-file extension kind 41), or the
/// renaming macro's (root extension kind 40).
///
/// # Errors
///
/// Returns `Err` if the rule is invalid, `unit` lacks declaration extents,
/// a basis part fails to load, a claim references an unknown file, or a refusal
/// would pin nothing although the basis says the block is mixed (an
/// inconsistent basis).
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
    // The names the migration writes carry no key: the basis keys the namespaces
    // only as subjects' scopes, and verify checks every stayer and mover by its own
    // key (`09` §5.5), which covers what the name denotes.
    let outer_name = NameComponent::unkeyed(new_tail);
    let reopen_name = NameComponent::unkeyed(old_tail);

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
    let mut openings_by_key: BTreeMap<(FileId, u64), OpeningRec> = BTreeMap::new();
    let mut inline_checked_anchors: BTreeSet<(FileId, u64, Reason)> = BTreeSet::new();
    // Every opening under `rule.from`, by namespace (`ast.first`), for 1c.
    let mut openings_of: BTreeMap<DeclId, Vec<DeclId>> = BTreeMap::new();

    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != DeclKind::Namespace || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        if !ns_cache.under_from(ast, d) {
            continue;
        }
        openings_of.entry(ast.first(d)).or_default().push(d);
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
            let is_reopening =
                from_is_inline && from_first_readonly && !opening_writes_inline(unit, d);

            if is_mismatch || is_reopening {
                let movers = collect_block_movers(ast, sm, d, keys, &mut file_cache, &ties, basis)?;
                if !movers.is_empty() {
                    for (&k, disp) in &movers {
                        builder.ensure_subject(k, disp.clone());
                    }
                    let mover_keys: Vec<Digest> = movers.keys().copied().collect();
                    let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
                        opening_anchor(unit, ext.full.lo, open_file, open_offset, close_offset);
                    if is_mismatch
                        && inline_checked_anchors.insert((anc_file, anc_lo, Reason::InlineMismatch))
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
        let writer = opening_writer(sm, ast.decls.get(d).loc(), ext, &mut file_cache);
        let owned_macro_def = if is_root && writer.is_owned_macro() {
            owned_macro_body_token(sm, ext.name, old_ident, &mut file_cache)
                .and_then(|(df, dlo, dhi)| file_cache.path(df).map(|p| (p.to_vec(), dlo, dhi)))
        } else {
            None
        };
        // A root some token of which a macro outside the owned files writes is not
        // renamed: `plan_blocks` refuses it `macro_body` (WP-194 fix round 1, ruling 1).
        let root_can_rename = if !is_root
            || writer == OpeningWriter::OtherMacro
            || (new_tail.len() > 1
                && opening_forbids_multi_component_tail(ast, sm, d, ext.body, open_file, s_open))
        {
            false
        } else {
            match sites.name_token(ext.name, old_ident) {
                Located::At { tier: tiers::T0, macro_site: None, .. } => true,
                Located::Refused { reason: SiteReason::MacroBody, .. } => owned_macro_def.is_some(),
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
                prev.chain_op.writer = prev.chain_op.writer.join(writer);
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
                            writer,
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

    // 1c. `inline_reopening`, the first-opening rule (`09` §5.3; WP-194 fix round 2,
    // rulings 5 and 6). [namespace.def]: `inline` must be written on the opening
    // that first defines a namespace and may be omitted on later ones. After the
    // migration a namespace under `rule.from` is two namespaces, one per target
    // (`acme`, `legacy`); in each target, the first opening in this unit's order
    // that lands there must write `inline`. Each unit checks its own order, so the
    // rule holds in every observer's order.
    for openings in openings_of.values() {
        let wrote: Vec<bool> = openings.iter().map(|&d| opening_writes_inline(unit, d)).collect();
        if !wrote.contains(&true) || !wrote.contains(&false) {
            continue;
        }
        let mut lands: Vec<Landing> = Vec::with_capacity(openings.len());
        for &d in openings {
            lands.push(opening_landing(ast, sm, rule, d, &mut ns_cache, &mut file_cache, basis)?);
        }
        // The openings whose movers a violation pins.
        let mut culprits: Vec<usize> = Vec::new();
        // `legacy`: the first opening in this unit's order writes `inline` (the source
        // is well-formed); when it lands only in `acme`, a later plain opening is first
        // in `legacy`. Pin the first opening's movers: it then lands in `legacy`.
        if let Some(first_legacy) = lands.iter().position(|l| l.legacy)
            && !wrote[first_legacy]
            && wrote[first_legacy + 1..].iter().chain(&wrote[..first_legacy]).any(|&w| w)
        {
            culprits.extend((0..first_legacy).filter(|&i| lands[i].acme));
        }
        // `acme`: the plain openings that land in `acme` before the first inline one
        // that does (all of them when none does). Once pinned they land in `legacy`,
        // after the first opening, which writes `inline`.
        if let Some(first_acme) = lands.iter().position(|l| l.acme)
            && !wrote[first_acme]
        {
            let first_inline_acme = (0..openings.len()).find(|&i| lands[i].acme && wrote[i]);
            culprits.extend(
                (first_acme..first_inline_acme.unwrap_or(openings.len()))
                    .filter(|&i| lands[i].acme && !wrote[i]),
            );
        }
        culprits.sort_unstable();
        culprits.dedup();
        for i in culprits {
            let d = openings[i];
            let Some(ext) = ast.decl_extents.get(d) else { continue };
            let Some((open_file, open_offset)) = opening_start(sm, ext.full) else { continue };
            let close_offset = opening_file_span(sm, ext.full).map(|(_, _, hi)| hi);
            let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
                opening_anchor(unit, ext.full.lo, open_file, open_offset, close_offset);
            if !inline_checked_anchors.insert((anc_file, anc_lo, Reason::InlineReopening)) {
                continue;
            }
            // The opening's movers; an empty opening's are its root's (`lands.acme`
            // means its root is renamed, so the root has a mover).
            let mut movers = collect_block_movers(ast, sm, d, keys, &mut file_cache, &ties, basis)?;
            if movers.is_empty()
                && let Some(root) = lands[i].root
            {
                movers = collect_block_movers(ast, sm, root, keys, &mut file_cache, &ties, basis)?;
                if movers.is_empty()
                    && let Some((path, off)) = lands[i].root_at.as_ref()
                {
                    for k in mixed_root_movers(basis, path, *off)? {
                        movers.insert(k, format!("{k}"));
                    }
                }
            }
            if movers.is_empty() {
                return Err(format!(
                    "inconsistent basis: the opening at {}:{open_offset} lands in `{}` with no \
                     mover to pin",
                    String::from_utf8_lossy(lands[i].root_at.as_ref().map_or(&[][..], |r| &r.0)),
                    String::from_utf8_lossy(rule.to.last().map_or(&[][..], Vec::as_slice)),
                ));
            }
            for (&k, disp) in &movers {
                builder.ensure_subject(k, disp.clone());
            }
            let mover_keys: Vec<Digest> = movers.keys().copied().collect();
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
        let file_incs: &[(u64, u64)] = include_spans_by_file.get(&file).map_or(&[], Vec::as_slice);

        // Cache block decisions queried from `basis` (so we query each opening once).
        let mut decisions: Vec<Option<BlockDecision>> = Vec::with_capacity(n);
        for rec in &recs {
            let dec = basis.block_decision(&rec.file_path, rec.chain_op.open_offset)?;
            decisions.push(dec);
        }

        // Claims staged per root opening (index into `recs`), written below.
        let mut stages: BTreeMap<usize, RootStage> = BTreeMap::new();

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
            let root_decision = decisions[root_idx].as_ref();

            // If the root opening cannot be renamed (read-only macro / crossing / W2)
            // or has a block-level refusal, `plan_blocks` did not rename it; do not
            // emit wraps inside an unrenamed root opening.
            if !root_rec.root_can_rename
                || root_decision.is_some_and(|rd| {
                    rd.refusals.iter().any(|r| r.lo == root_rec.chain_op.open_offset)
                })
                || decision.refusals.iter().any(|r| r.lo == rec.chain_op.open_offset)
            {
                continue;
            }

            // Check whether this opening is an `AllStayers` block under a renaming
            // owned macro (`09` §9.3 row 1, `p05b`): it is wrapped whole, along the
            // runs the fold computed over every observer (WP-194 fix round 1, ruling 2).
            let whole_wrap_for_renaming_macro = decision.disposition
                == BlockDisposition::AllStayers
                && root_rec.chain_op.writer.is_owned_macro()
                && root_rec
                    .owned_macro_def
                    .as_ref()
                    .is_some_and(|(df, dlo, dhi)| meta_basis.is_renaming_macro(df, *dlo, *dhi));

            if decision.disposition != BlockDisposition::Mixed && !whole_wrap_for_renaming_macro {
                continue;
            }

            let cond_map = cond_map_cache.get_or_insert_with(|| FileCondMap::build(unit, file));
            let text = sm.text(file);
            let stage = stages.entry(root_idx).or_default();

            // 2a. Stage member-level basis refusals (`rf.lo > open_offset`, i.e., inside body).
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
                stage.ops.push(Staged::Refuse {
                    file,
                    lo: rf.lo,
                    hi: first_hi,
                    reason,
                    pins: rf.pins.iter().map(|&k| (k, format!("{k}"))).collect(),
                    tier: r_tier,
                    macro_site: r_macro,
                });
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

            // The movers a refusal in this block pins: the block's, or the root's
            // when the block has none, or the renaming macro's (computed once per
            // block).
            let mut block_pins: Option<Vec<(Digest, String)>> = None;
            let macro_movers: &[Digest] = root_rec
                .owned_macro_def
                .as_ref()
                .and_then(|(df, dlo, dhi)| meta_basis.renaming_macro(df, *dlo, *dhi))
                .map_or(&[], |m| m.movers.as_slice());
            // WP-194 FR2 (ruling 3): with no mover in this unit, the root's movers over
            // every observer (the basis, kind 41), never a unit-local keep-whole.
            let basis_root_movers: Vec<Digest> = if decision.disposition == BlockDisposition::Mixed
                || root_decision.is_some_and(|rd| rd.disposition == BlockDisposition::Mixed)
            {
                mixed_root_movers(basis, &root_rec.file_path, root_rec.chain_op.open_offset)?
            } else {
                Vec::new()
            };
            let fallback_movers: &[Digest] =
                if basis_root_movers.is_empty() { macro_movers } else { &basis_root_movers };
            // A mixed root with no mover over every observer is mixed by a conditional
            // group no observer parses (`09` §5.2): a refusal there has nothing to pin.
            let hides_text = fallback_movers.is_empty()
                && root_decision.is_some_and(|rd| rd.disposition == BlockDisposition::Mixed);

            let mut stayer_displays: BTreeMap<Digest, String> = BTreeMap::new();
            for dm in &direct_members {
                if dm.is_stay {
                    stayer_displays.entry(dm.key).or_insert_with(|| dm.display.clone());
                    if !dm.is_tier0_range
                        && !whole_macro_stayer_spans.contains(&(dm.lo, dm.hi))
                        && !member_refused_spans.contains(&(dm.lo, dm.hi))
                        && crossing_refused_spans.insert((dm.lo, dm.hi))
                    {
                        let pins = if let Some(p) = &block_pins {
                            p.clone()
                        } else {
                            let p = block_refusal_pins(
                                ast,
                                sm,
                                rec.chain_op.decl,
                                root_rec.chain_op.decl,
                                fallback_movers,
                                keys,
                                &mut file_cache,
                                &ties,
                                basis,
                            )?;
                            block_pins = Some(p.clone());
                            p
                        };
                        if pins.is_empty() && !hides_text {
                            return Err(no_pins_error(rec, dm.lo));
                        }
                        let (rf, rlo, rhi, rtier, rmacro) =
                            member_macro_refusal_anchor(unit, dm.full_span, file);
                        let reason = classify_member_macro_refusal(sm, dm.full_span);
                        stage.ops.push(Staged::Refuse {
                            file: rf,
                            lo: rlo,
                            hi: rhi,
                            reason,
                            pins,
                            tier: rtier,
                            macro_site: rmacro,
                        });
                    }
                }
            }

            // 2c. The stayer runs to wrap, from the fold over every observer
            // (`WP-194` Deliverable 1; for an owned-macro block that stays whole,
            // fix round 1 ruling 2).
            let runs: &[StayerRun] = &decision.runs;
            if runs.is_empty() {
                continue;
            }

            let chain: Vec<ChainOpening> =
                chain_indices.iter().map(|&idx| recs[idx].chain_op.clone()).collect();
            let empty_blocks = if whole_wrap_for_renaming_macro {
                EmptyBlocks::Keep
            } else {
                EmptyBlocks::RootOnly
            };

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
                stage.runs += 1;

                let subjects: Vec<(Digest, String)> = run
                    .keys
                    .iter()
                    .map(|&k| {
                        (k, stayer_displays.get(&k).cloned().unwrap_or_else(|| format!("{k}")))
                    })
                    .collect();

                let is_include = file_incs.binary_search(&(run.lo, run.hi)).is_ok()
                    || (text.as_bytes().get(run.lo as usize) == Some(&b'#')
                        && file_incs.iter().any(|&(ilo, ihi)| ilo == run.lo && ihi >= run.hi));

                let target =
                    WrapTarget { lo: run.lo, hi: run.hi, subjects: run.keys.clone(), is_include };

                match plan_wrap(
                    unit,
                    &chain,
                    &target,
                    &outer_name,
                    &reopen_name,
                    empty_blocks,
                    cond_map,
                )? {
                    WrapPlan::Wrap { leading, trailing, .. } => {
                        stage.ops.push(Staged::Wrap { leading, trailing, subjects });
                    }
                    WrapPlan::Refuse { file: rf, lo, hi, reason, tiers: rtier, macro_site } => {
                        let pins = if let Some(p) = &block_pins {
                            p.clone()
                        } else {
                            let p = block_refusal_pins(
                                ast,
                                sm,
                                rec.chain_op.decl,
                                root_rec.chain_op.decl,
                                fallback_movers,
                                keys,
                                &mut file_cache,
                                &ties,
                                basis,
                            )?;
                            block_pins = Some(p.clone());
                            p
                        };
                        if pins.is_empty() && !hides_text {
                            return Err(no_pins_error(rec, lo));
                        }
                        stage.ops.push(Staged::Refuse {
                            file: rf,
                            lo,
                            hi,
                            reason,
                            pins,
                            tier: rtier,
                            macro_site,
                        });
                    }
                }
            }
        }

        // Write each root's staged claims; a root kept whole writes only its
        // refusals that pin something (none of its wraps).
        for stage in stages.into_values() {
            runs_planned += stage.runs;
            for op in stage.ops {
                match op {
                    Staged::Refuse { file: rf, lo, hi, reason, pins, tier, macro_site }
                        if pins.is_empty() =>
                    {
                        builder.push_refuse_hidden_group(
                            rf, lo, hi, reason, tier, macro_site, files,
                        )?;
                        refused += 1;
                    }
                    Staged::Refuse { file: rf, lo, hi, reason, pins, tier, macro_site } => {
                        let keys_of: Vec<Digest> = pins.iter().map(|(k, _)| *k).collect();
                        for (k, disp) in pins {
                            builder.ensure_subject(k, disp);
                        }
                        builder.push_refuse(
                            rf,
                            lo,
                            hi,
                            reason,
                            keys_of.clone(),
                            keys_of,
                            tier,
                            macro_site,
                            files,
                        )?;
                        refused += 1;
                    }
                    Staged::Wrap { leading, trailing, subjects } => {
                        for (k, disp) in subjects {
                            builder.ensure_subject(k, disp);
                        }
                        let mut group_members: Vec<GroupMember> = Vec::with_capacity(2);
                        for half in [leading, trailing] {
                            if let Some(h) = half {
                                let idx = builder.push_insertion(
                                    h.file,
                                    h.into_insert_claim(),
                                    None,
                                    files,
                                )?;
                                group_members.push(GroupMember::Insert(idx));
                                insertions_emitted += 1;
                            } else {
                                m4_omissions += 1;
                            }
                        }
                        if !group_members.is_empty() {
                            wraps_emitted += 1;
                        }
                        if group_members.len() == 2 {
                            builder.push_insert_group(group_members);
                        }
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

/// The movers of the mixed root opening at `open_offset` of `file`, over every
/// observer (per-file basis extension kind 41); empty when the basis lists none.
fn mixed_root_movers<L: BasisPartLoader>(
    basis: &mut BasisLookup<'_, L>,
    file: &[u8],
    open_offset: u64,
) -> Result<Vec<Digest>, String> {
    let Some(bytes) = basis.file_extension(file, BASIS_FILE_EXT_MIXED_ROOT_MOVERS)? else {
        return Ok(Vec::new());
    };
    let roots =
        MixedRootMovers::from_bytes(&bytes).map_err(|e| format!("mixed root movers basis: {e}"))?;
    Ok(roots.movers(open_offset).map(<[Digest]>::to_vec).unwrap_or_default())
}

/// Where an opening of a namespace under `rule.from` lands after the migration
/// (WP-194 fix round 2, rulings 5 and 6), from the basis alone.
struct Landing {
    /// Some of its text ends in `rule.to` (its root is renamed and it holds a mover,
    /// or it is empty in a renamed root).
    acme: bool,
    /// Some of its text stays in `rule.from` (not owned, its root is not renamed, or
    /// it holds a stayer, wrapped with a copy of its header).
    legacy: bool,
    /// Its root opening (the one whose path is `rule.from`), when owned.
    root: Option<DeclId>,
    /// Its root opening's file and offset, when owned.
    root_at: Option<(Vec<u8>, u64)>,
}

/// [`Landing`] of opening `d`: the basis's block decisions of `d` and of its root.
/// A mixed opening lands in both targets: its original header in `rule.to`, the
/// copies wrapping its stayers in `rule.from`, each writing `inline` as it does.
#[allow(clippy::too_many_arguments)]
fn opening_landing<L: BasisPartLoader>(
    ast: &Ast,
    sm: &SourceManager,
    rule: &MigrateRule,
    d: DeclId,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    basis: &mut BasisLookup<'_, L>,
) -> Result<Landing, String> {
    let stays = Landing { acme: false, legacy: true, root: None, root_at: None };
    let Some(ext) = ast.decl_extents.get(d) else { return Ok(stays) };
    let Some((of, oo)) = opening_start(sm, ext.full) else { return Ok(stays) };
    if !file_cache.is_owned(of) {
        return Ok(stays);
    }
    let Some(path) = file_cache.path(of).map(<[u8]>::to_vec) else { return Ok(stays) };
    // The root: the outermost enclosing opening whose path is `rule.from`.
    let mut root = None;
    let mut cur = Some(d);
    while let Some(c) = cur {
        if ast.decls.get(c).kind() == DeclKind::Namespace
            && ns_cache.path_with_anon(ast, c) == rule.from
        {
            root = Some(c);
        }
        cur = ast.decls.lexical_ctx(c).or_else(|| ast.decls.get(c).ctx());
    }
    let Some(root) = root else { return Ok(stays) };
    let Some(rext) = ast.decl_extents.get(root) else { return Ok(stays) };
    let Some((rf, ro)) = opening_start(sm, rext.full) else { return Ok(stays) };
    let Some(rpath) = file_cache.path(rf).map(<[u8]>::to_vec) else { return Ok(stays) };
    let Some(rd) = basis.block_decision(&rpath, ro)? else { return Ok(stays) };
    let renamed =
        rd.disposition != BlockDisposition::AllStayers && !rd.refusals.iter().any(|r| r.lo == ro);
    let root_at = Some((rpath, ro));
    if !renamed {
        return Ok(Landing { acme: false, legacy: true, root: Some(root), root_at });
    }
    let Some(dd) = basis.block_decision(&path, oo)? else {
        return Ok(Landing { acme: false, legacy: true, root: Some(root), root_at });
    };
    Ok(match dd.disposition {
        BlockDisposition::AllMovers => {
            Landing { acme: true, legacy: false, root: Some(root), root_at }
        }
        BlockDisposition::AllStayers => {
            Landing { acme: false, legacy: true, root: Some(root), root_at }
        }
        BlockDisposition::Mixed => Landing { acme: true, legacy: true, root: Some(root), root_at },
    })
}

/// The error of a refusal in a mixed block that would pin nothing: the basis
/// says the block is mixed, so some observer has a mover in its root (WP-194 fix
/// round 2, ruling 3).
fn no_pins_error(rec: &OpeningRec, at: u64) -> String {
    format!(
        "inconsistent basis: a refusal at {}:{at} in the mixed block at {} pins nothing",
        String::from_utf8_lossy(&rec.file_path),
        rec.chain_op.open_offset
    )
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
    root_name: &[NameComponent],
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
    let body_hi =
        if brace_hi > 0 && (brace_hi as usize) <= text.len() && text[brace_hi as usize - 1] == b'}'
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

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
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

/// The movers a refusal inside block `block_decl` pins, with their displays: the
/// block's own movers, or its root's (`root_decl`) when the block has none, or,
/// when neither has a mover in this unit, `fallback_movers`: the root's movers over
/// every observer (per-file extension kind 41), or the movers that make the owned
/// macro writing the root rename (root extension kind 40). Empty only when the
/// basis is inconsistent; the caller then fails (WP-194 fix round 2, ruling 3).
#[allow(clippy::too_many_arguments)]
fn block_refusal_pins<L: BasisPartLoader>(
    ast: &Ast,
    sm: &SourceManager,
    block_decl: DeclId,
    root_decl: DeclId,
    fallback_movers: &[Digest],
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    ties: &FriendTies,
    basis: &mut BasisLookup<'_, L>,
) -> Result<Vec<(Digest, String)>, String> {
    let mut movers = collect_block_movers(ast, sm, block_decl, keys, file_cache, ties, basis)?;
    if movers.is_empty() && block_decl != root_decl {
        movers = collect_block_movers(ast, sm, root_decl, keys, file_cache, ties, basis)?;
    }
    if movers.is_empty() {
        return Ok(fallback_movers.iter().map(|&k| (k, format!("{k}"))).collect());
    }
    Ok(movers.into_iter().collect())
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
