//! The reach record, reach audit, and reach net (`spec/digest.md`, WP-122):
//! every dependent-lookup / dependent-name expression node Kiln built in
//! `Ast::exprs` is either reached by the walk or accounted for by an explicit
//! class; anything in no class fails closed.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};

use slip_kiln::kiln::ast::decl::{CtorInitKind, DeclFlags, DeclKind, FriendKind};
use slip_kiln::kiln::ast::expr::{ExprDeps, ExprFlags, ExprKind, GenericControl, TypeidOperand};
use slip_kiln::kiln::ast::friend_form::{FriendFormAnswer, FriendFormKind};
use slip_kiln::kiln::ast::oper_lookup::OperSetId;
use slip_kiln::kiln::ast::stmt::{CaseData, IfData, LoopData, StmtKind, SwitchData};
use slip_kiln::kiln::ast::templates::{PatternMemInitArgs, PatternMemInitId, Requirement};
use slip_kiln::kiln::ast::types::{ArgView, ExprOperand};
use slip_kiln::kiln::ast::{
    AnnId, ArgListId, Ast, DeclId, ExprId, LambdaId, ListId, NnsId, QualType, StmtId,
    TemplateParamListId, TypeId,
};
use slip_kiln::kiln::source::{Loc, Span};
use slip_model::Digest;

use crate::demand::Property;
use crate::operands::{Slot, arg_slots, nns_slots, slots};
use crate::units::Written;
use crate::walk::Walk;
use crate::{Cause, Input, Options, Output};

/// The cause applied by the reach net (`Options::reach_net`, WP-122 item 5)
/// when a templated unit's extent holds an unreached audited expression node
/// in no accounted class.
pub const SPELLING_UNREACHED: Cause = Cause::Unaccounted("spelling/unreached");

/// The cause the reach net applies to every unit of a translation unit
/// parsed without `decl_extents` (WP-122 FR3 SF4): with no extents no node
/// can be placed in a unit, so the net cannot tell an accounted unit from
/// one that is not and refuses them all, under a cause of its own so a
/// caller that forgot `ParseOptions::decl_extents` sees why.
pub const REACH_NO_EXTENTS: Cause = Cause::Unaccounted("reach/no-extents");

/// The cause the reach net applies to every unit when the unit locator is
/// broken (WP-122 FR4 SF5): some declaration's extent could not be recorded
/// (`record_locator_span` returned `false`: an end with no file position,
/// an include chain deeper than `MAX_INCLUDE_DEPTH`, no common inclusion,
/// ends out of order), so no node is placed in a unit, and an unaccounted
/// node refuses the translation unit under this cause, not under the
/// generic [`SPELLING_UNREACHED`]. The outward search giving up at
/// `MAX_INCLUDE_DEPTH` for a node breaks it the same way. A broken locator
/// places no node, so every node it would have accounted through its owner
/// (with Rule 13 on, an orphan lookup charged to its owning unit) is
/// unaccounted: in a real translation unit a broken locator refuses the
/// whole TU, Rule 13 or not. It refuses nothing only when every node is
/// accounted without an owner.
pub const REACH_LOCATOR_BROKEN: Cause = Cause::Unaccounted("reach/locator-broken");

/// The deepest include chain the reach locator follows (WP-122 FR4 N2): the
/// pieces of an extent split across inclusions ([`include_chain`]) and the
/// outward search from a node's inclusion through each `#include` line
/// (`UnitLocator::locate_rows`) use the one bound, so a node the pieces can
/// cover is never lost to a shorter search.
const MAX_INCLUDE_DEPTH: usize = 64;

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
    /// Site-9 entries the walk wrote (`operands::write_row`, WP-156 L3/L4):
    /// the written name's location (`name_lo`; FR4 N3) and the
    /// entity of the unit whose operands hold the row (`None` for the
    /// translation unit's `<order>`). Sorted and deduplicated by
    /// [`ReachBits::seal`]. A lookup Kiln keeps no expression for (a dead
    /// orphan, owned by nothing) is accounted only through one of these
    /// (WP-122 FR3, MF2).
    site9: Vec<(Loc, Option<DeclId>)>,
}

impl ReachBits {
    /// Allocates a zeroed bitset covering `1..=expr_count`.
    pub(crate) fn new(expr_count: usize) -> Self {
        let words = (expr_count + 1).div_ceil(64);
        Self { words: vec![0; words], len: expr_count, site9: Vec::new() }
    }

    /// Records that a site-9 entry named at `lo` was written into the
    /// operands of `unit`'s unit (WP-122 FR3, MF2).
    pub(crate) fn mark_site9(&mut self, lo: Loc, unit: Option<DeclId>) {
        self.site9.push((lo, unit));
    }

    /// Sorts and deduplicates the site-9 record (after the walk).
    pub(crate) fn seal(&mut self) {
        self.site9.sort_unstable_by_key(|&(l, u)| (l.to_raw(), u.map_or(0, DeclId::index)));
        self.site9.dedup();
    }

    /// Whether a site-9 entry named at `lo` was written into `unit`'s
    /// operands. Call after [`ReachBits::seal`].
    pub(crate) fn site9_written(&self, lo: Loc, unit: Option<DeclId>) -> bool {
        self.site9
            .binary_search_by_key(&(lo.to_raw(), unit.map_or(0, DeclId::index)), |&(l, u)| {
                (l.to_raw(), u.map_or(0, DeclId::index))
            })
            .is_ok()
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

    /// Heap bytes occupied by the site-9 record.
    pub fn site9_byte_len(&self) -> usize {
        self.site9.capacity() * size_of::<(Loc, Option<DeclId>)>()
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
    /// Reflection: what it designates is in the stream; a dependent name in one
    /// is unsupported, and its expression is audited as its own node.
    Reflection,
    /// Splice or error-recovery node: unsupported/error when reached
    /// (`Cause::Unsupported` / `Cause::Error`); `RecoveryExpr` is not part of a
    /// valid program.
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

        // ---- Not audited: reflection ----
        K::CXXReflectExpr => P::NotAudited(R::Reflection),

        // ---- Not audited: splice, error recovery ----
        K::CXXSpliceExpr | K::RecoveryExpr => P::NotAudited(R::UnsupportedOrError),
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
    /// Whether the unit locator is broken (an extent could not be recorded;
    /// WP-122 FR4 SF5): no node is placed in a unit, and the net's TU-wide
    /// refusal carries [`REACH_LOCATOR_BROKEN`].
    pub locator_broken: bool,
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
        let mut reach = w.reach.take().unwrap_or_else(|| ReachBits::new(w.ast.exprs.len()));
        reach.seal();
        let unit_names: HashMap<Digest, &str> =
            output.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
        let (total_audited, raw, locator_broken) = collect_unreached_raw(w, written, &reach);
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
        AuditReport {
            output,
            reach,
            total_audited,
            unreached,
            unowned_unaccounted,
            tu_wide_net,
            locator_broken,
        }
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
    /// `1` if the TU-wide refusal was for a broken locator
    /// ([`REACH_LOCATOR_BROKEN`], WP-122 FR4 SF5), else `0`.
    pub locator_broken: u64,
}

/// Applies the reach net to `written` (`Options::reach_net`, WP-122 item 5,
/// FR2 M3):
///
/// - Any unit (templated **or** non-templated) whose exact `decl_extents` holds
///   an unreached audited node in [`Class::Unaccounted`] becomes indeterminate
///   with [`SPELLING_UNREACHED`].
/// - Any `Class::Unaccounted` node with **no** exact `decl_extents` owner
///   (`None`, including when the locator skipped its exact owner) fails closed
///   for the whole TU: every unit in `written` gets [`SPELLING_UNREACHED`]
///   (never `continue`); when the locator is broken (no node could be
///   placed, FR4 SF5) the cause is [`REACH_LOCATOR_BROKEN`] instead.
/// - With no `decl_extents` (the parse did not record them) every unit gets
///   [`REACH_NO_EXTENTS`] and the nodes are not looked at (FR3 SF4).
pub(crate) fn apply_net(w: &Walk<'_>, written: &mut [Written]) -> NetCounts {
    let mut counts = NetCounts::default();
    let Some(reach) = w.reach.as_ref() else { return counts };
    if !w.ast.decl_extents.is_on() {
        counts.tu_wide_triggers = 1;
        for u in written.iter_mut() {
            u.add_cause(REACH_NO_EXTENTS);
        }
        return counts;
    }
    let (_, raw, locator_broken) = collect_unreached_raw(w, written, reach);
    let mut tu_wide = false;
    for r in raw {
        if r.class != Class::Unaccounted {
            continue;
        }
        if let Some(unit_idx) = r.unit_idx {
            for &idx in std::iter::once(&unit_idx).chain(&r.tied_units) {
                let u = &mut written[idx];
                u.add_cause(SPELLING_UNREACHED);
            }
            counts.unit_triggers += 1;
        } else {
            counts.unowned_unaccounted += 1;
            tu_wide = true;
        }
    }
    if tu_wide {
        counts.tu_wide_triggers = 1;
        let cause = if locator_broken {
            counts.locator_broken = 1;
            REACH_LOCATOR_BROKEN
        } else {
            SPELLING_UNREACHED
        };
        for u in written.iter_mut() {
            u.add_cause(cause);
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
    /// The other units whose row at the node is as tight as `unit_idx`'s
    /// (the shared part of a declaration of several entities); filled only
    /// for an unaccounted node, and refused with it.
    tied_units: Vec<usize>,
    unit_key: Option<Digest>,
    unit_indeterminate: bool,
    unit_templated: bool,
    parent_summary: String,
    same_loc_reached: Vec<ExprKind>,
    has_error_dep: bool,
}

/// Reached `CXXFoldExpr` span record for [`Construct::FoldExpansionCopy`].
struct ReachedFold {
    /// The inclusion ([`inclusion_pos`]) holding the fold.
    file: u32,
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
            && let Some((f1, lo)) = inclusion_pos(w.sm, loc)
            && let Some(end) = ast.exprs.end_loc(e)
            && let Some((f2, hi)) = inclusion_pos(w.sm, end)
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
///
/// FR2 M2: every replacement node must satisfy [`SemaLookupCtx::same_exact_owner`]
/// so instantiation copies at the same raw `Loc` are rejected.
fn is_sema_replaced_wrapper(
    ctx: &SemaLookupCtx<'_>,
    e: ExprId,
    e_chain: &[ExprId],
    same_loc_nodes: &[(ExprId, ExprKind)],
    owner: Option<(DeclId, usize)>,
) -> bool {
    if e_chain.is_empty() {
        return false;
    }
    let ast = ctx.w.ast;
    // Case 1: only unreached `ParenExpr`s up to an orphan root (no `CallExpr`
    // or other expression parent).
    if e_chain
        .iter()
        .all(|&p| !ctx.reach.contains(p) && ast.exprs.get(p).kind() == ExprKind::ParenExpr)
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
                && ctx.same_exact_owner(r_id, owner)
        });
    }
    // Case 2: `[UnaryOperator(AddrOf)]` (with optional inner `ParenExpr`s),
    // all unreached, where sema built a reached `UnaryOperator(AddrOf)` at the
    // exact same `&` token wrapping a reached replacement at `e`'s `Loc`.
    let (&top, inner) = e_chain.split_last().expect("non-empty");
    if !ctx.reach.contains(top)
        && ast.exprs.get(top).kind() == ExprKind::UnaryOperator
        && ast.exprs.unary_op(top) == slip_kiln::kiln::ast::expr::UnaryOp::AddrOf
        && inner
            .iter()
            .all(|&p| !ctx.reach.contains(p) && ast.exprs.get(p).kind() == ExprKind::ParenExpr)
    {
        let top_loc = ast.exprs.get(top).loc();
        let has_reached_addr_of = ctx.reached_at_loc.get(&top_loc).is_some_and(|nodes| {
            nodes.iter().any(|&(rp, rk)| {
                rk == ExprKind::UnaryOperator
                    && ast.exprs.unary_op(rp) == slip_kiln::kiln::ast::expr::UnaryOp::AddrOf
                    && rp.index() > top.index()
                    && ctx.same_exact_owner(rp, owner)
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
                    && ctx.same_exact_owner(r_id, owner)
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

/// Exact AST expression-to-owning-`DeclId` map (WP-122 FR2 M2).
///
/// Walks every declaration in `Ast::decls` (its direct expression fields,
/// written types via `operands::slots`, template heads/arguments, and function
/// body statements) to record the exact `DeclId`(s) that own each `ExprId`.
/// Because instantiation copies live on their own instantiated `DeclId`
/// (`made_by_instantiation == true`), this distinguishes same-`Loc` sema
/// replacements inside the owning declaration from instantiation copies in
/// another declaration without location heuristics.
struct ExprOwnerMap {
    first: Vec<Option<DeclId>>,
    extra: HashMap<ExprId, Vec<DeclId>>,
}

impl ExprOwnerMap {
    fn build(ast: &Ast) -> Self {
        let mut map = Self { first: vec![None; ast.exprs.len() + 1], extra: HashMap::new() };
        for d in ast.decls.ids() {
            map.index_decl(ast, d);
        }
        map
    }

    fn record(&mut self, e: ExprId, d: DeclId) -> bool {
        let idx = e.index() as usize;
        let Some(slot) = self.first.get_mut(idx) else {
            return false;
        };
        match *slot {
            None => {
                *slot = Some(d);
                true
            }
            Some(prev) if prev == d => false,
            Some(_) => {
                let v = self.extra.entry(e).or_default();
                if v.contains(&d) {
                    false
                } else {
                    v.push(d);
                    true
                }
            }
        }
    }

    fn owners(&self, e: ExprId) -> impl Iterator<Item = DeclId> + '_ {
        let first = self.first.get(e.index() as usize).and_then(|&o| o).into_iter();
        let rest = self.extra.get(&e).into_iter().flat_map(|v| v.iter().copied());
        first.chain(rest)
    }

    fn is_unowned(&self, e: ExprId) -> bool {
        self.first.get(e.index() as usize).is_none_or(Option::is_none)
    }

    fn walk_attr_list(&mut self, ast: &Ast, d: DeclId, l: ListId) {
        let mut exprs = Vec::new();
        let mut types = Vec::new();
        crate::attrs::attr_list_exprs_types(ast, l, &mut |e| exprs.push(e), &mut |q| types.push(q));
        for e in exprs {
            self.walk_expr(ast, d, e);
        }
        for q in types {
            self.walk_type(ast, d, q, 0);
        }
    }

    fn walk_annots(&mut self, ast: &Ast, d: DeclId, l: ListId) {
        if l.index() as usize > ast.lists.count() + 1 {
            return;
        }
        for &raw in ast.lists.get(l) {
            let Some(aid) = AnnId::try_new(raw).filter(|_| raw as usize <= ast.annots.len()) else {
                continue;
            };
            let ann = *ast.annots.get(aid);
            self.walk_type(ast, d, ann.written_type, 0);
            self.walk_expr(ast, d, ann.expr);
        }
    }

    fn index_decl(&mut self, ast: &Ast, d: DeclId) {
        let n = *ast.decls.get(d);
        if let Some(q) = n.ty() {
            self.walk_type(ast, d, q, 0);
        }
        if let Some(td) = ast.decls.typedef(d) {
            self.walk_type(ast, d, td.underlying, 0);
        }
        self.walk_attr_list(ast, d, ast.attrs.of_decl(d));
        self.walk_annots(ast, d, ast.annots.of_decl(d));
        if let Some(v) = ast.decls.var(d)
            && let Some(init) = v.init
        {
            self.walk_expr(ast, d, init);
        }
        if let Some(f) = ast.decls.field(d) {
            if let Some(bw) = f.bit_width {
                self.walk_expr(ast, d, bw);
            }
            if let Some(init) = f.init {
                self.walk_expr(ast, d, init);
            }
        }
        if let Some(ec) = ast.decls.enumerator(d)
            && let Some(init) = ec.init
        {
            self.walk_expr(ast, d, init);
        }
        if let Some(p) = ast.decls.param(d) {
            if let Some(ot) = p.original_ty {
                self.walk_type(ast, d, ot, 0);
            }
            if let Some(def) = p.default_arg {
                self.walk_expr(ast, d, def);
            }
        }
        match n.kind() {
            DeclKind::StaticAssert | DeclKind::ConstevalBlock => {
                if let Some(sa) = ast.decls.static_assert(d) {
                    self.walk_expr(ast, d, sa.cond);
                    if let Some(msg) = sa.message {
                        self.walk_expr(ast, d, msg);
                    }
                }
            }
            DeclKind::FileScopeAsm => {
                if let Some(s) = ast.file_scope_asm_string(d) {
                    self.walk_expr(ast, d, s);
                }
            }
            DeclKind::Enum => {
                if let Some(en) = ast.decls.enumeration(d)
                    && let Some(q) = en.int_type
                {
                    self.walk_type(ast, d, q, 0);
                }
            }
            DeclKind::CXXRecord
            | DeclKind::ClassTemplateSpecialization
            | DeclKind::ClassTemplatePartialSpecialization => {
                let bases: Vec<QualType> = ast.decls.bases(d, &ast.lists).map(|b| b.ty).collect();
                for b in bases {
                    self.walk_type(ast, d, b, 0);
                }
            }
            DeclKind::Using
            | DeclKind::UnresolvedUsingValue
            | DeclKind::UnresolvedUsingTypename => {
                if let Some(q) = ast.using_qualifier(d) {
                    self.walk_nns(ast, d, q, 0);
                }
            }
            _ => {}
        }
        if let Some(fn_data) = ast.decls.function(d)
            && let Some(body) = fn_data.body
        {
            self.walk_stmt(ast, d, body, false);
        }
        self.index_decl_extras(ast, d);
    }

    fn index_decl_extras(&mut self, ast: &Ast, d: DeclId) {
        for init in ast.ctor_inits(d) {
            self.walk_expr(ast, d, init.init);
            if matches!(init.kind, CtorInitKind::Base | CtorInitKind::VirtualBase)
                && let Some(t) = TypeId::try_new(init.target)
                && (init.target as usize) <= ast.types.len()
            {
                self.walk_type(ast, d, QualType::unqual(t), 0);
            }
        }
        // A pattern constructor's mem-initializers as written (Kiln
        // WP-3026; `decl_class::pattern_mem_init` walks them).
        if let Some(rec) = ast.pattern_mem_inits(d) {
            for init in &rec.inits {
                if let PatternMemInitId::Type { ty, .. } = init.id {
                    self.walk_type(ast, d, ty, 0);
                }
                match &init.init {
                    PatternMemInitArgs::Paren { args, .. } => {
                        for &a in args {
                            self.walk_expr(ast, d, a);
                        }
                    }
                    PatternMemInitArgs::List(e) => self.walk_expr(ast, d, *e),
                }
            }
        }
        for cold_e in [
            ast.decls.cold.delete_message.get(d).copied(),
            ast.decls.cold.explicit_expr.get(d).copied(),
            ast.decls.cold.dtor_delete_this.get(d).copied(),
            ast.decls.cold.alignment.get(d).copied(),
            ast.decls.binding_expr(d),
            ast.decls.compound_literal_of(d),
        ]
        .into_iter()
        .flatten()
        {
            self.walk_expr(ast, d, cold_e);
        }
        if let FriendFormAnswer::Row(v) = ast.friend_form(d) {
            for h in v.heads() {
                self.walk_head(ast, d, h, 0);
            }
            if v.kind() != FriendFormKind::Class
                && let Some(q) = v.qualifier()
            {
                self.walk_nns(ast, d, q, 0);
            }
            if let Some(l) = v.args() {
                self.walk_args(ast, d, l, 0);
            }
        }
        if let Some(info) = ast.template_info(d).copied() {
            self.walk_head(ast, d, info.params, 0);
            if let Some(c) = info.constraint {
                self.walk_expr(ast, d, c);
            }
        }
        if let Some((_, pi)) = ast.partial_spec_info(d) {
            self.walk_head(ast, d, pi.params, 0);
        }
        if let Some(tp) = ast.template_parm(d) {
            if let Some(c) = tp.constraint {
                self.walk_expr(ast, d, c);
            }
            if let Some(inner) = tp.params {
                self.walk_head(ast, d, inner, 0);
            }
        }
        if let Some(def) = ast.templates.defaults.get(d).copied() {
            self.walk_arg(ast, d, def.view(), 0);
        }
        if let Some(req) = ast.templates.trailing_requires.get(d).copied() {
            self.walk_expr(ast, d, req);
        }
        if let Some(l) = ast.templates.args_as_written(d) {
            self.walk_args(ast, d, l, 0);
        }
        if let Some((_, si)) = ast.spec_info(d) {
            self.walk_args(ast, d, si.args, 0);
        }
    }

    fn walk_head(&mut self, ast: &Ast, d: DeclId, l: TemplateParamListId, depth: u32) {
        if depth > 64 {
            return;
        }
        let head = *ast.templates.param_list(l);
        if let Some(req) = head.requires {
            self.walk_expr(ast, d, req);
        }
        for p in ast.lists.iter::<DeclId>(head.params) {
            if let Some(q) = ast.decls.get(p).ty() {
                self.walk_type(ast, d, q, depth + 1);
            }
            if let Some(tp) = ast.template_parm(p) {
                if let Some(c) = tp.constraint {
                    self.walk_expr(ast, d, c);
                }
                if let Some(inner) = tp.params {
                    self.walk_head(ast, d, inner, depth + 1);
                }
            }
            if let Some(def) = ast.templates.defaults.get(p).copied() {
                self.walk_arg(ast, d, def.view(), depth + 1);
            }
        }
    }

    fn walk_args(&mut self, ast: &Ast, d: DeclId, l: ArgListId, depth: u32) {
        if depth > 64 {
            return;
        }
        let mut child_slots = Vec::new();
        arg_slots(&ast.types, l, &mut |s| child_slots.push(s));
        for s in child_slots {
            self.walk_slot(ast, d, s, depth + 1);
        }
    }

    fn walk_arg(&mut self, ast: &Ast, d: DeclId, v: ArgView, depth: u32) {
        if depth > 64 {
            return;
        }
        match v {
            ArgView::Type(q) => self.walk_type(ast, d, q, depth + 1),
            ArgView::Expr { expr, .. } => self.walk_expr(ast, d, expr),
            ArgView::Pack(l) => self.walk_args(ast, d, l, depth + 1),
            _ => {}
        }
    }

    fn walk_nns(&mut self, ast: &Ast, d: DeclId, n: NnsId, depth: u32) {
        if depth > 64 {
            return;
        }
        let mut child_slots = Vec::new();
        nns_slots(&ast.types, n, &mut |s| child_slots.push(s));
        for s in child_slots {
            self.walk_slot(ast, d, s, depth + 1);
        }
    }

    fn walk_type(&mut self, ast: &Ast, d: DeclId, q: QualType, depth: u32) {
        if depth > 64 {
            return;
        }
        let mut child_slots = Vec::new();
        slots(&ast.types, q, &mut |s| child_slots.push(s));
        for s in child_slots {
            self.walk_slot(ast, d, s, depth + 1);
        }
    }

    fn walk_slot(&mut self, ast: &Ast, d: DeclId, s: Slot, depth: u32) {
        if depth > 64 {
            return;
        }
        match s {
            Slot::Type(q, _) => self.walk_type(ast, d, q, depth + 1),
            Slot::Operand(_, e) | Slot::Bound(ExprOperand::Expr(e)) => self.walk_expr(ast, d, e),
            Slot::Args(l) | Slot::AliasArgs(l) => self.walk_args(ast, d, l, depth + 1),
            Slot::Nns(n) => self.walk_nns(ast, d, n, depth + 1),
            Slot::Bound(ExprOperand::Profile(_))
            | Slot::Folded(_)
            | Slot::Splice
            | Slot::Unkept(_)
            | Slot::Denotes(_)
            | Slot::Plain(_) => {}
        }
    }

    fn walk_stmt(&mut self, ast: &Ast, d: DeclId, root: StmtId, walk_decls: bool) {
        let mut stack = vec![root];
        let mut seen: HashSet<StmtId> = HashSet::new();
        while let Some(st) = stack.pop() {
            if !seen.insert(st) {
                continue;
            }
            let n = *ast.stmts.get(st);
            let (a, b) = (n.a(), n.b());
            match n.kind() {
                StmtKind::CompoundStmt => {
                    if let Some(l) = ListId::try_new(a) {
                        stack.extend(ast.lists.iter::<StmtId>(l));
                    }
                }
                StmtKind::DeclStmt => {
                    if walk_decls && let Some(l) = ListId::try_new(a) {
                        for local_d in ast.lists.iter::<DeclId>(l) {
                            self.walk_decl_into(ast, d, local_d);
                        }
                    }
                }
                StmtKind::NullStmt
                | StmtKind::BreakStmt
                | StmtKind::ContinueStmt
                | StmtKind::GotoStmt => {}
                StmtKind::ExprStmt
                | StmtKind::IndirectGotoStmt
                | StmtKind::ContractAssertStmt
                | StmtKind::ReturnStmt => {
                    if let Some(e) = ExprId::try_new(a) {
                        self.walk_expr(ast, d, e);
                    }
                }
                StmtKind::CoreturnStmt => {
                    if let Some(e) = ExprId::try_new(a) {
                        self.walk_expr(ast, d, e);
                    }
                    if let Some(e) = ExprId::try_new(b) {
                        self.walk_expr(ast, d, e);
                    }
                }
                StmtKind::DefaultStmt => {
                    if let Some(sub) = StmtId::try_new(a) {
                        stack.push(sub);
                    }
                }
                StmtKind::AttributedStmt => {
                    if let Some(l) = ListId::try_new(a) {
                        self.walk_attr_list(ast, d, l);
                    }
                    if let Some(sub) = StmtId::try_new(b) {
                        stack.push(sub);
                    }
                }
                StmtKind::LabelStmt | StmtKind::CXXCatchStmt => {
                    if let Some(sub) = StmtId::try_new(b) {
                        stack.push(sub);
                    }
                }
                StmtKind::CXXTryStmt => {
                    if let Some(block) = StmtId::try_new(a) {
                        stack.push(block);
                    }
                    if let Some(l) = ListId::try_new(b) {
                        stack.extend(ast.lists.iter::<StmtId>(l));
                    }
                }
                StmtKind::GCCAsmStmt => {
                    for op in ast.stmts.asm_operands(st) {
                        self.walk_expr(ast, d, op.expr);
                    }
                }
                StmtKind::IfStmt
                | StmtKind::SwitchStmt
                | StmtKind::CaseStmt
                | StmtKind::WhileStmt
                | StmtKind::DoStmt
                | StmtKind::ForStmt
                | StmtKind::CXXForRangeStmt
                | StmtKind::CXXExpansionStmt
                | StmtKind::CoroutineBodyStmt => {
                    self.walk_stmt_control(ast, d, st, n.kind(), &mut stack);
                }
            }
        }
    }

    fn walk_stmt_control(
        &mut self,
        ast: &Ast,
        d: DeclId,
        st: StmtId,
        kind: StmtKind,
        stack: &mut Vec<StmtId>,
    ) {
        match kind {
            StmtKind::IfStmt => {
                let &IfData { init, cond_var: _, cond, then, els } = ast.stmts.if_data(st);
                stack.extend(init);
                if let Some(e) = cond {
                    self.walk_expr(ast, d, e);
                }
                stack.extend(then);
                stack.extend(els);
            }
            StmtKind::SwitchStmt => {
                let &SwitchData { init, cond_var: _, cond, body, cases: _ } =
                    ast.stmts.switch_data(st);
                stack.extend(init);
                self.walk_expr(ast, d, cond);
                stack.push(body);
            }
            StmtKind::CaseStmt => {
                let &CaseData { lhs, rhs, sub } = ast.stmts.case_data(st);
                self.walk_expr(ast, d, lhs);
                if let Some(e) = rhs {
                    self.walk_expr(ast, d, e);
                }
                stack.push(sub);
            }
            StmtKind::WhileStmt | StmtKind::DoStmt | StmtKind::ForStmt => {
                let &LoopData { init, cond_var: _, cond, inc, body } = ast.stmts.loop_data(st);
                stack.extend(init);
                if let Some(e) = cond {
                    self.walk_expr(ast, d, e);
                }
                if let Some(e) = inc {
                    self.walk_expr(ast, d, e);
                }
                stack.extend(body);
            }
            StmtKind::CXXForRangeStmt => {
                let data = ast.stmts.range_for_data(st);
                stack.extend(data.init);
                if let Some(e) = data.cond {
                    self.walk_expr(ast, d, e);
                }
                if let Some(e) = data.inc {
                    self.walk_expr(ast, d, e);
                }
                stack.push(data.body);
            }
            StmtKind::CXXExpansionStmt => {
                let data = ast.stmts.expansion_data(st);
                stack.extend(data.init);
                for e in ast.lists.iter::<ExprId>(data.exprs) {
                    self.walk_expr(ast, d, e);
                }
                if let Some(e) = data.range_init {
                    self.walk_expr(ast, d, e);
                }
                stack.push(data.body);
                stack.extend(ast.lists.iter::<StmtId>(data.prelude));
                stack.extend(ast.lists.iter::<StmtId>(data.expansions));
            }
            StmtKind::CoroutineBodyStmt => {
                let data = ast.stmts.coroutine_body(st);
                stack.push(data.body);
                for e in [
                    data.init_suspend,
                    data.final_suspend,
                    data.allocate,
                    data.deallocate,
                    data.return_value,
                ] {
                    self.walk_expr(ast, d, e);
                }
                stack.extend(data.on_exception);
                stack.extend(data.on_fallthrough);
                stack.extend(data.return_stmt);
                stack.extend(data.return_on_alloc_failure);
                stack.extend(ast.lists.iter::<StmtId>(data.param_moves));
            }
            _ => {}
        }
    }

    fn walk_expr(&mut self, ast: &Ast, d: DeclId, root: ExprId) {
        let mut stack = vec![root];
        while let Some(e) = stack.pop() {
            if !self.record(e, d) {
                continue;
            }
            let x = &ast.exprs;
            let n = *x.get(e);
            stack.extend(x.children(e, &ast.lists));
            if let Some(q) = x.conv_written_type(e) {
                self.walk_type(ast, d, q, 0);
            }
            if let Some(q) = ast.templates.expr_nns.get(e).copied() {
                self.walk_nns(ast, d, q, 0);
            }
            if let Some(l) = ast.templates.expr_targs.get(e).copied() {
                self.walk_args(ast, d, l, 0);
            }
            match n.kind() {
                ExprKind::DeclRefExpr | ExprKind::MemberExpr => {
                    if let Some(r) = x.decl_ref_extra(e) {
                        if let Some(q) = r.qualifier {
                            self.walk_nns(ast, d, q, 0);
                        }
                        if let Some(l) = r.template_args {
                            self.walk_args(ast, d, l, 0);
                        }
                    }
                    if let Some(m) = x.cold.member_overload.get(e) {
                        if let Some(q) = m.qualifier {
                            self.walk_nns(ast, d, q, 0);
                        }
                        if let Some(l) = m.template_args {
                            self.walk_args(ast, d, l, 0);
                        }
                    }
                    // A destructor name's type as written (`p->~X<f()>()`,
                    // Kiln WP-3784): its expressions belong to the
                    // declaration that holds the call, like a cast's or a
                    // conversion's written type (`operands::holder_rows`
                    // reads them as this site's operands).
                    if let Some(q) = x.dtor_written_type(e) {
                        self.walk_type(ast, d, q, 0);
                    }
                }
                ExprKind::ConceptSpecializationExpr => {
                    if let Some(l) = ArgListId::try_new(n.b()) {
                        self.walk_args(ast, d, l, 0);
                    }
                }
                ExprKind::DependentScopeDeclRefExpr => {
                    if let Some(q) = NnsId::try_new(n.a()) {
                        self.walk_nns(ast, d, q, 0);
                    }
                }
                ExprKind::RequiresExpr => self.walk_expr_requires(ast, d, e, &mut stack),
                ExprKind::LambdaExpr => {
                    if let Some(lid) = LambdaId::try_new(n.a())
                        .filter(|l| l.index() as usize <= ast.exprs.lambdas.len())
                    {
                        let ld = ast.exprs.lambdas.get(lid);
                        if let Some(call_op) = ld.call_op {
                            self.walk_decl_into(ast, d, call_op);
                        }
                        self.walk_decl_into(ast, d, ld.closure);
                    }
                }
                ExprKind::StmtExpr => {
                    if let Some(sub) = StmtId::try_new(n.a()) {
                        self.walk_stmt(ast, d, sub, false);
                    }
                }
                _ => self.walk_expr_types(ast, d, e),
            }
        }
    }

    fn walk_expr_types(&mut self, ast: &Ast, owner: DeclId, expr: ExprId) {
        let exprs = &ast.exprs;
        let node = *exprs.get(expr);
        match node.kind() {
            ExprKind::CStyleCastExpr
            | ExprKind::CXXFunctionalCastExpr
            | ExprKind::CXXStaticCastExpr
            | ExprKind::CXXConstCastExpr
            | ExprKind::CXXReinterpretCastExpr
            | ExprKind::CXXDynamicCastExpr
            | ExprKind::BuiltinBitCastExpr => {
                let written = exprs.cast_written_type(expr).unwrap_or(node.ty());
                self.walk_type(ast, owner, written, 0);
            }
            ExprKind::CXXTemporaryObjectExpr
            | ExprKind::CXXScalarValueInitExpr
            | ExprKind::ConvertVectorExpr => {
                self.walk_type(ast, owner, node.ty(), 0);
            }
            ExprKind::CXXUnresolvedConstructExpr => {
                self.walk_type(ast, owner, exprs.unresolved_construct_type(expr), 0);
            }
            ExprKind::UnaryExprOrTypeTraitExpr => {
                if node.has(ExprFlags::ARG_IS_TYPE)
                    && let Some(qty) = exprs.trait_type_arg(expr)
                {
                    self.walk_type(ast, owner, qty, 0);
                }
            }
            ExprKind::CXXTypeidExpr => {
                if let TypeidOperand::Type(qty) = exprs.typeid_operand(expr) {
                    self.walk_type(ast, owner, qty, 0);
                }
            }
            ExprKind::TypeTraitExpr => {
                for qty in ast.lists.iter::<QualType>(exprs.type_trait_args(expr)) {
                    self.walk_type(ast, owner, qty, 0);
                }
            }
            ExprKind::ArrayTypeTraitExpr => {
                self.walk_type(ast, owner, exprs.array_trait_type(expr), 0);
            }
            ExprKind::CXXNewExpr => {
                self.walk_type(ast, owner, exprs.new_extra(expr).allocated_ty, 0);
            }
            ExprKind::CompoundLiteralExpr => {
                self.walk_type(ast, owner, exprs.compound_literal_written_type(expr), 0);
            }
            ExprKind::CXXPseudoDestructorExpr => {
                if let Some(&(first, _)) = ast.templates.pseudo_dtor_first.get(expr) {
                    self.walk_type(ast, owner, first, 0);
                }
                let (_, _, destroyed) = exprs.pseudo_destructor(expr);
                self.walk_type(ast, owner, destroyed, 0);
            }
            ExprKind::OffsetOfExpr => {
                let written = exprs
                    .offsetof_designator(expr)
                    .map(|(qty, _)| qty)
                    .or_else(|| exprs.offsetof_pattern(expr).map(|(qty, _)| qty));
                if let Some(qty) = written {
                    self.walk_type(ast, owner, qty, 0);
                }
            }
            ExprKind::VAArgExpr => {
                let (_, qty, _) = exprs.va_arg(expr);
                self.walk_type(ast, owner, qty, 0);
            }
            ExprKind::GenericSelectionExpr => {
                if let GenericControl::Type(qty, _) = exprs.generic_control(expr, &ast.lists) {
                    self.walk_type(ast, owner, qty, 0);
                }
                for assoc in exprs.generic_assocs(expr, &ast.lists) {
                    if let Some(qty) = assoc.ty {
                        self.walk_type(ast, owner, qty, 0);
                    }
                }
            }
            _ => {}
        }
    }

    fn walk_expr_requires(&mut self, ast: &Ast, d: DeclId, e: ExprId, stack: &mut Vec<ExprId>) {
        if let Some(&data) = ast.requires_of(e) {
            for p in ast.lists.iter::<DeclId>(data.params) {
                if let Some(pd) = ast.decls.param(p) {
                    if let Some(ot) = pd.original_ty {
                        self.walk_type(ast, d, ot, 0);
                    }
                    if let Some(def) = pd.default_arg {
                        self.walk_expr(ast, d, def);
                    }
                }
                if let Some(q) = ast.decls.get(p).ty() {
                    self.walk_type(ast, d, q, 0);
                }
            }
            for r in ast.templates.requirements(&data) {
                match *r {
                    Requirement::Simple(y) | Requirement::Nested(y) => stack.push(y),
                    Requirement::Compound { expr, constraint, .. } => {
                        stack.extend(constraint);
                        stack.push(expr);
                    }
                    Requirement::Type(t, _) => self.walk_type(ast, d, t, 0),
                }
            }
        }
    }

    /// Walks sub-declaration `sub` (such as a lambda closure, its `operator()`,
    /// or a local class/var declared inside it) attributing its expressions to
    /// enclosing declaration `owner_d`.
    fn walk_decl_into(&mut self, ast: &Ast, owner_d: DeclId, sub: DeclId) {
        if let Some(q) = ast.decls.get(sub).ty() {
            self.walk_type(ast, owner_d, q, 0);
        }
        if let Some(td) = ast.decls.typedef(sub) {
            self.walk_type(ast, owner_d, td.underlying, 0);
        }
        if let Some(v) = ast.decls.var(sub)
            && let Some(init) = v.init
        {
            self.walk_expr(ast, owner_d, init);
        }
        if let Some(f) = ast.decls.field(sub) {
            if let Some(bw) = f.bit_width {
                self.walk_expr(ast, owner_d, bw);
            }
            if let Some(init) = f.init {
                self.walk_expr(ast, owner_d, init);
            }
        }
        if let Some(fn_data) = ast.decls.function(sub) {
            for p in ast.lists.iter::<DeclId>(fn_data.params) {
                if let Some(pd) = ast.decls.param(p) {
                    if let Some(ot) = pd.original_ty {
                        self.walk_type(ast, owner_d, ot, 0);
                    }
                    if let Some(def) = pd.default_arg {
                        self.walk_expr(ast, owner_d, def);
                    }
                } else if let Some(q) = ast.decls.get(p).ty() {
                    self.walk_type(ast, owner_d, q, 0);
                }
            }
            if let Some(body) = fn_data.body {
                self.walk_stmt(ast, owner_d, body, true);
            }
        }
        if let Some(req) = ast.templates.trailing_requires.get(sub).copied() {
            self.walk_expr(ast, owner_d, req);
        }
        if ast.decls.record(sub).is_some() {
            for m in ast.members(sub) {
                if let Some(info) = ast.template_info(m).copied() {
                    self.walk_head(ast, owner_d, info.params, 0);
                    if let Some(pat) = info.pattern {
                        self.walk_decl_into(ast, owner_d, pat);
                    }
                } else {
                    self.walk_decl_into(ast, owner_d, m);
                }
            }
        }
    }
}

/// Whether `d` is an explicit instantiation written in source for its own
/// entity (`template void Bq<...>::g();`, `template struct S<...>;`), rather
/// than an implicit instantiation or a member instantiated by its enclosing
/// class's explicit instantiation (WP-122 FR2 S3; Kiln
/// `Ast::explicit_inst_qualifiers`, WP-3721).
///
/// An explicit instantiation that has no effect because an explicit
/// specialization precedes it (`template <> void S<int>::f() {}` then
/// `template void S<int>::f();`, or the `extern` form) still answers `true`:
/// Kiln lists the written directive in `explicit_inst_qualifiers`. The choice
/// is deliberate (WP-237 FR1, WP-241 item 8): the declaration is named by a
/// directive of its own, which is what this predicate asks, and it is never a
/// member instantiated by an enclosing class's directive.
fn is_own_explicit_instantiation(w: &Walk<'_>, d: DeclId) -> bool {
    w.ast.explicit_inst_qualifiers(d).next().is_some()
}

/// Whether AST declaration `r_decl` (which directly owns a reached expression)
/// belongs to `owner_decl` without crossing into a template instantiation of
/// another declaration (WP-122 FR2 M2).
fn decl_within_owner(w: &Walk<'_>, r_decl: DeclId, owner_decl: DeclId) -> bool {
    let ast = w.ast;
    let owner_is_expl_inst = is_own_explicit_instantiation(w, owner_decl);
    let mut cur = Some(r_decl);
    for _ in 0..128 {
        let Some(d) = cur else { return false };
        if d == owner_decl
            || ast.described_template(d) == Some(owner_decl)
            || ast.template_info(d).and_then(|i| i.pattern) == Some(owner_decl)
        {
            return owner_is_expl_inst || !crate::templ::made_by_instantiation(w, d);
        }
        if crate::templ::made_by_instantiation(w, d)
            && !(owner_is_expl_inst
                && ast.governing_explicit_inst(d).is_some()
                && !is_own_explicit_instantiation(w, d))
        {
            return false;
        }
        cur = ast.decls.lexical_ctx(d);
    }
    false
}

struct SemaLookupCtx<'a> {
    w: &'a Walk<'a>,
    reach: &'a ReachBits,
    expr_parents: &'a HashMap<ExprId, Vec<ExprId>>,
    expr_owners: &'a ExprOwnerMap,
    reached_at_loc: &'a ReachedAtLoc,
    nondep_declrefs_at_loc: &'a HashMap<Loc, Vec<ExprId>>,
    locator: &'a UnitLocator,
}

impl SemaLookupCtx<'_> {
    /// Whether `r_decl` is an unattached non-instantiated `ParmVar` created by
    /// the parser for an explicit-instantiation or friend-specialisation
    /// declarator whose source location falls inside `owner` (WP-122 FR2 M2/S3).
    fn is_unattached_param_in_owner(&self, r_decl: DeclId, owner: Option<(DeclId, usize)>) -> bool {
        let Some((owner_decl, owner_idx)) = owner else { return false };
        let ast = self.w.ast;
        let n = ast.decls.get(r_decl);
        if n.kind() != DeclKind::ParmVar || crate::templ::made_by_instantiation(self.w, r_decl) {
            return false;
        }
        let in_fn = ast.decls.lexical_ctx(r_decl).is_some_and(|c| {
            matches!(
                ast.decls.get(c).kind(),
                DeclKind::Function
                    | DeclKind::CXXMethod
                    | DeclKind::CXXConstructor
                    | DeclKind::CXXDestructor
                    | DeclKind::CXXConversion
                    | DeclKind::CXXDeductionGuide
            )
        });
        !in_fn && self.locator.unit_at(self.w, n.loc()) == Some((owner_decl, owner_idx))
    }

    /// Whether no stream reads the syntax that owns `r_id`: it is unowned
    /// in [`ExprOwnerMap`], or each of its owners is a parameter Kiln
    /// adopts onto an explicit instantiation's written declaration (Kiln
    /// `spec/ast.md` §18.3, WP-5011), whose text the specialisation's unit
    /// does not write: its names are site-9 entries (T6, WP-383), so
    /// [`Self::site9_written`] is the proof the lookup is read.
    fn unread_owned(&self, r_id: ExprId) -> bool {
        let ast = self.w.ast;
        self.expr_owners.is_unowned(r_id)
            || self.expr_owners.owners(r_id).all(|d| {
                ast.decls.get(d).kind() == DeclKind::ParmVar
                    && crate::operands::ledger::unread_holder(ast, d)
                        == Some(crate::operands::ledger::Unread::ExplicitInstantiation)
            })
    }

    /// Whether the walk wrote a site-9 entry named at `loc` into the
    /// operand unit of `owner`'s entity, of an entity whose declaration
    /// encloses it, or of `<order>` (the ledger's holder of an entry the
    /// enclosing namespace or the translation unit holds, L4's T1: a
    /// `using enum`'s; an explicit instantiation's is T6's, in its
    /// specialisation's unit, Kiln WP-5011): the only path by which a
    /// lookup that Kiln keeps in no declaration's syntax (a dead orphan,
    /// unowned in [`ExprOwnerMap`]) is read (WP-122 FR3, MF2). Never for
    /// `owner == None`; never an entry of another unit (a specialisation's
    /// own row carries its pattern entry's location).
    fn site9_written(&self, loc: Loc, owner: Option<(DeclId, usize)>) -> bool {
        let Some((owner_decl, _)) = owner else { return false };
        let ast = self.w.ast;
        // Since Kiln WP-4738 an explicit instantiation of a member has the
        // opening it is written in as its lexical context. The class its
        // qualifier enters, whose unit holds the entry, is its semantic one.
        if is_own_explicit_instantiation(self.w, owner_decl)
            && let Some(class) = ast.decls.get(owner_decl).ctx()
            && ast.decls.record(class).is_some()
            && self.reach.site9_written(loc, Some(self.w.entity(class)))
        {
            return true;
        }
        let mut cur = Some(owner_decl);
        for _ in 0..128 {
            let Some(d) = cur else { break };
            if self.reach.site9_written(loc, Some(self.w.entity(d))) {
                return true;
            }
            cur = ast.decls.lexical_ctx(d);
        }
        self.reach.site9_written(loc, None)
    }

    /// Whether reached node `r_id` has an exact owning declaration in
    /// [`ExprOwnerMap`] that belongs to `owner` and is not an instantiation
    /// copy from another declaration (WP-122 FR2 M2, replaces tautological
    /// location equality).
    fn same_exact_owner(&self, r_id: ExprId, owner: Option<(DeclId, usize)>) -> bool {
        let Some((owner_decl, _)) = owner else { return false };
        self.expr_owners.owners(r_id).any(|r_decl| {
            decl_within_owner(self.w, r_decl, owner_decl)
                || self.is_unattached_param_in_owner(r_decl, owner)
        })
    }
}

/// Must-fix A & FR2 M2 / S3: `SemaResolvedLookup` accepts only replacements
/// whose exact AST owning declaration ([`ExprOwnerMap`]) belongs to `owner`
/// (never `owner == None`, and never an instantiation copy from another
/// declaration):
/// 1. an orphan lookup (no expression parent) replaced by sema with a reached
///    resolved node or widened same-kind lookup (`r_id > e`) owned by the same
///    declaration, or replaced in a known non-templated evaluated constant
///    expression (`UnitStatus::NonTemplated`) by a non-dependent `DeclRefExpr`
///    (`r_id > e`) owned by the same declaration;
/// 2. an orphan-wrapped `(f)` or `&f` replaced in-place by sema within the same
///    owning declaration; or
/// 3. a non-orphan lookup replaced by a reached resolved node with the same
///    exact owning declaration and identical expression parent chain.
#[allow(clippy::too_many_arguments, reason = "per-node classification context")]
fn is_sema_resolved_lookup(
    ctx: &SemaLookupCtx<'_>,
    e: ExprId,
    kind: ExprKind,
    deps: ExprDeps,
    loc: Loc,
    same_loc_nodes: &[(ExprId, ExprKind)],
    owner: Option<(DeclId, usize)>,
    unit_state: UnitStatus,
) -> bool {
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
                    (is_resolved_kind || is_widened) && ctx.same_exact_owner(r_id, owner)
                } else {
                    is_resolved_kind
                        && ctx.same_exact_owner(r_id, owner)
                        && expr_parent_chain(r_id, ctx.expr_parents) == e_chain
                }
            }) || is_sema_replaced_wrapper(ctx, e, &e_chain, same_loc_nodes, owner)
                || (is_orphan
                    && deps.is_none()
                    && unit_state != UnitStatus::NoOwner
                    && ctx.nondep_declrefs_at_loc.get(&loc).is_some_and(|rs| {
                        rs.iter().any(|&r_id| {
                            r_id.index() > e.index()
                                && ((ctx.unread_owned(r_id)
                                    && ctx.expr_owners.is_unowned(e)
                                    && ctx.site9_written(loc, owner))
                                    || (unit_state == UnitStatus::NonTemplated
                                        && ctx.same_exact_owner(r_id, owner)))
                        })
                    }))
        }
        ExprKind::CXXDependentScopeMemberExpr => {
            is_orphan
                && same_loc_nodes.iter().any(|&(r_id, r_kind)| {
                    r_kind == ExprKind::CXXDependentScopeMemberExpr
                        && r_id.index() > e.index()
                        && ctx.same_exact_owner(r_id, owner)
                })
        }
        ExprKind::DependentScopeDeclRefExpr => same_loc_nodes.iter().any(|&(r_id, r_kind)| {
            r_kind == ExprKind::DependentScopeDeclRefExpr
                && r_id.index() > e.index()
                && ctx.same_exact_owner(r_id, owner)
        }),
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
            (Some(idx), Some(u.key), u.cause().is_some(), u.templated_stream)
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
    let sema_resolved_lookup =
        is_sema_resolved_lookup(sema_ctx, e, kind, deps, loc, same_loc_nodes, owner, unit_state);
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
    let tied_units = if class == Class::Unaccounted {
        sema_ctx.locator.units_tied_at(w, loc)
    } else {
        Vec::new()
    };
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
        tied_units,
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
) -> (usize, Vec<RawUnreached>, bool) {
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
        return (total_audited, Vec::new(), false);
    }

