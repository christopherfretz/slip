//! Associated sets computed from canonical operand types by
//! `[basic.lookup.argdep]/3` (`docs/wp/WP-176.md` decisions 3–4;
//! `docs/design/09-namespace-migration.md` §4 rule S4, §6.2 rule R6b).
//!
//! Fail-closed: any operand type (or nested type, base class, uninstantiated
//! class template specialisation, or template argument) that is dependent,
//! erroneous, undeduced, uninstantiated, of an unexpanded kind, or exceeds
//! [`MAX_DEPTH`] yields [`AssocSetResult::Unknown`] with a named
//! [`AssocUnknown`] cause, never an empty set. Callers refuse on `Unknown`.
//!
//! ## Type kinds expanded
//!
//! Every [`TypeView`] variant is matched exhaustively on the canonical type
//! (`ast.types.canonical`):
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
//!     namespace). An uninstantiated class template specialisation (or
//!     uninstantiated member class of a class template specialisation) yields
//!     [`AssocSetResult::Unknown(AssocUnknown::UninstantiatedSpecialization)`],
//!     because Slip does not instantiate templates.
//!   - `Enum(d)`: the enumeration itself (first declaration), its enclosing
//!     class if it is a member of a class, and its innermost enclosing
//!     namespace closed under inline namespaces.
//! - **Empty (fundamental types with no associated entities):** `Builtin`
//!   (all fundamental arithmetic, `void`, `bool`, character, floating-point,
//!   `std::nullptr_t`, SVE ACLE, and `__mfp8` types), `BitInt`.
//! - **`Builtin(BuiltinType::MetaInfo)`:** `std::meta::operators` and
//!   namespace `std::meta` when declared in the AST; otherwise
//!   [`AssocSetResult::Unknown(AssocUnknown::MissingStdMeta)`].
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

use std::rc::Rc;

use crate::Unit;
use crate::kiln::ast::decl::DeclKind;
use crate::kiln::ast::expr::{ExprKind, UnaryOp};
use crate::kiln::ast::ids::TypeId;
use crate::kiln::ast::names::DeclName;
use crate::kiln::ast::templates::SpecKind;
use crate::kiln::ast::types::{ArgView, BuiltinType, TemplateName, TypeFlags, TypeView};
use crate::kiln::ast::written_refs::AdlSet;
use crate::kiln::ast::{ArgListId, Ast, DeclId, ExprId, QualType, TemplateNameId};
use crate::kiln::source::fx::{FxHashMap, FxHashSet};
use crate::whole_sets::{Incomplete, Whole};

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
    /// Copies Kiln's associated set.
    pub fn from_kiln(set: &AdlSet) -> AssocSet {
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

    /// True when `self` and `other` hold the exact same sets of associated
    /// namespaces, classes, and enumerations, regardless of discovery order.
    pub fn same_elements(&self, other: &AssocSet) -> bool {
        fn same_slice(a: &[DeclId], b: &[DeclId]) -> bool {
            let sa: FxHashSet<DeclId> = a.iter().copied().collect();
            let sb: FxHashSet<DeclId> = b.iter().copied().collect();
            sa == sb
        }
        same_slice(&self.namespaces, &other.namespaces)
            && same_slice(&self.classes, &other.classes)
            && same_slice(&self.enums, &other.enums)
    }
}

