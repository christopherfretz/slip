//! # What a failed attempt's selection places prove (WP-345)
//!
//! A failed substitution attempt (`subst.rs`, unit flag bit 3) is a
//! candidate Kiln tried and dropped. When an image has it and the other
//! has not, or has it with another digest, the comparison accepts the
//! difference only if the selection it fed is unchanged
//! (`spec/verify.md` §4 step 3). Kiln links each `Deduction` or
//! `PartialMatch` key to the places that tried it (Kiln §18.14.12,
//! WP-4790): the head row of the construct that performed the selection
//! (a call, an operator, a converting constructor, a conversion, a
//! range-for's implicit call). This module says, for each attempt unit
//! the walk wrote, which units hold
//! those constructs: every unit of each holder entity (its own unit, its
//! operand unit, its resolved and `default_argument` units), or, for a
//! local declaration with no unit of its own (a variable, a parameter, a
//! closure, a member of a local class), of the unit whose streams write it
//! in place ([`local_holder`]). Those units
//! write what each construct selected, so when they are equal in both
//! images, or accepted as a relaxed pair (§4 step 2r), the selection is.
//!
//! Nothing here reads C++: the places, their holders and what each row
//! selected are Kiln's. A key whose places prove nothing gives a named
//! reason, and the comparison keeps the difference:
//!
//! - Kiln flags the key `PLACE_INCOMPLETE` (any reason: an `unswept:*`
//!   site, a key no place records the selection of, an exemption): its
//!   links are not evidence;
//! - the key has no place;
//! - a place is a specialisation's own entry (no construct of its own);
//! - a place's row records no selection: a type row, a template or
//!   name-specifier row, an on-demand token-less row, a row that names
//!   nothing or names what is not a function. Such a row's entity is an
//!   equal tag in G-pat's `sel` and at operand site 9 whatever was
//!   selected, so its equality is no proof. A row that names nothing
//!   because overload resolution chose a built-in operator is Kiln's
//!   positive record of that selection and proves as a function's row
//!   does (WP-298): a well-formed built-in operator entry (`REF_BUILTIN`,
//!   Kiln §18.13.1) or a specialisation's `SPEC_BUILTIN` row of an
//!   operator (§18.13.6). The holder writes a built-in operator and a
//!   selected function differently (another expression, no callee), so
//!   its equality is the selection's;
//! - a place's holder has no unit the walk wrote, and is not a local
//!   declaration that such a unit writes in place.
//!
//! An attempt made inside another substitution (an alias's bindings, a
//! partial specialisation's match, a nested deduction) is linked to the
//! key of that substitution (`SelectionPlace::Subst`, Kiln's
//! `subst:<outer key>`; WP-391). Such a place gives the outer key's unit
//! (`AttemptFeed::outers`), and the comparison proves the attempt when
//! that unit is the same in both images, or is itself proven: a failed
//! attempt, or a substitution lost on one side (an alias that succeeded
//! inside a lost deduction), whose own places prove, up the chain Kiln
//! records. So each outer key's unit gets a feed too, whatever its
//! outcome. Nothing here works out which attempt made which: the link is
//! Kiln's. It proves nothing when:
//!
//! - the outer key has no unit the walk wrote (a broken chain);
//! - the key is a `BaseClause` key: Kiln's `BaseClause` place links are
//!   placement-only (Kiln §18.14.11 Rule B; no accounting reliance), so a
//!   `SelectionPlace::Subst(..)` place on a `BaseClause` key never proves
//!   (`place/incomplete` when no other place exists, `place/not-selection`
//!   when a non-substitution place exists);
//! - the key is not a `Deduction` or `PartialMatch` and a place is not a
//!   substitution: such a place names where the key was substituted, not
//!   a selection (Kiln §18.14.12, WP-4981).

use std::collections::{HashMap, HashSet};

