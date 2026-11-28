//! The reach record, reach audit, and reach net (`spec/digest.md`, WP-122):
//! every dependent-lookup / dependent-name expression node Kiln built in
//! `Ast::exprs` is either reached by the walk or accounted for by an explicit
//! class; anything in no class fails closed.

use std::collections::{BTreeMap, HashMap, HashSet};

use slip_kiln::kiln::ast::decl::DeclFlags;
use slip_kiln::kiln::ast::expr::{ExprDeps, ExprKind};
use slip_kiln::kiln::ast::oper_lookup::OperSetId;
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId};
use slip_kiln::kiln::source::{FileId, Loc};
use slip_model::Digest;

use crate::demand::Property;
use crate::units::Written;
use crate::walk::Walk;
use crate::{Cause, Input, Options, Output};

/// The cause applied by the reach net (`Options::reach_net`, WP-122 item 5)
/// when a templated unit's extent holds an unreached audited expression node
/// in no accounted class.
pub const SPELLING_UNREACHED: Cause = Cause::Unaccounted("spelling/unreached");

/// One bit per node in `Ast::exprs` (1-based `ExprId` index): whether the
/// digest walk wrote (first writing or back-reference) or read the node's
/// own spelling.
///
/// Allocated only when asked for ([`audit`], or [`Options::reach_net`] on):
/// the ordinary walk holds `None` and pays zero memory and no bitset writes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReachBits {
    words: Vec<u64>,
    len: usize,
}

impl ReachBits {
    /// Allocates a zeroed bitset covering `1..=expr_count`.
    pub(crate) fn new(expr_count: usize) -> Self {
        let words = (expr_count + 1).div_ceil(64);
        Self { words: vec![0; words], len: expr_count }
    }

    /// Marks expression `e` as reached.
    #[inline]
    pub(crate) fn mark(&mut self, e: ExprId) {
        let idx = e.index() as usize;
        let word = idx / 64;
        if let Some(slot) = self.words.get_mut(word) {
            *slot |= 1u64 << (idx % 64);
        }
    }

    /// Whether expression `e` was reached.
    #[inline]
    pub fn contains(&self, e: ExprId) -> bool {
        let idx = e.index() as usize;
        self.words.get(idx / 64).is_some_and(|&w| (w & (1u64 << (idx % 64))) != 0)
    }

    /// Number of expressions in the arena (`Ast::exprs.len()`).
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the arena had no expressions.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Number of expressions marked reached.
    pub fn reached_count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// Heap bytes occupied by the bitset backing storage.
    pub fn byte_len(&self) -> usize {
        self.words.len() * size_of::<u64>()
    }
}

/// Why an `ExprKind` is excluded from the reach audit's audited set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NotAuditedReason {
    /// Literal value with no lookup or name to resolve at instantiation.
    Literal,
    /// Already-resolved name or builtin expression (any qualifier/args exprs
    /// are audited as their own nodes).
    ResolvedName,
    /// Substitution wrapper or pack node carrying no unresolved lookup of its own.
    SubstOrPack,
    /// Call, subscript, conditional, paren, or rewrite wrapper whose callee/operands
    /// are audited as their own nodes.
    CallOrWrapper,
    /// Explicit or implicit cast (target type operands are audited as their own nodes).
    Cast,
    /// Non-dependent initialization or object construction wrapper.
    InitOrObject,
    /// Temporary, cleanup, opaque-value, or constant-evaluation wrapper.
    TemporaryOrConstant,
    /// Memory, throw, noexcept, or RTTI wrapper (dependent operands are own nodes).
    MemoryOrRtti,
    /// Trait, sizeof/alignof, offsetof, requires, or concept-id wrapper.
    TraitOrConstraint,
    /// Lambda or resolved coroutine wrapper.
    LambdaOrCoroutine,
    /// GNU/C extension or pseudo-object wrapper.
    ExtensionOrPseudo,
    /// Reflection, splice, or error-recovery node: unsupported/error when reached
    /// (`Cause::Unsupported` / `Cause::Error`); any dependent lookup operand
    /// inside one (e.g. a `DependentScopeDeclRefExpr` under `CXXReflectExpr`) is
    /// audited as its own node, and `RecoveryExpr` is not part of a valid program.
    UnsupportedOrError,
}

/// How the reach audit categorizes each `ExprKind` (WP-122 item 2).
///
/// Exhaustive over Kiln's `ExprKind` with no wildcard: adding a variant in
/// Kiln fails to compile until it is explicitly categorized here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AuditPolicy {
    /// Always audited: carries a dependent lookup found set or dependent name
    /// that instantiation will resolve or redo.
    Always,
    /// Audited when the node carries a `TemplateTables::oper_lookups` found set.
    WhenOperLookups,
    /// Audited when the node carries a `ColdExprData::member_overload` record
    /// (Kiln's representation of an overloaded/unresolved member access).
    WhenMemberOverload,
    /// Audited when the node is a dependent pseudo-destructor (`pseudo_dtor_name`,
    /// `pseudo_dtor_first`, `expr_nns`, or `INSTANTIATION`-dependent).
    WhenDependentPseudoDtor,
    /// Not in the audited set, with the explicit reason why.
    NotAudited(NotAuditedReason),
}

/// Exhaustive ledger over every variant of Kiln's `ExprKind` (WP-122 item 2).
/// No wildcard `_` or `..` arm: every variant is accounted for by construction.
#[allow(
    clippy::too_many_lines,
    reason = "exhaustive match over all 98 Kiln ExprKind variants with no wildcard"
)]
pub const fn audit_policy(kind: ExprKind) -> AuditPolicy {
    use AuditPolicy as P;
    use ExprKind as K;
    use NotAuditedReason as R;
    match kind {
        // ---- Audited: always carries a dependent lookup or dependent name ----
        K::UnresolvedLookupExpr
        | K::UnresolvedMemberExpr
        | K::DependentScopeDeclRefExpr
        | K::CXXDependentScopeMemberExpr
        | K::CXXUnresolvedConstructExpr
        | K::DependentCoawaitExpr
        | K::DesignatedInitExpr => P::Always,

        // ---- Audited: carries definition-context operator lookup set ----
        K::UnaryOperator | K::BinaryOperator | K::CompoundAssignOperator | K::CXXFoldExpr => {
            P::WhenOperLookups
        }

        // ---- Audited: overloaded/unresolved member access ----
        K::MemberExpr => P::WhenMemberOverload,

        // ---- Audited: dependent pseudo-destructor ----
        K::CXXPseudoDestructorExpr => P::WhenDependentPseudoDtor,

        // ---- Not audited: literals ----
        K::IntegerLiteral
        | K::FloatingLiteral
        | K::CharacterLiteral
        | K::StringLiteral
        | K::CXXBoolLiteralExpr
        | K::CXXNullPtrLiteralExpr
        | K::UserDefinedLiteral
        | K::ImaginaryLiteral
        | K::EmbedExpr
        | K::GNUNullExpr => P::NotAudited(R::Literal),

        // ---- Not audited: resolved names and builtins ----
        K::DeclRefExpr | K::CXXThisExpr | K::PredefinedExpr | K::SourceLocExpr => {
            P::NotAudited(R::ResolvedName)
        }

        // ---- Not audited: template substitution / pack wrappers ----
        K::SubstNonTypeTemplateParmExpr
        | K::SubstNonTypeTemplateParmPackExpr
        | K::FunctionParmPackExpr
        | K::SizeOfPackExpr
        | K::PackExpansionExpr
        | K::PackIndexingExpr
        | K::CXXExpansionSelectExpr
        | K::IntegerPackExpr => P::NotAudited(R::SubstOrPack),

        // ---- Not audited: calls and operator/expression wrappers ----
        K::ConditionalOperator
        | K::BinaryConditionalOperator
        | K::ArraySubscriptExpr
        | K::ParenExpr
        | K::CallExpr
        | K::CXXMemberCallExpr
        | K::CXXOperatorCallExpr
        | K::CXXRewrittenBinaryOperator
        | K::ParenListExpr => P::NotAudited(R::CallOrWrapper),

        // ---- Not audited: casts ----
        K::ImplicitCastExpr
        | K::CStyleCastExpr
        | K::CXXFunctionalCastExpr
        | K::CXXStaticCastExpr
        | K::CXXConstCastExpr
        | K::CXXReinterpretCastExpr
        | K::CXXDynamicCastExpr
        | K::BuiltinBitCastExpr => P::NotAudited(R::Cast),

        // ---- Not audited: initialization and construction ----
        K::InitListExpr
        | K::ImplicitValueInitExpr
        | K::CXXConstructExpr
        | K::CXXTemporaryObjectExpr
        | K::CXXInheritedCtorInitExpr
        | K::CXXDefaultArgExpr
        | K::CXXDefaultInitExpr
        | K::CXXScalarValueInitExpr
        | K::CXXParenListInitExpr
        | K::ArrayInitLoopExpr
        | K::ArrayInitIndexExpr
        | K::CXXStdInitializerListExpr
        | K::CompoundLiteralExpr
        | K::NoInitExpr
        | K::DesignatedInitUpdateExpr => P::NotAudited(R::InitOrObject),

        // ---- Not audited: temporaries and constant wrappers ----
        K::MaterializeTemporaryExpr
        | K::CXXBindTemporaryExpr
        | K::ExprWithCleanups
        | K::OpaqueValueExpr
        | K::ConstantExpr => P::NotAudited(R::TemporaryOrConstant),

        // ---- Not audited: memory, throw, noexcept, typeid ----
        K::CXXNewExpr
        | K::CXXDeleteExpr
        | K::CXXThrowExpr
        | K::CXXNoexceptExpr
        | K::CXXTypeidExpr => P::NotAudited(R::MemoryOrRtti),

        // ---- Not audited: traits, offsetof, constraints ----
        K::UnaryExprOrTypeTraitExpr
        | K::TypeTraitExpr
        | K::ArrayTypeTraitExpr
        | K::ExpressionTraitExpr
        | K::OffsetOfExpr
        | K::RequiresExpr
        | K::ConceptSpecializationExpr => P::NotAudited(R::TraitOrConstraint),

        // ---- Not audited: lambdas and resolved coroutines ----
        K::LambdaExpr | K::CoawaitExpr | K::CoyieldExpr => P::NotAudited(R::LambdaOrCoroutine),

        // ---- Not audited: GNU / C extensions and semantic rewrites ----
        K::StmtExpr
        | K::AddrLabelExpr
        | K::ChooseExpr
        | K::VAArgExpr
        | K::AtomicExpr
        | K::ShuffleVectorExpr
        | K::ConvertVectorExpr
        | K::ExtVectorElementExpr
        | K::PseudoObjectExpr
        | K::GenericSelectionExpr => P::NotAudited(R::ExtensionOrPseudo),

        // ---- Not audited: reflection, splice, error recovery ----
        K::CXXReflectExpr | K::CXXSpliceExpr | K::RecoveryExpr => {
            P::NotAudited(R::UnsupportedOrError)
        }
    }
}

