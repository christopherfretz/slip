//! Template primaries raw fact writer (`FACT_KIND_PRIMARIES`, S7).
//!
//! Records every link from an explicit or partial specialisation, explicit
//! instantiation, or written deduction guide to its primary template (and to
//! any intermediate partial specialisation), so the fold can iterate S7 to a
//! fixed point (`09-namespace-migration.md` §4 S7).

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_model::migrate::{MigrateRule, PrimariesFact, PrimaryLink};

use super::{FileCache, NsCache, is_synthetic_or_invalid};

pub(super) fn collect(
    unit: &Unit<'_>,
    _rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, PrimariesFact> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut by_file: BTreeMap<Vec<u8>, BTreeSet<PrimaryLink>> = BTreeMap::new();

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
        let guide = match ast.decls.get(d).kind() {
            DeclKind::CXXDeductionGuide => Some(d),
            DeclKind::FunctionTemplate => ast
                .template_info(d)
                .and_then(|i| i.pattern)
                .filter(|&p| ast.decls.get(p).kind() == DeclKind::CXXDeductionGuide),
            _ => None,
        };
        if let Some(g) = guide
            && let DeclNameView::DeductionGuide(template) = ast.names.view(ast.decls.get(g).name())
        {
            primaries.push(template);
        }

        if primaries.is_empty() {
            continue;
        }

        let dep_ent = keys.entity(d);
        let dep_in_from = ns_cache.under_from(ast, dep_ent);
        // Filter out unrelated system-header specialisations BEFORE computing any key (MF2).
        let any_relevant =
            dep_in_from || primaries.iter().any(|&p| ns_cache.under_from(ast, keys.entity(p)));
        if !any_relevant {
            continue;
        }

        let Ok(dep_key) = keys.key_id(dep_ent) else { continue };
        let Some((file, _)) = file_cache.loc_file(sm, ast.decls.get(d).loc()) else {
            continue;
        };

        for prim_decl in primaries {
            let prim_ent = keys.entity(prim_decl);
            if !dep_in_from && !ns_cache.under_from(ast, prim_ent) {
                continue;
            }
            let Ok(prim_key) = keys.key_id(prim_ent) else { continue };
            if dep_key != prim_key {
                by_file
                    .entry(file.clone())
                    .or_default()
                    .insert(PrimaryLink { dependent: dep_key, primary: prim_key });
            }
        }
    }

    let mut out = BTreeMap::new();
    for (file, links) in by_file {
        if !links.is_empty() {
            out.insert(file, PrimariesFact { links: links.into_iter().collect() });
        }
    }
    out
}