use slip_kiln::kiln::ast::written_refs::{
    PlaceIncomplete, RefRole, SelectionPlace, SpecRef, SubstKeyId, SubstKind, SubstOutcome, TokenLessRole,
    WrittenRef, WrittenRefs,
};
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::written::{is_builtin_operator_entry, is_builtin_operator_spec_row};
use slip_model::Digest;
use slip_model::relaxed::{AttemptFeed, SubstitutionSites};

use crate::units::Written;
use crate::walk::Walk;

/// How far a chain of local declarations is followed.
const CHAIN_LIMIT: usize = 256;

/// Why a key's places prove nothing: Kiln's flag (`PLACE_INCOMPLETE`).
pub(crate) const INCOMPLETE: &str = "place/incomplete";
/// Why: Kiln's flag is one of the four `unswept:*` site kinds.
pub(crate) const UNSWEPT: &str = "place/unswept";
/// Why: the key has no place.
pub(crate) const NO_PLACE: &str = "place/none";
/// Why: a place is a specialisation's own entry.
pub(crate) const NO_CONSTRUCT: &str = "place/no-construct";
/// Why: a place's row records no selection.
pub(crate) const NO_SELECTION: &str = "place/no-selection";
/// Why: a place's holder has no unit the walk wrote, and is not a local
/// declaration that such a unit writes in place.
pub(crate) const NO_HOLDER: &str = "place/no-holder-unit";
/// Why: a place is a substitution whose key has no unit the walk wrote.
pub(crate) const NO_OUTER: &str = "place/no-outer-unit";
/// Why: the key is not a selection attempt and a place is not a
/// substitution.
pub(crate) const NOT_SELECTION: &str = "place/not-selection";

/// Every word above, in this order: the walk's reasons why a key's places
/// prove nothing (`AttemptFeed::holders`'s `Err`). `slip_verify` names
/// the same words first in its closed list of reasons
/// (`compare::UNPROVEN_REASONS`, `spec/verify.md` §4 step 3 "Why an
/// attempt is unproven"); a test here keeps the two equal.
pub const PLACE_REASONS: [&str; 8] =
    [INCOMPLETE, UNSWEPT, NO_PLACE, NO_CONSTRUCT, NO_SELECTION, NO_HOLDER, NO_OUTER, NOT_SELECTION];

/// One place, as [`place`] reads it: the holder whose units write the
/// construct, or why it proves nothing.
type Place = Result<DeclId, &'static str>;

/// Whether a written row of role `role` that selected `entity` is the head
/// row of a construct that records its selected function: a call's or a
/// member access's name, or an operator, naming a function.
pub(crate) fn written_row_proves(ast: &Ast, role: RefRole, entity: Option<DeclId>) -> bool {
    matches!(role, RefRole::Expr | RefRole::Member | RefRole::Operator) && is_function(ast, entity)
}

/// Whether the written row `r` records what its construct selected: a
/// function (`written_row_proves`), or a built-in operator, Kiln's
/// well-formed `REF_BUILTIN` entry (WP-298).
pub(crate) fn written_place_proves(ast: &Ast, r: &WrittenRef) -> bool {
    written_row_proves(ast, r.role, r.entity) || is_builtin_operator_entry(r)
}

/// Whether the specialisation's row `s` of the pattern entry `entry`
/// records what its construct selected in that specialisation: a function,
/// or a built-in operator (`SPEC_BUILTIN` on an operator's row, WP-298).
pub(crate) fn spec_place_proves(ast: &Ast, entry: &WrittenRef, s: &SpecRef) -> bool {
    written_row_proves(ast, entry.role, s.entity) || is_builtin_operator_spec_row(entry, s)
}

