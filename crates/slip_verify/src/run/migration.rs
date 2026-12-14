//! D-1 migration verdicts over an existing verify report (§10.2 and §10.5).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::declared::{ForwarderChain, ForwarderPoint, ForwarderReason};
use slip_model::hash::content_digest;
use slip_model::json::Value;
use slip_model::overlay::Overlay;
use slip_model::spellings::Spellings;
use slip_model::verdict::FindingKind;
use slip_model::{DiagnosticPoint, Digest, MigrationDiagnostic, Shard, Status};

use crate::forwarders::{
    ForwarderObservation, ForwarderRefutation, ForwarderSiteReceipt, ForwarderUse,
    REFUSED_COUNTER_PREFIX, chain_from_counter,
};

use super::{OverlayRun, Report, RunVerdict, State, bytes, digest, obj, uv};

/// The canonical file, its pre-image content, and the half-open byte range.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PhysicalSite {
    pub path: Vec<u8>,
    pub lo: u64,
    pub hi: u64,
    pub pre_content: Digest,
}

/// What the exact-image verify parse says about a candidate in one reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteAnswer {
    Confirmed,
    Refuted,
    Unobserved,
    Blinded,
}

/// A reader's direct post-parse result, or its ordinary obligation slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandidateReading {
    Answer(SiteAnswer),
    /// The verify worker has checked this reader's expected written role
    /// and key for this slot. The fold checks the slot and reads its answer.
    Slot(usize),
}

/// How the migration writer contributed an ordinary obligation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotUse {
    /// Every writer of this deduplicated slot supplied it for this candidate.
    CandidateOnly,
    /// At least one ordinary edit depends on the same slot unconditionally.
    AlsoUnconditional,
}

/// The exact post range and all ordinary obligations used for one candidate.
/// Different readers can have different expected keys at that range.
#[derive(Clone, Debug)]
pub struct OrdinarySlots {
    pub lo: u64,
    pub hi: u64,
    pub indices: BTreeMap<usize, SlotUse>,
}

/// One provisional spelling, with its required readers identified by plan ID.
#[derive(Clone, Debug)]
pub struct CandidateSite {
    pub location: PhysicalSite,
    /// Where the exact edit correspondence places the ordinary obligations.
    pub ordinary: Option<OrdinarySlots>,
    /// `None` is an unknown reader set. `Some` lists every reader, including
    /// readers that failed to parse, with the answer from its bound verify
    /// shard. Only a complete coverage check may omit a reader.
    pub readers: Option<BTreeMap<Digest, CandidateReading>>,
}

/// Rebuild the final overlay's role-scoped ordinary obligations. The caller
/// still has to supply the exact tested image and every required reader.
pub fn final_sites(overlay: &Overlay) -> Option<Vec<CandidateSite>> {
    let mut by_site = BTreeMap::new();
    for role in &overlay.spelling_roles {
        let index = usize::try_from(role.spelling).ok()?;
        let spelling = overlay.spellings.get(index)?;
        let file = overlay.files.get(usize::try_from(spelling.file).ok()?)?;
        let physical = PhysicalSite {
            path: file.path.clone(),
            pre_content: file.pre.content,
            lo: role.pre_lo,
            hi: role.pre_hi,
        };
        let (slots, readers) = by_site.entry(physical).or_insert_with(|| {
            (
                OrdinarySlots { lo: spelling.lo, hi: spelling.hi, indices: BTreeMap::new() },
                BTreeMap::new(),
            )
        });
        if (slots.lo, slots.hi) != (spelling.lo, spelling.hi)
            || readers.insert(role.observer, CandidateReading::Slot(index)).is_some()
        {
            return None;
        }
        let usage =
            if role.candidate_only { SlotUse::CandidateOnly } else { SlotUse::AlsoUnconditional };
        if slots.indices.insert(index, usage).is_some_and(|old| old != usage) {
            return None;
        }
    }
    Some(
        by_site
            .into_iter()
            .map(|(location, (ordinary, readers))| CandidateSite {
                location,
                ordinary: Some(ordinary),
                readers: Some(readers),
            })
            .collect(),
    )
}

/// Candidate evidence from the verify parse, bound to the report's image.
#[derive(Clone, Copy, Debug)]
pub struct JudgeInput<'a> {
    pub plan: Digest,
    pub declared: Digest,
    pub round: u64,
    pub overlay: Digest,
    pub sites: &'a [CandidateSite],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationTier {
    Verified,
    VerifiedByOutcome,
    Unchanged,
    Unverified,
}

