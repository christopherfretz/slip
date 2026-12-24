//! Tests before and after for a registry target with `tests`
//! (`spec/harness.md` §6.6.3, the generalisation of `corpus support-tests`,
//! WP-364).
//!
//! One baseline copy and build, one migrated copy and build, each building
//! the target's test binaries one after another (`make -k T1`, then `T2`, …,
//! so links never overlap, and with no `-j`: make takes its jobs from the
//! caller's jobserver), each binary run with a JSON report (the baseline
//! twice, for flakes) and compared per test id. One configure gives the
//! closures of every binary; their union, less the registry's `excluded`
//! units, is the migration's filtered compilation database. The baseline's
//! closures and reports are cached under a key of the corpus, its configure,
//! the tools and the test list, and reused by the next run with that key.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Instant;

use slip_exec::jobserver::Pool;
use slip_model::hash::content_digest;
use slip_model::json::{self, Value};

use crate::corpus::build_env::Jobserver;
use crate::corpus::closure::{self, TargetInfo, read_json};
use crate::corpus::frozen::MigratedSide;
use crate::corpus::migrate::{self, Database, Env, Failure, Record, TargetRecord};
use crate::corpus::support_tests::{
    self, Built, Change, Comparison, Difference, Lines, MigratedUnit, Reaper, Run, Side,
    TestOutcome, TestRun, Tools, baseline_clean, baseline_only, built_json, compare, migrate_units,
    obj, secs, u64_val,
};
use crate::corpus::targets::{self, Item, RunOptions, Target};
use crate::corpus::{self, Corpus, Layout, rows};
use crate::slip_run;

/// The first line of a baseline cache key: bump it when what a baseline
/// records, or how it is built or run, changes.
pub const CACHE_VERSION: &str = "slip-baseline-cache 3";

/// The outcomes of a unit that verify accepted or that the migration did not
/// edit: a test difference in a binary made only of such units (and of
/// units the migration did not select) is `wrong` (design §2, class T1).
pub const ACCEPTED: [&str; 3] = ["verified", "verified_by_outcome", "unchanged"];

/// One test binary's link closure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinClosure {
    pub name: String,
    /// The codemodel targets of the closure, sorted.
    pub targets: Vec<String>,
    /// Every unit they compile, relative to the corpus's `src/`.
    pub units: BTreeSet<String>,
    /// The binary, relative to the build directory.
    pub binary: String,
}

/// The closures of `tests`, in their order, from `model`, the codemodel of
/// `build` (sources relative to `source_dir`, units to `src`).
pub fn closures(
    model: &BTreeMap<String, TargetInfo>,
    build: &Path,
    source_dir: &Path,
    src: &Path,
    tests: &[String],
) -> Result<Vec<BinClosure>, String> {
    tests
        .iter()
        .map(|test| {
            let cl = closure::closure_of(model, build, source_dir, src, test)?;
            let binary = cl
                .binary
                .strip_prefix(build)
                .map_err(|_| format!("`{test}`'s binary is outside the build tree"))?
                .to_str()
                .ok_or_else(|| format!("`{test}`'s binary is not UTF-8"))?
                .to_owned();
            Ok(BinClosure { name: test.clone(), targets: cl.targets, units: cl.units, binary })
        })
        .collect()
}

/// One extra `CMake` closure target (built, not run as a test binary).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtraClosure {
    pub name: String,
    /// The codemodel targets of the closure, sorted.
    pub targets: Vec<String>,
    /// Every unit they compile, relative to the corpus's `src/`.
    pub units: BTreeSet<String>,
}

/// The closures of `extras`, in their order, from `model`.
pub fn extra_closures(
    model: &BTreeMap<String, TargetInfo>,
    source_dir: &Path,
    src: &Path,
    extras: &[String],
) -> Result<Vec<ExtraClosure>, String> {
    extras
        .iter()
        .map(|name| {
            let cl = closure::target_closure(model, source_dir, src, name)?;
            Ok(ExtraClosure { name: name.clone(), targets: cl.targets, units: cl.units })
        })
        .collect()
}

/// The baseline of one extra closure target: its closure and build record.
#[derive(Debug, Clone, PartialEq)]
pub struct BaselineExtra {
    pub closure: ExtraClosure,
    pub record: Value,
}

/// The baseline of one binary: its closure, its two runs' outcomes and what
/// the result file records of its build and runs.
#[derive(Debug, Clone, PartialEq)]
pub struct BaselineBin {
    pub closure: BinClosure,
    pub first: BTreeMap<String, TestOutcome>,
    pub second: BTreeMap<String, TestOutcome>,
    pub record: Value,
}

// ---------------------------------------------------------------------------
// The baseline cache

/// A baseline cache key: its text, compared whole on reuse, and the
/// directory it names (`<digest of the rest>-<digest of the tests>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheKey {
    pub text: String,
    pub dir: String,
}

/// The key of a baseline of `tests` on `corpus`: the corpus's configure
/// stamp (its commit and every cmake argument), the Kiln pin, the `tools`
/// (name and identity), the C++ compiler's version and search path, and the
/// tests.
pub fn cache_key(
    corpus: &str,
    stamp: &str,
    kiln_pin: &str,
    tools: &[(&str, String)],
    compiler: &str,
    tests: &[String],
) -> CacheKey {
    cache_key_with_closure_targets(corpus, stamp, kiln_pin, tools, compiler, tests, &[])
}

/// Like [`cache_key`], also keying on any extra `closure_targets`. When
/// `closure_targets` is empty the result is byte-for-byte identical to
/// [`cache_key`].
pub fn cache_key_with_closure_targets(
    corpus: &str,
    stamp: &str,
    kiln_pin: &str,
    tools: &[(&str, String)],
    compiler: &str,
    tests: &[String],
    closure_targets: &[String],
) -> CacheKey {
    let mut rest = format!("{CACHE_VERSION}\ncorpus {corpus}\nkiln {kiln_pin}\n");
    for line in stamp.lines() {
        let _ = writeln!(rest, "stamp {line}");
    }
    for (name, identity) in tools {
        let _ = writeln!(rest, "tool {name} {identity}");
    }
    for line in compiler.lines() {
        let _ = writeln!(rest, "compiler {line}");
    }
    let mut tests_text = tests.iter().fold(String::new(), |mut s, t| {
        let _ = writeln!(s, "tests {t}");
        s
    });
    for ct in closure_targets {
        let _ = writeln!(tests_text, "closure_target {ct}");
    }
    let short = |s: &str| content_digest(s.as_bytes()).to_string()[..16].to_owned();
    CacheKey { dir: format!("{}-{}", short(&rest), short(&tests_text)), text: rest + &tests_text }
}

/// A tool's identity: its real path and the digest of its bytes.
pub fn tool_identity(path: &Path) -> Result<String, String> {
    let real = fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let bytes = fs::read(&real).map_err(|e| format!("cannot read {}: {e}", real.display()))?;
    Ok(format!("{} {}", real.display(), content_digest(&bytes)))
}

/// The C++ compiler's `--version` and its `#include <...>` search list
/// (`-E -v`), run from `/` with only `PATH`, so nothing of the run's own
/// directories enters the key.
fn compiler_identity(cxx: &Path, path: &std::ffi::OsStr) -> String {
    let run = |args: &[&str]| {
        Command::new(cxx)
            .args(args)
            .env_clear()
            .env("PATH", path)
            .current_dir("/")
            .stdin(Stdio::null())
            .output()
    };
    let mut s = String::new();
    match run(&["--version"]) {
        Ok(o) => s.push_str(&String::from_utf8_lossy(&o.stdout)),
        Err(e) => {
            let _ = writeln!(s, "--version: {e}");
        }
    }
    if let Ok(o) = run(&["-E", "-v", "-x", "c++", "/dev/null"]) {
        let err = String::from_utf8_lossy(&o.stderr);
        let mut inside = false;
        for line in err.lines() {
            if line.starts_with("#include <...> search starts here:") {
                inside = true;
            } else if line.starts_with("End of search list.") {
                inside = false;
            } else if inside {
                let _ = writeln!(s, "search {}", line.trim());
            }
        }
    }
    s
}

fn outcomes_json(tests: &BTreeMap<String, TestOutcome>) -> Value {
    Value::Object(tests.iter().map(|(k, v)| (k.clone(), Value::Str(v.name().to_owned()))).collect())
}

fn outcomes_of(v: Option<&Value>) -> Result<BTreeMap<String, TestOutcome>, String> {
    let Some(Value::Object(fields)) = v else { return Err("no outcomes".to_owned()) };
    fields
        .iter()
        .map(|(k, v)| {
            let name = v.as_str().unwrap_or_default();
            TestOutcome::from_name(name)
                .map(|o| (k.clone(), o))
                .ok_or_else(|| format!("{k}: unknown outcome `{name}`"))
        })
        .collect()
}

fn strings(v: &[String]) -> Value {
    Value::Array(v.iter().cloned().map(Value::Str).collect())
}

/// The cache's document of `bins`.
pub fn baseline_json(bins: &[BaselineBin]) -> Value {
    Value::Array(
        bins.iter()
            .map(|b| {
                obj(vec![
                    ("name", Value::Str(b.closure.name.clone())),
                    ("targets", strings(&b.closure.targets)),
                    (
                        "units",
                        Value::Array(b.closure.units.iter().cloned().map(Value::Str).collect()),
                    ),
                    ("binary", Value::Str(b.closure.binary.clone())),
                    ("record", b.record.clone()),
                    ("first", outcomes_json(&b.first)),
                    ("second", outcomes_json(&b.second)),
                ])
            })
            .collect(),
    )
}

/// Reads [`baseline_json`]'s document back; its binaries must be `tests`,
/// in order.
pub fn baseline_from_json(doc: &Value, tests: &[String]) -> Result<Vec<BaselineBin>, String> {
    let bins = doc.as_array().ok_or("not an array")?;
    let names: Vec<&str> =
        bins.iter().map(|b| b.get("name").and_then(Value::as_str).unwrap_or_default()).collect();
    if names != tests.iter().map(String::as_str).collect::<Vec<_>>() {
        return Err(format!("its binaries are {names:?}, not {tests:?}"));
    }
    bins.iter()
        .map(|b| {
            let list = |k: &str| -> Result<Vec<String>, String> {
                b.get(k)
                    .and_then(Value::as_array)
                    .ok_or_else(|| format!("no `{k}`"))?
                    .iter()
                    .map(|v| v.as_str().map(str::to_owned).ok_or_else(|| format!("`{k}`")))
                    .collect()
            };
            let closure = BinClosure {
                name: b.get("name").and_then(Value::as_str).unwrap_or_default().to_owned(),
                targets: list("targets")?,
                units: list("units")?.into_iter().collect(),
                binary: b.get("binary").and_then(Value::as_str).ok_or("no `binary`")?.to_owned(),
            };
            let (first, second) = (outcomes_of(b.get("first"))?, outcomes_of(b.get("second"))?);
            if first.is_empty() || second.is_empty() {
                return Err(format!("`{}` has a run without tests", closure.name));
            }
            let record = b.get("record").cloned().ok_or("no `record`")?;
            Ok(BaselineBin { closure, first, second, record })
        })
        .collect()
}

/// The cache's document of extra closure targets.
fn extras_json(extras: &[BaselineExtra]) -> Value {
    Value::Array(
        extras
            .iter()
            .map(|e| {
                obj(vec![
                    ("name", Value::Str(e.closure.name.clone())),
                    ("targets", strings(&e.closure.targets)),
                    (
                        "units",
                        Value::Array(e.closure.units.iter().cloned().map(Value::Str).collect()),
                    ),
                    ("record", e.record.clone()),
                ])
            })
            .collect(),
    )
}

/// Reads [`extras_json`]'s document back; its targets must be `names`, in order.
fn extras_from_json(doc: &Value, expected: &[String]) -> Result<Vec<BaselineExtra>, String> {
    let items = doc.as_array().ok_or("not an array")?;
    let names: Vec<&str> =
        items.iter().map(|b| b.get("name").and_then(Value::as_str).unwrap_or_default()).collect();
    if names != expected.iter().map(String::as_str).collect::<Vec<_>>() {
        return Err(format!("its closure_targets are {names:?}, not {expected:?}"));
    }
    items
        .iter()
        .map(|b| {
            let list = |k: &str| -> Result<Vec<String>, String> {
                b.get(k)
                    .and_then(Value::as_array)
                    .ok_or_else(|| format!("no `{k}`"))?
                    .iter()
                    .map(|v| v.as_str().map(str::to_owned).ok_or_else(|| format!("`{k}`")))
                    .collect()
            };
            let closure = ExtraClosure {
                name: b.get("name").and_then(Value::as_str).unwrap_or_default().to_owned(),
                targets: list("targets")?,
                units: list("units")?.into_iter().collect(),
            };
            let record = b.get("record").cloned().ok_or("no `record`")?;
            Ok(BaselineExtra { closure, record })
        })
        .collect()
}

/// The cached baseline of `key` under `root`, if its key is `key`'s, whole,
/// and it reads back as a baseline of `tests`.
pub fn cache_lookup(
    root: &Path,
    key: &CacheKey,
    tests: &[String],
) -> Result<Option<Vec<BaselineBin>>, String> {
    cache_lookup_with_extras(root, key, tests, &[]).map(|o| o.map(|(bins, _)| bins))
}

/// A cached baseline: its test binaries and any extra closure targets.
pub type CachedBaseline = (Vec<BaselineBin>, Vec<BaselineExtra>);

/// Like [`cache_lookup`], also reading cached `closure_targets.json` when
/// `extra_targets` is non-empty.
pub fn cache_lookup_with_extras(
    root: &Path,
    key: &CacheKey,
    tests: &[String],
    extra_targets: &[String],
) -> Result<Option<CachedBaseline>, String> {
    let dir = root.join(&key.dir);
    let Ok(text) = fs::read_to_string(dir.join("key.txt")) else { return Ok(None) };
    if text != key.text {
        return Ok(None);
    }
    let doc = read_json(&dir.join("baseline.json"))?;
    let bins = baseline_from_json(&doc, tests).map_err(|e| format!("{}: {e}", dir.display()))?;
    let extras = if extra_targets.is_empty() {
        Vec::new()
    } else {
        let edoc = read_json(&dir.join("closure_targets.json"))?;
        extras_from_json(&edoc, extra_targets).map_err(|e| format!("{}: {e}", dir.display()))?
    };
    Ok(Some((bins, extras)))
}

