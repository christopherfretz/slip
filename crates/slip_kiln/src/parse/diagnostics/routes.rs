//! WP-517. Read only Kiln's recorded routes. The writer supplies the
//! applied edit ranges for this exact parse of the post-image.

use super::{Kind, Site};
use crate::Unit;
use kiln_ast::{
    DeclId,
    decl::DeclKind,
    written_refs::{
        QualLink, QualStep, REF_DEPENDENT, REF_INEXACT, REF_UNRESOLVED, RefUdirPath, RouteState,
        WrittenRefId,
    },
};
use kiln_source::Span;
use std::collections::{BTreeMap, BTreeSet};

/// A lookup and a changed introduction along its recorded path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Route {
    pub lookup: Site,
    pub change: Site,
    pub directive: bool,
}

fn site(unit: &Unit<'_>, span: Span, introduction: bool) -> Option<Site> {
    let sm = unit.sm();
    let (file, lo) = sm.offset_of(sm.spelling_loc(span.lo))?;
    let (end, hi) = sm.offset_of(sm.spelling_loc(span.hi))?;
    if file != end || lo >= hi || (introduction && !unit.overlaid(file)) {
        return None;
    }
    let file = unit.input_for_file(file)?;
    (u64::from(hi) <= file.size).then(|| Site { file: file.clone(), lo, hi, kind: Kind::Range })
}

fn introductions(unit: &Unit<'_>, id: WrittenRefId) -> Option<Vec<DeclId>> {
    let ast = unit.ast();
    let refs = &ast.written_refs;
    let r = refs.get(id);
    if r.flags & (REF_INEXACT | REF_DEPENDENT) != 0
        || refs.route_state(id) != RouteState::Complete
        || matches!(refs.ref_udir_path_status(id), RefUdirPath::FailClosed)
    {
        return None;
    }
    // An unresolved call has no selected candidate. All of its complete
    // routes matter. A selected builtin never falls into this case.
    let failed = r.flags & REF_UNRESOLVED != 0;
    let mut result = Vec::new();
    let mut seen = false;
    for route in refs.routes(id) {
        if !failed && !refs.route_selected(id, route) {
            continue;
        }
        seen = true;
        result.extend_from_slice(refs.route_udirs(route));
        for step in refs.qual_steps(route) {
            if let QualStep::Udir(d) = step {
                result.push(*d);
            }
        }
        let mut found = route.found;
        let mut depth = 0;
        while matches!(
            ast.decls.get(found).kind(),
            DeclKind::UsingShadow | DeclKind::ConstructorUsingShadow
        ) {
            result.push(ast.shadow_using(found)?);
            let Some(next) = ast.shadow_named(found) else { break };
            depth += 1;
            if depth > ast.decls.len() {
                return None;
            }
            found = next;
        }
    }
    seen.then_some(result)
}

/// Keep the exact name ranges, including a terminal reached through a
/// qualifier. Do not infer a route from another reference at the same
/// location or from diagnostic candidates.
pub fn changed_routes(unit: &Unit<'_>, edited: impl Fn(&Site) -> bool) -> Vec<Route> {
    let ast = unit.ast();
    let refs = &ast.written_refs;
    let mut changed = BTreeMap::new();
    for d in ast.decls.ids() {
        let directive = match ast.decls.get(d).kind() {
            DeclKind::UsingDirective => true,
            DeclKind::Using => false,
            _ => continue,
        };
        let Some(extent) = ast.decl_extents.get(d) else { continue };
        let Some(change) = site(unit, extent.full, true) else { continue };
        if edited(&change) {
            changed.insert(d, (change, directive));
        }
    }
    if changed.is_empty() {
        return Vec::new();
    }
    let mut rows = BTreeSet::new();
    for (id, r) in refs.iter() {
        if r.flags & REF_INEXACT != 0 {
            continue;
        }
        // Each Entry supplies its own complete routes. In particular a
        // class member may be NotInScope even when its qualifier has a
        // selected namespace route (WP-517 rule 9).
        let mut cur = id;
        let mut linked = Vec::new();
        for _ in 0..refs.len() {
            if let Some(steps) = introductions(unit, cur) {
                linked.extend(steps.into_iter().filter_map(|d| changed.get(&d)));
            }
            let QualLink::Entry(q) = refs.get(cur).qualifier.link() else { break };
            cur = q;
        }
        if linked.is_empty() {
            continue;
        }
        let Some(lookup) = site(unit, r.range, false) else { continue };
        for (change, directive) in linked {
            rows.insert(Route {
                lookup: lookup.clone(),
                change: change.clone(),
                directive: *directive,
            });
        }
    }
    rows.into_iter().collect()
}
