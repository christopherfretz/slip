//! AST walk and Kiln KM1 adapter for operator expressions with class,
//! enumeration, or dependent-overloadable operands (`docs/wp/WP-176.md`
//! decisions 3–5; `docs/wp/WP-191.md` item 3;
//! `docs/design/09-namespace-migration.md` §6.2 rule R6b).
//!
//! At Kiln pin `fd3b10ed0` (Kiln KM1 = WP-2920 + WP-3701, KS9 = WP-3704,
//! WP-3722), Kiln's written-reference table (`spec/ast.md` §18.13) records
//! `how=adl/both/member/builtin`, `udir=`, and the ADL associated set on
//! non-member operator rows and on built-in operator selections
//! (`REF_BUILTIN = 64`), plus per-specialization `SpecRef` rows for
//! instantiated templates.
//!
//! Kiln's operator rows are the primary source of callee, `how`, `udir`,
//! `found_in`, `using_shadow`, `rewritten`/`reversed`, and the ADL associated
//! set where present. The AST tree walk stays as a **release fail-closed
//! cross-check**: any disagreement between Kiln's row and the walk (including
//! Kiln WP-3730's smaller ADL set when a class is first reached as an
//! enclosing class) yields `Unknown` in release builds, never only under
//! `debug_assert!`.
//!
//! Template instantiations are walked in Phase 2 (after written code and
//! template patterns populate `seen_exprs`), using Kiln §21.2 instantiated
//! extents and `SpecRef` rows so shared non-dependent pattern expressions are
//! not duplicated while rebuilt instantiated operators are emitted with
//! `OperatorExpr::spec = Some(spec)`.
//!
//! ## Expression kinds walked
//!
//! - `CXXOperatorCallExpr`: overloaded binary, unary, subscript, call, arrow,
//!   comma, assignment, compound assignment, and `operator co_await` calls
//!   (excluding synthesized calls inside range-for, defaulted comparisons,
//!   `co_yield`, and rewritten comparisons' inner semantic calls).
//! - `CXXRewrittenBinaryOperator`: rewritten comparisons (`a != b` via
//!   `operator==`, `a < b` via `operator<=>`, and reversed synthesized forms),
//!   including a second entry when `(a <=> b) @ 0` also invokes an overloaded
//!   comparison operator.
//! - `BinaryOperator` (all `BinaryOp` except non-overloadable `PtrMemD` `.*`):
//!   built-in or dependent binary operators with an overloadable operand.
//! - `CompoundAssignOperator`: built-in or dependent compound assignment with
//!   an overloadable operand.
//! - `UnaryOperator` (all `UnaryOp` except non-overloadable `Real`, `Imag`,
//!   `Extension`, `Coawait`): built-in or dependent unary operators with an
//!   overloadable operand.
//! - `ArraySubscriptExpr`: built-in or dependent subscript `a[b]` with an
//!   overloadable operand (e.g. a class converting to a pointer, or an enum
//!   index).
//! - `CallExpr` (excluding `UserDefinedLiteral`): surrogate calls through a
//!   class's conversion function to pointer/reference-to-function, and
//!   dependent calls whose callee is not a function name and could overload.
//! - `CXXDependentScopeMemberExpr` (with `->`): dependent arrow access whose
//!   base could be a class.
//! - `CXXFoldExpr`: fold-expressions with an overloadable or dependent operand.
//! - `CoawaitExpr` (explicit only) and `DependentCoawaitExpr`: explicit
//!   `co_await e` selecting `operator co_await`, built-in awaiter on a class
//!   or enum operand, or dependent `co_await`.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::Unit;
use crate::kiln::ast::Ast;
use crate::kiln::ast::attr::AttrKind;
use crate::kiln::ast::decl::{
    DeclFlags, DeclKind, Defaulted, DefinitionBits, FriendTarget, InitStyle, VarPlaceholder,
};
use crate::kiln::ast::expr::{BinaryOp, CastKind, ExprFlags, ExprKind, GenericControl, UnaryOp};
use crate::kiln::ast::ids::{
    AttrId, DeclId, ExprId, NnsId, QualType, RawId, StmtId, TemplateNameId,
};
use crate::kiln::ast::names::OverloadedOperator as OO;
use crate::kiln::ast::stmt::StmtKind;
use crate::kiln::ast::templates::{PatternMemInitArgs, Requirement, SpecKind};
use crate::kiln::ast::types::{ArgView, Nns, TypeFlags, TypeKind, TypeView};
use crate::kiln::ast::written_refs::{
    PatternNode, REF_BUILTIN, REF_DEPENDENT, REF_GROUP, REF_MEMBER, REF_REVERSED, REF_REWRITTEN,
    REF_UNRESOLVED, RefRole, SPEC_BUILTIN, SpecRef, SpecRefId, WrittenRef, WrittenRefId,
    WrittenRefs,
};
use crate::kiln::source::fx::FxHashMap;
use crate::kiln::source::{Loc, Span};
use crate::ranges::unit_order;
use crate::written::{
    AssocSet, AssocSetResult, AssocUnknown, FoundScope, Lookup, UsingShadow, found_scope_of,
    is_builtin_operator_entry, scope_of_decl, using_shadow_of,
};
#[cfg(test)]
use crate::written::{DetailedRef, all_written_refs};
use crate::written_assoc::{AssocCache, associated_set_of_exprs_cached};

/// Cause reported on [`OperatorCallee::Unknown`] when an overloaded operator
/// expression walked in the AST has no matching Kiln `Role::Operator` row.
pub const CAUSE_NO_KILN_ROW: &str = "operator/no-kiln-row";

/// Cause reported on [`OperatorCallee::Unknown`] when a built-in operator
/// expression walked in the AST unexpectedly collides with a Kiln
/// `Role::Operator` row at the same location.
pub const CAUSE_UNEXPECTED_KILN_ROW: &str = "operator/unexpected-kiln-row";

/// Cause reported on [`OperatorCallee::Unknown`] when a Kiln `Role::Operator`
/// entry carries unmapped flags or an inconsistent entity/lookup shape that
/// Slip cannot place (WP-191 item 2, fail-closed).
pub const CAUSE_UNPLACEABLE_KILN_ROW: &str = "operator/unplaceable-kiln-row";

/// Cause reported on [`OperatorCallee::Unknown`] when Kiln's KM1 operator row
/// disagrees with Slip's AST walk in release (WP-191 item 3, fail-closed).
pub const CAUSE_KILN_WALK_DISAGREEMENT: &str = "operator/kiln-walk-disagreement";

/// Cause reported on [`OperatorCallee::Unknown`] when an operator expression
/// has no valid written extent (WP-191 Decision 5 / KS9).
pub const CAUSE_NO_EXTENT: &str = "operator/no-extent";

/// Cause reported on [`OperatorCallee::Unknown`] when a `CXXOperatorCallExpr`
/// is unexpectedly type-dependent during the walk.
pub const CAUSE_DEPENDENT_OPERATOR_CALL: &str = "operator/dependent-operator-call";

/// Cause reported on [`OperatorCallee::Unknown`] when an overloaded operator
/// call or rewritten comparison's callee expression has no resolved declaration.
pub const CAUSE_UNRESOLVED_CALLEE: &str = "operator/unresolved-callee";

/// Cause reported on [`OperatorCallee::Unknown`] when Kiln recorded a
/// per-specialization (`SpecRef`) `Role::Operator` row that Phase 2 did not
/// match to a walked instantiated AST expression (e.g. an unqueued
/// instantiation kind, a fold's `+` token whose inner combinations are at
/// `...`, or a constraint/requires satisfaction check; WP-191 SF4 fail-closed).
pub const CAUSE_UNWALKED_SPEC_ROW: &str = "operator/unwalked-spec-row";

/// Cause reported on [`OperatorCallee::Unknown`] when Kiln recorded a
/// main-table `REF_DEPENDENT` `Role::Operator` entry (a dependent operator
/// in a template pattern, §18.13.6) at a token Phase 1 never visited, so
/// the unit has an operator the walk cannot account for (WP-191 fix round
/// 2 SF-5, fail-closed).
pub const CAUSE_UNWALKED_DEPENDENT_ROW: &str = "operator/unwalked-dependent-row";

/// Cause reported on [`OperatorCallee::Unknown`] when Kiln recorded a
/// non-dependent main-table `Role::Operator` entry (a resolved, built-in or
/// unresolved row outside any template pattern's dependent operators) at a
/// token Phase 1 never visited (WP-191 fix round 3 MF-1, fail-closed): an
/// operator in a position the walk does not reach, such as the width of a
/// non-dependent `_BitInt(e)`, which no AST node keeps.
pub const CAUSE_UNWALKED_MAIN_ROW: &str = "operator/unwalked-main-row";

/// Cause reported on [`OperatorCallee::Unknown`] for a function
/// specialization (a constructor template's or a deduction guide's) whose
/// pattern's `explicit(bool)` holds dependent operators: Kiln records no
/// `SpecRef` row for them when the condition depends on the function
/// template's own parameters (Kiln K5), so the operators that decided the
/// specialization's explicitness are unaccounted for (WP-191 fix round 3
/// MF-2, fail-closed). One entry per such operator, keyed on the
/// specialization.
pub const CAUSE_EXPLICIT_SPEC_NO_ROW: &str = "operator/explicit-spec-no-row";

/// Cause reported on [`OperatorCallee::Unknown`] at a copy-initialization
/// with class template argument deduction (a variable whose type is a
/// deduced class type and whose initializer is `= e`, `= {...}` or absent,
/// or a template parameter of deduced class type) in a unit where some
/// constructor or deduction guide has a value-dependent `explicit(expr)`
/// (WP-191 fix round 4 SL-d1, Kiln K6, fail-closed). Kiln's synthesized
/// deduction guides (an alias template's, the implicit guides of
/// constructors, the guides of inherited constructors) carry no
/// explicit-specifier expression and no link to the guide or constructor
/// they were formed from, so the operators that decide whether such a guide
/// is a candidate have no entry and no row. One entry per site, at the
/// declared name, keyed on the specialization being walked (`None` outside
/// one). Until Kiln K6 is at the pin.
pub const CAUSE_SYNTH_GUIDE_EXPLICIT: &str = "operator/synth-guide-explicit.k6";

/// All `WrittenRef::flags` bits mapped by Slip at this Kiln pin.
const KNOWN_REF_FLAGS: u8 = REF_DEPENDENT
    | REF_UNRESOLVED
    | REF_MEMBER
    | REF_REWRITTEN
    | REF_REVERSED
    | REF_GROUP
    | REF_BUILTIN;

/// All `SpecRef::flags` bits mapped by Slip at this Kiln pin.
const KNOWN_SPEC_FLAGS: u8 =
    REF_UNRESOLVED | REF_MEMBER | REF_REWRITTEN | REF_REVERSED | SPEC_BUILTIN;

/// The syntactic form of a walked operator expression
/// (`docs/wp/WP-176.md` decision 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OperatorKind {
    /// Binary operator (including assignment and compound assignment,
    /// excluding non-overloadable `.*`).
    Binary,
    /// Prefix or postfix unary operator.
    Unary,
    /// Subscript `a[b]`.
    Subscript,
    /// Function call operator `f(x)` or surrogate call through a conversion
    /// function.
    Call,
    /// Member access through overloaded `operator->` (or dependent `->`).
    Arrow,
    /// Rewritten comparison (`a != b` via `operator==`, `a < b` via
    /// `operator<=>`, or a reversed candidate).
    RewrittenComparison,
    /// Fold-expression `(e + ...)` with an overloadable or dependent operand.
    Fold,
    /// Explicit `co_await e`.
    Coawait,
    /// Synthesized fail-closed entry for an unmatched Kiln `SpecRef` operator
    /// row whose pattern expression kind was not mapped in Phase 1.
    Unknown,
}

/// What an operator expression resolved to (`docs/wp/WP-176.md` decisions 3
/// and 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OperatorCallee {
    /// A user-declared (or implicit/defaulted) operator or conversion
    /// function. When Kiln recorded a `Role::Operator` row, every provenance
    /// field comes from Kiln's row.
    Function {
        /// The selected declaration.
        decl: DeclId,
        /// How lookup found it (`Member`, `Adl`, `Unqualified`, …).
        how: Lookup,
        /// The using-directive it was found through, if any.
        using_directive: Option<DeclId>,
        /// The scope it was found in.
        found_in: FoundScope,
        /// If found through a using-declaration, the shadow and underlying
        /// declaration.
        using_shadow: Option<UsingShadow>,
        /// Selected via a rewritten comparison candidate (`REF_REWRITTEN`).
        rewritten: bool,
        /// Selected via a reversed synthesized candidate (`REF_REVERSED`).
        reversed: bool,
    },
    /// A built-in operator candidate (Kiln records no row for it).
    Builtin,
    /// Dependent operator in a template pattern (resolved per instantiation).
    Dependent,
    /// Fail-closed fallback when the walk cannot determine lookup provenance
    /// without guessing (e.g. `"operator/no-kiln-row"` when no Kiln
    /// `Role::Operator` row matched in a release build).
    Unknown(&'static str),
}

/// One operator expression with an operand of class, enumeration, or
/// dependent-overloadable type, yielded by [`operator_exprs`]
/// (`docs/wp/WP-176.md` decisions 3–5; WP-191 item 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperatorExpr {
    /// The AST expression node, or `None` when synthesized fail-closed from an
    /// unmatched Kiln `SpecRef` row that Phase 2 did not walk
    /// (`CAUSE_UNWALKED_SPEC_ROW`).
    pub expr: Option<ExprId>,
    /// When this operator expression lies inside a template instantiation
    /// (resolved via Kiln §21.2 instantiated extents and `SpecRef` rows,
    /// WP-191 item 3 / WP-176 SF1), the specialization declaration; `None`
    /// for written non-instantiated code and template patterns.
    pub spec: Option<DeclId>,
    /// Syntactic form of the operator expression.
    pub kind: OperatorKind,
    /// Source span of the full operator expression (`[begin, end)`).
    pub expr_range: Span,
    /// Source span of the operator token itself (Kiln row's `range` when one
    /// exists, else `[op_loc, token_end(op_loc))`).
    pub op_range: Span,
    /// The selected callee, or [`OperatorCallee::Builtin`] /
    /// [`OperatorCallee::Dependent`] / [`OperatorCallee::Unknown`].
    pub callee: OperatorCallee,
    /// Associated set from Kiln's KM1 row where present (cross-checked in
    /// release against Slip's canonical operand-type walk; any disagreement
    /// fails closed with [`AssocSetResult::Unknown`]), else from the walk.
    pub assoc: AssocSetResult,
}

/// Extracts the unconverted written operand expressions of an overloaded
/// operator AST node (`CXXOperatorCallExpr`, `CXXRewrittenBinaryOperator`,
/// or explicit `CoawaitExpr`), unpeeling implicit conversions and copy
/// constructions exactly as [`operator_exprs`] does.
///
/// Returns `(callee_hint, operands)` or `None` for non-operator expression kinds.
pub fn operator_expr_operands(ast: &Ast, e: ExprId) -> Option<(Option<DeclId>, Vec<ExprId>)> {
    let ex = &ast.exprs;
    match ex.get(e).kind() {
        ExprKind::CXXOperatorCallExpr => {
            let callee = callee_decl(ast, ex.callee(e));
            let operands: Vec<ExprId> = ast
                .lists
                .iter::<ExprId>(ex.call_args(e))
                .filter(|&a| ex.get(a).kind() != ExprKind::CXXDefaultArgExpr)
                .map(|a| unpeel_implicit(ast, a))
                .collect();
            Some((callee, operands))
        }
        ExprKind::CXXRewrittenBinaryOperator => {
            let (_, list) = ex.rewritten_written(e);
            let operands: Vec<ExprId> =
                ast.lists.iter::<ExprId>(list).map(|a| unpeel_implicit(ast, a)).collect();
            let callee = rewritten_calls(ast, e, ex.get(e).loc())
                .and_then(|(first, _, _)| callee_decl(ast, ex.callee(first)));
            Some((callee, operands))
        }
        ExprKind::CoawaitExpr if !ex.coawait_is_implicit(e) => {
            let op = unpeel_implicit(ast, ex.coawait_operand(e, &ast.lists));
            Some((None, vec![op]))
        }
        _ => None,
    }
}

/// Walks the written AST of `unit` (and template instantiations via Kiln §21.2
/// instantiated extents) and yields every operator expression with an operand
/// of class, enumeration, or dependent-overloadable type
/// (`docs/wp/WP-176.md` decisions 3–5; WP-191 item 3).
///
/// Returns an empty list when `unit` was parsed without `ParseOptions::written`
/// (matching [`crate::written::written_refs`]).
pub fn operator_exprs(unit: &Unit<'_>) -> Vec<OperatorExpr> {
    let ast = unit.ast();
    if !ast.written_refs.is_on() {
        return Vec::new();
    }
    let mut walker = OpWalker::new(unit);
    walker.walk_tu();
    walker.out
}

/// One resolved Kiln `Role::Operator` entry (main table or `SpecRef`) indexed
/// for O(1) lookup by operator token start location (`range.lo`).
#[derive(Clone)]
struct KilnOpRow {
    spec_id: Option<SpecRefId>,
    range: Span,
    entity: DeclId,
    how: Lookup,
    using_directive: Option<DeclId>,
    found_in: FoundScope,
    using_shadow: Option<UsingShadow>,
    adl: Option<AssocSet>,
    rewritten: bool,
    reversed: bool,
}

impl KilnOpRow {
    fn to_callee(&self) -> OperatorCallee {
        OperatorCallee::Function {
            decl: self.entity,
            how: self.how,
            using_directive: self.using_directive,
            found_in: self.found_in,
            using_shadow: self.using_shadow,
            rewritten: self.rewritten,
            reversed: self.reversed,
        }
    }
}

/// One Kiln built-in `Role::Operator` entry (`REF_BUILTIN` in the main table
/// or `SPEC_BUILTIN` in `SpecRef`; Kiln WP-3701).
#[derive(Clone)]
struct KilnBuiltinRow {
    spec_id: Option<SpecRefId>,
    range: Span,
    adl: Option<AssocSet>,
}

/// A Phase 1 fold-expression (WP-191 fix round 2 MF-C): its operator
/// tokens and the extents of its written operands (a pattern and, for a
/// binary fold, the init).
struct FoldInfo {
    tokens: Vec<Loc>,
    operands: Vec<Span>,
}

/// The class template placeholder (CTAD) `ty` is, through `Elaborated`,
/// `Paren` and `Attributed` sugar: its template name and deduced type
/// (WP-191 fix round 4 SL-d1).
fn ctad_placeholder(ast: &Ast, ty: QualType) -> Option<(TemplateNameId, Option<QualType>)> {
    let mut t = ty;
    for _ in 0..16 {
        match ast.types.view(t.ty()) {
            TypeView::Elaborated { named, .. } => t = named,
            TypeView::Paren(inner) => t = inner,
            TypeView::Attributed { modified, .. } => t = modified,
            TypeView::DeducedTemplateSpecialization { name, deduced } => {
                return Some((name, deduced));
            }
            _ => return None,
        }
    }
    None
}

/// True unless class template `t`'s definition is known not to inherit
/// constructors (`DefinitionBits::HAS_INHERITED_CTOR`; WP-191 fix round 4
/// SL-d1).
fn inherits_ctors(ast: &Ast, t: DeclId) -> bool {
    let Some(def) = ast.template_info(t).and_then(|ti| ti.pattern).and_then(|p| ast.definition(p))
    else {
        return true;
    };
    ast.decls.record(def).is_none_or(|r| r.defn.contains(DefinitionBits::HAS_INHERITED_CTOR))
}

/// WP-191 fix round 4 SL-d1 (Kiln K6): the copy-initializations with
/// class template argument deduction that could consider a guide Kiln
/// synthesized from a constructor or deduction guide whose
/// explicit-specifier is value- or type-dependent. Empty when the unit
/// holds no such constructor or guide. `operator_exprs` gives each an
/// `Unknown(CAUSE_SYNTH_GUIDE_EXPLICIT)` entry, and the digest refuses a
/// translation unit that has one (`k6_tu_refused`, fix round 5).
///
/// Kiln's synthesized guides carry no explicit-specifier expression and
/// the AST holds no link from one to the guide or constructor it was
/// formed from, so the refusal is by unit, not by guide:
/// - a deduction through an alias template, or through a template
///   template parameter or a name that resolves to no class template, is
///   refused when any such constructor or guide exists (an alias
///   template's guides are formed from every guide of its target);
/// - a deduction for a class template is refused when any such
///   constructor exists (its implicit guides), or when any such guide
///   exists and the class inherits constructors (P2582: its base's
///   guides, transformed). A user-written guide of the class itself is
///   specialized when it is a candidate, and fails closed there
///   (`emit_explicit_spec_no_row`).
///
/// Only copy-initialization reads a guide's explicit-specifier
/// ([over.match.class.deduct]/2, [over.match.copy], [over.match.list]): a
/// variable initialized by `= e`, `= {...}` or with no initializer
/// (`InitStyle::C`), and a template parameter of deduced class type,
/// whose argument copy-initializes it ([temp.arg.nontype]/1). A variable
/// whose deduction waits on a dependent initializer (`deduced =
/// DEPENDENT`) deduces in its instantiation, a variable of its own. A
/// variable declared `auto` whose initializer's type is a deduced class
/// type deduced it in that expression (`GA(e)`, direct-initialization).
#[must_use]
pub fn synth_guide_explicit_sites(ast: &Ast) -> Vec<DeclId> {
    let (mut ctor_src, mut guide_src) = (false, false);
    for (d, &x) in ast.decls.cold.explicit_expr.iter() {
        let n = ast.exprs.get(x);
        if !(n.is_value_dependent() || n.is_type_dependent()) {
            continue;
        }
        match ast.decls.get(d).kind() {
            DeclKind::CXXConstructor => ctor_src = true,
            DeclKind::CXXDeductionGuide => guide_src = true,
            _ => {}
        }
    }
    let mut out = Vec::new();
    if !ctor_src && !guide_src {
        return out;
    }
    let count = u32::try_from(ast.decls.len()).unwrap_or(u32::MAX);
    for raw in 1..=count {
        let d = DeclId::new(raw);
        let n = ast.decls.get(d);
        let copy_init = n.kind() == DeclKind::NonTypeTemplateParm
            || ast.decls.var(d).is_some_and(|v| {
                v.spec.init_style() == InitStyle::C && v.spec.placeholder() == VarPlaceholder::None
            });
        if !copy_init {
            continue;
        }
        let Some((name, deduced)) = n.ty().and_then(|t| ctad_placeholder(ast, t)) else {
            continue;
        };
        if deduced == Some(QualType::DEPENDENT) {
            continue;
        }
        let affected = match ast.types.template_decl(name) {
            Some(t) if ast.decls.get(t).kind() == DeclKind::ClassTemplate => {
                ctor_src || (guide_src && inherits_ctors(ast, t))
            }
            _ => true,
        };
        if affected {
            out.push(d);
        }
    }
    out
}

/// WP-191 fix round 5 SL-e1 (Kiln K-e1): each explicit specialization of
/// a constructor or conversion function template whose template's
/// explicit-specifier is value- or type-dependent, with that
/// explicit-specifier expression. The specialization keeps the specifier,
/// evaluated for its arguments; Kiln treats it as not explicit. The
/// expression is the template pattern's, or that of the declaration it
/// was instantiated from (a member template of a class template
/// specialization; at most 64 steps).
#[must_use]
pub fn dependent_explicit_specializations(ast: &Ast) -> Vec<(DeclId, ExprId)> {
    let mut out = Vec::new();
    let count = u32::try_from(ast.decls.len()).unwrap_or(u32::MAX);
    for raw in 1..=count {
        let d = DeclId::new(raw);
        if !matches!(ast.decls.get(d).kind(), DeclKind::CXXConstructor | DeclKind::CXXConversion) {
            continue;
        }
        let Some((_, info)) = ast.spec_info(d) else { continue };
        if info.kind != SpecKind::ExplicitSpecialization {
            continue;
        }
        let Some(mut cur) = ast.template_info(info.template).and_then(|ti| ti.pattern) else {
            continue;
        };
        for _ in 0..64 {
            if let Some(&x) = ast.decls.cold.explicit_expr.get(cur) {
                let n = ast.exprs.get(x);
                if n.is_value_dependent() || n.is_type_dependent() {
                    out.push((d, x));
                }
                break;
            }
            match ast.instantiated_from(cur) {
                Some(n) if n != cur => cur = n,
                _ => break,
            }
        }
    }
    out
}

