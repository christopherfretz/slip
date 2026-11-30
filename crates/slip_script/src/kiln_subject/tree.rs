//! The written tree of a subject unit (`spec/api.md` §6.9, `docs/wp/WP-181.md`).
//!
//! Built lazily by **one** iterative walk of the AST on the first tree query
//! and never otherwise (`api.tree_built` is 0 for any transform that makes no
//! tree query).
//!
//! Each node is stored in a flat pre-order [`Vec<NodeEntry>`] of **16 bytes
//! per node** (`NODE_ENTRY_BYTES == 16`), with dense per-sort `Vec<u32>` lookup
//! tables and no per-node heap allocation: the children of node `i` are the
//! immediate subtrees spanning `i + 1 .. nodes[i].subtree_end`, already sorted
//! in source order of their first written token.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::mem::size_of;

use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, Defaulted, FriendTarget};
use slip_kiln::kiln::ast::expr::{BinaryOp, CastKind, ExprFlags, ExprKind, UnaryOp};
use slip_kiln::kiln::ast::expr_extent::WrittenExtents;
use slip_kiln::kiln::ast::names::{DeclNameKind, OverloadedOperator};
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::templates::{PatternMemInitArgs, Requirement, SpecKind};
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId, StmtId};
use slip_kiln::kiln::source::{Loc, SourceManager};
use slip_kiln::written::Role;

use super::KilnSubject;
use super::calls::Object;
use super::entities::{function_kind, template_kind, template_parm_kind, value_kind};
use crate::subject::{Declaration, Expression, Range, Reference, Value};
use crate::tree::{Op, Part, Syntax};
use crate::wire::Errc;

/// Size of one node entry in the parent map (cost guide: <= 16 bytes).
pub const NODE_ENTRY_BYTES: usize = size_of::<NodeEntry>();

const TAG_SHIFT: u32 = 29;
const NUM_MASK: u32 = (1 << TAG_SHIFT) - 1;
const NO_NODE: u32 = u32::MAX;

/// One node in the flat pre-order parent map (16 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct NodeEntry {
    /// Packed sort tag (top 3 bits) and subject number (low 29 bits).
    value: u32,
    /// Index of the parent in `Tree::nodes`, or `NO_NODE` for a root.
    parent: u32,
    /// Exclusive end index in `Tree::nodes` of this node's subtree.
    subtree_end: u32,
    /// `Syntax as u8`.
    syntax: u8,
    /// `Part as u8` (in its parent).
    part: u8,
    /// `Op as u8` (for operator expressions; `Op::None` otherwise).
    op: u8,
    /// Node flags (bit 0: template pattern node).
    flags: u8,
}

const _: () = assert!(size_of::<NodeEntry>() == 16);

/// Packs a [`Value`] into 32 bits (3-bit tag + 29-bit subject number),
/// returning [`Errc::LimitExceeded`] if the subject number overflows 29 bits.
#[inline]
pub fn try_pack_value(v: Value) -> Result<u32, Errc> {
    let num = v.number();
    if num > NUM_MASK {
        return Err(Errc::LimitExceeded);
    }
    Ok((u32::from(v.tag()) << TAG_SHIFT) | num)
}

#[inline]
fn unpack_value(raw: u32) -> Value {
    let tag = (raw >> TAG_SHIFT) as u8;
    let num = raw & NUM_MASK;
    Value::from_tag(tag, num).expect("invariant: Tree only stores valid node tags")
}

/// The parent map and syntax index for one subject unit.
#[derive(Debug)]
pub(super) struct Tree {
    /// All written nodes in pre-order (each parent's children in source order).
    nodes: Vec<NodeEntry>,
    /// Dense per-sort arena-number -> index in `nodes` (`NO_NODE` = absent).
    decl_idx: Vec<u32>,
    expr_idx: Vec<u32>,
    ref_idx: Vec<u32>,
    /// Node indices grouped by `Syntax`, each bucket sorted in source order of
    /// first written token (outermost first on tie).
    by_syntax: Vec<u32>,
    /// CSR offsets into `by_syntax` (`Syntax::COUNT + 1` entries).
    by_syntax_off: [u32; Syntax::COUNT + 1],
}

impl Tree {
    pub(super) fn has_expr(&self, n: u32) -> bool {
        self.expr_idx.get(n as usize).copied().is_some_and(|i| i != NO_NODE)
    }

    pub(super) fn has_decl(&self, n: u32) -> bool {
        self.decl_idx.get(n as usize).copied().is_some_and(|i| i != NO_NODE)
    }

    pub(super) fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Retained heap bytes: `(nodes_bytes, total_retained_bytes)`.
    pub(super) fn retained_bytes(&self) -> (usize, usize) {
        let nodes_bytes = self.nodes.capacity() * size_of::<NodeEntry>();
        let idx_bytes = (self.decl_idx.capacity()
            + self.expr_idx.capacity()
            + self.ref_idx.capacity()
            + self.by_syntax.capacity())
            * size_of::<u32>();
        (nodes_bytes, nodes_bytes + idx_bytes)
    }

    fn idx(&self, v: Value) -> Option<usize> {
        let raw = match v {
            Value::Declaration(Declaration(n)) => self.decl_idx.get(n as usize).copied(),
            Value::Expression(Expression(n)) => self.expr_idx.get(n as usize).copied(),
            Value::Reference(Reference(n)) => self.ref_idx.get(n as usize).copied(),
            Value::Entity(_) => None,
        }?;
        (raw != NO_NODE).then_some(raw as usize)
    }

    pub(super) fn iter_expressions(&self) -> impl Iterator<Item = u32> + '_ {
        self.nodes.iter().filter_map(|e| match unpack_value(e.value) {
            Value::Expression(Expression(n)) => Some(n),
            _ => None,
        })
    }
}

/// Temporary compact node used during the single build walk before flattening
/// into the 16-byte pre-order `Vec<NodeEntry>`. Uses intrusive sibling links
/// so there are zero per-node heap allocations.
#[derive(Clone, Copy)]
struct Draft {
    packed_value: u32,
    first: Loc,
    parent: u32,
    first_child: u32,
    next_sibling: u32,
    syntax: u8,
    part: u8,
    op: u8,
    /// Set when this node is a template pattern (`part == Part::Pattern`) so
    /// its end loc / start loc are computed cleanly without conflating with
    /// the enclosing `template_declaration`.
    flags: u8,
}

const DRAFT_PATTERN: u8 = 1;

/// Compact bitset for arena deduplication during the single walk.
struct Bits(Vec<u64>);

impl Bits {
    fn new(len: usize) -> Bits {
        Bits(vec![0; len / 64 + 2])
    }

    fn insert(&mut self, i: u32) -> bool {
        let (w, b) = (i as usize / 64, 1u64 << (i % 64));
        if w >= self.0.len() {
            self.0.resize(w + 1, 0);
        }
        let fresh = self.0[w] & b == 0;
        self.0[w] |= b;
        fresh
    }

    fn contains(&self, i: u32) -> bool {
        let (w, b) = (i as usize / 64, 1u64 << (i % 64));
        self.0.get(w).is_some_and(|&word| word & b != 0)
    }
}

/// One work item on the explicit walk stack (no recursion over AST depth).
#[derive(Clone, Copy)]
enum Walk {
    Decl {
        d: DeclId,
        parent: Option<u32>,
        part: Part,
    },
    /// The pattern declaration of a template wrapper (SF3): emitted directly
    /// under its `template_declaration` parent without calling `as_written`.
    Pattern {
        d: DeclId,
        parent: u32,
    },
    /// Range-for loop variable (W9): walked without its implicit `*__begin`
    /// initializer.
    LoopVar {
        d: DeclId,
        parent: u32,
        part: Part,
    },
    Stmt {
        s: StmtId,
        owner: u32,
        part: Part,
    },
    Expr {
        e: ExprId,
        owner: u32,
        part: Part,
    },
}

/// Whether `d` is an explicit instantiation declaration or definition.
fn is_explicit_inst(ast: &Ast, d: DeclId) -> bool {
    let spec = ast
        .spec_info(d)
        .map(|(_, s)| s.kind)
        .or_else(|| ast.member_spec_info(d).map(|(_, m)| m.kind));
    matches!(
        spec,
        Some(
            SpecKind::ExplicitInstantiationDeclaration | SpecKind::ExplicitInstantiationDefinition
        )
    )
}

/// O((S + Q) log(S + Q)) sweep-line finding, for each query `(q_loc, q_id)`,
/// the innermost span `(lo, end, idx)` with `lo <= q_loc <= end` (preferring
/// strictly later `lo`, then strictly earlier `end`, then largest `idx`).
fn sweep_innermost(
    sm: &SourceManager,
    spans: &mut [(Loc, Loc, u32)],
    queries: &mut [(Loc, usize)],
    out_len: usize,
) -> Vec<Option<u32>> {
    let mut owners = vec![None; out_len];
    if spans.is_empty() || queries.is_empty() {
        return owners;
    }
    spans.sort_by(|a, b| {
        super::unit_order(sm, a.0, b.0)
            .then_with(|| super::unit_order(sm, b.1, a.1))
            .then(a.2.cmp(&b.2))
    });
    queries.sort_by(|a, b| super::unit_order(sm, a.0, b.0).then(a.1.cmp(&b.1)));

    let mut open: Vec<(Loc, Loc, u32)> = Vec::new();
    let mut sp = 0usize;
    for &(q_loc, q_id) in queries.iter() {
        while sp < spans.len() && super::unit_order(sm, spans[sp].0, q_loc) != Ordering::Greater {
            let s = spans[sp];
            sp += 1;
            if super::unit_order(sm, s.1, q_loc) != Ordering::Less {
                open.push(s);
            }
        }
        while let Some(&(_, end, _)) = open.last() {
            if super::unit_order(sm, end, q_loc) == Ordering::Less {
                open.pop();
            } else {
                break;
            }
        }
        owners[q_id] = open.last().map(|&(_, _, idx)| idx);
    }
    owners
}

/// Temporary builder state for [`KilnSubject::build_tree`].
struct Builder<'a, 'u> {
    subj: &'a KilnSubject<'u>,
    drafts: Vec<Draft>,
    seen_decl: Bits,
    seen_expr: Bits,
    seen_stmt: Bits,
    seen_ref: Bits,
    /// Map from `WrittenRef::first.to_raw()` to live `Reference` indices whose
    /// `Role` is `Role::Nns` (qualifier components of a qualified name).
    nns_by_first: HashMap<u32, Vec<u32>>,
    stack: Vec<Walk>,
}

impl<'a, 'u> Builder<'a, 'u> {
    fn new(subj: &'a KilnSubject<'u>) -> Self {
        let ast = subj.ast();
        let mut nns_by_first: HashMap<u32, Vec<u32>> = HashMap::new();
        for (i, r_idx) in subj.reference_first_entries() {
            let wr = &subj.refs[r_idx as usize];
            if wr.role == Role::Nns {
                nns_by_first.entry(wr.first.to_raw()).or_default().push(i);
            }
        }
        Builder {
            subj,
            drafts: Vec::new(),
            seen_decl: Bits::new(ast.decls.len()),
            seen_expr: Bits::new(ast.exprs.len()),
            seen_stmt: Bits::new(ast.stmts.len()),
            seen_ref: Bits::new(subj.reference_count()),
            nns_by_first,
            stack: Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments, reason = "compact draft node construction")]
    fn add_node(
        &mut self,
        value: Value,
        parent: Option<u32>,
        syntax: Syntax,
        part: Part,
        op: Op,
        first: Loc,
        flags: u8,
    ) -> Result<u32, Errc> {
        let packed_value = try_pack_value(value)?;
        let id = u32::try_from(self.drafts.len()).map_err(|_| Errc::LimitExceeded)?;
        if id == NO_NODE {
            return Err(Errc::LimitExceeded);
        }
        let parent_raw = parent.unwrap_or(NO_NODE);
        let next_sibling = if let Some(p) = parent {
            let prev_first = self.drafts[p as usize].first_child;
            self.drafts[p as usize].first_child = id;
            prev_first
        } else {
            NO_NODE
        };
        self.drafts.push(Draft {
            packed_value,
            first,
            parent: parent_raw,
            first_child: NO_NODE,
            next_sibling,
            syntax: syntax as u8,
            part: if parent.is_some() { part as u8 } else { Part::None as u8 },
            op: op as u8,
            flags,
        });
        Ok(id)
    }