/// Writes the baseline `bins` under `root` as `key`'s entry, read-only, and
/// removes the entries of the same tests under another key (stale).
pub fn cache_store(root: &Path, key: &CacheKey, bins: &[BaselineBin]) -> Result<PathBuf, String> {
    cache_store_with_extras(root, key, bins, &[])
}

/// Like [`cache_store`], also writing `closure_targets.json` when `extras` is
/// non-empty.
pub fn cache_store_with_extras(
    root: &Path,
    key: &CacheKey,
    bins: &[BaselineBin],
    extras: &[BaselineExtra],
) -> Result<PathBuf, String> {
    fs::create_dir_all(root).map_err(|e| format!("cannot create {}: {e}", root.display()))?;
    let dir = root.join(&key.dir);
    let partial = root.join(format!("{}.partial", key.dir));
    for d in [&partial, &dir] {
        if d.exists() {
            slip_run::remove_tree(root, d)?;
        }
    }
    fs::create_dir_all(&partial)
        .map_err(|e| format!("cannot create {}: {e}", partial.display()))?;
    let text = json::write_pretty(&baseline_json(bins))
        .map_err(|e| format!("cannot serialize the baseline: {e}"))?;
    let mut files: Vec<(&str, Vec<u8>)> =
        vec![("key.txt", key.text.as_bytes().to_vec()), ("baseline.json", text.into_bytes())];
    if !extras.is_empty() {
        let etext = json::write_pretty(&extras_json(extras))
            .map_err(|e| format!("cannot serialize closure_targets baseline: {e}"))?;
        files.push(("closure_targets.json", etext.into_bytes()));
    }
    for (name, bytes) in files {
        let path = partial.join(name);
        fs::write(&path, &bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        let mut perm = fs::metadata(&path).map_err(|e| e.to_string())?.permissions();
        perm.set_readonly(true);
        fs::set_permissions(&path, perm).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    fs::rename(&partial, &dir).map_err(|e| format!("cannot rename {}: {e}", partial.display()))?;
    let tests_part = key.dir.split_once('-').map_or("", |(_, t)| t);
    for entry in fs::read_dir(root).map_err(|e| format!("cannot read {}: {e}", root.display()))? {
        let name = entry.map_err(|e| e.to_string())?.file_name();
        let name = name.to_string_lossy();
        if name != key.dir && name.split_once('-').is_some_and(|(_, t)| t == tests_part) {
            slip_run::remove_tree(root, &root.join(name.as_ref()))?;
        }
    }
    Ok(dir)
}

// ---------------------------------------------------------------------------
// The comparison of one binary

/// One binary's comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinaryResult {
    pub name: String,
    /// `same`, `declared` (every difference is an `expected_diff`),
    /// `differ`, `wrong`, `no_report` (built, but wrote no report) or
    /// `build_failed`.
    pub status: &'static str,
    pub identical: Vec<String>,
    pub differ: Vec<Difference>,
    pub declared: Vec<Difference>,
    pub wrong: Vec<Difference>,
    pub flakes: Vec<String>,
    /// The binary's units that verify did not accept: a difference in a
    /// binary with none is `wrong`.
    pub unaccepted: Vec<String>,
}

/// Classifies `name`'s tests: `first` and `second` are the baseline's runs,
/// `migrated` the migrated run's report (`None`: no report), `built` whether
/// the migrated binary built. A difference is `declared` when its test id
/// (`<binary>:<Suite.Name>`) is in `expected`; else `wrong` when the binary
/// built, ran and none of its units is `unaccepted`; else it differs. A
/// failed build makes every test a plain difference.
pub fn classify(
    name: &str,
    first: &BTreeMap<String, TestOutcome>,
    second: &BTreeMap<String, TestOutcome>,
    migrated: Option<&BTreeMap<String, TestOutcome>>,
    built: bool,
    expected: &BTreeSet<String>,
    unaccepted: Vec<String>,
) -> BinaryResult {
    let empty = BTreeMap::new();
    let c: Comparison = compare(first, second, migrated.unwrap_or(&empty));
    let (mut differ, mut declared, mut wrong) = (Vec::new(), Vec::new(), Vec::new());
    for d in c.differ {
        if !built {
            differ.push(d);
        } else if expected.contains(&format!("{name}:{}", d.test)) {
            declared.push(d);
        } else if unaccepted.is_empty() {
            wrong.push(d);
        } else {
            differ.push(d);
        }
    }
    let status = if !built {
        "build_failed"
    } else if !wrong.is_empty() {
        "wrong"
    } else if migrated.is_none() {
        "no_report"
    } else if !differ.is_empty() {
        "differ"
    } else if !declared.is_empty() {
        "declared"
    } else {
        "same"
    };
    BinaryResult {
        name: name.to_owned(),
        status,
        identical: c.identical,
        differ,
        declared,
        wrong,
        flakes: c.flakes,
        unaccepted,
    }
}

/// The units of `units` verify did not accept, by the migration's outcome
/// of each; a unit the migration did not select (excluded, or without a
/// database entry) is no excuse for a difference, and is not listed.
pub fn unaccepted(units: &BTreeSet<String>, outcomes: &BTreeMap<&str, &str>) -> Vec<String> {
    units
        .iter()
        .filter(|u| outcomes.get(u.as_str()).is_some_and(|o| !ACCEPTED.contains(o)))
        .cloned()
        .collect()
}

fn outcomes_by_main(units: &[MigratedUnit]) -> BTreeMap<&str, &str> {
    let mut outcomes = BTreeMap::new();
    let unverified = migrate::UnitOutcome::Unverified.name();
    for u in units {
        let outcome = outcomes.entry(u.main.as_str()).or_insert(u.outcome.as_str());
        // A second compile command for the file may verify even though this
        // observer saw residue. The test closure tracks sources, not commands.
        if *outcome != unverified {
            *outcome = &u.outcome;
        }
    }
    outcomes
}

/// The status of a run of a target's tests: `baseline_failed`,
/// `not_migrated` (nothing compared), `wrong`, `readonly_edited` (the
/// migration changed a read-only file), `differ`, `declared` or `same`.
pub fn tests_status(
    baseline_clean: bool,
    migrated_anything: bool,
    bins: &[BinaryResult],
    readonly_edited: bool,
) -> &'static str {
    if !baseline_clean {
        "baseline_failed"
    } else if !migrated_anything {
        "not_migrated"
    } else if bins.iter().any(|b| !b.wrong.is_empty()) {
        "wrong"
    } else if readonly_edited {
        "readonly_edited"
    } else if bins.iter().any(|b| !matches!(b.status, "same" | "declared")) || bins.is_empty() {
        "differ"
    } else if bins.iter().any(|b| b.status == "declared") {
        "declared"
    } else {
        "same"
    }
}

/// Whether a run with status `status` passes: its tests are the baseline's,
/// or differ only where the registry declares it.
pub fn status_passes(status: &str) -> bool {
    matches!(status, "same" | "declared")
}

// ---------------------------------------------------------------------------
// Ownership checks

/// The corpus-relative paths (`src/...`) under the `readonly` entries whose
/// longest covering entry of `owned`, `readonly` and `rebuilt` is read-only
/// (`spec/edits.md` §2.1), whose bytes (or link target) in the copy at
/// `side` differ from the corpus's at `pristine`, or that one of them lacks.
/// Entries outside `src/` are not copied and not checked.
pub fn readonly_changes(
    pristine: &Path,
    side: &Path,
    owned: &[String],
    readonly: &[String],
    rebuilt: &[String],
) -> Result<Vec<String>, String> {
    let parts = |s: &str| -> Vec<String> {
        Path::new(s)
            .components()
            .filter_map(|c| match c {
                Component::Normal(p) => Some(p.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect()
    };
    let mut entries: Vec<(Vec<String>, bool)> = Vec::new();
    for e in owned.iter().chain(rebuilt) {
        entries.push((parts(e), false));
    }
    for e in readonly {
        entries.push((parts(e), true));
    }
    let is_readonly = |file: &[String]| {
        entries
            .iter()
            .filter(|(p, _)| file.starts_with(p))
            .max_by_key(|(p, ro)| (p.len(), *ro))
            .is_some_and(|(_, ro)| *ro)
    };
    let mut changed = BTreeSet::new();
    for root in readonly {
        let root_parts = parts(root);
        if root_parts.first().map(String::as_str) != Some("src") {
            continue;
        }
        let mut files = BTreeSet::new();
        for base in [pristine, side] {
            walk(&base.join(root_parts.join("/")), &root_parts, &mut files)?;
        }
        for f in files {
            if f.get(1).is_some_and(|p| p == ".git") || !is_readonly(&f) {
                continue;
            }
            let rel = f.join("/");
            if !same_entry(&pristine.join(&rel), &side.join(&rel)) {
                changed.insert(rel);
            }
        }
    }
    Ok(changed.into_iter().collect())
}

/// Every non-directory under `dir` (not following links), as path parts
/// after `prefix`.
fn walk(dir: &Path, prefix: &[String], out: &mut BTreeSet<Vec<String>>) -> Result<(), String> {
    let Ok(meta) = fs::symlink_metadata(dir) else { return Ok(()) };
    if !meta.is_dir() {
        out.insert(prefix.to_vec());
        return Ok(());
    }
    for entry in fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut p = prefix.to_vec();
        p.push(entry.file_name().to_string_lossy().into_owned());
        walk(&entry.path(), &p, out)?;
    }
    Ok(())
}

fn same_entry(a: &Path, b: &Path) -> bool {
    match (fs::symlink_metadata(a), fs::symlink_metadata(b)) {
        (Ok(ma), Ok(mb)) if ma.is_symlink() && mb.is_symlink() => {
            fs::read_link(a).ok() == fs::read_link(b).ok()
        }
        (Ok(ma), Ok(mb)) if ma.is_file() && mb.is_file() => {
            ma.len() == mb.len()
                && fs::read(a).ok().zip(fs::read(b).ok()).is_some_and(|(x, y)| x == y)
        }
        _ => false,
    }
}

/// The units the migration froze that the registry's `frozen` does not
/// name.
pub fn unlisted_frozen(units: &[MigratedUnit], declared: &[Item]) -> Vec<String> {
    units
        .iter()
        .filter(|u| {
            (u.outcome == "frozen"
                || (u.outcome == migrate::UnitOutcome::Unverified.name() && u.frozen))
                && !declared.iter().any(|d| d.subject == u.main)
        })
        .map(|u| u.main.clone())
        .collect()
}

// ---------------------------------------------------------------------------
// The run

fn say(out: &mut dyn Write, line: &str) {
    let _ = writeln!(out, "{line}");
}

fn diff_json(d: &[Difference]) -> Value {
    Value::Array(
        d.iter()
            .map(|d| {
                obj(vec![
                    ("test", Value::Str(d.test.clone())),
                    ("baseline", Value::Str(outcome_name(d.baseline).to_owned())),
                    ("migrated", Value::Str(outcome_name(d.migrated).to_owned())),
                ])
            })
            .collect(),
    )
}

fn outcome_name(o: Option<TestOutcome>) -> &'static str {
    o.map_or("absent", TestOutcome::name)
}

/// One binary's part of the summary line.
pub fn binary_line(b: &BinaryResult) -> String {
    const SHOWN: usize = 20;
    let list = |items: Vec<String>| {
        if items.is_empty() {
            return String::new();
        }
        let mut s = items.iter().take(SHOWN).cloned().collect::<Vec<_>>().join(", ");
        if items.len() > SHOWN {
            let _ = write!(s, ", and {} more in the result file", items.len() - SHOWN);
        }
        format!(" ({s})")
    };
    let diffs = |d: &[Difference]| {
        list(
            d.iter()
                .map(|d| {
                    format!("{} {}->{}", d.test, outcome_name(d.baseline), outcome_name(d.migrated))
                })
                .collect(),
        )
    };
    format!(
        "{} {}: identical {}, differ {}{}, declared {}{}, wrong {}{}, flakes {}{}",
        b.name,
        b.status,
        b.identical.len(),
        b.differ.len(),
        diffs(&b.differ),
        b.declared.len(),
        diffs(&b.declared),
        b.wrong.len(),
        diffs(&b.wrong),
        b.flakes.len(),
        list(b.flakes.clone()),
    )
}

/// What a run of a target's tests found, for its history line and its text
/// line (`spec/harness.md` §6.6.3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestsSummary {
    pub status: String,
    pub baseline: &'static str,
    pub binaries: usize,
    pub same: usize,
    pub differ: usize,
    pub declared: usize,
    pub wrong: usize,
    pub flaky: usize,
    pub build_failed: usize,
    pub not_compiled: usize,
    pub readonly_edited: usize,
    pub frozen_unlisted: usize,
    pub error: Option<String>,
}

impl TestsSummary {
    pub fn json(&self) -> Value {
        let n = |v: usize| u64_val(v as u64);
        let mut fields = vec![
            ("status", Value::Str(self.status.clone())),
            ("baseline", Value::Str(self.baseline.to_owned())),
            ("binaries", n(self.binaries)),
            ("same", n(self.same)),
            ("differ", n(self.differ)),
            ("declared", n(self.declared)),
            ("wrong", n(self.wrong)),
            ("flaky", n(self.flaky)),
            ("build_failed", n(self.build_failed)),
            ("not_compiled", n(self.not_compiled)),
            ("readonly_edited", n(self.readonly_edited)),
            ("frozen_unlisted", n(self.frozen_unlisted)),
        ];
        if let Some(e) = &self.error {
            fields.push(("error", Value::Str(e.clone())));
        }
        obj(fields)
    }
}

/// A target's tests result file (`bench/results/targets/<target>.tests.json`).
pub fn result_path(repo: &Path, target: &str) -> PathBuf {
    repo.join("bench").join("results").join("targets").join(format!("{target}.tests.json"))
}

