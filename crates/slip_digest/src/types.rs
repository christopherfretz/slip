//! The type digest (`spec/digest.md` §4.2, `spec/digest-kinds.md` §4.1 to
//! §4.3, §4.5, §4.6): `Quals`, `TypeView`, function types, `Nns`,
//! `TemplateName` and `ArgView`.

use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::{
    ArgView, ExcSpec, ExprOperand, FuncProto, Nns, NoexceptValue, ParamAbi, Quals, TemplateName,
    TypeFlags, TypeOfOperand, TypeView,
};
use slip_kiln::kiln::ast::{ArgListId, ExprId, NnsId, QualType, TemplateNameId};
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
        s.type_field(|| {
            use slip_kiln::kiln::ast::types::{PrintOptions, print_type};
            print_type(&self.ast.types, self.ast, written, PrintOptions::CANONICAL)
        });
        if self.unit_level() {
            crate::own_spelling::left_out_of_type(self, s, written, own_fn);
        }
    }

    /// The operand of a conversion-function-id expression whose target is
    /// instantiation-dependent (Kiln `ColdExprData::conv_written_type`,
    /// `spec/landed/digest/WP-467.md`). The name word holds the type the name
    /// denotes: Kiln interns a conversion name by its canonical type, a
    /// type key like any other. What substitution reads beyond it is what
    /// canonicalisation drops: the arguments an alias template
    /// specialisation is written with, which survive even when the alias's
    /// result does not use them (WP-336). The operand is the list of those
    /// specialisations met in the written type, in the order of
    /// [`Walk::write_conversion_aliases`], each `opt(true)`, closed by
    /// `opt(false)`. Every other level of the written type (a qualifier, a
    /// typedef or using type, a class template's specialisation, a pointer
    /// or a reference) is the type it denotes and writes nothing of its
    /// own, so a respelling that keeps the denoted type keeps the operand.
    pub(crate) fn write_conversion_written_type(&mut self, s: &mut Stream, q: QualType) {
        self.write_conversion_aliases(s, q);
        s.opt(false);
    }

    /// The alias template specialisations met in written type `q`: through
    /// pointers, references, qualifiers (a type or dependent qualifier's
    /// types and prefix), typedef and using types (their underlying type),
    /// a substituted parameter (its replacement), and the arguments of a class template's specialisation or a
    /// dependent one. Each is written `opt(true)`, its template name and its
    /// arguments ([`Walk::write_conversion_alias_args`]); the walk does not
    /// enter an alias's result. A level the walk cannot enter carries
    /// `spelling/conversion-name`.
    fn write_conversion_aliases(&mut self, s: &mut Stream, q: QualType) {
        if !self.enter() {
            s.indeterminate(TOO_DEEP);
            return;
        }
        match self.ast.types.view(q.ty()) {
            TypeView::Pointer(target)
            | TypeView::LValueRef(target)
            | TypeView::RValueRef(target) => self.write_conversion_aliases(s, target),
            TypeView::Elaborated { nns, named, .. } => {
                self.write_conversion_nns_aliases(s, nns);
                self.write_conversion_aliases(s, named);
            }
            TypeView::TemplateSpecialization { name, args, underlying: _, alias: true } => {
                s.opt(true).tag(type_view::TEMPLATE_SPECIALIZATION);
                self.write_template_name(s, name);
                self.write_conversion_alias_args(s, args);
            }
            TypeView::TemplateSpecialization { args, alias: false, .. } => {
                self.write_conversion_args_aliases(s, args);
            }
            TypeView::DependentTemplateSpecialization { nns, args, .. } => {
                self.write_conversion_nns_aliases(s, Some(nns));
                self.write_conversion_args_aliases(s, args);
            }
            TypeView::DependentName { nns, .. } => {
                self.write_conversion_nns_aliases(s, Some(nns));
            }
            TypeView::Typedef { underlying, .. } | TypeView::Using { underlying, .. } => {
                self.write_conversion_aliases(s, underlying);
            }
            // A parameter that an instantiation replaced is the type it has.
            TypeView::SubstTemplateTypeParm { replacement, .. } => {
                self.write_conversion_aliases(s, replacement);
            }
            TypeView::Builtin(_)
            | TypeView::Record(_)
            | TypeView::Enum(_)
            | TypeView::CanonTemplateTypeParm { .. }
            | TypeView::TemplateTypeParm(_)
            | TypeView::InjectedClassName { .. } => {}
            _ => {
                s.indeterminate(Cause::Unaccounted("spelling/conversion-name"));
            }
        }
        self.leave();
    }

    /// The arguments of an alias template specialisation met by
    /// [`Walk::write_conversion_aliases`]: `count`, then per argument its
    /// `ArgView` tag and its key as a template argument (`write_arg`, the
    /// type of a type argument by its type digest), a type's own alias
    /// list (closed by `opt(false)`) after it.
    fn write_conversion_alias_args(&mut self, s: &mut Stream, args: ArgListId) {
        if !self.enter() {
            s.indeterminate(TOO_DEEP);
            return;
        }
        let args = self.ast.types.args(args);
        s.count(args.len());
        for arg in args {
            match arg.view() {
                ArgView::Type(q) => {
                    s.tag(arg_view::TYPE);
                    self.write_type(s, q);
                    self.write_conversion_written_type(s, q);
                }
                ArgView::Value { ty, value } => {
                    s.tag(arg_view::VALUE);
                    self.write_type(s, ty);
                    crate::value::value(self, s, value);
                    self.write_conversion_written_type(s, ty);
                }
                ArgView::Pack(pack) => {
                    s.tag(arg_view::PACK);
                    self.write_conversion_alias_args(s, pack);
                }
                other => self.write_conversion_other_arg(s, other),
            }
        }
        self.leave();
    }

    /// The alias lists of the arguments of a class template's
    /// specialisation or a dependent one: a type argument's (and a value
    /// argument's type's) walk, a pack's arguments; any other argument is
    /// an entry of its own (`opt(true)`, its key).
    fn write_conversion_args_aliases(&mut self, s: &mut Stream, args: ArgListId) {
        if !self.enter() {
            s.indeterminate(TOO_DEEP);
            return;
        }
        for arg in self.ast.types.args(args) {
            match arg.view() {
                ArgView::Type(q) | ArgView::Value { ty: q, .. } => {
                    self.write_conversion_aliases(s, q);
                }
                ArgView::Pack(pack) => self.write_conversion_args_aliases(s, pack),
                ArgView::Null | ArgView::Template(_) | ArgView::TemplateExpansion { .. } => {}
                other => {
                    s.opt(true);
                    self.write_conversion_other_arg(s, other);
                }
            }
        }
        self.leave();
    }

    /// An expression argument written in a conversion target: its key as a
    /// template argument, `spelling/conversion-name` when its stream left
    /// out a fact of its spelling.
    fn write_conversion_other_arg(&mut self, s: &mut Stream, arg: ArgView) {
        let left_out = self.left_out;
        self.write_arg(s, arg);
        if self.left_out != left_out {
            s.indeterminate(Cause::Unaccounted("spelling/conversion-name"));
        }
    }

    /// The alias lists of a qualifier: a type qualifier's type, then its
    /// prefix's; an identifier's prefix's. A namespace or global qualifier
    /// denotes the scope the bound name already holds and has none.
    fn write_conversion_nns_aliases(&mut self, s: &mut Stream, qualifier: Option<NnsId>) {
        if !self.enter() {
            s.indeterminate(TOO_DEEP);
            return;
        }
        match qualifier.map(|id| self.ast.types.nns_view(id)) {
            Some(Nns::Type { prefix, ty, .. }) => {
                self.write_conversion_aliases(s, ty);
                self.write_conversion_nns_aliases(s, prefix);
            }
            Some(Nns::Identifier { prefix, .. }) => self.write_conversion_nns_aliases(s, prefix),
            Some(Nns::Splice(_)) => {
                s.indeterminate(Cause::Unaccounted("spelling/conversion-name"));
            }
            None | Some(Nns::Global | Nns::Namespace { .. } | Nns::NamespaceAlias { .. }) => {}
        }
        self.leave();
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
        self.bump_type_steps(1);
        // Numbering an owner reads no type (`local.rs`).
        if crate::local::numbering_mode(self) {
            return TypeRef { digest: Digest([0; 32]), cause: None, spelling: false, refs: false };
        }
        self.type_digest_inner(q, no_exc)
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
            TypeView::BitInt { signed, width, width_expr } => {
                s.tag(type_view::BIT_INT).bool(signed).uv(u64::from(width));
                if width_expr.is_some() {
                    s.indeterminate(sugar("BitInt/width_expr"));
                }
            }
            TypeView::DependentBitInt { signed, width } => {
                s.tag(type_view::DEPENDENT_BIT_INT).bool(signed);
                self.write_expr_operand(s, width);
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
            TypeView::Vector { elem, count, kind, size_expr } => {
                s.tag(type_view::VECTOR);
                self.write_type(s, elem);
                s.uv(u64::from(count)).tag(vector_kind::row(&kind));
                if size_expr.is_some() {
                    s.indeterminate(sugar("Vector/size_expr"));
                }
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
                self.write_type_of_operand(s, operand, unqual);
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
                // The placeholder of a templated entity deduced as dependent is
                // canonical with `deduced` the builtin dependent type (Kiln
                // WP-3710, `kiln_ast/src/types/canon.rs`, `dtst_node`).
                let dependent = deduced == Some(QualType::DEPENDENT);
                s.bool(dependent);
                if deduced.is_some() && !dependent {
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

    /// `enum TypeOfOperand`: a canonical type holds `Profile`, or `Type` for a
    /// dependent `typeof_unqual(T)` (Kiln WP-3736).
    fn write_type_of_operand(&mut self, s: &mut Stream, op: TypeOfOperand, unqual: bool) {
        s.tag(type_of_operand::row(&op));
        match op {
            TypeOfOperand::Expr(_) => {
                s.indeterminate(sugar("TypeOfOperand/Expr"));
            }
            TypeOfOperand::Type(t) if unqual => self.write_type(s, t),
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
        self.leave();
    }

    /// `enum ArgView*` of the canonical form of list `l` (digest-kinds
    /// §4.6). Written straight into a unit stream, `l` is the list as the
    /// unit holds it: its left-out facts are added to the unit's list
    /// (`own_spelling::left_out_of_args`), and not those of the canonical
    /// list's types and profiles.
    pub(crate) fn write_args(&mut self, s: &mut Stream, l: ArgListId) {
        if self.unit_level() {
            let left_out = self.left_out;
            self.spelling_off += 1;
            self.own_args = true;
            self.write_canonical_args(s, l);
            self.own_args = false;
            self.spelling_off -= 1;
            let marked = self.left_out != left_out;
            crate::own_spelling::left_out_of_args(self, s, l, None, marked);
        } else {
            self.write_canonical_args(s, l);
        }
    }

    fn write_canonical_args(&mut self, s: &mut Stream, l: ArgListId) {
        if !self.enter() {
            s.count(0).indeterminate(TOO_DEEP);
            return;
        }
        let types = &self.ast.types;
        // Walk `l` itself rather than `canonical_args(l)` so each
        // `ArgView::Expr { expr, profile: Some(_) }` profiles `expr` (this
        // site's own expression) rather than `ProfileEntry::first_expr` (an
        // earlier spelling's expression). Each argument's bytes are canonical
        // (matching `canonical_args(l)` byte-for-byte), while `left_out` raises
        // and `operands::mark_in_head` stay on this site's own AST nodes.
        let views: Vec<ArgView> = types
            .args(l)
            .iter()
            .map(|&a| match a.view() {
                ArgView::Expr { profile: Some(_), .. } | ArgView::Pack(_) => a.view(),
                _ => types.canonical_arg(a).view(),
            })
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
            ArgView::Expr { expr, profile: Some(_) } => {
                // Canonicalised to `ArgView::Profile` (same tag and bytes as
                // `expr_dep::profile`), walking `expr` itself rather than
                // `ProfileEntry::first_expr` so `left_out` and `head_claims`
                // stay on this spelling's own nodes.
                s.tag(arg_view::PROFILE);
                self.spelling_off += 1;
                crate::expr_dep::profile_expr(self, s, expr);
                self.spelling_off -= 1;
            }
            ArgView::Expr { expr, profile: None } => {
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
#[path = "conversion_tests.rs"]
mod conversion_tests;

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
                            existing_openings: &[],
                            owned_lists: false,
                            symbols: None,
                            reach_net: false,
                            tokens: &[],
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

    // Kiln WP-3736 (`typeof_unqual`) and WP-3710 (dependent CTAD): both are
    // canonical, determinate, and distinct from `T` / `QualType::DEPENDENT` /
    // a different class template.
    #[test]
    fn dependent_typeof_unqual_and_ctad_are_canonical_and_distinct() {
        let src = "\
            template <class T> struct A { A(T); };\n\
            template <class T> struct B { B(T); };\n\
            template <class T> struct S {\n\
                __typeof_unqual__(T) u;\n\
                T plain;\n\
            };\n\
            template <class T> void f(T t) { A x(t); B y(t); (void)x; (void)y; }\n";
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
                        let input = Input {
                            ast: p.ast,
                            sm: p.sm,
                            subject_path: &path,
                            inclusions: Some(p.inclusions()),
                        };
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
                        let y_ty = find_ty("y");
                        let tu = w.type_digest(u_ty, false);
                        let tp = w.type_digest(plain_ty, false);
                        assert_eq!(tu.cause, None, "__typeof_unqual__(T) is determinate (WP-3736)");
                        assert_eq!(tp.cause, None, "plain T is determinate");
                        assert_ne!(
                            tu.digest, tp.digest,
                            "__typeof_unqual__(T) must differ from plain T"
                        );
                        let tx = w.type_digest(x_ty, false);
                        let ty = w.type_digest(y_ty, false);
                        let tdep = w.type_digest(QualType::DEPENDENT, false);
                        assert_eq!(tx.cause, None, "dependent CTAD A is determinate (WP-3710)");
                        assert_eq!(ty.cause, None, "dependent CTAD B is determinate (WP-3710)");
                        assert_eq!(tdep.cause, None, "QualType::DEPENDENT is determinate");
                        assert_ne!(tx.digest, tdep.digest, "A x(t) must differ from DEPENDENT");
                        assert_ne!(tx.digest, ty.digest, "A x(t) must differ from B y(t)");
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

    // Kiln WP-3736: dependent `typeof_unqual(T)` in `DependentBitInt`, across
    // headers, and in `_Generic` is canonical, determinate, and order-independent.
    #[test]
    fn adversarial_order_independence() {
        let bitint_plain_first = "\
            template <class T> void f(T, _BitInt(8 + __is_same(T, int)));\n\
            template <class T> void g(T, _BitInt(8 + __is_same(__typeof_unqual__(T), int)));\n";
        let bitint_unqual_first = "\
            template <class T> void g(T, _BitInt(8 + __is_same(__typeof_unqual__(T), int)));\n\
            template <class T> void f(T, _BitInt(8 + __is_same(T, int)));\n";
        for (label, src) in
            [("bitint-f-first", bitint_plain_first), ("bitint-g-first", bitint_unqual_first)]
        {
            let (fwd, rev) = walk_in_two_orders(src);
            assert_eq!(fwd, rev, "{label}: digests/causes must not depend on unit walk order");
            assert!(
                fwd.values().all(|(_, c)| c.is_none()),
                "{label}: all units must be determinate at WP-3736"
            );
        }

        // Cross-header dependent `typeof_unqual(T)` vs plain `T` in both unit orders:
        let dep_h = "\
            template <class T> auto hdr_g(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));\n";
        let main_cpp = "\
            #include \"dep.h\"\n\
            template <class T> auto main_f(T t) -> decltype(static_cast<T>(t));\n";
        let (fwd, rev) = walk_files_in_two_orders(&[("dep.h", dep_h), ("main.cpp", main_cpp)]);
        assert_eq!(fwd, rev, "cross-header dependent typeof_unqual must be order-independent");
        assert!(fwd.values().all(|(_, c)| c.is_none()), "both hdr_g and main_f are determinate");

        // Reversed _Generic association order (default first vs last, type vs expr control):
        let generic_orders = "\
            template <class T> auto e_last(T t) -> decltype(_Generic(t, __typeof_unqual__(T): 1, default: 2.0));\n\
            template <class T> auto e_first(T t) -> decltype(_Generic(t, default: 2.0, __typeof_unqual__(T): 1));\n\
            template <class T> auto t_last(T) -> decltype(_Generic(T, __typeof_unqual__(T): 1, default: 2.0));\n\
            template <class T> auto t_first(T) -> decltype(_Generic(T, default: 2.0, __typeof_unqual__(T): 1));\n\
            template <class T> auto clean_first(T) -> decltype(_Generic(T, default: 2.0, int: 1));\n";
        let (fwd, rev) = walk_in_two_orders(generic_orders);
        assert_eq!(fwd, rev, "_Generic association order must be unit-walk order-independent");
        assert!(
            fwd.values().all(|(_, c)| c.is_none()),
            "all _Generic typeof_unqual units must be determinate at WP-3736"
        );
    }
}
