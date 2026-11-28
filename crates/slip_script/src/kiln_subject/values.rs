//! Host-side constant evaluation, memoisation, snapshot isolation, and the
//! WP-184 interim mode guard (`spec/api.md` §5.6, §6.9; `docs/wp/WP-184.md`).
//!
//! # Snapshot (`08` §7.2 rule 7)
//!
//! Before the first call to Kiln's evaluator (`Sema::try_fold`),
//! [`KilnSubject::ensure_snapshot`] materialises every lazy query index
//! (`calls`, `call_tiers`, `parm_owner`, `key_tables`) and snapshots the
//! mutable per-declaration facts (`is_definition`, `written_scope`,
//! `class_definition`) over `1..=decl_limit`. Together with `Names` and
//! `refs` (read when the subject was built) and the `decl_limit`/`expr_limit`
//! arena caps, any template instantiation or implicit-member definition
//! triggered by evaluation is invisible to every listing query.
//!
//! # Interim mode guard (`08` §7.5, WP-184 Deliverable 4)
//!
//! Until KS5 lands, [`mode_independent`] proves that evaluating an
//! expression cannot depend on whether the context is manifestly
//! constant-evaluated: the expression must be non-dependent and either
//! contain no calls, or only calls whose bodies are visible in the unit and
//! transitively (cycle-safe) contain no `std::is_constant_evaluated`, no
//! `__builtin_is_constant_evaluated`, and no `if consteval` / `if !consteval`.
//! Everywhere else — including direct calls to `is_constant_evaluated`,
//! calls with non-visible bodies, virtual calls, and indirect calls —
//! `constant_value_of` returns `None` (`null`), never guessing and never
//! returning a value computed in the wrong mode. Reading a `constexpr`
//! variable is not a call for this rule: its initialiser keeps its own
//! manifest mode (`08` §7.2 rule 1).

use std::collections::{HashMap, HashSet};
use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use slip_kiln::kiln::ast::consts::{ConstValue, PtrBase, Scalar};
use slip_kiln::kiln::ast::decl::{ConstexprKind, DeclKind, Defaulted, VarEvalState, builtin};
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::stmt::{IfKind, StmtKind};
use slip_kiln::kiln::ast::strings::StringEncoding;
use slip_kiln::kiln::ast::types::{BuiltinType, TypeView};
use slip_kiln::kiln::ast::{Ast, ConstValueId, DeclId, ExprId, QualType, StmtId};

use super::entities::function_kind;
use super::{AstSource, KilnSubject, View};
use crate::subject::{ConstVal, Expression, IntVal, OpaqueConst};

/// Pre-evaluation snapshot of the AST facts that `Sema::try_fold` can
/// mutate on existing declarations (`08` §7.2 rule 7).
pub(super) struct Snapshot {
    /// One bit per declaration `1..=decl_limit`: `is_definition(d)` as it
    /// was when the unit finished.
    definitions: Vec<u64>,
    /// Pre-evaluation `written_scope(d)` for every declaration `1..=decl_limit`
    /// with a `SpecInfo` or `MemberSpecInfo`.
    written_scopes: HashMap<u32, Option<DeclId>>,
    /// Pre-evaluation `class_definition(d)` for every record / enum / class
    /// template declaration `1..=decl_limit`.
    class_defs: HashMap<u32, Option<DeclId>>,
}

/// Result of looking up a snapshotted `written_scope` entry.
#[derive(Clone, Copy)]
pub(super) enum SnapScope {
    /// Declaration was snapshotted with this `written_scope` answer.
    Cached(Option<DeclId>),
    /// Not a specialization; compute directly.
    NotSpec,
}

impl Snapshot {
    pub(super) fn is_definition(&self, d: DeclId) -> bool {
        let i = d.index() as usize;
        self.definitions.get(i / 64).is_some_and(|w| (w >> (i % 64)) & 1 == 1)
    }

    pub(super) fn written_scope(&self, d: DeclId) -> SnapScope {
        self.written_scopes.get(&d.index()).copied().map_or(SnapScope::NotSpec, SnapScope::Cached)
    }

