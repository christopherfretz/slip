//! Map-side namespace block dispositions, renames, refusals and pin sets
//! (`docs/design/09-namespace-migration.md` §5.1, §5.2, §5.5, §8, §9.1–§9.3,
//! §11.3; `spec/migrate.md` §8; work package WP-193 / M4-M1a).
//!
//! Under a folded migration [`BasisRoot`], [`plan_blocks`] walks every owned
//! root namespace opening under `rule.from`, queries the basis via
//! [`BasisLookup`] (recording every positive and negative lookup), and emits:
//! - **M1 / M3 rename half**: `replace` of the root's name token by
//!   `identifier(to)` for `AllMovers` and `Mixed` openings; nested openings
//!   inside a renamed block are untouched;
//! - **M2**: `keep` vote at the name token for `AllStayers` openings (§3.4);
//! - **M5 / M6**: out-of-line declarations at another scope and member
//!   directives/usings/aliases receive no block claim;
//! - **Tier 2 / refusals**: a root name token in an owned macro body votes
//!   `replace` or `keep` at the body token (`tiers::T2`, `09` §9.3 row 1);
//!   block-level basis refusals (`include_split`, `macro_body`), unrecorded
//!   openings (`include_split`), multi-component `--to` on inline/attributed
//!   openings (`nested_opening`, `pin none`), and read-only macro body /
//!   crossing tokens emit `refuse(...)` carrying their pin set in shard
//!   section 46 (`pins`).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use slip_digest::query::Keys;
use slip_digest::{ReadOnly, ReadOnlyFiles};
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::ast::decl_extents::DeclExtent;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::source::symbol::Symbol;
use slip_kiln::kiln::source::{FileId, Loc, SourceManager, Span};
use slip_kiln::openings::{self, WrittenInline};
use slip_kiln::ranges;
use slip_kiln::sites::{Located, Reason as SiteReason, Sites};
use slip_model::edits::{
    Claim, Edits, InsertClaim, MacroSite, Piece, PinEntry, PinSite, Place, Reason, Report, Role,
    SCHEME, Severity, Stance, Subject, tiers,
};
use slip_model::editset::InsertSite;
use slip_model::migrate::{
    BASIS_EXT_DESTINATION, BASIS_FILE_EXT_MACRO_ROOT_CUTS, BasisLookup, BasisPartLoader, BasisRoot,
    BlockDecision, BlockDisposition, BlockRefusalKind, Consulted, DestinationExtension,
    MacroRootCuts, MigrateRule, policy_name,
};
use slip_model::transform::Ownership;
use slip_model::{Counter, Digest, FileRef};

use super::chains::{self, Chain, Link, Outcome, Step};
use super::requalify::{JudgeSite, Side as WorldSide};
use super::wrap::{OpeningsAt, WrapPlan, WrapRoot, WrapRun, plan_root_wraps};
use super::{
    FileCache, FriendTies, NsCache, friend_ties, is_synthetic_or_invalid, namespace_scope_unit,
    unit_key,
};

/// One contiguous byte segment `[lo, hi)` of a root opening's body and the side
/// the plan places the declarations in it on (design 194r §2.4; carried from
/// WP-194 fix round 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootSegment {
    pub lo: u64,
    pub hi: u64,
    pub side: WorldSide,
}

/// The tiling of a renamed root opening's body `[body_lo, body_hi)` in `file` by
/// the runs its wraps keep (`S`) and the text between them (`M`), recorded by the
/// plan and read by the requalification world (never inferred from the stay set).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootSegments {
    pub file: FileId,
    pub body_lo: u64,
    pub body_hi: u64,
    pub segments: Vec<RootSegment>,
    /// These runs also preserve W1's exact semantic placement for WP-329.
    pub(super) wraps: Vec<WrapRun>,
    /// The leading transition when the first segment keeps its written header.
    pub(super) first_cut: Option<MacroRootCut>,
}

/// A checked leading cut that reopens the macro-written chain under the new root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MacroRootCut {
    pub at: Loc,
    pub openings: Vec<DeclId>,
}

/// Tiles `[body_lo, body_hi)` by the disjoint, ascending wrap runs (`S`) and
/// the gaps between them (`M`). A run outside the body is a broken plan.
///
/// # Errors
///
/// A run that is empty, not inside the body, or overlapping or before the one
/// before it.
pub(super) fn build_root_segments(
    file: FileId,
    body_lo: u64,
    body_hi: u64,
    mut wraps: Vec<WrapRun>,
) -> Result<RootSegments, String> {
    wraps.sort_unstable_by_key(|r| (r.lo, r.hi));
    let mut segments = Vec::with_capacity(wraps.len() * 2 + 1);
    let mut cursor = body_lo;
    for run in &wraps {
        let (lo, hi) = (run.lo, run.hi);
        if lo >= hi || lo < cursor || hi > body_hi {
            return Err(format!(
                "plan_wraps: run {lo}..{hi} is empty, overlaps another or lies outside the \
                 root body {body_lo}..{body_hi}"
            ));
        }
        if cursor < lo {
            segments.push(RootSegment { lo: cursor, hi: lo, side: WorldSide::M });
        }
        segments.push(RootSegment { lo, hi, side: WorldSide::S });
        cursor = hi;
    }
    if cursor < body_hi || segments.is_empty() {
        segments.push(RootSegment { lo: cursor, hi: body_hi, side: WorldSide::M });
    }
    Ok(RootSegments { file, body_lo, body_hi, segments, wraps, first_cut: None })
}

/// Result of planning one translation unit under a migration basis.
#[derive(Clone, Debug)]
pub struct MigratePlan {
    /// Section 32 (`edits`) + optional section 38 (`insertions`).
    pub edits: Edits,
    /// Section 46 (`pins`), `Some` iff `edits` carries at least one `refuse` claim.
    pub pins: Option<Vec<PinEntry>>,
    /// Section 41 (`consulted`): every basis entry queried (positive and negative).
    pub consulted: Consulted,
    /// Deterministic `m4.*` shard counters, sorted by name.
    pub counters: Vec<Counter>,
    /// D-1 candidate offers collected by the harness on request.
    pub judge_sites: Vec<JudgeSite>,
}

/// Site key in pre-indexed `FileId` space (remapped to sorted `edits.files`
/// indices on [`MigrateClaimBuilder::finish`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum RawPinSite {
    Range(FileId, u64, u64),
    Insert(FileId, u64, slip_model::edits::Side, u32),
}

#[derive(Clone, Debug)]
struct RawClaim {
    file: FileId,
    lo: u64,
    hi: u64,
    stance: Stance,
    pieces: Vec<Piece>,
    subjects: Vec<Digest>,
    reason: Reason,
    tiers: u64,
    macro_site: Option<MacroSite>,
    notes: Vec<Vec<u8>>,
    /// `spec/edits.md` §4.3: the derivations the claim stands for.
    votes: u64,
}

#[derive(Clone, Debug)]
struct RawInsertClaim {
    file: FileId,
    claim: InsertClaim,
}

/// Composable builder shared across M4 map-phase claim writers (M4-M1a,
/// M4-M1b, M4-R1a, …): collects subjects, claims, insertions, pin sets and
/// counters in `FileId` space, then indexes `files` in sorted path order and
/// normalises into `(Edits, Option<Vec<PinEntry>>, Vec<Counter>)`.
#[derive(Clone, Debug)]
pub struct MigrateClaimBuilder {
    files: BTreeMap<FileId, FileRef>,
    subjects: BTreeMap<Digest, Subject>,
    claims: Vec<RawClaim>,
    /// Exact identifier keeps whose binding still needs verification.
    pub(super) retained_spellings: BTreeMap<(FileId, u64, u64), Digest>,
    /// D-1 spelling offers, collected only on explicit request by the driver.
    pub(super) judge_sites: Option<Vec<JudgeSite>>,
    /// WP-351: the namespace-scope directives the requalifier's claims leave
    /// unpaired, which the survey walks the same way.
    pub(super) unpaired: HashSet<DeclId>,
    insertions: Vec<RawInsertClaim>,
    pins: BTreeMap<RawPinSite, (BTreeSet<Digest>, BTreeSet<Reason>)>,
    counters: BTreeMap<String, u64>,
    /// The segments of every root opening the plan renames with wraps (WP-300).
    segments: BTreeMap<DeclId, RootSegments>,
    /// `note` reports `(file, lo, hi, message)`: the cause of each wrap refusal
    /// (design 194r §2.6), carried to the edit set for the census.
    reports: Vec<(FileId, u64, u64, Vec<u8>)>,
    /// WP-248 census only: `Some(n)` when basis refusals this package does not plan
    /// leave their block unclaimed instead of failing the run (n of them so far).
    unplanned_waived: Option<u64>,
    /// The refusal-chain census (`spec/harness.md` §6.6, [`super::chains`]):
    /// `Some` only in census mode. Read by nothing that decides a claim.
    pub(super) chains: Option<Vec<Chain>>,
}

impl MigrateClaimBuilder {
    /// Creates an empty builder.
    pub fn new() -> Self {
        MigrateClaimBuilder {
            files: BTreeMap::new(),
            subjects: BTreeMap::new(),
            claims: Vec::new(),
            retained_spellings: BTreeMap::new(),
            judge_sites: None,
            unpaired: HashSet::new(),
            insertions: Vec::new(),
            pins: BTreeMap::new(),
            counters: BTreeMap::new(),
            segments: BTreeMap::new(),
            reports: Vec::new(),
            unplanned_waived: None,
            chains: None,
        }
    }

    /// Records the refusal-chain census alongside the claims ([`super::chains`]).
    pub fn enable_chains(&mut self) {
        self.chains.get_or_insert_with(Vec::new);
    }

    /// Whether the census is on.
    pub(super) fn census(&self) -> bool {
        self.chains.is_some()
    }