/// WP-191 fix round 5 (Kiln K6 and K-e1): whether the digest refuses the
/// whole translation unit: it holds a copy-initialization CTAD site
/// [`synth_guide_explicit_sites`] gives, or an explicit specialization
/// [`dependent_explicit_specializations`] gives. A dependent
/// explicit-specifier alone (`std::pair`'s and `std::tuple`'s converting
/// constructors) refuses nothing.
#[must_use]
pub fn k6_tu_refused(ast: &Ast) -> bool {
    !synth_guide_explicit_sites(ast).is_empty()
        || !dependent_explicit_specializations(ast).is_empty()
}

fn is_alloc_operator(ast: &Ast, decl: DeclId) -> bool {
    matches!(
        ast.decls.get(decl).name().as_operator(),
        Some(OO::New | OO::ArrayNew | OO::Delete | OO::ArrayDelete)
    )
}

/// Cross-checks Kiln's KM1 associated set (when present on the operator row)
/// against Slip's canonical operand-type walk in release builds (WP-191 item 3).
///
/// When Kiln supplies an ADL set:
/// - If Slip's walk agrees on the exact element sets (namespaces, classes,
///   enums), Kiln's row is returned as the primary source.
/// - On ANY disagreement (including Kiln WP-3730's too-small set or a walk
///   `Unknown`), fails closed with
///   [`AssocSetResult::Unknown`]`(`[`AssocUnknown::KilnWalkDisagreement`]`)`.
///
/// When Kiln supplies no ADL set (WP-191 fix round 2 MF-A):
/// - for a member-only operator (`=`, `[]`, `()`, `->`, a surrogate call),
///   whose non-member candidate set is empty (`[over.match.oper]/3.2`,
///   `[over.call.object]`), so that no argument-dependent lookup ever runs,
///   Slip's walk result (on the unconverted operands) is returned: the set
///   cannot change which function the operator selects;
/// - for every other operator (a member `operator==` / `+` / `<=>`, a
///   built-in `co_await`, …) non-member ADL did run, and a set resting on the
///   walk alone is not trusted:
///   [`AssocSetResult::Unknown`]`(`[`AssocUnknown::NoKilnSet`]`)`.
fn cross_check_assoc(
    kiln_adl: Option<&AssocSet>,
    walk_assoc: AssocSetResult,
    member_only: bool,
) -> AssocSetResult {
    match kiln_adl {
        Some(kiln_set) => match walk_assoc {
            AssocSetResult::Known(ref walk_set) if kiln_set.same_elements(walk_set) => {
                AssocSetResult::Known(kiln_set.clone())
            }
            _ => AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
        },
        None if member_only => walk_assoc,
        None => AssocSetResult::Unknown(AssocUnknown::NoKilnSet),
    }
}

/// True when the operator expression `e` of form `kind` is member-only: `=`,
/// `[]`, `->` (`[over.match.oper]/3.2`: "the set of non-member candidates is
/// empty") or a function call / surrogate call on a class object
/// (`[over.call.object]`: member `operator()` and conversion functions only).
/// No argument-dependent lookup runs for these.
fn is_member_only_operator(ast: &Ast, e: ExprId, kind: OperatorKind) -> bool {
    let ex = &ast.exprs;
    match kind {
        OperatorKind::Subscript | OperatorKind::Call | OperatorKind::Arrow => true,
        OperatorKind::Binary => match ex.get(e).kind() {
            ExprKind::CXXOperatorCallExpr => ex.operator_call_op(e) == OO::Equal,
            ExprKind::BinaryOperator => ex.binary_op(e) == BinaryOp::Assign,
            _ => false,
        },
        OperatorKind::Unary
        | OperatorKind::RewrittenComparison
        | OperatorKind::Fold
        | OperatorKind::Coawait
        | OperatorKind::Unknown => false,
    }
}

enum WorkItem {
    Decl(DeclId),
    Stmt(StmtId),
    Expr(ExprId),
    /// Phase 1 brackets around a pattern's `explicit(bool)` expression
    /// (WP-191 fix round 3 MF-2): the entries pushed between them are the
    /// operators written in it.
    ExplicitBegin(ExprId),
    ExplicitEnd(ExprId),
}

struct OpWalker<'a, 'u> {
    unit: &'a Unit<'u>,
    ast: &'a Ast,
    /// Resolved main-table Kiln `Role::Operator` entries keyed by `range.lo`.
    kiln_ops: HashMap<Loc, Vec<KilnOpRow>>,
    /// Built-in main-table Kiln `Role::Operator` entries (`REF_BUILTIN`) keyed
    /// by `range.lo`.
    kiln_builtin_ops: HashMap<Loc, Vec<KilnBuiltinRow>>,
    /// Main-table `Role::Operator` token starts with malformed/unplaceable
    /// Kiln rows (fail closed in release).
    kiln_unplaceable_ops: HashSet<Loc>,
    /// All resolved main-table Kiln `Role::Operator` comma entries (for
    /// fallback matching of cast-parenthesized commas `(void)(m, 4)` where the
    /// AST node's `loc` is `(` while Kiln's row is at `,`).
    kiln_comma_rows: Vec<KilnOpRow>,
    /// All resolved main-table Kiln `operator()` / surrogate conversion /
    /// `operator->` rows
    /// (WP-191 fix round 2 SF-2: the Phase 2 duplicate check of a
    /// non-dependent call copied during substitution, whose `loc` is
    /// `begin_loc(callee)` while the row is at `(`).
    kiln_call_rows: Vec<KilnOpRow>,
    /// Resolved `SpecRef` operator rows keyed by `(spec, entry.range.lo)`.
    kiln_spec_ops: HashMap<(DeclId, Loc), Vec<KilnOpRow>>,
    /// Built-in `SpecRef` operator rows (`SPEC_BUILTIN`) keyed by
    /// `(spec, entry.range.lo)`.
    kiln_spec_builtins: HashMap<(DeclId, Loc), Vec<KilnBuiltinRow>>,
    /// Unplaceable `SpecRef` operator rows keyed by `(spec, entry.range.lo)`.
    kiln_spec_unplaceable: HashSet<(DeclId, Loc)>,
    /// Resolved `SpecRef` comma operator rows keyed by `spec` (for fallback
    /// matching of cast-parenthesised commas `(void)(m, 4)` inside template
    /// instantiations).
    kiln_spec_comma_rows: HashMap<DeclId, Vec<KilnOpRow>>,
    /// Resolved `SpecRef` call (`operator()` / surrogate conversion /
    /// `operator->`) rows keyed
    /// by `spec` (for fallback matching of instantiated dependent calls whose
    /// `CXXOperatorCallExpr.loc()` is `begin_loc(callee)` while Kiln's row is
    /// at `(`).
    kiln_spec_call_rows: HashMap<DeclId, Vec<KilnOpRow>>,
    /// Declarations that own at least one non-allocation `Role::Operator`
    /// `SpecRef` row (used in Phase 2 to switch `current_spec` onto NSDMI
    /// `Field`s and other per-member spec keys).
    kiln_spec_decls: HashSet<DeclId>,
    /// `SpecRefId`s matched during Phase 2 (used by the SF4 end-of-walk
    /// cross-check so any unwalked `SpecRef` fails closed).
    matched_spec_ids: HashSet<SpecRefId>,
    /// `(row_spec, op_loc)` keys of operators Phase 2 visited and found
    /// non-overloadable (no class or enum operand: `int + int`, `ptr->m`,
    /// `fn_ptr(x)`, `.*`, a fold applying no operator). WP-191 fix round 2
    /// MF-C: only these excuse a `SPEC_BUILTIN` row with `adl == None` from
    /// `emit_unmatched_spec_rows`.
    spec_nonoverloadable: HashSet<(DeclId, Loc)>,
    /// Phase 1 fold-expressions by their `(` (the `ParenExpr` an expanded
    /// fold is wrapped in, Kiln §21.2): the fold's operator tokens (Kiln's
    /// `PatternNode::Oper` entries) and its written operands' extents
    /// (WP-191 fix round 2 MF-C).
    fold_info: HashMap<Loc, FoldInfo>,
    /// Operator tokens Phase 1 visited (an entry, a non-overloadable
    /// operator, a fold's tokens, a dependent `->`): the main-table
    /// `REF_DEPENDENT` rows they account for (WP-191 fix round 2 SF-5).
    main_visited: HashSet<Loc>,
    /// The `...` of each Phase 1 unary fold, to its fold's `(`: where the
    /// expansion of an empty pack synthesizes `true`, `false` or `void()`
    /// (Kiln §21.2; WP-191 fix round 2 MF-C).
    fold_ellipses: HashMap<Loc, Loc>,
    /// Phase 1 dependent `->` member accesses by their `loc` (the member
    /// name): the `->` token of Kiln's `PatternNode::Oper` entry (WP-191
    /// fix round 2 MF-C and N-2).
    arrow_tokens: HashMap<Loc, Loc>,
    /// Phase 1 `explicit(bool)` expressions being walked, with the
    /// `out` length at their start (WP-191 fix round 3 MF-2).
    explicit_open: Vec<(ExprId, usize)>,
    /// The Phase 1 `Dependent` operator entries written in each pattern's
    /// `explicit(bool)` expression, by that expression (WP-191 fix round 3
    /// MF-2): `(kind, expr_range, op_range)`.
    explicit_dependent: HashMap<ExprId, Vec<(OperatorKind, Span, Span)>>,
    /// The specialization Phase 2 walked each class template argument
    /// deduction site under (a variable or template parameter of deduced
    /// class type; WP-191 fix round 4 SL-d1). A site not in it is keyed
    /// `None`.
    ctad_site_spec: HashMap<DeclId, DeclId>,
    /// `(spec, op_loc)` keys already emitted as unplaceable during Phase 2.
    matched_spec_unplaceable: HashSet<(DeclId, Loc)>,
    /// Operator kind recorded for each pattern token start in Phase 1 (used
    /// when reporting an unmatched `SpecRef` row fail-closed).
    pattern_kinds: HashMap<Loc, OperatorKind>,
    /// Operator token starts of the Phase 1 built-in entries of a Kiln
    /// §18.13.1 no-row form (WP-191 fix round 2 SF-3: a non-dependent copy
    /// of one in Phase 2 is a duplicate, not a missing row).
    phase1_no_row_builtins: HashSet<Loc>,
    /// Specialization currently being walked (phase 2), or `None` in phase 1
    /// (written non-instantiated declarations and template patterns).
    current_spec: Option<DeclId>,
    /// The `SpecRef.spec` key Kiln files the rows of `current_spec` under
    /// (WP-191 fix round 2 SF-1): `current_spec` itself, or, for a static
    /// data member, enum or anonymous-union member instantiated with its
    /// class, the enclosing class specialization (see `row_spec_for`).
    /// Every Kiln row lookup in Phase 2 uses this key; the entries still
    /// carry `current_spec`.
    row_spec: Option<DeclId>,
    /// Template instantiations deferred from phase 1 to phase 2 so all pattern
    /// `ExprId`s enter `seen_exprs` first (shared non-dependent nodes under
    /// Kiln §21.2 are then skipped in phase 2, while rebuilt nodes are walked).
    pending_insts: Vec<DeclId>,
    /// Memo for O(N) `begin_loc` on deep left-recursive operator chains.
    begin_memo: FxHashMap<ExprId, Loc>,
    /// Per-`TypeId` associated-set memo reused across every operator expression
    /// in this walk.
    assoc_cache: AssocCache,
    /// When `true` (always in production), Phase 1 `debug_assert!` checks
    /// non-instantiated Kiln `Role::Operator` correspondence. Phase 2 never
    /// panics via `debug_assert!`: missing or mismatched rows fail closed with
    /// `OperatorCallee::Unknown`. Set to `false` in unit tests exercising
    /// Phase 1 release fail-closed paths.
    check_kiln_rows: bool,
    seen_decls: HashSet<DeclId>,
    seen_exprs: HashSet<ExprId>,
    /// Reusable scratch for `decl_written_exprs` / `types.written_exprs`.
    type_exprs: Vec<ExprId>,
    /// Reusable scratch for `exprs.children_into`.
    kids: Vec<ExprId>,
    work: Vec<WorkItem>,
    out: Vec<OperatorExpr>,
}

#[derive(Clone, Copy)]
enum RewriteExpect {
    None,
    RewrittenAnyOrder,
    Rewritten { reversed: bool },
}

#[derive(Clone, Copy)]
enum RowFallbackBounds {
    Comma(Loc, Loc),
    SpecCall(Loc, Loc),
}

#[derive(Default)]
struct MainKilnOpIndex {
    ops: HashMap<Loc, Vec<KilnOpRow>>,
    builtins: HashMap<Loc, Vec<KilnBuiltinRow>>,
    unplaceable: HashSet<Loc>,
    comma_rows: Vec<KilnOpRow>,
    call_rows: Vec<KilnOpRow>,
}

#[derive(Default)]
struct SpecKilnOpIndex {
    ops: HashMap<(DeclId, Loc), Vec<KilnOpRow>>,
    builtins: HashMap<(DeclId, Loc), Vec<KilnBuiltinRow>>,
    unplaceable: HashSet<(DeclId, Loc)>,
    comma_rows: HashMap<DeclId, Vec<KilnOpRow>>,
    call_rows: HashMap<DeclId, Vec<KilnOpRow>>,
    spec_decls: HashSet<DeclId>,
}

/// `operator()`, a surrogate call's conversion function, or `operator->`: the
/// rows a rebuilt call or arrow (whose `loc` is not its token) is matched to
/// within a window (WP-191 fix round 1, fix round 2 SF-2).
fn is_call_or_arrow_row_entity(ast: &Ast, entity: DeclId) -> bool {
    let d = ast.decls.get(entity);
    matches!(d.name().as_operator(), Some(OO::Call | OO::Arrow))
        || d.kind() == DeclKind::CXXConversion
}

fn index_main_op_entry(
    ast: &Ast,
    table: &WrittenRefs,
    id: WrittenRefId,
    e: &WrittenRef,
    index: &mut MainKilnOpIndex,
) {
    if e.role != RefRole::Operator {
        return;
    }
    if e.flags & !KNOWN_REF_FLAGS != 0 {
        index.unplaceable.insert(e.range.lo);
        return;
    }
    if e.flags & REF_BUILTIN != 0 {
        if is_builtin_operator_entry(e) {
            let row = KilnBuiltinRow {
                spec_id: None,
                range: e.range,
                adl: table.adl_set(id).map(AssocSet::from_kiln),
            };
            index.builtins.entry(e.range.lo).or_default().push(row);
        } else {
            index.unplaceable.insert(e.range.lo);
        }
        return;
    }
    let Some(entity) = e.entity else {
        if e.flags & (REF_DEPENDENT | REF_UNRESOLVED) == 0 {
            index.unplaceable.insert(e.range.lo);
        }
        return;
    };
    let row = KilnOpRow {
        spec_id: None,
        range: e.range,
        entity,
        how: e.how,
        using_directive: table.using_directive(id),
        found_in: found_scope_of(ast, table, id, e, entity),
        using_shadow: using_shadow_of(ast, e.found),
        adl: table.adl_set(id).map(AssocSet::from_kiln),
        rewritten: e.flags & REF_REWRITTEN != 0,
        reversed: e.flags & REF_REVERSED != 0,
    };
    let entity_decl = ast.decls.get(entity);
    if entity_decl.name().as_operator() == Some(OO::Comma) {
        index.comma_rows.push(row.clone());
    }
    if is_call_or_arrow_row_entity(ast, entity) {
        index.call_rows.push(row.clone());
    }
    index.ops.entry(e.range.lo).or_default().push(row);
}

fn index_main_kiln_ops(ast: &Ast) -> MainKilnOpIndex {
    let table = &ast.written_refs;
    let mut index = MainKilnOpIndex::default();
    for (id, e) in table.iter() {
        index_main_op_entry(ast, table, id, e, &mut index);
    }
    index
}

fn index_spec_op_entry(
    ast: &Ast,
    table: &WrittenRefs,
    spec_id: SpecRefId,
    r: &SpecRef,
    index: &mut SpecKilnOpIndex,
) {
    let entry = table.get(r.entry);
    if entry.role != RefRole::Operator {
        return;
    }
    let key = (r.spec, entry.range.lo);
    if r.flags & !KNOWN_SPEC_FLAGS != 0 {
        index.unplaceable.insert(key);
        index.spec_decls.insert(r.spec);
        return;
    }
    let adl = r.adl.map(|a| AssocSet::from_kiln(table.adl_set_of(a)));
    if r.flags & SPEC_BUILTIN != 0 {
        if r.entity.is_none() && r.how == Lookup::Builtin {
            index.builtins.entry(key).or_default().push(KilnBuiltinRow {
                spec_id: Some(spec_id),
                range: entry.range,
                adl,
            });
            index.spec_decls.insert(r.spec);
        } else {
            index.unplaceable.insert(key);
            index.spec_decls.insert(r.spec);
        }
        return;
    }
    let Some(entity) = r.entity else {
        if r.flags & REF_UNRESOLVED == 0 {
            index.unplaceable.insert(key);
            index.spec_decls.insert(r.spec);
        }
        return;
    };
    if !is_alloc_operator(ast, entity) {
        index.spec_decls.insert(r.spec);
    }
    let target = r.found.unwrap_or(entity);
    let row = KilnOpRow {
        spec_id: Some(spec_id),
        range: entry.range,
        entity,
        how: r.how,
        using_directive: r.udir,
        found_in: scope_of_decl(ast, target, r.how, entry.enclosing, None),
        using_shadow: using_shadow_of(ast, r.found),
        adl,
        rewritten: r.flags & REF_REWRITTEN != 0,
        reversed: r.flags & REF_REVERSED != 0,
    };
    let entity_decl = ast.decls.get(entity);
    if entity_decl.name().as_operator() == Some(OO::Comma) {
        index.comma_rows.entry(r.spec).or_default().push(row.clone());
    }
    if is_call_or_arrow_row_entity(ast, entity) {
        index.call_rows.entry(r.spec).or_default().push(row.clone());
    }
    index.ops.entry(key).or_default().push(row);
}

fn index_spec_kiln_ops(ast: &Ast) -> SpecKilnOpIndex {
    let table = &ast.written_refs;
    let mut index = SpecKilnOpIndex::default();
    for (spec_id, r) in table.specs() {
        index_spec_op_entry(ast, table, spec_id, r, &mut index);
    }
    index
}

impl<'a, 'u> OpWalker<'a, 'u> {
    fn new(unit: &'a Unit<'u>) -> Self {
        let ast = unit.ast();
        let main = index_main_kiln_ops(ast);
        let spec = index_spec_kiln_ops(ast);
        OpWalker {
            unit,
            ast,
            kiln_ops: main.ops,
            kiln_builtin_ops: main.builtins,
            kiln_unplaceable_ops: main.unplaceable,
            kiln_comma_rows: main.comma_rows,
            kiln_call_rows: main.call_rows,
            kiln_spec_ops: spec.ops,
            kiln_spec_builtins: spec.builtins,
            kiln_spec_unplaceable: spec.unplaceable,
            kiln_spec_comma_rows: spec.comma_rows,
            kiln_spec_call_rows: spec.call_rows,
            kiln_spec_decls: spec.spec_decls,
            matched_spec_ids: HashSet::new(),
            matched_spec_unplaceable: HashSet::new(),
            spec_nonoverloadable: HashSet::new(),
            fold_info: HashMap::new(),
            main_visited: HashSet::new(),
            fold_ellipses: HashMap::new(),
            arrow_tokens: HashMap::new(),
            explicit_open: Vec::new(),
            explicit_dependent: HashMap::new(),
            ctad_site_spec: HashMap::new(),
            pattern_kinds: HashMap::new(),
            phase1_no_row_builtins: HashSet::new(),
            current_spec: None,
            row_spec: None,
            pending_insts: Vec::new(),
            begin_memo: FxHashMap::default(),
            assoc_cache: AssocCache::default(),
            check_kiln_rows: true,
            seen_decls: HashSet::new(),
            seen_exprs: HashSet::new(),
            type_exprs: Vec::new(),
            kids: Vec::new(),
            work: Vec::new(),
            out: Vec::new(),
        }
    }

    fn walk_tu(&mut self) {
        // Phase 1: walk written non-instantiated declarations and template
        // patterns. Non-dependent pattern `ExprId`s enter `seen_exprs` here.
        self.work.push(WorkItem::Decl(self.ast.tu));
        self.drain_work();

        // Phase 2: walk instantiated template specializations and instantiated
        // members (WP-191 item 3 / WP-176 SF1, using Kiln §21.2 instantiated
        // extents and `SpecRef` rows). Shared non-dependent pattern `ExprId`s
        // are already in `seen_exprs` and skipped; rebuilt nodes are walked
        // and cross-checked against `SpecRef`.
        let mut idx = 0;
        while idx < self.pending_insts.len() {
            let inst = self.pending_insts[idx];
            idx += 1;
            if self.ast.decls.get(inst).has(DeclFlags::INVALID) {
                continue;
            }
            self.current_spec = Some(inst);
            self.row_spec = Some(self.row_spec_for(inst));
            self.work.push(WorkItem::Decl(inst));
            self.drain_work();
        }
        self.current_spec = None;
        self.row_spec = None;

        // SF4: fail closed on any non-allocation `SpecRef` operator row that
        // Phase 2 did not match (e.g. an unqueued instantiation kind, a fold's
        // `+` token whose inner combinations sit at `...`, or a constraint /
        // `requires`-clause check).
        self.emit_unmatched_spec_rows();
        self.emit_unmatched_dependent_rows();
        self.emit_synth_guide_explicit();
        self.emit_explicit_spec_k_e1();
    }

    /// WP-191 fix round 4 SL-d1 (Kiln K6), failing closed: when any
    /// constructor or deduction guide of the unit has a value-dependent
    /// `explicit(expr)`, every copy-initialization with class template
    /// argument deduction that could consider a guide synthesized from it
    /// gets one `Unknown(CAUSE_SYNTH_GUIDE_EXPLICIT)` entry.
    ///
    /// Kiln's synthesized guides carry no explicit-specifier expression and
    /// the AST holds no link from one to the guide or constructor it was
    /// formed from, so the refusal is by unit, not by guide:
    /// - a deduction through an alias template, or through a template
    ///   template parameter or a name that resolves to no class template,
    ///   is refused when any such constructor or guide exists (an alias
    ///   template's guides are formed from every guide of its target);
    /// - a deduction for a class template is refused when any such
    ///   constructor exists (its implicit guides), or when any such guide
    ///   exists and the class inherits constructors (P2582: its base's
    ///   guides, transformed). A user-written guide of the class itself is
    ///   specialized when it is a candidate, and fails closed there
    ///   (`emit_explicit_spec_no_row`).
    ///
    /// Only copy-initialization reads a guide's explicit-specifier
    /// ([over.match.class.deduct]/2, [over.match.copy], [over.match.list]):
    /// a variable initialized by `= e`, `= {...}` or with no initializer
    /// (`InitStyle::C`), and a template parameter of deduced class type,
    /// whose argument copy-initializes it ([temp.arg.nontype]/1). A
    /// variable whose deduction waits on a dependent initializer
    /// (`deduced = DEPENDENT`) deduces in its instantiation, a variable of
    /// its own.
    fn emit_synth_guide_explicit(&mut self) {
        let ast = self.ast;
        for d in synth_guide_explicit_sites(ast) {
            let span = self.token_span(ast.decls.get(d).loc());
            self.out.push(OperatorExpr {
                expr: None,
                spec: self.ctad_site_spec.get(&d).copied(),
                kind: OperatorKind::Unknown,
                expr_range: span,
                op_range: span,
                callee: OperatorCallee::Unknown(CAUSE_SYNTH_GUIDE_EXPLICIT),
                assoc: AssocSetResult::Unknown(AssocUnknown::NoKilnSet),
            });
        }
    }

