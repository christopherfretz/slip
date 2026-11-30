//! `Output::names`: each unit's entity as a person would write it
//! (`verify.md` §6 `name`). For messages and the pair tests only: never
//! hashed.
//!
//! The forms (every one is a row of `spec/verify.md` §6.1):
//!
//! - a qualified name (`ns::C::m`, `(anonymous namespace)::x`), with a
//!   specialisation's arguments (`ns::S<int>`), a null pointer argument
//!   of a type other than `std::nullptr_t` as `(T)nullptr`;
//! - a function with its parameter types, as Kiln prints canonical types
//!   (`ns::f(int, char *)`), `this ` before an explicit object parameter,
//!   and ` const`, ` volatile`, ` &`, ` &&` after them for a method's
//!   qualifiers, then ` requires ` and a trailing requires-clause; a
//!   deduction guide likewise;
//! - a function template with its head and, but for a constructor, a
//!   destructor and a conversion function, its return type before the
//!   name (`template <class, int> void ns::f(type-parameter-0-0)`): both
//!   are in its key (digest-kinds §3.3);
//! - an unnamed class or enumeration as the name that keys it (digest
//!   §3.3): `(anonymous struct for P)`, `(anonymous enum 1)` for the
//!   second of its scope named by ordinal; its members under that name;
//! - a name-independent member with its ordinal, `S::_ (name-independent 1)`;
//! - an unnamed bit-field as `(unnamed N)`, the unnamed object of an
//!   anonymous class as `(object of (anonymous union 0))`;
//! - the variable of a structured binding declaration as its bindings,
//!   `[a, b]` (its key is named by `a` alone), and the holding variable of a tuple-like binding `a` as
//!   `a (holding variable)`;
//! - a using-declaration as `<using Q::n>` and a using-shadow as
//!   `<shadow T>` (`T` the name of its target), under their scope;
//! - a friend function keyed in the class that befriends it (digest-kinds
//!   §3.3 `function`) as `A<int>::friend k(int)`;
//! - a content-keyed unit as its scope and `<kind>`, with what it names
//!   for a friend (`<friend C>`), a using-directive and a using-enum
//!   (`ns::<using_directive n>`);
//! - a resolved unit as its owner's name and `::<property>`, with its
//!   discriminator after a space (`S::<key_function>`,
//!   `f(int)::<default_immediates 0>`); a `default_argument` unit as its
//!   function's or field's name and `::<default_argument n>`
//!   (`X<int>::f(int)::<default_argument 0>`), before the property of a
//!   resolved unit of it;
//! - under a local type, the type as its key, its owner's name and
//!   `local(n)` (`mk()::local(0)::operator()<int>(int) const`, `?` for a
//!   number not known; `spec/landed/digest/WP-040.md`);
//! - the order unit as `<order>`.

use std::collections::BTreeMap;

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::RawId;
use slip_kiln::kiln::ast::consts::{
    ConstValue, IntBits, PrintEnv, PrintOptions as ValueOptions, PrintStyle, PtrBase, Scalar,
    Shape, union_path_member,
};
use slip_kiln::kiln::ast::decl::{DeclKind, FriendTarget, NamespaceData, VarStorage};
use slip_kiln::kiln::ast::dump::AstNames;
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::ids::{ArgListId, ConstValueId, ExprId, QualType, ReflectionId};
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::templates::TtpKind;
use slip_kiln::kiln::ast::types::{BuiltinType, ExcSpec, Quals, RefQual, TypeNames, TypeView};
use slip_kiln::kiln::ast::types::{
    PrintOptions, print_type, write_arg_list_scoped, write_nns, write_template_arg,
};
use slip_kiln::kiln::source::symbol::Symbol;
use slip_model::Digest;
use slip_model::keys::KeyKind;

use crate::keys::{Role, info};
use crate::units::Written;
use crate::walk::Walk;

/// How deep a name nests unnamed classes or friends before it stops
/// (an AST is far shallower).
const DEPTH: u32 = 64;

