//! Templates and specialisations (`spec/digest-kinds.md` §9, digest §8):
//! template heads, `TemplateInfo` and `TemplateParmInfo` (§9.2), the
//! links and specialisation records (§9.1, §9.4), and the rows of
//! `TemplateTables` keyed by a declaration or an expression (§9.5).
//! Decisions the specs left open: `spec/landed/digest-kinds/WP-029.md`.

use slip_kiln::kiln::ast::decl::{DeclKind, FriendTarget, TemplLink, TemplLinkKind};
use slip_kiln::kiln::ast::templates::{
    MemberSpecInfo, PartialSpecInfo, SpecInfo, SpecKind, TemplateParmInfo,
};
use slip_kiln::kiln::ast::types::{ArgView, TemplateArg};
use slip_kiln::kiln::ast::{DeclId, ExprId, TemplateParamListId};

use crate::Cause;
use crate::keys::{Role, info};
use crate::refs::{REF_NONE, REF_PARAM};
use crate::stream::{FlagWord, Stream};
use crate::tables::{arg_view, spec_kind, templ_link_kind, ttp_kind};
use crate::walk::{TOO_DEEP, Walk};

/// The specialisation kind that governs declaration `d`: the first kind
/// found climbing from `d` through its lexical contexts, where each step
/// reads the declaration's own `SpecInfo` or `MemberSpecInfo` and else its
/// entity's (Kiln keys a member specialisation by the entity's first
/// declaration, not by an out-of-line definition of it). The climb stops
/// at the first kind found, so an explicit specialisation and what is
/// written in it are governed by `ExplicitSpecialization` whatever
/// encloses them (digest §2.1), and a friend defined in an instantiation
/// by the instantiation. `None`: nothing on the way has a kind.
pub(crate) fn governing_kind(w: &Walk<'_>, d: DeclId) -> Option<SpecKind> {
    let ast = w.ast;
    let own = |x: DeclId| {
        ast.spec_info(x)
            .map(|(_, i)| i.kind)
            .or_else(|| ast.member_spec_info(x).map(|(_, i)| i.kind))
    };
    let mut c = Some(d);
    for _ in 0..GOVERNING_LIMIT {
        let x = c?;
        if let Some(k) = own(x).or_else(|| own(w.entity(x))) {
            return Some(k);
        }
        c = ast.decls.lexical_ctx(x);
    }
    None
}

/// Contexts deeper than this are not climbed by `governing_kind`.
const GOVERNING_LIMIT: u32 = 1024;

/// Whether the declaration `x` was made by instantiation, of any form.
/// Decided by, in turn: its own `SpecInfo` kind; else the
/// `MemberSpecInfo` kind of `x` or of its entity, unless that is
/// `ExplicitSpecialization` (Kiln puts the definition it instantiates for
/// a member defined outside its class template, `A<int>::s`, at namespace
/// scope: only the kind says it is an instantiation); else the kind that
/// governs its lexical context (`governing_kind`). An explicitly
/// specialised member thus answers by where the declaration is: the one
/// Kiln made in the implicit instantiation of its class (`template <>
/// void Q<int>::g(int) {}` keeps it in the chain) was made by
/// instantiation, the specialisation written in source was not.
pub(crate) fn instantiated_declaration(w: &Walk<'_>, x: DeclId) -> bool {
    let ast = w.ast;
    let member = |y: DeclId| ast.member_spec_info(y).map(|(_, i)| i.kind);
    let kind = match ast.spec_info(x) {
        Some((_, i)) => Some(i.kind),
        None => match member(x).or_else(|| member(w.entity(x))) {
            Some(k) if k != SpecKind::ExplicitSpecialization => Some(k),
            Some(_) | None => ast.decls.lexical_ctx(x).and_then(|c| governing_kind(w, c)),
        },
    };
    match kind {
        Some(
            SpecKind::ImplicitInstantiation
            | SpecKind::ExplicitInstantiationDeclaration
            | SpecKind::ExplicitInstantiationDefinition,
        ) => true,
        Some(SpecKind::ExplicitSpecialization | SpecKind::Undeclared) | None => false,
    }
}

/// Whether declaration `x` itself was made by instantiation, for what
/// Kiln writes onto it (§11.9, `attrs::moved_kinds`): its own `SpecInfo`
/// or `MemberSpecInfo` (Kiln links only the declarations it makes for a
/// specialisation or a member of one) has an instantiation kind; or it
/// has none, or `ExplicitSpecialization`, and its lexical context is
/// governed by an instantiation (`governing_kind`: a friend or member
/// Kiln declared in an instantiated class). Unlike
/// [`instantiated_declaration`] it does not read the entity's kind for a
/// declaration with none of its own: a friend written in a class that is
/// no instantiation, redeclaring a member of one (`friend void
/// X<int>::f();`), was written in source.
pub(crate) fn made_by_instantiation(w: &Walk<'_>, x: DeclId) -> bool {
    let ast = w.ast;
    let own = ast
        .spec_info(x)
        .map(|(_, i)| i.kind)
        .or_else(|| ast.member_spec_info(x).map(|(_, i)| i.kind));
    let kind = match own {
        Some(k) if k != SpecKind::ExplicitSpecialization => Some(k),
        Some(_) | None => ast.decls.lexical_ctx(x).and_then(|c| governing_kind(w, c)),
    };
    matches!(
        kind,
        Some(
            SpecKind::ImplicitInstantiation
                | SpecKind::ExplicitInstantiationDeclaration
                | SpecKind::ExplicitInstantiationDefinition
        )
    )
}

