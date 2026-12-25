//! The front end's symbols (`slip_model::migrate::symbols`, WP-713): the
//! linkage names under which the compiler can write the functions, the
//! variables and the classes of the translation unit, by the keys of the walk.
//!
//! The names are `kiln_abi`'s, in the forms its code generator uses, at the
//! command's clang level. Nothing here corrects one: a name the compiler
//! does not write is found in no text, and joins nothing.
//!
//! Most names of a unit are the same in the source and in the image: a row
//! is of use only where a rule touches what the name is made of, or where
//! the name is given and can be another entity's ([`Symbol::always`]). The
//! others are for the caller to choose from.
//!
//! An entity has no row, and so is paired by no name, when
//!
//! - the walk gave it no determinate key ([`rows`] forms none itself, so it
//!   changes nothing the walk decided);
//! - it is a static local: these have no key;
//! - it has no symbol, or the emission query cannot say so;
//! - it is a function that the unit neither uses nor has to emit
//!   ([`is_wanted`]);
//! - its name has a number that the front end gives in the order in which it
//!   writes the names ([`AnonIds::take_order_dependent_ids`]): in this order
//!   it can be another entity's;
//! - the front end has no name for it, or panics while it makes one.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use slip_kiln::kiln::abi::emission::{Emission, EmissionOpts, EmissionQuery, Emit, NoSymbol};
use slip_kiln::kiln::abi::mangle::{
    AnonIds, NameTrace, Structor, asm_label, decl_name, mangle_class_special, mangle_decl,
    mangle_structor, mangle_structor_comdat,
};
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, DefinitionBits};
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_model::Counter;
use slip_model::keys::{Key, KeyKind, Name, RuleTable};
use slip_model::migrate::namespace_parent;
use slip_model::migrate::symbols::{SymbolRole, SymbolRow};

use crate::keys::KeyRes;
use crate::units::{FailedSubst, failed_substitution};
use crate::walk::Walk;

/// A row, and whether the unit needs it in any case.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Symbol {
    pub row: SymbolRow,
    /// A rule touches what the name is made of ([`Touch::touches`]), or the
    /// name is an assembler name (`asm("...")`): an entity that no rule
    /// touches can own a mover's new name by it alone.
    pub always: bool,
}

/// Why entities that can have a symbol have no row.
#[derive(Debug, Default)]
struct Missed {
    unkeyed: u64,
    indeterminate: u64,
    unnamed: u64,
    numbered: u64,
    static_local: u64,
    unused: u64,
    panicked: u64,
}

/// The rows of the translation unit, ascending, and their counters.
pub(crate) fn rows(w: &Walk<'_>, touch: &RuleTable) -> (Vec<Symbol>, Vec<Counter>) {
    let ast = w.ast;
    let table = || {
        let mut names = AnonIds::new().with_clang_compat(ast.clang_compat());
        names.enable_name_trace();
        names
    };
    let mut names = table();
    let mut touch = Touch::new(ast, touch);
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
        if !is_wanted(ast, d) {
            missed.unused += 1;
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
        let given = asm_label(ast, d).is_some();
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
                    let trace = names.take_name_trace();
                    let refused = !names.take_unmangleable().is_empty()
                        | !names.take_unlaid_member_pointers().is_empty();
                    if numbered {
                        missed.numbered += 1;
                    } else if refused || symbol.is_empty() {
                        missed.unnamed += 1;
                    } else {
                        let always = given || touch.touches(trace.as_ref());
                        let row = SymbolRow { key, role, symbol: symbol.into_bytes() };
                        rows.push(Symbol { row, always });
                    }
                }
            }
        }
    }
    // Of two declarations with one row, that which needs it is the later.
    rows.sort_unstable();
    rows.dedup_by(|next, kept| {
        let same = next.row == kept.row;
        kept.always |= same && next.always;
        same
    });
    let always = rows.iter().filter(|s| s.always).count();
    let counters = counters(always as u64, (rows.len() - always) as u64, &missed);
    (rows, counters)
}