/// Every unit's name, sorted by key (and by name for units sharing one).
pub(crate) fn names(w: &Walk<'_>, written: &[Written]) -> Vec<(Digest, String)> {
    let n = Names::new(w);
    let mut out: Vec<(Digest, String)> = written
        .iter()
        .map(|u| {
            let name = match u.entity {
                Some(e) => {
                    // An operand unit is named as its parent, by the
                    // parent's kind.
                    let kind = u.operands.unwrap_or(u.kind);
                    let mut name = n.unit(u.read.unwrap_or(e), e, kind);
                    if let Some(i) = u.default_argument() {
                        name.push_str("::<default_argument ");
                        name.push_str(&i.to_string());
                        name.push('>');
                    }
                    if let Some(view) = u.view {
                        // A namespace's unit in another view (WP-140 review
                        // F4, WP-144 §3(b)): the name its key denotes, and
                        // whose part it is (`moved` for a staying namespace's
                        // mapped view, `owned` / `dependency's` otherwise).
                        let part = if view {
                            if u.stays { "moved" } else { "owned" }
                        } else {
                            "dependency's"
                        };
                        name = match u.denotes() {
                            Some(d) => format!("{d} (the {part} part of {name})"),
                            None => format!("{name} (the {part} part)"),
                        };
                    }
                    // The part a using-directive names (WP-141).
                    crate::ns_refs::part_name(w, u, &mut name);
                    if let Some(r) = u.resolved() {
                        name.push_str("::<");
                        name.push_str(r.property.word());
                        if let Some(i) = r.disc {
                            name.push(' ');
                            name.push_str(&i.to_string());
                        }
                        name.push('>');
                    }
                    if u.operands.is_some() {
                        name.push_str("::<operands>");
                    }
                    name
                }
                // `<order>`'s operand unit (WP-156 fix round 3, L0, L5, L6).
                None if u.operands.is_some() => "<order>::<operands>".to_owned(),
                None => "<order>".to_owned(),
            };
            (u.key, name)
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The display name of one unit entity `e` of `kind` (for tests).
#[cfg(test)]
pub(crate) fn unit_name(w: &Walk<'_>, e: DeclId, kind: KeyKind) -> String {
    Names::new(w).unit(e, e, kind)
}

/// The name of the entity `e` (a declaration that is its entity, as
/// `Walk::entity` gives it) for a person: the host's `display_string_of`
/// (`spec/api.md` §6.3 rule 2, `docs/wp/WP-083.md`). Never hashed. It is
/// the qualified form without what needs the walk: `Output::names` adds
/// a function template's head and return type, the names of unnamed
/// classes and the content-keyed forms (`spec/verify.md` §6.1). An entity Kiln prints without a
/// name ends in `(unnamed)` here, since the ordinal of digest §3.3 is the
/// walk's.
pub fn display_name(ast: &Ast, e: DeclId) -> String {
    let kind = match info(ast.decls.get(e).kind()).role {
        Role::Entity(k) | Role::Content(k) => k,
        // Any kind other than `FunctionTemplate` names it the same way:
        // `entity_name` reads `kind` only to tell a function template.
        _ => KeyKind::Variable,
    };
    let mut name = entity_name(ast, e, kind);
    if name.is_empty() || name.ends_with("::") {
        name.push_str("(unnamed)");
    }
    name
}

/// The name of entity `e` of key kind `kind`, read from `e`: the
/// qualified form, without what needs the walk (the names of unnamed
/// classes).
pub(crate) fn entity_name(ast: &Ast, e: DeclId, kind: KeyKind) -> String {
    let mut out = String::new();
    let printer = TypedNull::plain(ast);
    printer.write_qualified_decl(e, &mut out);
    spec_args(ast, &printer, e, &mut out);
    if kind != KeyKind::FunctionTemplate && info(ast.decls.get(e).kind()).function {
        function_suffix(ast, &printer, e, &mut out);
    }
    out
}

/// What naming needs besides the AST: the walk (how unnamed classes and
/// friends are keyed) and the holding variables of tuple-like bindings.
pub(crate) struct Names<'n, 'w> {
    w: &'n Walk<'w>,
    ast: &'n Ast,
    kiln: AstNames<'n>,
    /// Holding variable to its binding.
    holding: BTreeMap<DeclId, DeclId>,
}

impl<'n, 'w> Names<'n, 'w> {
    pub(crate) fn new(w: &'n Walk<'w>) -> Self {
        let ast = w.ast;
        let holding = ast.decls.cold.binding_var.iter().map(|(b, &h)| (h, b)).collect();
        Names { w, ast, kiln: scoped_names(ast), holding }
    }

    /// The name of the unit of entity `e`, read from declaration `d`.
    pub(crate) fn unit(&self, d: DeclId, e: DeclId, kind: KeyKind) -> String {
        let ast = self.ast;
        let mut out = String::new();
        let n = ast.decls.get(d);
        match info(n.kind()).role {
            Role::Content(_) => {
                self.scope(d, &mut out, 0);
                out.push('<');
                out.push_str(content_word(kind));
                self.content_object(d, &mut out);
                out.push('>');
                return out;
            }
            Role::Entity(_)
            | Role::Nothing
            | Role::Transparent
            | Role::Root
            | Role::Local
            | Role::InParent
            | Role::Unsupported(_) => {}
        }
        match kind {
            KeyKind::UsingDeclaration => {
                self.scope(d, &mut out, 0);
                out.push_str("<using ");
                let mut q = String::new();
                if let Some(nns) = ast.using_qualifier(d) {
                    write_nns(&ast.types, ast, nns, &mut q);
                }
                out.push_str(&q);
                // An inheriting constructor's name is the derived class's
                // constructor in Kiln: written as `B::B`, the qualifier's
                // last name.
                if let DeclNameView::Constructor(_) = ast.names.view(n.name()) {
                    let last = q.trim_end_matches("::").rsplit("::").next().unwrap_or_default();
                    out.push_str(last.split('<').next().unwrap_or_default());
                } else {
                    self.kiln.write_name(d, &mut out);
                }
                out.push('>');
                return out;
            }
            KeyKind::UsingShadow => {
                self.scope(d, &mut out, 0);
                out.push_str("<shadow ");
                match ast.using_target(d) {
                    Some(t) => out.push_str(&self.plain(t)),
                    None => self.kiln.write_name(d, &mut out),
                }
                out.push('>');
                return out;
            }
            KeyKind::Decomposition => {
                self.scope(d, &mut out, 0);
                self.kiln.write_diag_name(d, &mut out);
                return out;
            }
            KeyKind::FunctionTemplate => {
                if let Some(class) = self.w.friend_class(e) {
                    out.push_str(&self.unit(class, self.w.entity(class), KeyKind::Class));
                    out.push_str("::friend ");
                }
                self.function_template(d, &mut out);
                return out;
            }
            KeyKind::Function => {
                if let Some(class) = self.w.friend_class(e) {
                    out.push_str(&self.unit(class, self.w.entity(class), KeyKind::Class));
                    out.push_str("::friend ");
                }
            }
            KeyKind::PartialSpecialisation => {
                // The head is in the key (digest-kinds §3.3); what the
                // arguments do not show of it is its constraints.
                if let Some((_, pi)) = ast.partial_spec_info(d)
                    && self.constrained(pi.params)
                {
                    self.head(pi.params, &mut out, 0);
                    out.push(' ');
                }
            }
            _ => {}
        }
        self.qualified(d, &mut out, 0);
        spec_args(ast, &self.printer(), d, &mut out);
        self.suffix(d, e, kind, &mut out);
        out
    }

    /// Whether head `l` has a requires-clause or a constrained parameter.
    fn constrained(&self, l: slip_kiln::kiln::ast::TemplateParamListId) -> bool {
        let ast = self.ast;
        let list = ast.templates.param_list(l);
        list.requires.is_some()
            || ast
                .lists
                .iter::<DeclId>(list.params)
                .any(|p| ast.template_parm(p).is_some_and(|x| x.constraint.is_some()))
    }

    /// What follows the qualified name of the unit of entity `e`, read from
    /// declaration `d`: the parameters, and the marks that tell apart units
    /// that would otherwise share a name.
    fn suffix(&self, d: DeclId, e: DeclId, kind: KeyKind, out: &mut String) {
        let ast = self.ast;
        let node = ast.decls.get(d);
        let kind_of = node.kind();
        if info(kind_of).function || kind_of == DeclKind::CXXDeductionGuide {
            function_suffix(ast, &self.printer(), d, out);
        }
        if self.holding.contains_key(&e) || self.holding.contains_key(&d) {
            out.push_str(" (holding variable)");
        }
        // Two name-independent members of one name: their ordinal, as in
        // the key (`keys.rs` `name_independent_ordinal`).
        if kind == KeyKind::Field
            && node.misc().name_independent()
            && let Some(ordinal) = self.w.name_independent_ordinal(d)
        {
            out.push_str(" (name-independent ");
            out.push_str(&ordinal.to_string());
            out.push(')');
        }
        // An unnamed field or variable: the object of an anonymous class,
        // named by it, or a bit-field, by its ordinal (digest §3.3).
        if out.is_empty() || out.ends_with("::") {
            let anonymous = node.ty().and_then(|q| ast.types.as_record(ast.types.canonical(q)));
            match (anonymous, self.w.ordinal_of.get(&e)) {
                (Some(r), _) if self.is_unnamed_tag(r) => {
                    out.push_str("(object of ");
                    self.unnamed_tag(r, out);
                    out.push(')');
                }
                (_, Some(i)) => {
                    out.push_str("(unnamed ");
                    out.push_str(&i.to_string());
                    out.push(')');
                }
                (_, None) => out.push_str("(unnamed)"),
            }
        }
    }

    /// The name of an entity a unit refers to (a using-shadow's target,
    /// what a friend names): qualified, with its arguments and a
    /// function's signature.
    fn plain(&self, d: DeclId) -> String {
        let ast = self.ast;
        let mut out = String::new();
        if ast.decls.get(d).kind() == DeclKind::FunctionTemplate {
            self.function_template(d, &mut out);
            return out;
        }
        self.qualified(d, &mut out, 0);
        spec_args(ast, &self.printer(), d, &mut out);
        let k = ast.decls.get(d).kind();
        if info(k).function || k == DeclKind::CXXDeductionGuide {
            function_suffix(ast, &self.printer(), d, &mut out);
        }
        out
    }

    /// What a content-keyed unit names, after its word: ` <target>` for
    /// a friend, a using-directive and a using-enum.
    fn content_object(&self, d: DeclId, out: &mut String) {
        let ast = self.ast;
        let k = ast.decls.get(d).kind();
        if k == DeclKind::Friend {
            out.push(' ');
            match slip_kiln::written::friend_target(ast, d) {
                FriendTarget::Decl(x) => out.push_str(&self.plain(x)),
                FriendTarget::Type { ty, owned_tag: _ } => {
                    out.push_str(&print_type(&ast.types, ast, ty, PrintOptions::CANONICAL));
                }
            }
        } else if (k == DeclKind::UsingDirective || k == DeclKind::UsingEnum)
            && let Some(t) = ast.using_target(d)
        {
            out.push(' ');
            out.push_str(&self.plain(t));
        }
    }

    /// `template <…> R name(params)` of function template `t`.
    fn function_template(&self, t: DeclId, out: &mut String) {
        let ast = self.ast;
        let Some(i) = ast.template_info(t).copied() else {
            self.qualified(t, out, 0);
            return;
        };
        self.head(i.params, out, 0);
        out.push(' ');
        let f = i.pattern.unwrap_or(t);
        let shows_return = !matches!(
            ast.decls.get(f).kind(),
            DeclKind::CXXConstructor | DeclKind::CXXDestructor | DeclKind::CXXConversion
        );
        if shows_return
            && let Some(q) = ast.decls.get(f).ty()
            && let Some(p) = ast.types.proto(q)
        {
            out.push_str(&print_type(
                &ast.types,
                &self.printer(),
                p.ret(),
                PrintOptions::CANONICAL,
            ));
            out.push(' ');
        }
        self.qualified(t, out, 0);
        function_suffix(ast, &self.printer(), f, out);
    }

    /// `template <class, int, template <class> class>`: a template head
    /// by the kinds of its parameters (their names are not the entity's).
    fn head(&self, l: slip_kiln::kiln::ast::TemplateParamListId, out: &mut String, depth: u32) {
        let ast = self.ast;
        out.push_str("template <");
        let list = ast.templates.param_list(l);
        for (k, p) in ast.lists.iter::<DeclId>(list.params).enumerate() {
            if k > 0 {
                out.push_str(", ");
            }
            let parm = ast.template_parm(p).copied();
            let k = ast.decls.get(p).kind();
            if k == DeclKind::NonTypeTemplateParm {
                match ast.decls.get(p).ty() {
                    Some(q) => {
                        out.push_str(&print_type(
                            &ast.types,
                            &self.printer(),
                            q,
                            PrintOptions::CANONICAL,
                        ));
                    }
                    None => out.push_str("auto"),
                }
            } else if k == DeclKind::TemplateTemplateParm {
                match parm.and_then(|x| x.params) {
                    Some(inner) if depth < DEPTH => self.head(inner, out, depth + 1),
                    Some(_) | None => out.push_str("template <>"),
                }
                out.push_str(match parm.map(|x| x.ttp_kind) {
                    Some(TtpKind::Variable) => " auto",
                    Some(TtpKind::Concept) => " concept",
                    Some(TtpKind::Type) | None => " class",
                });
            } else if let Some(c) = parm.and_then(|x| x.constraint) {
                self.type_constraint(c, out);
            } else {
                out.push_str("class");
            }
            if parm.is_some_and(|x| x.pack) {
                out.push_str("...");
            }
        }
        out.push('>');
        if let Some(r) = list.requires {
            out.push_str(" requires ");
            ast.write_expr(r, out);
        }
    }

    /// A type parameter's type-constraint, from its immediately-declared
    /// constraint `C<T, A...>` (a fold `(C<T> && ...)` for a pack): the
    /// concept and the arguments after the first, `C`, `C<int>`, as it is
    /// written in place of `class`. Anything else is written as Kiln
    /// writes the expression.
    fn type_constraint(&self, c: ExprId, out: &mut String) {
        let ast = self.ast;
        let mut x = ast.exprs.get(c);
        if x.kind() == ExprKind::CXXFoldExpr
            && let Some(inner) = ExprId::from_raw(x.a())
        {
            x = ast.exprs.get(inner);
        }
        let concept =
            DeclId::from_raw(x.a()).filter(|_| x.kind() == ExprKind::ConceptSpecializationExpr);
        let Some(concept) = concept else {
            ast.write_expr(c, out);
            return;
        };
        self.qualified(concept, out, 0);
        let Some(args) = ArgListId::from_raw(x.b()) else { return };
        let all = ast.types.args(args);
        if all.len() > 1 {
            out.push('<');
            for (i, a) in all.iter().skip(1).enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_template_arg(&ast.types, &self.printer(), *a, out);
            }
            out.push('>');
        }
    }

    /// The argument printer of the walk's names: an entity inside an
    /// argument or a parameter type is named as [`Self::qualified`]
    /// names it (inline namespaces, unnamed classes by their keys).
    fn printer(&self) -> TypedNull<'_> {
        TypedNull { ast: self.ast, walk: Some(self), depth: 0 }
    }

    /// The qualified name of `d` (without its own arguments): its scopes
    /// ([`Self::scope`]) and its own name, an unnamed class or
    /// enumeration named as its key names it (digest §3.3).
    fn qualified(&self, d: DeclId, out: &mut String, depth: u32) {
        if depth >= DEPTH {
            self.kiln.write_qualified_spec_name(d, out);
            return;
        }
        let mut kiln = String::new();
        self.kiln.write_qualified_spec_name(d, &mut kiln);
        if let Some(rest) = self.local_scope(d, &kiln) {
            out.push_str(&rest);
            return;
        }
        self.scope(d, out, depth);
        self.component(d, out);
    }

    /// One component of a qualified name: an unnamed class or
    /// enumeration as its key names it, anything else as Kiln names it in
    /// a scope (`write_component`: `(anonymous namespace)`, a closure).
    fn component(&self, d: DeclId, out: &mut String) {
        if self.is_unnamed_tag(d) {
            self.unnamed_tag(d, out);
            return;
        }
        let mut full = String::new();
        self.kiln.write_qualified_name(d, &mut full);
        let mut prefix = String::new();
        self.kiln.write_scope_prefix(d, false, &mut prefix);
        out.push_str(full.strip_prefix(prefix.as_str()).unwrap_or(&full));
    }

    /// The scope of `d` followed by `::` (empty at the top level and in a
    /// function, as Kiln's `write_scope_prefix`): every enclosing
    /// namespace, an inline one too (`spec/verify.md` §6.1:
    /// `legacy::v2::Mine`), every class with its arguments as
    /// [`spec_args`] prints them; a linkage specification, an `export`
    /// and an unscoped enumeration are no scope.
    fn scope(&self, d: DeclId, out: &mut String, depth: u32) {
        let ast = self.ast;
        let Some(ctx) = ast.decls.get(d).ctx() else { return };
        if ast.decls.get(ctx).kind().is_function() {
            return;
        }
        if depth < DEPTH && self.local_type_around(d).is_some() {
            let mut kiln = String::new();
            self.kiln.write_qualified_spec_name(ctx, &mut kiln);
            if let Some(rest) = self.local_scope(ctx, &kiln) {
                out.push_str(&rest);
                out.push_str("::");
                return;
            }
        }
        self.chain(ctx, out, depth + 1);
    }

    /// `ctx` and its parents, each followed by `::` (Kiln's
    /// `write_scope_chain`, but for inline namespaces and unnamed classes).
    fn chain(&self, ctx: DeclId, out: &mut String, depth: u32) {
        let ast = self.ast;
        let n = ast.decls.get(ctx);
        let kind = n.kind();
        if kind == DeclKind::TranslationUnit {
            return;
        }
        if depth >= DEPTH {
            out.push_str("...::");
            return;
        }
        if let Some(parent) = n.ctx() {
            self.chain(parent, out, depth + 1);
        }
        let skip = match kind {
            DeclKind::LinkageSpec | DeclKind::Export => true,
            DeclKind::Enum => ast.is_transparent(ctx),
            _ => false,
        };
        if skip {
            return;
        }
        self.component(ctx, out);
        if !self.is_unnamed_tag(ctx) {
            spec_args(ast, &self.printer(), ctx, out);
        }
        out.push_str("::");
    }

    /// The nearest local type around `d` (digest §4.3), through the
    /// classes nested in it; `None` outside one.
    fn local_type_around(&self, d: DeclId) -> Option<DeclId> {
        let ast = self.ast;
        let mut c = ast.decls.get(d).ctx();
        for _ in 0..DEPTH {
            let x = c?;
            if crate::local::is_local_type(self.w, x) {
                return Some(x);
            }
            if !self.w.is_local(x) {
                return None;
            }
            c = ast.decls.get(x).ctx();
        }
        None
    }

    /// `kiln`, Kiln's qualified name of `d`, with the scope it prints for
    /// the nearest local type around `d` replaced by that type's key: its
    /// owner's name and `local(n)` (`?` for a number not known), then the
    /// classes between it and `d` and `d`'s own component as Kiln prints
    /// them. `None` outside a local type.
    #[allow(
        clippy::many_single_char_names,
        reason = "the names of digest-kinds: s stream, d declaration, e entity, n number, o owner, t type"
    )]
    fn local_scope(&self, d: DeclId, kiln: &str) -> Option<String> {
        let ast = self.ast;
        let t = self.local_type_around(d)?;
        // Kiln prints a closure as `(lambda)` in a component, as
        // `(anonymous class)` in a scope: cut at the scope it prints for
        // `d`'s nearest local type, whatever it calls it.
        let mut scope_of_d = String::new();
        self.kiln.write_scope_prefix(d, true, &mut scope_of_d);
        let rest = kiln.strip_prefix(&scope_of_d)?;
        let mut inner = String::new();
        let mut x = ast.decls.get(d).ctx();
        while let Some(c) = x {
            if c == t {
                break;
            }
            let mut one = String::new();
            self.kiln.write_name(c, &mut one);
            inner = format!("{one}::{inner}");
            x = ast.decls.get(c).ctx();
        }
        let (owner, n) = match crate::local::known_number(self.w, t) {
            Some((o, n)) => (o, n.to_string()),
            None => (crate::local::owner(self.w, t)?, "?".to_owned()),
        };
        let kind = match info(ast.decls.get(owner).kind()).role {
            Role::Entity(k) | Role::Content(k) => k,
            Role::Nothing
            | Role::Transparent
            | Role::Root
            | Role::Local
            | Role::InParent
            | Role::Unsupported(_) => KeyKind::Function,
        };
        let owner_name = self.unit(owner, self.w.entity(owner), kind);
        Some(format!("{owner_name}::local({n})::{inner}{rest}"))
    }

    /// `d` is a class or enumeration without a name of its own.
    fn is_unnamed_tag(&self, d: DeclId) -> bool {
        let ast = self.ast;
        let k = ast.decls.get(d).kind();
        matches!(k, DeclKind::CXXRecord | DeclKind::Enum)
            && ast.decls.get(d).name().is_empty()
            && ast.decls.record(d).is_none_or(|r| r.lambda.is_none())
    }

    /// `(anonymous struct for P)`, `(anonymous enum 1)`: unnamed tag `d`
    /// by the rule of digest §3.3 its key follows.
    fn unnamed_tag(&self, d: DeclId, out: &mut String) {
        let ast = self.ast;
        let e = self.w.entity(d);
        out.push_str("(anonymous ");
        out.push_str(match ast.decls.record(e) {
            Some(r) => r.tag.keyword(),
            None => "enum",
        });
        if let Some(by) = self.w.unnamed_tag_by(e) {
            out.push_str(" for ");
            self.kiln.write_name(by, out);
        } else if let Some(i) = self.w.ordinal_of.get(&e) {
            out.push(' ');
            out.push_str(&i.to_string());
        }
        out.push(')');
    }
}

