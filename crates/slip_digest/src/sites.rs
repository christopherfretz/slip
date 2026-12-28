//! # Where a row happened (WP-799)
//!
//! A row that differs between two images says what a template could find. What
//! the program does with it shows in the code that uses it: the function in
//! which the lookup, the deduction or the match happened. This module says, for
//! each wanted key, which functions and classes these are, and whether the front
//! end says that this translation unit emits the function (`spec/model.md`
//! §8.15).
//!
//! A substitution's places are Kiln's (§18.14.12). A place that is another key
//! is followed to that key's places. Another row happened in its own entity.
//! Nothing here reads C++, and nothing here accepts a row: a place that is not
//! known gives a named reason, and the row is held.
//!
//! [`crate::attempts`] reads the same places for another question: whether they
//! prove that a selection is unchanged.

use std::collections::{HashMap, HashSet, VecDeque};

use slip_kiln::kiln::abi::emission::{Emission, EmissionOpts, EmissionQuery, NoSymbol};
use slip_kiln::kiln::abi::mangle::enclosing_function;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::odr_uses::OdrUseState;
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::written_refs::{PlaceIncomplete, SelectionPlace, SubstKeyId, SubstKind};
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::kiln::source::{Loc, SourceManager};
use slip_model::Digest;
use slip_model::differing::{HolderKind, RowHolder, RowSites};

use crate::units::Written;
use crate::walk::Walk;

/// Why: the row is of no entity and of no key of the front end.
pub(crate) const NO_ENTITY: &str = "row/no-entity";
/// Why: no place is recorded for a key.
pub(crate) const NO_PLACE: &str = "place/none";
/// Why: the front end's mark for a key whose places are not all there; the
/// mark follows in the text.
pub(crate) const INCOMPLETE: &str = "place/incomplete";
/// Why: a place stands in no declaration.
pub(crate) const NO_HOLDER: &str = "place/no-holder";
/// Why: a place's function or class has no unit the walk wrote.
pub(crate) const NO_UNIT: &str = "place/no-holder-unit";
/// Why: a place stands in a class that no template makes.
pub(crate) const CLASS: &str = "place/class";
/// Why: a place stands in the initialiser of a variable outside of functions.
pub(crate) const VARIABLE: &str = "place/variable";
/// Why: a place stands at namespace scope, or in another declaration that is
/// no function, class or variable.
pub(crate) const NAMESPACE: &str = "place/namespace";
/// Why: whether the unit emits the function depends on something the front end
/// does not know.
pub(crate) const EMISSION: &str = "emission/unknown";

/// The versions at which the front end's emission rules differ: 19 stands for
/// each below 22. A function that they class apart is not classed.
const LEVELS: [u32; 2] = [19, 22];

/// Whether a row on whose chain of places key `id` stands can have happened at
/// places that the front end does not record. THE ONE condition for it, with
/// its cases (front end: WP-6645):
///
/// - a match of a partial specialization, whatever its mark: once the
///   specialization is instantiated, a later use of it needs no match and
///   leaves no place;
/// - the check of the constraints of a partial specialization, for the same
///   reason: it is a part of that match;
/// - the mark `UnrecordedSelection`: every place recorded is a row that names
///   no selected function.
fn further_places(ast: &Ast, id: SubstKeyId) -> bool {
    let refs = &ast.written_refs;
    let key = refs.subst_key(id);
    key.kind == SubstKind::PartialMatch
        || (key.kind == SubstKind::Satisfaction && ast.partial_spec_info(key.template).is_some())
        || refs.subst_place_incomplete(id) == Some(PlaceIncomplete::UnrecordedSelection)
}

/// The sites of each key of `keys` (sorted, no duplicates) that has a unit in
/// `written`, sorted by key. The units of one key are taken together.
pub(crate) fn sites(w: &Walk<'_>, written: &[Written], keys: &[Digest]) -> Vec<(Digest, RowSites)> {
    if keys.is_empty() {
        return Vec::new();
    }
    let mut units: HashMap<DeclId, Vec<Digest>> = HashMap::new();
    for u in written {
        if let Some(e) = u.entity
            && u.part.as_deref().is_none_or(|p| p.substitution.is_none())
        {
            units.entry(e).or_default().push(u.key);
        }
    }
    let reader = Reader { w, units };
    let mut out: Vec<(Digest, RowSites)> = Vec::new();
    let mut wanted: Vec<&Written> =
        written.iter().filter(|u| keys.binary_search(&u.key).is_ok()).collect();
    wanted.sort_by_key(|u| u.key);
    for of_key in wanted.chunk_by(|a, b| a.key == b.key) {
        out.push((of_key[0].key, reader.row(of_key)));
    }
    out
}

