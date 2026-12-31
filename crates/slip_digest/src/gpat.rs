//! G-pat: definition-context found sets, the operator join, `scoped`, `hider`,
//! and per-specialisation selection encoding `sel` (`spec/digest.md` §8.1;
//! `docs/design/notes/m4-trusted-base-gaps.md` §3; work package WP-189).
//!
//! All AST/table checks in [`join_set_entries`] are strictly read-only so the
//! strict walk's digests, keys, memos, counters, `rule_use`, and causes are
//! invariant. `sel`, `scoped`, and `hider` are finalized after the strict walk
//! has completed and frozen its `Output` fields.

use std::collections::{BTreeSet, HashMap, HashSet};

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, FriendKind, TemplLinkKind};
use slip_kiln::kiln::ast::expr::{BinaryOp, ExprDeps, ExprKind, UnaryOp};
use slip_kiln::kiln::ast::ids::{DeclId, ExprId, NnsId, StmtId};
use slip_kiln::kiln::ast::names::{DeclName, OverloadedOperator};
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::types::NnsKind;
use slip_kiln::kiln::ast::written_refs::{
    PatternNode, REF_DEPENDENT, REF_REVERSED, REF_REWRITTEN, RefLookup, SPEC_BUILTIN, SpecRef,
    SpecRefId, TokenLessCause, TokenLessRole, TokenLessSelection, WrittenRefId,
};
use slip_kiln::kiln::source::{Loc, SourceManager};
use slip_kiln::whole_sets::WholeSets as _;
use slip_model::Digest;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};

use crate::keys::{KeyRes, Role, info};
use crate::ns_refs::enclosing_namespace;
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

/// Result of joining a set candidate against Kiln's written-reference table.
///
/// WP-189's interim classes `non_overloadable` (Option 2) and
/// `constraint_spine` (Option A) were retired at Kiln pin `fba458ceb`: Kiln
/// records no operator lookup where no user-defined operator can be selected
/// (`spec/ast.md` §8.5: no operand can instantiate to a class or enumeration
/// type, or `&&`/`||` on a constraint's normalization spine; WP-3717,
/// WP-3775), so those operators are no set sites at all. An `oper_lookups`
/// expression without its `PatternNode::Oper` is `NotAdmitted` (fail closed).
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
}

impl SetJoin {
    pub(crate) const fn is_admitted(&self) -> bool {
        matches!(self, SetJoin::Pattern { .. })
    }
}

/// How the callee of a dependent call is written, where the call takes its
/// function from a set of declarations found at the definition (WP-973).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CalleeForm {
    /// Without a qualifier: argument-dependent lookup adds to the set.
    Bare,
    /// With a qualifier that names a namespace: nothing does.
    Path,
}

/// The form of the callee `e`; `None` for an expression that is no such callee,
/// and for a form that is neither: a name in parentheses, a member of a class.
pub(crate) fn callee_form(ast: &Ast, e: ExprId) -> Option<CalleeForm> {
    let n = ast.exprs.get(e);
    if n.kind() != ExprKind::UnresolvedLookupExpr {
        return None;
    }
    match (n.aux() & 1 != 0, ast.templates.expr_nns.get(e).copied()) {
        (true, None) => Some(CalleeForm::Bare),
        (false, Some(q)) if names_a_namespace(ast, q) => Some(CalleeForm::Path),
        _ => None,
    }
}

/// The callee of the dependent call `call` with its function, where it is written
/// with a path to a namespace and the front end has taken the one function that is
/// there at the definition (WP-1038). The bare name keeps its set until an
/// instantiation.
pub(crate) fn resolved_callee(ast: &Ast, call: ExprId) -> Option<(ExprId, DeclId)> {
    let n = ast.exprs.get(call);
    if n.kind() != ExprKind::CallExpr || !n.deps().contains(ExprDeps::INSTANTIATION) {
        return None;
    }
    let callee = ExprId::try_new(n.a())?;
    let c = ast.exprs.get(callee);
    if c.kind() != ExprKind::DeclRefExpr {
        return None;
    }
    let qualifier = ast.exprs.decl_ref_extra(callee)?.qualifier?;
    let function = ast.strip_shadow(DeclId::try_new(c.a())?);
    (names_a_namespace(ast, qualifier) && is_plain_function(ast, function))
        .then_some((callee, function))
}

