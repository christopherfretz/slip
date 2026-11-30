//! The type digest (`spec/digest.md` §4.2, `spec/digest-kinds.md` §4.1 to
//! §4.3, §4.5, §4.6): `Quals`, `TypeView`, function types, `Nns`,
//! `TemplateName` and `ArgView`.

use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::{
    ArgView, ExcSpec, ExprOperand, FuncProto, Nns, NoexceptValue, ParamAbi, Quals, TemplateName,
    TypeFlags, TypeOfOperand, TypeView,
};
use slip_kiln::kiln::ast::{ArgListId, ExprId, NnsId, ProfileId, QualType, StmtId, TemplateNameId};
use slip_model::Digest;

use crate::Cause;
use crate::stream::{FlagWord, Stream, TYPE_TAG};
use crate::tables::{
    arg_view, auto_keyword, builtin_type, call_conv, exc_spec, expr_operand, nns, param_abi,
    ref_qual, tag_keyword, template_name, type_of_operand, type_view, unary_transform_kind,
    vector_kind,
};
use crate::walk::{TOO_DEEP, Walk};

/// A type digest and the cause it carries (`spec/digest.md` §10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TypeRef {
    pub digest: Digest,
    pub cause: Option<Cause>,
    /// The type's stream left out a fact its first spelling holds (a
    /// profile's found set, `Walk::left_out`): a key ignores it; a unit
    /// that writes the type and has no spelling of its own for the
    /// operand is `Unaccounted("spelling/<site>")` (`own_spelling.rs`).
    pub spelling: bool,
    /// The type's stream wrote a reference to an entity (`Walk::op_refs`):
    /// a memo hit counts it again, so that whether an operand is written
    /// does not depend on which unit computed the type first
    /// (`operands.rs`, S5).
    pub refs: bool,
}

/// The cause of a variant or field digest-kinds §4.1 says never appears
/// in a canonical type.
const fn sugar(what: &'static str) -> Cause {
    Cause::Unaccounted(what)
}

