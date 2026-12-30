//! WP-950. What a reader that does not parse declares twice.
use std::collections::{BTreeSet, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};

use slip_digest::map::with_input;
use slip_digest::query::Keys;
use slip_digest::{Input, ReadOnly, ReadOnlyFiles};
use slip_kiln::Unit;
use slip_kiln::diagnostics::{Declared, Kind, Ruled, UnitEvidence};
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::source::Loc;
use slip_model::Digest;
use slip_model::declared::ExistingLocal;
use slip_model::keys::{KeyKind, RuleTable};
use slip_model::transform::Ownership;

/// A file and an offset in it.
pub type Place = (Vec<u8>, u64);

/// The namespace, or the translation unit, that declares `d` itself.
fn scope(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let mut at = ast.decls.get(d).ctx()?;
    while matches!(ast.decls.get(at).kind(), DeclKind::LinkageSpec | DeclKind::Export) {
        at = ast.decls.get(at).ctx()?;
    }
    matches!(ast.decls.get(at).kind(), DeclKind::Namespace | DeclKind::TranslationUnit)
        .then(|| ast.primary_context(at))
}

/// The same for the scope that has the name of `d`: an enumerator of an unscoped
/// enumeration has its name in the scope around that too.
fn scope_of_name(ast: &Ast, d: DeclId) -> Option<DeclId> {
    if ast.decls.get(d).kind() != DeclKind::EnumConstant {
        return scope(ast, d);
    }
    let of = ast.decls.get(d).ctx()?;
    if ast.is_scoped_enum(of) { None } else { scope(ast, of) }
}

/// Where the name of `d` is written, and where the expansion that wrote it is.
fn places(unit: &Unit<'_>, d: DeclId) -> Option<(Place, Place)> {
    let (sm, loc) = (unit.sm(), unit.ast().decls.get(d).loc());
    let place = |loc: Loc| {
        let (file, offset) = sm.offset_of(loc)?;
        Some((unit.real_path(file)?.to_vec(), u64::from(offset)))
    };
    Some((place(sm.spelling_loc(loc))?, place(sm.expansion_loc(loc))?))
}

/// What declares one name of one scope.
#[derive(Default)]
struct OfName {
    /// The front end refused one of `all`.
    refused: bool,
    all: Vec<DeclId>,
    enumerators: Vec<DeclId>,
    /// Each opening of a namespace.
    openings: Vec<DeclId>,
}

/// The declarations of a scope that declares one name more than once, where the
/// front end refused one of them, or where one of them is a namespace and another is
/// not (WP-997): it marks no namespace that it refused. None if the walk fails: this is
/// evidence for a report, and no shard and no verdict may depend on it.
pub fn rows(unit: &Unit<'_>, subject: &dyn Fn(&[u8]) -> Vec<u8>) -> Vec<Declared> {
    let walk = || with_input(unit, subject, |input| collect(unit, input));
    catch_unwind(AssertUnwindSafe(walk)).ok().and_then(Result::ok).unwrap_or_default()
}

fn collect(unit: &Unit<'_>, input: &Input<'_>) -> Vec<Declared> {
    let ast = unit.ast();
    let mut named = HashMap::<_, OfName>::new();
    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        if node.name().is_empty() || !node.loc().is_valid() {
            continue;
        }
        let Some(scope) = scope_of_name(ast, d) else { continue };
        let of = named.entry((scope, node.name())).or_default();
        match node.kind() {
            DeclKind::Namespace => of.openings.push(d),
            DeclKind::EnumConstant => of.enumerators.push(d),
            _ => {
                of.refused |= node.has(DeclFlags::INVALID);
                of.all.push(d);
            }
        }
    }
    let mut keys = Keys::new(input);
    let mut out = Vec::new();
    let of_name = |mut of: OfName| {
        let others = of.all.len() + of.enumerators.len();
        if !of.openings.is_empty() && others > 0 {
            of.all.append(&mut of.enumerators);
            of.all.append(&mut of.openings);
            return of.all;
        }
        if of.refused && of.all.len() > 1 { of.all } else { Vec::new() }
    };
    for d in named.into_values().flat_map(of_name) {
        let Ok(key) = keys.key(d) else { continue };
        let Some((written, expanded)) = places(unit, d) else { continue };
        let name = slip_digest::display_name(ast, keys.entity(d));
        let (key, kind) = (key.id(), key.kind);
        out.push(Declared { written, expanded, key, kind, name, source: None });
    }
    out.sort();
    out.dedup();
    out
}

/// Only what is at a place that an error names.
pub fn named(mut rows: Vec<Declared>, unit: &UnitEvidence) -> Vec<Declared> {
    let sites = unit.diagnostics.iter().flat_map(|d| &d.sites);
    let places: BTreeSet<_> = sites
        .filter(|s| matches!(s.kind, Kind::Subject | Kind::Declaration | Kind::Caret))
        .map(|s| (&s.file.path[..], u64::from(s.lo)))
        .collect();
    rows.retain(|row| places.contains(&(&row.written.0[..], row.written.1)));
    rows
}

