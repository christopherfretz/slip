//! Namespace migration fold engine, `basis_stale` check and consulted-entry
//! invalidation (`spec/migrate.md` §4–§6, work package WP-175).
//!
//! Pure over model types: no Kiln dependency. Streams map shards one at a time,
//! counts fact-blob multiplicities, reads each distinct blob once in sorted
//! content-digest order, runs the fixed-point stay-set loop (S1, S2, S3, S6,
//! S7 plus pluggable [`FoldRule`]s), computes block dispositions (M1–M3) and
//! file-byte stayer runs, and emits the canonical content-addressed basis.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    BarrierKind, BasisFilePartRef, BasisPartLoader, BasisRoot, BlockDecision, BlockDisposition,
    BlockRefusal, BlockRefusalKind, Consulted, DefinedFact, ExistingEntry, ExistingFact,
    FACT_KIND_DEFINED, FACT_KIND_EXISTING, FACT_KIND_LOOKUP_HOLDS, FACT_KIND_MEMBERS,
    FACT_KIND_OWNERSHIP, FACT_KIND_PRIMARIES, FACT_KIND_USED_DECLARED_ONLY, FactBlob, FactRow,
    FileBasisPart, HoldClass, HoldRoute, HoldRow, LocalResident, LookupHoldsFact, MemberBarrier,
    MemberUnit, MembersFact, MigrateRule, OwnershipFact, PinsPart, Policy, PolicyEntry, PolicyKind,
    PrimariesFact, ResidentsPart, RouteKind, StayEntry, StayReason, StaySetPart, StayerRun,
    UnitRef, UnkeyedUnit, UsedDeclaredOnlyFact, consult_block_key, consult_file_ext_key,
    consult_pin_key, consult_resident_key, consult_resident_local_key, consult_root_ext_key,
    consult_stay_key, local_unit_key, normalise_signature, parse_namespace_path,
};
use slip_model::{Phase, Shard, Status};

use crate::Shards;

/// Default maximum number of iterations permitted for the stay-set fixed-point
/// loop before failing closed with [`FoldError::FixedPointLimit`].
pub const DEFAULT_MAX_FIXED_POINT_STEPS: u64 = 10_000;

// ---------------------------------------------------------------------------
// Traits for reading blobs and source files

/// Read-only store of content-addressed fact blobs (`spec/migrate.md` §2).
pub trait BlobStore: Sync {
    /// Returns the raw bytes of blob `id`, or `None` if absent.
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String>;
}

impl BlobStore for BTreeMap<Digest, Vec<u8>> {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        Ok(self.get(id).cloned())
    }
}

/// Optional access to pre-image owned file bytes, used to form M3 stayer runs
/// by the file's bytes (`09-namespace-migration.md` §5.1 M3).
pub trait FileSource: Sync {
    /// Returns the bytes of `path`, or `None` when not supplied.
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String>;
}

/// A [`FileSource`] that supplies no file bytes (synthetic tests without source text).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoFiles;

impl FileSource for NoFiles {
    fn read_file(&self, _path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }
}

impl FileSource for BTreeMap<Vec<u8>, Vec<u8>> {
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(self.get(path).cloned())
    }
}

// ---------------------------------------------------------------------------
// Pluggable fold rules (WP-175 decisions 3 & 4)

/// Observed metadata for one entity under `--from`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntityInfo {
    pub key: Digest,
    pub kind: KeyKind,
    pub name: String,
    pub namespace_path: Vec<Vec<u8>>,
    /// True if any observer/file saw this entity as a dependency entity (S1).
    pub ever_dependency: bool,
    /// True if any observer/file saw this entity as owned.
    pub ever_owned: bool,
    /// True if any observer/file saw this entity as its own namespace-scope unit
    /// (`OwnershipEntry::is_unit`; WP-175 fix round 7, SF-G2).
    pub ever_unit: bool,
    /// SF-I2 (WP-175 FR9): the units whose text writes the entity, as the observers that
    /// saw it as no unit of its own recorded them (`OwnershipEntry::unit`).
    pub units: BTreeSet<Digest>,
}

/// Read-only view of fold state passed to each [`FoldRule`] during the
/// fixed-point stay-set loop and per-file finalisation.
#[derive(Debug)]
pub struct FoldContext<'a> {
    pub rule: &'a MigrateRule,
    pub policy: &'a Policy,
    pub stay_set: &'a BTreeMap<Digest, BTreeSet<StayReason>>,
    pub entities: &'a BTreeMap<Digest, EntityInfo>,
    pub local_entities: &'a BTreeMap<(Digest, Vec<u8>), EntityInfo>,
    pub residents: &'a BTreeMap<Digest, ExistingEntry>,
    pub local_residents: &'a BTreeMap<(Digest, Vec<u8>), ExistingEntry>,
}

/// Extension trait through which later packages (S4 ADL, S5 collision, …) add
/// new fact kinds and fold rules without editing the fold engine.
pub trait FoldRule {
    /// Human-readable rule name for diagnostics.
    fn name(&self) -> &'static str;

    /// Fact kind IDs (`FactRow::kind`) this rule reads from each distinct blob.
    fn fact_kinds(&self) -> &[u64];

    /// Resets any per-fold state before a new [`fold`] run begins.
    fn reset(&mut self) {}

    /// Ingests one row of a declared fact kind from `file`.
    ///
    /// Called once per distinct `FactBlob` (in ascending content-digest order)
    /// with the number of observers that referenced that blob (`multiplicity`).
    fn ingest(
        &mut self,
        file: &[u8],
        kind: u64,
        payload: &[u8],
        multiplicity: u64,
    ) -> Result<(), String>;

    /// One step of the fixed-point stay-set computation.
    ///
    /// Returns `(entity_key, reason)` pairs to insert into the stay set. The
    /// engine repeats until a full round adds nothing.
    fn step_stay(&mut self, ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String>;

    /// Optional report lines emitted into [`FoldOutput::notes`] once the stay set
    /// has converged.
    fn report_notes(&mut self, _ctx: &FoldContext<'_>) -> Vec<String> {
        Vec::new()
    }

    /// Optional per-file basis extension rows emitted into `FileBasisPart::extensions`
    /// once the stay set has converged.
    fn finish_file(
        &mut self,
        _file: &[u8],
        _ctx: &FoldContext<'_>,
    ) -> Result<Vec<FactRow>, String> {
        Ok(Vec::new())
    }

    /// Optional root-level basis extension rows emitted into `BasisRoot::extensions`
    /// once the stay set has converged.
    fn finish_root(&mut self, _ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
        Ok(Vec::new())
    }
}

// ---------------------------------------------------------------------------
// Options, errors and output

/// Inputs to [`fold`].
pub struct FoldOptions {
    /// The migration rule (`--from`, `--to`).
    pub rule: MigrateRule,
    /// Parsed policy file (S3, `moves`, etc.).
    pub policy: Policy,
    /// Pinned entity keys from refusals of earlier rounds (S6).
    pub pins: Vec<Digest>,
    /// Pluggable rules for later packages (S4, S5, …).
    pub rules: Vec<Box<dyn FoldRule>>,
    /// Maximum fixed-point iterations before failing closed (`DEFAULT_MAX_FIXED_POINT_STEPS`).
    pub max_fixed_point_steps: u64,
}

impl fmt::Debug for FoldOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.rules.iter().map(|r| r.name()).collect();
        f.debug_struct("FoldOptions")
            .field("rule", &self.rule)
            .field("policy", &self.policy)
            .field("pins", &self.pins)
            .field("rules", &names)
            .field("max_fixed_point_steps", &self.max_fixed_point_steps)
            .finish()
    }
}

impl FoldOptions {
    /// Creates options with no policy, no pins and the default built-in rules ([`S4Adl`]).
    pub fn new(rule: MigrateRule) -> Self {
        FoldOptions {
            rule,
            policy: Policy::empty(),
            pins: Vec::new(),
            rules: vec![Box::new(S4Adl::new())],
            max_fixed_point_steps: DEFAULT_MAX_FIXED_POINT_STEPS,
        }
    }
}

/// One observer whose parse reported error diagnostics (`09-namespace-migration.md` §3.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObserverError {
    pub observer: Digest,
    /// Observer file path (from `Shards::observer_file`, diagnostic message, or observer digest).
    pub file: String,
    /// Error count reported on the shard (`Outcome::errors`).
    pub errors: u64,
    /// First error diagnostic (`Outcome::message`).
    pub first_error: String,
}

/// Errors returned by [`fold`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FoldError {
    /// Invalid migration rule or policy in `FoldOptions`.
    InvalidOptions(String),
    /// One or more observers reported error diagnostics (`09` §3.1, status 3).
    ObserverErrors { observers: Vec<ObserverError> },
    /// An observer in the plan has no shard (`None`) or no `facts` section.
    MissingObserver { observer: Digest, detail: String },
    /// A shard could not be read or decoded, or its header disagreed with the plan.
    BadShard { observer: Digest, detail: String },
    /// A shard's `facts.rule` disagrees with `FoldOptions::rule`.
    RuleMismatch { observer: Digest },
    /// A referenced fact blob is absent, corrupted, or fails hash/format checks.
    BadBlob { blob: Digest, detail: String },
    /// A policy entry named no entity observed in any shard (`09` §3.1, `WP-175` decision 8).
    PolicyNamesNothing { entry: PolicyEntry },
    /// A pluggable [`FoldRule`] returned an error.
    RuleError { rule: &'static str, detail: String },
    /// The stay-set fixed-point loop exceeded `FoldOptions::max_fixed_point_steps`.
    FixedPointLimit { limit: u64 },
    /// An owned stay-set key was not recorded as a unit in any `MembersFact` (`spec/migrate.md` §4.3, WA3).
    UnitUnknown { key: Digest, name: Option<String> },
    /// An owned moving key (an owned entity under `from` outside the stay set) was not
    /// recorded as a unit in any `MembersFact`: its uses would be requalified with nothing
    /// moving its text (`spec/migrate.md` §4.3, the mirror of WA3; WP-175 fix round 6).
    MoverUnknown { key: Digest, name: Option<String> },
    /// A file read from [`FileSource`] failed or was absent for a mixed block.
    FileRead { file: Vec<u8>, detail: String },
    /// After the fixed point, a tie link (a friend-first tie of `09` §7 U4, a block-scope
    /// declaration's tie of `spec/migrate.md` §2.2 (WP-175 FR8), or any S7 link: the fold
    /// cannot tell them apart) has one end staying and the other moving
    /// (`friend_first_declaration`, `spec/migrate.md` §4.3). Unreachable by S7's iff; the
    /// fail-closed guard of a fold that would not hold it.
    FriendFirstDeclaration { dependent: Digest, primary: Digest },
    /// After the fixed point, a `lookup_holds` row (fact kind 7) has no live route
    /// (`adl_hold`, `spec/migrate.md` §4.3, F1-ADL §3.3). Fires if a fold runs without
    /// [`S4Adl`] (e.g. a custom `FoldOptions::rules` omitting it), if `check_holds` is
    /// called directly on a degenerate/unrepairable row (empty `routes`, empty `bringers`,
    /// or missing `holder` on an ordinary route), or if any post-fixpoint bug leaves a
    /// hold row without a live route.
    AdlHold { file: Vec<u8>, site: u64, class: HoldClass },
}

impl fmt::Display for FoldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FoldError::InvalidOptions(s) => write!(f, "fold: invalid options: {s}"),
            FoldError::ObserverErrors { observers } => {
                for (i, obs) in observers.iter().enumerate() {
                    if i > 0 {
                        writeln!(f)?;
                    }
                    if obs.first_error.is_empty() {
                        write!(f, "observer {} has errors", obs.file)?;
                    } else {
                        write!(f, "observer {} has errors: {}", obs.file, obs.first_error)?;
                    }
                }
                Ok(())
            }
            FoldError::MissingObserver { observer, detail } => {
                write!(f, "fold: missing observer {observer}: {detail}")
            }
            FoldError::BadShard { observer, detail } => {
                write!(f, "fold: bad shard for observer {observer}: {detail}")
            }
            FoldError::RuleMismatch { observer } => {
                write!(f, "fold: observer {observer} facts rule does not match fold rule")
            }
            FoldError::BadBlob { blob, detail } => {
                write!(f, "fold: bad fact blob {blob}: {detail}")
            }
            FoldError::PolicyNamesNothing { entry } => {
                write!(f, "policy: {} {} names no entity", entry.kind.directive(), entry.target)
            }
            FoldError::RuleError { rule, detail } => write!(f, "fold rule `{rule}`: {detail}"),
            FoldError::FixedPointLimit { limit } => {
                write!(f, "fold: stay-set fixed-point loop exceeded {limit} iterations")
            }
            FoldError::UnitUnknown { key, name } => match name {
                Some(n) => write!(
                    f,
                    "fold: unit_unknown: owned stay-set unit {n} ({key}) is not in any members fact"
                ),
                None => write!(
                    f,
                    "fold: unit_unknown: owned stay-set unit {key} is not in any members fact"
                ),
            },
            FoldError::MoverUnknown { key, name } => match name {
                Some(n) => write!(
                    f,
                    "fold: unit_unknown: owned moving unit {n} ({key}) is not in any members fact"
                ),
                None => write!(
                    f,
                    "fold: unit_unknown: owned moving unit {key} is not in any members fact"
                ),
            },
            FoldError::FileRead { file, detail } => {
                write!(f, "fold: reading {}: {detail}", String::from_utf8_lossy(file))
            }
            FoldError::FriendFirstDeclaration { dependent, primary } => write!(
                f,
                "fold: friend_first_declaration: tie {dependent} -> {primary} (a friend-first or block-scope declaration, or an S7 link) has one end staying and one moving"
            ),
            FoldError::AdlHold { file, site, class } => write!(
                f,
                "fold: adl_hold: lookup hold ({}) at {}@{site} has no live route after the stay-set fixed point",
                class.name(),
                String::from_utf8_lossy(file),
            ),
        }
    }
}

impl std::error::Error for FoldError {}

