//! The front end's symbols (`slip_model::migrate::symbols`, WP-713): the
//! linkage names under which the compiler can write the functions, the
//! variables and the classes of the translation unit, by the keys of the walk.
//!
//! Whose names they are depends on the compiler that writes the texts
//! (`spec/landed/migrate/WP-852.md`). For clang a function, a variable and a
//! variant of a constructor or destructor has the name that the front end's
//! list of the unit's symbols gives it (`slip_kiln::unit_symbols`), and else
//! none: the [`Reason`] is counted. For g++ it has that name too, none if the
//! list knows that g++ writes another ([`Reason::KnownDivergence`]), and for any
//! other reason a proposal ([`proposed_without_a_row`]): what `kiln_abi`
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

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};

use slip_kiln::kiln::abi::emission::{Emission, EmissionOpts, EmissionQuery, Emit, NoSymbol};
use slip_kiln::kiln::abi::mangle::{
    AnonIds, NameTrace, Structor, asm_label, decl_name, mangle_class_special, mangle_decl,
    mangle_structor, mangle_structor_comdat,
};
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, DefinitionBits};
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::{Ast, DeclId, StmtId};
use slip_kiln::unit_symbols::{self, Compiler, Family, Reason, Role, Subject, SymbolName};
use slip_model::Counter;
use slip_model::keys::{Key, KeyKind, Name, RuleTable};
use slip_model::migrate::namespace_parent;
use slip_model::migrate::symbols::{Owners, SymbolRole, SymbolRow};

use crate::keys::KeyRes;
use crate::units::{FailedSubst, failed_substitution};
use crate::walk::Walk;

mod owners;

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

/// Whether what the list has no name for is proposed all the same for the
/// compilers of `family`, but for a [`Reason::KnownDivergence`]. The front end
/// models few forms of g++ (`spec/landed/migrate/WP-852.md` §3). The one place
/// that decides it.
fn proposed_without_a_row(family: Family) -> bool {
    family == Family::Gnu
}

/// The level of the names that are proposed for g++.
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

