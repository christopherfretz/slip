//! What an instantiation adds to an entity outside itself (`spec/digest.md`
//! §11 "Defined by another instantiation", `spec/verify.md` §4 step 3;
//! `spec/digest-kinds.md` §1.7 "The row `added`"; WP-696).
//!
//! A friend of a class template is declared, and can be defined, when the
//! class is instantiated. The entity is not the class's: it is declared
//! elsewhere too, and what refers to it refers to the same key whether the
//! class was instantiated or not. So the unit says that such a definition
//! exists, and verify compares that; and what such a declaration says that
//! no other declaration of the entity does is a row of the unit.

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::attr::AttrNode;
use slip_kiln::kiln::ast::decl::ParamData;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_model::Digest;
use slip_model::keys::Key;

use crate::Cause;
use crate::stream::{FlagWord, Stream};
use crate::tables::walk_row;
use crate::units::{MARK_INSTANTIATION_DEFINED, REDECL_LIMIT, Written};
use crate::walk::Walk;

/// Steps from an instantiated declaration to the pattern written in source
/// taken at most: one per enclosing template.
const PATTERN_LIMIT: usize = 64;

/// The declaration that defines function `e` and that an instantiation of
/// another entity made: one of `e`, or of the function template `e` is a
/// specialisation of (an explicit specialisation is defined by itself), made
/// outside its class (`units::instantiated_outside_class`), whose body, or
/// whose pattern's, exists. Kiln makes the body only where something asks
/// for it ([temp.inst]/4), and the definition exists all the same.
pub(crate) fn defining_instantiation(w: &Walk<'_>, e: DeclId) -> Option<DeclId> {
    let ast = w.ast;
    ast.decls.function(w.representative(e))?;
    let of = match ast.spec_info(w.entity(e)) {
        Some((_, i)) if i.kind == SpecKind::ExplicitSpecialization => return None,
        Some((_, i)) => i.template,
        None => e,
    };
    w.chain(of)
        .into_iter()
        .find(|&d| crate::units::instantiated_outside_class(w, d) && has_body(w, d))
}

/// Whether declaration `d` of a function or function template, or the
/// pattern it was instantiated from, has a body.
fn has_body(w: &Walk<'_>, d: DeclId) -> bool {
    let ast = w.ast;
    let mut d = d;
    for _ in 0..PATTERN_LIMIT {
        let f = function_of(w, d);
        if ast.decls.function(f).is_some_and(|f| f.body.is_some()) {
            return true;
        }
        // Kiln records the link of a friend function on the function, and
        // that of a friend template on the template or on its pattern.
        match ast.instantiated_from(d).or_else(|| ast.instantiated_from(f)) {
            Some(p) if p != d && p != f => d = p,
            _ => return false,
        }
    }
    false
}

