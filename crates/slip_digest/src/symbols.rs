//! The front end's symbols (`slip_model::migrate::symbols`, WP-713): the
//! linkage names under which the compiler can write the functions, the
//! variables and the classes of the translation unit, by the keys of the walk.
//!
//! Whose names they are depends on the compiler that writes the texts
//! (`spec/landed/migrate/WP-852.md`). For clang a function, a variable and a
//! variant of a constructor or destructor has the name that the front end's
//! list of the unit's symbols gives it (`slip_kiln::unit_symbols`), and else
//! none: the [`Reason`] is counted. For g++ the list is not read yet
//! ([`list_is_read_for`]), and every name is a proposal: what `kiln_abi`
//! calls it, in the form of its code generator. So it is for the four roles of a
//! class with both compilers, which the list does not compute. Nothing here
//! corrects a name: one that the compiler does not write is found in no text,
//! and joins nothing.
//!
//! Most names of a unit are the same in the source and in the image: a row
//! is of use only where a rule touches what the name is made of, or where
//! the name is given and can be another entity's ([`Symbol::always`]). The
//! caller keeps those alone, and the counters say how many the others are.
//!
//! An entity has no row, and so is paired by no name, when
//!
//! - no compiler is known, or a clang of another version than the level at
//!   which the unit was parsed;
//! - the walk gave it no determinate key ([`rows`] forms none itself, so it
//!   changes nothing the walk decided);
//! - it is a static local: these have no key;
//! - it has no symbol, or the front end cannot say so;
//! - its name has a number that the front end gives in the order in which it
//!   writes the names ([`AnonIds::take_order_dependent_ids`]): in this order
//!   it can be another entity's;
//! - the front end has no name for it, or panics while it makes one.

use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};

use slip_kiln::kiln::abi::emission::{Emission, EmissionOpts, EmissionQuery, Emit, NoSymbol};
use slip_kiln::kiln::abi::mangle::{
    AnonIds, NameTrace, Structor, asm_label, decl_name, mangle_class_special, mangle_decl,
    mangle_structor, mangle_structor_comdat,
};
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, DefinitionBits};
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::unit_symbols::{self, Compiler, Family, Reason, Role, Subject, SymbolName};
use slip_model::Counter;
use slip_model::keys::{Key, KeyKind, Name, RuleTable};
use slip_model::migrate::namespace_parent;
use slip_model::migrate::symbols::{SymbolRole, SymbolRow};

use crate::keys::KeyRes;
use crate::units::{FailedSubst, failed_substitution};
use crate::walk::Walk;

/// What a walk is asked for ([`crate::Options::symbols`]).
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    /// The rules that can change a name.
    pub touch: &'a RuleTable,
    /// The compiler that writes the texts. Without one nothing has a name.
    pub compiler: Option<Compiler>,
    /// The clang level that the unit was parsed at: `slip_kiln::clang_level`
    /// of its command. The unit does not record it.
    pub level: Option<u32>,
}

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
    panicked: u64,
    /// Roles without a name of the list, by its reason: of those that a rule
    /// touches, as of the rows that are kept. A role of a class is among
    /// them and has a proposal all the same.
    reasons: BTreeMap<&'static str, u64>,
}

/// Whether the front end's list is read for the compilers of `family`. Not for
/// g++ at this revision of the front end: it lists some names of g++ that g++
/// does not write (`spec/landed/migrate/WP-852.md`). The one place that decides
/// it.
fn list_is_read_for(family: Family) -> bool {
    family == Family::Clang
}

/// The level of the names that are proposed for g++. They stay as they are
/// until the list is read for it.
const PROPOSED_LEVEL: u32 = 19;

/// The front end's list of the unit.
struct List {
    names: HashMap<(Subject, Role), Result<SymbolName, Reason>>,
    /// Whether the front end models the compiler and the unit was parsed at
    /// its level: else no role has a name, those of a class neither.
    modelled: bool,
}

impl List {
    fn of(ast: &Ast, level: u32, compiler: Option<Compiler>, missed: &mut Missed) -> Self {
        let made = unit_symbols::rows(ast, level, compiler);
        missed.panicked += u64::from(made.panicked);
        // For clang this reason is about the compiler, never about one form.
        let refused = |name: &Result<_, _>| matches!(name, Err(Reason::NotModelled));
        let modelled = compiler.is_some_and(|c| c.version == level)
            && !made.panicked
            && !made.rows.iter().any(|(_, _, name)| refused(name));
        let names = made.rows.into_iter().map(|(of, role, name)| ((of, role), name)).collect();
        Self { names, modelled }
    }

