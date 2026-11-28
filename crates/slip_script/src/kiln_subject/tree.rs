//! The written tree of a subject unit (`spec/api.md` §6.9, `docs/wp/WP-181.md`).
//!
//! Built lazily by **one** iterative walk of the AST on the first tree query
//! and never otherwise (`api.tree_built` is 0 for any transform that makes no
//! tree query).
//!
//! Each node is stored in a flat pre-order [`Vec<NodeEntry>`] of **16 bytes
//! per node** (`NODE_ENTRY_BYTES == 16`), with no per-node heap allocation:
//! the children of node `i` are the immediate subtrees spanning
//! `i + 1 .. nodes[i].subtree_end`, already sorted in source order of their
//! first written token.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::mem::size_of;

use slip_kiln::kiln::ast::attr::{AttrKind, AttrNode};
use slip_kiln::kiln::ast::decl::{DeclKind, Defaulted, FriendTarget};
use slip_kiln::kiln::ast::expr::{BinaryOp, CastKind, ExprFlags, ExprKind, UnaryOp};
use slip_kiln::kiln::ast::names::OverloadedOperator;
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::templates::Requirement;
use slip_kiln::kiln::ast::{AttrId, DeclId, ExprId, StmtId};
use slip_kiln::kiln::source::Loc;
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
const NO_PARENT: u32 = u32::MAX;

/// One node in the flat pre-order parent map (16 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct NodeEntry {
    /// Packed sort tag (top 3 bits) and subject number (low 29 bits).
    value: u32,
    /// Index of the parent in `Tree::nodes`, or `NO_PARENT` for a root.
    parent: u32,
    /// Exclusive end index in `Tree::nodes` of this node's subtree.
    subtree_end: u32,
    /// `Syntax as u8`.
    syntax: u8,
    /// `Part as u8` (in its parent).
    part: u8,
    /// `Op as u8` (for operator expressions; `Op::None` otherwise).
    op: u8,
    /// Reserved flags.
    _flags: u8,
}

const _: () = assert!(size_of::<NodeEntry>() == 16);

#[inline]
fn pack_value(v: Value) -> u32 {
    debug_assert!(v.number() <= NUM_MASK, "subject number exceeds 29 bits");
    (u32::from(v.tag()) << TAG_SHIFT) | (v.number() & NUM_MASK)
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
    /// Packed `Value` -> index in `nodes`.
    index: HashMap<u32, u32>,
    /// Node indices grouped by `Syntax`, each bucket sorted in source order of
    /// first written token (outermost first on tie).
    by_syntax: Vec<u32>,
    /// CSR offsets into `by_syntax` (`Syntax::COUNT + 1` entries).
    by_syntax_off: [u32; Syntax::COUNT + 1],
}

impl Tree {
    pub(super) fn has_expr(&self, n: u32) -> bool {
        self.index.contains_key(&pack_value(Value::Expression(Expression(n))))
    }

    pub(super) fn has_decl(&self, n: u32) -> bool {
        self.index.contains_key(&pack_value(Value::Declaration(Declaration(n))))
    }

    pub(super) fn len(&self) -> usize {
        self.nodes.len()
    }

    fn idx(&self, v: Value) -> Option<usize> {
        self.index.get(&pack_value(v)).map(|&i| i as usize)
    }

    pub(super) fn iter_expressions(&self) -> impl Iterator<Item = u32> + '_ {
        self.nodes.iter().filter_map(|e| match unpack_value(e.value) {
            Value::Expression(Expression(n)) => Some(n),
            _ => None,
        })
    }
}