/// Whether expression `e` in `ast` is in the audited set.
pub fn is_audited(ast: &Ast, e: ExprId) -> bool {
    let n = ast.exprs.get(e);
    match audit_policy(n.kind()) {
        AuditPolicy::Always => true,
        AuditPolicy::WhenOperLookups => ast.templates.oper_lookups.of(e).is_some(),
        AuditPolicy::WhenMemberOverload => ast.exprs.cold.member_overload.contains(e),
        AuditPolicy::WhenDependentPseudoDtor => {
            n.deps().contains(ExprDeps::INSTANTIATION)
                || ast.templates.pseudo_dtor_name.contains(e)
                || ast.templates.pseudo_dtor_first.contains(e)
                || ast.templates.expr_nns.contains(e)
        }
        AuditPolicy::NotAudited(_) => false,
    }
}

/// Verdict class for an unreached audited expression node (WP-122 item 3).
///
/// Anything that matches no accounted class lands in [`Class::Unaccounted`]
/// and fails closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Class {
    /// Read elsewhere: the walk read the node's semantic content through
    /// another AST node, or the enclosing unit is already indeterminate.
    ReadElsewhere,
    /// Not part of the program: built during error recovery or a no-entity
    /// failed substitution.
    NotPartOfProgram,
    /// An instantiation's copy: a duplicate of a pattern expression whose
    /// pattern node was reached by the walk.
    InstantiationCopy,
    /// In no accounted class: fails closed.
    Unaccounted,
}

impl Class {
    /// Stable short name for reports and blessed tables.
    pub const fn as_str(self) -> &'static str {
        match self {
            Class::ReadElsewhere => "read_elsewhere",
            Class::NotPartOfProgram => "not_part_of_program",
            Class::InstantiationCopy => "instantiation_copy",
            Class::Unaccounted => "unaccounted",
        }
    }
}

/// Specific construct explaining why an unreached audited node belongs to its [`Class`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Construct {
    /// `UnresolvedLookupExpr` replaced by sema with a reached resolved lookup
    /// (`DeclRefExpr`, `MemberExpr`, `CXXDependentScopeMemberExpr`, or
    /// `DependentScopeDeclRefExpr`) at the exact same raw `Loc`, where the
    /// unreached lookup is either an orphan (no expression parent) or shares
    /// the resolved node's exact owner and expression parent chain.
    SemaResolvedLookup,
    /// Overloaded `MemberExpr` (`member_overload`) replaced by sema with a
    /// reached `MemberExpr` or `CXXDependentScopeMemberExpr` at the exact same
    /// raw `Loc`.
    SemaResolvedMember,
    /// Enclosing unit is already indeterminate (`Cause::Error`,
    /// `Cause::Unsupported`, or WP-041/WP-124 `spelling/*`).
    UnitAlreadyIndeterminate,
    /// Non-dependent, non-lookup expression inside a non-templated unit stream
    /// (with an exact `decl_extents` owner) evaluated at parse time. Lookup
    /// kinds are excluded because Kiln lookup nodes carry `ExprDeps(0)`.
    NonDependentEvaluated,
    /// Built during error recovery (`ExprDeps::ERROR` or `RecoveryExpr`
    /// ancestor).
    ErrorRecovery,
    /// Built inside a no-entity failed substitution (`subst_failed`).
    ///
    /// Note: dead in practice at the current Kiln pin because template
    /// instantiations carry no `decl_extents` rows; kept for the unit
    /// classification contract and future Kiln origin metadata (For Kiln #1).
    FailedSubstitution,
    /// Copy of a pattern node of the exact same `ExprKind` at the exact same
    /// raw `Loc` whose reached pattern has a strictly smaller `ExprId` (the
    /// unreached copy was allocated later by substitution/alias/partial-spec).
    PatternCopySameLoc,
    /// `BinaryOperator` with `oper_lookups` expanded from a reached
    /// `CXXFoldExpr` with identical operator (`aux`), identical `OperSetId`,
    /// and `Loc` inside the fold's `[lparen, rparen]` span.
    FoldExpansionCopy,
    /// Matches no accounted construct: fails closed.
    Unaccounted,
}

impl Construct {
    /// Stable short name for reports and blessed tables.
    pub const fn as_str(self) -> &'static str {
        match self {
            Construct::SemaResolvedLookup => "sema_resolved_lookup",
            Construct::SemaResolvedMember => "sema_resolved_member",
            Construct::UnitAlreadyIndeterminate => "unit_already_indeterminate",
            Construct::NonDependentEvaluated => "non_dependent_evaluated",
            Construct::ErrorRecovery => "error_recovery",
            Construct::FailedSubstitution => "failed_substitution",
            Construct::PatternCopySameLoc => "pattern_copy_same_loc",
            Construct::FoldExpansionCopy => "fold_expansion_copy",
            Construct::Unaccounted => "unaccounted",
        }
    }
}

/// Diagnostic and classification record for one unreached audited expression node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreachedNode {
    pub expr: ExprId,
    pub kind: ExprKind,
    pub deps: ExprDeps,
    pub class: Class,
    pub construct: Construct,
    pub file: Vec<u8>,
    pub line: u64,
    pub column: u64,
    pub unit_name: Option<String>,
    pub unit_key: Option<Digest>,
    pub unit_indeterminate: bool,
    pub unit_templated: bool,
    pub parent_summary: String,
    pub same_loc_reached: Vec<ExprKind>,
    pub has_error_dep: bool,
}

impl UnreachedNode {
    /// Formats `file:line:col` for diagnostics and gate failure messages.
    pub fn place(&self) -> String {
        let f = String::from_utf8_lossy(&self.file);
        if f.is_empty() {
            format!("<no-file>:{}:{}", self.line, self.column)
        } else {
            format!("{f}:{}:{}", self.line, self.column)
        }
    }

    /// Formats a detailed diagnostic line naming the node's exact place,
    /// kind, unit, and surrounding construct.
    pub fn describe(&self) -> String {
        let unit = self.unit_name.as_deref().unwrap_or("<no-unit>");
        format!(
            "{} {:?} (expr={}, deps={:?}, class={}, construct={}, unit={:?}, parents={})",
            self.place(),
            self.kind,
            self.expr.index(),
            self.deps,
            self.class.as_str(),
            self.construct.as_str(),
            unit,
            self.parent_summary,
        )
    }
}

/// Result of [`audit`].
#[derive(Clone, Debug)]
pub struct AuditReport {
    pub output: Output,
    pub reach: ReachBits,
    pub total_audited: usize,
    pub unreached: Vec<UnreachedNode>,
    /// Number of `Class::Unaccounted` nodes with no exact `decl_extents` owner.
    pub unowned_unaccounted: usize,
    /// Whether `Options::reach_net` would trigger TU-wide fail-closed on this TU.
    pub tu_wide_net: bool,
}

impl AuditReport {
    /// Returns every unreached audited node that fell into [`Class::Unaccounted`].
    pub fn unaccounted(&self) -> impl Iterator<Item = &UnreachedNode> {
        self.unreached.iter().filter(|n| n.class == Class::Unaccounted)
    }

    /// Fails with a diagnostic naming the exact place of every unaccounted
    /// node if any exist.
    pub fn check_accounted(&self) -> Result<(), String> {
        let bad: Vec<String> = self.unaccounted().map(UnreachedNode::describe).collect();
        if bad.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "reach audit found {} unaccounted unreached audited node(s):\n  {}",
                bad.len(),
                bad.join("\n  ")
            ))
        }
    }
}

/// Runs the digest walk with the reach record enabled and audits every
/// unreached node in `Ast::exprs` that belongs to the audited set.
pub fn audit(input: &Input<'_>, options: &Options<'_>) -> AuditReport {
    crate::walk::run_with_reach(input, options, |w, written, output| {
        let reach = w.reach.take().unwrap_or_else(|| ReachBits::new(w.ast.exprs.len()));
        let unit_names: HashMap<Digest, &str> =
            output.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
        let (total_audited, raw) = collect_unreached_raw(w, written, &reach);
        let unreached: Vec<UnreachedNode> = raw
            .into_iter()
            .map(|r| {
                let unit_name =
                    r.unit_key.and_then(|k| unit_names.get(&k).map(|s| (*s).to_owned()));
                UnreachedNode {
                    expr: r.expr,
                    kind: r.kind,
                    deps: r.deps,
                    class: r.class,
                    construct: r.construct,
                    file: r.file,
                    line: r.line,
                    column: r.column,
                    unit_name,
                    unit_key: r.unit_key,
                    unit_indeterminate: r.unit_indeterminate,
                    unit_templated: r.unit_templated,
                    parent_summary: r.parent_summary,
                    same_loc_reached: r.same_loc_reached,
                    has_error_dep: r.has_error_dep,
                }
            })
            .collect();
        let unowned_unaccounted = unreached
            .iter()
            .filter(|n| n.class == Class::Unaccounted && n.unit_key.is_none())
            .count();
        let tu_wide_net = unowned_unaccounted > 0;
        AuditReport { output, reach, total_audited, unreached, unowned_unaccounted, tu_wide_net }
    })
}

/// Counts recorded by [`apply_net`] (WP-122 Fix round 1) so corpus and audit
/// runs see exact unit-scoped vs TU-wide fail-closed impact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NetCounts {
    /// `Class::Unaccounted` nodes with no exact `decl_extents` owner (`None`).
    pub unowned_unaccounted: u64,
    /// `1` if any unowned `Unaccounted` node forced TU-wide fail-closed, else `0`.
    pub tu_wide_triggers: u64,
    /// Unit-scoped `SPELLING_UNREACHED` applications via exact `decl_extents`.
    pub unit_triggers: u64,
}

/// Applies the reach net to `written` (`Options::reach_net`, WP-122 item 5):
///
/// - Any templated unit (WP-041's stream predicate, [`Written::templated_stream`])
///   whose exact `decl_extents` holds an unreached audited node in
///   [`Class::Unaccounted`] becomes indeterminate with [`SPELLING_UNREACHED`].
/// - Any `Class::Unaccounted` node with **no** exact `decl_extents` owner
///   (`None`) fails closed for the whole TU: every unit in `written` gets
///   [`SPELLING_UNREACHED`] (never `continue`).
pub(crate) fn apply_net(w: &Walk<'_>, written: &mut [Written]) -> NetCounts {
    let mut counts = NetCounts::default();
    let Some(reach) = w.reach.as_ref() else { return counts };
    let (_, raw) = collect_unreached_raw(w, written, reach);
    let mut tu_wide = false;
    for r in raw {
        if r.class != Class::Unaccounted {
            continue;
        }
        if let Some(unit_idx) = r.unit_idx {
            let u = &mut written[unit_idx];
            if u.templated_stream {
                u.cause = Some(crate::units::merge(u.cause, SPELLING_UNREACHED));
                counts.unit_triggers += 1;
            }
        } else {
            counts.unowned_unaccounted += 1;
            tu_wide = true;
        }
    }
    if tu_wide {
        counts.tu_wide_triggers = 1;
        for u in written.iter_mut() {
            u.cause = Some(crate::units::merge(u.cause, SPELLING_UNREACHED));
        }
    }
    counts
}