/// Whether two of `rows` have one key.
pub fn collide(rows: &[Declared]) -> bool {
    let mut keys = BTreeSet::new();
    rows.iter().any(|row| !keys.insert(row.key))
}

/// Whether one of `rows` is a namespace and another is not. Two such declarations of one
/// name have two keys.
pub fn beside_namespace(rows: &[Declared]) -> bool {
    let is = |row: &Declared| row.kind == KeyKind::Namespace;
    rows.iter().any(is) && !rows.iter().all(is)
}

/// What moves, and how.
#[derive(Debug)]
pub struct Move<'a> {
    /// From the names of the source to those of the image.
    pub rules: &'a RuleTable,
    pub files: Option<&'a Ownership>,
    /// The keys in the source of what the plan keeps there, ascending.
    pub stays: &'a [Digest],
}

/// The declarations of the source that are asked for.
#[derive(Debug)]
pub struct Wanted {
    pub places: BTreeSet<(Place, Place)>,
    /// Each namespace that the move gives one of these keys, wherever it is opened: an
    /// opening that an edit wrote is at no place of the source (WP-997).
    pub namespaces: BTreeSet<Digest>,
}

/// The declarations of the source that are `wanted`, each with its kind and what the
/// move makes of it. The keys are those by which verify compares two images,
/// with the rule the other way round. None if the walk fails, as in [`rows`].
pub fn ruled(
    unit: &Unit<'_>,
    subject: &dyn Fn(&[u8]) -> Vec<u8>,
    wanted: &Wanted,
    of: &Move<'_>,
) -> Vec<((Place, Place), KeyKind, Ruled)> {
    let walk = || with_input(unit, subject, |input| of_source(unit, input, wanted, of));
    catch_unwind(AssertUnwindSafe(walk)).ok().and_then(Result::ok).unwrap_or_default()
}

fn of_source(
    unit: &Unit<'_>,
    input: &Input<'_>,
    wanted: &Wanted,
    of: &Move<'_>,
) -> Vec<((Place, Place), KeyKind, Ruled)> {
    let ast = unit.ast();
    let files = ReadOnlyFiles::new(of.files, input.sm, input.subject_path);
    let mut own = Keys::new(input);
    let local = local_stays(unit, input, of, &mut own);
    let read_only = ReadOnly::files(&files);
    let mut moved = Keys::with_rules(input, of.rules, read_only, of.stays, &local, &[]);
    let mut out = Vec::new();
    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        if node.name().is_empty() || !node.loc().is_valid() || scope_of_name(ast, d).is_none() {
            continue;
        }
        let Some(at) = places(unit, d) else { continue };
        let space = node.kind() == DeclKind::Namespace && !wanted.namespaces.is_empty();
        if !space && !wanted.places.contains(&at) {
            continue;
        }
        let Ok(unit) = own.unit_id(d) else { continue };
        // Of a namespace that stays in part, what moves has the other key.
        let of_space = space.then(|| moved.mapped_namespace(d)).flatten();
        if let Some(key) = of_space.filter(|key| wanted.namespaces.contains(key)) {
            out.push((at, KeyKind::Namespace, Ruled { unit, key }));
        } else if let Ok(key) = moved.key(d)
            && wanted.places.contains(&at)
        {
            out.push((at, key.kind, Ruled { unit, key: key.id() }));
        }
    }
    out
}

/// The files of what stays and is of one reader alone. A key says nothing of its
/// file, so one that stays in any file stays in all of them: the key that the
/// rule then gives is not that of the image, and nothing collides.
fn local_stays(
    unit: &Unit<'_>,
    input: &Input<'_>,
    of: &Move<'_>,
    own: &mut Keys<'_>,
) -> Vec<ExistingLocal> {
    let (ast, sm) = (unit.ast(), unit.sm());
    let mut out = BTreeSet::new();
    let mut owned = HashMap::new();
    for d in ast.decls.ids().filter(|_| !of.stays.is_empty()) {
        let node = ast.decls.get(d);
        if node.name().is_empty() || !node.loc().is_valid() || scope(ast, d).is_none() {
            continue;
        }
        let Some((id, _)) = sm.offset_of(sm.expansion_loc(node.loc())) else { continue };
        let file = owned.entry(id).or_insert_with(|| {
            let path = (input.subject_path)(id);
            of.files.is_none_or(|files| files.is_owned(&path)).then_some(path)
        });
        let Some(file) = file else { continue };
        let Ok(key) = own.key(d) else { continue };
        let id = key.id();
        if of.stays.binary_search(&id).is_ok() && !own.is_program_wide(d, key.kind) {
            out.insert(ExistingLocal { key: id, file: file.clone() });
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests;
