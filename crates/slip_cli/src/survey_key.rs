//! The round-0 reuse key of `slip migrate run` (`spec/migrate.md` §10; design 254r2
//! §1.2 to §1.4, WP-254 fix round 3, class D).
//!
//! A shard carries its own key, written by its producer in the same atomic publish:
//! the store address and header (plan, observer, phase, round), section 40 `facts.rule`,
//! `inputs` and `negatives`, and section 65 `made_by` (the image the worker ran and the
//! `Ownership` blob its job carried). No store-level record is read: there is no meta
//! file, epoch or override.
//!
//! - [`valid`] is the reuse rule R, the only reuse check.
//! - [`KeyedShards`] is the read gate: the fold opens a shard only when the
//!   content id of the bytes at its address is the one this run accepted.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File};
use std::io::Read as _;
use std::os::unix::ffi::OsStrExt;
#[cfg(target_os = "linux")]
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use slip_exec::store::Store;
use slip_exec::worker::ImageIdentity;
use slip_model::hash::{Hasher, content_digest};
use slip_model::migrate::MigrateRule;
use slip_model::{Digest, Observer, Phase, Plan, RunRecord, Shard, Status};

use crate::commands::{Failure, Result as CommandResult};
use crate::declare::cover_records::Covers;

static IMAGE: OnceLock<Option<Digest>> = OnceLock::new();
static IMAGE_HASH_COUNT: AtomicUsize = AtomicUsize::new(0);

/// Number of times this process has hashed its executable image locally (WP-482).
pub(crate) fn image_hash_count() -> usize {
    IMAGE_HASH_COUNT.load(Ordering::Relaxed)
}

/// Records this process's local image-hash count to
/// `$SLIP_IMAGE_HASH_LOG/<role>.<pid>` when the test-instrumentation variable
/// is set (WP-482). No-op in normal runs.
pub(crate) fn record_image_hash_count(role: &str) {
    let Some(dir) = std::env::var_os("SLIP_IMAGE_HASH_LOG") else { return };
    // test-scratch: one case owner: the instrumented test supplies its own log directory.
    let path = std::path::PathBuf::from(dir).join(format!("{role}.{}", std::process::id()));
    let _ = fs::write(path, format!("{}\n", image_hash_count()));
}

#[cfg(target_os = "linux")]
struct PinnedImage {
    /// Kept open for the coordinator's lifetime to pin the running executable's
    /// `(dev, ino)` so the inode cannot be recycled after an unlink/replace.
    _pin: File,
    identity: ImageIdentity,
}

#[cfg(target_os = "linux")]
static PINNED: OnceLock<Option<PinnedImage>> = OnceLock::new();

fn hash_file(file: &mut File) -> Option<Digest> {
    IMAGE_HASH_COUNT.fetch_add(1, Ordering::Relaxed);
    let mut hasher = Hasher::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            return Some(hasher.finalize());
        }
        hasher.update(&buf[..n]);
    }
}

#[cfg(target_os = "linux")]
fn pinned_image() -> Option<&'static PinnedImage> {
    PINNED
        .get_or_init(|| {
            let mut file = File::open("/proc/self/exe").ok()?;
            let meta = file.metadata().ok()?;
            let mut digest = hash_file(&mut file)?;
            // TRIAL ONLY: a replay answers as the image that made the kept store.
            if let Some(root) = std::env::var_os("SLIP_KEEP") {
                let root = std::path::PathBuf::from(root);
                fs::create_dir_all(&root).ok()?;
                fs::write(root.join("image"), digest.to_string()).ok()?;
            } else if let Some(root) = std::env::var_os("SLIP_REPLAY") {
                let text = fs::read_to_string(std::path::Path::new(&root).join("image")).ok()?;
                digest = Digest::from_hex(text.trim())?;
            }
            Some(PinnedImage {
                _pin: file,
                identity: ImageIdentity { dev: meta.dev(), ino: meta.ino(), digest },
            })
        })
        .as_ref()
}

/// Checks a coordinator [`ImageIdentity`] hint against an already-open
/// executable file handle (WP-482).
///
/// On Linux, returns `Some(hint.digest)` iff `fstat(file)` matches
/// `(hint.dev, hint.ino)`. On mismatch or non-Linux hosts, returns `None` so
/// the caller falls back to hashing its own executable locally.
#[cfg(target_os = "linux")]
pub(crate) fn verify_image_hint_for_file(file: &File, hint: ImageIdentity) -> Option<Digest> {
    let meta = file.metadata().ok()?;
    ((meta.dev(), meta.ino()) == (hint.dev, hint.ino)).then_some(hint.digest)
}

#[cfg(not(target_os = "linux"))]
#[allow(dead_code, reason = "Linux-only identity verification; non-Linux hashes locally")]
pub(crate) fn verify_image_hint_for_file(_file: &File, _hint: ImageIdentity) -> Option<Digest> {
    None
}