/// The template head of a discriminator (§9, §3.3): `record
/// TemplateParamList` with each parameter as its `DeclNode` rows (which
/// bring in its `TemplateParmInfo`) and nothing else, so that a key does
/// not change when a default argument is added.
pub(crate) fn template_head(w: &mut Walk<'_>, s: &mut Stream, l: TemplateParamListId) {
    head(w, s, l, Head::Key);
}

/// `record TemplateParamList` (§9.2) as a unit writes it: the parameters
/// as `decl*`, each its whole stream (§5.1), which closes with the rows
/// of `TemplateTables` keyed by the parameter: its default argument
/// (`decl_maps`).
pub(crate) fn template_head_unit(w: &mut Walk<'_>, s: &mut Stream, l: TemplateParamListId) {
    head(w, s, l, Head::Unit(&[]));
}

/// How a head is written.
#[derive(Clone, Copy)]
enum Head<'h> {
    /// A key's: `DeclNode` rows only.
    Key,
    /// A unit's: each parameter's whole stream. The lists are those of the
    /// template's other declarations: a parameter that has no default of
    /// its own nor an inherited one is written from the parameter of the
    /// declaration that gives it one (§2.3: default template arguments
    /// "each from the declaration that gives it").
    Unit(&'h [TemplateParamListId]),
}

/// Writes a template parameter depth: raw `depth` normally, or relative to
/// [`Walk::head_depth_base`] while writing a friend class template's head in
/// key form (`own_spelling::write_friend_heads_key`, WP-126 FR2).
///
/// Under `Some(base)`, depths `>= base` (the head's own parameters and nested
/// TTP heads) are written as `(true, depth - base)` and enclosing outer
/// parameters (`< base`) are written as `(false, depth)`, keeping outer
/// parameters distinct from the head's own parameters.
pub(crate) fn write_head_depth(w: &Walk<'_>, s: &mut Stream, depth: u32) {
    match w.head_depth_base {
        None => {
            s.uv(u64::from(depth));
        }
        Some(base) => {
            if let Some(rel) = depth.checked_sub(base) {
                s.bool(true).uv(u64::from(rel));
            } else {
                s.bool(false).uv(u64::from(depth));
            }
        }
    }
}

fn head(w: &mut Walk<'_>, s: &mut Stream, l: TemplateParamListId, how: Head<'_>) {
    if !w.enter() {
        s.uv(0).indeterminate(TOO_DEEP);
        return;
    }
    let forced_key = matches!(how, Head::Key);
    if forced_key {
        w.head_key_mode += 1;
    }
    let ast = w.ast;
    let list = ast.templates.param_list(l);
    let (depth, params, requires) = (list.depth, list.params, list.requires);
    write_head_depth(w, s, u32::from(depth));
    let params: Vec<DeclId> = ast.lists.iter::<DeclId>(params).collect();
    s.count(params.len());
    // The other declarations' parameters, each list read once (linear).
    let others: Vec<Vec<DeclId>> = match how {
        Head::Key => Vec::new(),
        Head::Unit(others) => others
            .iter()
            .map(|&o| ast.lists.iter::<DeclId>(ast.templates.param_list(o).params).collect())
            .collect(),
    };
    for (i, &p) in params.iter().enumerate() {
        match how {
            Head::Key => w.decl_node(s, p, p),
            Head::Unit(_) => {
                let q = default_giver(w, p, i, &others);
                w.decl_stream(s, q, q);
            }
        }
    }
    s.opt(requires.is_some());
    if let Some(r) = requires {
        match how {
            // A key's head holds the requires-clause's canonical operand,
            // as a trailing one's (§3.3, §4.4): two spellings of one
            // constraint are one key.
            Head::Key => crate::expr_dep::profile_expr(w, s, r),
            Head::Unit(_) => crate::expr::requires_clause(w, s, r),
        }
    }
    if forced_key {
        w.head_key_mode -= 1;
    }
    w.leave();
}

/// The parameter at position `i` whose stream a unit writes for `p`: `p`
/// itself if it has a default (its own or inherited) or if no other
/// declaration's parameter at `i` has one of its own; else the first such
/// parameter, in the order of `others`.
fn default_giver(w: &Walk<'_>, p: DeclId, i: usize, others: &[Vec<DeclId>]) -> DeclId {
    if default_of(w, p).is_some() {
        return p;
    }
    let defaults = &w.ast.templates.defaults;
    others
        .iter()
        .filter_map(|l| l.get(i).copied())
        .find(|&q| defaults.get(q).is_some())
        .unwrap_or(p)
}

/// The default template argument of parameter `p`: its own, or the one
/// `inherited_defaults` names (§9.5).
fn default_of(w: &Walk<'_>, p: DeclId) -> Option<TemplateArg> {
    let templates = &w.ast.templates;
    templates.defaults.get(p).copied().or_else(|| {
        templates.inherited_defaults.get(p).and_then(|&o| templates.defaults.get(o).copied())
    })
}

