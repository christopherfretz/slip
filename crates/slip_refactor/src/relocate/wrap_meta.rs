//! Raw fact writer for kind 40 (`FACT_KIND_NS_WRAP_META`, WP-194 / M4-M1b):
//! records namespace inline-ness observations (for `09` §5.3 `inline_reopening`
//! and `inline_mismatch` across observers) and owned-macro root opening sites
//! (for `09` §9.3 row 1 unanimous rename + whole-block wrapping).
//!
//! Pure function of one translation unit, `rule`, and `ownership`: never reads
//! a stay set, policy, basis, or another observer.

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::source::{FileId, SourceManager, Span};
use slip_kiln::ranges;
use slip_model::migrate::{MigrateRule, NsInlineFactEntry, NsWrapMetaFact, OwnedMacroSite};
use slip_model::transform::{FileClass, is_file_path};

use super::{FileCache, NsCache, is_synthetic_or_invalid};

type InlineEntryKey = (bool, Vec<Vec<u8>>);
type InlineEntryFlags = (bool, bool, bool);

#[derive(Default)]
struct FileMetaAcc {
    inline_entries: BTreeMap<InlineEntryKey, InlineEntryFlags>,
    owned_macro_sites: BTreeSet<OwnedMacroSite>,
}

/// Collects per-file [`NsWrapMetaFact`] rows (fact kind 40) for `unit`.
pub(super) fn collect(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, NsWrapMetaFact> {
    let ast = unit.ast();
    let sm = unit.sm();
    let Some(old_ident) = rule.from.last().map(Vec::as_slice) else {
        return BTreeMap::new();
    };

    let mut by_file: BTreeMap<Vec<u8>, FileMetaAcc> = BTreeMap::new();

    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != DeclKind::Namespace || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let under_to = ns_cache.under_to(ast, d);
        let under_from = ns_cache.under_from(ast, d);
        if !under_to && !under_from {
            continue;
        }

        let first = ast.first(d);
        let is_inline = ast.decls.namespace(first).is_some_and(NamespaceData::is_inline);

        if under_to
            && let Some(canon) = ns_cache.canonical_path(ast, d)
            && canon.len() >= rule.to.len()
            && let Some((file_path, _)) = file_cache.loc_file(sm, ast.decls.get(d).loc())
            && is_file_path(&file_path)
        {
            let rel_path = canon[rule.to.len()..].to_vec();
            let acc = by_file.entry(file_path).or_default();
            let entry = acc.inline_entries.entry((true, rel_path)).or_insert((false, false, false));
            entry.0 |= is_inline;
            entry.1 |= !is_inline;
        }

        if under_from {
            if is_inline
                && let Some(canon) = ns_cache.canonical_path(ast, d)
                && canon.len() >= rule.from.len()
                && let Some((file_path, _)) = file_cache.loc_file(sm, ast.decls.get(d).loc())
                && is_file_path(&file_path)
            {
                let first_is_readonly = file_cache
                    .loc_file(sm, ast.decls.get(first).loc())
                    .is_some_and(|(_, cls)| cls == FileClass::ReadOnly);
                let rel_path = canon[rule.from.len()..].to_vec();
                let acc = by_file.entry(file_path).or_default();
                let entry =
                    acc.inline_entries.entry((false, rel_path)).or_insert((false, false, false));
                entry.0 = true;
                entry.2 |= first_is_readonly;
            }

            // Owned-macro root opening sites (`09` §9.3 row 1).
            if ns_cache.path_with_anon(ast, d) == rule.from
                && let Some(ext) = ast.decl_extents.get(d)
                && let Some((open_file, open_offset)) = opening_start(sm, ext.full)
                && file_cache.is_owned(open_file)
                && is_owned_macro_opening(
                    sm,
                    ast.decls.get(d).loc(),
                    ext.full,
                    ext.body,
                    file_cache,
                )
                && let Some((def_file_id, def_lo, def_hi)) =
                    owned_macro_body_token(sm, ext.name, old_ident, file_cache)
                && let Some(open_path) = file_cache.path(open_file).map(<[u8]>::to_vec)
                && let Some(def_path) = file_cache.path(def_file_id).map(<[u8]>::to_vec)
                && is_file_path(&open_path)
                && is_file_path(&def_path)
            {
                by_file.entry(open_path).or_default().owned_macro_sites.insert(OwnedMacroSite {
                    def_file: def_path,
                    def_lo,
                    def_hi,
                    open_offset,
                });
            }
        }
    }

    let mut out = BTreeMap::new();
    for (file, acc) in by_file {
        let inline_entries: Vec<NsInlineFactEntry> = acc
            .inline_entries
            .into_iter()
            .map(|((is_dest, rel_path), (has_inline, has_non_inline, first_is_readonly))| {
                NsInlineFactEntry {
                    is_dest,
                    rel_path,
                    has_inline,
                    has_non_inline,
                    first_is_readonly,
                }
            })
            .collect();
        let owned_macro_sites: Vec<OwnedMacroSite> = acc.owned_macro_sites.into_iter().collect();
        if !inline_entries.is_empty() || !owned_macro_sites.is_empty() {
            out.insert(file, NsWrapMetaFact { inline_entries, owned_macro_sites });
        }
    }
    out
}

fn opening_start(sm: &SourceManager, span: Span) -> Option<(FileId, u64)> {
    if !span.lo.is_valid() {
        return None;
    }
    let lo_loc = if span.lo.is_macro() { sm.expansion_span(span.lo).lo } else { span.lo };
    let (f, lo) = sm.offset_of(lo_loc)?;
    Some((f, u64::from(lo)))
}

fn is_owned_macro_opening(
    sm: &SourceManager,
    decl_loc: slip_kiln::kiln::source::Loc,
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

fn owned_macro_body_token(
    sm: &SourceManager,
    name: Span,
    old_ident: &[u8],
    file_cache: &mut FileCache<'_>,
) -> Option<(FileId, u64, u64)> {
    let (def_file, lo, hi) = ranges::spelled_range(sm, name)?;
    if !file_cache.is_owned(def_file) || !sm.load_report(def_file).is_clean() {
        return None;
    }
    let bytes = sm.text(def_file).as_bytes().get(lo as usize..hi as usize)?;
    if bytes != old_ident {
        return None;
    }
    Some((def_file, u64::from(lo), u64::from(hi)))
}