    pub(super) fn class_definition(&self, d: DeclId) -> Option<DeclId> {
        self.class_defs.get(&d.index()).copied().flatten()
    }
}

impl KilnSubject<'_> {
    /// Captures the pre-evaluation snapshot once, before the first call to
    /// `Sema::try_fold`. No-op if the subject has no retained evaluator or
    /// the snapshot was already taken.
    pub(super) fn ensure_snapshot(&self) {
        if !matches!(self.source, AstSource::Retained(_)) || self.snapshot.get().is_some() {
            return;
        }
        // Eagerly build every lazy table that walks the AST before evaluation
        // can add declarations or mutate definitions.
        let _ = self.call_index();
        let _ = self.init_call_tiers();
        let _ = self.tables();
        self.view(|v| {
            let _ = v.init_parm_owner();
            let _ = self.snapshot.get_or_init(|| v.build_snapshot());
        });
    }

    /// Number of uncached `constant_value_of` evaluations performed on this
    /// subject (`api.const_evals`).
    pub(super) fn const_evals_count(&self) -> u64 {
        self.const_evals.load(Ordering::Relaxed)
    }

    /// `constant_value_of(x)` (`spec/api.md` §6.9): memoised per expression
    /// node.
    pub(super) fn eval_constant_value(&self, x: Expression) -> Option<ConstVal> {
        if !self.expression_live(x.0) {
            return None;
        }
        {
            let memo = self.const_memo.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(cached) = memo.get(&x.0) {
                return cached.clone();
            }
        }
        // Snapshot before the first evaluation so no listing query ever sees
        // instantiations or implicit definitions triggered below.
        self.ensure_snapshot();

        let e = self.expr(x.0)?;
        let ce = self.call_index().constant_exprs.get(&x.0).copied();
        let value = self.eval_uncached(e, ce);
        self.const_evals.fetch_add(1, Ordering::Relaxed);

        let mut memo = self.const_memo.lock().unwrap_or_else(PoisonError::into_inner);
        memo.entry(x.0).or_insert_with(|| value.clone());
        value
    }

    fn eval_uncached(&self, e: ExprId, ce: Option<ExprId>) -> Option<ConstVal> {
        // 1. Check for a pre-evaluated `ConstantExpr` (e.g. an immediate
        // `consteval` invocation whose wrapper `as_written_expr` stripped).
        if let Some(val) = self.view(|v| {
            let exprs = &v.ast.exprs;
            if !exprs.get(e).deps().is_none() {
                return Some(None);
            }
            if let Some(ce_id) = ce
                && let Some(cid) = exprs.constant_value(ce_id)
            {
                return Some(Some(convert_const_val(v.ast, ce_id, cid)));
            }
            if exprs.get(e).kind() == ExprKind::ConstantExpr
                && let Some(cid) = exprs.constant_value(e)
            {
                return Some(Some(convert_const_val(v.ast, e, cid)));
            }
            // Fast path for a bare string literal (an lvalue array of char /
            // char8_t; `try_fold` on an lvalue array yields either its
            // aggregate or fails if it expects an rvalue, so reading the
            // literal directly is exact and preserves embedded NULs).
            if let Some(bytes) = direct_string_literal(v.ast, e) {
                return Some(Some(ConstVal::String(bytes)));
            }
            None
        }) {
            return val;
        }

        // 2. Interim mode guard (`08` §7.5, WP-184 Deliverable 4): only fold
        // when the expression is non-dependent and provably mode-independent.
        let safe = self.view(|v| mode_independent(v.ast, e));
        if !safe {
            return None;
        }

        // 3. Evaluate through Kiln's retained `Sema::try_fold`.
        let AstSource::Retained(eval) = self.source else {
            return None;
        };
        let mut out: Option<ConstVal> = None;
        eval.try_fold_with_dyn(e, &mut |ast, cid| {
            out = cid.map(|cid| convert_const_val(ast, e, cid));
        });
        out
    }
}