    fn attach_ref(&mut self, r: Reference, parent: u32, part: Part) -> Result<(), Errc> {
        if !self.seen_ref.insert(r.0) {
            return Ok(());
        }
        let (first, _) = self.subj.reference_locs(r);
        self.add_node(Value::Reference(r), Some(parent), Syntax::None, part, Op::None, first, 0)?;
        Ok(())
    }

    fn attach_expr_refs(&mut self, e: ExprId, node_id: u32) -> Result<(), Errc> {
        let Some(entry_idx) = self.subj.reference_index(e) else { return Ok(()) };
        let wr = &self.subj.refs[entry_idx as usize];
        if let Some(r) = self.subj.reference_at(wr.name.lo) {
            self.attach_ref(r, node_id, Part::Name)?;
        }
        if let Some(nns_refs) = self.nns_by_first.get(&wr.first.to_raw()).cloned() {
            for r_id in nns_refs {
                self.attach_ref(Reference(r_id), node_id, Part::Specifiers)?;
            }
        }
        Ok(())
    }

    fn drain_stack(&mut self) -> Result<(), Errc> {
        while let Some(item) = self.stack.pop() {
            match item {
                Walk::Decl { d, parent, part } => self.visit_decl(d, parent, part, false, false)?,
                Walk::Pattern { d, parent } => {
                    self.visit_decl(d, Some(parent), Part::Pattern, true, false)?;
                }
                Walk::LoopVar { d, parent, part } => {
                    self.visit_decl(d, Some(parent), part, false, true)?;
                }
                Walk::Stmt { s, owner, part } => self.visit_stmt(s, owner, part),
                Walk::Expr { e, owner, part } => self.visit_expr(e, owner, part)?,
            }
        }
        Ok(())
    }

    fn run(mut self) -> Result<Tree, Errc> {
        let ast = self.subj.ast();
        // Seed top-level declarations from the translation unit in reverse
        // order so popping visits them left-to-right.
        let members: Vec<DeclId> = ast.decls.members(ast.tu).collect();
        for m in members.into_iter().rev() {
            self.stack.push(Walk::Decl { d: m, parent: None, part: Part::None });
        }
        self.drain_stack()?;

        // W8: attach any written explicit instantiations that were not members
        // of their lexical namespace list (e.g. already implicitly instantiated
        // or explicit member instantiations `template void X<int>::f();`).
        self.attach_remaining_explicit_insts()?;

        // W8: attach written template parameters from out-of-line enclosing
        // template heads (`template<class T> void X<T>::f() {}`).
        self.attach_out_of_line_template_params()?;

        // MF1: attach remaining live references (type/base/mem-init/qualifier/
        // template references not already attached as a DeclRefExpr/MemberExpr
        // name) via O((R + S) log) sweep-line with an open-span stack.
        self.attach_remaining_refs()?;

        Ok(self.flatten())
    }

    fn visit_decl(
        &mut self,
        d: DeclId,
        parent: Option<u32>,
        part: Part,
        is_pattern: bool,
        skip_var_init: bool,
    ) -> Result<(), Errc> {
        let s = self.subj;
        let ast = s.ast();
        let d = if is_pattern { d } else { s.as_written(d) };
        if !self.seen_decl.insert(d.index()) {
            return Ok(());
        }
        let explicit_inst = is_explicit_inst(ast, d);
        if d != ast.tu && !explicit_inst && s.instantiated_or_implicit(d) {
            return Ok(());
        }
        let k = s.kind(d);

        // Explicit instantiation declaration/definition (W8): emit as a single
        // `other_declaration` node without walking instantiated members/body.
        if explicit_inst {
            if ast.decl_extent(d).is_none() {
                return Ok(());
            }
            let first = s.decl_first_loc(d, false);
            let node_id = self.add_node(
                Value::Declaration(Declaration(d.index())),
                parent,
                Syntax::OtherDeclaration,
                part,
                Op::None,
                first,
                0,
            )?;
            if let Some(args) = ast.templates.args_as_written(d) {
                let mut work = Vec::new();
                self.collect_targ_exprs(args, node_id, Part::Specifiers, &mut work);
                self.stack.extend(work.into_iter().rev());
            }
            return Ok(());
        }

        // Transparent declaration wrappers: descend directly under the same
        // parent and part.
        match k {
            DeclKind::LinkageSpec | DeclKind::Export => {
                let members: Vec<DeclId> = ast.decls.members(d).collect();
                for m in members.into_iter().rev() {
                    self.stack.push(Walk::Decl { d: m, parent, part });
                }
                return Ok(());
            }
            DeclKind::Friend => {
                match slip_kiln::written::friend_target(ast, d) {
                    FriendTarget::Decl(x) | FriendTarget::Type { owned_tag: Some(x), .. } => {
                        self.stack.push(Walk::Decl { d: x, parent, part });
                    }
                    FriendTarget::Type { owned_tag: None, .. } => {}
                }
                return Ok(());
            }
            DeclKind::Empty
            | DeclKind::AccessSpec
            | DeclKind::RequiresExprBody
            | DeclKind::UsingShadow
            | DeclKind::ConstructorUsingShadow
            | DeclKind::UsingPack
            | DeclKind::UnresolvedUsingIfExists
            | DeclKind::Label
            | DeclKind::ContractResultName
            | DeclKind::LifetimeExtendedTemporary
            | DeclKind::ImplicitParam
            | DeclKind::ImplicitConceptSpecialization
            | DeclKind::TemplateParamObject
            | DeclKind::FriendTemplate
            | DeclKind::ConstevalBlock => return Ok(()),
            _ => {}
        }

        // Filter out non-written declarations. Parameters and template
        // parameters are written whenever their enclosing declaration is
        // reached by the walk; patterns share their template's extent row;
        // all other declarations must have a written declaration-extent row.
        let is_param = k == DeclKind::ParmVar || template_parm_kind(k);
        if !is_param && !is_pattern && !s.written(d) {
            return Ok(());
        }

        let syntax = s.decl_syntax(d);
        let first = s.decl_first_loc(d, is_pattern);
        let flags = if is_pattern { DRAFT_PATTERN } else { 0 };
        let node_id = self.add_node(
            Value::Declaration(Declaration(d.index())),
            parent,
            syntax,
            part,
            Op::None,
            first,
            flags,
        )?;

        let mut work: Vec<Walk> = Vec::new();
        self.collect_decl_children(d, node_id, syntax, skip_var_init, &mut work);
        self.stack.extend(work.into_iter().rev());
        Ok(())
    }

    fn collect_decl_children(
        &mut self,
        d: DeclId,
        owner: u32,
        syntax: Syntax,
        skip_var_init: bool,
        work: &mut Vec<Walk>,
    ) {
        let s = self.subj;
        let ast = s.ast();
        let decls = &ast.decls;
        let k = s.kind(d);

        // SF3: primary templates are wrappers around their pattern (`part::pattern`).
        if let Some(t) = ast.template_info(d) {
            let list = ast.templates.param_list(t.params);
            for p in ast.lists.iter::<DeclId>(list.params) {
                work.push(Walk::Decl { d: p, parent: Some(owner), part: Part::TemplateParameters });
            }
            // W7: template head requires-clause.
            if let Some(req) = list.requires {
                work.push(Walk::Expr { e: req, owner, part: Part::Specifiers });
            }
            if k == DeclKind::Concept
                && let Some(c) = t.constraint
            {
                work.push(Walk::Expr { e: c, owner, part: Part::Initializer });
            }
            if let Some(pat) = t.pattern {
                work.push(Walk::Pattern { d: pat, parent: owner });
            }
            return;
        }

        // Partial specializations have no separate pattern DeclId in Kiln; walk
        // their head params, head requires-clause, written partial-spec args,
        // and body/initializer directly on the `template_declaration`.
        if let Some((_, pi)) = ast.partial_spec_info(d) {
            let list = ast.templates.param_list(pi.params);
            for p in ast.lists.iter::<DeclId>(list.params) {
                work.push(Walk::Decl { d: p, parent: Some(owner), part: Part::TemplateParameters });
            }
            if let Some(req) = list.requires {
                work.push(Walk::Expr { e: req, owner, part: Part::Specifiers });
            }
            let args = ast.templates.args_as_written(d).unwrap_or(pi.args);
            self.collect_targ_exprs(args, owner, Part::Specifiers, work);
        }

        // Template parameter children: default argument (NTTP) and nested
        // template parameter list (TTP). Note: `pi.constraint` (`template<C T>`)
        // is a `type-constraint` (synthetic `ConceptSpecializationExpr` with
        // implicit first arg `T`), not a written expression; its reference `C`
        // attaches to the parameter under `Part::Specifiers`.
        if template_parm_kind(k) {
            if let Some(arg) = ast.templates.defaults.get(d)
                && let slip_kiln::kiln::ast::types::ArgView::Expr { expr, .. } = arg.view()
            {
                work.push(Walk::Expr { e: expr, owner, part: Part::Initializer });
            }
            if let Some(pi) = ast.template_parm(d)
                && let Some(pl_id) = pi.params
            {
                let list = ast.templates.param_list(pl_id);
                for p in ast.lists.iter::<DeclId>(list.params) {
                    work.push(Walk::Decl {
                        d: p,
                        parent: Some(owner),
                        part: Part::TemplateParameters,
                    });
                }
                if let Some(req) = list.requires {
                    work.push(Walk::Expr { e: req, owner, part: Part::Specifiers });
                }
            }
            return;
        }

        if function_kind(k) || k == DeclKind::CXXDeductionGuide {
            self.collect_function_children(d, owner, work);
        } else if k == DeclKind::ParmVar {
            if let Some(e) = decls.param(d).and_then(|p| p.default_arg) {
                work.push(Walk::Expr { e, owner, part: Part::Initializer });
            }
        } else if let Some(v) = decls.var(d) {
            if !skip_var_init && let Some(e) = v.init {
                work.push(Walk::Expr { e, owner, part: Part::Initializer });
            }
        } else if let Some(f) = decls.field(d) {
            if let Some(e) = f.init {
                work.push(Walk::Expr { e, owner, part: Part::Initializer });
            }
        } else if let Some(x) = decls.enumerator(d) {
            if let Some(e) = x.init {
                work.push(Walk::Expr { e, owner, part: Part::Initializer });
            }
        } else if let Some(sa) = decls.static_assert(d) {
            work.push(Walk::Expr { e: sa.cond, owner, part: Part::Condition });
            if let Some(msg) = sa.message {
                work.push(Walk::Expr { e: msg, owner, part: Part::Operand });
            }
        } else if decls.member_list(d).is_some() {
            let member_part = match syntax {
                Syntax::EnumDefinition => Part::Enumerators,
                _ => Part::Members,
            };
            for m in decls.members(d) {
                work.push(Walk::Decl { d: m, parent: Some(owner), part: member_part });
            }
        }
    }