/// The complete output of [`fold`]: the basis root, its canonical parts, the
/// encoded part blobs ready to publish, and accounting counters.
#[derive(Clone, Debug)]
pub struct FoldOutput {
    pub basis: BasisRoot,
    pub root_digest: Digest,
    pub stay_set: StaySetPart,
    pub residents: ResidentsPart,
    pub pins: PinsPart,
    pub file_parts: BTreeMap<Vec<u8>, FileBasisPart>,
    /// Encoded bytes for `stay_set`, `residents`, `pins` and every `FileBasisPart`,
    /// keyed by their content digest.
    pub parts_bytes: BTreeMap<Digest, Vec<u8>>,
    /// Observers whose `Facts.pp_complete` was `false`, sorted.
    pub incomplete_observers: Vec<Digest>,
    /// Number of distinct fact blobs read.
    pub distinct_blobs: u64,
    /// Sum of blob references across all observers.
    pub total_blob_refs: u64,
    /// Number of fixed-point iterations executed.
    pub fixed_point_steps: u64,
    /// What the fold did that the plan should say, in order: policy entries naming an
    /// entity that is no unit of its own (SF-I2, WP-175 FR9); each root block kept under
    /// its old name for a unit with no unit key (`refuse(unkeyed_unit)`, WP-175 FR10);
    /// and rule report lines (including each `S4Adl` stayer with one witnessing site,
    /// WP-226).
    pub notes: Vec<String>,
    /// Root blocks that hold a unit with no unit key (`NamespaceOpening::unkeyed`) and so
    /// keep their name (WP-175 FR10): the plan's count of `unkeyed_unit` pins.
    pub unkeyed_blocks: u64,
}

// ---------------------------------------------------------------------------
// Internal accumulator for one namespace block

struct BlockAcc {
    body_lo: u64,
    body_hi: u64,
    close_offset: u64,
    members: BTreeSet<MemberUnit>,
    barriers: BTreeSet<MemberBarrier>,
    /// FR10: units with no unit key written at member level, across observers.
    unkeyed: BTreeSet<UnkeyedUnit>,
    has_skipped_group: bool,
    /// N3 (WP-175 FR9): every reading saw the opening's macro-written tokens spelled in
    /// owned files (`NamespaceOpening::owned_macro`).
    owned_macro: bool,
    /// Distinct `(namespace_path, in_included_root)` views observed across all blobs (WA2).
    views: BTreeSet<(Vec<Vec<u8>>, bool)>,
    /// SF-F1 (FR6): readings disagree on the bounds of the opening at this offset (a
    /// close brace at different places by configuration); the bounds are their union.
    bounds_conflict: bool,
}

// ---------------------------------------------------------------------------
// Fold engine

/// Summary collected by streaming shards in Pass 1 (one shard open per observer).
struct Pass1Summary {
    observers: BTreeSet<Digest>,
    incomplete_observers: BTreeSet<Digest>,
    /// Distinct blobs sorted by `Digest`: `(blob_id, multiplicity, interned_id)`.
    blob_counts: BTreeMap<Digest, (u64, u32)>,
    /// Per-observer interned blob indices for per-observer `incomplete` scoping (SF2').
    observer_blobs: Vec<Vec<u32>>,
    total_blob_refs: u64,
}

/// True if `path` ends with a C/C++/ObjC/CUDA translation-unit source extension.
fn is_tu_source_path(path: &[u8]) -> bool {
    let Some(dot) = path.iter().rposition(|&b| b == b'.') else {
        return false;
    };
    matches!(
        &path[dot + 1..],
        b"cpp"
            | b"cc"
            | b"cxx"
            | b"c++"
            | b"cp"
            | b"cppm"
            | b"ixx"
            | b"C"
            | b"c"
            | b"m"
            | b"mm"
            | b"cu"
    )
}

/// Extracts the observer file name for `ObserverErrors` (`09` §3.1, SF-A): prefers
/// `Shards::observer_file`, then the shard's main input path from `shard.inputs`
/// (preferring a unique source file over included headers, else `inputs[0]`), then
/// a `<file>:<line>:<col>:` prefix from the first error diagnostic, falling back to
/// the observer digest.
fn observer_error_file(shards: &dyn Shards, index: usize, shard: &Shard, obs: Digest) -> String {
    if let Some(f) = shards.observer_file(index)
        && !f.is_empty()
    {
        return f;
    }
    if let Some(inputs) = &shard.inputs
        && !inputs.is_empty()
    {
        let mut sources = inputs.iter().filter(|inp| is_tu_source_path(&inp.path));
        if let Some(first_src) = sources.next()
            && sources.next().is_none()
        {
            return String::from_utf8_lossy(&first_src.path).into_owned();
        }
        return String::from_utf8_lossy(&inputs[0].path).into_owned();
    }
    let msg = shard.outcome.message.as_str();
    if let Some(colon_space) = msg.find(": ") {
        let prefix = &msg[..colon_space];
        let mut parts = prefix.rsplitn(3, ':');
        if let (Some(col), Some(line), Some(file)) = (parts.next(), parts.next(), parts.next())
            && !file.is_empty()
            && !line.is_empty()
            && !col.is_empty()
            && line.bytes().all(|b| b.is_ascii_digit())
            && col.bytes().all(|b| b.is_ascii_digit())
        {
            return file.to_owned();
        }
    }
    obs.to_string()
}

/// Folds the raw facts of every observer in `shards` into a canonical basis
/// (`spec/migrate.md` §4).
///
/// Shards are streamed one by one and dropped immediately; each distinct fact
/// blob is fetched and decoded once in ascending content-digest order.
pub fn fold(
    shards: &dyn Shards,
    blobs: &dyn BlobStore,
    files: &dyn FileSource,
    options: &mut FoldOptions,
) -> Result<FoldOutput, FoldError> {
    validate_options(options)?;

    // Pass 1: stream shards one by one, checking for observer errors (09 §3.1),
    // collecting observer set, distinct blob multiplicities, and compact per-observer
    // blob index lists (SF2').
    let mut observers: BTreeSet<Digest> = BTreeSet::new();
    let mut incomplete_observers: BTreeSet<Digest> = BTreeSet::new();
    let mut blob_counts: BTreeMap<Digest, (u64, u32)> = BTreeMap::new();
    let mut observer_blobs: Vec<Vec<u32>> = Vec::with_capacity(shards.len());
    let mut errored_observers: Vec<ObserverError> = Vec::new();
    let mut next_blob_idx: u32 = 0;
    let mut total_blob_refs: u64 = 0;

    for i in 0..shards.len() {
        let expected_obs = shards.observer(i);
        let raw = shards
            .open(i)
            .map_err(|detail| FoldError::BadShard { observer: expected_obs, detail })?;
        let Some(bytes) = raw else {
            return Err(FoldError::MissingObserver {
                observer: expected_obs,
                detail: "no shard present".to_owned(),
            });
        };
        let shard = Shard::from_bytes(&bytes)
            .map_err(|e| FoldError::BadShard { observer: expected_obs, detail: e.to_string() })?;
        if shard.observer != expected_obs {
            return Err(FoldError::BadShard {
                observer: expected_obs,
                detail: format!("shard header names observer {}", shard.observer),
            });
        }
        if shard.phase != Phase::Map {
            return Err(FoldError::BadShard {
                observer: expected_obs,
                detail: "shard phase is not map".to_owned(),
            });
        }
        // SF2' (`09` §3.1): an observer with error diagnostics fails the fold, naming
        // every such observer and its first error.
        if shard.outcome.status != Status::Ok || shard.outcome.errors > 0 {
            let file = observer_error_file(shards, i, &shard, expected_obs);
            errored_observers.push(ObserverError {
                observer: expected_obs,
                file,
                errors: shard.outcome.errors,
                first_error: shard.outcome.message,
            });
            continue;
        }
        let Some(facts) = shard.facts else {
            return Err(FoldError::MissingObserver {
                observer: expected_obs,
                detail: "shard has no facts section".to_owned(),
            });
        };
        if facts.rule != options.rule {
            return Err(FoldError::RuleMismatch { observer: expected_obs });
        }
        if !observers.insert(expected_obs) {
            return Err(FoldError::BadShard {
                observer: expected_obs,
                detail: "duplicate observer in shard list".to_owned(),
            });
        }
        if !facts.pp_complete {
            incomplete_observers.insert(expected_obs);
        }
        let mut obs_ids = Vec::with_capacity(facts.blobs.len());
        for b in facts.blobs {
            let entry = blob_counts.entry(b).or_insert_with(|| {
                let id = next_blob_idx;
                next_blob_idx = next_blob_idx.saturating_add(1);
                (0, id)
            });
            entry.0 += 1;
            obs_ids.push(entry.1);
            total_blob_refs += 1;
        }
        observer_blobs.push(obs_ids);
        // `shard` drops here — memory stays O(distinct blobs + entities), not O(observers * sites).
    }

    if !errored_observers.is_empty() {
        errored_observers
            .sort_by(|a, b| a.file.cmp(&b.file).then_with(|| a.observer.cmp(&b.observer)));
        return Err(FoldError::ObserverErrors { observers: errored_observers });
    }

    let summary = Pass1Summary {
        observers,
        incomplete_observers,
        blob_counts,
        observer_blobs,
        total_blob_refs,
    };
    fold_from_summary(summary, blobs, files, options)
}

fn validate_options(options: &FoldOptions) -> Result<(), FoldError> {
    if let Err(e) = options.rule.validate() {
        return Err(FoldError::InvalidOptions(e.to_owned()));
    }
    if let Err((i, e)) = options.policy.validate() {
        return Err(FoldError::InvalidOptions(format!("policy[{i}]: {e}")));
    }
    if options.max_fixed_point_steps == 0 {
        return Err(FoldError::InvalidOptions("max_fixed_point_steps must be >= 1".to_owned()));
    }
    Ok(())
}

