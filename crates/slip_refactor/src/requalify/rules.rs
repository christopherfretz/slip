//! Rule evaluation for ordinary lookup (R1, R2(0), R2(a)–(d), R3, R4, R7, R8,
//! R12), argument-dependent lookup (operators, ADL-only and `both` calls),
//! using-directives, using-declarations and namespace aliases, and the
//! dependent interim (R9 `refuse(dependent)`).
//!
//! Structure (WP-195 fix round 2, ruling 0: no silent path). Every row is
//! first given a [`Verdict`] by the rules (keep, a spelling it needs, or a
//! refusal with the pins that cure it); [`place`] then decides where that
//! verdict lands (R1 read-only, R8/R12 tiers) before any spelling is built
//! (ruling 4: R12 before R3/R4). No rule returns "not applicable" or "skip":
//! a row the rules cannot judge is refused, with the pins that cure it or
//! `pin none` and a named reason.

use std::collections::{BTreeMap, HashSet};

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::names::{DeclNameView, OverloadedOperator};
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::ast::written_refs::{
    FOUND_ADL, QualLink, REF_MEMBER, REF_REVERSED, REF_REWRITTEN, RefQualifier, SPEC_BUILTIN,
    WrittenRefId,
};
use slip_kiln::kiln::source::Span;
use slip_kiln::written::{Lookup, Role};
use slip_model::Digest;
use slip_model::edits::{Piece, Reason, tiers};
use slip_model::migrate::BasisPartLoader;

use super::context::{
    CtxInfo, EntityInfo, NsQualChain, NsSegment, UnitContext, canonical_visible_names,
    visible_names,
};
use super::tiers::{
    WholeNamePlacement, classify_whole_name, existing_range_bytes, keep_vote_site,
    macro_body_qualifier_keeps, name_token_keep, refusal_anchor, whole_name_span,
    written_unqual_bytes,
};
use super::{
    AliasSource, CaptureSource, CaptureStatus, Decision, DependentRefInput, DirectiveDecision,
    DirectiveSource, KeepSite, Refusal, Replacement, ResolvedRefInput, cause,
};

/// A pin or subject: a unit key and its display name (`09` §11.2–§11.3).
type Pin = (Digest, String);

/// A spelling R3 or R4 builds for a reading that needs an edit, or that a
/// keeping reading accepts (SF-B2).
#[derive(Clone, Debug)]
enum Spelling {
    /// R3: respell the qualifier by `expected_path` (the path of the scope
    /// the name is found in post-image), from `cinfo`.
    R3 { expected_path: Vec<Vec<u8>>, cinfo: CtxInfo, key: Option<Digest> },
    /// R4: from the root, by `full_path`.
    R4 { full_path: Vec<Vec<u8>>, key: Option<Digest> },
    /// WA-C1: the written spelling from the root (`::` and the written
    /// components `path`, then the name), for a captured target whose first
    /// identifier names a child of the global namespace.
    FromRoot { path: Vec<Vec<u8>>, key: Option<Digest> },
}

impl Spelling {
    fn key(&self) -> Option<Digest> {
        match self {
            Spelling::R3 { key, .. }
            | Spelling::R4 { key, .. }
            | Spelling::FromRoot { key, .. } => *key,
        }
    }
}

/// What the rules decide for one reading before placement.
#[derive(Debug)]
enum Verdict {
    /// The name means the same post-image as written.
    Keep {
        /// Cast the primary vote. `false` only where no reading ever
        /// replaces these bytes (an operator token or ud-suffix) or where a
        /// nested name votes for them (SF7: a conversion-function name).
        vote: bool,
        /// The spelling this reading accepts if another reading of the same
        /// bytes needs it (SF-B2); `None` when no other reading can.
        accept: Option<Spelling>,
    },
    /// Needs this whole-name spelling; `pins` are the movers whose staying
    /// cures the edit (`09` §11.3).
    Edit { spelling: Spelling, pins: Vec<Pin> },
    /// No respelling here cures it. `pins` cure it, or are empty (`pin none`)
    /// when only the action `reason` names cures it; `subjects` are recorded
    /// when there are no pins.
    Refuse { reason: Reason, pins: Vec<Pin>, subjects: Vec<Pin>, cause: Option<&'static str> },
}

/// One reading of a written name: what placement needs.
struct Reading {
    qual: NsQualChain,
    name: Span,
    whole_span: Span,
    /// R1: read-only file, or a per-inclusion read-only reading.
    ro: bool,
    /// Canonical path of the file the name is written in (owned readings).
    file_path: Option<Vec<u8>>,
}

fn keep(vote: bool) -> Verdict {
    Verdict::Keep { vote, accept: None }
}

fn refuse(reason: Reason, pins: Vec<Pin>, subjects: Vec<Pin>) -> Verdict {
    Verdict::Refuse { reason, pins, subjects, cause: None }
}

/// A refusal with a named cause (WP-195 fix round 3: where Slip cannot
/// see, it refuses loudly, naming the Kiln query that would decide it).
fn refuse_because(
    reason: Reason,
    pins: Vec<Pin>,
    subjects: Vec<Pin>,
    cause: &'static str,
) -> Verdict {
    Verdict::Refuse { reason, pins, subjects, cause: Some(cause) }
}

fn reading<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    id: WrittenRefId,
    name: Span,
) -> Reading {
    let qual = ctx.ns_qualifier_chain(id);
    let whole_span = whole_name_span(ctx, &qual, name);
    let ro = ctx.is_read_only_loc(whole_span.lo);
    let file_path = if ro { None } else { site_file_path_of(ctx, whole_span.lo) };
    Reading { qual, name, whole_span, ro, file_path }
}

/// Evaluates one resolved written reference of any role.
pub(crate) fn eval_resolved<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    capture: &mut dyn CaptureSource,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    input: &ResolvedRefInput,
) -> Result<Decision, String> {
    // Pure namespace / namespace-alias `Role::Nns` entries are qualifier
    // components decided with the reference they qualify (R3, R12); the
    // writer checks that reference was decided (ruling 0). Non-namespace
    // `Role::Nns` entries (classes, enums, templates, typedefs: `legacy::C` in
    // `legacy::C::f()`) are references in their own right.
    if input.role == Role::Nns
        && matches!(
            ctx.ast().decls.get(input.referent).kind(),
            DeclKind::Namespace | DeclKind::NamespaceAlias
        )
    {
        return Ok(Decision::Component);
    }
    let rd = reading(ctx, input.id, input.name);
    // N-D2 guard (fix round 4): a stayer whose block moves is renamed with
    // it until WP-194's wraps have a CLI caller.
    let mut held = vec![input.referent];
    held.extend(unit_holder(ctx, input.enclosing));
    if let Some(v) = stay_in_moving_block(ctx, &held)? {
        return place(ctx, capture, directives, aliases, &rd, v);
    }
    // R5 capture is a property of identifiers: an operator token or a
    // ud-suffix has none to capture, and a local, member, injected or
    // built-in lookup keeps without the test (R2(0), R2(d)).
    let ns_target = matches!(input.role, Role::UsingDirective | Role::NamespaceAlias);
    let no_capture_test = rd.ro
        || matches!(input.role, Role::Operator | Role::UdSuffix)
        || (!ns_target
            && (input.found_in.is_local()
                || matches!(input.how, Lookup::Member | Lookup::Injected | Lookup::Builtin)));
    let known = if no_capture_test {
        Some(false)
    } else {
        check_first_identifier(ctx, capture, &rd.qual, rd.name, rd.file_path.as_deref())?
    };
    let mut by_role =
        |ctx: &mut UnitContext<'_, '_, '_, '_, L>, first_captured: bool| match input.role {
            Role::UsingDirective | Role::NamespaceAlias => {
                verdict_ns_target(ctx, directives, aliases, input, &rd, first_captured)
            }
            Role::Operator | Role::UdSuffix => {
                verdict_operator(ctx, directives, aliases, input, &rd, first_captured)
            }
            _ => verdict_name(ctx, directives, aliases, input, &rd, first_captured),
        };
    let verdict = if let Some(first_captured) = known {
        by_role(ctx, first_captured)?
    } else {
        // SF-C3: no identifier to ask about is never free.
        let v_free = by_role(ctx, false)?;
        let v_capt = by_role(ctx, true)?;
        let ent = ctx.entity_info(input.referent)?;
        unknown_capture_verdict(ctx, &rd, v_free, &v_capt, unit_singleton(&ent))
    };
    place(ctx, capture, directives, aliases, &rd, verdict)
}

/// The refusal of row `id` when it reached no decision (ruling 0, SF-C1):
/// at the row's anchor, `pin none`, the context's unit as subject, cause
/// [`cause::INTERNAL_DEFAULT_REACHED`].
pub(crate) fn refuse_unreached<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    id: WrittenRefId,
) -> Decision {
    let e = *ctx.ast().written_refs.get(id);
    let rd = reading(ctx, id, e.range);
    let subjects = ctx.ctx_info(e.enclosing).map(|c| ctx_movers_or_unit(&c)).unwrap_or_default();
    let (file, lo, hi, tier, macro_site) = refusal_anchor(ctx, rd.whole_span, tiers::T0);
    Decision::Refuse(Refusal {
        file,
        lo,
        hi,
        reason: Reason::UnsupportedRole,
        subjects,
        pins: Vec::new(),
        tier,
        macro_site,
        cause: Some(cause::INTERNAL_DEFAULT_REACHED),
    })
}

/// Names of every role but operators, ud-suffixes, directives and aliases:
/// R2(0), R2(d), ADL, then R2(a)/R3 or R2(b)/R2(c)/using-shadow/R4.
fn verdict_name<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    input: &ResolvedRefInput,
    rd: &Reading,
    first_captured: bool,
) -> Result<Verdict, String> {
    // WA-C4: a namespace-scope using-declaration is a unit; its stay must be
    // honoured by its block, or refused.
    if input.role == Role::UsingDecl
        && let Some(u) = input.enclosing
        && ctx.ast().decls.get(u).kind() == DeclKind::Using
        && let Some(v) = stay_not_honoured(ctx, u, rd)?
    {
        return Ok(v);
    }
    // R2(0): local scope first, no capture or side test (`09` §6.2 R2(0)).
    // R2(d): member, injected-class-name and builtin lookups.
    // SF7: a conversion-function name (`operator T`) spans its nested type
    // `T`, which has its own row and votes for those bytes.
    if input.found_in.is_local()
        || matches!(input.how, Lookup::Member | Lookup::Injected | Lookup::Builtin)
    {
        let is_conv = ctx.ast().decls.get(input.referent).kind() == DeclKind::CXXConversion;
        return Ok(keep(!is_conv));
    }
    let ent = ctx.entity_info(input.referent)?;
    let cinfo = if input.role == Role::UsingDecl {
        using_decl_ctx(ctx, input.enclosing)?
    } else {
        ctx.ctx_info(input.enclosing)?
    };
    // ADL-only calls: does ADL still reach the callee post-image (ruling 9)?
    if input.how == Lookup::Adl {
        return verdict_adl_only(ctx, input, rd, &ent, &cinfo, true, first_captured);
    }
    let qualified = !rd.qual.components.is_empty() || rd.qual.global;
    if qualified {
        verdict_qualified(ctx, directives, aliases, input, rd, &ent, &cinfo, first_captured)
    } else {
        verdict_unqualified(ctx, directives, input, rd, &ent, &cinfo, first_captured, true)
    }
}

/// The context of a using-declaration's own row: a namespace-scope
/// using-declaration is a unit (WP-193 FR4 SF-D1) and goes where its unit
/// goes; a block-scope one goes with what holds it.
fn using_decl_ctx<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    enclosing: Option<DeclId>,
) -> Result<CtxInfo, String> {
    let Some(u) = enclosing else { return ctx.ctx_info(None) };
    let ast = ctx.ast();
    if ast.decls.get(u).kind() != DeclKind::Using {
        return ctx.ctx_info(enclosing);
    }
    let parent = ast.decls.get(u).ctx();
    let parent_is_ns = parent.is_none_or(|p| {
        matches!(ast.decls.get(p).kind(), DeclKind::Namespace | DeclKind::TranslationUnit)
    });
    if !parent_is_ns {
        return ctx.ctx_info(parent);
    }
    let ent = ctx.entity_info(u)?;
    Ok(CtxInfo {
        unit_key: ent.unit_key,
        unit_display: ent.unit_display,
        moves: ent.moves,
        pre_ns: ent.pre_ns,
        post_ns: ent.home_ns,
    })
}

