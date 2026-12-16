//! Plan-time certification for released dependent call and operator sites
//! (Unit 2: selected-route ties replacing blanket kind-35 same-side coupling).
//!
//! When lift mode is active (`BASIS_EXT_DEPENDENT_SITES`), each split dependent
//! unqualified call or operator site not already reinstated is certified by
//! Kiln's `dependent_site_admissible` under the round's real `RequalSession`:
//! - `Ok(DependentLost)`: site stays released and lost definition candidates
//!   are counted/reported (except an unwitnessed named call with `Dependent`
//!   reach that loses its entire definition set, which reinstates).
//! - `Err(SelectedLost { selected })`: emits a narrow 2-way tie note
//!   (`dep_tie:<holder>:<selected>`) instead of coupling the whole family.
//! - `Err(Gained | GainedExisting | AdlGained | ShapeChanged | RewriteTargetChanged | TemplateIdBasis)`:
//!   refuses with `Reason::DependentSiteRefused` pinning the holder.
//! - `Err(NoEvidence(reason))`: emits a reinstate note (`dep_reinstate:<tag>`)
//!   so the next fold keeps blanket kind-35 rows for that site only.

use std::collections::{BTreeMap, HashSet};

use slip_digest::display_name;
use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{
    REF_GROUP, RefLookup, RefQualifier, RefRole, SelectionCoverage, WrittenRefId,
};
use slip_kiln::kiln::requal::{
    AdlScope, DependentSiteRefusal, NoEvidenceReason, TemplateIdObserver, dependent_site_admissible,
};
use slip_kiln::kiln::source::FileId;
use slip_model::edits::{Reason, tiers};
use slip_model::migrate::{
    BASIS_EXT_DEPENDENT_SITES, BasisLookup, BasisPartLoader, DependentSiteLift, MigrateRule,
};
use slip_model::{Digest, FileRef};

use super::super::blocks::MigrateClaimBuilder;
use super::super::{FileCache, NsCache, namespace_scope_unit, unit_key};
use super::retained;
use super::rows::Row;
use super::udir::AfterImage;
use super::world::{Side, World};

/// Structured note prefixes parsed by the coordinator from `Reason::DependentSiteRefused` claims
/// and released-site reports.
pub const DEP_TIE_PREFIX: &str = "dep_tie:";
pub const DEP_REINSTATE_PREFIX: &str = "dep_reinstate:";
pub const DEP_PIN_PREFIX: &str = "dep_pin:";
pub const DEP_RELEASED_PREFIX: &str = "dep_released:";

struct SplitSite {
    id: WrittenRefId,
    file: FileId,
    lo: u64,
    hi: u64,
    role: RefRole,
    def_count: usize,
    holders: Vec<(DeclId, Digest, Side)>,
}

