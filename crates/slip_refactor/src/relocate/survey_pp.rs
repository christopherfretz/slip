//! Preprocessor and literal/RTTI raw fact writers (`09` §3.3, §9.4, §11.1; WP-192):
//! - `FACT_KIND_MACRO_NAMES` (kind 23): macro definitions naming `--from` or entities under it.
//! - `FACT_KIND_UNCOVERED` (kind 25): owned-file unparsed ranges by cause with raw tokens and
//!   read-only inclusion tracking.
//! - `FACT_KIND_STRINGS_RTTI` (kind 26): owned string literals spelling `--from`,
//!   `typeid(...).name()`, `__PRETTY_FUNCTION__`, and `dlsym`-style symbol lookups.
//!
//! Pure functions of one translation unit, the migration rule, and the file
//! ownership classes: never reads a stay set, policy, or basis.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::expr::{ExprKind, PredefinedKind};
use slip_kiln::kiln::ast::ids::{DeclId, ExprId};
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::lex::{LexOptions, Lexer, Punct, Std, TokKind};
use slip_kiln::kiln::pp::{CondIx, CondOutcome, DefIx, ExpIx, IncOutcome, Origin, PpRecord};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager, Span};
use slip_kiln::written::DetailedRef;
use slip_model::Digest;
use slip_model::migrate::{
    MacroBodyToken, MacroExpansionObs, MacroNameEntry, MacroNamesFact, MigrateRule,
    StringsRttiEntry, StringsRttiFact, StringsRttiKind, UncoveredCause, UncoveredFact,
    UncoveredRange,
};
use slip_model::transform::FileClass;

use super::keyless::{Holder, unit_holding};
use super::survey_names::loc_line_col;
use super::{FileCache, NsCache, unit_key};

pub(super) struct PpSurveyOutput {
    pub macro_names: BTreeMap<Vec<u8>, MacroNamesFact>,
    pub uncovered: BTreeMap<Vec<u8>, UncoveredFact>,
    pub strings_rtti: BTreeMap<Vec<u8>, StringsRttiFact>,
}

/// Well-known dynamic symbol lookup callees reported in the strings/RTTI/symbols section (`09` §11.1).
const SYMBOL_LOOKUP_CALLEES: &[&str] =
    &["dlsym", "dlvsym", "GetProcAddress", "SearchForAddressOfSymbol"];

