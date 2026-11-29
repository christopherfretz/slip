//! Trusted base's typed-claim and root-assumption checker
//! (`docs/design/08-transform-api-v1.md` §7.2, §7.3, §9.3; `spec/verify.md`).
//! Work package WP-186 (API-D4a).
//!
//! **No dependency on `slip_script` and no code shared with API-V1 or API-V2.**
//! Everything is recomputed from the pre-image AST (plus the post-image AST for
//! `same_value`) and `Declared.assumptions`; nothing emitted by a transform is
//! trusted without checking.

pub mod check;
pub mod effects;
pub mod eval;
pub mod repr;
pub mod roots;

use std::collections::{HashMap, HashSet};

use slip_kiln::kiln::ast::consts::ConstStore;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::expr::{ExprDeps, ExprKind};
use slip_kiln::kiln::ast::expr_extent::WrittenExtents;
use slip_kiln::kiln::ast::fp::FpOptions;
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::types::RecordLayout;
use slip_kiln::kiln::ast::{Ast, ConstValueId, DeclId, ExprId, StmtId};
use slip_kiln::kiln::diag::Diag;
use slip_kiln::kiln::oven::{Budget, Oven, SemaBridge, Subobject, SubobjectId};
use slip_kiln::kiln::pp::PpRecord;
use slip_kiln::kiln::snap;
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};
use slip_kiln::ranges::file_range_of_tokens;
use slip_kiln::{Tokens, Unit};
use slip_model::claims::{AssumedValue, BytePlace, TypedClaim};
use slip_model::declared::Declared;
use slip_verify::claims::{ClaimOutcome, RootSiteReport};

pub use repr::{DiffValue, EvalValue, same_value_repr};

/// Borrowed view of one finished translation unit for claim checking.
pub struct ClaimUnit<'a> {
    pub ast: &'a Ast,
    pub sm: &'a SourceManager,
    pub tokens: Tokens<'a>,
    pub pp_record: Option<&'a PpRecord>,
    pub cxx_year: u32,
    pub fp: FpOptions,
    pub flt_eval_method: i32,
    pub file_path: Box<dyn Fn(FileId) -> Vec<u8> + 'a>,
}

impl std::fmt::Debug for ClaimUnit<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClaimUnit")
            .field("cxx_year", &self.cxx_year)
            .field("fp", &self.fp)
            .field("flt_eval_method", &self.flt_eval_method)
            .field("has_pp_record", &self.pp_record.is_some())
            .finish_non_exhaustive()
    }
}

impl<'a> ClaimUnit<'a> {
    /// Construct from a production [`Unit`] and a buffer-to-path resolver.
    pub fn from_unit(unit: &'a Unit<'a>, file_path: impl Fn(FileId) -> Vec<u8> + 'a) -> Self {
        Self {
            ast: unit.ast(),
            sm: unit.sm(),
            tokens: unit.tokens(),
            pp_record: unit.pp_record(),
            cxx_year: unit.oven().cxx_year(),
            fp: unit.fp_options(),
            flt_eval_method: unit.flt_eval_method(),
            file_path: Box::new(file_path),
        }
    }

    /// Construct from an in-memory [`slip_kiln::snippet::Parsed`] test fixture.
    pub fn from_parsed(parsed: &'a slip_kiln::snippet::Parsed<'a>) -> Self {
        Self::from_unit(parsed.unit(), move |f| {
            parsed.path(f).map_or_else(
                || parsed.sm.file_name(f).as_bytes().to_vec(),
                |p| p.as_bytes().to_vec(),
            )
        })
    }

    /// Override the unit's `FLT_EVAL_METHOD` (used in tests to verify refusal
    /// on targets with `FLT_EVAL_METHOD != 0`).
    #[must_use]
    pub fn with_flt_eval_method(mut self, flt_eval_method: i32) -> Self {
        self.flt_eval_method = flt_eval_method;
        self
    }

    /// Map a pair of token start locations `(first, last)` into a [`BytePlace`].
    pub fn tokens_place(&self, first: Loc, last: Loc) -> Option<BytePlace> {
        let range = file_range_of_tokens(&self.tokens, first, last)?;
        let path = (self.file_path)(range.file);
        if path.is_empty() {
            return None;
        }
        Some(BytePlace::new(path, u64::from(range.lo), u64::from(range.hi)))
    }
}

/// Parent link in the AST expression/statement graph, built once on demand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParentNode {
    Expr(ExprId),
    Stmt(StmtId),
}

/// Memoised result of checking whether a function body depends on
/// `is_constant_evaluated` / `if consteval`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModeSafety {
    Safe,
    Dependent,
}

/// Stateful checker for one translation unit. Holds a local cloned
/// [`ConstStore`] and fresh [`Oven`] so Kiln's plain fold can run on
/// mode-independent subtrees without mutating the shared `&Ast`, plus
/// memoised parent/extent indices and function mode-independence results.
pub struct Checker<'a> {
    pub unit: ClaimUnit<'a>,
    pub extents: WrittenExtents<'a>,
    pub(crate) consts: ConstStore,
    pub(crate) oven: Oven,
    pub(crate) mode_memo: HashMap<DeclId, ModeSafety>,
    index_built: bool,
    pub(crate) expr_parent: HashMap<ExprId, ParentNode>,
    pub(crate) stmt_parent: HashMap<StmtId, StmtId>,
    pub(crate) expr_enclosing_decl: HashMap<ExprId, DeclId>,
    pub(crate) templated_exprs: HashSet<ExprId>,
    pub(crate) place_to_exprs: HashMap<BytePlace, Vec<ExprId>>,
    pub(crate) stmt_extents: HashMap<StmtId, (Loc, Loc)>,
    pub(crate) diagnostics: Vec<String>,
    has_file_scope_fp_pragma: Option<bool>,
    skip_fold_preconditions: bool,
}

impl std::fmt::Debug for Checker<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Checker")
            .field("unit", &self.unit)
            .field("index_built", &self.index_built)
            .field("diagnostics", &self.diagnostics.len())
            .finish_non_exhaustive()
    }
}

impl<'a> Checker<'a> {
    pub fn new(unit: ClaimUnit<'a>) -> Self {
        let extents = WrittenExtents::new(unit.ast);
        // Clone `ast.consts` once via `kiln_snap` so the Oven can freeze
        // intermediate values without mutating `&Ast`.
        let snap_bytes = snap::to_bytes(&unit.ast.consts);
        let consts: ConstStore =
            snap::from_bytes(&snap_bytes).expect("ConstStore snapshot round-trip");
        let mut oven = Oven::new(Budget::default());
        oven.set_cxx_year(unit.cxx_year);
        Self {
            unit,
            extents,
            consts,
            oven,
            mode_memo: HashMap::new(),
            index_built: false,
            expr_parent: HashMap::new(),
            stmt_parent: HashMap::new(),
            expr_enclosing_decl: HashMap::new(),
            templated_exprs: HashSet::new(),
            place_to_exprs: HashMap::new(),
            stmt_extents: HashMap::new(),
            diagnostics: Vec::new(),
            has_file_scope_fp_pragma: None,
            skip_fold_preconditions: false,
        }
    }