/// Coordinator-side running executable identity to send to workers over the
/// worker protocol (WP-482).
///
/// On Linux, opens and pins `/proc/self/exe` once, hashes that open descriptor
/// once, seeds [`running_image`], and returns `(dev, ino, digest)`. On
/// non-Linux hosts returns `None` so workers hash locally.
pub(crate) fn coordinator_image_identity() -> Option<ImageIdentity> {
    #[cfg(target_os = "linux")]
    {
        let pinned = pinned_image()?;
        let _ = IMAGE.set(Some(pinned.identity.digest));
        Some(pinned.identity)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

// Verification never initiates a binary read. The only source of this
// value is a checked coordinator message, even if a different task has
// already computed a local digest for its own use.
static ACCEPTED: OnceLock<Digest> = OnceLock::new();

pub(crate) fn accepted_image() -> Option<Digest> {
    ACCEPTED.get().copied()
}

/// Returns the coordinator's [`ImageIdentity`] only if this process has
/// already computed it via [`coordinator_image_identity`] or [`running_image`]
/// — never triggers a binary hash (WP-482). Used by pools such as `verify_cmd`
/// that may run either standalone (zero hashes) or inside `migrate_run`
/// (reusing the coordinator's already-pinned identity).
pub(crate) fn cached_coordinator_image_identity() -> Option<ImageIdentity> {
    #[cfg(target_os = "linux")]
    {
        PINNED.get().and_then(|opt| opt.as_ref().map(|p| p.identity))
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Worker-side handler for `ToWorker::Image` (WP-482).
///
/// On Linux, opens `/proc/self/exe` and accepts `hint.digest` iff its
/// `(st_dev, st_ino)` matches `(hint.dev, hint.ino)`. On mismatch, error, or
/// non-Linux hosts, leaves the local digest unset so [`running_image`] falls
/// back to hashing this process's own executable locally.
pub(crate) fn accept_coordinator_image(hint: ImageIdentity) -> bool {
    #[cfg(target_os = "linux")]
    {
        let Ok(file) = File::open("/proc/self/exe") else {
            return false;
        };
        let Some(digest) = verify_image_hint_for_file(&file, hint) else {
            return false;
        };
        let _ = IMAGE.set(Some(digest));
        if IMAGE.get() != Some(&Some(digest)) {
            return false;
        }
        let _ = ACCEPTED.set(digest);
        true
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = hint;
        false
    }
}

/// The content digest of the image this process runs, read once per process (design
/// 254r2 §1.2): `/proc/self/exe` where that exists (the running inode, even after the
/// path was replaced), else `std::env::current_exe()`. `None` when neither can be read.
pub(crate) fn running_image() -> Option<Digest> {
    *IMAGE.get_or_init(|| {
        #[cfg(target_os = "linux")]
        if let Some(pinned) = pinned_image() {
            return Some(pinned.identity.digest);
        }
        let mut file = File::open("/proc/self/exe")
            .or_else(|_| std::env::current_exe().and_then(File::open))
            .ok()?;
        hash_file(&mut file)
    })
}

pub(crate) fn require_running_image(command: &str) -> CommandResult<Digest> {
    running_image().ok_or_else(|| {
        Failure::Input(format!(
            "{command}: cannot read the running slip image (/proc/self/exe), which keys round 0"
        ))
    })
}

/// The running coordinator's key: `(plan_id, rule, files_id, tool)` (§1.3).
#[derive(Clone, Debug)]
pub(crate) struct Key {
    pub plan: Digest,
    pub rule: MigrateRule,
    pub files: Digest,
    pub tool: Digest,
    pub cover_records: bool,
    /// What the plan declares, so `plan` keys it.
    pub closed_world: bool,
}

/// The first condition of R a stored shard failed (§1.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stale {
    /// No shard at the address.
    Absent,
    /// Condition 1: the bytes do not decode as a shard.
    Undecodable,
    /// Condition 1: the shard names another observer, phase or round.
    Header,
    /// Condition 2: status not `ok`, or errors.
    NotOk,
    /// Condition 3: no `made_by` section.
    NoMadeBy,
    /// Condition 3: `made_by.tool` is not the running image.
    Tool,
    /// Condition 4: no `facts` section.
    NoFacts,
    /// Condition 4: `facts.rule` is not this run's rule.
    Rule,
    /// Condition 5: `made_by.files` is not this run's `Ownership` blob.
    Files,
    /// Condition 6: no `digests` section.
    NoDigests,
    /// A DECL writer needs pre-image cover records from the round-0 worker.
    NoCoverRecords,
    /// Condition 6: a blob of `facts.blobs` is not in the store.
    Blob(Digest),
    /// Condition 7: no `inputs` section.
    NoInputs,
    /// Condition 7: an input's size or content changed.
    Input(Vec<u8>),
    /// Condition 7: a negative input now exists.
    Negative(Vec<u8>),
    /// Condition 7: no `found` section.
    NoFound,
    /// Condition 7: a lookup now leads to another file, or the inputs are other files
    /// ([`crate::negatives::relocated`]).
    Relocated(String),
}

impl fmt::Display for Stale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stale::Absent => f.write_str("no shard"),
            Stale::Undecodable => f.write_str("the shard does not decode"),
            Stale::Header => f.write_str("the shard names another observer, phase or round"),
            Stale::NotOk => f.write_str("the shard is not ok"),
            Stale::NoMadeBy => f.write_str("the shard has no made_by section"),
            Stale::Tool => f.write_str("the shard was made by another slip binary"),
            Stale::NoFacts => f.write_str("the shard has no facts section"),
            Stale::Rule => f.write_str("the shard's facts are of another rule"),
            Stale::Files => f.write_str("the shard was made under other ownership lists"),
            Stale::NoDigests => f.write_str("the shard has no digests section"),
            Stale::NoCoverRecords => f.write_str("the shard has no pre-image cover records"),
            Stale::Blob(id) => write!(f, "fact blob {id} is not in the store"),
            Stale::NoInputs => f.write_str("the shard has no inputs section"),
            Stale::Input(p) => write!(f, "input {} changed", String::from_utf8_lossy(p)),
            Stale::Negative(p) => write!(f, "{} now exists", String::from_utf8_lossy(p)),
            Stale::NoFound => f.write_str("the shard does not say where its lookups led"),
            Stale::Relocated(why) => f.write_str(why),
        }
    }
}

