//! The requalifier's claims (`spec/migrate.md` §11.4, §11.8 to §11.11; design
//! 195-K §2.4, §2.7, §2.8; 195-Ka §4; 253r3 §4, §7 items 9 and 10).
//!
//! Over the rows WP-253 classified and proposed ([`super::rows`]), one claim per
//! written name, at its claim site:
//!
//! - **D and N** (RQ-5: the only classes ever edited): `keep` for `Keep` and
//!   `None`; `replace` over the whole written name (R12) for `Reroot` and
//!   `Spell`, in structured pieces ([`super::spell`]: RQ-6); `refuse` for
//!   `Unseen`, `Split`, `ViewSplit`, and a spelling Kiln's records do not admit
//!   (R4's `inline_view` always refuses, pinning the route: WP-249 FR1).
//! - **X** (195-Ka §4): a name P0 would edit is refused `macro_body`, `rebuilt`
//!   or `crossing` at the outermost invocation (`m4.rq.x_refused_p0`); a name
//!   in a read-only file is the fold's (`h_ro`).
//! - **T** (RQ-5): a tag that declares is never qualified: P0's edit is
//!   `refuse(tag_declares)`.
//! - **A-applied** (253r3 §4, RQ-24): a name whose walk trusted a using-shadow
//!   ([`Row::through`]) because its using-declarator's edit would be written is
//!   refused `shadow_declined` when that declarator's claim is a refusal, to a
//!   fixed point.
//!
//! Every refusal pins by §11.9 in order (RQ-11): the units of the holder and of
//! the found declarations (or, for `shadow_dead`, `step_disagree` and
//! `inline_view`, of every declaration on the routes read, and the holder; for
//! a rooted X name, the found units only),
//! then the movers declaring a name the written name looked up, then `pin
//! none`, counted. A `replace` names the same movers (holder and found, then
//! the looked-up names) as its subjects (§11.8; WP-295 D-A), so that the
//! `contested` refusal a `keep` elsewhere makes of it pins them (§8.3, WD4).

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{QualLink, RefRole, WrittenRefId};
use slip_kiln::kiln::source::FileId;
use slip_kiln::kiln::source::symbol::Symbol;
use slip_kiln::sites::{Located, Reason as SiteReason, Sites};
use slip_model::edits::{InsertClaim, InsertStance, MacroSite, Piece, Reason, TokenRange, tiers};
use slip_model::migrate::{BasisLookup, BasisPartLoader, MigrateRule};
use slip_model::transform::{FileClass, Ownership};
use slip_model::{Digest, FileRef};

use super::propose::{self, Decision, Judge};
use super::rows::{Cause, Classifier, Proposal, Row, RowClass, RowsOut};
use super::spell::{self, Ask};
use super::world::{Side, World};
use super::{MAX_NS_DEPTH, retained, udir};
use crate::relocate::blocks::{MigrateClaimBuilder, invocation_macro_site, invocation_range};
use crate::relocate::{FileCache, NsCache, namespace_scope_unit, unit_key};

/// Where a claim is: its file range, tier bits and outermost invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
struct At {
    file: FileId,
    lo: u64,
    hi: u64,
    tier: u64,
    macro_site: Option<MacroSite>,
}

/// The units a refusal pins first (§11.9 (1)), and the names its step (3)
/// reads.
#[derive(Clone, Debug, Default)]
struct Pins {
    units: Vec<DeclId>,
    names: Vec<Symbol>,
    /// Movers already keyed by U1 for paired directives on this name's route.
    paired_movers: Vec<(Digest, String)>,
    /// The route declarations [`route_pins`] leaves out because they are no unit
    /// (a namespace): the members fact keys no unit for them.
    non_units: Vec<DeclId>,
}

/// One claim before it is written.
#[derive(Clone, Debug)]
enum Stance {
    Keep,
    KeepSpelling(Digest),
    /// `pins`: what the claim names as its subjects, §11.9 (1) and (3) as for a
    /// refusal of the same name (spec/migrate.md §11.8; WP-295 D-A), so that a
    /// `contested` site pins them (§8.3).
    Replace {
        pieces: Vec<Piece>,
        rung: u8,
        unkeyed: bool,
        pins: Pins,
    },
    Refuse {
        reason: Reason,
        pins: Pins,
    },
}

/// A name's claim: the anchor row's id and the stance at `at`.
#[derive(Clone, Debug)]
struct Claim {
    anchor: WrittenRefId,
    at: At,
    stance: Stance,
    /// The claim is the X arm's (counted `m4.rq.x_refused_p0`).
    x_arm: bool,
}

/// [`write_claims_declining`] with no claim declined by hand: what `plan_unit`
/// runs.
///
/// # Errors
///
/// As [`write_claims_declining`].
#[allow(clippy::too_many_arguments)]
pub fn write_claims<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    builder: &mut MigrateClaimBuilder,
    judge: Judge,
) -> Result<(), String> {
    write_claims_declining(
        unit,
        rule,
        ownership,
        keys,
        basis,
        files,
        subject_path,
        builder,
        judge,
        &|_| false,
    )
}