#[allow(
    clippy::too_many_lines,
    reason = "streaming fold passes over blobs, fixed-point stay set, nested blocks and basis parts"
)]
fn fold_from_summary(
    summary: Pass1Summary,
    blobs: &dyn BlobStore,
    files: &dyn FileSource,
    options: &mut FoldOptions,
) -> Result<FoldOutput, FoldError> {
    let Pass1Summary {
        observers,
        incomplete_observers,
        blob_counts,
        observer_blobs,
        total_blob_refs,
    } = summary;

    // Reset per-fold state on every registered rule so reusing `FoldOptions` never leaks rows.
    for rule in &mut options.rules {
        rule.reset();
    }

    // Pass 2: read each distinct blob once in ascending content-digest order.
    let mut entities: BTreeMap<Digest, EntityInfo> = BTreeMap::new();
    // MF-B: TU-local (internal-linkage / unnamed-namespace) entities keyed by `(raw_key, decl_file)`.
    let mut local_entities: BTreeMap<(Digest, Vec<u8>), EntityInfo> = BTreeMap::new();
    // Maps file-scoped `local_unit_key(raw_key, decl_file)` back to `(raw_key, decl_file)`.
    let mut scoped_to_local: BTreeMap<Digest, (Digest, Vec<u8>)> = BTreeMap::new();
    let mut all_defined: BTreeSet<Digest> = BTreeSet::new();
    let mut all_declared_only: BTreeSet<Digest> = BTreeSet::new();
    // member_key -> (enclosing_unit_key, is_virtual)
    let mut all_declared_only_members: BTreeMap<Digest, (Digest, bool)> = BTreeMap::new();
    let mut all_used_declared_only: BTreeSet<Digest> = BTreeSet::new();
    // WA3: every unit key recorded in at least one `MembersFact`, as a member of an
    // opening or (MF3) as a unit written outside every opening (`outside_opening`).
    let mut all_member_units: HashSet<Digest> = HashSet::new();
    // SF2': per-blob declared-only members and incomplete flags so `incomplete` applies
    // ONLY per observer to the declared-only members that observer saw.
    let mut blob_doms: HashMap<u32, Vec<Digest>> = HashMap::new();
    let mut incomplete_blob_ids: HashSet<u32> = HashSet::new();
    let mut blocks_by_file: BTreeMap<Vec<u8>, BTreeMap<u64, BlockAcc>> = BTreeMap::new();
    let mut primary_to_dependents: BTreeMap<Digest, BTreeSet<Digest>> = BTreeMap::new();
    // WA4: reverse map for S7 "iff" propagation (dependent -> primary).
    let mut dependent_to_primaries: BTreeMap<Digest, BTreeSet<Digest>> = BTreeMap::new();
    let mut residents: BTreeMap<Digest, ExistingEntry> = BTreeMap::new();
    let mut local_residents: BTreeMap<(Digest, Vec<u8>), ExistingEntry> = BTreeMap::new();
    let mut all_lookup_holds: Vec<(Vec<u8>, HoldRow)> = Vec::new();
    let mut touched_files: BTreeSet<Vec<u8>> = BTreeSet::new();

    for (&blob_id, &(multiplicity, blob_idx)) in &blob_counts {
        let bytes = blobs
            .get(&blob_id)
            .map_err(|detail| FoldError::BadBlob { blob: blob_id, detail })?
            .ok_or_else(|| FoldError::BadBlob {
                blob: blob_id,
                detail: "blob not found in store".to_owned(),
            })?;
        // Verify content addressing: a blob MUST be named by its content digest.
        let actual = content_digest(&bytes);
        if actual != blob_id {
            return Err(FoldError::BadBlob {
                blob: blob_id,
                detail: format!("blob bytes hash to {actual}, not {blob_id}"),
            });
        }
        let blob = FactBlob::from_bytes(&bytes)
            .map_err(|e| FoldError::BadBlob { blob: blob_id, detail: e.to_string() })?;
        touched_files.insert(blob.file.clone());

        for row in &blob.rows {
            match row.kind {
                FACT_KIND_OWNERSHIP => {
                    let fact = OwnershipFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob { blob: blob_id, detail: format!("ownership row: {e}") }
                    })?;
                    for ent in fact.entities {
                        entities
                            .entry(ent.key)
                            .and_modify(|cur| {
                                cur.ever_dependency |= ent.dependency;
                                cur.ever_owned |= !ent.dependency;
                                cur.ever_unit |= ent.is_unit;
                                cur.units.extend(ent.unit);
                                if ent.name < cur.name {
                                    cur.name.clone_from(&ent.name);
                                }
                                if ent.namespace_path < cur.namespace_path {
                                    cur.namespace_path.clone_from(&ent.namespace_path);
                                }
                            })
                            .or_insert_with(|| EntityInfo {
                                key: ent.key,
                                kind: ent.kind,
                                name: ent.name,
                                namespace_path: ent.namespace_path,
                                ever_dependency: ent.dependency,
                                ever_owned: !ent.dependency,
                                ever_unit: ent.is_unit,
                                units: ent.unit.into_iter().collect(),
                            });
                    }
                    // MF-B: internal-linkage units are keyed by `(raw_key, blob.file)`.
                    for ent in fact.local {
                        let scoped = local_unit_key(&ent.key, &blob.file);
                        let local_key = (ent.key, blob.file.clone());
                        scoped_to_local.entry(scoped).or_insert_with(|| local_key.clone());
                        local_entities
                            .entry(local_key)
                            .and_modify(|cur| {
                                cur.ever_dependency |= ent.dependency;
                                cur.ever_owned |= !ent.dependency;
                                cur.ever_unit |= ent.is_unit;
                                cur.units.extend(ent.unit);
                                if ent.name < cur.name {
                                    cur.name.clone_from(&ent.name);
                                }
                                if ent.namespace_path < cur.namespace_path {
                                    cur.namespace_path.clone_from(&ent.namespace_path);
                                }
                            })
                            .or_insert_with(|| EntityInfo {
                                key: ent.key,
                                kind: ent.kind,
                                name: ent.name,
                                namespace_path: ent.namespace_path,
                                ever_dependency: ent.dependency,
                                ever_owned: !ent.dependency,
                                ever_unit: ent.is_unit,
                                units: ent.unit.into_iter().collect(),
                            });
                    }
                }
                FACT_KIND_DEFINED => {
                    let fact = DefinedFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob { blob: blob_id, detail: format!("defined row: {e}") }
                    })?;
                    all_defined.extend(fact.defined);
                    all_declared_only.extend(fact.declared_only);
                    if !fact.declared_only_members.is_empty() {
                        let members_here: Vec<Digest> =
                            fact.declared_only_members.iter().map(|dm| dm.member).collect();
                        blob_doms.insert(blob_idx, members_here);
                    }
                    for dm in fact.declared_only_members {
                        all_declared_only_members
                            .entry(dm.member)
                            .and_modify(|cur| {
                                cur.1 |= dm.is_virtual;
                                if dm.unit < cur.0 {
                                    cur.0 = dm.unit;
                                }
                            })
                            .or_insert((dm.unit, dm.is_virtual));
                    }
                }
                FACT_KIND_USED_DECLARED_ONLY => {
                    let fact = UsedDeclaredOnlyFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob {
                            blob: blob_id,
                            detail: format!("used_declared_only row: {e}"),
                        }
                    })?;
                    all_used_declared_only.extend(fact.used);
                    if fact.incomplete {
                        incomplete_blob_ids.insert(blob_idx);
                    }
                }
                FACT_KIND_MEMBERS => {
                    let fact = MembersFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob { blob: blob_id, detail: format!("members row: {e}") }
                    })?;
                    all_member_units.extend(fact.outside.iter().copied());
                    let file_blocks = blocks_by_file.entry(blob.file.clone()).or_default();
                    for op in fact.openings {
                        let acc = file_blocks.entry(op.open_offset).or_insert_with(|| BlockAcc {
                            body_lo: op.body_lo,
                            body_hi: op.body_hi,
                            close_offset: op.close_offset,
                            members: BTreeSet::new(),
                            barriers: BTreeSet::new(),
                            unkeyed: BTreeSet::new(),
                            has_skipped_group: false,
                            owned_macro: op.owned_macro,
                            views: BTreeSet::new(),
                            bounds_conflict: false,
                        });
                        acc.owned_macro &= op.owned_macro;
                        // SF-F1: one opening whose bounds differ by reading is one text
                        // nested two ways: the union of its bounds, and a nesting split
                        // at its root (below), never a hard error.
                        if acc.body_lo != op.body_lo
                            || acc.body_hi != op.body_hi
                            || acc.close_offset != op.close_offset
                        {
                            acc.bounds_conflict = true;
                            acc.body_lo = acc.body_lo.min(op.body_lo);
                            acc.body_hi = acc.body_hi.max(op.body_hi);
                            acc.close_offset = acc.close_offset.max(op.close_offset);
                        }
                        for m in &op.members {
                            all_member_units.insert(m.key);
                        }
                        acc.members.extend(op.members);
                        acc.barriers.extend(op.barriers);
                        acc.unkeyed.extend(op.unkeyed);
                        acc.has_skipped_group |= op.has_skipped_group;
                        // WA2: retain `(namespace_path, in_included_root)` per view.
                        acc.views.insert((op.namespace_path, op.in_included_root));
                    }
                }
                FACT_KIND_PRIMARIES => {
                    let fact = PrimariesFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob { blob: blob_id, detail: format!("primaries row: {e}") }
                    })?;
                    for link in fact.links {
                        primary_to_dependents
                            .entry(link.primary)
                            .or_default()
                            .insert(link.dependent);
                        dependent_to_primaries
                            .entry(link.dependent)
                            .or_default()
                            .insert(link.primary);
                    }
                }
                FACT_KIND_EXISTING => {
                    let fact = ExistingFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob { blob: blob_id, detail: format!("existing row: {e}") }
                    })?;
                    for ent in fact.program_wide {
                        residents
                            .entry(ent.key)
                            .and_modify(|cur| {
                                if ent.name < cur.name {
                                    cur.name.clone_from(&ent.name);
                                }
                            })
                            .or_insert(ent);
                    }
                    for ent in fact.local {
                        local_residents
                            .entry((ent.key, blob.file.clone()))
                            .and_modify(|cur| {
                                if ent.name < cur.name {
                                    cur.name.clone_from(&ent.name);
                                }
                            })
                            .or_insert(ent);
                    }
                }
                FACT_KIND_LOOKUP_HOLDS => {
                    let fact = LookupHoldsFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob {
                            blob: blob_id,
                            detail: format!("lookup_holds row: {e}"),
                        }
                    })?;
                    for hold_row in fact.rows {
                        all_lookup_holds.push((blob.file.clone(), hold_row));
                    }
                }
                _ => {}
            }

            // Dispatch to every pluggable FoldRule subscribed to this fact kind.
            for rule in &mut options.rules {
                if rule.fact_kinds().contains(&row.kind) {
                    rule.ingest(&blob.file, row.kind, &row.payload, multiplicity)
                        .map_err(|detail| FoldError::RuleError { rule: rule.name(), detail })?;
                }
            }
        }
    }

    // SF2' (`09` §4 S2): an observer with an incomplete use record counts as using
    // ONLY the declared-only members that observer saw; never pooled across observers.
    if !incomplete_blob_ids.is_empty() && !blob_doms.is_empty() {
        for obs_blobs in &observer_blobs {
            if obs_blobs.iter().any(|b| incomplete_blob_ids.contains(b)) {
                for b in obs_blobs {
                    if let Some(members_here) = blob_doms.get(b) {
                        all_used_declared_only.extend(members_here.iter().copied());
                    }
                }
            }
        }
    }
    drop(observer_blobs);
    drop(blob_doms);
    drop(incomplete_blob_ids);

    // Pass 3: resolve policy entries against observed entities (program-wide and file-local).
    let (policy_stay, policy_moves, mut notes) =
        resolve_policy(&options.policy, &entities, &local_entities)?;

    // Pre-fixpoint unit check on kind 7 `lookup_holds` (`spec/migrate.md` §4.3, WP-226 FR1 F1):
    // every `UnitRef::Keyed(k)` in `holder`, `found`, `ord_udir.directive` and `adl_ns.bringers`
    // must name a known fold unit (in `all_member_units` with `ever_unit != false`, or an
    // all-observer dependency unit with `ever_unit == true`). Never map a non-unit member to its
    // enclosing unit and never silently treat an unknown key as a mover.
    if !all_lookup_holds.is_empty() {
        sort_hold_rows(&mut all_lookup_holds);
        let entity_info_of = |k: &Digest| {
            entities.get(k).or_else(|| scoped_to_local.get(k).and_then(|lp| local_entities.get(lp)))
        };
        let is_known_hold_unit = |k: &Digest| -> bool {
            if let Some(info) = entity_info_of(k) {
                if !info.ever_unit {
                    return false;
                }
                if info.ever_dependency && !info.ever_owned {
                    return true;
                }
                all_member_units.contains(k)
            } else {
                all_member_units.contains(k)
            }
        };
        let name_of = |k: &Digest| entity_info_of(k).map(|i| i.name.clone());
        check_hold_units(&all_lookup_holds, &is_known_hold_unit, &name_of)?;
    }

    // Pass 4: compute stay set to a fixed point (S1, S2, S3, S6, S7 + pluggable rules).
    let mut stay_set: BTreeMap<Digest, BTreeSet<StayReason>> = BTreeMap::new();

    // S1: dependency entity in any observer (program-wide and file-scoped TU-local; MF-B).
    for (key, info) in &entities {
        if info.ever_dependency {
            stay_set.entry(*key).or_default().insert(StayReason::S1Dependency);
        }
    }
    for ((raw_key, file), info) in &local_entities {
        if info.ever_dependency {
            stay_set
                .entry(local_unit_key(raw_key, file))
                .or_default()
                .insert(StayReason::S1Dependency);
        }
    }
    // S2 (namespace-scope): declared in owned code and defined in no observer (unless policy `moves`).
    for key in &all_declared_only {
        if !all_defined.contains(key) && !policy_moves.contains(key) {
            stay_set.entry(*key).or_default().insert(StayReason::S2DeclaredOnly);
        }
    }
    // S2 (class members, hidden friends, template instantiations, `09` §4 S2, WA3 & WA5):
    // holds its enclosing class or primary template unit iff virtual, used in some observer,
    // or seen by an observer with an incomplete use record. Skipped if defined in any observer
    // or declared at namespace scope in any observer (not a hidden friend).
    for (member, &(unit, is_virtual)) in &all_declared_only_members {
        if all_defined.contains(member) || all_declared_only.contains(member) {
            continue;
        }
        if (is_virtual || all_used_declared_only.contains(member))
            && !policy_moves.contains(member)
            && !policy_moves.contains(&unit)
        {
            stay_set.entry(unit).or_default().insert(StayReason::S2DeclaredOnly);
        }
    }
    // S3: policy `stay` (including `stay <namespace>::*`).
    for key in &policy_stay {
        stay_set.entry(*key).or_default().insert(StayReason::S3Policy);
    }
    // S6: pins from earlier rounds.
    let mut pins_sorted: Vec<Digest> = options.pins.clone();
    pins_sorted.sort();
    pins_sorted.dedup();
    for key in &pins_sorted {
        stay_set.entry(*key).or_default().insert(StayReason::S6Pin);
    }

    // Fixed-point loop: bidirectional S7 (worklist, O(V + E) total, WA4) + pluggable rules,
    // with an explicit iteration cap that fails closed.
    let mut s7_frontier: Vec<Digest> = stay_set.keys().copied().collect();
    let mut s7_propagated: BTreeSet<Digest> = s7_frontier.iter().copied().collect();
    let mut fixed_point_steps: u64 = 0;
    loop {
        fixed_point_steps += 1;
        if fixed_point_steps > options.max_fixed_point_steps {
            return Err(FoldError::FixedPointLimit { limit: options.max_fixed_point_steps });
        }
        let mut additions: Vec<(Digest, StayReason)> = Vec::new();

        // S7 (`09` §4 S7): bidirectional "iff" propagation between a primary template and its
        // specialisations, partial specialisations, deduction guides and explicit instantiations.
        for node in std::mem::take(&mut s7_frontier) {
            // A key that already stays (for any reason) gets no S7 reason from its
            // neighbour: so a dependent pinned by S2 is `[S2]`, not `[S2, S7]` (FR4 note).
            if let Some(dependents) = primary_to_dependents.get(&node) {
                for &dep in dependents {
                    if !stay_set.contains_key(&dep) {
                        additions.push((dep, StayReason::S7Primary));
                    }
                }
            }
            if let Some(primaries) = dependent_to_primaries.get(&node) {
                for &prim in primaries {
                    if !stay_set.contains_key(&prim) {
                        additions.push((prim, StayReason::S7Primary));
                    }
                }
            }
        }

        // Pluggable rules (S4, S5, …).
        {
            let ctx = FoldContext {
                rule: &options.rule,
                policy: &options.policy,
                stay_set: &stay_set,
                entities: &entities,
                local_entities: &local_entities,
                residents: &residents,
                local_residents: &local_residents,
            };
            for rule in &mut options.rules {
                let extra = rule
                    .step_stay(&ctx)
                    .map_err(|detail| FoldError::RuleError { rule: rule.name(), detail })?;
                additions.extend(extra);
            }
        }

        let mut changed = false;
        for (key, reason) in additions {
            if stay_set.entry(key).or_default().insert(reason) {
                changed = true;
            }
            if s7_propagated.insert(key) {
                s7_frontier.push(key);
            }
        }
        if !changed {
            break;
        }
    }

    // SF-E3 (`09` §7 U4 `friend_first_declaration`): every tie link has both ends on one
    // side after the fixed point; fail closed otherwise.
    check_ties(&primary_to_dependents, &|k: &Digest| stay_set.contains_key(k))?;

    // SF-I2 (WP-175 FR9): an entity no observer saw as its own unit (an anonymous union's
    // member, a member specialisation) is written by its unit's text, so it stays exactly
    // when that unit does: its uses keep their spelling with it (S7, the unit's tie). Its
    // units all on one side, or the fold fails closed as a split tie would.
    let mut joined: Vec<Digest> = Vec::new();
    let locals = local_entities.iter().map(|((raw, file), info)| (local_unit_key(raw, file), info));
    for (key, info) in entities.iter().map(|(k, i)| (*k, i)).chain(locals) {
        if info.ever_unit || info.units.is_empty() {
            continue;
        }
        let staying = info.units.iter().filter(|u| stay_set.contains_key(*u)).count();
        if staying == 0 {
            continue;
        }
        if staying < info.units.len() {
            let moving = info.units.iter().find(|u| !stay_set.contains_key(*u)).copied();
            return Err(FoldError::FriendFirstDeclaration {
                dependent: key,
                primary: moving.unwrap_or(key),
            });
        }
        joined.push(key);
    }
    for key in joined {
        stay_set.entry(key).or_default().insert(StayReason::S7Primary);
    }

    // Post-fixpoint `adl_hold` guard (`spec/migrate.md` §4.3, F1-ADL §3.3):
    // every `lookup_holds` row must have at least one live route; fail closed otherwise.
    if !all_lookup_holds.is_empty() {
        check_holds(&all_lookup_holds, &|k: &Digest| stay_set.contains_key(k))?;
    }
    // The units check below takes such an entity through its units.
    let units_known = |k: &Digest| {
        let info = entities
            .get(k)
            .or_else(|| scoped_to_local.get(k).and_then(|lp| local_entities.get(lp)));
        info.is_some_and(|i| {
            !i.ever_unit
                && !i.units.is_empty()
                && i.units.iter().all(|u| all_member_units.contains(u))
        })
    };

    // Pass 5: build canonical parts and root.
    let mut entries_vec: Vec<StayEntry> = Vec::with_capacity(stay_set.len());
    let mut kept_vec: Vec<Digest> = Vec::new();
    let mut local_kept_set: BTreeSet<LocalResident> = BTreeSet::new();
    for (key, reasons) in &stay_set {
        let reasons_list: Vec<StayReason> = reasons.iter().copied().collect();
        // `09` §4 (SF1): `kept` / `local_kept` exclude entities that are dependency in every
        // observer that declares them, regardless of any other stay reasons.
        let local_pair = scoped_to_local.get(key);
        let entity_info =
            entities.get(key).or_else(|| local_pair.and_then(|lp| local_entities.get(lp)));
        let dep_in_every_observer =
            entity_info.is_some_and(|info| info.ever_dependency && !info.ever_owned);
        if !dep_in_every_observer {
            // WA3: an owned stay-set key that no `MembersFact` records as a unit is a
            // fail-closed error (`unit_unknown`), never a silent move.
            if !all_member_units.contains(key) && !units_known(key) {
                return Err(FoldError::UnitUnknown {
                    key: *key,
                    name: entity_info.map(|info| info.name.clone()),
                });
            }
            if let Some((raw_key, file)) = local_pair {
                local_kept_set.insert(LocalResident { key: *raw_key, file: file.clone() });
            } else {
                kept_vec.push(*key);
            }
        }
        entries_vec.push(StayEntry { key: *key, reasons: reasons_list });
    }
    // MF-F1 (FR6), the mirror of WA3: an owned mover that no `MembersFact` records as a
    // unit (in an opening or in `outside`) would be requalified at its uses with nothing
    // moving its text (a root opening written by included headers). Fail closed. SF-G2
    // (FR7): every kind is checked; an entry the ownership fact marks as no unit of its own
    // (a member specialisation `template <> void S<int>::f<int>()`, whose unit is its
    // class) is not. The extract's completeness check is the first line (`spec/migrate.md`
    // §2.2, kind 3); this is the second.
    let checked = |info: &EntityInfo| info.ever_owned && info.ever_unit;
    for (key, info) in &entities {
        if checked(info) && !stay_set.contains_key(key) && !all_member_units.contains(key) {
            return Err(FoldError::MoverUnknown { key: *key, name: Some(info.name.clone()) });
        }
    }
    for ((raw_key, file), info) in &local_entities {
        let scoped = local_unit_key(raw_key, file);
        if checked(info) && !stay_set.contains_key(&scoped) && !all_member_units.contains(&scoped) {
            return Err(FoldError::MoverUnknown { key: scoped, name: Some(info.name.clone()) });
        }
    }
    let stay_part = StaySetPart {
        entries: entries_vec,
        kept: kept_vec,
        local_kept: local_kept_set.into_iter().collect(),
    };

    let residents_part = ResidentsPart {
        existing: residents.keys().copied().collect(),
        existing_local: local_residents
            .keys()
            .map(|(key, file)| LocalResident { key: *key, file: file.clone() })
            .collect(),
    };

    let pins_part = PinsPart { pins: pins_sorted };

    let mut parts_bytes: BTreeMap<Digest, Vec<u8>> = BTreeMap::new();
    let stay_bytes = stay_part.to_bytes();
    let stay_digest = content_digest(&stay_bytes);
    parts_bytes.insert(stay_digest, stay_bytes);

    let res_bytes = residents_part.to_bytes();
    let res_digest = content_digest(&res_bytes);
    parts_bytes.insert(res_digest, res_bytes);

    let pins_bytes = pins_part.to_bytes();
    let pins_digest = content_digest(&pins_bytes);
    parts_bytes.insert(pins_digest, pins_bytes);

    // Per-file parts: nested block dispositions (B1) + mandatory-file-bytes M3 runs (SF3)
    // + pluggable extensions.
    let mut file_parts: BTreeMap<Vec<u8>, FileBasisPart> = BTreeMap::new();
    let mut file_refs: Vec<BasisFilePartRef> = Vec::new();
    let ctx = FoldContext {
        rule: &options.rule,
        policy: &options.policy,
        stay_set: &stay_set,
        entities: &entities,
        local_entities: &local_entities,
        residents: &residents,
        local_residents: &local_residents,
    };

    let mut unkeyed_blocks: u64 = 0;
    for file in &touched_files {
        let mut block_decisions: Vec<BlockDecision> = Vec::new();
        if let Some(blocks) = blocks_by_file.get(file) {
            // MF2: an opening that no observer sees under `--from` (every view is a
            // context-dependent view outside it) is not a block of the migration.
            let ordered: Vec<(u64, &BlockAcc)> = blocks
                .iter()
                .filter(|(_, a)| a.views.iter().any(|(p, _)| p.starts_with(&options.rule.from)))
                .map(|(&o, a)| (o, a))
                .collect();
            let n = ordered.len();

            // Partition each opening's direct members into stayers and movers.
            let mut direct_stayers: Vec<Vec<&MemberUnit>> = Vec::with_capacity(n);
            let mut direct_movers: Vec<Vec<&MemberUnit>> = Vec::with_capacity(n);
            for &(_, acc) in &ordered {
                let mut st = Vec::new();
                let mut mv = Vec::new();
                for m in &acc.members {
                    if stay_set.contains_key(&m.key) {
                        st.push(m);
                    } else {
                        mv.push(m);
                    }
                }
                direct_stayers.push(st);
                direct_movers.push(mv);
            }

            // B1: count stayers, movers and skipped groups across nested openings in the same
            // file by offset containment (`parent.body_lo <= child.open_offset && child.close_offset <= parent.body_hi`).
            let mut total_stayers = vec![0usize; n];
            let mut total_movers = vec![0usize; n];
            let mut total_skipped = vec![false; n];
            let mut subtree_movers: Vec<BTreeSet<Digest>> = vec![BTreeSet::new(); n];
            let mut nested_spans: Vec<Vec<(u64, u64)>> = vec![Vec::new(); n];
            let mut enclosing: Vec<Option<usize>> = vec![None; n];

            for i in 0..n {
                let (oi, ai) = ordered[i];
                total_stayers[i] = direct_stayers[i].len();
                total_movers[i] = direct_movers[i].len();
                total_skipped[i] = ai.has_skipped_group;
                subtree_movers[i].extend(direct_movers[i].iter().map(|m| m.key));
                for j in (i + 1)..n {
                    let (oj, aj) = ordered[j];
                    if oj >= ai.body_hi {
                        break;
                    }
                    if ai.body_lo <= oj && aj.close_offset <= ai.body_hi {
                        total_stayers[i] += direct_stayers[j].len();
                        total_movers[i] += direct_movers[j].len();
                        total_skipped[i] |= aj.has_skipped_group;
                        subtree_movers[i].extend(direct_movers[j].iter().map(|m| m.key));
                        nested_spans[i].push((oj, aj.close_offset));
                        // Since `ordered` is ascending by `open_offset`, later `i` is a tighter
                        // enclosing opening for `j`.
                        enclosing[j] = Some(i);
                    }
                }
                let _ = oi;
            }

            // Compute base dispositions, then propagate Mixed down to nested openings that hold
            // stayers (so their direct stayers are wrapped at the innermost level up to the root).
            let mut dispositions: Vec<BlockDisposition> = Vec::with_capacity(n);
            for i in 0..n {
                let mut disp = if total_stayers[i] == 0 {
                    BlockDisposition::AllMovers
                } else if total_movers[i] == 0 && !total_skipped[i] {
                    BlockDisposition::AllStayers
                } else {
                    BlockDisposition::Mixed
                };
                if let Some(parent) = enclosing[i]
                    && dispositions[parent] == BlockDisposition::Mixed
                    && total_stayers[i] > 0
                {
                    disp = BlockDisposition::Mixed;
                }
                dispositions.push(disp);
            }

            // MF-A: find each opening's root opening in this file.
            let root_of: Vec<usize> = (0..n)
                .map(|i| {
                    let mut r = i;
                    while let Some(p) = enclosing[r] {
                        r = p;
                    }
                    r
                })
                .collect();

            // MF-E1 (FR5): one text read two ways through the nesting of openings. A nested
            // or inline opening present in one reading and not in another (`#ifdef`, or a
            // macro written as `namespace v2 {` or as nothing) makes one member text a direct
            // member of different blocks in different readings: a wrap written for one
            // reading lands inside, or outside, an opening of the other.
            let mut nesting_split = nesting_split_roots(
                &ordered,
                &enclosing,
                &root_of,
                &total_stayers,
                &|k: &Digest| stay_set.contains_key(k),
            );
            // MF-F1 (FR6): an opening that holds, or sits inside, a namespace whose text
            // is in no one file (`foreign_opening`) flags its root: the fold does not see
            // that namespace's braces, so no wrap is written in the root's subtree and the
            // root is kept whole once its movers are pinned. SF-F1: an opening whose
            // bounds differ by reading flags its root when the root's subtree holds a
            // stayer (with none, no wrap is written).
            for i in 0..n {
                let acc = ordered[i].1;
                let r = root_of[i];
                if acc.barriers.iter().any(|b| b.kind == BarrierKind::ForeignOpening)
                    || (acc.bounds_conflict && total_stayers[r] > 0)
                {
                    nesting_split[r] = true;
                }
            }

            // SF3: read pre-image file bytes ONLY if at least one block in this file is Mixed,
            // and require those bytes to be present (never silently treat missing bytes as clean).
            let any_mixed = dispositions.contains(&BlockDisposition::Mixed);
            let file_bytes: Option<Vec<u8>> = if any_mixed {
                let bytes = files
                    .read_file(file)
                    .map_err(|detail| FoldError::FileRead { file: file.clone(), detail })?
                    .ok_or_else(|| FoldError::FileRead {
                        file: file.clone(),
                        detail: "pre-image file bytes required for mixed namespace block"
                            .to_owned(),
                    })?;
                Some(bytes)
            } else {
                None
            };

            // W1 / W2 / N2 / N3 / WA2 / MF-A: compute block-level and member-level refusals
            // across all openings in this file first so a nested block's `macro_body` refusal
            // attaches to its root opening with the root's subtree movers and suppresses wraps
            // along the ancestor chain.
            let mut refusal_maps: Vec<BTreeMap<(u64, u64, BlockRefusalKind), BTreeSet<Digest>>> =
                vec![BTreeMap::new(); n];
            let mut refused_spans_all: Vec<BTreeSet<(u64, u64)>> = vec![BTreeSet::new(); n];
            let mut include_spans_all: Vec<BTreeSet<(u64, u64)>> = Vec::with_capacity(n);
            let mut block_refused: Vec<bool> = vec![false; n];

            for i in 0..n {
                let (open_offset, acc) = ordered[i];
                let disposition = dispositions[i];

                let include_spans: BTreeSet<(u64, u64)> = acc
                    .barriers
                    .iter()
                    .filter(|b| b.kind == BarrierKind::Include && b.lo < b.hi)
                    .map(|b| (b.lo, b.hi))
                    .collect();
                let macro_spans: BTreeSet<(u64, u64)> = acc
                    .barriers
                    .iter()
                    .filter(|b| b.kind == BarrierKind::MacroExpansion && b.lo < b.hi)
                    .map(|b| (b.lo, b.hi))
                    .collect();

                if !include_spans.is_empty() || !macro_spans.is_empty() {
                    let mut stayer_spans: BTreeSet<(u64, u64)> = BTreeSet::new();
                    for s in &direct_stayers[i] {
                        stayer_spans.insert((s.lo, s.hi));
                    }
                    let mut movers_by_span: BTreeMap<(u64, u64), BTreeSet<Digest>> =
                        BTreeMap::new();
                    for mv in &direct_movers[i] {
                        movers_by_span.entry((mv.lo, mv.hi)).or_default().insert(mv.key);
                    }
                    // W1: mixed `#include` at member level -> `refuse(include_split)`.
                    for &(lo, hi) in &include_spans {
                        if stayer_spans.contains(&(lo, hi))
                            && let Some(mvs) = movers_by_span.get(&(lo, hi))
                        {
                            refusal_maps[i]
                                .entry((lo, hi, BlockRefusalKind::IncludeSplit))
                                .or_default()
                                .extend(mvs.iter().copied());
                            refused_spans_all[i].insert((lo, hi));
                        }
                    }
                    // W2: mixed macro invocation at member level -> `refuse(macro_body)`.
                    for &(lo, hi) in &macro_spans {
                        if stayer_spans.contains(&(lo, hi))
                            && let Some(mvs) = movers_by_span.get(&(lo, hi))
                        {
                            refusal_maps[i]
                                .entry((lo, hi, BlockRefusalKind::MacroBody))
                                .or_default()
                                .extend(mvs.iter().copied());
                            refused_spans_all[i].insert((lo, hi));
                        }
                    }
                }

                // MF1 (FR4): one member text read as a stayer and as a mover (several
                // inclusions of one header in one TU, or several observers) that no
                // `#include` or macro barrier explains: no wrap can split one text, so
                // `refuse(include_split)` pinning the movers at that span.
                {
                    let stayer_spans: BTreeSet<(u64, u64)> =
                        direct_stayers[i].iter().map(|s| (s.lo, s.hi)).collect();
                    for mv in &direct_movers[i] {
                        let sp = (mv.lo, mv.hi);
                        if stayer_spans.contains(&sp)
                            && !include_spans.contains(&sp)
                            && !macro_spans.contains(&sp)
                        {
                            refusal_maps[i]
                                .entry((mv.lo, mv.hi, BlockRefusalKind::IncludeSplit))
                                .or_default()
                                .insert(mv.key);
                            refused_spans_all[i].insert(sp);
                        }
                    }
                }

                // N2 & WA2: an owned included file's Mixed block whose root opening is in the
                // includer, OR any non-AllStayers block whose observers disagree on
                // `(namespace_path, in_included_root)`, must refuse `include_split`, pinning
                // the block's subtree movers across every view.
                let any_included_root = acc.views.iter().any(|(_, inc)| *inc);
                let views_disagree = acc.views.len() > 1;
                if (any_included_root && disposition == BlockDisposition::Mixed)
                    || (views_disagree && disposition != BlockDisposition::AllStayers)
                {
                    refusal_maps[i]
                        .entry((open_offset, acc.close_offset, BlockRefusalKind::IncludeSplit))
                        .or_default()
                        .extend(subtree_movers[i].iter().copied());
                    block_refused[i] = true;
                }

                // N3 & MF-A: macro-written braces (`body_lo == open_offset` or
                // `body_hi == close_offset`) on a Mixed block or a root AllMovers block must
                // refuse `macro_body`, recorded on the root opening and pinning the root's
                // subtree movers so the whole block stays intact (`09` §5.3). Not a root
                // AllMovers block whose macro is owned in every reading (WP-175 FR9, from
                // WP-193's review): it is renamed through the macro body's vote (`09` §9.3
                // row 1). A Mixed one is still refused: a wrap there spells the chain the
                // expansion opened, which the fold does not build.
                let owned_movers = disposition == BlockDisposition::AllMovers && acc.owned_macro;
                if (acc.body_lo == open_offset || acc.body_hi == acc.close_offset)
                    && (disposition == BlockDisposition::Mixed
                        || (disposition == BlockDisposition::AllMovers
                            && enclosing[i].is_none()
                            && !owned_movers))
                {
                    let root = root_of[i];
                    let (root_open, root_acc) = ordered[root];
                    refusal_maps[root]
                        .entry((root_open, root_acc.close_offset, BlockRefusalKind::MacroBody))
                        .or_default()
                        .extend(subtree_movers[root].iter().copied());
                    let mut cur = Some(i);
                    while let Some(idx) = cur {
                        block_refused[idx] = true;
                        cur = enclosing[idx];
                    }
                }

                include_spans_all.push(include_spans);
            }

            // MF-E1: refuse `include_split` at the root with the root's subtree movers and
            // write no wrap anywhere in the root's subtree.
            for r in 0..n {
                if nesting_split[r] && root_of[r] == r {
                    let (root_open, root_acc) = ordered[r];
                    refusal_maps[r]
                        .entry((root_open, root_acc.close_offset, BlockRefusalKind::IncludeSplit))
                        .or_default()
                        .extend(subtree_movers[r].iter().copied());
                    for b in 0..n {
                        if root_of[b] == r {
                            block_refused[b] = true;
                        }
                    }
                }
            }

            // MF-E1 / SF-E1: a refusal must pin something or it never converges. A
            // block-level refusal whose pin set is empty (the block holds no mover: it is
            // `Mixed` for a skipped group or for its enclosing `Mixed` opening, or it is
            // empty) cannot be met by pinning:
            // - when the root's subtree holds movers, the refusal is recorded at the root
            //   with them, so the root is kept whole once they are pinned (`09` §5.3);
            // - otherwise the root and every block inside it are kept as they are
            //   (`AllStayers`, skipped groups or not): nothing in their text changes, so a
            //   disagreement of views or of nesting cannot break them.
            let mut keep_whole = vec![false; n];
            for i in 0..n {
                let (open_offset, acc) = ordered[i];
                let empty: Vec<(u64, u64, BlockRefusalKind)> = refusal_maps[i]
                    .iter()
                    .filter(|((lo, hi, _), pins)| {
                        *lo == open_offset && *hi == acc.close_offset && pins.is_empty()
                    })
                    .map(|(k, _)| *k)
                    .collect();
                for key in empty {
                    refusal_maps[i].remove(&key);
                    let r = root_of[i];
                    if subtree_movers[r].is_empty() {
                        keep_whole[r] = true;
                        continue;
                    }
                    let (root_open, root_acc) = ordered[r];
                    refusal_maps[r]
                        .entry((root_open, root_acc.close_offset, key.2))
                        .or_default()
                        .extend(subtree_movers[r].iter().copied());
                    let mut cur = Some(i);
                    while let Some(idx) = cur {
                        block_refused[idx] = true;
                        cur = enclosing[idx];
                    }
                }
            }
            // WP-175 FR10: a unit under `--from` with no unit key (`unkeyed`) moves with its
            // block's text, and nothing can requalify or track its uses: its block, and so
            // its root (a wrap reopens the old name only around stayers, and a renamed
            // ancestor renames it), keeps its name. `refuse(unkeyed_unit)` at the root pins
            // the root's subtree movers, which then stay by the pinned-block rules; with no
            // mover the root is kept whole. The cost is that root block, not the extract.
            let mut unkeyed_roots: BTreeMap<usize, Vec<&UnkeyedUnit>> = BTreeMap::new();
            for i in 0..n {
                if !ordered[i].1.unkeyed.is_empty() {
                    unkeyed_roots
                        .entry(root_of[i])
                        .or_default()
                        .extend(ordered[i].1.unkeyed.iter());
                }
            }
            for (&r, held) in &unkeyed_roots {
                let (root_open, root_acc) = ordered[r];
                if subtree_movers[r].is_empty() {
                    keep_whole[r] = true;
                } else {
                    refusal_maps[r]
                        .entry((root_open, root_acc.close_offset, BlockRefusalKind::UnkeyedUnit))
                        .or_default()
                        .extend(subtree_movers[r].iter().copied());
                    for b in 0..n {
                        if root_of[b] == r {
                            block_refused[b] = true;
                        }
                    }
                }
                unkeyed_blocks += 1;
                for u in held {
                    notes.push(format!(
                        "block {}@{}..{}: refuse(unkeyed_unit): `{}` at {}..{} has no unit key \
                         ({}); the block keeps its name",
                        String::from_utf8_lossy(file),
                        root_open,
                        root_acc.close_offset,
                        u.name,
                        u.lo,
                        u.hi,
                        u.cause
                    ));
                }
            }
            for i in 0..n {
                if keep_whole[root_of[i]] {
                    dispositions[i] = BlockDisposition::AllStayers;
                    block_refused[i] = true;
                }
            }

            for i in 0..n {
                let (open_offset, acc) = ordered[i];
                let disposition = dispositions[i];
                let refusals: Vec<BlockRefusal> = std::mem::take(&mut refusal_maps[i])
                    .into_iter()
                    .map(|((lo, hi, kind), pins)| BlockRefusal {
                        lo,
                        hi,
                        kind,
                        pins: pins.into_iter().collect(),
                    })
                    .collect();

                let runs = if disposition == BlockDisposition::Mixed && !block_refused[i] {
                    let refused_spans = &refused_spans_all[i];
                    let wrappable_stayers: Vec<&MemberUnit> = if refused_spans.is_empty() {
                        direct_stayers[i].clone()
                    } else {
                        direct_stayers[i]
                            .iter()
                            .copied()
                            .filter(|m| !refused_spans.contains(&(m.lo, m.hi)))
                            .collect()
                    };
                    compute_stayer_runs(
                        &wrappable_stayers,
                        &direct_movers[i],
                        &acc.barriers,
                        &include_spans_all[i],
                        &nested_spans[i],
                        file_bytes.as_deref().expect("loaded for mixed block"),
                    )
                } else {
                    Vec::new()
                };
                block_decisions.push(BlockDecision {
                    open_offset,
                    body_lo: acc.body_lo,
                    body_hi: acc.body_hi,
                    close_offset: acc.close_offset,
                    disposition,
                    runs,
                    refusals,
                });
            }
        }

        let mut ext_map: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
        for rule in &mut options.rules {
            let rows = rule
                .finish_file(file, &ctx)
                .map_err(|detail| FoldError::RuleError { rule: rule.name(), detail })?;
            for row in rows {
                if row.kind == 0 {
                    return Err(FoldError::RuleError {
                        rule: rule.name(),
                        detail: "extension row kind 0 is reserved".to_owned(),
                    });
                }
                if ext_map.insert(row.kind, row.payload).is_some() {
                    return Err(FoldError::RuleError {
                        rule: rule.name(),
                        detail: format!("duplicate extension row kind {}", row.kind),
                    });
                }
            }
        }
        let extensions: Vec<FactRow> =
            ext_map.into_iter().map(|(kind, payload)| FactRow { kind, payload }).collect();

        if !block_decisions.is_empty() || !extensions.is_empty() {
            let part = FileBasisPart { file: file.clone(), blocks: block_decisions, extensions };
            let bytes = part.to_bytes();
            let digest = content_digest(&bytes);
            parts_bytes.insert(digest, bytes);
            file_refs.push(BasisFilePartRef { file: file.clone(), part: digest });
            file_parts.insert(file.clone(), part);
        }
    }

    // Root-level basis extensions (SF4).
    let mut root_ext_map: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
    for rule in &mut options.rules {
        let rows = rule
            .finish_root(&ctx)
            .map_err(|detail| FoldError::RuleError { rule: rule.name(), detail })?;
        for row in rows {
            if row.kind == 0 {
                return Err(FoldError::RuleError {
                    rule: rule.name(),
                    detail: "root extension row kind 0 is reserved".to_owned(),
                });
            }
            if root_ext_map.insert(row.kind, row.payload).is_some() {
                return Err(FoldError::RuleError {
                    rule: rule.name(),
                    detail: format!("duplicate root extension row kind {}", row.kind),
                });
            }
        }
        notes.extend(rule.report_notes(&ctx));
    }
    let root_extensions: Vec<FactRow> =
        root_ext_map.into_iter().map(|(kind, payload)| FactRow { kind, payload }).collect();

    let basis = BasisRoot {
        rule: options.rule.clone(),
        policy: options.policy.clone(),
        observers: observers.into_iter().collect(),
        stay_set: stay_digest,
        residents: res_digest,
        pins: pins_digest,
        files: file_refs,
        extensions: root_extensions,
    };
    let root_digest = basis.root_digest();

    Ok(FoldOutput {
        basis,
        root_digest,
        stay_set: stay_part,
        residents: residents_part,
        pins: pins_part,
        file_parts,
        parts_bytes,
        incomplete_observers: incomplete_observers.into_iter().collect(),
        distinct_blobs: blob_counts.len() as u64,
        total_blob_refs,
        fixed_point_steps,
        notes,
        unkeyed_blocks,
    })
}

