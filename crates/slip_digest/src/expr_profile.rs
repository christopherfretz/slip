//! Profile mode (`spec/digest-kinds.md` §4.4, WP-036): the walk of an
//! expression whose bytes are those of its canonical profile.
//!
//! Kiln's profiler (`kiln_ast` `types/profile_expr.rs`) decides when two
//! expressions are equivalent ([temp.over.link]/5): a `ProfileId` is the
//! class of all its spellings. While a profile is walked (a `ProfileId`
//! operand of a type, and every expression written into a key), a fact is
//! written iff Kiln's profile distinguishes it, so the bytes are a
//! function of the profile and not of which spelling Kiln met first.
//!
//! The walk follows `Ast::profile_node` kind by kind and writes, for each
//! word of Kiln's, the digest's form of the same fact: a canonical type
//! as its type digest, a declaration as its `Ref` (the first
//! declaration) or by position (a template or function parameter, as
//! Kiln's `decl_words`), a name as its `Name`, a canonical qualifier,
//! argument list or template name as the digest writes it. It uses an
//! explicit stack, as Kiln's does, so an operator chain of any length
//! takes one Rust frame.
//!
//! What Kiln's profile does not hold is not written: the declarations
//! lookup found for an unresolved name (`UnresolvedLookupExpr.b`) and for
//! a dependent operator (`oper_lookups`), the allocation and deallocation
//! functions a resolved `new` or `delete` chose (`NewExtra`,
//! `CXXDeleteExpr.b`), the
//! types, value categories and dependence bits of nodes, implicit
//! conversions, temporaries and cleanups (transparent), the parameter a
//! `SubstNonTypeTemplateParmExpr` replaced (it is its replacement), the
//! stored result of a requires-expression or concept-id, a qualifier and
//! the declaration found through it (`DeclRefExtra`), non-dependent
//! explicit template arguments of a reference to a specialisation. A
//! left-out set that held a declaration is counted in `Walk::left_out`:
//! a type digest whose stream left one out is marked
//! (`TypeRef::spelling`). A unit writes the sets of its own spellings
//! (`own_spelling.rs`); the mark decides only where it has none.
//!
//! One fact Kiln's profile does not hold is written in place of two it
//! does (WP-344): an unresolved name that Kiln bound to a template at the
//! definition (a variable template-id with dependent arguments, Kiln
//! `spec/ast.md` §18.5) is written as that template's `Ref`, not as its
//! qualifier and name. The template is what the name denotes in every
//! instantiation; the qualifier is only how lookup reached it, and a
//! requalified spelling (`v<T>`, `::n::v<T>`) changes it and not the
//! entity. The found set is left out still.
//!
//! A kind Kiln profiles as unique (equal only to itself: a lambda, a
//! statement expression, a pack of substituted parameters, ...) has no
//! equivalence to follow; it is walked in full by §7 (`expr::child`), its
//! bytes a function of its own spelling. So are the kinds whose profile
//! needs a fact the digest does not yet write (a reflection, a splice).

use slip_kiln::kiln::ast::decl::{DeclKind, ParamData};
use slip_kiln::kiln::ast::expr::{
    BinaryOp, CastKind, CharKind, Designator, ExprFlags, ExprKind as K, PredefinedKind,
    SourceLocKind, TraitKind, TypeTrait, TypeidOperand, UnaryOp,
};
use slip_kiln::kiln::ast::names::OverloadedOperator;
use slip_kiln::kiln::ast::templates::Requirement;
use slip_kiln::kiln::ast::types::{ArgView, Nns, TagKeyword, TemplateArg, TypeFlags, TypeView};
use slip_kiln::kiln::ast::written_refs::{PatternNode, REF_DEPENDENT};
use slip_kiln::kiln::ast::{ArgListId, DeclId, ExprId, ListId, NnsId, QualType};

use crate::Cause;
use crate::stream::{FlagWord, Stream};
use crate::tables::{
    auto_keyword, binary_op, cast_kind, char_kind, expr_kind, new_init_style, overloaded_operator,
    predefined_kind, source_loc_kind, trait_kind, type_trait, unary_op, value_category,
};
use crate::walk::{TOO_DEEP, Walk};

/// How a declaration is written (Kiln's `decl_words`).
const D_TEMPLATE_PARM: u64 = 1;
const D_NTTP: u64 = 2;
const D_PARM: u64 = 3;
const D_DECL: u64 = 4;
const D_RESULT_NAME: u64 = 5;

/// A requirement of a requires-expression (Kiln's `R_*`).
const R_SIMPLE: u64 = 1;
const R_TYPE: u64 = 2;
const R_COMPOUND: u64 = 3;
const R_NESTED: u64 = 4;

/// Explicit template arguments: absent, the canonical list, or one by one
/// (a list holding a non-dependent expression, Kiln's `ARGS_EXPR`).
const ARGS_NONE: u64 = 0;
const ARGS_LIST: u64 = 1;
const ARGS_EACH: u64 = 2;

/// How an `UnresolvedLookupExpr` names what it names: by its name (and
/// qualifier), Kiln's profile; a variable template template parameter by
/// position; the template Kiln bound it to at the definition (WP-344),
/// written where the ADL flag of the other two is, a value that flag
/// never takes.
const ULE_NAMED: u64 = 0;
const ULE_TTP: u64 = 1;
const ULE_BOUND: u64 = 2;

/// Whether a function parameter's canonical type is written with its
/// position (Kiln's `D_PARM` holds it): the nets of
/// `expr_profile_tests` decide.
const PARAM_TYPE: bool = true;