/// File checks shared across observers, so a shared header is hashed once (§1.3 rule 7).
#[derive(Debug, Default)]
pub(crate) struct Memo {
    inputs: HashMap<(Vec<u8>, u64, Digest), bool>,
    negatives: HashMap<Vec<u8>, bool>,
    leads: crate::negatives::Leads,
    blobs: HashSet<Digest>,
}

/// Rule R's conditions 1 and 3 to 5, on a decoded shard: what both routes check.
fn keyed(shard: &Shard, key: &Key, observer: &Digest, round: u64) -> Result<(), Stale> {
    if shard.observer != *observer || shard.phase != Phase::Map || shard.round != round {
        return Err(Stale::Header);
    }
    let Some(made_by) = &shard.made_by else { return Err(Stale::NoMadeBy) };
    if made_by.tool != key.tool {
        return Err(Stale::Tool);
    }
    let Some(facts) = &shard.facts else { return Err(Stale::NoFacts) };
    if facts.rule != key.rule {
        return Err(Stale::Rule);
    }
    if made_by.files != key.files {
        return Err(Stale::Files);
    }
    Ok(())
}

/// The reuse rule R (`spec/migrate.md` §10; design 254r2 §1.3): the decoded shard at
/// `observer`'s round-0 map address and the content id of the bytes accepted, iff
///
/// 1. it decodes and names this observer, phase `map`, round 0;
/// 2. `outcome.status == Ok` and `outcome.errors == 0`;
/// 3. `made_by` is present and `made_by.tool == key.tool`;
/// 4. `facts` is present and `facts.rule == key.rule`;
/// 5. `made_by.files == key.files`;
/// 6. `digests` and every blob of `facts.blobs` are present, along with the
///    cover records blob if DECL output was requested;
/// 7. every `inputs` entry has its recorded size and content on disk, every
///    `negatives` path is still absent, and every place of `found` still leads to its
///    input ([`crate::negatives::relocated`], WP-1031).
///
/// # Errors
///
/// The first condition that fails.
pub(crate) fn valid(
    store: &Store,
    key: &Key,
    observer: &Observer,
    memo: &mut Memo,
) -> Result<(Shard, Digest), Stale> {
    let Ok(Some(bytes)) = store.read_shard(&key.plan, Phase::Map, 0, &observer.id) else {
        return Err(Stale::Absent);
    };
    let Ok((shard, id)) = Shard::from_bytes_with_id(&bytes) else {
        return Err(Stale::Undecodable);
    };
    if shard.observer != observer.id || shard.phase != Phase::Map || shard.round != 0 {
        return Err(Stale::Header);
    }
    if shard.outcome.status != Status::Ok || shard.outcome.errors > 0 {
        return Err(Stale::NotOk);
    }
    keyed(&shard, key, &observer.id, 0)?;
    if shard.digests.is_none() {
        return Err(Stale::NoDigests);
    }
    let facts = shard.facts.as_ref().ok_or(Stale::NoFacts)?;
    let records = shard.made_by.and_then(|made| made.cover_records);
    if key.cover_records && records.is_none() {
        return Err(Stale::NoCoverRecords);
    }
    for blob in facts.blobs.iter().chain(records.iter().filter(|_| key.cover_records)) {
        if !memo.blobs.contains(blob) {
            if !store.blob_path(blob).is_file() {
                return Err(Stale::Blob(*blob));
            }
            memo.blobs.insert(*blob);
        }
    }
    let Some(inputs) = &shard.inputs else { return Err(Stale::NoInputs) };
    for inp in inputs {
        let k = (inp.path.clone(), inp.size, inp.content);
        let same = *memo.inputs.entry(k).or_insert_with(|| {
            let p = Path::new(OsStr::from_bytes(&inp.path));
            match fs::metadata(p) {
                Ok(m) if m.len() == inp.size => {
                    fs::read(p).is_ok_and(|data| content_digest(&data) == inp.content)
                }
                _ => false,
            }
        });
        if !same {
            return Err(Stale::Input(inp.path.clone()));
        }
    }
    for neg in shard.negatives.iter().flatten() {
        let absent =
            *memo.negatives.entry(neg.clone()).or_insert_with(|| !crate::negatives::exists(neg));
        if !absent {
            return Err(Stale::Negative(neg.clone()));
        }
    }
    let Some(found) = &shard.found else { return Err(Stale::NoFound) };
    if let Some(why) = crate::negatives::relocated(&mut memo.leads, found, inputs) {
        return Err(Stale::Relocated(why));
    }
    Ok((shard, id))
}