/// The `data` row of a template parameter: `record TemplateParmInfo`
/// (§9.2). A template template parameter's own head is written in the
/// form of the stream that holds it: the key's inside a key, a unit's
/// (defaults included) otherwise.
pub(crate) fn template_parm_info(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let Some(&TemplateParmInfo {
        depth,
        index,
        pack,
        typename_kw: _,
        constraint,
        params,
        ttp_kind,
    }) = w.ast.template_parm(d)
    else {
        s.uv(0).indeterminate(Cause::Unaccounted("TemplateParmInfo/missing"));
        return;
    };
    write_head_depth(w, s, u32::from(depth));
    s.uv(u64::from(index)).flags(FlagWord::new().bit(pack));
    crate::expr::child_opt(w, s, constraint);
    s.opt(params.is_some());
    if let Some(l) = params {
        if w.in_key > 0 || w.head_key_mode > 0 {
            template_head(w, s, l);
        } else {
            template_head_unit(w, s, l);
        }
    }
    s.tag(ttp_kind::row(&ttp_kind));
}

/// The `data` row of a template: `record TemplateInfo` (§9.2): the head,
/// with each default from the declaration that gives it (§2.3), the
/// pattern written whole (`decl?`, its defining declaration if it has
/// one), and a concept's constraint.
pub(crate) fn template_info(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    let Some(i) = ast.template_info(d) else {
        s.uv(0).indeterminate(Cause::Unaccounted("TemplateInfo/missing"));
        return;
    };
    let (params, pattern, constraint) = (i.params, i.pattern, i.constraint);
    // A template's redeclarations are those of its pattern (Kiln's
    // `Ast::first`): their heads, latest first, without `d`'s own.
    // Those an instantiation made outside its class left out (WP-032).
    let others: Vec<TemplateParamListId> = w
        .redecls(d)
        .into_iter()
        .filter(|&t| t != d)
        .filter_map(|t| ast.template_info(t).map(|x| x.params))
        .collect();
    head(w, s, params, Head::Unit(&others));
    s.opt(pattern.is_some());
    if let Some(p) = pattern {
        // Its defining declaration (a variable's, `units::defining_decl`).
        let read = crate::units::defining_decl(w, p).unwrap_or(p);
        w.decl_stream(s, read, p);
    }
    crate::expr::child_opt(w, s, constraint);
}

/// `record TemplLink` (§9.1): the `templ` row of the payload record of
/// declaration `d`. `0-kind` is `enum TemplLinkKind?` (absent for the
/// word 0), then the row of the kind's index: nothing for a pattern
/// (`Pattern.0-index` is `out`), else the record it indexes.
pub(crate) fn templ_link(w: &mut Walk<'_>, s: &mut Stream, d: DeclId, l: TemplLink) {
    let Some((kind, index)) = l.get() else {
        s.opt(false);
        if !l.is_none() {
            // A tag no variant of `TemplLinkKind` has.
            s.indeterminate(Cause::Unaccounted("TemplLink/0-kind"));
        }
        return;
    };
    s.opt(true).tag(templ_link_kind::row(&kind));
    let templates = &w.ast.templates;
    match kind {
        TemplLinkKind::Pattern => {}
        TemplLinkKind::Specialization => match templates.spec(index).copied() {
            Some(info) => {
                spec_info(w, s, &info);
                // The arguments as written (MF1, WP-106 fix round 3): the
                // canonical list Kiln matched may have lost sugar that
                // changes the specialisation (K1).
                if let Some(l) = w.ast.templates.args_as_written(d) {
                    s.absorb(w.lost_sugar_args(l));
                }
            }
            None => {
                s.uv(0).indeterminate(Cause::Unaccounted("TemplLink/Specialization.0-index"));
            }
        },
        TemplLinkKind::MemberOfSpecialization => match templates.member_spec(index).copied() {
            Some(info) => member_spec_info(w, s, d, &info),
            None => {
                s.uv(0)
                    .indeterminate(Cause::Unaccounted("TemplLink/MemberOfSpecialization.0-index"));
            }
        },
        TemplLinkKind::PartialSpecialization => match templates.partial(index).copied() {
            Some(info) => partial_spec_info(w, s, &info),
            None => {
                s.uv(0)
                    .indeterminate(Cause::Unaccounted("TemplLink/PartialSpecialization.0-index"));
            }
        },
    }
}

/// `enum SpecKind`. `Undeclared` is `out`: such a specialisation has no
/// unit (§9), so no stream should meet it.
fn write_spec_kind(s: &mut Stream, k: SpecKind) {
    s.tag(spec_kind::row(&k));
    match k {
        SpecKind::Undeclared => {
            s.indeterminate(Cause::Unaccounted("SpecKind/Undeclared"));
        }
        SpecKind::ImplicitInstantiation
        | SpecKind::ExplicitSpecialization
        | SpecKind::ExplicitInstantiationDeclaration
        | SpecKind::ExplicitInstantiationDefinition => {}
    }
}

