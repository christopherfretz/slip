//! Harness-only migration planning helpers (`docs/wp/WP-272.md`, `spec/migrate.md`
//! §9 N-D2).
//!
//! Shares the product claim builder and observes the requalification survey
//! alongside it.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::source::FileId;
use slip_model::Digest;
use slip_model::edits::{Edits, PinSite, Place, Reason, tiers};
use slip_model::editset::{Cause, EditSet, InsertSite, SetState};
use slip_model::migrate::{BasisLookup, BasisPartLoader, BasisRoot, MigrateRule};
use slip_model::transform::Ownership;

use super::blocks::{
    MigrateClaimBuilder, MigratePlan, finish_unit_plan, plan_blocks, unit_plan_input,
    write_requalify_claims,
};
use super::requalify::{self, Survey};

/// Environment variable that unlocks the harness-only migration path (`spec/migrate.md`
/// §9 N-D2).
pub const HARNESS_ENV: &str = "SLIP_HARNESS";

/// Verifies that the `SLIP_HARNESS=1` harness gate is active (`spec/migrate.md` §9 N-D2).
///
/// # Errors
///
/// Returns an error explicitly naming **N-D2** when `SLIP_HARNESS` is absent or not `"1"`.
pub fn require_harness_gate() -> Result<(), String> {
    if std::env::var_os(HARNESS_ENV).as_deref() == Some(OsStr::new("1")) {
        Ok(())
    } else {
        Err("harness-only migration command refused without SLIP_HARNESS=1 \
             (N-D2: `plan_unit` has no user CLI caller until WP-194 / K6b)"
            .to_owned())
    }
}

/// Runs the product claim writers, [`requalify::survey`] reading the block plan
/// before the requalifier's claims join it, in one pass over `unit`, returning
/// both the [`MigratePlan`] (edits, pins, consulted, counters) and the K1
/// requalification [`Survey`] (`h_violations`, `sites`, `m4.rq.*` counters).
///
/// Gated by [`require_harness_gate`] (`spec/migrate.md` §9 N-D2). Zero new planning
/// logic: every claim comes from the shared product planner.
///
/// # Errors
///
/// Returns `Err` if `SLIP_HARNESS=1` is not set, or if the product planner or
/// [`requalify::survey`] fails.
#[allow(clippy::too_many_arguments)]
pub fn plan_unit_for_harness<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    transform_id: Digest,
    basis_root: &BasisRoot,
    part_loader: &L,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<(MigratePlan, Survey), String> {
    require_harness_gate()?;
    let input = unit_plan_input(unit, subject_path);
    let mut keys = Keys::new(&input);
    let mut basis = BasisLookup::new(basis_root, part_loader);
    let sites = slip_kiln::sites::Sites::new(unit, ownership);
    let files = |f| sites.file_ref(f);
    // The product plan's claim writers in the product's order, with the survey
    // reading the block plan between them (it reads the block plan alone; the
    // requalifier's claims are not a block plan's, WP-249), taken before the
    // requalifier's claims join it.
    let mut builder = MigrateClaimBuilder::new();
    plan_blocks(unit, rule, ownership, &mut keys, &mut basis, &files, subject_path, &mut builder)?;
    // WP-351: the survey walks the directives the claims leave unpaired, so it
    // runs after them.
    let mut block_plan = builder.clone();
    write_requalify_claims(
        unit,
        rule,
        ownership,
        &mut keys,
        &mut basis,
        &files,
        subject_path,
        &mut builder,
    )?;
    block_plan.unpaired.clone_from(&builder.unpaired);
    let mut survey_basis = BasisLookup::new(basis_root, part_loader);
    let mut rq = requalify::survey(
        unit,
        rule,
        ownership,
        &mut keys,
        &mut survey_basis,
        &block_plan,
        subject_path,
    )?;
    if !builder.retained_spellings.is_empty() {
        let mut retained = BTreeMap::<Vec<u8>, BTreeMap<_, _>>::new();
        for (&(file, lo, hi), &key) in &builder.retained_spellings {
            retained.entry(subject_path(file)).or_default().insert((lo, hi), key);
        }
        for site in &mut rq.sites {
            site.retained_spelling = retained
                .get(&site.path)
                .and_then(|keys| keys.get(&(u64::from(site.lo), u64::from(site.hi))))
                .copied();
        }
    }
    Ok((finish_unit_plan(builder, transform_id, basis), rq))
}

