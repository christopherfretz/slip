//! G-pat: definition-context found sets, the operator join, `scoped`, `hider`,
//! and per-specialisation selection encoding `sel` (`spec/digest.md` §8.1;
//! `docs/design/notes/m4-trusted-base-gaps.md` §3; work package WP-189).
//!
//! All AST/table checks in [`join_set_entries`] are strictly read-only so the
//! strict walk's digests, keys, memos, counters, `rule_use`, and causes are
//! invariant. `sel`, `scoped`, and `hider` are finalized after the strict walk
//! has completed and frozen its `Output` fields.

use std::collections::{BTreeSet, HashMap, HashSet};

use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, FriendKind, TemplLinkKind};
use slip_kiln::kiln::ast::expr::{BinaryOp, ExprKind, UnaryOp};
use slip_kiln::kiln::ast::ids::{DeclId, ExprId};
use slip_kiln::kiln::ast::names::{DeclName, OverloadedOperator};
use slip_kiln::kiln::ast::types::{BuiltinType, TypeContext, TypeKind, TypeView};
use slip_kiln::kiln::ast::written_refs::{
    PatternNode, REF_DEPENDENT, REF_REVERSED, REF_REWRITTEN, SPEC_BUILTIN, SpecRef, SpecRefId,
    WrittenRefId,
};
use slip_kiln::kiln::ast::{Ast, QualType};
use slip_kiln::kiln::source::{Loc, SourceManager};
use slip_model::Digest;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};

use crate::keys::{KeyRes, Role, info};
use crate::relax::CandidateKind;
use crate::stream::Stream;
use crate::walk::Walk;

/// Maximum scope-chain climb depth (bounded against any malformed cyclic AST).
const CHAIN_LIMIT: usize = 4096;

/// `scoped` of an element unrelated to every used namespace rule: never passes.
pub(crate) const SCOPED_UNRELATED: u64 = slip_model::relaxed::SCOPED_UNRELATED;
/// `scoped` of a member of a namespace enclosing a rule's namespace: passes
/// with `hider` in the image that lacks it.
pub(crate) const SCOPED_ENCLOSING: u64 = slip_model::relaxed::SCOPED_ENCLOSING;
/// `scoped` of a mover at a site whose context moved: passes, lost or gained,
/// only at a main-file site (WP-189 FR3, FR4).
pub(crate) const SCOPED_RULE: u64 = slip_model::relaxed::SCOPED_RULE;
/// `scoped` of an existing (non-moving) destination member at a site whose
/// context moved, in the post-image: passes when gained (WP-189 FR4).
pub(crate) const SCOPED_EXISTING: u64 = slip_model::relaxed::SCOPED_EXISTING;
/// `scoped` of a rule-namespace member that does not move (WP-189 FR2 MF1):
/// passes only when the pre-image held it at a main-file site (MF3).
pub(crate) const SCOPED_NON_MOVING: u64 = slip_model::relaxed::SCOPED_NON_MOVING;
/// `scoped` of a rule-namespace member at a site whose context did not move
/// (WP-189 FR2 MF2): never passes.
pub(crate) const SCOPED_STAYER: u64 = slip_model::relaxed::SCOPED_STAYER;

/// The state of a set site's lexical chain for its name (WP-189 FR5,
/// WA-fr5-u; `spec/digest.md` §8.1): `hider` is `Hider`, `clear` is `Clear`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chain {
    /// A used rule's namespace on the chain (the one carried) declares the
    /// name before the site, with no using on the chain below it: ordinary
    /// lookup stops there.
    Hider(DeclId),
    /// A using-directive, or a using-declaration of the name, on the chain
    /// before the site, or a chain that cannot be named (fail closed).
    Closed,
    /// Ordinary lookup from the site reaches the global namespace with no
    /// hider and no using on the chain.
    Clear,
}

/// Used-namespace-rule scope carried from the post-image walk (step 1) to the
/// pre-image walk (step 4) (`m4-trusted-base-gaps.md` §3.1; WP-189).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RelaxScope {
    /// Namespace rules (`KeyKind::Namespace`) with `via + direct + kept_via > 0`
    /// in this observer's step-1 `rule_use`.
    pub used_ns_rules: Vec<Rule>,
    /// Keys of namespaces enclosing any matched or produced namespace of
    /// `used_ns_rules`, collected from step 1's AST so step 4 knows every
    /// enclosing ancestor even when a destination namespace does not exist in
    /// the pre-image.
    pub enclosing_keys: Vec<Digest>,
    /// Mapped keys of entities that actually moved into a destination (matched)
    /// namespace of `used_ns_rules` in step 1 (owned, not `existing`, mapped
    /// key distinct from unmapped key `U(e)`, and not also remaining unmoved in
    /// a source namespace in step 1).
    ///
    /// Step 4 (pre-image) uses this together with pre-image ownership to give
    /// `scoped = 2` ONLY to source-namespace members that actually moved;
    /// read-only and owned-but-pinned/unmoved source members get `scoped = 1`
    /// (WP-189 FR1 MF1 / WA1).
    pub moved_keys: Vec<Digest>,
}

/// Result of joining a set candidate against Kiln's written-reference table
/// (and Option 2's `non_overloadable` check for operators without a pattern
/// node).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SetJoin {
    /// Not a G-pat candidate (closed/qualified lookup, ADL bit off, or TTP):
    /// stays strict (byte `0`), not counted in `sites.not_admitted`.
    NotSite,
    /// Candidate is rejected (failed Kiln join, S6, or entry-set check): stays
    /// strict (byte `0`), counted in `sites.not_admitted`.
    NotAdmitted,
    /// Candidate is a valid pattern node of one (or, for a binary fold, two)
    /// `DEPENDENT` entries with `FOUND_ADL` whose found set matches the walk's,
    /// each paired with its `PatternNode` slot (`0` for `Expr` or `Oper(_, 0)`,
    /// `1` for `Oper(_, 1)`).
    Pattern { entries: Vec<(u8, WrittenRefId)>, site_name: Option<DeclName> },
    /// Candidate is an `oper_lookups` expression with no `PatternNode::Oper`
    /// whose operands are all provably non-overloadable per C++
    /// `[over.match.oper]/1` (WP-189 Option 2 ruling). Carries an empty `sel`,
    /// is vacuously witnessed (`rows = 1`), and still goes through conditions 1
    /// and 2 on `elems`.
    NonOverloadable { site_name: Option<DeclName>, site_loc: Loc, enclosing: Option<DeclId> },
    /// Candidate is an unparenthesized `BinaryOp::LAnd` / `LOr` on the
    /// top-level constraint spine of a non-lambda `requires`-clause or
    /// `concept` definition (WP-189 Option A ruling; C++20
    /// `[temp.constr.normal]/1`, `[temp.constr.op]`). Carries an empty `sel`,
    /// is vacuously witnessed (`rows = 1`), and still goes through conditions 1
    /// and 2 on `elems`.
    ConstraintSpine { site_name: Option<DeclName>, site_loc: Loc, enclosing: Option<DeclId> },
}

impl SetJoin {
    pub(crate) const fn is_admitted(&self) -> bool {
        matches!(
            self,
            SetJoin::Pattern { .. }
                | SetJoin::NonOverloadable { .. }
                | SetJoin::ConstraintSpine { .. }
        )
    }
}

/// Collects every `BinaryOperator(LAnd | LOr)` on the unparenthesized top-level
/// constraint spine rooted at `root` (a `requires`-clause or a `concept`
/// definition's constraint-expression; C++20 `[temp.constr.normal]/1`,
/// `[temp.constr.op]`).
///
/// Any other node (`ParenExpr`, `CXXFoldExpr`, `UnaryOperator`, `CallExpr`,
/// casts, `RequiresExpr`, etc.) clears the spine flag / stops traversal
/// immediately and is NOT collected.
pub(crate) fn collect_constraint_spine(ast: &Ast, root: ExprId) -> Vec<ExprId> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut stack = vec![root];
    for _ in 0..CHAIN_LIMIT {
        let Some(e) = stack.pop() else { break };
        let n = ast.exprs.get(e);
        if n.kind() == ExprKind::BinaryOperator
            && matches!(ast.exprs.binary_op(e), BinaryOp::LAnd | BinaryOp::LOr)
            && seen.insert(e)
        {
            out.push(e);
            if let Some(lhs) = ExprId::try_new(n.a()) {
                stack.push(lhs);
            }
            if let Some(rhs) = ExprId::try_new(n.b()) {
                stack.push(rhs);
            }
        }
    }
    out
}