struct Reader<'r, 'a> {
    w: &'r Walk<'a>,
    /// The units of each entity, substitution units left out.
    units: HashMap<DeclId, Vec<Digest>>,
}

impl Reader<'_, '_> {
    fn row(&self, units: &[&Written]) -> RowSites {
        let mut further = false;
        let mut places = Vec::new();
        let mut unknown = String::new();
        for u in units {
            let read = match u.part.as_deref().and_then(|p| p.substitution.as_ref()) {
                None => u.entity.map(|e| places.push((e, self.w.ast.decls.get(e).loc()))),
                Some(s) => match s.key {
                    None => None,
                    Some(id) => match self.places(id, &mut further, &mut places) {
                        Ok(()) => Some(()),
                        Err(why) => {
                            unknown = why;
                            Some(())
                        }
                    },
                },
            };
            if read.is_none() {
                NO_ENTITY.clone_into(&mut unknown);
            }
        }
        let mut holders: Vec<RowHolder> = Vec::new();
        for (d, loc) in places {
            if !unknown.is_empty() {
                break;
            }
            match self.holder(d, loc) {
                Ok(h) => holders.push(h),
                Err(why) => why.clone_into(&mut unknown),
            }
        }
        if holders.is_empty() && unknown.is_empty() {
            NO_PLACE.clone_into(&mut unknown);
        }
        if !unknown.is_empty() {
            return RowSites { further, unknown, holders: Vec::new() };
        }
        holders.sort_unstable();
        // The first place in each holder.
        holders.dedup_by(|b, a| a.kind == b.kind && a.units == b.units);
        RowSites { further, unknown, holders }
    }

    /// Adds the declarations that hold the places of key `id`, a place that is
    /// another key followed, and whether there can be further ones.
    fn places(
        &self,
        id: SubstKeyId,
        further: &mut bool,
        out: &mut Vec<(DeclId, Loc)>,
    ) -> Result<(), String> {
        let refs = &self.w.ast.written_refs;
        let mut seen: HashSet<SubstKeyId> = HashSet::from([id]);
        let mut todo = VecDeque::from([id]);
        while let Some(id) = todo.pop_front() {
            if further_places(self.w.ast, id) {
                *further = true;
            } else if let Some(why) = refs.subst_place_incomplete(id) {
                return Err(format!("{INCOMPLETE} ({why:?})"));
            }
            let places = refs.subst_attempt_places(id);
            if places.is_empty() {
                return Err(NO_PLACE.to_owned());
            }
            for &p in places {
                let (d, loc) = match p {
                    SelectionPlace::Subst(outer) => {
                        if seen.insert(outer) {
                            todo.push_back(outer);
                        }
                        continue;
                    }
                    SelectionPlace::Written(r) => {
                        let r = refs.get(r);
                        (r.enclosing, r.range.lo)
                    }
                    SelectionPlace::Spec(s) => {
                        let s = refs.spec(s);
                        (Some(s.spec), refs.get(s.entry).range.lo)
                    }
                    SelectionPlace::SpecEntry { spec, entry } => {
                        (Some(spec), refs.get(entry).range.lo)
                    }
                    SelectionPlace::TokenLess(t) => {
                        let t = refs.token_less(t);
                        (t.spec.or(t.holder), t.loc)
                    }
                };
                out.push((d.ok_or(NO_HOLDER)?, loc));
            }
        }
        Ok(())
    }