/// Refusal-pin summary extracted from a reduced [`EditSet`] for the multi-round
/// pin-loop driver.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefusalPins {
    /// True iff `edit_set` has any refusal other than `Cause::NoEdit`.
    pub has_blocking_refusal: bool,
    /// True iff at least one blocking site refusal carries `pin none` (empty pin set
    /// or no pin entry recorded for that site).
    pub has_pin_none: bool,
    /// All unit keys pinned across every blocking refusal in `edit_set`.
    pub pin_keys: BTreeSet<Digest>,
    /// WP-361: True iff some blocking refusal is a directive contest the
    /// directive fallback set cures (it pins nothing).
    pub fallback_grows: bool,
}

/// Extracts refusal status and pin keys directly from a reduced [`EditSet`].
///
/// A set with `SetState::Accepted`, or `SetState::Refused` containing only a
/// single `Cause::NoEdit` refusal and no insertion refusals, is refusal-free
/// (`has_blocking_refusal == false`).
pub fn collect_refusal_pins(edit_set: &EditSet) -> RefusalPins {
    collect_refusal_pins_except(edit_set, &DirectiveContests::default())
}

/// WP-361: the blocking `contested` refusals of a reduced [`EditSet`] at a site a
/// claim of which carries the directive fallback note
/// ([`super::requalify::claims::fallback_note`]: a kept directive's target written from
/// the global namespace, or the insertion site of a pair the walks demoted), and
/// the directives they add to the plan's fallback set, by file and offset.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirectiveContests {
    /// The directives, by real path and offset (`DirectiveFallback`'s key).
    pub sites: BTreeSet<(Vec<u8>, u64)>,
    /// The contested ranges.
    pub ranges: BTreeSet<Place>,
    /// The contested insertion sites.
    pub inserts: BTreeSet<InsertSite>,
}

impl DirectiveContests {
    /// Whether it holds no contest.
    pub fn is_empty(&self) -> bool {
        self.sites.is_empty()
    }

    /// These contests less the ones whose directives are all in `fallback`
    /// already (the set only grows, so such a contest is not one the set cures).
    #[must_use]
    pub fn new_only(self, fallback: &BTreeSet<(Vec<u8>, u64)>) -> DirectiveContests {
        if self.sites.is_subset(fallback) { DirectiveContests::default() } else { self }
    }
}

/// WP-378: the cause each refused site's `pin none` was noted with, by its place:
/// `no_unit_holder` or `units_stay` (`spec/landed/migrate/WP-378.md`), every one
/// an observer gave, sorted.
pub fn pin_none_causes(edit_set: &EditSet) -> BTreeMap<Place, BTreeSet<String>> {
    let mut out: BTreeMap<Place, BTreeSet<String>> = BTreeMap::new();
    for r in &edit_set.reports {
        let Some(place) = r.report.place else { continue };
        let Some(cause) =
            r.report.message.strip_prefix(requalify::claims::PIN_NONE_NOTE.as_bytes())
        else {
            continue;
        };
        out.entry(place).or_default().insert(String::from_utf8_lossy(cause).into_owned());
    }
    out
}

/// WP-361: the directive contests of a reduced [`EditSet`] ([`DirectiveContests`]).
pub fn directive_contests(edit_set: &EditSet) -> DirectiveContests {
    let mut out = DirectiveContests::default();
    if edit_set.state == SetState::Accepted {
        return out;
    }
    let notes: Vec<(Place, u64)> = edit_set
        .reports
        .iter()
        .filter_map(|r| {
            let place = r.report.place?;
            let rest =
                r.report.message.strip_prefix(requalify::claims::FALLBACK_NOTE.as_bytes())?;
            let off = std::str::from_utf8(rest).ok()?.parse().ok()?;
            Some((place, off))
        })
        .collect();
    let path = |file: u64| usize::try_from(file).ok().and_then(|i| edit_set.files.get(i));
    for r in &edit_set.refusals {
        if r.cause != Cause::Contested {
            continue;
        }
        let Some(file) = r.file else { continue };
        let at = Place { file, lo: r.lo, hi: r.hi };
        for (place, off) in &notes {
            if *place == at
                && let Some(f) = path(file)
            {
                out.sites.insert((f.path.clone(), *off));
                out.ranges.insert(at);
            }
        }
    }
    for r in &edit_set.insertions.refusals {
        if r.cause != Cause::Contested {
            continue;
        }
        for (place, off) in &notes {
            if place.file == r.file
                && place.hi == r.at
                && let Some(f) = path(r.file)
            {
                out.sites.insert((f.path.clone(), *off));
                out.inserts.insert(InsertSite {
                    file: r.file,
                    at: r.at,
                    side: r.side,
                    rank: r.rank,
                });
            }
        }
    }
    out
}