/// Stage 1: joins a set candidate (`UnresolvedLookup`, `OperLookup`,
/// `FactFound`, `FactOper`) against Kiln's `PatternNode::Expr` /
/// `PatternNode::Oper` table (`m4-trusted-base-gaps.md` §3.1; Kiln §18.12,
/// §18.13.7; WP-189).
///
/// Strictly read-only on `ast`.
pub(crate) fn join_set_entries(
    ast: &Ast,
    kind: CandidateKind,
    expr: ExprId,
    walk_decls: &[DeclId],
    enclosing: Option<DeclId>,
    on_constraint_spine: bool,
) -> SetJoin {
    let n = ast.exprs.get(expr);
    let wr = &ast.written_refs;
    let (entries, site_name) = match kind {
        CandidateKind::UnresolvedLookup | CandidateKind::FactFound => {
            if n.kind() != ExprKind::UnresolvedLookupExpr {
                return SetJoin::NotSite;
            }
            // §3.1 (a): ADL bit set, no qualifier, not the template template
            // parameter form. Closed sets are not G-pat candidates.
            if n.aux() & 1 == 0 || ast.templates.expr_nns.get(expr).is_some() {
                return SetJoin::NotSite;
            }
            if walk_decls.iter().any(|&d| ast.decls.get(d).kind() == DeclKind::TemplateTemplateParm)
            {
                return SetJoin::NotSite;
            }
            let Some(id) = wr.pattern_entry(PatternNode::Expr(expr)) else {
                return SetJoin::NotAdmitted;
            };
            (vec![(0u8, id)], DeclName::from_raw(n.a()))
        }
        CandidateKind::OperLookup | CandidateKind::FactOper => {
            if ast.templates.oper_lookups.of(expr).is_none() {
                return SetJoin::NotSite;
            }
            if on_constraint_spine
                && n.kind() == ExprKind::BinaryOperator
                && matches!(ast.exprs.binary_op(expr), BinaryOp::LAnd | BinaryOp::LOr)
            {
                return SetJoin::ConstraintSpine {
                    site_name: oper_decl_name(ast, expr),
                    site_loc: n.loc(),
                    enclosing,
                };
            }
            let is_binary_fold = n.kind() == ExprKind::CXXFoldExpr
                && ExprId::try_new(n.a()).is_some()
                && ExprId::try_new(n.b()).is_some();
            let slot0 = wr.pattern_entry(PatternNode::Oper(expr, 0));
            let slot1 = wr.pattern_entry(PatternNode::Oper(expr, 1));
            let entries = if is_binary_fold {
                match (slot0, slot1) {
                    (Some(a), Some(b)) => vec![(0u8, a), (1u8, b)],
                    (None, None) if is_non_overloadable_oper(ast, expr) => {
                        return SetJoin::NonOverloadable {
                            site_name: oper_decl_name(ast, expr),
                            site_loc: n.loc(),
                            enclosing,
                        };
                    }
                    _ => return SetJoin::NotAdmitted,
                }
            } else {
                match (slot0, slot1) {
                    (Some(a), Some(b)) => vec![(0u8, a), (1u8, b)],
                    (Some(a), None) => vec![(0u8, a)],
                    (None, None) if is_non_overloadable_oper(ast, expr) => {
                        return SetJoin::NonOverloadable {
                            site_name: oper_decl_name(ast, expr),
                            site_loc: n.loc(),
                            enclosing,
                        };
                    }
                    _ => return SetJoin::NotAdmitted,
                }
            };
            (entries, oper_decl_name(ast, expr))
        }
        CandidateKind::StringLiteral => return SetJoin::NotSite,
    };

    // §3.1 bullet 2: every entry has flag `DEPENDENT`, no referent, and a
    // definition-context found set with flag `ADL` whose elements equal the
    // walk's set as entities.
    let walk_set: BTreeSet<DeclId> =
        walk_decls.iter().map(|&d| ast.first(ast.strip_shadow(d))).collect();
    for &(_, id) in &entries {
        let entry = wr.get(id);
        if entry.flags & REF_DEPENDENT == 0 || entry.entity.is_some() {
            return SetJoin::NotAdmitted;
        }
        let Some(fs) = wr.found_at_definition(id) else {
            return SetJoin::NotAdmitted;
        };
        if !fs.adl() {
            return SetJoin::NotAdmitted;
        }
        let entry_set: BTreeSet<DeclId> =
            fs.decls.iter().map(|fd| ast.first(ast.strip_shadow(fd.decl))).collect();
        if entry_set != walk_set {
            return SetJoin::NotAdmitted;
        }
    }
    SetJoin::Pattern { entries, site_name }
}

/// WP-189 Option 2 predicate: true iff `expr` is a binary, compound-assignment,
/// unary, or fold operator expression whose every operand, as written at the
/// definition after stripping references and cv-qualifiers, has a canonical type
/// that can NEVER be a class or enumeration type for any template arguments
/// (C++ `[over.match.oper]/1`).
pub(crate) fn is_non_overloadable_oper(ast: &Ast, expr: ExprId) -> bool {
    let n = ast.exprs.get(expr);
    let ops: [Option<ExprId>; 2] = match n.kind() {
        ExprKind::BinaryOperator => {
            let (Some(lhs), Some(rhs)) = (ExprId::try_new(n.a()), ExprId::try_new(n.b())) else {
                return false;
            };
            [Some(lhs), Some(rhs)]
        }
        ExprKind::CompoundAssignOperator => {
            let Some(lhs) = ExprId::try_new(n.a()) else { return false };
            let rhs = ast.exprs.compound_assign(expr).rhs;
            [Some(lhs), Some(rhs)]
        }
        ExprKind::UnaryOperator => {
            let Some(op) = ExprId::try_new(n.a()) else { return false };
            [Some(op), None]
        }
        ExprKind::CXXFoldExpr => {
            let lhs = ExprId::try_new(n.a());
            let rhs = ExprId::try_new(n.b());
            if lhs.is_none() && rhs.is_none() {
                return false;
            }
            [lhs, rhs]
        }
        // `DependentCoawaitExpr` and any other kind fail closed: `co_await` on a
        // pointer can still invoke `promise.await_transform`.
        _ => return false,
    };
    ops.into_iter().flatten().all(|op| {
        let mut cur = op;
        for _ in 0..64 {
            let cn = ast.exprs.get(cur);
            if cn.kind() == ExprKind::ImplicitCastExpr
                && let Some(inner) = ExprId::try_new(cn.a())
            {
                cur = inner;
                continue;
            }
            break;
        }
        non_overloadable_type(&ast.types, ast.exprs.get(cur).ty())
    })
}

/// Positive allowlist of canonical types (after stripping references and cv)
/// that can never be a class or enumeration type regardless of template
/// arguments: concrete scalar `Builtin` types (explicitly excluding
/// `Dependent`, `Overload`, `BoundMember`, `BuiltinFn`, `Error`, `Void`,
/// `MetaInfo`, and `Enum`), `Pointer`, `MemberPointer`, arrays, and `Function`.
///
/// Explicitly rejects `Record`, `Enum`, `TemplateTypeParm`,
/// `CanonTemplateTypeParm`, `DependentName`, `DependentTemplateSpecialization`,
/// `DependentDecltype`, `Auto`, `DeducedTemplateSpecialization`,
/// `PackExpansion`, `PackIndexing`, `UnaryTransform`, `Invalid`, and any other
/// dependent or unknown type.
pub(crate) fn non_overloadable_type(types: &TypeContext, mut q: QualType) -> bool {
    for _ in 0..64 {
        // Placeholders (`auto` / `decltype(auto)` / CTAD) never qualify.
        if matches!(types.kind(q.ty()), TypeKind::Auto | TypeKind::DeducedTemplateSpecialization) {
            return false;
        }
        // Unwrap sugar (`Typedef`, `Using`, `Elaborated`, `Paren`, `Attributed`,
        // etc.) before inspecting `Decltype` / `TypeOf` / canonical kind.
        let desugared = types.desugar_top(q);
        if desugared != q {
            q = desugared;
            continue;
        }
        // `decltype(expr)` of an instantiation-dependent but non-type-dependent
        // expression (such as `decltype(sizeof(T))`) has canonical form
        // `DependentDecltype(profile)` in Kiln, while its `underlying` is the
        // known concrete type (`size_t`). A type-dependent `decltype(t)` has
        // `underlying == QualType::DEPENDENT`, which fails below.
        match types.view(q.ty()) {
            TypeView::Decltype { underlying, .. } => {
                q = underlying;
                continue;
            }
            TypeView::TypeOf { underlying: Some(u), .. } => {
                q = u;
                continue;
            }
            _ => {}
        }
        let canon = types.canonical(q).ty();
        match types.kind(canon) {
            TypeKind::LValueRef | TypeKind::RValueRef => {
                let Some(inner) = types.pointee(QualType::unqual(canon)) else {
                    return false;
                };
                q = inner;
            }
            TypeKind::Builtin => {
                return matches!(
                    types.builtin(QualType::unqual(canon)),
                    Some(
                        BuiltinType::Bool
                            | BuiltinType::Char
                            | BuiltinType::SChar
                            | BuiltinType::UChar
                            | BuiltinType::WChar
                            | BuiltinType::Char8
                            | BuiltinType::Char16
                            | BuiltinType::Char32
                            | BuiltinType::Short
                            | BuiltinType::UShort
                            | BuiltinType::Int
                            | BuiltinType::UInt
                            | BuiltinType::Long
                            | BuiltinType::ULong
                            | BuiltinType::LongLong
                            | BuiltinType::ULongLong
                            | BuiltinType::Int128
                            | BuiltinType::UInt128
                            | BuiltinType::Float16
                            | BuiltinType::BFloat16
                            | BuiltinType::Float
                            | BuiltinType::Double
                            | BuiltinType::LongDouble
                            | BuiltinType::Float128
                            | BuiltinType::Half
                            | BuiltinType::NullPtr
                            | BuiltinType::Float32
                            | BuiltinType::Float64
                            | BuiltinType::StdFloat128
                            | BuiltinType::Float32x
                            | BuiltinType::Float64x
                    )
                );
            }
            TypeKind::Pointer
            | TypeKind::MemberPointer
            | TypeKind::ConstantArray
            | TypeKind::IncompleteArray
            | TypeKind::VariableArray
            | TypeKind::DependentSizedArray
            | TypeKind::Function => return true,
            _ => return false,
        }
    }
    false
}

/// The operator's own [`DeclName`] for an `oper_lookups` expression (singular:
/// `operator!=` for `!=`, `operator==` for `==`, never widened to a rewrite
/// target so a destination's `operator==` cannot claim to hide `::operator!=`).
fn oper_decl_name(ast: &Ast, expr: ExprId) -> Option<DeclName> {
    let n = ast.exprs.get(expr);
    let oo = match n.kind() {
        ExprKind::BinaryOperator | ExprKind::CompoundAssignOperator | ExprKind::CXXFoldExpr => {
            binary_oper(BinaryOp::from_u8(n.aux())?)?
        }
        ExprKind::UnaryOperator => unary_oper(UnaryOp::from_u8(n.aux())?)?,
        ExprKind::DependentCoawaitExpr => OverloadedOperator::Coawait,
        _ => return None,
    };
    Some(DeclName::operator(oo))
}