    /// WP-191 fix round 5 SL-e1 (Kiln K-e1): an explicit specialization of
    /// a constructor or conversion function template whose template has a
    /// value- or type-dependent explicit-specifier keeps that specifier,
    /// evaluated for its arguments ([temp.expl.spec], as clang and gcc
    /// do); Kiln treats it as not explicit and records no row for the
    /// operators the evaluation looks up. Each Phase 1 `Dependent` operator
    /// of the template's explicit-specifier gets one entry keyed on the
    /// specialization, as `emit_explicit_spec_no_row` gives an implicit
    /// one: `Unknown(operator/explicit-spec-no-row)`. A specifier with no
    /// such operator (`explicit(sizeof(U) > 0)`), or one of a member
    /// template instantiated in a class template specialization (whose
    /// operators Phase 1 does not walk), gives one `Unknown` entry at the
    /// specialization's declared name instead, so every such
    /// specialization is reported.
    fn emit_explicit_spec_k_e1(&mut self) {
        let ast = self.ast;
        for (d, x) in dependent_explicit_specializations(ast) {
            let mut found = self.explicit_dependent.get(&x).cloned().unwrap_or_default();
            if found.is_empty() {
                let span = self.token_span(ast.decls.get(d).loc());
                found.push((OperatorKind::Unknown, span, span));
            }
            for (kind, expr_range, op_range) in found {
                self.out.push(OperatorExpr {
                    expr: None,
                    spec: Some(d),
                    kind,
                    expr_range,
                    op_range,
                    callee: OperatorCallee::Unknown(CAUSE_EXPLICIT_SPEC_NO_ROW),
                    assoc: AssocSetResult::Unknown(AssocUnknown::NoKilnSet),
                });
            }
        }
    }

    /// WP-191 fix round 2 SF-5 and fix round 3 MF-1: fail closed on any
    /// non-allocation main-table operator entry whose token Phase 1 did not
    /// visit (an operator in a position the walk does not reach):
    /// `CAUSE_UNWALKED_DEPENDENT_ROW` for a `REF_DEPENDENT` row,
    /// `CAUSE_UNWALKED_MAIN_ROW` for any other.
    fn emit_unmatched_dependent_rows(&mut self) {
        let ast = self.ast;
        let table = &ast.written_refs;
        // Dependent `new`/`delete` rows name allocation functions, which
        // the operator entries never cover (as `emit_unmatched_spec_rows`
        // skips allocation rows).
        let alloc: HashSet<WrittenRefId> = table
            .pattern_nodes()
            .filter_map(|(n, id)| match n {
                PatternNode::Oper(x, _)
                    if matches!(
                        ast.exprs.get(x).kind(),
                        ExprKind::CXXNewExpr | ExprKind::CXXDeleteExpr
                    ) =>
                {
                    Some(id)
                }
                _ => None,
            })
            .collect();
        for (id, entry) in table.iter() {
            if entry.role != RefRole::Operator
                || self.main_visited.contains(&entry.range.lo)
                || alloc.contains(&id)
                || entry.entity.is_some_and(|d| is_alloc_operator(ast, d))
            {
                continue;
            }
            // WP-191 fix round 3 MF-1: every other main-table operator row
            // (resolved, built-in, unresolved or dependent) the walk did not
            // visit is reported, each kind under its own cause.
            let cause = if entry.flags & REF_DEPENDENT != 0 {
                CAUSE_UNWALKED_DEPENDENT_ROW
            } else {
                CAUSE_UNWALKED_MAIN_ROW
            };
            self.out.push(OperatorExpr {
                expr: None,
                spec: None,
                kind: OperatorKind::Unknown,
                expr_range: entry.range,
                op_range: entry.range,
                callee: OperatorCallee::Unknown(cause),
                assoc: AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            });
        }
    }

    fn emit_unmatched_spec_rows(&mut self) {
        let ast = self.ast;
        let table = &ast.written_refs;
        for (spec_id, r) in table.specs() {
            let entry = table.get(r.entry);
            if entry.role != RefRole::Operator {
                continue;
            }
            if self.matched_spec_ids.contains(&spec_id) {
                continue;
            }
            if let Some(ent) = r.entity
                && is_alloc_operator(ast, ent)
            {
                continue;
            }
            let key = (r.spec, entry.range.lo);
            if self.matched_spec_unplaceable.contains(&key) {
                continue;
            }
            let bad_flags = r.flags & !KNOWN_SPEC_FLAGS != 0;
            let bad_builtin =
                r.flags & SPEC_BUILTIN != 0 && !(r.entity.is_none() && r.how == Lookup::Builtin);
            let bad_empty =
                r.flags & SPEC_BUILTIN == 0 && r.entity.is_none() && r.flags & REF_UNRESOLVED == 0;
            if bad_flags || bad_builtin || bad_empty {
                self.out.push(OperatorExpr {
                    expr: None,
                    spec: Some(r.spec),
                    kind: self
                        .pattern_kinds
                        .get(&entry.range.lo)
                        .copied()
                        .unwrap_or(OperatorKind::Unknown),
                    expr_range: entry.range,
                    op_range: entry.range,
                    callee: OperatorCallee::Unknown(CAUSE_UNPLACEABLE_KILN_ROW),
                    assoc: AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
                });
                continue;
            }
            if r.flags & SPEC_BUILTIN != 0 {
                // Non-overloadable fundamental/pointer instantiations (e.g.
                // `int + int`, `ptr->m`, `fn_ptr(x)`) and 0/1-element folds
                // applying no operator carry `SPEC_BUILTIN` with `adl == None`.
                // When Phase 2 DID walk `r.spec`, those are legitimately
                // skipped as non-overloadable; when `r.adl.is_some()` or
                // `r.spec` was never walked at all, fail closed.
                // WP-191 fix round 2 MF-C: only a row whose `(spec, loc)`
                // Phase 2 visited and found non-overloadable is skipped;
                // a row in a position the walk never reached (`alignas`,
                // `explicit(bool)`, an alias, a requires-clause) or a
                // class-operand row it did not match is reported.
                if r.adl.is_none() && self.spec_nonoverloadable.contains(&key) {
                    continue;
                }
            } else if r.entity.is_none() {
                // `REF_UNRESOLVED` on an ill-formed specialization.
                continue;
            }
            self.out.push(OperatorExpr {
                expr: None,
                spec: Some(r.spec),
                kind: self
                    .pattern_kinds
                    .get(&entry.range.lo)
                    .copied()
                    .unwrap_or(OperatorKind::Unknown),
                expr_range: entry.range,
                op_range: entry.range,
                callee: OperatorCallee::Unknown(CAUSE_UNWALKED_SPEC_ROW),
                assoc: AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            });
        }
    }

    fn drain_work(&mut self) {
        while let Some(item) = self.work.pop() {
            match item {
                WorkItem::Decl(d) => self.visit_decl(d),
                WorkItem::Stmt(s) => self.visit_stmt(s),
                WorkItem::Expr(e) => self.visit_expr(e),
                WorkItem::ExplicitBegin(x) => {
                    self.explicit_open.push((x, self.out.len()));
                }
                WorkItem::ExplicitEnd(x) => self.close_explicit(x),
            }
        }
    }

    fn visit_decl(&mut self, d: DeclId) {
        let ast = self.ast;
        if d != ast.tu {
            let n = ast.decls.get(d);
            if n.has(DeclFlags::IMPLICIT) {
                return;
            }
            let is_inst = match (ast.spec_info(d), ast.member_spec_info(d)) {
                (Some((_, i)), _) => i.kind != SpecKind::ExplicitSpecialization,
                (None, Some((_, i))) => i.kind != SpecKind::ExplicitSpecialization,
                (None, None) => ast.templates.instantiated_from_map(d).is_some(),
            };
            if is_inst || (self.current_spec.is_some() && self.kiln_spec_decls.contains(&d)) {
                match self.current_spec {
                    None => {
                        // Phase 1: defer instantiations to Phase 2 so pattern
                        // `ExprId`s enter `seen_exprs` first (Kiln §21.2).
                        self.pending_insts.push(d);
                        return;
                    }
                    Some(cur)
                        if cur != d
                            && (ast.spec_info(d).is_some()
                                || ast.member_spec_info(d).is_some()
                                || self.kiln_spec_decls.contains(&d)) =>
                    {
                        // Phase 2: an instantiated member (e.g. a member
                        // function, static data member, or NSDMI field of a
                        // class template specialization) has its own
                        // `SpecRef.spec` id; defer so it walks under its own
                        // `current_spec`.
                        self.pending_insts.push(d);
                        return;
                    }
                    Some(_) => {}
                }
            }
            if ast.decls.function(d).is_some_and(|f| f.spec.defaulted() != Defaulted::No) {
                return;
            }
        }
        if !self.seen_decls.insert(d) {
            return;
        }
        // WP-191 fix round 4 SL-d1: the specialization a deduction site is
        // walked under (`emit_synth_guide_explicit`).
        if let Some(cur) = self.current_spec
            && ast.decls.get(d).ty().is_some_and(|t| ctad_placeholder(ast, t).is_some())
        {
            self.ctad_site_spec.insert(d, cur);
        }
        let mark = self.work.len();
        // Expressions written in the declaration's own type (array bounds,
        // `decltype`, `noexcept`, template arguments, etc.).
        self.type_exprs.clear();
        ast.decl_written_exprs(d, &mut self.type_exprs);
        // WP-191 fix round 2 SF-5: the aliased type of a typedef or
        // alias-declaration (`using U = decltype(t[0])`).
        if let Some(td) = ast.decls.typedef(d) {
            ast.types.written_exprs(td.underlying, &mut self.type_exprs);
        }
        for &e in &self.type_exprs {
            self.work.push(WorkItem::Expr(e));
        }

        let kind = ast.decls.get(d).kind();
        self.push_decl_kind_children(d, kind);

        // Attributes with expression arguments (`[[assume(e)]]`, loop hints,
        // WP-191 fix round 2 SF-5's `alignas(e)` / `alignas(type-id)`, and
        // fix round 3 MF-1's `enable_if` / `diagnose_if` conditions).
        for a in ast.lists.iter::<AttrId>(ast.attrs.of_decl(d)) {
            let n = ast.attrs.get(a);
            if n.flags & 1 != 0 {
                continue;
            }
            // WP-191 fix round 3 MF-1: the condition of `enable_if` and
            // `diagnose_if`.
            if matches!(
                n.kind,
                AttrKind::ASSUME
                    | AttrKind::LOOP_HINT
                    | AttrKind::ENABLE_IF
                    | AttrKind::DIAGNOSE_IF
            ) && let Some(e) = ExprId::from_raw(n.a)
            {
                self.work.push(WorkItem::Expr(e));
            } else if n.kind == AttrKind::ALIGNED {
                if let Some(e) = ExprId::from_raw(n.a) {
                    self.work.push(WorkItem::Expr(e));
                } else if let Some(t) = QualType::from_raw(n.b) {
                    self.type_exprs.clear();
                    ast.types.written_exprs(t, &mut self.type_exprs);
                    for &e in &self.type_exprs {
                        self.work.push(WorkItem::Expr(e));
                    }
                }
            }
        }
        for a in ast.lists.iter::<crate::kiln::ast::ids::AnnId>(ast.annots.of_decl(d)) {
            let n = ast.annots.get(a);
            self.work.push(WorkItem::Expr(n.expr));
        }

        if !kind.is_function() && ast.decls.member_list(d).is_some() {
            for m in ast.members(d) {
                if ast.decls.get(m).misc().friend() == crate::kiln::ast::decl::FriendKind::None {
                    self.work.push(WorkItem::Decl(m));
                }
            }
        }
        self.work[mark..].reverse();
    }

    /// WP-191 fix round 2 SF-5: `explicit(bool)` and the mem-initializers
    /// of a constructor in a template pattern (kept apart from
    /// `ctor_inits`, Kiln `PatternMemInits`). The explicit-specifier is
    /// walked in Phase 1 only: an instantiated constructor's
    /// `explicit(bool)` row is keyed on its class spec, not on the
    /// constructor, so Phase 2 leaves it to the unmatched pass.
    ///
    /// WP-191 fix round 3 MF-2: Phase 1 brackets the explicit-specifier so
    /// its `Dependent` entries are known by expression; Phase 2 fails closed
    /// for a function template specialization whose pattern has any
    /// (`emit_explicit_spec_no_row`).
    fn push_explicit_and_pattern_inits(&mut self, d: DeclId) {
        let ast = self.ast;
        if self.row_spec.is_some() {
            self.emit_explicit_spec_no_row(d);
        } else if let Some(&x) = ast.decls.cold.explicit_expr.get(d) {
            self.work.push(WorkItem::ExplicitBegin(x));
            self.work.push(WorkItem::Expr(x));
            self.work.push(WorkItem::ExplicitEnd(x));
        }
        if let Some(pm) = ast.pattern_mem_inits(d) {
            for i in &pm.inits {
                match &i.init {
                    PatternMemInitArgs::Paren { args, .. } => {
                        for &a in args {
                            self.work.push(WorkItem::Expr(a));
                        }
                    }
                    PatternMemInitArgs::List(l) => self.work.push(WorkItem::Expr(*l)),
                }
            }
        }
    }

    /// The end of a Phase 1 `explicit(bool)` walk (WP-191 fix round 3
    /// MF-2): records the `Dependent` operator entries written in it.
    fn close_explicit(&mut self, x: ExprId) {
        let Some((open, start)) = self.explicit_open.pop() else { return };
        debug_assert_eq!(open, x, "explicit brackets nest");
        let found: Vec<(OperatorKind, Span, Span)> = self.out[start..]
            .iter()
            .filter(|o| o.spec.is_none() && o.callee == OperatorCallee::Dependent)
            .map(|o| (o.kind, o.expr_range, o.op_range))
            .collect();
        if !found.is_empty() {
            self.explicit_dependent.entry(x).or_default().extend(found);
        }
    }

    /// WP-191 fix round 3 MF-2 (Kiln K5): Phase 2 at a function template
    /// specialization `d` (a constructor template's, a deduction guide's,
    /// a conversion function template's) whose pattern's `explicit(bool)`
    /// holds Phase 1 `Dependent` operators. Kiln records no `SpecRef` row
    /// for those when the condition depends on the template's own
    /// parameters, and the specialization carries no explicit-specifier
    /// expression to walk, so each such operator gets an `Unknown` entry
    /// keyed on `d`. The pattern is found through `instantiated_from` (at
    /// most 64 steps). WP-191 fix round 4 SF-d2: Kiln sets an implicit
    /// function specialization's `SpecInfo::from` to the pattern as it
    /// creates it (`get_function_spec_signature`), with or without a
    /// definition, so `instantiated_from` reaches the pattern; `from` names
    /// the template only for an explicit specialization, which is not
    /// walked here. The `spec_info` fallback to the template's pattern was
    /// unreachable and is gone.
    fn emit_explicit_spec_no_row(&mut self, d: DeclId) {
        let ast = self.ast;
        if self.current_spec != Some(d) || ast.spec_info(d).is_none() {
            return;
        }
        let mut cur = d;
        let mut found = None;
        for _ in 0..64 {
            if let Some(x) = ast.decls.cold.explicit_expr.get(cur)
                && let Some(v) = self.explicit_dependent.get(x)
            {
                found = Some(v.clone());
                break;
            }
            match ast.instantiated_from(cur) {
                Some(n) if n != cur => cur = n,
                _ => break,
            }
        }
        for (kind, expr_range, op_range) in found.unwrap_or_default() {
            self.out.push(OperatorExpr {
                expr: None,
                spec: Some(d),
                kind,
                expr_range,
                op_range,
                callee: OperatorCallee::Unknown(CAUSE_EXPLICIT_SPEC_NO_ROW),
                assoc: AssocSetResult::Unknown(AssocUnknown::NoKilnSet),
            });
        }
    }

    fn push_decl_kind_children(&mut self, d: DeclId, kind: DeclKind) {
        let ast = self.ast;
        if kind.is_function() {
            if let Some(&m) = ast.decls.cold.delete_message.get(d) {
                self.work.push(WorkItem::Expr(m));
            }
            if let Some(f) = ast.decls.function(d) {
                for p in ast.lists.iter::<DeclId>(f.params) {
                    self.work.push(WorkItem::Decl(p));
                }
                if let Some(&r) = ast.templates.trailing_requires.get(d) {
                    self.work.push(WorkItem::Expr(r));
                }
                if let Some(&c) = ast.decls.cold.contracts.get(d) {
                    for s in ast.lists.iter::<StmtId>(c) {
                        self.work.push(WorkItem::Stmt(s));
                    }
                }
                for ci in ast.ctor_inits(d) {
                    self.work.push(WorkItem::Expr(ci.init));
                }
                self.push_explicit_and_pattern_inits(d);
                if let Some(b) = f.body {
                    self.work.push(WorkItem::Stmt(b));
                }
            }
        } else if crate::kiln::ast::templates::is_template_kind(kind) {
            self.push_template_children(d);
        } else if crate::kiln::ast::templates::is_template_parm_kind(kind) {
            if let Some(&arg) = ast.templates.defaults.get(d) {
                self.push_arg_exprs(arg);
            }
            if let Some(pi) = ast.template_parm(d) {
                if let Some(c) = pi.constraint {
                    self.work.push(WorkItem::Expr(c));
                }
                if let Some(pl_id) = pi.params {
                    let pl = ast.templates.param_list(pl_id);
                    for p in ast.lists.iter::<DeclId>(pl.params) {
                        self.work.push(WorkItem::Decl(p));
                    }
                    if let Some(r) = pl.requires {
                        self.work.push(WorkItem::Expr(r));
                    }
                }
            }
        } else if kind == DeclKind::Friend {
            match ast.decls.friend_target(d) {
                FriendTarget::Decl(t) | FriendTarget::Type { owned_tag: Some(t), .. } => {
                    self.work.push(WorkItem::Decl(t));
                }
                FriendTarget::Type { owned_tag: None, .. } => {}
            }
        } else if let Some(v) = ast.decls.var(d) {
            self.push_partial_spec_children(d);
            if let Some(e) = v.init {
                self.work.push(WorkItem::Expr(e));
            }
        } else if let Some(p) = ast.decls.param(d) {
            if let Some(e) = p.default_arg {
                self.work.push(WorkItem::Expr(e));
            }
        } else if let Some(f) = ast.decls.field(d) {
            if let Some(e) = f.bit_width {
                self.work.push(WorkItem::Expr(e));
            }
            if let Some(e) = f.init {
                self.work.push(WorkItem::Expr(e));
            }
        } else if let Some(en) = ast.decls.enumerator(d) {
            if let Some(e) = en.init {
                self.work.push(WorkItem::Expr(e));
            }
        } else if let Some(sa) = ast.decls.static_assert(d) {
            self.work.push(WorkItem::Expr(sa.cond));
            if let Some(m) = sa.message {
                self.work.push(WorkItem::Expr(m));
            }
        } else if ast.decls.record(d).is_some() {
            self.push_partial_spec_children(d);
            // Expressions written in base-specifier types.
            self.type_exprs.clear();
            for b in ast.decls.bases(d, &ast.lists) {
                ast.types.written_exprs(b.ty, &mut self.type_exprs);
            }
            for &e in &self.type_exprs {
                self.work.push(WorkItem::Expr(e));
            }
        }
    }

    fn push_template_children(&mut self, d: DeclId) {
        let ast = self.ast;
        let tmpl = if let Some(info) = ast.template_info(d) {
            let pl = ast.templates.param_list(info.params);
            for p in ast.lists.iter::<DeclId>(pl.params) {
                self.work.push(WorkItem::Decl(p));
            }
            if let Some(r) = pl.requires {
                self.work.push(WorkItem::Expr(r));
            }
            if let Some(pat) = info.pattern {
                self.work.push(WorkItem::Decl(pat));
            }
            if let Some(c) = info.constraint {
                self.work.push(WorkItem::Expr(c));
            }
            info.decl
        } else {
            d
        };
        // Queue all non-explicit instantiations of this template for
        // Phase 2 (WP-191 item 3 / WP-176 SF1 / MF3).
        for &spec in ast.templates.specs_of(ast.first(tmpl)) {
            if ast.spec_info(spec).is_some_and(|(_, i)| i.kind != SpecKind::ExplicitSpecialization)
            {
                self.pending_insts.push(spec);
            }
        }
    }

    fn push_partial_spec_children(&mut self, d: DeclId) {
        if let Some((_, pi)) = self.ast.partial_spec_info(d) {
            let pl = self.ast.templates.param_list(pi.params);
            for p in self.ast.lists.iter::<DeclId>(pl.params) {
                self.work.push(WorkItem::Decl(p));
            }
            if let Some(r) = pl.requires {
                self.work.push(WorkItem::Expr(r));
            }
            self.type_exprs.clear();
            self.ast.types.written_arg_exprs(pi.args, &mut self.type_exprs);
            for &e in &self.type_exprs {
                self.work.push(WorkItem::Expr(e));
            }
        }
    }

    fn push_arg_exprs(&mut self, arg: crate::kiln::ast::types::TemplateArg) {
        match arg.view() {
            ArgView::Type(t) => {
                self.type_exprs.clear();
                self.ast.types.written_exprs(t, &mut self.type_exprs);
                for &e in &self.type_exprs {
                    self.work.push(WorkItem::Expr(e));
                }
            }
            ArgView::Expr { expr, .. } => self.work.push(WorkItem::Expr(expr)),
            ArgView::Pack(l) => {
                self.type_exprs.clear();
                self.ast.types.written_arg_exprs(l, &mut self.type_exprs);
                for &e in &self.type_exprs {
                    self.work.push(WorkItem::Expr(e));
                }
            }
            _ => {}
        }
    }

