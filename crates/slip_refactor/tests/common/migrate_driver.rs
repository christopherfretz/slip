//! In-process migration case driver (`docs/wp/WP-193.md` Deliverable 7;
//! `spec/harness.md` §6.2; `docs/design/09-namespace-migration.md` §11.2).
//!
//! Runs a `tests/transform/migrate/<case>` directory (or an inline synthetic
//! case) end-to-end in-process without a CLI:
//! 1. Parse each observer (round 0) and write facts of every fact writer on
//!    the branch (`extract_facts_from_digest`).
//! 2. Fold raw facts to the content-addressed basis with the case's policy.
//! 3. Parse each observer again (round 1), write facts and map claims under
//!    the basis with every claim writer on the branch (`plan_unit`), verifying
//!    shard section 41 (`consulted`) and section 46 (`pins`) round-trip.
//! 4. Run `verify_basis` on the round-1 shards, then `slip_reduce::reduce`
//!    (verifying EDTS section 3 round-trip) and `slip_apply::build`.
//! 5. Compare the applied post-image byte-for-byte against `pre/` overlaid by
//!    `post/`, and compare each rejected site rendered per `09` §11.2 against
//!    `expect.txt`'s `refuse(...)` lines.
//!
//! Never modifies fixture files (`xfail:` lines stay untouched until M4-C1).
//! Designed so WP-194 (wraps) and WP-195 (requalify) plug straight in via
//! `plan_unit` with no driver changes.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use slip_apply::Files as ApplyFiles;
use slip_digest::query::Keys;
use slip_kiln::ParseOptions;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::source::FileId;
use slip_kiln::sites::Sites;
use slip_kiln::tree::Tree;
use slip_model::edits::{PinSite, Place};
use slip_model::editset::{Cause, InsertSite, SetState};
use slip_model::hash::content_digest;
use slip_model::keys::RuleTable;
use slip_model::migrate::{
    BasisPartLoader, FACT_KIND_OWNERSHIP, MigrateRule, OwnershipFact, Policy, local_unit_key,
    policy_name,
};
use slip_model::transform::{Ownership, Script, Transform, TransformKind};
use slip_model::{Command, Digest, EditSet, FileRef, Language, Observer, Origin, Phase, Shard};
use slip_reduce::fold::{
    BasisCheckOutcome, BlobStore, Derived, FileSource, FoldError, FoldOptions, Wraps, fold,
    verify_basis,
};
use slip_reduce::{Options as ReduceOptions, Shards, reduce};
use slip_refactor::relocate::{
    BlobSink, digest_options, extract_facts_from_digest, plan_unit, publish_facts,
};

use super::work_root;

/// One row of `tests/transform/migrate/INDEX.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexEntry {
    pub case: String,
    pub rule: String,
    pub packages: Vec<String>,
}

/// Parses `tests/transform/migrate/INDEX.md` into its case rows.
pub fn parse_index(index_path: &Path) -> Result<Vec<IndexEntry>, String> {
    let text = fs::read_to_string(index_path)
        .map_err(|e| format!("read {}: {e}", index_path.display()))?;
    let mut entries = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('|').map(str::trim).collect();
        // Expect `| case | rule | packages |` -> cols = ["", case, rule, pkgs, ""]
        if cols.len() < 4 {
            continue;
        }
        let case_col = cols[1];
        if !case_col.starts_with('`') || !case_col.ends_with('`') || case_col.len() < 3 {
            continue;
        }
        let case = case_col[1..case_col.len() - 1].to_owned();
        let rule = cols[2].to_owned();
        let pkgs_col = cols[3];
        let mut packages = Vec::new();
        let mut rest = pkgs_col;
        while let Some(start) = rest.find('`') {
            let after = &rest[start + 1..];
            let Some(end) = after.find('`') else { break };
            packages.push(after[..end].to_owned());
            rest = &after[end + 1..];
        }
        if !packages.is_empty() {
            entries.push(IndexEntry { case, rule, packages });
        }
    }
    Ok(entries)
}

/// Returns the cases `INDEX.md` assigns to `package` (e.g. `"M4-M1a"`).
pub fn cases_for_package(index_path: &Path, package: &str) -> Result<Vec<String>, String> {
    Ok(parse_index(index_path)?
        .into_iter()
        .filter(|e| e.packages.iter().any(|p| p == package))
        .map(|e| e.case)
        .collect())
}

/// Returns the cases whose assigned packages are ALL in `merged_packages`.
pub fn cases_assigned_to_merged(
    index_path: &Path,
    merged_packages: &[&str],
) -> Result<BTreeSet<String>, String> {
    Ok(parse_index(index_path)?
        .into_iter()
        .filter(|e| {
            !e.packages.is_empty()
                && e.packages.iter().all(|p| merged_packages.contains(&p.as_str()))
        })
        .map(|e| e.case)
        .collect())
}

/// Path to `tests/transform/migrate` in the workspace root.
pub fn migrate_fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/")
        .parent()
        .expect("workspace root")
        .join("tests/transform/migrate")
}

/// Parsed directives of `<case>/test.txt` (`spec/harness.md` §6.2).
#[derive(Clone, Debug)]
pub struct TestConfig {
    pub rule: MigrateRule,
    pub state: String,
    pub std: String,
    pub args: Vec<String>,
    pub tus: Vec<String>,
    pub owned: Vec<String>,
    pub readonly: Vec<String>,
    pub rebuilt: Vec<String>,
    pub policy: Option<String>,
    pub post_none: bool,
    pub xfail: Option<String>,
    /// The fold's wraps mode (design 195-Ka §2.2). Production, and every fixture,
    /// folds [`Wraps::Wired`] (WP-300: the map writes the plain wrap or refuses);
    /// a test of the plan before wraps folds [`Wraps::Unwired`] through
    /// [`run_inline_case_wraps`].
    pub wraps: Wraps,
}

/// Difference on one file between actual applied post-image and expected post-image.
#[derive(Clone, Debug)]
pub struct FileDiff {
    pub rel_path: String,
    pub actual: Vec<u8>,
    pub expected: Vec<u8>,
}

/// Outcome of running one case through the in-process driver.
/// Reads calling-thread on-CPU `utime + stime` ticks from `/proc/thread-self/stat`
/// (1 tick = 10 ms at Linux `USER_HZ = 100`; zero `unsafe`, immune to sibling
/// threads and host preemption; WP-235 MF-3).
fn thread_cpu_ticks() -> Option<u64> {
    let text = fs::read_to_string("/proc/thread-self/stat").ok()?;
    let rest = text.rsplit_once(')')?.1;
    let mut fields = rest.split_whitespace().skip(11);
    let utime: u64 = fields.next()?.parse().ok()?;
    let stime: u64 = fields.next()?.parse().ok()?;
    Some(utime.saturating_add(stime))
}

/// The on-CPU ticks of the thread `parse_observer_with` ran its callback on,
/// read at the end of the callback (WP-235 FR2 MF-1). Kiln's `run_front_end`
/// parses and calls back on its own `kiln-front-end` thread
/// (`FrontEndOptions::own_thread`, true by default): a new thread per run,
/// which exits before the worker that called `parse_observer_with` reads its
/// own ticks. So its whole total at the end of the callback is the parse's and
/// the callback's CPU (digest, extract, plan), and no delta is needed. When the
/// callback runs on the worker itself, the worker's own delta holds it: 0 here.
fn front_end_ticks(worker: std::thread::ThreadId) -> Option<u64> {
    if std::thread::current().id() == worker { Some(0) } else { thread_cpu_ticks() }
}

/// Splits [`front_end_ticks`] off the result of a `parse_observer_with` whose
/// callback returns `(out, ticks)`. A parse that never called back gives 0:
/// no reading of its front-end thread exists.
#[allow(clippy::type_complexity, reason = "the shape `parse_observer_with` returns")]
fn split_front_end_ticks<S, R, E>(
    res: Result<(S, Option<(R, Option<u64>)>), E>,
) -> (Option<u64>, Result<(S, Option<R>), E>) {
    match res {
        Ok((shard, Some((out, fe)))) => (fe, Ok((shard, Some(out)))),
        Ok((shard, None)) => (Some(0), Ok((shard, None))),
        Err(e) => (Some(0), Err(e)),
    }
}