// ---------------------------------------------------------------------------
// Policy resolution (SF6: normalised signature spelling + O(1) name index)

type Resolved = (BTreeSet<Digest>, BTreeSet<Digest>, Vec<String>);

#[allow(clippy::too_many_lines, reason = "one index, three directive kinds, the SF-I2 unit map")]
fn resolve_policy(
    policy: &Policy,
    entities: &BTreeMap<Digest, EntityInfo>,
    local_entities: &BTreeMap<(Digest, Vec<u8>), EntityInfo>,
) -> Result<Resolved, FoldError> {
    let mut stay = BTreeSet::new();
    let mut moves = BTreeSet::new();
    let mut notes = Vec::new();
    if policy.entries.is_empty() {
        return Ok((stay, moves, notes));
    }

    let need_ns = policy.entries.iter().any(|e| {
        e.kind == PolicyKind::Stay && !e.target.contains('(') && e.target.ends_with("::*")
    });

    // Index observed entities once by normalised full name and (for functions) base name before `(`.
    let mut by_full: HashMap<String, Vec<Digest>> =
        HashMap::with_capacity(entities.len() + local_entities.len());
    let mut by_base: HashMap<String, Vec<Digest>> = HashMap::new();
    let mut by_ns: HashMap<Vec<Vec<u8>>, Vec<Digest>> = HashMap::new();

    let mut index_one = |key: Digest, info: &EntityInfo| {
        let norm = normalise_signature(&info.name);
        // SF-H3 (WP-175 FR8): an entity first declared at block scope (`extern int x;`,
        // `int h();` in a function body) displays unqualified, as clang's qualified name
        // does (`slip_digest::display_name`, which digests depend on, is unchanged), and the
        // merged name is the least observed: index it under its enclosing-namespace-
        // qualified name instead, so `stay legacy::x` names it. SF-I3 (WP-175 FR9): only
        // that name: a bare `stay x` or `moves x` names nothing, even when no other entity
        // is called `x` (`spec/migrate.md` §4.2).
        let base = norm.find('(').map_or(norm.as_str(), |paren| &norm[..paren]);
        let block_first = !base.contains("::") && !info.namespace_path.is_empty();
        if block_first {
            let mut qualified = String::new();
            for seg in &info.namespace_path {
                qualified.push_str(&String::from_utf8_lossy(seg));
                qualified.push_str("::");
            }
            qualified.push_str(&norm);
            let qualified = normalise_signature(&qualified);
            if let Some(paren) = qualified.find('(') {
                by_base.entry(qualified[..paren].to_owned()).or_default().push(key);
            }
            by_full.entry(qualified).or_default().push(key);
        } else {
            if let Some(paren) = norm.find('(') {
                by_base.entry(norm[..paren].to_owned()).or_default().push(key);
            }
            by_full.entry(norm).or_default().push(key);
        }
        if need_ns {
            for len in 1..=info.namespace_path.len() {
                by_ns.entry(info.namespace_path[..len].to_vec()).or_default().push(key);
            }
        }
    };

    for (&key, info) in entities {
        index_one(key, info);
    }
    let mut local_by_key: HashMap<Digest, &EntityInfo> = HashMap::new();
    for ((raw_key, file), info) in local_entities {
        let scoped = local_unit_key(raw_key, file);
        index_one(scoped, info);
        local_by_key.insert(scoped, info);
    }
    let info_of = |k: &Digest| entities.get(k).or_else(|| local_by_key.get(k).copied());
    // SF-I2 (WP-175 FR9): a policy entry naming an entity that no observer saw as its own
    // unit (an anonymous union's member, a member specialisation) applies to the units
    // whose text writes it, and the plan says so. One no observer gave a unit for keeps
    // its own key, which the stay set's unit check refuses (`spec/migrate.md` §4.2).
    let mut to_units = |entry: &PolicyEntry, keys: &[Digest], out: &mut BTreeSet<Digest>| {
        for k in keys {
            match info_of(k) {
                Some(info) if !info.ever_unit && !info.units.is_empty() => {
                    out.extend(info.units.iter().copied());
                    if !entry.target.ends_with("::*") {
                        let units: Vec<String> = info
                            .units
                            .iter()
                            .map(|u| info_of(u).map_or_else(|| u.to_string(), |i| i.name.clone()))
                            .collect();
                        notes.push(format!(
                            "policy: {} {}: `{}` is a member of unit {}; the policy applies to the unit",
                            entry.kind.directive(),
                            entry.target,
                            info.name,
                            units.join(", ")
                        ));
                    }
                }
                _ => {
                    out.insert(*k);
                }
            }
        }
    };

    for entry in &policy.entries {
        match entry.kind {
            PolicyKind::Stay => {
                if !entry.target.contains('(')
                    && let Some(ns_part) = entry.target.strip_suffix("::*")
                {
                    let prefix =
                        parse_namespace_path(ns_part).map_err(FoldError::InvalidOptions)?;
                    if let Some(keys) = by_ns.get(&prefix) {
                        to_units(entry, keys, &mut stay);
                    } else {
                        return Err(FoldError::PolicyNamesNothing { entry: entry.clone() });
                    }
                    continue;
                }
                let norm = normalise_signature(&entry.target);
                let mut matched = false;
                if let Some(keys) = by_full.get(&norm) {
                    to_units(entry, keys, &mut stay);
                    matched = true;
                }
                if !norm.contains('(')
                    && let Some(keys) = by_base.get(&norm)
                {
                    to_units(entry, keys, &mut stay);
                    matched = true;
                }
                if !matched {
                    return Err(FoldError::PolicyNamesNothing { entry: entry.clone() });
                }
            }
            PolicyKind::Moves => {
                let norm = normalise_signature(&entry.target);
                let mut matched = false;
                if let Some(keys) = by_full.get(&norm) {
                    to_units(entry, keys, &mut moves);
                    matched = true;
                }
                if !norm.contains('(')
                    && let Some(keys) = by_base.get(&norm)
                {
                    to_units(entry, keys, &mut moves);
                    matched = true;
                }
                if !matched {
                    return Err(FoldError::PolicyNamesNothing { entry: entry.clone() });
                }
            }
            PolicyKind::AdlHook => {
                // ADL hook names are identifier hooks consulted by S4, not specific entities.
            }
        }
    }

    notes.dedup();
    Ok((stay, moves, notes))
}