/// Why the shards a map just wrote cannot be read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum MapGateError {
    /// A shard of this run carries another `made_by.tool`: the binary was replaced under
    /// a running survey (§1.4).
    OtherTool { observer: Digest },
}

/// The ids the read gate expects after this run's map (§1.4, route "map"): each selected
/// observer's last `shard` in this run's `record`, if the bytes at its address are those
/// bytes and they pass R's conditions 1 and 3 to 5. A shard that is not `ok` carries no
/// facts (nothing of it is reused): it is accepted on its content id and condition 1, so
/// the fold still names its status.
///
/// # Errors
///
/// A shard of this run whose `made_by.tool` is not the coordinator's.
pub(crate) fn expected_after_map(
    store: &Store,
    key: &Key,
    selected: &[Observer],
    record: &RunRecord,
    round: u64,
) -> Result<Vec<Option<Digest>>, MapGateError> {
    let last = crate::verify_cmd::last_shards(record);
    let mut expected = Vec::with_capacity(selected.len());
    for o in selected {
        let Some(Some(id)) = last.get(&o.id) else {
            expected.push(None);
            continue;
        };
        let Ok(Some(bytes)) = store.read_shard(&key.plan, Phase::Map, round, &o.id) else {
            expected.push(None);
            continue;
        };
        let shard = match Shard::from_bytes_with_id(&bytes) {
            Ok((s, got)) if got == *id => s,
            _ => {
                expected.push(None);
                continue;
            }
        };
        let accepted = if shard.outcome.status == Status::Ok {
            match keyed(&shard, key, &o.id, round) {
                Ok(()) => true,
                Err(Stale::Tool) => return Err(MapGateError::OtherTool { observer: o.id }),
                Err(_) => false,
            }
        } else {
            shard.observer == o.id && shard.phase == Phase::Map && shard.round == round
        };
        expected.push(accepted.then_some(*id));
    }
    Ok(expected)
}

/// The read gate (§1.4): the round-0 map shards of the selected observers, in plan
/// order, each opened only when the content id of the bytes at its address equals the
/// one this run accepted. Anything else is no shard (the observer is unparsed).
pub(crate) struct KeyedShards<'a> {
    store: &'a Store,
    plan: Digest,
    observers: Vec<Digest>,
    files: Vec<String>,
    expected: Vec<Option<Digest>>,
    dir: Option<std::path::PathBuf>,
    round: u64,
    covers: OnceLock<Covers>,
}

impl<'a> KeyedShards<'a> {
    /// The gate over `selected` (indices of `plan.observers`, ascending), with one
    /// expected content id per selected observer.
    ///
    /// # Panics
    ///
    /// If `expected` is not one per selected observer, or an index is not one of
    /// `plan.observers`.
    pub(crate) fn new(
        store: &'a Store,
        plan_id: Digest,
        plan: &Plan,
        selected: &[usize],
        expected: Vec<Option<Digest>>,
    ) -> KeyedShards<'a> {
        assert_eq!(selected.len(), expected.len(), "one expected id per selected observer");
        let observers = selected.iter().map(|&i| plan.observers[i].id).collect();
        let files = selected
            .iter()
            .map(|&i| String::from_utf8_lossy(&plan.observers[i].main.path).into_owned())
            .collect();
        KeyedShards {
            store,
            plan: plan_id,
            observers,
            files,
            expected,
            dir: None,
            round: 0,
            covers: OnceLock::new(),
        }
    }

    pub(crate) fn with_observations(mut self, dir: std::path::PathBuf) -> Self {
        self.dir = Some(dir);
        self.covers = OnceLock::new();
        self
    }
    pub(crate) fn with_round(mut self, round: u64) -> Self {
        self.round = round;
        self.covers = OnceLock::new();
        self
    }

    /// Whether the survey adopted bytes at this address.
    pub(crate) fn expects(&self, index: usize) -> bool {
        self.expected[index].is_some()
    }

    pub(crate) fn store(&self) -> &'a Store {
        self.store
    }

    /// The covers of the units that these shards bind. They are read once for this set
    /// (WP-1013): its shards are addressed by content id, so a second read could only give
    /// the same. A read that fails keeps nothing.
    pub(crate) fn covers(&self) -> CommandResult<&Covers> {
        if let Some(covers) = self.covers.get() {
            return Ok(covers);
        }
        let covers = Covers::read(self)?;
        Ok(self.covers.get_or_init(|| covers))
    }
}