    /// Internal-error diagnostics recorded by the checker (e.g. any caught
    /// Kiln `Oven::try_fold` panic).
    pub fn diagnostics(&self) -> &[String] {
        &self.diagnostics
    }

    /// Drain and return recorded internal-error diagnostics.
    pub fn take_diagnostics(&mut self) -> Vec<String> {
        std::mem::take(&mut self.diagnostics)
    }

    /// Test-only switch that bypasses `can_safely_try_fold` preconditions so
    /// tests can directly verify that `catch_unwind` around `Oven::try_fold`
    /// traps Kiln panics and maps them to `NotProved(InternalError)` + a
    /// diagnostic.
    #[doc(hidden)]
    pub fn set_skip_fold_preconditions_for_test(&mut self, skip: bool) {
        self.skip_fold_preconditions = skip;
    }

    /// Find every root site matching `declared.assumptions()` in this unit
    /// (`08` §9.3 rule 4, WP-186 deliverable 2).
    pub fn find_root_sites(&mut self, declared: &Declared) -> Vec<RootSiteReport> {
        roots::find_root_sites(self, declared)
    }

    /// Check one [`TypedClaim`] against `declared` (and `post` for `same_value`).
    pub fn check_claim(
        &mut self,
        claim: &TypedClaim,
        declared: &Declared,
        post: Option<&mut Checker<'_>>,
    ) -> ClaimOutcome {
        check::check_claim(self, claim, declared, post)
    }

    /// Differential test hook (WP-186 deliverable 7): evaluate `expr` under
    /// `overrides` using the trusted base's evaluator and return a comparable
    /// [`DiffValue`], or `Err(reason)` when not evaluable.
    pub fn eval_for_differential<S: std::hash::BuildHasher>(
        &mut self,
        expr: ExprId,
        overrides: &HashMap<ExprId, AssumedValue, S>,
    ) -> Result<DiffValue, String> {
        let mut typed_overrides = HashMap::with_capacity(overrides.len());
        for (&e, v) in overrides {
            let ty = self.unit.ast.exprs.get(e).ty();
            if let Ok(ev) = repr::assumed_to_eval_checked(self.unit.ast, v, ty) {
                typed_overrides.insert(e, ev);
            }
        }
        let mut used = HashSet::new();
        let mut deps = Vec::new();
        let val = eval::eval_expr(self, expr, &typed_overrides, &mut used, &mut deps)
            .map_err(eval::EvalErr::message)?;
        val.to_diff().ok_or_else(|| "non-scalar value".to_owned())
    }

    /// Structural-only differential hook (WP-186 FR1 M2): evaluates `expr`
    /// using ONLY the trusted base's structural evaluator (Kiln's `try_fold`
    /// delegation disabled), so `fold_differential` independently verifies
    /// structural values against Kiln's plain fold.
    pub fn eval_structural_for_differential<S: std::hash::BuildHasher>(
        &mut self,
        expr: ExprId,
        overrides: &HashMap<ExprId, AssumedValue, S>,
    ) -> Result<DiffValue, String> {
        let mut typed_overrides = HashMap::with_capacity(overrides.len());
        for (&e, v) in overrides {
            let ty = self.unit.ast.exprs.get(e).ty();
            if let Ok(ev) = repr::assumed_to_eval_checked(self.unit.ast, v, ty) {
                typed_overrides.insert(e, ev);
            }
        }
        let mut used = HashSet::new();
        let mut deps = Vec::new();
        let val =
            eval::eval_expr_structural_only(self, expr, &typed_overrides, &mut used, &mut deps)
                .map_err(eval::EvalErr::message)?;
        val.to_diff().ok_or_else(|| "non-scalar value".to_owned())
    }

    /// Kiln's plain non-manifest fold (`Oven::try_fold`) converted to
    /// [`DiffValue`], for `fold-differential` comparison against
    /// [`Self::eval_for_differential`].
    pub fn kiln_plain_fold(&mut self, expr: ExprId) -> Option<DiffValue> {
        self.kiln_try_fold_eval(expr).ok()??.to_diff()
    }

    /// Whether `expr` is provably independent of `is_constant_evaluated()` /
    /// `if consteval` (transitively over visible function bodies, mem-inits,
    /// NSDMIs, default arguments, destructors, and inherited/delegated ctors).
    pub fn is_mode_independent(&mut self, expr: ExprId) -> bool {
        eval::expr_mode_independent(self, expr).is_ok()
    }

    /// Written [`BytePlace`] of expression `e`, if Kiln gives an exact extent.
    pub fn expr_place(&self, e: ExprId) -> Option<BytePlace> {
        let (first, last) = self.extents.get(e)?;
        self.unit.tokens_place(first, last)
    }

    /// Written [`BytePlace`] of statement `s`, if determinable.
    pub fn stmt_place(&mut self, s: StmtId) -> Option<BytePlace> {
        self.ensure_index();
        let (first, last) = self
            .stmt_extents
            .get(&s)
            .copied()
            .or_else(|| stmt_token_bounds(self.unit.ast, &self.extents, s))?;
        self.unit.tokens_place(first, last)
    }