/// Kiln's names with the arguments of a specialisation in a scope printed
/// scoped (`legacy::store<legacy::Mine>::m`), as [`spec_args`] prints a
/// specialisation's own: two entities whose arguments differ only in a
/// namespace have two names.
fn scoped_names(ast: &Ast) -> AstNames<'_> {
    let mut names = AstNames::new(ast);
    names.scoped_spec_args = true;
    names
}

/// A specialisation's arguments, or a partial specialisation's pattern,
/// every name in them qualified (`legacy::store<legacy::Mine>`, Kiln's
/// `write_arg_list_scoped`): two specialisations whose arguments differ
/// only in a namespace have two names.
fn spec_args(ast: &Ast, names: &TypedNull<'_>, d: DeclId, out: &mut String) {
    if let Some((_, si)) = ast.spec_info(d) {
        write_arg_list_scoped(&ast.types, names, ast.types.canonical_args(si.args), out);
    } else if let Some((_, pi)) = ast.partial_spec_info(d) {
        write_arg_list_scoped(&ast.types, names, pi.canonical, out);
    }
}

/// The AST's names, except that:
///
/// - a null pointer argument whose type is not `std::nullptr_t` prints with
///   it (`(int *)nullptr`): Kiln's argument printer writes every null
///   pointer `nullptr`, and two such arguments of different types are
///   different specialisations (`N<nullptr>` against `N<(int *)nullptr>`);
/// - a non-type template argument value naming a function, a variable
///   template specialisation, a member pointer (including any non-empty
///   base conversion path) or a template parameter object prints the
///   referent's full identity — qualified name, specialisation arguments,
///   function signature (with return type for function template
///   specialisations), and `noexcept` when canonical — recursively through
///   class-type NTTP aggregates (WP-212);
/// - with the walk's names (`walk`), an entity an argument or a type names
///   is written as [`Names::qualified`] writes it: an inline namespace and
///   an unnamed class's key are in it (`spec/verify.md` §6.1).
struct TypedNull<'a> {
    ast: &'a Ast,
    walk: Option<&'a dyn Qualify>,
    depth: u32,
}