struct RawUnreached {
    expr: ExprId,
    kind: ExprKind,
    deps: ExprDeps,
    class: Class,
    construct: Construct,
    file: Vec<u8>,
    line: u64,
    column: u64,
    unit_idx: Option<usize>,
    unit_key: Option<Digest>,
    unit_indeterminate: bool,
    unit_templated: bool,
    parent_summary: String,
    same_loc_reached: Vec<ExprKind>,
    has_error_dep: bool,
}

/// Reached `CXXFoldExpr` span record for [`Construct::FoldExpansionCopy`].
struct ReachedFold {
    file: FileId,
    lo: u32,
    hi: u32,
    op_aux: u8,
    oper_set: OperSetId,
}

/// Map from raw `Loc` to every reached `(ExprId, ExprKind)` at that location.
type ReachedAtLoc = HashMap<Loc, Vec<(ExprId, ExprKind)>>;

fn index_reached(w: &Walk<'_>, reach: &ReachBits) -> (ReachedAtLoc, Vec<ReachedFold>) {
    let ast = w.ast;
    let total_exprs = ast.exprs.len();
    let mut reached_at_loc: ReachedAtLoc = HashMap::new();
    let mut reached_folds: Vec<ReachedFold> = Vec::new();
    for raw in 1..=total_exprs as u32 {
        let e = ExprId::new(raw);
        if !reach.contains(e) {
            continue;
        }
        let n = ast.exprs.get(e);
        let loc = n.loc();
        if !loc.is_valid() {
            continue;
        }
        let k = n.kind();
        reached_at_loc.entry(loc).or_default().push((e, k));
        if k == ExprKind::CXXFoldExpr
            && let Some(oper_set) = ast.templates.oper_lookups.set_of(e)
            && let Some((f1, lo)) = w.sm.offset_of(w.sm.expansion_loc(loc))
            && let Some(end) = ast.exprs.end_loc(e)
            && let Some((f2, hi)) = w.sm.offset_of(w.sm.expansion_loc(end))
            && f1 == f2
        {
            reached_folds.push(ReachedFold { file: f1, lo, hi, op_aux: n.aux(), oper_set });
        }
    }
    (reached_at_loc, reached_folds)
}

/// Walks the unique expression-parent chain upward from `e` (bounded to avoid
/// cycles). Empty iff `e` is an orphan (no expression parent in `Ast::exprs`).
fn expr_parent_chain(e: ExprId, expr_parents: &HashMap<ExprId, Vec<ExprId>>) -> Vec<ExprId> {
    let mut chain = Vec::new();
    let mut cur = e;
    let mut seen = HashSet::new();
    seen.insert(cur);
    for _ in 0..64 {
        let Some(ps) = expr_parents.get(&cur) else { break };
        let Some(&p) = ps.first() else { break };
        if !seen.insert(p) {
            break;
        }
        chain.push(p);
        cur = p;
    }
    chain
}

/// Whether `e` and every expression ancestor of `e` in `expr_parents` is free
/// of `ExprDeps::INSTANTIATION` (completely non-dependent).
fn has_nondependent_ancestors(
    ast: &Ast,
    e: ExprId,
    expr_parents: &HashMap<ExprId, Vec<ExprId>>,
) -> bool {
    let mut stack = vec![e];
    let mut seen = HashSet::new();
    seen.insert(e);
    let mut steps = 0usize;
    while let Some(cur) = stack.pop() {
        steps += 1;
        if steps > 128 {
            return false;
        }
        if ast.exprs.get(cur).deps().contains(ExprDeps::INSTANTIATION) {
            return false;
        }
        let Some(ps) = expr_parents.get(&cur) else { continue };
        for &p in ps {
            if seen.insert(p) {
                stack.push(p);
            }
        }
    }
    true
}

/// Whether `e` is an orphan-wrapped `UnresolvedLookupExpr` inside only
/// unreached `ParenExpr`s (e.g. `(std::min)(a, b)` stripped by sema) or an
/// unreached orphan `UnaryOperator(AddrOf)` replaced in-place by a reached
/// `UnaryOperator(AddrOf)` at the same `&` location (e.g. `&acme::f`).
fn is_sema_replaced_wrapper(
    ast: &Ast,
    e: ExprId,
    e_chain: &[ExprId],
    same_loc_nodes: &[(ExprId, ExprKind)],
    reached_at_loc: &ReachedAtLoc,
    reach: &ReachBits,
) -> bool {
    if e_chain.is_empty() {
        return false;
    }
    // Case 1: only unreached `ParenExpr`s up to an orphan root (no `CallExpr`
    // or other expression parent).
    if e_chain.iter().all(|&p| !reach.contains(p) && ast.exprs.get(p).kind() == ExprKind::ParenExpr)
    {
        return same_loc_nodes.iter().any(|&(r_id, r_kind)| {
            r_id.index() > e.index()
                && matches!(
                    r_kind,
                    ExprKind::DeclRefExpr
                        | ExprKind::MemberExpr
                        | ExprKind::CXXDependentScopeMemberExpr
                        | ExprKind::DependentScopeDeclRefExpr
                )
        });
    }
    // Case 2: `[UnaryOperator(AddrOf)]` (with optional inner `ParenExpr`s),
    // all unreached, where sema built a reached `UnaryOperator(AddrOf)` at the
    // exact same `&` token wrapping a reached replacement at `e`'s `Loc`.
    let (&top, inner) = e_chain.split_last().expect("non-empty");
    if !reach.contains(top)
        && ast.exprs.get(top).kind() == ExprKind::UnaryOperator
        && ast.exprs.unary_op(top) == slip_kiln::kiln::ast::expr::UnaryOp::AddrOf
        && inner
            .iter()
            .all(|&p| !reach.contains(p) && ast.exprs.get(p).kind() == ExprKind::ParenExpr)
    {
        let top_loc = ast.exprs.get(top).loc();
        let has_reached_addr_of = reached_at_loc.get(&top_loc).is_some_and(|nodes| {
            nodes.iter().any(|&(rp, rk)| {
                rk == ExprKind::UnaryOperator
                    && ast.exprs.unary_op(rp) == slip_kiln::kiln::ast::expr::UnaryOp::AddrOf
                    && rp.index() > top.index()
            })
        });
        if has_reached_addr_of {
            return same_loc_nodes.iter().any(|&(r_id, r_kind)| {
                r_id.index() > e.index()
                    && matches!(
                        r_kind,
                        ExprKind::DeclRefExpr
                            | ExprKind::MemberExpr
                            | ExprKind::CXXDependentScopeMemberExpr
                            | ExprKind::DependentScopeDeclRefExpr
                            | ExprKind::UnresolvedLookupExpr
                    )
            });
        }
    }
    false
}

fn index_nondep_declrefs(
    ast: &Ast,
    expr_parents: &HashMap<ExprId, Vec<ExprId>>,
) -> HashMap<Loc, Vec<ExprId>> {
    let mut by_loc: HashMap<Loc, Vec<ExprId>> = HashMap::new();
    for raw in 1..=ast.exprs.len() as u32 {
        let r = ExprId::new(raw);
        let rn = ast.exprs.get(r);
        if rn.kind() == ExprKind::DeclRefExpr
            && rn.deps().is_none()
            && rn.loc().is_valid()
            && has_nondependent_ancestors(ast, r, expr_parents)
        {
            by_loc.entry(rn.loc()).or_default().push(r);
        }
    }
    by_loc
}

struct SemaLookupCtx<'a> {
    w: &'a Walk<'a>,
    reach: &'a ReachBits,
    expr_parents: &'a HashMap<ExprId, Vec<ExprId>>,
    reached_at_loc: &'a ReachedAtLoc,
    nondep_declrefs_at_loc: &'a HashMap<Loc, Vec<ExprId>>,
    locator: &'a UnitLocator,
}

/// Must-fix A: `SemaResolvedLookup` accepts only:
/// 1. an orphan lookup (no expression parent) replaced by sema with a reached
///    resolved node or widened same-kind lookup (`r_id > e`), or replaced in a
///    non-templated evaluated constant expression by a non-dependent
///    `DeclRefExpr` (`r_id > e`);
/// 2. an orphan-wrapped `(f)` or `&f` replaced in-place by sema; or
/// 3. a resolved node at the same raw Loc with the same exact owner and
///    identical expression parent chain.
#[allow(clippy::too_many_arguments, reason = "per-node classification context")]
fn is_sema_resolved_lookup(
    ctx: &SemaLookupCtx<'_>,
    e: ExprId,
    kind: ExprKind,
    deps: ExprDeps,
    loc: Loc,
    same_loc_nodes: &[(ExprId, ExprKind)],
    owner: Option<(DeclId, usize)>,
    unit_templated: bool,
) -> bool {
    let ast = ctx.w.ast;
    let e_chain = expr_parent_chain(e, ctx.expr_parents);
    let is_orphan = e_chain.is_empty();
    match kind {
        ExprKind::UnresolvedLookupExpr => {
            same_loc_nodes.iter().any(|&(r_id, r_kind)| {
                let is_resolved_kind = matches!(
                    r_kind,
                    ExprKind::DeclRefExpr
                        | ExprKind::MemberExpr
                        | ExprKind::CXXDependentScopeMemberExpr
                        | ExprKind::DependentScopeDeclRefExpr
                );
                let is_widened =
                    r_kind == ExprKind::UnresolvedLookupExpr && r_id.index() > e.index();
                if is_orphan {
                    is_resolved_kind || is_widened
                } else {
                    is_resolved_kind
                        && owner.is_some()
                        && ctx.locator.unit_at(ctx.w, ast.exprs.get(r_id).loc()) == owner
                        && expr_parent_chain(r_id, ctx.expr_parents) == e_chain
                }
            }) || is_sema_replaced_wrapper(
                ast,
                e,
                &e_chain,
                same_loc_nodes,
                ctx.reached_at_loc,
                ctx.reach,
            ) || (is_orphan
                && deps.is_none()
                && !unit_templated
                && ctx
                    .nondep_declrefs_at_loc
                    .get(&loc)
                    .is_some_and(|rs| rs.iter().any(|&r_id| r_id.index() > e.index())))
        }
        ExprKind::CXXDependentScopeMemberExpr => {
            is_orphan
                && same_loc_nodes.iter().any(|&(r_id, r_kind)| {
                    r_kind == ExprKind::CXXDependentScopeMemberExpr && r_id.index() > e.index()
                })
        }
        _ => false,
    }
}

fn index_expr_parents(ast: &Ast) -> HashMap<ExprId, Vec<ExprId>> {
    let mut expr_parents: HashMap<ExprId, Vec<ExprId>> = HashMap::new();
    for raw in 1..=ast.exprs.len() as u32 {
        let parent = ExprId::new(raw);
        for child in ast.exprs.children(parent, &ast.lists) {
            expr_parents.entry(child).or_default().push(parent);
        }
    }
    expr_parents
}