fn binary_oper(op: BinaryOp) -> Option<OverloadedOperator> {
    use BinaryOp as B;
    use OverloadedOperator as O;
    Some(match op {
        B::PtrMemD => return None,
        B::PtrMemI => O::ArrowStar,
        B::Mul => O::Star,
        B::Div => O::Slash,
        B::Rem => O::Percent,
        B::Add => O::Plus,
        B::Sub => O::Minus,
        B::Shl => O::LessLess,
        B::Shr => O::GreaterGreater,
        B::Cmp => O::Spaceship,
        B::LT => O::Less,
        B::GT => O::Greater,
        B::LE => O::LessEqual,
        B::GE => O::GreaterEqual,
        B::EQ => O::EqualEqual,
        B::NE => O::ExclaimEqual,
        B::And => O::Amp,
        B::Xor => O::Caret,
        B::Or => O::Pipe,
        B::LAnd => O::AmpAmp,
        B::LOr => O::PipePipe,
        B::Assign => O::Equal,
        B::MulAssign => O::StarEqual,
        B::DivAssign => O::SlashEqual,
        B::RemAssign => O::PercentEqual,
        B::AddAssign => O::PlusEqual,
        B::SubAssign => O::MinusEqual,
        B::ShlAssign => O::LessLessEqual,
        B::ShrAssign => O::GreaterGreaterEqual,
        B::AndAssign => O::AmpEqual,
        B::XorAssign => O::CaretEqual,
        B::OrAssign => O::PipeEqual,
        B::Comma => O::Comma,
    })
}

fn unary_oper(op: UnaryOp) -> Option<OverloadedOperator> {
    use OverloadedOperator as O;
    use UnaryOp as U;
    Some(match op {
        U::PostInc | U::PreInc => O::PlusPlus,
        U::PostDec | U::PreDec => O::MinusMinus,
        U::AddrOf => O::Amp,
        U::Deref => O::Star,
        U::Plus => O::Plus,
        U::Minus => O::Minus,
        U::Not => O::Tilde,
        U::LNot => O::Exclaim,
        U::Coawait => O::Coawait,
        U::Real | U::Imag | U::Extension => return None,
    })
}

/// Precomputed namespace-rule scope and per-context using-directive/declaration
/// index for one translation unit (`m4-trusted-base-gaps.md` §3.1).
pub(crate) struct RuleScope {
    has_used_ns_rule: bool,
    /// `true` during step 1 (post-image walk), `false` during step 4 (pre-image walk).
    is_post: bool,
    /// `KeyId`s matched (destination) by any used namespace rule.
    dest_keys: HashSet<Digest>,
    /// `KeyId`s produced (source) by any used namespace rule.
    source_keys: HashSet<Digest>,
    /// `KeyId`s matched or produced by any used namespace rule (`dest_keys ∪ source_keys`).
    target_keys: HashSet<Digest>,
    /// `KeyId`s of non-global namespaces enclosing any matched or produced
    /// namespace of a used namespace rule.
    enclosing_keys: HashSet<Digest>,
    /// Mapped keys of entities that genuinely moved into a destination namespace
    /// in step 1 (post-image), used by step 4 (pre-image) to distinguish movers
    /// (`scoped = 2`) from non-moving source members (`scoped = 1`; MF1 / WA1).
    moved_keys: HashSet<Digest>,
    /// Per primary lexical context (`ast.first(ctx)`), all `UsingDirective`,
    /// `Using`, `UsingShadow`, `UnresolvedUsingValue`, and
    /// `UnresolvedUsingTypename` declarations lexically inside it (including
    /// from any inline namespace whose members are visible in that context).
    usings_by_ctx: HashMap<DeclId, Vec<DeclId>>,
}

impl RuleScope {
    pub(crate) const fn has_used_ns_rule(&self) -> bool {
        self.has_used_ns_rule
    }

    /// Builds [`RuleScope`] for the post-image walk (step 1) from the observer's
    /// used namespace rules, and returns the serializable [`RelaxScope`] to pass
    /// to the pre-image walk (step 4).
    ///
    /// Must be called after the strict walk's `Output` fields are frozen.
    pub(crate) fn from_post(w: &mut Walk<'_>, used_ns_rules: Vec<Rule>) -> (RuleScope, RelaxScope) {
        let mut scope = Self::build(w.ast, w.rules, true, &used_ns_rules, &[], &[]);
        let moved_keys =
            if scope.has_used_ns_rule { scope.collect_moved_keys(w) } else { Vec::new() };
        scope.moved_keys = moved_keys.iter().copied().collect();
        let mut enclosing_keys: Vec<Digest> = scope.enclosing_keys.iter().copied().collect();
        enclosing_keys.sort_unstable();
        let carry = RelaxScope { used_ns_rules, enclosing_keys, moved_keys };
        (scope, carry)
    }

    /// Builds [`RuleScope`] for the pre-image walk (step 4) from the
    /// [`RelaxScope`] carried from step 1.
    pub(crate) fn from_pre(ast: &Ast, carry: &RelaxScope) -> RuleScope {
        let empty = RuleTable::empty();
        Self::build(
            ast,
            &empty,
            false,
            &carry.used_ns_rules,
            &carry.enclosing_keys,
            &carry.moved_keys,
        )
    }

    fn build(
        ast: &Ast,
        rules: &RuleTable,
        is_post: bool,
        used_ns_rules: &[Rule],
        extra_enclosing: &[Digest],
        carried_moved: &[Digest],
    ) -> RuleScope {
        let has_used_ns_rule = !used_ns_rules.is_empty();
        let mut dest_keys: HashSet<Digest> = HashSet::new();
        let mut source_keys: HashSet<Digest> = HashSet::new();
        let mut target_keys: HashSet<Digest> = HashSet::new();
        let mut enclosing_keys: HashSet<Digest> = extra_enclosing.iter().copied().collect();
        let moved_keys: HashSet<Digest> = carried_moved.iter().copied().collect();
        for r in used_ns_rules {
            if r.kind != KeyKind::Namespace {
                continue;
            }
            let matched = Key {
                kind: KeyKind::Namespace,
                parent: r.parent,
                name: r.name.clone(),
                disc: r.disc,
            }
            .id();
            let produced = Key {
                kind: KeyKind::Namespace,
                parent: r.to_parent,
                name: r.to_name.clone(),
                disc: r.disc,
            }
            .id();
            dest_keys.insert(matched);
            source_keys.insert(produced);
            target_keys.insert(matched);
            target_keys.insert(produced);
            if let Parent::Unit(p) = r.parent {
                enclosing_keys.insert(p);
            }
            if let Parent::Unit(p) = r.to_parent {
                enclosing_keys.insert(p);
            }
        }

        // Single pass over the AST's declarations:
        // 1. Expand `enclosing_keys` with all strict AST ancestors of any
        //    namespace whose unmapped or mapped key is in `target_keys` or
        //    `enclosing_keys`.
        // 2. Index every `UsingDirective` / `Using` / `UsingShadow` /
        //    `UnresolvedUsing*` by its enclosing lexical context (and enclosing
        //    namespaces through inline namespaces) for O(1) `hider` checks.
        let mut usings_by_ctx: HashMap<DeclId, Vec<DeclId>> = HashMap::new();
        let mut seen_ns: HashSet<DeclId> = HashSet::new();
        if has_used_ns_rule {
            for d in ast.decls.ids() {
                let node = ast.decls.get(d);
                match node.kind() {
                    DeclKind::Namespace => {
                        let first = ast.first(d);
                        if !seen_ns.insert(first) {
                            continue;
                        }
                        let keys = namespace_keys(ast, rules, first);
                        let is_target_or_enclosing = keys
                            .iter()
                            .any(|k| target_keys.contains(k) || enclosing_keys.contains(k));
                        if is_target_or_enclosing {
                            let mut cur = enclosing_namespace(ast, first);
                            for _ in 0..CHAIN_LIMIT {
                                let Some(anc) = cur else { break };
                                for k in namespace_keys(ast, rules, anc) {
                                    enclosing_keys.insert(k);
                                }
                                cur = enclosing_namespace(ast, anc);
                            }
                        }
                    }
                    DeclKind::UsingDirective => {
                        if !is_implicit_unnamed_ns_using(ast, d) {
                            index_using_decl(ast, d, &mut usings_by_ctx);
                        }
                    }
                    DeclKind::Using
                    | DeclKind::UsingShadow
                    | DeclKind::UnresolvedUsingValue
                    | DeclKind::UnresolvedUsingTypename => {
                        index_using_decl(ast, d, &mut usings_by_ctx);
                    }
                    _ => {}
                }
            }
        }

        RuleScope {
            has_used_ns_rule,
            is_post,
            dest_keys,
            source_keys,
            target_keys,
            enclosing_keys,
            moved_keys,
            usings_by_ctx,
        }
    }