/// `record SpecInfo` (§9.4). `template` and `args` are `keyed`. For a
/// specialisation of the definition class (kind `ImplicitInstantiation`
/// or `ExplicitInstantiationDeclaration`), `from` and `from_args` are
/// written in their empty form: Kiln chooses the pattern when it
/// instantiates the definition, and they are the resolved unit
/// `definition`'s (§11.9, [`spec_definition`]).
fn spec_info(w: &mut Walk<'_>, s: &mut Stream, x: &SpecInfo) {
    let SpecInfo {
        template: _,
        args: _,
        kind,
        from,
        from_args,
        point_of_instantiation: _,
        print_args: _,
        defaulted,
    } = *x;
    write_spec_kind(s, kind);
    let moved = match kind {
        SpecKind::ImplicitInstantiation | SpecKind::ExplicitInstantiationDeclaration => true,
        SpecKind::Undeclared
        | SpecKind::ExplicitSpecialization
        | SpecKind::ExplicitInstantiationDefinition => false,
    };
    if moved {
        s.uv(REF_NONE).opt(false);
    } else {
        spec_from(w, s, from, from_args);
    }
    s.uv(defaulted);
}

/// `SpecInfo` `from` and `from_args`.
fn spec_from(
    w: &mut Walk<'_>,
    s: &mut Stream,
    from: DeclId,
    from_args: Option<slip_kiln::kiln::ast::ArgListId>,
) {
    write_pattern_ref(w, s, from);
    s.opt(from_args.is_some());
    if let Some(l) = from_args {
        w.write_args(s, l);
    }
}

/// The rows of `SpecInfo` that open the resolved unit `definition` of a
/// specialisation (§11.9): `from` and `from_args`. Nothing for an entity
/// with no `SpecInfo`.
pub(crate) fn spec_definition(w: &mut Walk<'_>, s: &mut Stream, e: DeclId) {
    if let Some((_, &SpecInfo { from, from_args, .. })) = w.ast.spec_info(e) {
        spec_from(w, s, from, from_args);
    }
}

/// `record MemberSpecInfo` (§9.4) of declaration `d`. `kind` is the
/// member's effective kind (§11.10, `demand::effective_kind`), not the
/// one Kiln holds, which depends on what was instantiated first.
fn member_spec_info(w: &mut Walk<'_>, s: &mut Stream, d: DeclId, x: &MemberSpecInfo) {
    let MemberSpecInfo { instantiated_from, kind, point_of_instantiation: _ } = *x;
    write_pattern_ref(w, s, instantiated_from);
    let kind = crate::demand::effective_kind(w, d).unwrap_or(kind);
    write_spec_kind(s, kind);
}

/// `record PartialSpecInfo` (§9.4): `template` and `canonical` are
/// `keyed`, `params` is the head as a unit writes it. The record has
/// private fields (`shapes`, `shapes_len`), so it is read field by field
/// and not destructured.
///
/// The arguments are in the key only, where a profile's left-out fact
/// (`Walk::left_out`) is ignored; the unit, whose meaning is that of its
/// arguments, adds to its list the left-out facts of the arguments as
/// written (`PartialSpecInfo::args`; digest-kinds §4.4 "Spellings"). The
/// canonical list is walked into a stream that is dropped, as in a key
/// (with the unit state and the type digests' state put aside), for its
/// mark: what a canonical operand without a spelling is (rule 5).
fn partial_spec_info(w: &mut Walk<'_>, s: &mut Stream, x: &PartialSpecInfo) {
    template_head_unit(w, s, x.params);
    if !w.unit_level() {
        return;
    }
    let saved = w.take_unit();
    let types = w.take_types();
    let before = w.left_out;
    w.in_key += 1;
    w.write_args(&mut Stream::new(), x.canonical);
    w.in_key -= 1;
    let marked = w.left_out != before;
    w.restore_types(types);
    w.unit = saved;
    // The list as written against the canonical one (rule 12): Kiln
    // WP-3016/3142 keeps it for a partial specialisation of a class and of
    // a variable template.
    let written = w.ast.templates.args_as_written(x.partial).map(|l| (l, x.canonical));
    if let Some((l, _)) = written {
        s.absorb(w.lost_sugar_args(l));
    }
    crate::own_spelling::left_out_of_args(w, s, x.args, written, marked);
}

/// `ref` to a declaration of a pattern (§9): `Ref::none` for one that has
/// no key, a local declaration of the template's unit (a parameter, a
/// local variable, class or label), without a cause; a template parameter
/// is `Ref::template_param`; any other is its `Ref` as `write_ref` writes
/// it.
fn write_pattern_ref(w: &mut Walk<'_>, s: &mut Stream, p: DeclId) {
    if is_pattern_local(w, p) {
        s.uv(REF_NONE);
    } else {
        w.write_ref(s, p);
    }
}

fn write_pattern_ref_opt(w: &mut Walk<'_>, s: &mut Stream, p: Option<DeclId>) {
    match p {
        Some(p) => write_pattern_ref(w, s, p),
        None => {
            s.uv(REF_NONE);
        }
    }
}

/// A declaration of another unit that has no key: local to its unit
/// (digest §4.3), not a template parameter.
fn is_pattern_local(w: &Walk<'_>, p: DeclId) -> bool {
    let kind = w.ast.decls.get(p).kind();
    if kind == DeclKind::TemplateTypeParm
        || kind == DeclKind::NonTypeTemplateParm
        || kind == DeclKind::TemplateTemplateParm
    {
        return false;
    }
    let local_role = match info(kind).role {
        Role::Local => true,
        Role::Nothing
        | Role::Transparent
        | Role::Root
        | Role::Entity(_)
        | Role::Content(_)
        | Role::InParent
        | Role::Unsupported(_) => false,
    };
    local_role || (w.is_local(p) && !w.is_local_extern(p))
}