/// Qualified names: R2(a) and R3, and the using-declaration rules (WB3).
#[allow(clippy::too_many_arguments)]
fn verdict_qualified<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    input: &ResolvedRefInput,
    rd: &Reading,
    ent: &EntityInfo,
    cinfo: &CtxInfo,
    first_captured: bool,
) -> Result<Verdict, String> {
    let written_inline = ctx.written_inline_ns(&rd.qual);
    // WB7 (ruling 5): a name found through a namespace-scope
    // using-declaration is found in the using-declaration's scope, not in
    // `home(E)`: R2(a) compares the written qualifier with that scope, and R3
    // respells toward it (the using-declaration's own row judges its target).
    let shadow_unit = match input.using_shadow.and_then(|s| s.using_decl) {
        Some(u) if decl_at_namespace_scope(ctx, u) => Some(ctx.entity_info(u)?),
        _ => None,
    };
    let scope = shadow_unit.as_ref().unwrap_or(ent);
    let expected_path = visible_names(&scope.home_ns, Some(&written_inline));
    let scope_under_from = scope.under_from;
    // Ruling 5: a reference that touches nothing under `from` (its entity,
    // its scope, its context and every component of its qualifier stay
    // where they are) is never respelled, unless its first identifier is
    // captured: a mover arriving on the unchanged chain (R11, `c21`: code in
    // a resident `acme` naming `other2::f` while `legacy::other2` arrives)
    // or a new directive (U1) changes what it finds. Capture is per file, so
    // this over-qualifies (`::other2::f`) and never under-qualifies.
    if !first_captured
        && !ent.under_from
        && !scope_under_from
        && !cinfo.moves
        && !qualifier_touches_from(ctx, &rd.qual)
    {
        return Ok(Verdict::Keep { vote: true, accept: None });
    }
    // MF-C2 (WP-195 fix round 3): the written qualifier names a namespace
    // other than `E`'s and neither a recorded shadow nor a using-directive
    // explains it, so `E` was reached through a using-declaration Kiln
    // recorded no shadow for. Which scope R2(a) compares with is then not
    // known: refused, never guessed (Kiln records the shadow, WP-3719).
    if shadow_unit.is_none()
        && input.using_directive.is_none()
        && qualifier_names_other_namespace(ctx, &rd.qual, ent)
    {
        return Ok(missing_shadow_verdict(ctx, &rd.qual, ent, cinfo));
    }
    let accept = scope_under_from.then(|| Spelling::R3 {
        expected_path: expected_path.clone(),
        cinfo: cinfo.clone(),
        key: ent.origin_key,
    });

    // R2(a): first identifier not captured AND every namespace component of
    // the qualifier still names the namespace on the expected path.
    if !first_captured
        && qual_matches_post_image(
            ctx,
            directives,
            aliases,
            &rd.qual,
            input.using_directive,
            ent,
            cinfo,
            &expected_path,
        )?
    {
        return Ok(Verdict::Keep { vote: true, accept });
    }

    let pins = if first_captured { Vec::new() } else { ordinary_pin_set(scope, cinfo, true) };

    if input.role == Role::UsingDecl {
        // WB3 (ruling 1): a using-declaration snapshots the declarations its
        // name finds at that point. It refuses (a) when its targets no longer
        // share one scope, and (b) when that scope's post-image path is a
        // namespace something else already declares (a merge: the snapshot
        // gains its declarations). A written qualifier that now reaches such
        // a namespace (b12: `using sub::y;` in a moving class, `acme::sub`
        // declared by a dependency) fails R2(a) above and R3 respells it to
        // the namespace it named, whose snapshot is unchanged.
        if let Some(v) = using_decl_split_or_merge(ctx, input.enclosing, ent, cinfo)? {
            return Ok(v);
        }
    }

    // R3: respell the qualifier by the expected path.
    Ok(Verdict::Edit {
        spelling: Spelling::R3 { expected_path, cinfo: cinfo.clone(), key: ent.origin_key },
        pins,
    })
}

/// Whether the last component of `qual` names (pre-image) a namespace
/// other than `E`'s (canonical paths: inline and unnamed namespaces are
/// their parent's).
fn qualifier_names_other_namespace<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    qual: &NsQualChain,
    ent: &EntityInfo,
) -> bool {
    let Some(qn) = qualifier_namespace(ctx, qual) else { return false };
    let qsegs = ctx.namespace_segments(qn);
    canonical_visible_names(&qsegs) != canonical_visible_names(&ent.pre_ns)
}

/// The refusal of a qualified name found through a using-declaration Kiln
/// recorded no shadow for (MF-C2): staying the context cures it when
/// nothing else the name touches is under `from` (ruling 5 then keeps it);
/// otherwise `pin none`, the cause naming Kiln.
fn missing_shadow_verdict<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    qual: &NsQualChain,
    ent: &EntityInfo,
    cinfo: &CtxInfo,
) -> Verdict {
    let pins = if ent.under_from || qualifier_touches_from(ctx, qual) {
        Vec::new()
    } else {
        ctx_movers(cinfo)
    };
    let subjects = if pins.is_empty() { unit_singleton(ent) } else { Vec::new() };
    refuse_because(Reason::UnsupportedRole, pins, subjects, cause::KILN_MISSING_SHADOW)
}

/// The namespace the last component of `qual` names pre-image (an alias
/// resolved to its namespace); `None` without a component.
fn qualifier_namespace<L: BasisPartLoader>(
    ctx: &UnitContext<'_, '_, '_, '_, L>,
    qual: &NsQualChain,
) -> Option<DeclId> {
    let &last = qual.components.last()?;
    let e = ctx.ast().written_refs.get(last).entity?;
    let n = ctx.ast().resolve_alias(e);
    (ctx.ast().decls.get(n).kind() == DeclKind::Namespace).then_some(n)
}

/// Whether some namespace component of `qual` names (pre-image) a
/// namespace under `from`, or is not known.
fn qualifier_touches_from<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    qual: &NsQualChain,
) -> bool {
    for &q in &qual.components {
        let Some(e) = ctx.ast().written_refs.get(q).entity else { return true };
        let n = ctx.ast().resolve_alias(e);
        if ctx.ast().decls.get(n).kind() != DeclKind::Namespace {
            return true;
        }
        if ctx.ast().decls.get(e).kind() == DeclKind::NamespaceAlias {
            // An alias is a unit: it may move even when its target does not.
            return true;
        }
        let segs = ctx.namespace_segments(n);
        if super::context::segs_start_with(&segs, &ctx.rule.from) {
            return true;
        }
    }
    false
}

/// Ruling 1 (a)/(b) for a using-declaration's row: `None` when neither holds.
fn using_decl_split_or_merge<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    using: Option<DeclId>,
    ent: &EntityInfo,
    cinfo: &CtxInfo,
) -> Result<Option<Verdict>, String> {
    let targets: Vec<DeclId> = match using {
        Some(u) if ctx.ast().decls.get(u).kind() == DeclKind::Using => {
            let ast = ctx.ast();
            ast.using_shadows(u).filter_map(|s| ast.using_target(s)).collect()
        }
        _ => Vec::new(),
    };
    let home = canonical_visible_names(&ent.home_ns);
    let mut movers: BTreeMap<Digest, String> = BTreeMap::new();
    let mut split = false;
    for t in targets {
        let ti = ctx.entity_info(t)?;
        if ti.moves
            && let Some(k) = ti.unit_key
        {
            movers.entry(k).or_insert(ti.unit_display.clone());
        }
        if canonical_visible_names(&ti.home_ns) != home {
            split = true;
        }
    }
    if ent.moves
        && let Some(k) = ent.unit_key
    {
        movers.entry(k).or_insert(ent.unit_display.clone());
    }
    let merged = home != canonical_visible_names(&ent.pre_ns) && ctx.namespace_path_exists(&home);
    if split || merged {
        let pins: Vec<Pin> = movers.into_iter().collect();
        let subjects = if pins.is_empty() { ctx_movers(cinfo) } else { Vec::new() };
        return Ok(Some(refuse(Reason::UnsupportedRole, pins, subjects)));
    }
    Ok(None)
}

/// Unqualified names: R2(c), using-shadow, R2(b), `both` lookups, then R4.
#[allow(clippy::too_many_arguments)]
fn verdict_unqualified<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    directives: &mut dyn DirectiveSource,
    input: &ResolvedRefInput,
    rd: &Reading,
    ent: &EntityInfo,
    cinfo: &CtxInfo,
    first_captured: bool,
    respellable: bool,
) -> Result<Verdict, String> {
    let ctx_gain = if respellable {
        Gain::No
    } else {
        moved_ctx_lookup_gains(ctx, input.role, rd, cinfo, false)
    };
    if ctx_gain.any() {
        // An operator or ud-suffix has no capture test (R5 is about
        // identifiers): ordinary lookup from the moved context reaching a
        // namespace under `to` that already declares the operator could
        // find a better candidate. Staying the context (and the operator,
        // if it moves, so that lookup still finds it) cures it.
        let pins = ordinary_pin_set(ent, cinfo, false);
        let subjects = if pins.is_empty() { unit_singleton(ent) } else { Vec::new() };
        return Ok(Verdict::Refuse {
            reason: Reason::UnsupportedRole,
            pins,
            subjects,
            cause: ctx_gain.cause(),
        });
    }
    let accept = ent.under_from.then(|| Spelling::R4 {
        full_path: canonical_visible_names(&ent.home_ns),
        key: ent.origin_key,
    });
    if !first_captured && ordinary_unqualified_keeps(ctx, directives, input, ent, cinfo)? {
        return Ok(Verdict::Keep { vote: respellable, accept: accept.filter(|_| respellable) });
    }
    let pins = ordinary_pin_set(ent, cinfo, false);
    if input.how == Lookup::Both {
        // Ordinary lookup no longer finds `E` from `ctx(p)`. If ADL still
        // does, the call keeps (ruling 9); qualifying it (R4) would suppress
        // ADL (R6a), so otherwise it refuses, the movers among `{E, ctx(p)}`
        // curing it (`pin none` when captured: no pin cures R5).
        let mut both_cause = None;
        if !first_captured {
            let g = moved_ctx_lookup_gains(ctx, input.role, rd, cinfo, false);
            both_cause = g.cause();
            if g == Gain::No {
                match adl_reach_of_row(ctx, input.id, ent, input.referent, false)? {
                    Some(AdlReach::Finds) => {
                        return Ok(Verdict::Keep { vote: respellable, accept: None });
                    }
                    Some(AdlReach::Unanswerable(_)) => {
                        both_cause = Some(cause::KILN_NAMESPACE_LOOKUP);
                    }
                    _ => {}
                }
            }
        }
        let pins = if first_captured { Vec::new() } else { pins };
        let subjects = if pins.is_empty() { unit_singleton(ent) } else { Vec::new() };
        return Ok(Verdict::Refuse {
            reason: Reason::UnsupportedRole,
            pins,
            subjects,
            cause: both_cause,
        });
    }
    if !respellable {
        // Operator tokens and ud-suffixes have no qualified form.
        let pins = if first_captured { Vec::new() } else { pins };
        let subjects = if pins.is_empty() { unit_singleton(ent) } else { Vec::new() };
        return Ok(refuse(Reason::UnsupportedRole, pins, subjects));
    }
    // R4: always from the root, named non-inline namespaces only.
    Ok(Verdict::Edit {
        spelling: Spelling::R4 {
            full_path: canonical_visible_names(&ent.home_ns),
            key: ent.origin_key,
        },
        pins,
    })
}

/// R2(c), the using-shadow rule and R2(b) for an unqualified name.
fn ordinary_unqualified_keeps<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    directives: &mut dyn DirectiveSource,
    input: &ResolvedRefInput,
    ent: &EntityInfo,
    cinfo: &CtxInfo,
) -> Result<bool, String> {
    // R2(c): found through a written using-directive `U` (ignore implicit
    // directives synthesized for unnamed/inline namespaces, which move with
    // their enclosing namespace under R2(b)).
    if let Some(udir) = written_using_directive(ctx, input.using_directive) {
        return directive_reaches_entity(ctx, directives, udir, ent, cinfo);
    }
    if let Some(shadow) = input.using_shadow {
        // Found through a namespace-scope using-declaration (U2).
        return using_shadow_keeps(ctx, shadow.using_decl, ent, cinfo);
    }
    // R2(b): found in an enclosing namespace.
    Ok(r2b_keeps(ent, cinfo))
}

/// What Kiln's associated set says of the callee post-image.
#[derive(Debug)]
enum AdlReach {
    /// ADL post-image still searches the callee's post-image namespace.
    Finds,
    /// It does not; staying these movers cures it.
    Misses(Vec<Pin>),
    /// It may also find a declaration it did not (a moving associated
    /// entity brings a namespace a dependency declares the name in, or the
    /// name is captured): staying these movers cures it.
    Gains(Vec<Pin>),
    /// Kiln's set does not show it (an associated namespace under `from`
    /// that no associated class or enumeration explains).
    Unknown,
    /// A moving associated entity brings a namespace whose names the index
    /// cannot give (WA-C3, `kiln/namespace-lookup`): staying these movers
    /// cures it.
    Unanswerable(Vec<Pin>),
}