#[cfg(test)]
thread_local! {
    /// How many expressions were walked in full (`P::Full`): the nets
    /// leave those walks out.
    static FULL: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The kinds profile mode met (`expr_profile_tests::the_bytes_are_pinned`).
    static VISITED: std::cell::RefCell<Vec<K>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The expressions whose left-out set raised `Walk::left_out`, with
    /// the type nesting plus the key nesting then (`own_spelling_tests`,
    /// rule 6's count).
    pub(crate) static RAISED: std::cell::RefCell<Vec<(ExprId, u32)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Raises `Walk::left_out` for a fact left out of the profile at `e` that
/// the unit's list holds (a found set, possibly empty, an operator set,
/// a chosen function). The mark is a function of the profile: every
/// spelling of one profile raises it at the same nodes.
fn raise(w: &mut Walk<'_>, e: ExprId) {
    w.left_out += 1;
    #[cfg(test)]
    RAISED.with(|r| r.borrow_mut().push((e, w.type_nesting + w.in_key)));
    #[cfg(not(test))]
    let _ = e;
}

/// Raises `Walk::left_out` for a fact left out of the profile at `e` that
/// no list holds or that is tracked separately from `RAISED` (the rounding
/// mode of an operation that may be floating, a qualifier with a type
/// level, a resolved member or specialisation name): marks the type for
/// rule 5.
fn raise_unlisted(w: &mut Walk<'_>) {
    w.left_out += 1;
}

/// Whether the rounding mode where `e` was written may decide its value:
/// an operation that rounds (Kiln's `may_round`) whose type is floating or
/// dependent. A function of the profile (not of whether this spelling has
/// a mode: the unit's own modes are its list's, rule 8).
fn may_round_here(w: &Walk<'_>, e: ExprId) -> bool {
    let n = w.ast.exprs.get(e);
    if !n.kind().may_round() {
        return false;
    }
    let q = n.ty();
    w.ast.types.is_floating(q) || w.ast.types.is_dependent(q)
}

/// The kinds met since the last call (tests only).
#[cfg(test)]
pub(crate) fn visited_take() -> Vec<K> {
    VISITED.with(std::cell::RefCell::take)
}

/// One step of the walk.
#[derive(Clone, Copy, Debug)]
enum P {
    /// Profile this expression.
    Expr(ExprId),
    /// `opt`, then the expression when present.
    Opt(Option<ExprId>),
    Uv(u64),
    /// A symbol (a field designator's name).
    Sym(slip_kiln::kiln::source::symbol::Symbol),
    Type(QualType),
    /// One template argument of a list written one by one.
    Arg(TemplateArg),
    /// Walk this expression in full (§7): a kind with no equivalence rule.
    Full(ExprId),
}

/// The bytes of profile mode for `root` (the frame and the expression
/// state are the caller's: `expr_dep::profile_expr`).
pub(crate) fn walk(w: &mut Walk<'_>, s: &mut Stream, root: ExprId) {
    if !w.enter_node() {
        s.uv(0).indeterminate(TOO_DEEP);
        return;
    }
    let mut stack = vec![P::Expr(root)];
    while let Some(p) = stack.pop() {
        match p {
            P::Expr(e) => node(w, s, e, &mut stack),
            P::Opt(None) => {
                s.opt(false);
            }
            P::Opt(Some(e)) => {
                s.opt(true);
                node(w, s, e, &mut stack);
            }
            P::Uv(v) => {
                s.uv(v);
            }
            P::Sym(name) => w.write_sym(s, name),
            P::Type(q) => w.write_type(s, q),
            P::Arg(a) => w.write_arg(s, a.view()),
            P::Full(e) => {
                #[cfg(test)]
                FULL.with(|c| c.set(c.get() + 1));
                crate::expr::child(w, s, e);
            }
        }
    }
    w.leave_node();
}

/// The kind's tag.
fn tag(s: &mut Stream, k: K) {
    s.tag(expr_kind::row(&k));
}

/// `opt` and the type.
fn type_opt(w: &mut Walk<'_>, s: &mut Stream, q: Option<QualType>) {
    w.write_type_opt(s, q);
}

/// A length-prefixed expression list (Kiln's `push_list`).
fn push_list(w: &Walk<'_>, l: ListId, stack: &mut Vec<P>) {
    let es: Vec<ExprId> = w.ast.lists.iter::<ExprId>(l).collect();
    stack.push(P::Uv(es.len() as u64));
    stack.extend(es.into_iter().map(P::Expr));
}

/// A list word that may be 0 (an empty list).
fn push_list_raw(w: &Walk<'_>, raw: u32, stack: &mut Vec<P>) {
    match ListId::try_new(raw) {
        Some(l) => push_list(w, l, stack),
        None => stack.push(P::Uv(0)),
    }
}

/// The canonical qualifier, or absent (Kiln's `nns_word`). A qualifier
/// with a level that names a type raises the mark: its written form can
/// hold more than the canonical one (rule 11, `own_spelling::nns_left_out`).
fn nns_opt(w: &mut Walk<'_>, s: &mut Stream, n: Option<NnsId>) {
    s.opt(n.is_some());
    if let Some(n) = n {
        // Profile mode mirrors Kiln's profile, which is canonical; the
        // written form is rule 1's, and the mark is raised below.
        w.write_canonical_nns(s, n);
        if crate::own_spelling::nns_left_out(w, n) {
            raise_unlisted(w);
        }
    }
}

/// The template the unresolved name `e` names, as Kiln records it
/// (WP-344): the one declaration Kiln's lookup at the definition found
/// (`UnresolvedLookupExpr.b`, through a using-declaration's shadow), when
/// it is a variable template. Kiln states the rule and applies it to the
/// same record (Kiln `spec/ast.md` §18.5, WP-3009, WP-3405;
/// `Sema::written_var_template`): a variable template is never
/// overloaded, so a template-id naming one with dependent arguments
/// names that template in every instantiation, and its written-reference
/// entry has the template as its entity, not `DEPENDENT`. The found set
/// is read here rather than the entry because an instantiation rebuilds
/// the expression (an alias template's argument, `enable_if_t<v<T>>`)
/// with the same found set and no entry, and every copy must be written
/// alike. Where Kiln made an entry from `e` (`PatternNode::Expr`), the
/// entry decides: one that is `DEPENDENT` or names another entity binds
/// nothing.
///
/// Slip looks nothing up. Any other found set (a function template-id,
/// an overload set, nothing found) binds nothing: the name is written as
/// Kiln's profile holds it, with its qualifier, and a requalified
/// spelling of it is another key until Kiln records the entity it names.
fn bound_template(w: &Walk<'_>, e: ExprId) -> Option<DeclId> {
    let ast = w.ast;
    let found = ast.lists.get(ListId::try_new(ast.exprs.get(e).b())?);
    let &[only] = found else { return None };
    let t = ast.strip_shadow(DeclId::try_new(only)?);
    if ast.decls.get(t).kind() != DeclKind::VarTemplate {
        return None;
    }
    let refs = &ast.written_refs;
    if let Some(id) = refs.pattern_entry(PatternNode::Expr(e)) {
        let entry = refs.get(id);
        if entry.flags & REF_DEPENDENT != 0
            || entry.entity.map(|x| ast.entity_key(x)) != Some(ast.entity_key(t))
        {
            return None;
        }
    }
    Some(t)
}

/// The words identifying declaration `d` (Kiln's `decl_words`): a
/// template parameter by depth, position and pack-ness (and a non-type
/// one's type), a function parameter by position, pack-ness, whether it
/// is a requires-expression's, its function-scope depth and its type,
/// anything else as a `Ref` to its entity.
fn decl_words(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    let node = ast.decls.get(d);
    match node.kind() {
        DeclKind::TemplateTypeParm
        | DeclKind::NonTypeTemplateParm
        | DeclKind::TemplateTemplateParm => {
            let Some(p) = ast.template_parm(d) else {
                s.uv(D_DECL);
                w.write_ref(s, ast.entity_key(d));
                return;
            };
            let (depth, index, pack) = (p.depth, p.index, p.pack);
            if node.kind() == DeclKind::NonTypeTemplateParm {
                s.uv(D_NTTP);
                crate::templ::write_head_depth(w, s, u32::from(depth));
                s.uv(u64::from(index)).bool(pack);
                nttp_type(w, s, node.ty());
            } else {
                s.uv(D_TEMPLATE_PARM);
                crate::templ::write_head_depth(w, s, u32::from(depth));
                s.uv(u64::from(index)).bool(pack);
            }
        }
        DeclKind::ParmVar => {
            let (index, pack, depth) = ast.decls.param(d).map_or((0, false, 0), |p| {
                (u64::from(p.index), p.flags & ParamData::PACK != 0, p.scope_depth())
            });
            let in_requires =
                node.ctx().is_some_and(|c| ast.decls.get(c).kind() == DeclKind::RequiresExprBody);
            s.uv(D_PARM)
                .uv(index)
                .flags(FlagWord::new().bit(pack).bit(in_requires))
                .uv(u64::from(depth));
            if PARAM_TYPE {
                type_opt(w, s, node.ty());
            }
        }
        DeclKind::ContractResultName => {
            s.uv(D_RESULT_NAME);
        }
        _ => {
            s.uv(D_DECL);
            w.write_ref(s, ast.entity_key(d));
        }
    }
}

/// The type of a non-type template parameter, a top-level placeholder's
/// constraint ignored (Kiln's `nttp_type_words`).
fn nttp_type(w: &mut Walk<'_>, s: &mut Stream, q: Option<QualType>) {
    let ast = w.ast;
    if let Some(q) = q {
        let c = ast.types.canonical(q);
        if let TypeView::Auto { keyword, deduced: None, concept: _, args: _, pack } =
            ast.types.view(c.ty())
        {
            s.uv(1).tag(auto_keyword::row(&keyword)).bool(pack).uv(u64::from(c.quals_bits()));
            return;
        }
    }
    s.uv(0);
    type_opt(w, s, q);
}

/// The written template arguments of a reference to `d` (Kiln's
/// `ref_args`): a non-dependent list naming a specialisation is implied
/// by it and left out.
fn ref_args(w: &mut Walk<'_>, s: &mut Stream, d: DeclId, l: Option<ArgListId>, stack: &mut Vec<P>) {
    let ast = w.ast;
    match l {
        Some(l)
            if !ast.types.arg_list_flags(l).intersects(TypeFlags::DEPENDENT_INSTANTIATION)
                && !matches!(
                    ast.decls.get(d).kind(),
                    DeclKind::FunctionTemplate | DeclKind::VarTemplate
                ) =>
        {
            s.uv(ARGS_NONE);
        }
        _ => push_args(w, s, l, stack),
    }
}

/// Explicit template arguments (Kiln's `push_args`): the canonical list,
/// or, when it holds a non-dependent expression, each argument, an
/// expression by its profile.
fn push_args(w: &mut Walk<'_>, s: &mut Stream, l: Option<ArgListId>, stack: &mut Vec<P>) {
    let Some(l) = l else {
        s.uv(ARGS_NONE);
        return;
    };
    let types = &w.ast.types;
    // Read `l` itself rather than `canonical_args(l)` so `ArgView::Expr` with
    // a profile keeps this site's own `expr` (written with `arg_view::PROFILE`
    // via `write_arg`), matching `own_spelling::args`.
    let args: Vec<TemplateArg> = types
        .args(l)
        .iter()
        .map(|&a| match a.view() {
            ArgView::Expr { .. } | ArgView::Pack(_) => a,
            _ => types.canonical_arg(a),
        })
        .collect();
    if !args.iter().any(|a| matches!(a.view(), ArgView::Expr { profile: None, .. })) {
        s.uv(ARGS_LIST);
        w.write_args(s, l);
        return;
    }
    s.uv(ARGS_EACH).count(args.len());
    for a in args {
        match a.view() {
            ArgView::Expr { expr, profile: None } => {
                stack.extend([P::Uv(0), P::Expr(expr)]);
            }
            _ => stack.extend([P::Uv(1), P::Arg(a)]),
        }
    }
}

/// The qualifier of a member access on an object of dependent type, each
/// level by name (Kiln's `spelled_nns_words`).
fn spelled_nns(w: &mut Walk<'_>, s: &mut Stream, nns: NnsId) {
    // A type named by its alias holds what the alias's spelling holds
    // (rule 11, as `nns_opt`).
    if crate::own_spelling::nns_left_out(w, nns) {
        raise_unlisted(w);
    }
    let ast = w.ast;
    let types = &ast.types;
    let mut chain = Vec::new();
    let mut cur = Some(nns);
    while let Some(n) = cur {
        chain.push(n);
        cur = match types.nns_view(n) {
            Nns::Namespace { prefix, ns: _ }
            | Nns::NamespaceAlias { prefix, alias: _, ns: _ }
            | Nns::Type { prefix, ty: _, template_kw: _ }
            | Nns::Identifier { prefix, name: _ } => prefix,
            Nns::Global | Nns::Splice(_) => None,
        };
    }
    s.count(chain.len());
    for &n in chain.iter().rev() {
        match types.nns_view(n) {
            Nns::Global => {
                s.uv(1);
            }
            Nns::Namespace { prefix: _, ns } => {
                s.uv(2);
                decl_name_or_ref(w, s, ns);
            }
            Nns::NamespaceAlias { prefix: _, alias, ns: _ } => {
                s.uv(3);
                decl_name_or_ref(w, s, alias);
            }
            Nns::Type { prefix: _, ty, template_kw: false }
                if let Some(sym) = spelled_type_name(w, ty) =>
            {
                s.uv(4);
                w.write_sym(s, sym);
            }
            Nns::Identifier { prefix: _, name } => {
                s.uv(5);
                w.write_sym(s, name);
            }
            Nns::Type { prefix: _, ty: _, template_kw: _ } | Nns::Splice(_) => {
                s.uv(6);
                // As `nns_opt`: canonical in the profile, the mark raised
                // by `spelled_nns` (`nns_left_out`).
                w.write_canonical_nns(s, n);
            }
        }
    }
}

/// A declaration's identifier, or its `Ref` when its name is not one
/// (Kiln writes the identifier's symbol, else the declaration).
fn decl_name_or_ref(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    if let slip_kiln::kiln::ast::names::DeclNameView::Identifier(sym) =
        ast.names.view(ast.decls.get(d).name())
    {
        s.uv(0);
        w.write_sym(s, sym);
    } else {
        s.uv(1);
        w.write_ref(s, d);
    }
}

/// The name `ty` is written with, when it is one identifier (Kiln's
/// private `spelled_type_name`, read through public views).
fn spelled_type_name(
    w: &Walk<'_>,
    mut ty: QualType,
) -> Option<slip_kiln::kiln::source::symbol::Symbol> {
    let ast = w.ast;
    let d = loop {
        match ast.types.view(ty.ty()) {
            TypeView::TemplateTypeParm(d) | TypeView::Record(d) | TypeView::Enum(d) => break d,
            TypeView::Typedef { decl, .. } => break decl,
            TypeView::Using { shadow, .. } => break shadow,
            TypeView::Elaborated { keyword: TagKeyword::None, nns: None, named } => ty = named,
            _ => return None,
        }
    };
    let node = ast.decls.get(d);
    if matches!(
        node.kind(),
        DeclKind::ClassTemplateSpecialization | DeclKind::ClassTemplatePartialSpecialization
    ) {
        return None;
    }
    match ast.names.view(node.name()) {
        slip_kiln::kiln::ast::names::DeclNameView::Identifier(sym) => Some(sym),
        _ => None,
    }
}

/// A tag of a decoded `aux`, or `uv 0` and `cause`.
fn aux_tag(s: &mut Stream, row: Option<crate::tables::Row>, cause: &'static str) {
    match row {
        Some(r) => {
            s.tag(r);
        }
        None => {
            s.uv(0).indeterminate(Cause::Unaccounted(cause));
        }
    }
}

/// A dependent operator's definition-context lookup set
/// (`TemplateTables` `oper_lookups`, which Kiln's profile does not read):
/// left out, and counted when it holds a declaration (WP-041, rule 6).
fn oper_left_out(w: &mut Walk<'_>, e: ExprId) {
    if w.ast.templates.oper_lookups.of(e).is_some() {
        raise(w, e);
    }
}

/// Writes the header of `e` and pushes the rest (Kiln's `profile_node`).
#[allow(clippy::too_many_lines, reason = "one arm per expression kind, as Kiln's profiler")]
#[allow(
    clippy::many_single_char_names,
    reason = "the names of digest-kinds: s stream, e expression, n node, k kind, x arena"
)]
fn node(w: &mut Walk<'_>, s: &mut Stream, e: ExprId, stack: &mut Vec<P>) {
    crate::walk::stack_probe();
    let ast = w.ast;
    let x = &ast.exprs;
    let n = *x.get(e);
    let k = n.kind();
    #[cfg(test)]
    VISITED.with(|v| v.borrow_mut().push(k));
    let aux = n.aux();
    let id = ExprId::try_new;
    let mark = stack.len();
    crate::operands::mark_in_head(w, e);
    if may_round_here(w, e) {
        raise_unlisted(w);
    }
    match k {
        // ----- transparent
        K::ImplicitCastExpr
        | K::ConstantExpr
        | K::MaterializeTemporaryExpr
        | K::CXXBindTemporaryExpr
        | K::ExprWithCleanups => transparent(s, id(n.a()), stack),
        K::SubstNonTypeTemplateParmExpr => transparent(s, id(n.b()), stack),
        K::OpaqueValueExpr => match x.opaque_source(e) {
            Some(src) => stack.push(P::Expr(src)),
            None => tag(s, k),
        },

        // ----- literals: value and type
        K::IntegerLiteral => {
            tag(s, k);
            w.write_type(s, n.ty());
            if let Some(v) = x.int_value(e) {
                s.uv(0).uv(v);
            } else {
                s.uv(1);
                literal_value(w, s, x.literal_const(e));
            }
        }
        K::FloatingLiteral => {
            tag(s, k);
            w.write_type(s, n.ty());
            literal_value(w, s, x.literal_const(e));
        }
        K::CharacterLiteral => {
            tag(s, k);
            aux_tag(
                s,
                CharKind::from_u8(aux).map(|c| char_kind::row(&c)),
                "profile/CharacterLiteral.aux",
            );
            w.write_type(s, n.ty());
            s.uv(u64::from(n.a()));
        }
        K::StringLiteral => {
            tag(s, k);
            w.write_type(s, n.ty());
            match slip_kiln::kiln::ast::StringLitId::try_new(n.a()) {
                Some(l) => crate::value::string(w, s, l),
                None => {
                    s.uv(0).indeterminate(Cause::Unaccounted("profile/StringLiteral.a"));
                }
            }
        }
        K::CXXBoolLiteralExpr => {
            tag(s, k);
            s.bool(x.bool_value(e));
        }
        K::AddrLabelExpr => {
            tag(s, k);
            match DeclId::try_new(n.a()) {
                Some(d) => w.write_ref(s, d),
                None => {
                    s.uv(0).indeterminate(Cause::Unaccounted("profile/AddrLabelExpr.a"));
                }
            }
        }
        K::CXXNullPtrLiteralExpr
        | K::GNUNullExpr
        | K::ImplicitValueInitExpr
        | K::CXXScalarValueInitExpr => {
            tag(s, k);
            w.write_type(s, n.ty());
        }

        // ----- names
        K::DeclRefExpr => {
            tag(s, k);
            let d = x.decl(e);
            decl_words(w, s, d);
            let l = x.decl_ref_extra(e).and_then(|r| r.template_args);
            ref_args(w, s, d, l, stack);
            if crate::own_spelling::name_parts_left_out(w, d) {
                raise_unlisted(w);
            }
        }
        K::MemberExpr => {
            tag(s, k);
            s.bool(n.has(ExprFlags::ARROW));
            let d = x.decl(e);
            decl_words(w, s, d);
            let l = x.decl_ref_extra(e).and_then(|r| r.template_args);
            ref_args(w, s, d, l, stack);
            if crate::own_spelling::name_parts_left_out(w, d) {
                raise_unlisted(w);
            }
            // A destructor named as written (rule 11).
            if crate::own_spelling::is_destructor(w, d) {
                raise_unlisted(w);
            }
            // An overloaded member's qualifier (rule 11).
            if let Some(m) = x.cold.member_overload.get(e)
                && let Some(q) = m.qualifier
                && crate::own_spelling::nns_left_out(w, q)
            {
                raise_unlisted(w);
            }
            stack.push(P::Opt(id(n.a())));
        }
        K::CXXThisExpr => {
            tag(s, k);
            s.bool(x.this_is_implicit(e));
        }
        K::PredefinedExpr => {
            tag(s, k);
            let kind = PredefinedKind::ALL.get(usize::from(aux)).copied();
            aux_tag(s, kind.map(|p| predefined_kind::row(&p)), "profile/PredefinedExpr.aux");
        }
        K::SourceLocExpr => {
            tag(s, k);
            let kind = SourceLocKind::ALL.get(usize::from(aux)).copied();
            aux_tag(s, kind.map(|p| source_loc_kind::row(&p)), "profile/SourceLocExpr.aux");
        }
        K::UnresolvedLookupExpr => {
            tag(s, k);
            if let Some(t) = bound_template(w, e) {
                // The template Kiln bound the name to at the definition
                // (WP-344), by its `Ref`, mapped as every `Ref` is: not the
                // qualifier and name lookup took to find it, which a
                // requalified spelling changes and the entity does not.
                s.uv(ULE_BOUND);
                w.write_ref(s, t);
                // The found set is left out still, as below, and so is a
                // qualifier with a level that names a type (rule 11).
                raise(w, e);
                if let Some(q) = ast.templates.expr_nns.get(e).copied()
                    && crate::own_spelling::nns_left_out(w, q)
                {
                    raise_unlisted(w);
                }
            } else {
                s.bool(aux & 1 != 0);
                let found: Vec<DeclId> = ListId::try_new(n.b())
                    .map(|l| ast.lists.iter::<DeclId>(l).collect())
                    .unwrap_or_default();
                match found.first() {
                    // `V<args>` for a variable template template parameter:
                    // the parameter by position.
                    Some(&d) if ast.decls.get(d).kind() == DeclKind::TemplateTemplateParm => {
                        s.uv(ULE_TTP);
                        decl_words(w, s, d);
                    }
                    _ => {
                        s.uv(ULE_NAMED);
                        crate::expr_dep::name_of(w, s, n.a());
                        // The set found at the definition (possibly empty):
                        // not in the profile, held by the spelling (WP-041).
                        raise(w, e);
                    }
                }
                if ast.templates.expr_nns.get(e).is_some() {
                    // R1 (WP-141): the qualifier names the namespace to find
                    // the set found at the definition.
                    w.ns_refs.pending = crate::ns_refs::found_of(w, e);
                }
                nns_opt(w, s, ast.templates.expr_nns.get(e).copied());
                // Never past this name's qualifier.
                w.ns_refs.pending = None;
            }
            push_args(w, s, ast.templates.expr_targs.get(e).copied(), stack);
        }
        K::DependentScopeDeclRefExpr => {
            tag(s, k);
            nns_opt(w, s, NnsId::try_new(n.a()));
            crate::expr_dep::name_of(w, s, n.b());
            if crate::expr_dep::is_conversion_name(w, n.b()) {
                raise_unlisted(w);
            }
            push_args(w, s, ast.templates.expr_targs.get(e).copied(), stack);
        }
        K::CXXDependentScopeMemberExpr => {
            let base = id(n.a());
            let nns = ast.templates.expr_nns.get(e).copied();
            let spelled = base
                .filter(|&b| {
                    let bn = x.get(b);
                    bn.is_type_dependent()
                        && !(bn.kind() == K::CXXThisExpr && x.this_is_implicit(b))
                })
                .and(nns);
            tag(s, k);
            // The class whose dependent using-declaration the name found
            // (`dependent_using_owner`) and the declarations it found at
            // the definition (`dependent_member_found`): left out, and in
            // the unit's list.
            if ast.templates.dependent_using_owner.contains(e)
                || ast.templates.dependent_member_found.contains(e)
            {
                raise(w, e);
            }
            s.flags(FlagWord::new().bit(base.is_some() && aux & 1 != 0).bit(spelled.is_some()));
            crate::expr_dep::name_of(w, s, n.b());
            if crate::expr_dep::is_conversion_name(w, n.b()) {
                raise_unlisted(w);
            }
            nns_opt(w, s, if spelled.is_some() { None } else { nns });
            push_args(w, s, ast.templates.expr_targs.get(e).copied(), stack);
            if let Some(q) = spelled {
                spelled_nns(w, s, q);
            }
            stack.push(P::Opt(base));
        }
        K::SizeOfPackExpr => {
            tag(s, k);
            match DeclId::try_new(n.a()) {
                Some(d) => {
                    s.opt(true);
                    decl_words(w, s, d);
                }
                None => {
                    s.opt(false);
                }
            }
        }

        // ----- operators
        K::UnaryOperator => {
            tag(s, k);
            aux_tag(
                s,
                UnaryOp::from_u8(aux).map(|o| unary_op::row(&o)),
                "profile/UnaryOperator.aux",
            );
            oper_left_out(w, e);
            stack.push(P::Opt(id(n.a())));
        }
        K::ParenExpr | K::PackExpansionExpr | K::CXXNoexceptExpr | K::IntegerPackExpr => {
            tag(s, k);
            stack.push(P::Opt(id(n.a())));
        }
        K::BinaryOperator => {
            tag(s, k);
            aux_tag(
                s,
                BinaryOp::from_u8(aux).map(|o| binary_op::row(&o)),
                "profile/BinaryOperator.aux",
            );
            oper_left_out(w, e);
            stack.extend([P::Opt(id(n.a())), P::Opt(id(n.b()))]);
        }
        K::ArraySubscriptExpr
        | K::PackIndexingExpr
        | K::ArrayInitLoopExpr
        | K::DesignatedInitUpdateExpr => {
            tag(s, k);
            stack.extend([P::Opt(id(n.a())), P::Opt(id(n.b()))]);
        }
        K::CompoundAssignOperator => {
            tag(s, k);
            aux_tag(
                s,
                BinaryOp::from_u8(aux).map(|o| binary_op::row(&o)),
                "profile/CompoundAssignOperator.aux",
            );
            oper_left_out(w, e);
            stack.extend([P::Opt(id(n.a())), P::Expr(x.compound_assign(e).rhs)]);
        }
        K::ConditionalOperator => {
            let [t, f] = x.cond_arms(e);
            tag(s, k);
            stack.extend([P::Opt(id(n.a())), P::Expr(t), P::Expr(f)]);
        }
        K::CXXFoldExpr => {
            tag(s, k);
            let op = BinaryOp::from_u8(aux);
            aux_tag(s, op.map(|o| binary_op::row(&o)), "profile/CXXFoldExpr.aux");
            // The fold's definition-context operator set (`oper_lookups`,
            // Kiln WP-2625) is left out as a dependent operator's is (WP-138);
            // a fold over `->*` without one is refused, as in the full walk.
            if let Some(op) = op {
                crate::expr_dep::fold_set_or_refuse(w, s, e, op);
            }
            oper_left_out(w, e);
            stack.extend([P::Opt(id(n.a())), P::Opt(id(n.b()))]);
        }
        K::CallExpr | K::CXXMemberCallExpr => {
            tag(s, k);
            stack.push(P::Opt(id(n.a())));
            push_list_raw(w, n.b(), stack);
        }
        K::CXXOperatorCallExpr => {
            tag(s, k);
            aux_tag(
                s,
                OverloadedOperator::from_u8(aux).map(|o| overloaded_operator::row(&o)),
                "profile/CXXOperatorCallExpr.aux",
            );
            stack.push(P::Opt(id(n.a())));
            push_list_raw(w, n.b(), stack);
        }
        K::PseudoObjectExpr => stack.push(P::Expr(x.pseudo_syntactic(e, &ast.lists))),
        K::CXXRewrittenBinaryOperator => {
            let (op, written) = x.rewritten_written(e);
            tag(s, k);
            s.tag(binary_op::row(&op));
            push_list(w, written, stack);
        }
        K::InitListExpr if let Some(written) = x.syntactic_list(e) => {
            // Kiln WP-4552 profiles the written clauses, which distinguish a
            // nested designator from a list with explicit subobject braces.
            stack.push(P::Expr(written));
        }
        K::BinaryConditionalOperator | K::ParenListExpr | K::InitListExpr => {
            tag(s, k);
            push_list_raw(w, n.a(), stack);
        }
        K::DesignatedInitExpr => {
            let ds = x.designators(e).to_vec();
            tag(s, k);
            s.count(ds.len());
            for d in ds {
                match d {
                    // On the stack, as Kiln's `Work::Word`s: written at
                    // once, a field would come before an earlier index's
                    // bounds, so `[i].f` and `.f[i]` would be one string.
                    Designator::Field { name, loc: _ } => stack.extend([P::Uv(1), P::Sym(name)]),
                    Designator::Index { index, .. } => stack.extend([P::Uv(2), P::Expr(index)]),
                    Designator::Range { first, last, .. } => {
                        stack.extend([P::Uv(3), P::Expr(first), P::Expr(last)]);
                    }
                }
            }
            stack.push(P::Opt(id(n.a())));
        }

        // ----- casts and construction: the written type
        K::CStyleCastExpr
        | K::CXXFunctionalCastExpr
        | K::CXXStaticCastExpr
        | K::CXXConstCastExpr
        | K::CXXReinterpretCastExpr
        | K::CXXDynamicCastExpr
        | K::BuiltinBitCastExpr => {
            tag(s, k);
            // `T{y}` and `T(y)` are two expressions (Kiln WP-6087).
            if k == K::CXXFunctionalCastExpr {
                s.bool(n.has(ExprFlags::ELIDED_LIST));
            }
            aux_tag(s, CastKind::from_u8(aux).map(|c| cast_kind::row(&c)), "profile/cast.aux");
            s.tag(value_category::row(&n.value_category()));
            w.write_type(s, n.ty());
            stack.push(P::Opt(id(n.a())));
        }
        K::CXXUnresolvedConstructExpr => {
            let t = x.unresolved_construct_type(e);
            tag(s, k);
            s.bool(aux & 1 != 0);
            w.write_type(s, t);
            push_list_raw(w, n.a(), stack);
        }
        K::CXXParenListInitExpr => {
            tag(s, k);
            w.write_type(s, n.ty());
            push_list_raw(w, n.a(), stack);
        }
        K::CXXConstructExpr | K::CXXTemporaryObjectExpr => {
            tag(s, k);
            w.write_type(s, n.ty());
            decl_words(w, s, x.constructor(e));
            push_list_raw(w, n.b(), stack);
        }
        K::CompoundLiteralExpr => {
            tag(s, k);
            w.write_type(s, n.ty());
            stack.push(P::Opt(id(n.a())));
        }
        K::CXXDefaultArgExpr => {
            tag(s, k);
            decl_words(w, s, x.default_arg_param(e));
        }
        K::CXXDefaultInitExpr => {
            tag(s, k);
            decl_words(w, s, x.default_init_field(e));
        }
        K::ArrayInitIndexExpr | K::NoInitExpr => tag(s, k),

        // ----- memory, exceptions, RTTI
        K::CXXNewExpr => {
            let ne = *x.new_extra(e);
            let style = x.new_init_style(e);
            if ne.operator_new.is_some() || ne.operator_delete.is_some() {
                // The functions a resolved allocation chose where it was
                // written: not in the profile (WP-041, rule 6).
                raise(w, e);
            }
            tag(s, k);
            s.flags(
                FlagWord::new().bit(n.has(ExprFlags::GLOBAL)).bit(n.has(ExprFlags::ARRAY_FORM)),
            );
            s.tag(new_init_style::row(&style));
            w.write_type(s, ne.allocated_ty);
            stack.extend([P::Opt(ne.array_size), P::Opt(ne.init)]);
            match ne.placement {
                Some(p) => push_list(w, p, stack),
                None => stack.push(P::Uv(0)),
            }
        }
        K::CXXDeleteExpr => {
            if n.b() != 0 {
                // The deallocation function chosen where it was written.
                raise(w, e);
            }
            tag(s, k);
            s.flags(
                FlagWord::new().bit(n.has(ExprFlags::GLOBAL)).bit(n.has(ExprFlags::ARRAY_FORM)),
            );
            stack.push(P::Opt(id(n.a())));
        }
        K::CXXThrowExpr => {
            tag(s, k);
            stack.push(P::Opt(x.throw_operand(e)));
        }
        K::CXXPseudoDestructorExpr => {
            let (base, arrow, destroyed) = x.pseudo_destructor(e);
            tag(s, k);
            s.bool(arrow);
            w.write_type(s, destroyed);
            // Rule 11: the qualifier Kiln does not keep.
            if x.pseudo_destructor_qualified(e) {
                raise_unlisted(w);
            }
            stack.push(P::Expr(base));
        }
        K::CXXTypeidExpr => {
            tag(s, k);
            match x.typeid_operand(e) {
                TypeidOperand::Type(t) => {
                    s.uv(1);
                    w.write_type(s, t);
                }
                TypeidOperand::Expr(o) => {
                    s.uv(0);
                    stack.push(P::Expr(o));
                }
            }
        }

        // ----- traits
        K::UnaryExprOrTypeTraitExpr => {
            tag(s, k);
            aux_tag(
                s,
                TraitKind::from_u8(aux).map(|t| trait_kind::row(&t)),
                "profile/UnaryExprOrTypeTraitExpr.aux",
            );
            // The alignment an `alignof` keeps: Kiln's profile does not hold
            // it, and the unit's list does (`own_spelling`, `Fact::Align`).
            if n.b() != 0 {
                raise(w, e);
            }
            if n.has(ExprFlags::ARG_IS_TYPE) {
                s.uv(1);
                type_opt(w, s, x.trait_type_arg(e));
            } else {
                s.uv(0);
                stack.push(P::Opt(id(n.a())));
            }
        }
        K::TypeTraitExpr => {
            tag(s, k);
            aux_tag(
                s,
                TypeTrait::from_u8(aux).map(|t| type_trait::row(&t)),
                "profile/TypeTraitExpr.aux",
            );
            let ts: Vec<QualType> = ast.lists.iter::<QualType>(x.type_trait_args(e)).collect();
            w.write_types(s, &ts);
        }
        K::ArrayTypeTraitExpr => {
            tag(s, k);
            aux_tag(
                s,
                TypeTrait::from_u8(aux).map(|t| type_trait::row(&t)),
                "profile/ArrayTypeTraitExpr.aux",
            );
            w.write_type(s, x.array_trait_type(e));
            stack.push(P::Opt(x.array_trait(e).dim));
        }
        K::ExpressionTraitExpr => {
            tag(s, k);
            aux_tag(
                s,
                TypeTrait::from_u8(aux).map(|t| type_trait::row(&t)),
                "profile/ExpressionTraitExpr.aux",
            );
            stack.push(P::Expr(x.expression_trait_operand(e)));
        }
        K::RequiresExpr => match ast.requires_of(e).copied() {
            Some(r) => {
                tag(s, k);
                // The parameters by type only; a reference to one is its
                // position (`decl_words`).
                let params: Vec<DeclId> = ast.lists.iter::<DeclId>(r.params).collect();
                s.count(params.len());
                for p in params {
                    type_opt(w, s, ast.decls.get(p).ty());
                }
                let reqs = ast.templates.requirements(&r).to_vec();
                s.count(reqs.len());
                for req in reqs {
                    match req {
                        Requirement::Simple(x) => stack.extend([P::Uv(R_SIMPLE), P::Expr(x)]),
                        Requirement::Type(t, _position) => {
                            stack.extend([P::Uv(R_TYPE), P::Type(t)]);
                        }
                        Requirement::Compound { expr, noexcept, constraint } => stack.extend([
                            P::Uv(R_COMPOUND),
                            P::Uv(u64::from(noexcept.is_some())),
                            P::Expr(expr),
                            P::Opt(constraint),
                        ]),
                        Requirement::Nested(c) => stack.extend([P::Uv(R_NESTED), P::Expr(c)]),
                    }
                }
            }
            None => stack.push(P::Full(e)),
        },
        K::ConceptSpecializationExpr => {
            tag(s, k);
            match DeclId::try_new(n.a()) {
                Some(c) if ast.decls.get(c).kind() == DeclKind::TemplateTemplateParm => {
                    s.uv(1);
                    decl_words(w, s, c);
                }
                Some(c) => {
                    s.uv(2);
                    w.write_ref(s, ast.entity_key(c));
                }
                None => {
                    s.uv(0);
                }
            }
            match ArgListId::try_new(n.b()) {
                Some(l) => {
                    s.opt(true);
                    w.write_args(s, l);
                }
                None => {
                    s.opt(false);
                }
            }
        }

        // ----- no equivalence rule: in full, a function of the spelling;
        // and a reflection or a splice, whose profile needs facts the
        // digest does not yet write in profile form (their package's)
        K::CXXReflectExpr
        | K::CXXSpliceExpr
        | K::UserDefinedLiteral
        | K::ImaginaryLiteral
        | K::EmbedExpr
        | K::UnresolvedMemberExpr
        | K::SubstNonTypeTemplateParmPackExpr
        | K::FunctionParmPackExpr
        | K::CXXInheritedCtorInitExpr
        | K::CXXStdInitializerListExpr
        | K::OffsetOfExpr
        | K::LambdaExpr
        | K::CoawaitExpr
        | K::DependentCoawaitExpr
        | K::CoyieldExpr
        | K::StmtExpr
        | K::ChooseExpr
        | K::GenericSelectionExpr
        | K::VAArgExpr
        | K::AtomicExpr
        | K::ShuffleVectorExpr
        | K::ConvertVectorExpr
        | K::ExtVectorElementExpr
        | K::RecoveryExpr
        | K::CXXExpansionSelectExpr => stack.push(P::Full(e)),
    }
    stack[mark..].reverse();
}

/// A transparent node: its operand, or the placeholder of an absent one.
fn transparent(s: &mut Stream, a: Option<ExprId>, stack: &mut Vec<P>) {
    match a {
        Some(a) => stack.push(P::Expr(a)),
        None => {
            s.uv(0).indeterminate(Cause::Unaccounted("profile/transparent.a"));
        }
    }
}

/// A literal's constant value.
fn literal_value(w: &mut Walk<'_>, s: &mut Stream, v: Option<slip_kiln::kiln::ast::ConstValueId>) {
    match v {
        Some(v) => crate::value::value(w, s, v),
        None => {
            s.uv(0).indeterminate(Cause::Unaccounted("profile/literal"));
        }
    }
}

#[cfg(test)]
#[path = "expr_profile_tests.rs"]
pub(crate) mod tests;
