//! Namespace migration fold engine, `basis_stale` check and consulted-entry
//! invalidation (`spec/migrate.md` §4–§6, work package WP-175).
//!
//! Pure over model types: no Kiln dependency. Streams map shards one at a time,
//! counts fact-blob multiplicities, reads each distinct blob once in sorted
//! content-digest order, runs the fixed-point stay-set loop (S1, S2, S3, S6,
//! S7 plus pluggable [`FoldRule`]s), computes block dispositions (M1–M3) and
//! file-byte stayer runs, and emits the canonical content-addressed basis.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    BasisFilePartRef, BasisPartLoader, BasisRoot, BlockDecision, BlockDisposition, Consulted,
    DefinedFact, ExistingEntry, ExistingFact, FACT_KIND_DEFINED, FACT_KIND_EXISTING,
    FACT_KIND_MEMBERS, FACT_KIND_OWNERSHIP, FACT_KIND_PRIMARIES, FactBlob, FactRow, FileBasisPart,
    LocalResident, MemberBarrier, MemberUnit, MembersFact, MigrateRule, OwnershipFact, PinsPart,
    Policy, PolicyEntry, PolicyKind, PrimariesFact, ResidentsPart, StayEntry, StayReason,
    StaySetPart, StayerRun, consult_block_key, consult_file_ext_key, consult_pin_key,
    consult_resident_key, consult_resident_local_key, consult_stay_key, parse_namespace_path,
};
use slip_model::{Phase, Shard};

use crate::Shards;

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
}

/// Read-only view of fold state passed to each [`FoldRule`] during the
/// fixed-point stay-set loop and per-file finalisation.
#[derive(Debug)]
pub struct FoldContext<'a> {
    pub rule: &'a MigrateRule,
    pub policy: &'a Policy,
    pub stay_set: &'a BTreeMap<Digest, BTreeSet<StayReason>>,
    pub entities: &'a BTreeMap<Digest, EntityInfo>,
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

    /// Optional per-file basis extension rows emitted into `FileBasisPart::extensions`
    /// once the stay set has converged.
    fn finish_file(
        &mut self,
        _file: &[u8],
        _ctx: &FoldContext<'_>,
    ) -> Result<Vec<FactRow>, String> {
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
}

impl fmt::Debug for FoldOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.rules.iter().map(|r| r.name()).collect();
        f.debug_struct("FoldOptions")
            .field("rule", &self.rule)
            .field("policy", &self.policy)
            .field("pins", &self.pins)
            .field("rules", &names)
            .finish()
    }
}

impl FoldOptions {
    /// Creates options with no policy, no pins and no extra rules.
    pub fn new(rule: MigrateRule) -> Self {
        FoldOptions { rule, policy: Policy::empty(), pins: Vec::new(), rules: Vec::new() }
    }
}

/// Errors returned by [`fold`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FoldError {
    /// Invalid migration rule or policy in `FoldOptions`.
    InvalidOptions(String),
    /// An observer in the plan has no shard (`None`) or no `facts` section.
    MissingObserver { observer: Digest, detail: String },
    /// A shard could not be read or decoded, or its header disagreed with the plan.
    BadShard { observer: Digest, detail: String },
    /// A shard's `facts.rule` disagrees with `FoldOptions::rule`.
    RuleMismatch { observer: Digest },
    /// A referenced fact blob is absent, corrupted, or fails hash/format checks.
    BadBlob { blob: Digest, detail: String },
    /// A policy entry named no entity observed in any shard (`WP-175` decision 8).
    PolicyNamesNothing { entry: PolicyEntry },
    /// A pluggable [`FoldRule`] returned an error.
    RuleError { rule: &'static str, detail: String },
    /// A file read from [`FileSource`] failed.
    FileRead { file: Vec<u8>, detail: String },
}

impl fmt::Display for FoldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FoldError::InvalidOptions(s) => write!(f, "fold: invalid options: {s}"),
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
            FoldError::PolicyNamesNothing { entry } => write!(
                f,
                "policy: `{} {}` names no entity in any observer",
                entry.kind.directive(),
                entry.target
            ),
            FoldError::RuleError { rule, detail } => write!(f, "fold rule `{rule}`: {detail}"),
            FoldError::FileRead { file, detail } => {
                write!(f, "fold: reading {}: {detail}", String::from_utf8_lossy(file))
            }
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
}

