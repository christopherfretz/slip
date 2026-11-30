//! Rule evaluation for ordinary lookup (R1, R2(0), R2(a)–(d), R3, R4, R7, R8,
//! R12) and the dependent interim (R9 `refuse(dependent)`).

use std::collections::BTreeMap;
use std::rc::Rc;

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::WrittenRefId;
use slip_kiln::kiln::source::Span;
use slip_kiln::written::{Lookup, Role};
use slip_model::Digest;
use slip_model::edits::{Piece, Reason, tiers};
use slip_model::migrate::BasisPartLoader;

use super::context::{
    CtxInfo, EntityInfo, NsQualChain, UnitContext, canonical_visible_names, visible_names,
};
use super::tiers::{
    WholeNamePlacement, classify_whole_name, existing_range_bytes, keep_vote_site,
    macro_body_qualifier_keeps, refusal_anchor, whole_name_span, written_unqual_bytes,
    written_unqual_slice,
};
use super::{
    AliasSource, CaptureSource, CaptureStatus, Decision, DependentRefInput, DirectiveDecision,
    DirectiveSource, Refusal, Replacement, ResolvedRefInput,
};

/// Returns `true` iff `role` is owned by another package (M4-R2 operators/UDLs,
/// M4-R4 directives/usings/aliases).
pub(crate) fn is_other_package_role(role: Role) -> bool {
    matches!(
        role,
        Role::Operator
            | Role::UdSuffix
            | Role::UsingDirective
            | Role::UsingDecl
            | Role::NamespaceAlias
    )
}