    /// Takes the census's chains (empty when it is off).
    pub fn take_chains(&mut self) -> Vec<Chain> {
        self.chains.as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// Records one refused site's chain in census mode; nothing otherwise. The
    /// file is named through `files` and is not registered: the census adds
    /// nothing to the plan.
    pub(super) fn record_chain(
        &mut self,
        (file, lo, hi): (FileId, u64, u64),
        name: String,
        links: Vec<Link>,
        files: &dyn Fn(FileId) -> Option<FileRef>,
    ) {
        let Some(chains) = self.chains.as_mut() else { return };
        let Some(file) = files(file) else { return };
        chains.push(Chain { path: file.path, lo, hi, name, links });
    }

    /// Collect D-1 spelling candidates alongside ordinary claims.
    pub fn enable_judge_sites(&mut self) {
        self.judge_sites.get_or_insert_with(Vec::new);
    }

    /// Take this reader's D-1 candidate sidecar before finishing the claims.
    pub fn take_judge_sites(&mut self) -> Vec<JudgeSite> {
        self.judge_sites.take().unwrap_or_default()
    }

    /// For the requalification census only (WP-248, `spec/migrate.md` §11.2): a
    /// basis refusal `plan_blocks` does not plan (`unplanned_refusal`, SF-B2) leaves
    /// its block, or its nested opening, without a claim instead of failing the run,
    /// and is counted ([`Self::unplanned_waived`]). A block left so is not applied
    /// this round, so π reads it as `S`. No product path sets this: it is public,
    /// and hidden, only because the requalification tests read π through it.
    #[doc(hidden)]
    pub fn waive_unplanned(&mut self) {
        self.unplanned_waived = Some(0);
    }

    /// How many unplanned basis refusals [`Self::waive_unplanned`] let pass; `None`
    /// when not waived.
    pub fn unplanned_waived(&self) -> Option<u64> {
        self.unplanned_waived
    }

    /// Counts one waived refusal; `false` when refusals are not waived.
    fn waive(&mut self) -> bool {
        match self.unplanned_waived.as_mut() {
            Some(n) => {
                *n += 1;
                true
            }
            None => false,
        }
    }

    /// Registers `file` using `lookup` and returns `Ok(())` if known.
    fn ensure_file(
        &mut self,
        file: FileId,
        lookup: &dyn Fn(FileId) -> Option<FileRef>,
    ) -> Result<(), String> {
        if let std::collections::btree_map::Entry::Vacant(e) = self.files.entry(file) {
            let fref = lookup(file)
                .ok_or_else(|| format!("claim references file {file:?} not in shard inputs"))?;
            e.insert(fref);
        }
        Ok(())
    }

    /// Ensures mover/pin subject `id` is present in `edits.subjects` as a `Seed`.
    pub fn ensure_subject(&mut self, id: Digest, display: String) {
        self.subjects.entry(id).or_insert_with(|| Subject {
            id,
            rule: None,
            role: Role::Seed,
            of: Vec::new(),
            flags: 0,
            display,
        });
    }

    /// Records a `replace` claim at `(file, lo, hi)`.
    #[allow(clippy::too_many_arguments)]
    pub fn push_replace(
        &mut self,
        file: FileId,
        lo: u64,
        hi: u64,
        pieces: Vec<Piece>,
        subjects: Vec<Digest>,
        tiers: u64,
        macro_site: Option<MacroSite>,
        files: &dyn Fn(FileId) -> Option<FileRef>,
    ) -> Result<(), String> {
        self.ensure_file(file, files)?;
        self.claims.push(RawClaim {
            file,
            lo,
            hi,
            stance: Stance::Replace,
            pieces,
            subjects,
            reason: Reason::None,
            tiers,
            macro_site,
            notes: Vec::new(),
            votes: 1,
        });
        Ok(())
    }

    /// Records a `keep` vote at `(file, lo, hi)`.
    pub fn push_keep(
        &mut self,
        file: FileId,
        lo: u64,
        hi: u64,
        tiers: u64,
        macro_site: Option<MacroSite>,
        files: &dyn Fn(FileId) -> Option<FileRef>,
    ) -> Result<(), String> {
        self.ensure_file(file, files)?;
        self.claims.push(RawClaim {
            file,
            lo,
            hi,
            stance: Stance::Keep,
            pieces: Vec::new(),
            subjects: Vec::new(),
            reason: Reason::None,
            tiers,
            macro_site,
            notes: Vec::new(),
            votes: 1,
        });
        Ok(())
    }

    /// Records a `refuse` claim at `(file, lo, hi)` together with its pin set
    /// (`pin_set` empty means `pin none`, `09` §11.3).
    #[allow(clippy::too_many_arguments)]
    pub fn push_refuse(
        &mut self,
        file: FileId,
        lo: u64,
        hi: u64,
        reason: Reason,
        subjects: Vec<Digest>,
        pin_set: Vec<Digest>,
        tiers: u64,
        macro_site: Option<MacroSite>,
        files: &dyn Fn(FileId) -> Option<FileRef>,
    ) -> Result<(), String> {
        self.ensure_file(file, files)?;
        self.claims.push(RawClaim {
            file,
            lo,
            hi,
            stance: Stance::Refuse,
            pieces: Vec::new(),
            subjects,
            reason,
            tiers,
            macro_site,
            notes: Vec::new(),
            votes: 1,
        });
        merge_pin_set(&mut self.pins, RawPinSite::Range(file, lo, hi), pin_set, [reason]);
        Ok(())
    }

    /// Records an insertion claim (and its pin set if `stance == Refuse`).
    pub fn push_insertion(
        &mut self,
        file: FileId,
        claim: InsertClaim,
        pin_set: Option<Vec<Digest>>,
        files: &dyn Fn(FileId) -> Option<FileRef>,
    ) -> Result<(), String> {
        self.ensure_file(file, files)?;
        if let Some(ps) = pin_set {
            merge_pin_set(
                &mut self.pins,
                RawPinSite::Insert(file, claim.at, claim.side, claim.rank),
                ps,
                [claim.reason],
            );
        }
        self.insertions.push(RawInsertClaim { file, claim });
        Ok(())
    }

    /// The stances of the claims recorded so far at exactly `(file, lo, hi)`, in
    /// the order they were recorded (WP-248: the requalification world reads π from
    /// the plan's claims, `spec/migrate.md` §11.2).
    pub fn stances_at(&self, file: FileId, lo: u64, hi: u64) -> Vec<Stance> {
        self.claims
            .iter()
            .filter(|c| c.file == file && c.lo == lo && c.hi == hi)
            .map(|c| c.stance)
            .collect()
    }

    /// The sites `(file, lo, hi)` of every `replace` claim recorded so far, in the
    /// order they were recorded (WP-248: the requalification world checks that each
    /// one renames a root opening it can place, `spec/migrate.md` §11.2).
    pub fn replace_sites(&self) -> impl Iterator<Item = (FileId, u64, u64)> + '_ {
        self.claims.iter().filter(|c| c.stance == Stance::Replace).map(|c| (c.file, c.lo, c.hi))
    }

    /// The movers carried by the replacement at this root opening's name.
    pub(super) fn replace_subjects_at(&self, file: FileId, lo: u64, hi: u64) -> Option<&[Digest]> {
        self.claims
            .iter()
            .find(|c| c.file == file && c.lo == lo && c.hi == hi && c.stance == Stance::Replace)
            .map(|c| c.subjects.as_slice())
    }

    /// The sites `(file, lo, hi)` of every `refuse` claim recorded so far, in the
    /// order they were recorded (WP-253: the requalification world tells a refused
    /// opening from a kept one, and the census labels a round with its refusals,
    /// `spec/migrate.md` §11.3).
    pub fn refuse_sites(&self) -> impl Iterator<Item = (FileId, u64, u64)> + '_ {
        self.claims.iter().filter(|c| c.stance == Stance::Refuse).map(|c| (c.file, c.lo, c.hi))
    }

    /// Whether any insertion claim (a wrap, WP-300) has been recorded.
    pub fn has_insertions(&self) -> bool {
        !self.insertions.is_empty()
    }

    /// The `(file, at)` of every insertion claim recorded so far.
    pub fn insertion_sites(&self) -> impl Iterator<Item = (FileId, u64)> + '_ {
        self.insertions.iter().map(|ic| (ic.file, ic.claim.at))
    }

    /// Adds `note` to the last claim pushed (a refusal's cause, design 194r §2.6),
    /// keeping the notes sorted and distinct.
    pub fn note_last_claim(&mut self, note: Vec<u8>) {
        if let Some(c) = self.claims.last_mut()
            && let Err(i) = c.notes.binary_search(&note)
        {
            c.notes.insert(i, note);
        }
    }

    /// Sets the votes of the last claim pushed (`spec/edits.md` §4.3: the
    /// derivations it stands for, at least 1).
    pub fn set_last_votes(&mut self, votes: u64) {
        if let Some(c) = self.claims.last_mut() {
            c.votes = votes.max(1);
        }
    }

    /// Records a `note` report at `[lo, hi)` of `file` (the file must already hold a
    /// claim of this builder).
    pub fn push_note(&mut self, file: FileId, lo: u64, hi: u64, message: Vec<u8>) {
        self.reports.push((file, lo, hi, message));
    }

    /// Records the segments of root opening `root`, which the plan renames with
    /// wraps (WP-300): the world reads them.
    pub fn set_root_segments(&mut self, root: DeclId, segs: RootSegments) {
        self.segments.insert(root, segs);
    }

    /// The segments recorded for root opening `root`, if it is renamed with wraps.
    pub fn root_segments(&self, root: DeclId) -> Option<&RootSegments> {
        self.segments.get(&root)
    }

    /// Every root opening with recorded segments.
    pub fn segment_roots(&self) -> impl Iterator<Item = DeclId> + '_ {
        self.segments.keys().copied()
    }

    /// Increments a shard counter by `delta`.
    pub fn add_counter(&mut self, name: &str, delta: u64) {
        *self.counters.entry(name.to_owned()).or_insert(0) += delta;
    }

    /// Finalises into canonical `(Edits, Option<Vec<PinEntry>>, Vec<Counter>)`.
    pub fn finish(self, transform_id: Digest) -> (Edits, Option<Vec<PinEntry>>, Vec<Counter>) {
        // Deduplicate files by canonical real path, sorted ascending.
        let mut by_path: BTreeMap<Vec<u8>, FileRef> = BTreeMap::new();
        for fref in self.files.values() {
            by_path.entry(fref.path.clone()).or_insert_with(|| fref.clone());
        }
        let files: Vec<FileRef> = by_path.into_values().collect();
        let file_idx = |fid: FileId| -> u64 {
            let path = &self.files[&fid].path;
            files
                .binary_search_by(|f| f.path.as_slice().cmp(path.as_slice()))
                .expect("registered file must be indexed") as u64
        };

        let claims: Vec<Claim> = self
            .claims
            .into_iter()
            .map(|c| Claim {
                file: file_idx(c.file),
                lo: c.lo,
                hi: c.hi,
                stance: c.stance,
                pieces: c.pieces,
                subjects: c.subjects,
                reason: c.reason,
                tiers: c.tiers,
                macro_site: c.macro_site,
                votes: c.votes,
                notes: c.notes,
            })
            .collect();

        let insertions: Vec<InsertClaim> = self
            .insertions
            .into_iter()
            .map(|mut ic| {
                ic.claim.file = file_idx(ic.file);
                ic.claim
            })
            .collect();

        let subjects: Vec<Subject> = self.subjects.into_values().collect();
        let mut reports: Vec<Report> = self
            .reports
            .into_iter()
            .map(|(fid, lo, hi, message)| Report {
                place: Some(Place { file: file_idx(fid), lo, hi }),
                severity: Severity::Note,
                message,
                attached: false,
            })
            .collect();
        reports.sort();
        reports.dedup();

        // Remap pin entries to indexed `files` before moving `files` into `Edits`,
        // merging any duplicate FileIds that resolved to the same real path (with
        // empty/`pin none` absorbing per `spec/migrate.md` §8.3), and sorting
        // strictly ascending by `PinSite`.
        let mut pin_map: BTreeMap<PinSite, (BTreeSet<Digest>, BTreeSet<Reason>)> = BTreeMap::new();
        for (raw_site, (ks, rs)) in self.pins {
            let site = match raw_site {
                RawPinSite::Range(fid, lo, hi) => {
                    PinSite::Range(Place { file: file_idx(fid), lo, hi })
                }
                RawPinSite::Insert(fid, at, side, rank) => {
                    PinSite::Insert(InsertSite { file: file_idx(fid), at, side, rank })
                }
            };
            merge_pin_set(&mut pin_map, site, ks, rs);
        }
        let pins = if pin_map.is_empty() {
            None
        } else {
            Some(
                pin_map
                    .into_iter()
                    .map(|(site, (ks, rs))| PinEntry {
                        site,
                        pins: ks.into_iter().collect(),
                        reasons: rs.into_iter().collect(),
                    })
                    .collect(),
            )
        };

        let mut edits = Edits {
            scheme: SCHEME,
            transform: transform_id,
            failure: None,
            files,
            subjects,
            links: Vec::new(),
            claims,
            groups: Vec::new(),
            reports,
            changed: Vec::new(),
            renamed: Vec::new(),
            instances: Vec::new(),
            insertions,
            insert_groups: Vec::new(),
        };
        edits.normalise();

        let counters: Vec<Counter> =
            self.counters.into_iter().map(|(name, value)| Counter { name, value }).collect();

        (edits, pins, counters)
    }
}

