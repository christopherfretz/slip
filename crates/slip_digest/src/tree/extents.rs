//! Written extents, written-vs-implicit classification, and local-variable
//! places (`spec/digest.md`, `kiln/spec/ast.md` §21, WP-185).

use slip_kiln::Tokens;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
use slip_kiln::kiln::ast::expr::{CastKind, ExprFlags, ExprKind, ValueCategory};
use slip_kiln::kiln::ast::names::{DeclNameView, OverloadedOperator};
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::types::TypeKind;
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId, QualType, RawId, StmtId};
use slip_kiln::kiln::lex::{LexMode, Lexer, Punct, TokKind};
use slip_kiln::kiln::parse::ExprExtents;
use slip_kiln::kiln::source::{FileId, Loc, SourceManager, Span};

use super::merkle::{RelExtent, ValueCategoryTag};

/// Stable identity of a local variable, parameter, binding, or label inside an
/// entity's tree digest (`08` §9.2 rule 4: "a local by the place of its
/// declaring name").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LocalPlace {
    /// Written in the entity's file (outside macro expansion): byte offset of
    /// the declaring name token relative to the entity's first byte (mapped
    /// through the caller's optional offset map for post-image comparison).
    Written { offset: u32 },
    /// Declared inside a macro expansion: invocation extent relative to the
    /// entity's first byte, plus the spelling byte offset of the name token
    /// inside its defining file so multiple locals from one macro stay distinct.
    Macro { inv_offset: u32, inv_len: u32, spelling_offset: u32 },
    /// Compiler-synthesised or locationless local (e.g. range-`for` `__range` /
    /// `__begin` / `__end`, coroutine `__promise`, unnamed parameter): anchored
    /// by the owning construct's relative offset (if any) and fixed role slot.
    Implicit { anchor_offset: u32, slot: u32 },
}

/// Converts Kiln's `ValueCategory` to our compact wire tag.
pub(crate) const fn value_category_tag(v: ValueCategory) -> ValueCategoryTag {
    match v {
        ValueCategory::LValue => ValueCategoryTag::LValue,
        ValueCategory::XValue => ValueCategoryTag::XValue,
        ValueCategory::PRValue => ValueCategoryTag::PrValue,
    }
}

/// Whether `e` is an `ImplicitCastExpr(LValueToRValue)` whose converted type is
/// a scalar type (`08` §4.3 & §9.2 rule 5: absorbed into a direct child
/// expression hole).
pub(crate) fn is_lvalue_to_rvalue_scalar(ast: &Ast, e: ExprId) -> bool {
    let n = ast.exprs.get(e);
    if n.kind() != ExprKind::ImplicitCastExpr {
        return false;
    }
    if CastKind::from_u8(n.aux()) != Some(CastKind::LValueToRValue) {
        return false;
    }
    is_scalar_type(ast, n.ty())
}

/// Whether `q`'s canonical type is a scalar type (arithmetic, enumeration,
/// pointer, member pointer, `std::nullptr_t`; not class or array).
fn is_scalar_type(ast: &Ast, q: QualType) -> bool {
    matches!(
        ast.types.canonical_kind(q),
        TypeKind::Builtin
            | TypeKind::BitInt
            | TypeKind::Enum
            | TypeKind::Pointer
            | TypeKind::MemberPointer
    )
}