impl Walk<'_> {
    /// `type`: the type digest of `q`.
    pub(crate) fn write_type(&mut self, s: &mut Stream, q: QualType) {
        let t = self.type_digest(q, false);
        self.absorb_type(s, t, q, None);
    }

    /// Writes type digest `t` of written type `written`: its digest and
    /// cause, and, in a unit stream (outside any key, type and profile
    /// written straight into the unit), adds the left-out facts of
    /// `written` to the unit's list (`own_spelling::left_out_of_type`, digest-
    /// kinds §4.4 "Spellings"). `own_fn`: `written` is the own type of
    /// function declaration `d`, digested without its exception
    /// specification.
    pub(crate) fn absorb_type(
        &mut self,
        s: &mut Stream,
        t: TypeRef,
        written: QualType,
        own_fn: Option<DeclId>,
    ) {
        s.digest(&t.digest).absorb(t.cause);
        if self.unit_level() {
            crate::own_spelling::left_out_of_type(self, s, written, own_fn);
        }
    }

    /// `type?`.
    pub(crate) fn write_type_opt(&mut self, s: &mut Stream, q: Option<QualType>) {
        s.opt(q.is_some());
        if let Some(q) = q {
            self.write_type(s, q);
        }
    }

    /// `type*`, in stored order.
    pub(crate) fn write_types(&mut self, s: &mut Stream, qs: &[QualType]) {
        s.count(qs.len());
        for &q in qs {
            self.write_type(s, q);
        }
    }

    /// The type digest of `q` (digest-kinds §4.1); `no_exc` writes a
    /// function type with the normal form of "no specification" in place
    /// of its own (`DeclNode` `ty-type`). Memoised per parse, or per unit
    /// when the type holds a reference to one of the unit's local
    /// entities (digest §4.2).
    fn lookup_type_memo(&mut self, raw: u32, unit_key: u64, no_exc: bool) -> Option<TypeRef> {
        let memo = if no_exc { &self.type_memo_no_exc } else { &self.type_memo };
        if let Some(&(t, height)) = memo.get(&raw)
            && self.fits_depth(height)
        {
            self.left_out += u64::from(t.spelling);
            self.op_refs += u64::from(t.refs);
            return Some(t);
        }
        if let Some(&(t, height)) = self.unit.types.get(&unit_key)
            && self.fits_depth(height)
        {
            self.unit.local_uses += 1;
            self.left_out += u64::from(t.spelling);
            self.op_refs += u64::from(t.refs);
            return Some(t);
        }
        // A pure abort that may be served here (`pure.rs`).
        let at = (raw, no_exc, self.depth);
        if let Some((t, f)) = self.abort_memo.get(&at)
            && self.pure_serves(f)
        {
            let (t, f) = (*t, f.clone());
            self.pure_hit(&f);
            self.aborts += 1;
            self.max_depth = self.max_depth.max(crate::walk::DEPTH_LIMIT);
            self.left_out += u64::from(t.spelling);
            self.op_refs += u64::from(t.refs);
            return Some(t);
        }
        // The unit's own map: its entries were stored, and are served,
        // while this unit is current, and every computation that puts an
        // entity in progress takes the unit first (`take_unit`), so the
        // sets are the same at both points and the check never fails. It
        // is kept so that every abort hit passes one rule (`pure.rs`).
        if let Some((t, f)) = self.unit.abort_types.get(&at)
            && self.pure_serves(f)
        {
            let (t, f) = (*t, f.clone());
            self.pure_hit(&f);
            self.aborts += 1;
            self.max_depth = self.max_depth.max(crate::walk::DEPTH_LIMIT);
            self.unit.local_uses += 1;
            self.left_out += u64::from(t.spelling);
            self.op_refs += u64::from(t.refs);
            return Some(t);
        }
        None
    }

    #[allow(
        clippy::many_single_char_names,
        reason = "the names of digest-kinds: s stream, d declaration, e entity, n node, q type"
    )]
    pub(crate) fn type_digest(&mut self, q: QualType, no_exc: bool) -> TypeRef {
        // Numbering an owner reads no type (`local.rs`).
        if crate::local::numbering_mode(self) {
            return TypeRef { digest: Digest([0; 32]), cause: None, spelling: false, refs: false };
        }
        let lost = self.lost_sugar(q);
        let mut t = self.type_digest_inner(q, no_exc);
        t.cause = t.cause.or(lost);
        t
    }

    #[allow(
        clippy::many_single_char_names,
        reason = "the names of digest-kinds: s stream, d declaration, e entity, n node, q type"
    )]
    fn type_digest_inner(&mut self, q: QualType, no_exc: bool) -> TypeRef {
        if let Some(t) = self.aligned_sugar_digest(q, no_exc) {
            return t;
        }
        let c = self.ast.types.canonical(q);
        let raw = c.to_raw();
        let unit_key = u64::from(raw) | (u64::from(no_exc) << 32);
        // A friend class template's head writes template parameter depths
        // relative to its own (`Walk::head_depth_base`, WP-126 fix round
        // 2): a type that holds a template parameter is written there
        // without the memos. A type that holds none (neither dependent
        // nor instantiation-dependent, its canonical form) writes no depth,
        // so the memos serve it as anywhere (fix round 3, SF1: a reused
        // non-dependent type was otherwise written once per use).
        let use_memo = self.head_depth_base.is_none()
            || !self.ast.types.flags(c.ty()).intersects(TypeFlags::DEPENDENT_INSTANTIATION);
        if use_memo && let Some(t) = self.lookup_type_memo(raw, unit_key, no_exc) {
            return t;
        }
        let h_mark = self.start_height();
        if !self.enter() {
            let _ = self.finish_height(h_mark);
            return TypeRef {
                digest: Digest([0; 32]),
                cause: Some(TOO_DEEP),
                spelling: false,
                refs: false,
            };
        }
        let aborts = self.aborts;
        let cycle_aborts = self.cycle_aborts;
        let node_aborts = self.node_aborts;
        let uses = self.unit.local_uses;
        let rooted = self.local.self_rooted;
        let left_out = self.left_out;
        let refs = self.op_refs;
        let mark = self.pure_start();
        let mut s = Stream::new();
        // The expression state is the unit's: a memoised type must not
        // depend on it (`Walk::take_expr_state`).
        let expr = self.take_expr_state();
        // A lambda-expression in a type is the type's cause (digest §4.3).
        self.local.in_type += 1;
        self.type_nesting += 1;
        // A type is memoised per parse and names what it holds by value
        // (a template argument), whoever asks (digest §9). Put the
        // unit's local state (holder, scopes, content, generic) aside
        // while writing the type so that a profile's full-walked operand
        // (e.g. `ChooseExpr` holding `__builtin_FUNCTION()`) or a
        // rule-11 `templated_at` check cannot read the unit that asked
        // first and corrupt the parse-wide `type_memo` (WP-106, WP-123).
        self.by_value += 1;
        crate::local::detached(self, |w| w.type_stream(&mut s, c, no_exc));
        self.by_value -= 1;
        self.type_nesting -= 1;
        self.local.in_type -= 1;
        self.unit.expr = expr;
        self.leave();
        let height = self.finish_height(h_mark);
        let filter = self.pure_end(mark, self.aborts == aborts);
        let h = s.finish(TYPE_TAG);
        let h = self.hashed(h);
        let t = TypeRef {
            digest: h.digest,
            cause: h.cause,
            spelling: self.left_out != left_out,
            refs: self.op_refs != refs,
        };
        let used_local = self.unit.local_uses != uses;
        let same_root = self.local.self_rooted == rooted;
        let local = used_local || !same_root;
        if use_memo {
            if self.aborts == aborts {
                if local {
                    self.unit.types.insert(unit_key, (t, height));
                } else if no_exc {
                    self.type_memo_no_exc.insert(raw, (t, height));
                } else {
                    self.type_memo.insert(raw, (t, height));
                }
            } else if self.cycle_aborts == cycle_aborts
                && self.node_aborts == node_aborts
                && same_root
            {
                if used_local {
                    self.unit.abort_types.insert((raw, no_exc, h_mark.1), (t, filter));
                } else {
                    self.abort_memo.insert((raw, no_exc, h_mark.1), (t, filter));
                }
            }
        }
        t
    }

    /// The type digest of `q` when layout reads, through `q`'s sugar, a
    /// typedef that carries an alignment (digest-kinds §4.2 rule 9): the
    /// stream is the tag of `Typedef`, the typedefs met (`ref*`, in the
    /// order of the walk), then the digest of the canonical type. `None`
    /// when no such typedef is met: the canonical type is the digest.
    fn aligned_sugar_digest(&mut self, q: QualType, no_exc: bool) -> Option<TypeRef> {
        if self.ast.types.is_canonical(q.ty()) {
            return None;
        }
        let raw = q.to_raw();
        let found = if let Some(f) = self.aligned_sugar.get(&raw) {
            f.clone()
        } else {
            let f = aligned_typedefs(self.ast, q);
            self.aligned_sugar.insert(raw, f.clone());
            f
        };
        if found.as_deref().is_some_and(<[DeclId]>::is_empty) {
            return None;
        }
        let inner = self.type_digest(self.ast.types.canonical(q), no_exc);
        if !self.enter() {
            return Some(TypeRef {
                digest: Digest([0; 32]),
                cause: Some(TOO_DEEP),
                spelling: false,
                refs: false,
            });
        }
        let mut s = Stream::new();
        let expr = self.take_expr_state();
        self.local.in_type += 1;
        self.type_nesting += 1;
        self.by_value += 1;
        s.tag(type_view::TYPEDEF);
        if let Some(ds) = &found {
            s.count(ds.len());
            for &d in ds.as_ref() {
                self.write_ref(&mut s, d);
                if alignment_by_declaration(self.ast, d) {
                    s.indeterminate(ALIGNMENT_BY_DECLARATION);
                }
            }
        } else {
            s.count(0).indeterminate(ALIGNED_SUGAR_BOUND);
        }
        s.digest(&inner.digest).absorb(inner.cause);
        self.by_value -= 1;
        self.type_nesting -= 1;
        self.local.in_type -= 1;
        self.unit.expr = expr;
        self.leave();
        let h = s.finish(TYPE_TAG);
        let h = self.hashed(h);
        Some(TypeRef { digest: h.digest, cause: h.cause, spelling: inner.spelling, refs: false })
    }

    /// The type digest of a name-derived array (`spec/digest.md` §9,
    /// digest-kinds §4.2 rule 8): for `q` whose canonical form is a
    /// constant array `cv T[N]` (no size expression), the digest of the
    /// array without its bound, `cv T[]`: the stream `Quals`, then
    /// `IncompleteArray` and `T`'s digest, as [`Walk::type_digest`] would
    /// write that type. `None` for any other type, which the caller
    /// writes by value.
    pub(crate) fn unbounded_array(&mut self, q: QualType) -> Option<TypeRef> {
        let c = self.ast.types.canonical(q);
        let TypeView::ConstantArray(slip_kiln::kiln::ast::types::ConstArray {
            elem,
            size: _,
            size_expr: None,
        }) = self.ast.types.view(c.ty())
        else {
            return None;
        };
        if !self.enter() {
            return Some(TypeRef {
                digest: Digest([0; 32]),
                cause: Some(TOO_DEEP),
                spelling: false,
                refs: false,
            });
        }
        let left_out = self.left_out;
        let mut s = Stream::new();
        let expr = self.take_expr_state();
        self.type_nesting += 1;
        if self.ast.types.flags(c.ty()).contains(TypeFlags::CONTAINS_ERROR) {
            s.indeterminate(Cause::Error);
        }
        let q = Quals::from_bits(c.quals_bits());
        s.flags(FlagWord::new().bit(q.is_const()).bit(q.is_volatile()).bit(q.is_restrict()));
        s.tag(type_view::INCOMPLETE_ARRAY);
        self.write_type(&mut s, elem);
        self.type_nesting -= 1;
        self.unit.expr = expr;
        self.leave();
        let h = s.finish(TYPE_TAG);
        let h = self.hashed(h);
        if self.type_nesting == 0 {
            self.abort_memo.clear();
        }
        Some(TypeRef {
            digest: h.digest,
            cause: h.cause,
            spelling: self.left_out != left_out,
            refs: false,
        })
    }

    /// Read-only lookup of a `StringLiteral`'s element type digest (without its
    /// array bound; `m4-trusted-base-gaps.md` §4.2, WP-188).
    ///
    /// Called immediately after `write_type(s, n.ty)` has already memoised
    /// `ConstantArray { elem, .. }` and `elem`, so reading `self.type_memo`
    /// mutates nothing (no `digest.bytes` bump, no memo change, no worklist
    /// side effect).
    pub(crate) fn string_elem_type_digest(&self, expr: ExprId) -> Option<Digest> {
        let ty = self.ast.exprs.get(expr).ty();
        let c = self.ast.types.canonical(ty);
        let TypeView::ConstantArray(slip_kiln::kiln::ast::types::ConstArray {
            elem,
            size: _,
            size_expr: None,
        }) = self.ast.types.view(c.ty())
        else {
            return None;
        };
        let elem_c = self.ast.types.canonical(elem);
        let &(tr, _) = self.type_memo.get(&elem_c.to_raw())?;
        tr.cause.is_none().then_some(tr.digest)
    }

    /// The stream of canonical type `c`: `Quals`, then `enum TypeView`.
    fn type_stream(&mut self, s: &mut Stream, c: QualType, no_exc: bool) {
        debug_assert!(
            self.unit.expr.is_fresh(),
            "a type digest starts from a fresh expression state"
        );
        let types = &self.ast.types;
        if types.flags(c.ty()).contains(TypeFlags::CONTAINS_ERROR) {
            s.indeterminate(Cause::Error);
        }
        let q = Quals::from_bits(c.quals_bits());
        s.flags(FlagWord::new().bit(q.is_const()).bit(q.is_volatile()).bit(q.is_restrict()));
        let view = types.view(c.ty());
        self.write_view(s, view, no_exc);
    }

    /// `enum TypeView` (digest-kinds §4.3), every variant destructured
    /// without a rest pattern.
    #[allow(clippy::too_many_lines, reason = "one arm per TypeView variant")]
    fn write_view(&mut self, s: &mut Stream, view: TypeView, no_exc: bool) {
        match view {
            TypeView::Invalid => {
                s.tag(type_view::INVALID).indeterminate(Cause::Unsupported("TypeView/Invalid"));
            }
            TypeView::Builtin(b) => {
                let row = builtin_type::row(&b);
                s.tag(type_view::BUILTIN).tag(row);
                if row == builtin_type::ERROR {
                    s.indeterminate(Cause::Unsupported("BuiltinType/Error"));
                } else if row.decision == crate::tables::Decision::Unsupported {
                    s.indeterminate(Cause::Unsupported("BuiltinType"));
                }
            }
            TypeView::BitInt { signed, width } => {
                s.tag(type_view::BIT_INT).bool(signed).uv(u64::from(width));
            }
            TypeView::DependentBitInt { signed, width } => {
                s.tag(type_view::DEPENDENT_BIT_INT).bool(signed);
                crate::expr_dep::profile(self, s, width);
            }
            TypeView::Pointer(x) => {
                s.tag(type_view::POINTER);
                self.write_type(s, x);
            }
            TypeView::LValueRef(x) => {
                s.tag(type_view::L_VALUE_REF);
                self.write_type(s, x);
            }
            TypeView::RValueRef(x) => {
                s.tag(type_view::R_VALUE_REF);
                self.write_type(s, x);
            }
            TypeView::MemberPointer { pointee, class } => {
                s.tag(type_view::MEMBER_POINTER);
                self.write_type(s, pointee);
                self.write_type(s, QualType::unqual(class));
            }
            TypeView::ConstantArray(a) => {
                let slip_kiln::kiln::ast::types::ConstArray { elem, size, size_expr } = a;
                s.tag(type_view::CONSTANT_ARRAY);
                self.write_type(s, elem);
                s.uv(size);
                if size_expr.is_some() {
                    s.indeterminate(sugar("ConstArray/size_expr"));
                }
            }
            TypeView::IncompleteArray(x) => {
                s.tag(type_view::INCOMPLETE_ARRAY);
                self.write_type(s, x);
            }
            TypeView::VariableArray { elem: _, size: _ } => {
                s.tag(type_view::VARIABLE_ARRAY)
                    .indeterminate(Cause::Unsupported("TypeView/VariableArray"));
            }
            TypeView::DependentSizedArray { elem, size } => {
                s.tag(type_view::DEPENDENT_SIZED_ARRAY);
                self.write_type(s, elem);
                self.write_expr_operand(s, size);
            }
            TypeView::Function(p) => {
                s.tag(type_view::FUNCTION);
                self.write_func_proto(s, &p, no_exc);
            }
            TypeView::Record(d) => {
                s.tag(type_view::RECORD);
                self.write_ref(s, d);
            }
            TypeView::Enum(d) => {
                s.tag(type_view::ENUM);
                self.write_ref(s, d);
            }
            TypeView::UnresolvedUsing(d) => {
                s.tag(type_view::UNRESOLVED_USING);
                self.write_ref(s, d);
            }
            TypeView::Paren(_) => {
                s.tag(type_view::PAREN).indeterminate(sugar("TypeView/Paren"));
            }
            TypeView::Complex(x) => {
                s.tag(type_view::COMPLEX);
                self.write_type(s, x);
            }
            TypeView::Atomic(x) => {
                s.tag(type_view::ATOMIC);
                self.write_type(s, x);
            }
            TypeView::Vector { elem, count, kind } => {
                s.tag(type_view::VECTOR);
                self.write_type(s, elem);
                s.uv(u64::from(count)).tag(vector_kind::row(&kind));
            }
            TypeView::DependentVector { elem, size, kind } => {
                s.tag(type_view::DEPENDENT_VECTOR);
                self.write_type(s, elem);
                self.write_expr_operand(s, size);
                s.tag(vector_kind::row(&kind));
            }
            TypeView::ExtQual { base, word } => {
                s.tag(type_view::EXT_QUAL);
                self.write_type(s, base);
                s.uv(u64::from(word));
            }
            TypeView::DependentAddrSpace { pointee, space } => {
                s.tag(type_view::DEPENDENT_ADDR_SPACE);
                self.write_type(s, pointee);
                self.write_expr_operand(s, space);
            }
            TypeView::Typedef { decl: _, underlying: _ } => {
                s.tag(type_view::TYPEDEF).indeterminate(sugar("TypeView/Typedef"));
            }
            TypeView::Using { shadow: _, underlying: _ } => {
                s.tag(type_view::USING).indeterminate(sugar("TypeView/Using"));
            }
            TypeView::Elaborated { keyword: _, nns: _, named: _ } => {
                s.tag(type_view::ELABORATED).indeterminate(sugar("TypeView/Elaborated"));
            }
            TypeView::QualifiedArray { quals: _, base: _ } => {
                s.tag(type_view::QUALIFIED_ARRAY).indeterminate(sugar("TypeView/QualifiedArray"));
            }
            TypeView::TemplateTypeParm(_) => {
                s.tag(type_view::TEMPLATE_TYPE_PARM)
                    .indeterminate(sugar("TypeView/TemplateTypeParm"));
            }
            TypeView::CanonTemplateTypeParm { depth, index, pack } => {
                s.tag(type_view::CANON_TEMPLATE_TYPE_PARM);
                crate::templ::write_head_depth(self, s, depth);
                s.uv(u64::from(index)).bool(pack);
            }
            TypeView::SubstTemplateTypeParm {
                replacement: _,
                associated: _,
                index: _,
                pack_index: _,
            } => {
                s.tag(type_view::SUBST_TEMPLATE_TYPE_PARM)
                    .indeterminate(sugar("TypeView/SubstTemplateTypeParm"));
            }
            TypeView::SubstTemplateTypeParmPack { associated, index, pack } => {
                s.tag(type_view::SUBST_TEMPLATE_TYPE_PARM_PACK);
                self.write_ref(s, associated);
                s.uv(u64::from(index));
                self.write_args(s, pack);
            }
            TypeView::TemplateSpecialization { name, args, underlying, alias } => {
                s.tag(type_view::TEMPLATE_SPECIALIZATION);
                self.write_template_name(s, name);
                self.write_args(s, args);
                if underlying.is_some() {
                    s.indeterminate(sugar("TypeView/TemplateSpecialization.underlying"));
                }
                if alias {
                    s.indeterminate(sugar("TypeView/TemplateSpecialization.alias"));
                }
            }
            TypeView::InjectedClassName { pattern: _, injected: _ } => {
                s.tag(type_view::INJECTED_CLASS_NAME)
                    .indeterminate(sugar("TypeView/InjectedClassName"));
            }
            TypeView::DependentName { keyword, nns, name } => {
                s.tag(type_view::DEPENDENT_NAME).tag(tag_keyword::row(&keyword));
                // A canonical type's own row: the written type is read by
                // rule 2 (`own_spelling::ty`, `DependentName`) or marks.
                self.write_canonical_nns(s, nns);
                self.write_sym(s, name);
            }
            TypeView::DependentTemplateSpecialization { keyword, nns, name, args } => {
                s.tag(type_view::DEPENDENT_TEMPLATE_SPECIALIZATION).tag(tag_keyword::row(&keyword));
                // As `DependentName`: rule 2 reads the written type.
                self.write_canonical_nns(s, nns);
                self.write_sym(s, name);
                self.write_args(s, args);
            }
            TypeView::PackExpansion { pattern, num_expansions } => {
                s.tag(type_view::PACK_EXPANSION);
                self.write_type(s, pattern);
                s.opt(num_expansions.is_some());
                if let Some(n) = num_expansions {
                    s.uv(u64::from(n));
                }
            }
            TypeView::PackIndexing { pattern, index, selected } => {
                s.tag(type_view::PACK_INDEXING);
                self.write_type(s, pattern);
                self.write_expr_operand(s, index);
                if selected.is_some() {
                    s.indeterminate(sugar("TypeView/PackIndexing.selected"));
                }
            }
            TypeView::Decltype { expr: _, underlying: _ } => {
                s.tag(type_view::DECLTYPE).indeterminate(sugar("TypeView/Decltype"));
            }
            TypeView::DependentDecltype(p) => {
                s.tag(type_view::DEPENDENT_DECLTYPE);
                crate::expr_dep::profile(self, s, p);
            }
            TypeView::TypeOf { operand, underlying, unqual } => {
                s.tag(type_view::TYPE_OF);
                self.write_type_of_operand(s, operand);
                s.bool(unqual);
                if underlying.is_some() {
                    s.indeterminate(sugar("TypeView/TypeOf.underlying"));
                }
            }
            TypeView::UnaryTransform { kind, base, result } => {
                s.tag(type_view::UNARY_TRANSFORM).tag(unary_transform_kind::row(&kind));
                self.write_type(s, base);
                if result.is_some() {
                    s.indeterminate(sugar("TypeView/UnaryTransform.result"));
                }
            }
            TypeView::Auto { keyword, deduced, concept, args, pack } => {
                s.tag(type_view::AUTO).tag(auto_keyword::row(&keyword));
                self.write_ref_opt(s, concept);
                s.opt(args.is_some());
                if let Some(l) = args {
                    self.write_args(s, l);
                }
                s.bool(pack);
                // The placeholder of a templated entity not yet deduced is
                // canonical with `deduced` the builtin dependent type
                // (`kiln_ast/src/types/canon.rs`, `auto_type`).
                let dependent = deduced == Some(QualType::DEPENDENT);
                s.bool(dependent);
                if deduced.is_some() && !dependent {
                    s.indeterminate(sugar("TypeView/Auto.deduced"));
                }
            }
            TypeView::DeducedTemplateSpecialization { name, deduced } => {
                s.tag(type_view::DEDUCED_TEMPLATE_SPECIALIZATION);
                self.write_template_name(s, name);
                if deduced.is_some() {
                    s.indeterminate(sugar("TypeView/DeducedTemplateSpecialization.deduced"));
                }
            }
            TypeView::Attributed { kind: _, modified: _, equivalent: _ } => {
                s.tag(type_view::ATTRIBUTED).indeterminate(sugar("TypeView/Attributed"));
            }
            TypeView::Decayed { original: _, adjusted: _ } => {
                s.tag(type_view::DECAYED).indeterminate(sugar("TypeView/Decayed"));
            }
            TypeView::Splice { operand: _, designated: _ } => {
                s.tag(type_view::SPLICE).indeterminate(Cause::Unsupported("TypeView/Splice"));
            }
        }
    }

    /// `enum ExprOperand`: a canonical type holds `Profile`.
    fn write_expr_operand(&mut self, s: &mut Stream, op: ExprOperand) {
        s.tag(expr_operand::row(&op));
        match op {
            ExprOperand::Expr(_) => {
                s.indeterminate(sugar("ExprOperand/Expr"));
            }
            ExprOperand::Profile(p) => crate::expr_dep::profile(self, s, p),
        }
    }

    /// `enum TypeOfOperand`: a canonical type holds `Profile`.
    fn write_type_of_operand(&mut self, s: &mut Stream, op: TypeOfOperand) {
        s.tag(type_of_operand::row(&op));
        match op {
            TypeOfOperand::Expr(_) => {
                s.indeterminate(sugar("TypeOfOperand/Expr"));
            }
            TypeOfOperand::Type(_) => {
                s.indeterminate(sugar("TypeOfOperand/Type"));
            }
            TypeOfOperand::Profile(p) => crate::expr_dep::profile(self, s, p),
        }
    }

    /// `record FuncProto` (digest-kinds §4.5); `no_exc` writes the normal
    /// form `None` for the exception specification.
    pub(crate) fn write_func_proto(&mut self, s: &mut Stream, p: &FuncProto, no_exc: bool) {
        let ast = self.ast;
        self.write_type(s, p.ret());
        let params = ast.types.params(p).to_vec();
        self.write_types(s, &params);
        let fi = p.info();
        if fi.no_proto() {
            s.indeterminate(Cause::Unsupported("FuncInfo/0-no-proto"));
        }
        if fi.bits() >> 25 != 0 {
            s.indeterminate(Cause::Unaccounted("FuncInfo/0"));
        }
        let q = fi.this_quals();
        s.flags(
            FlagWord::new()
                .bit(fi.variadic())
                .bit(q.is_const())
                .bit(q.is_volatile())
                .bit(q.is_restrict())
                .bit(fi.noreturn())
                .bit(fi.no_caller_saved_regs()),
        );
        s.tag(ref_qual::row(&fi.ref_qual()));
        s.tag(call_conv::row(&fi.cc()));
        s.uv(fi.regparm().map_or(0, |v| u64::from(v) + 1));
        s.uv(u64::from(fi.sme()));
        if no_exc {
            s.tag(exc_spec::NONE);
        } else {
            let e = ast.types.exc_spec(p);
            self.write_exc_spec(s, e, false);
        }
        let abis = ast.types.param_abi_list(fi);
        s.count(abis.len());
        for abi in abis {
            s.tag(match abi {
                ParamAbi::Ordinary => param_abi::ORDINARY,
                ParamAbi::SwiftContext => param_abi::SWIFT_CONTEXT,
                ParamAbi::SwiftAsyncContext => param_abi::SWIFT_ASYNC_CONTEXT,
                ParamAbi::SwiftErrorResult => param_abi::SWIFT_ERROR_RESULT,
                ParamAbi::SwiftIndirectResult => param_abi::SWIFT_INDIRECT_RESULT,
            });
        }
    }

    /// `enum ExcSpec` in normal form (digest-kinds §4.5). `own` is a
    /// function declaration's own specification (`DeclNode`
    /// `ty-exception-spec`), where `Deferred` makes the unit
    /// indeterminate (§11.2).
    pub(crate) fn write_exc_spec(&mut self, s: &mut Stream, e: ExcSpec, own: bool) {
        match e {
            ExcSpec::None => {
                s.tag(exc_spec::NONE);
            }
            ExcSpec::Nothrow => {
                s.tag(exc_spec::NOTHROW);
            }
            ExcSpec::DynamicNone => {
                s.tag(exc_spec::DYNAMIC_NONE);
            }
            ExcSpec::NothrowAttr => {
                s.tag(exc_spec::NOTHROW_ATTR);
            }
            ExcSpec::BasicNoexcept => {
                s.tag(exc_spec::BASIC_NOEXCEPT);
            }
            // A declaration's own operand, in a unit: walked in full (§7).
            ExcSpec::NoexceptExpr { expr, value: NoexceptValue::Dependent(_) }
                if own && self.in_key == 0 =>
            {
                s.tag(exc_spec::DEPENDENT_NOEXCEPT);
                crate::expr::child(self, s, expr);
            }
            ExcSpec::NoexceptExpr { expr: _, value } => match value {
                NoexceptValue::False => {
                    s.tag(exc_spec::NONE);
                }
                NoexceptValue::True => {
                    s.tag(exc_spec::NOTHROW);
                }
                NoexceptValue::Dependent(p) => {
                    s.tag(exc_spec::DEPENDENT_NOEXCEPT);
                    crate::expr_dep::profile(self, s, p);
                }
            },
            ExcSpec::Dynamic(list) => {
                s.tag(exc_spec::DYNAMIC);
                let types = self.ast.types.type_list_types(list).to_vec();
                self.write_types(s, &types);
            }
            ExcSpec::DependentNoexcept(p) => {
                s.tag(exc_spec::DEPENDENT_NOEXCEPT);
                crate::expr_dep::profile(self, s, p);
            }
            ExcSpec::Deferred(d) => {
                s.tag(exc_spec::DEFERRED);
                self.write_ref(s, d);
                if own {
                    s.indeterminate(Cause::Unaccounted("ExcSpec/Deferred"));
                }
            }
        }
    }

    /// `enum Nns`, canonical (digest-kinds §4.6): what the qualifier holds
    /// beyond its canonical form is NOT written. A qualifier an
    /// expression the full walk writes holds goes through
    /// [`Walk::write_written_nns`]; every caller of this one says why the
    /// canonical form loses nothing there (`spec/landed/digest-kinds/WP-041.md`,
    /// "Fix round 4", the table of callers).
    pub(crate) fn write_canonical_nns(&mut self, s: &mut Stream, n: NnsId) {
        // R1 (WP-141, `ns_refs.rs`): what the lookup found, for this
        // qualifier's own level only (a prefix is no R1 site).
        let found = self.ns_refs.pending.take();
        if !self.enter() {
            s.uv(0).indeterminate(TOO_DEEP);
            return;
        }
        let types = &self.ast.types;
        let canon = types.canonical_nns(n);
        let lost = if n == canon { None } else { self.lost_sugar_nns(n) };
        let view = types.nns_view(canon);
        s.tag(nns::row(&view));
        match view {
            Nns::Global => {}
            Nns::Namespace { prefix: _, ns } | Nns::NamespaceAlias { prefix: _, alias: _, ns } => {
                let ns = self.ast.resolve_alias(ns);
                match found {
                    Some(f) => self.write_ns_found(s, ns, &f),
                    None => self.write_ref(s, ns),
                }
            }
            // The prefix of a canonical level is canonical: its caller's
            // reason covers it.
            Nns::Type { prefix, ty, template_kw: _ } => {
                self.write_canonical_nns_opt(s, prefix);
                self.write_type(s, ty);
            }
            Nns::Identifier { prefix, name } => {
                self.write_canonical_nns_opt(s, prefix);
                self.write_sym(s, name);
            }
            Nns::Splice(_) => {
                s.indeterminate(Cause::Unsupported("Nns/Splice"));
            }
        }
        s.absorb(lost);
        self.leave();
    }

    /// `enum Nns` of the canonical form of a qualifier an expression the
    /// full walk writes holds (digest-kinds §4.4 "Spellings", rule 11).
    /// Written straight into a unit stream, `n` is the qualifier as the
    /// unit holds it: its left-out facts are added to the unit's list
    /// (`own_spelling::left_out_of_nns`). Elsewhere (a key, a type, a
    /// profile walked in full) they are left out, and the mark is raised
    /// as profile mode raises it (`own_spelling::nns_left_out`).
    pub(crate) fn write_written_nns(&mut self, s: &mut Stream, n: NnsId) {
        // The canonical form, and the written one read into the list or
        // the mark raised: this is rule 11 itself.
        if self.unit_level() {
            self.spelling_off += 1;
            self.write_canonical_nns(s, n);
            self.spelling_off -= 1;
            crate::own_spelling::left_out_of_nns(self, s, n);
        } else {
            self.write_canonical_nns(s, n);
            if crate::own_spelling::nns_left_out(self, n) {
                self.left_out += 1;
            }
        }
    }

    fn write_canonical_nns_opt(&mut self, s: &mut Stream, n: Option<NnsId>) {
        s.opt(n.is_some());
        if let Some(n) = n {
            self.write_canonical_nns(s, n);
        }
    }

    /// `enum TemplateName`, canonical (digest-kinds §4.6).
    pub(crate) fn write_template_name(&mut self, s: &mut Stream, n: TemplateNameId) {
        if !self.enter() {
            s.uv(0).indeterminate(TOO_DEEP);
            return;
        }
        let types = &self.ast.types;
        let canon = types.canonical_template_name(n);
        let lost = if n == canon { None } else { self.lost_sugar_tname(n) };
        let view = types.template_name_view(canon);
        s.tag(template_name::row(&view));
        match view {
            TemplateName::Template(d) => self.write_ref(s, d),
            TemplateName::Qualified { nns: _, template_kw: _, underlying: _ } => {
                s.indeterminate(sugar("TemplateName/Qualified"));
            }
            TemplateName::DependentIdentifier { nns, name } => {
                // A canonical template name inside a type: rule 2 reads
                // the written one (`DependentTemplateSpecialization`).
                self.write_canonical_nns(s, nns);
                self.write_sym(s, name);
            }
            TemplateName::DependentOperator { nns: _, op: _ } => {
                s.indeterminate(Cause::Unsupported("TemplateName/DependentOperator"));
            }
            TemplateName::TemplateTemplateParm { decl: _, depth: _, index: _, pack: _ } => {
                s.indeterminate(sugar("TemplateName/TemplateTemplateParm"));
            }
            TemplateName::CanonTemplateTemplateParm { depth, index, pack } => {
                crate::templ::write_head_depth(self, s, depth);
                s.uv(u64::from(index)).bool(pack);
            }
            TemplateName::SubstTemplateTemplateParm { replacement: _, associated: _, index: _ } => {
                s.indeterminate(sugar("TemplateName/SubstTemplateTemplateParm"));
            }
            TemplateName::SubstTemplateTemplateParmPack { associated, index, args } => {
                self.write_ref(s, associated);
                s.uv(u64::from(index));
                self.write_args(s, args);
            }
            TemplateName::Using { shadow: _, underlying: _ } => {
                s.indeterminate(sugar("TemplateName/Using"));
            }
            TemplateName::Overloaded(set) => {
                let decls = self.ast.types.name_decls(set).to_vec();
                self.write_refs_sorted(s, &decls);
            }
            TemplateName::Splice { expr: _, profile: _ } => {
                s.indeterminate(Cause::Unsupported("TemplateName/Splice"));
            }
            TemplateName::SpliceProfile(_) => {
                s.indeterminate(Cause::Unsupported("TemplateName/SpliceProfile"));
            }
        }
        s.absorb(lost);
        self.leave();
    }

    /// `enum ArgView*` of the canonical form of list `l` (digest-kinds
    /// §4.6). Written straight into a unit stream, `l` is the list as the
    /// unit holds it: its left-out facts are added to the unit's list
    /// (`own_spelling::left_out_of_args`), and not those of the canonical
    /// list's types and profiles.
    pub(crate) fn write_args(&mut self, s: &mut Stream, l: ArgListId) {
        let lost = self.lost_sugar_args(l);
        if self.unit_level() {
            let left_out = self.left_out;
            self.spelling_off += 1;
            self.write_canonical_args(s, l);
            self.spelling_off -= 1;
            let marked = self.left_out != left_out;
            crate::own_spelling::left_out_of_args(self, s, l, None, marked);
        } else {
            self.write_canonical_args(s, l);
        }
        s.absorb(lost);
    }

    fn write_canonical_args(&mut self, s: &mut Stream, l: ArgListId) {
        if !self.enter() {
            s.count(0).indeterminate(TOO_DEEP);
            return;
        }
        let types = &self.ast.types;
        let views: Vec<ArgView> = types
            .args(types.canonical_args(l))
            .iter()
            .map(slip_kiln::kiln::ast::types::TemplateArg::view)
            .collect();
        s.count(views.len());
        for v in views {
            self.write_arg(s, v);
        }
        self.leave();
    }

    /// `enum ArgView` (digest-kinds §4.6) of one argument.
    pub(crate) fn write_arg(&mut self, s: &mut Stream, v: ArgView) {
        match v {
            ArgView::Null => {
                s.tag(arg_view::NULL);
            }
            ArgView::Type(q) => {
                s.tag(arg_view::TYPE);
                self.write_type(s, q);
            }
            ArgView::Value { ty, value } => {
                s.tag(arg_view::VALUE);
                self.write_type(s, ty);
                crate::value::value(self, s, value);
            }
            ArgView::Template(n) => {
                s.tag(arg_view::TEMPLATE);
                self.write_template_name(s, n);
            }
            ArgView::TemplateExpansion { name, num_expansions } => {
                s.tag(arg_view::TEMPLATE_EXPANSION);
                self.write_template_name(s, name);
                s.opt(num_expansions.is_some());
                if let Some(n) = num_expansions {
                    s.uv(u64::from(n));
                }
            }
            ArgView::Expr { expr, profile: _ } => {
                // An argument Kiln never converted; a canonical list holds
                // no profile with it (`canonical_arg`).
                s.tag(arg_view::EXPR);
                self.written_arg(s, expr);
            }
            ArgView::Profile(p) => {
                s.tag(arg_view::PROFILE);
                crate::expr_dep::profile(self, s, p);
            }
            ArgView::Pack(l) => {
                s.tag(arg_view::PACK);
                self.write_args(s, l);
            }
        }
    }

    /// The expression of an `ArgView::Expr` argument (digest-kinds §4.6
    /// `Expr`, WP-123), in four cases:
    /// - in a unit stream (outside a type, a key and a profile), the
    ///   unit's own expression, walked in full (digest §7): `get<n::k>(t)`;
    /// - inside a profile the unit stream began, walked in that profile's
    ///   frame, as Kiln's own profile writes such an argument
    ///   (`expr_profile` `args each`): the list of a concept-id in a
    ///   profiled argument, `getb<C<T, n::k>>(t)`;
    /// - inside a type or a key, in a profile begun there (a type digest
    ///   puts the unit's frame aside, `take_expr_state`, but a
    ///   value-dependent argument of the type begins its own): the same,
    ///   `X<C<T, n::k>>` as a member's type, or `requires C<T, n::k>`;
    /// - inside a type or a key outside any profile, its canonical operand
    ///   (`profile`): a befriended `It<T, n::k>`.
    ///
    /// Inside a type or a key the unit's local state is put aside
    /// (`local::detached`): a type is memoised across units, and its
    /// bytes must not depend on the unit that met it first. The pairs
    /// `differ/ArgView/Expr`, `differ/_/argview-expr-concept-in-profile`,
    /// `-concept-in-type`, `-concept-in-key` and `differ/_/argview-expr-friend`
    /// reach the four.
    fn written_arg(&mut self, s: &mut Stream, e: ExprId) {
        let shared = self.type_nesting > 0 || self.in_key > 0;
        if !shared && self.unit.expr.profile.is_none() {
            crate::expr::child(self, s, e);
        } else if !shared {
            crate::expr_profile::walk(self, s, e);
        } else if self.unit.expr.profile.is_some() {
            crate::local::detached(self, |w| crate::expr_profile::walk(w, s, e));
        } else {
            crate::local::detached(self, |w| crate::expr_dep::profile_expr(w, s, e));
        }
    }
}

