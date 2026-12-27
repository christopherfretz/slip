// Throwaway probe: what the front end records for each written node, and a
// prototype parent walk over those records.
use kiln_ast::clause_extents::AttrTarget;
use kiln_ast::decl::{DeclFlags, DeclKind, Defaulted, FriendTarget};
use kiln_ast::expr::{BinaryOp, ExprFlags, ExprKind};
use kiln_ast::expr_extent::WrittenExtents;
use kiln_ast::stmt::StmtKind;
use kiln_ast::stmt_extent::StmtExtents;
use kiln_ast::templates::{PatternMemInitArgs, Requirement, SpecKind};
use kiln_ast::types::ArgView;
use kiln_ast::{Ast, DeclId, ExprId, LambdaId, StmtId};
use kiln_driver::front_end::{FrontEnd, FrontEndOptions, run_front_end};
use kiln_source::{Loc, Span};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum N {
    D(DeclId),
    /// the pattern of a template, under its template
    P(DeclId),
    S(StmtId),
    E(ExprId),
    MemInit(DeclId, u32),
    Base(DeclId, u32),
    Cap(LambdaId, u32),
    Targ(u32, u32),
    Attr(u32, u32),
}
struct Node {
    n: N,
    parent: u32,
    part: &'static str,
    first: Loc,
    last: Option<Loc>, // first token of the last token; None when `end` is given
    end: Loc,
}
struct Walk<'a> {
    ast: &'a Ast,
    ex: &'a StmtExtents<'a>,
    nodes: Vec<Node>,
    stack: Vec<(N, u32, &'static str, bool)>,
    seen: HashSet<N>,
    dup: Vec<(N, u32)>,
    attr_of_decl: HashMap<DeclId, Vec<u32>>,
    attr_of_stmt: HashMap<StmtId, Vec<u32>>,
    attr_of_base: HashMap<(DeclId, u32), Vec<u32>>,
    targ_used: HashSet<u32>,
    memo_dropped: HashMap<&'static str, u32>,
}
const NONE: u32 = u32::MAX;

fn inst(ast: &Ast, d: DeclId) -> bool {
    match (ast.spec_info(d), ast.member_spec_info(d)) {
        (Some((_, i)), _) => i.kind != SpecKind::ExplicitSpecialization,
        (None, Some((_, i))) => i.kind != SpecKind::ExplicitSpecialization,
        (None, None) => ast.templates.instantiated_from_map(d).is_some(),
    }
}