/// How the walk's names qualify an entity ([`Names::qualified`]).
trait Qualify {
    fn qualify(&self, d: DeclId, out: &mut String);
}

impl Qualify for Names<'_, '_> {
    fn qualify(&self, d: DeclId, out: &mut String) {
        self.qualified(d, out, 0);
    }
}

impl<'a> TypedNull<'a> {
    /// The AST's names alone.
    fn plain(ast: &'a Ast) -> Self {
        TypedNull { ast, walk: None, depth: 0 }
    }

    fn deeper(&self) -> Self {
        TypedNull { ast: self.ast, walk: self.walk, depth: self.depth.saturating_add(1) }
    }

    /// Writes `d`'s qualified name (without `d`'s own template arguments or
    /// function suffix), using `walk` when present and walking enclosing
    /// specialisations through `self` otherwise so scope arguments also
    /// print their referents.
    fn write_qualified_decl(&self, d: DeclId, out: &mut String) {
        if let Some(q) = self.walk {
            q.qualify(d, out);
            return;
        }
        let ast = self.ast;
        let kiln = scoped_names(ast);
        if self.depth >= DEPTH {
            kiln.write_qualified_spec_name(d, out);
            return;
        }
        if let Some(ctx) = ast.decls.get(d).ctx()
            && !ast.decls.get(ctx).kind().is_function()
        {
            self.write_plain_chain(ctx, &kiln, out, self.depth + 1);
        }
        let mut full = String::new();
        kiln.write_qualified_name(d, &mut full);
        let mut prefix = String::new();
        kiln.write_scope_prefix(d, false, &mut prefix);
        out.push_str(full.strip_prefix(prefix.as_str()).unwrap_or(&full));
    }