/// Burns `ticks` of this thread's on-CPU time; the seam of
/// [`run_case_burning`]. It ends on CPU time spent, never on wall-clock time.
fn burn_cpu(ticks: u64) {
    if ticks == 0 {
        return;
    }
    let Some(t0) = thread_cpu_ticks() else { return };
    let mut x: u64 = 1;
    while thread_cpu_ticks().is_some_and(|t| t < t0.saturating_add(ticks)) {
        for i in 0..100_000u64 {
            x = std::hint::black_box(x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(i));
        }
    }
}

#[derive(Debug)]
struct CaseEvidence {
    tree: Tree,
    _tree_parent: case_scratch::Scratch,
    reduction: Option<case_scratch::Scratch>,
}

#[derive(Debug)]
pub struct CaseError {
    message: String,
    evidence: Option<Box<CaseEvidence>>,
}

impl CaseError {
    /// The input tree retained by a failed pipeline run.
    pub fn input_root(&self) -> Option<&Path> {
        self.evidence.as_ref().map(|evidence| evidence.tree.root())
    }
}

impl From<String> for CaseError {
    fn from(message: String) -> Self {
        Self { message, evidence: None }
    }
}

impl std::fmt::Display for CaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

#[derive(Clone, Debug)]
pub struct CaseResult {
    _evidence: Option<std::sync::Arc<CaseEvidence>>,
    pub case: String,
    pub passed: bool,
    pub expected_state: String,
    pub edit_set: Option<EditSet>,
    pub fold_error: Option<String>,
    pub fold_notes: Vec<String>,
    /// A named input refusal at the fold, with the case root rendered relative.
    pub input_refusal: Option<String>,
    /// The final basis stay set and the source root used for its TU-local keys.
    pub stay_set: Option<(slip_model::migrate::StaySetPart, String)>,
    pub actual_post: BTreeMap<String, Vec<u8>>,
    pub expected_post: BTreeMap<String, Vec<u8>>,
    pub file_diffs: Vec<FileDiff>,
    pub rendered_refusals: BTreeSet<String>,
    pub expected_refusals: BTreeSet<String>,
    pub elapsed: Duration,
    /// Per-thread on-CPU ticks summed across the coordinator thread, the
    /// case's own spawned worker threads and the Kiln front-end thread each
    /// parse runs its callback on (`/proc/thread-self/stat`; WP-235 MF-3, FR2
    /// MF-1).
    pub thread_cpu_ticks: Option<u64>,
    /// Load-independent work counter summed across round-0 and round-1
    /// `extract_facts_from_digest` calls (WP-229).
    pub extract_work: u64,
    /// Deterministic fold work summed across `fold` and `verify_basis` (WP-235 MF-3).
    pub fold_work: slip_reduce::fold::FoldWork,
    /// Exact number of observer parses executed for this case (WP-229).
    pub parse_runs: u64,
    /// Number of round-1 observers verified by `verify_basis`
    /// (`BasisCheckOutcome::Fresh(out).basis.observers.len()`; 0 if the case
    /// returned before `verify_basis` completed; WP-229 FR2 N-B).
    pub verify_basis_observers: u64,
    /// Encoded EDTS byte size produced by `slip_reduce::reduce` (WP-229 FR1).
    pub reduce_edts_bytes: u64,
    /// Number of overlay files built by `slip_apply::build` (WP-229 FR1).
    pub applied_files: u64,
}

impl CaseResult {
    /// Human-readable one-line summary for test diagnostics.
    pub fn summary(&self) -> String {
        if self.passed {
            return format!("{}: PASS ({:.2}s)", self.case, self.elapsed.as_secs_f64());
        }
        if let Some(err) = &self.fold_error {
            return format!("{}: FAIL (fold/setup error: {err})", self.case);
        }
        let mut parts = Vec::new();
        if self.rendered_refusals != self.expected_refusals {
            parts.push(format!(
                "refusals actual={:?} != expected={:?}",
                self.rendered_refusals, self.expected_refusals
            ));
        }
        if !self.file_diffs.is_empty() {
            let names: Vec<&str> = self.file_diffs.iter().map(|d| d.rel_path.as_str()).collect();
            parts.push(format!("post-image differs in {}", names.join(", ")));
        }
        if let Some(es) = &self.edit_set {
            parts.push(format!("edit_set.state={:?}", es.state));
        }
        format!("{}: FAIL ({})", self.case, parts.join("; "))
    }
}

/// Runs a `tests/transform/migrate/<case>` directory through the in-process driver.
pub fn run_case(case_dir: &Path) -> Result<CaseResult, CaseError> {
    run_case_with(case_dir, false, 0)
}

/// [`run_case`] with `ticks` of on-CPU time burnt at the end of every
/// `parse_observer_with` callback, on the thread Kiln runs it on (WP-235 FR2
/// MF-1): the test that [`CaseResult::thread_cpu_ticks`] sees that thread.
pub fn run_case_burning(case_dir: &Path, ticks: u64) -> Result<CaseResult, CaseError> {
    run_case_with(case_dir, false, ticks)
}

/// [`run_case`] with `stay <from>::*` appended to the case's policy: every unit
/// under `--from` stays (WP-193 FR4, WD4: whether some stay set cures a refusal
/// rendered `pin none`).
pub fn run_case_staying_everything(case_dir: &Path) -> Result<CaseResult, CaseError> {
    run_case_with(case_dir, true, 0)
}

fn run_case_with(
    case_dir: &Path,
    stay_everything: bool,
    burn: u64,
) -> Result<CaseResult, CaseError> {
    let t0 = Instant::now();
    let case_name = case_dir
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("invalid case dir {}", case_dir.display()))?
        .to_owned();

    let cfg = parse_test_txt(&case_dir.join("test.txt"))?;
    let policy_text = match &cfg.policy {
        Some(p) => {
            fs::read_to_string(case_dir.join(p)).map_err(|e| format!("read policy {p}: {e}"))?
        }
        None => String::new(),
    };
    let policy_text = if stay_everything {
        let nl = if policy_text.is_empty() || policy_text.ends_with('\n') { "" } else { "\n" };
        format!("{policy_text}{nl}stay {}::*\n", MigrateRule::format_path(&cfg.rule.from))
    } else {
        policy_text
    };
    let policy = match Policy::parse(&policy_text) {
        Ok(p) => p,
        Err(e) => {
            // Policy parse error (e.g. `state: input` cases like `migrate-policy-unknown-entry`).
            return Ok(CaseResult {
                _evidence: None,
                case: case_name,
                passed: cfg.state == "input",
                expected_state: cfg.state,
                edit_set: None,
                fold_error: Some(e.to_string()),
                fold_notes: Vec::new(),
                input_refusal: None,
                stay_set: None,
                actual_post: BTreeMap::new(),
                expected_post: BTreeMap::new(),
                file_diffs: Vec::new(),
                rendered_refusals: BTreeSet::new(),
                expected_refusals: BTreeSet::new(),
                elapsed: t0.elapsed(),
                thread_cpu_ticks: None,
                extract_work: 0,
                fold_work: slip_reduce::fold::FoldWork::default(),
                parse_runs: 0,
                verify_basis_observers: 0,
                reduce_edts_bytes: 0,
                applied_files: 0,
            });
        }
    };

    let pre_dir = case_dir.join("pre");
    let pre_files = collect_tree_files(&pre_dir)?;
    let post_dir = case_dir.join("post");
    let mut expected_post = pre_files.clone();
    if post_dir.is_dir() {
        for (rel, bytes) in collect_tree_files(&post_dir)? {
            expected_post.insert(rel, bytes);
        }
    }

    let expected_refusals = parse_expect_refusals(&case_dir.join("expect.txt"))?;
    let cdb_path = case_dir.join("cdb.json");
    let cdb_raw = if cdb_path.is_file() {
        Some(fs::read_to_string(&cdb_path).map_err(|e| format!("read cdb.json: {e}"))?)
    } else {
        None
    };

    run_pipeline(
        &case_name,
        &cfg,
        &policy,
        &pre_files,
        &expected_post,
        &expected_refusals,
        cdb_raw.as_deref(),
        t0,
        burn,
    )
}