/// Why an associated set is [`AssocSetResult::Unknown`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AssocUnknown {
    /// An operand type, base class, or template argument is dependent,
    /// erroneous, undeduced, or carries an unexpanded parameter pack.
    DependentOrError,
    /// A canonical type kind the associated-set walk does not expand.
    UnsupportedTypeKind,
    /// A class template specialisation (or member class of one) was not
    /// instantiated in this translation unit, so its base classes are absent
    /// from the AST; Slip does not instantiate templates.
    UninstantiatedSpecialization,
    /// `std::meta::info` operand when `std::meta` is not declared in the AST.
    MissingStdMeta,
    /// An overload-set operand (`f`, `&f`) could not be resolved to typed
    /// declarations.
    UnresolvedOverloadSet,
    /// An entity's enclosing namespace could not be reached.
    MissingNamespace,
    /// Type, namespace, or base-hierarchy recursion limit exceeded.
    DepthLimit,
    /// Kiln's KM1 operator ADL row and Slip's associated-set walk disagreed
    /// (release fail-closed cross-check, WP-191 item 3; e.g. Kiln WP-3730).
    KilnWalkDisagreement,
    /// Non-member operator lookup ran argument-dependent lookup
    /// (`[over.match.oper]/3.2`), but Kiln's operator row carries no
    /// associated set (a member operator row, a `co_await` with no entry or
    /// a `SPEC_BUILTIN` row with none, Kiln `spec/ast.md` §18.13.6–§18.13.7),
    /// so the set would rest on Slip's walk alone (WP-191 fix round 2 MF-A).
    NoKilnSet,
    /// Kiln marks the set it recorded as not whole ([`Incomplete`]): what
    /// another compiler searches can be missing from it.
    KilnSetIncomplete(Incomplete),
}

impl AssocUnknown {
    /// Stable kebab-case cause string for refusal reporting.
    pub const fn cause(self) -> &'static str {
        match self {
            Self::DependentOrError => "assoc/dependent-or-error",
            Self::UnsupportedTypeKind => "assoc/unsupported-type-kind",
            Self::UninstantiatedSpecialization => "assoc/uninstantiated-specialization",
            Self::MissingStdMeta => "assoc/missing-std-meta",
            Self::UnresolvedOverloadSet => "assoc/unresolved-overload-set",
            Self::MissingNamespace => "assoc/missing-namespace",
            Self::DepthLimit => "assoc/depth-limit",
            Self::KilnWalkDisagreement => "assoc/kiln-walk-disagreement",
            Self::NoKilnSet => "assoc/no-kiln-set",
            Self::KilnSetIncomplete(_) => "assoc/kiln-set-incomplete",
        }
    }
}

/// The result of computing an associated set from canonical operand types
/// (`docs/wp/WP-176.md` decisions 3–4).
///
/// Fail-closed: an operand type the walk cannot expand yields
/// [`AssocSetResult::Unknown`] with a named [`AssocUnknown`] cause, never an
/// empty [`AssocSet`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum AssocSetResult {
    /// Every operand type was expanded cleanly under `[basic.lookup.argdep]/3`.
    Known(AssocSet),
    /// At least one operand type, base class, uninstantiated specialisation,
    /// or template argument could not be expanded. Callers refuse on `Unknown`.
    Unknown(AssocUnknown),
}

impl AssocSetResult {
    /// Kiln's associated set of a row, [`AssocSetResult::Unknown`] when it is marked
    /// as not whole.
    pub(crate) fn from_kiln(set: Whole<&AdlSet>) -> AssocSetResult {
        match set {
            Ok(set) => AssocSetResult::Known(AssocSet::from_kiln(set)),
            Err(cause) => AssocSetResult::Unknown(AssocUnknown::KilnSetIncomplete(cause)),
        }
    }

    /// The computed set when [`AssocSetResult::Known`], else `None`.
    pub fn as_known(&self) -> Option<&AssocSet> {
        match self {
            AssocSetResult::Known(s) => Some(s),
            AssocSetResult::Unknown(_) => None,
        }
    }

    /// True when the result is [`AssocSetResult::Unknown`].
    pub fn is_unknown(&self) -> bool {
        matches!(self, AssocSetResult::Unknown(_))
    }

    /// The named cause when [`AssocSetResult::Unknown`], else `None`.
    pub fn unknown_cause(&self) -> Option<AssocUnknown> {
        match self {
            AssocSetResult::Known(_) => None,
            AssocSetResult::Unknown(c) => Some(*c),
        }
    }