    fn write_plain_chain(&self, ctx: DeclId, kiln: &AstNames<'_>, out: &mut String, depth: u32) {
        let ast = self.ast;
        let n = ast.decls.get(ctx);
        let kind = n.kind();
        if kind == DeclKind::TranslationUnit {
            return;
        }
        if depth >= DEPTH {
            out.push_str("...::");
            return;
        }
        if let Some(parent) = n.ctx() {
            self.write_plain_chain(parent, kiln, out, depth + 1);
        }
        let skip = match kind {
            DeclKind::LinkageSpec | DeclKind::Export => true,
            DeclKind::Namespace => ast.decls.namespace(ctx).is_some_and(NamespaceData::is_inline),
            DeclKind::Enum => ast.is_transparent(ctx),
            _ => false,
        };
        if skip {
            return;
        }
        let mut full = String::new();
        kiln.write_qualified_name(ctx, &mut full);
        let mut prefix = String::new();
        kiln.write_scope_prefix(ctx, false, &mut prefix);
        out.push_str(full.strip_prefix(prefix.as_str()).unwrap_or(&full));
        let deeper = TypedNull { ast, walk: None, depth };
        spec_args(ast, &deeper, ctx, out);
        if kind.is_function() {
            function_params(ast, &deeper, ctx, out);
        }
        out.push_str("::");
    }

    /// Writes `value` as a typed null pointer, if it is one whose type is
    /// not `std::nullptr_t`.
    fn typed_null(&self, value: ConstValueId, out: &mut String) -> bool {
        let ast = self.ast;
        let Some(Scalar::Null { ty, kind: _ }) = ast.consts.scalar(value) else { return false };
        let c = ast.types.canonical(ty);
        if let TypeView::Builtin(BuiltinType::NullPtr) = ast.types.view(c.ty()) {
            return false;
        }
        out.push('(');
        out.push_str(&print_type(&ast.types, self, c, PrintOptions::CANONICAL));
        out.push_str(")nullptr");
        true
    }

    /// Writes a non-empty base-class conversion path on a member pointer.
    fn write_member_path(&self, path: &[DeclId], out: &mut String) {
        out.push_str(" via ");
        for (i, &c) in path.iter().enumerate() {
            if i > 0 {
                out.push_str(" -> ");
            }
            self.write_decl_name(c, true, out);
        }
    }

    /// Writes `(T)` for canonical type `ty`.
    fn write_cast(&self, ty: QualType, out: &mut String) {
        let c = self.ast.types.canonical(ty);
        out.push('(');
        out.push_str(&print_type(&self.ast.types, self, c, PrintOptions::CANONICAL));
        out.push(')');
    }

    /// Whether a `Scalar::MemberPtr` value's canonical type differs from the
    /// natural member-pointer type of `member` (after any base-class conversion
    /// `path`): e.g. `noexcept` stripped, cv-qualification added, or a base-to-
    /// derived conversion with an empty `path`.
    fn needs_member_ptr_cast(&self, ty: QualType, member: DeclId, path: &[DeclId]) -> bool {
        let ast = self.ast;
        let c_ty = ast.types.canonical(ty);
        let TypeView::MemberPointer { class, pointee } = ast.types.view(c_ty.ty()) else {
            return false;
        };
        let member = ast.first(ast.strip_shadow(member));
        let expected_class = path.last().copied().or_else(|| ast.decls.get(member).ctx());
        let expected_pointee = ast.decls.get(member).ty().map(|q| ast.types.canonical(q));
        let actual_class =
            ast.types.as_record(ast.types.canonical(QualType::unqual(class))).map(|d| ast.first(d));
        let expected_class = expected_class.map(|d| ast.first(d));
        let actual_pointee = ast.types.canonical(pointee);
        actual_class != expected_class || Some(actual_pointee) != expected_pointee
    }

    /// Mirrors Kiln's `consts::print` designator walk to determine whether
    /// Kiln's printed form uniquely carries the pointer's canonical pointee
    /// type and base-subobject identity.
    #[allow(clippy::too_many_arguments, reason = "recursive designator walk matching Kiln")]
    fn walk_designator(
        &self,
        kiln: &AstNames<'_>,
        mut ty: QualType,
        mut offset: u64,
        mut inh_quals: u8,
        pointee: QualType,
        sel: &[DeclId],
        depth: u32,
        mut ended_unnamed_base: bool,
        nonzero_unnamed_base: bool,
    ) -> Option<DesignatorInfo> {
        let ast = self.ast;
        for _ in depth..256 {
            ty = ast.types.canonical(ty);
            let cur_quals = ast.types.effective_quals(ty).bits() | inh_quals;
            if offset == 0 && kiln.same_unqualified(pointee, ty) {
                let exact_natural =
                    !ended_unnamed_base && ast.types.effective_quals(pointee).bits() == cur_quals;
                return Some(DesignatorInfo {
                    exact_natural,
                    ended_unnamed_base,
                    nonzero_unnamed_base,
                });
            }
            match kiln.shape(ty) {
                Shape::Array { elem, stride, len } if stride != 0 => {
                    let i = offset / stride;
                    if i > len || (i == len && !offset.is_multiple_of(stride)) {
                        return None;
                    }
                    if i == len {
                        let elem = ast.types.canonical(elem);
                        if !kiln.same_unqualified(pointee, elem) {
                            return None;
                        }
                        let elem_quals = ast.types.effective_quals(elem).bits() | cur_quals;
                        let exact_natural = ast.types.effective_quals(pointee).bits() == elem_quals;
                        return Some(DesignatorInfo {
                            exact_natural,
                            ended_unnamed_base: false,
                            nonzero_unnamed_base,
                        });
                    }
                    offset -= i * stride;
                    ty = elem;
                    inh_quals = cur_quals;
                    ended_unnamed_base = false;
                }
                Shape::Record { members, union } => {
                    let first = if union {
                        union_path_member(kiln, &members, offset, Some(pointee), sel)
                    } else {
                        None
                    };
                    let hits = first.into_iter().chain(members.iter().filter(|m| {
                        let at = m.offset_bits / 8;
                        m.bit_width.is_none()
                            && m.offset_bits % 8 == 0
                            && at <= offset
                            && (offset < at + m.size || (offset == at && m.size == 0))
                            && first.is_none_or(|f| f.field != m.field)
                    }));
                    for m in hits {
                        let unnamed_base = m.name.is_empty();
                        let step_nonzero =
                            nonzero_unnamed_base || (unnamed_base && m.offset_bits != 0);
                        let is_mut = m
                            .field
                            .is_some_and(|f| ast.decls.field(f).is_some_and(|fd| fd.is_mutable()));
                        let next_inh =
                            if is_mut { cur_quals & !Quals::CONST.bits() } else { cur_quals };
                        let at = offset - m.offset_bits / 8;
                        if let Some(info) = self.walk_designator(
                            kiln,
                            m.ty,
                            at,
                            next_inh,
                            pointee,
                            sel,
                            depth + 1,
                            unnamed_base,
                            step_nonzero,
                        ) {
                            return Some(info);
                        }
                    }
                    return None;
                }
                _ => return None,
            }
        }
        None
    }