/// Collects `MacroNamesFact` (kind 23), `UncoveredFact` (kind 25), and `StringsRttiFact` (kind 26).
pub(super) fn collect(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> PpSurveyOutput {
    let macro_names = collect_macro_names(unit, all_refs, rule, keys, ns_cache, file_cache);
    let uncovered = collect_uncovered(unit, rule, keys, ns_cache, file_cache);
    let strings_rtti = collect_strings_rtti(unit, rule, file_cache);
    PpSurveyOutput { macro_names, uncovered, strings_rtti }
}

// ---------------------------------------------------------------------------
// Kind 23: MacroNamesFact

struct ExpAcc {
    referents: BTreeSet<Digest>,
    context_unit: Option<Digest>,
    qualified: bool,
    has_body_origin: bool,
}

type PerFileMacroNames = BTreeMap<Vec<u8>, BTreeMap<(u64, u64, Vec<u8>), MacroNameEntry>>;
type PerFileUncoveredRanges =
    BTreeMap<Vec<u8>, BTreeMap<(u64, u64, UncoveredCause), UncoveredRange>>;
type PerFileStringsRtti =
    BTreeMap<Vec<u8>, BTreeMap<(u64, u64, StringsRttiKind), StringsRttiEntry>>;

#[allow(
    clippy::too_many_lines,
    reason = "single-pass macro expansion indexing and definition audit"
)]
fn collect_macro_names(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, MacroNamesFact> {
    let Some(pp) = unit.pp_record() else {
        return BTreeMap::new();
    };
    let ast = unit.ast();
    let sm = unit.sm();
    let syms = ast.symbols();
    let from_root = rule.from[0].as_slice();
    let from_leaf = rule.from.last().map_or(from_root, Vec::as_slice);

    // Index references whose tokens originate from macro expansions (body or crossing arg/body).
    // Map: ExpIx -> (referent_keys, context_unit, qualified, has_body_origin)
    let mut by_exp: HashMap<ExpIx, ExpAcc> = HashMap::new();
    let mut defs_with_refs: HashSet<DefIx> = HashSet::new();
    let mut params_cache: Option<HashMap<DeclId, DeclId>> = None;

    for r in all_refs {
        if !r.name.lo.is_macro() && !r.first.is_macro() {
            continue;
        }
        if !ns_cache.under_from(ast, r.referent) {
            continue;
        }
        let name_orig = pp.origin(sm, r.name.lo);
        let first_orig = pp.origin(sm, r.first);
        let exp_and_body = match (name_orig, first_orig) {
            (Origin::Body { exp, .. }, _) | (_, Origin::Body { exp, .. }) => Some((exp, true)),
            _ => None,
        };
        let Some((exp, has_body)) = exp_and_body else { continue };
        let is_ns = ast.decls.get(r.referent).kind() == DeclKind::Namespace;
        let ref_unit_opt = if is_ns {
            None
        } else {
            match unit_holding(ast, keys, &mut params_cache, r.referent) {
                Holder::Unit(u) => Some(u),
                Holder::Text | Holder::Outside => None,
            }
        };
        let under_from = ref_unit_opt.is_some_and(|u| ns_cache.under_from(ast, u))
            || (is_ns && ns_cache.under_from(ast, r.referent));
        if !under_from {
            continue;
        }
        let def_ix = pp.exp(exp).def;
        defs_with_refs.insert(def_ix);
        let qualified = r.first != r.name.lo || r.global;
        let ctx_unit =
            r.enclosing.and_then(|enc| match unit_holding(ast, keys, &mut params_cache, enc) {
                Holder::Unit(u) if ns_cache.under_from(ast, u) => {
                    unit_key(ast, sm, keys, file_cache, u)
                }
                _ => None,
            });
        let acc = by_exp.entry(exp).or_insert_with(|| ExpAcc {
            referents: BTreeSet::new(),
            context_unit: ctx_unit,
            qualified,
            has_body_origin: has_body,
        });
        acc.qualified |= qualified;
        acc.has_body_origin |= has_body;
        if let Some(ref_unit) = ref_unit_opt
            && let Some(k) = unit_key(ast, sm, keys, file_cache, ref_unit)
        {
            acc.referents.insert(k);
        }
    }

    let mut by_file: PerFileMacroNames = BTreeMap::new();
    let mut exps_by_def: Option<HashMap<DefIx, Vec<ExpIx>>> = None;

    for def in pp.defs() {
        if !def.source.is_file() || !def.hash.is_valid() {
            continue;
        }
        let Some(def_ix) = pp.def_of(&def.def) else { continue };
        let has_refs = defs_with_refs.contains(&def_ix);
        // Fast zero-allocation pre-check: skip macros whose bodies never name
        // `from_root`/`from_leaf` and that produced no references under `--from`.
        let body_mentions_root = def.def.body().any(|tok| {
            if let TokKind::Identifier(sym) = tok.kind {
                let text = syms.as_str(sym).as_bytes();
                text == from_root || text == from_leaf
            } else {
                false
            }
        });
        if !body_mentions_root && !has_refs {
            continue;
        }
        let Some((file, class)) = file_cache.expansion_file(sm, def.hash) else { continue };
        let params: HashSet<_> = def.def.params().iter().copied().collect();

        // Scan the macro's body tokens for `from_root` / `from_leaf` and crossing `<from>::<param>`.
        let body_toks: Vec<_> = def.def.body().collect();
        let mut body_tokens: BTreeMap<(u64, u64), MacroBodyToken> = BTreeMap::new();
        let mut names_root_in_body = false;
        let mut is_crossing = false;

        for (i, tok) in body_toks.iter().enumerate() {
            let TokKind::Identifier(sym) = tok.kind else { continue };
            let text = syms.as_str(sym).as_bytes();
            if text == from_root || text == from_leaf {
                names_root_in_body = true;
                if let Some((lo, hi)) = token_file_offsets(sm, tok.span) {
                    body_tokens.entry((lo, hi)).or_insert(MacroBodyToken {
                        lo,
                        hi,
                        spelling: text.to_vec(),
                    });
                }
                // Check for `<from> :: <param>` crossing pattern (`09` §9.2 item 5, §9.3).
                if let (Some(t1), Some(t2)) = (body_toks.get(i + 1), body_toks.get(i + 2))
                    && t1.kind == TokKind::Punct(Punct::ColonColon)
                    && let TokKind::Identifier(psym) = t2.kind
                    && params.contains(&psym)
                {
                    is_crossing = true;
                }
            }
        }

        if !names_root_in_body && !has_refs {
            continue;
        }

        let name = syms.as_str(def.def.name()).as_bytes().to_vec();
        if name.is_empty() || name.contains(&0) {
            continue;
        }
        let (def_lo, def_hi) = macro_def_offsets(sm, def.hash, def.end);

        let map = exps_by_def.get_or_insert_with(|| {
            let mut m: HashMap<DefIx, Vec<ExpIx>> = HashMap::new();
            for (idx, exp) in pp.exps().iter().enumerate() {
                m.entry(exp.def).or_default().push(ExpIx::from_index(idx));
            }
            m
        });
        let mut expansion_count: u64 = 0;
        let mut exp_obs: BTreeSet<MacroExpansionObs> = BTreeSet::new();
        if let Some(exps) = map.get(&def_ix) {
            for &exp_ix in exps {
                expansion_count += 1;
                if let Some(acc) = by_exp.get(&exp_ix) {
                    exp_obs.insert(MacroExpansionObs {
                        referents: acc.referents.iter().copied().collect(),
                        context_unit: acc.context_unit,
                        qualified: acc.qualified,
                    });
                }
            }
        }

        by_file.entry(file).or_default().entry((def_lo, def_hi, name.clone())).or_insert(
            MacroNameEntry {
                name,
                def_lo,
                def_hi,
                is_readonly: class == FileClass::ReadOnly,
                is_crossing,
                body_tokens: body_tokens.into_values().collect(),
                expansion_count,
                expansions: exp_obs.into_iter().collect(),
            },
        );
    }

    by_file
        .into_iter()
        .filter_map(|(file, map)| {
            if map.is_empty() {
                None
            } else {
                Some((file, MacroNamesFact { macros: map.into_values().collect() }))
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Kind 25: UncoveredFact

#[allow(
    clippy::too_many_lines,
    reason = "collects read-only entry flags and all three uncovered causes in owned files"
)]
fn collect_uncovered(
    unit: &Unit<'_>,
    _rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, UncoveredFact> {
    let sm = unit.sm();
    let ast = unit.ast();
    let main_path = unit.main_file().and_then(|f| file_cache.path(f).map(<[u8]>::to_vec));

    // Track every owned file read by this TU and whether it was entered via an owned/rebuilt file.
    let mut owned_files: BTreeMap<Vec<u8>, bool /* entered_only_via_readonly */> = BTreeMap::new();
    for inp in unit.inputs() {
        if file_cache.ownership.class(&inp.path) == FileClass::Owned {
            let is_main = main_path.as_deref() == Some(inp.path.as_slice());
            // Start with `true` for included headers, `false` for main file; refined from `pp.incs()`.
            owned_files.insert(inp.path.clone(), !is_main);
        }
    }
    if let Some(mf) = &main_path
        && file_cache.ownership.class(mf) == FileClass::Owned
    {
        owned_files.insert(mf.clone(), false);
    }

    let Some(pp) = unit.pp_record() else {
        return owned_files
            .into_iter()
            .map(|(file, entered_ro)| {
                (file, UncoveredFact { entered_only_via_readonly: entered_ro, ranges: Vec::new() })
            })
            .collect();
    };

    // Refine `entered_only_via_readonly` from `pp.incs()`.
    let mut saw_any_inc: HashSet<Vec<u8>> = HashSet::new();
    let mut saw_non_ro_includer: HashSet<Vec<u8>> = HashSet::new();
    for inc in pp.incs() {
        if matches!(inc.outcome, IncOutcome::Entered { .. })
            && let Some(fid) = inc.file
            && let Some(target_path) = file_cache.path(fid).map(<[u8]>::to_vec)
            && owned_files.contains_key(&target_path)
        {
            saw_any_inc.insert(target_path.clone());
            let includer_class =
                file_cache.expansion_file(sm, inc.hash).map_or(FileClass::Owned, |(_, c)| c);
            if includer_class != FileClass::ReadOnly {
                saw_non_ro_includer.insert(target_path);
            }
        }
    }
    for (file, entered_ro) in &mut owned_files {
        *entered_ro = !(main_path.as_deref() == Some(file.as_slice())
            || saw_non_ro_includer.contains(file)
            || !saw_any_inc.contains(file));
    }

    // Collect raw uncovered spans first; only build `ns_spans_by_file` when at least
    // one uncovered range exists (avoiding O(openings) work on clean TUs and memoising
    // namespace keys by path so repeated namespace openings are strictly O(1)).
    let mut raw_ranges: Vec<(Vec<u8>, FileId, u64, u64, UncoveredCause)> = Vec::new();
    let mut push_range = |file: Vec<u8>, fid: FileId, lo: u64, hi: u64, cause: UncoveredCause| {
        if lo < hi {
            raw_ranges.push((file, fid, lo, hi, cause));
        }
    };

    // Cause 1: Skipped conditional groups (`#if 0`, `#ifdef UNDEF`, untaken `#else`/`#elif`).
    for (idx, cond) in pp.conds().iter().enumerate() {
        if !matches!(cond.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated) {
            continue;
        }
        if !matches!(file_cache.expansion_class(sm, cond.hash), Some((_, FileClass::Owned))) {
            continue;
        }
        let cix = CondIx::from_index(idx);
        let Some(group_span) = pp.group(sm, cix) else { continue };
        let Some((file, fid, lo, hi)) = span_with_fid_in_owned_file(sm, group_span, file_cache)
        else {
            continue;
        };
        push_range(file, fid, lo, hi, UncoveredCause::SkippedGroup);
    }

    // Cause 2: Unsubstituted macro arguments at ANY nesting depth (WA5: e.g. `assert(x)`
    // under `NDEBUG`, `LLVM_DEBUG(x)` -> `DEBUG_WITH_TYPE(DEBUG_TYPE, x)` -> `do {} while (0)`).
    collect_unsubstituted_args(unit, pp, file_cache, &mut push_range);

    // Cause 3: Unexpanded macro definitions in owned files.
    // Pre-index expanded `DefIx`es in one O(E) pass instead of scanning `pp.exps()` per def.
    let expanded_defs: HashSet<DefIx> = pp.exps().iter().map(|e| e.def).collect();
    for def in pp.defs() {
        if !def.source.is_file() || !def.hash.is_valid() || def.def.body().len() == 0 {
            continue;
        }
        if !matches!(file_cache.expansion_class(sm, def.hash), Some((_, FileClass::Owned))) {
            continue;
        }
        let Some(def_ix) = pp.def_of(&def.def) else { continue };
        if expanded_defs.contains(&def_ix) {
            continue;
        }
        let span = if def.end.is_valid() {
            Span::new(def.hash, def.end)
        } else {
            let name_span = def.def.span();
            if name_span.lo.is_valid() && name_span.hi.is_valid() {
                name_span
            } else {
                continue;
            }
        };
        if let Some((file, fid, lo, hi)) = span_with_fid_in_owned_file(sm, span, file_cache) {
            push_range(file, fid, lo, hi, UncoveredCause::UnexpandedMacro);
        }
    }

    let mut ranges_by_file: PerFileUncoveredRanges = BTreeMap::new();
    if !raw_ranges.is_empty() {
        let mut ns_spans_by_file: HashMap<Vec<u8>, Vec<(u64, u64, Digest)>> = HashMap::new();
        let mut ns_key_by_path: HashMap<Vec<Vec<u8>>, Option<Digest>> = HashMap::new();
        for d in ast.decls.ids() {
            let node = ast.decls.get(d);
            if node.kind() == DeclKind::Namespace
                && ns_cache.under_from(ast, d)
                && let Some(ext) = ast.decl_extents.get(d)
                && let Some((file, lo, hi)) = span_in_owned_file(sm, ext.full, file_cache)
            {
                let path = ns_cache.path_with_anon(ast, d);
                let key = *ns_key_by_path.entry(path).or_insert_with(|| {
                    let e = keys.entity(d);
                    keys.key_id(e).ok()
                });
                if let Some(k) = key {
                    ns_spans_by_file.entry(file).or_default().push((lo, hi, k));
                }
            }
        }
        let nest_by_file: HashMap<Vec<u8>, SpanNestIndex> = ns_spans_by_file
            .into_iter()
            .map(|(file, spans)| (file, SpanNestIndex::new(spans)))
            .collect();
        for (file, fid, lo, hi, cause) in raw_ranges {
            let tokens = lex_raw_identifiers(sm.text(fid), lo as usize, hi as usize);
            let context_unit = nest_by_file.get(&file).and_then(|idx| idx.innermost(lo, hi));
            ranges_by_file
                .entry(file)
                .or_default()
                .entry((lo, hi, cause))
                .or_insert(UncoveredRange { lo, hi, cause, context_unit, tokens });
        }
    }

    // SF3 (`spec/migrate.md` §2.3 Kind 25): emit `UncoveredFact` for EVERY owned file
    // read by this observer — even when `ranges` is empty and `entered_only_via_readonly`
    // is false — so the fold's per-file intersection drops ranges parsed by any observer.
    let mut out = BTreeMap::new();
    for (file, entered_ro) in owned_files {
        let ranges: Vec<UncoveredRange> =
            ranges_by_file.remove(&file).map(|m| m.into_values().collect()).unwrap_or_default();
        out.insert(file, UncoveredFact { entered_only_via_readonly: entered_ro, ranges });
    }
    out
}

/// WA5: detects macro arguments dropped at ANY nesting depth (including
/// `LLVM_DEBUG(x)` -> `DEBUG_WITH_TYPE("t", x)` -> `do {} while (false)`).
///
/// For every macro expansion invoked at an owned site, tracks which `(exp, arg, use_tok)`
/// substitutions are consumed as arguments of inner macro expansions. Any substitution
/// NOT consumed by an inner macro reaches the final expansion stream, marking all
/// underlying file tokens reachable through `Origin::Arg` chains as covered. An owned
/// argument range whose tokens are never covered is reported as `UnsubstitutedArg`.
#[allow(clippy::too_many_lines, reason = "transitive multi-depth macro argument survival analysis")]
fn get_use_toks<'a>(
    pp: &PpRecord,
    cache: &'a mut HashMap<(DefIx, usize), Vec<u32>>,
    def_ix: DefIx,
    p: usize,
) -> &'a [u32] {
    cache
        .entry((def_ix, p))
        .or_insert_with(|| pp.param_uses(def_ix, p).into_iter().map(|u| u.tok).collect())
        .as_slice()
}

#[allow(
    clippy::too_many_lines,
    reason = "three-phase nested macro argument survival and pre-expansion liveness walk"
)]
fn collect_unsubstituted_args(
    unit: &Unit<'_>,
    pp: &PpRecord,
    file_cache: &mut FileCache<'_>,
    push_range: &mut impl FnMut(Vec<u8>, FileId, u64, u64, UncoveredCause),
) {
    let sm = unit.sm();
    // Collect expansions invoked at owned file sites (including nested expansions of
    // read-only macros invoked from owned code).
    let mut owned_exps: Vec<ExpIx> = Vec::new();
    for (idx, exp) in pp.exps().iter().enumerate() {
        if matches!(file_cache.expansion_class(sm, exp.name), Some((_, FileClass::Owned))) {
            owned_exps.push(ExpIx::from_index(idx));
        }
    }
    if owned_exps.is_empty() {
        return;
    }

    // Lazily cache `param_uses(def, p)` body-token indices per `(DefIx, param_idx)`.
    let mut param_uses_cache: HashMap<(DefIx, usize), Vec<u32>> = HashMap::new();

    // 1. Mark every `(exp, arg, use_tok)` substitution that was consumed as an argument of
    //    an inner function-like macro expansion (following `Origin::Arg` transitively, plus
    //    `Origin::Made` body ranges for `#`/`##` tokens passed into an inner macro).
    let mut consumed_uses: HashSet<(ExpIx, u32, u32)> = HashSet::new();
    for &child_exp in &owned_exps {
        for arg in pp.args(child_exp) {
            for &tok_loc in arg.toks {
                if !tok_loc.is_macro() {
                    continue;
                }
                let mut cur = tok_loc;
                for _ in 0..64 {
                    match pp.origin(sm, cur) {
                        Origin::Arg { exp, arg: p, use_tok, from, .. } => {
                            consumed_uses.insert((exp, p, use_tok));
                            if from.is_macro() {
                                cur = from;
                            } else {
                                break;
                            }
                        }
                        Origin::Made { exp: Some(exp), body: Some((blo, bhi)), .. } => {
                            let def_ix = pp.exp(exp).def;
                            let n_params = pp.defs()[def_ix.index()].def.params().len();
                            for p in 0..n_params {
                                for &utok in get_use_toks(pp, &mut param_uses_cache, def_ix, p) {
                                    if utok >= blo && utok <= bhi {
                                        consumed_uses.insert((exp, p as u32, utok));
                                    }
                                }
                            }
                            break;
                        }
                        _ => break,
                    }
                }
            }
        }
    }

    // 1b. Track tokens eaten by a child expansion during pre-expansion of a parent
    //     expansion's argument (e.g. `KEEP_M(DROP3(x))` or `KEEP_M(ID_M(x))`): the child
    //     expansion (not the parent) owns whether those tokens survive.
    let mut preexpanded_arg_toks: HashMap<ExpIx, HashSet<Loc>> = HashMap::new();
    for &child_exp in &owned_exps {
        if let Some(parent_exp) = pp.parent(child_exp) {
            let set = preexpanded_arg_toks.entry(parent_exp).or_default();
            for arg in pp.args(child_exp) {
                for &tok_loc in arg.toks {
                    if !tok_loc.is_macro() {
                        set.insert(tok_loc);
                    }
                }
            }
        }
    }

    // 2. Every argument with at least one unconsumed substitution use reaches the final
    //    expansion stream; mark all underlying owned file tokens of its `arg.toks` covered
    //    (excluding raw tokens eaten by a pre-expanded child macro in that argument).
    let mut covered_file_locs: HashSet<Loc> = HashSet::new();
    let mut direct_surviving: HashSet<(ExpIx, usize)> = HashSet::new();
    for &exp_ix in &owned_exps {
        let def_ix = pp.exp(exp_ix).def;
        if !pp.defs()[def_ix.index()].def.is_function_like() {
            continue;
        }
        let eaten_by_child = preexpanded_arg_toks.get(&exp_ix);
        for (p, arg) in pp.args(exp_ix).enumerate() {
            if arg.toks.is_empty() {
                continue;
            }
            let use_toks = get_use_toks(pp, &mut param_uses_cache, def_ix, p);
            let survives_here =
                use_toks.iter().any(|&utok| !consumed_uses.contains(&(exp_ix, p as u32, utok)));
            if survives_here {
                direct_surviving.insert((exp_ix, p));
                for &tok_loc in arg.toks {
                    if !tok_loc.is_macro() && eaten_by_child.is_some_and(|s| s.contains(&tok_loc)) {
                        continue;
                    }
                    if let Some(floc) = trace_to_file_loc(pp, sm, tok_loc) {
                        covered_file_locs.insert(floc);
                    }
                }
            }
        }
    }

    // 3. Collect candidate uncovered spans from non-surviving arguments whose underlying
    //    owned file tokens were never covered by any surviving substitution.
    let mut candidates: BTreeMap<Vec<u8>, Vec<(FileId, u64, u64)>> = BTreeMap::new();
    for &exp_ix in &owned_exps {
        let def_ix = pp.exp(exp_ix).def;
        if !pp.defs()[def_ix.index()].def.is_function_like() {
            continue;
        }
        for (p, arg) in pp.args(exp_ix).enumerate() {
            if arg.toks.is_empty() || direct_surviving.contains(&(exp_ix, p)) {
                continue;
            }
            // Direct owned-file argument span (e.g. `LLVM_DEBUG(legacy::dbgs())`,
            // `RO_ASSERT(legacy::dbgs())`, `PASS(ID(legacy::dbgs()))`, `KEEP(DROP(x))`).
            if !arg.span.lo.is_macro() && !arg.span.hi.is_macro() {
                let any_covered = arg.toks.iter().any(|&t| covered_file_locs.contains(&t));
                if !any_covered
                    && let Some((file, fid, lo, hi)) =
                        span_with_fid_in_owned_file(sm, arg.span, file_cache)
                {
                    candidates.entry(file).or_default().push((fid, lo, hi));
                }
                continue;
            }
            // Nested macro argument (e.g. `DROP_SECOND(a, b)` inside variadic
            // `PASS(1, legacy::dbgs())`): trace each arg token back to its file loc.
            let mut by_file: HashMap<FileId, (u64, u64)> = HashMap::new();
            let mut any_covered = false;
            for &tok_loc in arg.toks {
                let Some(floc) = trace_to_file_loc(pp, sm, tok_loc) else { continue };
                if covered_file_locs.contains(&floc) {
                    any_covered = true;
                    continue;
                }
                let Some((fid, lo)) = sm.offset_of(floc) else { continue };
                if file_cache.class(fid) != FileClass::Owned {
                    continue;
                }
                let end_loc = unit.token_end(floc).unwrap_or(floc);
                let hi = sm.offset_of(end_loc).map_or(lo.saturating_add(1), |(_, o)| o.max(lo + 1));
                by_file
                    .entry(fid)
                    .and_modify(|(cur_lo, cur_hi)| {
                        *cur_lo = (*cur_lo).min(u64::from(lo));
                        *cur_hi = (*cur_hi).max(u64::from(hi));
                    })
                    .or_insert((u64::from(lo), u64::from(hi)));
            }
            if !any_covered {
                for (fid, (lo, hi)) in by_file {
                    if let Some(file) = file_cache.path(fid).map(<[u8]>::to_vec) {
                        candidates.entry(file).or_default().push((fid, lo, hi));
                    }
                }
            }
        }
    }

    // 4. Emit maximal uncovered argument spans per file (absorbing nested sub-spans
    //    such as `legacy::dbgs()` inside `ID(legacy::dbgs())` when the outer arg is dropped).
    for (file, mut spans) in candidates {
        spans.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| b.2.cmp(&a.2)));
        let mut kept: Vec<(FileId, u64, u64)> = Vec::new();
        for s in spans {
            if kept.last().is_some_and(|k| k.1 <= s.1 && s.2 <= k.2) {
                continue;
            }
            kept.push(s);
        }
        for (fid, lo, hi) in kept {
            push_range(file.clone(), fid, lo, hi, UncoveredCause::UnsubstitutedArg);
        }
    }
}