// ---------------------------------------------------------------------------
// Internal accumulator for one namespace block

struct BlockAcc {
    body_lo: u64,
    body_hi: u64,
    close_offset: u64,
    members: BTreeSet<MemberUnit>,
    barriers: BTreeSet<MemberBarrier>,
    has_skipped_group: bool,
}

// ---------------------------------------------------------------------------
// Fold engine

/// Folds the raw facts of every observer in `shards` into a canonical basis
/// (`spec/migrate.md` §4).
///
/// Shards are streamed one by one and dropped immediately; each distinct fact
/// blob is fetched and decoded once in ascending content-digest order.
#[allow(
    clippy::too_many_lines,
    reason = "streaming fold passes over shards, blobs, fixed-point stay set and basis parts"
)]
pub fn fold(
    shards: &dyn Shards,
    blobs: &dyn BlobStore,
    files: &dyn FileSource,
    options: &mut FoldOptions,
) -> Result<FoldOutput, FoldError> {
    if let Err(e) = options.rule.validate() {
        return Err(FoldError::InvalidOptions(e.to_owned()));
    }
    if let Err((i, e)) = options.policy.validate() {
        return Err(FoldError::InvalidOptions(format!("policy[{i}]: {e}")));
    }

    // Pass 1: stream shards one by one, collecting observer set and distinct blob multiplicities.
    let mut observers: BTreeSet<Digest> = BTreeSet::new();
    let mut incomplete_observers: BTreeSet<Digest> = BTreeSet::new();
    let mut blob_counts: BTreeMap<Digest, u64> = BTreeMap::new();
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
        for b in facts.blobs {
            *blob_counts.entry(b).or_insert(0) += 1;
            total_blob_refs += 1;
        }
        // `shard` drops here — memory stays O(distinct blobs + entities), not O(observers).
    }

    // Pass 2: read each distinct blob once in ascending content-digest order.
    let mut entities: BTreeMap<Digest, EntityInfo> = BTreeMap::new();
    let mut all_defined: BTreeSet<Digest> = BTreeSet::new();
    let mut all_declared_only: BTreeSet<Digest> = BTreeSet::new();
    let mut blocks_by_file: BTreeMap<Vec<u8>, BTreeMap<u64, BlockAcc>> = BTreeMap::new();
    let mut primary_to_dependents: BTreeMap<Digest, BTreeSet<Digest>> = BTreeMap::new();
    let mut residents: BTreeMap<Digest, ExistingEntry> = BTreeMap::new();
    let mut local_residents: BTreeMap<(Digest, Vec<u8>), ExistingEntry> = BTreeMap::new();
    let mut touched_files: BTreeSet<Vec<u8>> = BTreeSet::new();

    for (&blob_id, &multiplicity) in &blob_counts {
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
                            });
                    }
                }
                FACT_KIND_DEFINED => {
                    let fact = DefinedFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob { blob: blob_id, detail: format!("defined row: {e}") }
                    })?;
                    all_defined.extend(fact.defined);
                    all_declared_only.extend(fact.declared_only);
                }
                FACT_KIND_MEMBERS => {
                    let fact = MembersFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob { blob: blob_id, detail: format!("members row: {e}") }
                    })?;
                    let file_blocks = blocks_by_file.entry(blob.file.clone()).or_default();
                    for op in fact.openings {
                        let acc = file_blocks.entry(op.open_offset).or_insert_with(|| BlockAcc {
                            body_lo: op.body_lo,
                            body_hi: op.body_hi,
                            close_offset: op.close_offset,
                            members: BTreeSet::new(),
                            barriers: BTreeSet::new(),
                            has_skipped_group: false,
                        });
                        if acc.body_lo != op.body_lo
                            || acc.body_hi != op.body_hi
                            || acc.close_offset != op.close_offset
                        {
                            return Err(FoldError::BadBlob {
                                blob: blob_id,
                                detail: format!(
                                    "conflicting block bounds at {}:{}",
                                    String::from_utf8_lossy(&blob.file),
                                    op.open_offset
                                ),
                            });
                        }
                        acc.members.extend(op.members);
                        acc.barriers.extend(op.barriers);
                        acc.has_skipped_group |= op.has_skipped_group;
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

    // Pass 3: resolve policy entries against observed entities.
    let (policy_stay, policy_moves) = resolve_policy(&options.policy, &entities, &residents)?;

    // Pass 4: compute stay set to a fixed point (S1, S2, S3, S6, S7 + pluggable rules).
    let mut stay_set: BTreeMap<Digest, BTreeSet<StayReason>> = BTreeMap::new();

    // S1: dependency entity in any observer.
    for (key, info) in &entities {
        if info.ever_dependency {
            stay_set.entry(*key).or_default().insert(StayReason::S1Dependency);
        }
    }
    // S2: declared in owned code and defined in no observer (unless policy `moves`).
    for key in &all_declared_only {
        if !all_defined.contains(key) && !policy_moves.contains(key) {
            stay_set.entry(*key).or_default().insert(StayReason::S2DeclaredOnly);
        }
    }
    // S3: policy `stay` and `stay-namespace`.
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

    // Fixed-point loop: S7 + pluggable rules.
    let mut fixed_point_steps: u64 = 0;
    loop {
        fixed_point_steps += 1;
        let mut additions: Vec<(Digest, StayReason)> = Vec::new();

        // S7: anything tied to a primary that currently stays also stays.
        for (primary, dependents) in &primary_to_dependents {
            if stay_set.contains_key(primary) {
                for dep in dependents {
                    if !stay_set.get(dep).is_some_and(|rs| rs.contains(&StayReason::S7Primary)) {
                        additions.push((*dep, StayReason::S7Primary));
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
        }
        if !changed {
            break;
        }
    }

    // Pass 5: build canonical parts and root.
    let mut entries_vec: Vec<StayEntry> = Vec::with_capacity(stay_set.len());
    let mut kept_vec: Vec<Digest> = Vec::new();
    for (key, reasons) in &stay_set {
        let reasons_list: Vec<StayReason> = reasons.iter().copied().collect();
        // `09` §4: `kept` is the stay set minus entities that are dependency in every observer.
        let dep_in_every_observer =
            entities.get(key).is_some_and(|info| info.ever_dependency && !info.ever_owned)
                && reasons_list.as_slice() == [StayReason::S1Dependency];
        if !dep_in_every_observer {
            kept_vec.push(*key);
        }
        entries_vec.push(StayEntry { key: *key, reasons: reasons_list });
    }
    let stay_part = StaySetPart { entries: entries_vec, kept: kept_vec };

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

    // Per-file parts: block dispositions + M3 runs + pluggable extensions.
    let mut file_parts: BTreeMap<Vec<u8>, FileBasisPart> = BTreeMap::new();
    let mut file_refs: Vec<BasisFilePartRef> = Vec::new();
    let ctx = FoldContext {
        rule: &options.rule,
        policy: &options.policy,
        stay_set: &stay_set,
        entities: &entities,
        residents: &residents,
        local_residents: &local_residents,
    };

    for file in &touched_files {
        let mut block_decisions: Vec<BlockDecision> = Vec::new();
        if let Some(blocks) = blocks_by_file.get(file) {
            let file_bytes = files
                .read_file(file)
                .map_err(|detail| FoldError::FileRead { file: file.clone(), detail })?;
            for (&open_offset, acc) in blocks {
                let mut stayers: Vec<&MemberUnit> = Vec::new();
                let mut movers: Vec<&MemberUnit> = Vec::new();
                for m in &acc.members {
                    if stay_set.contains_key(&m.key) {
                        stayers.push(m);
                    } else {
                        movers.push(m);
                    }
                }
                let disposition = if stayers.is_empty() {
                    BlockDisposition::AllMovers
                } else if movers.is_empty() && !acc.has_skipped_group {
                    BlockDisposition::AllStayers
                } else {
                    BlockDisposition::Mixed
                };
                let runs = if disposition == BlockDisposition::Mixed {
                    compute_stayer_runs(&stayers, &movers, &acc.barriers, file_bytes.as_deref())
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

    let basis = BasisRoot {
        rule: options.rule.clone(),
        policy: options.policy.clone(),
        observers: observers.into_iter().collect(),
        stay_set: stay_digest,
        residents: res_digest,
        pins: pins_digest,
        files: file_refs,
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
    })
}

// ---------------------------------------------------------------------------
// Policy resolution

fn name_matches(entity_name: &str, target: &str) -> bool {
    if entity_name == target {
        return true;
    }
    // If target has no parameter list, match function signatures sharing the exact qualified name.
    if !target.contains('(')
        && let Some(idx) = entity_name.find('(')
        && &entity_name[..idx] == target
    {
        return true;
    }
    false
}

fn resolve_policy(
    policy: &Policy,
    entities: &BTreeMap<Digest, EntityInfo>,
    residents: &BTreeMap<Digest, ExistingEntry>,
) -> Result<(BTreeSet<Digest>, BTreeSet<Digest>), FoldError> {
    let mut stay = BTreeSet::new();
    let mut moves = BTreeSet::new();

    for entry in &policy.entries {
        match entry.kind {
            PolicyKind::Stay => {
                let mut matched = false;
                for (key, info) in entities {
                    if name_matches(&info.name, &entry.target) {
                        stay.insert(*key);
                        matched = true;
                    }
                }
                if !matched {
                    return Err(FoldError::PolicyNamesNothing { entry: entry.clone() });
                }
            }
            PolicyKind::StayNamespace => {
                let prefix =
                    parse_namespace_path(&entry.target).map_err(FoldError::InvalidOptions)?;
                let mut matched = false;
                for (key, info) in entities {
                    if info.namespace_path.starts_with(&prefix) {
                        stay.insert(*key);
                        matched = true;
                    }
                }
                if !matched {
                    return Err(FoldError::PolicyNamesNothing { entry: entry.clone() });
                }
            }
            PolicyKind::Moves => {
                let mut matched = false;
                for (key, info) in entities {
                    if name_matches(&info.name, &entry.target) {
                        moves.insert(*key);
                        matched = true;
                    }
                }
                if !matched {
                    return Err(FoldError::PolicyNamesNothing { entry: entry.clone() });
                }
            }
            PolicyKind::AllowOverload => {
                let matched = entities.values().any(|i| name_matches(&i.name, &entry.target))
                    || residents.values().any(|r| name_matches(&r.name, &entry.target));
                if !matched {
                    return Err(FoldError::PolicyNamesNothing { entry: entry.clone() });
                }
            }
            PolicyKind::AdlHook => {
                // ADL hook names are identifier hooks consulted by S4, not specific entities.
            }
        }
    }

    Ok((stay, moves))
}

// ---------------------------------------------------------------------------
// M3 stayer runs by file bytes (09 §5.1 M3)

/// Computes maximal adjacent stayer runs inside a `Mixed` namespace opening.
///
/// Two consecutive stayers merge into one run iff no mover or barrier lies
/// between them AND the file bytes in the gap contain only ASCII whitespace
/// and C++ comments (`//…` or `/*…*/`).
fn compute_stayer_runs(
    stayers: &[&MemberUnit],
    movers: &[&MemberUnit],
    barriers: &BTreeSet<MemberBarrier>,
    file_bytes: Option<&[u8]>,
) -> Vec<StayerRun> {
    if stayers.is_empty() {
        return Vec::new();
    }
    let mut runs: Vec<StayerRun> = Vec::new();
    let mut cur_lo = stayers[0].lo;
    let mut cur_hi = stayers[0].hi;
    let mut cur_keys: BTreeSet<Digest> = BTreeSet::new();
    cur_keys.insert(stayers[0].key);

    for m in &stayers[1..] {
        let merges = if m.lo <= cur_hi {
            true
        } else {
            let gap_lo = cur_hi;
            let gap_hi = m.lo;
            let mover_between = movers.iter().any(|mv| mv.lo < gap_hi && mv.hi > gap_lo);
            let barrier_between = barriers.iter().any(|b| {
                if b.lo == b.hi {
                    gap_lo <= b.lo && b.lo <= gap_hi
                } else {
                    b.lo < gap_hi && b.hi > gap_lo
                }
            });
            let bytes_ok = match file_bytes {
                Some(bytes) => {
                    let lo = usize::try_from(gap_lo).unwrap_or(usize::MAX);
                    let hi = usize::try_from(gap_hi).unwrap_or(usize::MAX);
                    hi <= bytes.len() && is_only_ws_and_comments(&bytes[lo..hi])
                }
                None => true,
            };
            !mover_between && !barrier_between && bytes_ok
        };

        if merges {
            cur_hi = cur_hi.max(m.hi);
            cur_keys.insert(m.key);
        } else {
            runs.push(StayerRun { lo: cur_lo, hi: cur_hi, keys: cur_keys.into_iter().collect() });
            cur_lo = m.lo;
            cur_hi = m.hi;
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

/// Why a round's folded facts disagree with the basis it planned under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BasisStale {
    /// An observer recorded in the basis is absent (or has no shard/facts) in this round.
    ObserverMissing { observer: Digest },
    /// An observer in this round's shards is not in the basis.
    ObserverExtra { observer: Digest },
    /// An observer's preprocessing did not complete (`Facts.pp_complete == false`).
    PreprocessingIncomplete { observer: Digest },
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

/// Checks whether the round's shards reproduce `expected` (`WP-175` decision 6).
///
/// Yields `BasisCheckOutcome::Stale` (no edit set) when:
/// - (a) the fold differs (`basis_stale: <first differing entry>`),
/// - (b) the shards do not cover exactly `expected.observers`, or
/// - (c) any observer's preprocessing did not complete.
pub fn verify_basis(
    expected: &BasisRoot,
    expected_loader: &dyn BasisPartLoader,
    shards: &dyn Shards,
    blobs: &dyn BlobStore,
    files: &dyn FileSource,
    options: &mut FoldOptions,
) -> Result<BasisCheckOutcome, FoldError> {
    // Check (b) observer set coverage first (never fold a missing observer as "saw nothing").
    let mut round_observers: BTreeSet<Digest> = BTreeSet::new();
    for i in 0..shards.len() {
        let obs = shards.observer(i);
        let raw = shards.open(i).map_err(|detail| FoldError::BadShard { observer: obs, detail })?;
        if raw.is_none() {
            if expected.observers.binary_search(&obs).is_ok() {
                return Ok(BasisCheckOutcome::Stale(BasisStale::ObserverMissing { observer: obs }));
            }
            return Err(FoldError::MissingObserver {
                observer: obs,
                detail: "no shard present".to_owned(),
            });
        }
        round_observers.insert(obs);
    }
    for &obs in &expected.observers {
        if !round_observers.contains(&obs) {
            return Ok(BasisCheckOutcome::Stale(BasisStale::ObserverMissing { observer: obs }));
        }
    }
    for &obs in &round_observers {
        if expected.observers.binary_search(&obs).is_err() {
            return Ok(BasisCheckOutcome::Stale(BasisStale::ObserverExtra { observer: obs }));
        }
    }

    // Fold the round's facts.
    let folded = match fold(shards, blobs, files, options) {
        Ok(out) => out,
        Err(FoldError::MissingObserver { observer, .. })
            if expected.observers.binary_search(&observer).is_ok() =>
        {
            return Ok(BasisCheckOutcome::Stale(BasisStale::ObserverMissing { observer }));
        }
        Err(e) => return Err(e),
    };

    // Check (c): incomplete preprocessing in any observer.
    if let Some(&observer) = folded.incomplete_observers.first() {
        return Ok(BasisCheckOutcome::Stale(BasisStale::PreprocessingIncomplete { observer }));
    }

    // Check (a): compare folded basis with expected basis.
    if folded.root_digest == expected.root_digest() {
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
    "basis digest differs".to_owned()
}

// ---------------------------------------------------------------------------
// Consulted-entry diff & observer remapping (WP-175 decision 7)

/// Computes the set of consulted-entry digests whose value changed between
/// `old_root` and `new_root`.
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