impl slip_reduce::Shards for KeyedShards<'_> {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        let Some(expected) = self.expected[index] else { return Ok(None) };
        let bytes = if let Some(dir) = &self.dir {
            Some(fs::read(dir.join(self.observers[index].to_string())).map_err(|e| e.to_string())?)
        } else {
            self.store
                .read_shard(&self.plan, Phase::Map, self.round, &self.observers[index])
                .map_err(|e| e.to_string())?
        };
        Ok(bytes.filter(|b| slip_model::formats::content_id(b).is_ok_and(|id| id == expected)))
    }

    fn len(&self) -> usize {
        self.observers.len()
    }

    fn observer(&self, index: usize) -> Digest {
        self.observers[index]
    }

    fn observer_file(&self, index: usize) -> Option<String> {
        self.files.get(index).cloned()
    }
}

impl fmt::Debug for KeyedShards<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeyedShards")
            .field("store", &self.store.root())
            .field("plan", &self.plan)
            .field("observers", &self.observers)
            .field("expected", &self.expected)
            .finish()
    }
}

#[cfg(test)]
use crate::case_scratch;

#[cfg(test)]
pub(crate) mod tests {

    use slip_exec::store::Access;
    use slip_model::migrate::Facts;
    use slip_model::{Command, End, FileRef, Job, Language, MadeBy, Origin, Outcome, Run};

    use super::*;

    pub(crate) struct TestStore {
        pub(crate) store: Store,
        _scratch: case_scratch::Scratch,
    }

    impl TestStore {
        pub(crate) fn new(tag: &str) -> TestStore {
            let scratch =
                case_scratch::Scratch::in_test_root_or_temp(&format!("wp254-survey-key-{tag}"))
                    .unwrap();
            let store = Store::open(&scratch, Access::Exclusive).unwrap();
            TestStore { store, _scratch: scratch }
        }
    }

    pub(crate) fn observer(n: u8) -> Observer {
        Observer {
            id: Digest([n; 32]),
            command: Command { directory: b"/".to_vec(), argv: Vec::new(), env: Vec::new() },
            language: Language::Cxx,
            main: FileRef {
                path: format!("/src/{n}.cpp").into_bytes(),
                size: 0,
                content: Digest([0; 32]),
            },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        }
    }

    fn rule() -> MigrateRule {
        MigrateRule::parse("legacy", "acme").unwrap()
    }

    fn key(tool: Digest) -> Key {
        Key {
            plan: Digest([0x11; 32]),
            rule: rule(),
            files: Digest([0xf1; 32]),
            tool,
            cover_records: false,
            closed_world: false,
        }
    }

    /// A round-0 `ok` map shard with facts, stamped `made_by`.
    pub(crate) fn map_shard(observer: Digest, made_by: Option<MadeBy>, blob: u8) -> Shard {
        Shard {
            observer,
            phase: Phase::Map,
            round: 0,
            outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
            inputs: Some(Vec::new()),
            counters: Vec::new(),
            digests: None,
            verdict: None,
            edits: None,
            binding: None,
            rule_use: None,
            spellings: None,
            names: None,
            negatives: None,
            found: Some(slip_model::Found::default()),
            surplus: None,
            existing_use: None,
            ownership: None,
            token_use: None,
            token_homes: None,
            watched_rows: None,
            facts: Some(Facts { rule: rule(), pp_complete: true, blobs: vec![Digest([blob; 32])] }),
            consulted: None,
            relaxed: None,
            owned_lists: None,
            ownership_pending: None,
            pending_sites: None,
            differing_rows: None,
            outcome_digest: None,
            spelling_answers: None,
            symbols: None,
            pins: None,
            cmdline_skipped: None,
            read_only_cuts: None,
            made_by,
            by_outcome: None,
            causes: None,
            blame: None,
            one_sided_derived: None,
            uncovered: None,
            fresh_name: None,
            fresh_names: None,
            line_edits: None,
            base_image: None,
        }
    }

    fn record(jobs: Vec<(Digest, Option<Digest>)>) -> RunRecord {
        let run = Run {
            tool_slip: String::new(),
            tool_kiln: String::new(),
            plan: Digest([0x11; 32]),
            phase: Phase::Map,
            round: 0,
            started_unix_ns: 0,
            wall_ns: 0,
            cores: 1,
            workers_max: 1,
            memory_budget: 0,
            peak_rss_sum: 0,
        };
        let jobs = jobs
            .into_iter()
            .map(|(observer, shard)| Job {
                observer,
                attempt: 1,
                end: End::Completed,
                shard,
                queued_ns: 0,
                wall_ns: 0,
                cpu_ns: 0,
                peak_rss: 0,
                estimate: 0,
                verify: None,
            })
            .collect();
        RunRecord { run, jobs }
    }