/// Whether expression `e` is a **written** node as opposed to compiler-implicit
/// (`kiln/spec/ast.md` §21.2, `08` §9.2 tie rule 1). Every `ExprKind` variant
/// is listed explicitly (`spec/digest.md` §13 obligation 2).
#[allow(clippy::too_many_lines, reason = "exhaustive match over all 97 ExprKind variants")]
pub(crate) fn is_expr_written(ast: &Ast, e: ExprId) -> bool {
    let n = ast.exprs.get(e);
    match n.kind() {
        // Implicit wrappers and nothing-written kinds (§21.2).
        ExprKind::ImplicitCastExpr
        | ExprKind::MaterializeTemporaryExpr
        | ExprKind::CXXBindTemporaryExpr
        | ExprKind::ExprWithCleanups
        | ExprKind::ConstantExpr
        | ExprKind::CXXStdInitializerListExpr
        | ExprKind::CXXDefaultArgExpr
        | ExprKind::CXXDefaultInitExpr
        | ExprKind::ImplicitValueInitExpr
        | ExprKind::NoInitExpr
        | ExprKind::ArrayInitIndexExpr
        | ExprKind::ArrayInitLoopExpr
        | ExprKind::OpaqueValueExpr => false,
        // Conditionally implicit kinds (§21.2).
        ExprKind::CoawaitExpr => !ast.exprs.coawait_is_implicit(e),
        ExprKind::CXXThisExpr => !ast.exprs.this_is_implicit(e),
        ExprKind::CXXFoldExpr => ast.exprs.end_loc(e) != Some(n.loc()),
        ExprKind::DeclRefExpr => {
            let d = ast.decls.get(ast.exprs.decl(e));
            !(d.kind() == DeclKind::Var && d.has(DeclFlags::IMPLICIT))
        }
        ExprKind::InitListExpr => {
            !n.has(ExprFlags::DESIGNATED) && ast.exprs.end_loc(e) != Some(n.loc())
        }
        ExprKind::CXXConstructExpr => ast.exprs.end_loc(e).is_some(),
        ExprKind::CallExpr | ExprKind::CXXMemberCallExpr => {
            ast.exprs.end_loc(e) != Some(n.loc()) || ast.is_udl_call(e)
        }
        // Always written expression kinds.
        ExprKind::IntegerLiteral
        | ExprKind::FloatingLiteral
        | ExprKind::CharacterLiteral
        | ExprKind::StringLiteral
        | ExprKind::CXXBoolLiteralExpr
        | ExprKind::CXXNullPtrLiteralExpr
        | ExprKind::ImaginaryLiteral
        | ExprKind::GNUNullExpr
        | ExprKind::MemberExpr
        | ExprKind::UnaryOperator
        | ExprKind::BinaryOperator
        | ExprKind::CompoundAssignOperator
        | ExprKind::ConditionalOperator
        | ExprKind::BinaryConditionalOperator
        | ExprKind::ArraySubscriptExpr
        | ExprKind::ParenExpr
        | ExprKind::CXXOperatorCallExpr
        | ExprKind::CStyleCastExpr
        | ExprKind::CXXFunctionalCastExpr
        | ExprKind::CXXStaticCastExpr
        | ExprKind::CXXConstCastExpr
        | ExprKind::CXXReinterpretCastExpr
        | ExprKind::CXXDynamicCastExpr
        | ExprKind::BuiltinBitCastExpr
        | ExprKind::UserDefinedLiteral
        | ExprKind::EmbedExpr
        | ExprKind::UnresolvedMemberExpr
        | ExprKind::CXXReflectExpr
        | ExprKind::CXXSpliceExpr
        | ExprKind::RecoveryExpr
        | ExprKind::DesignatedInitExpr
        | ExprKind::CXXTemporaryObjectExpr
        | ExprKind::CXXInheritedCtorInitExpr
        | ExprKind::CXXScalarValueInitExpr
        | ExprKind::CXXParenListInitExpr
        | ExprKind::CompoundLiteralExpr
        | ExprKind::DesignatedInitUpdateExpr
        | ExprKind::CXXNewExpr
        | ExprKind::CXXDeleteExpr
        | ExprKind::CXXPseudoDestructorExpr
        | ExprKind::CXXThrowExpr
        | ExprKind::CXXRewrittenBinaryOperator
        | ExprKind::ParenListExpr
        | ExprKind::UnresolvedLookupExpr
        | ExprKind::DependentScopeDeclRefExpr
        | ExprKind::CXXDependentScopeMemberExpr
        | ExprKind::SubstNonTypeTemplateParmExpr
        | ExprKind::SubstNonTypeTemplateParmPackExpr
        | ExprKind::FunctionParmPackExpr
        | ExprKind::SizeOfPackExpr
        | ExprKind::RequiresExpr
        | ExprKind::ConceptSpecializationExpr
        | ExprKind::LambdaExpr
        | ExprKind::PackExpansionExpr
        | ExprKind::PackIndexingExpr
        | ExprKind::CXXUnresolvedConstructExpr
        | ExprKind::CXXExpansionSelectExpr
        | ExprKind::IntegerPackExpr
        | ExprKind::PredefinedExpr
        | ExprKind::SourceLocExpr
        | ExprKind::CXXNoexceptExpr
        | ExprKind::CXXTypeidExpr
        | ExprKind::UnaryExprOrTypeTraitExpr
        | ExprKind::TypeTraitExpr
        | ExprKind::ArrayTypeTraitExpr
        | ExprKind::ExpressionTraitExpr
        | ExprKind::OffsetOfExpr
        | ExprKind::DependentCoawaitExpr
        | ExprKind::CoyieldExpr
        | ExprKind::StmtExpr
        | ExprKind::AddrLabelExpr
        | ExprKind::ChooseExpr
        | ExprKind::VAArgExpr
        | ExprKind::AtomicExpr
        | ExprKind::ShuffleVectorExpr
        | ExprKind::ConvertVectorExpr
        | ExprKind::ExtVectorElementExpr
        | ExprKind::PseudoObjectExpr
        | ExprKind::GenericSelectionExpr => true,
    }
}

/// Whether statement `st` is written (`CoroutineBodyStmt` is an implicit
/// wrapper around its written `body`). Every `StmtKind` variant is listed
/// explicitly (`spec/digest.md` §13 obligation 2).
pub(crate) fn is_stmt_written(ast: &Ast, st: StmtId) -> bool {
    let n = ast.stmts.get(st);
    match n.kind() {
        StmtKind::CoroutineBodyStmt => false,
        StmtKind::CoreturnStmt => n.aux() & 1 == 0,
        StmtKind::CompoundStmt
        | StmtKind::DeclStmt
        | StmtKind::ExprStmt
        | StmtKind::NullStmt
        | StmtKind::BreakStmt
        | StmtKind::ContinueStmt
        | StmtKind::IfStmt
        | StmtKind::SwitchStmt
        | StmtKind::CaseStmt
        | StmtKind::DefaultStmt
        | StmtKind::WhileStmt
        | StmtKind::DoStmt
        | StmtKind::ForStmt
        | StmtKind::ReturnStmt
        | StmtKind::LabelStmt
        | StmtKind::GotoStmt
        | StmtKind::IndirectGotoStmt
        | StmtKind::AttributedStmt
        | StmtKind::CXXForRangeStmt
        | StmtKind::CXXExpansionStmt
        | StmtKind::CXXTryStmt
        | StmtKind::CXXCatchStmt
        | StmtKind::GCCAsmStmt
        | StmtKind::ContractAssertStmt => true,
    }
}

/// Helper for computing file-relative extents of expressions, statements,
/// declarations, and synthetic argument lists for one entity.
pub(crate) struct ExtentCtx<'a> {
    pub ast: &'a Ast,
    pub sm: &'a SourceManager,
    pub tokens: Tokens<'a>,
    pub expr_extents: &'a ExprExtents<'a>,
    pub base_file: Option<FileId>,
    pub base_offset: u32,
}

