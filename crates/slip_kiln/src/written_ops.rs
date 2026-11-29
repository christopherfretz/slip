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
use crate::kiln::ast::decl::{DeclFlags, DeclKind, Defaulted, FriendTarget};
use crate::kiln::ast::expr::{BinaryOp, CastKind, ExprKind, GenericControl, UnaryOp};
use crate::kiln::ast::ids::{AttrId, DeclId, ExprId, QualType, RawId, StmtId};
use crate::kiln::ast::names::OverloadedOperator as OO;
use crate::kiln::ast::stmt::StmtKind;
use crate::kiln::ast::templates::{Requirement, SpecKind};
use crate::kiln::ast::types::{ArgView, TypeFlags, TypeKind};
use crate::kiln::ast::written_refs::{
    REF_BUILTIN, REF_DEPENDENT, REF_GROUP, REF_MEMBER, REF_REVERSED, REF_REWRITTEN, REF_UNRESOLVED,
    RefRole, SPEC_BUILTIN,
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
    /// The AST expression node.
    pub expr: ExprId,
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
    range: Span,
    adl: Option<AssocSet>,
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
/// When Kiln supplies no ADL set (member operators, member-only `[]`, built-in
/// `=` / `co_await`), Slip's walk result is returned.
fn cross_check_assoc(kiln_adl: Option<&AssocSet>, walk_assoc: AssocSetResult) -> AssocSetResult {
    match kiln_adl {
        Some(kiln_set) => match walk_assoc {
            AssocSetResult::Known(ref walk_set) if kiln_set.same_elements(walk_set) => {
                AssocSetResult::Known(kiln_set.clone())
            }
            _ => AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
        },
        None => walk_assoc,
    }
}

enum WorkItem {
    Decl(DeclId),
    Stmt(StmtId),
    Expr(ExprId),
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
    /// Specialization currently being walked (phase 2), or `None` in phase 1
    /// (written non-instantiated declarations and template patterns).
    current_spec: Option<DeclId>,
    /// Template instantiations deferred from phase 1 to phase 2 so all pattern
    /// `ExprId`s enter `seen_exprs` first (shared non-dependent nodes under
    /// Kiln §21.2 are then skipped in phase 2, while rebuilt nodes are walked).
    pending_insts: Vec<DeclId>,
    /// Memo for O(N) `begin_loc` on deep left-recursive operator chains.
    begin_memo: FxHashMap<ExprId, Loc>,
    /// Per-`TypeId` associated-set memo reused across every operator expression
    /// in this walk.
    assoc_cache: AssocCache,
    /// When `true` (always in production), `debug_assert!` checks that every
    /// walked overloaded operator matches a Kiln `Role::Operator` row. Set to
    /// `false` only in unit tests exercising the release fail-closed paths.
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

struct MainKilnOpIndex {
    ops: HashMap<Loc, Vec<KilnOpRow>>,
    builtins: HashMap<Loc, Vec<KilnBuiltinRow>>,
    unplaceable: HashSet<Loc>,
    comma_rows: Vec<KilnOpRow>,
}

struct SpecKilnOpIndex {
    ops: HashMap<(DeclId, Loc), Vec<KilnOpRow>>,
    builtins: HashMap<(DeclId, Loc), Vec<KilnBuiltinRow>>,
    unplaceable: HashSet<(DeclId, Loc)>,
    comma_rows: HashMap<DeclId, Vec<KilnOpRow>>,
}

fn index_main_kiln_ops(ast: &Ast) -> MainKilnOpIndex {
    let table = &ast.written_refs;
    let mut ops: HashMap<Loc, Vec<KilnOpRow>> = HashMap::new();
    let mut builtins: HashMap<Loc, Vec<KilnBuiltinRow>> = HashMap::new();
    let mut unplaceable: HashSet<Loc> = HashSet::new();
    let mut comma_rows = Vec::new();
    for (id, e) in table.iter() {
        if e.role != RefRole::Operator {
            continue;
        }
        if e.flags & !KNOWN_REF_FLAGS != 0 {
            unplaceable.insert(e.range.lo);
            continue;
        }
        if e.flags & REF_BUILTIN != 0 {
            if is_builtin_operator_entry(e) {
                let row = KilnBuiltinRow {
                    range: e.range,
                    adl: table.adl_set(id).map(AssocSet::from_kiln),
                };
                builtins.entry(e.range.lo).or_default().push(row);
            } else {
                unplaceable.insert(e.range.lo);
            }
            continue;
        }
        let Some(entity) = e.entity else {
            if e.flags & (REF_DEPENDENT | REF_UNRESOLVED) == 0 {
                unplaceable.insert(e.range.lo);
            }
            continue;
        };
        let row = KilnOpRow {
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
        if ast.decls.get(entity).name().as_operator() == Some(OO::Comma) {
            comma_rows.push(row.clone());
        }
        ops.entry(e.range.lo).or_default().push(row);
    }
    MainKilnOpIndex { ops, builtins, unplaceable, comma_rows }
}

fn index_spec_kiln_ops(ast: &Ast) -> SpecKilnOpIndex {
    let table = &ast.written_refs;
    let mut ops: HashMap<(DeclId, Loc), Vec<KilnOpRow>> = HashMap::new();
    let mut builtins: HashMap<(DeclId, Loc), Vec<KilnBuiltinRow>> = HashMap::new();
    let mut unplaceable: HashSet<(DeclId, Loc)> = HashSet::new();
    let mut comma_rows: HashMap<DeclId, Vec<KilnOpRow>> = HashMap::new();
    for (_, r) in table.specs() {
        let entry = table.get(r.entry);
        if entry.role != RefRole::Operator {
            continue;
        }
        let key = (r.spec, entry.range.lo);
        if r.flags & !KNOWN_SPEC_FLAGS != 0 {
            unplaceable.insert(key);
            continue;
        }
        let adl = r.adl.map(|a| AssocSet::from_kiln(table.adl_set_of(a)));
        if r.flags & SPEC_BUILTIN != 0 {
            if r.entity.is_none() && r.how == Lookup::Builtin {
                builtins.entry(key).or_default().push(KilnBuiltinRow { range: entry.range, adl });
            } else {
                unplaceable.insert(key);
            }
            continue;
        }
        let Some(entity) = r.entity else {
            if r.flags & REF_UNRESOLVED == 0 {
                unplaceable.insert(key);
            }
            continue;
        };
        let target = r.found.unwrap_or(entity);
        let row = KilnOpRow {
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
        if ast.decls.get(entity).name().as_operator() == Some(OO::Comma) {
            comma_rows.entry(r.spec).or_default().push(row.clone());
        }
        ops.entry(key).or_default().push(row);
    }
    SpecKilnOpIndex { ops, builtins, unplaceable, comma_rows }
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
            kiln_spec_ops: spec.ops,
            kiln_spec_builtins: spec.builtins,
            kiln_spec_unplaceable: spec.unplaceable,
            kiln_spec_comma_rows: spec.comma_rows,
            current_spec: None,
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
            self.work.push(WorkItem::Decl(inst));
            self.drain_work();
        }
        self.current_spec = None;
    }

    fn drain_work(&mut self) {
        while let Some(item) = self.work.pop() {
            match item {
                WorkItem::Decl(d) => self.visit_decl(d),
                WorkItem::Stmt(s) => self.visit_stmt(s),
                WorkItem::Expr(e) => self.visit_expr(e),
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
            if is_inst {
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
                                || ast.member_spec_info(d).is_some()) =>
                    {
                        // Phase 2: an instantiated member (e.g. a member
                        // function of a class template specialization) has its
                        // own `SpecRef.spec` id; defer so it walks under its
                        // own `current_spec`.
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
        let mark = self.work.len();
        // Expressions written in the declaration's own type (array bounds,
        // `decltype`, `noexcept`, template arguments, etc.).
        self.type_exprs.clear();
        ast.decl_written_exprs(d, &mut self.type_exprs);
        for &e in &self.type_exprs {
            self.work.push(WorkItem::Expr(e));
        }

        let kind = ast.decls.get(d).kind();
        self.push_decl_kind_children(d, kind);

        // Attributes with expression arguments (`[[assume(e)]]`, loop hints).
        for a in ast.lists.iter::<AttrId>(ast.attrs.of_decl(d)) {
            let n = ast.attrs.get(a);
            if n.flags & 1 == 0
                && matches!(n.kind, AttrKind::ASSUME | AttrKind::LOOP_HINT)
                && let Some(e) = ExprId::from_raw(n.a)
            {
                self.work.push(WorkItem::Expr(e));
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
        if let Some(info) = ast.template_info(d) {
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
        }
        // Queue all non-explicit instantiations of this template for
        // Phase 2 (WP-191 item 3 / WP-176 SF1).
        for &spec in ast.templates.specs_of(ast.first(d)) {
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
            ExprKind::CXXDependentScopeMemberExpr => {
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
        // template head, and body.
        if let Some(op) = l.call_op {
            if let Some(info) = ast.template_info(op) {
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
            && n.has(crate::kiln::ast::expr::ExprFlags::ARG_IS_TYPE)
            && let Some(t) = QualType::from_raw(n.a())
        {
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
        self.kids.clear();
        ex.children_into(e, &ast.lists, &mut self.kids);
        for &c in &self.kids {
            self.work.push(WorkItem::Expr(c));
        }
        self.work[mark..].reverse();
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
        if self.check_kiln_rows {
            debug_assert!(
                !is_type_dependent,
                "walked type-dependent CXXOperatorCallExpr {:?} at {:?}",
                op,
                n.loc()
            );
        }
        if is_type_dependent {
            let assoc = associated_set_of_exprs_cached(ast, &operands, &mut self.assoc_cache);
            self.out.push(OperatorExpr {
                expr: e,
                spec: self.current_spec,
                kind,
                expr_range,
                op_range: self.token_span(n.loc()),
                callee: OperatorCallee::Unknown(CAUSE_DEPENDENT_OPERATOR_CALL),
                assoc,
            });
            return;
        }
        if self.check_kiln_rows {
            debug_assert!(
                ast_callee.is_some(),
                "walked CXXOperatorCallExpr {:?} at {:?} has no resolved callee declaration",
                op,
                n.loc()
            );
        }
        let Some(ast_callee) = ast_callee else {
            let assoc = associated_set_of_exprs_cached(ast, &operands, &mut self.assoc_cache);
            self.out.push(OperatorExpr {
                expr: e,
                spec: self.current_spec,
                kind,
                expr_range,
                op_range: self.token_span(n.loc()),
                callee: OperatorCallee::Unknown(CAUSE_UNRESOLVED_CALLEE),
                assoc,
            });
            return;
        };
        let comma_bounds = if op == OO::Comma
            && let [lhs, rhs] = raw_args.as_slice()
        {
            Some((ast.end_loc(*lhs), ast.begin_loc_memo(*rhs, &mut self.begin_memo)))
        } else {
            None
        };
        self.emit_overloaded_call(
            e,
            kind,
            n.loc(),
            ast_callee,
            comma_bounds,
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
                let assoc = associated_set_of_exprs_cached(ast, &written, &mut self.assoc_cache);
                self.out.push(OperatorExpr {
                    expr: e,
                    spec: self.current_spec,
                    kind: OperatorKind::RewrittenComparison,
                    expr_range,
                    op_range: self.token_span(n.loc()),
                    callee: OperatorCallee::Unknown(CAUSE_NO_KILN_ROW),
                    assoc,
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
        if self.check_kiln_rows {
            debug_assert!(
                decl.is_some(),
                "walked CXXRewrittenBinaryOperator at {op_loc:?} has no resolved callee declaration"
            );
        }
        let Some(decl) = decl else {
            let assoc = associated_set_of_exprs_cached(self.ast, operands, &mut self.assoc_cache);
            self.out.push(OperatorExpr {
                expr,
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
        comma_bounds: Option<(Loc, Loc)>,
        expr_range: Span,
        operands: &[ExprId],
        expected_rewritten: RewriteExpect,
    ) {
        if !expr_range.lo.is_valid() || !expr_range.hi.is_valid() {
            self.out.push(OperatorExpr {
                expr,
                spec: self.current_spec,
                kind,
                expr_range,
                op_range: self.token_span(op_loc),
                callee: OperatorCallee::Unknown(CAUSE_NO_EXTENT),
                assoc: AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            });
            return;
        }
        if self.is_unplaceable(op_loc) {
            self.out.push(OperatorExpr {
                expr,
                spec: self.current_spec,
                kind,
                expr_range,
                op_range: self.token_span(op_loc),
                callee: OperatorCallee::Unknown(CAUSE_UNPLACEABLE_KILN_ROW),
                assoc: AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            });
            return;
        }
        let row = self.find_kiln_row(op_loc, ast_callee, comma_bounds);
        // Under Kiln §21.2 (KS9), a non-dependent expression copied during
        // substitution (e.g. `unshare_temporaries`) has a fresh `ExprId` but
        // no `SpecRef` row because it was already recorded once in the main
        // table and emitted in Phase 1; do not emit a spurious duplicate.
        if row.is_none()
            && self.current_spec.is_some()
            && self.find_main_kiln_row(op_loc, ast_callee, comma_bounds).is_some()
        {
            return;
        }
        if self.check_kiln_rows {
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
                    let assoc = cross_check_assoc(r.adl.as_ref(), walk_assoc);
                    (r.range, r.to_callee(), assoc)
                }
            }
            None => {
                (self.token_span(op_loc), OperatorCallee::Unknown(CAUSE_NO_KILN_ROW), walk_assoc)
            }
        };
        self.out.push(OperatorExpr {
            expr,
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
            for a in ast.lists.iter::<ExprId>(ex.call_args(e)) {
                if ex.get(a).kind() != ExprKind::CXXDefaultArgExpr {
                    operands.push(unpeel_implicit(ast, a));
                }
            }
            let expr_range = self.expr_span(e);
            self.emit_overloaded_call(
                e,
                OperatorKind::Call,
                n.loc(),
                conv,
                None,
                expr_range,
                &operands,
                RewriteExpect::None,
            );
            return;
        }
        // Dependent call whose callee is not a function name and could have
        // class type (e.g. `t(x)` where `T t`).
        if n.is_type_dependent()
            && !names_function(ast, callee_expr)
            && is_overloadable_expr(ast, unpeel_implicit(ast, callee_expr))
        {
            let mut operands = vec![unpeel_implicit(ast, callee_expr)];
            for a in ast.lists.iter::<ExprId>(ex.call_args(e)) {
                operands.push(unpeel_implicit(ast, a));
            }
            let expr_range = self.expr_span(e);
            let op_range = self.token_span(n.loc());
            let assoc = associated_set_of_exprs_cached(ast, &operands, &mut self.assoc_cache);
            self.out.push(OperatorExpr {
                expr: e,
                spec: self.current_spec,
                kind: OperatorKind::Call,
                expr_range,
                op_range,
                callee: OperatorCallee::Dependent,
                assoc,
            });
        }
    }

    fn handle_dependent_member(&mut self, e: ExprId) {
        let ast = self.ast;
        let ex = &ast.exprs;
        let n = *ex.get(e);
        // `n.aux() & 1 != 0` marks `->` (vs `.`).
        if n.aux() & 1 == 0 {
            return;
        }
        let Some(base) = ExprId::from_raw(n.a()) else { return };
        let base = unpeel_implicit(ast, base);
        if is_overloadable_expr(ast, base) {
            let expr_range = self.expr_span(e);
            let op_range = self.token_span(n.loc());
            let assoc = associated_set_of_exprs_cached(ast, &[base], &mut self.assoc_cache);
            self.out.push(OperatorExpr {
                expr: e,
                spec: self.current_spec,
                kind: OperatorKind::Arrow,
                expr_range,
                op_range,
                callee: OperatorCallee::Dependent,
                assoc,
            });
        }
    }

    fn handle_fold(&mut self, e: ExprId) {
        let ast = self.ast;
        let n = *ast.exprs.get(e);
        let ops: Vec<ExprId> = [ExprId::from_raw(n.a()), ExprId::from_raw(n.b())]
            .into_iter()
            .flatten()
            .map(|o| unpeel_implicit(ast, o))
            .collect();
        if ops.iter().any(|&o| is_overloadable_expr(ast, o)) {
            let expr_range = self.expr_span(e);
            let op_range = self.token_span(n.loc());
            let assoc = associated_set_of_exprs_cached(ast, &ops, &mut self.assoc_cache);
            self.out.push(OperatorExpr {
                expr: e,
                spec: self.current_spec,
                kind: OperatorKind::Fold,
                expr_range,
                op_range,
                callee: OperatorCallee::Dependent,
                assoc,
            });
        }
    }

    fn handle_coawait(&mut self, e: ExprId) {
        let ast = self.ast;
        let ex = &ast.exprs;
        let n = *ex.get(e);
        let expr_range = self.expr_span(e);
        let operand = unpeel_implicit(ast, ex.coawait_operand(e, &ast.lists));
        if let Some(parts) = ex.coawait_parts(e, &ast.lists) {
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
        if is_overloadable_expr(ast, operand) {
            let walk_assoc = associated_set_of_exprs_cached(ast, &[operand], &mut self.assoc_cache);
            let (op_range, callee, assoc) = if self.is_unplaceable(n.loc()) {
                (
                    self.token_span(n.loc()),
                    OperatorCallee::Unknown(CAUSE_UNPLACEABLE_KILN_ROW),
                    AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
                )
            } else if self.has_resolved_kiln_row(n.loc()) {
                if self.check_kiln_rows {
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
                (bi.range, OperatorCallee::Builtin, cross_check_assoc(bi.adl.as_ref(), walk_assoc))
            } else {
                (self.token_span(n.loc()), OperatorCallee::Builtin, walk_assoc)
            };
            self.out.push(OperatorExpr {
                expr: e,
                spec: self.current_spec,
                kind: OperatorKind::Coawait,
                expr_range,
                op_range,
                callee,
                assoc,
            });
        }
    }

    fn handle_dependent_coawait(&mut self, e: ExprId) {
        let ast = self.ast;
        let n = *ast.exprs.get(e);
        let operand = unpeel_implicit(ast, ast.exprs.coawait_operand(e, &ast.lists));
        let expr_range = self.expr_span(e);
        let op_range = self.token_span(n.loc());
        let assoc = associated_set_of_exprs_cached(ast, &[operand], &mut self.assoc_cache);
        self.out.push(OperatorExpr {
            expr: e,
            spec: self.current_spec,
            kind: OperatorKind::Coawait,
            expr_range,
            op_range,
            callee: OperatorCallee::Dependent,
            assoc,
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
            return;
        }
        let expr_range = self.expr_span(e);
        if !expr_range.lo.is_valid() || !expr_range.hi.is_valid() {
            self.out.push(OperatorExpr {
                expr: e,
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
            self.out.push(OperatorExpr {
                expr: e,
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
        let (op_range, callee, assoc) = if self.is_unplaceable(op_loc) {
            (
                self.token_span(op_loc),
                OperatorCallee::Unknown(CAUSE_UNPLACEABLE_KILN_ROW),
                AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
            )
        } else if self.has_resolved_kiln_row(op_loc) {
            if self.check_kiln_rows {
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
            (bi.range, OperatorCallee::Builtin, cross_check_assoc(bi.adl.as_ref(), walk_assoc))
        } else {
            if self.current_spec.is_some() && self.kiln_builtin_ops.contains_key(&op_loc) {
                // Non-dependent built-in copied during substitution; already
                // emitted in Phase 1.
                return;
            }
            (self.token_span(op_loc), OperatorCallee::Builtin, walk_assoc)
        };
        self.out.push(OperatorExpr {
            expr: e,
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

    fn is_unplaceable(&self, op_loc: Loc) -> bool {
        match self.current_spec {
            None => self.kiln_unplaceable_ops.contains(&op_loc),
            Some(spec) => self.kiln_spec_unplaceable.contains(&(spec, op_loc)),
        }
    }

    fn has_resolved_kiln_row(&self, op_loc: Loc) -> bool {
        match self.current_spec {
            None => self.kiln_ops.contains_key(&op_loc),
            Some(spec) => self.kiln_spec_ops.contains_key(&(spec, op_loc)),
        }
    }

    fn find_kiln_builtin(&self, op_loc: Loc) -> Option<KilnBuiltinRow> {
        match self.current_spec {
            None => self.kiln_builtin_ops.get(&op_loc).and_then(|v| v.first()).cloned(),
            Some(spec) => {
                self.kiln_spec_builtins.get(&(spec, op_loc)).and_then(|v| v.first()).cloned()
            }
        }
    }

    fn find_main_kiln_row(
        &self,
        op_loc: Loc,
        callee: DeclId,
        comma_bounds: Option<(Loc, Loc)>,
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
        if let Some((lhs_end, rhs_begin)) = comma_bounds {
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
        None
    }

    fn find_kiln_row(
        &self,
        op_loc: Loc,
        callee: DeclId,
        comma_bounds: Option<(Loc, Loc)>,
    ) -> Option<KilnOpRow> {
        match self.current_spec {
            None => self.find_main_kiln_row(op_loc, callee, comma_bounds),
            Some(spec) => {
                if let Some(rows) = self.kiln_spec_ops.get(&(spec, op_loc))
                    && let Some(r) = rows.iter().find(|r| r.entity == callee)
                {
                    return Some(r.clone());
                }
                if let Some((lhs_end, rhs_begin)) = comma_bounds
                    && let Some(rows) = self.kiln_spec_comma_rows.get(&spec)
                {
                    let sm = self.unit.sm();
                    return rows
                        .iter()
                        .find(|r| {
                            r.entity == callee
                                && unit_order(sm, lhs_end, r.range.lo) == Ordering::Less
                                && unit_order(sm, r.range.lo, rhs_begin) == Ordering::Less
                        })
                        .cloned();
                }
                None
            }
        }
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
/// resolution's conversions (including `UserDefinedConversion` and
/// `ConstructorConversion`, never explicit casts).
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
            _ => return e,
        }
    }
    e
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
        crate::kiln::ast::types::TypeView::LValueRef(r)
        | crate::kiln::ast::types::TypeView::RValueRef(r) => ast.types.canonical(r),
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

/// Verifies (for tests) that every resolved non-allocation Kiln
/// `Role::Operator` entry in `unit` agrees with the walked [`operator_exprs`]
/// (`docs/wp/WP-176.md` decision 5), in O(N) time by indexing rows by token
/// start location.
///
/// Returns mismatches as human-readable diagnostic strings (empty on full
/// agreement).
#[cfg(test)]
pub(crate) fn check_walk_agrees_with_kiln(unit: &Unit<'_>) -> Vec<String> {
    let walked = operator_exprs(unit);
    let refs = all_written_refs(unit);
    let ast = unit.ast();
    let mut mismatches = Vec::new();

    // Index Kiln `Role::Operator` rows by token start location for O(1) lookup.
    let mut kiln_by_lo: HashMap<Loc, Vec<&DetailedRef>> = HashMap::new();
    let mut kiln_ops: Vec<&DetailedRef> = Vec::new();
    for r in &refs {
        if r.role == RefRole::Operator {
            kiln_ops.push(r);
            kiln_by_lo.entry(r.name.lo).or_default().push(r);
        }
    }

    // Index walked `Function` entries by `op_range.lo` for O(1) reverse lookup.
    let mut walked_by_lo: HashMap<Loc, Vec<&OperatorExpr>> = HashMap::new();

    // 1. Every non-instantiated walked entry must agree with Kiln's main-table
    //    rows at its start location.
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

    // 2. Every non-allocation Kiln `Role::Operator` row must be matched by a
    //    walked `Function` entry at the same start location.
    for r in kiln_ops {
        let is_alloc = matches!(
            ast.decls.get(r.referent).name().as_operator(),
            Some(OO::New | OO::ArrayNew | OO::Delete | OO::ArrayDelete)
        );
        if is_alloc {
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

    mismatches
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
            let op_call = normal[0].expr;
            let rewritten = normal[1].expr;
            assert_eq!(ast.exprs.get(op_call).kind(), ExprKind::CXXOperatorCallExpr);
            assert_eq!(ast.exprs.get(rewritten).kind(), ExprKind::CXXRewrittenBinaryOperator);

            let op_callee = callee_decl(ast, ast.exprs.callee(op_call)).expect("callee");
            let (_, list) = ast.exprs.rewritten_written(rewritten);
            let written: Vec<ExprId> =
                ast.lists.iter::<ExprId>(list).map(|a| unpeel_implicit(ast, a)).collect();

            // 1. Type-dependent CXXOperatorCallExpr (release mode: emits Unknown).
            let mut w1 = OpWalker::new(u);
            w1.check_kiln_rows = false;
            w1.handle_operator_call_resolved(op_call, true, Some(op_callee));
            assert_eq!(w1.out.len(), 1, "type-dependent CXXOperatorCallExpr must not be dropped");
            assert_eq!(w1.out[0].kind, OperatorKind::Binary);
            assert_eq!(w1.out[0].callee, OperatorCallee::Unknown(CAUSE_DEPENDENT_OPERATOR_CALL));
            assert!(w1.out[0].assoc.as_known().is_some_and(|s| !s.namespaces.is_empty()));

            // 2. CXXOperatorCallExpr with callee_decl == None (release mode: emits Unknown).
            let mut w2 = OpWalker::new(u);
            w2.check_kiln_rows = false;
            w2.handle_operator_call_resolved(op_call, false, None);
            assert_eq!(w2.out.len(), 1, "CXXOperatorCallExpr with no callee must not be dropped");
            assert_eq!(w2.out[0].kind, OperatorKind::Binary);
            assert_eq!(w2.out[0].callee, OperatorCallee::Unknown(CAUSE_UNRESOLVED_CALLEE));
            assert!(w2.out[0].assoc.as_known().is_some_and(|s| !s.namespaces.is_empty()));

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
            assert!(w3.out[0].assoc.as_known().is_some_and(|s| !s.namespaces.is_empty()));

            // Debug builds must also trip the `debug_assert!` when `check_kiln_rows` is true.
            #[cfg(debug_assertions)]
            {
                let p1 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut w = OpWalker::new(u);
                    w.handle_operator_call_resolved(op_call, true, Some(op_callee));
                }));
                assert!(p1.is_err(), "expected debug_assert on type-dependent CXXOperatorCallExpr");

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
}