impl Default for MigrateClaimBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// Plans all M4-M1a namespace block-header claims (M1, M2, M3 rename half,
/// M5/M6 untouched, owned macro-body votes, read-only/crossing refusals with
/// pin sets) for `unit` under `basis`, appending to `builder`.
///
/// Every basis query (`block_decision` and `is_stay`, positive and negative)
/// goes through `basis` so it is recorded in shard section 41 (`consulted`).
///
/// # Errors
///
/// Returns `Err` if the rule is invalid, `unit` lacks declaration extents,
/// a basis part fails to load, or a claim references a file absent from `files`.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn plan_blocks<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    builder: &mut MigrateClaimBuilder,
) -> Result<(), String> {
    rule.validate().map_err(|e| format!("invalid migrate rule: {e}"))?;
    let ast = unit.ast();
    let sm = unit.sm();
    if !ast.decl_extents.is_on() {
        return Err("plan_blocks requires a unit parsed with ParseOptions::written".to_owned());
    }
    let main = unit.main_file().ok_or("unit has no main file")?;

    let sites = Sites::new(unit, ownership);
    let mut ns_cache = NsCache::new(rule);
    let mut file_cache = FileCache::new(ownership, subject_path);
    let ties = friend_ties(unit, keys, &mut ns_cache, &mut file_cache)?;

    let old_ident = rule.from.last().ok_or("migrate rule `from` is empty")?.as_slice();
    let new_tail = if rule.from.len() == 1 {
        rule.to.as_slice()
    } else {
        let parent_len = rule.from.len() - 1;
        // WP-394: the fold refuses such a rule first (`to_parent`), before any map
        // job; this is the same check for a caller that plans without the fold.
        if rule.to.len() < rule.from.len() || rule.to[..parent_len] != rule.from[..parent_len] {
            return Err(
                "plan_blocks: `--to` is not under the parent of a multi-component `--from` \
                 (refused at the rule, to_parent)"
                    .to_owned(),
            );
        }
        &rule.to[parent_len..]
    };
    // K1: a tail of more than one component is refused at the rule by the fold
    // (`to_tail`, cause `kiln/opening-header`): whether `inline namespace a::b` or
    // an attribute would make it ill-formed is not read from the text here. Kiln
    // records the header now (`NamespaceDef`, `openings::plain_opening`, WP-298);
    // lifting the refusal on it is Slip debt (ex-ledger row 38).
    if new_tail.len() != 1 {
        return Err(format!(
            "plan_blocks: `--to` writes {} components past the parent of `--from`; a \
             multi-component tail is refused at the rule (kiln/opening-header)",
            new_tail.len()
        ));
    }
    let replacement_pieces = qualified_name_pieces(new_tail);

    let mut openings_seen = 0u64;
    let mut renamed = 0u64;
    let mut kept = 0u64;
    let mut macro_votes = 0u64;
    let mut refused = 0u64;
    let mut wraps = 0u64;
    let mut wrap_halves = 0u64;
    let mut wrap_refused = 0u64;
    // W1 (WP-300): the unit's openings by where they start, built at the first
    // `Mixed` root this unit renames.
    let mut openings_at: Option<OpeningsAt> = None;
    // The destination root extension (kind 32), read at the first opening that
    // needs rename so the lookup is recorded in `consulted` only when it matters.
    let mut destination: Option<Option<DestinationExtension>> = None;
    // SF-B2 (FR2): the root openings this unit renames, and the nested openings
    // whose basis refusals are checked against them after the loop.
    let mut renamed_roots: BTreeSet<DeclId> = BTreeSet::new();
    let mut nested_openings: Vec<DeclId> = Vec::new();
    let mut all_movers: BTreeMap<Digest, String> = BTreeMap::new();

    // N1: build `ReadOnlyFiles` and `Keys::with_read_only` at most once per unit
    // (lazily on the first rebuilt root opening) instead of per rebuilt root opening.
    let rebuilt_ro = (!ownership.rebuilt.is_empty())
        .then(|| ReadOnlyFiles::new(Some(ownership), sm, subject_path));
    let rebuilt_input = slip_digest::Input { ast, sm, subject_path, inclusions: unit.inclusions() };
    let mut rebuilt_keys: Option<Keys<'_>> = None;
    // Design 254r2 §2.3: the one opening class (name tokens' spelling × the file the
    // opening lies in), memoised per unit.
    let mut bindings = super::ownership::Bindings::new(unit.pp_record());

    // OWN-G3 / H-M (WP-254 T-B2, design 254r2 §2.3 and R4): one pass over exactly the
    // units the ownership fact's enumerator gives every `RebuiltRoot` opening
    // (`members::rebuilt_root_units`), before any opening is planned.
    if let Some(ro) = rebuilt_ro.as_ref() {
        let owned_keys = rebuilt_keys
            .get_or_insert_with(|| Keys::with_read_only(&rebuilt_input, ReadOnly::files(ro)));
        let roots = rebuilt_roots_h(
            unit,
            owned_keys,
            &mut file_cache,
            &mut ns_cache,
            &mut bindings,
            (rule, &ties),
            basis,
            &mut Vec::new(),
        )?;
        h_verdict(unit, &mut file_cache, &roots)?;
    }

    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != DeclKind::Namespace || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        // Fast O(1) filter: skip everything outside `rule.from`.
        if !ns_cache.under_from(ast, d) {
            continue;
        }
        // Only the root component (`path == rule.from`) is renamed (`09` §5.1 M1, §8):
        // - `namespace legacy {` -> path `["legacy"]` == `from`
        // - `namespace legacy::a::b {` -> `d` for `legacy` has path `["legacy"]` == `from`
        //   and shares `open_offset` with the innermost decl (`kiln/spec/ast.md` §19.4)
        // - nested `namespace sub {` / `namespace {` inside `legacy` -> path longer than `from` -> untouched!
        if ns_cache.path_with_anon(ast, d) != rule.from {
            // SF-B2 (FR2): a nested opening gets no claim of this package, so a basis
            // refusal the fold recorded at it (one text nested two ways, an
            // `include_split` of its members) is planned after the loop, once it is
            // known whether its root is renamed.
            nested_openings.push(d);
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let Some((open_file, open_offset)) = opening_start(sm, ext.full) else {
            continue;
        };
        // OWN-G3 / H-M (`docs/design/notes/195ka-h-at-fold-names-macros.md` §2.4, §5;
        // design 254r2 §2.3): one opening class decides, the same the fact reads. A
        // `RebuiltRoot` (a rebuilt-spelled name token, or an opening that lies in a
        // rebuilt file) is not edited (its placement side is S): H-M judged its units
        // before the loop ([`rebuilt_roots_h`]). A `Foreign` opening is not planned.
        // `Owned(·)` is the owned path.
        match bindings.opening_class(ast, sm, d, &mut ns_cache, &mut file_cache) {
            super::ownership::OpeningClass::Owned(_) => {}
            super::ownership::OpeningClass::Foreign
            | super::ownership::OpeningClass::RebuiltRoot => continue,
        }
        let Some(file_path) = file_cache.path(open_file).map(<[u8]>::to_vec) else {
            continue;
        };
        let close_offset = opening_file_span(sm, ext.full).map(|(_, _, hi)| hi);

        openings_seen += 1;

        // Consult the basis for this block's disposition (records positive & negative lookups).
        let decision = basis.block_decision(&file_path, open_offset)?;

        // Collect all mover units in this opening's subtree, consulting `basis.is_stay`
        // for EVERY unit (recording positive & negative lookups, and strictly excluding
        // every stayer so no stayer ever enters `subjects` or a pin set).
        let movers = collect_block_movers(
            ast,
            sm,
            d,
            keys,
            &mut file_cache,
            &mut ns_cache,
            rule,
            &ties,
            basis,
        )?;
        for (&k, disp) in &movers {
            builder.ensure_subject(k, disp.clone());
        }
        let mover_keys: Vec<Digest> = movers.keys().copied().collect();
        for (k, disp) in &movers {
            all_movers.entry(*k).or_insert_with(|| disp.clone());
        }

        // W3: an owned opening under `rule.from` with no basis decision (e.g. braces
        // split across `#include` files) is NEVER skipped silently (`09` §5.3): refuse
        // `include_split` pinning its subtree movers, or keep when no movers remain.
        let Some(decision) = decision else {
            if mover_keys.is_empty() {
                if let Located::At { file: name_file, lo, hi, tier, macro_site } =
                    sites.name_token(ext.name, old_ident)
                {
                    builder.push_keep(name_file, lo, hi, tier, macro_site, files)?;
                    kept += 1;
                }
            } else {
                let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
                    opening_anchor(unit, ext.full.lo, open_file, open_offset, close_offset);
                builder.push_refuse(
                    anc_file,
                    anc_lo,
                    anc_hi,
                    Reason::IncludeSplit,
                    mover_keys.clone(),
                    mover_keys,
                    anc_tier,
                    anc_macro,
                    files,
                )?;
                // No decision: every later step reads the block's decision.
                builder.record_chain(
                    (anc_file, anc_lo, anc_hi),
                    String::from_utf8_lossy(old_ident).into_owned(),
                    vec![
                        Link::refused(Step::Block, Reason::IncludeSplit.name()),
                        Link::new(Step::Wrap, Outcome::BlockedBy(Step::Block)),
                    ],
                    files,
                );
                refused += 1;
            }
            continue;
        };

        let needs_rename =
            matches!(decision.disposition, BlockDisposition::AllMovers | BlockDisposition::Mixed);
        let mut keep_only = false;

        // SF-B2 (FR2): this package plans a basis refusal only at the root opening of a
        // block that needs rename (`lo == open_offset`). A member-level refusal
        // (`include_split` of an `#include` at member level, `macro_body` of a member)
        // is WP-194's: until it consumes them, a root that is renamed with one in its
        // block fails the run closed rather than drop the refusal (and a user's `stay`)
        // — see `member_refusals` below. A refusal of a block that needs no rename
        // (every unit stays) is not one this package can read: fail closed too.
        if !needs_rename && let Some(rf) = decision.refusals.first() {
            if builder.waive() {
                continue;
            }
            return Err(unplanned_refusal(sm, open_file, &file_path, rf));
        }
        let member_refusal = decision.refusals.iter().find(|r| r.lo != open_offset);

        // W1, W2 and WB1: the refusals written at the opening's anchor when it needs
        // rename. Every one that applies is written (N-B2: a site refused for two
        // reasons says both), each with its own pin set.
        if needs_rename {
            let mut anchor_refusals: Vec<(Reason, Vec<Digest>)> = Vec::new();

            // W1: honour every block-level refusal recorded in `decision.refusals`
            // (`lo == open_offset`), with its basis pins.
            let block_refusals: Vec<_> =
                decision.refusals.iter().filter(|r| r.lo == open_offset).collect();
            // SF-B3 (FR2): a block whose refusals all have empty pin sets would get no
            // claim at all; the fold pins the root's movers instead (`09` §5.3, "a
            // refusal pins something"), so this is a broken basis: fail closed.
            if !block_refusals.is_empty() && block_refusals.iter().all(|r| r.pins.is_empty()) {
                return Err(format!(
                    "plan_blocks: every basis refusal of the opening at {} has an empty pin set; \
                     a block refusal must pin something (`09` §5.3)",
                    site_text(sm, open_file, &file_path, open_offset)
                ));
            }
            for rf in block_refusals {
                if rf.pins.is_empty() {
                    continue;
                }
                let reason = block_refusal_reason(rf.kind);
                for &k in &rf.pins {
                    let disp = movers.get(&k).cloned().unwrap_or_else(|| format!("{k}"));
                    builder.ensure_subject(k, disp);
                }
                anchor_refusals.push((reason, rf.pins.clone()));
            }

            // W2 and WB1 refuse with the block's movers as the pin set, as `macro_body`
            // does (`09` §11.3: staying them makes the opening need no edit); with no
            // local mover the opening votes `keep` (the W4 rule). `pin none` is only
            // for a refusal that no stay set cures. WB3 (FR2).
            let mut mover_refusals: Vec<Reason> = Vec::new();

            // K37 (WP-298, design 194r §2.7): how each opening of the root is written
            // is Kiln's per-opening record (`slip_kiln::openings::written_inline`,
            // `Ast::written_inline`). The first declaration of a namespace decides
            // whether it is inline ([namespace.def.general]/3), and the renamed opening
            // declares `rule.to` written as it is. So an inline root with a declaration
            // in this unit not written `inline` refuses every renamed opening
            // `inline_mismatch` (`spec/edits.md` §4.2: reason 27 from fix round 3),
            // pinning its movers: staying them leaves the opening with nothing to edit.
            // Read-only, kept and dependency declarations count (renaming this opening
            // could leave one of them the first declaration of `rule.from`, or make
            // this one the first of `rule.to`), and so does one Kiln has no record of
            // (fails closed). A non-inline root's openings are never written `inline`
            // (Kiln rejects it, `openings` lib test). Sufficient, not exact: a root
            // renamed whole keeps its openings' order (IN-1, WP-299, decides the split
            // from the basis).
            let root_inline =
                ast.decls.namespace(ast.first(d)).is_some_and(NamespaceData::is_inline);
            if root_inline
                && ast.redecls_of(d).any(|r| {
                    (r == d || !is_synthetic_or_invalid(ast, r))
                        && openings::written_inline(ast, r) != Some(WrittenInline::Inline)
                })
            {
                mover_refusals.push(Reason::InlineMismatch);
            }

            // WB1 (FR2): the destination's inline-ness at the root (`09` §5.3,
            // `inline_mismatch`), a comparison of entity flags (K1). Some observer
            // declares the namespace the renamed opening would reopen with a different
            // inline-ness from the root's: forward, clang's "non-inline namespace cannot
            // be reopened as inline"; reverse, an inline namespace reopened as
            // non-inline, which changes lookup.
            if destination.is_none() {
                destination = Some(match basis.root_extension(BASIS_EXT_DESTINATION) {
                    None => None,
                    Some(bytes) => Some(
                        DestinationExtension::from_bytes(bytes)
                            .map_err(|e| format!("plan_blocks: destination root extension: {e}"))?,
                    ),
                });
            }
            if let Some(Some(dest)) = &destination
                && inline_mismatch(dest, rule, root_inline)
                && !mover_refusals.contains(&Reason::InlineMismatch)
            {
                mover_refusals.push(Reason::InlineMismatch);
            }

            if !mover_keys.is_empty() {
                for reason in mover_refusals.drain(..) {
                    anchor_refusals.push((reason, mover_keys.clone()));
                }
            }

            let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
                opening_anchor(unit, ext.full.lo, open_file, open_offset, close_offset);
            if !anchor_refusals.is_empty() {
                if builder.census() {
                    // The census (`spec/harness.md` §6.6): every block reason, then
                    // the later steps as if they had admitted.
                    let mut links: Vec<Link> = anchor_refusals
                        .iter()
                        .map(|(reason, _)| Link::refused(Step::Block, reason.name()))
                        .collect();
                    let located = sites.name_token(ext.name, old_ident);
                    let census_root =
                        WrapRoot { decl: d, file: open_file, path: &file_path, open_offset };
                    let at = openings_at.get_or_insert_with(|| OpeningsAt::new(unit));
                    links.extend(census_after_block(
                        unit,
                        at,
                        &census_root,
                        (old_ident, &new_tail[0]),
                        (&located, &decision, member_refusal.is_some(), mover_keys.is_empty()),
                        basis,
                    ));
                    builder.record_chain(
                        (anc_file, anc_lo, anc_hi),
                        String::from_utf8_lossy(old_ident).into_owned(),
                        links,
                        files,
                    );
                }
                for (reason, pins) in anchor_refusals {
                    builder.push_refuse(
                        anc_file,
                        anc_lo,
                        anc_hi,
                        reason,
                        pins.clone(),
                        pins,
                        anc_tier,
                        anc_macro.clone(),
                        files,
                    )?;
                    refused += 1;
                }
                continue;
            }
            // WC3 (FR3): with no local mover the opening votes `keep` at its name
            // token (or its owned macro body token), the site another observer's
            // `replace` is at, so reduce contests the two (`09` §5.3).
            keep_only = !mover_refusals.is_empty();
        }

        // Classify the root opening's name token (`ext.name`).
        let located = sites.name_token(ext.name, old_ident);
        let macro_cut = if needs_rename && !keep_only && ext.name.lo.is_macro() {
            basis
                .file_extension(&file_path, BASIS_FILE_EXT_MACRO_ROOT_CUTS)?
                .map(|bytes| MacroRootCuts::from_bytes(&bytes))
                .transpose()
                .map_err(|e| format!("plan_blocks: macro root cuts: {e}"))?
                .and_then(|cuts| cuts.into_cut(open_offset))
        } else {
            None
        };
        let first_mover = macro_cut.as_ref().map(|cut| cut.first_mover);
        let file_wraps = decision.disposition == BlockDisposition::Mixed
            && matches!(located, Located::At { tier: tiers::T0, macro_site: None, .. });
        if needs_rename && !keep_only && (first_mover.is_some() || file_wraps) {
            if let Some(rf) = member_refusal {
                if builder.waive() {
                    continue;
                }
                return Err(unplanned_refusal(sm, open_file, &file_path, rf));
            }
            let at = openings_at.get_or_insert_with(|| OpeningsAt::new(unit));
            let root = WrapRoot { decl: d, file: open_file, path: &file_path, open_offset };
            let mut assumptions = openings::PlacementAssumptions::default();
            let planned = plan_root_wraps(
                unit,
                at,
                &root,
                (old_ident, &new_tail[0]),
                macro_cut.as_ref(),
                basis,
                &mut assumptions,
            )?;
            for tag in assumptions.tags() {
                let name = tag.to_ascii_lowercase().replace(['/', '-'], "_").replace('\'', "");
                builder.add_counter(&format!("m4.w1.placement_assumption.{name}"), 1);
            }
            // The census: which of the wrap's two steps refused.
            let mut cut_refused = false;
            let (note, pins) = match planned {
                WrapPlan::Refuse { note, pins } => (note, pins),
                WrapPlan::Wrap { halves, runs, pins, first_cut } => {
                    let (segs, proof) = cut_segments(
                        unit,
                        (d, open_file),
                        &decision,
                        first_mover,
                        (runs, first_cut),
                        &new_tail[0],
                    )?;
                    if let Err(note) = proof {
                        cut_refused = true;
                        (note, pins)
                    } else {
                        for key in pins {
                            let display =
                                movers.get(&key).cloned().unwrap_or_else(|| key.to_string());
                            builder.ensure_subject(key, display);
                        }
                        for (file, claim) in halves {
                            builder.push_insertion(file, claim, None, files)?;
                            wrap_halves += 1;
                        }
                        wraps += segs.wraps.len() as u64;
                        builder.set_root_segments(d, segs);
                        if first_mover.is_some() {
                            renamed_roots.insert(d);
                            continue;
                        }
                        (String::new(), Vec::new())
                    }
                }
            };
            if !pins.is_empty() {
                for &key in &pins {
                    let display = movers.get(&key).cloned().unwrap_or_else(|| key.to_string());
                    builder.ensure_subject(key, display);
                }
                let (file, lo, hi, anchor_tier, macro_site) =
                    opening_anchor(unit, ext.full.lo, open_file, open_offset, close_offset);
                let reason =
                    if first_mover.is_some() { Reason::MacroBody } else { Reason::StayNotHonoured };
                if builder.census() {
                    let cause = format!("{}:{}", reason.name(), note_reason(&note));
                    let links = if cut_refused {
                        vec![
                            Link::new(Step::Wrap, Outcome::Admitted),
                            Link::refused(Step::RootCut, cause),
                        ]
                    } else {
                        vec![
                            Link::refused(Step::Wrap, cause),
                            Link::new(Step::RootCut, Outcome::BlockedBy(Step::Wrap)),
                        ]
                    };
                    builder.record_chain(
                        (file, lo, hi),
                        String::from_utf8_lossy(old_ident).into_owned(),
                        links,
                        files,
                    );
                }
                builder.push_refuse(
                    file,
                    lo,
                    hi,
                    reason,
                    pins.clone(),
                    pins,
                    anchor_tier,
                    macro_site,
                    files,
                )?;
                builder.note_last_claim(note.clone().into_bytes());
                let label = if first_mover.is_some() { "macro_body" } else { "stay_not_honoured" };
                builder.push_note(file, lo, hi, format!("{label}: {note}").into_bytes());
                refused += 1;
                wrap_refused += 1;
                continue;
            }
        }
        match located {
            // Tier 0 in an owned file: M1 / M3 rename, or M2 keep vote.
            Located::At { file: name_file, lo, hi, tier: tiers::T0, macro_site: None } => {
                if needs_rename && !keep_only {
                    if let Some(rf) = member_refusal {
                        if builder.waive() {
                            continue;
                        }
                        return Err(unplanned_refusal(sm, open_file, &file_path, rf));
                    }
                    renamed_roots.insert(d);
                    builder.push_replace(
                        name_file,
                        lo,
                        hi,
                        replacement_pieces.clone(),
                        mover_keys,
                        tiers::T0,
                        None,
                        files,
                    )?;
                    renamed += 1;
                } else {
                    builder.push_keep(name_file, lo, hi, tiers::T0, None, files)?;
                    kept += 1;
                }
            }
            // Tier 1 (macro argument, e.g. `#define OPEN(N) namespace N {`, `OPEN(legacy)`):
            // Not tier 0 and not tier 2 -> refuse `crossing` when rename needed (`09` §5.1 M1),
            // or write `keep` when local `mover_keys` is empty (W4).
            Located::At { file: name_file, lo, hi, tier, macro_site } => {
                if needs_rename {
                    if mover_keys.is_empty() {
                        builder.push_keep(name_file, lo, hi, tier, macro_site, files)?;
                        kept += 1;
                    } else {
                        let (ref_file, ref_lo, ref_hi, ref_macro) = refusal_anchor(
                            unit,
                            ext.name.lo,
                            Some((name_file, lo, hi)),
                            macro_site,
                            main,
                        );
                        builder.push_refuse(
                            ref_file,
                            ref_lo,
                            ref_hi,
                            Reason::Crossing,
                            mover_keys.clone(),
                            mover_keys,
                            tier,
                            ref_macro,
                            files,
                        )?;
                        builder.record_chain(
                            (ref_file, ref_lo, ref_hi),
                            String::from_utf8_lossy(old_ident).into_owned(),
                            vec![Link::refused(Step::Located, Reason::Crossing.name())],
                            files,
                        );
                        refused += 1;
                    }
                }
            }
            // Tier 2 (macro definition body): check owned vs read-only (`09` §9.3 rows 1 & 2).
            // WP-193 K3 (I-b, design revisit §4; ledger row 49): an opening that needs
            // rename takes the read-only path even when the body is owned. Renaming the
            // body token edits every use of it, and no record lists those uses yet
            // (`TWICE(M)`, a stringized copy): cause `kiln/token-uses`, until 193-G2 on
            // Kiln WP-3876. An opening that needs no rename still votes `keep` at the
            // owned body token, the site another observer's vote would be at.
            Located::Refused { reason: SiteReason::MacroBody, tier, at, macro_site } => {
                if !needs_rename
                    && let Some((def_file, def_lo, def_hi)) =
                        owned_macro_body_token(unit, ext.name, old_ident, &mut file_cache)
                {
                    // `macro_site` is set iff the invocation is in `def_file`.
                    let body_macro = invocation_macro_site(unit, ext.name.lo, def_file);
                    builder.push_keep(def_file, def_lo, def_hi, tiers::T2, body_macro, files)?;
                    macro_votes += 1;
                } else if needs_rename {
                    // §9.3 row 2 (and row 1 until 193-G2): a macro body ->
                    // refuse `macro_body` anchored at the outermost macro invocation in the
                    // expanding file (`09` §11.2), pinning every mover in `B`, or write
                    // `keep` when local `mover_keys` is empty (W4).
                    let (ref_file, ref_lo, ref_hi, ref_macro) =
                        refusal_anchor(unit, ext.name.lo, at, macro_site, main);
                    if mover_keys.is_empty() {
                        builder.push_keep(ref_file, ref_lo, ref_hi, tiers::T0, None, files)?;
                        kept += 1;
                    } else {
                        builder.push_refuse(
                            ref_file,
                            ref_lo,
                            ref_hi,
                            Reason::MacroBody,
                            mover_keys.clone(),
                            mover_keys,
                            tier,
                            ref_macro,
                            files,
                        )?;
                        let cause = match ranges::body_range(unit, ext.name) {
                            Some(body) if !file_cache.is_owned(body.range.file) => {
                                "read_only_definition"
                            }
                            Some(_) => "opening_projection",
                            None => "no_owned_body_token",
                        };
                        builder.note_last_claim(cause.as_bytes().to_vec());
                        builder.record_chain(
                            (ref_file, ref_lo, ref_hi),
                            String::from_utf8_lossy(old_ident).into_owned(),
                            vec![Link::refused(
                                Step::Located,
                                format!("{}:{cause}", Reason::MacroBody.name()),
                            )],
                            files,
                        );
                        refused += 1;
                    }
                }
            }
            // Any other refusal (`Crossing`, `Pasted`, `NotAFile`, `Directive`, `NotOwned`, ...).
            Located::Refused { reason, tier, at, macro_site } => {
                if needs_rename {
                    let wire_reason = match reason {
                        SiteReason::NotAFile => Reason::Crossing,
                        other => other.wire(),
                    };
                    let (ref_file, ref_lo, ref_hi, ref_macro) =
                        refusal_anchor(unit, ext.name.lo, at, macro_site, main);
                    if mover_keys.is_empty() {
                        builder.push_keep(ref_file, ref_lo, ref_hi, tiers::T0, None, files)?;
                        kept += 1;
                    } else {
                        builder.push_refuse(
                            ref_file,
                            ref_lo,
                            ref_hi,
                            wire_reason,
                            mover_keys.clone(),
                            mover_keys,
                            tier,
                            ref_macro,
                            files,
                        )?;
                        builder.record_chain(
                            (ref_file, ref_lo, ref_hi),
                            String::from_utf8_lossy(old_ident).into_owned(),
                            vec![Link::refused(Step::Located, wire_reason.name())],
                            files,
                        );
                        refused += 1;
                    }
                }
            }
        }
    }

    // SF-B2 (FR2): a nested opening inside a root this unit renames moves with it, so a
    // basis refusal recorded at it would be dropped. One at the opening itself (its
    // views disagree, as a header read inside the root and elsewhere) is written here
    // as the root writes its own (W1): `refuse` at the opening's anchor with the basis
    // pins, the claim every observer that reads the opening as a root writes too. One
    // inside it (member level) fails the run closed (`unplanned_refusal`). Inside a
    // root that is refused or kept, nothing moves this round and the refusal waits.
    // WP-250: climb `lexical_ctx` (the holding opening), not semantic `ctx()` (which
    // points to the parent namespace's first declaration for a reopened nested namespace).
    for n in nested_openings {
        let mut cur = ast.decls.lexical_ctx(n);
        let mut root = None;
        for _ in 0..256 {
            let Some(x) = cur else { break };
            if ast.decls.get(x).kind() == DeclKind::Namespace
                && ns_cache.path_with_anon(ast, x) == rule.from
            {
                root = Some(x);
                break;
            }
            cur = ast.decls.lexical_ctx(x);
        }
        if !root.is_some_and(|r| renamed_roots.contains(&r)) {
            continue;
        }
        let Some((ext, n_file, n_offset, n_path, decision)) =
            nested_opening_decision(ast, sm, n, &mut file_cache, basis)?
        else {
            continue;
        };
        if let Some(rf) = decision.refusals.iter().find(|r| r.lo != n_offset) {
            if builder.waive() {
                continue;
            }
            return Err(unplanned_refusal(sm, n_file, &n_path, rf));
        }
        if decision.refusals.is_empty() {
            continue;
        }
        if decision.refusals.iter().all(|r| r.pins.is_empty()) {
            return Err(format!(
                "plan_blocks: every basis refusal of the opening at {} has an empty pin set; \
                 a block refusal must pin something (`09` §5.3)",
                site_text(sm, n_file, &n_path, n_offset)
            ));
        }
        let n_close = opening_file_span(sm, ext.full).map(|(_, _, hi)| hi);
        let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
            opening_anchor(unit, ext.full.lo, n_file, n_offset, n_close);
        for rf in &decision.refusals {
            if rf.pins.is_empty() {
                continue;
            }
            for &k in &rf.pins {
                let disp = all_movers.get(&k).cloned().unwrap_or_else(|| format!("{k}"));
                builder.ensure_subject(k, disp);
            }
            builder.push_refuse(
                anc_file,
                anc_lo,
                anc_hi,
                block_refusal_reason(rf.kind),
                rf.pins.clone(),
                rf.pins.clone(),
                anc_tier,
                anc_macro.clone(),
                files,
            )?;
            refused += 1;
        }
    }

    builder.add_counter("m4.m1a.openings", openings_seen);
    builder.add_counter("m4.m1a.renamed", renamed);
    builder.add_counter("m4.m1a.kept", kept);
    builder.add_counter("m4.m1a.macro_votes", macro_votes);
    builder.add_counter("m4.m1a.refused", refused);
    // W1's counters only when it wrote or refused something, so a unit with no
    // `Mixed` root keeps the counters it had.
    for (name, n) in
        [("m4.w1.wraps", wraps), ("m4.w1.insertions", wrap_halves), ("m4.w1.refused", wrap_refused)]
    {
        if n > 0 {
            builder.add_counter(name, n);
        }
    }

    Ok(())
}