    fn collect_function_children(&mut self, fdecl: DeclId, owner: u32, work: &mut Vec<Walk>) {
        let ast = self.subj.ast();
        let Some(f) = ast.decls.function(fdecl) else { return };
        for p in ast.lists.iter::<DeclId>(f.params) {
            work.push(Walk::Decl { d: p, parent: Some(owner), part: Part::Parameters });
        }
        // W7: trailing requires-clause (`void f(T t) requires (...)`).
        if let Some(&req) = ast.templates.trailing_requires.get(fdecl) {
            work.push(Walk::Expr { e: req, owner, part: Part::Specifiers });
        }
        // Non-template constructor mem-initializers.
        for init in ast.ctor_inits(fdecl).filter(|i| i.is_written()) {
            work.push(Walk::Expr { e: init.init, owner, part: Part::MemberInitializers });
        }
        // W6: constructor mem-initializers of a template pattern (Kiln WP-3026).
        if let Some(pm) = ast.pattern_mem_inits(fdecl) {
            for init in &pm.inits {
                match &init.init {
                    PatternMemInitArgs::Paren { args, .. } => {
                        for &a in args {
                            work.push(Walk::Expr { e: a, owner, part: Part::MemberInitializers });
                        }
                    }
                    PatternMemInitArgs::List(l) => {
                        work.push(Walk::Expr { e: *l, owner, part: Part::MemberInitializers });
                    }
                }
            }
        }
        if f.spec.defaulted() == Defaulted::No
            && let Some(b) = f.body
        {
            work.push(Walk::Stmt { s: b, owner, part: Part::Statements });
        }
    }

    /// Walks statements transparently (API-T2 will turn them into nodes):
    /// expressions and local declarations attach directly to `owner` under
    /// `part` (`Part::Statements`).
    #[allow(clippy::too_many_lines, reason = "one arm per StmtKind")]
    fn visit_stmt(&mut self, s: StmtId, owner: u32, part: Part) {
        if !self.seen_stmt.insert(s.index()) {
            return;
        }
        let ast = self.subj.ast();
        let stmts = &ast.stmts;
        let lists = &ast.lists;
        let mut work: Vec<Walk> = Vec::new();
        let push_st = |st: Option<StmtId>, work: &mut Vec<Walk>| {
            if let Some(st) = st {
                work.push(Walk::Stmt { s: st, owner, part });
            }
        };
        let push_ex = |ex: Option<ExprId>, work: &mut Vec<Walk>| {
            if let Some(ex) = ex {
                work.push(Walk::Expr { e: ex, owner, part });
            }
        };
        let push_var = |d: Option<DeclId>, work: &mut Vec<Walk>| {
            if let Some(d) = d {
                work.push(Walk::Decl { d, parent: Some(owner), part });
            }
        };
        match stmts.get(s).kind() {
            StmtKind::CompoundStmt => {
                for c in lists.iter::<StmtId>(stmts.compound_body(s)) {
                    work.push(Walk::Stmt { s: c, owner, part });
                }
            }
            StmtKind::DeclStmt => {
                for d in lists.iter::<DeclId>(stmts.decl_stmt_decls(s)) {
                    work.push(Walk::Decl { d, parent: Some(owner), part });
                }
            }
            StmtKind::ExprStmt => push_ex(Some(stmts.expr_stmt_expr(s)), &mut work),
            StmtKind::IfStmt => {
                let i = *stmts.if_data(s);
                push_st(i.init, &mut work);
                // W1: when `cond_var` is present, `cond` is its implicit use.
                if i.cond_var.is_some() {
                    push_var(i.cond_var, &mut work);
                } else {
                    push_ex(i.cond, &mut work);
                }
                push_st(i.then, &mut work);
                push_st(i.els, &mut work);
            }
            StmtKind::SwitchStmt => {
                let w = *stmts.switch_data(s);
                push_st(w.init, &mut work);
                // W1: when `cond_var` is present, `cond` is its implicit use.
                if w.cond_var.is_some() {
                    push_var(w.cond_var, &mut work);
                } else {
                    push_ex(Some(w.cond), &mut work);
                }
                push_st(Some(w.body), &mut work);
            }
            StmtKind::CaseStmt => {
                let c = *stmts.case_data(s);
                push_ex(Some(c.lhs), &mut work);
                push_ex(c.rhs, &mut work);
                push_st(Some(c.sub), &mut work);
            }
            StmtKind::DefaultStmt => push_st(Some(stmts.default_sub(s)), &mut work),
            StmtKind::LabelStmt => push_st(Some(stmts.sub_stmt(s)), &mut work),
            StmtKind::AttributedStmt => {
                push_st(Some(stmts.sub_stmt(s)), &mut work);
            }
            StmtKind::WhileStmt | StmtKind::ForStmt | StmtKind::DoStmt => {
                let l = *stmts.loop_data(s);
                push_st(l.init, &mut work);
                // W1: when `cond_var` is present, `cond` is its implicit use.
                if l.cond_var.is_some() {
                    push_var(l.cond_var, &mut work);
                } else {
                    push_ex(l.cond, &mut work);
                }
                push_ex(l.inc, &mut work);
                push_st(l.body, &mut work);
            }
            StmtKind::CXXForRangeStmt => {
                let r = *stmts.range_for_data(s);
                push_st(r.init, &mut work);
                // W9: walk the loop variable without its implicit `*__begin`
                // initializer.
                work.push(Walk::LoopVar { d: r.loop_var, parent: owner, part });
                push_ex(ast.decls.var(r.range).and_then(|v| v.init), &mut work);
                push_st(Some(r.body), &mut work);
            }
            StmtKind::CXXExpansionStmt => {
                let x = *stmts.expansion_data(s);
                push_st(x.init, &mut work);
                for e in lists.iter::<ExprId>(x.exprs) {
                    work.push(Walk::Expr { e, owner, part });
                }
                push_ex(x.range_init, &mut work);
                push_st(Some(x.body), &mut work);
            }
            StmtKind::ReturnStmt => push_ex(stmts.return_value(s), &mut work),
            StmtKind::IndirectGotoStmt => {
                push_ex(Some(stmts.indirect_goto_target(s)), &mut work);
            }
            StmtKind::ContractAssertStmt => push_ex(Some(stmts.contract_cond(s)), &mut work),
            StmtKind::CoreturnStmt => push_ex(stmts.coreturn_operand(s), &mut work),
            StmtKind::CoroutineBodyStmt => {
                push_st(Some(stmts.coroutine_body(s).body), &mut work);
            }
            StmtKind::CXXTryStmt => {
                push_st(Some(stmts.try_block(s)), &mut work);
                for h in lists.iter::<StmtId>(stmts.try_handlers(s)) {
                    work.push(Walk::Stmt { s: h, owner, part });
                }
            }
            StmtKind::CXXCatchStmt => {
                if let Some(d) = stmts.catch_var(s) {
                    work.push(Walk::Decl { d, parent: Some(owner), part });
                }
                push_st(Some(stmts.catch_block(s)), &mut work);
            }
            StmtKind::GCCAsmStmt => {
                for o in stmts.asm_operands(s) {
                    work.push(Walk::Expr { e: o.expr, owner, part });
                }
            }
            StmtKind::NullStmt
            | StmtKind::BreakStmt
            | StmtKind::ContinueStmt
            | StmtKind::GotoStmt => {}
        }
        self.stack.extend(work.into_iter().rev());
    }

    fn visit_expr(&mut self, e: ExprId, owner: u32, part: Part) -> Result<(), Errc> {
        let s = self.subj;
        let ast = s.ast();
        let exprs = &ast.exprs;

        // Unwrap compiler-added transparent wrappers; never unwrap ParenExpr!
        let Some(e) = s.unwrap_written_expr(e) else { return Ok(()) };

        if !self.seen_expr.insert(e.index()) {
            return Ok(());
        }

        // W4: drop any `InitListExpr` with no written braces of its own
        // (designated sub-list, compiler-synthesized empty list with invalid
        // locs, or brace-elided sub-aggregate with `rbrace == lbrace`), passing
        // any written children straight through to `owner` under `part`.
        let n = exprs.get(e);
        if n.kind() == ExprKind::InitListExpr {
            let no_written_braces = n.has(ExprFlags::DESIGNATED)
                || !n.loc().is_valid()
                || exprs.end_loc(e).is_none_or(|r| !r.is_valid() || r == n.loc());
            if no_written_braces {
                let list = exprs.syntactic_list(e).unwrap_or(e);
                let inits: Vec<ExprId> =
                    ast.lists.iter::<ExprId>(exprs.init_list_inits(list)).collect();
                for c in inits.into_iter().rev() {
                    self.stack.push(Walk::Expr { e: c, owner, part });
                }
                return Ok(());
            }
        }

        let (syntax, op) = s.classify_expr(e);
        let first = s.expr_first_loc(e);
        let node_id = self.add_node(
            Value::Expression(Expression(e.index())),
            Some(owner),
            syntax,
            part,
            op,
            first,
            0,
        )?;

        let mut work: Vec<Walk> = Vec::new();
        self.collect_expr_children(e, node_id, syntax, &mut work)?;
        self.stack.extend(work.into_iter().rev());
        Ok(())
    }