/// Runs a self-contained inline case (for unit/integration tests that do not
/// live under `tests/transform/migrate/`), folding [`Wraps::Wired`] as
/// production does.
#[allow(clippy::too_many_arguments)]
pub fn run_inline_case(
    name: &str,
    rule: MigrateRule,
    policy_text: &str,
    pre_files: &[(&str, &str)],
    expected_post_overrides: &[(&str, &str)],
    expected_state: &str,
    expected_refusals: &[&str],
    observers: Option<&[(&str, &[&str])]>,
) -> Result<CaseResult, CaseError> {
    run_inline_case_wraps(
        name,
        rule,
        policy_text,
        pre_files,
        expected_post_overrides,
        expected_state,
        expected_refusals,
        observers,
        Wraps::Wired,
        &[],
    )
}

/// [`run_inline_case`] folding (and verifying the basis) under `wraps`. Under
/// [`Wraps::Unwired`] the fold refuses every `Mixed` root, as main did before
/// WP-300. Rebuilt paths come from the fixture's stated ownership.
#[allow(clippy::too_many_arguments)]
pub fn run_inline_case_wraps(
    name: &str,
    rule: MigrateRule,
    policy_text: &str,
    pre_files: &[(&str, &str)],
    expected_post_overrides: &[(&str, &str)],
    expected_state: &str,
    expected_refusals: &[&str],
    observers: Option<&[(&str, &[&str])]>,
    wraps: Wraps,
    rebuilt: &[&str],
) -> Result<CaseResult, CaseError> {
    let t0 = Instant::now();
    let policy = Policy::parse(policy_text).map_err(|e| e.to_string())?;
    let pre_map: BTreeMap<String, Vec<u8>> =
        pre_files.iter().map(|&(k, v)| (k.to_owned(), v.as_bytes().to_vec())).collect();
    let mut expected_post = pre_map.clone();
    for &(k, v) in expected_post_overrides {
        expected_post.insert(k.to_owned(), v.as_bytes().to_vec());
    }
    let has_dep = pre_map.keys().any(|k| k.starts_with("dep/"));
    let cfg = TestConfig {
        rule,
        state: expected_state.to_owned(),
        std: "c++20".to_owned(),
        args: Vec::new(),
        tus: Vec::new(),
        owned: vec![".".to_owned()],
        // `dep` and the absolute target of a `dep/@@dirlink` ([`dirlinks`]): files
        // reached through the link may be recorded at their real path (a module
        // image's source, WP-298 N-1).
        readonly: if has_dep {
            let link =
                pre_map.get("dep/@@dirlink").map(|t| String::from_utf8_lossy(t).into_owned());
            std::iter::once("dep".to_owned()).chain(link.filter(|t| t.starts_with('/'))).collect()
        } else {
            Vec::new()
        },
        rebuilt: rebuilt.iter().map(|path| (*path).to_owned()).collect(),
        policy: None,
        post_none: expected_post_overrides.is_empty() && expected_state != "refused",
        xfail: None,
        wraps,
    };
    let exp_ref: BTreeSet<String> = expected_refusals.iter().map(|s| (*s).to_owned()).collect();

    if let Some(obs_specs) = observers {
        // Build a synthetic cdb.json using @ROOT@.
        let mut arr = Vec::new();
        for &(tu, extra) in obs_specs {
            let mut argv: Vec<String> = vec!["kiln".to_owned(), "-std=c++20".to_owned()];
            for &a in extra {
                argv.push(a.to_owned());
            }
            argv.push("-I@ROOT@".to_owned());
            if has_dep {
                argv.push("-I@ROOT@/dep".to_owned());
            }
            argv.push("-c".to_owned());
            argv.push(format!("@ROOT@/{tu}"));
            let args_json: Vec<String> = argv
                .iter()
                .map(|a| format!("\"{}\"", a.replace('\\', "\\\\").replace('"', "\\\"")))
                .collect();
            arr.push(format!(
                "{{\"directory\":\"@ROOT@\",\"file\":\"@ROOT@/{tu}\",\"arguments\":[{}]}}",
                args_json.join(",")
            ));
        }
        let cdb_json = format!("[{}]", arr.join(","));
        return run_pipeline(
            name,
            &cfg,
            &policy,
            &pre_map,
            &expected_post,
            &exp_ref,
            Some(&cdb_json),
            t0,
            0,
        );
    }

    run_pipeline(name, &cfg, &policy, &pre_map, &expected_post, &exp_ref, None, t0, 0)
}

// ---------------------------------------------------------------------------
// Core pipeline implementation

#[derive(Default)]
struct MemStore {
    blobs: BTreeMap<Digest, Vec<u8>>,
}

impl BlobSink for MemStore {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.blobs.contains_key(id))
    }
    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        self.blobs.insert(*id, bytes.to_vec());
        Ok(())
    }
}

impl BlobStore for MemStore {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        Ok(self.blobs.get(id).cloned())
    }
}

impl BasisPartLoader for MemStore {
    fn load_part(&self, digest: &Digest) -> Result<Vec<u8>, String> {
        self.blobs.get(digest).cloned().ok_or_else(|| format!("missing basis part {digest}"))
    }
}

struct MemFiles {
    by_abs: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl FileSource for MemFiles {
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(self.by_abs.get(path).cloned())
    }
}

impl ApplyFiles for MemFiles {
    fn read(&self, path: &[u8]) -> std::io::Result<Vec<u8>> {
        self.by_abs.get(path).cloned().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("missing file {}", String::from_utf8_lossy(path)),
            )
        })
    }
    fn identity(&self, _path: &[u8]) -> std::io::Result<Option<(u64, u64)>> {
        Ok(None)
    }
}

struct MemShards {
    items: Vec<(Digest, Vec<u8>, String)>,
}

impl Shards for MemShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.items[index].1.clone()))
    }
    fn len(&self) -> usize {
        self.items.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.items[index].0
    }
    fn observer_file(&self, index: usize) -> Option<String> {
        Some(self.items[index].2.clone())
    }
}