impl MigrationTier {
    pub fn name(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::VerifiedByOutcome => "verified_by_outcome",
            Self::Unchanged => "unchanged",
            Self::Unverified => "unverified",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MigrationReason {
    Residue,
    NotParsed,
    Mismatch,
    Coverage,
    OpenWorldEvidenceMissing,
    PatternResidue,
    Stale,
    Ownership,
    Spelling,
    SiteRefuted,
    SiteUnobserved,
    SiteBlinded,
}

impl MigrationReason {
    pub fn name(self) -> &'static str {
        match self {
            Self::Residue => "residue",
            Self::NotParsed => "not_parsed",
            Self::Mismatch => "mismatch",
            Self::Coverage => "coverage",
            Self::OpenWorldEvidenceMissing => "open_world_evidence_missing",
            Self::PatternResidue => "pattern_residue",
            Self::Stale => "stale",
            Self::Ownership => "ownership",
            Self::Spelling => "spelling",
            Self::SiteRefuted => "site_refuted",
            Self::SiteUnobserved => "site_unobserved",
            Self::SiteBlinded => "site_blinded",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationVerdict {
    pub observer: Digest,
    pub tier: MigrationTier,
    pub reasons: BTreeSet<MigrationReason>,
    pub sites: BTreeSet<PhysicalSite>,
}

/// Locations bound to the post-image of one diagnosed reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseDiagnostics {
    pub total: u64,
    pub overlay_points: Vec<(usize, u64)>,
    pub unchanged_files: BTreeSet<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationReport {
    /// The original strict run verdict with any D-1 site/coverage failures.
    pub verdict: RunVerdict,
    pub run_wide_failure: bool,
    /// One row per selected observer, in plan order.
    pub observers: Vec<MigrationVerdict>,
    /// One result per candidate site, parallel to [`JudgeInput::sites`].
    pub sites: Vec<SiteAnswer>,
    /// Readers with a determinate rejection that has no exact site association.
    pub unattributed: BTreeSet<Digest>,
    /// An edited ambiguity candidate with all competing declarations unchanged.
    pub ambiguity_candidates: BTreeSet<(usize, u64)>,
    /// Selected readers with a successfully parsed, scoped post-image.
    pub parsed_readers: BTreeSet<Digest>,
    /// Overlay files observed in a reader that did not parse.
    pub unparsed_files: BTreeSet<Vec<u8>>,
    /// Readers of each overlay file ordinal in the exact post-image.
    pub post_file_readers: BTreeMap<usize, BTreeSet<Digest>>,
    /// Exact post-image diagnostic locations used to identify a failed insertion.
    pub forwarder_diagnostic_points: BTreeSet<(usize, u64)>,
    /// Each reader's independently bound primary and associated note carets.
    pub forwarder_diagnostics: BTreeMap<Digest, Vec<ForwarderDiagnostic>>,
    /// Reader-keyed physical carets, including known unchanged files.
    pub parse_diagnostics: BTreeMap<Digest, ParseDiagnostics>,
    /// Known determinate mismatch groups. Keyed by their normalized unit ID.
    pub forwarder_comparison_keys: BTreeSet<Digest>,
    /// Readers whose determinate findings did not all have listed comparison keys.
    pub forwarder_incomplete_comparisons: BTreeSet<Digest>,
    /// Failed declared-forwarder identities by exact post-image reader.
    pub forwarder_refusals: BTreeMap<Digest, BTreeSet<Digest>>,
    /// Typed refutations at this reader's exact post-image declaration offset.
    pub forwarder_refutations: BTreeMap<Digest, BTreeSet<ForwarderRefutation>>,
    /// Exact post-image declarations whose own forwarder checks passed.
    pub forwarder_observations: BTreeMap<Digest, BTreeSet<ForwarderObservation>>,
    /// Kiln routes through declared forwarders, anchored to the same readers.
    pub forwarder_uses: BTreeMap<Digest, BTreeSet<ForwarderUse>>,
    pub forwarder_chains: BTreeMap<Digest, BTreeSet<ForwarderChain>>,
    pub forwarder_sites: BTreeMap<Digest, BTreeSet<ForwarderSiteReceipt>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForwarderDiagnostic {
    /// Overlay file ordinal and post-image offset, when the caret is edited.
    pub primary: Option<(usize, u64)>,
    pub primary_reason: ForwarderReason,
    /// Independently bound edited notes. A matching note signals a conflict.
    pub notes: BTreeSet<(usize, u64)>,
}

impl MigrationReport {
    /// A re-folded file needs a fresh parse from its known pre-image readers
    /// and from any additional reader found in the exact post-image.
    pub fn reparsed_file(&self, path: &[u8], readers: impl Iterator<Item = Digest>) -> bool {
        let mut readers = readers.peekable();
        readers.peek().is_some()
            && readers.all(|reader| self.parsed_readers.contains(&reader))
            && !self.unparsed_files.contains(path)
    }
}

#[derive(Clone, Debug)]
pub(super) struct ObserverRow {
    id: Digest,
    state: State,
    post_scope_known: bool,
    /// Indices of overlay files read with the bound post-image content.
    post_files: BTreeSet<usize>,
    /// The ordinary section already accepted by `Report::read_sections`.
    spellings: Option<Spellings>,
    diagnostics: Option<PhysicalErrors>,
    forwarders: ForwarderReceipts,
}

#[derive(Clone, Debug, Default)]
struct ForwarderReceipts {
    refusals: BTreeSet<Digest>,
    refutations: BTreeSet<ForwarderRefutation>,
    observations: BTreeSet<ForwarderObservation>,
    uses: BTreeSet<ForwarderUse>,
    chains: BTreeSet<ForwarderChain>,
    sites: BTreeSet<ForwarderSiteReceipt>,
}

impl ForwarderReceipts {
    fn read(shard: &Shard, state: State, overlay: &OverlayRun, files: &BTreeSet<usize>) -> Self {
        let counters = shard.counters.iter().filter_map(|c| (c.value == 1).then_some(&c.name));
        if !counters.clone().any(|name| name.starts_with("verify.forwarders.")) {
            return Self::default();
        }
        let posts = files
            .iter()
            .map(|&i| &overlay.overlay.files[i])
            .map(|f| (content_digest(&f.path), f.post.size))
            .collect::<BTreeMap<_, _>>();
        let bound = |p: ForwarderPoint| posts.get(&p.file).is_some_and(|&size| p.offset < size);
        let mut receipts = Self::default();
        for name in counters {
            if state == State::Mismatch {
                if let Some(id) =
                    name.strip_prefix(REFUSED_COUNTER_PREFIX).and_then(Digest::from_hex)
                {
                    receipts.refusals.insert(id);
                }
                if let Some(row) =
                    ForwarderRefutation::from_counter(name).filter(|r| bound(r.point))
                {
                    receipts.refutations.insert(row);
                }
            }
            if let Some(row) = ForwarderObservation::from_counter(name).filter(|r| bound(r.point()))
            {
                receipts.observations.insert(row);
            } else if let Some(row) = ForwarderUse::from_counter(name) {
                receipts.uses.insert(row);
            } else if let Some(row) =
                chain_from_counter(name).filter(|r| r.steps.iter().copied().all(bound))
            {
                receipts.chains.insert(row);
            } else if let Some(row) =
                ForwarderSiteReceipt::from_counter(name).filter(|r| bound(r.point))
            {
                receipts.sites.insert(row);
            }
        }
        receipts
    }
}

fn parse_error_locations<'a>(
    rows: impl Iterator<Item = &'a ObserverRow>,
) -> BTreeMap<Digest, ParseDiagnostics> {
    rows.filter_map(|row| {
        let errors = row.diagnostics.as_ref()?;
        let locations = ParseDiagnostics {
            total: errors.total,
            overlay_points: errors.points.clone(),
            unchanged_files: errors.unchanged_files.clone(),
        };
        Some((row.id, locations))
    })
    .collect()
}

fn forwarder_receipts<'a, T: Clone + 'a>(
    readers: impl Iterator<Item = &'a ObserverRow>,
    receipts: impl Fn(&'a ObserverRow) -> &'a BTreeSet<T>,
) -> BTreeMap<Digest, BTreeSet<T>> {
    readers
        .map(|row| (row.id, receipts(row)))
        .filter(|(_, set)| !set.is_empty())
        .map(|(id, set)| (id, set.clone()))
        .collect()
}

impl ObserverRow {
    pub(super) fn new(
        id: Digest,
        state: State,
        overlay: Option<&OverlayRun>,
        post: Option<&Shard>,
    ) -> Self {
        let mut post_files = BTreeSet::new();
        let mut post_scope_known = state == State::Unchanged;
        if let (Some(overlay), Some(inputs)) = (overlay, post.and_then(|s| s.inputs.as_deref())) {
            let files = &overlay.overlay.files;
            post_scope_known = true;
            for file in inputs {
                if let Ok(i) = files.binary_search_by(|f| f.path.cmp(&file.path)) {
                    if files[i].post.size == file.size && files[i].post.content == file.content {
                        post_files.insert(i);
                    } else {
                        post_scope_known = false;
                    }
                }
            }
        }
        let spellings = if matches!(state, State::Verified | State::Mismatch) {
            post.and_then(|s| s.spellings.clone())
        } else {
            None
        };
        let forwarders = if post_scope_known && matches!(state, State::Verified | State::Mismatch) {
            overlay.zip(post).map_or_else(ForwarderReceipts::default, |(o, s)| {
                ForwarderReceipts::read(s, state, o, &post_files)
            })
        } else {
            ForwarderReceipts::default()
        };
        Self { id, state, post_scope_known, post_files, spellings, diagnostics: None, forwarders }
    }

    fn spelling_answer(&self, index: usize) -> SiteAnswer {
        let Some(section) = &self.spellings else { return SiteAnswer::Unobserved };
        let index = index as u64;
        if crate::spelling::held(&section.held, index) {
            return SiteAnswer::Confirmed;
        }
        if let Ok(i) = section.failed.binary_search_by_key(&index, |failure| failure.index)
            && section.failed[i].found.is_some()
        {
            return SiteAnswer::Refuted;
        }
        SiteAnswer::Unobserved
    }

    fn saw_spelling(&self, slots: &OrdinarySlots) -> bool {
        self.spellings.as_ref().is_some_and(|s| {
            slots.indices.keys().any(|&index| {
                let index = index as u64;
                crate::spelling::held(&s.held, index)
                    || s.failed.binary_search_by_key(&index, |failure| failure.index).is_ok()
            })
        })
    }
}

#[derive(Clone, Copy)]
enum DiagnosticImagePoint {
    Kept(usize, u64),
    Unchanged,
    Edited(usize, u64),
}

fn ambiguity_candidate(
    candidates: &[DiagnosticPoint],
    bound: &impl Fn(DiagnosticPoint) -> Option<DiagnosticImagePoint>,
) -> Option<(usize, u64)> {
    let mut edited = None;
    let mut unchanged = false;
    for &candidate in candidates {
        match bound(candidate)? {
            DiagnosticImagePoint::Kept(..) | DiagnosticImagePoint::Unchanged => unchanged = true,
            DiagnosticImagePoint::Edited(file, offset) => {
                if edited.replace((file, offset)).is_some() {
                    return None;
                }
            }
        }
    }
    if unchanged { edited } else { None }
}

#[derive(Clone, Debug)]
struct PhysicalErrors {
    total: u64,
    points: Vec<(usize, u64)>,
    unchanged_files: BTreeSet<Vec<u8>>,
    ambiguity_candidates: BTreeSet<(usize, u64)>,
    forwarders: Vec<ForwarderDiagnostic>,
}

#[derive(Default)]
struct AttributedErrors {
    direct: BTreeSet<Digest>,
    physical: BTreeMap<Digest, BTreeSet<usize>>,
}

impl AttributedErrors {
    fn covers(&self, row: &ObserverRow) -> bool {
        row.diagnostics.as_ref().map_or_else(
            || self.direct.contains(&row.id),
            |errors| self.physical.get(&row.id).map_or(0, BTreeSet::len) as u64 == errors.total,
        )
    }

    fn match_points(&mut self, row: &ObserverRow, file: usize, slots: &OrdinarySlots) -> bool {
        let Some(errors) = &row.diagnostics else { return false };
        let matching = errors.points.iter().enumerate().filter_map(|(index, &(i, offset))| {
            (i == file && (slots.lo..slots.hi).contains(&offset)).then_some(index)
        });
        let mut matching = matching.peekable();
        if matching.peek().is_none() {
            return false;
        }
        self.physical.entry(row.id).or_default().extend(matching);
        true
    }
}

impl MigrationReport {
    /// The `migration_verdicts` field of a D-1 report (§10.5).
    pub fn verdicts_json(&self) -> Value {
        Value::Array(
            self.observers
                .iter()
                .map(|row| {
                    let reasons = row
                        .reasons
                        .iter()
                        .map(|reason| Value::Str(reason.name().to_owned()))
                        .collect();
                    let sites = row
                        .sites
                        .iter()
                        .map(|s| {
                            obj(vec![("path", bytes(&s.path)), ("lo", uv(s.lo)), ("hi", uv(s.hi))])
                        })
                        .collect();
                    let mut fields = vec![
                        ("observer", digest(&row.observer)),
                        ("verdict", Value::Str(row.tier.name().to_owned())),
                        ("reasons", Value::Array(reasons)),
                        ("sites", Value::Array(sites)),
                    ];
                    if let Some(ids) = self.forwarder_refusals.get(&row.observer) {
                        fields.push((
                            "forwarder_refusals",
                            Value::Array(ids.iter().map(digest).collect()),
                        ));
                    }
                    obj(fields)
                })
                .collect(),
        )
    }
}

impl Report {
    /// Collect the validated states needed for D-1, before adding observers.
    ///
    /// # Panics
    ///
    /// If called after adding an observer.
    pub fn enable_migration_verdicts(&mut self) {
        assert!(self.selected == 0, "D-1 verdicts must be enabled before adding observers");
        self.migration_observers.get_or_insert_with(BTreeMap::new);
    }

    /// Add primary diagnostic points from the completed verify parse. The caller
    /// must bind the evidence to that exact worker result, including the attempt.
    pub fn migration_diagnostic_points(
        &mut self,
        position: u64,
        shard: &Shard,
        points: &[DiagnosticPoint],
    ) {
        let diagnostics: Vec<_> = points
            .iter()
            .map(|&primary| MigrationDiagnostic {
                primary,
                candidates: Vec::new(),
                notes: Vec::new(),
                names_nothing: false,
            })
            .collect();
        self.migration_diagnostics(position, shard, None, &diagnostics);
    }

    /// Add carets and attached declaration candidate notes from one exact parse.
    pub fn migration_diagnostics(
        &mut self,
        position: u64,
        shard: &Shard,
        pre: Option<&Shard>,
        diagnostics: &[MigrationDiagnostic],
    ) {
        let Some(rows) = self.migration_observers.as_ref() else { return };
        let Some(row) = rows.get(&position) else { return };
        let (Some(overlay), Some(inputs)) = (&self.overlay, &shard.inputs) else { return };
        if row.state != State::NotParsed
            || !row.post_scope_known
            || shard.outcome.status != Status::Diagnosed
            || shard.outcome.errors == 0
            || diagnostics.len() as u64 > shard.outcome.errors
            || self.verify_identity(shard, &row.id).is_err()
        {
            return;
        }
        let files = &overlay.overlay.files;
        let bound = |point: DiagnosticPoint| {
            let input = inputs.get(point.input)?;
            let offset = u64::from(point.offset);
            if offset >= input.size {
                return None;
            }
            let Ok(index) = files.binary_search_by(|f| f.path.cmp(&input.path)) else {
                let pre = pre?.inputs.as_ref()?;
                let index = pre.binary_search_by(|f| f.path.cmp(&input.path)).ok()?;
                return (pre[index] == *input).then_some(DiagnosticImagePoint::Unchanged);
            };
            let file = &files[index];
            if !row.post_files.contains(&index) || file.post.content != input.content {
                return None;
            }
            let at = file.spans.partition_point(|span| span.post_hi <= offset);
            let edited = file.spans.get(at).is_some_and(|span| span.post_lo <= offset);
            if edited {
                Some(DiagnosticImagePoint::Edited(index, offset))
            } else if file.pre == file.post || !file.spans.is_empty() {
                Some(DiagnosticImagePoint::Kept(index, offset))
            } else {
                None
            }
        };
        let mut points = Vec::new();
        let mut unchanged_files = BTreeSet::new();
        let mut ambiguity_candidates = BTreeSet::new();
        let mut forwarders = Vec::new();
        for diagnostic in diagnostics {
            let primary = bound(diagnostic.primary);
            let edited = |point| match point {
                Some(DiagnosticImagePoint::Edited(file, offset)) => Some((file, offset)),
                _ => None,
            };
            let primary_reason = if diagnostic.names_nothing {
                ForwarderReason::NamesNothing
            } else {
                ForwarderReason::Conflict
            };
            forwarders.push(ForwarderDiagnostic {
                primary: edited(primary),
                primary_reason,
                notes: diagnostic.notes.iter().filter_map(|&note| edited(bound(note))).collect(),
            });
            match primary {
                Some(
                    DiagnosticImagePoint::Edited(file, offset)
                    | DiagnosticImagePoint::Kept(file, offset),
                ) => {
                    points.push((file, offset));
                }
                Some(DiagnosticImagePoint::Unchanged) => {
                    if let Some(input) = inputs.get(diagnostic.primary.input) {
                        unchanged_files.insert(input.path.clone());
                    }
                }
                None => continue,
            }
            if matches!(primary, Some(DiagnosticImagePoint::Kept(..)))
                && let Some(candidate) = ambiguity_candidate(&diagnostic.candidates, &bound)
            {
                ambiguity_candidates.insert(candidate);
            }
        }
        if let Some(row) =
            self.migration_observers.as_mut().and_then(|rows| rows.get_mut(&position))
        {
            row.diagnostics = Some(PhysicalErrors {
                total: shard.outcome.errors,
                points,
                unchanged_files,
                ambiguity_candidates,
                forwarders,
            });
        }
    }

    /// Interpret the exact comparison held by this report. When a requested
    /// closed-world comparison loses its premise, run this on an independent
    /// open-world comparison of the same parsed image to obtain local tiers.
    /// This report cannot on its own issue those tiers from closed-world rows.
    pub fn migration_verdicts(&self, input: JudgeInput<'_>) -> Option<MigrationReport> {
        let entries = self.migration_observers.as_ref()?;
        let readers: BTreeMap<_, _> = entries.values().map(|entry| (entry.id, entry)).collect();
        let overlay = self.overlay.as_deref().filter(|o| {
            o.id == input.overlay
                && self.header.plan == input.plan
                && self.header.declared == input.declared
                && self.header.round == input.round
        });
        let mut global = self.migration_global_reasons(overlay, &readers);
        let site_overlay = overlay.filter(|_| !global.contains(&MigrationReason::Coverage));
        let sites = CheckedSites::check(input.sites, site_overlay, &readers);
        if sites.unknown_scope {
            global.insert(MigrationReason::Coverage);
        }
        let spelling_files =
            self.failed_spelling_files(overlay, &sites.candidate_only).unwrap_or_else(|| {
                global.insert(MigrationReason::Spelling);
                BTreeSet::new()
            });
        let closed_world_lost = self.pattern_premise.requested && !self.closed_world_complete();
        let run_wide_failure = closed_world_lost
            || !global.is_empty()
            || !spelling_files.is_empty()
            || sites.answers.iter().any(|a| *a != SiteAnswer::Confirmed);
        let verdict = self.verdict_with_gate(run_wide_failure);
        let observers =
            self.observer_verdicts(entries, &global, &spelling_files, &sites, closed_world_lost);
        let (parsed_readers, unparsed_files) = parse_coverage(overlay, &readers);
        let bound = || site_overlay.into_iter().flat_map(|_| readers.values().copied());
        let forwarder_bound = || overlay.into_iter().flat_map(|_| readers.values().copied());
        let ambiguity_candidates = diagnosed_rows(bound())
            .flat_map(|errors| errors.ambiguity_candidates.iter().copied())
            .collect();
        let (
            forwarder_diagnostic_points,
            forwarder_comparison_keys,
            forwarder_incomplete_comparisons,
        ) = self.forwarder_findings(bound());
        Some(MigrationReport {
            verdict,
            run_wide_failure,
            observers,
            sites: sites.answers,
            unattributed: self.unattributed_rejections(&readers, &sites.attributed_parse_errors),
            ambiguity_candidates,
            parsed_readers,
            unparsed_files,
            post_file_readers: if overlay.is_some() {
                post_file_readers(&readers)
            } else {
                BTreeMap::new()
            },
            forwarder_diagnostic_points,
            forwarder_diagnostics: forwarder_bound()
                .filter_map(|row| Some((row.id, row.diagnostics.as_ref()?.forwarders.clone())))
                .collect(),
            parse_diagnostics: parse_error_locations(bound()),
            forwarder_comparison_keys,
            forwarder_incomplete_comparisons,
            forwarder_refusals: forwarder_receipts(forwarder_bound(), |row| {
                &row.forwarders.refusals
            }),
            forwarder_refutations: forwarder_receipts(forwarder_bound(), |row| {
                &row.forwarders.refutations
            }),
            forwarder_observations: forwarder_receipts(forwarder_bound(), |row| {
                &row.forwarders.observations
            }),
            forwarder_uses: forwarder_receipts(forwarder_bound(), |row| &row.forwarders.uses),
            forwarder_chains: forwarder_receipts(forwarder_bound(), |row| &row.forwarders.chains),
            forwarder_sites: forwarder_receipts(forwarder_bound(), |row| &row.forwarders.sites),
        })
    }

    fn observer_verdicts(
        &self,
        entries: &BTreeMap<u64, ObserverRow>,
        global: &BTreeSet<MigrationReason>,
        spelling_files: &BTreeSet<usize>,
        sites: &CheckedSites<'_>,
        closed_world_lost: bool,
    ) -> Vec<MigrationVerdict> {
        let by_outcome = self.outcome_observers();
        let stale_observers: BTreeSet<_> = self.stale.keys().map(|&(_, pos)| pos).collect();
        entries
            .iter()
            .map(|(&position, row)| {
                let (observer, state) = (row.id, row.state);
                let mut reasons = global.clone();
                let mut rejected_sites = BTreeSet::new();
                if !spelling_files.is_empty()
                    && (!row.post_scope_known || !row.post_files.is_disjoint(spelling_files))
                {
                    reasons.insert(MigrationReason::Spelling);
                }
                if self.has_residue(&observer) {
                    reasons.insert(MigrationReason::Residue);
                }
                if stale_observers.contains(&position) {
                    reasons.insert(MigrationReason::Stale);
                }
                if self.ownership_pending.contains_key(&position) {
                    reasons.insert(MigrationReason::Ownership);
                }
                for &(site, answer) in sites.rejected_by_reader.get(&observer).into_iter().flatten()
                {
                    reasons.insert(match answer {
                        SiteAnswer::Refuted => MigrationReason::SiteRefuted,
                        SiteAnswer::Blinded => MigrationReason::SiteBlinded,
                        SiteAnswer::Unobserved => MigrationReason::SiteUnobserved,
                        SiteAnswer::Confirmed => unreachable!("only rejected sites are listed"),
                    });
                    rejected_sites.insert(site.clone());
                }
                if closed_world_lost && matches!(state, State::Verified | State::Mismatch) {
                    reasons.insert(MigrationReason::OpenWorldEvidenceMissing);
                }
                let tier = if by_outcome.contains_key(&position) {
                    MigrationTier::VerifiedByOutcome
                } else {
                    if self.pattern_residue().contains_key(&position) {
                        reasons.insert(MigrationReason::PatternResidue);
                    }
                    provisional_tier(state, &mut reasons)
                };
                let tier = if reasons.is_empty() { tier } else { MigrationTier::Unverified };
                MigrationVerdict { observer, tier, reasons, sites: rejected_sites }
            })
            .collect()
    }

    fn forwarder_findings<'a>(
        &self,
        rows: impl Iterator<Item = &'a ObserverRow>,
    ) -> (BTreeSet<(usize, u64)>, BTreeSet<Digest>, BTreeSet<Digest>) {
        let forwarder_diagnostic_points =
            diagnosed_rows(rows).flat_map(|errors| errors.points.iter().copied()).collect();
        let forwarder_comparison_keys = self
            .groups
            .values()
            .filter(|g| {
                !matches!(
                    g.shown.kind,
                    FindingKind::Indeterminate | FindingKind::DerivedIndeterminate
                )
            })
            .filter_map(|g| g.shown.key)
            .collect();
        let forwarder_incomplete_comparisons = self
            .not_verified
            .values()
            .filter(|row| row.findings.saturating_sub(row.indeterminate) > row.listed)
            .map(|row| row.observer)
            .collect();
        (forwarder_diagnostic_points, forwarder_comparison_keys, forwarder_incomplete_comparisons)
    }

    fn migration_global_reasons(
        &self,
        overlay: Option<&OverlayRun>,
        readers: &BTreeMap<Digest, &ObserverRow>,
    ) -> BTreeSet<MigrationReason> {
        let mut global = BTreeSet::new();
        if overlay.is_none()
            || self.selected != self.header.plan_observers
            || readers.values().any(|row| !can_scope(row.state))
        {
            global.insert(MigrationReason::Coverage);
        }
        if self.kept_rejected().next().is_some() {
            global.insert(MigrationReason::Stale);
        }
        if self.has_rules()
            && self
                .ownership
                .as_ref()
                .is_none_or(|o| o.issue_count() > 0 || o.folded_observers != self.rule_use_folded)
        {
            global.insert(MigrationReason::Ownership);
        }
        global
    }

    fn failed_spelling_files(
        &self,
        overlay: Option<&OverlayRun>,
        candidate_only: &BTreeSet<usize>,
    ) -> Option<BTreeSet<usize>> {
        self.spellings()
            .iter()
            .enumerate()
            .filter(|(i, outcome)| !outcome.passed() && !candidate_only.contains(i))
            .map(|(i, _)| Some(overlay?.overlay.spellings.get(i)?.file as usize))
            .collect()
    }

    fn unattributed_rejections(
        &self,
        readers: &BTreeMap<Digest, &ObserverRow>,
        attributed_parse_errors: &AttributedErrors,
    ) -> BTreeSet<Digest> {
        self.not_verified
            .values()
            .filter(|entry| {
                match entry.independent.as_ref().map_or(entry.state, |(state, _)| *state) {
                    State::NotParsed => readers
                        .get(&entry.observer)
                        .is_none_or(|row| !attributed_parse_errors.covers(row)),
                    // Digest findings have no binding to a provisional spelling obligation.
                    State::Mismatch => entry.findings > entry.indeterminate,
                    _ => false,
                }
            })
            .map(|entry| entry.observer)
            .collect()
    }
}

fn diagnosed_rows<'a>(
    rows: impl Iterator<Item = &'a ObserverRow>,
) -> impl Iterator<Item = &'a PhysicalErrors> {
    rows.filter_map(|row| row.diagnostics.as_ref())
}

fn parse_coverage(
    overlay: Option<&OverlayRun>,
    readers: &BTreeMap<Digest, &ObserverRow>,
) -> (BTreeSet<Digest>, BTreeSet<Vec<u8>>) {
    let Some(overlay) = overlay else { return (BTreeSet::new(), BTreeSet::new()) };
    let (mut parsed, mut unparsed_files) = (BTreeSet::new(), BTreeSet::new());
    for row in readers.values() {
        if row.post_scope_known && matches!(row.state, State::Verified | State::Mismatch) {
            parsed.insert(row.id);
        } else {
            unparsed_files.extend(
                row.post_files.iter().map(|&index| overlay.overlay.files[index].path.clone()),
            );
        }
    }
    (parsed, unparsed_files)
}

fn post_file_readers(
    readers: &BTreeMap<Digest, &ObserverRow>,
) -> BTreeMap<usize, BTreeSet<Digest>> {
    let mut by_file = BTreeMap::<_, BTreeSet<_>>::new();
    for row in readers.values() {
        for &file in &row.post_files {
            by_file.entry(file).or_default().insert(row.id);
        }
    }
    by_file
}

// One diagnostic point must not choose between overlapping candidates. Pairs
// with a common position can arise even from kept ranges with no edit span.
fn physical_ranges(sites: &[CandidateSite]) -> BTreeSet<(&[u8], u64, u64)> {
    let mut files: BTreeMap<&[u8], Vec<(u64, u64)>> = BTreeMap::new();
    for site in sites {
        if let Some(slots) = &site.ordinary
            && slots.lo < slots.hi
        {
            files.entry(&site.location.path).or_default().push((slots.lo, slots.hi));
        }
    }
    let mut result = BTreeSet::new();
    for (path, mut ranges) in files {
        ranges.sort_unstable();
        let mut prior_end = 0;
        for (index, &(lo, hi)) in ranges.iter().enumerate() {
            if prior_end <= lo && ranges.get(index + 1).is_none_or(|&(start, _)| hi <= start) {
                result.insert((path, lo, hi));
            }
            prior_end = prior_end.max(hi);
        }
    }
    result
}

#[derive(Default)]
struct CheckedSites<'a> {
    locations: BTreeSet<&'a PhysicalSite>,
    claimed_slots: BTreeSet<usize>,
    candidate_only: BTreeSet<usize>,
    rejected_by_reader: BTreeMap<Digest, Vec<(&'a PhysicalSite, SiteAnswer)>>,
    attributed_parse_errors: AttributedErrors,
    answers: Vec<SiteAnswer>,
    unknown_scope: bool,
}

impl<'a> CheckedSites<'a> {
    fn check(
        sites: &'a [CandidateSite],
        overlay: Option<&OverlayRun>,
        readers: &BTreeMap<Digest, &ObserverRow>,
    ) -> Self {
        let ranges = if readers.values().any(|reader| reader.diagnostics.is_some()) {
            physical_ranges(sites)
        } else {
            BTreeSet::new()
        };
        let mut checked = Self::default();
        for site in sites {
            checked.add(site, overlay, readers, &ranges);
        }
        checked
    }

    fn add(
        &mut self,
        site: &'a CandidateSite,
        overlay: Option<&OverlayRun>,
        observers: &BTreeMap<Digest, &ObserverRow>,
        ranges: &BTreeSet<(&[u8], u64, u64)>,
    ) {
        let physical = &site.location;
        let file_index = overlay.and_then(|o| {
            let files = &o.overlay.files;
            files.binary_search_by(|f| f.path.cmp(&physical.path)).ok().filter(|&i| {
                physical.lo < physical.hi
                    && physical.hi <= files[i].pre.size
                    && physical.pre_content == files[i].pre.content
            })
        });
        let valid_readers = site.readers.as_ref().filter(|readers| {
            self.locations.insert(physical) && readers.keys().all(|id| observers.contains_key(id))
        });
        let (Some(overlay), Some(file), Some(readers)) = (overlay, file_index, valid_readers)
        else {
            self.answers.push(SiteAnswer::Unobserved);
            self.unknown_scope = true;
            return;
        };
        if !self.bind_slots(site.ordinary.as_ref(), file, overlay, readers) {
            self.answers.push(SiteAnswer::Unobserved);
            self.unknown_scope = true;
            return;
        }
        let physical_slots = site.ordinary.as_ref().filter(|slots| {
            let image = &overlay.overlay.files[file];
            let pre = (physical.lo, physical.hi);
            let post = (slots.lo, slots.hi);
            let at = image.spans.partition_point(|span| span.pre_hi <= pre.0);
            ranges.contains(&(physical.path.as_slice(), post.0, post.1))
                && (image.spans.get(at).is_some_and(|span| {
                    (span.pre_lo, span.pre_hi) == pre && (span.post_lo, span.post_hi) == post
                }) || ((!image.spans.is_empty() || image.pre == image.post)
                    && image.kept_post_range(pre.0, pre.1) == Some(post)))
        });
        let mut answer = site_answer(
            file,
            physical_slots,
            readers,
            observers,
            &mut self.attributed_parse_errors,
        );
        let mut additional = Vec::new();
        if let Some(slots) = &site.ordinary {
            for (&id, row) in observers {
                if readers.contains_key(&id) || !row.post_files.contains(&file) {
                    continue;
                }
                if physical_slots.is_some_and(|slots| {
                    self.attributed_parse_errors.match_points(row, file, slots)
                }) {
                    additional.push(id);
                    answer = SiteAnswer::Refuted;
                } else if row.saw_spelling(slots) {
                    additional.push(id);
                    if answer == SiteAnswer::Confirmed {
                        answer = SiteAnswer::Unobserved;
                    }
                }
            }
        }
        self.answers.push(answer);
        if answer != SiteAnswer::Confirmed {
            for reader in readers.keys().copied().chain(additional) {
                self.rejected_by_reader.entry(reader).or_default().push((physical, answer));
            }
        }
    }

    fn bind_slots(
        &mut self,
        ordinary: Option<&OrdinarySlots>,
        file: usize,
        overlay: &OverlayRun,
        readers: &BTreeMap<Digest, CandidateReading>,
    ) -> bool {
        if !readers.values().all(|reading| match reading {
            CandidateReading::Answer(_) => true,
            CandidateReading::Slot(index) => {
                ordinary.is_some_and(|s| s.indices.contains_key(index))
            }
        }) {
            return false;
        }
        let Some(slots) = ordinary else { return true };
        if slots.lo >= slots.hi
            || slots.hi > overlay.overlay.files[file].post.size
            || slots.indices.is_empty()
            || !slots.indices.keys().all(|&index| {
                !self.claimed_slots.contains(&index)
                    && overlay.overlay.spellings.get(index).is_some_and(|spelling| {
                        spelling.file == file as u64
                            && spelling.lo == slots.lo
                            && spelling.hi == slots.hi
                    })
            })
        {
            return false;
        }
        self.claimed_slots.extend(slots.indices.keys().copied());
        self.candidate_only.extend(
            slots
                .indices
                .iter()
                .filter_map(|(&index, usage)| (*usage == SlotUse::CandidateOnly).then_some(index)),
        );
        true
    }
}

fn can_scope(state: State) -> bool {
    matches!(state, State::Verified | State::Mismatch | State::Unchanged | State::NotParsed)
}

fn site_answer(
    file: usize,
    slots: Option<&OrdinarySlots>,
    readers: &BTreeMap<Digest, CandidateReading>,
    observers: &BTreeMap<Digest, &ObserverRow>,
    attributed_parse_errors: &mut AttributedErrors,
) -> SiteAnswer {
    let mut confirmed = !readers.is_empty();
    let mut diagnosed = false;
    let mut other_missing = false;
    let mut refuted = false;
    for (id, reading) in readers {
        let row = observers[id];
        diagnosed |= row.state == State::NotParsed;
        if slots.is_some_and(|slots| attributed_parse_errors.match_points(row, file, slots)) {
            refuted = true;
            confirmed = false;
            continue;
        }
        let answer = match *reading {
            CandidateReading::Answer(answer) => answer,
            CandidateReading::Slot(index) => row.spelling_answer(index),
        };
        let read_file = row.post_files.contains(&file);
        let parsed = matches!(row.state, State::Verified | State::Mismatch);
        if answer == SiteAnswer::Refuted && read_file && (parsed || row.state == State::NotParsed) {
            refuted = true;
            if row.state == State::NotParsed {
                attributed_parse_errors.direct.insert(*id);
            }
        }
        let received = answer == SiteAnswer::Confirmed && parsed && read_file;
        confirmed &= received;
        other_missing |= !received
            && (row.state != State::NotParsed
                || matches!(reading, CandidateReading::Answer(SiteAnswer::Unobserved)));
    }
    if refuted {
        SiteAnswer::Refuted
    } else if confirmed {
        SiteAnswer::Confirmed
    } else if diagnosed && !other_missing {
        SiteAnswer::Blinded
    } else {
        SiteAnswer::Unobserved
    }
}

fn provisional_tier(state: State, reasons: &mut BTreeSet<MigrationReason>) -> MigrationTier {
    let reason = match state {
        State::Verified => return MigrationTier::Verified,
        State::Unchanged => return MigrationTier::Unchanged,
        State::NotParsed => MigrationReason::NotParsed,
        State::Mismatch => MigrationReason::Mismatch,
        State::Unverifiable | State::NeverParsed | State::Failed => MigrationReason::Coverage,
    };
    reasons.insert(reason);
    MigrationTier::Unverified
}
