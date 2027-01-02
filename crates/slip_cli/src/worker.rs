//! The hidden `slip __worker` (`spec/exec.md` §8.4): `serve` over standard
//! input and output with [`PhaseTask`], which runs a job by its phase: the
//! map task (`spec/model.md` §8.5: the parse task with the semantic
//! digest's walk run on the finished unit) or the verify task
//! (`spec/verify.md` §5, [`crate::verify_job`]).
//!
//! The worker passes each observer's working directory per run to Kiln
//! (`slip_kiln::parse_observer`, Kiln WP-2121), without changing the
//! process's current directory; every path it uses is still absolute
//! (`Job.store` is, §2 "Path"). Its standard output carries protocol
//! messages only: nothing here prints there.

use std::collections::{BTreeMap, HashSet};
use std::hash::BuildHasher;
use std::io::Write;
use std::process::ExitCode;
use std::sync::Arc;

use slip_digest::map::{cause_word, counters, map_unit, map_unit_owned, with_input};
use slip_digest::symbols::Asked;
use slip_digest::{Cause, Detail, Options, ReadOnlyFiles};
use slip_exec::store::{Access, Object, Store};
use slip_exec::worker::{ImageIdentity, Job, Post, PostImage, ServeOptions, Task, serve};
use slip_kiln::diagnostics::{Capture, UnitEvidence};
use slip_kiln::openings::PlacementOptions;
use slip_kiln::placement_checks::Policy;
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::declared::Declared;
use slip_model::edits::Edits;
use slip_model::formats::content_id;
use slip_model::hash::content_digest;
use slip_model::keys::RuleTable;
use slip_model::migrate::MigrateRule;
use slip_model::owned_lists::{OwnedList, OwnedLists, encode as encode_owned_list};
use slip_model::refused_unit;
use slip_model::transform::{Ownership, TransformKind};
use slip_model::{
    Counter, Digest, ImageObject, Observer, Overlay, Phase, Shard, Status, Transform,
};
use slip_refactor::relocate::{BlobSink, ObserverFacts};

use crate::args::{SpellingQuery, WorkerArgs};
use crate::image::{Image, read_overlay_for};
use crate::migrate_run::placement;
use crate::skipped_includes::SkippedIncludes;
use crate::symbols::Compilers;
use crate::verify_job::{Params, verify_caching_diagnostics};
use crate::verify_sites::Sites;

pub mod post;
pub mod transform;

/// Opens the job's store shared into `slot`, unless `slot` holds that
/// store already (`spec/exec.md` §8.4: kept for the task's lifetime; a
/// job naming another store replaces it).
fn open_store<'s>(slot: &'s mut Option<Store>, job: &Job) -> Result<&'s Store, String> {
    let path = job.store_path();
    if slot.as_ref().is_none_or(|store| store.root() != path) {
        *slot = None;
        let store = Store::open(path, Access::Shared)
            .map_err(|e| format!("cannot open the store {}: {e}", path.display()))?;
        *slot = Some(store);
    }
    match slot.as_ref() {
        Some(store) => Ok(store),
        None => unreachable!("the store was just opened"),
    }
}

/// Parameters for harness-only round >= 1 migration planning in a worker
/// (`docs/wp/WP-272.md`, `spec/migrate.md` §9 N-D2).
#[derive(Debug, Clone)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent map products requested by the harness"
)]
pub struct MigratePlanWorker {
    pub basis_id: Digest,
    pub transform_id: Digest,
    pub sites_dir: Option<std::path::PathBuf>,
    pub judge_sites: bool,
    pub physical: bool,
    pub judged: bool,
    /// The plan left out no compile of its databases.
    closed_world: bool,
    pre: bool,
    placement: Option<placement::Pass>,
    fact_placement: Option<placement::Pass>,
}

/// The map task (`spec/model.md` §8.5): one observer through Kiln's front
/// end, the digest's walk run on the finished unit, its shard published in
/// the job's store.
///
/// The store is opened shared on the first job and kept for the task's
/// lifetime; a job naming another store replaces it. The parse itself
/// writes no file (`spec/model.md` §8.4).
#[derive(Debug, Default)]
pub struct MapTask {
    store: Option<Store>,
    /// Content ids of blobs (`OwnedList` / `FactBlob`) already published to
    /// `store` by this worker (`spec/model.md` §8.10, WP-172; WP-192). Cleared
    /// when switching stores.
    published: HashSet<Digest>,
    /// The last job's `Ownership` blob, kept while `job.files` is the same.
    kept_files: Option<(Digest, Ownership)>,
    /// The last job's base image `(img_id, ovly_id, overlay)`, kept while
    /// `job.base_image` is the same (`spec/edits.md` §8, M4; WP-464).
    kept_base_image: Option<(Digest, Digest, Arc<Overlay>)>,
    /// When set, the map job runs the M4-S0 migration survey under this rule
    /// (`spec/migrate.md` §10, WP-192): raw facts (`1..=6`, `16..=27`, `29`, `32`, `33`) are
    /// published as content-addressed `FactBlob`s and referenced by shard
    /// section 40 (`facts`).
    survey_rule: Option<MigrateRule>,
    /// The rules that lead to the image, when the walk of the source keeps
    /// the front end's symbols, and whose symbols these are (`crate::symbols`).
    symbols: Option<(RuleTable, Arc<Compilers>)>,
    survey_cover_records: bool,
    /// The plan left out no compile of its databases.
    closed_world: bool,
    survey_placement: Option<(std::path::PathBuf, placement::Pass)>,
    /// When set alongside `survey_rule`, runs round >= 1 harness migration planning
    /// under the stored basis (`docs/wp/WP-272.md`, N-D2).
    migrate_plan: Option<MigratePlanWorker>,
    /// When set, a job counts what its unit starts and does nothing else
    /// ([`crate::census`]).
    start_up_census: Option<std::path::PathBuf>,
    /// When set, a job reads the definition sets of its reader again and does
    /// nothing else.
    reread: Option<crate::migrate_run::reread::Rereader>,
    /// A judge compares its parses with the plain maps ([`map_parse_options`]).
    judged: bool,
    /// The transform thread of a script request (`docs/wp/WP-092.md` rule
    /// 2), started at its first job.
    script: transform::ScriptThread,
    /// The transform thread's stack: the worker's `--worker-stack`; 0
    /// (the default) is [`crate::args::DEFAULT_WORKER_STACK`].
    script_stack: usize,
}

impl MapTask {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_survey(survey_rule: Option<MigrateRule>) -> Self {
        Self { survey_rule, ..Self::default() }
    }

    pub fn with_migrate(
        survey_rule: Option<MigrateRule>,
        migrate_plan: Option<MigratePlanWorker>,
    ) -> Self {
        Self { survey_rule, migrate_plan, ..Self::default() }
    }
}

/// What the transform thread keeps from one script job to the next
/// (`docs/wp/WP-092.md` rule 2): the loaded transform, and the store and
/// the blobs published to it as [`MapTask`] keeps them.
pub(crate) struct ScriptState<'l> {
    pub(crate) loaded: transform::LoadedScript<'l>,
    store: Option<Store>,
    published: HashSet<Digest>,
    kept_base_image: Option<(Digest, Digest, Arc<Overlay>)>,
}

impl<'l> ScriptState<'l> {
    pub(crate) fn new(loaded: transform::LoadedScript<'l>) -> Self {
        ScriptState { loaded, store: None, published: HashSet::new(), kept_base_image: None }
    }
}

/// The shard of the map job `job` of the script request `transform`
/// (`request` its id), on the transform thread: the map job of a
/// transform ([`map_shard`]) parsed on the calling thread, where the
/// transform was loaded, with its ownership's owned lists as any map job
/// of a script request forms them.
///
/// # Errors
///
/// As [`map_shard`]'s.
pub(crate) fn map_script_job(
    job: &Job,
    transform: &Transform,
    request: Digest,
    state: &mut ScriptState<'_>,
) -> Result<Shard, String> {
    if state.store.as_ref().is_some_and(|s| s.root() != job.store_path()) {
        state.published.clear();
        state.kept_base_image = None;
    }
    let store = open_store(&mut state.store, job)?;
    let base_img = match job.base_image {
        None => None,
        Some(id) => Some(read_base_image_overlay(store, id, &mut state.kept_base_image)?),
    };
    let owned = owned_for_map(None, Some(transform));
    map_shard_with_reach_net(
        &job.observer,
        job.round,
        true,
        Some((transform, request)),
        owned.map(|(id, o)| (id, o, store, &mut state.published)),
        false,
        Some(&mut state.loaded),
        base_img.as_ref().map(|(img_id, ovly_id, ovly)| (*img_id, *ovly_id, ovly.as_ref(), store)),
        None,
        false,
    )
}

/// Reads and validates the `IMAG` object `img_id` and its single `OVLY`
/// (`spec/edits.md` §8, M4; WP-464), reusing `kept` while `img_id` matches.
///
/// `ImageObject::base` is history only and is NEVER read or chained here:
/// parsing an image always applies ONE overlay directly over the original
/// files.
pub(crate) fn read_base_image_overlay(
    store: &Store,
    img_id: Digest,
    kept: &mut Option<(Digest, Digest, Arc<Overlay>)>,
) -> Result<(Digest, Digest, Arc<Overlay>), String> {
    if let Some((kept_id, ovly_id, ovly)) = kept
        && *kept_id == img_id
    {
        return Ok((*kept_id, *ovly_id, Arc::clone(ovly)));
    }
    let img_path = store.object_path(Object::Image, &img_id);
    let img_bytes = store
        .read_object(Object::Image, &img_id)
        .map_err(|e| format!("cannot read base image {img_id}: {e}"))?
        .ok_or_else(|| {
            format!("base image {img_id} is not in the store ({})", img_path.display())
        })?;
    let (img, actual_img) = ImageObject::from_bytes_with_id(&img_bytes)
        .map_err(|e| format!("{} is not a valid IMAG file: {e}", img_path.display()))?;
    if actual_img != img_id {
        return Err(format!(
            "{} has the content id {actual_img}, not {img_id}",
            img_path.display()
        ));
    }
    let ovly_id = img.overlay;
    let ovly_path = store.object_path(Object::Overlay, &ovly_id);
    let ovly_bytes = store
        .read_object(Object::Overlay, &ovly_id)
        .map_err(|e| format!("cannot read overlay {ovly_id} of base image {img_id}: {e}"))?
        .ok_or_else(|| {
            format!(
                "overlay {ovly_id} of base image {img_id} is not in the store ({})",
                ovly_path.display()
            )
        })?;
    let (overlay, actual_ovly) = Overlay::from_bytes_with_id(&ovly_bytes)
        .map_err(|e| format!("{} is not a valid OVLY file: {e}", ovly_path.display()))?;
    if actual_ovly != ovly_id {
        return Err(format!(
            "{} has the content id {actual_ovly}, not {ovly_id}",
            ovly_path.display()
        ));
    }
    let ovly = Arc::new(overlay);
    *kept = Some((img_id, ovly_id, Arc::clone(&ovly)));
    Ok((img_id, ovly_id, ovly))
}

/// Reads, checks, and decodes the `Ownership` blob `id` (`Job.files`, WP-172),
/// reusing `kept` while `id` matches.
fn read_files(
    store: &Store,
    id: Digest,
    kept: &mut Option<(Digest, Ownership)>,
) -> Result<Ownership, String> {
    if let Some((kept_id, o)) = kept
        && *kept_id == id
    {
        return Ok(o.clone());
    }
    let path = store.blob_path(&id);
    let bytes = store
        .read_blob(&id)
        .map_err(|e| format!("cannot read the files blob {id}: {e}"))?
        .ok_or_else(|| format!("the files blob {id} is not in the store ({})", path.display()))?;
    let ownership = Ownership::from_bytes(&bytes)
        .map_err(|e| format!("{} is not a valid ownership blob: {e}", path.display()))?;
    crate::commands::entries_on_disk(&ownership).map_err(|e| format!("{}: {e}", path.display()))?;
    *kept = Some((id, ownership.clone()));
    Ok(ownership)
}

/// Which `(files_id, ownership)` a map job forms section 43 under (WP-172):
/// `job.files` when present, else a `script` transform's `ownership` (encoded
/// in v3 form); never a native `rename` transform.
fn owned_for_map<'a>(
    files: Option<(Digest, &'a Ownership)>,
    transform: Option<&'a Transform>,
) -> Option<(Digest, &'a Ownership)> {
    if let Some(f) = files {
        return Some(f);
    }
    let t = transform?;
    match t.kind {
        TransformKind::Script => Some((content_digest(&t.ownership.to_bytes()), &t.ownership)),
        TransformKind::Rename => None,
    }
}

/// Counter name for a cause raised while forming owned lists
/// (`spec/model.md` §8.12, WP-172 Stage 2).
fn owned_cause_counter(cause: Cause) -> String {
    match cause {
        Cause::Unsupported(text) | Cause::Unaccounted(text) => {
            format!("map.owned.cause.{}.{}", cause.name(), cause_word(text))
        }
        Cause::Pending(area) => format!("map.owned.cause.pending.{}", area.name()),
        _ => format!("map.owned.cause.{}", cause.name()),
    }
}