/// Follows `Origin::Arg { from, .. }` transitively to the underlying `Origin::File` location.
fn trace_to_file_loc(pp: &PpRecord, sm: &SourceManager, mut loc: Loc) -> Option<Loc> {
    for _ in 0..64 {
        match pp.origin(sm, loc) {
            Origin::File(floc) => return Some(floc),
            Origin::Arg { from, .. } => loc = from,
            _ => return None,
        }
    }
    None
}

/// Properly-nested interval index for O(log N + depth) innermost-opening lookup.
struct SpanNestIndex {
    spans: Vec<(u64, u64, Digest)>,
    parent: Vec<Option<usize>>,
}

impl SpanNestIndex {
    fn new(mut spans: Vec<(u64, u64, Digest)>) -> Self {
        spans.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
        let mut parent = vec![None; spans.len()];
        let mut stack: Vec<usize> = Vec::new();
        for (i, &(_, shi, _)) in spans.iter().enumerate() {
            while let Some(&top) = stack.last() {
                if spans[top].1 < shi {
                    stack.pop();
                } else {
                    break;
                }
            }
            parent[i] = stack.last().copied();
            stack.push(i);
        }
        Self { spans, parent }
    }

    fn innermost(&self, lo: u64, hi: u64) -> Option<Digest> {
        let idx = self.spans.partition_point(|&(slo, _, _)| slo <= lo);
        let mut cur = idx.checked_sub(1);
        while let Some(i) = cur {
            if self.spans[i].1 >= hi {
                return Some(self.spans[i].2);
            }
            cur = self.parent[i];
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Kind 26: StringsRttiFact

fn collect_strings_rtti(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, StringsRttiFact> {
    let ast = unit.ast();
    let sm = unit.sm();
    let from_str = MigrateRule::format_path(&rule.from);
    let from_root = String::from_utf8_lossy(&rule.from[0]).into_owned();

    // Collect synthetic `StringLiteral` children of `PredefinedExpr` so we don't double-report them.
    let mut predefined_lits: HashSet<ExprId> = HashSet::new();
    for raw_idx in 1..=ast.exprs.len() {
        let Some(eid) = ExprId::try_new(u32::try_from(raw_idx).unwrap_or(0)) else { continue };
        if ast.exprs.get(eid).kind() == ExprKind::PredefinedExpr
            && let Some(lit) = ast.exprs.predefined_name(eid)
        {
            predefined_lits.insert(lit);
        }
    }

    let mut by_file: PerFileStringsRtti = BTreeMap::new();

    for raw_idx in 1..=ast.exprs.len() {
        let Some(eid) = ExprId::try_new(u32::try_from(raw_idx).unwrap_or(0)) else { continue };
        let node = ast.exprs.get(eid);
        if !matches!(
            node.kind(),
            ExprKind::StringLiteral
                | ExprKind::PredefinedExpr
                | ExprKind::CXXMemberCallExpr
                | ExprKind::CallExpr
        ) {
            continue;
        }
        let loc = node.loc();
        let Some((fid, class)) = file_cache.expansion_class(sm, loc) else { continue };
        if class != FileClass::Owned {
            continue;
        }
        let Some(file) = file_cache.path(fid).map(<[u8]>::to_vec) else { continue };
        let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
        let lo = sm.offset_of(exp).map_or(0, |(_, o)| u64::from(o));
        let (line, col) = loc_line_col(sm, loc);

        match node.kind() {
            ExprKind::StringLiteral if !predefined_lits.contains(&eid) => {
                let lit_id = ast.exprs.string_lit(eid);
                let bytes = ast.strings.get(lit_id).1;
                let text = String::from_utf8_lossy(bytes);
                if string_spells_root(&text, &from_str, &from_root) {
                    let hi = lo.saturating_add(text.len().max(1) as u64);
                    by_file
                        .entry(file)
                        .or_default()
                        .entry((lo, hi, StringsRttiKind::StringLiteral))
                        .or_insert(StringsRttiEntry {
                            lo,
                            hi,
                            line,
                            col,
                            kind: StringsRttiKind::StringLiteral,
                            text: truncate_snippet(&text, 120),
                        });
                }
            }
            ExprKind::PredefinedExpr => {
                if ast.exprs.predefined_kind(eid) == PredefinedKind::PrettyFunction {
                    let hi = lo.saturating_add("__PRETTY_FUNCTION__".len() as u64);
                    by_file
                        .entry(file)
                        .or_default()
                        .entry((lo, hi, StringsRttiKind::PrettyFunction))
                        .or_insert(StringsRttiEntry {
                            lo,
                            hi,
                            line,
                            col,
                            kind: StringsRttiKind::PrettyFunction,
                            text: "__PRETTY_FUNCTION__".to_owned(),
                        });
                }
            }
            ExprKind::CXXMemberCallExpr | ExprKind::CallExpr => {
                collect_call_strings_rtti(ast, eid, node.a(), &file, (lo, line, col), &mut by_file);
            }
            _ => {}
        }
    }

    by_file
        .into_iter()
        .filter_map(|(file, map)| {
            if map.is_empty() {
                None
            } else {
                Some((file, StringsRttiFact { entries: map.into_values().collect() }))
            }
        })
        .collect()
}

fn collect_call_strings_rtti(
    ast: &Ast,
    eid: ExprId,
    callee_raw: u32,
    file: &[u8],
    (lo, line, col): (u64, u64, u64),
    by_file: &mut PerFileStringsRtti,
) {
    let Some(callee_e) = ExprId::try_new(callee_raw) else { return };
    let callee_clean = strip_parens_and_casts(ast, callee_e);
    if ast.exprs.get(callee_clean).kind() == ExprKind::MemberExpr {
        let mem_node = ast.exprs.get(callee_clean);
        let is_name_member = DeclId::try_new(mem_node.b()).is_some_and(|d| {
            let mut s = String::new();
            ast.write_decl_name(d, false, &mut s);
            s == "name"
        });
        if is_name_member
            && let Some(base_e) = ExprId::try_new(mem_node.a())
            && is_typeid_expr(ast, base_e)
        {
            let hi = lo.saturating_add(6);
            by_file
                .entry(file.to_vec())
                .or_default()
                .entry((lo, hi, StringsRttiKind::TypeidName))
                .or_insert(StringsRttiEntry {
                    lo,
                    hi,
                    line,
                    col,
                    kind: StringsRttiKind::TypeidName,
                    text: "typeid(...).name()".to_owned(),
                });
        }
    }

    // Check for `dlsym` / `dlvsym` / `GetProcAddress` / `SearchForAddressOfSymbol`
    // called with a string literal argument.
    if let Some(fn_name) = direct_callee_name(ast, callee_clean)
        && SYMBOL_LOOKUP_CALLEES.contains(&fn_name.as_str())
    {
        let mut kids = Vec::new();
        ast.exprs.children_into(eid, &ast.lists, &mut kids);
        for &arg in kids.iter().skip(1) {
            if let Some(lit_str) = expr_string_literal(ast, arg) {
                let hi = lo.saturating_add(fn_name.len().max(1) as u64);
                let snippet = format!("{fn_name}(\"{}\")", truncate_snippet(&lit_str, 80));
                by_file
                    .entry(file.to_vec())
                    .or_default()
                    .entry((lo, hi, StringsRttiKind::SymbolLookup))
                    .or_insert(StringsRttiEntry {
                        lo,
                        hi,
                        line,
                        col,
                        kind: StringsRttiKind::SymbolLookup,
                        text: snippet,
                    });
                break;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers

fn strip_parens_and_casts(ast: &Ast, mut e: ExprId) -> ExprId {
    for _ in 0..32 {
        let n = ast.exprs.get(e);
        match n.kind() {
            ExprKind::ParenExpr
            | ExprKind::ImplicitCastExpr
            | ExprKind::CStyleCastExpr
            | ExprKind::CXXStaticCastExpr
            | ExprKind::CXXConstCastExpr
            | ExprKind::CXXReinterpretCastExpr
            | ExprKind::CXXFunctionalCastExpr
            | ExprKind::ExprWithCleanups
            | ExprKind::MaterializeTemporaryExpr => {
                if let Some(sub) = ExprId::try_new(n.a()) {
                    e = sub;
                } else {
                    break;
                }
            }
            _ => break,
        }
    }
    e
}

fn is_typeid_expr(ast: &Ast, e: ExprId) -> bool {
    let clean = strip_parens_and_casts(ast, e);
    ast.exprs.get(clean).kind() == ExprKind::CXXTypeidExpr
}

fn direct_callee_name(ast: &Ast, callee: ExprId) -> Option<String> {
    let n = ast.exprs.get(callee);
    let decl_id = match n.kind() {
        ExprKind::DeclRefExpr => DeclId::try_new(n.a()),
        ExprKind::MemberExpr => DeclId::try_new(n.b()),
        _ => None,
    }?;
    let mut s = String::new();
    ast.write_decl_name(ast.strip_shadow(decl_id), false, &mut s);
    (!s.is_empty()).then_some(s)
}

fn expr_string_literal(ast: &Ast, e: ExprId) -> Option<String> {
    let clean = strip_parens_and_casts(ast, e);
    if ast.exprs.get(clean).kind() != ExprKind::StringLiteral {
        return None;
    }
    let lit = ast.exprs.string_lit(clean);
    Some(String::from_utf8_lossy(ast.strings.get(lit).1).into_owned())
}

fn string_spells_root(text: &str, from_path: &str, from_root: &str) -> bool {
    let qualified = format!("{from_path}::");
    if text.contains(&qualified) {
        return true;
    }
    let root_qual = format!("{from_root}::");
    if text.contains(&root_qual) {
        return true;
    }
    let ns_decl = format!("namespace {from_root}");
    if text.contains(&ns_decl) {
        return true;
    }
    text == from_path || text == from_root
}

fn truncate_snippet(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_owned()
    } else {
        let mut end = max;
        while end > 0 && !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}...", &s[..end])
    }
}

fn token_file_offsets(sm: &SourceManager, span: Span) -> Option<(u64, u64)> {
    let lo_loc = sm.spelling_loc(span.lo);
    let hi_loc = sm.spelling_loc(span.hi);
    let (f1, o1) = sm.offset_of(lo_loc)?;
    let (f2, o2) = sm.offset_of(hi_loc)?;
    if f1 == f2 && o1 < o2 { Some((u64::from(o1), u64::from(o2))) } else { None }
}

fn macro_def_offsets(sm: &SourceManager, hash: Loc, end: Loc) -> (u64, u64) {
    let lo = sm.offset_of(sm.spelling_loc(hash)).map_or(0, |(_, o)| u64::from(o));
    let hi = if end.is_valid() {
        sm.offset_of(sm.spelling_loc(end)).map_or(lo, |(_, o)| u64::from(o)).max(lo)
    } else {
        lo
    };
    (lo, hi)
}

fn span_in_owned_file(
    sm: &SourceManager,
    span: Span,
    file_cache: &mut FileCache<'_>,
) -> Option<(Vec<u8>, u64, u64)> {
    let (file, _, lo, hi) = span_with_fid_in_owned_file(sm, span, file_cache)?;
    Some((file, lo, hi))
}

fn span_with_fid_in_owned_file(
    sm: &SourceManager,
    span: Span,
    file_cache: &mut FileCache<'_>,
) -> Option<(Vec<u8>, FileId, u64, u64)> {
    if !span.lo.is_valid() || !span.hi.is_valid() {
        return None;
    }
    let lo_loc = if span.lo.is_macro() { sm.expansion_loc(span.lo) } else { span.lo };
    let hi_loc = if span.hi.is_macro() { sm.expansion_loc(span.hi) } else { span.hi };
    let (f1, o1) = sm.offset_of(lo_loc)?;
    let (f2, o2) = sm.offset_of(hi_loc)?;
    if f1 != f2 || o1 >= o2 {
        return None;
    }
    if file_cache.class(f1) != FileClass::Owned {
        return None;
    }
    let file = file_cache.path(f1)?.to_vec();
    Some((file, f1, u64::from(o1), u64::from(o2)))
}

/// Lexes `[lo..hi)` of `source` with Kiln's C++ lexer and returns distinct
/// non-keyword identifier tokens in sorted byte order (`09` §9.4).
fn lex_raw_identifiers(source: &str, lo: usize, hi: usize) -> Vec<Vec<u8>> {
    let hi = hi.min(source.len());
    if lo >= hi || !source.is_char_boundary(lo) || !source.is_char_boundary(hi) {
        return Vec::new();
    }
    let slice = &source[lo..hi];
    let sm = SourceManager::new();
    let Ok(fid) = sm.add_virtual("<uncovered>", slice.to_owned()) else {
        return Vec::new();
    };
    let syms = slip_kiln::kiln::source::symbol::Interner::new();
    let base = sm.loc(fid, 0);
    let mut lexer = Lexer::new(&sm, &syms, fid, base, LexOptions::new(Std::Cxx26));
    let mut out: BTreeSet<Vec<u8>> = BTreeSet::new();
    loop {
        let tok = lexer.next();
        match tok.kind {
            TokKind::Eof => break,
            TokKind::Identifier(sym) => {
                let s = syms.as_str(sym);
                if !is_cxx_keyword(s) && !s.is_empty() && !s.as_bytes().contains(&0) {
                    out.insert(s.as_bytes().to_vec());
                }
            }
            _ => {}
        }
    }
    out.into_iter().collect()
}

fn is_cxx_keyword(s: &str) -> bool {
    matches!(
        s,
        "alignas"
            | "alignof"
            | "and"
            | "and_eq"
            | "asm"
            | "auto"
            | "bitand"
            | "bitor"
            | "bool"
            | "break"
            | "case"
            | "catch"
            | "char"
            | "char8_t"
            | "char16_t"
            | "char32_t"
            | "class"
            | "compl"
            | "concept"
            | "const"
            | "consteval"
            | "constexpr"
            | "constinit"
            | "const_cast"
            | "continue"
            | "co_await"
            | "co_return"
            | "co_yield"
            | "decltype"
            | "default"
            | "delete"
            | "do"
            | "double"
            | "dynamic_cast"
            | "else"
            | "enum"
            | "explicit"
            | "export"
            | "extern"
            | "false"
            | "float"
            | "for"
            | "friend"
            | "goto"
            | "if"
            | "inline"
            | "int"
            | "long"
            | "mutable"
            | "namespace"
            | "new"
            | "noexcept"
            | "not"
            | "not_eq"
            | "nullptr"
            | "operator"
            | "or"
            | "or_eq"
            | "private"
            | "protected"
            | "public"
            | "register"
            | "reinterpret_cast"
            | "requires"
            | "return"
            | "short"
            | "signed"
            | "sizeof"
            | "static"
            | "static_assert"
            | "static_cast"
            | "struct"
            | "switch"
            | "template"
            | "this"
            | "thread_local"
            | "throw"
            | "true"
            | "try"
            | "typedef"
            | "typeid"
            | "typename"
            | "union"
            | "unsigned"
            | "using"
            | "virtual"
            | "void"
            | "volatile"
            | "wchar_t"
            | "while"
            | "xor"
            | "xor_eq"
    )
}
