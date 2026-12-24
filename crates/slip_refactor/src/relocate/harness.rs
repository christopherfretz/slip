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

/// The text of the reader's macro arguments that a `##` joined, and the text
/// that a `#` made a string of: from the first to the last token, per file. Such
/// an argument need not have a written-reference row at all. The locations are
/// those that Kiln recorded in the same pre-image parse.
#[must_use]
pub fn operator_arguments(unit: &Unit<'_>) -> Vec<u8> {
    use slip_kiln::kiln::pp::{MadeKind, SpelledIn};
    let Some(pp) = unit.pp_record() else { return Vec::new() };
    let sm = unit.sm();
    let written = |at| {
        let (file, offset) = sm.offset_of(at)?;
        Some((unit.real_path(file)?, offset))
    };
    let mut files = BTreeMap::<(&[u8], bool), BTreeSet<(u32, u32)>>::new();
    for loc in pp.mades() {
        let Some(made) = pp.made(sm, loc) else { continue };
        if made.kind == MadeKind::Paste {
            for &operand in made.operands {
                if let SpelledIn::Arg(at) = pp.spelled_in(sm, operand)
                    && let Some((path, offset)) = written(at)
                {
                    files.entry((path, false)).or_default().insert((offset, offset));
                }
            }
            continue;
        }
        // The tokens of one argument of an invocation in a file are one run of
        // its text. Those of a forwarded argument can have others between.
        let mut run = None;
        for (token, _) in pp.stringized_tokens(sm, loc).into_iter().flatten() {
            let (at, direct) = match pp.spelled_in(sm, token) {
                SpelledIn::File(at) => (at, true),
                SpelledIn::Arg(at) => (at, false),
                _ => continue,
            };
            let Some((path, offset)) = written(at) else { continue };
            match &mut run {
                Some((of, _, hi)) if direct && *of == path && *hi <= offset => *hi = offset,
                _ => {
                    if let Some((of, lo, hi)) = run.replace((path, offset, offset)) {
                        files.entry((of, true)).or_default().insert((lo, hi));
                    }
                }
            }
        }
        if let Some((of, lo, hi)) = run {
            files.entry((of, true)).or_default().insert((lo, hi));
        }
    }
    let mut e = slip_model::wire::Encoder::new();
    for ((path, stringized), ranges) in files {
        e.bytes(path).bool(stringized).count(ranges.len());
        for (lo, hi) in ranges {
            e.uv(u64::from(lo)).uv(u64::from(hi));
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
    plan_unit_with_census(
        unit,
        rule,
        ownership,
        transform_id,
        basis_root,
        part_loader,
        subject_path,
        judge_sites,
        false,
        (false, false),
    )
}

/// As [`plan_unit_with_judge_sites`], with the refusal-chain census
/// ([`super::chains`]) in `Survey::chains` when `census` is set. The census
/// only observes: the plan is the same either way.
///
/// # Errors
///
/// The ordinary planning and survey failures.
#[allow(clippy::too_many_arguments)]
pub fn plan_unit_with_census<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    transform_id: Digest,
    basis_root: &BasisRoot,
    part_loader: &L,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    judge_sites: bool,
    census: bool,
    (site_ladders, judged): (bool, bool),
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
    if census {
        builder.enable_chains();
    }
    plan_blocks(unit, rule, ownership, &mut keys, &mut basis, &files, subject_path, &mut builder)?;
    // WP-351: the survey walks the directives the claims leave unpaired, so it
    // runs after them. The block plan's chains are taken before its copy is made.
    let block_chains = builder.take_chains();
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
    let mut chains = block_chains;
    chains.extend(builder.take_chains());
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
    rq.chains = chains;
    Ok((finish_unit_plan(builder, transform_id, basis), rq))
}

/// Runs only the product claim writers (`plan_blocks` and
/// `write_requalify_claims`) needed for round >= 1 placement discovery
/// (WP-482): skips `requalify::survey`, `s2_linkage::find_culprits`, chain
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
    let input = unit_plan_input(unit, subject_path);
    let mut keys = Keys::new(&input);
    let mut basis = BasisLookup::new(basis_root, part_loader);
    let sites = slip_kiln::sites::Sites::new(unit, ownership);
    let files = |f| sites.file_ref(f);
    let mut builder = MigrateClaimBuilder::new();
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

/// The original directive offsets carried by a guarded pair that survived reduction.
pub fn guarded_directive_pair_origins(
    edit: &slip_model::editset::InsertEdit,
) -> impl Iterator<Item = u64> + '_ {
    edit.notes.iter().filter_map(|note| {
        let raw = note.strip_prefix(requalify::claims::GUARDED_PAIR_NOTE.as_bytes())?;
        let offset = std::str::from_utf8(raw).ok()?.parse().ok()?;
        (offset < edit.token.lo && edit.token.hi == edit.at).then_some(offset)
    })
}