#[allow(clippy::too_many_arguments)]
fn run_pipeline(
    case_name: &str,
    cfg: &TestConfig,
    policy: &Policy,
    pre_files: &BTreeMap<String, Vec<u8>>,
    expected_post: &BTreeMap<String, Vec<u8>>,
    expected_refusals: &BTreeSet<String>,
    cdb_raw: Option<&str>,
    t0: Instant,
    burn: u64,
) -> Result<CaseResult, CaseError> {
    let file_pairs: Vec<(&str, &[u8])> =
        pre_files.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let tree_parent = case_scratch::Scratch::from_root(work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, &format!("drv-{case_name}"), &file_pairs)
        .map_err(|e| format!("create temp tree for {case_name}: {e}"))?;
    let mut evidence = CaseEvidence { tree, _tree_parent: tree_parent, reduction: None };
    match run_pipeline_in(
        case_name,
        cfg,
        policy,
        pre_files,
        expected_post,
        expected_refusals,
        cdb_raw,
        t0,
        burn,
        &mut evidence,
    ) {
        Ok(result) => Ok(CaseResult { _evidence: Some(std::sync::Arc::new(evidence)), ..result }),
        Err(message) => Err(CaseError { message, evidence: Some(Box::new(evidence)) }),
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines, clippy::items_after_statements)]
fn run_pipeline_in(
    case_name: &str,
    cfg: &TestConfig,
    policy: &Policy,
    pre_files: &BTreeMap<String, Vec<u8>>,
    expected_post: &BTreeMap<String, Vec<u8>>,
    expected_refusals: &BTreeSet<String>,
    cdb_raw: Option<&str>,
    t0: Instant,
    burn: u64,
    evidence: &mut CaseEvidence,
) -> Result<CaseResult, String> {
    let tree = &evidence.tree;
    dirlinks(tree.root(), pre_files);
    let root_str = tree.root().to_string_lossy().into_owned();
    let root_prefix = format!("{root_str}/");

    let resolve_rel = |rel: &str| -> Vec<u8> {
        if rel == "." || rel.is_empty() {
            root_str.as_bytes().to_vec()
        } else if rel.starts_with('/') {
            rel.as_bytes().to_vec()
        } else {
            format!("{root_str}/{rel}").into_bytes()
        }
    };
    let mut owned: Vec<Vec<u8>> = cfg.owned.iter().map(|s| resolve_rel(s)).collect();
    owned.sort();
    owned.dedup();
    let mut readonly: Vec<Vec<u8>> = cfg.readonly.iter().map(|s| resolve_rel(s)).collect();
    readonly.sort();
    readonly.dedup();
    let mut rebuilt: Vec<Vec<u8>> = cfg.rebuilt.iter().map(|s| resolve_rel(s)).collect();
    rebuilt.sort();
    rebuilt.dedup();
    let ownership = Ownership { owned, readonly, rebuilt };

    let observers = build_observers(tree, &root_str, cfg, pre_files, cdb_raw)?;
    let mut by_abs: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
    for (rel, bytes) in pre_files {
        by_abs.insert(format!("{root_str}/{rel}").into_bytes(), bytes.clone());
    }
    let mem_files = MemFiles { by_abs };

    // Entity metadata for rendering 09 §11.2 pin names in first-declaration order.
    let mut entity_display: BTreeMap<Digest, String> = BTreeMap::new();
    let mut entity_first_decl: BTreeMap<Digest, (String, u64)> = BTreeMap::new();

    // Round 0: parse each observer and extract raw facts.
    let coord_cpu0 = thread_cpu_ticks();
    let mut worker_cpu_ticks: Option<u64> = Some(0);
    let mut add_worker_ticks = |dt: Option<u64>| {
        worker_cpu_ticks = match (worker_cpu_ticks, dt) {
            (Some(a), Some(b)) => Some(a.saturating_add(b)),
            _ => None,
        };
    };
    let mut blob_store = MemStore::default();
    let mut r0_shards: Vec<(Digest, Vec<u8>, String)> = Vec::with_capacity(observers.len());
    let mut extract_work = 0u64;
    let mut fold_work = slip_reduce::fold::FoldWork::default();
    let mut parse_runs = 0u64;
    for (obs, tu_rel) in &observers {
        parse_runs += 1;
        let obs_c = obs.clone();
        let rule_c = cfg.rule.clone();
        let own_c = ownership.clone();
        let root_pref = root_prefix.clone();
        let (worker_dt, parsed_r0) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let wt0 = thread_cpu_ticks();
                let worker = std::thread::current().id();
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                let res = slip_kiln::parse_observer_with(&obs_c, Phase::Map, 0, opts, |unit| {
                    let out = (|| {
                        let subject_path = |f: FileId| -> Vec<u8> {
                            unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                        };
                        let key_rule = rule_c.to_key_rule();
                        let rules = RuleTable::new(vec![key_rule])
                            .map_err(|e| format!("rule table: {e}"))?;
                        let ro =
                            slip_digest::ReadOnlyFiles::new(Some(&own_c), unit.sm(), &subject_path);
                        let input = slip_digest::Input {
                            ast: unit.ast(),
                            sm: unit.sm(),
                            subject_path: &subject_path,
                            inclusions: unit.inclusions(),
                        };
                        let opts = digest_options(&rules, &ro);
                        let digest_out = slip_digest::digest(&input, &opts);
                        let obs_facts = extract_facts_from_digest(
                            unit,
                            &digest_out,
                            &rule_c,
                            &own_c,
                            &subject_path,
                        )?;
                        let decl_positions =
                            collect_first_decl_positions(unit, &subject_path, &root_pref);
                        Ok::<_, String>((obs_facts, decl_positions))
                    })();
                    burn_cpu(burn);
                    (out, front_end_ticks(worker))
                });
                let (fe, res) = split_front_end_ticks(res);
                let dt = wt0.zip(thread_cpu_ticks()).map(|(a, b)| b.saturating_sub(a));
                (dt.zip(fe).map(|(a, b)| a.saturating_add(b)), res)
            })
            .map_err(|e| format!("spawn round 0: {e}"))?
            .join()
            .map_err(|_| "round 0 thread panicked".to_owned())?;
        add_worker_ticks(worker_dt);
        let (mut shard, round0_res) =
            parsed_r0.map_err(|e| format!("parse observer {tu_rel}: {e}"))?;

        let (obs_facts, decl_positions) = match round0_res {
            Some(Ok(v)) => v,
            Some(Err(e)) => {
                let coord_dt = coord_cpu0.zip(thread_cpu_ticks()).map(|(a, b)| b.saturating_sub(a));
                let total_cpu = coord_dt.zip(worker_cpu_ticks).map(|(a, b)| a.saturating_add(b));
                return Ok(CaseResult {
                    _evidence: None,
                    case: case_name.to_owned(),
                    passed: cfg.state == "input",
                    expected_state: cfg.state.clone(),
                    edit_set: None,
                    fold_error: Some(e),
                    fold_notes: Vec::new(),
                    input_refusal: None,
                    stay_set: None,
                    actual_post: pre_files.clone(),
                    expected_post: expected_post.clone(),
                    file_diffs: Vec::new(),
                    rendered_refusals: BTreeSet::new(),
                    expected_refusals: expected_refusals.clone(),
                    elapsed: t0.elapsed(),
                    thread_cpu_ticks: total_cpu,
                    extract_work,
                    fold_work,
                    parse_runs,
                    verify_basis_observers: 0,
                    reduce_edts_bytes: 0,
                    applied_files: 0,
                });
            }
            None => return Err(format!("observer {tu_rel} produced no unit")),
        };
        extract_work = extract_work.saturating_add(obs_facts.work.total());

        for (blob, _) in obs_facts.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                let own_fact = OwnershipFact::from_bytes(pl).map_err(|e| e.to_string())?;
                // N-B1 (WP-193 FR2): pins render by the name a `stay` names them by.
                for e in own_fact.entities {
                    entity_display.entry(e.key).or_insert_with(|| {
                        e.designator.as_ref().map_or_else(
                            || policy_name(&e.name, &e.namespace_path),
                            |d| slip_model::designator::qualify_display_with_designator(&e.name, d),
                        )
                    });
                }
                for e in own_fact.local {
                    let lk = local_unit_key(&e.key, &blob.file);
                    entity_display.entry(lk).or_insert_with(|| {
                        e.designator.as_ref().map_or_else(
                            || policy_name(&e.name, &e.namespace_path),
                            |d| slip_model::designator::qualify_display_with_designator(&e.name, d),
                        )
                    });
                }
            }
        }
        for (k, (disp, pos)) in decl_positions {
            entity_display.entry(k).or_insert(disp);
            entity_first_decl
                .entry(k)
                .and_modify(|cur| {
                    if pos < *cur {
                        *cur = pos.clone();
                    }
                })
                .or_insert(pos);
        }

        shard.facts = Some(publish_facts(&obs_facts, &mut blob_store)?);
        let bytes = shard.to_bytes();
        Shard::from_bytes(&bytes).map_err(|e| format!("round 0 shard invalid: {e}"))?;
        r0_shards.push((obs.id, bytes, tu_rel.clone()));
    }

    // Fold round-0 facts into the basis.
    let r0_table = MemShards { items: r0_shards };
    // WP-193 K2: every owned input of every shard must carry its readings.
    let mut fold_opts =
        FoldOptions::new(cfg.rule.clone(), ownership.clone(), cfg.wraps, Derived::Unwired);
    fold_opts.policy = policy.clone();
    let fold_out = match fold(&r0_table, &blob_store, &mem_files, &mut fold_opts) {
        Ok(o) => o,
        Err(e) => {
            let is_input = matches!(
                e,
                FoldError::PolicyNamesNothing { .. }
                    | FoldError::PolicyAmbiguous { .. }
                    | FoldError::ObserverErrors { .. }
                    | FoldError::ToNotNamespace { .. }
                    | FoldError::ToIsMacro { .. }
                    | FoldError::ToTail { .. }
                    | FoldError::ToParent { .. }
                    | FoldError::UnlistedDeclaringFiles { .. }
            );
            let coord_dt = coord_cpu0.zip(thread_cpu_ticks()).map(|(a, b)| b.saturating_sub(a));
            let total_cpu = coord_dt.zip(worker_cpu_ticks).map(|(a, b)| a.saturating_add(b));
            return Ok(CaseResult {
                _evidence: None,
                case: case_name.to_owned(),
                passed: cfg.state == "input" && is_input,
                expected_state: cfg.state.clone(),
                edit_set: None,
                fold_error: Some(e.to_string()),
                fold_notes: Vec::new(),
                input_refusal: is_input.then(|| e.to_string().replace(&format!("{root_str}/"), "")),
                stay_set: None,
                actual_post: pre_files.clone(),
                expected_post: expected_post.clone(),
                file_diffs: Vec::new(),
                rendered_refusals: BTreeSet::new(),
                expected_refusals: expected_refusals.clone(),
                elapsed: t0.elapsed(),
                thread_cpu_ticks: total_cpu,
                extract_work,
                fold_work,
                parse_runs,
                verify_basis_observers: 0,
                reduce_edts_bytes: 0,
                applied_files: 0,
            });
        }
    };
    fold_work.shard_opens = fold_work.shard_opens.saturating_add(fold_out.work.shard_opens);
    fold_work.blob_decodes = fold_work.blob_decodes.saturating_add(fold_out.work.blob_decodes);
    fold_work.row_visits = fold_work.row_visits.saturating_add(fold_out.work.row_visits);
    let mut part_store = MemStore::default();
    for (id, bytes) in &fold_out.parts_bytes {
        part_store.blobs.insert(*id, bytes.clone());
    }

    // Build synthetic transform request for `slip_reduce::reduce`.
    let request = Transform {
        kind: TransformKind::Script,
        ownership: ownership.clone(),
        indivisible: true,
        rename: None,
        script: Some(Script {
            id: fold_out.root_digest,
            file: format!("{root_str}/__migrate__.cc").into_bytes(),
            options: Vec::new(),
            steps: 1,
            bytes: 1,
            depth: 1,
        }),
    };
    let request_id = slip_model::formats::content_id(&request.to_bytes())
        .map_err(|e| format!("request content_id: {e}"))?;

    // Round 1: parse each observer, write facts + plan claims under the basis.
    let mut r1_shards: Vec<(Digest, Vec<u8>, String)> = Vec::with_capacity(observers.len());
    for (obs, tu_rel) in &observers {
        let obs_c = obs.clone();
        let rule_c = cfg.rule.clone();
        let own_c = ownership.clone();
        let basis_root = fold_out.basis.clone();
        let parts_map = part_store.blobs.clone();
        let (worker_dt, parsed_r1) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let wt0 = thread_cpu_ticks();
                let worker = std::thread::current().id();
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                let res = slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                    let out = (|| {
                        let subject_path = |f: FileId| -> Vec<u8> {
                            unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                        };
                        let key_rule = rule_c.to_key_rule();
                        let rules = RuleTable::new(vec![key_rule])
                            .map_err(|e| format!("rule table: {e}"))?;
                        let ro =
                            slip_digest::ReadOnlyFiles::new(Some(&own_c), unit.sm(), &subject_path);
                        let input = slip_digest::Input {
                            ast: unit.ast(),
                            sm: unit.sm(),
                            subject_path: &subject_path,
                            inclusions: unit.inclusions(),
                        };
                        let opts = digest_options(&rules, &ro);
                        let digest_out = slip_digest::digest(&input, &opts);
                        let obs_facts = extract_facts_from_digest(
                            unit,
                            &digest_out,
                            &rule_c,
                            &own_c,
                            &subject_path,
                        )?;
                        let sites = Sites::new(unit, &own_c);
                        let files_fn = |f: FileId| -> Option<FileRef> { sites.file_ref(f) };
                        let plan = plan_unit(
                            unit,
                            &rule_c,
                            &own_c,
                            request_id,
                            &basis_root,
                            &parts_map,
                            &files_fn,
                            &subject_path,
                        )?;
                        Ok::<_, String>((obs_facts, plan))
                    })();
                    burn_cpu(burn);
                    (out, front_end_ticks(worker))
                });
                let (fe, res) = split_front_end_ticks(res);
                let dt = wt0.zip(thread_cpu_ticks()).map(|(a, b)| b.saturating_sub(a));
                (dt.zip(fe).map(|(a, b)| a.saturating_add(b)), res)
            })
            .map_err(|e| format!("spawn round 1: {e}"))?
            .join()
            .map_err(|_| "round 1 thread panicked".to_owned())?;
        add_worker_ticks(worker_dt);
        let (mut shard, r1_res) =
            parsed_r1.map_err(|e| format!("parse observer {tu_rel} round 1: {e}"))?;

        let (obs_facts, plan) = r1_res.ok_or_else(|| format!("observer {tu_rel} no unit"))??;
        parse_runs += 1;
        extract_work = extract_work.saturating_add(obs_facts.work.total());
        shard.facts = Some(publish_facts(&obs_facts, &mut blob_store)?);
        shard.consulted = Some(plan.consulted);
        shard.edits = Some(plan.edits);
        shard.pins = plan.pins;
        for c in plan.counters {
            shard.counters.push(c);
        }
        shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
        let bytes = shard.to_bytes();
        // Verify section 41 and section 46 invariants strictly on round-trip.
        let decoded =
            Shard::from_bytes(&bytes).map_err(|e| format!("round 1 shard invalid: {e}"))?;
        assert_eq!(decoded, shard);
        r1_shards.push((obs.id, bytes, tu_rel.clone()));
    }

    // Verify basis against round-1 shards (checks section 41 `consulted` too!).
    let r1_table = MemShards { items: r1_shards };
    let mut verify_opts =
        FoldOptions::new(cfg.rule.clone(), ownership.clone(), cfg.wraps, Derived::Unwired);
    verify_opts.policy = policy.clone();
    let verify_basis_observers = match verify_basis(
        &fold_out.basis,
        &part_store,
        &r1_table,
        &blob_store,
        &mem_files,
        &mut verify_opts,
    )
    .map_err(|e| format!("verify_basis: {e}"))?
    {
        BasisCheckOutcome::Fresh(verified) => {
            fold_work.shard_opens = fold_work.shard_opens.saturating_add(verified.work.shard_opens);
            fold_work.blob_decodes =
                fold_work.blob_decodes.saturating_add(verified.work.blob_decodes);
            fold_work.row_visits = fold_work.row_visits.saturating_add(verified.work.row_visits);
            verified.basis.observers.len() as u64
        }
        BasisCheckOutcome::Stale(reason) => {
            return Err(format!("basis_stale on round 1: {reason}"));
        }
    };

    // Keep reduction files with the fixture on both success and refusal.
    let scratch = case_scratch::Scratch::from_root(work_root, &format!("drv-reduce-{case_name}"))
        .map_err(|e| format!("mkdir scratch: {e}"))?;
    let scratch = evidence.reduction.insert(scratch);
    let plan_id = content_digest(case_name.as_bytes());
    let reduced = reduce(
        &request,
        request_id,
        plan_id,
        1,
        &r1_table,
        &ReduceOptions::new(scratch.to_path_buf()),
    )
    .map_err(|e| format!("reduce: {e}"))?;
    let edit_set = reduced.edits;
    wd4_contested_sites_pin(&edit_set)?;
    let edit_set_bytes = edit_set.to_bytes();
    let edit_set_id = slip_model::formats::content_id(&edit_set_bytes)
        .map_err(|e| format!("edit_set content_id: {e}"))?;
    let decoded_set =
        EditSet::from_bytes(&edit_set_bytes).map_err(|e| format!("EDTS invalid: {e}"))?;
    assert_eq!(decoded_set, edit_set);

    // Enrich display map with EditSet.subjects.
    for s in &edit_set.subjects {
        if !s.display.is_empty() {
            entity_display.entry(s.id).or_insert_with(|| s.display.clone());
        }
    }

    // Render refusals per 09 §11.2.
    let rendered_refusals =
        render_refusals(&edit_set, &root_prefix, pre_files, &entity_display, &entity_first_decl);

    // Apply edits if accepted.
    let mut actual_post = pre_files.clone();
    let mut applied_files = 0u64;
    if edit_set.state == SetState::Accepted {
        let built = slip_apply::build(&edit_set, edit_set_id, &mem_files)
            .map_err(|e| format!("apply::build: {e:?}"))?;
        applied_files = built.overlay.files.len() as u64;
        let blobs_by_id: BTreeMap<Digest, &[u8]> =
            built.blobs.iter().map(|(id, b)| (*id, b.as_slice())).collect();
        for f in &built.overlay.files {
            if let Some(rel) = strip_root(&f.path, &root_prefix)
                && let Some(&post_bytes) = blobs_by_id.get(&f.post.content)
            {
                actual_post.insert(rel, post_bytes.to_vec());
            }
        }
    }

    // Compare post-image byte-for-byte.
    let mut file_diffs = Vec::new();
    let all_keys: BTreeSet<&String> = actual_post.keys().chain(expected_post.keys()).collect();
    for rel in all_keys {
        let act = actual_post.get(rel).cloned().unwrap_or_default();
        let exp = expected_post.get(rel).cloned().unwrap_or_default();
        if act != exp {
            file_diffs.push(FileDiff { rel_path: rel.clone(), actual: act, expected: exp });
        }
    }

    let refusals_match = rendered_refusals == *expected_refusals;
    let passed = if cfg.state == "refused" {
        edit_set.state == SetState::Refused && refusals_match && file_diffs.is_empty()
    } else {
        let no_edit_ok = cfg.post_none
            && edit_set.state == SetState::Refused
            && edit_set.refusals.len() == 1
            && edit_set.refusals[0].cause == Cause::NoEdit
            && edit_set.insertions.refusals.is_empty();
        (edit_set.state == SetState::Accepted || no_edit_ok)
            && refusals_match
            && file_diffs.is_empty()
    };

    let coord_dt = coord_cpu0.zip(thread_cpu_ticks()).map(|(a, b)| b.saturating_sub(a));
    let total_cpu = coord_dt.zip(worker_cpu_ticks).map(|(a, b)| a.saturating_add(b));
    Ok(CaseResult {
        _evidence: None,
        case: case_name.to_owned(),
        passed,
        expected_state: cfg.state.clone(),
        edit_set: Some(edit_set),
        fold_error: None,
        fold_notes: fold_out.notes,
        input_refusal: None,
        stay_set: Some((fold_out.stay_set, root_str)),
        actual_post,
        expected_post: expected_post.clone(),
        file_diffs,
        rendered_refusals,
        expected_refusals: expected_refusals.clone(),
        elapsed: t0.elapsed(),
        thread_cpu_ticks: total_cpu,
        extract_work,
        fold_work,
        parse_runs,
        verify_basis_observers,
        reduce_edts_bytes: edit_set_bytes.len() as u64,
        applied_files,
    })
}