/// The cause of a type whose sugar is deeper than [`SUGAR_LIMIT`]: what
/// layout reads in it is not known.
const ALIGNED_SUGAR_BOUND: Cause = Cause::Unsupported("TypeView/Typedef-aligned-bound");

/// A typedef met by rule 9 whose declarations do not all carry the
/// alignment of the first (digest-kinds §4.2 rule 9, digest §10). Kiln
/// (WP-2830) gives a declaration its own requests and those of the
/// declarations before it, for `alignof` and layout alike; so when a
/// later declaration adds one, the answer depends on which declaration a
/// use names, a fact no unit holds.
pub(crate) const ALIGNMENT_BY_DECLARATION: Cause =
    Cause::Unsupported("typedef/alignment-by-declaration");

/// The bound of [`aligned_typedefs`]'s walk: more sugar than any source
/// writes.
const SUGAR_LIMIT: usize = 1 << 12;

/// A node of the lost-sugar scan ([`sugar_of`]).
#[derive(Clone, Copy, Debug)]
enum ScanItem {
    Type(QualType),
    Expr(ExprId),
    Stmt(StmtId),
    Decl(DeclId),
    Args(ArgListId),
    Nns(NnsId),
    TName(TemplateNameId),
    Profile(ProfileId),
}

/// Whether `canonical(q)` can acquire top-level qualifiers upon
/// instantiation, or already carries C23 `_Atomic` / address-space
/// qualifiers that Kiln's `TypeContext::typeof_type(q, unqual: true)` fails
/// to strip (`kiln_ast/src/types/canon.rs:1111`, Kiln WP-3735).
///
/// Recurses through array element types (since `TypeContext::unqualified`
/// recurses into arrays, `canon.rs:157-172`) and pack expansions. Concrete
/// outer constructors such as pointers, references, function types, records,
/// and class template specialisations cannot acquire top-level cv-qualifiers
/// at instantiation, so `__typeof_unqual__(T*)` stays equal to `T*`
/// (WP-106 FR1/FR2).
fn can_acquire_top_level_quals(ast: &slip_kiln::kiln::ast::Ast, mut q: QualType) -> bool {
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::ast::types::BuiltinType;

    let types = &ast.types;
    for _ in 0..SUGAR_LIMIT {
        let c = types.canonical(q);
        match types.view(c.ty()) {
            TypeView::Builtin(b) => return b == BuiltinType::Dependent,
            // Dependent types that can instantiate to a cv-qualified type,
            // plus `_Atomic` (C23 qualifier) and address-space qualifiers
            // (`ExtQual`, `DependentAddrSpace`) until Kiln WP-3735 strips
            // them in `typeof_unqual`.
            TypeView::TemplateTypeParm(_)
            | TypeView::CanonTemplateTypeParm { depth: _, index: _, pack: _ }
            | TypeView::SubstTemplateTypeParmPack { associated: _, index: _, pack: _ }
            | TypeView::UnresolvedUsing(_)
            | TypeView::DependentName { keyword: _, nns: _, name: _ }
            | TypeView::DependentTemplateSpecialization { keyword: _, nns: _, name: _, args: _ }
            | TypeView::PackIndexing { pattern: _, index: _, selected: _ }
            | TypeView::Decltype { expr: _, underlying: _ }
            | TypeView::DependentDecltype(_)
            | TypeView::TypeOf { operand: _, underlying: _, unqual: _ }
            | TypeView::UnaryTransform { kind: _, base: _, result: _ }
            | TypeView::Auto { keyword: _, deduced: _, concept: _, args: _, pack: _ }
            | TypeView::Splice { operand: _, designated: _ }
            | TypeView::Atomic(_)
            | TypeView::ExtQual { base: _, word: _ }
            | TypeView::DependentAddrSpace { pointee: _, space: _ } => return true,
            // A class template specialisation is always a record and cannot
            // acquire top-level cv-qualifiers; a template-template parameter
            // or alias template can instantiate to `const X`.
            TypeView::TemplateSpecialization { name, args: _, underlying: _, alias: _ } => {
                let cn = types.canonical_template_name(name);
                return match types.template_name_view(cn) {
                    TemplateName::Template(d) => ast.decls.get(d).kind() != DeclKind::ClassTemplate,
                    TemplateName::Qualified { nns: _, template_kw: _, underlying: _ }
                    | TemplateName::DependentIdentifier { nns: _, name: _ }
                    | TemplateName::DependentOperator { nns: _, op: _ }
                    | TemplateName::TemplateTemplateParm { decl: _, depth: _, index: _, pack: _ }
                    | TemplateName::CanonTemplateTemplateParm { depth: _, index: _, pack: _ }
                    | TemplateName::SubstTemplateTemplateParm {
                        replacement: _,
                        associated: _,
                        index: _,
                    }
                    | TemplateName::SubstTemplateTemplateParmPack {
                        associated: _,
                        index: _,
                        args: _,
                    }
                    | TemplateName::Using { shadow: _, underlying: _ }
                    | TemplateName::Overloaded(_)
                    | TemplateName::Splice { expr: _, profile: _ }
                    | TemplateName::SpliceProfile(_) => true,
                };
            }
            TypeView::ConstantArray(slip_kiln::kiln::ast::types::ConstArray {
                elem,
                size: _,
                size_expr: _,
            })
            | TypeView::IncompleteArray(elem)
            | TypeView::VariableArray { elem, size: _ }
            | TypeView::DependentSizedArray { elem, size: _ }
            | TypeView::PackExpansion { pattern: elem, num_expansions: _ } => {
                q = elem;
            }
            TypeView::QualifiedArray { quals: _, base } => {
                q = QualType::unqual(base);
            }
            TypeView::Invalid
            | TypeView::BitInt { signed: _, width: _ }
            | TypeView::DependentBitInt { signed: _, width: _ }
            | TypeView::Pointer(_)
            | TypeView::LValueRef(_)
            | TypeView::RValueRef(_)
            | TypeView::MemberPointer { pointee: _, class: _ }
            | TypeView::Function(_)
            | TypeView::Record(_)
            | TypeView::Enum(_)
            | TypeView::Paren(_)
            | TypeView::Complex(_)
            | TypeView::Vector { elem: _, count: _, kind: _ }
            | TypeView::DependentVector { elem: _, size: _, kind: _ }
            | TypeView::Typedef { decl: _, underlying: _ }
            | TypeView::Using { shadow: _, underlying: _ }
            | TypeView::Elaborated { keyword: _, nns: _, named: _ }
            | TypeView::SubstTemplateTypeParm {
                replacement: _,
                associated: _,
                index: _,
                pack_index: _,
            }
            | TypeView::InjectedClassName { pattern: _, injected: _ }
            | TypeView::DeducedTemplateSpecialization { name: _, deduced: _ }
            | TypeView::Attributed { kind: _, modified: _, equivalent: _ }
            | TypeView::Decayed { original: _, adjusted: _ } => return false,
        }
    }
    true
}

/// The lost-sugar scan (WP-106): sugar that carries a semantic fact
/// `TypeContext::canonical` drops, met in a written type, template
/// argument list, qualifier, template name, expression, statement,
/// declaration or profile:
///
/// 1. `TypeView::DeducedTemplateSpecialization { deduced: Some(d), .. }`
///    with `d == QualType::DEPENDENT`: `dtst_node` (`kiln_ast/src/types/
///    canon.rs:1247`) canonicalises it to `QualType::DEPENDENT`, dropping
///    `name` (unlike `auto_type`, which keeps `Some(DEPENDENT)` canonical).
/// 2. `TypeView::TypeOf { operand: TypeOfOperand::Type(t), unqual: true }`
///    (and collapsed `TypeOfOperand::Expr`) where
///    `can_acquire_top_level_quals(ast, t)`: `typeof_type`
///    (`kiln_ast/src/types/canon.rs:1111`) canonicalises it to
///    `unqualified(canonical(t))`, dropping `unqual` before `t` acquires
///    cv-qualifiers at instantiation (Kiln WP-3736) or leaving `_Atomic` /
///    address-space qualifiers unstripped even when non-dependent (Kiln
///    WP-3735, K1).
///
/// The scan is a pure function of the AST, computed node by node
/// (WP-106 fix round 3, SF-A): the cause of a node is its own cause, else
/// the cause of the first of its children (in [`expand`]'s order, last
/// pushed first) that has one; a node whose children all have none has
/// none. [`SugarMemo`] keeps the result of every node met, so that each is
/// expanded once per walk whoever asks first, and a scan is linear in the
/// nodes it has not met before. The bound is on the height of what is
/// scanned ([`SCAN_HEIGHT_LIMIT`], SF-B), which, unlike a count of steps,
/// does not depend on what the memo already holds; past it the node's
/// cause is [`TOO_DEEP`].
///
/// Canonical top-level types return `None` in O(1). With a memo of its
/// own (the unit tests; the walk uses [`Walk::lost_sugar`]).
#[cfg(test)]
pub(crate) fn lost_sugar_cause(ast: &slip_kiln::kiln::ast::Ast, q: QualType) -> Option<Cause> {
    if ast.types.is_canonical(q.ty()) {
        return None;
    }
    sugar_of(ast, &mut SugarMemo::default(), ScanItem::Type(q))
}

/// The lost sugar of written expression `e`, with a memo of its own (the
/// unit tests; the walk uses [`Walk::lost_sugar_expr`]).
#[cfg(test)]
pub(crate) fn lost_sugar_expr_cause(ast: &slip_kiln::kiln::ast::Ast, e: ExprId) -> Option<Cause> {
    sugar_of(ast, &mut SugarMemo::default(), ScanItem::Expr(e))
}

impl Walk<'_> {
    /// [`lost_sugar_cause`] of written type `q`, memoised in the walk.
    pub(crate) fn lost_sugar(&self, q: QualType) -> Option<Cause> {
        let ast = self.ast;
        if ast.types.is_canonical(q.ty()) {
            return None;
        }
        sugar_of(ast, &mut self.sugar_memo.borrow_mut(), ScanItem::Type(q))
    }

    /// The lost sugar of a single written template argument `a`
    /// (`templ::decl_maps` default template arguments, WP-106): its
    /// children's, in the scan's order.
    pub(crate) fn lost_sugar_arg(
        &self,
        a: slip_kiln::kiln::ast::types::TemplateArg,
    ) -> Option<Cause> {
        let ast = self.ast;
        if a == ast.types.canonical_arg(a) && !holds_written_expr(a.view()) {
            return None;
        }
        let mut kids = Vec::new();
        push_arg_scan(a.view(), &mut kids);
        kids.into_iter().rev().find_map(|k| sugar_of(ast, &mut self.sugar_memo.borrow_mut(), k))
    }

    /// The lost sugar of written template argument list `l` (WP-106 FR1,
    /// W2).
    pub(crate) fn lost_sugar_args(&self, l: ArgListId) -> Option<Cause> {
        let ast = self.ast;
        if l == ast.types.canonical_args(l)
            && !ast.types.args(l).iter().any(|a| holds_written_expr(a.view()))
        {
            return None;
        }
        sugar_of(ast, &mut self.sugar_memo.borrow_mut(), ScanItem::Args(l))
    }

    /// The lost sugar of written expression `e` (`expr_dep::profile` on
    /// `ProfileEntry::first_expr`, WP-106 FR2 / Kiln WP-3736).
    pub(crate) fn lost_sugar_expr(&self, e: ExprId) -> Option<Cause> {
        let ast = self.ast;
        sugar_of(ast, &mut self.sugar_memo.borrow_mut(), ScanItem::Expr(e))
    }

    /// The lost sugar of written nested-name-specifier `n`.
    pub(crate) fn lost_sugar_nns(&self, n: NnsId) -> Option<Cause> {
        let ast = self.ast;
        sugar_of(ast, &mut self.sugar_memo.borrow_mut(), ScanItem::Nns(n))
    }

    /// The lost sugar of written template name `n`.
    pub(crate) fn lost_sugar_tname(&self, n: TemplateNameId) -> Option<Cause> {
        let ast = self.ast;
        sugar_of(ast, &mut self.sugar_memo.borrow_mut(), ScanItem::TName(n))
    }
}

/// Whether the type arena of `ast` holds both a `__typeof_unqual__` (a
/// `TypeView::TypeOf` with `unqual`) that the lost-sugar scan does not
/// prove harmless and a type that K1 misreads under it (`_Atomic`, an
/// address space: `TypeView::Atomic`, `ExtQual`, `DependentAddrSpace`).
/// Not proven harmless: one whose operand can acquire top-level
/// qualifiers or is `_Atomic` or address-space qualified ([`expand`] gives
/// it its own cause), or whose operand is a profile or an expression with
/// no underlying type. The arena interns every type written or
/// instantiated, so such a type written where Kiln keeps no written form
/// (K4, K5) or in a constant Kiln folds (K8) is still met here (WP-106
/// fix round 3, MF2). When it holds, every unit of the TU is refused
/// (`walk::refuse_k1_tu`, fix round 4, MF). With no `_Atomic` or address
/// space anywhere in the arena, K1 cannot arise: a `__typeof_unqual__(T)`
/// that only ever meets cv-qualifiers is read as clang reads it once
/// instantiated (`differ/_/typeof-unqual-cv-value-spec`).
pub(crate) fn arena_holds_unqual_typeof(ast: &slip_kiln::kiln::ast::Ast) -> bool {
    use slip_kiln::kiln::ast::RawId;
    use slip_kiln::kiln::ast::ids::TypeId;
    use slip_kiln::kiln::ast::types::TypeKind;

    let types = &ast.types;
    let (mut kids, mut expr_kids) = (Vec::new(), Vec::new());
    let last = u32::try_from(types.len()).unwrap_or(u32::MAX);
    let (mut unqual, mut ext) = (false, false);
    for id in (1..=last).filter_map(TypeId::from_raw) {
        match types.kind(id) {
            TypeKind::Atomic | TypeKind::ExtQual | TypeKind::DependentAddrSpace => ext = true,
            TypeKind::TypeOf if !unqual => {
                let TypeView::TypeOf { operand, underlying, unqual: true } = types.view(id) else {
                    continue;
                };
                kids.clear();
                expr_kids.clear();
                unqual = match operand {
                    TypeOfOperand::Profile(_) => true,
                    TypeOfOperand::Expr(_) if underlying.is_none() => true,
                    TypeOfOperand::Type(_) | TypeOfOperand::Expr(_) => {
                        let q = QualType::unqual(id);
                        expand(ast, ScanItem::Type(q), &mut kids, &mut expr_kids).is_some()
                    }
                };
            }
            _ => {}
        }
        if unqual && ext {
            return true;
        }
    }
    false
}