/// Whether ADL post-image still reaches `s`, from Kiln's associated set
/// (namespaces, classes, enumerations): never re-derived (no second ADL).
///
/// `captured`: the called name is captured in the file (a dependency
/// declares it under `to`). An associated class or enumeration that moves
/// then brings that namespace into the set, and ADL could find the
/// dependency's declaration too: not proved found, the movers pinned. The
/// same holds when that namespace already exists in this unit and declares
/// the callee's name (`s_decl`): whether the dependency's declaration is
/// viable is overload resolution's to say, and Slip runs none (a greedy
/// template wins, `planted-swap-template`).
fn adl_reach<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    namespaces: &[DeclId],
    classes_enums: &[DeclId],
    s: &EntityInfo,
    s_decl: DeclId,
    captured: bool,
) -> Result<AdlReach, String> {
    let mut s_name = String::new();
    ctx.ast().write_decl_name(s_decl, false, &mut s_name);
    let s_home = canonical_visible_names(&s.home_ns);
    let s_pre = canonical_visible_names(&s.pre_ns);
    let mut explained: Vec<Vec<Vec<u8>>> = Vec::new();
    let mut movers: BTreeMap<Digest, String> = BTreeMap::new();
    let mut gaining: BTreeMap<Digest, String> = BTreeMap::new();
    let mut unanswerable: BTreeMap<Digest, String> = BTreeMap::new();
    let mut finds = false;
    for &c in classes_enums {
        let ci = ctx.entity_info(c)?;
        let post = canonical_visible_names(&ci.home_ns);
        let pre = canonical_visible_names(&ci.pre_ns);
        if post == s_home {
            finds = true;
        }
        if ci.moves
            && let Some(k) = ci.unit_key
        {
            if pre == s_pre {
                movers.entry(k).or_insert(ci.unit_display.clone());
            }
            let declared_there = if post.starts_with(&ctx.rule.from) {
                Some(false)
            } else {
                ctx.namespace_declares(&post, s_name.as_bytes())
            };
            if captured || declared_there == Some(true) {
                gaining.entry(k).or_insert(ci.unit_display.clone());
            } else if declared_there.is_none() {
                unanswerable.entry(k).or_insert(ci.unit_display.clone());
            }
        }
        explained.push(pre);
    }
    if !gaining.is_empty() {
        if s.moves
            && let Some(k) = s.unit_key
        {
            gaining.entry(k).or_insert(s.unit_display.clone());
        }
        return Ok(AdlReach::Gains(gaining.into_iter().collect()));
    }
    if !unanswerable.is_empty() {
        if s.moves
            && let Some(k) = s.unit_key
        {
            unanswerable.entry(k).or_insert(s.unit_display.clone());
        }
        return Ok(AdlReach::Unanswerable(unanswerable.into_iter().collect()));
    }
    let mut unknown = false;
    for &n in namespaces {
        let path = if ctx.ast().decls.get(n).kind() == DeclKind::Namespace {
            let segs = ctx.namespace_segments(n);
            canonical_visible_names(&segs)
        } else {
            Vec::new()
        };
        if path.starts_with(&ctx.rule.from) {
            if !explained.contains(&path) {
                unknown = true;
            }
        } else if path == s_home {
            finds = true;
        }
    }
    if finds {
        return Ok(AdlReach::Finds);
    }
    if unknown {
        return Ok(AdlReach::Unknown);
    }
    if s.moves
        && let Some(k) = s.unit_key
    {
        movers.entry(k).or_insert(s.unit_display.clone());
    }
    Ok(AdlReach::Misses(movers.into_iter().collect()))
}

/// [`adl_reach`] over resolved row `id`'s set; `None` when Kiln recorded no
/// set for the row.
fn adl_reach_of_row<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    id: WrittenRefId,
    s: &EntityInfo,
    s_decl: DeclId,
    captured: bool,
) -> Result<Option<AdlReach>, String> {
    let Some((ns, ce)) = ctx.ast().written_refs.adl_set(id).map(|a| {
        let mut ce = a.classes().to_vec();
        ce.extend_from_slice(a.enums());
        (a.namespaces().to_vec(), ce)
    }) else {
        return Ok(None);
    };
    adl_reach(ctx, &ns, &ce, s, s_decl, captured).map(Some)
}

/// ADL-only calls and operators (`how=adl`): keep iff ADL post-image still
/// reaches the callee (SF-B1, ruling 9: never an unconditional refusal).
fn verdict_adl_only<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    input: &ResolvedRefInput,
    rd: &Reading,
    ent: &EntityInfo,
    cinfo: &CtxInfo,
    vote: bool,
    captured: bool,
) -> Result<Verdict, String> {
    let g = moved_ctx_lookup_gains(ctx, input.role, rd, cinfo, captured);
    if g.any() {
        // R6a: ordinary lookup from the moved context now finds a
        // declaration of the name (a non-function turns ADL off; a function
        // joins the set): staying the context cures it.
        let pins = ctx_movers(cinfo);
        let subjects = if pins.is_empty() { unit_singleton(ent) } else { Vec::new() };
        return Ok(Verdict::Refuse {
            reason: Reason::UnsupportedRole,
            pins,
            subjects,
            cause: g.cause(),
        });
    }
    match adl_reach_of_row(ctx, input.id, ent, input.referent, captured)? {
        Some(AdlReach::Finds) => Ok(keep(vote)),
        Some(AdlReach::Misses(pins) | AdlReach::Gains(pins)) => {
            let subjects = if pins.is_empty() { unit_singleton(ent) } else { Vec::new() };
            Ok(refuse(Reason::UnsupportedRole, pins, subjects))
        }
        Some(AdlReach::Unanswerable(pins)) => {
            let subjects = if pins.is_empty() { unit_singleton(ent) } else { Vec::new() };
            Ok(refuse_because(
                Reason::UnsupportedRole,
                pins,
                subjects,
                cause::KILN_NAMESPACE_LOOKUP,
            ))
        }
        Some(AdlReach::Unknown) | None => Ok(unknown_set_verdict(ent, cinfo, vote)),
    }
}

/// A lookup whose associated set Kiln does not give (K1, K3): kept when
/// neither the callee nor the context moves; otherwise refused, pinning
/// those that move (staying them keeps both lookups as they are).
fn unknown_set_verdict(ent: &EntityInfo, cinfo: &CtxInfo, vote: bool) -> Verdict {
    if !ent.moves && !cinfo.moves {
        return keep(vote);
    }
    let pins = ordinary_pin_set(ent, cinfo, false);
    let subjects = if pins.is_empty() { unit_singleton(ent) } else { Vec::new() };
    refuse(Reason::UnsupportedRole, pins, subjects)
}

/// Operator tokens and ud-suffixes (WB5, ruling 3): evaluated like calls,
/// from Kiln's `how` and associated set. Neither has a qualified spelling,
/// so one that needs an edit is refused with the pins that cure it.
fn verdict_operator<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    input: &ResolvedRefInput,
    rd: &Reading,
    first_captured: bool,
) -> Result<Verdict, String> {
    // P1-1 (WP-195 fix round 4): Kiln records a member operator as found in
    // its class (`found_in` local), so the local keep must not take it: a
    // member operator also had non-member candidates (K3).
    if (input.found_in.is_local() && input.how != Lookup::Member)
        || matches!(input.how, Lookup::Builtin | Lookup::Injected)
    {
        return Ok(keep(false));
    }
    let ent = ctx.entity_info(input.referent)?;
    let cinfo = ctx.ctx_info(input.enclosing)?;
    // A member operator other than `=`, `[]`, `()`, `->` or a surrogate
    // call: its non-member candidates are not recorded (K3), so it is kept
    // only where no gain check is consulted (WA-C2 below, for every
    // operator kind).
    let mut member_candidates_unknown = false;
    let verdict = match input.how {
        Lookup::Member => {
            // `=`, `[]`, `()`, `->` and a surrogate call have member
            // candidates only ([over.match.oper]/3.2): R2(d).
            member_candidates_unknown = !member_only_operator(ctx, input.referent);
            Ok(keep(false))
        }
        Lookup::Adl => verdict_adl_only(ctx, input, rd, &ent, &cinfo, false, first_captured),
        Lookup::Qualified => {
            let qv = verdict_qualified(
                ctx,
                directives,
                aliases,
                input,
                rd,
                &ent,
                &cinfo,
                first_captured,
            )?;
            Ok(match qv {
                Verdict::Keep { .. } => keep(false),
                Verdict::Edit { pins, .. } => {
                    let subjects = if pins.is_empty() { unit_singleton(&ent) } else { Vec::new() };
                    refuse(Reason::UnsupportedRole, pins, subjects)
                }
                v @ Verdict::Refuse { .. } => v,
            })
        }
        // `Unqualified` and `Both`: ordinary lookup (R2(c), shadow, R2(b)),
        // then ADL for `Both`.
        _ => verdict_unqualified(ctx, directives, input, rd, &ent, &cinfo, first_captured, false),
    }?;
    // WA-C2 (interim, until Kiln gives the operator names searched, Q2): a
    // comparison's candidate set holds rewritten and reversed candidates
    // (`!=` also finds `operator==`, `<` also `operator<=>`) whose names the
    // gain checks above do not ask about. Kept only when no gain check is
    // consulted at all.
    if input.role == Role::Operator && matches!(verdict, Verdict::Keep { .. }) {
        let flags = ctx.ast().written_refs.get(input.id).flags;
        if member_candidates_unknown || comparison_operator(ctx, Some(input.referent), flags) {
            let assoc = ctx.ast().written_refs.adl_set(input.id).map(|a| {
                let mut ce = a.classes().to_vec();
                ce.extend_from_slice(a.enums());
                ce
            });
            if let Some((mut pins, why)) = operator_gain_consulted(ctx, &cinfo, assoc.as_deref())? {
                // No associated set from Kiln (a member operator's row has
                // none): the check is consulted whatever stays, so no pin
                // cures it (`pin none`, `09` §11.3).
                let to = ctx.rule.to.clone();
                if assoc.is_none() && (to.len() > 1 || ctx.namespace_path_exists(&to)) {
                    pins.clear();
                } else {
                    pins.extend(ordinary_pin_set(&ent, &cinfo, false));
                }
                pins.sort();
                pins.dedup();
                let subjects = if pins.is_empty() { unit_singleton(&ent) } else { Vec::new() };
                return Ok(refuse_because(Reason::UnsupportedRole, pins, subjects, why));
            }
        }
    }
    Ok(verdict)
}

/// Whether an operator row's written operator has rewritten or reversed
/// candidates (`==`, `!=`, `<`, `>`, `<=`, `>=`, `<=>`), from Kiln's
/// records: a rewritten or reversed row, or a selected operator function
/// of one of those kinds. A conversion function or an unknown entity does
/// not say which operator was written: counted (fail closed).
fn comparison_operator<L: BasisPartLoader>(
    ctx: &UnitContext<'_, '_, '_, '_, L>,
    f: Option<DeclId>,
    flags: u8,
) -> bool {
    if flags & (REF_REWRITTEN | REF_REVERSED) != 0 {
        return true;
    }
    let Some(f) = f else { return true };
    let ast = ctx.ast();
    let node = ast.decls.get(f);
    if node.kind() == DeclKind::CXXConversion {
        return true;
    }
    match ast.names.view(node.name()) {
        DeclNameView::Operator(op) => matches!(
            op,
            OverloadedOperator::EqualEqual
                | OverloadedOperator::ExclaimEqual
                | OverloadedOperator::Less
                | OverloadedOperator::Greater
                | OverloadedOperator::LessEqual
                | OverloadedOperator::GreaterEqual
                | OverloadedOperator::Spaceship
        ),
        DeclNameView::Conversion(_) => true,
        _ => false,
    }
}

/// WA-C2: whether a gain check of an operator row asks about a namespace
/// that exists pre-image (something a dependency declares could join the
/// candidate set): the context moves into a namespace under `to` that
/// exists, or a moving associated class or enumeration (`assoc`) brings a
/// namespace that exists; with no associated set recorded, whenever `to`
/// exists. `Some` with the moving associated entities (pins) and the cause
/// when it does: [`cause::KILN_OPERATOR_CANDIDATES`], or
/// [`cause::KILN_NAMESPACE_LOOKUP`] when `to` has more than one component
/// and the check asks about anything at all (P1-3, fix round 4: it never
/// looks above `to`, at a new enclosing namespace such as `outer` in
/// `legacy => outer::acme`).
fn operator_gain_consulted<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    cinfo: &CtxInfo,
    assoc: Option<&[DeclId]>,
) -> Result<Option<(Vec<Pin>, &'static str)>, String> {
    let to = ctx.rule.to.clone();
    let multi_part_to = to.len() > 1;
    let mut consulted = false;
    // P1-3: whether the check asks about any namespace at all.
    let mut asks = false;
    if cinfo.moves {
        let path = canonical_visible_names(&cinfo.post_ns);
        if path.starts_with(&to) {
            asks = true;
            consulted = (to.len()..=path.len()).any(|n| ctx.namespace_path_exists(&path[..n]));
        }
    }
    let mut pins: BTreeMap<Digest, String> = BTreeMap::new();
    if let Some(list) = assoc {
        for &c in list {
            let ci = ctx.entity_info(c)?;
            if !ci.moves {
                continue;
            }
            if let Some(k) = ci.unit_key {
                pins.entry(k).or_insert(ci.unit_display.clone());
            }
            asks = true;
            if ctx.namespace_path_exists(&canonical_visible_names(&ci.home_ns)) {
                consulted = true;
            }
        }
    } else {
        asks = true;
        consulted = consulted || ctx.namespace_path_exists(&to);
    }
    let why = if multi_part_to && asks {
        consulted = true;
        cause::KILN_NAMESPACE_LOOKUP
    } else {
        cause::KILN_OPERATOR_CANDIDATES
    };
    if consulted {
        if let Some(k) = cinfo.unit_key
            && cinfo.moves
        {
            pins.entry(k).or_insert(cinfo.unit_display.clone());
        }
        return Ok(Some((pins.into_iter().collect(), why)));
    }
    Ok(None)
}

/// Whether member operator `f` is one of `=`, `[]`, `()`, `->` or a
/// conversion function (a surrogate call): member candidates only.
fn member_only_operator<L: BasisPartLoader>(
    ctx: &UnitContext<'_, '_, '_, '_, L>,
    f: DeclId,
) -> bool {
    let ast = ctx.ast();
    if ast.decls.get(f).kind() == DeclKind::CXXConversion {
        return true;
    }
    let mut s = String::new();
    ast.write_decl_name(f, false, &mut s);
    matches!(s.as_str(), "operator=" | "operator[]" | "operator()" | "operator->")
}

