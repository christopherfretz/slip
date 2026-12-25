//! The front end's symbols (`slip_model::migrate::symbols`, WP-713): the
//! linkage names under which the compiler can write the functions, the
//! variables and the classes of the translation unit, by the keys of the walk.
//!
//! The names are `kiln_abi`'s, in the forms its code generator uses, at the
//! command's clang level. Nothing here corrects one: a name the compiler
//! does not write is found in no text, and joins nothing.
//!
//! An entity has no row, and so is paired by no name, when
//!
//! - it has no determinate key: the walk gave it none, and it is no member
//!   that [`key_implicit_members`] keys;
//! - it is a static local: these have no key;
//! - it has no symbol, or the emission query cannot say so;
//! - its name has a number that the front end gives in the order in which it
//!   writes the names ([`AnonIds::take_order_dependent_ids`]): in this order
//!   it can be another entity's;
//! - the front end has no name for it, or panics while it makes one.

use std::panic::{AssertUnwindSafe, catch_unwind};

use slip_kiln::kiln::abi::emission::{Emission, EmissionOpts, EmissionQuery, Emit, NoSymbol};
use slip_kiln::kiln::abi::mangle::{
    AnonIds, Structor, mangle_class_special, mangle_decl, mangle_structor, mangle_structor_comdat,
};
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, DefinitionBits};
use slip_kiln::kiln::ast::names::{DeclNameView, OverloadedOperator};
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_model::Counter;
use slip_model::migrate::symbols::{SymbolRole, SymbolRow};

use crate::keys::KeyRes;
use crate::units::{FailedSubst, failed_substitution};
use crate::walk::Walk;

/// Why entities that can have a symbol have no row.
#[derive(Debug, Default)]
struct Missed {
    unkeyed: u64,
    indeterminate: u64,
    unnamed: u64,
    numbered: u64,
    static_local: u64,
    panicked: u64,
}

/// Forms the keys of the implicitly declared special members of the classes
/// that have a key. No unit of the walk is one, so mostly nothing asked for
/// their keys, but the compiler writes them.
///
/// Inert, as the owned lists are (`owned_lists::inert`), and run after them,
/// when `Output` is complete but for the rows. The parameters of such a member
/// name its class only, and the class has its key: a rule that matches
/// anything here has matched before (`Walk::note_match`). An inherited
/// constructor has the parameters of another class and gets no key. A key
/// formed with a cause of the walk's is not kept: that entity has no row.
pub(crate) fn key_implicit_members(w: &mut Walk<'_>) {
    let ast = w.ast;
    for d in ast.decls.ids() {
        let n = ast.decls.get(d);
        if !n.has(DeclFlags::IMPLICIT)
            || !is_special_member(ast, d)
            || w.entity(d) != d
            || w.known_key(d).is_some()
            || !has_symbol(ast, d)
        {
            continue;
        }
        let class = n.ctx().map(|c| w.entity(c)).and_then(|c| w.known_key(c));
        if !matches!(class, Some(KeyRes::Key { cause: None, .. })) {
            continue;
        }
        let ((), causes) = crate::owned_lists::inert(w, |w| {
            w.key(d);
        });
        if !causes.is_empty() {
            w.keys.remove(&d);
        }
    }
}

/// Whether the implicit declaration `d` is of a constructor that is not
/// inherited, a destructor or an assignment.
fn is_special_member(ast: &Ast, d: DeclId) -> bool {
    match ast.decls.get(d).kind() {
        DeclKind::CXXConstructor => ast.decls.inherited_ctor(ast.first(d)).is_none(),
        DeclKind::CXXDestructor => true,
        DeclKind::CXXMethod => matches!(
            ast.names.view(ast.decls.get(d).name()),
            DeclNameView::Operator(op) if op == OverloadedOperator::Equal
        ),
        _ => false,
    }
}

/// The rows of the translation unit, ascending, and their counters.
pub(crate) fn rows(w: &Walk<'_>) -> (Vec<SymbolRow>, Vec<Counter>) {
    let ast = w.ast;
    let table = || AnonIds::new().with_clang_compat(ast.clang_compat());
    let mut names = table();
    let mut rows = Vec::new();
    let mut missed = Missed::default();
    for d in ast.decls.ids() {
        let roles = roles(ast.decls.get(d).kind(), ast.lang_c);
        if roles.is_empty() || w.entity(d) != d {
            continue;
        }
        if ast.is_static_local(d) && !ast.is_block_scope_extern(d) {
            missed.static_local += 1;
            continue;
        }
        if !has_symbol(ast, d) {
            continue;
        }
        let key = match w.known_key(d) {
            Some(KeyRes::Key { id, cause: None, .. }) => id,
            Some(_) => {
                missed.indeterminate += 1;
                continue;
            }
            None => {
                missed.unkeyed += 1;
                continue;
            }
        };
        for &role in roles {
            if !has_role(ast, d, role) {
                continue;
            }
            let made = catch_unwind(AssertUnwindSafe(|| name(ast, &mut names, d, role)));
            match made {
                Err(_) => {
                    missed.panicked += 1;
                    names = table();
                }
                Ok(symbol) => {
                    let numbered = names.take_order_dependent_ids();
                    let refused = !names.take_unmangleable().is_empty()
                        | !names.take_unlaid_member_pointers().is_empty();
                    if numbered {
                        missed.numbered += 1;
                    } else if refused || symbol.is_empty() {
                        missed.unnamed += 1;
                    } else {
                        rows.push(SymbolRow { key, role, symbol: symbol.into_bytes() });
                    }
                }
            }
        }
    }
    rows.sort_unstable();
    rows.dedup();
    let counters = counters(rows.len() as u64, &missed);
    (rows, counters)
}