    /// Run Kiln's `Oven::try_fold` (non-manifest) on `expr` using our cloned
    /// `ConstStore`, after verifying Oven's preconditions on an immutable
    /// finished `&Ast`, and wrapped in `std::panic::catch_unwind` (WP-186 FR1
    /// M1). Returns `Err(diagnostic)` if Kiln panicked (never lets a panic
    /// escape).
    pub(crate) fn kiln_try_fold_raw(
        &mut self,
        expr: ExprId,
    ) -> Result<Option<ConstValueId>, String> {
        if !self.skip_fold_preconditions && !can_safely_try_fold(self.unit.ast, expr) {
            return Ok(None);
        }
        let ast = self.unit.ast;
        let sm = self.unit.sm;
        let cxx_year = self.unit.cxx_year;
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut bridge = ReadOnlyBridge { ast, sm, consts: &mut self.consts, cxx_year };
            self.oven.try_fold(&mut bridge, expr)
        }));
        match res {
            Ok(val) => Ok(val),
            Err(payload) => {
                // Reinitialise Oven so later checks on this Checker never observe
                // partially-mutated state after an unwind.
                let mut fresh_oven = Oven::new(Budget::default());
                fresh_oven.set_cxx_year(cxx_year);
                self.oven = fresh_oven;
                let msg = slip_kiln::session::panic_message(payload.as_ref());
                let diag = format!("Kiln Oven::try_fold panicked on {expr:?}: {msg}");
                self.diagnostics.push(diag.clone());
                Err(diag)
            }
        }
    }

    pub(crate) fn kiln_try_fold_eval(&mut self, expr: ExprId) -> Result<Option<EvalValue>, String> {
        let Some(id) = self.kiln_try_fold_raw(expr)? else {
            return Ok(None);
        };
        Ok(repr::const_value_to_eval(self.unit.ast, &self.consts, id))
    }

    /// True if `expr` lies inside any template pattern or template
    /// instantiation/specialisation (WP-186 FR1 W1).
    pub(crate) fn is_expr_in_template(&mut self, e: ExprId) -> bool {
        self.ensure_index();
        self.templated_exprs.contains(&e)
            || self
                .unit
                .ast
                .exprs
                .get(e)
                .deps()
                .intersects(ExprDeps::TYPE | ExprDeps::VALUE | ExprDeps::INSTANTIATION)
    }

    /// True if `place` matches ANY expression inside a template pattern or
    /// template instantiation/specialisation (WP-186 FR1 W1).
    pub(crate) fn is_place_in_template(&mut self, place: &BytePlace) -> bool {
        self.ensure_index();
        let Some(cands) = self.place_to_exprs.get(place) else {
            return false;
        };
        let ast = self.unit.ast;
        cands.iter().any(|&e| {
            self.templated_exprs.contains(&e)
                || ast
                    .exprs
                    .get(e)
                    .deps()
                    .intersects(ExprDeps::TYPE | ExprDeps::VALUE | ExprDeps::INSTANTIATION)
        })
    }

    /// Effective [`FpOptions`] in effect for `expr` (combining command-line
    /// `unit.fp` with the innermost enclosing `CompoundStmt`'s `compound_fp`,
    /// or `init_fp` / `default_arg_fp` for non-compound initialisers, plus
    /// file-scope pragma fallback for namespace-scope variable initialisers).
    pub(crate) fn effective_fp_options(&mut self, expr: ExprId) -> FpOptions {
        self.ensure_index();
        let ast = self.unit.ast;
        let base = self.unit.fp;

        // Walk up `expr_parent` to find an enclosing `StmtId`, if any.
        let mut cur_e = expr;
        let mut enclosing_stmt = None;
        for _ in 0..256 {
            match self.expr_parent.get(&cur_e).copied() {
                Some(ParentNode::Expr(p)) => cur_e = p,
                Some(ParentNode::Stmt(s)) => {
                    enclosing_stmt = Some(s);
                    break;
                }
                None => break,
            }
        }

        if let Some(mut s) = enclosing_stmt {
            for _ in 0..256 {
                if ast.stmts.get(s).kind() == StmtKind::CompoundStmt {
                    return ast.stmts.compound_fp(s).apply(base);
                }
                if let Some(&p) = self.stmt_parent.get(&s) {
                    s = p;
                } else {
                    break;
                }
            }
        }

        // Not inside a CompoundStmt: check enclosing decl's `init_fp` /
        // `default_arg_fp` (mem-inits, NSDMIs, default args).
        if let Some(&d) = self.expr_enclosing_decl.get(&expr) {
            let ov = if ast.decls.get(d).kind() == DeclKind::ParmVar {
                ast.default_arg_fp(d)
            } else {
                ast.init_fp(d)
            };
            if !ov.is_empty() {
                return ov.apply(base);
            }
        }

        // Fallback for namespace-scope variable initialisers where Kiln does
        // not attach `init_fp` to `Var`: if any source buffer contains a
        // file-scope FP pragma, conservatively treat FP as env-dependent.
        let mut opts = base;
        if self.unit_has_fp_pragma_in_source() {
            opts.fenv_access = true;
        }
        opts
    }

    fn unit_has_fp_pragma_in_source(&mut self) -> bool {
        if let Some(cached) = self.has_file_scope_fp_pragma {
            return cached;
        }
        let sm = self.unit.sm;
        let found = sm.file_ids().any(|fid| {
            let text = sm.text(fid);
            text.contains("FENV_ACCESS")
                || text.contains("FENV_ROUND")
                || text.contains("float_control")
                || text.contains("eval_method")
                || (text.contains("clang") && text.contains("exceptions"))
        });
        self.has_file_scope_fp_pragma = Some(found);
        found
    }

    /// Lazily build `expr_parent`, `stmt_parent`, `expr_enclosing_decl`,
    /// `templated_exprs`, `place_to_exprs`, and `stmt_extents`.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn ensure_index(&mut self) {
        if self.index_built {
            return;
        }
        self.index_built = true;
        let ast = self.unit.ast;

        // 1. Expression -> child expression parent edges + written BytePlace map.
        let mut kids = Vec::new();
        for i in 1..=ast.exprs.len() {
            let e = ExprId::new(i as u32);
            if let Some(place) = self.expr_place(e) {
                self.place_to_exprs.entry(place).or_default().push(e);
            }
            kids.clear();
            ast.exprs.children_into(e, &ast.lists, &mut kids);
            for &k in &kids {
                self.expr_parent.entry(k).or_insert(ParentNode::Expr(e));
            }
        }

        // 2. Statement -> child statement/expression parent edges + statement bounds.
        for i in 1..=ast.stmts.len() {
            let s = StmtId::new(i as u32);
            let node = ast.stmts.get(s);
            if let Some(bounds) = stmt_token_bounds(ast, &self.extents, s) {
                self.stmt_extents.insert(s, bounds);
            }
            match node.kind() {
                StmtKind::CompoundStmt => {
                    for child in ast.lists.iter::<StmtId>(ast.stmts.compound_body(s)) {
                        self.stmt_parent.insert(child, s);
                    }
                }
                StmtKind::IfStmt => {
                    let data = ast.stmts.if_data(s);
                    if let Some(init) = data.init {
                        self.stmt_parent.insert(init, s);
                    }
                    if let Some(cv) = data.cond_var
                        && let Some(init) = ast.decls.var(cv).and_then(|v| v.init)
                    {
                        self.expr_parent.insert(init, ParentNode::Stmt(s));
                    }
                    if let Some(cond) = data.cond {
                        self.expr_parent.insert(cond, ParentNode::Stmt(s));
                    }
                    if let Some(then) = data.then {
                        self.stmt_parent.insert(then, s);
                    }
                    if let Some(els) = data.els {
                        self.stmt_parent.insert(els, s);
                    }
                }
                StmtKind::WhileStmt | StmtKind::DoStmt | StmtKind::ForStmt => {
                    let data = ast.stmts.loop_data(s);
                    if let Some(init) = data.init {
                        self.stmt_parent.insert(init, s);
                    }
                    if let Some(cv) = data.cond_var
                        && let Some(init) = ast.decls.var(cv).and_then(|v| v.init)
                    {
                        self.expr_parent.insert(init, ParentNode::Stmt(s));
                    }
                    if let Some(cond) = data.cond {
                        self.expr_parent.insert(cond, ParentNode::Stmt(s));
                    }
                    if let Some(inc) = data.inc {
                        self.expr_parent.insert(inc, ParentNode::Stmt(s));
                    }
                    if let Some(body) = data.body {
                        self.stmt_parent.insert(body, s);
                    }
                }
                StmtKind::SwitchStmt => {
                    let data = ast.stmts.switch_data(s);
                    if let Some(init) = data.init {
                        self.stmt_parent.insert(init, s);
                    }
                    if let Some(cv) = data.cond_var
                        && let Some(init) = ast.decls.var(cv).and_then(|v| v.init)
                    {
                        self.expr_parent.insert(init, ParentNode::Stmt(s));
                    }
                    self.expr_parent.insert(data.cond, ParentNode::Stmt(s));
                    self.stmt_parent.insert(data.body, s);
                }
                StmtKind::CaseStmt => {
                    let data = ast.stmts.case_data(s);
                    self.expr_parent.insert(data.lhs, ParentNode::Stmt(s));
                    if let Some(rhs) = data.rhs {
                        self.expr_parent.insert(rhs, ParentNode::Stmt(s));
                    }
                    self.stmt_parent.insert(data.sub, s);
                }
                StmtKind::DefaultStmt => {
                    self.stmt_parent.insert(ast.stmts.default_sub(s), s);
                }
                StmtKind::LabelStmt | StmtKind::AttributedStmt => {
                    self.stmt_parent.insert(ast.stmts.sub_stmt(s), s);
                }
                StmtKind::ExprStmt => {
                    self.expr_parent.insert(ast.stmts.expr_stmt_expr(s), ParentNode::Stmt(s));
                }
                StmtKind::ReturnStmt => {
                    if let Some(v) = ast.stmts.return_value(s) {
                        self.expr_parent.insert(v, ParentNode::Stmt(s));
                    }
                }
                StmtKind::CoreturnStmt => {
                    if let Some(v) = ast.stmts.coreturn_operand(s) {
                        self.expr_parent.insert(v, ParentNode::Stmt(s));
                    }
                }
                StmtKind::DeclStmt => {
                    for d in ast.lists.iter::<DeclId>(ast.stmts.decl_stmt_decls(s)) {
                        if ast.decls.get(d).kind() == DeclKind::Var
                            && let Some(init) = ast.decls.var(d).and_then(|v| v.init)
                        {
                            self.expr_parent.insert(init, ParentNode::Stmt(s));
                        }
                    }
                }
                StmtKind::CXXTryStmt => {
                    self.stmt_parent.insert(ast.stmts.try_block(s), s);
                    for h in ast.lists.iter::<StmtId>(ast.stmts.try_handlers(s)) {
                        self.stmt_parent.insert(h, s);
                    }
                }
                StmtKind::CXXCatchStmt => {
                    self.stmt_parent.insert(ast.stmts.catch_block(s), s);
                }
                StmtKind::CoroutineBodyStmt => {
                    self.stmt_parent.insert(ast.stmts.coroutine_body(s).body, s);
                }
                StmtKind::CXXForRangeStmt => {
                    let data = ast.stmts.range_for_data(s);
                    if let Some(init) = data.init {
                        self.stmt_parent.insert(init, s);
                    }
                    if let Some(cond) = data.cond {
                        self.expr_parent.insert(cond, ParentNode::Stmt(s));
                    }
                    if let Some(inc) = data.inc {
                        self.expr_parent.insert(inc, ParentNode::Stmt(s));
                    }
                    self.stmt_parent.insert(data.body, s);
                }
                _ => {}
            }
        }

        // 3. Walk declarations to record enclosing decls (for `init_fp` /
        //    `default_arg_fp`) and tag every expression inside a templated
        //    declaration (pattern or any instantiation/specialisation, W1).
        for i in 1..=ast.decls.len() {
            let d = DeclId::new(i as u32);
            let in_tmpl = is_decl_in_template(ast, d);
            let dk = ast.decls.get(d).kind();
            match dk {
                DeclKind::Function
                | DeclKind::CXXMethod
                | DeclKind::CXXConstructor
                | DeclKind::CXXDestructor
                | DeclKind::CXXConversion
                | DeclKind::CXXDeductionGuide => {
                    if let Some(f) = ast.decls.function(d) {
                        if let Some(body) = f.body {
                            index_stmt_exprs(
                                ast,
                                body,
                                d,
                                in_tmpl,
                                &mut self.expr_enclosing_decl,
                                &mut self.templated_exprs,
                            );
                        }
                        for ci in ast.ctor_inits(d) {
                            index_expr_tree(
                                ast,
                                ci.init,
                                d,
                                in_tmpl,
                                &mut self.expr_enclosing_decl,
                                &mut self.templated_exprs,
                            );
                        }
                    }
                }
                DeclKind::Var | DeclKind::VarTemplateSpecialization => {
                    if let Some(init) = ast.decls.var(d).and_then(|v| v.init) {
                        index_expr_tree(
                            ast,
                            init,
                            d,
                            in_tmpl,
                            &mut self.expr_enclosing_decl,
                            &mut self.templated_exprs,
                        );
                    }
                }
                DeclKind::Field => {
                    if let Some(fd) = ast.decls.field(d) {
                        if let Some(init) = fd.init {
                            index_expr_tree(
                                ast,
                                init,
                                d,
                                in_tmpl,
                                &mut self.expr_enclosing_decl,
                                &mut self.templated_exprs,
                            );
                        }
                        if let Some(bw) = fd.bit_width {
                            index_expr_tree(
                                ast,
                                bw,
                                d,
                                in_tmpl,
                                &mut self.expr_enclosing_decl,
                                &mut self.templated_exprs,
                            );
                        }
                    }
                }
                DeclKind::ParmVar => {
                    if let Some(da) = ast.decls.param(d).and_then(|p| p.default_arg) {
                        index_expr_tree(
                            ast,
                            da,
                            d,
                            in_tmpl,
                            &mut self.expr_enclosing_decl,
                            &mut self.templated_exprs,
                        );
                    }
                }
                DeclKind::EnumConstant => {
                    if let Some(init) = ast.decls.enumerator(d).and_then(|e| e.init) {
                        index_expr_tree(
                            ast,
                            init,
                            d,
                            in_tmpl,
                            &mut self.expr_enclosing_decl,
                            &mut self.templated_exprs,
                        );
                    }
                }
                _ => {}
            }
        }
    }

    /// Locate the outermost expression node whose written extent matches
    /// `place`, preferring non-implicit written nodes over implicit wrappers
    /// that share the exact same written extent (e.g., `ImplicitCastExpr`
    /// wrapping `DeclRefExpr` or `BinaryOperator`).
    pub(crate) fn resolve_expr_at(&mut self, place: &BytePlace) -> Option<ExprId> {
        self.ensure_index();
        let candidates = self.place_to_exprs.get(place)?.clone();
        if candidates.is_empty() {
            return None;
        }
        // Prefer the outermost candidate at this exact BytePlace (an ancestor
        // whose parent is NOT in `candidates` — e.g. for `if (c)` where `c` is
        // wrapped in an `ImplicitCastExpr(LValueToRValue)` with the exact same
        // written extent, the outermost node is the direct condition child of
        // `IfStmt`!).
        let set: HashSet<ExprId> = candidates.iter().copied().collect();
        let roots: Vec<ExprId> = candidates
            .iter()
            .copied()
            .filter(|&e| !matches!(self.expr_parent.get(&e), Some(ParentNode::Expr(p)) if set.contains(p)))
            .collect();
        if roots.len() == 1 {
            return Some(roots[0]);
        }
        // If multiple share a place (rare, e.g. rewritten/synthesized), pick
        // the last one in arena order (usually outermost).
        roots.last().or_else(|| candidates.last()).copied()
    }

    /// Locate the written expression node at `place` BEFORE any context-driven
    /// implicit conversion (`ImplicitCastExpr`, `ExprWithCleanups`,
    /// `MaterializeTemporaryExpr`, `ConstantExpr`) sharing the same extent.
    /// Used by `same_value` so an implicit conversion from the surrounding
    /// context (e.g. `return 42;` in a function returning `long`) does not
    /// mask the literal's own type (`int`), nor hide a `DeclRefExpr` behind an
    /// `ImplicitCastExpr`.
    pub(crate) fn resolve_written_expr_at(&mut self, place: &BytePlace) -> Option<ExprId> {
        self.ensure_index();
        let candidates = self.place_to_exprs.get(place)?.clone();
        if candidates.is_empty() {
            return None;
        }
        let ast = self.unit.ast;
        let written: Vec<ExprId> = candidates
            .iter()
            .copied()
            .filter(|&e| {
                !matches!(
                    ast.exprs.get(e).kind(),
                    ExprKind::ImplicitCastExpr
                        | ExprKind::ExprWithCleanups
                        | ExprKind::MaterializeTemporaryExpr
                        | ExprKind::CXXBindTemporaryExpr
                        | ExprKind::ConstantExpr
                )
            })
            .collect();
        let pool = if written.is_empty() { &candidates } else { &written };
        let set: HashSet<ExprId> = pool.iter().copied().collect();
        let roots: Vec<ExprId> = pool
            .iter()
            .copied()
            .filter(|&e| !matches!(self.expr_parent.get(&e), Some(ParentNode::Expr(p)) if set.contains(p)))
            .collect();
        roots.last().or_else(|| pool.last()).copied()
    }
}