/// Whether the type arena of `ast` holds an address-space type: an
/// `ExtQual` (in Kiln it carries only an address space) or a
/// `DependentAddrSpace`. Kiln K9: deducing a type from an lvalue whose
/// type has an address space, Kiln keeps the address space and clang
/// drops it (`auto g1 = g;` with `AS1 int g;` is `int` to clang), so a
/// deduced type, a constant that reads one, or an overload choice may
/// differ. The arena interns every type written or instantiated, so a
/// TU that can meet K9 holds one here; when it does, every unit of the
/// TU is refused (`walk::refuse_k9_tu`, WP-106 fix round 5, MF-1). Address
/// spaces occur in no TU of the corpus's compile database.
pub(crate) fn arena_holds_addr_space(ast: &slip_kiln::kiln::ast::Ast) -> bool {
    use slip_kiln::kiln::ast::RawId;
    use slip_kiln::kiln::ast::ids::TypeId;
    use slip_kiln::kiln::ast::types::TypeKind;

    let types = &ast.types;
    let last = u32::try_from(types.len()).unwrap_or(u32::MAX);
    (1..=last)
        .filter_map(TypeId::from_raw)
        .any(|id| matches!(types.kind(id), TypeKind::ExtQual | TypeKind::DependentAddrSpace))
}

impl Walk<'_> {
    /// [`arena_holds_unqual_typeof`], once per walk.
    pub(crate) fn holds_unqual_typeof(&self) -> bool {
        *self.unqual_typeof.get_or_init(|| arena_holds_unqual_typeof(self.ast))
    }

    /// [`arena_holds_addr_space`], once per walk.
    pub(crate) fn holds_addr_space(&self) -> bool {
        *self.addr_space.get_or_init(|| arena_holds_addr_space(self.ast))
    }

    /// `slip_kiln::written::k6_tu_refused` (Kiln K6 and K-e1; WP-191 fix
    /// round 5), once per walk: the gate of `walk::refuse_k6_tu`.
    pub(crate) fn holds_k6(&self) -> bool {
        *self.k6.get_or_init(|| slip_kiln::written::k6_tu_refused(self.ast))
    }
}

/// Whether argument `v` is or may hold a written expression, which a
/// canonical list keeps as written (`ArgView::Expr`, an argument Kiln
/// never converted): its sugar is the scan's even in a canonical list
/// (WP-106 fix round 3, w16).
fn holds_written_expr(v: ArgView) -> bool {
    matches!(v, ArgView::Expr { expr: _, profile: _ } | ArgView::Pack(_))
}

/// The bound of the lost-sugar scan (SF-B): the height of what one node
/// reaches, counted over the children the scan reads (it stops at the
/// first cause). A function of the node alone, so the same whatever the
/// memo holds. Well past any source: an operator chain of 20 000 in a
/// `decltype` is 20 001 high.
pub(crate) const SCAN_HEIGHT_LIMIT: u32 = 1 << 15;

/// The key of a node of the scan: its kind and raw id.
type ScanKey = (u8, u32);

impl ScanItem {
    fn key(self) -> ScanKey {
        use slip_kiln::kiln::ast::RawId;
        match self {
            ScanItem::Type(q) => (0, q.ty().raw()),
            ScanItem::Expr(e) => (1, e.raw()),
            ScanItem::Stmt(s) => (2, s.raw()),
            ScanItem::Decl(d) => (3, d.raw()),
            ScanItem::Args(l) => (4, l.raw()),
            ScanItem::Nns(n) => (5, n.raw()),
            ScanItem::TName(n) => (6, n.raw()),
            ScanItem::Profile(p) => (7, p.raw()),
        }
    }
}

/// What the scan found for one node.
#[derive(Clone, Copy, Debug)]
struct SugarRes {
    cause: Option<Cause>,
    height: u32,
}

/// A node whose children are being read.
#[derive(Debug)]
struct SugarFrame {
    key: ScanKey,
    /// Its children are `kids[start..next]`, read from the end.
    start: usize,
    next: usize,
    height: u32,
}

/// The memo of the lost-sugar scan (SF-A), kept in [`Walk`] for the whole
/// parse: a pure function of the AST, so independent of the order in
/// which units ask (as `expr_dep::profile`'s use of it is).
#[derive(Debug, Default)]
pub(crate) struct SugarMemo {
    done: std::collections::HashMap<ScanKey, SugarRes>,
    on_path: std::collections::HashSet<ScanKey>,
    frames: Vec<SugarFrame>,
    kids: Vec<ScanItem>,
    expr_kids: Vec<ExprId>,
}

/// A node that holds neither lost sugar nor a `ProfileId`: a canonical
/// type that is not instantiation-dependent. A dependent canonical type
/// (`DependentBitInt { width: ProfileId }`) may hold a `ProfileId` whose
/// `first_expr` carries lost sugar (WP-3736).
fn leaf_clean(ast: &slip_kiln::kiln::ast::Ast, item: ScanItem) -> bool {
    match item {
        ScanItem::Type(x) => {
            ast.types.is_canonical(x.ty())
                && !ast.types.flags(x.ty()).intersects(TypeFlags::DEPENDENT_INSTANTIATION)
        }
        ScanItem::Expr(_)
        | ScanItem::Stmt(_)
        | ScanItem::Decl(_)
        | ScanItem::Args(_)
        | ScanItem::Nns(_)
        | ScanItem::TName(_)
        | ScanItem::Profile(_) => false,
    }
}

/// Folds child result `r` into frame `f`: `Some` when that ends `f` (the
/// child has a cause, or `f` passed the bound).
fn sugar_fold(f: &mut SugarFrame, r: SugarRes) -> Option<SugarRes> {
    f.height = f.height.max(r.height.saturating_add(1));
    if f.height > SCAN_HEIGHT_LIMIT {
        return Some(SugarRes { cause: Some(TOO_DEEP), height: f.height });
    }
    r.cause.map(|c| SugarRes { cause: Some(c), height: f.height })
}

/// The lost-sugar cause of `root` (see [`lost_sugar_cause`]), memoised in
/// `m`. Iterative: the frames are on the heap, so no depth of the AST
/// reaches the stack. A node met again while its own children are being
/// read (a cycle, which no AST of Kiln's is known to have) makes the
/// root's scan endless: the root is [`TOO_DEEP`], and no node on the path
/// is memoised.
fn sugar_of(ast: &slip_kiln::kiln::ast::Ast, m: &mut SugarMemo, root: ScanItem) -> Option<Cause> {
    if leaf_clean(ast, root) {
        return None;
    }
    if let Some(r) = m.done.get(&root.key()) {
        return r.cause;
    }
    debug_assert!(m.frames.is_empty() && m.kids.is_empty() && m.on_path.is_empty());
    if let Some(r) = sugar_open(ast, m, root) {
        m.done.insert(root.key(), r);
        return r.cause;
    }
    loop {
        let top = m.frames.last_mut().expect("an open frame");
        let mut res = if top.next == top.start {
            SugarRes { cause: None, height: top.height }
        } else {
            top.next -= 1;
            let child = m.kids[top.next];
            if leaf_clean(ast, child) {
                continue;
            }
            let ck = child.key();
            let r = if let Some(&r) = m.done.get(&ck) {
                r
            } else if m.on_path.contains(&ck) {
                m.frames.clear();
                m.kids.clear();
                m.on_path.clear();
                return Some(TOO_DEEP);
            } else if let Some(r) = sugar_open(ast, m, child) {
                m.done.insert(ck, r);
                r
            } else {
                continue;
            };
            let top = m.frames.last_mut().expect("an open frame");
            match sugar_fold(top, r) {
                Some(res) => res,
                None => continue,
            }
        };
        // `res` ends the top frame; fold it into its parents while it ends
        // them too.
        loop {
            let f = m.frames.pop().expect("an open frame");
            m.on_path.remove(&f.key);
            m.kids.truncate(f.start);
            m.done.insert(f.key, res);
            let Some(parent) = m.frames.last_mut() else {
                return res.cause;
            };
            match sugar_fold(parent, res) {
                Some(r) => res = r,
                None => break,
            }
        }
    }
}

/// Opens `item`: `Some` when it is a leaf (it has a cause of its own or no
/// child the scan reads), else pushes its frame and children.
fn sugar_open(
    ast: &slip_kiln::kiln::ast::Ast,
    m: &mut SugarMemo,
    item: ScanItem,
) -> Option<SugarRes> {
    let start = m.kids.len();
    let own = expand(ast, item, &mut m.kids, &mut m.expr_kids);
    if own.is_some() || m.kids.len() == start {
        m.kids.truncate(start);
        return Some(SugarRes { cause: own, height: 1 });
    }
    m.on_path.insert(item.key());
    m.frames.push(SugarFrame { key: item.key(), start, next: m.kids.len(), height: 1 });
    None
}

/// The cause `item` has of its own, or else its children pushed onto `out`
/// (the scan reads them last pushed first).
#[allow(clippy::too_many_lines, reason = "exhaustive TypeView/Nns/TemplateName/ArgView sugar scan")]
fn expand(
    ast: &slip_kiln::kiln::ast::Ast,
    item: ScanItem,
    out: &mut Vec<ScanItem>,
    expr_kids: &mut Vec<ExprId>,
) -> Option<Cause> {
    let types = &ast.types;
    match item {
        ScanItem::Type(x) => {
            // Non-dependent canonical types can hold neither lost sugar
            // nor a `ProfileId`. Dependent canonical types (such as
            // `DependentBitInt { width: ProfileId }`) may hold a
            // `ProfileId` whose `first_expr` carries lost sugar (WP-3736).
            if leaf_clean(ast, item) {
                return None;
            }
            match types.view(x.ty()) {
                TypeView::DeducedTemplateSpecialization { name, deduced } => {
                    if deduced == Some(QualType::DEPENDENT) {
                        return Some(Cause::Unaccounted(
                            "TypeView/DeducedTemplateSpecialization.deduced",
                        ));
                    }
                    out.push(ScanItem::TName(name));
                    if let Some(d) = deduced {
                        out.push(ScanItem::Type(d));
                    }
                }
                TypeView::TypeOf { operand, underlying, unqual } => match operand {
                    TypeOfOperand::Type(t) => {
                        if unqual && can_acquire_top_level_quals(ast, t) {
                            return Some(Cause::Unaccounted("TypeView/TypeOf.unqual"));
                        }
                        out.push(ScanItem::Type(t));
                    }
                    TypeOfOperand::Expr(e) => {
                        if unqual
                            && let Some(u) = underlying
                            && !matches!(
                                types.view(types.canonical(x).ty()),
                                TypeView::TypeOf { .. }
                            )
                            && can_acquire_top_level_quals(ast, u)
                        {
                            return Some(Cause::Unaccounted("TypeView/TypeOf.unqual"));
                        }
                        out.push(ScanItem::Expr(e));
                        if let Some(u) = underlying {
                            out.push(ScanItem::Type(u));
                        }
                    }
                    TypeOfOperand::Profile(p) => {
                        out.push(ScanItem::Profile(p));
                        if let Some(u) = underlying {
                            out.push(ScanItem::Type(u));
                        }
                    }
                },
                TypeView::Pointer(t)
                | TypeView::LValueRef(t)
                | TypeView::RValueRef(t)
                | TypeView::IncompleteArray(t)
                | TypeView::Complex(t)
                | TypeView::Atomic(t)
                | TypeView::Paren(t) => out.push(ScanItem::Type(t)),
                TypeView::MemberPointer { pointee, class } => {
                    out.push(ScanItem::Type(pointee));
                    out.push(ScanItem::Type(QualType::unqual(class)));
                }
                TypeView::ConstantArray(slip_kiln::kiln::ast::types::ConstArray {
                    elem,
                    size: _,
                    size_expr,
                }) => {
                    out.push(ScanItem::Type(elem));
                    if let Some(e) = size_expr {
                        out.push(ScanItem::Expr(e));
                    }
                }
                TypeView::VariableArray { elem, size } => {
                    out.push(ScanItem::Type(elem));
                    out.push(ScanItem::Expr(size));
                }
                TypeView::DependentSizedArray { elem, size }
                | TypeView::DependentVector { elem, size, kind: _ } => {
                    out.push(ScanItem::Type(elem));
                    match size {
                        ExprOperand::Expr(e) => out.push(ScanItem::Expr(e)),
                        ExprOperand::Profile(p) => out.push(ScanItem::Profile(p)),
                    }
                }
                TypeView::Vector { elem, count: _, kind: _ } => {
                    out.push(ScanItem::Type(elem));
                }
                TypeView::Function(p) => {
                    out.push(ScanItem::Type(p.ret()));
                    for &pt in types.params(&p) {
                        out.push(ScanItem::Type(pt));
                    }
                    match types.exc_spec(&p) {
                        ExcSpec::Dynamic(ts) => {
                            for &et in types.type_list_types(ts) {
                                out.push(ScanItem::Type(et));
                            }
                        }
                        ExcSpec::NoexceptExpr { expr, value } => {
                            out.push(ScanItem::Expr(expr));
                            if let NoexceptValue::Dependent(pr) = value {
                                out.push(ScanItem::Profile(pr));
                            }
                        }
                        ExcSpec::DependentNoexcept(pr) => {
                            out.push(ScanItem::Profile(pr));
                        }
                        ExcSpec::None
                        | ExcSpec::Nothrow
                        | ExcSpec::DynamicNone
                        | ExcSpec::NothrowAttr
                        | ExcSpec::BasicNoexcept
                        | ExcSpec::Deferred(_) => {}
                    }
                }
                TypeView::ExtQual { base, word: _ } => out.push(ScanItem::Type(base)),
                TypeView::DependentAddrSpace { pointee, space } => {
                    out.push(ScanItem::Type(pointee));
                    match space {
                        ExprOperand::Expr(e) => out.push(ScanItem::Expr(e)),
                        ExprOperand::Profile(p) => out.push(ScanItem::Profile(p)),
                    }
                }
                TypeView::Typedef { decl: _, underlying }
                | TypeView::Using { shadow: _, underlying } => {
                    out.push(ScanItem::Type(underlying));
                }
                TypeView::Decltype { expr, underlying } => {
                    out.push(ScanItem::Expr(expr));
                    out.push(ScanItem::Type(underlying));
                }
                TypeView::DependentDecltype(p)
                | TypeView::DependentBitInt { signed: _, width: p } => {
                    out.push(ScanItem::Profile(p));
                }
                TypeView::Elaborated { keyword: _, nns, named } => {
                    if let Some(n) = nns {
                        out.push(ScanItem::Nns(n));
                    }
                    out.push(ScanItem::Type(named));
                }
                TypeView::QualifiedArray { quals: _, base } => {
                    out.push(ScanItem::Type(QualType::unqual(base)));
                }
                TypeView::SubstTemplateTypeParm {
                    replacement,
                    associated: _,
                    index: _,
                    pack_index: _,
                } => out.push(ScanItem::Type(replacement)),
                TypeView::SubstTemplateTypeParmPack { associated: _, index: _, pack } => {
                    out.push(ScanItem::Args(pack));
                }
                TypeView::TemplateSpecialization { name, args, underlying, alias: _ } => {
                    out.push(ScanItem::TName(name));
                    out.push(ScanItem::Args(args));
                    if let Some(u) = underlying {
                        out.push(ScanItem::Type(u));
                    }
                }
                TypeView::InjectedClassName { pattern: _, injected } => {
                    out.push(ScanItem::Type(injected));
                }
                TypeView::DependentName { keyword: _, nns, name: _ } => {
                    out.push(ScanItem::Nns(nns));
                }
                TypeView::DependentTemplateSpecialization { keyword: _, nns, name: _, args } => {
                    out.push(ScanItem::Nns(nns));
                    out.push(ScanItem::Args(args));
                }
                TypeView::PackExpansion { pattern, num_expansions: _ } => {
                    out.push(ScanItem::Type(pattern));
                }
                TypeView::PackIndexing { pattern, index, selected } => {
                    out.push(ScanItem::Type(pattern));
                    match index {
                        ExprOperand::Expr(e) => out.push(ScanItem::Expr(e)),
                        ExprOperand::Profile(p) => out.push(ScanItem::Profile(p)),
                    }
                    if let Some(sel) = selected {
                        out.push(ScanItem::Type(sel));
                    }
                }
                TypeView::UnaryTransform { kind: _, base, result } => {
                    out.push(ScanItem::Type(base));
                    if let Some(r) = result {
                        out.push(ScanItem::Type(r));
                    }
                }
                TypeView::Auto { keyword: _, deduced, concept: _, args, pack: _ } => {
                    if let Some(l) = args {
                        out.push(ScanItem::Args(l));
                    }
                    if let Some(d) = deduced {
                        out.push(ScanItem::Type(d));
                    }
                }
                TypeView::Attributed { kind: _, modified, equivalent } => {
                    out.push(ScanItem::Type(modified));
                    out.push(ScanItem::Type(equivalent));
                }
                TypeView::Decayed { original, adjusted } => {
                    out.push(ScanItem::Type(original));
                    out.push(ScanItem::Type(adjusted));
                }
                TypeView::Splice { operand, designated } => {
                    match operand {
                        ExprOperand::Expr(e) => out.push(ScanItem::Expr(e)),
                        ExprOperand::Profile(p) => out.push(ScanItem::Profile(p)),
                    }
                    if let Some(d) = designated {
                        out.push(ScanItem::Type(d));
                    }
                }
                TypeView::Invalid
                | TypeView::Builtin(_)
                | TypeView::BitInt { signed: _, width: _ }
                | TypeView::Record(_)
                | TypeView::Enum(_)
                | TypeView::UnresolvedUsing(_)
                | TypeView::TemplateTypeParm(_)
                | TypeView::CanonTemplateTypeParm { depth: _, index: _, pack: _ } => {}
            }
        }
        ScanItem::Nns(n) => match types.nns_view(n) {
            Nns::Global | Nns::Splice(_) => {}
            Nns::Namespace { prefix, ns: _ }
            | Nns::NamespaceAlias { prefix, alias: _, ns: _ }
            | Nns::Identifier { prefix, name: _ } => {
                if let Some(p) = prefix {
                    out.push(ScanItem::Nns(p));
                }
            }
            Nns::Type { prefix, ty, template_kw: _ } => {
                out.push(ScanItem::Type(ty));
                if let Some(p) = prefix {
                    out.push(ScanItem::Nns(p));
                }
            }
        },
        ScanItem::TName(n) => match types.template_name_view(n) {
            TemplateName::Qualified { nns, template_kw: _, underlying } => {
                out.push(ScanItem::Nns(nns));
                out.push(ScanItem::TName(underlying));
            }
            TemplateName::DependentIdentifier { nns, name: _ }
            | TemplateName::DependentOperator { nns, op: _ } => {
                out.push(ScanItem::Nns(nns));
            }
            TemplateName::SubstTemplateTemplateParm { replacement, associated: _, index: _ } => {
                out.push(ScanItem::TName(replacement));
            }
            TemplateName::SubstTemplateTemplateParmPack { associated: _, index: _, args } => {
                out.push(ScanItem::Args(args));
            }
            TemplateName::Using { shadow: _, underlying } => {
                out.push(ScanItem::TName(underlying));
            }
            TemplateName::Template(_)
            | TemplateName::TemplateTemplateParm { decl: _, depth: _, index: _, pack: _ }
            | TemplateName::CanonTemplateTemplateParm { depth: _, index: _, pack: _ }
            | TemplateName::Overloaded(_)
            | TemplateName::Splice { expr: _, profile: _ }
            | TemplateName::SpliceProfile(_) => {}
        },
        ScanItem::Args(l) => {
            for a in types.args(l) {
                push_arg_scan(a.view(), out);
            }
        }
        ScanItem::Profile(p) => {
            if let Some(e) = types.profile_expr(p) {
                out.push(ScanItem::Expr(e));
            }
        }
        ScanItem::Expr(e) => push_expr_scan(ast, e, out, expr_kids),
        ScanItem::Stmt(s) => push_stmt_scan(ast, s, out),
        ScanItem::Decl(d) => push_decl_scan(ast, d, out),
    }
    None
}