/// Certify every split, non-reinstated dependent site under the round's real
/// `RequalSession` when `BASIS_EXT_DEPENDENT_SITES` is present in `basis`.
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "plan-time dependent-site certification shares claims.rs context"
)]
pub(super) fn check<'u, L: BasisPartLoader>(
    unit: &'u Unit<'u>,
    rule: &MigrateRule,
    world: &mut World<'u>,
    basis: &mut BasisLookup<'_, L>,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    rows: &[Row],
    after_image: &AfterImage,
    allow_covered_nominations: bool,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    builder: &mut MigrateClaimBuilder,
    counters: &mut BTreeMap<String, u64>,
) -> Result<(), String> {
    let Some(ext_bytes) = basis.root_extension(BASIS_EXT_DEPENDENT_SITES) else {
        return Ok(());
    };
    let lift = DependentSiteLift::from_bytes(ext_bytes)
        .map_err(|e| format!("invalid dependent_sites basis extension: {e}"))?;
    if world.has_refused_openings() {
        return Ok(());
    }
    let reinstated: HashSet<(Vec<u8>, u64)> = lift.reinstated.into_iter().collect();
    let existing_ties: HashSet<(Digest, Digest)> =
        lift.ties.into_iter().flat_map(|(a, b)| [(a, b), (b, a)]).collect();

    let ast = unit.ast();
    let sm = unit.sm();
    let refs = &ast.written_refs;
    let mut ns_cache = NsCache::new(rule);

    let mut split_sites = Vec::new();
    for (id, row) in refs.iter() {
        if !matches!(row.role, RefRole::Expr | RefRole::Operator)
            || row.qualifier != RefQualifier::NONE
        {
            continue;
        }
        let Some(found) = refs.found_at_definition(id).filter(|s| s.how == RefLookup::Unqualified)
        else {
            continue;
        };
        let exp = sm.expansion_loc(row.range.lo);
        let Some((file, lo32)) = sm.offset_of(exp) else { continue };
        let Some(fref) = files(file) else { continue };
        let lo = u64::from(lo32);
        let hi = sm
            .offset_of(sm.expansion_loc(row.range.hi))
            .filter(|(f2, hi32)| *f2 == file && *hi32 >= lo32)
            .map_or(lo, |(_, hi32)| u64::from(hi32));
        if reinstated.contains(&(fref.path.clone(), lo)) {
            continue;
        }

        let holders_raw =
            if row.flags & REF_GROUP != 0 { refs.holders(id) } else { row.enclosing.as_slice() };
        if holders_raw.is_empty() {
            continue;
        }
        let mut holders: Vec<(DeclId, Digest, Side)> = Vec::new();
        for &decl in holders_raw {
            let owner = if row.role == RefRole::Operator { refs.text_owner(decl) } else { decl };
            let unit_decl = namespace_scope_unit(ast, keys, owner);
            if matches!(
                ast.decls.get(unit_decl).kind(),
                DeclKind::Namespace | DeclKind::TranslationUnit
            ) {
                continue;
            }
            let side = world.side(unit_decl);
            if let Some(key) = unit_key(ast, sm, keys, file_cache, unit_decl)
                && !holders.iter().any(|(_, k, _)| *k == key)
            {
                holders.push((unit_decl, key, side));
            }
        }
        if holders.is_empty() {
            continue;
        }

        // Step 1 ("Nothing splits: no work"): check whether any holder and any
        // `--from` definition candidate lie on opposite sides.
        let mut splits = false;
        for cand in found.decls {
            if !is_non_member_function(ast, cand.decl) || !ns_cache.under_from(ast, cand.found) {
                continue;
            }
            let cand_unit = namespace_scope_unit(ast, keys, cand.found);
            let cand_side = world.side(cand_unit);
            let cand_key = unit_key(ast, sm, keys, file_cache, cand_unit);
            for &(_, h_key, h_side) in &holders {
                if sides_split(h_side, cand_side)
                    && cand_key.is_none_or(|ck| !existing_ties.contains(&(h_key, ck)))
                {
                    splits = true;
                    break;
                }
            }
            if splits {
                break;
            }
        }
        if !splits {
            continue;
        }
        split_sites.push(SplitSite {
            id,
            file,
            lo,
            hi,
            role: row.role,
            def_count: found.decls.len(),
            holders,
        });
    }

    if split_sites.is_empty() {
        return Ok(());
    }

    // Build witnessed-entry index lazily only when split sites exist.
    let mut witnessed_entries = HashSet::new();
    for (_, row) in refs.specs() {
        witnessed_entries.insert(row.entry);
    }
    for (key, _) in refs.subst_keys() {
        for row in refs.subst_rows(key) {
            witnessed_entries.insert(row.entry);
        }
    }
    let coverage = refs.selection_coverage_index(ast, sm);
    let observer = TemplateIdObserver::new(unit.lang_std());

    let session_holder =
        retained::session(unit, rule, world, rows, (after_image, &[]), allow_covered_nominations)?;
    let session = session_holder
        .as_ref()
        .and_then(|plan| plan.for_spelling(false))
        .and_then(|res| res.as_ref().ok());

    for site in split_sites {
        let Some(session) = session else {
            emit_reinstate(
                builder,
                counters,
                files,
                site.file,
                site.lo,
                site.hi,
                "session_unavailable",
            )?;
            continue;
        };
        match dependent_site_admissible(session, site.id, observer) {
            Ok(lost) => {
                let witnessed = refs.selection_coverage(ast, &coverage, site.id)
                    == SelectionCoverage::Complete
                    && refs.selection_group(ast, &coverage, site.id).is_ok_and(|g| {
                        std::iter::once(site.id)
                            .chain(g.twins)
                            .any(|entry| witnessed_entries.contains(&entry))
                    });
                if !witnessed
                    && site.role == RefRole::Expr
                    && lost.adl_scope == AdlScope::RecordedRows
                    && site.def_count > 0
                    && lost.definition.len() >= site.def_count
                {
                    emit_reinstate(
                        builder,
                        counters,
                        files,
                        site.file,
                        site.lo,
                        site.hi,
                        "unwitnessed_named_all_lost",
                    )?;
                    continue;
                }
                let status = if witnessed {
                    "witnessed"
                } else if site.role == RefRole::Operator {
                    "unwitnessed_op"
                } else {
                    "unwitnessed_named"
                };
                let mut lost_names: Vec<String> =
                    lost.definition.iter().map(|l| display_name(ast, l.decl)).collect();
                lost_names.sort();
                lost_names.dedup();
                let msg = format!("{DEP_RELEASED_PREFIX}{status}:{}", lost_names.join(","));
                builder.push_file_note(site.file, site.lo, site.hi, msg.into_bytes(), files)?;
                *counters.entry("m4.rq.dep_site.released".to_owned()).or_default() += 1;
                if !lost.definition.is_empty() {
                    *counters.entry("m4.rq.dep_site.lost_def".to_owned()).or_default() +=
                        lost.definition.len() as u64;
                }
                if !witnessed {
                    *counters
                        .entry("m4.rq.dep_site.unwitnessed_released".to_owned())
                        .or_default() += 1;
                    let kind_key = if site.role == RefRole::Operator {
                        "m4.rq.dep_site.unwitnessed_op_released"
                    } else {
                        "m4.rq.dep_site.unwitnessed_named_released"
                    };
                    *counters.entry(kind_key.to_owned()).or_default() += 1;
                }
            }
            Err(DependentSiteRefusal::SelectedLost { selected, .. }) => {
                let sel_unit = namespace_scope_unit(ast, keys, selected);
                let sel_side = world.side(sel_unit);
                let sel_key = (!matches!(
                    ast.decls.get(sel_unit).kind(),
                    DeclKind::Namespace | DeclKind::TranslationUnit
                ))
                .then(|| unit_key(ast, sm, keys, file_cache, sel_unit))
                .flatten();
                let mut tied = false;
                if let Some(sk) = sel_key {
                    for &(_, hk, h_side) in &site.holders {
                        if hk != sk && sides_split(h_side, sel_side) {
                            let (a, b) = if hk < sk { (hk, sk) } else { (sk, hk) };
                            let note = format!("{DEP_TIE_PREFIX}{a}:{b}");
                            builder.push_refuse(
                                site.file,
                                site.lo,
                                site.hi,
                                Reason::DependentSiteRefused,
                                Vec::new(),
                                Vec::new(),
                                tiers::T0,
                                None,
                                files,
                            )?;
                            builder.push_note(site.file, site.lo, site.hi, note.into_bytes());
                            *counters
                                .entry("m4.rq.dep_site.refused.selected_lost".to_owned())
                                .or_default() += 1;
                            tied = true;
                        }
                    }
                }
                if !tied {
                    emit_holder_pin(
                        ast,
                        basis,
                        builder,
                        counters,
                        files,
                        &site,
                        "selected_lost_unkeyed",
                    )?;
                }
            }
            Err(
                refusal @ (DependentSiteRefusal::Gained { .. }
                | DependentSiteRefusal::GainedExisting { .. }
                | DependentSiteRefusal::AdlGained { .. }
                | DependentSiteRefusal::ShapeChanged { .. }
                | DependentSiteRefusal::RewriteTargetChanged { .. }
                | DependentSiteRefusal::TemplateIdBasis(_)),
            ) => {
                emit_holder_pin(ast, basis, builder, counters, files, &site, refusal_tag(refusal))?;
            }
            Err(DependentSiteRefusal::NoEvidence(reason)) => {
                emit_reinstate(
                    builder,
                    counters,
                    files,
                    site.file,
                    site.lo,
                    site.hi,
                    no_evidence_tag(reason),
                )?;
            }
        }
    }
    Ok(())
}

