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
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::definition_lookup::{
    DeclIdentityMove, DeclIdentityMoveError, DestinationCollisionKind, NamespaceRename,
};
use slip_model::Digest;
use slip_model::formats::clip_message;
use slip_model::migrate::MigrateRule;
use slip_model::outcome_digest::{Components, OutcomeRow, RowKind, RowVerdict};

use super::super::{NsCache, namespace_scope_unit};
use super::{spell, world};

/// What the reason of a source starts with whose move the front end refuses.
pub const REFUSED_MOVE: &str = "the front end refuses the move of the plan: ";

/// Why a source has no outcome.
#[derive(Clone, Debug, Default)]
pub struct NoMove {
    pub why: String,
    /// What the front end's refusal names, the incoming declaration first (WP-1047).
    pub declarations: Vec<OutcomeRow>,
}

impl From<String> for NoMove {
    fn from(why: String) -> Self {
        Self { why, declarations: Vec::new() }
    }
}

impl From<&str> for NoMove {
    fn from(why: &str) -> Self {
        why.to_owned().into()
    }
}

/// Calls `f` with the move of the judged plan in the source `input` of `unit`: `kept` are
/// the keys that stay (`Declared::kept`), and `read_only` says which files the
/// run does not own. `dropped` counts entries placed by a non-namespace
/// owner, by the kind of that owner, even if constructing the move fails.
///
/// # Errors
///
/// Why there is no such map: a namespace name that is no UTF-8, an entity
/// without a key, or the front end's refusal by its name, with what it names.
pub fn with_judged_move<R>(
    unit: &Unit<'_>,
    input: &Input<'_>,
    rule: &MigrateRule,
    kept: &[Digest],
    read_only: ReadOnly<'_>,
    dropped: &mut BTreeMap<String, u64>,
    f: impl FnOnce(&DeclIdentityMove<'_>) -> R,
) -> Result<R, NoMove> {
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
        .map_err(|e| no_move(unit, &e))?;
    Ok(f(&map))
}

/// The front end's refusal: its words, then where each declaration is that it names. All
/// is read while the parse is alive: a declaration id is local to it and is never written.
fn no_move(unit: &Unit<'_>, error: &DeclIdentityMoveError) -> NoMove {
    let (words, named) = refusal(unit.ast(), error);
    let mut places = Vec::new();
    let declarations: Vec<_> = named
        .into_iter()
        .map(|d| {
            let (row, line) = declaration(unit, d);
            places.push(line.map_or_else(
                || "no place in a file".to_owned(),
                |line| format!("{}:{line}", String::from_utf8_lossy(&row.file)),
            ));
            row
        })
        .collect();
    let at =
        if places.is_empty() { String::new() } else { format!(", at {}", places.join(" and ")) };
    NoMove { why: format!("{REFUSED_MOVE}{words}{at}"), declarations }
}

/// The declaration `d` as a row, and its line. One that a macro writes is where the macro
/// is used.
fn declaration(unit: &Unit<'_>, d: DeclId) -> (OutcomeRow, Option<u32>) {
    let (ast, sm) = (unit.ast(), unit.sm());
    let node = ast.decls.get(d);
    let place = || {
        let (file, offset) = sm.offset_of(sm.expansion_loc(node.loc()))?;
        let line = sm.line_col(node.loc())?.line;
        Some((unit.real_path(file)?.to_vec(), u64::from(offset), line))
    };
    let place = Some(node.loc()).filter(|loc| loc.is_valid()).and_then(|_| place());
    let line = place.as_ref().map(|(.., line)| *line);
    let (file, offset) = place.map(|(file, offset, _)| (file, offset)).unwrap_or_default();
    let kind = match node.kind() {
        DeclKind::Function | DeclKind::FunctionTemplate => RowKind::Function,
        DeclKind::Var | DeclKind::VarTemplate => RowKind::Variable,
        DeclKind::CXXRecord | DeclKind::ClassTemplate => RowKind::Class,
        DeclKind::Enum => RowKind::Enumeration,
        _ => RowKind::Declared,
    };
    let row = OutcomeRow {
        kind,
        verdict: RowVerdict::Unknown,
        components: Components::default(),
        reason: String::new(),
        name: clip_message(&slip_digest::display_name(ast, d)).to_owned(),
        file,
        offset,
        key: None,
    };
    (row, line)
}

/// The refusal in the front end's own words: the name of the error, with the kind of
/// a collision, then the declarations that it names. With it are these declarations.
fn refusal(ast: &Ast, error: &DeclIdentityMoveError) -> (String, Vec<DeclId>) {
    use DeclIdentityMoveError::{
        ConflictingSelection, DestinationAmbiguous, DestinationCollision,
        DestinationInlineMismatch, InvalidNamespacePath, InvalidRetainedSpecialization,
        InvalidSelection, InvalidStay, SpecializationWithoutTemplate, StayInUnnamedNamespace,
        StayIsSpecialization, Unkeyable,
    };
    use DestinationCollisionKind::{Clash, OneEntity, SpecializationMayRebind};
    let name = |d| slip_digest::display_name(ast, d);
    let two = |what: &str, incoming, existing| {
        let words = format!("{what}: `{}` and `{}`", name(incoming), name(existing));
        (words, vec![incoming, existing])
    };
    let one = |what: &str, d| (format!("{what}: `{}`", name(d)), vec![d]);
    let none = |what: &str| (what.to_owned(), Vec::new());
    match *error {
        DestinationCollision { incoming, existing, kind } => {
            let collision =
                |kind: &str| two(&format!("DestinationCollision {kind}"), incoming, existing);
            match kind {
                Clash => collision("Clash"),
                OneEntity(entity) => collision(&format!("OneEntity({entity:?})")),
                SpecializationMayRebind { primary } => {
                    let (two, named) = collision("SpecializationMayRebind");
                    (format!("{two}, primary `{}`", name(primary)), named)
                }
            }
        }
        DestinationInlineMismatch { incoming, existing } => {
            two("DestinationInlineMismatch", incoming, existing)
        }
        DestinationAmbiguous { incoming, existing, .. } => {
            two("DestinationAmbiguous", incoming, existing)
        }
        InvalidNamespacePath => none("InvalidNamespacePath"),
        DeclIdentityMoveError::UndecidedQualifier { .. } => none("UndecidedQualifier"),
        InvalidSelection(d) => one("InvalidSelection", d),
        InvalidStay(d) => one("InvalidStay", d),
        StayInUnnamedNamespace(d) => one("StayInUnnamedNamespace", d),
        StayIsSpecialization(d) => one("StayIsSpecialization", d),
        InvalidRetainedSpecialization(d) => one("InvalidRetainedSpecialization", d),
        ConflictingSelection(d) => one("ConflictingSelection", d),
        SpecializationWithoutTemplate(d) => one("SpecializationWithoutTemplate", d),
        Unkeyable(d) => one("Unkeyable", d),
    }
}

/// What the front end is told of a plan.
struct Sides {
    /// The namespace that moves whole, once; nothing in a unit without it.
    moved: Vec<DeclId>,
    /// One declaration of each entity in it that stays, or of a namespace that stays with
    /// all that it has (WP-1047).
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
    let (mut seen, mut divided) = (HashSet::new(), HashSet::new());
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
                Err(NoKey::ContentKeyed) if !slip_digest::asm_makes_names(ast, unit) => {
                    // The front end takes it along with its namespace, which is then no stay.
                    divided.extend(namespaces_of(ast, entity));
                    continue;
                }
                Err(why) => {
                    let name = slip_digest::display_name(ast, unit);
                    return Err(format!("no key says whether `{name}` moves: {why:?}"));
                }
            }
        };
        if !stay {
            divided.extend(namespaces_of(ast, entity));
            continue;
        }
        if ast.partial_spec_info(entity).is_some() || ast.spec_info(entity).is_some() {
            retained.push(entity);
        } else {
            stays.push(entity);
        }
    }
    // A namespace that nothing moves in is one stay: "It keeps its placement, including its
    // nested declarations" (Kiln's spec/ast.md, WP-6903), so also those of an unnamed
    // namespace in it. Any other declaration of an unnamed namespace is a stay by itself.
    for stay in &mut stays {
        let whole = namespaces_of(ast, *stay)
            .take_while(|ns| !moved.contains(ns))
            .filter(|ns| !divided.contains(ns))
            .filter(|&ns| !ast.is_anonymous_namespace(ns) && !ast.in_anonymous_namespace(ns));
        *stay = whole.last().unwrap_or(*stay);
    }
    stays.sort_unstable();
    stays.dedup();
    retained.sort_unstable();
    Ok(Sides { moved, stays, retained })
}

/// The namespaces around `d`, the innermost first, each by its first declaration.
fn namespaces_of(ast: &Ast, d: DeclId) -> impl Iterator<Item = DeclId> + '_ {
    let up = move |&d: &DeclId| ast.semantic_parent(d);
    let around = std::iter::successors(ast.semantic_parent(d), up).take(256);
    let around = around.filter(|&ns| ast.decls.get(ns).kind() == DeclKind::Namespace);
    around.map(|ns| ast.entity_key(ns))
}

#[cfg(test)]
mod tests;