    /// The stable cause string when [`AssocSetResult::Unknown`], else `None`.
    pub fn cause_str(&self) -> Option<&'static str> {
        self.unknown_cause().map(AssocUnknown::cause)
    }
}

/// Per-`Ast` memoisation cache of associated sets keyed by canonical
/// [`TypeId`]. Eliminates exponential blowup on deeply nested function types
/// (where `F_k = void(*)(F_{k-1}, F_{k-1})` would otherwise cost `2^depth`)
/// and avoids re-expanding repeated operand types across an AST walk.
#[derive(Default)]
pub(crate) struct AssocCache {
    types: FxHashMap<TypeId, Result<Rc<CachedAssoc>, AssocUnknown>>,
    pub(crate) work_steps: u64,
}

struct CachedAssoc {
    set: AssocSet,
    /// Maximum recursion depth strictly beneath this type.
    height: u32,
}

/// Computes the associated set of `types` from their canonical forms under
/// `[basic.lookup.argdep]/3` (`docs/wp/WP-176.md` decisions 3–4).
///
/// Fails closed with [`AssocSetResult::Unknown`] if any type cannot be
/// expanded.
///
/// Test and diagnostic use only (WP-191 fix round 3 N-a): this is the
/// walk's set alone, never cross-checked against Kiln's. Production code
/// uses [`OperatorExpr::assoc`](crate::written::OperatorExpr::assoc), which
/// goes through `cross_check_assoc`.
#[doc(hidden)]
pub fn associated_set(unit: &Unit<'_>, types: &[QualType]) -> AssocSetResult {
    associated_set_of_types(unit.ast(), types)
}

/// [`associated_set`] together with the exact count of `expand_type_cached`
/// visits (`work_steps`). Test and diagnostic use only (WP-235).
#[doc(hidden)]
pub fn associated_set_counted(unit: &Unit<'_>, types: &[QualType]) -> (AssocSetResult, u64) {
    let mut cache = AssocCache::default();
    let res = associated_set_of_types_cached(unit.ast(), types, &mut cache);
    (res, cache.work_steps)
}

/// [`associated_set`] directly over an [`Ast`]. Test and diagnostic use
/// only, as [`associated_set`].
#[doc(hidden)]
pub fn associated_set_of_types(ast: &Ast, types: &[QualType]) -> AssocSetResult {
    let mut cache = AssocCache::default();
    associated_set_of_types_cached(ast, types, &mut cache)
}

pub(crate) fn associated_set_of_types_cached(
    ast: &Ast,
    types: &[QualType],
    cache: &mut AssocCache,
) -> AssocSetResult {
    let mut in_progress = FxHashSet::default();
    let mut single: Option<Rc<CachedAssoc>> = None;
    let mut merged: Option<AssocBuilder> = None;

    for &t in types {
        let sub = match expand_type_cached(ast, t, 0, cache, &mut in_progress) {
            Ok(s) => s,
            Err(cause) => return AssocSetResult::Unknown(cause),
        };
        if sub.set.is_empty() {
            continue;
        }
        if let Some(b) = merged.as_mut() {
            b.extend_from(&sub.set);
        } else if let Some(prev) = single.as_ref() {
            if !Rc::ptr_eq(prev, &sub) {
                let mut b = AssocBuilder::default();
                b.extend_from(&prev.set);
                b.extend_from(&sub.set);
                merged = Some(b);
                single = None;
            }
        } else {
            single = Some(sub);
        }
    }

    let out = if let Some(b) = merged {
        b.finish()
    } else if let Some(s) = single {
        s.set.clone()
    } else {
        AssocSet::default()
    };
    AssocSetResult::Known(out)
}

/// Collects the operand types of `exprs` for ADL associated-set computation,
/// handling overload-set arguments (`f`, `&f`) as `[basic.lookup.argdep]/3`
/// and [`operator_exprs`](crate::written::operator_exprs) do.
pub fn collect_operand_types(ast: &Ast, exprs: &[ExprId]) -> Result<Vec<QualType>, AssocUnknown> {
    let mut types = Vec::with_capacity(exprs.len());
    for &e in exprs {
        collect_expr_types(ast, e, &mut types)?;
    }
    Ok(types)
}