/// The `in` rows of `TemplateTables` whose map is keyed by `ExprId`
/// (§9.5), for `e`, in table order and each in its empty form when the
/// map has no entry: they close every expression's stream (§2.1 step 3).
#[allow(dead_code, reason = "called by the expression area (expr.rs)")]
pub(crate) fn expr_maps(w: &mut Walk<'_>, s: &mut Stream, e: ExprId) {
    let ast = w.ast;
    let tables = &ast.templates;
    // expr_targs: enum ArgView*?
    let targs = tables.expr_targs.get(e).copied();
    s.opt(targs.is_some());
    if let Some(l) = targs {
        w.write_args(s, l);
    }
    // expr_nns: enum Nns?
    let nns = tables.expr_nns.get(e).copied();
    s.opt(nns.is_some());
    if let Some(n) = nns {
        // R1 (WP-141): an unresolved name's qualifier names the namespace
        // to find what the lookup found; a concept-id's, the concept (A2).
        w.ns_refs.pending = crate::ns_refs::found_of(w, e);
        w.write_written_nns(s, n);
        // Never past this name's qualifier.
        w.ns_refs.pending = None;
    }
    // oper_lookups: record OperLookups, whose one `in` row `by_expr` is
    // `ref*sorted?`: the declarations of the candidates (`decl`; `found`
    // is `out`), absent when the expression has no set. Kiln's
    // instantiation tells absent (a new lookup) from empty (none):
    // `Sema::oper_rebuild_set`.
    let decls: Option<Vec<DeclId>> =
        tables.oper_lookups.of(e).map(|cands| cands.iter().map(|c| c.decl).collect());
    s.opt(decls.is_some());
    if let Some(decls) = decls {
        let start = s.as_bytes().len();
        w.write_refs_sorted(s, &decls);
        let end = s.as_bytes().len();
        w.relax_set_candidate(s, crate::relax::CandidateKind::OperLookup, e, start, end);
    }
    // size_of_pack_origin: ref.
    match tables.size_of_pack_origin.get(e).copied() {
        Some(d) => pack_ref(w, s, d),
        None => {
            s.uv(REF_NONE);
        }
    }
    // size_of_pack_partial: enum ArgView*?
    let partial = tables.size_of_pack_partial.get(e).copied();
    s.opt(partial.is_some());
    if let Some(l) = partial {
        w.write_args(s, l);
    }
    // pack_index_origin: bool.
    s.bool(tables.pack_index_origin.contains(e));
    // pseudo_dtor_name: sym?
    let name = tables.pseudo_dtor_name.get(e).copied();
    s.opt(name.is_some());
    if let Some(n) = name {
        w.write_sym(s, n);
    }
    // pseudo_dtor_first-type: type? (`-position` is `out`).
    let first = tables.pseudo_dtor_first.get(e).map(|&(q, _)| q);
    w.write_type_opt(s, first);
}

/// The `ref` of `size_of_pack_origin`: the pack a substituted `sizeof...`
/// named, which the literal still mangles by. A template parameter pack is
/// `Ref::template_param`; a function parameter pack of the pattern has no
/// key and no ordinal of this unit, and is `Ref::param` with the
/// function-scope depth and the position Kiln stores (what the mangling
/// `sZ fL<depth>p<index>_` reads).
fn pack_ref(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    if ast.decls.get(d).kind() == DeclKind::ParmVar {
        match ast.decls.param(d) {
            Some(p) => {
                s.uv(REF_PARAM).uv(u64::from(p.scope_depth())).uv(u64::from(p.index));
            }
            None => {
                s.uv(REF_NONE)
                    .indeterminate(Cause::Unaccounted("TemplateTables/size_of_pack_origin"));
            }
        }
        return;
    }
    if is_pattern_local(w, d) {
        // A pack that is neither a parameter nor a template parameter (a
        // structured binding pack of the pattern): no rule names it.
        s.uv(REF_NONE).indeterminate(Cause::Unaccounted("TemplateTables/size_of_pack_origin"));
        return;
    }
    w.write_ref(s, d);
}

/// The value of a `TemplateParamObject` (`TemplateTables`
/// `param_object_values`: `value?`), which is its unit's whole stream
/// after its `DeclNode` rows.
pub(crate) fn param_object(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let v = w.ast.templates.param_object_value(d);
    s.opt(v.is_some());
    if let Some(v) = v {
        crate::value::value(w, s, v);
    }
}

