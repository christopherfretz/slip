//! D-1 migration verdicts over an existing verify report (§10.2 and §10.5).

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

mod differing;
mod readers;

use slip_model::json::Value;
use slip_model::overlay::Overlay;
use slip_model::spellings::Spellings;
use slip_model::{DiagnosticPoint, Digest, FileRef, MigrationDiagnostic, Shard, Status};

use differing::CompiledHere;
pub use differing::{JudgedRow, RowClass, Undecided};
pub use readers::{CandidateReaders, ReaderLists};

use super::acceptance::{ObserverAcceptance, Reason, Tier};
use super::{OverlayRun, Report, RunVerdict, State, bytes, digest, kind_index, kind_name, obj, uv};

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
    /// A frozen reader with no changed inputs. Check that its scoped
    /// post-parse is still at base, even when another reader has a trial.
    BaseInputs,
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
    /// The obligations of a reader beside that of its [`CandidateReading::Slot`]: it reads
    /// the place more than once, and its readings named different entities (WP-1132).
    pub also: BTreeSet<(Digest, usize)>,
}

impl OrdinarySlots {
    /// Every obligation of a reader, whose reading is the slot `index`.
    pub fn of(&self, reader: Digest, index: usize) -> impl Iterator<Item = usize> + '_ {
        let also = self.also.range((reader, usize::MIN)..=(reader, usize::MAX));
        std::iter::once(index).chain(also.map(|&(_, index)| index))
    }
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
    pub readers: Option<CandidateReaders>,
}