impl View<'_, '_> {
    fn build_snapshot(&self) -> Snapshot {
        let ast = self.ast;
        let limit = self.s.decl_limit;
        let mut definitions = vec![0u64; (limit as usize) / 64 + 2];
        let mut written_scopes = HashMap::new();
        let mut class_defs = HashMap::new();
        for n in 1..=limit {
            let d = DeclId::new(n);
            if self.is_definition_raw(d) {
                let i = n as usize;
                definitions[i / 64] |= 1u64 << (i % 64);
            }
            if ast.spec_info(d).is_some() || ast.member_spec_info(d).is_some() {
                written_scopes.insert(n, self.written_scope_raw(d));
            }
            if matches!(
                self.kind(d),
                DeclKind::CXXRecord
                    | DeclKind::ClassTemplateSpecialization
                    | DeclKind::Enum
                    | DeclKind::ClassTemplate
            ) {
                class_defs.insert(n, self.class_definition_raw(d));
            }
        }
        Snapshot { definitions, written_scopes, class_defs }
    }
}

// ---------------------------------------------------------------------------
// Converting Kiln's `ConstValue` to `ConstVal`

/// Direct string literal extraction for a bare (or parenthesised / array-decay
/// cast) `StringLiteral` of narrow `char` or `char8_t` code units.
fn direct_string_literal(ast: &Ast, mut e: ExprId) -> Option<Vec<u8>> {
    loop {
        let n = ast.exprs.get(e);
        match n.kind() {
            ExprKind::ParenExpr | ExprKind::ImplicitCastExpr => {
                e = ast.exprs.operand(e);
            }
            ExprKind::StringLiteral => {
                let sid = ast.exprs.string_lit(e);
                let enc = ast.strings.encoding(sid);
                if matches!(enc, StringEncoding::Ordinary | StringEncoding::Utf8) {
                    return Some(ast.strings.bytes(sid).to_vec());
                }
                return None;
            }
            _ => return None,
        }
    }
}

/// Converts a Kiln [`ConstValueId`] to the API's [`ConstVal`].
fn convert_const_val(ast: &Ast, e: ExprId, cid: ConstValueId) -> ConstVal {
    match ast.consts.get(cid) {
        ConstValue::Scalar(Scalar::Bool { value, .. }) => ConstVal::Bool(value),
        ConstValue::Scalar(Scalar::Int { ty, signed, bits }) => {
            let canon = ast.types.canonical(ty);
            if matches!(ast.types.view(canon.ty()), TypeView::Builtin(BuiltinType::Bool)) {
                return ConstVal::Bool(!bits.is_zero());
            }
            ConstVal::Int(IntVal::from_twos_complement(
                bits.width(),
                signed,
                bits.words(),
                Some(canon.to_raw()),
            ))
        }
        ConstValue::Scalar(Scalar::Pointer { base, offset, .. }) => {
            if let Some(bytes) = pointer_to_string(ast, base, offset) {
                return ConstVal::String(bytes);
            }
            ConstVal::Other(OpaqueConst(cid.index()))
        }
        ConstValue::Aggregate(img) => {
            if let Some(bytes) = char_array_bytes(ast, img.ty, img.bytes) {
                return ConstVal::String(bytes);
            }
            ConstVal::Other(OpaqueConst(cid.index()))
        }
        ConstValue::Scalar(_) => {
            // If the expression itself was a string literal that folded to
            // something else, fall back to direct extraction.
            if let Some(bytes) = direct_string_literal(ast, e) {
                return ConstVal::String(bytes);
            }
            ConstVal::Other(OpaqueConst(cid.index()))
        }
    }
}

