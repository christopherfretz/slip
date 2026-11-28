//! Associated sets computed from canonical operand types by
//! `[basic.lookup.argdep]/3` (`docs/wp/WP-176.md` decisions 3–4;
//! `docs/design/09-namespace-migration.md` §4 rule S4, §6.2 rule R6b).
//!
//! Fail-closed: any operand type (or nested type, base class, or template
//! argument) that is dependent, erroneous, undeduced, of an unexpanded kind,
//! or exceeds [`MAX_DEPTH`] yields [`AssocSetResult::Unknown`], never an empty
//! set. Callers refuse on `Unknown`.
//!
//! ## Type kinds expanded
//!
//! Every [`TypeView`] variant is matched exhaustively on the canonical type
//! (`ast.types.canonical_view`):
//!
//! - **Expanded recursively (compound types):** `Pointer`, `LValueRef`,
//!   `RValueRef`, `ConstantArray`, `IncompleteArray`, `VariableArray`,
//!   `Atomic`, `Complex`, `Vector`, `ExtQual`, `Function` (every parameter
//!   type and the return type), `MemberPointer` (the class type and the
//!   pointee type).
//! - **Entities collected:**
//!   - `Record(d)`: the class itself (first declaration), its enclosing class
//!     if it is a member class, its direct and indirect bases, and for a class
//!     template specialisation its template arguments (type arguments, template
//!     template arguments, and argument packs) together with the template's
//!     enclosing class (if a member) and namespace; and for each collected
//!     entity its innermost enclosing namespace closed under inline namespaces
//!     (enclosing namespace of an inline namespace, and inline children of a
//!     namespace).
//!   - `Enum(d)`: the enumeration itself (first declaration), its enclosing
//!     class if it is a member of a class, and its innermost enclosing
//!     namespace closed under inline namespaces.
//! - **Empty (fundamental types with no associated entities):** `Builtin`
//!   (all fundamental arithmetic, `void`, `bool`, character, floating-point,
//!   `std::nullptr_t`, SVE ACLE, and `__mfp8` types), `BitInt`.
//! - **`Builtin(BuiltinType::MetaInfo)`:** `std::meta::operators` and
//!   namespace `std::meta` when declared in the AST; otherwise `Unknown`.
//! - **Fail-closed (`Unknown`):** `Invalid`, `Builtin(Dependent | Error |
//!   Overload | BoundMember | BuiltinFn)`, `DependentBitInt`,
//!   `DependentSizedArray`, `DependentVector`, `DependentAddrSpace`,
//!   `TemplateTypeParm`, `CanonTemplateTypeParm`, `SubstTemplateTypeParmPack`,
//!   `TemplateSpecialization` (when canonical, i.e. dependent),
//!   `InjectedClassName` (when canonical), `DependentName`,
//!   `DependentTemplateSpecialization`, `PackExpansion`, `PackIndexing`,
//!   `DependentDecltype`, `TypeOf`, `UnaryTransform`, `Auto`,
//!   `DeducedTemplateSpecialization`, `Splice`, `UnresolvedUsing`, and any
//!   sugar kind (`Typedef`, `Using`, `Elaborated`, `QualifiedArray`,
//!   `SubstTemplateTypeParm`, `Decltype`, `Attributed`, `Paren`, `Decayed`)
//!   that remains after canonicalisation, as well as any type carrying
//!   `DEPENDENT`, `CONTAINS_ERROR`, `UNDEDUCED`, or `UNEXPANDED_PACK` flags.

use crate::Unit;
use crate::kiln::ast::decl::DeclKind;
use crate::kiln::ast::expr::{ExprKind, UnaryOp};
use crate::kiln::ast::names::DeclName;
use crate::kiln::ast::types::{ArgView, BuiltinType, TemplateName, TypeFlags, TypeView};
use crate::kiln::ast::written_refs::AdlSet;
use crate::kiln::ast::{ArgListId, Ast, DeclId, ExprId, QualType, TemplateNameId};

/// Bound on type recursion (matches Kiln `kiln_sema::overload::adl::MAX_DEPTH`).
/// Exceeding it fails closed with [`AssocSetResult::Unknown`].
const MAX_DEPTH: u32 = 64;

/// Bound on parent-context walks.
const MAX_CTX_DEPTH: u32 = 256;