/// Rebuild the final overlay's role-scoped ordinary obligations. The caller
/// still has to supply the exact tested image and every required reader.
pub fn final_sites(overlay: &Overlay) -> Option<Vec<CandidateSite>> {
    let mut by_site = BTreeMap::new();
    let mut lists = ReaderLists::default();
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
                OrdinarySlots {
                    lo: spelling.lo,
                    hi: spelling.hi,
                    indices: BTreeMap::new(),
                    also: BTreeSet::new(),
                },
                BTreeMap::new(),
            )
        });
        if (slots.lo, slots.hi) != (spelling.lo, spelling.hi) {
            return None;
        }
        // A reader that reads the place more than once has a row for each entity.
        match readers.entry(role.observer) {
            Entry::Vacant(first) => _ = first.insert(CandidateReading::Slot(index)),
            Entry::Occupied(_) => _ = slots.also.insert((role.observer, index)),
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
            .map(|(location, (ordinary, readers))| {
                let mut readers: CandidateReaders = readers.into_iter().collect();
                readers.share(&mut lists);
                CandidateSite { location, ordinary: Some(ordinary), readers: Some(readers) }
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
    ComparisonIncomplete,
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
            Self::ComparisonIncomplete => "comparison_incomplete",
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
    /// The readers of a site share its place.
    pub sites: BTreeSet<Arc<PhysicalSite>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationReport {
    /// The original strict run verdict with any D-1 site/coverage failures.
    pub verdict: RunVerdict,
    pub run_wide_failure: bool,
    /// Failed unconditional obligations, indexed in the judged overlay.
    /// A candidate-only slot is judged solely through its scoped readers.
    pub failed_spellings: BTreeSet<usize>,
    /// One row per selected observer, in plan order.
    pub observers: Vec<MigrationVerdict>,
    /// One result per candidate site, parallel to [`JudgeInput::sites`].
    pub sites: Vec<SiteAnswer>,
    /// By site that has one: the readers of the place that were not asked,
    /// because no edit reaches them.
    pub base_readers: BTreeMap<PhysicalSite, BTreeSet<Digest>>,
    /// Readers with a determinate rejection that has no exact site association.
    pub unattributed: BTreeSet<Digest>,
    /// An edited ambiguity candidate with all competing declarations unchanged.
    pub ambiguity_candidates: BTreeSet<(usize, u64)>,
    /// Selected readers with a successfully parsed, scoped post-image.
    pub parsed_readers: BTreeSet<Digest>,
    /// Overlay files observed in a reader that did not parse.
    pub unparsed_files: BTreeSet<Vec<u8>>,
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
    /// Its job compared the two images: also an `unchanged` reader that had
    /// a job (Rule U, §5.5), whose sections are folded like the others'.
    compared: bool,
    /// No edit reaches it: `Report::edit_reaches` over its pre shard, false
    /// for an observer given without one.
    no_edit: bool,
    post_scope_known: bool,
    /// Section 52 is independent of the section 44 finding.
    pending_sites: Option<Digest>,
    /// Indices of overlay files read with the bound post-image content.
    post_files: BTreeSet<usize>,
    /// The ordinary section already accepted by `Report::read_sections`.
    spellings: Option<Spellings>,
    diagnostics: Option<PhysicalErrors>,
}

/// The overlay files among the inputs of an image parse, and whether each was
/// read with the bytes of the image.
fn post_scope(overlay: &Overlay, inputs: &[FileRef]) -> (BTreeSet<usize>, bool) {
    let (mut read, mut known) = (BTreeSet::new(), true);
    for input in inputs {
        if let Ok(i) = overlay.files.binary_search_by(|f| f.path.cmp(&input.path)) {
            let post = &overlay.files[i].post;
            if (post.size, post.content) == (input.size, input.content) {
                read.insert(i);
            } else {
                known = false;
            }
        }
    }
    (read, known)
}

fn all_unchanged(overlay: &Overlay, files: &BTreeSet<usize>) -> bool {
    files.iter().all(|&i| overlay.files[i].pre == overlay.files[i].post)
}

/// The obligations of `overlay` that are not asked of `observer`, whose image
/// parse read `inputs` and which no edit reaches (`spec/verify.md` §10.2,
/// WP-798): the places that a migration asks of named readers only, and not
/// of this one. No obligation if a file that the image parse read is changed.
pub(super) fn not_asked<'a>(
    overlay: &'a Overlay,
    observer: &'a Digest,
    inputs: Option<&[FileRef]>,
) -> Option<impl Fn(usize) -> bool + use<'a>> {
    let (read, known) = post_scope(overlay, inputs?);
    (known && all_unchanged(overlay, &read)).then_some(move |index| {
        let index = index as u64;
        let from = overlay.spelling_roles.partition_point(|role| role.spelling < index);
        let mut roles =
            overlay.spelling_roles[from..].iter().take_while(|r| r.spelling == index).peekable();
        roles.peek().is_some() && roles.all(|r| r.candidate_only && r.observer != *observer)
    })
}

impl ObserverRow {
    fn at_base(&self, overlay: &OverlayRun) -> bool {
        self.no_edit
            && self.post_scope_known
            && matches!(self.state, State::Verified | State::Mismatch | State::Unchanged)
            && all_unchanged(&overlay.overlay, &self.post_files)
    }

    pub(super) fn new(
        id: Digest,
        state: State,
        overlay: Option<&OverlayRun>,
        post: Option<&Shard>,
        no_edit: bool,
    ) -> Self {
        let mut post_files = BTreeSet::new();
        let mut post_scope_known = state == State::Unchanged;
        if let (Some(overlay), Some(inputs)) = (overlay, post.and_then(|s| s.inputs.as_deref())) {
            (post_files, post_scope_known) = post_scope(&overlay.overlay, inputs);
        }
        let compared = matches!(state, State::Verified | State::Mismatch)
            || (state == State::Unchanged && post.is_some());
        let spellings = if compared { post.and_then(|s| s.spellings.clone()) } else { None };
        let pending_sites = post.and_then(|s| s.pending_sites);
        Self {
            id,
            state,
            compared,
            no_edit,
            post_scope_known,
            post_files,
            spellings,
            diagnostics: None,
            pending_sites,
        }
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

    fn refuted_spellings<'a>(
        &'a self,
        slots: &'a [slip_model::overlay::Obligation],
    ) -> impl Iterator<Item = (usize, u64)> + 'a {
        self.spellings.iter().flat_map(|s| &s.failed).filter_map(|failure| {
            if self.state != State::Mismatch || failure.found.is_none() {
                return None;
            }
            let slot = slots.get(failure.index as usize)?;
            self.post_files.contains(&(slot.file as usize)).then_some((slot.file as usize, slot.lo))
        })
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
    ambiguity_candidates: BTreeSet<(usize, u64)>,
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

/// One listed `side_effect_unplaced` finding of a rejected reader (WP-631):
/// what the finding is about, and its cause.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Unplaced {
    pub name: String,
    pub cause: String,
}

/// The publication gate's reading of a report (WP-250).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DefiniteRejections {
    /// Readers whose post-image did not parse, or with a definite finding
    /// (`super::Definite`, WP-609) other than a dropped nomination Kiln
    /// clears. A side effect nothing places is one (WP-631). An
    /// indeterminate finding is evidence, not a rejection, unless its
    /// recorded part differs.
    pub rejected: BTreeSet<Digest>,
    /// Readers whose only definite findings are dropped nominations Kiln
    /// clears (WP-255): a directive whose post-image reading names a part of
    /// its namespace (its removed and added keys, paired by scope and
    /// nominee) and whose post-image directives have no witness reaching a
    /// moved declaration, by Kiln's exact answer
    /// (`verify.findings.nominations_clear`). Not verified, and not
    /// rejected: WP-361's directive kept without its pair. A directive whose
    /// nominee changed, a namespace alias, a directive with witnesses or one
    /// Kiln cannot answer exactly is rejected (`revisit7/s2`..`s9`).
    pub nomination_only: BTreeSet<Digest>,
}