/// [`collect_refusal_pins`], where the refusals of `cured` (WP-361: contests the
/// plan's directive fallback set cures) still block but pin nothing and are never
/// `pin none`.
pub fn collect_refusal_pins_except(edit_set: &EditSet, cured: &DirectiveContests) -> RefusalPins {
    let mut out = RefusalPins::default();
    if edit_set.state == SetState::Accepted {
        return out;
    }

    let mut blocking_sites = 0usize;
    for r in &edit_set.refusals {
        if r.cause == Cause::NoEdit {
            continue;
        }
        out.has_blocking_refusal = true;
        blocking_sites += 1;
        if let Some(fi) = r.file {
            let at = Place { file: fi, lo: r.lo, hi: r.hi };
            if r.cause == Cause::Contested && cured.ranges.contains(&at) {
                out.fallback_grows = true;
                continue;
            }
            let site = PinSite::Range(at);
            match edit_set.pins_of(site) {
                Some(keys) if !keys.is_empty() => out.pin_keys.extend(keys.iter().copied()),
                _ => out.has_pin_none = true,
            }
        } else {
            out.has_pin_none = true;
        }
    }

    for r in &edit_set.insertions.refusals {
        if r.cause == Cause::NoEdit {
            continue;
        }
        out.has_blocking_refusal = true;
        blocking_sites += 1;
        let at = InsertSite { file: r.file, at: r.at, side: r.side, rank: r.rank };
        if r.cause == Cause::Contested && cured.inserts.contains(&at) {
            out.fallback_grows = true;
            continue;
        }
        let site = PinSite::Insert(at);
        match edit_set.pins_of(site) {
            Some(keys) if !keys.is_empty() => out.pin_keys.extend(keys.iter().copied()),
            _ => out.has_pin_none = true,
        }
    }

    if blocking_sites == 0 && edit_set.refusals.iter().all(|r| r.cause == Cause::NoEdit) {
        out.has_blocking_refusal = false;
    }
    out
}

/// The pins of a reduced [`EditSet`]'s blocking refusals by class (WP-295, the pin
/// explanation, `spec/harness.md` §6.6): a site refusal's class is its reason
/// (`spell_rejected`, `macro_body`, …), any other refusal's its cause (`contested`, …).
/// Per class: the sites, the sites with `pin none`, and the keys they pin; per key, the
/// classes and the number of sites that pin it; the files of the `pin none` sites.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinsByClass {
    /// Class -> (sites, `pin none` sites, pinned keys).
    pub classes: BTreeMap<String, (u64, u64, BTreeSet<Digest>)>,
    /// Key -> (classes, sites).
    pub keys: BTreeMap<Digest, (BTreeSet<String>, u64)>,
    /// The edit set's file indices of the `pin none` sites (a refusal of no site has
    /// no file and is not counted here).
    pub pin_none_files: BTreeSet<u64>,
}

impl PinsByClass {
    /// Rule H-F's class (`Reason::StayNotHonoured`): a `Mixed` root opening.
    pub const HF: &'static str = "stay_not_honoured";
    /// WP-361's class: a contest the plan's directive fallback set cures.
    pub const FALLBACK: &'static str = "directive_fallback";