    fn visit_stmt(&mut self, s: StmtId) {
        let stmts = &self.ast.stmts;
        let lists = &self.ast.lists;
        let mark = self.work.len();
        match stmts.get(s).kind() {
            StmtKind::CompoundStmt => {
                for c in lists.iter::<StmtId>(stmts.compound_body(s)) {
                    self.work.push(WorkItem::Stmt(c));
                }
            }
            StmtKind::DeclStmt => {
                for d in lists.iter::<DeclId>(stmts.decl_stmt_decls(s)) {
                    self.work.push(WorkItem::Decl(d));
                }
            }
            StmtKind::ExprStmt => {
                self.work.push(WorkItem::Expr(stmts.expr_stmt_expr(s)));
            }
            StmtKind::IfStmt | StmtKind::SwitchStmt | StmtKind::CaseStmt => {
                self.push_branch_stmt_children(s, stmts.get(s).kind());
            }
            StmtKind::DefaultStmt => {
                self.work.push(WorkItem::Stmt(stmts.default_sub(s)));
            }
            StmtKind::LabelStmt => {
                self.work.push(WorkItem::Stmt(stmts.sub_stmt(s)));
            }
            StmtKind::AttributedStmt => {
                for a in lists.iter::<AttrId>(stmts.stmt_attrs(s)) {
                    let n = self.ast.attrs.get(a);
                    if n.flags & 1 == 0
                        && matches!(n.kind, AttrKind::ASSUME | AttrKind::LOOP_HINT)
                        && let Some(e) = ExprId::from_raw(n.a)
                    {
                        self.work.push(WorkItem::Expr(e));
                    }
                }
                self.work.push(WorkItem::Stmt(stmts.sub_stmt(s)));
            }
            StmtKind::WhileStmt
            | StmtKind::ForStmt
            | StmtKind::DoStmt
            | StmtKind::CXXForRangeStmt
            | StmtKind::CXXExpansionStmt => {
                self.push_loop_stmt_children(s, stmts.get(s).kind());
            }
            StmtKind::ReturnStmt => {
                if let Some(e) = stmts.return_value(s) {
                    self.work.push(WorkItem::Expr(e));
                }
            }
            StmtKind::IndirectGotoStmt => {
                self.work.push(WorkItem::Expr(stmts.indirect_goto_target(s)));
            }
            StmtKind::ContractAssertStmt => {
                self.work.push(WorkItem::Expr(stmts.contract_cond(s)));
            }
            // `co_return`: walk ONLY the written operand, not the synthesized
            // promise call.
            StmtKind::CoreturnStmt => {
                if let Some(e) = stmts.coreturn_operand(s) {
                    self.work.push(WorkItem::Expr(e));
                }
            }
            // Coroutine body: walk ONLY the written function body, not the
            // synthesized initial/final suspend, allocation, or promise calls.
            StmtKind::CoroutineBodyStmt => {
                self.work.push(WorkItem::Stmt(stmts.coroutine_body(s).body));
            }
            StmtKind::CXXTryStmt => {
                self.work.push(WorkItem::Stmt(stmts.try_block(s)));
                for h in lists.iter::<StmtId>(stmts.try_handlers(s)) {
                    self.work.push(WorkItem::Stmt(h));
                }
            }
            StmtKind::CXXCatchStmt => {
                if let Some(v) = stmts.catch_var(s) {
                    self.work.push(WorkItem::Decl(v));
                }
                self.work.push(WorkItem::Stmt(stmts.catch_block(s)));
            }
            _ => {}
        }
        self.work[mark..].reverse();
    }

    fn push_branch_stmt_children(&mut self, s: StmtId, kind: StmtKind) {
        let stmts = &self.ast.stmts;
        match kind {
            StmtKind::IfStmt => {
                let i = *stmts.if_data(s);
                if let Some(st) = i.init {
                    self.work.push(WorkItem::Stmt(st));
                }
                if let Some(v) = i.cond_var {
                    self.work.push(WorkItem::Decl(v));
                }
                if let Some(c) = i.cond {
                    self.work.push(WorkItem::Expr(c));
                }
                if let Some(t) = i.then {
                    self.work.push(WorkItem::Stmt(t));
                }
                if let Some(el) = i.els {
                    self.work.push(WorkItem::Stmt(el));
                }
            }
            StmtKind::SwitchStmt => {
                let w = *stmts.switch_data(s);
                if let Some(st) = w.init {
                    self.work.push(WorkItem::Stmt(st));
                }
                if let Some(v) = w.cond_var {
                    self.work.push(WorkItem::Decl(v));
                }
                self.work.push(WorkItem::Expr(w.cond));
                self.work.push(WorkItem::Stmt(w.body));
            }
            StmtKind::CaseStmt => {
                let c = *stmts.case_data(s);
                self.work.push(WorkItem::Expr(c.lhs));
                if let Some(r) = c.rhs {
                    self.work.push(WorkItem::Expr(r));
                }
                self.work.push(WorkItem::Stmt(c.sub));
            }
            _ => {}
        }
    }

    fn push_loop_stmt_children(&mut self, s: StmtId, kind: StmtKind) {
        let stmts = &self.ast.stmts;
        let lists = &self.ast.lists;
        match kind {
            StmtKind::WhileStmt | StmtKind::ForStmt => {
                let l = *stmts.loop_data(s);
                if let Some(st) = l.init {
                    self.work.push(WorkItem::Stmt(st));
                }
                if let Some(v) = l.cond_var {
                    self.work.push(WorkItem::Decl(v));
                }
                if let Some(c) = l.cond {
                    self.work.push(WorkItem::Expr(c));
                }
                if let Some(inc) = l.inc {
                    self.work.push(WorkItem::Expr(inc));
                }
                if let Some(b) = l.body {
                    self.work.push(WorkItem::Stmt(b));
                }
            }
            StmtKind::DoStmt => {
                let l = *stmts.loop_data(s);
                if let Some(b) = l.body {
                    self.work.push(WorkItem::Stmt(b));
                }
                if let Some(c) = l.cond {
                    self.work.push(WorkItem::Expr(c));
                }
            }
            // Range-for: walk ONLY the written parts (`init`, the range
            // initializer expression on `r.range`, and `body`). Synthesized
            // `begin`, `end`, `cond` (`__begin != __end`), `inc` (`++__begin`)
            // and `loop_var`'s `*__begin` have no written operator token (R6c).
            StmtKind::CXXForRangeStmt => {
                let r = *stmts.range_for_data(s);
                if let Some(st) = r.init {
                    self.work.push(WorkItem::Stmt(st));
                }
                if let Some(v) = self.ast.decls.var(r.range)
                    && let Some(init) = v.init
                {
                    self.work.push(WorkItem::Expr(init));
                }
                self.work.push(WorkItem::Stmt(r.body));
            }
            // Expansion statement: always walk the written pattern parts,
            // never the synthesized expansion copies.
            StmtKind::CXXExpansionStmt => {
                let x = *stmts.expansion_data(s);
                if let Some(st) = x.init {
                    self.work.push(WorkItem::Stmt(st));
                }
                self.work.push(WorkItem::Decl(x.decl));
                for e in lists.iter::<ExprId>(x.exprs) {
                    self.work.push(WorkItem::Expr(e));
                }
                if let Some(e) = x.range_init {
                    self.work.push(WorkItem::Expr(e));
                }
                self.work.push(WorkItem::Stmt(x.body));
            }
            _ => {}
        }
    }

    /// Phase 2 nodes that stand for a visited Kiln row (WP-191 fix round 2
    /// MF-C): a fold's expansion (`ParenExpr`), an empty unary fold's value
    /// (`true`, `false`, `void()` at its `...`) and a rebuilt `->`.
    fn note_rebuilt_in_spec(&mut self, e: ExprId, kind: ExprKind) {
        match kind {
            ExprKind::ParenExpr => self.note_fold_expansion(e),
            ExprKind::MemberExpr => self.note_rebuilt_arrow(e),
            _ => self.note_empty_fold_value(self.ast.exprs.get(e).loc()),
        }
    }

    /// An empty unary fold's value, synthesized at its `...`: the fold's
    /// operator tokens were visited and are non-overloadable there.
    fn note_empty_fold_value(&mut self, loc: Loc) {
        if let Some(&lparen) = self.fold_ellipses.get(&loc)
            && let Some(info) = self.fold_info.get(&lparen)
        {
            let tokens = info.tokens.clone();
            for t in tokens {
                self.note_nonoverloadable(t);
            }
        }
    }

    fn visit_expr(&mut self, e: ExprId) {
        if !self.seen_exprs.insert(e) {
            return;
        }
        let ast = self.ast;
        let ex = &ast.exprs;
        let n = *ex.get(e);
        let kind = n.kind();

        // Default arguments / default member initialisers are walked at their
        // declarations, not at each use site.
        if matches!(kind, ExprKind::CXXDefaultArgExpr | ExprKind::CXXDefaultInitExpr) {
            return;
        }

        // Handle operator expressions and decide which children to descend into.
        match kind {
            ExprKind::CXXOperatorCallExpr => {
                self.handle_operator_call(e);
                self.push_expr_children(e);
            }
            ExprKind::CXXRewrittenBinaryOperator => {
                self.handle_rewritten_binary(e);
                // Descend ONLY into the written operands `[lhs, rhs]`, never
                // into `rewritten_semantic`, so inner semantic operator calls
                // and `!` are not double-visited.
                let (_, list) = ex.rewritten_written(e);
                let mark = self.work.len();
                for op in ast.lists.iter::<ExprId>(list) {
                    self.work.push(WorkItem::Expr(op));
                }
                self.work[mark..].reverse();
            }
            ExprKind::BinaryOperator => {
                self.handle_builtin_binary(e);
                self.push_expr_children(e);
            }
            ExprKind::CompoundAssignOperator => {
                self.handle_builtin_compound_assign(e);
                self.push_expr_children(e);
            }
            ExprKind::UnaryOperator => {
                self.handle_builtin_unary(e);
                self.push_expr_children(e);
            }
            ExprKind::ArraySubscriptExpr => {
                self.handle_builtin_subscript(e);
                self.push_expr_children(e);
            }
            ExprKind::CallExpr => {
                self.handle_call_expr(e);
                self.push_expr_children(e);
            }
            ExprKind::CXXDependentScopeMemberExpr | ExprKind::CXXPseudoDestructorExpr => {
                self.handle_dependent_member(e);
                self.push_expr_children(e);
            }
            ExprKind::CXXFoldExpr => {
                self.handle_fold(e);
                self.push_expr_children(e);
            }
            ExprKind::CoawaitExpr => {
                if !ex.coawait_is_implicit(e) {
                    self.handle_coawait(e);
                }
                // Walk ONLY the written operand, not synthesized awaiter calls.
                let op = ex.coawait_operand(e, &ast.lists);
                self.work.push(WorkItem::Expr(op));
            }
            ExprKind::DependentCoawaitExpr => {
                self.handle_dependent_coawait(e);
                let op = ex.coawait_operand(e, &ast.lists);
                self.work.push(WorkItem::Expr(op));
            }
            ExprKind::CoyieldExpr => {
                // `co_yield` has no operator token of its own; walk its operand.
                let op = ex.coawait_operand(e, &ast.lists);
                self.work.push(WorkItem::Expr(op));
            }
            ExprKind::LambdaExpr => self.push_lambda_children(e),
            ExprKind::StmtExpr => {
                self.work.push(WorkItem::Stmt(ex.stmt_expr_body(e)));
            }
            ExprKind::RequiresExpr => self.push_requires_children(e),
            ExprKind::PseudoObjectExpr => {
                // Walk only the syntactic form so semantic rewrites do not
                // produce spurious operators.
                self.work.push(WorkItem::Expr(ex.pseudo_syntactic(e, &ast.lists)));
            }
            ExprKind::ParenExpr
            | ExprKind::CXXBoolLiteralExpr
            | ExprKind::CXXScalarValueInitExpr
            | ExprKind::MemberExpr
                if self.row_spec.is_some() =>
            {
                self.note_rebuilt_in_spec(e, kind);
                self.push_expr_children(e);
            }
            ExprKind::GenericSelectionExpr => {
                let mark = self.work.len();
                if let GenericControl::Expr(c) = ex.generic_control(e, &ast.lists) {
                    self.work.push(WorkItem::Expr(c));
                }
                for a in ex.generic_assocs(e, &ast.lists) {
                    self.work.push(WorkItem::Expr(a.expr));
                }
                self.work[mark..].reverse();
            }
            _ => {
                self.push_expr_children(e);
            }
        }
    }

    fn push_lambda_children(&mut self, e: ExprId) {
        let ast = self.ast;
        let l = ast.exprs.lambda(e);
        let mark = self.work.len();
        if let Some(inits) = l.inits {
            for c in ast.lists.iter::<ExprId>(inits) {
                self.work.push(WorkItem::Expr(c));
            }
        }
        // Walk the closure's call operator parameters (default args),
        // template head, and body; for a generic lambda, `l.call_op` is the
        // `CXXMethod` pattern whose enclosing `FunctionTemplate` is
        // `ast.described_template(op)` — walk it via `push_template_children`
        // so its `operator()` specializations are queued for Phase 2
        // (WP-191 MF3).
        if let Some(op) = l.call_op {
            if let Some(tmpl) = ast.described_template(op) {
                self.push_template_children(tmpl);
            } else if ast.template_info(op).is_some() {
                self.push_template_children(op);
            } else {
                self.work.push(WorkItem::Decl(op));
            }
        } else if let Some(b) = l.body {
            self.work.push(WorkItem::Stmt(b));
        }
        self.work[mark..].reverse();
    }

    fn push_requires_children(&mut self, e: ExprId) {
        let ast = self.ast;
        let mark = self.work.len();
        if let Some(r) = ast.requires_of(e) {
            for p in ast.lists.iter::<DeclId>(r.params) {
                self.work.push(WorkItem::Decl(p));
            }
            for req in ast.templates.requirements(r) {
                match *req {
                    Requirement::Simple(expr) | Requirement::Nested(expr) => {
                        self.work.push(WorkItem::Expr(expr));
                    }
                    Requirement::Compound { expr, constraint, .. } => {
                        self.work.push(WorkItem::Expr(expr));
                        if let Some(c) = constraint {
                            self.work.push(WorkItem::Expr(c));
                        }
                    }
                    Requirement::Type(ty, _) => {
                        self.type_exprs.clear();
                        ast.types.written_exprs(ty, &mut self.type_exprs);
                        for &te in &self.type_exprs {
                            self.work.push(WorkItem::Expr(te));
                        }
                    }
                }
            }
        }
        self.work[mark..].reverse();
    }

    fn push_expr_children(&mut self, e: ExprId) {
        let ast = self.ast;
        let ex = &ast.exprs;
        let mark = self.work.len();
        // Type-carrying expressions (`sizeof(T)`, explicit casts, `new T`,
        // `typeid(T)`): include any expressions written inside the type.
        let n = ex.get(e);
        let kind = n.kind();
        if kind.is_explicit_cast() {
            self.type_exprs.clear();
            ast.types.written_exprs(n.ty(), &mut self.type_exprs);
            for &te in &self.type_exprs {
                self.work.push(WorkItem::Expr(te));
            }
        } else if matches!(kind, ExprKind::UnaryExprOrTypeTraitExpr | ExprKind::CXXTypeidExpr)
            && n.has(ExprFlags::ARG_IS_TYPE)
            && let Some(t) = QualType::from_raw(n.a())
        {
            self.type_exprs.clear();
            ast.types.written_exprs(t, &mut self.type_exprs);
            for &te in &self.type_exprs {
                self.work.push(WorkItem::Expr(te));
            }
        } else if matches!(
            kind,
            ExprKind::CXXUnresolvedConstructExpr
                | ExprKind::CXXTemporaryObjectExpr
                | ExprKind::CXXScalarValueInitExpr
        ) {
            // WP-191 fix round 3 MF-1: `T<(N ^ 1)>{}`, `T<sizeof(a == a)>()`.
            let t = if kind == ExprKind::CXXUnresolvedConstructExpr {
                ex.unresolved_construct_type(e)
            } else {
                n.ty()
            };
            self.type_exprs.clear();
            ast.types.written_exprs(t, &mut self.type_exprs);
            for &te in &self.type_exprs {
                self.work.push(WorkItem::Expr(te));
            }
        } else if kind == ExprKind::CXXNewExpr {
            let extra = ex.new_extra(e);
            self.type_exprs.clear();
            ast.types.written_exprs(extra.allocated_ty, &mut self.type_exprs);
            for &te in &self.type_exprs {
                self.work.push(WorkItem::Expr(te));
            }
        }
        self.push_name_written_exprs(e, kind);
        self.kids.clear();
        ex.children_into(e, &ast.lists, &mut self.kids);
        for &c in &self.kids {
            self.work.push(WorkItem::Expr(c));
        }
        self.work[mark..].reverse();
    }

    /// WP-191 fix round 3 MF-1: the expressions written in a name
    /// expression's nested-name-specifier and explicit template arguments
    /// (`same<decltype(a == a), bool>`, `g<sizeof(a == a)>()`,
    /// `I<(N / 2)>::value`), in a concept-id's arguments (`C<decltype(a +
    /// a)>`) and in a type trait's type operands. `ExprArena::children`
    /// holds none of them.
    fn push_name_written_exprs(&mut self, e: ExprId, kind: ExprKind) {
        let ast = self.ast;
        let ex = &ast.exprs;
        let (qualifier, args) = match kind {
            ExprKind::DeclRefExpr => {
                ex.decl_ref_extra(e).map_or((None, None), |x| (x.qualifier, x.template_args))
            }
            ExprKind::MemberExpr | ExprKind::CXXDependentScopeMemberExpr => {
                ast.member_access_name(e).map_or((None, None), |x| (x.qualifier, x.template_args))
            }
            ExprKind::UnresolvedLookupExpr => {
                (ast.templates.expr_nns.get(e).copied(), ast.templates.expr_targs.get(e).copied())
            }
            // The qualifier of a `DependentScopeDeclRefExpr` is its `a`.
            ExprKind::DependentScopeDeclRefExpr => {
                (NnsId::from_raw(ex.get(e).a()), ast.templates.expr_targs.get(e).copied())
            }
            ExprKind::ConceptSpecializationExpr => {
                (ast.templates.expr_nns.get(e).copied(), ex.concept_spec_args(e))
            }
            ExprKind::TypeTraitExpr => {
                self.type_exprs.clear();
                for t in ast.lists.iter::<QualType>(ex.type_trait_args(e)) {
                    ast.types.written_exprs(t, &mut self.type_exprs);
                }
                for &te in &self.type_exprs {
                    self.work.push(WorkItem::Expr(te));
                }
                return;
            }
            _ => return,
        };
        self.type_exprs.clear();
        let mut nns = qualifier;
        for _ in 0..512 {
            let Some(n) = nns else { break };
            nns = match ast.types.nns_view(n) {
                Nns::Type { prefix, ty, .. } => {
                    ast.types.written_exprs(ty, &mut self.type_exprs);
                    prefix
                }
                Nns::Splice(x) => {
                    self.type_exprs.push(x);
                    None
                }
                Nns::Namespace { prefix, .. }
                | Nns::NamespaceAlias { prefix, .. }
                | Nns::Identifier { prefix, .. } => prefix,
                Nns::Global => None,
            };
        }
        if let Some(l) = args {
            ast.types.written_arg_exprs(l, &mut self.type_exprs);
        }
        for &te in &self.type_exprs {
            self.work.push(WorkItem::Expr(te));
        }
    }

    // -----------------------------------------------------------------------
    // Per-expression-kind handlers
    // -----------------------------------------------------------------------

    fn handle_operator_call(&mut self, e: ExprId) {
        let ast = self.ast;
        let ex = &ast.exprs;
        let n = *ex.get(e);
        let ast_callee = callee_decl(ast, ex.callee(e));
        self.handle_operator_call_resolved(e, n.is_type_dependent(), ast_callee);
    }

    fn push_out(&mut self, op: OperatorExpr) {
        if op.spec.is_none() {
            self.pattern_kinds.entry(op.op_range.lo).or_insert(op.kind);
            self.main_visited.insert(op.op_range.lo);
        }
        self.out.push(op);
    }

    /// WP-191 fix round 5 SF-e1: a subscript with a braced-init-list index
    /// (`m[{a, b}]`) is a `CXXOperatorCallExpr` even when it is
    /// type-dependent ([over.sub]: no built-in candidate takes a list; as
    /// clang builds it). It is a dependent subscript, in a pattern or in a
    /// template still dependent under a specialization (a generic lambda's
    /// body), walked under each specialization that resolves it, as
    /// `emit_builtin_or_dependent` gives a dependent `ArraySubscriptExpr`.
    /// Whether `e` (type-dependent) is one, and its entry was pushed; any
    /// other type-dependent form fails closed in the caller, in every
    /// build.
    fn braced_dependent_subscript(
        &mut self,
        e: ExprId,
        op: OO,
        raw_args: &[ExprId],
        kind: OperatorKind,
        expr_range: Span,
    ) -> bool {
        let ast = self.ast;
        let ex = &ast.exprs;
        if op != OO::Subscript
            || !raw_args
                .iter()
                .any(|&a| ex.get(unpeel_implicit(ast, a)).kind() == ExprKind::InitListExpr)
        {
            return false;
        }
        let loc = ex.get(e).loc();
        self.push_out(OperatorExpr {
            expr: Some(e),
            spec: self.current_spec,
            kind,
            expr_range,
            op_range: self.token_span(loc),
            callee: OperatorCallee::Dependent,
            assoc: AssocSetResult::Unknown(AssocUnknown::DependentOrError),
        });
        true
    }