/// Computes the associated set of operand expressions `exprs`, handling
/// overload-set arguments (`f`, `&f`) as `[basic.lookup.argdep]/3` (last
/// bullet) and Kiln `Sema::assoc_arg` do, reusing `cache`.
pub(crate) fn associated_set_of_exprs_cached(
    ast: &Ast,
    exprs: &[ExprId],
    cache: &mut AssocCache,
) -> AssocSetResult {
    let mut types: Vec<QualType> = Vec::with_capacity(exprs.len());
    for &e in exprs {
        if let Err(cause) = collect_expr_types(ast, e, &mut types) {
            return AssocSetResult::Unknown(cause);
        }
    }
    associated_set_of_types_cached(ast, &types, cache)
}

fn collect_expr_types(
    ast: &Ast,
    expr: ExprId,
    out: &mut Vec<QualType>,
) -> Result<(), AssocUnknown> {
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
            return Err(AssocUnknown::UnresolvedOverloadSet);
        }
        for raw_decl in decls {
            let decl = templated_or_self(ast, ast.strip_shadow(raw_decl));
            let Some(ty) = ast.decls.get(decl).ty() else {
                return Err(AssocUnknown::UnresolvedOverloadSet);
            };
            out.push(ty);
        }
        return Ok(());
    }
    out.push(node.ty());
    Ok(())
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

