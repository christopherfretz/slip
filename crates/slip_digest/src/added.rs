//! What an instantiation adds to an entity outside itself
//! (`spec/digest-kinds.md` §1.7 "The row `added`", WP-696).
//!
//! A friend of a class template is declared when the class is instantiated.
//! The entity is not the class's: it is declared elsewhere too, and what
//! refers to it refers to the same key whether the class was instantiated or
//! not. So what such a declaration says that no other declaration of the
//! entity does is a row of the entity's unit. A friend that such a class
//! defines has a unit of its own (`injected.rs`).

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::attr::AttrNode;
use slip_kiln::kiln::ast::decl::ParamData;

use crate::Cause;
use crate::stream::{FlagWord, Stream};
use crate::tables::walk_row;
use crate::walk::Walk;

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
    // Most entities have one declaration: it adds nothing to itself.
    if chain.len() < 2 {
        return;
    }
    let mut made: Vec<DeclId> =
        chain.iter().copied().filter(|&d| crate::units::made_by_another(w, d)).collect();
    if made.is_empty() {
        return;
    }
    // Of an entity that only instantiations declare, and of a chain over the
    // limit, the unit reads made declarations too: these add nothing to it.
    let carried = w.redecls(e);
    made.reverse();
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
    // The nodes are written in the state of the unit.
    same_params(w, &carried, &made);
    s.section(SECTION);
    s.uv(u64::from(walk_row::ADDED));
    crate::attrs::node_list(w, s, attributes);
    s.flags(FlagWord::new().bit(*inline));
    s.count(defaults.len());
    for &(i, d) in defaults {
        // The count says as much: every parameter after one with a default
        // argument has one too ([dcl.fct.default]/4).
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
    // Kiln gives the attributes of a function template to its pattern.
    let functions = |w: &Walk<'_>, decls: &[DeclId]| -> Vec<(DeclId, DeclId)> {
        decls.iter().map(|&d| (d, function_of(w, d))).collect()
    };
    let (m, c) = (functions(w, made), functions(w, carried));
    let attributes = crate::attrs::added_nodes(w, s, &m, &c).into_values().collect();
    let is_inline =
        |d: &DeclId| ast.decls.function(function_of(w, *d)).is_some_and(|f| f.spec.is_inline());
    let inline = made.iter().any(is_inline) && !carried.iter().any(is_inline);
    // The defaults of a block-scope declaration are its own
    // ([dcl.fct.default]/4). Kiln defers a friend's default and marks the
    // parameter, for good; its rule is to read the two together
    // (`ParamData::DEFAULT_ARG_PENDING`).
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
        // A declaration that is neither made nor carried is a friend in a
        // pattern. No well-formed program gives a default there: such a
        // friend has to be the only declaration ([dcl.fct.default]/4).
        let first = chain
            .iter()
            .rev()
            .copied()
            .find(|&d| gives(w, d, i) && (made.contains(&d) || carried.contains(&d)));
        if let Some(d) = first.filter(|d| !carried.contains(d)) {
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