    fn handle_operator_call_resolved(
        &mut self,
        e: ExprId,
        is_type_dependent: bool,
        ast_callee: Option<DeclId>,
    ) {
        let ast = self.ast;
        let ex = &ast.exprs;
        let n = *ex.get(e);
        let op = ex.operator_call_op(e);
        let raw_args: Vec<ExprId> = ast.lists.iter::<ExprId>(ex.call_args(e)).collect();
        let kind = operator_call_kind(op, &raw_args);
        let operands: Vec<ExprId> = raw_args
            .iter()
            .copied()
            .filter(|&a| ex.get(a).kind() != ExprKind::CXXDefaultArgExpr)
            .map(|a| unpeel_implicit(ast, a))
            .collect();
        let expr_range = self.expr_span(e);
        if is_type_dependent && self.braced_dependent_subscript(e, op, &raw_args, kind, expr_range)
        {
            return;
        }
        if is_type_dependent {
            // WP-191 fix round 2 MF-A: no Kiln row backs a set here.
            let assoc = if self.current_spec.is_some() {
                AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement)
            } else {
                AssocSetResult::Unknown(AssocUnknown::DependentOrError)
            };
            self.push_out(OperatorExpr {
                expr: Some(e),
                spec: self.current_spec,
                kind,
                expr_range,
                op_range: self.token_span(n.loc()),
                callee: OperatorCallee::Unknown(CAUSE_DEPENDENT_OPERATOR_CALL),
                assoc,
            });
            return;
        }
        if self.check_kiln_rows && self.current_spec.is_none() {
            debug_assert!(
                ast_callee.is_some(),
                "walked CXXOperatorCallExpr {:?} at {:?} has no resolved callee declaration",
                op,
                n.loc()
            );
        }
        let Some(ast_callee) = ast_callee else {
            // WP-191 fix round 2 MF-A: no Kiln row backs a set here.
            let assoc = if self.current_spec.is_some() {
                AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement)
            } else {
                AssocSetResult::Unknown(AssocUnknown::NoKilnSet)
            };
            self.push_out(OperatorExpr {
                expr: Some(e),
                spec: self.current_spec,
                kind,
                expr_range,
                op_range: self.token_span(n.loc()),
                callee: OperatorCallee::Unknown(CAUSE_UNRESOLVED_CALLEE),
                assoc,
            });
            return;
        };
        let fallback_bounds = if op == OO::Comma
            && let [lhs, rhs] = raw_args.as_slice()
        {
            Some(RowFallbackBounds::Comma(
                ast.end_loc(*lhs),
                ast.begin_loc_memo(*rhs, &mut self.begin_memo),
            ))
        } else if op == OO::Call
            && self.current_spec.is_some()
            && let Some(&obj) = raw_args.first()
        {
            let after = raw_args
                .get(1)
                .filter(|&&a| ex.get(a).kind() != ExprKind::CXXDefaultArgExpr)
                .map_or_else(|| ast.end_loc(e), |&a| ast.begin_loc_memo(a, &mut self.begin_memo));
            Some(RowFallbackBounds::SpecCall(ast.end_loc(obj), after))
        } else if op == OO::Arrow
            && self.current_spec.is_some()
            && let Some(&obj) = raw_args.first()
        {
            // WP-191 fix round 2 SF-2: a rebuilt `operator->` call (Kiln
            // §21.2) can sit at the member name, its row at `->`, which lies
            // between the object's end and that name.
            Some(RowFallbackBounds::SpecCall(ast.end_loc(obj), n.loc()))
        } else {
            None
        };
        self.emit_overloaded_call(
            e,
            kind,
            n.loc(),
            ast_callee,
            fallback_bounds,
            expr_range,
            &operands,
            RewriteExpect::None,
        );
    }

    fn handle_rewritten_binary(&mut self, e: ExprId) {
        let ast = self.ast;
        let ex = &ast.exprs;
        let n = *ex.get(e);
        let (_, list) = ex.rewritten_written(e);
        let raw_written: Vec<ExprId> = ast.lists.iter::<ExprId>(list).collect();
        let expr_range = match raw_written.as_slice() {
            [lhs, rhs] => {
                let lo = self.ast.begin_loc_memo(*lhs, &mut self.begin_memo);
                let end_tok = self.ast.end_loc(*rhs);
                Span::new(lo, self.fast_token_end(end_tok))
            }
            _ => self.expr_span(e),
        };
        let written: Vec<ExprId> = raw_written.iter().map(|&a| unpeel_implicit(ast, a)).collect();

        let Some((first, second, reversed)) = rewritten_calls(ast, e, n.loc()) else {
            // Rewritten form with no overloaded call (should not occur on
            // valid C++, fail-closed if operands are overloadable).
            if written.iter().any(|&o| is_overloadable_expr(ast, o)) {
                self.push_out(OperatorExpr {
                    expr: Some(e),
                    spec: self.current_spec,
                    kind: OperatorKind::RewrittenComparison,
                    expr_range,
                    op_range: self.token_span(n.loc()),
                    callee: OperatorCallee::Unknown(CAUSE_NO_KILN_ROW),
                    assoc: AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
                });
            }
            return;
        };

        self.emit_rewritten_call_opt(
            e,
            callee_decl(ast, ex.callee(first)),
            expr_range,
            &written,
            RewriteExpect::Rewritten { reversed },
        );

        if let Some(sec) = second {
            let sec_args: Vec<ExprId> = ast
                .lists
                .iter::<ExprId>(ex.call_args(sec))
                .map(|a| unpeel_implicit(ast, a))
                .collect();
            self.emit_rewritten_call_opt(
                e,
                callee_decl(ast, ex.callee(sec)),
                expr_range,
                &sec_args,
                RewriteExpect::RewrittenAnyOrder,
            );
        }
    }

    fn emit_rewritten_call_opt(
        &mut self,
        expr: ExprId,
        decl: Option<DeclId>,
        expr_range: Span,
        operands: &[ExprId],
        expected_rewritten: RewriteExpect,
    ) {
        let op_loc = self.ast.exprs.get(expr).loc();
        if self.check_kiln_rows && self.current_spec.is_none() {
            debug_assert!(
                decl.is_some(),
                "walked CXXRewrittenBinaryOperator at {op_loc:?} has no resolved callee declaration"
            );
        }
        let Some(decl) = decl else {
            // WP-191 fix round 2 MF-A: no Kiln row backs a set here.
            let assoc = if self.current_spec.is_some() {
                AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement)
            } else {
                AssocSetResult::Unknown(AssocUnknown::NoKilnSet)
            };
            self.push_out(OperatorExpr {
                expr: Some(expr),
                spec: self.current_spec,
                kind: OperatorKind::RewrittenComparison,
                expr_range,
                op_range: self.token_span(op_loc),
                callee: OperatorCallee::Unknown(CAUSE_UNRESOLVED_CALLEE),
                assoc,
            });
            return;
        };
        self.emit_overloaded_call(
            expr,
            OperatorKind::RewrittenComparison,
            op_loc,
            decl,
            None,
            expr_range,
            operands,
            expected_rewritten,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_overloaded_call(
        &mut self,
        expr: ExprId,
        kind: OperatorKind,
        op_loc: Loc,
        ast_callee: DeclId,
        fallback_bounds: Option<RowFallbackBounds>,
        expr_range: Span,
        operands: &[ExprId],
        expected_rewritten: RewriteExpect,
    ) {
        if !expr_range.lo.is_valid() || !expr_range.hi.is_valid() {
            self.push_out(OperatorExpr {
                expr: Some(expr),
                spec: self.current_spec,
                kind,
                expr_range,
                op_range: self.token_span(op_loc),
                callee: OperatorCallee::Unknown(CAUSE_NO_EXTENT),
                assoc: AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            });
            return;
        }
        if self.check_unplaceable(op_loc) {
            self.push_out(OperatorExpr {
                expr: Some(expr),
                spec: self.current_spec,
                kind,
                expr_range,
                op_range: self.token_span(op_loc),
                callee: OperatorCallee::Unknown(CAUSE_UNPLACEABLE_KILN_ROW),
                assoc: AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            });
            return;
        }
        let row = self.find_kiln_row(op_loc, ast_callee, fallback_bounds);
        // Under Kiln §21.2 (KS9), a non-dependent expression copied during
        // substitution (e.g. `unshare_temporaries`) has a fresh `ExprId` but
        // no `SpecRef` row because it was already recorded once in the main
        // table and emitted in Phase 1; do not emit a spurious duplicate.
        if row.is_none()
            && self.current_spec.is_some()
            && self.find_main_kiln_row(op_loc, ast_callee, fallback_bounds).is_some()
        {
            return;
        }
        // WP-191 MF1: Phase 2 (`current_spec.is_some()`) NEVER panics via
        // `debug_assert!` on Kiln row correspondence (Kiln §21.2 does not
        // promise matching rows for fold inner combinations at `...` etc.).
        if self.check_kiln_rows && self.current_spec.is_none() {
            debug_assert!(
                row.is_some(),
                "walked {kind:?} at {op_loc:?} naming {ast_callee:?} (spec={:?}) has no matching Kiln Role::Operator row",
                self.current_spec
            );
            if let Some(ref r) = row {
                debug_assert_eq!(
                    r.entity, ast_callee,
                    "walked {kind:?} callee disagrees with Kiln row"
                );
                match expected_rewritten {
                    RewriteExpect::None => {}
                    RewriteExpect::RewrittenAnyOrder => {
                        debug_assert!(
                            r.rewritten,
                            "Kiln row for rewritten comparison missing REWRITTEN"
                        );
                    }
                    RewriteExpect::Rewritten { reversed } => {
                        debug_assert!(
                            r.rewritten,
                            "Kiln row for rewritten comparison missing REWRITTEN"
                        );
                        debug_assert_eq!(
                            r.reversed, reversed,
                            "Kiln row REVERSED disagrees with AST walk"
                        );
                    }
                }
            }
        }
        let walk_assoc = associated_set_of_exprs_cached(self.ast, operands, &mut self.assoc_cache);
        let (op_range, callee, assoc) = match row {
            Some(r) => {
                let flags_disagree = match expected_rewritten {
                    RewriteExpect::None => false,
                    RewriteExpect::RewrittenAnyOrder => !r.rewritten,
                    RewriteExpect::Rewritten { reversed } => !r.rewritten || r.reversed != reversed,
                };
                if r.entity != ast_callee || flags_disagree {
                    (
                        r.range,
                        OperatorCallee::Unknown(CAUSE_KILN_WALK_DISAGREEMENT),
                        AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
                    )
                } else {
                    let member_only = is_member_only_operator(self.ast, expr, kind);
                    let assoc = cross_check_assoc(r.adl.as_ref(), walk_assoc, member_only);
                    (r.range, r.to_callee(), assoc)
                }
            }
            // WP-191 MF1/MF2: no Kiln row => fail closed on BOTH callee and
            // assoc (never synthesize a `Known` fact from the walk alone).
            None => (
                self.token_span(op_loc),
                OperatorCallee::Unknown(CAUSE_NO_KILN_ROW),
                AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            ),
        };
        self.push_out(OperatorExpr {
            expr: Some(expr),
            spec: self.current_spec,
            kind,
            expr_range,
            op_range,
            callee,
            assoc,
        });
    }

    fn handle_builtin_binary(&mut self, e: ExprId) {
        let ast = self.ast;
        let ex = &ast.exprs;
        if ex.binary_op(e) == BinaryOp::PtrMemD {
            // `.*` is never overloadable ([over.oper]/3).
            self.note_nonoverloadable(ex.get(e).loc());
            return;
        }
        let n = *ex.get(e);
        let lhs = unpeel_implicit(ast, ExprId::new(n.a()));
        let rhs = unpeel_implicit(ast, ExprId::new(n.b()));
        self.emit_builtin_or_dependent(
            e,
            OperatorKind::Binary,
            n.loc(),
            n.is_type_dependent(),
            &[lhs, rhs],
        );
    }

    fn handle_builtin_compound_assign(&mut self, e: ExprId) {
        let ast = self.ast;
        let ex = &ast.exprs;
        let n = *ex.get(e);
        let lhs = unpeel_implicit(ast, ExprId::new(n.a()));
        let rhs = unpeel_implicit(ast, ex.compound_assign(e).rhs);
        self.emit_builtin_or_dependent(
            e,
            OperatorKind::Binary,
            n.loc(),
            n.is_type_dependent(),
            &[lhs, rhs],
        );
    }

    fn handle_builtin_unary(&mut self, e: ExprId) {
        let ast = self.ast;
        let ex = &ast.exprs;
        let op = ex.unary_op(e);
        if matches!(op, UnaryOp::Real | UnaryOp::Imag | UnaryOp::Extension | UnaryOp::Coawait) {
            return;
        }
        let n = *ex.get(e);
        let arg = unpeel_implicit(ast, ex.operand(e));
        self.emit_builtin_or_dependent(
            e,
            OperatorKind::Unary,
            n.loc(),
            n.is_type_dependent(),
            &[arg],
        );
    }

    fn handle_builtin_subscript(&mut self, e: ExprId) {
        let ast = self.ast;
        let ex = &ast.exprs;
        let n = *ex.get(e);
        let base = unpeel_implicit(ast, ExprId::new(n.a()));
        let idx = unpeel_implicit(ast, ExprId::new(n.b()));
        self.emit_builtin_or_dependent(
            e,
            OperatorKind::Subscript,
            n.loc(),
            n.is_type_dependent(),
            &[base, idx],
        );
    }

    fn handle_call_expr(&mut self, e: ExprId) {
        let ast = self.ast;
        let ex = &ast.exprs;
        if ast.is_udl_call(e) {
            return;
        }
        let n = *ex.get(e);
        let callee_expr = ex.callee(e);
        // Surrogate call function ([over.call.object]/2): callee is an
        // implicit user-defined conversion from a class object to a pointer
        // or reference to function.
        if let Some((conv, obj)) = surrogate_call(ast, callee_expr) {
            let mut operands = vec![unpeel_implicit(ast, obj)];
            let mut first_arg = None;
            for a in ast.lists.iter::<ExprId>(ex.call_args(e)) {
                if ex.get(a).kind() != ExprKind::CXXDefaultArgExpr {
                    if first_arg.is_none() {
                        first_arg = Some(a);
                    }
                    operands.push(unpeel_implicit(ast, a));
                }
            }
            let fallback_bounds = if self.current_spec.is_some() {
                let after = first_arg.map_or_else(
                    || ast.end_loc(e),
                    |a| ast.begin_loc_memo(a, &mut self.begin_memo),
                );
                Some(RowFallbackBounds::SpecCall(ast.end_loc(obj), after))
            } else {
                None
            };
            let expr_range = self.expr_span(e);
            self.emit_overloaded_call(
                e,
                OperatorKind::Call,
                n.loc(),
                conv,
                fallback_bounds,
                expr_range,
                &operands,
                RewriteExpect::None,
            );
            return;
        }
        if self.row_spec.is_none() && n.is_type_dependent() && !names_function(ast, callee_expr) {
            // WP-191 fix round 2 SF-5: Kiln's dependent `(` (§18.13.6).
            self.main_visited.insert(n.loc());
        }
        // WP-191 fix round 2 MF-C: a rebuilt call through a non-class
        // callee (`fn_ptr(x)`, a function reference) is Kiln's `SPEC_BUILTIN`
        // row at the `(` after the callee.
        if self.row_spec.is_some()
            && !n.is_type_dependent()
            && !names_function(ast, callee_expr)
            && !is_overloadable_expr(ast, unpeel_implicit(ast, callee_expr))
            && let Some(lparen) = self.next_token_start(ast.end_loc(callee_expr))
        {
            self.note_nonoverloadable(lparen);
        }
        // Dependent call whose callee is not a function name and could have
        // class type (e.g. `t(x)` where `T t`).
        if n.is_type_dependent()
            && !names_function(ast, callee_expr)
            && is_overloadable_expr(ast, unpeel_implicit(ast, callee_expr))
        {
            let expr_range = self.expr_span(e);
            // WP-191 fix round 2 N-2: a call rebuilt during substitution (a
            // generic lambda's body in an instantiation) has its `loc` at
            // `begin_loc(callee)` (Kiln §21.2); its operator token is the `(`
            // after the callee.
            let lparen = if self.current_spec.is_some() {
                self.next_token_start(ast.end_loc(callee_expr)).unwrap_or(n.loc())
            } else {
                n.loc()
            };
            let op_range = self.token_span(lparen);
            self.push_out(OperatorExpr {
                expr: Some(e),
                spec: self.current_spec,
                kind: OperatorKind::Call,
                expr_range,
                op_range,
                callee: OperatorCallee::Dependent,
                // WP-191 fix round 2 MF-A: a dependent operator has no
                // associated set until it is instantiated.
                assoc: AssocSetResult::Unknown(AssocUnknown::DependentOrError),
            });
        }
    }

    fn handle_dependent_member(&mut self, e: ExprId) {
        let ast = self.ast;
        let ex = &ast.exprs;
        let n = *ex.get(e);
        if n.kind() == ExprKind::CXXPseudoDestructorExpr {
            self.handle_pseudo_destructor(e);
            return;
        }
        // `n.aux() & 1 != 0` marks `->` (vs `.`).
        if n.aux() & 1 == 0 {
            return;
        }
        let Some(written_base) = ExprId::from_raw(n.a()) else { return };
        let base = unpeel_implicit(ast, written_base);
        // WP-191 fix round 2 N-2: the entry's token is Kiln's `->`
        // (`PatternNode::Oper(e, 0)`), not the member name at `n.loc()`.
        // Fix round 3 MF-1: a `->` whose row is `REF_UNRESOLVED` (a
        // non-dependent class object, `(*p)->template f<T>()`) has no
        // pattern entry; its token is the `->` after the object.
        let arrow = self.oper_entry_loc(e, 0).or_else(|| self.arrow_token_after(written_base));
        if self.row_spec.is_none()
            && let Some(a) = arrow
        {
            self.arrow_tokens.insert(n.loc(), a);
            self.main_visited.insert(a);
        }
        if is_overloadable_expr(ast, base) {
            let expr_range = self.expr_span(e);
            let op_range = self.token_span(arrow.unwrap_or(n.loc()));
            self.push_out(OperatorExpr {
                expr: Some(e),
                spec: self.current_spec,
                kind: OperatorKind::Arrow,
                expr_range,
                op_range,
                callee: OperatorCallee::Dependent,
                assoc: AssocSetResult::Unknown(AssocUnknown::DependentOrError),
            });
        }
    }

    /// A dependent `p->~T()` (WP-191 fix round 2 SF-5): Kiln gives its
    /// `->` a DEPENDENT row (`PatternNode::Oper(e, 0)`) when the object is
    /// dependent; the entry is `Dependent` like a dependent member `->`.
    fn handle_pseudo_destructor(&mut self, e: ExprId) {
        let ast = self.ast;
        let (base, arrow_flag, _) = ast.exprs.pseudo_destructor(e);
        if !arrow_flag {
            return;
        }
        let Some(arrow) = self.oper_entry_loc(e, 0) else { return };
        if self.row_spec.is_some() {
            return;
        }
        self.main_visited.insert(arrow);
        let base = unpeel_implicit(ast, base);
        if is_overloadable_expr(ast, base) {
            let expr_range = self.expr_span(e);
            let op_range = self.token_span(arrow);
            self.push_out(OperatorExpr {
                expr: Some(e),
                spec: self.current_spec,
                kind: OperatorKind::Arrow,
                expr_range,
                op_range,
                callee: OperatorCallee::Dependent,
                assoc: AssocSetResult::Unknown(AssocUnknown::DependentOrError),
            });
        }
    }

    fn handle_fold(&mut self, e: ExprId) {
        let ast = self.ast;
        let n = *ast.exprs.get(e);
        if self.row_spec.is_none() {
            let tokens: Vec<Loc> = [self.oper_entry_loc(e, 0), self.oper_entry_loc(e, 1)]
                .into_iter()
                .flatten()
                .collect();
            let operands: Vec<Span> = [ExprId::from_raw(n.a()), ExprId::from_raw(n.b())]
                .into_iter()
                .flatten()
                .map(|o| self.expr_span(o))
                .collect();
            self.main_visited.extend(tokens.iter().copied());
            if let Some(&op_tok) = tokens.first() {
                // A unary fold's `...` follows the `(` of a left fold
                // `(... op e)` and the operator of a right fold `(e op ...)`.
                let lhs = ExprId::from_raw(n.a());
                let rhs = ExprId::from_raw(n.b());
                let before = match (lhs, rhs) {
                    (None, Some(_)) => Some(n.loc()),
                    (Some(_), None) => Some(op_tok),
                    _ => None,
                };
                if let Some(ellipsis) = before.and_then(|b| self.next_token_start(b)) {
                    self.fold_ellipses.insert(ellipsis, n.loc());
                }
                self.fold_info.insert(n.loc(), FoldInfo { tokens, operands });
            }
        }
        let ops: Vec<ExprId> = [ExprId::from_raw(n.a()), ExprId::from_raw(n.b())]
            .into_iter()
            .flatten()
            .map(|o| unpeel_implicit(ast, o))
            .collect();
        if ops.iter().any(|&o| is_overloadable_expr(ast, o)) {
            let expr_range = self.expr_span(e);
            let op_range = self.token_span(n.loc());
            self.push_out(OperatorExpr {
                expr: Some(e),
                spec: self.current_spec,
                kind: OperatorKind::Fold,
                expr_range,
                op_range,
                callee: OperatorCallee::Dependent,
                assoc: AssocSetResult::Unknown(AssocUnknown::DependentOrError),
            });
        }
    }

    fn handle_coawait(&mut self, e: ExprId) {
        let ast = self.ast;
        let ex = &ast.exprs;
        let n = *ex.get(e);
        let expr_range = self.expr_span(e);
        // WP-191 fix round 2 MF-B: the awaitable `operator co_await` lookup
        // ran on is the promise's `await_transform` result where there is
        // one ([expr.await]/3.2), not the written operand. With no
        // `operator co_await`, Kiln's awaiter (`parts.common`) is that
        // awaitable itself (materialized when a prvalue).
        let mut awaitable = unpeel_implicit(ast, ex.coawait_operand(e, &ast.lists));
        if let Some(parts) = ex.coawait_parts(e, &ast.lists) {
            awaitable = unpeel_implicit(ast, parts.common);
            let common = peel_wrappers(ast, parts.common);
            if ex.get(common).kind() == ExprKind::CXXOperatorCallExpr
                && ex.operator_call_op(common) == OO::Coawait
                && ex.get(common).loc() == n.loc()
                && let Some(ast_callee) = callee_decl(ast, ex.callee(common))
            {
                let args: Vec<ExprId> = ast
                    .lists
                    .iter::<ExprId>(ex.call_args(common))
                    .map(|a| unpeel_implicit(ast, a))
                    .collect();
                self.emit_overloaded_call(
                    e,
                    OperatorKind::Coawait,
                    n.loc(),
                    ast_callee,
                    None,
                    expr_range,
                    &args,
                    RewriteExpect::None,
                );
                return;
            }
        }
        // No `operator co_await` selected (the awaitable is its own awaiter).
        if !is_overloadable_expr(ast, awaitable) {
            self.note_nonoverloadable(n.loc());
            return;
        }
        let (op_range, callee, assoc) = if self.check_unplaceable(n.loc()) {
            (
                self.token_span(n.loc()),
                OperatorCallee::Unknown(CAUSE_UNPLACEABLE_KILN_ROW),
                AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            )
        } else if self.has_resolved_kiln_row(n.loc()) {
            if self.check_kiln_rows && self.current_spec.is_none() {
                debug_assert!(
                    false,
                    "walked built-in CoawaitExpr at {:?} unexpectedly has a Kiln Role::Operator row",
                    n.loc()
                );
            }
            (
                self.token_span(n.loc()),
                OperatorCallee::Unknown(CAUSE_UNEXPECTED_KILN_ROW),
                AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            )
        } else if let Some(bi) = self.find_kiln_builtin(n.loc()) {
            // A `SPEC_BUILTIN` row with no ADL set (Kiln K2): non-member
            // `operator co_await` lookup ran, so `Unknown(NoKilnSet)`.
            let walk_assoc =
                associated_set_of_exprs_cached(ast, &[awaitable], &mut self.assoc_cache);
            let assoc = cross_check_assoc(bi.adl.as_ref(), walk_assoc, false);
            (bi.range, OperatorCallee::Builtin, assoc)
        } else if self.current_spec.is_some() {
            if self.kiln_builtin_ops.contains_key(&n.loc()) {
                return;
            }
            // Phase 2: Kiln §18.13.6 records `SPEC_BUILTIN` when an
            // instantiated `DependentCoawaitExpr` selects no operator; a
            // missing row must fail closed (WP-191 MF2).
            (
                self.token_span(n.loc()),
                OperatorCallee::Unknown(CAUSE_NO_KILN_ROW),
                AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            )
        } else {
            // Phase 1: Kiln §18.13.6 intentionally records no entry for a
            // non-dependent `co_await` whose awaitable is its own awaiter
            // (the AST confirms no `operator co_await` call). Non-member
            // `operator co_await` lookup still ran ADL on the awaitable,
            // and Kiln gives no set: the walk's alone is not trusted
            // (WP-191 fix round 2 MF-A, W3).
            (
                self.token_span(n.loc()),
                OperatorCallee::Builtin,
                AssocSetResult::Unknown(AssocUnknown::NoKilnSet),
            )
        };
        self.push_out(OperatorExpr {
            expr: Some(e),
            spec: self.current_spec,
            kind: OperatorKind::Coawait,
            expr_range,
            op_range,
            callee,
            assoc,
        });
    }

    fn handle_dependent_coawait(&mut self, e: ExprId) {
        let ast = self.ast;
        let n = *ast.exprs.get(e);
        let expr_range = self.expr_span(e);
        let op_range = self.token_span(n.loc());
        self.push_out(OperatorExpr {
            expr: Some(e),
            spec: self.current_spec,
            kind: OperatorKind::Coawait,
            expr_range,
            op_range,
            callee: OperatorCallee::Dependent,
            assoc: AssocSetResult::Unknown(AssocUnknown::DependentOrError),
        });
    }

    fn emit_builtin_or_dependent(
        &mut self,
        e: ExprId,
        kind: OperatorKind,
        op_loc: Loc,
        type_dependent: bool,
        operands: &[ExprId],
    ) {
        let ast = self.ast;
        if !operands.iter().any(|&o| is_overloadable_expr(ast, o)) {
            self.note_nonoverloadable(op_loc);
            return;
        }
        let expr_range = self.expr_span(e);
        if !expr_range.lo.is_valid() || !expr_range.hi.is_valid() {
            self.push_out(OperatorExpr {
                expr: Some(e),
                spec: self.current_spec,
                kind,
                expr_range,
                op_range: self.token_span(op_loc),
                callee: OperatorCallee::Unknown(CAUSE_NO_EXTENT),
                assoc: AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            });
            return;
        }
        if type_dependent {
            self.push_out(OperatorExpr {
                expr: Some(e),
                spec: self.current_spec,
                kind,
                expr_range,
                op_range: self.token_span(op_loc),
                callee: OperatorCallee::Dependent,
                assoc: AssocSetResult::Unknown(AssocUnknown::DependentOrError),
            });
            return;
        }
        let walk_assoc = associated_set_of_exprs_cached(ast, operands, &mut self.assoc_cache);
        let (op_range, callee, assoc) = if self.check_unplaceable(op_loc) {
            (
                self.token_span(op_loc),
                OperatorCallee::Unknown(CAUSE_UNPLACEABLE_KILN_ROW),
                AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            )
        } else if self.has_resolved_kiln_row(op_loc) {
            if self.check_kiln_rows && self.current_spec.is_none() {
                debug_assert!(
                    false,
                    "walked built-in operator {kind:?} at {op_loc:?} unexpectedly has a resolved Kiln Role::Operator row"
                );
            }
            (
                self.token_span(op_loc),
                OperatorCallee::Unknown(CAUSE_UNEXPECTED_KILN_ROW),
                AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            )
        } else if let Some(bi) = self.find_kiln_builtin(op_loc) {
            let member_only = is_member_only_operator(ast, e, kind);
            let assoc = cross_check_assoc(bi.adl.as_ref(), walk_assoc, member_only);
            (bi.range, OperatorCallee::Builtin, assoc)
        } else if self.current_spec.is_some() {
            if self.kiln_builtin_ops.contains_key(&op_loc) {
                // Non-dependent built-in copied during substitution; already
                // emitted in Phase 1.
                return;
            }
            if is_kiln_no_builtin_row_form(ast, e, operands) {
                // WP-191 fix round 2 SF-3: a §18.13.1 no-row form (`enum =
                // enum`, `int = class`, `ptr[enum]`, `&C::m`) has no Kiln row
                // in Phase 2 either, and never runs ADL or selects an
                // operator function. A non-dependent copy of a Phase 1 entry
                // (Kiln §21.2 `unshare_temporaries`, `a = (mk(), lib::e2)`)
                // is a duplicate; a rebuilt dependent one (`i = c` with `int
                // i` and `C c` dependent) is accepted as Phase 1 accepts it.
                if self.phase1_no_row_builtins.contains(&op_loc) {
                    return;
                }
                (self.token_span(op_loc), OperatorCallee::Builtin, walk_assoc)
            } else {
                // WP-191 MF2: Kiln records `SPEC_BUILTIN` at this pin
                // (`fd3b10ed0`); never synthesize a `Known` / `Builtin` fact
                // from the walk alone when no Kiln row matches (e.g. a fold's
                // inner combinations built at `...` with a pack element's
                // extent).
                (
                    self.token_span(op_loc),
                    OperatorCallee::Unknown(CAUSE_NO_KILN_ROW),
                    AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
                )
            }
        } else if is_kiln_no_builtin_row_form(ast, e, operands) {
            // Phase 1: Kiln §18.13.1 intentionally records no `REF_BUILTIN`
            // entry for non-overloadable built-in forms (`enum = enum`,
            // `int = class`, `ptr[enum]`, `&C::m`). None of them runs ADL or
            // can select an operator function, so the walk's set is never
            // consulted by lookup (see the spec's audit, WP-191 fix round 2).
            self.phase1_no_row_builtins.insert(op_loc);
            (self.token_span(op_loc), OperatorCallee::Builtin, walk_assoc)
        } else {
            // Phase 1: Kiln §18.13.1 promises `REF_BUILTIN` for every other
            // built-in on a class or enum operand; a missing row fails closed.
            (
                self.token_span(op_loc),
                OperatorCallee::Unknown(CAUSE_NO_KILN_ROW),
                AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            )
        };
        self.push_out(OperatorExpr {
            expr: Some(e),
            spec: self.current_spec,
            kind,
            expr_range,
            op_range,
            callee,
            assoc,
        });
    }

    // -----------------------------------------------------------------------
    // Helpers
    // -----------------------------------------------------------------------

    /// WP-191 fix round 2 SF-1: the key of `inst`'s `SpecRef` rows. Kiln
    /// instantiates the initialisers of a static data member (in-class
    /// `static const` integral), of an enum's enumerators and of
    /// anonymous-union members together with their class, and keys their
    /// rows on the enclosing class specialization, while the walk visits
    /// them under the member's own key. When `inst` owns no `SpecRef` row
    /// itself and is a `Var`, `Field`, `Enum` or anonymous record whose
    /// context chain reaches a named class through anonymous records only,
    /// and that class owns rows, its rows are `inst`'s. A row is still
    /// matched by its exact `(key, loc)` and entity (one token belongs to
    /// one member's initialiser), so no check is loosened; a named nested
    /// class, a function or anything else keeps its own key.
    fn row_spec_for(&self, inst: DeclId) -> DeclId {
        if self.kiln_spec_decls.contains(&inst) {
            return inst;
        }
        let ast = self.ast;
        let is_anon_record = |d: DeclId| {
            ast.decls.record(d).is_some_and(|r| r.defn.contains(DefinitionBits::ANONYMOUS))
        };
        if !matches!(ast.decls.get(inst).kind(), DeclKind::Var | DeclKind::Field | DeclKind::Enum)
            && !is_anon_record(inst)
        {
            return inst;
        }
        let mut d = inst;
        while let Some(c) = ast.decls.get(d).ctx() {
            if is_anon_record(c) {
                d = c;
                continue;
            }
            if matches!(ast.decls.get(c).kind(), DeclKind::CXXRecord)
                && self.kiln_spec_decls.contains(&c)
            {
                return c;
            }
            break;
        }
        inst
    }

    /// The `->` token right after expression `base` (`None` when the next
    /// token is not a `->` or is in a macro expansion).
    fn arrow_token_after(&self, base: ExprId) -> Option<Loc> {
        let l = self.next_token_start(self.ast.end_loc(base))?;
        let sm = self.unit.sm();
        let (file, pos) = sm.offset_of(l)?;
        let bytes = sm.text(file).as_bytes();
        (bytes.get(pos as usize..pos as usize + 2) == Some(b"->".as_slice())).then_some(l)
    }

    /// The start of the token after the one at `loc`, in the same file
    /// (`None` for a macro location or none found nearby).
    fn next_token_start(&self, loc: Loc) -> Option<Loc> {
        if !loc.is_valid() || loc.is_macro() {
            return None;
        }
        let end = self.fast_token_end(loc);
        let sm = self.unit.sm();
        let (file, _) = sm.offset_of(end)?;
        let mut l = end;
        for _ in 0..4096 {
            if sm.offset_of(l).map(|(f, _)| f) != Some(file) {
                return None;
            }
            if self.unit.is_token_start(l) {
                return Some(l);
            }
            l = Loc::from_raw(l.to_raw() + 1);
        }
        None
    }

    /// The token of Kiln's `PatternNode::Oper(e, slot)` entry: the
    /// operator of a dependent node (a binary fold's second operator is
    /// slot 1).
    fn oper_entry_loc(&self, e: ExprId, slot: u8) -> Option<Loc> {
        let t = &self.ast.written_refs;
        t.pattern_entry(PatternNode::Oper(e, slot)).map(|id| t.get(id).range.lo)
    }

    /// WP-191 fix round 2 MF-C: a Phase 2 `ParenExpr` at a Phase 1 fold's
    /// `(` is that fold's expansion (Kiln §21.2). When it applies no
    /// overloadable operator (no combination, as for a single element or
    /// an empty pack, or only combinations with no class or enum operand),
    /// the fold's tokens were reached and are non-overloadable here.
    fn note_fold_expansion(&mut self, e: ExprId) {
        let ast = self.ast;
        let loc = ast.exprs.get(e).loc();
        let Some(info) = self.fold_info.get(&loc) else { return };
        let sm = self.unit.sm();
        let in_operand = |l: Loc| {
            info.operands.iter().any(|s| {
                unit_order(sm, s.lo, l) != Ordering::Greater
                    && unit_order(sm, l, s.hi) == Ordering::Less
            })
        };
        let mut overloadable = false;
        let mut stack = vec![ast.exprs.operand(e)];
        while let Some(x) = stack.pop() {
            let x = peel_wrappers(ast, x);
            let xn = ast.exprs.get(x);
            if in_operand(xn.loc()) {
                // An element or the init: no operator applied here.
                continue;
            }
            match xn.kind() {
                ExprKind::BinaryOperator | ExprKind::CompoundAssignOperator => {
                    let lhs = unpeel_implicit(ast, ExprId::new(xn.a()));
                    let rhs = unpeel_implicit(ast, ExprId::new(xn.b()));
                    if is_overloadable_expr(ast, lhs) || is_overloadable_expr(ast, rhs) {
                        overloadable = true;
                        break;
                    }
                    stack.push(ExprId::new(xn.a()));
                    stack.push(ExprId::new(xn.b()));
                }
                // Synthesized for an empty `&&`, `||` or `,` fold at `...`.
                ExprKind::CXXBoolLiteralExpr | ExprKind::CXXScalarValueInitExpr => {}
                _ => {
                    // An operator function call or a node not recognised as
                    // a combination: not excused.
                    overloadable = true;
                    break;
                }
            }
        }
        if !overloadable {
            let tokens = info.tokens.clone();
            for t in tokens {
                self.note_nonoverloadable(t);
            }
        }
    }

    /// WP-191 fix round 2 MF-C: a Phase 2 `MemberExpr` through `->` that
    /// rebuilds a Phase 1 dependent `t->m` on a pointer: Kiln's
    /// `SPEC_BUILTIN` row at the `->` is non-overloadable.
    fn note_rebuilt_arrow(&mut self, e: ExprId) {
        let ast = self.ast;
        let n = *ast.exprs.get(e);
        if !n.has(ExprFlags::ARROW) {
            return;
        }
        let Some(&arrow) = self.arrow_tokens.get(&n.loc()) else { return };
        let Some(base) = ExprId::from_raw(n.a()) else { return };
        if !is_overloadable_expr(ast, unpeel_implicit(ast, base)) {
            self.note_nonoverloadable(arrow);
        }
    }

    /// WP-191 fix round 2 MF-C: Phase 2 visited an operator at `op_loc`
    /// and found it non-overloadable.
    fn note_nonoverloadable(&mut self, op_loc: Loc) {
        match self.row_spec {
            Some(spec) => {
                self.spec_nonoverloadable.insert((spec, op_loc));
            }
            None => {
                self.main_visited.insert(op_loc);
            }
        }
    }

    fn check_unplaceable(&mut self, op_loc: Loc) -> bool {
        match self.row_spec {
            None => self.kiln_unplaceable_ops.contains(&op_loc),
            Some(spec) => {
                if self.kiln_spec_unplaceable.contains(&(spec, op_loc)) {
                    self.matched_spec_unplaceable.insert((spec, op_loc));
                    true
                } else {
                    false
                }
            }
        }
    }

    fn has_resolved_kiln_row(&self, op_loc: Loc) -> bool {
        match self.row_spec {
            None => self.kiln_ops.contains_key(&op_loc),
            Some(spec) => self.kiln_spec_ops.contains_key(&(spec, op_loc)),
        }
    }

    fn find_kiln_builtin(&mut self, op_loc: Loc) -> Option<KilnBuiltinRow> {
        let row = match self.row_spec {
            None => self.kiln_builtin_ops.get(&op_loc).and_then(|v| v.first()).cloned(),
            Some(spec) => {
                self.kiln_spec_builtins.get(&(spec, op_loc)).and_then(|v| v.first()).cloned()
            }
        };
        if let Some(ref r) = row
            && let Some(spec_id) = r.spec_id
        {
            self.matched_spec_ids.insert(spec_id);
        }
        row
    }

    fn find_main_kiln_row(
        &self,
        op_loc: Loc,
        callee: DeclId,
        fallback_bounds: Option<RowFallbackBounds>,
    ) -> Option<KilnOpRow> {
        if let Some(rows) = self.kiln_ops.get(&op_loc)
            && let Some(r) = rows.iter().find(|r| r.entity == callee)
        {
            return Some(r.clone());
        }
        // Exception documented in Kiln `spec/ast.md` §18.13.2: the overloaded
        // comma of a C-style cast's parenthesised operand `(void)(m, 4)` has
        // its `CXXOperatorCallExpr` located at `(` while Kiln's row is at `,`.
        // Order with `unit_order` against `(end_loc(lhs), begin_loc(rhs))` so
        // macro-arg operands, macro-expanded `,`, and nested commas match the
        // exact `,` token rather than comparing raw `Loc` integers.
        if let Some(RowFallbackBounds::Comma(lhs_end, rhs_begin)) = fallback_bounds
            && lhs_end.is_valid()
            && rhs_begin.is_valid()
        {
            let sm = self.unit.sm();
            return self
                .kiln_comma_rows
                .iter()
                .find(|r| {
                    r.entity == callee
                        && unit_order(sm, lhs_end, r.range.lo) == Ordering::Less
                        && unit_order(sm, r.range.lo, rhs_begin) == Ordering::Less
                })
                .cloned();
        }
        // WP-191 fix round 2 SF-2: the Phase 2 duplicate check of a
        // non-dependent call copied during substitution uses the same `(`
        // window and uniqueness rule as the `SpecRef` fallback.
        if let Some(RowFallbackBounds::SpecCall(obj_end, after)) = fallback_bounds {
            return unique_call_row_in_window(
                self.unit,
                &self.kiln_call_rows,
                callee,
                obj_end,
                after,
            );
        }
        None
    }

    fn find_kiln_row(
        &mut self,
        op_loc: Loc,
        callee: DeclId,
        fallback_bounds: Option<RowFallbackBounds>,
    ) -> Option<KilnOpRow> {
        let row = match self.row_spec {
            None => self.find_main_kiln_row(op_loc, callee, fallback_bounds),
            Some(spec) => {
                if let Some(rows) = self.kiln_spec_ops.get(&(spec, op_loc))
                    && let Some(r) = rows.iter().find(|r| r.entity == callee)
                {
                    Some(r.clone())
                } else if let Some(RowFallbackBounds::Comma(lhs_end, rhs_begin)) = fallback_bounds
                    && lhs_end.is_valid()
                    && rhs_begin.is_valid()
                    && let Some(rows) = self.kiln_spec_comma_rows.get(&spec)
                {
                    let sm = self.unit.sm();
                    rows.iter()
                        .find(|r| {
                            r.entity == callee
                                && unit_order(sm, lhs_end, r.range.lo) == Ordering::Less
                                && unit_order(sm, r.range.lo, rhs_begin) == Ordering::Less
                        })
                        .cloned()
                } else if let Some(RowFallbackBounds::SpecCall(obj_end, after)) = fallback_bounds
                    && let Some(rows) = self.kiln_spec_call_rows.get(&spec)
                {
                    // Kiln `TransformCallExpr` (`subst/exprs.rs:635`) sets the
                    // rebuilt call's `loc` to `begin_loc(callee)` while its
                    // `SpecRef` sits at `(`.
                    unique_call_row_in_window(self.unit, rows, callee, obj_end, after)
                } else {
                    None
                }
            }
        };
        if let Some(ref r) = row
            && let Some(spec_id) = r.spec_id
        {
            self.matched_spec_ids.insert(spec_id);
        }
        row
    }

    fn expr_span(&mut self, e: ExprId) -> Span {
        let lo = self.ast.begin_loc_memo(e, &mut self.begin_memo);
        let end_tok = self.ast.end_loc(e);
        let hi = self.fast_token_end(end_tok);
        Span::new(lo, hi)
    }

    fn token_span(&self, loc: Loc) -> Span {
        let hi = self.fast_token_end(loc);
        Span::new(loc, hi)
    }

    /// O(1) fast path for [`Unit::token_end`] on ordinary ASCII identifiers,
    /// integer literals, and operator/delimiter punctuators, falling back to
    /// `Unit::token_end` (which constructs a `Lexer` over the file) only for
    /// macros, literals with quotes/dots/exponents, line splices, UCNs,
    /// digraphs, trigraphs, or exotic tokens.
    fn fast_token_end(&self, loc: Loc) -> Loc {
        if !loc.is_valid() {
            return loc;
        }
        if loc.is_macro() {
            return self.unit.token_end(loc).unwrap_or(loc);
        }
        if self.ast.split_greaters.contains(&loc) {
            return Loc::from_raw(loc.to_raw() + 1);
        }
        let sm = self.unit.sm();
        let Some((file, pos)) = sm.offset_of(loc) else {
            return self.unit.token_end(loc).unwrap_or(loc);
        };
        let bytes = sm.text(file).as_bytes();
        let start = pos as usize;
        let Some(&b0) = bytes.get(start) else {
            return loc;
        };
        if let Some(len) = fast_ascii_token_len(&bytes[start..], b0) {
            return Loc::from_raw(loc.to_raw() + len);
        }
        self.unit.token_end(loc).unwrap_or(loc)
    }
}