/// Encodes each `OwnedList`, publishes it via [`Store::publish_blob`] unless
/// its content id is already in `published`, and returns section 43 with its
/// `map.owned.*` counters (`spec/model.md` §8.12, WP-172).
///
/// Fail-closed: if `unkeyed > 0` or `owned_causes` is non-empty, no partial or
/// tainted list blob is published (`lists` is empty), `map.owned.incomplete`
/// is set to `1`, and each cause is counted under `map.owned.cause.<...>`.
fn publish_owned_lists<S: BuildHasher>(
    store: &Store,
    files_id: Digest,
    lists: &[OwnedList],
    unkeyed: u64,
    owned_causes: &[Cause],
    published: &mut HashSet<Digest, S>,
) -> Result<(OwnedLists, Vec<Counter>), String> {
    if unkeyed > 0 || !owned_causes.is_empty() {
        let mut by_name: BTreeMap<String, u64> = BTreeMap::from([
            ("map.owned.bytes".to_owned(), 0),
            ("map.owned.incomplete".to_owned(), 1),
            ("map.owned.lists".to_owned(), 0),
            ("map.owned.local".to_owned(), 0),
            ("map.owned.spaces".to_owned(), 0),
            ("map.owned.unkeyed".to_owned(), unkeyed),
            ("map.owned.wide".to_owned(), 0),
        ]);
        for &cause in owned_causes {
            *by_name.entry(owned_cause_counter(cause)).or_default() += 1;
        }
        let counters = by_name.into_iter().map(|(name, value)| Counter { name, value }).collect();
        return Ok((OwnedLists { files: files_id, lists: Vec::new() }, counters));
    }

    let mut ids: Vec<Digest> = Vec::with_capacity(lists.len());
    let mut spaces_total: u64 = 0;
    let mut wide_total: u64 = 0;
    let mut local_total: u64 = 0;
    let mut bytes_total: u64 = 0;
    for list in lists {
        let bytes = encode_owned_list(list);
        let id = content_digest(&bytes);
        if !published.contains(&id) {
            let stored = store
                .publish_blob(&bytes)
                .map_err(|e| format!("cannot publish owned list {id}: {e}"))?;
            debug_assert_eq!(stored, id);
            published.insert(id);
        }
        spaces_total += list.spaces.len() as u64;
        for space in &list.spaces {
            wide_total += space.wide.len() as u64;
            local_total += space.local.len() as u64;
        }
        bytes_total += bytes.len() as u64;
        ids.push(id);
    }
    ids.sort();
    ids.dedup();
    let counters = [
        ("map.owned.bytes", bytes_total),
        ("map.owned.lists", ids.len() as u64),
        ("map.owned.local", local_total),
        ("map.owned.spaces", spaces_total),
        ("map.owned.unkeyed", 0),
        ("map.owned.wide", wide_total),
    ]
    .iter()
    .map(|&(name, value)| Counter { name: name.to_owned(), value })
    .collect();
    Ok((OwnedLists { files: files_id, lists: ids }, counters))
}

impl MapTask {
    /// The answer of a worker that was started for something else than a map.
    fn other_job(&mut self, job: &Job) -> Option<Result<Shard, String>> {
        if let Some(dir) = &self.start_up_census {
            return Some(crate::census::job(dir, &job.observer, job.round));
        }
        self.reread.as_mut().map(|reread| reread.job(&job.observer, job.round))
    }
}

impl Task for MapTask {
    fn coordinator_image(&mut self, image: ImageIdentity) {
        let _ = crate::survey_key::accept_coordinator_image(image);
    }

    fn run(&mut self, job: &Job) -> Result<Shard, String> {
        if job.phase != Phase::Map {
            return Err(format!(
                "the map task runs phase map only; the job is of phase {}",
                phase_name(job.phase)
            ));
        }
        // spec/exec.md §8.4: a job that does not fit its phase is `Err`,
        // naming the field.
        if job.post.is_some() {
            return Err("a map job with a post".to_owned());
        }
        if job.files.is_some() && job.transform.is_some() {
            return Err("a map job with both files and a transform".to_owned());
        }
        if self.store.as_ref().is_some_and(|s| s.root() != job.store_path()) {
            self.published.clear();
            self.kept_files = None;
            self.kept_base_image = None;
        }
        if let Some(shard) = self.other_job(job) {
            return shard;
        }
        let store = open_store(&mut self.store, job)?;
        let base_img = match job.base_image {
            None => None,
            Some(id) => Some(read_base_image_overlay(store, id, &mut self.kept_base_image)?),
        };
        // spec/edits.md §8.1 (WP-074): with a transform, the request is
        // read and checked, and a kind this worker does not run refused,
        // before anything is parsed.
        let transform = match &job.transform {
            None => None,
            Some(id) => Some((transform::read_transform(store, id)?, *id)),
        };
        // docs/wp/WP-092.md: a script request's jobs run on the transform
        // thread, which loaded the transform once.
        if let Some((t, id)) = &transform
            && t.kind == TransformKind::Script
        {
            if self.survey_rule.is_some() {
                return Err("a survey map job with a transform".to_owned());
            }
            let stack = match self.script_stack {
                0 => usize::try_from(crate::args::DEFAULT_WORKER_STACK).unwrap_or(usize::MAX),
                n => n,
            };
            return self.script.run(job, t, *id, stack);
        }
        let files = match job.files {
            None => None,
            Some(id) => Some((id, read_files(store, id, &mut self.kept_files)?)),
        };
        if let Some(rule) = &self.survey_rule {
            if transform.is_some() {
                return Err("a survey map job with a transform".to_owned());
            }
            let Some((files_id, ownership)) = &files else {
                return Err("a survey map job without files".to_owned());
            };
            if let Some(mp) = &self.migrate_plan {
                return map_shard_migrate_plan(
                    &job.observer,
                    job.round,
                    true,
                    rule,
                    (*files_id, ownership),
                    (mp, self.symbols.as_ref().map(|(rules, by)| by.asked(&job.observer, rules))),
                    job.plan,
                    base_img.as_ref(),
                    store,
                    &mut self.published,
                );
            }
            if self.survey_cover_records && job.round != 0 {
                return Err("cover records require a round-0 survey job".to_owned());
            }
            return map_shard_survey(
                &job.observer,
                job.round,
                (self.survey_cover_records, self.closed_world),
                rule,
                (*files_id, ownership),
                self.survey_placement.as_ref().map(|(dir, pass)| (dir.as_path(), pass)),
                store,
                &mut self.published,
            );
        }
        let owned = owned_for_map(
            files.as_ref().map(|(id, o)| (*id, o)),
            transform.as_ref().map(|(t, _)| t),
        );
        let symbols = self.symbols.as_ref().filter(|_| transform.is_none() && files.is_none());
        map_shard_with_reach_net(
            &job.observer,
            job.round,
            true,
            transform.as_ref().map(|(t, id)| (t, *id)),
            owned.map(|(id, o)| (id, o, store, &mut self.published)),
            false,
            None,
            base_img
                .as_ref()
                .map(|(img_id, ovly_id, ovly)| (*img_id, *ovly_id, ovly.as_ref(), store)),
            symbols.map(|(rules, by)| (store, by.asked(&job.observer, rules))),
            self.judged,
        )
    }
}

/// The transform's section and counters for an `ok` unit of the map job of
/// the request `id`: the transform ran, and its section names the job's
/// request (the rename is given `id`; this checks that a transform did not
/// name another).
///
/// # Errors
///
/// The transform did not run, or its section's `transform` is not `id`: a
/// defect of Slip, which fails the job.
fn checked_edits(
    edits: Option<(Edits, Vec<Counter>)>,
    id: Digest,
) -> Result<(Edits, Vec<Counter>), String> {
    let Some((section, counters)) = edits else {
        return Err("the unit is ok and the transform did not run".to_owned());
    };
    if section.transform != id {
        return Err(format!(
            "the edits name the request {}, not the job's {id}",
            section.transform
        ));
    }
    Ok((section, counters))
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Map => "map",
        Phase::Verify => "verify",
    }
}

/// The shard of phase `map` of one observer (`spec/model.md` §8.5): the
/// parse task's, with the walk run inside its closure on the front end's
/// thread when the unit has no error (rules none, detail `none`, no
/// names). An `ok` shard gets the walk's `digests` and counters; a shard
/// that is not `ok` drops the walk's result. A walk that reported an error
/// (too little stack, a buffer that is not an input) is `Err`: the job
/// fails.
///
/// With `negatives` (the map task's, always) the parse records Kiln's
/// lookup log and a shard with `inputs` gets its negative inputs
/// (`spec/model.md` §8.6, work package WP-117) and its found lookups
/// (§8.8, work package WP-135). Without, it is the parse of before WP-117:
/// what the measurement of the log's cost compares against
/// (`spec/landed/verify/WP-117.md`).
///
/// # Errors
///
/// The parse task's, the walk's (above), and `negatives::record`'s (the
/// tree changed during the parse).
pub fn map_observer(observer: &Observer, round: u64, negatives: bool) -> Result<Shard, String> {
    map_shard(observer, round, negatives, None, None)
}

/// Enforces that `ParseOptions::written` is enabled whenever
/// `Options::reach_net` is on (WP-122 FR2 M1): without `decl_extents`,
/// `UnitLocator` has no exact extents and `reach_net` fails closed TU-wide.
pub(crate) fn ensure_reach_net_written(parse: &mut ParseOptions, reach_net: bool) {
    if reach_net {
        parse.written = true;
    }
}

/// [`map_observer`], and with `transform` (the request and its id) the map
/// job of a transform (`spec/edits.md` §8.1; work package WP-074): the
/// parse also records Kiln's preprocessing record (`ParseOptions::pp_record`;
/// every map parse records the written-reference tables,
/// `ParseOptions::written`, which the digest reads), the walk runs as without, and
/// then, in the same closure and on a walk that succeeded,
/// [`transform::run_transform`] over the same input. An `ok` shard gets
/// `edits` and the `edits.*` counters beside the walk's; a shard that is
/// not `ok` has no `edits`. With `owned` (WP-172), the walk also forms
/// per-file owned lists under the run's files, publishes each list as a
/// blob, writes section 43 (`owned_lists`), and emits `map.owned.*` counters
/// on an `ok` shard. Without `transform` or `owned` this is M1's map task,
/// byte for byte.
///
/// # Errors
///
/// [`map_observer`]'s; the transform's (an `Err` of the native rename fails
/// the job, §4.6); an `edits` section whose `transform` is not the job's
/// request id; publishing an `OwnedList` blob fails.
fn map_shard(
    observer: &Observer,
    round: u64,
    negatives: bool,
    transform: Option<(&Transform, Digest)>,
    owned: Option<(Digest, &Ownership, &Store, &mut HashSet<Digest>)>,
) -> Result<Shard, String> {
    map_shard_with_reach_net(
        observer, round, negatives, transform, owned, false, None, None, None, false,
    )
}

/// Kiln recording options for plain / judge / transform map passes (WP-482).
#[allow(
    clippy::fn_params_excessive_bools,
    reason = "maps independent map-job mode switches directly to ParseOptions"
)]
pub(crate) fn map_parse_options(
    negatives: bool,
    has_transform: bool,
    has_owned: bool,
    reach_net: bool,
    on_calling_thread: bool,
    judged: bool,
) -> ParseOptions<'static> {
    let mut parse = ParseOptions::default();
    parse.lookups = negatives;
    // The judge compares the digests of its parses with this one's. The option has the
    // front end evaluate more, which can change what it records of a value
    // (`spec/landed/migrate/WP-1135.md`). Nothing here reads its rows.
    parse.odr_uses = judged;
    // Every digested parse records the written-reference table: the
    // digest's ledger of written names reads it (`spec/digest.md` §2.4,
    // WP-156 fix round 3, L0). Plain `slip parse` never reads
    // `decl_extents` (WP-210); transform map jobs, and the reach net
    // (`ensure_reach_net_written`), enable full `written` (both tables).
    if has_transform {
        parse.written = true;
    } else {
        parse.written_refs = true;
    }
    ensure_reach_net_written(&mut parse, reach_net);
    // An owned walk classifies files under per-file ownership, which reads
    // the inclusion rows of the preprocessing record (`spec/verify.md`
    // §2.1, WP-180); without them every file is read-only.
    if has_transform || has_owned {
        parse.pp_record = true;
    }
    // A loaded transform runs only on the thread that loaded it, which
    // parses (`docs/wp/WP-092.md` rule 2).
    parse.on_calling_thread = on_calling_thread;
    parse
}

/// Kiln recording options for survey placement discover / rediscover (WP-482).
pub(crate) fn survey_discover_parse_options<'a>(
    options: &'a PlacementOptions,
    checks: Option<&'a Policy<'a>>,
) -> ParseOptions<'a> {
    let mut parse = ParseOptions::default();
    parse.placement = Some(options);
    parse.resolve_skipped_includes = true;
    parse.placement_checks = checks;
    parse.decl_extents_only = true;
    parse.pp_record = true;
    parse
}

/// Kiln recording options for strict or qualified round-0 survey (WP-482).
pub(crate) fn survey_plan_parse_options<'a>(
    options: Option<&'a PlacementOptions>,
    checks: Option<&'a Policy<'a>>,
) -> ParseOptions<'a> {
    let mut parse = ParseOptions::default();
    parse.placement = options;
    parse.resolve_skipped_includes = options.is_some();
    parse.placement_checks = checks;
    parse.lookups = true;
    parse.written = true;
    parse.pp_record = true;
    parse.odr_uses = true;
    parse
}

/// Kiln recording options for placement check / recheck (WP-482).
pub(crate) fn placement_check_parse_options() -> ParseOptions<'static> {
    let mut parse = ParseOptions::default();
    parse.pp_record = true;
    parse.resolve_skipped_includes = true;
    parse
}

/// Kiln recording options for round >= 1 placement discover / rediscover (WP-482).
pub(crate) fn round_discover_parse_options<'a>(
    options: &'a PlacementOptions,
    checks: Option<&'a Policy<'a>>,
) -> ParseOptions<'a> {
    let mut parse = ParseOptions::default();
    parse.placement = Some(options);
    parse.resolve_skipped_includes = true;
    parse.placement_checks = checks;
    parse.written = true;
    parse.no_written_ref_keys = true;
    parse.pp_record = true;
    parse
}