/// Extracts string bytes when a constant pointer points at byte `offset` of a
/// narrow string literal or a `constexpr` narrow character array.
/// Preserves embedded NUL bytes; strips at most one trailing NUL terminator.
fn pointer_to_string(ast: &Ast, base: PtrBase, offset: u64) -> Option<Vec<u8>> {
    let off = usize::try_from(offset).ok()?;
    match base {
        PtrBase::StringLit { lit, .. } => {
            let enc = ast.strings.encoding(lit);
            if !matches!(enc, StringEncoding::Ordinary | StringEncoding::Utf8) {
                return None;
            }
            let raw = ast.strings.bytes(lit);
            if off <= raw.len() { Some(raw[off..].to_vec()) } else { None }
        }
        PtrBase::Decl(d) => {
            let init_val = ast.decls.var(d).and_then(|v| match v.eval.state() {
                VarEvalState::Value(cid) => Some(cid),
                _ => None,
            })?;
            let ConstValue::Aggregate(img) = ast.consts.get(init_val) else { return None };
            let full = char_array_bytes(ast, img.ty, img.bytes)?;
            if off <= full.len() { Some(full[off..].to_vec()) } else { None }
        }
        PtrBase::Const(sub_cid) => {
            let ConstValue::Aggregate(img) = ast.consts.get(sub_cid) else { return None };
            let full = char_array_bytes(ast, img.ty, img.bytes)?;
            if off <= full.len() { Some(full[off..].to_vec()) } else { None }
        }
        _ => None,
    }
}

/// Extracts string bytes from a constant array of narrow character type
/// (`char` or `char8_t`), stripping at most one trailing NUL terminator while
/// preserving every embedded NUL byte.
fn char_array_bytes(ast: &Ast, ty: QualType, bytes: &[u8]) -> Option<Vec<u8>> {
    let canon = ast.types.canonical(ty);
    let TypeView::ConstantArray(arr) = ast.types.view(canon.ty()) else { return None };
    let elem = ast.types.canonical(arr.elem);
    if !matches!(
        ast.types.view(elem.ty()),
        TypeView::Builtin(BuiltinType::Char | BuiltinType::Char8)
    ) {
        return None;
    }
    // Strip at most ONE trailing NUL terminator; never truncate at an embedded NUL.
    let trimmed = bytes.strip_suffix(&[0]).unwrap_or(bytes);
    Some(trimmed.to_vec())
}

// ---------------------------------------------------------------------------
// Interim mode-independence scanner (`08` §7.5, WP-184 Deliverable 4)

/// Returns `true` only when `root` is non-dependent and provably evaluates
/// to the same value whether or not the context is manifestly
/// constant-evaluated.
///
/// Explicitly iterative (no recursion on AST or call depth) and cycle-safe.
fn mode_independent(ast: &Ast, root: ExprId) -> bool {
    if !ast.exprs.get(root).deps().is_none() {
        return false;
    }
    let mut checker = ModeChecker::new(ast);
    checker.exprs.push(root);
    checker.run()
}

struct ModeChecker<'a> {
    ast: &'a Ast,
    exprs: Vec<ExprId>,
    stmts: Vec<StmtId>,
    fns: Vec<DeclId>,
    seen_exprs: HashSet<u32>,
    seen_stmts: HashSet<u32>,
    seen_fns: HashSet<u32>,
    seen_records: HashSet<u32>,
}

impl<'a> ModeChecker<'a> {
    fn new(ast: &'a Ast) -> Self {
        Self {
            ast,
            exprs: Vec::new(),
            stmts: Vec::new(),
            fns: Vec::new(),
            seen_exprs: HashSet::new(),
            seen_stmts: HashSet::new(),
            seen_fns: HashSet::new(),
            seen_records: HashSet::new(),
        }
    }

    fn run(&mut self) -> bool {
        loop {
            if let Some(e) = self.exprs.pop() {
                if self.seen_exprs.insert(e.index()) && !self.check_expr(e) {
                    return false;
                }
            } else if let Some(s) = self.stmts.pop() {
                if self.seen_stmts.insert(s.index()) && !self.check_stmt(s) {
                    return false;
                }
            } else if let Some(f) = self.fns.pop() {
                if self.seen_fns.insert(f.index()) && !self.check_fn(f) {
                    return false;
                }
            } else {
                return true;
            }
        }
    }