/// The unique row of `rows` naming `callee` strictly between `obj_end` (the
/// end of the callee object) and `after` (the first argument, or `)`), in
/// unit order; `None` when there is none or more than one (WP-191 O1).
fn unique_call_row_in_window(
    unit: &Unit<'_>,
    rows: &[KilnOpRow],
    callee: DeclId,
    obj_end: Loc,
    after: Loc,
) -> Option<KilnOpRow> {
    if !obj_end.is_valid() || !after.is_valid() {
        return None;
    }
    let sm = unit.sm();
    let mut hits = rows.iter().filter(|r| {
        r.entity == callee
            && unit_order(sm, obj_end, r.range.lo) == Ordering::Less
            && unit_order(sm, r.range.lo, after) == Ordering::Less
    });
    let first = hits.next()?;
    hits.next().is_none().then(|| first.clone())
}

/// Returns the byte length of a clean, splice-free, trigraph-free ASCII token
/// at the start of `rest` (`rest[0] == b0`), or `None` to fall back to Kiln's
/// full lexer.
fn fast_ascii_token_len(rest: &[u8], b0: u8) -> Option<u32> {
    let splice_or_trigraph = |b: u8| b == b'\\' || b == b'?';
    // Plain ASCII identifier or simple decimal integer literal.
    if b0.is_ascii_alphanumeric() || b0 == b'_' {
        let mut i = 1usize;
        while let Some(&c) = rest.get(i) {
            if c.is_ascii_alphanumeric() || c == b'_' {
                i += 1;
            } else {
                // Bail out on anything that can extend an identifier/literal:
                // quotes (prefixes like `u8"..."`, `R"(...)"`), digit
                // separators `'`, float `.`, backslashes, trigraphs, non-ASCII,
                // or exponent `+`/`-` after a number.
                if matches!(c, b'\\' | b'?' | b'\'' | b'"' | b'.')
                    || !c.is_ascii()
                    || (b0.is_ascii_digit() && matches!(c, b'+' | b'-'))
                {
                    return None;
                }
                break;
            }
        }
        return u32::try_from(i).ok();
    }
    // Peek up to 3 following bytes; bail if any could be a line splice or trigraph.
    let b1 = rest.get(1).copied().unwrap_or(0);
    let b2 = rest.get(2).copied().unwrap_or(0);
    let b3 = rest.get(3).copied().unwrap_or(0);
    if splice_or_trigraph(b1) || splice_or_trigraph(b2) || splice_or_trigraph(b3) {
        return None;
    }
    let len: u32 = match b0 {
        // Single-character delimiters/operators that never form longer tokens.
        b')' | b']' | b'}' | b'(' | b'[' | b'{' | b',' | b';' | b'~' => 1,
        b'+' => {
            if matches!(b1, b'+' | b'=') {
                2
            } else {
                1
            }
        }
        b'-' => match (b1, b2) {
            (b'>', b'*') => 3,
            (b'-' | b'=' | b'>', _) => 2,
            _ => 1,
        },
        b'*' | b'^' | b'!' | b'=' => {
            if b1 == b'=' {
                2
            } else {
                1
            }
        }
        b'/' => match b1 {
            b'/' | b'*' => return None,
            b'=' => 2,
            _ => 1,
        },
        b'%' => match b1 {
            b'>' | b':' => return None, // digraphs
            b'=' => 2,
            _ => 1,
        },
        b'&' => {
            if matches!(b1, b'&' | b'=') {
                2
            } else {
                1
            }
        }
        b'|' => {
            if matches!(b1, b'|' | b'=') {
                2
            } else {
                1
            }
        }
        b'<' => match (b1, b2) {
            (b':' | b'%', _) => return None, // digraphs
            (b'<', b'=') | (b'=', b'>') => 3,
            (b'<' | b'=', _) => 2,
            _ => 1,
        },
        b'>' => match (b1, b2) {
            (b'>', b'=') => 3,
            (b'>' | b'=', _) => 2,
            _ => 1,
        },
        _ => return None,
    };
    Some(len)
}

/// Maps a `CXXOperatorCallExpr`'s operator and argument list to an
/// [`OperatorKind`].
fn operator_call_kind(op: OO, args: &[ExprId]) -> OperatorKind {
    match op {
        OO::Subscript => OperatorKind::Subscript,
        OO::Call => OperatorKind::Call,
        OO::Arrow => OperatorKind::Arrow,
        OO::Coawait => OperatorKind::Coawait,
        OO::PlusPlus | OO::MinusMinus => OperatorKind::Unary,
        _ if args.len() == 1 => OperatorKind::Unary,
        _ => OperatorKind::Binary,
    }
}

/// Peels implicit wrappers (`ImplicitCastExpr`, `MaterializeTemporaryExpr`,
/// `CXXBindTemporaryExpr`, `ConstantExpr`, `ExprWithCleanups`) as Kiln's
/// `written_oper_peel` does.
fn peel_wrappers(ast: &Ast, mut e: ExprId) -> ExprId {
    let ex = &ast.exprs;
    for _ in 0..64 {
        match ex.get(e).kind() {
            ExprKind::ImplicitCastExpr
            | ExprKind::MaterializeTemporaryExpr
            | ExprKind::CXXBindTemporaryExpr
            | ExprKind::ConstantExpr
            | ExprKind::ExprWithCleanups => e = ex.operand(e),
            _ => return e,
        }
    }
    e
}

/// Unpeels implicit conversions, temporary bindings, and parentheses around
/// an operator operand to recover the written operand before overload
/// resolution's conversions, as Kiln re-runs ADL "on the unconverted
/// operands" (`spec/ast.md` §18.13.7). It peels, repeatedly:
/// - every `ImplicitCastExpr` (derived-to-base, no-op, lvalue-to-rvalue,
///   qualification, …), a `UserDefinedConversion` to the converted object
///   and a `ConstructorConversion` to the constructor's single argument;
/// - `MaterializeTemporaryExpr`, `CXXBindTemporaryExpr`, `ExprWithCleanups`,
///   `ConstantExpr` and `ParenExpr`;
/// - (WP-191 fix round 2 MF-B) the implicit `CXXConstructExpr` that
///   copy-initializes a by-value parameter (the copy or move constructor
///   of a `B` parameter from a `D : B` operand, a converting constructor
///   `B(D)` reached without a `ConstructorConversion` cast), to its single
///   non-default argument. Never a written construction: a
///   `CXXTemporaryObjectExpr`, a list-initialization, or an explicit cast.
fn unpeel_implicit(ast: &Ast, mut e: ExprId) -> ExprId {
    let ex = &ast.exprs;
    for _ in 0..64 {
        match ex.get(e).kind() {
            ExprKind::ImplicitCastExpr => match ex.cast_kind(e) {
                CastKind::UserDefinedConversion => {
                    if let Some(obj) = udc_object(ast, ex.operand(e)) {
                        e = obj;
                    } else {
                        return e;
                    }
                }
                CastKind::ConstructorConversion => {
                    if let Some(arg) = ctor_conv_source(ast, ex.operand(e)) {
                        e = arg;
                    } else {
                        return e;
                    }
                }
                _ => e = ex.operand(e),
            },
            ExprKind::MaterializeTemporaryExpr
            | ExprKind::CXXBindTemporaryExpr
            | ExprKind::ExprWithCleanups
            | ExprKind::ConstantExpr
            | ExprKind::ParenExpr => e = ex.operand(e),
            ExprKind::CXXConstructExpr => match implicit_copy_source(ast, e) {
                Some(arg) => e = arg,
                None => return e,
            },
            _ => return e,
        }
    }
    e
}