/// Same as [`guarded_directive_pair_origins`], reading a settled insertion's
/// preserved metadata from flat edit provenance (`spec/edits.md` §8, M4; WP-464).
pub fn guarded_directive_pair_flat_origins(
    prov: &slip_model::editset::EditProvenance,
) -> impl Iterator<Item = u64> + '_ {
    prov.notes.iter().filter_map(|note| {
        let raw = note.strip_prefix(requalify::claims::GUARDED_PAIR_NOTE.as_bytes())?;
        let offset: u64 = std::str::from_utf8(raw).ok()?.parse().ok()?;
        prov.origins
            .iter()
            .filter_map(|o| o.insertion)
            .any(|ins| offset < ins.token.lo && ins.token.hi == ins.at)
            .then_some(offset)
    })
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
    collect_refusal_pins_deferring(edit_set, cured, &BTreeSet::new())
}

/// Ignore candidate-site pins for this fold while retaining its refused state.
pub fn collect_refusal_pins_deferring(
    edit_set: &EditSet,
    cured: &DirectiveContests,
    deferred: &BTreeSet<Place>,
) -> RefusalPins {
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
            if r.macro_site.is_none() && can_defer(r.cause, r.reason) && deferred.contains(&at) {
                continue;
            }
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
    /// M-0 (macro viability §3.5): the keys some refusal with a macro (`macro=true` in
    /// the pin explanation) pins.
    pub macro_keys: BTreeSet<Digest>,
    /// M-0: the keys some refusal without a macro pins.
    pub other_keys: BTreeSet<Digest>,
    /// M-0: the `pin none` refusals with a macro, by class (the class names the
    /// tier where the reason does, `spec/edits.md` §2.2: `macro_body` is tier 2,
    /// `pasted` tier 3, `crossing` X).
    pub macro_pin_none: BTreeMap<String, u64>,
    /// WP-404: the `spell_rejected` sites by [`spell_class`] (`spell_rejected:<code>`);
    /// they sum to the class's sites.
    pub spell: BTreeMap<String, u64>,
    /// WP-404: per key some `spell_rejected` site pins, the [`spell_class`]es of
    /// those sites.
    pub spell_keys: BTreeMap<Digest, BTreeSet<String>>,
    /// Per pinned key, per class of the sites that pin it (a `spell_rejected` site's
    /// as its [`spell_class`]), the first such site in the edit set's order and how
    /// many sites of the class pin the key: the `adopted` lines of the pin
    /// explanation (`spec/harness.md` §6.6).
    pub origins: BTreeMap<Digest, BTreeMap<String, PinOrigin>>,
}

/// The first refused site of one class that pins a key (see [`PinsByClass::origins`]):
/// the refusal's subject and display name, its site, and the class's sites that pin
/// the key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinOrigin {
    pub subject: Option<Digest>,
    pub display: Option<String>,
    /// The edit set's file index, then `lo` and `hi` (an insertion site's both its
    /// offset).
    pub file: Option<u64>,
    pub lo: u64,
    pub hi: u64,
    pub sites: u64,
}

impl PinsByClass {
    /// Records `origin` as the origin of each of `pins` in `class` unless an earlier
    /// site of that class pinned it, and counts the site.
    fn note_origins(&mut self, pins: &[Digest], class: &str, origin: OriginRef<'_>) {
        for k in pins {
            let by_class = self.origins.entry(*k).or_default();
            by_class.entry(class.to_owned()).or_insert_with(|| origin.record()).sites += 1;
        }
    }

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

    /// WP-404: the classes of the sites that pin `key`, a `spell_rejected` site's as
    /// its [`spell_class`].
    pub fn key_classes(&self, key: &Digest) -> BTreeSet<String> {
        let Some((classes, _)) = self.keys.get(key) else { return BTreeSet::new() };
        let spell = Reason::SpellRejected.name();
        let mut out: BTreeSet<String> = classes.iter().filter(|c| *c != spell).cloned().collect();
        if classes.iter().any(|c| c == spell) {
            match self.spell_keys.get(key) {
                Some(s) => out.extend(s.iter().cloned()),
                None => {
                    out.insert(spell_class(None));
                }
            }
        }
        out
    }