    /// Collects the sorted list of mapped `KeyId`s for entities in step 1
    /// (post-image) that genuinely moved into a destination (`dest_keys`)
    /// namespace under the rules: `mapped` (`owned && !existing`, no cause),
    /// a clean key, and not also remaining unmoved in a source namespace.
    /// A mover is told by ownership and mapping, not by its key changing
    /// (WP-189 FR5, re-check d WA-d1): an entity with C language linkage keeps
    /// its key across the rule (`digest-kinds.md` §5.2, its parent is
    /// `c_linkage`, not the namespace), yet moves with its declaration.
    fn collect_moved_keys(&self, w: &mut Walk<'_>) -> Vec<Digest> {
        let ast = w.ast;
        let rules = w.rules;
        let mut seen: HashSet<DeclId> = HashSet::new();
        let mut moved_candidates: HashSet<Digest> = HashSet::new();
        let mut unmoved_source: HashSet<Digest> = HashSet::new();
        for d in ast.decls.ids() {
            let kind = ast.decls.get(d).kind();
            if !matches!(
                info(kind).role,
                Role::Entity(k)
                    if !matches!(
                        k,
                        KeyKind::Namespace | KeyKind::UsingDeclaration | KeyKind::UsingShadow
                    )
            ) {
                continue;
            }
            let e = w.entity(d);
            if !seen.insert(e) {
                continue;
            }
            if matches!(ast.templ_link(e).get(), Some((TemplLinkKind::Pattern, _))) {
                continue;
            }
            if w.is_local(e) {
                continue;
            }
            let Some(innermost_ns) = semantic_enclosing_namespace(ast, e) else {
                continue;
            };
            let (in_dest, in_source) = self.ns_dest_source(ast, rules, innermost_ns);
            if !in_dest && !in_source {
                continue;
            }
            let (mapped, mapped_cause) = w.mapped_res(e);
            if in_dest
                && mapped
                && mapped_cause.is_none()
                && let KeyRes::Key { id, cause: None, .. } = w.key(e)
            {
                moved_candidates.insert(id);
            }
            if in_source
                && (!in_dest || !mapped)
                && let KeyRes::Key { id, cause: None, .. } = w.key(e)
            {
                unmoved_source.insert(id);
            }
        }
        let mut moved: Vec<Digest> =
            moved_candidates.into_iter().filter(|k| !unmoved_source.contains(k)).collect();
        moved.sort_unstable();
        moved
    }

    /// Returns `(in_dest, in_source)` for `innermost_ns` and all of its
    /// enclosing ancestor namespaces.
    fn ns_dest_source(&self, ast: &Ast, rules: &RuleTable, innermost_ns: DeclId) -> (bool, bool) {
        let mut in_dest = false;
        let mut in_source = false;
        let mut cur = Some(innermost_ns);
        for _ in 0..CHAIN_LIMIT {
            let Some(ns) = cur else { break };
            if !in_dest && self.is_dest_namespace(ast, rules, ns) {
                in_dest = true;
            }
            if !in_source && self.is_source_namespace(ast, rules, ns) {
                in_source = true;
            }
            if in_dest && in_source {
                break;
            }
            cur = enclosing_namespace(ast, ns);
        }
        (in_dest, in_source)
    }

    /// Computes `scoped` for entity `decl` at a site whose context moved
    /// (`ctx_moved`, [`Self::site_context_moved`]) or did not
    /// (`m4-trusted-base-gaps.md` §3.1; WP-189 FR1 MF1, FR2 MF1/MF2):
    /// - [`SCOPED_RULE`] (`2`, passes only at a main-file site, lost or
    ///   gained; WP-189 FR3, FR4): the site's context moved, and
    ///   - in the post-image (step 1): `decl` is a member of a destination
    ///     (`matched`) namespace of a used rule (or nested in one) whose key
    ///     is a moved key (`moved_keys`): a mover;
    ///   - in the pre-image (step 4): `decl` is a member of a source
    ///     (`produced`) namespace of a used rule (or nested in one) that is
    ///     **owned** (not read-only) AND **actually moved** into a destination
    ///     namespace in post (`moved_keys`).
    /// - [`SCOPED_EXISTING`] (`5`, passes when gained; FR4): in the post-image,
    ///   at a moved context, any other destination member (an existing one,
    ///   WA2: the §8 limit);
    /// - [`SCOPED_STAYER`] (`4`, never passes): as `2` or `5`, but the site's context
    ///   did not move (WA-S: a stayer that loses or gains a rule-namespace
    ///   member; ADL is no argument, an `int` converted to a moved class finds
    ///   nothing by ADL).
    /// - [`SCOPED_NON_MOVING`] (`3`, passes only when lost at a main-file site,
    ///   `spec/verify.md` §4 step 2r): a member of a source namespace that does
    ///   not move (read-only, or owned but pinned/unmoved in post; MF1 / WA1 /
    ///   WA-H), or, in the pre-image, a member of a destination namespace
    ///   (an existing destination member, which does not move either). No
    ///   `hider` makes it pass: the hider says the chain stopped at a rule
    ///   namespace, not that the member is still reachable.
    /// - [`SCOPED_ENCLOSING`] (`1`, passes with `hider` in the lacking image): a
    ///   member of a namespace (through classes and inline namespaces) that
    ///   encloses a rule's namespace (the global namespace always does when at
    ///   least one namespace rule is used);
    /// - [`SCOPED_UNRELATED`] (`0`): unrelated (or no namespace rule is used).
    pub(crate) fn scoped_of_entity(
        &self,
        w: &mut Walk<'_>,
        decl: DeclId,
        elem_key: Option<Digest>,
        ctx_moved: bool,
    ) -> u64 {
        if !self.has_used_ns_rule {
            return SCOPED_UNRELATED;
        }
        let ast = w.ast;
        let rules = w.rules;
        let e = ast.first(ast.strip_shadow(decl));
        // Climb from `e`'s semantic `ctx` through classes/enums/linkage specs to
        // its innermost enclosing namespace (or `None` for the global namespace).
        let innermost_ns = semantic_enclosing_namespace(ast, e);
        let rule_member = if ctx_moved { SCOPED_RULE } else { SCOPED_STAYER };
        if Self::c_linkage_split(w, e) {
            return SCOPED_UNRELATED;
        }

        if let Some(ns) = innermost_ns {
            let (in_dest, in_source) = self.ns_dest_source(ast, rules, ns);
            if self.is_post {
                if in_dest {
                    // FR4 (N-c1): a mover (its key moved) is told apart from an
                    // existing destination member; only the latter's gain is
                    // inside the §8 limit.
                    let mover = elem_key.is_some_and(|k| self.moved_keys.contains(&k));
                    return if !ctx_moved {
                        SCOPED_STAYER
                    } else if mover {
                        SCOPED_RULE
                    } else {
                        SCOPED_EXISTING
                    };
                }
                if in_source {
                    return SCOPED_NON_MOVING;
                }
            } else {
                if in_source {
                    let owned_in_pre = {
                        let saved = w.owned_state.query;
                        w.owned_state.query = true;
                        let ok = w.owned(e);
                        w.owned_state.query = saved;
                        ok
                    };
                    let moved_in_post = elem_key.is_some_and(|k| self.moved_keys.contains(&k));
                    return if owned_in_pre && moved_in_post {
                        rule_member
                    } else {
                        SCOPED_NON_MOVING
                    };
                }
                if in_dest {
                    return SCOPED_NON_MOVING;
                }
            }
        }

        // Not in a target namespace. Climb through inline namespaces to find
        // the namespace `N` that `e` is a member of (`m4-trusted-base-gaps.md`
        // §3.1: "from the namespace N the entity is a member of (through classes
        // and inline namespaces)").
        let mut non_inline = innermost_ns;
        for _ in 0..CHAIN_LIMIT {
            let Some(ns) = non_inline else { break };
            if !is_inline_ns(ast, ns) {
                break;
            }
            non_inline = enclosing_namespace(ast, ns);
        }

        match non_inline {
            // The global namespace always encloses every rule's namespace.
            None => SCOPED_ENCLOSING,
            Some(ns) => {
                if namespace_keys(ast, rules, ns).iter().any(|k| self.enclosing_keys.contains(k)) {
                    SCOPED_ENCLOSING
                } else {
                    SCOPED_UNRELATED
                }
            }
        }
    }

    /// Whether `e` has C language linkage and its declarations do not give
    /// it one class (WP-189 FR5): they lie in more than one namespace (the
    /// global namespace counts as one), or it is not owned yet one of them
    /// lies in a file that is not read-only by its own path. Such an entity
    /// is a member of every namespace one of its declarations is in
    /// (`digest.md` §3, `c_linkage`) and keeps its key across the rule, so
    /// neither its first declaration's namespace nor its key tells whether
    /// the edit moved it: its element never passes (fail closed). A chain
    /// longer than `REDECL_LIMIT` is split.
    fn c_linkage_split(w: &mut Walk<'_>, e: DeclId) -> bool {
        let ast = w.ast;
        if !(info(ast.decls.get(e).kind()).c_linkage && w.in_c_linkage(e)) {
            return false;
        }
        let limit = w
            .relax
            .as_ref()
            .map_or(crate::units::REDECL_LIMIT, |r| r.config.c_linkage_redecl_limit());
        let chain = w.chain(e);
        if chain.len() > limit {
            return true;
        }
        let ns = semantic_enclosing_namespace(ast, e);
        if chain.iter().any(|&d| semantic_enclosing_namespace(ast, d) != ns) {
            return true;
        }
        let owned = {
            let saved = w.owned_state.query;
            w.owned_state.query = true;
            let ok = w.owned(e);
            w.owned_state.query = saved;
            ok
        };
        !owned
            && chain.iter().any(|&d| {
                let loc = w.sm.expansion_loc(ast.decls.get(d).loc());
                w.buffer_of(loc).is_some_and(|f| !w.file_read_only(f))
            })
    }