/// The cause of an indeterminate finding whose shard names none.
pub(super) const NO_CAUSE: &str = "not recorded";

/// The name of an indeterminate finding whose recorded part differs, or that
/// is an emitted definition of one image. It is not a `changed` one: what
/// changed is not named.
pub const RECORDED_PART_DIFFERS: &str = "recorded_part_differs";

/// What a report says of a reader that verify did not accept (WP-609).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReaderFindings {
    /// Its findings by kind, listed or not, and of the indeterminate ones
    /// those under [`RECORDED_PART_DIFFERS`]; no name without one.
    pub kinds: BTreeMap<&'static str, u64>,
    /// Its listed findings that have a cause, by cause.
    pub causes: BTreeMap<String, u64>,
}

impl Report {
    /// The findings of each reader that is not accepted by itself.
    pub fn migration_reader_findings(&self) -> BTreeMap<Digest, ReaderFindings> {
        self.not_verified
            .values()
            .map(|entry| {
                let kinds = super::BY_KIND
                    .iter()
                    .map(|&(kind, _)| (kind_name(kind), entry.kinds[kind_index(kind)]))
                    .chain([(RECORDED_PART_DIFFERS, entry.recorded)])
                    .filter(|&(_, n)| n > 0)
                    .collect();
                (entry.observer, ReaderFindings { kinds, causes: entry.causes.clone() })
            })
            .collect()
    }

    /// The readers that verify does not accept only for rows that say what a
    /// template could find, each with these rows (WP-794, WP-799): undecided
    /// ones that are equal in both images, and, in a shard with section 56,
    /// ones that differ, with their class.
    ///
    /// They are NOT accepted: here, and in [`Report::acceptance`], which every
    /// other consumer reads. Only a comparison of what the compiler emits for
    /// the reader may accept one. A reason that bars the run and not the
    /// reader (stale, spelling, ownership) is left to the gates, as it is for
    /// an accepted reader.
    pub fn migration_undecided(&self) -> BTreeMap<Digest, Undecided> {
        if self.pattern_premise && !self.closed_world_complete() {
            return BTreeMap::new();
        }
        let acceptance = self.acceptance();
        let refused = acceptance.observers.iter().filter(|o| o.tier == Tier::NotAccepted);
        let compiled = CompiledHere::of(self.not_verified.values().map(|e| &e.differing_rows[..]));
        let rows = refused.filter_map(|o| {
            let entry = self.not_verified.get(&o.position)?;
            let alone = o.reasons.iter().all(|reason| {
                matches!(
                    reason,
                    Reason::Finding { .. }
                        | Reason::TierRule { .. }
                        | Reason::StringsChanged { .. }
                        | Reason::Stale { .. }
                        | Reason::Spelling { .. }
                        | Reason::OwnershipPending
                )
            });
            let mismatch = entry.state == State::Mismatch && entry.independent.is_none();
            // A recorded part that differs belongs to a row that differs.
            let equal = entry.recorded == 0 && entry.equal_undecided > 0;
            let differing = &entry.differing_rows;
            (mismatch && alone && (equal || !differing.is_empty())).then(|| {
                let differing = differing.iter().map(|row| compiled.judge(row)).collect();
                (o.observer, Undecided { equal: entry.equal_undecided, differing })
            })
        });
        rows.collect()
    }

    /// The readers that verify refuses for the findings of their shards alone, so
    /// that who looks at each of these looks at all that speaks against them
    /// (WP-952). Not one of which a row may not show (rules `r5` and `inputs`),
    /// nor one with a changed string or a pattern that no finding has. As for
    /// [`Report::migration_undecided`], what bars the run is left to the gates.
    pub fn migration_refused_by_rows(&self) -> BTreeSet<Digest> {
        if self.pattern_premise && !self.closed_world_complete() {
            return BTreeSet::new();
        }
        let shown = |reason: &Reason| match reason {
            Reason::TierRule { rule } => !matches!(rule.as_str(), "r5" | "inputs"),
            Reason::Finding { .. }
            | Reason::Consequence { .. }
            | Reason::Stale { .. }
            | Reason::Spelling { .. }
            | Reason::OwnershipPending => true,
            _ => false,
        };
        let acceptance = self.acceptance();
        let refused = acceptance.observers.iter().filter(|o| {
            let entry = self.not_verified.get(&o.position);
            o.tier == Tier::NotAccepted
                && o.reasons.iter().all(shown)
                && entry.is_some_and(|e| e.state == State::Mismatch && e.independent.is_none())
        });
        refused.map(|o| o.observer).collect()
    }