/// The baseline cache key of `t` (`None` when the corpus has no fetch
/// stamp), before anything is built: the fetched commit and the arguments
/// the baseline side `base` is configured with (the row as it is now), its
/// own directory written as `<side>`, the tools, the Kiln pin and the test
/// list.
pub(crate) fn baseline_key(
    repo: &Path,
    row: &Corpus,
    tools: &Tools,
    shared: &Layout,
    base: &Side,
    t: &Target,
    path: &std::ffi::OsStr,
) -> Result<Option<CacheKey>, String> {
    let Ok(fetch) = fs::read_to_string(shared.fetch_stamp()) else { return Ok(None) };
    let stamp = baseline_state(
        &fetch,
        &corpus::cmake_args(row, &base.layout(), &tools.cc, &tools.cxx),
        &base.dir,
    );
    let mut ids = Vec::new();
    for (name, p) in
        [("cc", &tools.cc), ("cxx", &tools.cxx), ("cmake", &tools.cmake), ("make", &tools.make)]
    {
        ids.push((name, tool_identity(p)?));
    }
    let compiler = compiler_identity(&tools.cxx, path);
    let kiln_pin = migrate::git_kiln_pin(repo);
    Ok(Some(cache_key_with_closure_targets(
        &row.name,
        &stamp,
        &kiln_pin,
        &ids,
        &compiler,
        &t.tests,
        &t.closure_targets,
    )))
}

/// The baseline cache's root: `<target dir>/baseline` unless the options
/// name one.
pub(crate) fn cache_root(repo: &Path, o: &RunOptions, env: &Env) -> PathBuf {
    o.baseline_root.clone().unwrap_or_else(|| {
        env.target_dir
            .as_deref()
            .filter(|v| !v.is_empty())
            .map_or_else(|| repo.join("target"), PathBuf::from)
            .join("baseline")
    })
}

/// The freshly built baseline: test binaries (build + two runs) and extra
/// closure targets (build only).
pub(crate) struct BuiltBaseline {
    pub(crate) bins: Vec<(Built, Vec<TestRun>)>,
    pub(crate) extras: Vec<Built>,
}

struct BaselineOutcome {
    bins: Vec<BaselineBin>,
    extras: Vec<BaselineExtra>,
    clean: bool,
    source: &'static str,
}

/// Runs `first` on this thread and `second` beside it, each on a slot of its
/// own (`spec/exec.md` §3): their children are jobserver clients that run one
/// job without a byte, which their parent has to hold a slot for. `first` has
/// this process's implicit one. `second` waits for one of the pool's, or for
/// `first` to end.
fn beside<A, B: Send>(
    pool: &Pool,
    second: Option<impl FnOnce() -> B + Send>,
    first: impl FnOnce() -> A,
) -> (Option<std::thread::Result<B>>, A) {
    let slot = pool.acquire();
    std::thread::scope(|s| {
        let worker = second.map(|second| {
            s.spawn(|| {
                let _slot = pool.acquire();
                second()
            })
        });
        let a = first();
        drop(slot);
        (worker.map(std::thread::ScopedJoinHandle::join), a)
    })
}

/// The baseline of every binary and extra closure target, built one after
/// another; each test binary is run twice when it built, and each extra
/// `STATIC_LIBRARY` target is linked whole-archive with `-Wl,--no-undefined`.
pub(crate) fn build_baseline(
    run: &Run<'_>,
    side: &Side,
    closures: &[BinClosure],
    extras: &[ExtraClosure],
    extra_links: &[Option<closure::StaticLinkSpec>],
    out: &mut dyn Write,
) -> Result<BuiltBaseline, String> {
    let mut all = Vec::new();
    for cl in closures {
        say(out, &format!("baseline: building {}", cl.name));
        let built = run.build(side, &cl.name, &cl.units)?;
        say(
            out,
            &format!(
                "baseline: {} build {} in {:.0}s",
                cl.name,
                if built.ok { "ok" } else { "FAILED" },
                secs(built.measured.wall_ns)
            ),
        );
        let mut runs = Vec::new();
        if built.ok {
            let binary = side.layout().build.join(&cl.binary);
            for n in 1..=2 {
                let r = run.run_tests(side, &cl.name, &binary, n)?;
                say(
                    out,
                    &format!(
                        "baseline: {} run {n}: exit {:?}, {} tests in {:.0}s",
                        cl.name,
                        r.exit,
                        r.tests.as_ref().map_or(0, BTreeMap::len),
                        secs(r.measured.wall_ns)
                    ),
                );
                runs.push(r);
            }
        }
        all.push((built, runs));
    }
    let mut built_extras = Vec::new();
    for (i, ex) in extras.iter().enumerate() {
        say(out, &format!("baseline: building {}", ex.name));
        let mut built = run.build(side, &ex.name, &ex.units)?;
        say(
            out,
            &format!(
                "baseline: {} build {} in {:.0}s",
                ex.name,
                if built.ok { "ok" } else { "FAILED" },
                secs(built.measured.wall_ns)
            ),
        );
        if built.ok
            && let Some(spec) = extra_links.get(i).and_then(Option::as_ref)
        {
            say(out, &format!("baseline: linking {} (whole-archive)", ex.name));
            let link_wall_ns = run.link_static_target(side, spec, &mut built)?;
            say(
                out,
                &format!(
                    "baseline: {} link {} in {:.0}s",
                    ex.name,
                    if built.ok { "ok" } else { "FAILED" },
                    secs(link_wall_ns)
                ),
            );
        }
        built_extras.push(built);
    }
    Ok(BuiltBaseline { bins: all, extras: built_extras })
}

/// The cache key's corpus part: the fetch stamp (the commit) and the
/// arguments the baseline side is configured with, `side` written as
/// `<side>` so the key does not depend on where the work directory is.
pub fn baseline_state(fetch: &str, args: &[String], side: &Path) -> String {
    let side = side.display().to_string();
    let mut s = String::new();
    for line in fetch.lines() {
        let _ = writeln!(s, "fetch {line}");
    }
    for a in args {
        let _ = writeln!(s, "configure {}", a.replace(&side, "<side>"));
    }
    s
}

/// The baseline record of each binary.
pub(crate) fn baseline_bins(
    closures: &[BinClosure],
    built: &[(Built, Vec<TestRun>)],
) -> Vec<BaselineBin> {
    closures
        .iter()
        .zip(built)
        .map(|(cl, (b, runs))| {
            let tests = |n: usize| runs.get(n).and_then(|r| r.tests.clone()).unwrap_or_default();
            BaselineBin {
                closure: cl.clone(),
                first: tests(0),
                second: tests(1),
                record: obj(vec![
                    ("build", built_json(b)),
                    ("runs", Value::Array(runs.iter().map(TestRun::json).collect())),
                ]),
            }
        })
        .collect()
}

/// The baseline record of each extra closure target.
pub(crate) fn baseline_extras(extras: &[ExtraClosure], built: &[Built]) -> Vec<BaselineExtra> {
    extras
        .iter()
        .zip(built)
        .map(|(cl, b)| BaselineExtra {
            closure: cl.clone(),
            record: obj(vec![("build", built_json(b))]),
        })
        .collect()
}

/// Stores a baseline under `key` when it is clean: `None` when it is not
/// (or there is no key), else where it went.
pub fn store_clean(
    root: &Path,
    key: Option<&CacheKey>,
    clean: bool,
    bins: &[BaselineBin],
) -> Option<Result<PathBuf, String>> {
    store_clean_with_extras(root, key, clean, bins, &[])
}

pub(crate) fn store_clean_with_extras(
    root: &Path,
    key: Option<&CacheKey>,
    clean: bool,
    bins: &[BaselineBin],
    extras: &[BaselineExtra],
) -> Option<Result<PathBuf, String>> {
    let key = key.filter(|_| clean)?;
    Some(cache_store_with_extras(root, key, bins, extras))
}

/// Everything after the migration needs.
struct After<'a> {
    repo: &'a Path,
    t: &'a Target,
    run: &'a Run<'a>,
    migr: &'a Side,
    bins: &'a [BaselineBin],
    extras: &'a [BaselineExtra],
    baseline_clean: bool,
    baseline_source: &'static str,
    migrated: &'a migrate::Migrated,
    selected: &'a BTreeSet<String>,
    excluded: &'a [String],
    missing: &'a [String],
    cache: Value,
    total: Instant,
    iteration: bool,
}

/// Build/link status reported by the corpus judge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BuildStatus {
    Ok,
    Fail,
    #[default]
    NotBuilt,
}

impl BuildStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Fail => "fail",
            Self::NotBuilt => "not_built",
        }
    }

    pub const fn is_ok(self) -> bool {
        matches!(self, Self::Ok)
    }

    pub const fn is_fail(self) -> bool {
        matches!(self, Self::Fail)
    }
}

/// Unified build/link/test judge verdict attached to both `bench/results/targets/<t>.json`
/// and the target's history line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct JudgeVerdict {
    pub build: BuildStatus,
    pub link: BuildStatus,
    pub tests_passed: Option<usize>,
    pub tests_total: Option<usize>,
    pub tests_skipped: Option<usize>,
    pub new_failures: Vec<String>,
    pub lost: Vec<String>,
    pub build_errors: Vec<Value>,
    pub undefined_symbols: Vec<String>,
    pub targets: Vec<String>,
    pub wall_s: f64,
    pub cpu_s: Option<f64>,
    pub met: bool,
}

/// Whether a target run meets the completeness + build/link/test bar:
/// `moved_owned > 90%` AND `build == ok` AND `link == ok` AND no test differs
/// from baseline.
pub fn is_met(
    moved_owned_pct: Option<f64>,
    build: BuildStatus,
    link: BuildStatus,
    tests_clean: bool,
) -> bool {
    moved_owned_pct.is_some_and(|p| p > 90.0) && build.is_ok() && link.is_ok() && tests_clean
}

/// Test outcome summary passed into [`JudgeVerdict::from_builds`].
#[derive(Debug, Clone, Default)]
pub(crate) struct JudgeTestCounts {
    pub passed: Option<usize>,
    pub total: Option<usize>,
    pub skipped: Option<usize>,
    pub new_failures: Vec<String>,
    pub lost: Vec<String>,
    pub clean: bool,
}

impl JudgeVerdict {
    pub(crate) fn from_builds(
        builds: &[(String, &Built)],
        tests: JudgeTestCounts,
        moved_owned_pct: Option<f64>,
        wall_ns: u64,
    ) -> Self {
        let mut build = if builds.is_empty() { BuildStatus::NotBuilt } else { BuildStatus::Ok };
        let mut link = if builds.is_empty() { BuildStatus::NotBuilt } else { BuildStatus::Ok };
        let mut build_errors = Vec::new();
        let mut undefined_symbols = BTreeSet::new();
        let mut targets = Vec::new();
        let mut cpu_sum = 0.0f64;
        let mut has_cpu = false;
        for (name, b) in builds {
            targets.push(name.clone());
            if let Some(c) = b.measured.usage.cpu_s {
                cpu_sum += c;
                has_cpu = true;
            }
            if !b.ok {
                link = BuildStatus::Fail;
                if b.failures.is_empty() || b.failures.iter().any(|(f, _)| !f.is_link) {
                    build = BuildStatus::Fail;
                }
            }
            for (f, unit) in &b.failures {
                for sym in &f.undefined_symbols {
                    undefined_symbols.insert(sym.clone());
                }
                build_errors.push(obj(vec![
                    ("target", Value::Str(f.target.clone())),
                    ("unit", unit.clone().map_or(Value::Null, Value::Str)),
                    ("is_link", Value::Bool(f.is_link)),
                    ("first_error", f.first_error.clone().map_or(Value::Null, Value::Str)),
                ]));
            }
        }
        let met = is_met(moved_owned_pct, build, link, tests.clean);
        Self {
            build,
            link,
            tests_passed: tests.passed,
            tests_total: tests.total,
            tests_skipped: tests.skipped,
            new_failures: tests.new_failures,
            lost: tests.lost,
            build_errors,
            undefined_symbols: undefined_symbols.into_iter().collect(),
            targets,
            wall_s: secs(wall_ns),
            cpu_s: has_cpu.then_some(cpu_sum),
            met,
        }
    }

    pub fn json(&self) -> Value {
        let mut fields = vec![
            ("build", Value::Str(self.build.as_str().to_owned())),
            ("link", Value::Str(self.link.as_str().to_owned())),
            ("met", Value::Bool(self.met)),
            ("targets", strings(&self.targets)),
            ("build_errors", Value::Array(self.build_errors.clone())),
            ("undefined_symbols", strings(&self.undefined_symbols)),
            ("wall_s", Value::Float(self.wall_s)),
            ("cpu_s", self.cpu_s.map_or(Value::Null, Value::Float)),
        ];
        if let (Some(passed), Some(total)) = (self.tests_passed, self.tests_total) {
            fields.push(("tests_passed", u64_val(passed as u64)));
            fields.push(("tests_total", u64_val(total as u64)));
            if let Some(skipped) = self.tests_skipped {
                fields.push(("tests_skipped", u64_val(skipped as u64)));
            }
            fields.push(("new_failures", strings(&self.new_failures)));
            fields.push(("lost", strings(&self.lost)));
        }
        obj(fields)
    }
}

fn moved_owned_pct_of(doc: &Value) -> Option<f64> {
    let from_counts = |v: &Value| -> Option<f64> {
        let movers = v.get("movers").and_then(Value::as_u64)?;
        let stayers = v.get("stayers").and_then(Value::as_u64)?;
        let total = movers + stayers;
        if total == 0 {
            return None;
        }
        #[allow(clippy::cast_precision_loss, reason = "display percentage over entity counts")]
        Some((movers as f64) * 100.0 / (total as f64))
    };
    from_counts(doc)
        .or_else(|| {
            doc.get("rounds")
                .and_then(Value::as_array)
                .and_then(<[Value]>::last)
                .and_then(from_counts)
        })
        .or_else(|| {
            doc.get("moved_pct").and_then(|v| match v {
                Value::Float(f) => Some(*f),
                #[allow(clippy::cast_precision_loss, reason = "display percentage")]
                Value::Int(i) => Some(*i as f64),
                _ => None,
            })
        })
}