/// The associated namespaces, classes and enumerations of an operand list or
/// an argument-dependent lookup (`[basic.lookup.argdep]/3`), in discovery
/// order with each entity appearing at most once.
///
/// Every namespace is a primary context (`ast.tu` for the global namespace);
/// every class and enumeration is its first declaration.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct AssocSet {
    /// Associated namespaces (primary contexts, inline namespace closure
    /// included; `ast.tu` for the global namespace).
    pub namespaces: Vec<DeclId>,
    /// Associated classes (first declarations).
    pub classes: Vec<DeclId>,
    /// Associated enumerations (first declarations).
    pub enums: Vec<DeclId>,
}

impl AssocSet {
    /// Copies Kiln's interned [`AdlSet`] into an [`AssocSet`].
    pub(crate) fn from_kiln(set: &AdlSet) -> AssocSet {
        AssocSet {
            namespaces: set.namespaces().to_vec(),
            classes: set.classes().to_vec(),
            enums: set.enums().to_vec(),
        }
    }

    /// True when no namespace, class or enumeration is associated.
    pub fn is_empty(&self) -> bool {
        self.namespaces.is_empty() && self.classes.is_empty() && self.enums.is_empty()
    }
}

/// The result of computing an associated set from canonical operand types
/// (`docs/wp/WP-176.md` decisions 3–4).
///
/// Fail-closed: an operand type the walk cannot expand yields
/// [`AssocSetResult::Unknown`], never an empty [`AssocSet`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum AssocSetResult {
    /// Every operand type was expanded cleanly under `[basic.lookup.argdep]/3`.
    Known(AssocSet),
    /// At least one operand type, base class, or template argument could not
    /// be expanded (dependent, error, undeduced, unknown kind, or depth limit
    /// exceeded). Callers refuse on `Unknown`.
    Unknown,
}

impl AssocSetResult {
    /// The computed set when [`AssocSetResult::Known`], else `None`.
    pub fn as_known(&self) -> Option<&AssocSet> {
        match self {
            AssocSetResult::Known(s) => Some(s),
            AssocSetResult::Unknown => None,
        }
    }

    /// True when the result is [`AssocSetResult::Unknown`].
    pub fn is_unknown(&self) -> bool {
        matches!(self, AssocSetResult::Unknown)
    }
}

/// Computes the associated set of `types` from their canonical forms under
/// `[basic.lookup.argdep]/3` (`docs/wp/WP-176.md` decisions 3–4).
///
/// Fails closed with [`AssocSetResult::Unknown`] if any type cannot be
/// expanded.
pub fn associated_set(unit: &Unit<'_>, types: &[QualType]) -> AssocSetResult {
    associated_set_of_types(unit.ast(), types)
}

/// [`associated_set`] directly over an [`Ast`].
pub fn associated_set_of_types(ast: &Ast, types: &[QualType]) -> AssocSetResult {
    let mut out = AssocSet::default();
    for &t in types {
        if !expand_type(ast, t, &mut out, 0) {
            return AssocSetResult::Unknown;
        }
    }
    AssocSetResult::Known(out)
}

/// Computes the associated set of operand expressions `exprs`, handling
/// overload-set arguments (`f`, `&f`) as `[basic.lookup.argdep]/3` (last
/// bullet) and Kiln `Sema::assoc_arg` do.
pub(crate) fn associated_set_of_exprs(ast: &Ast, exprs: &[ExprId]) -> AssocSetResult {
    let mut out = AssocSet::default();
    for &e in exprs {
        if !expand_expr(ast, e, &mut out) {
            return AssocSetResult::Unknown;
        }
    }
    AssocSetResult::Known(out)
}

fn expand_expr(ast: &Ast, expr: ExprId, out: &mut AssocSet) -> bool {
    let mut cur = ignore_parens(ast, expr);
    if ast.exprs.get(cur).kind() == ExprKind::UnaryOperator
        && ast.exprs.unary_op(cur) == UnaryOp::AddrOf
    {
        let sub = ignore_parens(ast, ast.exprs.operand(cur));
        if ast.exprs.get(sub).kind() == ExprKind::UnresolvedLookupExpr {
            cur = sub;
        }
    }
    let node = ast.exprs.get(cur);
    if node.kind() == ExprKind::UnresolvedLookupExpr {
        let decls = ast.unresolved_decls(cur);
        if decls.is_empty() {
            return false;
        }
        for raw_decl in decls {
            let decl = templated_or_self(ast, ast.strip_shadow(raw_decl));
            let Some(ty) = ast.decls.get(decl).ty() else { return false };
            if !expand_type(ast, ty, out, 0) {
                return false;
            }
        }
        return true;
    }
    expand_type(ast, node.ty(), out, 0)
}