/// Whether a token-less row of role `role` that selected `entity` records
/// its selected function: a converting constructor, a conversion
/// function, or one of a range-for's implicit calls (`begin`, `end`,
/// `!=`, `++`, `*`; the walk writes each as the expression or the
/// declaration it is, `stmt.rs`). On-demand rows (an initialisation, a
/// return, a throw, a new-expression's initialiser, a type query) do not,
/// nor do the roles this module has no test of.
pub(crate) fn token_less_row_proves(
    ast: &Ast,
    role: TokenLessRole,
    entity: Option<DeclId>,
) -> bool {
    matches!(
        role,
        TokenLessRole::ConvertingCtor
            | TokenLessRole::ConversionFunction
            | TokenLessRole::RangeBegin
            | TokenLessRole::RangeEnd
            | TokenLessRole::RangeNe
            | TokenLessRole::RangeInc
            | TokenLessRole::RangeDeref
    ) && is_function(ast, entity)
}

fn is_function(ast: &Ast, entity: Option<DeclId>) -> bool {
    entity.is_some_and(|d| ast.decls.get(d).kind().is_function())
}

/// The holder of the `Written` place whose row is `r` (its `enclosing`),
/// or why it proves nothing.
fn written_place(ast: &Ast, r: &WrittenRef) -> Place {
    if !written_place_proves(ast, r) {
        return Err(NO_SELECTION);
    }
    r.enclosing.ok_or(NO_HOLDER)
}

/// The holder of the `Spec` place whose row is `s`, a specialisation's row
/// of the pattern entry `entry` (the specialisation), or why it proves
/// nothing.
fn spec_place(ast: &Ast, entry: &WrittenRef, s: &SpecRef) -> Place {
    if !spec_place_proves(ast, entry, s) {
        return Err(NO_SELECTION);
    }
    Ok(s.spec)
}

/// The holder of `p`, a place in `refs` (the AST's table), or why it
/// proves nothing.
fn place(ast: &Ast, refs: &WrittenRefs, p: SelectionPlace) -> Place {
    match p {
        SelectionPlace::Written(id) => written_place(ast, refs.get(id)),
        SelectionPlace::Spec(id) => {
            let s = refs.spec(id);
            spec_place(ast, refs.get(s.entry), s)
        }
        SelectionPlace::TokenLess(id) => {
            let t = refs.token_less(id);
            if !token_less_row_proves(ast, t.role, t.entity) {
                return Err(NO_SELECTION);
            }
            t.spec.or(t.holder).ok_or(NO_HOLDER)
        }
        // An outer substitution is no construct either: `proof` reads its key.
        SelectionPlace::SpecEntry { .. } | SelectionPlace::Subst(_) => Err(NO_CONSTRUCT),
    }
}

/// The feeds of every failed attempt unit in `written`, and of every
/// substitution unit an attempt was made in, up the chain (WP-391), sorted
/// by `(key, digest)`; see the module documentation.
pub(crate) fn feeds(w: &mut Walk<'_>, written: &[Written]) -> Vec<AttemptFeed> {
    let ast = w.ast;
    let attempts: Vec<(&Written, SubstKeyId)> = written
        .iter()
        .filter_map(|u| {
            let s = u.part.as_deref()?.substitution.as_ref()?;
            (s.attempt).then_some((u, s.key?))
        })
        .collect();
    if attempts.is_empty() {
        return Vec::new();
    }
    // The units of each entity, substitution units left out; the unit of
    // each Kiln key.
    let mut by_entity: HashMap<DeclId, Vec<Digest>> = HashMap::new();
    let mut by_subst: HashMap<SubstKeyId, &Written> = HashMap::new();
    for u in written {
        if let Some(s) = u.part.as_deref().and_then(|p| p.substitution.as_ref()) {
            if let Some(id) = s.key {
                by_subst.insert(id, u);
            }
            continue;
        }
        if let Some(e) = u.entity {
            by_entity.entry(e).or_default().push(u.key);
        }
    }
    // A template's pattern (a function template's function, where a
    // non-dependent call in its body is placed) has its units under the
    // template.
    let written_units = |h: DeclId| -> Option<&Vec<Digest>> {
        let decls = |d: DeclId| std::iter::once(d).chain(ast.redecls_of(d));
        decls(h)
            .chain(ast.described_template(h).into_iter().flat_map(decls))
            .find_map(|d| by_entity.get(&d))
    };
    let mut units_of = |h: DeclId| -> Option<&Vec<Digest>> {
        written_units(h).or_else(|| local_holder(w, h).and_then(written_units))
    };
    let mut out = Vec::with_capacity(attempts.len());
    let mut seen: HashSet<SubstKeyId> = attempts.iter().map(|&(_, id)| id).collect();
    // The attempts, then each outer key's unit not yet given a feed.
    let mut todo: Vec<(&Written, SubstKeyId, bool)> =
        attempts.into_iter().map(|(u, id)| (u, id, true)).collect();
    while let Some((u, id, attempt)) = todo.pop() {
        let (holders, outers) = match proof(ast, id, attempt, &mut units_of, &by_subst) {
            Ok((mut holders, outers)) => {
                holders.sort_unstable();
                holders.dedup();
                let mut keys: Vec<Digest> = Vec::with_capacity(outers.len());
                for o in outers {
                    let ou = by_subst[&o];
                    keys.push(ou.key);
                    if seen.insert(o) {
                        todo.push((ou, o, false));
                    }
                }
                keys.sort_unstable();
                keys.dedup();
                (Ok(holders), keys)
            }
            Err(why) => (Err(why), Vec::new()),
        };
        out.push(AttemptFeed { key: u.key, digest: u.digest, holders, outers });
    }
    out.sort_by_key(|a| (a.key, a.digest));
    out
}

