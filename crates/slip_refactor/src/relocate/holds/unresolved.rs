//! What argument-dependent lookup finds where no function is chosen: fact kind
//! 39 (`spec/migrate.md` §2.2, WP-702). An unresolved call in a template and an
//! operator that is not viable leave no row of kind 7, for there is no function
//! to hold. A class that moves away from what its lookup finds can still give
//! such a call another meaning. Only a stay after a rejection reads the rows.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{
    AdlSet, REF_BUILTIN, Route, RouteKind, SPEC_BUILTIN, WrittenRefs,
};
use slip_model::migrate::unresolved::UnresolvedAdl;

use super::super::{FileCache, FriendTies, NsCache};
use super::{HolderCache, Keys, is_constant, resolve_bringer, resolve_found, resolve_site};

/// The associated-namespace routes of every row without a chosen function, with
/// what brings each namespace. The same few recur at most rows, so each is
/// given once.
fn routes(refs: &WrittenRefs) -> Vec<(DeclId, &[DeclId])> {
    let entries = refs.iter().filter(|(_, e)| e.entity.is_none() && e.flags & REF_BUILTIN == 0);
    let entries = entries.map(|(id, _)| (refs.adl_set(id), refs.routes(id)));
    let specs = refs.specs().map(|(_, row)| row);
    let specs = specs.filter(|r| r.entity.is_none() && r.flags & SPEC_BUILTIN == 0);
    let specs = specs.map(|r| (refs.spec_adl_set(r), refs.spec_routes(r)));
    let substs = refs.subst_keys().flat_map(|(key, _)| refs.subst_rows(key));
    let substs = substs.filter(|r| r.entity.is_none() && r.flags & SPEC_BUILTIN == 0);
    let substs = substs.map(|r| (refs.subst_adl_set(r), refs.subst_routes(r)));
    let others = refs.token_less_selections().filter(|r| r.entity.is_none());
    let others = others.map(|r| (refs.token_less_adl_set(r), refs.token_less_routes(r)));
    let rows: Vec<(Option<&AdlSet>, &[Route])> =
        entries.chain(specs).chain(substs).chain(others).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (set, routes) in rows {
        let Some(set) = set else { continue };
        for route in routes {
            // A hidden friend goes where its class goes.
            let RouteKind::AdlNamespace { ns } = route.kind else { continue };
            let found = (route.found, set.bringers(ns));
            if !found.1.is_empty() && seen.insert(found) {
                out.push(found);
            }
        }
    }
    out
}

/// By the file of the found function. A unit that has no name in the facts is
/// left out: the run then knows of no such lookup.
pub(in crate::relocate) fn collect(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, BTreeSet<UnresolvedAdl>> {
    let (ast, sm) = (unit.ast(), unit.sm());
    let (mut params, mut ties) = (HolderCache::default(), FriendTies::default());
    let mut out = BTreeMap::<Vec<u8>, BTreeSet<_>>::new();
    for (found, bringers) in routes(&ast.written_refs) {
        let mut resolve = || {
            let brought = bringers.iter().map(|&b| {
                resolve_bringer(ast, sm, keys, ns_cache, file_cache, &mut params, &mut ties, b)
            });
            let bringers = brought.collect::<Result<BTreeSet<_>, _>>()?;
            let unit =
                resolve_found(ast, sm, keys, ns_cache, file_cache, &mut params, &mut ties, found)?;
            let (file, site) = resolve_site(sm, None, file_cache, ast.decls.get(found).loc())?;
            Ok::<_, String>((file, UnresolvedAdl { site, found: unit, bringers }))
        };
        let Ok((file, row)) = resolve() else { continue };
        // Nothing can come apart if both sides are in one unit, or both stay.
        let fixed = is_constant(row.found) && row.bringers.iter().any(|&b| is_constant(b));
        if !fixed && !row.bringers.contains(&row.found) {
            out.entry(file).or_default().insert(row);
        }
    }
    out
}