/// The requalifier's claims for one unit, added to `builder` after
/// `plan_blocks`' (which π is read from: the world is built before any of
/// these is added, §11.2).
///
/// `decline` is for tests only (FU-1): an anchor it names whose claim would be
/// `keep` or `replace` is refused `spell_rejected` instead, as a spelling Kiln
/// does not admit would be, so that A-applied can be shown on a shape whose
/// declarator is otherwise always admitted. No product path declines.
///
/// # Errors
///
/// A world that cannot be built, a unit that breaks H (`h_violation`, RQ-1), a
/// row that fits no class (RQ-2), a basis part that fails to load, a file a
/// claim names that is not an input, or a `replace` that meets a claim of the
/// block plan or another `replace` with other text (fail closed).
#[doc(hidden)]
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one pass over the rows, one arm per class (spec/migrate.md §11.4)"
)]
pub fn write_claims_declining<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    builder: &mut MigrateClaimBuilder,
    judge: Judge,
    decline: &dyn Fn(WrittenRefId) -> bool,
) -> Result<(), String> {
    let ast = unit.ast();
    // π from `plan_blocks`' claims, before any claim of ours is added (§11.2).
    let mut world = World::build(unit, rule, ownership, builder)?;
    let has_refused_openings = world.has_refused_openings();
    let mut file_cache = FileCache::new(ownership, subject_path);
    let h = world.h_violations(unit, keys, basis, &mut file_cache)?;
    if !h.is_empty() {
        let names: Vec<String> = h
            .iter()
            .map(|v| format!("{} (π {}, σ {})", v.unit, v.pi.name(), v.sigma.name()))
            .collect();
        return Err(format!("h_violation: broken basis (RQ-1): {}", names.join(", ")));
    }
    let mut ns_cache = NsCache::new(rule);
    let sites = Sites::new(unit, ownership);
    let main = unit.main_file().ok_or("unit has no main file")?;

    // U1 (WP-305): the rows are walked with the after-image directive set, whose
    // edits are written last (an insertion after every claim of the world's).
    // WP-351: a function or variable declarator on the stayers' side that Kiln
    // does not certify (`declarator_placement_unknown`) through a pair is walked
    // again with that pair not written (`unpaired`): pinning the pair's subjects
    // cannot cure it, since a pair stands while its nominee has a movers' part.
    let mut unpaired: HashSet<DeclId> = HashSet::new();
    let (
        classifier,
        rows,
        dtor_conflicts,
        udir::Image { set: after_image, withheld, demoted, sites: dir_sites },
        udir_counters,
        mut claims,
        notes,
        rooted_via,
        fallen_unseen,
    ) = loop {
        let (
            classifier,
            RowsOut { rows, dtor_conflicts, kept_rooted, foreign_targets, fallen_unseen, .. },
            image,
            udir_counters,
        ) = udir::classify(
            unit,
            rule,
            basis,
            &mut world,
            (&mut file_cache, &mut ns_cache),
            &unpaired,
        )?;
        let requal = unit.pp_record().map(|pp| {
            slip_kiln::kiln::requal::RequalSession::new(
                ast,
                unit.sm(),
                pp,
                &slip_kiln::kiln::ast::NsCounterfactual::NONE,
            )
        });
        let after_image = &image.set;
        let retained_requal = OnceCell::new();
        let mut claims: Vec<Claim> = Vec::new();
        let mut notes: Vec<(FileId, u64, u64, Vec<u8>)> = Vec::new();
        let mut unpair: Vec<DeclId> = Vec::new();
        for row in &rows {
            if matches!(row.proposal, Proposal::Prefix | Proposal::Tail) {
                continue;
            }
            let r = ast.written_refs.get(row.id);
            match row.class {
                RowClass::D | RowClass::N => {
                    let Some(site) = row.site else { continue };
                    let (file, lo, hi) = site;
                    let at = At {
                        file,
                        lo: u64::from(lo),
                        hi: u64::from(hi),
                        tier: tiers::T0,
                        macro_site: None,
                    };
                    let mut decision = propose::decide(row, propose::qualified(r.qualifier.link()));
                    if decline(row.id) && matches!(decision, Decision::Keep | Decision::Edit(_)) {
                        decision = Decision::Refuse(Reason::SpellRejected);
                    }
                    let stance = match decision {
                        Decision::Nothing => continue,
                        Decision::Keep => Stance::Keep,
                        Decision::Edit(rung) => {
                            let (view_side, view) = match row.proposal {
                                Proposal::Spell { side, view } => (side, view),
                                // A reroot reads no view.
                                _ => (Side::S, ast.tu),
                            };
                            let qualifiers = qualifier_sets(&classifier, ast, row.id);
                            let retained_declarator = view_side == Side::S
                                && rung != spell::Rung::Reroot
                                && spell::function_or_variable_declarator(ast, row.terminal);
                            let wrapped = retained_declarator && world.has_wrapped_openings();
                            let wrapped_cures = if wrapped && !has_refused_openings {
                                paired_route_movers(row, after_image)
                            } else {
                                Vec::new()
                            };
                            let retained = if retained_declarator {
                                retained_requal
                                    .get_or_init(|| {
                                        retained::session(unit, rule, &world, &rows, after_image)
                                    })
                                    .as_ref()
                                    .map_err(|defect| format!("requalify: {defect}"))?
                                    .as_ref()
                                    .map(Result::as_ref)
                            } else {
                                None
                            };
                            // Refused openings must cure before the exact-site query.
                            // Pinning a pair now could stop an unrelated mover in
                            // every subsequent round.
                            let wrapped_fallback = wrapped && !matches!(retained, Some(Ok(_)));
                            let ask = Ask {
                                unit,
                                rule,
                                sites: &sites,
                                world: &world,
                                requal: requal.as_ref(),
                                retained: if wrapped_fallback { None } else { retained },
                                refuse_wrapped_retained: wrapped_fallback
                                    && !wrapped_cures.is_empty(),
                                anchor: row.id,
                                terminal: row.terminal,
                                site,
                                qualifiers,
                            };
                            match spell::spell(&ask, keys, rung, view_side, view) {
                                Ok(spell::Spelled::Replace(s)) => Stance::Replace {
                                    pieces: s.pieces,
                                    rung: s.rung,
                                    unkeyed: s.unkeyed,
                                    pins: holder_and_found(&classifier, ast, keys, row.id, false),
                                },
                                Ok(spell::Spelled::KeepCertified(key)) => Stance::KeepSpelling(key),
                                // R4 (WP-249 FR1, MF-1): the route the name binds
                                // through (an alias, a directive, a using-declaration)
                                // may move with the root, so the refusal pins every
                                // declaration on it, and the holder, as `shadow_dead`.
                                Err(Reason::InlineView) => Stance::Refuse {
                                    reason: Reason::InlineView,
                                    pins: route_pins(ast, keys, row),
                                },
                                Err(reason @ Reason::DeclaratorPlacementUnknown)
                                    if retained_declarator =>
                                {
                                    if wrapped && let Some(Err(refusal)) = retained {
                                        notes.push((
                                            file,
                                            u64::from(lo),
                                            u64::from(hi),
                                            format!("split_projection: {refusal:?}").into_bytes(),
                                        ));
                                    }
                                    let pins = if wrapped && !wrapped_cures.is_empty() {
                                        Pins { paired_movers: wrapped_cures, ..Pins::default() }
                                    } else {
                                        let mut pins =
                                            holder_and_found(&classifier, ast, keys, row.id, false);
                                        if !has_refused_openings {
                                            pins.paired_movers =
                                                paired_route_movers(row, after_image);
                                        }
                                        pins
                                    };
                                    // WP-351: the pairs on its routes are not written.
                                    if !pins.paired_movers.is_empty() {
                                        unpair.extend(route_pairs(row, after_image));
                                    }
                                    Stance::Refuse { reason, pins }
                                }
                                Err(reason) => Stance::Refuse {
                                    reason,
                                    pins: holder_and_found(&classifier, ast, keys, row.id, false),
                                },
                            }
                        }
                        Decision::Refuse(reason) => {
                            let pins = match row.unseen {
                                // 253r2 §2.6: every declaration on the routes read, and
                                // the holder.
                                Some(Cause::ShadowDead | Cause::StepDisagree) => {
                                    route_pins(ast, keys, row)
                                }
                                _ => holder_and_found(&classifier, ast, keys, row.id, false),
                            };
                            Stance::Refuse { reason, pins }
                        }
                    };
                    let stance = rooted_target_pins(ast, row, after_image, stance);
                    let stance = kept_rooted_pins(ast, row, &kept_rooted, stance);
                    if let Some(off) = kept_rooted_site(ast, row, &kept_rooted, &image.sites)
                        && matches!(stance, Stance::Replace { .. })
                    {
                        notes.push((file, at.lo, at.hi, fallback_note(off)));
                    }
                    claims.push(Claim { anchor: row.id, at, stance, x_arm: false });
                }
                RowClass::X => {
                    if !propose::proposes_edit(row.proposal) {
                        continue;
                    }
                    let Some((at, reason)) =
                        x_arm(unit, &sites, &mut file_cache, &classifier, row.id, main)
                    else {
                        continue;
                    };
                    let rooted = classifier.rooted(row.id, &mut ns_cache);
                    let pins = holder_and_found(&classifier, ast, keys, row.id, rooted);
                    claims.push(Claim {
                        anchor: row.id,
                        at,
                        stance: Stance::Refuse { reason, pins },
                        x_arm: true,
                    });
                }
                RowClass::T => {
                    if !propose::proposes_edit(row.proposal) {
                        continue;
                    }
                    let Some(at) =
                        refusal_at(unit, &sites, &mut file_cache, &classifier, row.id, main)
                    else {
                        continue;
                    };
                    let pins = holder_and_found(&classifier, ast, keys, row.id, false);
                    claims.push(Claim {
                        anchor: row.id,
                        at,
                        stance: Stance::Refuse { reason: Reason::TagDeclares, pins },
                        x_arm: false,
                    });
                }
                // Never edited, never voted under J0: the judge is clang and verify.
                RowClass::L | RowClass::O | RowClass::A => {}
            }
        }
        // WP-361: a directive target this observer keeps because it nominates a
        // namespace outside the rule's is kept here, so another includer's edit of
        // the same text (one that nominates the rule's namespace there) is
        // contested rather than written over this observer's meaning.
        for &(anchor, (file, lo, hi)) in &foreign_targets {
            let at = At {
                file,
                lo: u64::from(lo),
                hi: u64::from(hi),
                tier: tiers::T0,
                macro_site: None,
            };
            claims.push(Claim { anchor, at, stance: Stance::Keep, x_arm: false });
        }
        if unpair.iter().any(|d| !unpaired.contains(d)) {
            unpaired.extend(unpair);
            continue;
        }
        break (
            classifier,
            rows,
            dtor_conflicts,
            image,
            udir_counters,
            claims,
            notes,
            kept_rooted.into_iter().flat_map(|(_, via)| via).collect::<HashSet<DeclId>>(),
            fallen_unseen.into_iter().collect::<HashMap<DeclId, Vec<Vec<u8>>>>(),
        );
    };
    for (file, lo, hi, note) in notes {
        builder.push_note(file, lo, hi, note);
    }
    builder.unpaired = unpaired;
    let mut counters: BTreeMap<String, u64> = BTreeMap::new();

    for binding in dtor_conflicts {
        let id = binding.companion;
        let r = ast.written_refs.get(id);
        let at =
            classifier.editable_span(r.range, r, &mut file_cache).map(plain_at).or_else(|| {
                x_arm(unit, &sites, &mut file_cache, &classifier, id, main).map(|(at, _)| at)
            });
        let Some(at) = at else { continue };
        let mut pins = holder_and_found(&classifier, ast, keys, id, false);
        if let Some(anchor) = binding.qualifier_anchor {
            pins.units.extend(holder_and_found(&classifier, ast, keys, anchor, false).units);
        }
        claims.push(Claim {
            anchor: id,
            at,
            stance: Stance::Refuse { reason: Reason::SpellRejected, pins },
            x_arm: false,
        });
    }

    let mut movers_by_name: Option<HashMap<Symbol, Vec<DeclId>>> = None;
    a_applied(unit, &sites, &mut file_cache, &classifier, keys, &rows, &mut claims, main);

    // WP-249 FR1 (review N, mutant `nospellcheck`): the "every `replace` sits at
    // an edited row's site" check is gone. It recomputed the guard of the D/N
    // arm above from the same rows (a `replace` is only ever made there, from a
    // row whose P0 is `spell` or `reroot`, at that row's site), so it could
    // never fire. The arm itself is the guarantee, and `Stance::Replace` is
    // built nowhere else.

    // One claim per site: refuse over replace over keep (pins unioned).
    let mut by_site: BTreeMap<(FileId, u64, u64), Claim> = BTreeMap::new();
    for c in claims {
        let k = (c.at.file, c.at.lo, c.at.hi);
        match by_site.get_mut(&k) {
            None => {
                by_site.insert(k, c);
            }
            Some(prev) => merge(prev, c)?,
        }
    }

    // A rejected round will query the retained declarator again after its
    // independent cures. Pinning the paired directive now would carry those
    // unrelated stayers into the next round.
    let mut curing_sites = Vec::new();
    if by_site
        .values()
        .any(|c| matches!(&c.stance, Stance::Refuse { pins, .. } if !pins.paired_movers.is_empty()))
    {
        for (&site, c) in &by_site {
            let Stance::Refuse { pins, .. } = &c.stance else { continue };
            if pins.units.is_empty() && pins.names.is_empty() {
                continue;
            }
            let independent =
                Pins { units: pins.units.clone(), names: pins.names.clone(), ..Pins::default() };
            if !resolve_pins(
                unit,
                &mut world,
                keys,
                basis,
                &mut file_cache,
                &independent,
                &mut movers_by_name,
            )?
            .is_empty()
            {
                curing_sites.push(site);
                if curing_sites.len() == 2 {
                    break;
                }
            }
        }
        for applied in after_image.values() {
            if curing_sites.len() == 2 {
                break;
            }
            if let udir::UdirEdit::RefuseVisibility { file, lo, hi, ref subjects } = applied.edit
                && !subjects.is_empty()
                && !curing_sites.contains(&(file, lo, hi))
            {
                curing_sites.push((file, lo, hi));
            }
        }
    }

    *counters.entry("m4.rq.uncertified".to_owned()).or_default() +=
        u64::from(judge == Judge::Deferred);
    for c in by_site.into_values() {
        let At { file, lo, hi, tier, macro_site } = c.at;
        // A site `plan_blocks` already claims (an invocation both anchor a
        // refusal at): a keep there adds nothing.
        let taken = !builder.stances_at(file, lo, hi).is_empty();
        match c.stance {
            Stance::Keep | Stance::KeepSpelling(_) => {
                if taken {
                    continue;
                }
                builder.push_keep(file, lo, hi, tier, macro_site, files)?;
                if let Stance::KeepSpelling(key) = c.stance {
                    builder.retained_spellings.insert((file, lo, hi), key);
                }
                *counters.entry("m4.rq.keep".to_owned()).or_default() += 1;
            }
            Stance::Replace { pieces, rung, unkeyed, pins } => {
                if taken {
                    return Err(format!(
                        "requalify: a replace at {file:?}+{lo}..{hi} meets a claim of the \
                         block plan (fail closed)"
                    ));
                }
                // §11.8 (WP-295 D-A): a `replace` names the movers its refusal would
                // pin, so a `contested` site pins them (§8.3, WD4).
                let keys_pinned = resolve_pins(
                    unit,
                    &mut world,
                    keys,
                    basis,
                    &mut file_cache,
                    &pins,
                    &mut movers_by_name,
                )?;
                for (k, disp) in &keys_pinned {
                    builder.ensure_subject(*k, disp.clone());
                }
                let subjects: Vec<Digest> = keys_pinned.into_iter().map(|(k, _)| k).collect();
                builder.push_replace(file, lo, hi, pieces, subjects, tier, macro_site, files)?;
                *counters.entry(format!("m4.rq.edits.rung{rung}")).or_default() += 1;
                if unkeyed {
                    *counters.entry("m4.rq.edits.unkeyed".to_owned()).or_default() += 1;
                }
            }
            Stance::Refuse { reason, mut pins } => {
                let deferred = !pins.paired_movers.is_empty()
                    && curing_sites.iter().any(|site| *site != (file, lo, hi));
                if deferred {
                    pins.paired_movers.clear();
                }
                let keys_pinned = resolve_pins(
                    unit,
                    &mut world,
                    keys,
                    basis,
                    &mut file_cache,
                    &pins,
                    &mut movers_by_name,
                )?;
                if deferred && keys_pinned.is_empty() {
                    continue;
                }
                if keys_pinned.is_empty() {
                    // WP-300: a refusal whose only movers on its routes are no unit
                    // (a namespace) has no pin the fold can key; a named map error,
                    // never a silent `pin none`.
                    if !pins.non_units.is_empty()
                        && !movers(
                            unit,
                            &mut world,
                            keys,
                            basis,
                            &mut file_cache,
                            pins.non_units.iter().copied(),
                        )?
                        .is_empty()
                    {
                        return Err(format!(
                            "requalify: route_pins_empty: a `{}` refusal at {file:?}+{lo}..{hi} \
                             finds only namespaces to pin",
                            reason.name()
                        ));
                    }
                    *counters.entry("m4.rq.pin_none".to_owned()).or_default() += 1;
                }
                for &(k, ref disp) in &keys_pinned {
                    builder.ensure_subject(k, disp.clone());
                }
                let pin_keys: Vec<Digest> = keys_pinned.iter().map(|(k, _)| *k).collect();
                builder.push_refuse(
                    file,
                    lo,
                    hi,
                    reason,
                    pin_keys.clone(),
                    pin_keys,
                    tier,
                    macro_site,
                    files,
                )?;
                *counters.entry(format!("m4.rq.refused.{}", reason.name())).or_default() += 1;
                if c.x_arm {
                    *counters.entry("m4.rq.x_refused_p0".to_owned()).or_default() += 1;
                }
            }
        }
    }
    let image = (&after_image, &withheld, &demoted, &dir_sites);
    write_directive_edits(image, (&rooted_via, &fallen_unseen), builder, files, &mut counters)?;
    for (name, n) in udir_counters {
        *counters.entry(name.to_owned()).or_default() += n;
    }
    for name in ["m4.rq.keep", "m4.rq.edits.rung1", "m4.rq.edits.rung3", "m4.rq.pin_none"] {
        counters.entry(name.to_owned()).or_default();
    }
    for (name, n) in counters {
        builder.add_counter(&name, n);
    }
    Ok(())
}