fn push_arg_scan(v: ArgView, stack: &mut Vec<ScanItem>) {
    match v {
        ArgView::Type(q) => stack.push(ScanItem::Type(q)),
        ArgView::Value { ty, value: _ } => stack.push(ScanItem::Type(ty)),
        ArgView::Template(n) | ArgView::TemplateExpansion { name: n, num_expansions: _ } => {
            stack.push(ScanItem::TName(n));
        }
        ArgView::Expr { expr, profile } => {
            stack.push(ScanItem::Expr(expr));
            if let Some(p) = profile {
                stack.push(ScanItem::Profile(p));
            }
        }
        ArgView::Profile(p) => stack.push(ScanItem::Profile(p)),
        ArgView::Pack(inner) => stack.push(ScanItem::Args(inner)),
        ArgView::Null => {}
    }
}

/// Pushes every written type, template argument list, qualifier, statement,
/// declaration, and child expression of `e` onto `stack` for
/// [`expand`] (WP-106 FR2, WA2).
///
/// Child expressions come from Kiln's own [`ExprArena::children_into`] so
/// this scanner never hand-decodes raw `ExprNode` layout words (`ChooseExpr`,
/// `GenericSelectionExpr`, `CoawaitExpr`, `CoyieldExpr`, etc.). The
/// exhaustive `match` adds only type/qualifier/template-arg/statement/decl
/// operands and the few syntactic/secondary subexpressions `children_into`
/// omits, all via Kiln's typed accessors.
#[allow(clippy::too_many_lines, reason = "exhaustive ExprKind scan without wildcards")]
fn push_expr_scan(
    ast: &slip_kiln::kiln::ast::Ast,
    e: ExprId,
    stack: &mut Vec<ScanItem>,
    kids: &mut Vec<ExprId>,
) {
    use slip_kiln::kiln::ast::expr::{ExprFlags, ExprKind as K, GenericControl, TypeidOperand};
    use slip_kiln::kiln::ast::reflect::Reflectee;
    use slip_kiln::kiln::ast::templates::Requirement;

    let x = &ast.exprs;
    kids.clear();
    x.children_into(e, &ast.lists, kids);
    stack.extend(kids.iter().copied().map(ScanItem::Expr));

    let n = *x.get(e);
    let push_opt = |stack: &mut Vec<ScanItem>, o: Option<ExprId>| {
        if let Some(c) = o {
            stack.push(ScanItem::Expr(c));
        }
    };
    match n.kind() {
        // Expression children already covered completely by `children_into`,
        // with no additional written types, qualifiers, statements, or args.
        K::SubstNonTypeTemplateParmExpr
        | K::CXXBoolLiteralExpr
        | K::AddrLabelExpr
        | K::CXXThisExpr
        | K::PredefinedExpr
        | K::SourceLocExpr
        | K::SizeOfPackExpr
        | K::CXXDefaultArgExpr
        | K::CXXDefaultInitExpr
        | K::ArrayInitIndexExpr
        | K::NoInitExpr
        | K::EmbedExpr
        | K::FunctionParmPackExpr
        | K::CXXInheritedCtorInitExpr
        | K::RecoveryExpr
        | K::CXXExpansionSelectExpr
        | K::ImplicitCastExpr
        | K::ConstantExpr
        | K::MaterializeTemporaryExpr
        | K::CXXBindTemporaryExpr
        | K::ExprWithCleanups
        | K::UnaryOperator
        | K::ParenExpr
        | K::PackExpansionExpr
        | K::CXXNoexceptExpr
        | K::IntegerPackExpr
        | K::CXXDeleteExpr
        | K::ImaginaryLiteral
        | K::CoawaitExpr
        | K::DependentCoawaitExpr
        | K::CoyieldExpr
        | K::CXXStdInitializerListExpr
        | K::ExtVectorElementExpr
        | K::BinaryOperator
        | K::ArraySubscriptExpr
        | K::ArrayInitLoopExpr
        | K::DesignatedInitUpdateExpr
        | K::CXXFoldExpr
        | K::CompoundAssignOperator
        | K::ConditionalOperator
        | K::ChooseExpr
        | K::CallExpr
        | K::CXXMemberCallExpr
        | K::CXXOperatorCallExpr
        | K::UserDefinedLiteral
        | K::BinaryConditionalOperator
        | K::ParenListExpr
        | K::AtomicExpr
        | K::ShuffleVectorExpr
        | K::DesignatedInitExpr
        | K::CXXThrowExpr
        | K::ExpressionTraitExpr => {}
        // `children_into` skips shared/syntactic/secondary subexpressions on
        // these kinds:
        K::OpaqueValueExpr => push_opt(stack, x.opaque_source(e)),
        K::PseudoObjectExpr => stack.push(ScanItem::Expr(x.pseudo_syntactic(e, &ast.lists))),
        K::CXXRewrittenBinaryOperator => {
            let (_, written) = x.rewritten_written(e);
            stack.extend(ast.lists.iter::<ExprId>(written).map(ScanItem::Expr));
        }
        K::InitListExpr => {
            if let Some(syn) = x.syntactic_list(e) {
                stack.push(ScanItem::Expr(syn));
            }
        }
        K::PackIndexingExpr => {
            push_opt(stack, ExprId::try_new(n.a()));
            push_opt(stack, ExprId::try_new(n.b()));
        }
        // Literals / value-inits / typed constructors / VAArg / ConvertVector:
        K::IntegerLiteral
        | K::FloatingLiteral
        | K::CharacterLiteral
        | K::StringLiteral
        | K::CXXNullPtrLiteralExpr
        | K::GNUNullExpr
        | K::ImplicitValueInitExpr
        | K::CXXScalarValueInitExpr
        | K::CXXParenListInitExpr
        | K::CXXConstructExpr
        | K::CXXTemporaryObjectExpr
        | K::VAArgExpr
        | K::ConvertVectorExpr => stack.push(ScanItem::Type(n.ty())),
        K::CompoundLiteralExpr => {
            stack.push(ScanItem::Type(x.compound_literal_written_type(e)));
            stack.push(ScanItem::Type(n.ty()));
        }
        K::OffsetOfExpr => {
            if let Some((t, _)) = x.offsetof_pattern(e) {
                stack.push(ScanItem::Type(t));
            }
            if let Some((t, _)) = x.offsetof_designator(e) {
                stack.push(ScanItem::Type(t));
            }
            stack.push(ScanItem::Type(n.ty()));
        }
        K::DeclRefExpr | K::MemberExpr => {
            stack.push(ScanItem::Type(n.ty()));
            if let Some(r) = x.decl_ref_extra(e) {
                if let Some(q) = r.qualifier {
                    stack.push(ScanItem::Nns(q));
                }
                if let Some(l) = r.template_args {
                    stack.push(ScanItem::Args(l));
                }
            }
            if let Some(m) = x.member_overload(e) {
                if let Some(q) = m.qualifier {
                    stack.push(ScanItem::Nns(q));
                }
                if let Some(l) = m.template_args {
                    stack.push(ScanItem::Args(l));
                }
            }
        }
        K::UnresolvedLookupExpr | K::CXXDependentScopeMemberExpr | K::UnresolvedMemberExpr => {
            if let Some(&q) = ast.templates.expr_nns.get(e) {
                stack.push(ScanItem::Nns(q));
            }
            if let Some(&l) = ast.templates.expr_targs.get(e) {
                stack.push(ScanItem::Args(l));
            }
        }
        K::DependentScopeDeclRefExpr => {
            if let Some(q) = NnsId::try_new(n.a()) {
                stack.push(ScanItem::Nns(q));
            }
            if let Some(&l) = ast.templates.expr_targs.get(e) {
                stack.push(ScanItem::Args(l));
            }
        }
        K::SubstNonTypeTemplateParmPackExpr => {
            stack.push(ScanItem::Args(x.subst_pack_args(e)));
        }
        K::ConceptSpecializationExpr => {
            if let Some(l) = ArgListId::try_new(n.b()) {
                stack.push(ScanItem::Args(l));
            }
        }
        K::GenericSelectionExpr => {
            if let GenericControl::Type(t, _) = x.generic_control(e, &ast.lists) {
                stack.push(ScanItem::Type(t));
            }
            for assoc in x.generic_assocs(e, &ast.lists) {
                if let Some(t) = assoc.ty {
                    stack.push(ScanItem::Type(t));
                }
            }
            stack.push(ScanItem::Type(n.ty()));
        }
        K::CStyleCastExpr
        | K::CXXFunctionalCastExpr
        | K::CXXStaticCastExpr
        | K::CXXConstCastExpr
        | K::CXXReinterpretCastExpr
        | K::CXXDynamicCastExpr
        | K::BuiltinBitCastExpr => {
            if let Some(wt) = x.cast_written_type(e) {
                stack.push(ScanItem::Type(wt));
            }
            stack.push(ScanItem::Type(n.ty()));
        }
        K::CXXUnresolvedConstructExpr => {
            let t = x.unresolved_construct_type(e);
            // `expr_profile::ctad` writes the template name of a dependent
            // CTAD placeholder (`deduced == Some(DEPENDENT)`), so do not
            // refuse the CTAD placeholder itself; still scan its `name`.
            if let TypeView::DeducedTemplateSpecialization { name, deduced: Some(d) } =
                ast.types.view(t.ty())
                && d == QualType::DEPENDENT
            {
                stack.push(ScanItem::TName(name));
            } else {
                stack.push(ScanItem::Type(t));
            }
        }
        K::CXXNewExpr => {
            stack.push(ScanItem::Type(x.new_extra(e).allocated_ty));
        }
        K::CXXPseudoDestructorExpr => {
            let (_, _, destroyed) = x.pseudo_destructor(e);
            if let Some(&q) = ast.templates.expr_nns.get(e) {
                stack.push(ScanItem::Nns(q));
            }
            if let Some(&(q, _)) = ast.templates.pseudo_dtor_first.get(e) {
                stack.push(ScanItem::Type(q));
            }
            stack.push(ScanItem::Type(destroyed));
        }
        K::CXXTypeidExpr => {
            if let TypeidOperand::Type(t) = x.typeid_operand(e) {
                stack.push(ScanItem::Type(t));
            }
        }
        K::UnaryExprOrTypeTraitExpr => {
            if n.has(ExprFlags::ARG_IS_TYPE)
                && let Some(t) = x.trait_type_arg(e)
            {
                stack.push(ScanItem::Type(t));
            }
        }
        K::TypeTraitExpr => {
            stack.extend(ast.lists.iter::<QualType>(x.type_trait_args(e)).map(ScanItem::Type));
        }
        K::ArrayTypeTraitExpr => {
            stack.push(ScanItem::Type(x.array_trait_type(e)));
            push_opt(stack, x.array_trait(e).dim);
        }
        K::RequiresExpr => {
            if let Some(r) = ast.requires_of(e).copied() {
                stack.extend(ast.lists.iter::<DeclId>(r.params).map(ScanItem::Decl));
                for &req in ast.templates.requirements(&r) {
                    match req {
                        Requirement::Simple(c) | Requirement::Nested(c) => {
                            stack.push(ScanItem::Expr(c));
                        }
                        Requirement::Type(t, _) => stack.push(ScanItem::Type(t)),
                        Requirement::Compound { expr: c, noexcept: _, constraint } => {
                            stack.push(ScanItem::Expr(c));
                            push_opt(stack, constraint);
                        }
                    }
                }
            }
        }
        K::StmtExpr => {
            stack.push(ScanItem::Stmt(x.stmt_expr_body(e)));
        }
        K::LambdaExpr => {
            let lam = x.lambda(e);
            for cap in &lam.captures {
                if cap.init
                    && let Some(v) = cap.var
                {
                    stack.push(ScanItem::Decl(v));
                }
            }
            if let Some(op) = lam.call_op {
                stack.push(ScanItem::Decl(op));
                if let Some(tmpl) = ast.described_template(op) {
                    stack.push(ScanItem::Decl(tmpl));
                }
            }
            if let Some(body) = lam.body {
                stack.push(ScanItem::Stmt(body));
            }
        }
        K::CXXReflectExpr => match x.reflect_operand(e) {
            Reflectee::Type(t) => stack.push(ScanItem::Type(t)),
            Reflectee::Template(n) => stack.push(ScanItem::TName(n)),
            Reflectee::Null
            | Reflectee::Decl(_)
            | Reflectee::Namespace(_)
            | Reflectee::NamespaceAlias(_)
            | Reflectee::Value(_)
            | Reflectee::Object(_)
            | Reflectee::BaseSpec(_, _)
            | Reflectee::DataMemberSpec(_)
            | Reflectee::Annotation(_)
            | Reflectee::FnParam(_, _) => {}
        },
        K::CXXSpliceExpr => {
            if let Some(l) = x.splice_template_args(e) {
                stack.push(ScanItem::Args(l));
            }
        }
    }
}

/// Pushes child statements, expressions, and declarations of statement `s`
/// onto `stack` for [`expand`] (WP-106 FR2, WA2 — `StmtExpr` and
/// `LambdaExpr` bodies).
#[allow(clippy::too_many_lines, reason = "exhaustive StmtKind scan without wildcards")]
fn push_stmt_scan(ast: &slip_kiln::kiln::ast::Ast, s: StmtId, stack: &mut Vec<ScanItem>) {
    use slip_kiln::kiln::ast::stmt::StmtKind as S;

    let stmts = &ast.stmts;
    let push_stmt = |stack: &mut Vec<ScanItem>, o: Option<StmtId>| {
        if let Some(x) = o {
            stack.push(ScanItem::Stmt(x));
        }
    };
    let push_expr = |stack: &mut Vec<ScanItem>, o: Option<ExprId>| {
        if let Some(x) = o {
            stack.push(ScanItem::Expr(x));
        }
    };
    let push_decl = |stack: &mut Vec<ScanItem>, o: Option<DeclId>| {
        if let Some(x) = o {
            stack.push(ScanItem::Decl(x));
        }
    };
    match stmts.get(s).kind() {
        S::NullStmt | S::BreakStmt | S::ContinueStmt | S::GotoStmt => {}
        S::CompoundStmt => {
            stack.extend(ast.lists.iter::<StmtId>(stmts.compound_body(s)).map(ScanItem::Stmt));
        }
        S::DeclStmt => {
            stack.extend(ast.lists.iter::<DeclId>(stmts.decl_stmt_decls(s)).map(ScanItem::Decl));
        }
        S::ExprStmt => stack.push(ScanItem::Expr(stmts.expr_stmt_expr(s))),
        S::IfStmt => {
            let d = *stmts.if_data(s);
            push_stmt(stack, d.init);
            push_decl(stack, d.cond_var);
            push_expr(stack, d.cond);
            push_stmt(stack, d.then);
            push_stmt(stack, d.els);
        }
        S::SwitchStmt => {
            let d = *stmts.switch_data(s);
            push_stmt(stack, d.init);
            push_decl(stack, d.cond_var);
            stack.push(ScanItem::Expr(d.cond));
            stack.push(ScanItem::Stmt(d.body));
        }
        S::CaseStmt => {
            let d = *stmts.case_data(s);
            stack.push(ScanItem::Expr(d.lhs));
            push_expr(stack, d.rhs);
            stack.push(ScanItem::Stmt(d.sub));
        }
        S::DefaultStmt => stack.push(ScanItem::Stmt(stmts.default_sub(s))),
        S::WhileStmt | S::DoStmt | S::ForStmt => {
            let d = *stmts.loop_data(s);
            push_stmt(stack, d.init);
            push_decl(stack, d.cond_var);
            push_expr(stack, d.cond);
            push_expr(stack, d.inc);
            push_stmt(stack, d.body);
        }
        S::ReturnStmt => push_expr(stack, stmts.return_value(s)),
        S::LabelStmt | S::AttributedStmt => stack.push(ScanItem::Stmt(stmts.sub_stmt(s))),
        S::IndirectGotoStmt => stack.push(ScanItem::Expr(stmts.indirect_goto_target(s))),
        S::CXXForRangeStmt => {
            let d = *stmts.range_for_data(s);
            push_stmt(stack, d.init);
            stack.push(ScanItem::Decl(d.range));
            push_decl(stack, d.begin);
            push_decl(stack, d.end);
            push_expr(stack, d.cond);
            push_expr(stack, d.inc);
            stack.push(ScanItem::Decl(d.loop_var));
            stack.push(ScanItem::Stmt(d.body));
        }
        S::CXXExpansionStmt => {
            let d = *stmts.expansion_data(s);
            push_stmt(stack, d.init);
            stack.push(ScanItem::Decl(d.decl));
            stack.extend(ast.lists.iter::<ExprId>(d.exprs).map(ScanItem::Expr));
            push_expr(stack, d.range_init);
            stack.push(ScanItem::Stmt(d.body));
            stack.extend(ast.lists.iter::<StmtId>(d.prelude).map(ScanItem::Stmt));
            stack.extend(ast.lists.iter::<StmtId>(d.expansions).map(ScanItem::Stmt));
        }
        S::CXXTryStmt => {
            stack.push(ScanItem::Stmt(stmts.try_block(s)));
            stack.extend(ast.lists.iter::<StmtId>(stmts.try_handlers(s)).map(ScanItem::Stmt));
        }
        S::CXXCatchStmt => {
            push_decl(stack, stmts.catch_var(s));
            stack.push(ScanItem::Stmt(stmts.catch_block(s)));
        }
        S::CoroutineBodyStmt => {
            let d = *stmts.coroutine_body(s);
            stack.push(ScanItem::Stmt(d.body));
            stack.push(ScanItem::Decl(d.promise));
            stack.push(ScanItem::Expr(d.init_suspend));
            stack.push(ScanItem::Expr(d.final_suspend));
            push_stmt(stack, d.on_exception);
            push_stmt(stack, d.on_fallthrough);
            stack.push(ScanItem::Expr(d.allocate));
            stack.push(ScanItem::Expr(d.deallocate));
            stack.push(ScanItem::Expr(d.return_value));
            push_decl(stack, d.result_decl);
            push_stmt(stack, d.return_stmt);
            push_stmt(stack, d.return_on_alloc_failure);
            stack.extend(ast.lists.iter::<StmtId>(d.param_moves).map(ScanItem::Stmt));
        }
        S::CoreturnStmt => {
            push_expr(stack, stmts.coreturn_operand(s));
            push_expr(stack, stmts.coreturn_promise_call(s));
        }
        S::GCCAsmStmt => {
            for op in stmts.asm_operands(s) {
                stack.push(ScanItem::Expr(op.expr));
            }
        }
        S::ContractAssertStmt => stack.push(ScanItem::Expr(stmts.contract_cond(s))),
    }
}

