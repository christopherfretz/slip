//! The resolution queries (`spec/api.md` §6.9; `docs/wp/WP-597.md`): the
//! type of an entity or an expression, the overrides of a function and the
//! functions that override it, and whether an expression may have side
//! effects. Each is read from what the front end recorded: its types, its
//! override lists, its own side-effect query. (Which references are
//! declarative is decided where the references are made, `references.rs`.)

use std::collections::HashMap;

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::side_effects;
use slip_kiln::kiln::ast::types::{PrintOptions, TypeFlags, TypeView, print_type};
use slip_kiln::kiln::ast::{DeclId, QualType};

use super::KilnSubject;
use super::entities::function_kind;
use crate::subject::{Entity, Expression, Type, Value};
use crate::wire::Errc;

/// The override lists of the unit, in both directions, by entity.
#[derive(Debug, Default)]
pub(super) struct Overrides {
    /// A function → what it, or a function made from it, overrides.
    down: HashMap<u32, Vec<Entity>>,
    /// A function → what overrides it, or a function made from it.
    up: HashMap<u32, Vec<Entity>>,
}

impl KilnSubject<'_> {
    // ---- types (§6.9 rule 1) --------------------------------------------------

    /// The canonical type of `q`, or `None` when the front end has only a
    /// stand-in for a type it does not know: a dependent expression's, or a
    /// placeholder (`auto`, a class template's name for argument deduction)
    /// not deduced yet or deduced from a dependent initialiser. A
    /// placeholder that is deduced is in no canonical type.
    fn known_type(&self, q: QualType) -> Option<Type> {
        let types = &self.ast.types;
        let c = types.canonical(q);
        if types.flags(c.ty()).contains(TypeFlags::UNDEDUCED) {
            return None;
        }
        // Where a declaration can write a placeholder: under pointers,
        // references and arrays, and as a function's return type.
        let mut inner = c;
        loop {
            inner = match types.view(inner.ty()) {
                TypeView::Builtin(b) if b.is_placeholder() => return None,
                TypeView::Invalid
                | TypeView::Auto { .. }
                | TypeView::DeducedTemplateSpecialization { .. } => return None,
                TypeView::Pointer(t)
                | TypeView::LValueRef(t)
                | TypeView::RValueRef(t)
                | TypeView::MemberPointer { pointee: t, .. }
                | TypeView::IncompleteArray(t)
                | TypeView::DependentSizedArray { elem: t, .. }
                | TypeView::VariableArray { elem: t, .. }
                | TypeView::ExtQual { base: t, .. }
                | TypeView::PackExpansion { pattern: t, .. } => t,
                TypeView::ConstantArray(a) => a.elem,
                TypeView::Function(f) => f.ret(),
                _ => return Some(Type(c.to_raw())),
            };
        }
    }

    /// The canonical type numbered `n`, when `n` is one of the unit's.
    fn qual_type(&self, n: Type) -> Option<QualType> {
        let types = &self.ast.types;
        QualType::from_raw(n.0)
            .filter(|q| q.ty().index() as usize <= types.len() && types.canonical(*q) == *q)
    }

    pub(super) fn type_live(&self, t: Type) -> bool {
        self.qual_type(t).is_some()
    }

    pub(super) fn type_display(&self, t: Type) -> String {
        match self.qual_type(t) {
            Some(q) => print_type(&self.ast.types, self.ast, q, PrintOptions::CANONICAL),
            None => format!("type {}", t.0),
        }
    }

    /// The class or the enumeration `t` is (§6.4 rule 4).
    pub(super) fn entity_of_type(&self, t: Type) -> Option<Entity> {
        let d = match self.ast.types.view(self.qual_type(t)?.ty()) {
            TypeView::Record(d) | TypeView::Enum(d) => d,
            // A class template's own name in it, too, is canonically the
            // template with its parameters as arguments: a type that
            // depends on them, not yet a class.
            _ => return None,
        };
        let e = self.entity(d);
        self.is_entity(e).then(|| Entity(e.index()))
    }

    /// §6.9 rule 1. `Err`: an entity that has no type.
    pub(super) fn type_of_value(&self, v: Value) -> Result<Option<Type>, Errc> {
        let ast = self.ast;
        match v {
            Value::Expression(Expression(n)) => {
                Ok(self.expr(n).and_then(|e| self.known_type(ast.exprs.get(e).ty())))
            }
            Value::Entity(Entity(n)) => {
                let d = self.decl(n).ok_or(Errc::WrongKind)?;
                self.type_of_entity(d)
            }
            _ => Err(Errc::WrongKind),
        }
    }

    fn type_of_entity(&self, d: DeclId) -> Result<Option<Type>, Errc> {
        let ast = self.ast;
        let kind = self.kind(d);
        match kind {
            // The type in the function's parameter-type-list: the declared
            // type without its top-level qualifiers.
            DeclKind::ParmVar => {
                let f = ast
                    .decls
                    .get(d)
                    .ctx()
                    .filter(|&f| function_kind(self.kind(f)))
                    .ok_or(Errc::WrongKind)?;
                let i = self.parameters_of(f).iter().position(|&p| p == d);
                Ok(ast
                    .decls
                    .get(f)
                    .ty()
                    .and_then(|q| {
                        let proto = ast.types.proto(ast.types.canonical(q))?;
                        ast.types.params(proto).get(i?).copied()
                    })
                    .and_then(|q| self.known_type(q)))
            }
            // A constructor and a destructor have no type in the language.
            DeclKind::CXXConstructor | DeclKind::CXXDestructor => Err(Errc::WrongKind),
            // A partial specialisation of a variable template.
            DeclKind::Var if ast.partial_spec_info(d).is_some() => Err(Errc::WrongKind),
            DeclKind::Field | DeclKind::IndirectField | DeclKind::EnumConstant => {
                Ok(ast.decls.get(d).ty().and_then(|q| self.known_type(q)))
            }
            // One declaration may know more than another: the bound of an
            // array, a deduced type. All of them declare one type.
            DeclKind::Var | DeclKind::VarTemplateSpecialization => Ok(self.completed_type(d)),
            k if function_kind(k) => Ok(self.completed_type(d)),
            _ => Err(Errc::WrongKind),
        }
    }

    /// The type of variable or function `d`, from the declaration that
    /// knows most of it.
    fn completed_type(&self, d: DeclId) -> Option<Type> {
        let ast = self.ast;
        let mut found = None;
        for x in ast.redecls_of(d) {
            let Some(t) = ast.decls.get(x).ty().and_then(|q| self.known_type(q)) else { continue };
            let bound = self.qual_type(t).is_some_and(|q| {
                !matches!(ast.types.canonical_view(q), TypeView::IncompleteArray(_))
            });
            if bound {
                return Some(t);
            }
            found = found.or(Some(t));
        }
        found
    }

    // ---- overrides (§6.9 rules 2 and 3) ---------------------------------------

    fn override_index(&self) -> &Overrides {
        self.overrides.get_or_init(|| {
            let ast = self.ast;
            let mut down: HashMap<u32, Vec<DeclId>> = HashMap::new();
            let mut up: HashMap<u32, Vec<DeclId>> = HashMap::new();
            for m in ast.decls.ids() {
                if !function_kind(self.kind(m)) || self.entity(m) != m {
                    continue;
                }
                for o in ast.overridden_methods(m) {
                    let o = self.entity(o);
                    for (map, from, to) in [(&mut down, m, o), (&mut up, o, m)] {
                        map.entry(from.index()).or_default().push(to);
                        let origin = self.origin_decl(from);
                        if origin != from {
                            map.entry(origin.index()).or_default().push(to);
                        }
                    }
                }
            }
            let sorted = |map: HashMap<u32, Vec<DeclId>>| {
                map.into_iter()
                    .map(|(k, mut v)| {
                        v.sort_by(|&a, &b| self.entity_order(a, b));
                        v.dedup();
                        (k, v.into_iter().map(|d| Entity(d.index())).collect())
                    })
                    .collect()
            };
            Overrides { down: sorted(down), up: sorted(up) }
        })
    }

    /// The functions `e` overrides (`up`: that override it); `Err` when
    /// `e` is not a function.
    pub(super) fn overrides_of_entity(&self, e: Entity, up: bool) -> Result<Vec<Entity>, Errc> {
        if !self.decl(e.0).is_some_and(|d| function_kind(self.kind(d))) {
            return Err(Errc::WrongKind);
        }
        let index = self.override_index();
        let map = if up { &index.up } else { &index.down };
        Ok(map.get(&e.0).cloned().unwrap_or_default())
    }

    // ---- side effects (§6.9 rule 4) --------------------------------------------

    /// The front end's own answer for `x` with everything it added around
    /// it: the conversions, the copy into a by-value parameter, the
    /// destruction of the temporary.
    pub(super) fn may_have_side_effects(&self, x: Expression) -> bool {
        self.outermost(x).is_none_or(|e| side_effects::has_side_effects(self.ast, e))
    }
}