    /// The answer for `role` of the entity whose first declaration is `d`.
    /// The descriptor of a class is listed by its type.
    fn answer(
        &self,
        ast: &Ast,
        d: DeclId,
        role: SymbolRole,
    ) -> Option<&Result<SymbolName, Reason>> {
        let (class, asked) = match role {
            SymbolRole::Declaration => (false, Role::Declaration),
            SymbolRole::CompleteStructor => (false, Role::StructorVariant(Structor::Complete)),
            SymbolRole::BaseStructor => (false, Role::StructorVariant(Structor::Base)),
            SymbolRole::DeletingStructor => (false, Role::StructorVariant(Structor::Deleting)),
            SymbolRole::StructorComdat => (false, Role::StructorComdat),
            SymbolRole::Vtable => (false, Role::Vtable),
            SymbolRole::Vtt => (false, Role::Vtt),
            SymbolRole::TypeInfo => (true, Role::Typeinfo),
            SymbolRole::TypeInfoName => (true, Role::TypeinfoName),
        };
        let of = if class { Subject::Type(ast.tag_type(d)) } else { Subject::Decl(d) };
        self.names.get(&(of, asked))
    }

    /// Whether one of `roles` of `d` can have a symbol.
    fn has_symbol(&self, ast: &Ast, d: DeclId, roles: &[SymbolRole]) -> bool {
        roles.iter().any(|&role| {
            let none =
                |name: &Result<_, _>| matches!(name, Err(Reason::NoSymbol | Reason::Dependent));
            self.answer(ast, d, role).is_some_and(|name| !none(name))
        })
    }
}

/// What the mangler says of one name.
struct Mangled {
    /// Its text; empty if it has none.
    text: String,
    /// The declarations that it is made of.
    trace: Option<NameTrace>,
    /// It has a number that depends on the order of the names.
    numbered: bool,
}

/// The mangler, for the proposals and for what a name is made of.
struct Mangler<'a> {
    ast: &'a Ast,
    level: u32,
    names: AnonIds,
}

impl<'a> Mangler<'a> {
    fn new(ast: &'a Ast, level: u32) -> Self {
        Self { ast, level, names: Self::table(level) }
    }

    fn table(level: u32) -> AnonIds {
        let mut names = AnonIds::new().with_clang_compat(level);
        names.enable_name_trace();
        names
    }

    /// `None` if it panics.
    fn ask(&mut self, d: DeclId, role: SymbolRole) -> Option<Mangled> {
        let (ast, names) = (self.ast, &mut self.names);
        let made = catch_unwind(AssertUnwindSafe(|| name(ast, names, d, role)));
        let Ok(text) = made else {
            self.names = Self::table(self.level);
            return None;
        };
        let names = &mut self.names;
        let numbered = names.take_order_dependent_ids();
        let trace = names.take_name_trace();
        let refused =
            !names.take_unmangleable().is_empty() | !names.take_unlaid_member_pointers().is_empty();
        let text = if refused { String::new() } else { text };
        Some(Mangled { text, trace, numbered })
    }
}