    let expr_parents = index_expr_parents(ast);
    let expr_owners = ExprOwnerMap::build(ast);
    let (reached_at_loc, reached_folds) = index_reached(w, reach);
    let nondep_declrefs_at_loc = index_nondep_declrefs(ast, &expr_parents);
    let locator = UnitLocator::build(w, written);
    let failed_subst_spans = FailedSubstSpans::build(w);
    let sema_ctx = SemaLookupCtx {
        w,
        reach,
        expr_parents: &expr_parents,
        expr_owners: &expr_owners,
        reached_at_loc: &reached_at_loc,
        nondep_declrefs_at_loc: &nondep_declrefs_at_loc,
        locator: &locator,
    };

    let out = raw_unreached
        .into_iter()
        .map(|e| audit_one_unreached(&sema_ctx, written, &reached_folds, &failed_subst_spans, e))
        .collect();
    let broken = locator.broken || locator.gave_up.get();
    (total_audited, out, broken)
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
    let Some((file, off)) = inclusion_pos(w.sm, loc) else { return false };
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
    /// Per inclusion ([`inclusion_pos`], WP-122 FR3: never one file's
    /// inclusions conflated).
    by_file: BTreeMap<u32, Vec<(u32, u32)>>,
}

impl FailedSubstSpans {
    fn build(w: &Walk<'_>) -> Self {
        let ast = w.ast;
        let sm = w.sm;
        let mut by_file: BTreeMap<u32, Vec<(u32, u32)>> = BTreeMap::new();
        if ast.decls.cold.subst_failed.is_empty() || !ast.decl_extents.is_on() {
            return Self { by_file };
        }
        for d in ast.decls.ids() {
            if !crate::units::is_no_entity_failed_substitution(ast, d) {
                continue;
            }
            for ext in ast.decl_extents.rows_of(d) {
                if let (Some((f1, lo)), Some((f2, hi))) =
                    (inclusion_pos(sm, ext.full.lo), inclusion_pos(sm, ext.full.hi))
                    && f1 == f2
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
        let Some((file, off)) = inclusion_pos(w.sm, loc) else { return false };
        self.by_file
            .get(&file)
            .is_some_and(|rows| rows.iter().any(|&(lo, hi)| lo <= off && off <= hi))
    }
}

/// Target of a [`UnitLocator`] span row: either an exact unit owner or a
/// `Skipped` sentinel for a declaration whose owner was skipped (FR2 M3:
/// prevents re-routing into an enclosing namespace/class so `unit_at` returns
/// `None` and `apply_net` fails closed TU-wide).
#[derive(Clone, Copy)]
enum LocateHit {
    Unit(DeclId, usize),
    Skipped,
}

type FileSpan = (u32, u32, LocateHit);

/// Maps source locations to the innermost unit whose **exact** `Ast::decl_extents`
/// span holds them. Never uses a fallback span: when `Ast::decl_extents` is
/// disabled or no exact extent covers a location (or the tightest exact owner
/// was skipped), [`Self::unit_at`] returns `None` so the audit maps the node to
/// [`Class::Unaccounted`] and [`apply_net`] fails closed across the entire TU.
///
/// Declarations whose start and end lie inside a common macro expansion are
/// indexed by that macro expansion's base in `by_macro` using raw macro `Loc`
/// offsets so multiple declarations expanded from one macro invocation remain
/// disjoint instead of colliding at the single file-level `expansion_loc`.
#[derive(Default)]
struct UnitLocator {
    /// Per inclusion of a file (keyed by the inclusion's base location,
    /// [`inclusion_pos`]: a header included twice has two keys, so the rows
    /// of one inclusion never cover the other's tokens): `(start_offset,
    /// end_offset, LocateHit)`.
    by_file: BTreeMap<u32, Vec<FileSpan>>,
    /// Per macro expansion `base`: `(lo_raw, hi_raw, LocateHit)`.
    by_macro: HashMap<Loc, Vec<FileSpan>>,
    /// Some extent could not be recorded ([`record_locator_span`] returned
    /// `false`): no node can be placed with confidence, so [`Self::unit_at`]
    /// places none and every unaccounted node refuses the translation unit
    /// (WP-122 FR3 MF3), under [`REACH_LOCATOR_BROKEN`] (FR4 SF5).
    broken: bool,
    /// The outward search for some node gave up at `MAX_INCLUDE_DEPTH`
    /// before reaching the main file ([`Self::locate_rows`]): the node is
    /// unplaced not because no unit holds it but because the chain could
    /// not be followed, so its refusal is the broken locator's (WP-122 FR4
    /// re-check e SF2), not `spelling/unreached`'s. Set during the audit,
    /// read once after it.
    gave_up: Cell<bool>,
}

impl UnitLocator {
    fn build(w: &Walk<'_>, written: &[Written]) -> Self {
        let ast = w.ast;
        let sm = w.sm;
        if !ast.decl_extents.is_on() {
            return Self::default();
        }
        let mut main_by_entity: HashMap<DeclId, usize> = HashMap::new();
        let mut def_by_entity: HashMap<DeclId, usize> = HashMap::new();
        for (idx, u) in written.iter().enumerate() {
            let Some(e) = u.entity else { continue };
            if u.owner().is_none() {
                main_by_entity.entry(e).or_insert(idx);
            } else if u.resolved().is_some_and(|r| r.property == Property::Definition) {
                def_by_entity.entry(e).or_insert(idx);
            }
        }

        let mut by_file: BTreeMap<u32, Vec<FileSpan>> = BTreeMap::new();
        let mut by_macro: HashMap<Loc, Vec<FileSpan>> = HashMap::new();
        let mut broken = false;

        for d in ast.decls.ids() {
            let n = ast.decls.get(d);
            if n.has(DeclFlags::IMPLICIT) {
                continue;
            }
            let own_expl_inst = is_own_explicit_instantiation(w, d);
            if !own_expl_inst && crate::templ::made_by_instantiation(w, d) {
                continue;
            }
            let e = w.entity(d);
            let Some(&main_idx) = main_by_entity.get(&e) else { continue };
            let is_friend = n.kind() == DeclKind::Friend || n.misc().friend() != FriendKind::None;
            if !own_expl_inst && written[main_idx].class == slip_model::digests::GroupClass::Derived
            {
                // A friend declaration targeting a Derived unit (e.g., a
                // qualified friend inside a local class) is written inside its
                // enclosing class/function stream; do not shadow that owner.
                if is_friend {
                    continue;
                }
                // M3: record the skipped exact owner's extent (and any body
                // span outside a cross-file header extent) as `Skipped` so
                // nodes inside it are never silently re-routed to an enclosing
                // namespace or class unit.
                let mut has_extent_row = false;
                for ext in ast.decl_extents.rows_of(d) {
                    has_extent_row = true;
                    for span in extent_spans(ext) {
                        broken |= !record_locator_span(
                            sm,
                            span.lo,
                            span.hi,
                            LocateHit::Skipped,
                            &mut by_file,
                            &mut by_macro,
                        );
                    }
                }
                if has_extent_row && let Some((lb, rb)) = function_body_locs(ast, d) {
                    broken |= !record_locator_span(
                        sm,
                        lb,
                        rb,
                        LocateHit::Skipped,
                        &mut by_file,
                        &mut by_macro,
                    );
                }
                continue;
            }
            let def_idx = def_by_entity.get(&e).copied();

            let mut has_extent_row = false;
            for ext in ast.decl_extents.rows_of(d) {
                has_extent_row = true;
                for span in extent_spans(ext) {
                    broken |= !record_locator_span(
                        sm,
                        span.lo,
                        span.hi,
                        LocateHit::Unit(d, main_idx),
                        &mut by_file,
                        &mut by_macro,
                    );
                }
            }

            // An explicit instantiation carries its pattern's body locations
            // (Kiln instantiates the body at the pattern's spelling); that
            // body is lexically the pattern's, so it gets no row here. A row
            // would tie with the pattern's in width and win by order when the
            // instantiation precedes the definition (WP-122 FR3).
            if has_extent_row
                && !own_expl_inst
                && let Some((lb, rb)) = function_body_locs(ast, d)
            {
                let target_idx = def_idx.unwrap_or(main_idx);
                broken |= !record_locator_span(
                    sm,
                    lb,
                    rb,
                    LocateHit::Unit(d, target_idx),
                    &mut by_file,
                    &mut by_macro,
                );
            }
        }

        for rows in by_file.values_mut() {
            rows.sort_by_key(|&(lo, hi, _)| (lo, hi.saturating_sub(lo)));
        }
        for rows in by_macro.values_mut() {
            rows.sort_by_key(|&(lo, hi, _)| (lo, hi.saturating_sub(lo)));
        }
        Self { by_file, by_macro, broken, gave_up: Cell::new(false) }
    }

    /// The rows and offset at which `loc` is placed: the innermost macro
    /// expansion with a row covering it, else the inclusion holding it, else
    /// each `#include` line outward, up to [`MAX_INCLUDE_DEPTH`] inclusions.
    fn locate_rows(&self, w: &Walk<'_>, loc: Loc) -> Option<(&[FileSpan], u32)> {
        if self.broken {
            return None;
        }
        let sm = w.sm;
        let mut cur = loc;
        for _ in 0..64 {
            if !cur.is_macro() {
                break;
            }
            let Some(info) = sm.expansion_info(cur) else { break };
            if let Some(rows) = self.by_macro.get(&info.base)
                && pick_tightest(rows, cur.to_raw()).is_some()
            {
                return Some((rows, cur.to_raw()));
            }
            cur = info.expansion.lo;
        }
        cur = sm.expansion_loc(cur);
        for _ in 0..MAX_INCLUDE_DEPTH {
            if let Some((base, off)) = inclusion_pos(sm, cur)
                && let Some(rows) = self.by_file.get(&base)
                && pick_tightest(rows, off).is_some()
            {
                return Some((rows, off));
            }
            let inc = sm.include_loc(cur);
            if !inc.is_valid() {
                // The main file: no row holds the node.
                return None;
            }
            cur = sm.expansion_loc(inc);
        }
        // Gave up at the bound with inclusions left to follow: the node may
        // be in a unit the search never reached (re-check e SF2).
        self.gave_up.set(true);
        None
    }

    fn unit_at(&self, w: &Walk<'_>, loc: Loc) -> Option<(DeclId, usize)> {
        let (rows, off) = self.locate_rows(w, loc)?;
        match pick_tightest(rows, off)? {
            LocateHit::Unit(d, idx) => Some((d, idx)),
            LocateHit::Skipped => None,
        }
    }

    /// The other units whose row at `loc` is as tight as the one
    /// [`Self::unit_at`] picked: the entities of one declaration share its
    /// `full` extent, so a node in the shared part (outside each one's
    /// `own`) is every one of theirs, and the net refuses them all.
    fn units_tied_at(&self, w: &Walk<'_>, loc: Loc) -> Vec<usize> {
        let Some((rows, off)) = self.locate_rows(w, loc) else { return Vec::new() };
        let Some(LocateHit::Unit(_, best)) = pick_tightest(rows, off) else { return Vec::new() };
        let covering = || rows.iter().filter(|&&(lo, hi, _)| lo <= off && off <= hi);
        let width =
            covering().map(|&(lo, hi, _)| (hi.saturating_sub(lo), off.saturating_sub(lo))).min();
        let mut v: Vec<usize> = covering()
            .filter(|&&(lo, hi, _)| Some((hi.saturating_sub(lo), off.saturating_sub(lo))) == width)
            .filter_map(|&(_, _, t)| match t {
                LocateHit::Unit(_, idx) if idx != best => Some(idx),
                _ => None,
            })
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}

/// The spans of one extent row the locator records: `full`, shared by
/// every entity one declaration declares (`struct P { .. } p{..}, q{..};`),
/// and `own`, the entity's alone (its init-declarator, class-specifier, ..),
/// when it is narrower. Without `own` every entity of the declaration had
/// the same row and the first recorded took every node, so a node in `q`'s
/// initialiser was charged to `P` (WP-122 FR3). A node in the shared part
/// (outside every `own`) is every one of theirs: [`UnitLocator::units_tied_at`].
fn extent_spans(
    ext: &slip_kiln::kiln::ast::decl_extents::DeclExtent,
) -> impl Iterator<Item = Span> {
    let own =
        (ext.own.lo.is_valid() && ext.own.hi.is_valid() && ext.own != ext.full).then_some(ext.own);
    std::iter::once(ext.full).chain(own)
}

fn pick_tightest(rows: &[FileSpan], off: u32) -> Option<LocateHit> {
    rows.iter()
        .filter(|&&(lo, hi, _)| lo <= off && off <= hi)
        .min_by_key(|&&(lo, hi, target)| {
            (hi.saturating_sub(lo), off.saturating_sub(lo), matches!(target, LocateHit::Unit(_, _)))
        })
        .map(|&(_, _, target)| target)
}

fn common_macro_span(
    sm: &slip_kiln::kiln::source::SourceManager,
    lo: Loc,
    hi: Loc,
) -> Option<(Loc, u32, u32)> {
    if !lo.is_macro() || !hi.is_macro() {
        return None;
    }
    let mut lo_chain: Vec<(Loc, u32)> = Vec::new();
    let mut cur = lo;
    for _ in 0..64 {
        if !cur.is_macro() {
            break;
        }
        let info = sm.expansion_info(cur)?;
        lo_chain.push((info.base, cur.to_raw()));
        cur = info.expansion.lo;
    }
    let mut cur = hi;
    for _ in 0..64 {
        if !cur.is_macro() {
            break;
        }
        let info = sm.expansion_info(cur)?;
        let hi_raw = cur.to_raw();
        if let Some(&(_, lo_raw)) = lo_chain.iter().find(|&&(b, _)| b == info.base) {
            return (lo_raw <= hi_raw).then_some((info.base, lo_raw, hi_raw));
        }
        cur = info.expansion.hi;
    }
    None
}

/// The inclusion holding file-or-macro location `loc` (its expansion
/// location's file range, by the range's base location) and the offset of
/// that expansion location in it. Two inclusions of one header are two
/// ranges (`SourceManager::offset_of` gives both the same `FileId`).
fn inclusion_pos(sm: &slip_kiln::kiln::source::SourceManager, loc: Loc) -> Option<(u32, u32)> {
    let l = sm.expansion_loc(loc);
    let (_, off) = sm.offset_of(l)?;
    Some((l.to_raw().checked_sub(off)?, off))
}

/// The include chain of `loc`, innermost first: each inclusion's base
/// ([`inclusion_pos`]) and the position in it (`loc`'s own offset, then the
/// offset of the `#include` that entered the inclusion below). `None` when
/// a position is unknown or the chain is deeper than [`MAX_INCLUDE_DEPTH`].
fn include_chain(sm: &slip_kiln::kiln::source::SourceManager, loc: Loc) -> Option<Vec<(u32, u32)>> {
    let mut chain = Vec::new();
    let mut cur = loc;
    for _ in 0..MAX_INCLUDE_DEPTH {
        chain.push(inclusion_pos(sm, cur)?);
        let inc = sm.include_loc(cur);
        if !inc.is_valid() {
            return Some(chain);
        }
        cur = inc;
    }
    None
}

/// Records the span `lo..=hi` of one extent as locator rows (WP-122 FR3,
/// MF3); `false` when it cannot. A span inside one macro expansion is a
/// `by_macro` row; a span in one inclusion is one row. A span whose ends lie
/// in different inclusions (a head in an included file and a tail after the
/// `#include`, a body that ends in another file) is a piece per inclusion
/// along the include chain: from `lo` to the end of each inclusion below the
/// common one, the common inclusion from its `lo` side position to its `hi`
/// side position, and from the start of each inclusion below the common one
/// to `hi`. A file the span includes wholly is located through its
/// `#include` in a piece. The pieces below the common inclusion matter when
/// an enclosing extent starts or ends in the same file (a namespace opened
/// in the header): they are tighter than its piece. When the pieces cannot
/// be computed (an end with no file position, an include chain deeper than
/// [`MAX_INCLUDE_DEPTH`], no common inclusion, ends out of order)
/// nothing is recorded and the result is `false`: the caller marks the
/// locator [`UnitLocator::broken`], which places no node, so any unaccounted
/// node refuses the whole translation unit. A `Skipped` row would not do:
/// a tighter enclosing row (the namespace) would win over it.
#[must_use]
fn record_locator_span(
    sm: &slip_kiln::kiln::source::SourceManager,
    lo: Loc,
    hi: Loc,
    hit: LocateHit,
    by_file: &mut BTreeMap<u32, Vec<FileSpan>>,
    by_macro: &mut HashMap<Loc, Vec<FileSpan>>,
) -> bool {
    if let Some((base, lo_raw, hi_raw)) = common_macro_span(sm, lo, hi) {
        by_macro.entry(base).or_default().push((lo_raw, hi_raw, hit));
        return true;
    }
    let (Some(lo_chain), Some(hi_chain)) = (include_chain(sm, lo), include_chain(sm, hi)) else {
        return false;
    };
    let common = lo_chain
        .iter()
        .enumerate()
        .find_map(|(i, &(base, _))| hi_chain.iter().position(|&(b, _)| b == base).map(|j| (i, j)));
    let Some((i, j)) = common else { return false };
    if lo_chain[i].1 > hi_chain[j].1 {
        return false;
    }
    for &(base, pos) in &lo_chain[..i] {
        by_file.entry(base).or_default().push((pos, u32::MAX, hit));
    }
    let (base, lo_pos) = lo_chain[i];
    by_file.entry(base).or_default().push((lo_pos, hi_chain[j].1, hit));
    for &(base, pos) in &hi_chain[..j] {
        by_file.entry(base).or_default().push((0, pos, hit));
    }
    true
}

fn function_body_locs(ast: &Ast, d: DeclId) -> Option<(Loc, Loc)> {
    let f = ast.decls.function(d)?;
    let body = f.body?;
    if ast.stmts.get(body).kind() != StmtKind::CompoundStmt {
        return None;
    }
    Some((ast.stmts.get(body).loc(), ast.stmts.rbrace(body)))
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
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net,
            tokens: &[],
            owned_lists: false,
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
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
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
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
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
        parse_and_tables(src, |input| {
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
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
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
            let before = crate::walk::BACKREFS.with(Cell::get);
            crate::expr::child(&mut w, &mut s, target);
            let after = crate::walk::BACKREFS.with(Cell::get);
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

    // Mutation 3 & Item 4/5 guard: Kiln WP-3740 (#972) + Rule 13 now account
    // for redeclared partial specializations' `requires` clauses. With Rule 13
    // disabled (`NO_REDECL_SPELLINGS`), the unreached node lands in
    // `Class::Unaccounted`, fails `check_accounted()` naming exact `file:line:col`,
    // and with `reach_net: true` makes the unit indeterminate with `spelling/unreached`.
    #[test]
    fn unaccounted_hole_fails_closed_and_net_catches_it() {
        let src = r"
char f(int);
template <class T> struct P;
template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { int x; };
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            // At pin fba458ceb (Kiln WP-3740), redeclared partial specs are accounted:
            let rep_ok = audit(input, &opts(&rules, false));
            rep_ok.check_accounted().expect("WP-3740 + Rule 13 account for partial-spec requires");

            // With Rule 13 disabled, the forward-declared partial-spec requires is unreached:
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
            let rep = audit(input, &opts(&rules, false));
            let off = crate::digest(input, &opts(&rules, false));
            let on = crate::digest(input, &opts(&rules, true));
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));

            let err = rep.check_accounted().expect_err("disabled Rule 13 must fail closed");
            assert!(
                err.contains("main.cpp:4:"),
                "failure must name exact file:line:col of unreached node, got: {err}"
            );
            assert!(err.contains("UnresolvedLookupExpr"), "got: {err}");

            // With net OFF: P<T*> is determinate.
            assert!(
                !off.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "net OFF must not emit spelling/unreached: {:?}",
                off.causes
            );

            // With net ON: P<T*> becomes indeterminate with spelling/unreached.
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
        parse_and_tables(src, |input| {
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
template <unsigned long N> struct Bq { using I = int; };
int *p;
void k() {
    auto lam = [](auto t) {
        p->Bq<sizeof(sizeof(f(t)))>::I::~I();
    };
    lam(0);
}
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            // With the lost-form causes disabled, `k()` is determinate on its own and
            // `f(t)` inside the pseudo-destructor's unkept qualifier is unreached.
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
                "f(t) in an unkept qualifier inside generic lambda must be unaccounted"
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

        // 1. Without `decl_extents` (with Rule 13 disabled so P<T*>'s
        //    redeclaration requires is unreached — the exact case where the
        //    old fallback span swallowed it into `int k;` and hid it):
        for (label, src) in [("A", side_a), ("B", side_b)] {
            parse_and(src, |input| {
                crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
                let rep = audit(input, &opts(&rules, false));
                let on = crate::digest(input, &opts(&rules, true));
                crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));

                let unacc: Vec<_> = rep.unaccounted().collect();
                assert!(
                    !unacc.is_empty(),
                    "side {label}: P<T*> redecl requires must be Unaccounted"
                );
                assert!(
                    unacc.iter().all(|n| n.unit_key.is_none()),
                    "side {label}: without decl_extents, owner must be None (never placed in k): {unacc:?}"
                );
                assert!(rep.unowned_unaccounted > 0, "side {label}: must count unowned");
                assert!(rep.tu_wide_net, "side {label}: must flag tu_wide_net");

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
                // FR3 SF4: with no extents the net refuses every unit under
                // its own cause without classifying nodes (no unowned count).
                assert_eq!(unowned_ctr, 0, "side {label}: no-extents classifies no node");
                assert_eq!(tu_wide_ctr, 1, "side {label}: must record TU-wide net trigger");
                // Every unit in the TU (including P<T*> and k) must fail closed.
                for (key, name) in &on.names {
                    // WP-267: the parse has no substitution keys; their
                    // sentinel is indeterminate for its own cause.
                    let own = if name == "<substitution off>" {
                        crate::subst::OFF
                    } else {
                        REACH_NO_EXTENTS
                    };
                    assert!(
                        on.causes.iter().any(|(k, c)| k == key && *c == own),
                        "side {label}: TU-wide fail-closed must mark unit {name:?}: {:?}",
                        on.causes
                    );
                }
            });
        }

        // 2. With exact `decl_extents`: P<T*>'s redeclaration's requires must NEVER
        //    land in `k`, and with `reach_net: true` P<T*> fails closed (never wrong equal).
        for (label, src) in [("A", side_a), ("B", side_b)] {
            parse_and_tables(src, |input| {
                crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
                let rep = audit(input, &opts(&rules, false));
                let on = crate::digest(input, &opts(&rules, true));
                crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));

                let unacc: Vec<_> = rep.unaccounted().collect();
                assert!(
                    !unacc.is_empty(),
                    "side {label} (tables): P<T*> redecl requires must be Unaccounted"
                );
                assert!(
                    !unacc.iter().any(|n| n.unit_name.as_deref() == Some("k")),
                    "side {label} (tables): P<T*> redecl requires must NEVER land in k: {unacc:?}"
                );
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

    // FR2 M3 (replaces FR1 R10 / RB12): apply_net fails closed in ANY unit
    // (templated OR non-templated) whose exact extent holds an Unaccounted
    // node; mutating back to `if u.templated_stream` is killed.
    #[test]
    fn r10_net_fails_closed_for_any_unit() {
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
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let rules = RuleTable::empty();
            let o = opts(&rules, false);
            crate::walk::run_with_reach(&input, &o, |w, written_ref, output| {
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

                // Even with `templ`'s `templated_stream` flipped off (a
                // non-templated owner of an Unaccounted node), apply_net MUST
                // still fail closed on that unit (M3 / RB12).
                let mut w_zero_reach_off = written.clone();
                w_zero_reach_off[templ_idx].templated_stream = false;
                let saved_reach = w.reach.replace(ReachBits::new(w.ast.exprs.len()));
                let nc_off = apply_net(w, &mut w_zero_reach_off);
                assert_eq!(
                    w_zero_reach_off[templ_idx].cause(),
                    Some(SPELLING_UNREACHED),
                    "apply_net must fail closed even when templated_stream == false (M3)"
                );
                assert!(nc_off.unit_triggers >= 1);

                // And with `templated_stream == true`, `templ` is also marked.
                let mut w_zero_reach_on = written;
                let nc_on = apply_net(w, &mut w_zero_reach_on);
                w.reach = saved_reach;
                assert_eq!(
                    w_zero_reach_on[templ_idx].cause(),
                    Some(SPELLING_UNREACHED),
                    "apply_net must mark unit when templated_stream == true"
                );
                assert!(nc_on.unit_triggers >= 1);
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
            let (file, lo) = inclusion_pos(w.sm, f1_node.loc()).expect("fold lo");
            let (_, hi) = inclusion_pos(w.sm, ast.exprs.end_loc(f1_expr).expect("fold end"))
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
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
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
            let u_fn = crate::decl_func::tests::named(&w, "u", DeclKind::Function)[0];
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
        parse_and_tables(read_elsewhere_src, |input| {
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
        //    indeterminate via WP-041 (`spelling/pseudo-destructor-qualifier`)
        //    accounts for its dropped qualifier's expression.
        let indet_src = r"
int f(int);
template <unsigned long N> struct Bq { using I = int; };
template <class T> void h(T t, int *p) {
    p->Bq<sizeof(sizeof(f(t)))>::I::~I();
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

    // FR2 M2: orphan lookup (`a3`), orphan widened member template (`a4`), and
    // paren-wrapped orphan (`a6`) must NOT be hidden by a same-Loc reached
    // instantiation copy when Rule 13 is disabled.
    #[test]
    fn m2_orphan_and_wrapper_reject_instantiation_copies() {
        let cases = [
            (
                "a3_orphan_declref",
                2u64,
                "template <class T> void f(T);\n\
                 template <class T> auto g(T) -> decltype(f<T>)*;\n\
                 template <class T> requires (sizeof(T) == 8) long f(T);\n\
                 int u = sizeof(g(1));\n\
                 template <class T> auto g(T) -> decltype(f<T>)* { return nullptr; }\n",
            ),
            (
                "a4_orphan_widened",
                2u64,
                "template <class T> void f(T);\n\
                 template <class U> struct S { template <class T> static auto m(T) -> decltype(f<T>)*; };\n\
                 template <class T> requires (sizeof(T) == 8) long f(T);\n\
                 S<int> s;\n\
                 template <class U> template <class T> auto S<U>::m(T) -> decltype(f<T>)* { return nullptr; }\n",
            ),
            (
                "a6_paren_orphan",
                2u64,
                "template <class T> void f(T);\n\
                 template <class T> auto g(T) -> decltype((f<T>));\n\
                 template <class T> requires (sizeof(T) == 8) long f(T);\n\
                 int u = sizeof(&g(1));\n\
                 template <class T> auto g(T) -> decltype((f<T>)) { return f<T>; }\n",
            ),
        ];
        for (name, target_line, src) in cases {
            parse_and_tables(src, |input| {
                let rules = RuleTable::empty();
                crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
                let rep = audit(input, &opts(&rules, false));
                let on = crate::digest(input, &opts(&rules, true));
                crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));

                let node = rep
                    .unreached
                    .iter()
                    .find(|n| n.line == target_line && n.kind == ExprKind::UnresolvedLookupExpr)
                    .unwrap_or_else(|| {
                        panic!("{name}: expected unreached ULE on line {target_line}")
                    });
                assert_eq!(
                    (node.class, node.construct),
                    (Class::Unaccounted, Construct::Unaccounted),
                    "{name}: instantiation copy at same Loc must NOT hide live orphan/wrapper lookup: {node:?}"
                );
                assert!(
                    on.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                    "{name}: reach_net must refuse owning unit: {:?}",
                    on.causes
                );
            });
        }
    }

    // FR2 S1 (kills RB10): `redecl_spellings` must skip instantiated in-class
    // redeclarations (`!made_by_instantiation(w, x)`), so explicit
    // specialisation `O<char>::g` on `q4g` side B emits no spurious `Fact::Redecl`.
    #[test]
    fn s1_q4g_redecl_skips_instantiated_member_template() {
        let src_b = "\
char f(int);
template<class T> struct O { template<class U> struct I; template<class U> static auto g(U u) -> decltype(f(u)); };
long f(long);
template<class T> template<class U> struct O<T>::I { decltype(f(U())) x; };
template<class T> template<class U> auto O<T>::g(U u) -> decltype(f(u)) { return f(u); }
O<int>::I<long> x;
template<> template<class U> auto O<char>::g(U u) -> decltype(f(u)) { return f(u); }
int use() { return (int)O<int>::g(1) + (int)O<char>::g(1); }
";
        parse_and_tables(src_b, |input| {
            let rules = RuleTable::empty();
            let o = opts(&rules, false);
            let with_r13 = crate::digest(input, &o);
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
            let without_r13 = crate::digest(input, &o);
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));

            let find_digest = |out: &Output| -> Digest {
                let key = out
                    .names
                    .iter()
                    .find(|(_, n)| n.contains("O<char>::g(") && !n.contains("::<"))
                    .map(|(k, _)| *k)
                    .expect("O<char>::g unit");
                out.digests
                    .groups
                    .iter()
                    .flat_map(|g| g.units.iter().flatten())
                    .find(|u| u.key == key)
                    .map(|u| u.digest)
                    .expect("O<char>::g digest")
            };
            assert_eq!(
                find_digest(&with_r13),
                find_digest(&without_r13),
                "S1/RB10: O<char>::g must not emit Fact::Redecl from instantiated in-class decl"
            );
        });
    }

    // FR2 S2 (kills RB1 and RB9): non-orphan `SemaResolvedLookup` requires BOTH
    // exact AST owning declaration (`same_exact_owner`, killing RB1) AND exact
    // `ExprId` parent chain equality (not just length equality, killing RB9).
    #[test]
    fn s2_rb1_and_rb9_non_orphan_owner_and_parent_chain() {
        let src = "\
int f(int);
int g(int x) { return f(x) + f(x); }
int h(int y) { return f(y); }
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            let o = opts(&rules, false);
            crate::walk::run_with_reach(input, &o, |w, written, _| {
                let reach = w.reach.as_ref().unwrap();
                let ast = w.ast;
                let expr_parents = index_expr_parents(ast);
                let expr_owners = ExprOwnerMap::build(ast);
                let (reached_at_loc, _) = index_reached(w, reach);
                let nondep = index_nondep_declrefs(ast, &expr_parents);
                let locator = UnitLocator::build(w, written);
                let ctx = SemaLookupCtx {
                    w,
                    reach,
                    expr_parents: &expr_parents,
                    expr_owners: &expr_owners,
                    reached_at_loc: &reached_at_loc,
                    nondep_declrefs_at_loc: &nondep,
                    locator: &locator,
                };

                let mut g_refs = Vec::new();
                let mut h_refs = Vec::new();
                for raw in 1..=ast.exprs.len() as u32 {
                    let e = ExprId::new(raw);
                    let n = ast.exprs.get(e);
                    if n.kind() != ExprKind::DeclRefExpr {
                        continue;
                    }
                    let Some(lc) = w.sm.line_col(n.loc()) else { continue };
                    let chain = expr_parent_chain(e, &expr_parents);
                    let is_callee = chain
                        .iter()
                        .any(|&p| ast.exprs.get(p).kind() == ExprKind::CallExpr)
                        && ast.decls.get(DeclId::try_new(n.a()).unwrap_or(DeclId::new(1))).kind()
                            != DeclKind::ParmVar;
                    if lc.line == 2 && is_callee {
                        g_refs.push(e);
                    } else if lc.line == 3 && is_callee {
                        h_refs.push(e);
                    }
                }
                assert!(g_refs.len() >= 2, "need two CallExpr callees in g: {g_refs:?}");
                assert!(!h_refs.is_empty(), "need one CallExpr callee in h");
                let (r_g1, r_g2, r_h) = (g_refs[0], g_refs[1], h_refs[0]);
                let loc_g1 = ast.exprs.get(r_g1).loc();
                let owner_g = locator.unit_at(w, loc_g1).expect("owner of g");
                let owner_h = locator.unit_at(w, ast.exprs.get(r_h).loc()).expect("owner of h");
                assert_ne!(owner_g.0, owner_h.0);

                let check = |cand: ExprId, own: Option<(DeclId, usize)>, st: UnitStatus| {
                    is_sema_resolved_lookup(
                        &ctx,
                        r_g1,
                        ExprKind::UnresolvedLookupExpr,
                        ExprDeps::NONE,
                        loc_g1,
                        &[(cand, ExprKind::DeclRefExpr)],
                        own,
                        st,
                    )
                };

                // RB1: non-orphan with IDENTICAL parent chain (`r_g1` vs itself)
                // but WRONG owner (`owner_h`, or `None`) must return false.
                assert!(check(r_g1, Some(owner_g), UnitStatus::NonTemplated), "matching owner");
                assert!(
                    !check(r_g1, Some(owner_h), UnitStatus::NonTemplated),
                    "RB1: non-orphan lookup must reject wrong exact owner"
                );
                assert!(
                    !check(r_g1, None, UnitStatus::NoOwner),
                    "RB1: non-orphan lookup must reject owner None"
                );

                // RB9: `r_g1` and `r_g2` are both in `g` (same exact owner!) and
                // have EQUAL-LENGTH parent chains, yet DIFFERENT `CallExpr` `ExprId`s!
                let (c1, c2) = (
                    expr_parent_chain(r_g1, &expr_parents),
                    expr_parent_chain(r_g2, &expr_parents),
                );
                assert_eq!(c1.len(), c2.len(), "RB9 precondition: equal-length chains");
                assert_ne!(c1, c2, "RB9 precondition: distinct ExprIds");
                assert!(
                    !check(r_g2, Some(owner_g), UnitStatus::NonTemplated),
                    "RB9: equal-length parent chains with different ExprIds must NOT match"
                );
            });
        });
    }

    // FR2 S2 (kills RB2): an orphan `UnresolvedLookupExpr` beside a reached
    // widened `UnresolvedLookupExpr` with a SMALLER `ExprId` (`r_id < e`) must
    // NOT match `SemaResolvedLookup` (must stay Unaccounted).
    #[test]
    fn s2_rb2_orphan_widened_requires_larger_expr_id() {
        let src = "\
template<class T> void f(T);
template<class T> void g(T x) { f(x); f(x); }
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            let o = opts(&rules, false);
            crate::walk::run_with_reach(input, &o, |w, written, _| {
                let reach = w.reach.as_ref().unwrap();
                let ast = w.ast;
                let expr_parents = index_expr_parents(ast);
                let expr_owners = ExprOwnerMap::build(ast);
                let (reached_at_loc, _) = index_reached(w, reach);
                let nondep = index_nondep_declrefs(ast, &expr_parents);
                let locator = UnitLocator::build(w, written);
                let ctx = SemaLookupCtx {
                    w,
                    reach,
                    expr_parents: &expr_parents,
                    expr_owners: &expr_owners,
                    reached_at_loc: &reached_at_loc,
                    nondep_declrefs_at_loc: &nondep,
                    locator: &locator,
                };

                // Find a reached ULE `r_small` in `g`, and synthesize an orphan
                // ExprId `e_larger` with a LARGER index than `r_small` (or pick
                // any orphan expr after `r_small`).
                let r_small = (1..=ast.exprs.len() as u32)
                    .map(ExprId::new)
                    .find(|&e| {
                        reach.contains(e)
                            && ast.exprs.get(e).kind() == ExprKind::UnresolvedLookupExpr
                            && expr_owners.owners(e).next().is_some()
                    })
                    .expect("reached ULE in g");
                let loc = ast.exprs.get(r_small).loc();
                let owner = locator.unit_at(w, loc).expect("owner of g");
                // Any ExprId with index > r_small.index() that has no expression parent:
                // use a fresh synthetic high id (not in expr_parents => orphan!).
                let e_larger = ExprId::new(ast.exprs.len() as u32 + 100);
                assert!(e_larger.index() > r_small.index());
                let same = [(r_small, ExprKind::UnresolvedLookupExpr)];
                assert!(
                    !is_sema_resolved_lookup(
                        &ctx,
                        e_larger,
                        ExprKind::UnresolvedLookupExpr,
                        ExprDeps::INSTANTIATION,
                        loc,
                        &same,
                        Some(owner),
                        UnitStatus::Templated,
                    ),
                    "RB2: orphan ULE with larger ExprId than reached ULE must NOT match is_widened"
                );
            });
        });
    }

    // FR2 S2 (kills RB7): `UnitLocator` must skip implicit instantiations
    // (`!own_expl_inst && made_by_instantiation(w, d)`) so even if an implicit
    // instantiation carried a `decl_extents` row it cannot shadow the pattern.
    #[test]
    fn s2_rb7_locator_skips_implicit_instantiation_extent() {
        let src = "\
template<class T> struct S { int x; };
S<int> s;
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
            let bytes = slip_kiln::kiln::snap::to_bytes(p.ast);
            let mut ast: Ast = slip_kiln::kiln::snap::from_bytes(&bytes).expect("decode ast");
            ast.written_refs = p.ast.written_refs.clone();
            ast.decl_extents = p.ast.decl_extents.clone();

            let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let rules = RuleTable::empty();
            let o = opts(&rules, false);

            // Find the implicit instantiation `S<int>` (ClassTemplateSpecialization
            // or CXXRecord with SpecInfo) and `S`'s field `x` extent.
            let spec_decl = ast
                .decls
                .ids()
                .find(|&d| {
                    ast.spec_info(d).is_some_and(|(_, i)| {
                        i.kind == slip_kiln::kiln::ast::templates::SpecKind::ImplicitInstantiation
                    })
                })
                .expect("implicit S<int>");
            let field_decl = ast
                .decls
                .ids()
                .find(|&d| {
                    ast.decls.get(d).kind() == DeclKind::Field && ast.decl_extents.get(d).is_some()
                })
                .expect("field x with extent");
            let field_ext = *ast.decl_extents.get(field_decl).expect("field extent");
            let field_loc = ast.decls.get(field_decl).loc();
            // Inject a tighter synthetic extent on the implicit instantiation `S<int>`.
            ast.decl_extents.set(spec_decl, field_ext);

            let input = Input {
                ast: &ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            crate::walk::run_with_reach(&input, &o, |w, written, output| {
                assert!(crate::templ::made_by_instantiation(w, spec_decl));
                assert!(!is_own_explicit_instantiation(w, spec_decl));
                let locator = UnitLocator::build(w, written);
                let hit = locator.unit_at(w, field_loc).expect(
                    "RB7: implicit instantiation extent must be skipped and not shadow pattern S",
                );
                let name_map: HashMap<Digest, &str> =
                    output.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                assert_eq!(
                    name_map.get(&written[hit.1].key).copied(),
                    Some("S::x"),
                    "RB7: field inside template S must locate to pattern field S::x"
                );
            });
        })
        .expect("snippet parses");
    }

    // FR2 S2 (kills RB8): a function body whose braces live in an included
    // file (`body.inc`) lies outside the declaration's cross-file `ext.full`;
    // `UnitLocator`'s body-span row maps nodes inside `{ ... }` to the function
    // unit. Dropping the body-span row (`RB8`) returns `None`.
    #[test]
    fn s2_rb8_locator_body_span_outside_header_extent() {
        let main = "void f()\n#include \"body.inc\"\n";
        let body = "{ int x = 1 + 2; (void)x; }\n";
        let snippet = slip_kiln::snippet::Snippet {
            files: &[("main.cpp", main), ("body.inc", body)],
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra::default();
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let rules = RuleTable::empty();
            let o = opts(&rules, false);
            crate::walk::run_with_reach(&input, &o, |w, written, output| {
                let ast = w.ast;
                let locator = UnitLocator::build(w, written);
                let binop = (1..=ast.exprs.len() as u32)
                    .map(ExprId::new)
                    .find(|&e| ast.exprs.get(e).kind() == ExprKind::BinaryOperator)
                    .expect("1 + 2 inside body.inc");
                let hit = locator
                    .unit_at(w, ast.exprs.get(binop).loc())
                    .expect("RB8: body expression outside header extent must locate via body span");
                let name_map: HashMap<Digest, &str> =
                    output.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                assert_eq!(
                    name_map.get(&written[hit.1].key).copied(),
                    Some("f()"),
                    "RB8: body.inc expression must locate to f()"
                );
            });
        })
        .expect("snippet parses");
    }

    // FR2 S3 & M3:
    // 1. `owner == None` is treated as "templated unknown" (`UnitStatus::NoOwner`),
    //    so it NEVER matches the 3rd disjunct of `SemaResolvedLookup`.
    // 2. An explicit instantiation (`template void Bq<sizeof(f(1L))>::g();`) gives
    //    its written extent to its own unit `Bq<4>::g()` (both at file scope and
    //    inside `namespace ns`), NOT `None` and NOT `ns`.
    #[test]
    fn s3_none_owner_templated_unknown_and_explicit_instantiation_extent() {
        let src_ns = "\
int f(int);
namespace ns {
template<int N> struct Bq { static void g(); };
template<int N> void Bq<N>::g() {}
template void Bq<sizeof(f(1L))>::g();
}
";
        parse_and_tables(src_ns, |input| {
            let rules = RuleTable::empty();
            let o = opts(&rules, false);
            crate::walk::run_with_reach(input, &o, |w, written, output| {
                let reach = w.reach.as_ref().unwrap();
                let ast = w.ast;
                let expr_parents = index_expr_parents(ast);
                let expr_owners = ExprOwnerMap::build(ast);
                let (reached_at_loc, _) = index_reached(w, reach);
                let nondep = index_nondep_declrefs(ast, &expr_parents);
                let locator = UnitLocator::build(w, written);
                let ctx = SemaLookupCtx {
                    w,
                    reach,
                    expr_parents: &expr_parents,
                    expr_owners: &expr_owners,
                    reached_at_loc: &reached_at_loc,
                    nondep_declrefs_at_loc: &nondep,
                    locator: &locator,
                };

                let ule = (1..=ast.exprs.len() as u32)
                    .map(ExprId::new)
                    .find(|&e| ast.exprs.get(e).kind() == ExprKind::UnresolvedLookupExpr)
                    .expect("UnresolvedLookupExpr in explicit instantiation argument");
                let loc = ast.exprs.get(ule).loc();

                // S3 part 1: owner == None (`UnitStatus::NoOwner`) must NEVER match
                // `is_sema_resolved_lookup` even when `nondep_declrefs_at_loc` has a
                // non-dependent `DeclRefExpr` with `r_id > ule`.
                assert!(
                    nondep.get(&loc).is_some_and(|rs| rs.iter().any(|&r| r.index() > ule.index())),
                    "precondition: nondep DeclRefExpr exists at explicit-instantiation arg loc"
                );
                assert!(
                    !is_sema_resolved_lookup(
                        &ctx,
                        ule,
                        ExprKind::UnresolvedLookupExpr,
                        ExprDeps::NONE,
                        loc,
                        &[],
                        None,
                        UnitStatus::NoOwner,
                    ),
                    "S3: owner None (templated unknown) must NEVER match SemaResolvedLookup"
                );

                // S3 part 2: explicit instantiation's written extent belongs to its
                // own unit `ns::Bq<4>::g()`, NOT `None` and NOT `ns`.
                let hit = locator
                    .unit_at(w, loc)
                    .expect("S3: explicit instantiation arg must locate to its own unit");
                let name_map: HashMap<Digest, &str> =
                    output.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                assert_eq!(
                    name_map.get(&written[hit.1].key).copied(),
                    Some("ns::Bq<4>::g()"),
                    "S3: explicit instantiation written extent must map to its own unit"
                );
            });
        });
    }

    fn parse_files_and_tables<R>(files: &[(&str, &str)], f: impl FnOnce(&Input<'_>) -> R) -> R {
        let snippet =
            slip_kiln::snippet::Snippet { files, main: "main.cpp", include: &[""], std: "c++20" };
        let extra = slip_kiln::snippet::Extra::default();
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
            let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            f(&input)
        })
        .expect("snippet parses")
    }