/// U1's directive edits (WP-305, [`udir`]), in declaration order: a `retarget` is a
/// `replace` of the target's root components; a `pair` is an insertion after the
/// directive's `;`, bound to it, rank 2 (design 09 §7). A `retarget` whose range the
/// plan already claims fails closed. A pair `withheld` (WP-351: unpaired for a
/// declarator Kiln does not certify through it; WP-361: in the plan's directive
/// fallback set) is a `keep` claim at its insertion site, so an observer of the
/// same directive that writes the pair contests it and the plan settles one image
/// for the directive's file. So is a pair the walks `demoted` (WP-361): its
/// directive is kept as written here, and another includer's pair would change
/// what it nominates. Its claim carries the fallback note ([`fallback_note`]), so
/// that contest adds the directive to the fallback set rather than pinning. So
/// does the insertion of a pair a kept directive's target written from the global
/// namespace was found through (`rooted_via`): this observer keeps that pair only
/// because it writes the target so. A pair withheld for the fallback set whose
/// nominee has no stayers' opening in this unit's image (`fallen_unseen`) is
/// refused ([`write_kept_pairs`]).
fn write_directive_edits(
    (after_image, withheld, demoted, sites): (
        &udir::AfterImage,
        &udir::AfterImage,
        &udir::AfterImage,
        &udir::DirectiveSites,
    ),
    (rooted_via, fallen_unseen): (&HashSet<DeclId>, &HashMap<DeclId, Vec<Vec<u8>>>),
    builder: &mut MigrateClaimBuilder,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    counters: &mut BTreeMap<String, u64>,
) -> Result<(), String> {
    let mut edits: Vec<(&DeclId, &udir::Applied)> = after_image.iter().collect();
    edits.sort_unstable_by_key(|(d, _)| **d);
    for (d, applied) in edits {
        match &applied.edit {
            udir::UdirEdit::Retarget { file, lo, hi, pieces } => {
                if !builder.stances_at(*file, *lo, *hi).is_empty() {
                    return Err(format!(
                        "requalify: a directive retarget at {file:?}+{lo}..{hi} meets a claim \
                         of the plan (fail closed)"
                    ));
                }
                builder.push_replace(
                    *file,
                    *lo,
                    *hi,
                    pieces.clone(),
                    Vec::new(),
                    tiers::T0,
                    None,
                    files,
                )?;
                *counters.entry("m4.rq.udir.edits.retarget".to_owned()).or_default() += 1;
            }
            udir::UdirEdit::RefuseVisibility { file, lo, hi, subjects } => {
                for (key, name) in subjects {
                    builder.ensure_subject(*key, name.clone());
                }
                let pins: Vec<_> = subjects.iter().map(|(key, _)| *key).collect();
                let reason = Reason::DirectiveVisibilityUnknown;
                builder.push_refuse(
                    *file,
                    *lo,
                    *hi,
                    reason,
                    pins.clone(),
                    pins,
                    tiers::T0,
                    None,
                    files,
                )?;
                *counters.entry(format!("m4.rq.refused.{}", reason.name())).or_default() += 1;
            }
            udir::UdirEdit::Pair { file, at, semi_lo, pieces, subjects, .. } => {
                for (k, name) in subjects {
                    builder.ensure_subject(*k, name.clone());
                }
                let (side, rank) = udir::PAIR_ORDER;
                let claim = InsertClaim {
                    file: 0,
                    at: *at,
                    side,
                    rank,
                    stance: InsertStance::Insert,
                    token: Some(TokenRange { lo: *semi_lo, hi: *at }),
                    pieces: pieces.clone(),
                    subjects: subjects.iter().map(|(k, _)| *k).collect(),
                    reason: Reason::None,
                    tiers: tiers::T0,
                    macro_site: None,
                    votes: 1,
                    notes: Vec::new(),
                };
                builder.push_insertion(*file, claim, None, files)?;
                if rooted_via.contains(d)
                    && let Some((_, off)) = sites.get(d)
                {
                    builder.push_note(*file, *semi_lo, *at, fallback_note(*off));
                }
                *counters.entry("m4.rq.udir.edits.pair".to_owned()).or_default() += 1;
            }
        }
    }
    write_kept_pairs((withheld, demoted, sites), fallen_unseen, builder, files, counters)
}