/// The `in` rows of `TemplateTables` whose map is keyed by `DeclId`
/// (§9.5), for `d`, in table order and each in its empty form when the
/// map has no entry: `defaults` (the default template argument of a
/// parameter, its own or the one `inherited_defaults` names, in canonical
/// form), `trailing_requires`, `ttp_owner`, `member_like_friend`,
/// `instantiated_from`.
pub(crate) fn decl_maps(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    unkept_args(w, s, d);
    let ast = w.ast;
    let templates = &ast.templates;
    // defaults: enum ArgView?
    let default = default_of(w, d);
    s.opt(default.is_some());
    if let Some(a) = default {
        match (a.view(), ast.types.canonical_arg(a).view()) {
            // A default written as an expression is the declaration's own:
            // walked in full (§7), as a default function argument is.
            (ArgView::Expr { expr, profile: _ }, _) => {
                s.tag(arg_view::EXPR);
                crate::expr::child(w, s, expr);
            }
            (_, ArgView::Expr { expr, profile: _ }) => {
                s.tag(arg_view::PROFILE);
                s.absorb(w.lost_sugar_arg(a));
                crate::expr_dep::profile_expr(w, s, expr);
            }
            (
                _,
                v @ (ArgView::Null
                | ArgView::Type(_)
                | ArgView::Value { .. }
                | ArgView::Template(_)
                | ArgView::TemplateExpansion { .. }
                | ArgView::Profile(_)
                | ArgView::Pack(_)),
            ) => {
                // The canonical form's bytes; the left-out facts of the
                // default as written (digest-kinds §4.4 "Spellings"), plus any
                // lost sugar Kiln's `canonical_arg` dropped (WP-106).
                s.absorb(w.lost_sugar_arg(a));
                let unit = w.unit_level();
                let left_out = w.left_out;
                w.spelling_off += 1;
                w.write_arg(s, v);
                w.spelling_off -= 1;
                if unit {
                    let marked = w.left_out != left_out;
                    crate::own_spelling::left_out_of_arg(w, s, a, marked);
                }
            }
        }
    }
    // trailing_requires: child?
    let requires = templates.trailing_requires.get(d).copied();
    s.opt(requires.is_some());
    if let Some(r) = requires {
        crate::expr::requires_clause(w, s, r);
    }
    // ttp_owner: ref (a pattern: its template's `Ref`).
    let owner = templates.ttp_owner.get(d).copied();
    write_pattern_ref_opt(w, s, owner);
    // member_like_friend: ref. Kiln's mangler looks the declaration up,
    // then its first declaration (`member_like_friend_class`).
    let friend_of = templates
        .member_like_friend
        .get(d)
        .or_else(|| templates.member_like_friend.get(ast.first(d)))
        .copied();
    w.write_ref_opt(s, friend_of);
    // instantiated_from: ref (a pattern); absent when an instantiation
    // set it on a written declaration (WP-032 rule 1).
    let from = templates
        .instantiated_from_map(d)
        .filter(|&p| !crate::units::instantiated_friend_link(w, d, p));
    write_pattern_ref_opt(w, s, from);
}

/// The cause of a declaration whose arguments as written Kiln may not
/// keep, where they hold a qualifier its `typeof_unqual` does not strip
/// (WP-106 fix round 3, MF2; `spec/landed/digest/WP-106.md` "Fix round
/// 3").
pub(crate) const UNKEPT_ARGS: Cause = Cause::Unaccounted("SpecInfo/args-unkept");

/// Fails closed where the lost-sugar scan cannot see what was written
/// (MF2): Kiln K1 reads `__typeof_unqual__(_Atomic int)` as `_Atomic int`
/// (clang: `int`), and keeps no written form of
/// - a later declaration's arguments of a class explicit specialisation
///   or instantiation (`args_as_written` holds the first's, and the
///   declarations share one `DeclId`, K4);
/// - the qualifier of a declarator that names a member of a
///   specialisation (`template <> int X<...>::s = 5;`, an out-of-line
///   definition, K5);
/// - the written arguments of a friend naming a specialisation or a
///   member of one (`own_spelling::FRIEND_NAME`);
/// - the written parameter types of a function template's explicit
///   instantiation whose arguments are deduced;
/// - the arguments, as written at their use, of an implicit
///   instantiation, whose members are units of their own.
///
/// So declaration `d` is `UNKEPT_ARGS` when it is, or is declared in, a
/// specialisation of any kind (explicit, implicit or partial; of a class,
/// function or variable template) whose canonical arguments hold
/// `_Atomic` or an address space (`args_hold_ext_quals`, which K1 keeps
/// in the canonical type); a friend `d` when the declaration or class it
/// befriends is. This refuses such declarations written without the
/// sugar too.
///
/// K1 can also hide in an argument's value or a folded type
/// (`X<__is_same(__typeof_unqual__(_Atomic int), int)>`, whose canonical
/// `false` holds no `_Atomic`; `X<int[1 + __is_same(..)]>`), and nothing
/// shows a later declaration of a class specialisation (K4). So, whenever
/// the type arena holds a `__typeof_unqual__` the scan does not prove
/// harmless and an `_Atomic` or address space
/// ([`Walk::holds_unqual_typeof`]), `d` is `UNKEPT_ARGS` when it is, or
/// is declared in, any specialisation, whatever its arguments.
fn unkept_args(w: &Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    let any = w.holds_unqual_typeof();
    let held = if ast.decls.get(d).kind() == DeclKind::Friend {
        // The befriended declaration or class named through a qualifier
        // or with arguments Kiln resolved and did not keep (K5,
        // `own_spelling::FRIEND_NAME`).
        match slip_kiln::written::friend_target(ast, d) {
            FriendTarget::Decl(x) => within_held_spec(w, Some(x), any),
            FriendTarget::Type { ty, owned_tag: _ } => {
                any && ast.types.canonical_kind(ty)
                    == slip_kiln::kiln::ast::types::TypeKind::Function
                    || type_holds_ext_quals(ast, ty, any)
            }
        }
    } else {
        within_held_spec(w, Some(d), any)
    };
    if held {
        s.absorb(Some(UNKEPT_ARGS));
    }
}

