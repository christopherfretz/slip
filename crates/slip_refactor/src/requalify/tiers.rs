//! Whole-name spans, multi-token tier classification (R8, R12), refusal
//! anchors (`09` §11.2), and tier-2 qualifier `keep` sites.

use slip_kiln::Unit;
use slip_kiln::kiln::pp::{Origin as PpOrigin, ParamUse};
use slip_kiln::kiln::source::{ExpansionKind, FileId, Loc, SourceManager, Span};
use slip_kiln::ranges::{self, NoRange, Tier};
use slip_model::edits::{MacroSite, Reason, tiers};
use slip_model::migrate::BasisPartLoader;
use slip_model::transform::FileClass;

use super::KeepSite;
use super::context::{NsQualChain, UnitContext};

/// Bound on `MacroArg` parent walks (every step goes to an older entry).
const MAX_ARG_STEPS: usize = 1 << 16;

/// Placement result for a whole written name (`[whole_lo, whole_hi)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WholeNamePlacement {
    /// All tokens lie at one tier (0, 1, or owned 2) in one clean owned file.
    Editable { file: FileId, lo: u64, hi: u64, tier: u64, macro_site: Option<MacroSite> },
    /// Cannot be edited directly; carries the wire reason and tier bit for
    /// refusals (`09` §6.2 R8, R12, §9.1).
    Uneditable { reason: Reason, tier: u64 },
}

/// Raw tier provenance of a single token location.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RawLocTier {
    /// Tier 0: directly written in a clean real file.
    T0(FileId),
    /// Tier 1: substituted from a macro argument in a real file (`pasted_or_stringized`
    /// is true when the parameter also feeds `#` or `##` per `09` §9.1).
    T1 { file: FileId, pasted_or_stringized: bool },
    /// Tier 2: written in a macro definition body in a real file; `exp_base`
    /// identifies the expansion entry so two different expansions never merge.
    T2 { def_file: FileId, exp_base: Loc },
    /// Tier 3: scratch space (`##`, `#`, or builtin macro).
    Pasted,
    /// Tier X: buffer is not a real file (predefines, `-D`, virtual).
    NotAFile,
    /// Tier X: invalid location or pathological chain.
    Crossing,
}

/// Computes the whole written name span `[whole_lo, whole_hi)` covering the
/// namespace qualifier (including any leading `::`) and the final name (`09`
/// §6.2 R12: "Never a fragment of a name").
pub(crate) fn whole_name_span<L: BasisPartLoader>(
    ctx: &UnitContext<'_, '_, '_, '_, L>,
    qual: &NsQualChain,
    name: Span,
) -> Span {
    let table = &ctx.ast().written_refs;
    let lo = qual
        .global_colon
        .or_else(|| qual.components.first().map(|&q| table.get(q).range.lo))
        .unwrap_or(name.lo);
    Span::new(lo, name.hi)
}

/// Returns the spelled bytes slice of the final unqualified name token(s)
/// (`name`), reading directly from the spelling buffer with zero allocation.
pub(crate) fn written_unqual_slice<'a>(sm: &'a SourceManager, name: Span) -> Option<&'a [u8]> {
    let (file, lo, hi) = ranges::spelled_range(sm, name)?;
    sm.text(file).as_bytes().get(lo as usize..hi as usize)
}

/// Returns the spelled bytes of the final unqualified name token(s) (`name`),
/// reading from the spelling buffer so tier-0, tier-1 and tier-2 names all yield
/// their exact written spelling (e.g. `Mine`, `isa`, `operator==`).
pub(crate) fn written_unqual_bytes(sm: &SourceManager, name: Span) -> Option<Vec<u8>> {
    written_unqual_slice(sm, name).map(<[u8]>::to_vec)
}

/// Returns the existing source bytes of an editable range `(file, lo, hi)`.
pub(crate) fn existing_range_bytes(
    sm: &SourceManager,
    file: FileId,
    lo: u64,
    hi: u64,
) -> Option<&[u8]> {
    sm.text(file).as_bytes().get(lo as usize..hi as usize)
}

