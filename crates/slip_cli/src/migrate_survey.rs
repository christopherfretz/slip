//! `slip migrate survey` (`docs/design/09-namespace-migration.md` §3.1, §11.1,
//! `spec/migrate.md` §10, work package WP-192).
//!
//! Runs round 0 alone: parses the selected observers, extracts raw facts
//! (`1..=6`, `16..=28`, `32`, `33`) into content-addressed `FactBlob`s in shard section 40,
//! folds to `<store>/basis.0`, writes the WP-166 census record
//! `<store>/census.json`, and prints the 12-section survey report in text or
//! `--format json`.
//!
//! Because raw facts are pure functions of one translation unit and the rule
//! (never of the stay set or policy), a second `slip migrate survey` on the
//! same store with a changed `--policy` reuses round-0 shards when all inputs
//! and negative inputs are unchanged on disk.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use slip_exec::pool::{self, JobExtra, PoolError};
use slip_exec::process::ProcSampler;
use slip_exec::signals;
use slip_exec::store::{Access, Store};
use slip_model::hash::content_digest;
use slip_model::migrate::{FACT_EXTRACTOR_EPOCH, MigrateRule, Policy};
use slip_model::transform::{FileClass, Ownership};
use slip_model::{Digest, Observer, Phase, Plan, Shard, Status};
use slip_reduce::fold::{BlobStore, Derived, FileSource, FoldOptions, Wraps, fold};
use slip_reduce::survey::{SurveyCollector, SurveyHandle, build_report, collect_census};

use crate::args::{MigrateSurveyArgs, PlanSource, SurveyFormat};
use crate::commands::{self, Failure, Result};
use crate::status;
use crate::transform::store::StoreShards;