/// WD4 over every driven case (WP-295, D-A): a `contested` site pins the
/// movers its `replace` names (`spec/migrate.md` §8.3, §11.8), never `pin none`.
/// Range sites and insertion sites alike (review of WP-295, SF-3); no migrate
/// claim is an insertion today, so the insertion arm waits for the first one.
///
/// Its reach: a `contested` site needs two observers that vote differently at
/// it, which few driven cases have (`relocate_refusals`
/// `contested_replace_pins_holder_and_found` and
/// `contested_replace_at_global_scope_pins_the_found_mover`), so against "a
/// `replace` names no subject" (review mutant M1) it bites only there. A map-side
/// form, "every requalifier `replace` names a subject", is wider than §11.8: a
/// `replace` whose spelling changes because a namespace on its route moves (a
/// using-directive hop, for one) has no §11.9 mover, as seven
/// `relocate_requalify` cases show (`rq_route_udir_first_hop_moves_reroot`, …),
/// so it is not checked. `relocate_requalify` does not go through this driver.
fn wd4_contested_sites_pin(edit_set: &EditSet) -> Result<(), String> {
    let path = |file: u64| String::from_utf8_lossy(&edit_set.files[file as usize].path);
    for r in &edit_set.refusals {
        let Some(file) = r.file else { continue };
        if r.cause != Cause::Contested {
            continue;
        }
        let site = PinSite::Range(Place { file, lo: r.lo, hi: r.hi });
        if edit_set.pins_of(site).is_none_or(<[_]>::is_empty) {
            return Err(format!("WD4: contested site {}:{}..{} pins none", path(file), r.lo, r.hi));
        }
    }
    for r in &edit_set.insertions.refusals {
        if r.cause != Cause::Contested {
            continue;
        }
        let site =
            PinSite::Insert(InsertSite { file: r.file, at: r.at, side: r.side, rank: r.rank });
        if edit_set.pins_of(site).is_none_or(<[_]>::is_empty) {
            return Err(format!(
                "WD4: contested insertion site {}:{} pins none",
                path(r.file),
                r.at
            ));
        }
    }
    Ok(())
}