    /// The readers that an edit reaches and in which a row is undecided,
    /// accepted by outcome or not.
    pub fn migration_with_undecided_rows(&self) -> BTreeSet<Digest> {
        let base = self.migration_base_readers();
        let kinds = [super::FindingKind::Indeterminate, super::FindingKind::DerivedIndeterminate];
        let open = self.not_verified.values().filter(|entry| {
            entry.state == State::Mismatch && kinds.iter().any(|&k| entry.kinds[kind_index(k)] > 0)
        });
        open.map(|entry| entry.observer).filter(|reader| !base.contains(reader)).collect()
    }

    /// Definite rejections, outside the outcome tier (WP-250).
    pub fn migration_definite_rejections(&self) -> DefiniteRejections {
        let outcome = self.outcome_observers();
        let mut out = DefiniteRejections::default();
        for (position, entry) in &self.not_verified {
            if outcome.contains_key(position) {
                continue;
            }
            match entry.independent.as_ref().map_or(entry.state, |(state, _)| *state) {
                State::NotParsed => {
                    out.rejected.insert(entry.observer);
                }
                State::Mismatch if entry.definite > entry.nominations_clear => {
                    out.rejected.insert(entry.observer);
                }
                State::Mismatch if entry.definite > 0 => {
                    out.nomination_only.insert(entry.observer);
                }
                _ => {}
            }
        }
        out
    }

    /// Readers that no edit reaches (§5.5): `edit_reaches`, which Rule U asks
    /// too, has no reason over the original inputs, and the scoped post-parse
    /// saw no changed overlay input. An observer given without its pre shard
    /// is not one.
    pub fn migration_base_readers(&self) -> BTreeSet<Digest> {
        let Some(overlay) = &self.overlay else { return BTreeSet::new() };
        self.migration_observers
            .iter()
            .flat_map(BTreeMap::values)
            .filter(|row| row.at_base(overlay))
            .map(|row| row.id)
            .collect()
    }

    /// Actual bindings of refuted spelling slots by obligation and reader.
    /// These are the scoped answers used by the migration site comparison.
    pub fn migration_refuted_bindings(&self) -> BTreeMap<u64, BTreeMap<Digest, Digest>> {
        let mut bindings = BTreeMap::<_, BTreeMap<_, _>>::new();
        for row in self.migration_observers.iter().flat_map(BTreeMap::values) {
            if let Some(spellings) = &row.spellings {
                for failed in &spellings.failed {
                    if let Some(found) = failed.found {
                        bindings.entry(failed.index).or_default().insert(row.id, found);
                    }
                }
            }
        }
        bindings
    }

    /// The spelling slots that some reader refutes without an entity that it finds
    /// there (WP-1128).
    pub fn migration_refuted_without_binding(&self) -> BTreeSet<u64> {
        let rows = self.migration_observers.iter().flat_map(BTreeMap::values);
        let failed = rows.filter_map(|row| row.spellings.as_ref()).flat_map(|s| &s.failed);
        failed.filter(|failed| failed.found.is_none()).map(|failed| failed.index).collect()
    }

    /// The primary error points, as `(overlay file index, post offset)`, of
    /// each reader whose post-image did not parse, from its bound parse.
    pub fn migration_error_points(&self) -> BTreeMap<Digest, Vec<(usize, u64)>> {
        self.migration_observers
            .iter()
            .flat_map(BTreeMap::values)
            .filter(|row| row.state == State::NotParsed)
            .filter_map(|row| Some((row.id, row.diagnostics.as_ref()?.points.clone())))
            .collect()
    }

    /// Definite failed ordinary spellings in each mismatching reader's
    /// bound post-image. These are repair locations, never a reason to
    /// reject a reader. Missing coverage and an unresolved slot give none.
    pub fn migration_refuted_spellings(&self) -> BTreeMap<Digest, Vec<(usize, u64)>> {
        let mut out = BTreeMap::<Digest, Vec<(usize, u64)>>::new();
        let Some(overlay) = &self.overlay else { return out };
        for row in self.migration_observers.iter().flat_map(BTreeMap::values) {
            for point in row.refuted_spellings(&overlay.overlay.spellings) {
                out.entry(row.id).or_default().push(point);
            }
        }
        out
    }

    /// The keys of each `mismatch` reader's listed definite findings, by
    /// reader (WP-264): the units its rejection names when its post-image
    /// parsed.
    pub fn migration_finding_keys(&self) -> BTreeMap<Digest, BTreeSet<Digest>> {
        self.migration_findings.clone()
    }

    /// By reader: its listed `side_effect_unplaced` findings (WP-631). A
    /// reader without one has no entry.
    pub fn migration_unplaced(&self) -> BTreeMap<Digest, BTreeSet<Unplaced>> {
        self.migration_unplaced.clone()
    }