/// SF-E3: the `friend_first_declaration` guard (`09` §7 U4). Every primaries link (a
/// friend-first tie or an S7 link) must have both ends on one side once the stay set is at
/// its fixed point. `O(E log V)`.
pub fn check_ties(
    primary_to_dependents: &BTreeMap<Digest, BTreeSet<Digest>>,
    stays: &dyn Fn(&Digest) -> bool,
) -> Result<(), FoldError> {
    for (primary, dependents) in primary_to_dependents {
        let p = stays(primary);
        for dependent in dependents {
            if stays(dependent) != p {
                return Err(FoldError::FriendFirstDeclaration {
                    dependent: *dependent,
                    primary: *primary,
                });
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// S4Adl fold rule and `adl_hold` post-fixpoint guard (`spec/migrate.md` §4.3, F1-ADL §3.3)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnitSide {
    Stay,
    Move,
}

fn unit_side(u: UnitRef, stays: &dyn Fn(&Digest) -> bool) -> UnitSide {
    match u {
        UnitRef::Keyed(k) => {
            if stays(&k) {
                UnitSide::Stay
            } else {
                UnitSide::Move
            }
        }
        UnitRef::Pinned | UnitRef::Fixed => UnitSide::Stay,
    }
}

/// Returns `true` iff `route` is alive under `stays` (`spec/migrate.md` §4.3, F1-ADL §3.3):
/// - `adl_ns(B)`: `σ(found) ∈ σ(B)`
/// - `ord_ns`: `σ(found) = σ(holder)`
/// - `ord_udir(D)`: `σ(found) = σ(D) = σ(holder)`
fn route_is_alive(
    route: &HoldRoute,
    holder: Option<UnitRef>,
    stays: &dyn Fn(&Digest) -> bool,
) -> bool {
    let found_side = unit_side(route.found, stays);
    match &route.kind {
        RouteKind::AdlNs { bringers } => {
            bringers.iter().any(|&b| unit_side(b, stays) == found_side)
        }
        RouteKind::OrdNs => holder.is_some_and(|h| unit_side(h, stays) == found_side),
        RouteKind::OrdUdir { directive } => holder.is_some_and(|h| {
            let d_side = unit_side(*directive, stays);
            let h_side = unit_side(h, stays);
            found_side == d_side && d_side == h_side
        }),
    }
}

fn row_is_alive(row: &HoldRow, stays: &dyn Fn(&Digest) -> bool) -> bool {
    row.routes.iter().any(|r| route_is_alive(r, row.holder, stays))
}

/// Smallest set of moving keyed units to add to the stay set so `route` becomes alive,
/// sorted strictly ascending (`spec/migrate.md` §4.3, F1-ADL §3.3).
fn route_repair(
    route: &HoldRoute,
    holder: Option<UnitRef>,
    stays: &dyn Fn(&Digest) -> bool,
) -> Option<Vec<Digest>> {
    match &route.kind {
        RouteKind::AdlNs { bringers } => {
            if bringers.is_empty() {
                return None;
            }
            match unit_side(route.found, stays) {
                UnitSide::Move => match route.found {
                    UnitRef::Keyed(k) => Some(vec![k]),
                    UnitRef::Pinned | UnitRef::Fixed => None,
                },
                UnitSide::Stay => bringers
                    .iter()
                    .filter_map(|&b| match b {
                        UnitRef::Keyed(k) if !stays(&k) => Some(k),
                        _ => None,
                    })
                    .min()
                    .map(|k| vec![k]),
            }
        }
        RouteKind::OrdNs => {
            let h = holder?;
            let mut movers = BTreeSet::new();
            for u in [route.found, h] {
                if let UnitRef::Keyed(k) = u
                    && !stays(&k)
                {
                    movers.insert(k);
                }
            }
            if movers.is_empty() { None } else { Some(movers.into_iter().collect()) }
        }
        RouteKind::OrdUdir { directive } => {
            let h = holder?;
            let mut movers = BTreeSet::new();
            for u in [route.found, *directive, h] {
                if let UnitRef::Keyed(k) = u
                    && !stays(&k)
                {
                    movers.insert(k);
                }
            }
            if movers.is_empty() { None } else { Some(movers.into_iter().collect()) }
        }
    }
}

fn route_kind_rank(kind: &RouteKind) -> u8 {
    match kind {
        RouteKind::AdlNs { .. } => 0,
        RouteKind::OrdNs => 1,
        RouteKind::OrdUdir { .. } => 2,
    }
}

/// Chooses the repair for a violated `row`: fewest units, ties broken by route order
/// (ADL first) then least key (`spec/migrate.md` §4.3, F1-ADL §3.3).
fn choose_row_repair(row: &HoldRow, stays: &dyn Fn(&Digest) -> bool) -> Option<Vec<Digest>> {
    let mut best: Option<(usize, u8, Vec<Digest>)> = None;
    for route in &row.routes {
        let Some(repair) = route_repair(route, row.holder, stays) else {
            continue;
        };
        let rank = route_kind_rank(&route.kind);
        let cand = (repair.len(), rank, repair);
        let better = match &best {
            None => true,
            Some(cur) => (cand.0, cand.1, &cand.2) < (cur.0, cur.1, &cur.2),
        };
        if better {
            best = Some(cand);
        }
    }
    best.map(|(_, _, keys)| keys)
}

fn sort_hold_rows(rows: &mut Vec<(Vec<u8>, HoldRow)>) {
    rows.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.site.cmp(&b.1.site))
            .then_with(|| a.1.class.cmp(&b.1.class))
            .then_with(|| a.1.routes.cmp(&b.1.routes))
            .then_with(|| a.1.holder.cmp(&b.1.holder))
    });
    rows.dedup();
}