fn render_refusals(
    edit_set: &EditSet,
    root_prefix: &str,
    pre_files: &BTreeMap<String, Vec<u8>>,
    entity_display: &BTreeMap<Digest, String>,
    entity_first_decl: &BTreeMap<Digest, (String, u64)>,
) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let format_pins = |site: PinSite| -> String {
        let Some(keys) = edit_set.pins_of(site) else {
            return "none".to_owned();
        };
        if keys.is_empty() {
            return "none".to_owned();
        }
        let mut items: Vec<(Option<&(String, u64)>, String)> = keys
            .iter()
            .map(|k| {
                let name = entity_display.get(k).cloned().unwrap_or_else(|| format!("{k}"));
                (entity_first_decl.get(k), name)
            })
            .collect();
        items.sort_by(|a, b| match (a.0, b.0) {
            (Some(pa), Some(pb)) => pa.cmp(pb).then_with(|| a.1.cmp(&b.1)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.1.cmp(&b.1),
        });
        items.into_iter().map(|(_, n)| n).collect::<Vec<_>>().join(", ")
    };

    for r in &edit_set.refusals {
        let Some(fi) = r.file else { continue };
        let rel = strip_root(&edit_set.files[fi as usize].path, root_prefix).unwrap_or_else(|| {
            String::from_utf8_lossy(&edit_set.files[fi as usize].path).into_owned()
        });
        let (line, col) = pre_files.get(&rel).map_or((1, 1), |b| byte_offset_to_line_col(b, r.lo));
        let reason_name =
            if r.cause == Cause::SiteRefused { r.reason.name() } else { r.cause.name() };
        let site = PinSite::Range(Place { file: fi, lo: r.lo, hi: r.hi });
        let pin_str = format_pins(site);
        out.insert(format!("refuse({reason_name}) {rel}:{line}:{col} pin {pin_str}"));
        // N-B2 (WP-193 FR2): a site refused for several reasons renders each.
        if r.cause == Cause::SiteRefused
            && let Some(reasons) = edit_set.pin_reasons_of(site)
        {
            for reason in reasons {
                out.insert(format!("refuse({}) {rel}:{line}:{col} pin {pin_str}", reason.name()));
            }
        }
    }

    for r in &edit_set.insertions.refusals {
        let rel =
            strip_root(&edit_set.files[r.file as usize].path, root_prefix).unwrap_or_else(|| {
                String::from_utf8_lossy(&edit_set.files[r.file as usize].path).into_owned()
            });
        let (line, col) = pre_files.get(&rel).map_or((1, 1), |b| byte_offset_to_line_col(b, r.at));
        let reason_name =
            if r.cause == Cause::SiteRefused { r.reason.name() } else { r.cause.name() };
        let site =
            PinSite::Insert(InsertSite { file: r.file, at: r.at, side: r.side, rank: r.rank });
        let pin_str = format_pins(site);
        out.insert(format!("refuse({reason_name}) {rel}:{line}:{col} pin {pin_str}"));
        if r.cause == Cause::SiteRefused
            && let Some(reasons) = edit_set.pin_reasons_of(site)
        {
            for reason in reasons {
                out.insert(format!("refuse({}) {rel}:{line}:{col} pin {pin_str}", reason.name()));
            }
        }
    }
    out
}