/// Temporary mutable node used during the single build walk before flattening
/// into the compact 16-byte pre-order `Vec<NodeEntry>`.
struct Draft {
    value: Value,
    syntax: Syntax,
    part: Part,
    op: Op,
    first: Loc,
    end: Loc,
    parent: Option<u32>,
    children: Vec<u32>,
}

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
    Decl { d: DeclId, parent: Option<u32>, part: Part },
    Stmt { s: StmtId, owner: u32, part: Part },
    Expr { e: ExprId, owner: u32, part: Part },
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

    fn add_node(
        &mut self,
        value: Value,
        parent: Option<u32>,
        syntax: Syntax,
        part: Part,
        op: Op,
        locs: (Loc, Loc),
    ) -> u32 {
        let (first, end) = locs;
        let id = self.drafts.len() as u32;
        self.drafts.push(Draft {
            value,
            syntax,
            part: if parent.is_some() { part } else { Part::None },
            op,
            first,
            end,
            parent,
            children: Vec::new(),
        });
        if let Some(p) = parent {
            self.drafts[p as usize].children.push(id);
        }
        id
    }

    fn attach_ref(&mut self, r: Reference, parent: u32, part: Part) {
        if !self.seen_ref.insert(r.0) {
            return;
        }
        let locs = self.subj.reference_locs(r);
        self.add_node(Value::Reference(r), Some(parent), Syntax::None, part, Op::None, locs);
    }

    fn attach_expr_refs(&mut self, e: ExprId, node_id: u32) {
        let Some(entry_idx) = self.subj.reference_index(e) else { return };
        let wr = &self.subj.refs[entry_idx as usize];
        if let Some(r) = self.subj.reference_at(wr.name.lo) {
            self.attach_ref(r, node_id, Part::Name);
        }
        if let Some(nns_refs) = self.nns_by_first.get(&wr.first.to_raw()).cloned() {
            for r_id in nns_refs {
                self.attach_ref(Reference(r_id), node_id, Part::Specifiers);
            }
        }
    }

    fn run(mut self) -> Tree {
        let ast = self.subj.ast();
        // Seed top-level declarations from the translation unit in reverse
        // order so popping visits them left-to-right.
        let members: Vec<DeclId> = ast.decls.members(ast.tu).collect();
        for m in members.into_iter().rev() {
            self.stack.push(Walk::Decl { d: m, parent: None, part: Part::None });
        }

        while let Some(item) = self.stack.pop() {
            match item {
                Walk::Decl { d, parent, part } => self.visit_decl(d, parent, part),
                Walk::Stmt { s, owner, part } => self.visit_stmt(s, owner, part),
                Walk::Expr { e, owner, part } => self.visit_expr(e, owner, part),
            }
        }

        // Attach remaining live references (type/base/mem-init/qualifier/template
        // references not already attached as a DeclRefExpr/MemberExpr name) to
        // their innermost enclosing node that accepts `Part::Specifiers`.
        self.attach_remaining_refs();

        self.flatten()
    }

    fn visit_decl(&mut self, d: DeclId, parent: Option<u32>, part: Part) {
        let s = self.subj;
        let ast = s.ast();
        let d = s.as_written(d);
        if !self.seen_decl.insert(d.index()) {
            return;
        }
        if d != ast.tu && s.instantiated_or_implicit(d) {
            return;
        }
        let k = s.kind(d);

        // Transparent declaration wrappers: descend directly under the same
        // parent and part.
        match k {
            DeclKind::LinkageSpec | DeclKind::Export => {
                let members: Vec<DeclId> = ast.decls.members(d).collect();
                for m in members.into_iter().rev() {
                    self.stack.push(Walk::Decl { d: m, parent, part });
                }
                return;
            }
            DeclKind::Friend => {
                match slip_kiln::written::friend_target(ast, d) {
                    FriendTarget::Decl(x) | FriendTarget::Type { owned_tag: Some(x), .. } => {
                        self.stack.push(Walk::Decl { d: x, parent, part });
                    }
                    FriendTarget::Type { owned_tag: None, .. } => {}
                }
                return;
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
            | DeclKind::ConstevalBlock => return,
            _ => {}
        }

        // Filter out non-written declarations. Parameters and template
        // parameters are written whenever their enclosing declaration is
        // reached by the walk; all other declarations must have a written
        // declaration-extent row (which excludes explicit instantiations and
        // compiler-synthesized declarations).
        let is_param = k == DeclKind::ParmVar || template_parm_kind(k);
        if !is_param && !s.written(d) {
            return;
        }

        let syntax = s.decl_syntax(d);
        let locs = s.decl_locs(d);
        let node_id = self.add_node(
            Value::Declaration(Declaration(d.index())),
            parent,
            syntax,
            part,
            Op::None,
            locs,
        );

        let mut work: Vec<Walk> = Vec::new();
        self.collect_decl_children(d, node_id, syntax, &mut work);
        self.stack.extend(work.into_iter().rev());
    }

    fn collect_decl_children(
        &mut self,
        d: DeclId,
        owner: u32,
        syntax: Syntax,
        work: &mut Vec<Walk>,
    ) {
        let s = self.subj;
        let ast = s.ast();
        let decls = &ast.decls;
        let k = s.kind(d);

        // Template head parameters and pattern (for templates and partial
        // specialisations).
        let mut body_decl = d;
        if let Some(t) = ast.template_info(d) {
            let list = ast.templates.param_list(t.params);
            for p in ast.lists.iter::<DeclId>(list.params) {
                work.push(Walk::Decl { d: p, parent: Some(owner), part: Part::TemplateParameters });
            }
            if k == DeclKind::Concept
                && let Some(c) = t.constraint
            {
                work.push(Walk::Expr { e: c, owner, part: Part::Initializer });
            }
            if let Some(pat) = t.pattern {
                self.seen_decl.insert(pat.index());
                body_decl = pat;
            }
        } else if let Some((_, pi)) = ast.partial_spec_info(d) {
            let list = ast.templates.param_list(pi.params);
            for p in ast.lists.iter::<DeclId>(list.params) {
                work.push(Walk::Decl { d: p, parent: Some(owner), part: Part::TemplateParameters });
            }
        }

        // Template parameter default argument (non-type template parameter).
        if template_parm_kind(k)
            && let Some(arg) = ast.templates.defaults.get(d)
            && let slip_kiln::kiln::ast::types::ArgView::Expr { expr, .. } = arg.view()
        {
            work.push(Walk::Expr { e: expr, owner, part: Part::Initializer });
        }

        let bk = s.kind(body_decl);
        if function_kind(bk) {
            self.collect_function_children(body_decl, owner, work);
        } else if bk == DeclKind::ParmVar {
            if let Some(e) = decls.param(body_decl).and_then(|p| p.default_arg) {
                work.push(Walk::Expr { e, owner, part: Part::Initializer });
            }
        } else if let Some(v) = decls.var(body_decl) {
            if let Some(e) = v.init {
                work.push(Walk::Expr { e, owner, part: Part::Initializer });
            }
        } else if let Some(f) = decls.field(body_decl) {
            if let Some(e) = f.init {
                work.push(Walk::Expr { e, owner, part: Part::Initializer });
            }
        } else if let Some(x) = decls.enumerator(body_decl) {
            if let Some(e) = x.init {
                work.push(Walk::Expr { e, owner, part: Part::Initializer });
            }
        } else if let Some(sa) = decls.static_assert(body_decl) {
            work.push(Walk::Expr { e: sa.cond, owner, part: Part::Condition });
            if let Some(msg) = sa.message {
                work.push(Walk::Expr { e: msg, owner, part: Part::Operand });
            }
        } else if decls.member_list(body_decl).is_some() {
            let member_part = match syntax {
                Syntax::EnumDefinition => Part::Enumerators,
                _ => Part::Members,
            };
            for m in decls.members(body_decl) {
                work.push(Walk::Decl { d: m, parent: Some(owner), part: member_part });
            }
        }

        // Attributes with written expressions (`alignas(expr)`, `assume(expr)`):
        // attach only if the syntax allows `Part::Specifiers`? In API-T1,
        // attributes are not nodes (API-T3/T4), so skip attribute expressions
        // unless needed; wait — `alignas(expr)` expressions inside declarations
        // shouldn't appear under a disallowed part. Only walk if `has_list_part(Specifiers)`?
        // Actually `Specifiers` accepts expressions too if needed, or we only
        // walk `AttrKind::ASSUME` in statements (handled in `visit_stmt`).
        let _ = (AttrKind::ALIGNED, AttrNode::IMPLICIT, AttrId::try_new(0));
    }

    fn collect_function_children(&mut self, fdecl: DeclId, owner: u32, work: &mut Vec<Walk>) {
        let ast = self.subj.ast();
        let Some(f) = ast.decls.function(fdecl) else { return };
        for p in ast.lists.iter::<DeclId>(f.params) {
            work.push(Walk::Decl { d: p, parent: Some(owner), part: Part::Parameters });
        }
        for init in ast.ctor_inits(fdecl).filter(|i| i.is_written()) {
            work.push(Walk::Expr { e: init.init, owner, part: Part::MemberInitializers });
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
                push_var(i.cond_var, &mut work);
                push_ex(i.cond, &mut work);
                push_st(i.then, &mut work);
                push_st(i.els, &mut work);
            }
            StmtKind::SwitchStmt => {
                let w = *stmts.switch_data(s);
                push_st(w.init, &mut work);
                push_var(w.cond_var, &mut work);
                push_ex(Some(w.cond), &mut work);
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
                push_var(l.cond_var, &mut work);
                push_ex(l.cond, &mut work);
                push_ex(l.inc, &mut work);
                push_st(l.body, &mut work);
            }
            StmtKind::CXXForRangeStmt => {
                let r = *stmts.range_for_data(s);
                push_st(r.init, &mut work);
                push_var(Some(r.loop_var), &mut work);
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

    fn visit_expr(&mut self, e: ExprId, owner: u32, part: Part) {
        let s = self.subj;
        let ast = s.ast();
        let exprs = &ast.exprs;

        // Unwrap compiler-added transparent wrappers; never unwrap ParenExpr!
        let Some(e) = s.unwrap_written_expr(e) else { return };

        // Special pass-through for designated `InitListExpr` without braces of
        // its own: its written children attach to `owner` under `part`.
        let n = exprs.get(e);
        if n.kind() == ExprKind::InitListExpr && n.has(ExprFlags::DESIGNATED) {
            let list = exprs.syntactic_list(e).unwrap_or(e);
            let inits: Vec<ExprId> =
                ast.lists.iter::<ExprId>(exprs.init_list_inits(list)).collect();
            for c in inits.into_iter().rev() {
                self.stack.push(Walk::Expr { e: c, owner, part });
            }
            return;
        }

        if !self.seen_expr.insert(e.index()) {
            return;
        }

        let (syntax, op) = s.classify_expr(e);
        let locs = s.expr_locs(e);
        let node_id = self.add_node(
            Value::Expression(Expression(e.index())),
            Some(owner),
            syntax,
            part,
            op,
            locs,
        );

        let mut work: Vec<Walk> = Vec::new();
        self.collect_expr_children(e, node_id, syntax, &mut work);
        self.stack.extend(work.into_iter().rev());
    }

    #[allow(clippy::too_many_lines, reason = "one arm per ExprKind")]
    fn collect_expr_children(
        &mut self,
        expr: ExprId,
        node_id: u32,
        syntax: Syntax,
        work: &mut Vec<Walk>,
    ) {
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
                self.attach_expr_refs(expr, node_id);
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
                    push(exprs.operand(expr), Part::Object, work);
                }
                self.attach_expr_refs(expr, node_id);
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
                    push(first_arg, Part::Object, work);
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
            ExprKind::BinaryConditionalOperator => {
                let kids = exprs.children(expr, &ast.lists);
                if let Some(&cond) = kids.first() {
                    push(cond, Part::Condition, work);
                }
                if let Some(&el) = kids.get(1) {
                    push(el, Part::ElseBranch, work);
                }
            }
            ExprKind::ArraySubscriptExpr => {
                let [base, idx] = exprs.operands(expr);
                push(base, Part::Object, work);
                push(idx, Part::Arguments, work);
            }
            ExprKind::CXXFunctionalCastExpr => {
                let op_e = exprs.operand(expr);
                if syntax == Syntax::Construction {
                    // Functional cast constructing a class type: flatten an
                    // unwritten `CXXConstructExpr` so its written arguments
                    // become `Part::Arguments` directly.
                    let inner = subj.unwrap_transparent_only(op_e);
                    if exprs.get(inner).kind() == ExprKind::CXXConstructExpr
                        && exprs.end_loc(inner).is_none()
                    {
                        for a in ast.lists.iter::<ExprId>(exprs.construct_args(inner)) {
                            if exprs.get(a).kind() != ExprKind::CXXDefaultArgExpr {
                                push(a, Part::Arguments, work);
                            }
                        }
                    } else {
                        push(op_e, Part::Arguments, work);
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
                    if let Some(t) = ast.template_info(op_decl) {
                        let list = ast.templates.param_list(t.params);
                        for p in ast.lists.iter::<DeclId>(list.params) {
                            work.push(Walk::Decl {
                                d: p,
                                parent: Some(node_id),
                                part: Part::TemplateParameters,
                            });
                        }
                    }
                    let op_fn =
                        ast.template_info(op_decl).and_then(|t| t.pattern).unwrap_or(op_decl);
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
                if let Some(sz) = nx.array_size {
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
            ExprKind::RequiresExpr => {
                if let Some(req) = ast.requires_of(expr) {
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
            ExprKind::CoawaitExpr | ExprKind::CoyieldExpr => {
                push(exprs.coawait_operand(expr, &ast.lists), Part::Operand, work);
            }
            _ => {
                for child in exprs.children(expr, &ast.lists) {
                    push(child, Part::Arguments, work);
                }
            }
        }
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

    /// Attaches live references not already claimed as a `DeclRefExpr` or
    /// `MemberExpr` name to their innermost enclosing written node that
    /// accepts `Part::Specifiers`.
    fn attach_remaining_refs(&mut self) {
        let total = self.subj.reference_count();
        let mut unattached: Vec<Reference> = Vec::new();
        for i in 0..total {
            if !self.seen_ref.contains(i as u32) {
                unattached.push(Reference(i as u32));
            }
        }
        if unattached.is_empty() {
            return;
        }

        // Collect (start_loc, end_loc, draft_idx) for all candidate owners that
        // accept `Part::Specifiers`, sorted by start_loc (outermost first on tie).
        let sm = self.subj.sm;
        let mut spans: Vec<(Loc, Loc, u32)> = Vec::new();
        for (idx, d) in self.drafts.iter().enumerate() {
            if !d.syntax.has_list_part(Part::Specifiers) {
                continue;
            }
            if d.first.is_valid() && d.end.is_valid() {
                spans.push((d.first, d.end, idx as u32));
            }
        }
        spans.sort_by(|a, b| {
            super::unit_order(sm, a.0, b.0)
                .then_with(|| super::unit_order(sm, b.1, a.1))
                .then(a.2.cmp(&b.2))
        });

        // For each unattached reference, pick the innermost enclosing span
        // containing `ref_first` (using `unit_order` on expansion/file locs).
        for r in unattached {
            let (r_first, r_end) = self.subj.reference_locs(r);
            let owner = if r_first.is_valid() {
                // Find the last span starting at or before `r_first` whose `end`
                // is at or after `r_first` (preferring the narrowest span).
                let hi = spans.partition_point(|&(lo, _, _)| {
                    super::unit_order(sm, lo, r_first) != Ordering::Greater
                });
                let mut best: Option<(Loc, Loc, u32)> = None;
                for &(lo, end, idx) in spans[..hi].iter().rev() {
                    if super::unit_order(sm, r_first, end) != Ordering::Greater {
                        let better = match best {
                            None => true,
                            Some((blo, bend, _)) => {
                                // Prefer strictly later start, or same start
                                // and strictly earlier end (innermost).
                                super::unit_order(sm, lo, blo) == Ordering::Greater
                                    || (super::unit_order(sm, lo, blo) == Ordering::Equal
                                        && super::unit_order(sm, end, bend) == Ordering::Less)
                            }
                        };
                        if better {
                            best = Some((lo, end, idx));
                        }
                    }
                }
                best.map(|(_, _, idx)| idx)
            } else {
                None
            };

            if let Some(parent_idx) = owner {
                self.attach_ref(r, parent_idx, Part::Specifiers);
            } else if self.seen_ref.insert(r.0) {
                self.add_node(
                    Value::Reference(r),
                    None,
                    Syntax::None,
                    Part::None,
                    Op::None,
                    (r_first, r_end),
                );
            }
        }
    }

    /// Sorts every parent's children by source order of first written token,
    /// flattens into pre-order `Vec<NodeEntry>` (16 bytes each), and builds
    /// the CSR `by_syntax` index sorted strictly in source order.
    fn flatten(mut self) -> Tree {
        enum Frame {
            Enter(u32, u32), // (draft_idx, flat_parent)
            Leave(u32),      // flat_idx
        }
        let sm = self.subj.sm;
        let cmp_draft = |a: u32, b: u32, drafts: &[Draft]| -> Ordering {
            let da = &drafts[a as usize];
            let db = &drafts[b as usize];
            super::unit_order(sm, da.first, db.first)
                .then_with(|| super::unit_order(sm, db.end, da.end))
                .then(a.cmp(&b))
        };

        // Sort each parent's children in source order.
        let mut roots: Vec<u32> = Vec::new();
        for (i, d) in self.drafts.iter().enumerate() {
            if d.parent.is_none() {
                roots.push(i as u32);
            }
        }
        let drafts_len = self.drafts.len();
        for i in 0..drafts_len {
            let mut kids = std::mem::take(&mut self.drafts[i].children);
            if kids.len() > 1 {
                kids.sort_by(|&a, &b| cmp_draft(a, b, &self.drafts));
            }
            self.drafts[i].children = kids;
        }
        roots.sort_by(|&a, &b| cmp_draft(a, b, &self.drafts));

        // Iterative pre-order flattening into `nodes`.
        let mut nodes: Vec<NodeEntry> = Vec::with_capacity(drafts_len);
        let mut index: HashMap<u32, u32> = HashMap::with_capacity(drafts_len);
        let mut flat_locs: Vec<(Loc, Loc)> = Vec::with_capacity(drafts_len);
        let mut stack: Vec<Frame> = Vec::with_capacity(64);
        for &r in roots.iter().rev() {
            stack.push(Frame::Enter(r, NO_PARENT));
        }

        while let Some(frame) = stack.pop() {
            match frame {
                Frame::Enter(d_idx, flat_parent) => {
                    let flat_idx = nodes.len() as u32;
                    let d = &self.drafts[d_idx as usize];
                    let packed = pack_value(d.value);
                    nodes.push(NodeEntry {
                        value: packed,
                        parent: flat_parent,
                        subtree_end: flat_idx + 1,
                        syntax: d.syntax as u8,
                        part: d.part as u8,
                        op: d.op as u8,
                        _flags: 0,
                    });
                    index.insert(packed, flat_idx);
                    flat_locs.push((d.first, d.end));
                    stack.push(Frame::Leave(flat_idx));
                    for &child in d.children.iter().rev() {
                        stack.push(Frame::Enter(child, flat_idx));
                    }
                }
                Frame::Leave(flat_idx) => {
                    nodes[flat_idx as usize].subtree_end = nodes.len() as u32;
                }
            }
        }

        // Build CSR `by_syntax`, each bucket sorted strictly in source order
        // of first written token (outermost first on tie).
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
                    let (fa, ea) = flat_locs[a as usize];
                    let (fb, eb) = flat_locs[b as usize];
                    super::unit_order(sm, fa, fb)
                        .then_with(|| super::unit_order(sm, eb, ea))
                        .then(a.cmp(&b))
                });
            }
        }

        Tree { nodes, index, by_syntax, by_syntax_off }
    }
}

impl KilnSubject<'_> {
    /// Builds the written tree on first tree query and caches it.
    pub(super) fn tree(&self) -> &Tree {
        self.tree.get_or_init(|| Builder::new(self).run())
    }

    /// Whether the written tree has been built for this subject (0 or 1).
    pub(super) fn is_tree_built(&self) -> u64 {
        u64::from(self.tree.get().is_some())
    }

    /// Number of nodes in the written tree (builds the tree if needed). For tests.
    pub fn tree_node_count(&self) -> usize {
        self.tree().len()
    }

    /// Unwraps compiler-added transparent wrappers (`ImplicitCastExpr`,
    /// `MaterializeTemporaryExpr`, `CXXBindTemporaryExpr`, `ExprWithCleanups`,
    /// `ConstantExpr`, `CXXStdInitializerListExpr`, implicit conversion
    /// `CXXMemberCallExpr`, unwritten 1-arg converting `CXXConstructExpr`,
    /// `DesignatedInitExpr`, `PseudoObjectExpr`), and returns `None` for
    /// compiler-synthesized nothing-written nodes (`CXXDefaultArgExpr`,
    /// `CXXDefaultInitExpr`, `ImplicitValueInitExpr`, `NoInitExpr`,
    /// `ArrayInitLoopExpr`, `ArrayInitIndexExpr`, `OpaqueValueExpr`,
    /// `CXXInheritedCtorInitExpr`, implicit `CXXThisExpr`, implicit
    /// `CoawaitExpr`, unwritten 0-arg `CXXConstructExpr`).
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
            DeclKind::CXXRecord | DeclKind::ClassTemplateSpecialization => Syntax::ClassDefinition,
            DeclKind::Enum => Syntax::EnumDefinition,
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

            ExprKind::CXXFunctionalCastExpr => {
                if exprs.cast_kind(e) == CastKind::ConstructorConversion {
                    (Syntax::Construction, Op::None)
                } else {
                    (Syntax::Cast, Op::None)
                }
            }
            ExprKind::CXXConstructExpr
            | ExprKind::CXXTemporaryObjectExpr
            | ExprKind::CXXUnresolvedConstructExpr
            | ExprKind::CXXScalarValueInitExpr => (Syntax::Construction, Op::None),

            ExprKind::InitListExpr | ExprKind::CXXParenListInitExpr | ExprKind::ParenListExpr => {
                (Syntax::BracedList, Op::None)
            }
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

    /// First and end `Loc` of declaration `d`, for source ordering and
    /// reference containment.
    fn decl_locs(&self, d: DeclId) -> (Loc, Loc) {
        let ast = self.ast;
        if let Some(ext) = ast.decl_extent(d) {
            let lo = if ext.full.lo.is_valid() {
                ext.full.lo
            } else if ext.own.lo.is_valid() {
                ext.own.lo
            } else {
                ast.decls.get(d).loc()
            };
            let hi = if ext.full.hi.is_valid() {
                ext.full.hi
            } else if ext.own.hi.is_valid() {
                ext.own.hi
            } else {
                lo
            };
            return (lo, hi);
        }
        let loc = ast.decls.get(d).loc();
        (loc, loc)
    }

    /// First and last token `Loc` of expression `e`, for source ordering and
    /// reference containment. Never triggers `call_index`.
    fn expr_locs(&self, e: ExprId) -> (Loc, Loc) {
        if let Ok((first, last)) = self.expr_tokens(e) {
            return (first, last);
        }
        let lo = self.ast.begin_loc(e);
        let hi = self.ast.exprs.end_loc(e).unwrap_or(lo);
        (lo, hi)
    }

    fn node_locs(&self, v: Value) -> (Loc, Loc) {
        match v {
            Value::Declaration(Declaration(n)) => {
                self.decl(n).map_or((Loc::INVALID, Loc::INVALID), |d| self.decl_locs(d))
            }
            Value::Expression(Expression(n)) => {
                self.expr(n).map_or((Loc::INVALID, Loc::INVALID), |e| self.expr_locs(e))
            }
            Value::Reference(r) => self.reference_locs(r),
            Value::Entity(_) => (Loc::INVALID, Loc::INVALID),
        }
    }

    fn node_order(&self, a: Value, b: Value) -> Ordering {
        let (fa, ea) = self.node_locs(a);
        let (fb, eb) = self.node_locs(b);
        self.order(fa, fb).then_with(|| self.order(eb, ea)).then(a.cmp(&b))
    }

    // ---- Subject queries (§6.9) ---------------------------------------------

    pub(super) fn tree_entity_of_opt(&self, d: Declaration) -> Option<crate::subject::Entity> {
        let decl = self.decl(d.0)?;
        value_kind(self.kind(decl)).then(|| crate::subject::Entity(self.entity(decl).index()))
    }

    /// `callee_of` extended for operators and general calls (`spec/api.md` §6.7, §6.9).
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
        let tree = self.tree();
        tree.idx(v).and_then(|i| Syntax::from_u8(tree.nodes[i].syntax)).unwrap_or(Syntax::None)
    }

    pub(super) fn tree_operator_of(&self, x: Expression) -> Op {
        let tree = self.tree();
        tree.idx(Value::Expression(x))
            .and_then(|i| Op::from_u8(tree.nodes[i].op))
            .unwrap_or(Op::None)
    }

    pub(super) fn tree_parent_node_of(&self, v: Value) -> Option<Value> {
        let tree = self.tree();
        let i = tree.idx(v)?;
        let p = tree.nodes[i].parent;
        (p != NO_PARENT).then(|| unpack_value(tree.nodes[p as usize].value))
    }

    pub(super) fn tree_part_of(&self, v: Value) -> Part {
        let tree = self.tree();
        tree.idx(v).and_then(|i| Part::from_u8(tree.nodes[i].part)).unwrap_or(Part::None)
    }

    pub(super) fn tree_child_of(&self, v: Value, part: Part) -> Option<Value> {
        let tree = self.tree();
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
        let tree = self.tree();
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
        let tree = self.tree();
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
        let tree = self.tree();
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
                let mut out: Vec<Value> = tree.nodes[start..end]
                    .iter()
                    .filter(|n| n.syntax == target)
                    .map(|n| unpack_value(n.value))
                    .collect();
                if out.len() > 1 {
                    out.sort_by(|&a, &b| self.node_order(a, b));
                }
                out
            }
        }
    }

    pub(super) fn tree_enclosing_declaration_of(&self, v: Value) -> Option<Declaration> {
        let tree = self.tree();
        let mut cur = tree.idx(v)?;
        loop {
            let p = tree.nodes[cur].parent;
            if p == NO_PARENT {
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
        let tree = self.tree.get()?;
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