fn ignore_parens(ast: &Ast, mut e: ExprId) -> ExprId {
    for _ in 0..64 {
        if ast.exprs.get(e).kind() == ExprKind::ParenExpr {
            e = ast.exprs.operand(e);
        } else {
            break;
        }
    }
    e
}

fn templated_or_self(ast: &Ast, d: DeclId) -> DeclId {
    ast.template_info(d).and_then(|t| t.pattern).unwrap_or(d)
}

pub(crate) fn is_class_kind(k: DeclKind) -> bool {
    matches!(
        k,
        DeclKind::CXXRecord
            | DeclKind::ClassTemplateSpecialization
            | DeclKind::ClassTemplatePartialSpecialization
    )
}

/// The innermost enclosing namespace (or translation unit) of `d`, as a
/// primary context.
pub(crate) fn innermost_namespace(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let mut cur = ast.decls.get(d).ctx();
    for _ in 0..MAX_CTX_DEPTH {
        let c = cur?;
        if matches!(ast.decls.get(c).kind(), DeclKind::Namespace | DeclKind::TranslationUnit) {
            return Some(ast.primary_context(c));
        }
        cur = ast.decls.get(c).ctx();
    }
    None
}

fn add_namespace(ast: &Ast, ns: DeclId, out: &mut AssocSet, depth: u32) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    let ns = ast.primary_context(ns);
    if out.namespaces.contains(&ns) {
        return true;
    }
    out.namespaces.push(ns);
    // [basic.lookup.argdep]/3: an inline namespace adds its enclosing
    // namespace, and a namespace adds its inline child namespaces.
    if ast.decls.get(ns).kind() == DeclKind::Namespace
        && ast
            .decls
            .namespace(ast.first(ns))
            .is_some_and(crate::kiln::ast::decl::NamespaceData::is_inline)
        && let Some(p) = ast.decls.get(ns).ctx()
        && matches!(ast.decls.get(p).kind(), DeclKind::Namespace | DeclKind::TranslationUnit)
        && !add_namespace(ast, p, out, depth + 1)
    {
        return false;
    }
    for &child in ast.lookup.inline_children(ns) {
        if !add_namespace(ast, child, out, depth + 1) {
            return false;
        }
    }
    true
}

fn add_entity_ns(ast: &Ast, d: DeclId, out: &mut AssocSet) -> bool {
    match innermost_namespace(ast, d) {
        Some(ns) => add_namespace(ast, ns, out, 0),
        None => false,
    }
}

/// Adds class `c` (first declaration) and its enclosing namespace (without
/// descending into bases or template arguments). Returns `(ok, added)`.
fn add_class_only(ast: &Ast, c: DeclId, out: &mut AssocSet) -> (bool, bool) {
    let f = ast.first(c);
    if out.classes.contains(&f) {
        return (true, false);
    }
    out.classes.push(f);
    (add_entity_ns(ast, c, out), true)
}

/// `[basic.lookup.argdep]/3.2`: the class itself, its enclosing class if it is
/// a member, for a specialisation its template's namespace/enclosing class and
/// its own template arguments, and all direct and indirect base classes.
fn expand_class(ast: &Ast, c: DeclId, out: &mut AssocSet, depth: u32) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    let (ok, added) = add_class_only(ast, c, out);
    if !ok {
        return false;
    }
    if !added {
        return true;
    }
    // Enclosing class if `c` is a member of a class.
    if let Some(p) = ast.decls.get(c).ctx()
        && is_class_kind(ast.decls.get(p).kind())
        && !add_class_only(ast, p, out).0
    {
        return false;
    }
    // Class template specialisation: the template's namespace (and enclosing
    // class if a member template), and the specialisation's own template
    // arguments.
    if let Some((_, spec)) = ast.spec_info(c) {
        let tmpl = spec.template;
        if let Some(p) = ast.decls.get(tmpl).ctx()
            && is_class_kind(ast.decls.get(p).kind())
            && !add_class_only(ast, p, out).0
        {
            return false;
        }
        if !add_entity_ns(ast, tmpl, out) {
            return false;
        }
        if !expand_args(ast, spec.args, out, depth + 1) {
            return false;
        }
    }
    // Direct and indirect base classes (depth-first in base-specifier order).
    let def = ast.definition(c).unwrap_or(c);
    let mut stack = vec![def];
    let mut visited_bases = 0u32;
    while let Some(x) = stack.pop() {
        let bases: Vec<QualType> = ast.decls.bases(x, &ast.lists).map(|b| b.ty).collect();
        for bt in bases {
            visited_bases += 1;
            if visited_bases > 4096 {
                return false;
            }
            if let Some(b) = ast.types.as_record(bt) {
                let (ok, newly_added) = add_class_only(ast, b, out);
                if !ok {
                    return false;
                }
                if newly_added {
                    stack.push(ast.definition(b).unwrap_or(b));
                }
            } else {
                // Dependent or unexpanded base class: fail closed.
                return false;
            }
        }
    }
    true
}

