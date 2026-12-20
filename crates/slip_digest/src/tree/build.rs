//! AST-to-[`EntityTree`] bottom-up builder (`spec/digest.md`, `08` §9.2, WP-185).
//!
//! Computes `t(n)` and `a(n)` on demand for requested entities only:
//! - Every field of the existing entity digest is attributed to its exact owning
//!   AST node (`Decl`, `Stmt`, or `Expr`); `own_spelling` facts produced by a
//!   node's types or qualifiers are drained onto that node's own shallow stream.
//! - Local objects (parameters, local variables, bindings, labels) are
//!   identified by the place of their declaring name (`LocalPlace`, mapped
//!   through an optional caller offset map), never by walk-order ordinals.
//! - Every AST node is hashed strictly by its position (path from the entity's
//!   root): no back-references, so a shared DAG node in an instantiated body is
//!   hashed freshly at every position it occupies.
//! - Statement and expression traversal is iterative (explicit heap stack) so
//!   deep chains (5,000 `+` operators) and wide blocks (10,000 statements) run
//!   in O(1) Rust call stack frames.

use std::collections::{HashMap, HashSet};

use slip_kiln::Tokens;
use slip_kiln::kiln::ast::decl::{
    Access, BaseSpec, ConstexprKind, CtorInit, CtorInitKind, DeclFlags, DeclKind, DefinitionBits,
    EnumData, EnumeratorData, FieldData, FnSpec, FnStorage, FriendKind, FriendTarget, FunctionData,
    InitStyle, LetData, NamespaceData, ParamData, RecordData, ScopeData, StaticAssertData, TagKind,
    TypedefData, VarData, VarEvalState, VarSpec, VarStorage,
};
use slip_kiln::kiln::ast::expr::{
    ArrayTraitExtra, BinaryOp, CastKind, CharKind, CompoundAssignExtra, ConstructInfo,
    ConstructionKind, DeclRefExtra, Designator, ExprDeps, ExprFlags, ExprKind, GenericControl,
    InitListExtra, NewExtra, NewInitStyle, NonOdrUse, OffsetofComponent, OffsetofNode,
    OffsetofStep, OverloadedMember, PredefinedKind, Radix, SourceLocKind, StorageDuration,
    StringKind, SuspendKind, TraitKind, TypeTrait, TypeidOperand, UnaryOp,
};
use slip_kiln::kiln::ast::fp::FpOverride;
use slip_kiln::kiln::ast::ids::TypeId;
use slip_kiln::kiln::ast::lambda::{LambdaCapture, LambdaData, LambdaMangling};
use slip_kiln::kiln::ast::names::OverloadedOperator;
use slip_kiln::kiln::ast::stmt::{
    AsmData, AsmOperand, CaseData, ContractKind, CoroutineBodyData, ExpansionData, ExpansionForm,
    IfData, LoopData, RangeForData, StmtKind, SwitchData,
};
use slip_kiln::kiln::ast::templates::Requirement;
use slip_kiln::kiln::ast::types::{ExcSpec, TypeKind};
use slip_kiln::kiln::ast::{
    ArgListId, Ast, ConstValueId, DeclId, ExprId, HeapSize, LambdaId, ListId, NnsId, QualType,
    RawId, StmtId, StringLitId, TemplateParamListId,
};
use slip_kiln::kiln::parse::ExprExtents;
use slip_kiln::kiln::source::Loc;
use slip_kiln::kiln::source::symbol::Symbol;
use slip_model::Digest;
use slip_model::keys::RuleTable;

use super::extents::{
    DeclExtentSrc, ExtentCtx, GroupFirst, LocalPlace, is_expr_written, is_lvalue_to_rvalue_scalar,
    is_stmt_written, pattern_origin, value_category_tag,
};
use super::merkle::{
    EntityTree, ExprHoleInfo, NodeFlags, RelExtent, TAG_SHALLOW, TreeIdent, TreeKind, TreeNode,
    finalize_tree_node, union_bounds,
};
use crate::keys::{KeyRes, Role, info};
use crate::refs::{REF_NONE, REF_OUTER, REF_PARAM, REF_TEMPLATE_PARAM, REF_UNIT};
use crate::stream::{FlagWord, Stream};
use crate::tables::{
    Decision, Row, access, binary_op, capture_default, capture_kind, cast_kind, char_kind,
    constexpr_kind, construction_kind, contract_kind, ctor_init_kind, decl_kind, defaulted,
    designator, expansion_form, expr_kind, fn_storage, fp_round, friend_kind, friend_target,
    generic_control, if_kind, init_style, linkage_lang, new_init_style, non_odr_use, object_kind,
    offsetof_component, offsetof_node, offsetof_step, overloaded_operator, predefined_kind,
    requirement, source_loc_kind, stmt_kind, storage_duration, string_kind, suspend_kind, tag_kind,
    tls_kind, trait_kind, type_trait, typeid_operand, unary_op, value_category, var_storage,
};
use crate::units::UnitClass;
use crate::walk::Walk;
use crate::{Cause, Input};

/// Local-place reference tag (`Ref::local_place` in tree digests).
const REF_LOCAL_PLACE: u64 = 6;

/// Synthetic container node kind tags in shallow streams (distinct from
/// `DeclKind`/`StmtKind`/`ExprKind` because every shallow stream begins with a
/// 1-byte domain prefix).
const DOMAIN_DECL: u64 = 1;
const DOMAIN_STMT: u64 = 2;
const DOMAIN_EXPR: u64 = 3;
const DOMAIN_SYNTH_ARG_LIST: u64 = 4;
const DOMAIN_SYNTH_PARAM_LIST: u64 = 5;
const DOMAIN_SYNTH_CTOR_INIT: u64 = 6;
const DOMAIN_SYNTH_HANDLERS: u64 = 7;
const DOMAIN_SYNTH_DEF_ROOT: u64 = 8;
const DOMAIN_SYNTH_PLACEHOLDER: u64 = 9;
const DOMAIN_SYNTH_CTOR_INIT_LIST: u64 = 10;
const DOMAIN_SYNTH_INIT_RUN: u64 = 11;
/// A declarator group's `DeclStmt`: its own shallow digest folded with the
/// shallow digest of the declaration that carries the group's shared
/// specifiers (WP-185 fix round 5, WE-E1b).
const DOMAIN_DECL_GROUP: u64 = 12;

/// Hard bound on total tree nodes per entity to prevent exponential blowup on
/// pathological shared DAGs while accommodating huge functions/expressions.
const MAX_TREE_NODES: usize = 1_000_000;

/// Nesting bound of [`TreeBuilder::run_tasks`] (WP-185 FR2, MF3). The task
/// loop is iterative, but a few constructs build a sub-tree with a nested
/// loop (a `try`'s handlers, a condition variable's initialiser, an
/// initialiser list's filler, a block-scope function's parameters), so a
/// nesting of those takes one `run_tasks` frame each: about 22 KB in the
/// test profile (`try` nested 300 deep fits 8 MiB, 450 does not; 2,500 fits
/// `STACK_SIZE`, 3,500 does not). Past this bound the tree is indeterminate
/// (`tree/nesting-limit`); 512 frames take about 11 MB, under a quarter of
/// [`crate::STACK_SIZE`].
const MAX_TREE_NESTING: usize = 512;

/// On-demand context for computing [`EntityTree`]s in one parsed translation
/// unit. Nothing is computed for entities nobody asks about.
pub struct TreeContext<'a> {
    walk: Walk<'a>,
    tokens: Tokens<'a>,
    expr_extents: ExprExtents<'a>,
    locals_numbered: bool,
    /// The whole-TU cause every tree of this TU takes before its own
    /// ([`tu_cause`]), computed once.
    tu_cause: std::cell::OnceCell<Option<Cause>>,
    /// The image every tree of this TU is of ([`super::image_id`]).
    image: Digest,
}

impl std::fmt::Debug for TreeContext<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TreeContext").finish_non_exhaustive()
    }
}

impl<'a> TreeContext<'a> {
    /// Creates an on-demand context for `input`. Does not walk any entity.
    pub fn new(input: &Input<'a>, tokens: Tokens<'a>, rules: &'a RuleTable) -> TreeContext<'a> {
        let expr_extents =
            ExprExtents::new(input.ast, input.sm, tokens.interner(), tokens.lex_options());
        TreeContext {
            walk: Walk::new(input, rules),
            tokens,
            expr_extents,
            locals_numbered: false,
            tu_cause: std::cell::OnceCell::new(),
            image: super::image_id(input),
        }
    }

    /// [`tu_cause`] of this TU, once.
    fn tu_cause(&self) -> Option<Cause> {
        *self.tu_cause.get_or_init(|| tu_cause(&self.walk))
    }

    fn ensure_locals_numbered(&mut self) {
        if !self.locals_numbered {
            crate::local::number_all(&mut self.walk);
            self.locals_numbered = true;
        }
    }

    /// Lists every declared and derived entity in the translation unit (in
    /// arena order), without digesting any of them.
    pub fn entities(&mut self) -> Vec<DeclId> {
        let ast = self.walk.ast;
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for d in ast.decls.ids() {
            if crate::units::failed_substitution(ast, d) != crate::units::FailedSubst::No {
                continue;
            }
            if matches!(info(ast.decls.get(d).kind()).role, Role::Unsupported(_)) {
                continue;
            }
            let e = self.walk.entity(d);
            if !seen.insert(e) {
                continue;
            }
            if matches!(
                crate::units::unit_class(&self.walk, e),
                Some(UnitClass::Declared | UnitClass::Derived)
            ) {
                out.push(e);
            }
        }
        out
    }

    /// Computes the entity's canonical key (if it has one).
    pub fn entity_key(&mut self, entity: DeclId) -> Option<Digest> {
        self.ensure_locals_numbered();
        let e = self.walk.entity(entity);
        match self.walk.key(e) {
            KeyRes::Key { id, .. } => Some(id),
            KeyRes::None(_) => None,
        }
    }

    /// Computes the authenticated [`EntityTree`] for `entity` on demand.
    pub fn entity_tree(&mut self, entity: DeclId) -> EntityTree {
        self.build_entity_tree(entity, None)
    }

    /// Computes the authenticated [`EntityTree`] for `entity` with written
    /// local-declaration offsets mapped through `place_map` (used on the
    /// post-image to map local places back to pre-image coordinates, `08` §9.2
    /// rule 4).
    pub fn entity_tree_mapped(
        &mut self,
        entity: DeclId,
        place_map: &dyn Fn(u32) -> u32,
    ) -> EntityTree {
        self.build_entity_tree(entity, Some(place_map))
    }

    /// Computes the authenticated [`EntityTree`] for the resolved `definition`
    /// unit of a definition-class entity (such as an instantiated function
    /// template specialisation, `spec/digest-kinds.md` §11.9). Returns `None`
    /// if `entity` is not in the definition class or has no defining
    /// declaration.
    pub fn definition_tree(&mut self, entity: DeclId) -> Option<EntityTree> {
        self.build_definition_tree(entity, None)
    }

    /// Same as [`Self::definition_tree`] with local-declaration places mapped
    /// through `place_map`.
    pub fn definition_tree_mapped(
        &mut self,
        entity: DeclId,
        place_map: &dyn Fn(u32) -> u32,
    ) -> Option<EntityTree> {
        self.build_definition_tree(entity, Some(place_map))
    }

    /// The bases `(file, offset)` [`Self::entity_tree`] and
    /// [`Self::definition_tree`] would give `entity`'s trees (the second
    /// `None` when it has no definition tree), without building them: what
    /// a caller maps local places relative to (Rule S, WP-291).
    pub(crate) fn bases(&mut self, entity: DeclId) -> (TreeBase, Option<TreeBase>) {
        let e = self.walk.entity(entity);
        let read = crate::local::stream_source(&mut self.walk, e);
        let ent = ExtentCtx::entity_base(self.walk.ast, self.walk.sm, read);
        let def = crate::demand::definition_class(&self.walk, e)
            .then(|| crate::demand::defining_declaration(&self.walk, e))
            .flatten()
            .map(|d| ExtentCtx::entity_base(self.walk.ast, self.walk.sm, d));
        (ent, def)
    }

    fn build_entity_tree(
        &mut self,
        entity: DeclId,
        place_map: Option<&dyn Fn(u32) -> u32>,
    ) -> EntityTree {
        self.ensure_locals_numbered();
        let tu = self.tu_cause();
        let e = self.walk.entity(entity);
        let (owner, key) = key_cause(&mut self.walk, e);
        let read = crate::local::stream_source(&mut self.walk, e);
        let (base_file, base_offset) = ExtentCtx::entity_base(self.walk.ast, self.walk.sm, read);

        let saved_unit = self.walk.take_unit();
        self.walk.unit.local.holder = Some(e);

        let ext = ExtentCtx {
            ast: self.walk.ast,
            sm: self.walk.sm,
            tokens: self.tokens,
            expr_extents: &self.expr_extents,
            base_file,
            base_offset,
        };
        let mut builder = TreeBuilder::new(&mut self.walk, ext, place_map);
        if cfg!(debug_assertions) {
            builder.root_extent = builder.ext.decl_extent(read, false, None);
        }
        let mut root = builder.build_decl_tree(read, e, true, false);
        #[cfg(debug_assertions)]
        builder.check_fact_placement();
        let cause = tu.or(builder.cause).or(key).or_else(|| no_decl_extents(self.walk.ast));
        if cause.is_some() {
            root = mark_root_indeterminate(root);
        }

        self.walk.unit = saved_unit;

        let ident = (TreeIdent { owner, kind: TreeKind::Entity }, self.image);
        EntityTree::new(root, base_file, base_offset, ident, cause)
    }

    fn build_definition_tree(
        &mut self,
        entity: DeclId,
        place_map: Option<&dyn Fn(u32) -> u32>,
    ) -> Option<EntityTree> {
        self.ensure_locals_numbered();
        let e = self.walk.entity(entity);
        if !crate::demand::definition_class(&self.walk, e) {
            return None;
        }
        let def = crate::demand::defining_declaration(&self.walk, e)?;
        let tu = self.tu_cause();
        let (owner, key) = key_cause(&mut self.walk, e);
        let (base_file, base_offset) = ExtentCtx::entity_base(self.walk.ast, self.walk.sm, def);

        let saved_unit = self.walk.take_unit();
        self.walk.unit.local.holder = Some(e);
        self.walk.unit.definition = true;

        let ext = ExtentCtx {
            ast: self.walk.ast,
            sm: self.walk.sm,
            tokens: self.tokens,
            expr_extents: &self.expr_extents,
            base_file,
            base_offset,
        };
        let mut builder = TreeBuilder::new(&mut self.walk, ext, place_map);
        if cfg!(debug_assertions) {
            builder.root_extent = builder.ext.decl_extent(def, false, None);
        }
        let mut root = builder.build_definition_root(e, def);
        #[cfg(debug_assertions)]
        builder.check_fact_placement();
        let cause = tu.or(builder.cause).or(key).or_else(|| no_decl_extents(self.walk.ast));
        if cause.is_some() {
            root = mark_root_indeterminate(root);
        }

        self.walk.unit = saved_unit;

        let ident = (TreeIdent { owner, kind: TreeKind::Definition }, self.image);
        Some(EntityTree::new(root, base_file, base_offset, ident, cause))
    }
}

/// Where a tree's extents are relative to: its file and offset
/// ([`TreeContext::bases`]).
pub(crate) type TreeBase = (Option<slip_kiln::kiln::source::FileId>, u32);

/// The cause of a constructor definition in a template, whose
/// mem-initializers Kiln does not resolve ([`crate::decl_class::mem_inits_outside_ast`]).
/// The flat walk digests them from Kiln's `TemplateTables`
/// `pattern_mem_inits` record since WP-214 (`spec/digest-kinds.md` §9.5);
/// the tree has no node for that record yet, so it stays refused here
/// (fail-closed; before WP-214 the flat walk's cause was
/// `kiln/pattern-mem-initializers`, which the tree shared).
const PATTERN_MEM_INITS: Cause = Cause::Unsupported("tree/pattern-mem-initializers");

/// The cause every entity and definition tree of the TU takes, before any
/// other (WP-185 fix round 4, WA-d1 and N-d1): the flat walk's whole-TU
/// refusal, the first of [`crate::walk::var_ctad_tu_causes`]
/// (`VAR_CTAD_UNDEDUCED`, then `NEW_CTAD_UNDEDUCED`; ledger rows 80 and
/// 81, WP-218), the predicate `walk::refuse_var_ctad_tu` reads (the K9 and
/// K6 refusals went with Kiln's fixes at the 1.4.0 RC#3 pin);
/// then
/// [`Cause::Error`] in an error TU: the AST holds a declaration Kiln found
/// invalid without a substitution-failure mark (`digest.invalid.unmarked`, a
/// real error, `spec/digest.md` §10) or an erroneous expression
/// ([`crate::units::holds_error_expr`]). Kiln's recovery may change what
/// other declarations of the TU mean, so no tree of it is trusted. Two entities that share a key in an
/// erroneous TU (`struct S { int x; int x; };`) have one flat unit, which
/// is `error`, and a tree each; the tree of the valid one would otherwise be
/// determinate.
fn tu_cause(w: &Walk<'_>) -> Option<Cause> {
    crate::walk::var_ctad_tu_causes(w).next().or_else(|| {
        (crate::units::unmarked_invalid(w.ast) > 0 || crate::units::holds_error_expr(w.ast))
            .then_some(Cause::Error)
    })
}

/// The cause the flat unit of entity `e`, and every part unit under it
/// (its `definition` among them), takes from `e`'s key (`units::write`,
/// `demand::write_part`; WP-185 fix round 5, SF-E1): the cause a key
/// carries (a lambda in a call operator's requires-clause makes the key
/// read a local the numbering does not declare, `undeclared_local`), or,
/// with no key, the reason (the flat unit is then fallback-keyed). A tree
/// stands for that unit, so it takes the same cause after its own. Also
/// the key itself, the tree's [`super::TreeIdent::owner`] (WP-185 fix round 6).
pub(super) fn key_cause(w: &mut Walk<'_>, e: DeclId) -> (Option<Digest>, Option<Cause>) {
    match w.key(e) {
        KeyRes::Key { id, cause, .. } => (Some(id), cause),
        KeyRes::None(cause) => (None, Some(cause.unwrap_or(Cause::Unaccounted("key/none")))),
    }
}

/// SF-C (WP-185 FR2): a tree is defined only over an AST that records Kiln's
/// declaration extents (`FrontEndOptions::decl_extents`). The entity base
/// and every declaration's extent come from that table (`DeclExtent::full`:
/// from a leading attribute or `template` through the decl-specifiers);
/// without it the base falls back to the name and the extents before it are
/// lost, so `t` and `a` would differ by parse options. Kiln records no
/// table-independent declaration start for every declaration (`begin_loc`
/// only where it differs for a few kinds), so the tree refuses instead.
fn no_decl_extents(ast: &Ast) -> Option<Cause> {
    (!ast.decl_extents.is_on()).then_some(Cause::Unaccounted("tree/no-decl-extents"))
}

/// The shallow digest of a declarator group's `DeclStmt` (WP-185 fix round
/// 5, WE-E1b; `spec/digest.md` §15.1): its own, folded with `spec`, the
/// shallow digest of the group's first declaration that is not a tag. Each
/// declarator's node has its `own` extent (`a`, `b = g(1)` in `int a, b =
/// g(1);`), but its type, storage class, `constexpr` / `inline` /
/// `thread_local` and attributes come from the shared prefix, which lies in
/// no declarator's extent. Holes over every declarator (a run, or a node
/// each) would then hide a change to the prefix. Folded here, the prefix's
/// facts stay in the `DeclStmt`'s node, which is a hole only for its whole
/// extent, prefix included. The fold takes all of that declaration's own
/// facts, so an edit inside its declarator that changes them (its type's
/// derivation, its attributes) reads as a difference: fail-closed.
fn fold_group_shallow(own: &Digest, spec: &Digest) -> Digest {
    let mut s = Stream::new();
    s.uv(DOMAIN_DECL_GROUP).digest(own).digest(spec);
    s.finish(TAG_SHALLOW).digest
}

/// Whether a synthetic list over `children` takes a scanned extent: it is
/// the union of theirs, so one scanned bound makes it scanned (§15.5 rule
/// (g), WP-185 fix round 6).
fn any_scanned(children: &[TreeNode]) -> bool {
    children.iter().any(|c| c.extent.is_some_and(|e| e.scanned))
}

/// Which children of a `DeclStmt` carry its group's shared decl-specifiers
/// ([`fold_group_shallow`]; WP-185 fix rounds 5 and 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GroupSpec {
    /// Not a group (one declaration).
    None,
    /// The group's first declarator: the first declaration not spelled in
    /// the shared prefix ([`ExtentCtx::group_first_declarator`]).
    One(usize),
    /// No record says where the prefix ends (or every declaration is in
    /// it): every child is folded, so an edit inside any of them changes
    /// the statement's node (fail-closed).
    All,
}

/// Sets [`NodeFlags::INDETERMINATE`] on an entity tree's root and recomputes
/// its `a_digest` so even a manually constructed spine cannot pass `check`.
fn mark_root_indeterminate(mut root: TreeNode) -> TreeNode {
    let children = std::mem::take(&mut root.children);
    finalize_tree_node(
        root.shallow,
        NodeFlags(root.flags.0 | NodeFlags::INDETERMINATE),
        root.extent,
        root.expr_info,
        children,
    )
}

/// Marks a compiler-synthesised expression subtree (such as range-for's
/// implicit `cond` / `inc`) as non-written iteratively so it does not raise
/// spurious `any_unknown` flags when lacking a file extent.
fn clear_written_recursive(mut root: TreeNode) -> TreeNode {
    let mut frames: Vec<(TreeNode, usize, Vec<TreeNode>)> = vec![(root, 0, Vec::new())];
    while let Some(top) = frames.last_mut() {
        if top.1 < top.0.children.len() {
            let idx = top.1;
            top.1 += 1;
            let placeholder = finalize_tree_node(Digest([0; 32]), NodeFlags(0), None, None, vec![]);
            let child = std::mem::replace(&mut top.0.children[idx], placeholder);
            frames.push((child, 0, Vec::new()));
            continue;
        }
        let (n, _, new_children) = frames.pop().expect("non-empty");
        let rebuilt = finalize_tree_node(
            n.shallow,
            NodeFlags(n.flags.0 & !NodeFlags::WRITTEN),
            n.extent,
            n.expr_info,
            new_children,
        );
        if let Some(parent) = frames.last_mut() {
            parent.2.push(rebuilt);
        } else {
            root = rebuilt;
            return root;
        }
    }
    unreachable!("frame loop returns on root")
}

// ---------------------------------------------------------------------------
// Iterative AST-to-TreeNode builder

struct TreeBuilder<'a, 'b, 'c> {
    w: &'b mut Walk<'a>,
    ext: ExtentCtx<'b>,
    place_map: Option<&'c dyn Fn(u32) -> u32>,
    /// Canonical parameter mapping across redeclarations (param of any redecl ->
    /// param of the defining/read declaration) so `local_place` stays consistent.
    param_canonical: HashMap<DeclId, DeclId>,
    /// Fallback `(anchor_offset, slot)` for compiler-implicit locals (range-for
    /// `__range`/`__begin`/`__end`, coroutine `__promise`, etc.).
    local_slots: HashMap<DeclId, (u32, u32)>,
    /// Mapping from a template parameter `DeclId` to the redeclaration's
    /// parameter that provides its default argument (`templ::default_giver`).
    template_default_src: HashMap<DeclId, DeclId>,
    /// Total nodes constructed in this entity tree.
    node_count: usize,
    /// Nested [`TreeBuilder::run_tasks`] calls (bounded by [`MAX_TREE_NESTING`]).
    nesting: usize,
    /// First indeterminate cause encountered, if any.
    cause: Option<Cause>,
    /// The tree root's own extent (debug builds only, else `None`): the
    /// fact-placement check (WP-185 FR3 part b) skips a fact whose source
    /// lies outside it, a fact read from another declaration.
    root_extent: Option<RelExtent>,
    /// Debug builds only: each `Found`/`Oper` fact a node took whose
    /// source lies in the root, with that node and the source's extent.
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    fact_checks: Vec<(Owner, String, RelExtent)>,
    /// Debug builds only: each finished node's final extent.
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    node_extents: Vec<(Owner, Option<RelExtent>)>,
    /// Whether the declaration being expanded leaves out a part of its
    /// source it holds elsewhere or not at all ([`NodeFlags::PARTIAL`]).
    omitted: bool,
}