/// Pushes written types, expressions, statements, and nested declarations of
/// local declaration `d` onto `stack` for [`expand`] (WP-106 FR2,
/// WA2 — declarations inside `StmtExpr`, `LambdaExpr`, and `RequiresExpr`).
fn push_decl_scan(ast: &slip_kiln::kiln::ast::Ast, d: DeclId, stack: &mut Vec<ScanItem>) {
    let decls = &ast.decls;
    let n = decls.get(d);
    if let Some(t) = n.ty() {
        stack.push(ScanItem::Type(t));
    }
    if let Some(t) = decls.written_decl_type(d) {
        stack.push(ScanItem::Type(t));
    }
    if let Some(v) = decls.var(d)
        && let Some(init) = v.init
    {
        stack.push(ScanItem::Expr(init));
    }
    if let Some(p) = decls.param(d) {
        if let Some(orig) = p.original_ty {
            stack.push(ScanItem::Type(orig));
        }
        if let Some(def) = p.default_arg {
            stack.push(ScanItem::Expr(def));
        }
    }
    if let Some(f) = decls.function(d) {
        stack.extend(ast.lists.iter::<DeclId>(f.params).map(ScanItem::Decl));
        if let Some(body) = f.body {
            stack.push(ScanItem::Stmt(body));
        }
        if let Some(&req) = ast.templates.trailing_requires.get(d) {
            stack.push(ScanItem::Expr(req));
        }
    }
    if let Some(td) = decls.typedef(d) {
        stack.push(ScanItem::Type(td.underlying));
    }
    if let Some(sa) = decls.static_assert(d) {
        stack.push(ScanItem::Expr(sa.cond));
    }
    if let Some(fi) = decls.field(d) {
        if let Some(init) = fi.init {
            stack.push(ScanItem::Expr(init));
        }
        if let Some(w) = fi.bit_width {
            stack.push(ScanItem::Expr(w));
        }
    }
    if decls.record(d).is_some() {
        for b in decls.bases(d, &ast.lists) {
            stack.push(ScanItem::Type(b.ty));
        }
        stack.extend(ast.members(d).map(ScanItem::Decl));
    }
    if let Some(en) = decls.enumeration(d) {
        if let Some(u) = en.int_type {
            stack.push(ScanItem::Type(u));
        }
        stack.extend(ast.members(d).map(ScanItem::Decl));
    }
    if let Some(ec) = decls.enumerator(d)
        && let Some(init) = ec.init
    {
        stack.push(ScanItem::Expr(init));
    }
    if let Some(ti) = ast.template_info(d) {
        let pl = ast.templates.param_list(ti.params);
        stack.extend(ast.lists.iter::<DeclId>(pl.params).map(ScanItem::Decl));
        if let Some(req) = pl.requires {
            stack.push(ScanItem::Expr(req));
        }
    }
    if let Some(tp) = ast.template_parm(d) {
        if let Some(c) = tp.constraint {
            stack.push(ScanItem::Expr(c));
        }
        if let Some(pl_id) = tp.params {
            let pl = ast.templates.param_list(pl_id);
            stack.extend(ast.lists.iter::<DeclId>(pl.params).map(ScanItem::Decl));
            if let Some(req) = pl.requires {
                stack.push(ScanItem::Expr(req));
            }
        }
    }
    if let Some(&def) = ast.templates.defaults.get(d) {
        push_arg_scan(def.view(), stack);
    }
}

/// The typedefs carrying an alignment that Kiln's layout meets in `q`
/// (digest-kinds §4.2 rule 9), in the order of its walk; `None` past
/// [`SUGAR_LIMIT`] steps. The walk is `Layouter::type_info`'s
/// (`kiln_abi/src/layout/mod.rs:365`): a typedef's underlying type; the
/// base of a cv-qualified array and of an `ExtQual`; the element of an
/// array of any kind and of a complex type; the value type of an atomic
/// type; the referee of a reference (`alignof`); otherwise one step of
/// `Ast::layout_desugar_once`, which makes a
/// class or function template's substituted argument canonical. It ends
/// at a canonical type, whose parts are canonical. A typedef is counted
/// when any of its declarations has an `ALIGNED` attribute or an
/// `alignment` entry (`max_align_attr`, `kiln_abi/src/layout/props.rs:78`).
/// Every such typedef is listed, though the outermost one whose alignment
/// is not 0 decides: one more is a false difference, never a wrong equal.
fn aligned_typedefs(ast: &slip_kiln::kiln::ast::Ast, q: QualType) -> Option<Box<[DeclId]>> {
    let types = &ast.types;
    let mut out = Vec::new();
    let mut x = q;
    for _ in 0..SUGAR_LIMIT {
        if types.is_canonical(x.ty()) {
            return Some(out.into_boxed_slice());
        }
        let view = types.view(x.ty());
        // `if let` rather than a `match`: every other view is one step of
        // `layout_desugar_once`, as in `type_info`'s last arm.
        let next = if let TypeView::Typedef { decl, underlying } = view {
            if carries_alignment(ast, decl) {
                out.push(decl);
            }
            underlying
        } else if let TypeView::QualifiedArray { quals: _, base } = view {
            QualType::unqual(base)
        } else if let TypeView::ExtQual { base, word: _ } = view {
            base
        } else if let TypeView::ConstantArray(a) = view {
            a.elem
        } else if let TypeView::IncompleteArray(elem) | TypeView::Complex(elem) = view {
            elem
        } else if let TypeView::VariableArray { elem, size: _ }
        | TypeView::DependentSizedArray { elem, size: _ } = view
        {
            elem
        } else if let TypeView::Atomic(value) = view {
            value
        } else if let TypeView::LValueRef(r) | TypeView::RValueRef(r) = view {
            // `alignof(T&)` is `alignof(T)` ([expr.alignof]/3). Kiln reads
            // the canonical referee there (`decl_align`, `type_info`): one
            // more fact written, never a wrong equal (`spec/landed/digest/
            // WP-107.md`, "For Kiln").
            r
        } else {
            ast.layout_desugar_once(x)
        };
        if next == x {
            return Some(out.into_boxed_slice());
        }
        x = next;
    }
    None
}

/// Whether typedef `d` carries an alignment: an `ALIGNED` attribute or
/// an `alignment` entry on any of its declarations.
fn carries_alignment(ast: &slip_kiln::kiln::ast::Ast, d: DeclId) -> bool {
    ast.redecls_of(d).any(|r| declaration_aligned(ast, r))
}

/// Whether the declarations of typedef `d` do not all carry the
/// alignment of its first one ([`ALIGNMENT_BY_DECLARATION`]): a
/// declaration has a request the first lacks, or a request has a value
/// that cannot be compared (then they disagree). Since Kiln WP-2830 a
/// declaration's alignment is its own requests and those before it
/// (`Ast::self_and_prev`), so when every request is among the first's,
/// every declaration has the first's alignment. A later request no
/// stricter than the first's but not among them still disagrees. A
/// single declaration agrees.
pub(crate) fn alignment_by_declaration(ast: &slip_kiln::kiln::ast::Ast, d: DeclId) -> bool {
    let Some(first) = alignment_requests(ast, ast.first(d)) else {
        return true;
    };
    for r in ast.redecls_of(d) {
        match alignment_requests(ast, r) {
            Some(mine) if mine.iter().all(|q| first.contains(q)) => {}
            _ => return true,
        }
    }
    false
}

/// One alignment request of a declaration, as Kiln's `max_align_attr`
/// reads it (`kiln_abi/src/layout/props.rs:78`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum AlignRequest {
    /// `aligned` with no argument: the target's biggest alignment.
    Biggest,
    /// A constant argument, in bytes.
    Value(u128),
    /// `alignas(type-id)`: the canonical type, raw.
    Type(u32),
}

/// The alignment requests of declaration `r`, sorted; `None` when one has
/// an argument that is not a constant the AST holds.
fn alignment_requests(ast: &slip_kiln::kiln::ast::Ast, r: DeclId) -> Option<Vec<AlignRequest>> {
    use slip_kiln::kiln::ast::attr::AttrKind;
    use slip_kiln::kiln::ast::{ExprId, RawId};
    let mut out = Vec::new();
    for a in ast.lists.iter::<slip_kiln::kiln::ast::AttrId>(ast.attrs.of_decl(r)) {
        let a = ast.attrs.get(a);
        if a.kind != AttrKind::ALIGNED {
            continue;
        }
        out.push(if let Some(q) = QualType::from_raw(a.b) {
            AlignRequest::Type(ast.types.canonical(q).to_raw())
        } else if let Some(e) = ExprId::from_raw(a.a) {
            AlignRequest::Value(constant_int(ast, e)?)
        } else {
            AlignRequest::Biggest
        });
    }
    if let Some(&e) = ast.decls.cold.alignment.get(r) {
        out.push(AlignRequest::Value(constant_int(ast, e)?));
    }
    out.sort_unstable();
    Some(out)
}

/// The value of an alignment argument Sema checked, read as Kiln's
/// layout reads it (`eval_int`, `kiln_abi/src/layout/props.rs:39`): a
/// `ConstantExpr`'s value, or an integer literal under parentheses and
/// casts. `None` otherwise.
fn constant_int(ast: &slip_kiln::kiln::ast::Ast, mut e: ExprId) -> Option<u128> {
    use slip_kiln::kiln::ast::consts::Scalar;
    use slip_kiln::kiln::ast::expr::ExprKind;
    let scalar = |v| match ast.consts.scalar(v)? {
        Scalar::Int { bits, .. } => bits.to_u128(),
        Scalar::Bool { value, .. } => Some(u128::from(value)),
        _ => None,
    };
    for _ in 0..64 {
        let kind = ast.exprs.get(e).kind();
        if kind == ExprKind::ConstantExpr {
            if let Some(v) = ast.exprs.constant_value(e) {
                return scalar(v);
            }
            e = ast.exprs.operand(e);
        } else if kind == ExprKind::IntegerLiteral {
            return match ast.exprs.int_value(e) {
                Some(v) => Some(u128::from(v)),
                None => ast.exprs.literal_const(e).and_then(scalar),
            };
        } else if kind == ExprKind::ParenExpr || kind.is_cast() {
            e = ast.exprs.operand(e);
        } else {
            return None;
        }
    }
    None
}