/// Classifies the whole written name `[whole_lo, whole_hi)` across all of its
/// tokens (`qual` components, leading `::`, and `name`) per R8 and R12.
#[allow(
    clippy::too_many_lines,
    reason = "single-pass R8/R12 multi-token tier & ownership classifier"
)]
pub(crate) fn classify_whole_name<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    qual: &NsQualChain,
    name: Span,
) -> WholeNamePlacement {
    let whole_span = whole_name_span(ctx, qual, name);
    // Tier-0 zero-allocation fast path: all tokens lie directly in real source
    // (no macro locations on whole_span, leading `::`, or qualifier components).
    let all_plain = whole_span.lo.is_valid()
        && whole_span.hi.is_valid()
        && !whole_span.lo.is_macro()
        && !whole_span.hi.is_macro()
        && qual.global_colon.is_none_or(|c| c.is_valid() && !c.is_macro())
        && {
            let table = &ctx.ast().written_refs;
            qual.components.iter().all(|&qid| {
                let r = table.get(qid).range;
                r.lo.is_valid() && r.hi.is_valid() && !r.lo.is_macro() && !r.hi.is_macro()
            })
        };
    if all_plain
        && let Some((f, lo, hi)) = ctx.sm().editable_file_range(whole_span)
        && lo < hi
        && ctx.is_real_file(f)
        && ctx.is_clean_file(f)
    {
        if ctx.file_class(f) == FileClass::ReadOnly {
            return WholeNamePlacement::Uneditable { reason: Reason::NotOwned, tier: tiers::T0 };
        }
        return WholeNamePlacement::Editable {
            file: f,
            lo: u64::from(lo),
            hi: u64::from(hi),
            tier: tiers::T0,
            macro_site: None,
        };
    }

    let mut locs: Vec<Loc> = Vec::with_capacity(qual.components.len() * 2 + 3);
    if let Some(colon) = qual.global_colon {
        locs.push(colon);
    }
    {
        let table = &ctx.ast().written_refs;
        for &qid in &qual.components {
            let r = table.get(qid).range;
            locs.push(r.lo);
            if r.hi != r.lo {
                locs.push(r.hi);
            }
        }
    }
    locs.push(name.lo);
    if name.hi != name.lo {
        locs.push(name.hi);
    }

    let mut uniform: Option<RawLocTier> = None;
    let mut any_t1_pasted = false;
    for loc in locs {
        let rt = classify_loc(ctx, loc);
        match rt {
            RawLocTier::Pasted => {
                return WholeNamePlacement::Uneditable { reason: Reason::Pasted, tier: tiers::T3 };
            }
            RawLocTier::NotAFile => {
                return WholeNamePlacement::Uneditable { reason: Reason::NotAFile, tier: tiers::X };
            }
            RawLocTier::Crossing => {
                return WholeNamePlacement::Uneditable { reason: Reason::Crossing, tier: tiers::X };
            }
            RawLocTier::T1 { file, pasted_or_stringized } => {
                if pasted_or_stringized {
                    any_t1_pasted = true;
                }
                match uniform {
                    None => uniform = Some(RawLocTier::T1 { file, pasted_or_stringized: false }),
                    Some(RawLocTier::T1 { file: f0, .. }) if f0 == file => {}
                    Some(_) => {
                        return WholeNamePlacement::Uneditable {
                            reason: Reason::Crossing,
                            tier: tiers::X,
                        };
                    }
                }
            }
            other => match uniform {
                None => uniform = Some(other),
                Some(prev) if prev == other => {}
                Some(_) => {
                    return WholeNamePlacement::Uneditable {
                        reason: Reason::Crossing,
                        tier: tiers::X,
                    };
                }
            },
        }
    }

    let sm = ctx.sm();
    match uniform {
        Some(RawLocTier::T0(_)) => match ranges::file_range_or_why(sm, whole_span) {
            Ok(fr) if fr.tier == Tier::File => {
                classify_file_range(ctx, fr.file, fr.lo, fr.hi, tiers::T0, None)
            }
            Ok(_) => WholeNamePlacement::Uneditable { reason: Reason::NotPlain, tier: tiers::T0 },
            Err(NoRange::Directive) => {
                WholeNamePlacement::Uneditable { reason: Reason::Directive, tier: tiers::T0 }
            }
            Err(_) => WholeNamePlacement::Uneditable { reason: Reason::Crossing, tier: tiers::X },
        },
        Some(RawLocTier::T1 { .. }) => {
            if any_t1_pasted {
                return WholeNamePlacement::Uneditable { reason: Reason::Pasted, tier: tiers::T1 };
            }
            match ranges::file_range_or_why(sm, whole_span) {
                Ok(fr) if fr.tier == Tier::MacroArgument => {
                    let ms = invocation_macro_site(ctx.unit, whole_span.lo, fr.file);
                    classify_file_range(ctx, fr.file, fr.lo, fr.hi, tiers::T1, ms)
                }
                Ok(_) => {
                    // Whole macro invocation (`#define ID(x) x`, `ID(foo)`): Kiln's range
                    // covers `ID(foo)` at `Tier::File`, not the argument bytes (`spec/edits.md` §2.2).
                    WholeNamePlacement::Uneditable { reason: Reason::NotPlain, tier: tiers::T1 }
                }
                Err(NoRange::Directive) => {
                    WholeNamePlacement::Uneditable { reason: Reason::Directive, tier: tiers::T1 }
                }
                Err(_) => {
                    WholeNamePlacement::Uneditable { reason: Reason::Crossing, tier: tiers::X }
                }
            }
        }
        Some(RawLocTier::T2 { def_file, .. }) => {
            let Some((f, lo, hi)) = ranges::spelled_range(sm, whole_span) else {
                return WholeNamePlacement::Uneditable {
                    reason: Reason::MacroBody,
                    tier: tiers::T2,
                };
            };
            if f == def_file && ctx.file_class(f) == FileClass::Owned && ctx.is_clean_file(f) {
                let ms = invocation_macro_site(ctx.unit, whole_span.lo, f);
                WholeNamePlacement::Editable {
                    file: f,
                    lo: u64::from(lo),
                    hi: u64::from(hi),
                    tier: tiers::T2,
                    macro_site: ms,
                }
            } else {
                WholeNamePlacement::Uneditable { reason: Reason::MacroBody, tier: tiers::T2 }
            }
        }
        _ => WholeNamePlacement::Uneditable { reason: Reason::Crossing, tier: tiers::X },
    }
}

