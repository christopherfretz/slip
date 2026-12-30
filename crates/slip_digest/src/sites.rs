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
//! A row that differs only in what its unresolved lookups could find (WP-875)
//! is of a pattern: it happened in the specializations for which the front end
//! recorded a selection at one of these lookups. One without any is a place of its
//! own, in code that this reader does not compile.
//! Nothing here reads C++, and nothing here accepts a row: a place that is not
//! known gives a named reason, and the row is held.
//!
//! [`crate::attempts`] reads the same places for another question: whether they
//! prove that a selection is unchanged.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use slip_kiln::kiln::abi::emission::{Emission, EmissionOpts, EmissionQuery, NoSymbol};
use slip_kiln::kiln::abi::mangle::enclosing_function;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::odr_uses::OdrUseState;
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::written_refs::{
    PatternNode, PlaceIncomplete, REF_DEPENDENT, SelectionPlace, SubstKeyId, SubstKind,
    TokenLessCause, WrittenRefId,
};
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId, StmtId};
use slip_kiln::kiln::source::{Loc, SourceManager};
use slip_kiln::whole_sets::WholeSets as _;
use slip_model::Digest;
use slip_model::differing::{HolderKind, RowHolder, RowSites};
use slip_model::hash::tagged_digest;
use slip_model::wire::Encoder;

use crate::gpat::{CalleeForm, callee_form, range_for_slot};
use crate::relax::RelaxTables;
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

/// Why: the front end did not record what the specializations of this image
/// selected, or not of all of it.
pub(crate) const NOT_RECORDED: &str = "selection/not-recorded";
/// Why: at a lookup of the row, a specialization's selection was missed.
pub(crate) const MISSED: &str = "selection/missed";
/// Why: the selections of a range-for in the row are not all recorded.
pub(crate) const RANGE_FOR: &str = "selection/range-for";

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

/// The sites of each key of `keys` and of `sets_only` that has a unit in
/// `written`, sorted by key. The units of one key are taken together. The rows
/// of `sets_only` differ only in what their unresolved lookups could find. Both
/// lists are sorted, without duplicates, and have no key in common.
pub(crate) fn sites(
    w: &Walk<'_>,
    written: &[Written],
    keys: &[Digest],
    sets_only: &[Digest],
) -> Vec<(Digest, RowSites)> {
    if keys.is_empty() && sets_only.is_empty() {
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
    let mut patterns: Vec<(Digest, Option<DeclId>)> = written
        .iter()
        .filter(|u| sets_only.binary_search(&u.key).is_ok())
        .map(|u| (u.key, u.entity))
        .collect();
    patterns.sort_unstable();
    patterns.dedup();
    out.extend(reader.patterns(&patterns));
    out.sort_by_key(|&(key, _)| key);
    out
}

/// A lookup that a relaxed comparison takes for a set site (`digest.md` §8.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Lookup {
    /// By its first entry.
    Entry(WrittenRefId),
    /// The operators of a dependent range-for, for which no name is written (WP-876).
    RangeFor(StmtId),
}

/// A selection that the front end recorded.
#[derive(Clone, Copy, Debug)]
struct Selected {
    spec: DeclId,
    loc: Loc,
    /// [`Reader::in_a_nested_function`].
    nested: bool,
    lookup: Option<Lookup>,
}