    /// M-0 (macro viability §3.5): whether `key` is held by a refused macro site
    /// alone: a refusal with a macro pins it and no refusal without one does.
    pub fn macro_only(&self, key: &Digest) -> bool {
        self.macro_keys.contains(key) && !self.other_keys.contains(key)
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
    pins_by_class_deferring(edit_set, cured, &BTreeSet::new())
}

/// A refused site, borrowed, as a [`PinOrigin`] records it.
#[derive(Clone, Copy)]
struct OriginRef<'a> {
    subject: Option<Digest>,
    display: Option<&'a str>,
    file: Option<u64>,
    lo: u64,
    hi: u64,
}

impl OriginRef<'_> {
    fn record(self) -> PinOrigin {
        PinOrigin {
            subject: self.subject,
            display: self.display.map(str::to_owned),
            file: self.file,
            lo: self.lo,
            hi: self.hi,
            sites: 0,
        }
    }
}

/// Classify only the pins available to this fold.
pub fn pins_by_class_deferring(
    edit_set: &EditSet,
    cured: &DirectiveContests,
    deferred: &BTreeSet<Place>,
) -> PinsByClass {
    let mut out = PinsByClass::default();
    if edit_set.state == SetState::Accepted {
        return out;
    }
    // WP-404: the `spell_rejected` sites by code, and the codes that pin each key.
    let codes = spell_rejected_codes(edit_set);
    let arms = visibility_arms(edit_set);
    let mut note = |cause: Cause,
                    reason: Reason,
                    site: Option<PinSite>,
                    in_macro: bool,
                    origin: OriginRef<'_>| {
        if !in_macro
            && can_defer(cause, reason)
            && matches!(site, Some(PinSite::Range(at)) if deferred.contains(&at))
        {
            return;
        }
        let class =
            if cause == Cause::SiteRefused { reason.name() } else { cause.name() }.to_owned();
        if cause == Cause::NoEdit {
            return;
        }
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
            if in_macro {
                *out.macro_pin_none.entry(class.clone()).or_default() += 1;
            }
            if let Some(
                PinSite::Range(Place { file, .. }) | PinSite::Insert(InsertSite { file, .. }),
            ) = site
            {
                out.pin_none_files.insert(file);
            }
        }
        let held_by = if in_macro { &mut out.macro_keys } else { &mut out.other_keys };
        held_by.extend(pins.iter().copied());
        let at = match site {
            Some(PinSite::Range(at)) => Some(at),
            _ => None,
        };
        let origin_class = origin_class(&class, (cause, reason), at, (&codes, &arms));
        for k in pins {
            e.2.insert(*k);
            let ke = out.keys.entry(*k).or_default();
            ke.0.insert(class.clone());
            ke.1 += 1;
        }
        out.note_origins(pins, &origin_class, origin);
    };
    for r in &edit_set.refusals {
        let site = r.file.map(|fi| PinSite::Range(Place { file: fi, lo: r.lo, hi: r.hi }));
        let origin = OriginRef {
            subject: r.subject,
            display: r.display.as_deref(),
            file: r.file,
            lo: r.lo,
            hi: r.hi,
        };
        note(r.cause, r.reason, site, r.macro_site.is_some(), origin);
    }
    for r in &edit_set.insertions.refusals {
        let site =
            PinSite::Insert(InsertSite { file: r.file, at: r.at, side: r.side, rank: r.rank });
        let origin = OriginRef {
            subject: r.subject,
            display: r.display.as_deref(),
            file: Some(r.file),
            lo: r.at,
            hi: r.at,
        };
        note(r.cause, r.reason, Some(site), r.macro_site.is_some(), origin);
    }
    for r in &edit_set.refusals {
        if r.cause != Cause::SiteRefused || r.reason != Reason::SpellRejected {
            continue;
        }
        let place = r.file.map(|file| Place { file, lo: r.lo, hi: r.hi });
        if r.macro_site.is_none() && place.is_some_and(|p| deferred.contains(&p)) {
            continue;
        }
        let class = spell_class(place.and_then(|p| codes.get(&p)));
        *out.spell.entry(class.clone()).or_default() += 1;
        for k in place.and_then(|p| edit_set.pins_of(PinSite::Range(p))).unwrap_or(&[]) {
            out.spell_keys.entry(*k).or_default().insert(class.clone());
        }
    }
    out
}