/// Entry point for `slip migrate survey`.
pub(crate) fn main(a: &MigrateSurveyArgs, out: &mut dyn Write, err: &mut dyn Write) -> Result<u8> {
    let from_str =
        a.from.to_str().ok_or_else(|| Failure::Usage("`--from` must be valid UTF-8".to_owned()))?;
    let to_str =
        a.to.to_str().ok_or_else(|| Failure::Usage("`--to` must be valid UTF-8".to_owned()))?;
    let rule = MigrateRule::parse(from_str, to_str)
        .map_err(|e| Failure::Usage(format!("migrate survey: {e}")))?;

    // Check `--policy` before opening the store or running any parse (`09` §3.1:
    // unknown entry exits 3 with `slip: policy: <trimmed-line>: unknown entry`).
    let policy = match &a.policy {
        None => Policy::empty(),
        Some(path) => {
            let text = fs::read_to_string(path)
                .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
            Policy::parse(&text).map_err(|e| Failure::Input(e.to_string()))?
        }
    };

    let ownership = commands::ownership(&a.owned, &a.readonly, &a.rebuilt)?
        .ok_or_else(|| Failure::Usage("`migrate survey` needs `--owned`".to_owned()))?;

    let relative_to: Option<Vec<u8>> = match &a.relative_to {
        None => None,
        Some(p) => {
            let real = slip_spelling::real_path(p)
                .map_err(|e| Failure::Input(format!("{}: {}", p.display(), e.detail())))?;
            Some(real.as_os_str().as_bytes().to_vec())
        }
    };

    let store = commands::open_store(&a.run.store, Access::Exclusive)?;
    signals::install(Box::new(pool::cleanup_on_signal(&store)));

    // Build or load the plan quietly (stdout is reserved for the survey report).
    let (plan, plan_id) = match &a.source {
        PlanSource::Db(dbs) => {
            let mut sink = std::io::sink();
            let (plan, id, _) = commands::build_and_publish(dbs, a.run.jobs, &store, &mut sink)?;
            (plan, id)
        }
        PlanSource::Plan(x) => commands::load_plan_for_kiln(&store, x)?,
    };

    let selected_indices = selected_indices(&plan, &a.run, err);
    let selected: Vec<Observer> =
        selected_indices.iter().map(|&i| plan.observers[i].clone()).collect();

    let files_bytes = ownership.to_bytes();
    let files_id =
        store.publish_blob(&files_bytes).map_err(|e| commands::store_failure(store.root(), &e))?;

    let tool = commands::tool();
    let meta = SurveyMeta {
        plan_id,
        files_id,
        from: MigrateRule::format_path(&rule.from),
        to: MigrateRule::format_path(&rule.to),
        tool_slip: tool.slip.clone(),
        tool_kiln: tool.kiln.clone(),
        fact_epoch: FACT_EXTRACTOR_EPOCH,
        tool_digest: running_tool_digest(),
    };

    let can_reuse = can_reuse_round0(&store, &plan_id, &selected, &rule, &meta);
    if !can_reuse {
        run_round0_map(&store, &plan_id, &selected, files_id, &meta, a, err)?;
    }

    let shards = StoreShards::new(&store, plan_id, &plan, 0, &selected_indices);

    // Collect WP-166 census record and write `<store>/census.json` even if
    // fold subsequently fails on observer errors.
    let census = collect_census(&shards, relative_to.as_deref())
        .map_err(|e| Failure::Input(format!("census: {e}")))?;
    let census_json = census
        .render_json(&plan_id, &tool.slip, &tool.kiln)
        .map_err(|e| Failure::Input(format!("census json: {e}")))?;
    write_store_file_atomic(&store, "census.json", census_json.as_bytes())?;

    // Fold raw facts (`1..=6`, `16..=28`, `32`, `33`) into `basis.0`.
    let handle = SurveyHandle::new();
    let mut fold_opts =
        FoldOptions::new(rule.clone(), ownership.clone(), Wraps::Unwired, Derived::Unwired);
    fold_opts.unlisted_readonly = a.unlisted_readonly;
    fold_opts.policy = policy;
    fold_opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));

    let blob_store = StoreFactBlobs(&store);
    let file_source = DiskFileSource;
    let fold_out = fold(&shards, &blob_store, &file_source, &mut fold_opts)
        .map_err(|e| Failure::Input(e.to_string()))?;

    // Publish all basis part blobs and write `<store>/basis.0` atomically.
    for (id, bytes) in &fold_out.parts_bytes {
        if !store.blob_path(id).is_file() {
            let stored =
                store.publish_blob(bytes).map_err(|e| commands::store_failure(store.root(), &e))?;
            debug_assert_eq!(stored, *id);
        }
    }
    let basis_bytes = fold_out.basis.to_bytes();
    write_store_file_atomic(&store, "basis.0", &basis_bytes)?;

    let snap = handle.take().unwrap_or_default();
    let mut read_owned_files = snap.read_owned_files().clone();
    for path in census.observer_file_counts.keys() {
        read_owned_files.insert(path.clone());
    }
    let unread_owned_files = find_unread_owned_files(&ownership, &read_owned_files);

    let report =
        build_report(&fold_out, &snap, census, &unread_owned_files, relative_to.as_deref());

    match a.format {
        SurveyFormat::Text => {
            let text = report.render_text();
            let _ = out.write_all(text.as_bytes());
        }
        SurveyFormat::Json => {
            let json = report.render_json().map_err(|e| Failure::Input(format!("json: {e}")))?;
            let _ = out.write_all(json.as_bytes());
        }
    }
    Ok(status::OK)
}

/// Runs the round-0 map pool for `slip migrate survey` and writes `survey.meta`
/// when all observers finish `ok`.
fn run_round0_map(
    store: &Store,
    plan_id: &Digest,
    selected: &[Observer],
    files_id: Digest,
    meta: &SurveyMeta,
    a: &MigrateSurveyArgs,
    err: &mut dyn Write,
) -> Result<()> {
    let tokens = commands::token_pool(a.run.jobs);
    let options = commands::pool_options(&a.run, tokens.jobs(), err);
    let mut worker = commands::worker_command(&a.run)?;
    worker.args.push("--survey-from".into());
    worker.args.push(meta.from.clone().into());
    worker.args.push("--survey-to".into());
    worker.args.push(meta.to.clone().into());
    let extra = JobExtra { transform: None, post: None, files: Some(files_id) };
    let run = pool::run_with(
        store,
        plan_id,
        selected,
        Phase::Map,
        0,
        &extra,
        &worker,
        &options,
        &tokens,
        &ProcSampler,
    );
    let summary = match run {
        Ok(summary) => summary,
        Err(PoolError::Cancelled) => return Err(Failure::Interrupted),
        Err(PoolError::Store(e)) => return Err(commands::store_failure(store.root(), &e)),
        Err(PoolError::Io(e)) => return Err(Failure::Input(format!("migrate survey: {e}"))),
        Err(PoolError::Refused(what)) => {
            return Err(Failure::Input(format!("migrate survey: worker refused job: {what}")));
        }
    };
    if commands::report_not_ok(&summary, selected, err) {
        write_survey_meta(store, meta)?;
    }
    Ok(())
}

