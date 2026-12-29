//! WP-950. What a reader that does not parse declares twice.
use std::collections::{BTreeSet, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};

use slip_digest::Input;
use slip_digest::map::with_input;
use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::diagnostics::{Declared, Kind, UnitEvidence};
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::source::Loc;

/// The namespace, or the translation unit, that declares `d` itself.
fn scope(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let mut at = ast.decls.get(d).ctx()?;
    while matches!(ast.decls.get(at).kind(), DeclKind::LinkageSpec | DeclKind::Export) {
        at = ast.decls.get(at).ctx()?;
    }
    matches!(ast.decls.get(at).kind(), DeclKind::Namespace | DeclKind::TranslationUnit)
        .then(|| ast.primary_context(at))
}

/// The declarations of a scope that declares one name more than once, where the
/// front end refused one of them. None if the walk fails: this is evidence for a
/// report, and no shard and no verdict may depend on it.
pub(super) fn rows(unit: &Unit<'_>, subject: &dyn Fn(&[u8]) -> Vec<u8>) -> Vec<Declared> {
    let walk = || with_input(unit, subject, |input| collect(unit, input));
    catch_unwind(AssertUnwindSafe(walk)).ok().and_then(Result::ok).unwrap_or_default()
}

fn collect(unit: &Unit<'_>, input: &Input<'_>) -> Vec<Declared> {
    let (ast, sm) = (unit.ast(), unit.sm());
    let place = |loc: Loc| {
        let (file, offset) = sm.offset_of(loc)?;
        Some((unit.real_path(file)?.to_vec(), u64::from(offset)))
    };
    let mut named = HashMap::<_, (bool, Vec<_>)>::new();
    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        if node.name().is_empty() || !node.loc().is_valid() || node.kind() == DeclKind::Namespace {
            continue;
        }
        if let Some(scope) = scope(ast, d) {
            let (refused, all) = named.entry((scope, node.name())).or_default();
            *refused |= node.has(DeclFlags::INVALID);
            all.push(d);
        }
    }
    let mut keys = Keys::new(input);
    let mut out = Vec::new();
    let several = named.into_values().filter(|(refused, all)| *refused && all.len() > 1);
    for d in several.flat_map(|(_, all)| all) {
        let loc = ast.decls.get(d).loc();
        let Ok(key) = keys.key(d) else { continue };
        let (Some(written), Some(expanded)) =
            (place(sm.spelling_loc(loc)), place(sm.expansion_loc(loc)))
        else {
            continue;
        };
        let name = slip_digest::display_name(ast, keys.entity(d));
        out.push(Declared { written, expanded, key: key.id(), kind: key.kind, name });
    }
    out.sort();
    out.dedup();
    out
}

/// Only what is at a place that an error names.
pub(super) fn named(mut rows: Vec<Declared>, unit: &UnitEvidence) -> Vec<Declared> {
    let sites = unit.diagnostics.iter().flat_map(|d| &d.sites);
    let places: BTreeSet<_> = sites
        .filter(|s| matches!(s.kind, Kind::Subject | Kind::Declaration | Kind::Caret))
        .map(|s| (&s.file.path[..], u64::from(s.lo)))
        .collect();
    rows.retain(|row| places.contains(&(&row.written.0[..], row.written.1)));
    rows
}

#[cfg(test)]
mod tests;