    /// Collect the validated states needed for D-1, before adding observers.
    ///
    /// # Panics
    ///
    /// If called after adding an observer.
    pub fn enable_migration_verdicts(&mut self) {
        assert!(self.selected == 0, "D-1 verdicts must be enabled before adding observers");
        self.migration_observers.get_or_insert_with(BTreeMap::new);
    }

    /// Preserve the definite findings with both physical locations for each
    /// reader. Used by the site ladders before adding any observers.
    pub fn enable_ladder_findings(&mut self) {
        self.enable_migration_verdicts();
        self.ladder_findings.get_or_insert_with(BTreeMap::new);
    }

    /// Listed definite findings of a mismatching reader. The caller must
    /// still apply the ordinary by-outcome and publication rules.
    pub fn ladder_findings(&self, reader: &Digest) -> &[slip_model::verdict::Finding] {
        self.ladder_findings.as_ref().and_then(|m| m.get(reader)).map_or(&[], Vec::as_slice)
    }

    /// The reason of the verdict of a reader that is `unverifiable` by its own job.
    pub fn unverifiable_reason(&self, reader: &Digest) -> Option<&str> {
        let entry = self.not_verified.values().find(|entry| entry.observer == *reader)?;
        let own = entry.state == State::Unverifiable && entry.independent.is_none();
        (own && !entry.message.is_empty()).then_some(entry.message.as_str())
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
            .map(|&primary| MigrationDiagnostic { primary, candidates: Vec::new() })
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
        let mut ambiguity_candidates = BTreeSet::new();
        for diagnostic in diagnostics {
            let primary = bound(diagnostic.primary);
            match primary {
                Some(
                    DiagnosticImagePoint::Edited(file, offset)
                    | DiagnosticImagePoint::Kept(file, offset),
                ) => {
                    points.push((file, offset));
                }
                _ => continue,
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
            row.diagnostics =
                Some(PhysicalErrors { total: shard.outcome.errors, points, ambiguity_candidates });
        }
    }

    /// Interpret the exact comparison held by this report. When a requested
    /// closed-world comparison loses its premise, run this on an independent
    /// comparison without the premise (§1.1) of the same parsed image to obtain local tiers.
    /// This report cannot on its own issue those tiers from closed-world rows.
    pub fn migration_verdicts(&self, input: JudgeInput<'_>) -> Option<MigrationReport> {
        self.migration_verdicts_with_carry(input, &BTreeSet::new())
    }

    /// Compared observers in plan order, including those with no remaining
    /// skipped groups. Failed parses cannot witness the loss of an opener.
    /// An applied group need not also have a section 44 finding.
    pub fn migration_pending_sites(&self) -> impl Iterator<Item = (Digest, Option<Digest>)> + '_ {
        self.migration_observers.iter().flat_map(BTreeMap::values).filter_map(|row| {
            matches!(row.state, State::Verified | State::Mismatch | State::Unchanged)
                .then_some((row.id, row.pending_sites))
        })
    }

    /// Project a migration comparison after matching complete skipped groups
    /// to their survey. Only observers newly deferred by this image whose
    /// groups all match may be in `restored`. A merge, missing evidence or
    /// any other independent reason still determines the migration tier.
    pub fn migration_verdicts_with_carry(
        &self,
        input: JudgeInput<'_>,
        restored: &BTreeSet<Digest>,
    ) -> Option<MigrationReport> {
        self.verdicts_of(input, restored, false)
    }

    /// The same for an image of which some readers have no verdict: the places, the
    /// spellings and the ambiguity candidates are answered by the readers that have one,
    /// as if the others were not selected (`spec/landed/migrate/WP-1072.md`). Every
    /// reader keeps the reason `coverage`, so such an image is never published. An
    /// answer `Confirmed` is that of the readers with a verdict alone.
    pub fn migration_verdicts_heard(
        &self,
        input: JudgeInput<'_>,
        restored: &BTreeSet<Digest>,
    ) -> Option<MigrationReport> {
        self.verdicts_of(input, restored, true)
    }

    /// How many readers the report is of.
    pub fn migration_selected(&self) -> usize {
        self.observers.len()
    }

    /// The overlay files that the image parse of a reader without a verdict read, by
    /// reader. None if it is not known which ones it read.
    pub fn migration_unheard(&self) -> BTreeMap<Digest, Option<BTreeSet<Vec<u8>>>> {
        let overlay = self.overlay.as_deref();
        let rows = self.migration_observers.iter().flat_map(BTreeMap::values);
        rows.filter(|row| !can_scope(row.state))
            .map(|row| {
                let known = overlay.filter(|_| row.post_scope_known);
                let read = known.map(|o| {
                    row.post_files.iter().map(|&i| o.overlay.files[i].path.clone()).collect()
                });
                (row.id, read)
            })
            .collect()
    }