/// Kiln recording options for round >= 1 plan map (WP-482).
pub(crate) fn round_plan_parse_options<'a>(
    negatives: bool,
    placement: Option<&'a PlacementOptions>,
    checks: Option<&'a Policy<'a>>,
    fact_placement: Option<slip_kiln::PlacementPolicy<'a>>,
) -> ParseOptions<'a> {
    let mut parse = ParseOptions::default();
    parse.placement = placement;
    parse.resolve_skipped_includes = placement.is_some() || fact_placement.is_some();
    parse.placement_checks = checks;
    parse.fact_placement = fact_placement;
    parse.lookups = negatives;
    parse.written = true;
    parse.pp_record = true;
    parse.odr_uses = true;
    parse
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn map_shard_with_reach_net(
    observer: &Observer,
    round: u64,
    negatives: bool,
    transform: Option<(&Transform, Digest)>,
    owned: Option<(Digest, &Ownership, &Store, &mut HashSet<Digest>)>,
    reach_net: bool,
    mut script: Option<&mut transform::LoadedScript<'_>>,
    base_image: Option<(Digest, Digest, &Overlay, &Store)>,
    symbols: Option<(&Store, Asked<'_>)>,
    judged: bool,
) -> Result<Shard, String> {
    let rules = RuleTable::empty();
    let options = Options {
        rules: &rules,
        read_only: slip_digest::ReadOnly::EVERY_FILE,
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
        detail: Detail::None,
        names: false,
        rule_use: false,
        reach_net,
        tokens: &[],
        owned_lists: false,
        symbols: symbols.map(|(_, asked)| asked),
    };
    let identity = |path: &[u8]| path.to_vec();
    let parse = map_parse_options(
        negatives,
        transform.is_some(),
        owned.is_some(),
        options.reach_net,
        script.is_some(),
        judged,
    );
    let ownership = owned.as_ref().map(|(_, o, _, _)| *o);
    let directory = &observer.command.directory;
    let (mut shard, ran) = match base_image {
        None => parse_observer_with(observer, Phase::Map, round, parse, |unit| {
            let places = unit.lookups().map(|l| {
                (
                    crate::negatives::places(directory, l),
                    crate::negatives::found_places(directory, l),
                )
            });
            let walked = match ownership {
                Some(o) => map_unit_owned(unit, o, &identity),
                None => map_unit(unit, &options, &identity),
            };
            // §8.1: the transform is entered once the walk's output is
            // complete, and only after a walk that succeeded.
            let edits = match (transform, &walked) {
                (Some((t, id)), Some(Ok(_))) => Some(with_input(unit, &identity, |input| {
                    transform::run_request(t, id, unit, input, script, false)
                })),
                _ => None,
            };
            (walked, places, edits)
        })?,
        Some((img_id, ovly_id, overlay, store)) => {
            // M4 (§4.3): parse directly through the image's single overlay over
            // the original files — never chaining overlays.
            let mut loaded = post::Loaded::new(overlay, ovly_id);
            loaded.index()?;
            loaded.load(store, &mut std::iter::once(observer.main.path.as_slice()))?;
            loop {
                let mut opts = parse;
                opts.overlay = loaded.entries();
                #[cfg(test)]
                if !opts.overlay.is_empty() && tests::OMIT_LOADED_OVERLAY.replace(false) {
                    opts.overlay = &[];
                }
                let l = &loaded;
                let (mut sh, step) =
                    parse_observer_with(observer, Phase::Map, round, opts, |unit| {
                        let read = post::reads(unit);
                        let missing = l.missing(unit.inputs(), &read);
                        if !missing.is_empty() {
                            return (read, missing, None);
                        }
                        let places = unit.lookups().map(|lk| {
                            (
                                crate::negatives::places(directory, lk),
                                crate::negatives::found_places(directory, lk),
                            )
                        });
                        let walked = match ownership {
                            Some(o) => map_unit_owned(unit, o, &identity),
                            None => map_unit(unit, &options, &identity),
                        };
                        let edits = match (transform, &walked) {
                            (Some((t, id)), Some(Ok(_))) => {
                                Some(with_input(unit, &identity, |input| {
                                    let script = script.as_deref_mut();
                                    // Its bytes are an image's, not the tree's:
                                    // nothing is written unjudged there.
                                    transform::run_request(t, id, unit, input, script, true)
                                }))
                            }
                            _ => None,
                        };
                        (read, missing, Some((walked, places, edits)))
                    })?;
                let Some((read, missing, ran)) = step else {
                    sh.base_image = Some(img_id);
                    break (sh, None);
                };
                if !missing.is_empty() {
                    if loaded.load_indices(store, &mut missing.into_iter())? == 0 {
                        unreachable!("missing overlay files are files not given");
                    }
                    continue;
                }
                finish_base_map(&mut sh, img_id, &loaded, &read)?;
                break (sh, ran);
            }
        }
    };
    let (walked, places, edits) = ran.map_or((None, None, None), |(w, p, e)| (w, p, e));
    // An `Err` of the transform fails the job, whatever the outcome.
    let edits = edits.map(|ran| ran.and_then(|e| e)).transpose()?;
    if negatives
        && let Some(inputs) = &shard.inputs
        && let Some((missed, found)) = places
    {
        shard.found = Some(crate::negatives::record(found, inputs)?);
        shard.negatives = Some(missed);
    }
    let output = match walked {
        Some(Ok(output)) => output,
        Some(Err(e)) => return Err(e),
        None => return Ok(shard),
    };
    if shard.outcome.status == Status::Ok {
        shard.counters.extend(counters(&output));
        if let Some((_, id)) = transform {
            let (ran, uncovered, more) = match edits {
                Some(r) => (Some((r.edits, r.counters)), r.uncovered, r.more),
                None => (None, None, None),
            };
            let (section, edit_counters) = checked_edits(ran, id)?;
            shard.counters.extend(edit_counters);
            shard.edits = Some(section);
            shard.uncovered = uncovered;
            shard.line_edits = more;
        }
        if let Some((files_id, _, store, published)) = owned {
            let (section, owned_counters) = publish_owned_lists(
                store,
                files_id,
                &output.owned_lists,
                output.owned_unkeyed,
                &output.owned_causes,
                published,
            )?;
            shard.counters.extend(owned_counters);
            shard.owned_lists = Some(section);
        }
        if let Some((store, _)) = symbols {
            shard.symbols = Some(crate::symbols::publish(
                store,
                &observer.main.path,
                &output.symbols,
                &output.owners,
            )?);
        }
        shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
        shard.digests = Some(output.digests);
        shard.names = Some(slip_model::names::Names {
            units: output
                .name_strings
                .iter()
                .map(|n| slip_model::names::NamesEntry { key: n.key, names: n.names })
                .collect(),
            notes: Vec::new(),
        });
    }
    Ok(shard)
}

/// Mark an image only after the final parse accounts for every overlay input.
fn finish_base_map(
    shard: &mut Shard,
    img_id: Digest,
    loaded: &post::Loaded<'_>,
    read: &[post::Read],
) -> Result<(), String> {
    if let Some(inputs) = &shard.inputs
        && let Some(bad) = loaded.not_overlaid(inputs, read)
    {
        return Err(format!(
            "base image {img_id}: overlay file {} was not read through the overlay",
            crate::image::show_path(bad)
        ));
    }
    shard.base_image = Some(img_id);
    Ok(())
}

/// [`BlobSink`] backed by a [`Store`] with an in-worker deduplication cache
/// (`WP-175` decision 2: never re-publishes a blob whose content id is already
/// in the worker's cache or on disk in the store).
struct StoreBlobSink<'a> {
    store: &'a Store,
    published: &'a mut HashSet<Digest>,
}

impl BlobSink for StoreBlobSink<'_> {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        if self.published.contains(id) {
            return Ok(true);
        }
        Ok(self.store.blob_path(id).is_file())
    }

    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        let stored = self
            .store
            .publish_blob(bytes)
            .map_err(|e| format!("cannot publish fact blob {id}: {e}"))?;
        debug_assert_eq!(stored, *id);
        self.published.insert(stored);
        Ok(())
    }
}

fn survey_counters(facts: &ObserverFacts) -> Vec<Counter> {
    let mut out: Vec<Counter> = [
        ("m4.s0.fact_bytes", facts.survey_fact_bytes),
        ("m4.s0.directive_table_passes", facts.directive_table_passes),
        ("m4.survey.owned_refs_bytes", facts.owned_refs_bytes),
        ("m4.survey.paired_routes", facts.paired_routes),
    ]
    .map(|(name, value)| Counter { name: name.to_owned(), value })
    .into();
    // WP-255: Kiln's directive witness answers, by gap reason.
    out.extend(
        facts
            .directive_witnesses
            .iter()
            .map(|(name, &value)| Counter { name: name.clone(), value }),
    );
    out
}

/// Map job for round 0 of `slip migrate run`, the survey (WP-192): parses one observer
/// with `lookups`, `written`, and `pp_record`, runs the semantic digest walk
/// once under `rule` and `ownership`, extracts all raw facts (`1..=6`,
/// `16..=27`, `29`, `32`, `33`) reusing that digest output, publishes content-addressed
/// `FactBlob`s to `store`, and writes section 40 (`facts`), `digests`,
/// `names`, and the survey counters on an `ok` shard, with section 65 (`made_by`):
/// this process's own image and the job's `Ownership` blob `files_id` (design 254r2
/// §1.2; no `made_by` when the image cannot be read, and such a shard is never reused).
/// A DECL request reuses this parse for the additional unruled cover records walk.
/// Round-0 placement discover / rediscover pass (WP-482): runs only
/// `discover_survey_placements` and publishes `{observer}.placement`. Never
/// computes a semantic digest, raw facts, or cover records.
fn map_survey_discover(
    observer: &Observer,
    round: u64,
    rule: &MigrateRule,
    ownership: &Ownership,
    dir: &std::path::Path,
    pass: &placement::Pass,
) -> Result<Shard, String> {
    debug_assert!(pass.discovering());
    let options = pass.options();
    let checks = pass.policy();
    let parse = survey_discover_parse_options(&options, checks.as_ref());
    let (shard, ran) = parse_observer_with(observer, Phase::Map, round, parse, |unit| {
        let discovered = (unit.errors() == 0).then(|| {
            let classify_path = |file| -> Vec<u8> {
                if let Some(real) = unit.real_path(file) {
                    return real.to_vec();
                }
                let name = unit.sm().file_name(file);
                if name.starts_with('<') {
                    return name.as_bytes().to_vec();
                }
                Vec::new()
            };
            slip_refactor::relocate::discover_survey_placements(
                unit,
                rule,
                ownership,
                &classify_path,
            )
        });
        let evidence = pass.evidence(unit);
        (discovered, evidence)
    })?;
    if let Some((discovered, evidence)) = ran {
        if let Some(res) = discovered {
            res?;
        }
        if shard.outcome.status == Status::Ok {
            evidence.publish(dir, &observer.id)?;
        }
    }
    Ok(shard)
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "writes survey facts, digests, and placement evidence after one parse"
)]
fn map_shard_survey(
    observer: &Observer,
    round: u64,
    asked: (bool, bool),
    rule: &MigrateRule,
    (files_id, ownership): (Digest, &Ownership),
    placement: Option<(&std::path::Path, &placement::Pass)>,
    store: &Store,
    published: &mut HashSet<Digest>,
) -> Result<Shard, String> {
    if let Some((dir, placement::Pass::Preprocess)) = placement {
        return placement::excluded::job(store, dir, observer, round);
    }
    if let Some((dir, pass @ placement::Pass::Check(..))) = placement {
        return map_placement_check(observer, round, Some(dir), pass);
    }
    if let Some((dir, pass)) = placement
        && pass.discovering()
    {
        return map_survey_discover(observer, round, rule, ownership, dir, pass);
    }
    let options = placement.map(|(_, pass)| pass.options());
    let checks = placement.and_then(|(_, pass)| pass.policy());
    let parse = survey_plan_parse_options(options.as_ref(), checks.as_ref());
    let directory = &observer.command.directory;
    let (mut shard, ran) = parse_observer_with(observer, Phase::Map, round, parse, |unit| {
        let places = unit.lookups().map(|l| {
            (crate::negatives::places(directory, l), crate::negatives::found_places(directory, l))
        });
        let walked = (unit.errors() == 0).then(|| survey_walk(unit, rule, ownership, asked));
        let evidence = placement.map(|(_, pass)| pass.evidence(unit));
        (walked, places, evidence)
    })?;
    let (walked, places, evidence) = ran.unwrap_or((None, None, None));
    if let Some(inputs) = &shard.inputs
        && let Some((missed, found)) = places
    {
        shard.found = Some(crate::negatives::record(found, inputs)?);
        shard.negatives = Some(missed);
    }
    if shard.outcome.status == Status::Ok
        && let Some(((dir, _), evidence)) = placement.zip(evidence)
    {
        evidence.publish(dir, &observer.id)?;
    }
    finish_survey(shard, walked, files_id, store, published)
}

type SurveyWalk = (slip_digest::Output, ObserverFacts, Option<Vec<u8>>);

fn survey_walk(
    unit: &slip_kiln::Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    (cover_records, closed_world): (bool, bool),
) -> Result<SurveyWalk, String> {
    let identity = |path: &[u8]| path.to_vec();
    with_input(unit, &identity, |input| {
        let rules =
            RuleTable::new(vec![rule.to_key_rule()]).map_err(|e| format!("rule table: {e}"))?;
        let classify_path = |file| -> Vec<u8> {
            if let Some(real) = unit.real_path(file) {
                return real.to_vec();
            }
            let name = input.sm.file_name(file);
            if name.starts_with('<') {
                return name.as_bytes().to_vec();
            }
            Vec::new()
        };
        let ro = ReadOnlyFiles::new(Some(ownership), input.sm, &classify_path);
        let options = slip_refactor::relocate::digest_options(&rules, &ro);
        let digest_out = slip_digest::digest(input, &options);
        let obs_facts = slip_refactor::relocate::extract_with_declarations(
            unit,
            &digest_out,
            rule,
            ownership,
            &classify_path,
            None,
            closed_world,
        )?;
        let records = if cover_records {
            let records = slip_digest::records::cover_records(input)?;
            Some(crate::declare::cover_records::encode_survey(
                &records,
                slip_kiln::preprocess::owned_definitions(unit, ownership),
            ))
        } else {
            None
        };
        Ok::<_, String>((digest_out, obs_facts, records))
    })?
}

fn finish_survey(
    mut shard: Shard,
    walked: Option<Result<SurveyWalk, String>>,
    files_id: Digest,
    store: &Store,
    published: &mut HashSet<Digest>,
) -> Result<Shard, String> {
    let (output, obs_facts, cover_records) = match walked {
        Some(Ok(pair)) => pair,
        // Without its mark this would be read as the end of a worker (WP-1007).
        Some(Err(e)) => return Err(refused_unit::message(&e, None)),
        None => return Ok(shard),
    };
    if shard.outcome.status == Status::Ok {
        shard.counters.extend(counters(&output));
        let mut sink = StoreBlobSink { store, published };
        let facts_section = slip_refactor::relocate::publish_facts(&obs_facts, &mut sink)?;
        shard.facts = Some(facts_section);
        let applied = output.applied_pending.as_ref();
        if let Some(sites) = applied.filter(|p| !p.groups.is_empty()) {
            shard.counters.push(Counter {
                name: crate::migrate_run::pending::APPLIED.to_owned(),
                value: sites.groups.len() as u64,
            });
        }
        shard.pending_sites = crate::migrate_run::pending::publish(
            store,
            output.ownership_pending.as_ref().or(applied),
            // Judged on the post-image alone: a survey's walk says nothing.
            &output.skipped_includes,
        )?;
        let cover_records = cover_records
            .as_deref()
            .map(|bytes| {
                store.publish_blob(bytes).map_err(|e| format!("publish cover records: {e}"))
            })
            .transpose()?;
        shard.made_by = crate::survey_key::running_image().map(|tool| slip_model::MadeBy {
            tool,
            files: files_id,
            cover_records,
        });
        shard.counters.extend(survey_counters(&obs_facts));
        shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
        shard.digests = Some(output.digests);
        shard.names = Some(slip_model::names::Names {
            units: output
                .name_strings
                .iter()
                .map(|n| slip_model::names::NamesEntry { key: n.key, names: n.names })
                .collect(),
            notes: Vec::new(),
        });
    }
    Ok(shard)
}

