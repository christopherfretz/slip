//! The front end's symbols (`slip_model::migrate::symbols`, WP-713): the
//! linkage names under which the compiler can write the functions and the
//! variables of the translation unit, by the keys of the walk.
//!
//! The names are `kiln_abi`'s, in the forms its code generator uses, at the
//! command's clang level. Nothing here corrects one: a name the compiler
//! does not write is found in no text, and joins nothing.
//!
//! An entity has no row, and so is paired by no name, when
//!
//! - the walk gave it no determinate key ([`rows`] forms none itself, so it
//!   changes nothing the walk decided);
//! - it has no symbol, or the emission query cannot say so;
//! - its name has a number that the front end gives in the order in which it
//!   writes the names ([`AnonIds::take_order_dependent_ids`]): in this order
//!   it can be another entity's;
//! - the front end has no name for it, or panics while it makes one.

use std::panic::{AssertUnwindSafe, catch_unwind};

use slip_kiln::kiln::abi::emission::{Emission, EmissionOpts, EmissionQuery, Emit};
use slip_kiln::kiln::abi::mangle::{
    AnonIds, Structor, mangle_decl, mangle_structor, mangle_structor_comdat,
};
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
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
    panicked: u64,
}

/// The rows of the translation unit, ascending, and their counters.
pub(crate) fn rows(w: &Walk<'_>) -> (Vec<SymbolRow>, Vec<Counter>) {
    let ast = w.ast;
    let table = || AnonIds::new().with_clang_compat(ast.clang_compat());
    let mut names = table();
    let mut rows = Vec::new();
    let mut missed = Missed::default();
    for d in ast.decls.ids() {
        let roles = roles(ast.decls.get(d).kind());
        if roles.is_empty() || w.entity(d) != d || !has_symbol(ast, d) {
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
        ("panicked", missed.panicked),
    ]
    .into_iter()
    .filter(|(_, n)| *n > 0)
    .map(|(name, value)| Counter { name: format!("digest.symbols.{name}"), value })
    .collect()
}

/// The symbols that a declaration of this kind can have.
fn roles(kind: DeclKind) -> &'static [SymbolRole] {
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
        _ => &[],
    }
}

/// Whether the function or variable `d` can have a symbol. The emission
/// query answers for a function. For a variable, one that is not templated,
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
    }
}