/// Selected observer indices of `plan.observers`, ascending.
fn selected_indices(plan: &Plan, run: &crate::args::RunArgs, err: &mut dyn Write) -> Vec<usize> {
    let limit = run.limit.map_or(usize::MAX, |n| usize::try_from(n).unwrap_or(usize::MAX));
    let indices: Vec<usize> = plan
        .observers
        .iter()
        .enumerate()
        .filter(|(_, o)| {
            run.only.is_empty() || run.only.iter().any(|s| commands::contains(&o.main.path, s))
        })
        .take(limit)
        .map(|(i, _)| i)
        .collect();
    if indices.is_empty() && !plan.observers.is_empty() {
        let _ = writeln!(
            err,
            "slip: warning: the selection keeps none of the plan's {} observer(s); the phase \
             runs over nothing",
            plan.observers.len()
        );
    }
    indices
}

// ---------------------------------------------------------------------------
// Round-0 shard reuse across policy-only changes

/// The content digest of the running `slip` executable (design 254r §4, class D): the
/// durable cache key of round 0's `FactBlob`s. A `FactBlob` depends on nearly the whole
/// binary (Kiln, `slip_kiln`, `slip_digest`, `slip_model`, `slip_refactor`), so the key is
/// the binary, not a source list. `None` when the binary cannot be read (replaced or
/// deleted while running): then nothing is reused.
fn running_tool_digest() -> Option<Digest> {
    let exe = std::env::current_exe().ok()?;
    let bytes = fs::read(exe).ok()?;
    Some(content_digest(&bytes))
}

/// The record of a round-0 map in `<store>/survey.<plan>.meta`. `tool_digest` is the
/// cache key (§4 of design 254r); `slip=`, `kiln=` and `fact_epoch=` stay for the reader
/// of the file, and every field is required to reuse.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SurveyMeta {
    plan_id: Digest,
    files_id: Digest,
    from: String,
    to: String,
    tool_slip: String,
    tool_kiln: String,
    fact_epoch: u32,
    /// [`running_tool_digest`]; written only when known, and a meta without it never
    /// matches (no reuse).
    tool_digest: Option<Digest>,
}

impl SurveyMeta {
    fn encode(&self) -> String {
        let mut text = format!(
            "plan={}\nfiles={}\nfrom={}\nto={}\nslip={}\nkiln={}\nfact_epoch={}\n",
            self.plan_id,
            self.files_id,
            self.from,
            self.to,
            self.tool_slip,
            self.tool_kiln,
            self.fact_epoch
        );
        if let Some(d) = &self.tool_digest {
            use std::fmt::Write as _;
            let _ = writeln!(text, "tool_digest={d}");
        }
        text
    }

    fn decode(text: &str) -> Option<Self> {
        let mut map: BTreeMap<&str, &str> = BTreeMap::new();
        for line in text.lines() {
            let (k, v) = line.split_once('=')?;
            map.insert(k, v);
        }
        Some(SurveyMeta {
            plan_id: Digest::from_hex(map.get("plan")?)?,
            files_id: Digest::from_hex(map.get("files")?)?,
            from: (*map.get("from")?).to_owned(),
            to: (*map.get("to")?).to_owned(),
            tool_slip: (*map.get("slip")?).to_owned(),
            tool_kiln: (*map.get("kiln")?).to_owned(),
            fact_epoch: map.get("fact_epoch")?.parse::<u32>().ok()?,
            tool_digest: match map.get("tool_digest") {
                Some(hex) => Some(Digest::from_hex(hex)?),
                None => None,
            },
        })
    }

    fn file_name(plan_id: &Digest) -> String {
        format!("survey.{plan_id}.meta")
    }
}

fn write_survey_meta(store: &Store, meta: &SurveyMeta) -> Result<()> {
    let name = SurveyMeta::file_name(&meta.plan_id);
    write_store_file_atomic(store, &name, meta.encode().as_bytes())
}

