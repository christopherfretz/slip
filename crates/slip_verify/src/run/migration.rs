//! D-1 migration verdicts over an existing verify report (§10.2 and §10.5).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::json::Value;
use slip_model::spellings::Spellings;
use slip_model::{Digest, Shard};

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationReport {
    /// The original strict run verdict with any D-1 site/coverage failures.
    pub verdict: RunVerdict,
    pub run_wide_failure: bool,
    /// One row per selected observer, in plan order.
    pub observers: Vec<MigrationVerdict>,
    /// One result per candidate site, parallel to [`JudgeInput::sites`].
    pub sites: Vec<SiteAnswer>,
}

#[derive(Clone, Debug)]
pub(super) struct ObserverRow {
    id: Digest,
    state: State,
    /// Indices of overlay files read with the bound post-image content.
    post_files: BTreeSet<usize>,
    /// The ordinary section already accepted by `Report::read_sections`.
    spellings: Option<Spellings>,
}

impl ObserverRow {
    pub(super) fn new(
        id: Digest,
        state: State,
        overlay: Option<&OverlayRun>,
        post: Option<&Shard>,
    ) -> Self {
        let mut post_files = BTreeSet::new();
        if let (Some(overlay), Some(inputs)) = (overlay, post.and_then(|s| s.inputs.as_deref())) {
            let files = &overlay.overlay.files;
            for file in inputs {
                if let Ok(i) = files.binary_search_by(|f| f.path.cmp(&file.path))
                    && files[i].post.size == file.size
                    && files[i].post.content == file.content
                {
                    post_files.insert(i);
                }
            }
        }
        let spellings = if matches!(state, State::Verified | State::Mismatch) {
            post.and_then(|s| s.spellings.clone())
        } else {
            None
        };
        Self { id, state, post_files, spellings }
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
                    obj(vec![
                        ("observer", digest(&row.observer)),
                        ("verdict", Value::Str(row.tier.name().to_owned())),
                        ("reasons", Value::Array(reasons)),
                        ("sites", Value::Array(sites)),
                    ])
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

        let site_overlay = overlay.filter(|_| !global.contains(&MigrationReason::Coverage));
        let mut sites = CheckedSites::default();
        for site in input.sites {
            sites.add(site, site_overlay, &readers);
        }
        if sites.unknown_scope {
            global.insert(MigrationReason::Coverage);
        }
        if self
            .spellings()
            .iter()
            .enumerate()
            .any(|(i, o)| !o.passed() && !sites.candidate_only.contains(&i))
        {
            global.insert(MigrationReason::Spelling);
        }

        let closed_world_lost = self.pattern_premise.requested && !self.closed_world_complete();
        let run_wide_failure = closed_world_lost
            || !global.is_empty()
            || sites.answers.iter().any(|a| *a != SiteAnswer::Confirmed);
        let verdict = self.verdict_with_gate(run_wide_failure);
        let by_outcome = self.outcome_observers();
        let stale_observers: BTreeSet<_> = self.stale.keys().map(|&(_, pos)| pos).collect();
        let observers = entries
            .iter()
            .map(|(&position, row)| {
                let (observer, state) = (row.id, row.state);
                let mut reasons = global.clone();
                let mut rejected_sites = BTreeSet::new();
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
                    reasons.insert(if answer == SiteAnswer::Refuted {
                        MigrationReason::SiteRefuted
                    } else {
                        MigrationReason::SiteUnobserved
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
            .collect();
        Some(MigrationReport { verdict, run_wide_failure, observers, sites: sites.answers })
    }
}

#[derive(Default)]
struct CheckedSites<'a> {
    locations: BTreeSet<&'a PhysicalSite>,
    claimed_slots: BTreeSet<usize>,
    candidate_only: BTreeSet<usize>,
    rejected_by_reader: BTreeMap<Digest, Vec<(&'a PhysicalSite, SiteAnswer)>>,
    answers: Vec<SiteAnswer>,
    unknown_scope: bool,
}

impl<'a> CheckedSites<'a> {
    fn add(
        &mut self,
        site: &'a CandidateSite,
        overlay: Option<&OverlayRun>,
        observers: &BTreeMap<Digest, &ObserverRow>,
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
        let answer = site_answer(file, readers, observers);
        self.answers.push(answer);
        if answer != SiteAnswer::Confirmed {
            for &reader in readers.keys() {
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
    readers: &BTreeMap<Digest, CandidateReading>,
    observers: &BTreeMap<Digest, &ObserverRow>,
) -> SiteAnswer {
    let mut confirmed = !readers.is_empty();
    for (id, reading) in readers {
        let row = observers[id];
        let answer = match *reading {
            CandidateReading::Answer(answer) => answer,
            CandidateReading::Slot(index) => row.spelling_answer(index),
        };
        let read_file = row.post_files.contains(&file);
        let parsed = matches!(row.state, State::Verified | State::Mismatch);
        if answer == SiteAnswer::Refuted && read_file && (parsed || row.state == State::NotParsed) {
            return SiteAnswer::Refuted;
        }
        confirmed &= answer == SiteAnswer::Confirmed && parsed && read_file;
    }
    if confirmed { SiteAnswer::Confirmed } else { SiteAnswer::Unobserved }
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