fn byte_offset_to_line_col(bytes: &[u8], offset: u64) -> (usize, usize) {
    let end = (offset as usize).min(bytes.len());
    let mut line = 1usize;
    let mut col = 1usize;
    for &b in &bytes[..end] {
        if b == b'\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn strip_root(abs: &[u8], root_prefix: &str) -> Option<String> {
    let s = std::str::from_utf8(abs).ok()?;
    s.strip_prefix(root_prefix).map(str::to_owned)
}

/// Collects `(unit_key -> (display_name, (rel_file, byte_offset)))` for entities
/// in `unit`, so pin lists render in first-declaration order (`09` §11.2).
fn collect_first_decl_positions(
    unit: &slip_kiln::Unit<'_>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    root_prefix: &str,
) -> BTreeMap<Digest, (String, (String, u64))> {
    let ast = unit.ast();
    let sm = unit.sm();
    let input = slip_digest::Input { ast, sm, subject_path, inclusions: unit.inclusions() };
    let mut keys = Keys::new(&input);
    let mut out: BTreeMap<Digest, (String, (String, u64))> = BTreeMap::new();
    for d in ast.decls.ids() {
        let kind = ast.decls.get(d).kind();
        if matches!(
            kind,
            DeclKind::Namespace
                | DeclKind::Field
                | DeclKind::ParmVar
                | DeclKind::TemplateTypeParm
                | DeclKind::NonTypeTemplateParm
                | DeclKind::TemplateTemplateParm
                | DeclKind::AccessSpec
                | DeclKind::StaticAssert
                | DeclKind::UsingDirective
                | DeclKind::LinkageSpec
        ) {
            continue;
        }
        let e = keys.entity(d);
        let Ok(raw) = keys.key_id(e) else { continue };
        let loc = ast.decls.get(e).loc();
        if !loc.is_valid() {
            continue;
        }
        let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
        let Some((file, off)) = sm.offset_of(exp) else { continue };
        let abs = subject_path(file);
        let Some(rel) = strip_root(&abs, root_prefix) else { continue };
        let k = if ast.in_anonymous_namespace(e)
            || ast.linkage(e) == slip_kiln::kiln::ast::linkage::Linkage::Internal
        {
            local_unit_key(&raw, &abs)
        } else {
            raw
        };
        let pos = (rel, u64::from(off));
        let disp = slip_digest::display_name(ast, e);
        if disp.is_empty() {
            continue;
        }
        out.entry(k)
            .and_modify(|(_, cur)| {
                if pos < *cur {
                    *cur = pos.clone();
                }
            })
            .or_insert((disp, pos));
    }
    out
}

fn parse_test_txt(path: &Path) -> Result<TestConfig, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut run_line: Option<String> = None;
    let mut state: Option<String> = None;
    let mut std = "c++20".to_owned();
    let mut args: Vec<String> = Vec::new();
    let mut tus: Vec<String> = Vec::new();
    let mut owned: Vec<String> = Vec::new();
    let mut readonly: Vec<String> = Vec::new();
    let mut rebuilt: Vec<String> = Vec::new();
    let mut policy: Option<String> = None;
    let mut post_none = false;
    let mut xfail: Option<String> = None;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else { continue };
        let k = k.trim();
        let v = v.trim();
        match k {
            "run" => run_line = Some(v.to_owned()),
            "state" => state = Some(v.to_owned()),
            "std" => v.clone_into(&mut std),
            "args" => args.extend(v.split_whitespace().map(str::to_owned)),
            "tu" => tus.push(v.to_owned()),
            "owned" => owned.push(v.to_owned()),
            "readonly" => readonly.push(v.to_owned()),
            "rebuilt" => rebuilt.push(v.to_owned()),
            "policy" => policy = Some(v.to_owned()),
            "post" if v == "none" => post_none = true,
            "xfail" => xfail = Some(v.to_owned()),
            _ => {}
        }
    }

    let run = run_line.ok_or_else(|| format!("{}: missing `run:`", path.display()))?;
    let tokens: Vec<&str> = run.split_whitespace().collect();
    let mut from: Option<&str> = None;
    let mut to: Option<&str> = None;
    let mut i = 0;
    while i < tokens.len() {
        match tokens[i] {
            "--from" if i + 1 < tokens.len() => {
                from = Some(tokens[i + 1]);
                i += 2;
            }
            "--to" if i + 1 < tokens.len() => {
                to = Some(tokens[i + 1]);
                i += 2;
            }
            _ => i += 1,
        }
    }
    let from = from.ok_or_else(|| format!("{}: missing `--from` in `run:`", path.display()))?;
    let to = to.ok_or_else(|| format!("{}: missing `--to` in `run:`", path.display()))?;
    let rule = MigrateRule::parse(from, to).map_err(|e| format!("rule: {e}"))?;

    if owned.is_empty() {
        owned.push(".".to_owned());
    }
    if readonly.is_empty() && path.parent().is_some_and(|d| d.join("pre/dep").is_dir()) {
        readonly.push("dep".to_owned());
    }

    Ok(TestConfig {
        rule,
        state: state.unwrap_or_else(|| "verified".to_owned()),
        std,
        args,
        tus,
        owned,
        readonly,
        rebuilt,
        policy,
        post_none,
        xfail,
        wraps: Wraps::Wired,
    })
}

fn parse_expect_refusals(path: &Path) -> Result<BTreeSet<String>, String> {
    let mut out = BTreeSet::new();
    if !path.is_file() {
        return Ok(out);
    }
    let text = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with("refuse(") {
            out.insert(line.to_owned());
        }
    }
    Ok(out)
}

fn collect_tree_files(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut out = BTreeMap::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    collect_tree_files_rec(dir, dir, &mut out)?;
    Ok(out)
}

fn collect_tree_files_rec(
    base: &Path,
    cur: &Path,
    out: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(cur)
        .map_err(|e| format!("read_dir {}: {e}", cur.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("dir entry: {e}"))?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let p = entry.path();
        if p.is_dir() {
            collect_tree_files_rec(base, &p, out)?;
        } else if p.is_file() {
            let rel = p
                .strip_prefix(base)
                .map_err(|e| format!("strip_prefix: {e}"))?
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
            out.insert(rel, bytes);
        }
    }
    Ok(())
}

fn build_observers(
    tree: &Tree,
    root_str: &str,
    cfg: &TestConfig,
    pre_files: &BTreeMap<String, Vec<u8>>,
    cdb_raw: Option<&str>,
) -> Result<Vec<(Observer, String)>, String> {
    if let Some(raw) = cdb_raw {
        let sub = raw.replace("@ROOT@", root_str);
        let val = slip_model::json::parse(sub.as_bytes()).map_err(|e| format!("cdb.json: {e}"))?;
        let slip_model::json::Value::Array(arr) = val else {
            return Err("cdb.json root is not an array".to_owned());
        };
        let mut out = Vec::with_capacity(arr.len());
        for (idx, item) in arr.into_iter().enumerate() {
            let dir = item
                .get("directory")
                .and_then(|v| match v {
                    slip_model::json::Value::Str(s) => Some(s.as_str()),
                    _ => None,
                })
                .ok_or("cdb.json entry missing directory")?;
            let file_s = item
                .get("file")
                .and_then(|v| match v {
                    slip_model::json::Value::Str(s) => Some(s.as_str()),
                    _ => None,
                })
                .ok_or("cdb.json entry missing file")?;
            let argv: Vec<Vec<u8>> =
                if let Some(slip_model::json::Value::Array(a)) = item.get("arguments") {
                    a.iter()
                        .map(|v| match v {
                            slip_model::json::Value::Str(s) => Ok(s.as_bytes().to_vec()),
                            _ => Err("cdb.json arguments entry not a string".to_owned()),
                        })
                        .collect::<Result<Vec<_>, _>>()?
                } else if let Some(slip_model::json::Value::Str(cmd)) = item.get("command") {
                    cmd.split_whitespace().map(|s| s.as_bytes().to_vec()).collect()
                } else {
                    return Err("cdb.json entry missing arguments/command".to_owned());
                };
            let main_path = if Path::new(file_s).is_absolute() {
                PathBuf::from(file_s)
            } else {
                Path::new(dir).join(file_s)
            };
            let main_bytes =
                fs::read(&main_path).map_err(|e| format!("read {}: {e}", main_path.display()))?;
            let main_abs = main_path.to_string_lossy().into_owned();
            let rel =
                main_abs.strip_prefix(&format!("{root_str}/")).unwrap_or(&main_abs).to_owned();
            let command = Command { directory: dir.as_bytes().to_vec(), argv, env: Vec::new() };
            let id = command.observer_id();
            let obs = Observer {
                id,
                command,
                language: Language::Cxx,
                main: FileRef {
                    path: main_abs.into_bytes(),
                    size: main_bytes.len() as u64,
                    content: content_digest(&main_bytes),
                },
                cost_hint: main_bytes.len() as u64,
                origins: vec![Origin { configuration: 0, entry: idx as u64 }],
            };
            out.push((obs, rel));
        }
        return Ok(out);
    }

    let tus: Vec<String> = if cfg.tus.is_empty() {
        pre_files
            .keys()
            .filter(|k| {
                Path::new(k).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("cpp"))
                    && !k.starts_with("dep/")
            })
            .cloned()
            .collect()
    } else {
        cfg.tus.clone()
    };
    let has_dep = pre_files.keys().any(|k| k.starts_with("dep/"));
    let mut extra: Vec<String> = cfg.args.clone();
    extra.push(format!("-I{root_str}"));
    if has_dep {
        extra.push(format!("-I{root_str}/dep"));
    }
    let extra_refs: Vec<&str> = extra.iter().map(String::as_str).collect();
    let mut out = Vec::with_capacity(tus.len());
    for tu in tus {
        let obs = tree.observer(&tu, &cfg.std, &extra_refs);
        out.push((obs, tu));
    }
    Ok(out)
}