    fn verdicts_of(
        &self,
        input: JudgeInput<'_>,
        restored: &BTreeSet<Digest>,
        heard_alone: bool,
    ) -> Option<MigrationReport> {
        let entries = self.migration_observers.as_ref()?;
        let readers: BTreeMap<_, _> = entries.values().map(|entry| (entry.id, entry)).collect();
        let overlay = self.overlay.as_deref().filter(|o| {
            o.id == input.overlay
                && self.header.plan == input.plan
                && self.header.declared == input.declared
                && self.header.round == input.round
        });
        let mut global = self.migration_global_reasons(overlay, &readers);
        let heard = (heard_alone && self.selected == self.header.plan_observers)
            .then(|| with_a_verdict(&readers));
        let site_overlay =
            overlay.filter(|_| heard.is_some() || !global.contains(&MigrationReason::Coverage));
        let asked: Vec<CandidateSite>;
        let (asked, answering) = match &heard {
            Some(heard) => {
                asked = asked_of(input.sites, heard, &readers);
                (&asked[..], heard)
            }
            None => (input.sites, &readers),
        };
        let sites = CheckedSites::check(asked, site_overlay, answering);
        if sites.unknown_scope {
            global.insert(MigrationReason::Coverage);
        }
        let failed_spellings = self.failed_spelling_indices(&sites.candidate_only);
        let file_of = |&i: &usize| Some(overlay?.overlay.obligation(i)?.file() as usize);
        let spelling_files: Option<BTreeSet<_>> = failed_spellings.iter().map(file_of).collect();
        let spelling_files = spelling_files.unwrap_or_else(|| {
            global.insert(MigrationReason::Spelling);
            BTreeSet::new()
        });
        let closed_world_lost = self.pattern_premise && !self.closed_world_complete();
        let run_wide_failure = closed_world_lost
            || !global.is_empty()
            || !spelling_files.is_empty()
            || sites.answers.iter().any(|a| *a != SiteAnswer::Confirmed);
        let verdict = self.verdict_with_gate(run_wide_failure);
        // The comparison's tiers are the run's one acceptance result
        // (`spec/verify.md` §7.4, WP-284); this report projects them and
        // adds the migration's own reasons.
        let acceptance = self.acceptance();
        let tiers: BTreeMap<u64, &ObserverAcceptance> =
            acceptance.observers.iter().map(|o| (o.position, o)).collect();
        let stale_observers: BTreeSet<_> = self.stale.keys().map(|&(_, pos)| pos).collect();
        let observers = entries
            .iter()
            .map(|(&position, row)| {
                let (observer, state) = (row.id, row.state);
                let mut reasons = global.clone();
                let mut rejected_sites = BTreeSet::new();
                if !spelling_files.is_empty()
                    && (!row.post_scope_known || !row.post_files.is_disjoint(&spelling_files))
                {
                    reasons.insert(MigrationReason::Spelling);
                }
                if self.has_residue(&observer) {
                    reasons.insert(MigrationReason::Residue);
                }
                if stale_observers.contains(&position) {
                    reasons.insert(MigrationReason::Stale);
                }
                if self.pending_blocks_at(position, observer, restored) {
                    reasons.insert(MigrationReason::Ownership);
                }
                for (site, answer) in sites.rejected_by_reader.get(&observer).into_iter().flatten()
                {
                    reasons.insert(site_reason(*answer));
                    rejected_sites.insert(Arc::clone(site));
                }
                if closed_world_lost && matches!(state, State::Verified | State::Mismatch) {
                    reasons.insert(MigrationReason::ComparisonIncomplete);
                }
                let accepted = tiers.get(&position);
                let tier = if accepted.is_some_and(|a| a.tier == Tier::ByOutcome) {
                    MigrationTier::VerifiedByOutcome
                } else {
                    if accepted.is_some_and(|a| {
                        a.reasons.iter().any(|r| matches!(r, Reason::PatternResidue { .. }))
                    }) {
                        reasons.insert(MigrationReason::PatternResidue);
                    }
                    provisional_tier(state, &mut reasons)
                };
                let tier = if reasons.is_empty() { tier } else { MigrationTier::Unverified };
                MigrationVerdict { observer, tier, reasons, sites: rejected_sites }
            })
            .collect();
        let (parsed_readers, unparsed_files) = parse_coverage(overlay, &readers);
        let ambiguity_candidates = ambiguity_candidates_of(site_overlay.map(|_| &readers));
        Some(MigrationReport {
            verdict,
            run_wide_failure,
            failed_spellings,
            observers,
            sites: sites.answers,
            base_readers: sites.base_readers,
            unattributed: self.unattributed_rejections(&readers, &sites.attributed_parse_errors),
            ambiguity_candidates,
            parsed_readers,
            unparsed_files,
        })
    }

