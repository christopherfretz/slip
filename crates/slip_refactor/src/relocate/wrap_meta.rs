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
use slip_kiln::kiln::lex::TokKind;
use slip_kiln::kiln::pp::{DefSource, ExpIx, Origin};
use slip_model::migrate::{MigrateRule, NsInlineFactEntry, NsWrapMetaFact, OwnedMacroSite};
use slip_model::transform::{FileClass, is_file_path};

use super::blocks::{opening_start, owned_macro_body_token};
use super::opening::{header_copyable, opening_writer, owned_macro_header};
use super::{FileCache, NsCache, is_synthetic_or_invalid};

type InlineEntryKey = (bool, Vec<Vec<u8>>);
type InlineEntryFlags = (bool, bool, bool);

#[derive(Default)]
struct FileMetaAcc {
    inline_entries: BTreeMap<InlineEntryKey, InlineEntryFlags>,
    owned_macro_sites: BTreeSet<OwnedMacroSite>,
}

/// Collects per-file [`NsWrapMetaFact`] rows (fact kind 40) for `unit`.
#[allow(clippy::too_many_lines)]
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
    // WP-194 fix round 2 (rulings 1 and 2): the expansions that are owned rename
    // points (an owned macro writing a root opening's name, `09` §9.3 row 1).
    let mut rename_points: BTreeSet<ExpIx> = BTreeSet::new();
    let pp = unit.pp_record();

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
            && let Some((file_path, _)) = file_cache.expansion_file(sm, ast.decls.get(d).loc())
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
                && let Some((file_path, _)) = file_cache.expansion_file(sm, ast.decls.get(d).loc())
                && is_file_path(&file_path)
            {
                let first_is_readonly = file_cache
                    .expansion_file(sm, ast.decls.get(first).loc())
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
                && opening_writer(sm, ast.decls.get(d).loc(), ext, file_cache).is_owned_macro()
                && let Some((def_file_id, def_lo, def_hi)) =
                    owned_macro_body_token(sm, ext.name, old_ident, file_cache)
                && let Some(open_path) = file_cache.path(open_file).map(<[u8]>::to_vec)
                && let Some(def_path) = file_cache.path(def_file_id).map(<[u8]>::to_vec)
                && is_file_path(&open_path)
                && is_file_path(&def_path)
            {
                // Ruling 4: whether a wrap could respell this header exactly.
                let header_exact = owned_macro_header(sm, ast, ext, Some(d)).is_some()
                    || header_copyable(sm, ext, open_file, open_offset);
                if let Some(pp) = pp
                    && let Origin::Body { exp, .. } = pp.origin(sm, ext.name.lo)
                {
                    rename_points.insert(exp);
                }
                by_file.entry(open_path).or_default().owned_macro_sites.insert(OwnedMacroSite {
                    def_file: def_path,
                    def_lo,
                    def_hi,
                    open_offset,
                    header_exact,
                    foreign: false,
                });
            }
        }
    }

    // WP-194 fix round 3 (ruling 4, SF-C2): with no record, or one with a gap, the
    // uses of an owned macro are not all known, so every owned rename site is also
    // foreign: the fold refuses its renaming expansions (fail closed).
    match pp {
        Some(pp) if !uses_unknown(Some(pp.is_complete())) => {
            foreign_uses(unit, pp, old_ident, &rename_points, file_cache, &mut by_file);
        }
        _ => close_owned_sites(&mut by_file),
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

/// Whether Kiln's record cannot list every use of a macro (WP-194 fix round 3,
/// ruling 4): `record` is `None` when the unit has no record, else whether the
/// record is complete (`PpRecord::is_complete`: no truncation, no location space
/// exhausted, nothing restored or imported).
fn uses_unknown(record: Option<bool>) -> bool {
    record != Some(true)
}

/// Fails closed where the uses of the owned macros are unknown ([`uses_unknown`]):
/// every owned rename site's definition gets a `foreign` row in its file, so the
/// fold refuses `macro_body` at every expansion that would rename it.
fn close_owned_sites(by_file: &mut BTreeMap<Vec<u8>, FileMetaAcc>) {
    let owned: Vec<OwnedMacroSite> = by_file
        .values()
        .flat_map(|acc| acc.owned_macro_sites.iter())
        .filter(|s| !s.foreign)
        .cloned()
        .collect();
    for site in owned {
        by_file.entry(site.def_file.clone()).or_default().owned_macro_sites.insert(
            OwnedMacroSite {
                def_file: site.def_file,
                def_lo: site.def_lo,
                def_hi: site.def_hi,
                open_offset: 0,
                header_exact: false,
                foreign: true,
            },
        );
    }
}

/// Rulings 1 and 2 of WP-194 fix round 2: an owned macro whose body spells the old
/// root's name may be renamed only if every expansion of it is an owned rename point
/// (it writes a root opening's name and an owned macro writes that opening). Each
/// definition in an owned file whose body holds the old name as a token, with an
/// expansion that is not one of `rename_points` (`NSNAME::s()`, an `#if NSNAME`, a
/// read-only `RO_BEGIN` expanding it), gets a `foreign` row per such token, in the
/// definition's file. The fold then refuses every expansion that would rename it.
/// Reads Kiln's preprocessing record only: the definitions, their body tokens and
/// the expansions.
fn foreign_uses(
    unit: &Unit<'_>,
    pp: &slip_kiln::kiln::pp::PpRecord,
    old_ident: &[u8],
    rename_points: &BTreeSet<ExpIx>,
    file_cache: &mut FileCache<'_>,
    by_file: &mut BTreeMap<Vec<u8>, FileMetaAcc>,
) {
    let sm = unit.sm();
    let Some(old) = std::str::from_utf8(old_ident).ok().and_then(|s| unit.interner().get(s)) else {
        return;
    };
    let mut foreign_defs = BTreeSet::new();
    for (i, x) in pp.exps().iter().enumerate() {
        let e = ExpIx::from_index(i);
        if !rename_points.contains(&e) {
            foreign_defs.insert(x.def);
        }
    }
    if foreign_defs.is_empty() {
        return;
    }
    for def in pp.defs() {
        if def.source != DefSource::File
            || !pp.def_of(&def.def).is_some_and(|ix| foreign_defs.contains(&ix))
        {
            continue;
        }
        for tok in def.def.body() {
            if tok.kind != TokKind::Identifier(old) {
                continue;
            }
            let Some((file, lo)) = sm.offset_of(tok.span.lo) else { continue };
            let Some((hi_file, hi)) = sm.offset_of(tok.span.hi) else { continue };
            if hi_file != file || !file_cache.is_owned(file) || !sm.load_report(file).is_clean() {
                continue;
            }
            let Some(path) = file_cache.path(file).map(<[u8]>::to_vec) else { continue };
            if !is_file_path(&path) {
                continue;
            }
            by_file.entry(path.clone()).or_default().owned_macro_sites.insert(OwnedMacroSite {
                def_file: path,
                def_lo: u64::from(lo),
                def_hi: u64::from(hi),
                open_offset: 0,
                header_exact: false,
                foreign: true,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use slip_model::migrate::OwnedMacroSite;

    use super::{FileMetaAcc, close_owned_sites, uses_unknown};

    /// SF-C2 (WP-194 fix round 3, ruling 4): `foreign_uses` fails closed. No record
    /// and a record with a gap (`is_complete` false) both leave the uses of an owned
    /// macro unknown; only a complete record lists them. Kiln has no option that
    /// makes a record incomplete, so the predicate and the rows it causes are tested
    /// here on hand-built inputs (the test seam this round chose).
    #[test]
    fn sf_c2_foreign_uses_fail_closed_without_a_complete_record() {
        assert!(uses_unknown(None));
        assert!(uses_unknown(Some(false)));
        assert!(!uses_unknown(Some(true)));

        let site = |def_file: &[u8], open_offset: u64, foreign: bool| OwnedMacroSite {
            def_file: def_file.to_vec(),
            def_lo: 10,
            def_hi: 16,
            open_offset,
            header_exact: !foreign,
            foreign,
        };
        let mut by_file: BTreeMap<Vec<u8>, FileMetaAcc> = BTreeMap::new();
        by_file
            .entry(b"/a.h".to_vec())
            .or_default()
            .owned_macro_sites
            .insert(site(b"/m.h", 40, false));
        close_owned_sites(&mut by_file);
        let rows: Vec<&OwnedMacroSite> =
            by_file[&b"/m.h".to_vec()].owned_macro_sites.iter().collect();
        assert_eq!(
            rows,
            vec![&OwnedMacroSite {
                def_file: b"/m.h".to_vec(),
                def_lo: 10,
                def_hi: 16,
                open_offset: 0,
                header_exact: false,
                foreign: true,
            }]
        );
        // The rename site itself is kept.
        assert_eq!(by_file[&b"/a.h".to_vec()].owned_macro_sites.len(), 1);
    }
}
