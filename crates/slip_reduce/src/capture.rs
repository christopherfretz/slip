//! Fold rule for capture sets (`capture(F)`, `opcapture(F)`, `opcapture_all(F)`),
//! S5 destination collision detection, and survey collision / ADL watch-list
//! data (`docs/design/09-namespace-migration.md` §3.3, §4 S5, §6.2 R5/R6a/R6b/
//! R10/R11, §11.1, §14.3; work package WP-196 / M4-R1b).
//!
//! Pure over model types: no Kiln dependency. Never materialises a destination
//! identifier set per observer or over every observer (`09` §14.3): distinct
//! blobs are stored once, per-file sets are intersected over ONLY the observers
//! that read `F` (deduplicating observers with identical relevant blob sets),
//! and only the sharded per-file basis rows (`57`, `58`, `59`) are emitted into
//! `FileBasisPart::extensions`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use slip_model::Digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    AdlUseEntry, AdlUsesFact, ArrivalEntry, ArrivalMover, CAPTURE_FLAG_FROM_ARRIVAL,
    CAPTURE_FLAG_FROM_SHADOW, CAPTURE_FLAG_HAS_FUNCTION, CAPTURE_FLAG_HAS_GREEDY_TEMPLATE,
    CAPTURE_FLAG_HAS_NAMESPACE, CAPTURE_FLAG_HAS_NON_FUNCTION, CAPTURE_FLAG_MERGE_ONLY,
    CaptureEntry, CapturePart, DestChainWrite, DestClosureEdge, DestDecl, DestDeclKind,
    FACT_KIND_ADL_USES, FACT_KIND_NAMES, FACT_KIND_ROOT_ENTITIES, FACT_KIND_S5_DECLS,
    FACT_KIND_SHADOWS, FactRow, MigrateRule, NamesFact, OpCaptureAllPart, OpCaptureEntry,
    OpCapturePart, RootEntitiesFact, RootEntityEntry, S5DeclsFact, S5MoverDecl, ShadowEntry,
    ShadowsFact, StayReason, WrittenIdent, is_plain_capture_ident, local_unit_key,
};

use crate::fold::{EntityInfo, FoldContext, FoldRule};

const CAPTURE_S5_FACT_KINDS: &[u64] = &[
    FACT_KIND_ADL_USES,
    FACT_KIND_NAMES,
    FACT_KIND_ROOT_ENTITIES,
    FACT_KIND_SHADOWS,
    FACT_KIND_S5_DECLS,
];

/// One S5 collision pair recorded for the survey report (`09` §11.1 `collisions`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct S5CollisionRecord {
    /// Fold unit key pinned by S5.
    pub unit_key: Digest,
    /// Display name of the pinned unit (e.g. `legacy::C` for a hidden friend,
    /// or `legacy::compute(int)` for a function).
    pub unit_name: String,
    /// Display name of the colliding declaration under `--from`.
    pub mover_decl: String,
    /// Canonical paths of files declaring `mover_decl`.
    pub mover_files: Vec<Vec<u8>>,
    /// Display name of the existing destination declaration under `--to`.
    pub dest_decl: String,
    /// Canonical paths of files declaring `dest_decl`.
    pub dest_files: Vec<Vec<u8>>,
}

/// One arriving function name on the survey ADL watch list (`09` §6.2 R11, §11.1).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AdlWatchRecord {
    /// Unqualified function name arriving in the destination.
    pub name: String,
    /// Sorted display names of moving functions under `--from` with this name.
    pub arriving_functions: Vec<String>,
    /// Sorted canonical file paths containing destination ADL calls of this name.
    pub dest_call_files: Vec<Vec<u8>>,
}

/// Snapshot captured by [`CaptureAndS5Rule`] once `fold()` converges.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CaptureAndS5Snapshot {
    /// All S5 collision pairs (both declarations, sorted).
    pub collisions: Vec<S5CollisionRecord>,
    /// R11 ADL watch list: arriving moving function names matching destination ADL calls.
    pub adl_watch_list: Vec<AdlWatchRecord>,
    /// Per-file `capture(F)` entry counts (`m4.r1b.capture_entries`).
    pub capture_counts: BTreeMap<Vec<u8>, u64>,
    /// Largest single-file `capture(F)` entry count across all files in this fold.
    pub max_capture_entries: u64,
}

/// Shared handle allowing callers (e.g. `slip migrate survey` and tests) to
/// retrieve [`CaptureAndS5Snapshot`] after `fold()` finishes.
#[derive(Clone, Debug, Default)]
pub struct CaptureAndS5Handle(Arc<Mutex<Option<CaptureAndS5Snapshot>>>);

impl CaptureAndS5Handle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn take(&self) -> Option<CaptureAndS5Snapshot> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

#[derive(Debug, Default)]
struct DestIdentBucket {
    has_namespace: bool,
    has_other: bool,
    func_keys: BTreeSet<Digest>,
    other_files: BTreeSet<Vec<u8>>,
    ns_files: BTreeSet<Vec<u8>>,
    func_files: BTreeMap<Digest, BTreeSet<Vec<u8>>>,
}

#[derive(Clone, Debug)]
struct S5MoverAcc {
    decl: S5MoverDecl,
    files: BTreeSet<Vec<u8>>,
}

/// Pluggable [`FoldRule`] implementing WP-196 (M4-R1b):
/// - **S5** collision detection (`step_stay`, fixed-point with S7),
/// - per-file observer-scoped **`capture(F)`** (R5 (c1)–(c3), (c5), `merge-only`,
///   R10 `shadowed_roots`, R11 `arrivals`),
/// - per-file observer-scoped **`opcapture(F)`** and **`opcapture_all(F)`**,
/// - survey **`collisions`** and **`ADL watch list`** data via [`CaptureAndS5Handle`].
type NsPath = Vec<Vec<u8>>;
type DestDisplayKey = (NsPath, Vec<u8>, Option<Digest>);
type RootEntityKey = (Digest, Digest, Vec<u8>);
type RootEntityAcc = (RootEntityEntry, BTreeSet<Vec<u8>>);