/// Using-directives and namespace aliases (WB3, ruling 1): the target is
/// evaluated as a reference. Its post-image resolution `R'` (from the
/// written spelling, through directives and aliases) is compared with the
/// namespace `P` it nominates pre-image.
fn verdict_ns_target<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    input: &ResolvedRefInput,
    rd: &Reading,
    first_captured: bool,
) -> Result<Verdict, String> {
    let target = ctx.ast().resolve_alias(input.referent);
    if ctx.ast().decls.get(target).kind() != DeclKind::Namespace {
        return Ok(refuse(Reason::NotPlain, Vec::new(), Vec::new()));
    }
    let segs = ctx.namespace_segments(target);
    let p = canonical_visible_names(&segs);
    let decl = holder_decl(ctx, input);
    // WA-C4: a namespace-scope alias is a unit; its stay must be honoured
    // by its block, or refused.
    if let Some(d) = decl
        && ctx.ast().decls.get(d).kind() == DeclKind::NamespaceAlias
        && let Some(v) = stay_not_honoured(ctx, d, rd)?
    {
        return Ok(v);
    }
    // WA-C1: the target's first identifier is captured (an arrival on the
    // unchanged chain, R11): neither the "nothing touched" keep nor the
    // post-image resolution below sees it.
    if first_captured {
        return captured_target_verdict(ctx, input, rd, target, &p);
    }
    let cinfo = match decl {
        Some(d) if ctx.ast().decls.get(d).kind() == DeclKind::NamespaceAlias => {
            using_alias_ctx(ctx, d)?
        }
        _ => ctx.ctx_info(input.enclosing)?,
    };
    let mut comps = rd.qual.components.clone();
    comps.push(input.id);
    let chain = NsQualChain { components: comps, global: rd.qual.global, global_colon: None };
    let r_post = resolve_qualifier_post(ctx, directives, aliases, &chain, &cinfo)?;
    if let Some(c) = &r_post
        && !c.is_empty()
        && c.iter().all(|q| q.as_slice() == p)
    {
        // M4-R4 guard (fix round 4, until M4-R4 retargets): the spelling
        // still names `p`, but every part of `p` under `from` moves away,
        // so the directive or alias would dangle.
        if p.starts_with(&ctx.rule.from) && !ctx.namespace_openings_fate(&p)?.0 {
            return dangling_target(ctx, decl, &cinfo, Some(&p));
        }
        return Ok(keep(true));
    }
    let is_directive = input.role == Role::UsingDirective;
    // Nothing the rule touches: neither the target, nor the holder's
    // context, nor a written component (the spelling resolves as before).
    if !cinfo.moves && !p.starts_with(&ctx.rule.from) && !qualifier_touches_from(ctx, &rd.qual) {
        return Ok(keep(true));
    }
    let reaches_merge = r_post
        .as_ref()
        .is_some_and(|c| c.iter().any(|q| q.as_slice() != p && ctx.namespace_path_exists(q)));
    // Uses trust an untouched directive or alias iff it is reliable; one
    // that is reliable yet resolves elsewhere post-image would silently
    // change them.
    let trusted = match decl {
        Some(d) => ctx.untouched_decl_target_reliable(d)?,
        None => true,
    };
    let unknown = r_post.as_ref().is_none_or(Vec::is_empty);
    // A directive that reaches a namespace a dependency also declares
    // brings that part's names into scope: harmful only if some
    // unqualified name of this unit not found in the directive's own target
    // is spelled like one of them (b15); names found in the target are
    // judged by their own rows (R2(c)).
    let merge_hazard = if is_directive && reaches_merge {
        match &r_post {
            Some(c) => merged_names_hazard(ctx, c, &p)?,
            None => Some(true),
        }
    } else {
        Some(false)
    };
    // WA-C3: whether the merged namespace's names gain a hazard is not known.
    let hazard_cause =
        (merge_hazard.is_none() && !trusted && !unknown).then_some(cause::KILN_NAMESPACE_LOOKUP);
    let merge_hazard = merge_hazard.unwrap_or(true);
    let changes = (is_directive && (merge_hazard || unknown)) || trusted;
    if !changes {
        if relative_target_dangles(ctx, &p, r_post.as_deref())? {
            return dangling_target(ctx, decl, &cinfo, None);
        }
        // Every name found through it is judged by its own row (R2(c), R2(a))
        // against the directive's or alias's unreliable target, and it reaches
        // no namespace anything else declares.
        return Ok(keep(true));
    }
    let mut pins = ctx_movers(&cinfo);
    if let Some(d) = decl
        && ctx.ast().decls.get(d).kind() == DeclKind::NamespaceAlias
    {
        pins = alias_pins(ctx, d)?;
        if pins.is_empty() {
            pins = ctx_movers(&cinfo);
        }
    }
    if pins.is_empty()
        && let Some(d) = decl
    {
        // Untouched holder: what changed is a directive or alias its target
        // was found through, which moved (c16). Staying it (a directive goes
        // with its block's units) cures it.
        let mut cure: BTreeMap<Digest, String> = BTreeMap::new();
        for h in ctx.moved_target_holders(d)? {
            if ctx.ast().decls.get(h).kind() == DeclKind::NamespaceAlias {
                let hi = ctx.entity_info(h)?;
                if let Some(k) = hi.unit_key {
                    cure.entry(k).or_insert(hi.unit_display);
                }
                // WA-C4: the alias stays only with its block (the block
                // planner does not split a block around an alias).
                if decl_at_namespace_scope(ctx, h) {
                    cure.extend(ctx.block_mover_pins(h));
                }
            } else {
                cure.extend(ctx.block_mover_pins(h));
            }
        }
        pins = cure.into_iter().collect();
    }
    let subjects = if pins.is_empty() {
        let ti = ctx.entity_info(target)?;
        unit_singleton(&ti)
    } else {
        Vec::new()
    };
    Ok(Verdict::Refuse { reason: Reason::UnsupportedRole, pins, subjects, cause: hazard_cause })
}

/// Whether a namespace of canonical visible path `path` exists post-image,
/// from the block planner's dispositions (M4-R4 guard, fix round 4): one
/// under `from` iff an opening of it stays; one under `to` iff it exists
/// pre-image (a dependency's) or an opening of its `from` counterpart
/// moves; any other iff it exists pre-image.
fn post_namespace_exists<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    path: &[Vec<u8>],
) -> Result<bool, String> {
    let from = ctx.rule.from.clone();
    let to = ctx.rule.to.clone();
    if path.starts_with(&from) {
        return Ok(ctx.namespace_openings_fate(path)?.0);
    }
    if ctx.namespace_path_exists(path) {
        return Ok(true);
    }
    if path.starts_with(&to) {
        let mut src = from;
        src.extend_from_slice(&path[to.len()..]);
        return Ok(ctx.namespace_openings_fate(&src)?.1);
    }
    Ok(false)
}

/// M4-R4 guard (fix round 4): the spelling of a directive's or alias's
/// target `p` (under `from`) now names another namespace (written relative
/// to a holder that moves: `namespace A = x;` in a moving block while
/// `legacy::x` stays), and none it could name (`r_post`) exists post-image:
/// the directive or alias would dangle. Staying the holder keeps the
/// spelling's meaning.
fn relative_target_dangles<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    p: &[Vec<u8>],
    r_post: Option<&[Vec<Vec<u8>>]>,
) -> Result<bool, String> {
    let Some(c) = r_post else { return Ok(false) };
    if c.is_empty() || !p.starts_with(&ctx.rule.from) {
        return Ok(false);
    }
    for q in c {
        if post_namespace_exists(ctx, q)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The M4-R4 guard's refusal (fix round 4): a using-directive's or alias's
/// target that would dangle post-image.
/// - `moved_away = Some(p)`: every part of `p` moves. Pinned: the movers of
///   the block holding one opening of `p` (the smallest such set); staying
///   them keeps that opening, so `p` still exists. `pin none` when `p` has
///   no opening this unit shows in a block (only M4-R4's retargeting cures
///   it).
/// - `None`: the spelling names another namespace only because the holder
///   moves; the holder's movers are pinned (staying it keeps the spelling's
///   meaning).
fn dangling_target<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    decl: Option<DeclId>,
    cinfo: &CtxInfo,
    moved_away: Option<&[Vec<u8>]>,
) -> Result<Verdict, String> {
    let mut pins: Vec<Pin> = Vec::new();
    if let Some(p) = moved_away {
        for o in ctx.namespace_openings(p) {
            let cure = ctx.block_mover_pins_of_opening(o);
            if !cure.is_empty() && (pins.is_empty() || cure.len() < pins.len()) {
                pins = cure;
            }
        }
    } else {
        pins = ctx_movers(cinfo);
        if let Some(d) = decl
            && ctx.ast().decls.get(d).kind() == DeclKind::NamespaceAlias
        {
            let ap = alias_pins(ctx, d)?;
            if !ap.is_empty() {
                pins = ap;
            }
        }
        // A holder at namespace scope has no unit context: staying the
        // movers of its own block keeps the block, and the spelling's
        // meaning, where it is (b24).
        if pins.is_empty()
            && let Some(d) = decl
        {
            pins = ctx.block_mover_pins(d);
        }
    }
    let subjects = if pins.is_empty() {
        match decl {
            Some(d) if ctx.ast().decls.get(d).kind() == DeclKind::NamespaceAlias => {
                let ai = ctx.entity_info(d)?;
                if ai.unit_key.is_some() { unit_singleton(&ai) } else { ctx_movers_or_unit(cinfo) }
            }
            _ => ctx_movers_or_unit(cinfo),
        }
    } else {
        Vec::new()
    };
    Ok(refuse_because(Reason::UnsupportedRole, pins, subjects, cause::DANGLING_TARGET))
}

/// The pin that stays alias `alias`: the alias, if it moves. (When its block
/// holds other movers the stay is not honoured, and the alias's own target
/// row then refuses `stay_not_honoured`, pinning them: WA-C4.)
fn alias_pins<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    alias: DeclId,
) -> Result<Vec<Pin>, String> {
    let ai = ctx.entity_info(alias)?;
    Ok(match ai.unit_key {
        Some(k) if ai.moves => vec![(k, ai.unit_display)],
        _ => Vec::new(),
    })
}

/// WA-C4 (WP-195 fix round 3): namespace-scope alias or using-declaration
/// `d` under `from` whose own disposition (stays or moves, from the policy) differs from its
/// block's. The block planner renames a block
/// with a moving unit whole (and does not wrap aliases or
/// using-declarations, WP-194 M6), so such a stay would be dropped
/// silently: refused, the block's movers pinned (staying them keeps the
/// block, and `d`, where they are), or `d` itself when it moves out of a
/// block that stays.
fn stay_not_honoured<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    d: DeclId,
    rd: &Reading,
) -> Result<Option<Verdict>, String> {
    if rd.ro || !decl_at_namespace_scope(ctx, d) {
        return Ok(None);
    }
    let di = ctx.entity_info(d)?;
    // Only a unit under `from` has a stay. An alias or using-declaration
    // with no unit key (none is known to arise) is read as staying while
    // its text goes with its block (WP-175 FR10): judged like any other,
    // so a moving block refuses it.
    if !di.under_from {
        return Ok(None);
    }
    // P1-2: the block `d` is written in (Kiln's lexical context), not its
    // namespace's first opening.
    let Some(ns) = ctx.lexical_namespace(d) else { return Ok(None) };
    let block_moves = ctx.block_moves(ns)?;
    if block_moves == di.moves {
        return Ok(None);
    }
    let pins = if block_moves { ctx.block_mover_pins(d) } else { unit_singleton(&di) };
    let subjects = if pins.is_empty() { unit_singleton(&di) } else { Vec::new() };
    Ok(Some(refuse_because(Reason::UnsupportedRole, pins, subjects, cause::STAY_NOT_HONOURED)))
}

/// The row's enclosing declaration when it can be (inside) a unit: not a
/// namespace, a linkage specification, an export or the translation unit.
fn unit_holder<L: BasisPartLoader>(
    ctx: &UnitContext<'_, '_, '_, '_, L>,
    enclosing: Option<DeclId>,
) -> Option<DeclId> {
    let e = enclosing?;
    let kind = ctx.ast().decls.get(e).kind();
    (!matches!(
        kind,
        DeclKind::Namespace
            | DeclKind::NamespaceAlias
            | DeclKind::UsingDirective
            | DeclKind::LinkageSpec
            | DeclKind::Export
            | DeclKind::TranslationUnit
    ))
    .then_some(e)
}

/// N-D2 guard (WP-195 fix round 4, interim until WP-194's wraps are wired
/// to the CLI; ledger row 96). While no CLI caller wraps a stayer, the block
/// planner renames a block that holds a mover whole (WP-193 N-D2), so a
/// `stay` on a unit written in such a block is never honoured: the unit is
/// renamed with it and a use that the engine judges against the stay
/// silently changes (s3: a dependency's `legacy::f(long)` is chosen over
/// the stayed `legacy::f(int)`). A row naming a keyed stayer under `from`,
/// or written inside one (any of `decls`: the referent or found set, and
/// the row's enclosing declaration), whose own block (Kiln's lexical
/// context, P1-2) moves refuses `stay_not_honoured`, pinning the block's
/// movers (staying them keeps the block, and the stayer, where it is).
fn stay_in_moving_block<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    decls: &[DeclId],
) -> Result<Option<Verdict>, String> {
    let mut hit = false;
    let mut pins: BTreeMap<Digest, String> = BTreeMap::new();
    let mut subjects: BTreeMap<Digest, String> = BTreeMap::new();
    for &d in decls {
        let ei = ctx.entity_info(d)?;
        if !ei.under_from || ei.moves {
            continue;
        }
        let Some(k) = ei.unit_key else { continue };
        let first = ctx.ast().first(d);
        for x in [d, first] {
            let u = ctx.unit_decl(x);
            let Some(ns) = ctx.lexical_namespace(u) else { continue };
            if !ctx.block_moves(ns)? {
                continue;
            }
            hit = true;
            subjects.entry(k).or_insert(ei.unit_display.clone());
            pins.extend(ctx.block_mover_pins(u));
        }
    }
    if !hit {
        return Ok(None);
    }
    let pins: Vec<Pin> = pins.into_iter().collect();
    let subjects = if pins.is_empty() { subjects.into_iter().collect() } else { Vec::new() };
    Ok(Some(refuse_because(Reason::UnsupportedRole, pins, subjects, cause::STAY_NOT_HONOURED)))
}