    /// The pin split of a round (WP-295, conv-plan-2 §2): of the pinned keys not in
    /// `in_force`, those some class other than H-F pins (per-use pins) and those only
    /// H-F pins; and the H-F roots (the sites of H-F's class).
    pub fn split(&self, in_force: &BTreeSet<Digest>) -> PinSplit {
        let (mut per_use, mut hf_only) = (0, 0);
        for (k, (classes, _)) in &self.keys {
            if in_force.contains(k) {
                continue;
            }
            if classes.iter().all(|c| c == Self::HF) {
                hf_only += 1;
            } else {
                per_use += 1;
            }
        }
        PinSplit { per_use, hf_only, hf_roots: self.classes.get(Self::HF).map_or(0, |c| c.0) }
    }
}

/// See [`PinsByClass::split`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PinSplit {
    pub per_use: u64,
    pub hf_only: u64,
    pub hf_roots: u64,
}

/// Attributes each blocking refusal's pins to its class (see [`PinsByClass`]).
pub fn pins_by_class(edit_set: &EditSet) -> PinsByClass {
    pins_by_class_except(edit_set, &DirectiveContests::default())
}

/// [`pins_by_class`], where the refusals of `cured` (WP-361) are of the class
/// [`PinsByClass::FALLBACK`] and pin nothing (never `pin none`).
pub fn pins_by_class_except(edit_set: &EditSet, cured: &DirectiveContests) -> PinsByClass {
    let mut out = PinsByClass::default();
    if edit_set.state == SetState::Accepted {
        return out;
    }
    let mut note = |class: String, site: Option<PinSite>| {
        let is_cured = match site {
            Some(PinSite::Range(at)) => cured.ranges.contains(&at),
            Some(PinSite::Insert(at)) => cured.inserts.contains(&at),
            None => false,
        };
        if is_cured && class == Cause::Contested.name() {
            out.classes.entry(PinsByClass::FALLBACK.to_owned()).or_default().0 += 1;
            return;
        }
        let pins = site.and_then(|s| edit_set.pins_of(s)).unwrap_or(&[]);
        let e = out.classes.entry(class.clone()).or_default();
        e.0 += 1;
        if pins.is_empty() {
            e.1 += 1;
            if let Some(
                PinSite::Range(Place { file, .. }) | PinSite::Insert(InsertSite { file, .. }),
            ) = site
            {
                out.pin_none_files.insert(file);
            }
        }
        for k in pins {
            e.2.insert(*k);
            let ke = out.keys.entry(*k).or_default();
            ke.0.insert(class.clone());
            ke.1 += 1;
        }
    };
    let class_of = |cause: Cause, reason: Reason| {
        if cause == Cause::SiteRefused { reason.name() } else { cause.name() }.to_owned()
    };
    for r in &edit_set.refusals {
        if r.cause == Cause::NoEdit {
            continue;
        }
        let site = r.file.map(|fi| PinSite::Range(Place { file: fi, lo: r.lo, hi: r.hi }));
        note(class_of(r.cause, r.reason), site);
    }
    for r in &edit_set.insertions.refusals {
        if r.cause == Cause::NoEdit {
            continue;
        }
        let site =
            PinSite::Insert(InsertSite { file: r.file, at: r.at, side: r.side, rank: r.rank });
        note(class_of(r.cause, r.reason), Some(site));
    }
    out
}

/// Per-round refusal and wrap counts computed from a reduced [`EditSet`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoundRefusalCounts {
    /// Block-level refusals by reason name (`stay_not_honoured`, `macro_body`,
    /// `include_split`, `inline_mismatch`, `unkeyed_unit`, …).
    pub block_refusals: BTreeMap<String, u64>,
    /// Requalification-level refusals by cause name (populated as requalify claim
    /// writers land; K1 P0 `split`/`view_split` are tracked beside this).
    pub requalify_refusals: BTreeMap<String, u64>,
    /// Contested/divergent edit-set refusals by cause name (`contested`, `divergent`, …).
    pub contested: BTreeMap<String, u64>,
    /// Number of `Reason::StayNotHonoured` refusals in the round.
    pub stay_not_honoured: u64,
    /// Number of accepted wrap insertions (`edit_set.insertions.edits.len()`).
    pub wraps: u64,
    /// The cause notes of the round's wrap refusals (design 194r §2.6, WP-300): the
    /// `note` reports `stay_not_honoured: <cause>`, by cause, one per refused root
    /// opening.
    pub wrap_causes: BTreeMap<String, u64>,
}