/// WP-351/361: a `keep` at the insertion site of each pair this unit withholds
/// (unpaired, or its directive in the plan's fallback set) or the walks demote,
/// so another includer's pair there is contested. A demoted pair's `keep` also
/// carries the fallback note naming its directive.
///
/// WP-361: a pair withheld for the fallback set whose directive's nominee has no
/// stayers' opening in this unit's image (`fallen_unseen`) is also refused at the
/// directive's `;` (`directive_visibility_unknown`), pinning the pair's subjects:
/// kept as written and unpaired, the directive would name a namespace this
/// unit's image no longer declares on the stayers' side. The pins keep the
/// subjects, and so a stayers' opening, in place. A pair with no subjects has no
/// pin to offer and is only kept (verify reports what the image then lacks).
/// Nor is one refused whose nominee holds another refused pair's nominee
/// (`legacy` over `legacy::sys`): a stayers' opening of the inner namespace is
/// one of the outer, so the inner pair's pins answer both.
fn write_kept_pairs(
    (withheld, demoted, sites): (&udir::AfterImage, &udir::AfterImage, &udir::DirectiveSites),
    fallen_unseen: &HashMap<DeclId, Vec<Vec<u8>>>,
    builder: &mut MigrateClaimBuilder,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    counters: &mut BTreeMap<String, u64>,
) -> Result<(), String> {
    let mut kept: Vec<(&DeclId, &udir::Applied, bool)> = withheld
        .iter()
        .map(|(d, a)| (d, a, false))
        .chain(demoted.iter().map(|(d, a)| (d, a, true)))
        .collect();
    kept.sort_unstable_by_key(|(d, _, _)| **d);
    let refusable: Vec<&Vec<Vec<u8>>> = withheld
        .iter()
        .filter(|(_, a)| matches!(&a.edit, udir::UdirEdit::Pair { subjects, .. } if !subjects.is_empty()))
        .filter_map(|(d, _)| fallen_unseen.get(d))
        .collect();
    let refused = |d: &DeclId| {
        fallen_unseen.get(d).is_some_and(|path| {
            !refusable.iter().any(|other| other.len() > path.len() && other.starts_with(path))
        })
    };
    for (d, applied, demoted) in kept {
        let udir::UdirEdit::Pair { file, at, semi_lo, subjects, .. } = &applied.edit else {
            continue;
        };
        if !demoted && refused(d) && !subjects.is_empty() {
            for (k, name) in subjects {
                builder.ensure_subject(*k, name.clone());
            }
            let pins: Vec<_> = subjects.iter().map(|(k, _)| *k).collect();
            let reason = Reason::DirectiveVisibilityUnknown;
            builder.push_refuse(
                *file,
                *semi_lo,
                *at,
                reason,
                pins.clone(),
                pins,
                tiers::T0,
                None,
                files,
            )?;
            *counters.entry("m4.rq.udir.fallback_refused".to_owned()).or_default() += 1;
            *counters.entry(format!("m4.rq.refused.{}", reason.name())).or_default() += 1;
        }
        let (side, rank) = udir::PAIR_ORDER;
        let claim = InsertClaim {
            file: 0,
            at: *at,
            side,
            rank,
            stance: InsertStance::Keep,
            token: None,
            pieces: Vec::new(),
            subjects: Vec::new(),
            reason: Reason::None,
            tiers: tiers::T0,
            macro_site: None,
            votes: 1,
            notes: Vec::new(),
        };
        builder.push_insertion(*file, claim, None, files)?;
        if !demoted {
            *counters.entry("m4.rq.udir.edits.pair_kept".to_owned()).or_default() += 1;
            continue;
        }
        if let Some((_, off)) = sites.get(d) {
            builder.push_note(*file, *semi_lo, *at, fallback_note(*off));
        }
        *counters.entry("m4.rq.udir.edits.pair_demoted".to_owned()).or_default() += 1;
    }
    Ok(())
}