fn is_non_member_function(ast: &Ast, decl: DeclId) -> bool {
    let d = ast.strip_shadow(decl);
    let kind = ast.decls.get(d).kind();
    matches!(kind, DeclKind::Function | DeclKind::FunctionTemplate)
}

fn sides_split(a: Side, b: Side) -> bool {
    matches!((a, b), (Side::M, Side::S) | (Side::S, Side::M))
}

fn emit_holder_pin<L: BasisPartLoader>(
    ast: &Ast,
    basis: &mut BasisLookup<'_, L>,
    builder: &mut MigrateClaimBuilder,
    counters: &mut BTreeMap<String, u64>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    site: &SplitSite,
    tag: &str,
) -> Result<(), String> {
    let mut pinned = Vec::with_capacity(site.holders.len());
    for &(decl, key, side) in &site.holders {
        if side != Side::M || basis.is_stay(&key)? {
            continue;
        }
        builder.ensure_subject(key, display_name(ast, decl));
        pinned.push(key);
    }
    if pinned.is_empty() {
        return emit_reinstate(builder, counters, files, site.file, site.lo, site.hi, tag);
    }
    builder.push_refuse(
        site.file,
        site.lo,
        site.hi,
        Reason::DependentSiteRefused,
        pinned.clone(),
        pinned,
        tiers::T0,
        None,
        files,
    )?;
    builder.push_note(site.file, site.lo, site.hi, format!("{DEP_PIN_PREFIX}{tag}").into_bytes());
    *counters.entry(format!("m4.rq.dep_site.refused.{tag}")).or_default() += 1;
    Ok(())
}