/// Whether `d` is a function that is no template, no member and no specialization.
fn is_plain_function(ast: &Ast, d: DeclId) -> bool {
    ast.decls.get(d).kind() == DeclKind::Function && ast.spec_info(d).is_none()
}

/// Whether the set `decls` is one plain function, and each of `rows` selects it.
pub(crate) fn selects_the_only_function(
    ast: &Ast,
    decls: &[DeclId],
    entries: &[(u8, WrittenRefId)],
    specs_by_entry: &HashMap<WrittenRefId, Vec<SpecRefId>>,
) -> bool {
    let entity = |d: DeclId| ast.entity_key(ast.strip_shadow(d));
    let [only] = decls else { return false };
    let only = entity(*only);
    is_plain_function(ast, only)
        && entries
            .iter()
            .filter_map(|(_, entry)| specs_by_entry.get(entry))
            .flatten()
            .all(|&row| ast.written_refs.spec(row).entity.is_some_and(|d| entity(d) == only))
}

/// Whether the qualifier `q` names a namespace; every prefix of it does then.
fn names_a_namespace(ast: &Ast, q: NnsId) -> bool {
    let kind = ast.types.nns_kind(ast.types.canonical_nns(q));
    matches!(kind, NnsKind::Global | NnsKind::Namespace)
}

