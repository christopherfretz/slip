//! The name map of the plan that a pass judges, for the front end's outcome
//! digest of a reader's source (`spec/landed/migrate/WP-956.md`): the namespace
//! that moves, and what stays behind in it.
//!
//! The plan is read from what verify is given of it, the declared changes: an
//! entity under the old name stays if one of its declarations is not in an
//! owned file or its key is among the kept ones, and moves otherwise. A wrong
//! side gives rows that are not equal, or a map that Kiln refuses; it cannot
//! make two entities one.

use std::collections::{BTreeMap, HashSet};

use slip_digest::query::{Keys, NoKey};
use slip_digest::{Input, ReadOnly};
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::definition_lookup::{
    DeclIdentityMove, DeclIdentityMoveError, DestinationCollisionKind, NamespaceRename,
};
use slip_model::Digest;
use slip_model::migrate::MigrateRule;

use super::super::{NsCache, namespace_scope_unit};
use super::{spell, world};

/// Calls `f` with the move of the judged plan in the source `input`: `kept` are
/// the keys that stay (`Declared::kept`), and `read_only` says which files the
/// run does not own. `dropped` counts entries placed by a non-namespace
/// owner, by the kind of that owner, even if constructing the move fails.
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
    dropped: &mut BTreeMap<String, u64>,
    f: impl FnOnce(&DeclIdentityMove<'_>) -> R,
) -> Result<R, String> {
    let ast = input.ast;
    let (from, to) = spell::namespace_paths(rule).ok_or("the move's namespaces are not UTF-8")?;
    let mut keys = Keys::with_read_only(input, read_only);
    let Sides { moved, mut stays, retained } = sides(ast, rule, kept, &mut keys)?;
    // The only explicit movers are the root namespace openings themselves.
    // They belong to the translation unit. The separate specialization list
    // is selected by the template rules of with_stays.
    let mut listed = Vec::with_capacity(stays.len());
    for d in stays.drain(..) {
        let owner = DeclIdentityMove::owners_of(ast, d)
            .and_then(|owners| owners.first().copied())
            .ok_or_else(|| {
                format!("no placement owner for `{}`", slip_digest::display_name(ast, d))
            })?;
        let kind = ast.decls.get(owner).kind();
        if kind == DeclKind::Namespace {
            listed.push(d);
        } else {
            *dropped.entry(format!("{kind:?}").to_ascii_lowercase()).or_default() += 1;
        }
    }
    let rename = NamespaceRename { from: &from, to: &to };
    let map = DeclIdentityMove::with_stays(ast, input.sm, rename, &moved, &listed, &retained)
        .map_err(|e| format!("the front end refuses the move of the plan: {}", refusal(ast, &e)))?;
    Ok(f(&map))
}

/// The front end's refusal in its own words: the name of the error, with the kind of
/// a collision, then the declarations that it names. They are named while the parse
/// is alive: a declaration id is local to it and is never written.
fn refusal(ast: &Ast, error: &DeclIdentityMoveError) -> String {
    use DeclIdentityMoveError::{
        ConflictingSelection, DestinationAmbiguous, DestinationCollision,
        DestinationInlineMismatch, InvalidNamespacePath, InvalidRetainedSpecialization,
        InvalidSelection, InvalidStay, SpecializationWithoutTemplate, StayInUnnamedNamespace,
        StayIsSpecialization, Unkeyable,
    };
    use DestinationCollisionKind::{Clash, OneEntity, SpecializationMayRebind};
    let name = |d| slip_digest::display_name(ast, d);
    let two = |what: &str, incoming, existing| {
        format!("{what}: `{}` and `{}`", name(incoming), name(existing))
    };
    match *error {
        DestinationCollision { incoming, existing, kind } => {
            let collision =
                |kind: &str| two(&format!("DestinationCollision {kind}"), incoming, existing);
            match kind {
                Clash => collision("Clash"),
                OneEntity(entity) => collision(&format!("OneEntity({entity:?})")),
                SpecializationMayRebind { primary } => {
                    let two = collision("SpecializationMayRebind");
                    format!("{two}, primary `{}`", name(primary))
                }
            }
        }
        DestinationInlineMismatch { incoming, existing } => {
            two("DestinationInlineMismatch", incoming, existing)
        }
        DestinationAmbiguous { incoming, existing, .. } => {
            two("DestinationAmbiguous", incoming, existing)
        }
        InvalidNamespacePath => "InvalidNamespacePath".into(),
        DeclIdentityMoveError::UndecidedQualifier { .. } => "UndecidedQualifier".into(),
        InvalidSelection(_) => "InvalidSelection".into(),
        InvalidStay(_) => "InvalidStay".into(),
        StayInUnnamedNamespace(_) => "StayInUnnamedNamespace".into(),
        StayIsSpecialization(_) => "StayIsSpecialization".into(),
        InvalidRetainedSpecialization(_) => "InvalidRetainedSpecialization".into(),
        ConflictingSelection(_) => "ConflictingSelection".into(),
        SpecializationWithoutTemplate(_) => "SpecializationWithoutTemplate".into(),
        Unkeyable(_) => "Unkeyable".into(),
    }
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
    for d in world::placed_declarations(ast) {
        if !namespaces.under_from(ast, d) {
            continue;
        }
        let entity = ast.entity_key(ast.described_template(d).unwrap_or(d));
        // A function or variable with C linkage can be declared first in another
        // namespace. It is a member of that one, and the move of this one neither takes
        // it nor leaves it behind.
        if !seen.insert(entity) || !namespaces.under_from(ast, entity) {
            continue;
        }
        let unit = namespace_scope_unit(ast, keys, entity);
        let stay = !keys.owned(unit) || {
            match keys.key_id(unit) {
                Ok(key) => kept.binary_search(&key).is_ok(),
                // What has no place of its own is on no list. Nor is an owned `using enum` or
                // `asm`: its key is its content, by which `kept` names no `using enum`. What
                // it does is judged where that shows, at the names that find an enumerator
                // and in the unit's `asm` texts. A name that the assembler makes shows
                // nowhere, so an `asm` that makes one keeps the question.
                Err(NoKey::NotAUnit) => continue,
                Err(NoKey::ContentKeyed) if !slip_digest::asm_makes_names(ast, unit) => continue,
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

#[cfg(test)]
mod tests;
