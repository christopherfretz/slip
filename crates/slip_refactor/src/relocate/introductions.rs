//! Candidate-side forwarder facts from Kiln's positional introduction query.

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::requal::{
    NamespaceIntroduction, NamespaceIntroductionKind, NamespaceIntroductionVisibility,
    namespace_introductions,
};
use slip_kiln::kiln::source::Loc;
use slip_model::designator::{Designator, DesignatorHow, ScopeSeg};
use slip_model::forwarders::{Introduction, IntroductionsFact, NameLimit};
use slip_model::migrate::{FactRow, MigrateRule};

use super::{FileCache, NsCache, is_synthetic_or_invalid};

#[derive(Default)]
struct FileIntroductions {
    members: BTreeSet<Introduction>,
    limits: BTreeSet<(Designator, NameLimit)>,
}

pub(super) fn collect(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    scopes: &mut NsCache<'_>,
    files: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, FactRow> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut facts = BTreeMap::<Vec<u8>, FileIntroductions>::new();

    // The destination must have no resident of the same name, including
    // overloads of a different type or declarations in a read-only header.
    for decl in ast.decls.ids() {
        if is_synthetic_or_invalid(ast, decl)
            || !ast.is_file_context(decl)
            || !scopes.under_to(ast, decl)
        {
            continue;
        }
        let Some(mut name) = keys.designator(decl) else { continue };
        if !in_scope(&name, &rule.to) {
            continue;
        }
        let Some((file, _)) = files.expansion_class(sm, ast.decls.get(decl).loc()) else {
            continue;
        };
        let Some(path) = files.path(file) else { continue };
        name.scope.splice(
            ..rule.to.len(),
            rule.from.iter().map(|name| ScopeSeg::named(name.clone(), false)),
        );
        name.how = DesignatorHow::Declared;
        facts
            .entry(path.to_vec())
            .or_default()
            .limits
            .insert((name, NameLimit::DestinationResident));
    }

    if let Ok(rows) = namespace_introductions(ast, sm) {
        for row in rows {
            if !scopes.under_from(ast, row.decl) {
                continue;
            }
            let Some(path) = files.path(row.file).map(<[u8]>::to_vec) else { continue };
            if row.name_kinds.as_ref().is_some_and(|kinds| {
                kinds
                    .iter()
                    .any(|kind| !matches!(kind, DeclKind::Function | DeclKind::FunctionTemplate))
            }) && let Some(mut name) = keys.designator(row.decl)
                && in_scope(&name, &rule.from)
            {
                name.how = DesignatorHow::Declared;
                facts
                    .entry(path.clone())
                    .or_default()
                    .limits
                    .insert((name, NameLimit::NotFunction));
            }

            if row.kind == NamespaceIntroductionKind::Using
                || !row.first_in_unit
                || row.visible != NamespaceIntroductionVisibility::Member
                || !files.is_owned(row.file)
            {
                continue;
            }
            if let Some(introduction) = physical_introduction(unit, &row, keys) {
                facts.entry(path).or_default().members.insert(introduction);
            }
        }
    }
    facts
        .into_iter()
        .map(|(file, facts)| {
            let fact = IntroductionsFact {
                members: facts.members.into_iter().collect(),
                limits: facts.limits.into_iter().collect(),
            };
            (file, fact.into_row())
        })
        .collect()
}

fn physical_introduction(
    unit: &Unit<'_>,
    row: &NamespaceIntroduction,
    keys: &mut Keys<'_>,
) -> Option<Introduction> {
    let ast = unit.ast();
    let sm = unit.sm();
    let decl = ast.decls.get(row.decl);
    let open = ast.decls.lexical_ctx(row.decl).or_else(|| decl.ctx())?;
    ast.namespace_def(open)?;
    let open = ast.decl_extents.get(open)?.full.lo;
    let end = row.end?;
    if [open, row.begin, end].into_iter().any(Loc::is_macro) {
        return None;
    }
    let (open_file, opening) = sm.offset_of(open)?;
    let (begin_file, lo) = sm.offset_of(row.begin)?;
    let (end_file, hi) = sm.offset_of(end)?;
    if [open_file, begin_file, end_file].into_iter().any(|file| file != row.file)
        || sm.entry_bounds(open) != sm.entry_bounds(row.begin)
        || sm.entry_bounds(row.begin) != sm.entry_bounds(end)
        || opening >= lo
        || lo >= hi
    {
        return None;
    }
    Some(Introduction {
        key: keys.unit_id(row.entity).ok()?,
        opening: u64::from(opening),
        lo: u64::from(lo),
        hi: u64::from(hi),
    })
}

fn in_scope(name: &Designator, root: &[Vec<u8>]) -> bool {
    name.scope.len() >= root.len()
        && name.scope.iter().all(|seg| !seg.unnamed)
        && name.scope.iter().zip(root).all(|(seg, prefix)| seg.name == *prefix)
}