fn audit_one_unreached(
    sema_ctx: &SemaLookupCtx<'_>,
    written: &[Written],
    reached_folds: &[ReachedFold],
    failed_subst_spans: &FailedSubstSpans,
    e: ExprId,
) -> RawUnreached {
    let w = sema_ctx.w;
    let ast = w.ast;
    let node = ast.exprs.get(e);
    let kind = node.kind();
    let deps = node.deps();
    let loc = node.loc();
    let (file, line, column) = match w.sm.line_col(loc) {
        Some(p) => ((w.subject_path)(p.file), u64::from(p.line), u64::from(p.col)),
        None => (Vec::new(), 0, 0),
    };
    let same_loc_nodes = sema_ctx.reached_at_loc.get(&loc).map_or(&[][..], Vec::as_slice);
    let mut same_loc_reached: Vec<ExprKind> = Vec::new();
    for &(_, k) in same_loc_nodes {
        if !same_loc_reached.contains(&k) {
            same_loc_reached.push(k);
        }
    }
    let owner = sema_ctx.locator.unit_at(w, loc);
    let (unit_idx, unit_key, unit_indeterminate, unit_templated) = match owner {
        Some((_decl, idx)) => {
            let u = &written[idx];
            (Some(idx), Some(u.key), u.cause.is_some(), u.templated_stream)
        }
        None => (None, None, false, false),
    };
    let has_error_dep = deps.contains(ExprDeps::ERROR);
    let discard = if has_error_dep || has_recovery_parent(ast, e, sema_ctx.expr_parents) {
        DiscardKind::ErrorRecovery
    } else if failed_subst_spans.contains(w, loc) {
        DiscardKind::FailedSubstitution
    } else {
        DiscardKind::Live
    };
    let unit_state = match owner {
        None => UnitStatus::NoOwner,
        Some(_) if unit_indeterminate => UnitStatus::Indeterminate,
        Some(_) if unit_templated => UnitStatus::Templated,
        Some(_) => UnitStatus::NonTemplated,
    };
    let sema_resolved_lookup = is_sema_resolved_lookup(
        sema_ctx,
        e,
        kind,
        deps,
        loc,
        same_loc_nodes,
        owner,
        unit_templated,
    );
    // Must-fix B: PatternCopySameLoc requires a reached node of the exact same
    // kind at the exact same raw Loc whose ExprId is strictly smaller than the
    // unreached copy (i.e., the unreached node has a LARGER ExprId).
    let pattern_copy_same_loc =
        same_loc_nodes.iter().any(|&(r_id, r_kind)| r_kind == kind && e.index() > r_id.index());
    let (class, construct) = classify(&ClassifyInput {
        kind,
        deps,
        discard,
        sema_resolved_lookup,
        pattern_copy_same_loc,
        same_loc_reached: &same_loc_reached,
        is_fold_copy: is_fold_expansion_copy(w, e, node.aux(), loc, reached_folds),
        unit_state,
    });
    let parent_summary = summarize_parents(ast, e, sema_ctx.expr_parents, sema_ctx.reach);
    RawUnreached {
        expr: e,
        kind,
        deps,
        class,
        construct,
        file,
        line,
        column,
        unit_idx,
        unit_key,
        unit_indeterminate,
        unit_templated,
        parent_summary,
        same_loc_reached,
        has_error_dep,
    }
}