/// WA-C1 (WP-195 fix round 3): a using-directive's or alias's target whose
/// first identifier is captured. Respelled from the root (`::sub`,
/// `::sub::in`) only when that is exactly what the row found: Kiln's
/// declaration of the first identifier is a named namespace whose parent
/// is the global namespace, and the target is not under `from` (it does
/// not move). Otherwise refused (`captured_target`, `pin none`: no pin
/// cures capture, `09` §11.3).
fn captured_target_verdict<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    input: &ResolvedRefInput,
    rd: &Reading,
    target: DeclId,
    p: &[Vec<u8>],
) -> Result<Verdict, String> {
    let first_decl = match rd.qual.components.first() {
        Some(&q0) => ctx.ast().written_refs.get(q0).entity,
        None => Some(input.referent),
    };
    let root_child = first_decl.is_some_and(|d| {
        let ast = ctx.ast();
        let node = ast.decls.get(d);
        node.kind() == DeclKind::Namespace
            && !node.name().is_empty()
            && node.ctx().is_none_or(|c| ast.decls.get(c).kind() == DeclKind::TranslationUnit)
    });
    let ti = ctx.entity_info(target)?;
    if root_child && !rd.qual.global && !p.starts_with(&ctx.rule.from) {
        let mut path = Vec::with_capacity(rd.qual.components.len());
        for &c in &rd.qual.components {
            match ctx.ns_entry_name(&ctx.ast().written_refs, c) {
                Some(n) => path.push(n),
                None => path.clear(),
            }
        }
        if path.len() == rd.qual.components.len() {
            let key = ctx.entity_info(input.referent)?.origin_key;
            return Ok(Verdict::Edit {
                spelling: Spelling::FromRoot { path, key },
                pins: Vec::new(),
            });
        }
    }
    Ok(refuse_because(
        Reason::UnsupportedRole,
        Vec::new(),
        unit_singleton(&ti),
        cause::CAPTURED_TARGET,
    ))
}

/// Whether ordinary lookup of `rd`'s name from a moving context `cinfo`
/// could now find a declaration it did not: the name is captured, or a
/// namespace under `to` that lookup searches already declares it.
fn moved_ctx_lookup_gains<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    role: Role,
    rd: &Reading,
    cinfo: &CtxInfo,
    captured: bool,
) -> Gain {
    if !cinfo.moves {
        Gain::No
    } else if captured {
        Gain::Yes
    } else {
        to_namespaces_declare(ctx, &cinfo.post_ns, role, rd)
    }
}

/// What a gain check knows: no gain, a gain, or not known because the
/// names index cannot answer for a namespace it must ask about (WA-C3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gain {
    No,
    Yes,
    Unknown,
}

impl Gain {
    /// Whether the check could gain (refuse).
    fn any(self) -> bool {
        self != Gain::No
    }

    /// The named cause of a refusal for this gain.
    fn cause(self) -> Option<&'static str> {
        (self == Gain::Unknown).then_some(cause::KILN_NAMESPACE_LOOKUP)
    }
}

/// Whether a namespace that ordinary lookup from post-image segments
/// `post_ns` searches, under `to` and already declared before the move (a
/// dependency's), declares the name row `rd` (of `role`) looks up. Unknown
/// names count as declared.
fn to_namespaces_declare<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    post_ns: &[NsSegment],
    role: Role,
    rd: &Reading,
) -> Gain {
    let path = canonical_visible_names(post_ns);
    let to = ctx.rule.to.clone();
    if !path.starts_with(&to) {
        return Gain::No;
    }
    // P1-3 (WP-195 fix round 4): with a `to` of more than one component,
    // lookup from the moved context also searches the new enclosing
    // namespaces (`outer` in `legacy => outer::acme`), which this check
    // never looks at: not known (refused `kiln/namespace-lookup`).
    if to.len() > 1 {
        return Gain::Unknown;
    }
    let token = written_unqual_bytes(ctx.sm(), rd.name);
    let mut unknown = false;
    for n in to.len()..=path.len() {
        let prefix = &path[..n];
        if !ctx.namespace_path_exists(prefix) {
            continue;
        }
        let Some(token) = &token else { return Gain::Yes };
        let hit = match role {
            // Kiln names an operator function `operator` and its token.
            Role::Operator => {
                ctx.namespace_declares(prefix, &[b"operator".as_slice(), token].concat())
            }
            // A literal operator: any literal operator counts.
            Role::UdSuffix => ctx.namespace_declares_any(prefix, |k| k.starts_with(b"operator\"")),
            _ => ctx.namespace_declares(prefix, token),
        };
        match hit {
            Some(true) => return Gain::Yes,
            Some(false) => {}
            None => unknown = true,
        }
    }
    if unknown { Gain::Unknown } else { Gain::No }
}

/// Whether a name declared in a merged namespace of `reached` (other than
/// `p`) is spelled by an unqualified name of this unit that does not denote
/// a declaration of `p` or a local one: that name could now be hidden or
/// ambiguous.
fn merged_names_hazard<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    reached: &[Vec<Vec<u8>>],
    p: &[Vec<u8>],
) -> Result<Option<bool>, String> {
    let mut names: HashSet<Vec<u8>> = HashSet::new();
    for q in reached {
        if q.as_slice() != p && ctx.namespace_path_exists(q) {
            // WA-C3: a merged namespace whose names the index cannot give.
            let Some(declared) = ctx.names_declared_in(q) else { return Ok(None) };
            names.extend(declared);
        }
    }
    if names.is_empty() {
        return Ok(Some(false));
    }
    // A row with no spelled bytes (pasted) could be any name: it counts
    // (SF-C2: fail closed, never dropped).
    let rows: Vec<Option<DeclId>> = {
        let ast = ctx.ast();
        ast.written_refs
            .iter()
            .filter(|(_, r)| r.qualifier == RefQualifier::NONE && r.flags & REF_MEMBER == 0)
            .filter_map(|(_, r)| match written_unqual_bytes(ctx.sm(), r.range) {
                Some(bytes) => names.contains(&bytes).then_some(r.entity),
                None => Some(None),
            })
            .collect()
    };
    for entity in rows {
        // An entity-less (dependent or unresolved) row spelled like a merged
        // name could find it: a hazard (SF-C2, mutant C1).
        let Some(e) = entity else { return Ok(Some(true)) };
        if is_local_decl(ctx, e) {
            continue;
        }
        let ei = ctx.entity_info(e)?;
        if canonical_visible_names(&ei.pre_ns) != p {
            return Ok(Some(true));
        }
    }
    Ok(Some(false))
}

/// The declaration a directive's or alias's target row belongs to: an
/// alias row's `enclosing` is its alias; a directive's row is not linked to
/// its declaration by Kiln (SF-B4; `docs/requests/kiln-workarounds.md`), so
/// it is found as the directive whose name ends where the row ends.
fn holder_decl<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    input: &ResolvedRefInput,
) -> Option<DeclId> {
    let e = input.enclosing?;
    let kind = ctx.ast().decls.get(e).kind();
    if matches!(kind, DeclKind::NamespaceAlias | DeclKind::UsingDirective) {
        return Some(e);
    }
    if input.role == Role::UsingDirective {
        return ctx.directive_of_row(input.id);
    }
    None
}

/// The context of a namespace alias: a namespace-scope alias is a unit.
fn using_alias_ctx<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    alias: DeclId,
) -> Result<CtxInfo, String> {
    if decl_at_namespace_scope(ctx, alias) {
        let ent = ctx.entity_info(alias)?;
        return Ok(CtxInfo {
            unit_key: ent.unit_key,
            unit_display: ent.unit_display,
            moves: ent.moves,
            pre_ns: ent.pre_ns,
            post_ns: ent.home_ns,
        });
    }
    let parent = ctx.ast().decls.get(alias).ctx();
    ctx.ctx_info(parent)
}

fn decl_at_namespace_scope<L: BasisPartLoader>(
    ctx: &UnitContext<'_, '_, '_, '_, L>,
    d: DeclId,
) -> bool {
    let ast = ctx.ast();
    ast.decls.get(d).ctx().is_none_or(|p| {
        matches!(ast.decls.get(p).kind(), DeclKind::Namespace | DeclKind::TranslationUnit)
    })
}

/// Places a verdict (R1 read-only, R8/R12 tiers), building a spelling only
/// for an editable placement (ruling 4: R12 before R3/R4).
fn place<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    capture: &mut dyn CaptureSource,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    rd: &Reading,
    verdict: Verdict,
) -> Result<Decision, String> {
    let macro_keeps = |ctx: &mut UnitContext<'_, '_, '_, '_, L>| {
        if rd.qual.components.is_empty() {
            Vec::new()
        } else {
            macro_body_qualifier_keeps(ctx, &rd.qual)
        }
    };
    match verdict {
        Verdict::Keep { vote, accept } => {
            let mut site = if vote { keep_vote_site(ctx, &rd.qual, rd.name) } else { None };
            if let Some(s) = site.as_mut()
                && let Some(sp) = accept
                && !rd.ro
                && (s.tier != tiers::T0 || s.file != ctx.main_file)
                && let WholeNamePlacement::Editable { file, lo, hi, .. } =
                    classify_whole_name(ctx, &rd.qual, rd.name)
                && (file, lo, hi) == (s.file, s.lo, s.hi)
                && let Some(key) = sp.key()
                && let Some(unqual) = written_unqual_bytes(ctx.sm(), rd.name)
            {
                let text = build_spelling(ctx, capture, directives, aliases, rd, &sp, &unqual)?;
                if existing_range_bytes(ctx.sm(), file, lo, hi) != Some(text.as_slice()) {
                    s.accepts = Some(Piece::Spelled { key, text });
                }
            }
            let mut mk = macro_keeps(ctx);
            // WB1 (ruling 7): a crossing keep also votes on its name token.
            if vote && let Some(k) = name_token_keep(ctx, &rd.qual, rd.name) {
                mk.push(k);
            }
            Ok(Decision::Keep { vote: site, macro_keeps: mk })
        }
        Verdict::Refuse { reason, pins, subjects, cause } => {
            let reason =
                if rd.ro && reason == Reason::NotPlain { Reason::NotOwned } else { reason };
            let (file, lo, hi, tier, macro_site) = refusal_anchor(ctx, rd.whole_span, tiers::T0);
            let subjects = if pins.is_empty() { subjects } else { pins.clone() };
            Ok(Decision::Refuse(Refusal {
                file,
                lo,
                hi,
                reason,
                subjects,
                pins,
                tier,
                macro_site,
                cause,
            }))
        }
        Verdict::Edit { spelling, pins } => {
            let refusal =
                |ctx: &mut UnitContext<'_, '_, '_, '_, L>, reason, tier, pins: Vec<Pin>| {
                    let (file, lo, hi, t, macro_site) = refusal_anchor(ctx, rd.whole_span, tier);
                    Decision::Refuse(Refusal {
                        file,
                        lo,
                        hi,
                        reason,
                        subjects: pins.clone(),
                        pins,
                        tier: t,
                        macro_site,
                        cause: None,
                    })
                };
            if rd.ro {
                // R1: never edited.
                return Ok(refusal(ctx, Reason::NotOwned, tiers::T0, pins));
            }
            match classify_whole_name(ctx, &rd.qual, rd.name) {
                WholeNamePlacement::Uneditable { reason, tier } => {
                    // R8/R12 (ruling 4): a pasted, crossing or macro-body name
                    // that needs an edit is refused before any spelling is
                    // built; no byte is read to find the name.
                    Ok(refusal(ctx, reason, tier, pins))
                }
                WholeNamePlacement::Editable { file, lo, hi, tier, macro_site } => {
                    let Some(unqual) = written_unqual_bytes(ctx.sm(), rd.name) else {
                        return Ok(refusal(ctx, Reason::NotPlain, tier, pins));
                    };
                    let text =
                        build_spelling(ctx, capture, directives, aliases, rd, &spelling, &unqual)?;
                    if existing_range_bytes(ctx.sm(), file, lo, hi) == Some(text.as_slice()) {
                        let vote = Some(KeepSite { file, lo, hi, tier, macro_site, accepts: None });
                        let mk = macro_keeps(ctx);
                        return Ok(Decision::Keep { vote, macro_keeps: mk });
                    }
                    let Some(key) = spelling.key() else {
                        // No digest key: no valid `spelled(K, text)`.
                        return Ok(refusal(ctx, Reason::NotPlain, tier, pins));
                    };
                    Ok(Decision::Replace(Replacement {
                        file,
                        lo,
                        hi,
                        piece: Piece::Spelled { key, text },
                        subjects: pins,
                        tier,
                        macro_site,
                    }))
                }
            }
        }
    }
}

fn build_spelling<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    capture: &mut dyn CaptureSource,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    rd: &Reading,
    spelling: &Spelling,
    unqual: &[u8],
) -> Result<Vec<u8>, String> {
    match spelling {
        Spelling::R3 { expected_path, cinfo, .. } => build_r3_spelling(
            ctx,
            capture,
            directives,
            aliases,
            &rd.qual,
            cinfo,
            expected_path,
            unqual,
            rd.file_path.as_deref(),
        ),
        Spelling::R4 { full_path, .. } => {
            build_from_root_spelling(capture, full_path, false, unqual, rd.file_path.as_deref())
        }
        Spelling::FromRoot { path, .. } => Ok(format_qualified(true, path, unqual)),
    }
}

// ---------------------------------------------------------------------------
// Dependent names