/// The single non-default argument of an implicit (not list-initialization)
/// `CXXConstructExpr` `e`: the copy-initialization of a by-value parameter.
fn implicit_copy_source(ast: &Ast, e: ExprId) -> Option<ExprId> {
    let ex = &ast.exprs;
    if ex.get(e).kind() != ExprKind::CXXConstructExpr || ex.construct_info(e).list {
        return None;
    }
    let mut args = ast
        .lists
        .iter::<ExprId>(ex.construct_args(e))
        .filter(|&a| ex.get(a).kind() != ExprKind::CXXDefaultArgExpr);
    let first = args.next()?;
    args.next().is_none().then_some(first)
}

/// The object expression converted by an implicit `UserDefinedConversion`
/// (`CXXMemberCallExpr` calling `CXXConversion` on `MemberExpr`).
fn udc_object(ast: &Ast, e: ExprId) -> Option<ExprId> {
    let ex = &ast.exprs;
    let call = peel_wrappers(ast, e);
    if ex.get(call).kind() != ExprKind::CXXMemberCallExpr {
        return None;
    }
    let m = peel_wrappers(ast, ex.callee(call));
    if ex.get(m).kind() != ExprKind::MemberExpr {
        return None;
    }
    let d = ex.decl(m);
    (ast.decls.get(d).kind() == DeclKind::CXXConversion).then(|| ex.operand(m))
}

/// The single non-default argument of an implicit `ConstructorConversion`
/// (`CXXConstructExpr`).
fn ctor_conv_source(ast: &Ast, e: ExprId) -> Option<ExprId> {
    let ex = &ast.exprs;
    let c = peel_wrappers(ast, e);
    if !matches!(ex.get(c).kind(), ExprKind::CXXConstructExpr | ExprKind::CXXTemporaryObjectExpr) {
        return None;
    }
    let mut args = ast
        .lists
        .iter::<ExprId>(ex.construct_args(c))
        .filter(|&a| ex.get(a).kind() != ExprKind::CXXDefaultArgExpr);
    let first = args.next()?;
    args.next().is_none().then_some(first)
}

/// The declaration named by the callee expression of a `CXXOperatorCallExpr`.
fn callee_decl(ast: &Ast, callee: ExprId) -> Option<DeclId> {
    let c = peel_wrappers(ast, callee);
    if matches!(ast.exprs.get(c).kind(), ExprKind::DeclRefExpr | ExprKind::MemberExpr) {
        Some(ast.exprs.decl(c))
    } else {
        None
    }
}

/// Surrogate call detection (mirrors Kiln `Sema::written_surrogate`): returns
/// `(conversion_decl, object_expr)`.
fn surrogate_call(ast: &Ast, callee: ExprId) -> Option<(DeclId, ExprId)> {
    let ex = &ast.exprs;
    let mut c = callee;
    for _ in 0..64 {
        if ex.get(c).kind() == ExprKind::ImplicitCastExpr
            && ex.cast_kind(c) != CastKind::UserDefinedConversion
        {
            c = ex.operand(c);
        } else {
            break;
        }
    }
    if ex.get(c).kind() != ExprKind::ImplicitCastExpr {
        return None;
    }
    let call = peel_wrappers(ast, ex.operand(c));
    if ex.get(call).kind() != ExprKind::CXXMemberCallExpr {
        return None;
    }
    let m = peel_wrappers(ast, ex.callee(call));
    if ex.get(m).kind() != ExprKind::MemberExpr {
        return None;
    }
    let d = ex.decl(m);
    (ast.decls.get(d).kind() == DeclKind::CXXConversion).then(|| (d, ex.operand(m)))
}

/// Mirrors Kiln `Sema::written_names_function` for dependent call expressions.
fn names_function(ast: &Ast, c: ExprId) -> bool {
    let ex = &ast.exprs;
    let mut cur = c;
    for _ in 0..64 {
        match ex.get(cur).kind() {
            ExprKind::ParenExpr
            | ExprKind::ImplicitCastExpr
            | ExprKind::MaterializeTemporaryExpr
            | ExprKind::CXXBindTemporaryExpr
            | ExprKind::ConstantExpr
            | ExprKind::ExprWithCleanups => cur = ex.operand(cur),
            _ => break,
        }
    }
    match ex.get(cur).kind() {
        ExprKind::UnresolvedLookupExpr
        | ExprKind::DependentScopeDeclRefExpr
        | ExprKind::CXXDependentScopeMemberExpr => true,
        ExprKind::DeclRefExpr | ExprKind::MemberExpr => {
            let d = ex.decl(cur);
            ex.member_overload(cur).is_some()
                || ast.decls.function(d).is_some()
                || ast.decls.get(d).kind() == DeclKind::FunctionTemplate
        }
        _ => false,
    }
}

/// Mirrors Kiln `Sema::written_rewritten_calls`: extracts the primary
/// (`operator==` or `operator<=>`), optional secondary (`operator@` on `<=>`
/// result vs `0`), and whether the primary is reversed.
fn rewritten_calls(ast: &Ast, expr: ExprId, at: Loc) -> Option<(ExprId, Option<ExprId>, bool)> {
    let ex = &ast.exprs;
    let (_, list) = ex.rewritten_written(expr);
    let written: Vec<ExprId> = ast.lists.iter::<ExprId>(list).collect();
    let mut sem = peel_wrappers(ast, ex.rewritten_semantic(expr));
    if ex.get(sem).kind() == ExprKind::UnaryOperator && ex.unary_op(sem) == UnaryOp::LNot {
        sem = peel_wrappers(ast, ex.operand(sem));
    }
    let mut kids = Vec::new();
    ex.children_into(sem, &ast.lists, &mut kids);
    let inner = kids.into_iter().map(|k| peel_wrappers(ast, k)).find(|&k| {
        let node = ex.get(k);
        node.kind() == ExprKind::CXXOperatorCallExpr
            && node.loc() == at
            && ex.operator_call_op(k) == OO::Spaceship
    });
    let (first, second) = match inner {
        Some(i) if ex.get(sem).kind() == ExprKind::CXXOperatorCallExpr => (i, Some(sem)),
        Some(i) => (i, None),
        None if ex.get(sem).kind() == ExprKind::CXXOperatorCallExpr => (sem, None),
        None => return None,
    };
    let arg0 = ast.lists.iter::<ExprId>(ex.call_args(first)).next();
    let reversed = match (arg0, written.as_slice()) {
        (Some(arg), [lhs, rhs]) => {
            let (arg_loc, lhs_loc, rhs_loc) =
                (ast.begin_loc(arg), ast.begin_loc(*lhs), ast.begin_loc(*rhs));
            arg_loc == rhs_loc && arg_loc != lhs_loc
        }
        _ => false,
    };
    Some((first, second, reversed))
}

/// True when operand expression `e` has class or enumeration type, or a
/// dependent/unknown type that could be a class or enumeration type
/// (`[over.match.oper]/1`, fail-closed).
fn is_overloadable_expr(ast: &Ast, e: ExprId) -> bool {
    let t = ast.exprs.get(e).ty();
    let canon = ast.types.canonical(t);
    // Strip top-level references (expressions are never reference-typed, but
    // guard anyway).
    let base = match ast.types.view(canon.ty()) {
        TypeView::LValueRef(r) | TypeView::RValueRef(r) => ast.types.canonical(r),
        _ => canon,
    };
    if ast.types.as_record(base).is_some() || ast.types.as_enum(base).is_some() {
        return true;
    }
    let kind = ast.types.canonical_kind(base);
    if matches!(
        kind,
        TypeKind::Pointer
            | TypeKind::Function
            | TypeKind::MemberPointer
            | TypeKind::ConstantArray
            | TypeKind::IncompleteArray
            | TypeKind::VariableArray
            | TypeKind::DependentSizedArray
    ) {
        return false;
    }
    let flags = ast.types.qflags(base);
    flags.intersects(TypeFlags::DEPENDENT | TypeFlags::UNDEDUCED)
        || matches!(
            kind,
            TypeKind::DependentBitInt
                | TypeKind::DependentVector
                | TypeKind::DependentAddrSpace
                | TypeKind::TemplateTypeParm
                | TypeKind::CanonTemplateTypeParm
                | TypeKind::SubstTemplateTypeParmPack
                | TypeKind::TemplateSpecialization
                | TypeKind::InjectedClassName
                | TypeKind::DependentName
                | TypeKind::DependentTemplateSpecialization
                | TypeKind::PackExpansion
                | TypeKind::PackIndexing
                | TypeKind::DependentDecltype
                | TypeKind::TypeOf
                | TypeKind::UnaryTransform
                | TypeKind::Auto
                | TypeKind::DeducedTemplateSpecialization
                | TypeKind::Splice
                | TypeKind::UnresolvedUsing
        )
}

/// True for the non-`co_await` Phase 1 built-in operator forms that Kiln
/// `spec/ast.md` §18.13.1 intentionally gives no `REF_BUILTIN` row because C++
/// runs no operator overload resolution for them (`enum = enum`, `ptr[enum]`,
/// `&C::m`).
fn is_kiln_no_builtin_row_form(ast: &Ast, e: ExprId, operands: &[ExprId]) -> bool {
    let ex = &ast.exprs;
    match ex.get(e).kind() {
        ExprKind::BinaryOperator => ex.binary_op(e) == BinaryOp::Assign,
        ExprKind::ArraySubscriptExpr => !operands.iter().any(|&o| {
            let t = ast.types.canonical(ex.get(o).ty());
            let base = match ast.types.view(t.ty()) {
                TypeView::LValueRef(r) | TypeView::RValueRef(r) => ast.types.canonical(r),
                _ => t,
            };
            ast.types.as_record(base).is_some()
        }),
        ExprKind::UnaryOperator => {
            ex.unary_op(e) == UnaryOp::AddrOf
                && ast.types.canonical_kind(ex.get(e).ty()) == TypeKind::MemberPointer
        }
        _ => false,
    }
}

/// Verifies (for tests) that every resolved non-allocation Kiln
/// `Role::Operator` entry (both main-table and `SpecRef`, WP-191 SF4) in
/// `unit` agrees with the walked [`operator_exprs`] (`docs/wp/WP-176.md`
/// decision 5), in O(N) time by indexing rows by token start location.
///
/// Returns mismatches as human-readable diagnostic strings (empty on full
/// agreement).
#[cfg(test)]
pub(crate) fn check_walk_agrees_with_kiln(unit: &Unit<'_>) -> Vec<String> {
    let walked = operator_exprs(unit);
    let mut mismatches = Vec::new();
    check_main_walk_agrees(unit, &walked, &mut mismatches);
    check_spec_walk_agrees(unit, &walked, &mut mismatches);
    mismatches
}

#[cfg(test)]
fn check_main_walk_agrees(unit: &Unit<'_>, walked: &[OperatorExpr], mismatches: &mut Vec<String>) {
    let refs = all_written_refs(unit);
    let ast = unit.ast();
    let mut kiln_by_lo: HashMap<Loc, Vec<&DetailedRef>> = HashMap::new();
    let mut kiln_ops: Vec<&DetailedRef> = Vec::new();
    for r in &refs {
        if r.role == RefRole::Operator {
            kiln_ops.push(r);
            kiln_by_lo.entry(r.name.lo).or_default().push(r);
        }
    }

    let mut walked_by_lo: HashMap<Loc, Vec<&OperatorExpr>> = HashMap::new();
    for op in walked.iter().filter(|op| op.spec.is_none()) {
        match op.callee {
            OperatorCallee::Function {
                decl,
                how,
                using_directive,
                found_in,
                using_shadow,
                rewritten,
                reversed,
            } => {
                walked_by_lo.entry(op.op_range.lo).or_default().push(op);
                let hit = kiln_by_lo.get(&op.op_range.lo).is_some_and(|rows| {
                    rows.iter().any(|r| {
                        r.name == op.op_range
                            && r.referent == decl
                            && r.how == how
                            && r.using_directive == using_directive
                            && r.found_in == found_in
                            && r.using_shadow == using_shadow
                            && r.rewritten == rewritten
                            && r.reversed == reversed
                    })
                });
                if !hit {
                    mismatches.push(format!(
                        "walked operator {:?} at {:?} naming {:?} has no matching Kiln row",
                        op.kind, op.op_range, decl
                    ));
                }
            }
            OperatorCallee::Builtin => {
                if let Some(rows) = kiln_by_lo.get(&op.op_range.lo)
                    && let Some(r) = rows.first()
                {
                    mismatches.push(format!(
                        "walked built-in {:?} at {:?} conflicts with Kiln row naming {:?}",
                        op.kind, op.op_range, r.referent
                    ));
                }
            }
            OperatorCallee::Dependent => {}
            OperatorCallee::Unknown(cause) => {
                mismatches.push(format!(
                    "walked operator {:?} at {:?} failed closed with Unknown({cause:?})",
                    op.kind, op.op_range
                ));
            }
        }
    }

    for r in kiln_ops {
        if is_alloc_operator(ast, r.referent) {
            continue;
        }
        let hit = walked_by_lo.get(&r.name.lo).is_some_and(|ops| {
            ops.iter().any(|op| {
                matches!(
                    op.callee,
                    OperatorCallee::Function { decl, rewritten, reversed, .. }
                        if decl == r.referent
                            && op.op_range == r.name
                            && rewritten == r.rewritten
                            && reversed == r.reversed
                )
            })
        });
        if !hit {
            mismatches.push(format!(
                "Kiln Role::Operator row at {:?} naming {:?} was not yielded by operator_exprs",
                r.name, r.referent
            ));
        }
    }
}