    /// Computes what cast prefix (if any), designated base type (for a `void *`
    /// designating an unnamed base), and non-zero base offset a `Scalar::Pointer`
    /// needs beyond Kiln's `consts.print` output (MF1, MF2).
    fn pointer_disambig(
        &self,
        kiln: &AstNames<'_>,
        ty: QualType,
        base: PtrBase,
        offset: u64,
        designated: Option<QualType>,
        sel: &[DeclId],
    ) -> PointerDisambig {
        let ast = self.ast;
        let c_ty = ast.types.canonical(ty);
        let pointee = match ast.types.view(c_ty.ty()) {
            TypeView::Pointer(p) | TypeView::LValueRef(p) | TypeView::RValueRef(p) => {
                ast.types.canonical(p)
            }
            _ => return PointerDisambig::default(),
        };
        let is_void = matches!(ast.types.view(pointee.ty()), TypeView::Builtin(BuiltinType::Void));
        let root_ty = match base {
            PtrBase::Function(f) => {
                let f = ast.first(ast.strip_shadow(f));
                let fn_ty = ast.decls.get(f).ty().map(|q| ast.types.canonical(q));
                return PointerDisambig {
                    cast_ty: (is_void || Some(pointee) != fn_ty).then_some(c_ty),
                    designated_base: None,
                    nonzero_base_offset: None,
                };
            }
            PtrBase::Decl(d) | PtrBase::Temporary(d) => {
                let d_canon = ast.holding_object_binding(d).unwrap_or(d);
                ast.decls.get(d_canon).ty().or_else(|| kiln.decl_type(d))
            }
            PtrBase::Const(c) => Some(ast.consts.ty(c)),
            PtrBase::TypeInfo(_) => {
                return PointerDisambig {
                    cast_ty: is_void.then_some(c_ty),
                    designated_base: None,
                    nonzero_base_offset: None,
                };
            }
            PtrBase::Absolute => {
                return PointerDisambig {
                    cast_ty: Some(c_ty),
                    designated_base: None,
                    nonzero_base_offset: None,
                };
            }
            PtrBase::StringLit { .. } | PtrBase::Label { .. } | PtrBase::LabelDiff { .. } => {
                return PointerDisambig {
                    cast_ty: is_void.then_some(c_ty),
                    designated_base: None,
                    nonzero_base_offset: None,
                };
            }
        };
        let Some(root_ty) = root_ty else {
            return PointerDisambig {
                cast_ty: is_void.then_some(c_ty),
                designated_base: None,
                nonzero_base_offset: None,
            };
        };
        let walk_pointee = designated.map_or(pointee, |d| ast.types.canonical(d));
        let info =
            self.walk_designator(kiln, root_ty, offset, 0, walk_pointee, sel, 0, false, false);
        let cast_ty =
            if is_void || info.is_none_or(|i| !i.exact_natural) { Some(c_ty) } else { None };
        let designated_base = if is_void && info.is_some_and(|i| i.ended_unnamed_base) {
            designated.map(|d| ast.types.canonical(d))
        } else {
            None
        };
        let nonzero_base_offset =
            if info.is_some_and(|i| i.nonzero_unnamed_base) { Some(offset) } else { None };
        PointerDisambig { cast_ty, designated_base, nonzero_base_offset }
    }

    /// Writes constant value `value`, naming every function, variable
    /// template specialisation, member pointer (with base path), pointer type
    /// cast, one-past-the-end flag, and template parameter object by its
    /// referent (WP-212).
    fn write_const(&self, value: ConstValueId, include_type: bool, out: &mut String) {
        if self.typed_null(value, out) {
            return;
        }
        let ast = self.ast;
        let kiln = scoped_names(ast);
        let printer = ValuePrinter { names: self, kiln: scoped_names(ast) };
        if let Some(Scalar::MemberPtr { ty, member, path, .. }) = ast.consts.scalar(value) {
            if self.needs_member_ptr_cast(ty, member, path) {
                self.write_cast(ty, out);
            }
            out.push('&');
            printer.decl_name(member, out);
            if !path.is_empty() {
                self.write_member_path(path, out);
            }
            return;
        }
        if let Some(Scalar::Pointer { ty, base, offset, designated, past, unions }) =
            ast.consts.scalar(value)
        {
            let sel = ast.consts.union_path(unions);
            let disambig = self.pointer_disambig(&kiln, ty, base, offset, designated, sel);
            if let Some(cast_ty) = disambig.cast_ty {
                self.write_cast(cast_ty, out);
            }
            if let Some(base_ty) = disambig.designated_base {
                out.push('(');
                out.push_str(&print_type(&ast.types, self, base_ty, PrintOptions::CANONICAL));
                out.push_str(" *)");
            }
            let opts =
                ValueOptions { include_type, ..ValueOptions::with_style(PrintStyle::TemplateArg) };
            ast.consts.print(value, &ast.strings, &printer, &opts, out);
            if let Some(off) = disambig.nonzero_base_offset {
                out.push_str(" [offset ");
                out.push_str(&off.to_string());
                out.push(']');
            }
            if past {
                out.push_str(" (past-the-end)");
            }
            return;
        }
        let opts =
            ValueOptions { include_type, ..ValueOptions::with_style(PrintStyle::TemplateArg) };
        ast.consts.print(value, &ast.strings, &printer, &opts, out);
        // Append disambiguating annotations for relocations inside a class-type
        // NTTP aggregate that Kiln's printer omits: member-pointer base
        // conversion paths, one-past-the-end subobject pointers, and unnamed
        // base subobject pointers (designated base / non-zero base offset).
        if let ConstValue::Aggregate(img) = ast.consts.get(value) {
            let mut first = true;
            let mut sep = |out: &mut String, at: u32| {
                if first {
                    out.push_str(" [");
                    first = false;
                } else {
                    out.push_str(", ");
                }
                out.push_str(&at.to_string());
                out.push(':');
            };
            for r in img.relocs {
                match ast.consts.scalar(r.value) {
                    Some(Scalar::MemberPtr { path, .. }) if !path.is_empty() => {
                        sep(out, r.at);
                        self.write_member_path(path, out);
                    }
                    Some(Scalar::Pointer { ty, base, offset, designated, past, unions }) => {
                        let sel = ast.consts.union_path(unions);
                        let disambig =
                            self.pointer_disambig(&kiln, ty, base, offset, designated, sel);
                        if past {
                            sep(out, r.at);
                            out.push_str(" past-the-end");
                        }
                        if let Some(base_ty) = disambig.designated_base {
                            sep(out, r.at);
                            out.push_str(" designated ");
                            out.push_str(&print_type(
                                &ast.types,
                                self,
                                base_ty,
                                PrintOptions::CANONICAL,
                            ));
                        }
                        if let Some(off) = disambig.nonzero_base_offset {
                            sep(out, r.at);
                            out.push_str(" offset ");
                            out.push_str(&off.to_string());
                        }
                    }
                    _ => {}
                }
            }
            if !first {
                out.push(']');
            }
        }
    }
}

/// Outcome of walking a pointer's designator against Kiln's printed form.
#[derive(Clone, Copy)]
struct DesignatorInfo {
    exact_natural: bool,
    ended_unnamed_base: bool,
    nonzero_unnamed_base: bool,
}

/// Extra disambiguation a `Scalar::Pointer` needs beyond Kiln's `consts.print`.
#[derive(Default)]
struct PointerDisambig {
    cast_ty: Option<QualType>,
    designated_base: Option<QualType>,
    nonzero_base_offset: Option<u64>,
}

/// True when `d` is a block-scope `extern` variable or function declaration
/// (belongs to its enclosing namespace, not the enclosing function's local
/// scope; mirrors `Walk::is_local_extern`).
fn is_local_extern_decl(ast: &Ast, d: DeclId) -> bool {
    let n = ast.decls.get(d);
    if n.misc().local_extern() {
        return true;
    }
    let kind = n.kind();
    let candidate = kind == DeclKind::Function
        || (kind == DeclKind::Var
            && ast.decls.var(d).is_some_and(|v| v.spec.storage() == VarStorage::Extern));
    candidate && n.ctx().is_some_and(|c| info(ast.decls.get(c).kind()).function)
}