fn emit_reinstate(
    builder: &mut MigrateClaimBuilder,
    counters: &mut BTreeMap<String, u64>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    file: FileId,
    lo: u64,
    hi: u64,
    tag: &str,
) -> Result<(), String> {
    builder.push_refuse(
        file,
        lo,
        hi,
        Reason::DependentSiteRefused,
        Vec::new(),
        Vec::new(),
        tiers::T0,
        None,
        files,
    )?;
    builder.push_note(file, lo, hi, format!("{DEP_REINSTATE_PREFIX}{tag}").into_bytes());
    *counters.entry(format!("m4.rq.dep_site.no_evidence.{tag}")).or_default() += 1;
    Ok(())
}

const fn refusal_tag(refusal: DependentSiteRefusal) -> &'static str {
    match refusal {
        DependentSiteRefusal::Gained { .. } => "gained",
        DependentSiteRefusal::GainedExisting { .. } => "gained_existing",
        DependentSiteRefusal::AdlGained { .. } => "adl_gained",
        DependentSiteRefusal::ShapeChanged { .. } => "shape_changed",
        DependentSiteRefusal::RewriteTargetChanged { .. } => "rewrite_target_changed",
        DependentSiteRefusal::TemplateIdBasis(_) => "template_id_basis",
        DependentSiteRefusal::SelectedLost { .. } => "selected_lost",
        DependentSiteRefusal::NoEvidence(_) => "no_evidence",
    }
}

const fn no_evidence_tag(reason: NoEvidenceReason) -> &'static str {
    match reason {
        NoEvidenceReason::NotASite => "not_a_site",
        NoEvidenceReason::ModulesActive => "modules_active",
        NoEvidenceReason::MacroSite => "macro_site",
        NoEvidenceReason::Coverage(_) => "coverage",
        NoEvidenceReason::RoutesIncomplete => "routes_incomplete",
        NoEvidenceReason::UnrecordedRequirement => "unrecorded_requirement",
        NoEvidenceReason::Lookup(_) => "lookup",
        NoEvidenceReason::RecordMismatch => "record_mismatch",
        NoEvidenceReason::AssociatedSet => "associated_set",
        NoEvidenceReason::SourceOrder => "source_order",
        NoEvidenceReason::FailedResolutionNarrowed => "failed_resolution_narrowed",
    }
}