/// Stage 1: joins a set candidate (`UnresolvedLookup`, `OperLookup`,
/// `FactFound`, `FactOper`) against Kiln's `PatternNode::Expr` /
/// `PatternNode::Oper` table (`m4-trusted-base-gaps.md` §3.1; Kiln §18.12,
/// §18.13.7; WP-189).
///
/// `callee`: `expr` is the callee of a call in the unit's own stream. Strictly
/// read-only on `ast`.
pub(crate) fn join_set_entries(
    ast: &Ast,
    kind: CandidateKind,
    expr: ExprId,
    walk_decls: &[DeclId],
    callee: bool,
) -> SetJoin {
    let n = ast.exprs.get(expr);
    let wr = &ast.written_refs;
    let (entries, site_name) = match kind {
        CandidateKind::UnresolvedLookup | CandidateKind::FactFound => {
            if n.kind() != ExprKind::UnresolvedLookupExpr {
                return SetJoin::NotSite;
            }
            // §3.1 (a): ADL bit set, no qualifier, not the template template
            // parameter form. A closed set is a candidate only as the callee of
            // a call, for the pair with a bare one (WP-973).
            let closed = callee && callee_form(ast, expr) == Some(CalleeForm::Path);
            if !closed && (n.aux() & 1 == 0 || ast.templates.expr_nns.get(expr).is_some()) {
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
            let is_binary_fold = n.kind() == ExprKind::CXXFoldExpr
                && ExprId::try_new(n.a()).is_some()
                && ExprId::try_new(n.b()).is_some();
            let slot0 = wr.pattern_entry(PatternNode::Oper(expr, 0));
            let slot1 = wr.pattern_entry(PatternNode::Oper(expr, 1));
            let entries = if is_binary_fold {
                match (slot0, slot1) {
                    (Some(a), Some(b)) => vec![(0u8, a), (1u8, b)],
                    _ => return SetJoin::NotAdmitted,
                }
            } else {
                match (slot0, slot1) {
                    (Some(a), Some(b)) => vec![(0u8, a), (1u8, b)],
                    (Some(a), None) => vec![(0u8, a)],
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
        walk_decls.iter().map(|&d| ast.entity_key(ast.strip_shadow(d))).collect();
    for &(_, id) in &entries {
        let entry = wr.get(id);
        if entry.flags & REF_DEPENDENT == 0 || entry.entity.is_some() {
            return SetJoin::NotAdmitted;
        }
        // A set Kiln marks as not whole is not compared: a candidate of the
        // same name can be missing from it.
        let Some(Ok(fs)) = wr.whole_definition_set(id) else {
            return SetJoin::NotAdmitted;
        };
        // Closed if and only if the callee is written with a path.
        let open = callee_form(ast, expr) != Some(CalleeForm::Path);
        if fs.adl() != open {
            return SetJoin::NotAdmitted;
        }
        let entry_set: BTreeSet<DeclId> =
            fs.decls.iter().map(|fd| ast.entity_key(ast.strip_shadow(fd.decl))).collect();
        if entry_set != walk_set {
            return SetJoin::NotAdmitted;
        }
    }
    SetJoin::Pattern { entries, site_name }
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
#[derive(Default)]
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

    /// Same namespace identities as the judge, without building a second
    /// lexical using-directive index for a census of written declarations.
    pub(crate) fn namespaces(used_ns_rules: &[Rule]) -> Self {
        let mut scope = Self::default();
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
            scope.dest_keys.insert(matched);
            scope.source_keys.insert(produced);
        }
        scope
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
        let Self { dest_keys, source_keys, .. } = Self::namespaces(used_ns_rules);
        let target_keys: HashSet<_> = dest_keys.union(&source_keys).copied().collect();
        let mut enclosing_keys: HashSet<Digest> = extra_enclosing.iter().copied().collect();
        let moved_keys: HashSet<Digest> = carried_moved.iter().copied().collect();
        for r in used_ns_rules {
            if r.kind != KeyKind::Namespace {
                continue;
            }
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
    pub(crate) fn ns_dest_source(
        &self,
        ast: &Ast,
        rules: &RuleTable,
        innermost_ns: DeclId,
    ) -> (bool, bool) {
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
        let head = ast.first(ast.strip_shadow(decl));
        let e = ast.pattern_friend_declared(head).unwrap_or(head);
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
        if !w.keyed_c_linkage(e) {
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
            let Some(raw) = cur else {
                return Chain::Closed;
            };
            // Transparent lexical wrappers (`LinkageSpec`, `Export`) are stepped
            // through via Kiln's `Ast::redecl_context`; their using declarations
            // are indexed onto their enclosing context.
            let scope = ast.redecl_context(raw);
            let kind = ast.decls.get(scope).kind();
            if kind == DeclKind::TranslationUnit {
                // Global namespace is never a rule's matched/produced namespace:
                // ordinary lookup from the site reached it unhindered.
                return Chain::Clear;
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
    let mut rows_with_kind = Vec::new();
    for &(slot, entry) in entries {
        let Some(spec_ids) = specs_by_entry.get(&entry) else { continue };
        for &sid in spec_ids {
            let row = *w.ast.written_refs.spec(sid);
            rows_with_kind.push(encode_one_sel_row(w, slot, row)?);
        }
    }
    Some(distinct_rows(rows_with_kind))
}

/// Sorts and deduplicates, so that the count of rows of kind 1 or 2 is the one
/// of the rows in `sel` and does not depend on the order of recording.
fn distinct_rows(mut rows_with_kind: Vec<(Vec<u8>, u64)>) -> (Vec<Vec<u8>>, u64) {
    rows_with_kind.sort_unstable();
    rows_with_kind.dedup();
    let count_1_2 = rows_with_kind.iter().filter(|&&(_, k)| k == 1 || k == 2).count() as u64;
    (rows_with_kind.into_iter().map(|(b, _)| b).collect(), count_1_2)
}

/// Why the operator list of a dependent range-for is no site (WP-876).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StmtRefusal {
    /// S6, as for the operator expressions.
    Excluded,
    /// The front end does not lead from the statement to its root pattern.
    Origin,
    /// The list written is not the one the front end has for the statement.
    List,
    /// The front end's selection rows for the statement are not all there.
    Rows,
    /// A declaration of the list or of a row has no reference that is the same
    /// in both images.
    Reference,
}

impl StmtRefusal {
    pub(crate) const COUNT: usize = 5;

    /// Each with the counter of the lists it kept strict, in declaration order.
    pub(crate) const COUNTERS: [&str; Self::COUNT] = [
        "digest.relax.sites.stmt_not_admitted.excluded",
        "digest.relax.sites.stmt_not_admitted.origin",
        "digest.relax.sites.stmt_not_admitted.list",
        "digest.relax.sites.stmt_not_admitted.rows",
        "digest.relax.sites.stmt_not_admitted.reference",
    ];
}

/// The slot of a role of a range-for in its selection rows; `None` for a role of
/// another construct.
pub(crate) const fn range_for_slot(role: TokenLessRole) -> Option<u8> {
    match role {
        TokenLessRole::RangeBegin => Some(0),
        TokenLessRole::RangeEnd => Some(1),
        TokenLessRole::RangeNe => Some(2),
        TokenLessRole::RangeInc => Some(3),
        TokenLessRole::RangeDeref => Some(4),
        _ => None,
    }
}

/// The slot, the specialization and the row of each selection that an
/// instantiation of the range-for `st` made, whose operator list the walk wrote
/// as `walk_decls`. A pattern's own rows are of no instantiation and are left
/// out. Only complete records are given (`stmt_oper_routes_complete`).
pub(crate) fn stmt_selections<'a>(
    ast: &'a Ast,
    st: StmtId,
    walk_decls: &[DeclId],
) -> Result<Vec<(u8, DeclId, &'a TokenLessSelection)>, StmtRefusal> {
    let refs = &ast.written_refs;
    let root = refs.stmt_pattern_origin(st).unwrap_or(st);
    if refs.stmt_pattern_origin(root).is_some()
        || ast.stmts.get(root).kind() != StmtKind::CXXForRangeStmt
    {
        return Err(StmtRefusal::Origin);
    }
    let same = |st| {
        ast.dependent_stmt_oper_candidates(st)
            .is_some_and(|of| of.iter().map(|c| c.decl).eq(walk_decls.iter().copied()))
    };
    if !same(st) || !same(root) {
        return Err(StmtRefusal::List);
    }
    if !ast.stmt_oper_routes_complete(root) {
        return Err(StmtRefusal::Rows);
    }
    refs.token_less_ids_for_cause(TokenLessCause::Stmt(root))
        .filter(|(_, row)| !row.is_dependent())
        .map(|(_, row)| {
            range_for_slot(row.role).zip(row.spec).map(|(slot, spec)| (slot, spec, row))
        })
        .collect::<Option<_>>()
        .ok_or(StmtRefusal::Rows)
}

/// The `sel` rows of a range-for's operator list, as [`encode_sel_rows`] gives
/// those of an expression, each with how the lookup found what it selected.
pub(crate) fn encode_stmt_rows(
    w: &mut Walk<'_>,
    selections: &[(u8, DeclId, &TokenLessSelection)],
) -> Option<(Vec<Vec<u8>>, u64)> {
    let mut rows = Vec::with_capacity(selections.len());
    for &(slot, spec, row) in selections {
        let what = (row.entity, row.how == RefLookup::Builtin);
        rows.push(encode_selection(w, (spec, slot), what, Some(row.how), row.flags)?);
    }
    Some(distinct_rows(rows))
}

fn encode_one_sel_row(w: &mut Walk<'_>, slot: u8, row: SpecRef) -> Option<(Vec<u8>, u64)> {
    let builtin = row.flags & SPEC_BUILTIN != 0;
    encode_selection(w, (row.spec, slot), (row.entity, builtin), None, row.flags)
}

/// One selection row: what `spec` selected at `slot`, a declaration or a
/// built-in operator, with `how` where the row has it.
fn encode_selection(
    w: &mut Walk<'_>,
    (spec, slot): (DeclId, u8),
    (entity, builtin): (Option<DeclId>, bool),
    how: Option<RefLookup>,
    flags: u8,
) -> Option<(Vec<u8>, u64)> {
    let mut s = Stream::new();
    let before_locals = w.unit.local_uses;
    w.write_ref(&mut s, spec);
    s.uv(u64::from(slot));
    let kind: u64 = if let Some(ent) = entity {
        let target = w.entity(w.ast.strip_shadow(ent));
        s.uv(1);
        w.write_ref(&mut s, target);
        1
    } else if builtin {
        s.uv(2);
        2
    } else {
        s.uv(3);
        3
    };
    if let Some(how) = how {
        s.uv(u64::from(how as u8));
    }
    let flags: u64 =
        u64::from(flags & REF_REWRITTEN != 0) | (u64::from(flags & REF_REVERSED != 0) << 1);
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
    let Some(raw) = ast.decls.lexical_ctx(d) else { return };
    let c = ast.redecl_context(raw);
    if ast.decls.get(c).kind() == DeclKind::TranslationUnit {
        return;
    }
    let mut ctx = ast.first(c);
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
/// enums, functions, and transparent contexts via Kiln's `Ast::redecl_context`
/// and `Ast::primary_context`), or `None` for the global namespace.
fn semantic_enclosing_namespace(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let mut cur = ast.decls.get(d).ctx();
    for _ in 0..CHAIN_LIMIT {
        let c = ast.redecl_context(cur?);
        let n = ast.decls.get(c);
        match n.kind() {
            DeclKind::Namespace => return Some(ast.primary_context(c)),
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
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::ast::expr::ExprKind;
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

    use slip_kiln::kiln::ast::written_refs::PatternNode;
    use slip_model::Digest;
    use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};

    use super::{RelaxScope, RuleScope, SCOPED_NON_MOVING, SCOPED_RULE, SCOPED_UNRELATED};
    use crate::decl_func::tests::{named, with_walk};

    fn legacy_move_scope(ast: &slip_kiln::kiln::ast::Ast, moved: Digest) -> RuleScope {
        RuleScope::from_pre(
            ast,
            &RelaxScope {
                used_ns_rules: vec![Rule {
                    kind: KeyKind::Namespace,
                    parent: Parent::Root,
                    name: Name::Identifier(b"moved".to_vec()),
                    disc: None,
                    to_parent: Parent::Root,
                    to_name: Name::Identifier(b"legacy".to_vec()),
                }],
                moved_keys: vec![moved],
                ..RelaxScope::default()
            },
        )
    }

    #[test]
    fn wp434_pattern_friend_scope_uses_the_declared_linkage_chain() {
        let src = "namespace legacy {\n\
                   template<class T> struct A { friend void j(long); };\n\
                   extern \"C\" void j(long);\n\
                   }\n\
                   namespace other { extern \"C\" void j(long); }";
        with_walk(src, |w| {
            let ast = w.ast;
            let ds = named(w, "j", DeclKind::Function);
            let [pattern, declared, other] = ds[..] else { panic!("{ds:?}") };
            assert_eq!(ast.pattern_friend_declared(pattern), Some(declared));
            assert_eq!(ast.first(other), declared);
            assert!(!RuleScope::c_linkage_split(w, pattern));
            assert!(RuleScope::c_linkage_split(w, declared));

            let moved = Digest([1; 32]);
            let scope = legacy_move_scope(ast, moved);
            for d in [pattern, declared] {
                assert_eq!(scope.scoped_of_entity(w, d, Some(moved), true), SCOPED_UNRELATED);
            }
        });
    }

    #[test]
    fn wp434_pattern_friend_scope_uses_declared_chain_ownership() {
        use crate::walk::Walk;
        use crate::{Input, ReadOnly};

        let files = [
            (
                "main.cpp",
                "#include \"a.h\"\n#include \"c.h\"\n\
                          static_assert(sizeof(legacy::C<int>) > 0);",
            ),
            ("a.h", "namespace legacy { template<class T> struct A { friend void j(long); }; }"),
            ("c.h", "namespace legacy { template<class T> struct C { friend void j(long); }; }"),
        ];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let ast = p.ast;
            let path = |f| p.path(f).unwrap_or_default().as_bytes().to_vec();
            let input =
                Input { ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
            let rules = RuleTable::empty();
            let moved = Digest([1; 32]);
            let scope = legacy_move_scope(ast, moved);

            for (read_only, expected) in [("a.h", SCOPED_RULE), ("c.h", SCOPED_NON_MOVING)] {
                let file = p.sm.file_ids().find(|&f| p.path(f) == Some(read_only)).unwrap();
                let is_read_only = |f| f == file;
                let mut w = Walk::new(&input, &rules);
                w.read_only = ReadOnly::new(&is_read_only);
                let ds = named(&w, "j", DeclKind::Function);
                let [pattern, _, inst] = ds[..] else { panic!("{ds:?}") };
                assert_eq!(ast.pattern_friend_declared(pattern), Some(inst));
                assert_ne!(w.entity(pattern), w.entity(inst), "the chain is instantiation-only");
                w.owned_state.query = true;
                assert_eq!(w.owned(pattern), read_only != "a.h");
                assert_eq!(w.owned(inst), read_only != "c.h");
                w.owned_state.query = false;
                for d in [pattern, inst] {
                    assert_eq!(scope.scoped_of_entity(&mut w, d, Some(moved), true), expected);
                }
            }
        })
        .expect("snippet parses");
    }

    /// What Kiln records for an operator expression: its kind, whether it has
    /// an `oper_lookups` set, and whether it has its `PatternNode::Oper(_, 0)`.
    #[derive(Clone, Copy, Debug)]
    struct OperShape {
        kind: ExprKind,
        lookups: bool,
        pattern: bool,
    }

    /// Parses `header + "\n" + fn_src` and returns the [`OperShape`] of every
    /// binary / compound-assign / fold operator expression in `fn_src`.
    fn oper_shapes_in(header: &str, fn_src: &str) -> Vec<OperShape> {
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
                out.push(OperShape {
                    kind: n.kind(),
                    lookups: ast.templates.oper_lookups.of(e).is_some(),
                    pattern: ast.written_refs.pattern_entry(PatternNode::Oper(e, 0)).is_some(),
                });
            }
            out
        })
        .expect("snippet parses")
    }

    /// The Kiln shape WP-189's retired interims (`non_overloadable`,
    /// `constraint_spine`) relied on, pinned so that a Kiln change fails here
    /// loudly instead of silently (retired at Kiln pin `fba458ceb`,
    /// `docs/wp/WP-189.md` "Retired at pin fba458ceb"):
    /// - where no user-defined operator can be selected for any template
    ///   arguments (every operand a pointer, array, function, pointer to
    ///   member or non-enumeration scalar, `[over.match.oper]/1`; or `&&`/`||`
    ///   on a constraint's normalization spine, `[temp.constr.op]`), Kiln
    ///   records no `oper_lookups` set and no `PatternNode::Oper`: no set site;
    /// - where one can in a type-dependent expression (a dependent `T`, or a
    ///   class or enumeration operand beside a dependent one), Kiln records
    ///   both, and the site joins through `PatternNode::Oper`;
    /// - a non-dependent operator expression is bound at the definition: no
    ///   lookup set.
    ///
    /// Were Kiln to record a set again on the first list without its pattern
    /// node, `join_set_entries` keeps the site strict (`NotAdmitted`).
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "table-driven Kiln-shape cases of the retired WP-189 interims"
    )]
    fn kiln_records_no_operator_lookup_where_no_user_operator_can_be_selected() {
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
            // Constraint normalization spine (WP-3775): top-level,
            // parenthesized, trailing, concept definition, nested requirement.
            ("s_head", "template <class T> requires flag<T> && flag<T> int f(T) { return 0; }"),
            ("s_paren", "template <class T> int f(T) requires (flag<T> && flag<T>) { return 0; }"),
            (
                "s_nested_paren",
                "template <class T> requires ((flag<T> || flag<T>) && flag<T>) int f(T) { return 0; }",
            ),
            ("s_concept", "template <class T> concept C = flag<T> || flag<T>;"),
            (
                "s_nested_req",
                "template <class T> requires requires { requires flag<T> && flag<T>; } int f(T) { return 0; }",
            ),
        ];

        for (name, fn_src) in qualifying {
            let v = oper_shapes_in(header, fn_src);
            assert!(!v.is_empty(), "{name}: expected at least one operator expression");
            for o in &v {
                assert!(
                    !o.lookups && !o.pattern,
                    "{name} ({:?}): Kiln MUST record no operator lookup and no pattern node \
                     (a user-defined operator can never be selected): {o:?}",
                    o.kind
                );
            }
        }

        // Not type-dependent: overload resolution runs at the definition
        // ([temp.res]) and the selected operator is in the strict digest,
        // so Kiln records no dependent lookup set (WP-189's Option 2 predicate
        // refused these only because it never saw them as candidates).
        let non_dependent = [
            ("d_enum_unscoped", "template <class T> auto f(T, E e) { return e + 1; }"),
            ("d_enum_scoped", "template <class T> auto f(T, SE a, SE b) { return a == b; }"),
            (
                "d_decltype_scoped_enum",
                "template <class T> auto f(T) { decltype(SE::A) a = SE::A; decltype(SE::A) b = SE::A; return a == b; }",
            ),
            ("d_int_then_enum", "template <class T> auto f(T, int x, E e) { return x + e; }"),
        ];
        for (name, fn_src) in non_dependent {
            let v = oper_shapes_in(header, fn_src);
            assert!(!v.is_empty(), "{name}: expected at least one operator expression");
            for o in &v {
                assert!(
                    !o.lookups && !o.pattern,
                    "{name} ({:?}): a non-dependent operator is bound at the definition: {o:?}",
                    o.kind
                );
            }
        }

        let non_qualifying = [
            // `decltype(sizeof(T))` is `size_t` for every `T`, but its type is
            // `DependentDecltype` at the definition: Kiln records the lookup
            // (conservative), and the site joins through its pattern node.
            (
                "n_decltype_sizeof",
                "template <class T> auto f() { decltype(sizeof(T)) x = 1; decltype(sizeof(T)) y = 2; return x + y; }",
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
            // Typedef / decltype / auto of an enumeration (WP-189 SF2): an
            // enumeration operand can select a user-defined operator.
            (
                "n_typedef_enum",
                "using EE = E; template <class T> auto f(T* p, EE e) { return p + e; }",
            ),
            (
                "n_decltype_enum",
                "template <class T> auto f(T* p) { decltype(E0) e = E0; return p + e; }",
            ),
            // Instantiation-dependent (non-type-dependent) `decltype` of an
            // enumeration: canonical form `DependentDecltype`.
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

        let mut missing = Vec::new();
        for (name, fn_src) in non_qualifying {
            let v = oper_shapes_in(header, fn_src);
            assert!(!v.is_empty(), "{name}: expected at least one operator expression");
            let checked: Vec<OperShape> = if name.starts_with("n_fold_") {
                v.iter().copied().filter(|o| o.kind == ExprKind::CXXFoldExpr).collect()
            } else {
                v
            };
            assert!(!checked.is_empty(), "{name}: expected an operator expression to check");
            for o in &checked {
                if !(o.lookups && o.pattern) {
                    missing.push(format!("{name} ({:?}): {o:?}", o.kind));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "Kiln MUST record the operator lookup and its pattern node where a \
             user-defined operator can be selected: {missing:#?}"
        );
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
                    false,
                ),
                super::SetJoin::NotAdmitted
            );
        })
        .expect("snippet parses");
    }

    /// WP-802: a set that Kiln marks as not whole is not joined, though its elements are
    /// the walk's. The mark is made by hand: no program is known whose definition-time set
    /// has one, and no file without modules gives this cause.
    #[test]
    fn join_set_entries_rejects_a_set_that_is_not_whole() {
        use slip_kiln::kiln::ast::written_refs::FOUND_INCOMPLETE_UNMAPPED;
        use slip_kiln::kiln::ast::{Ast, DeclId, ExprId};
        let src = "void f(int); template <class T> void pat(T x) { f(x); }";
        let files = [("main.cpp", src)];
        for std in ["c++17", "c++20", "c++23"] {
            for (mark, joined) in [(0, true), (FOUND_INCOMPLETE_UNMAPPED, false)] {
                let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std };
                let amend = |ast: &mut Ast| slip_kiln::snippet::mark_lookup_sets(ast, mark);
                slip_kiln::snippet::parse_amended(&snippet, &Extra::default(), amend, |p| {
                    let ast = p.ast;
                    let expr = (1..=ast.exprs.len())
                        .filter_map(|i| ExprId::try_new(i as u32))
                        .find(|&e| ast.exprs.get(e).kind() == ExprKind::UnresolvedLookupExpr)
                        .expect("the call in `pat`");
                    let kind = crate::relax::CandidateKind::UnresolvedLookup;
                    let walk: Vec<DeclId> = ast.unresolved_decls(expr).into_iter().collect();
                    let got = super::join_set_entries(ast, kind, expr, &walk, false);
                    assert_eq!(
                        matches!(got, super::SetJoin::Pattern { .. }),
                        joined,
                        "mark {mark}, {std}: {got:?}"
                    );
                })
                .expect("snippet parses");
            }
        }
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