    #[allow(clippy::too_many_lines, reason = "one arm per ExprKind")]
    fn collect_expr_children(
        &mut self,
        expr: ExprId,
        node_id: u32,
        syntax: Syntax,
        work: &mut Vec<Walk>,
    ) -> Result<(), Errc> {
        let subj = self.subj;
        let ast = subj.ast();
        let exprs = &ast.exprs;
        let node = exprs.get(expr);
        let push = |child: ExprId, part: Part, work: &mut Vec<Walk>| {
            work.push(Walk::Expr { e: child, owner: node_id, part });
        };

        match node.kind() {
            ExprKind::IntegerLiteral
            | ExprKind::FloatingLiteral
            | ExprKind::CharacterLiteral
            | ExprKind::StringLiteral
            | ExprKind::CXXBoolLiteralExpr
            | ExprKind::CXXNullPtrLiteralExpr
            | ExprKind::UserDefinedLiteral
            | ExprKind::ImaginaryLiteral
            | ExprKind::EmbedExpr
            | ExprKind::GNUNullExpr
            | ExprKind::CXXThisExpr
            | ExprKind::PredefinedExpr
            | ExprKind::SourceLocExpr
            | ExprKind::SizeOfPackExpr
            | ExprKind::IntegerPackExpr
            | ExprKind::CXXScalarValueInitExpr => {}

            ExprKind::DeclRefExpr => {
                self.attach_expr_refs(expr, node_id)?;
                if let Some(extra) = exprs.decl_ref_extra(expr)
                    && let Some(targs) = extra.template_args
                {
                    self.collect_targ_exprs(targs, node_id, Part::TemplateArguments, work);
                }
            }
            ExprKind::UnresolvedLookupExpr
            | ExprKind::DependentScopeDeclRefExpr
            | ExprKind::FunctionParmPackExpr => {
                if let Some(&targs) = ast.templates.expr_targs.get(expr) {
                    self.collect_targ_exprs(targs, node_id, Part::TemplateArguments, work);
                }
            }
            ExprKind::MemberExpr => {
                if syntax == Syntax::MemberAccess {
                    // W3: unwrap transparent user `operator->` chain on the base.
                    let base = subj.unwrap_arrow_chain(exprs.operand(expr));
                    push(base, Part::Object, work);
                }
                self.attach_expr_refs(expr, node_id)?;
                if let Some(name) = ast.member_access_name(expr)
                    && let Some(targs) = name.template_args
                {
                    self.collect_targ_exprs(targs, node_id, Part::TemplateArguments, work);
                }
            }
            ExprKind::UnresolvedMemberExpr | ExprKind::CXXDependentScopeMemberExpr => {
                if syntax == Syntax::MemberAccess
                    && let Some(base) = exprs.first_child(expr, &ast.lists)
                {
                    let base = subj.unwrap_arrow_chain(base);
                    push(base, Part::Object, work);
                }
                if let Some(&targs) = ast.templates.expr_targs.get(expr) {
                    self.collect_targ_exprs(targs, node_id, Part::TemplateArguments, work);
                }
            }
            ExprKind::CallExpr | ExprKind::CXXMemberCallExpr => {
                let xobj = subj.explicit_object(expr);
                push(exprs.callee(expr), Part::Callee, work);
                let mut args = ast.lists.iter::<ExprId>(exprs.call_args(expr));
                if let Some(kind) = xobj
                    && let Some(first_arg) = args.next()
                    && kind == Object::Before
                {
                    // W3 & W10: unwrap user `operator->` (if any); implicit `*`
                    // on `this->get()` / `p->get()` is stripped by
                    // `unwrap_written_expr`.
                    let obj = subj.unwrap_arrow_chain(first_arg);
                    push(obj, Part::Object, work);
                }
                for a in args {
                    if exprs.get(a).kind() != ExprKind::CXXDefaultArgExpr {
                        push(a, Part::Arguments, work);
                    }
                }
            }
            ExprKind::CXXOperatorCallExpr => {
                let oo = exprs.operator_call_op(expr);
                let args: Vec<ExprId> = ast
                    .lists
                    .iter::<ExprId>(exprs.call_args(expr))
                    .filter(|&a| exprs.get(a).kind() != ExprKind::CXXDefaultArgExpr)
                    .collect();
                match syntax {
                    Syntax::Call => {
                        if let Some((&callee, rest)) = args.split_first() {
                            push(callee, Part::Callee, work);
                            for &a in rest {
                                push(a, Part::Arguments, work);
                            }
                        }
                    }
                    Syntax::Subscript => {
                        if let Some((&obj, rest)) = args.split_first() {
                            push(obj, Part::Object, work);
                            for &a in rest {
                                push(a, Part::Arguments, work);
                            }
                        }
                    }
                    Syntax::Unary => {
                        // Ignore postfix `++`/`--` synthetic dummy `int` arg.
                        let _ = oo;
                        if let Some(&a0) = args.first() {
                            push(a0, Part::Operand, work);
                        }
                    }
                    Syntax::Binary | Syntax::Assignment => {
                        if let Some(&lhs) = args.first() {
                            push(lhs, Part::Left, work);
                        }
                        if let Some(&rhs) = args.get(1) {
                            push(rhs, Part::Right, work);
                        }
                    }
                    _ => {}
                }
            }
            ExprKind::CXXRewrittenBinaryOperator => {
                let (_, list) = exprs.rewritten_written(expr);
                let mut it = ast.lists.iter::<ExprId>(list);
                if let Some(lhs) = it.next() {
                    push(lhs, Part::Left, work);
                }
                if let Some(rhs) = it.next() {
                    push(rhs, Part::Right, work);
                }
            }
            ExprKind::UnaryOperator
            | ExprKind::ParenExpr
            | ExprKind::CStyleCastExpr
            | ExprKind::CXXStaticCastExpr
            | ExprKind::CXXConstCastExpr
            | ExprKind::CXXReinterpretCastExpr
            | ExprKind::CXXDynamicCastExpr
            | ExprKind::BuiltinBitCastExpr => {
                push(exprs.operand(expr), Part::Operand, work);
            }
            ExprKind::BinaryOperator => {
                let [lhs, rhs] = exprs.operands(expr);
                push(lhs, Part::Left, work);
                push(rhs, Part::Right, work);
            }
            ExprKind::CompoundAssignOperator => {
                let lhs = ExprId::new(node.a());
                let rhs = exprs.compound_assign(expr).rhs;
                push(lhs, Part::Left, work);
                push(rhs, Part::Right, work);
            }
            ExprKind::ConditionalOperator => {
                let cond = ExprId::new(node.a());
                let [then_e, else_e] = exprs.cond_arms(expr);
                push(cond, Part::Condition, work);
                push(then_e, Part::ThenBranch, work);
                push(else_e, Part::ElseBranch, work);
            }
            // W2: GNU `a ?: b` stores `[common, cond_over_opaque, true_over_opaque, false_arm]`.
            ExprKind::BinaryConditionalOperator => {
                let [common, _, _, false_arm] = exprs.binary_conditional_operands(expr, &ast.lists);
                push(common, Part::Condition, work);
                push(false_arm, Part::ElseBranch, work);
            }
            ExprKind::ArraySubscriptExpr => {
                let [base, idx] = exprs.operands(expr);
                push(base, Part::Object, work);
                push(idx, Part::Arguments, work);
            }
            // SF6: functional-cast constructions (`T(a, b)`, `N::T{a}`, `N::T(a, b)`)
            // flatten their inner unwritten construction / brace list / paren list
            // directly into `Part::Arguments`.
            ExprKind::CXXFunctionalCastExpr => {
                let op_e = exprs.operand(expr);
                if syntax == Syntax::Construction {
                    let inner = subj.unwrap_transparent_only(op_e);
                    match exprs.get(inner).kind() {
                        ExprKind::CXXConstructExpr if exprs.end_loc(inner).is_none() => {
                            for a in ast.lists.iter::<ExprId>(exprs.construct_args(inner)) {
                                if exprs.get(a).kind() != ExprKind::CXXDefaultArgExpr {
                                    push(a, Part::Arguments, work);
                                }
                            }
                        }
                        ExprKind::InitListExpr => {
                            let list = exprs.syntactic_list(inner).unwrap_or(inner);
                            for a in ast.lists.iter::<ExprId>(exprs.init_list_inits(list)) {
                                push(a, Part::Arguments, work);
                            }
                        }
                        ExprKind::CXXParenListInitExpr | ExprKind::ParenListExpr => {
                            for a in exprs.children(inner, &ast.lists) {
                                if exprs.get(a).kind() != ExprKind::CXXDefaultArgExpr {
                                    push(a, Part::Arguments, work);
                                }
                            }
                        }
                        _ => push(op_e, Part::Arguments, work),
                    }
                } else {
                    push(op_e, Part::Operand, work);
                }
            }
            ExprKind::CXXConstructExpr | ExprKind::CXXTemporaryObjectExpr => {
                for a in ast.lists.iter::<ExprId>(exprs.construct_args(expr)) {
                    if exprs.get(a).kind() != ExprKind::CXXDefaultArgExpr {
                        push(a, Part::Arguments, work);
                    }
                }
            }
            // SF6: dependent `T t(1, 2)` and parenthesized aggregate `S s(1, 2)`
            // are `construction` with `arguments`.
            ExprKind::ParenListExpr | ExprKind::CXXParenListInitExpr => {
                for a in exprs.children(expr, &ast.lists) {
                    if exprs.get(a).kind() != ExprKind::CXXDefaultArgExpr {
                        push(a, Part::Arguments, work);
                    }
                }
            }
            ExprKind::InitListExpr => {
                let list = exprs.syntactic_list(expr).unwrap_or(expr);
                for a in ast.lists.iter::<ExprId>(exprs.init_list_inits(list)) {
                    push(a, Part::Arguments, work);
                }
            }
            ExprKind::LambdaExpr => {
                let lam = exprs.lambda(expr);
                // Init-capture initialisers (only written captures, never
                // implicit capture-default copies).
                if let Some(inits) = lam.inits {
                    for (cap, init_e) in lam.captures.iter().zip(ast.lists.iter::<ExprId>(inits)) {
                        if cap.init && !cap.implicit {
                            push(init_e, Part::Captures, work);
                        }
                    }
                }
                if let Some(op_decl) = lam.call_op {
                    // W5: for a generic lambda, `lam.call_op` is the `CXXMethod`
                    // pattern whose template is `ast.described_template(op_decl)`.
                    let tmpl = ast.described_template(op_decl).unwrap_or(op_decl);
                    if let Some(t) = ast.template_info(tmpl) {
                        let list = ast.templates.param_list(t.params);
                        for p in ast.lists.iter::<DeclId>(list.params) {
                            work.push(Walk::Decl {
                                d: p,
                                parent: Some(node_id),
                                part: Part::TemplateParameters,
                            });
                        }
                        if let Some(req) = list.requires {
                            push(req, Part::Specifiers, work);
                        }
                    }
                    let op_fn = ast.template_info(tmpl).and_then(|t| t.pattern).unwrap_or(op_decl);
                    if lam.explicit_params
                        && let Some(f) = ast.decls.function(op_fn)
                    {
                        for p in ast.lists.iter::<DeclId>(f.params) {
                            work.push(Walk::Decl {
                                d: p,
                                parent: Some(node_id),
                                part: Part::Parameters,
                            });
                        }
                    }
                    if let Some(&req) = ast.templates.trailing_requires.get(op_fn) {
                        push(req, Part::Specifiers, work);
                    }
                }
                if let Some(b) = lam.body {
                    work.push(Walk::Stmt { s: b, owner: node_id, part: Part::Statements });
                }
            }
            ExprKind::CXXNewExpr => {
                let nx = exprs.new_extra(expr);
                if let Some(pl) = nx.placement {
                    for a in ast.lists.iter::<ExprId>(pl) {
                        push(a, Part::Arguments, work);
                    }
                }
                // Skip compiler-synthesized array bound for `new int[]{1, 2}`
                // (integer literal stamped at `type_loc`; matches WrittenExtents).
                if let Some(sz) = nx.array_size
                    && !(exprs.get(sz).kind() == ExprKind::IntegerLiteral
                        && exprs.get(sz).loc() == nx.type_loc)
                {
                    push(sz, Part::Operand, work);
                }
                if let Some(init) = nx.init {
                    push(init, Part::Initializer, work);
                }
            }
            ExprKind::CXXDeleteExpr => {
                push(exprs.delete_operand(expr), Part::Operand, work);
            }
            ExprKind::CXXThrowExpr => {
                if let Some(op_e) = exprs.throw_operand(expr) {
                    push(op_e, Part::Operand, work);
                }
            }
            ExprKind::UnaryExprOrTypeTraitExpr => {
                if exprs.trait_type_arg(expr).is_none()
                    && let Some(child) = exprs.first_child(expr, &ast.lists)
                {
                    push(child, Part::Operand, work);
                }
            }
            ExprKind::StmtExpr => {
                work.push(Walk::Stmt {
                    s: exprs.stmt_expr_body(expr),
                    owner: node_id,
                    part: Part::Statements,
                });
            }
            // W7: requires-expression parameters and requirements.
            ExprKind::RequiresExpr => {
                if let Some(req) = ast.requires_of(expr) {
                    for p in ast.lists.iter::<DeclId>(req.params) {
                        work.push(Walk::Decl {
                            d: p,
                            parent: Some(node_id),
                            part: Part::Parameters,
                        });
                    }
                    for q in ast.templates.requirements(req) {
                        match *q {
                            Requirement::Simple(x)
                            | Requirement::Nested(x)
                            | Requirement::Compound { expr: x, .. } => {
                                push(x, Part::Arguments, work);
                            }
                            Requirement::Type(_, _) => {}
                        }
                    }
                }
            }
            ExprKind::CoawaitExpr | ExprKind::CoyieldExpr | ExprKind::DependentCoawaitExpr => {
                push(exprs.coawait_operand(expr, &ast.lists), Part::Operand, work);
            }
            ExprKind::GenericSelectionExpr => {
                use slip_kiln::kiln::ast::expr::GenericControl;
                if let GenericControl::Expr(c) = exprs.generic_control(expr, &ast.lists) {
                    push(c, Part::Operand, work);
                }
                for a in exprs.generic_assocs(expr, &ast.lists) {
                    push(a.expr, Part::Arguments, work);
                }
            }
            ExprKind::PackIndexingExpr => {
                if let Some(pack) = ExprId::try_new(node.a()) {
                    push(pack, Part::Arguments, work);
                }
                if let Some(idx) = ExprId::try_new(node.b()) {
                    push(idx, Part::Arguments, work);
                }
            }
            _ => {
                for child in exprs.children(expr, &ast.lists) {
                    push(child, Part::Arguments, work);
                }
            }
        }
        Ok(())
    }