/// Survey the judge's actual post parse. Only a clean judge round may
/// promote these facts to the next fold. No second parser or disk map.
pub(crate) struct Observation<'a> {
    pub rule: &'a MigrateRule,
    pub dir: &'a std::path::Path,
    pub closed_world: bool,
    pub walked: Option<Result<SurveyWalk, String>>,
}

impl Observation<'_> {
    pub fn observe(&mut self, unit: &slip_kiln::Unit<'_>, ownership: &Ownership) {
        self.walked = Some(survey_walk(unit, self.rule, ownership, (true, self.closed_world)));
    }

    pub fn publish(
        &mut self,
        store: &Store,
        ownership: &Ownership,
        mut shard: Shard,
    ) -> Result<(), String> {
        shard.phase = Phase::Map;
        shard.round = 0;
        shard.binding = None;
        let files_id = content_digest(&ownership.to_bytes());
        let survey = finish_survey(shard, self.walked.take(), files_id, store, &mut HashSet::new())
            .map_err(|e| refused_unit::words(&e).to_owned())?;
        survey.validate()?;
        let path = self.dir.join(survey.observer.to_string());
        std::fs::write(&path, survey.to_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(())
    }
}

/// [`slip_model::migrate::BasisPartLoader`] reading basis parts from a [`Store`].
struct StoreBasisLoader<'a>(&'a Store);

impl slip_model::migrate::BasisPartLoader for StoreBasisLoader<'_> {
    fn load_part(&self, digest: &Digest) -> Result<Vec<u8>, String> {
        self.0
            .read_blob(digest)
            .map_err(|e| format!("cannot read basis part {digest}: {e}"))?
            .ok_or_else(|| format!("missing basis part {digest}"))
    }
}

fn encode_side(side: slip_refactor::relocate::requalify::Side) -> u8 {
    use slip_refactor::relocate::requalify::Side;
    match side {
        Side::M => 0,
        Side::S => 1,
        Side::Out => 2,
    }
}

fn decode_side(tag: u8) -> Result<slip_refactor::relocate::requalify::Side, String> {
    use slip_refactor::relocate::requalify::Side;
    match tag {
        0 => Ok(Side::M),
        1 => Ok(Side::S),
        2 => Ok(Side::Out),
        _ => Err(format!("invalid requalify side tag {tag}")),
    }
}

/// Encodes requalify [`SiteProposal`]s for cross-observer [`ContestTally`]
/// aggregation in the harness coordinator.
/// WP-264: the survey's `brought` holders follow the sites.
pub(crate) fn encode_site_proposals(
    sites: &[slip_refactor::relocate::requalify::SiteProposal],
    brought: &[Digest],
) -> Vec<u8> {
    let mut e = slip_model::wire::Encoder::new();
    e.count(sites.len());
    for s in sites {
        e.bytes(&s.path)
            .uv(u64::from(s.lo))
            .uv(u64::from(s.hi))
            .str(&s.proposal)
            .u8(u8::from(s.retained_spelling.is_some()));
        if let Some(key) = s.retained_spelling {
            e.digest(&key);
        }
        e.u8(u8::from(s.declaration.is_some()));
        if let Some(key) = s.declaration {
            e.digest(&key);
        }
        e.count(s.specialization.len());
        for key in &s.specialization {
            e.digest(key);
        }
        e.u8(u8::from(s.found_breaks_h)).u8(u8::from(s.found_refused));
        for sides in [&s.found, &s.entities] {
            e.count(sides.len());
            for (key, side) in sides {
                match key {
                    Some(k) => {
                        e.u8(1).digest(k).u8(encode_side(*side));
                    }
                    None => {
                        e.u8(0).u8(encode_side(*side));
                    }
                }
            }
        }
        e.count(s.demanded.len());
        for &side in &s.demanded {
            e.u8(encode_side(side));
        }
        match &s.head {
            Some(h) => {
                e.u8(1).uv(u64::from(h.hi)).bytes(&h.ident).digest(&h.key);
            }
            None => {
                e.u8(0);
            }
        }
    }
    e.count(brought.len());
    for key in brought {
        e.digest(key);
    }
    e.into_bytes()
}

fn decode_sides(
    d: &mut slip_model::wire::Decoder<'_>,
) -> Result<Vec<(Option<Digest>, slip_refactor::relocate::requalify::Side)>, String> {
    let len = d.count().map_err(|e| e.to_string())?;
    let mut sides = Vec::with_capacity(len);
    for _ in 0..len {
        let has_key = d.u8().map_err(|e| e.to_string())? != 0;
        let key = if has_key { Some(d.digest().map_err(|e| e.to_string())?) } else { None };
        sides.push((key, decode_side(d.u8().map_err(|e| e.to_string())?)?));
    }
    Ok(sides)
}

/// Decodes requalify [`SiteProposal`]s written by [`encode_site_proposals`].
pub(crate) fn decode_site_proposals(
    bytes: &[u8],
) -> Result<(Vec<slip_refactor::relocate::requalify::SiteProposal>, Vec<Digest>), String> {
    let mut d = slip_model::wire::Decoder::new(bytes);
    let n = d.count().map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let path = d.bytes().map_err(|e| e.to_string())?.to_vec();
        let lo_u64 = d.uv().map_err(|e| e.to_string())?;
        let hi_u64 = d.uv().map_err(|e| e.to_string())?;
        let lo = u32::try_from(lo_u64).map_err(|_| "site lo exceeds u32".to_owned())?;
        let hi = u32::try_from(hi_u64).map_err(|_| "site hi exceeds u32".to_owned())?;
        let proposal = d.str().map_err(|e| e.to_string())?.to_owned();
        let retained_spelling = match d.u8().map_err(|e| e.to_string())? {
            0 => None,
            1 => Some(d.digest().map_err(|e| e.to_string())?),
            _ => return Err("invalid retained spelling tag".to_owned()),
        };
        let declaration = match d.u8().map_err(|e| e.to_string())? {
            0 => None,
            1 => Some(d.digest().map_err(|e| e.to_string())?),
            _ => return Err("invalid declarator tag".to_owned()),
        };
        let written = d.count().map_err(|e| e.to_string())?;
        let mut specialization = Vec::with_capacity(written);
        for _ in 0..written {
            specialization.push(d.digest().map_err(|e| e.to_string())?);
        }
        let found_breaks_h = d.u8().map_err(|e| e.to_string())? != 0;
        let found_refused = d.u8().map_err(|e| e.to_string())? != 0;
        let found = decode_sides(&mut d)?;
        let entities = decode_sides(&mut d)?;
        let demanded_len = d.count().map_err(|e| e.to_string())?;
        let mut demanded = Vec::with_capacity(demanded_len);
        for _ in 0..demanded_len {
            demanded.push(decode_side(d.u8().map_err(|e| e.to_string())?)?);
        }
        let head = match d.u8().map_err(|e| e.to_string())? {
            0 => None,
            1 => {
                let hi = d.uv().map_err(|e| e.to_string())?;
                let hi = u32::try_from(hi).map_err(|_| "head hi exceeds u32".to_owned())?;
                let ident = d.bytes().map_err(|e| e.to_string())?.to_vec();
                let key = d.digest().map_err(|e| e.to_string())?;
                Some(slip_refactor::relocate::requalify::HeadProposal { hi, ident, key })
            }
            _ => return Err("invalid head obligation tag".to_owned()),
        };
        out.push(slip_refactor::relocate::requalify::SiteProposal {
            path,
            lo,
            hi,
            proposal,
            retained_spelling,
            declaration,
            specialization,
            found_breaks_h,
            found,
            entities,
            found_refused,
            demanded,
            head,
        });
    }
    let n = d.count().map_err(|e| e.to_string())?;
    let mut brought = Vec::with_capacity(n);
    for _ in 0..n {
        brought.push(d.digest().map_err(|e| e.to_string())?);
    }
    Ok((out, brought))
}

fn map_placement_check(
    observer: &Observer,
    round: u64,
    dir: Option<&std::path::Path>,
    pass: &placement::Pass,
) -> Result<Shard, String> {
    let parse = placement_check_parse_options();
    let (shard, evidence) =
        parse_observer_with(observer, Phase::Map, round, parse, |unit| pass.evidence(unit))?;
    if shard.outcome.status == Status::Ok
        && let Some((dir, evidence)) = dir.zip(evidence)
    {
        evidence.publish(dir, &observer.id)?;
    }
    Ok(shard)
}

/// Round >= 1 placement discover / rediscover pass (WP-482): runs only
/// `discover_round_placements` (`plan_blocks` + `write_requalify_claims`) and
/// publishes `{observer}.placement`. Never computes a semantic digest, raw
/// facts, `requalify::survey`, `MigratePlan`, or `Survey`.
#[allow(clippy::too_many_arguments)]
fn map_migrate_plan_discover(
    observer: &Observer,
    round: u64,
    rule: &MigrateRule,
    ownership: &Ownership,
    basis_root: &slip_model::migrate::BasisRoot,
    part_loader: &StoreBasisLoader<'_>,
    sites_dir: Option<&std::path::Path>,
    pass: &placement::Pass,
) -> Result<Shard, String> {
    debug_assert!(pass.discovering());
    let placement_options = pass.options();
    let placement_checks = pass.policy();
    let parse = round_discover_parse_options(&placement_options, placement_checks.as_ref());
    let (shard, ran) = parse_observer_with(observer, Phase::Map, round, parse, |unit| {
        let discovered = (unit.errors() == 0).then(|| {
            let classify_path = |file| -> Vec<u8> {
                if let Some(real) = unit.real_path(file) {
                    return real.to_vec();
                }
                let name = unit.sm().file_name(file);
                if name.starts_with('<') {
                    return name.as_bytes().to_vec();
                }
                Vec::new()
            };
            slip_refactor::relocate::harness::discover_round_placements(
                unit,
                rule,
                ownership,
                basis_root,
                part_loader,
                &classify_path,
            )
        });
        let evidence = pass.evidence(unit);
        (discovered, evidence)
    })?;
    if let Some((discovered, evidence)) = ran {
        if let Some(res) = discovered {
            res?;
        }
        if shard.outcome.status == Status::Ok
            && let Some(dir) = sites_dir
        {
            evidence.publish(dir, &observer.id)?;
        }
    }
    Ok(shard)
}