#[derive(Debug)]
pub struct CaptureAndS5Rule {
    handle: Option<CaptureAndS5Handle>,
    // Per-blob metadata & raw facts (indexed by interned `blob_idx` from fold).
    blob_files: HashMap<u32, Vec<u8>>,
    file_blobs: BTreeMap<Vec<u8>, Vec<u32>>,
    blob_written: HashMap<u32, Vec<WrittenIdent>>,
    blob_dest_decls: HashMap<u32, Vec<DestDecl>>,
    blob_dest_closures: HashMap<u32, Vec<DestClosureEdge>>,
    blob_shadows: HashMap<u32, Vec<ShadowEntry>>,
    blob_dest_chain_writes: HashMap<u32, Vec<DestChainWrite>>,
    blob_adl_uses: HashMap<u32, Vec<AdlUseEntry>>,
    blob_s5_movers: HashMap<u32, Vec<S5MoverDecl>>,
    blob_root_entities: HashMap<u32, Vec<RootEntityEntry>>,
    // Populated in `finish_ingest`: observer-scoped blob indices.
    file_observers: BTreeMap<Vec<u8>, Vec<usize>>,
    observer_dest_blobs: Vec<Vec<u32>>,
    observer_mover_blobs: Vec<Vec<u32>>,
    observer_type_blobs: Vec<Vec<u32>>,
    // Global S5 index built during Pass 2.
    dest_by_ns_ident: BTreeMap<(NsPath, Vec<u8>), DestIdentBucket>,
    dest_display_names: BTreeMap<DestDisplayKey, BTreeSet<String>>,
    s5_movers_all: BTreeMap<RootEntityKey, S5MoverAcc>,
    root_entities_all: BTreeMap<RootEntityKey, RootEntityAcc>,
    // Destination ADL calls for R11 survey watch list: `unqual_name -> files`.
    dest_adl_call_files: BTreeMap<Vec<u8>, BTreeSet<Vec<u8>>>,
    // Recorded during `step_stay` / `finish_file`.
    collisions: BTreeSet<S5CollisionRecord>,
    capture_counts: BTreeMap<Vec<u8>, u64>,
    max_capture_entries: u64,
}

impl Default for CaptureAndS5Rule {
    fn default() -> Self {
        Self::new()
    }
}

impl CaptureAndS5Rule {
    /// Creates a standalone rule instance (for planning folds).
    pub fn new() -> Self {
        Self::with_opt_handle(None)
    }

    /// Creates a rule instance reporting collisions, ADL watch list, and
    /// per-file capture counts through `handle` (for `slip migrate survey` and tests).
    pub fn with_handle(handle: CaptureAndS5Handle) -> Self {
        Self::with_opt_handle(Some(handle))
    }

    fn with_opt_handle(handle: Option<CaptureAndS5Handle>) -> Self {
        CaptureAndS5Rule {
            handle,
            blob_files: HashMap::new(),
            file_blobs: BTreeMap::new(),
            blob_written: HashMap::new(),
            blob_dest_decls: HashMap::new(),
            blob_dest_closures: HashMap::new(),
            blob_shadows: HashMap::new(),
            blob_dest_chain_writes: HashMap::new(),
            blob_adl_uses: HashMap::new(),
            blob_s5_movers: HashMap::new(),
            blob_root_entities: HashMap::new(),
            file_observers: BTreeMap::new(),
            observer_dest_blobs: Vec::new(),
            observer_mover_blobs: Vec::new(),
            observer_type_blobs: Vec::new(),
            dest_by_ns_ident: BTreeMap::new(),
            dest_display_names: BTreeMap::new(),
            s5_movers_all: BTreeMap::new(),
            root_entities_all: BTreeMap::new(),
            dest_adl_call_files: BTreeMap::new(),
            collisions: BTreeSet::new(),
            capture_counts: BTreeMap::new(),
            max_capture_entries: 0,
        }
    }

    fn dest_decl_display(
        &self,
        ns_path: &[Vec<u8>],
        ident: &[u8],
        func_key: Option<Digest>,
    ) -> String {
        if let Some(names) =
            self.dest_display_names.get(&(ns_path.to_vec(), ident.to_vec(), func_key))
            && let Some(first) = names.iter().next()
        {
            return first.clone();
        }
        if func_key.is_some()
            && let Some(names) =
                self.dest_display_names.get(&(ns_path.to_vec(), ident.to_vec(), None))
            && let Some(first) = names.iter().next()
        {
            return first.clone();
        }
        format!("{}::{}", MigrateRule::format_path(ns_path), String::from_utf8_lossy(ident))
    }