    /// Whether the context of a site moved (WP-189 FR2 MF2): the outermost
    /// entity enclosing the site below its namespace (from `enclosing`, the
    /// site's written-reference `enclosing` declaration, climbing semantic
    /// contexts through classes, functions and lambdas; a pattern stands for
    /// its template, and a specialisation its template) has its key in
    /// `moved_keys`, which holds the
    /// namespace-level movers (a member moves with its class); a closure is
    /// judged by its owner ([`Self::context_entity`], FR4). Fails closed
    /// (`false`) when no entity encloses the site, or its key cannot be
    /// formed.
    pub(crate) fn site_context_moved(&self, w: &mut Walk<'_>, enclosing: Option<DeclId>) -> bool {
        if !self.has_used_ns_rule {
            return false;
        }
        let ast = w.ast;
        let mut outer: Option<DeclId> = None;
        let mut cur = enclosing;
        for _ in 0..CHAIN_LIMIT {
            let Some(d) = cur else { return false };
            let kind = ast.decls.get(d).kind();
            if matches!(kind, DeclKind::Namespace | DeclKind::TranslationUnit) {
                let Some(o) = outer else { return false };
                let Some(e) = Self::context_entity(w, o) else { return false };
                return matches!(
                    w.key(e),
                    KeyRes::Key { id, cause: None, .. } if self.moved_keys.contains(&id)
                );
            }
            if matches!(
                info(kind).role,
                Role::Entity(k)
                    if !matches!(
                        k,
                        KeyKind::Namespace | KeyKind::UsingDeclaration | KeyKind::UsingShadow
                    )
            ) {
                outer = Some(d);
            }
            cur = ast.decls.get(d).ctx();
        }
        false
    }

    /// The entity whose move decides a site's context (WP-189 FR2 MF2, FR4
    /// SF-c1/OR-c1): `o`'s entity; a specialisation (explicit or partial)
    /// moves with its template; a local entity (a closure type at namespace
    /// scope, `inline auto lam = [](auto t) { ... };`) with its owner, the
    /// variable or function whose stream numbers it (`digest.md` §4.3).
    /// `None` when a local entity has no owner, or the chain does not end
    /// (fail closed).
    fn context_entity(w: &Walk<'_>, o: DeclId) -> Option<DeclId> {
        let ast = w.ast;
        let mut e = w.entity(o);
        for _ in 0..CHAIN_LIMIT {
            if let Some((_, si)) = ast.spec_info(e) {
                e = w.entity(si.template);
            } else if let Some((_, pi)) = ast.partial_spec_info(e) {
                e = w.entity(pi.template);
            }
            if !w.is_local(e) {
                return Some(e);
            }
            e = w.entity(crate::local::owner(w, e)?);
        }
        None
    }

    fn is_dest_namespace(&self, ast: &Ast, rules: &RuleTable, ns: DeclId) -> bool {
        let (unmapped, pre_map, _) = namespace_key_triple(ast, rules, ns);
        self.dest_keys.contains(&unmapped) || self.dest_keys.contains(&pre_map)
    }

    fn is_source_namespace(&self, ast: &Ast, rules: &RuleTable, ns: DeclId) -> bool {
        let (unmapped, _, _) = namespace_key_triple(ast, rules, ns);
        self.source_keys.contains(&unmapped)
    }

    fn is_target_namespace(&self, ast: &Ast, rules: &RuleTable, ns: DeclId) -> bool {
        namespace_keys(ast, rules, ns).iter().any(|k| self.target_keys.contains(k))
    }

    /// The state of the site's lexical chain ([`Chain`]) at a written
    /// reference (`m4-trusted-base-gaps.md` §3.1, revision 2 ruling; WP-189;
    /// FR5): `hider` is [`Chain::Hider`] (some namespace on the chain that a
    /// used rule matches or produces, or nested in one, declares a visible
    /// non-shadow member with the name before the site, and no
    /// using-directive or using-declaration of the name is on the chain up to
    /// and including it before the site), `clear` is [`Chain::Clear`].
    pub(crate) fn chain_on_lexical_chain(
        &self,
        ast: &Ast,
        sm: &SourceManager,
        rules: &RuleTable,
        entry_id: WrittenRefId,
        site_name: Option<DeclName>,
    ) -> Chain {
        let entry = ast.written_refs.get(entry_id);
        self.chain_at(ast, sm, rules, entry.enclosing, entry.range.lo, site_name)
    }

    /// Walks the site's lexical chain from `enclosing` up to the global
    /// namespace (WP-189 FR5, WA-fr5-u; `spec/digest.md` §8.1 `hider` and
    /// `clear`). At each scope, a using-directive, or a using-declaration of
    /// `site_name`, declared before `site_loc` (or without a location) closes
    /// the chain ([`Chain::Closed`]); a namespace a used rule matches or
    /// produces (or nested in one) that declares a visible non-shadow member
    /// named `site_name` before `site_loc` is a hider ([`Chain::Hider`]);
    /// reaching the global namespace is [`Chain::Clear`]. A site whose name,
    /// location or chain cannot be named, or a chain longer than the limit,
    /// is [`Chain::Closed`] (fail closed).
    pub(crate) fn chain_at(
        &self,
        ast: &Ast,
        sm: &SourceManager,
        rules: &RuleTable,
        enclosing: Option<DeclId>,
        site_loc: Loc,
        site_name: Option<DeclName>,
    ) -> Chain {
        if !self.has_used_ns_rule {
            return Chain::Closed;
        }
        let Some(site_name) = site_name else {
            return Chain::Closed;
        };
        if !site_loc.is_valid() {
            return Chain::Closed;
        }
        let Some(start) = enclosing else {
            return Chain::Closed;
        };

        let mut cur = Some(start);
        for _ in 0..CHAIN_LIMIT {
            let Some(scope) = cur else {
                return Chain::Closed;
            };
            let kind = ast.decls.get(scope).kind();
            if kind == DeclKind::TranslationUnit {
                // Global namespace is never a rule's matched/produced namespace:
                // ordinary lookup from the site reached it unhindered.
                return Chain::Clear;
            }
            // Transparent lexical wrappers (`LinkageSpec`, `Export`) are stepped
            // through; their using declarations are indexed onto their enclosing
            // context.
            if matches!(kind, DeclKind::LinkageSpec | DeclKind::Export) {
                cur = ast.decls.lexical_ctx(scope);
                continue;
            }

            // Fail closed if this scope on the lexical chain contains a
            // using-directive (before `site_loc`, or with an invalid location)
            // or a using-declaration for `site_name`.
            let primary = ast.first(scope);
            if let Some(usings) = self.usings_by_ctx.get(&primary) {
                for &u in usings {
                    let unode = ast.decls.get(u);
                    let uk = unode.kind();
                    let uloc = unode.loc();
                    let applies = match uk {
                        DeclKind::UsingDirective => true,
                        DeclKind::Using
                        | DeclKind::UsingShadow
                        | DeclKind::UnresolvedUsingValue
                        | DeclKind::UnresolvedUsingTypename => unode.name() == site_name,
                        _ => false,
                    };
                    if applies && (!uloc.is_valid() || declared_before_site(sm, uloc, site_loc)) {
                        return Chain::Closed;
                    }
                }
            }

            if kind == DeclKind::Namespace && self.ns_is_scoped_2(ast, rules, primary) {
                // Check if `primary` (including its redeclarations and inline
                // namespaces) declares a visible non-shadow member with
                // `site_name` strictly before `site_loc`.
                for cand in ast.lookup_local(primary, site_name).iter() {
                    if ast.decls.get(cand).kind() == DeclKind::UsingShadow {
                        continue;
                    }
                    let has_visible_before = ast.redecls_of(cand).any(|r| {
                        let rn = ast.decls.get(r);
                        if rn.misc().friend() == FriendKind::Undeclared {
                            return false;
                        }
                        if rn.kind() == DeclKind::FunctionTemplate
                            && ast.template_info(r).and_then(|ti| ti.pattern).is_some_and(|p| {
                                ast.decls.get(p).misc().friend() == FriendKind::Undeclared
                            })
                        {
                            return false;
                        }
                        let rloc = rn.loc();
                        rloc.is_valid() && declared_before_site(sm, rloc, site_loc)
                    });
                    if has_visible_before {
                        return Chain::Hider(primary);
                    }
                }
            }

            cur = ast.decls.lexical_ctx(scope);
        }
        // Chain limit exceeded: fail closed.
        Chain::Closed
    }

    /// The hider's declarations (WP-189 FR6, re-check e WE1): the
    /// `ref_bytes` of every member of the hiding namespace `ns` (its
    /// redeclarations and inline namespaces included) named `site_name` that
    /// is not a using-shadow and not only an undeclared friend, ascending and
    /// without duplicates. A superset of what ordinary lookup from the site
    /// found there, so a member declared after the site counts too (fail
    /// closed). A differing `scoped` 1 element passes only when none of these
    /// is in the set of the image that has the element (`spec/digest.md`
    /// §8.1): the image that has it must not reach the hider by some other
    /// path, such as a using-directive or using-declaration in the global
    /// namespace. `None` when a reference cannot be written (a cause, or a
    /// local): the site then has no hider (fail closed).
    pub(crate) fn hider_refs(
        w: &mut Walk<'_>,
        ns: DeclId,
        site_name: DeclName,
    ) -> Option<Vec<Vec<u8>>> {
        let ast = w.ast;
        let mut out: Vec<Vec<u8>> = Vec::new();
        for cand in ast.lookup_local(ns, site_name).iter() {
            if ast.decls.get(cand).kind() == DeclKind::UsingShadow {
                continue;
            }
            let declared = ast.redecls_of(cand).any(|r| {
                let rn = ast.decls.get(r);
                if rn.misc().friend() == FriendKind::Undeclared {
                    return false;
                }
                !(rn.kind() == DeclKind::FunctionTemplate
                    && ast.template_info(r).and_then(|ti| ti.pattern).is_some_and(|p| {
                        ast.decls.get(p).misc().friend() == FriendKind::Undeclared
                    }))
            });
            if !declared {
                continue;
            }
            let mut one = Stream::new();
            let before_locals = w.unit.local_uses;
            w.write_ref(&mut one, cand);
            if one.cause().is_some() || w.unit.local_uses != before_locals {
                return None;
            }
            out.push(one.as_bytes().to_vec());
        }
        out.sort();
        out.dedup();
        Some(out)
    }