    fn check_expr(&mut self, e: ExprId) -> bool {
        let ast = self.ast;
        let exprs = &ast.exprs;
        let n = exprs.get(e);
        match n.kind() {
            // Immediate / pre-evaluated constant expression: already has its
            // own manifest constant value (if cached).
            ExprKind::ConstantExpr => {
                if exprs.constant_value(e).is_some() {
                    return true;
                }
            }
            // Calls: must resolve statically to a known function whose body
            // is visible and mode-independent.
            ExprKind::CallExpr | ExprKind::CXXOperatorCallExpr | ExprKind::UserDefinedLiteral => {
                let callee = strip_parens_and_casts(ast, exprs.callee(e));
                if !self.check_direct_callee(callee, false) {
                    return false;
                }
            }
            ExprKind::CXXMemberCallExpr => {
                let callee = strip_parens_and_casts(ast, exprs.member_call_callee(e));
                if !self.check_direct_callee(callee, true) {
                    return false;
                }
            }
            ExprKind::CXXRewrittenBinaryOperator => {
                self.exprs.push(exprs.rewritten_semantic(e));
                return true;
            }
            ExprKind::CXXConstructExpr
            | ExprKind::CXXTemporaryObjectExpr
            | ExprKind::CXXInheritedCtorInitExpr => {
                let ctor = exprs.constructor(e);
                self.fns.push(ctor);
            }
            ExprKind::CXXDefaultArgExpr => {
                let param = exprs.decl(e);
                if let Some(def) = ast.decls.param(param).and_then(|p| p.default_arg) {
                    self.exprs.push(def);
                }
            }
            ExprKind::CXXDefaultInitExpr => {
                let field = exprs.decl(e);
                if let Some(init) = ast.decls.field(field).and_then(|f| f.init) {
                    self.exprs.push(init);
                }
            }
            ExprKind::CXXBindTemporaryExpr => {
                if let Some(dtor) = self.record_destructor(n.ty()) {
                    self.fns.push(dtor);
                }
            }
            ExprKind::StmtExpr => {
                self.stmts.push(exprs.stmt_expr_body(e));
            }
            // Unresolved / dependent / unknown call shapes cannot be proved
            // mode-independent without instantiating.
            ExprKind::UnresolvedLookupExpr
            | ExprKind::UnresolvedMemberExpr
            | ExprKind::DependentScopeDeclRefExpr
            | ExprKind::CXXDependentScopeMemberExpr
            | ExprKind::CXXUnresolvedConstructExpr
            | ExprKind::CoawaitExpr
            | ExprKind::DependentCoawaitExpr
            | ExprKind::CoyieldExpr
            | ExprKind::RecoveryExpr => {
                return false;
            }
            // Reading a `constexpr` variable (`DeclRefExpr` / `MemberExpr`) is
            // NOT a call: its initialiser keeps its own manifest mode (`08` §7.2 rule 1).
            _ => {}
        }

        // Queue every child expression.
        for child in exprs.children(e, &ast.lists) {
            self.exprs.push(child);
        }
        true
    }

    fn check_direct_callee(&mut self, callee: ExprId, is_member_call: bool) -> bool {
        let ast = self.ast;
        let kind = ast.exprs.get(callee).kind();
        if !matches!(kind, ExprKind::DeclRefExpr | ExprKind::MemberExpr) {
            // Indirect call (function pointer, pointer to member, callable
            // expression, or dependent callee): cannot prove body is
            // mode-independent.
            return false;
        }
        let decl = ast.exprs.decl(callee);
        if !function_kind(ast.decls.get(decl).kind()) {
            // Function pointer variable or member holding a pointer.
            return false;
        }
        // Reject virtual dispatch unless statically qualified (`Base::f()`).
        if is_member_call
            && ast.decls.function(decl).is_some_and(|f| f.spec.is_virtual())
            && !is_qualified_member(ast, callee)
        {
            return false;
        }
        self.fns.push(decl);
        true
    }

