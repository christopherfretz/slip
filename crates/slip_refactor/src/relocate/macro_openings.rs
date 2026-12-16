//! Observer facts for a replacement-list token that spells the migration root.
//! Join the token's deliveries with Kiln's written namespace definitions.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_kiln::Unit;
use slip_kiln::kiln::lex::TokKind;
use slip_kiln::kiln::pp::{DefSource, Fate, PpRecordScope};
use slip_kiln::kiln::source::Loc;
use slip_model::migrate::{MacroOpeningFate, MacroOpeningUse};
use slip_model::transform::FileClass;

use super::blocks::{opening_file_span, opening_start};
use super::{FileCache, NsCache};

/// WP-461. Query each direct child once. Kiln includes the nested
/// reopenings and is the sole authority for the affected declarations.
/// One unkeyable pin invalidates this reader's entire report.
pub(super) fn pin_report(
    unit: &Unit<'_>,
    namespaces: &mut NsCache<'_>,
    keys: &mut slip_digest::query::Keys<'_>,
) -> Option<slip_model::migrate::PinsPart> {
    unit.pp_record()?;
    let ast = unit.ast();
    let mut visited = HashSet::new();
    let mut pins = BTreeSet::new();
    for def in ast.namespace_defs() {
        let child = ast.primary_context(def.decl);
        if !visited.insert(child) || ast.is_anonymous_namespace(child) {
            continue;
        }
        let path = namespaces.path_with_anon(ast, child);
        let from = &namespaces.rule.from;
        if path.len() != from.len() + 1 || !path.starts_with(from) {
            continue;
        }
        for opening in slip_kiln::kiln::ast::ns_macro_openings(ast, child).ok()? {
            for pin in opening.pins {
                let owner = super::namespace_scope_unit(ast, keys, pin.decl);
                pins.insert(keys.unit_id(owner).ok()?);
            }
        }
    }
    Some(slip_model::migrate::PinsPart { pins: pins.into_iter().collect() })
}

pub(super) fn collect(
    unit: &Unit<'_>,
    root_name: &[u8],
    namespaces: &mut NsCache<'_>,
    files: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, BTreeSet<MacroOpeningUse>> {
    let Some(pp) = unit.pp_record() else { return BTreeMap::new() };
    let ast = unit.ast();
    let sm = unit.sm();
    let mut expanded = None;
    let mut by_file = BTreeMap::<Vec<u8>, BTreeSet<MacroOpeningUse>>::new();
    let mut named = HashMap::new();
    for def in ast.namespace_defs() {
        let Some(name) = def.name else { continue };
        let (macro_name, macro_brace) =
            (name.lo.is_macro(), def.lbrace.is_macro() || def.rbrace.is_some_and(Loc::is_macro));
        if macro_name {
            named.insert(name.lo, def.decl);
        }
        if (!macro_name && !macro_brace)
            || namespaces.path_with_anon(ast, def.decl) != namespaces.rule.from
        {
            continue;
        }
        let fate = if macro_name {
            let Some(body) = slip_kiln::ranges::body_range(unit, name) else { continue };
            if files.class(body.range.file) != FileClass::ReadOnly {
                continue;
            }
            MacroOpeningFate::ReadOnlyDefinition
        } else {
            MacroOpeningFate::MacroBraces
        };
        if let Some(extent) = ast.decl_extents.get(def.decl)
            && let Some((file, lo, hi)) = opening_file_span(sm, extent.full)
            && files.is_owned(file)
            && let Some(path) = files.path(file)
        {
            by_file.entry(path.to_vec()).or_default().insert(MacroOpeningUse { lo, hi, fate });
        }
    }
    for recorded in pp.defs() {
        if !recorded.source.is_file() && recorded.source != DefSource::Restored {
            continue;
        }
        for token in recorded.def.body() {
            let TokKind::Identifier(sym) = token.kind else { continue };
            if ast.symbols().as_str(sym).as_bytes() != root_name {
                continue;
            }
            let Some((file, lo)) = sm.offset_of(token.span.lo) else { continue };
            if !files.is_owned(file) {
                continue;
            }
            let Some((_, hi)) = sm.offset_of(token.span.hi) else { continue };
            let Some(path) = files.path(file).map(<[u8]>::to_vec) else { continue };
            let answer = pp.fates(sm, token.span.lo);
            let empty = answer.len() == 0;
            let fates = answer.map(|(_, fate)| match fate {
                Fate::Delivered { at } => {
                    if let Some(&decl) = named.get(&at) {
                        if namespaces.path_with_anon(ast, decl) != namespaces.rule.from {
                            return MacroOpeningFate::OtherRole;
                        }
                        if let Some(extent) = ast.decl_extents.get(decl)
                            && let Some((file, offset)) = opening_start(sm, extent.full)
                            && files.is_owned(file)
                            && let Some(path) = files.path(file)
                        {
                            return MacroOpeningFate::Root { file: path.to_vec(), offset };
                        }
                        MacroOpeningFate::Unrecorded
                    } else {
                        MacroOpeningFate::OtherRole
                    }
                }
                Fate::Pasted { .. } => MacroOpeningFate::Pasted,
                Fate::Stringized { .. } => MacroOpeningFate::Stringized,
                Fate::Dropped { .. } => MacroOpeningFate::Dropped,
                Fate::Invoked { .. } => MacroOpeningFate::Invoked,
                Fate::Directive { .. } => MacroOpeningFate::Directive,
                Fate::Unrecorded => MacroOpeningFate::Unrecorded,
            });
            let uses = by_file.entry(path).or_default();
            let (lo, hi) = (u64::from(lo), u64::from(hi));
            uses.extend(fates.map(|fate| MacroOpeningUse { lo, hi, fate }));
            if empty {
                let expanded = expanded.get_or_insert_with(|| {
                    pp.exps().iter().map(|row| row.def).collect::<HashSet<_>>()
                });
                let fate = if pp.scope() == PpRecordScope::Full
                    && recorded.source.is_file()
                    && pp.def_of(&recorded.def).is_some_and(|def| !expanded.contains(&def))
                {
                    MacroOpeningFate::Unused
                } else {
                    MacroOpeningFate::Unrecorded
                };
                uses.insert(MacroOpeningUse { lo, hi, fate });
            }
        }
    }
    by_file
}