/// The node a [`TreeBuilder::finish_shallow`] finishes: the owner the
/// pending own-spelling facts land in, for the debug-build placement check
/// (WP-185 FR3 part b).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(debug_assertions), allow(dead_code))]
enum Owner {
    Decl(DeclId, bool),
    DefRoot(DeclId),
    Stmt(StmtId),
    Expr(ExprId),
    CtorInit(Loc),
}

/// Unified iterative work item for statements, expressions, declarations, and
/// synthetic list wrappers.
enum BuildTask {
    Decl {
        d: DeclId,
        e: DeclId,
        is_root: bool,
        use_own: bool,
    },
    Stmt(StmtId),
    Expr {
        e: ExprId,
        keep_paren: bool,
        decayed: bool,
    },
    ArgList {
        call: ExprId,
        shallow: Digest,
        callee_is_prev: bool,
        args: Vec<ExprId>,
    },
    FinishDecl {
        d: DeclId,
        shallow: Digest,
        flags: NodeFlags,
        use_own: bool,
        child_count: usize,
        call_owner: Option<DeclId>,
        /// When `Some(saved_in_constant)`, pops `self.w.unit.local.scopes` and
        /// restores `self.w.in_constant` (WA4).
        pop_local_scope: Option<u32>,
    },
    FinishStmt {
        st: StmtId,
        shallow: Digest,
        flags: NodeFlags,
        child_count: usize,
        /// For a `DeclStmt` of more than one declaration, the children whose
        /// shallow digests carry the group's shared decl-specifiers
        /// ([`fold_group_shallow`]).
        group_spec: GroupSpec,
    },
    FinishExpr {
        e: ExprId,
        shallow: Digest,
        flags: NodeFlags,
        expr_info: ExprHoleInfo,
        child_count: usize,
        leave_dependent: bool,
        leave_constant: bool,
        lower_by_value: bool,
        leave_generic: bool,
    },
    FinishArgList {
        call: ExprId,
        shallow: Digest,
        callee_is_prev: bool,
        arg_count: usize,
    },
    FinishSynthList {
        shallow: Digest,
        flags: NodeFlags,
        child_count: usize,
    },
    FinishDefRoot {
        def: DeclId,
        shallow: Digest,
        child_count: usize,
    },
    PushLeaf(TreeNode),
}

/// Whether extent `outer` holds extent `inner`.
#[cfg(debug_assertions)]
fn holds(outer: RelExtent, inner: RelExtent) -> bool {
    inner.offset >= outer.offset && inner.end() <= outer.end()
}

impl<'a, 'b, 'c> TreeBuilder<'a, 'b, 'c> {
    fn new(
        w: &'b mut Walk<'a>,
        ext: ExtentCtx<'b>,
        place_map: Option<&'c dyn Fn(u32) -> u32>,
    ) -> Self {
        Self {
            w,
            ext,
            place_map,
            param_canonical: HashMap::new(),
            local_slots: HashMap::new(),
            template_default_src: HashMap::new(),
            node_count: 0,
            nesting: 0,
            cause: None,
            root_extent: None,
            fact_checks: Vec::new(),
            node_extents: Vec::new(),
            omitted: false,
        }
    }

    fn note_cause(&mut self, c: Option<Cause>) {
        if self.cause.is_none() {
            self.cause = c;
        }
    }

    fn bump_node(&mut self) -> bool {
        self.node_count += 1;
        if self.node_count > MAX_TREE_NODES {
            self.note_cause(Some(Cause::Unaccounted("tree/node-limit")));
            return false;
        }
        true
    }

    /// Finishes the shallow stream of node `owner`, draining into it the
    /// own-spelling facts pending: those read while this node was expanded.
    /// Every sub-build run before this point (a nested [`Self::run_tasks`],
    /// a constructor initialiser) runs in its own fact frame
    /// ([`Self::fact_frame`]), and a synthetic list finishes with
    /// [`Self::finish_synth_shallow`], so neither drains a fact of this
    /// node's (WP-185 FR3 part b: a hole over the node that took the fact
    /// would hide a change to it).
    fn finish_shallow(&mut self, owner: Owner, mut s: Stream) -> Digest {
        #[cfg(debug_assertions)]
        self.check_fact_owner(owner);
        let _ = owner;
        crate::own_spelling::write_unit_list(self.w, &mut s);
        self.w.unit.facts.clear();
        self.w.unit.facts_due = false;
        let h = s.finish(TAG_SHALLOW);
        self.note_cause(h.cause);
        h.digest
    }

    /// Finishes the shallow stream of a synthetic list node (`ParamList`,
    /// `CtorInitList`, `ArgList`, `Handlers`, an `InitRun`): no fact is a
    /// synthetic node's, so the pending facts stay pending for the node
    /// being expanded around it.
    fn finish_synth_shallow(&mut self, s: Stream) -> Digest {
        let h = s.finish(TAG_SHALLOW);
        self.note_cause(h.cause);
        h.digest
    }