/// Runs every migration claim writer on this branch over one parsed `Unit` under
/// `basis_root`, returning its `edits`, optional section-46 `pins`, section-41
/// `consulted`, and `m4.*` counters.
///
/// The claim writers: [`plan_blocks`], then the requalifier
/// ([`super::requalify::write_claims`] behind `Judge::Deferred`, WP-249). Wraps
/// (WP-194) plug in here too.
///
/// # Errors
///
/// Returns `Err` if planning fails (invalid rule, missing extents, basis load
/// error, or missing file reference).
#[allow(clippy::too_many_arguments)]
pub fn plan_unit<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    transform_id: Digest,
    basis_root: &BasisRoot,
    part_loader: &L,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<MigratePlan, String> {
    let mut basis = BasisLookup::new(basis_root, part_loader);
    let input = unit_plan_input(unit, subject_path);
    let mut keys = Keys::new(&input);
    let builder =
        build_unit_plan(unit, rule, ownership, &mut keys, &mut basis, files, subject_path)?;
    Ok(finish_unit_plan(builder, transform_id, basis))
}

pub(super) fn unit_plan_input<'a>(
    unit: &'a Unit<'_>,
    subject_path: &'a dyn Fn(FileId) -> Vec<u8>,
) -> slip_digest::Input<'a> {
    slip_digest::Input {
        ast: unit.ast(),
        sm: unit.sm(),
        subject_path,
        inclusions: unit.inclusions(),
    }
}