    pub(crate) fn plan_of(observers: Vec<Observer>) -> Plan {
        Plan {
            closed_world: false,
            tool_slip: String::new(),
            tool_kiln: String::new(),
            configurations: Vec::new(),
            observers,
            excluded: Vec::new(),
        }
    }

    /// Design 254r2 §1.4: the gate opens an address only for the content id this run
    /// accepted. The bytes at the address swapped after the decision (another binary's
    /// shard published there) read as no shard: the observer is unparsed.
    #[test]
    fn keyed_shards_open_only_expected_id() {
        use slip_reduce::Shards as _;
        let t = TestStore::new("gate");
        let k = key(Digest([0xa1; 32]));
        let o = observer(1);
        let mine = map_shard(
            o.id,
            Some(MadeBy { tool: k.tool, files: k.files, cover_records: None }),
            0x40,
        );
        let mine_id =
            t.store.publish_shard(&k.plan, Phase::Map, 0, &o.id, &mine.to_bytes()).unwrap();
        let plan = plan_of(vec![o.clone()]);
        let gate = KeyedShards::new(&t.store, k.plan, &plan, &[0], vec![Some(mine_id)]);
        assert_eq!(gate.open(0).unwrap(), Some(mine.to_bytes()), "the accepted bytes open");

        let other = map_shard(
            o.id,
            Some(MadeBy { tool: Digest([0xb2; 32]), files: k.files, cover_records: None }),
            0x40,
        );
        t.store.publish_shard(&k.plan, Phase::Map, 0, &o.id, &other.to_bytes()).unwrap();
        assert_eq!(gate.open(0).unwrap(), None, "swapped bytes are no shard");

        let none = KeyedShards::new(&t.store, k.plan, &plan, &[0], vec![None]);
        assert_eq!(none.open(0).unwrap(), None, "no expected id: unparsed");
    }

    /// Section 65 round-trips through a shard (binary and JSON), and a shard without it
    /// is another shard (another content id).
    #[test]
    fn made_by_round_trips() {
        let m = MadeBy {
            tool: content_digest(b"slip image"),
            files: content_digest(b"files"),
            cover_records: None,
        };
        let s = map_shard(Digest([2; 32]), Some(m), 0x40);
        let bytes = s.to_bytes();
        assert_eq!(Shard::from_bytes(&bytes).unwrap().made_by, Some(m));
        let text = slip_model::formats::dump(&bytes).unwrap();
        let v = slip_model::json::parse(text.as_bytes()).unwrap();
        assert_eq!(slip_model::formats::undump(&v).unwrap(), bytes);
        let bare = map_shard(Digest([2; 32]), None, 0x40).to_bytes();
        assert_ne!(
            slip_model::formats::content_id(&bare).unwrap(),
            slip_model::formats::content_id(&bytes).unwrap()
        );
    }

    /// Design 254r2 §1.2: the tool is the content digest of the running image, read from
    /// `/proc/self/exe` (the running inode), which is the image `current_exe` names here.
    #[test]
    fn made_by_is_the_running_image() {
        let d = running_image().expect("the test binary is readable");
        assert_eq!(d, content_digest(&fs::read("/proc/self/exe").unwrap()));
        assert_eq!(d, content_digest(&fs::read(std::env::current_exe().unwrap()).unwrap()));
        assert_eq!(running_image(), Some(d), "read once, the same answer");
    }

    /// Design 254r2 §1.4: after a map, a shard of this run whose `made_by.tool` is not
    /// the coordinator's is an error for the whole run, not a stale observer. A shard of
    /// this run with no `made_by` (an unreadable image) is no shard; a `failed` shard is
    /// accepted on its id (the fold names it), and an observer whose last attempt
    /// wrote nothing is no shard.
    #[test]
    fn survey_map_with_other_worker_binary_is_an_error() {
        let t = TestStore::new("map-tool");
        let k = key(Digest([0xa1; 32]));
        let (o1, o2, o3) = (observer(1), observer(2), observer(3));
        let stamp = |tool| Some(MadeBy { tool, files: k.files, cover_records: None });
        let put = |o: &Observer, s: &Shard| {
            t.store.publish_shard(&k.plan, Phase::Map, 0, &o.id, &s.to_bytes()).unwrap()
        };

        let good = put(&o1, &map_shard(o1.id, stamp(k.tool), 0x41));
        let bare = put(&o2, &map_shard(o2.id, None, 0x42));
        let mut failed = map_shard(o3.id, None, 0);
        failed.outcome = Outcome {
            status: Status::Failed,
            errors: 0,
            warnings: 0,
            message: "killed".to_owned(),
        };
        failed.facts = None;
        failed.inputs = None;
        failed.found = None;
        let failed_id = put(&o3, &failed);
        let all = [o1.clone(), o2.clone(), o3.clone()];
        let rec = record(vec![(o1.id, Some(good)), (o2.id, Some(bare)), (o3.id, Some(failed_id))]);
        assert_eq!(
            expected_after_map(&t.store, &k, &all, &rec, 0).unwrap(),
            vec![Some(good), None, Some(failed_id)]
        );
        // The last attempt decides; one without a shard is no shard.
        let rec = record(vec![(o1.id, Some(good)), (o1.id, None)]);
        assert_eq!(
            expected_after_map(&t.store, &k, std::slice::from_ref(&o1), &rec, 0).unwrap(),
            vec![None]
        );

        // Another image under this run: an error naming the observer.
        let other = put(&o2, &map_shard(o2.id, stamp(Digest([0xb2; 32])), 0x42));
        let rec = record(vec![(o1.id, Some(good)), (o2.id, Some(other))]);
        assert_eq!(
            expected_after_map(&t.store, &k, &all[..2], &rec, 0),
            Err(MapGateError::OtherTool { observer: o2.id })
        );
    }

