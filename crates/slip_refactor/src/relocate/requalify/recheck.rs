//! A dependent name's closed definition set contains destination identities.
//! Re-encode the original lookup rows when a repair changes those destinations.
use std::collections::{BTreeMap, BTreeSet};

use slip_digest::map::with_input;
use slip_digest::query::Keys;
use slip_digest::spelling::definition_set_key_after_move;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::written_refs::RefRole;
use slip_kiln::kiln::definition_lookup::{DeclIdentityMove, NamespaceRename};
use slip_kiln::ranges::{Tier, file_range_of_span_in};
use slip_model::Digest;
use slip_model::migrate::MigrateRule;

use super::{NsCache, namespace_scope_unit, spell, world};

/// File path and half-open byte range of an original dependent expression name.
pub type DefinitionSite = (Vec<u8>, u32, u32);

/// Return only unique, closed definition sets from the original written rows.
/// The movement is selected by the current namespace-scope units, including
/// file-scoped local keys. No candidate is inferred from the new spelling.
///
/// # Errors
/// Reports an unavailable digest input or an invalid selective movement.
pub fn recheck_definitions(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    movers: &BTreeSet<Digest>,
    sites: &BTreeSet<DefinitionSite>,
) -> Result<BTreeMap<DefinitionSite, Digest>, String> {
    let ast = unit.ast();
    let (from, to) = spell::namespace_paths(rule).ok_or("invalid namespace path")?;
    let rename = NamespaceRename { from: &from, to: &to };
    with_input(unit, &<[u8]>::to_vec, |input| {
        let mut keys = Keys::new(input);
        let mut ns = NsCache::new(rule);
        let mut moved = BTreeSet::new();
        let mut retained = BTreeSet::new();
        for decl in world::identity_declarations(ast).filter(|&d| ns.under_from(ast, d)) {
            let entity = ast.entity_key(ast.described_template(decl).unwrap_or(decl));
            let holder = namespace_scope_unit(ast, &keys, entity);
            if keys.unit_id(holder).is_ok_and(|k| movers.contains(&k)) {
                moved.insert(entity);
            } else if ast.partial_spec_info(entity).is_some() || ast.spec_info(entity).is_some() {
                retained.insert(entity);
            }
        }
        let movement = DeclIdentityMove::new(
            ast,
            unit.sm(),
            rename,
            &moved.into_iter().collect::<Vec<_>>(),
            &retained.into_iter().collect::<Vec<_>>(),
        )
        .map_err(|e| format!("cannot recheck definition sets: {e:?}"))?;
        let mut result = BTreeMap::new();
        for (id, row) in ast.written_refs.iter() {
            if row.role != RefRole::Expr {
                continue;
            }
            let Some(range) = slip_kiln::written::expression_name_span(unit, id)
                .and_then(|span| file_range_of_span_in(&unit.tokens(), span))
            else {
                continue;
            };
            if range.tier != Tier::File {
                continue;
            }
            let at = ((input.subject_path)(range.file), range.lo, range.hi);
            if sites.contains(&at) {
                let key = definition_set_key_after_move(&movement, id)
                    .ok_or("no closed definition set for repaired image")?;
                if result.insert(at, key).is_some() {
                    return Err("ambiguous definition set for repaired image".into());
                }
            }
        }
        Ok(result)
    })?
}