fn counters(rows: u64, missed: &Missed) -> Vec<Counter> {
    [
        ("rows", rows),
        ("unkeyed", missed.unkeyed),
        ("indeterminate", missed.indeterminate),
        ("unnamed", missed.unnamed),
        ("numbered", missed.numbered),
        ("static_local", missed.static_local),
        ("panicked", missed.panicked),
    ]
    .into_iter()
    .filter(|(_, n)| *n > 0)
    .map(|(name, value)| Counter { name: format!("digest.symbols.{name}"), value })
    .collect()
}

/// The symbols that a declaration of this kind can have. A structure of C
/// has none.
fn roles(kind: DeclKind, in_c: bool) -> &'static [SymbolRole] {
    use SymbolRole as R;
    match kind {
        DeclKind::Function
        | DeclKind::CXXMethod
        | DeclKind::CXXConversion
        | DeclKind::Var
        | DeclKind::VarTemplateSpecialization => &[R::Declaration],
        DeclKind::CXXConstructor => &[R::CompleteStructor, R::BaseStructor, R::StructorComdat],
        DeclKind::CXXDestructor => {
            &[R::CompleteStructor, R::BaseStructor, R::DeletingStructor, R::StructorComdat]
        }
        DeclKind::CXXRecord | DeclKind::ClassTemplateSpecialization if !in_c => {
            &[R::Vtable, R::Vtt, R::TypeInfo, R::TypeInfoName]
        }
        _ => &[],
    }
}

/// Whether the entity `d`, which has a symbol, has the one of `role`: a
/// class without virtual functions or bases has no vtable, and one without
/// virtual bases no VTT. Where they are defined does not matter: a unit
/// that only uses the class names them too.
fn has_role(ast: &Ast, d: DeclId, role: SymbolRole) -> bool {
    let holds = |what: fn(DefinitionBits) -> bool| {
        ast.definition(d).and_then(|c| ast.decls.record(c)).is_some_and(|r| what(r.defn))
    };
    match role {
        SymbolRole::Vtable => holds(DefinitionBits::is_dynamic),
        SymbolRole::Vtt => holds(|b| b.contains(DefinitionBits::HAS_VIRTUAL_BASES)),
        _ => true,
    }
}

/// Whether the entity `d` can have a symbol. The emission query answers for
/// a function, and for a class whether it is one of the program: that it is
/// not dynamic leaves its `type_info`. For a variable, one that is not templated,
/// not automatic and formed without an error can.
fn has_symbol(ast: &Ast, d: DeclId) -> bool {
    if failed_substitution(ast, d) != FailedSubst::No {
        return false;
    }
    let options = EmissionOpts::default();
    if ast.decls.function(d).is_some() {
        let emission = ast.fn_emission(d, options);
        return !matches!(emission, Emission::NoSymbol(_) | Emission::Unknown(_));
    }
    if ast.decls.record(d).is_some() {
        let emission = ast.vtable_emission(d, options);
        return match emission {
            Emission::NoSymbol(why) => why == NoSymbol::NotDynamic,
            Emission::Unknown(_) => false,
            _ => true,
        };
    }
    !ast.redecls_of(d).any(|r| {
        let r = ast.decls.get(r);
        r.has(DeclFlags::INVALID) || r.has(DeclFlags::DEPENDENT_CTX)
    }) && !Emit::new(ast, options).is_templated(d)
        && ast.decls.compound_literal_of(d).is_none()
        && (!ast.is_function_local(d) || ast.is_block_scope_extern(d))
}

fn name(ast: &Ast, names: &mut AnonIds, d: DeclId, role: SymbolRole) -> String {
    // The code generator names an entity by its first declaration.
    let d = ast.first(d);
    match role {
        SymbolRole::Declaration => mangle_decl(ast, names, d),
        SymbolRole::CompleteStructor => mangle_structor(ast, names, d, Structor::Complete),
        SymbolRole::BaseStructor => mangle_structor(ast, names, d, Structor::Base),
        SymbolRole::DeletingStructor => mangle_structor(ast, names, d, Structor::Deleting),
        SymbolRole::StructorComdat => mangle_structor_comdat(ast, names, d),
        SymbolRole::Vtable => mangle_class_special(ast, names, "_ZTV", d),
        SymbolRole::Vtt => mangle_class_special(ast, names, "_ZTT", d),
        SymbolRole::TypeInfo => mangle_class_special(ast, names, "_ZTI", d),
        SymbolRole::TypeInfoName => mangle_class_special(ast, names, "_ZTS", d),
    }
}