    fn check_stmt(&mut self, s: StmtId) -> bool {
        let ast = self.ast;
        let stmts = &ast.stmts;
        let lists = &ast.lists;
        match stmts.get(s).kind() {
            StmtKind::IfStmt => {
                if matches!(stmts.if_kind(s), IfKind::Consteval | IfKind::NotConsteval) {
                    return false;
                }
                let i = *stmts.if_data(s);
                self.stmts.extend([i.init, i.then, i.els].into_iter().flatten());
                self.exprs.extend(i.cond);
                if let Some(v) = i.cond_var
                    && !self.check_local_decl(v)
                {
                    return false;
                }
            }
            StmtKind::CompoundStmt => {
                self.stmts.extend(lists.iter::<StmtId>(stmts.compound_body(s)));
            }
            StmtKind::DeclStmt => {
                for d in lists.iter::<DeclId>(stmts.decl_stmt_decls(s)) {
                    if !self.check_local_decl(d) {
                        return false;
                    }
                }
            }
            StmtKind::ExprStmt => self.exprs.push(stmts.expr_stmt_expr(s)),
            StmtKind::SwitchStmt => {
                let w = *stmts.switch_data(s);
                self.stmts.extend(w.init);
                if let Some(v) = w.cond_var
                    && !self.check_local_decl(v)
                {
                    return false;
                }
                self.exprs.push(w.cond);
                self.stmts.push(w.body);
            }
            StmtKind::CaseStmt => {
                let c = *stmts.case_data(s);
                self.exprs.push(c.lhs);
                self.exprs.extend(c.rhs);
                self.stmts.push(c.sub);
            }
            StmtKind::DefaultStmt => self.stmts.push(stmts.default_sub(s)),
            StmtKind::LabelStmt | StmtKind::AttributedStmt => self.stmts.push(stmts.sub_stmt(s)),
            StmtKind::WhileStmt | StmtKind::ForStmt | StmtKind::DoStmt => {
                let l = *stmts.loop_data(s);
                self.stmts.extend([l.init, l.body].into_iter().flatten());
                self.exprs.extend([l.cond, l.inc].into_iter().flatten());
                if let Some(v) = l.cond_var
                    && !self.check_local_decl(v)
                {
                    return false;
                }
            }
            StmtKind::CXXForRangeStmt => {
                let r = *stmts.range_for_data(s);
                self.stmts.extend([r.init, Some(r.body)].into_iter().flatten());
                self.exprs.extend([r.cond, r.inc].into_iter().flatten());
                for d in [Some(r.range), Some(r.loop_var), r.begin, r.end].into_iter().flatten() {
                    if !self.check_local_decl(d) {
                        return false;
                    }
                }
            }
            StmtKind::ReturnStmt => self.exprs.extend(stmts.return_value(s)),
            StmtKind::ContractAssertStmt => self.exprs.push(stmts.contract_cond(s)),
            StmtKind::CXXTryStmt => {
                self.stmts.push(stmts.try_block(s));
                self.stmts.extend(lists.iter::<StmtId>(stmts.try_handlers(s)));
            }
            StmtKind::CXXCatchStmt => self.stmts.push(stmts.catch_block(s)),
            StmtKind::NullStmt
            | StmtKind::BreakStmt
            | StmtKind::ContinueStmt
            | StmtKind::GotoStmt => {}
            StmtKind::CXXExpansionStmt
            | StmtKind::IndirectGotoStmt
            | StmtKind::CoroutineBodyStmt
            | StmtKind::CoreturnStmt
            | StmtKind::GCCAsmStmt => return false,
        }
        true
    }

    fn check_local_decl(&mut self, d: DeclId) -> bool {
        let ast = self.ast;
        if let Some(v) = ast.decls.var(d) {
            // A local `constexpr` variable's initialiser is manifestly
            // constant-evaluated in its own right (`08` §7.2 rule 1), so do
            // not treat it as mode-sensitive for the enclosing call; a
            // non-`constexpr` local variable's initialiser runs in the
            // enclosing call's mode.
            if !v.spec.is_constexpr()
                && let Some(init) = v.init
            {
                self.exprs.push(init);
            }
            if let Some(ty) = ast.decls.get(d).ty()
                && let Some(dtor) = self.record_destructor(ty)
            {
                self.fns.push(dtor);
            }
        }
        true
    }