/// Evaluates R1, R2(0), R2(a)–(d), R3, R4, R7, R8 and R12 on one resolved
/// written reference.
#[allow(clippy::too_many_lines)]
pub(crate) fn eval_resolved<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    capture: &mut dyn CaptureSource,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    input: &ResolvedRefInput,
) -> Result<Decision, String> {
    if is_other_package_role(input.role) {
        return Ok(Decision::NotApplicable);
    }
    // Pure namespace / namespace-alias `Role::Nns` entries are qualifier
    // components owned by the reference they qualify (R3, R12); never edited
    // independently. Non-namespace `Role::Nns` entries (classes, enums,
    // templates, typedefs — e.g. `legacy::C` in `legacy::C::f()`, `Traits` in
    // `Traits<Mine>::v`) ARE evaluated as written references in their own right.
    if input.role == Role::Nns
        && matches!(
            ctx.ast().decls.get(input.referent).kind(),
            DeclKind::Namespace | DeclKind::NamespaceAlias
        )
    {
        return Ok(Decision::NotApplicable);
    }
    // ADL-only calls belong to M4-R2 (R6a).
    if input.how == Lookup::Adl {
        return Ok(Decision::NotApplicable);
    }

    let qual = ctx.ns_qualifier_chain(input.id);
    let whole_span = whole_name_span(ctx, &qual, input.name);

    // ------------------------------------------------------------------
    // R1 & R11 (read-only): Read-only files (and per-inclusion read-only
    // readings) are never edited. Tested BEFORE R12 (`09` §6.2 R1, R11, R12;
    // WP-178).
    // ------------------------------------------------------------------
    let (is_ro, site_file) = ctx.loc_read_only_and_file(whole_span.lo);
    if is_ro {
        if input.found_in.is_local()
            || matches!(input.how, Lookup::Member | Lookup::Injected | Lookup::Builtin)
        {
            return Ok(Decision::Skip);
        }
        let ent = ctx.entity_info(input.referent)?;
        if ent.moves {
            let (file, lo, hi, tier, macro_site) = refusal_anchor(ctx, whole_span, tiers::T0);
            let pins = unit_singleton(&ent);
            return Ok(Decision::Refuse(Refusal {
                file,
                lo,
                hi,
                reason: Reason::NotOwned,
                subjects: pins.clone(),
                pins,
                tier,
                macro_site,
            }));
        }
        // R11 read-only arrival (`09` §6.2 R11): a non-global reference in a
        // non-moving context whose chain already contains `--to`, found outside
        // `--to`, whose first identifier matches movers arriving on that chain
        // in some observer of this file -> `refuse(not_owned)` pinning those movers.
        if !qual.global && !ent.under_to {
            let cinfo = ctx.ctx_info(input.enclosing)?;
            if !cinfo.moves && cinfo.in_dest_chain {
                let site_file_path = site_file.and_then(|f| ctx.file_path_rc(f));
                if let Some(fp) = site_file_path.as_deref() {
                    let arrival_pins =
                        matching_arrival_pins(ctx, capture, &qual, input.name, &cinfo, fp)?;
                    if !arrival_pins.is_empty() {
                        let (file, lo, hi, tier, macro_site) =
                            refusal_anchor(ctx, whole_span, tiers::T0);
                        return Ok(Decision::Refuse(Refusal {
                            file,
                            lo,
                            hi,
                            reason: Reason::NotOwned,
                            subjects: arrival_pins.clone(),
                            pins: arrival_pins,
                            tier,
                            macro_site,
                        }));
                    }
                }
            }
        }
        return Ok(Decision::Skip);
    }

    // ------------------------------------------------------------------
    // R2(0): Local scope exemption FIRST — NO capture test, NO side test
    // (`09` §6.2 R2(0); review 1 MF1 / s11).
    // ------------------------------------------------------------------
    if input.found_in.is_local() {
        let cinfo = ctx.ctx_info(input.enclosing)?;
        let ast = ctx.unit.ast();
        let of_interest = cinfo.under_from || ctx.ns_cache.under_from(ast, input.referent);
        let vote = if of_interest { keep_vote_site(ctx, &qual, input.name) } else { None };
        let macro_keeps = if qual.components.is_empty() {
            Vec::new()
        } else {
            macro_body_qualifier_keeps(ctx, &qual)
        };
        return Ok(Decision::Keep { vote, macro_keeps });
    }

    // ------------------------------------------------------------------
    // R2(d): Member, Injected, Builtin (`Member` and `Injected` are already
    // `found_in.is_local()` above; `Builtin` has namespace `tu`).
    // ------------------------------------------------------------------
    if matches!(input.how, Lookup::Member | Lookup::Injected | Lookup::Builtin) {
        let cinfo = ctx.ctx_info(input.enclosing)?;
        let vote = if cinfo.under_from { keep_vote_site(ctx, &qual, input.name) } else { None };
        return Ok(Decision::Keep { vote, macro_keeps: Vec::new() });
    }

    let ent = ctx.entity_info(input.referent)?;
    let cinfo = ctx.ctx_info(input.enclosing)?;

    let site_file_path = site_file.and_then(|f| ctx.file_path_rc(f));
    let (first_captured, first_of_interest, arrival_pins) = check_first_identifier(
        ctx,
        capture,
        &qual,
        input.name,
        site_file_path.as_deref(),
        Some(&ent),
        &cinfo,
    )?;
    let of_interest = ent.under_from || cinfo.under_from || first_of_interest;

    let is_qualified = !qual.components.is_empty() || qual.global;
    if is_qualified {
        eval_qualified(
            ctx,
            capture,
            directives,
            aliases,
            input,
            &qual,
            &ent,
            &cinfo,
            site_file_path.as_deref(),
            first_captured,
            &arrival_pins,
            of_interest,
        )
    } else {
        eval_unqualified(
            ctx,
            capture,
            directives,
            input,
            &qual,
            &ent,
            &cinfo,
            site_file_path.as_deref(),
            first_captured,
            &arrival_pins,
            of_interest,
        )
    }
}

/// Qualified names: R2(a) and R3.
#[allow(clippy::too_many_arguments)]
fn eval_qualified<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    capture: &mut dyn CaptureSource,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    input: &ResolvedRefInput,
    qual: &NsQualChain,
    ent: &EntityInfo,
    cinfo: &CtxInfo,
    file_path: Option<&[u8]>,
    first_captured: bool,
    arrival_pins: &[(Digest, String)],
    of_interest: bool,
) -> Result<Decision, String> {
    let written_inline = ctx.written_inline_ns(qual);
    let owned_expected;
    let expected_path: &[Vec<u8>] = match &written_inline {
        None => &ent.home_visible,
        Some(wi) => {
            owned_expected = visible_names(&ent.home_ns, Some(wi));
            &owned_expected
        }
    };

    // R2(a): first identifier not captured AND every namespace component of
    // the qualifier still names the namespace on `home(E)`'s path post-image.
    if !first_captured
        && qual_matches_post_image(
            ctx,
            directives,
            aliases,
            qual,
            input.using_directive,
            ent,
            cinfo,
            expected_path,
        )?
    {
        let vote = if of_interest { keep_vote_site(ctx, qual, input.name) } else { None };
        let macro_keeps = macro_body_qualifier_keeps(ctx, qual);
        return Ok(Decision::Keep { vote, macro_keeps });
    }

    // R3: respell the qualifier by `home(E)`'s path.
    let Some(unqual_name) = written_unqual_bytes(ctx.sm(), input.name) else {
        return Ok(Decision::Skip);
    };
    let text = build_r3_spelling(
        ctx,
        capture,
        directives,
        aliases,
        qual,
        cinfo,
        expected_path,
        &unqual_name,
        file_path,
    )?;

    Ok(finish_edit(ctx, qual, input.name, ent, cinfo, text, true, arrival_pins, of_interest))
}