/// One witnessing site for a unit kept by [`S4Adl`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct S4AdlWitness {
    pub file: Vec<u8>,
    pub site: u64,
    pub class: HoldClass,
}

/// Fold rule `S4Adl` (`spec/migrate.md` §4.3, F1-ADL §3.3).
///
/// Reads fact kind 7 (`lookup_holds`). A hold row is a disjunction over its routes:
/// while any route is alive under the current stay set, no unit is added. For each
/// violated row, picks the smallest repair (fewest units, ties broken by ADL-first
/// route order then least key), adds the chosen units with [`StayReason::S4Adl`], and
/// records one canonical witnessing site per stayer for the fold report.
#[derive(Clone, Debug, Default)]
pub struct S4Adl {
    rows: Vec<(Vec<u8>, HoldRow)>,
    sorted: bool,
    witnesses: BTreeMap<Digest, S4AdlWitness>,
}

impl S4Adl {
    /// Creates an empty `S4Adl` fold rule.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the first canonical witnessing site recorded for each unit added by `S4Adl`.
    pub fn witnesses(&self) -> &BTreeMap<Digest, S4AdlWitness> {
        &self.witnesses
    }
}

impl FoldRule for S4Adl {
    fn name(&self) -> &'static str {
        "s4-adl"
    }

    fn fact_kinds(&self) -> &[u64] {
        &[FACT_KIND_LOOKUP_HOLDS]
    }

    fn reset(&mut self) {
        self.rows.clear();
        self.sorted = false;
        self.witnesses.clear();
    }

    fn ingest(
        &mut self,
        file: &[u8],
        kind: u64,
        payload: &[u8],
        _multiplicity: u64,
    ) -> Result<(), String> {
        if kind != FACT_KIND_LOOKUP_HOLDS {
            return Ok(());
        }
        let fact = LookupHoldsFact::from_bytes(payload).map_err(|e| e.to_string())?;
        for row in fact.rows {
            self.rows.push((file.to_vec(), row));
        }
        self.sorted = false;
        Ok(())
    }

    fn step_stay(&mut self, ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String> {
        if self.rows.is_empty() {
            return Ok(Vec::new());
        }
        if !self.sorted {
            sort_hold_rows(&mut self.rows);
            self.sorted = true;
        }
        let stays = |k: &Digest| ctx.stay_set.contains_key(k);
        let mut to_add: BTreeSet<Digest> = BTreeSet::new();
        for (file, row) in &self.rows {
            if row_is_alive(row, &stays) {
                continue;
            }
            if let Some(repair) = choose_row_repair(row, &stays) {
                for key in repair {
                    if !ctx.stay_set.contains_key(&key) {
                        to_add.insert(key);
                        self.witnesses.entry(key).or_insert_with(|| S4AdlWitness {
                            file: file.clone(),
                            site: row.site,
                            class: row.class,
                        });
                    }
                }
            }
        }
        Ok(to_add.into_iter().map(|k| (k, StayReason::S4Adl)).collect())
    }

    fn report_notes(&mut self, ctx: &FoldContext<'_>) -> Vec<String> {
        if self.witnesses.is_empty() {
            return Vec::new();
        }
        let local_names: HashMap<Digest, &str> = ctx
            .local_entities
            .iter()
            .map(|((raw, file), info)| (local_unit_key(raw, file), info.name.as_str()))
            .collect();
        let mut out = Vec::new();
        for (key, w) in &self.witnesses {
            let Some(reasons) = ctx.stay_set.get(key) else {
                continue;
            };
            if !reasons.contains(&StayReason::S4Adl) {
                continue;
            }
            let file_s = String::from_utf8_lossy(&w.file);
            let name = ctx
                .entities
                .get(key)
                .map(|i| i.name.as_str())
                .or_else(|| local_names.get(key).copied());
            let line = match name {
                Some(n) => {
                    format!(
                        "s4_adl: `{n}` ({key}) stays via {} at {file_s}@{}",
                        w.class.name(),
                        w.site
                    )
                }
                None => {
                    format!("s4_adl: {key} stays via {} at {file_s}@{}", w.class.name(), w.site)
                }
            };
            out.push(line);
        }
        out
    }
}

/// Pre-fixpoint unit check for kind 7 `lookup_holds` (`spec/migrate.md` §4.3, WP-226 FR1 F1).
/// Every `UnitRef::Keyed(k)` in `holder`, `found`, `ord_udir.directive`, and `adl_ns.bringers`
/// must satisfy `is_known_unit(&k)`; otherwise fails closed with [`FoldError::UnitUnknown`].
fn check_hold_units(
    rows: &[(Vec<u8>, HoldRow)],
    is_known_unit: &dyn Fn(&Digest) -> bool,
    name_of: &dyn Fn(&Digest) -> Option<String>,
) -> Result<(), FoldError> {
    let check_ref = |u: UnitRef| -> Result<(), FoldError> {
        if let UnitRef::Keyed(k) = u
            && !is_known_unit(&k)
        {
            return Err(FoldError::UnitUnknown { key: k, name: name_of(&k) });
        }
        Ok(())
    };
    for (_, row) in rows {
        if let Some(h) = row.holder {
            check_ref(h)?;
        }
        for route in &row.routes {
            check_ref(route.found)?;
            match &route.kind {
                RouteKind::AdlNs { bringers } => {
                    for &b in bringers {
                        check_ref(b)?;
                    }
                }
                RouteKind::OrdNs => {}
                RouteKind::OrdUdir { directive } => {
                    check_ref(*directive)?;
                }
            }
        }
    }
    Ok(())
}