/// Compute `(first_tok, last_tok)` of statement `s` conservatively from Kiln's
/// AST statement locations and `WrittenExtents`.
pub(crate) fn stmt_token_bounds(
    ast: &Ast,
    extents: &WrittenExtents<'_>,
    s: StmtId,
) -> Option<(Loc, Loc)> {
    stmt_token_bounds_inner(ast, extents, s, 0)
}

fn stmt_token_bounds_inner(
    ast: &Ast,
    extents: &WrittenExtents<'_>,
    s: StmtId,
    depth: usize,
) -> Option<(Loc, Loc)> {
    if depth > 256 {
        return None;
    }
    let n = ast.stmts.get(s);
    let first = n.loc();
    if !first.is_valid() {
        return None;
    }
    let last = match n.kind() {
        StmtKind::CompoundStmt => ast.stmts.rbrace(s),
        StmtKind::IfStmt => {
            let d = ast.stmts.if_data(s);
            if let Some(els) = d.els {
                stmt_token_bounds_inner(ast, extents, els, depth + 1)?.1
            } else if let Some(then) = d.then {
                stmt_token_bounds_inner(ast, extents, then, depth + 1)?.1
            } else {
                first
            }
        }
        StmtKind::WhileStmt | StmtKind::ForStmt => {
            let d = ast.stmts.loop_data(s);
            if let Some(body) = d.body {
                stmt_token_bounds_inner(ast, extents, body, depth + 1)?.1
            } else {
                first
            }
        }
        StmtKind::DoStmt => ast.stmts.do_rparen(s),
        StmtKind::SwitchStmt => {
            stmt_token_bounds_inner(ast, extents, ast.stmts.switch_data(s).body, depth + 1)?.1
        }
        StmtKind::CaseStmt => {
            stmt_token_bounds_inner(ast, extents, ast.stmts.case_data(s).sub, depth + 1)?.1
        }
        StmtKind::DefaultStmt => {
            stmt_token_bounds_inner(ast, extents, ast.stmts.default_sub(s), depth + 1)?.1
        }
        StmtKind::LabelStmt | StmtKind::AttributedStmt => {
            stmt_token_bounds_inner(ast, extents, ast.stmts.sub_stmt(s), depth + 1)?.1
        }
        StmtKind::ExprStmt => {
            let e = ast.stmts.expr_stmt_expr(s);
            extents.get(e).map_or(first, |(_, hi)| hi)
        }
        StmtKind::ReturnStmt => {
            ast.stmts.return_value(s).and_then(|e| extents.get(e)).map_or(first, |(_, hi)| hi)
        }
        StmtKind::CoreturnStmt => {
            ast.stmts.coreturn_operand(s).and_then(|e| extents.get(e)).map_or(first, |(_, hi)| hi)
        }
        StmtKind::DeclStmt => {
            let decls: Vec<DeclId> =
                ast.lists.iter::<DeclId>(ast.stmts.decl_stmt_decls(s)).collect();
            let mut end = first;
            for d in decls {
                let dl = ast.decls.get(d).loc();
                if dl.is_valid() && dl > end {
                    end = dl;
                }
                if ast.decls.get(d).kind() == DeclKind::Var
                    && let Some(init) = ast.decls.var(d).and_then(|v| v.init)
                    && let Some((_, hi)) = extents.get(init)
                    && hi > end
                {
                    end = hi;
                }
            }
            end
        }
        StmtKind::CXXTryStmt => {
            let handlers: Vec<StmtId> =
                ast.lists.iter::<StmtId>(ast.stmts.try_handlers(s)).collect();
            if let Some(&last_h) = handlers.last() {
                stmt_token_bounds_inner(ast, extents, last_h, depth + 1)?.1
            } else {
                stmt_token_bounds_inner(ast, extents, ast.stmts.try_block(s), depth + 1)?.1
            }
        }
        StmtKind::CXXCatchStmt => {
            stmt_token_bounds_inner(ast, extents, ast.stmts.catch_block(s), depth + 1)?.1
        }
        StmtKind::CoroutineBodyStmt => {
            stmt_token_bounds_inner(ast, extents, ast.stmts.coroutine_body(s).body, depth + 1)?.1
        }
        StmtKind::CXXForRangeStmt => {
            stmt_token_bounds_inner(ast, extents, ast.stmts.range_for_data(s).body, depth + 1)?.1
        }
        StmtKind::NullStmt
        | StmtKind::BreakStmt
        | StmtKind::ContinueStmt
        | StmtKind::GotoStmt
        | StmtKind::IndirectGotoStmt
        | StmtKind::GCCAsmStmt
        | StmtKind::ContractAssertStmt
        | StmtKind::CXXExpansionStmt => first,
    };
    if last.is_valid() { Some((first, last)) } else { Some((first, first)) }
}