    fn ns_is_scoped_2(&self, ast: &Ast, rules: &RuleTable, ns: DeclId) -> bool {
        let mut cur = Some(ast.first(ns));
        for _ in 0..CHAIN_LIMIT {
            let Some(n) = cur else { return false };
            if self.is_target_namespace(ast, rules, n) {
                return true;
            }
            cur = enclosing_namespace(ast, n);
        }
        false
    }
}

/// Encodes all per-specialisation selection rows (`sel`, `m4-trusted-base-gaps.md`
/// §3.2) for a set site's `(slot, entry)` pairs, returning `(sel_rows, rows_count)`
/// or `None` if any row cannot be written determinately.
///
/// Each row records its `PatternNode` `slot` (`0` for `Expr` or `Oper(_, 0)`,
/// `1` for `Oper(_, 1)`) so a binary fold's second operator slot is distinct from
/// the first and a swap of selections across slots is visible (WP-189 SF3).
///
/// Must be called after the strict walk is frozen, with `w.rule_use == None`
/// and a clean `UnitState::default()` on `w.unit`.
pub(crate) fn encode_sel_rows(
    w: &mut Walk<'_>,
    entries: &[(u8, WrittenRefId)],
    specs_by_entry: &HashMap<WrittenRefId, Vec<SpecRefId>>,
) -> Option<(Vec<Vec<u8>>, u64)> {
    let mut rows_with_kind: Vec<(Vec<u8>, u64)> = Vec::new();
    for &(slot, entry) in entries {
        let Some(spec_ids) = specs_by_entry.get(&entry) else { continue };
        for &sid in spec_ids {
            let row = *w.ast.written_refs.spec(sid);
            rows_with_kind.push(encode_one_sel_row(w, slot, row)?);
        }
    }
    // Sort and deduplicate so `rows` matches the deduplicated `sel` rows and is
    // independent of recording order across binary-fold slots.
    rows_with_kind.sort_unstable();
    rows_with_kind.dedup();
    let count_1_2 = rows_with_kind.iter().filter(|&&(_, k)| k == 1 || k == 2).count() as u64;
    let sel_rows = rows_with_kind.into_iter().map(|(b, _)| b).collect();
    Some((sel_rows, count_1_2))
}

fn encode_one_sel_row(w: &mut Walk<'_>, slot: u8, row: SpecRef) -> Option<(Vec<u8>, u64)> {
    let mut s = Stream::new();
    let before_locals = w.unit.local_uses;
    w.write_ref(&mut s, row.spec);
    s.uv(u64::from(slot));
    let kind: u64 = if let Some(ent) = row.entity {
        let target = w.entity(w.ast.strip_shadow(ent));
        s.uv(1);
        w.write_ref(&mut s, target);
        1
    } else if row.flags & SPEC_BUILTIN != 0 {
        s.uv(2);
        2
    } else {
        s.uv(3);
        3
    };
    let flags: u64 =
        u64::from(row.flags & REF_REWRITTEN != 0) | (u64::from(row.flags & REF_REVERSED != 0) << 1);
    s.uv(flags);
    if s.cause().is_some() || w.unit.local_uses != before_locals {
        return None;
    }
    Some((s.as_bytes().to_vec(), kind))
}

/// Indexes a using-directive or using-declaration `d` onto its enclosing
/// non-transparent lexical context (and onto enclosing namespaces through inline
/// and unnamed namespaces, matching `[namespace.def.general]/7` and
/// `[namespace.unnamed]/1`).
fn index_using_decl(ast: &Ast, d: DeclId, out: &mut HashMap<DeclId, Vec<DeclId>>) {
    let mut cur = ast.decls.lexical_ctx(d);
    let mut target = None;
    for _ in 0..CHAIN_LIMIT {
        let Some(c) = cur else { break };
        match ast.decls.get(c).kind() {
            DeclKind::LinkageSpec | DeclKind::Export => cur = ast.decls.lexical_ctx(c),
            DeclKind::TranslationUnit => break,
            _ => {
                target = Some(ast.first(c));
                break;
            }
        }
    }
    let Some(mut ctx) = target else { return };
    for _ in 0..CHAIN_LIMIT {
        out.entry(ctx).or_default().push(d);
        if ast.decls.get(ctx).kind() == DeclKind::Namespace
            && (is_inline_ns(ast, ctx) || is_unnamed_ns(ast, ctx))
        {
            match enclosing_namespace(ast, ctx) {
                Some(parent) => ctx = parent,
                None => break,
            }
        } else {
            break;
        }
    }
}

/// True for the compiler-synthesized `using namespace <unnamed>;` that Kiln
/// inserts for an unnamed namespace in its enclosing namespace. Any explicit
/// using-directive or using-declaration inside that unnamed namespace is
/// propagated onto the enclosing namespace by [`index_using_decl`].
fn is_implicit_unnamed_ns_using(ast: &Ast, d: DeclId) -> bool {
    let node = ast.decls.get(d);
    if !node.has(DeclFlags::IMPLICIT) {
        return false;
    }
    let Some(ns) = ast.using_target(d) else {
        return false;
    };
    is_unnamed_ns(ast, ns)
}

fn is_unnamed_ns(ast: &Ast, ns: DeclId) -> bool {
    let n = ast.decls.get(ast.first(ns));
    n.kind() == DeclKind::Namespace && n.name() == DeclName::EMPTY
}

fn is_inline_ns(ast: &Ast, ns: DeclId) -> bool {
    ast.decls
        .namespace(ast.first(ns))
        .is_some_and(slip_kiln::kiln::ast::decl::NamespaceData::is_inline)
}

/// Innermost enclosing semantic namespace of `d` (climbing through classes,
/// enums, functions, linkage specs, etc.), or `None` for the global namespace.
fn semantic_enclosing_namespace(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let mut cur = ast.decls.get(d).ctx();
    for _ in 0..CHAIN_LIMIT {
        let c = cur?;
        let n = ast.decls.get(c);
        match n.kind() {
            DeclKind::Namespace => return Some(ast.first(c)),
            DeclKind::TranslationUnit => return None,
            _ => cur = n.ctx(),
        }
    }
    None
}

/// Immediate enclosing namespace of namespace `ns` (skipping `LinkageSpec` /
/// `Export`), or `None` for the global namespace.
fn enclosing_namespace(ast: &Ast, ns: DeclId) -> Option<DeclId> {
    let mut cur = ast.decls.get(ast.first(ns)).ctx();
    for _ in 0..CHAIN_LIMIT {
        let c = cur?;
        let n = ast.decls.get(c);
        match n.kind() {
            DeclKind::Namespace => return Some(ast.first(c)),
            DeclKind::TranslationUnit => return None,
            _ => cur = n.ctx(),
        }
    }
    None
}

/// Pure computation of a namespace's `(unmapped, pre_map, mapped)` `KeyId`s
/// without touching any `Walk` memo or counter.
fn namespace_key_triple(ast: &Ast, rules: &RuleTable, ns: DeclId) -> (Digest, Digest, Digest) {
    let mut chain = Vec::new();
    let mut cur = Some(ast.first(ns));
    for _ in 0..CHAIN_LIMIT {
        let Some(n) = cur else { break };
        chain.push(n);
        cur = enclosing_namespace(ast, n);
    }
    chain.reverse();

    let mut unmapped_parent = Parent::Root;
    let mut mapped_parent = Parent::Root;
    let mut last_unmapped = Digest([0; 32]);
    let mut last_pre_map = Digest([0; 32]);
    let mut last_mapped = Digest([0; 32]);

    for n in chain {
        let name = ns_key_name(ast, n);
        let uk = Key {
            kind: KeyKind::Namespace,
            parent: unmapped_parent,
            name: name.clone(),
            disc: None,
        };
        let uid = uk.id();
        unmapped_parent = Parent::Unit(uid);
        last_unmapped = uid;

        let pre_k = Key { kind: KeyKind::Namespace, parent: mapped_parent, name, disc: None };
        let pre_id = pre_k.id();
        let mk = rules.map(pre_k);
        let mid = mk.id();
        mapped_parent = Parent::Unit(mid);
        last_pre_map = pre_id;
        last_mapped = mid;
    }

    (last_unmapped, last_pre_map, last_mapped)
}