/// Shared claim-writing path for the product and migration harness.
pub(super) fn build_unit_plan<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<MigrateClaimBuilder, String> {
    let mut builder = MigrateClaimBuilder::new();
    plan_blocks(unit, rule, ownership, keys, basis, files, subject_path, &mut builder)?;
    write_requalify_claims(unit, rule, ownership, keys, basis, files, subject_path, &mut builder)?;
    Ok(builder)
}

/// The requalifier's claims (WP-249, 195-K K2) on `builder`, which holds the block
/// plan's claims: its world is read from them, so it runs after [`plan_blocks`]
/// (and after the harness's survey of the block plan, which reads that plan
/// alone). J0: clang and verify judge the image.
#[allow(clippy::too_many_arguments, reason = "the claim writers' inputs, each its own")]
pub(super) fn write_requalify_claims<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    builder: &mut MigrateClaimBuilder,
) -> Result<(), String> {
    super::requalify::write_claims(
        unit,
        rule,
        ownership,
        keys,
        basis,
        files,
        subject_path,
        builder,
        super::requalify::Judge::Deferred,
    )?;
    // Every placement answer of this plan is in: the receipts are complete.
    refuse_receipt_movers(unit, rule, ownership, keys, basis, files, subject_path, builder)
}

/// Kiln WP-5434: an admitted A7 answer's receipt names every name a paste can
/// form at its cut, a superset Kiln does not match against a move plan; the
/// client must (`kiln/spec/ast.md`, "Receipts and moved entities"). A mover a
/// receipt name names (the unit of a namespace or class member of that name,
/// or a unit under a namespace of that name) could be spelled by a paste that
/// no edit rewrites, so it is kept: `refuse(pasted)` at its root's opening,
/// pinning it. The names are Kiln's receipt and the moved set is the plan's
/// (the movers of the owned root openings); no macro text is read here.
#[allow(clippy::too_many_arguments, reason = "the claim writers' inputs, each its own")]
fn refuse_receipt_movers<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    builder: &mut MigrateClaimBuilder,
) -> Result<(), String> {
    let receipts = unit.paste_receipts();
    if receipts.is_empty() {
        return Ok(());
    }
    let ast = unit.ast();
    let sm = unit.sm();
    // A name no identifier of the unit spells names no declaration.
    let named: HashSet<_> = receipts.iter().filter_map(|n| ast.symbols().get(n)).collect();
    // A component of `--from` a receipt names: every mover is named.
    let root_named =
        rule.from.iter().any(|c| std::str::from_utf8(c).is_ok_and(|c| receipts.contains(c)));
    if named.is_empty() && !root_named {
        return Ok(());
    }
    let mut ns_cache = NsCache::new(rule);
    let mut file_cache = FileCache::new(ownership, subject_path);
    let (mut named_units, named_namespaces) =
        receipt_named(unit, keys, &mut ns_cache, &mut file_cache, &named);
    if named_units.is_empty() && named_namespaces.is_empty() && !root_named {
        return Ok(());
    }
    let ties = friend_ties(unit, keys, &mut ns_cache, &mut file_cache)?;
    for ns in named_namespaces {
        let movers = collect_block_movers(
            ast,
            sm,
            ns,
            keys,
            &mut file_cache,
            &mut ns_cache,
            rule,
            &ties,
            basis,
        )?;
        named_units.extend(movers.into_keys());
    }
    let mut bindings = super::ownership::Bindings::new(unit.pp_record());
    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != DeclKind::Namespace
            || is_synthetic_or_invalid(ast, d)
            || !ns_cache.under_from(ast, d)
            || ns_cache.path_with_anon(ast, d) != rule.from
        {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let Some((open_file, open_offset)) = opening_start(sm, ext.full) else { continue };
        if !matches!(
            bindings.opening_class(ast, sm, d, &mut ns_cache, &mut file_cache),
            super::ownership::OpeningClass::Owned(_)
        ) {
            continue;
        }
        let movers = collect_block_movers(
            ast,
            sm,
            d,
            keys,
            &mut file_cache,
            &mut ns_cache,
            rule,
            &ties,
            basis,
        )?;
        let pins: Vec<Digest> =
            movers.keys().copied().filter(|k| root_named || named_units.contains(k)).collect();
        if pins.is_empty() {
            continue;
        }
        for k in &pins {
            builder.ensure_subject(*k, movers[k].clone());
        }
        let close_offset = opening_file_span(sm, ext.full).map(|(_, _, hi)| hi);
        let (file, lo, hi, anchor_tier, macro_site) =
            opening_anchor(unit, ext.full.lo, open_file, open_offset, close_offset);
        builder.push_refuse(
            file,
            lo,
            hi,
            Reason::Pasted,
            pins.clone(),
            pins,
            anchor_tier,
            macro_site,
            files,
        )?;
    }
    Ok(())
}