fn collect_unreached_raw(
    w: &Walk<'_>,
    written: &[Written],
    reach: &ReachBits,
) -> (usize, Vec<RawUnreached>) {
    let ast = w.ast;
    let total_exprs = ast.exprs.len();
    let mut total_audited = 0usize;
    let mut raw_unreached = Vec::new();
    for raw in 1..=total_exprs as u32 {
        let e = ExprId::new(raw);
        if is_audited(ast, e) {
            total_audited += 1;
            if !reach.contains(e) {
                raw_unreached.push(e);
            }
        }
    }
    if raw_unreached.is_empty() {
        return (total_audited, Vec::new());
    }

    let expr_parents = index_expr_parents(ast);
    let (reached_at_loc, reached_folds) = index_reached(w, reach);
    let nondep_declrefs_at_loc = index_nondep_declrefs(ast, &expr_parents);
    let locator = UnitLocator::build(w, written);
    let failed_subst_spans = FailedSubstSpans::build(w);
    let sema_ctx = SemaLookupCtx {
        w,
        reach,
        expr_parents: &expr_parents,
        reached_at_loc: &reached_at_loc,
        nondep_declrefs_at_loc: &nondep_declrefs_at_loc,
        locator: &locator,
    };

    let out = raw_unreached
        .into_iter()
        .map(|e| audit_one_unreached(&sema_ctx, written, &reached_folds, &failed_subst_spans, e))
        .collect();
    (total_audited, out)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DiscardKind {
    Live,
    ErrorRecovery,
    FailedSubstitution,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum UnitStatus {
    NoOwner,
    NonTemplated,
    Templated,
    Indeterminate,
}

struct ClassifyInput<'a> {
    kind: ExprKind,
    deps: ExprDeps,
    discard: DiscardKind,
    sema_resolved_lookup: bool,
    pattern_copy_same_loc: bool,
    same_loc_reached: &'a [ExprKind],
    is_fold_copy: bool,
    unit_state: UnitStatus,
}

/// Whether `kind` is a lookup node whose `ExprDeps` in Kiln cannot be trusted
/// as non-dependent (Kiln lookup nodes carry `ExprDeps(0)` even when inside a
/// dependent call or expression; WP-122 Fix round 1, Must-fix C).
const fn is_lookup_kind(kind: ExprKind) -> bool {
    matches!(
        kind,
        ExprKind::UnresolvedLookupExpr
            | ExprKind::UnresolvedMemberExpr
            | ExprKind::DependentScopeDeclRefExpr
            | ExprKind::CXXDependentScopeMemberExpr
            | ExprKind::MemberExpr
            | ExprKind::UnaryOperator
            | ExprKind::BinaryOperator
            | ExprKind::CompoundAssignOperator
            | ExprKind::CXXFoldExpr
    )
}

fn classify(input: &ClassifyInput<'_>) -> (Class, Construct) {
    match input.discard {
        DiscardKind::ErrorRecovery => return (Class::NotPartOfProgram, Construct::ErrorRecovery),
        DiscardKind::FailedSubstitution => {
            return (Class::NotPartOfProgram, Construct::FailedSubstitution);
        }
        DiscardKind::Live => {}
    }
    if input.sema_resolved_lookup {
        return (Class::ReadElsewhere, Construct::SemaResolvedLookup);
    }
    if input.kind == ExprKind::MemberExpr
        && input
            .same_loc_reached
            .iter()
            .any(|k| matches!(k, ExprKind::MemberExpr | ExprKind::CXXDependentScopeMemberExpr))
    {
        return (Class::ReadElsewhere, Construct::SemaResolvedMember);
    }
    if input.pattern_copy_same_loc {
        return (Class::InstantiationCopy, Construct::PatternCopySameLoc);
    }
    if input.is_fold_copy {
        return (Class::InstantiationCopy, Construct::FoldExpansionCopy);
    }
    if input.unit_state == UnitStatus::Indeterminate {
        return (Class::ReadElsewhere, Construct::UnitAlreadyIndeterminate);
    }
    if input.unit_state == UnitStatus::NonTemplated
        && !is_lookup_kind(input.kind)
        && input.deps.is_none()
    {
        return (Class::ReadElsewhere, Construct::NonDependentEvaluated);
    }
    (Class::Unaccounted, Construct::Unaccounted)
}

fn is_fold_expansion_copy(
    w: &Walk<'_>,
    e: ExprId,
    op_aux: u8,
    loc: Loc,
    reached_folds: &[ReachedFold],
) -> bool {
    if reached_folds.is_empty() || w.ast.exprs.get(e).kind() != ExprKind::BinaryOperator {
        return false;
    }
    let Some(oper_set) = w.ast.templates.oper_lookups.set_of(e) else { return false };
    let Some((file, off)) = w.sm.offset_of(w.sm.expansion_loc(loc)) else { return false };
    reached_folds.iter().any(|f| {
        f.file == file && f.lo <= off && off <= f.hi && f.op_aux == op_aux && f.oper_set == oper_set
    })
}

fn has_recovery_parent(ast: &Ast, e: ExprId, expr_parents: &HashMap<ExprId, Vec<ExprId>>) -> bool {
    let mut stack = vec![e];
    let mut seen = HashSet::new();
    seen.insert(e);
    let mut steps = 0usize;
    while let Some(cur) = stack.pop() {
        steps += 1;
        if steps > 128 {
            break;
        }
        let Some(ps) = expr_parents.get(&cur) else { continue };
        for &p in ps {
            if ast.exprs.get(p).kind() == ExprKind::RecoveryExpr {
                return true;
            }
            if seen.insert(p) {
                stack.push(p);
            }
        }
    }
    false
}

fn summarize_parents(
    ast: &Ast,
    e: ExprId,
    expr_parents: &HashMap<ExprId, Vec<ExprId>>,
    reach: &ReachBits,
) -> String {
    let mut chain = Vec::new();
    let mut cur = e;
    let mut seen = HashSet::new();
    seen.insert(cur);
    for _ in 0..8 {
        let Some(ps) = expr_parents.get(&cur) else { break };
        let Some(&p) = ps.first() else { break };
        if !seen.insert(p) {
            break;
        }
        let k = ast.exprs.get(p).kind();
        let r = if reach.contains(p) { "reached" } else { "unreached" };
        chain.push(format!("{k:?}({r})"));
        cur = p;
        if reach.contains(p) {
            break;
        }
    }
    if chain.is_empty() { "orphan".to_owned() } else { chain.join(" <- ") }
}

/// Tracks extents of no-entity failed substitutions (`subst_failed`) so nodes
/// parsed/built inside them are classified as [`Construct::FailedSubstitution`].
///
/// Note: dead in practice at the current Kiln pin because instantiations carry
/// no `decl_extents` rows; kept alongside `Construct::FailedSubstitution` for
/// completeness until Kiln records expression origin metadata (For Kiln #1).
struct FailedSubstSpans {
    by_file: BTreeMap<FileId, Vec<(u32, u32)>>,
}

impl FailedSubstSpans {
    fn build(w: &Walk<'_>) -> Self {
        let ast = w.ast;
        let sm = w.sm;
        let mut by_file: BTreeMap<FileId, Vec<(u32, u32)>> = BTreeMap::new();
        if ast.decls.cold.subst_failed.is_empty() || !ast.decl_extents.is_on() {
            return Self { by_file };
        }
        for d in ast.decls.ids() {
            if !crate::units::is_no_entity_failed_substitution(ast, d) {
                continue;
            }
            for ext in ast.decl_extents.rows_of(d) {
                if let (Some((f1, lo)), Some((f2, hi))) = (
                    sm.offset_of(sm.expansion_loc(ext.full.lo)),
                    sm.offset_of(sm.expansion_loc(ext.full.hi)),
                ) && f1 == f2
                {
                    by_file.entry(f1).or_default().push((lo, hi));
                }
            }
        }
        Self { by_file }
    }

    fn contains(&self, w: &Walk<'_>, loc: Loc) -> bool {
        if self.by_file.is_empty() {
            return false;
        }
        let Some((file, off)) = w.sm.offset_of(w.sm.expansion_loc(loc)) else { return false };
        self.by_file
            .get(&file)
            .is_some_and(|rows| rows.iter().any(|&(lo, hi)| lo <= off && off <= hi))
    }
}

/// One declaration span entry for [`UnitLocator`].
type FileSpan = (u32, u32, DeclId, usize);

/// Maps source locations to the innermost unit whose **exact** `Ast::decl_extents`
/// span holds them. Never uses a fallback span: when `Ast::decl_extents` is
/// disabled or no exact extent covers a location, [`Self::unit_at`] returns
/// `None` so the audit maps the node to [`Class::Unaccounted`] and
/// [`apply_net`] fails closed across the entire TU.
struct UnitLocator {
    /// Per file: `(start_offset, end_offset, decl, unit_idx_in_written)`.
    by_file: BTreeMap<FileId, Vec<FileSpan>>,
}

impl UnitLocator {
    fn build(w: &Walk<'_>, written: &[Written]) -> Self {
        let ast = w.ast;
        let sm = w.sm;
        if !ast.decl_extents.is_on() {
            return Self { by_file: BTreeMap::new() };
        }
        let mut main_by_entity: HashMap<DeclId, usize> = HashMap::new();
        let mut def_by_entity: HashMap<DeclId, usize> = HashMap::new();
        for (idx, u) in written.iter().enumerate() {
            let Some(e) = u.entity else { continue };
            if u.owner.is_none() {
                main_by_entity.entry(e).or_insert(idx);
            } else if u.resolved.is_some_and(|r| r.property == Property::Definition) {
                def_by_entity.entry(e).or_insert(idx);
            }
        }

        let mut by_file: BTreeMap<FileId, Vec<FileSpan>> = BTreeMap::new();

        for d in ast.decls.ids() {
            let n = ast.decls.get(d);
            if n.has(DeclFlags::IMPLICIT) || crate::templ::made_by_instantiation(w, d) {
                continue;
            }
            let e = w.entity(d);
            let Some(&main_idx) = main_by_entity.get(&e) else { continue };
            if written[main_idx].class == slip_model::digests::GroupClass::Derived {
                continue;
            }
            let def_idx = def_by_entity.get(&e).copied();

            let mut exact_rows: Vec<(FileId, u32, u32)> = Vec::new();
            for ext in ast.decl_extents.rows_of(d) {
                if let (Some((f1, lo)), Some((f2, hi))) = (
                    sm.offset_of(sm.expansion_loc(ext.full.lo)),
                    sm.offset_of(sm.expansion_loc(ext.full.hi)),
                ) && f1 == f2
                {
                    exact_rows.push((f1, lo, hi));
                    by_file.entry(f1).or_default().push((lo, hi, d, main_idx));
                }
            }

            if let Some(def) = def_idx
                && let Some((f1, blo, bhi)) = function_body_span(ast, sm, d)
                && exact_rows.iter().any(|&(ef, lo, hi)| ef == f1 && lo <= blo && bhi <= hi)
            {
                by_file.entry(f1).or_default().push((blo, bhi, d, def));
            }
        }

        for rows in by_file.values_mut() {
            rows.sort_by_key(|&(lo, hi, _, _)| (lo, hi.saturating_sub(lo)));
        }
        Self { by_file }
    }

    fn unit_at(&self, w: &Walk<'_>, loc: Loc) -> Option<(DeclId, usize)> {
        let exp = w.sm.expansion_loc(loc);
        let (file, off) = w.sm.offset_of(exp)?;
        let rows = self.by_file.get(&file)?;
        // Pick the tightest containing interval `[lo, hi]`.
        rows.iter()
            .filter(|&&(lo, hi, _, _)| lo <= off && off <= hi)
            .min_by_key(|&&(lo, hi, _, _)| (hi.saturating_sub(lo), off.saturating_sub(lo)))
            .map(|&(_, _, d, idx)| (d, idx))
    }
}

fn function_body_span(
    ast: &Ast,
    sm: &slip_kiln::kiln::source::SourceManager,
    d: DeclId,
) -> Option<(FileId, u32, u32)> {
    let f = ast.decls.function(d)?;
    let body = f.body?;
    if ast.stmts.get(body).kind() != StmtKind::CompoundStmt {
        return None;
    }
    let lb = sm.expansion_loc(ast.stmts.get(body).loc());
    let rb = sm.expansion_loc(ast.stmts.rbrace(body));
    let (f1, blo) = sm.offset_of(lb)?;
    let (f2, bhi) = sm.offset_of(rb)?;
    (f1 == f2).then_some((f1, blo, bhi))
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::ast::expr::ExprKind;
    use slip_model::keys::RuleTable;

    use super::*;
    use crate::{Detail, ReadOnly};

    fn opts(rules: &RuleTable, reach_net: bool) -> Options<'_> {
        Options {
            rules,
            read_only: ReadOnly::NO_FILE,
            existing: &[],
            existing_local: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net,
        }
    }

    fn parse_and<R>(src: &str, f: impl FnOnce(&Input<'_>) -> R) -> R {
        let snippet = slip_kiln::snippet::Snippet {
            files: &[("main.cpp", src)],
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse(&snippet, |p| {
            assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
            let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            f(&input)
        })
        .expect("snippet parses")
    }

    fn parse_and_tables<R>(src: &str, f: impl FnOnce(&Input<'_>) -> R) -> R {
        let snippet = slip_kiln::snippet::Snippet {
            files: &[("main.cpp", src)],
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra::default();
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
            let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            f(&input)
        })
        .expect("snippet parses")
    }

    // Item 1: record on produces byte-for-byte identical Output to record off.
    #[test]
    fn record_on_equals_record_off() {
        let src = r"
            long f(int);
            template <class T>
            auto g(T t) -> decltype(f(t)) {
                return f(t) + t;
            }
            int main() { return (int)g(1); }
        ";
        parse_and(src, |input| {
            let rules = RuleTable::empty();
            let off = crate::digest(input, &opts(&rules, false));
            let rep = audit(input, &opts(&rules, false));
            assert_eq!(rep.output, off);
            assert!(rep.reach.reached_count() > 0);
            assert!(rep.total_audited > 0);
            rep.check_accounted().expect("all audited nodes accounted");
        });
    }

    // Mutation 1 guard: back-referenced expression nodes MUST be recorded in ReachBits.
    #[test]
    fn record_marks_back_referenced_expression() {
        let src = r"
            int f(int);
            template <class T>
            int g(T t) { return f(t); }
        ";
        let snippet = slip_kiln::snippet::Snippet {
            files: &[("main.cpp", src)],
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse(&snippet, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            let rules = RuleTable::empty();
            let mut w = Walk::new(&input, &rules);
            // Locate the UnresolvedLookupExpr for `f` inside `g`.
            let target = (1..=p.ast.exprs.len() as u32)
                .map(ExprId::new)
                .find(|&e| p.ast.exprs.get(e).kind() == ExprKind::UnresolvedLookupExpr)
                .expect("UnresolvedLookupExpr present");
            let mut s = crate::stream::Stream::new();
            // First write: populates `w.unit.expr.nodes` (back-ref memo), with reach OFF.
            crate::expr::child(&mut w, &mut s, target);
            // Now turn reach ON (fresh zeroed bitset) and write the same node into
            // the same stream: `expr.rs` MUST take the back-ref path AND mark `target`.
            w.reach = Some(ReachBits::new(p.ast.exprs.len()));
            let before = crate::walk::BACKREFS.with(std::cell::Cell::get);
            crate::expr::child(&mut w, &mut s, target);
            let after = crate::walk::BACKREFS.with(std::cell::Cell::get);
            assert!(after > before, "expected a back-reference on second write");
            assert!(
                w.reach.as_ref().expect("reach on").contains(target),
                "back-referenced expression must be recorded in ReachBits"
            );
        })
        .expect("snippet parses");
    }

    // Mutation 2 guard: every audited policy arm recognizes its corresponding ExprKind.
    #[test]
    fn audited_policy_covers_all_dependent_lookup_kinds() {
        let always = [
            ExprKind::UnresolvedLookupExpr,
            ExprKind::UnresolvedMemberExpr,
            ExprKind::DependentScopeDeclRefExpr,
            ExprKind::CXXDependentScopeMemberExpr,
            ExprKind::CXXUnresolvedConstructExpr,
            ExprKind::DependentCoawaitExpr,
            ExprKind::DesignatedInitExpr,
        ];
        for k in always {
            assert_eq!(audit_policy(k), AuditPolicy::Always, "{k:?} must be Always audited");
        }
        for k in [
            ExprKind::UnaryOperator,
            ExprKind::BinaryOperator,
            ExprKind::CompoundAssignOperator,
            ExprKind::CXXFoldExpr,
        ] {
            assert_eq!(
                audit_policy(k),
                AuditPolicy::WhenOperLookups,
                "{k:?} must be WhenOperLookups"
            );
        }
        assert_eq!(audit_policy(ExprKind::MemberExpr), AuditPolicy::WhenMemberOverload);
        assert_eq!(
            audit_policy(ExprKind::CXXPseudoDestructorExpr),
            AuditPolicy::WhenDependentPseudoDtor
        );
    }

    // Mutation 3 & Item 4/5 guard: a real unreached hole (redeclared partial
    // specialization whose definition's `requires` clause Kiln drops — For Kiln #2)
    // lands in `Class::Unaccounted`, fails `check_accounted()` naming exact `file:line:col`,
    // and with `reach_net: true` makes the unit indeterminate with `spelling/unreached`.
    #[test]
    fn unaccounted_hole_fails_closed_and_net_catches_it() {
        let src = r"
char f(int);
template <class T> struct P;
template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { int x; };
";
        parse_and(src, |input| {
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            let err = rep
                .check_accounted()
                .expect_err("Kiln-dropped partial-spec requires must fail closed");
            assert!(
                err.contains("main.cpp:5:"),
                "failure must name exact file:line:col of unreached node, got: {err}"
            );
            assert!(err.contains("UnresolvedLookupExpr"), "got: {err}");

            // With net OFF: P<T*> is determinate.
            let off = crate::digest(input, &opts(&rules, false));
            assert!(
                !off.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "net OFF must not emit spelling/unreached: {:?}",
                off.causes
            );

            // With net ON: P<T*> becomes indeterminate with spelling/unreached.
            let on = crate::digest(input, &opts(&rules, true));
            assert!(
                on.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "net ON must mark unit spelling/unreached: {:?}",
                on.causes
            );
        });
    }

    // Item 5: with Hole #1's fix (Rule 13) disabled, the net catches the hole
    // and marks `g` indeterminate with `spelling/unreached`, whereas net OFF does not.
    #[test]
    fn net_catches_hole_1_when_rule_13_disabled() {
        let src = r"
char f(int);
template <class T> auto g(T t) -> decltype(f(t));
long f(long);
template <class T> auto g(T t) -> decltype(f(t)) { return f(t); }
";
        parse_and(src, |input| {
            let rules = RuleTable::empty();
            // With Rule 13 active: accounted and no spelling/unreached even with net ON.
            let rep_fixed = audit(input, &opts(&rules, false));
            rep_fixed.check_accounted().expect("Rule 13 accounts for forward decl");
            let on_fixed = crate::digest(input, &opts(&rules, true));
            assert!(!on_fixed.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED));

            // With Rule 13 disabled: audit fails closed, net ON catches it, net OFF does not.
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
            let rep_hole = audit(input, &opts(&rules, false));
            let off_hole = crate::digest(input, &opts(&rules, false));
            let on_hole = crate::digest(input, &opts(&rules, true));
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));

            let err = rep_hole.check_accounted().expect_err("hole must fail closed");
            assert!(err.contains("main.cpp:3:"), "must name forward decl line 3: {err}");
            assert!(!off_hole.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED));
            assert!(
                on_hole.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "net ON must catch Hole #1 when Rule 13 is off: {:?}",
                on_hole.causes
            );
        });
    }

    // Mutation 4 guard (WP-041 G1): a non-template function whose body holds a
    // generic lambda is NOT templated on its declaration chain, yet its STREAM
    // IS templated. The net must check the stream predicate (`u.templated_stream`),
    // not `templated_decl_chain`, so an unreached dependent lookup inside the
    // generic lambda makes `k()` indeterminate `spelling/unreached` when net ON.
    #[test]
    fn net_uses_stream_predicate_for_generic_lambda_g1() {
        let src = r"
char f(int);
template <unsigned long N> struct Bq { enum class E { a }; };
void k() {
    auto lam = [](auto t) {
        using enum Bq<sizeof(sizeof(f(t)))>::E;
        (void)a;
    };
    lam(0);
}
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            // With `using enum` lost-form cause disabled, `k()` is determinate on its own
            // and `f(t)` inside `using enum Bq<sizeof(sizeof(f(t)))>::E` is unreached.
            crate::own_spelling::NO_LOST_FORM.with(|c| c.set(true));
            let off = crate::digest(input, &opts(&rules, false));
            let on = crate::digest(input, &opts(&rules, true));
            let rep = audit(input, &opts(&rules, false));
            crate::own_spelling::NO_LOST_FORM.with(|c| c.set(false));

            assert!(
                !off.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "net OFF must not emit spelling/unreached"
            );
            let unacc: Vec<_> = rep.unaccounted().collect();
            assert!(
                !unacc.is_empty(),
                "f(t) in using-enum inside generic lambda must be unaccounted"
            );
            assert!(
                unacc.iter().any(|n| n.unit_name.as_deref() == Some("k()") && n.unit_templated),
                "k() must have unit_templated == true via stream predicate: {unacc:?}"
            );
            let k_key =
                on.names.iter().find(|(_, n)| n == "k()").map(|(k, _)| *k).expect("k() unit");
            assert!(
                on.causes.iter().any(|(k, c)| *k == k_key && *c == SPELLING_UNREACHED),
                "net ON must mark k() spelling/unreached (G1 stream predicate): {:?}",
                on.causes
            );
            // Sibling non-templated unit `f(int)` must NOT be marked (unit-scoped via exact extent).
            let f_key =
                on.names.iter().find(|(_, n)| n == "f(int)").map(|(k, _)| *k).expect("f(int) unit");
            assert!(
                !on.causes.iter().any(|(k, c)| *k == f_key && *c == SPELLING_UNREACHED),
                "exact-extent net trigger on k() must not mark sibling f(int): {:?}",
                on.causes
            );
        });
    }

    // FR1 Item 1: Locator uses ONLY exact `decl_extents` (never a fallback span)
    // and any unowned `Unaccounted` node fails closed across the entire TU under
    // `reach_net: true` (never `continue` and never a wrong `equal`).
    #[test]
    fn locator_no_fallback_and_unowned_fails_closed_under_net() {
        let side_a = "\
char f(int);
template<class T> struct P;
template<class T> requires (sizeof(f(T())) == 1) struct P<T*>;
int k;
template<class T> requires (sizeof(f(T())) == 1) struct P<T*> { int x; };
";
        let side_b = "\
char f(int);
long f(long);
template<class T> struct P;
template<class T> requires (sizeof(f(T())) == 1) struct P<T*>;
int k;
template<class T> requires (sizeof(f(T())) == 1) struct P<T*> { int x; };
";
        let rules = RuleTable::empty();

        // 1. Without `decl_extents` (the exact case where the old fallback span
        //    swallowed P<T*>'s definition into `int k;` and hid it):
        for (label, src) in [("A", side_a), ("B", side_b)] {
            parse_and(src, |input| {
                let rep = audit(input, &opts(&rules, false));
                let unacc: Vec<_> = rep.unaccounted().collect();
                assert!(!unacc.is_empty(), "side {label}: P<T*> def requires must be Unaccounted");
                assert!(
                    unacc.iter().all(|n| n.unit_key.is_none()),
                    "side {label}: without decl_extents, owner must be None (never placed in k): {unacc:?}"
                );
                assert!(rep.unowned_unaccounted > 0, "side {label}: must count unowned");
                assert!(rep.tu_wide_net, "side {label}: must flag tu_wide_net");

                let on = crate::digest(input, &opts(&rules, true));
                let unowned_ctr = on
                    .counters
                    .iter()
                    .find(|c| c.name == "digest.reach.unowned_unaccounted")
                    .map_or(0, |c| c.value);
                let tu_wide_ctr = on
                    .counters
                    .iter()
                    .find(|c| c.name == "digest.reach.tu_wide_triggers")
                    .map_or(0, |c| c.value);
                assert!(unowned_ctr > 0, "side {label}: counter must record unowned unaccounted");
                assert_eq!(tu_wide_ctr, 1, "side {label}: must record TU-wide net trigger");
                // Every unit in the TU (including P<T*> and k) must fail closed.
                for (key, name) in &on.names {
                    assert!(
                        on.causes.iter().any(|(k, c)| k == key && *c == SPELLING_UNREACHED),
                        "side {label}: TU-wide fail-closed must mark unit {name:?}: {:?}",
                        on.causes
                    );
                }
            });
        }

        // 2. With exact `decl_extents`: P<T*>'s definition's requires must NEVER
        //    land in `k`, and with `reach_net: true` P<T*> fails closed (never wrong equal).
        for (label, src) in [("A", side_a), ("B", side_b)] {
            parse_and_tables(src, |input| {
                let rep = audit(input, &opts(&rules, false));
                let unacc: Vec<_> = rep.unaccounted().collect();
                assert!(
                    !unacc.is_empty(),
                    "side {label} (tables): P<T*> def requires must be Unaccounted"
                );
                assert!(
                    !unacc.iter().any(|n| n.unit_name.as_deref() == Some("k")),
                    "side {label} (tables): P<T*> def requires must NEVER land in k: {unacc:?}"
                );
                let on = crate::digest(input, &opts(&rules, true));
                let p_key = on
                    .names
                    .iter()
                    .find(|(_, n)| n.ends_with("P<type-parameter-0-0 *>"))
                    .map(|(k, _)| *k)
                    .expect("P<T*> unit");
                assert!(
                    on.causes.iter().any(|(k, c)| *k == p_key && *c == SPELLING_UNREACHED),
                    "side {label} (tables): net ON must mark P<T*> spelling/unreached: {:?}",
                    on.causes
                );
            });
        }
    }

    // FR1 Must-fix A: SemaResolvedLookup must NOT hide a live non-orphan lookup
    // whose only same-Loc reached resolved node lives in another unit / parent chain.
    #[test]
    fn must_fix_a_sema_resolved_lookup_does_not_hide_live_lookup() {
        let src = "\
char f(int);
template<class T> auto g(T t) -> decltype(f(t));
long f(long);
template<class T> auto g(T t) -> decltype(f(t)) { return f(t); }
int use() { return (int)g(1) + (int)g(2L); }
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
            let rep = audit(input, &opts(&rules, false));
            let on = crate::digest(input, &opts(&rules, true));
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));

            let fwd = rep
                .unreached
                .iter()
                .find(|n| n.line == 2 && n.kind == ExprKind::UnresolvedLookupExpr)
                .expect("forward-decl UnresolvedLookupExpr on line 2");
            assert!(
                fwd.same_loc_reached.contains(&ExprKind::DeclRefExpr),
                "repro precondition: instantiation must place reached DeclRefExpr at line 2: {fwd:?}"
            );
            assert_eq!(
                (fwd.class, fwd.construct),
                (Class::Unaccounted, Construct::Unaccounted),
                "live non-orphan forward-decl lookup must NOT hide as SemaResolvedLookup: {fwd:?}"
            );
            assert!(
                on.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "net ON must catch the hidden live lookup: {:?}",
                on.causes
            );
        });
    }

    // FR1 Must-fix B: PatternCopySameLoc must NOT classify an unreached pattern
    // node (smaller ExprId) as a copy of a reached instantiation copy (larger ExprId).
    #[test]
    fn must_fix_b_pattern_copy_same_loc_requires_larger_expr_id() {
        let src = "\
char f(int);
template<class T> struct S {
    template<class U> auto m(U u) -> decltype(f(u));
};
long f(long);
template<class T>
template<class U>
auto S<T>::m(U u) -> decltype(f(u)) { return f(u); }
S<int> s;
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
            let rep = audit(input, &opts(&rules, false));
            let on = crate::digest(input, &opts(&rules, true));
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));

            let pat = rep
                .unreached
                .iter()
                .find(|n| n.line == 3 && n.kind == ExprKind::UnresolvedLookupExpr)
                .expect("in-class pattern UnresolvedLookupExpr on line 3");
            assert!(
                pat.same_loc_reached.contains(&ExprKind::UnresolvedLookupExpr),
                "repro precondition: S<int>::m copy must be reached at line 3: {pat:?}"
            );
            assert_eq!(
                (pat.class, pat.construct),
                (Class::Unaccounted, Construct::Unaccounted),
                "pattern node (smaller ExprId) must NOT be classed as PatternCopySameLoc: {pat:?}"
            );
            assert!(
                on.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "net ON must mark S<T>::m spelling/unreached: {:?}",
                on.causes
            );
        });
    }

    // FR1 Must-fix C: lookup kinds NEVER land in NonDependentEvaluated (Kiln
    // lookup nodes carry ExprDeps(0)), and owner == None (UnitStatus::NoOwner)
    // maps to Unaccounted.
    #[test]
    fn must_fix_c_non_dependent_evaluated_drops_lookup_kinds_and_none_owner() {
        let lookup_kinds = [
            ExprKind::UnresolvedLookupExpr,
            ExprKind::UnresolvedMemberExpr,
            ExprKind::DependentScopeDeclRefExpr,
            ExprKind::CXXDependentScopeMemberExpr,
            ExprKind::MemberExpr,
            ExprKind::UnaryOperator,
            ExprKind::BinaryOperator,
            ExprKind::CompoundAssignOperator,
            ExprKind::CXXFoldExpr,
        ];
        for kind in lookup_kinds {
            let res = classify(&ClassifyInput {
                kind,
                deps: ExprDeps::NONE,
                discard: DiscardKind::Live,
                sema_resolved_lookup: false,
                pattern_copy_same_loc: false,
                same_loc_reached: &[],
                is_fold_copy: false,
                unit_state: UnitStatus::NonTemplated,
            });
            assert_eq!(
                res,
                (Class::Unaccounted, Construct::Unaccounted),
                "lookup kind {kind:?} with ExprDeps(0) must NEVER classify as NonDependentEvaluated"
            );
        }
        // Owner None -> UnitStatus::NoOwner must map to Unaccounted even for
        // non-lookup kinds with ExprDeps(0).
        for kind in [ExprKind::CXXUnresolvedConstructExpr, ExprKind::DesignatedInitExpr] {
            let no_owner = classify(&ClassifyInput {
                kind,
                deps: ExprDeps::NONE,
                discard: DiscardKind::Live,
                sema_resolved_lookup: false,
                pattern_copy_same_loc: false,
                same_loc_reached: &[],
                is_fold_copy: false,
                unit_state: UnitStatus::NoOwner,
            });
            assert_eq!(
                no_owner,
                (Class::Unaccounted, Construct::Unaccounted),
                "owner None must map {kind:?} to Unaccounted"
            );
            let owned_non_templ = classify(&ClassifyInput {
                kind,
                deps: ExprDeps::NONE,
                discard: DiscardKind::Live,
                sema_resolved_lookup: false,
                pattern_copy_same_loc: false,
                same_loc_reached: &[],
                is_fold_copy: false,
                unit_state: UnitStatus::NonTemplated,
            });
            assert_eq!(
                owned_non_templ,
                (Class::ReadElsewhere, Construct::NonDependentEvaluated),
                "owned non-templated non-lookup {kind:?} with ExprDeps(0) is NonDependentEvaluated"
            );
        }
        // End-to-end check: a non-lookup audited node (`DesignatedInitExpr` with
        // `ExprDeps(0)`) parsed WITHOUT `decl_extents` (`owner == None`) MUST map
        // to `UnitStatus::NoOwner` -> `Class::Unaccounted`, NEVER `NonDependentEvaluated`.
        let desig_src = "\
struct A { int x; };
template<class T> struct P;
template<class T> requires (sizeof(A{.x = 1}) == sizeof(A)) struct P<T*>;
template<class T> requires (sizeof(A{.x = 1}) == sizeof(A)) struct P<T*> { int y; };
";
        parse_and(desig_src, |input| {
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            let desig = rep
                .unreached
                .iter()
                .find(|n| n.kind == ExprKind::DesignatedInitExpr)
                .expect("unreached DesignatedInitExpr on P<T*> def requires");
            assert!(
                desig.deps.is_none(),
                "precondition: DesignatedInitExpr has ExprDeps(0): {desig:?}"
            );
            assert!(desig.unit_key.is_none(), "precondition: owner is None: {desig:?}");
            assert_eq!(
                (desig.class, desig.construct),
                (Class::Unaccounted, Construct::Unaccounted),
                "owner None must map DesignatedInitExpr(ExprDeps(0)) to Unaccounted: {desig:?}"
            );
        });
    }

    // FR1 Should-fix 3 (R10): apply_net checks `u.templated_stream`: a unit
    // with exact owner and `templated_stream == false` is NOT marked, while
    // `templated_stream == true` IS marked.
    #[test]
    fn r10_net_checks_templated_stream_predicate() {
        let src = "\
int f(int);
int non_templ() { return f(1); }
template<class T> int templ(T t) { return f(t); }
";
        let snippet = slip_kiln::snippet::Snippet {
            files: &[("main.cpp", src)],
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra::default();
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            let rules = RuleTable::empty();
            let o = opts(&rules, false);
            crate::walk::run_with_reach(&input, &o, |w, written_ref, output| {
                // Simulate a zeroed reach bitset where every audited node is
                // unreached (including `f(t)` inside `templ`, and an audited
                // node if any in `non_templ`), and verify `apply_net` respects
                // `templated_stream` strictly.
                let written = written_ref.to_vec();
                let name_map: HashMap<Digest, &str> =
                    output.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                let non_templ_idx = written
                    .iter()
                    .position(|u| name_map.get(&u.key).copied() == Some("non_templ()"))
                    .expect("non_templ() unit");
                let templ_idx = written
                    .iter()
                    .position(|u| {
                        name_map.get(&u.key).is_some_and(|n| n.contains("templ(type-parameter"))
                    })
                    .expect("templ unit");
                assert!(!written[non_templ_idx].templated_stream);
                assert!(written[templ_idx].templated_stream);

                // Flip `templ`'s `templated_stream` off -> apply_net must NOT mark it.
                let mut w_zero_reach_off = written.clone();
                w_zero_reach_off[templ_idx].templated_stream = false;
                let saved_reach = w.reach.replace(ReachBits::new(w.ast.exprs.len()));
                let nc_off = apply_net(w, &mut w_zero_reach_off);
                assert_eq!(
                    w_zero_reach_off[templ_idx].cause, None,
                    "apply_net must skip unit when templated_stream == false"
                );
                assert_eq!(nc_off.unit_triggers, 0);

                // With `templated_stream == true` -> apply_net MUST mark `templ`
                // and MUST NOT mark `non_templ`.
                let mut w_zero_reach_on = written;
                let nc_on = apply_net(w, &mut w_zero_reach_on);
                w.reach = saved_reach;
                assert_eq!(
                    w_zero_reach_on[templ_idx].cause,
                    Some(SPELLING_UNREACHED),
                    "apply_net must mark unit when templated_stream == true"
                );
                assert!(nc_on.unit_triggers >= 1);
                assert_eq!(
                    w_zero_reach_on[non_templ_idx].cause, None,
                    "non_templ() must remain unmarked when templated_stream == false"
                );
            });
        })
        .expect("snippet parses");
    }

    // FR1 Should-fix 3 (R11): CXXPseudoDestructorExpr auditing covers dependent
    // pseudo-destructors and excludes plain non-dependent ones.
    #[test]
    fn r11_pseudo_destructor_auditing() {
        let src = "\
using I = int;
void plain(int* p) { p->~I(); }
template<class T> void dep(T* p) { p->~T(); }
template<class T> void qdep(typename T::I* p) { p->T::I::~I(); }
";
        parse_and_tables(src, |input| {
            let ast = input.ast;
            let pdtors: Vec<(u32, ExprId, bool)> = (1..=ast.exprs.len() as u32)
                .map(ExprId::new)
                .filter(|&e| ast.exprs.get(e).kind() == ExprKind::CXXPseudoDestructorExpr)
                .map(|e| {
                    let line = input.sm.line_col(ast.exprs.get(e).loc()).map_or(0, |lc| lc.line);
                    (line, e, is_audited(ast, e))
                })
                .collect();
            assert!(
                pdtors.iter().any(|&(line, _, aud)| line == 2 && !aud),
                "non-dependent pseudo-destructor on line 2 must NOT be audited: {pdtors:?}"
            );
            assert!(
                pdtors.iter().any(|&(line, _, aud)| line == 3 && aud),
                "dependent pseudo-destructor on line 3 MUST be audited: {pdtors:?}"
            );
            assert!(
                pdtors.iter().any(|&(line, _, aud)| line == 4 && aud),
                "qualified dependent pseudo-destructor on line 4 MUST be audited: {pdtors:?}"
            );
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted().expect("all audited pseudo-destructors reached");
        });
    }

    // FR1 Should-fix 3 (R12): FoldExpansionCopy must verify `oper_set` equality
    // (and `op_aux` equality), not span alone.
    #[test]
    fn r12_fold_oper_set_check() {
        let src = "\
struct X {};
template<class... Ts> using F1 = decltype((Ts() + ...));
X operator+(X, X);
template<class... Ts> using F2 = decltype((Ts() + ...));
template<class A, class B> struct Use {
    using T1 = F1<A, B>;
    using T2 = F2<A, B>;
};
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            let w = Walk::new(input, &rules);
            let ast = w.ast;
            let folds: Vec<(ExprId, OperSetId)> = (1..=ast.exprs.len() as u32)
                .map(ExprId::new)
                .filter(|&e| ast.exprs.get(e).kind() == ExprKind::CXXFoldExpr)
                .filter_map(|e| ast.templates.oper_lookups.set_of(e).map(|s| (e, s)))
                .collect();
            assert!(folds.len() >= 2, "expected two folds with oper_lookups: {folds:?}");
            let (f1_expr, set1) = folds[0];
            let (_, set2) = folds
                .iter()
                .copied()
                .find(|&(_, s)| s != set1)
                .expect("folds before/after operator+ must have distinct OperSetIds");

            let bin = (1..=ast.exprs.len() as u32)
                .map(ExprId::new)
                .find(|&e| {
                    ast.exprs.get(e).kind() == ExprKind::BinaryOperator
                        && ast.templates.oper_lookups.set_of(e) == Some(set1)
                })
                .expect("expanded BinaryOperator with set1");
            let bin_node = ast.exprs.get(bin);
            let f1_node = ast.exprs.get(f1_expr);
            let (file, lo) = w.sm.offset_of(w.sm.expansion_loc(f1_node.loc())).expect("fold lo");
            let (_, hi) =
                w.sm.offset_of(w.sm.expansion_loc(ast.exprs.end_loc(f1_expr).expect("fold end")))
                    .expect("fold hi");

            let matching = ReachedFold { file, lo, hi, op_aux: f1_node.aux(), oper_set: set1 };
            let wrong_set = ReachedFold { file, lo, hi, op_aux: f1_node.aux(), oper_set: set2 };
            let wrong_op =
                ReachedFold { file, lo, hi, op_aux: f1_node.aux().wrapping_add(1), oper_set: set1 };

            assert!(
                is_fold_expansion_copy(&w, bin, bin_node.aux(), bin_node.loc(), &[matching]),
                "matching fold (span + op_aux + oper_set) must match"
            );
            assert!(
                !is_fold_expansion_copy(&w, bin, bin_node.aux(), bin_node.loc(), &[wrong_set]),
                "mismatched OperSetId must NOT classify as FoldExpansionCopy"
            );
            assert!(
                !is_fold_expansion_copy(&w, bin, bin_node.aux(), bin_node.loc(), &[wrong_op]),
                "mismatched op_aux must NOT classify as FoldExpansionCopy"
            );
        });
    }

    // FR1 Should-fix 3 (R13): `has_recovery_parent` accounts for an audited
    // node carrying `ExprDeps(0)` (no ERROR bit of its own) under a `RecoveryExpr`.
    #[test]
    fn r13_recovery_parent_accounts_error_node() {
        let src = "\
int f(int);
template<class T> void g(T t) { f(t) + undeclared_xyz; }
";
        let snippet = slip_kiln::snippet::Snippet {
            files: &[("main.cpp", src)],
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse(&snippet, |p| {
            assert!(p.errors > 0, "expected parse error for undeclared_xyz");
            let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            let rules = RuleTable::empty();
            // Parsed without decl_extents so owner is None (ruling out
            // UnitAlreadyIndeterminate): only `has_recovery_parent` can account for `f`.
            let rep = audit(&input, &opts(&rules, false));
            let f_node = rep
                .unreached
                .iter()
                .find(|n| n.kind == ExprKind::UnresolvedLookupExpr)
                .expect("unreached UnresolvedLookupExpr for f under RecoveryExpr");
            assert!(
                !f_node.has_error_dep,
                "precondition: UnresolvedLookupExpr carries no ExprDeps::ERROR of its own: {f_node:?}"
            );
            assert!(f_node.unit_key.is_none(), "precondition: owner is None: {f_node:?}");
            assert_eq!(
                (f_node.class, f_node.construct),
                (Class::NotPartOfProgram, Construct::ErrorRecovery),
                "has_recovery_parent must classify f as ErrorRecovery: {f_node:?}"
            );
        })
        .expect("snippet parses with errors");
    }

    // FR1 Should-fix 1 (`w.dropped` guards at own_spelling.rs:495 & :1760)
    // and Should-fix 4 (`own_spelling::node` marks reached ONLY after facts are
    // written, never for `full()` kinds).
    #[test]
    fn should_fix_dropped_guards_and_node_marks_after_facts() {
        // 1. `own_spelling.rs:495` (`alias_due` `w.dropped` guard):
        //    probing `alias_due` while walking `u(R<T>)` must NOT mark `f` inside `R`.
        let alias_src = "\
int f(int);
template<class T> using R = decltype(f(T()));
template<class T> void u(R<T> r);
";
        parse_and_tables(alias_src, |input| {
            let rules = RuleTable::empty();
            let mut w = Walk::new(input, &rules);
            w.reach = Some(ReachBits::new(w.ast.exprs.len()));
            let u_fn = crate::decl_func::tests::named(
                &w,
                "u",
                slip_kiln::kiln::ast::decl::DeclKind::Function,
            )[0];
            let u_ty = w.ast.decls.get(u_fn).ty().expect("u type");
            let ule = (1..=w.ast.exprs.len() as u32)
                .map(ExprId::new)
                .find(|&e| w.ast.exprs.get(e).kind() == ExprKind::UnresolvedLookupExpr)
                .expect("UnresolvedLookupExpr for f inside R");
            let mut s = crate::stream::Stream::new();
            crate::own_spelling::left_out_of_type(&mut w, &mut s, u_ty, None);
            assert!(w.unit.facts_due, "u(R<T>) must list Fact::Alias(R)");
            assert!(
                !w.reach.as_ref().expect("reach on").contains(ule),
                "alias_due scratch probe (own_spelling.rs:495) must NOT mark R's expression reached"
            );
        });

        // 2. `own_spelling.rs:1760` (`full` `w.dropped` guard) AND Should-fix 4
        //    (`own_spelling::node` must NOT mark `full()` kinds as reached):
        let full_src = "\
int f(int);
template<class T> void g(T, char(*)[sizeof([] { return f(T()); }())]);
";
        parse_and_tables(full_src, |input| {
            let rules = RuleTable::empty();
            let mut w = Walk::new(input, &rules);
            w.reach = Some(ReachBits::new(w.ast.exprs.len()));
            let lam = (1..=w.ast.exprs.len() as u32)
                .map(ExprId::new)
                .find(|&e| w.ast.exprs.get(e).kind() == ExprKind::LambdaExpr)
                .expect("LambdaExpr present");
            let inner_ule = (1..=w.ast.exprs.len() as u32)
                .map(ExprId::new)
                .find(|&e| w.ast.exprs.get(e).kind() == ExprKind::UnresolvedLookupExpr)
                .expect("inner UnresolvedLookupExpr for f");
            let mut s = crate::stream::Stream::new();
            crate::own_spelling::left_out_of_expr(&mut w, &mut s, lam, false);
            let reach = w.reach.as_ref().expect("reach on");
            assert!(
                !reach.contains(lam),
                "own_spelling::node must NOT mark full() kind LambdaExpr as reached"
            );
            assert!(
                !reach.contains(inner_ule),
                "full() scratch profile_expr (own_spelling.rs:1760) must NOT mark inner f reached"
            );

            // Contrast: a direct non-`full()` lookup expression IS marked reached
            // once own_spelling::node writes its Fact::Found.
            crate::own_spelling::left_out_of_expr(&mut w, &mut s, inner_ule, false);
            assert!(
                w.reach.as_ref().expect("reach on").contains(inner_ule),
                "own_spelling::node must mark UnresolvedLookupExpr reached after writing Fact::Found"
            );
        });
    }

    // Class coverage: FoldExpansionCopy is accounted cleanly and fails closed if
    // a BinaryOperator with oper_lookups has no enclosing reached CXXFoldExpr.
    #[test]
    fn fold_expansion_copy_accounted() {
        let src = r"
template <class T> struct Prom { using type = T; };
template <class... Ts> using PromT = decltype((typename Prom<Ts>::type(0) + ...));
template <class A, class B> struct P2 { using type = PromT<A, B>; };
template <class A, class B, class C> struct P3 { using type = PromT<A, B, C>; };
";
        parse_and(src, |input| {
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted().expect("fold expansion copies must be accounted");
            assert!(
                rep.unreached.iter().any(|n| n.construct == Construct::FoldExpansionCopy),
                "expected FoldExpansionCopy in unreached: {:?}",
                rep.unreached
            );
        });
    }

    // Class coverage: every accounted Class (ReadElsewhere, NotPartOfProgram,
    // InstantiationCopy) and Unaccounted is exercised by a dedicated source.
    #[test]
    fn every_verdict_class_is_reached() {
        // 1. ReadElsewhere (SemaResolvedLookup): sema replaces an UnresolvedLookupExpr
        //    with a resolved DeclRefExpr at the exact same Loc.
        let read_elsewhere_src = r"
int f(int);
int g(int x) { return f(x); }
";
        parse_and(read_elsewhere_src, |input| {
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted().expect("read_elsewhere must be accounted");
            assert!(
                rep.unreached.iter().any(|n| {
                    n.class == Class::ReadElsewhere && n.construct == Construct::SemaResolvedLookup
                }),
                "expected SemaResolvedLookup: {:?}",
                rep.unreached
            );
        });

        // 2. ReadElsewhere (UnitAlreadyIndeterminate): a templated unit already
        //    indeterminate via WP-041 (`spelling/using-enum`) accounts for its
        //    dropped qualifier's expression.
        let indet_src = r"
int f(int);
template <unsigned long N> struct Bq { enum class E { a }; };
template <class T> void h(T t) {
    using enum Bq<sizeof(sizeof(f(t)))>::E;
    (void)a;
}
";
        parse_and_tables(indet_src, |input| {
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted().expect("already-indeterminate unit must be accounted");
            assert!(
                rep.unreached.iter().any(|n| {
                    n.class == Class::ReadElsewhere
                        && n.construct == Construct::UnitAlreadyIndeterminate
                }),
                "expected UnitAlreadyIndeterminate: {:?}",
                rep.unreached
            );
        });

        // 3. InstantiationCopy (PatternCopySameLoc): alias template substitution
        //    duplicates the pattern's UnresolvedLookupExpr at the same Loc.
        let copy_src = r"
int f(int);
template <class T> using R = decltype(f(T()));
template <class U> R<U> h(U u);
";
        parse_and(copy_src, |input| {
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted().expect("pattern copy must be accounted");
            assert!(
                rep.unreached.iter().any(|n| {
                    n.class == Class::InstantiationCopy
                        && n.construct == Construct::PatternCopySameLoc
                }),
                "expected PatternCopySameLoc: {:?}",
                rep.unreached
            );
        });

        // 4. NotPartOfProgram (ErrorRecovery): a failed satisfaction / invalid
        //    expression with `ExprDeps::ERROR` is classified NotPartOfProgram.
        let err_src = r"
template <class T> concept HasFoo = requires(T t) { t.foo(); };
struct Empty {};
static_assert(!HasFoo<Empty>);
";
        // Also test direct classification invariant for ErrorRecovery & FailedSubstitution.
        let (cls_err, c_err) = classify(&ClassifyInput {
            kind: ExprKind::UnresolvedLookupExpr,
            deps: ExprDeps::ERROR,
            discard: DiscardKind::ErrorRecovery,
            sema_resolved_lookup: false,
            pattern_copy_same_loc: false,
            same_loc_reached: &[],
            is_fold_copy: false,
            unit_state: UnitStatus::Templated,
        });
        assert_eq!((cls_err, c_err), (Class::NotPartOfProgram, Construct::ErrorRecovery));
        let (cls_sub, c_sub) = classify(&ClassifyInput {
            kind: ExprKind::UnresolvedLookupExpr,
            deps: ExprDeps::INSTANTIATION,
            discard: DiscardKind::FailedSubstitution,
            sema_resolved_lookup: false,
            pattern_copy_same_loc: false,
            same_loc_reached: &[],
            is_fold_copy: false,
            unit_state: UnitStatus::Templated,
        });
        assert_eq!((cls_sub, c_sub), (Class::NotPartOfProgram, Construct::FailedSubstitution));
        parse_and(err_src, |input| {
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted().expect("concept check must be accounted");
        });
    }

    // Mutation guard: classify must NOT conflate different ExprKinds at the same Loc
    // or non-matching constructs into PatternCopySameLoc / ReadElsewhere.
    #[test]
    fn classify_fails_closed_on_mismatched_kind_at_same_loc() {
        let (cls, c) = classify(&ClassifyInput {
            kind: ExprKind::BinaryOperator,
            deps: ExprDeps::INSTANTIATION,
            discard: DiscardKind::Live,
            sema_resolved_lookup: false,
            pattern_copy_same_loc: false,
            same_loc_reached: &[ExprKind::DeclRefExpr],
            is_fold_copy: false,
            unit_state: UnitStatus::Templated,
        });
        assert_eq!((cls, c), (Class::Unaccounted, Construct::Unaccounted));

        let (cls2, c2) = classify(&ClassifyInput {
            kind: ExprKind::UnresolvedLookupExpr,
            deps: ExprDeps::INSTANTIATION,
            discard: DiscardKind::Live,
            sema_resolved_lookup: false,
            pattern_copy_same_loc: false,
            same_loc_reached: &[ExprKind::BinaryOperator],
            is_fold_copy: false,
            unit_state: UnitStatus::Templated,
        });
        assert_eq!((cls2, c2), (Class::Unaccounted, Construct::Unaccounted));

        // Dependent expression even when unit_templated is false must still fail closed.
        let (cls3, c3) = classify(&ClassifyInput {
            kind: ExprKind::UnresolvedLookupExpr,
            deps: ExprDeps::INSTANTIATION,
            discard: DiscardKind::Live,
            sema_resolved_lookup: false,
            pattern_copy_same_loc: false,
            same_loc_reached: &[],
            is_fold_copy: false,
            unit_state: UnitStatus::NonTemplated,
        });
        assert_eq!((cls3, c3), (Class::Unaccounted, Construct::Unaccounted));
    }
}