    /// Evaluates S5 collision for one candidate declaration against
    /// `self.dest_by_ns_ident` and returns `(collided, collision_records)`.
    #[allow(clippy::too_many_lines)]
    fn check_s5_mover(
        &self,
        m: &S5MoverDecl,
        mover_files: &BTreeSet<Vec<u8>>,
        ctx: &FoldContext<'_>,
    ) -> Vec<S5CollisionRecord> {
        let mut hits = Vec::new();
        let post_ns = relocate_ns_path(&m.namespace_path, ctx.rule);
        let unit_name = unit_display_name(ctx, &m.unit).unwrap_or_else(|| m.name.clone());
        let mover_files_vec: Vec<Vec<u8>> = mover_files.iter().cloned().collect();

        // 1. Direct collision in `post_ns` by `m.ident`.
        if let Some(bucket) = self.dest_by_ns_ident.get(&(post_ns.clone(), m.ident.clone())) {
            if let Some(rk) = m.func_relocated_key {
                // Function vs function: matched by relocated key (`09` §4 S5).
                if bucket.func_keys.contains(&rk) {
                    let dest_decl = self.dest_decl_display(&post_ns, &m.ident, Some(rk));
                    let dest_files: Vec<Vec<u8>> = bucket
                        .func_files
                        .get(&rk)
                        .map(|s| s.iter().cloned().collect())
                        .unwrap_or_default();
                    hits.push(S5CollisionRecord {
                        unit_key: m.unit,
                        unit_name: unit_name.clone(),
                        mover_decl: m.name.clone(),
                        mover_files: mover_files_vec.clone(),
                        dest_decl,
                        dest_files,
                    });
                }
                // Function vs non-function (object, type, class template, alias, namespace):
                // matched by name (`09` §4 S5, WP-178 ruling 4).
                if bucket.has_other {
                    let dest_decl = self.dest_decl_display(&post_ns, &m.ident, None);
                    hits.push(S5CollisionRecord {
                        unit_key: m.unit,
                        unit_name: unit_name.clone(),
                        mover_decl: m.name.clone(),
                        mover_files: mover_files_vec.clone(),
                        dest_decl,
                        dest_files: bucket.other_files.iter().cloned().collect(),
                    });
                }
                if bucket.has_namespace {
                    let dest_decl = format!(
                        "namespace {}::{}",
                        MigrateRule::format_path(&post_ns),
                        String::from_utf8_lossy(&m.ident)
                    );
                    hits.push(S5CollisionRecord {
                        unit_key: m.unit,
                        unit_name: unit_name.clone(),
                        mover_decl: m.name.clone(),
                        mover_files: mover_files_vec.clone(),
                        dest_decl,
                        dest_files: bucket.ns_files.iter().cloned().collect(),
                    });
                }
            } else {
                // Non-function: matched by name against EVERYTHING (functions,
                // objects, types, namespaces).
                if bucket.has_other {
                    let dest_decl = self.dest_decl_display(&post_ns, &m.ident, None);
                    hits.push(S5CollisionRecord {
                        unit_key: m.unit,
                        unit_name: unit_name.clone(),
                        mover_decl: m.name.clone(),
                        mover_files: mover_files_vec.clone(),
                        dest_decl,
                        dest_files: bucket.other_files.iter().cloned().collect(),
                    });
                }
                for &fk in &bucket.func_keys {
                    let dest_decl = self.dest_decl_display(&post_ns, &m.ident, Some(fk));
                    let dest_files: Vec<Vec<u8>> = bucket
                        .func_files
                        .get(&fk)
                        .map(|s| s.iter().cloned().collect())
                        .unwrap_or_default();
                    hits.push(S5CollisionRecord {
                        unit_key: m.unit,
                        unit_name: unit_name.clone(),
                        mover_decl: m.name.clone(),
                        mover_files: mover_files_vec.clone(),
                        dest_decl,
                        dest_files,
                    });
                }
                if bucket.has_namespace {
                    let dest_decl = format!(
                        "namespace {}::{}",
                        MigrateRule::format_path(&post_ns),
                        String::from_utf8_lossy(&m.ident)
                    );
                    hits.push(S5CollisionRecord {
                        unit_key: m.unit,
                        unit_name: unit_name.clone(),
                        mover_decl: m.name.clone(),
                        mover_files: mover_files_vec.clone(),
                        dest_decl,
                        dest_files: bucket.ns_files.iter().cloned().collect(),
                    });
                }
            }
        }

        // 2. Nested namespace component collision: moving a unit inside
        // `legacy::foo` would open `namespace acme::foo`, which collides if
        // `acme` declares `foo` as a non-namespace (namespaces merge;
        // non-namespaces collide).
        for k in ctx.rule.to.len()..post_ns.len() {
            let parent_ns = post_ns[..k].to_vec();
            let comp = post_ns[k].clone();
            if let Some(bucket) = self.dest_by_ns_ident.get(&(parent_ns.clone(), comp.clone())) {
                if bucket.has_other {
                    let dest_decl = self.dest_decl_display(&parent_ns, &comp, None);
                    hits.push(S5CollisionRecord {
                        unit_key: m.unit,
                        unit_name: unit_name.clone(),
                        mover_decl: m.name.clone(),
                        mover_files: mover_files_vec.clone(),
                        dest_decl,
                        dest_files: bucket.other_files.iter().cloned().collect(),
                    });
                }
                for &fk in &bucket.func_keys {
                    let dest_decl = self.dest_decl_display(&parent_ns, &comp, Some(fk));
                    let dest_files: Vec<Vec<u8>> = bucket
                        .func_files
                        .get(&fk)
                        .map(|s| s.iter().cloned().collect())
                        .unwrap_or_default();
                    hits.push(S5CollisionRecord {
                        unit_key: m.unit,
                        unit_name: unit_name.clone(),
                        mover_decl: m.name.clone(),
                        mover_files: mover_files_vec.clone(),
                        dest_decl,
                        dest_files,
                    });
                }
            }
        }

        hits
    }

    fn collect_observer_moving_type_namespaces(
        &self,
        obs_idx: usize,
        ctx: &FoldContext<'_>,
        out: &mut BTreeSet<Vec<Vec<u8>>>,
    ) {
        let Some(type_blobs) = self.observer_type_blobs.get(obs_idx) else {
            return;
        };
        for &b in type_blobs {
            if let Some(ents) = self.blob_root_entities.get(&b) {
                for e in ents {
                    if is_assoc_type_kind(e.kind) && is_mover_unit(&e.unit, ctx) {
                        out.insert(relocate_ns_path(&e.namespace_path, ctx.rule));
                    }
                }
            }
        }
    }
}