/// WP-361: the note on a claim whose contest adds the directive at `offset` of
/// the claim's file to the plan's directive fallback set: a kept directive's
/// target written from the global namespace (at the target's site), a pair such a
/// target was found through, and a pair demoted by the walks (both at the
/// directive's `;`). The run reads it from the
/// edit set ([`crate::relocate::harness::directive_contests`]).
pub(in crate::relocate) fn fallback_note(offset: u64) -> Vec<u8> {
    format!("{FALLBACK_NOTE}{offset}").into_bytes()
}

/// The prefix of [`fallback_note`]'s message.
pub(in crate::relocate) const FALLBACK_NOTE: &str = "directive_fallback: ";

/// WP-361: the place of the kept directive whose target `row` writes from the
/// global namespace ([`kept_rooted_pins`]), if it is one.
fn kept_rooted_site(
    ast: &Ast,
    row: &Row,
    kept_rooted: &[(DeclId, Vec<DeclId>)],
    sites: &udir::DirectiveSites,
) -> Option<u64> {
    let r = ast.written_refs.get(row.id);
    let d = r.enclosing.filter(|d| kept_rooted.iter().any(|(k, _)| k == d))?;
    (r.role == RefRole::UsingDirective).then(|| sites.get(&d).map(|(_, off)| *off))?
}