fn expand_args(ast: &Ast, list: ArgListId, out: &mut AssocSet, depth: u32) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    let canon = ast.types.canonical_args(list);
    for a in ast.types.args(canon) {
        match a.view() {
            ArgView::Type(t) => {
                if !expand_type(ast, t, out, depth + 1) {
                    return false;
                }
            }
            // Non-type template arguments do not contribute associated entities
            // ([basic.lookup.argdep]/3.2).
            ArgView::Value { .. } | ArgView::Expr { .. } | ArgView::Profile(_) => {}
            ArgView::Template(n) => {
                if !expand_template_name(ast, n, out, depth + 1) {
                    return false;
                }
            }
            ArgView::Pack(p) => {
                if !expand_args(ast, p, out, depth + 1) {
                    return false;
                }
            }
            // Dependent pack expansion or null placeholder: fail closed.
            ArgView::TemplateExpansion { .. } | ArgView::Null => return false,
        }
    }
    true
}

fn expand_template_name(ast: &Ast, n: TemplateNameId, out: &mut AssocSet, depth: u32) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    match ast.types.template_name_view(n) {
        TemplateName::Template(d) => {
            if let Some(p) = ast.decls.get(d).ctx()
                && is_class_kind(ast.decls.get(p).kind())
                && !add_class_only(ast, p, out).0
            {
                return false;
            }
            add_entity_ns(ast, d, out)
        }
        TemplateName::Qualified { underlying, .. }
        | TemplateName::Using { underlying, .. }
        | TemplateName::SubstTemplateTemplateParm { replacement: underlying, .. } => {
            expand_template_name(ast, underlying, out, depth + 1)
        }
        // Dependent template template parameter, dependent name, splice, pack,
        // or overloaded set: fail closed.
        TemplateName::DependentIdentifier { .. }
        | TemplateName::DependentOperator { .. }
        | TemplateName::TemplateTemplateParm { .. }
        | TemplateName::CanonTemplateTemplateParm { .. }
        | TemplateName::SubstTemplateTemplateParmPack { .. }
        | TemplateName::Overloaded(_)
        | TemplateName::Splice { .. }
        | TemplateName::SpliceProfile(_) => false,
    }
}