/// The units a receipt name in `named` names (as [`names_by_scope`] reads a
/// declaration's name) and the namespaces under `--from` it names.
fn receipt_named(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    named: &HashSet<Symbol>,
) -> (BTreeSet<Digest>, Vec<DeclId>) {
    let ast = unit.ast();
    let mut units = BTreeSet::new();
    let mut namespaces = Vec::new();
    for d in ast.decls.ids() {
        if is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let node = ast.decls.get(d);
        if !node.name().as_ident().is_some_and(|sym| named.contains(&sym)) {
            continue;
        }
        if node.kind() == DeclKind::Namespace {
            if ns_cache.under_from(ast, d) {
                namespaces.push(d);
            }
            continue;
        }
        if !names_by_scope(ast, d) {
            continue;
        }
        let unit_ent = namespace_scope_unit(ast, keys, d);
        if let Some(k) = unit_key(ast, unit.sm(), keys, file_cache, unit_ent) {
            units.insert(k);
        }
    }
    (units, namespaces)
}

/// Whether `d`'s name is one a reference names it by from its namespace: it
/// is declared in a namespace, or in a class (template) or enumeration that
/// is, not as a function's parameter or local.
fn names_by_scope(ast: &Ast, d: DeclId) -> bool {
    let mut cur = d;
    for _ in 0..256 {
        let Some(parent) = ast.decls.get(cur).ctx() else { return false };
        match ast.decls.get(parent).kind() {
            DeclKind::Namespace | DeclKind::TranslationUnit => return true,
            DeclKind::CXXRecord
            | DeclKind::ClassTemplate
            | DeclKind::ClassTemplateSpecialization
            | DeclKind::ClassTemplatePartialSpecialization
            | DeclKind::Enum
            | DeclKind::LinkageSpec
            | DeclKind::Export => cur = parent,
            _ => return false,
        }
    }
    false
}

/// The segments of a wrapped root and the retained proof of its first cut (WP-300,
/// WP-329): the root-cut step after the wrap plan certified `runs`.
///
/// # Errors
///
/// Runs that do not tile the root's body ([`build_root_segments`]).
fn cut_segments(
    unit: &Unit<'_>,
    (root, open_file): (DeclId, FileId),
    decision: &BlockDecision,
    first_mover: Option<u64>,
    (runs, first_cut): (Vec<WrapRun>, Option<MacroRootCut>),
    new_root: &[u8],
) -> Result<(RootSegments, Result<(), String>), String> {
    let cut_offset = first_mover.unwrap_or(decision.body_lo);
    let mut segs = build_root_segments(open_file, cut_offset, decision.body_hi, runs)?;
    let proof = if let Some(first) = first_cut {
        if decision.body_lo < cut_offset {
            segs.segments.insert(
                0,
                RootSegment { lo: decision.body_lo, hi: cut_offset, side: WorldSide::S },
            );
        }
        segs.body_lo = decision.body_lo;
        segs.first_cut = Some(first);
        super::requalify::retained::check_root_cut(unit, root, &segs, new_root)
    } else {
        Ok(())
    };
    Ok((segs, proof))
}

/// A wrap or root-cut note as a chain reason: its class, with a Kiln reason's
/// unit ids left out ([`chains::kiln_reason`]).
fn note_reason(note: &str) -> String {
    match note.split_once(':') {
        Some((head, rest)) if rest.contains('(') => format!("{head}:{}", chains::kiln_reason(rest)),
        _ => note.to_owned(),
    }
}

/// The census's later steps of a root opening refused at its block (W1): where
/// its name is, then the wrap and its first cut, as the loop would take them had
/// the block admitted (`spec/harness.md` §6.6). Basis reads are not recorded
/// ([`BasisLookup::unrecorded`]) and nothing is written to the plan. A wrap that
/// needs what the block refusal stands in for (a member's refusal, a decision or
/// run the basis lacks for a refused root) is blocked by the block.
fn census_after_block<L: BasisPartLoader>(
    unit: &Unit<'_>,
    at: &OpeningsAt,
    root: &WrapRoot<'_>,
    names: (&[u8], &[u8]),
    (located, decision, member_refused, no_movers): (&Located, &BlockDecision, bool, bool),
    basis: &mut BasisLookup<'_, L>,
) -> Vec<Link> {
    let mut links = Vec::new();
    let macro_name = root_name_is_macro(unit, root.decl);
    let macro_cut = if macro_name {
        basis.unrecorded(|basis| {
            basis
                .file_extension(root.path, BASIS_FILE_EXT_MACRO_ROOT_CUTS)
                .ok()
                .flatten()
                .and_then(|bytes| MacroRootCuts::from_bytes(&bytes).ok())
                .and_then(|cuts| cuts.into_cut(root.open_offset))
        })
    } else {
        None
    };
    let first_mover = macro_cut.as_ref().map(|cut| cut.first_mover);
    let file_wraps = decision.disposition == BlockDisposition::Mixed
        && matches!(located, Located::At { tier: tiers::T0, macro_site: None, .. });
    if first_mover.is_none() {
        links.push(census_located(located, no_movers));
    }
    if first_mover.is_none() && !file_wraps {
        return links;
    }
    if member_refused {
        links.push(Link::new(Step::Wrap, Outcome::BlockedBy(Step::Block)));
        return links;
    }
    let mut assumptions = openings::PlacementAssumptions::default();
    let planned = basis.unrecorded(|basis| {
        plan_root_wraps(unit, at, root, names, macro_cut.as_ref(), basis, &mut assumptions)
    });
    match planned {
        Err(_) => links.push(Link::new(Step::Wrap, Outcome::BlockedBy(Step::Block))),
        Ok(WrapPlan::Refuse { note, .. }) => {
            let reason =
                if first_mover.is_some() { Reason::MacroBody } else { Reason::StayNotHonoured };
            links.push(Link::refused(
                Step::Wrap,
                format!("{}:{}", reason.name(), note_reason(&note)),
            ));
            links.push(Link::new(Step::RootCut, Outcome::BlockedBy(Step::Wrap)));
        }
        Ok(WrapPlan::Wrap { runs, first_cut, .. }) => {
            links.push(Link::new(Step::Wrap, Outcome::Admitted));
            let cut = cut_segments(
                unit,
                (root.decl, root.file),
                decision,
                first_mover,
                (runs, first_cut),
                names.1,
            );
            links.push(match cut {
                Ok((_, Ok(()))) => Link::new(Step::RootCut, Outcome::Admitted),
                Ok((_, Err(note))) => Link::refused(Step::RootCut, note_reason(&note)),
                Err(_) => Link::new(Step::RootCut, Outcome::BlockedBy(Step::Block)),
            });
        }
    }
    links
}

/// Whether root opening `d`'s name token is written by a macro.
fn root_name_is_macro(unit: &Unit<'_>, d: DeclId) -> bool {
    unit.ast().decl_extents.get(d).is_some_and(|ext| ext.name.lo.is_macro())
}

/// The census's reading of a root opening's name token, as the opening loop
/// reads it for an opening that needs rename (`spec/harness.md` §6.6).
fn census_located(located: &Located, no_movers: bool) -> Link {
    match located {
        Located::At { tier: tiers::T0, macro_site: None, .. } => {
            Link::new(Step::Located, Outcome::Admitted)
        }
        _ if no_movers => Link::new(Step::Located, Outcome::Admitted),
        Located::At { .. } => Link::refused(Step::Located, Reason::Crossing.name()),
        Located::Refused { reason: SiteReason::NotAFile, .. } => {
            Link::refused(Step::Located, Reason::Crossing.name())
        }
        Located::Refused { reason, .. } => Link::refused(Step::Located, reason.wire().name()),
    }
}

pub(super) fn finish_unit_plan<L: BasisPartLoader>(
    mut builder: MigrateClaimBuilder,
    transform_id: Digest,
    basis: BasisLookup<'_, L>,
) -> MigratePlan {
    let judge_sites = builder.take_judge_sites();
    let (edits, pins, counters) = builder.finish(transform_id);
    let consulted = basis.into_consulted();
    MigratePlan { edits, pins, consulted, counters, judge_sites }
}

// ---------------------------------------------------------------------------
// Helpers

/// Whether an observer declares the destination `--to` (the namespace the renamed
/// opening reopens) with the other inline-ness from the root's (WB1, `09` §5.3
/// `inline_mismatch`, the root form; K1: a comparison of Kiln's entity flags). The
/// tail is one component (K1), so the renamed opening writes only the last
/// component, which is inline iff the root is.
fn inline_mismatch(dest: &DestinationExtension, rule: &MigrateRule, root_inline: bool) -> bool {
    dest.prefix(rule.to.len() as u64)
        .is_some_and(|p| if root_inline { p.non_inline } else { p.inline })
}