/// Harness-only round >= 1 migration map job (`docs/wp/WP-272.md`, N-D2): extracts
/// raw facts and runs product `plan_unit_for_harness` (`plan_blocks` + `requalify::survey`)
/// under the stored basis.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn map_shard_migrate_plan(
    observer: &Observer,
    round: u64,
    negatives: bool,
    rule: &MigrateRule,
    (files_id, ownership): (Digest, &Ownership),
    (mp, symbols): (&MigratePlanWorker, Option<Asked<'_>>),
    plan_id: Digest,
    base: Option<&(Digest, Digest, Arc<Overlay>)>,
    store: &Store,
    published: &mut HashSet<Digest>,
) -> Result<Shard, String> {
    slip_refactor::relocate::harness::require_harness_gate()?;
    if let Some(pass @ placement::Pass::Check(..)) = &mp.placement {
        return map_placement_check(observer, round, mp.sites_dir.as_deref(), pass);
    }
    let basis_bytes = store
        .read_blob(&mp.basis_id)
        .map_err(|e| format!("cannot read basis {}: {e}", mp.basis_id))?
        .ok_or_else(|| format!("missing basis blob {}", mp.basis_id))?;
    let basis_root = slip_model::migrate::BasisRoot::from_bytes(&basis_bytes)
        .map_err(|e| format!("invalid basis {}: {e}", mp.basis_id))?;
    let part_loader = StoreBasisLoader(store);

    if let Some(pass) = &mp.placement
        && pass.discovering()
    {
        return map_migrate_plan_discover(
            observer,
            round,
            rule,
            ownership,
            &basis_root,
            &part_loader,
            mp.sites_dir.as_deref(),
            pass,
        );
    }

    let identity = |path: &[u8]| path.to_vec();
    let placement_options = mp.placement.as_ref().map(placement::Pass::options);
    let placement_checks = mp.placement.as_ref().and_then(placement::Pass::policy);
    let fact_options = mp.fact_placement.as_ref().map(placement::Pass::options);
    let fact_policy = fact_options.as_ref().map(|options| slip_kiln::PlacementPolicy {
        options,
        checks: mp.fact_placement.as_ref().and_then(placement::Pass::policy),
    });
    let mut parse = round_plan_parse_options(
        negatives,
        placement_options.as_ref(),
        placement_checks.as_ref(),
        fact_policy,
    );
    let directory = &observer.command.directory;
    let transform_id = mp.transform_id;
    let mut written = mp.physical.then(Vec::new);
    let mut pasted = Vec::new();
    let mut loaded = base.map(|(_, id, overlay)| post::Loaded::new(overlay, *id));
    if let Some(l) = &mut loaded {
        l.index()?;
        l.load_all(store)?;
        parse.overlay = l.entries();
    }
    let mut read = Vec::new();
    let mut pre = None;
    let (mut shard, ran) = parse_observer_with(observer, Phase::Map, round, parse, |unit| {
        if base.is_some() {
            read = post::reads(unit);
        }
        if mp.pre {
            let rules = RuleTable::empty();
            let options = Options {
                rules: &rules,
                read_only: slip_digest::ReadOnly::EVERY_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                tokens: &[],
                detail: Detail::None,
                names: false,
                rule_use: false,
                reach_net: false,
                owned_lists: false,
                symbols,
            };
            pre = map_unit(unit, &options, &identity);
        }
        let places = unit.lookups().map(|l| {
            (crate::negatives::places(directory, l), crate::negatives::found_places(directory, l))
        });
        let walked = (unit.errors() == 0).then(|| {
            with_input(unit, &identity, |input| {
                let rules = RuleTable::new(vec![rule.to_key_rule()])
                    .map_err(|e| format!("rule table: {e}"))?;
                let classify_path = |file| -> Vec<u8> {
                    if let Some(real) = unit.real_path(file) {
                        return real.to_vec();
                    }
                    let name = input.sm.file_name(file);
                    if name.starts_with('<') {
                        return name.as_bytes().to_vec();
                    }
                    Vec::new()
                };
                let ro = ReadOnlyFiles::new(Some(ownership), input.sm, &classify_path);
                let options = slip_refactor::relocate::digest_options(&rules, &ro);
                let digest_out = slip_digest::digest(input, &options);
                let obs_facts = slip_refactor::relocate::extract_with_declarations(
                    unit,
                    &digest_out,
                    rule,
                    ownership,
                    &classify_path,
                    written.as_mut(),
                    mp.closed_world,
                )?;
                if mp.physical && mp.judge_sites {
                    pasted = slip_refactor::relocate::harness::pasted_arguments(unit);
                }
                let (plan, rq) = slip_refactor::relocate::harness::plan_unit_as_worker(
                    unit,
                    rule,
                    ownership,
                    transform_id,
                    &basis_root,
                    &part_loader,
                    &classify_path,
                    mp.judge_sites,
                    (mp.physical, mp.judged, mp.closed_world),
                )?;
                Ok::<_, String>((digest_out, obs_facts, plan, rq))
            })?
        });
        let evidence = mp.placement.as_ref().map(|pass| pass.evidence(unit));
        (walked, places, evidence)
    })?;
    let (walked, places, placement_evidence) = ran.unwrap_or_default();
    if negatives
        && let Some(inputs) = &shard.inputs
        && let Some((missed, found)) = places
    {
        shard.found = Some(crate::negatives::record(found, inputs)?);
        shard.negatives = Some(missed);
    }
    if let (Some((id, _, _)), Some(loaded)) = (base, &loaded) {
        finish_base_map(&mut shard, *id, loaded, &read)?;
    }
    if let Some(output) = pre.transpose()? {
        let mut plain = shard.clone();
        plain.round = crate::migrate_run::pre_lane(round);
        plain.counters.extend(counters(&output));
        plain.counters.sort_by(|a, b| a.name.cmp(&b.name));
        if symbols.is_some() {
            plain.symbols = Some(crate::symbols::publish(
                store,
                &observer.main.path,
                &output.symbols,
                &output.owners,
            )?);
        }
        plain.digests = Some(output.digests);
        plain.names = Some(slip_model::names::Names {
            units: output
                .name_strings
                .into_iter()
                .map(|n| slip_model::names::NamesEntry { key: n.key, names: n.names })
                .collect(),
            notes: Vec::new(),
        });
        store
            .publish_shard(&plan_id, Phase::Map, plain.round, &observer.id, &plain.to_bytes())
            .map_err(|e| e.to_string())?;
    }
    let walked = walked.transpose()?;
    if shard.outcome.status == Status::Ok {
        if let Some((dir, evidence)) = mp.sites_dir.as_deref().zip(placement_evidence) {
            evidence.publish(dir, &observer.id)?;
        }
        let Some((output, obs_facts, plan, rq)) = walked else {
            return Ok(shard);
        };
        let mut by_name: BTreeMap<String, u64> = BTreeMap::new();
        for c in shard.counters.drain(..) {
            by_name.insert(c.name, c.value);
        }
        for c in counters(&output) {
            by_name.insert(c.name, c.value);
        }
        for c in plan.counters {
            by_name.insert(c.name, c.value);
        }
        for c in rq.counters {
            by_name.insert(c.name, c.value);
        }
        by_name.extend(
            survey_counters(&obs_facts).into_iter().map(|Counter { name, value }| (name, value)),
        );
        shard.counters = by_name.into_iter().map(|(name, value)| Counter { name, value }).collect();

        let mut sink = StoreBlobSink { store, published };
        let facts_section = slip_refactor::relocate::publish_facts(&obs_facts, &mut sink)?;
        shard.facts = Some(facts_section);
        shard.consulted = Some(plan.consulted);
        shard.edits = Some(plan.edits);
        shard.pins = plan.pins;
        shard.made_by = crate::survey_key::running_image().map(|tool| slip_model::MadeBy {
            tool,
            files: files_id,
            cover_records: None,
        });
        shard.digests = Some(output.digests);
        shard.names = Some(slip_model::names::Names {
            units: output
                .name_strings
                .iter()
                .map(|n| slip_model::names::NamesEntry { key: n.key, names: n.names })
                .collect(),
            notes: Vec::new(),
        });

        if let Some(dir) = &mp.sites_dir {
            // The fold rejects an empty old-spelling inventory. Omit it.
            if let Some(bytes) = &mut written
                && !plan.old_names.is_empty()
            {
                let mut names = slip_model::wire::Encoder::new();
                names.count(plan.old_names.len());
                for row in plan.old_names {
                    names
                        .bytes(&row.path)
                        .uv(row.lo)
                        .uv(row.hi)
                        .digest(&row.entity)
                        .digest(&row.unit);
                    names.count(row.components.len());
                    for (lo, hi) in row.components {
                        names.uv(lo).uv(hi);
                    }
                    names.bool(row.enumerator.is_some());
                    if let Some(name) = row.enumerator {
                        name.encode(&mut names);
                    }
                }
                bytes.extend(names.into_bytes());
            }
            let refused = mp.judged.then(|| {
                let mut rows = slip_model::wire::Encoder::new();
                rows.count(plan.refused_names.len());
                for row in &plan.refused_names {
                    rows.bytes(&row.path).uv(row.lo).uv(row.hi).bytes(&row.name);
                }
                ("refused", rows.into_bytes())
            });
            let readings = mp
                .judged
                .then(|| ("readings", crate::migrate_run::readings::encode(&plan.readings)));
            let regular = ("sites", encode_site_proposals(&rq.sites, &rq.brought));
            let judge = mp.judge_sites.then(|| {
                let mut raw =
                    crate::migrate_run::judge_sites::encode(&plan.judge_sites, &plan.next_rungs);
                raw.extend(pasted);
                ("judge", raw)
            });
            for (kind, encoded) in std::iter::once(regular)
                .chain(judge)
                .chain(written.map(|rows| ("written", rows)))
                .chain(refused)
                .chain(readings)
            {
                // test-scratch: one case owner: the CLI test supplies a private output tree.
                let tmp = dir.join(format!(".{}.{kind}.{}.tmp", observer.id, std::process::id()));
                let dst = dir.join(format!("{}.{kind}", observer.id));
                std::fs::write(&tmp, &encoded)
                    .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
                if let Err(e) = std::fs::rename(&tmp, &dst) {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(format!("cannot rename {}: {e}", dst.display()));
                }
            }
        }
    }
    Ok(shard)
}

/// The verify task (`spec/verify.md` §5; `spec/exec.md` §8.4): makes a
/// job's [`Params`] from `job.post` and the worker's `--findings` and
/// `--locate`, then runs [`verify`].
///
/// The store is kept as the map task keeps it. The `Declared` (with its
/// `RuleTable`) and the image are kept from one job to the next while the
/// job's `post.declared` and `post.image` are the same.
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools, reason = "one per option of the command line")]
pub struct VerifyTask {
    store: Option<Store>,
    limit: usize,
    locate: usize,
    closed_world: bool,
    declared_world: bool,
    /// Whose symbols the image's shard keeps (`crate::symbols`).
    symbols: Option<Arc<Compilers>>,
    diagnostics_dir: Option<std::path::PathBuf>,
    ladders: bool,
    observe: Option<(MigrateRule, std::path::PathBuf)>,
    /// The rule of the migration whose images the jobs judge (`Params::moved`).
    moved: Option<MigrateRule>,
    /// `Params::rename_request`.
    rename_request: bool,
    /// `Params::outcome_digest`.
    outcome_digest: bool,
    /// `Params::spelling_query`.
    spelling_query: SpellingQuery,
    /// The parameters of the last job, by its `(declared, image)`.
    kept: Option<(Digest, PostImage, Params, Sites)>,
    /// Content ids of ownership list blobs already published to `store`
    /// by this worker (`spec/model.md` §8.9, WP-150 stage 2).
    published: HashSet<Digest>,
}

impl VerifyTask {
    /// A task whose jobs keep `limit` findings and name `locate`.
    pub fn new(limit: u64, locate: u64) -> Self {
        let size = |n: u64| usize::try_from(n).unwrap_or(usize::MAX);
        VerifyTask {
            store: None,
            limit: size(limit),
            locate: size(locate),
            closed_world: false,
            declared_world: false,
            symbols: None,
            diagnostics_dir: None,
            ladders: false,
            observe: None,
            moved: None,
            rename_request: false,
            outcome_digest: false,
            spelling_query: SpellingQuery::Off,
            kept: None,
            published: HashSet::new(),
        }
    }

    /// Use the worker's diagnostic transport, including post-image
    /// placement evidence for ladder jobs, in a worker serving this task.
    ///
    /// # Errors
    ///
    /// The file of the compilers cannot be read.
    pub fn configure_diagnostics(&mut self, args: &WorkerArgs) -> Result<(), String> {
        self.ladders = args.verify_ladders;
        self.rename_request = args.rename_request;
        self.outcome_digest = args.outcome_digest;
        self.spelling_query = args.spelling_query;
        self.diagnostics_dir.clone_from(&args.verify_diagnostics_dir);
        self.symbols =
            args.symbols_compilers.as_deref().map(Compilers::read).transpose()?.map(Arc::new);
        Ok(())
    }
}