    /// Rule R's conditions on one stored shard, each failing alone, in order (the
    /// first failed condition is named).
    #[test]
    fn valid_names_the_first_failed_condition() {
        type Poison = Box<dyn Fn(&mut Shard)>;
        let t = TestStore::new("valid");
        let k = key(Digest([0xa1; 32]));
        let o = observer(1);
        let mut memo = Memo::default();
        assert_eq!(valid(&t.store, &k, &o, &mut memo).unwrap_err(), Stale::Absent);
        let stamp = Some(MadeBy { tool: k.tool, files: k.files, cover_records: None });
        let cases: Vec<(Poison, Stale)> = vec![
            (
                Box::new(|s| {
                    s.outcome = Outcome {
                        status: Status::Diagnosed,
                        errors: 0,
                        warnings: 0,
                        message: "diagnosed".to_owned(),
                    };
                }),
                Stale::NotOk,
            ),
            (Box::new(|s| s.outcome.errors = 1), Stale::NotOk),
            (Box::new(|s| s.outcome.warnings = 0), Stale::NoDigests),
            (Box::new(|s| s.made_by = None), Stale::NoMadeBy),
            (Box::new(|s| s.made_by.as_mut().unwrap().tool = Digest([0xb2; 32])), Stale::Tool),
            (
                Box::new(|s| {
                    s.facts.as_mut().unwrap().rule = MigrateRule::parse("legacy", "z").unwrap();
                }),
                Stale::Rule,
            ),
            (Box::new(|s| s.made_by.as_mut().unwrap().files = Digest([0xf2; 32])), Stale::Files),
        ];
        for (edit, want) in cases {
            let mut s = map_shard(o.id, stamp, 0x40);
            edit(&mut s);
            t.store.publish_shard(&k.plan, Phase::Map, 0, &o.id, &s.to_bytes()).unwrap();
            assert_eq!(valid(&t.store, &k, &o, &mut Memo::default()).unwrap_err(), want);
        }
    }

    /// `spec/migrate.md` §10, rule R: reuse requires the inputs section, and the found
    /// section beside it (`spec/landed/migrate/WP-1031.md` §1).
    #[test]
    fn valid_rejects_missing_inputs_section() {
        use slip_model::digests::{Digests, SCHEME, tu_digest};
        use slip_model::names::Names;

        let t = TestStore::new("valid-inputs");
        let k = key(Digest([0xa1; 32]));
        let o = observer(1);
        let stamp = Some(MadeBy { tool: k.tool, files: k.files, cover_records: None });
        let mut shard = map_shard(o.id, stamp, 0x40);
        shard.facts.as_mut().unwrap().blobs.clear();
        shard.digests =
            Some(Digests { scheme: SCHEME, tu: tu_digest(&[]), groups: vec![], alt: None });
        shard.names = Some(Names::default());

        let good = t.store.publish_shard(&k.plan, Phase::Map, 0, &o.id, &shard.to_bytes()).unwrap();
        assert_eq!(valid(&t.store, &k, &o, &mut Memo::default()).unwrap(), (shard.clone(), good));

        shard.found = None;
        t.store.publish_shard(&k.plan, Phase::Map, 0, &o.id, &shard.to_bytes()).unwrap();
        assert_eq!(valid(&t.store, &k, &o, &mut Memo::default()).unwrap_err(), Stale::NoFound);

        shard.inputs = None;
        t.store.publish_shard(&k.plan, Phase::Map, 0, &o.id, &shard.to_bytes()).unwrap();
        assert_eq!(valid(&t.store, &k, &o, &mut Memo::default()).unwrap_err(), Stale::NoInputs);
    }

