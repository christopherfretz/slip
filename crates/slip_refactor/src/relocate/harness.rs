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
use slip_model::editset::{Cause, EditSet, InsertSite};
use slip_model::migrate::{BasisLookup, BasisPartLoader, BasisRoot, MigrateRule};
use slip_model::transform::Ownership;

use super::blocks::{
    MigrateClaimBuilder, MigratePlan, Wanted, finish_unit_plan, plan_blocks, unit_plan_input,
    write_requalify_claims,
};
use super::requalify::{self, Survey};

/// Paste-only arguments need not have a written-reference row at all.
/// Carry their actual operand locations from the same pre-image parse.
#[must_use]
pub fn pasted_arguments(unit: &Unit<'_>) -> Vec<u8> {
    use slip_kiln::kiln::pp::{MadeKind, SpelledIn};
    let Some(pp) = unit.pp_record() else { return Vec::new() };
    let sm = unit.sm();
    let mut files = BTreeMap::<&[u8], BTreeSet<u32>>::new();
    for loc in pp.mades() {
        let Some(made) = pp.made(sm, loc) else { continue };
        if made.kind != MadeKind::Paste {
            continue;
        }
        for &operand in made.operands {
            if let SpelledIn::Arg(at) = pp.spelled_in(sm, operand)
                && let Some((file, offset)) = sm.offset_of(at)
                && let Some(path) = unit.real_path(file)
            {
                files.entry(path).or_default().insert(offset);
            }
        }
    }
    let mut e = slip_model::wire::Encoder::new();
    for (path, offsets) in files {
        e.bytes(path).count(offsets.len());
        for offset in offsets {
            e.uv(u64::from(offset));
        }
    }
    e.into_bytes()
}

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
    plan_unit_with_judge_sites(
        unit,
        rule,
        ownership,
        transform_id,
        basis_root,
        part_loader,
        subject_path,
        false,
    )
}

/// As [`plan_unit_for_harness`], with optional D-1 offers from the claim writer.
///
/// # Errors
///
/// The ordinary planning and survey failures.
#[allow(clippy::too_many_arguments)]
pub fn plan_unit_with_judge_sites<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    transform_id: Digest,
    basis_root: &BasisRoot,
    part_loader: &L,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    judge_sites: bool,
) -> Result<(MigratePlan, Survey), String> {
    plan_unit_as_worker(
        unit,
        rule,
        ownership,
        transform_id,
        basis_root,
        part_loader,
        subject_path,
        judge_sites,
        (false, false, false),
    )
}

/// As [`plan_unit_with_judge_sites`], with what the worker is told of the run:
/// site ladders, a judged control and a closed world that holds.
///
/// # Errors
///
/// The ordinary planning and survey failures.
#[allow(clippy::too_many_arguments)]
pub fn plan_unit_as_worker<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    transform_id: Digest,
    basis_root: &BasisRoot,
    part_loader: &L,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    judge_sites: bool,
    (site_ladders, judged, closed_world): (bool, bool, bool),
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
    builder.site_ladders = judge_sites && site_ladders;
    builder.judged = builder.site_ladders && judged;
    builder.closed_world = closed_world;
    plan_blocks(unit, rule, ownership, &mut keys, &mut basis, &files, subject_path, &mut builder)?;
    // WP-351: the survey walks the directives the claims leave unpaired, so it
    // runs after them.
    let mut block_plan = builder.clone();
    if judge_sites {
        builder.enable_judge_sites();
    }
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
    if !builder.specializations.is_empty() {
        for site in &mut rq.sites {
            let written = site.declaration.and_then(|key| builder.specializations.get(&key));
            site.specialization = written.into_iter().flatten().copied().collect();
        }
    }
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

/// Runs only the product claim writers (`plan_blocks` and
/// `write_requalify_claims`) needed for round >= 1 placement discovery
/// (WP-482): skips `requalify::survey`, `s2_linkage::check` (WP-1040), chain
/// capture, judge-site capture, and `finish_unit_plan`, constructing neither
/// [`MigratePlan`] nor [`Survey`].
///
/// # Errors
///
/// Returns `Err` if `SLIP_HARNESS=1` is not set, or if `plan_blocks` or
/// `write_requalify_claims` fails.
#[allow(clippy::too_many_arguments)]
pub fn discover_round_placements<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    basis_root: &BasisRoot,
    part_loader: &L,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<(), String> {
    require_harness_gate()?;
    ask_placements(unit, rule, ownership, basis_root, part_loader, subject_path)
}

/// [`discover_round_placements`] behind its gate: plans `unit` and drops the claims.
/// The unit keeps what its placement questions relied on.
fn ask_placements<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    basis_root: &BasisRoot,
    part_loader: &L,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<(), String> {
    let input = unit_plan_input(unit, subject_path);
    let mut keys = Keys::new(&input);
    let mut basis = BasisLookup::new(basis_root, part_loader);
    let sites = slip_kiln::sites::Sites::new(unit, ownership);
    let files = |f| sites.file_ref(f);
    let mut builder = MigrateClaimBuilder::new();
    builder.wanted = Wanted::Placements;
    plan_blocks(unit, rule, ownership, &mut keys, &mut basis, &files, subject_path, &mut builder)?;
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
    Ok(())
}