/// The rows of the translation unit, ascending, and their counters.
pub(crate) fn rows(w: &Walk<'_>, asked: &Asked<'_>) -> (Vec<Symbol>, Vec<Counter>) {
    let ast = w.ast;
    // A command without a level is not parsed.
    let Some(level) = asked.level else { return (Vec::new(), Vec::new()) };
    let mut missed = Missed::default();
    let read = asked.compiler.is_none_or(|c| list_is_read_for(c.family));
    let list = read.then(|| List::of(ast, level, asked.compiler, &mut missed));
    let mut mangler = Mangler::new(ast, if read { level } else { PROPOSED_LEVEL });
    let mut touch = Touch::new(ast, asked.touch);
    let mut rows = Vec::new();
    for d in ast.decls.ids() {
        let roles = roles(ast.decls.get(d).kind(), ast.lang_c);
        if roles.is_empty() || w.entity(d) != d {
            continue;
        }
        if ast.is_static_local(d) && !ast.is_block_scope_extern(d) {
            missed.static_local += 1;
            continue;
        }
        // The front end names an entity by its first declaration. `d` is it
        // but for the friends that a class template declares again. With
        // another name than the assembly has, the symbol is refused.
        let first = ast.first(d);
        // The list's own answers but for a class.
        let listed = list.as_ref().filter(|_| ast.decls.record(d).is_none());
        let has_symbol = match listed {
            Some(list) => list.has_symbol(ast, first, roles),
            None => has_symbol(ast, d),
        };
        if !has_symbol && listed.is_none() {
            continue;
        }
        // A key with a cause can be that of another entity as well.
        let key = match w.known_key(d) {
            Some(KeyRes::Key { id, cause: None, .. }) => id,
            Some(_) => {
                missed.indeterminate += u64::from(has_symbol);
                continue;
            }
            None => {
                missed.unkeyed += u64::from(has_symbol);
                continue;
            }
        };
        let given = asm_label(ast, d).is_some();
        for &role in roles {
            if !has_role(ast, d, role) {
                continue;
            }
            let answer = list.as_ref().map(|list| (list, list.answer(ast, first, role)));
            // Not in the list: the compiler makes no such symbol.
            if listed.is_some() && matches!(answer, Some((_, None))) {
                continue;
            }
            // Of a name of the list only what it is made of is of use here:
            // the list does not say it (`docs/requests/kiln-workarounds.md`).
            // The text is dropped below.
            let made = mangler.ask(first, role);
            missed.panicked += u64::from(made.is_none());
            let trace = made.as_ref().and_then(|m| m.trace.as_ref());
            let always = given || touch.touches(trace);
            let symbol = match answer {
                Some((_, Some(Ok(name)))) => Some(name.as_bytes().to_vec()),
                Some((list, answer)) => {
                    if let Some(Err(reason)) = answer {
                        missed.reason(*reason, always, made.as_ref());
                    }
                    let proposed = listed.is_none() && list.modelled;
                    made.filter(|_| proposed).and_then(|m| missed.proposal(m))
                }
                None => made.and_then(|m| missed.proposal(m)),
            };
            if let Some(symbol) = symbol {
                rows.push(Symbol { row: SymbolRow { key, role, symbol }, always });
            }
        }
    }
    // Of two declarations with one row, that which needs it is the later.
    // Without its mark the row can be lost, and the symbol is then refused.
    rows.sort_unstable();
    rows.dedup_by(|next, kept| {
        let same = next.row == kept.row;
        kept.always |= same && next.always;
        same
    });
    let always = rows.iter().filter(|s| s.always).count() as u64;
    let not_asked = if read { 0 } else { always };
    let counters = counters(always, rows.len() as u64 - always, not_asked, &missed);
    (rows, counters)
}

impl Missed {
    /// The name of a proposal, if it is one.
    fn proposal(&mut self, made: Mangled) -> Option<Vec<u8>> {
        if made.numbered {
            self.numbered += 1;
        } else if made.text.is_empty() {
            self.unnamed += 1;
        } else {
            return Some(made.text.into_bytes());
        }
        None
    }

    /// A role that the list has no name for.
    fn reason(&mut self, reason: Reason, always: bool, made: Option<&Mangled>) {
        match reason {
            Reason::Unmangleable => self.unnamed += 1,
            Reason::NotComputed | Reason::KnownDivergence
                if made.is_some_and(|made| made.numbered) =>
            {
                self.numbered += 1;
            }
            _ => {}
        }
        if always {
            *self.reasons.entry(unit_symbols::reason_name(reason)).or_default() += 1;
        }
    }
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
        // The trace names those around it too, as far as they are written. This
        // does not rely on it: a name too many that counts as touched is a row.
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

/// The counter of the names that are kept and that the front end's list was
/// not asked for (`spec/landed/migrate/WP-852.md`).
pub const NOT_ASKED: &str = "digest.symbols.proposed.not_asked";

fn counters(rows: u64, untouched: u64, not_asked: u64, missed: &Missed) -> Vec<Counter> {
    let own = [
        ("rows", rows),
        ("untouched", untouched),
        ("unkeyed", missed.unkeyed),
        ("indeterminate", missed.indeterminate),
        ("unnamed", missed.unnamed),
        ("numbered", missed.numbered),
        ("static_local", missed.static_local),
        ("panicked", missed.panicked),
    ];
    let own = own.map(|(name, n)| (format!("digest.symbols.{name}"), n));
    let reasons = missed.reasons.iter();
    let reasons = reasons.map(|(reason, n)| (format!("digest.symbols.reason.{reason}"), *n));
    own.into_iter()
        .chain([(NOT_ASKED.to_owned(), not_asked)])
        .chain(reasons)
        .filter(|(_, n)| *n > 0)
        .map(|(name, value)| Counter { name, value })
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
///
/// Each condition saves rows and none lets an image pass: a row too many has a
/// name that no assembly has, or gives a name a second entity, and such a
/// symbol has no place.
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

/// The mangler's name of the entity whose first declaration is `d`.
fn name(ast: &Ast, names: &mut AnonIds, d: DeclId, role: SymbolRole) -> String {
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