fn classify_file_range<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    file: FileId,
    lo: u32,
    hi: u32,
    tier: u64,
    macro_site: Option<MacroSite>,
) -> WholeNamePlacement {
    if !ctx.is_real_file(file) {
        return WholeNamePlacement::Uneditable { reason: Reason::NotAFile, tier: tiers::X };
    }
    match ctx.file_class(file) {
        FileClass::Owned => {}
        FileClass::Rebuilt => {
            return WholeNamePlacement::Uneditable { reason: Reason::Rebuilt, tier };
        }
        FileClass::ReadOnly => {
            return WholeNamePlacement::Uneditable { reason: Reason::NotOwned, tier };
        }
    }
    if !ctx.is_clean_file(file) {
        return WholeNamePlacement::Uneditable { reason: Reason::FileRecoded, tier };
    }
    WholeNamePlacement::Editable { file, lo: u64::from(lo), hi: u64::from(hi), tier, macro_site }
}

/// Classifies one token location `start` by walking `MacroArg` entries.
fn classify_loc<L: BasisPartLoader>(
    ctx: &UnitContext<'_, '_, '_, '_, L>,
    start: Loc,
) -> RawLocTier {
    let sm = ctx.sm();
    let pp = ctx.unit.pp_record();
    let mut loc = start;
    let mut steps = 0usize;
    let mut pasted_or_stringized = false;

    while let Some(e) = sm.expansion_info(loc) {
        if e.kind != ExpansionKind::MacroArg {
            break;
        }
        if steps == MAX_ARG_STEPS {
            return RawLocTier::Crossing;
        }
        if !pasted_or_stringized
            && let Some(rec) = pp
            && let PpOrigin::Arg { exp, arg, .. } = rec.origin(sm, loc)
        {
            let def = rec.exp(exp).def;
            if rec
                .param_uses(def, arg as usize)
                .iter()
                .any(|u| matches!(u.kind, ParamUse::Stringized | ParamUse::PasteOperand))
            {
                pasted_or_stringized = true;
            }
        }
        loc = sm.immediate_spelling_loc(loc);
        steps += 1;
    }

    if !loc.is_valid() {
        return RawLocTier::Crossing;
    }
    let at = if loc.is_macro() { sm.spelling_loc(loc) } else { loc };
    if sm.is_written_in_scratch_space(at) {
        return RawLocTier::Pasted;
    }
    let Some((file, _)) = sm.offset_of(at) else {
        return RawLocTier::NotAFile;
    };
    if !ctx.is_real_file(file) {
        return RawLocTier::NotAFile;
    }
    if loc.is_macro() {
        let Some(info) = sm.expansion_info(loc) else {
            return RawLocTier::Crossing;
        };
        RawLocTier::T2 { def_file: file, exp_base: info.base }
    } else if steps == 0 {
        RawLocTier::T0(file)
    } else {
        RawLocTier::T1 { file, pasted_or_stringized }
    }
}