/// `path:line:column` of byte `offset` of `file` (1-based, columns in bytes).
fn site_text(sm: &SourceManager, file: FileId, path: &[u8], offset: u64) -> String {
    let text = sm.text(file).as_bytes();
    let end = usize::try_from(offset).unwrap_or(usize::MAX).min(text.len());
    let mut line = 1u64;
    let mut col = 1u64;
    for &b in &text[..end] {
        if b == b'\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    format!("{}:{line}:{col}", String::from_utf8_lossy(path))
}

/// The error of a basis refusal this package does not plan (SF-B2, FR2):
/// `unplanned_refusal`, its site and its original reason. WP-194 consumes it.
fn unplanned_refusal(
    sm: &SourceManager,
    file: FileId,
    path: &[u8],
    rf: &slip_model::migrate::BlockRefusal,
) -> String {
    format!(
        "unplanned_refusal: {}: refuse({}) with {} pin(s) is a basis refusal WP-193 does not plan \
         (a member-level or nested refusal, or one of a block that is not renamed: WP-194 consumes it)",
        site_text(sm, file, path, rf.lo),
        rf.kind.name(),
        rf.pins.len()
    )
}

/// SF-B2 (FR2): the basis decision recorded at the nested opening `d` (an owned
/// opening under the rule root other than the root's), with its extents, file,
/// offset and path. The inner components of a nested-form opening (`namespace
/// legacy::a::b {`) share the root's opening and have none of their own. The
/// lookup is recorded as consulted, positive or negative.
#[allow(clippy::type_complexity)]
fn nested_opening_decision<L: BasisPartLoader>(
    ast: &Ast,
    sm: &SourceManager,
    d: DeclId,
    file_cache: &mut FileCache<'_>,
    basis: &mut BasisLookup<'_, L>,
) -> Result<Option<(DeclExtent, FileId, u64, Vec<u8>, BlockDecision)>, String> {
    let Some(ext) = ast.decl_extents.get(d) else { return Ok(None) };
    let Some((file, offset)) = opening_start(sm, ext.full) else { return Ok(None) };
    // WP-250: check `lexical_ctx` (the immediately enclosing opening that shares this
    // nested-namespace header), not semantic `ctx()` (the parent's first declaration).
    if let Some(parent) = ast.decls.lexical_ctx(d)
        && ast.decls.get(parent).kind() == DeclKind::Namespace
        && let Some(pext) = ast.decl_extents.get(parent)
        && opening_start(sm, pext.full) == Some((file, offset))
    {
        return Ok(None);
    }
    if !file_cache.is_owned(file) {
        return Ok(None);
    }
    let Some(path) = file_cache.path(file).map(<[u8]>::to_vec) else { return Ok(None) };
    Ok(basis.block_decision(&path, offset)?.map(|dec| (*ext, file, offset, path, dec)))
}

/// The claim reason of a basis block refusal.
fn block_refusal_reason(kind: BlockRefusalKind) -> Reason {
    match kind {
        BlockRefusalKind::IncludeSplit => Reason::IncludeSplit,
        BlockRefusalKind::MacroBody => Reason::MacroBody,
        BlockRefusalKind::UnkeyedUnit => Reason::UnkeyedUnit,
        BlockRefusalKind::NestedOpening => Reason::NestedOpening,
        BlockRefusalKind::ToAmbiguous => Reason::ToAmbiguous,
        BlockRefusalKind::StayNotHonoured => Reason::StayNotHonoured,
    }
}

/// Merges `pins` into `map[site]` with empty (`pin none`, incurable) absorbing
/// (`spec/migrate.md` §8.3).
fn merge_pin_set<K: Ord>(
    map: &mut BTreeMap<K, (BTreeSet<Digest>, BTreeSet<Reason>)>,
    site: K,
    pins: impl IntoIterator<Item = Digest>,
    reasons: impl IntoIterator<Item = Reason>,
) {
    let incoming: BTreeSet<Digest> = pins.into_iter().collect();
    match map.entry(site) {
        std::collections::btree_map::Entry::Vacant(e) => {
            e.insert((incoming, reasons.into_iter().collect()));
        }
        std::collections::btree_map::Entry::Occupied(mut e) => {
            let (ps, rs) = e.get_mut();
            if incoming.is_empty() || ps.is_empty() {
                ps.clear();
            } else {
                ps.extend(incoming);
            }
            rs.extend(reasons);
        }
    }
}

/// Builds a qualified namespace tail as structured `Piece`s (`Identifier`,
/// interleaved with `Literal("::")`), never string-joined code (WP-193 W2).
fn qualified_name_pieces(components: &[Vec<u8>]) -> Vec<Piece> {
    let mut pieces = Vec::with_capacity(components.len().saturating_mul(2).saturating_sub(1));
    for (i, comp) in components.iter().enumerate() {
        if i > 0 {
            pieces.push(Piece::Literal(b"::".to_vec()));
        }
        pieces.push(Piece::Identifier { text: comp.clone(), key: None });
    }
    pieces
}

/// Start `(file, open_offset)` of a namespace opening's `ext.full`, independent
/// of whether `ext.full.hi` resides in the same file (W3).
pub(super) fn opening_start(sm: &SourceManager, span: Span) -> Option<(FileId, u64)> {
    if !span.lo.is_valid() {
        return None;
    }
    let lo_loc = if span.lo.is_macro() { sm.expansion_span(span.lo).lo } else { span.lo };
    let (f, lo) = sm.offset_of(lo_loc)?;
    Some((f, u64::from(lo)))
}

/// Refusal anchor `(file, lo, hi, tier, macro_site)` for a block-level refusal
/// at opening `open_loc` (`09` §11.2): outermost macro invocation when expanded
/// from a macro, otherwise the opening's first token in `open_file`.
pub(in crate::relocate) fn opening_anchor(
    unit: &Unit<'_>,
    open_loc: Loc,
    open_file: FileId,
    open_offset: u64,
    close_offset: Option<u64>,
) -> (FileId, u64, u64, u64, Option<MacroSite>) {
    if let Some((inv_file, inv_lo, inv_hi)) = invocation_range(unit, open_loc) {
        let ms = invocation_macro_site(unit, open_loc, inv_file);
        return (inv_file, inv_lo, inv_hi, tiers::T2, ms);
    }
    if let Some(r) = ranges::file_range(unit, open_loc, open_loc)
        && r.file == open_file
        && r.tier != ranges::Tier::MacroBody
    {
        return (open_file, u64::from(r.lo), u64::from(r.hi), tiers::T0, None);
    }
    (open_file, open_offset, close_offset.unwrap_or(open_offset), tiers::T0, None)
}

/// File span `(file, open_offset, close_offset)` of a namespace opening's `ext.full`,
/// matching `members.rs`'s `file_span_offsets`.
pub(in crate::relocate) fn opening_file_span(
    sm: &SourceManager,
    span: Span,
) -> Option<(FileId, u64, u64)> {
    if !span.lo.is_valid() || !span.hi.is_valid() {
        return None;
    }
    if let Some((f, lo, hi)) = sm.editable_file_range(span)
        && lo < hi
    {
        return Some((f, u64::from(lo), u64::from(hi)));
    }
    let lo_loc = if span.lo.is_macro() { sm.expansion_span(span.lo).lo } else { span.lo };
    let hi_loc = if span.hi.is_macro() { sm.expansion_span(span.hi).hi } else { span.hi };
    let (f1, lo) = sm.offset_of(lo_loc)?;
    let (f2, hi) = sm.offset_of(hi_loc)?;
    (f1 == f2 && lo < hi).then_some((f1, u64::from(lo), u64::from(hi)))
}

/// If `name` is spelled as a plain token matching `old_ident` inside a clean,
/// owned macro definition file, returns `Some((def_file, lo, hi))`.
fn owned_macro_body_token(
    unit: &Unit<'_>,
    name: Span,
    old_ident: &[u8],
    file_cache: &mut FileCache<'_>,
) -> Option<(FileId, u64, u64)> {
    let sm = unit.sm();
    let body = ranges::body_range(unit, name)?;
    let (def_file, lo, hi) = (body.range.file, body.range.lo, body.range.hi);
    if !file_cache.is_owned(def_file) || !sm.load_report(def_file).is_clean() {
        return None;
    }
    let bytes = sm.text(def_file).as_bytes().get(lo as usize..hi as usize)?;
    if bytes != old_ident {
        return None;
    }
    Some((def_file, u64::from(lo), u64::from(hi)))
}

/// Range of the outermost macro invocation's name token for `loc`, when `loc` is
/// a macro location expanding in a clean real file.
pub(in crate::relocate) fn invocation_range(
    unit: &Unit<'_>,
    loc: Loc,
) -> Option<(FileId, u64, u64)> {
    if !loc.is_macro() {
        return None;
    }
    let sm = unit.sm();
    let exp = sm.expansion_loc(loc);
    let r = ranges::file_range(unit, exp, exp)?;
    if unit.real_path(r.file).is_none() || !sm.load_report(r.file).is_clean() {
        return None;
    }
    Some((r.file, u64::from(r.lo), u64::from(r.hi)))
}

/// Builds a `MacroSite` for `loc`'s outermost invocation iff that invocation
/// resides in `claim_file`.
pub(in crate::relocate) fn invocation_macro_site(
    unit: &Unit<'_>,
    loc: Loc,
    claim_file: FileId,
) -> Option<MacroSite> {
    let (f, lo, hi) = invocation_range(unit, loc)?;
    if f != claim_file {
        return None;
    }
    let name = unit.sm().text(f).as_bytes().get(lo as usize..hi as usize)?;
    Some(MacroSite { name_start: lo, name: name.to_vec() })
}

/// Computes the refusal anchor `(file, lo, hi, macro_site)` per `09` §11.2:
/// for a site in a macro expansion, prefers the outermost macro invocation in
/// the expanding file; otherwise uses `fallback_at`, falling back to `(main, 0, 0)`.
fn refusal_anchor(
    unit: &Unit<'_>,
    name_lo: Loc,
    fallback_at: Option<(FileId, u64, u64)>,
    fallback_macro: Option<MacroSite>,
    main: FileId,
) -> (FileId, u64, u64, Option<MacroSite>) {
    if let Some((inv_file, inv_lo, inv_hi)) = invocation_range(unit, name_lo) {
        let ms = invocation_macro_site(unit, name_lo, inv_file);
        return (inv_file, inv_lo, inv_hi, ms);
    }
    if let Some((f, lo, hi)) = fallback_at {
        return (f, lo, hi, fallback_macro);
    }
    (main, 0, 0, None)
}

/// H-M's judgement of one rebuilt root opening (WP-254 T-B2): the opening, its moving
/// units (σ = M) with their display names, and its units H-M cannot judge, with why.
struct HRoot {
    root: DeclId,
    movers: BTreeMap<Digest, String>,
    unjudged: Vec<String>,
}

/// OWN-G3 / H-M (`docs/design/notes/195ka-h-at-fold-names-macros.md` §2.4, §5; design
/// 254r2 §2.3 and R4; WP-254 T-B2): judges every unit of every root `--from` opening of
/// class `RebuiltRoot`, which is not edited (its placement side is S). The units are
/// exactly [`super::members::rebuilt_root_units`]'s, the one enumerator the ownership
/// fact records from (no second derivation of a rebuilt root's units); each is pushed to
/// `iterated` as it is visited. A unit of a dependency (not owned) is excluded, as the
/// fact excludes it (P1). An owned unit the stay set marks as moving (σ = M), or a
/// friend-first entity tied to it that moves, is a mover; a unit the enumerator could not
/// key (`unjudged`) is one H-M cannot judge. Returns the openings with either, in
/// declaration order; [`h_verdict`] fails the map closed on the first.
#[allow(clippy::too_many_arguments)]
fn rebuilt_roots_h<L: BasisPartLoader>(
    unit: &Unit<'_>,
    owned_keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    ns_cache: &mut NsCache<'_>,
    bindings: &mut super::ownership::Bindings<'_>,
    (rule, ties): (&MigrateRule, &FriendTies),
    basis: &mut BasisLookup<'_, L>,
    iterated: &mut Vec<DeclId>,
) -> Result<Vec<HRoot>, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let units =
        super::members::rebuilt_root_units(ast, sm, owned_keys, ns_cache, file_cache, bindings);
    let mut roots: BTreeMap<DeclId, HRoot> = BTreeMap::new();
    let mut seen: BTreeSet<Digest> = BTreeSet::new();
    for u in &units.units {
        iterated.push(u.entity);
        if !owned_keys.owned(u.entity) {
            continue;
        }
        let k = match &u.local_file {
            Some(f) => slip_model::migrate::local_unit_key(&u.raw, f),
            None => u.raw,
        };
        let root = roots.entry(u.root).or_insert_with(|| HRoot {
            root: u.root,
            movers: BTreeMap::new(),
            unjudged: Vec::new(),
        });
        if seen.insert(k) && !basis.is_stay(&k)? {
            let disp = mover_display(ast, owned_keys, ns_cache, rule, u.entity, k);
            root.movers.insert(k, disp);
        }
        // A friend-first entity tied to the unit (WB4 / U4), if it moves.
        if let Some(friends) = ties.by_class.get(&k) {
            for &fk in friends {
                if seen.insert(fk) && !basis.is_stay(&fk)? {
                    root.movers.entry(fk).or_insert_with(|| format!("{fk}"));
                }
            }
        }
    }
    for u in &units.unjudged {
        iterated.push(u.entity);
        if !owned_keys.owned(u.entity) {
            continue;
        }
        let disp = slip_digest::display_name(ast, u.entity);
        let disp = if disp.is_empty() { "an unnamed unit".to_owned() } else { disp };
        roots
            .entry(u.root)
            .or_insert_with(|| HRoot {
                root: u.root,
                movers: BTreeMap::new(),
                unjudged: Vec::new(),
            })
            .unjudged
            .push(format!("{disp} ({})", u.cause));
    }
    Ok(roots.into_values().filter(|r| !r.movers.is_empty() || !r.unjudged.is_empty()).collect())
}