    #[test]
    fn reuse_requires_the_cover_blob_only_for_declared_output() {
        use slip_model::digests::{Digests, SCHEME, tu_digest};
        use slip_model::names::Names;

        let t = TestStore::new("cover-records");
        let plain = key(Digest([0xa1; 32]));
        let declared = Key { cover_records: true, ..plain.clone() };
        let o = observer(1);
        let stamp = MadeBy { tool: plain.tool, files: plain.files, cover_records: None };
        let mut shard = map_shard(o.id, Some(stamp), 0x40);
        shard.facts.as_mut().unwrap().blobs.clear();
        shard.digests =
            Some(Digests { scheme: SCHEME, tu: tu_digest(&[]), groups: vec![], alt: None });
        shard.names = Some(Names::default());
        let put = |s: &Shard| {
            t.store.publish_shard(&plain.plan, Phase::Map, 0, &o.id, &s.to_bytes()).unwrap()
        };

        put(&shard);
        assert!(valid(&t.store, &plain, &o, &mut Memo::default()).is_ok());
        assert_eq!(
            valid(&t.store, &declared, &o, &mut Memo::default()).unwrap_err(),
            Stale::NoCoverRecords
        );

        let data = crate::declare::cover_records::encode(&[]);
        let records = content_digest(&data);
        shard.made_by = Some(MadeBy { cover_records: Some(records), ..stamp });
        put(&shard);
        assert_eq!(
            valid(&t.store, &declared, &o, &mut Memo::default()).unwrap_err(),
            Stale::Blob(records)
        );
        assert_eq!(t.store.publish_blob(&data).unwrap(), records);
        assert!(valid(&t.store, &declared, &o, &mut Memo::default()).is_ok());
    }

    /// WP-273 FR1 SF-1: `keyed` rejects a shard whose `facts` section is absent
    /// even when `made_by` is present (`made_by::violation` forbids encoding
    /// such a shard on disk, so this pins `Stale::NoFacts` directly without
    /// masking by `NoMadeBy`).
    #[test]
    fn keyed_rejects_no_facts_even_with_made_by() {
        let k = key(Digest([0xa1; 32]));
        let o = observer(1);
        let stamp = Some(MadeBy { tool: k.tool, files: k.files, cover_records: None });
        let mut s = map_shard(o.id, stamp, 0x40);
        s.facts = None;
        assert_eq!(keyed(&s, &k, &o.id, 0), Err(Stale::NoFacts));
    }

    /// WP-482: `(dev, ino)` verification accepts only the exact pinned file
    /// inode, rejects a different file, rejects a replaced file at the same
    /// path (while the original open descriptor pins its inode), and rejects a
    /// forged hint.
    #[cfg(target_os = "linux")]
    #[test]
    fn wp482_image_hint_verifies_dev_ino_and_rejects_mismatch_or_replace() {
        use std::os::unix::fs::MetadataExt as _;

        let dir = case_scratch::Scratch::in_test_root_or_temp("wp482-image-hint").unwrap();
        let path_a = dir.join("slip_a");
        let path_b = dir.join("slip_b");
        fs::write(&path_a, b"binary version 1").unwrap();
        fs::write(&path_b, b"binary version 2").unwrap();

        // Coordinator opens and pins `path_a` and computes `(dev, ino, digest)`.
        let mut pin_a = File::open(&path_a).unwrap();
        let meta_a = pin_a.metadata().unwrap();
        let digest_a = hash_file(&mut pin_a).unwrap();
        let hint_a = ImageIdentity { dev: meta_a.dev(), ino: meta_a.ino(), digest: digest_a };

        // Same file opened again -> accepted.
        let reopen_a = File::open(&path_a).unwrap();
        assert_eq!(verify_image_hint_for_file(&reopen_a, hint_a), Some(digest_a));

        // Different file -> rejected even when digest is genuine.
        let file_b = File::open(&path_b).unwrap();
        assert_eq!(verify_image_hint_for_file(&file_b, hint_a), None);

        // Forged hint (wrong inode or wrong dev) -> rejected.
        let forged_ino = ImageIdentity { ino: hint_a.ino.wrapping_add(1), ..hint_a };
        assert_eq!(verify_image_hint_for_file(&reopen_a, forged_ino), None);
        let forged_dev = ImageIdentity { dev: hint_a.dev.wrapping_add(1), ..hint_a };
        assert_eq!(verify_image_hint_for_file(&reopen_a, forged_dev), None);

        // Replace `path_a` on disk via unlink + write while `pin_a` stays open:
        // new file has a new inode, so hint_a is rejected.
        fs::remove_file(&path_a).unwrap();
        fs::write(&path_a, b"binary replaced mid-run").unwrap();
        let replaced_a = File::open(&path_a).unwrap();
        assert_eq!(verify_image_hint_for_file(&replaced_a, hint_a), None);
        drop(pin_a);

        // Live process self-check: coordinator_image_identity matches running_image()
        // and verifies against an independent open of `/proc/self/exe`.
        let id = coordinator_image_identity().expect("Linux coordinator identity");
        assert_eq!(running_image(), Some(id.digest));
        let self_exe = File::open("/proc/self/exe").unwrap();
        assert_eq!(verify_image_hint_for_file(&self_exe, id), Some(id.digest));
    }
}