/// Unqualified names: R2(b), R2(c), using-shadow, and R4.
#[allow(clippy::too_many_arguments)]
fn eval_unqualified<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    capture: &mut dyn CaptureSource,
    directives: &mut dyn DirectiveSource,
    input: &ResolvedRefInput,
    qual: &NsQualChain,
    ent: &EntityInfo,
    cinfo: &CtxInfo,
    file_path: Option<&[u8]>,
    first_captured: bool,
    arrival_pins: &[(Digest, String)],
    of_interest: bool,
) -> Result<Decision, String> {
    if !first_captured {
        // R2(c): found through a written using-directive `U` (ignore implicit
        // directives synthesized by the compiler for unnamed/inline namespaces,
        // which move with their enclosing namespace under R2(b)).
        if let Some(udir) = written_using_directive(ctx, input.using_directive) {
            if directive_reaches_entity(ctx, directives, udir, ent, cinfo)? {
                let vote = if of_interest { keep_vote_site(ctx, qual, input.name) } else { None };
                return Ok(Decision::Keep { vote, macro_keeps: Vec::new() });
            }
        } else if let Some(shadow) = input.using_shadow {
            // Found through a namespace-scope using-declaration (U2).
            if using_shadow_keeps(ctx, shadow.using_decl, ent, cinfo)? {
                let vote = if of_interest { keep_vote_site(ctx, qual, input.name) } else { None };
                return Ok(Decision::Keep { vote, macro_keeps: Vec::new() });
            }
        } else {
            // R2(b): found by unqualified lookup in an enclosing namespace:
            // kept iff `E` is not under `rule.from`, or `E` and `ctx(p)` end
            // on the same side (both move or both stay).
            if !ent.under_from || ent.moves == cinfo.moves {
                let vote = if of_interest { keep_vote_site(ctx, qual, input.name) } else { None };
                return Ok(Decision::Keep { vote, macro_keeps: Vec::new() });
            }
            // For `Lookup::Both`, if ordinary lookup failed, ADL might still
            // find `E` — owned by M4-R2 (R6a).
            if input.how == Lookup::Both {
                return Ok(Decision::NotApplicable);
            }
        }
    }

    // R4: always from the root, named non-inline namespaces only (never relative).
    let Some(unqual_name) = written_unqual_bytes(ctx.sm(), input.name) else {
        return Ok(Decision::Skip);
    };
    let text =
        build_from_root_spelling(capture, &ent.home_visible, false, &unqual_name, file_path)?;

    Ok(finish_edit(ctx, qual, input.name, ent, cinfo, text, false, arrival_pins, of_interest))
}