    fn check_fn(&mut self, f: DeclId) -> bool {
        let ast = self.ast;
        // 1. Direct test for `__builtin_is_constant_evaluated` or
        // `std::is_constant_evaluated`.
        if is_is_constant_evaluated_fn(ast, f) {
            return false;
        }
        // 2. Other compiler builtins have no user-written body and do not
        // query `is_constant_evaluated`.
        if ast.decls.builtin_id(f).is_some() {
            return true;
        }
        // 3. Immediate (`consteval`) functions always execute in manifest
        // mode regardless of caller context (`08` §7.2 rule 1).
        if let Some(fd) = ast.decls.function(f)
            && (fd.spec.constexpr_kind() == ConstexprKind::Consteval || fd.spec.escalated())
        {
            return true;
        }
        // 4. Visible definition with a body.
        let target = ast.definition(f).unwrap_or(f);
        if let Some(fd) = ast.decls.function(target) {
            if let Some(body) = fd.body {
                for init in ast.ctor_inits(target) {
                    self.exprs.push(init.init);
                }
                self.stmts.push(body);
                return true;
            }
            // 5. Explicitly or implicitly defaulted member / comparison:
            // check the record's member initialisers and subobject operations.
            if fd.spec.defaulted() != Defaulted::No {
                return self.check_defaulted_fn(target);
            }
        }
        // 6. Uninstantiated function template specialization: inspect the
        // template pattern's visible body (without instantiating!).
        if let Some(pattern) = uninstantiated_pattern(ast, f) {
            let pat_def = ast.definition(pattern).unwrap_or(pattern);
            if let Some(fd) = ast.decls.function(pat_def) {
                if let Some(body) = fd.body {
                    for init in ast.ctor_inits(pat_def) {
                        self.exprs.push(init.init);
                    }
                    self.stmts.push(body);
                    return true;
                }
                if fd.spec.defaulted() != Defaulted::No {
                    return self.check_defaulted_fn(pat_def);
                }
            }
        }
        // 7. Non-visible body: cannot prove mode-independence → null.
        false
    }

    /// Checks a defaulted constructor, destructor, assignment, or comparison
    /// operator on its record: safe if all bases and fields are scalar/enum
    /// or recursively safe, and all default member initialisers are safe.
    fn check_defaulted_fn(&mut self, f: DeclId) -> bool {
        let ast = self.ast;
        let kind = ast.decls.get(f).kind();
        let Some(ctx) = ast.decls.get(f).ctx() else { return false };
        let record = if ast.decls.record(ctx).is_some() {
            ctx
        } else {
            // Friend or out-of-line defaulted comparison: check first parameter type.
            let Some(fd) = ast.decls.function(f) else { return false };
            let Some(p0) = ast.lists.iter::<DeclId>(fd.params).next() else { return false };
            let Some(pty) = ast.decls.get(p0).ty() else { return false };
            let Some(rec) = underlying_record(ast, pty) else { return false };
            rec
        };
        let Some(rec_def) = ast.definition(record) else { return false };
        if !self.seen_records.insert(rec_def.index()) {
            return true;
        }
        for base in ast.decls.bases(rec_def, &ast.lists) {
            if !self.check_defaulted_subobject(base.ty, kind) {
                return false;
            }
        }
        for m in ast.decls.members(rec_def) {
            if let Some(field) = ast.decls.field(m) {
                if kind == DeclKind::CXXConstructor
                    && let Some(init) = field.init
                {
                    self.exprs.push(init);
                }
                if let Some(fty) = ast.decls.get(m).ty()
                    && !self.check_defaulted_subobject(fty, kind)
                {
                    return false;
                }
            }
        }
        true
    }