/// WP-404: the `spell_rejected` codes of a reduced [`EditSet`]'s refused sites, from
/// the note each such refusal carries at its site
/// ([`requalify::rejected::SPELL_NOTE`]); a site observers refuse for different codes
/// has each.
pub fn spell_rejected_codes(edit_set: &EditSet) -> BTreeMap<Place, BTreeSet<String>> {
    let mut out: BTreeMap<Place, BTreeSet<String>> = BTreeMap::new();
    for r in &edit_set.reports {
        let Some(place) = r.report.place else { continue };
        let Some(code) = r.report.message.strip_prefix(requalify::rejected::SPELL_NOTE.as_bytes())
        else {
            continue;
        };
        out.entry(place).or_default().insert(String::from_utf8_lossy(code).into_owned());
    }
    out
}

/// A replacement at this exact argument site relies on the split stringization certificate.
pub const STRINGIZED_SPLIT_NOTE: &[u8] = b"stringized split certificate";

pub(super) const LOOKUP_BLOCKER_NOTE: &str = "lookup waits for opening: ";

pub(super) fn lookup_blocker_id(path: &[u8], lo: u64, hi: u64) -> Digest {
    let mut encoder = slip_model::wire::Encoder::new();
    encoder.bytes(path).uv(lo).uv(hi);
    slip_model::hash::content_digest(&encoder.into_bytes())
}

/// M-0 (macro viability §3.5): the accepted edits of a reduced [`EditSet`] at a macro
/// site, by the tier they were claimed at (`spec/edits.md` §2.2): written in a macro
/// argument (tier 1) or in a replacement list (tier 2). An edit claimed at both tiers
/// counts in both; an insertion is never at a macro site.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MacroEdits {
    pub tier1: u64,
    pub tier2: u64,
}

/// See [`MacroEdits`].
pub fn macro_edits_by_tier(edit_set: &EditSet) -> MacroEdits {
    let count = |tier: u64| edit_set.edits.iter().filter(|e| e.tiers & tier != 0).count() as u64;
    MacroEdits { tier1: count(tiers::T1), tier2: count(tiers::T2) }
}

/// Per-round refusal and wrap counts computed from a reduced [`EditSet`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoundRefusalCounts {
    /// Block-level refusals by reason name (`stay_not_honoured`, `macro_body`,
    /// `include_split`, `inline_mismatch`, `unkeyed_unit`, …).
    pub block_refusals: BTreeMap<String, u64>,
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
        wraps: edit_set.insertion_count() as u64,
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

#[cfg(test)]
mod placement_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::FileRef;
    use slip_model::edits::MacroSite;
    use slip_model::editset::{Edit, SCHEME, SetInsertions, SetState};

    fn key(name: &[u8]) -> Digest {
        slip_model::hash::content_digest(name)
    }

    fn set(state: SetState) -> EditSet {
        EditSet {
            scheme: SCHEME,
            plan: Digest([1; 32]),
            round: 1,
            transform: Digest([2; 32]),
            basis: Digest([3; 32]),
            state,
            files: vec![FileRef { path: b"/a.h".to_vec(), size: 100, content: key(b"a.h") }],
            subjects: vec![],
            rules: vec![],
            edits: vec![],
            groups: vec![],
            changed: vec![],
            kept: vec![],
            unresolved: vec![],
            refusals: vec![],
            reports: vec![],
            failures: vec![],
            unparsed: vec![],
            counters: vec![],
            instances: vec![],
            unresolved_reasons: vec![],
            insertions: SetInsertions::default(),
            pins: vec![],
            residue: Vec::new(),
            flat: None,
        }
    }

    fn in_macro(yes: bool) -> Option<MacroSite> {
        yes.then(|| MacroSite { name_start: 0, name: b"M".to_vec() })
    }

    /// M-0: accepted edits at a macro site by tier, an edit claimed at tiers 0 and
    /// 1 counting as tier 1 and a tier-0 edit in neither.
    #[test]
    fn wp382_macro_edits_split_by_tier() {
        let mut s = set(SetState::Accepted);
        for (lo, t) in [
            (0, tiers::T1),
            (10, tiers::T0 | tiers::T1),
            (20, tiers::T1),
            (30, tiers::T2),
            (40, tiers::T0),
        ] {
            s.edits.push(Edit {
                file: 0,
                lo,
                hi: lo + 2,
                pieces: vec![],
                subjects: vec![],
                tiers: t,
                macro_site: in_macro(t != tiers::T0),
                notes: vec![],
                observers: 1,
                votes: 1,
                first: vec![],
            });
        }
        assert_eq!(macro_edits_by_tier(&s), MacroEdits { tier1: 3, tier2: 1 });
        assert_eq!(macro_edits_by_tier(&set(SetState::Accepted)), MacroEdits::default());
    }
}