    /// What declaration `d` is as the holder of a place at `loc`.
    fn holder(&self, d: DeclId, loc: Loc) -> Result<RowHolder, &'static str> {
        let ast = self.w.ast;
        // A template is no function; what it declares is.
        let d = ast.template_info(d).and_then(|t| t.pattern).unwrap_or(d);
        let kind = ast.decls.get(d).kind();
        let function = if kind.is_function() { Some(d) } else { enclosing_function(ast, d) };
        let (kind, units) = if let Some(f) = function {
            (compiled(ast, self.w.sm, f, loc)?, self.function_units(f))
        } else if ast.decls.record(d).is_some() {
            // The members of an instantiation, not its pattern, are what a
            // use of the class reads.
            if ast.spec_info(d).is_none() && ast.member_spec_info(d).is_none() {
                return Err(CLASS);
            }
            (HolderKind::Class, self.units_of(d))
        } else {
            return Err(if kind == DeclKind::Var { VARIABLE } else { NAMESPACE });
        };
        let mut units = units.ok_or(NO_UNIT)?.clone();
        units.sort_unstable();
        units.dedup();
        let at = self.w.sm.line_col(self.w.sm.expansion_loc(loc));
        let (file, line) = at
            .map_or_else(|| (Vec::new(), 0), |at| ((self.w.subject_path)(at.file), at.line.into()));
        Ok(RowHolder { kind, units, file, line })
    }

    /// The units of function `f`; a local function (a lambda's, a local
    /// class's) without any is written by the function around it.
    fn function_units(&self, f: DeclId) -> Option<&Vec<Digest>> {
        let mut f = Some(f);
        while let Some(d) = f {
            if let Some(units) = self.units_of(d) {
                return Some(units);
            }
            f = enclosing_function(self.w.ast, d);
        }
        None
    }

    /// The units of `d`'s entity. A template's pattern has its units under the
    /// template.
    fn units_of(&self, d: DeclId) -> Option<&Vec<Digest>> {
        let ast = self.w.ast;
        let decls = |d: DeclId| std::iter::once(d).chain(ast.redecls_of(d));
        decls(d)
            .chain(ast.described_template(d).into_iter().flat_map(decls))
            .find_map(|d| self.units.get(&d))
    }
}

/// Whether the observer's own command compiles the code at `loc`, a place in
/// function `f`. `Compiled` needs both: the front end says that the unit emits
/// `f` whether or not something uses it, and the place is in `f`'s own body.
/// What is outside of it, such as a default argument, is part of the code that
/// needs it, so it is `NotRecorded` whatever becomes of `f`.
///
/// A function that is emitted only where it is used, and a template, is
/// `NotRecorded`: that something names it does not say that the unit emits it,
/// for the user can be a function that is not emitted itself, or a constant
/// expression. The front end has no record of the functions that a unit emits,
/// and nothing here follows the uses in its place. Only one that nothing uses
/// is known not to be compiled.
fn compiled(
    ast: &Ast,
    sm: &SourceManager,
    f: DeclId,
    loc: Loc,
) -> Result<HolderKind, &'static str> {
    if !in_body(ast, sm, f, loc) {
        return Ok(HolderKind::NotRecorded);
    }
    let at = |clang_compat| match ast
        .fn_emission(f, EmissionOpts { clang_compat, ..EmissionOpts::default() })
    {
        Emission::Always(_) => Ok(HolderKind::Compiled),
        Emission::OnUse(_) | Emission::NoSymbol(NoSymbol::Dependent) => {
            let unused = ast.odr_use(f).is_some_and(|u| u.state == OdrUseState::NotUsed);
            Ok(if unused { HolderKind::NotCompiled } else { HolderKind::NotRecorded })
        }
        Emission::Elsewhere(_) | Emission::NoSymbol(_) => Ok(HolderKind::NotCompiled),
        Emission::Unknown(_) => Err(EMISSION),
    };
    let [low, high] = LEVELS.map(at);
    if low == high { low } else { Err(EMISSION) }
}

/// Whether `loc` is between the braces of a body of `f`. A default argument,
/// the declarator and what a macro writes together with a brace are not.
fn in_body(ast: &Ast, sm: &SourceManager, f: DeclId, loc: Loc) -> bool {
    let at = sm.expansion_loc(loc);
    std::iter::once(f).chain(ast.redecls_of(f)).any(|d| {
        let body = ast.decls.function(d).and_then(|f| f.body);
        let Some(body) = body.filter(|&b| ast.stmts.get(b).kind() == StmtKind::CompoundStmt) else {
            return false;
        };
        let open = sm.expansion_loc(ast.stmts.get(body).loc());
        let close = sm.expansion_loc(ast.stmts.rbrace(body));
        let before = |a, b| sm.same_entry_distance(a, b).is_some_and(|n| n > 0);
        before(open, at) && before(at, close)
    })
}