    // Adversarial Variant 1 (M2, Axis: Macro expansion + Both orders):
    // Multiple declarations expanded from the SAME macro invocation share an
    // identical expansion_loc span in `UnitLocator`. `SemaResolvedLookup` and
    // `reach_net` must NOT mis-attribute or over-refuse the second declaration.
    #[test]
    fn adv_m2_macro_two_decls_same_call_site() {
        let src = "\
int f(int);
#define DEF_PAIR(tag) \\
    int tag##_a() { return f(1); } \\
    int tag##_b() { return f(2); }
DEF_PAIR(p)

#define DEF_TMPL_PAIR(tag) \\
    template<class T> auto tag##_t1(T x) { return f(1) + x; } \\
    template<class T> auto tag##_t2(T x) { return f(2) + x; }
DEF_TMPL_PAIR(q)
int use() { return p_a() + p_b() + q_t1(1) + q_t2(2); }
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted()
                .expect("macro expanding two decls at same call site must have 0 unaccounted");
            let on = crate::digest(input, &opts(&rules, true));
            assert!(
                !on.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "macro expanding two decls must not over-refuse under reach_net: {:?}",
                on.causes
            );
        });
    }

    // Adversarial Variant 2 (M2, Axis: #include + Macro expansion):
    // Orphan, paren-wrapper, and non-orphan lookups expanded via macros across
    // an `#include` header must be accounted normally and must FAIL CLOSED when
    // Rule 13 is disabled (never hidden by same-Loc instantiation copies).
    #[test]
    fn adv_m2_include_and_macro_orphan_wrapper_non_orphan() {
        let hdr = "\
#define FWD_ORPHAN(name) template<class T> auto name(T) -> decltype(f<T>)*;
#define FWD_PAREN(name) template<class T> auto name(T) -> decltype((f<T>));
#define FWD_CALL(name) template<class T> auto name(T t) -> decltype(f(t));
template<class T> int f(T);
FWD_ORPHAN(g_orph)
FWD_PAREN(g_par)
FWD_CALL(g_call)
";
        let main = "\
#include \"hdr.h\"
template<class T> requires (sizeof(T) == 8) long f(T);
int u1 = sizeof(g_orph(1));
int u2 = sizeof(&g_par(1));
int u3 = sizeof(g_call(1));
template<class T> auto g_orph(T) -> decltype(f<T>)* { return nullptr; }
template<class T> auto g_par(T) -> decltype((f<T>)) { return f<T>; }
template<class T> auto g_call(T t) -> decltype(f(t)) { return f(t); }
";
        parse_files_and_tables(&[("hdr.h", hdr), ("main.cpp", main)], |input| {
            let rules = RuleTable::empty();
            // With Rule 13 ON: all accounted and 0 reach_net refusals.
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted().expect("header+macro redecl must be accounted with Rule 13");
            let on = crate::digest(input, &opts(&rules, true));
            assert!(
                !on.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "header+macro redecl must not over-refuse with Rule 13: {:?}",
                on.causes
            );

            // With Rule 13 OFF: all three forward decls in hdr.h must fail closed
            // (never hidden as SemaResolvedLookup by their instantiation copies).
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
            let rep_off = audit(input, &opts(&rules, false));
            let on_off = crate::digest(input, &opts(&rules, true));
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));

            let unacc: Vec<_> = rep_off.unaccounted().collect();
            assert!(
                unacc.len() >= 3,
                "expected >=3 unaccounted lookups across orphan/paren/call in hdr.h, got: {unacc:?}"
            );
            assert!(
                on_off.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "reach_net must refuse when Rule 13 is off: {:?}",
                on_off.causes
            );
        });
    }

    // Adversarial Variant 3 (M2, Axis: Nesting + Template/instantiation):
    // `FriendTarget::Type` with lookup expressions (`friend struct Box<...>;`,
    // `friend decltype((f)(1));`, `friend decltype(&f);`) in both non-template
    // and template classes — including paren-wrapped lookups so `is_orphan` is
    // false and `ExprOwnerMap` MUST record the friend declaration as owner.
    #[test]
    fn adv_m2_friend_target_type_in_expr_owner_map() {
        let src = "\
struct Target {};
Target f(int);
template<int N> struct Box {};
struct NonTempl {
    friend struct Box<sizeof(f(1))>;
    friend decltype((f)(1));
};
template<class T> struct Templ {
    friend struct Box<sizeof((f)(1))>;
    friend decltype((f)(1));
};
Templ<int> ti;
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted()
                .expect("FriendTarget::Type lookups must be accounted without over-refusal");
            let on = crate::digest(input, &opts(&rules, true));
            assert!(
                !on.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "FriendTarget::Type must not over-refuse under reach_net: {:?}",
                on.causes
            );
            // Verify ExprOwnerMap directly records a DeclKind::Friend owner for
            // the DeclRefExpr inside `friend decltype((f)(1));` (not unowned).
            let owners = ExprOwnerMap::build(input.ast);
            let friend_owned = (1..=input.ast.exprs.len() as u32)
                .map(ExprId::new)
                .filter(|&e| input.ast.exprs.get(e).kind() == ExprKind::DeclRefExpr)
                .any(|e| {
                    owners.owners(e).any(|d| input.ast.decls.get(d).kind() == DeclKind::Friend)
                });
            assert!(
                friend_owned,
                "ExprOwnerMap must attribute FriendTarget::Type expressions to their Friend decl"
            );
        });
    }

    // Adversarial Variant 4 (M2, Axis: Nesting + Template/instantiation + Unnamed/local scope):
    // Generic lambda inside a non-template function `k()` instantiated as `lam(1)`:
    // `ExprOwnerMap` must NOT attribute expressions inside the instantiated
    // `operator()<int>` to the enclosing non-template `VarDecl` / `k()`.
    #[test]
    fn adv_m2_generic_lambda_instantiation_owner_isolation() {
        let src = "\
template<class T> int f(T);
void k() {
    auto lam = [](auto x) -> decltype(f(x)) { return f(x); };
    (void)lam(1);
}
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            let o = opts(&rules, false);
            crate::walk::run_with_reach(input, &o, |w, written, _| {
                let ast = w.ast;
                let expr_owners = ExprOwnerMap::build(ast);
                let locator = UnitLocator::build(w, written);
                // Find the `DeclRefExpr` inside the instantiated `operator()<int>`
                // (it is a DeclRefExpr referencing `f<int>`, which has a SpecInfo
                // instantiation as its direct AST owner).
                let inst_call_ops: Vec<DeclId> = ast
                    .decls
                    .ids()
                    .filter(|&d| {
                        ast.decls.get(d).kind() == DeclKind::CXXMethod
                            && crate::templ::made_by_instantiation(w, d)
                    })
                    .collect();
                assert!(
                    !inst_call_ops.is_empty(),
                    "expected instantiated generic lambda operator()"
                );
                let k_decl = crate::decl_func::tests::named(w, "k", DeclKind::Function)[0];
                let k_owner = locator.unit_at(w, ast.decls.get(k_decl).loc()).expect("k() owner");

                let mut checked_any = false;
                for raw in 1..=ast.exprs.len() as u32 {
                    let e = ExprId::new(raw);
                    if ast.exprs.get(e).kind() != ExprKind::DeclRefExpr {
                        continue;
                    }
                    let owners: Vec<DeclId> = expr_owners.owners(e).collect();
                    if owners.iter().any(|&od| inst_call_ops.contains(&od)) {
                        checked_any = true;
                        let leaks_into_k =
                            owners.iter().any(|&od| decl_within_owner(w, od, k_owner.0));
                        assert!(
                            !leaks_into_k,
                            "instantiated generic lambda expr {e:?} must NOT have a non-instantiated owner within k(): owners={owners:?}"
                        );
                    }
                }
                assert!(checked_any, "expected at least one DeclRefExpr in instantiated call_op");
            });
        });
    }

    // Adversarial Variant 5 (M2/M3, Axis: Nesting + Unnamed/inline scopes):
    // Deeply nested anonymous namespace -> inline namespace -> class template ->
    // NSDMI + default arg + local struct + lambda; clean audit has 0 unaccounted,
    // and an inner `Skipped` extent inside an outer valid unit returns `None`
    // (never re-routing to outer unit).
    #[test]
    fn adv_m2_m3_nested_anon_inline_nsdmi_default_arg_and_skipped_inner() {
        let src = "\
int f(int);
namespace {
inline namespace v1 {
template<class T> struct Outer {
    int nsdmi = []() { return f(1); }();
    int m(T x, int d = f(2)) {
        struct Local {
            int g(int z = f(3)) { return f(z); }
        };
        Local l;
        return l.g(d) + (int)sizeof(f(x));
    }
};
int drive() {
    Outer<int> o;
    return o.m(4);
}
}
}
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted()
                .expect("nested anon/inline/NSDMI/default-arg/local-struct must be accounted");
            let on = crate::digest(input, &opts(&rules, true));
            assert!(
                !on.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "nested scopes must not over-refuse: {:?}",
                on.causes
            );
        });
    }

    // Adversarial Variant 6 (M3, Axis: Unnamed/inline scopes + #include + Both orders):
    // 1. Skipped non-friend `Derived` owner inside `namespace ns`, `namespace {}`,
    //    and `inline namespace v1` (both orders: skipped before vs after ordinary
    //    decl) must return `None` from `UnitLocator` (never re-route to namespace)
    //    and trigger TU-wide fail-closed under `apply_net`.
    // 2. Non-templated unit in `#include` / anonymous namespace / inline namespace
    //    holding an `Unaccounted` node fails closed unit-scoped under `apply_net`.
    #[test]
    fn adv_m3_skipped_derived_in_scopes_and_non_templated_in_header() {
        let hdr = "\
int f(int);
namespace {
template<class T> int anon_t(T t) { return f(t); }
}
inline namespace v1 {
int inl_fn() { return (f)(2); }
}
";
        let main = "\
#include \"hdr.h\"
namespace ns {
int before_fn() { return f(3); }
int target_fn() { return f(4); }
int after_fn() { return f(5); }
}
";
        parse_files_and_tables(&[("hdr.h", hdr), ("main.cpp", main)], |input| {
            let rules = RuleTable::empty();
            let o = opts(&rules, false);
            crate::walk::run_with_reach(input, &o, |w, written_ref, output| {
                let name_map: HashMap<Digest, &str> =
                    output.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                let target_idx = written_ref
                    .iter()
                    .position(|u| name_map.get(&u.key).copied() == Some("ns::target_fn()"))
                    .expect("ns::target_fn()");
                let target_decl = written_ref[target_idx].read.expect("target read decl");
                let target_loc = w.ast.decls.get(target_decl).loc();

                // Flip `ns::target_fn()` to `GroupClass::Derived` (non-friend) to
                // simulate a skipped exact owner inside `namespace ns` between
                // `before_fn` and `after_fn` (both orders).
                let mut written = written_ref.to_vec();
                written[target_idx].class = slip_model::digests::GroupClass::Derived;
                let locator = UnitLocator::build(w, &written);
                assert!(
                    locator.unit_at(w, target_loc).is_none(),
                    "M3: skipped non-friend Derived owner inside namespace ns must return None (never re-route to ns)"
                );

                // With zero reach, the unreached lookup inside `ns::target_fn()`
                // has owner `None` (Skipped sentinel), forcing TU-wide fail-closed.
                let saved_reach = w.reach.replace(ReachBits::new(w.ast.exprs.len()));
                let nc = apply_net(w, &mut written);
                w.reach = saved_reach;
                assert_eq!(
                    nc.tu_wide_triggers, 1,
                    "skipped Derived owner must trigger TU-wide net"
                );
                assert!(
                    written.iter().all(|u| u.cause() == Some(SPELLING_UNREACHED)),
                    "TU-wide fail-closed must mark every unit"
                );

                // Now keep all units Declared (no skipped owner), flip
                // `anon_t`'s `templated_stream` to `false` (non-templated
                // owner in `#include` + anonymous namespace), and zero out
                // reach ONLY for `anon_t`'s lookup inside `hdr.h`.
                let mut written2 = written_ref.to_vec();
                let mut reach2 = w.reach.as_ref().unwrap().clone();
                let anon_idx = written2
                    .iter()
                    .position(|u| {
                        name_map
                            .get(&u.key)
                            .is_some_and(|n| n.contains("anon_t(") && !n.contains("::<"))
                    })
                    .expect("anon_t()");
                let inl_idx = written2
                    .iter()
                    .position(|u| name_map.get(&u.key).copied() == Some("v1::inl_fn()"))
                    .expect("v1::inl_fn()");
                written2[anon_idx].templated_stream = false;
                // Clear all reached bits for expressions located in `anon_t()` in hdr.h.
                let locator2 = UnitLocator::build(w, &written2);
                for raw in 1..=w.ast.exprs.len() as u32 {
                    let e = ExprId::new(raw);
                    if locator2
                        .unit_at(w, w.ast.exprs.get(e).loc())
                        .is_some_and(|(_, i)| i == anon_idx)
                    {
                        let idx = e.index() as usize;
                        reach2.words[idx / 64] &= !(1u64 << (idx % 64));
                    }
                }
                let saved2 = w.reach.replace(reach2);
                let nc2 = apply_net(w, &mut written2);
                w.reach = saved2;
                assert_eq!(nc2.tu_wide_triggers, 0, "exact extent in header must be unit-scoped");
                assert_eq!(
                    written2[anon_idx].cause(),
                    Some(SPELLING_UNREACHED),
                    "M3: non-templated anon_t() in #include must fail closed"
                );
                assert_eq!(
                    written2[inl_idx].cause(),
                    None,
                    "sibling non-templated v1::inl_fn() must remain unaffected"
                );
            });
        });
    }

    // Adversarial Variant 7 (S1 / RB10, Axis: #include + Macro + Unnamed/inline + Both orders):
    // 1. Forward decl in `#include` + overload added in `main.cpp` + def in `main.cpp`.
    // 2. Macro-generated forward decl & definition inside anonymous + inline namespaces.
    // 3. Nested member template explicit specialization WITH its own written forward
    //    decl (must emit Fact::Redecl for the written forward decl while skipping
    //    the instantiated in-class decl) AND implicit instantiation BEFORE vs AFTER def.
    #[test]
    fn adv_s1_redecl_include_macro_scopes_and_both_orders() {
        let find_digest = |out: &Output, needle: &str| -> Digest {
            let key = out
                .names
                .iter()
                .find(|(_, n)| n.contains(needle) && !n.contains("::<"))
                .map_or_else(|| panic!("missing unit matching {needle:?}"), |(k, _)| *k);
            out.digests
                .groups
                .iter()
                .flat_map(|g| g.units.iter().flatten())
                .find(|u| u.key == key)
                .map(|u| u.digest)
                .unwrap()
        };

        // 7a. Cross-file (#include) + macro + anonymous/inline namespace redecl.
        let fwd_h = "\
char f(int);
#define DECL_G template<class T> auto g(T t) -> decltype(f(t))
namespace {
inline namespace v1 {
DECL_G;
}
}
";
        let main_a = "\
#include \"fwd.h\"
namespace {
inline namespace v1 {
DECL_G { return f(t); }
}
}
";
        let main_b = "\
#include \"fwd.h\"
long f(long);
namespace {
inline namespace v1 {
DECL_G { return f(t); }
}
}
";
        let rules = RuleTable::empty();
        let d_a = parse_files_and_tables(&[("fwd.h", fwd_h), ("main.cpp", main_a)], |input| {
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted().expect("7a side A accounted");
            find_digest(&rep.output, "v1::g(")
        });
        let d_b = parse_files_and_tables(&[("fwd.h", fwd_h), ("main.cpp", main_b)], |input| {
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted().expect("7a side B accounted");
            find_digest(&rep.output, "v1::g(")
        });
        assert_ne!(d_a, d_b, "S1: header+macro+anon/inline redecl must differ when overload added");

        // 7b. Explicit specialization of nested member template WITH written forward decl
        //     AND instantiation order flipped (before vs after out-of-line def).
        let q4g_with_written_fwd = "\
char f(int);
template<class T> struct O { template<class U> static auto g(U u) -> decltype(f(u)); };
template<> template<class U> auto O<char>::g(U u) -> decltype(f(u));
long f(long);
template<class T> template<class U> auto O<T>::g(U u) -> decltype(f(u)) { return f(u); }
template<> template<class U> auto O<char>::g(U u) -> decltype(f(u)) { return f(u); }
int use() { return (int)O<int>::g(1) + (int)O<char>::g(1); }
";
        parse_and_tables(q4g_with_written_fwd, |input| {
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted()
                .expect("7b explicit spec with written fwd decl must be accounted");
            let with_r13 = find_digest(&rep.output, "O<char>::g(");
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
            let without_r13 =
                find_digest(&crate::digest(input, &opts(&rules, false)), "O<char>::g(");
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));
            assert_ne!(
                with_r13, without_r13,
                "S1: explicit spec WITH written forward decl seeing different overload MUST emit Fact::Redecl"
            );
        });
    }

    // Adversarial Variant 8 (S3, Axis: #include + Macro + Unnamed/inline + Both orders):
    // Explicit instantiations across `#include`, macro expansion, anonymous/inline
    // namespaces, `extern template` + definition, and BOTH orders of implicit vs
    // explicit instantiation (`Bq<4> b;` BEFORE vs AFTER `template struct Bq<4>;`
    // and `Bq<4>::g();` BEFORE vs AFTER `template void Bq<4>::g();`).
    #[test]
    fn adv_s3_explicit_instantiation_include_macro_scopes_and_both_orders() {
        let hdr = "\
int f(int);
#define EXPL_INST_MEM(N) template void Bq<N>::g();
#define EXPL_INST_CLS(N) template struct Box<N>;
namespace {
inline namespace v1 {
template<int N> struct Bq { static void g(); };
template<int N> void Bq<N>::g() {}
template<int N> struct Box { static int h() { return N; } };
}
}
";
        // Order A: implicit instantiation BEFORE explicit instantiation, plus
        // extern template declaration BEFORE explicit instantiation definition.
        let main_implicit_first = "\
#include \"hdr.h\"
namespace {
inline namespace v1 {
void use_before() { Bq<4>::g(); (void)Box<4>::h(); }
extern template struct Box<sizeof(f(1L))>;
EXPL_INST_CLS(sizeof(f(1L)))
EXPL_INST_MEM(sizeof(f(1L)))
}
}
";
        // Order B: explicit instantiation BEFORE implicit instantiation.
        let main_explicit_first = "\
#include \"hdr.h\"
namespace {
inline namespace v1 {
EXPL_INST_CLS(sizeof(f(1L)))
EXPL_INST_MEM(sizeof(f(1L)))
void use_after() { Bq<4>::g(); (void)Box<4>::h(); }
}
}
";
        let rules = RuleTable::empty();
        for (label, main_src) in
            [("implicit_first", main_implicit_first), ("explicit_first", main_explicit_first)]
        {
            parse_files_and_tables(&[("hdr.h", hdr), ("main.cpp", main_src)], |input| {
                let rep = audit(input, &opts(&rules, false));
                rep.check_accounted()
                    .unwrap_or_else(|e| panic!("S3 {label}: must be accounted: {e}"));
                let on = crate::digest(input, &opts(&rules, true));
                assert!(
                    !on.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                    "S3 {label}: must not over-refuse under reach_net: {:?}",
                    on.causes
                );
            });
        }
    }

    // Adversarial Variant 9 (M2/M3, Axis: Macro expansion + Both orders):
    // 1. Macro with arguments and nested macro expanding two functions:
    //    both functions must locate to their own DeclId and have 0 unaccounted.
    // 2. When one of the two macro-expanded functions is flipped to `Derived`
    //    (skipped), expressions in the skipped decl locate to `None` while
    //    expressions in the sibling ordinary decl STILL locate to the sibling
    //    (both orders: skipped first vs skipped second).
    #[test]
    fn adv_m2_m3_macro_nested_args_and_skipped_sibling_both_orders() {
        let src = "\
int f(int);
#define INNER_CALL(v) (f)(v)
#define DEF_PAIR_ARGS(a_expr, b_expr) \\
    int m_first() { return a_expr; } \\
    int m_second() { return b_expr; }
DEF_PAIR_ARGS(INNER_CALL(1), INNER_CALL(2))
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted()
                .expect("nested macro with args expanding two decls must be accounted");
            let on = crate::digest(input, &opts(&rules, true));
            assert!(
                !on.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "nested macro pair must not over-refuse: {:?}",
                on.causes
            );

            // Both orders: mark first Derived (second must still locate), then
            // mark second Derived (first must still locate).
            crate::walk::run_with_reach(input, &opts(&rules, false), |w, written_ref, output| {
                let name_map: HashMap<Digest, &str> =
                    output.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                let first_idx = written_ref
                    .iter()
                    .position(|u| name_map.get(&u.key).copied() == Some("m_first()"))
                    .expect("m_first()");
                let second_idx = written_ref
                    .iter()
                    .position(|u| name_map.get(&u.key).copied() == Some("m_second()"))
                    .expect("m_second()");
                let first_decl = written_ref[first_idx].read.expect("first decl");
                let second_decl = written_ref[second_idx].read.expect("second decl");
                let first_body_expr = (1..=w.ast.exprs.len() as u32)
                    .map(ExprId::new)
                    .find(|&e| {
                        w.ast.exprs.get(e).kind() == ExprKind::DeclRefExpr
                            && ExprOwnerMap::build(w.ast)
                                .owners(e)
                                .any(|d| decl_within_owner(w, d, first_decl))
                    })
                    .expect("DeclRefExpr in m_first");
                let second_body_expr = (1..=w.ast.exprs.len() as u32)
                    .map(ExprId::new)
                    .find(|&e| {
                        w.ast.exprs.get(e).kind() == ExprKind::DeclRefExpr
                            && ExprOwnerMap::build(w.ast)
                                .owners(e)
                                .any(|d| decl_within_owner(w, d, second_decl))
                    })
                    .expect("DeclRefExpr in m_second");

                let loc1 = w.ast.exprs.get(first_body_expr).loc();
                let loc2 = w.ast.exprs.get(second_body_expr).loc();

                for (skip_idx, skip_loc, keep_idx, keep_loc, label) in [
                    (first_idx, loc1, second_idx, loc2, "first_skipped"),
                    (second_idx, loc2, first_idx, loc1, "second_skipped"),
                ] {
                    let mut written = written_ref.to_vec();
                    written[skip_idx].class = slip_model::digests::GroupClass::Derived;
                    let locator = UnitLocator::build(w, &written);
                    assert!(
                        locator.unit_at(w, skip_loc).is_none(),
                        "{label}: skipped macro sibling must locate to None"
                    );
                    assert_eq!(
                        locator.unit_at(w, keep_loc).map(|(_, i)| i),
                        Some(keep_idx),
                        "{label}: non-skipped macro sibling must still locate to its own unit"
                    );
                }
            });
        });
    }

    // Adversarial Variant 10 (M3, Axis: #include + Cross-file body span):
    // A skipped non-friend `Derived` function whose body lives in `#include "body.inc"`
    // must record its body span as `LocateHit::Skipped`, not leave it unmasked
    // (where an enclosing namespace/class in `body.inc` or `main.cpp` would swallow it).
    #[test]
    fn adv_m3_skipped_derived_cross_file_body_span() {
        let main = "namespace ns {\nvoid f()\n#include \"body.inc\"\n}\n";
        let body = "{ int x = 1 + 2; (void)x; }\n";
        parse_files_and_tables(&[("main.cpp", main), ("body.inc", body)], |input| {
            let rules = RuleTable::empty();
            crate::walk::run_with_reach(input, &opts(&rules, false), |w, written_ref, output| {
                let name_map: HashMap<Digest, &str> =
                    output.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                let f_idx = written_ref
                    .iter()
                    .position(|u| name_map.get(&u.key).copied() == Some("ns::f()"))
                    .expect("ns::f()");
                let binop = (1..=w.ast.exprs.len() as u32)
                    .map(ExprId::new)
                    .find(|&e| w.ast.exprs.get(e).kind() == ExprKind::BinaryOperator)
                    .expect("1 + 2 inside body.inc");

                let mut written = written_ref.to_vec();
                written[f_idx].class = slip_model::digests::GroupClass::Derived;
                let locator = UnitLocator::build(w, &written);
                assert!(
                    locator.unit_at(w, w.ast.exprs.get(binop).loc()).is_none(),
                    "M3: skipped Derived function with body in #include must return None (never re-route to ns)"
                );
            });
        });
    }

    // Adversarial Variant 11 (M2, Axis: Nesting + Template/instantiation):
    // Out-of-line member function template with outer template head `requires`
    // containing a paren-wrapped lookup (`template<class T> requires (sizeof((f)(1)) == 4)`).
    #[test]
    fn adv_m2_outer_template_head_requires_in_expr_owner_map() {
        let src = "\
int f(int);
template<class T> requires (sizeof((f)(1)) == sizeof(int))
struct S {
    template<class U> void m(U);
};
template<class T> requires (sizeof((f)(1)) == sizeof(int))
template<class U>
void S<T>::m(U) {}
void use() { S<int> s; s.m(1); }
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted().expect("outer template head requires lookup must be accounted");
            let on = crate::digest(input, &opts(&rules, true));
            assert!(
                !on.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "outer template head requires must not over-refuse: {:?}",
                on.causes
            );
        });
    }

    // Adversarial Variant 12 (M2/S3, Axis: Template/instantiation):
    // In a templated unit with Rule 13 disabled, a constant-folded dependent
    // expression (e.g. `char(*)[sizeof(f<T>) ? ...]` / `Box<v<T>>`) whose
    // instantiation leaves a non-dependent `DeclRefExpr` MUST NOT hide the
    // forward declaration's live orphan lookup via `nondep_declrefs_at_loc`.
    #[test]
    fn adv_m2_s3_templated_folded_instantiation_does_not_hide_orphan_lookup() {
        let src = "\
template<class T> constexpr int v = 1;
template<class T> auto g(T) -> char(*)[v<T>];
template<class T> requires (sizeof(T) == 8) constexpr int v<T> = 2;
int u = sizeof(*g(1));
template<class T> auto g(T) -> char(*)[v<T>] { return nullptr; }
";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            // With Rule 13 ON: clean.
            let rep_ok = audit(input, &opts(&rules, false));
            rep_ok.check_accounted().expect("variable template array bound accounted with Rule 13");
            // With Rule 13 OFF: forward decl on line 2 must fail closed, never hidden!
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
            let rep_off = audit(input, &opts(&rules, false));
            let on_off = crate::digest(input, &opts(&rules, true));
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));

            let unacc: Vec<_> = rep_off.unaccounted().collect();
            assert!(
                unacc.iter().any(|n| n.line == 2),
                "templated forward decl on line 2 must fail closed when Rule 13 off, got unreached={:?}",
                rep_off.unreached
            );
            assert!(
                on_off.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "reach_net must refuse when Rule 13 off: {:?}",
                on_off.causes
            );
        });
    }

    // Adversarial Variant 13 (M2/S1, Axis: #include + Nesting + Template/instantiation):
    // 1. Variable template forward declaration in `#include` with overload added
    //    before out-of-header definition: Rule 13 catches it and 0 unaccounted.
    // 2. Multi-owner `ExprOwnerMap` entries (e.g. non-type template parameter
    //    default argument `template<int N = sizeof((f)(1))> struct S`) record
    //    both the parameter and the enclosing template as exact owners, and
    //    `same_exact_owner` handles multi-owner sets without over-refusal.
    #[test]
    fn adv_m2_s1_var_tmpl_redecl_and_multi_owner_expr_map() {
        let hdr = "\
char f(int);
template<class T> extern decltype(f(T())) var_t;
template<int N = sizeof((f)(1))> struct MultiOwn { int a[N]; };
";
        let main_a = "\
#include \"hdr.h\"
template<class T> decltype(f(T())) var_t = f(T());
MultiOwn<> mo;
";
        let main_b = "\
#include \"hdr.h\"
long f(long);
template<class T> decltype(f(T())) var_t = f(T());
MultiOwn<> mo;
";
        let rules = RuleTable::empty();
        let find_var_digest = |out: &Output| -> Digest {
            let key = out
                .names
                .iter()
                .find(|(_, n)| n.contains("var_t") && !n.contains("::<"))
                .map(|(k, _)| *k)
                .expect("var_t unit");
            out.digests
                .groups
                .iter()
                .flat_map(|g| g.units.iter().flatten())
                .find(|u| u.key == key)
                .map(|u| u.digest)
                .expect("var_t digest")
        };

        let d_a = parse_files_and_tables(&[("hdr.h", hdr), ("main.cpp", main_a)], |input| {
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted().expect("var template + multi-owner side A accounted");
            let on = crate::digest(input, &opts(&rules, true));
            assert!(
                !on.causes.iter().any(|(_, c)| *c == SPELLING_UNREACHED),
                "side A must not over-refuse: {:?}",
                on.causes
            );
            // Verify the DeclRefExpr for `f` inside `N = sizeof((f)(1))` has >= 2 owners
            // in ExprOwnerMap (both NonTypeTemplateParm N and ClassTemplate MultiOwn).
            let owners = ExprOwnerMap::build(input.ast);
            let multi = (1..=input.ast.exprs.len() as u32)
                .map(ExprId::new)
                .filter(|&e| input.ast.exprs.get(e).kind() == ExprKind::DeclRefExpr)
                .any(|e| owners.owners(e).count() >= 2);
            assert!(multi, "expected multi-owner DeclRefExpr in template parm default arg");
            find_var_digest(&rep.output)
        });
        let d_b = parse_files_and_tables(&[("hdr.h", hdr), ("main.cpp", main_b)], |input| {
            let rep = audit(input, &opts(&rules, false));
            rep.check_accounted().expect("var template + multi-owner side B accounted");
            find_var_digest(&rep.output)
        });
        assert_ne!(d_a, d_b, "S1: variable template redecl across #include must differ");
    }

    // FR3 helpers: the unit name of each refused unit, and of the unit the
    // locator gives for every `UnresolvedLookupExpr`.
    fn refused_names(o: &Output, cause: Cause) -> Vec<String> {
        let names: HashMap<Digest, &str> = o.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
        let mut v: Vec<String> = o
            .causes
            .iter()
            .filter(|(_, c)| *c == cause)
            .map(|(k, _)| names.get(k).copied().unwrap_or("?").to_owned())
            .collect();
        v.sort();
        v
    }

    fn located_lookups(input: &Input<'_>) -> Vec<Option<String>> {
        located_kind(input, ExprKind::UnresolvedLookupExpr)
    }

    fn located_kind(input: &Input<'_>, kind: ExprKind) -> Vec<Option<String>> {
        let rules = RuleTable::empty();
        let o = opts(&rules, false);
        let mut v = Vec::new();
        crate::walk::run_with_reach(input, &o, |w, written, output| {
            let names: HashMap<Digest, &str> =
                output.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
            let locator = UnitLocator::build(w, written);
            for raw in 1..=w.ast.exprs.len() as u32 {
                let e = ExprId::new(raw);
                let n = w.ast.exprs.get(e);
                if n.kind() != kind {
                    continue;
                }
                v.push(
                    locator.unit_at(w, n.loc()).map(|(_, i)| {
                        names.get(&written[i].key).copied().unwrap_or("?").to_owned()
                    }),
                );
            }
        });
        v
    }

    // FR3 MF3 (kills mutant O7 and its successor O7b, the cross-file branch
    // recording nothing): an exact extent whose head and tail lie in
    // different inclusions (two files, three nested, three siblings, a
    // macro expanded in the included file) is recorded a piece per
    // inclusion. Every lookup in `ns::S`'s declaration locates to `ns::S`,
    // never to the enclosing `ns`, and with Rule 13 off the net refuses
    // `ns::S` alone (reviewer's m5b).
    // FR3 MF3 (kills MF3-no-outer-pieces): the pieces below the common
    // inclusion. `ns::O`'s own node in the header that holds both heads (a
    // default template argument, an `alignas`), before `ns::O::S`'s head,
    // lies in `O`'s piece there and in none of `S`'s. Without those pieces
    // the node falls back to the `#include` line, which `S`'s piece in the
    // common inclusion covers, and `O`'s node is charged to `S`. (The
    // pieces above, `hi`'s side: `fr4_sf1_pieces_above_the_common_inclusion`.)
    #[test]
    fn fr3_mf3_pieces_below_the_common_inclusion() {
        let req = "requires (sizeof(f(T())) == 1)";
        let main = "int f(int);\n#include \"x.inc\"\nstruct S;\n};\n}\n";
        let default_arg = format!(
            "namespace ns {{\ntemplate <bool V = true> struct O {{\ntemplate <class T> {req}\n"
        );
        let alignas = format!(
            "namespace ns {{\nstruct alignas(true ? 8 : 4) O {{\ntemplate <class T> {req}\n"
        );
        for (what, inc) in [("default argument", &default_arg), ("alignas", &alignas)] {
            parse_files_and_tables(&[("main.cpp", main), ("x.inc", inc)], |input| {
                let lookups = located_lookups(input);
                assert_eq!(lookups.len(), 1, "{what}");
                assert_eq!(lookups[0].as_deref(), Some("ns::O::S"), "{what}");
                let bools = located_kind(input, ExprKind::CXXBoolLiteralExpr);
                assert_eq!(bools.len(), 1, "{what}");
                assert_eq!(bools[0].as_deref(), Some("ns::O"), "{what}: O's node is not O::S's");
            });
        }
    }

    // FR3 (kills OWN-OFF and TIES-OFF): one declaration of several entities
    // shares its `full` extent; each entity's `own` part routes its nodes to
    // it, and a node in the shared part (no `own` around it) is every one of
    // theirs, never only the first entity recorded's.
    #[test]
    fn fr3_multi_entity_declaration_routes_by_own_extent() {
        let src = "struct P { int m; } p{true}, q{false};\nint g() { return p.m; }\n";
        parse_and_tables(src, |input| {
            let bools = located_kind(input, ExprKind::CXXBoolLiteralExpr);
            assert_eq!(bools, vec![Some("p".to_owned()), Some("q".to_owned())]);
        });
        // The shared part: `decltype(f(7))` is both `a`'s and `b`'s; the
        // locator gives it to one and names the other as tied, and the net
        // refuses both.
        let shared = "int f(int);\ndecltype(f(7)) a = 1, b = 2;\n";
        parse_and_tables(shared, |input| {
            let ints = located_kind(input, ExprKind::IntegerLiteral);
            assert_eq!(
                ints,
                vec![Some("a".to_owned()), Some("a".to_owned()), Some("b".to_owned())]
            );
            let rules = RuleTable::empty();
            crate::walk::run_with_reach(input, &opts(&rules, false), |w, written, output| {
                let names: HashMap<Digest, &str> =
                    output.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                let locator = UnitLocator::build(w, written);
                let seven = (1..=w.ast.exprs.len() as u32)
                    .map(ExprId::new)
                    .find(|&e| w.ast.exprs.get(e).kind() == ExprKind::IntegerLiteral)
                    .expect("7");
                let loc = w.ast.exprs.get(seven).loc();
                let tied: Vec<&str> = locator
                    .units_tied_at(w, loc)
                    .into_iter()
                    .map(|i| names.get(&written[i].key).copied().unwrap_or("?"))
                    .collect();
                assert_eq!(tied, vec!["b"]);
            });
        });
    }

    // FR3 (kills TIES-NET): the in-class `decltype(f(T()))` is the shared
    // part of one member declaration of `g` and `h`, read only by Rule 13
    // (the out-of-line definitions spell the type through `R<T>`). With
    // Rule 13 off the node is unaccounted, and the net refuses both members,
    // not only the one the locator picks.
    #[test]
    fn fr3_shared_part_node_refuses_every_entity() {
        let src = "char f(int);\ntemplate <class T> using R = decltype(f(T()));\n\
template <class T> struct C { decltype(f(T())) g(), h(); };\n\
template <class T> R<T> C<T>::g() { return 0; }\ntemplate <class T> R<T> C<T>::h() { return 0; }\n\
int u = sizeof(C<int>().g()) + sizeof(C<int>().h());\n";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
            let on = crate::digest(input, &opts(&rules, true));
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));
            let refused = refused_names(&on, SPELLING_UNREACHED);
            for m in ["C::g()", "C::h()"] {
                assert!(refused.iter().any(|n| n == m), "{m} must be refused: {refused:?}");
            }
            let on13 = crate::digest(input, &opts(&rules, true));
            assert!(refused_names(&on13, SPELLING_UNREACHED).is_empty(), "Rule 13 on");
        });
    }

    #[test]
    fn fr3_mf3_split_extent_locates_per_inclusion() {
        let pre = "#define B 1\nint f(int);\n#ifdef B\nchar f(long);\n#endif\n";
        let post = "#ifndef B\nchar f(long);\n#endif\n\
namespace ns {\ntemplate <class T> requires (sizeof(f(T())) == 1) struct S {};\n}\n";
        let req = "requires (sizeof(f(T())) == 1)";
        let two =
            format!("{pre}namespace ns {{\n#include \"head.inc\"\n{req} struct S;\n}}\n{post}");
        let nested = format!("{pre}namespace ns {{\n#include \"a.inc\"\nstruct S;\n}}\n{post}");
        let siblings =
            format!("{pre}namespace ns {{\n#include \"a.inc\"\n#include \"c.inc\"\n}}\n{post}");
        let macro_head = format!(
            "{pre}#define HEAD template <class T> {req}\nnamespace ns {{\n#include \"m.inc\"\nstruct S;\n}}\n{post}"
        );
        let opened = format!("{pre}#include \"open.inc\"\nstruct S;\n}}\n{post}");
        let closed =
            format!("{pre}namespace ns {{\ntemplate <class T>\n#include \"close.inc\"\n{post}");
        let b_inc = format!("{req}\n");
        let c_inc = format!("{req} struct S;\n");
        let open_inc = format!("namespace ns {{\ntemplate <class T> {req}\n");
        let close_inc = format!("{req} struct S;\n}}\n");
        let cases: Vec<(&str, Vec<(&str, &str)>)> = vec![
            ("two files", vec![("main.cpp", &two), ("head.inc", "template <class T>\n")]),
            (
                "three nested",
                vec![
                    ("main.cpp", &nested),
                    ("a.inc", "template <class T>\n#include \"b.inc\"\n"),
                    ("b.inc", &b_inc),
                ],
            ),
            (
                "three siblings",
                vec![("main.cpp", &siblings), ("a.inc", "template <class T>\n"), ("c.inc", &c_inc)],
            ),
            ("macro in include", vec![("main.cpp", &macro_head), ("m.inc", "HEAD\n")]),
            // The pieces below the common inclusion: a namespace opened in
            // the header holding the head, or closed in the header holding
            // the tail, has a wider piece there than `ns::S`'s.
            (
                "namespace opened in the head's file",
                vec![("main.cpp", &opened), ("open.inc", &open_inc)],
            ),
            (
                "namespace closed in the tail's file",
                vec![("main.cpp", &closed), ("close.inc", &close_inc)],
            ),
        ];
        for (what, files) in &cases {
            parse_files_and_tables(files, |input| {
                let located = located_lookups(input);
                assert_eq!(located.len(), 2, "{what}: two lookups of f");
                for l in &located {
                    assert_eq!(
                        l.as_deref(),
                        Some("ns::S"),
                        "{what}: MF3 must locate to ns::S: {located:?}"
                    );
                }
                let rules = RuleTable::empty();
                crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
                let on = crate::digest(input, &opts(&rules, true));
                crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));
                assert_eq!(
                    refused_names(&on, SPELLING_UNREACHED),
                    vec!["ns::S".to_owned()],
                    "{what}: the net must refuse ns::S alone"
                );
                let on13 = crate::digest(input, &opts(&rules, true));
                assert!(refused_names(&on13, SPELLING_UNREACHED).is_empty(), "{what}: Rule 13 on");
            });
        }
    }

    // FR3 MF3, the fallback: rows a header's first inclusion records never
    // cover the same header's second inclusion (rows are keyed by the
    // inclusion, not the file).
    #[test]
    fn fr3_mf3_rows_are_per_inclusion_not_per_file() {
        let main = "int f(int);\nnamespace a {\n#include \"h.inc\"\n}\n\
template <class T> int g(T t) { return f(t); }\nnamespace b {\n#include \"h.inc\"\n}\n";
        let h = "template <class T> int k(T t) { return f(t); }\n";
        parse_files_and_tables(&[("main.cpp", main), ("h.inc", h)], |input| {
            let mut located = located_lookups(input);
            located.sort();
            assert_eq!(
                located,
                vec![
                    Some("template <class> int a::k(type-parameter-0-0)".to_owned()),
                    Some("template <class> int b::k(type-parameter-0-0)".to_owned()),
                    Some("template <class> int g(type-parameter-0-0)".to_owned()),
                ],
            );
        });
    }

    fn assert_uninstantiated_converted_lookup(source: &str, unit: &str, net: &Options<'_>) {
        use slip_kiln::kiln::ast::written_refs::SubstKind;

        parse_and_tables(source, |input| {
            let refs = &input.ast.written_refs;
            assert!(!refs.subst_keys().any(|(_, key)| key.kind == SubstKind::Satisfaction));
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
            let without_rule_13 = crate::digest(input, net);
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));
            assert_eq!(
                refused_names(&without_rule_13, SPELLING_UNREACHED),
                [unit.to_owned(), format!("{unit}::<operands>")],
            );
            let with_rule_13 = crate::digest(input, net);
            assert!(refused_names(&with_rule_13, SPELLING_UNREACHED).is_empty());
        });
    }

    // FR3 MF2: without an instantiated constraint, only the redeclaration
    // spelling (Rule 13) records the overload in the converted argument.
    // A committed Satisfaction root can supply that evidence independently.
    // Since Kiln WP-5026 the moved case's key is charged (`X<f>::v` reads an
    // initializer that depends on `p`); the trailing case's (`v = true`) is
    // not.
    #[test]
    fn fr3_mf2_converted_arg_lookup_refused_without_rule_13() {
        use slip_kiln::kiln::ast::written_refs::{RootTag, SubstKind, SubstOutcome};
        use slip_model::verdict::FindingKind;
        use slip_verify::compare::{Exemptions, compare_groups};

        let moved_req = "template <class U> void f(U);\n#ifdef B\nvoid f(int);\n#endif\n\
template <void (*p)(int)> struct X { static constexpr bool v = (p == &f<int>); };\n\
template <class T> requires (X<f>::v) int h(T);\n#ifndef B\nvoid f(int);\n#endif\n\
template <class T> char h(T);\nint u = sizeof(h(1));\n\
template <class T> requires (X<f>::v) int h(T) { return 0; }\n";
        let trailing_req = "void f(long);\ntemplate <class U> void f(U);\n#ifdef B\nvoid f(int);\n#endif\n\
template <void (*)(int)> struct X { static constexpr bool v = true; };\n\
template <class T> void g(T) requires (sizeof(T) > 0 && X<f>::v);\nint u = (g(1), 0);\n\
template <class T> void g(T) requires (sizeof(T) > 0 && X<f>::v) {}\n";
        for (src, invocation, unit, roots, outcome_b, charged) in [
            (
                moved_req,
                "int u = sizeof(h(1));\n",
                "template <class> requires (X<f>::v) int h(type-parameter-0-0)",
                1,
                SubstOutcome::Unsatisfied,
                Some(1),
            ),
            (
                trailing_req,
                "int u = (g(1), 0);\n",
                "template <class> void g(type-parameter-0-0) requires (sizeof(T) > 0 && X<f>::v)",
                2,
                SubstOutcome::Substituted,
                Some(0),
            ),
        ] {
            let rules = RuleTable::empty();
            let net = opts(&rules, true);
            let side_b = format!("#define B 1\n{src}");
            let no_invocation = side_b.replace(invocation, "");
            assert_uninstantiated_converted_lookup(&no_invocation, unit, &net);
            let with_satisfaction = |image: &str, outcome| {
                parse_and_tables(image, |input| {
                    let refs = &input.ast.written_refs;
                    let keys: Vec<_> = refs
                        .subst_keys()
                        .filter(|(_, key)| key.kind == SubstKind::Satisfaction)
                        .collect();
                    let [(id, key)] = keys.as_slice() else { panic!("{keys:?}") };
                    assert_eq!(key.outcome, outcome);
                    assert_eq!(key.unaccounted(), charged, "{unit} {outcome:?}");
                    assert!(refs.subst_rows(*id).is_empty());
                    assert_eq!(refs.subst_root(*id).len(), roots);
                    assert!(refs.subst_root(*id).iter().all(|root| root.tag == RootTag::Expr));

                    crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
                    let trace = audit(input, &net);
                    crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));
                    let causes: Vec<String> =
                        trace.output.causes.iter().map(|(_, c)| c.to_string()).collect();
                    assert_eq!(causes.is_empty(), charged == Some(0), "{causes:?}");
                    assert!(causes.iter().all(|c| c == "unaccounted substitution/unaccounted"));
                    let lookups: Vec<_> = trace
                        .unreached
                        .iter()
                        .filter(|n| {
                            n.kind == ExprKind::UnresolvedLookupExpr
                                && n.unit_name.as_deref() == Some(unit)
                        })
                        .collect();
                    assert_eq!(lookups.len(), 2);
                    for node in lookups {
                        assert_eq!(
                            (node.class, node.construct),
                            (Class::ReadElsewhere, Construct::SemaResolvedLookup)
                        );
                        assert_eq!(node.same_loc_reached, [ExprKind::DeclRefExpr]);
                    }
                    trace.output
                })
            };
            let pre = with_satisfaction(src, SubstOutcome::Substituted);
            let post = with_satisfaction(&side_b, outcome_b);
            let pre_groups: Vec<_> = pre.digests.groups.iter().collect();
            let post_groups: Vec<_> = post.digests.groups.iter().collect();
            let comparison = compare_groups(&pre_groups, &post_groups, &Exemptions::default())
                .expect("groups are comparable");
            let names: HashMap<_, _> = pre.names.iter().chain(&post.names).cloned().collect();
            let found: Vec<_> = comparison
                .findings
                .iter()
                .map(|f| (f.kind, names[&f.key.expect("binding finding")].as_str()))
                .collect();
            assert_eq!(found[0..2], [(FindingKind::Changed, "u"), (FindingKind::Removed, unit)]);
            if outcome_b == SubstOutcome::Unsatisfied {
                // The charged satisfaction key is derived indeterminate on each side.
                let operands = format!("{unit}::<operands>");
                let sat = format!("bindings in the satisfaction of {unit}<int>");
                let (dc, di) = (FindingKind::DerivedChanged, FindingKind::DerivedIndeterminate);
                let (o, s) = (operands.as_str(), sat.as_str());
                assert_eq!(found[2..], [(dc, o), (di, s), (di, s)]);
            } else {
                assert_eq!(
                    found[2..],
                    [(FindingKind::Added, unit), (FindingKind::Added, "f(int)")]
                );
            }
        }
    }

    // FR3 SF3 (kills O5): a declaration Kiln made by instantiation is not
    // within itself, nor is an instantiated member template within its own
    // `template_info.pattern` (`C<int>::m`), unless the owner is its own
    // explicit instantiation.
    //
    // O5 (`return true` at the match) is equivalent on the production path
    // (`SemaLookupCtx::same_exact_owner`): `owner_decl` there is a unit the
    // `UnitLocator` returned, and the locator records no extent row for a
    // declaration made by implicit instantiation or by an enclosing explicit
    // instantiation (RB7, `s2_rb7_locator_skips_implicit_instantiation_extent`),
    // so `made_by_instantiation(owner_decl)` is false unless the owner is its
    // own explicit instantiation; and a matched `d` is the owner, its pattern
    // or its template, which share the owner's lexical context and so its
    // `made_by_instantiation` answer. This test calls `decl_within_owner` on
    // owners the locator would never return, which is where O5 differs.
    #[test]
    fn fr3_sf3_owner_instantiation_not_within_owner() {
        let src = "int q(int);\ntemplate <class T> int f(T t) { return q(t) + 1; }\nint x = f(1);\n\
template <class T> struct C { template <class U> int m(U u) { return q(u); } };\n\
int y = C<int>().m(1);\n";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            let o = opts(&rules, false);
            crate::walk::run_with_reach(input, &o, |w, _, _| {
                let ast = w.ast;
                let inst_fns: Vec<DeclId> = ast
                    .decls
                    .ids()
                    .filter(|&d| {
                        ast.decls.get(d).kind() == DeclKind::Function
                            && crate::templ::made_by_instantiation(w, d)
                    })
                    .collect();
                assert_eq!(inst_fns.len(), 1, "f<int>");
                let f_int = inst_fns[0];
                assert!(!decl_within_owner(w, f_int, f_int), "SF3: f<int> is not within itself");
                let inst_tmpls: Vec<(DeclId, DeclId)> = ast
                    .decls
                    .ids()
                    .filter(|&d| crate::templ::made_by_instantiation(w, d))
                    .filter_map(|d| Some((d, ast.template_info(d)?.pattern?)))
                    .collect();
                assert!(!inst_tmpls.is_empty(), "C<int>::m's member template");
                for (tmpl, pattern) in inst_tmpls {
                    assert!(
                        !decl_within_owner(w, tmpl, pattern),
                        "SF3: instantiated {tmpl:?} must not be within its pattern {pattern:?}"
                    );
                }
                let f_pattern = ast
                    .decls
                    .ids()
                    .find(|&d| {
                        ast.decls.get(d).kind() == DeclKind::Function
                            && ast.described_template(d).is_some()
                            && !crate::templ::made_by_instantiation(w, d)
                    })
                    .expect("f's pattern");
                assert!(decl_within_owner(w, f_pattern, f_pattern), "a pattern is within itself");
            });
        });
    }

    // FR3 SF4: with the net on and a parse without `decl_extents`, every
    // unit is refused under `reach/no-extents` (not `spelling/unreached`);
    // with the extents, nothing is refused.
    #[test]
    fn fr3_sf4_no_extents_is_its_own_cause() {
        let src = "int f(int);\nint g() { return f(1); }\ntemplate <class T> int h(T t) { return f(t); }\n";
        let rules = RuleTable::empty();
        parse_and(src, |input| {
            let on = crate::digest(input, &opts(&rules, true));
            assert!(!on.names.is_empty());
            assert_eq!(on.causes.len(), on.names.len(), "SF4: every unit refused: {:?}", on.causes);
            assert!(on.causes.iter().any(|(_, c)| *c == REACH_NO_EXTENTS), "{:?}", on.causes);
            let off = crate::digest(input, &opts(&rules, false));
            assert!(
                !off.causes.iter().any(|(_, c)| *c == REACH_NO_EXTENTS || *c == SPELLING_UNREACHED),
                "net off: {:?}",
                off.causes
            );
            // A unit with no other cause gets `reach/no-extents`; one refused
            // for another cause may report either (the first cause met).
            for (k, c) in &on.causes {
                let before = off.causes.iter().find(|(o, _)| o == k).map(|(_, c)| *c);
                assert!(*c == REACH_NO_EXTENTS || Some(*c) == before, "SF4: {:?}", on.causes);
            }
        });
        parse_and_tables(src, |input| {
            let on = crate::digest(input, &opts(&rules, true));
            assert!(on.causes.is_empty(), "with extents nothing refused: {:?}", on.causes);
        });
    }

    // FR3 MF3, the fallback: an extent whose include chain is deeper than
    // `MAX_INCLUDE_DEPTH` cannot be recorded a piece per inclusion, so the
    // locator is broken and places no node: with Rule 13 off the net
    // refuses every unit (never only the enclosing `ns`), under
    // `reach/locator-broken` (FR4 SF5); with Rule 13 on nothing is
    // unaccounted and nothing is refused.
    #[test]
    fn fr3_mf3_unrecordable_extent_breaks_the_locator() {
        let depth = 66;
        let names: Vec<String> = (1..=depth).map(|i| format!("l{i}.inc")).collect();
        let mut texts: Vec<String> =
            (1..depth).map(|i| format!("#include \"l{}.inc\"\n", i + 1)).collect();
        texts.push("template <class T>\n".to_owned());
        let main = "#define B 1\nint f(int);\n#ifdef B\nchar f(long);\n#endif\n\
namespace ns {\n#include \"l1.inc\"\nrequires (sizeof(f(T())) == 1) struct S;\n}\n\
#ifndef B\nchar f(long);\n#endif\n\
namespace ns {\ntemplate <class T> requires (sizeof(f(T())) == 1) struct S {};\n}\n";
        let mut files: Vec<(&str, &str)> = vec![("main.cpp", main)];
        files.extend(names.iter().map(String::as_str).zip(texts.iter().map(String::as_str)));
        parse_files_and_tables(&files, |input| {
            let located = located_lookups(input);
            assert!(
                located.iter().all(Option::is_none),
                "broken locator places nothing: {located:?}"
            );
            let rules = RuleTable::empty();
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
            let on = crate::digest(input, &opts(&rules, true));
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));
            let refused = refused_names(&on, REACH_LOCATOR_BROKEN);
            assert_eq!(refused.len(), on.names.len(), "TU-wide refusal: {refused:?}");
            assert!(refused_names(&on, SPELLING_UNREACHED).is_empty(), "FR4 SF5: own cause");
            let on13 = crate::digest(input, &opts(&rules, true));
            assert!(refused_names(&on13, REACH_LOCATOR_BROKEN).is_empty(), "Rule 13 on");
            assert!(refused_names(&on13, SPELLING_UNREACHED).is_empty(), "Rule 13 on");
        });
    }

    // FR3: a pattern's body lookup is located to the template, not to an
    // explicit instantiation of it, whose instantiated body has the
    // pattern's locations.
    #[test]
    fn fr3_explicit_instantiation_body_does_not_take_pattern_lookups() {
        // Kiln gives an explicit instantiation the pattern's body locations;
        // a body-span row for it would tie with the pattern's (same width)
        // and win when the instantiation is recorded first. The orders: after
        // the definition, before it (declaration then definition), and an
        // explicit instantiation declaration before the definition.
        let srcs = [
            "int q(int);\ntemplate <class T> int h(T t) { return q(t) + 1; }\n\
template int h<int>(int);\n",
            "int q(int);\ntemplate <class T> int h(T);\ntemplate int h<int>(int);\n\
template <class T> int h(T t) { return q(t) + 1; }\n",
            "int q(int);\ntemplate <class T> int h(T);\nextern template int h<int>(int);\n\
template <class T> int h(T t) { return q(t) + 1; }\ntemplate int h<int>(int);\n",
        ];
        for src in srcs {
            parse_and_tables(src, |input| {
                let located = located_lookups(input);
                assert!(!located.is_empty(), "{src}");
                for l in &located {
                    assert_eq!(
                        l.as_deref(),
                        Some("template <class> int h(type-parameter-0-0)"),
                        "{src}\n{located:?}"
                    );
                }
            });
        }
    }

    // FR4 helper: the unreached audited nodes of `input` whose place's file
    // ends with `file`, as `(place, class, unit)`.
    fn unreached_in(input: &Input<'_>, file: &str) -> Vec<(String, Class, Option<String>)> {
        let rules = RuleTable::empty();
        let rep = audit(input, &opts(&rules, false));
        rep.unreached
            .iter()
            .filter(|u| u.file.ends_with(file.as_bytes()))
            .map(|u| (u.place(), u.class, u.unit_name.clone()))
            .collect()
    }

    // FR4 SF1 (kills MF3-no-inner-pieces; re-check d probe q5/n1): the
    // pieces above the common inclusion, on `hi`'s side. `S`'s extent ends
    // in `t.inc`, after `S::m`'s, which also ends there; `S`'s attribute
    // follows `m`'s tail in `t.inc`. Without `S`'s piece in `t.inc`
    // (`[0, hi]`) the attribute's `g(1)` falls back to the `#include` line,
    // which `S::m`'s piece in `main.cpp` covers more tightly, and is charged
    // to `S::m`, where it is unaccounted and refuses `S::m`. Clang:
    // `alignof(S)` is 4 in side A and 8 in side B.
    #[test]
    fn fr4_sf1_pieces_above_the_common_inclusion() {
        let main = "char g(long);\n#ifdef B\nlong long g(int);\n#endif\nstruct S { int m = (\n#include \"t.inc\"\n";
        let inc = "1); } __attribute__((aligned(sizeof(g(1)))));\n";
        for side_b in [false, true] {
            let m = format!("{}{main}", if side_b { "#define B 1\n" } else { "" });
            parse_files_and_tables(&[("main.cpp", &m), ("t.inc", inc)], |input| {
                let nodes = unreached_in(input, "t.inc");
                assert!(
                    nodes.iter().any(|(p, _, _)| p.ends_with("t.inc:1:37")),
                    "B={side_b}: the attribute's lookup is unreached: {nodes:?}"
                );
                for (place, class, unit) in &nodes {
                    assert_ne!(*class, Class::Unaccounted, "B={side_b}: {place}: {nodes:?}");
                    assert_eq!(unit.as_deref(), Some("S"), "B={side_b}: {place} is S's: {nodes:?}");
                }
                let rules = RuleTable::empty();
                let on = crate::digest(input, &opts(&rules, true));
                assert!(
                    refused_names(&on, SPELLING_UNREACHED).is_empty(),
                    "B={side_b}: nothing refused: {:?}",
                    on.causes
                );
            });
        }
    }

    // FR4 SF2 (kills Y8, macro rows taken with no covering row; re-check d
    // probe q5/n4): the class head expanded from a macro whose expansion
    // also holds a whole member (`int m = 1;`, a `by_macro` row). The
    // base-clause lookup lies in that expansion but in no row of it: the
    // search must go on to the file rows (`S`'s), not stop at the
    // expansion's rows and place nothing, which refuses the whole TU.
    #[test]
    fn fr4_sf2_macro_rows_without_a_covering_row_are_passed() {
        let src = "template <class T> struct Bx {};\nint f(int);\nchar f(long);\n#ifdef B\nshort f(short);\n#endif\n\
#define HEAD(n) struct n : Bx<decltype(f(1))> { int m = 1;\nHEAD(S) };\n";
        for side_b in [false, true] {
            let m = format!("{}{src}", if side_b { "#define B 1\n" } else { "" });
            parse_and_tables(&m, |input| {
                let located = located_lookups(input);
                assert!(!located.is_empty(), "B={side_b}");
                for l in &located {
                    assert_eq!(l.as_deref(), Some("S"), "B={side_b}: {located:?}");
                }
                let rules = RuleTable::empty();
                let on = crate::digest(input, &opts(&rules, true));
                assert!(on.causes.is_empty(), "B={side_b}: nothing refused: {:?}", on.causes);
                let tu_wide =
                    on.counters.iter().find(|c| c.name == "digest.reach.tu_wide_triggers");
                assert_eq!(tu_wide.map(|c| c.value), Some(0), "B={side_b}");
            });
        }
    }

    // FR4 SF5: the ends a locator span cannot be recorded with. A missing
    // file (an end with no file position) and an end past the file's end
    // (past every file's, and past the main file's into the next buffer,
    // which shares no inclusion with it) make `record_locator_span` return
    // `false` and record nothing; the locator is then broken
    // (`fr4_sf5_include_cycle_breaks_the_locator_under_its_own_cause`).
    #[test]
    fn fr4_sf5_unrecordable_ends_record_nothing() {
        let main = "int f(int);\nint g() { return f(1); }\n#include \"h.inc\"\n";
        let h = "int k();\n";
        parse_files_and_tables(&[("main.cpp", main), ("h.inc", h)], |input| {
            let sm = input.sm;
            let g = input
                .ast
                .decls
                .ids()
                .find(|&d| input.ast.decl_extents.rows_of(d).next().is_some())
                .expect("a declaration with an extent");
            let ext = input.ast.decl_extents.rows_of(g).next().unwrap();
            let (lo, hi) = (ext.full.lo, ext.full.hi);
            let (base, _) = inclusion_pos(sm, lo).expect("main position");
            let past_main = Loc::from_raw(base + u32::try_from(main.len()).unwrap() + 1);
            let past_all = Loc::from_raw((1u32 << 31) - 1);
            assert!(sm.offset_of(past_all).is_none(), "past every file");
            assert_ne!(
                inclusion_pos(sm, past_main).map(|(b, _)| b),
                Some(base),
                "past the main file's end"
            );
            let cases = [
                ("missing file at lo", Loc::INVALID, hi),
                ("missing file at hi", lo, Loc::INVALID),
                ("past every file's end", lo, past_all),
                ("past the main file's end", lo, past_main),
            ];
            for (what, a, b) in cases {
                let mut by_file = BTreeMap::new();
                let mut by_macro = HashMap::new();
                let ok =
                    record_locator_span(sm, a, b, LocateHit::Skipped, &mut by_file, &mut by_macro);
                assert!(!ok, "{what}: must not be recordable");
                assert!(by_file.is_empty() && by_macro.is_empty(), "{what}: nothing recorded");
            }
            assert!(
                record_locator_span(
                    sm,
                    lo,
                    hi,
                    LocateHit::Skipped,
                    &mut BTreeMap::new(),
                    &mut HashMap::new()
                ),
                "the real extent is recordable"
            );
        });
    }

    // FR4 SF5: a locator broken by an inclusion cycle the chain cannot
    // follow (a header that includes itself 66 times, deeper than
    // `MAX_INCLUDE_DEPTH`) refuses the translation unit under its own
    // cause, `reach/locator-broken`, counted by `digest.reach.locator_broken`
    // and the shard's `digest.cause.unaccounted.reach.locator_broken`, not
    // under `spelling/unreached`. With Rule 13 on nothing is unaccounted in
    // this fixture (no other orphan needs an owner), so nothing is refused.
    #[test]
    fn fr4_sf5_include_cycle_breaks_the_locator_under_its_own_cause() {
        let main = "#define B 1\nint f(int);\n#ifdef B\nchar f(long);\n#endif\n\
namespace ns {\n#include \"c.inc\"\nrequires (sizeof(f(T())) == 1) struct S;\n}\n\
#ifndef B\nchar f(long);\n#endif\n\
namespace ns {\ntemplate <class T> requires (sizeof(f(T())) == 1) struct S {};\n}\n";
        let cycle = "#if __COUNTER__ < 66\n#include \"c.inc\"\n#else\ntemplate <class T>\n#endif\n";
        parse_files_and_tables(&[("main.cpp", main), ("c.inc", cycle)], |input| {
            let located = located_lookups(input);
            assert!(!located.is_empty());
            assert!(located.iter().all(Option::is_none), "broken: places nothing: {located:?}");
            let rules = RuleTable::empty();
            let counter = |o: &Output, name: &str| {
                o.counters.iter().find(|c| c.name == name).map(|c| c.value)
            };
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
            let rep = audit(input, &opts(&rules, false));
            let on = crate::digest(input, &opts(&rules, true));
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));
            assert!(rep.locator_broken && rep.tu_wide_net);
            let refused = refused_names(&on, REACH_LOCATOR_BROKEN);
            assert_eq!(refused.len(), on.names.len(), "every unit: {:?}", on.causes);
            assert!(refused_names(&on, SPELLING_UNREACHED).is_empty(), "{:?}", on.causes);
            assert_eq!(counter(&on, "digest.reach.locator_broken"), Some(1));
            assert_eq!(counter(&on, "digest.reach.tu_wide_triggers"), Some(1));
            let shard = crate::map::counters(&on);
            let by_cause =
                shard.iter().find(|c| c.name == "digest.cause.unaccounted.reach.locator_broken");
            assert_eq!(by_cause.map(|c| c.value), Some(on.names.len() as u64), "{shard:?}");
            let on13 = crate::digest(input, &opts(&rules, true));
            assert!(on13.causes.is_empty(), "Rule 13 on: {:?}", on13.causes);
            assert_eq!(counter(&on13, "digest.reach.locator_broken"), Some(0));
        });
    }

    // FR4 N2 (kills the bound split again): the outward search from a
    // node's inclusion through each `#include` line follows as many
    // inclusions as the pieces do (`MAX_INCLUDE_DEPTH`). A lookup in a body
    // written 63 inclusions down (64 with the main file) locates to the
    // function, whose extent lies in the main file.
    #[test]
    fn fr4_n2_outward_search_follows_the_whole_include_chain() {
        let depth = MAX_INCLUDE_DEPTH - 1;
        let names: Vec<String> = (1..=depth).map(|i| format!("l{i}.inc")).collect();
        let mut texts: Vec<String> =
            (1..depth).map(|i| format!("#include \"l{}.inc\"\n", i + 1)).collect();
        texts.push("f(t)\n".to_owned());
        let main =
            "int f(int);\ntemplate <class T> int g(T t) {\nreturn\n#include \"l1.inc\"\n;\n}\n";
        let mut files: Vec<(&str, &str)> = vec![("main.cpp", main)];
        files.extend(names.iter().map(String::as_str).zip(texts.iter().map(String::as_str)));
        parse_files_and_tables(&files, |input| {
            let located = located_lookups(input);
            assert!(!located.is_empty());
            for l in &located {
                assert_eq!(
                    l.as_deref(),
                    Some("template <class> int g(type-parameter-0-0)"),
                    "{located:?}"
                );
            }
        });
    }

    // FR4 SF3 helper: every unreached `UnresolvedLookupExpr` of `input` as
    // `(line:col, p1, sema)`: `p1` is the site-9 arm's precondition (an
    // orphan with no dependence, unowned, with an unowned non-dependent
    // `DeclRefExpr` after it at its location), `sema` is
    // `is_sema_resolved_lookup` under the unit state the audit gives it, or
    // under `state` when given.
    #[allow(clippy::many_single_char_names)]
    fn sema_resolved_ules(
        input: &Input<'_>,
        state: Option<UnitStatus>,
    ) -> Vec<(String, bool, bool)> {
        let rules = RuleTable::empty();
        let o = opts(&rules, false);
        crate::walk::run_with_reach(input, &o, |w, written, _| {
            let mut reach = w.reach.take().expect("the reach record is on");
            reach.seal();
            let w: &Walk<'_> = w;
            let ast = w.ast;
            let expr_parents = index_expr_parents(ast);
            let expr_owners = ExprOwnerMap::build(ast);
            let (reached_at_loc, _) = index_reached(w, &reach);
            let nondep = index_nondep_declrefs(ast, &expr_parents);
            let locator = UnitLocator::build(w, written);
            let ctx = SemaLookupCtx {
                w,
                reach: &reach,
                expr_parents: &expr_parents,
                expr_owners: &expr_owners,
                reached_at_loc: &reached_at_loc,
                nondep_declrefs_at_loc: &nondep,
                locator: &locator,
            };
            let mut v = Vec::new();
            for raw in 1..=ast.exprs.len() as u32 {
                let e = ExprId::new(raw);
                let n = ast.exprs.get(e);
                if n.kind() != ExprKind::UnresolvedLookupExpr || reach.contains(e) {
                    continue;
                }
                let loc = n.loc();
                let owner = locator.unit_at(w, loc);
                let unit_state = state.unwrap_or(match owner {
                    None => UnitStatus::NoOwner,
                    Some((_, i)) if written[i].cause().is_some() => UnitStatus::Indeterminate,
                    Some((_, i)) if written[i].templated_stream => UnitStatus::Templated,
                    Some(_) => UnitStatus::NonTemplated,
                });
                let p1 = expr_parent_chain(e, &expr_parents).is_empty()
                    && n.deps().is_none()
                    && expr_owners.is_unowned(e)
                    && nondep.get(&loc).is_some_and(|rs| {
                        rs.iter().any(|&r| r.index() > e.index() && expr_owners.is_unowned(r))
                    });
                let same = reached_at_loc.get(&loc).map_or(&[][..], Vec::as_slice);
                let sema = is_sema_resolved_lookup(
                    &ctx,
                    e,
                    n.kind(),
                    n.deps(),
                    loc,
                    same,
                    owner,
                    unit_state,
                );
                let lc = w.sm.line_col(loc).map(|p| format!("{}:{}", p.line, p.col));
                v.push((lc.unwrap_or_default(), p1, sema));
            }
            v
        })
    }

    // FR4 helper: the `(class, construct)` the audit gives each unreached
    // audited node at `line:col` of `main.cpp`.
    fn classes_at(input: &Input<'_>, lc: &str) -> Vec<(Class, Construct)> {
        let rules = RuleTable::empty();
        let rep = audit(input, &opts(&rules, false));
        rep.unreached
            .iter()
            .filter(|u| u.place() == format!("main.cpp:{lc}"))
            .map(|u| (u.class, u.construct))
            .collect()
    }

    const SF3_LIB: &str = "namespace lib { struct X {};\n#ifndef B\nint make(X);\n#endif\n}\n\
template <class T> int make(T);\nlib::X x;\n";

    // FR4 SF3 (kills O2, the same-owner arm of the third disjunct accepted
    // in any unit state; re-check d): the arm that reads an orphan lookup
    // through an unreached non-dependent `DeclRefExpr` of the same owner is
    // for a non-templated unit alone (an evaluated constant expression the
    // walk reads whole). In a templated unit's lambda inside a dependent
    // `decltype` (gate pair `indeterminate/_/operands-dependent-lambda`) the
    // replacement is not read, and only the unit's own cause accounts the
    // node (`unit_already_indeterminate`). The arm is not dead: under
    // `NonTemplated` the same nodes are accepted.
    #[test]
    fn fr4_sf3_same_owner_arm_is_for_non_templated_units_only() {
        let body = "template <int N> struct W2 { int f() { return N; } };\n\
template <class T> int fl(T t) {\n  decltype(t, [] { return W2<sizeof(make(x))>(); }(), 0) l = 0;\n  return l;\n}\n\
template <class T> struct SL { decltype(T(), [] { return W2<sizeof(make(x))>(); }(), 0) m; };\n";
        for side in ["\n", "#define B 1\n"] {
            let src = format!("{side}{SF3_LIB}{body}");
            parse_and_tables(&src, |input| {
                let real = sema_resolved_ules(input, None);
                let tmpl = sema_resolved_ules(input, Some(UnitStatus::Templated));
                let plain = sema_resolved_ules(input, Some(UnitStatus::NonTemplated));
                for lc in ["11:37", "14:68"] {
                    let at = |v: &[(String, bool, bool)]| {
                        v.iter().filter(|(l, _, _)| l == lc).map(|&(_, _, s)| s).collect::<Vec<_>>()
                    };
                    assert_eq!(at(&real), vec![false], "{lc}: {real:?}");
                    assert_eq!(at(&tmpl), vec![false], "{lc}: templated: {tmpl:?}");
                    assert_eq!(at(&plain), vec![true], "{lc}: non-templated: {plain:?}");
                    assert_eq!(
                        classes_at(input, lc),
                        vec![(Class::ReadElsewhere, Construct::UnitAlreadyIndeterminate)],
                        "{lc}"
                    );
                }
            });
        }
    }

    // FR4 SF3 (kills MF2-nosite9, MF2-site9-anyunit and Y1, the site-9 proof
    // dropped, true for any entry, or true for any unit's entry at the
    // location; re-check d): an unowned orphan with an unowned replacement
    // (the site-9 arm's precondition) is accepted only through a site-9
    // entry written into its owner's unit or an enclosing one. In a class
    // template's `vector_size` and a function template's `_BitInt` width in
    // a macro (gate pairs `differ/_/operands-spec-vector-size`,
    // `indeterminate/_/operands-spec-a3-bitint-macro`) the entry at the
    // lookup's location is the specialisation's own row (`VD<lib::X>::v`,
    // `c37<lib::X>`), not the pattern's: the site-9 arm refuses, and the
    // node is accounted otherwise (the reached pattern lookup at its
    // location; the pattern unit's own cause). Control: a non-templated
    // `_BitInt` width (`differ/_/operands-bit-int`) is accepted through the
    // site-9 arm.
    //
    // WP-218: since Kiln WP-3784 a `vector_size` and a `_BitInt` width keep
    // their written expressions (`TypeView::Vector::size_expr`,
    // `TypeView::BitInt::width_expr`), so the lookups there are owned and no
    // longer orphans: the site-9 arm's precondition fails, and the three are
    // accounted as before (the two templated ones by the same class, the
    // control as a resolved lookup with its site-9 record). The control of
    // the arm itself is now an explicit instantiation's `noexcept`, still an
    // orphan with an unowned replacement, accepted through the site-9 arm
    // (as in `fr4m_sf1_qualified_site9_names_are_recorded`).
    #[test]
    fn fr4_sf3_site9_proof_is_the_owners_chain_only() {
        let vd = "template <int N> struct W2 { int f() { return N; } };\n\
template <class T> struct VD { typedef int v __attribute__((vector_size(sizeof(make(T())) * 4))); v m; };\n\
VD<lib::X> vd;\n";
        let bitint = "#define CAST(w, v) ((_BitInt(w))(v))\n\
template <class T> int c37(T t) { return (int)CAST(sizeof(make(t)) * 8, 1); }\nint u37 = c37(x);\n";
        let control = "_BitInt(sizeof(make(x)) * 8) bi = 0;\n";
        let ei = "template <class T> void g1(T) noexcept(true) {}\n\
template void g1<int>(int) noexcept(sizeof(make(x)) >= 1);\n";
        let cases = [
            (vd, "10:80", (Class::InstantiationCopy, Construct::PatternCopySameLoc)),
            (bitint, "10:47", (Class::ReadElsewhere, Construct::UnitAlreadyIndeterminate)),
        ];
        for side in ["\n", "#define B 1\n"] {
            for (body, lc, class) in cases {
                let src = format!("{side}{SF3_LIB}{body}");
                parse_and_tables(&src, |input| {
                    let ules = sema_resolved_ules(input, None);
                    let at: Vec<_> = ules.iter().filter(|(l, _, _)| l == lc).collect();
                    assert!(!at.is_empty(), "{lc}: {ules:?}");
                    assert!(at.iter().all(|(_, p1, _)| !p1), "{lc}: owned since WP-3784: {ules:?}");
                    assert!(at.iter().all(|(_, _, s)| !s), "{lc}: no site-9 proof: {ules:?}");
                    let classes = classes_at(input, lc);
                    assert!(
                        !classes.is_empty() && classes.iter().all(|&c| c == class),
                        "{lc}: {classes:?}"
                    );
                });
            }
            let src = format!("{side}{SF3_LIB}{control}");
            parse_and_tables(&src, |input| {
                let ules = sema_resolved_ules(input, None);
                let at: Vec<_> = ules.iter().filter(|(l, _, _)| l == "9:16").collect();
                assert_eq!(at.len(), 1, "{ules:?}");
                assert!(!at[0].1 && at[0].2, "control: owned, with its site-9 record: {ules:?}");
                assert_eq!(
                    classes_at(input, "9:16"),
                    vec![(Class::ReadElsewhere, Construct::SemaResolvedLookup)],
                    "control"
                );
            });
            let src = format!("{side}{SF3_LIB}{ei}");
            parse_and_tables(&src, |input| {
                let ules = sema_resolved_ules(input, None);
                let at: Vec<_> = ules.iter().filter(|(l, _, _)| l == "10:44").collect();
                assert_eq!(at.len(), 1, "{ules:?}");
                assert!(at[0].1 && at[0].2, "ei: accepted through site-9: {ules:?}");
            });
        }
    }

    // WP-218 fix round 1 (review SF-3; kills MF2-nosite9, MF2-site9-anyunit
    // and Y1-site9-anyunit-at-loc by a lib test, where before only
    // `reach_gate_all_pairs` caught them, as a move between two accounted
    // classes): in an alias template's synthesized deduction guide
    // (`differ/_/k6-tu-alias-mig-fn`) the lookup of `tweak` in the
    // `explicit` of the guide it is made from (18:29) is an unowned orphan
    // with an unowned replacement after it (the site-9 arm's precondition
    // holds), and the site-9 entries at its location are written into the
    // synthesized guide's units, not the owner's chain. The arm must refuse
    // it (without the proof, with any unit's entry, or with any entry at
    // the location it would accept it), and the node is accounted as the
    // pattern's copy at the same location.
    #[test]
    fn wp218_fr1_site9_proof_is_the_owners_entry_in_alias_guides() {
        let body = "constexpr bool tweak(...) { return false; }\n\
namespace old { template <class T> constexpr bool tweak(const T&) { return true; } }\n\
#ifndef B\nnamespace old { struct X {}; }\n#else\nnamespace nu { struct X {}; }\n#endif\n\
template <class T> struct G { G(T); template <class U> G(U, int = 0); };\n\
template <class U> explicit(tweak(U{})) G(U) -> G<long>;\n\
template <class T> using GA = G<T>;\n\
#ifndef B\nGA v1 = old::X{};\n#else\nGA v1 = nu::X{};\n#endif\n";
        for side in ["\n", "#define B 1\n"] {
            // Line 18 as in the pair's `t.cpp`.
            let src = format!("{side}{}{body}", "\n".repeat(8));
            parse_and_tables(&src, |input| {
                let ules = sema_resolved_ules(input, None);
                let at: Vec<_> = ules.iter().filter(|(l, _, _)| l == "18:29").collect();
                assert!(!at.is_empty(), "{ules:?}");
                assert!(at.iter().all(|(_, p1, _)| *p1), "site-9 precondition: {ules:?}");
                assert!(at.iter().all(|(_, _, s)| !s), "no site-9 proof in the owner: {ules:?}");
                let classes = classes_at(input, "18:29");
                assert!(
                    !classes.is_empty()
                        && classes.iter().all(
                            |&c| c == (Class::InstantiationCopy, Construct::PatternCopySameLoc)
                        ),
                    "{classes:?}"
                );
            });
        }
    }

    // Re-check e SF1 (kills E2, the site-9 record kept for unqualified names
    // only; probes q2/bitint_* and q2/ei_noexcept_*): the site-9 record is the
    // written name's location even when the name is qualified, so the orphan
    // `UnresolvedLookupExpr` of `NA::NB::make(x)` and of `::make(x)` in a
    // `_BitInt` width and in an explicit instantiation's `noexcept` is
    // accepted through the site-9 arm. Clang: `sizeof(make(x))` is 4 in side
    // A and 1 in side B, in both forms.
    #[test]
    fn fr4m_sf1_qualified_site9_names_are_recorded() {
        let lib = "namespace lib { struct X {}; }\nnamespace NA { namespace NB {\n\
template <class T> char make(T);\n#ifndef B\nint make(lib::X);\n#endif\n} }\n\
template <class T> char make(T);\n#ifndef B\nint make(lib::X);\n#endif\nlib::X x;\n";
        for q in ["NA::NB::", "::"] {
            let bitint = format!("_BitInt(sizeof({q}make(x)) * 8) bi = 0;\n");
            let ei = format!(
                "template <class T> void g1(T) noexcept(true) {{}}\n\
template void g1<int>(int) noexcept(sizeof({q}make(x)) >= 1);\n"
            );
            for body in [&bitint, &ei] {
                for side in ["", "#define B 1\n"] {
                    let src = format!("{side}{lib}{body}");
                    let (line, text) = src
                        .lines()
                        .enumerate()
                        .find(|(_, l)| l.contains(&format!("{q}make(x)")))
                        .expect("the probed line");
                    let col = text.find(&format!("{q}make(x)")).unwrap() + q.len() + 1;
                    let lc = format!("{}:{col}", line + 1);
                    parse_and_tables(&src, |input| {
                        let ules = sema_resolved_ules(input, None);
                        let at: Vec<_> = ules.iter().filter(|(l, _, _)| *l == lc).collect();
                        assert!(!at.is_empty(), "{src}\n{lc}: {ules:?}");
                        // WP-218: since Kiln WP-3784 the `_BitInt` width is
                        // owned (`width_expr`), no orphan; the site-9 record
                        // is kept all the same. The explicit instantiation's
                        // `noexcept` is still an orphan accepted through the
                        // site-9 arm.
                        let orphan = body.contains("noexcept");
                        assert!(
                            at.iter().all(|(_, p1, s)| *p1 == orphan && *s),
                            "{src}\n{lc}: site-9 record (orphan {orphan}): {ules:?}"
                        );
                        let rules = RuleTable::empty();
                        audit(input, &opts(&rules, false))
                            .check_accounted()
                            .unwrap_or_else(|e| panic!("{src}\n{e:?}"));
                    });
                }
            }
        }
    }

    // Re-check e SF2 (probe q3/b_node_64): a node 64 inclusions below a
    // declaration in the main file, whose extent the locator records. The
    // outward search gives up at `MAX_INCLUDE_DEPTH` before reaching the
    // main file, so the node is unplaced because the chain could not be
    // followed: the net refuses the TU under `reach/locator-broken`, counted
    // by `digest.reach.locator_broken`, not under `spelling/unreached`. At 63
    // the node is placed (`fr4_n2_outward_search_follows_the_whole_include_chain`).
    #[test]
    fn fr4m_sf2_outward_search_giving_up_breaks_the_locator() {
        let depth = MAX_INCLUDE_DEPTH;
        let names: Vec<String> = (1..=depth).map(|i| format!("l{i}.inc")).collect();
        let mut texts: Vec<String> =
            (1..depth).map(|i| format!("#include \"l{}.inc\"\n", i + 1)).collect();
        texts.push("f(T())\n".to_owned());
        let main = "#define B 1\nint f(int);\n#ifdef B\nchar f(long);\n#endif\n\
int other(int);\nint keep() { return other(1); }\n\
namespace ns {\ntemplate <class T> requires (sizeof(\n#include \"l1.inc\"\n) == 1) struct S;\n}\n\
namespace ns {\ntemplate <class T> requires (sizeof(f(T())) == 1) struct S {};\n}\n";
        let mut files: Vec<(&str, &str)> = vec![("main.cpp", main)];
        files.extend(names.iter().map(String::as_str).zip(texts.iter().map(String::as_str)));
        parse_files_and_tables(&files, |input| {
            let rules = RuleTable::empty();
            let counter = |o: &Output, name: &str| {
                o.counters.iter().find(|c| c.name == name).map(|c| c.value)
            };
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(true));
            let rep = audit(input, &opts(&rules, false));
            let on = crate::digest(input, &opts(&rules, true));
            crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));
            assert!(rep.locator_broken && rep.tu_wide_net, "gave up: broken");
            let refused = refused_names(&on, REACH_LOCATOR_BROKEN);
            assert_eq!(refused.len(), on.names.len(), "every unit: {:?}", on.causes);
            assert!(refused_names(&on, SPELLING_UNREACHED).is_empty(), "{:?}", on.causes);
            assert_eq!(counter(&on, "digest.reach.locator_broken"), Some(1));
        });
    }

    // Re-check e SF3 (kills E5, the skipped `Derived` owner's unrecordable
    // extent ignored): a bodyless declaration whose extent crosses more
    // inclusions than `MAX_INCLUDE_DEPTH`, its unit `Derived` (skipped), still
    // breaks the locator. Ignored, the unrecorded `Skipped` row would let the
    // enclosing `ns` take the nodes inside it, which M3 forbids.
    #[test]
    fn fr4m_sf3_skipped_derived_unrecordable_extent_breaks_the_locator() {
        let depth = 66;
        let names: Vec<String> = (1..=depth).map(|i| format!("l{i}.inc")).collect();
        let mut texts: Vec<String> =
            (1..depth).map(|i| format!("#include \"l{}.inc\"\n", i + 1)).collect();
        texts.push("template <class T>\n".to_owned());
        let main = "int f(int);\nnamespace ns {\nint g() { return f(1); }\n\
#include \"l1.inc\"\nrequires (sizeof(f(T())) == 4) struct S;\n}\n";
        let mut files: Vec<(&str, &str)> = vec![("main.cpp", main)];
        files.extend(names.iter().map(String::as_str).zip(texts.iter().map(String::as_str)));
        parse_files_and_tables(&files, |input| {
            let rules = RuleTable::empty();
            let o = opts(&rules, false);
            crate::walk::run_with_reach(input, &o, |w, written_ref, output| {
                let names: HashMap<Digest, &str> =
                    output.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
                let all: Vec<&str> =
                    written_ref.iter().map(|u| names.get(&u.key).copied().unwrap_or("?")).collect();
                let is_s = |u: &Written| names.get(&u.key).is_some_and(|n| n.contains("ns::S"));
                assert!(written_ref.iter().any(is_s), "{all:?}");
                let mut written = written_ref.to_vec();
                for u in &mut written {
                    if is_s(u) {
                        u.class = slip_model::digests::GroupClass::Derived;
                    }
                }
                // Control: without `S`'s units only `S`'s extent could break it.
                let without: Vec<Written> =
                    written_ref.iter().filter(|u| !is_s(u)).cloned().collect();
                assert!(!UnitLocator::build(w, &without).broken, "without S: {all:?}");
                assert!(UnitLocator::build(w, &written).broken, "skipped: broken: {all:?}");
            });
        });
    }

    /// Whether `t` is, through its sugar, a class template argument deduction
    /// placeholder with nothing deduced (a dependent one is
    /// `QualType::DEPENDENT`, a deduced one the type).
    fn undeduced_ctad(ast: &Ast, mut t: QualType) -> bool {
        use slip_kiln::kiln::ast::types::TypeView;
        loop {
            match ast.types.view(t.ty()) {
                TypeView::Elaborated { named, .. } => t = named,
                TypeView::Paren(inner) => t = inner,
                TypeView::Attributed { modified, .. } => t = modified,
                TypeView::DeducedTemplateSpecialization { deduced, .. } => {
                    return deduced.is_none();
                }
                _ => return false,
            }
        }
    }

    /// The name expressions Kiln typed with an undeduced placeholder: how many
    /// are a non-type template parameter as an argument of its own template's
    /// injected class name, and how many are anything else. The first have the
    /// parameter's declared type, as they should, and stand at its declaration:
    /// no source text wrote them (WP-784).
    fn undeduced_names(ast: &Ast) -> (usize, usize) {
        use slip_kiln::kiln::ast::expr::ExprKind;
        let (mut injected, mut others) = (0, 0);
        for e in crate::walk::all_exprs(ast) {
            let node = ast.exprs.get(e);
            if !matches!(node.kind(), ExprKind::DeclRefExpr | ExprKind::MemberExpr)
                || !undeduced_ctad(ast, node.ty())
            {
                continue;
            }
            let own_argument = node.kind() == ExprKind::DeclRefExpr
                && DeclId::try_new(node.a()).is_some_and(|d| {
                    let decl = ast.decls.get(d);
                    decl.kind() == DeclKind::NonTypeTemplateParm
                        && decl.ty() == Some(node.ty())
                        && decl.loc() == node.loc()
                });
            if own_argument { injected += 1 } else { others += 1 }
        }
        (injected, others)
    }

    /// Whether Kiln typed a name expression with an undeduced placeholder,
    /// other than [`undeduced_names`]' own arguments.
    fn undeduced_name(ast: &Ast) -> bool {
        undeduced_names(ast).1 > 0
    }

    /// Whether Kiln recorded a new-expression's allocated type as an undeduced
    /// placeholder.
    fn undeduced_new(ast: &Ast) -> bool {
        use slip_kiln::kiln::ast::expr::ExprKind;
        crate::walk::all_exprs(ast).any(|e| {
            ast.exprs.get(e).kind() == ExprKind::CXXNewExpr
                && undeduced_ctad(ast, ast.exprs.new_extra(e).allocated_ty)
        })
    }

    /// WP-784: a class template whose parameter has a placeholder type names
    /// itself with that parameter as the argument, and Kiln gives the argument
    /// the parameter's declared type. That is the only name expression an
    /// undeduced placeholder is right for. The guard deleted here refused the
    /// whole translation unit for it.
    #[test]
    fn wp784_only_a_parameter_in_its_own_injected_name_has_a_placeholder_type() {
        let head = "template <class T> struct F { T v; constexpr F(T t) : v(t) {} };\n";
        let count = |body: &str| {
            parse_and_tables(&format!("{head}{body}"), |input| undeduced_names(input.ast))
        };
        for (body, injected) in [
            ("template <F X> struct W { W *p; };\n", 1),
            ("template <F X> struct W { W *p; };\nauto n = W<1>{};\n", 1),
            ("template <F X> struct W { int m() { return X.v; } };\nint n = W<1>{}.m();\n", 1),
            ("template <F... X> struct W { W *p; };\n", 1),
            ("struct O { template <F X> struct W { W *p; }; };\n", 1),
            ("template <F X, class T> struct W;\ntemplate <F X> struct W<X, int> { W *p; };\n", 1),
            ("template <F X> struct W { static constexpr auto n = X.v; };\nauto n = W<1>::n;\n", 0),
            ("template <F X> constexpr auto f() { return X.v; }\nauto n = f<1>();\n", 0),
            ("template <F X> constexpr auto n = X.v;\nauto m = n<1>;\n", 0),
            ("template <auto X> struct W { W *p; };\nauto n = W<F(1)>{};\n", 0),
        ] {
            assert_eq!(count(body), (injected, 0), "{body}");
        }
    }

    /// The guards of the former ledger rows 80 and 81 are gone (WP-784). What
    /// they read is still asserted here and in the two tests below, so that a
    /// front end that loses the types again fails a test: a reference to a
    /// variable template specialization (row 80: namespace scope and static
    /// member) has the deduced type, and so has everything beside it.
    #[test]
    fn wp218_fr1_var_template_ctad_record() {
        let head = "template <class T> struct H2 { H2(T) {} };\n";
        let gate = |body: &str| {
            parse_and_tables(&format!("{head}{body}"), |input| undeduced_name(input.ast))
        };
        // Kiln WP-3912 (pin 7445c40de): variable template specializations with
        // CTAD placeholders deduce their type when named, so none of these
        // shapes has the record row 80 was about.
        assert!(!gate("template <class T> inline H2 vt2 = T{};\nauto *use = &vt2<int>;\n"));
        assert!(!gate(
            "struct SM { template <class T> static inline H2 vt2 = T{}; };\n\
             auto *use = &SM::vt2<int>;\n"
        ));
        assert!(!gate("H2 x = 1;\nauto *p = &x;\nauto y = H2(2);\n"));
        assert!(!gate(
            "template <class T> void f(T t) { H2 h = t; auto *p = &h; (void)H2(t); }\n\
             void g() { f(1); }\n"
        ));
        assert!(!gate("template <class T> inline H2 vt2 = T{};\n"));
        // WP-218 fix round 2, SF-1: the `MemberExpr` path (M4) — also fixed by Kiln WP-3912.
        assert!(!gate(
            "struct SM { template <class T> static inline H2 v = T{}; };\n\
             SM sm;\nauto *use = &sm.v<int>;\n"
        ));
        // WP-218 fix round 2, MF-1: class template argument deduction
        // through a template template parameter in a pattern is valid code
        // that Kiln types with `deduced` `None` (not dependent); the gate
        // reads name expressions only, so none of these trips it. L5 (and
        // instantiated), L16 (braces and `new`; its `new TT(i)` trips row
        // 81's gate since fix round 3, `wp218_fr2_ctad_record_shapes`), L15
        // (libc++ 19 `ranges::to`'s `_Deducer`, which `<ranges>` holds in
        // C++23).
        assert!(!gate(
            "template <template <class> class TT> auto mk(int i) { return TT(i); }\n\
             auto m = mk<H2>(1);\n"
        ));
        assert!(!gate(
            "template <template <class> class TT> void g(int i) { (void)TT{i}; delete new TT(i); }\n"
        ));
        assert!(!gate(
            "template <template <class...> class C, class R> struct Deducer {\n\
             static constexpr auto f() {\n\
             if constexpr (requires { C(R{}); }) { using Res = decltype(C(R{})); return Res{0}; }\n\
             else { return 0; }\n}\n};\n"
        ));
    }

    /// The records of the former ledger rows 80 and 81 over the shapes of
    /// WP-218 review b (Q2), fix round 2's variants, re-check c's and fix
    /// round 3's. No shape has either record any more, and what follows says
    /// which had one, and why, when the guards still read it ("trips"). Kiln's
    /// record decided each: a name expression (`DeclRefExpr`, `MemberExpr`)
    /// typed with an undeduced placeholder trips row 80's gate (the row-80
    /// defect, where clang 19 has the deduced type), and a new-expression
    /// whose allocated type is one trips row 81's (re-check c WA-1: the call
    /// around it binds at the definition). Nothing else trips either.
    /// Negative controls are valid code that clang 19 and Kiln type alike:
    /// the template template parameter shapes other than `new`
    /// (`CXXUnresolvedConstructExpr` with `deduced` `None`, MF-1), dependent
    /// and deduced placeholders, a non-dependent `new`, and the correctly
    /// typed explicit specialization and class template static member (M13,
    /// M14; `.build/review-218/b/clang/q2.cpp` V=1, V=2). Variants V1 to V7
    /// are `.build/impl-218-fr2/v/ttp.cpp`; c-V* are re-check c's
    /// (`.build/review-218/c/clang/q1.cpp`, in which Kiln picks the other
    /// overload or constraint with no error, or rejects); W* are fix round
    /// 3's (`.build/impl-218-fr3/v/newctad.cpp`, each checked with clang 19);
    /// D*, R* and fix round 4's MF-1 and X1 to X6 are re-check d's and its
    /// fix round's (`.build/review-218/d/clang/d.cpp`, `zz_review218d_r.cpp`
    /// at `refs/archive/review-218d`; `.build/impl-218-fr4/`).
    /// `new TT(i)` (L16, W5) trips row 81 though Kiln binds it right (it is
    /// type-dependent there): the guard's known over-refusal; so does R3.
    #[test]
    #[allow(clippy::too_many_lines, reason = "tables of 91 shapes, each a line of C++")]
    fn wp218_fr2_ctad_record_shapes() {
        let head = "template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };\n\
                    template <class T> struct H2c { constexpr H2c(T) {} };\n";
        let vt = "template <class T> inline H2 vt2 = T{};\n";
        let hv = "template <class T> struct H2v { using value_type = T; T t; constexpr H2v(T x) : t(x) {} };\ntemplate <class T> inline H2v vt2v = T{};\n";
        let pk = "long pick(const void *);\nint pick(H2<int> *);\n";
        let sm = "struct SM { template <class T> static inline H2 v = T{}; };\n";
        let trips: &[(&str, String)] = &[
            ("M1", format!("{vt}template <class T> auto *g() {{ return &vt2<int>; }}\nauto *use = g<int>();\n")),
            ("M2", format!("{vt}using U = decltype(vt2<int>);\nU *use = nullptr;\n")),
            ("M3", format!("{vt}template <auto *P> struct S {{}};\nS<&vt2<int>> use;\n")),
            ("M4", format!("{sm}SM sm;\nauto *use = &sm.v<int>;\n")),
            ("M5", format!("{vt}auto &use = vt2<int>;\n")),
            ("M6", "template <class T> inline const H2 vt2 = T{};\nauto *use = &vt2<int>;\n".to_owned()),
            ("M7", "struct SM { template <class T> static constexpr H2 v = T{}; };\nauto *use = &SM::v<int>;\n".to_owned()),
            ("M8", "template <class T> using HA = H2<T>;\ntemplate <class T> inline HA vt2 = T{};\nauto *use = &vt2<int>;\n".to_owned()),
            ("M9", "namespace n { template <class T> struct Q { Q(T) {} }; }\ntemplate <class T> inline n::Q vt2 = T{};\nauto *use = &vt2<int>;\n".to_owned()),
            ("M10", "namespace n { template <class T> struct Q { Q(T) {} }; }\nusing n::Q;\ntemplate <class T> inline Q vt2 = T{};\nauto *use = &vt2<int>;\n".to_owned()),
            ("M11", format!("{vt}void f(const void * = &vt2<int>);\nvoid u() {{ f(); }}\n")),
            ("M12", format!("{vt}constexpr auto use = sizeof(&vt2<int>);\n")),
            ("M15", format!("{vt}constexpr bool use = requires {{ vt2<int>; }};\n")),
            ("M16", "namespace n { template <class T> inline H2 vt2 = T{}; }\nauto *use = &n::vt2<int>;\n".to_owned()),
            ("V3 using-declaration in a class", "struct B { template <class T> static inline H2 v = T{}; };\nstruct D : B { using B::v; };\nauto *use = &D::v<int>;\n".to_owned()),
            ("V4 member access through ->", format!("{sm}SM *ps = nullptr;\nauto *use = &ps->v<int>;\n")),
            ("V7 row 80 inside a TTP CTAD", format!("{vt}template <template <class> class TT> auto mix() {{ return TT(&vt2<int>); }}\nauto mm = mix<H2>();\n")),
            // Re-check c (row 80): Kiln picks the other overload or
            // constraint with no error, so a miss by the gate is silent.
            ("c-V7 requires-expression in a concept", format!("{hv}template <class T> concept C = requires {{ typename decltype(vt2v<T>)::value_type; }};\ntemplate <class T> requires C<T> int pick(T) {{ return 1; }}\nlong pick(...) {{ return 2; }}\nauto use = pick(1);\n")),
            ("c-V8 SFINAE in a return type", format!("{hv}template <class T> auto f(T) -> decltype(sizeof(vt2v<T>), 0) {{ return 0; }}\nlong f(...) {{ return 0; }}\nauto use = f(1);\n")),
            ("c-V13 type-constraint", format!("{hv}template <class T> concept D = __is_same(typename decltype(vt2v<T>)::value_type, T);\ntemplate <D T> int pick(T) {{ return 1; }}\nlong pick(...) {{ return 2; }}\nauto use = pick(1);\n")),
            // Fix round 3: a parenthesized declarator with a deduced class
            // type. clang 19 rejects it; GCC 14 accepts it, and the standard
            // only requires the declared type to be cv `T` (re-check d N-1),
            // so it is a known difference from clang 19, not a proven
            // accepts-invalid (batch item 33, for Kiln WP-3824's list).
            // Kiln accepts it with 0 errors and records the bare
            // placeholder, no `Paren` sugar, so row 80 refuses it.
            ("FR3-P0 parenthesized variable template declarator (clang 19 rejects, GCC 14 accepts)", "template <class T> inline H2 (vt2p) = T{};\nauto *use = &vt2p<int>;\n".to_owned()),
            ("FR3-P1 parenthesized static member declarator (clang 19 rejects, GCC 14 accepts)", "struct SM { template <class T> static inline H2 (v) = T{}; };\nauto *use = &SM::v<int>;\n".to_owned()),
            // Fix round 4, N-3 (re-check d R1; batch item 30, Kiln WP-3916):
            // a range-for loop variable with class template argument
            // deduction over a dependent range in a pattern is recorded with
            // `deduced` `None`, not `DEPENDENT`. Kiln binds `pick(&h)` at the
            // definition (and rejects valid code when `pick(H2<int> *)` is
            // declared too); the `DeclRefExpr` `h` trips row 80. Side A here.
            ("R1 range-for CTAD over a dependent range", "long pick(const void *);\ntemplate <class T> auto f(T t) { T a[1] = {t}; for (H2 h : a) return pick(&h); return decltype(pick(&*new H2<int>(1))){}; }\nauto use = f(1);\n".to_owned()),
        ];
        // Row 81 (re-check c WA-1 and fix round 3's variants): a
        // new-expression's allocated type with `deduced` `None`.
        let trips81: &[(&str, String)] = &[
            ("c-V20 call argument", format!("{pk}template <class T> auto f(T t) {{ return pick(new H2(t)); }}\nauto use = f(1);\n")),
            ("c-V21 overload declared after the template", "long pick(const void *);\ntemplate <class T> auto f(T t) { return pick(new H2(t)); }\nint pick(H2<int> *);\nauto use = f(1);\n".to_owned()),
            ("c-V30 braces", format!("{pk}template <class T> auto f(T t) {{ return pick(new H2{{t}}); }}\nauto use = f(1);\n")),
            ("W1 decltype", format!("{pk}template <class T> auto f(T t) {{ using R = decltype(pick(new H2(t))); return R{{}}; }}\nauto use = f(1);\n")),
            ("W2 sizeof", "template <unsigned long N> struct Tag {};\nchar pick(const void *);\nlong long pick(H2<int> *);\ntemplate <class T> auto f(T t) { return Tag<sizeof(pick(new H2(t)))>{}; }\nauto use = f(1);\n".to_owned()),
            ("W3 placement new", format!("struct Arena {{}};\nvoid *operator new(decltype(sizeof 0), Arena &);\n{pk}template <class T> auto f(T t, Arena &a) {{ return pick(new (a) H2(t)); }}\nArena ar;\nauto use = f(1, ar);\n")),
            ("W5 new TT(i) chosen from (over-refusal)", format!("{pk}template <template <class> class TT> auto f(int i) {{ return pick(new TT(i)); }}\nauto use = f<H2>(1);\n")),
            ("W7 inside a braced-init list argument", "long pick(const void *);\nint pick(H2<int> *const &);\ntemplate <class T> auto f(T t) { return pick({new H2(t)}); }\nauto use = f(1);\n".to_owned()),
            ("W8 generic lambda", format!("{pk}auto l = [](auto t) {{ return pick(new H2(t)); }};\nauto use = l(1);\n")),
            ("W9 class template member function", format!("{pk}template <class T> struct S {{ auto m(T t) {{ return pick(new H2(t)); }} }};\nauto use = S<int>{{}}.m(1);\n")),
            ("W10 new const", "long pick(const void *);\nint pick(const H2<int> *);\ntemplate <class T> auto f(T t) { return pick(new const H2(t)); }\nauto use = f(1);\n".to_owned()),
            ("W11 dereferenced", "long pick(...);\nint pick(H2<int> &);\ntemplate <class T> auto f(T t) { return pick(*new H2(t)); }\nauto use = f(1);\n".to_owned()),
            ("W14 alias template", format!("template <class T> using HA = H2<T>;\n{pk}template <class T> auto f(T t) {{ return pick(new HA(t)); }}\nauto use = f(1);\n")),
            ("W15 nested", "long pick(const void *);\nint pick(H2<H2<int> *> *);\ntemplate <class T> auto f(T t) { return pick(new H2(new H2(t))); }\nauto use = f(1);\n".to_owned()),
            ("W16 parenthesized operand", format!("{pk}template <class T> auto f(T t) {{ return pick((new H2(t))); }}\nauto use = f(1);\n")),
            // Fix round 4, N-4: W22 is `decltype` in a parameter's type (it
            // was labelled a default argument). The default arguments are
            // re-check d's D3 (a function template's), D4 (a class
            // template member's) and D5 (a default template argument), each
            // a wrong answer at the pin (`.build/review-218/d/clang/d.cpp`).
            ("W22 decltype in a parameter type", format!("{pk}template <class T> auto f(T t, decltype(pick(new H2(t))) r = 0) {{ return r; }}\nauto use = f(1);\n")),
            ("D3 default argument of a function template", "char pick(const void *);\nlong long pick(H2<int> *);\ntemplate <class T> constexpr int f(T, int r = sizeof(pick(new H2(T{})))) { return r; }\nconstexpr int use = f(1);\n".to_owned()),
            ("D4 default argument of a class template member", "char pick(const void *);\nlong long pick(H2<int> *);\ntemplate <class T> struct S { constexpr int m(int r = sizeof(pick(new H2(T{})))) const { return r; } };\nconstexpr int use = S<int>{}.m();\n".to_owned()),
            ("D5 default template argument", format!("{pk}template <class T, class R = decltype(pick(new H2(T{{}})))> R f(T) {{ return 0; }}\nauto use = f(1);\n")),
            ("W23 trailing return type's decltype (differ/_/ctad-new-differ)", "template <class T> auto g(T t) -> decltype(new H2(t));\n".to_owned()),
            ("L16 new TT(i) (over-refusal)", "template <template <class> class TT> void g(int i) { (void)TT{i}; delete new TT(i); }\n".to_owned()),
            // Fix round 4, MF-1 (re-check d): the bad `new` is not the
            // first new-expression of the TU, as in any TU that includes
            // `<memory>`. Bug class: a guard tested only where the bad
            // record is the first of its kind (mutant `md-first-new`, which
            // reads only the first `CXXNewExpr`, survived every test). The
            // second-header variant is `wp218_fr4_new_ctad_record_not_first_header`.
            ("MF-1 after a non-template new", format!("int *pi = new int(1);\n{pk}template <class T> auto f(T t) {{ return pick(new H2(t)); }}\nauto use = f(1);\n")),
            ("X1 after several news", format!("struct S {{}};\nint *pa = new int(1);\ndouble *pb = new double[2];\nS *ps = new S;\n{pk}template <class T> auto f(T t) {{ return pick(new H2(t)); }}\nauto use = f(1);\n")),
            ("X2 after a deduced CTAD new", format!("H2<int> *h1 = new H2(1);\n{pk}template <class T> auto f(T t) {{ return pick(new H2(t)); }}\nauto use = f(1);\n")),
            ("X3 after a dependent CTAD cast and a new in the same body", format!("{pk}template <class T> auto f(T t) {{ auto c = H2(t); (void)c; delete new int(1); return pick(new H2(t)); }}\nauto use = f(1);\n")),
            ("X4 in a second function template", format!("{pk}template <class T> auto f0(T) {{ return pick(new H2(1)); }}\ntemplate <class T> auto f(T t) {{ return pick(new H2(t)); }}\nauto use = f0(1) + f(1);\n")),
            ("X5 after an instantiated new of a specialization", format!("template <class T> auto mk(T t) {{ return new H2<T>(t); }}\nauto *m = mk(1);\n{pk}template <class T> auto f(T t) {{ return pick(new H2(t)); }}\nauto use = f(1);\n")),
            // Fix round 4, SF-1 (re-check d D25, R3): an argument that is
            // value-dependent only (`template <int N>`). clang 19 deduces at
            // the definition (`.build/review-218/d/clang/d25b.cpp`); Kiln
            // leaves `deduced` `None`. D25 (`pick(H2<int> *)` declared
            // before the template) is a wrong answer; in R3 (declared after)
            // Kiln is right. Batch item 31 asks Kiln to deduce both at the
            // definition; then neither trips: move them to the controls
            // (`differ/_/wp218-fr4-d25-value-dependent-new`,
            // `-r3-value-dependent-new-after` hold the answers).
            ("D25 value-dependent only, overload declared before", format!("{pk}template <int N> auto f() {{ return pick(new H2(N)); }}\nauto use = f<1>();\n")),
            ("R3 value-dependent only, overload declared after (Kiln right)", "long pick(const void *);\ntemplate <int N> auto f() { return pick(new H2(N)); }\nint pick(H2<int> *);\nauto use = f<1>();\n".to_owned()),
            // Fix round 4, MF-2 (re-check d R2): `new (const H2)(t)`. Kiln
            // accepts it with `deduced` `None` and picks the other overload
            // (clang 19: `int`, Kiln `long` under `-DPROOF`). It flips with
            // Kiln #1037 (WP-3880(a)), which kiln-helper says gets it right:
            // then it no longer trips; move it to the controls.
            ("R2 new (const H2)(t) (flips with Kiln #1037)", "long pick(const void *);\nint pick(const H2<int> *);\ntemplate <class T> auto f(T t) { return pick(new (const H2)(t)); }\nauto use = f(1);\n".to_owned()),
            ("X6 second operand of the same call", "long pick(const void *, const void *);\nint pick(const void *, H2<int> *);\ntemplate <class T> auto f(T t) { return pick(new int(1), new H2(t)); }\nauto use = f(1);\n".to_owned()),
        ];
        // Row 81 where Kiln also rejects the valid code (the same record;
        // batch item 31): the error fails closed, and the gate trips too.
        let trips81_rejected: &[(&str, String)] = &[
            ("c-V16 auto from new", "template <class T> auto f(T t) { auto p = new H2(t); return p; }\nauto use = f(1);\n".to_owned()),
            ("c-V17 overload from the auto variable", format!("{pk}template <class T> auto f(T t) {{ auto p = new H2(t); return pick(p); }}\nauto use = f(1);\n")),
            ("W12 requires-expression (Kiln rejects)", "void need(H2<int> *);\ntemplate <class T> concept C = requires(T t) { need(new H2(t)); };\nstatic_assert(C<int>);\n".to_owned()),
            ("W13 SFINAE return type (Kiln rejects)", "int need(H2<int> *);\ntemplate <class T> auto pk2(T t) -> decltype(need(new H2(t)), 0) { return 0; }\nauto use = pk2(1);\n".to_owned()),
            ("W21 functional cast to a class (Kiln rejects)", "struct P { H2<int> *p; P(H2<int> *q) : p(q) {} };\nlong operator+(P, int);\ntemplate <class T> auto f(T t) { return P(new H2(t)) + 1; }\nauto use = f(1);\n".to_owned()),
        ];
        // Valid code Kiln rejects today with no row 81 record to read (fix
        // round 4, MF-2; batch item 32, Kiln WP-3917): CTAD in a
        // parenthesized new type-id, which clang 19 accepts in a pattern
        // and outside templates (W17; `.build/impl-218-fr3/v/newctad.cpp`
        // V=17, `w17n.cpp`). It is the shape most likely to carry `Paren`
        // sugar over the placeholder once Kiln accepts it, so it is the
        // `Paren` peel's future killer: when Kiln accepts one, this fails;
        // move the pattern's to row 81's table (`trips81`) and the
        // non-template one to the controls.
        let kiln_rejects: &[(&str, &str)] = &[
            (
                "W17 new (H2)(t) in a pattern",
                "long pick(const void *);\nint pick(H2<int> *);\ntemplate <class T> auto f(T t) { return pick(new (H2)(t)); }\nauto use = f(1);\n",
            ),
            ("W17 new (H2)(1) outside templates", "auto *p = new (H2)(1);\nH2<int> *q = p;\n"),
        ];
        let clean: &[(&str, &str)] = &[
            ("L1", "auto l = [](auto x) { return x; };\nint i = l(1);\n"),
            (
                "L2",
                "template <class T> decltype(auto) f(T t) { return (t); }\nint j = 0; int &r = f<int&>(j);\n",
            ),
            ("L3", "void g(auto x) { H2 h = x; (void)&h; }\nvoid u() { g(1); }\n"),
            (
                "L4",
                "template <H2 v> constexpr auto get() { return v.t; }\nstatic_assert(get<H2(1)>() == 1);\n",
            ),
            ("L4b", "template <H2 v> constexpr auto get() { return v.t; }\n"),
            (
                "L5",
                "template <template <class> class TT> auto mk(int i) { return TT(i); }\nauto m = mk<H2>(1);\n",
            ),
            ("L5b", "template <template <class> class TT> auto mk(int i) { return TT(i); }\n"),
            ("L7", "auto l = [](auto t) { H2 h = t; return h; };\nauto x = l(1);\n"),
            (
                "L8",
                "template <class T> using HA = H2<T>;\ntemplate <class T> void f(T t) { HA h = t; (void)&h; }\nvoid u() { f(1); }\n",
            ),
            ("L9", "template <class T> void f() { H2 h = 1; (void)&h; }\n"),
            (
                "L10",
                "template <class T> inline H2 vt = T{};\ntemplate <class T> auto *g() { return &vt<T>; }\n",
            ),
            (
                "L11",
                "template <class T> struct C { static inline H2 m = T{}; };\nauto *p = &C<int>::m;\n",
            ),
            (
                "L11b",
                "template <class T> struct C { static inline H2 m = T{}; auto *q() { return &m; } };\n",
            ),
            ("L12", "int k = 0; decltype(auto) dk = (k);\nauto a = [] { return 1; }();\n"),
            (
                "L13",
                "template <class T> concept C = requires(T t) { H2(t); H2{t}; };\nstatic_assert(C<int>);\n",
            ),
            (
                "L14",
                "template <class T> auto f(T t) { return [t] { H2 h = t; return h; }(); }\nauto z = f(1);\n",
            ),
            (
                "L15",
                "template <template <class...> class C, class R> struct Deducer {\n  static constexpr auto f() {\n    if constexpr (requires { C(R{}); }) { using Res = decltype(C(R{})); return Res{0}; } else { return 0; }\n  }\n};\n",
            ),
            (
                "M13",
                "template <class T> inline H2 vt2 = T{};\ntemplate <> inline H2 vt2<long> = 1L;\nauto *use = &vt2<long>;\n",
            ),
            (
                "M14",
                "template <class T> struct C { static inline H2 m = T{}; };\nauto use = sizeof(C<int>::m);\n",
            ),
            (
                "V1 TTP CTAD in a requires-clause's decltype",
                "template <template <class> class TT> auto k(int i) -> decltype(TT(i)) requires (sizeof(decltype(TT(i))) > 0) { return TT(i); }\nauto kk = k<H2>(1);\n",
            ),
            (
                "V1b",
                "template <template <class> class TT> requires requires(int i) { typename decltype(TT(i))::value_type; } void k2();\n",
            ),
            (
                "V2 TTP CTAD of a pack expansion",
                "template <template <class...> class TT, class... A> auto mkp(A... a) { return TT(a...); }\nauto mp = mkp<H2>(1);\n",
            ),
            (
                "V2b",
                "template <template <class...> class TT, class... A> void mkq(A... a) { (void)TT{a...}; }\n",
            ),
            (
                "V5 TTP CTAD in a generic lambda",
                "template <template <class> class TT> auto g2() { return [](auto x) { return TT(x); }; }\nauto gl = g2<H2>()(1);\n",
            ),
            (
                "V6 TTP CTAD in a default argument",
                "template <template <class> class TT> int dflt(decltype(TT(1)) = TT(1)) { return 0; }\nint dd = dflt<H2>();\n",
            ),
            // Fix round 3 controls: a dependent functional cast (Kiln's
            // placeholder is `QualType::DEPENDENT`, clang 19 and Kiln agree)
            // and a non-dependent `new` (deduced), in and out of a pattern.
            (
                "W6 dependent CTAD cast as a member call's object",
                "template <class T> struct H3 { T t; constexpr H3(T x) : t(x) {} long get() const { return 0; } };\ntemplate <class T> auto f(T t) { return H3(t).get(); }\nauto use = f(1);\n",
            ),
            (
                "W18 dependent CTAD cast in a braced-init list",
                "struct Any { template <class U> Any(const U &) {} };\nlong pick(Any);\nint pick(const H2<int> &);\ntemplate <class T> auto f(T t) { return pick({H2(t)}); }\nauto use = f(1);\n",
            ),
            // Fix round 4, N-3's control (re-check d R4): the range is not
            // dependent, so Kiln deduces `h` at the definition, as clang 19.
            (
                "R4 range-for CTAD over a non-dependent range in a pattern",
                "long pick(const void *);\nint pick(H2<int> *);\ntemplate <class T> auto f(T) { int a[1] = {1}; for (H2 h : a) return pick(&h); return int{}; }\nauto use = f(1);\n",
            ),
            (
                "W19 non-dependent new in a pattern",
                "long pick(const void *);\nint pick(H2<int> *);\ntemplate <class T> auto f(T) { return pick(new H2(1)); }\nauto use = f(1);\n",
            ),
            (
                "W20 non-template new",
                "long pick(const void *);\nint pick(H2<int> *);\nauto use = pick(new H2(1));\n",
            ),
        ];
        // (row 80's gate, row 81's gate) on each shape.
        let gates = |body: &str| {
            parse_and_tables(&format!("{head}{body}"), |input| {
                (undeduced_name(input.ast), undeduced_new(input.ast))
            })
        };
        // Kiln WP-3912 (var templates), WP-3916 (range-for CTAD), WP-3880
        // (dependent `new` CTAD and TTP CTAD), and WP-3917 (parenthesized `new`
        // CTAD) at pin 7445c40de fix all four tables: every shape now parses
        // cleanly with 0 errors and has neither row 80's nor row 81's record.
        let still80: Vec<&str> =
            trips.iter().filter(|(_, b)| gates(b).0).map(|(n, _)| *n).collect();
        let still81: Vec<&str> =
            trips81.iter().filter(|(_, b)| gates(b).1).map(|(n, _)| *n).collect();
        let over: Vec<&str> = clean
            .iter()
            .filter(|(_, b)| {
                let g = gates(b);
                g.0 || g.1
            })
            .map(|(n, _)| *n)
            .collect();
        let still_rej_or_tripped: Vec<&str> = trips81_rejected
            .iter()
            .filter(|(_, b)| {
                let src = format!("{head}{b}");
                let snippet = slip_kiln::snippet::Snippet {
                    files: &[("main.cpp", &src)],
                    main: "main.cpp",
                    include: &[""],
                    std: "c++20",
                };
                let (errors, tripped) =
                    slip_kiln::snippet::parse(&snippet, |p| (p.errors, undeduced_new(p.ast)))
                        .expect("snippet parses");
                errors > 0 || tripped
            })
            .map(|(n, _)| *n)
            .collect();
        let still_rejected: Vec<&str> = kiln_rejects
            .iter()
            .filter(|(_, b)| {
                let src = format!("{head}{b}");
                let snippet = slip_kiln::snippet::Snippet {
                    files: &[("main.cpp", &src)],
                    main: "main.cpp",
                    include: &[""],
                    std: "c++20",
                };
                let (errors, tripped) =
                    slip_kiln::snippet::parse(&snippet, |p| (p.errors, undeduced_new(p.ast)))
                        .expect("snippet parses");
                errors > 0 || tripped
            })
            .map(|(n, _)| *n)
            .collect();
        assert!(
            still_rejected.is_empty(),
            "expected WP-3917 shapes accepted and untripped: {still_rejected:?}"
        );
        assert!(
            still80.is_empty()
                && still81.is_empty()
                && over.is_empty()
                && still_rej_or_tripped.is_empty(),
            "row 80 still tripped {still80:?}, row 81 still tripped {still81:?}, \
             over-refused {over:?}, still rejected or tripped {still_rej_or_tripped:?}"
        );
    }

    /// The former ledger row 81's record (WP-218 fix round 4, MF-1 variant): the bad
    /// `new H2(t)` is in a second header, after a first header whose
    /// new-expressions (non-template, deduced CTAD, an instantiation's) come
    /// first in Kiln's arena. Every `CXXNewExpr` is read.
    #[test]
    fn wp218_fr4_new_ctad_record_not_first_header() {
        let head =
            "#pragma once\ntemplate <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };\n";
        let a = "#pragma once\n#include \"h.h\"\ninline int *mk() { return new int(1); }\n\
                 inline H2<int> *mk2() { return new H2(1); }\n\
                 template <class T> H2<T> *mk3(T t) { return new H2<T>(t); }\ninline auto *m3 = mk3(1);\n";
        let b = "#pragma once\n#include \"h.h\"\nlong pick(const void *);\nint pick(H2<int> *);\n\
                 template <class T> auto f(T t) { return pick(new H2(t)); }\n";
        let gate = |main: &str| {
            let snippet = slip_kiln::snippet::Snippet {
                files: &[("h.h", head), ("a.h", a), ("b.h", b), ("main.cpp", main)],
                main: "main.cpp",
                include: &[""],
                std: "c++20",
            };
            slip_kiln::snippet::parse(&snippet, |p| {
                assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
                undeduced_new(p.ast)
            })
            .expect("snippet parses")
        };
        // Kiln WP-3880 (pin 7445c40de): dependent `new H2(t)` in a second header
        // is typed `DEPENDENT`.
        assert!(!gate("#include \"a.h\"\n#include \"b.h\"\nauto use = f(1);\n"));
        assert!(!gate("#include \"a.h\"\nauto *use = mk();\n"));
    }

    /// Ledger row 79 (WP-218 fix round 1, WA-1; Kiln K-f1 in a class
    /// template, requested 2026-11-30): pins Kiln's record at the pin. The
    /// in-class (CWG727) explicit specialization of a constructor template
    /// has an `ExplicitSpecialization` record in a non-template class (Q6)
    /// and in the out-of-class `template <> template <>` form (Q7). In a
    /// class template (Q1, Q3, Q4 of `.build/review-218/clang/kf1v.cpp`) it
    /// was a plain constructor until Kiln WP-3861 (#1028, pin `647e2d61f`,
    /// WP-241): now the pattern's specialization and the instantiated
    /// class's each have the record (two per shape).
    #[test]
    fn wp218_fr1_cwg727_class_template_spec_record() {
        use slip_kiln::kiln::ast::decl::DeclKind;
        use slip_kiln::kiln::ast::templates::SpecKind;
        let explicit_spec_ctors = |src: &str| {
            parse_and_tables(src, |input| {
                let ast = input.ast;
                ast.decls
                    .ids()
                    .filter(|&d| ast.decls.get(d).kind() == DeclKind::CXXConstructor)
                    .filter(|&d| {
                        matches!(ast.spec_info(d), Some((_, i)) if i.kind == SpecKind::ExplicitSpecialization)
                    })
                    .count()
            })
        };
        let q6 = "struct S { template <class U> explicit(sizeof(U) > 1) S(U) {} template <> S(short) {} };\n";
        let q7 = "template <class T> struct W4 { template <class U> explicit(sizeof(U) > 1) W4(U) {} };\n\
                  template <> template <> W4<int>::W4(short) {}\n";
        assert!(explicit_spec_ctors(q6) >= 1, "Q6");
        assert!(explicit_spec_ctors(q7) >= 1, "Q7");
        for (name, src) in [
            (
                "Q1",
                "template <class T> struct W { template <class U> explicit(sizeof(U) > 1) W(U) {} template <> W(short) {} };\nW<int> w(short(1));\n",
            ),
            (
                "Q3",
                "template <class T> struct W2 { template <class U> explicit W2(U) {} template <> W2(short) {} };\nW2<int> w(short(1));\n",
            ),
            (
                "Q4",
                "template <class T> struct W3 { template <class U> explicit(sizeof(U) > sizeof(T)) W3(U) {} template <> W3(long) {} };\nW3<int> w(1L);\n",
            ),
        ] {
            assert_eq!(
                explicit_spec_ctors(src),
                2,
                "{name}: the pattern's and `W<int>`'s specialization (Kiln WP-3861, row 79)"
            );
        }
    }

    fn wp237_check_reach(src: &str, f: impl FnOnce(&Walk<'_>)) {
        let files = [("main.cpp", src)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra::default();
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "{src}: {}", p.diagnostics);
            let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let rules = RuleTable::empty();
            let o = opts(&rules, false);
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            crate::walk::run_with_reach(&input, &o, |w, _, _| f(w));
        })
        .expect("snippet parses");
    }

    fn wp237_find_inst_record(w: &Walk<'_>, name: &str) -> DeclId {
        use slip_kiln::kiln::ast::decl::DeclKind;
        use slip_kiln::kiln::ast::names::DeclNameView;
        w.ast
            .decls
            .ids()
            .find(|&d| {
                w.ast.decls.get(d).kind() == DeclKind::CXXRecord
                    && matches!(
                        w.ast.names.view(w.ast.decls.get(d).name()),
                        DeclNameView::Identifier(s) if w.ast.symbols().as_str(s) == name
                    )
                    && w.ast.spec_info(d).is_some()
            })
            .unwrap_or_else(|| panic!("no instantiated record {name}"))
    }

    fn wp237_find_inst_method(w: &Walk<'_>, name: &str) -> DeclId {
        use slip_kiln::kiln::ast::decl::DeclKind;
        use slip_kiln::kiln::ast::names::DeclNameView;
        w.ast
            .decls
            .ids()
            .find(|&d| {
                w.ast.decls.get(d).kind() == DeclKind::CXXMethod
                    && matches!(
                        w.ast.names.view(w.ast.decls.get(d).name()),
                        DeclNameView::Identifier(s) if w.ast.symbols().as_str(s) == name
                    )
                    && (w.ast.member_spec_info(d).is_some() || w.ast.spec_info(d).is_some())
            })
            .unwrap_or_else(|| panic!("no instantiated method {name}"))
    }

    /// WP-237 FR1 (F2 — kills M1b & M1c): `is_own_explicit_instantiation` reads
    /// `Ast::explicit_inst_qualifiers` (not `governing_explicit_inst`, which
    /// WP-3954 populates on class-instantiated members), and `decl_within_owner`
    /// keeps class-covered members inside their explicitly instantiated class
    /// while excluding member templates, own-instantiated members, and members
    /// of other explicitly instantiated classes.
    #[test]
    fn wp237_fr1_own_explicit_instantiation_and_decl_within_owner() {
        // Case 1: class-only explicit instantiation definition (`template struct S<short>;`)
        // plus nested class member, implicit member template, and unrelated explicit inst `Other`.
        wp237_check_reach(
            "template <class T> struct S {\n\
                 void f() {}\n\
                 struct In { void g() {} };\n\
                 template <class U> void mt(U) {}\n\
             };\n\
             template <class T> struct Other { void h() {} };\n\
             template struct S<short>;\n\
             template struct Other<short>;\n\
             void use(S<short>& s) { s.mt(1); }\n",
            |w| {
                let s = wp237_find_inst_record(w, "S");
                let other = wp237_find_inst_record(w, "Other");
                let f = wp237_find_inst_method(w, "f");
                let g = wp237_find_inst_method(w, "g");
                let mt = wp237_find_inst_method(w, "mt");
                assert!(is_own_explicit_instantiation(w, s), "S<short> is own explicit inst");
                assert!(
                    is_own_explicit_instantiation(w, other),
                    "Other<short> is own explicit inst"
                );
                assert!(
                    !is_own_explicit_instantiation(w, f),
                    "S<short>::f is covered by class, not own"
                );
                assert!(
                    !is_own_explicit_instantiation(w, g),
                    "S<short>::In::g is covered by class, not own"
                );
                assert!(!is_own_explicit_instantiation(w, mt), "S<short>::mt<int> is implicit");
                assert!(decl_within_owner(w, f, s), "class-covered f belongs to S<short>");
                assert!(
                    decl_within_owner(w, g, s),
                    "class-covered nested In::g belongs to S<short>"
                );
                assert!(
                    !decl_within_owner(w, mt, s),
                    "implicit member template mt<int> does not belong to S<short>"
                );
                assert!(
                    !decl_within_owner(w, f, other),
                    "S<short>::f does not belong to Other<short>"
                );
            },
        );

        // Case 2: extern class-only (`extern template struct S<short>;`).
        wp237_check_reach(
            "template <class T> struct S { void f() {} };\n\
             extern template struct S<short>;\n",
            |w| {
                let s = wp237_find_inst_record(w, "S");
                let f = wp237_find_inst_method(w, "f");
                assert!(is_own_explicit_instantiation(w, s));
                assert!(!is_own_explicit_instantiation(w, f));
                assert!(decl_within_owner(w, f, s));
            },
        );

        // Case 3: extern class + own member explicit instantiation definition.
        wp237_check_reach(
            "template <class T> struct S { void f() {} struct In { void g() {} }; };\n\
             extern template struct S<short>;\n\
             template void S<short>::f();\n\
             template void S<short>::In::g();\n",
            |w| {
                let s = wp237_find_inst_record(w, "S");
                let f = wp237_find_inst_method(w, "f");
                let g = wp237_find_inst_method(w, "g");
                assert!(is_own_explicit_instantiation(w, s));
                assert!(is_own_explicit_instantiation(w, f));
                assert!(is_own_explicit_instantiation(w, g));
                assert!(!decl_within_owner(w, f, s));
                assert!(!decl_within_owner(w, g, s));
            },
        );

        // Case 4: extern member + class explicit instantiation definition.
        wp237_check_reach(
            "template <class T> struct S { void f() {} void g() {} };\n\
             extern template void S<short>::f();\n\
             template struct S<short>;\n",
            |w| {
                let s = wp237_find_inst_record(w, "S");
                let f = wp237_find_inst_method(w, "f");
                let g = wp237_find_inst_method(w, "g");
                assert!(is_own_explicit_instantiation(w, s));
                assert!(is_own_explicit_instantiation(w, f));
                assert!(!is_own_explicit_instantiation(w, g));
                assert!(!decl_within_owner(w, f, s));
                assert!(decl_within_owner(w, g, s));
            },
        );
    }

    /// WP-241 item 8 (re-check 237b N1; case 5 of
    /// `wp237_fr1_own_explicit_instantiation_and_decl_within_owner`, split out
    /// for length — kills O1): an explicit specialization followed by an
    /// explicit instantiation that has no effect ([temp.expl.spec]/7,
    /// [temp.explicit]/12), both the definition and the `extern` form. Kiln
    /// lists the no-effect directive in `explicit_inst_qualifiers`, so `f`
    /// counts as its own explicit instantiation, deliberately (see
    /// `is_own_explicit_instantiation`).
    #[test]
    fn wp241_n1_no_effect_explicit_inst_of_explicit_spec_is_own() {
        for inst in ["template void S<int>::f();", "extern template void S<int>::f();"] {
            wp237_check_reach(
                &format!(
                    "template <class T> struct S {{ void f() {{}} }};\n\
                     template <> void S<int>::f() {{}}\n\
                     {inst}\n"
                ),
                |w| {
                    let f = wp237_find_inst_method(w, "f");
                    assert!(
                        is_own_explicit_instantiation(w, f),
                        "{inst}: a no-effect explicit instantiation of an explicit \
                         specialization is its own"
                    );
                },
            );
        }
    }

    // WP-325 review round 1: a destructor name's type as written
    // (`p->~X<first()>()`, `ColdExprData::dtor_written_type`) is read by the
    // operand walk (`operands::holder_rows`), and `ExprOwnerMap` gives its
    // expressions the declaration that holds the call, as it does a cast's
    // or a conversion's written type. Kiln keeps the name's lookup as an
    // orphan `UnresolvedLookupExpr` beside the reached `DeclRefExpr` in the
    // type: the orphan is accounted through that replacement's exact owner
    // (`f`), never through another unit's reached lookup of the same function
    // (`g`), never for another unit or for no unit. Without the ownership the
    // replacement is unowned, no site-9 entry is written for the name, and
    // the net refuses `f`.
    #[test]
    fn wp325_dtor_written_type_lookup_is_charged_to_its_owner() {
        let src = "constexpr int first() { return 8; }\ntemplate <int N> struct X {};\n\
void f(X<8> *p) { p->~X<first()>(); }\nint g() { return first(); }\n";
        parse_and_tables(src, |input| {
            let rules = RuleTable::empty();
            audit(input, &opts(&rules, false)).check_accounted().expect("accounted");
            let on = crate::digest(input, &opts(&rules, true));
            assert!(on.causes.is_empty(), "the net refuses nothing: {:?}", on.causes);
            crate::walk::run_with_reach(input, &opts(&rules, false), |w, written, _| {
                let mut reach = w.reach.take().expect("the reach record is on");
                reach.seal();
                let w: &Walk<'_> = w;
                let ast = w.ast;
                let expr_parents = index_expr_parents(ast);
                let expr_owners = ExprOwnerMap::build(ast);
                let (reached_at_loc, _) = index_reached(w, &reach);
                let nondep = index_nondep_declrefs(ast, &expr_parents);
                let locator = UnitLocator::build(w, written);
                let ctx = SemaLookupCtx {
                    w,
                    reach: &reach,
                    expr_parents: &expr_parents,
                    expr_owners: &expr_owners,
                    reached_at_loc: &reached_at_loc,
                    nondep_declrefs_at_loc: &nondep,
                    locator: &locator,
                };
                let line = |e: ExprId| w.sm.line_col(ast.exprs.get(e).loc()).map(|p| p.line);
                let of_kind = |k: ExprKind, l: u32| -> Vec<ExprId> {
                    (1..=ast.exprs.len() as u32)
                        .map(ExprId::new)
                        .filter(|&e| ast.exprs.get(e).kind() == k && line(e) == Some(l))
                        .collect()
                };
                let orphans: Vec<ExprId> = of_kind(ExprKind::UnresolvedLookupExpr, 3)
                    .into_iter()
                    .filter(|&e| {
                        !reach.contains(e) && expr_parent_chain(e, &expr_parents).is_empty()
                    })
                    .collect();
                let [orphan] = orphans[..] else { panic!("one orphan lookup: {orphans:?}") };
                let loc = ast.exprs.get(orphan).loc();
                let same = reached_at_loc.get(&loc).map_or(&[][..], Vec::as_slice);
                let twins: Vec<ExprId> = same
                    .iter()
                    .filter(|&&(_, k)| k == ExprKind::DeclRefExpr)
                    .map(|&(r, _)| r)
                    .collect();
                let [twin] = twins[..] else { panic!("one reached replacement: {same:?}") };
                let g_refs: Vec<ExprId> = of_kind(ExprKind::DeclRefExpr, 4)
                    .into_iter()
                    .filter(|&e| {
                        reach.contains(e)
                            && DeclId::try_new(ast.exprs.get(e).a())
                                .is_some_and(|d| ast.decls.get(d).kind() == DeclKind::Function)
                    })
                    .collect();
                let [g_ref] = g_refs[..] else { panic!("one reached call in g: {g_refs:?}") };
                let owner_f = locator.unit_at(w, loc).expect("f's unit");
                let owner_g = locator.unit_at(w, ast.exprs.get(g_ref).loc()).expect("g's unit");
                assert_ne!(owner_f.0, owner_g.0);
                assert!(ctx.same_exact_owner(twin, Some(owner_f)), "the type's owner is f");
                assert!(!ctx.same_exact_owner(twin, Some(owner_g)), "not g");
                let check = |cands: &[(ExprId, ExprKind)], own, st| {
                    is_sema_resolved_lookup(
                        &ctx,
                        orphan,
                        ExprKind::UnresolvedLookupExpr,
                        ast.exprs.get(orphan).deps(),
                        loc,
                        cands,
                        own,
                        st,
                    )
                };
                assert!(check(same, Some(owner_f), UnitStatus::NonTemplated), "f's lookup");
                assert!(!check(same, Some(owner_g), UnitStatus::NonTemplated), "never g's");
                assert!(!check(same, None, UnitStatus::NoOwner), "never no unit's");
                // Under `Templated` the same-owner arm of the third disjunct
                // (which would read f's own replacement) is off, so this asks
                // the first disjunct alone.
                assert!(
                    !check(&[(g_ref, ExprKind::DeclRefExpr)], Some(owner_f), UnitStatus::Templated),
                    "another unit's reached lookup of the same function accounts nothing"
                );
            });
        });
    }
}