impl<'a> Walk<'a> {
    fn new(ast: &'a Ast, ex: &'a StmtExtents<'a>) -> Self {
        let mut w = Walk {
            ast, ex, nodes: vec![], stack: vec![], seen: HashSet::new(), dup: vec![],
            attr_of_decl: HashMap::new(), attr_of_stmt: HashMap::new(), attr_of_base: HashMap::new(),
            targ_used: HashSet::new(), memo_dropped: HashMap::new(),
        };
        for (i, s) in ast.clause_extents.attr_specifiers().iter().enumerate() {
            match s.target {
                AttrTarget::Decl(d) | AttrTarget::DeclaratorPart { decl: Some(d), .. } => w.attr_of_decl.entry(d).or_default().push(i as u32),
                AttrTarget::Stmt(s) => w.attr_of_stmt.entry(s).or_default().push(i as u32),
                AttrTarget::Base(d, n) => w.attr_of_base.entry((d, n)).or_default().push(i as u32),
                _ => {}
            }
        }
        w
    }
    /// compiler-made wrappers off; None = nothing written
    fn written(&self, mut e: ExprId) -> Option<ExprId> {
        let x = &self.ast.exprs;
        loop {
            let n = x.get(e);
            match n.kind() {
                ExprKind::CXXDefaultArgExpr | ExprKind::CXXDefaultInitExpr | ExprKind::ImplicitValueInitExpr
                | ExprKind::NoInitExpr | ExprKind::OpaqueValueExpr | ExprKind::ArrayInitLoopExpr | ExprKind::ArrayInitIndexExpr => return None,
                ExprKind::CXXThisExpr if x.this_is_implicit(e) => return None,
                ExprKind::ImplicitCastExpr | ExprKind::MaterializeTemporaryExpr | ExprKind::CXXBindTemporaryExpr
                | ExprKind::ConstantExpr | ExprKind::ExprWithCleanups | ExprKind::CXXStdInitializerListExpr => {
                    e = x.first_child(e, &self.ast.lists)?;
                }
                ExprKind::PseudoObjectExpr => e = x.pseudo_syntactic(e, &self.ast.lists),
                ExprKind::SubstNonTypeTemplateParmExpr => e = x.subst_replacement(e),
                ExprKind::CXXConstructExpr if x.end_loc(e).is_none() => {
                    let a: Vec<ExprId> = self.ast.lists.iter::<ExprId>(x.construct_args(e))
                        .filter(|&a| x.get(a).kind() != ExprKind::CXXDefaultArgExpr).collect();
                    match a.len() { 0 => return None, 1 => e = a[0], _ => return Some(e) }
                }
                // conversion function call kiln made
                ExprKind::CXXMemberCallExpr if self.ex.exprs().get(e).is_none() || self.conv(e) => {
                    e = x.first_child(x.callee(e), &self.ast.lists)?;
                }
                _ => return Some(e),
            }
        }
    }
    fn conv(&self, e: ExprId) -> bool {
        let x = &self.ast.exprs;
        let c = x.callee(e);
        x.get(c).kind() == ExprKind::MemberExpr && self.ast.decls.get(x.decl(c)).kind() == DeclKind::CXXConversion && x.get(c).loc() == self.ast.begin_loc(e)
    }
    fn push(&mut self, n: N, p: u32, part: &'static str) { self.stack.push((n, p, part, false)); }
    fn ext(&self, n: N) -> (Loc, Option<Loc>, Loc) {
        let bad = (Loc::INVALID, None, Loc::INVALID);
        let pair = |p: Option<(Loc, Loc)>| p.map_or(bad, |(a, b)| (a, Some(b), Loc::INVALID));
        let c = &self.ast.clause_extents;
        match n {
            N::E(e) => pair(self.ex.exprs().get(e)),
            N::S(s) => pair(self.ex.get(s)),
            N::D(d) => self.ast.decl_extent(d).map_or(bad, |x| (x.full.lo, None, x.full.hi)),
            N::P(d) => self.ast.decl_extent(d).map_or(bad, |x| (x.own.lo, None, x.own.hi)),
            N::MemInit(d, i) => pair(c.mem_inits(self.ast, d).and_then(|l| l.items.get(i as usize)).map(|x| (x.first, x.last))),
            N::Base(d, i) => pair(c.bases(self.ast, d).and_then(|l| l.items.get(i as usize)).map(|x| (x.first, x.last))),
            N::Cap(l, i) => pair(c.lambda_captures(l).and_then(|l| l.items.get(i as usize)).map(|x| (x.first, x.last))),
            N::Targ(l, i) => pair(c.template_arg_lists().get(l as usize).and_then(|l| l.items.get(i as usize)).map(|x| (x.first, x.last))),
            N::Attr(s, i) => pair(c.attr_specifiers().get(s as usize).and_then(|l| l.items.get(i as usize)).map(|x| (x.first, x.last))),
        }
    }
    fn run(&mut self) {
        let tops: Vec<DeclId> = self.ast.decls.members(self.ast.tu).collect();
        for d in tops.into_iter().rev() { self.push(N::D(d), NONE, "none"); }
        while let Some((n, p, part, noinit)) = self.stack.pop() { 
            let at = self.stack.len();
            self.visit(n, p, part, noinit);
            self.stack[at..].reverse();
        }
    }
    fn add(&mut self, n: N, parent: u32, part: &'static str) -> Option<u32> {
        if !self.seen.insert(n) { self.dup.push((n, parent)); return None; }
        let (first, last, end) = self.ext(n);
        self.nodes.push(Node { n, parent, part, first, last, end });
        Some(self.nodes.len() as u32 - 1)
    }
    fn attrs(&mut self, l: Option<Vec<u32>>, me: u32) {
        for s in l.into_iter().flatten() {
            for i in 0..self.ast.clause_extents.attr_specifiers()[s as usize].items.len() as u32 { self.push(N::Attr(s, i), me, "attributes"); }
        }
    }
    fn targs(&mut self, id: Option<kiln_ast::clause_extents::TemplateArgListId>, sem: Option<kiln_ast::ArgListId>, me: u32) -> bool {
        let Some(id) = id else { return false };
        self.targ_used.insert(id.0);
        let items = self.ast.clause_extents.template_arg_lists()[id.0 as usize].items.len();
        let sems: Vec<_> = sem.map(|l| self.ast.types.args(l).to_vec()).unwrap_or_default();
        for i in 0..items {
            // the argument's own expression hangs under the clause: only when the counts agree
            let _ = &sems;
            self.stack.push((N::Targ(id.0, i as u32), me, "template_arguments", false));
        }
        true
    }
    #[allow(clippy::cognitive_complexity)]
    fn visit(&mut self, n: N, p: u32, part: &'static str, noinit: bool) {
        let ast = self.ast;
        match n {
            N::D(d) | N::P(d) => {
                let k = ast.decls.get(d).kind();
                let pat = matches!(n, N::P(_));
                match k {
                    DeclKind::Friend => {
                        match ast.decls.friend_target(d) {
                            FriendTarget::Decl(x) | FriendTarget::Type { owned_tag: Some(x), .. } => { self.push(N::D(x), p, part); }
                            _ => { self.add(n, p, part); }
                        }
                        return;
                    }
                    DeclKind::UsingShadow | DeclKind::ConstructorUsingShadow | DeclKind::ImplicitParam | DeclKind::RequiresExprBody | DeclKind::Label => return,
                    _ => {}
                }
                if inst(ast, d) && ast.decl_extent(d).is_none() { return; }
                if ast.decls.get(d).has(DeclFlags::IMPLICIT) { return; }
                let Some(me) = self.add(n, p, part) else { return };
                if inst(ast, d) { return; } // explicit instantiation
                let a = self.attr_of_decl.get(&d).cloned();
                self.attrs(a, me);
                if let Some(t) = ast.template_info(d) {
                    let l = ast.templates.param_list(t.params);
                    for x in ast.lists.iter::<DeclId>(l.params) { self.push(N::D(x), me, "template_parameters"); }
                    if let Some(r) = l.requires { self.push(N::E(r), me, "requires"); }
                    if let Some(c) = t.constraint { self.push(N::E(c), me, "initializer"); }
                    if let Some(x) = t.pattern { self.push(N::P(x), me, "inner"); }
                    return;
                }
                if let Some((_, pi)) = ast.partial_spec_info(d) {
                    let l = ast.templates.param_list(pi.params);
                    for x in ast.lists.iter::<DeclId>(l.params) { self.push(N::D(x), me, "template_parameters"); }
                    if let Some(r) = l.requires { self.push(N::E(r), me, "requires"); }
                }
                let id = ast.clause_extents.template_args_of_decl(ast, d);
                if id.is_some() && !pat { self.targs(id, None, me); }
                if let Some(pi) = ast.template_parm(d) {
                    if let Some(l) = pi.params {
                        for x in ast.lists.iter::<DeclId>(ast.templates.param_list(l).params) { self.push(N::D(x), me, "template_parameters"); }
                    }
                    if let Some(a) = ast.templates.defaults.get(d) && let ArgView::Expr { expr, .. } = a.view() { self.push(N::E(expr), me, "initializer"); }
                    return;
                }
                if let Some(f) = ast.decls.function(d) {
                    for x in ast.lists.iter::<DeclId>(f.params) { self.push(N::D(x), me, "parameters"); }
                    if let Some(&r) = ast.templates.trailing_requires.get(d) { self.push(N::E(r), me, "requires"); }
                    if let Some(l) = ast.clause_extents.raw_mem_inits(d) {
                        for i in 0..l.items.len() as u32 { self.push(N::MemInit(d, i), me, "member_initializers"); }
                    }
                    if f.spec.defaulted() == Defaulted::No && let Some(b) = f.body { self.push(N::S(b), me, "body"); }
                    return;
                }
                if let Some(x) = ast.decls.param(d) { if let Some(e) = x.default_arg { self.push(N::E(e), me, "initializer"); } return; }
                if let Some(v) = ast.decls.var(d) { if !noinit && let Some(e) = v.init { self.push(N::E(e), me, "initializer"); } return; }
                if let Some(v) = ast.decls.field(d) { if let Some(e) = v.bit_width { self.push(N::E(e), me, "operand"); } if let Some(e) = v.init { self.push(N::E(e), me, "initializer"); } return; }
                if let Some(v) = ast.decls.enumerator(d) { if let Some(e) = v.init { self.push(N::E(e), me, "initializer"); } return; }
                if let Some(v) = ast.decls.static_assert(d) { self.push(N::E(v.cond), me, "condition"); if let Some(m) = v.message { self.push(N::E(m), me, "operand"); } return; }
                if let Some(l) = ast.clause_extents.raw_bases(d) {
                    for i in 0..l.items.len() as u32 { self.push(N::Base(d, i), me, "bases"); }
                }
                if ast.decls.member_list(d).is_some() {
                    let part = if k == DeclKind::Enum { "enumerators" } else { "members" };
                    for x in ast.decls.members(d) { self.push(N::D(x), me, part); }
                }
            }
            N::MemInit(d, i) => {
                let Some(me) = self.add(n, p, part) else { return };
                if let Some(pm) = ast.pattern_mem_inits(d) {
                    match pm.inits.get(i as usize).map(|x| &x.init) {
                        Some(PatternMemInitArgs::Paren { args, .. }) => for &a in args { self.push(N::E(a), me, "arguments"); },
                        Some(PatternMemInitArgs::List(e)) => self.push(N::E(*e), me, "initializer"),
                        None => {}
                    }
                } else if let Some(ci) = ast.ctor_inits(d).find(|c| u32::from(c.written_index) == i) {
                    self.push(N::E(ci.init), me, "initializer");
                }
            }
            N::Base(d, i) => {
                let Some(me) = self.add(n, p, part) else { return };
                let a = self.attr_of_base.get(&(d, i)).cloned();
                self.attrs(a, me);
            }
            N::Cap(l, i) => {
                let Some(me) = self.add(n, p, part) else { return };
                let l = ast.exprs.lambdas.get(l);
                let w: Vec<usize> = (0..l.captures.len()).filter(|&j| !l.captures[j].implicit).collect();
                if let Some(&j) = w.get(i as usize) && l.captures[j].init {
                    if let Some(e) = l.inits.and_then(|x| ast.lists.iter::<ExprId>(x).nth(j)) { self.push(N::E(e), me, "initializer"); }
                    else if let Some(e) = l.captures[j].var.and_then(|v| ast.decls.var(v)).and_then(|v| v.init) { self.push(N::E(e), me, "initializer"); }
                }
            }
            N::Targ(..) | N::Attr(..) => { self.add(n, p, part); }
            N::S(s) => self.stmt(s, p, part),
            N::E(e) => self.expr(e, p, part),
        }
    }
    fn stmt(&mut self, s: StmtId, p: u32, part: &'static str) {
        let ast = self.ast;
        let st = &ast.stmts;
        let k = st.get(s).kind();
        if k == StmtKind::CoroutineBodyStmt { return self.push(N::S(st.coroutine_body(s).body), p, part); }
        if k == StmtKind::NullStmt && self.ex.get(s).is_none() { return; }
        let Some(me) = self.add(N::S(s), p, part) else { return };
        let a = self.attr_of_stmt.get(&s).cloned();
        self.attrs(a, me);
        let mut es: Vec<(Option<ExprId>, &'static str)> = vec![];
        macro_rules! S { ($x:expr, $p:literal) => { if let Some(x) = $x { self.push(N::S(x), me, $p); } } }
        macro_rules! D { ($x:expr, $p:literal) => { if let Some(x) = $x { self.push(N::D(x), me, $p); } } }
        macro_rules! E { ($x:expr, $p:literal) => { if let Some(x) = $x { self.push(N::E(x), me, $p); } } }
        match k {
            StmtKind::CompoundStmt => for c in ast.lists.iter::<StmtId>(st.compound_body(s)) { S!(Some(c), "statements"); },
            StmtKind::DeclStmt => for c in ast.lists.iter::<DeclId>(st.decl_stmt_decls(s)) { D!(Some(c), "declarators"); },
            StmtKind::ExprStmt => E!(Some(st.expr_stmt_expr(s)), "operand"),
            StmtKind::IfStmt => { let i = *st.if_data(s); S!(i.init, "init"); if i.cond_var.is_some() { D!(i.cond_var, "condition"); } else { E!(i.cond, "condition"); } S!(i.then, "then_branch"); S!(i.els, "else_branch"); }
            StmtKind::SwitchStmt => { let i = *st.switch_data(s); S!(i.init, "init"); if i.cond_var.is_some() { D!(i.cond_var, "condition"); } else { E!(Some(i.cond), "condition"); } S!(Some(i.body), "body"); }
            StmtKind::CaseStmt => { let c = *st.case_data(s); E!(Some(c.lhs), "left"); E!(c.rhs, "right"); S!(Some(c.sub), "body"); }
            StmtKind::DefaultStmt => S!(Some(st.default_sub(s)), "body"),
            StmtKind::LabelStmt => S!(Some(st.sub_stmt(s)), "body"),
            StmtKind::AttributedStmt => S!(Some(st.sub_stmt(s)), "inner"),
            StmtKind::WhileStmt | StmtKind::ForStmt | StmtKind::DoStmt => { let l = *st.loop_data(s); S!(l.init, "init"); if l.cond_var.is_some() { D!(l.cond_var, "condition"); } else { E!(l.cond, "condition"); } E!(l.inc, "increment"); S!(l.body, "body"); }
            StmtKind::CXXForRangeStmt => { let r = *st.range_for_data(s); S!(r.init, "init"); self.stack.push((N::D(r.loop_var), me, "variable", true)); E!(ast.decls.var(r.range).and_then(|v| v.init), "operand"); S!(Some(r.body), "body"); }
            StmtKind::CXXExpansionStmt => { let x = *st.expansion_data(s); S!(x.init, "init"); self.stack.push((N::D(x.decl), me, "variable", true)); for e in ast.lists.iter::<ExprId>(x.exprs) { E!(Some(e), "arguments"); } E!(x.range_init, "operand"); S!(Some(x.body), "body"); }
            StmtKind::ReturnStmt => E!(st.return_value(s), "operand"),
            StmtKind::IndirectGotoStmt => E!(Some(st.indirect_goto_target(s)), "operand"),
            StmtKind::ContractAssertStmt => E!(Some(st.contract_cond(s)), "condition"),
            StmtKind::CoreturnStmt => E!(st.coreturn_operand(s), "operand"),
            StmtKind::CXXTryStmt => { S!(Some(st.try_block(s)), "body"); for h in ast.lists.iter::<StmtId>(st.try_handlers(s)) { S!(Some(h), "handlers"); } }
            StmtKind::CXXCatchStmt => { D!(st.catch_var(s), "variable"); S!(Some(st.catch_block(s)), "body"); }
            StmtKind::GCCAsmStmt => for o in st.asm_operands(s) { E!(Some(o.expr), "arguments"); },
            _ => {}
        }
        let _ = &mut es;
    }
    fn expr(&mut self, e: ExprId, p: u32, part: &'static str) {
        let ast = self.ast;
        let x = &ast.exprs;
        let Some(e) = self.written(e) else { *self.memo_dropped.entry("unwritten").or_default() += 1; return };
        let n = x.get(e);
        let k = n.kind();
        if k == ExprKind::InitListExpr {
            let bare = n.has(ExprFlags::DESIGNATED) || !n.loc().is_valid() || x.end_loc(e).is_none_or(|r| !r.is_valid() || r == n.loc());
            if bare {
                let l = x.syntactic_list(e).unwrap_or(e);
                for c in ast.lists.iter::<ExprId>(x.init_list_inits(l)) { self.push(N::E(c), p, part); }
                return;
            }
        }
        if part != "attr" && self.ex.exprs().get(e).is_none() { *self.memo_dropped.entry("expr with no extent (kept as node)").or_default() += 1; }
        let Some(me) = self.add(N::E(e), p, part) else { return };
        let has_targs = matches!(k, ExprKind::DeclRefExpr | ExprKind::MemberExpr | ExprKind::UnresolvedLookupExpr | ExprKind::CXXDependentScopeMemberExpr | ExprKind::DependentScopeDeclRefExpr | ExprKind::ConceptSpecializationExpr | ExprKind::UnresolvedMemberExpr);
        if has_targs { self.targs(ast.clause_extents.template_args_of_expr(ast, e), None, me); }
        match k {
            ExprKind::LambdaExpr => {
                let id = x.lambda_id(e);
                let l = x.lambda(e);
                if let Some(c) = ast.clause_extents.lambda_captures(id) { for i in 0..c.items.len() as u32 { self.push(N::Cap(id, i), me, "captures"); } }
                if let Some(op) = l.call_op {
                    let op = ast.template_info(op).and_then(|t| t.pattern).unwrap_or(op);
                    if let Some(t) = ast.described_template(op).and_then(|t| ast.template_info(t)) {
                        for d in ast.lists.iter::<DeclId>(ast.templates.param_list(t.params).params) { self.push(N::D(d), me, "template_parameters"); }
                    }
                    if l.explicit_params && let Some(f) = ast.decls.function(op) { for d in ast.lists.iter::<DeclId>(f.params) { self.push(N::D(d), me, "parameters"); } }
                }
                if let Some(b) = l.body { self.push(N::S(b), me, "body"); }
            }
            ExprKind::StmtExpr => self.push(N::S(x.stmt_expr_body(e)), me, "body"),
            ExprKind::RequiresExpr => if let Some(r) = ast.requires_of(e) {
                for d in ast.lists.iter::<DeclId>(r.params) { self.push(N::D(d), me, "parameters"); }
                for q in ast.templates.requirements(r) { match *q { Requirement::Simple(c) | Requirement::Nested(c) | Requirement::Compound { expr: c, .. } => self.push(N::E(c), me, "arguments"), Requirement::Type(..) => {} } }
            },
            ExprKind::CoawaitExpr | ExprKind::CoyieldExpr => self.push(N::E(x.coawait_operand(e, &ast.lists)), me, "operand"),
            ExprKind::CXXRewrittenBinaryOperator => { let (_, l) = x.rewritten_written(e); for c in ast.lists.iter::<ExprId>(l) { self.push(N::E(c), me, "left/right"); } }
            ExprKind::InitListExpr => { let l = x.syntactic_list(e).unwrap_or(e); for c in ast.lists.iter::<ExprId>(x.init_list_inits(l)) { self.push(N::E(c), me, "arguments"); } }
            ExprKind::CallExpr | ExprKind::CXXMemberCallExpr => { self.push(N::E(x.callee(e)), me, "callee"); for c in ast.lists.iter::<ExprId>(x.call_args(e)) { self.push(N::E(c), me, "arguments"); } }
            ExprKind::CXXOperatorCallExpr => { for c in ast.lists.iter::<ExprId>(x.call_args(e)) { self.push(N::E(c), me, "operands"); } }
            ExprKind::CXXConstructExpr | ExprKind::CXXTemporaryObjectExpr => { for c in ast.lists.iter::<ExprId>(x.construct_args(e)) { self.push(N::E(c), me, "arguments"); } }
            _ => { for c in x.children(e, &ast.lists) { self.push(N::E(c), me, "operand"); } }
        }
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut quiet = false; let mut raw = false; let mut cwd = None; let mut clause = true; let mut heads = false;
    while let Some(a) = args.first().cloned() {
        match a.as_str() { "-q" => quiet = true, "-r" => raw = true, "-C" => { args.remove(0); cwd = Some(args[0].clone()); } "-n" => clause = false, "-t" => heads = true, _ => break }
        args.remove(0);
    }
    let mut o = FrontEndOptions::default();
    o.pp_record = true; o.pp_record_scope = kiln_pp::PpRecordScope::Full; o.written_refs = true; o.written_ref_keys = true; o.decl_extents = true; o.clause_extents = clause; o.own_thread = true;
    if let Some(c) = cwd { o.working_directory = Some(c.into()); }
    let t0 = Instant::now();
    let r = run_front_end("clang++", &args, o, |fe| { let parse = t0.elapsed(); if heads { heads_of(fe) } else { report(fe, quiet, raw, parse) } });
    match r { Ok(r) => { if r.value.is_none() { println!("no value; errors {}", r.errors); std::process::exit(1) } if r.errors > 0 { println!("ERRORS {}", r.errors) } } Err(e) => { println!("front end: {e}"); std::process::exit(1) } }
}
// `-t`: every declaration row whose first token is `template`: what lies between it and the entity's own part.
fn heads_of(fe: &FrontEnd<'_, '_>) {
    let ast = fe.ast; let sm = fe.sm; let rec = fe.pp.record().expect("record");
    let ex = StmtExtents::from_exprs(ast, WrittenExtents::new(ast));
    let mut w = Walk::new(ast, &ex); w.run();
    let mut seen = HashSet::new();
    for n in &w.nodes {
        let (d, pat) = match n.n { N::P(d) => (d, true), N::D(d) => (d, false), _ => continue };
        if !seen.insert(d) { continue; }
        let k = ast.decls.get(d).kind();
        if !pat && ast.template_info(d).is_some_and(|t| t.decl == d) { continue; }
        let Some(x) = ast.decl_extent(d) else { println!("{k:?}\tpat={pat}\tNOROW\t\t\t"); continue };
        let full = match rec.written_range(sm, x.full) { Ok(f) => f, Err(e) => { if pat { println!("{k:?}\tpat={pat}\tFULL {e:?}\t\t\t"); } continue } };
        let t = sm.text(full.file);
        if !t[full.lo as usize..].starts_with("template") { if pat { println!("{k:?}\tpat={pat}\tFULL not at template\t\t\t{:?}", &t[full.lo as usize..(full.hi as usize).min(full.lo as usize + 60)]); } continue; }
        let own = match rec.written_range(sm, x.own) { Ok(o) if o.file == full.file => o, Ok(_) => { println!("{k:?}\tpat={pat}\tOWN other file\t\t\t"); continue } Err(e) => { println!("{k:?}\tpat={pat}\tOWN {e:?}\t\t\t"); continue } };
        let cut = |s: &str| s.chars().take(90).collect::<String>();
        println!("{k:?}\tpat={pat}\tok\t{:?}\t{:?}\t{:?}", &t[full.lo as usize..own.lo as usize], &t[own.hi as usize..full.hi as usize], cut(&t[own.lo as usize..own.hi as usize]));
    }
}
fn rss() -> u64 {
    std::fs::read_to_string("/proc/self/status").unwrap().lines().find(|l| l.starts_with("VmRSS")).unwrap().split_whitespace().nth(1).unwrap().parse().unwrap()
}
fn report(fe: &FrontEnd<'_, '_>, quiet: bool, raw: bool, parse: std::time::Duration) {
    let ast = fe.ast; let sm = fe.sm; let lex = *fe.pp.lex_options(); let rec = fe.pp.record().expect("record");
    let r0 = rss();
    let t = Instant::now();
    let ex = StmtExtents::from_exprs(ast, WrittenExtents::new(ast));
    let t_views = t.elapsed();
    let t = Instant::now();
    let mut w = Walk::new(ast, &ex);
    w.run();
    let t_walk = t.elapsed();
    let r1 = rss();
    let end_of = |n: &Node| match n.last { Some(l) if l.is_valid() => kiln_lex::token_end_split(sm, fe.interner, l, lex, &ast.split_greaters), Some(_) => None, None => n.end.is_valid().then_some(n.end) };
    let t = Instant::now();
    let mut ok = 0u32; let mut why: HashMap<String, u32> = HashMap::new();
    let mut rng: Vec<Option<(kiln_source::FileId, u32, u32, String)>> = Vec::with_capacity(w.nodes.len());
    for n in &w.nodes {
        let r = if !n.first.is_valid() { Err("no record".to_string()) } else if let Some(e) = end_of(n) {
            rec.written_range(sm, Span::new(n.first, e)).map_err(|e| format!("{e:?}")).map(|x| (x.file, x.lo, x.hi, match x.place { kiln_pp::Place::File => "File".into(), kiln_pp::Place::Arg { .. } => "Arg".into(), kiln_pp::Place::Body { .. } => "Body".to_string() }))
        } else { Err("no end".into()) };
        match r { Ok(x) => { ok += 1; if x.3 != "File" { *why.entry(format!("place {}", x.3)).or_default() += 1; } rng.push(Some(x)); } Err(e) => { *why.entry(e).or_default() += 1; rng.push(None); } }
    }
    let t_ranges = t.elapsed();
    // validation
    let mut viol: HashMap<String, (u32, String)> = HashMap::new();
    let kind = |n: N| match n { N::D(d) => format!("{:?}", ast.decls.get(d).kind()), N::P(d) => format!("pattern {:?}", ast.decls.get(d).kind()), N::S(s) => format!("{:?}", ast.stmts.get(s).kind()), N::E(e) => { let k = ast.exprs.get(e).kind(); if k == ExprKind::BinaryOperator { format!("{k:?}{}", if ast.exprs.binary_op(e) == BinaryOp::Assign { "=" } else { "" }) } else { format!("{k:?}") } } N::MemInit(..) => "MEM-INIT".into(), N::Base(..) => "BASE".into(), N::Cap(..) => "CAPTURE".into(), N::Targ(..) => "TARG".into(), N::Attr(..) => "ATTR".into() };
    let text = |r: &Option<(kiln_source::FileId, u32, u32, String)>| r.as_ref().map(|x| { let f = x.0; let s = sm.text(f).get(x.1 as usize..x.2 as usize).unwrap_or("?").replace('\n', "\\n"); let s: String = if s.chars().count() > 70 { s.chars().take(45).collect::<String>() + " ... " + &s.chars().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<String>() } else { s }; s });
    let mut lastchild: HashMap<u32, (kiln_source::FileId, u32, u32)> = HashMap::new();
    for (i, n) in w.nodes.iter().enumerate() {
        if n.parent == NONE { continue; }
        let (Some(c), Some(p)) = (&rng[i], &rng[n.parent as usize]) else { continue };
        let mut v = |what: &str| { let e = viol.entry(format!("{what}: {} under {} as {}", kind(n.n), kind(w.nodes[n.parent as usize].n), n.part)).or_insert_with(|| (0, format!("`{}` / `{}`", text(&rng[i]).unwrap(), text(&rng[n.parent as usize]).unwrap()))); e.0 += 1; };
        if c.0 != p.0 { v("other file"); continue; }
        if c.1 < p.1 || c.2 > p.2 { v("OUTSIDE"); }
        if let Some(&(f, _lo, hi)) = lastchild.get(&n.parent) && f == c.0 && c.1 < hi { v("overlaps/before previous sibling"); }
        lastchild.insert(n.parent, (c.0, c.1, c.2));
    }
    // census against the front end's own list of written nodes
    let have: HashSet<N> = w.nodes.iter().map(|n| n.n).collect();
    let mut miss: HashMap<String, (u32, String)> = HashMap::new();
    let mut n_e = 0; let mut n_s = 0;
    for e in kiln_ast::dump::written_exprs(ast) {
        if ex.exprs().get(e).is_none() { continue }
        n_e += 1;
        let c = w.written(e);
        if c.is_some_and(|c| have.contains(&N::E(c))) { continue }
        let (a, b) = ex.exprs().get(e).unwrap();
        let tx = kiln_lex::token_range_split(sm, fe.interner, a, b, lex, &ast.split_greaters).map(|r| sm.text(r.0)[r.1 as usize..r.2 as usize].chars().take(60).collect::<String>()).unwrap_or_default();
        miss.entry(format!("expr {:?}", ast.exprs.get(e).kind())).or_insert((0, tx)).0 += 1;
    }
    for s in kiln_ast::dump::written_stmts(ast) { if ex.get(s).is_none() { continue } n_s += 1; if !have.contains(&N::S(s)) { miss.entry(format!("stmt {:?}", ast.stmts.get(s).kind())).or_insert((0, String::new())).0 += 1; } }
    let mut n_d = 0;
    for (d, x) in ast.decl_extents.iter() { n_d += 1; if have.contains(&N::D(d)) || have.contains(&N::P(d)) { continue } let tx = rec.written_range(sm, x.full).map(|r| sm.text(r.file)[r.lo as usize..r.hi as usize].chars().take(60).collect::<String>()).unwrap_or_default(); miss.entry(format!("decl {:?}", ast.decls.get(d).kind())).or_insert((0, tx)).0 += 1; }
    let targ_un: Vec<_> = (0..ast.clause_extents.template_arg_lists().len() as u32).filter(|i| !w.targ_used.contains(i)).collect();
    let attr_un = ast.clause_extents.attr_specifiers().iter().filter(|s| !matches!(s.target, AttrTarget::Decl(_) | AttrTarget::Stmt(_) | AttrTarget::Base(..) | AttrTarget::DeclaratorPart { decl: Some(_), .. })).count();
    if !quiet {
        let mut depth = vec![0usize; w.nodes.len()];
        for (i, n) in w.nodes.iter().enumerate() {
            depth[i] = if n.parent == NONE { 0 } else { depth[n.parent as usize] + 1 };
            println!("{}{} [{}] {}", "  ".repeat(depth[i]), kind(n.n), n.part, match (&rng[i], text(&rng[i])) { (Some(r), Some(t)) => format!("{}`{t}`", if r.3 == "File" { "" } else { &r.3 }), _ => format!("<< {} >>", if n.first.is_valid() { "no one range" } else { "NO RECORD" }) });
            if raw && let N::D(d) = n.n && let Some(x) = ast.decl_extent(d) { let sp = |s: Span| rec.written_range(sm, s).map(|r| sm.text(r.file)[r.lo as usize..r.hi as usize].replace('\n', "\\n")).unwrap_or("-".into()); println!("{}    own=`{}` name=`{}` body=`{}` prefix=`{}`", "  ".repeat(depth[i]), sp(x.own), sp(x.name), sp(x.body), x.prefix().map(sp).unwrap_or("-".into())); }
        }
        for n in &w.nodes { if let N::P(d) = n.n { let b = ast.decls.cold.begin_loc.get(d).copied().unwrap_or(ast.decls.get(d).loc()); let e = ast.decl_extent(d).map_or(Loc::INVALID, |x| x.full.hi); println!("   pattern {} from begin_loc: {:?}", kind(n.n), rec.written_range(sm, Span::new(b, e)).map(|r| sm.text(r.file)[r.lo as usize..r.hi as usize].to_string())); } }
        println!("-- references:");
        for (_, r) in ast.written_refs.iter() { println!("   {:?} {:?} in {:?}", rec.written_range(sm, r.range).map(|r| sm.text(r.file)[r.lo as usize..r.hi as usize].to_string()).unwrap_or_default(), r.role, r.enclosing.map(|d| kind(N::D(d)))); }
        println!("-- template argument lists no expression or declaration owns:");
        for &i in &targ_un { let l = &ast.clause_extents.template_arg_lists()[i as usize]; let tx = l.items.iter().map(|x| kiln_lex::token_range_split(sm, fe.interner, x.first, x.last, lex, &ast.split_greaters).map(|r| sm.text(r.0)[r.1 as usize..r.2 as usize].to_string()).unwrap_or("?".into())).collect::<Vec<_>>().join(" | "); println!("   <{tx}> name {:?}", kiln_lex::token_range_split(sm, fe.interner, l.name_loc, l.name_loc, lex, &ast.split_greaters).map(|r| sm.text(r.0)[r.1 as usize..r.2 as usize].to_string())); }
        println!("-- attribute specifiers:");
        for s in ast.clause_extents.attr_specifiers() { println!("   {:?} -> {:?} items {}", s.syntax, s.target, s.items.len()); }
    }
    let mut sorted: Vec<_> = viol.into_iter().collect(); sorted.sort_by_key(|x| std::cmp::Reverse(x.1.0));
    println!("-- violations:"); for (k, (c, t)) in sorted.iter().take(60) { println!("   {c:6} {k}   {t}"); }
    let mut d: HashMap<String, (u32, String)> = HashMap::new(); for (n, p) in &w.dup { d.entry(format!("{} under {}", kind(*n), if *p == NONE { "-".into() } else { kind(w.nodes[*p as usize].n) })).or_insert((0, format!("{:?}", rng.first().map(|_| ())))).0 += 1; }
    let mut d: Vec<_> = d.into_iter().collect(); d.sort_by_key(|x| std::cmp::Reverse(x.1.0));
    println!("-- reached twice:"); for (k, (c, _)) in d.iter().take(20) { println!("   {c:6} {k}"); }
    let mut m: Vec<_> = miss.into_iter().collect(); m.sort_by_key(|x| std::cmp::Reverse(x.1.0));
    println!("-- written by the front end's list, not reached:"); for (k, (c, t)) in m.iter().take(40) { println!("   {c:6} {k}   `{t}`"); }
    let mut cnt: HashMap<&str, u32> = HashMap::new(); for n in &w.nodes { *cnt.entry(match n.n { N::D(_) | N::P(_) => "decl", N::S(_) => "stmt", N::E(_) => "expr", _ => "clause" }).or_default() += 1; }
    let mut main_file = 0; for (r, _) in rng.iter().zip(&w.nodes) { if let Some(r) = r && Some(r.0) == fe.main_file { main_file += 1; } }
    println!("nodes {} {cnt:?} (in main file {main_file}); front end lists {n_e} exprs, {n_s} stmts, {n_d} decl rows; targ lists {} unowned {}; attr specs {} unbound {attr_un}; refs {}", w.nodes.len(), ast.clause_extents.template_arg_lists().len(), targ_un.len(), ast.clause_extents.attr_specifiers().len(), ast.written_refs.len());
    println!("ranges ok {ok}; other {why:?}; dropped {:?}", w.memo_dropped);
    println!("times: parse {parse:?} views {t_views:?} walk {t_walk:?} all ranges {t_ranges:?}; rss before {r0} kB after walk {r1} kB; arenas decls {} stmts {} exprs {}", ast.decls.len(), ast.stmts.len(), ast.exprs.len());
}