/// True when `c` is a class template specialisation (or member class of one)
/// whose definition was never instantiated in this translation unit.
///
/// Explicit specialisations forward-declared without a definition
/// (`template<> struct H<int>;`) are not implicitly instantiated by ADL
/// (`[temp.inst]/2`), so they are treated like incomplete non-template classes.
pub fn is_uninstantiated_specialization(ast: &Ast, c: DeclId) -> bool {
    if ast.definition(c).is_some() {
        return false;
    }
    if let Some((_, spec)) = ast.spec_info(c) {
        return spec.kind != SpecKind::ExplicitSpecialization;
    }
    if let Some((_, mspec)) = ast.member_spec_info(c) {
        return mspec.kind != SpecKind::ExplicitSpecialization;
    }
    false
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

/// Set-deduplicated builder preserving discovery order.
#[derive(Default)]
struct AssocBuilder {
    namespaces: Vec<DeclId>,
    classes: Vec<DeclId>,
    enums: Vec<DeclId>,
    seen_ns: FxHashSet<DeclId>,
    seen_cls: FxHashSet<DeclId>,
    seen_enum: FxHashSet<DeclId>,
}

impl AssocBuilder {
    fn finish(self) -> AssocSet {
        AssocSet { namespaces: self.namespaces, classes: self.classes, enums: self.enums }
    }

    fn extend_from(&mut self, other: &AssocSet) {
        for &ns in &other.namespaces {
            if self.seen_ns.insert(ns) {
                self.namespaces.push(ns);
            }
        }
        for &c in &other.classes {
            if self.seen_cls.insert(c) {
                self.classes.push(c);
            }
        }
        for &e in &other.enums {
            if self.seen_enum.insert(e) {
                self.enums.push(e);
            }
        }
    }

    fn add_namespace(&mut self, ast: &Ast, ns: DeclId, depth: u32) -> Result<(), AssocUnknown> {
        if depth > MAX_DEPTH {
            return Err(AssocUnknown::DepthLimit);
        }
        let ns = ast.primary_context(ns);
        if !self.seen_ns.insert(ns) {
            return Ok(());
        }
        self.namespaces.push(ns);
        // [basic.lookup.argdep]/3: an inline namespace adds its enclosing
        // namespace, and a namespace adds its inline child namespaces.
        if ast.decls.get(ns).kind() == DeclKind::Namespace
            && ast
                .decls
                .namespace(ast.first(ns))
                .is_some_and(crate::kiln::ast::decl::NamespaceData::is_inline)
            && let Some(p) = ast.decls.get(ns).ctx()
            && matches!(ast.decls.get(p).kind(), DeclKind::Namespace | DeclKind::TranslationUnit)
        {
            self.add_namespace(ast, p, depth + 1)?;
        }
        for &child in ast.lookup.inline_children(ns) {
            self.add_namespace(ast, child, depth + 1)?;
        }
        Ok(())
    }

    fn add_entity_ns(&mut self, ast: &Ast, d: DeclId) -> Result<(), AssocUnknown> {
        match innermost_namespace(ast, d) {
            Some(ns) => self.add_namespace(ast, ns, 0),
            None => Err(AssocUnknown::MissingNamespace),
        }
    }

    /// Adds class `c` (first declaration) and its enclosing namespace to the
    /// associated set without marking `c` as expanded.
    fn add_class_only(&mut self, ast: &Ast, c: DeclId) -> Result<(), AssocUnknown> {
        let f = ast.first(c);
        if self.seen_cls.insert(ast.entity_key(c)) {
            self.classes.push(f);
            self.add_entity_ns(ast, c)?;
        }
        Ok(())
    }

    fn add_enum_only(&mut self, ast: &Ast, e: DeclId) {
        let f = ast.first(e);
        if self.seen_enum.insert(ast.entity_key(e)) {
            self.enums.push(f);
        }
    }
}

/// Expands canonical type `t` with memoisation on `canon.ty()`.
///
/// Returns `Ok(Rc<CachedAssoc>)` containing the associated entities of `t`
/// alone and the maximum recursion height strictly beneath `t`. Fails closed
/// with `Err(AssocUnknown)` on any dependent, erroneous, undeduced,
/// uninstantiated, unsupported, or over-deep type.
fn expand_type_cached(
    ast: &Ast,
    t: QualType,
    depth: u32,
    cache: &mut AssocCache,
    in_progress: &mut FxHashSet<TypeId>,
) -> Result<Rc<CachedAssoc>, AssocUnknown> {
    cache.work_steps += 1;
    if depth > MAX_DEPTH {
        return Err(AssocUnknown::DepthLimit);
    }
    let canon = ast.types.canonical(t);
    let flags = ast.types.qflags(canon);
    if flags.intersects(
        TypeFlags::DEPENDENT
            | TypeFlags::CONTAINS_ERROR
            | TypeFlags::UNDEDUCED
            | TypeFlags::UNEXPANDED_PACK,
    ) {
        return Err(AssocUnknown::DependentOrError);
    }
    let tid = canon.ty();
    if let Some(entry) = cache.types.get(&tid) {
        return match entry {
            Ok(cached) => {
                if depth.saturating_add(cached.height) > MAX_DEPTH {
                    Err(AssocUnknown::DepthLimit)
                } else {
                    Ok(Rc::clone(cached))
                }
            }
            Err(cause) => Err(*cause),
        };
    }
    if !in_progress.insert(tid) {
        return Err(AssocUnknown::DepthLimit);
    }
    let res = compute_type_assoc(ast, tid, depth, cache, in_progress);
    in_progress.remove(&tid);
    match res {
        Ok(val) => {
            let rc = Rc::new(val);
            cache.types.insert(tid, Ok(Rc::clone(&rc)));
            Ok(rc)
        }
        Err(cause) => {
            // Do not cache `DepthLimit`, since the same type reached at a
            // shallower depth may succeed within `MAX_DEPTH`.
            if cause != AssocUnknown::DepthLimit {
                cache.types.insert(tid, Err(cause));
            }
            Err(cause)
        }
    }
}

fn compute_type_assoc(
    ast: &Ast,
    tid: TypeId,
    depth: u32,
    cache: &mut AssocCache,
    in_progress: &mut FxHashSet<TypeId>,
) -> Result<CachedAssoc, AssocUnknown> {
    match ast.types.view(tid) {
        // Compound types expanded recursively.
        TypeView::Pointer(inner)
        | TypeView::LValueRef(inner)
        | TypeView::RValueRef(inner)
        | TypeView::IncompleteArray(inner)
        | TypeView::VariableArray { elem: inner, .. }
        | TypeView::Atomic(inner)
        | TypeView::Complex(inner)
        | TypeView::Vector { elem: inner, .. }
        | TypeView::ExtQual { base: inner, .. } => {
            let sub = expand_type_cached(ast, inner, depth + 1, cache, in_progress)?;
            Ok(CachedAssoc { set: sub.set.clone(), height: sub.height + 1 })
        }
        TypeView::ConstantArray(a) => {
            let sub = expand_type_cached(ast, a.elem, depth + 1, cache, in_progress)?;
            Ok(CachedAssoc { set: sub.set.clone(), height: sub.height + 1 })
        }
        TypeView::Function(proto) => {
            let mut builder = AssocBuilder::default();
            let mut max_h = 0u32;
            let params: Vec<QualType> = ast.types.params(&proto).to_vec();
            for p in params {
                let sub = expand_type_cached(ast, p, depth + 1, cache, in_progress)?;
                max_h = max_h.max(sub.height + 1);
                builder.extend_from(&sub.set);
            }
            let ret = expand_type_cached(ast, proto.ret(), depth + 1, cache, in_progress)?;
            max_h = max_h.max(ret.height + 1);
            builder.extend_from(&ret.set);
            Ok(CachedAssoc { set: builder.finish(), height: max_h })
        }
        TypeView::MemberPointer { pointee, class } => {
            let cls =
                expand_type_cached(ast, QualType::from(class), depth + 1, cache, in_progress)?;
            let pt = expand_type_cached(ast, pointee, depth + 1, cache, in_progress)?;
            let mut builder = AssocBuilder::default();
            builder.extend_from(&cls.set);
            builder.extend_from(&pt.set);
            Ok(CachedAssoc { set: builder.finish(), height: cls.height.max(pt.height) + 1 })
        }
        // Class and enumeration types.
        TypeView::Record(d) => expand_record(ast, d, depth, cache, in_progress),
        TypeView::Enum(d) => {
            let mut builder = AssocBuilder::default();
            if let Some(p) = ast.decls.get(d).ctx()
                && is_class_kind(ast.decls.get(p).kind())
            {
                builder.add_class_only(ast, p)?;
            }
            builder.add_enum_only(ast, d);
            builder.add_entity_ns(ast, d)?;
            Ok(CachedAssoc { set: builder.finish(), height: 0 })
        }
        // Fundamental types with no associated entities.
        TypeView::BitInt { .. } => Ok(CachedAssoc { set: AssocSet::default(), height: 0 }),
        TypeView::Builtin(b) => match b {
            BuiltinType::Dependent
            | BuiltinType::Error
            | BuiltinType::Overload
            | BuiltinType::BoundMember
            | BuiltinType::BuiltinFn => Err(AssocUnknown::DependentOrError),
            BuiltinType::MetaInfo => {
                let mut builder = AssocBuilder::default();
                expand_meta_info(ast, &mut builder)?;
                Ok(CachedAssoc { set: builder.finish(), height: 0 })
            }
            _ => Ok(CachedAssoc { set: AssocSet::default(), height: 0 }),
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
        | TypeView::UnresolvedUsing(_) => Err(AssocUnknown::DependentOrError),
        // Sugar kinds should never survive `canonical()`; fail closed if one does.
        TypeView::Typedef { .. }
        | TypeView::Using { .. }
        | TypeView::Elaborated { .. }
        | TypeView::QualifiedArray { .. }
        | TypeView::SubstTemplateTypeParm { .. }
        | TypeView::Decltype { .. }
        | TypeView::Attributed { .. }
        | TypeView::Paren(_)
        | TypeView::Decayed { .. } => Err(AssocUnknown::UnsupportedTypeKind),
    }
}

/// `[basic.lookup.argdep]/3.2`: the class itself, its enclosing class if it is
/// a member, for a specialisation its template's namespace/enclosing class and
/// its own template arguments, and all direct and indirect base classes.
///
/// Computed independently per class `c` (and memoised on `c`'s canonical
/// `TypeId`), keeping "in the associated set" (`builder.seen_cls`) distinct
/// from "bases walked" (`bases_walked`) and "class expanded" (`cache.types`),
/// so reaching a class first as an enclosing class, base class, member enum's
/// class, or template-template argument's class never prevents expanding it
/// when it is also reached as a type.
fn expand_record(
    ast: &Ast,
    c: DeclId,
    depth: u32,
    cache: &mut AssocCache,
    in_progress: &mut FxHashSet<TypeId>,
) -> Result<CachedAssoc, AssocUnknown> {
    if depth > MAX_DEPTH {
        return Err(AssocUnknown::DepthLimit);
    }
    let mut builder = AssocBuilder::default();
    let mut max_h = 0u32;

    builder.add_class_only(ast, c)?;

    // Enclosing class if `c` is a member of a class.
    if let Some(p) = ast.decls.get(c).ctx()
        && is_class_kind(ast.decls.get(p).kind())
    {
        builder.add_class_only(ast, p)?;
    }

    // Class template specialisation: the template's namespace (and enclosing
    // class if a member template), and the specialisation's own template
    // arguments.
    if let Some((_, spec)) = ast.spec_info(c) {
        let tmpl = spec.template;
        if let Some(p) = ast.decls.get(tmpl).ctx()
            && is_class_kind(ast.decls.get(p).kind())
        {
            builder.add_class_only(ast, p)?;
        }
        builder.add_entity_ns(ast, tmpl)?;
        let arg_h = expand_args(ast, spec.args, depth + 1, cache, in_progress, &mut builder)?;
        max_h = max_h.max(arg_h + 1);
    }

    // Direct and indirect base classes (depth-first in base-specifier order).
    // Fail closed if `c` (or any base) is an uninstantiated class template
    // specialisation — Slip does not instantiate templates.
    let def = match ast.definition(c) {
        Some(def) => def,
        None if is_uninstantiated_specialization(ast, c) => {
            return Err(AssocUnknown::UninstantiatedSpecialization);
        }
        None => return Ok(CachedAssoc { set: builder.finish(), height: max_h }),
    };
    let mut bases_walked = FxHashSet::default();
    bases_walked.insert(ast.entity_key(c));
    let mut stack = vec![def];
    let mut visited_bases = 0u32;
    while let Some(x) = stack.pop() {
        let bases: Vec<QualType> = ast.decls.bases(x, &ast.lists).map(|b| b.ty).collect();
        for bt in bases {
            visited_bases += 1;
            if visited_bases > 4096 {
                return Err(AssocUnknown::DepthLimit);
            }
            if let Some(b) = ast.types.as_record(bt) {
                builder.add_class_only(ast, b)?;
                let bf = ast.entity_key(b);
                if bases_walked.insert(bf) {
                    match ast.definition(b) {
                        Some(bdef) => stack.push(bdef),
                        None if is_uninstantiated_specialization(ast, b) => {
                            return Err(AssocUnknown::UninstantiatedSpecialization);
                        }
                        None => {}
                    }
                }
            } else {
                // Dependent or unexpanded base class: fail closed.
                return Err(AssocUnknown::DependentOrError);
            }
        }
    }
    Ok(CachedAssoc { set: builder.finish(), height: max_h })
}

fn expand_args(
    ast: &Ast,
    list: ArgListId,
    depth: u32,
    cache: &mut AssocCache,
    in_progress: &mut FxHashSet<TypeId>,
    builder: &mut AssocBuilder,
) -> Result<u32, AssocUnknown> {
    if depth > MAX_DEPTH {
        return Err(AssocUnknown::DepthLimit);
    }
    let mut max_h = 0u32;
    let canon = ast.types.canonical_args(list);
    for a in ast.types.args(canon) {
        match a.view() {
            ArgView::Type(t) => {
                let sub = expand_type_cached(ast, t, depth + 1, cache, in_progress)?;
                max_h = max_h.max(sub.height + 1);
                builder.extend_from(&sub.set);
            }
            // Non-type template arguments do not contribute associated entities
            // ([basic.lookup.argdep]/3.2).
            ArgView::Value { .. } | ArgView::Expr { .. } | ArgView::Profile(_) => {}
            ArgView::Template(n) => {
                let h = expand_template_name(ast, n, depth + 1, builder)?;
                max_h = max_h.max(h + 1);
            }
            ArgView::Pack(p) => {
                let h = expand_args(ast, p, depth + 1, cache, in_progress, builder)?;
                max_h = max_h.max(h + 1);
            }
            // Dependent pack expansion or null placeholder: fail closed.
            ArgView::TemplateExpansion { .. } | ArgView::Null => {
                return Err(AssocUnknown::DependentOrError);
            }
        }
    }
    Ok(max_h)
}

fn expand_template_name(
    ast: &Ast,
    n: TemplateNameId,
    depth: u32,
    builder: &mut AssocBuilder,
) -> Result<u32, AssocUnknown> {
    if depth > MAX_DEPTH {
        return Err(AssocUnknown::DepthLimit);
    }
    match ast.types.template_name_view(n) {
        TemplateName::Template(d) => {
            if let Some(p) = ast.decls.get(d).ctx()
                && is_class_kind(ast.decls.get(p).kind())
            {
                builder.add_class_only(ast, p)?;
            }
            builder.add_entity_ns(ast, d)?;
            Ok(0)
        }
        TemplateName::Qualified { underlying, .. }
        | TemplateName::Using { underlying, .. }
        | TemplateName::SubstTemplateTemplateParm { replacement: underlying, .. } => {
            let h = expand_template_name(ast, underlying, depth + 1, builder)?;
            Ok(h + 1)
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
        | TemplateName::SpliceProfile(_) => Err(AssocUnknown::DependentOrError),
    }
}

/// `[basic.lookup.argdep]/3.1` (P2996R13): `std::meta::info` associates
/// `std::meta::operators` and namespace `std::meta`. Fails closed if
/// `std::meta` is not declared in the AST.
fn expand_meta_info(ast: &Ast, builder: &mut AssocBuilder) -> Result<(), AssocUnknown> {
    let syms = ast.symbols();
    let Some(std_sym) = syms.get("std") else {
        return Err(AssocUnknown::MissingStdMeta);
    };
    let Some(std_ns) = ast
        .lookup_local(ast.tu, DeclName::ident(std_sym))
        .iter()
        .find(|&d| ast.decls.get(d).kind() == DeclKind::Namespace)
    else {
        return Err(AssocUnknown::MissingStdMeta);
    };
    let Some(meta_sym) = syms.get("meta") else {
        return Err(AssocUnknown::MissingStdMeta);
    };
    let Some(meta_ns) = ast
        .lookup_local(std_ns, DeclName::ident(meta_sym))
        .iter()
        .find(|&d| ast.decls.get(d).kind() == DeclKind::Namespace)
    else {
        return Err(AssocUnknown::MissingStdMeta);
    };
    let meta_ns = ast.primary_context(meta_ns);
    if let Some(ops_sym) = syms.get("operators")
        && let Some(e) = ast
            .lookup_local(meta_ns, DeclName::ident(ops_sym))
            .iter()
            .find(|&d| ast.decls.get(d).kind() == DeclKind::Enum)
    {
        builder.add_enum_only(ast, e);
    }
    builder.add_namespace(ast, meta_ns, 0)
}