/// H-M's verdict over [`rebuilt_roots_h`]'s openings: the first with a mover fails with
/// `h_violation`, else the first with a unit H-M cannot judge fails with `h_unjudged`
/// (`spec/migrate.md`, H-M), naming the opening's site.
fn h_verdict(
    unit: &Unit<'_>,
    file_cache: &mut FileCache<'_>,
    roots: &[HRoot],
) -> Result<(), String> {
    let site = |file_cache: &mut FileCache<'_>, root: DeclId| {
        let ast = unit.ast();
        let sm = unit.sm();
        ast.decl_extents
            .get(root)
            .and_then(|ext| opening_start(sm, ext.full))
            .and_then(|(f, off)| file_cache.path(f).map(|p| site_text(sm, f, p, off)))
            .unwrap_or_else(|| "a site in no file".to_owned())
    };
    if let Some(r) = roots.iter().find(|r| !r.movers.is_empty()) {
        let names: Vec<&str> = r.movers.values().map(String::as_str).collect();
        return Err(format!(
            "h_violation: broken plan: rebuilt root opening at {} is unedited (side S) but holds \
             {} moving unit(s): {}",
            site(file_cache, r.root),
            names.len(),
            names.join(", ")
        ));
    }
    if let Some(r) = roots.first() {
        return Err(format!(
            "h_unjudged: broken plan: rebuilt root opening at {} is unedited (side S) but holds \
             {} unit(s) H-M cannot judge: {}",
            site(file_cache, r.root),
            r.unjudged.len(),
            r.unjudged.join(", ")
        ));
    }
    Ok(())
}

/// Design 254r2 §6, T-B2 (a test hook: no product path calls it): what H-M visits
/// ([`rebuilt_roots_h`]'s `iterated`, as `plan_blocks` runs it) and what the fact's
/// enumerator ([`super::members::rebuilt_root_units`]) gives, both as the unit ids
/// (a TU-local one scoped by its file) of the keyed units and the count of the units it
/// cannot key. The two must be equal.
#[doc(hidden)]
pub fn rebuilt_root_unit_sets<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    basis: &mut BasisLookup<'_, L>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<RebuiltRootUnitSets, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut ns_cache = NsCache::new(rule);
    let mut file_cache = FileCache::new(ownership, subject_path);
    let input = slip_digest::Input { ast, sm, subject_path, inclusions: unit.inclusions() };
    let mut keys = Keys::new(&input);
    let ties = friend_ties(unit, &mut keys, &mut ns_cache, &mut file_cache)?;
    let ro = ReadOnlyFiles::new(Some(ownership), sm, subject_path);
    let mut owned_keys = Keys::with_read_only(&input, ReadOnly::files(&ro));
    let mut bindings = super::ownership::Bindings::new(unit.pp_record());
    let mut iterated = Vec::new();
    rebuilt_roots_h(
        unit,
        &mut owned_keys,
        &mut file_cache,
        &mut ns_cache,
        &mut bindings,
        (rule, &ties),
        basis,
        &mut iterated,
    )?;
    let mut fact_keys = Keys::with_read_only(&input, ReadOnly::files(&ro));
    let mut bindings = super::ownership::Bindings::new(unit.pp_record());
    let units = super::members::rebuilt_root_units(
        ast,
        sm,
        &mut fact_keys,
        &mut ns_cache,
        &mut file_cache,
        &mut bindings,
    );
    let key_of = |u: &super::members::RebuiltUnit| match &u.local_file {
        Some(f) => slip_model::migrate::local_unit_key(&u.raw, f),
        None => u.raw,
    };
    let by_entity: BTreeMap<DeclId, Digest> =
        units.units.iter().map(|u| (u.entity, key_of(u))).collect();
    let unjudged: BTreeSet<DeclId> = units.unjudged.iter().map(|u| u.entity).collect();
    let mut out = RebuiltRootUnitSets {
        enumerated: units.units.iter().map(key_of).collect(),
        enumerated_unjudged: unjudged.len(),
        ..RebuiltRootUnitSets::default()
    };
    for e in iterated {
        if let Some(k) = by_entity.get(&e) {
            out.h.insert(*k);
        } else if unjudged.contains(&e) {
            out.h_unjudged += 1;
        } else {
            return Err(format!("H-M visited {e:?}, a unit the enumerator does not give"));
        }
    }
    Ok(out)
}

/// [`rebuilt_root_unit_sets`]'s result (a test hook's).
#[doc(hidden)]
#[derive(Debug, Default, PartialEq, Eq)]
pub struct RebuiltRootUnitSets {
    /// The unit ids of the keyed units H-M visits.
    pub h: BTreeSet<Digest>,
    /// How many units H-M visits that the enumerator cannot key.
    pub h_unjudged: usize,
    /// The unit ids of the keyed units the enumerator gives.
    pub enumerated: BTreeSet<Digest>,
    /// How many units the enumerator cannot key.
    pub enumerated_unjudged: usize,
}

/// A mover's display name: the name a `stay` names it by (N-B1, FR2), its unit id when
/// it has no name.
fn mover_display(
    ast: &Ast,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    rule: &MigrateRule,
    unit_ent: DeclId,
    k: Digest,
) -> String {
    let disp = slip_digest::display_name(ast, unit_ent);
    if disp.is_empty() {
        return format!("{k}");
    }
    // N-B1 (FR2): the subject displays by the name a `stay` names it by, using structured
    // `Designator` qualification when present (no double prefix on
    // `inline namespace legacy { namespace { ... } }`).
    if let Some(d) = keys.designator(unit_ent) {
        return slip_model::designator::qualify_display_with_designator(&disp, &d);
    }
    let ns = ns_cache
        .canonical_path(ast, unit_ent)
        .unwrap_or_else(|| ns_cache.path_with_anon(ast, unit_ent));
    let ns = if ns.is_empty() { rule.from.clone() } else { ns };
    policy_name(&disp, &ns)
}

/// Recursively collects every **mover** unit inside owned namespace opening `ns_decl`
/// (including nested namespaces, unnamed namespaces, and `extern "C"` linkage
/// blocks), consulting `basis.is_stay(&k)` for every unit so both positive and
/// negative lookups are recorded and no stayer is ever returned. (A rebuilt root
/// opening's units are H-M's, [`rebuilt_roots_h`].)
#[allow(clippy::too_many_arguments)]
fn collect_block_movers<L: BasisPartLoader>(
    ast: &Ast,
    sm: &SourceManager,
    ns_decl: DeclId,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    ns_cache: &mut NsCache,
    rule: &MigrateRule,
    ties: &FriendTies,
    basis: &mut BasisLookup<'_, L>,
) -> Result<BTreeMap<Digest, String>, String> {
    let mut movers: BTreeMap<Digest, String> = BTreeMap::new();
    let mut seen_units: BTreeSet<Digest> = BTreeSet::new();
    let mut stack: Vec<DeclId> = vec![ns_decl];

    while let Some(container) = stack.pop() {
        for member in ast.decls.members(container) {
            if is_synthetic_or_invalid(ast, member) {
                continue;
            }
            match ast.decls.get(member).kind() {
                DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export => {
                    stack.push(member);
                    continue;
                }
                // M6: directives, static_asserts, etc. are not units. SF-D1 (FR4): a
                // using-declaration or a namespace alias with a unit key is one, as the
                // members fact (§2.2 kind 3) and so the fold's pin sets have it: the movers
                // here are the same set, or a block holding only one votes `keep` where the
                // fold moves it (`unit_key` below drops the keyless ones).
                DeclKind::UsingDirective
                | DeclKind::UsingShadow
                | DeclKind::StaticAssert
                | DeclKind::AccessSpec
                | DeclKind::Empty => continue,
                _ => {}
            }

            let unit_ent = namespace_scope_unit(ast, keys, member);
            let Some(k) = unit_key(ast, sm, keys, file_cache, unit_ent) else {
                continue;
            };
            if seen_units.insert(k) && !basis.is_stay(&k)? {
                let disp = mover_display(ast, keys, ns_cache, rule, unit_ent, k);
                movers.insert(k, disp);
            }
            // Include any friend-first entity tied to `unit_ent` (WB4 / U4) if it moves.
            if let Some(friends) = ties.by_class.get(&k) {
                for &fk in friends {
                    if seen_units.insert(fk) && !basis.is_stay(&fk)? {
                        movers.entry(fk).or_insert_with(|| format!("{fk}"));
                    }
                }
            }
        }
    }

    Ok(movers)
}