/// Where each substitution unit in `written` was made, sorted by key.
pub(crate) fn sites(w: &mut Walk<'_>, written: &[Written]) -> Vec<SubstitutionSites> {
    let ast = w.ast;
    let substitution = |u: &Written| {
        u.part.as_deref().and_then(|p| p.substitution.as_ref()).map(|s| s.key)
    };
    let units: Vec<(Digest, Option<SubstKeyId>)> =
        written.iter().filter_map(|u| Some((u.key, substitution(u)?))).collect();
    if units.is_empty() {
        return Vec::new();
    }
    let names: HashMap<Digest, String> = crate::names::names(w, written).into_iter().collect();
    let mut by_entity: HashMap<DeclId, Vec<Digest>> = HashMap::new();
    for u in written.iter().filter(|u| substitution(u).is_none()) {
        if let Some(e) = u.entity {
            by_entity.entry(e).or_default().push(u.key);
        }
    }
    let written_units = |h: DeclId| -> Option<&Vec<Digest>> {
        let decls = |d: DeclId| std::iter::once(d).chain(ast.redecls_of(d));
        decls(h)
            .chain(ast.described_template(h).into_iter().flat_map(decls))
            .find_map(|d| by_entity.get(&d))
    };
    let mut units_of = |h: DeclId| -> Option<Vec<String>> {
        let units =
            written_units(h).or_else(|| local_holder(w, h).and_then(written_units))?;
        units.iter().map(|key| names.get(key).cloned()).collect()
    };
    let mut out: Vec<SubstitutionSites> = units
        .into_iter()
        .map(|(key, id)| {
            let (names, done) = (Vec::new(), HashSet::new());
            let units_of = &mut units_of;
            let mut found = Holders { ast, units_of, names, further: false, done };
            let known = id.is_some_and(|id| found.add(id, &mut Vec::new()));
            let Holders { mut names, further, .. } = found;
            names.sort_unstable();
            names.dedup();
            SubstitutionSites { key, holders: known.then_some(names), further }
        })
        .collect();
    out.sort_by(|a, b| (a.key, &a.holders).cmp(&(b.key, &b.holders)));
    out
}

/// Whether the front end may leave out a place of `id` without a mark that
/// says so. A partial specialization that is matched once more after its class
/// is instantiated gets no new place, and `UnrecordedSelection` hides what it
/// would say of an attempt in constant evaluation, for a deduction guide or in
/// an imported module.
fn further_places(refs: &WrittenRefs, id: SubstKeyId) -> bool {
    refs.subst_key(id).kind == SubstKind::PartialMatch
        || refs.subst_place_incomplete(id) == Some(PlaceIncomplete::UnrecordedSelection)
}