impl FoldRule for CaptureAndS5Rule {
    fn name(&self) -> &'static str {
        "m4-r1b-capture-s5"
    }

    fn fact_kinds(&self) -> &[u64] {
        CAPTURE_S5_FACT_KINDS
    }

    fn notice_blob(
        &mut self,
        blob_idx: u32,
        file: &[u8],
        _multiplicity: u64,
    ) -> Result<(), String> {
        self.blob_files.insert(blob_idx, file.to_vec());
        self.file_blobs.entry(file.to_vec()).or_default().push(blob_idx);
        Ok(())
    }

    fn ingest(
        &mut self,
        _file: &[u8],
        _kind: u64,
        _payload: &[u8],
        _multiplicity: u64,
    ) -> Result<(), String> {
        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    fn ingest_blob(
        &mut self,
        blob_idx: u32,
        file: &[u8],
        kind: u64,
        payload: &[u8],
        _multiplicity: u64,
    ) -> Result<(), String> {
        match kind {
            FACT_KIND_NAMES => {
                let fact = NamesFact::from_bytes(payload).map_err(|e| e.to_string())?;
                if !fact.written.is_empty() {
                    self.blob_written.insert(blob_idx, fact.written);
                }
                if !fact.dest_decls.is_empty() {
                    for d in &fact.dest_decls {
                        let bucket = self
                            .dest_by_ns_ident
                            .entry((d.ns_path.clone(), d.ident.clone()))
                            .or_default();
                        match d.kind {
                            DestDeclKind::Namespace => {
                                bucket.has_namespace = true;
                                bucket.ns_files.insert(file.to_vec());
                            }
                            DestDeclKind::Function(k) | DestDeclKind::GreedyTemplate(k) => {
                                bucket.func_keys.insert(k);
                                bucket.func_files.entry(k).or_default().insert(file.to_vec());
                            }
                            DestDeclKind::Other => {
                                bucket.has_other = true;
                                bucket.other_files.insert(file.to_vec());
                            }
                        }
                    }
                    self.blob_dest_decls.insert(blob_idx, fact.dest_decls);
                }
                if !fact.dest_closures.is_empty() {
                    self.blob_dest_closures.insert(blob_idx, fact.dest_closures);
                }
            }
            FACT_KIND_ROOT_ENTITIES => {
                let fact = RootEntitiesFact::from_bytes(payload).map_err(|e| e.to_string())?;
                if !fact.dest_chain_writes.is_empty() {
                    for w in &fact.dest_chain_writes {
                        if w.is_adl_call {
                            self.dest_adl_call_files
                                .entry(w.ident.clone())
                                .or_default()
                                .insert(file.to_vec());
                        }
                    }
                    self.blob_dest_chain_writes.insert(blob_idx, fact.dest_chain_writes);
                }
                if !fact.entities.is_empty() {
                    for e in &fact.entities {
                        self.root_entities_all
                            .entry((e.key, e.unit, e.ident.clone()))
                            .and_modify(|(cur, files)| {
                                cur.is_hidden_friend &= e.is_hidden_friend;
                                cur.is_defined |= e.is_defined;
                                if e.name < cur.name {
                                    cur.name.clone_from(&e.name);
                                }
                                files.insert(file.to_vec());
                            })
                            .or_insert_with(|| {
                                let mut files = BTreeSet::new();
                                files.insert(file.to_vec());
                                (e.clone(), files)
                            });
                    }
                    self.blob_root_entities.insert(blob_idx, fact.entities);
                }
            }
            FACT_KIND_SHADOWS => {
                let fact = ShadowsFact::from_bytes(payload).map_err(|e| e.to_string())?;
                if !fact.entries.is_empty() {
                    self.blob_shadows.insert(blob_idx, fact.entries);
                }
            }
            FACT_KIND_ADL_USES => {
                let fact = AdlUsesFact::from_bytes(payload).map_err(|e| e.to_string())?;
                if !fact.uses.is_empty() {
                    self.blob_adl_uses.insert(blob_idx, fact.uses);
                }
            }
            FACT_KIND_S5_DECLS => {
                let fact = S5DeclsFact::from_bytes(payload).map_err(|e| e.to_string())?;
                for dn in fact.dest_names {
                    self.dest_display_names
                        .entry((dn.ns_path, dn.ident, dn.func_key))
                        .or_default()
                        .insert(dn.name);
                }
                if !fact.movers.is_empty() {
                    for m in &fact.movers {
                        self.s5_movers_all
                            .entry((m.key, m.unit, m.ident.clone()))
                            .and_modify(|acc| {
                                acc.decl.is_hidden_friend &= m.is_hidden_friend;
                                if m.name < acc.decl.name {
                                    acc.decl.name.clone_from(&m.name);
                                }
                                acc.files.insert(file.to_vec());
                            })
                            .or_insert_with(|| {
                                let mut files = BTreeSet::new();
                                files.insert(file.to_vec());
                                S5MoverAcc { decl: m.clone(), files }
                            });
                    }
                    self.blob_s5_movers.insert(blob_idx, fact.movers);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn finish_ingest(&mut self, observer_blobs: &[Vec<u32>]) -> Result<(), String> {
        self.observer_dest_blobs = Vec::with_capacity(observer_blobs.len());
        self.observer_mover_blobs = Vec::with_capacity(observer_blobs.len());
        self.observer_type_blobs = Vec::with_capacity(observer_blobs.len());

        for (obs_idx, obs_list) in observer_blobs.iter().enumerate() {
            let mut dest_b = Vec::new();
            let mut mover_b = Vec::new();
            let mut type_b = Vec::new();
            let mut seen_files: HashSet<&[u8]> = HashSet::new();

            for &b in obs_list {
                if let Some(f) = self.blob_files.get(&b)
                    && seen_files.insert(f.as_slice())
                {
                    self.file_observers.entry(f.clone()).or_default().push(obs_idx);
                }
                if self.blob_dest_decls.contains_key(&b) || self.blob_dest_closures.contains_key(&b)
                {
                    dest_b.push(b);
                }
                if self.blob_s5_movers.contains_key(&b) || self.blob_root_entities.contains_key(&b)
                {
                    mover_b.push(b);
                }
                if self.blob_root_entities.contains_key(&b) {
                    type_b.push(b);
                }
            }
            dest_b.sort_unstable();
            dest_b.dedup();
            mover_b.sort_unstable();
            mover_b.dedup();
            type_b.sort_unstable();
            type_b.dedup();
            self.observer_dest_blobs.push(dest_b);
            self.observer_mover_blobs.push(mover_b);
            self.observer_type_blobs.push(type_b);
        }
        Ok(())
    }

    fn step_stay(&mut self, ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String> {
        if self.dest_by_ns_ident.is_empty() {
            return Ok(Vec::new());
        }

        let mut additions: Vec<(Digest, StayReason)> = Vec::new();

        if self.s5_movers_all.is_empty() {
            // Fallback for synthetic fold tests supplying only WP-192's `RootEntitiesFact`.
            for (ent, files) in self.root_entities_all.values() {
                if !is_s5_candidate_unit(&ent.unit, ctx) {
                    continue;
                }
                let func_key = matches!(ent.kind, KeyKind::Function | KeyKind::FunctionTemplate)
                    .then_some(ent.key);
                let synth = S5MoverDecl {
                    key: ent.key,
                    unit: ent.unit,
                    namespace_path: ent.namespace_path.clone(),
                    ident: ent.ident.clone(),
                    name: ent.name.clone(),
                    func_relocated_key: func_key,
                    is_hidden_friend: ent.is_hidden_friend,
                };
                let hits = self.check_s5_mover(&synth, files, ctx);
                if !hits.is_empty() {
                    if !ctx
                        .stay_set
                        .get(&ent.unit)
                        .is_some_and(|r| r.contains(&StayReason::S5Collision))
                    {
                        additions.push((ent.unit, StayReason::S5Collision));
                    }
                    self.collisions.extend(hits);
                }
            }
        } else {
            // Primary path: exact namespace-level declarations from `FACT_KIND_S5_DECLS`.
            for acc in self.s5_movers_all.values() {
                if !is_s5_candidate_unit(&acc.decl.unit, ctx) {
                    continue;
                }
                let hits = self.check_s5_mover(&acc.decl, &acc.files, ctx);
                if !hits.is_empty() {
                    if !ctx
                        .stay_set
                        .get(&acc.decl.unit)
                        .is_some_and(|r| r.contains(&StayReason::S5Collision))
                    {
                        additions.push((acc.decl.unit, StayReason::S5Collision));
                    }
                    self.collisions.extend(hits);
                }
            }
        }

        Ok(additions)
    }

    #[allow(
        clippy::too_many_lines,
        reason = "computes observer-scoped capture(F), opcapture(F), and opcapture_all(F) in one pass per file"
    )]
    fn finish_file(&mut self, file: &[u8], ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
        let Some(my_blobs) = self.file_blobs.get(file) else {
            return Ok(Vec::new());
        };
        let my_obs: &[usize] = self.file_observers.get(file).map_or(&[], Vec::as_slice);

        let common_prefix_len =
            ctx.rule.from.iter().zip(ctx.rule.to.iter()).take_while(|(a, b)| a == b).count();
        let from_root = &ctx.rule.from[0];
        let to_root = &ctx.rule.to[0];

        // 1. Gather file-local written idents, declared unit sides, shadows,
        //    dest-chain writes, and ADL associated moving namespaces.
        let mut written: BTreeMap<Vec<u8>, BTreeSet<Vec<Vec<u8>>>> = BTreeMap::new();
        let mut file_has_mover_in_ns: BTreeSet<Vec<Vec<u8>>> = BTreeSet::new();
        let mut file_has_stayer_in_ns: BTreeSet<Vec<Vec<u8>>> = BTreeSet::new();
        let mut capture_flags: BTreeMap<Vec<u8>, u8> = BTreeMap::new();
        let mut non_merge_only: BTreeSet<Vec<u8>> = BTreeSet::new();
        let mut shadowed_roots: BTreeSet<Vec<u8>> = BTreeSet::new();
        let mut dcw_idents: BTreeSet<Vec<u8>> = BTreeSet::new();
        let mut adl_moving_ns: BTreeSet<Vec<Vec<u8>>> = BTreeSet::new();

        for &b in my_blobs {
            if let Some(ws) = self.blob_written.get(&b) {
                for w in ws {
                    written.entry(w.ident.clone()).or_default().extend(w.contexts.iter().cloned());
                }
            }
            if let Some(movers) = self.blob_s5_movers.get(&b) {
                for m in movers {
                    if is_mover_unit(&m.unit, ctx) {
                        file_has_mover_in_ns.insert(m.namespace_path.clone());
                    } else {
                        file_has_stayer_in_ns.insert(m.namespace_path.clone());
                    }
                }
            } else if let Some(ents) = self.blob_root_entities.get(&b) {
                for e in ents {
                    if is_mover_unit(&e.unit, ctx) {
                        file_has_mover_in_ns.insert(e.namespace_path.clone());
                    } else {
                        file_has_stayer_in_ns.insert(e.namespace_path.clone());
                    }
                }
            }
            // (c5) shadows in this file.
            if let Some(shs) = self.blob_shadows.get(&b) {
                for s in shs {
                    if is_plain_capture_ident(&s.ident) {
                        *capture_flags.entry(s.ident.clone()).or_default() |=
                            CAPTURE_FLAG_FROM_SHADOW;
                        non_merge_only.insert(s.ident.clone());
                        if &s.ident == from_root || &s.ident == to_root {
                            shadowed_roots.insert(s.ident.clone());
                        }
                    }
                }
            }
            if let Some(dcws) = self.blob_dest_chain_writes.get(&b) {
                for w in dcws {
                    if is_plain_capture_ident(&w.ident) {
                        dcw_idents.insert(w.ident.clone());
                    }
                }
            }
            if let Some(uses) = self.blob_adl_uses.get(&b) {
                for u in uses {
                    for assoc_k in &u.assoc_entities {
                        if let Some(ns) = moving_entity_post_ns(assoc_k, ctx) {
                            adl_moving_ns.insert(ns);
                        }
                    }
                }
            }
        }

        let is_moving_ctx_ns = |ns: &[Vec<u8>]| -> bool {
            if !ns.starts_with(&ctx.rule.from) {
                return false;
            }
            // Moving unless this file declares >= 1 unit in `ns` and ALL of them stay.
            file_has_mover_in_ns.iter().any(|m| m.as_slice() == ns || m.starts_with(ns))
                || !file_has_stayer_in_ns.iter().any(|s| s.as_slice() == ns)
        };

        // Union of all new-chain namespaces across moving contexts in `file`.
        let mut all_moving_new_chains: BTreeSet<Vec<Vec<u8>>> = BTreeSet::new();
        for ns in &file_has_mover_in_ns {
            push_new_chain_prefixes(ns, ctx.rule, common_prefix_len, &mut all_moving_new_chains);
        }
        for ctxs in written.values() {
            for ns in ctxs {
                if is_moving_ctx_ns(ns) {
                    push_new_chain_prefixes(
                        ns,
                        ctx.rule,
                        common_prefix_len,
                        &mut all_moving_new_chains,
                    );
                }
            }
        }

        // Pre-compute moving new-chain namespaces per written identifier.
        let written_moving_chains: Vec<(&[u8], BTreeSet<NsPath>)> = written
            .iter()
            .filter(|(ident, _)| is_plain_capture_ident(ident))
            .filter_map(|(ident, ctxs)| {
                let mut chains = BTreeSet::new();
                for ns in ctxs {
                    if is_moving_ctx_ns(ns) {
                        push_new_chain_prefixes(ns, ctx.rule, common_prefix_len, &mut chains);
                    }
                }
                if chains.is_empty() { None } else { Some((ident.as_slice(), chains)) }
            })
            .collect();

        // 2. Observer-scoped evaluation (strictly over `my_obs`, deduplicating
        //    identical observer blob signatures so scale stays O(distinct headers)).
        let mut arrivals_map: BTreeMap<Vec<u8>, BTreeSet<ArrivalMover>> = BTreeMap::new();
        let mut opcapture_map: BTreeMap<Vec<u8>, BTreeSet<Vec<Vec<u8>>>> = BTreeMap::new();
        let mut opcapture_all_names: BTreeSet<Vec<u8>> = BTreeSet::new();

        let mut seen_dest_sigs: HashSet<&[u32]> = HashSet::new();
        let mut seen_mover_sigs: HashSet<&[u32]> = HashSet::new();
        let mut seen_op_sigs: HashSet<(&[u32], &[u32])> = HashSet::new();

        for &obs_idx in my_obs {
            let dest_blobs = self.observer_dest_blobs[obs_idx].as_slice();
            let mover_blobs = self.observer_mover_blobs[obs_idx].as_slice();
            let type_blobs = self.observer_type_blobs[obs_idx].as_slice();

            // (A) Destination declarations & closures in `obs_idx`: (c1), (c2), R10, opcapture_all.
            if !dest_blobs.is_empty() && seen_dest_sigs.insert(dest_blobs) {
                let closures_adj = build_closure_adj(dest_blobs, &self.blob_dest_closures);

                // `opcapture_all(F)`: every greedy template in ANY destination-closure
                // namespace in this observer (whether or not any context moves).
                for &db in dest_blobs {
                    if let Some(decls) = self.blob_dest_decls.get(&db) {
                        for d in decls {
                            if matches!(d.kind, DestDeclKind::GreedyTemplate(_)) {
                                opcapture_all_names.insert(d.ident.clone());
                            }
                        }
                    }
                }

                // Build quick lookup `ident -> Vec<&DestDecl>` for this observer's `dest_blobs`
                // ONLY for identifiers we actually query (`written_moving_chains` + roots).
                if !all_moving_new_chains.is_empty() {
                    let all_moving_closure = bfs_closure(&all_moving_new_chains, &closures_adj);

                    // Index `dest_decls` inside `all_moving_closure` by `ident` once for this signature.
                    let mut by_ident: HashMap<&[u8], Vec<&DestDecl>> = HashMap::new();
                    for &db in dest_blobs {
                        if let Some(decls) = self.blob_dest_decls.get(&db) {
                            for d in decls {
                                if all_moving_closure.contains(&d.ns_path) {
                                    by_ident.entry(d.ident.as_slice()).or_default().push(d);
                                }
                            }
                        }
                    }

                    // R10 shadowed roots from (c1): ANY declaration (including Namespace!)
                    // of `from_root` or `to_root` in `all_moving_closure`.
                    for root_ident in [from_root, to_root] {
                        if by_ident.contains_key(root_ident.as_slice()) {
                            shadowed_roots.insert(root_ident.clone());
                        }
                    }

                    // (c1) & (c2) capture for each identifier written in a moving context of `file`.
                    for (ident, ident_chains) in &written_moving_chains {
                        let Some(cands) = by_ident.get(*ident) else { continue };
                        let ident_closure = if ident_chains == &all_moving_new_chains {
                            &all_moving_closure
                        } else {
                            // Compute narrower closure for this specific identifier's contexts.
                            let narrow = bfs_closure(ident_chains, &closures_adj);
                            apply_c1_candidates(
                                ident,
                                cands,
                                ident_chains,
                                &narrow,
                                from_root,
                                to_root,
                                &mut capture_flags,
                                &mut non_merge_only,
                            );
                            continue;
                        };
                        apply_c1_candidates(
                            ident,
                            cands,
                            ident_chains,
                            ident_closure,
                            from_root,
                            to_root,
                            &mut capture_flags,
                            &mut non_merge_only,
                        );
                    }
                }
            }

            // (B) `opcapture(F)` in `obs_idx`: greedy templates in the closure of
            //     `all_moving_new_chains ∪ adl_moving_ns ∪ observer_moving_type_ns`.
            if !dest_blobs.is_empty() && seen_op_sigs.insert((dest_blobs, type_blobs)) {
                let mut op_seeds = all_moving_new_chains.clone();
                op_seeds.extend(adl_moving_ns.iter().cloned());
                self.collect_observer_moving_type_namespaces(obs_idx, ctx, &mut op_seeds);
                if !op_seeds.is_empty() {
                    let closures_adj = build_closure_adj(dest_blobs, &self.blob_dest_closures);
                    let op_closure = bfs_closure(&op_seeds, &closures_adj);
                    for &db in dest_blobs {
                        if let Some(decls) = self.blob_dest_decls.get(&db) {
                            for d in decls {
                                if matches!(d.kind, DestDeclKind::GreedyTemplate(_))
                                    && op_closure.contains(&d.ns_path)
                                {
                                    opcapture_map
                                        .entry(d.ident.clone())
                                        .or_default()
                                        .insert(d.ns_path.clone());
                                }
                            }
                        }
                    }
                }
            }

            // (C) Arrivals (c3 / R11) in `obs_idx`: movers arriving under `--to`
            //     whose identifier is written in a `--to`-chain context in `file`.
            if !dcw_idents.is_empty()
                && !mover_blobs.is_empty()
                && seen_mover_sigs.insert(mover_blobs)
            {
                for &mb in mover_blobs {
                    if let Some(movers) = self.blob_s5_movers.get(&mb) {
                        for m in movers {
                            if m.is_hidden_friend
                                || !dcw_idents.contains(&m.ident)
                                || !is_mover_unit(&m.unit, ctx)
                            {
                                continue;
                            }
                            let post_ns = relocate_ns_path(&m.namespace_path, ctx.rule);
                            arrivals_map
                                .entry(m.ident.clone())
                                .or_default()
                                .insert(ArrivalMover { unit: m.unit, post_ns });
                            *capture_flags.entry(m.ident.clone()).or_default() |=
                                CAPTURE_FLAG_FROM_ARRIVAL;
                            non_merge_only.insert(m.ident.clone());
                            if &m.ident == from_root || &m.ident == to_root {
                                shadowed_roots.insert(m.ident.clone());
                            }
                        }
                    } else if let Some(ents) = self.blob_root_entities.get(&mb) {
                        for e in ents {
                            if e.is_hidden_friend
                                || !dcw_idents.contains(&e.ident)
                                || !is_mover_unit(&e.unit, ctx)
                            {
                                continue;
                            }
                            let post_ns = relocate_ns_path(&e.namespace_path, ctx.rule);
                            arrivals_map
                                .entry(e.ident.clone())
                                .or_default()
                                .insert(ArrivalMover { unit: e.unit, post_ns });
                            *capture_flags.entry(e.ident.clone()).or_default() |=
                                CAPTURE_FLAG_FROM_ARRIVAL;
                            non_merge_only.insert(e.ident.clone());
                            if &e.ident == from_root || &e.ident == to_root {
                                shadowed_roots.insert(e.ident.clone());
                            }
                        }
                    }
                }
            }
        }

        // 3. Emit per-file basis extension rows (57, 58, 59).
        let mut rows: Vec<FactRow> = Vec::new();

        let entries: Vec<CaptureEntry> = capture_flags
            .into_iter()
            .map(|(ident, flags)| {
                let final_flags =
                    if flags == CAPTURE_FLAG_HAS_NAMESPACE && !non_merge_only.contains(&ident) {
                        CAPTURE_FLAG_HAS_NAMESPACE | CAPTURE_FLAG_MERGE_ONLY
                    } else {
                        flags
                    };
                CaptureEntry { ident, flags: final_flags }
            })
            .collect();
        let entry_count = entries.len() as u64;
        if entry_count > 0 {
            self.capture_counts.insert(file.to_vec(), entry_count);
            self.max_capture_entries = self.max_capture_entries.max(entry_count);
        }

        let shadowed_roots_vec: Vec<Vec<u8>> = shadowed_roots.into_iter().collect();
        let arrivals: Vec<ArrivalEntry> = arrivals_map
            .into_iter()
            .map(|(ident, movers)| ArrivalEntry { ident, movers: movers.into_iter().collect() })
            .collect();

        if !entries.is_empty() || !shadowed_roots_vec.is_empty() || !arrivals.is_empty() {
            let cap_part = CapturePart { entries, shadowed_roots: shadowed_roots_vec, arrivals };
            cap_part.validate().map_err(|e| format!("internal CapturePart invalid: {e}"))?;
            rows.push(cap_part.into_row());
        }

        if !opcapture_map.is_empty() {
            let op_part = OpCapturePart {
                entries: opcapture_map
                    .into_iter()
                    .map(|(name, nss)| OpCaptureEntry {
                        name,
                        namespaces: nss.into_iter().collect(),
                    })
                    .collect(),
            };
            op_part.validate().map_err(|e| format!("internal OpCapturePart invalid: {e}"))?;
            rows.push(op_part.into_row());
        }

        if !opcapture_all_names.is_empty() {
            let op_all_part = OpCaptureAllPart { names: opcapture_all_names.into_iter().collect() };
            op_all_part
                .validate()
                .map_err(|e| format!("internal OpCaptureAllPart invalid: {e}"))?;
            rows.push(op_all_part.into_row());
        }

        Ok(rows)
    }

    fn finish_root(&mut self, ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
        let Some(handle) = &self.handle else {
            return Ok(Vec::new());
        };

        // Also gather destination ADL call names from `AdlUsesFact` where an
        // associated namespace is already under `rule.to`.
        let mut dest_adl_calls = self.dest_adl_call_files.clone();
        for (&b, uses) in &self.blob_adl_uses {
            let Some(file) = self.blob_files.get(&b) else { continue };
            for u in uses {
                if u.is_operator || u.assoc_unknown {
                    continue;
                }
                if u.assoc_namespaces.iter().any(|ns| ns.starts_with(&ctx.rule.to)) {
                    let unqual = u
                        .callee_name
                        .split('(')
                        .next()
                        .unwrap_or(&u.callee_name)
                        .rsplit("::")
                        .next()
                        .unwrap_or(&u.callee_name)
                        .trim();
                    if !unqual.is_empty() {
                        dest_adl_calls
                            .entry(unqual.as_bytes().to_vec())
                            .or_default()
                            .insert(file.clone());
                    }
                }
            }
        }

        // Build R11 ADL watch list: arriving moving functions whose unqualified
        // name is an ADL call name in the destination (`09` §6.2 R11).
        let mut watch_funcs: BTreeMap<Vec<u8>, BTreeSet<String>> = BTreeMap::new();
        if !dest_adl_calls.is_empty() {
            if self.s5_movers_all.is_empty() {
                for (ent, _) in self.root_entities_all.values() {
                    if matches!(ent.kind, KeyKind::Function | KeyKind::FunctionTemplate)
                        && is_mover_unit(&ent.unit, ctx)
                        && dest_adl_calls.contains_key(&ent.ident)
                    {
                        watch_funcs.entry(ent.ident.clone()).or_default().insert(ent.name.clone());
                    }
                }
            } else {
                for acc in self.s5_movers_all.values() {
                    if acc.decl.func_relocated_key.is_some()
                        && is_mover_unit(&acc.decl.unit, ctx)
                        && dest_adl_calls.contains_key(&acc.decl.ident)
                    {
                        watch_funcs
                            .entry(acc.decl.ident.clone())
                            .or_default()
                            .insert(acc.decl.name.clone());
                    }
                }
            }
        }

        let adl_watch_list: Vec<AdlWatchRecord> = watch_funcs
            .into_iter()
            .map(|(ident, funcs)| {
                let files = dest_adl_calls
                    .get(&ident)
                    .map(|s| s.iter().cloned().collect())
                    .unwrap_or_default();
                AdlWatchRecord {
                    name: String::from_utf8_lossy(&ident).into_owned(),
                    arriving_functions: funcs.into_iter().collect(),
                    dest_call_files: files,
                }
            })
            .collect();

        let snap = CaptureAndS5Snapshot {
            collisions: self.collisions.iter().cloned().collect(),
            adl_watch_list,
            capture_counts: self.capture_counts.clone(),
            max_capture_entries: self.max_capture_entries,
        };
        *handle.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(snap);
        Ok(Vec::new())
    }
}

// ---------------------------------------------------------------------------
// Helpers

fn relocate_ns_path(ns_path: &[Vec<u8>], rule: &MigrateRule) -> Vec<Vec<u8>> {
    if ns_path.starts_with(&rule.from) {
        let mut out = rule.to.clone();
        out.extend_from_slice(&ns_path[rule.from.len()..]);
        out
    } else {
        ns_path.to_vec()
    }
}

fn push_new_chain_prefixes(
    ctx_ns: &[Vec<u8>],
    rule: &MigrateRule,
    common_prefix_len: usize,
    out: &mut BTreeSet<Vec<Vec<u8>>>,
) {
    if !ctx_ns.starts_with(&rule.from) {
        return;
    }
    let post = relocate_ns_path(ctx_ns, rule);
    for len in (common_prefix_len + 1)..=post.len() {
        out.insert(post[..len].to_vec());
    }
}

fn find_entity_info<'a>(ctx: &'a FoldContext<'a>, unit: &Digest) -> Option<&'a EntityInfo> {
    if let Some(info) = ctx.entities.get(unit) {
        return Some(info);
    }
    ctx.local_entities
        .iter()
        .find(|((raw, file), _)| local_unit_key(raw, file) == *unit)
        .map(|(_, info)| info)
}

fn unit_display_name(ctx: &FoldContext<'_>, unit: &Digest) -> Option<String> {
    find_entity_info(ctx, unit).map(|i| i.name.clone())
}

/// True iff `unit` is an owned entity that is NOT already a dependency entity
/// (S1): S5 tests owned candidates and never adds spurious collisions to S1
/// dependency declarations.
fn is_s5_candidate_unit(unit: &Digest, ctx: &FoldContext<'_>) -> bool {
    match find_entity_info(ctx, unit) {
        Some(info) => info.ever_owned && !info.ever_dependency,
        None => !ctx.stay_set.get(unit).is_some_and(|r| r.contains(&StayReason::S1Dependency)),
    }
}

/// True iff `unit` is a mover after the stay-set fixed point converges.
fn is_mover_unit(unit: &Digest, ctx: &FoldContext<'_>) -> bool {
    if ctx.stay_set.contains_key(unit) {
        return false;
    }
    match find_entity_info(ctx, unit) {
        Some(info) => info.ever_owned && !info.ever_dependency,
        None => true,
    }
}

fn is_assoc_type_kind(kind: KeyKind) -> bool {
    matches!(
        kind,
        KeyKind::Class
            | KeyKind::Enumeration
            | KeyKind::ClassTemplate
            | KeyKind::Specialisation
            | KeyKind::PartialSpecialisation
    )
}

fn moving_entity_post_ns(key: &Digest, ctx: &FoldContext<'_>) -> Option<Vec<Vec<u8>>> {
    if !is_mover_unit(key, ctx) {
        return None;
    }
    let info = find_entity_info(ctx, key)?;
    if info.namespace_path.starts_with(&ctx.rule.from) {
        Some(relocate_ns_path(&info.namespace_path, ctx.rule))
    } else {
        None
    }
}

fn build_closure_adj<'a>(
    dest_blobs: &[u32],
    blob_dest_closures: &'a HashMap<u32, Vec<DestClosureEdge>>,
) -> HashMap<&'a [Vec<u8>], Vec<&'a [Vec<u8>]>> {
    let mut adj: HashMap<&'a [Vec<u8>], Vec<&'a [Vec<u8>]>> = HashMap::new();
    for &b in dest_blobs {
        if let Some(edges) = blob_dest_closures.get(&b) {
            for e in edges {
                adj.entry(e.from_ns.as_slice()).or_default().push(e.to_ns.as_slice());
            }
        }
    }
    adj
}

fn bfs_closure(
    seeds: &BTreeSet<Vec<Vec<u8>>>,
    adj: &HashMap<&[Vec<u8>], Vec<&[Vec<u8>]>>,
) -> BTreeSet<Vec<Vec<u8>>> {
    let mut visited: BTreeSet<Vec<Vec<u8>>> = seeds.clone();
    let mut work: Vec<Vec<Vec<u8>>> = seeds.iter().cloned().collect();
    while let Some(cur) = work.pop() {
        if let Some(nexts) = adj.get(cur.as_slice()) {
            for &nxt in nexts {
                let nxt_owned = nxt.to_vec();
                if visited.insert(nxt_owned.clone()) {
                    work.push(nxt_owned);
                }
            }
        }
    }
    visited
}

#[allow(clippy::too_many_arguments)]
fn apply_c1_candidates(
    ident: &[u8],
    cands: &[&DestDecl],
    direct_chains: &BTreeSet<Vec<Vec<u8>>>,
    closure: &BTreeSet<Vec<Vec<u8>>>,
    from_root: &[u8],
    to_root: &[u8],
    capture_flags: &mut BTreeMap<Vec<u8>, u8>,
    non_merge_only: &mut BTreeSet<Vec<u8>>,
) {
    for d in cands {
        if !closure.contains(&d.ns_path) {
            continue;
        }
        let bit = match d.kind {
            DestDeclKind::Namespace => CAPTURE_FLAG_HAS_NAMESPACE,
            DestDeclKind::Function(_) => CAPTURE_FLAG_HAS_FUNCTION,
            DestDeclKind::GreedyTemplate(_) => {
                CAPTURE_FLAG_HAS_GREEDY_TEMPLATE | CAPTURE_FLAG_HAS_FUNCTION
            }
            DestDeclKind::Other => CAPTURE_FLAG_HAS_NON_FUNCTION,
        };
        *capture_flags.entry(ident.to_vec()).or_default() |= bit;
        // `merge-only` exemption (`09` §6.2 R5) holds ONLY for a direct
        // non-inline namespace in a new-chain namespace, never for a closure-
        // edge hit, never for a non-namespace, and never for the root names.
        let merge_eligible = d.kind == DestDeclKind::Namespace
            && !d.is_inline
            && direct_chains.contains(&d.ns_path)
            && ident != from_root
            && ident != to_root;
        if !merge_eligible {
            non_merge_only.insert(ident.to_vec());
        }
    }
}