/// Which names a rule can change.
struct Touch<'a> {
    ast: &'a Ast,
    rules: &'a RuleTable,
    /// By namespace: whether a rule matches it or one around it.
    namespaces: HashMap<DeclId, bool>,
}

impl<'a> Touch<'a> {
    fn new(ast: &'a Ast, rules: &'a RuleTable) -> Self {
        Self { ast, rules, namespaces: HashMap::new() }
    }

    /// Whether a rule matches a namespace that one of the declarations is in
    /// which the front end spelled the name from: scopes, parameters, the
    /// result of a template, template arguments, the class of a member
    /// pointer. The key does not hold all of them. Ownership is not asked: a
    /// dependency's name can be the one that a mover gets. What the trace
    /// does not know counts as touched, and so does everything under a rule
    /// for something else than a namespace.
    fn touches(&mut self, trace: Option<&NameTrace>) -> bool {
        let Some(trace) = trace.filter(|t| !t.unresolved) else { return true };
        if self.rules.rules().iter().any(|r| r.kind != KeyKind::Namespace) {
            return true;
        }
        trace.declarations.iter().any(|&(d, _)| self.inside(d))
    }

    fn inside(&mut self, d: DeclId) -> bool {
        let mut at = Some(d);
        while let Some(c) = at {
            if self.ast.decls.get(c).kind() == DeclKind::Namespace {
                return self.namespace(self.ast.first(c));
            }
            at = self.ast.semantic_parent(c);
        }
        false
    }

    fn namespace(&mut self, ns: DeclId) -> bool {
        if let Some(&known) = self.namespaces.get(&ns) {
            return known;
        }
        let around = self.ast.semantic_parent(ns).is_some_and(|p| self.inside(p));
        let touched = around || self.path(ns).is_some_and(|path| self.matches(path));
        self.namespaces.insert(ns, touched);
        touched
    }

    /// The names of the namespace and of those around it. `None` in an
    /// unnamed one, which no rule names.
    fn path(&self, ns: DeclId) -> Option<Vec<Vec<u8>>> {
        let mut path = Vec::new();
        let mut at = Some(ns);
        while let Some(c) = at {
            if self.ast.decls.get(c).kind() == DeclKind::Namespace {
                if self.ast.is_anonymous_namespace(c) {
                    return None;
                }
                path.push(decl_name(self.ast, c).into_bytes());
            }
            at = self.ast.semantic_parent(c);
        }
        path.reverse();
        Some(path)
    }

    fn matches(&self, mut path: Vec<Vec<u8>>) -> bool {
        let Some(leaf) = path.pop() else { return false };
        let key = Key {
            parent: namespace_parent(&path),
            kind: KeyKind::Namespace,
            name: Name::Identifier(leaf),
            disc: None,
        };
        self.rules.matching(&key).is_some()
    }
}

fn counters(rows: u64, untouched: u64, missed: &Missed) -> Vec<Counter> {
    [
        ("rows", rows),
        ("untouched", untouched),
        ("unkeyed", missed.unkeyed),
        ("indeterminate", missed.indeterminate),
        ("unnamed", missed.unnamed),
        ("numbered", missed.numbered),
        ("static_local", missed.static_local),
        ("unused", missed.unused),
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

/// Whether the compiler can write the name of the entity `d`, which has a
/// symbol. Of a function it can when the unit uses it, by the front end's own
/// mark, or defines it in any case. It can also when the function is virtual:
/// a call that the compiler resolves names it, and leaves no mark. A header's
/// other functions are most of its names, so they are left out before the
/// names are made. What a compiler writes without one of these (`memchr`, for
/// its builtin) has no row, and so an unknown name. The front end does not say of a class whether the
/// unit uses it, so every class is kept, and every variable.
fn is_wanted(ast: &Ast, d: DeclId) -> bool {
    if ast.decls.function(d).is_none() {
        return true;
    }
    ast.redecls_of(d).any(|r| {
        ast.decls.get(r).has(DeclFlags::USED)
            || ast.decls.function(r).is_some_and(|f| f.spec.is_virtual())
    }) || matches!(ast.fn_emission(d, EmissionOpts::default()), Emission::Always(_))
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