/// Expands canonical type `t` into `out`. Returns `false` (fail-closed) on any
/// dependent, erroneous, undeduced, unknown, or over-deep type.
fn expand_type(ast: &Ast, t: QualType, out: &mut AssocSet, depth: u32) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    let canon = ast.types.canonical(t);
    let flags = ast.types.qflags(canon);
    if flags.intersects(
        TypeFlags::DEPENDENT
            | TypeFlags::CONTAINS_ERROR
            | TypeFlags::UNDEDUCED
            | TypeFlags::UNEXPANDED_PACK,
    ) {
        return false;
    }
    match ast.types.view(canon.ty()) {
        // Compound types expanded recursively.
        TypeView::Pointer(inner)
        | TypeView::LValueRef(inner)
        | TypeView::RValueRef(inner)
        | TypeView::IncompleteArray(inner)
        | TypeView::VariableArray { elem: inner, .. }
        | TypeView::Atomic(inner)
        | TypeView::Complex(inner)
        | TypeView::Vector { elem: inner, .. }
        | TypeView::ExtQual { base: inner, .. } => expand_type(ast, inner, out, depth + 1),
        TypeView::ConstantArray(a) => expand_type(ast, a.elem, out, depth + 1),
        TypeView::Function(proto) => {
            for &p in ast.types.params(&proto) {
                if !expand_type(ast, p, out, depth + 1) {
                    return false;
                }
            }
            expand_type(ast, proto.ret(), out, depth + 1)
        }
        TypeView::MemberPointer { pointee, class } => {
            expand_type(ast, QualType::from(class), out, depth + 1)
                && expand_type(ast, pointee, out, depth + 1)
        }
        // Class and enumeration types.
        TypeView::Record(d) => expand_class(ast, d, out, depth),
        TypeView::Enum(d) => {
            if let Some(p) = ast.decls.get(d).ctx()
                && is_class_kind(ast.decls.get(p).kind())
                && !add_class_only(ast, p, out).0
            {
                return false;
            }
            let f = ast.first(d);
            if !out.enums.contains(&f) {
                out.enums.push(f);
            }
            add_entity_ns(ast, d, out)
        }
        // Fundamental types with no associated entities.
        TypeView::BitInt { .. } => true,
        TypeView::Builtin(b) => match b {
            BuiltinType::Dependent
            | BuiltinType::Error
            | BuiltinType::Overload
            | BuiltinType::BoundMember
            | BuiltinType::BuiltinFn => false,
            BuiltinType::MetaInfo => expand_meta_info(ast, out),
            _ => true,
        },
        // Dependent, undeduced, invalid, or unexpanded canonical kinds:
        // fail closed (`Unknown`).
        TypeView::Invalid
        | TypeView::DependentBitInt { .. }
        | TypeView::DependentSizedArray { .. }
        | TypeView::DependentVector { .. }
        | TypeView::DependentAddrSpace { .. }
        | TypeView::TemplateTypeParm(_)
        | TypeView::CanonTemplateTypeParm { .. }
        | TypeView::SubstTemplateTypeParmPack { .. }
        | TypeView::TemplateSpecialization { .. }
        | TypeView::InjectedClassName { .. }
        | TypeView::DependentName { .. }
        | TypeView::DependentTemplateSpecialization { .. }
        | TypeView::PackExpansion { .. }
        | TypeView::PackIndexing { .. }
        | TypeView::DependentDecltype(_)
        | TypeView::TypeOf { .. }
        | TypeView::UnaryTransform { .. }
        | TypeView::Auto { .. }
        | TypeView::DeducedTemplateSpecialization { .. }
        | TypeView::Splice { .. }
        | TypeView::UnresolvedUsing(_)
        // Sugar kinds should never survive `canonical()`; fail closed if one does.
        | TypeView::Typedef { .. }
        | TypeView::Using { .. }
        | TypeView::Elaborated { .. }
        | TypeView::QualifiedArray { .. }
        | TypeView::SubstTemplateTypeParm { .. }
        | TypeView::Decltype { .. }
        | TypeView::Attributed { .. }
        | TypeView::Paren(_)
        | TypeView::Decayed { .. } => false,
    }
}

/// `[basic.lookup.argdep]/3.1` (P2996R13): `std::meta::info` associates
/// `std::meta::operators` and namespace `std::meta`. Fails closed if
/// `std::meta` is not declared in the AST.
fn expand_meta_info(ast: &Ast, out: &mut AssocSet) -> bool {
    let syms = ast.symbols();
    let Some(std_sym) = syms.get("std") else { return false };
    let Some(std_ns) = ast
        .lookup_local(ast.tu, DeclName::ident(std_sym))
        .iter()
        .find(|&d| ast.decls.get(d).kind() == DeclKind::Namespace)
    else {
        return false;
    };
    let Some(meta_sym) = syms.get("meta") else { return false };
    let Some(meta_ns) = ast
        .lookup_local(std_ns, DeclName::ident(meta_sym))
        .iter()
        .find(|&d| ast.decls.get(d).kind() == DeclKind::Namespace)
    else {
        return false;
    };
    let meta_ns = ast.primary_context(meta_ns);
    if let Some(ops_sym) = syms.get("operators")
        && let Some(e) = ast
            .lookup_local(meta_ns, DeclName::ident(ops_sym))
            .iter()
            .find(|&d| ast.decls.get(d).kind() == DeclKind::Enum)
    {
        let f = ast.first(e);
        if !out.enums.contains(&f) {
            out.enums.push(f);
        }
    }
    add_namespace(ast, meta_ns, out, 0)
}