impl ExtentCtx<'_> {
    /// Determines `(base_file, base_offset)` for an entity read from `decl`
    /// (falling back to the pattern declaration for instantiations, KS9).
    pub(crate) fn entity_base(
        ast: &Ast,
        sm: &SourceManager,
        decl: DeclId,
    ) -> (Option<FileId>, u32) {
        // For an instantiation (KS9), extents live in the pattern's file;
        // follow `instantiated_from` / `spec_info` to find the pattern's base.
        let origin = pattern_origin(ast, decl);
        let candidates = [origin, decl];
        for d in candidates {
            if let Some(ext) = ast.decl_extent(d)
                && ext.full.lo.is_valid()
                && let Some((f, off)) = file_offset(sm, ext.full.lo)
            {
                return (Some(f), off);
            }
            if let Some(&begin) = ast.decls.cold.begin_loc.get(d)
                && begin.is_valid()
                && let Some((f, off)) = file_offset(sm, begin)
            {
                return (Some(f), off);
            }
            let loc = ast.decls.get(d).loc();
            if loc.is_valid()
                && let Some((f, off)) = file_offset(sm, loc)
            {
                return (Some(f), off);
            }
        }
        (None, 0)
    }

    /// Converts an absolute `(file, lo, hi)` range to a [`RelExtent`] relative
    /// to `(self.base_file, self.base_offset)`.
    pub(crate) fn to_rel(
        &self,
        file: FileId,
        lo: u32,
        hi: u32,
        macro_expanded: bool,
    ) -> Option<RelExtent> {
        let base_file = self.base_file?;
        if file != base_file || lo < self.base_offset || hi < lo {
            return None;
        }
        Some(RelExtent {
            offset: lo - self.base_offset,
            len: hi - lo,
            macro_expanded,
            scanned: false,
        })
    }

    /// Converts a token pair `(first, last)` (token starts) to a [`RelExtent`].
    pub(crate) fn tokens_to_rel(&self, first: Loc, last: Loc) -> Option<RelExtent> {
        if !first.is_valid() || !last.is_valid() {
            return None;
        }
        let macro_expanded = first.is_macro() || last.is_macro();
        let (file, lo, hi) = slip_kiln::kiln::lex::token_range_split(
            self.sm,
            self.tokens.interner(),
            first,
            last,
            self.tokens.lex_options(),
            &self.ast.split_greaters,
        )?;
        if self.sm.is_written_in_scratch_space(self.sm.loc(file, lo)) {
            return None;
        }
        self.to_rel(file, lo, hi, macro_expanded)
    }

    /// Converts a pre-measured token span `[lo, hi)` (end exclusive) to a [`RelExtent`].
    pub(crate) fn span_to_rel(&self, span: Span) -> Option<RelExtent> {
        if !span.lo.is_valid() || !span.hi.is_valid() || span.lo == span.hi {
            return None;
        }
        let macro_expanded = span.lo.is_macro() || span.hi.is_macro();
        let (file, lo, hi) = self.sm.editable_file_range(span)?;
        if lo >= hi || self.sm.is_written_in_scratch_space(self.sm.loc(file, lo)) {
            return None;
        }
        self.to_rel(file, lo, hi, macro_expanded)
    }

    /// Relative extent of expression `e` (`ExprExtents` from Kiln §21).
    ///
    /// For a written expression expanded from a macro body whose tokens do not
    /// span the full macro body (so `editable_file_range` returns `None`),
    /// returns the written macro invocation's extent with `macro_expanded = true`
    /// (`08` §9.2: "for a node from a macro expansion, the extent of the written
    /// invocation or argument that spells it, and a flag").
    pub(crate) fn expr_extent(&self, e: ExprId) -> Option<RelExtent> {
        if let Some((first, last)) = self.expr_extents.written_extent(e)
            && let Some(rel) = self.tokens_to_rel(first, last)
        {
            return Some(rel);
        }
        let loc = self.ast.exprs.get(e).loc();
        if loc.is_macro() && is_expr_written(self.ast, e) {
            let sp = self.sm.expansion_span(loc);
            if sp.lo.is_valid()
                && sp.hi.is_valid()
                && let Some((file, lo)) = self.sm.offset_of(sp.lo)
                && let Some((file_hi, hi)) = self.sm.offset_of(sp.hi)
                && file == file_hi
                && lo < hi
                && !self.sm.is_written_in_scratch_space(sp.lo)
            {
                return self.to_rel(file, lo, hi, true);
            }
        }
        None
    }

    /// Relative extent of the synthetic `ParamList` child of function
    /// declaration `fn_decl`, spanning from its opening `(` through its
    /// matching closing `)` (WA6: handles empty `f()`, `f() const`,
    /// `f() noexcept`, trailing return `auto f() -> T`, ctor init lists
    /// `S() : m(1)`, attributes, `requires`, `operator()()`, and insertions
    /// after the last parameter `f(int x|)`).
    pub(crate) fn param_list_extent(
        &self,
        fn_decl: DeclId,
        param_extents: &[Option<RelExtent>],
    ) -> Option<RelExtent> {
        let fallback = || {
            let mut min_lo = u32::MAX;
            let mut max_hi = 0u32;
            let mut any_macro = false;
            for ext in param_extents.iter().flatten() {
                min_lo = min_lo.min(ext.offset);
                max_hi = max_hi.max(ext.end());
                any_macro |= ext.macro_expanded;
            }
            (min_lo < max_hi).then(|| RelExtent {
                offset: min_lo,
                len: max_hi - min_lo,
                macro_expanded: any_macro,
                scanned: false,
            })
        };

        let origin = pattern_origin(self.ast, fn_decl);
        let node = self.ast.decls.get(origin);
        // A lambda's call operator without explicit `(...)` has no written parameter list.
        if let Some(lid) = self.ast.call_op_lambda(origin) {
            let lam = self.ast.exprs.lambdas.get(lid);
            if !lam.explicit_params {
                return fallback();
            }
            // With explicit params, scan from `rbracket` (`]`) forward to the
            // matching `(...)` (skipping any optional `<template-params>`).
            if let Some(base_file) = self.base_file
                && let Some(rb) = self.tokens_to_rel(lam.rbracket, lam.rbracket)
                && !rb.macro_expanded
                && let Some((open_pos, close_end)) =
                    self.scan_param_parens(base_file, self.base_offset + rb.end(), false)
                && self.parens_cover_params(open_pos, close_end, param_extents)
            {
                return scanned(self.to_rel(base_file, open_pos, close_end, false));
            }
            return fallback();
        }
        if node.has(DeclFlags::IMPLICIT) {
            return fallback();
        }
        let Some(base_file) = self.base_file else {
            return fallback();
        };

        let is_call_op = matches!(
            self.ast.names.view(node.name()),
            DeclNameView::Operator(OverloadedOperator::Call)
        );
        // Prefer `decl_extent.name` end when recorded (not macro); otherwise start
        // after `DeclNode::loc()`.
        let (scan_from, skip_call_op_parens) = if let Some(de) = self.ast.decl_extent(origin)
            && de.name.lo.is_valid()
            && de.name.hi.is_valid()
            && let Some(name_rel) = self.span_to_rel(de.name)
            && !name_rel.macro_expanded
        {
            let name_end = self.base_offset + name_rel.end();
            let name_text = self.sm.text(base_file);
            let name_slice =
                name_text.get((self.base_offset + name_rel.offset) as usize..name_end as usize);
            let already_past_call_parens = name_slice.is_some_and(|t| t.trim_end().ends_with(')'));
            (name_end, is_call_op && !already_past_call_parens)
        } else if let Some(loc_rel) = self.tokens_to_rel(node.loc(), node.loc())
            && !loc_rel.macro_expanded
        {
            (self.base_offset + loc_rel.end(), is_call_op)
        } else {
            return fallback();
        };

        if let Some((open_pos, close_end)) =
            self.scan_param_parens(base_file, scan_from, skip_call_op_parens)
            && self.parens_cover_params(open_pos, close_end, param_extents)
        {
            return scanned(self.to_rel(base_file, open_pos, close_end, false));
        }
        fallback()
    }

    fn parens_cover_params(
        &self,
        open_pos: u32,
        close_end: u32,
        param_extents: &[Option<RelExtent>],
    ) -> bool {
        for ext in param_extents.iter().flatten() {
            if ext.macro_expanded {
                continue;
            }
            let p_lo = self.base_offset + ext.offset;
            let p_hi = self.base_offset + ext.end();
            if p_lo < open_pos || p_hi > close_end {
                return false;
            }
        }
        true
    }

    /// Scans forward from `from` in `file` for a function parameter list's
    /// balanced `(...)`, skipping any template-id `<...>` and (when
    /// `skip_call_op_parens` is true) the `()` of `operator()`. Stops if `{`
    /// or `;` is reached before `(`.
    fn scan_param_parens(
        &self,
        file: FileId,
        from: u32,
        mut skip_call_op_parens: bool,
    ) -> Option<(u32, u32)> {
        let len = u32::try_from(self.sm.text(file).len()).ok()?;
        if from >= len {
            return None;
        }
        let mut opts = self.tokens.lex_options();
        opts.keep_comments = false;
        let base = self.sm.loc(file, 0);
        let mut lx =
            Lexer::new_in_range(self.sm, self.tokens.interner(), file, from..len, base, opts);
        lx.set_mode(LexMode::Normal);

        let mut angle_depth = 0u32;
        let mut open_pos: Option<u32> = None;
        let mut paren_depth = 0u32;
        for _ in 0..4096 {
            let tok = lx.next();
            if tok.kind == TokKind::Eof {
                return None;
            }
            if open_pos.is_none() {
                match tok.kind {
                    TokKind::Punct(Punct::Less) => {
                        angle_depth += 1;
                    }
                    TokKind::Punct(Punct::Greater) => {
                        angle_depth = angle_depth.saturating_sub(1);
                    }
                    TokKind::Punct(Punct::GreaterGreater) => {
                        angle_depth = angle_depth.saturating_sub(2);
                    }
                    TokKind::Punct(Punct::LBrace | Punct::Semi) if angle_depth == 0 => {
                        return None;
                    }
                    TokKind::Punct(Punct::LParen) if angle_depth == 0 => {
                        if skip_call_op_parens {
                            skip_call_op_parens = false;
                            // Skip the matching `)` of `operator()`.
                            let mut skip = 1u32;
                            for _ in 0..16 {
                                let t2 = lx.next();
                                match t2.kind {
                                    TokKind::Eof => return None,
                                    TokKind::Punct(Punct::LParen) => skip += 1,
                                    TokKind::Punct(Punct::RParen) => {
                                        skip -= 1;
                                        if skip == 0 {
                                            break;
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            continue;
                        }
                        open_pos = self.sm.same_entry_distance(base, tok.span.lo);
                        paren_depth = 1;
                    }
                    _ => {}
                }
            } else {
                match tok.kind {
                    TokKind::Punct(Punct::LParen) => paren_depth += 1,
                    TokKind::Punct(Punct::RParen) => {
                        paren_depth -= 1;
                        if paren_depth == 0 {
                            let close_end = self.sm.same_entry_distance(base, tok.span.hi)?;
                            return Some((open_pos?, close_end));
                        }
                    }
                    _ => {}
                }
            }
        }
        None
    }

    /// Relative extent of one `CtorInit` (`m(v + 1)`, `m{v}`, `Base(x)`):
    /// starts at `ci_loc` (the member/base name) and extends through the
    /// closing `)` or `}` of its initialiser (WA6).
    pub(crate) fn ctor_init_extent(
        &self,
        ci_loc: Loc,
        init_bounds: Option<(u32, u32)>,
        init_macro: bool,
    ) -> Option<RelExtent> {
        let name_rel = self.tokens_to_rel(ci_loc, ci_loc);
        let (mut lo, mut hi, macro_expanded) = match (name_rel, init_bounds) {
            (Some(nr), Some((b_lo, b_hi))) => {
                (nr.offset.min(b_lo), nr.end().max(b_hi), nr.macro_expanded || init_macro)
            }
            (Some(nr), None) => (nr.offset, nr.end(), nr.macro_expanded || init_macro),
            (None, Some((b_lo, b_hi))) => (b_lo, b_hi, init_macro),
            (None, None) => return None,
        };
        let mut scanned = false;
        if !macro_expanded
            && let Some(base_file) = self.base_file
            && let Some(nr) = name_rel
            && let Some((_, close_end)) =
                self.scan_balanced_delim(base_file, self.base_offset + nr.end())
        {
            let rel_end = close_end.saturating_sub(self.base_offset);
            if rel_end > hi {
                hi = rel_end;
                scanned = true;
            }
        }
        let _ = &mut lo;
        Some(RelExtent { offset: lo, len: hi - lo, macro_expanded, scanned })
    }

    /// Scans forward from `from` for the next `(` or `{` (skipping `<...>`
    /// template args on a base class initialiser like `Base<int>(x)`) and
    /// returns `(open_pos, close_end)` of its balanced delimiter pair.
    fn scan_balanced_delim(&self, file: FileId, from: u32) -> Option<(u32, u32)> {
        let len = u32::try_from(self.sm.text(file).len()).ok()?;
        if from >= len {
            return None;
        }
        let mut opts = self.tokens.lex_options();
        opts.keep_comments = false;
        let base = self.sm.loc(file, 0);
        let mut lx =
            Lexer::new_in_range(self.sm, self.tokens.interner(), file, from..len, base, opts);
        lx.set_mode(LexMode::Normal);

        let mut angle_depth = 0u32;
        let mut open_kind: Option<Punct> = None;
        let mut open_pos: Option<u32> = None;
        let mut depth = 0u32;
        for _ in 0..4096 {
            let tok = lx.next();
            if tok.kind == TokKind::Eof {
                return None;
            }
            if open_kind.is_none() {
                match tok.kind {
                    TokKind::Punct(Punct::Less) => angle_depth += 1,
                    TokKind::Punct(Punct::Greater) => angle_depth = angle_depth.saturating_sub(1),
                    TokKind::Punct(Punct::GreaterGreater) => {
                        angle_depth = angle_depth.saturating_sub(2);
                    }
                    TokKind::Punct(Punct::Comma | Punct::Semi) if angle_depth == 0 => {
                        return None;
                    }
                    TokKind::Punct(p @ (Punct::LParen | Punct::LBrace)) if angle_depth == 0 => {
                        open_kind = Some(p);
                        open_pos = self.sm.same_entry_distance(base, tok.span.lo);
                        depth = 1;
                    }
                    _ => {}
                }
            } else {
                let (o, c) = match open_kind {
                    Some(Punct::LParen) => (Punct::LParen, Punct::RParen),
                    Some(Punct::LBrace) => (Punct::LBrace, Punct::RBrace),
                    _ => return None,
                };
                if tok.kind == TokKind::Punct(o) {
                    depth += 1;
                } else if tok.kind == TokKind::Punct(c) {
                    depth -= 1;
                    if depth == 0 {
                        let close_end = self.sm.same_entry_distance(base, tok.span.hi)?;
                        return Some((open_pos?, close_end));
                    }
                }
            }
        }
        None
    }

    /// Relative extent of the synthetic `ArgList` child of a call or
    /// construction expression (from `(` or `{` after the callee/type to the
    /// closing `)` or `}`).
    pub(crate) fn arg_list_extent(
        &self,
        call: ExprId,
        callee_extent: Option<RelExtent>,
        arg_extents: &[Option<RelExtent>],
    ) -> Option<RelExtent> {
        let base_file = self.base_file?;
        let end_loc = self.ast.exprs.end_loc(call)?;
        let end_rel = self.tokens_to_rel(end_loc, end_loc)?;
        let end_byte = self.base_offset + end_rel.end();
        let macro_expanded = end_rel.macro_expanded;

        // If we have a non-macro file range for the closing token and a callee
        // or call start before it, locate the opening `(` or `{` right after
        // the callee (or before the first arg).
        if !macro_expanded {
            let search_from = callee_extent
                .map(|c| self.base_offset + c.end())
                .or_else(|| self.expr_extent(call).map(|c| self.base_offset + c.offset));
            if let Some(from) = search_from
                && from < end_byte
                && let Some(open_pos) =
                    self.find_next_punct(base_file, from, end_byte, &[Punct::LParen, Punct::LBrace])
            {
                return scanned(self.to_rel(base_file, open_pos, end_byte, false));
            }
        }
        // Fallback: union of argument extents (or closing token if empty).
        let mut min_lo = u32::MAX;
        let mut max_hi = 0u32;
        let mut any_macro = macro_expanded;
        for ext in arg_extents.iter().flatten() {
            min_lo = min_lo.min(ext.offset);
            max_hi = max_hi.max(ext.end());
            any_macro |= ext.macro_expanded;
        }
        if min_lo < max_hi {
            Some(RelExtent {
                offset: min_lo,
                len: max_hi - min_lo,
                macro_expanded: any_macro,
                scanned: false,
            })
        } else {
            Some(end_rel)
        }
    }

    /// The index in `ds`, a declarator group's declarations, of its first
    /// declarator (WP-185 fix round 6, the audit's WE-E1b note): the first
    /// declaration whose `own` extent ends after the group's shared
    /// decl-specifier prefix, `[full.lo, specs_end)` of Kiln's declaration
    /// extent table (`DeclExtent::prefix`); a tag the prefix defines
    /// (`struct L { int m; } const a{}, b{};`) is spelled inside it. Ends
    /// are compared as offsets in the expansion file, so a prefix or a
    /// declarator spelled by a macro compares by its invocation.
    pub(crate) fn group_first_declarator(&self, ds: &[DeclId]) -> GroupFirst {
        self.group_first_recorded(ds).unwrap_or(GroupFirst::Unrecorded)
    }

    /// [`Self::group_first_declarator`]; `None` where a record is missing.
    fn group_first_recorded(&self, ds: &[DeclId]) -> Option<GroupFirst> {
        let row = |d: DeclId| self.ast.decl_extent(pattern_origin(self.ast, d));
        let specs_end =
            ds.iter().find_map(|&d| row(d).map(|de| de.specs_end).filter(|l| l.is_valid()))?;
        let (file, end) = file_offset(self.sm, specs_end)?;
        for (i, &d) in ds.iter().enumerate() {
            let de = row(d)?;
            if !de.own.hi.is_valid() {
                return None;
            }
            let (own_file, own_end) = file_offset(self.sm, de.own.hi)?;
            if own_file != file {
                return None;
            }
            if own_end > end {
                return Some(GroupFirst::At(i));
            }
        }
        Some(GroupFirst::AllInPrefix)
    }

    /// Whether [`Self::decl_extent`] of `d` comes from Kiln's declaration
    /// extent table (and not from its fallback, which spans from the
    /// declaration's first token to its declarator's end and its children:
    /// the extent of an instantiated declaration whose pattern origin is
    /// not its written pattern, such as a member template of a class
    /// template specialisation). Debug-build placement check only.
    #[cfg(debug_assertions)]
    pub(crate) fn decl_extent_from_table(&self, d: DeclId, use_own: bool) -> bool {
        self.decl_extent_src(d, use_own, None).1 != DeclExtentSrc::Fallback
    }

    /// Relative extent of declaration `d` (`own` for a local declarator inside
    /// a multi-declarator `DeclStmt`, `full` otherwise).
    pub(crate) fn decl_extent(
        &self,
        d: DeclId,
        use_own: bool,
        children_bounds: Option<(u32, u32)>,
    ) -> Option<RelExtent> {
        self.decl_extent_src(d, use_own, children_bounds).0
    }

    /// [`Self::decl_extent`] and where it comes from (WP-185 fix round 4,
    /// `spec/digest.md` §15.5 rules (a) and (b)).
    pub(crate) fn decl_extent_src(
        &self,
        d: DeclId,
        use_own: bool,
        children_bounds: Option<(u32, u32)>,
    ) -> (Option<RelExtent>, DeclExtentSrc) {
        // Use the declaration-extent table when recorded.
        let origin = pattern_origin(self.ast, d);
        for cand in [origin, d] {
            if let Some(de) = self.ast.decl_extent(cand) {
                let span = if use_own && de.own.lo.is_valid() { de.own } else { de.full };
                if let Some(rel) = self.span_to_rel(span) {
                    let src = if cand == d { DeclExtentSrc::Own } else { DeclExtentSrc::Pattern };
                    return (Some(rel), src);
                }
            }
        }
        (self.decl_extent_fallback(origin, children_bounds), DeclExtentSrc::Fallback)
    }

    /// The fallback of [`Self::decl_extent_src`] for `origin`, a
    /// declaration with no entry in Kiln's table.
    fn decl_extent_fallback(
        &self,
        origin: DeclId,
        children_bounds: Option<(u32, u32)>,
    ) -> Option<RelExtent> {
        // Fallback without `-fkiln-decl-extents`: `begin_loc` (or `loc`) to
        // closing brace / `declarator_end` / children end (no `;`, below).
        let cand = origin;
        let start_loc = self
            .ast
            .decls
            .cold
            .begin_loc
            .get(cand)
            .copied()
            .filter(|l| l.is_valid())
            .unwrap_or_else(|| self.ast.decls.get(cand).loc());
        let start_rel = self.tokens_to_rel(start_loc, start_loc)?;
        let mut hi = start_rel.end();
        let mut macro_expanded = start_rel.macro_expanded;

        if let Some(name_rel) =
            self.tokens_to_rel(self.ast.decls.get(cand).loc(), self.ast.decls.get(cand).loc())
        {
            hi = hi.max(name_rel.end());
            macro_expanded |= name_rel.macro_expanded;
        }
        if let Some(&end_loc) = self.ast.decls.cold.declarator_end.get(cand)
            && let Some(end_rel) = self.tokens_to_rel(end_loc, end_loc)
        {
            hi = hi.max(end_rel.end());
            macro_expanded |= end_rel.macro_expanded;
        }
        let mut lo = start_rel.offset;
        if let Some((c_lo, c_hi)) = children_bounds {
            lo = lo.min(c_lo);
            hi = hi.max(c_hi);
        }
        // No `;`: a declaration with a row in Kiln's table ends at it
        // (`DeclExtent::full`, `DeclEnd::semi`); one without has no record of
        // it, and Slip does not look for it in the bytes (WP-185 fix round
        // 6). This extent is never a hole (§15.5 rule (a)).
        Some(RelExtent { offset: lo, len: hi - lo, macro_expanded, scanned: false })
    }

    /// Relative extent of statement `st` given the union of its children's
    /// relative bounds.
    #[allow(clippy::too_many_lines, reason = "exhaustive match over all 26 StmtKind variants")]
    pub(crate) fn stmt_extent(
        &self,
        st: StmtId,
        children_bounds: Option<(u32, u32)>,
    ) -> Option<RelExtent> {
        let n = *self.ast.stmts.get(st);
        let kind = n.kind();
        if kind == StmtKind::CoroutineBodyStmt {
            return children_bounds.map(|(lo, hi)| RelExtent {
                offset: lo,
                len: hi - lo,
                macro_expanded: false,
                scanned: false,
            });
        }
        if kind == StmtKind::CompoundStmt {
            let rbrace = self.ast.stmts.rbrace(st);
            if let Some(rel) = self.tokens_to_rel(n.loc(), rbrace) {
                return Some(rel);
            }
        }
        if kind == StmtKind::NullStmt {
            return self.tokens_to_rel(n.loc(), n.loc());
        }
        if kind == StmtKind::DeclStmt {
            let ds = self.ast.lists.get(self.ast.stmts.decl_stmt_decls(st));
            if let Some(&raw_first) = ds.first()
                && let Some(first_d) = DeclId::from_raw(raw_first)
            {
                if let Some(de) = self.ast.decl_extent(pattern_origin(self.ast, first_d))
                    && let Some(rel) = self.span_to_rel(de.full)
                {
                    return Some(rel);
                }
                // No table extent for the declaration (an instantiated local
                // with no link to its pattern): what the scan below finds is
                // a fallback (the first token, or its children's fallbacks),
                // and a hole over it would hide the rest of the statement
                // (§15.5 rule a).
                return None;
            }
        }

        // Start of statement: keyword or first child's start.
        let start_tok = if matches!(kind, StmtKind::ExprStmt | StmtKind::DeclStmt) {
            None
        } else {
            self.tokens_to_rel(n.loc(), n.loc())
        };
        let (mut lo, mut hi, mut macro_expanded) = match (start_tok, children_bounds) {
            (Some(s), Some((c_lo, c_hi))) => {
                (s.offset.min(c_lo), s.end().max(c_hi), s.macro_expanded)
            }
            (Some(s), None) => (s.offset, s.end(), s.macro_expanded),
            (None, Some((c_lo, c_hi))) => {
                // Check if the statement's own loc is a macro expansion.
                let mac = n.loc().is_macro();
                (c_lo, c_hi, mac)
            }
            (None, None) => {
                let s = self.tokens_to_rel(n.loc(), n.loc())?;
                (s.offset, s.end(), s.macro_expanded)
            }
        };

        // `do { ... } while (cond);` ends at `do_rparen` + `;`.
        if kind == StmtKind::DoStmt
            && let Some(rp) =
                self.tokens_to_rel(self.ast.stmts.do_rparen(st), self.ast.stmts.do_rparen(st))
        {
            hi = hi.max(rp.end());
            macro_expanded |= rp.macro_expanded;
        }
        // `asm(...);` ends at `rparen` + `;`.
        if kind == StmtKind::GCCAsmStmt {
            let rp = self.ast.stmts.asm_data(st).rparen;
            if let Some(rp_rel) = self.tokens_to_rel(rp, rp) {
                hi = hi.max(rp_rel.end());
                macro_expanded |= rp_rel.macro_expanded;
            }
        }
        // `goto label;` ends at the label identifier + `;`.
        if kind == StmtKind::GotoStmt {
            let lbl = self.ast.stmts.label_decl(st);
            let lbl_loc = self.ast.decls.get(lbl).loc();
            // Only extend if label loc is the goto's operand (not the label's
            // own definition elsewhere); find next identifier + `;` after `goto`.
            let _ = lbl_loc;
            // Kiln records no place of a `goto`'s label: the label and `;`
            // are found by scanning, so the extent is scanned (§15.5 rule
            // (g)); without them it would leave out the label, a fact of
            // the node.
            if !macro_expanded
                && let Some(base_file) = self.base_file
                && let Some(semi_end) =
                    self.scan_to_semicolon_after(base_file, self.base_offset + hi, 2)
            {
                hi = semi_end - self.base_offset;
                return Some(RelExtent { offset: lo, len: hi - lo, macro_expanded, scanned: true });
            }
            return Some(RelExtent { offset: lo, len: hi - lo, macro_expanded, scanned: true });
        }

        // A statement ending in `;` (an expression statement, `return`,
        // `break`, `continue`, `do`, `co_return`, `asm`, `contract_assert`)
        // ends at its last token Kiln records, without the `;`: Kiln records
        // no statement's `;`, and Slip does not look for it in the bytes
        // (WP-185 fix round 6, the audit's second readers). The `;` spells
        // no fact of the node, so the extent still holds every fact the node
        // hashes; a range over the statement and its `;` is a run of the
        // list it is in (§15.5 rule (e)), or refused (rule (d)).

        // For `DeclStmt` without `decl_extent`, also ensure `lo` starts at the
        // statement's own `loc` (the decl-specifier-seq, e.g. `int`).
        if kind == StmtKind::DeclStmt
            && let Some(s) = self.tokens_to_rel(n.loc(), n.loc())
        {
            lo = lo.min(s.offset);
            macro_expanded |= s.macro_expanded;
        }

        Some(RelExtent { offset: lo, len: hi - lo, macro_expanded, scanned: false })
    }

    /// Computes the [`LocalPlace`] of a local declaration `d` (parameter,
    /// variable, structured binding, or label), optionally remapping written
    /// relative byte offsets through `place_map`.
    pub(crate) fn local_place(
        &self,
        d: DeclId,
        slot_fallback: Option<(u32, u32)>,
        place_map: Option<&dyn Fn(u32) -> u32>,
    ) -> LocalPlace {
        let d = self.ast.first(d);
        let origin = pattern_origin(self.ast, d);
        let node = self.ast.decls.get(origin);
        let is_implicit = node.has(DeclFlags::IMPLICIT);

        if !is_implicit {
            // Prefer `decl_extent.name` if recorded, else `DeclNode::loc()`.
            let name_loc = self
                .ast
                .decl_extent(origin)
                .filter(|de| de.name.lo.is_valid())
                .map_or_else(|| node.loc(), |de| de.name.lo);

            if name_loc.is_valid() {
                if name_loc.is_macro() {
                    let spelling_offset =
                        self.sm.offset_of(self.sm.spelling_loc(name_loc)).map_or(0, |(_, o)| o);
                    if let Some(rel) = self.tokens_to_rel(name_loc, name_loc) {
                        let inv_offset = place_map.map_or(rel.offset, |f| f(rel.offset));
                        return LocalPlace::Macro { inv_offset, inv_len: rel.len, spelling_offset };
                    }
                } else if let Some((file, off)) = self.sm.offset_of(name_loc)
                    && self.base_file == Some(file)
                    && off >= self.base_offset
                {
                    let rel = off - self.base_offset;
                    let mapped = place_map.map_or(rel, |f| f(rel));
                    return LocalPlace::Written { offset: mapped };
                }
            }
        }

        // Implicit local (or location outside entity's file): anchor + role slot.
        if let Some((anchor, slot)) = slot_fallback {
            let mapped = place_map.map_or(anchor, |f| f(anchor));
            return LocalPlace::Implicit { anchor_offset: mapped, slot };
        }
        // Parameter fallback: parameter index.
        if let Some(p) = self.ast.decls.param(origin) {
            return LocalPlace::Implicit { anchor_offset: 0, slot: u32::from(p.index) };
        }
        let anchor = file_offset(self.sm, node.loc())
            .filter(|&(f, off)| self.base_file == Some(f) && off >= self.base_offset)
            .map_or(0, |(_, off)| {
                let rel = off - self.base_offset;
                place_map.map_or(rel, |f| f(rel))
            });
        LocalPlace::Implicit { anchor_offset: anchor, slot: 0 }
    }

    /// Scans up to `max_tokens` tokens starting at `from` in `file`; returns
    /// the exclusive end byte offset of `;` if found within that budget.
    fn scan_to_semicolon_after(&self, file: FileId, from: u32, max_tokens: usize) -> Option<u32> {
        let len = u32::try_from(self.sm.text(file).len()).ok()?;
        if from >= len {
            return None;
        }
        let mut opts = self.tokens.lex_options();
        opts.keep_comments = false;
        let base = self.sm.loc(file, 0);
        let mut lx =
            Lexer::new_in_range(self.sm, self.tokens.interner(), file, from..len, base, opts);
        lx.set_mode(LexMode::Normal);
        for _ in 0..max_tokens {
            let tok = lx.next();
            if tok.kind == TokKind::Eof {
                return None;
            }
            if tok.kind == TokKind::Punct(Punct::Semi) {
                return self.sm.same_entry_distance(base, tok.span.hi);
            }
        }
        None
    }

    /// Finds the start byte offset of the first token in `from..to` whose kind
    /// is one of `targets` (ignoring comments).
    fn find_next_punct(&self, file: FileId, from: u32, to: u32, targets: &[Punct]) -> Option<u32> {
        let len = u32::try_from(self.sm.text(file).len()).ok()?;
        let limit = to.min(len);
        if from >= limit {
            return None;
        }
        let mut opts = self.tokens.lex_options();
        opts.keep_comments = false;
        let base = self.sm.loc(file, 0);
        let mut lx =
            Lexer::new_in_range(self.sm, self.tokens.interner(), file, from..limit, base, opts);
        lx.set_mode(LexMode::Normal);
        for _ in 0..64 {
            let tok = lx.next();
            if tok.kind == TokKind::Eof {
                return None;
            }
            if let TokKind::Punct(p) = tok.kind
                && targets.contains(&p)
            {
                return self.sm.same_entry_distance(base, tok.span.lo);
            }
        }
        None
    }
}

/// A declarator group's first declarator, by Kiln's record of where the
/// group's shared prefix ends ([`ExtentCtx::group_first_declarator`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GroupFirst {
    /// The declaration at this index of the group.
    At(usize),
    /// Every declaration lies in the prefix.
    AllInPrefix,
    /// No row of the group records `specs_end`, or a declaration has no
    /// row, or the ends are in different files.
    Unrecorded,
}

/// `ext` marked as found by scanning raw bytes ([`RelExtent::scanned`]).
fn scanned(ext: Option<RelExtent>) -> Option<RelExtent> {
    ext.map(|e| RelExtent { scanned: true, ..e })
}

/// Maps `loc` (file or macro) to its file byte offset in the expansion file.
fn file_offset(sm: &SourceManager, loc: Loc) -> Option<(FileId, u32)> {
    if !loc.is_valid() {
        return None;
    }
    let floc = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    if !floc.is_valid() || sm.is_written_in_scratch_space(floc) {
        return None;
    }
    sm.offset_of(floc)
}

/// Where a declaration's extent comes from ([`ExtentCtx::decl_extent_src`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeclExtentSrc {
    /// Kiln's table entry of the declaration itself.
    Own,
    /// Kiln's table entry of its pattern origin ([`pattern_origin`]): the
    /// pattern's source, which the instantiated node may not hold all of (an
    /// uninstantiated body, initialiser or member).
    Pattern,
    /// No table entry: from the first token to the declarator's end and the
    /// children, which may leave out what the node holds (a return type).
    Fallback,
}

/// Follows `instantiated_from` / `spec_info.from` to the pattern declaration
/// whose written extents govern an instantiation (KS9).
pub(crate) fn pattern_origin(ast: &Ast, mut d: DeclId) -> DeclId {
    for _ in 0..64 {
        if let Some(p) = ast.templates.instantiated_from_map(d)
            && p != d
        {
            d = p;
            continue;
        }
        if let Some((_, info)) = ast.spec_info(d) {
            let pat = ast.template_info(info.from).and_then(|t| t.pattern).unwrap_or(info.from);
            if pat != d {
                d = pat;
                continue;
            }
        }
        if let Some((_, info)) = ast.member_spec_info(d)
            && info.instantiated_from != d
        {
            d = info.instantiated_from;
            continue;
        }
        break;
    }
    d
}