/// Peel transparent implicit wrappers (`ImplicitCastExpr` with `NoOp` or
/// `LValueToRValue`, `ParenExpr`, `ConstantExpr`, `ExprWithCleanups`,
/// `MaterializeTemporaryExpr`) downwards.
pub(crate) fn peel_implicit_wrappers(ast: &Ast, mut e: ExprId) -> ExprId {
    for _ in 0..64 {
        let kind = ast.exprs.get(e).kind();
        let peel = match kind {
            ExprKind::ParenExpr
            | ExprKind::ConstantExpr
            | ExprKind::ExprWithCleanups
            | ExprKind::MaterializeTemporaryExpr => true,
            ExprKind::ImplicitCastExpr => matches!(
                ast.exprs.cast_kind(e),
                slip_kiln::kiln::ast::expr::CastKind::NoOp
                    | slip_kiln::kiln::ast::expr::CastKind::LValueToRValue
            ),
            _ => false,
        };
        if peel && let Some(inner) = ast.exprs.first_child(e, &ast.lists) {
            e = inner;
        } else {
            break;
        }
    }
    e
}

/// Read-only [`SemaBridge`] over a finished `&Ast` and a cloned `ConstStore`.
pub(crate) struct ReadOnlyBridge<'a> {
    pub ast: &'a Ast,
    pub sm: &'a SourceManager,
    pub consts: &'a mut ConstStore,
    pub cxx_year: u32,
}