/// Whether declaration `c` or a context enclosing it is a specialisation
/// (explicit, implicit or partial) whose canonical arguments hold
/// `_Atomic` or an address space ([`args_hold_ext_quals`], memoised in
/// the walk), or, with `any`, is a specialisation at all; `true` past
/// [`GOVERNING_LIMIT`] contexts (fail closed).
fn within_held_spec(w: &Walk<'_>, mut c: Option<DeclId>, any: bool) -> bool {
    use slip_kiln::kiln::ast::RawId;

    let ast = w.ast;
    for _ in 0..GOVERNING_LIMIT {
        let Some(x) = c else { return false };
        let args = match ast.templ_link(x).get() {
            Some((TemplLinkKind::Specialization, _)) => ast.spec_info(x).map(|(_, i)| i.args),
            Some((TemplLinkKind::PartialSpecialization, i)) => {
                ast.templates.partial(i).map(|p| p.canonical)
            }
            Some((TemplLinkKind::Pattern | TemplLinkKind::MemberOfSpecialization, _)) | None => {
                None
            }
        };
        if let Some(l) = args {
            if any {
                return true;
            }
            let held = *w
                .ext_quals
                .borrow_mut()
                .entry(l.raw())
                .or_insert_with(|| args_hold_ext_quals(ast, l));
            if held {
                return true;
            }
        }
        c = ast.decls.get(x).ctx();
    }
    true
}

/// [`args_hold_ext_quals`] of type `q`; with `any`, whether it names a
/// class specialisation anywhere.
fn type_holds_ext_quals(
    ast: &slip_kiln::kiln::ast::Ast,
    q: slip_kiln::kiln::ast::QualType,
    any: bool,
) -> bool {
    ext_quals_in(ast, ExtItem::Ty(q), any)
}

/// Whether the canonical form of argument list `l` holds `_Atomic` or an
/// extended (address-space) qualifier anywhere: in a type argument, the
/// type of a value argument, a pack, and the arguments of a class
/// specialisation a type names. `true` past [`SUGAR_STEPS`] (fail
/// closed).
pub(crate) fn args_hold_ext_quals(
    ast: &slip_kiln::kiln::ast::Ast,
    l: slip_kiln::kiln::ast::ArgListId,
) -> bool {
    ext_quals_in(ast, ExtItem::Args(l), false)
}

/// What [`ext_quals_in`] reads.
enum ExtItem {
    Ty(slip_kiln::kiln::ast::QualType),
    Args(slip_kiln::kiln::ast::ArgListId),
}