/// The `adl_hold` post-fixpoint guard (`spec/migrate.md` §4.3, F1-ADL §3.3).
/// Every `lookup_holds` row must have at least one live route once the stay set is at
/// its fixed point; fails closed with [`FoldError::AdlHold`] otherwise.
pub fn check_holds(
    rows: &[(Vec<u8>, HoldRow)],
    stays: &dyn Fn(&Digest) -> bool,
) -> Result<(), FoldError> {
    for (file, row) in rows {
        if !row_is_alive(row, stays) {
            return Err(FoldError::AdlHold {
                file: file.clone(),
                site: row.site,
                class: row.class,
            });
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// M3 stayer runs by file bytes (09 §5.1 M3)

/// MF-E1 (`09` §5.3 `include_split`, `spec/migrate.md` §4.4): the roots of a file whose
/// openings nest differently in different readings of one text. Ascending `ordered` by
/// `open_offset`, `enclosing` its containment parents and `root_of` their roots. A root is
/// flagged when, in its subtree:
///
/// - one member span is a direct member of two different blocks (`namespace v2 {` opened
///   in one reading only, or `v1` in one reading and `v2` in another), and a member at that
///   span stays; or
/// - a direct member of block `i` lies inside the body of another opening `j` (one it does
///   not belong to in the reading that recorded it), and the member stays or `j`'s subtree
///   holds a stayer.
///
/// A span read by every reading as a mover is harmless (no wrap is written there), so it
/// does not flag. `O(M log(M + K) + M · depth)` for `M` members and `K` openings.
fn nesting_split_roots(
    ordered: &[(u64, &BlockAcc)],
    enclosing: &[Option<usize>],
    root_of: &[usize],
    total_stayers: &[usize],
    stays: &dyn Fn(&Digest) -> bool,
) -> Vec<bool> {
    let n = ordered.len();
    let mut flagged = vec![false; n];
    // The innermost opening whose body holds `[lo, hi)`: the last opening that starts
    // before `lo`, or one of its ancestors.
    let innermost = |lo: u64, hi: u64| -> Option<usize> {
        let mut k = ordered.partition_point(|(o, _)| *o < lo).checked_sub(1)?;
        loop {
            let a = ordered[k].1;
            if a.body_lo <= lo && hi <= a.body_hi {
                return Some(k);
            }
            k = enclosing[k]?;
        }
    };
    let mut span_blocks: BTreeMap<(u64, u64), (BTreeSet<usize>, bool)> = BTreeMap::new();
    for (i, &(_, acc)) in ordered.iter().enumerate() {
        for m in &acc.members {
            let st = stays(&m.key);
            let e = span_blocks.entry((m.lo, m.hi)).or_default();
            e.0.insert(i);
            e.1 |= st;
            if let Some(c) = innermost(m.lo, m.hi)
                && c != i
                && (st || total_stayers[c] > 0)
            {
                flagged[root_of[i]] = true;
                flagged[root_of[c]] = true;
            }
        }
    }
    for (blocks, any_stays) in span_blocks.values() {
        if blocks.len() > 1 && *any_stays {
            for &b in blocks {
                flagged[root_of[b]] = true;
            }
        }
    }
    flagged
}

/// Computes maximal adjacent stayer runs inside a `Mixed` namespace opening.
///
/// Two consecutive stayers merge into one run iff:
/// - they share the same range (e.g. multiple units from one all-stayer `#include`
///   or whole-macro invocation), OR
/// - neither is an `#include` run (`09` §5.3: `#include` ends runs and is wrapped
///   alone), no mover, barrier or nested namespace opening lies between them, AND
///   the pre-image file bytes in the gap contain only ASCII whitespace and C++
///   comments (`//…` or `/*…*/`).
///
/// Runs in `O((S + M + B) log(M + B))` by indexing point barriers and merged
/// disjoint obstacle intervals before sweeping stayers.
fn compute_stayer_runs(
    stayers: &[&MemberUnit],
    movers: &[&MemberUnit],
    barriers: &BTreeSet<MemberBarrier>,
    include_spans: &BTreeSet<(u64, u64)>,
    nested_spans: &[(u64, u64)],
    file_bytes: &[u8],
) -> Vec<StayerRun> {
    if stayers.is_empty() {
        return Vec::new();
    }

    // Separate point barriers (`lo == hi`) and non-empty obstacle intervals (`lo < hi`).
    let mut point_barriers: Vec<u64> = Vec::new();
    let mut raw_spans: Vec<(u64, u64)> =
        Vec::with_capacity(movers.len() + barriers.len() + nested_spans.len());
    for mv in movers {
        raw_spans.push((mv.lo, mv.hi));
    }
    for b in barriers {
        if b.lo == b.hi {
            point_barriers.push(b.lo);
        } else {
            raw_spans.push((b.lo, b.hi));
        }
    }
    for &(nlo, nhi) in nested_spans {
        if nlo < nhi {
            raw_spans.push((nlo, nhi));
        }
    }
    point_barriers.sort_unstable();
    point_barriers.dedup();

    raw_spans.sort_unstable();
    let mut span_obstacles: Vec<(u64, u64)> = Vec::with_capacity(raw_spans.len());
    for (lo, hi) in raw_spans {
        if let Some(last) = span_obstacles.last_mut()
            && lo <= last.1
        {
            last.1 = last.1.max(hi);
        } else {
            span_obstacles.push((lo, hi));
        }
    }

    let mut runs: Vec<StayerRun> = Vec::new();
    let mut cur_lo = stayers[0].lo;
    let mut cur_hi = stayers[0].hi;
    let mut cur_is_include = include_spans.contains(&(cur_lo, cur_hi));
    let mut cur_keys: BTreeSet<Digest> = BTreeSet::new();
    cur_keys.insert(stayers[0].key);

    for m in &stayers[1..] {
        let next_is_include = include_spans.contains(&(m.lo, m.hi));
        let merges = if m.lo == cur_lo && m.hi == cur_hi {
            true
        } else if cur_is_include || next_is_include {
            // `09` §5.3: `#include` ends runs and is wrapped as its own unit.
            false
        } else if m.lo <= cur_hi {
            true
        } else {
            let gap_lo = cur_hi;
            let gap_hi = m.lo;
            // O(log N) check for any point barrier in `[gap_lo, gap_hi]`.
            let p_idx = point_barriers.partition_point(|&p| p < gap_lo);
            let point_between = p_idx < point_barriers.len() && point_barriers[p_idx] <= gap_hi;
            // O(log N) check for any non-empty obstacle overlapping `(gap_lo, gap_hi)`.
            let s_idx = span_obstacles.partition_point(|&(_, hi)| hi <= gap_lo);
            let span_between = s_idx < span_obstacles.len() && span_obstacles[s_idx].0 < gap_hi;
            let bytes_ok = if !point_between && !span_between {
                let lo = usize::try_from(gap_lo).unwrap_or(usize::MAX);
                let hi = usize::try_from(gap_hi).unwrap_or(usize::MAX);
                hi <= file_bytes.len() && is_only_ws_and_comments(&file_bytes[lo..hi])
            } else {
                false
            };
            !point_between && !span_between && bytes_ok
        };

        if merges {
            cur_hi = cur_hi.max(m.hi);
            cur_keys.insert(m.key);
        } else {
            runs.push(StayerRun { lo: cur_lo, hi: cur_hi, keys: cur_keys.into_iter().collect() });
            cur_lo = m.lo;
            cur_hi = m.hi;
            cur_is_include = next_is_include;
            cur_keys = BTreeSet::new();
            cur_keys.insert(m.key);
        }
    }
    runs.push(StayerRun { lo: cur_lo, hi: cur_hi, keys: cur_keys.into_iter().collect() });
    runs
}

/// Returns `true` iff `slice` consists solely of ASCII whitespace and C++ comments.
pub fn is_only_ws_and_comments(slice: &[u8]) -> bool {
    let mut i = 0;
    while i < slice.len() {
        match slice[i] {
            b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c => {
                i += 1;
            }
            b'/' if i + 1 < slice.len() && slice[i + 1] == b'/' => {
                i += 2;
                while i < slice.len() && slice[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < slice.len() && slice[i + 1] == b'*' => {
                i += 2;
                let mut closed = false;
                while i + 1 < slice.len() {
                    if slice[i] == b'*' && slice[i + 1] == b'/' {
                        i += 2;
                        closed = true;
                        break;
                    }
                    i += 1;
                }
                if !closed {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

// ---------------------------------------------------------------------------
// `basis_stale` check & reduce-with-basis gate (WP-175 decision 6)

/// Why a round's folded facts or shards disagree with the basis it planned under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BasisStale {
    /// An observer recorded in the basis is absent (or has no shard/facts) in this round.
    ObserverMissing { observer: Digest },
    /// An observer in this round's shards is not in the basis.
    ObserverExtra { observer: Digest },
    /// An observer's preprocessing did not complete (`Facts.pp_complete == false`).
    PreprocessingIncomplete { observer: Digest },
    /// An observer's shard has no section 41 (`consulted`) and must be re-mapped.
    ConsultedMissing { observer: Digest },
    /// An observer's shard was planned under a different/older basis (`consulted.basis`)
    /// that is not known unchanged for its consulted entries and must be re-mapped.
    ConsultedBasisMismatch { observer: Digest, shard_basis: Digest, expected_basis: Digest },
    /// The folded basis differs from the named basis; `first_diff` names the first difference.
    ContentDiffers { first_diff: String },
}

impl fmt::Display for BasisStale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BasisStale::ObserverMissing { observer } => {
                write!(f, "basis_stale: observer {observer} in basis is missing from round")
            }
            BasisStale::ObserverExtra { observer } => {
                write!(f, "basis_stale: observer {observer} in round is not in basis")
            }
            BasisStale::PreprocessingIncomplete { observer } => {
                write!(f, "basis_stale: observer {observer} did not complete preprocessing")
            }
            BasisStale::ConsultedMissing { observer } => {
                write!(f, "basis_stale: observer {observer} shard has no consulted section")
            }
            BasisStale::ConsultedBasisMismatch { observer, shard_basis, expected_basis } => {
                write!(
                    f,
                    "basis_stale: observer {observer} planned under basis {shard_basis}, \
                     expected {expected_basis}"
                )
            }
            BasisStale::ContentDiffers { first_diff } => {
                write!(f, "basis_stale: {first_diff}")
            }
        }
    }
}

/// Result of checking a round against a named basis.
#[derive(Debug)]
pub enum BasisCheckOutcome {
    /// The round's fold matches `expected` exactly; edit-set reduction may proceed.
    Fresh(Box<FoldOutput>),
    /// The basis is stale; reduce yields **no edit set**.
    Stale(BasisStale),
}

/// Checks whether the round's shards reproduce `expected` (`WP-175` decision 6,
/// SF5) while opening each shard exactly once.
///
/// Yields `BasisCheckOutcome::Stale` (no edit set) when:
/// - (a) the fold differs (`basis_stale: <first differing entry>`),
/// - (b) the shards do not cover exactly `expected.observers`,
/// - (c) any observer's preprocessing did not complete, or
/// - (d) any observer lacks section 41 (`consulted`) or was planned under a
///   different basis (`consulted.basis != expected.root_digest()`).
pub fn verify_basis(
    expected: &BasisRoot,
    expected_loader: &dyn BasisPartLoader,
    shards: &dyn Shards,
    blobs: &dyn BlobStore,
    files: &dyn FileSource,
    options: &mut FoldOptions,
) -> Result<BasisCheckOutcome, FoldError> {
    let no_prior: BTreeMap<Digest, (&BasisRoot, &dyn BasisPartLoader)> = BTreeMap::new();
    verify_basis_with_prior(expected, expected_loader, &no_prior, shards, blobs, files, options)
}

/// Like [`verify_basis`], additionally permitting a reused shard whose
/// `consulted.basis` names an older basis in `prior_bases` **iff** none of its
/// consulted keys changed between that older basis and `expected`. A shard
/// planned under an older basis whose consulted keys intersect the changed set
/// — or any shard lacking section 41 — is rejected (`BasisCheckOutcome::Stale`).
///
/// Opens each shard in `shards` at most once.
#[allow(
    clippy::too_many_lines,
    reason = "single-pass shard check covering observer set, preprocessing, section 41 and fold"
)]
pub fn verify_basis_with_prior(
    expected: &BasisRoot,
    expected_loader: &dyn BasisPartLoader,
    prior_bases: &BTreeMap<Digest, (&BasisRoot, &dyn BasisPartLoader)>,
    shards: &dyn Shards,
    blobs: &dyn BlobStore,
    files: &dyn FileSource,
    options: &mut FoldOptions,
) -> Result<BasisCheckOutcome, FoldError> {
    validate_options(options)?;
    let expected_id = expected.root_digest();

    // Single pass over shards: open each shard ONCE, checking observer errors (`09` §3.1),
    // observer coverage, facts section, preprocessing completeness and section 41 (`consulted`).
    let mut observers: BTreeSet<Digest> = BTreeSet::new();
    let mut incomplete_observers: BTreeSet<Digest> = BTreeSet::new();
    let mut blob_counts: BTreeMap<Digest, (u64, u32)> = BTreeMap::new();
    let mut observer_blobs: Vec<Vec<u32>> = Vec::with_capacity(shards.len());
    let mut errored_observers: Vec<ObserverError> = Vec::new();
    let mut next_blob_idx: u32 = 0;
    let mut total_blob_refs: u64 = 0;
    let mut consulted_missing: Option<Digest> = None;
    let mut consulted_mismatch: Option<(Digest, Digest)> = None;
    let mut prior_diff_cache: HashMap<Digest, BTreeSet<Digest>> = HashMap::new();

    for i in 0..shards.len() {
        let obs = shards.observer(i);
        let raw = shards.open(i).map_err(|detail| FoldError::BadShard { observer: obs, detail })?;
        let Some(bytes) = raw else {
            if expected.observers.binary_search(&obs).is_ok() {
                return Ok(BasisCheckOutcome::Stale(BasisStale::ObserverMissing { observer: obs }));
            }
            return Err(FoldError::MissingObserver {
                observer: obs,
                detail: "no shard present".to_owned(),
            });
        };
        let shard = Shard::from_bytes(&bytes)
            .map_err(|e| FoldError::BadShard { observer: obs, detail: e.to_string() })?;
        if shard.observer != obs {
            return Err(FoldError::BadShard {
                observer: obs,
                detail: format!("shard header names observer {}", shard.observer),
            });
        }
        if shard.phase != Phase::Map {
            return Err(FoldError::BadShard {
                observer: obs,
                detail: "shard phase is not map".to_owned(),
            });
        }
        if shard.outcome.status != Status::Ok || shard.outcome.errors > 0 {
            let file = observer_error_file(shards, i, &shard, obs);
            errored_observers.push(ObserverError {
                observer: obs,
                file,
                errors: shard.outcome.errors,
                first_error: shard.outcome.message,
            });
            continue;
        }
        let Some(facts) = shard.facts else {
            if expected.observers.binary_search(&obs).is_ok() {
                return Ok(BasisCheckOutcome::Stale(BasisStale::ObserverMissing { observer: obs }));
            }
            return Err(FoldError::MissingObserver {
                observer: obs,
                detail: "shard has no facts section".to_owned(),
            });
        };
        if facts.rule != options.rule {
            return Err(FoldError::RuleMismatch { observer: obs });
        }
        if !observers.insert(obs) {
            return Err(FoldError::BadShard {
                observer: obs,
                detail: "duplicate observer in shard list".to_owned(),
            });
        }
        if facts.pp_complete {
            // Check section 41 (`consulted`) and `consulted.basis` (SF5).
            match shard.consulted {
                None => {
                    if consulted_missing.is_none() {
                        consulted_missing = Some(obs);
                    }
                }
                Some(c) if c.basis == expected_id => {}
                Some(c) => {
                    let reused_valid = if let Some(&(old_root, old_loader)) =
                        prior_bases.get(&c.basis)
                    {
                        let changed = match prior_diff_cache.entry(c.basis) {
                            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                            std::collections::hash_map::Entry::Vacant(e) => {
                                let diff = changed_basis_entries(
                                    old_root,
                                    old_loader,
                                    expected,
                                    expected_loader,
                                )
                                .map_err(|detail| FoldError::BadShard { observer: obs, detail })?;
                                e.insert(diff)
                            }
                        };
                        !c.keys.iter().any(|k| changed.contains(k))
                    } else {
                        false
                    };
                    if !reused_valid && consulted_mismatch.is_none() {
                        consulted_mismatch = Some((obs, c.basis));
                    }
                }
            }
        } else {
            incomplete_observers.insert(obs);
        }
        let mut obs_ids = Vec::with_capacity(facts.blobs.len());
        for b in facts.blobs {
            let entry = blob_counts.entry(b).or_insert_with(|| {
                let id = next_blob_idx;
                next_blob_idx = next_blob_idx.saturating_add(1);
                (0, id)
            });
            entry.0 += 1;
            obs_ids.push(entry.1);
            total_blob_refs += 1;
        }
        observer_blobs.push(obs_ids);
    }

    if !errored_observers.is_empty() {
        errored_observers
            .sort_by(|a, b| a.file.cmp(&b.file).then_with(|| a.observer.cmp(&b.observer)));
        return Err(FoldError::ObserverErrors { observers: errored_observers });
    }

    // Check (b): exact observer coverage.
    for &obs in &expected.observers {
        if !observers.contains(&obs) {
            return Ok(BasisCheckOutcome::Stale(BasisStale::ObserverMissing { observer: obs }));
        }
    }
    for &obs in &observers {
        if expected.observers.binary_search(&obs).is_err() {
            return Ok(BasisCheckOutcome::Stale(BasisStale::ObserverExtra { observer: obs }));
        }
    }

    // Check (c): incomplete preprocessing in any observer.
    if let Some(&observer) = incomplete_observers.first() {
        return Ok(BasisCheckOutcome::Stale(BasisStale::PreprocessingIncomplete { observer }));
    }

    // Check (d) (SF5): section 41 present and valid for `expected`.
    if let Some(observer) = consulted_missing {
        return Ok(BasisCheckOutcome::Stale(BasisStale::ConsultedMissing { observer }));
    }
    if let Some((observer, shard_basis)) = consulted_mismatch {
        return Ok(BasisCheckOutcome::Stale(BasisStale::ConsultedBasisMismatch {
            observer,
            shard_basis,
            expected_basis: expected_id,
        }));
    }

    // Fold the round's facts without re-opening any shard.
    let summary = Pass1Summary {
        observers,
        incomplete_observers,
        blob_counts,
        observer_blobs,
        total_blob_refs,
    };
    let folded = fold_from_summary(summary, blobs, files, options)?;

    // Check (a): compare folded basis with expected basis.
    if folded.root_digest == expected_id {
        return Ok(BasisCheckOutcome::Fresh(Box::new(folded)));
    }

    let first_diff =
        first_basis_diff(expected, expected_loader, &folded.basis, &folded.parts_bytes);
    Ok(BasisCheckOutcome::Stale(BasisStale::ContentDiffers { first_diff }))
}

fn first_basis_diff(
    old_root: &BasisRoot,
    old_loader: &dyn BasisPartLoader,
    new_root: &BasisRoot,
    new_loader: &dyn BasisPartLoader,
) -> String {
    if old_root.rule != new_root.rule {
        return "rule differs".to_owned();
    }
    if old_root.policy != new_root.policy {
        return "policy differs".to_owned();
    }
    if old_root.observers != new_root.observers {
        return "observer list differs".to_owned();
    }
    if old_root.stay_set != new_root.stay_set {
        if let (Ok(ob), Ok(nb)) =
            (old_loader.load_part(&old_root.stay_set), new_loader.load_part(&new_root.stay_set))
            && let (Ok(os), Ok(ns)) = (StaySetPart::from_bytes(&ob), StaySetPart::from_bytes(&nb))
        {
            let all_keys: BTreeSet<Digest> =
                os.entries.iter().chain(ns.entries.iter()).map(|e| e.key).collect();
            for k in all_keys {
                if os.get(&k) != ns.get(&k) {
                    return format!("stay_set entry {k} differs");
                }
            }
            if os.kept != ns.kept {
                return "stay_set kept list differs".to_owned();
            }
            if os.local_kept != ns.local_kept {
                return "stay_set local_kept list differs".to_owned();
            }
        }
        return "stay_set part differs".to_owned();
    }
    if old_root.residents != new_root.residents {
        if let (Ok(ob), Ok(nb)) =
            (old_loader.load_part(&old_root.residents), new_loader.load_part(&new_root.residents))
            && let (Ok(or), Ok(nr)) =
                (ResidentsPart::from_bytes(&ob), ResidentsPart::from_bytes(&nb))
        {
            let all: BTreeSet<Digest> =
                or.existing.iter().chain(nr.existing.iter()).copied().collect();
            for k in all {
                if (or.existing.binary_search(&k).is_ok())
                    != (nr.existing.binary_search(&k).is_ok())
                {
                    return format!("resident {k} differs");
                }
            }
            let all_local: BTreeSet<&LocalResident> =
                or.existing_local.iter().chain(nr.existing_local.iter()).collect();
            for lr in all_local {
                if (or.existing_local.binary_search(lr).is_ok())
                    != (nr.existing_local.binary_search(lr).is_ok())
                {
                    return format!(
                        "local resident {} in {} differs",
                        lr.key,
                        String::from_utf8_lossy(&lr.file)
                    );
                }
            }
        }
        return "residents part differs".to_owned();
    }
    if old_root.pins != new_root.pins {
        return "pins part differs".to_owned();
    }
    let all_files: BTreeSet<&[u8]> =
        old_root.files.iter().chain(new_root.files.iter()).map(|f| f.file.as_slice()).collect();
    for file in all_files {
        let op = old_root.file_part(file);
        let np = new_root.file_part(file);
        if op != np {
            return format!("file {} basis part differs", String::from_utf8_lossy(file));
        }
    }
    if old_root.extensions != new_root.extensions {
        let all_kinds: BTreeSet<u64> =
            old_root.extensions.iter().chain(new_root.extensions.iter()).map(|e| e.kind).collect();
        for kind in all_kinds {
            if old_root.extension(kind) != new_root.extension(kind) {
                return format!("root extension kind {kind} differs");
            }
        }
        return "root extensions differ".to_owned();
    }
    "basis digest differs".to_owned()
}

// ---------------------------------------------------------------------------
// Consulted-entry diff & observer remapping (WP-175 decision 7)

/// Computes the set of consulted-entry digests whose value changed between
/// `old_root` and `new_root`.
#[allow(
    clippy::too_many_lines,
    reason = "diffs stay-set, residents, pins, file blocks, and extensions across two bases"
)]
pub fn changed_basis_entries(
    old_root: &BasisRoot,
    old_loader: &dyn BasisPartLoader,
    new_root: &BasisRoot,
    new_loader: &dyn BasisPartLoader,
) -> Result<BTreeSet<Digest>, String> {
    let mut changed = BTreeSet::new();

    if old_root.stay_set != new_root.stay_set {
        let old_s = load_stay(old_loader, &old_root.stay_set)?;
        let new_s = load_stay(new_loader, &new_root.stay_set)?;
        let all_keys: BTreeSet<Digest> =
            old_s.entries.iter().chain(new_s.entries.iter()).map(|e| e.key).collect();
        for k in all_keys {
            if old_s.get(&k) != new_s.get(&k) {
                changed.insert(consult_stay_key(&k));
            }
        }
        let all_lk: BTreeSet<LocalResident> =
            old_s.local_kept.iter().chain(new_s.local_kept.iter()).cloned().collect();
        for lr in all_lk {
            if (old_s.local_kept.binary_search(&lr).is_ok())
                != (new_s.local_kept.binary_search(&lr).is_ok())
            {
                changed.insert(consult_stay_key(&local_unit_key(&lr.key, &lr.file)));
            }
        }
    }

    if old_root.residents != new_root.residents {
        let old_r = load_residents(old_loader, &old_root.residents)?;
        let new_r = load_residents(new_loader, &new_root.residents)?;
        let all_pub: BTreeSet<Digest> =
            old_r.existing.iter().chain(new_r.existing.iter()).copied().collect();
        for k in all_pub {
            if (old_r.existing.binary_search(&k).is_ok())
                != (new_r.existing.binary_search(&k).is_ok())
            {
                changed.insert(consult_resident_key(&k));
            }
        }
        let all_local: BTreeSet<LocalResident> =
            old_r.existing_local.iter().chain(new_r.existing_local.iter()).cloned().collect();
        for lr in all_local {
            if (old_r.existing_local.binary_search(&lr).is_ok())
                != (new_r.existing_local.binary_search(&lr).is_ok())
            {
                changed.insert(consult_resident_local_key(&lr.key, &lr.file));
            }
        }
    }

    if old_root.pins != new_root.pins {
        let old_p = load_pins(old_loader, &old_root.pins)?;
        let new_p = load_pins(new_loader, &new_root.pins)?;
        let all_pins: BTreeSet<Digest> =
            old_p.pins.iter().chain(new_p.pins.iter()).copied().collect();
        for k in all_pins {
            if (old_p.pins.binary_search(&k).is_ok()) != (new_p.pins.binary_search(&k).is_ok()) {
                changed.insert(consult_pin_key(&k));
            }
        }
    }

    let all_files: BTreeSet<&[u8]> =
        old_root.files.iter().chain(new_root.files.iter()).map(|f| f.file.as_slice()).collect();
    for file in all_files {
        let op = old_root.file_part(file);
        let np = new_root.file_part(file);
        if op == np {
            continue;
        }
        let old_fp = op.map(|d| load_file_part(old_loader, &d)).transpose()?;
        let new_fp = np.map(|d| load_file_part(new_loader, &d)).transpose()?;

        let mut offsets: BTreeSet<u64> = BTreeSet::new();
        if let Some(fp) = &old_fp {
            offsets.extend(fp.blocks.iter().map(|b| b.open_offset));
        }
        if let Some(fp) = &new_fp {
            offsets.extend(fp.blocks.iter().map(|b| b.open_offset));
        }
        for off in offsets {
            let ob = old_fp.as_ref().and_then(|fp| fp.block(off));
            let nb = new_fp.as_ref().and_then(|fp| fp.block(off));
            if ob != nb {
                changed.insert(consult_block_key(file, off));
            }
        }

        let mut ext_kinds: BTreeSet<u64> = BTreeSet::new();
        if let Some(fp) = &old_fp {
            ext_kinds.extend(fp.extensions.iter().map(|e| e.kind));
        }
        if let Some(fp) = &new_fp {
            ext_kinds.extend(fp.extensions.iter().map(|e| e.kind));
        }
        for kind in ext_kinds {
            let oe = old_fp.as_ref().and_then(|fp| fp.extension(kind));
            let ne = new_fp.as_ref().and_then(|fp| fp.extension(kind));
            if oe != ne {
                changed.insert(consult_file_ext_key(file, kind));
            }
        }
    }

    if old_root.extensions != new_root.extensions {
        let all_kinds: BTreeSet<u64> =
            old_root.extensions.iter().chain(new_root.extensions.iter()).map(|e| e.kind).collect();
        for kind in all_kinds {
            if old_root.extension(kind) != new_root.extension(kind) {
                changed.insert(consult_root_ext_key(kind));
            }
        }
    }

    Ok(changed)
}

/// Returns the sorted list of observers whose consulted-entry list intersects
/// the entries that changed between `old_root` and `new_root` (`WP-175`
/// decision 7).
///
/// An observer whose `Consulted.basis` is not `old_root.root_digest()` is also
/// included (it did not plan under `old_root`).
pub fn observers_to_remap(
    old_root: &BasisRoot,
    old_loader: &dyn BasisPartLoader,
    new_root: &BasisRoot,
    new_loader: &dyn BasisPartLoader,
    consulted: &[(Digest, Consulted)],
) -> Result<Vec<Digest>, String> {
    let old_id = old_root.root_digest();
    let changed = changed_basis_entries(old_root, old_loader, new_root, new_loader)?;
    let mut remap: BTreeSet<Digest> = BTreeSet::new();
    for (observer, c) in consulted {
        if c.basis != old_id || c.keys.iter().any(|k| changed.contains(k)) {
            remap.insert(*observer);
        }
    }
    Ok(remap.into_iter().collect())
}

fn load_stay(loader: &dyn BasisPartLoader, digest: &Digest) -> Result<StaySetPart, String> {
    let bytes = loader.load_part(digest)?;
    if content_digest(&bytes) != *digest {
        return Err(format!("stay_set part {digest} hash mismatch"));
    }
    StaySetPart::from_bytes(&bytes).map_err(|e| format!("stay_set part: {e}"))
}

fn load_residents(loader: &dyn BasisPartLoader, digest: &Digest) -> Result<ResidentsPart, String> {
    let bytes = loader.load_part(digest)?;
    if content_digest(&bytes) != *digest {
        return Err(format!("residents part {digest} hash mismatch"));
    }
    ResidentsPart::from_bytes(&bytes).map_err(|e| format!("residents part: {e}"))
}

fn load_pins(loader: &dyn BasisPartLoader, digest: &Digest) -> Result<PinsPart, String> {
    let bytes = loader.load_part(digest)?;
    if content_digest(&bytes) != *digest {
        return Err(format!("pins part {digest} hash mismatch"));
    }
    PinsPart::from_bytes(&bytes).map_err(|e| format!("pins part: {e}"))
}

fn load_file_part(loader: &dyn BasisPartLoader, digest: &Digest) -> Result<FileBasisPart, String> {
    let bytes = loader.load_part(digest)?;
    if content_digest(&bytes) != *digest {
        return Err(format!("file basis part {digest} hash mismatch"));
    }
    FileBasisPart::from_bytes(&bytes).map_err(|e| format!("file basis part: {e}"))
}