/// The lookups of a pattern, and the selections that the front end recorded and
/// missed in it.
#[derive(Clone, Debug, Default)]
struct Selections {
    /// Each lookup whose set can make the row differ, and where it is written.
    lookups: BTreeMap<Lookup, Loc>,
    /// In recording order.
    places: Vec<Selected>,
    /// Why they are not all.
    missed: Option<&'static str>,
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
        RowSites { further, unknown, holders: first_places(holders) }
    }

    /// The sites of the patterns `rows`: each a key with its entity, strictly
    /// ascending.
    fn patterns(&self, rows: &[(Digest, Option<DeclId>)]) -> Vec<(Digest, RowSites)> {
        let refs = &self.w.ast.written_refs;
        let recorded = RelaxTables::from_written_refs(refs, None).has_set_tables();
        let entities: HashSet<DeclId> =
            rows.iter().filter_map(|&(_, e)| e).map(|e| self.pattern(e)).collect();
        let found = if recorded && !entities.is_empty() {
            self.selections(entities)
        } else {
            HashMap::new()
        };
        let site = |&(key, entity): &(Digest, Option<DeclId>)| {
            let sites = match entity {
                None => Err(NO_ENTITY),
                Some(_) if !recorded => Err(NOT_RECORDED),
                Some(e) => self.specializations(key, e, &found[&self.pattern(e)]),
            };
            let holders =
                sites.map_err(|why| RowSites { unknown: why.to_owned(), ..RowSites::default() });
            (key, holders.map_or_else(|e| e, |holders| RowSites { holders, ..RowSites::default() }))
        };
        let mut out: Vec<_> = rows.iter().map(site).collect();
        // Two entities with one key: the row's own is not known.
        for i in 1..out.len() {
            if out[i - 1].0 == out[i].0 {
                let unknown = RowSites { unknown: NO_ENTITY.to_owned(), ..RowSites::default() };
                (out[i - 1].1, out[i].1) = (unknown.clone(), unknown);
            }
        }
        out.dedup_by_key(|&mut (key, _)| key);
        out
    }

    /// The holders of pattern `e`, whose unit has `key`: the specializations with
    /// a selection, and each lookup that has none in any of them. Nothing here says
    /// which lookup's set differs, so each counts. Such a lookup is a place that
    /// this reader does not compile. The identity of a lookup stands beside the
    /// units of each specialization that is, or can be, compiled and selects at it,
    /// so that a reader without one finds it (`slip_verify`,
    /// `run/migration/differing.rs`).
    fn specializations(
        &self,
        key: Digest,
        e: DeclId,
        found: &Selections,
    ) -> Result<Vec<RowHolder>, &'static str> {
        if let Some(why) = found.missed {
            return Err(why);
        }
        let mut left = found.lookups.clone();
        // With the lookups at which each selects. The first place of equal ones stays.
        let mut holders: BTreeMap<(HolderKind, Vec<Digest>), Holder> = BTreeMap::new();
        for at in &found.places {
            let mut holder = self.holder(at.spec, at.loc)?;
            if holder.kind == HolderKind::Compiled && at.nested {
                holder.kind = HolderKind::NotRecorded;
            }
            let place = (holder.file, holder.line);
            let same = holders
                .entry((holder.kind, holder.units))
                .or_insert_with(|| Holder { place: place.clone(), lookups: BTreeSet::new() });
            same.place = place.min(std::mem::take(&mut same.place));
            if let Some(lookup) = at.lookup {
                same.lookups.insert(lookup);
                left.remove(&lookup);
            }
        }
        let identity = |lookup| lookup_identity(&key, &found.lookups, lookup);
        let mut out = Vec::new();
        for ((kind, mut units), Holder { place: (file, line), lookups }) in holders {
            if matches!(kind, HolderKind::Compiled | HolderKind::NotRecorded) {
                units.extend(lookups.into_iter().map(identity));
                units.sort_unstable();
            }
            out.push(RowHolder { kind, units, file, line });
        }
        let mut nobody = |units, loc| {
            let (file, line) = self.file_line(loc);
            out.push(RowHolder { kind: HolderKind::NotCompiled, units: vec![units], file, line });
        };
        for (lookup, loc) in left {
            nobody(identity(lookup), loc);
        }
        if found.lookups.is_empty() {
            // The lookup that differs is not one of `e`.
            nobody(key, self.w.ast.decls.get(e).loc());
        }
        out.sort_unstable();
        Ok(out)
    }

    /// Whether a lookup written in `holders` is in a function inside of the one that
    /// `spec` is or lies in, such as a lambda's: the front end gives the selections in
    /// it to the specialization around it. That one can be compiled without it.
    fn in_a_nested_function(&self, spec: DeclId, holders: &[DeclId]) -> bool {
        let ast = self.w.ast;
        let depth = |d: DeclId| {
            let around = std::iter::successors(Some(d), |&d| enclosing_function(ast, d));
            around.filter(|&d| ast.decls.get(d).kind().is_function()).count()
        };
        let written = holders.iter().map(|&d| depth(d)).max();
        written.unwrap_or(0) > depth(spec)
    }

    /// The entries at which the front end keeps an unresolved lookup with the set
    /// that argument-dependent lookup can add to, each with the first entry of its
    /// lookup: a fold has two for one operator. And those of the callees with a
    /// path, whose set is closed: the bare callee of the other image has the open
    /// one (WP-973). No other set is compared relaxed
    /// ([`crate::gpat::join_set_entries`]).
    fn sets(&self) -> BTreeMap<WrittenRefId, WrittenRefId> {
        let ast = self.w.ast;
        let refs = &ast.written_refs;
        let paths: HashSet<ExprId> = (1..=ast.exprs.len())
            .filter_map(|i| ExprId::try_new(u32::try_from(i).ok()?))
            .filter(|&e| ast.exprs.get(e).kind() == ExprKind::CallExpr)
            .filter_map(|call| ExprId::try_new(ast.exprs.get(call).a()))
            .filter(|&e| callee_form(ast, e) == Some(CalleeForm::Path))
            .collect();
        let mut out: BTreeMap<WrittenRefId, WrittenRefId> = BTreeMap::new();
        for (node, id) in refs.pattern_nodes() {
            let first = match node {
                PatternNode::Expr(_) => id,
                PatternNode::Oper(e, _) => {
                    refs.pattern_entry(PatternNode::Oper(e, 0)).unwrap_or(id)
                }
                _ => continue,
            };
            let path = matches!(node, PatternNode::Expr(e) if paths.contains(&e));
            let entry = refs.get(id);
            if entry.flags & REF_DEPENDENT != 0
                && entry.entity.is_none()
                && matches!(refs.whole_definition_set(id), Some(Ok(set)) if set.adl() != path)
            {
                out.entry(id).and_modify(|f| *f = first.min(*f)).or_insert(first);
            }
        }
        out
    }

    /// The selections at the lookups written in each of `entities`, or in a
    /// declaration inside of it. A miss that the front end gives to the whole
    /// translation unit can be of any of them.
    fn selections(&self, entities: HashSet<DeclId>) -> HashMap<DeclId, Selections> {
        let ast = self.w.ast;
        let refs = &ast.written_refs;
        let mut out: HashMap<DeclId, Selections> =
            entities.iter().map(|&e| (e, Selections::default())).collect();
        let mut around = Around { ast, entities, known: HashMap::new() };
        let sets = self.sets();
        for (&id, &first) in &sets {
            for e in around.entry(self, id) {
                let found = out.get_mut(&e).expect("one of the entities");
                found.lookups.insert(Lookup::Entry(first), refs.get(first).range.lo);
            }
        }
        for (_, s) in refs.specs() {
            for e in around.entry(self, s.entry) {
                out.get_mut(&e).expect("one of the entities").places.push(Selected {
                    spec: s.spec,
                    loc: refs.get(s.entry).range.lo,
                    nested: self.in_a_nested_function(s.spec, refs.holders(s.entry)),
                    lookup: sets.get(&s.entry).map(|&first| Lookup::Entry(first)),
                });
            }
        }
        // A dependent range-for writes no name for what its instantiations select
        // (WP-876). A row without a specialization is the pattern's own.
        let mut complete: HashMap<StmtId, bool> = HashMap::new();
        for (_, row) in refs.token_less_entries() {
            let TokenLessCause::Stmt(st) = row.cause else { continue };
            if range_for_slot(row.role).is_none()
                || ast.dependent_stmt_oper_candidates(st).is_none()
            {
                continue;
            }
            let Some(holder) = row.holder else { continue };
            for e in around.declaration(self, holder) {
                let found = out.get_mut(&e).expect("one of the entities");
                if !*complete.entry(st).or_insert_with(|| refs.stmt_oper_routes_complete(st)) {
                    found.missed = Some(RANGE_FOR);
                }
                let lookup = Lookup::RangeFor(st);
                found.lookups.entry(lookup).or_insert(row.loc);
                found.places.extend(row.spec.map(|spec| Selected {
                    spec,
                    loc: row.loc,
                    nested: self.in_a_nested_function(spec, &[holder]),
                    lookup: Some(lookup),
                }));
            }
        }
        if refs.spec_misses().is_empty() {
            return out;
        }
        let mut at: HashMap<Loc, Vec<WrittenRefId>> = HashMap::new();
        for miss in refs.spec_misses() {
            at.entry(miss.at).or_default();
        }
        for (id, entry) in refs.iter() {
            if let Some(ids) = at.get_mut(&entry.range.lo) {
                ids.push(id);
            }
        }
        for miss in refs.spec_misses() {
            if miss.spec == ast.tu {
                for found in out.values_mut() {
                    found.missed = Some(MISSED);
                }
                break;
            }
            let written = ast.spec_info(miss.spec).map_or(miss.spec, |(_, info)| info.template);
            let mut of = around.declaration(self, miss.spec);
            of.extend(around.declaration(self, written));
            of.extend(at[&miss.at].iter().flat_map(|&id| around.entry(self, id)));
            for e in of {
                out.get_mut(&e).expect("one of the entities").missed = Some(MISSED);
            }
        }
        out
    }

    /// One declaration for a template, its pattern and their redeclarations.
    fn pattern(&self, d: DeclId) -> DeclId {
        let ast = self.w.ast;
        ast.first(ast.described_template(d).unwrap_or(d))
    }

    fn file_line(&self, loc: Loc) -> (Vec<u8>, u64) {
        let at = self.w.sm.line_col(self.w.sm.expansion_loc(loc));
        at.map_or_else(|| (Vec::new(), 0), |at| ((self.w.subject_path)(at.file), at.line.into()))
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
        let (file, line) = self.file_line(loc);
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

/// The specializations of one kind with the same units.
struct Holder {
    /// The first one: a file and a line.
    place: (Vec<u8>, u64),
    lookups: BTreeSet<Lookup>,
}

/// Tells one of the `lookups` of the pattern with `key` from the others, in every
/// reader of the same text: its position among them, a range-for after the entries.
fn lookup_identity(key: &Digest, lookups: &BTreeMap<Lookup, Loc>, lookup: Lookup) -> Digest {
    let mut e = Encoder::new();
    e.digest(key).uv(lookups.len() as u64).uv(lookups.range(..lookup).count() as u64);
    tagged_digest("slip.sites.lookup", e.as_bytes())
}

/// `holders` ascending, each with the first place in it.
fn first_places(mut holders: Vec<RowHolder>) -> Vec<RowHolder> {
    holders.sort_unstable();
    holders.dedup_by(|b, a| a.kind == b.kind && a.units == b.units);
    holders
}

/// Which of some entities a declaration is or lies inside of.
struct Around<'a> {
    ast: &'a Ast,
    /// Each as [`Reader::pattern`] gives it.
    entities: HashSet<DeclId>,
    known: HashMap<DeclId, Vec<DeclId>>,
}

