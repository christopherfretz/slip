//! The `only_by_inclusion` raw fact writer (`FACT_KIND_ONLY_BY_INCLUSION`,
//! fact kind 7; WP-197 deliverable 0).
//!
//! For every dependency entry of this unit's ownership facts (kind 1), whether
//! the entity is a dependency entity **only by the per-inclusion rule** in this
//! observer (`spec/verify.md` §9.2: every declaration in a file that is not
//! read-only by its own path, entered through a read-only one) **and** is one
//! `slip verify` then counts as an owned member is: keyed directly under a
//! namespace (`Parent::Unit` of a namespace; not `c_linkage`), not a
//! specialisation, not a deduction guide of a dependency's template. Such an
//! entity, left in the old namespace, counts in `direct(r)` unless it is in
//! `Declared.kept`, so `09` §4 lists it in `kept`. The predicate is the walk's
//! (`Keys::only_by_inclusion`, `owned.rs`), never a second implementation.
//!
//! Pure function of the unit, the rule and the run's files (`WP-175` decision 1).

use std::collections::{BTreeMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::{DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_model::Digest;
use slip_model::keys::Parent;
use slip_model::migrate::{OnlyByInclusionFact, OwnershipFact};

use super::{NsCache, deduction_guide_template, is_synthetic_or_invalid, namespace_scope_unit};

/// The kind 7 row of each file whose kind 1 row has a dependency entry that is
/// one only by inclusion here. Linear in the declarations under `--from`; asks
/// `only_by_inclusion` only of entities that are not owned, and keys only those
/// for which it holds.
pub(super) fn collect(
    unit: &Unit<'_>,
    own_rows: &BTreeMap<Vec<u8>, OwnershipFact>,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
) -> BTreeMap<Vec<u8>, OnlyByInclusionFact> {
    let wanted: HashSet<Digest> = own_rows
        .values()
        .flat_map(|f| f.entities.iter().chain(f.local.iter()))
        .filter(|e| e.dependency)
        .map(|e| e.key)
        .collect();
    if wanted.is_empty() {
        return BTreeMap::new();
    }
    let ast = unit.ast();
    let mut flagged: HashSet<Digest> = HashSet::new();
    let mut seen: HashSet<DeclId> = HashSet::new();
    for d in ast.decls.ids() {
        let kind = ast.decls.get(d).kind();
        if matches!(
            kind,
            DeclKind::Namespace
                | DeclKind::Field
                | DeclKind::ParmVar
                | DeclKind::TemplateTypeParm
                | DeclKind::NonTypeTemplateParm
                | DeclKind::TemplateTemplateParm
                | DeclKind::AccessSpec
                | DeclKind::StaticAssert
                | DeclKind::UsingDirective
                | DeclKind::LinkageSpec
        ) || is_synthetic_or_invalid(ast, d)
        {
            continue;
        }
        if matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _))) {
            continue;
        }
        if !ns_cache.under_from(ast, d) {
            continue;
        }
        let e = keys.entity(d);
        if !seen.insert(e) || keys.owned(e) || !keys.only_by_inclusion(e) {
            continue;
        }
        // Counted by `spec/verify.md` §9.2 as an owned member is: keyed directly
        // under a namespace, not a specialisation (keyed under its template),
        // not a deduction guide of a dependency's template.
        if namespace_scope_unit(ast, keys, d) != e {
            continue;
        }
        let is_spec =
            ast.spec_info(e).is_some_and(|(_, si)| si.kind == SpecKind::ExplicitSpecialization)
                || ast.partial_spec_info(e).is_some();
        if is_spec {
            continue;
        }
        if let Some(t) = deduction_guide_template(ast, d)
            && !keys.owned(t)
        {
            continue;
        }
        let Ok(key) = keys.key(e) else { continue };
        if !matches!(key.parent, Parent::Unit(_)) {
            continue;
        }
        let id = key.id();
        if wanted.contains(&id) {
            flagged.insert(id);
        }
    }
    let mut out = BTreeMap::new();
    for (file, fact) in own_rows {
        let pick = |list: &[slip_model::migrate::OwnershipEntry]| -> Vec<Digest> {
            list.iter()
                .filter(|e| e.dependency && flagged.contains(&e.key))
                .map(|e| e.key)
                .collect()
        };
        let row = OnlyByInclusionFact { entities: pick(&fact.entities), local: pick(&fact.local) };
        if !row.entities.is_empty() || !row.local.is_empty() {
            out.insert(file.clone(), row);
        }
    }
    out
}