/// Computes the refusal anchor `(file, lo, hi, tier, macro_site)` per `09`
/// §11.2:
/// - for a site in a macro expansion (`whole_span.lo.is_macro()`): outermost
///   invocation's name token in the expanding file;
/// - otherwise: the file range of `whole_span` (starting at the first token of
///   the reference, qualifier included);
/// - fallback: `(main_file, 0, 0, None)`.
pub(crate) fn refusal_anchor<L: BasisPartLoader>(
    ctx: &UnitContext<'_, '_, '_, '_, L>,
    whole_span: Span,
    fallback_tier: u64,
) -> (FileId, u64, u64, u64, Option<MacroSite>) {
    if let Some((inv_file, inv_lo, inv_hi)) = invocation_range(ctx.unit, whole_span.lo) {
        let ms = invocation_macro_site(ctx.unit, whole_span.lo, inv_file);
        let t = if fallback_tier == 0 || fallback_tier == tiers::T0 {
            tiers::T2
        } else {
            fallback_tier
        };
        return (inv_file, inv_lo, inv_hi, t, ms);
    }
    let sm = ctx.sm();
    if let Some(fr) = ranges::file_range_of_span(sm, whole_span)
        && ctx.is_real_file(fr.file)
        && ctx.is_clean_file(fr.file)
    {
        let t = if fr.tier == Tier::MacroArgument { tiers::T1 } else { tiers::T0 };
        let ms = if t == tiers::T1 {
            invocation_macro_site(ctx.unit, whole_span.lo, fr.file)
        } else {
            None
        };
        return (fr.file, u64::from(fr.lo), u64::from(fr.hi), t, ms);
    }
    // Single-token fallback on `whole_span.lo` when multi-token range failed (e.g. directive).
    if let Some(fr) = ranges::file_range(ctx.unit, whole_span.lo, whole_span.lo)
        && ctx.is_real_file(fr.file)
        && ctx.is_clean_file(fr.file)
    {
        return (fr.file, u64::from(fr.lo), u64::from(fr.hi), fallback_tier, None);
    }
    (ctx.main_file, 0, 0, fallback_tier, None)
}