fn can_reuse_round0(
    store: &Store,
    plan_id: &Digest,
    selected: &[Observer],
    rule: &MigrateRule,
    expected: &SurveyMeta,
) -> bool {
    // Design 254r §4: no binary digest, no reuse (and a recorded meta without one never
    // equals an expected meta with one).
    if expected.tool_digest.is_none() {
        return false;
    }
    let meta_path = store.root().join(SurveyMeta::file_name(plan_id));
    let Ok(meta_text) = fs::read_to_string(&meta_path) else {
        return false;
    };
    let Some(recorded) = SurveyMeta::decode(&meta_text) else {
        return false;
    };
    if recorded != *expected {
        return false;
    }

    // Cache file checks across observers so shared headers are hashed once.
    let mut input_ok: HashMap<(Vec<u8>, u64, Digest), bool> = HashMap::new();
    let mut neg_checked: HashMap<Vec<u8>, bool> = HashMap::new();
    let mut blob_ok: HashSet<Digest> = HashSet::new();

    for obs in selected {
        let Ok(Some(bytes)) = store.read_shard(plan_id, Phase::Map, 0, &obs.id) else {
            return false;
        };
        let Ok(shard) = Shard::from_bytes(&bytes) else {
            return false;
        };
        if shard.outcome.status != Status::Ok || shard.outcome.errors > 0 {
            return false;
        }
        let Some(facts) = &shard.facts else {
            return false;
        };
        if facts.rule != *rule {
            return false;
        }
        if shard.digests.is_none() {
            return false;
        }
        for blob_id in &facts.blobs {
            if !blob_ok.contains(blob_id) {
                if !store.blob_path(blob_id).is_file() {
                    return false;
                }
                blob_ok.insert(*blob_id);
            }
        }
        let Some(inputs) = &shard.inputs else {
            return false;
        };
        for inp in inputs {
            let key = (inp.path.clone(), inp.size, inp.content);
            let current = *input_ok.entry(key).or_insert_with(|| {
                let p = Path::new(OsStr::from_bytes(&inp.path));
                let Ok(meta) = fs::metadata(p) else {
                    return false;
                };
                if meta.len() != inp.size {
                    return false;
                }
                let Ok(data) = fs::read(p) else {
                    return false;
                };
                content_digest(&data) == inp.content
            });
            if !current {
                return false;
            }
        }
        if let Some(negatives) = &shard.negatives {
            for neg in negatives {
                let still_absent = *neg_checked
                    .entry(neg.clone())
                    .or_insert_with(|| !crate::negatives::exists(neg));
                if !still_absent {
                    return false;
                }
            }
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Atomic store file writer

fn write_store_file_atomic(store: &Store, name: &str, bytes: &[u8]) -> Result<()> {
    let tmp_dir = store.root().join("tmp");
    if !tmp_dir.exists() {
        fs::create_dir_all(&tmp_dir)
            .map_err(|e| Failure::Input(format!("{}: {e}", tmp_dir.display())))?;
    }
    let tmp_path = tmp_dir.join(format!("{}.{name}", std::process::id()));
    let final_path = store.root().join(name);
    fs::write(&tmp_path, bytes)
        .map_err(|e| Failure::Input(format!("{}: {e}", tmp_path.display())))?;
    if let Err(e) = fs::rename(&tmp_path, &final_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(Failure::Input(format!("{}: {e}", final_path.display())));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Store adapters for `slip_reduce::fold::fold`

struct StoreFactBlobs<'a>(&'a Store);

impl BlobStore for StoreFactBlobs<'_> {
    fn get(&self, id: &Digest) -> std::result::Result<Option<Vec<u8>>, String> {
        self.0.read_blob(id).map_err(|e| e.to_string())
    }
}

struct DiskFileSource;

impl FileSource for DiskFileSource {
    fn read_file(&self, path: &[u8]) -> std::result::Result<Option<Vec<u8>>, String> {
        let p = Path::new(OsStr::from_bytes(path));
        match fs::read(p) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
}

// ---------------------------------------------------------------------------
// Unread owned C/C++ files on disk (`09` §11.1 section 7)

fn is_cpp_source_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext,
        "c" | "cc"
            | "cpp"
            | "cxx"
            | "c++"
            | "cp"
            | "C"
            | "h"
            | "hh"
            | "hpp"
            | "hxx"
            | "h++"
            | "H"
            | "inc"
            | "inl"
            | "ipp"
            | "tpp"
            | "txx"
            | "ixx"
            | "cppm"
            | "ccm"
    )
}

fn find_unread_owned_files(ownership: &Ownership, read_owned: &BTreeSet<Vec<u8>>) -> Vec<Vec<u8>> {
    let mut found: BTreeSet<Vec<u8>> = BTreeSet::new();
    for entry in &ownership.owned {
        let path = PathBuf::from(OsStr::from_bytes(entry));
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_file() {
            if ownership.class(entry) == FileClass::Owned && !read_owned.contains(entry) {
                found.insert(entry.clone());
            }
        } else if meta.is_dir() {
            walk_owned_dir(&path, ownership, read_owned, &mut found);
        }
    }
    found.into_iter().collect()
}

fn walk_owned_dir(
    dir: &Path,
    ownership: &Ownership,
    read_owned: &BTreeSet<Vec<u8>>,
    out: &mut BTreeSet<Vec<u8>>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            walk_owned_dir(&path, ownership, read_owned, out);
        } else if meta.is_file() && is_cpp_source_extension(&path) {
            let bytes = path.as_os_str().as_bytes();
            if ownership.class(bytes) == FileClass::Owned && !read_owned.contains(bytes) {
                out.insert(bytes.to_vec());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(tool_digest: Option<Digest>) -> SurveyMeta {
        SurveyMeta {
            plan_id: content_digest(b"plan"),
            files_id: content_digest(b"files"),
            from: "legacy".to_owned(),
            to: "modern".to_owned(),
            tool_slip: "0.0.0".to_owned(),
            tool_kiln: "kiln".to_owned(),
            fact_epoch: FACT_EXTRACTOR_EPOCH,
            tool_digest,
        }
    }

    /// Design 254r §7.4: `SurveyMeta` round-trips `tool_digest`, writes the line, and a
    /// meta without it decodes to `None`, which never equals a meta with one.
    #[test]
    fn survey_meta_round_trips_tool_digest() {
        let m = meta(Some(content_digest(b"slip binary")));
        let text = m.encode();
        assert!(text.contains(&format!("tool_digest={}\n", content_digest(b"slip binary"))));
        assert_eq!(SurveyMeta::decode(&text), Some(m.clone()));
        let without = meta(None);
        assert!(!without.encode().contains("tool_digest"));
        assert_eq!(SurveyMeta::decode(&without.encode()), Some(without.clone()));
        assert_ne!(without, m);
        // A malformed digest is no meta (no reuse).
        assert_eq!(SurveyMeta::decode(&format!("{}tool_digest=zz\n", without.encode())), None);
    }

    /// Design 254r §4: the running binary has a digest here, and it is stable.
    #[test]
    fn running_tool_digest_is_the_binary() {
        let d = running_tool_digest().expect("the test binary is readable");
        let exe = fs::read(std::env::current_exe().unwrap()).unwrap();
        assert_eq!(d, content_digest(&exe));
    }

    /// Design 254r §4 (unreadable binary): an expected meta without a digest reuses
    /// nothing, even against an identical recorded meta.
    #[test]
    fn survey_reuse_needs_a_tool_digest() {
        let root = std::env::var_os("SLIP_TEST_ROOT").map_or_else(
            || PathBuf::from(env!("CARGO_TARGET_DIR")).join("test-root"),
            PathBuf::from,
        );
        let dir = root.join(format!("wp254-survey-meta-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let store = Store::open(&dir, Access::Exclusive).unwrap();
        let m = meta(None);
        write_survey_meta(&store, &m).unwrap();
        let rule = MigrateRule::parse("legacy", "modern").unwrap();
        assert!(!can_reuse_round0(&store, &m.plan_id, &[], &rule, &m));
        // Control: with a digest on both sides and no observers, the meta alone decides.
        let m = meta(Some(content_digest(b"slip binary")));
        write_survey_meta(&store, &m).unwrap();
        assert!(can_reuse_round0(&store, &m.plan_id, &[], &rule, &m));
        drop(store);
        fs::remove_dir_all(&dir).unwrap();
    }
}