impl SemaBridge for ReadOnlyBridge<'_> {
    fn ast(&self) -> &Ast {
        self.ast
    }

    fn sources(&self) -> Option<&SourceManager> {
        Some(self.sm)
    }

    fn ensure_body(&mut self, f: DeclId, _oven: &mut Oven) -> Option<StmtId> {
        let d = self.ast.definition(f)?;
        self.ast.decls.function(d)?.body
    }

    fn cxx_year(&self) -> u32 {
        self.cxx_year
    }

    fn ensure_layout(&mut self, record: DeclId) -> Option<&RecordLayout> {
        let first = self.ast.first(record);
        self.ast.layouts.get(first)
    }

    fn final_overrider(
        &mut self,
        most_derived: DeclId,
        at: SubobjectId,
        method: DeclId,
    ) -> Option<(DeclId, SubobjectId)> {
        let first = self.ast.first(most_derived);
        self.ast.virtuals.get(first)?.final_overrider(at, method)
    }

    fn subobjects(&mut self, record: DeclId) -> &[Subobject] {
        let first = self.ast.first(record);
        self.ast.virtuals.get(first).map_or(&[], |v| &v.subobjects)
    }

    fn consts(&mut self) -> &mut ConstStore {
        self.consts
    }

    fn diag(&mut self, _d: Diag) {}
}