    fn collect_targ_exprs(
        &self,
        args: slip_kiln::kiln::ast::ArgListId,
        owner: u32,
        part: Part,
        work: &mut Vec<Walk>,
    ) {
        use slip_kiln::kiln::ast::types::ArgView;
        for a in self.subj.ast().types.args(args) {
            match a.view() {
                ArgView::Expr { expr, .. } => {
                    work.push(Walk::Expr { e: expr, owner, part });
                }
                ArgView::Pack(l) => self.collect_targ_exprs(l, owner, part, work),
                _ => {}
            }
        }
    }

    /// Computes the end `Loc` of a draft node lazily (only when building sweep
    /// spans or breaking `first`-location ties). Pure AST, never lexes.
    fn draft_end_loc(&self, d: &Draft) -> Loc {
        let v = unpack_value(d.packed_value);
        self.subj.value_end_loc(v, d.flags & DRAFT_PATTERN != 0)
    }

    /// W8: attaches any explicit instantiations recorded in `decl_extents`
    /// that were not reached through `ast.decls.members` (e.g. a class already
    /// implicitly instantiated earlier, or an explicit member instantiation
    /// `template void X<int>::f();`).
    fn attach_remaining_explicit_insts(&mut self) -> Result<(), Errc> {
        let ast = self.subj.ast();
        let mut missing: Vec<(Loc, DeclId)> = Vec::new();
        for (d, ext) in ast.decl_extents.iter() {
            if !self.seen_decl.contains(d.index()) && is_explicit_inst(ast, d) {
                let lo = if ext.full.lo.is_valid() { ext.full.lo } else { ast.decls.get(d).loc() };
                missing.push((lo, d));
            }
        }
        if missing.is_empty() {
            return Ok(());
        }
        let mut ns_spans: Vec<(Loc, Loc, u32)> = Vec::new();
        for (idx, d) in self.drafts.iter().enumerate() {
            if d.syntax == Syntax::NamespaceDefinition as u8 && d.first.is_valid() {
                let end = self.draft_end_loc(d);
                if end.is_valid() {
                    ns_spans.push((d.first, end, idx as u32));
                }
            }
        }
        let mut queries: Vec<(Loc, usize)> = missing
            .iter()
            .enumerate()
            .filter(|&(_, &(lo, _))| lo.is_valid())
            .map(|(i, &(lo, _))| (lo, i))
            .collect();
        let owners = sweep_innermost(self.subj.sm, &mut ns_spans, &mut queries, missing.len());
        for ((_, d), owner) in missing.into_iter().zip(owners) {
            let part = if owner.is_some() { Part::Members } else { Part::None };
            self.stack.push(Walk::Decl { d, parent: owner, part });
        }
        self.drain_stack()
    }

    /// W8: attaches written template parameters from out-of-line enclosing
    /// template heads (`template<class T> void X<T>::f() {}`,
    /// `template<class T> template<class U> void X<T>::g(U) {}`, etc.) to their
    /// innermost enclosing declaration node accepting `Part::TemplateParameters`.
    fn attach_out_of_line_template_params(&mut self) -> Result<(), Errc> {
        let s = self.subj;
        let ast = s.ast();
        let mut unattached: Vec<(Loc, DeclId)> = Vec::new();
        for d in ast.decls.ids() {
            let k = s.kind(d);
            if !template_parm_kind(k) || self.seen_decl.contains(d.index()) {
                continue;
            }
            // Skip implicit (`auto` invented) and instantiated template params
            // (including member-template params inside instantiated classes).
            if !s.is_declaration(d) {
                continue;
            }
            let loc = ast.decls.get(d).loc();
            if loc.is_valid() {
                unattached.push((loc, d));
            }
        }
        if unattached.is_empty() {
            return Ok(());
        }
        let mut spans: Vec<(Loc, Loc, u32)> = Vec::new();
        for (idx, d) in self.drafts.iter().enumerate() {
            let Some(syn) = Syntax::from_u8(d.syntax) else { continue };
            if !syn.has_list_part(Part::TemplateParameters) {
                continue;
            }
            if !matches!(unpack_value(d.packed_value), Value::Declaration(_)) {
                continue;
            }
            if d.first.is_valid() {
                let end = self.draft_end_loc(d);
                if end.is_valid() {
                    spans.push((d.first, end, idx as u32));
                }
            }
        }
        let mut queries: Vec<(Loc, usize)> =
            unattached.iter().enumerate().map(|(i, &(loc, _))| (loc, i)).collect();
        let owners = sweep_innermost(s.sm, &mut spans, &mut queries, unattached.len());
        for ((_, p), owner) in unattached.into_iter().zip(owners) {
            if let Some(parent_idx) = owner {
                self.stack.push(Walk::Decl {
                    d: p,
                    parent: Some(parent_idx),
                    part: Part::TemplateParameters,
                });
            }
        }
        self.drain_stack()
    }

    /// MF1: attaches live references not already claimed as a `DeclRefExpr` or
    /// `MemberExpr` name to their innermost enclosing written node that
    /// accepts `Part::Specifiers`, in O((R + S) log(R + S)) time via a sweep
    /// line with a stack of open spans.
    fn attach_remaining_refs(&mut self) -> Result<(), Errc> {
        let total = self.subj.reference_count();
        let mut unattached: Vec<(Loc, Reference)> = Vec::new();
        for i in 0..total {
            if !self.seen_ref.contains(i as u32) {
                let r = Reference(i as u32);
                let (r_first, _) = self.subj.reference_locs(r);
                unattached.push((r_first, r));
            }
        }
        if unattached.is_empty() {
            return Ok(());
        }

        // Collect (start_loc, end_loc, draft_idx) for all candidate owners that
        // accept `Part::Specifiers`, computing ends lazily only for those nodes.
        let mut spans: Vec<(Loc, Loc, u32)> = Vec::new();
        for (idx, d) in self.drafts.iter().enumerate() {
            let Some(syn) = Syntax::from_u8(d.syntax) else { continue };
            if !syn.has_list_part(Part::Specifiers) {
                continue;
            }
            if d.first.is_valid() {
                let end = self.draft_end_loc(d);
                if end.is_valid() {
                    spans.push((d.first, end, idx as u32));
                }
            }
        }

        let mut queries: Vec<(Loc, usize)> = unattached
            .iter()
            .enumerate()
            .filter(|&(_, &(r_first, _))| r_first.is_valid())
            .map(|(i, &(r_first, _))| (r_first, i))
            .collect();
        let owners = sweep_innermost(self.subj.sm, &mut spans, &mut queries, unattached.len());

        for ((r_first, r), owner) in unattached.into_iter().zip(owners) {
            if let Some(parent_idx) = owner {
                self.attach_ref(r, parent_idx, Part::Specifiers)?;
            } else if self.seen_ref.insert(r.0) {
                self.add_node(
                    Value::Reference(r),
                    None,
                    Syntax::None,
                    Part::None,
                    Op::None,
                    r_first,
                    0,
                )?;
            }
        }
        Ok(())
    }

    /// Sorts every parent's children by source order of first written token
    /// (computing ends lazily only on equal-start ties), flattens into
    /// pre-order `Vec<NodeEntry>` (16 bytes each), builds dense per-sort
    /// `Vec<u32>` maps, and builds the CSR `by_syntax` index.
    #[allow(clippy::too_many_lines, reason = "single-pass flatten + dense index + CSR build")]
    fn flatten(self) -> Tree {
        enum Frame {
            Enter(u32, u32), // (draft_idx, flat_parent)
            Leave(u32),      // flat_idx
        }
        let subj = self.subj;
        let sm = subj.sm;
        let drafts = self.drafts;
        let drafts_len = drafts.len();

        let cmp_draft = |a: u32, b: u32| -> Ordering {
            let da = &drafts[a as usize];
            let db = &drafts[b as usize];
            super::unit_order(sm, da.first, db.first)
                .then_with(|| {
                    let ea = subj.value_end_loc(
                        unpack_value(da.packed_value),
                        da.flags & DRAFT_PATTERN != 0,
                    );
                    let eb = subj.value_end_loc(
                        unpack_value(db.packed_value),
                        db.flags & DRAFT_PATTERN != 0,
                    );
                    super::unit_order(sm, eb, ea)
                })
                .then(a.cmp(&b))
        };

        // Collect and sort roots, and track max subject numbers per sort for
        // tightly sized dense lookup maps (SF1).
        let mut roots: Vec<u32> = Vec::new();
        let mut max_decl = 0usize;
        let mut max_expr = 0usize;
        let mut max_ref = 0usize;
        for (i, d) in drafts.iter().enumerate() {
            if d.parent == NO_NODE {
                roots.push(i as u32);
            }
            match unpack_value(d.packed_value) {
                Value::Declaration(Declaration(n)) => max_decl = max_decl.max(n as usize + 1),
                Value::Expression(Expression(n)) => max_expr = max_expr.max(n as usize + 1),
                Value::Reference(Reference(n)) => max_ref = max_ref.max(n as usize + 1),
                Value::Entity(_) => {}
            }
        }
        roots.sort_by(|&a, &b| cmp_draft(a, b));

        // Iterative pre-order flattening into `nodes` using one reusable child
        // scratch buffer (zero per-node Vec allocations).
        let mut nodes: Vec<NodeEntry> = Vec::with_capacity(drafts_len);
        let mut decl_idx = vec![NO_NODE; max_decl];
        let mut expr_idx = vec![NO_NODE; max_expr];
        let mut ref_idx = vec![NO_NODE; max_ref];
        let mut flat_first: Vec<Loc> = Vec::with_capacity(drafts_len);
        let mut flat_flags: Vec<u8> = Vec::with_capacity(drafts_len);
        let mut stack: Vec<Frame> = Vec::with_capacity(64);
        let mut scratch: Vec<u32> = Vec::new();
        for &r in roots.iter().rev() {
            stack.push(Frame::Enter(r, NO_NODE));
        }

        while let Some(frame) = stack.pop() {
            match frame {
                Frame::Enter(d_idx, flat_parent) => {
                    let flat_idx = nodes.len() as u32;
                    let d = &drafts[d_idx as usize];
                    nodes.push(NodeEntry {
                        value: d.packed_value,
                        parent: flat_parent,
                        subtree_end: flat_idx + 1,
                        syntax: d.syntax,
                        part: d.part,
                        op: d.op,
                        flags: d.flags,
                    });
                    match unpack_value(d.packed_value) {
                        Value::Declaration(Declaration(n)) => decl_idx[n as usize] = flat_idx,
                        Value::Expression(Expression(n)) => expr_idx[n as usize] = flat_idx,
                        Value::Reference(Reference(n)) => ref_idx[n as usize] = flat_idx,
                        Value::Entity(_) => {}
                    }
                    flat_first.push(d.first);
                    flat_flags.push(d.flags);
                    stack.push(Frame::Leave(flat_idx));

                    // Gather children from intrusive sibling chain and sort by
                    // source order of first written token.
                    scratch.clear();
                    let mut c = d.first_child;
                    while c != NO_NODE {
                        scratch.push(c);
                        c = drafts[c as usize].next_sibling;
                    }
                    if scratch.len() > 1 {
                        scratch.sort_by(|&a, &b| cmp_draft(a, b));
                    }
                    for &child in scratch.iter().rev() {
                        stack.push(Frame::Enter(child, flat_idx));
                    }
                }
                Frame::Leave(flat_idx) => {
                    nodes[flat_idx as usize].subtree_end = nodes.len() as u32;
                }
            }
        }
        // Release builder drafts before allocating `by_syntax` to lower peak RSS.
        drop(drafts);
        drop(scratch);
        drop(roots);
        drop(stack);

        // Build CSR `by_syntax`, each bucket sorted strictly in source order
        // of first written token (outermost first on tie, ends computed lazily).
        let mut counts = [0u32; Syntax::COUNT];
        for n in &nodes {
            counts[n.syntax as usize] += 1;
        }
        let mut by_syntax_off = [0u32; Syntax::COUNT + 1];
        for i in 0..Syntax::COUNT {
            by_syntax_off[i + 1] = by_syntax_off[i] + counts[i];
        }
        let mut by_syntax = vec![0u32; nodes.len()];
        let mut cursor = by_syntax_off;
        for (i, n) in nodes.iter().enumerate() {
            let s = n.syntax as usize;
            by_syntax[cursor[s] as usize] = i as u32;
            cursor[s] += 1;
        }
        for s in 1..Syntax::COUNT {
            let lo = by_syntax_off[s] as usize;
            let hi = by_syntax_off[s + 1] as usize;
            if hi - lo > 1 {
                by_syntax[lo..hi].sort_by(|&a, &b| {
                    let fa = flat_first[a as usize];
                    let fb = flat_first[b as usize];
                    super::unit_order(sm, fa, fb)
                        .then_with(|| {
                            let ea = subj.value_end_loc(
                                unpack_value(nodes[a as usize].value),
                                flat_flags[a as usize] & DRAFT_PATTERN != 0,
                            );
                            let eb = subj.value_end_loc(
                                unpack_value(nodes[b as usize].value),
                                flat_flags[b as usize] & DRAFT_PATTERN != 0,
                            );
                            super::unit_order(sm, eb, ea)
                        })
                        .then(a.cmp(&b))
                });
            }
        }

        Tree { nodes, decl_idx, expr_idx, ref_idx, by_syntax, by_syntax_off }
    }
}