/// The names of what holds the places of a key.
struct Holders<'a> {
    ast: &'a Ast,
    units_of: &'a mut dyn FnMut(DeclId) -> Option<Vec<String>>,
    names: Vec<String>,
    further: bool,
    done: HashSet<SubstKeyId>,
}

impl Holders<'_> {
    /// Adds those of `id`, through every substitution it was made in; `way`
    /// are the keys before it. `false`: a place is not known, or the way there
    /// is a circle.
    fn add(&mut self, id: SubstKeyId, way: &mut Vec<SubstKeyId>) -> bool {
        if way.contains(&id) || way.len() > CHAIN_LIMIT {
            return false;
        }
        if self.done.contains(&id) {
            return true;
        }
        let refs = &self.ast.written_refs;
        match refs.subst_place_incomplete(id) {
            None => {}
            Some(PlaceIncomplete::UnrecordedSelection) => {}
            Some(_) => return false,
        }
        self.further |= further_places(refs, id);
        let places = refs.subst_attempt_places(id);
        // The places of a base clause are no accounting (Kiln §18.14.11).
        if places.is_empty() || refs.subst_key(id).kind == SubstKind::BaseClause {
            return false;
        }
        way.push(id);
        for &p in places {
            let holder = match p {
                SelectionPlace::Written(r) => refs.get(r).enclosing,
                SelectionPlace::Spec(r) => Some(refs.spec(r).spec),
                SelectionPlace::TokenLess(r) => {
                    let t = refs.token_less(r);
                    t.spec.or(t.holder)
                }
                SelectionPlace::SpecEntry { spec, .. } => Some(spec),
                SelectionPlace::Subst(outer) => {
                    if !self.add(outer, way) {
                        return false;
                    }
                    continue;
                }
            };
            let Some(names) = holder.and_then(|h| (self.units_of)(h)) else { return false };
            self.names.extend(names);
        }
        way.pop();
        self.done.insert(id);
        true
    }
}

/// The unit whose streams write what the local declaration `h` holds: a
/// variable, a parameter with its default argument, a closure or a member
/// of a local class is written in place, in the unit of the declaration
/// whose body or initialiser it is in (`local::unit_of`). `None` for any
/// other declaration without a unit: the unit around it (its class, its
/// namespace) does not write what a construct in it selected.
fn local_holder(w: &mut Walk<'_>, h: DeclId) -> Option<DeclId> {
    let ast = w.ast;
    let mut x = w.entity(ast.written_refs.text_owner(h));
    for _ in 0..CHAIN_LIMIT {
        if !w.is_local(x) || w.is_local_extern(x) {
            return None;
        }
        if let Some(u) = crate::local::unit_of(w, x) {
            return Some(u);
        }
        // A member of a local type: the type is written in place.
        x = w.entity(ast.decls.get(x).ctx()?);
    }
    None
}

