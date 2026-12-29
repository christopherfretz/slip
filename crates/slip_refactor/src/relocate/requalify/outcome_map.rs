//! The name map of the plan that a pass judges, for the front end's outcome
//! digest of a reader's source (`spec/landed/migrate/WP-953.md`): which
//! declarations of the unit move, and which specializations stay behind.
//!
//! The plan is read from what verify is given of it, the declared changes: an
//! entity under the old name stays if one of its declarations is not in an
//! owned file or its key is among the kept ones, and moves otherwise. A wrong
//! side gives rows that are not equal, or a map that Kiln refuses; it cannot
//! make two entities one.

use std::collections::HashMap;

use slip_digest::query::{Keys, NoKey};
use slip_digest::{Input, ReadOnly};
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::definition_lookup::{DeclIdentityMove, NamespaceRename};
use slip_model::Digest;
use slip_model::migrate::MigrateRule;

use super::super::{NsCache, namespace_scope_unit};
use super::{spell, world};

/// Calls `f` with the move of the judged plan in the source `input`: `kept` are
/// the keys that stay (`Declared::kept`), and `read_only` says which files the
/// run does not own.
///
/// # Errors
///
/// Why there is no such map: a namespace name that is no UTF-8, an entity
/// without a key, or the front end's refusal.
pub fn with_judged_move<R>(
    input: &Input<'_>,
    rule: &MigrateRule,
    kept: &[Digest],
    read_only: ReadOnly<'_>,
    f: impl FnOnce(&DeclIdentityMove<'_>) -> R,
) -> Result<R, String> {
    let ast = input.ast;
    let (from, to) = spell::namespace_paths(rule).ok_or("the move's namespaces are not UTF-8")?;
    let mut keys = Keys::with_read_only(input, read_only);
    let (mut moved, retained) = sides(ast, rule, kept, &mut keys)?;
    let rename = NamespaceRename { from: &from, to: &to };
    let map = world::select(ast, input.sm, rename, &mut moved, &retained)
        .map_err(|e| format!("the front end refuses the move of the plan: {e:?}"))?;
    Ok(f(&map))
}

/// The movers, and the specializations that stay. A specialization can stay
/// while its template moves, so the front end is told of those that do.
fn sides(
    ast: &Ast,
    rule: &MigrateRule,
    kept: &[Digest],
    keys: &mut Keys<'_>,
) -> Result<(Vec<DeclId>, Vec<DeclId>), String> {
    let mut namespaces = NsCache::new(rule);
    let mut stays: HashMap<DeclId, bool> = HashMap::new();
    for d in world::identity_declarations(ast).filter(|&d| namespaces.under_from(ast, d)) {
        let entity = ast.entity_key(ast.described_template(d).unwrap_or(d));
        if stays.contains_key(&entity) {
            continue;
        }
        let unit = namespace_scope_unit(ast, keys, entity);
        let stay = !keys.owned(unit) || {
            match keys.key_id(unit) {
                Ok(key) => kept.binary_search(&key).is_ok(),
                // A template parameter, whose place is that of its template.
                Err(NoKey::NotAUnit) => continue,
                Err(why) => {
                    let name = slip_digest::display_name(ast, unit);
                    return Err(format!("no key says whether `{name}` moves: {why:?}"));
                }
            }
        };
        stays.insert(entity, stay);
    }
    let (mut moved, mut retained) = (Vec::new(), Vec::new());
    for (entity, stay) in stays {
        if !stay {
            moved.push(entity);
        } else if ast.partial_spec_info(entity).is_some() || ast.spec_info(entity).is_some() {
            retained.push(entity);
        }
    }
    moved.sort_unstable();
    retained.sort_unstable();
    Ok((moved, retained))
}