    /// Runs `f` with the pending own-spelling facts held aside, and puts
    /// them back after it: the facts `f` reads land in the nodes `f`
    /// finishes, and the facts of the node around it are not drained into
    /// them (WP-185 FR3 part b).
    fn fact_frame<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let held = std::mem::take(&mut self.w.unit.facts);
        let held_due = std::mem::take(&mut self.w.unit.facts_due);
        let out = f(self);
        let left = std::mem::replace(&mut self.w.unit.facts, held);
        let left_due = std::mem::replace(&mut self.w.unit.facts_due, held_due);
        debug_assert!(left.is_empty(), "a fact frame left facts no node took: {left:?}");
        self.w.unit.facts.extend(left);
        self.w.unit.facts_due |= left_due;
        out
    }

    /// The debug-build placement checks (WP-185 FR3 part b), first half:
    /// what the node finishing now takes. A rule 13 `Redecl` fact (its
    /// sources are in other declarations) lands in a declaration's node;
    /// each `Found` or `Oper` fact whose source expression lies in the
    /// root is noted for [`Self::check_fact_placement`], which runs once
    /// every node's final extent is known.
    #[cfg(debug_assertions)]
    fn check_fact_owner(&mut self, owner: Owner) {
        use crate::own_spelling::Fact;
        let Some(root) = self.root_extent else { return };
        for f in &self.w.unit.facts {
            match f {
                Fact::Found(x, _, _) | Fact::Oper(x, _, _) => {
                    if let Some(src) = self.ext.expr_extent(*x)
                        && holds(root, src)
                    {
                        let what = format!("{f:?} ({:?})", self.w.ast.exprs.get(*x).kind());
                        self.fact_checks.push((owner, what, src));
                    }
                }
                Fact::Redecl(_) => assert!(
                    matches!(owner, Owner::Decl(..)),
                    "a rule 13 fact lands in {owner:?}, not a declaration's node"
                ),
                Fact::Chosen(_)
                | Fact::Alias(_)
                | Fact::Profile(_)
                | Fact::Round(..)
                | Fact::Conversion(..)
                | Fact::Owner(_)
                | Fact::MemberFound(_) => {}
            }
        }
    }

    /// The debug-build placement check, second half (WP-185 FR3 part b),
    /// over the finished tree: a `Found` or `Oper` fact whose source lies
    /// in the root lands in a node whose extent holds the source, or else
    /// the fact was read through a declared type: its source lies in a
    /// declaration's node elsewhere in the tree (one whose extent does not
    /// hold the node that took it: a block-scope alias, typedef or
    /// variable whose written type holds it, read where the type is used).
    /// A node or source without an extent is not checked, nor a source
    /// outside the root (read from another declaration: a default
    /// argument from `default_giver`, an alias's own spelling).
    #[cfg(debug_assertions)]
    fn check_fact_placement(&self) {
        for (owner, what, src) in &self.fact_checks {
            let owns: Vec<RelExtent> = self
                .node_extents
                .iter()
                .filter(|(o, _)| o == owner)
                .filter_map(|&(_, x)| x)
                .collect();
            if owns.is_empty() || owns.iter().any(|&o| holds(o, *src)) {
                continue;
            }
            let elsewhere = self.node_extents.iter().any(|&(o, x)| {
                matches!(o, Owner::Decl(..))
                    && x.is_some_and(|x| holds(x, *src) && !owns.iter().any(|&w| holds(x, w)))
            });
            assert!(
                elsewhere,
                "fact {what} (source {src:?}) lands in {owner:?} (extent {owns:?}), which does \
                 not hold its source, and no declaration elsewhere holds it; root {:?}",
                self.root_extent
            );
        }
    }

    /// Debug builds: notes a finished node's final extent for
    /// [`Self::check_fact_placement`].
    ///
    /// A declaration's node whose extent is the fallback's, not the
    /// table's ([`ExtentCtx::decl_extent_from_table`]), is noted without
    /// an extent: the fallback's extent (an instantiated member
    /// template's pattern: `g(U u)` without its return type) need not
    /// hold what the declaration spells, so the check does not read it.
    fn note_extent(&mut self, owner: Owner, extent: Option<RelExtent>) {
        #[cfg(debug_assertions)]
        if self.root_extent.is_some() {
            let table = match owner {
                Owner::Decl(d, use_own) => self.ext.decl_extent_from_table(d, use_own),
                Owner::DefRoot(d) => self.ext.decl_extent_from_table(d, false),
                Owner::Stmt(_) | Owner::Expr(_) | Owner::CtorInit(_) => true,
            };
            self.node_extents.push((owner, extent.filter(|_| table)));
        }
        let _ = (owner, extent);
    }

    /// Debug builds: no fact is pending when a node's expansion begins, so
    /// every fact a node takes was read while it was expanded, outside the
    /// sub-builds it runs in their own frames (WP-185 FR3 part b).
    fn assert_no_pending_facts(&self, what: &str) {
        debug_assert!(
            self.w.unit.facts.is_empty(),
            "facts pending when {what} begins: {:?}",
            self.w.unit.facts
        );
    }

    /// The extent and flags of declaration `d`'s node (WP-185 fix round 4,
    /// `spec/digest.md` §15.5 rules (a) and (b)): no extent where Kiln's
    /// table has none for `d` or its pattern (the fallback may leave out
    /// what the node holds, such as a member template's return type in a
    /// class template specialisation, so the node is never a hole), and
    /// [`NodeFlags::PARTIAL`] where the extent is the pattern's (an
    /// instantiation may not hold all of it).
    fn held_decl_extent(
        &self,
        d: DeclId,
        use_own: bool,
        children_bounds: Option<(u32, u32)>,
        flags: NodeFlags,
    ) -> (Option<RelExtent>, NodeFlags) {
        let (extent, src) = self.ext.decl_extent_src(d, use_own, children_bounds);
        match src {
            DeclExtentSrc::Own => (extent, flags),
            DeclExtentSrc::Pattern => (extent, NodeFlags(flags.0 | NodeFlags::PARTIAL)),
            DeclExtentSrc::Fallback => (None, flags),
        }
    }

    fn make_placeholder(what: &'static str) -> TreeNode {
        let mut s = Stream::new();
        s.uv(DOMAIN_SYNTH_PLACEHOLDER).bytes(what.as_bytes());
        let h = s.finish(TAG_SHALLOW);
        finalize_tree_node(h.digest, NodeFlags(0), None, None, Vec::new())
    }

    /// Runs the unified iterative work loop starting from `initial` and returns
    /// the constructed root [`TreeNode`]; past [`MAX_TREE_NESTING`] nested
    /// calls, a placeholder, and the tree is indeterminate.
    fn run_tasks(&mut self, initial: BuildTask) -> TreeNode {
        if self.nesting >= MAX_TREE_NESTING {
            self.note_cause(Some(Cause::Unaccounted("tree/nesting-limit")));
            return Self::make_placeholder("nesting/limit");
        }
        self.nesting += 1;
        let node = self.fact_frame(|b| b.run_task_loop(initial));
        self.nesting -= 1;
        node
    }

    #[allow(clippy::too_many_lines, reason = "iterative task dispatch loop over AST nodes")]
    fn run_task_loop(&mut self, initial: BuildTask) -> TreeNode {
        let mut tasks = vec![initial];
        let mut results: Vec<TreeNode> = Vec::new();

        while let Some(task) = tasks.pop() {
            match task {
                BuildTask::PushLeaf(node) => results.push(node),
                BuildTask::Decl { d, e, is_root, use_own } => {
                    if !self.bump_node() {
                        results.push(Self::make_placeholder("decl/limit"));
                        continue;
                    }
                    self.expand_decl(d, e, is_root, use_own, &mut tasks);
                }
                BuildTask::Stmt(st) => {
                    if !self.bump_node() {
                        results.push(Self::make_placeholder("stmt/limit"));
                        continue;
                    }
                    self.expand_stmt(st, &mut tasks);
                }
                BuildTask::Expr { e, keep_paren, decayed } => {
                    if !self.bump_node() {
                        results.push(Self::make_placeholder("expr/limit"));
                        continue;
                    }
                    self.expand_expr(e, keep_paren, decayed, &mut tasks);
                }
                BuildTask::ArgList { call, shallow, callee_is_prev, args } => {
                    if !self.bump_node() {
                        results.push(Self::make_placeholder("arglist/limit"));
                        continue;
                    }
                    let arg_count = args.len();
                    tasks.push(BuildTask::FinishArgList {
                        call,
                        shallow,
                        callee_is_prev,
                        arg_count,
                    });
                    for arg in args.into_iter().rev() {
                        tasks.push(BuildTask::Expr { e: arg, keep_paren: false, decayed: false });
                    }
                }
                BuildTask::FinishDecl {
                    d,
                    shallow,
                    flags,
                    use_own,
                    child_count,
                    call_owner,
                    pop_local_scope,
                } => {
                    self.w.unit.local.call_owner = call_owner;
                    if let Some(saved_in_constant) = pop_local_scope {
                        self.w.unit.local.scopes.pop();
                        self.w.in_constant = saved_in_constant;
                    }
                    let start = results.len() - child_count;
                    let children: Vec<TreeNode> = results.drain(start..).collect();
                    let children_bounds = children_bounds_of(&children);
                    let (extent, flags) = self.held_decl_extent(d, use_own, children_bounds, flags);
                    self.note_extent(Owner::Decl(d, use_own), extent);
                    results.push(finalize_tree_node(shallow, flags, extent, None, children));
                }
                BuildTask::FinishStmt { st, shallow, flags, child_count, group_spec } => {
                    let start = results.len() - child_count;
                    let children: Vec<TreeNode> = results.drain(start..).collect();
                    let shallow = match group_spec {
                        GroupSpec::None => shallow,
                        GroupSpec::One(i) => children
                            .get(i)
                            .map_or(shallow, |c| fold_group_shallow(&shallow, &c.shallow)),
                        GroupSpec::All => children
                            .iter()
                            .fold(shallow, |acc, c| fold_group_shallow(&acc, &c.shallow)),
                    };
                    let children_bounds = children_bounds_of(&children);
                    let extent = self.ext.stmt_extent(st, children_bounds);
                    self.note_extent(Owner::Stmt(st), extent);
                    results.push(finalize_tree_node(shallow, flags, extent, None, children));
                }
                BuildTask::FinishExpr {
                    e,
                    shallow,
                    flags,
                    expr_info,
                    child_count,
                    leave_dependent,
                    leave_constant,
                    lower_by_value,
                    leave_generic,
                } => {
                    if leave_generic {
                        self.w.unit.local.generic -= 1;
                    }
                    if leave_dependent {
                        self.w.unit.expr.dependent -= 1;
                    }
                    if leave_constant {
                        self.w.in_constant -= 1;
                    }
                    if lower_by_value {
                        self.w.by_value -= 1;
                    }
                    let start = results.len() - child_count;
                    let children: Vec<TreeNode> = results.drain(start..).collect();
                    let extent = self.ext.expr_extent(e);
                    self.note_extent(Owner::Expr(e), extent);
                    results.push(finalize_tree_node(
                        shallow,
                        flags,
                        extent,
                        Some(expr_info),
                        children,
                    ));
                }
                BuildTask::FinishArgList { call, shallow, callee_is_prev, arg_count } => {
                    let start = results.len() - arg_count;
                    let children: Vec<TreeNode> = results.drain(start..).collect();
                    let callee_extent =
                        if callee_is_prev { results.last().and_then(|c| c.extent) } else { None };
                    let arg_extents: Vec<Option<RelExtent>> =
                        children.iter().map(|c| c.extent).collect();
                    let extent = self.ext.arg_list_extent(call, callee_extent, &arg_extents);
                    let flags = NodeFlags(
                        NodeFlags::WRITTEN | NodeFlags::IS_LIST | NodeFlags::SYNTHETIC_LIST,
                    );
                    results.push(finalize_tree_node(shallow, flags, extent, None, children));
                }
                BuildTask::FinishSynthList { shallow, flags, child_count } => {
                    let start = results.len() - child_count;
                    let children: Vec<TreeNode> = results.drain(start..).collect();
                    let bounds = children_bounds_of(&children);
                    let any_macro =
                        children.iter().any(|c| c.extent.is_some_and(|e| e.macro_expanded));
                    let extent = bounds.map(|(lo, hi)| RelExtent {
                        offset: lo,
                        len: hi - lo,
                        macro_expanded: any_macro,
                        scanned: any_scanned(&children),
                    });
                    results.push(finalize_tree_node(shallow, flags, extent, None, children));
                }
                BuildTask::FinishDefRoot { def, shallow, child_count } => {
                    let start = results.len() - child_count;
                    let children: Vec<TreeNode> = results.drain(start..).collect();
                    let children_bounds = children_bounds_of(&children);
                    let (extent, flags) = self.held_decl_extent(
                        def,
                        false,
                        children_bounds,
                        NodeFlags(NodeFlags::WRITTEN),
                    );
                    self.note_extent(Owner::DefRoot(def), extent);
                    results.push(finalize_tree_node(shallow, flags, extent, None, children));
                }
            }
        }

        results.pop().expect("root always yields one TreeNode")
    }

    fn build_decl_tree(&mut self, d: DeclId, e: DeclId, is_root: bool, use_own: bool) -> TreeNode {
        self.run_tasks(BuildTask::Decl { d, e, is_root, use_own })
    }

    #[allow(
        clippy::too_many_lines,
        reason = "builds resolved definition root for functions and variables"
    )]
    fn build_definition_root(&mut self, e: DeclId, def: DeclId) -> TreeNode {
        self.assert_no_pending_facts("a definition root");
        let ast = self.w.ast;
        let kind = ast.decls.get(def).kind();
        let mut s = Stream::new();
        s.uv(DOMAIN_SYNTH_DEF_ROOT);
        s.tag(decl_kind::row(&kind));
        let mut children: Vec<BuildTask> = Vec::new();

        if let Some(&FunctionData { params, body, .. }) = ast.decls.function(def) {
            let param_ids: Vec<DeclId> = ast.lists.iter::<DeclId>(params).collect();
            self.alias_function_params(e, &param_ids);
            children.push(self.push_param_list_task(def, &param_ids));
            s.opt(body.is_some());
            if let Some(b) = body {
                children.push(BuildTask::Stmt(b));
            }
            let inits: Vec<CtorInit> = ast.ctor_inits(def).copied().collect();
            // Unreachable (WP-185 re-check g, N-G2): a definition tree is
            // built only for a `definition_class` entity (an instantiation,
            // an implicit or first-defaulted member, or one that exists only
            // through instantiations), whose definition Kiln made with no
            // template head open, so it is never a constructor pattern
            // whose mem-initializers Kiln keeps unresolved. A pattern
            // constructor's mem-initializers are refused in its entity tree
            // (`expand_decl_cold`). No shape reaches this: re-check g's 17,
            // the closing commit's 12 (instantiations made inside a
            // template's body, explicit instantiation, inherited
            // constructors, member templates of instantiations), and every
            // suite with this branch made a panic. Kept fail-closed should
            // that change.
            if crate::decl_class::mem_inits_outside_ast(self.w, def) {
                s.indeterminate(PATTERN_MEM_INITS);
                debug_assert!(false, "a definition tree of a pattern constructor");
            }
            s.opt(!inits.is_empty());
            if !inits.is_empty() {
                children.push(self.push_ctor_init_list_task(&inits));
            }
            let mut specs: Vec<FnSpec> = self
                .w
                .redecls(e)
                .iter()
                .filter_map(|&x| ast.decls.function(x).map(|f| f.spec))
                .collect();
            if let Some(f) = ast.decls.function(def) {
                specs.push(f.spec);
            }
            let any = |f: fn(FnSpec) -> bool| specs.iter().any(|&x| f(x));
            let inline = any(FnSpec::is_inline);
            s.flags(
                FlagWord::new()
                    .bit(!inline && any(FnSpec::implicit_inline))
                    .bit(any(FnSpec::has_contracts))
                    .bit(any(FnSpec::is_coroutine))
                    .bit(any(FnSpec::escalated)),
            );
            let contracts: Vec<StmtId> = ast
                .function_contracts(def)
                .map(|l| ast.lists.iter::<StmtId>(l).collect())
                .unwrap_or_default();
            s.count(contracts.len());
            for c in contracts {
                children.push(BuildTask::Stmt(c));
            }
            crate::attrs::definition_attrs(self.w, &mut s, e);
            if crate::demand::pattern_holds_placeholder(self.w, e) {
                match ast.decls.get(def).ty() {
                    Some(ty) => {
                        s.opt(true);
                        let td = self.w.type_digest(ty, true);
                        s.digest(&td.digest).absorb(td.cause);
                    }
                    None => {
                        s.opt(false);
                    }
                }
                s.flags(FlagWord::new().bit(any(FnSpec::return_deduced)));
            }
        } else if let Some(var) = ast.decls.var(def) {
            let (init, style) = self.var_init_and_style(e, var);
            let (init, style) = if crate::demand::pattern_has_init(self.w, e) {
                (init, style)
            } else {
                (None, InitStyle::C)
            };
            s.opt(init.is_some());
            if let Some(x) = init {
                children.push(BuildTask::Expr {
                    e: x,
                    keep_paren: reads_paren(ast, x),
                    decayed: false,
                });
            }
            s.tag(init_style::row(&style));
            let mut specs: Vec<VarSpec> = self
                .w
                .redecls(e)
                .iter()
                .filter_map(|&x| ast.decls.var(x).map(|xv| xv.spec))
                .collect();
            specs.push(var.spec);
            let inline = specs.iter().any(|x| x.is_inline());
            let inline_implied =
                inline && specs.iter().all(|x| !x.is_inline() || x.is_inline_implied());
            s.flags(FlagWord::new().bit(inline).bit(inline_implied));
            let rep_ty = ast.decls.get(self.w.representative(e)).ty();
            let incomplete =
                rep_ty.is_some_and(|q| ast.types.canonical_kind(q) == TypeKind::IncompleteArray);
            if crate::demand::pattern_holds_placeholder(self.w, e) || incomplete {
                match crate::decl_func::var_type(self.w, def, e) {
                    Some(ty) => {
                        s.opt(true);
                        let td = self.w.type_digest(ty, false);
                        s.digest(&td.digest).absorb(td.cause);
                    }
                    None => {
                        s.opt(false);
                    }
                }
            }
        } else if ast.decls.record(def).is_some() {
            crate::decl_class::record_definition(self.w, &mut s, def);
        } else if ast.decls.enumeration(def).is_some() {
            crate::decl_class::enum_definition(self.w, &mut s, def);
        } else {
            crate::demand::definition_stream(self.w, &mut s, e, def);
        }

        let shallow = self.finish_shallow(Owner::DefRoot(def), s);
        let child_count = children.len();
        let mut tasks = vec![BuildTask::FinishDefRoot { def, shallow, child_count }];
        tasks.extend(children.into_iter().rev());

        // Run starting from FinishDefRoot + children already queued.
        let mut results: Vec<TreeNode> = Vec::new();
        while let Some(task) = tasks.pop() {
            match task {
                BuildTask::FinishDefRoot { def, shallow, child_count } => {
                    let start = results.len() - child_count;
                    let kids: Vec<TreeNode> = results.drain(start..).collect();
                    let bounds = children_bounds_of(&kids);
                    let (extent, flags) =
                        self.held_decl_extent(def, false, bounds, NodeFlags(NodeFlags::WRITTEN));
                    self.note_extent(Owner::DefRoot(def), extent);
                    results.push(finalize_tree_node(shallow, flags, extent, None, kids));
                }
                other => {
                    results.push(self.run_tasks(other));
                }
            }
        }
        results.pop().expect("definition root yields one node")
    }

    // -----------------------------------------------------------------------
    // Reference writing (locals by place!)

    fn write_tree_ref(&mut self, s: &mut Stream, d: DeclId) {
        let ast = self.w.ast;
        let d = ast.strip_shadow(d);
        match crate::units::failed_substitution(ast, d) {
            crate::units::FailedSubst::Yes => {
                s.uv(REF_NONE).indeterminate(Cause::Unaccounted("ref/failed-substitution"));
                return;
            }
            crate::units::FailedSubst::DepthLimit => {
                s.uv(REF_NONE).indeterminate(Cause::Unaccounted("decl/subst-failed-depth"));
                return;
            }
            crate::units::FailedSubst::No => {}
        }
        let kind = ast.decls.get(d).kind();
        if kind == DeclKind::TemplateTypeParm
            || kind == DeclKind::NonTypeTemplateParm
            || kind == DeclKind::TemplateTemplateParm
        {
            match ast.template_parm(d) {
                Some(p) => {
                    s.uv(REF_TEMPLATE_PARAM).uv(u64::from(p.depth)).uv(u64::from(p.index));
                }
                None => {
                    s.uv(REF_NONE).indeterminate(Cause::Unaccounted("ref/template-param"));
                }
            }
            return;
        }
        let local_object = match info(kind).role {
            Role::Local => true,
            Role::Entity(_) => {
                (kind == DeclKind::Var || kind == DeclKind::Binding)
                    && self.w.is_local(d)
                    && !self.w.is_local_extern(d)
            }
            Role::Nothing
            | Role::Transparent
            | Role::Root
            | Role::Content(_)
            | Role::InParent
            | Role::Unsupported(_) => false,
        };
        if local_object {
            if self.w.unit.expr.profile.is_some() {
                crate::expr_dep::profile_local(self.w, s, d);
                return;
            }
            if self.w.in_key > 0 {
                crate::local::key_outer(self.w, s, d);
                return;
            }
            self.w.unit.local_uses += 1;
            match crate::local::outer(self.w, d) {
                None => {
                    let first = ast.first(d);
                    let canon = self.param_canonical.get(&first).copied().unwrap_or(first);
                    let slot = self.local_slots.get(&canon).copied();
                    let place = self.ext.local_place(canon, slot, self.place_map);
                    write_local_place(s, place);
                }
                Some(Ok((owner, index, cause))) => {
                    s.uv(REF_OUTER).digest(&owner).uv(index).absorb(cause);
                }
                Some(Err(cause)) => {
                    s.uv(REF_NONE).indeterminate(cause);
                }
            }
            // WP-473: pack and ordinary bindings use the same Kiln
            // identity: decomposition variable and slot in its full list.
            // Expanded elements share one written declaring name.
            if kind == DeclKind::Binding {
                crate::local::key_outer(self.w, s, d);
            }
            return;
        }
        match self.w.key(d) {
            KeyRes::Key { id, cause, .. } => {
                s.uv(REF_UNIT).digest(&id).absorb(cause);
            }
            KeyRes::None(cause) => {
                s.uv(REF_NONE).indeterminate(cause.unwrap_or(Cause::Unaccounted("ref/no-key")));
            }
        }
    }

    fn write_tree_ref_opt(&mut self, s: &mut Stream, d: Option<DeclId>) {
        match d {
            Some(d) => self.write_tree_ref(s, d),
            None => {
                s.uv(REF_NONE);
            }
        }
    }

    fn write_tree_refs(&mut self, s: &mut Stream, ds: &[DeclId]) {
        s.count(ds.len());
        for &d in ds {
            self.write_tree_ref(s, d);
        }
    }

    fn write_tree_refs_sorted(&mut self, s: &mut Stream, ds: &[DeclId]) {
        let mut encoded: Vec<Vec<u8>> = Vec::with_capacity(ds.len());
        for &d in ds {
            let mut one = Stream::new();
            self.write_tree_ref(&mut one, d);
            s.absorb_stream(&one);
            encoded.push(one.as_bytes().to_vec());
        }
        encoded.sort();
        encoded.dedup();
        s.count(encoded.len());
        for bytes in &encoded {
            s.raw(bytes);
        }
    }

    fn alias_function_params(&mut self, e: DeclId, params: &[DeclId]) {
        let ast = self.w.ast;
        for (i, &p) in params.iter().enumerate() {
            let fp = ast.first(p);
            self.param_canonical.entry(fp).or_insert(fp);
            self.local_slots.entry(fp).or_insert((0, i as u32));
        }
        for x in self.w.redecls(e) {
            let Some(f) = ast.decls.function(x) else { continue };
            for (i, q) in ast.lists.iter::<DeclId>(f.params).enumerate() {
                if let Some(&canon) = params.get(i) {
                    let fq = ast.first(q);
                    self.param_canonical.entry(fq).or_insert_with(|| ast.first(canon));
                }
            }
        }
    }

    fn push_param_list_task(&mut self, fn_decl: DeclId, params: &[DeclId]) -> BuildTask {
        let mut s = Stream::new();
        s.uv(DOMAIN_SYNTH_PARAM_LIST);
        let shallow = self.finish_synth_shallow(s);
        let mut kids: Vec<TreeNode> = Vec::with_capacity(params.len());
        for &p in params {
            let first = self.w.ast.first(p);
            kids.push(self.build_decl_tree(p, first, false, false));
        }
        let param_extents: Vec<Option<RelExtent>> = kids.iter().map(|c| c.extent).collect();
        let extent = self.ext.param_list_extent(fn_decl, &param_extents);
        let written_flag = if extent.is_some() { NodeFlags::WRITTEN } else { 0 };
        let flags = NodeFlags(written_flag | NodeFlags::IS_LIST | NodeFlags::SYNTHETIC_LIST);
        BuildTask::PushLeaf(finalize_tree_node(shallow, flags, extent, None, kids))
    }

    fn push_ctor_init_list_task(&mut self, inits: &[CtorInit]) -> BuildTask {
        let mut s = Stream::new();
        s.uv(DOMAIN_SYNTH_CTOR_INIT_LIST);
        let shallow = self.finish_synth_shallow(s);
        let mut kids: Vec<TreeNode> = Vec::with_capacity(inits.len());
        for ci in inits {
            kids.push(self.fact_frame(|b| b.build_ctor_init_node(ci)));
        }
        let bounds = children_bounds_of(&kids);
        let any_macro = kids.iter().any(|c| c.extent.is_some_and(|e| e.macro_expanded));
        let extent = bounds.map(|(lo, hi)| RelExtent {
            offset: lo,
            len: hi - lo,
            macro_expanded: any_macro,
            scanned: any_scanned(&kids),
        });
        let written_flag = if extent.is_some() { NodeFlags::WRITTEN } else { 0 };
        let flags = NodeFlags(written_flag | NodeFlags::IS_LIST | NodeFlags::SYNTHETIC_LIST);
        BuildTask::PushLeaf(finalize_tree_node(shallow, flags, extent, None, kids))
    }

    fn build_ctor_init_node(&mut self, ci: &CtorInit) -> TreeNode {
        self.assert_no_pending_facts("a constructor initialiser's node");
        let ast = self.w.ast;
        let CtorInit { target, kind, written_index: _, init, loc } = *ci;
        let mut s = Stream::new();
        s.uv(DOMAIN_SYNTH_CTOR_INIT);
        s.tag(ctor_init_kind::row(&kind));
        match kind {
            CtorInitKind::Base | CtorInitKind::VirtualBase => {
                let what = if kind == CtorInitKind::Base {
                    "CtorInit/Base.target"
                } else {
                    "CtorInit/VirtualBase.target"
                };
                match TypeId::try_new(target).filter(|_| target as usize <= ast.types.len()) {
                    Some(t) => self.w.write_type(&mut s, QualType::unqual(t)),
                    None => {
                        s.digest(&Digest([0; 32])).indeterminate(Cause::Unaccounted(what));
                    }
                }
            }
            CtorInitKind::Field | CtorInitKind::IndirectField => {
                let (want, what) = if kind == CtorInitKind::Field {
                    (DeclKind::Field, "CtorInit/Field.target")
                } else {
                    (DeclKind::IndirectField, "CtorInit/IndirectField.target")
                };
                match DeclId::try_new(target).filter(|_| target as usize <= ast.decls.len()) {
                    Some(f) if ast.decls.get(f).kind() == want => self.write_tree_ref(&mut s, f),
                    Some(_) | None => {
                        s.uv(REF_NONE).indeterminate(Cause::Unaccounted(what));
                    }
                }
            }
            CtorInitKind::Delegating => {
                if target != 0 {
                    s.indeterminate(Cause::Unaccounted("CtorInit/target"));
                }
            }
        }
        let shallow = self.finish_shallow(Owner::CtorInit(loc), s);
        let init_node = self.run_tasks(BuildTask::Expr {
            e: init,
            keep_paren: reads_paren(ast, init),
            decayed: false,
        });
        let init_macro = init_node.extent.is_some_and(|e| e.macro_expanded);
        let extent = self.ext.ctor_init_extent(loc, init_node.bounds, init_macro);
        self.note_extent(Owner::CtorInit(loc), extent);
        let written_flag = if extent.is_some() { NodeFlags::WRITTEN } else { 0 };
        finalize_tree_node(shallow, NodeFlags(written_flag), extent, None, vec![init_node])
    }

    // -----------------------------------------------------------------------
    // Declarations (exhaustive over all DeclKind variants)

    #[allow(clippy::too_many_lines, reason = "exhaustive attribution of DeclKind rows")]
    #[allow(
        clippy::many_single_char_names,
        reason = "AST id/node/stream shorthands matching decl.rs"
    )]
    fn expand_decl(
        &mut self,
        d: DeclId,
        e: DeclId,
        is_root: bool,
        use_own: bool,
        tasks: &mut Vec<BuildTask>,
    ) {
        self.assert_no_pending_facts("a declaration's node");
        let call_owner = self.w.unit.local.call_owner.replace(d);
        let ast = self.w.ast;
        let n = ast.decls.get(d);
        let kind = n.kind();
        let written = !n.has(DeclFlags::IMPLICIT);
        let flags = NodeFlags(if written { NodeFlags::WRITTEN } else { 0 });

        let mut s = Stream::new();
        s.uv(DOMAIN_DECL);

        // Local declaration inside a statement/function carries its own place
        // tag so renaming/moving a local declaration changes its own node's
        // shallow digest cleanly (and references use the same LocalPlace).
        if !is_root {
            let role_local = match info(kind).role {
                Role::Local => true,
                Role::Entity(_) => {
                    (kind == DeclKind::Var || kind == DeclKind::Binding)
                        && self.w.is_local(d)
                        && !self.w.is_local_extern(d)
                }
                Role::Nothing
                | Role::Transparent
                | Role::Root
                | Role::Content(_)
                | Role::InParent
                | Role::Unsupported(_) => false,
            };
            if role_local {
                let first = ast.first(d);
                let canon = self.param_canonical.get(&first).copied().unwrap_or(first);
                let slot = self.local_slots.get(&canon).copied();
                let place = self.ext.local_place(canon, slot, self.place_map);
                write_local_place(&mut s, place);
            } else if !self.w.is_local(d) || self.w.is_local_extern(d) {
                // Block-scope `extern` variable or function declaration: ref to its unit.
                self.write_tree_ref(&mut s, d);
            }
        }

        // Common `DeclNode` rows (§5.3).
        let row = decl_kind::row(&kind);
        s.tag(row);
        if row.decision == Decision::Unsupported {
            s.indeterminate(Cause::Unsupported("DeclKind"));
        }
        let redecls = self.w.redecls(e);
        if redecls.len() > crate::units::REDECL_LIMIT {
            s.indeterminate(Cause::Unaccounted("redecls/limit"));
        }
        for &x in &redecls {
            if let Some(c) = crate::units::invalid_cause(ast, x) {
                s.indeterminate(c);
            }
            if crate::units::failed_substitution(ast, x) == crate::units::FailedSubst::DepthLimit {
                s.indeterminate(Cause::Unaccounted("decl/subst-failed-depth"));
            }
        }
        let implicit_all = redecls.iter().all(|&x| ast.decls.get(x).has(DeclFlags::IMPLICIT));
        s.flags(FlagWord::new().bit(implicit_all).bit(n.has(DeclFlags::INJECTED)));
        self.write_decl_misc(&mut s, d, e, &redecls);

        let function = info(kind).function || kind == DeclKind::CXXDeductionGuide;
        let ty = if ast.decls.var(d).is_some() {
            crate::decl_func::var_type(self.w, d, e)
        } else {
            n.ty()
        };
        let definition_class = crate::demand::definition_class(self.w, e);
        // A definition-class declaration's definition (body, initialiser,
        // constructor initialisers, contracts, enumerators) is in its
        // `definition` tree, not here (`NodeFlags::PARTIAL`).
        let saved_omitted = std::mem::replace(&mut self.omitted, definition_class);
        let moved = (function || ast.decls.var(d).is_some())
            && definition_class
            && crate::demand::pattern_holds_placeholder(self.w, e);
        let ty = if moved { None } else { ty };
        match ty {
            Some(q) => {
                s.opt(true);
                let t = self.w.type_digest(q, function);
                if kind == DeclKind::ParmVar
                    && ast.decls.param(d).is_some_and(|p| p.original_ty.is_some())
                {
                    s.digest(&t.digest).absorb(t.cause);
                } else {
                    self.w.absorb_type(&mut s, t, q, function.then_some(d));
                }
            }
            None => {
                s.opt(false);
            }
        }
        if function {
            self.write_own_exception_spec(&mut s, d);
        }
        crate::own_spelling::explicit_specialisation(self.w, &mut s, d);
        crate::own_spelling::out_of_line_member(self.w, &mut s, d);
        // Rule 13 (WP-122; WP-185 FR3): the non-defining redeclarations of a
        // templated entity whose written spellings differ from `d`'s. The
        // shared reader, called with the flat walk's `(d, e)` (`decl_node`):
        // its guards read the same state here (`unit_level`: the builder
        // writes no key or type digest around a node; numbering mode: off,
        // locals are numbered before the tree is built; a template's
        // pattern: returns, the template's node reads it; `templated_at`:
        // the holder is the entity, as `units::write` sets it). Its causes
        // are absorbed into `s`; its `Redecl` fact lands in this node, the
        // signature's (the eager children run in their own fact frames).
        crate::own_spelling::redecl_spellings(self.w, &mut s, d, e);

        // WA4: when entering a named local class or enumeration, push it onto
        // `local.scopes` (matching `local::local_type`) so `__func__`,
        // `__PRETTY_FUNCTION__`, and `__builtin_FUNCTION()` inside its members
        // and constructor initialisers record its name.
        let mut pop_local_scope: Option<u32> = None;
        if matches!(kind, DeclKind::CXXRecord | DeclKind::Enum)
            && self.w.is_local(d)
            && crate::local::is_named_local(self.w, ast.first(d))
        {
            self.w.unit.local.scopes.push(ast.first(d));
            pop_local_scope = Some(std::mem::replace(&mut self.w.in_constant, 0));
        }

        // Kind-specific payload: non-child fields into `s`, child AST nodes
        // into `children`.
        let mut children: Vec<BuildTask> = Vec::new();
        self.expand_decl_data(&mut s, d, e, kind, definition_class, &mut children);

        // `ColdDeclData` rows: non-child rows into `s`, expression/decl child
        // rows into `children`.
        self.expand_decl_cold(&mut s, d, e, definition_class, &mut children);

        // Attributes (WA5: a parameter of a block-scope function declaration
        // carries its own attributes via `attrs::own_attrs`, since
        // `param_attrs` leaves block-scope declarations out of the entity).
        let is_block_scope_param = kind == DeclKind::ParmVar
            && ast.decls.get(d).ctx().is_some_and(|f| self.w.is_local_extern(f));
        if is_block_scope_param {
            crate::attrs::own_attrs(self.w, &mut s, d);
        } else {
            crate::attrs::decl_attrs(self.w, &mut s, d);
        }

        // Template maps (resolving default template argument from any later
        // redeclaration via `default_giver`, and attaching `trailing_requires`
        // as a child `Expr` node rather than flattening it into `s`).
        let default_src = self.template_default_src.get(&d).copied().unwrap_or(d);
        if let Some(trailing_req) = crate::templ::decl_maps_for_tree(self.w, &mut s, d, default_src)
        {
            children.push(BuildTask::Expr {
                e: trailing_req,
                keep_paren: reads_paren(ast, trailing_req),
                decayed: false,
            });
        }
        crate::other::module_rows(self.w, &mut s, d);
        if is_root {
            crate::enclosing::write(self.w, &mut s, e);
        }

        let shallow = self.finish_shallow(Owner::Decl(d, use_own), s);
        let child_count = children.len();
        let omitted = std::mem::replace(&mut self.omitted, saved_omitted);
        let flags = if omitted { NodeFlags(flags.0 | NodeFlags::PARTIAL) } else { flags };
        tasks.push(BuildTask::FinishDecl {
            d,
            shallow,
            flags,
            use_own,
            child_count,
            call_owner,
            pop_local_scope,
        });
        for c in children.into_iter().rev() {
            tasks.push(c);
        }
    }

    fn write_decl_misc(&mut self, s: &mut Stream, d: DeclId, e: DeclId, redecls: &[DeclId]) {
        let ast = self.w.ast;
        let misc = ast.decls.get(d).misc();
        for &x in redecls {
            let bits = ast.decls.get(x).misc().bits();
            if (bits >> 2) & 0b11 == 0b11 {
                s.indeterminate(Cause::Unaccounted("DeclMisc/0-friend"));
            }
            if (bits >> 6) & 0b11 == 0b11 {
                s.indeterminate(Cause::Unaccounted("DeclMisc/0-expl-inst-dump-kind"));
            }
        }
        let of_written_template = ast.spec_info(e).is_some_and(|(_, i)| {
            let t = self.w.representative(self.w.entity(i.template));
            ast.decls.get(t).misc().friend() != FriendKind::Undeclared
        });
        let undeclared = !of_written_template
            && redecls.iter().all(|&x| ast.decls.get(x).misc().friend() == FriendKind::Undeclared);
        let friend = if undeclared { FriendKind::Undeclared } else { FriendKind::None };
        let local_extern = redecls.iter().all(|&x| self.w.is_local_extern(x));
        let definition = !crate::demand::definition_class(self.w, e)
            && crate::units::defining_decl(self.w, e).is_some();
        s.tag(access::row(&misc.access()));
        s.tag(friend_kind::row(&friend));
        s.flags(FlagWord::new().bit(local_extern).bit(misc.name_independent()).bit(definition));
    }

    fn write_own_exception_spec(&mut self, s: &mut Stream, d: DeclId) {
        let ast = self.w.ast;
        let local = self.w.is_local(d);
        if !local && crate::demand::deferrable(self.w, d) {
            s.opt(false);
            return;
        }
        match self.w.own_proto(d) {
            Some(p) => {
                s.opt(true);
                let exc = ast.types.exc_spec(&p);
                let deferred = matches!(exc, ExcSpec::Deferred(_));
                self.w.write_exc_spec(s, exc, !local);
                if local && deferred {
                    s.indeterminate(crate::local::DEFERRED_EXCEPTION_SPEC);
                }
            }
            None => {
                s.opt(false);
            }
        }
    }

    #[allow(clippy::too_many_lines, clippy::match_same_arms, reason = "exhaustive over DeclKind")]
    fn expand_decl_data(
        &mut self,
        s: &mut Stream,
        d: DeclId,
        e: DeclId,
        kind: DeclKind,
        definition_class: bool,
        children: &mut Vec<BuildTask>,
    ) {
        let ast = self.w.ast;
        match kind {
            DeclKind::Function
            | DeclKind::CXXMethod
            | DeclKind::CXXConstructor
            | DeclKind::CXXDestructor
            | DeclKind::CXXConversion
            | DeclKind::CXXDeductionGuide => {
                let Some(&FunctionData { redecl: _, params, body, spec, templ }) =
                    ast.decls.function(d)
                else {
                    s.uv(0).indeterminate(Cause::Unaccounted("DeclNode/data"));
                    return;
                };
                let param_ids: Vec<DeclId> = ast.lists.iter::<DeclId>(params).collect();
                self.alias_function_params(e, &param_ids);
                children.push(self.push_param_list_task(d, &param_ids));
                if definition_class {
                    s.opt(false);
                } else {
                    s.opt(body.is_some());
                    if let Some(b) = body {
                        children.push(BuildTask::Stmt(b));
                    }
                }
                self.write_fn_spec(s, e, spec, definition_class);
                crate::templ::templ_link(self.w, s, d, templ);
                self.write_linkage(s, e);
            }
            DeclKind::Var
            | DeclKind::VarTemplateSpecialization
            | DeclKind::VarTemplatePartialSpecialization => {
                let Some(&var) = ast.decls.var(d) else {
                    s.uv(0).indeterminate(Cause::Unaccounted("DeclNode/data"));
                    return;
                };
                let (init, style) = self.var_init_and_style(e, &var);
                if definition_class {
                    s.opt(false);
                } else {
                    s.opt(init.is_some());
                    if let Some(x) = init {
                        children.push(BuildTask::Expr {
                            e: x,
                            keep_paren: reads_paren(ast, x),
                            decayed: false,
                        });
                    }
                }
                let spec = if var.spec.storage() == VarStorage::None
                    && ast.decls.is_single_line_linkage(d)
                {
                    var.spec.with_storage(VarStorage::Extern)
                } else {
                    var.spec
                };
                self.write_var_spec(s, e, spec, style, definition_class);
                if crate::decl_func::var_eval(self.w, d).state() == VarEvalState::Evaluating {
                    s.indeterminate(Cause::Unaccounted("VarEvalState/Evaluating"));
                }
                if kind == DeclKind::Var && self.w.is_local(d) && !self.w.is_local_extern(d) {
                    match crate::decl_func::var_eval(self.w, d).state() {
                        VarEvalState::Value(eval) => {
                            s.opt(true);
                            crate::value::value(self.w, s, eval);
                        }
                        VarEvalState::NotConstant
                        | VarEvalState::NotEvaluated
                        | VarEvalState::Evaluating => {
                            s.opt(false);
                        }
                    }
                }
                crate::templ::templ_link(self.w, s, d, var.templ);
                self.write_linkage(s, e);
            }
            DeclKind::ParmVar => {
                let Some(data) = ast.decls.param(d) else {
                    s.uv(0).indeterminate(Cause::Unaccounted("DeclNode/data"));
                    return;
                };
                let ParamData { default_arg: _, original_ty, index: _, flags } = *data;
                let known = ParamData::EXPLICIT_OBJECT
                    | ParamData::PACK
                    | ParamData::DEFAULT_ARG_PENDING
                    | ParamData::STATIC_ARRAY
                    | ParamData::SCOPE_DEPTH_MASK;
                if flags & !known != 0 {
                    s.indeterminate(Cause::Unaccounted("ParamData/flags"));
                }
                // WA5 / block-scope own defaults: for a parameter of a
                // block-scope function declaration, read its own `default_arg`
                // directly (matching `local::block_defaults`), since
                // `written_default` leaves block-scope declarations out.
                let is_block_scope_param =
                    ast.decls.get(d).ctx().is_some_and(|f| self.w.is_local_extern(f));
                let default = if is_block_scope_param {
                    data.default_arg
                } else {
                    let (instantiated, def) = crate::decl_func::written_default(self.w, d);
                    if !instantiated && def.is_none() && flags & ParamData::DEFAULT_ARG_PENDING != 0
                    {
                        s.indeterminate(Cause::Unaccounted("ParamData/flags-default-arg-pending"));
                    }
                    def
                };
                s.opt(default.is_some());
                if let Some(x) = default {
                    children.push(BuildTask::Expr {
                        e: x,
                        keep_paren: reads_paren(ast, x),
                        decayed: false,
                    });
                }
                self.w.write_type_opt(s, original_ty);
                s.flags(
                    FlagWord::new()
                        .bit(flags & ParamData::EXPLICIT_OBJECT != 0)
                        .bit(flags & ParamData::PACK != 0)
                        .bit(flags & ParamData::STATIC_ARRAY != 0),
                );
                s.uv(u64::from(data.scope_depth()));
            }
            DeclKind::ClassTemplate
            | DeclKind::FunctionTemplate
            | DeclKind::VarTemplate
            | DeclKind::TypeAliasTemplate
            | DeclKind::Concept => {
                if let Some(info) = ast.template_info(d) {
                    let plist = ast.templates.param_list(info.params);
                    s.uv(u64::from(plist.depth));
                    let tparams: Vec<DeclId> = ast.lists.iter::<DeclId>(plist.params).collect();
                    let others: Vec<Vec<DeclId>> = self
                        .w
                        .redecls(d)
                        .into_iter()
                        .filter(|&t| t != d)
                        .filter_map(|t| ast.template_info(t).map(|x| x.params))
                        .map(|o: TemplateParamListId| {
                            ast.lists.iter::<DeclId>(ast.templates.param_list(o).params).collect()
                        })
                        .collect();
                    s.count(tparams.len());
                    for (i, tp) in tparams.into_iter().enumerate() {
                        let giver = crate::templ::default_giver(self.w, tp, i, &others);
                        if giver != tp {
                            self.template_default_src.insert(tp, giver);
                        }
                        let first = ast.first(tp);
                        children.push(BuildTask::Decl {
                            d: tp,
                            e: first,
                            is_root: false,
                            use_own: false,
                        });
                    }
                    s.opt(plist.requires.is_some());
                    if let Some(rc) = plist.requires {
                        children.push(BuildTask::Expr {
                            e: rc,
                            keep_paren: reads_paren(ast, rc),
                            decayed: false,
                        });
                    }
                    s.opt(info.pattern.is_some());
                    if let Some(pat) = info.pattern {
                        let pat_e = self.w.entity(pat);
                        let pat_read = crate::units::defining_decl(self.w, pat).unwrap_or(pat);
                        children.push(BuildTask::Decl {
                            d: pat_read,
                            e: pat_e,
                            is_root: false,
                            use_own: false,
                        });
                    }
                    // WA3: concept constraint expression (previously omitted!).
                    s.opt(info.constraint.is_some());
                    if let Some(c) = info.constraint {
                        children.push(BuildTask::Expr {
                            e: c,
                            keep_paren: reads_paren(ast, c),
                            decayed: false,
                        });
                    }
                } else {
                    crate::templ::template_info(self.w, s, d);
                }
            }
            DeclKind::TemplateTypeParm
            | DeclKind::NonTypeTemplateParm
            | DeclKind::TemplateTemplateParm => {
                crate::templ::template_parm_info(self.w, s, d);
            }
            DeclKind::CXXRecord
            | DeclKind::ClassTemplateSpecialization
            | DeclKind::ClassTemplatePartialSpecialization => {
                if self.w.is_local(d) {
                    self.expand_local_record(s, d, children);
                } else {
                    crate::decl_class::record_data(self.w, s, d);
                    // The members are entities of their own: none of their
                    // source is below this node (`NodeFlags::PARTIAL`, §15.5
                    // rule b; a class template's pattern is not the root).
                    self.omitted = true;
                }
            }
            DeclKind::Field => {
                let Some(f) = ast.decls.field(d) else {
                    s.uv(0).indeterminate(Cause::Unaccounted("FieldData/missing"));
                    return;
                };
                let style = f.init_style();
                let FieldData { bit_width, init, flags } = *f;
                s.opt(bit_width.is_some());
                if let Some(bw) = bit_width {
                    children.push(BuildTask::Expr {
                        e: bw,
                        keep_paren: reads_paren(ast, bw),
                        decayed: false,
                    });
                }
                let write_init = !crate::decl_class::instantiated_field(self.w, d);
                if init.is_some() && !write_init {
                    self.omitted = true;
                }
                let init = init.filter(|_| write_init);
                s.opt(init.is_some());
                if let Some(x) = init {
                    children.push(BuildTask::Expr {
                        e: x,
                        keep_paren: reads_paren(ast, x),
                        decayed: false,
                    });
                }
                s.flags(
                    FlagWord::new()
                        .bit(flags & FieldData::MUTABLE != 0)
                        .bit(flags & FieldData::NO_UNIQUE_ADDRESS != 0),
                );
                s.tag(init_style::row(&style));
            }
            DeclKind::IndirectField => {
                let chain: Vec<DeclId> =
                    ast.lists.iter::<DeclId>(ast.indirect_field_chain(d)).collect();
                self.write_tree_refs(s, &chain);
            }
            DeclKind::Typedef | DeclKind::TypeAlias => {
                let Some(&TypedefData { redecl: _, underlying, templ }) = ast.decls.typedef(d)
                else {
                    s.uv(0).indeterminate(Cause::Unaccounted("TypedefData/missing"));
                    return;
                };
                self.w.write_type(s, underlying);
                if crate::types::alignment_by_declaration(ast, d) {
                    s.indeterminate(crate::types::ALIGNMENT_BY_DECLARATION);
                }
                crate::templ::templ_link(self.w, s, d, templ);
            }
            DeclKind::Enum => {
                let Some(&EnumData {
                    redecl: _,
                    members: _,
                    int_type,
                    promotion_type,
                    flags,
                    templ,
                }) = ast.decls.enumeration(d)
                else {
                    s.uv(0).indeterminate(Cause::Unaccounted("EnumData/missing"));
                    return;
                };
                if definition_class {
                    s.count(0).opt(false).opt(false);
                    s.flags(
                        FlagWord::new().bit(flags & EnumData::SCOPED != 0).bit(false).bit(false),
                    );
                    crate::templ::templ_link(self.w, s, d, templ);
                } else {
                    crate::decl_class::enum_data(self.w, s, d);
                    let _ = (int_type, promotion_type);
                }
                // The enumerators (and their initialisers) are not children
                // of this node (`NodeFlags::PARTIAL`, §15.5 rule b). Mutant
                // RBE (this line removed) is equivalent only while rule (d)
                // stands; when D17/KR13 removes (d), rule (b) is live and RBE
                // must be killed (WP-185 re-check g, N-G3).
                self.omitted = true;
            }
            DeclKind::EnumConstant => {
                let Some(&EnumeratorData { value, init }) = ast.decls.enumerator(d) else {
                    s.uv(0).indeterminate(Cause::Unaccounted("EnumeratorData/missing"));
                    return;
                };
                s.opt(value.is_some());
                if let Some(v) = value {
                    crate::value::value(self.w, s, v);
                }
                s.opt(init.is_some());
                if let Some(x) = init {
                    children.push(BuildTask::Expr {
                        e: x,
                        keep_paren: reads_paren(ast, x),
                        decayed: false,
                    });
                }
            }
            DeclKind::NamespaceAlias | DeclKind::UsingDirective | DeclKind::UsingEnum => {
                match ast.using_target(d) {
                    Some(t) => {
                        if kind == DeclKind::UsingEnum {
                            self.write_tree_ref(s, t);
                        } else {
                            self.w.write_ns_whole(s, d, ast.resolve_alias(t));
                        }
                    }
                    None => {
                        s.uv(REF_NONE).indeterminate(Cause::Unaccounted("DeclNode/data-target"));
                    }
                }
                if kind == DeclKind::UsingEnum {
                    crate::own_spelling::using_enum(self.w, s, d);
                }
            }
            DeclKind::FileScopeAsm => match ast.file_scope_asm_string(d) {
                Some(x) => {
                    children.push(BuildTask::Expr {
                        e: x,
                        keep_paren: reads_paren(ast, x),
                        decayed: false,
                    });
                }
                None => {
                    s.uv(0).indeterminate(Cause::Unaccounted("DeclNode/FileScopeAsm.data"));
                }
            },
            DeclKind::Using
            | DeclKind::UnresolvedUsingValue
            | DeclKind::UnresolvedUsingTypename => {
                crate::own_spelling::using_qualifier(self.w, s, d);
            }
            DeclKind::UsingShadow | DeclKind::ConstructorUsingShadow => {}
            DeclKind::Friend => {
                let target = slip_kiln::written::friend_target(ast, d);
                s.tag(friend_target::row(&target));
                match target {
                    FriendTarget::Decl(x) => self.write_tree_ref(s, x),
                    FriendTarget::Type { ty, owned_tag: _ } => self.w.write_type(s, ty),
                }
                crate::own_spelling::friend_name(self.w, s, d, target);
            }
            DeclKind::Namespace => {
                let mut inline = false;
                let mut found = false;
                for x in self.w.redecls(ast.first(d)) {
                    let Some(&NamespaceData { redecl: _, members: _, flags }) =
                        ast.decls.namespace(x)
                    else {
                        continue;
                    };
                    found = true;
                    inline |= flags & NamespaceData::INLINE != 0;
                }
                if !found {
                    s.indeterminate(Cause::Unaccounted("NamespaceData/missing"));
                }
                s.flags(FlagWord::new().bit(inline));
            }
            DeclKind::StaticAssert | DeclKind::ConstevalBlock => {
                let Some(&StaticAssertData { cond, message }) = ast.decls.static_assert(d) else {
                    s.uv(0).indeterminate(Cause::Unaccounted("StaticAssertData/missing"));
                    return;
                };
                // Condition is evaluated by value (digest §9).
                self.w.by_value += 1;
                let cond_node = self.run_tasks(BuildTask::Expr {
                    e: cond,
                    keep_paren: reads_paren(ast, cond),
                    decayed: false,
                });
                self.w.by_value -= 1;
                children.push(BuildTask::PushLeaf(cond_node));
                s.opt(message.is_some());
                if let Some(m) = message {
                    children.push(BuildTask::Expr {
                        e: m,
                        keep_paren: reads_paren(ast, m),
                        decayed: false,
                    });
                }
            }
            DeclKind::LifetimeExtendedTemporary => {
                let Some(&LetData { extending, mangling_index, value: _ }) =
                    ast.decls.lifetime_extended(d)
                else {
                    s.uv(0).indeterminate(Cause::Unaccounted("DeclNode/data"));
                    return;
                };
                self.write_tree_ref(s, extending);
                s.uv(u64::from(mangling_index));
            }
            DeclKind::TemplateParamObject => crate::templ::param_object(self.w, s, d),
            DeclKind::BuiltinTemplate
            | DeclKind::TranslationUnit
            | DeclKind::LinkageSpec
            | DeclKind::Export
            | DeclKind::RequiresExprBody
            | DeclKind::Binding
            | DeclKind::Label
            | DeclKind::ContractResultName
            | DeclKind::AccessSpec
            | DeclKind::Empty
            | DeclKind::UnresolvedUsingIfExists => {}
            DeclKind::UsingPack
            | DeclKind::FriendTemplate
            | DeclKind::ImplicitParam
            | DeclKind::ImplicitConceptSpecialization => {}
        }
    }

    fn expand_local_record(&mut self, s: &mut Stream, d: DeclId, children: &mut Vec<BuildTask>) {
        let ast = self.w.ast;
        let Some(&RecordData { redecl: _, members: _, bases: _, defn, templ, lambda, tag }) =
            ast.decls.record(d)
        else {
            s.uv(0).indeterminate(Cause::Unaccounted("RecordData/missing"));
            return;
        };
        // Write bases, definition bits, template link, lambda metadata, tag
        // into shallow, and add local member declarations as tree children so
        // edits inside a local class / lambda body locate cleanly!
        let default_access = match tag {
            TagKind::Class => Access::Private,
            TagKind::Struct | TagKind::Union => Access::Public,
        };
        let base_list: Vec<BaseSpec> = ast.decls.bases(d, &ast.lists).copied().collect();
        s.count(base_list.len());
        for BaseSpec { ty, loc: _, is_virtual, access: written, pack_expansion } in base_list {
            self.w.write_type(s, ty);
            s.bool(is_virtual);
            let effective = match written {
                Access::None => default_access,
                a @ (Access::Public | Access::Protected | Access::Private) => a,
            };
            s.tag(access::row(&effective));
            s.bool(pack_expansion);
        }
        write_definition_bits(s, defn);
        crate::templ::templ_link(self.w, s, d, templ);
        s.opt(lambda.is_some());
        let call_op_entity = lambda.and_then(|l| self.expand_lambda_meta(s, l, children));
        s.tag(tag_kind::row(&tag));

        // Walk local members as children (call operator of a lambda, methods,
        // fields of a local struct).
        let class = self.w.entity(d);
        let mut seen = HashSet::new();
        for m in ast.members(d) {
            if ast.decls.get(m).ctx().map(|c| self.w.entity(c)) != Some(class) {
                continue;
            }
            let me = self.w.entity(m);
            if !seen.insert(me) {
                continue;
            }
            let mk = ast.decls.get(me).kind();
            if ast.decls.record(me).is_some_and(|r| r.lambda.is_some()) {
                continue;
            }
            if crate::units::hidden_shadow(self.w, me) {
                continue;
            }
            if self.w.chain(me).iter().all(|&x| crate::units::in_failed_substitution(ast, x)) {
                continue;
            }
            let written_by_other = mk == DeclKind::UsingShadow
                || mk == DeclKind::ConstructorUsingShadow
                || mk == DeclKind::IndirectField;
            // WA2: always include a lambda's call operator (or its template for
            // a generic lambda) even when Kiln marks it `IMPLICIT`.
            let is_call_op = Some(me) == call_op_entity;
            if !written_by_other
                && !is_call_op
                && self.w.redecls(me).iter().all(|&x| ast.decls.get(x).has(DeclFlags::IMPLICIT))
            {
                continue;
            }
            let read_m = crate::local::stream_source(self.w, me);
            children.push(BuildTask::Decl { d: read_m, e: me, is_root: false, use_own: false });
        }
        if let Some(te) = call_op_entity
            && seen.insert(te)
        {
            let read_m = crate::local::stream_source(self.w, te);
            children.push(BuildTask::Decl { d: read_m, e: te, is_root: false, use_own: false });
        }
    }

    fn expand_lambda_meta(
        &mut self,
        s: &mut Stream,
        l: LambdaId,
        children: &mut Vec<BuildTask>,
    ) -> Option<DeclId> {
        let ast = self.w.ast;
        if l.index() as usize > ast.exprs.lambdas.len() {
            s.uv(0).indeterminate(Cause::Unaccounted("LambdaData/missing"));
            return None;
        }
        let LambdaData {
            closure: _,
            call_op,
            default,
            default_loc: _,
            ref captures,
            inits,
            body: _,
            lbracket: _,
            rbracket: _,
            explicit_params: _,
            explicit_result,
            mutable,
            mangling,
        } = *ast.exprs.lambdas.get(l);
        let call_op_entity = call_op.map(|op| {
            let top = ast.described_template(op).unwrap_or(op);
            self.w.entity(top)
        });
        s.tag(capture_default::row(&default));
        s.count(captures.len());
        for c in captures {
            let LambdaCapture { kind, var, field, loc: _, ellipsis, implicit, init } = *c;
            s.tag(capture_kind::row(&kind));
            self.write_tree_ref_opt(s, var);
            self.write_tree_ref_opt(s, field);
            s.flags(FlagWord::new().bit(ellipsis.is_valid()).bit(implicit).bit(init));
        }
        s.opt(inits.is_some());
        if let Some(list) = inits {
            let es: Vec<ExprId> = ast.lists.iter::<ExprId>(list).collect();
            s.count(es.len());
            for init_e in es {
                children.push(BuildTask::Expr {
                    e: init_e,
                    keep_paren: reads_paren(ast, init_e),
                    decayed: false,
                });
            }
        }
        s.flags(FlagWord::new().bit(explicit_result).bit(mutable));
        let LambdaMangling { number, context } = mangling;
        s.uv(u64::from(number));
        self.write_tree_ref_opt(s, context);
        call_op_entity
    }

    #[allow(clippy::too_many_lines, reason = "exhaustive ColdDeclData attribution")]
    fn expand_decl_cold(
        &mut self,
        s: &mut Stream,
        d: DeclId,
        e: DeclId,
        definition_class: bool,
        children: &mut Vec<BuildTask>,
    ) {
        let ast = self.w.ast;
        let cold = &ast.decls.cold;
        let mut chain = self.w.redecls(ast.first(d));
        chain.reverse();

        // `lexical_ctx`: written on every declaration node, as the flat
        // stream writes it in every declaration's stream (`decl_stream` ->
        // `decl_scope::cold`), so changes to an entity's lexical contexts
        // (friends, out-of-line namespace, block-scope redeclarations) are
        // attributed to `t`. A function template's friend redeclaration is
        // in its pattern's chain, not the template's (WP-185 FR2).
        crate::decl_scope::lexical(self.w, s, d);

        // delete_message, explicit_expr: child?.
        let del_msg = chain.iter().find_map(|&x| cold.delete_message.get(x).copied());
        s.opt(del_msg.is_some());
        if let Some(x) = del_msg {
            children.push(BuildTask::Expr {
                e: x,
                keep_paren: reads_paren(ast, x),
                decayed: false,
            });
        }
        let expl_expr = chain.iter().find_map(|&x| cold.explicit_expr.get(x).copied());
        s.opt(expl_expr.is_some());
        if let Some(x) = expl_expr {
            children.push(BuildTask::Expr {
                e: x,
                keep_paren: reads_paren(ast, x),
                decayed: false,
            });
        }
        // ctor_inits: synthetic CtorInitList when non-empty and not definition_class.
        if definition_class {
            s.opt(false);
        } else {
            if crate::decl_class::mem_inits_outside_ast(self.w, d) {
                s.indeterminate(PATTERN_MEM_INITS);
            }
            let inits: Vec<CtorInit> = ast.ctor_inits(d).copied().collect();
            s.opt(!inits.is_empty());
            if !inits.is_empty() {
                children.push(self.push_ctor_init_list_task(&inits));
            }
        }
        // overrides: ref*sorted.
        let ov_ids: Vec<DeclId> = cold
            .overrides
            .get(ast.first(d))
            .copied()
            .map(|l| ast.lists.iter::<DeclId>(l).collect())
            .unwrap_or_default();
        self.write_tree_refs_sorted(s, &ov_ids);

        // friends & record_pack (class_definition).
        if definition_class {
            s.count(0).opt(false);
        } else {
            crate::decl_scope::class_definition(self.w, s, d);
        }
        // contracts: child*.
        if definition_class {
            s.count(0);
        } else {
            let contracts: Vec<StmtId> = ast
                .function_contracts(d)
                .map(|l| ast.lists.iter::<StmtId>(l).collect())
                .unwrap_or_default();
            s.count(contracts.len());
            for c in contracts {
                children.push(BuildTask::Stmt(c));
            }
        }
        // asm_label: string?.
        match chain.iter().find_map(|&x| cold.asm_label.get(x).copied()) {
            Some(l) => {
                s.opt(true);
                crate::value::string(self.w, s, l);
            }
            None => {
                s.opt(false);
            }
        }
        // alignment: child?.
        let align_expr = chain.iter().find_map(|&x| cold.alignment.get(x).copied());
        s.opt(align_expr.is_some());
        if let Some(x) = align_expr {
            children.push(BuildTask::Expr {
                e: x,
                keep_paren: reads_paren(ast, x),
                decayed: false,
            });
        }
        // deprecation: string?.
        match chain.iter().find_map(|&x| cold.deprecation.get(x).copied()) {
            Some(l) => {
                s.opt(true);
                crate::value::string(self.w, s, l);
            }
            None => {
                s.opt(false);
            }
        }
        // gnu_lib_twin: bool.
        s.bool(chain.iter().any(|&x| cold.gnu_lib_twin.contains(x)));

        // decomp_bindings.
        let bindings: Vec<DeclId> = cold
            .decomp_bindings
            .get(d)
            .map(|&l| ast.lists.iter::<DeclId>(l).collect())
            .unwrap_or_default();
        s.count(bindings.len());
        let local = self.w.is_local(d);
        for b in bindings {
            if local {
                let first = ast.first(b);
                children.push(BuildTask::Decl { d: b, e: first, is_root: false, use_own: false });
            } else {
                self.w.write_key(s, b);
            }
        }
        // binding_expr: child?.
        let b_expr = cold.binding_expr.get(d).copied();
        s.opt(b_expr.is_some());
        if let Some(x) = b_expr {
            children.push(BuildTask::Expr {
                e: x,
                keep_paren: reads_paren(ast, x),
                decayed: false,
            });
        }
        // binding_var: decl?.
        match cold.binding_var.get(d).copied() {
            Some(v) => {
                s.opt(true);
                let first = ast.first(v);
                children.push(BuildTask::Decl { d: v, e: first, is_root: false, use_own: false });
            }
            None => {
                s.opt(false);
            }
        }
        // ctor_shadow_nominated, hidden_shadow: ref.
        self.write_tree_ref_opt(s, cold.ctor_shadow_nominated.get(d).copied());
        self.write_tree_ref_opt(s, cold.hidden_shadow.get(d).copied());
        if cold.compound_literal.contains(d) {
            s.indeterminate(Cause::Unsupported("ColdDeclData/compound_literal"));
        }
        // init_fp: record FpOverride?.
        let fp = if ast.decls.param(d).is_some() {
            let func = ast.decls.get(d).ctx().filter(|&f| ast.decls.function(f).is_some());
            if func.is_some_and(|f| crate::templ::instantiated_declaration(self.w, f)) {
                None
            } else {
                let o = ast.default_arg_fp(d);
                (o != FpOverride::NONE).then_some(o)
            }
        } else {
            let o = ast.init_fp(d);
            (o != FpOverride::NONE).then_some(o)
        };
        match fp {
            Some(o) => {
                s.opt(true);
                crate::fp::fp_override(s, o);
            }
            None => {
                s.opt(false);
            }
        }
        let _ = e;
    }

    fn var_init_and_style(&self, e: DeclId, var: &VarData) -> (Option<ExprId>, InitStyle) {
        let ast = self.w.ast;
        let mut chain = self.w.redecls(e);
        chain.reverse();
        let mut holders = chain
            .into_iter()
            .filter(|&x| !self.w.is_local_extern(x))
            .filter(|&x| ast.decls.var(x).is_some_and(|v| v.init.is_some()));
        if let Some(h) = holders.next()
            && holders.next().is_none()
        {
            ast.decls
                .var(h)
                .map_or((var.init, var.spec.init_style()), |v| (v.init, v.spec.init_style()))
        } else {
            (var.init, var.spec.init_style())
        }
    }

    fn write_fn_spec(&mut self, s: &mut Stream, e: DeclId, spec: FnSpec, definition_class: bool) {
        let ast = self.w.ast;
        let mut specs: Vec<FnSpec> = self
            .w
            .redecls(e)
            .iter()
            .filter_map(|&x| ast.decls.function(x).map(|f| f.spec))
            .collect();
        specs.push(spec);
        let any = |f: fn(FnSpec) -> bool| specs.iter().any(|&x| f(x));
        let inline = any(FnSpec::is_inline);
        let implicit_inline = !inline && any(FnSpec::implicit_inline) && !definition_class;
        let any_constexpr = specs.iter().any(|x| x.constexpr_kind() == ConstexprKind::Constexpr);
        let any_consteval = specs.iter().any(|x| x.constexpr_kind() == ConstexprKind::Consteval);
        let constexpr = if any_consteval {
            ConstexprKind::Consteval
        } else if any_constexpr {
            ConstexprKind::Constexpr
        } else {
            ConstexprKind::None
        };
        let storage = match spec.storage() {
            FnStorage::Static => FnStorage::Static,
            FnStorage::None | FnStorage::Extern => {
                let any_extern = specs.iter().any(|x| x.storage() == FnStorage::Extern);
                if any_extern && (inline || (!definition_class && any(FnSpec::implicit_inline))) {
                    FnStorage::Extern
                } else {
                    FnStorage::None
                }
            }
        };
        s.tag(fn_storage::row(&storage));
        let from_body = |v: bool| v && !definition_class;
        let return_deduced = any(FnSpec::return_deduced)
            && !(definition_class && crate::demand::pattern_holds_placeholder(self.w, e));
        s.flags(
            FlagWord::new()
                .bit(inline)
                .bit(implicit_inline)
                .bit(any(FnSpec::is_virtual))
                .bit(any(FnSpec::is_pure))
                .bit(any(FnSpec::is_deleted))
                .bit(any(FnSpec::is_explicit))
                .bit(any(FnSpec::is_trivial))
                .bit(any(FnSpec::immediate_escalating))
                .bit(from_body(any(FnSpec::has_contracts)))
                .bit(from_body(any(FnSpec::is_coroutine)))
                .bit(from_body(any(FnSpec::escalated)))
                .bit(any(FnSpec::is_variadic))
                .bit(any(FnSpec::is_final))
                .bit(any(FnSpec::has_explicit_object))
                .bit(any(FnSpec::not_selected))
                .bit(return_deduced),
        );
        s.tag(constexpr_kind::row(&constexpr));
        s.tag(defaulted::row(&spec.defaulted()));
    }

    fn write_var_spec(
        &mut self,
        s: &mut Stream,
        e: DeclId,
        spec: VarSpec,
        style: InitStyle,
        definition_class: bool,
    ) {
        let ast = self.w.ast;
        let specs: Vec<VarSpec> =
            self.w.redecls(e).iter().filter_map(|&x| ast.decls.var(x).map(|v| v.spec)).collect();
        let constexpr = specs.iter().any(|x| x.is_constexpr());
        let constinit = specs.iter().any(|x| x.is_constinit());
        let inline = specs.iter().any(|x| x.is_inline());
        let inline_implied =
            inline && specs.iter().all(|x| !x.is_inline() || x.is_inline_implied());
        s.tag(var_storage::row(&spec.storage()));
        s.tag(tls_kind::row(&spec.tls()));
        let style = if definition_class { InitStyle::C } else { style };
        s.tag(init_style::row(&style));
        s.flags(
            FlagWord::new()
                .bit(constexpr)
                .bit(constinit)
                .bit(inline && !definition_class)
                .bit(spec.is_nrvo())
                .bit(spec.is_exception_var())
                .bit(spec.is_cxx_for_range())
                .bit(inline_implied && !definition_class),
        );
    }

    fn write_linkage(&mut self, s: &mut Stream, e: DeclId) {
        match self.w.linkage_spec(e) {
            Some((_, None)) => {
                s.uv(0).indeterminate(Cause::Unaccounted("ScopeData/aux-lang"));
            }
            Some((spec, Some(lang))) => {
                let aux = self.w.ast.decls.scope(spec).map_or(0, |x| x.aux);
                if aux & !(0xff | ScopeData::LINKAGE_BRACELESS) != 0 {
                    s.indeterminate(Cause::Unaccounted("ScopeData/aux"));
                }
                s.opt(true).tag(linkage_lang::row(&lang));
            }
            None => {
                s.opt(false);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Statements (exhaustive over all 26 StmtKind variants, iterative!)

    #[allow(clippy::too_many_lines, reason = "exhaustive attribution of all 26 StmtKind variants")]
    fn expand_stmt(&mut self, st: StmtId, tasks: &mut Vec<BuildTask>) {
        self.assert_no_pending_facts("a statement's node");
        let ast = self.w.ast;
        let n = *ast.stmts.get(st);
        let kind = n.kind();
        let written = is_stmt_written(ast, st);
        let mut flag_bits = if written { NodeFlags::WRITTEN } else { 0 };
        if matches!(kind, StmtKind::CompoundStmt | StmtKind::DeclStmt) {
            flag_bits |= NodeFlags::IS_LIST;
        }
        let flags = NodeFlags(flag_bits);

        let mut s = Stream::new();
        s.uv(DOMAIN_STMT);
        s.tag(stmt_kind::row(&kind));
        let (aux, a, b) = (n.aux(), n.a(), n.b());

        let mut children: Vec<BuildTask> = Vec::new();
        let mut group_spec = GroupSpec::None;
        let push_expr = |children: &mut Vec<BuildTask>, e: ExprId| {
            children.push(BuildTask::Expr { e, keep_paren: reads_paren(ast, e), decayed: false });
        };

        match kind {
            StmtKind::CompoundStmt => {
                crate::fp::fp_override(&mut s, ast.stmts.compound_fp(st));
                let sts = stmt_list(ast, &mut s, a, Cause::Unaccounted("StmtNode/CompoundStmt.a"));
                for c in sts {
                    children.push(BuildTask::Stmt(c));
                }
            }
            StmtKind::DeclStmt => {
                let ds = decl_list_raw(ast, &mut s, a, Cause::Unaccounted("StmtNode/DeclStmt.a"));
                let use_own = ds.len() > 1;
                // A group's declarators have their `own` extents, which
                // leave the shared prefix out: its facts are folded into
                // this node (`fold_group_shallow`), from the first
                // declaration not spelled in the prefix, by Kiln's record of
                // where the prefix ends (`DeclExtent::specs_end`; WP-185 fix
                // round 6). A tag the prefix defines is spelled in it.
                if use_own {
                    let recorded = self.ext.group_first_declarator(&ds);
                    group_spec = match recorded {
                        GroupFirst::At(first_at) => GroupSpec::One(first_at),
                        GroupFirst::AllInPrefix | GroupFirst::Unrecorded => GroupSpec::All,
                    };
                    // Without a record (an instantiated group, whose
                    // declarations Kiln does not link to their pattern)
                    // every declarator is folded: fail-closed, and such
                    // declarators have no extent, so they are never holes.
                    // The shape rule this replaced (skip a `CXXRecord` or
                    // `Enum`, fix round 5) agreed with Kiln's record on every
                    // group test and corpus fixture; it is not kept (Slip
                    // does not re-derive what Kiln records).
                }
                for d in ds {
                    let first = ast.first(d);
                    children.push(BuildTask::Decl { d, e: first, is_root: false, use_own });
                }
            }
            StmtKind::ExprStmt => {
                if let Some(e) = ExprId::try_new(a) {
                    push_expr(&mut children, e);
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("StmtNode/ExprStmt.a"));
                }
            }
            StmtKind::NullStmt | StmtKind::BreakStmt | StmtKind::ContinueStmt => {}
            StmtKind::IfStmt => {
                if aux > 3 {
                    s.indeterminate(Cause::Unaccounted("StmtNode/IfStmt.aux"));
                }
                s.tag(if_kind::row(&ast.stmts.if_kind(st)));
                let &IfData { init, cond_var, cond, then, els } = ast.stmts.if_data(st);
                s.flags(
                    FlagWord::new()
                        .bit(init.is_some())
                        .bit(cond_var.is_some())
                        .bit(cond.is_some())
                        .bit(then.is_some())
                        .bit(els.is_some()),
                );
                if let Some(x) = init {
                    children.push(BuildTask::Stmt(x));
                }
                if let Some(d) = cond_var {
                    children.push(BuildTask::Decl {
                        d,
                        e: ast.first(d),
                        is_root: false,
                        use_own: false,
                    });
                }
                if let Some(e) = cond {
                    push_expr(&mut children, e);
                }
                if let Some(t) = then {
                    children.push(BuildTask::Stmt(t));
                }
                if let Some(el) = els {
                    children.push(BuildTask::Stmt(el));
                }
            }
            StmtKind::SwitchStmt => {
                let &SwitchData { init, cond_var, cond, body, cases: _ } =
                    ast.stmts.switch_data(st);
                s.flags(FlagWord::new().bit(init.is_some()).bit(cond_var.is_some()));
                if let Some(x) = init {
                    children.push(BuildTask::Stmt(x));
                }
                if let Some(d) = cond_var {
                    children.push(BuildTask::Decl {
                        d,
                        e: ast.first(d),
                        is_root: false,
                        use_own: false,
                    });
                }
                push_expr(&mut children, cond);
                children.push(BuildTask::Stmt(body));
            }
            StmtKind::CaseStmt => {
                let &CaseData { lhs, rhs, sub } = ast.stmts.case_data(st);
                s.opt(rhs.is_some());
                push_expr(&mut children, lhs);
                if let Some(r) = rhs {
                    push_expr(&mut children, r);
                }
                children.push(BuildTask::Stmt(sub));
            }
            StmtKind::DefaultStmt => {
                if let Some(sub) = StmtId::try_new(a) {
                    children.push(BuildTask::Stmt(sub));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("StmtNode/DefaultStmt.a"));
                }
            }
            StmtKind::WhileStmt | StmtKind::DoStmt | StmtKind::ForStmt => {
                let &LoopData { init, cond_var, cond, inc, body } = ast.stmts.loop_data(st);
                s.flags(
                    FlagWord::new()
                        .bit(init.is_some())
                        .bit(cond_var.is_some())
                        .bit(cond.is_some())
                        .bit(inc.is_some())
                        .bit(body.is_some()),
                );
                if let Some(x) = init {
                    children.push(BuildTask::Stmt(x));
                }
                if let Some(d) = cond_var {
                    children.push(BuildTask::Decl {
                        d,
                        e: ast.first(d),
                        is_root: false,
                        use_own: false,
                    });
                }
                if let Some(e) = cond {
                    push_expr(&mut children, e);
                }
                if let Some(e) = inc {
                    push_expr(&mut children, e);
                }
                if let Some(bd) = body {
                    children.push(BuildTask::Stmt(bd));
                }
            }
            StmtKind::ReturnStmt => {
                let expr = ExprId::try_new(a);
                s.opt(expr.is_some());
                if let Some(e) = expr {
                    push_expr(&mut children, e);
                }
                self.write_tree_ref_opt(&mut s, DeclId::try_new(b));
            }
            StmtKind::LabelStmt => {
                if let Some(d) = DeclId::try_new(a) {
                    children.push(BuildTask::Decl {
                        d,
                        e: ast.first(d),
                        is_root: false,
                        use_own: false,
                    });
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("StmtNode/LabelStmt.a"));
                }
                if let Some(sub) = StmtId::try_new(b) {
                    children.push(BuildTask::Stmt(sub));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("StmtNode/LabelStmt.b"));
                }
            }
            StmtKind::GotoStmt => {
                if let Some(d) = DeclId::try_new(a) {
                    self.write_tree_ref(&mut s, d);
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("StmtNode/GotoStmt.a"));
                }
            }
            StmtKind::IndirectGotoStmt => {
                if let Some(e) = ExprId::try_new(a) {
                    push_expr(&mut children, e);
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("StmtNode/IndirectGotoStmt.a"));
                }
            }
            StmtKind::AttributedStmt => {
                if let Some(l) = ListId::try_new(a) {
                    crate::attrs::stmt_attrs(self.w, &mut s, l);
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("StmtNode/AttributedStmt.a"));
                }
                if let Some(sub) = StmtId::try_new(b) {
                    children.push(BuildTask::Stmt(sub));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("StmtNode/AttributedStmt.b"));
                }
            }
            StmtKind::CXXForRangeStmt => {
                let anchor = self.ext.tokens_to_rel(n.loc(), n.loc()).map_or(0, |r| r.offset);
                let &RangeForData { init, range, begin, end, cond, inc, loop_var, body, colon: _ } =
                    ast.stmts.range_for_data(st);
                self.local_slots.entry(ast.first(range)).or_insert((anchor, 1));
                if let Some(bg) = begin {
                    self.local_slots.entry(ast.first(bg)).or_insert((anchor, 2));
                }
                if let Some(ed) = end {
                    self.local_slots.entry(ast.first(ed)).or_insert((anchor, 3));
                }
                s.flags(
                    FlagWord::new()
                        .bit(init.is_some())
                        .bit(begin.is_some())
                        .bit(end.is_some())
                        .bit(cond.is_some())
                        .bit(inc.is_some()),
                );
                // As the flat walk's `stmt::range_for`: `OperLookups::by_stmt`
                // (Kiln WP-3706), the definition-context operator candidates
                // of a dependent range-for, `ref*sorted?`.
                let oper_decls: Option<Vec<DeclId>> =
                    ast.templates.oper_lookups.set_of_stmt(st).map(|id| {
                        ast.templates.oper_lookups.candidates(id).iter().map(|c| c.decl).collect()
                    });
                s.opt(oper_decls.is_some());
                if let Some(decls) = oper_decls {
                    self.write_tree_refs_sorted(&mut s, &decls);
                }
                if let Some(x) = init {
                    children.push(BuildTask::Stmt(x));
                }
                children.push(BuildTask::Decl {
                    d: range,
                    e: ast.first(range),
                    is_root: false,
                    use_own: false,
                });
                if let Some(bg) = begin {
                    children.push(BuildTask::Decl {
                        d: bg,
                        e: ast.first(bg),
                        is_root: false,
                        use_own: false,
                    });
                }
                if let Some(ed) = end {
                    children.push(BuildTask::Decl {
                        d: ed,
                        e: ast.first(ed),
                        is_root: false,
                        use_own: false,
                    });
                }
                if let Some(c) = cond {
                    // Compiler-synthesised `__begin != __end`: mark non-written
                    // so it does not trigger spurious `any_unknown`.
                    let cond_node = clear_written_recursive(self.run_tasks(BuildTask::Expr {
                        e: c,
                        keep_paren: reads_paren(ast, c),
                        decayed: false,
                    }));
                    children.push(BuildTask::PushLeaf(cond_node));
                }
                if let Some(i) = inc {
                    // Compiler-synthesised `++__begin`: mark non-written.
                    let inc_node = clear_written_recursive(self.run_tasks(BuildTask::Expr {
                        e: i,
                        keep_paren: reads_paren(ast, i),
                        decayed: false,
                    }));
                    children.push(BuildTask::PushLeaf(inc_node));
                }
                children.push(BuildTask::Decl {
                    d: loop_var,
                    e: ast.first(loop_var),
                    is_root: false,
                    use_own: false,
                });
                children.push(BuildTask::Stmt(body));
            }
            StmtKind::CXXExpansionStmt => {
                if aux & !(ExpansionForm::MASK | ExpansionForm::EXPANDED) != 0 {
                    s.indeterminate(Cause::Unaccounted("StmtNode/CXXExpansionStmt.aux"));
                }
                s.tag(expansion_form::row(&ExpansionForm::from_aux(aux)));
                s.flags(FlagWord::new().bit(aux & ExpansionForm::EXPANDED != 0));
                s.uv(u64::from(b));
                let &ExpansionData {
                    init,
                    decl,
                    exprs,
                    range_init,
                    body,
                    prelude,
                    expansions,
                    colon: _,
                } = ast.stmts.expansion_data(st);
                let es = expr_list_raw(
                    ast,
                    &mut s,
                    exprs.raw(),
                    Cause::Unaccounted("ExpansionData/exprs"),
                );
                let pre = stmt_list(
                    ast,
                    &mut s,
                    prelude.raw(),
                    Cause::Unaccounted("ExpansionData/prelude"),
                );
                let exp = stmt_list(
                    ast,
                    &mut s,
                    expansions.raw(),
                    Cause::Unaccounted("ExpansionData/expansions"),
                );
                s.flags(FlagWord::new().bit(init.is_some()).bit(range_init.is_some()));
                s.count(es.len()).count(pre.len()).count(exp.len());
                if let Some(x) = init {
                    children.push(BuildTask::Stmt(x));
                }
                children.push(BuildTask::Decl {
                    d: decl,
                    e: ast.first(decl),
                    is_root: false,
                    use_own: false,
                });
                for e in es {
                    push_expr(&mut children, e);
                }
                if let Some(ri) = range_init {
                    push_expr(&mut children, ri);
                }
                children.push(BuildTask::Stmt(body));
                for p in pre {
                    children.push(BuildTask::Stmt(p));
                }
                for ex in exp {
                    children.push(BuildTask::Stmt(ex));
                }
            }
            StmtKind::CXXTryStmt => {
                if let Some(blk) = StmtId::try_new(a) {
                    children.push(BuildTask::Stmt(blk));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("StmtNode/CXXTryStmt.a"));
                }
                let handlers =
                    stmt_list(ast, &mut s, b, Cause::Unaccounted("StmtNode/CXXTryStmt.b"));
                // Wrap handlers in a synthetic list so catch handler count is a list.
                let mut hs = Stream::new();
                hs.uv(DOMAIN_SYNTH_HANDLERS);
                let h_shallow = self.finish_synth_shallow(hs);
                let h_count = handlers.len();
                let mut h_tasks = vec![BuildTask::FinishSynthList {
                    shallow: h_shallow,
                    flags: NodeFlags(
                        NodeFlags::WRITTEN | NodeFlags::IS_LIST | NodeFlags::SYNTHETIC_LIST,
                    ),
                    child_count: h_count,
                }];
                for h in handlers.into_iter().rev() {
                    h_tasks.push(BuildTask::Stmt(h));
                }
                // Build handlers node via inline helper or nested FinishSynthList.
                // Pushing FinishSynthList directly onto `children` won't nest cleanly
                // without grouping; build its TreeNode directly (catch count is tiny).
                let mut h_nodes = Vec::with_capacity(h_count);
                for h in stmt_list(ast, &mut s, b, Cause::Unaccounted("StmtNode/CXXTryStmt.b")) {
                    h_nodes.push(self.run_tasks(BuildTask::Stmt(h)));
                }
                let h_bounds = children_bounds_of(&h_nodes);
                let h_macro = h_nodes.iter().any(|c| c.extent.is_some_and(|e| e.macro_expanded));
                let h_ext = h_bounds.map(|(lo, hi)| RelExtent {
                    offset: lo,
                    len: hi - lo,
                    macro_expanded: h_macro,
                    scanned: any_scanned(&h_nodes),
                });
                let _ = h_tasks;
                children.push(BuildTask::PushLeaf(finalize_tree_node(
                    h_shallow,
                    NodeFlags(NodeFlags::WRITTEN | NodeFlags::IS_LIST | NodeFlags::SYNTHETIC_LIST),
                    h_ext,
                    None,
                    h_nodes,
                )));
            }
            StmtKind::CXXCatchStmt => {
                let decl = DeclId::try_new(a);
                s.opt(decl.is_some());
                if let Some(d) = decl {
                    children.push(BuildTask::Decl {
                        d,
                        e: ast.first(d),
                        is_root: false,
                        use_own: false,
                    });
                }
                if let Some(sub) = StmtId::try_new(b) {
                    children.push(BuildTask::Stmt(sub));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("StmtNode/CXXCatchStmt.b"));
                }
            }
            StmtKind::CoroutineBodyStmt => {
                let &CoroutineBodyData {
                    body,
                    promise,
                    promise_stmt: _,
                    init_suspend,
                    final_suspend,
                    on_exception,
                    on_fallthrough,
                    allocate,
                    deallocate,
                    return_value,
                    result_decl,
                    return_stmt,
                    return_on_alloc_failure,
                    param_moves,
                } = ast.stmts.coroutine_body(st);
                self.local_slots.entry(ast.first(promise)).or_insert((0, 100));
                if let Some(rd) = result_decl {
                    self.local_slots.entry(ast.first(rd)).or_insert((0, 101));
                }
                let moves = stmt_list(
                    ast,
                    &mut s,
                    param_moves.raw(),
                    Cause::Unaccounted("CoroutineBodyData/param_moves"),
                );
                s.flags(
                    FlagWord::new()
                        .bit(on_exception.is_some())
                        .bit(on_fallthrough.is_some())
                        .bit(result_decl.is_some())
                        .bit(return_stmt.is_some())
                        .bit(return_on_alloc_failure.is_some()),
                );
                s.count(moves.len());
                children.push(BuildTask::Stmt(body));
                children.push(BuildTask::Decl {
                    d: promise,
                    e: ast.first(promise),
                    is_root: false,
                    use_own: false,
                });
                push_expr(&mut children, init_suspend);
                push_expr(&mut children, final_suspend);
                if let Some(x) = on_exception {
                    children.push(BuildTask::Stmt(x));
                }
                if let Some(x) = on_fallthrough {
                    children.push(BuildTask::Stmt(x));
                }
                push_expr(&mut children, allocate);
                push_expr(&mut children, deallocate);
                push_expr(&mut children, return_value);
                if let Some(d) = result_decl {
                    children.push(BuildTask::Decl {
                        d,
                        e: ast.first(d),
                        is_root: false,
                        use_own: false,
                    });
                }
                if let Some(x) = return_stmt {
                    children.push(BuildTask::Stmt(x));
                }
                if let Some(x) = return_on_alloc_failure {
                    children.push(BuildTask::Stmt(x));
                }
                for m in moves {
                    children.push(BuildTask::Stmt(m));
                }
            }
            StmtKind::CoreturnStmt => {
                if aux & !1 != 0 {
                    s.indeterminate(Cause::Unaccounted("StmtNode/CoreturnStmt.aux"));
                }
                let e_opt = ExprId::try_new(a);
                let p_opt = ExprId::try_new(b);
                s.flags(
                    FlagWord::new().bit(aux & 1 != 0).bit(e_opt.is_some()).bit(p_opt.is_some()),
                );
                if let Some(x) = e_opt {
                    push_expr(&mut children, x);
                }
                if let Some(x) = p_opt {
                    push_expr(&mut children, x);
                }
            }
            StmtKind::GCCAsmStmt => {
                let asm_bits = [1u16, 2, 4, 8];
                if aux & !0x0F != 0 {
                    s.indeterminate(Cause::Unaccounted("StmtNode/GCCAsmStmt.aux"));
                }
                let mut fw = FlagWord::new();
                for bit in asm_bits {
                    fw = fw.bit(aux & bit != 0);
                }
                s.flags(fw);
                let &AsmData {
                    string,
                    string_loc: _,
                    operands: _,
                    num_outputs,
                    num_inputs,
                    clobbers,
                    labels,
                    rparen: _,
                    srclocs: _,
                } = ast.stmts.asm_data(st);
                crate::value::string(self.w, &mut s, string);
                let ops: Vec<AsmOperand> = ast.stmts.asm_operands(st).to_vec();
                if u64::from(num_outputs) + u64::from(num_inputs) != ops.len() as u64 {
                    s.indeterminate(Cause::Unaccounted("AsmData/num_inputs"));
                }
                s.count(ops.len());
                for AsmOperand { name, constraint, constraint_loc: _, expr: e } in ops {
                    s.opt(name.is_some());
                    if let Some(sym) = name {
                        self.w.write_sym(&mut s, sym);
                    }
                    crate::value::string(self.w, &mut s, constraint);
                    push_expr(&mut children, e);
                }
                s.uv(u64::from(num_outputs));
                let cl: Vec<StringLitId> =
                    raw_list(ast, &mut s, clobbers.raw(), Cause::Unaccounted("AsmData/clobbers"));
                s.count(cl.len());
                for l in cl {
                    crate::value::string(self.w, &mut s, l);
                }
                let ls: Vec<DeclId> =
                    decl_list_raw(ast, &mut s, labels.raw(), Cause::Unaccounted("AsmData/labels"));
                self.write_tree_refs(&mut s, &ls);
            }
            StmtKind::ContractAssertStmt => {
                if aux >> (ContractKind::SEMANTIC_SHIFT + 2) != 0 || aux & ContractKind::MASK == 3 {
                    s.indeterminate(Cause::Unaccounted("StmtNode/ContractAssertStmt.aux"));
                }
                s.tag(contract_kind::row(&ContractKind::from_aux(aux)));
                s.uv(u64::from((aux >> ContractKind::SEMANTIC_SHIFT) & 3));
                let decl = DeclId::try_new(b);
                s.opt(decl.is_some());
                if let Some(d) = decl {
                    children.push(BuildTask::Decl {
                        d,
                        e: ast.first(d),
                        is_root: false,
                        use_own: false,
                    });
                }
                if let Some(e) = ExprId::try_new(a) {
                    push_expr(&mut children, e);
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("StmtNode/ContractAssertStmt.a"));
                }
            }
        }

        let shallow = self.finish_shallow(Owner::Stmt(st), s);
        let child_count = children.len();
        tasks.push(BuildTask::FinishStmt { st, shallow, flags, child_count, group_spec });
        for c in children.into_iter().rev() {
            tasks.push(c);
        }
    }

    // -----------------------------------------------------------------------
    // Expressions (exhaustive over all 97 ExprKind variants, iterative!)

    #[allow(
        clippy::too_many_lines,
        clippy::many_single_char_names,
        reason = "exhaustive attribution of all 97 ExprKind variants matching expr.rs"
    )]
    fn expand_expr(
        &mut self,
        e: ExprId,
        keep_paren: bool,
        decayed: bool,
        tasks: &mut Vec<BuildTask>,
    ) {
        self.assert_no_pending_facts("an expression's node");
        let ast = self.w.ast;
        let words = *ast.exprs.get(e);
        let kind = words.kind();
        let raw_flags = words.raw_bits() & 0xF0;
        let aux = words.aux();
        let a = words.a();
        let b = words.b();
        let ty = words.ty();

        let written = is_expr_written(ast, e);
        let l2r_scalar = is_lvalue_to_rvalue_scalar(ast, e);

        // Compute the node's expression hole metadata (canonical type + value category).
        let ty_ref = self.w.type_digest(ty, false);
        self.note_cause(ty_ref.cause);
        let expr_info = ExprHoleInfo {
            ty: ty_ref.digest,
            value_category: value_category_tag(words.value_category()),
        };

        // Check transparent ParenExpr (redundant parentheses: transparent in t(n),
        // present with `(x)` extent in a(n)).
        let is_transparent_paren = kind == ExprKind::ParenExpr
            && !keep_paren
            && self.w.unit.expr.profile.is_none()
            && !expr_has_cold_entry(ast, e)
            && ExprId::try_new(a)
                .is_some_and(|op| !ast.exprs.get(op).deps().contains(ExprDeps::INSTANTIATION));

        if is_transparent_paren {
            let op = ExprId::try_new(a).expect("checked above");
            let mut s = Stream::new();
            s.uv(DOMAIN_EXPR).tag(expr_kind::row(&kind));
            let shallow = self.finish_shallow(Owner::Expr(e), s);
            let flags = NodeFlags(
                (if written { NodeFlags::WRITTEN } else { 0 })
                    | NodeFlags::TRANSPARENT_PAREN
                    | NodeFlags::IS_EXPR,
            );
            tasks.push(BuildTask::FinishExpr {
                e,
                shallow,
                flags,
                expr_info,
                child_count: 1,
                leave_dependent: false,
                leave_constant: false,
                lower_by_value: false,
                leave_generic: false,
            });
            tasks.push(BuildTask::Expr { e: op, keep_paren: false, decayed });
            return;
        }

        let mut flag_bits = NodeFlags::IS_EXPR;
        if written {
            flag_bits |= NodeFlags::WRITTEN;
        }
        if l2r_scalar {
            flag_bits |= NodeFlags::L2R_SCALAR;
        }
        if matches!(
            kind,
            ExprKind::InitListExpr | ExprKind::ParenListExpr | ExprKind::CXXParenListInitExpr
        ) {
            flag_bits |= NodeFlags::IS_LIST;
        }

        let mut s = Stream::new();
        s.uv(DOMAIN_EXPR);
        s.tag(expr_kind::row(&kind));
        let bits = words.raw_bits();
        if bits & 3 == 3 {
            s.indeterminate(Cause::Unaccounted("ExprNode/bits-value-category"));
        }
        s.tag(value_category::row(&words.value_category()));
        if (bits >> 2) & 3 == 3 {
            s.indeterminate(Cause::Unaccounted("ExprNode/bits-object-kind"));
        }
        s.tag(object_kind::row(&words.object_kind()));
        crate::expr::write_deps(&mut s, words.deps());

        let dependent = words.deps().contains(ExprDeps::INSTANTIATION);
        if dependent {
            self.w.unit.expr.dependent += 1;
        }

        if kind == ExprKind::PredefinedExpr {
            let n_view = crate::expr::node(self.w, e);
            crate::expr_misc::name_type(self.w, &mut s, &n_view, decayed);
        } else {
            self.w.write_type(&mut s, ty);
        }

        let mut leave_generic = false;
        let mut children: Vec<BuildTask> = Vec::new();
        let mut leave_constant = false;
        let mut lower_by_value = false;
        let mut tail = ColdTail::Other;

        // Helper for per-kind flags.
        let has_flag = |f: ExprFlags| raw_flags & f.bits() != 0;

        match kind {
            // --- Literals ---
            ExprKind::IntegerLiteral => {
                if Radix::from_u8(aux).is_none() {
                    s.indeterminate(Cause::Unaccounted("ExprNode/IntegerLiteral.aux"));
                }
                let wide = has_flag(ExprFlags::WIDE);
                s.flags(FlagWord::new().bit(wide));
                if wide {
                    if let Some(v) = ConstValueId::try_new(a) {
                        crate::value::value(self.w, &mut s, v);
                    } else {
                        s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/IntegerLiteral.a-wide"));
                    }
                } else {
                    s.uv(u64::from(a)).uv(u64::from(b));
                }
            }
            ExprKind::FloatingLiteral => {
                if let Some(v) = ConstValueId::try_new(a) {
                    crate::value::value(self.w, &mut s, v);
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/FloatingLiteral.a"));
                }
            }
            ExprKind::CharacterLiteral => {
                if let Some(k) = CharKind::from_u8(aux) {
                    s.tag(char_kind::row(&k));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/CharacterLiteral.aux"));
                }
                s.uv(u64::from(a));
            }
            ExprKind::StringLiteral => {
                if let Some(k) = StringKind::from_u8(aux) {
                    s.tag(string_kind::row(&k));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/StringLiteral.aux"));
                }
                if let Some(l) = StringLitId::try_new(a) {
                    crate::value::string(self.w, &mut s, l);
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/StringLiteral.a"));
                }
            }
            ExprKind::CXXBoolLiteralExpr => {
                if a > 1 {
                    s.indeterminate(Cause::Unaccounted("ExprNode/CXXBoolLiteralExpr.a"));
                }
                s.bool(a != 0);
            }
            ExprKind::CXXNullPtrLiteralExpr
            | ExprKind::GNUNullExpr
            | ExprKind::ImplicitValueInitExpr
            | ExprKind::ArrayInitIndexExpr
            | ExprKind::NoInitExpr
            | ExprKind::CXXScalarValueInitExpr => {}
            ExprKind::ImaginaryLiteral => {
                push_child_word(&mut s, &mut children, a, "ExprNode/ImaginaryLiteral.a");
            }
            // --- Names ---
            ExprKind::DeclRefExpr => {
                s.flags(
                    FlagWord::new()
                        .bit(has_flag(ExprFlags::NAMES_CLOSURE_COPY))
                        .bit(has_flag(ExprFlags::REFERS_TO_ENCLOSING))
                        .bit(has_flag(ExprFlags::IMMEDIATE_ESCALATING)),
                );
                write_non_odr(&mut s, aux, "ExprNode/DeclRefExpr.aux");
                if let Some(d) = DeclId::try_new(a) {
                    self.write_tree_ref(&mut s, d);
                    // Kiln marks the reference selected by pack...[i].
                    // Expanded parameters share the written place, but the
                    // parameter index in §4.3 identifies the actual element.
                    if ast.templates.pack_index_written.contains(e)
                        && ast.decls.get(d).kind() == DeclKind::ParmVar
                    {
                        crate::local::key_outer(self.w, &mut s, d);
                    }
                } else {
                    s.uv(REF_NONE).indeterminate(Cause::Unaccounted("ExprNode/DeclRefExpr.a"));
                }
                let targs = ast.exprs.decl_ref_extra(e).and_then(|x| {
                    let &DeclRefExtra { qualifier: _, template_args, found_decl: _ } = x;
                    template_args
                });
                self.write_decl_ref_extra(&mut s, DeclId::try_new(a), targs);
                crate::own_spelling::name_parts(self.w, &mut s, e);
                self.write_local_value_if_by_value(&mut s, e);
            }
            ExprKind::MemberExpr => {
                tail = ColdTail::Member;
                if has_flag(ExprFlags::SPLICED) {
                    s.indeterminate(Cause::Unsupported("ExprNode/MemberExpr.bits-spliced"));
                }
                s.flags(FlagWord::new().bit(has_flag(ExprFlags::ARROW)));
                write_non_odr(&mut s, aux, "ExprNode/MemberExpr.aux");
                push_child_word(&mut s, &mut children, a, "ExprNode/MemberExpr.a");
                if let Some(d) = DeclId::try_new(b) {
                    self.write_tree_ref(&mut s, d);
                } else {
                    s.uv(REF_NONE).indeterminate(Cause::Unaccounted("ExprNode/MemberExpr.b"));
                }
            }
            ExprKind::CXXThisExpr => {
                s.flags(FlagWord::new().bit(self.w.unit.expr.dependent > 0 && aux & 1 != 0));
            }
            // --- Operators ---
            ExprKind::UnaryOperator => {
                s.flags(FlagWord::new().bit(has_flag(ExprFlags::CANNOT_OVERFLOW)));
                if let Some(op) = UnaryOp::from_u8(aux) {
                    s.tag(unary_op::row(&op));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/UnaryOperator.aux"));
                }
                push_child_word(&mut s, &mut children, a, "ExprNode/UnaryOperator.a");
            }
            ExprKind::BinaryOperator => {
                write_binary_op(&mut s, aux, "ExprNode/BinaryOperator.aux");
                push_child_word(&mut s, &mut children, a, "ExprNode/BinaryOperator.a");
                push_child_word(&mut s, &mut children, b, "ExprNode/BinaryOperator.b");
            }
            ExprKind::CompoundAssignOperator => {
                write_binary_op(&mut s, aux, "ExprNode/CompoundAssignOperator.aux");
                let &CompoundAssignExtra { rhs, lhs_ty, result_ty } = ast.exprs.compound_assign(e);
                self.w.write_type(&mut s, lhs_ty);
                self.w.write_type(&mut s, result_ty);
                push_child_word(&mut s, &mut children, a, "ExprNode/CompoundAssignOperator.a");
                children.push(BuildTask::Expr { e: rhs, keep_paren: false, decayed: false });
            }
            ExprKind::ConditionalOperator => {
                push_child_word(&mut s, &mut children, a, "ExprNode/ConditionalOperator.a");
                let [then, els] = ast.exprs.cond_arms(e);
                children.push(BuildTask::Expr { e: then, keep_paren: false, decayed: false });
                children.push(BuildTask::Expr { e: els, keep_paren: false, decayed: false });
            }
            ExprKind::BinaryConditionalOperator => {
                let es = expr_list_raw(
                    ast,
                    &mut s,
                    a,
                    Cause::Unaccounted("ExprNode/BinaryConditionalOperator.a"),
                );
                s.count(es.len());
                for (i, c) in es.into_iter().enumerate() {
                    if i == 0 {
                        // Number opaque source before building operands.
                        let unit = &mut self.w.unit.expr;
                        if !unit.opaques.contains_key(&c) {
                            unit.opaques.insert(c, unit.next_opaque);
                            unit.next_opaque += 1;
                        }
                    }
                    children.push(BuildTask::Expr { e: c, keep_paren: false, decayed: false });
                }
            }
            ExprKind::ArraySubscriptExpr => {
                push_child_word(&mut s, &mut children, a, "ExprNode/ArraySubscriptExpr.a");
                push_child_word(&mut s, &mut children, b, "ExprNode/ArraySubscriptExpr.b");
            }
            ExprKind::ParenExpr => {
                push_child_word(&mut s, &mut children, a, "ExprNode/ParenExpr.a");
            }
            // --- Calls (resolved callee directly in container shallow + synthetic ArgList) ---
            ExprKind::CallExpr => {
                s.flags(crate::expr_core::call_flags(self.w, e));
                let callee_expr = ExprId::try_new(a);
                let resolved = callee_expr.and_then(|ce| resolve_call_callee(ast, ce));
                self.write_tree_ref_opt(&mut s, resolved);
                push_child_word(&mut s, &mut children, a, "ExprNode/CallExpr.a");
                let args = expr_list_raw(ast, &mut s, b, Cause::Unaccounted("ExprNode/CallExpr.b"));
                self.push_arg_list_children(e, true, &args, &mut children);
            }
            ExprKind::CXXMemberCallExpr => {
                let callee_expr = ExprId::try_new(a);
                let resolved = callee_expr.and_then(|ce| resolve_call_callee(ast, ce));
                self.write_tree_ref_opt(&mut s, resolved);
                push_child_word(&mut s, &mut children, a, "ExprNode/CXXMemberCallExpr.a");
                let args = expr_list_raw(
                    ast,
                    &mut s,
                    b,
                    Cause::Unaccounted("ExprNode/CXXMemberCallExpr.b"),
                );
                self.push_arg_list_children(e, true, &args, &mut children);
            }
            ExprKind::CXXOperatorCallExpr => {
                let op = OverloadedOperator::from_u8(aux);
                if let Some(op) = op {
                    s.tag(overloaded_operator::row(&op));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/CXXOperatorCallExpr.aux"));
                }
                let callee_expr = ExprId::try_new(a);
                let resolved = callee_expr.and_then(|ce| resolve_call_callee(ast, ce));
                self.write_tree_ref_opt(&mut s, resolved);
                let args = expr_list_raw(
                    ast,
                    &mut s,
                    b,
                    Cause::Unaccounted("ExprNode/CXXOperatorCallExpr.b"),
                );
                if op == Some(OverloadedOperator::Call) && !args.is_empty() {
                    // `obj(a, b)`: callee, receiver `args[0]`, and synthetic ArgList `args[1..]`.
                    push_child_word(&mut s, &mut children, a, "ExprNode/CXXOperatorCallExpr.a");
                    children.push(BuildTask::Expr {
                        e: args[0],
                        keep_paren: false,
                        decayed: false,
                    });
                    self.push_arg_list_children(e, true, &args[1..], &mut children);
                } else {
                    push_child_word(&mut s, &mut children, a, "ExprNode/CXXOperatorCallExpr.a");
                    for arg in args {
                        children.push(BuildTask::Expr {
                            e: arg,
                            keep_paren: false,
                            decayed: false,
                        });
                    }
                }
            }
            // --- Casts ---
            ExprKind::ImplicitCastExpr => {
                s.flags(FlagWord::new().bit(has_flag(ExprFlags::PART_OF_EXPLICIT_CAST)));
                if let Some(k) = CastKind::from_u8(aux) {
                    s.tag(cast_kind::row(&k));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/cast.aux"));
                }
                write_base_path(self.w, &mut s, ListId::try_new(b));
                let is_decay = CastKind::from_u8(aux) == Some(CastKind::ArrayToPointerDecay);
                if let Some(op) = ExprId::try_new(a) {
                    children.push(BuildTask::Expr { e: op, keep_paren: false, decayed: is_decay });
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/cast.a"));
                }
            }
            ExprKind::CStyleCastExpr
            | ExprKind::CXXFunctionalCastExpr
            | ExprKind::CXXStaticCastExpr
            | ExprKind::CXXConstCastExpr
            | ExprKind::CXXReinterpretCastExpr
            | ExprKind::CXXDynamicCastExpr
            | ExprKind::BuiltinBitCastExpr => {
                tail = ColdTail::ExplicitCast;
                if let Some(k) = CastKind::from_u8(aux) {
                    s.tag(cast_kind::row(&k));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/cast.aux"));
                }
                write_base_path(self.w, &mut s, ListId::try_new(b));
                push_child_word(&mut s, &mut children, a, "ExprNode/cast.a");
            }
            // --- Temporaries and wrappers ---
            ExprKind::MaterializeTemporaryExpr => {
                if let Some(d) = StorageDuration::from_u8(aux & 3) {
                    s.tag(storage_duration::row(&d));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted(
                        "ExprNode/MaterializeTemporaryExpr.aux-storage",
                    ));
                }
                let ext_decl = DeclId::try_new(b);
                s.flags(FlagWord::new().bit(aux & 4 != 0).bit(ext_decl.is_some()));
                push_child_word(&mut s, &mut children, a, "ExprNode/MaterializeTemporaryExpr.a");
                if let Some(d) = ext_decl {
                    children.push(BuildTask::Decl {
                        d,
                        e: ast.first(d),
                        is_root: false,
                        use_own: false,
                    });
                }
            }
            ExprKind::CXXBindTemporaryExpr => {
                push_child_word(&mut s, &mut children, a, "ExprNode/CXXBindTemporaryExpr.a");
                if let Some(dtor) = DeclId::try_new(b) {
                    self.write_tree_ref(&mut s, dtor);
                } else {
                    s.uv(REF_NONE)
                        .indeterminate(Cause::Unaccounted("ExprNode/CXXBindTemporaryExpr.b"));
                }
            }
            ExprKind::ExprWithCleanups => {
                s.flags(FlagWord::new().bit(aux & 1 != 0));
                push_child_word(&mut s, &mut children, a, "ExprNode/ExprWithCleanups.a");
            }
            ExprKind::OpaqueValueExpr => {
                let source = ExprId::try_new(a);
                let unit = &mut self.w.unit.expr;
                let (num, first) =
                    if let Some(num) = source.and_then(|src| unit.opaques.get(&src).copied()) {
                        (num, false)
                    } else {
                        let num = unit.next_opaque;
                        unit.next_opaque += 1;
                        if let Some(src) = source {
                            unit.opaques.insert(src, num);
                        }
                        (num, true)
                    };
                s.uv(num);
                match source {
                    Some(src) if first => {
                        s.opt(true);
                        children.push(BuildTask::Expr {
                            e: src,
                            keep_paren: false,
                            decayed: false,
                        });
                    }
                    Some(_) | None => {
                        s.opt(false);
                    }
                }
            }
            ExprKind::ConstantExpr => {
                let v = ConstValueId::try_new(b);
                s.flags(FlagWord::new().bit(aux & 1 != 0).bit(aux & 2 != 0));
                s.opt(v.is_some());
                if let Some(v) = v {
                    crate::value::value(self.w, &mut s, v);
                } else {
                    self.w.by_value += 1;
                    lower_by_value = true;
                }
                self.w.in_constant += 1;
                leave_constant = true;
                push_child_word(&mut s, &mut children, a, "ExprNode/ConstantExpr.a");
            }
            // --- Unsupported / error ---
            ExprKind::UserDefinedLiteral => {
                s.indeterminate(Cause::Unsupported("ExprKind/UserDefinedLiteral"));
            }
            ExprKind::EmbedExpr => {
                s.indeterminate(Cause::Unsupported("ExprKind/EmbedExpr"));
            }
            ExprKind::UnresolvedMemberExpr => {
                s.indeterminate(Cause::Unsupported("ExprKind/UnresolvedMemberExpr"));
            }
            ExprKind::CXXReflectExpr => {
                s.indeterminate(Cause::Unsupported("ExprKind/CXXReflectExpr"));
            }
            ExprKind::CXXSpliceExpr => {
                s.indeterminate(Cause::Unsupported("ExprKind/CXXSpliceExpr"));
            }
            ExprKind::RecoveryExpr => {
                s.indeterminate(Cause::Error);
            }
            // --- Construction, initialisation, new/delete ---
            ExprKind::InitListExpr => {
                let es =
                    expr_list_raw(ast, &mut s, a, Cause::Unaccounted("ExprNode/InitListExpr.a"));
                let &InitListExtra { array_filler, union_field, rbrace: _ } =
                    ast.exprs.init_list(e);
                s.opt(array_filler.is_some());
                self.write_tree_ref_opt(&mut s, union_field);
                // If an array_filler exists, hash it into shallow (synthetic
                // default-value filler) while keeping `InitListExpr`'s children
                // as the variable-length list of element initialisers!
                if let Some(af) = array_filler {
                    let filler_node = self.run_tasks(BuildTask::Expr {
                        e: af,
                        keep_paren: false,
                        decayed: false,
                    });
                    s.digest(&filler_node.t_digest);
                }
                let mut i = 0;
                while let Some(&item) = es.get(i) {
                    let run_len = es[i..].iter().take_while(|&&x| x == item).count();
                    if run_len == 1 {
                        children.push(BuildTask::Expr {
                            e: item,
                            keep_paren: false,
                            decayed: false,
                        });
                    } else {
                        // GNU range designator `[lo ... hi] = expr` fills
                        // `run_len` slots with one shared `ExprId` (matching
                        // `expr_init::child_runs`). Wrap in a synthetic run
                        // node carrying `run_len` so `[0 ... 2] = 7` stays
                        // distinct from `{7, 7, 7}`.
                        let mut rs = Stream::new();
                        rs.uv(DOMAIN_SYNTH_INIT_RUN).uv(run_len as u64);
                        let run_shallow = self.finish_synth_shallow(rs);
                        let child_node = self.run_tasks(BuildTask::Expr {
                            e: item,
                            keep_paren: false,
                            decayed: false,
                        });
                        let ext = child_node.extent;
                        let written_flag =
                            if child_node.flags.written() { NodeFlags::WRITTEN } else { 0 };
                        children.push(BuildTask::PushLeaf(finalize_tree_node(
                            run_shallow,
                            NodeFlags(written_flag),
                            ext,
                            None,
                            vec![child_node],
                        )));
                    }
                    i += run_len;
                }
            }
            ExprKind::DesignatedInitExpr => {
                push_child_word(&mut s, &mut children, a, "ExprNode/DesignatedInitExpr.a");
            }
            ExprKind::CXXConstructExpr | ExprKind::CXXTemporaryObjectExpr => {
                let info_c = ConstructInfo::from_aux(aux & 0x3F);
                s.tag(construction_kind::row(&info_c.kind));
                s.flags(
                    FlagWord::new()
                        .bit(info_c.list)
                        .bit(info_c.std_init_list)
                        .bit(info_c.zeroing)
                        .bit(info_c.immediate_escalating),
                );
                // Resolved constructor callee in shallow!
                if let Some(ctor) = DeclId::try_new(a) {
                    self.write_tree_ref(&mut s, ctor);
                } else {
                    s.uv(REF_NONE).indeterminate(Cause::Unaccounted("ExprNode/CXXConstructExpr.a"));
                }
                let args = expr_list_raw(
                    ast,
                    &mut s,
                    b,
                    Cause::Unaccounted("ExprNode/CXXConstructExpr.b"),
                );
                // For a written constructor call with multiple or list args,
                // wrap in ArgList when `end_loc` is present; for single-arg
                // implicit conversion constructors (`!written`), keep direct
                // child so `locate` descends straight to the argument!
                if written && ast.exprs.end_loc(e).is_some() {
                    self.push_arg_list_children(e, false, &args, &mut children);
                } else {
                    for arg in args {
                        children.push(BuildTask::Expr {
                            e: arg,
                            keep_paren: false,
                            decayed: false,
                        });
                    }
                }
            }
            ExprKind::CXXInheritedCtorInitExpr => {
                if let Some(k) = ConstructionKind::from_u8(aux & 3) {
                    s.tag(construction_kind::row(&k));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted(
                        "ExprNode/CXXInheritedCtorInitExpr.aux-kind",
                    ));
                }
                s.flags(FlagWord::new().bit(aux & 4 != 0));
                if let Some(ctor) = DeclId::try_new(a) {
                    self.write_tree_ref(&mut s, ctor);
                } else {
                    s.uv(REF_NONE)
                        .indeterminate(Cause::Unaccounted("ExprNode/CXXInheritedCtorInitExpr.a"));
                }
            }
            ExprKind::CXXDefaultArgExpr => {
                let index = DeclId::try_new(a).and_then(|d| ast.decls.param(d)).map(|p| p.index);
                match index {
                    Some(i) => {
                        s.uv(u64::from(i));
                    }
                    None => {
                        s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/CXXDefaultArgExpr.a"));
                    }
                }
                crate::expr_misc::default_use_names(self.w, &mut s, e);
            }
            ExprKind::CXXDefaultInitExpr => {
                if let Some(f) = DeclId::try_new(a) {
                    self.write_tree_ref(&mut s, f);
                } else {
                    s.uv(REF_NONE)
                        .indeterminate(Cause::Unaccounted("ExprNode/CXXDefaultInitExpr.a"));
                }
                crate::expr_misc::default_use_names(self.w, &mut s, e);
            }
            ExprKind::CXXParenListInitExpr => {
                let es = expr_list_raw(
                    ast,
                    &mut s,
                    a,
                    Cause::Unaccounted("ExprNode/CXXParenListInitExpr.a"),
                );
                let filler = ExprId::try_new(b);
                s.opt(filler.is_some());
                if let Some(af) = filler {
                    let fn_node = self.run_tasks(BuildTask::Expr {
                        e: af,
                        keep_paren: false,
                        decayed: false,
                    });
                    s.digest(&fn_node.t_digest);
                }
                for item in es {
                    children.push(BuildTask::Expr { e: item, keep_paren: false, decayed: false });
                }
            }
            ExprKind::ArrayInitLoopExpr => {
                push_child_word(&mut s, &mut children, a, "ExprNode/ArrayInitLoopExpr.a");
                push_child_word(&mut s, &mut children, b, "ExprNode/ArrayInitLoopExpr.b");
            }
            ExprKind::CXXStdInitializerListExpr => {
                push_child_word(&mut s, &mut children, a, "ExprNode/CXXStdInitializerListExpr.a");
            }
            ExprKind::CompoundLiteralExpr => {
                if aux != 0 {
                    s.indeterminate(Cause::Unsupported("ExprNode/CompoundLiteralExpr.aux"));
                }
                push_child_word(&mut s, &mut children, a, "ExprNode/CompoundLiteralExpr.a");
            }
            ExprKind::DesignatedInitUpdateExpr => {
                push_child_word(&mut s, &mut children, a, "ExprNode/DesignatedInitUpdateExpr.a");
                push_child_word(&mut s, &mut children, b, "ExprNode/DesignatedInitUpdateExpr.b");
            }
            ExprKind::CXXNewExpr => {
                s.flags(
                    FlagWord::new()
                        .bit(has_flag(ExprFlags::GLOBAL))
                        .bit(has_flag(ExprFlags::ARRAY_FORM))
                        .bit(has_flag(ExprFlags::PASS_ALIGN)),
                );
                if let Some(style) = NewInitStyle::from_u8(aux) {
                    s.tag(new_init_style::row(&style));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/CXXNewExpr.aux"));
                }
                let &NewExtra {
                    allocated_ty,
                    array_size,
                    init,
                    placement,
                    operator_new,
                    operator_delete,
                    type_loc: _,
                } = ast.exprs.new_extra(e);
                self.w.write_type(&mut s, allocated_ty);
                self.write_tree_ref_opt(&mut s, operator_new);
                self.write_tree_ref_opt(&mut s, operator_delete);
                let pl_args = placement.map_or_else(Vec::new, |l| {
                    expr_list_raw(ast, &mut s, l.raw(), Cause::Unaccounted("NewExtra/placement"))
                });
                s.flags(
                    FlagWord::new()
                        .bit(array_size.is_some())
                        .bit(init.is_some())
                        .bit(placement.is_some()),
                );
                s.count(pl_args.len());
                if let Some(sz) = array_size {
                    children.push(BuildTask::Expr { e: sz, keep_paren: false, decayed: false });
                }
                if let Some(ini) = init {
                    children.push(BuildTask::Expr { e: ini, keep_paren: false, decayed: false });
                }
                for pa in pl_args {
                    children.push(BuildTask::Expr { e: pa, keep_paren: false, decayed: false });
                }
            }
            ExprKind::CXXDeleteExpr => {
                s.flags(
                    FlagWord::new()
                        .bit(has_flag(ExprFlags::GLOBAL))
                        .bit(has_flag(ExprFlags::ARRAY_FORM))
                        .bit(has_flag(ExprFlags::ARRAY_AS_WRITTEN))
                        .bit(aux & 1 != 0)
                        .bit(aux & 2 != 0),
                );
                self.write_tree_ref_opt(&mut s, DeclId::try_new(b));
                push_child_word(&mut s, &mut children, a, "ExprNode/CXXDeleteExpr.a");
            }
            ExprKind::CXXPseudoDestructorExpr => {
                let dep_now = self.w.unit.expr.dependent > 0;
                s.flags(FlagWord::new().bit(aux & 1 != 0).bit(dep_now && aux & 2 != 0));
                if let Some(q) = QualType::from_raw(b) {
                    self.w.write_type(&mut s, q);
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/CXXPseudoDestructorExpr.b"));
                }
                crate::own_spelling::pseudo_destructor(self.w, &mut s, e);
                push_child_word(&mut s, &mut children, a, "ExprNode/CXXPseudoDestructorExpr.a");
            }
            ExprKind::CXXThrowExpr => {
                let op = ExprId::try_new(a);
                s.opt(op.is_some());
                if let Some(op) = op {
                    children.push(BuildTask::Expr { e: op, keep_paren: false, decayed: false });
                }
            }
            ExprKind::CXXRewrittenBinaryOperator => {
                write_binary_op(&mut s, aux, "ExprNode/CXXRewrittenBinaryOperator.aux");
                push_child_word(&mut s, &mut children, a, "ExprNode/CXXRewrittenBinaryOperator.a");
                // Record reversed bit via `expr_init` semantics.
                let written_ops = expr_list_raw(
                    ast,
                    &mut s,
                    b,
                    Cause::Unaccounted("ExprNode/CXXRewrittenBinaryOperator.b"),
                );
                let reversed = match (ExprId::try_new(a), written_ops.as_slice()) {
                    (Some(sem), &[left, right]) => is_written_reversed(ast, sem, [left, right]),
                    _ => false,
                };
                s.bool(reversed);
            }
            ExprKind::ParenListExpr => {
                let es =
                    expr_list_raw(ast, &mut s, a, Cause::Unaccounted("ExprNode/ParenListExpr.a"));
                for item in es {
                    children.push(BuildTask::Expr { e: item, keep_paren: false, decayed: false });
                }
            }
            // --- Dependent / template kinds ---
            ExprKind::UnresolvedLookupExpr => {
                s.bool(aux & 1 != 0);
                write_decl_name_word(self.w, &mut s, a, "ExprNode/UnresolvedLookupExpr.a");
                let ds = decl_list_raw(
                    ast,
                    &mut s,
                    b,
                    Cause::Unaccounted("ExprNode/UnresolvedLookupExpr.b"),
                );
                self.write_tree_refs_sorted(&mut s, &ds);
            }
            ExprKind::DependentScopeDeclRefExpr => {
                if let Some(qual) = NnsId::try_new(a) {
                    self.w.write_written_nns(&mut s, qual);
                } else {
                    s.uv(0)
                        .indeterminate(Cause::Unaccounted("ExprNode/DependentScopeDeclRefExpr.a"));
                }
                write_decl_name_word(self.w, &mut s, b, "ExprNode/DependentScopeDeclRefExpr.b");
            }
            ExprKind::CXXDependentScopeMemberExpr => {
                let obj = ExprId::try_new(a);
                s.flags(FlagWord::new().bit(aux & 1 != 0).bit(obj.is_some()));
                write_decl_name_word(self.w, &mut s, b, "ExprNode/CXXDependentScopeMemberExpr.b");
                if let Some(o) = obj {
                    children.push(BuildTask::Expr { e: o, keep_paren: false, decayed: false });
                }
            }
            ExprKind::SubstNonTypeTemplateParmExpr => {
                s.flags(FlagWord::new().bit(has_flag(ExprFlags::REFERENCE_PARAMETER)));
                if let Some(p) = DeclId::try_new(a) {
                    self.write_tree_ref(&mut s, p);
                } else {
                    s.uv(REF_NONE).indeterminate(Cause::Unaccounted(
                        "ExprNode/SubstNonTypeTemplateParmExpr.a",
                    ));
                }
                push_child_word(
                    &mut s,
                    &mut children,
                    b,
                    "ExprNode/SubstNonTypeTemplateParmExpr.b",
                );
            }
            ExprKind::SubstNonTypeTemplateParmPackExpr => {
                if let Some(p) = DeclId::try_new(a) {
                    self.write_tree_ref(&mut s, p);
                } else {
                    s.uv(REF_NONE).indeterminate(Cause::Unaccounted(
                        "ExprNode/SubstNonTypeTemplateParmPackExpr.a",
                    ));
                }
                self.w.write_args(&mut s, ArgListId::try_new(b).unwrap_or(ArgListId::EMPTY));
            }
            ExprKind::FunctionParmPackExpr => {
                match DeclId::try_new(a) {
                    Some(pack) if ast.decls.get(pack).kind() == DeclKind::ParmVar => {
                        if let Some(p) = ast.decls.param(pack) {
                            s.uv(REF_PARAM).uv(u64::from(p.scope_depth())).uv(u64::from(p.index));
                        } else {
                            s.uv(REF_NONE).indeterminate(Cause::Unaccounted(
                                "ExprNode/FunctionParmPackExpr.a",
                            ));
                        }
                    }
                    Some(pack) => self.write_tree_ref(&mut s, pack),
                    None => {
                        s.uv(REF_NONE)
                            .indeterminate(Cause::Unaccounted("ExprNode/FunctionParmPackExpr.a"));
                    }
                }
                let ds = decl_list_raw(
                    ast,
                    &mut s,
                    b,
                    Cause::Unaccounted("ExprNode/FunctionParmPackExpr.b"),
                );
                self.write_tree_refs(&mut s, &ds);
            }
            ExprKind::SizeOfPackExpr => {
                if let Some(d) = DeclId::try_new(a) {
                    self.write_tree_ref(&mut s, d);
                } else {
                    s.uv(REF_NONE).indeterminate(Cause::Unaccounted("ExprNode/SizeOfPackExpr.a"));
                }
            }
            ExprKind::RequiresExpr => {
                s.uv(u64::from(aux));
                if let Some(&data) = ast.templates.requires_data(b) {
                    let params: Vec<DeclId> = ast.lists.iter::<DeclId>(data.params).collect();
                    s.count(params.len());
                    for p in params {
                        children.push(BuildTask::Decl {
                            d: p,
                            e: ast.first(p),
                            is_root: false,
                            use_own: false,
                        });
                    }
                    let reqs = ast.templates.requirements(&data);
                    s.count(reqs.len());
                    for &r in reqs {
                        s.tag(requirement::row(&r));
                        match r {
                            Requirement::Simple(x) | Requirement::Nested(x) => {
                                children.push(BuildTask::Expr {
                                    e: x,
                                    keep_paren: false,
                                    decayed: false,
                                });
                            }
                            Requirement::Type(q, _) => self.w.write_type(&mut s, q),
                            Requirement::Compound { expr: x, noexcept, constraint } => {
                                s.bool(noexcept.is_some()).opt(constraint.is_some());
                                children.push(BuildTask::Expr {
                                    e: x,
                                    keep_paren: false,
                                    decayed: false,
                                });
                                if let Some(c) = constraint {
                                    children.push(BuildTask::Expr {
                                        e: c,
                                        keep_paren: false,
                                        decayed: false,
                                    });
                                }
                            }
                        }
                    }
                } else {
                    s.count(0)
                        .count(0)
                        .indeterminate(Cause::Unaccounted("ExprNode/RequiresExpr.b"));
                }
            }
            ExprKind::ConceptSpecializationExpr => {
                s.uv(u64::from(aux));
                if let Some(d) = DeclId::try_new(a) {
                    self.write_tree_ref(&mut s, d);
                } else {
                    s.uv(REF_NONE)
                        .indeterminate(Cause::Unaccounted("ExprNode/ConceptSpecializationExpr.a"));
                }
                self.w.write_args(&mut s, ArgListId::try_new(b).unwrap_or(ArgListId::EMPTY));
            }
            ExprKind::LambdaExpr => {
                // WA2: `LambdaExpr.a` is a `LambdaId` (not a `DeclId`!).
                let closure = LambdaId::try_new(a)
                    .filter(|l| l.index() as usize <= ast.exprs.lambdas.len())
                    .map(|l| ast.exprs.lambdas.get(l).closure);
                if let Some(closure) = closure {
                    if self.w.in_key > 0 {
                        s.uv(0).indeterminate(crate::local::LAMBDA_IN_KEY);
                    } else if self.w.local.in_type > 0 {
                        s.uv(0).indeterminate(crate::local::LAMBDA_IN_TYPE);
                    } else {
                        let generic = ast
                            .decls
                            .record(closure)
                            .and_then(|r| r.lambda)
                            .filter(|l| l.index() as usize <= ast.exprs.lambdas.len())
                            .and_then(|l| ast.exprs.lambdas.get(l).call_op)
                            .is_none_or(|op| ast.described_template(op).is_some());
                        if generic {
                            self.w.unit.local.generic += 1;
                            leave_generic = true;
                        }
                        let ce = self.w.entity(closure);
                        children.push(BuildTask::Decl {
                            d: closure,
                            e: ce,
                            is_root: false,
                            use_own: false,
                        });
                    }
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/LambdaExpr.a"));
                }
            }
            ExprKind::PackExpansionExpr => {
                push_child_word(&mut s, &mut children, a, "ExprNode/PackExpansionExpr.a");
            }
            ExprKind::CXXFoldExpr => {
                write_binary_op(&mut s, aux, "ExprNode/CXXFoldExpr.aux");
                let lhs = ExprId::try_new(a);
                let rhs = ExprId::try_new(b);
                s.flags(FlagWord::new().bit(lhs.is_some()).bit(rhs.is_some()));
                if let Some(l) = lhs {
                    children.push(BuildTask::Expr { e: l, keep_paren: false, decayed: false });
                }
                if let Some(r) = rhs {
                    children.push(BuildTask::Expr { e: r, keep_paren: false, decayed: false });
                }
            }
            ExprKind::PackIndexingExpr => {
                push_child_word(&mut s, &mut children, a, "ExprNode/PackIndexingExpr.a");
                push_child_word(&mut s, &mut children, b, "ExprNode/PackIndexingExpr.b");
            }
            ExprKind::CXXUnresolvedConstructExpr => {
                tail = ColdTail::UnresolvedConstruct;
                s.bool(aux & 1 != 0);
                let args = expr_list_raw(
                    ast,
                    &mut s,
                    a,
                    Cause::Unaccounted("ExprNode/CXXUnresolvedConstructExpr.a"),
                );
                self.push_arg_list_children(e, false, &args, &mut children);
            }
            ExprKind::CXXExpansionSelectExpr => {
                let form = ExpansionForm::from_aux(u16::from(aux));
                s.tag(expansion_form::row(&form)).uv(u64::from(a));
            }
            ExprKind::IntegerPackExpr => {
                push_child_word(&mut s, &mut children, a, "ExprNode/IntegerPackExpr.a");
            }
            // --- Misc kinds ---
            ExprKind::PredefinedExpr => {
                if let Some(k) = PredefinedKind::ALL.get(usize::from(aux)).copied() {
                    s.tag(predefined_kind::row(&k));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/PredefinedExpr.aux"));
                }
                crate::local::write_scope_names(self.w, &mut s);
            }
            ExprKind::SourceLocExpr => {
                if let Some(k) = SourceLocKind::ALL.get(usize::from(aux)).copied() {
                    s.tag(source_loc_kind::row(&k));
                    if matches!(k, SourceLocKind::Function | SourceLocKind::SourceLocStruct) {
                        crate::local::write_scope_names(self.w, &mut s);
                    }
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/SourceLocExpr.aux"));
                }
            }
            ExprKind::CXXNoexceptExpr => {
                s.bool(b != 0);
                push_child_word(&mut s, &mut children, a, "ExprNode/CXXNoexceptExpr.a");
            }
            ExprKind::CXXTypeidExpr => {
                s.flags(FlagWord::new().bit(aux & 1 != 0));
                let operand = if has_flag(ExprFlags::ARG_IS_TYPE) {
                    QualType::from_raw(a).map(TypeidOperand::Type)
                } else {
                    ExprId::try_new(a).map(TypeidOperand::Expr)
                };
                match operand {
                    Some(op) => {
                        s.tag(typeid_operand::row(&op));
                        let op_ty = match op {
                            TypeidOperand::Type(q) => {
                                self.w.write_type(&mut s, q);
                                q
                            }
                            TypeidOperand::Expr(x) => {
                                children.push(BuildTask::Expr {
                                    e: x,
                                    keep_paren: false,
                                    decayed: false,
                                });
                                ast.exprs.get(x).ty()
                            }
                        };
                        crate::local::write_type_names(self.w, &mut s, op_ty);
                    }
                    None => {
                        s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/CXXTypeidExpr.a"));
                    }
                }
            }
            ExprKind::UnaryExprOrTypeTraitExpr => {
                let is_type = has_flag(ExprFlags::ARG_IS_TYPE);
                s.flags(FlagWord::new().bit(is_type));
                if let Some(k) = TraitKind::from_u8(aux) {
                    s.tag(trait_kind::row(&k));
                } else {
                    s.uv(0)
                        .indeterminate(Cause::Unaccounted("ExprNode/UnaryExprOrTypeTraitExpr.aux"));
                }
                if is_type {
                    if let Some(q) = QualType::from_raw(a) {
                        self.w.write_type(&mut s, q);
                    } else {
                        s.uv(0).indeterminate(Cause::Unaccounted(
                            "ExprNode/UnaryExprOrTypeTraitExpr.a-type",
                        ));
                    }
                } else {
                    push_child_word(
                        &mut s,
                        &mut children,
                        a,
                        "ExprNode/UnaryExprOrTypeTraitExpr.a-expr",
                    );
                }
            }
            ExprKind::TypeTraitExpr => {
                if let Some(t) = TypeTrait::from_u8(aux) {
                    s.tag(type_trait::row(&t));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/TypeTraitExpr.aux"));
                }
                if let Some(l) = ListId::try_new(a) {
                    let types: Vec<QualType> =
                        ast.lists.get(l).iter().filter_map(|&w| QualType::from_raw(w)).collect();
                    self.w.write_types(&mut s, &types);
                } else {
                    s.count(0).indeterminate(Cause::Unaccounted("ExprNode/TypeTraitExpr.a"));
                }
                s.uv(u64::from(b));
            }
            ExprKind::ArrayTypeTraitExpr => {
                if let Some(t) = TypeTrait::from_u8(aux) {
                    s.tag(type_trait::row(&t));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/ArrayTypeTraitExpr.aux"));
                }
                if let Some(q) = QualType::from_raw(a) {
                    self.w.write_type(&mut s, q);
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/ArrayTypeTraitExpr.a"));
                }
            }
            ExprKind::ExpressionTraitExpr => {
                if let Some(t) = TypeTrait::from_u8(aux) {
                    s.tag(type_trait::row(&t));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/ExpressionTraitExpr.aux"));
                }
                s.uv(u64::from(b));
                push_child_word(&mut s, &mut children, a, "ExprNode/ExpressionTraitExpr.a");
            }
            ExprKind::OffsetOfExpr => {
                s.bool(aux != 0);
                if aux != 0 {
                    s.indeterminate(Cause::Error);
                }
                s.uv(u64::from(b));
                let es =
                    expr_list_raw(ast, &mut s, a, Cause::Unaccounted("ExprNode/OffsetOfExpr.a"));
                s.count(es.len());
                for x in es {
                    children.push(BuildTask::Expr { e: x, keep_paren: false, decayed: false });
                }
            }
            ExprKind::CoawaitExpr | ExprKind::CoyieldExpr => {
                let is_yield = kind == ExprKind::CoyieldExpr;
                s.flags(FlagWord::new().bit(aux & 1 != 0));
                let susp = match (aux >> 1) & 3 {
                    0 => Some(SuspendKind::Void),
                    1 => Some(SuspendKind::Bool),
                    2 => Some(SuspendKind::Handle),
                    _ => None,
                };
                if let Some(k) = susp {
                    s.tag(suspend_kind::row(&k));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/CoawaitExpr.aux-suspend"));
                }
                let es =
                    expr_list_raw(ast, &mut s, a, Cause::Unaccounted("ExprNode/CoawaitExpr.a"));
                match es.len() {
                    6 => {
                        let unit = &mut self.w.unit.expr;
                        if !unit.opaques.contains_key(&es[1]) {
                            unit.opaques.insert(es[1], unit.next_opaque);
                            unit.next_opaque += 1;
                        }
                        s.count(4);
                        for &x in &es[1..5] {
                            children.push(BuildTask::Expr {
                                e: x,
                                keep_paren: false,
                                decayed: false,
                            });
                        }
                    }
                    1 if is_yield => {
                        s.count(1);
                        children.push(BuildTask::Expr {
                            e: es[0],
                            keep_paren: false,
                            decayed: false,
                        });
                    }
                    _ => {
                        s.indeterminate(Cause::Unaccounted("ExprNode/CoawaitExpr.a"));
                        s.count(es.len());
                        for x in es {
                            children.push(BuildTask::Expr {
                                e: x,
                                keep_paren: false,
                                decayed: false,
                            });
                        }
                    }
                }
            }
            ExprKind::DependentCoawaitExpr => {
                push_child_word(&mut s, &mut children, a, "ExprNode/DependentCoawaitExpr.a");
            }
            ExprKind::StmtExpr => {
                if let Some(st) = StmtId::try_new(a) {
                    children.push(BuildTask::Stmt(st));
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/StmtExpr.a"));
                }
            }
            ExprKind::AddrLabelExpr => {
                if let Some(d) = DeclId::try_new(a) {
                    self.write_tree_ref(&mut s, d);
                } else {
                    s.uv(REF_NONE).indeterminate(Cause::Unaccounted("ExprNode/AddrLabelExpr.a"));
                }
            }
            ExprKind::ChooseExpr => {
                s.uv(u64::from(aux));
                let arms = HeapSize::heap_bytes(&ast.exprs).row("cond_arms").map_or(0, |r| r.count);
                if a == 0 || u64::from(b) >= arms {
                    s.indeterminate(Cause::Unaccounted("ExprNode/ChooseExpr.a"));
                } else {
                    let [cond, first, second] = ast.exprs.choose_operands(e);
                    children.push(BuildTask::Expr { e: cond, keep_paren: false, decayed: false });
                    children.push(BuildTask::Expr { e: first, keep_paren: false, decayed: false });
                    children.push(BuildTask::Expr { e: second, keep_paren: false, decayed: false });
                }
            }
            ExprKind::VAArgExpr => {
                if let Some(q) = QualType::from_raw(b) {
                    self.w.write_type(&mut s, q);
                } else {
                    s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/VAArgExpr.b"));
                }
                push_child_word(&mut s, &mut children, a, "ExprNode/VAArgExpr.a");
            }
            ExprKind::AtomicExpr => {
                s.uv(u64::from(aux));
                let es = expr_list_raw(ast, &mut s, a, Cause::Unaccounted("ExprNode/AtomicExpr.a"));
                s.count(es.len());
                for x in es {
                    children.push(BuildTask::Expr { e: x, keep_paren: false, decayed: false });
                }
            }
            ExprKind::ShuffleVectorExpr => {
                let known = aux & 1 != 0;
                s.flags(FlagWord::new().bit(known));
                let es = expr_list_raw(
                    ast,
                    &mut s,
                    a,
                    Cause::Unaccounted("ExprNode/ShuffleVectorExpr.a"),
                );
                s.count(es.len());
                if known {
                    if let Some(l) = ListId::try_new(b) {
                        let mask = ast.lists.get(l);
                        s.count(mask.len());
                        for &m in mask {
                            s.uv(u64::from(m));
                        }
                    } else {
                        s.count(0)
                            .indeterminate(Cause::Unaccounted("ExprNode/ShuffleVectorExpr.b"));
                    }
                }
                for x in es {
                    children.push(BuildTask::Expr { e: x, keep_paren: false, decayed: false });
                }
            }
            ExprKind::ConvertVectorExpr => {
                push_child_word(&mut s, &mut children, a, "ExprNode/ConvertVectorExpr.a");
            }
            ExprKind::ExtVectorElementExpr => {
                s.flags(FlagWord::new().bit(has_flag(ExprFlags::ARROW)));
                if (b as usize) < ast.symbols().len() {
                    self.w.write_sym(&mut s, Symbol::from_index(b));
                } else {
                    s.bytes(b"")
                        .indeterminate(Cause::Unaccounted("ExprNode/ExtVectorElementExpr.b"));
                }
                push_child_word(&mut s, &mut children, a, "ExprNode/ExtVectorElementExpr.a");
            }
            ExprKind::PseudoObjectExpr => {
                let es = expr_list_raw(
                    ast,
                    &mut s,
                    a,
                    Cause::Unaccounted("ExprNode/PseudoObjectExpr.a"),
                );
                s.count(es.len()).uv(u64::from(b));
                if let Some((&syntactic, semantics)) = es.split_first() {
                    let direct = ast.exprs.children(syntactic, &ast.lists);
                    for &x in semantics {
                        let xn = ast.exprs.get(x);
                        if xn.kind() == ExprKind::OpaqueValueExpr
                            && let Some(src) = ExprId::try_new(xn.a())
                            && direct.contains(&src)
                        {
                            let unit = &mut self.w.unit.expr;
                            if !unit.opaques.contains_key(&src) {
                                unit.opaques.insert(src, unit.next_opaque);
                                unit.next_opaque += 1;
                            }
                        }
                    }
                }
                for x in es {
                    children.push(BuildTask::Expr { e: x, keep_paren: false, decayed: false });
                }
            }
            ExprKind::GenericSelectionExpr => {
                let words_l: &[u32] = ListId::try_new(a).map_or(&[], |l| ast.lists.get(l));
                let control = match words_l.first() {
                    Some(&word) if has_flag(ExprFlags::ARG_IS_TYPE) => {
                        QualType::from_raw(word).map(|q| GenericControl::Type(q, Loc::INVALID))
                    }
                    Some(&word) => ExprId::try_new(word).map(GenericControl::Expr),
                    None => None,
                };
                match control {
                    Some(c) => {
                        s.tag(generic_control::row(&c));
                        match c {
                            GenericControl::Expr(op) => {
                                children.push(BuildTask::Expr {
                                    e: op,
                                    keep_paren: false,
                                    decayed: false,
                                });
                            }
                            GenericControl::Type(q, _) => self.w.write_type(&mut s, q),
                        }
                    }
                    None => {
                        s.uv(0).indeterminate(Cause::Unaccounted(
                            "ExprNode/GenericSelectionExpr.a-control",
                        ));
                    }
                }
                let rest = words_l.get(2..).unwrap_or(&[]);
                let assocs: Vec<(Option<QualType>, u32)> =
                    rest.chunks_exact(3).map(|c| (QualType::from_raw(c[0]), c[2])).collect();
                s.count(assocs.len());
                for &(qt, ex) in &assocs {
                    self.w.write_type_opt(&mut s, qt);
                    push_child_word(
                        &mut s,
                        &mut children,
                        ex,
                        "ExprNode/GenericSelectionExpr.a-associations",
                    );
                }
                let sel = ExprId::try_new(b);
                let pos = sel.and_then(|x| assocs.iter().position(|&(_, ex)| ex == x.raw()));
                s.opt(pos.is_some());
                if let Some(p) = pos {
                    s.uv(p as u64);
                }
            }
        }

        // Cold expression rows + template maps (attributed to this node).
        if self.w.unit_level()
            && (ast.exprs.conv_written_type(e).is_some()
                || crate::expr_dep::carries_conversion_operand(self.w, e))
        {
            crate::expr_dep::conversion_operand(self.w, &mut s, e);
        }
        self.write_expr_cold(&mut s, e, b, tail, &mut children);
        crate::templ::expr_maps(self.w, &mut s, e);

        let shallow = self.finish_shallow(Owner::Expr(e), s);
        let child_count = children.len();
        let flags = NodeFlags(flag_bits);

        tasks.push(BuildTask::FinishExpr {
            e,
            shallow,
            flags,
            expr_info,
            child_count,
            leave_dependent: dependent,
            leave_constant,
            lower_by_value,
            leave_generic,
        });
        for c in children.into_iter().rev() {
            tasks.push(c);
        }
    }

    fn push_arg_list_children(
        &mut self,
        call: ExprId,
        callee_is_prev: bool,
        args: &[ExprId],
        children: &mut Vec<BuildTask>,
    ) {
        let mut s = Stream::new();
        s.uv(DOMAIN_SYNTH_ARG_LIST);
        let shallow = self.finish_synth_shallow(s);
        children.push(BuildTask::ArgList { call, shallow, callee_is_prev, args: args.to_vec() });
    }

    fn write_decl_ref_extra(
        &mut self,
        s: &mut Stream,
        named: Option<DeclId>,
        template_args: Option<ArgListId>,
    ) {
        let Some(d) = named else { return };
        if !crate::expr_core::names_template(self.w, d) {
            return;
        }
        s.opt(template_args.is_some());
        if let Some(l) = template_args {
            self.w.write_args(s, l);
        }
    }

    fn write_local_value_if_by_value(&mut self, s: &mut Stream, e: ExprId) {
        if self.w.by_value == 0 {
            return;
        }
        let ast = self.w.ast;
        let Some(var) = DeclId::try_new(ast.exprs.get(e).a()) else { return };
        let var = ast.strip_shadow(var);
        if ast.decls.get(var).kind() != DeclKind::Var
            || !self.w.is_local(var)
            || self.w.is_local_extern(var)
        {
            return;
        }
        match crate::decl_func::var_eval(self.w, var).state() {
            VarEvalState::Value(eval) => {
                s.opt(true);
                crate::value::value(self.w, s, eval);
            }
            VarEvalState::NotConstant | VarEvalState::NotEvaluated | VarEvalState::Evaluating => {
                s.opt(false);
            }
        }
    }

    #[allow(clippy::too_many_lines, reason = "exhaustive ColdExprData attribution")]
    fn write_expr_cold(
        &mut self,
        s: &mut Stream,
        e: ExprId,
        b: u32,
        tail: ColdTail,
        children: &mut Vec<BuildTask>,
    ) {
        let ast = self.w.ast;
        let maps = &ast.exprs.cold;
        // member_extra.
        if let Some(extra) = maps.member_extra.get(e) {
            let &DeclRefExtra { qualifier, template_args, found_decl: _ } = extra;
            let member = DeclId::try_new(b);
            let is_virt = member.is_some_and(|m| {
                let first = ast.first(ast.strip_shadow(m));
                ast.redecls_of(first)
                    .any(|r| ast.decls.function(r).is_some_and(|f| f.spec.is_virtual()))
            });
            // As the flat walk's `expr::cold` (`member_extra-record`): Kiln
            // keeps a `member_extra` row only on a `MemberExpr`.
            if tail != ColdTail::Member {
                s.indeterminate(Cause::Unaccounted("ColdExprData/member_extra-record"));
            }
            s.bool(qualifier.is_some() && is_virt);
            self.write_decl_ref_extra(s, member, template_args);
            crate::own_spelling::name_parts(self.w, s, e);
        } else {
            s.bool(false);
            let member = if tail == ColdTail::Member { DeclId::try_new(b) } else { None };
            self.write_decl_ref_extra(s, member, None);
        }
        if tail == ColdTail::Member
            && DeclId::try_new(b).is_some_and(|d| crate::own_spelling::is_destructor(self.w, d))
        {
            crate::own_spelling::destructor_name(self.w, s, e);
        }
        // member_overload.
        if let Some(&OverloadedMember { qualifier, template_args, naming_class }) =
            maps.member_overload.get(e)
        {
            if tail != ColdTail::Member {
                s.indeterminate(Cause::Unaccounted("ColdExprData/member_overload"));
            }
            s.opt(true);
            s.opt(qualifier.is_some());
            if let Some(q) = qualifier {
                self.w.write_written_nns(s, q);
            }
            s.opt(template_args.is_some());
            if let Some(l) = template_args {
                self.w.write_args(s, l);
            }
            self.write_tree_ref(s, naming_class);
        } else {
            s.opt(false);
        }
        // designators.
        if let Some(ds) = maps.designators.get(e) {
            s.count(ds.len());
            for d in ds {
                s.tag(designator::row(d));
                match *d {
                    Designator::Field { name, loc: _ } => self.w.write_sym(s, name),
                    Designator::Index { index, loc: _ } => {
                        children.push(BuildTask::Expr {
                            e: index,
                            keep_paren: false,
                            decayed: false,
                        });
                    }
                    Designator::Range { first, last, loc: _, ellipsis: _ } => {
                        children.push(BuildTask::Expr {
                            e: first,
                            keep_paren: false,
                            decayed: false,
                        });
                        children.push(BuildTask::Expr {
                            e: last,
                            keep_paren: false,
                            decayed: false,
                        });
                    }
                }
            }
        } else {
            s.count(0);
        }
        // syntactic_list (do NOT add as child of InitListExpr since InitListExpr
        // is `IS_LIST` whose children are its elements; hash into shallow).
        if let Some(&syn) = maps.syntactic_list.get(e) {
            s.opt(true);
            let syn_node =
                self.run_tasks(BuildTask::Expr { e: syn, keep_paren: false, decayed: false });
            s.digest(&syn_node.t_digest);
        } else {
            s.opt(false);
        }
        // array_trait.
        if let Some(&ArrayTraitExtra { dim, value }) = maps.array_trait.get(e) {
            s.opt(true).opt(dim.is_some()).uv(value);
            if let Some(d_expr) = dim {
                children.push(BuildTask::Expr { e: d_expr, keep_paren: false, decayed: false });
            }
        } else {
            s.opt(false);
        }
        // union_field.
        self.write_tree_ref_opt(s, maps.union_field.get(e).copied());
        // cast_written.
        let written = maps.cast_written.get(e).copied();
        let (unresolved, cast) = match tail {
            ColdTail::UnresolvedConstruct => (written, None),
            ColdTail::ExplicitCast => (None, written),
            ColdTail::Member | ColdTail::Other => {
                if written.is_some() {
                    s.indeterminate(Cause::Unaccounted("ColdExprData/cast_written-cast"));
                }
                (None, None)
            }
        };
        self.w.write_type_opt(s, unresolved);
        self.w.write_type_opt(s, cast);
        // offsetof_pattern.
        if let Some((ty, comps)) = maps.offsetof_pattern.get(e) {
            self.w.write_type_opt(s, Some(*ty));
            s.count(comps.len());
            let words: &[u32] =
                ListId::try_new(ast.exprs.get(e).a()).map_or(&[], |l| ast.lists.get(l));
            for c in comps {
                s.tag(offsetof_component::row(c));
                match *c {
                    OffsetofComponent::Field { name, start: _, end: _ } => {
                        self.w.write_sym(s, name);
                    }
                    OffsetofComponent::Index { index, start: _, end: _ } => {
                        let pos =
                            words.iter().position(|&x| x == index.raw()).unwrap_or(words.len());
                        s.uv(pos as u64);
                    }
                }
            }
        } else {
            self.w.write_type_opt(s, None);
            s.count(0);
        }
        // offsetof_layout.
        if let Some(steps) = maps.offsetof_layout.get(e) {
            s.count(steps.len());
            let words: &[u32] =
                ListId::try_new(ast.exprs.get(e).a()).map_or(&[], |l| ast.lists.get(l));
            for step in steps {
                s.tag(offsetof_step::row(step));
                match *step {
                    OffsetofStep::Offset(bytes) => {
                        s.uv(bytes);
                    }
                    OffsetofStep::Index { index, elem_size } => {
                        let pos =
                            words.iter().position(|&x| x == index.raw()).unwrap_or(words.len());
                        s.uv(pos as u64).uv(elem_size);
                    }
                }
            }
        } else {
            s.count(0);
        }
        // offsetof_designator.
        if let Some((ty, nodes)) = ast.exprs.offsetof_designator(e) {
            self.w.write_type_opt(s, Some(ty));
            s.count(nodes.len());
            for n in nodes {
                s.tag(offsetof_node::row(n));
                match *n {
                    OffsetofNode::Base { class } => self.write_tree_ref(s, class),
                    OffsetofNode::Field { field, start: _, end: _ } => {
                        self.write_tree_ref(s, field);
                    }
                    OffsetofNode::Index { position, start: _, end: _ } => {
                        s.uv(u64::from(position));
                    }
                }
            }
        } else {
            self.w.write_type_opt(s, None);
            s.count(0);
        }
        if maps.splice_args.contains(e) {
            s.indeterminate(Cause::Unsupported("ColdExprData/splice_args"));
        }
        // default_arg_rewritten.
        if let Some(&rebuilt) = maps.default_arg_rewritten.get(e) {
            s.opt(true);
            children.push(BuildTask::Expr { e: rebuilt, keep_paren: false, decayed: false });
        } else {
            s.opt(false);
        }
        // fp_round.
        if let Some(round) = maps.fp_round.get(e) {
            s.opt(true).tag(fp_round::row(round));
        } else {
            s.opt(false);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ColdTail {
    Member,
    ExplicitCast,
    UnresolvedConstruct,
    Other,
}

// ---------------------------------------------------------------------------
// Small pure helpers

fn write_local_place(s: &mut Stream, place: LocalPlace) {
    s.uv(REF_LOCAL_PLACE);
    match place {
        LocalPlace::Written { offset } => {
            s.uv(0).uv(u64::from(offset));
        }
        LocalPlace::Macro { inv_offset, inv_len, spelling_offset } => {
            s.uv(1).uv(u64::from(inv_offset)).uv(u64::from(inv_len)).uv(u64::from(spelling_offset));
        }
        LocalPlace::Implicit { anchor_offset, slot } => {
            s.uv(2).uv(u64::from(anchor_offset)).uv(u64::from(slot));
        }
    }
}

fn children_bounds_of(children: &[TreeNode]) -> Option<(u32, u32)> {
    let mut bounds: Option<(u32, u32)> = None;
    for c in children {
        bounds = union_bounds(bounds, c.bounds);
    }
    bounds
}

/// Resolves the direct callee `DeclId` of a call expression's callee operand
/// (through parentheses, implicit casts, and `&fn`).
fn resolve_call_callee(ast: &Ast, mut e: ExprId) -> Option<DeclId> {
    for _ in 0..64 {
        let n = ast.exprs.get(e);
        match n.kind() {
            ExprKind::ParenExpr | ExprKind::ImplicitCastExpr => {
                e = ExprId::try_new(n.a())?;
            }
            ExprKind::UnaryOperator if UnaryOp::from_u8(n.aux()) == Some(UnaryOp::AddrOf) => {
                e = ExprId::try_new(n.a())?;
            }
            ExprKind::DeclRefExpr => return DeclId::try_new(n.a()),
            ExprKind::MemberExpr => return DeclId::try_new(n.b()),
            _ => return None,
        }
    }
    None
}

fn write_non_odr(s: &mut Stream, aux: u8, cause: &'static str) {
    if let Some(u) = NonOdrUse::from_u8(aux) {
        s.tag(non_odr_use::row(&u));
    } else {
        s.uv(0).indeterminate(Cause::Unaccounted(cause));
    }
}

fn write_binary_op(s: &mut Stream, aux: u8, cause: &'static str) {
    if let Some(op) = BinaryOp::from_u8(aux) {
        s.tag(binary_op::row(&op));
    } else {
        s.uv(0).indeterminate(Cause::Unaccounted(cause));
    }
}

fn write_base_path(w: &mut Walk<'_>, s: &mut Stream, l: Option<ListId>) {
    let ast = w.ast;
    let steps: Vec<QualType> = match l {
        Some(l) => ast.lists.get(l).iter().map(|&i| ast.decls.base_spec(i).ty).collect(),
        None => Vec::new(),
    };
    w.write_types(s, &steps);
}

fn write_decl_name_word(w: &mut Walk<'_>, s: &mut Stream, raw: u32, cause: &'static str) {
    match crate::expr_dep::decl_name(w, raw) {
        Some((name, c)) => {
            s.name(&name).absorb(c);
        }
        None => {
            s.name(&slip_model::keys::Name::Anonymous).indeterminate(Cause::Unaccounted(cause));
        }
    }
}

fn push_child_word(s: &mut Stream, children: &mut Vec<BuildTask>, raw: u32, cause: &'static str) {
    if let Some(e) = ExprId::try_new(raw) {
        children.push(BuildTask::Expr { e, keep_paren: false, decayed: false });
    } else {
        s.uv(0).indeterminate(Cause::Unaccounted(cause));
    }
}

fn raw_list<I: RawId>(ast: &Ast, s: &mut Stream, raw: u32, cause: Cause) -> Vec<I> {
    let Some(l) = ListId::try_new(raw).filter(|l| l.index() as usize <= ast.lists.count() + 1)
    else {
        s.indeterminate(cause);
        return Vec::new();
    };
    let words = ast.lists.get(l);
    let mut out = Vec::with_capacity(words.len());
    for &w in words {
        match I::from_raw(w) {
            Some(x) => out.push(x),
            None => {
                s.indeterminate(cause);
            }
        }
    }
    out
}

fn stmt_list(ast: &Ast, s: &mut Stream, raw: u32, cause: Cause) -> Vec<StmtId> {
    raw_list(ast, s, raw, cause)
}

fn decl_list_raw(ast: &Ast, s: &mut Stream, raw: u32, cause: Cause) -> Vec<DeclId> {
    raw_list(ast, s, raw, cause)
}

fn expr_list_raw(ast: &Ast, s: &mut Stream, raw: u32, cause: Cause) -> Vec<ExprId> {
    raw_list(ast, s, raw, cause)
}

fn expr_has_cold_entry(ast: &Ast, e: ExprId) -> bool {
    let c = &ast.exprs.cold;
    c.member_extra.contains(e)
        || c.member_overload.contains(e)
        || c.designators.contains(e)
        || c.syntactic_list.contains(e)
        || c.array_trait.contains(e)
        || c.union_field.contains(e)
        || c.cast_written.contains(e)
        || c.offsetof_pattern.contains(e)
        || c.offsetof_layout.contains(e)
        || c.offsetof_designator.contains(e)
        || c.splice_args.contains(e)
        || c.default_arg_rewritten.contains(e)
        || c.fp_round.contains(e)
}

fn reads_paren(ast: &Ast, root: ExprId) -> bool {
    let mut e = root;
    loop {
        let n = ast.exprs.get(e);
        if n.kind() != ExprKind::ParenExpr {
            return e != root
                && matches!(
                    n.kind(),
                    ExprKind::DeclRefExpr
                        | ExprKind::MemberExpr
                        | ExprKind::UnresolvedLookupExpr
                        | ExprKind::UnresolvedMemberExpr
                        | ExprKind::DependentScopeDeclRefExpr
                        | ExprKind::CXXDependentScopeMemberExpr
                        | ExprKind::SubstNonTypeTemplateParmExpr
                        | ExprKind::SubstNonTypeTemplateParmPackExpr
                        | ExprKind::FunctionParmPackExpr
                );
        }
        match ExprId::try_new(n.a()) {
            Some(op) => e = op,
            None => return false,
        }
    }
}

fn is_written_reversed(ast: &Ast, a: ExprId, written: [ExprId; 2]) -> bool {
    let exprs = &ast.exprs;
    let mut todo = vec![a];
    let mut first = None;
    let mut frame = 0usize;
    let mut kids = Vec::new();
    while let Some(e) = todo.pop() {
        if written.contains(&e) {
            match first {
                None => first = Some(e),
                Some(f) if f != e => return f == written[1],
                Some(_) => {}
            }
            continue;
        }
        frame += 1;
        if frame > 256 {
            return false;
        }
        kids.clear();
        exprs.children_into(e, &ast.lists, &mut kids);
        if exprs.get(e).kind() == ExprKind::OpaqueValueExpr {
            kids.extend(exprs.opaque_source(e));
        }
        todo.extend(kids.iter().rev());
    }
    false
}

fn write_definition_bits(s: &mut Stream, defn: DefinitionBits) {
    const BITS: [DefinitionBits; 61] = [
        DefinitionBits::COMPLETE,
        DefinitionBits::ANONYMOUS,
        DefinitionBits::LAMBDA,
        DefinitionBits::AGGREGATE,
        DefinitionBits::POLYMORPHIC,
        DefinitionBits::ABSTRACT,
        DefinitionBits::EMPTY,
        DefinitionBits::STANDARD_LAYOUT,
        DefinitionBits::TRIVIALLY_COPYABLE,
        DefinitionBits::TRIVIAL_DEFAULT_CTOR,
        DefinitionBits::TRIVIAL_COPY_CTOR,
        DefinitionBits::TRIVIAL_MOVE_CTOR,
        DefinitionBits::TRIVIAL_COPY_ASSIGN,
        DefinitionBits::TRIVIAL_MOVE_ASSIGN,
        DefinitionBits::TRIVIAL_DTOR,
        DefinitionBits::LITERAL,
        DefinitionBits::STRUCTURAL,
        DefinitionBits::USER_DECLARED_CTOR,
        DefinitionBits::HAS_CONSTEXPR_CTOR,
        DefinitionBits::HAS_VARIANT_MEMBERS,
        DefinitionBits::HAS_MUTABLE_FIELDS,
        DefinitionBits::HAS_VIRTUAL_BASES,
        DefinitionBits::TRIVIALLY_RELOCATABLE,
        DefinitionBits::USER_DECLARED_COPY_CTOR,
        DefinitionBits::USER_DECLARED_MOVE_CTOR,
        DefinitionBits::USER_DECLARED_COPY_ASSIGN,
        DefinitionBits::USER_DECLARED_MOVE_ASSIGN,
        DefinitionBits::USER_DECLARED_DTOR,
        DefinitionBits::USER_PROVIDED_DEFAULT_CTOR,
        DefinitionBits::HAS_IN_CLASS_INIT,
        DefinitionBits::HAS_INHERITED_CTOR,
        DefinitionBits::HAS_INHERITED_ASSIGN,
        DefinitionBits::IMPLICIT_COPY_CTOR_CONST_PARAM,
        DefinitionBits::IMPLICIT_COPY_ASSIGN_CONST_PARAM,
        DefinitionBits::DEFAULTED_DEFAULT_CTOR_CONSTEXPR,
        DefinitionBits::NEEDS_OVL_COPY_CTOR,
        DefinitionBits::NEEDS_OVL_MOVE_CTOR,
        DefinitionBits::NEEDS_OVL_COPY_ASSIGN,
        DefinitionBits::NEEDS_OVL_MOVE_ASSIGN,
        DefinitionBits::NEEDS_OVL_DTOR,
        DefinitionBits::DEFAULTED_DEFAULT_CTOR_DELETED,
        DefinitionBits::DEFAULTED_COPY_CTOR_DELETED,
        DefinitionBits::DEFAULTED_MOVE_CTOR_DELETED,
        DefinitionBits::DEFAULTED_DTOR_DELETED,
        DefinitionBits::HAS_UNINIT_REF_OR_CONST,
        DefinitionBits::HAS_PRIVATE_FIELDS,
        DefinitionBits::HAS_PROTECTED_FIELDS,
        DefinitionBits::POD,
        DefinitionBits::CAN_CONST_DEFAULT_INIT,
        DefinitionBits::FINAL,
        DefinitionBits::LAMBDA_CAPTURES,
        DefinitionBits::HAS_FLEXIBLE_ARRAY_MEMBER,
        DefinitionBits::TRIVIAL_ABI,
        DefinitionBits::COPY_CTOR_FOR_CALL,
        DefinitionBits::MOVE_CTOR_FOR_CALL,
        DefinitionBits::DTOR_FOR_CALL,
        DefinitionBits::NONTRIVIAL_DEFAULT_CTOR,
        DefinitionBits::NONTRIVIAL_COPY_CTOR,
        DefinitionBits::NONTRIVIAL_MOVE_CTOR,
        DefinitionBits::NONTRIVIAL_COPY_ASSIGN,
        DefinitionBits::NONTRIVIAL_MOVE_ASSIGN,
    ];
    let mut word = FlagWord::new();
    for b in BITS {
        word = word.bit(defn.contains(b));
    }
    s.flags(word);
}

/// Ensures `pattern_origin` and `Row` stay referenced cleanly if needed.
const _: fn(&Ast, DeclId) -> DeclId = pattern_origin;
const _: fn(&Row) -> u32 = |r| r.tag;

#[cfg(test)]
mod tests {
    //! N-F2 (WP-185 fix round 6): a tree whose entity has no key takes the
    //! key's cause, or `key/none`, and no owner. No snippet gives an entity
    //! without a key (`TreeContext::entities` keys every entity it lists),
    //! so the walk's key is forced, as `records.rs`'s tests force one.

    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::ast::names::DeclNameView;
    use slip_model::keys::RuleTable;

    use super::{TreeContext, key_cause};
    use crate::keys::KeyRes;
    use crate::{Cause, Input};

    #[test]
    fn n_f2_a_tree_whose_entity_has_no_key_is_indeterminate() {
        let files = [("main.cpp", "int g(int);\nint h() { return g(1); }\n")];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let mut c = TreeContext::new(&input, p.unit().tokens(), &rules);
                let h = c
                    .entities()
                    .into_iter()
                    .find(|&d| {
                        p.ast.decls.get(d).kind() == DeclKind::Function
                            && matches!(p.ast.names.view(p.ast.decls.get(d).name()),
                            DeclNameView::Identifier(s) if p.ast.symbols().as_str(s) == "h")
                    })
                    .expect("h");
                // The honest tree: keyed, determinate.
                let honest = c.entity_tree(h);
                assert!(honest.cause.is_none());
                let e = c.walk.entity(h);
                let (owner, cause) = key_cause(&mut c.walk, e);
                assert!(owner.is_some() && cause.is_none());
                assert_eq!(honest.ident.owner, owner);
                // No key, no cause: `key/none`.
                // Height 0: the forced memo fits any depth (WP-208 keys a memo by height).
                c.walk.keys.insert(e, (KeyRes::None(None), 0));
                assert_eq!(key_cause(&mut c.walk, e), (None, Some(Cause::Unaccounted("key/none"))));
                let t = c.entity_tree(h);
                assert_eq!(t.cause, Some(Cause::Unaccounted("key/none")));
                assert_eq!(t.ident.owner, None);
                assert_eq!(
                    super::super::holed_at_places(&t, &[]).map(|_| ()),
                    Err(super::super::TreeError::Indeterminate(Cause::Unaccounted("key/none")))
                );
                // No key, with the walk's cause: that cause.
                let why = Cause::Unaccounted("key/test");
                c.walk.keys.insert(e, (KeyRes::None(Some(why)), 0));
                assert_eq!(key_cause(&mut c.walk, e), (None, Some(why)));
                assert_eq!(c.entity_tree(h).cause, Some(why));
            },
        )
        .expect("snippet parses");
    }
}