/// `Output::defining_instantiations`.
pub(crate) fn names(w: &Walk<'_>, written: &[Written]) -> Vec<(Digest, String)> {
    let ast = w.ast;
    let mut out: Vec<(Digest, String)> = written
        .iter()
        .filter(|u| u.marks & MARK_INSTANTIATION_DEFINED != 0)
        .filter_map(|u| {
            let class = ast.decls.lexical_ctx(defining_instantiation(w, u.entity?)?)?;
            Some((Key::definition_of(u.key).id(), crate::names::display_name(ast, class)))
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Function `d`, or the pattern of function template `d`; `d` for any
/// other declaration.
fn function_of(w: &Walk<'_>, d: DeclId) -> DeclId {
    w.ast.template_info(d).and_then(|i| i.pattern).unwrap_or(d)
}

/// The label of the row for the blame of a finding (`spec/verify.md` §4
/// step 5).
const SECTION: &str = "added_by_instantiation";

/// What the declarations of a function that instantiations of other
/// entities made say and its other declarations do not.
struct Added {
    attributes: Vec<AttrNode>,
    inline: bool,
    /// The parameters that get a default argument, each with the
    /// declaration that gives it.
    defaults: Vec<(usize, DeclId)>,
    /// The parameters that get attributes.
    params: Vec<(usize, Vec<AttrNode>)>,
}

/// The row `added` of the unit of function or function template `e`
/// (digest-kinds §1.7), at the end of its stream; nothing when no
/// instantiation of another entity adds anything to it.
pub(crate) fn write(w: &mut Walk<'_>, s: &mut Stream, e: DeclId) {
    let ast = w.ast;
    if ast.decls.function(function_of(w, e)).is_none() {
        return;
    }
    let chain = w.chain(e);
    if chain.len() < 2 || chain.len() > REDECL_LIMIT {
        return;
    }
    let made: Vec<DeclId> =
        chain.iter().rev().copied().filter(|&d| crate::units::made_by_another(w, d)).collect();
    if made.is_empty() {
        return;
    }
    let carried = w.redecls(e);
    // An entity that only instantiations declare: its unit reads them.
    if carried.iter().any(|&d| crate::units::made_by_another(w, d)) {
        return;
    }
    // The nodes are compared in a state of their own: what is not written
    // is not the unit's.
    let saved = w.take_unit();
    let names = w.names_off();
    w.unit.local.holder = Some(e);
    w.dropped += 1;
    same_params(w, &carried, &made);
    let added = read(w, s, &chain, &made, &carried);
    w.dropped -= 1;
    w.names_end(names);
    w.restore_unit(saved);
    let Added { attributes, inline, defaults, params } = &added;
    if attributes.is_empty() && !inline && defaults.is_empty() && params.is_empty() {
        return;
    }
    same_params(w, &carried, &made);
    s.section(SECTION);
    s.uv(u64::from(walk_row::ADDED));
    crate::attrs::node_list(w, s, attributes);
    s.flags(FlagWord::new().bit(*inline));
    s.count(defaults.len());
    for &(i, d) in defaults {
        s.uv(i as u64);
        match ast.decls.lexical_ctx(d) {
            Some(class) => w.write_ref(s, class),
            None => {
                s.uv(0).indeterminate(NO_CLASS);
            }
        }
    }
    s.count(params.len());
    for (i, nodes) in params {
        s.uv(*i as u64);
        crate::attrs::node_list(w, s, nodes);
    }
}

/// A friend without the class that declares it.
const NO_CLASS: Cause = Cause::Unaccounted("added/lexical_ctx");

/// The parameters of function or function template `d`.
fn params(w: &Walk<'_>, d: DeclId) -> Vec<DeclId> {
    let ast = w.ast;
    ast.decls
        .function(function_of(w, d))
        .map(|f| ast.lists.iter::<DeclId>(f.params).collect())
        .unwrap_or_default()
}

/// Makes parameter i of every declaration one local entity, so that an
/// attribute that names a parameter has the same bytes on each.
fn same_params(w: &mut Walk<'_>, carried: &[DeclId], made: &[DeclId]) {
    let Some(&first) = carried.first() else { return };
    let ordinals: Vec<u64> =
        params(w, first).into_iter().map(|p| crate::local::ordinal(w, p)).collect();
    for &d in carried.iter().chain(made) {
        for (&n, p) in ordinals.iter().zip(params(w, d)) {
            w.unit.locals.entry(w.ast.first(p)).or_insert(n);
        }
    }
}

/// What `made` add to `carried`, declarations of the redeclaration chain
/// `chain` (latest first).
fn read(
    w: &mut Walk<'_>,
    s: &mut Stream,
    chain: &[DeclId],
    made: &[DeclId],
    carried: &[DeclId],
) -> Added {
    let ast = w.ast;
    // A template's attributes are its own or its pattern's.
    let with_functions = |w: &Walk<'_>, decls: &[DeclId]| -> Vec<(DeclId, DeclId)> {
        let functions = decls.iter().map(|&d| (d, function_of(w, d)));
        decls.iter().map(|&d| (d, d)).chain(functions.filter(|(d, f)| d != f)).collect()
    };
    let (m, c) = (with_functions(w, made), with_functions(w, carried));
    let attributes = crate::attrs::added_nodes(w, s, &m, &c).into_values().collect();
    let is_inline =
        |d: &DeclId| ast.decls.function(function_of(w, *d)).is_some_and(|f| f.spec.is_inline());
    let inline = made.iter().any(is_inline) && !carried.iter().any(is_inline);
    // The defaults of a block-scope declaration are its own
    // ([dcl.fct.default]/4). A default Kiln has not instantiated yet is
    // marked.
    let gives = |w: &Walk<'_>, d: DeclId, i: usize| {
        !w.is_local_extern(d)
            && params(w, d).get(i).and_then(|&p| ast.decls.param(p)).is_some_and(|p| {
                p.default_arg.is_some() || p.flags & ParamData::DEFAULT_ARG_PENDING != 0
            })
    };
    let (mut defaults, mut of_params) = (Vec::new(), Vec::new());
    for i in 0..carried.first().map_or(0, |&d| params(w, d).len()) {
        // Kiln copies a default to the later declarations, and a second one
        // is ill-formed: the earliest declaration that has it gives it.
        let first = chain
            .iter()
            .rev()
            .copied()
            .find(|&d| gives(w, d, i) && (made.contains(&d) || carried.contains(&d)));
        if let Some(d) = first.filter(|d| made.contains(d)) {
            defaults.push((i, d));
        }
        let nth = |w: &Walk<'_>, decls: &[DeclId]| -> Vec<(DeclId, DeclId)> {
            decls.iter().filter_map(|&d| Some((d, *params(w, d).get(i)?))).collect()
        };
        let (m, c) = (nth(w, made), nth(w, carried));
        let nodes = crate::attrs::added_nodes(w, s, &m, &c);
        if !nodes.is_empty() {
            of_params.push((i, nodes.into_values().collect()));
        }
    }
    Added { attributes, inline, defaults, params: of_params }
}