impl KilnSubject<'_> {
    /// Pure-AST written expression token locations (`WrittenExtents`), built
    /// lazily on first written-tree build. Never invokes the lexer (avoids
    /// Kiln 3802's `next_special` rescan).
    fn written_extents(&self) -> &WrittenExtents<'_> {
        self.written_extents.get_or_init(|| WrittenExtents::new(self.ast))
    }

    /// Builds the written tree on first tree query and caches it.
    pub(super) fn try_tree(&self) -> Result<&Tree, Errc> {
        self.tree.get_or_init(|| Builder::new(self).run()).as_ref().map_err(|&e| e)
    }

    fn tree_ok(&self) -> Option<&Tree> {
        self.try_tree().ok()
    }

    /// Whether the written tree has been built for this subject (0 or 1).
    pub(super) fn is_tree_built(&self) -> u64 {
        u64::from(self.tree.get().is_some())
    }

    /// Number of nodes in the written tree (builds the tree if needed). For tests.
    pub fn tree_node_count(&self) -> usize {
        self.tree_ok().map_or(0, Tree::len)
    }

    /// Retained heap bytes `(nodes_bytes, total_retained_bytes)` of the written
    /// tree (builds the tree if needed). For tests and cost measurements.
    pub fn tree_retained_bytes(&self) -> (usize, usize) {
        self.tree_ok().map_or((0, 0), Tree::retained_bytes)
    }

    /// Whether `DeclRefExpr` `e` names an implicitly declared variable
    /// (range-for `__range`/`__begin`/`__end`, coroutine promise, etc.).
    fn names_implicit_var(&self, e: ExprId) -> bool {
        let d = self.ast.decls.get(self.ast.exprs.decl(e));
        d.kind() == DeclKind::Var && d.has(DeclFlags::IMPLICIT)
    }

    /// Whether `UnaryOperator` `e` is an implicit dereference synthesized by
    /// Kiln (e.g. `this->get()` / `p->get()` / `sp->get()` for an explicit
    /// object member call): no `*` token precedes its operand.
    fn is_implicit_deref(&self, e: ExprId) -> bool {
        let exprs = &self.ast.exprs;
        let n = exprs.get(e);
        if n.kind() != ExprKind::UnaryOperator || exprs.unary_op(e) != UnaryOp::Deref {
            return false;
        }
        let op = exprs.operand(e);
        let op_first = self.expr_first_loc(op);
        !n.loc().is_valid()
            || (op_first.is_valid()
                && super::unit_order(self.sm, n.loc(), op_first) != Ordering::Less)
    }

    /// Unwraps a chain of user `operator->` calls (`CXXOperatorCallExpr` with
    /// `OverloadedOperator::Arrow`) and implicit dereferences through
    /// transparent wrappers (W3, W10).
    fn unwrap_arrow_chain(&self, mut e: ExprId) -> ExprId {
        let ast = self.ast;
        let exprs = &ast.exprs;
        for _ in 0..self.chain_bound() {
            let cur = self.unwrap_transparent_only(e);
            if self.is_implicit_deref(cur) {
                e = exprs.operand(cur);
            } else if exprs.get(cur).kind() == ExprKind::CXXOperatorCallExpr
                && exprs.operator_call_op(cur) == OverloadedOperator::Arrow
                && let Some(arg0) = ast.lists.at::<ExprId>(exprs.call_args(cur), 0)
            {
                e = arg0;
            } else {
                return e;
            }
        }
        e
    }

    /// If `base` (of a `MemberExpr`) passes through one or more user
    /// `operator->` calls, returns the callee entity of the first-invoked
    /// `operator->` on the written receiver (W3).
    fn arrow_chain_callee(&self, mut e: ExprId) -> Option<crate::subject::Entity> {
        let ast = self.ast;
        let exprs = &ast.exprs;
        let mut first_arrow: Option<ExprId> = None;
        for _ in 0..self.chain_bound() {
            let cur = self.unwrap_transparent_only(e);
            if exprs.get(cur).kind() == ExprKind::CXXOperatorCallExpr
                && exprs.operator_call_op(cur) == OverloadedOperator::Arrow
            {
                first_arrow = Some(cur);
                if let Some(arg0) = ast.lists.at::<ExprId>(exprs.call_args(cur), 0) {
                    e = arg0;
                    continue;
                }
            }
            break;
        }
        first_arrow.and_then(|arrow| self.operator_call_callee(arrow))
    }

    /// Unwraps compiler-added transparent wrappers (`ImplicitCastExpr`,
    /// `MaterializeTemporaryExpr`, `CXXBindTemporaryExpr`, `ExprWithCleanups`,
    /// `ConstantExpr`, `CXXStdInitializerListExpr`, implicit conversion
    /// `CXXMemberCallExpr`, unwritten 1-arg converting `CXXConstructExpr`,
    /// `DesignatedInitExpr`, `PseudoObjectExpr`, implicit `UnaryOp::Deref`),
    /// and returns `None` for compiler-synthesized nothing-written nodes.
    ///
    /// `ParenExpr` is NEVER stripped (`syntax::parenthesized` is a node).
    fn unwrap_written_expr(&self, mut e: ExprId) -> Option<ExprId> {
        let ast = self.ast;
        let exprs = &ast.exprs;
        for _ in 0..self.chain_bound() {
            let n = exprs.get(e);
            match n.kind() {
                ExprKind::CXXDefaultArgExpr
                | ExprKind::CXXDefaultInitExpr
                | ExprKind::ImplicitValueInitExpr
                | ExprKind::NoInitExpr
                | ExprKind::ArrayInitLoopExpr
                | ExprKind::ArrayInitIndexExpr
                | ExprKind::OpaqueValueExpr
                | ExprKind::CXXInheritedCtorInitExpr => return None,
                ExprKind::CXXThisExpr if exprs.this_is_implicit(e) => return None,
                ExprKind::CoawaitExpr if exprs.coawait_is_implicit(e) => return None,
                // W9: compiler-synthesized implicit variable reference (`__begin`,
                // `__end`, coroutine promise) has nothing written.
                ExprKind::DeclRefExpr if self.names_implicit_var(e) => return None,
                // Constrained parameter pack synthetic fold (`C... Ts`).
                ExprKind::CXXFoldExpr if exprs.end_loc(e) == Some(n.loc()) => return None,
                // W10: implicit dereference synthesized for explicit-object arrow
                // calls (`this->get()`, `p->get()`, `sp->get()`).
                ExprKind::UnaryOperator if self.is_implicit_deref(e) => {
                    e = exprs.operand(e);
                }
                ExprKind::DesignatedInitExpr => {
                    e = exprs.designated_init(e);
                }
                ExprKind::PseudoObjectExpr => {
                    e = exprs.pseudo_syntactic(e, &ast.lists);
                }
                ExprKind::SubstNonTypeTemplateParmExpr => {
                    e = exprs.subst_replacement(e);
                }
                ExprKind::CXXConstructExpr if exprs.end_loc(e).is_none() => {
                    let mut args = ast
                        .lists
                        .iter::<ExprId>(exprs.construct_args(e))
                        .filter(|&a| exprs.get(a).kind() != ExprKind::CXXDefaultArgExpr);
                    match (args.next(), args.next()) {
                        // Unwritten 0-arg default construction: nothing written.
                        (None, _) => return None,
                        // Unwritten 1-arg copy/converting construction at the
                        // argument's own location: transparent wrapper.
                        (Some(a), None) if n.loc() == ast.begin_loc(a) => {
                            e = a;
                        }
                        // Unwritten construction with distinct loc (e.g. `{1}`)
                        // or multiple arguments (e.g. `S s(1, 2)`): written!
                        _ => return Some(e),
                    }
                }
                ExprKind::CallExpr if exprs.end_loc(e) == Some(n.loc()) => {
                    // Unwritten call (coroutine handle, range-for `begin`,
                    // structured binding `get`): drop unless it is a UDL.
                    let callee = self.strip_parens(exprs.callee(e));
                    let is_udl = exprs.get(callee).kind() == ExprKind::DeclRefExpr
                        && ast.decls.get(exprs.decl(callee)).name().kind()
                            == DeclNameKind::LiteralOperator;
                    if is_udl {
                        return Some(e);
                    }
                    return None;
                }
                _ => {
                    if let Some(inner) = self.transparent(e) {
                        e = inner;
                    } else {
                        return Some(e);
                    }
                }
            }
        }
        Some(e)
    }

    fn unwrap_transparent_only(&self, mut e: ExprId) -> ExprId {
        for _ in 0..self.chain_bound() {
            match self.ast.exprs.get(e).kind() {
                ExprKind::ImplicitCastExpr
                | ExprKind::MaterializeTemporaryExpr
                | ExprKind::CXXBindTemporaryExpr
                | ExprKind::ConstantExpr
                | ExprKind::ExprWithCleanups
                | ExprKind::CXXStdInitializerListExpr => {
                    if let Some(c) = self.ast.exprs.first_child(e, &self.ast.lists) {
                        e = c;
                    } else {
                        return e;
                    }
                }
                _ => return e,
            }
        }
        e
    }

    fn is_implicit_this_base(&self, mut e: ExprId) -> bool {
        let ast = self.ast;
        let exprs = &ast.exprs;
        for _ in 0..self.chain_bound() {
            match exprs.get(e).kind() {
                ExprKind::CXXThisExpr => return exprs.this_is_implicit(e),
                ExprKind::ImplicitCastExpr
                | ExprKind::MaterializeTemporaryExpr
                | ExprKind::CXXBindTemporaryExpr
                | ExprKind::ExprWithCleanups
                | ExprKind::ConstantExpr => match exprs.first_child(e, &ast.lists) {
                    Some(c) => e = c,
                    None => return false,
                },
                _ => return false,
            }
        }
        false
    }

    fn decl_syntax(&self, d: DeclId) -> Syntax {
        if self.ast.partial_spec_info(d).is_some() {
            return Syntax::TemplateDeclaration;
        }
        let k = self.kind(d);
        if template_kind(k) {
            return Syntax::TemplateDeclaration;
        }
        if function_kind(k) {
            return Syntax::FunctionDeclaration;
        }
        if k == DeclKind::ParmVar || template_parm_kind(k) {
            return Syntax::ParameterDeclaration;
        }
        match k {
            DeclKind::Namespace => Syntax::NamespaceDefinition,
            DeclKind::Var | DeclKind::VarTemplateSpecialization => {
                let in_class = self
                    .ast
                    .decls
                    .lexical_ctx(d)
                    .is_some_and(|c| self.ast.decls.record(c).is_some());
                if in_class { Syntax::MemberDeclaration } else { Syntax::VariableDeclaration }
            }
            DeclKind::Field | DeclKind::IndirectField => Syntax::MemberDeclaration,
            // SF5: forward class and opaque enum declarations are `other_declaration`,
            // not `class_definition` / `enum_definition`.
            DeclKind::CXXRecord | DeclKind::ClassTemplateSpecialization => {
                if self.is_definition(d) {
                    Syntax::ClassDefinition
                } else {
                    Syntax::OtherDeclaration
                }
            }
            DeclKind::Enum => {
                if self.is_definition(d) {
                    Syntax::EnumDefinition
                } else {
                    Syntax::OtherDeclaration
                }
            }
            DeclKind::Typedef | DeclKind::TypeAlias => Syntax::AliasDeclaration,
            DeclKind::Using
            | DeclKind::UnresolvedUsingValue
            | DeclKind::UnresolvedUsingTypename
            | DeclKind::UsingEnum => Syntax::UsingDeclaration,
            DeclKind::UsingDirective => Syntax::UsingDirective,
            DeclKind::NamespaceAlias => Syntax::NamespaceAlias,
            DeclKind::EnumConstant => Syntax::Enumerator,
            _ => Syntax::OtherDeclaration,
        }
    }

    fn classify_expr(&self, e: ExprId) -> (Syntax, Op) {
        let ast = self.ast;
        let exprs = &ast.exprs;
        let n = exprs.get(e);
        match n.kind() {
            ExprKind::IntegerLiteral
            | ExprKind::FloatingLiteral
            | ExprKind::CharacterLiteral
            | ExprKind::StringLiteral
            | ExprKind::CXXBoolLiteralExpr
            | ExprKind::CXXNullPtrLiteralExpr
            | ExprKind::UserDefinedLiteral
            | ExprKind::ImaginaryLiteral
            | ExprKind::EmbedExpr
            | ExprKind::GNUNullExpr => (Syntax::Literal, Op::None),

            ExprKind::DeclRefExpr
            | ExprKind::UnresolvedLookupExpr
            | ExprKind::DependentScopeDeclRefExpr
            | ExprKind::FunctionParmPackExpr => (Syntax::Name, Op::None),

            ExprKind::MemberExpr => {
                if self.is_implicit_this_base(exprs.operand(e)) {
                    (Syntax::Name, Op::None)
                } else {
                    (Syntax::MemberAccess, Op::None)
                }
            }
            ExprKind::UnresolvedMemberExpr | ExprKind::CXXDependentScopeMemberExpr => {
                let has_explicit_base = exprs
                    .first_child(e, &ast.lists)
                    .is_some_and(|b| !self.is_implicit_this_base(b));
                if has_explicit_base {
                    (Syntax::MemberAccess, Op::None)
                } else {
                    (Syntax::Name, Op::None)
                }
            }

            ExprKind::CallExpr | ExprKind::CXXMemberCallExpr => (Syntax::Call, Op::None),

            ExprKind::CXXOperatorCallExpr => {
                let oo = exprs.operator_call_op(e);
                let n_args = ast
                    .lists
                    .iter::<ExprId>(exprs.call_args(e))
                    .filter(|&a| exprs.get(a).kind() != ExprKind::CXXDefaultArgExpr)
                    .count();
                classify_overloaded_op(oo, n_args)
            }
            ExprKind::CXXRewrittenBinaryOperator => {
                let (bop, _) = exprs.rewritten_written(e);
                (Syntax::Binary, map_binary_op(bop))
            }

            ExprKind::UnaryOperator => (Syntax::Unary, map_unary_op(exprs.unary_op(e))),
            ExprKind::BinaryOperator => {
                let bop = exprs.binary_op(e);
                let syn = if bop.is_assignment() { Syntax::Assignment } else { Syntax::Binary };
                (syn, map_binary_op(bop))
            }
            ExprKind::CompoundAssignOperator => (Syntax::Assignment, Op::Other),

            ExprKind::ConditionalOperator | ExprKind::BinaryConditionalOperator => {
                (Syntax::Conditional, Op::None)
            }
            ExprKind::ArraySubscriptExpr => (Syntax::Subscript, Op::None),
            ExprKind::ParenExpr => (Syntax::Parenthesized, Op::None),

            ExprKind::CStyleCastExpr
            | ExprKind::CXXStaticCastExpr
            | ExprKind::CXXConstCastExpr
            | ExprKind::CXXReinterpretCastExpr
            | ExprKind::CXXDynamicCastExpr
            | ExprKind::BuiltinBitCastExpr => (Syntax::Cast, Op::None),

            // SF6: aggregate `N::T{a}`, parenthesized aggregate `N::T(a)`,
            // and class constructor `T(a)` are `construction`; scalar casts
            // `int(x)` stay `cast`.
            ExprKind::CXXFunctionalCastExpr => {
                let inner = self.unwrap_transparent_only(exprs.operand(e));
                let is_construct = exprs.cast_kind(e) == CastKind::ConstructorConversion
                    || matches!(
                        exprs.get(inner).kind(),
                        ExprKind::CXXConstructExpr
                            | ExprKind::InitListExpr
                            | ExprKind::CXXParenListInitExpr
                            | ExprKind::ParenListExpr
                    );
                if is_construct {
                    (Syntax::Construction, Op::None)
                } else {
                    (Syntax::Cast, Op::None)
                }
            }
            ExprKind::CXXConstructExpr
            | ExprKind::CXXTemporaryObjectExpr
            | ExprKind::CXXUnresolvedConstructExpr
            | ExprKind::CXXScalarValueInitExpr
            // SF6: dependent `T t(1, 2)` and C++20 parenthesized aggregate init
            // are `construction` (with `arguments`).
            | ExprKind::ParenListExpr
            | ExprKind::CXXParenListInitExpr => (Syntax::Construction, Op::None),

            ExprKind::InitListExpr => (Syntax::BracedList, Op::None),
            ExprKind::LambdaExpr => (Syntax::Lambda, Op::None),
            ExprKind::CXXNewExpr => (Syntax::NewExpression, Op::None),
            ExprKind::CXXDeleteExpr => (Syntax::DeleteExpression, Op::None),
            ExprKind::CXXThisExpr => (Syntax::ThisExpression, Op::None),
            ExprKind::CXXThrowExpr => (Syntax::ThrowExpression, Op::None),
            ExprKind::UnaryExprOrTypeTraitExpr | ExprKind::SizeOfPackExpr => {
                (Syntax::SizeQuery, Op::None)
            }
            _ => (Syntax::OtherExpression, Op::None),
        }
    }

    /// First `Loc` of declaration `d` (pure AST). For a template's pattern
    /// (`is_pattern == true`), starts right after the template head so the
    /// pattern sorts after its template parameters and head requires-clause
    /// while remaining nested inside the enclosing `template_declaration`.
    fn decl_first_loc(&self, d: DeclId, is_pattern: bool) -> Loc {
        let ast = self.ast;
        if is_pattern
            && let Some(tmpl) = ast.described_template(d)
            && let Some(ti) = ast.template_info(tmpl)
        {
            let list = ast.templates.param_list(ti.params);
            let after_head = list
                .requires
                .map(|r| self.expr_end_loc(r))
                .filter(|l| l.is_valid())
                .unwrap_or(list.r_angle);
            let own = ast
                .decl_extent(d)
                .map(|e| e.own.lo)
                .filter(|l| l.is_valid())
                .unwrap_or_else(|| ast.decls.get(d).loc());
            if after_head.is_valid() {
                if !own.is_valid()
                    || super::unit_order(self.sm, after_head, own) != Ordering::Greater
                {
                    return after_head;
                }
                return own;
            }
            if own.is_valid() {
                return own;
            }
        }
        if let Some(ext) = ast.decl_extent(d) {
            if ext.full.lo.is_valid() {
                return ext.full.lo;
            }
            if ext.own.lo.is_valid() {
                return ext.own.lo;
            }
        }
        ast.decls.get(d).loc()
    }

    /// End `Loc` of declaration `d` (pure AST, computed lazily).
    fn decl_end_loc(&self, d: DeclId, is_pattern: bool) -> Loc {
        let ast = self.ast;
        if let Some(ext) = ast.decl_extent(d) {
            if ext.full.hi.is_valid() {
                return ext.full.hi;
            }
            if ext.own.hi.is_valid() {
                return ext.own.hi;
            }
        }
        self.decl_first_loc(d, is_pattern)
    }

    /// First token `Loc` of expression `e` using pure-AST `WrittenExtents`
    /// (MF2: never calls `ExprExtents::written_extent` / `token_end` /
    /// `next_special`, and never triggers `call_index`).
    fn expr_first_loc(&self, e: ExprId) -> Loc {
        if let Some((first, _)) = self.written_extents().get(e) {
            return first;
        }
        self.ast.begin_loc(e)
    }

    /// Last token `Loc` of expression `e` using pure-AST `WrittenExtents`
    /// (MF2: computed lazily only for span owners and tie-breaks; never lexes).
    fn expr_end_loc(&self, e: ExprId) -> Loc {
        if let Some((_, last)) = self.written_extents().get(e) {
            return last;
        }
        self.ast.exprs.end_loc(e).unwrap_or_else(|| self.ast.begin_loc(e))
    }

    fn value_first_loc(&self, v: Value, is_pattern: bool) -> Loc {
        match v {
            Value::Declaration(Declaration(n)) => {
                self.decl(n).map_or(Loc::INVALID, |d| self.decl_first_loc(d, is_pattern))
            }
            Value::Expression(Expression(n)) => {
                self.expr(n).map_or(Loc::INVALID, |e| self.expr_first_loc(e))
            }
            Value::Reference(r) => self.reference_locs(r).0,
            Value::Entity(_) => Loc::INVALID,
        }
    }

    fn value_end_loc(&self, v: Value, is_pattern: bool) -> Loc {
        match v {
            Value::Declaration(Declaration(n)) => {
                self.decl(n).map_or(Loc::INVALID, |d| self.decl_end_loc(d, is_pattern))
            }
            Value::Expression(Expression(n)) => {
                self.expr(n).map_or(Loc::INVALID, |e| self.expr_end_loc(e))
            }
            Value::Reference(r) => self.reference_locs(r).1,
            Value::Entity(_) => Loc::INVALID,
        }
    }

    fn node_order(&self, a: (Value, bool), b: (Value, bool)) -> Ordering {
        let fa = self.value_first_loc(a.0, a.1);
        let fb = self.value_first_loc(b.0, b.1);
        self.order(fa, fb)
            .then_with(|| {
                let ea = self.value_end_loc(a.0, a.1);
                let eb = self.value_end_loc(b.0, b.1);
                self.order(eb, ea)
            })
            .then(a.0.cmp(&b.0))
    }

    // ---- Subject queries (§6.9) ---------------------------------------------

    pub(super) fn tree_entity_of_opt(&self, d: Declaration) -> Option<crate::subject::Entity> {
        let decl = self.decl(d.0)?;
        if is_explicit_inst(self.ast, decl) {
            return None;
        }
        value_kind(self.kind(decl)).then(|| crate::subject::Entity(self.entity(decl).index()))
    }

    /// `callee_of` extended for operators, member access with user
    /// `operator->`, and general calls (`spec/api.md` §6.7, §6.9).
    /// Does NOT trigger `self.tree` construction.
    pub(super) fn tree_callee_or_operator(
        &self,
        x: Expression,
    ) -> Result<Option<crate::subject::Entity>, Errc> {
        if let Some(c) = self.callee_of(x) {
            return Ok(Some(crate::subject::Entity(c.index())));
        }
        let Some(e) = self.expr(x.0) else { return Err(Errc::WrongKind) };
        let exprs = &self.ast.exprs;
        match exprs.get(e).kind() {
            ExprKind::CallExpr | ExprKind::CXXMemberCallExpr => {
                // Any written call (indirect, dependent, etc.) with no
                // statically resolved §6.7 callee returns null `info{}`.
                Ok(None)
            }
            ExprKind::CXXOperatorCallExpr => Ok(self.operator_call_callee(e)),
            ExprKind::CXXRewrittenBinaryOperator => Ok(self.rewritten_operator_callee(e)),
            // W3: `member_access` reports user `operator->` through `callee_of`,
            // or null for built-in `.` / `->`. Implicit-`this` `MemberExpr` is
            // `syntax::name` (not a `member_access`) and stays `WrongKind`.
            ExprKind::MemberExpr => {
                let base = exprs.operand(e);
                if self.is_implicit_this_base(base) {
                    Err(Errc::WrongKind)
                } else {
                    Ok(self.arrow_chain_callee(base))
                }
            }
            ExprKind::UnresolvedMemberExpr | ExprKind::CXXDependentScopeMemberExpr => {
                let has_explicit_base = exprs
                    .first_child(e, &self.ast.lists)
                    .is_some_and(|b| !self.is_implicit_this_base(b));
                if has_explicit_base { Ok(None) } else { Err(Errc::WrongKind) }
            }
            ExprKind::UnaryOperator
            | ExprKind::BinaryOperator
            | ExprKind::CompoundAssignOperator
            | ExprKind::ArraySubscriptExpr => Ok(None),
            _ => Err(Errc::WrongKind),
        }
    }

    fn operator_call_callee(&self, e: ExprId) -> Option<crate::subject::Entity> {
        let exprs = &self.ast.exprs;
        let c = self.strip_parens(exprs.callee(e));
        if matches!(exprs.get(c).kind(), ExprKind::DeclRefExpr | ExprKind::MemberExpr) {
            let d = exprs.decl(c);
            if function_kind(self.kind(d)) {
                return Some(crate::subject::Entity(self.entity(d).index()));
            }
        }
        None
    }

    fn rewritten_operator_callee(&self, e: ExprId) -> Option<crate::subject::Entity> {
        let exprs = &self.ast.exprs;
        let mut cur = exprs.rewritten_semantic(e);
        for _ in 0..self.chain_bound() {
            match exprs.get(cur).kind() {
                ExprKind::CXXOperatorCallExpr => return self.operator_call_callee(cur),
                ExprKind::UnaryOperator
                | ExprKind::ImplicitCastExpr
                | ExprKind::ParenExpr
                | ExprKind::MaterializeTemporaryExpr
                | ExprKind::CXXBindTemporaryExpr
                | ExprKind::ExprWithCleanups => {
                    cur = exprs.operand(cur);
                }
                ExprKind::BinaryOperator => {
                    let [l, r] = exprs.operands(cur);
                    if let Some(c) = self.find_op_call(l) {
                        return Some(c);
                    }
                    cur = r;
                }
                _ => return None,
            }
        }
        None
    }

    fn find_op_call(&self, mut cur: ExprId) -> Option<crate::subject::Entity> {
        let exprs = &self.ast.exprs;
        for _ in 0..self.chain_bound() {
            match exprs.get(cur).kind() {
                ExprKind::CXXOperatorCallExpr => return self.operator_call_callee(cur),
                ExprKind::UnaryOperator
                | ExprKind::ImplicitCastExpr
                | ExprKind::ParenExpr
                | ExprKind::MaterializeTemporaryExpr
                | ExprKind::CXXBindTemporaryExpr
                | ExprKind::ExprWithCleanups => {
                    cur = exprs.operand(cur);
                }
                _ => return None,
            }
        }
        None
    }

    pub(super) fn tree_syntax_of(&self, v: Value) -> Syntax {
        let Some(tree) = self.tree_ok() else { return Syntax::None };
        tree.idx(v).and_then(|i| Syntax::from_u8(tree.nodes[i].syntax)).unwrap_or(Syntax::None)
    }

    pub(super) fn tree_operator_of(&self, x: Expression) -> Op {
        let Some(tree) = self.tree_ok() else { return Op::None };
        tree.idx(Value::Expression(x))
            .and_then(|i| Op::from_u8(tree.nodes[i].op))
            .unwrap_or(Op::None)
    }

    pub(super) fn tree_parent_node_of(&self, v: Value) -> Option<Value> {
        let tree = self.tree_ok()?;
        let i = tree.idx(v)?;
        let p = tree.nodes[i].parent;
        (p != NO_NODE).then(|| unpack_value(tree.nodes[p as usize].value))
    }

    pub(super) fn tree_part_of(&self, v: Value) -> Part {
        let Some(tree) = self.tree_ok() else { return Part::None };
        tree.idx(v).and_then(|i| Part::from_u8(tree.nodes[i].part)).unwrap_or(Part::None)
    }

    pub(super) fn tree_child_of(&self, v: Value, part: Part) -> Option<Value> {
        let tree = self.tree_ok()?;
        let i = tree.idx(v)?;
        let end = tree.nodes[i].subtree_end as usize;
        let mut c = i + 1;
        while c < end {
            let entry = &tree.nodes[c];
            if entry.part == part as u8 {
                return Some(unpack_value(entry.value));
            }
            c = entry.subtree_end as usize;
        }
        None
    }

    pub(super) fn tree_children_of_part(&self, v: Value, part: Part) -> Vec<Value> {
        let Some(tree) = self.tree_ok() else { return Vec::new() };
        let Some(i) = tree.idx(v) else { return Vec::new() };
        let end = tree.nodes[i].subtree_end as usize;
        let mut out = Vec::new();
        let mut c = i + 1;
        while c < end {
            let entry = &tree.nodes[c];
            if entry.part == part as u8 {
                out.push(unpack_value(entry.value));
            }
            c = entry.subtree_end as usize;
        }
        out
    }

    pub(super) fn tree_children_of(&self, v: Value) -> Vec<Value> {
        let Some(tree) = self.tree_ok() else { return Vec::new() };
        let Some(i) = tree.idx(v) else { return Vec::new() };
        let end = tree.nodes[i].subtree_end as usize;
        let mut out = Vec::new();
        let mut c = i + 1;
        while c < end {
            let entry = &tree.nodes[c];
            out.push(unpack_value(entry.value));
            c = entry.subtree_end as usize;
        }
        out
    }

    pub(super) fn tree_nodes_of(&self, syntax: Syntax, within: Option<Value>) -> Vec<Value> {
        let Some(tree) = self.tree_ok() else { return Vec::new() };
        let target = syntax as u8;
        match within {
            None => {
                let lo = tree.by_syntax_off[syntax as usize] as usize;
                let hi = tree.by_syntax_off[syntax as usize + 1] as usize;
                tree.by_syntax[lo..hi]
                    .iter()
                    .map(|&idx| unpack_value(tree.nodes[idx as usize].value))
                    .collect()
            }
            Some(root) => {
                let Some(start) = tree.idx(root) else { return Vec::new() };
                let end = tree.nodes[start].subtree_end as usize;
                let mut out: Vec<(Value, bool)> = tree.nodes[start..end]
                    .iter()
                    .filter(|n| n.syntax == target)
                    .map(|n| (unpack_value(n.value), n.flags & DRAFT_PATTERN != 0))
                    .collect();
                if out.len() > 1 {
                    out.sort_by(|&a, &b| self.node_order(a, b));
                }
                out.into_iter().map(|(v, _)| v).collect()
            }
        }
    }

    pub(super) fn tree_enclosing_declaration_of(&self, v: Value) -> Option<Declaration> {
        let tree = self.tree_ok()?;
        let mut cur = tree.idx(v)?;
        loop {
            let p = tree.nodes[cur].parent;
            if p == NO_NODE {
                return None;
            }
            cur = p as usize;
            if let Value::Declaration(d) = unpack_value(tree.nodes[cur].value) {
                return Some(d);
            }
        }
    }

    /// Tiers of ranges belonging to written-tree expressions (built lazily
    /// only if `tree` was already built and `tiers` is queried).
    pub(super) fn tree_expression_tiers(&self, r: Range) -> Option<[bool; 2]> {
        let tree = self.tree.get()?.as_ref().ok()?;
        self.tree_tiers
            .get_or_init(|| {
                let mut map: HashMap<Range, [bool; 2]> = HashMap::new();
                for n in tree.iter_expressions() {
                    if let Some((range, tier)) = self.expr(n).and_then(|e| self.expr_tier(e)) {
                        map.entry(range).or_default()[tier as usize] = true;
                    }
                }
                map
            })
            .get(&r)
            .copied()
    }
}