    fn check_defaulted_subobject(&mut self, ty: QualType, fn_kind: DeclKind) -> bool {
        let ast = self.ast;
        let mut canon = ast.types.canonical(ty);
        while let TypeView::ConstantArray(arr) = ast.types.view(canon.ty()) {
            canon = ast.types.canonical(arr.elem);
        }
        match ast.types.view(canon.ty()) {
            TypeView::Builtin(_)
            | TypeView::Enum(_)
            | TypeView::Pointer(_)
            | TypeView::MemberPointer { .. }
            | TypeView::LValueRef(_)
            | TypeView::RValueRef(_) => true,
            TypeView::Record(rec) => {
                let Some(rec_def) = ast.definition(rec) else { return false };
                if fn_kind == DeclKind::CXXDestructor {
                    if let Some(dtor) = ast.destructor(rec_def) {
                        self.fns.push(dtor);
                    }
                    return true;
                }
                // For a nested record inside a defaulted member, require its
                // constructors / comparisons / members to be recursively safe.
                for m in ast.decls.members(rec_def) {
                    let mk = ast.decls.get(m).kind();
                    if mk == fn_kind
                        || (fn_kind == DeclKind::CXXConstructor && mk == DeclKind::CXXConstructor)
                        || (fn_kind == DeclKind::CXXMethod && mk == DeclKind::CXXMethod)
                    {
                        self.fns.push(m);
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn record_destructor(&self, ty: QualType) -> Option<DeclId> {
        let rec = underlying_record(self.ast, ty)?;
        let def = self.ast.definition(rec)?;
        let dtor = self.ast.destructor(def)?;
        let fd = self.ast.decls.function(dtor)?;
        if fd.spec.is_trivial() { None } else { Some(dtor) }
    }
}

fn strip_parens_and_casts(ast: &Ast, mut e: ExprId) -> ExprId {
    loop {
        match ast.exprs.get(e).kind() {
            ExprKind::ParenExpr | ExprKind::ImplicitCastExpr => {
                e = ast.exprs.operand(e);
            }
            _ => return e,
        }
    }
}

fn is_qualified_member(ast: &Ast, callee: ExprId) -> bool {
    ast.member_access_name(callee).is_some_and(|n| n.qualifier.is_some())
}

fn underlying_record(ast: &Ast, ty: QualType) -> Option<DeclId> {
    let mut canon = ast.types.canonical(ty);
    loop {
        match ast.types.view(canon.ty()) {
            TypeView::LValueRef(inner) | TypeView::RValueRef(inner) => {
                canon = ast.types.canonical(inner);
            }
            TypeView::ConstantArray(arr) => {
                canon = ast.types.canonical(arr.elem);
            }
            TypeView::Record(rec) => return Some(rec),
            _ => return None,
        }
    }
}

fn uninstantiated_pattern(ast: &Ast, f: DeclId) -> Option<DeclId> {
    let from = ast.instantiated_from(ast.first(f))?;
    if ast.decls.get(from).kind() == DeclKind::FunctionTemplate {
        ast.template_info(from).and_then(|t| t.pattern)
    } else if function_kind(ast.decls.get(from).kind()) {
        Some(from)
    } else {
        None
    }
}

/// Whether `f` is `__builtin_is_constant_evaluated` or
/// `std::is_constant_evaluated` (including through inline namespaces in `std`).
fn is_is_constant_evaluated_fn(ast: &Ast, f: DeclId) -> bool {
    if ast.decls.builtin_id(f) == Some(builtin::IS_CONSTANT_EVALUATED) {
        return true;
    }
    let name = match ast.names.view(ast.decls.get(f).name()) {
        DeclNameView::Identifier(sym) => ast.symbols().as_str(sym),
        _ => return false,
    };
    if name == "__builtin_is_constant_evaluated" {
        return true;
    }
    if name != "is_constant_evaluated" {
        return false;
    }
    // Check whether `f` is directly in namespace `std` (possibly via inline
    // namespaces or linkage specifications) at translation-unit scope.
    let mut ctx = ast.decls.get(f).ctx();
    let mut in_std = false;
    for _ in 0..64 {
        let Some(c) = ctx else { break };
        match ast.decls.get(c).kind() {
            DeclKind::TranslationUnit => return in_std,
            DeclKind::LinkageSpec | DeclKind::Export => {
                ctx = ast.decls.get(c).ctx();
            }
            DeclKind::Namespace => {
                let is_inline = ast.decls.namespace(c).is_some_and(|n| {
                    n.flags & slip_kiln::kiln::ast::decl::NamespaceData::INLINE != 0
                });
                let ns_name = match ast.names.view(ast.decls.get(c).name()) {
                    DeclNameView::Identifier(sym) => Some(ast.symbols().as_str(sym)),
                    _ => None,
                };
                if !in_std && ns_name == Some("std") {
                    in_std = true;
                    ctx = ast.decls.get(c).ctx();
                } else if !in_std && is_inline {
                    ctx = ast.decls.get(c).ctx();
                } else {
                    return false;
                }
            }
            _ => return false,
        }
    }
    false
}