/// Evaluates R1, R2, ADL at instantiation (ruling 2) and the R9 interim
/// (`refuse(dependent)`) on one dependent, built-in or unresolved name
/// (`09` §6.2 R9, §11.3, §20 ruling 6).
#[allow(clippy::too_many_lines)]
pub(crate) fn eval_dependent<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    capture: &mut dyn CaptureSource,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    input: &DependentRefInput<'_>,
) -> Result<Decision, String> {
    let rd = reading(ctx, input.id, input.name);
    // N-D2 guard (fix round 4): a found member that stays in a moving block.
    let mut held: Vec<DeclId> = unit_holder(ctx, input.enclosing).into_iter().collect();
    if let Some(found) = input.found_at_def {
        held.extend(found.decls.iter().map(|fd| fd.decl));
    }
    if let Some(v) = stay_in_moving_block(ctx, &held)? {
        return place(ctx, capture, directives, aliases, &rd, v);
    }
    let mut unknown = false;
    let mut verdict =
        verdict_dependent(ctx, capture, directives, aliases, input, &rd, None, &mut unknown)?;
    if unknown {
        // SF-C3: no identifier to ask about is never free: judged captured too.
        let v_capt = verdict_dependent(
            ctx,
            capture,
            directives,
            aliases,
            input,
            &rd,
            Some(true),
            &mut unknown,
        )?;
        let subjects = ctx_movers_or_unit(&ctx.ctx_info(input.enclosing)?);
        verdict = unknown_capture_verdict(ctx, &rd, verdict, &v_capt, subjects);
    }
    place(ctx, capture, directives, aliases, &rd, verdict)
}

/// `assume_captured` answers the capture test when it has no identifier
/// to ask about (SF-C3); with `None` the name is judged free and
/// `unknown` set, for the caller to judge it captured too.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
fn verdict_dependent<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    capture: &mut dyn CaptureSource,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    input: &DependentRefInput<'_>,
    rd: &Reading,
    assume_captured: Option<bool>,
    unknown: &mut bool,
) -> Result<Verdict, String> {
    if input.builtin {
        // A built-in candidate (`REF_BUILTIN`): no entity and no name, nothing
        // the move can respell; an operator token is never replaced.
        return Ok(keep(false));
    }
    if input.unresolved {
        // SF3: lookup or overload resolution failed. In a read-only file
        // there is nothing to edit (R1); elsewhere a named refusal
        // (`not_plain`, `pin none`: the code must resolve first).
        if rd.ro {
            return Ok(keep(true));
        }
        return Ok(refuse(Reason::NotPlain, Vec::new(), Vec::new()));
    }
    let cinfo = ctx.ctx_info(input.enclosing)?;
    // R5 capture: not for an operator token or ud-suffix, nor for a name
    // class member lookup resolves at instantiation (kept below).
    let no_capture_test = rd.ro
        || matches!(input.role, Role::Operator | Role::UdSuffix)
        || (input.found_at_def.is_none() && member_like(ctx, input));
    let first_captured = if no_capture_test {
        false
    } else if let Some(c) =
        check_first_identifier(ctx, capture, &rd.qual, rd.name, rd.file_path.as_deref())?
    {
        c
    } else if let Some(c) = assume_captured {
        c
    } else {
        // SF-C3: no identifier to ask about is never free (the caller
        // judges it captured as well).
        *unknown = true;
        false
    };
    let qualified = !rd.qual.components.is_empty() || rd.qual.global;
    let is_operator = input.role == Role::Operator;
    let vote = !is_operator;

    let Some(found_set) = input.found_at_def else {
        // No definition-context lookup. A member access (`t.m()`), or a name
        // qualified by a dependent class (`T::type`, `Mine<T>::k`): class
        // member lookup at instantiation, which the move does not change
        // (R2(d)). Ruling 5: from a context that does not move, by a
        // qualifier that touches nothing under `from`, lookup searches the
        // scopes it did (a name a dependent base's using-declaration brings
        // in, `using B<T>::value;`; with no definition-context lookup, no
        // declaration was found in those scopes either). Anything else is
        // refused, the moving context pinned: there is no found set to judge.
        if member_like(ctx, input) || (!cinfo.moves && !qualifier_touches_from(ctx, &rd.qual)) {
            return Ok(keep(vote));
        }
        let pins = ctx_movers(&cinfo);
        return Ok(refuse(Reason::Dependent, pins, Vec::new()));
    };

    let written_inline = ctx.written_inline_ns(&rd.qual);
    let mut needs_edit = false;
    // MF-C2: a member reached through a using-declaration Kiln recorded no
    // shadow for; `uncurable` when no pin cures it (it touches `from`
    // otherwise than through the context).
    let mut missing_shadow = false;
    let mut missing_shadow_uncurable = false;
    let mut found_movers: BTreeMap<Digest, String> = BTreeMap::new();
    let mut fallback_subjects: BTreeMap<Digest, String> = BTreeMap::new();
    let mut found_firsts: Vec<DeclId> = Vec::new();

    // Collect `found.decls` first so we can borrow `ctx` mutably inside the loop.
    let decls: Vec<(DeclId, DeclId, Option<DeclId>)> = found_set
        .decls
        .iter()
        .map(|fd| {
            let udir = ctx.ast().written_refs.found_udir(input.id, fd.decl);
            (fd.decl, fd.found, udir)
        })
        .collect();

    for (decl, found_decl, udir) in decls {
        found_firsts.push(ctx.ast().first(decl));
        // Local-scope elements (class members, local variables, template
        // parameters): R2(0) keeps them (N-B4: the scope kind is Slip's, see
        // `docs/requests/kiln-workarounds.md`).
        if is_local_decl(ctx, decl) {
            continue;
        }
        let ent = ctx.entity_info(decl)?;
        if let Some(k) = ent.unit_key {
            fallback_subjects.entry(k).or_insert_with(|| ent.unit_display.clone());
            if ent.moves {
                found_movers.entry(k).or_insert_with(|| ent.unit_display.clone());
            }
        }
        // Ruling 5: a member that touches nothing under `from`, found from
        // a context that stays, by a qualifier that touches nothing either.
        if !first_captured
            && !ent.under_from
            && !cinfo.moves
            && !qualifier_touches_from(ctx, &rd.qual)
        {
            continue;
        }
        let member_ok = if first_captured {
            false
        } else if qualified
            && found_decl == decl
            && udir.is_none()
            && qualifier_names_other_namespace(ctx, &rd.qual, &ent)
        {
            // MF-C2: the qualifier names a namespace other than the
            // member's, and neither a shadow nor a directive explains it.
            missing_shadow = true;
            if ent.under_from || qualifier_touches_from(ctx, &rd.qual) {
                missing_shadow_uncurable = true;
            }
            false
        } else if qualified {
            // WB7 in the dependent loop (c25): a member found through a
            // namespace-scope using-declaration was found in that
            // declaration's scope, which the written qualifier is compared
            // with (`std::remove`, found through `<cstdio>`'s `using
            // ::remove;`).
            let shadow_scope = match ctx.ast().shadow_using(found_decl) {
                Some(u) if found_decl != decl && decl_at_namespace_scope(ctx, u) => {
                    Some(ctx.entity_info(u)?)
                }
                _ => None,
            };
            let scope = shadow_scope.as_ref().unwrap_or(&ent);
            let expected_path = visible_names(&scope.home_ns, Some(&written_inline));
            qual_matches_post_image(
                ctx,
                directives,
                aliases,
                &rd.qual,
                udir,
                &ent,
                &cinfo,
                &expected_path,
            )?
        } else if let Some(u) = written_using_directive(ctx, udir) {
            directive_reaches_entity(ctx, directives, u, &ent, &cinfo)?
        } else if found_decl != decl {
            let using_decl = ctx.ast().shadow_using(found_decl);
            using_shadow_keeps(ctx, using_decl, &ent, &cinfo)?
        } else {
            r2b_keeps(&ent, &cinfo)
        };
        if !member_ok {
            // Ordinary lookup at the definition no longer finds it. ADL at
            // the instantiations seen may still, but not at every one that
            // can exist (`09` §6.2 R9 `dependent_adl`): needs an edit.
            needs_edit = true;
        }
    }

    // Ruling 2 (WB4): ADL at each instantiation adds to an unqualified
    // call's set. Per instantiation Kiln's row gives the callee and its
    // associated set: ADL post-image must still reach the callee. With an
    // empty definition-context set and a moving context, ordinary lookup
    // from the moved context could also find something new: kept only when
    // the name is not captured there and every instantiation's callee is
    // proved found by ADL; otherwise refused, the context pinned.
    let adl_runs = !qualified && found_set.flags & FOUND_ADL != 0;
    let mut adl_pins: BTreeMap<Digest, String> = BTreeMap::new();
    let mut adl_refused = false;
    // The named cause of an ADL or gain refusal (WA-C2, WA-C3).
    let mut gain_cause: Option<&'static str> = None;
    if adl_runs {
        for spec in ctx.specs_of(input.id) {
            if spec.flags & SPEC_BUILTIN != 0 || !matches!(spec.how, Lookup::Adl | Lookup::Both) {
                continue;
            }
            let Some(s) = spec.entity else { continue };
            let s_first = ctx.ast().first(spec.found.unwrap_or(s));
            if found_firsts.contains(&s_first) || found_firsts.contains(&ctx.ast().first(s)) {
                // Found at the definition too: judged above.
                continue;
            }
            let si = ctx.entity_info(s)?;
            let reach = match ctx.ast().written_refs.spec_adl_set(&spec).map(|a| {
                let mut ce = a.classes().to_vec();
                ce.extend_from_slice(a.enums());
                (a.namespaces().to_vec(), ce)
            }) {
                Some((ns, ce)) => adl_reach(ctx, &ns, &ce, &si, s, first_captured)?,
                None => AdlReach::Unknown,
            };
            // K1: an operator's per-specialisation set can be too small. A
            // set that holds the callee's namespace still proves it found;
            // a miss is unknown. A gain stays a refusal: the movers that
            // bring a declaration of the name into the set are seen.
            let reach = match reach {
                AdlReach::Misses(_) if is_operator => AdlReach::Unknown,
                r => r,
            };
            match reach {
                AdlReach::Finds => {}
                AdlReach::Misses(p) | AdlReach::Gains(p) => {
                    adl_refused = true;
                    adl_pins.extend(p);
                }
                AdlReach::Unanswerable(p) => {
                    adl_refused = true;
                    adl_pins.extend(p);
                    gain_cause = gain_cause.or(Some(cause::KILN_NAMESPACE_LOOKUP));
                }
                AdlReach::Unknown => {
                    if let Verdict::Refuse { pins, .. } = unknown_set_verdict(&si, &cinfo, vote) {
                        adl_refused = true;
                        adl_pins.extend(pins);
                    }
                }
            }
        }
        // Ruling 2 (WB4): an empty definition-context set from a moving
        // context. ADL at each instantiation seen is judged above (its
        // associated set shows what the move adds there); what the moved
        // context adds is ordinary lookup reaching a declaration of the name
        // that a dependency already has under `to` (capture, or a
        // declaration this unit shows).
        if found_set.decls.is_empty() {
            let g = moved_ctx_lookup_gains(ctx, input.role, rd, &cinfo, first_captured);
            if g.any() {
                adl_refused = true;
                adl_pins.extend(ctx_movers(&cinfo));
                gain_cause = gain_cause.or(g.cause());
            }
        }
    }

    // An operator's or ud-suffix's definition-context set from a moving
    // context: ordinary lookup post-image may also reach a namespace under
    // `to` that already declares it (no capture test covers operators).
    // Staying the context and the set's movers cures it.
    if !qualified
        && matches!(input.role, Role::Operator | Role::UdSuffix)
        && !found_set.decls.is_empty()
    {
        let g = moved_ctx_lookup_gains(ctx, input.role, rd, &cinfo, false);
        if g.any() {
            adl_refused = true;
            adl_pins.extend(ctx_movers(&cinfo));
            adl_pins.extend(found_movers.iter().map(|(k, v)| (*k, v.clone())));
            gain_cause = gain_cause.or(g.cause());
        }
    }

    // WA-C2 (interim, Q2): a dependent comparison's rewritten and reversed
    // candidates are not asked about by the gain checks above; kept only
    // when no gain check is consulted at all.
    if !needs_edit && !adl_refused && is_operator && dependent_comparison(ctx, input, &found_firsts)
    {
        // The associated classes and enumerations of every specialisation
        // seen (none seen: none changes here, as for the ADL loop above);
        // one with no set recorded is unknown (fail closed).
        let mut assoc: Option<Vec<DeclId>> = Some(Vec::new());
        for spec in ctx.specs_of(input.id) {
            if spec.flags & SPEC_BUILTIN != 0 {
                continue;
            }
            match ctx.ast().written_refs.spec_adl_set(&spec) {
                Some(a) => {
                    if let Some(v) = assoc.as_mut() {
                        v.extend_from_slice(a.classes());
                        v.extend_from_slice(a.enums());
                    }
                }
                None => assoc = None,
            }
        }
        if let Some((pins, why)) = operator_gain_consulted(ctx, &cinfo, assoc.as_deref())? {
            adl_refused = true;
            adl_pins.extend(pins);
            adl_pins.extend(found_movers.iter().map(|(k, v)| (*k, v.clone())));
            gain_cause = Some(why);
        }
    }

    if !needs_edit && !adl_refused {
        return Ok(keep(vote));
    }

    // Pin set per `09` §6.2 R9 & §11.3 (WP-178 ruling 6; WP-195 FR1 SF4):
    // - Captured dependent name (`first_captured`): `pin none` (`09` §11.3:
    //   no pin cures R5 capture; a pin set must cure).
    // - Qualified: movers of the found set.
    // - Unqualified (interim `dependent`): movers of the found set AND `ctx(p)`
    //   if `ctx(p)` moves, and what ADL at instantiation needs (ruling 2).
    let pins: Vec<Pin> = if (first_captured || missing_shadow_uncurable) && needs_edit {
        Vec::new()
    } else {
        let mut pin_map = if needs_edit { found_movers } else { BTreeMap::new() };
        // Ruling 0 (c23): a qualified name none of whose found members moves
        // changes only because its context moves; staying the context cures.
        if needs_edit
            && (!qualified || pin_map.is_empty())
            && cinfo.moves
            && let Some(ck) = cinfo.unit_key
        {
            pin_map.entry(ck).or_insert_with(|| cinfo.unit_display.clone());
        }
        pin_map.extend(adl_pins);
        pin_map.into_iter().collect()
    };
    let subjects = if !pins.is_empty() {
        Vec::new()
    } else if let Some(ck) = cinfo.unit_key {
        vec![(ck, cinfo.unit_display.clone())]
    } else {
        fallback_subjects.into_iter().collect()
    };
    // R1: in a read-only file the edit it needs is not ours to make.
    let reason = if rd.ro && needs_edit { Reason::NotOwned } else { Reason::Dependent };
    let cause = if missing_shadow { Some(cause::KILN_MISSING_SHADOW) } else { gain_cause };
    Ok(Verdict::Refuse { reason, pins, subjects, cause })
}