/// The prefix of the `note` report a wrap refusal carries (`spec/migrate.md` §9.2).
pub const WRAP_CAUSE_PREFIX: &str = "stay_not_honoured: ";

fn record_site_refusal(
    edit_set: &EditSet,
    cause: Cause,
    reason: Reason,
    site: Option<PinSite>,
    out: &mut RoundRefusalCounts,
) {
    if cause == Cause::NoEdit {
        return;
    }
    if matches!(cause, Cause::Contested | Cause::Divergent | Cause::Overlap | Cause::MixedSet) {
        *out.contested.entry(cause.name().to_owned()).or_insert(0) += 1;
        return;
    }
    if cause == Cause::SiteRefused {
        let mut reasons: BTreeSet<Reason> = BTreeSet::new();
        reasons.insert(reason);
        if let Some(s) = site
            && let Some(extra) = edit_set.pin_reasons_of(s)
        {
            reasons.extend(extra.iter().copied());
        }
        for r in reasons {
            if r == Reason::StayNotHonoured {
                out.stay_not_honoured += 1;
            }
            *out.block_refusals.entry(r.name().to_owned()).or_insert(0) += 1;
        }
        return;
    }
    *out.block_refusals.entry(cause.name().to_owned()).or_insert(0) += 1;
}

/// The tier-2 claim sites of the observers' sections, by path and range: the
/// ranges of an owned replacement list some observer claimed at tier 2
/// (`spec/migrate.md` §11.8, `spec/landed/migrate/WP-373.md`).
pub fn t2_claim_sites<'a>(
    sections: impl IntoIterator<Item = &'a Edits>,
) -> BTreeSet<(Vec<u8>, u64, u64)> {
    let mut out = BTreeSet::new();
    for e in sections {
        for c in e.claims.iter().filter(|c| c.tiers & tiers::T2 != 0) {
            if let Some(f) = e.files.get(c.file as usize) {
                out.insert((f.path.clone(), c.lo, c.hi));
            }
        }
    }
    out
}

/// `m4.rq.t2.contested` (design macro-sites §5.4 across observers, package B1):
/// the edit set's `contested` and `divergent` refusals at a tier-2 claim site
/// (`t2_sites`, [`t2_claim_sites`]). A map counter reads one observer; this one
/// reads the reduced set.
pub fn t2_contested(edit_set: &EditSet, t2_sites: &BTreeSet<(Vec<u8>, u64, u64)>) -> u64 {
    edit_set
        .refusals
        .iter()
        .filter(|r| matches!(r.cause, Cause::Contested | Cause::Divergent))
        .filter(|r| {
            r.file
                .and_then(|fi| edit_set.files.get(fi as usize))
                .is_some_and(|f| t2_sites.contains(&(f.path.clone(), r.lo, r.hi)))
        })
        .count() as u64
}

/// Counts block refusals by reason, contested refusals by kind, `stay_not_honoured`,
/// and wraps from `edit_set`.
pub fn count_edit_set_refusals(edit_set: &EditSet) -> RoundRefusalCounts {
    let mut out = RoundRefusalCounts {
        wraps: edit_set.insertions.edits.len() as u64,
        ..RoundRefusalCounts::default()
    };
    for r in &edit_set.refusals {
        let site = r.file.map(|fi| PinSite::Range(Place { file: fi, lo: r.lo, hi: r.hi }));
        record_site_refusal(edit_set, r.cause, r.reason, site, &mut out);
    }
    for r in &edit_set.insertions.refusals {
        let site = Some(PinSite::Insert(InsertSite {
            file: r.file,
            at: r.at,
            side: r.side,
            rank: r.rank,
        }));
        record_site_refusal(edit_set, r.cause, r.reason, site, &mut out);
    }
    for rep in &edit_set.reports {
        if let Some(cause) = rep.report.message.strip_prefix(WRAP_CAUSE_PREFIX.as_bytes()) {
            *out.wrap_causes.entry(String::from_utf8_lossy(cause).into_owned()).or_insert(0) += 1;
        }
    }
    out
}