/// Evaluates R1, R2, and the R9 interim (`refuse(dependent)`) on one dependent
/// written name (`09` §6.2 R9, §11.3, §20 ruling 6).
#[allow(clippy::too_many_lines)]
pub(crate) fn eval_dependent<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    capture: &mut dyn CaptureSource,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    input: &DependentRefInput<'_>,
) -> Result<Decision, String> {
    if is_other_package_role(input.role) || input.unresolved {
        return Ok(Decision::NotApplicable);
    }
    let qual = ctx.ns_qualifier_chain(input.id);
    let whole_span = whole_name_span(ctx, &qual, input.name);
    let is_ro = ctx.is_read_only_loc(whole_span.lo);
    let cinfo = ctx.ctx_info(input.enclosing)?;

    let Some(found_set) = input.found_at_def else {
        // No definition-context lookup (e.g. `t.m()`, `T::type`, `Mine<T>::k`):
        // needs no edit -> kept (`09` §6.2 R9).
        if is_ro {
            return Ok(Decision::Skip);
        }
        let vote = if cinfo.under_from { keep_vote_site(ctx, &qual, input.name) } else { None };
        let macro_keeps = if qual.components.is_empty() {
            Vec::new()
        } else {
            macro_body_qualifier_keeps(ctx, &qual)
        };
        return Ok(Decision::Keep { vote, macro_keeps });
    };

    if found_set.decls.is_empty() {
        // Empty found set (e.g. ADL-only name in requires-expression, `s08`):
        // needs no edit -> kept (`09` §6.2 R9).
        if is_ro {
            return Ok(Decision::Skip);
        }
        let vote = if cinfo.under_from { keep_vote_site(ctx, &qual, input.name) } else { None };
        return Ok(Decision::Keep { vote, macro_keeps: Vec::new() });
    }

    let site_file_path = site_file_path_of(ctx, whole_span.lo);
    let (first_captured, first_of_interest, _) = if is_ro {
        (false, false, Vec::new())
    } else {
        check_first_identifier(
            ctx,
            capture,
            &qual,
            input.name,
            site_file_path.as_deref(),
            None,
            &cinfo,
        )?
    };

    let is_qualified = !qual.components.is_empty() || qual.global;
    let written_inline = ctx.written_inline_ns(&qual);

    let mut needs_edit = false;
    let mut any_member_under_from = false;
    let mut found_movers: BTreeMap<Digest, String> = BTreeMap::new();
    let mut fallback_subjects: BTreeMap<Digest, String> = BTreeMap::new();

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
        // Skip local-scope elements (class members, local vars, template params):
        // R2(0) keeps them unconditionally.
        if is_local_decl(ctx, decl) {
            continue;
        }
        let ent = ctx.entity_info(decl)?;
        if ent.under_from {
            any_member_under_from = true;
        }
        if let Some(k) = ent.unit_key {
            fallback_subjects.entry(k).or_insert_with(|| ent.unit_display.clone());
            if ent.moves {
                found_movers.entry(k).or_insert_with(|| ent.unit_display.clone());
            }
        }

        if is_ro {
            // R1 in a read-only file: needs an edit iff any found member moves.
            if ent.moves {
                needs_edit = true;
            }
            continue;
        }

        let member_ok = if first_captured {
            false
        } else if is_qualified {
            let owned_expected;
            let expected_path: &[Vec<u8>] = match &written_inline {
                None => &ent.home_visible,
                Some(wi) => {
                    owned_expected = visible_names(&ent.home_ns, Some(wi));
                    &owned_expected
                }
            };
            qual_matches_post_image(
                ctx,
                directives,
                aliases,
                &qual,
                udir,
                &ent,
                &cinfo,
                expected_path,
            )?
        } else if let Some(u) = written_using_directive(ctx, udir) {
            directive_reaches_entity(ctx, directives, u, &ent, &cinfo)?
        } else if found_decl != decl {
            let using_decl = ctx.ast().shadow_using(found_decl);
            using_shadow_keeps(ctx, using_decl, &ent, &cinfo)?
        } else {
            !ent.under_from || ent.moves == cinfo.moves
        };

        if !member_ok {
            needs_edit = true;
        }
    }

    if !needs_edit {
        if is_ro {
            return Ok(Decision::Skip);
        }
        let of_interest = any_member_under_from || cinfo.under_from || first_of_interest;
        let vote = if of_interest { keep_vote_site(ctx, &qual, input.name) } else { None };
        let macro_keeps = if qual.components.is_empty() {
            Vec::new()
        } else {
            macro_body_qualifier_keeps(ctx, &qual)
        };
        return Ok(Decision::Keep { vote, macro_keeps });
    }

    // Needs an edit!
    // Pin set per `09` §6.2 R9 & §11.3 (WP-178 ruling 6):
    // - Qualified: movers of the found set.
    // - Unqualified (interim `dependent`): movers of the found set AND `ctx(p)`
    //   if `ctx(p)` moves.
    let mut pin_map = found_movers;
    if !is_qualified
        && cinfo.moves
        && let Some(ck) = cinfo.unit_key
    {
        pin_map.entry(ck).or_insert_with(|| cinfo.unit_display.clone());
    }
    let pins: Vec<(Digest, String)> = pin_map.into_iter().collect();
    let subjects = if !pins.is_empty() {
        pins.clone()
    } else if let Some(ck) = cinfo.unit_key {
        vec![(ck, cinfo.unit_display.clone())]
    } else {
        fallback_subjects.into_iter().collect()
    };

    let reason = if is_ro { Reason::NotOwned } else { Reason::Dependent };
    let (file, lo, hi, tier, macro_site) = refusal_anchor(ctx, whole_span, tiers::T0);
    Ok(Decision::Refuse(Refusal { file, lo, hi, reason, subjects, pins, tier, macro_site }))
}