/// What the places of key `id` give (the units of their holders; the outers as Kiln's
/// keys, each with a unit the walk wrote): every place must prove. A key
/// given as an `attempt` must have failed; an outer key need not, since
/// what it fed is what the attempt made in it fed.
fn proof<'u>(
    ast: &Ast,
    id: SubstKeyId,
    attempt: bool,
    units_of: &mut dyn FnMut(DeclId) -> Option<&'u Vec<Digest>>,
    by_subst: &HashMap<SubstKeyId, &Written>,
) -> Result<(Vec<Digest>, Vec<SubstKeyId>), &'static str> {
    let refs = &ast.written_refs;
    let k = refs.subst_key(id);
    if attempt && !matches!(k.outcome, SubstOutcome::Failed | SubstOutcome::Rejected) {
        return Err(NO_PLACE);
    }
    if let Some(why) = refs.subst_place_incomplete(id) {
        return Err(if why.is_unswept() { UNSWEPT } else { INCOMPLETE });
    }
    let places = refs.subst_attempt_places(id);
    if places.is_empty() {
        return Err(NO_PLACE);
    }
    let selection = matches!(k.kind, SubstKind::Deduction | SubstKind::PartialMatch);
    let (mut holders, mut outers) = (Vec::new(), Vec::new());
    for &p in places {
        match p {
            // Kiln §18.14.11 Rule B: `BaseClause` place links are placement-only
            // (no accounting reliance). A `Subst(..)` place on a `BaseClause` key
            // is never a proving place; if no other place exists, keep the
            // previous pin's `place/incomplete` refusal below.
            SelectionPlace::Subst(_) if k.kind == SubstKind::BaseClause => {}
            SelectionPlace::Subst(o) if by_subst.contains_key(&o) => outers.push(o),
            SelectionPlace::Subst(_) => return Err(NO_OUTER),
            _ if !selection => return Err(NOT_SELECTION),
            _ => {
                holders.extend_from_slice(
                    place(ast, refs, p).and_then(|h| units_of(h).ok_or(NO_HOLDER))?,
                );
            }
        }
    }
    if k.kind == SubstKind::BaseClause {
        return Err(INCOMPLETE);
    }
    Ok((holders, outers))
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::ast::written_refs::{
        REF_BUILTIN, REF_DEPENDENT, REF_UNRESOLVED, RefLookup, RefRole, SPEC_BUILTIN,
        SelectionPlace, SpecRef, SubstKind, WrittenRef,
    };
    use slip_kiln::kiln::ast::{Ast, DeclId};
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

    use super::{
        NO_SELECTION, PLACE_REASONS, place, spec_place, spec_place_proves, written_place,
        written_place_proves,
    };

    /// The failing templates WP-298's rows come from: `~A` on an unscoped
    /// enumeration (a `Written` place) and `~t` in `g<F>` (a `Spec` place).
    const SRC: &str = "