/// Attaches the `"judge"` object and top-level `"met"` boolean to the target's
/// `bench/results/targets/<t>.json` file.
fn attach_judge_to_target_result(result_file: &Path, judge: &JudgeVerdict) -> Result<(), String> {
    let mut doc = read_json(result_file)?;
    if let Value::Object(fields) = &mut doc {
        fields.retain(|(k, _)| k != "judge" && k != "met");
        fields.push(("judge".to_owned(), judge.json()));
        fields.push(("met".to_owned(), Value::Bool(judge.met)));
    }
    let text = json::write_pretty(&doc).map_err(|e| format!("cannot serialize result: {e}"))?;
    fs::write(result_file, text.as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", result_file.display()))
}

/// Runs the single build/link judge for a test-less slice (`only = [...]`) by
/// reusing `support_tests::Run` (`copy`, `apply`, `seal`, `configure`, `build`)
/// over the `CMake` targets whose sources the slice selects plus everything they
/// link.
#[allow(clippy::too_many_lines)]
pub fn run_slice(
    repo: &Path,
    target: &Target,
    o: &RunOptions,
    env: &Env,
    out: &mut (dyn Write + Send),
) -> Result<bool, Failure> {
    let t = target;
    let corpora = rows::load(repo).map_err(Failure::Error)?;
    let row = rows::find(&corpora, &t.corpus).map_err(Failure::Error)?;
    let root = corpus::corpus_root(repo, env.corpus_dir.as_deref()).map_err(Failure::Error)?;
    let shared = Layout::new(&root, &row.name);
    if !shared.src.is_dir() || !shared.database().is_file() {
        return Err(Failure::Error(format!(
            "{} is not fetched and configured: run `cargo xtask corpus configure {}`",
            shared.dir.display(),
            row.name
        )));
    }
    let path = env.path.clone().unwrap_or_default();
    let tools = Tools::find(row, Some(&path)).map_err(Failure::Error)?;
    let jobs =
        Jobserver::of_caller(std::env::var_os("MAKEFLAGS").as_deref()).map_err(Failure::Error)?;
    let work = match &o.work {
        Some(w) => w.clone(),
        None => env
            .target_dir
            .as_deref()
            .filter(|v| !v.is_empty())
            .map_or_else(|| repo.join("target"), PathBuf::from)
            .join("corpus-targets")
            .join(&t.name),
    };
    fs::create_dir_all(&work)
        .map_err(|e| Failure::Error(format!("cannot create {}: {e}", work.display())))?;
    let migr = Side { dir: work.join("migrated") };
    let runner = Run {
        corpus: row,
        shared: shared.clone(),
        tools,
        jobs,
        path,
        work: work.clone(),
        test_timeout: o.test_timeout.unwrap_or(support_tests::DEFAULT_TEST_TIMEOUT),
    };
    let mut reaper = Reaper {
        chmod: runner.tools.chmod.clone(),
        sides: vec![migr.clone()],
        kept: None,
        keep: o.keep,
        done: false,
    };

    let mut mopts = targets::migrate_options(repo, t, o);
    mopts.keep = true;
    mopts.keep_failed = o.keep;
    let history =
        targets::history_file(&targets::history_dir(repo, o.history_dir.as_deref()), &t.name);
    let mut selection = targets::selection_fields(t, 0);
    selection.retain(|(k, _)| *k != "closure_units");
    let record = Record::Target(Box::new(TargetRecord {
        name: t.name.clone(),
        result: targets::result_path(repo, &t.name),
        history: history.clone(),
        selection,
        result_fields: Vec::new(),
        witnesses: targets::witnesses(t),
        defer_history: true,
    }));
    let migrated = migrate::run_recorded(repo, &t.corpus, &mopts, env, &record, out)?;
    reaper.kept.clone_from(&migrated.kept);

    let judge_start = Instant::now();
    let mdoc = read_json(&migrated.result).map_err(Failure::Error)?;
    let units = migrate_units(&mdoc).map_err(Failure::Error)?;
    let selected_units: BTreeSet<String> = units.iter().map(|u| u.main.clone()).collect();
    let final_patch = migrated.kept.as_ref().map(|(dir, _)| dir.join("final.patch"));
    let change = Change::of(&mdoc, final_patch.as_deref());
    let moved_pct = moved_owned_pct_of(&migrated.point).or_else(|| moved_owned_pct_of(&mdoc));

    let mut built_targets: Vec<(String, Built)> = Vec::new();
    let mut judge_err: Option<String> = None;
    if change.migrated_anything() {
        let res: Result<(), String> = (|| {
            let patch_file =
                final_patch.as_deref().ok_or("the migration kept no work directory")?;
            say(out, &format!("judge: copying and applying {}", patch_file.display()));
            let side = MigratedSide::copy_and_apply(
                &runner,
                &migr,
                patch_file,
                migrated.generated.as_ref(),
                &t.generated_stages,
                out,
            )?;
            let readonly_changed =
                readonly_changes(&runner.shared.dir, &migr.dir, &t.owned, &t.readonly, &t.rebuilt)?;
            if !readonly_changed.is_empty() {
                return Err(format!(
                    "migration modified read-only files: {}",
                    readonly_changed.join(", ")
                ));
            }
            side.build(out, |builds, model, out| {
                let ml = migr.layout();
                let to_build =
                    closure::slice_closures(model, &ml.source_dir(row), &ml.src, &selected_units)?;
                for item in to_build {
                    say(out, &format!("judge: building {}", item.name));
                    let built = builds.build(&item.name, &item.units)?;
                    say(
                        out,
                        &format!(
                            "judge: {} build {} in {:.0}s, {} failed recipe(s)",
                            item.name,
                            if built.ok { "ok" } else { "FAILED" },
                            secs(built.measured.wall_ns),
                            built.failures.len()
                        ),
                    );
                    built_targets.push((item.name, built));
                }
                Ok(())
            })
        })();
        if let Err(e) = res {
            judge_err = Some(e);
        }
    }

    let judge_wall = support_tests::elapsed_ns(judge_start);
    let refs: Vec<(String, &Built)> = built_targets.iter().map(|(n, b)| (n.clone(), b)).collect();
    let mut verdict = if let Some(e) = &judge_err {
        JudgeVerdict {
            build: BuildStatus::Fail,
            link: BuildStatus::Fail,
            build_errors: vec![obj(vec![
                ("target", Value::Str(t.name.clone())),
                ("unit", Value::Null),
                ("is_link", Value::Bool(false)),
                ("first_error", Value::Str(e.clone())),
            ])],
            wall_s: secs(judge_wall),
            met: false,
            ..JudgeVerdict::default()
        }
    } else {
        JudgeVerdict::from_builds(
            &refs,
            JudgeTestCounts { clean: true, ..JudgeTestCounts::default() },
            moved_pct,
            judge_wall,
        )
    };
    if o.iteration {
        verdict.met = false;
    }
    attach_judge_to_target_result(&migrated.result, &verdict).map_err(Failure::Error)?;

    let mut point = migrated.point.clone();
    if let Value::Object(fields) = &mut point {
        fields.retain(|(k, _)| k != "judge" && k != "met");
        fields.push(("judge".to_owned(), verdict.json()));
        fields.push(("met".to_owned(), Value::Bool(verdict.met)));
    }
    if o.iteration {
        say(out, &format!("history skipped (audit={})", super::iteration::AUDIT_SKIPPED));
    } else {
        migrate::append_history_line(&history, &point).map_err(Failure::Error)?;
        say(out, &format!("history {}", history.strip_prefix(repo).unwrap_or(&history).display()));
    }
    if o.keep {
        say(out, &format!("kept {}", work.display()));
        if let Some((dir, _)) = &migrated.kept {
            say(out, &format!("kept {}", dir.display()));
        }
    }
    let reap_end = reaper.reap();
    let result = fs::read(&migrated.result).ok().and_then(|b| json::parse(&b).ok());
    say(out, &targets::line(&point, result.as_ref()));
    reap_end.map_err(Failure::Error)?;
    if let Some(e) = judge_err {
        return Err(Failure::Error(e));
    }
    Ok(migrated.passed && !verdict.build.is_fail() && !verdict.link.is_fail())
}

/// Runs a target's tests before and after (`target run` of a target with
/// `tests`). `Ok(true)`: the migration passed, every binary built and ran,
/// every non-flaky test kept its baseline outcome or differs as the
/// registry declares, and every frozen unit is declared.
#[allow(clippy::too_many_lines)]
pub fn run(
    repo: &Path,
    t: &Target,
    o: &RunOptions,
    env: &Env,
    out: &mut (dyn Write + Send),
) -> Result<bool, Failure> {
    let total = Instant::now();
    let err = Failure::Error;
    let corpora = rows::load(repo).map_err(err)?;
    let row = rows::find(&corpora, &t.corpus).map_err(Failure::Error)?;
    let root = corpus::corpus_root(repo, env.corpus_dir.as_deref()).map_err(Failure::Error)?;
    let shared = Layout::new(&root, &row.name);
    if !shared.src.is_dir() || !shared.database().is_file() {
        return Err(Failure::Error(format!(
            "{} is not fetched and configured: run `cargo xtask corpus configure {}`",
            shared.dir.display(),
            row.name
        )));
    }
    let path = env.path.clone().unwrap_or_default();
    let tools = Tools::find(row, Some(&path)).map_err(Failure::Error)?;
    let jobs =
        Jobserver::of_caller(std::env::var_os("MAKEFLAGS").as_deref()).map_err(Failure::Error)?;
    let work = match &o.work {
        Some(w) => w.clone(),
        None => env
            .target_dir
            .as_deref()
            .filter(|v| !v.is_empty())
            .map_or_else(|| repo.join("target"), PathBuf::from)
            .join("corpus-targets")
            .join(&t.name),
    };
    fs::create_dir_all(&work)
        .map_err(|e| Failure::Error(format!("cannot create {}: {e}", work.display())))?;

    let base = Side { dir: work.join("baseline") };
    let migr = Side { dir: work.join("migrated") };
    let key = baseline_key(repo, row, &tools, &shared, &base, t, &path).map_err(Failure::Error)?;
    let croot = cache_root(repo, o, env).join(&row.name);

    let run = Run {
        corpus: row,
        shared: shared.clone(),
        tools,
        jobs,
        path,
        work: work.clone(),
        test_timeout: o.test_timeout.unwrap_or(support_tests::DEFAULT_TEST_TIMEOUT),
    };
    // From here every way out reaps, unless `--keep` asked to keep.
    let mut reaper = Reaper {
        chmod: run.tools.chmod.clone(),
        sides: vec![base.clone(), migr.clone()],
        kept: None,
        keep: o.keep,
        done: false,
    };
    let out = Mutex::new(out);
    let mut main_out = Lines { out: &out, buf: Vec::new() };

    // 1. The baseline: reused, or copied and configured for its closures.
    let cached = match &key {
        None => {
            say(&mut main_out, "baseline: the corpus has no fetch stamp: not cached");
            None
        }
        Some(_) if o.fresh_baseline => {
            say(&mut main_out, "baseline: --fresh-baseline: not reused");
            None
        }
        Some(k) => match cache_lookup_with_extras(&croot, k, &t.tests, &t.closure_targets) {
            Ok(found) => found,
            Err(e) => {
                say(&mut main_out, &format!("baseline: the cache is unreadable ({e}): rebuilt"));
                None
            }
        },
    };
    let (closures_list, extra_list, extra_links) = if let Some((bins, extras)) = &cached {
        {
            say(
                &mut main_out,
                &format!(
                    "baseline: reused {} (cached; nothing of it is rebuilt)",
                    croot.join(key.as_ref().map(|k| k.dir.clone()).unwrap_or_default()).display()
                ),
            );
            (
                bins.iter().map(|b| b.closure.clone()).collect::<Vec<_>>(),
                extras.iter().map(|e| e.closure.clone()).collect::<Vec<_>>(),
                Vec::new(),
            )
        }
    } else {
        {
            say(&mut main_out, &format!("baseline: copying {} (read-only)", shared.src.display()));
            run.copy(&base).map_err(Failure::Error)?;
            run.seal(&base).map_err(Failure::Error)?;
            let model = run.configure(&base).map_err(Failure::Error)?;
            let bl = base.layout();
            let src_dir = bl.source_dir(row);
            let bins =
                closures(&model, &bl.build, &src_dir, &bl.src, &t.tests).map_err(Failure::Error)?;
            let extras = extra_closures(&model, &src_dir, &bl.src, &t.closure_targets)
                .map_err(Failure::Error)?;
            let links = t
                .closure_targets
                .iter()
                .map(|name| closure::static_link_spec(&model, name, &t.tests))
                .collect::<Result<Vec<_>, _>>()
                .map_err(Failure::Error)?;
            (bins, extras, links)
        }
    };

    // 2. The selection: the union of the closures, less the excluded units.
    let mut selected: BTreeSet<String> = BTreeSet::new();
    let mut ctargets: BTreeSet<&str> = BTreeSet::new();
    for cl in &closures_list {
        selected.extend(cl.units.iter().cloned());
        ctargets.extend(cl.targets.iter().map(String::as_str));
    }
    for ex in &extra_list {
        selected.extend(ex.units.iter().cloned());
        ctargets.extend(ex.targets.iter().map(String::as_str));
    }
    let mut excluded = Vec::new();
    for x in &t.excluded {
        if !selected.remove(&x.subject) {
            return Err(Failure::Error(format!(
                "{}:{}: `{}` excludes `{}`, which is not in the closure",
                targets::REGISTRY,
                x.line,
                t.name,
                x.subject
            )));
        }
        excluded.push(x.subject.clone());
    }
    let db = fs::read(shared.database())
        .map_err(|e| Failure::Error(format!("cannot read {}: {e}", shared.database().display())))?;
    let (database, missing) =
        targets::filter_database(&db, &shared.src, &selected).map_err(Failure::Error)?;
    say(
        &mut main_out,
        &format!(
            "closure: {} binar{} ({}), {} target(s), {} unit(s), {} excluded, {} without a \
             database entry",
            closures_list.len(),
            if closures_list.len() == 1 { "y" } else { "ies" },
            t.tests.join(" "),
            ctargets.len(),
            selected.len(),
            excluded.len(),
            missing.len()
        ),
    );
    for m in missing.iter().take(20) {
        say(&mut main_out, &format!("  no database entry: {m}"));
    }

    // 3. The migration, beside the baseline's builds and runs.
    let mut mopts = targets::migrate_options(repo, t, o);
    mopts.closed_world &= missing.is_empty();
    mopts.database = Database::Filtered(database);
    // The patch is read after a run that returns; a failed run's work
    // directory is kept only on request.
    mopts.keep = true;
    mopts.keep_failed = o.keep;
    let history =
        targets::history_file(&targets::history_dir(repo, o.history_dir.as_deref()), &t.name);
    let record = Record::Target(Box::new(TargetRecord {
        name: t.name.clone(),
        result: targets::result_path(repo, &t.name),
        history: history.clone(),
        selection: targets::selection_fields(t, selected.len()),
        result_fields: vec![(
            "closure",
            obj(vec![
                (
                    "targets",
                    Value::Array(ctargets.iter().map(|s| Value::Str((*s).to_owned())).collect()),
                ),
                ("units", Value::Array(selected.iter().cloned().map(Value::Str).collect())),
                ("missing", strings(&missing)),
            ]),
        )],
        witnesses: targets::witnesses(t),
        defer_history: true,
    }));
    let (built_baseline, migrated) = beside(
        &Pool::from_env(),
        cached.is_none().then_some(|| {
            let mut o = Lines { out: &out, buf: Vec::new() };
            build_baseline(&run, &base, &closures_list, &extra_list, &extra_links, &mut o)
        }),
        || migrate::run_recorded(repo, &t.corpus, &mopts, env, &record, &mut main_out),
    );
    let built_baseline = built_baseline
        .map(|b| b.unwrap_or_else(|_| Err("the baseline thread panicked".to_owned())));
    let migrated = migrated?;
    reaper.kept.clone_from(&migrated.kept);

    // 4. The baseline's binaries; a clean built baseline is cached. An error
    // here ends the run as the comparison's errors do: with its history line.
    let mut cache = Value::Null;
    let baseline: Result<BaselineOutcome, String> = match (cached, built_baseline) {
        (Some((bins, extras)), _) => {
            cache = Value::Str(key.as_ref().map(|k| k.dir.clone()).unwrap_or_default());
            Ok(BaselineOutcome { bins, extras, clean: true, source: "cached" })
        }
        (None, Some(Err(e))) => Err(format!("the baseline: {e}")),
        (None, Some(Ok(BuiltBaseline { bins: built, extras: built_extras }))) => {
            let clean = built.iter().all(|(b, r)| baseline_clean(b, r))
                && built_extras.iter().all(|b| b.ok);
            let bins = baseline_bins(&closures_list, &built);
            let extras = baseline_extras(&extra_list, &built_extras);
            if let Some(stored) =
                store_clean_with_extras(&croot, key.as_ref(), clean, &bins, &extras)
            {
                match stored {
                    Ok(dir) => {
                        say(&mut main_out, &format!("baseline: cached as {}", dir.display()));
                        cache = Value::Str(key.as_ref().map(|k| k.dir.clone()).unwrap_or_default());
                    }
                    Err(e) => say(&mut main_out, &format!("baseline: not cached: {e}")),
                }
            }
            Ok(BaselineOutcome { bins, extras, clean, source: "built" })
        }
        (None, None) => unreachable!("a baseline is built whenever none is cached"),
    };
    let baseline_source = baseline.as_ref().map_or("built", |b| b.source);
    let baseline_clean = baseline.as_ref().is_ok_and(|b| b.clean);
    let ended = match &baseline {
        Ok(b) => {
            let after = After {
                repo,
                t,
                run: &run,
                migr: &migr,
                bins: &b.bins,
                extras: &b.extras,
                baseline_clean: b.clean,
                baseline_source: b.source,
                migrated: &migrated,
                selected: &selected,
                excluded: &excluded,
                missing: &missing,
                cache,
                total,
                iteration: o.iteration,
            };
            after_migration(&after, &mut main_out)
        }
        Err(e) => Err(e.clone()),
    };
    let mut point = migrated.point.clone();
    let (summary, mut judge_verdict, passed) = match &ended {
        Ok((tests_summary, verdict, ok)) => (tests_summary.clone(), verdict.clone(), *ok),
        Err(e) => (
            TestsSummary {
                status: "error".to_owned(),
                baseline: baseline_source,
                error: Some(e.clone()),
                ..TestsSummary::default()
            },
            JudgeVerdict {
                build: BuildStatus::Fail,
                link: BuildStatus::Fail,
                build_errors: vec![obj(vec![
                    ("target", Value::Str(t.name.clone())),
                    ("unit", Value::Null),
                    ("is_link", Value::Bool(false)),
                    ("first_error", Value::Str(e.clone())),
                ])],
                met: false,
                ..JudgeVerdict::default()
            },
            false,
        ),
    };
    if o.iteration {
        judge_verdict.met = false;
    }
    let _ = attach_judge_to_target_result(&migrated.result, &judge_verdict);
    if let Value::Object(fields) = &mut point {
        fields.retain(|(k, _)| k != "tests" && k != "judge" && k != "met");
        fields.push(("tests".to_owned(), summary.json()));
        fields.push(("judge".to_owned(), judge_verdict.json()));
        fields.push(("met".to_owned(), Value::Bool(judge_verdict.met)));
    }
    if o.iteration {
        say(&mut main_out, &format!("history skipped (audit={})", super::iteration::AUDIT_SKIPPED));
    } else {
        migrate::append_history_line(&history, &point).map_err(Failure::Error)?;
        say(
            &mut main_out,
            &format!("history {}", history.strip_prefix(repo).unwrap_or(&history).display()),
        );
    }
    if o.keep {
        say(&mut main_out, &format!("kept {}", work.display()));
        if let Some((dir, _)) = &migrated.kept {
            say(&mut main_out, &format!("kept {}", dir.display()));
        }
    }
    let reap_end = reaper.reap();
    let result = fs::read(&migrated.result).ok().and_then(|b| json::parse(&b).ok());
    say(&mut main_out, &targets::line(&point, result.as_ref()));
    ended.map_err(Failure::Error)?;
    reap_end.map_err(Failure::Error)?;
    if !baseline_clean {
        return Err(Failure::Error(format!(
            "the baseline did not build and run cleanly; see {} and {}",
            base.dir.display(),
            result_path(repo, &t.name).display()
        )));
    }
    Ok(migrated.passed && passed)
}

/// The migrated side, the comparison and the result file.
#[allow(clippy::too_many_lines)]
fn after_migration(
    a: &After<'_>,
    out: &mut dyn Write,
) -> Result<(TestsSummary, JudgeVerdict, bool), String> {
    let judge_start = Instant::now();
    let t = a.t;
    let mdoc = read_json(&a.migrated.result)?;
    let units = migrate_units(&mdoc)?;
    let over: Vec<&str> =
        units.iter().map(|u| u.main.as_str()).filter(|m| !a.selected.contains(*m)).collect();
    if !over.is_empty() {
        return Err(format!(
            "the migration selected units outside the closure: {}",
            over.join(", ")
        ));
    }
    let final_patch = a.migrated.kept.as_ref().map(|(dir, _)| dir.join("final.patch"));
    let change = Change::of(&mdoc, final_patch.as_deref());
    let migrated_anything = change.migrated_anything();
    let text = |k: &str| mdoc.get(k).and_then(Value::as_str).unwrap_or("?").to_owned();
    if !migrated_anything {
        say(
            out,
            &format!(
                "migration changed nothing (blocked_by_fold {}, stop_reason {}): no migrated side",
                change.blocked,
                text("stop_reason")
            ),
        );
    }

    let mut readonly_changed = Vec::new();
    let mut migrated_side_same = Value::Null;
    let mut sides: Vec<(Built, Option<TestRun>)> = Vec::new();
    let mut extra_sides: Vec<Built> = Vec::new();
    if a.baseline_clean && migrated_anything {
        let final_patch = final_patch.as_deref().ok_or("the migration kept no work directory")?;
        say(out, &format!("migrated: copying and applying {}", final_patch.display()));
        let mut side = MigratedSide::copy_and_apply(
            a.run,
            a.migr,
            final_patch,
            a.migrated.generated.as_ref(),
            &t.generated_stages,
            out,
        )?;
        // Read-only sources are checked against the corpus's before any
        // companion patch: the migration's own patch must leave them alone.
        readonly_changed =
            readonly_changes(&a.run.shared.dir, &a.migr.dir, &t.owned, &t.readonly, &t.rebuilt)?;
        say(
            out,
            &format!(
                "migrated: read-only sources: {} changed{}",
                readonly_changed.len(),
                if readonly_changed.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", readonly_changed.join(", "))
                }
            ),
        );
        for (i, p) in t.patch.iter().enumerate() {
            say(out, &format!("migrated: applying the companion patch {}", p.subject));
            side.apply(
                &a.repo.join(&p.subject),
                i + 2,
                &format!("the companion patch {}", p.subject),
            )?;
        }
        side.build(out, |builds, model, out| {
            let ml = a.migr.layout();
            let msrc_dir = ml.source_dir(a.run.corpus);
            let mclosures = closures(model, &ml.build, &msrc_dir, &ml.src, &t.tests)?;
            let mextras = extra_closures(model, &msrc_dir, &ml.src, &t.closure_targets)?;
            let same = mclosures.iter().zip(a.bins).all(|(m, b)| *m == b.closure)
                && mextras.iter().zip(a.extras).all(|(m, e)| *m == e.closure);
            migrated_side_same = Value::Bool(same);
            for b in a.bins {
                let cl = &b.closure;
                say(out, &format!("migrated: building {}", cl.name));
                let built = builds.build(&cl.name, &cl.units)?;
                say(
                    out,
                    &format!(
                        "migrated: {} build {} in {:.0}s, {} failed recipe(s)",
                        cl.name,
                        if built.ok { "ok" } else { "FAILED" },
                        secs(built.measured.wall_ns),
                        built.failures.len()
                    ),
                );
                let ran = if built.ok {
                    let r = builds.run_tests(&cl.name, &ml.build.join(&cl.binary), 1)?;
                    say(
                        out,
                        &format!(
                            "migrated: {} run: exit {:?}, {} tests in {:.0}s",
                            cl.name,
                            r.exit,
                            r.tests.as_ref().map_or(0, BTreeMap::len),
                            secs(r.measured.wall_ns)
                        ),
                    );
                    Some(r)
                } else {
                    None
                };
                sides.push((built, ran));
            }
            for ex in a.extras {
                let cl = &ex.closure;
                say(out, &format!("migrated: building {}", cl.name));
                let mut built = builds.build(&cl.name, &cl.units)?;
                say(
                    out,
                    &format!(
                        "migrated: {} build {} in {:.0}s, {} failed recipe(s)",
                        cl.name,
                        if built.ok { "ok" } else { "FAILED" },
                        secs(built.measured.wall_ns),
                        built.failures.len()
                    ),
                );
                if built.ok
                    && let Some(spec) = closure::static_link_spec(model, &cl.name, &t.tests)?
                {
                    say(out, &format!("migrated: linking {} (whole-archive)", cl.name));
                    let link_wall_ns = builds.link_static_target(&spec, &mut built)?;
                    say(
                        out,
                        &format!(
                            "migrated: {} link {} in {:.0}s",
                            cl.name,
                            if built.ok { "ok" } else { "FAILED" },
                            secs(link_wall_ns)
                        ),
                    );
                }
                extra_sides.push(built);
            }
            Ok(())
        })?;
    }

    // Compare, per binary.
    let outcomes = outcomes_by_main(&units);
    let expected: BTreeSet<String> = t.expected_diff.iter().map(|d| d.subject.clone()).collect();
    let compared = a.baseline_clean && migrated_anything;
    let results: Vec<BinaryResult> = a
        .bins
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let name = &b.closure.name;
            if !compared {
                let c = baseline_only(&b.first, &b.second);
                return BinaryResult {
                    name: name.clone(),
                    status: "not_compared",
                    identical: Vec::new(),
                    differ: Vec::new(),
                    declared: Vec::new(),
                    wrong: Vec::new(),
                    flakes: c.flakes,
                    unaccepted: Vec::new(),
                };
            }
            let (built, ran) = &sides[i];
            classify(
                name,
                &b.first,
                &b.second,
                ran.as_ref().and_then(|r| r.tests.as_ref()),
                built.ok,
                &expected,
                unaccepted(&b.closure.units, &outcomes),
            )
        })
        .collect();
    let extra_build_failed = extra_sides.iter().filter(|b| !b.ok).count();
    let mut status =
        tests_status(a.baseline_clean, migrated_anything, &results, !readonly_changed.is_empty());
    if compared && extra_build_failed > 0 && matches!(status, "same" | "declared") {
        status = "differ";
    }
    let frozen_unlisted = unlisted_frozen(&units, &t.frozen);
    let used: BTreeSet<String> = results
        .iter()
        .flat_map(|b| b.declared.iter().map(move |d| format!("{}:{}", b.name, d.test)))
        .collect();
    let expected_unused: Vec<String> = if compared {
        expected.iter().filter(|e| !used.contains(*e)).cloned().collect()
    } else {
        Vec::new()
    };

    let summary = TestsSummary {
        status: status.to_owned(),
        baseline: a.baseline_source,
        binaries: results.len(),
        same: results.iter().map(|b| b.identical.len()).sum(),
        differ: results.iter().map(|b| b.differ.len()).sum(),
        declared: results.iter().map(|b| b.declared.len()).sum(),
        wrong: results.iter().map(|b| b.wrong.len()).sum(),
        flaky: results.iter().map(|b| b.flakes.len()).sum(),
        build_failed: results.iter().filter(|b| b.status == "build_failed").count()
            + extra_build_failed,
        not_compiled: sides.iter().map(|(b, _)| b.not_compiled.len()).sum::<usize>()
            + extra_sides.iter().map(|b| b.not_compiled.len()).sum::<usize>(),
        readonly_edited: readonly_changed.len(),
        frozen_unlisted: frozen_unlisted.len(),
        error: None,
    };
    let mut line = format!("tests {status}");
    if !compared {
        let _ = write!(
            line,
            ", not compared (plan {}, stop {})",
            text("plan_state"),
            text("stop_reason")
        );
    }
    for b in &results {
        line.push_str("; ");
        line.push_str(&binary_line(b));
    }
    let extra_status = |b: &Built| -> &'static str {
        if b.ok {
            "ok"
        } else if !b.failures.is_empty() && b.failures.iter().all(|(f, _)| f.is_link) {
            "link_failed"
        } else {
            "build_failed"
        }
    };
    for (i, ex) in a.extras.iter().enumerate() {
        let ex_status = extra_sides.get(i).map_or("not_compared", extra_status);
        let _ = write!(line, "; {} {}", ex.closure.name, ex_status);
    }

    let extras_json_rows: Vec<Value> = a
        .extras
        .iter()
        .enumerate()
        .map(|(i, ex)| {
            let (ex_status, built) = match extra_sides.get(i) {
                None => ("not_compared", Value::Null),
                Some(b) => (extra_status(b), built_json(b)),
            };
            obj(vec![
                ("name", Value::Str(ex.closure.name.clone())),
                ("status", Value::Str(ex_status.to_owned())),
                ("closure_units", u64_val(ex.closure.units.len() as u64)),
                ("baseline", ex.record.clone()),
                ("build", built),
            ])
        })
        .collect();

    let bins_json: Vec<Value> = results
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let (built, ran) = sides.get(i).map_or((Value::Null, Value::Null), |(b, r)| {
                (built_json(b), r.as_ref().map_or(Value::Null, TestRun::json))
            });
            obj(vec![
                ("name", Value::Str(r.name.clone())),
                ("status", Value::Str(r.status.to_owned())),
                ("closure_units", u64_val(a.bins[i].closure.units.len() as u64)),
                ("baseline", a.bins[i].record.clone()),
                ("build", built),
                ("run", ran),
                ("identical", u64_val(r.identical.len() as u64)),
                ("differ", diff_json(&r.differ)),
                ("declared", diff_json(&r.declared)),
                ("wrong", diff_json(&r.wrong)),
                ("flakes", strings(&r.flakes)),
                ("unaccepted_units", strings(&r.unaccepted)),
            ])
        })
        .collect();
    let doc = obj(vec![
        ("target", Value::Str(t.name.clone())),
        ("corpus", Value::Str(t.corpus.clone())),
        ("commit", mdoc.get("commit").cloned().unwrap_or(Value::Null)),
        ("kiln_pin", mdoc.get("kiln_pin").cloned().unwrap_or(Value::Null)),
        ("slip_digest", mdoc.get("slip_digest").cloned().unwrap_or(Value::Null)),
        ("from", Value::Str(t.from.clone())),
        ("to", Value::Str(t.to.clone())),
        ("status", Value::Str(status.to_owned())),
        ("summary", Value::Str(line.clone())),
        ("tests", summary.json()),
        (
            "baseline",
            obj(vec![
                ("source", Value::Str(a.baseline_source.to_owned())),
                ("cache", a.cache.clone()),
            ]),
        ),
        (
            "closure",
            obj(vec![
                ("units", u64_val(a.selected.len() as u64)),
                ("excluded", strings(a.excluded)),
                ("missing", strings(a.missing)),
                ("migrated_side_same", migrated_side_same),
            ]),
        ),
        (
            "migration",
            obj(vec![
                (
                    "result",
                    Value::Str(
                        a.migrated
                            .result
                            .strip_prefix(a.repo)
                            .unwrap_or(&a.migrated.result)
                            .display()
                            .to_string(),
                    ),
                ),
                ("status", mdoc.get("status").cloned().unwrap_or(Value::Null)),
                ("plan_state", mdoc.get("plan_state").cloned().unwrap_or(Value::Null)),
                ("stop_reason", mdoc.get("stop_reason").cloned().unwrap_or(Value::Null)),
                ("blocked_by_fold", u64_val(change.blocked)),
                ("changed", Value::Bool(change.changed)),
                ("totals", mdoc.get("totals").cloned().unwrap_or(Value::Null)),
            ]),
        ),
        (
            "readonly",
            obj(vec![("checked", strings(&t.readonly)), ("changed", strings(&readonly_changed))]),
        ),
        ("patches", Value::Array(t.patch.iter().map(|p| Value::Str(p.subject.clone())).collect())),
        (
            "frozen",
            obj(vec![
                (
                    "declared",
                    Value::Array(t.frozen.iter().map(|f| Value::Str(f.subject.clone())).collect()),
                ),
                ("unlisted", strings(&frozen_unlisted)),
            ]),
        ),
        ("expected_unused", strings(&expected_unused)),
        ("binaries", Value::Array(bins_json)),
        ("closure_targets", Value::Array(extras_json_rows)),
        ("wall_s", Value::Float(secs(support_tests::elapsed_ns(a.total)))),
    ]);
    let mut doc = doc;
    if a.iteration
        && let Value::Object(fields) = &mut doc
    {
        fields.push(("audit".to_owned(), Value::Str(super::iteration::AUDIT_SKIPPED.to_owned())));
        fields.push((
            "verify_source".to_owned(),
            Value::Str(super::iteration::VERIFY_SOURCE_TOOL_JUDGE.to_owned()),
        ));
        fields.push(("met".to_owned(), Value::Bool(false)));
    }
    let res = if a.iteration {
        super::iteration::iteration_result_path(&result_path(a.repo, &t.name))
    } else {
        result_path(a.repo, &t.name)
    };
    if let Some(parent) = res.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let text = json::write_pretty(&doc).map_err(|e| format!("cannot serialize the result: {e}"))?;
    fs::write(&res, text.as_bytes()).map_err(|e| format!("cannot write {}: {e}", res.display()))?;
    say(out, &format!("result {}", res.strip_prefix(a.repo).unwrap_or(&res).display()));
    say(out, &line);
    for f in &frozen_unlisted {
        say(out, &format!("frozen and not declared in the registry: {f}"));
    }
    for e in &expected_unused {
        say(out, &format!("expected difference that did not differ: {e}"));
    }
    let passed = status_passes(status) && frozen_unlisted.is_empty() && extra_build_failed == 0;
    let mut tests_passed_n = 0usize;
    let mut tests_total_n = 0usize;
    let mut tests_skipped_n = 0usize;
    for (_, ran) in &sides {
        if let Some(r) = ran
            && let Some(tests) = &r.tests
        {
            for outcome in tests.values() {
                match outcome {
                    TestOutcome::Passed => {
                        tests_passed_n += 1;
                        tests_total_n += 1;
                    }
                    TestOutcome::Failed => {
                        tests_total_n += 1;
                    }
                    TestOutcome::Skipped | TestOutcome::NotRun => {
                        tests_skipped_n += 1;
                    }
                }
            }
        }
    }
    let mut new_failures = Vec::new();
    let mut lost = Vec::new();
    for r in &results {
        for d in r.differ.iter().chain(&r.wrong) {
            let id = format!("{}:{}", r.name, d.test);
            match d.migrated {
                None => lost.push(id),
                Some(TestOutcome::Failed) => new_failures.push(id),
                _ => {}
            }
        }
    }
    let mut build_refs: Vec<(String, &Built)> =
        a.bins.iter().zip(&sides).map(|(b, (built, _))| (b.closure.name.clone(), built)).collect();
    build_refs.extend(
        a.extras.iter().zip(&extra_sides).map(|(ex, built)| (ex.closure.name.clone(), built)),
    );
    let tests_clean = compared
        && summary.wrong == 0
        && summary.differ == 0
        && summary.build_failed == 0
        && summary.readonly_edited == 0
        && frozen_unlisted.is_empty();
    let judge = JudgeVerdict::from_builds(
        &build_refs,
        JudgeTestCounts {
            passed: compared.then_some(tests_passed_n),
            total: compared.then_some(tests_total_n),
            skipped: compared.then_some(tests_skipped_n),
            new_failures,
            lost,
            clean: tests_clean,
        },
        moved_owned_pct_of(&a.migrated.point).or_else(|| moved_owned_pct_of(&mdoc)),
        support_tests::elapsed_ns(judge_start),
    );
    Ok((summary, judge, passed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use TestOutcome::{Failed, Passed};

    fn map(entries: &[(&str, TestOutcome)]) -> BTreeMap<String, TestOutcome> {
        entries.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
    }

    fn scratch(label: &str) -> crate::case_scratch::Scratch {
        crate::case_scratch::Scratch::in_absolute_test_root_or_temp(label, "").unwrap()
    }

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    /// `spec/exec.md` §3: under a jobserver of `k` slots the migration and
    /// the baseline build beside it are at most `k` + 1 jobs, both run, and
    /// every slot is back; the baseline's failure leaves the migration's
    /// result alone. Without a jobserver both run at once.
    #[test]
    fn migration_and_baseline_hold_a_slot_each() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        use std::time::Duration;
        let dir = scratch("beside");
        let (now, high) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let job = || {
            high.fetch_max(now.fetch_add(1, SeqCst) + 1, SeqCst);
            // Long enough for the other job to start if nothing stops it.
            std::thread::sleep(Duration::from_millis(200));
            now.fetch_sub(1, SeqCst);
        };
        for k in 0..3usize {
            let fifo = dir.path().join(format!("fifo-{k}"));
            assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
            let pool = Pool::from_fifo(&fifo).unwrap();
            slip_exec::jobserver::refill(&fifo, k).unwrap();
            high.store(0, SeqCst);
            let (second, first) = beside(&pool, Some(|| (job(), "baseline").1), || {
                job();
                "migration"
            });
            assert_eq!((second.unwrap().unwrap(), first), ("baseline", "migration"));
            assert_eq!(high.load(SeqCst), 2.min(k + 1), "{k} slots");
            assert_eq!(slip_exec::jobserver::status(&fifo).unwrap(), k);
        }
        high.store(0, SeqCst);
        beside(&Pool::none(), Some(job), job);
        assert_eq!(high.load(SeqCst), 2, "no jobserver");

        let (second, first) = beside(&Pool::none(), Some(|| panic!("the baseline")), || 1);
        assert!(second.unwrap().is_err());
        assert_eq!(first, 1);
        assert_eq!(beside(&Pool::none(), None::<fn()>, || 2).1, 2);
    }

    fn key(stamp: &str, kiln: &str, make: &str, compiler: &str, tests: &[&str]) -> CacheKey {
        cache_key("llvm", stamp, kiln, &[("make", make.to_owned())], compiler, &names(tests))
    }

    /// H-2 (§6.6.3): the cache key changes with the corpus's commit or
    /// configure, the Kiln pin, any tool's bytes, the compiler's version or
    /// search path, and the tests; the directory's second half is the tests'
    /// alone.
    #[test]
    fn the_baseline_key_covers_corpus_toolchain_and_tests() {
        let k = key(
            "commit a\narg -G",
            "kiln-a",
            "/usr/bin/make d1",
            "clang 19\nsearch /usr/include",
            &["T"],
        );
        assert!(k.text.starts_with(CACHE_VERSION));
        for other in [
            key(
                "commit b\narg -G",
                "kiln-a",
                "/usr/bin/make d1",
                "clang 19\nsearch /usr/include",
                &["T"],
            ),
            key(
                "commit a\narg -G",
                "kiln-b",
                "/usr/bin/make d1",
                "clang 19\nsearch /usr/include",
                &["T"],
            ),
            key(
                "commit a\narg -G -DX",
                "kiln-a",
                "/usr/bin/make d1",
                "clang 19\nsearch /usr/include",
                &["T"],
            ),
            key(
                "commit a\narg -G",
                "kiln-a",
                "/usr/bin/make d2",
                "clang 19\nsearch /usr/include",
                &["T"],
            ),
            key(
                "commit a\narg -G",
                "kiln-a",
                "/usr/bin/make d1",
                "clang 20\nsearch /usr/include",
                &["T"],
            ),
            key(
                "commit a\narg -G",
                "kiln-a",
                "/usr/bin/make d1",
                "clang 19\nsearch /usr/include/14",
                &["T"],
            ),
            key(
                "commit a\narg -G",
                "kiln-a",
                "/usr/bin/make d1",
                "clang 19\nsearch /usr/include",
                &["T", "U"],
            ),
        ] {
            assert_ne!(other.text, k.text);
            assert_ne!(other.dir, k.dir);
        }
        let same_tests = key("commit b", "kiln-z", "x", "y", &["T"]);
        assert_eq!(same_tests.dir.split_once('-').unwrap().1, k.dir.split_once('-').unwrap().1);
    }

    fn bin(name: &str, first: &[(&str, TestOutcome)]) -> BaselineBin {
        BaselineBin {
            closure: BinClosure {
                name: name.to_owned(),
                targets: names(&[name, "LLVMSupport"]),
                units: names(&["a.cpp", "b.cpp"]).into_iter().collect(),
                binary: format!("bin/{name}"),
            },
            first: map(first),
            second: map(first),
            record: obj(vec![("build", Value::Bool(true))]),
        }
    }

    /// H-2: a baseline is reused only under its whole key, reads back as it
    /// was written, and a new entry removes the stale entries of its tests.
    #[test]
    fn the_baseline_cache_reuses_only_its_own_key() {
        let dir = scratch("h2-cache");
        let root = dir.path().join("llvm");
        let tests = names(&["T", "U"]);
        let bins = vec![bin("T", &[("S.a", Passed)]), bin("U", &[("S.b", Failed)])];
        let old = key("commit a", "k1", "m", "c", &["T", "U"]);
        assert_eq!(cache_lookup(&root, &old, &tests), Ok(None));
        let old_dir = cache_store(&root, &old, &bins).unwrap();
        assert_eq!(cache_lookup(&root, &old, &tests), Ok(Some(bins.clone())));
        assert!(fs::metadata(old_dir.join("key.txt")).unwrap().permissions().readonly());
        // The same directory name with another key text (a collision) is not
        // reused.
        let forged = CacheKey { text: format!("{}x", old.text), dir: old.dir.clone() };
        assert_eq!(cache_lookup(&root, &forged, &tests), Ok(None));
        // Another test order is another baseline.
        assert!(cache_lookup(&root, &old, &names(&["U", "T"])).is_err());
        // A corpus change: a new entry; the old one, of the same tests, goes.
        let new = key("commit b", "k1", "m", "c", &["T", "U"]);
        assert_eq!(cache_lookup(&root, &new, &tests), Ok(None));
        let other_tests = key("commit a", "k1", "m", "c", &["V"]);
        let kept = cache_store(&root, &other_tests, &[bin("V", &[("S.c", Passed)])]).unwrap();
        cache_store(&root, &new, &bins).unwrap();
        assert!(!old_dir.exists(), "the stale entry of the same tests is reaped");
        assert!(kept.is_dir(), "another test list's entry stays");
        assert_eq!(cache_lookup(&root, &old, &tests), Ok(None));
        assert_eq!(cache_lookup(&root, &new, &tests), Ok(Some(bins.clone())));
        // A baseline cached under an older CACHE_VERSION (before whole-archive
        // link verification for static closure targets) must not be reused.
        let v2_text = new.text.replacen(CACHE_VERSION, "slip-baseline-cache 2", 1);
        assert_ne!(v2_text, new.text);
        let suffix = new.dir.split_once('-').unwrap().1;
        let v2_rest = content_digest(v2_text.as_bytes()).to_string();
        let v2 = CacheKey { dir: format!("{}-{suffix}", &v2_rest[..16]), text: v2_text };
        assert_ne!(v2.dir, new.dir);
        let v2_dir = cache_store(&root, &v2, &bins).unwrap();
        assert_eq!(cache_lookup(&root, &new, &tests), Ok(None));
        let new_dir = cache_store(&root, &new, &bins).unwrap();
        assert!(!v2_dir.exists(), "the stale v2 entry of the same tests is reaped");
        assert!(new_dir.is_dir());
        assert_eq!(cache_lookup(&root, &new, &tests), Ok(Some(bins)));
    }

    /// H-2, review attacks: a difference in a binary whose units verify
    /// all accepted is `wrong`; with an unaccepted unit it differs; a declared
    /// one is `declared`, never `same`; a test on one side only differs; a
    /// failed build is never `same` and never `wrong`.
    #[test]
    fn a_binary_is_classified_per_test() {
        let base = map(&[("S.a", Passed), ("S.b", Passed), ("S.c", Passed)]);
        let none = BTreeSet::new();
        let r = classify("T", &base, &base, Some(&base), true, &none, Vec::new());
        assert_eq!((r.status, r.identical.len()), ("same", 3));

        let m = map(&[("S.a", Passed), ("S.b", Failed), ("S.c", Passed)]);
        let r = classify("T", &base, &base, Some(&m), true, &none, Vec::new());
        assert_eq!((r.status, r.wrong.len(), r.differ.len()), ("wrong", 1, 0));
        let r = classify("T", &base, &base, Some(&m), true, &none, names(&["u.cpp"]));
        assert_eq!((r.status, r.wrong.len(), r.differ.len()), ("differ", 0, 1));
        let expected: BTreeSet<String> = ["T:S.b".to_owned()].into();
        let r = classify("T", &base, &base, Some(&m), true, &expected, Vec::new());
        assert_eq!((r.status, r.declared.len(), r.wrong.len()), ("declared", 1, 0));
        // Another binary's test of the same name is not declared.
        let r = classify("U", &base, &base, Some(&m), true, &expected, Vec::new());
        assert_eq!(r.status, "wrong");

        // One side only: a test the migrated run lacks, and one it adds.
        let m = map(&[("S.a", Passed), ("S.b", Passed), ("S.new", Passed)]);
        let r = classify("T", &base, &base, Some(&m), true, &none, names(&["u.cpp"]));
        let tests: Vec<&str> = r.differ.iter().map(|d| d.test.as_str()).collect();
        assert_eq!(tests, ["S.c", "S.new"]);
        assert_eq!(r.differ[0].migrated, None);
        assert_eq!(r.differ[1].baseline, None);

        // No report from a built binary: every test differs (wrong on
        // accepted code); a failed build: every test differs, none wrong.
        let r = classify("T", &base, &base, None, true, &none, names(&["u.cpp"]));
        assert_eq!((r.status, r.differ.len()), ("no_report", 3));
        let r = classify("T", &base, &base, None, true, &none, Vec::new());
        assert_eq!((r.status, r.wrong.len()), ("wrong", 3));
        let r = classify("T", &base, &base, None, false, &expected, Vec::new());
        assert_eq!(
            (r.status, r.differ.len(), r.wrong.len(), r.declared.len()),
            ("build_failed", 3, 0, 0)
        );

        // A flake is left out.
        let second = map(&[("S.a", Passed), ("S.b", Passed), ("S.c", Failed)]);
        let r = classify("T", &base, &second, Some(&base), true, &none, Vec::new());
        assert_eq!((r.status, r.flakes.len(), r.identical.len()), ("same", 1, 2));
    }

    /// H-2: what excuses a difference (a unit verify did not accept) and
    /// what does not (accepted, unchanged, not selected).
    #[test]
    fn only_a_unit_verify_did_not_accept_excuses_a_difference() {
        let units: BTreeSet<String> =
            names(&["v.cpp", "o.cpp", "u.cpp", "r.cpp", "i.cpp", "x.cpp"]).into_iter().collect();
        let outcomes: BTreeMap<&str, &str> = [
            ("v.cpp", "verified"),
            ("o.cpp", "verified_by_outcome"),
            ("u.cpp", "unchanged"),
            ("r.cpp", "refused"),
            ("i.cpp", "indeterminate"),
        ]
        .into();
        assert_eq!(unaccepted(&units, &outcomes), ["i.cpp", "r.cpp"]);
    }

    #[test]
    fn a_residue_reader_cannot_be_hidden_by_another_compile_command() {
        let unit = |outcome: &str| MigratedUnit {
            main: "shared.cpp".to_owned(),
            outcome: outcome.to_owned(),
            cause: None,
            frozen: false,
        };
        let closure = BTreeSet::from(["shared.cpp".to_owned()]);
        for units in [
            [unit("verified"), unit("unverified")],
            [unit("unverified"), unit("verified_by_outcome")],
        ] {
            assert_eq!(unaccepted(&closure, &outcomes_by_main(&units)), ["shared.cpp"]);
        }
    }

    fn result(name: &str, status: &'static str) -> BinaryResult {
        let d = Difference { test: "S.a".to_owned(), baseline: Some(Passed), migrated: None };
        BinaryResult {
            name: name.to_owned(),
            status,
            identical: Vec::new(),
            differ: if matches!(status, "differ" | "build_failed") {
                vec![d.clone()]
            } else {
                Vec::new()
            },
            declared: if status == "declared" { vec![d.clone()] } else { Vec::new() },
            wrong: if status == "wrong" { vec![d] } else { Vec::new() },
            flakes: Vec::new(),
            unaccepted: Vec::new(),
        }
    }

    /// H-2 review round 1 F4: a baseline that did not build and run cleanly
    /// is never stored, whatever its key; a clean one is.
    #[test]
    fn only_a_clean_baseline_is_stored() {
        let dir = scratch("h2-store");
        let root = dir.path().join("llvm");
        let tests = names(&["T"]);
        let bins = vec![bin("T", &[("S.a", Passed)])];
        let k = key("commit a", "k1", "m", "c", &["T"]);
        assert!(store_clean(&root, Some(&k), false, &bins).is_none());
        assert_eq!(cache_lookup(&root, &k, &tests), Ok(None));
        assert!(store_clean(&root, None, true, &bins).is_none());
        assert!(store_clean(&root, Some(&k), true, &bins).is_some_and(|r| r.is_ok()));
        assert_eq!(cache_lookup(&root, &k, &tests), Ok(Some(bins)));
    }

    /// H-2 review round 1 F1: the key's corpus part is the fetched commit
    /// and the arguments the baseline side is configured with, its own
    /// directory written as `<side>`.
    #[test]
    fn the_baseline_state_is_the_commit_and_the_side_s_configure() {
        let side = Path::new("/w/one/baseline");
        let fetch = "step fetch\ncommit c1\n";
        let args = names(&["-S", "/w/one/baseline/src", "-DX=1"]);
        let s = baseline_state(fetch, &args, side);
        assert_eq!(
            s,
            "fetch step fetch\nfetch commit c1\nconfigure -S\nconfigure <side>/src\n\
             configure -DX=1\n"
        );
        let elsewhere = names(&["-S", "/w/two/baseline/src", "-DX=1"]);
        assert_eq!(baseline_state(fetch, &elsewhere, Path::new("/w/two/baseline")), s);
        assert_ne!(baseline_state("step fetch\ncommit c2\n", &args, side), s);
        let changed = names(&["-S", "/w/one/baseline/src", "-DX=2"]);
        assert_ne!(baseline_state(fetch, &changed, side), s);
    }

    /// H-2: the run's status, worst first; only `same` and `declared` pass.
    #[test]
    fn the_status_is_the_worst_binary_s() {
        let r = |s: &[&'static str]| s.iter().map(|s| result("T", s)).collect::<Vec<_>>();
        assert_eq!(tests_status(true, true, &r(&["same", "same"]), false), "same");
        assert_eq!(tests_status(true, true, &r(&["same", "declared"]), false), "declared");
        assert_eq!(tests_status(true, true, &r(&["same", "build_failed"]), false), "differ");
        assert_eq!(tests_status(true, true, &r(&["no_report"]), false), "differ");
        assert_eq!(tests_status(true, true, &r(&["differ", "wrong"]), true), "wrong");
        assert_eq!(tests_status(true, true, &r(&["same"]), true), "readonly_edited");
        assert_eq!(tests_status(true, false, &r(&["same"]), false), "not_migrated");
        assert_eq!(tests_status(false, true, &r(&["same"]), false), "baseline_failed");
        assert_eq!(tests_status(true, true, &[], false), "differ");
        assert!(status_passes("same") && status_passes("declared"));
        for s in ["differ", "wrong", "readonly_edited", "not_migrated", "baseline_failed"] {
            assert!(!status_passes(s), "{s}");
        }
    }

    /// H-2 (`spec/edits.md` §2.1): a read-only file must be byte-identical
    /// in the migrated copy; the longest entry decides, so an owned
    /// directory inside a read-only one may change.
    #[test]
    fn read_only_sources_are_byte_identical() {
        let dir = scratch("h2-readonly");
        let (pristine, side) = (dir.path().join("corpus"), dir.path().join("side"));
        for base in [&pristine, &side] {
            fs::create_dir_all(base.join("src/dep/own")).unwrap();
            fs::create_dir_all(base.join("src/app")).unwrap();
            fs::write(base.join("src/dep/a.h"), "a").unwrap();
            fs::write(base.join("src/dep/own/b.h"), "b").unwrap();
            fs::write(base.join("src/app/c.cpp"), "c").unwrap();
            std::os::unix::fs::symlink("a.h", base.join("src/dep/l.h")).unwrap();
        }
        fs::create_dir_all(pristine.join("src/.git")).unwrap();
        let owned = names(&["src", "src/dep/own"]);
        let readonly = names(&["src/dep", "build"]);
        let check = || readonly_changes(&pristine, &side, &owned, &readonly, &[]).unwrap();
        assert!(check().is_empty());
        fs::write(side.join("src/dep/own/b.h"), "B").unwrap();
        fs::write(side.join("src/app/c.cpp"), "C").unwrap();
        assert!(check().is_empty(), "owned files may change");
        fs::write(side.join("src/dep/a.h"), "A").unwrap();
        fs::write(side.join("src/dep/new.h"), "n").unwrap();
        fs::remove_file(side.join("src/dep/l.h")).unwrap();
        std::os::unix::fs::symlink("new.h", side.join("src/dep/l.h")).unwrap();
        assert_eq!(check(), ["src/dep/a.h", "src/dep/l.h", "src/dep/new.h"]);
        fs::remove_file(side.join("src/dep/a.h")).unwrap();
        assert!(check().contains(&"src/dep/a.h".to_owned()), "a removed file changed");
        // `src` itself read-only: everything under it but `.git`.
        let all = readonly_changes(&pristine, &side, &[], &names(&["src"]), &[]).unwrap();
        assert!(all.contains(&"src/app/c.cpp".to_owned()));
        assert!(!all.iter().any(|f| f.starts_with("src/.git")));
    }

    /// H-2: every unit the plan froze is named by the registry's `frozen`.
    #[test]
    fn a_frozen_unit_must_be_declared() {
        let unit = |main: &str, outcome: &str| MigratedUnit {
            main: main.to_owned(),
            outcome: outcome.to_owned(),
            cause: None,
            frozen: false,
        };
        let units = [
            unit("a.cpp", "frozen"),
            unit("b.cpp", "frozen"),
            MigratedUnit { frozen: true, ..unit("c.cpp", "unverified") },
            unit("d.cpp", "verified"),
        ];
        let declared = [Item {
            subject: "a.cpp".to_owned(),
            why: "w".to_owned(),
            until: "u".to_owned(),
            owner: None,
            line: 1,
        }];
        assert_eq!(unlisted_frozen(&units, &declared), ["b.cpp", "c.cpp"]);
        assert!(unlisted_frozen(&units[3..], &[]).is_empty());
    }

    /// H-2: the closures of N binaries from one codemodel, each binary
    /// relative to the build tree.
    #[test]
    fn closures_of_several_binaries() {
        let t = |name: &str, deps: &[&str], src: &[&str]| TargetInfo {
            name: name.to_owned(),
            dependencies: names(deps),
            compiled: names(src),
            artifacts: vec![format!("unittests/{name}")],
            ..Default::default()
        };
        let model: BTreeMap<String, TargetInfo> = [
            ("t#".to_owned(), t("T", &["s#"], &["t.cpp"])),
            ("u#".to_owned(), t("U", &["s#"], &["u.cpp"])),
            ("s#".to_owned(), t("S", &[], &["s.cpp"])),
        ]
        .into();
        let (build, src) = (Path::new("/w/build"), Path::new("/w/src"));
        let cl = closures(&model, build, src, src, &names(&["U", "T"])).unwrap();
        assert_eq!(cl.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["U", "T"]);
        assert_eq!(cl[0].binary, "unittests/U");
        assert_eq!(cl[0].units, names(&["s.cpp", "u.cpp"]).into_iter().collect());
        assert!(closures(&model, build, src, src, &names(&["Nope"])).is_err());
    }

    #[test]
    fn judge_is_met_requires_moved_over_90_and_build_link_tests_clean() {
        assert!(is_met(Some(90.1), BuildStatus::Ok, BuildStatus::Ok, true));
        assert!(!is_met(Some(90.0), BuildStatus::Ok, BuildStatus::Ok, true));
        assert!(!is_met(Some(95.0), BuildStatus::Fail, BuildStatus::Ok, true));
        assert!(!is_met(Some(95.0), BuildStatus::Ok, BuildStatus::Fail, true));
        assert!(!is_met(Some(95.0), BuildStatus::NotBuilt, BuildStatus::NotBuilt, true));
        assert!(!is_met(Some(95.0), BuildStatus::Ok, BuildStatus::Ok, false));
        assert!(!is_met(None, BuildStatus::Ok, BuildStatus::Ok, true));
    }

    #[test]
    fn judge_nothing_built_reports_not_built() {
        let v = JudgeVerdict::from_builds(
            &[],
            JudgeTestCounts { clean: true, ..JudgeTestCounts::default() },
            Some(95.0),
            0,
        );
        assert_eq!(v.build, BuildStatus::NotBuilt);
        assert_eq!(v.link, BuildStatus::NotBuilt);
        assert!(!v.met);
        let j = v.json();
        assert_eq!(j.get("build").and_then(Value::as_str), Some("not_built"));
        assert_eq!(j.get("link").and_then(Value::as_str), Some("not_built"));
    }

    #[test]
    fn judge_moved_pct_reads_point_and_result_shapes() {
        let point = json::parse(br#"{"movers":95,"stayers":5}"#).unwrap();
        assert_eq!(moved_owned_pct_of(&point), Some(95.0));

        let result_doc = json::parse(
            br#"{"target":"t","status":"ok","moved_pct":95.0,
                 "rounds":[{"movers":95,"stayers":5}],"totals":{"total":1}}"#,
        )
        .unwrap();
        assert_eq!(moved_owned_pct_of(&result_doc), Some(95.0));

        let pct_only = json::parse(br#"{"target":"t","moved_pct":92.5}"#).unwrap();
        assert_eq!(moved_owned_pct_of(&pct_only), Some(92.5));

        // WP-636: an image was rejected and all that its reader reads stays.
        // The run ends `base_verified` with a complete plan, and is not met.
        let stayed = json::parse(
            br#"{"target":"t","status":"ok","stop_reason":"base_verified",
                 "plan_state":"complete","rounds":[{"movers":0,"stayers":2}]}"#,
        )
        .unwrap();
        assert_eq!(moved_owned_pct_of(&stayed), Some(0.0));
        assert!(!is_met(moved_owned_pct_of(&stayed), BuildStatus::Ok, BuildStatus::Ok, true));
    }

    #[test]
    fn judge_link_only_failure_is_build_ok_link_fail() {
        let link_fail = (
            support_tests::BuildFailure {
                target: "bin/app".to_owned(),
                first_error: Some("undefined reference".to_owned()),
                is_link: true,
                undefined_symbols: vec!["acme::f()".to_owned()],
            },
            None,
        );
        let compile_fail = (
            support_tests::BuildFailure {
                target: "lib/x.o".to_owned(),
                first_error: Some("error: undeclared".to_owned()),
                is_link: false,
                undefined_symbols: Vec::new(),
            },
            None,
        );
        let link_only = Built { ok: false, failures: vec![link_fail.clone()], ..Built::default() };
        let v = JudgeVerdict::from_builds(
            &[("app".to_owned(), &link_only)],
            JudgeTestCounts { clean: true, ..JudgeTestCounts::default() },
            Some(95.0),
            0,
        );
        assert_eq!(v.build, BuildStatus::Ok, "{v:?}");
        assert_eq!(v.link, BuildStatus::Fail, "{v:?}");
        assert!(!v.met);
        assert_eq!(v.undefined_symbols, vec!["acme::f()".to_owned()]);

        let both = Built { ok: false, failures: vec![compile_fail, link_fail], ..Built::default() };
        let v = JudgeVerdict::from_builds(
            &[("app".to_owned(), &both)],
            JudgeTestCounts { clean: true, ..JudgeTestCounts::default() },
            Some(95.0),
            0,
        );
        assert_eq!(v.build, BuildStatus::Fail, "{v:?}");
        assert_eq!(v.link, BuildStatus::Fail, "{v:?}");
        assert!(!v.met);
    }

    #[test]
    fn judge_slice_closures_drops_subsumed_target() {
        let t = |name: &str, deps: &[&str], src: &[&str]| TargetInfo {
            name: name.to_owned(),
            dependencies: names(deps),
            compiled: names(src),
            artifacts: vec![format!("lib/lib{name}.a")],
            ..Default::default()
        };
        let model: BTreeMap<String, TargetInfo> = [
            ("sup#".to_owned(), t("LLVMSupport", &["dem#"], &["lib/Support/A.cpp"])),
            ("dem#".to_owned(), t("LLVMDemangle", &[], &["lib/Support/B.cpp"])),
        ]
        .into();
        let src = Path::new("/w/src");
        let selected: BTreeSet<String> =
            names(&["lib/Support/A.cpp", "lib/Support/B.cpp"]).into_iter().collect();
        let slice = closure::slice_closures(&model, src, src, &selected).unwrap();
        let got: Vec<&str> = slice.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(got, ["LLVMSupport"]);
    }

    #[test]
    fn judge_slice_closures_follows_link_dependencies() {
        let t = |name: &str, deps: &[&str], src: &[&str]| TargetInfo {
            name: name.to_owned(),
            dependencies: names(deps),
            compiled: names(src),
            artifacts: vec![format!("lib/lib{name}.a")],
            ..Default::default()
        };
        let model: BTreeMap<String, TargetInfo> = [
            ("sup#".to_owned(), t("LLVMSupport", &["dem#"], &["lib/Support/Signals.cpp"])),
            ("dem#".to_owned(), t("LLVMDemangle", &[], &["lib/Demangle/Demangle.cpp"])),
            ("ir#".to_owned(), t("LLVMCore", &["sup#"], &["lib/IR/Value.cpp"])),
        ]
        .into();
        let src = Path::new("/w/src");
        let selected: BTreeSet<String> = names(&["lib/Support/Signals.cpp"]).into_iter().collect();
        let slice = closure::slice_closures(&model, src, src, &selected).unwrap();
        assert_eq!(slice.len(), 1);
        assert_eq!(slice[0].name, "LLVMSupport");
        assert_eq!(slice[0].members, names(&["LLVMDemangle", "LLVMSupport"]));
        assert_eq!(
            slice[0].units,
            names(&["lib/Demangle/Demangle.cpp", "lib/Support/Signals.cpp"]).into_iter().collect()
        );
    }

    /// Hosted-CI-sized `CMake` fixture: runs the single `support_tests::Run`
    /// judge (`copy`, `apply`, `seal`, `configure`, `build`) on a tiny `CMake`
    /// project (`mylib` + `myapp`):
    /// - Failing twin: patch moves `lib.h` declaration while `lib.cpp` is
    ///   unrewritten -> `build=fail`, `link=fail`, `met=false`, error captured,
    ///   shared corpus untouched.
    /// - Passing twin: patch moves `lib.h`, `lib.cpp`, and `app.cpp` ->
    ///   `build=ok`, `link=ok`, `met=true`, shared corpus untouched.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn judge_tiny_cmake_fixture_reports_build_fail_and_passing_twin() {
        let dir = crate::case_scratch::Scratch::in_absolute_test_root_or_temp(
            "xtask-corpus-judge-cmake",
            "",
        )
        .unwrap();
        let root = dir.path();
        let shared = Layout::new(root, "tiny");
        fs::create_dir_all(&shared.src).unwrap();
        let cmake_lists = "\
cmake_minimum_required(VERSION 3.16)
project(tiny CXX)
set(CMAKE_CXX_STANDARD 17)
add_library(mylib STATIC lib.cpp)
add_executable(myapp app.cpp)
target_link_libraries(myapp PRIVATE mylib)
";
        let lib_h = "namespace legacy {\nstruct Partial { int run(); };\n}\n";
        let lib_cpp = "#include \"lib.h\"\nint legacy::Partial::run() { return 0; }\n";
        let app_cpp = "#include \"lib.h\"\nint main() { legacy::Partial p; return p.run(); }\n";
        fs::write(shared.src.join("CMakeLists.txt"), cmake_lists).unwrap();
        fs::write(shared.src.join("lib.h"), lib_h).unwrap();
        fs::write(shared.src.join("lib.cpp"), lib_cpp).unwrap();
        fs::write(shared.src.join("app.cpp"), app_cpp).unwrap();

        let corpus = Corpus {
            name: "tiny".to_owned(),
            kiln: "tiny".to_owned(),
            url: String::new(),
            tag: String::new(),
            source_subdir: None,
            cxx_std: 17,
            build_type: "Debug".to_owned(),
            c_compiler: "clang-19".to_owned(),
            cxx_compiler: "clang++-19".to_owned(),
            configure: Vec::new(),
            generate: Vec::new(),
            expected_unparsed: Vec::new(),
            expected_excluded: Vec::new(),
        };
        let path = std::env::var_os("PATH").unwrap_or_default();
        let tools = Tools::find(&corpus, Some(&path)).unwrap();

        let run_case = |label: &str, patch_text: &str| -> JudgeVerdict {
            let case_dir = root.join(label);
            fs::create_dir_all(&case_dir).unwrap();
            let patch_file = case_dir.join("final.patch");
            fs::write(&patch_file, patch_text).unwrap();
            let migr = Side { dir: case_dir.join("migrated") };
            let runner = Run {
                corpus: &corpus,
                shared: shared.clone(),
                tools: tools.clone(),
                jobs: Jobserver::of_caller(None).unwrap(),
                path: path.clone(),
                work: case_dir.clone(),
                test_timeout: support_tests::DEFAULT_TEST_TIMEOUT,
            };
            let _reaper = Reaper {
                chmod: runner.tools.chmod.clone(),
                sides: vec![migr.clone()],
                kept: None,
                keep: false,
                done: false,
            };
            let start = Instant::now();
            runner.copy(&migr).unwrap();
            runner.apply(&migr, &patch_file, 1, "final.patch").unwrap();
            runner.seal(&migr).unwrap();
            let model = runner.configure(&migr).unwrap();
            let ml = migr.layout();
            let selected: BTreeSet<String> = names(&["app.cpp"]).into_iter().collect();
            let targets =
                closure::slice_closures(&model, &ml.source_dir(&corpus), &ml.src, &selected)
                    .unwrap();
            assert_eq!(targets.len(), 1);
            assert_eq!(targets[0].name, "myapp");
            let built = runner.build(&migr, &targets[0].name, &targets[0].units).unwrap();
            JudgeVerdict::from_builds(
                &[(targets[0].name.clone(), &built)],
                JudgeTestCounts { clean: true, ..JudgeTestCounts::default() },
                Some(95.0),
                support_tests::elapsed_ns(start),
            )
        };

        // Failing twin: lib.h and app.cpp moved to acme, lib.cpp stayed unrewritten.
        let bad_patch = "\
--- lib.h
+++ lib.h
@@ -1,3 +1,3 @@
-namespace legacy {
+namespace acme {
 struct Partial { int run(); };
 }
--- app.cpp
+++ app.cpp
@@ -1,2 +1,2 @@
 #include \"lib.h\"
-int main() { legacy::Partial p; return p.run(); }
+int main() { acme::Partial p; return p.run(); }
";
        let bad = run_case("fail-case", bad_patch);
        assert_eq!(bad.build, BuildStatus::Fail, "unrewritten lib.cpp must fail compile: {bad:?}");
        assert_eq!(
            bad.link,
            BuildStatus::Fail,
            "failed compile must also report link fail: {bad:?}"
        );
        assert!(!bad.met, "failed build must never be met: {bad:?}");
        assert!(!bad.build_errors.is_empty(), "must record first build error: {bad:?}");
        assert_eq!(
            fs::read_to_string(shared.src.join("lib.h")).unwrap(),
            lib_h,
            "shared corpus tree must never be modified"
        );

        // Passing twin: lib.h, lib.cpp, and app.cpp all move together.
        let good_patch = "\
--- lib.h
+++ lib.h
@@ -1,3 +1,3 @@
-namespace legacy {
+namespace acme {
 struct Partial { int run(); };
 }
--- lib.cpp
+++ lib.cpp
@@ -1,2 +1,2 @@
 #include \"lib.h\"
-int legacy::Partial::run() { return 0; }
+int acme::Partial::run() { return 0; }
--- app.cpp
+++ app.cpp
@@ -1,2 +1,2 @@
 #include \"lib.h\"
-int main() { legacy::Partial p; return p.run(); }
+int main() { acme::Partial p; return p.run(); }
";
        let good = run_case("pass-case", good_patch);
        assert_eq!(good.build, BuildStatus::Ok, "passing twin must compile: {good:?}");
        assert_eq!(good.link, BuildStatus::Ok, "passing twin must link: {good:?}");
        assert!(good.met, "passing twin with >90% moved must be met: {good:?}");
        assert!(good.build_errors.is_empty(), "passing twin has no build errors: {good:?}");
        assert_eq!(
            fs::read_to_string(shared.src.join("lib.h")).unwrap(),
            lib_h,
            "shared corpus tree must never be modified"
        );
    }
}