/// The one place a verify job's [`Params`] are made (`spec/exec.md` §8.6):
/// from `post`, the job's store and the worker's `limit` and `locate`.
/// `kept` is the previous job's, reused while `post.declared` and
/// `post.image` are the same. Of the overlay's `spelling_roles` the worker
/// keeps the rows of the observer it read the overlay for; for a job of
/// another observer it reads the overlay again, unless no row was dropped
/// (`spec/landed/exec/WP-1090.md`).
///
/// # Errors
///
/// The `Declared` is not in the store, is not a valid `DECL`, has
/// another content id than `post.declared`, or an entry of its `files`
/// does not exist or is not spelled on disk
/// ([`crate::commands::entries_on_disk`]); the image is refused
/// (`Image::from_post`).
pub(crate) fn make_params(
    store: &Store,
    post: &Post,
    observer: Digest,
    (limit, locate): (usize, usize),
    (closed_world, declared_world, symbols): (bool, bool, Option<&Arc<Compilers>>),
    kept: Option<(Digest, PostImage, Params, Sites)>,
) -> Result<(Digest, PostImage, Params, Sites), String> {
    if let Some((declared, image, mut params, sites)) = kept
        && declared == post.declared
        && image == post.image
    {
        params.pre = post.pre;
        if let PostImage::Overlay(id) = &image
            && !params.image.has_roles_of(observer)
        {
            params.image = read_overlay_for(store, id, observer)?;
        }
        return Ok((declared, image, params, sites));
    }
    let id = post.declared;
    let path = store.declared_path(&id);
    let bytes = store
        .read_declared(&id)
        .map_err(|e| format!("cannot read the declared changes {id}: {e}"))?
        .ok_or_else(|| {
            format!("the declared changes {id} are not in the store ({})", path.display())
        })?;
    let declared = Declared::from_bytes(&bytes)
        .map_err(|e| format!("{} is not a valid DECL file: {e}", path.display()))?;
    let actual = content_id(&bytes)
        .map_err(|e| format!("{} is not a valid DECL file: {e}", path.display()))?;
    if actual != id {
        return Err(format!("{} has the content id {actual}, not {id}", path.display()));
    }
    // spec/edits.md §2.1 (WP-151): the run's files, as a request's
    // ownership, exist and are spelled on disk; else the job fails.
    if let Some(files) = declared.files() {
        crate::commands::entries_on_disk(files).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let image = match &post.image {
        PostImage::Overlay(id) => read_overlay_for(store, id, observer)?,
        PostImage::Tree(_) => Image::from_post(store, &post.image)?,
    };
    let sites = crate::verify_sites::sites(store, &declared, image.overlay_of().map(|(_, o)| o));
    let params = Params {
        pre: post.pre,
        declared,
        declared_id: id,
        image,
        moved: None,
        rename_request: false,
        outcome_digest: false,
        spelling_query: SpellingQuery::Off,
        evidence: None,
        limit,
        locate,
        closed_world,
        symbols: symbols.cloned(),
        skipped_includes: SkippedIncludes::new(declared_world),
    };
    Ok((id, post.image.clone(), params, sites))
}

impl Task for VerifyTask {
    fn coordinator_image(&mut self, image: ImageIdentity) {
        let _ = crate::survey_key::accept_coordinator_image(image);
    }

    fn run(&mut self, job: &Job) -> Result<Shard, String> {
        if job.phase != Phase::Verify {
            return Err(format!(
                "the verify task runs phase verify only; the job is of phase {}",
                phase_name(job.phase)
            ));
        }
        // spec/exec.md §5.2, §8.4: a job that does not fit its phase.
        if job.transform.is_some() {
            return Err("a verify job with a transform".to_owned());
        }
        if job.files.is_some() {
            return Err("a verify job with files".to_owned());
        }
        if job.base_image.is_some() {
            return Err("a verify job with a base image".to_owned());
        }
        let Some(post) = &job.post else {
            return Err("a verify job without a post".to_owned());
        };
        if self.store.as_ref().is_some_and(|s| s.root() != job.store_path()) {
            self.published.clear();
            self.kept = None;
        }
        let store = open_store(&mut self.store, job)?;
        let (declared, image, mut params, sites) = make_params(
            store,
            post,
            job.observer.id,
            (self.limit, self.locate),
            (self.closed_world, self.declared_world, self.symbols.as_ref()),
            self.kept.take(),
        )?;
        params.moved.clone_from(&self.moved);
        params.rename_request = self.rename_request;
        params.outcome_digest = self.outcome_digest;
        params.spelling_query = self.spelling_query;
        params.evidence.clone_from(&self.diagnostics_dir);
        let mut capture = if self.ladders {
            Some(Capture::Ladder(UnitEvidence::default()))
        } else {
            self.diagnostics_dir.as_ref().map(|_| Capture::Points(Vec::new()))
        };
        let mut placement = crate::verify_diagnostics::Placement::default();
        let shard = verify_caching_diagnostics(
            store,
            job,
            &params,
            &sites,
            &mut self.published,
            capture.as_mut(),
            self.observe.as_ref().map(|(rule, dir)| Observation {
                rule,
                dir,
                closed_world: self.declared_world,
                walked: None,
            }),
            self.ladders.then_some(&mut placement),
        );
        if let (Some(dir), Ok(shard), Some(data)) = (&self.diagnostics_dir, &shard, capture) {
            // If the transport fails, keep the diagnosed shard and its original
            // message. A missing sidecar cannot supply attribution.
            let _ = match data {
                Capture::Points(points) => {
                    crate::verify_diagnostics::write(dir, job.plan, shard, &points)
                }
                Capture::Ladder(unit) => {
                    let _ = crate::verify_diagnostics::write_placement(
                        dir, job.plan, shard, &placement,
                    );
                    crate::verify_diagnostics::write_ladder(dir, job.plan, shard, &unit)
                }
            };
        }
        self.kept = Some((declared, image, params, sites));
        shard
    }
}

/// The worker's task (`spec/exec.md` §8.4): a job of phase `map` goes to
/// the map task, one of phase `verify` to the verify task. Each refuses a
/// job that does not fit its phase.
#[derive(Debug)]
pub struct PhaseTask {
    map: MapTask,
    verify: VerifyTask,
}

impl PhaseTask {
    /// `limit` and `locate` are the worker's `--findings` and `--locate`.
    pub fn new(limit: u64, locate: u64) -> Self {
        PhaseTask { map: MapTask::new(), verify: VerifyTask::new(limit, locate) }
    }

    pub fn with_survey(limit: u64, locate: u64, survey_rule: Option<MigrateRule>) -> Self {
        PhaseTask { map: MapTask::with_survey(survey_rule), verify: VerifyTask::new(limit, locate) }
    }

    pub fn with_migrate(
        limit: u64,
        locate: u64,
        survey_rule: Option<MigrateRule>,
        migrate_plan: Option<MigratePlanWorker>,
    ) -> Self {
        PhaseTask {
            map: MapTask::with_migrate(survey_rule, migrate_plan),
            verify: VerifyTask::new(limit, locate),
        }
    }
}

impl Task for PhaseTask {
    fn coordinator_image(&mut self, image: ImageIdentity) {
        let _ = crate::survey_key::accept_coordinator_image(image);
    }

    fn run(&mut self, job: &Job) -> Result<Shard, String> {
        match job.phase {
            Phase::Map => self.map.run(job),
            Phase::Verify => self.verify.run(job),
        }
    }
}

/// `slip __worker`: serves until the input ends, `--worker-jobs` jobs have
/// run, or a job panicked. Status 0 then; 1 if the protocol failed (the
/// coordinator sees a crash).
pub fn main(args: &WorkerArgs) -> ExitCode {
    let options = ServeOptions {
        tool: crate::version_line(),
        stack_bytes: usize::try_from(args.worker_stack).unwrap_or(usize::MAX),
        max_jobs: args.worker_jobs,
    };
    let survey_rule = match (&args.survey_from, &args.survey_to) {
        (Some(from), Some(to)) => match MigrateRule::parse(from, to) {
            Ok(r) => Some(r),
            Err(e) => {
                let _ = writeln!(std::io::stderr(), "slip __worker: invalid survey rule: {e}");
                return ExitCode::FAILURE;
            }
        },
        (None, None) => None,
        _ => {
            let _ = writeln!(
                std::io::stderr(),
                "slip __worker: --survey-from and --survey-to must be given together"
            );
            return ExitCode::FAILURE;
        }
    };
    let symbols = args.symbols.as_ref().map(|(from, to)| {
        let rule = MigrateRule::parse(from, to)?;
        RuleTable::new(vec![rule.to_key_rule()]).map_err(|e| e.to_string())
    });
    let symbols = match symbols.transpose() {
        Ok(symbols) => symbols,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "slip __worker: symbols: {e}");
            return ExitCode::FAILURE;
        }
    };
    let placement = |dir| match args.migrate_sites_dir.as_deref() {
        Some(sites) => placement::Pass::read(&sites.join(dir)),
        None => Ok(None),
    };
    let (placement, fact_placement) = match (placement(""), placement("placement-facts")) {
        (Ok(placement), Ok(facts)) => (placement, facts),
        (Err(err), _) | (_, Err(err)) => {
            let _ = writeln!(std::io::stderr(), "slip __worker: placement request: {err}");
            return ExitCode::FAILURE;
        }
    };
    let (migrate_plan, survey_placement) = match (args.migrate_basis, args.migrate_transform) {
        (Some(basis_id), Some(transform_id)) => (
            Some(MigratePlanWorker {
                basis_id,
                transform_id,
                sites_dir: args.migrate_sites_dir.clone(),
                judge_sites: args.migrate_judge_sites,
                physical: args.migrate_physical,
                judged: args.migrate_judged,
                closed_world: args.every_compile_planned,
                pre: args.migrate_pre,
                placement,
                fact_placement,
            }),
            None,
        ),
        _ => (None, args.migrate_sites_dir.clone().zip(placement)),
    };
    let mut task = PhaseTask::with_migrate(args.findings, args.locate, survey_rule, migrate_plan);
    task.map.survey_cover_records = args.survey_cover_records;
    task.map.closed_world = args.every_compile_planned;
    task.map.survey_placement = survey_placement;
    task.map.script_stack = options.stack_bytes;
    task.map.judged = args.judged_map;
    task.map.start_up_census.clone_from(&args.start_up_census);
    if let (Some(dir), Some(rule)) = (&args.migrate_reread, &task.map.survey_rule) {
        task.map.reread =
            Some(crate::migrate_run::reread::Rereader::new(dir.clone(), rule.clone()));
    }
    task.verify.closed_world = args.every_compile_run;
    task.verify.declared_world = args.every_compile_planned;
    if let Err(e) = task.verify.configure_diagnostics(args) {
        let _ = writeln!(std::io::stderr(), "slip __worker: symbols: {e}");
        return ExitCode::FAILURE;
    }
    task.map.symbols = symbols.zip(task.verify.symbols.clone());
    task.verify.moved.clone_from(&task.map.survey_rule);
    if args.verify_ladders {
        task.verify.observe = task.map.survey_rule.clone().zip(args.migrate_sites_dir.clone());
    }
    match serve(task, &options, std::io::stdin(), std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "slip __worker: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
use crate::case_scratch;

#[cfg(test)]
mod tests {
    //! `spec/model.md` §8.5 "The walk" and "The shard": the map task's
    //! composition of the parse task and the walk.

    use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Status};

    use super::{checked_edits, map_observer};

    /// Writes `files` to a directory of its own and returns the map shard
    /// of `argv` there.
    fn map_in(
        name: &str,
        files: &[(&str, &str)],
        argv: &[&str],
    ) -> (super::case_scratch::Scratch, Result<slip_model::Shard, String>) {
        let dir =
            super::case_scratch::Scratch::in_test_root_or_temp(&format!("slip-cli-map-{name}"))
                .unwrap()
                .canonicalized()
                .unwrap();
        for (rel, text) in files {
            std::fs::write(dir.join(rel), text).unwrap();
        }
        let observer = Observer {
            id: Digest([3; 32]),
            command: Command {
                directory: dir.to_str().unwrap().as_bytes().to_vec(),
                argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
                env: Vec::new(),
            },
            language: Language::Cxx,
            main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let shard = map_observer(&observer, 2, true);
        (dir, shard)
    }

    thread_local! {
        // One-shot parse fault, isolated from jobs on other test threads.
        pub(super) static OMIT_LOADED_OVERLAY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    #[test]
    fn m4_map_job_rejects_disk_header_on_final_parse() {
        use slip_exec::store::{Access, Object, Store};
        use slip_exec::worker::{Job, Task};
        use slip_model::image::ImageObject;
        use slip_model::overlay::{Content, Overlay, OverlayFile};
        let (dir, shard) = map_in(
            "image-disk",
            &[("a.cpp", "#include \"a.h\"\n"), ("a.h", "int f();\n")],
            &["c++", "a.cpp"],
        );
        let inputs = shard.unwrap().inputs.unwrap();
        let file = inputs.iter().find(|f| f.path.ends_with(b"/a.h")).unwrap();
        let store = Store::open(&dir.join("store"), Access::Shared).unwrap();
        let post = store.publish_blob(b"int g();\n").unwrap();
        let overlay = Overlay {
            edits: Digest([6; 32]),
            files: vec![OverlayFile {
                path: file.path.clone(),
                pre: Content { size: file.size, content: file.content },
                post: Content { size: 9, content: post },
                spans: Vec::new(),
            }],
            heads: Vec::new(),
            spellings: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };
        let image = ImageObject {
            plan: Digest([1; 32]),
            pass: 1,
            flat: overlay.edits,
            overlay: store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap(),
            base: None,
            declared: Digest([2; 32]),
            residue: Vec::new(),
        };
        let id = store.publish_object(Object::Image, &image.to_bytes()).unwrap();
        let command = Command {
            directory: dir.as_os_str().as_encoded_bytes().to_vec(),
            argv: vec![b"c++".to_vec(), b"a.cpp".to_vec()],
            env: Vec::new(),
        };
        let job = Job {
            store: store.root().as_os_str().as_encoded_bytes().to_vec(),
            plan: image.plan,
            phase: slip_model::Phase::Map,
            round: 2,
            observer: Observer {
                id: command.observer_id(),
                command,
                language: Language::Cxx,
                main: inputs.iter().find(|f| f.path.ends_with(b"/a.cpp")).unwrap().clone(),
                cost_hint: 1,
                origins: vec![Origin { configuration: 0, entry: 0 }],
            },
            transform: None,
            post: None,
            files: None,
            base_image: Some(id),
        };
        let mut task = super::MapTask::new();
        let ok = task.run(&job).unwrap();
        assert_eq!(ok.base_image, Some(id));
        assert!(ok.inputs.unwrap().iter().any(|f| f.path == file.path && f.content == post));

        // The first parse discovers the header and loads its blob. Withhold
        // it from Kiln on the retry while leaving the loader's state intact.
        OMIT_LOADED_OVERLAY.set(true);
        let err = task.run(&job).unwrap_err();
        assert!(err.ends_with("/a.h was not read through the overlay"), "{err}");
    }

    fn names(shard: &slip_model::Shard) -> Vec<&str> {
        shard.counters.iter().map(|c| c.name.as_str()).collect()
    }

    // §8.5 "The shard": an `ok` shard has the walk's `digests` and the
    // parse task's counters with the walk's, sorted by name.
    #[test]
    fn s8_5_ok_shard_has_digests_and_counters() {
        let (_scratch, shard) =
            map_in("ok", &[("a.cpp", "int f() { return 1; }\n")], &["c++", "a.cpp"]);
        let shard = shard.unwrap();
        shard.validate().unwrap();
        assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
        assert_eq!(shard.round, 2);
        let digests = shard.digests.as_ref().expect("digests");
        assert!(digests.groups.iter().all(|g| g.units.is_none()), "detail none");
        let names = names(&shard);
        for n in ["digest.bytes", "digest.units", "inputs.files", "pp.tokens"] {
            assert!(names.contains(&n), "{n} in {names:?}");
        }
        assert!(names.windows(2).all(|w| w[0] < w[1]), "{names:?}");
    }

    // §8.5 "The walk": with errors the walk does not run; the shard is the
    // parse task's (`diagnosed`, no `digests`, no digest counter).
    #[test]
    fn s8_5_walk_skipped_on_a_unit_with_errors() {
        let (_scratch, shard) =
            map_in("diag", &[("a.cpp", "int f() { return nope; }\n")], &["c++", "a.cpp"]);
        let shard = shard.unwrap();
        assert_eq!(shard.outcome.status, Status::Diagnosed, "{:?}", shard.outcome);
        assert!(shard.digests.is_none());
        assert_eq!(names(&shard), ["inputs.bytes", "inputs.files", "pp.tokens"]);
    }

    // §8.5 "The shard": a unit with errors is not walked, so a stack too
    // small for the walk does not fail its job: the shard is the parse
    // task's, `diagnosed` (review F2).
    #[test]
    fn s8_5_unit_with_errors_and_too_little_stack_is_diagnosed() {
        let (_scratch, shard) = map_in(
            "diag-stack",
            &[("a.cpp", "int f() { return nope; }\n")],
            &["c++", "-fkiln-stack-size=8M", "a.cpp"],
        );
        let shard = shard.unwrap();
        assert_eq!(shard.outcome.status, Status::Diagnosed, "{:?}", shard.outcome);
        assert!(shard.digests.is_none());
    }

    // §8.5 "The stack": a walk that reports an error fails the job.
    #[test]
    fn s8_5_too_little_stack_fails_the_job() {
        let (_scratch, shard) =
            map_in("stack", &[("a.cpp", "int x;\n")], &["c++", "-fkiln-stack-size=8M", "a.cpp"]);
        let e = shard.unwrap_err();
        assert!(e.starts_with("the front end's thread has "), "{e}");
    }

    // The map task runs phase `map` only: a job of another phase, and a
    // map job with a `post` (spec/exec.md §5.5, §8.4), are `Err` before
    // anything is opened or parsed.
    #[test]
    fn map_task_refuses_a_job_that_does_not_fit() {
        use slip_exec::worker::{Job, Post, PostImage, Task};
        // A store path under a regular file (the test binary): it cannot
        // be opened, nor created.
        let exe = std::env::current_exe().unwrap();
        let store = exe.join("store").into_os_string().into_encoded_bytes();
        let job = Job {
            store,
            plan: Digest([1; 32]),
            phase: slip_model::Phase::Map,
            round: 0,
            observer: Observer {
                id: Digest([3; 32]),
                command: Command { directory: b"/".to_vec(), argv: Vec::new(), env: Vec::new() },
                language: Language::Cxx,
                main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
                cost_hint: 1,
                origins: vec![Origin { configuration: 0, entry: 0 }],
            },
            transform: None,
            post: None,
            files: None,
            base_image: None,
        };
        let run = |job: &Job| super::MapTask::new().run(job).unwrap_err();
        let verify = Job { phase: slip_model::Phase::Verify, ..job.clone() };
        assert_eq!(run(&verify), "the map task runs phase map only; the job is of phase verify");
        let post = Job {
            post: Some(Post {
                pre: 0,
                declared: Digest([2; 32]),
                image: PostImage::Tree(Vec::new()),
            }),
            ..job.clone()
        };
        assert_eq!(run(&post), "a map job with a post");
        let both =
            Job { transform: Some(Digest([4; 32])), files: Some(Digest([5; 32])), ..job.clone() };
        assert_eq!(run(&both), "a map job with both files and a transform");
        let verify_files = Job {
            phase: slip_model::Phase::Verify,
            files: Some(Digest([5; 32])),
            post: Some(Post {
                pre: 0,
                declared: Digest([2; 32]),
                image: PostImage::Tree(Vec::new()),
            }),
            ..job.clone()
        };
        assert_eq!(
            super::VerifyTask::new(64, 16).run(&verify_files).unwrap_err(),
            "a verify job with files"
        );
        // The store is opened only after these checks: with neither field,
        // the job gets as far as opening it, and fails there. A map job
        // with a transform (WP-074) or files (WP-172) reads from the store,
        // so it too gets as far.
        assert!(run(&job).starts_with("cannot open the store"), "{}", run(&job));
        let transform = Job { transform: Some(Digest([4; 32])), ..job.clone() };
        assert!(run(&transform).starts_with("cannot open the store"), "{}", run(&transform));
        let files = Job { files: Some(Digest([5; 32])), ..job.clone() };
        assert!(run(&files).starts_with("cannot open the store"), "{}", run(&files));
    }

    /// WP-074 review (R10): the section of an `ok` unit must name the job's
    /// request; one that names another, or none, fails the job.
    #[test]
    fn checked_edits_names_the_jobs_request() {
        let section = |transform| slip_model::edits::Edits {
            scheme: slip_model::edits::SCHEME,
            transform,
            failure: None,
            files: vec![],
            subjects: vec![],
            links: vec![],
            claims: vec![],
            groups: vec![],
            reports: vec![],
            changed: vec![],
            renamed: vec![],
            instances: vec![],
            insertions: vec![],
            insert_groups: vec![],
            free_in: None,
        };
        let (job, other) = (Digest([5; 32]), Digest([6; 32]));
        assert!(checked_edits(Some((section(job), vec![])), job).is_ok());
        let e = checked_edits(Some((section(other), vec![])), job).unwrap_err();
        assert_eq!(e, format!("the edits name the request {other}, not the job's {job}"));
        let e = checked_edits(None, job).unwrap_err();
        assert_eq!(e, "the unit is ok and the transform did not run");
    }

    /// WP-122 FR2 M1: enabling `reach_net` forces `parse.written = true` so
    /// exact `decl_extents` are populated and the net scopes refusals instead
    /// of refusing the whole TU.
    #[test]
    fn m1_reach_net_forces_parse_written() {
        let mut parse = super::ParseOptions::default();
        assert!(!parse.written, "ParseOptions::default starts with written=false");
        super::ensure_reach_net_written(&mut parse, false);
        assert!(!parse.written);
        super::ensure_reach_net_written(&mut parse, true);
        assert!(parse.written, "reach_net=true must force parse.written=true");

        // End-to-end worker map parse with reach_net=true and transform=None:
        // must populate decl_extents and emit 0 TU-wide triggers.
        let src = "\
char f(int);
int ok_fn() { return 1; }
template <class T> struct P;
template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { int x; };
";
        let root = super::case_scratch::Scratch::in_test_root_or_temp("slip-worker-m1").unwrap();
        std::fs::write(root.join("a.cpp"), src).unwrap();
        let obs = Observer {
            id: Digest([7; 32]),
            command: Command {
                directory: root.to_str().unwrap().as_bytes().to_vec(),
                argv: vec![b"c++".to_vec(), b"-std=c++20".to_vec(), b"a.cpp".to_vec()],
                env: Vec::new(),
            },
            language: Language::Cxx,
            main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let shard = super::map_shard_with_reach_net(
            &obs, 1, false, None, None, true, None, None, None, false,
        )
        .unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
        let tu_wide = shard
            .counters
            .iter()
            .find(|c| c.name == "digest.reach.tu_wide_triggers")
            .map_or(u64::MAX, |c| c.value);
        let unowned = shard
            .counters
            .iter()
            .find(|c| c.name == "digest.reach.unowned_unaccounted")
            .map_or(u64::MAX, |c| c.value);
        assert_eq!(tu_wide, 0, "worker with reach_net=true must not trigger TU-wide refusal");
        assert_eq!(unowned, 0, "worker with reach_net=true must have exact decl_extents");
        let unreached = shard
            .counters
            .iter()
            .find(|c| c.name == "digest.cause.unaccounted.spelling.unreached")
            .map_or(0, |c| c.value);
        assert_eq!(
            unreached, 0,
            "WP-3740 + Rule 13 account for P<T*>, expected 0 unreached refusals, got {unreached}; counters={:?}",
            shard.counters
        );
    }

    /// Adversarial M1 + M2 variant (Axis: #include + Macro expansion):
    /// Worker map parse with `reach_net=true` over a header defining a two-decl
    /// macro plus a unit-scoped partial-spec hole must populate `decl_extents`,
    /// keep `tu_wide_triggers == 0`, keep `unowned_unaccounted == 0`, and emit
    /// zero over-refusals on the macro-expanded pair.
    #[test]
    fn adv_m1_worker_reach_net_include_and_macro_pair() {
        let hdr = "\
char f(int);
#define DEF_PAIR(tag) \\
    int tag##_a() { return (int)f(1); } \\
    int tag##_b() { return (int)f(2); }
DEF_PAIR(hdr)
";
        let main = "\
#include \"hdr.h\"
template <class T> struct P;
template <class T> requires (sizeof(f(T())) == 1) struct P<T*>;
template <class T> requires (sizeof(f(T())) == 1) struct P<T*> { int x; };
int use() { return hdr_a() + hdr_b(); }
";
        let root =
            super::case_scratch::Scratch::in_test_root_or_temp("slip-worker-m1-adv").unwrap();
        std::fs::write(root.join("hdr.h"), hdr).unwrap();
        std::fs::write(root.join("a.cpp"), main).unwrap();
        let obs = Observer {
            id: Digest([8; 32]),
            command: Command {
                directory: root.to_str().unwrap().as_bytes().to_vec(),
                argv: vec![b"c++".to_vec(), b"-std=c++20".to_vec(), b"a.cpp".to_vec()],
                env: Vec::new(),
            },
            language: Language::Cxx,
            main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let shard = super::map_shard_with_reach_net(
            &obs, 1, false, None, None, true, None, None, None, false,
        )
        .unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
        let tu_wide = shard
            .counters
            .iter()
            .find(|c| c.name == "digest.reach.tu_wide_triggers")
            .map_or(u64::MAX, |c| c.value);
        let unowned = shard
            .counters
            .iter()
            .find(|c| c.name == "digest.reach.unowned_unaccounted")
            .map_or(u64::MAX, |c| c.value);
        let unreached = shard
            .counters
            .iter()
            .find(|c| c.name == "digest.cause.unaccounted.spelling.unreached")
            .map_or(0, |c| c.value);
        assert_eq!(tu_wide, 0, "worker reach_net with #include+macro must not trigger TU-wide");
        assert_eq!(unowned, 0, "worker reach_net with #include+macro must have exact extents");
        assert_eq!(
            unreached, 0,
            "WP-3740 + Rule 13 account for P<T*> (and hdr_a/hdr_b stay clean), got {unreached}"
        );
    }

    /// WP-172 item 3: a script transform forms owned lists under the request's
    /// ownership (encoded in v3 form); a native rename does not.
    #[test]
    fn wp172_owned_for_map_selects_script_not_rename() {
        use slip_model::hash::content_digest;
        use slip_model::transform::{Ownership, Rename, TargetKind, Transform, TransformKind};
        let ownership =
            Ownership { owned: vec![b"/src".to_vec()], readonly: vec![b"/src/dep".to_vec()] };
        let want_id = content_digest(&ownership.to_bytes());
        let rename = Transform {
            kind: TransformKind::Rename,
            ownership: ownership.clone(),
            indivisible: true,
            rename: Some(Rename {
                target: vec![b"ns".to_vec(), b"f".to_vec()],
                kind: TargetKind::Any,
                new_name: b"g".to_vec(),
                dependent: slip_model::transform::Dependent::Offer,
                free_in: Vec::new(),
            }),
            batch: Vec::new(),
            script: None,
        };
        let script = Transform {
            kind: TransformKind::Script,
            ownership: ownership.clone(),
            indivisible: false,
            rename: None,
            batch: Vec::new(),
            script: None,
        };
        assert_eq!(super::owned_for_map(None, Some(&rename)), None);
        assert_eq!(super::owned_for_map(None, Some(&script)), Some((want_id, &ownership)));
        let explicit = Digest([9; 32]);
        assert_eq!(
            super::owned_for_map(Some((explicit, &ownership)), None),
            Some((explicit, &ownership))
        );
    }

    /// WP-172 item 3: a failed `publish_blob` must NOT insert the blob id into
    /// the worker's `published` cache.
    #[test]
    fn wp172_failed_publish_owned_lists_does_not_cache() {
        use slip_exec::store::{Access, Store};
        use slip_model::keys::{Key, KeyKind, Name, Parent};
        use slip_model::owned_lists::{OwnedList, Space};

        let root =
            super::case_scratch::Scratch::in_test_root_or_temp("slip-cli-wp172-pub-fail").unwrap();
        let store = Store::open(&root, Access::Exclusive).unwrap();
        // Replace `<store>/blobs` with a regular file so `publish_blob` fails
        // reliably even when running as root.
        let blobs_dir = root.join("blobs");
        let _ = std::fs::remove_dir_all(&blobs_dir);
        std::fs::write(&blobs_dir, b"not a directory").unwrap();

        let list = OwnedList {
            scheme: slip_model::digests::SCHEME,
            file: b"/src/a.cpp".to_vec(),
            spaces: vec![Space {
                space: Key {
                    kind: KeyKind::Namespace,
                    parent: Parent::Root,
                    name: Name::Identifier(b"ns".to_vec()),
                    disc: None,
                },
                opened: true,
                wide: vec![],
                local: vec![],
            }],
        };
        let mut published = std::collections::HashSet::new();
        let err = super::publish_owned_lists(
            &store,
            Digest([7; 32]),
            std::slice::from_ref(&list),
            0,
            &[],
            &mut published,
        )
        .unwrap_err();
        assert!(err.contains("cannot publish owned list"), "{err}");
        assert!(published.is_empty(), "failed publish_blob must not poison cache");

        // Restore directory and retry: must publish and populate cache.
        std::fs::remove_file(&blobs_dir).unwrap();
        let (sec, counters) = super::publish_owned_lists(
            &store,
            Digest([7; 32]),
            std::slice::from_ref(&list),
            0,
            &[],
            &mut published,
        )
        .unwrap();
        assert_eq!(sec.lists.len(), 1);
        assert!(published.contains(&sec.lists[0]));
        assert!(store.read_blob(&sec.lists[0]).unwrap().is_some());
        assert_eq!(counters.len(), 6);
        assert_eq!(counters.iter().find(|c| c.name == "map.owned.unkeyed").unwrap().value, 0);

        // WP-172 Stage 2 / WP-180 fail-closed: incomplete lists (unkeyed > 0 or
        // any owned_causes) must NOT publish blobs and must emit
        // `map.owned.incomplete = 1` + `map.owned.cause.*`.
        let mut pub_inc = std::collections::HashSet::new();
        let (sec_inc, counters_inc) = super::publish_owned_lists(
            &store,
            Digest([7; 32]),
            std::slice::from_ref(&list),
            2,
            &[
                slip_digest::Cause::Unaccounted("owned/missing-inclusions"),
                slip_digest::Cause::Unaccounted("owned/skipped-group"),
            ],
            &mut pub_inc,
        )
        .unwrap();
        assert!(sec_inc.lists.is_empty(), "incomplete owned lists must not publish partial blobs");
        assert!(pub_inc.is_empty());
        assert_eq!(
            counters_inc.iter().find(|c| c.name == "map.owned.incomplete").unwrap().value,
            1
        );
        assert_eq!(counters_inc.iter().find(|c| c.name == "map.owned.unkeyed").unwrap().value, 2);
        assert_eq!(
            counters_inc
                .iter()
                .find(|c| c.name == "map.owned.cause.unaccounted.owned.missing_inclusions")
                .unwrap()
                .value,
            1
        );
        assert_eq!(
            counters_inc
                .iter()
                .find(|c| c.name == "map.owned.cause.unaccounted.owned.skipped_group")
                .unwrap()
                .value,
            1
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// WP-482 item C: every worker pass's effective Kiln recording options
    /// must match the table in `docs/wp/WP-482.md` §4 exactly. Adding an
    /// option to any pass without updating the table (and verifying a reader)
    /// fails this test immediately.
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "checks all worker passes against the WP-482 recording table in one test"
    )]
    fn wp482_worker_pass_recording_options_match_table() {
        use slip_kiln::EffectiveRecording;
        use slip_kiln::openings::PlacementOptions;
        use slip_kiln::placement_checks::Policy;
        use slip_model::declared::Declared;
        use slip_model::keys::{KeyKind, Name, Parent, Rule};
        use slip_model::overlay::{Obligation, Overlay};

        let rec = |written_refs,
                   written_ref_keys,
                   decl_extents,
                   pp_record,
                   resolve_skipped_includes,
                   odr_uses,
                   lookups| EffectiveRecording {
            written_refs,
            written_ref_keys,
            decl_extents,
            pp_record,
            resolve_skipped_includes,
            odr_uses,
            lookups,
        };
        let place = PlacementOptions::with_a5_discover_all();
        let policy = Policy::Discover;

        // 1. Strict survey (no placement)
        assert_eq!(
            super::survey_plan_parse_options(None, None).effective_recording(),
            rec(true, true, true, true, false, true, true)
        );
        // 2. Survey placement discover / rediscover
        assert_eq!(
            super::survey_discover_parse_options(&place, Some(&policy)).effective_recording(),
            rec(false, false, true, true, true, false, false)
        );
        // 3. Placement check / recheck (survey & round)
        assert_eq!(
            super::placement_check_parse_options().effective_recording(),
            rec(false, false, false, true, true, false, false)
        );
        // 4. Qualified survey (Pass::Plan)
        assert_eq!(
            super::survey_plan_parse_options(Some(&place), None).effective_recording(),
            rec(true, true, true, true, true, true, true)
        );
        // 5. Round discover / rediscover
        assert_eq!(
            super::round_discover_parse_options(&place, Some(&policy)).effective_recording(),
            rec(true, false, true, true, true, false, false)
        );
        // 6. Round plan map (with and without placement / negatives)
        assert_eq!(
            super::round_plan_parse_options(true, None, None, None).effective_recording(),
            rec(true, true, true, true, false, true, true)
        );
        assert_eq!(
            super::round_plan_parse_options(true, Some(&place), None, None).effective_recording(),
            rec(true, true, true, true, true, true, true)
        );
        // 7. Plain / judge pre-image map (without and with owned lists)
        assert_eq!(
            super::map_parse_options(true, false, false, false, false, false).effective_recording(),
            rec(true, true, false, false, false, false, true)
        );
        assert_eq!(
            super::map_parse_options(true, false, true, false, false, false).effective_recording(),
            rec(true, true, false, true, false, false, true)
        );
        // The plain map that a judge with ladders compares its parses with (WP-1135).
        assert_eq!(
            super::map_parse_options(true, false, false, false, false, true).effective_recording(),
            rec(true, true, false, false, false, true, true)
        );
        // 8. Transform map & reach_net map
        assert_eq!(
            super::map_parse_options(true, true, false, false, false, false).effective_recording(),
            rec(true, true, true, true, false, false, true)
        );
        assert_eq!(
            super::map_parse_options(true, false, false, true, false, false).effective_recording(),
            rec(true, true, true, false, false, false, true)
        );

        // 9. Verify passes (empty vs namespace rule; obligated=false vs true)
        let empty = Declared::none();
        let ns_rule = Rule {
            parent: Parent::Root,
            kind: KeyKind::Namespace,
            name: Name::Identifier(b"acme".to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(b"legacy".to_vec()),
        };
        let ns_decl = Declared::new(vec![ns_rule], vec![], vec![], vec![]).unwrap();

        // 9a. Verify post_walk (tree): never decl_extents or odr_uses
        assert_eq!(
            crate::verify_job::post_walk_parse_options(&empty).effective_recording(),
            rec(true, true, false, false, false, false, true)
        );
        assert_eq!(
            crate::verify_job::post_walk_parse_options(&ns_decl).effective_recording(),
            rec(true, true, false, true, true, false, true)
        );

        // 9b. Verify overlay_walk: decl_extents ONLY when obligated or renamed
        let empty_overlay = Overlay {
            edits: Digest([0; 32]),
            files: Vec::new(),
            spellings: Vec::new(),
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };
        let loaded_plain = super::post::Loaded::new(&empty_overlay, Digest([1; 32]));
        assert_eq!(
            crate::verify_job::overlay_walk_parse_options(&empty, false, &loaded_plain, &[])
                .effective_recording(),
            rec(true, true, false, false, false, false, true)
        );
        assert_eq!(
            crate::verify_job::overlay_walk_parse_options(&ns_decl, false, &loaded_plain, &[])
                .effective_recording(),
            rec(true, true, false, true, true, false, true)
        );
        // The same rule in a rename request (WP-998).
        assert_eq!(
            crate::verify_job::overlay_walk_parse_options(&ns_decl, true, &loaded_plain, &[])
                .effective_recording(),
            rec(true, true, true, true, true, false, true)
        );
        let obligated_overlay = Overlay {
            edits: Digest([0; 32]),
            files: Vec::new(),
            spellings: vec![Obligation { file: 0, lo: 0, hi: 1, key: Digest([2; 32]) }],
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };
        // One entity under another name (WP-948): `decl_extents` without an
        // obligation too.
        let renamed = Rule {
            parent: Parent::Root,
            kind: KeyKind::Function,
            name: Name::Identifier(b"f2".to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(b"f".to_vec()),
        };
        let renamed = Declared::new(vec![renamed], vec![], vec![], vec![]).unwrap();
        assert_eq!(
            crate::verify_job::overlay_walk_parse_options(&renamed, false, &loaded_plain, &[])
                .effective_recording(),
            rec(true, true, true, true, true, false, true)
        );
        let loaded_ob = super::post::Loaded::new(&obligated_overlay, Digest([3; 32]));
        assert_eq!(
            crate::verify_job::overlay_walk_parse_options(&empty, false, &loaded_ob, &[])
                .effective_recording(),
            rec(true, true, true, true, false, false, true)
        );

        // 9c. Verify pre_image (Step 4): lookup facts for snapshot admission
        assert_eq!(
            crate::verify_job::pre_image_parse_options(&empty, &[]).effective_recording(),
            rec(true, true, false, false, false, false, true)
        );
        assert_eq!(
            crate::verify_job::pre_image_parse_options(&ns_decl, &[]).effective_recording(),
            rec(true, true, false, true, false, false, true)
        );
    }

    /// WP-482 item B: survey discover (`Pass::Discover` and `Pass::Rediscover`)
    /// writes `{observer}.placement` evidence without computing a semantic
    /// digest, raw facts, edits, names, or `made_by`.
    #[test]
    fn wp482_survey_discover_skips_digest_and_facts() {
        use std::collections::{BTreeSet, HashSet};

        use slip_exec::store::{Access, Store};
        use slip_model::migrate::MigrateRule;
        use slip_model::transform::Ownership;

        let dir = super::case_scratch::Scratch::in_test_root_or_temp("wp482-survey-discover")
            .unwrap()
            .canonicalized()
            .unwrap();
        let src = dir.join("src");
        let sites = dir.join("sites");
        let store_dir = dir.join("store");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&sites).unwrap();
        std::fs::write(
            src.join("h.h"),
            "#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n#define WRAP }\nWRAP\n#endif\n\
             namespace legacy {\n#if 1\ninline int move() { return 1; }\n#endif\n}\n",
        )
        .unwrap();
        std::fs::write(
            src.join("a.cpp"),
            "#include \"h.h\"\nint main() { return legacy::move(); }\n",
        )
        .unwrap();
        let observer = Observer {
            id: Digest([9; 32]),
            command: Command {
                directory: src.to_str().unwrap().as_bytes().to_vec(),
                argv: ["clang++", "-std=c++20", "-UA6_SCOPE", "-c", "a.cpp"]
                    .iter()
                    .map(|a| a.as_bytes().to_vec())
                    .collect(),
                env: Vec::new(),
            },
            language: Language::Cxx,
            main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let ownership =
            Ownership { owned: vec![src.to_str().unwrap().as_bytes().to_vec()], readonly: vec![] };
        let store = Store::open(&store_dir, Access::Exclusive).unwrap();
        let mut published = HashSet::new();

        for pass in [
            crate::migrate_run::placement::Pass::Discover,
            crate::migrate_run::placement::Pass::Rediscover(BTreeSet::new()),
        ] {
            let ev_path = sites.join(format!("{}.placement", observer.id));
            let _ = std::fs::remove_file(&ev_path);
            let shard = super::map_shard_survey(
                &observer,
                1 << 62,
                (true, false),
                &rule,
                (Digest([5; 32]), &ownership),
                Some((sites.as_path(), &pass)),
                &store,
                &mut published,
            )
            .unwrap();
            assert_eq!(shard.outcome.status, Status::Ok, "{}", shard.outcome.message);
            assert!(ev_path.is_file(), "discover must publish placement evidence");
            assert!(shard.digests.is_none(), "discover must not compute digests");
            assert!(shard.facts.is_none(), "discover must not extract facts");
            assert!(shard.edits.is_none(), "discover must not produce edits");
            assert!(shard.names.is_none(), "discover must not emit names");
            assert!(shard.made_by.is_none(), "discover must not stamp made_by");
            assert!(shard.negatives.is_none(), "discover must not record lookups");
            assert!(shard.found.is_none(), "discover must not record found lookups");
            assert!(published.is_empty(), "discover must publish no fact/cover blobs");
        }
    }

    /// WP-482 (F1, F2): `map_survey_discover` (using `decl_only_ties` +
    /// `members::collect` under reduced `decl_extents_only` parse options)
    /// produces byte-identical `.placement` and `.hazards` evidence to full
    /// `extract_facts` (main's code path) across all three active-macro-
    /// namespace tie fixtures (hidden friend + friend class, block-scope
    /// entity, keyless partial specialisation + deduction guide).
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "three active-macro tie fixtures compared byte-for-byte against full extract"
    )]
    fn wp482_discover_placement_evidence_matches_full_extract() {
        use std::collections::{BTreeSet, HashSet};

        use slip_exec::store::{Access, Store};
        use slip_model::migrate::MigrateRule;
        use slip_model::transform::Ownership;
        use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

        let cases = [
            (
                "hidden-friend",
                "#define WRAP namespace hidden {\n\
                 WRAP\n\
                 #undef WRAP\n\
                 #define WRAP }\n\
                 WRAP\n\
                 #define LEGACY_FN(n, v) inline int n() { return v; }\n\
                 namespace legacy {\n\
                 struct hc { int v; friend struct partner; friend bool operator==(hc a, hc b) { return a.v == b.v; } };\n\
                 #if 1\n\
                 inline int together() { return 4; }\n\
                 LEGACY_FN(guarded, 5)\n\
                 #endif\n\
                 inline int move() { return 1; }\n\
                 namespace { int stay() { return 2; } }\n\
                 }\n",
                "#include \"tied.h\"\n\
                 int main() { legacy::hc a{1}, b{1}; return (a == b) ? legacy::move() + legacy::together() + legacy::guarded() + legacy::stay() - 12 : 1; }\n",
            ),
            (
                "block-scope",
                "#define WRAP namespace hidden {\n\
                 WRAP\n\
                 #undef WRAP\n\
                 #define WRAP }\n\
                 WRAP\n\
                 namespace legacy {\n\
                 inline int caller_fn() { extern int bx; return bx; }\n\
                 #if 1\n\
                 inline int together() { return 4; }\n\
                 #endif\n\
                 }\n",
                "#include \"tied.h\"\n\
                 namespace legacy { int bx = 7; }\n\
                 int main() { return legacy::caller_fn() + legacy::together() - 11; }\n",
            ),
            (
                "keyless-spec",
                "#define WRAP namespace hidden {\n\
                 WRAP\n\
                 #undef WRAP\n\
                 #define WRAP }\n\
                 WRAP\n\
                 namespace legacy {\n\
                 template <class T> struct Box { T v; };\n\
                 template <class T> requires ([] { return true; }()) struct Box<T *> { int m() { return 3; } };\n\
                 template <class T> requires ([] { return true; }()) Box(T) -> Box<T>;\n\
                 #if 1\n\
                 inline int together() { return 4; }\n\
                 #endif\n\
                 }\n",
                "#include \"tied.h\"\n\
                 int main() { auto b = legacy::Box(1); return b.v + legacy::Box<int *>{}.m() + legacy::together() - 8; }\n",
            ),
        ];

        for (label, hdr, cpp) in cases {
            let dir =
                crate::case_scratch::Scratch::in_test_root_or_temp(&format!("wp482-ev-{label}"))
                    .unwrap();
            let src = dir.join("src");
            let store_dir = dir.join("store");
            let discover_sites = dir.join("discover-sites");
            let full_sites = dir.join("full-sites");
            std::fs::create_dir_all(&src).unwrap();
            std::fs::create_dir_all(&discover_sites).unwrap();
            std::fs::create_dir_all(&full_sites).unwrap();
            std::fs::write(src.join("tied.h"), hdr).unwrap();
            let main_cpp = src.join("first.cpp");
            std::fs::write(&main_cpp, cpp).unwrap();

            let observer = Observer {
                id: Digest([9; 32]),
                command: Command {
                    directory: src.to_str().unwrap().as_bytes().to_vec(),
                    argv: vec![
                        b"clang++".to_vec(),
                        b"-std=c++20".to_vec(),
                        b"-c".to_vec(),
                        main_cpp.to_str().unwrap().as_bytes().to_vec(),
                    ],
                    env: Vec::new(),
                },
                language: Language::Cxx,
                main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
                cost_hint: 1,
                origins: vec![Origin { configuration: 0, entry: 0 }],
            };
            let rule = MigrateRule::parse("legacy", "acme").unwrap();
            let ownership = Ownership {
                owned: vec![src.to_str().unwrap().as_bytes().to_vec()],
                readonly: vec![],
            };
            let store = Store::open(&store_dir, Access::Exclusive).unwrap();
            let mut published = HashSet::new();

            for pass in [
                crate::migrate_run::placement::Pass::Discover,
                crate::migrate_run::placement::Pass::Rediscover(BTreeSet::new()),
            ] {
                let d_ev = discover_sites.join(format!("{}.placement", observer.id));
                let d_hz = discover_sites.join(format!("{}.hazards", observer.id));
                let f_ev = full_sites.join(format!("{}.placement", observer.id));
                let f_hz = full_sites.join(format!("{}.hazards", observer.id));
                for p in [&d_ev, &d_hz, &f_ev, &f_hz] {
                    let _ = std::fs::remove_file(p);
                }

                // 1. Head discover path (`map_survey_discover` under `decl_extents_only`).
                let shard = super::map_shard_survey(
                    &observer,
                    1 << 62,
                    (false, false),
                    &rule,
                    (Digest([5; 32]), &ownership),
                    Some((discover_sites.as_path(), &pass)),
                    &store,
                    &mut published,
                )
                .unwrap();
                assert_eq!(shard.outcome.status, Status::Ok, "{label}: {}", shard.outcome.message);

                // 2. Main full-extract path (`survey_plan_parse_options` + `extract_facts`).
                let opts = pass.options();
                let checks = pass.policy();
                let parse = super::survey_plan_parse_options(Some(&opts), checks.as_ref());
                let (full_shard, full_ev) =
                    super::parse_observer_with(&observer, Phase::Map, 1 << 62, parse, |unit| {
                        assert_eq!(unit.errors(), 0);
                        let classify_path = |file| -> Vec<u8> {
                            unit.real_path(file).map_or_else(Vec::new, <[u8]>::to_vec)
                        };
                        let _ = slip_refactor::relocate::extract_facts(
                            unit,
                            &rule,
                            &ownership,
                            &classify_path,
                        )
                        .unwrap();
                        pass.evidence(unit)
                    })
                    .unwrap();
                assert_eq!(full_shard.outcome.status, Status::Ok);
                full_ev.unwrap().publish(&full_sites, &observer.id).unwrap();

                assert_eq!(
                    std::fs::read(&d_ev).unwrap(),
                    std::fs::read(&f_ev).unwrap(),
                    "{label}: .placement evidence bytes must match full extract byte-for-byte"
                );
                assert_eq!(
                    std::fs::read(&d_hz).ok(),
                    std::fs::read(&f_hz).ok(),
                    "{label}: .hazards evidence bytes must match full extract byte-for-byte"
                );
            }
        }
    }
}