/// Computes the primary `keep` vote site for a kept reference when it is of
/// interest to the rule (`09` §3.4).
pub(crate) fn keep_vote_site<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    qual: &NsQualChain,
    name: Span,
) -> Option<KeepSite> {
    match classify_whole_name(ctx, qual, name) {
        WholeNamePlacement::Editable { file, lo, hi, tier, macro_site } => {
            Some(KeepSite { file, lo, hi, tier, macro_site })
        }
        WholeNamePlacement::Uneditable { .. } => {
            // For a crossing kept reference (e.g. `NSNAME::s()` or `NS dep`),
            // cast a tier-0 keep vote at the expanding-file span if it is clean
            // and owned; macro-body tokens are voted separately by
            // `macro_body_qualifier_keeps`.
            let whole = whole_name_span(ctx, qual, name);
            let fr = ranges::file_range_of_span(ctx.sm(), whole)?;
            if fr.tier == Tier::File
                && ctx.is_real_file(fr.file)
                && ctx.file_class(fr.file) == FileClass::Owned
                && ctx.is_clean_file(fr.file)
            {
                Some(KeepSite {
                    file: fr.file,
                    lo: u64::from(fr.lo),
                    hi: u64::from(fr.hi),
                    tier: tiers::T0,
                    macro_site: None,
                })
            } else {
                None
            }
        }
    }
}

/// For a **kept** qualified reference (`NSNAME::s()`, `NS dep`), collects
/// tier-2 `keep` votes at any namespace qualifier component spelled inside an
/// owned, clean macro definition body (`09` §3.4, §9.3; WP-193 W5
/// `move-define-name-qualifier-contested`).
pub(crate) fn macro_body_qualifier_keeps<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    qual: &NsQualChain,
) -> Vec<KeepSite> {
    let mut out = Vec::new();
    let ranges_list: Vec<Span> = {
        let table = &ctx.ast().written_refs;
        qual.components.iter().map(|&qid| table.get(qid).range).collect()
    };
    for span in ranges_list {
        if let RawLocTier::T2 { def_file, .. } = classify_loc(ctx, span.lo)
            && ctx.file_class(def_file) == FileClass::Owned
            && ctx.is_clean_file(def_file)
            && let Some((f, lo, hi)) = ranges::spelled_range(ctx.sm(), span)
            && f == def_file
        {
            let ms = invocation_macro_site(ctx.unit, span.lo, f);
            out.push(KeepSite {
                file: f,
                lo: u64::from(lo),
                hi: u64::from(hi),
                tier: tiers::T2,
                macro_site: ms,
            });
        }
    }
    out
}

/// Range of the outermost macro invocation's name token for `loc`, when `loc`
/// is a macro location expanding in a clean real file.
pub(crate) fn invocation_range(unit: &Unit<'_>, loc: Loc) -> Option<(FileId, u64, u64)> {
    if !loc.is_macro() {
        return None;
    }
    let sm = unit.sm();
    let exp = sm.expansion_loc(loc);
    let r = ranges::file_range(unit, exp, exp)?;
    if unit.real_path(r.file).is_none() || !sm.load_report(r.file).is_clean() {
        return None;
    }
    Some((r.file, u64::from(r.lo), u64::from(r.hi)))
}

/// Builds a `MacroSite` for `loc`'s outermost invocation iff that invocation
/// resides in `claim_file` (`spec/edits.md` §4.2).
pub(crate) fn invocation_macro_site(
    unit: &Unit<'_>,
    loc: Loc,
    claim_file: FileId,
) -> Option<MacroSite> {
    let (f, lo, hi) = invocation_range(unit, loc)?;
    if f != claim_file {
        return None;
    }
    let name = unit.sm().text(f).as_bytes().get(lo as usize..hi as usize)?;
    Some(MacroSite { name_start: lo, name: name.to_vec() })
}