// ---------------------------------------------------------------------------
// Helpers

/// Extracts the first identifier bytes of `W` (if not leading `::`).
fn first_ident_bytes<L: BasisPartLoader>(
    ctx: &UnitContext<'_, '_, '_, '_, L>,
    qual: &NsQualChain,
    name: Span,
) -> Option<Vec<u8>> {
    if qual.global {
        return None;
    }
    if let Some(&q0) = qual.components.first() {
        ctx.ns_entry_name(&ctx.ast().written_refs, q0)
    } else {
        written_unqual_bytes(ctx.sm(), name)
    }
}

/// Returns the sorted `(unit_key, display_name)` list of moving units arriving
/// on `cinfo.dest_chain_ns` with the first identifier of `W` (`09` §6.2 R11).
fn matching_arrival_pins<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    capture: &mut dyn CaptureSource,
    qual: &NsQualChain,
    name: Span,
    cinfo: &CtxInfo,
    file_path: &[u8],
) -> Result<Vec<(Digest, String)>, String> {
    let Some(ident) = first_ident_bytes(ctx, qual, name) else {
        return Ok(Vec::new());
    };
    let Some(movers) = capture.arrival_movers(file_path, &ident)? else {
        return Ok(Vec::new());
    };
    let mut map: BTreeMap<Digest, String> = BTreeMap::new();
    for m in movers {
        if cinfo.dest_chain_ns.iter().any(|ns| ns.starts_with(&m.post_ns)) {
            let disp = ctx.unit_display_by_key(&m.unit);
            map.entry(m.unit).or_insert(disp);
        }
    }
    Ok(map.into_iter().collect())
}

/// Outcome of checking the first identifier against `capture(F)`:
/// `(is_captured, is_of_interest, arrival_pins)`.
type FirstIdentCheck = (bool, bool, Vec<(Digest, String)>);

/// Checks the first identifier of `W` against `capture(F)` (`09` §2, §6.2 R2,
/// R5, R11). Returns `(is_captured, is_of_interest, arrival_pins)`.
#[allow(clippy::too_many_arguments)]
fn check_first_identifier<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    capture: &mut dyn CaptureSource,
    qual: &NsQualChain,
    name: Span,
    file_path: Option<&[u8]>,
    ent: Option<&EntityInfo>,
    cinfo: &CtxInfo,
) -> Result<FirstIdentCheck, String> {
    if qual.global {
        // Leading `::` has no first identifier (`09` §2).
        return Ok((false, false, Vec::new()));
    }
    let Some(fp) = file_path else {
        return Ok((false, false, Vec::new()));
    };

    // R5 (capture in the new chain) applies ONLY when `ctx(p)` moves (`09` §6.2 R5).
    // When `!cinfo.moves`, `ctx(p)` stays on its pre-image chain, so only R11
    // arrivals (when `cinfo.in_dest_chain && !ent.under_to`) can capture `W`.
    if !cinfo.moves {
        if cinfo.in_dest_chain && ent.is_none_or(|e| !e.under_to) {
            let arrival_pins = matching_arrival_pins(ctx, capture, qual, name, cinfo, fp)?;
            let captured = !arrival_pins.is_empty();
            return Ok((captured, captured, arrival_pins));
        }
        return Ok((false, false, Vec::new()));
    }

    let status = if let Some(&q0) = qual.components.first() {
        let table = &ctx.ast().written_refs;
        if let Some(ident) = ctx.ns_entry_name_slice(table, q0) {
            capture.capture_status(fp, ident)?
        } else if let Some(ident) = ctx.ns_entry_name(table, q0) {
            capture.capture_status(fp, &ident)?
        } else {
            return Ok((false, false, Vec::new()));
        }
    } else if let Some(ident) = written_unqual_slice(ctx.sm(), name) {
        capture.capture_status(fp, ident)?
    } else {
        return Ok((false, false, Vec::new()));
    };

    if let Some(&q0) = qual.components.first() {
        let captured = match status {
            CaptureStatus::Free | CaptureStatus::Arrival => false,
            CaptureStatus::MergeOnly => {
                let q0_ent = ctx.ast().written_refs.get(q0).entity;
                let is_merging_ns = q0_ent.is_some_and(|e| ctx.is_merging_namespace(e));
                !is_merging_ns
            }
            CaptureStatus::Captured => true,
        };
        Ok((captured, status != CaptureStatus::Free, Vec::new()))
    } else {
        let captured = matches!(status, CaptureStatus::MergeOnly | CaptureStatus::Captured);
        Ok((captured, status != CaptureStatus::Free, Vec::new()))
    }
}