/// Pure computation of a namespace's distinct `KeyId`s (unmapped, pre-map
/// under mapped parent, and rule-mapped) without touching any `Walk` memo or
/// counter.
fn namespace_keys(ast: &Ast, rules: &RuleTable, ns: DeclId) -> Vec<Digest> {
    let (u, p, m) = namespace_key_triple(ast, rules, ns);
    let mut out = Vec::with_capacity(3);
    for id in [u, p, m] {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

fn ns_key_name(ast: &Ast, ns: DeclId) -> Name {
    let first = ast.first(ns);
    if let Some(sym) = ast.decls.get(first).name().as_ident() {
        let text = ast.symbols().as_str(sym);
        if !text.is_empty() {
            return Name::Identifier(text.as_bytes().to_vec());
        }
    }
    Name::Anonymous
}

/// True iff `decl_loc` is strictly before `site_loc` in translation-unit order
/// (across `#include` chains and macro expansions). Fails closed (`false`) if
/// either location is invalid or the two chains share no common file.
fn declared_before_site(sm: &SourceManager, decl_loc: Loc, site_loc: Loc) -> bool {
    if !decl_loc.is_valid() || !site_loc.is_valid() {
        return false;
    }
    let chain = |l: Loc| {
        let mut v = Vec::new();
        let mut cur = sm.expansion_loc(l);
        while let Some((f, off)) = sm.offset_of(cur) {
            v.push((f, off));
            let inc = sm.include_loc(cur);
            if !inc.is_valid() || v.len() > 256 {
                break;
            }
            cur = sm.expansion_loc(inc);
        }
        v
    };
    let (ca, cb) = (chain(decl_loc), chain(site_loc));
    for (i, &(fa, oa)) in ca.iter().enumerate() {
        if let Some(j) = cb.iter().position(|&(fb, _)| fb == fa) {
            let ob = cb[j].1;
            if oa != ob {
                return oa < ob;
            }
            if i != j {
                return i < j;
            }
            // Same expansion offset in the same file (e.g. both expanded from
            // one macro invocation): compare spelling locations in the macro
            // definition; fail closed if they are in different files or equal.
            let sa = sm.spelling_loc(decl_loc);
            let sb = sm.spelling_loc(site_loc);
            if let (Some((sfa, soa)), Some((sfb, sob))) = (sm.offset_of(sa), sm.offset_of(sb))
                && sfa == sfb
            {
                return soa < sob;
            }
            return false;
        }
    }
    // Disjoint include trees: fail closed.
    false
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::ast::expr::ExprKind;
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

    use super::is_non_overloadable_oper;

    /// Parses `header + "\n" + fn_src` and returns `(expr_kind, is_non_overloadable)`
    /// for every binary / compound-assign / fold operator expression in `fn_src`.
    fn oper_verdicts_in(header: &str, fn_src: &str) -> Vec<(ExprKind, bool)> {
        let full = format!("{header}\n{fn_src}\n");
        let min_off = header.len() as u32;
        let files = [("main.cpp", full.as_str())];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "parse errors in `{fn_src}`:\n{}", p.diagnostics);
            let ast = p.ast;
            let mut out = Vec::new();
            for i in 1..=ast.exprs.len() {
                let Some(e) = slip_kiln::kiln::ast::ExprId::try_new(i as u32) else {
                    continue;
                };
                let n = ast.exprs.get(e);
                if !matches!(
                    n.kind(),
                    ExprKind::BinaryOperator
                        | ExprKind::CompoundAssignOperator
                        | ExprKind::CXXFoldExpr
                ) {
                    continue;
                }
                let loc = n.loc();
                if loc.is_valid()
                    && let Some((_, off)) = p.sm.offset_of(p.sm.expansion_loc(loc))
                    && off < min_off
                {
                    continue;
                }
                out.push((n.kind(), is_non_overloadable_oper(ast, e)));
            }
            out
        })
        .expect("snippet parses")
    }

    /// Directly tests WP-189 Option 2's `is_non_overloadable_oper` predicate on
    /// every qualifying and non-qualifying C++ type/operand combination.
    /// Kills Option 2 mutants:
    /// - Admit `Dependent` types
    /// - Admit enums
    /// - Check only the first operand
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "table-driven Option 2 qualifying and adversarial non-qualifying type cases"
    )]
    fn opt2_predicate_qualifying_and_adversarial_non_qualifying() {
        let header = r"
            enum E { E0 = 0 };
            enum class SE { A = 0 };
            struct Box { int v; };
            template <class T> struct Wrap { using type = T; };
            template <class T> concept IsInt = __is_same(T, int);
            template <class T> constexpr bool flag = true;
        ";

        let qualifying = [
            ("q_ptr_ne", "template <class T> bool f(T* a, T* b) { return a != b; }"),
            ("q_ptr_sub", "template <class T> auto f(T* a, T* b) { return a - b; }"),
            ("q_ptr_add_assign", "template <class T> T* f(T* a, int n) { a += n; return a; }"),
            ("q_ref_ptr", "template <class T> bool f(T*& a, T* const& b) { return a != b; }"),
            (
                "q_dep_name_ptr",
                "template <class T> bool f(typename Wrap<T>::type* a, typename Wrap<T>::type* b) { return a != b; }",
            ),
            (
                "q_decltype_sizeof",
                "template <class T> auto f() { decltype(sizeof(T)) x = 1; decltype(sizeof(T)) y = 2; return x + y; }",
            ),
            (
                "q_req_bool",
                "template <class T> int f(T) requires (decltype(sizeof(T) > 0)(sizeof(T) > 0) && decltype(sizeof(T) < 16)(sizeof(T) < 16)) { return 0; }",
            ),
            (
                "q_concept_fold",
                "template <class... Ts> int f(Ts...) requires (IsInt<Ts> && ...) { return 0; }",
            ),
            (
                "q_fn_ptr",
                "template <class T> bool f(void (*a)(T), void (*b)(T)) { return a == b; }",
            ),
            ("q_mem_ptr", "template <class T> bool f(int T::*a, int T::*b) { return a == b; }"),
            ("q_arr", "template <class T> bool f(T (&a)[2], T (&b)[2]) { return a != b; }"),
        ];

        for (name, fn_src) in qualifying {
            let v = oper_verdicts_in(header, fn_src);
            assert!(!v.is_empty(), "{name}: expected at least one operator expression");
            for &(k, ok) in &v {
                assert!(ok, "{name} ({k:?}): MUST qualify as non_overloadable");
            }
        }

        let non_qualifying = [
            (
                "n_var_template_bool",
                "template <class T> int f(T) requires (flag<T> && flag<T>) { return 0; }",
            ),
            ("n_dep_t", "template <class T> auto f(T a, T b) { return a + b; }"),
            ("n_dep_ref", "template <class T> auto f(T& a, T& b) { return a + b; }"),
            (
                "n_dep_typename",
                "template <class T> auto f(typename T::type a, typename T::type b) { return a + b; }",
            ),
            (
                "n_dep_alias",
                "template <class T> auto f(T x) { using A = T; A a = x; A b = x; return a + b; }",
            ),
            (
                "n_decltype_expr",
                "template <class T> auto f(T t) { decltype(t) a = t; decltype(t) b = t; return a + b; }",
            ),
            ("n_abbrev_auto", "auto f(auto a, auto b) { return a + b; }"),
            ("n_enum_unscoped", "template <class T> auto f(T, E e) { return e + 1; }"),
            ("n_enum_scoped", "template <class T> auto f(T, SE a, SE b) { return a == b; }"),
            // SF2 (q2_enum.cpp, kills X1 and X2): typedef / decltype / auto of enum
            // MUST NOT qualify as non_overloadable (`[over.match.oper]/1`).
            (
                "n_typedef_enum",
                "using EE = E; template <class T> auto f(T* p, EE e) { return p + e; }",
            ),
            (
                "n_decltype_enum",
                "template <class T> auto f(T* p) { decltype(E0) e = E0; return p + e; }",
            ),
            (
                "n_decltype_scoped_enum",
                "template <class T> auto f(T) { decltype(SE::A) a = SE::A; decltype(SE::A) b = SE::A; return a == b; }",
            ),
            // Instantiation-dependent (non-type-dependent) `decltype` of an enum:
            // canonical form is `DependentDecltype`, so `desugar_top` does NOT
            // unwrap it and execution directly hits the `TypeView::Decltype` arm
            // (`non_overloadable_type`, killing mutant X2!).
            (
                "n_decltype_inst_dep_enum",
                "template <class T> auto f(T* p) { decltype(sizeof(T) ? E0 : E0) e = E0; return p + e; }",
            ),
            (
                "n_decltype_inst_dep_scoped_enum",
                "template <class T> auto f(T) { decltype(sizeof(T) ? SE::A : SE::A) a = SE::A; decltype(sizeof(T) ? SE::A : SE::A) b = SE::A; return a == b; }",
            ),
            ("n_auto_enum", "template <class T> auto f(T* p) { auto e = E0; return p + e; }"),
            ("n_ptr_then_dep", "template <class T> auto f(T* p, T b) { return p + b; }"),
            ("n_ptr_then_class", "template <class T> auto f(T* p, Box b) { return p + b; }"),
            ("n_int_then_enum", "template <class T> auto f(T, int x, E e) { return x + e; }"),
            ("n_ptr_assign_dep", "template <class T> auto f(T* p, T b) { p += b; return p; }"),
            (
                "n_fold_dep_init",
                "template <class Init, class... Ts> auto f(Init init, Ts... xs) { return (init + ... + (sizeof(xs) > 0)); }",
            ),
            (
                "n_fold_ptr_then_dep_init",
                "template <class Init, class... Ts> auto f(Init init, Ts... xs) { return ((sizeof(xs) > 0) + ... + init); }",
            ),
        ];

        for (name, fn_src) in non_qualifying {
            let v = oper_verdicts_in(header, fn_src);
            assert!(!v.is_empty(), "{name}: expected at least one operator expression");
            if name.starts_with("n_fold_") {
                let fold_v: Vec<_> =
                    v.iter().copied().filter(|&(k, _)| k == ExprKind::CXXFoldExpr).collect();
                assert!(!fold_v.is_empty(), "{name}: expected CXXFoldExpr");
                for (k, ok) in fold_v {
                    assert!(!ok, "{name} ({k:?}): MUST NOT qualify as non_overloadable");
                }
            } else {
                for &(k, ok) in &v {
                    assert!(!ok, "{name} ({k:?}): MUST NOT qualify as non_overloadable");
                }
            }
        }
    }

    /// Kills §6.2 mutation: "the entry's-set check dropped".
    /// Verifies `join_set_entries` rejects a candidate whose `walk_decls` set
    /// differs from Kiln's `found_at_definition` set.
    #[test]
    fn join_set_entries_rejects_mismatched_found_set() {
        let src = r"
            void f(int);
            void other(int);
            template <class T> void pat(T x) { f(x); }
        ";
        let files = [("main.cpp", src)];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let ast = p.ast;
            let expr = (1..=ast.exprs.len())
                .filter_map(|i| slip_kiln::kiln::ast::ExprId::try_new(i as u32))
                .find(|&e| ast.exprs.get(e).kind() == ExprKind::UnresolvedLookupExpr)
                .expect("UnresolvedLookupExpr");
            let other_decl = ast
                .decls
                .ids()
                .find(|&d| {
                    ast.decls
                        .get(d)
                        .name()
                        .as_ident()
                        .is_some_and(|s| ast.symbols().as_str(s) == "other")
                })
                .expect("other");
            let f_decl = ast
                .decls
                .ids()
                .find(|&d| {
                    ast.decls
                        .get(d)
                        .name()
                        .as_ident()
                        .is_some_and(|s| ast.symbols().as_str(s) == "f")
                })
                .expect("f");
            // Matching set joins as `Pattern`.
            assert!(matches!(
                super::join_set_entries(
                    ast,
                    crate::relax::CandidateKind::UnresolvedLookup,
                    expr,
                    &[f_decl],
                    None,
                    false,
                ),
                super::SetJoin::Pattern { .. }
            ));
            // Mismatched set MUST fail closed as `NotAdmitted`.
            assert_eq!(
                super::join_set_entries(
                    ast,
                    crate::relax::CandidateKind::UnresolvedLookup,
                    expr,
                    &[other_decl],
                    None,
                    false,
                ),
                super::SetJoin::NotAdmitted
            );
        })
        .expect("snippet parses");
    }

    /// Kills §6.2 mutations: "`sel` without `kind`" (kind 2 `SPEC_BUILTIN` vs
    /// kind 3 `UNRESOLVED`/none both have no entity) and "`sel` without `flags`"
    /// (`REF_REWRITTEN` / `REF_REVERSED` on the exact same entity).
    #[test]
    fn encode_sel_row_distinguishes_kind_and_flags() {
        use slip_kiln::kiln::ast::written_refs::{
            REF_REVERSED, REF_REWRITTEN, SPEC_BUILTIN, SpecRef,
        };
        use slip_model::keys::RuleTable;

        let src =
            "void f(int) {}\ntemplate <class T> void pat(T x) { f(x); }\nvoid u() { pat(1); }\n";
        let files = [("main.cpp", src)];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = crate::Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let rules = RuleTable::empty();
            let mut w = crate::walk::Walk::new(&input, &rules);
            let f_decl = p
                .ast
                .decls
                .ids()
                .find(|&d| {
                    p.ast
                        .decls
                        .get(d)
                        .name()
                        .as_ident()
                        .is_some_and(|s| p.ast.symbols().as_str(s) == "f")
                })
                .expect("f");
            let base = *p
                .ast
                .written_refs
                .iter()
                .find_map(|(id, _)| p.ast.written_refs.specs_of(id).next().map(|(_, r)| r))
                .expect("at least one spec row from pat(1)");

            // Kind 2 (SPEC_BUILTIN) vs Kind 3 (no entity, no SPEC_BUILTIN):
            // both have `entity: None`, so ONLY `kind` distinguishes them!
            let r_builtin = SpecRef { spec: f_decl, entity: None, flags: SPEC_BUILTIN, ..base };
            let r_none = SpecRef { spec: f_decl, entity: None, flags: 0, ..base };
            let (b_builtin, k_builtin) = super::encode_one_sel_row(&mut w, 0, r_builtin).unwrap();
            let (b_none, k_none) = super::encode_one_sel_row(&mut w, 0, r_none).unwrap();
            assert_eq!(k_builtin, 2);
            assert_eq!(k_none, 3);
            assert_ne!(b_builtin, b_none, "kind 2 and kind 3 MUST produce distinct sel bytes");

            // Same `(spec, entity)`, differing only in `REF_REWRITTEN` / `REF_REVERSED` / `slot`:
            let r_plain = SpecRef { spec: f_decl, entity: Some(f_decl), flags: 0, ..base };
            let r_rewritten =
                SpecRef { spec: f_decl, entity: Some(f_decl), flags: REF_REWRITTEN, ..base };
            let r_reversed =
                SpecRef { spec: f_decl, entity: Some(f_decl), flags: REF_REVERSED, ..base };
            let (b_plain, _) = super::encode_one_sel_row(&mut w, 0, r_plain).unwrap();
            let (b_slot1, _) = super::encode_one_sel_row(&mut w, 1, r_plain).unwrap();
            let (b_rewritten, _) = super::encode_one_sel_row(&mut w, 0, r_rewritten).unwrap();
            let (b_reversed, _) = super::encode_one_sel_row(&mut w, 0, r_reversed).unwrap();
            assert_ne!(b_plain, b_slot1, "slot 0 vs slot 1 MUST produce distinct sel bytes");
            assert_ne!(b_plain, b_rewritten, "REF_REWRITTEN MUST change sel bytes");
            assert_ne!(b_plain, b_reversed, "REF_REVERSED MUST change sel bytes");
            assert_ne!(b_rewritten, b_reversed, "REWRITTEN vs REVERSED MUST differ");
        })
        .expect("snippet parses");
    }

    /// SF3 (kills mutant X7 and slot-omission): verifies `encode_sel_rows` reads
    /// BOTH entries of a binary fold (`slot 0` and `slot 1`) and distinguishes a
    /// difference in slot 1's rows as well as a swap of rows across slots.
    #[test]
    fn encode_sel_rows_encodes_slot_and_second_entry() {
        use std::collections::HashMap;

        use slip_kiln::kiln::ast::written_refs::{PatternNode, SpecRefId, WrittenRefId};
        use slip_model::keys::RuleTable;

        // Binary fold `(init + ... + xs)` produces two `PatternNode::Oper` entries
        // (slot 0 and slot 1). We also instantiate two distinct `operator+` overloads
        // via two calls so we have two distinct `SpecRefId` rows in `written_refs`.
        let src = r"
            struct A {};
            struct B {};
            A operator+(A, A) { return A{}; }
            B operator+(B, B) { return B{}; }
            template <class Init, class... Ts>
            auto fold_bin(Init init, Ts... xs) { return (init + ... + xs); }
            auto u1() { return fold_bin(A{}, A{}); }
            auto u2() { return fold_bin(B{}, B{}); }
        ";
        let files = [("main.cpp", src)];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let ast = p.ast;
            let fold_expr = (1..=ast.exprs.len())
                .filter_map(|i| slip_kiln::kiln::ast::ExprId::try_new(i as u32))
                .find(|&e| ast.exprs.get(e).kind() == ExprKind::CXXFoldExpr)
                .expect("CXXFoldExpr");
            let e0 = ast
                .written_refs
                .pattern_entry(PatternNode::Oper(fold_expr, 0))
                .expect("slot 0 entry");
            let e1 = ast
                .written_refs
                .pattern_entry(PatternNode::Oper(fold_expr, 1))
                .expect("slot 1 entry");
            assert_ne!(e0, e1, "binary fold must have two distinct pattern entries");

            let by_entry = ast.written_refs.specs_by_entry();
            let s0_all = by_entry.get(&e0).expect("slot 0 spec rows");
            let s1_all = by_entry.get(&e1).expect("slot 1 spec rows");
            assert!(s0_all.len() >= 2, "expected >=2 spec rows on slot 0: {s0_all:?}");
            assert!(s1_all.len() >= 2, "expected >=2 spec rows on slot 1: {s1_all:?}");

            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = crate::Input {
                ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let rules = RuleTable::empty();
            let mut w = crate::walk::Walk::new(&input, &rules);

            let entries: [(u8, WrittenRefId); 2] = [(0, e0), (1, e1)];

            // Case 1: slot 0 has the same row [first_row], slot 1 differs ([first_row] vs [second_row]).
            // Mutant X7 (`entries.iter().take(1)`) ignores slot 1 and makes these equal!
            let first_row: SpecRefId = s0_all[0];
            let second_row: SpecRefId = s0_all[1];
            let same_both: HashMap<WrittenRefId, Vec<SpecRefId>> =
                HashMap::from([(e0, vec![first_row]), (e1, vec![first_row])]);
            let diff_slot1: HashMap<WrittenRefId, Vec<SpecRefId>> =
                HashMap::from([(e0, vec![first_row]), (e1, vec![second_row])]);
            let (sel_same, count_same) =
                super::encode_sel_rows(&mut w, &entries, &same_both).unwrap();
            let (sel_diff, count_diff) =
                super::encode_sel_rows(&mut w, &entries, &diff_slot1).unwrap();
            assert_eq!(count_same, 2, "both slot 0 and slot 1 rows must be counted");
            assert_eq!(count_diff, 2, "both slot 0 and slot 1 rows must be counted");
            assert_ne!(sel_same, sel_diff, "differing rows in binary-fold slot 1 MUST change sel");

            // Case 2: swap across slots: (slot 0 -> first_row, slot 1 -> second_row) vs
            // (slot 0 -> second_row, slot 1 -> first_row).
            // Omitting `slot` from `encode_one_sel_row` makes these identical after sorting!
            let swapped_slots: HashMap<WrittenRefId, Vec<SpecRefId>> =
                HashMap::from([(e0, vec![second_row]), (e1, vec![first_row])]);
            let (sel_swapped, _) =
                super::encode_sel_rows(&mut w, &entries, &swapped_slots).unwrap();
            assert_ne!(
                sel_diff, sel_swapped,
                "swapping selections across binary-fold slots 0 and 1 MUST change sel"
            );
        })
        .expect("snippet parses");
    }
}