/// Merges a second claim at one site: refuse over replace over keep, pins
/// unioned; two different replaces fail closed.
fn merge(prev: &mut Claim, c: Claim) -> Result<(), String> {
    let rank = |s: &Stance| match s {
        Stance::Keep => 0,
        Stance::KeepSpelling(_) => 1,
        Stance::Replace { .. } => 2,
        Stance::Refuse { .. } => 3,
    };
    match (&mut prev.stance, c.stance) {
        (Stance::KeepSpelling(a), Stance::KeepSpelling(b)) if *a != b => {
            return Err(format!(
                "requalify: two retained names at {:?}+{}..{} mean different entities",
                prev.at.file, prev.at.lo, prev.at.hi
            ));
        }
        (Stance::Refuse { pins: a, .. }, Stance::Refuse { pins: b, .. }) => {
            a.units.extend(b.units);
            a.names.extend(b.names);
            a.paired_movers.extend(b.paired_movers);
            prev.x_arm |= c.x_arm;
        }
        (
            Stance::Replace { pieces: a, pins: pa, .. },
            Stance::Replace { pieces: b, pins: pb, .. },
        ) => {
            if *a != b {
                return Err(format!(
                    "requalify: two names write different text at {:?}+{}..{} (fail closed)",
                    prev.at.file, prev.at.lo, prev.at.hi
                ));
            }
            pa.units.extend(pb.units);
            pa.names.extend(pb.names);
        }
        (_, s) => {
            if rank(&s) > rank(&prev.stance) {
                prev.stance = s;
                prev.anchor = c.anchor;
                prev.x_arm = c.x_arm;
                prev.at = c.at;
            }
        }
    }
    Ok(())
}

/// The namespaces each component before the anchor found, leader first.
fn qualifier_sets(
    classifier: &Classifier<'_, '_>,
    ast: &Ast,
    anchor: WrittenRefId,
) -> Vec<Vec<DeclId>> {
    let wr = &ast.written_refs;
    let mut out = Vec::new();
    let mut cur = anchor;
    for _ in 0..MAX_NS_DEPTH {
        match wr.get(cur).qualifier.link() {
            QualLink::Entry(q) => {
                out.push(classifier.found(q, wr.get(q)).unwrap_or_default());
                cur = q;
            }
            QualLink::None | QualLink::Global | QualLink::Specifier => break,
        }
    }
    out.reverse();
    out
}