/// Whether a dependent operator row is (or may be) a comparison: a
/// rewritten or reversed row, a member of its definition-context set or a
/// callee of a specialisation that is a comparison operator function, or
/// no entity known at all (fail closed).
fn dependent_comparison<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    input: &DependentRefInput<'_>,
    found_firsts: &[DeclId],
) -> bool {
    let flags = ctx.ast().written_refs.get(input.id).flags;
    if flags & (REF_REWRITTEN | REF_REVERSED) != 0 {
        return true;
    }
    let mut known = false;
    for &d in found_firsts {
        known = true;
        if comparison_operator(ctx, Some(d), flags) {
            return true;
        }
    }
    for spec in ctx.specs_of(input.id) {
        if let Some(e) = spec.entity {
            known = true;
            if comparison_operator(ctx, Some(e), flags) {
                return true;
            }
        }
    }
    !known
}

/// The context's unit when it moves, else the context's unit anyway (the
/// subjects of a `pin none` refusal).
fn ctx_movers_or_unit(cinfo: &CtxInfo) -> Vec<Pin> {
    match cinfo.unit_key {
        Some(k) => vec![(k, cinfo.unit_display.clone())],
        None => Vec::new(),
    }
}

/// A dependent name with no definition-context lookup that class member
/// lookup at instantiation resolves: written after `.`/`->`, or qualified by
/// something other than a namespace (a dependent class or specifier).
fn member_like<L: BasisPartLoader>(
    ctx: &UnitContext<'_, '_, '_, '_, L>,
    input: &DependentRefInput<'_>,
) -> bool {
    let table = &ctx.ast().written_refs;
    let e = table.get(input.id);
    if e.flags & REF_MEMBER != 0 || matches!(input.role, Role::Member | Role::Operator) {
        return true;
    }
    match e.qualifier.link() {
        QualLink::Specifier => true,
        QualLink::Entry(q) => table.get(q).entity.is_none_or(|d| {
            !matches!(ctx.ast().decls.get(d).kind(), DeclKind::Namespace | DeclKind::NamespaceAlias)
        }),
        QualLink::None | QualLink::Global => false,
    }
}

// ---------------------------------------------------------------------------
// Helpers

/// The context's unit when it moves (`09` §11.3).
fn ctx_movers(cinfo: &CtxInfo) -> Vec<Pin> {
    match cinfo.unit_key {
        Some(k) if cinfo.moves => vec![(k, cinfo.unit_display.clone())],
        _ => Vec::new(),
    }
}

/// R2(b) predicate: whether an unqualified reference (not through a recorded
/// using-directive or using-shadow) is still found in an enclosing namespace
/// post-image.
fn r2b_keeps(ent: &EntityInfo, cinfo: &CtxInfo) -> bool {
    if !ent.under_from && !cinfo.moves {
        return true;
    }
    let ent_post = canonical_visible_names(&ent.home_ns);
    let ctx_post = canonical_visible_names(&cinfo.post_ns);
    ctx_post.starts_with(&ent_post)
}

/// Checks the first identifier of `W` against `capture(F)` (`09` §2, §6.2 R2, R5).
///
/// `None` when there is no identifier to ask about (SF-C3, WP-195 fix round
/// 3): a name with no spelled bytes (pasted), a first component with no
/// declaration name, or an owned name with no file. The caller refuses
/// ([`cause::KILN_UNQUALIFIED_LOOKUP`]: Kiln's unqualified lookup at the
/// written position answers it without bytes); it never counts as free.
fn check_first_identifier<L: BasisPartLoader>(
    ctx: &UnitContext<'_, '_, '_, '_, L>,
    capture: &mut dyn CaptureSource,
    qual: &NsQualChain,
    name: Span,
    file_path: Option<&[u8]>,
) -> Result<Option<bool>, String> {
    if qual.global {
        // Leading `::` has no first identifier (`09` §2).
        return Ok(Some(false));
    }
    let Some(fp) = file_path else {
        return Ok(None);
    };
    if let Some(&q0) = qual.components.first() {
        let ast = ctx.ast();
        let table = &ast.written_refs;
        let Some(ident) = ctx.ns_entry_name(table, q0) else {
            return Ok(None);
        };
        let is_ns =
            table.get(q0).entity.is_some_and(|e| ast.decls.get(e).kind() == DeclKind::Namespace);
        let status = capture.capture_status(fp, &ident)?;
        let captured = match status {
            CaptureStatus::Free => false,
            CaptureStatus::MergeOnly => !is_ns,
            CaptureStatus::Captured => true,
        };
        Ok(Some(captured))
    } else {
        let Some(ident) = written_unqual_bytes(ctx.sm(), name) else {
            return Ok(None);
        };
        let status = capture.capture_status(fp, &ident)?;
        Ok(Some(status != CaptureStatus::Free))
    }
}

/// The verdict of a reading whose capture test has no identifier to ask
/// about (SF-C3): judged both ways, free (`v_free`) and captured
/// (`v_capt`). Where both keep, capture does not matter and the free keep
/// stands; a refusal either way stands as refused. Otherwise the answer
/// depends on what Slip cannot ask: refused with the placement's reason
/// (`pasted`, `crossing`, ...; else `not_plain`), cause
/// [`cause::KILN_UNQUALIFIED_LOOKUP`],
/// pinning what cures the free reading (`09` §11.3: `{ctx(p)}` and the
/// moving referent); `pin none` with `subjects` named when the free
/// reading keeps and only the captured one does not.
fn unknown_capture_verdict<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    rd: &Reading,
    v_free: Verdict,
    v_capt: &Verdict,
    subjects: Vec<Pin>,
) -> Verdict {
    let pins = match (&v_free, v_capt) {
        (Verdict::Keep { .. }, Verdict::Keep { .. }) | (Verdict::Refuse { .. }, _) => {
            return v_free;
        }
        (Verdict::Edit { pins, .. }, _)
        | (Verdict::Keep { .. }, Verdict::Edit { pins, .. } | Verdict::Refuse { pins, .. }) => {
            pins.clone()
        }
    };
    // The placement's own reason (`pasted`, `crossing`, ...: R8/R12 from
    // Kiln's ranges), else `not_plain`.
    let reason = match classify_whole_name(ctx, &rd.qual, rd.name) {
        WholeNamePlacement::Uneditable { reason, .. } => reason,
        WholeNamePlacement::Editable { .. } => Reason::NotPlain,
    };
    // Free keeps and captured does not: no stay decides capture (`09`
    // §11.3), `pin none`, the unit named; Q4 (WP-3696) answers it.
    let subjects = if pins.is_empty() { subjects } else { Vec::new() };
    refuse_because(reason, pins, subjects, cause::KILN_UNQUALIFIED_LOOKUP)
}

/// Checks R2(a): whether every namespace component in `qual` resolves post-image
/// to the namespace on the expected path (`home(E)`'s, or the found
/// using-declaration's scope: WB7).
#[allow(clippy::too_many_arguments)]
fn qual_matches_post_image<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    qual: &NsQualChain,
    final_udir: Option<DeclId>,
    ent: &EntityInfo,
    cinfo: &CtxInfo,
    expected_path: &[Vec<u8>],
) -> Result<bool, String> {
    if qual.components.is_empty() {
        // Global `::name`: if found through a written using-directive in global scope,
        // delegate to R2(c); otherwise matches iff `expected_path` is empty.
        if let Some(udir) = written_using_directive(ctx, final_udir) {
            return directive_reaches_entity(ctx, directives, udir, ent, cinfo);
        }
        return Ok(expected_path.is_empty());
    }
    let Some(resolved_candidates) = resolve_qualifier_post(ctx, directives, aliases, qual, cinfo)?
    else {
        return Ok(false);
    };

    if let Some(udir) = written_using_directive(ctx, final_udir) {
        // Qualified name whose final lookup went through a written
        // using-directive in the qualifier's namespace. Qualified lookup
        // follows the directives of the namespace it searches wherever the
        // name is written: the directive must still be in that namespace
        // post-image and still nominate `home(E)`.
        let targets = directive_post_targets(ctx, directives, udir)?;
        let ent_canon = canonical_visible_names(&ent.home_ns);
        let udir_parent = ctx.parent_namespace_post_path(udir)?;
        return Ok(resolved_candidates.iter().any(|c| c == &udir_parent)
            && targets.iter().any(|t| t == &ent_canon));
    }

    Ok(resolved_candidates.iter().any(|c| c.as_slice() == expected_path))
}

/// The post-image canonical path(s) the namespace components of `qual`
/// resolve to from `cinfo`, or `None` when that is not known (an unreliable
/// alias or directive, a component that is not a namespace, a lookup the
/// rules cannot follow).
fn resolve_qualifier_post<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    qual: &NsQualChain,
    cinfo: &CtxInfo,
) -> Result<Option<Vec<Vec<Vec<u8>>>>, String> {
    type QualComp = (Option<DeclId>, Option<DeclId>, Option<Vec<u8>>);
    if qual.components.is_empty() {
        return Ok(qual.global.then(|| vec![Vec::new()]));
    }
    // Gather component metadata before mutable calls on `ctx`.
    let comps: Vec<QualComp> = {
        let table = &ctx.ast().written_refs;
        qual.components
            .iter()
            .map(|&qid| {
                let e = table.get(qid);
                (e.entity, table.using_directive(qid), ctx.ns_entry_name(table, qid))
            })
            .collect()
    };

    let mut resolved_candidates: Vec<Vec<Vec<u8>>> = Vec::new();
    let (q0_ent_opt, q0_udir, q0_name_opt) = &comps[0];
    let Some(q0_ent) = *q0_ent_opt else { return Ok(None) };
    let Some(q0_name) = q0_name_opt else { return Ok(None) };
    let q0_kind = ctx.ast().decls.get(q0_ent).kind();

    if q0_kind == DeclKind::NamespaceAlias {
        // Check alias reachability from `cinfo` post-image (unless globally qualified).
        if !qual.global && !alias_reachable_from_ctx(ctx, q0_ent, *q0_udir, directives, cinfo)? {
            return Ok(None);
        }
        let target = resolve_alias_post_target(ctx, aliases, q0_ent)?;
        let Some(t) = target else { return Ok(None) };
        resolved_candidates.push(t);
    } else if q0_kind == DeclKind::Namespace {
        if qual.global {
            resolved_candidates.push(vec![q0_name.clone()]);
        } else if let Some(udir) = written_using_directive(ctx, *q0_udir) {
            // First component found through a using-directive `udir` (R2(c)).
            if !directive_scope_applies(ctx, udir, cinfo)? {
                return Ok(None);
            }
            for nom in directive_post_targets(ctx, directives, udir)? {
                let mut p = nom;
                p.push(q0_name.clone());
                resolved_candidates.push(p);
            }
        } else {
            // Unqualified lookup of `q0` from `cinfo`: find `q0`'s pre-image parent namespace.
            let parent_pre = parent_namespace_visible(ctx, q0_ent);
            let ctx_pre = canonical_visible_names(&cinfo.pre_ns);
            let ctx_post = canonical_visible_names(&cinfo.post_ns);
            if parent_pre.is_empty() {
                resolved_candidates.push(vec![q0_name.clone()]);
            } else {
                let parent_post = apply_rule_to_visible(ctx, &parent_pre, cinfo.moves);
                if ctx_pre.starts_with(&parent_pre) && ctx_post.starts_with(&parent_post) {
                    let mut p = parent_post;
                    p.push(q0_name.clone());
                    resolved_candidates.push(p);
                } else {
                    return Ok(None);
                }
            }
        }
    } else {
        return Ok(None);
    }

    // Follow remaining components `comps[1..]`.
    for (ent_opt, _, name_opt) in &comps[1..] {
        let Some(comp_ent) = *ent_opt else { return Ok(None) };
        let Some(comp_name) = name_opt else { return Ok(None) };
        let kind = ctx.ast().decls.get(comp_ent).kind();
        if kind == DeclKind::NamespaceAlias {
            let alias_parent = ctx.parent_namespace_post_path(comp_ent)?;
            let Some(target) = resolve_alias_post_target(ctx, aliases, comp_ent)? else {
                return Ok(None);
            };
            let mut next = Vec::new();
            for cand in resolved_candidates {
                if cand == alias_parent {
                    next.push(target.clone());
                }
            }
            resolved_candidates = next;
        } else if kind == DeclKind::Namespace {
            for cand in &mut resolved_candidates {
                cand.push(comp_name.clone());
            }
        } else {
            return Ok(None);
        }
    }
    Ok(Some(resolved_candidates))
}