/// Check Kiln `Oven::try_fold` preconditions on an immutable finished `&Ast`:
/// 1. Result type is a non-dependent, non-error scalar non-pointer type (since
///    we only extract scalar non-pointer values anyway, and `Oven::try_fold`'s
///    `rv_inner` asserts scalar prvalue).
/// 2. Subtree contains no dependent/error/unfoldable-syntactic node (`RecoveryExpr`,
///    `OpaqueValueExpr`, `NoInitExpr`, `DesignatedInitExpr`, `PackExpansionExpr`,
///    `CXXFoldExpr`, `CXXSpliceExpr`, `CXXReflectExpr`, `CXXExpansionSelectExpr`,
///    `IntegerPackExpr`, `CXXUnresolvedConstructExpr`, `PseudoObjectExpr`,
///    `LambdaExpr`, `StmtExpr`, `CXXConstructExpr` of non-class, etc.).
/// 3. Every `Record` type touched by a `MemberExpr` or expression in the
///    subtree already has a cached `RecordLayout` in `ast.layouts` (otherwise
///    `ReadOnlyBridge::ensure_layout` returns `None`, which triggers an
///    `unreachable!` in `kiln_oven/src/compile.rs:6601`).
#[allow(clippy::too_many_lines)]
fn can_safely_try_fold(ast: &Ast, root: ExprId) -> bool {
    use slip_kiln::kiln::ast::expr::ExprDeps;
    use slip_kiln::kiln::ast::types::TypeView;

    let rnode = ast.exprs.get(root);
    if rnode
        .deps()
        .intersects(ExprDeps::TYPE | ExprDeps::VALUE | ExprDeps::INSTANTIATION | ExprDeps::ERROR)
    {
        return false;
    }
    if repr::scalar_non_pointer_type(ast, rnode.ty()).is_err() {
        return false;
    }
    if matches!(
        rnode.kind(),
        ExprKind::CXXConstructExpr
            | ExprKind::CXXTemporaryObjectExpr
            | ExprKind::CXXInheritedCtorInitExpr
            | ExprKind::InitListExpr
            | ExprKind::CXXParenListInitExpr
            | ExprKind::CXXStdInitializerListExpr
            | ExprKind::ArrayInitLoopExpr
            | ExprKind::ArrayInitIndexExpr
            | ExprKind::CompoundLiteralExpr
    ) {
        return false;
    }

    let mut stack = vec![root];
    let mut seen = HashSet::new();
    let mut kids = Vec::new();
    while let Some(e) = stack.pop() {
        if !seen.insert(e) {
            continue;
        }
        let n = ast.exprs.get(e);
        if n.deps().intersects(
            ExprDeps::TYPE | ExprDeps::VALUE | ExprDeps::INSTANTIATION | ExprDeps::ERROR,
        ) {
            return false;
        }
        match n.kind() {
            ExprKind::RecoveryExpr
            | ExprKind::OpaqueValueExpr
            | ExprKind::NoInitExpr
            | ExprKind::DesignatedInitExpr
            | ExprKind::DesignatedInitUpdateExpr
            | ExprKind::PackExpansionExpr
            | ExprKind::CXXFoldExpr
            | ExprKind::PackIndexingExpr
            | ExprKind::CXXUnresolvedConstructExpr
            | ExprKind::CXXReflectExpr
            | ExprKind::CXXSpliceExpr
            | ExprKind::CXXExpansionSelectExpr
            | ExprKind::PseudoObjectExpr
            | ExprKind::IntegerPackExpr
            | ExprKind::LambdaExpr
            | ExprKind::StmtExpr
            | ExprKind::VAArgExpr
            | ExprKind::AtomicExpr
            | ExprKind::CoawaitExpr
            | ExprKind::DependentCoawaitExpr
            | ExprKind::CoyieldExpr
            | ExprKind::CXXThrowExpr
            | ExprKind::CXXNewExpr
            | ExprKind::CXXDeleteExpr
            | ExprKind::UnresolvedLookupExpr
            | ExprKind::UnresolvedMemberExpr
            | ExprKind::DependentScopeDeclRefExpr
            | ExprKind::CXXDependentScopeMemberExpr
            | ExprKind::FunctionParmPackExpr
            | ExprKind::SubstNonTypeTemplateParmPackExpr
            | ExprKind::ArrayInitIndexExpr
            | ExprKind::CXXDefaultArgExpr
            | ExprKind::CXXDefaultInitExpr
            | ExprKind::ExtVectorElementExpr => return false,
            ExprKind::DeclRefExpr => {
                let d = ast.exprs.decl(e);
                let def = ast.definition(d).unwrap_or_else(|| ast.first(d));
                match ast.decls.get(def).kind() {
                    DeclKind::NonTypeTemplateParm | DeclKind::Binding => return false,
                    DeclKind::EnumConstant
                        if ast.decls.enumerator(def).and_then(|en| en.value).is_none() =>
                    {
                        return false;
                    }
                    _ => {}
                }
            }
            ExprKind::ImplicitCastExpr
            | ExprKind::CStyleCastExpr
            | ExprKind::CXXStaticCastExpr
            | ExprKind::CXXFunctionalCastExpr
                if ast.exprs.cast_kind(e)
                    == slip_kiln::kiln::ast::expr::CastKind::BooleanToSignedIntegral =>
            {
                return false;
            }
            ExprKind::MemberExpr => {
                // `MemberExpr` accessing a non-static member requires the
                // base record AND the member's owning record to have a cached
                // layout in `ast.layouts`.
                let md = ast.exprs.decl(e);
                if matches!(ast.decls.get(md).kind(), DeclKind::Field | DeclKind::IndirectField)
                    && let Some(owner) = ast.decls.get(md).ctx()
                    && ast.layouts.get(ast.first(owner)).is_none()
                {
                    return false;
                }
                if let Some(base) = ast.exprs.first_child(e, &ast.lists) {
                    let bty = ast.exprs.get(base).ty();
                    let rec_ty = match ast.types.canonical_view(bty) {
                        TypeView::Pointer(inner) => inner,
                        _ => bty,
                    };
                    if let TypeView::Record(d) = ast.types.canonical_view(rec_ty)
                        && ast.layouts.get(ast.first(d)).is_none()
                    {
                        return false;
                    }
                }
            }
            ExprKind::CXXConstructExpr | ExprKind::CXXTemporaryObjectExpr => {
                // Oven's `rv_inner` only allows `CXXConstructExpr` in memory
                // init contexts, not as a scalar prvalue.
                if let TypeView::Record(d) = ast.types.canonical_view(n.ty()) {
                    if ast.layouts.get(ast.first(d)).is_none() {
                        return false;
                    }
                } else {
                    return false;
                }
            }
            _ => {}
        }
        // Any record-typed subexpression touched by the Oven needs a cached
        // layout on an immutable `&Ast`; `_BitInt` and vector types hit
        // unimplemented Oven scalar conversions.
        match ast.types.canonical_view(n.ty()) {
            TypeView::Record(d) if ast.layouts.get(ast.first(d)).is_none() => return false,
            TypeView::BitInt { .. }
            | TypeView::Vector { .. }
            | TypeView::DependentVector { .. } => return false,
            _ => {}
        }
        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);
        stack.extend_from_slice(&kids);
    }
    true
}

/// True if declaration `d` is a template pattern, a template instantiation /
/// specialisation (implicit, explicit, or partial), a member of a template
/// pattern or specialisation, or lexically nested inside any of the above
/// (including local classes and lambdas inside a templated context; WP-186
/// FR1 W1).
pub(crate) fn is_decl_in_template(ast: &Ast, d: DeclId) -> bool {
    let mut cur = Some(d);
    for _ in 0..128 {
        let Some(id) = cur else {
            break;
        };
        let node = ast.decls.get(id);
        let kind = node.kind();
        if kind == DeclKind::TranslationUnit {
            break;
        }
        if matches!(
            kind,
            DeclKind::FunctionTemplate
                | DeclKind::ClassTemplate
                | DeclKind::VarTemplate
                | DeclKind::TypeAliasTemplate
                | DeclKind::Concept
                | DeclKind::ClassTemplateSpecialization
                | DeclKind::ClassTemplatePartialSpecialization
                | DeclKind::VarTemplateSpecialization
                | DeclKind::VarTemplatePartialSpecialization
                | DeclKind::FriendTemplate
                | DeclKind::TemplateTypeParm
                | DeclKind::NonTypeTemplateParm
                | DeclKind::TemplateTemplateParm
        ) {
            return true;
        }
        if ast.decls.function(id).is_some_and(|f| !f.templ.is_none())
            || ast.decls.record(id).is_some_and(|r| !r.templ.is_none())
            || ast.decls.var(id).is_some_and(|v| !v.templ.is_none())
            || ast.instantiated_from(id).is_some()
        {
            return true;
        }
        if let Some(&owner) = ast.decls.cold.closure_owner.get(id)
            && owner != id
        {
            cur = Some(owner);
            continue;
        }
        cur = node.ctx();
    }
    false
}