    // §9.3 (WP-290): only under a namespace rule. WP-553 excludes
    // exactly those readers whose original tier was restored.
    fn pending_blocks_at(
        &self,
        position: u64,
        observer: Digest,
        restored: &BTreeSet<Digest>,
    ) -> bool {
        self.pending_blocks
            && self.ownership_pending.contains_key(&position)
            && !restored.contains(&observer)
    }

    fn failed_spelling_indices(&self, candidate_only: &BTreeSet<usize>) -> BTreeSet<usize> {
        self.spellings()
            .iter()
            .enumerate()
            .filter(|(i, o)| !o.passed() && !candidate_only.contains(i))
            .map(|(i, _)| i)
            .collect()
    }

    /// Readers without a usable verdict, and whether both folds covered the
    /// whole selection. A diagnosed post-image is a definite rejection. It
    /// can be repaired, but the image itself has no complete comparison.
    pub fn migration_coverage(&self) -> (BTreeSet<Digest>, bool) {
        // The two sections are required together on a ruled shard. Only
        // readers whose job compared contribute to either fold. Check
        // each total against that population, even when both totals are zero.
        let mut missing: BTreeSet<_> = self.observers.iter().copied().collect();
        let mut compared = 0;
        for row in self.migration_observers.iter().flat_map(BTreeMap::values) {
            if row.compared {
                compared += 1;
            } else if row.state != State::NotParsed {
                continue;
            }
            missing.remove(&row.id);
        }
        if self.has_rules()
            && (self.rule_use_folded != compared
                || self.ownership.as_ref().is_none_or(|o| o.folded_observers != compared))
        {
            // A discrepancy cannot safely be attributed to just one reader.
            return (self.observers.iter().copied().collect(), false);
        }
        (missing, compared == self.selected)
    }