/// [`PrintEnv`] that prints every declaration referent (functions with
/// signatures and specialisation arguments, variable template
/// specialisations with arguments, template parameter objects by value,
/// inline namespaces and unnamed classes) and every type through
/// [`TypedNull`].
struct ValuePrinter<'a> {
    names: &'a TypedNull<'a>,
    kiln: AstNames<'a>,
}

impl PrintEnv for ValuePrinter<'_> {
    fn shape(&self, ty: QualType) -> Shape {
        self.kiln.shape(ty)
    }

    fn decl_name(&self, decl: DeclId, out: &mut String) {
        let ast = self.names.ast;
        let decl = ast.holding_object_binding(decl).unwrap_or(decl);
        let decl = ast.first(ast.strip_shadow(decl));
        let k = ast.decls.get(decl).kind();
        if k == DeclKind::TemplateParamObject {
            if self.names.depth < DEPTH
                && let Some(val) = ast.templates.param_object_value(decl)
            {
                let next = self.names.deeper();
                next.write_const(val, false, out);
            } else {
                out.push_str("<template_param_object>");
            }
            return;
        }
        let is_fn = info(k).function || k == DeclKind::CXXDeductionGuide;
        // A function template specialisation's identity includes its return
        // type (digest §3.2: two function templates can overload on return
        // type alone), matching Itanium ABI demangling (`void f<int>(int)`).
        let ret = if is_fn
            && ast.spec_info(decl).is_some()
            && !matches!(
                k,
                DeclKind::CXXConstructor | DeclKind::CXXDestructor | DeclKind::CXXConversion
            ) {
            ast.decls
                .get(decl)
                .ty()
                .and_then(|q| ast.types.proto(ast.types.canonical(q)))
                .map(slip_kiln::kiln::ast::types::FuncProto::ret)
        } else {
            None
        };
        let next = self.names.deeper();
        if let Some(r) = ret {
            out.push('(');
            out.push_str(&print_type(&ast.types, &next, r, PrintOptions::CANONICAL));
            out.push(' ');
        }
        // SF3 (WP-212 FR1): a local static variable's referent includes its
        // enclosing function scope (`f1()::s` vs `f2()::s`); block-scope
        // `extern` declarations belong to their namespace, not the function.
        if !is_fn
            && !is_local_extern_decl(ast, decl)
            && let Some(ctx) = ast.decls.get(decl).ctx()
            && ast.decls.get(ctx).kind().is_function()
        {
            next.write_qualified_decl(ctx, out);
            if next.depth <= DEPTH {
                spec_args(ast, &next, ctx, out);
            }
            function_suffix(ast, &next, ctx, out);
            out.push_str("::");
        }
        next.write_qualified_decl(decl, out);
        if next.depth <= DEPTH {
            spec_args(ast, &next, decl, out);
        }
        if is_fn {
            function_suffix(ast, &next, decl, out);
            if let Some(q) = ast.decls.get(decl).ty()
                && let Some(p) = ast.types.proto(ast.types.canonical(q))
                && ast.types.exc_spec(p) == ExcSpec::Nothrow
            {
                out.push_str(" noexcept");
            }
        }
        if ret.is_some() {
            out.push(')');
        }
    }

    fn decl_type(&self, decl: DeclId) -> Option<QualType> {
        self.kiln.decl_type(decl)
    }

    fn names_temporary(&self, decl: DeclId) -> bool {
        self.kiln.names_temporary(decl)
    }

    fn same_unqualified(&self, a: QualType, b: QualType) -> bool {
        self.kiln.same_unqualified(a, b)
    }

    fn type_name(&self, ty: QualType, out: &mut String) {
        out.push_str(&print_type(&self.names.ast.types, self.names, ty, PrintOptions::CANONICAL));
    }

    fn arg_type_name(&self, ty: QualType, out: &mut String) {
        out.push_str(&print_type(&self.names.ast.types, self.names, ty, PrintOptions::CANONICAL));
    }

    fn enumerator(&self, ty: QualType, bits: &IntBits<'_>, out: &mut String) -> bool {
        let ast = self.names.ast;
        let Some(e) = ast.types.as_enum(ty) else { return false };
        let e = ast.definition(e).unwrap_or(e);
        for m in ast.members(e) {
            let Some(v) = ast.decls.enumerator(m).and_then(|d| d.value) else { continue };
            let same = match ast.consts.scalar(v) {
                Some(Scalar::Int { bits: b, .. }) => b == *bits,
                Some(Scalar::Bool { value, .. }) => bits.to_u128() == Some(u128::from(value)),
                _ => false,
            };
            if same {
                self.names.write_qualified_decl(m, out);
                return true;
            }
        }
        false
    }

    fn reflection(&self, id: ReflectionId, out: &mut String) {
        self.kiln.reflection(id, out);
    }

    fn float_suffix(&self, ty: QualType) -> &'static str {
        self.kiln.float_suffix(ty)
    }
}

impl TypeNames for TypedNull<'_> {
    fn write_decl_name(&self, decl: DeclId, scoped: bool, out: &mut String) {
        // A closure type is named as Kiln names it in an argument,
        // `(lambda)` (WP-040's names; two such collide by key today).
        let closure = self.ast.decls.record(decl).is_some_and(|r| r.lambda.is_some());
        match self.walk {
            Some(q) if scoped && !closure => q.qualify(decl, out),
            None if scoped && !closure => self.write_qualified_decl(decl, out),
            _ => self.ast.write_decl_name(decl, scoped, out),
        }
    }
    fn specialization_args(&self, decl: DeclId) -> Option<ArgListId> {
        self.ast.specialization_args(decl)
    }
    fn args_as_written(&self, decl: DeclId) -> Option<ArgListId> {
        self.ast.args_as_written(decl)
    }
    fn converted_args(&self, decl: DeclId) -> Option<ArgListId> {
        self.ast.converted_args(decl)
    }
    fn write_converted_scope(&self, decl: DeclId, out: &mut String) -> bool {
        self.ast.write_converted_scope(decl, out)
    }
    fn implicit_typedef(&self, decl: DeclId) -> bool {
        self.ast.implicit_typedef(decl)
    }
    fn preferred_name(&self, decl: DeclId) -> Option<QualType> {
        self.ast.preferred_name(decl)
    }
    fn tag_keyword(&self, decl: DeclId) -> &'static str {
        self.ast.tag_keyword(decl)
    }
    fn tag_named_by_typedef(&self, decl: DeclId) -> bool {
        self.ast.tag_named_by_typedef(decl)
    }
    fn invented_parm(&self, decl: DeclId) -> Option<Option<(DeclId, ArgListId)>> {
        self.ast.invented_parm(decl)
    }
    fn write_expr(&self, expr: ExprId, out: &mut String) {
        self.ast.write_expr(expr, out);
    }
    fn write_value(&self, _ty: QualType, value: ConstValueId, out: &mut String) {
        self.write_const(value, false, out);
    }
    fn write_value_typed(&self, _ty: QualType, value: ConstValueId, out: &mut String) {
        self.write_const(value, true, out);
    }
    fn arg_includes_type(&self, template: DeclId, index: usize) -> bool {
        self.ast.arg_includes_type(template, index)
    }
    fn write_symbol(&self, sym: Symbol, out: &mut String) {
        self.ast.write_symbol(sym, out);
    }
    fn write_template_param(&self, associated: DeclId, index: u32, out: &mut String) {
        self.ast.write_template_param(associated, index, out);
    }
    fn write_operator(&self, op: u8, out: &mut String) {
        self.ast.write_operator(op, out);
    }
    fn is_anonymous_namespace(&self, ns: DeclId) -> bool {
        self.ast.is_anonymous_namespace(ns)
    }
    fn clang_compat(&self) -> u32 {
        self.ast.clang_compat()
    }
    fn c_lang(&self) -> Option<bool> {
        self.ast.c_lang()
    }
}