/// Walk all statements and expressions rooted at `root_stmt` inside `owner`,
/// recording `expr_enclosing_decl` and (when `in_tmpl`) `templated_exprs`.
#[allow(clippy::too_many_lines)]
fn index_stmt_exprs(
    ast: &Ast,
    root_stmt: StmtId,
    owner: DeclId,
    in_tmpl: bool,
    expr_enclosing_decl: &mut HashMap<ExprId, DeclId>,
    templated_exprs: &mut HashSet<ExprId>,
) {
    let mut sstack = vec![root_stmt];
    while let Some(s) = sstack.pop() {
        match ast.stmts.get(s).kind() {
            StmtKind::CompoundStmt => {
                sstack.extend(ast.lists.iter::<StmtId>(ast.stmts.compound_body(s)));
            }
            StmtKind::IfStmt => {
                let d = ast.stmts.if_data(s);
                if let Some(init) = d.init {
                    sstack.push(init);
                }
                if let Some(cv) = d.cond_var
                    && let Some(init) = ast.decls.var(cv).and_then(|v| v.init)
                {
                    index_expr_tree(
                        ast,
                        init,
                        owner,
                        in_tmpl,
                        expr_enclosing_decl,
                        templated_exprs,
                    );
                }
                if let Some(c) = d.cond {
                    index_expr_tree(ast, c, owner, in_tmpl, expr_enclosing_decl, templated_exprs);
                }
                if let Some(t) = d.then {
                    sstack.push(t);
                }
                if let Some(el) = d.els {
                    sstack.push(el);
                }
            }
            StmtKind::WhileStmt | StmtKind::DoStmt | StmtKind::ForStmt => {
                let d = ast.stmts.loop_data(s);
                if let Some(init) = d.init {
                    sstack.push(init);
                }
                if let Some(cv) = d.cond_var
                    && let Some(init) = ast.decls.var(cv).and_then(|v| v.init)
                {
                    index_expr_tree(
                        ast,
                        init,
                        owner,
                        in_tmpl,
                        expr_enclosing_decl,
                        templated_exprs,
                    );
                }
                if let Some(c) = d.cond {
                    index_expr_tree(ast, c, owner, in_tmpl, expr_enclosing_decl, templated_exprs);
                }
                if let Some(inc) = d.inc {
                    index_expr_tree(ast, inc, owner, in_tmpl, expr_enclosing_decl, templated_exprs);
                }
                if let Some(b) = d.body {
                    sstack.push(b);
                }
            }
            StmtKind::SwitchStmt => {
                let d = ast.stmts.switch_data(s);
                if let Some(init) = d.init {
                    sstack.push(init);
                }
                if let Some(cv) = d.cond_var
                    && let Some(init) = ast.decls.var(cv).and_then(|v| v.init)
                {
                    index_expr_tree(
                        ast,
                        init,
                        owner,
                        in_tmpl,
                        expr_enclosing_decl,
                        templated_exprs,
                    );
                }
                index_expr_tree(ast, d.cond, owner, in_tmpl, expr_enclosing_decl, templated_exprs);
                sstack.push(d.body);
            }
            StmtKind::CaseStmt => {
                let d = ast.stmts.case_data(s);
                index_expr_tree(ast, d.lhs, owner, in_tmpl, expr_enclosing_decl, templated_exprs);
                if let Some(r) = d.rhs {
                    index_expr_tree(ast, r, owner, in_tmpl, expr_enclosing_decl, templated_exprs);
                }
                sstack.push(d.sub);
            }
            StmtKind::DefaultStmt => sstack.push(ast.stmts.default_sub(s)),
            StmtKind::LabelStmt | StmtKind::AttributedStmt => sstack.push(ast.stmts.sub_stmt(s)),
            StmtKind::ExprStmt => {
                index_expr_tree(
                    ast,
                    ast.stmts.expr_stmt_expr(s),
                    owner,
                    in_tmpl,
                    expr_enclosing_decl,
                    templated_exprs,
                );
            }
            StmtKind::ReturnStmt => {
                if let Some(v) = ast.stmts.return_value(s) {
                    index_expr_tree(ast, v, owner, in_tmpl, expr_enclosing_decl, templated_exprs);
                }
            }
            StmtKind::CoreturnStmt => {
                if let Some(v) = ast.stmts.coreturn_operand(s) {
                    index_expr_tree(ast, v, owner, in_tmpl, expr_enclosing_decl, templated_exprs);
                }
            }
            StmtKind::DeclStmt => {
                for d in ast.lists.iter::<DeclId>(ast.stmts.decl_stmt_decls(s)) {
                    if ast.decls.get(d).kind() == DeclKind::Var
                        && let Some(init) = ast.decls.var(d).and_then(|v| v.init)
                    {
                        index_expr_tree(
                            ast,
                            init,
                            owner,
                            in_tmpl,
                            expr_enclosing_decl,
                            templated_exprs,
                        );
                    }
                }
            }
            StmtKind::CXXTryStmt => {
                sstack.push(ast.stmts.try_block(s));
                sstack.extend(ast.lists.iter::<StmtId>(ast.stmts.try_handlers(s)));
            }
            StmtKind::CXXCatchStmt => sstack.push(ast.stmts.catch_block(s)),
            StmtKind::CoroutineBodyStmt => sstack.push(ast.stmts.coroutine_body(s).body),
            StmtKind::CXXForRangeStmt => {
                let d = ast.stmts.range_for_data(s);
                if let Some(init) = d.init {
                    sstack.push(init);
                }
                if let Some(c) = d.cond {
                    index_expr_tree(ast, c, owner, in_tmpl, expr_enclosing_decl, templated_exprs);
                }
                if let Some(inc) = d.inc {
                    index_expr_tree(ast, inc, owner, in_tmpl, expr_enclosing_decl, templated_exprs);
                }
                sstack.push(d.body);
            }
            _ => {}
        }
    }
}

fn index_expr_tree(
    ast: &Ast,
    root_expr: ExprId,
    owner: DeclId,
    in_tmpl: bool,
    expr_enclosing_decl: &mut HashMap<ExprId, DeclId>,
    templated_exprs: &mut HashSet<ExprId>,
) {
    let mut estack = vec![root_expr];
    let mut seen = HashSet::new();
    let mut kids = Vec::new();
    while let Some(e) = estack.pop() {
        if !seen.insert(e) {
            continue;
        }
        expr_enclosing_decl.entry(e).or_insert(owner);
        if in_tmpl {
            templated_exprs.insert(e);
        }
        if ast.exprs.get(e).kind() == ExprKind::StmtExpr {
            let st = StmtId::new(ast.exprs.get(e).a());
            index_stmt_exprs(ast, st, owner, in_tmpl, expr_enclosing_decl, templated_exprs);
        }
        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);
        estack.extend_from_slice(&kids);
    }
}