namespace kit {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class E> struct is_mask { static constexpr bool value = false; };
}
namespace outer {
template <class E, class = typename kit::enable_if<kit::is_mask<E>::value>::type> E operator~(E);
enum F { A = 1 };
int f() { return ~A; }
template <class T> int g(T t) { return ~t; }
int use() { return g(A); }
}";

    /// Calls `f` with the AST of [`SRC`] and its deductions' places.
    fn with_places(f: impl FnOnce(&Ast, Vec<SelectionPlace>)) {
        let files = [("main.cpp", SRC)];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let refs = &p.ast.written_refs;
            let places = refs
                .subst_keys()
                .filter(|(_, k)| k.kind == SubstKind::Deduction)
                .flat_map(|(id, _)| refs.subst_attempt_places(id).iter().copied())
                .collect();
            f(p.ast, places);
        })
        .expect("the snippet parses");
    }

    /// A declaration of [`SRC`] that is not a function.
    fn not_a_function(ast: &Ast) -> DeclId {
        ast.decls
            .ids()
            .find(|&d| !ast.decls.get(d).kind().is_function())
            .expect("a declaration that is not a function")
    }

    /// The one `Written` place of [`SRC`]'s deductions (`~A`), and that row
    /// with one field changed in each way that must stay
    /// `place/no-selection`: an entity-less row without `REF_BUILTIN`, or
    /// with `REF_UNRESOLVED` or `REF_DEPENDENT`, the mark on a role other
    /// than `Operator`, another `how`, a `found`, or an entity that is not
    /// a function.
    fn written_rows(
        ast: &Ast,
        places: &[SelectionPlace],
    ) -> (WrittenRef, Vec<(&'static str, WrittenRef)>) {
        let refs = &ast.written_refs;
        let rows: Vec<WrittenRef> = places
            .iter()
            .filter_map(|&p| match p {
                SelectionPlace::Written(w) => Some(*refs.get(w)),
                _ => None,
            })
            .collect();
        let [r] = rows.as_slice() else { panic!("one written place: {places:?}") };
        let changed = |f: &dyn Fn(&mut WrittenRef)| {
            let mut c = *r;
            f(&mut c);
            c
        };
        let no_selection = vec![
            ("no mark", changed(&|c| c.flags = 0)),
            ("unresolved", changed(&|c| c.flags |= REF_UNRESOLVED)),
            ("dependent", changed(&|c| c.flags |= REF_DEPENDENT)),
            ("unresolved, no mark", changed(&|c| c.flags = REF_UNRESOLVED)),
            ("an expression's role", changed(&|c| c.role = RefRole::Expr)),
            ("a member's role", changed(&|c| c.role = RefRole::Member)),
            ("a type's role", changed(&|c| c.role = RefRole::Type)),
            ("another how", changed(&|c| c.how = RefLookup::Adl)),
            ("a found", changed(&|c| c.found = c.enclosing)),
            ("an entity, not a function", changed(&|c| c.entity = Some(not_a_function(ast)))),
        ];
        (*r, no_selection)
    }

    /// A changed `Spec` place: what changed, the pattern entry, the row.
    type ChangedSpec = (&'static str, WrittenRef, SpecRef);

    /// The one `Spec` place of [`SRC`]'s deductions (`~t` in `g<F>`) with
    /// its pattern entry, and the pair with one field changed in each way
    /// that must stay `place/no-selection`: a row with no entity and no
    /// mark, an unresolved row, another `how`, a `found`, an entity that is
    /// not a function, or the mark under an entry of another role.
    fn spec_rows(
        ast: &Ast,
        places: &[SelectionPlace],
    ) -> ((WrittenRef, SpecRef), Vec<ChangedSpec>) {
        let refs = &ast.written_refs;
        let rows: Vec<SpecRef> = places
            .iter()
            .filter_map(|&p| match p {
                SelectionPlace::Spec(s) => Some(*refs.spec(s)),
                _ => None,
            })
            .collect();
        let [r] = rows.as_slice() else { panic!("one specialisation's place: {places:?}") };
        let entry = *refs.get(r.entry);
        let changed = |f: &dyn Fn(&mut SpecRef)| {
            let mut c = *r;
            f(&mut c);
            c
        };
        let mut no_selection = vec![
            ("no mark", entry, changed(&|c| c.flags = 0)),
            ("unresolved", entry, changed(&|c| c.flags |= REF_UNRESOLVED)),
            ("unresolved, no mark", entry, changed(&|c| c.flags = REF_UNRESOLVED)),
            ("another how", entry, changed(&|c| c.how = RefLookup::Adl)),
            ("a found", entry, changed(&|c| c.found = Some(c.spec))),
            (
                "an entity, not a function",
                entry,
                changed(&|c| c.entity = Some(not_a_function(ast))),
            ),
        ];
        for (what, role) in [
            ("an expression entry", RefRole::Expr),
            ("a member entry", RefRole::Member),
            ("a type entry", RefRole::Type),
        ] {
            let mut e = entry;
            e.role = role;
            no_selection.push((what, e, *r));
        }
        ((entry, *r), no_selection)
    }

    /// WP-298, `spec/verify.md` §4 step 3: a `Written` place proves when
    /// its row is Kiln's well-formed built-in operator entry, and only
    /// then: each row [`written_rows`] changes stays `place/no-selection`.
    #[test]
    fn wp298_a_written_place_proves_only_as_a_well_formed_builtin_row() {
        with_places(|ast, places| {
            let (r, no_selection) = written_rows(ast, &places);
            assert!(written_place_proves(ast, &r), "{r:?}");
            for (what, row) in no_selection {
                assert!(!written_place_proves(ast, &row), "{what}: {row:?}");
            }
        });
    }

    /// WP-298: a `Spec` place proves when its row is a `SPEC_BUILTIN`
    /// resolution of an operator entry, and only then: each pair
    /// [`spec_rows`] changes stays `place/no-selection`.
    #[test]
    fn wp298_a_spec_place_proves_only_as_a_builtin_operator_row() {
        with_places(|ast, places| {
            let ((entry, r), no_selection) = spec_rows(ast, &places);
            assert!(spec_place_proves(ast, &entry, &r), "{r:?}");
            for (what, e, row) in no_selection {
                assert!(!spec_place_proves(ast, &e, &row), "{what}: {e:?} {row:?}");
            }
            assert_ne!(r.flags & SPEC_BUILTIN, 0);
            assert_eq!(entry.flags & REF_BUILTIN, 0, "the pattern's entry is dependent");
        });
    }

    /// WP-298 review round 1: what `place` decides for a `Written` and a
    /// `Spec` place, not only the predicates: the real rows give their
    /// holders (the row's `enclosing`, the specialisation), and every
    /// changed row of [`written_rows`] and [`spec_rows`] gives
    /// `place/no-selection`.
    #[test]
    fn wp298_r1_a_place_gives_its_holder_or_no_selection() {
        with_places(|ast, places| {
            let (r, no_selection) = written_rows(ast, &places);
            let holder = r.enclosing.expect("the written row has an enclosing declaration");
            assert_eq!(written_place(ast, &r), Ok(holder), "{r:?}");
            for (what, row) in no_selection {
                assert_eq!(written_place(ast, &row), Err(NO_SELECTION), "{what}: {row:?}");
            }
            let ((entry, s), no_selection) = spec_rows(ast, &places);
            assert_eq!(spec_place(ast, &entry, &s), Ok(s.spec), "{s:?}");
            for (what, e, row) in no_selection {
                assert_eq!(spec_place(ast, &e, &row), Err(NO_SELECTION), "{what}: {e:?} {row:?}");
            }
        });
    }

    /// WP-298 review round 1, through `place` itself: each changed row of
    /// [`written_rows`] and [`spec_rows`], pushed into a copy of the table
    /// (a changed entry with its specialisation's row under it), is a
    /// place that gives `place/no-selection`; the real places give their
    /// holders.
    #[test]
    fn wp298_r1_place_gives_no_selection_for_each_changed_row_of_the_table() {
        with_places(|ast, places| {
            let refs = &ast.written_refs;
            let (r, no_selection) = written_rows(ast, &places);
            let ((entry, s), spec_no_selection) = spec_rows(ast, &places);
            for &p in &places {
                let want = match p {
                    SelectionPlace::Written(_) => r.enclosing,
                    SelectionPlace::Spec(_) => Some(s.spec),
                    _ => continue,
                };
                assert_eq!(place(ast, refs, p).ok(), want, "{p:?}");
            }
            let mut table = refs.clone();
            for (what, row) in no_selection {
                let id = table.push(row).expect("the table records rows");
                assert_ne!(table.get(id), &r, "{what}: a row of its own");
                let p = SelectionPlace::Written(id);
                assert_eq!(place(ast, &table, p), Err(NO_SELECTION), "{what}: {row:?}");
            }
            for (what, e, row) in spec_no_selection {
                let entry_id = if e == entry {
                    row.entry
                } else {
                    table.push(e).expect("the table records rows")
                };
                let id = table.push_spec(SpecRef { entry: entry_id, ..row });
                assert_ne!(table.spec(id), &s, "{what}: a row of its own");
                let p = SelectionPlace::Spec(id);
                assert_eq!(place(ast, &table, p), Err(NO_SELECTION), "{what}: {e:?} {row:?}");
            }
        });
    }

    /// `spec/verify.md` §4 step 3 "Why an attempt is unproven" (WP-287
    /// review round 1): the walk's place words are the first eight of the
    /// comparison's closed list, in the same order, so a word added here
    /// fails until the list names it.
    #[test]
    fn wp287_the_place_words_open_the_closed_list_of_reasons() {
        assert_eq!(slip_verify::compare::UNPROVEN_REASONS[..8], PLACE_REASONS);
    }
}
