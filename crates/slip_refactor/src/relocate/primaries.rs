//! Template primaries raw fact writer (`FACT_KIND_PRIMARIES`, S7), and its
//! annotation `FACT_KIND_PATH_FRIENDS`.
//!
//! Records every link from an explicit or partial specialisation, explicit
//! instantiation, or written deduction guide to its primary template (and to
//! any intermediate partial specialisation), so the fold can iterate S7 to a
//! fixed point (`09-namespace-migration.md` §4 S7).

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_model::migrate::{FactRow, MigrateRule, PrimariesFact, PrimaryLink};

use super::{
    FileCache, FriendTies, NsCache, deduction_guide_template, is_synthetic_or_invalid,
    namespace_scope_unit, unit_key,
};

pub(super) fn collect(
    unit: &Unit<'_>,
    _rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    ties: &FriendTies,
) -> BTreeMap<Vec<u8>, Vec<FactRow>> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut by_file: BTreeMap<Vec<u8>, BTreeSet<PrimaryLink>> = BTreeMap::new();

    // WB4 and WJ3 share the bidirectional stay worklist. Definitions written
    // in a class carry a physical annotation alongside their kind 4 link.
    for (friend, class, file) in &ties.links {
        by_file
            .entry(file.clone())
            .or_default()
            .insert(PrimaryLink { dependent: *friend, primary: *class });
    }

    for d in ast.decls.ids() {
        if is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let mut primaries = Vec::new();

        // Explicit / partial specialisations and explicit instantiations.
        if let Some((_, si)) = ast.spec_info(d) {
            if matches!(
                si.kind,
                SpecKind::ExplicitSpecialization
                    | SpecKind::ExplicitInstantiationDeclaration
                    | SpecKind::ExplicitInstantiationDefinition
            ) {
                primaries.push(si.template);
                if si.from != si.template {
                    primaries.push(si.from);
                }
            }
        } else if let Some((_, pi)) = ast.partial_spec_info(d) {
            primaries.push(pi.template);
        }

        // Deduction guides (direct or function-template pattern).
        if let Some(template) = deduction_guide_template(ast, d) {
            primaries.push(template);
        }

        if primaries.is_empty() {
            continue;
        }

        // WA3 / WA4: map both endpoints to their enclosing namespace-scope units so
        // only real units (never non-unit instantiations or member templates) enter
        // `PrimariesFact`, and scope TU-local templates by declaring file (MF-B).
        let dep_ent = namespace_scope_unit(ast, keys, d);
        let dep_in_from = ns_cache.under_from(ast, dep_ent);
        // Filter out unrelated system-header specialisations BEFORE computing any key (MF2).
        let any_relevant = dep_in_from
            || primaries
                .iter()
                .any(|&p| ns_cache.under_from(ast, namespace_scope_unit(ast, keys, p)));
        if !any_relevant {
            continue;
        }

        let Some(dep_key) = unit_key(ast, sm, keys, file_cache, dep_ent) else { continue };
        let Some((file, _)) = file_cache.expansion_file(sm, ast.decls.get(d).loc()) else {
            continue;
        };

        for prim_decl in primaries {
            let prim_ent = namespace_scope_unit(ast, keys, prim_decl);
            if !dep_in_from && !ns_cache.under_from(ast, prim_ent) {
                continue;
            }
            let Some(prim_key) = unit_key(ast, sm, keys, file_cache, prim_ent) else { continue };
            if dep_key != prim_key {
                by_file
                    .entry(file.clone())
                    .or_default()
                    .insert(PrimaryLink { dependent: dep_key, primary: prim_key });
            }
        }
    }

    // A link that anything else in the file writes too is not annotated.
    let mut path_friends: BTreeMap<Vec<u8>, BTreeSet<PrimaryLink>> = BTreeMap::new();
    for (friend, class, file) in &ties.path_links {
        let link = PrimaryLink { dependent: *friend, primary: *class };
        if by_file.entry(file.clone()).or_default().insert(link) {
            path_friends.entry(file.clone()).or_default().insert(link);
        }
    }

    let fact = |links: BTreeSet<_>| PrimariesFact { links: links.into_iter().collect() };
    let mut out = BTreeMap::<_, Vec<_>>::new();
    for (file, links) in by_file {
        out.entry(file).or_default().push(fact(links).into_row());
    }
    for (file, links) in path_friends {
        out.entry(file).or_default().push(fact(links).into_path_friends_row());
    }
    out
}