/// The names a written name looked up, for §11.9 (3): Kiln's looked-up names
/// (`lookup_names`, §18.16) of every component from the anchor to the leader;
/// for a component with none recorded, the name of its recorded declaration.
fn row_names(ast: &Ast, anchor: WrittenRefId) -> Vec<Symbol> {
    let wr = &ast.written_refs;
    let mut out = Vec::new();
    let mut cur = anchor;
    for _ in 0..MAX_NS_DEPTH {
        let looked: Vec<Symbol> =
            wr.lookup_names(cur).iter().filter_map(|n| n.as_ident()).collect();
        if looked.is_empty() {
            out.extend(anchor_name(ast, cur));
        } else {
            out.extend(looked);
        }
        match wr.get(cur).qualifier.link() {
            QualLink::Entry(q) => cur = q,
            QualLink::None | QualLink::Global | QualLink::Specifier => break,
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// A component's recorded declaration's name.
fn anchor_name(ast: &Ast, anchor: WrittenRefId) -> Option<Symbol> {
    let r = ast.written_refs.get(anchor);
    r.found.or(r.entity).and_then(|d| ast.decls.get(d).name().as_ident())
}

/// §11.9 (1) for `shadow_dead`, `step_disagree` (253r2 §2.6) and
/// `inline_view` (WP-249 FR1): the units of every declaration on the routes
/// the walk read ([`Row::route_decls`]) and the holder's.
///
/// Only units are pins (WP-300): a namespace on a route is no unit of the members
/// fact, so it is left out (`non_units`), never pinned.
fn route_pins(ast: &Ast, keys: &Keys<'_>, row: &Row) -> Pins {
    let mut units: Vec<DeclId> =
        row.route_decls.iter().map(|&d| namespace_scope_unit(ast, keys, d)).collect();
    if let Some(hd) = ast.written_refs.get(row.id).enclosing {
        units.push(namespace_scope_unit(ast, keys, hd));
    }
    let (units, non_units) =
        units.into_iter().partition(|&u| ast.decls.get(u).kind() != DeclKind::Namespace);
    Pins { units, names: row_names(ast, row.id), non_units, paired_movers: Vec::new() }
}

/// WP-351: the directives on `row`'s routes that the after-image pairs (Kiln's
/// recorded routes), which the claims walk again unpaired when `row` is a
/// declarator Kiln does not certify through them.
fn route_pairs(row: &Row, after_image: &udir::AfterImage) -> Vec<DeclId> {
    row.route_decls
        .iter()
        .copied()
        .filter(|d| {
            matches!(after_image.get(d).map(|a| &a.edit), Some(udir::UdirEdit::Pair { .. }))
        })
        .collect()
}

/// Pin the movers of an actual paired directive on Kiln's recorded route.
/// A later fold can drop the pair when those units stay.
fn paired_route_movers(row: &Row, after_image: &udir::AfterImage) -> Vec<(Digest, String)> {
    row.route_decls
        .iter()
        .filter_map(|decl| match &after_image.get(decl)?.edit {
            udir::UdirEdit::Pair { subjects, .. } => Some(subjects),
            _ => None,
        })
        .flatten()
        .cloned()
        .collect()
}

/// WP-351: the target of a directive whose pair writes it from the global
/// namespace names no unit (its found declaration is a namespace, its holder the
/// directive): its claim pins the pair's subjects, the movers U1 keyed for it, so
/// a `contested` site (a header whose includers write it differently) pins units
/// the fold knows.
fn rooted_target_pins(
    ast: &Ast,
    row: &Row,
    after_image: &udir::AfterImage,
    mut stance: Stance,
) -> Stance {
    let r = ast.written_refs.get(row.id);
    if r.role != RefRole::UsingDirective {
        return stance;
    }
    let Some(udir::UdirEdit::Pair { subjects, rooted: true, .. }) =
        r.enclosing.and_then(|d| after_image.get(&d)).map(|a| &a.edit)
    else {
        return stance;
    };
    if let Stance::Replace { pins, .. } | Stance::Refuse { pins, .. } = &mut stance {
        *pins = Pins { paired_movers: subjects.clone(), ..Pins::default() };
    }
    stance
}

/// WP-361: a kept directive's target written from the global namespace names no
/// unit the fold knows (its found declaration is a namespace, its holder the
/// directive), so its claim pins nothing: pinning the subjects of the pairs it was
/// found through cannot cure a contest over it (another mover keys the pair each
/// round). Its claim carries the fallback note ([`fallback_note`]), so another
/// includer's `keep` there adds the directive to the plan's fallback set, and from
/// the next round every includer keeps it as written ([`super::rows`]).
fn kept_rooted_pins(
    ast: &Ast,
    row: &Row,
    kept_rooted: &[(DeclId, Vec<DeclId>)],
    mut stance: Stance,
) -> Stance {
    let r = ast.written_refs.get(row.id);
    if r.role != RefRole::UsingDirective
        || !r.enclosing.is_some_and(|d| kept_rooted.iter().any(|(k, _)| *k == d))
    {
        return stance;
    }
    if let Stance::Replace { pins, .. } | Stance::Refuse { pins, .. } = &mut stance {
        *pins = Pins::default();
    }
    stance
}

/// §11.9 (1): the holder's unit (unless `rooted`: 195-Ka §4, `mb1`) and the
/// units of the found declarations.
fn holder_and_found(
    classifier: &Classifier<'_, '_>,
    ast: &Ast,
    keys: &Keys<'_>,
    id: WrittenRefId,
    rooted: bool,
) -> Pins {
    let r = ast.written_refs.get(id);
    let mut units: Vec<DeclId> = classifier
        .found(id, r)
        .unwrap_or_default()
        .iter()
        .map(|&d| namespace_scope_unit(ast, keys, d))
        .collect();
    if !rooted && let Some(h) = r.enclosing {
        units.push(namespace_scope_unit(ast, keys, h));
    }
    Pins { units, names: row_names(ast, id), non_units: Vec::new(), paired_movers: Vec::new() }
}

/// The pin set of a refusal (§11.9, RQ-11): the movers among the units of (1);
/// if none, the movers declaring the anchor's name (3); if none, empty
/// (`pin none`). A mover is a unit inside the root (π not `Out`) the basis does
/// not keep in place; `(2)` is the judge's (K3).
fn resolve_pins<L: BasisPartLoader>(
    unit: &Unit<'_>,
    world: &mut World<'_>,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    file_cache: &mut FileCache<'_>,
    pins: &Pins,
    movers_by_name: &mut Option<HashMap<Symbol, Vec<DeclId>>>,
) -> Result<Vec<(Digest, String)>, String> {
    let ast = unit.ast();
    let mut first = movers(unit, world, keys, basis, file_cache, pins.units.iter().copied())?;
    if !pins.paired_movers.is_empty() {
        first.extend(pins.paired_movers.iter().cloned());
        first.sort_by_key(|(key, _)| *key);
        first.dedup_by_key(|(key, _)| *key);
    }
    if !first.is_empty() {
        return Ok(first);
    }
    if pins.names.is_empty() {
        return Ok(Vec::new());
    }
    let index = movers_by_name.get_or_insert_with(|| {
        let mut m: HashMap<Symbol, Vec<DeclId>> = HashMap::new();
        for d in ast.decls.ids() {
            let decl = ast.decls.get(d);
            if matches!(decl.kind(), DeclKind::Namespace | DeclKind::TranslationUnit) {
                continue;
            }
            if let Some(s) = decl.name().as_ident() {
                m.entry(s).or_default().push(d);
            }
        }
        m
    });
    let named: Vec<DeclId> = pins
        .names
        .iter()
        .filter_map(|n| index.get(n))
        .flatten()
        .map(|&d| namespace_scope_unit(ast, keys, d))
        .collect();
    movers(unit, world, keys, basis, file_cache, named.into_iter())
}

/// The keys and display names of the movers among `units`, sorted, deduped.
fn movers<L: BasisPartLoader>(
    unit: &Unit<'_>,
    world: &mut World<'_>,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    file_cache: &mut FileCache<'_>,
    units: impl Iterator<Item = DeclId>,
) -> Result<Vec<(Digest, String)>, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut out: BTreeMap<Digest, String> = BTreeMap::new();
    for e in units {
        if world.side(e) == Side::Out {
            continue;
        }
        let Some(k) = unit_key(ast, sm, keys, file_cache, e) else { continue };
        if out.contains_key(&k) {
            continue;
        }
        if !basis.is_stay(&k)? {
            out.insert(k, slip_digest::display_name(ast, e));
        }
    }
    Ok(out.into_iter().collect())
}

/// The identifier a component's found declaration is named by, if one.
fn component_ident(
    classifier: &Classifier<'_, '_>,
    ast: &Ast,
    id: WrittenRefId,
) -> Option<Vec<u8>> {
    let r = ast.written_refs.get(id);
    let d = r
        .found
        .or(r.entity)
        .or_else(|| classifier.found(id, r).and_then(|set| set.first().copied()))?;
    let s = ast.decls.get(d).name().as_ident()?;
    Some(ast.symbols().as_str(s).as_bytes().to_vec())
}

/// The X arm (195-Ka §4): why a class X name P0 would edit cannot be edited,
/// and where its refusal is anchored. `None` when the name is written in a
/// read-only file (the fold's `h_ro`) or a component is in one.
fn x_arm(
    unit: &Unit<'_>,
    sites: &Sites<'_, '_>,
    file_cache: &mut FileCache<'_>,
    classifier: &Classifier<'_, '_>,
    anchor: WrittenRefId,
    main: FileId,
) -> Option<(At, Reason)> {
    let ast = unit.ast();
    let sm = unit.sm();
    let wr = &ast.written_refs;
    let r = wr.get(anchor);
    let (_, class) = file_cache.expansion_class(sm, r.range.lo)?;
    if class == FileClass::ReadOnly {
        return None;
    }
    let mut chain = vec![anchor];
    let mut cur = anchor;
    for _ in 0..MAX_NS_DEPTH {
        match wr.get(cur).qualifier.link() {
            QualLink::Entry(q) => {
                chain.push(q);
                cur = q;
            }
            QualLink::None | QualLink::Global | QualLink::Specifier => break,
        }
    }
    chain.reverse();
    let mut reason = None;
    let mut refused_at = None;
    for &c in &chain {
        let spelling = component_ident(classifier, ast, c).unwrap_or_default();
        match sites.name_token(wr.get(c).range, &spelling) {
            Located::At { .. } => {}
            Located::Refused { reason: why, at, .. } => {
                reason = Some(match why {
                    SiteReason::MacroBody => Reason::MacroBody,
                    SiteReason::Rebuilt => Reason::Rebuilt,
                    SiteReason::NotOwned => return None,
                    _ => Reason::Crossing,
                });
                refused_at = at;
                break;
            }
        }
    }
    let reason = reason.unwrap_or(Reason::Crossing);
    let at = anchor_at(unit, r.range.lo, reason, refused_at, main);
    Some((at, reason))
}

/// Where a refusal of a name that has no editable range is anchored (09
/// §11.2): the outermost invocation when the name came from an expansion,
/// else the range the site check gave, else the main file's start.
fn anchor_at(
    unit: &Unit<'_>,
    lo: slip_kiln::kiln::source::Loc,
    reason: Reason,
    refused_at: Option<(FileId, u64, u64)>,
    main: FileId,
) -> At {
    if let Some((file, ilo, ihi)) = invocation_range(unit, lo) {
        let tier = if reason == Reason::MacroBody { tiers::T2 } else { tiers::X };
        return At {
            file,
            lo: ilo,
            hi: ihi,
            tier,
            macro_site: invocation_macro_site(unit, lo, file),
        };
    }
    if let Some((file, alo, ahi)) = refused_at {
        let tier = if reason == Reason::Crossing { tiers::X } else { tiers::T0 };
        return At { file, lo: alo, hi: ahi, tier, macro_site: None };
    }
    At { file: main, lo: 0, hi: 0, tier: tiers::X, macro_site: None }
}

/// Where a refusal of a name that is not class D or N is anchored: its
/// editable range when it has one, else as [`x_arm`]'s.
fn refusal_at(
    unit: &Unit<'_>,
    sites: &Sites<'_, '_>,
    file_cache: &mut FileCache<'_>,
    classifier: &Classifier<'_, '_>,
    anchor: WrittenRefId,
    main: FileId,
) -> Option<At> {
    let r = unit.ast().written_refs.get(anchor);
    classifier
        .editable(anchor, r, file_cache)
        .map(plain_at)
        .or_else(|| x_arm(unit, sites, file_cache, classifier, anchor, main).map(|(at, _)| at))
}

fn plain_at((file, lo, hi): super::rows::Site) -> At {
    At { file, lo: u64::from(lo), hi: u64::from(hi), tier: tiers::T0, macro_site: None }
}

/// A-applied (253r3 §4, RQ-24; WP-249 item 9): every name that trusted a
/// using-shadow because its using-declarator's edit would be written is
/// refused `shadow_declined` when that declarator's claim refuses; a refused
/// name that is itself a using-declarator declines in turn, to a fixed point.
#[allow(clippy::too_many_arguments)]
fn a_applied(
    unit: &Unit<'_>,
    sites: &Sites<'_, '_>,
    file_cache: &mut FileCache<'_>,
    classifier: &Classifier<'_, '_>,
    keys: &Keys<'_>,
    rows: &[Row],
    claims: &mut Vec<Claim>,
    main: FileId,
) {
    let ast = unit.ast();
    let wr = &ast.written_refs;
    // Each using-declaration's declarator anchors: the anchor of every name whose
    // terminal row is a `using-decl` the declaration holds.
    let proposal_of = |id| {
        let i = rows.binary_search_by_key(&id, |row| row.id).expect("classified qualifier row");
        rows[i].proposal
    };
    let mut declarator_of: HashMap<WrittenRefId, DeclId> = HashMap::new();
    for row in rows {
        let r = wr.get(row.id);
        if r.role != RefRole::UsingDecl {
            continue;
        }
        let Some(u) = r.enclosing else { continue };
        let mut cur = row.id;
        for _ in 0..MAX_NS_DEPTH {
            if proposal_of(cur) != Proposal::Tail {
                break;
            }
            match wr.get(cur).qualifier.link() {
                QualLink::Entry(q) => cur = q,
                QualLink::None | QualLink::Global | QualLink::Specifier => break,
            }
        }
        if proposal_of(cur) != Proposal::Prefix {
            declarator_of.insert(cur, u);
        }
    }
    if declarator_of.is_empty() {
        return;
    }
    let mut index: HashMap<WrittenRefId, usize> =
        claims.iter().enumerate().map(|(i, c)| (c.anchor, i)).collect();
    // The declined using-declarations, each with its declarator's pins (what
    // cures the declarator cures the names through its shadows).
    let mut declined: HashMap<DeclId, Pins> = HashMap::new();
    for (anchor, &u) in &declarator_of {
        if let Some(&i) = index.get(anchor)
            && let Stance::Refuse { pins, .. } = &claims[i].stance
        {
            let e = declined.entry(u).or_default();
            e.units.extend(pins.units.iter().copied());
            e.names.extend(pins.names.iter().copied());
        }
    }
    let mut changed = !declined.is_empty();
    while changed {
        changed = false;
        for row in rows {
            if row.through.is_empty() || !row.through.iter().any(|u| declined.contains_key(u)) {
                continue;
            }
            if index
                .get(&row.id)
                .is_some_and(|&i| matches!(claims[i].stance, Stance::Refuse { .. }))
            {
                continue;
            }
            // Pins: the units of the declined using-declarations and their
            // declarators' pins, the holder and the found declarations.
            let mut pins = holder_and_found(classifier, ast, keys, row.id, false);
            for u in &row.through {
                if let Some(dp) = declined.get(u) {
                    pins.units.insert(0, namespace_scope_unit(ast, keys, *u));
                    pins.units.extend(dp.units.iter().copied());
                    pins.names.extend(dp.names.iter().copied());
                }
            }
            let own = pins.clone();
            let stance = Stance::Refuse { reason: Reason::ShadowDeclined, pins };
            if let Some(&i) = index.get(&row.id) {
                claims[i].stance = stance;
            } else {
                let at = if let Some((file, lo, hi)) = row.site {
                    At {
                        file,
                        lo: u64::from(lo),
                        hi: u64::from(hi),
                        tier: tiers::T0,
                        macro_site: None,
                    }
                } else {
                    let Some(at) = refusal_at(unit, sites, file_cache, classifier, row.id, main)
                    else {
                        continue;
                    };
                    at
                };
                index.insert(row.id, claims.len());
                claims.push(Claim { anchor: row.id, at, stance, x_arm: false });
            }
            if let Some(&u) = declarator_of.get(&row.id)
                && !declined.contains_key(&u)
            {
                declined.insert(u, own);
                changed = true;
            }
        }
    }
}