/// The rows of the translation unit, ascending, their counters, and whose the
/// symbols are.
pub(crate) fn rows(w: &mut Walk<'_>, asked: &Asked<'_>) -> (Vec<Symbol>, Vec<Counter>, Owners) {
    let ast = w.ast;
    // A command without a level is not parsed.
    let Some(level) = asked.level else { return Default::default() };
    let mut missed = Missed::default();
    let gnu = asked.compiler.is_some_and(|c| proposed_without_a_row(c.family));
    let list = List::of(ast, level, asked.compiler, &mut missed);
    let mut mangler = Mangler::new(ast, if gnu { PROPOSED_LEVEL } else { level });
    let [mut not_asked, mut unlisted] = [BTreeSet::new(), BTreeSet::new()];
    let mut touch = Touch::new(ast, asked.touch);
    let mut rows = Vec::new();
    let mut members = BTreeSet::new();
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
        let listed = ast.decls.record(d).is_none();
        let named = |&role: &SymbolRole| matches!(list.answer(ast, first, role), Some(Ok(_)));
        let has_symbol = if gnu && listed {
            has_symbol(ast, d) || roles.iter().any(named)
        } else if listed {
            list.has_symbol(ast, first, roles)
        } else {
            has_symbol(ast, d)
        };
        if !has_symbol && (gnu || !listed) {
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
            let answer = list.answer(ast, first, role);
            // Not in the list: the compiler makes no such symbol.
            if listed && !gnu && answer.is_none() {
                continue;
            }
            // Of a name of the list only what it is made of is of use here:
            // the list does not say it (`docs/requests/kiln-workarounds.md`).
            // The text is dropped below.
            let made = mangler.ask(first, role);
            missed.panicked += u64::from(made.is_none());
            let trace = made.as_ref().and_then(|m| m.trace.as_ref());
            let always = given || touch.touches(trace);
            // For a role of a class the list has no name in any case.
            let proposed = match answer {
                _ if gnu && !listed => true,
                Some(Err(Reason::KnownDivergence)) if listed => false,
                _ if listed => gnu,
                _ => list.modelled,
            };
            let symbol = match answer {
                Some(Ok(name)) if listed || !gnu => Some(name.as_bytes().to_vec()),
                answer => {
                    // What is proposed for g++ has a counter of its own.
                    if let Some(Err(reason)) = answer
                        && !(gnu && proposed)
                    {
                        missed.reason(*reason, always, made.as_ref());
                    }
                    let symbol = made.filter(|_| proposed).and_then(|m| missed.proposal(m));
                    if let Some(symbol) = symbol.as_ref().filter(|_| gnu && always) {
                        let rows = if listed { &mut unlisted } else { &mut not_asked };
                        rows.insert((key, role, symbol.clone()));
                    }
                    symbol
                }
            };
            if let Some(symbol) = symbol {
                if always {
                    members.insert((d, key));
                }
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
    let without_row = [(NOT_ASKED, not_asked), (UNLISTED, unlisted)]
        .map(|(name, rows)| (name, rows.len() as u64));
    let mut counters = counters(always, rows.len() as u64 - always, without_row, &missed);
    counters.extend(given(w));
    let named = rows.iter().map(|s| s.row.symbol.as_slice()).collect();
    let owners = owners::owners(w, &list, &mut touch, &members, &named);
    (rows, counters, owners)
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

    /// Whether a rule can move `unit`.
    fn moves(&mut self, unit: DeclId) -> bool {
        self.rules.rules().iter().any(|r| r.kind != KeyKind::Namespace) || self.inside(unit)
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

/// The counter of the names for g++ that are of a class and that a rule
/// touches: the front end's list does not compute these
/// (`spec/landed/migrate/WP-852.md` §5).
pub const NOT_ASKED: &str = "digest.symbols.proposed.not_asked";

/// The same of the names that the list was asked for and has none for: they are
/// proposed without a row of it.
pub const UNLISTED: &str = "digest.symbols.proposed.without_row";

/// The counter of the declarations with a name of the assembler (`asm`) that are of
/// no function, those without a row too: such an object can be called like the name
/// of a type (`spec/landed/migrate/WP-915.md`).
pub const GIVEN_OBJECTS: &str = "digest.symbols.given_objects";
/// The counter of the `asm` declarations and statements whose text has
/// [`TYPE_NAME`]: such a text can define an object of this name.
pub const GIVEN_TEXTS: &str = "digest.symbols.given_texts";
/// What the symbol of the name of a type begins with.
const TYPE_NAME: &[u8] = b"_ZTS";

/// What the program names itself, of which there is some: also what has no row, as a
/// static local.
fn given(w: &Walk<'_>) -> impl Iterator<Item = Counter> {
    let counts = [(GIVEN_OBJECTS, given_objects(w.ast)), (GIVEN_TEXTS, given_texts(w.ast))];
    let some = counts.into_iter().filter(|(_, n)| *n > 0);
    some.map(|(name, value)| Counter { name: name.to_owned(), value })
}

/// See [`GIVEN_OBJECTS`].
fn given_objects(ast: &Ast) -> u64 {
    let of_function = |d| {
        ast.decls.function(d).is_some() || ast.decls.get(d).kind() == DeclKind::FunctionTemplate
    };
    let given = |d| asm_label(ast, d).is_some() && !of_function(d);
    ast.decls.ids().filter(|&d| given(d) || can_be_given(ast, d)).count() as u64
}

/// Whether `d` can be a text with a name of the assembler that the front end does not
/// record: a specialization of a variable template that the program writes. One with
/// an arithmetic type, as the library has many, is no text.
fn can_be_given(ast: &Ast, d: DeclId) -> bool {
    let decl = ast.decls.get(d);
    let variable = matches!(
        decl.kind(),
        DeclKind::Var
            | DeclKind::VarTemplateSpecialization
            | DeclKind::VarTemplatePartialSpecialization
    );
    let explicit =
        |d| ast.spec_info(d).is_some_and(|(_, s)| s.kind == SpecKind::ExplicitSpecialization);
    variable
        && (ast.partial_spec_info(d).is_some() || explicit(d))
        && !decl.ty().is_some_and(|q| ast.types.is_arithmetic(q))
}

/// See [`GIVEN_TEXTS`]. What is no literal can be any text.
fn given_texts(ast: &Ast) -> u64 {
    let names = |l| ast.strings.get(l).1.windows(TYPE_NAME.len()).any(|w| w == TYPE_NAME);
    let declared = ast.decls.ids().filter_map(|d| ast.file_scope_asm_string(d));
    let declared = declared.filter(|&e| {
        ast.exprs.get(e).kind() != ExprKind::StringLiteral || names(ast.exprs.string_lit(e))
    });
    let statements = 1..=u32::try_from(ast.stmts.len()).unwrap_or(u32::MAX);
    let statements = statements.map(StmtId::new).filter(|&s| {
        ast.stmts.get(s).kind() == StmtKind::GCCAsmStmt && names(ast.stmts.asm_data(s).string)
    });
    declared.count() as u64 + statements.count() as u64
}

fn counters(
    rows: u64,
    untouched: u64,
    proposed: [(&str, u64); 2],
    missed: &Missed,
) -> Vec<Counter> {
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
        .chain(proposed.map(|(name, n)| (name.to_owned(), n)))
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