/// Filters out implicit/synthetic `UsingDirective`s created by the compiler
/// for unnamed and inline namespaces (those move with their enclosing
/// namespace and are governed by R2(b), not R2(c)).
fn written_using_directive<L: BasisPartLoader>(
    ctx: &UnitContext<'_, '_, '_, '_, L>,
    udir: Option<DeclId>,
) -> Option<DeclId> {
    let u = udir?;
    if crate::relocate::is_synthetic_or_invalid(ctx.ast(), u) { None } else { Some(u) }
}

/// Computes the R3 replacement spelling for a qualified name whose R2(a) failed.
#[allow(clippy::too_many_arguments)]
fn build_r3_spelling<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    capture: &mut dyn CaptureSource,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    qual: &NsQualChain,
    cinfo: &CtxInfo,
    expected_path: &[Vec<u8>],
    unqual_name: &[u8],
    file_path: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    // 1. Check if leading component is a namespace alias that U3 keeps valid for `home(E)`.
    if !qual.global
        && let Some(&q0) = qual.components.first()
        && let Some(q0_ent) = ctx.ast().written_refs.get(q0).entity
        && ctx.ast().decls.get(q0_ent).kind() == DeclKind::NamespaceAlias
        && let Some(alias_name) = ctx.ns_entry_name(&ctx.ast().written_refs, q0)
        && let Some(alias_target) = resolve_alias_post_target(ctx, aliases, q0_ent)?
        && expected_path.starts_with(&alias_target)
    {
        let q0_udir = written_using_directive(ctx, ctx.ast().written_refs.using_directive(q0));
        if alias_reachable_from_ctx(ctx, q0_ent, q0_udir, directives, cinfo)? {
            let alias_free = match file_path {
                Some(fp) => capture.capture_status(fp, &alias_name)? == CaptureStatus::Free,
                None => true,
            };
            if alias_free {
                let mut rel = Vec::with_capacity(1 + expected_path.len() - alias_target.len());
                rel.push(alias_name);
                rel.extend_from_slice(&expected_path[alias_target.len()..]);
                return Ok(format_qualified(false, &rel, unqual_name));
            }
        }
    }

    // 2. Check R3's leading-component drop rule (MF9): drop as many leading
    // components as `W` had dropped ONLY where the remaining first identifier
    // is not captured and names the same namespace post-image.
    if !qual.global
        && let Some(&q0) = qual.components.first()
        && let Some(q0_ent) = ctx.ast().written_refs.get(q0).entity
        && ctx.ast().decls.get(q0_ent).kind() == DeclKind::Namespace
        && written_using_directive(ctx, ctx.ast().written_refs.using_directive(q0)).is_none()
    {
        let parent_pre = parent_namespace_visible(ctx, q0_ent);
        if !parent_pre.is_empty() {
            let parent_post = apply_rule_to_visible(ctx, &parent_pre, cinfo.moves);
            let dropped_post = parent_post.len();
            if dropped_post > 0 && dropped_post < expected_path.len() {
                let ctx_post = canonical_visible_names(&cinfo.post_ns);
                let prefix = &expected_path[..dropped_post];
                let rem = &expected_path[dropped_post..];
                if ctx_post.starts_with(prefix) && prefix == parent_post.as_slice() {
                    let rem_free = match file_path {
                        Some(fp) => matches!(
                            capture.capture_status(fp, &rem[0])?,
                            CaptureStatus::Free | CaptureStatus::MergeOnly
                        ),
                        None => true,
                    };
                    if rem_free {
                        return Ok(format_qualified(false, rem, unqual_name));
                    }
                }
            }
        }
    }

    // 3. Otherwise write in full from the root, keeping a written leading `::`
    // and applying R10 when the root component is shadowed/captured.
    build_from_root_spelling(capture, expected_path, qual.global, unqual_name, file_path)
}

fn apply_rule_to_visible<L: BasisPartLoader>(
    ctx: &UnitContext<'_, '_, '_, '_, L>,
    path: &[Vec<u8>],
    moves: bool,
) -> Vec<Vec<u8>> {
    if moves && path.starts_with(&ctx.rule.from) {
        let mut out = ctx.rule.to.clone();
        out.extend_from_slice(&path[ctx.rule.from.len()..]);
        out
    } else {
        path.to_vec()
    }
}

/// Builds a full-from-root spelling under R3/R4 + R10.
fn build_from_root_spelling(
    capture: &mut dyn CaptureSource,
    full_path: &[Vec<u8>],
    keep_leading_colons: bool,
    unqual_name: &[u8],
    file_path: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    if full_path.is_empty() {
        // Global namespace entity (`::log`, `::Y`).
        return Ok(format_qualified(true, &[], unqual_name));
    }
    let leading_colons = if keep_leading_colons {
        true
    } else if let Some(fp) = file_path {
        capture.root_shadowed(fp, &full_path[0])?
            || capture.capture_status(fp, &full_path[0])? == CaptureStatus::Captured
    } else {
        false
    };
    Ok(format_qualified(leading_colons, full_path, unqual_name))
}

fn format_qualified(leading_colons: bool, path: &[Vec<u8>], unqual_name: &[u8]) -> Vec<u8> {
    let cap = (if leading_colons { 2 } else { 0 })
        + path.iter().map(|c| c.len() + 2).sum::<usize>()
        + unqual_name.len();
    let mut out = Vec::with_capacity(cap);
    if leading_colons {
        out.extend_from_slice(b"::");
    }
    for comp in path {
        out.extend_from_slice(comp);
        out.extend_from_slice(b"::");
    }
    out.extend_from_slice(unqual_name);
    out
}

/// Pin set per `09` §11.3:
/// - Qualified: `{E}` if `E` moves, else empty.
/// - Unqualified (ordinary lookup): movers among `E` and `ctx(p)`.
fn ordinary_pin_set(
    ent: &EntityInfo,
    cinfo: &CtxInfo,
    is_qualified: bool,
) -> Vec<(Digest, String)> {
    let mut map = BTreeMap::new();
    if ent.moves
        && let Some(k) = ent.unit_key
    {
        map.insert(k, ent.unit_display.clone());
    }
    if !is_qualified
        && cinfo.moves
        && let Some(k) = cinfo.unit_key
    {
        map.entry(k).or_insert_with(|| cinfo.unit_display.clone());
    }
    map.into_iter().collect()
}

fn unit_singleton(ent: &EntityInfo) -> Vec<(Digest, String)> {
    match ent.unit_key {
        Some(k) => vec![(k, ent.unit_display.clone())],
        None => Vec::new(),
    }
}

/// Checks R2(c): whether using-directive `udir` (or the paired/retargeted
/// directive U1 writes) nominates `ent`'s post-image home namespace from a
/// scope that still applies to `cinfo`.
fn directive_reaches_entity<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    directives: &mut dyn DirectiveSource,
    udir: DeclId,
    ent: &EntityInfo,
    cinfo: &CtxInfo,
) -> Result<bool, String> {
    if !directive_scope_applies(ctx, udir, cinfo)? {
        return Ok(false);
    }
    let ent_canon = canonical_visible_names(&ent.home_ns);
    let targets = directive_post_targets(ctx, directives, udir)?;
    Ok(targets.iter().any(|t| t == &ent_canon))
}

/// Whether `udir`'s enclosing scope still encloses `cinfo` post-image.
fn directive_scope_applies<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    udir: DeclId,
    cinfo: &CtxInfo,
) -> Result<bool, String> {
    let ast = ctx.ast();
    let Some(parent) = ast.decls.get(udir).ctx() else {
        return Ok(true);
    };
    match ast.decls.get(parent).kind() {
        DeclKind::Namespace => {
            let udir_post = ctx.parent_namespace_post_path(udir)?;
            let ctx_post = canonical_visible_names(&cinfo.post_ns);
            Ok(ctx_post.starts_with(&udir_post))
        }
        // TranslationUnit / function / block scope: applies globally or moves/stays with `ctx(p)`.
        _ => Ok(true),
    }
}

/// Post-image namespace path(s) nominated by `udir` under `directives` (U1).
fn directive_post_targets<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    directives: &mut dyn DirectiveSource,
    udir: DeclId,
) -> Result<Vec<Vec<Vec<u8>>>, String> {
    match directives.directive_decision(udir)? {
        DirectiveDecision::Untouched => {
            if !ctx.untouched_decl_target_reliable(udir)? {
                return Ok(Vec::new());
            }
            Ok(ctx.target_namespace_path(udir).into_iter().collect())
        }
        DirectiveDecision::Retargeted(new_target) => Ok(vec![new_target]),
        DirectiveDecision::Paired(paired_target) => {
            let mut out = Vec::with_capacity(2);
            if ctx.untouched_decl_target_reliable(udir)?
                && let Some(pre) = ctx.target_namespace_path(udir)
            {
                out.push(pre);
            }
            out.push(paired_target);
            Ok(out)
        }
    }
}

/// Checks whether a name found through a namespace-scope using-declaration
/// stays valid (`09` §7 U2).
fn using_shadow_keeps<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    using_decl: Option<DeclId>,
    ent: &EntityInfo,
    cinfo: &CtxInfo,
) -> Result<bool, String> {
    let Some(u) = using_decl else {
        return Ok(false);
    };
    // Does the using-declaration's scope still enclose `cinfo` post-image?
    if !directive_scope_applies(ctx, u, cinfo)? {
        return Ok(false);
    }
    // Fail closed when the using-declaration's target is written relative to
    // (or inside) a moved block/context or traverses an unreliable alias or
    // directive (WA3 / SF6).
    if !ctx.untouched_decl_target_reliable(u)? {
        return Ok(false);
    }
    // Before M4-R4 (U2), the using-declaration itself is untouched, so it
    // continues naming `ent` iff `ent` stays (or is outside `rule.from`).
    Ok(!ent.moves)
}

fn alias_reachable_from_ctx<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    alias_decl: DeclId,
    udir: Option<DeclId>,
    directives: &mut dyn DirectiveSource,
    cinfo: &CtxInfo,
) -> Result<bool, String> {
    if let Some(u) = udir {
        if !directive_scope_applies(ctx, u, cinfo)? {
            return Ok(false);
        }
        let alias_ns = ctx.parent_namespace_post_path(alias_decl)?;
        let targets = directive_post_targets(ctx, directives, u)?;
        return Ok(targets.iter().any(|t| t == &alias_ns));
    }
    let ast = ctx.ast();
    let Some(parent) = ast.decls.get(alias_decl).ctx() else {
        return Ok(true);
    };
    match ast.decls.get(parent).kind() {
        DeclKind::Namespace => {
            let alias_post = ctx.parent_namespace_post_path(alias_decl)?;
            let ctx_post = canonical_visible_names(&cinfo.post_ns);
            Ok(ctx_post.starts_with(&alias_post))
        }
        // TranslationUnit / block-scope alias: visible globally or moves/stays with its function.
        _ => Ok(true),
    }
}

fn resolve_alias_post_target<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    aliases: &mut dyn AliasSource,
    alias_decl: DeclId,
) -> Result<Option<Vec<Vec<u8>>>, String> {
    if let Some(t) = aliases.alias_post_target(alias_decl)? {
        return Ok(Some(t));
    }
    if !ctx.untouched_decl_target_reliable(alias_decl)? {
        return Ok(None);
    }
    Ok(ctx.target_namespace_path(alias_decl))
}

fn parent_namespace_visible<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    decl: DeclId,
) -> Vec<Vec<u8>> {
    let parent = ctx.ast().decls.get(decl).ctx();
    let Some(p) = parent else { return Vec::new() };
    let Some(ns) = ctx.nearest_namespace(p) else { return Vec::new() };
    let segs = ctx.namespace_segments(ns);
    canonical_visible_names(&segs)
}

fn is_local_decl<L: BasisPartLoader>(ctx: &UnitContext<'_, '_, '_, '_, L>, decl: DeclId) -> bool {
    let ast = ctx.ast();
    let node = ast.decls.get(decl);
    match node.kind() {
        DeclKind::TemplateTypeParm
        | DeclKind::NonTypeTemplateParm
        | DeclKind::TemplateTemplateParm
        | DeclKind::ParmVar
        | DeclKind::ImplicitParam
        | DeclKind::ContractResultName
        | DeclKind::Label => return true,
        _ => {}
    }
    let mut cur = node.ctx();
    for _ in 0..256 {
        let Some(c) = cur else { return false };
        match ast.decls.get(c).kind() {
            DeclKind::TranslationUnit | DeclKind::Namespace => return false,
            DeclKind::CXXRecord
            | DeclKind::ClassTemplateSpecialization
            | DeclKind::ClassTemplatePartialSpecialization
            | DeclKind::Function
            | DeclKind::CXXMethod
            | DeclKind::CXXConstructor
            | DeclKind::CXXDestructor
            | DeclKind::CXXConversion
            | DeclKind::CXXDeductionGuide
            | DeclKind::RequiresExprBody
            | DeclKind::Enum => return true,
            _ => cur = ast.decls.get(c).ctx(),
        }
    }
    false
}

fn site_file_path_of<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    loc: slip_kiln::kiln::source::Loc,
) -> Option<Vec<u8>> {
    if !loc.is_valid() {
        return None;
    }
    let exp = if loc.is_macro() { ctx.sm().expansion_loc(loc) } else { loc };
    let (file, _) = ctx.sm().offset_of(exp)?;
    ctx.file_path(file)
}