/// A file `<dir>/@@dirlink` whose content is `<target>` makes `<dir>` a
/// symbolic link to `<target>` under `root`: one header reached by two paths
/// (re-check l of WP-193, variant v7). Call it after writing `files` there.
pub fn dirlinks(root: &Path, files: &BTreeMap<String, Vec<u8>>) {
    for (rel, bytes) in files {
        if let Some(dir) = rel.strip_suffix("/@@dirlink") {
            let p = root.join(dir);
            let _ = fs::remove_dir_all(&p);
            std::os::unix::fs::symlink(String::from_utf8_lossy(bytes).as_ref(), &p).unwrap();
        }
    }
}

use super::case_scratch;

/// What the engine writes over a basis the fold already converged (WP-249 item 6,
/// the harness oracle): every claim writer on the branch (`plan_unit`, the
/// requalifier included), reduced and applied.
#[derive(Clone, Debug)]
pub struct EngineImage {
    /// The edit set's state.
    pub state: SetState,
    /// The post image by absolute path: every input, edited or not (the pre image
    /// when the set is not accepted).
    pub post: BTreeMap<Vec<u8>, Vec<u8>>,
    /// Each refusal as `<reason> <abs path>+<lo>..<hi>`.
    pub refusals: Vec<String>,
    /// Each refusal's subject, by display name (empty when it has none), in
    /// the order of `refusals`.
    pub refusal_subjects: Vec<String>,
    /// WP-404: each refusal's `spell_rejected` codes, comma-separated (empty for
    /// another reason), in the order of `refusals`.
    pub refusal_codes: Vec<String>,
    /// WP-405: each refusal's Kiln session constructor note, `""` when it has none.
    pub refusal_sessions: Vec<String>,
    /// Every pin of the set's site refusals, by display name: sorted, no two equal.
    pub pins: Vec<String>,
    /// The `m4.*` counters, summed over observers.
    pub counters: BTreeMap<String, u64>,
}

/// Runs round 1 of a migration on `observers` under a converged `basis` (its parts
/// `parts`), then reduce and apply, over `files` (absolute path to bytes). `tag`
/// identifies the reduction plan; the caller owns the reduction scratch.
///
/// # Errors
///
/// A parse, plan, reduce or apply failure, as text.
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one round of a migration end to end, kept in one place for the oracle"
)]
pub fn engine_image(
    tag: &str,
    observers: &[Observer],
    rule: &MigrateRule,
    ownership: &Ownership,
    basis: &slip_model::migrate::BasisRoot,
    parts: &BTreeMap<Digest, Vec<u8>>,
    files: &BTreeMap<Vec<u8>, Vec<u8>>,
    root: &str,
    scratch: &case_scratch::Scratch,
) -> Result<EngineImage, String> {
    let request = Transform {
        kind: TransformKind::Script,
        ownership: ownership.clone(),
        indivisible: true,
        rename: None,
        script: Some(Script {
            id: content_digest(tag.as_bytes()),
            file: format!("{root}/__migrate__.cc").into_bytes(),
            options: Vec::new(),
            steps: 1,
            bytes: 1,
            depth: 1,
        }),
    };
    let request_id = slip_model::formats::content_id(&request.to_bytes())
        .map_err(|e| format!("request content_id: {e}"))?;
    let mut shards: Vec<(Digest, Vec<u8>, String)> = Vec::with_capacity(observers.len());
    let mut counters: BTreeMap<String, u64> = BTreeMap::new();
    let mut t2_sites = BTreeSet::new();
    for obs in observers {
        let obs_c = obs.clone();
        let rule_c = rule.clone();
        let own_c = ownership.clone();
        let basis_c = basis.clone();
        let parts_c = parts.clone();
        let (mut shard, res) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                    let subject_path = |f: FileId| -> Vec<u8> {
                        unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                    };
                    let sites = Sites::new(unit, &own_c);
                    let files_fn = |f: FileId| -> Option<FileRef> { sites.file_ref(f) };
                    plan_unit(
                        unit,
                        &rule_c,
                        &own_c,
                        request_id,
                        &basis_c,
                        &parts_c,
                        &files_fn,
                        &subject_path,
                    )
                })
            })
            .map_err(|e| format!("spawn: {e}"))?
            .join()
            .map_err(|_| "engine thread panicked".to_owned())?
            .map_err(|e| format!("parse: {e}"))?;
        let plan = res.ok_or("no unit")??;
        for c in &plan.counters {
            *counters.entry(c.name.clone()).or_default() += c.value;
        }
        t2_sites.extend(slip_refactor::relocate::harness::t2_claim_sites([&plan.edits]));
        shard.consulted = Some(plan.consulted);
        shard.edits = Some(plan.edits);
        shard.pins = plan.pins;
        shard.counters = plan.counters;
        shards.push((obs.id, shard.to_bytes(), String::new()));
    }
    let table = MemShards { items: shards };
    let reduced = reduce(
        &request,
        request_id,
        content_digest(tag.as_bytes()),
        1,
        &table,
        &ReduceOptions::new(scratch.to_path_buf()),
    );
    let edit_set = reduced.map_err(|e| format!("reduce: {e}"))?.edits;
    let t2_contested = slip_refactor::relocate::harness::t2_contested(&edit_set, &t2_sites);
    if t2_contested > 0 {
        counters.insert("m4.rq.t2.contested".to_owned(), t2_contested);
    }
    let mut refusals = Vec::new();
    let mut refusal_subjects = Vec::new();
    let mut refusal_codes = Vec::new();
    let codes = slip_refactor::relocate::harness::spell_rejected_codes(&edit_set);
    let mut refusal_sessions = Vec::new();
    let sessions = slip_refactor::relocate::harness::requal_session_notes(&edit_set);
    for r in &edit_set.refusals {
        let at = r.file.map(|file| Place { file, lo: r.lo, hi: r.hi });
        refusal_sessions.push(
            at.and_then(|p| sessions.get(&p))
                .map(|c| c.iter().map(String::as_str).collect::<Vec<_>>().join(","))
                .unwrap_or_default(),
        );
        refusal_subjects.push(r.display.clone().unwrap_or_default());
        let place = r.file.map(|file| Place { file, lo: r.lo, hi: r.hi });
        refusal_codes.push(
            place
                .and_then(|p| codes.get(&p))
                .map(|c| c.iter().map(String::as_str).collect::<Vec<_>>().join(","))
                .unwrap_or_default(),
        );
        let path = r.file.map_or_else(String::new, |fi| {
            String::from_utf8_lossy(&edit_set.files[fi as usize].path).into_owned()
        });
        let why = if r.cause == Cause::SiteRefused { r.reason.name() } else { r.cause.name() };
        refusals.push(format!("{why} {path}+{}..{}", r.lo, r.hi));
    }
    let display: BTreeMap<Digest, &str> =
        edit_set.subjects.iter().map(|s| (s.id, s.display.as_str())).collect();
    let pins: BTreeSet<String> = edit_set
        .pins
        .iter()
        .flat_map(|e| &e.pins)
        .map(|k| display.get(k).map_or_else(|| format!("{k:?}"), |d| (*d).to_owned()))
        .collect();
    let pins = pins.into_iter().collect();
    let mut post = files.clone();
    if edit_set.state == SetState::Accepted {
        let edit_set_bytes = edit_set.to_bytes();
        let id = slip_model::formats::content_id(&edit_set_bytes)
            .map_err(|e| format!("edit_set content_id: {e}"))?;
        let mem = MemFiles { by_abs: files.clone() };
        let built =
            slip_apply::build(&edit_set, id, &mem).map_err(|e| format!("apply::build: {e:?}"))?;
        let blobs: BTreeMap<Digest, &[u8]> =
            built.blobs.iter().map(|(id, b)| (*id, b.as_slice())).collect();
        for f in &built.overlay.files {
            if let Some(&bytes) = blobs.get(&f.post.content) {
                post.insert(f.path.clone(), bytes.to_vec());
            }
        }
    }
    Ok(EngineImage {
        state: edit_set.state,
        post,
        refusals,
        refusal_subjects,
        refusal_codes,
        refusal_sessions,
        pins,
        counters,
    })
}
