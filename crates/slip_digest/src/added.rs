//! What an instantiation adds to an entity outside itself (`spec/digest.md`
//! §11 "Defined by another instantiation", `spec/verify.md` §4 step 3;
//! WP-696).
//!
//! A friend of a class template is declared, and can be defined, when the
//! class is instantiated. The entity is not the class's: it is declared
//! elsewhere too, and what refers to it refers to the same key whether the
//! class was instantiated or not. So the unit says that such a definition
//! exists, and verify compares that.

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_model::Digest;
use slip_model::keys::Key;

use crate::units::{MARK_INSTANTIATION_DEFINED, Written};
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
        let f = ast.template_info(d).and_then(|i| i.pattern).unwrap_or(d);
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