#[cfg(test)]
fn check_spec_walk_agrees(unit: &Unit<'_>, walked: &[OperatorExpr], mismatches: &mut Vec<String>) {
    let ast = unit.ast();
    let spec_index = index_spec_kiln_ops(ast);
    let mut walked_spec_by_key: HashMap<(DeclId, Loc), Vec<&OperatorExpr>> = HashMap::new();

    for op in walked {
        let Some(spec) = op.spec else { continue };
        walked_spec_by_key.entry((spec, op.op_range.lo)).or_default().push(op);
        match op.callee {
            OperatorCallee::Function {
                decl,
                how,
                using_directive,
                found_in,
                using_shadow,
                rewritten,
                reversed,
            } => {
                let hit = spec_index.ops.get(&(spec, op.op_range.lo)).is_some_and(|rows| {
                    rows.iter().any(|r| {
                        r.range == op.op_range
                            && r.entity == decl
                            && r.how == how
                            && r.using_directive == using_directive
                            && r.found_in == found_in
                            && r.using_shadow == using_shadow
                            && r.rewritten == rewritten
                            && r.reversed == reversed
                    })
                });
                if !hit {
                    mismatches.push(format!(
                        "walked spec operator {:?} at {:?} (spec={spec:?}) naming {decl:?} has no matching Kiln SpecRef row",
                        op.kind, op.op_range
                    ));
                }
            }
            OperatorCallee::Builtin => {
                let has_builtin = spec_index
                    .builtins
                    .get(&(spec, op.op_range.lo))
                    .is_some_and(|rows| rows.iter().any(|r| r.range == op.op_range));
                if !has_builtin {
                    mismatches.push(format!(
                        "walked spec built-in {:?} at {:?} (spec={spec:?}) has no matching Kiln SPEC_BUILTIN row",
                        op.kind, op.op_range
                    ));
                }
            }
            OperatorCallee::Dependent => {}
            OperatorCallee::Unknown(cause) => {
                mismatches.push(format!(
                    "walked spec operator {:?} at {:?} (spec={spec:?}) failed closed with Unknown({cause:?})",
                    op.kind, op.op_range
                ));
            }
        }
    }

    for ((spec, lo), rows) in &spec_index.ops {
        for r in rows {
            if is_alloc_operator(ast, r.entity) {
                continue;
            }
            let hit = walked_spec_by_key.get(&(*spec, *lo)).is_some_and(|ops| {
                ops.iter().any(|op| {
                    matches!(
                        op.callee,
                        OperatorCallee::Function { decl, rewritten, reversed, .. }
                            if decl == r.entity
                                && op.op_range == r.range
                                && rewritten == r.rewritten
                                && reversed == r.reversed
                    )
                })
            });
            if !hit {
                mismatches.push(format!(
                    "Kiln SpecRef Role::Operator row at {:?} (spec={spec:?}) naming {:?} was not yielded by operator_exprs",
                    r.range, r.entity
                ));
            }
        }
    }
    for ((spec, lo), rows) in &spec_index.builtins {
        for r in rows {
            if r.adl.is_none() {
                continue;
            }
            let hit = walked_spec_by_key.get(&(*spec, *lo)).is_some_and(|ops| {
                ops.iter().any(|op| op.callee == OperatorCallee::Builtin && op.op_range == r.range)
            });
            if !hit {
                mismatches.push(format!(
                    "Kiln SpecRef SPEC_BUILTIN row at {:?} (spec={spec:?}) was not yielded by operator_exprs",
                    r.range
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

    use super::*;
    use crate::{ParseOptions, parse_observer_with};

    fn with_unit<R: Send>(name: &str, src: &str, f: impl FnOnce(&Unit<'_>) -> R + Send) -> R {
        let root = std::env::var_os("SLIP_TEST_ROOT").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp"),
            PathBuf::from,
        );
        let dir = root.join("written_ops_unit").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(&dir).unwrap();
        std::fs::write(dir.join("main.cpp"), src).unwrap();
        let argv: Vec<String> =
            ["clang++", "-std=c++20", "main.cpp"].iter().map(|s| (*s).to_owned()).collect();
        let obs = Observer {
            id: Digest([19; 32]),
            command: Command {
                directory: dir.to_str().unwrap().as_bytes().to_vec(),
                argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
                env: Vec::new(),
            },
            language: Language::Cxx,
            main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let opts = ParseOptions { written: true, ..ParseOptions::default() };
        let (shard, r) = parse_observer_with(&obs, Phase::Map, 1, opts, f).unwrap();
        assert_eq!(shard.outcome.status, Status::Ok, "{name}: {:?}", shard.outcome);
        let _ = std::fs::remove_dir_all(&dir);
        r.expect("parse ran")
    }

    #[test]
    fn no_kiln_row_fails_closed_all_forms() {
        // Exercises the release-mode fail-closed path (MF1) on all four
        // overloaded operator forms: CXXOperatorCallExpr (`+`),
        // CXXRewrittenBinaryOperator (`!=`), surrogate CallExpr (`sur(1)`),
        // and overloaded CoawaitExpr (`co_await aw`).
        let src = r"
namespace std {
template <class R, class...> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle {
    static coroutine_handle from_address(void*) noexcept { return {}; }
    void* address() const noexcept { return nullptr; }
    operator coroutine_handle<void>() const noexcept { return {}; }
};
struct suspend_never {
    bool await_ready() const noexcept { return true; }
    void await_suspend(coroutine_handle<>) const noexcept {}
    void await_resume() const noexcept {}
};
}
namespace m {
struct S {
    int v;
    S operator+(S r) const { return {v + r.v}; }
    bool operator==(S r) const { return v == r.v; }
};
int fn_target(int x) { return x; }
struct Surrogate {
    using Fn = int(*)(int);
    operator Fn() const { return &fn_target; }
};
struct Awaiter {
    bool await_ready() const noexcept { return true; }
    void await_suspend(std::coroutine_handle<>) const noexcept {}
    int await_resume() const noexcept { return 1; }
};
struct Awaitable {};
Awaiter operator co_await(Awaitable) { return {}; }
struct Task {
    struct promise_type {
        Task get_return_object() { return {}; }
        std::suspend_never initial_suspend() { return {}; }
        std::suspend_never final_suspend() noexcept { return {}; }
        void return_void() {}
        void unhandled_exception() {}
    };
};
}
m::Task run(m::S a, m::S b, m::Surrogate sur, m::Awaitable aw) {
    m::S c = a + b;
    bool neq = a != b;
    int r = sur(c.v + (neq ? 1 : 0));
    (void)r;
    (void) co_await aw;
}
";
        with_unit("no_kiln_row_fails_closed_all_forms", src, |u| {
            // Normal run: Kiln rows present, full linear agreement.
            assert!(check_walk_agrees_with_kiln(u).is_empty());

            // Simulated release run where no Kiln Role::Operator rows matched:
            // EVERY overloaded form must fail closed with
            // `OperatorCallee::Unknown("operator/no-kiln-row")`, NEVER
            // synthesising `OperatorCallee::Function`.
            let mut walker = OpWalker::new(u);
            walker.kiln_ops.clear();
            walker.kiln_comma_rows.clear();
            walker.check_kiln_rows = false;
            walker.walk_tu();
            let ops = walker.out;
            assert_eq!(ops.len(), 4, "expected 4 overloaded ops, got {ops:#?}");
            let kinds: Vec<OperatorKind> = ops.iter().map(|o| o.kind).collect();
            assert_eq!(
                kinds,
                vec![
                    OperatorKind::Binary,
                    OperatorKind::RewrittenComparison,
                    OperatorKind::Call,
                    OperatorKind::Coawait,
                ]
            );
            for op in &ops {
                assert_eq!(
                    op.callee,
                    OperatorCallee::Unknown(CAUSE_NO_KILN_ROW),
                    "expected fail-closed Unknown({CAUSE_NO_KILN_ROW:?}) for {:?}, got {:?}",
                    op.kind,
                    op.callee
                );
            }
        });
    }

    #[test]
    fn unexpected_operator_paths_emit_unknown_nb() {
        // N-b: unexpected operator-call / rewritten-comparison paths must
        // fail closed by emitting `OperatorCallee::Unknown(...)` (plus a
        // `debug_assert!` when invariant checking is enabled) instead of
        // returning silently without an entry.
        let src = r"
namespace m {
struct S {
    int v;
    S operator+(S r) const { return {v + r.v}; }
    bool operator==(S r) const { return v == r.v; }
};
}
bool run(m::S a, m::S b) {
    m::S c = a + b;
    return c != b;
}
";
        with_unit("unexpected_operator_paths_emit_unknown_nb", src, |u| {
            let ast = u.ast();
            let normal = operator_exprs(u);
            assert_eq!(normal.len(), 2, "expected `+` and `!=`, got {normal:#?}");
            let op_call = normal[0].expr.expect("walked op_call");
            let rewritten = normal[1].expr.expect("walked rewritten");
            assert_eq!(ast.exprs.get(op_call).kind(), ExprKind::CXXOperatorCallExpr);
            assert_eq!(ast.exprs.get(rewritten).kind(), ExprKind::CXXRewrittenBinaryOperator);

            let op_callee = callee_decl(ast, ast.exprs.callee(op_call)).expect("callee");
            let (_, list) = ast.exprs.rewritten_written(rewritten);
            let written: Vec<ExprId> =
                ast.lists.iter::<ExprId>(list).map(|a| unpeel_implicit(ast, a)).collect();

            // 1. Type-dependent CXXOperatorCallExpr (every build: emits Unknown).
            let mut w1 = OpWalker::new(u);
            w1.check_kiln_rows = false;
            w1.handle_operator_call_resolved(op_call, true, Some(op_callee));
            assert_eq!(w1.out.len(), 1, "type-dependent CXXOperatorCallExpr must not be dropped");
            assert_eq!(w1.out[0].kind, OperatorKind::Binary);
            assert_eq!(w1.out[0].callee, OperatorCallee::Unknown(CAUSE_DEPENDENT_OPERATOR_CALL));
            // WP-191 fix round 2 MF-A: no Kiln row backs a set on these paths.
            assert_eq!(w1.out[0].assoc, AssocSetResult::Unknown(AssocUnknown::DependentOrError));

            // 2. CXXOperatorCallExpr with callee_decl == None (release mode: emits Unknown).
            let mut w2 = OpWalker::new(u);
            w2.check_kiln_rows = false;
            w2.handle_operator_call_resolved(op_call, false, None);
            assert_eq!(w2.out.len(), 1, "CXXOperatorCallExpr with no callee must not be dropped");
            assert_eq!(w2.out[0].kind, OperatorKind::Binary);
            assert_eq!(w2.out[0].callee, OperatorCallee::Unknown(CAUSE_UNRESOLVED_CALLEE));
            assert_eq!(w2.out[0].assoc, AssocSetResult::Unknown(AssocUnknown::NoKilnSet));

            // 3. CXXRewrittenBinaryOperator with missing callee decl (release mode: emits Unknown).
            let mut w3 = OpWalker::new(u);
            w3.check_kiln_rows = false;
            let expr_range = normal[1].expr_range;
            w3.emit_rewritten_call_opt(
                rewritten,
                None,
                expr_range,
                &written,
                RewriteExpect::Rewritten { reversed: false },
            );
            assert_eq!(
                w3.out.len(),
                1,
                "CXXRewrittenBinaryOperator with no callee must not be dropped"
            );
            assert_eq!(w3.out[0].kind, OperatorKind::RewrittenComparison);
            assert_eq!(w3.out[0].callee, OperatorCallee::Unknown(CAUSE_UNRESOLVED_CALLEE));
            assert_eq!(w3.out[0].assoc, AssocSetResult::Unknown(AssocUnknown::NoKilnSet));

            // Debug builds must also trip the `debug_assert!` when `check_kiln_rows` is true.
            #[cfg(debug_assertions)]
            {
                // WP-191 fix round 5 SF-e1: a type-dependent one fails
                // closed in every build, never panics.
                let mut w = OpWalker::new(u);
                w.handle_operator_call_resolved(op_call, true, Some(op_callee));
                assert_eq!(w.out[0].callee, OperatorCallee::Unknown(CAUSE_DEPENDENT_OPERATOR_CALL));

                let p2 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut w = OpWalker::new(u);
                    w.handle_operator_call_resolved(op_call, false, None);
                }));
                assert!(p2.is_err(), "expected debug_assert on unresolved CXXOperatorCallExpr");

                let p3 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut w = OpWalker::new(u);
                    w.emit_rewritten_call_opt(
                        rewritten,
                        None,
                        expr_range,
                        &written,
                        RewriteExpect::Rewritten { reversed: false },
                    );
                }));
                assert!(p3.is_err(), "expected debug_assert on unresolved rewritten comparison");
            }
        });
    }

    #[test]
    fn check_walk_agrees_linear_smoke() {
        let src = r"
namespace n {
struct S {
    int v;
    S operator+(S r) const { return {v + r.v}; }
    bool operator==(int x) const { return v == x; }
};
enum E { E1 = 1 };
}
int f(n::S a, n::S b, n::E e) {
    n::S c = a + b;
    bool eq = 1 == c;
    int bi = e + n::E1;
    return c.v + eq + bi;
}
";
        with_unit("check_walk_agrees_linear_smoke", src, |u| {
            assert!(check_walk_agrees_with_kiln(u).is_empty());
        });
    }

    #[test]
    fn wp191_forced_km1_disagreement_fails_closed() {
        // WP-191 item 3: forcing a disagreement between Kiln's KM1 ADL row and
        // Slip's canonical operand-type walk MUST fail closed with
        // `AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement)` in
        // release, never silently trusting either side.
        let src = r"
namespace n {
struct S { int v; };
S operator+(S a, S b) { return {a.v + b.v}; }
enum E { E1 = 1, E2 = 2 };
}
int f(n::S a, n::S b, n::E e) {
    n::S c = a + b;
    int bi = e + n::E2;
    return c.v + bi;
}
";
        with_unit("wp191_forced_km1_disagreement_fails_closed", src, |u| {
            // Normal run: both overloaded ADL `+` and built-in enum `+` agree
            // between Kiln's KM1 rows and Slip's walk.
            let normal = operator_exprs(u);
            assert_eq!(normal.len(), 2);
            assert!(normal[0].assoc.as_known().is_some());
            assert!(normal[1].assoc.as_known().is_some());

            // Force a disagreement by dropping `namespaces` from Kiln's KM1
            // ADL sets on both the resolved ADL row and the `REF_BUILTIN` row.
            let mut walker = OpWalker::new(u);
            for rows in walker.kiln_ops.values_mut() {
                for r in rows {
                    if let Some(adl) = r.adl.as_mut() {
                        adl.namespaces.clear();
                    }
                }
            }
            for rows in walker.kiln_builtin_ops.values_mut() {
                for r in rows {
                    if let Some(adl) = r.adl.as_mut() {
                        adl.namespaces.clear();
                    }
                }
            }
            walker.walk_tu();
            assert_eq!(walker.out.len(), 2);
            for op in &walker.out {
                assert_eq!(
                    op.assoc,
                    AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
                    "forced KM1/walk disagreement must yield Unknown, got: {op:#?}"
                );
            }
        });
    }

    #[test]
    fn wp191_unplaceable_and_flag_disagreement_fail_closed() {
        // WP-191 items 2 & 3: an unplaceable Kiln `Role::Operator` entry and a
        // rewritten/reversed flag disagreement must fail closed in release
        // without crashing.
        let src = r"
namespace n {
struct S {
    int v;
    bool operator==(int x) const { return v == x; }
};
enum E { E1 = 1 };
}
int f(n::S s, n::E e) {
    bool rw = 1 == s;
    int bi = e + n::E1;
    return rw + bi;
}
";
        with_unit("wp191_unplaceable_and_flag_disagreement_fail_closed", src, |u| {
            // 1. Force rewritten/reversed flag disagreement on `1 == s`.
            let mut w1 = OpWalker::new(u);
            w1.check_kiln_rows = false;
            for rows in w1.kiln_ops.values_mut() {
                for r in rows {
                    r.reversed = !r.reversed;
                }
            }
            w1.walk_tu();
            let rw = w1
                .out
                .iter()
                .find(|o| o.kind == OperatorKind::RewrittenComparison)
                .expect("rewritten comparison");
            assert_eq!(rw.callee, OperatorCallee::Unknown(CAUSE_KILN_WALK_DISAGREEMENT));
            assert_eq!(rw.assoc, AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement));

            // 2. Force unplaceable Kiln rows on both `==` and `+`.
            let mut w2 = OpWalker::new(u);
            w2.check_kiln_rows = false;
            let locs: Vec<Loc> =
                w2.kiln_ops.keys().chain(w2.kiln_builtin_ops.keys()).copied().collect();
            w2.kiln_unplaceable_ops.extend(locs);
            w2.walk_tu();
            assert_eq!(w2.out.len(), 2);
            for op in &w2.out {
                assert_eq!(op.callee, OperatorCallee::Unknown(CAUSE_UNPLACEABLE_KILN_ROW));
                assert_eq!(op.assoc, AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement));
            }
        });
    }

    #[test]
    fn wp191_unknown_flag_bits_are_unplaceable_m2() {
        // WP-191 SF1 (kills M2): an unmapped bit in `WrittenRef::flags`
        // (`!KNOWN_REF_FLAGS`) or `SpecRef::flags` (`!KNOWN_SPEC_FLAGS`) must
        // mark the row unplaceable during indexing and yield
        // `OperatorCallee::Unknown(CAUSE_UNPLACEABLE_KILN_ROW)` with
        // `AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement)`.
        let src = r"
namespace n {
struct S { int v; };
S operator+(S a, S b) { return {a.v + b.v}; }
}
n::S main_add(n::S a, n::S b) { return a + b; }
template <class T> T tmpl_add(T a, T b) { return a + b; }
n::S inst_add = tmpl_add(n::S{1}, n::S{2});
";
        with_unit("wp191_unknown_flag_bits_are_unplaceable_m2", src, |u| {
            let ast = u.ast();
            let table = &ast.written_refs;

            // 1. Main-table row with unknown flag bit `0x80` (`!KNOWN_REF_FLAGS`).
            let (main_id, main_ref) = table
                .iter()
                .find(|(_, e)| e.role == RefRole::Operator && e.entity.is_some())
                .expect("main operator row");
            let mut bad_main = *main_ref;
            bad_main.flags |= !KNOWN_REF_FLAGS;
            let mut main_idx = MainKilnOpIndex::default();
            index_main_op_entry(ast, table, main_id, &bad_main, &mut main_idx);
            assert!(
                main_idx.unplaceable.contains(&bad_main.range.lo),
                "unknown flag bit in WrittenRef must mark main row unplaceable"
            );
            assert!(
                main_idx.ops.is_empty() && main_idx.builtins.is_empty(),
                "unplaceable main row must not enter ops or builtins"
            );

            // Feed the unplaceable main index into OpWalker and verify fail-closed.
            let mut w_main = OpWalker::new(u);
            w_main.kiln_ops = main_idx.ops;
            w_main.kiln_builtin_ops = main_idx.builtins;
            w_main.kiln_unplaceable_ops = main_idx.unplaceable;
            w_main.kiln_comma_rows = main_idx.comma_rows;
            w_main.walk_tu();
            let main_op = w_main
                .out
                .iter()
                .find(|o| o.spec.is_none() && o.op_range.lo == bad_main.range.lo)
                .expect("main_add `+` entry");
            assert_eq!(main_op.callee, OperatorCallee::Unknown(CAUSE_UNPLACEABLE_KILN_ROW));
            assert_eq!(main_op.assoc, AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement));

            // 2. SpecRef row with unknown flag bit `0x40` (`!KNOWN_SPEC_FLAGS`).
            let (spec_id, spec_ref) = table
                .specs()
                .find(|(_, r)| table.get(r.entry).role == RefRole::Operator && r.entity.is_some())
                .expect("spec operator row");
            let spec_entry = table.get(spec_ref.entry);
            let mut bad_spec = *spec_ref;
            bad_spec.flags |= 0x40;
            assert_ne!(bad_spec.flags & !KNOWN_SPEC_FLAGS, 0);
            let mut spec_idx = SpecKilnOpIndex::default();
            index_spec_op_entry(ast, table, spec_id, &bad_spec, &mut spec_idx);
            assert!(
                spec_idx.unplaceable.contains(&(bad_spec.spec, spec_entry.range.lo)),
                "unknown flag bit in SpecRef must mark spec row unplaceable"
            );
            assert!(
                spec_idx.ops.is_empty() && spec_idx.builtins.is_empty(),
                "unplaceable spec row must not enter spec ops or builtins"
            );

            let mut w_spec = OpWalker::new(u);
            w_spec.kiln_spec_ops = spec_idx.ops;
            w_spec.kiln_spec_builtins = spec_idx.builtins;
            w_spec.kiln_spec_unplaceable = spec_idx.unplaceable;
            w_spec.kiln_spec_comma_rows = spec_idx.comma_rows;
            w_spec.kiln_spec_call_rows = spec_idx.call_rows;
            w_spec.kiln_spec_decls = spec_idx.spec_decls;
            w_spec.walk_tu();
            let spec_op = w_spec
                .out
                .iter()
                .find(|o| o.spec == Some(bad_spec.spec) && o.op_range.lo == spec_entry.range.lo)
                .expect("tmpl_add `+` entry");
            assert_eq!(spec_op.callee, OperatorCallee::Unknown(CAUSE_UNPLACEABLE_KILN_ROW));
            assert_eq!(spec_op.assoc, AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement));
        });
    }
    #[test]
    fn wp191_fr2_sf4_two_call_rows_in_window_fail_closed_o1() {
        // WP-191 fix round 2 SF-4 (kills O1): a rebuilt call whose `loc` is
        // `begin_loc(callee)` is matched to its `(` row only when exactly one
        // row naming the callee sits in the window. A second same-entity row
        // in the window (injected) must leave the call unmatched, so the
        // Phase 2 entry and the Phase 2 duplicate check both fail closed
        // rather than take the first row.
        let src = r"
namespace std { template <class T = void> struct less { template <class U> bool operator()(U a, U b) const { return a < b; } }; }
namespace m { struct F { int operator()(int x) const { return x; } }; }
template <class G> int ap(G g, int x) { return g(x); }
int r = ap(m::F{}, 1);
template <class T> struct SV { bool r(const void* v, const void* f) const { std::less<> LessThan; return LessThan(v, f); } };
bool b = SV<int>{}.r(nullptr, nullptr);
";
        with_unit("wp191_fr2_sf4_two_call_rows_in_window_fail_closed_o1", src, |u| {
            let normal = operator_exprs(u);
            let calls = |out: &[OperatorExpr], spec: bool| -> Vec<OperatorExpr> {
                out.iter()
                    .filter(|o| o.kind == OperatorKind::Call && o.spec.is_some() == spec)
                    .cloned()
                    .collect()
            };
            // Normal: `g(x)` in `ap<m::F>` is Kiln-backed; `LessThan(v, f)`
            // has its Phase 1 entry only (the rebuilt copy is a duplicate).
            let p2 = calls(&normal, true);
            assert_eq!(p2.len(), 1, "{normal:#?}");
            assert!(matches!(p2[0].callee, OperatorCallee::Function { .. }), "{p2:#?}");
            let p1 = calls(&normal, false);
            assert_eq!(p1.len(), 2, "`g(x)` (Dependent) and `LessThan(v, f)`: {normal:#?}");
            assert!(matches!(p1[1].callee, OperatorCallee::Function { .. }), "{p1:#?}");
            assert!(normal.iter().all(|o| !matches!(o.callee, OperatorCallee::Unknown(_))));

            let mut w = OpWalker::new(u);
            w.check_kiln_rows = false;
            for rows in w.kiln_spec_call_rows.values_mut() {
                let dup: Vec<KilnOpRow> = rows.clone();
                rows.extend(dup);
            }
            let dup: Vec<KilnOpRow> = w.kiln_call_rows.clone();
            w.kiln_call_rows.extend(dup);
            w.walk_tu();
            let (walked, reported): (Vec<_>, Vec<_>) =
                calls(&w.out, true).into_iter().partition(|o| o.expr.is_some());
            // `g(x)` fails closed; the rebuilt `LessThan(v, f)` is no longer
            // a recognised duplicate and fails closed too; and `g(x)`'s row,
            // now unmatched, is reported.
            assert_eq!(walked.len(), 2, "{:#?}", w.out);
            for o in &walked {
                assert_eq!(o.callee, OperatorCallee::Unknown(CAUSE_NO_KILN_ROW), "{o:#?}");
            }
            assert_eq!(reported.len(), 1, "{reported:#?}");
            assert_eq!(reported[0].callee, OperatorCallee::Unknown(CAUSE_UNWALKED_SPEC_ROW));
        });
    }

    #[test]
    fn wp191_fr2_sf4_class_operand_subscript_without_row_fails_closed_o2() {
        // WP-191 fix round 2 SF-4 (kills O2): `c[0]` on a class operand that
        // converts to a pointer is a built-in `[]` after overload resolution,
        // so Kiln gives it a `REF_BUILTIN` row; it is not a §18.13.1 no-row
        // form. With that row removed, the entry must be
        // `Unknown(no-kiln-row)`, never `Builtin` (`p[0]` and `0[p]` on a
        // pointer run no overload resolution and give no entry).
        let src = r"
namespace n { struct CP { operator const int*() const { return nullptr; } }; }
int g(n::CP c, const int* p) { return c[0] + p[0] + 0[p]; }
";
        with_unit("wp191_fr2_sf4_class_operand_subscript_without_row_fails_closed_o2", src, |u| {
            let subs = |out: &[OperatorExpr]| -> Vec<OperatorExpr> {
                out.iter().filter(|o| o.kind == OperatorKind::Subscript).cloned().collect()
            };
            let normal = subs(&operator_exprs(u));
            assert_eq!(normal.len(), 1, "{normal:#?}");
            assert_eq!(normal[0].callee, OperatorCallee::Builtin, "{normal:#?}");
            let c_sub = normal[0].op_range.lo;

            let mut w = OpWalker::new(u);
            w.check_kiln_rows = false;
            assert!(w.kiln_builtin_ops.remove(&c_sub).is_some(), "c[0] has a REF_BUILTIN row");
            w.walk_tu();
            let got = subs(&w.out);
            assert_eq!(got.len(), 1, "{got:#?}");
            assert_eq!(got[0].op_range.lo, c_sub);
            assert_eq!(got[0].callee, OperatorCallee::Unknown(CAUSE_NO_KILN_ROW), "{got:#?}");
            assert_eq!(got[0].assoc, AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement));
        });
    }
    #[test]
    fn wp191_fr2_mfb_coawait_set_on_await_transform_result() {
        // WP-191 fix round 2 MF-B (kills the `handle_coawait` mutant that
        // computes the set on the written operand): `co_await t` in
        // `cot<d::Aw>` goes through `await_transform(d::Aw) -> x::X`, so
        // `operator co_await` lookup runs ADL on `x::X` ([expr.await]/3.2):
        // `{x}`, `{X}`, never `d`. Kiln K2 gives the `SPEC_BUILTIN` row no
        // set at this pin (`Unknown(NoKilnSet)`); with the set Kiln owes
        // injected, the walk's set on the transformed awaitable agrees and the
        // answer is `Known`. A walk on the written `d::Aw` would disagree.
        let src = r"
namespace std {
template <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle {
  static coroutine_handle from_address(void*) noexcept { return {}; }
  void* address() const noexcept { return nullptr; }
};
}
struct sa { bool await_ready() noexcept { return true; } template <class H> void await_suspend(H) noexcept {} void await_resume() noexcept {} };
namespace x { struct X { bool await_ready() { return true; } template <class H> void await_suspend(H) {} int await_resume() { return 1; } }; }
namespace d { struct Aw {}; }
struct task { struct promise_type { task get_return_object() { return {}; } sa initial_suspend() noexcept { return {}; } sa final_suspend() noexcept { return {}; } void return_void() {} void unhandled_exception() {}
  x::X await_transform(d::Aw) { return {}; } }; };
template <class T> task cot(T t) { auto r = co_await t; (void)r; }
task x2 = cot(d::Aw{});
";
        with_unit("wp191_fr2_mfb_coawait_set_on_await_transform_result", src, |u| {
            let ast = u.ast();
            let syms = ast.symbols();
            let named = |kind: DeclKind, name: &str| -> DeclId {
                (1..=u32::try_from(ast.decls.len()).unwrap())
                    .map(DeclId::new)
                    .find(|&id| {
                        let n = ast.decls.get(id);
                        n.kind() == kind
                            && n.name().as_ident().is_some_and(|s| syms.as_str(s) == name)
                    })
                    .expect("declaration")
            };
            let x_ns = ast.primary_context(named(DeclKind::Namespace, "x"));
            let x_rec = ast.first(named(DeclKind::CXXRecord, "X"));
            let coaw = |out: &[OperatorExpr]| -> Vec<OperatorExpr> {
                out.iter()
                    .filter(|o| o.kind == OperatorKind::Coawait && o.spec.is_some())
                    .cloned()
                    .collect()
            };
            let normal = coaw(&operator_exprs(u));
            assert_eq!(normal.len(), 1, "{normal:#?}");
            assert_eq!(normal[0].callee, OperatorCallee::Builtin);
            assert_eq!(normal[0].assoc, AssocSetResult::Unknown(AssocUnknown::NoKilnSet));

            let mut w = OpWalker::new(u);
            w.check_kiln_rows = false;
            let mut injected = 0;
            for rows in w.kiln_spec_builtins.values_mut() {
                for r in rows.iter_mut().filter(|r| r.adl.is_none()) {
                    r.adl = Some(AssocSet {
                        namespaces: vec![x_ns],
                        classes: vec![x_rec],
                        enums: vec![],
                    });
                    injected += 1;
                }
            }
            assert!(injected >= 1, "the co_await SPEC_BUILTIN row");
            w.walk_tu();
            let got = coaw(&w.out);
            assert_eq!(got.len(), 1, "{got:#?}");
            assert_eq!(got[0].callee, OperatorCallee::Builtin);
            let set = got[0].assoc.as_known().expect("Known: the walk agrees on `x::X`");
            assert_eq!(
                (set.namespaces.as_slice(), set.classes.as_slice()),
                (&[x_ns][..], &[x_rec][..])
            );
        });
    }

    #[test]
    fn wp191_fr3_sfb_mfc_excuse_is_per_spec_c3() {
        // WP-191 fix round 3 SF-b (kills C3): the MF-C excuse for a
        // `SPEC_BUILTIN` row with `adl == None` is keyed on (spec, loc).
        // Two specializations of one template have such a row at the same
        // `[`; Phase 2 walks only the first, which finds it non-overloadable.
        // The second's row must still be reported.
        let src = r"
template <class T> int ix(T p) { return p[0]; }
int ia[2];
const int ca[2] = {0, 0};
int r1 = ix(ia) + ix(ca);
";
        with_unit("wp191_fr3_sfb_mfc_excuse_is_per_spec_c3", src, |u| {
            assert!(check_walk_agrees_with_kiln(u).is_empty());
            let full = operator_exprs(u);
            assert!(
                full.iter().all(|o| o.spec.is_none()),
                "normal walk: no Phase 2 entry: {full:#?}"
            );

            let mut w = OpWalker::new(u);
            w.work.push(WorkItem::Decl(w.ast.tu));
            w.drain_work();
            let insts = std::mem::take(&mut w.pending_insts);
            assert_eq!(insts.len(), 2, "ix<int*> and ix<const int*>: {insts:?}");
            let (walked, skipped) = (insts[0], insts[1]);
            w.current_spec = Some(walked);
            w.row_spec = Some(w.row_spec_for(walked));
            w.work.push(WorkItem::Decl(walked));
            w.drain_work();
            w.current_spec = None;
            w.row_spec = None;
            assert!(
                w.spec_nonoverloadable.iter().any(|&(s, _)| s == walked),
                "the walked spec's `[` is excused"
            );
            w.emit_unmatched_spec_rows();
            let spec_ops: Vec<&OperatorExpr> = w.out.iter().filter(|o| o.spec.is_some()).collect();
            assert_eq!(spec_ops.len(), 1, "only the unwalked spec's row: {spec_ops:#?}");
            assert_eq!(spec_ops[0].spec, Some(skipped));
            assert_eq!(spec_ops[0].callee, OperatorCallee::Unknown(CAUSE_UNWALKED_SPEC_ROW));
        });
    }

    #[test]
    fn wp191_unqueued_spec_fails_closed_sf4() {
        // WP-191 SF4: if an instantiation with a Kiln `SpecRef` operator row is
        // never walked in Phase 2, `emit_unmatched_spec_rows` MUST fail closed
        // with `OperatorCallee::Unknown(CAUSE_UNWALKED_SPEC_ROW)` instead of
        // silently dropping the instantiation.
        let src = r"
namespace lib {
struct A { int v; };
bool operator==(A, A) { return true; }
}
template <class T> bool cmp(T a, T b) { return a == b; }
bool res = cmp(lib::A{1}, lib::A{2});
";
        with_unit("wp191_unqueued_spec_fails_closed_sf4", src, |u| {
            // Normal walk matches cleanly.
            assert!(check_walk_agrees_with_kiln(u).is_empty());

            // Simulate an instantiation kind that Phase 1 never queued by
            // running Phase 1, clearing `pending_insts`, and then running the
            // Phase 2 end-of-walk `SpecRef` cross-check.
            let mut w = OpWalker::new(u);
            w.work.push(WorkItem::Decl(w.ast.tu));
            w.drain_work();
            assert!(!w.pending_insts.is_empty(), "cmp<lib::A> must be queued normally");
            w.pending_insts.clear();
            w.emit_unmatched_spec_rows();

            let spec_ops: Vec<&OperatorExpr> = w.out.iter().filter(|o| o.spec.is_some()).collect();
            assert_eq!(
                spec_ops.len(),
                1,
                "unqueued SpecRef row must be emitted fail-closed, got: {spec_ops:#?}"
            );
            assert_eq!(spec_ops[0].expr, None);
            assert_eq!(spec_ops[0].callee, OperatorCallee::Unknown(CAUSE_UNWALKED_SPEC_ROW));
            assert_eq!(
                spec_ops[0].assoc,
                AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement)
            );
        });
    }
}