/// The walk of [`args_hold_ext_quals`] from `root`. A class or enumeration
/// is read with the arguments of every specialisation enclosing it
/// (`X<_Atomic int>::In`). With `any`, `true` at any class specialisation
/// too.
#[allow(clippy::too_many_lines, reason = "exhaustive canonical TypeView walk")]
fn ext_quals_in(ast: &slip_kiln::kiln::ast::Ast, root: ExtItem, any: bool) -> bool {
    use ExtItem as Item;
    use slip_kiln::kiln::ast::types::{FuncProto, TypeView};

    let types = &ast.types;
    let mut seen = std::collections::HashSet::new();
    let mut stack = vec![root];
    let mut steps = 0usize;
    while let Some(item) = stack.pop() {
        steps += 1;
        if steps > SUGAR_STEPS {
            return true;
        }
        match item {
            Item::Args(l) => {
                for a in types.args(types.canonical_args(l)) {
                    match a.view() {
                        ArgView::Type(q) | ArgView::Value { ty: q, value: _ } => {
                            stack.push(Item::Ty(q));
                        }
                        ArgView::Pack(p) => stack.push(Item::Args(p)),
                        ArgView::Null
                        | ArgView::Template(_)
                        | ArgView::TemplateExpansion { name: _, num_expansions: _ }
                        | ArgView::Expr { expr: _, profile: _ }
                        | ArgView::Profile(_) => {}
                    }
                }
            }
            Item::Ty(q) => {
                let c = types.canonical(q);
                if !seen.insert(c.to_raw()) {
                    continue;
                }
                match types.view(c.ty()) {
                    TypeView::Atomic(_)
                    | TypeView::ExtQual { base: _, word: _ }
                    | TypeView::DependentAddrSpace { pointee: _, space: _ } => return true,
                    TypeView::Pointer(t)
                    | TypeView::LValueRef(t)
                    | TypeView::RValueRef(t)
                    | TypeView::IncompleteArray(t)
                    | TypeView::Complex(t)
                    | TypeView::Paren(t)
                    | TypeView::Vector { elem: t, count: _, kind: _ }
                    | TypeView::DependentVector { elem: t, size: _, kind: _ }
                    | TypeView::VariableArray { elem: t, size: _ }
                    | TypeView::DependentSizedArray { elem: t, size: _ }
                    | TypeView::PackExpansion { pattern: t, num_expansions: _ }
                    | TypeView::ConstantArray(slip_kiln::kiln::ast::types::ConstArray {
                        elem: t,
                        size: _,
                        size_expr: _,
                    }) => stack.push(Item::Ty(t)),
                    TypeView::QualifiedArray { quals: _, base } => {
                        stack.push(Item::Ty(slip_kiln::kiln::ast::QualType::unqual(base)));
                    }
                    TypeView::MemberPointer { pointee, class } => {
                        stack.push(Item::Ty(pointee));
                        stack.push(Item::Ty(slip_kiln::kiln::ast::QualType::unqual(class)));
                    }
                    TypeView::Function(p) => {
                        stack.push(Item::Ty(FuncProto::ret(&p)));
                        for &pt in types.params(&p) {
                            stack.push(Item::Ty(pt));
                        }
                    }
                    TypeView::Record(r) | TypeView::Enum(r) => {
                        let mut c = Some(r);
                        for _ in 0..GOVERNING_LIMIT {
                            let Some(x) = c else { break };
                            if let Some((_, i)) = ast.spec_info(x) {
                                if any {
                                    return true;
                                }
                                stack.push(Item::Args(i.args));
                            }
                            c = ast.decls.get(x).ctx();
                        }
                        if c.is_some() {
                            return true;
                        }
                    }
                    TypeView::TemplateSpecialization { name: _, args, underlying: _, alias: _ }
                    | TypeView::DependentTemplateSpecialization {
                        keyword: _,
                        nns: _,
                        name: _,
                        args,
                    } => stack.push(Item::Args(args)),
                    TypeView::Invalid
                    | TypeView::Builtin(_)
                    | TypeView::BitInt { signed: _, width: _ }
                    | TypeView::DependentBitInt { signed: _, width: _ }
                    | TypeView::Typedef { decl: _, underlying: _ }
                    | TypeView::Using { shadow: _, underlying: _ }
                    | TypeView::Elaborated { keyword: _, nns: _, named: _ }
                    | TypeView::SubstTemplateTypeParm {
                        replacement: _,
                        associated: _,
                        index: _,
                        pack_index: _,
                    }
                    | TypeView::SubstTemplateTypeParmPack { associated: _, index: _, pack: _ }
                    | TypeView::TemplateTypeParm(_)
                    | TypeView::CanonTemplateTypeParm { depth: _, index: _, pack: _ }
                    | TypeView::UnresolvedUsing(_)
                    | TypeView::DependentName { keyword: _, nns: _, name: _ }
                    | TypeView::InjectedClassName { pattern: _, injected: _ }
                    | TypeView::DeducedTemplateSpecialization { name: _, deduced: _ }
                    | TypeView::PackIndexing { pattern: _, index: _, selected: _ }
                    | TypeView::Decltype { expr: _, underlying: _ }
                    | TypeView::DependentDecltype(_)
                    | TypeView::TypeOf { operand: _, underlying: _, unqual: _ }
                    | TypeView::UnaryTransform { kind: _, base: _, result: _ }
                    | TypeView::Auto { keyword: _, deduced: _, concept: _, args: _, pack: _ }
                    | TypeView::Attributed { kind: _, modified: _, equivalent: _ }
                    | TypeView::Decayed { original: _, adjusted: _ }
                    | TypeView::Splice { operand: _, designated: _ } => {}
                }
            }
        }
    }
    false
}

/// The bound of [`args_hold_ext_quals`]'s walk: more than any source
/// writes.
const SUGAR_STEPS: usize = 1 << 16;

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::ast::DeclId;
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_model::keys::RuleTable;

    use crate::Input;
    use crate::stream::Stream;
    use crate::walk::Walk;

    /// The `param_object` stream of every template parameter object of
    /// `src`, in arena order, with whether Kiln holds its value.
    fn param_objects(src: &str) -> Vec<(bool, Vec<u8>)> {
        let files = [("main.cpp", src)];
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
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
                let mut w = Walk::new(&input, &rules);
                let objects: Vec<DeclId> = p
                    .ast
                    .decls
                    .ids()
                    .filter(|&d| p.ast.decls.get(d).kind() == DeclKind::TemplateParamObject)
                    .collect();
                objects
                    .into_iter()
                    .map(|d| {
                        let held = p.ast.templates.param_object_value(d).is_some();
                        let mut s = Stream::new();
                        super::param_object(&mut w, &mut s, d);
                        assert_eq!(s.cause(), None, "a plain class constant is determinate");
                        (held, s.as_bytes().to_vec())
                    })
                    .collect()
            },
        )
        .expect("the snippet parses")
    }

    /// digest-kinds §5.3 (`TemplateParamObject` stores 0 in `data`; its
    /// value is read with `TemplateTables::param_object_value`, §9): the
    /// row is `opt` then the value. Kiln makes one object per value, so
    /// two arguments that differ in one member are two objects whose
    /// streams differ, and the same value written twice is one object.
    #[test]
    fn param_object_writes_the_value() {
        let objects = param_objects(
            "struct V { int a, b; };\ntemplate <V> struct N {};\n\
             N<V{1, 2}> x;\nN<V{1, 3}> y;\nN<V{1, 2}> z;\n",
        );
        assert_eq!(objects.len(), 2, "one object per value: {objects:?}");
        let mut present = Stream::new();
        present.opt(true);
        for (held, bytes) in &objects {
            assert!(held, "Kiln holds the value of a used object");
            assert!(bytes.starts_with(present.as_bytes()), "the option is present: {bytes:?}");
            assert!(bytes.len() > present.as_bytes().len(), "the value follows the option");
        }
        assert_ne!(objects[0].1, objects[1].1, "the objects differ in `b`");
    }
}