/// Whether declaration `r` itself has an `ALIGNED` attribute or an
/// `alignment` entry.
fn declaration_aligned(ast: &slip_kiln::kiln::ast::Ast, r: DeclId) -> bool {
    use slip_kiln::kiln::ast::attr::AttrKind;
    ast.lists
        .iter::<slip_kiln::kiln::ast::AttrId>(ast.attrs.of_decl(r))
        .any(|a| ast.attrs.get(a).kind == AttrKind::ALIGNED)
        || ast.decls.cold.alignment.get(r).is_some()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use slip_kiln::kiln::ast::QualType;
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::ast::ids::DeclId;
    use slip_kiln::kiln::ast::types::TypeView;
    use slip_model::Digest;
    use slip_model::keys::RuleTable;

    use crate::walk::Walk;
    use crate::{Cause, Detail, Input, Options};

    type UnitMap = BTreeMap<Digest, (Digest, Option<Cause>)>;

    fn walk_in_two_orders(src: &str) -> (UnitMap, UnitMap) {
        walk_files_in_two_orders(&[("main.cpp", src)])
    }

    fn walk_files_in_two_orders(files: &[(&str, &str)]) -> (UnitMap, UnitMap) {
        std::thread::scope(|sc| {
            std::thread::Builder::new()
                .stack_size(crate::STACK_SIZE)
                .spawn_scoped(sc, || {
                    let snippet = slip_kiln::snippet::Snippet {
                        files,
                        main: "main.cpp",
                        include: &[""],
                        std: "c++20",
                    };
                    slip_kiln::snippet::parse(&snippet, |p| {
                        assert_eq!(p.errors, 0, "{}", p.diagnostics);
                        let path = |_| Vec::new();
                        let input = Input {
                            ast: p.ast,
                            sm: p.sm,
                            subject_path: &path,
                            inclusions: Some(p.inclusions()),
                        };
                        let rules = RuleTable::empty();
                        let options = Options {
                            rules: &rules,
                            read_only: crate::ReadOnly::NO_FILE,
                            detail: Detail::None,
                            names: false,
                            rule_use: false,
                            existing: &[],
                            existing_local: &[],
                            owned_lists: false,
                            reach_net: false,
                        };
                        let collect = |reverse: bool| {
                            let mut w = Walk::new(&input, &rules);
                            crate::units::collect(&mut w);
                            crate::local::number_all(&mut w);
                            if reverse {
                                w.queue.reverse();
                            }
                            let mut written = Vec::new();
                            let mut i = 0;
                            while i < w.queue.len() {
                                let (e, class) = w.queue[i];
                                i += 1;
                                if let Some(u) = crate::units::write(&mut w, e, class) {
                                    written.push(u);
                                }
                            }
                            let _ = &options;
                            written
                                .into_iter()
                                .map(|u| (u.key, (u.digest, u.cause())))
                                .collect::<BTreeMap<_, _>>()
                        };
                        (collect(false), collect(true))
                    })
                    .expect("parses")
                })
                .expect("a thread")
                .join()
                .expect("the walk")
        })
    }

    // WP-106 item 6: digesting the units of one source in forward and
    // reverse order must produce identical digests for every unit,
    // including when a canonical type's profile contains a full-walked
    // expression shared between a namespace-scope unit and a local class.
    #[test]
    fn type_memo_independent_of_unit_order() {
        let src = "\
            template <class T> using D = decltype(__builtin_choose_expr(true, __builtin_FUNCTION(), \"\"), T());\n\
            template <class T> struct Box { D<T> *p; };\n\
            template <class T> void ft() {\n\
                struct L {\n\
                    D<T> *p;\n\
                };\n\
            }\n";
        let (fwd, rev) = walk_in_two_orders(src);
        assert_eq!(fwd, rev, "unit digests must not depend on which unit asked for a type first");
    }

    // WP-106 item 6 & mutation check: a type digest that references a
    // local entity of its unit is memoised in `unit.types`, never in the
    // parse-wide `type_memo`.
    #[test]
    fn local_type_memo_is_per_unit() {
        let src = "\
            template <class T> void f(T t) {\n\
                int a = 0;\n\
                int b = 1;\n\
                decltype(a + t) x;\n\
                decltype(b + t) y;\n\
                (void)x; (void)y;\n\
            }\n";
        std::thread::scope(|sc| {
            std::thread::Builder::new()
                .stack_size(crate::STACK_SIZE)
                .spawn_scoped(sc, || {
                    let files = [("main.cpp", src)];
                    let snippet = slip_kiln::snippet::Snippet {
                        files: &files,
                        main: "main.cpp",
                        include: &[""],
                        std: "c++20",
                    };
                    slip_kiln::snippet::parse(&snippet, |p| {
                        assert_eq!(p.errors, 0, "{}", p.diagnostics);
                        let path = |_| Vec::new();
                        let input = Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
                        let rules = RuleTable::empty();
                        let mut w = Walk::new(&input, &rules);
                        // Find the `DependentDecltype` type of `x`.
                        let x_ty = p
                            .ast
                            .decls
                            .ids()
                            .find_map(|d: DeclId| {
                                let n = p.ast.decls.get(d);
                                (n.kind() == DeclKind::Var
                                    && n.name().as_ident().is_some_and(|s| {
                                        p.ast.symbols().as_str(s) == "x"
                                    }))
                                .then(|| n.ty())
                                .flatten()
                            })
                            .expect("local var x");
                        let c = p.ast.types.canonical(x_ty);
                        assert!(
                            matches!(p.ast.types.view(c.ty()), TypeView::DependentDecltype(_)),
                            "expected DependentDecltype"
                        );
                        // Digesting `x_ty` in a unit where `a` has ordinal 0 vs ordinal 1:
                        let t0 = w.type_digest(x_ty, false);
                        assert!(
                            !w.type_memo.contains_key(&c.to_raw()),
                            "a type referencing a local variable must not enter parse-wide type_memo"
                        );
                        assert!(
                            w.unit.types.contains_key(&u64::from(c.to_raw())),
                            "must be memoised in unit.types"
                        );
                        // Start a fresh unit where `next_local` is already 5:
                        drop(w.take_unit());
                        w.unit.next_local = 5;
                        let t5 = w.type_digest(x_ty, false);
                        assert_ne!(
                            t0.digest, t5.digest,
                            "type referencing a local variable must reflect the asking unit's ordinal"
                        );
                    })
                    .expect("parses");
                })
                .expect("a thread")
                .join()
                .expect("the walk");
        });
    }

    // WP-106 defects #2 & #3: `lost_sugar_cause` marks the returned
    // `TypeRef` indeterminate without poisoning the parse-wide `type_memo`
    // for the underlying canonical type.
    #[test]
    fn lost_sugar_does_not_poison_type_memo() {
        let src = "\
            template <class T> struct A { A(T); };\n\
            template <class T> struct S {\n\
                __typeof_unqual__(T) u;\n\
                T plain;\n\
            };\n\
            template <class T> void f(T t) { A x(t); (void)x; }\n";
        std::thread::scope(|sc| {
            std::thread::Builder::new()
                .stack_size(crate::STACK_SIZE)
                .spawn_scoped(sc, || {
                    let files = [("main.cpp", src)];
                    let snippet = slip_kiln::snippet::Snippet {
                        files: &files,
                        main: "main.cpp",
                        include: &[""],
                        std: "c++20",
                    };
                    slip_kiln::snippet::parse(&snippet, |p| {
                        assert_eq!(p.errors, 0, "{}", p.diagnostics);
                        let path = |_| Vec::new();
                        let input = Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
                        let rules = RuleTable::empty();
                        let mut w = Walk::new(&input, &rules);
                        let find_ty = |name: &str| {
                            p.ast
                                .decls
                                .ids()
                                .find_map(|d: DeclId| {
                                    let n = p.ast.decls.get(d);
                                    n.name()
                                        .as_ident()
                                        .is_some_and(|s| p.ast.symbols().as_str(s) == name)
                                        .then(|| n.ty())
                                        .flatten()
                                })
                                .unwrap_or_else(|| panic!("decl {name}"))
                        };
                        let u_ty = find_ty("u");
                        let plain_ty = find_ty("plain");
                        let x_ty = find_ty("x");
                        let tu = w.type_digest(u_ty, false);
                        assert_eq!(
                            tu.cause,
                            Some(Cause::Unaccounted("TypeView/TypeOf.unqual")),
                            "__typeof_unqual__(T) must be indeterminate"
                        );
                        let tp = w.type_digest(plain_ty, false);
                        assert_eq!(
                            tp.cause, None,
                            "plain T must not inherit __typeof_unqual__(T)'s cause via type_memo"
                        );
                        let tx = w.type_digest(x_ty, false);
                        assert_eq!(
                            tx.cause,
                            Some(Cause::Unaccounted(
                                "TypeView/DeducedTemplateSpecialization.deduced"
                            )),
                            "dependent CTAD variable must be indeterminate"
                        );
                        let tdep = w.type_digest(QualType::DEPENDENT, false);
                        assert_eq!(
                            tdep.cause, None,
                            "QualType::DEPENDENT must not inherit dependent CTAD's cause via type_memo"
                        );
                    })
                    .expect("parses");
                })
                .expect("a thread")
                .join()
                .expect("the walk");
        });
    }

    // WP-106 item 7: synthetic AST coverage for §4.3/§4.5/§4.6 rows that
    // Kiln's C++ frontend never produces from source (`untested.txt`).
    #[test]
    #[allow(clippy::too_many_lines, reason = "covers unreachable synthetic rows in one Ast")]
    fn unreachable_rows_are_written() {
        use std::sync::Arc;

        use slip_kiln::kiln::ast::types::{
            AutoKeyword, CallConv, ExcSpec, FuncInfo, Nns, TagKeyword, TemplateArg, TemplateName,
            TypeContext,
        };
        use slip_kiln::kiln::ast::{Ast, QualType};
        use slip_kiln::kiln::source::SourceManager;
        use slip_kiln::kiln::source::symbol::Interner;

        use crate::stream::Stream;

        let interner = Arc::new(Interner::new());
        let sym_x = interner.intern("x");
        let mut ast = Ast::new(interner, TypeContext::default());

        // CallConv::{C, SysV, Aapcs, AapcsVfp}
        let fn_cc = |ast: &mut Ast, cc: CallConv| {
            let fi = FuncInfo::default().with_cc(cc);
            ast.types.function(QualType::VOID, &[], fi, ExcSpec::None)
        };
        let fn_def = fn_cc(&mut ast, CallConv::Default);
        let fn_c = fn_cc(&mut ast, CallConv::C);
        let fn_sysv = fn_cc(&mut ast, CallConv::SysV);
        let fn_aapcs = fn_cc(&mut ast, CallConv::Aapcs);
        let fn_aapcs_vfp = fn_cc(&mut ast, CallConv::AapcsVfp);

        // FuncInfo::no_proto -> Cause::Unsupported("FuncInfo/0-no-proto")
        let fn_noproto = ast.types.function(
            QualType::INT,
            &[],
            FuncInfo::default().with_no_proto(true),
            ExcSpec::None,
        );

        // TagKeyword::Interface against TagKeyword::Struct
        let t_parm = ast.types.canon_template_type_parm(0, 0, false);
        let t_parm_pack = ast.types.canon_template_type_parm(0, 0, true);
        let t_nns =
            ast.types.nns(Nns::Type { prefix: None, ty: t_parm.into(), template_kw: false });
        let dep_iface = ast.types.dependent_name(TagKeyword::Interface, t_nns, sym_x);
        let dep_struct = ast.types.dependent_name(TagKeyword::Struct, t_nns, sym_x);

        // PackExpansion.num_expansions isolated (same pattern: None vs Some(2) vs Some(3))
        let pe_none = ast.types.pack_expansion(t_parm_pack.into(), None);
        let pe_2 = ast.types.pack_expansion(t_parm_pack.into(), Some(2));
        let pe_3 = ast.types.pack_expansion(t_parm_pack.into(), Some(3));

        // TypeView::Auto.pack: true vs false
        let auto_pack = ast.types.auto_type(AutoKeyword::Auto, None, None, None, true);
        let auto_plain = ast.types.auto_type(AutoKeyword::Auto, None, None, None, false);

        // CanonTemplateTemplateParm.pack isolated, ArgView::Null, and
        // ArgView::TemplateExpansion.num_expansions isolated
        let ttp_single = ast.types.template_name(TemplateName::CanonTemplateTemplateParm {
            depth: 0,
            index: 0,
            pack: false,
        });
        let ttp = ast.types.template_name(TemplateName::CanonTemplateTemplateParm {
            depth: 0,
            index: 0,
            pack: true,
        });
        let args_null = ast.types.arg_list(&[TemplateArg::NULL]);
        let args_te_none = ast.types.arg_list(&[TemplateArg::template_expansion(ttp, None)]);
        let args_te_2 = ast.types.arg_list(&[TemplateArg::template_expansion(ttp, Some(2))]);
        let args_te_3 = ast.types.arg_list(&[TemplateArg::template_expansion(ttp, Some(3))]);

        // TemplateName::Overloaded (empty vs distinct sets are handled by write_refs_sorted)
        let overloaded = ast.types.overloaded_template_name(&[]);

        let sm = SourceManager::new();
        let rules = RuleTable::empty();
        let path = |_| Vec::new();
        let input = Input { ast: &ast, sm: &sm, subject_path: &path, inclusions: None };
        let mut w = Walk::new(&input, &rules);

        let mut s_inv = Stream::new();
        w.write_view(&mut s_inv, TypeView::Invalid, false);
        assert_eq!(
            s_inv.finish(crate::stream::TYPE_TAG).cause,
            Some(Cause::Unsupported("TypeView/Invalid"))
        );
        assert_eq!(
            w.type_digest(fn_noproto, false).cause,
            Some(Cause::Unsupported("FuncInfo/0-no-proto"))
        );

        let ccs =
            [fn_def, fn_c, fn_sysv, fn_aapcs, fn_aapcs_vfp].map(|q| w.type_digest(q, false).digest);
        for i in 0..ccs.len() {
            for j in (i + 1)..ccs.len() {
                assert_ne!(ccs[i], ccs[j], "CallConv variants {i} and {j} must differ");
            }
        }

        assert_ne!(
            w.type_digest(dep_iface, false).digest,
            w.type_digest(dep_struct, false).digest,
            "TagKeyword::Interface must differ from Struct"
        );
        assert_ne!(
            w.type_digest(t_parm.into(), false).digest,
            w.type_digest(t_parm_pack.into(), false).digest,
            "CanonTemplateTypeParm.pack false vs true must differ"
        );
        let d_pe_none = w.type_digest(pe_none, false).digest;
        let d_pe_2 = w.type_digest(pe_2, false).digest;
        let d_pe_3 = w.type_digest(pe_3, false).digest;
        assert_ne!(d_pe_none, d_pe_2, "PackExpansion num_expansions None vs Some(2)");
        assert_ne!(d_pe_2, d_pe_3, "PackExpansion num_expansions Some(2) vs Some(3)");
        assert_ne!(
            w.type_digest(auto_pack, false).digest,
            w.type_digest(auto_plain, false).digest,
            "Auto.pack true vs false must differ"
        );

        let bytes_of_args = |w: &mut Walk<'_>, l| {
            let mut s = Stream::new();
            w.write_args(&mut s, l);
            s.as_bytes().to_vec()
        };
        let b_null = bytes_of_args(&mut w, args_null);
        let b_te_none = bytes_of_args(&mut w, args_te_none);
        let b_te_2 = bytes_of_args(&mut w, args_te_2);
        let b_te_3 = bytes_of_args(&mut w, args_te_3);
        assert_ne!(b_null, b_te_none);
        assert_ne!(b_te_none, b_te_2);
        assert_ne!(b_te_2, b_te_3);

        let mut s_ov = Stream::new();
        w.write_template_name(&mut s_ov, overloaded);
        let mut s_ttp = Stream::new();
        w.write_template_name(&mut s_ttp, ttp);
        let mut s_ttp_single = Stream::new();
        w.write_template_name(&mut s_ttp_single, ttp_single);
        assert_ne!(s_ov.as_bytes(), s_ttp.as_bytes());
        assert_ne!(
            s_ttp_single.as_bytes(),
            s_ttp.as_bytes(),
            "CanonTemplateTemplateParm.pack false vs true must differ"
        );
    }

    // WP-106 FR1: pin `BuiltinType::{BoundMember, BuiltinFn, Overload}` so
    // both skipping the row tag and writing any constant tag fail, and verify
    // W3 memo-independence in both declaration orders (`f` first and `g` first).
    #[test]
    #[allow(clippy::too_many_lines, reason = "pins placeholders, R05 Using, and W1/W2/W3 paths")]
    fn isolated_builtin_placeholders_and_w3_memo_order() {
        use std::sync::Arc;

        use slip_kiln::kiln::ast::types::TypeContext;
        use slip_kiln::kiln::ast::{Ast, QualType};
        use slip_kiln::kiln::source::SourceManager;
        use slip_kiln::kiln::source::symbol::Interner;

        use crate::stream::{FlagWord, Stream, TYPE_TAG};
        use crate::tables::{builtin_type, type_view};

        let interner = Arc::new(Interner::new());
        let ast = Ast::new(interner, TypeContext::default());
        let sm = SourceManager::new();
        let rules = RuleTable::empty();
        let path = |_| Vec::new();
        let input = Input { ast: &ast, sm: &sm, subject_path: &path, inclusions: None };
        let mut w = Walk::new(&input, &rules);

        let placeholders = [
            (QualType::BOUND_MEMBER, builtin_type::BOUND_MEMBER, "BoundMember"),
            (QualType::BUILTIN_FN, builtin_type::BUILTIN_FN, "BuiltinFn"),
            (QualType::OVERLOAD, builtin_type::OVERLOAD, "Overload"),
            (QualType::DEPENDENT, builtin_type::DEPENDENT, "Dependent"),
            (QualType::VOID, builtin_type::VOID, "Void"),
            (QualType::INT, builtin_type::INT, "Int"),
        ];
        let mut digests = Vec::new();
        for &(qt, row, name) in &placeholders {
            let got = w.type_digest(qt, false);
            assert_eq!(got.cause, None, "{name} must be determinate");
            let mut expected = Stream::new();
            expected
                .flags(FlagWord::new().bit(false).bit(false).bit(false))
                .tag(type_view::BUILTIN)
                .tag(row);
            assert_eq!(
                got.digest,
                expected.finish(TYPE_TAG).digest,
                "{name} must encode exact BuiltinType tag (kills skip and constant mutations)"
            );
            digests.push((got.digest, name));
        }
        for i in 0..digests.len() {
            for j in (i + 1)..digests.len() {
                assert_ne!(
                    digests[i].0, digests[j].0,
                    "BuiltinType {} and {} must have distinct digests",
                    digests[i].1, digests[j].1
                );
            }
        }

        // R05 (Using): `TypeContext::using_type` has no callers in `kiln_sema`
        // at pin `040bc36bf`, so pin the lost-sugar scan's `TypeView::Using` arm
        // directly on a synthetic AST.
        {
            let interner = Arc::new(Interner::new());
            let mut ast_u = Ast::new(interner, TypeContext::default());
            let t_parm = ast_u.types.canon_template_type_parm(0, 0, false);
            let t_unqual = ast_u.types.typeof_type(t_parm.into(), true);
            let using_ty = ast_u.types.using_type(DeclId::new(1), t_unqual);
            let sm_u = SourceManager::new();
            let rules_u = RuleTable::empty();
            let path_u = |_| Vec::new();
            let input_u = Input { ast: &ast_u, sm: &sm_u, subject_path: &path_u, inclusions: None };
            let mut wu = Walk::new(&input_u, &rules_u);
            assert_eq!(
                wu.type_digest(using_ty.into(), false).cause,
                Some(Cause::Unaccounted("TypeView/TypeOf.unqual")),
                "R05: the lost-sugar scan must scan through TypeView::Using"
            );
        }

        // W1 (`expr_profile.rs:810`) and W2 (`write_args` key/profile branch):
        // pin both paths directly without any other unit-level walk masking them.
        {
            let src = "\
                template <class T> using U = __typeof_unqual__(T);\n\
                template <class T> auto f(T t) -> decltype(U<T>(t));\n\
                template <class A, class C> struct X {};\n\
                template <class T> struct X<T, U<T>> {};\n";
            let files = [("main.cpp", src)];
            let snippet = slip_kiln::snippet::Snippet {
                files: &files,
                main: "main.cpp",
                include: &[""],
                std: "c++20",
            };
            slip_kiln::snippet::parse(&snippet, |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |_| Vec::new();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let rules = RuleTable::empty();
                let mut w = Walk::new(&input, &rules);

                // W1: directly profile the `CXXUnresolvedConstructExpr` `U<T>(t)`.
                let u_expr = (1..=p.ast.exprs.len())
                    .find_map(|i| {
                        let e = slip_kiln::kiln::ast::ExprId::try_new(u32::try_from(i).ok()?)?;
                        (p.ast.exprs.get(e).kind()
                            == slip_kiln::kiln::ast::expr::ExprKind::CXXUnresolvedConstructExpr)
                            .then_some(e)
                    })
                    .expect("CXXUnresolvedConstructExpr for U<T>(t)");
                let mut s = Stream::new();
                w.in_key += 1;
                crate::expr_dep::profile_expr(&mut w, &mut s, u_expr);
                w.in_key -= 1;
                assert_eq!(
                    s.cause(),
                    Some(Cause::Unaccounted("TypeView/TypeOf.unqual")),
                    "W1: expr_profile CXXUnresolvedConstructExpr must scan written U<T>"
                );

                // W2 key/profile branch: directly call `write_args` with `in_key > 0`
                // on the partial specialisation's sugared `pi.args` (`<T, U<T>>`).
                let pi_args = p
                    .ast
                    .decls
                    .ids()
                    .find_map(|d: DeclId| p.ast.partial_spec_info(d).map(|(_, pi)| pi.args))
                    .expect("partial spec X<T, U<T>>");
                let mut ks = Stream::new();
                w.in_key += 1;
                w.write_args(&mut ks, pi_args);
                w.in_key -= 1;
                assert_eq!(
                    ks.cause(),
                    Some(Cause::Unaccounted("TypeView/TypeOf.unqual")),
                    "W2: write_args non-unit_level (key/profile) branch must scan sugared args"
                );
            })
            .expect("parses");
        }

        // W3 + WA1 (Kiln WP-3736 / K2): `decltype(static_cast<T>(t))` vs
        // `decltype(static_cast<__typeof_unqual__(T)>(t))` in both source
        // orders (`f` first and `g` first), plus 3-unit order-independence:
        // - `f` first: `ProfileId::first_expr` is `f`'s plain `T`, so only `g`
        //   is indeterminate and `f` stays determinate.
        // - `g` first: `ProfileId::first_expr` is `g`'s `__typeof_unqual__(T)`,
        //   so `expr_dep::profile` poisons the shared profile once per
        //   `ProfileId` (both `g` and `f` are indeterminate, matching Kiln's
        //   merge in WP-3736).
        // In every arrangement, forward and reverse unit-walk orders agree.
        let plain_first = "\
            template <class T> auto f(T t) -> decltype(static_cast<T>(t));\n\
            template <class T> auto g(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));\n";
        let unqual_first = "\
            template <class T> auto g(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));\n\
            template <class T> auto f(T t) -> decltype(static_cast<T>(t));\n";
        let three_pos1 = "\
            template <class T> auto g1(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));\n\
            template <class T> auto g2(T t) -> decltype(static_cast<T>(t));\n\
            template <class T> auto g3(T t) -> decltype(static_cast<T>(t));\n";
        let three_pos2 = "\
            template <class T> auto g1(T t) -> decltype(static_cast<T>(t));\n\
            template <class T> auto g2(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));\n\
            template <class T> auto g3(T t) -> decltype(static_cast<T>(t));\n";
        let three_pos3 = "\
            template <class T> auto g1(T t) -> decltype(static_cast<T>(t));\n\
            template <class T> auto g2(T t) -> decltype(static_cast<T>(t));\n\
            template <class T> auto g3(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));\n";
        for (label, src, expected_indet) in [
            ("f-first", plain_first, 1usize),
            ("g-first", unqual_first, 2),
            ("3-units-pos1", three_pos1, 3),
            ("3-units-pos2", three_pos2, 1),
            ("3-units-pos3", three_pos3, 1),
        ] {
            let (fwd, rev) = walk_in_two_orders(src);
            assert_eq!(fwd, rev, "W3/WA1 {label}: digests/causes must not depend on unit order");
            let indet = fwd
                .values()
                .filter(|(_, c)| *c == Some(Cause::Unaccounted("TypeView/TypeOf.unqual")))
                .count();
            assert_eq!(
                indet, expected_indet,
                "W3/WA1 {label}: unexpected number of TypeView/TypeOf.unqual indeterminate units"
            );
        }

        // WA2 unit pins for `LambdaExpr` and `CoawaitExpr`: verify exact
        // `TypeView/TypeOf.unqual` cause from `lost_sugar_cause` (not merely
        // `local/lambda-in-type` or `TypeView/VariableArray`), and verify
        // `CoawaitExpr` with a `ListId` in `n.a` scans via `children_into`
        // without panicking.
        {
            let wa2_src = "\
                namespace std {\n\
                template <class = void> struct coroutine_handle { static coroutine_handle from_address(void*); void* address() const; };\n\
                template <class R, class...> struct coroutine_traits { struct promise_type {\n\
                  struct Await { bool await_ready() noexcept; template <class P> void await_suspend(P) noexcept; int await_resume() noexcept; };\n\
                  R get_return_object(); Await initial_suspend(); Await final_suspend() noexcept;\n\
                  void return_void(); void unhandled_exception();\n\
                }; };\n\
                }\n\
                struct Task {};\n\
                struct A {\n\
                  template <class P> A(P);\n\
                  bool await_ready() noexcept; template <class P> void await_suspend(P) noexcept; int await_resume() noexcept;\n\
                };\n\
                template <class T> using U = __typeof_unqual__(T);\n\
                template <class T> int lam_fn(T) {\n\
                  using X = decltype(([](U<T> *) {}, 0));\n\
                  return (int)sizeof(X);\n\
                }\n\
                Task coawait_fn() {\n\
                  int k = co_await A((__typeof_unqual__(_Atomic int) *)0);\n\
                  (void)k;\n\
                  co_return;\n\
                }\n";
            let files = [("main.cpp", wa2_src)];
            let snippet = slip_kiln::snippet::Snippet {
                files: &files,
                main: "main.cpp",
                include: &[""],
                std: "c++20",
            };
            slip_kiln::snippet::parse(&snippet, |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let x_ty = p
                    .ast
                    .decls
                    .ids()
                    .find_map(|d: DeclId| {
                        let n = p.ast.decls.get(d);
                        (n.kind() == DeclKind::TypeAlias
                            && n.name()
                                .as_ident()
                                .is_some_and(|s| p.ast.symbols().as_str(s) == "X"))
                        .then(|| p.ast.decls.typedef(d).map(|td| td.underlying))
                        .flatten()
                    })
                    .expect("alias X in lam_fn");
                assert_eq!(
                    super::lost_sugar_cause(p.ast, x_ty),
                    Some(Cause::Unaccounted("TypeView/TypeOf.unqual")),
                    "WA2: LambdaExpr param type inside decltype must be scanned by the lost-sugar scan"
                );
                let coawait_e = (1..=p.ast.exprs.len())
                    .find_map(|i| {
                        let e = slip_kiln::kiln::ast::ExprId::try_new(u32::try_from(i).ok()?)?;
                        (p.ast.exprs.get(e).kind()
                            == slip_kiln::kiln::ast::expr::ExprKind::CoawaitExpr
                            && !p.ast.exprs.coawait_is_implicit(e))
                        .then_some(e)
                    })
                    .expect("explicit CoawaitExpr in coawait_fn");
                assert_eq!(
                    super::lost_sugar_expr_cause(p.ast, coawait_e),
                    Some(Cause::Unaccounted("TypeView/TypeOf.unqual")),
                    "WA2: CoawaitExpr must scan via children_into without misreading ListId"
                );
            })
            .expect("parses");
        }
    }

    // WP-106 mutation checks for `write_canonical_args` (`ArgView::Expr`
    // with profile normalises to `ArgView::Profile`), `write_canonical_nns`
    // (sugar prefix on `Nns::Type` is stripped), and `TypeFlags::CONTAINS_ERROR`
    // on a canonical type without `BuiltinType::Error`.
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "tests canonical_args, canonical_nns and CONTAINS_ERROR"
    )]
    fn canonical_nns_args_and_error_flag() {
        use slip_kiln::kiln::ast::types::{TypeFlags, TypeView};

        use crate::stream::Stream;

        let src = "\
            namespace n { template <class T> struct Box { using x = int; }; }\n\
            template <int N> struct A {};\n\
            template <int N, class T> void f(A<N + 1> a, typename n::Box<T>::x b) { (void)a; (void)b; }\n";
        std::thread::scope(|sc| {
            std::thread::Builder::new()
                .stack_size(crate::STACK_SIZE)
                .spawn_scoped(sc, || {
                    let files = [("main.cpp", src)];
                    let snippet = slip_kiln::snippet::Snippet {
                        files: &files,
                        main: "main.cpp",
                        include: &[""],
                        std: "c++20",
                    };
                    slip_kiln::snippet::parse(&snippet, |p| {
                        assert_eq!(p.errors, 0, "{}", p.diagnostics);
                        let find_ty = |name: &str| {
                            p.ast
                                .decls
                                .ids()
                                .find_map(|d: DeclId| {
                                    let n = p.ast.decls.get(d);
                                    n.name()
                                        .as_ident()
                                        .is_some_and(|s| p.ast.symbols().as_str(s) == name)
                                        .then(|| n.ty())
                                        .flatten()
                                })
                                .unwrap_or_else(|| panic!("param {name}"))
                        };
                        let a_ty = find_ty("a");
                        let b_ty = find_ty("b");
                        let l_written = match p.ast.types.view(a_ty.ty()) {
                            TypeView::TemplateSpecialization { args, .. } => args,
                            other => panic!("expected TemplateSpecialization, got {other:?}"),
                        };
                        let l_canon = p.ast.types.canonical_args(l_written);
                        assert_ne!(l_written, l_canon, "expected non-canonical arg list");
                        let nns_written = match p.ast.types.view(b_ty.ty()) {
                            TypeView::DependentName { nns, .. } => nns,
                            other => panic!("expected DependentName, got {other:?}"),
                        };
                        let nns_canon = p.ast.types.canonical_nns(nns_written);
                        assert_ne!(nns_written, nns_canon, "expected non-canonical Nns");
                        let rules = RuleTable::empty();
                        let path = |_| Vec::new();
                        let input = Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
                        let mut w = Walk::new(&input, &rules);
                        let mut s1 = Stream::new();
                        w.write_canonical_args(&mut s1, l_written);
                        let mut s2 = Stream::new();
                        w.write_canonical_args(&mut s2, l_canon);
                        assert_eq!(
                            s1.as_bytes(),
                            s2.as_bytes(),
                            "canonical_args must normalise written Expr{{profile: Some(p)}} to Profile(p)"
                        );
                        let mut n1 = Stream::new();
                        w.write_canonical_nns(&mut n1, nns_written);
                        let mut n2 = Stream::new();
                        w.write_canonical_nns(&mut n2, nns_canon);
                        assert_eq!(
                            n1.as_bytes(),
                            n2.as_bytes(),
                            "canonical_nns must strip sugar prefix on Nns::Type"
                        );
                    })
                    .expect("parses");

                    // Now test `TypeFlags::CONTAINS_ERROR` on a pointer to an error
                    // type: `type_stream` checks `CONTAINS_ERROR` before recursing
                    // into `BuiltinType::Error`, so the cause must be `Cause::Error`
                    // (not `Cause::Unsupported("BuiltinType/Error")`).
                    let err_src = "decltype(undeclared) *v;\n";
                    let err_files = [("main.cpp", err_src)];
                    let err_snip = slip_kiln::snippet::Snippet {
                        files: &err_files,
                        main: "main.cpp",
                        include: &[""],
                        std: "c++20",
                    };
                    slip_kiln::snippet::parse(&err_snip, |p| {
                        assert!(p.errors > 0, "expected undeclared_t error");
                        let rules = RuleTable::empty();
                        let path = |_| Vec::new();
                        let input = Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
                        let mut w = Walk::new(&input, &rules);
                        let ptr_ty = p
                            .ast
                            .decls
                            .ids()
                            .find_map(|d: DeclId| {
                                let n = p.ast.decls.get(d);
                                n.name()
                                    .as_ident()
                                    .is_some_and(|s| p.ast.symbols().as_str(s) == "v")
                                    .then(|| n.ty())
                                    .flatten()
                            })
                            .expect("var v");
                        let c = p.ast.types.canonical(ptr_ty);
                        assert!(
                            p.ast.types.flags(c.ty()).contains(TypeFlags::CONTAINS_ERROR),
                            "expected CONTAINS_ERROR on pointer type"
                        );
                        assert_eq!(w.type_digest(ptr_ty, false).cause, Some(Cause::Error));
                    })
                    .expect("parses");
                })
                .expect("a thread")
                .join()
                .expect("the walk");
        });
    }

    // WP-106 FR2 adversarial sweep (Axis 6): verify forward and reverse unit
    // walk order agreement for:
    // 1. Shared DependentBitInt ProfileId in both [f, g] and [g, f] orders;
    // 2. Shared ProfileId across an #include header boundary;
    // 3. Reversed _Generic association order (default first vs last, both
    //    type-control and expr-control).
    #[test]
    fn adversarial_order_independence() {
        let bitint_plain_first = "\
            template <class T> void f(T, _BitInt(8 + __is_same(T, int)));\n\
            template <class T> void g(T, _BitInt(8 + __is_same(__typeof_unqual__(T), int)));\n";
        let bitint_unqual_first = "\
            template <class T> void g(T, _BitInt(8 + __is_same(__typeof_unqual__(T), int)));\n\
            template <class T> void f(T, _BitInt(8 + __is_same(T, int)));\n";
        for (label, src, expected_indet) in [
            ("bitint-f-first", bitint_plain_first, 0usize),
            ("bitint-g-first", bitint_unqual_first, 2),
        ] {
            let (fwd, rev) = walk_in_two_orders(src);
            assert_eq!(fwd, rev, "{label}: digests/causes must not depend on unit walk order");
            let indet = fwd
                .values()
                .filter(|(_, c)| *c == Some(Cause::Unaccounted("TypeView/TypeOf.unqual")))
                .count();
            assert_eq!(indet, expected_indet, "{label}: unexpected TypeOf.unqual count");
        }

        // Cross-header shared ProfileId (dep.h + main.cpp) in both unit orders:
        let dep_h = "\
            template <class T> auto hdr_g(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));\n";
        let main_cpp = "\
            #include \"dep.h\"\n\
            template <class T> auto main_f(T t) -> decltype(static_cast<T>(t));\n";
        let (fwd, rev) = walk_files_in_two_orders(&[("dep.h", dep_h), ("main.cpp", main_cpp)]);
        assert_eq!(fwd, rev, "cross-header shared ProfileId must be order-independent");
        let hdr_indet = fwd
            .values()
            .filter(|(_, c)| *c == Some(Cause::Unaccounted("TypeView/TypeOf.unqual")))
            .count();
        assert_eq!(hdr_indet, 2, "both hdr_g and main_f share the poisoned ProfileId");

        // Reversed _Generic association order (default first vs last, type vs expr control):
        let generic_orders = "\
            template <class T> auto e_last(T t) -> decltype(_Generic(t, __typeof_unqual__(T): 1, default: 2.0));\n\
            template <class T> auto e_first(T t) -> decltype(_Generic(t, default: 2.0, __typeof_unqual__(T): 1));\n\
            template <class T> auto t_last(T) -> decltype(_Generic(T, __typeof_unqual__(T): 1, default: 2.0));\n\
            template <class T> auto t_first(T) -> decltype(_Generic(T, default: 2.0, __typeof_unqual__(T): 1));\n\
            template <class T> auto clean_first(T) -> decltype(_Generic(T, default: 2.0, int: 1));\n";
        let (fwd, rev) = walk_in_two_orders(generic_orders);
        assert_eq!(fwd, rev, "_Generic association order must be unit-walk order-independent");
        let gen_indet = fwd
            .values()
            .filter(|(_, c)| *c == Some(Cause::Unaccounted("TypeView/TypeOf.unqual")))
            .count();
        assert_eq!(
            gen_indet, 4,
            "all 4 typeof_unqual _Generic units must be indeterminate; clean_first stays determinate"
        );
    }

    /// Parses `src` on a thread with the walk's stack and runs `f` on its
    /// AST and the underlying types of its typedefs and aliases, in the
    /// order of their declarations, by name.
    fn with_typedefs<R: Send>(
        src: &str,
        f: impl FnOnce(&slip_kiln::kiln::ast::Ast, &[(String, QualType)]) -> R + Send,
    ) -> R {
        std::thread::scope(|sc| {
            std::thread::Builder::new()
                .stack_size(crate::STACK_SIZE)
                .spawn_scoped(sc, || {
                    let files = [("main.cpp", src)];
                    let snippet = slip_kiln::snippet::Snippet {
                        files: &files,
                        main: "main.cpp",
                        include: &[""],
                        std: "c++20",
                    };
                    slip_kiln::snippet::parse(&snippet, |p| {
                        assert_eq!(p.errors, 0, "{}", p.diagnostics);
                        let ast = p.ast;
                        let tys: Vec<(String, QualType)> = ast
                            .decls
                            .ids()
                            .filter_map(|d: DeclId| {
                                let n = ast.decls.get(d);
                                let name = n.name().as_ident()?;
                                let td = ast.decls.typedef(d)?;
                                Some((ast.symbols().as_str(name).to_owned(), td.underlying))
                            })
                            .collect();
                        f(ast, &tys)
                    })
                    .expect("parses")
                })
                .expect("spawns")
                .join()
                .expect("joins")
        })
    }

    /// `typedef int T0; typedef T0 T1; …`, `n` typedefs.
    fn typedef_chain(n: usize) -> String {
        use std::fmt::Write as _;
        let mut s = String::from("typedef int T0;\n");
        for k in 1..n {
            let _ = writeln!(s, "typedef T{} T{k};", k - 1);
        }
        s
    }

    /// The fastest of three scans, each with a memo of its own, of every
    /// typedef's underlying type of a chain of `n` (as each typedef's unit
    /// asks for its own), and the causes.
    fn scan_chain(n: usize) -> (std::time::Duration, usize) {
        with_typedefs(&typedef_chain(n), |ast, tys| {
            // Kiln's own typedefs (`__builtin_va_list`, …) are not the chain's.
            let tys: Vec<&(String, QualType)> = tys
                .iter()
                .filter(|(name, _)| {
                    name.strip_prefix('T').is_some_and(|k| k.bytes().all(|b| b.is_ascii_digit()))
                })
                .collect();
            assert_eq!(tys.len(), n);
            let mut best = std::time::Duration::MAX;
            let mut causes = 0;
            for _ in 0..3 {
                let t = std::time::Instant::now();
                let mut memo = super::SugarMemo::default();
                causes = tys
                    .iter()
                    .filter(|(_, q)| {
                        super::sugar_of(ast, &mut memo, super::ScanItem::Type(*q)).is_some()
                    })
                    .count();
                best = best.min(t.elapsed());
            }
            (best, causes)
        })
    }

    // WP-106 fix round 3 (SF-A): the scan of a chain of `n` typedefs, each
    // reaching the ones before it, is linear in `n` with the walk's memo
    // (it was quadratic: `indeterminate/_/typedef-alignment-bound` took
    // 11.9 s): eight times the chain takes well under the 64 times a
    // quadratic scan would (at most 20 times, with 20 ms of slack).
    #[test]
    fn the_scan_of_a_typedef_chain_is_linear() {
        let (t_small, c_small) = scan_chain(500);
        let (t_large, c_large) = scan_chain(4_000);
        assert_eq!((c_small, c_large), (0, 0), "a chain of `int` has no lost sugar");
        let limit = t_small * 20 + std::time::Duration::from_millis(20);
        assert!(t_large <= limit, "time {t_small:?} -> {t_large:?}");
    }

    // WP-106 fix round 3 (SF-A): the memo is a pure function of the AST:
    // the cause of every type is the same scanned alone (a memo of its
    // own), in order with one memo, and in the reverse order with one.
    #[test]
    fn the_scan_is_independent_of_order() {
        let src = "using UQ = __typeof_unqual__(_Atomic int);\n\
            typedef UQ A1; typedef A1 A2; typedef A2 *A3;\n\
            typedef int B1; typedef B1 B2; typedef B2 *B3;\n\
            int a; using D = decltype(a + a); using E = decltype(sizeof(A2)); typedef E E2;\n\
            using F = decltype((A3)0); typedef F F2;\n\
            template <class T> struct S { using V = __typeof_unqual__(T); using W = V *; using X = T *; };\n";
        with_typedefs(src, |ast, tys| {
            let alone: Vec<Option<Cause>> = tys
                .iter()
                .map(|(_, q)| {
                    super::sugar_of(
                        ast,
                        &mut super::SugarMemo::default(),
                        super::ScanItem::Type(*q),
                    )
                })
                .collect();
            let mut memo = super::SugarMemo::default();
            let forward: Vec<Option<Cause>> = tys
                .iter()
                .map(|(_, q)| super::sugar_of(ast, &mut memo, super::ScanItem::Type(*q)))
                .collect();
            let mut memo = super::SugarMemo::default();
            let mut reverse: Vec<Option<Cause>> = tys
                .iter()
                .rev()
                .map(|(_, q)| super::sugar_of(ast, &mut memo, super::ScanItem::Type(*q)))
                .collect();
            reverse.reverse();
            assert_eq!(forward, alone, "in order");
            assert_eq!(reverse, alone, "in reverse");
            let by_name: BTreeMap<&str, Option<Cause>> =
                tys.iter().map(|(n, _)| n.as_str()).zip(alone.iter().copied()).collect();
            let unqual = Some(Cause::Unaccounted("TypeView/TypeOf.unqual"));
            for n in ["UQ", "A1", "A2", "A3", "E", "E2", "F", "F2", "V", "W"] {
                assert_eq!(by_name[n], unqual, "{n}");
            }
            for n in ["B1", "B2", "B3", "D", "X"] {
                assert_eq!(by_name[n], None, "{n}");
            }
        });
    }

    /// `int a; using L = decltype(a + a + … + a);`, `n` operators.
    fn decltype_chain(n: usize) -> String {
        let mut s = String::from("int a;\nusing L = decltype(a");
        for _ in 0..n {
            s.push_str(" + a");
        }
        s.push_str(");\n");
        s
    }

    // WP-106 fix round 3 (SF-B): the scan's bound is its own, on the height
    // of what it reads (`SCAN_HEIGHT_LIMIT`), not the walk's `NODE_LIMIT`:
    // an operator chain of 20 000 in a `decltype` (higher than
    // `NODE_LIMIT`) has no lost sugar; one of 40 000, past the bound,
    // fails closed.
    #[test]
    fn the_scan_has_a_bound_of_its_own() {
        const { assert!(20_000 > crate::walk::NODE_LIMIT && 20_000 < super::SCAN_HEIGHT_LIMIT) };
        const { assert!(40_000 > super::SCAN_HEIGHT_LIMIT) };
        for (n, want) in [(20_000, None), (40_000, Some(crate::walk::TOO_DEEP))] {
            let got = with_typedefs(&decltype_chain(n), |ast, tys| {
                let l = tys.iter().find(|(name, _)| name == "L").expect("alias L").1;
                super::lost_sugar_cause(ast, l)
            });
            assert_eq!(got, want, "a chain of {n}");
        }
    }
}