impl Around<'_> {
    /// The entities around `d`, by the contexts it is a member of and by those
    /// it is written in, which differ for a friend. A closure is also in the
    /// declaration that writes it: one in a default argument has the function in no
    /// context.
    fn declaration(&mut self, reader: &Reader<'_, '_>, d: DeclId) -> Vec<DeclId> {
        if let Some(found) = self.known.get(&d) {
            return found.clone();
        }
        let mut found = Vec::new();
        let mut seen = HashSet::from([d]);
        let mut todo = vec![d];
        while let Some(d) = todo.pop() {
            let entity = reader.pattern(d);
            if self.entities.contains(&entity) && !found.contains(&entity) {
                found.push(entity);
            }
            let decls = &self.ast.decls;
            let up = [decls.get(d).ctx(), decls.lexical_ctx(d), self.ast.closure_owner(d)];
            todo.extend(up.into_iter().flatten().filter(|&c| seen.insert(c)));
        }
        self.known.insert(d, found.clone());
        found
    }

    /// The entities in which entry `id` is written.
    fn entry(&mut self, reader: &Reader<'_, '_>, id: WrittenRefId) -> Vec<DeclId> {
        let mut found = Vec::new();
        for &d in self.ast.written_refs.holders(id) {
            for e in self.declaration(reader, d) {
                if !found.contains(&e) {
                    found.push(e);
                }
            }
        }
        found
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
            let unused = ast.odr_use(f).map(|u| u.state) == Some(OdrUseState::NotUsed);
            Ok(if unused { HolderKind::NotCompiled } else { HolderKind::NotRecorded })
        }
        Emission::Elsewhere(_) | Emission::NoSymbol(_) => Ok(HolderKind::NotCompiled),
        Emission::Unknown(_) => Err(EMISSION),
    };
    let [low, high] = LEVELS.map(at);
    if low == high { low } else { Err(EMISSION) }
}

/// Whether `loc` is between the braces of the body of `f`. A default argument,
/// the declarator and what a macro writes together with a brace are not.
fn in_body(ast: &Ast, sm: &SourceManager, f: DeclId, loc: Loc) -> bool {
    let body = ast.decls.function(f).and_then(|f| f.body);
    let Some(body) = body.filter(|&b| ast.stmts.get(b).kind() == StmtKind::CompoundStmt) else {
        return false;
    };
    let at = sm.expansion_loc(loc);
    let open = sm.expansion_loc(ast.stmts.get(body).loc());
    let close = sm.expansion_loc(ast.stmts.rbrace(body));
    let before = |a, b| sm.same_entry_distance(a, b).is_some_and(|n| n > 0);
    before(open, at) && before(at, close)
}