fn can_defer(cause: Cause, reason: Reason) -> bool {
    matches!(
        (cause, reason),
        (Cause::SiteRefused, Reason::SpellRejected | Reason::DeclaratorPlacementUnknown)
            | (Cause::Divergent, _)
    )
}

/// The rules that refused each `directive_visibility_unknown` site of a reduced
/// [`EditSet`], from the note each such refusal carries at its site
/// ([`requalify::VISIBILITY_NOTE`]); a site observers refuse by different rules has
/// each.
pub fn visibility_arms(edit_set: &EditSet) -> BTreeMap<Place, BTreeSet<String>> {
    let mut out: BTreeMap<Place, BTreeSet<String>> = BTreeMap::new();
    for r in &edit_set.reports {
        let Some(place) = r.report.place else { continue };
        let Some(arm) = r.report.message.strip_prefix(requalify::VISIBILITY_NOTE.as_bytes()) else {
            continue;
        };
        out.entry(place).or_default().insert(String::from_utf8_lossy(arm).into_owned());
    }
    out
}

/// A `directive_visibility_unknown` site's class in the pin explanation's `adopted`
/// lines: `directive_visibility_unknown:<arms>` (comma-separated), or
/// `directive_visibility_unknown:unnoted` for a site with no note.
pub fn visibility_class(arms: Option<&BTreeSet<String>>) -> String {
    let name = Reason::DirectiveVisibilityUnknown.name();
    match arms {
        Some(a) if !a.is_empty() => {
            format!("{name}:{}", a.iter().map(String::as_str).collect::<Vec<_>>().join(","))
        }
        _ => format!("{name}:unnoted"),
    }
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

/// On a claim whose uses of one macro argument disagree: its rooted text is
/// offered to the judge.
pub const ROOTED_ARGUMENT_NOTE: &[u8] = b"rooted_argument";

pub(super) const LOOKUP_BLOCKER_NOTE: &str = "lookup waits for opening: ";

pub(super) fn lookup_blocker_id(path: &[u8], lo: u64, hi: u64) -> Digest {
    let mut encoder = slip_model::wire::Encoder::new();
    encoder.bytes(path).uv(lo).uv(hi);
    slip_model::hash::content_digest(&encoder.into_bytes())
}

/// File-text lookup and declarator-placement refusals to revisit after this
/// round adopts a pin for their refused opening(s). Every refusing reader must
/// record the same exact blocker set, and every blocker opening must adopt at
/// least one fresh pin and not have been retried already. The refusal still
/// prevents publishing the current image.
pub fn lookup_retries(
    edit_set: &EditSet,
    adopted: &BTreeSet<Digest>,
    retried: &BTreeSet<Digest>,
) -> BTreeMap<Place, Vec<Digest>> {
    let opening_ids: BTreeSet<_> = edit_set
        .refusals
        .iter()
        .filter_map(|r| {
            let is_opening_refusal = r.cause == Cause::SiteRefused
                && (r.reason == Reason::StayNotHonoured
                    || (matches!(r.reason, Reason::MacroBody | Reason::Crossing)
                        && r.macro_site.is_some()));
            if !is_opening_refusal {
                return None;
            }
            let place = Place { file: r.file?, lo: r.lo, hi: r.hi };
            let pins = edit_set.pins_of(PinSite::Range(place))?;
            let file = edit_set.files.get(usize::try_from(place.file).ok()?)?;
            let id = lookup_blocker_id(&file.path, r.lo, r.hi);
            (pins.iter().any(|pin| !adopted.contains(pin)) && !retried.contains(&id)).then_some(id)
        })
        .collect();
    if opening_ids.is_empty() {
        return BTreeMap::new();
    }
    let mut receipts: BTreeMap<Place, (Option<Vec<Digest>>, u64)> = BTreeMap::new();
    for report in &edit_set.reports {
        let Some(place) = report.report.place else { continue };
        let Some(raw) = report.report.message.strip_prefix(LOOKUP_BLOCKER_NOTE.as_bytes()) else {
            continue;
        };
        let openings = std::str::from_utf8(raw).ok().and_then(|s| {
            let mut ids = s.split(',').map(Digest::from_hex).collect::<Option<Vec<_>>>()?;
            if ids.is_empty() {
                return None;
            }
            ids.sort_unstable();
            ids.dedup();
            Some(ids)
        });
        receipts
            .entry(place)
            .and_modify(|(ids, readers)| {
                if *ids != openings {
                    *ids = None;
                }
                *readers += report.observers;
            })
            .or_insert((openings, report.observers));
    }
    edit_set
        .refusals
        .iter()
        .filter_map(|r| {
            if r.cause != Cause::SiteRefused
                || !matches!(r.reason, Reason::SpellRejected | Reason::DeclaratorPlacementUnknown)
                || r.macro_site.is_some()
            {
                return None;
            }
            let place = Place { file: r.file?, lo: r.lo, hi: r.hi };
            let (Some(openings), readers) = receipts.get(&place)? else { return None };
            (*readers == r.observers
                && !openings.is_empty()
                && openings.iter().all(|id| opening_ids.contains(id)))
            .then(|| (place, openings.clone()))
        })
        .collect()
}

/// The notes of a reduced edit set's refused sites that name a code, by place.
type SiteNotes = BTreeMap<Place, BTreeSet<String>>;

/// The class an `adopted` line gives a refused site (`spec/harness.md` §6.6): a
/// `spell_rejected` site's names its codes, as `key_classes` does, and a
/// `directive_visibility_unknown` site's the rules that refused it; any other is
/// the site's `class`.
fn origin_class(
    class: &str,
    (cause, reason): (Cause, Reason),
    at: Option<Place>,
    (codes, arms): (&SiteNotes, &SiteNotes),
) -> String {
    match (cause, reason) {
        (Cause::SiteRefused, Reason::SpellRejected) => {
            spell_class(at.and_then(|at| codes.get(&at)))
        }
        (Cause::SiteRefused, Reason::DirectiveVisibilityUnknown) => {
            visibility_class(at.and_then(|at| arms.get(&at)))
        }
        _ => class.to_owned(),
    }
}

/// WP-404: the class of a `spell_rejected` site with `codes`,
/// `spell_rejected:<code>` (codes comma-separated when observers disagree;
/// `spell_rejected:unnoted` with none).
pub fn spell_class(codes: Option<&BTreeSet<String>>) -> String {
    match codes {
        Some(c) if !c.is_empty() => {
            format!("spell_rejected:{}", c.iter().map(String::as_str).collect::<Vec<_>>().join(","))
        }
        _ => "spell_rejected:unnoted".to_owned(),
    }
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
mod tests {
    use super::*;
    use slip_model::FileRef;
    use slip_model::edits::{MacroSite, PinEntry, Report, Severity, Side};
    use slip_model::editset::{Edit, InsertRefusal, Refusal, Reported, SCHEME, SetInsertions};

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

    #[test]
    fn lookup_retry_requires_a_new_pin_for_the_named_opening() {
        let mut set = refused();
        set.refusals[0].reason = Reason::StayNotHonoured;
        set.refusals[1].reason = Reason::SpellRejected;
        let lookup = Place { file: 0, lo: 20, hi: 22 };
        let blocker = lookup_blocker_id(b"/a.h", 10, 12);
        set.reports.push(Reported {
            report: Report {
                place: Some(lookup),
                severity: Severity::Note,
                message: format!("{LOOKUP_BLOCKER_NOTE}{blocker}").into_bytes(),
                attached: false,
            },
            observers: 1,
            first: vec![],
        });
        let empty = BTreeSet::new();
        assert_eq!(lookup_retries(&set, &empty, &empty), BTreeMap::from([(lookup, vec![blocker])]));
        assert!(lookup_retries(&set, &empty, &BTreeSet::from([blocker])).is_empty());

        let opening_pins = BTreeSet::from([key(b"a"), key(b"b")]);
        assert!(lookup_retries(&set, &opening_pins, &empty).is_empty());
        assert!(
            pins_by_class(&set).spell_keys.contains_key(&key(b"b")),
            "the lookup refusal keeps its ordinary pin",
        );

        set.refusals[1].observers = 2;
        assert!(
            lookup_retries(&set, &empty, &empty).is_empty(),
            "an uncovered reader blocks retry"
        );
    }

    #[test]
    fn wp218_lookup_retry_rejects_foreign_openings_macro_sites_and_other_refusals() {
        let mut set = refused();
        let lookup = Place { file: 0, lo: 20, hi: 22 };
        let opening = lookup_blocker_id(b"/a.h", 10, 12);
        let other = lookup_blocker_id(b"/a.h", 40, 42);
        let report = |blocker: &str| Reported {
            report: Report {
                place: Some(lookup),
                severity: Severity::Note,
                message: format!("{LOOKUP_BLOCKER_NOTE}{blocker}").into_bytes(),
                attached: false,
            },
            observers: 1,
            first: vec![],
        };
        set.refusals[0].reason = Reason::StayNotHonoured;
        set.refusals[1].reason = Reason::SpellRejected;
        let empty = BTreeSet::new();
        set.reports = vec![report(&other.to_string())];
        assert!(lookup_retries(&set, &empty, &empty).is_empty());
        set.reports = vec![report(&opening.to_string())];
        assert_eq!(lookup_retries(&set, &empty, &empty), BTreeMap::from([(lookup, vec![opening])]));

        set.refusals[1].macro_site = in_macro(true);
        assert!(lookup_retries(&set, &empty, &empty).is_empty());
        set.refusals[1].macro_site = None;

        // A non-opening refusal is never a blocker.
        set.refusals[0].reason = Reason::NotOwned;
        assert!(lookup_retries(&set, &empty, &empty).is_empty());

        // A macro-body opening refusal requires a macro site.
        set.refusals[0].reason = Reason::MacroBody;
        set.refusals[0].macro_site = None;
        assert!(lookup_retries(&set, &empty, &empty).is_empty());

        set.refusals[0].macro_site = in_macro(true);
        assert_eq!(lookup_retries(&set, &empty, &empty), BTreeMap::from([(lookup, vec![opening])]));

        // DeclaratorPlacementUnknown also defers behind a macro-body opening
        // refusal, while keeping the EditSet refused.
        set.refusals[1].reason = Reason::DeclaratorPlacementUnknown;
        let retries = lookup_retries(&set, &empty, &empty);
        assert_eq!(retries, BTreeMap::from([(lookup, vec![opening])]));
        let deferred: BTreeSet<Place> = retries.keys().copied().collect();
        let cured = DirectiveContests::default();
        let pins = collect_refusal_pins_deferring(&set, &cured, &deferred);
        assert!(pins.has_blocking_refusal, "deferred refusal still blocks publication");
        assert!(pins.pin_keys.contains(&key(b"a")));
        let by_class = pins_by_class_deferring(&set, &cured, &deferred);
        assert!(!by_class.classes.contains_key(Reason::DeclaratorPlacementUnknown.name()));
    }

    #[test]
    fn lookup_retry_requires_every_blocker_in_multi_opening_list() {
        let mut set = refused();
        // Give refusal[2] (lo=30) a fresh pin and make both [0] and [2] MacroBody openings.
        let d_key = key(b"d");
        set.refusals[0].reason = Reason::MacroBody;
        set.refusals[0].macro_site = in_macro(true);
        set.refusals[1].reason = Reason::DeclaratorPlacementUnknown;
        set.refusals[1].macro_site = None;
        set.refusals[2].reason = Reason::MacroBody;
        set.refusals[2].macro_site = in_macro(true);
        set.pins[2].pins = vec![d_key];

        let lookup = Place { file: 0, lo: 20, hi: 22 };
        let o1 = lookup_blocker_id(b"/a.h", 10, 12);
        let o2 = lookup_blocker_id(b"/a.h", 30, 32);
        let mut sorted = vec![o1, o2];
        sorted.sort_unstable();
        set.reports = vec![Reported {
            report: Report {
                place: Some(lookup),
                severity: Severity::Note,
                message: format!("{LOOKUP_BLOCKER_NOTE}{o2},{o1}").into_bytes(),
                attached: false,
            },
            observers: 1,
            first: vec![],
        }];
        let empty = BTreeSet::new();
        assert_eq!(
            lookup_retries(&set, &empty, &empty),
            BTreeMap::from([(lookup, sorted.clone())])
        );
        // If either opening was already retried, the site is no longer deferred.
        assert!(lookup_retries(&set, &empty, &BTreeSet::from([o1])).is_empty());
        assert!(lookup_retries(&set, &empty, &BTreeSet::from([o2])).is_empty());
        // If either opening adds no fresh pin, the site is no longer deferred.
        assert!(lookup_retries(&set, &BTreeSet::from([d_key]), &empty).is_empty());
        // If observers disagree on the blocker list, fail closed.
        set.refusals[1].observers = 2;
        set.reports.push(Reported {
            report: Report {
                place: Some(lookup),
                severity: Severity::Note,
                message: format!("{LOOKUP_BLOCKER_NOTE}{o1}").into_bytes(),
                attached: false,
            },
            observers: 1,
            first: vec![],
        });
        assert!(lookup_retries(&set, &empty, &empty).is_empty());
    }

    /// A refused set (macro viability §3.5, M-0): `a` is pinned by a macro site
    /// alone, `b` by a macro site and by a site without a macro, `c` by an insertion
    /// site in a macro; one macro site and one other site are `pin none`.
    fn refused() -> EditSet {
        let mut s = set(SetState::Refused);
        let (a, b, c) = (key(b"a"), key(b"b"), key(b"c"));
        let mut pins = vec![];
        for (lo, reason, mac, keys) in [
            (10, Reason::MacroBody, true, vec![a, b]),
            (20, Reason::NotOwned, false, vec![b]),
            (30, Reason::Pasted, true, vec![]),
            (40, Reason::NotOwned, false, vec![]),
        ] {
            s.refusals.push(Refusal {
                cause: Cause::SiteRefused,
                file: Some(0),
                lo,
                hi: lo + 2,
                reason,
                subject: None,
                display: None,
                macro_site: in_macro(mac),
                other: None,
                observers: 1,
                first: vec![],
            });
            let mut keys = keys;
            keys.sort();
            pins.push(PinEntry {
                site: PinSite::Range(Place { file: 0, lo, hi: lo + 2 }),
                pins: keys,
                reasons: vec![reason],
            });
        }
        let at = InsertSite { file: 0, at: 50, side: Side::Before, rank: 0 };
        s.insertions.refusals.push(InsertRefusal {
            cause: Cause::SiteRefused,
            file: 0,
            at: 50,
            side: Side::Before,
            rank: 0,
            reason: Reason::Crossing,
            subject: None,
            display: None,
            macro_site: in_macro(true),
            other: None,
            other_insert: None,
            observers: 1,
            first: vec![],
        });
        pins.push(PinEntry {
            site: PinSite::Insert(at),
            pins: vec![c],
            reasons: vec![Reason::Crossing],
        });
        pins.sort_by_key(|e| e.site);
        s.pins = pins;
        s
    }

    /// M-0: a key is macro-held only when every refusal that pins it has a macro; a
    /// key a site without a macro also pins (`b`) is not, and neither is a key no
    /// refusal pins.
    #[test]
    fn wp382_macro_held_needs_every_pinning_site_in_a_macro() {
        let p = pins_by_class(&refused());
        let held: Vec<bool> = [b"a", b"b", b"c", b"d"].map(|k| p.macro_only(&key(k))).to_vec();
        assert_eq!(held, [true, false, true, false], "{p:?}");
        // Every key is pinned, so counting all pins would give 3, not 2.
        assert_eq!(p.keys.len(), 3);
    }

    /// The pin explanation's `adopted` lines (`spec/harness.md` §6.6): per pinned key and
    /// class, the first refused site of that class in the edit set's order, with its
    /// subject (which is not the pinned key: `a`'s subject is `s`) and the class's sites
    /// that pin the key; a `spell_rejected` site's class names its codes; an insertion
    /// site's `lo` and `hi` are its offset; a deferred site names nothing.
    #[test]
    fn pin_origins_name_the_first_site_and_subject_of_each_class() {
        let mut set = refused();
        let (subj_s, subj_t) = (key(b"s"), key(b"t"));
        set.refusals[0].subject = Some(subj_s);
        set.refusals[0].display = Some("legacy::s".to_owned());
        set.refusals[1].reason = Reason::MacroBody;
        set.refusals[1].subject = Some(subj_t);
        set.refusals[1].display = Some("legacy::t".to_owned());
        let by = pins_by_class(&set);
        let classes = |k: &[u8]| -> Vec<(String, Option<Digest>, u64, u64)> {
            by.origins[&key(k)].iter().map(|(c, o)| (c.clone(), o.subject, o.lo, o.sites)).collect()
        };
        // `b` is pinned by both `macro_body` sites: the first names it.
        assert_eq!(classes(b"a"), [("macro_body".to_owned(), Some(subj_s), 10, 1)], "{by:?}");
        assert_eq!(classes(b"b"), [("macro_body".to_owned(), Some(subj_s), 10, 2)], "{by:?}");
        assert_eq!(by.origins[&key(b"a")]["macro_body"].display.as_deref(), Some("legacy::s"));
        let crossing = &by.origins[&key(b"c")]["crossing"];
        assert_eq!(
            (crossing.file, crossing.lo, crossing.hi, crossing.sites),
            (Some(0), 50, 50, 1),
            "{by:?}"
        );
        assert_eq!(by.origins.len(), by.keys.len(), "{by:?}");

        // The second site rejects a spelling: its class names the code.
        set.refusals[1].reason = Reason::SpellRejected;
        set.reports.push(Reported {
            report: Report {
                place: Some(Place { file: 0, lo: 20, hi: 22 }),
                severity: Severity::Note,
                message: format!("{}anchor_unnamed", requalify::rejected::SPELL_NOTE).into_bytes(),
                attached: false,
            },
            observers: 1,
            first: vec![],
        });
        let by = pins_by_class(&set);
        let of_b: Vec<(&str, Option<Digest>)> =
            by.origins[&key(b"b")].iter().map(|(c, o)| (c.as_str(), o.subject)).collect();
        assert_eq!(
            of_b,
            [("macro_body", Some(subj_s)), ("spell_rejected:anchor_unnamed", Some(subj_t))],
            "{by:?}"
        );
        // Deferred, the spelling site pins nothing this round, so names nothing.
        let deferred = BTreeSet::from([Place { file: 0, lo: 20, hi: 22 }]);
        let by = pins_by_class_deferring(&set, &DirectiveContests::default(), &deferred);
        assert_eq!(by.origins[&key(b"b")].keys().collect::<Vec<_>>(), ["macro_body"], "{by:?}");

        // A refused directive's class names the rule its note gives, else `unnoted`.
        set.refusals[0].reason = Reason::DirectiveVisibilityUnknown;
        let a_class = |set: &EditSet| -> Vec<String> {
            pins_by_class(set).origins[&key(b"a")].keys().cloned().collect()
        };
        assert_eq!(a_class(&set), ["directive_visibility_unknown:unnoted"]);
        set.reports.push(Reported {
            report: Report {
                place: Some(Place { file: 0, lo: 10, hi: 12 }),
                severity: Severity::Note,
                message: requalify::VisibilityArm::FallbackUnseen.note(),
                attached: false,
            },
            observers: 1,
            first: vec![],
        });
        assert_eq!(a_class(&set), ["directive_visibility_unknown:fallback_unseen"]);
        // The `pin` lines' class is the reason alone.
        assert_eq!(
            pins_by_class(&set).keys[&key(b"a")].0,
            BTreeSet::from(["directive_visibility_unknown".to_owned()])
        );
    }

    /// M-0: `macro_pin_none` counts the `pin none` refusals with a macro only, by
    /// class; the other `pin none` site counts in its class alone.
    #[test]
    fn wp382_macro_pin_none_counts_macro_sites_only() {
        let p = pins_by_class(&refused());
        assert_eq!(p.macro_pin_none, BTreeMap::from([("pasted".to_owned(), 1)]), "{p:?}");
        let all: u64 = p.classes.values().map(|c| c.1).sum();
        assert_eq!(all, 2, "{p:?}");
        // A cured directive contest pins nothing and is never `pin none`.
        let mut contest = set(SetState::Refused);
        contest.refusals.push(Refusal {
            cause: Cause::Contested,
            file: Some(0),
            lo: 60,
            hi: 62,
            reason: Reason::None,
            subject: None,
            display: None,
            macro_site: in_macro(true),
            other: None,
            observers: 1,
            first: vec![],
        });
        let cured = DirectiveContests {
            ranges: [Place { file: 0, lo: 60, hi: 62 }].into_iter().collect(),
            ..DirectiveContests::default()
        };
        assert_eq!(pins_by_class_except(&contest, &cured).macro_pin_none, BTreeMap::new());
        let contested = BTreeMap::from([("contested".to_owned(), 1)]);
        assert_eq!(pins_by_class(&contest).macro_pin_none, contested);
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