fn map_unary_op(op: UnaryOp) -> Op {
    match op {
        UnaryOp::LNot => Op::LogicalNot,
        UnaryOp::AddrOf => Op::AddressOf,
        UnaryOp::Deref => Op::Dereference,
        _ => Op::Other,
    }
}

fn map_binary_op(op: BinaryOp) -> Op {
    match op {
        BinaryOp::LAnd => Op::LogicalAnd,
        BinaryOp::LOr => Op::LogicalOr,
        BinaryOp::EQ => Op::Equal,
        BinaryOp::NE => Op::NotEqual,
        BinaryOp::Comma => Op::Comma,
        BinaryOp::Assign => Op::Assign,
        _ => Op::Other,
    }
}

fn classify_overloaded_op(oo: OverloadedOperator, n_args: usize) -> (Syntax, Op) {
    use OverloadedOperator as O;
    match oo {
        O::Call => (Syntax::Call, Op::None),
        O::Subscript => (Syntax::Subscript, Op::None),
        O::PlusPlus | O::MinusMinus | O::Arrow | O::Tilde | O::Coawait => {
            (Syntax::Unary, Op::Other)
        }
        O::Exclaim => (Syntax::Unary, Op::LogicalNot),
        O::Amp if n_args <= 1 => (Syntax::Unary, Op::AddressOf),
        O::Star if n_args <= 1 => (Syntax::Unary, Op::Dereference),
        O::Plus | O::Minus if n_args <= 1 => (Syntax::Unary, Op::Other),
        O::Equal => (Syntax::Assignment, Op::Assign),
        O::PlusEqual
        | O::MinusEqual
        | O::StarEqual
        | O::SlashEqual
        | O::PercentEqual
        | O::CaretEqual
        | O::AmpEqual
        | O::PipeEqual
        | O::LessLessEqual
        | O::GreaterGreaterEqual => (Syntax::Assignment, Op::Other),
        O::AmpAmp => (Syntax::Binary, Op::LogicalAnd),
        O::PipePipe => (Syntax::Binary, Op::LogicalOr),
        O::EqualEqual => (Syntax::Binary, Op::Equal),
        O::ExclaimEqual => (Syntax::Binary, Op::NotEqual),
        O::Comma => (Syntax::Binary, Op::Comma),
        _ => (Syntax::Binary, Op::Other),
    }
}
