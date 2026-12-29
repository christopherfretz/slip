//! The name map of the plan that a pass judges, for the front end's outcome
//! digest of a reader's source (`spec/landed/migrate/WP-956.md`): the namespace
//! that moves, and what stays behind in it.
//!
//! The plan is read from what verify is given of it, the declared changes: an
//! entity under the old name stays if one of its declarations is not in an
//! owned file or its key is among the kept ones, and moves otherwise. A wrong
//! side gives rows that are not equal, or a map that Kiln refuses; it cannot
//! make two entities one.

use std::collections::HashSet;

use slip_digest::query::{Keys, NoKey};
use slip_digest::{Input, ReadOnly};
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::definition_lookup::{
    DeclIdentityMove, DeclIdentityMoveError, NamespaceRename,
};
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
/// without a key, or the front end's refusal by its name.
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
    let Sides { moved, stays, retained } = sides(ast, rule, kept, &mut keys)?;
    let rename = NamespaceRename { from: &from, to: &to };
    let map = DeclIdentityMove::with_stays(ast, input.sm, rename, &moved, &stays, &retained)
        .map_err(|e| format!("the front end refuses the move of the plan: {}", refusal(ast, &e)))?;
    Ok(f(&map))
}

/// The name of an error without the declarations that it has, whose ids mean
/// nothing outside their parse and would make one reason many. A namespace that
/// moves whole to a path that the source has is told from two entities that
/// collide there.
fn refusal(ast: &Ast, error: &DeclIdentityMoveError) -> String {
    let namespace = |d: DeclId| ast.decls.get(d).kind() == DeclKind::Namespace;
    if let DeclIdentityMoveError::DestinationCollision { incoming, existing } = *error
        && namespace(incoming)
        && namespace(existing)
    {
        return "DestinationCollision of the namespace".to_owned();
    }
    let mut words = format!("{error:?}");
    let end = words.find(|c: char| !c.is_alphanumeric()).unwrap_or(words.len());
    words.truncate(end);
    words
}

/// What the front end is told of a plan.
struct Sides {
    /// The namespace that moves whole, once; nothing in a unit without it.
    moved: Vec<DeclId>,
    /// One declaration of each entity in it that stays.
    stays: Vec<DeclId>,
    /// The specializations that stay. One can while its template moves.
    retained: Vec<DeclId>,
}

fn sides(
    ast: &Ast,
    rule: &MigrateRule,
    kept: &[Digest],
    keys: &mut Keys<'_>,
) -> Result<Sides, String> {
    let mut namespaces = NsCache::new(rule);
    let roots = ast.decls.ids().filter(|&d| {
        ast.decls.get(d).kind() == DeclKind::Namespace && namespaces.is_from_root(ast, d)
    });
    let mut moved: Vec<_> = roots.map(|d| ast.entity_key(d)).collect();
    moved.sort_unstable();
    moved.dedup();
    let (mut stays, mut retained) = (Vec::new(), Vec::new());
    let mut seen = HashSet::new();
    for d in world::placed_declarations(ast).filter(|&d| namespaces.under_from(ast, d)) {
        let entity = ast.entity_key(ast.described_template(d).unwrap_or(d));
        if !seen.insert(entity) {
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
        if !stay {
            continue;
        }
        if ast.partial_spec_info(entity).is_some() || ast.spec_info(entity).is_some() {
            retained.push(entity);
        } else {
            stays.push(entity);
        }
    }
    stays.sort_unstable();
    retained.sort_unstable();
    Ok(Sides { moved, stays, retained })
}