/// `(T1, T2)` parameter list of function `f` (without trailing method qualifiers
/// or requires-clause, matching Kiln's `write_function_scope` for enclosing
/// function scopes).
fn function_params(ast: &Ast, names: &TypedNull<'_>, f: DeclId, out: &mut String) {
    let Some(q) = ast.decls.get(f).ty() else { return };
    let c = ast.types.canonical(q);
    let TypeView::Function(p) = ast.types.view(c.ty()) else { return };
    out.push('(');
    // The explicit object parameter (P0847), which the type alone does not
    // tell from an ordinary first parameter (the key's explicit-object
    // flag, digest-kinds §3.3 `function`).
    let explicit = ast.decls.function(f).is_some_and(|d| d.spec.has_explicit_object());
    for (i, &t) in ast.types.params(&p).iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        } else if explicit {
            out.push_str("this ");
        }
        out.push_str(&print_type(&ast.types, names, t, PrintOptions::CANONICAL));
    }
    if p.info().variadic() {
        if !ast.types.params(&p).is_empty() {
            out.push_str(", ");
        }
        out.push_str("...");
    }
    out.push(')');
}

/// `(T1, T2)` and the method qualifiers of function `f`.
fn function_suffix(ast: &Ast, names: &TypedNull<'_>, f: DeclId, out: &mut String) {
    let Some(q) = ast.decls.get(f).ty() else { return };
    let c = ast.types.canonical(q);
    let TypeView::Function(p) = ast.types.view(c.ty()) else { return };
    function_params(ast, names, f, out);
    let fi = p.info();
    let tq = fi.this_quals();
    if tq.is_const() {
        out.push_str(" const");
    }
    if tq.is_volatile() {
        out.push_str(" volatile");
    }
    match fi.ref_qual() {
        RefQual::None => {}
        RefQual::LValue => out.push_str(" &"),
        RefQual::RValue => out.push_str(" &&"),
    }
    // The trailing requires-clause, which the key holds (digest-kinds §3.3
    // `function`): two functions that differ in it alone are two units.
    if let Some(&r) = ast.templates.trailing_requires.get(f) {
        out.push_str(" requires ");
        ast.write_expr(r, out);
    }
}

/// The word standing for a content-keyed unit.
fn content_word(kind: KeyKind) -> &'static str {
    match kind {
        KeyKind::FileScopeAsm => "asm",
        KeyKind::UsingDirective => "using_directive",
        KeyKind::UsingEnum => "using_enum",
        KeyKind::Friend => "friend",
        KeyKind::StaticAssert => "static_assert",
        KeyKind::ConstevalBlock => "consteval_block",
        KeyKind::TemplateParamObject => "template_param_object",
        _ => "content",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use slip_kiln::kiln::ast::decl::DeclKind;

    // WP-104 part 2: a specialisation's arguments, and those of a
    // specialisation in its scope, print every name qualified, of every
    // kind of argument.
    #[test]
    fn specialisation_arguments_are_qualified() {
        let src = "namespace legacy {\n\
            struct Mine {}; enum E { X }; enum class F { Y };\n\
            void fn(); int var; struct S { int m; void mf(); };\n\
            template <class T> struct store { void put(); };\n\
            template <template <class> class TT> struct tt {};\n\
            template <void (*P)()> struct fp {}; template <int *P> struct vp {};\n\
            template <E e> struct ep {}; template <F e> struct fq {};\n\
            template <int S::*P> struct mp {}; template <void (S::*P)()> struct mfp {};\n\
            template <class... T> struct pack {};\n\
            inline auto lam = [] {};\n\
            }\n\
            namespace other { struct Mine {}; }\n\
            legacy::store<legacy::Mine> a; legacy::store<other::Mine> b;\n\
            legacy::store<legacy::store<other::Mine>> c; legacy::tt<legacy::store> d;\n\
            legacy::fp<&legacy::fn> e; legacy::vp<&legacy::var> f; legacy::ep<legacy::X> g;\n\
            legacy::fq<legacy::F::Y> h; legacy::mp<&legacy::S::m> i;\n\
            legacy::mfp<&legacy::S::mf> j;\n\
            legacy::pack<legacy::Mine, other::Mine, legacy::store<legacy::F>> k;\n\
            legacy::store<decltype(legacy::lam)> l;\n\
            void use() { b.put(); }\n";
        crate::decl_func::tests::with_walk(src, |w| {
            let ast = w.ast;
            let names: BTreeSet<String> = ast
                .decls
                .ids()
                .filter(|&d| {
                    ast.decls.get(d).kind() == DeclKind::CXXMethod
                        || (ast.decls.record(d).is_some() && ast.spec_info(d).is_some())
                })
                .map(|d| super::display_name(ast, d))
                .collect();
            for want in [
                "legacy::store<legacy::Mine>",
                "legacy::store<other::Mine>",
                "legacy::store<legacy::store<other::Mine>>",
                "legacy::tt<legacy::store>",
                "legacy::fp<&legacy::fn()>",
                "legacy::vp<&legacy::var>",
                "legacy::ep<legacy::X>",
                "legacy::fq<legacy::F::Y>",
                "legacy::mp<&legacy::S::m>",
                "legacy::mfp<&legacy::S::mf()>",
                "legacy::pack<legacy::Mine, other::Mine, legacy::store<legacy::F>>",
                "legacy::store<legacy::(lambda)>",
                "legacy::store<other::Mine>::put()",
            ] {
                assert!(names.contains(want), "{want} not in {names:#?}");
            }
        });
    }

    // WP-104 review F7: the walk's names keep an inline namespace in a
    // scope and in an argument, and name an unnamed class or enumeration
    // in an argument by its key (`spec/verify.md` §6.1).
    #[test]
    fn walk_names_inline_namespace_and_unnamed_arguments() {
        let src = "template <class T> struct store {};\n\
            namespace legacy { struct Mine {}; inline namespace v2 { struct Mine {}; }\n\
            struct { int a; } u1; enum { A0 } e1; }\n\
            store<legacy::v2::Mine> a; store<decltype(legacy::u1)> b;\n\
            store<decltype(legacy::e1)> c;\n";
        crate::decl_func::tests::with_walk(src, |w| {
            let ast = w.ast;
            let n = super::Names::new(w);
            let names: BTreeSet<String> = ast
                .decls
                .ids()
                .filter(|&d| ast.decls.record(d).is_some() && !ast.decls.get(d).name().is_empty())
                .map(|d| n.unit(d, w.entity(d), slip_model::keys::KeyKind::Class))
                .collect();
            for want in [
                "legacy::Mine",
                "legacy::v2::Mine",
                "store<legacy::v2::Mine>",
                "store<legacy::(anonymous struct for u1)>",
                "store<legacy::(anonymous enum for e1)>",
            ] {
                assert!(names.contains(want), "{want} not in {names:#?}");
            }
        });
    }

    // A local class prints without its function (Kiln's scoped printing
    // names no function scope): `store<Local>`.
    #[test]
    fn local_class_argument() {
        let src = "template <class T> struct store {};\n\
                   namespace legacy { int g() { struct Local {}; store<Local> l; (void)l; return 0; } }\n";
        crate::decl_func::tests::with_walk(src, |w| {
            let ast = w.ast;
            let names: Vec<String> = ast
                .decls
                .ids()
                .filter(|&d| ast.decls.record(d).is_some() && ast.spec_info(d).is_some())
                .map(|d| super::display_name(ast, d))
                .collect();
            assert_eq!(names, ["store<Local>"]);
        });
    }
}