/// Checks R2(a): whether every namespace component in `qual` resolves post-image
/// to the namespace on `home(E)`'s path (`expected_path`).
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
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
    type QualComp = (WrittenRefId, Option<DeclId>, Option<DeclId>, Option<Vec<u8>>);
    if qual.components.is_empty() {
        // Global `::name`: if found through a written using-directive in global scope,
        // delegate to R2(c); otherwise matches iff `expected_path` is empty.
        if let Some(udir) = written_using_directive(ctx, final_udir) {
            return directive_reaches_entity(ctx, directives, udir, ent, cinfo);
        }
        return Ok(expected_path.is_empty());
    }

    // Fast path (zero allocation): single top-level namespace qualifier with no
    // written using-directives (e.g. `legacy::foo` or `acme::bar`).
    if qual.components.len() == 1 && written_using_directive(ctx, final_udir).is_none() {
        let q0 = qual.components[0];
        let table = &ctx.ast().written_refs;
        if let Some(q0_ent) = table.get(q0).entity
            && ctx.ast().decls.get(q0_ent).kind() == DeclKind::Namespace
            && written_using_directive(ctx, table.using_directive(q0)).is_none()
            && ctx
                .ast()
                .decls
                .get(q0_ent)
                .ctx()
                .is_none_or(|p| ctx.ast().decls.get(p).kind() == DeclKind::TranslationUnit)
            && let Some(q0_name) = ctx.ns_entry_name_slice(table, q0)
        {
            return Ok(expected_path.len() == 1 && expected_path[0].as_slice() == q0_name);
        }
    }

    // Gather component metadata before mutable calls on `ctx`.
    let comps: Vec<QualComp> = {
        let table = &ctx.ast().written_refs;
        qual.components
            .iter()
            .map(|&qid| {
                let e = table.get(qid);
                (qid, e.entity, table.using_directive(qid), ctx.ns_entry_name(table, qid))
            })
            .collect()
    };

    let mut resolved_candidates: Vec<Vec<Vec<u8>>> = Vec::new();
    let (q0_id, q0_ent_opt, q0_udir, q0_name_opt) = &comps[0];
    let Some(q0_ent) = *q0_ent_opt else { return Ok(false) };
    let Some(q0_name) = q0_name_opt else { return Ok(false) };
    let q0_kind = ctx.ast().decls.get(q0_ent).kind();

    if q0_kind == DeclKind::NamespaceAlias {
        // Check alias reachability from `cinfo` post-image (unless globally qualified).
        if !qual.global && !alias_reachable_from_ctx(ctx, q0_ent, *q0_udir, directives, cinfo)? {
            return Ok(false);
        }
        let target = resolve_alias_post_target(ctx, aliases, q0_ent)?;
        let Some(t) = target else { return Ok(false) };
        resolved_candidates.push(t);
    } else if q0_kind == DeclKind::Namespace {
        if qual.global {
            resolved_candidates.push(vec![q0_name.clone()]);
        } else if let Some(udir) = written_using_directive(ctx, *q0_udir) {
            // First component found through a using-directive `udir` (R2(c)).
            if !directive_scope_applies(ctx, udir, cinfo)? {
                return Ok(false);
            }
            for nom in directive_post_targets(ctx, directives, udir)? {
                let mut p = nom;
                p.push(q0_name.clone());
                resolved_candidates.push(p);
            }
        } else {
            // Unqualified lookup of `q0` from `cinfo`: find `q0`'s pre-image parent namespace.
            let parent_pre = parent_namespace_visible(ctx, q0_ent);
            if parent_pre.is_empty() {
                resolved_candidates.push(vec![q0_name.clone()]);
            } else {
                let parent_post = apply_rule_to_visible(ctx, &parent_pre, cinfo.moves);
                if cinfo.pre_visible.starts_with(&parent_pre)
                    && cinfo.post_visible.starts_with(&parent_post)
                {
                    let mut p = parent_post;
                    p.push(q0_name.clone());
                    resolved_candidates.push(p);
                } else {
                    let _ = q0_id;
                    return Ok(false);
                }
            }
        }
    } else {
        return Ok(false);
    }

    // Follow remaining components `comps[1..]`.
    for (_, ent_opt, _, name_opt) in &comps[1..] {
        let Some(comp_ent) = *ent_opt else { return Ok(false) };
        let Some(comp_name) = name_opt else { return Ok(false) };
        let kind = ctx.ast().decls.get(comp_ent).kind();
        if kind == DeclKind::NamespaceAlias {
            let alias_parent = parent_namespace_post_path(ctx, comp_ent)?;
            let Some(target) = resolve_alias_post_target(ctx, aliases, comp_ent)? else {
                return Ok(false);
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
            return Ok(false);
        }
    }

    if let Some(udir) = written_using_directive(ctx, final_udir) {
        // Qualified name whose final lookup went through a written using-directive in the qualifier's namespace.
        if !directive_scope_applies(ctx, udir, cinfo)? {
            return Ok(false);
        }
        let targets = directive_post_targets(ctx, directives, udir)?;
        let ent_canon = canonical_visible_names(&ent.home_ns);
        let udir_parent = parent_namespace_post_path(ctx, udir)?;
        return Ok(resolved_candidates.iter().any(|c| c == &udir_parent)
            && targets.iter().any(|t| t == &ent_canon));
    }

    Ok(resolved_candidates.iter().any(|c| c.as_slice() == expected_path))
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
        && ctx
            .ast()
            .decls
            .get(q0_ent)
            .ctx()
            .is_some_and(|p| ctx.ast().decls.get(p).kind() != DeclKind::TranslationUnit)
    {
        let parent_pre = parent_namespace_visible(ctx, q0_ent);
        if !parent_pre.is_empty() {
            let parent_post = apply_rule_to_visible(ctx, &parent_pre, cinfo.moves);
            let dropped_post = parent_post.len();
            if dropped_post > 0 && dropped_post < expected_path.len() {
                let prefix = &expected_path[..dropped_post];
                let rem = &expected_path[dropped_post..];
                if cinfo.post_visible.starts_with(prefix) && prefix == parent_post.as_slice() {
                    let rem_free = match file_path {
                        Some(fp) => matches!(
                            capture.capture_status(fp, &rem[0])?,
                            CaptureStatus::Free | CaptureStatus::MergeOnly | CaptureStatus::Arrival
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
        // R10: `full_path[0]` is a TOP-LEVEL root namespace, never a nested
        // merging namespace under `--to`, so BOTH `Captured` and `MergeOnly`
        // (e.g. `acme::detail` capturing top-level `::detail::g()`) require `::`!
        capture.root_shadowed(fp, &full_path[0])?
            || matches!(
                capture.capture_status(fp, &full_path[0])?,
                CaptureStatus::Captured | CaptureStatus::MergeOnly
            )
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

/// Places a computed replacement `text` via R12/R8, producing `Decision::Replace`
/// with one `Piece::Spelled`, `Decision::Keep` if the bytes already match, or
/// `Decision::Refuse` with the §11.3 pin set.
#[allow(clippy::too_many_arguments)]
fn finish_edit<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    qual: &NsQualChain,
    name: Span,
    ent: &EntityInfo,
    cinfo: &CtxInfo,
    text: Vec<u8>,
    is_qualified: bool,
    arrival_pins: &[(Digest, String)],
    of_interest: bool,
) -> Decision {
    let whole_span = whole_name_span(ctx, qual, name);
    match classify_whole_name(ctx, qual, name) {
        WholeNamePlacement::Editable { file, lo, hi, tier, macro_site } => {
            if existing_range_bytes(ctx.sm(), file, lo, hi) == Some(text.as_slice()) {
                let vote =
                    of_interest.then_some(super::KeepSite { file, lo, hi, tier, macro_site });
                let macro_keeps = if qual.components.is_empty() {
                    Vec::new()
                } else {
                    macro_body_qualifier_keeps(ctx, qual)
                };
                return Decision::Keep { vote, macro_keeps };
            }
            let mut pins = ordinary_pin_set(ent, cinfo, is_qualified);
            if pins.is_empty() && !arrival_pins.is_empty() {
                pins = arrival_pins.to_vec();
            }
            let Some(spelled_key) = ent.origin_key else {
                // Entity has no digest key: cannot emit a valid `spelled(K, text)`
                // obligation -> fail closed with refusal.
                let (rfile, rlo, rhi, rtier, rmacro) = refusal_anchor(ctx, whole_span, tier);
                let subjects = edit_subjects(ent, cinfo, &pins);
                return Decision::Refuse(Refusal {
                    file: rfile,
                    lo: rlo,
                    hi: rhi,
                    reason: Reason::NotPlain,
                    subjects,
                    pins,
                    tier: rtier,
                    macro_site: rmacro,
                });
            };
            let subjects = edit_subjects(ent, cinfo, &pins);
            Decision::Replace(Replacement {
                file,
                lo,
                hi,
                piece: Piece::Spelled { key: spelled_key, text },
                subjects,
                tier,
                macro_site,
            })
        }
        WholeNamePlacement::Uneditable { reason, tier } => {
            let (file, lo, hi, anc_tier, macro_site) = refusal_anchor(ctx, whole_span, tier);
            let mut pins = ordinary_pin_set(ent, cinfo, is_qualified);
            if pins.is_empty() && !arrival_pins.is_empty() {
                pins = arrival_pins.to_vec();
            }
            let subjects = edit_subjects(ent, cinfo, &pins);
            Decision::Refuse(Refusal {
                file,
                lo,
                hi,
                reason,
                subjects,
                pins,
                tier: anc_tier,
                macro_site,
            })
        }
    }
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

fn edit_subjects(
    ent: &EntityInfo,
    cinfo: &CtxInfo,
    pins: &[(Digest, String)],
) -> Vec<(Digest, String)> {
    if !pins.is_empty() {
        return pins.to_vec();
    }
    let mut map = BTreeMap::new();
    if let Some(k) = ent.unit_key {
        map.insert(k, ent.unit_display.clone());
    }
    if let Some(k) = cinfo.unit_key {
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
            let udir_post = parent_namespace_post_path(ctx, udir)?;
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
    let pre = ctx.target_namespace_path(udir).unwrap_or_default();
    match directives.directive_decision(udir)? {
        DirectiveDecision::Untouched => Ok(vec![pre]),
        DirectiveDecision::Retargeted(new_target) => Ok(vec![new_target]),
        DirectiveDecision::Paired(paired_target) => Ok(vec![pre, paired_target]),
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
        let alias_ns = parent_namespace_post_path(ctx, alias_decl)?;
        let targets = directive_post_targets(ctx, directives, u)?;
        return Ok(targets.iter().any(|t| t == &alias_ns));
    }
    let ast = ctx.ast();
    let Some(parent) = ast.decls.get(alias_decl).ctx() else {
        return Ok(true);
    };
    match ast.decls.get(parent).kind() {
        DeclKind::Namespace => {
            let alias_post = parent_namespace_post_path(ctx, alias_decl)?;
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

fn parent_namespace_post_path<L: BasisPartLoader>(
    ctx: &mut UnitContext<'_, '_, '_, '_, L>,
    decl: DeclId,
) -> Result<Vec<Vec<u8>>, String> {
    let parent = ctx.ast().decls.get(decl).ctx();
    let Some(p) = parent else { return Ok(Vec::new()) };
    let Some(ns) = ctx.nearest_namespace(p) else { return Ok(Vec::new()) };
    let pre = ctx.namespace_segments(ns);
    let moves = if super::context::segs_start_with(&pre, &ctx.rule.from) {
        ctx.block_moves(ns)?
    } else {
        false
    };
    let post = if moves {
        let mut out = ctx.rule.to.clone();
        let tail = canonical_visible_names(&pre[ctx.rule.from.len()..]);
        out.extend(tail);
        out
    } else {
        canonical_visible_names(&pre)
    };
    Ok(post)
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
) -> Option<Rc<[u8]>> {
    if !loc.is_valid() {
        return None;
    }
    let exp = if loc.is_macro() { ctx.sm().expansion_loc(loc) } else { loc };
    let (file, _) = ctx.sm().offset_of(exp)?;
    ctx.file_path_rc(file)
}