    /// A pending opener cannot account for absent ownership lists.
    pub fn migration_ownership_incomplete(&self) -> bool {
        self.has_rules()
            && self.ownership.as_ref().is_none_or(|o| o.folded_observers != self.rule_use_folded)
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
        if self.migration_ownership_incomplete()
            || (self.has_rules() && self.ownership.as_ref().is_some_and(|o| o.issue_count() > 0))
        {
            global.insert(MigrationReason::Ownership);
        }
        global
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

fn parse_coverage(
    overlay: Option<&OverlayRun>,
    readers: &BTreeMap<Digest, &ObserverRow>,
) -> (BTreeSet<Digest>, BTreeSet<Vec<u8>>) {
    let Some(overlay) = overlay else { return (BTreeSet::new(), BTreeSet::new()) };
    let (mut parsed, mut unparsed_files) = (BTreeSet::new(), BTreeSet::new());
    for row in readers.values() {
        if row.post_scope_known && row.compared {
            parsed.insert(row.id);
        } else {
            unparsed_files.extend(
                row.post_files.iter().map(|&index| overlay.overlay.files[index].path.clone()),
            );
        }
    }
    (parsed, unparsed_files)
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
    rejected_by_reader: BTreeMap<Digest, Vec<(Arc<PhysicalSite>, SiteAnswer)>>,
    attributed_parse_errors: AttributedErrors,
    answers: Vec<SiteAnswer>,
    base_readers: BTreeMap<PhysicalSite, BTreeSet<Digest>>,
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
            overlay,
            file,
            physical_slots,
            site.ordinary.as_ref(),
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
                    if row.at_base(overlay) {
                        // WP-798: it reads the base program, where every
                        // name means what it meant.
                        self.base_readers.entry(physical.clone()).or_default().insert(id);
                        continue;
                    }
                    additional.push(id);
                    if answer == SiteAnswer::Confirmed {
                        answer = SiteAnswer::Unobserved;
                    }
                }
            }
        }
        self.answers.push(answer);
        if answer != SiteAnswer::Confirmed {
            let place = Arc::new(physical.clone());
            for reader in readers.keys().copied().chain(additional) {
                let rejected = self.rejected_by_reader.entry(reader).or_default();
                rejected.push((Arc::clone(&place), answer));
            }
        }
    }

    fn bind_slots(
        &mut self,
        ordinary: Option<&OrdinarySlots>,
        file: usize,
        overlay: &OverlayRun,
        readers: &CandidateReaders,
    ) -> bool {
        if !readers.values().all(|reading| match reading {
            CandidateReading::Answer(_) | CandidateReading::BaseInputs => true,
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
            || !slots.also.iter().all(|(_, index)| slots.indices.contains_key(index))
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

/// Those of the readers that have a verdict.
fn with_a_verdict<'r>(
    readers: &BTreeMap<Digest, &'r ObserverRow>,
) -> BTreeMap<Digest, &'r ObserverRow> {
    readers.iter().filter(|(_, row)| can_scope(row.state)).map(|(&id, &row)| (id, row)).collect()
}

fn site_reason(answer: SiteAnswer) -> MigrationReason {
    match answer {
        SiteAnswer::Refuted => MigrationReason::SiteRefuted,
        SiteAnswer::Blinded => MigrationReason::SiteBlinded,
        SiteAnswer::Unobserved => MigrationReason::SiteUnobserved,
        SiteAnswer::Confirmed => unreachable!("only rejected sites are listed"),
    }
}

fn ambiguity_candidates_of(
    readers: Option<&BTreeMap<Digest, &ObserverRow>>,
) -> BTreeSet<(usize, u64)> {
    let rows = readers.into_iter().flat_map(BTreeMap::values);
    rows.filter_map(|row| row.diagnostics.as_ref())
        .flat_map(|errors| errors.ambiguity_candidates.iter().copied())
        .collect()
}

/// The sites with those of their readers that have a verdict. A reader that was not
/// selected stays, and the site is of no known scope as before.
fn asked_of(
    sites: &[CandidateSite],
    heard: &BTreeMap<Digest, &ObserverRow>,
    selected: &BTreeMap<Digest, &ObserverRow>,
) -> Vec<CandidateSite> {
    let mut lists = ReaderLists::default();
    let answers = |id: &Digest| heard.contains_key(id) || !selected.contains_key(id);
    let of = |site: &CandidateSite| {
        let readers = site.readers.as_ref().map(|readers| {
            if readers.keys().all(answers) {
                return readers.clone();
            }
            let left = readers.iter().filter(|(id, _)| answers(id));
            let mut left: CandidateReaders = left.map(|(&id, &says)| (id, says)).collect();
            left.share(&mut lists);
            left
        });
        CandidateSite { location: site.location.clone(), ordinary: site.ordinary.clone(), readers }
    };
    sites.iter().map(of).collect()
}

fn can_scope(state: State) -> bool {
    matches!(state, State::Verified | State::Mismatch | State::Unchanged | State::NotParsed)
}

/// What the readings of one reader say of a place together: one that refutes it does so for
/// all, and one without a record leaves it open (WP-1132).
fn every(answers: impl Iterator<Item = SiteAnswer>) -> SiteAnswer {
    answers.fold(SiteAnswer::Confirmed, |all, one| match (all, one) {
        (SiteAnswer::Refuted, _) | (_, SiteAnswer::Refuted) => SiteAnswer::Refuted,
        (SiteAnswer::Confirmed, one) => one,
        (all, _) => all,
    })
}

fn site_answer(
    overlay: &OverlayRun,
    file: usize,
    slots: Option<&OrdinarySlots>,
    ordinary: Option<&OrdinarySlots>,
    readers: &CandidateReaders,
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
            CandidateReading::BaseInputs if row.at_base(overlay) => SiteAnswer::Confirmed,
            CandidateReading::BaseInputs => SiteAnswer::Unobserved,
            CandidateReading::Slot(index) => match ordinary {
                Some(all) => every(all.of(*id, index).map(|index| row.spelling_answer(index))),
                None => SiteAnswer::Unobserved,
            },
        };
        let read_file = row.post_files.contains(&file);
        let parsed = row.compared;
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

#[cfg(test)]
mod repair_tests {
    use super::*;
    use slip_model::overlay::Obligation;
    use slip_model::spellings::Failed;

    #[test]
    fn wp474_refuted_spellings_require_a_bound_answer() {
        let key = Digest([1; 32]);
        let other = Digest([2; 32]);
        let slots = [Obligation { file: 3, lo: 42, hi: 44, key }];
        let mut row = ObserverRow::new(key, State::Mismatch, None, None, false);
        row.post_files.insert(3);
        let points = |row: &ObserverRow| row.refuted_spellings(&slots).collect::<Vec<_>>();
        assert!(points(&row).is_empty());
        row.spellings = Some(Spellings {
            seen: 1,
            held: vec![],
            incomplete: vec![],
            failed: vec![Failed { index: 0, name: String::new(), found: None }],
        });
        assert!(points(&row).is_empty());
        row.spellings.as_mut().unwrap().failed[0].found = Some(other);
        assert_eq!(points(&row), [(3, 42)]);
        row.state = State::Verified;
        assert!(points(&row).is_empty());
        row.state = State::Mismatch;
        row.post_files.clear();
        assert!(points(&row).is_empty());
    }
}
