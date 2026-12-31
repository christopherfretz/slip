//! The round-0 reuse key of `slip migrate run` (`spec/migrate.md` §10, rule R; design
//! 254r2 §1): which stored round-0 shards a run reads and which it maps again, and that
//! no worker of another image adds to a run.
//!
//! Every test drives the one judged pass with the options of [`ONE_PASS`]. Whether round 0
//! was mapped is the number of its run records (`map.0.*`). What a run read is its patch.

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
#[path = "../../../tests/common/executable.rs"]
mod executable;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use slip_exec::store::{Access, Store};
use slip_model::json::{self, Value};
use slip_model::migrate::FactBlob;
use slip_model::{Phase, Plan, RunRecord, Shard};

/// The one pass.
const ONE_PASS: [&str; 6] =
    ["migrate", "run", "--judged-control", "--closed-world", "--outcome-digest", "only"];

fn test_root(name: &str) -> case_scratch::Scratch {
    case_scratch::Scratch::in_test_root_or_temp(&format!("slip-cli-round0-{name}"))
        .unwrap()
        .canonicalized()
        .unwrap()
}

fn slip_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_slip"))
}

fn write_cdb(dir: &Path, files: &[&str]) -> PathBuf {
    let dir_s = dir.to_string_lossy();
    let cc = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let mut entries = Vec::new();
    for f in files {
        let abs = format!("{dir_s}/{f}");
        entries.push(format!(
            "  {{\"directory\": \"{dir_s}\", \"file\": \"{abs}\", \"arguments\": [\"{cc}\", \"-std=c++20\", \"-I{dir_s}\", \"-c\", \"{abs}\"]}}"
        ));
    }
    let db = dir.join("compile_commands.json");
    fs::write(&db, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    db
}

fn slip(args: &[OsString]) -> std::process::Command {
    let mut command = proc::program(slip_bin());
    command.env("SLIP_HARNESS", "1").args(args);
    command
}

fn run_slip(args: &[OsString]) -> (i32, String, String) {
    let out = slip(args).output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The options of the one pass over the database of `root` with the store `store`. The
/// patch goes to [`patch_of`] the store.
fn one_pass(root: &Path, db: &Path, src: &Path, store: &Path, extra: &[&str]) -> Vec<OsString> {
    let mut args: Vec<OsString> = ONE_PASS.map(OsString::from).to_vec();
    args.extend(["--from", "legacy", "--to", "acme", "-j", "2"].map(OsString::from));
    for (flag, path) in [
        ("--db", db),
        ("--owned", src),
        ("--store", store),
        ("--relative-to", root),
        ("--patch", &patch_of(store)),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    args.extend(extra.iter().map(OsString::from));
    args
}

/// Where the patch of a run on `store` goes.
fn patch_of(store: &Path) -> PathBuf {
    store.with_extension("patch")
}

/// Runs the one pass with `args` and gives the patch it publishes.
fn published(args: &[OsString], store: &Path) -> String {
    let _ = fs::remove_file(patch_of(store));
    let (code, out, err) = run_slip(args);
    assert_eq!(code, 0, "stderr:\n{err}\nstdout:\n{out}");
    fs::read_to_string(patch_of(store)).expect("a published patch")
}

// ---------------------------------------------------------------------------
// The round-0 key (design 254r2 §1, class D): a key inside every shard

/// A tree of up to three observers for the round-0 key tests (WP-254 FR3, design 254r2
/// §1): one header declaring `ga`, `gb`, `gc` under `legacy`, and `a.cpp`, `b.cpp`,
/// `c.cpp`, each including it and its own header `<x>.h` (an input that is not the main
/// file, whose content is in the plan), defining one of them and probing an absent
/// `neg_<x>.h` (a negative input). All of it moves.
struct KeyTree {
    root: case_scratch::Scratch,
    db: PathBuf,
    src: PathBuf,
}

impl KeyTree {
    fn new(tag: &str, names: &[&str]) -> KeyTree {
        let root = test_root(tag);
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        let decls: String = names.iter().fold(String::new(), |mut d, n| {
            use std::fmt::Write as _;
            let _ = write!(d, "int g{n}(); ");
            d
        });
        fs::write(src.join("g.h"), format!("#pragma once\nnamespace legacy {{ {decls}}}\n"))
            .unwrap();
        let mut cpps = Vec::new();
        for n in names {
            fs::write(src.join(format!("{n}.cpp")), Self::cpp(n)).unwrap();
            fs::write(src.join(format!("{n}.h")), Self::header(n, "")).unwrap();
            cpps.push(format!("src/{n}.cpp"));
        }
        let refs: Vec<&str> = cpps.iter().map(String::as_str).collect();
        let db = write_cdb(&root, &refs);
        KeyTree { root, db, src }
    }

    fn cpp(n: &str) -> String {
        format!(
            "#include \"src/g.h\"\n#include \"src/{n}.h\"\n#if __has_include(\"neg_{n}.h\")\n#include \"neg_{n}.h\"\n#endif\n\
             namespace legacy {{ int g{n}() {{ return 1; }} }}\n"
        )
    }

    fn header(n: &str, extra: &str) -> String {
        format!("#pragma once\nnamespace legacy {{ int h{n}(); {extra}}}\n")
    }

    fn store(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn args(&self, store: &Path, extra: &[&str]) -> Vec<OsString> {
        one_pass(&self.root, &self.db, &self.src, store, extra)
    }

    /// The patch of a run on `store`.
    fn patch(&self, store: &Path) -> String {
        published(&self.args(store, &[]), store)
    }
}

impl Drop for KeyTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// The only plan of `store` and its observers in plan order (id, main file).
fn plan_of(store_dir: &Path) -> (slip_model::Digest, Vec<(slip_model::Digest, Vec<u8>)>) {
    let mut plans: Vec<PathBuf> = fs::read_dir(store_dir.join("plans"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    assert_eq!(plans.len(), 1, "{plans:?}");
    let path = plans.pop().unwrap();
    let plan = Plan::from_bytes(&fs::read(&path).unwrap()).unwrap();
    let id = slip_model::formats::content_id(&fs::read(&path).unwrap()).unwrap();
    (id, plan.observers.iter().map(|o| (o.id, o.main.path.clone())).collect())
}

/// Rewrites the round-0 shard of `observer` with `edit` (no validation beyond the
/// encoder's: the bytes are what another binary, or a damaged store, would leave).
fn edit_shard(
    store_dir: &Path,
    plan: &slip_model::Digest,
    observer: &slip_model::Digest,
    edit: impl FnOnce(&mut Shard, &Store),
) {
    let store = Store::open(store_dir, Access::Exclusive).expect("open store");
    let bytes = store.read_shard(plan, Phase::Map, 0, observer).unwrap().expect("round-0 shard");
    let mut shard = Shard::from_bytes(&bytes).expect("decode shard");
    edit(&mut shard, &store);
    fs::write(store.shard_path(plan, Phase::Map, 0, observer), shard.to_bytes())
        .expect("overwrite shard");
}

/// Replaces the shard's ownership facts with those of an extractor that takes every
/// declaration for a dependency's: a run that reads them moves nothing, or ends without a
/// patch if only some shards have them. One that maps again moves all.
fn poison_facts(shard: &mut Shard, store: &Store) {
    let facts = shard.facts.as_mut().expect("shard facts");
    let mut blobs = Vec::with_capacity(facts.blobs.len());
    for id in &facts.blobs {
        let mut blob = FactBlob::from_bytes(&fs::read(store.blob_path(id)).unwrap()).unwrap();
        let mut changed = false;
        for row in &mut blob.rows {
            if row.kind == slip_model::migrate::FACT_KIND_OWNERSHIP {
                let mut own = slip_model::migrate::OwnershipFact::from_bytes(&row.payload).unwrap();
                for e in own.entities.iter_mut().chain(own.local.iter_mut()) {
                    changed |= !e.dependency;
                    e.dependency = true;
                }
                if changed {
                    row.payload = own.to_bytes();
                }
            }
        }
        blobs.push(if changed { store.publish_blob(&blob.to_bytes()).unwrap() } else { *id });
    }
    blobs.sort();
    blobs.dedup();
    facts.blobs = blobs;
}

/// Stamps the shard as another slip binary's.
fn restamp_other_tool(shard: &mut Shard) {
    shard.made_by.as_mut().expect("made_by").tool =
        slip_model::hash::content_digest(b"another slip binary");
}

/// The number of round-0 map run records of `plan` in `store_dir`.
fn map_runs(store_dir: &Path, plan: &slip_model::Digest) -> usize {
    let Ok(dir) = fs::read_dir(store_dir.join("runs").join(plan.to_string())) else { return 0 };
    dir.filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("map.0."))
        .count()
}

/// Every map of round 0 in `store_dir`, oldest first: its plan, and the main files of the
/// units it mapped, by name. Read from the run records.
fn maps(store_dir: &Path) -> Vec<(slip_model::Digest, Vec<String>)> {
    let entries = |dir: PathBuf| fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    let mut names = std::collections::BTreeMap::new();
    for plan in entries(store_dir.join("plans")) {
        for o in Plan::from_bytes(&fs::read(plan).unwrap()).unwrap().observers {
            let path = PathBuf::from(String::from_utf8(o.main.path).unwrap());
            names.insert(o.id, path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    let mut maps = Vec::new();
    for path in entries(store_dir.join("runs")).flat_map(entries) {
        if path.file_name().unwrap().to_string_lossy().starts_with("map.0.") {
            let record = RunRecord::from_bytes(&fs::read(path).unwrap()).unwrap();
            let mut units: Vec<_> =
                record.jobs.iter().map(|j| names[&j.observer].clone()).collect();
            units.sort();
            // A unit whose worker crashed has a job for each attempt.
            units.dedup();
            maps.push((record.run.started_unix_ns, record.run.plan, units));
        }
    }
    maps.sort();
    maps.into_iter().map(|(_, plan, units)| (plan, units)).collect()
}

/// The images that made the round-0 shards of `observers`, without repeats.
fn makers(
    store_dir: &Path,
    plan: &slip_model::Digest,
    observers: &[(slip_model::Digest, Vec<u8>)],
) -> Vec<slip_model::Digest> {
    let store = Store::open(store_dir, Access::Shared).expect("open store");
    let maker = |id| {
        let bytes = store.read_shard(plan, Phase::Map, 0, id).unwrap().expect("round-0 shard");
        Shard::from_bytes(&bytes).unwrap().made_by.expect("made_by").tool
    };
    let mut makers: Vec<_> = observers.iter().map(|(id, _)| maker(id)).collect();
    makers.sort();
    makers.dedup();
    makers
}

/// The content digest of the `slip` under test.
fn this_image() -> slip_model::Digest {
    slip_model::hash::content_digest(&fs::read(slip_bin()).unwrap())
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let ty = e.file_type().unwrap();
        let dst = to.join(e.file_name());
        if ty.is_dir() {
            copy_dir(&e.path(), &dst);
        } else if ty.is_file() {
            fs::copy(e.path(), &dst).unwrap();
        }
    }
}

/// Review 254c WA-1 (class D; design 254r2 §1): another binary's shards stay in the
/// store, a run of this binary maps only `a.cpp`, then a full run. The shard the partial
/// run did not map was made by another binary, so the full run maps again.
#[test]
fn survey_store_partial_remap_does_not_reuse_other_binary_shards() {
    let t = KeyTree::new("key-partial", &["a", "b"]);
    let store = t.store("store");
    let seed = t.patch(&store);
    let (plan, observers) = plan_of(&store);
    for (o, _) in &observers {
        edit_shard(&store, &plan, o, |s, st| {
            poison_facts(s, st);
            restamp_other_tool(s);
        });
    }
    let runs = map_runs(&store, &plan);
    // The one pass refuses a part of the plan, but only after its round 0.
    let (code, _, err) = run_slip(&t.args(&store, &["--only", "a.cpp"]));
    assert!(code == 2 && err.contains("closure_gap"), "{code}: {err}");
    assert_eq!(map_runs(&store, &plan), runs + 1, "a.cpp was mapped again");
    assert_eq!(makers(&store, &plan, &observers).len(), 2, "b.cpp's shard is another binary's");
    assert_eq!(t.patch(&store), seed, "b.cpp's facts are not another binary's");
    assert_eq!(map_runs(&store, &plan), runs + 2, "round 0 was mapped again");
    assert_eq!(makers(&store, &plan, &observers), [this_image()]);
}

/// Design 254r2 §1.1 (lifetime): an interrupted map of another binary replaced half
/// the shards and left no other trace. The full run maps again.
#[test]
fn survey_store_interrupted_remap_does_not_reuse_other_binary_shards() {
    let t = KeyTree::new("key-interrupted", &["a", "b"]);
    let store = t.store("store");
    let seed = t.patch(&store);
    let (plan, observers) = plan_of(&store);
    let (o, _) = &observers[0];
    edit_shard(&store, &plan, o, |s, st| {
        poison_facts(s, st);
        restamp_other_tool(s);
    });
    let runs = map_runs(&store, &plan);
    assert_eq!(t.patch(&store), seed, "the half another binary wrote");
    assert_eq!(map_runs(&store, &plan), runs + 1, "round 0 was mapped again");
}

/// Design 254r2 §6 R1 (positive control): the same key reuses round 0; no map run
/// record is added, and a poisoned store under this binary's own key is read as is
/// (the poison reaches the result, so the other tests see a reuse when one happens).
#[test]
fn survey_store_same_key_reuses() {
    let t = KeyTree::new("key-same", &["a", "b"]);
    let store = t.store("store");
    let seed = t.patch(&store);
    let (plan, observers) = plan_of(&store);
    let runs = map_runs(&store, &plan);
    assert_eq!(runs, 1);
    assert_eq!(t.patch(&store), seed, "reuse gives the same patch");
    assert_eq!(map_runs(&store, &plan), runs, "no map run record is added");
    for (o, _) in &observers {
        edit_shard(&store, &plan, o, poison_facts);
    }
    assert_poison_is_read(&t.args(&store, &[]), &store);
    assert_eq!(map_runs(&store, &plan), runs);
}

/// A run on `store`, whose shards are poisoned under this binary's key, reads them.
fn assert_poison_is_read(args: &[OsString], store: &Path) {
    let _ = fs::remove_file(patch_of(store));
    let (_, out, err) = run_slip(args);
    let patch = fs::read_to_string(patch_of(store)).unwrap_or_default();
    assert!(!patch.contains("acme"), "the reused facts are read: {out}{err}{patch}");
}

/// Design 254r2 §1.2: `survey.<plan>.meta` is never read. Absent, in fix round 2's
/// format with a matching digest, or garbage: the same behaviour (a store whose
/// shards another binary made is mapped again; one of this binary's is reused), and
/// the file is gone afterwards.
#[test]
fn survey_store_ignores_meta_file() {
    let t = KeyTree::new("key-meta", &["a", "b"]);
    let store = t.store("store");
    let seed = t.patch(&store);
    let (plan, observers) = plan_of(&store);
    let meta = store.join(format!("survey.{plan}.meta"));
    assert!(!meta.exists(), "a run writes no meta file");
    let exe = fs::read(slip_bin()).unwrap();
    let fr2 = format!(
        "plan={plan}\nfiles={}\nfrom=legacy\nto=acme\nslip=0\nkiln=0\nfact_epoch=2\ntool_digest={}\n",
        slip_model::hash::content_digest(b"files"),
        slip_model::hash::content_digest(&exe)
    );
    for text in [None, Some(fr2.as_str()), Some("\u{0}garbage\nplan=zz\n")] {
        // Another binary's shards: mapped again whatever the meta says.
        for (o, _) in &observers {
            edit_shard(&store, &plan, o, |s, st| {
                poison_facts(s, st);
                restamp_other_tool(s);
            });
        }
        if let Some(text) = text {
            fs::write(&meta, text).unwrap();
        }
        let runs = map_runs(&store, &plan);
        assert_eq!(t.patch(&store), seed, "meta {text:?}");
        assert_eq!(map_runs(&store, &plan), runs + 1, "mapped again ({text:?})");
        assert!(!meta.exists(), "the meta file is removed ({text:?})");
        // This binary's shards: reused whatever the meta says.
        if let Some(text) = text {
            fs::write(&meta, text).unwrap();
        }
        let runs = map_runs(&store, &plan);
        assert_eq!(t.patch(&store), seed, "meta {text:?}");
        assert_eq!(map_runs(&store, &plan), runs, "reused ({text:?})");
        assert!(!meta.exists());
    }
}

/// One way a stored shard's key can stop matching the run (design 254r2 §6 R1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum KeyPart {
    Tool,
    Files,
    From,
    To,
    InputContent,
    NegativeNowExists,
    MissingBlob,
    StatusNotOk,
    ErrorsNonZero,
    NoMadeBy,
    NoFacts,
    NoDigests,
}

impl KeyPart {
    const ALL: [KeyPart; 12] = [
        KeyPart::Tool,
        KeyPart::Files,
        KeyPart::From,
        KeyPart::To,
        KeyPart::InputContent,
        KeyPart::NegativeNowExists,
        KeyPart::MissingBlob,
        KeyPart::StatusNotOk,
        KeyPart::ErrorsNonZero,
        KeyPart::NoMadeBy,
        KeyPart::NoFacts,
        KeyPart::NoDigests,
    ];

    /// Exhaustive name & store-only classification (no `_` arm).
    fn name(self) -> &'static str {
        match self {
            KeyPart::Tool => "Tool",
            KeyPart::Files => "Files",
            KeyPart::From => "From",
            KeyPart::To => "To",
            KeyPart::InputContent => "InputContent",
            KeyPart::NegativeNowExists => "NegativeNowExists",
            KeyPart::MissingBlob => "MissingBlob",
            KeyPart::StatusNotOk => "StatusNotOk",
            KeyPart::ErrorsNonZero => "ErrorsNonZero",
            KeyPart::NoMadeBy => "NoMadeBy",
            KeyPart::NoFacts => "NoFacts",
            KeyPart::NoDigests => "NoDigests",
        }
    }

    fn mutates_source_tree(self) -> bool {
        match self {
            KeyPart::Tool
            | KeyPart::Files
            | KeyPart::From
            | KeyPart::To
            | KeyPart::MissingBlob
            | KeyPart::StatusNotOk
            | KeyPart::ErrorsNonZero
            | KeyPart::NoMadeBy
            | KeyPart::NoFacts
            | KeyPart::NoDigests => false,
            KeyPart::InputContent | KeyPart::NegativeNowExists => true,
        }
    }
}

/// Snapshot of every file under `dir` (sorted by relative path) and its exact
/// bytes, used to verify byte-for-byte source-tree restoration (WP-273 FR1 N-1).
fn snapshot_dir(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(root: &Path, cur: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for entry in fs::read_dir(cur).unwrap() {
            let entry = entry.unwrap();
            let p = entry.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p.strip_prefix(root).unwrap().to_path_buf();
                out.push((rel, fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Snapshot of every directory and file under `dir` (sorted by relative path),
/// used to materialize a once-seeded fixture back to its original path without
/// running `slip migrate run` again (WP-488 F7).
struct TreeSnapshot {
    dirs: Vec<PathBuf>,
    files: Vec<(PathBuf, Vec<u8>)>,
}

impl TreeSnapshot {
    fn capture(root: &Path) -> Self {
        fn walk(
            root: &Path,
            cur: &Path,
            dirs: &mut Vec<PathBuf>,
            files: &mut Vec<(PathBuf, Vec<u8>)>,
        ) {
            for entry in fs::read_dir(cur).unwrap() {
                let entry = entry.unwrap();
                let p = entry.path();
                let rel = p.strip_prefix(root).unwrap().to_path_buf();
                if p.is_dir() {
                    dirs.push(rel);
                    walk(root, &p, dirs, files);
                } else {
                    files.push((rel, fs::read(&p).unwrap()));
                }
            }
        }
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        walk(root, root, &mut dirs, &mut files);
        dirs.sort();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        Self { dirs, files }
    }

    fn materialize(&self, root: &Path) {
        let _ = fs::remove_dir_all(root);
        fs::create_dir_all(root).unwrap();
        for dir in &self.dirs {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for (rel, bytes) in &self.files {
            fs::write(root.join(rel), bytes).unwrap();
        }
    }
}

/// Static paths of a [`SeededKeyMatrix`] materialized on demand at `root_dir`.
struct KeyTreeLayout {
    root_dir: PathBuf,
    db: PathBuf,
    src: PathBuf,
}

impl KeyTreeLayout {
    fn store(&self, name: &str) -> PathBuf {
        self.root_dir.join(name)
    }

    fn args(&self, store: &Path) -> Vec<OsString> {
        one_pass(&self.root_dir, &self.db, &self.src, store, &[])
    }

    fn patch(&self, store: &Path) -> String {
        published(&self.args(store), store)
    }

    /// The patch of a run on a store of its own.
    fn cold(&self) -> String {
        static NEXT_COLD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = NEXT_COLD.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let cold = self.store(&format!("cold-store-{id}"));
        let _ = fs::remove_dir_all(&cold);
        let out = self.patch(&cold);
        fs::remove_dir_all(&cold).unwrap();
        fs::remove_file(patch_of(&cold)).unwrap();
        out
    }
}

/// Seeded, poisoned three-observer fixture for the round-0 key matrix
/// (design 254r2 §1.3, §6 R1; split across named tests in WP-488).
///
/// The expensive seed run runs at most once per process in a
/// [`std::sync::OnceLock`], then its small tree is snapshotted in memory and
/// its scratch directory is dropped immediately. Active tests rematerialize
/// that snapshot on demand at the same canonical `root_dir` via an RAII mount
/// guard and remove `root_dir` when the last active holder finishes, so zero
/// re-seeding happens even at `--test-threads=1` and zero scratch directories
/// survive process exit (WP-488 F6, F7).
struct SeededKeyMatrix {
    tree: KeyTreeLayout,
    snapshot: TreeSnapshot,
    initial_src: Vec<(PathBuf, Vec<u8>)>,
    seeded: PathBuf,
    cold: String,
    plan: slip_model::Digest,
    observers: Vec<(slip_model::Digest, Vec<u8>)>,
    /// The round-0 shard of each observer before the poison.
    clean: Vec<Vec<u8>>,
}

static KEY_MATRIX_SEED_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

fn emit_key_matrix_seed_counts(test_name: &str) {
    let seeds = KEY_MATRIX_SEED_COUNT.load(std::sync::atomic::Ordering::Relaxed);
    let _ = std::io::Write::write_all(
        &mut std::io::stderr(),
        format!("wp488_seeds test={test_name} seeds={seeds}\n").as_bytes(),
    );
}

impl SeededKeyMatrix {
    fn new(tag: &str, seed_counter: &std::sync::atomic::AtomicUsize) -> Self {
        seed_counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tree = KeyTree::new(tag, &["a", "b", "c"]);
        let initial_src = snapshot_dir(&tree.src);
        let seeded = tree.store("seeded");
        let cold = tree.patch(&seeded);
        let (plan, observers) = plan_of(&seeded);
        assert_eq!(map_runs(&seeded, &plan), 1, "seed");
        let clean = {
            let store = Store::open(&seeded, Access::Shared).unwrap();
            let read = |o| store.read_shard(&plan, Phase::Map, 0, o).unwrap().unwrap();
            observers.iter().map(|(o, _)| read(o)).collect()
        };
        for (o, _) in &observers {
            edit_shard(&seeded, &plan, o, poison_facts);
        }
        let snapshot = TreeSnapshot::capture(&tree.root);
        let layout = KeyTreeLayout {
            root_dir: tree.root.path().to_path_buf(),
            db: tree.db.clone(),
            src: tree.src.clone(),
        };
        // Drop `tree` immediately so the `OnceLock` owns no live directory on disk.
        drop(tree);
        Self { tree: layout, snapshot, initial_src, seeded, cold, plan, observers, clean }
    }
}

static KEY_MATRIX_FIXTURE: std::sync::OnceLock<SeededKeyMatrix> = std::sync::OnceLock::new();
static KEY_MATRIX_RW: std::sync::RwLock<()> = std::sync::RwLock::new(());
static KEY_MATRIX_ACTIVE_READERS: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

fn shared_key_matrix() -> &'static SeededKeyMatrix {
    KEY_MATRIX_FIXTURE.get_or_init(|| SeededKeyMatrix::new("key-matrix", &KEY_MATRIX_SEED_COUNT))
}

/// Shared read mount guard for store-only matrix tests: holds `KEY_MATRIX_RW`
/// in read mode so all 30 store-only tests run concurrently; materializes the
/// in-memory snapshot when active readers go `0 -> 1` and removes `root_dir`
/// while holding `KEY_MATRIX_ACTIVE_READERS` (before releasing the read lock)
/// when active readers go `1 -> 0`.
struct StoreMatrixMount {
    fixture: &'static SeededKeyMatrix,
    _read: std::sync::RwLockReadGuard<'static, ()>,
}

impl Drop for StoreMatrixMount {
    fn drop(&mut self) {
        let mut active =
            KEY_MATRIX_ACTIVE_READERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *active -= 1;
        if *active == 0 {
            let _ = fs::remove_dir_all(&self.fixture.tree.root_dir);
        }
    }
}

/// Exclusive write mount guard for tree-mutating matrix tests (`InputContent`,
/// `NegativeNowExists`): holds `KEY_MATRIX_RW` in write mode (guaranteed zero
/// active readers), materializes the in-memory snapshot on entry, and removes
/// `root_dir` on drop before releasing the write lock.
struct TreeMatrixMount {
    fixture: &'static SeededKeyMatrix,
    _write: std::sync::RwLockWriteGuard<'static, ()>,
}

impl Drop for TreeMatrixMount {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.fixture.tree.root_dir);
    }
}

/// Once-per-process shared fixture acquired in read mode for concurrent
/// store-only key-matrix tests (WP-488 F3, F6, F7).
fn acquire_store_key_matrix() -> StoreMatrixMount {
    let fixture = shared_key_matrix();
    let read = KEY_MATRIX_RW.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut active =
        KEY_MATRIX_ACTIVE_READERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if *active == 0 {
        fixture.snapshot.materialize(&fixture.tree.root_dir);
    }
    *active += 1;
    drop(active);
    StoreMatrixMount { fixture, _read: read }
}

/// Same once-per-process shared fixture acquired in exclusive write mode for
/// tree-mutating key-matrix tests (`InputContent` and `NegativeNowExists`,
/// WP-488 F3, F6, F7), so the process seeds only once total (matching `main`)
/// and never leaves a scratch directory on disk after exit.
fn acquire_tree_key_matrix(part: KeyPart) -> TreeMatrixMount {
    assert!(part.mutates_source_tree(), "{part:?} does not mutate the source tree");
    let fixture = shared_key_matrix();
    let write = KEY_MATRIX_RW.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    fixture.snapshot.materialize(&fixture.tree.root_dir);
    TreeMatrixMount { fixture, _write: write }
}

/// Runs one `(part, pos)` cell against `m` (design 254r2 §1.3, §6 R1, class D).
#[allow(clippy::too_many_lines, reason = "the key matrix: every key part at every position")]
fn run_key_matrix_cell(m: &SeededKeyMatrix, part: KeyPart, pos: usize) {
    let t = &m.tree;
    let plan = m.plan;
    let (o, main) = &m.observers[pos];
    let case = format!("{part:?} at observer {pos}");
    let store = t.store(&format!("case-{}-{pos}", part.name()));
    let _ = fs::remove_dir_all(&store);
    copy_dir(&m.seeded, &store);
    // Only the shard that the case makes stale is poisoned: the others are read (WP-1031).
    {
        let store = Store::open(&store, Access::Exclusive).unwrap();
        for (other, (id, _)) in m.observers.iter().enumerate().filter(|(i, _)| *i != pos) {
            fs::write(store.shard_path(&plan, Phase::Map, 0, id), &m.clean[other]).unwrap();
        }
    }
    let stem = Path::new(std::ffi::OsStr::new(std::str::from_utf8(main).unwrap()))
        .file_stem()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let mut created: Option<PathBuf> = None;
    match part {
        KeyPart::Tool => edit_shard(&store, &plan, o, |s, _| restamp_other_tool(s)),
        KeyPart::Files => edit_shard(&store, &plan, o, |s, _| {
            s.made_by.as_mut().unwrap().files = slip_model::hash::content_digest(b"other lists");
        }),
        KeyPart::From => edit_shard(&store, &plan, o, |s, _| {
            s.facts.as_mut().unwrap().rule.from = vec![b"older".to_vec()];
        }),
        KeyPart::To => edit_shard(&store, &plan, o, |s, _| {
            s.facts.as_mut().unwrap().rule.to = vec![b"newer".to_vec()];
        }),
        KeyPart::InputContent => {
            let extra = format!("int x{stem}(); ");
            fs::write(t.src.join(format!("{stem}.h")), KeyTree::header(&stem, &extra)).unwrap();
        }
        KeyPart::NegativeNowExists => {
            let store_h = Store::open(&store, Access::Exclusive).unwrap();
            let bytes = store_h.read_shard(&plan, Phase::Map, 0, o).unwrap().unwrap();
            let shard = Shard::from_bytes(&bytes).unwrap();
            let want = t.src.join(format!("neg_{stem}.h"));
            let negs = shard.negatives.expect("negatives");
            assert!(
                negs.iter().any(|n| n.as_slice() == want.as_os_str().as_encoded_bytes()),
                "{case}: {} is a negative input: {negs:?}",
                want.display()
            );
            fs::write(&want, format!("namespace legacy {{ int n{stem}(); }}\n")).unwrap();
            created = Some(want);
        }
        KeyPart::MissingBlob => {
            let store_h = Store::open(&store, Access::Exclusive).unwrap();
            let bytes = store_h.read_shard(&plan, Phase::Map, 0, o).unwrap().unwrap();
            let shard = Shard::from_bytes(&bytes).unwrap();
            // A blob that no other shard has, so that this shard alone is stale.
            let of = |bytes: &[u8]| Shard::from_bytes(bytes).unwrap().facts.unwrap().blobs;
            let others = m.clean.iter().enumerate().filter(|(i, _)| *i != pos);
            let others: Vec<_> = others.flat_map(|(_, bytes)| of(bytes)).collect();
            let blobs = shard.facts.unwrap().blobs;
            let blob = blobs.iter().find(|b| !others.contains(b)).expect("a blob of its own");
            fs::remove_file(store_h.blob_path(blob)).unwrap();
        }
        KeyPart::StatusNotOk => edit_shard(&store, &plan, o, |s, _| {
            s.outcome = slip_model::Outcome {
                status: slip_model::Status::Diagnosed,
                errors: 1,
                warnings: 0,
                message: "poisoned".to_owned(),
            };
            // Only an `ok` shard may have them. So condition 8 of the rule refuses this
            // shard too, and `survey_key`'s own tests hold the status apart from it.
            s.made_by.as_mut().unwrap().cover_records = None;
            s.digests = None;
            s.names = None;
        }),
        KeyPart::ErrorsNonZero => edit_shard(&store, &plan, o, |s, _| {
            // WP-273 FR1 SF-1: keep `Status::Ok`, `digests`, `names`,
            // `facts`, and `made_by` intact so `survey_key::valid`'s
            // outcome check is unmasked by `NoDigests` (`digests::violation`
            // forbids `digests` when `status != Status::Ok`).
            s.outcome.errors = 1;
        }),
        KeyPart::NoMadeBy => edit_shard(&store, &plan, o, |s, _| s.made_by = None),
        KeyPart::NoFacts => edit_shard(&store, &plan, o, |s, _| {
            s.facts = None;
            s.made_by = None;
        }),
        KeyPart::NoDigests => edit_shard(&store, &plan, o, |s, _| {
            s.digests = None;
            s.names = None;
        }),
    }
    // Store-only mutations leave the source tree unchanged, so their
    // expected patch is the initial `cold` one (WP-273). Every
    // `KeyPart` chooses explicitly (no `_` arm).
    let want = match part {
        KeyPart::Tool
        | KeyPart::Files
        | KeyPart::From
        | KeyPart::To
        | KeyPart::MissingBlob
        | KeyPart::StatusNotOk
        | KeyPart::ErrorsNonZero
        | KeyPart::NoMadeBy
        | KeyPart::NoFacts
        | KeyPart::NoDigests => {
            if matches!(part, KeyPart::Tool) && pos == 0 {
                let control = t.store("control");
                let _ = fs::remove_dir_all(&control);
                copy_dir(&m.seeded, &control);
                assert_poison_is_read(&t.args(&control), &control);
                assert_eq!(map_runs(&control, &plan), 1, "control: the poison is reused");
                fs::remove_dir_all(&control).unwrap();
                assert_eq!(t.cold(), m.cold, "cold is deterministic over an unchanged tree");
            }
            m.cold.clone()
        }
        KeyPart::InputContent | KeyPart::NegativeNowExists => t.cold(),
    };
    let got = t.patch(&store);
    let maps = maps(&store);
    assert_eq!(maps.len(), 2, "{case}: round 0 is mapped again");
    assert_eq!(maps[1], (plan, vec![format!("{stem}.cpp")]), "{case}: the stale unit alone");
    assert_eq!(got, want, "{case}: the run must equal a cold store's");
    if matches!(part, KeyPart::InputContent | KeyPart::NegativeNowExists) {
        assert_ne!(want, m.cold, "{case}: the change reaches the patch");
    }
    // Restore the tree and verify byte-for-byte restoration (WP-273 FR1 N-1).
    if let Some(p) = created {
        fs::remove_file(p).unwrap();
    }
    if matches!(part, KeyPart::InputContent) {
        fs::write(t.src.join(format!("{stem}.h")), KeyTree::header(&stem, "")).unwrap();
    }
    assert_eq!(
        snapshot_dir(&t.src),
        m.initial_src,
        "{case}: source tree must be restored byte-for-byte"
    );
    fs::remove_dir_all(&store).unwrap();
    fs::remove_file(patch_of(&store)).unwrap();
}

fn run_key_matrix_store_case(part: KeyPart, pos: usize, test_name: &str) {
    let started = std::time::Instant::now();
    let mount = acquire_store_key_matrix();
    run_key_matrix_cell(mount.fixture, part, pos);
    emit_key_matrix_seed_counts(test_name);
    let _ = std::io::Write::write_all(
        &mut std::io::stderr(),
        format!("wp488_timing test={test_name} elapsed_s={:.2}\n", started.elapsed().as_secs_f64())
            .as_bytes(),
    );
}

fn run_key_matrix_tree_case(part: KeyPart, pos: usize, test_name: &str) {
    let started = std::time::Instant::now();
    let mount = acquire_tree_key_matrix(part);
    run_key_matrix_cell(mount.fixture, part, pos);
    emit_key_matrix_seed_counts(test_name);
    let _ = std::io::Write::write_all(
        &mut std::io::stderr(),
        format!("wp488_timing test={test_name} elapsed_s={:.2}\n", started.elapsed().as_secs_f64())
            .as_bytes(),
    );
}

/// WP-488 F1: one macro emits both `MATRIX_STORE_CASES` and the 30 store-only
/// `#[test]` functions (10 `KeyPart`s × 3 observers) so
/// `survey_store_key_matrix_covers_all_key_parts` reads the exact list the
/// tests execute.
macro_rules! key_matrix_store_tests {
    ($($name:ident => ($part:expr, $pos:expr)),+ $(,)?) => {
        const MATRIX_STORE_CASES: &[(KeyPart, usize)] = &[$(($part, $pos)),+];
        $(
            #[test]
            fn $name() {
                run_key_matrix_store_case($part, $pos, stringify!($name));
            }
        )+
    };
}

/// WP-488 F1: one macro emits both `MATRIX_TREE_CASES` and the 6 tree-mutating
/// `#[test]` functions (2 `KeyPart`s × 3 observers) so
/// `survey_store_key_matrix_covers_all_key_parts` reads the exact list the
/// tests execute.
macro_rules! key_matrix_tree_tests {
    ($($name:ident => ($part:expr, $pos:expr)),+ $(,)?) => {
        const MATRIX_TREE_CASES: &[(KeyPart, usize)] = &[$(($part, $pos)),+];
        $(
            #[test]
            fn $name() {
                run_key_matrix_tree_case($part, $pos, stringify!($name));
            }
        )+
    };
}

key_matrix_store_tests! {
    survey_store_key_matrix_store_tool_obs_0 => (KeyPart::Tool, 0),
    survey_store_key_matrix_store_tool_obs_1 => (KeyPart::Tool, 1),
    survey_store_key_matrix_store_tool_obs_2 => (KeyPart::Tool, 2),
    survey_store_key_matrix_store_files_obs_0 => (KeyPart::Files, 0),
    survey_store_key_matrix_store_files_obs_1 => (KeyPart::Files, 1),
    survey_store_key_matrix_store_files_obs_2 => (KeyPart::Files, 2),
    survey_store_key_matrix_store_from_obs_0 => (KeyPart::From, 0),
    survey_store_key_matrix_store_from_obs_1 => (KeyPart::From, 1),
    survey_store_key_matrix_store_from_obs_2 => (KeyPart::From, 2),
    survey_store_key_matrix_store_to_obs_0 => (KeyPart::To, 0),
    survey_store_key_matrix_store_to_obs_1 => (KeyPart::To, 1),
    survey_store_key_matrix_store_to_obs_2 => (KeyPart::To, 2),
    survey_store_key_matrix_store_missing_blob_obs_0 => (KeyPart::MissingBlob, 0),
    survey_store_key_matrix_store_missing_blob_obs_1 => (KeyPart::MissingBlob, 1),
    survey_store_key_matrix_store_missing_blob_obs_2 => (KeyPart::MissingBlob, 2),
    survey_store_key_matrix_store_status_not_ok_obs_0 => (KeyPart::StatusNotOk, 0),
    survey_store_key_matrix_store_status_not_ok_obs_1 => (KeyPart::StatusNotOk, 1),
    survey_store_key_matrix_store_status_not_ok_obs_2 => (KeyPart::StatusNotOk, 2),
    survey_store_key_matrix_store_errors_non_zero_obs_0 => (KeyPart::ErrorsNonZero, 0),
    survey_store_key_matrix_store_errors_non_zero_obs_1 => (KeyPart::ErrorsNonZero, 1),
    survey_store_key_matrix_store_errors_non_zero_obs_2 => (KeyPart::ErrorsNonZero, 2),
    survey_store_key_matrix_store_no_made_by_obs_0 => (KeyPart::NoMadeBy, 0),
    survey_store_key_matrix_store_no_made_by_obs_1 => (KeyPart::NoMadeBy, 1),
    survey_store_key_matrix_store_no_made_by_obs_2 => (KeyPart::NoMadeBy, 2),
    survey_store_key_matrix_store_no_facts_obs_0 => (KeyPart::NoFacts, 0),
    survey_store_key_matrix_store_no_facts_obs_1 => (KeyPart::NoFacts, 1),
    survey_store_key_matrix_store_no_facts_obs_2 => (KeyPart::NoFacts, 2),
    survey_store_key_matrix_store_no_digests_obs_0 => (KeyPart::NoDigests, 0),
    survey_store_key_matrix_store_no_digests_obs_1 => (KeyPart::NoDigests, 1),
    survey_store_key_matrix_store_no_digests_obs_2 => (KeyPart::NoDigests, 2),
}

key_matrix_tree_tests! {
    survey_store_key_matrix_tree_input_content_obs_0 => (KeyPart::InputContent, 0),
    survey_store_key_matrix_tree_input_content_obs_1 => (KeyPart::InputContent, 1),
    survey_store_key_matrix_tree_input_content_obs_2 => (KeyPart::InputContent, 2),
    survey_store_key_matrix_tree_negative_now_exists_obs_0 => (KeyPart::NegativeNowExists, 0),
    survey_store_key_matrix_tree_negative_now_exists_obs_1 => (KeyPart::NegativeNowExists, 1),
    survey_store_key_matrix_tree_negative_now_exists_obs_2 => (KeyPart::NegativeNowExists, 2),
}

fn probe_all_key_matrix_fixtures(test_name: &str) {
    let mount = acquire_store_key_matrix();
    assert_eq!(mount.fixture.observers.len(), 3);
    assert!(mount.fixture.tree.src.is_dir());
    assert!(mount.fixture.seeded.is_dir());
    drop(mount);
    for part in [KeyPart::InputContent, KeyPart::NegativeNowExists] {
        let mount = acquire_tree_key_matrix(part);
        assert_eq!(mount.fixture.observers.len(), 3);
        assert!(mount.fixture.tree.src.is_dir());
        assert!(mount.fixture.seeded.is_dir());
    }
    emit_key_matrix_seed_counts(test_name);
}

/// First sequential fixture probe (used by
/// `survey_store_key_matrix_leaves_no_scratch_dirs` at `--test-threads=1` to
/// prove once-per-process seeding and zero scratch leak, WP-488 F6, F7).
#[test]
fn survey_store_key_matrix_store_fixture_probe_a() {
    probe_all_key_matrix_fixtures("survey_store_key_matrix_store_fixture_probe_a");
}

/// Second sequential fixture probe: runs with zero overlap after `_probe_a`
/// under `--test-threads=1`, proving the shared fixture never re-seeds and
/// rematerializes cleanly on demand (WP-488 F7).
#[test]
fn survey_store_key_matrix_store_fixture_probe_b() {
    probe_all_key_matrix_fixtures("survey_store_key_matrix_store_fixture_probe_b");
}

/// WP-488 F6 & F7: running both sequential fixture probes in a child
/// `round0_key` process at `--test-threads=1` (zero overlap between tests)
/// seeds the key-matrix fixture at most once per process (exact count 1) and
/// leaves no `slip-cli-round0-key-matrix-*` directory in `SLIP_TEST_ROOT` after
/// process exit.
#[test]
fn survey_store_key_matrix_leaves_no_scratch_dirs() {
    let scratch = test_root("key-matrix-hygiene");
    let child_root = scratch.path().join("child-root");
    fs::create_dir_all(&child_root).unwrap();
    let exe = std::env::current_exe().unwrap();
    let out = proc::program(&exe)
        .env("SLIP_TEST_ROOT", &child_root)
        .args(["survey_store_key_matrix_store_fixture_probe_", "--test-threads=1", "--nocapture"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "child fixture probes failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let mut seen_probes = std::collections::BTreeSet::new();
    for line in stderr.lines() {
        let Some(rest) = line.strip_prefix("wp488_seeds ") else { continue };
        let mut test_name = "";
        let mut seeds = None;
        for tok in rest.split_whitespace() {
            if let Some(v) = tok.strip_prefix("test=") {
                test_name = v;
            } else if let Some(v) = tok.strip_prefix("seeds=") {
                seeds = v.parse::<usize>().ok();
            }
        }
        assert!(!test_name.is_empty(), "malformed wp488_seeds line `{line}` in stderr:\n{stderr}");
        let seeds = seeds.expect("seed count");
        assert_eq!(
            seeds, 1,
            "fixture re-seeded under --test-threads=1 at {test_name}: seeds={seeds} (expected 1)"
        );
        seen_probes.insert(test_name.to_owned());
    }
    assert_eq!(
        seen_probes,
        std::collections::BTreeSet::from([
            "survey_store_key_matrix_store_fixture_probe_a".to_owned(),
            "survey_store_key_matrix_store_fixture_probe_b".to_owned(),
        ]),
        "expected both sequential fixture probes to run:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let survivors: Vec<String> = fs::read_dir(&child_root)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("slip-cli-round0-key-matrix-"))
        .collect();
    assert!(survivors.is_empty(), "key-matrix fixture roots survived process exit: {survivors:?}");
}

/// WP-488: the union of the split `survey_store_key_matrix_*` tests covers
/// every `KeyPart` × observer position exactly once, with store-only and
/// tree-mutating groups cleanly separated.
#[test]
fn survey_store_key_matrix_covers_all_key_parts() {
    let mut seen_cells = std::collections::BTreeSet::new();
    for &(part, pos) in MATRIX_STORE_CASES {
        assert!(
            !part.mutates_source_tree(),
            "{part:?} mutates the source tree and must not share the read-only fixture"
        );
        assert!(
            seen_cells.insert((part, pos)),
            "{part:?} at observer {pos} appears in more than one matrix test"
        );
    }
    for &(part, pos) in MATRIX_TREE_CASES {
        assert!(
            part.mutates_source_tree(),
            "{part:?} does not mutate the source tree and belongs in MATRIX_STORE_CASES"
        );
        assert!(
            seen_cells.insert((part, pos)),
            "{part:?} at observer {pos} appears in more than one matrix test"
        );
    }
    let mut expected_cells = std::collections::BTreeSet::new();
    for part in KeyPart::ALL {
        for pos in 0..3 {
            expected_cells.insert((part, pos));
        }
    }
    assert_eq!(
        seen_cells, expected_cells,
        "split matrix tests must cover every (KeyPart, observer_pos) cell exactly once"
    );
    let mut cases: Vec<String> =
        seen_cells.iter().map(|(part, pos)| format!("{}:{pos}", part.name())).collect();
    cases.sort();
    let digest = slip_model::hash::content_digest(cases.join("\n").as_bytes());
    eprintln!("survey_store_key_matrix cases={} digest={digest}", cases.len());
    assert_eq!(cases.len(), 36);
}

/// WP-482 item A: a worker launched from a different binary (or a binary
/// replaced on disk mid-run) refuses a coordinator's `(dev, ino, digest)` hint
/// when its own `/proc/self/exe` has a different `(dev, ino)`, hashes itself
/// locally instead, and produces a shard stamped with its own digest rather
/// than the coordinator's — so the coordinator detects `"workers ran another
/// slip binary"` and never reuses a stale store made by another binary.
#[cfg(target_os = "linux")]
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "runs end-to-end distinct-binary worker and stale-store reuse checks"
)]
fn wp482_different_worker_binary_and_stale_store_are_refused() {
    use std::os::unix::fs::MetadataExt as _;

    use slip_exec::admission::Config;
    use slip_exec::jobserver::Pool;
    use slip_exec::pool::{self, JobExtra, Options, WorkerCommand};
    use slip_exec::process::ProcSampler;
    use slip_exec::worker::ImageIdentity;
    use slip_model::transform::Ownership;

    let root = test_root("wp482-other-bin");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("a.cpp"), "namespace legacy { int f() { return 1; } }\n").unwrap();
    let db = write_cdb(&src, &["a.cpp"]);
    let store_dir = root.join("store");

    // 1. Seed the store with `slip_bin()` to get the plan and observer id.
    let args = one_pass(&root, &db, &src, &store_dir, &[]);
    let seed = published(&args, &store_dir);
    let (plan_id, observers) = plan_of(&store_dir);
    assert_eq!(observers.len(), 1);
    let obs_id = observers[0].0;

    let orig_path = slip_bin();
    let orig_meta = fs::metadata(&orig_path).unwrap();
    let orig_bytes = fs::read(&orig_path).unwrap();
    let orig_digest = slip_model::hash::content_digest(&orig_bytes);

    // Confirm `slip_bin()` stamped the round-0 shard with its own digest.
    let store = Store::open(&store_dir, Access::Exclusive).unwrap();
    let shard_orig =
        Shard::from_bytes(&store.read_shard(&plan_id, Phase::Map, 0, &obs_id).unwrap().unwrap())
            .unwrap();
    assert_eq!(shard_orig.made_by.expect("made_by").tool, orig_digest);

    // 2. Create a distinct executable `slip_other` (different inode and digest:
    //    ELF ignores a trailing byte, while BLAKE3 and `(dev, ino)` both change).
    let other_path = root.join("slip_other");
    let mut other_bytes = orig_bytes;
    other_bytes.push(0);
    executable::write_executable(&other_path, &other_bytes).unwrap();
    let other_digest = slip_model::hash::content_digest(&other_bytes);
    assert_ne!(other_digest, orig_digest);

    // 3. Drive `slip_other __worker` while sending `orig_path`'s `(dev, ino, digest)`
    //    as `ToWorker::Image` (simulating a worker running another binary or a
    //    binary replaced on disk mid-run). `slip_other` MUST reject the hint and
    //    hash itself locally, stamping `other_digest` instead of `orig_digest`.
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    let ownership =
        Ownership { owned: vec![src.to_str().unwrap().as_bytes().to_vec()], readonly: vec![] };
    let files_id = store.publish_blob(&ownership.to_bytes()).unwrap();
    let extra = JobExtra { transform: None, post: None, files: Some(files_id), base_image: None };
    let mut opts = Options::new(1, Config::with_budget(0));
    opts.image_identity =
        Some(ImageIdentity { dev: orig_meta.dev(), ino: orig_meta.ino(), digest: orig_digest });
    let worker = WorkerCommand {
        program: other_path.clone(),
        args: vec![
            "__worker".into(),
            "--worker-jobs".into(),
            "1".into(),
            "--worker-stack".into(),
            (64u64 << 20).to_string().into(),
            "--survey-from".into(),
            "legacy".into(),
            "--survey-to".into(),
            "acme".into(),
            "--survey-cover-records".into(),
            "--closed-world-declared".into(),
        ],
        env_remove: vec![],
    };
    let tokens = Pool::none().with_jobs(1);
    let summary = pool::run_with(
        &store,
        &plan_id,
        &plan.observers,
        Phase::Map,
        0,
        &extra,
        &worker,
        &opts,
        &tokens,
        &ProcSampler,
    )
    .unwrap();
    assert_eq!(summary.statuses[slip_model::Status::Ok as usize], 1);
    let shard_other =
        Shard::from_bytes(&store.read_shard(&plan_id, Phase::Map, 0, &obs_id).unwrap().unwrap())
            .unwrap();
    assert_eq!(
        shard_other.made_by.expect("made_by").tool,
        other_digest,
        "worker from another binary must reject coordinator's (dev, ino) hint and hash locally"
    );
    drop(store);

    // 4. Stale store made by `slip_other` must NOT be reused by `slip_bin()`
    //    (even if a bogus environment variable is set).
    let runs_before = map_runs(&store_dir, &plan_id);
    let as_own = root.join("as-own");
    copy_dir(&store_dir, &as_own);
    let out = slip(&args).env("SLIP_IMAGE_DIGEST", other_digest.to_string()).output().unwrap();
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        map_runs(&store_dir, &plan_id),
        runs_before + 1,
        "stale shard from another binary must be remapped, not reused"
    );
    let store = Store::open(&store_dir, Access::Shared).unwrap();
    let shard_remapped =
        Shard::from_bytes(&store.read_shard(&plan_id, Phase::Map, 0, &obs_id).unwrap().unwrap())
            .unwrap();
    assert_eq!(shard_remapped.made_by.expect("made_by").tool, orig_digest);

    // 5. Control: nothing but the image made that shard stale.
    edit_shard(&as_own, &plan_id, &obs_id, |s, _| s.made_by.as_mut().unwrap().tool = orig_digest);
    assert_eq!(published(&one_pass(&root, &db, &src, &as_own, &[]), &as_own), seed);
    assert_eq!(map_runs(&as_own, &plan_id), runs_before, "the same shard as this binary's");
}

/// WP-482 item A (F4): in `migrate run` on Linux, the coordinator hashes
/// its own executable exactly once and every worker accepts the `(dev, ino)`
/// hint and performs 0 local image hashes. Kills removing `options.image_identity`
/// in `migrate_survey::run_survey_pool`.
#[cfg(target_os = "linux")]
#[test]
fn wp482_the_run_hashes_once_in_coordinator_zero_in_workers() {
    let t = KeyTree::new("wp482-survey-hash-counts", &["a", "b"]);
    let store = t.store("store");
    let log_dir = t.root.join("hash-log");
    fs::create_dir_all(&log_dir).unwrap();
    let args = t.args(&store, &[]);
    let out = slip(&args).env("SLIP_IMAGE_HASH_LOG", &log_dir).output().unwrap();
    assert!(
        out.status.success(),
        "migrate run failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let mut coord_counts = Vec::new();
    let mut worker_counts = Vec::new();
    for entry in fs::read_dir(&log_dir).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        let count: usize = fs::read_to_string(entry.path()).unwrap().trim().parse().unwrap();
        if name.starts_with("coordinator.") {
            coord_counts.push(count);
        } else if name.starts_with("worker.") {
            worker_counts.push(count);
        }
    }
    assert_eq!(coord_counts, vec![1], "coordinator must hash its image exactly once");
    assert!(
        worker_counts.len() >= 2,
        "expected >= 2 worker processes for 2 observers, got {worker_counts:?}"
    );
    assert!(
        worker_counts.iter().all(|&c| c == 0),
        "every worker of the run must take the hint it is given (0 local hashes), got {worker_counts:?}"
    );
}

/// WP-482 item A (F6): a run whose workers execute a
/// different binary (or one replaced on disk) is refused with the exact
/// `OtherTool` diagnostic ("migrate survey: workers ran another slip binary").
/// Kills removing the `Stale::Tool => Err(MapGateError::OtherTool { .. })` gate.
#[test]
fn wp482_different_worker_binary_is_refused_with_diagnostic() {
    // The run is made in this process, and it needs the variable of the harness: so the
    // test runs itself once more with it.
    let name = "wp482_different_worker_binary_is_refused_with_diagnostic";
    if std::env::var_os("SLIP_HARNESS").is_none_or(|v| v != "1") {
        let mut again = proc::program(std::env::current_exe().unwrap());
        let out = again.env("SLIP_HARNESS", "1").args(["--exact", name]).output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
        return;
    }
    let t = KeyTree::new("wp482-other-worker-refused", &["a"]);
    let store = t.store("store");
    let other_bin = t.root.join("slip_other");
    let mut other_bytes = fs::read(slip_bin()).unwrap();
    other_bytes.extend_from_slice(b"\0wp482-different-worker");
    executable::write_executable(&other_bin, &other_bytes).unwrap();

    // Also exercise atomic replacement at a live path while the original inode
    // stays pinned (binary replaced on disk mid-run).
    let live_bin = t.root.join("slip_live");
    executable::copy_executable(&slip_bin(), &live_bin).unwrap();
    let _pinned = fs::File::open(&live_bin).unwrap();
    fs::rename(&other_bin, &live_bin).unwrap();

    let raw_args = t.args(&store, &[]);
    let inv = slip_cli::args::parse(&raw_args).expect("parse the arguments");
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = slip_cli::commands::dispatch_with_worker_program(inv, live_bin, &mut out, &mut err);
    let stderr = String::from_utf8_lossy(&err);
    assert_eq!(
        code,
        std::process::ExitCode::from(slip_cli::status::INPUT),
        "expected INPUT refusal, got {code:?}; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("migrate survey: workers ran another slip binary"),
        "expected OtherTool diagnostic, got:\n{stderr}"
    );
    assert!(
        stderr.contains("was made by another image"),
        "expected image mismatch detail, got:\n{stderr}"
    );
}

// ---------------------------------------------------------------------------
// Files that are generated, or in no list (WP-254, OWN-G; design 195-Ka §11 A3)

/// Whether Clang accepts `text` at the place of `tu` under `root`.
fn clang_syntax_only(root: &Path, tu: &Path) {
    let out = oracle::oracle()
        .compile()
        .arg("-std=c++20")
        .arg("-fsyntax-only")
        .arg(format!("-I{}", root.display()))
        .arg(tu)
        .output()
        .expect("run clang++-19");
    assert!(
        out.status.success(),
        "clang++-19 rejected {}:\n{}",
        tu.display(),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The units that stay in the plan of the run on `store`, as `<reason> <name>`.
fn stayers(store: &Path) -> Vec<String> {
    let text = fs::read_to_string(store.join("stay-explain.1")).unwrap();
    let stay = |line: &str| {
        let fields: Vec<_> = line.split('\t').collect();
        format!("{} {}", fields[0], fields[2])
    };
    let mut stayers: Vec<_> = text.lines().map(stay).collect();
    stayers.sort();
    stayers
}

/// A file in no list that declares under `--from` is an input error that names it, also
/// if it is right beside `compile_commands.json`: the database's directory is no exception.
#[test]
fn own_g_unlisted_file_declaring_under_root_is_input_error() {
    let root = test_root("own-g-unlisted");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let generated = root.join("abi-breaking.h");
    fs::write(&generated, "namespace legacy { extern int DisableABIBreakingChecks; }\n").unwrap();
    fs::write(
        src.join("ABIBreak.cpp"),
        "#include \"abi-breaking.h\"\nnamespace legacy { int DisableABIBreakingChecks = 0; }\n",
    )
    .unwrap();
    let db = write_cdb(&root, &["src/ABIBreak.cpp"]);
    assert_eq!(db.parent(), generated.parent());
    let store = root.join("store");
    let (code, out, err) = run_slip(&one_pass(&root, &db, &src, &store, &[]));
    assert_eq!(code, 2, "stdout:\n{out}\nstderr:\n{err}");
    assert!(err.contains(&*generated.to_string_lossy()), "the error names the file: {err}");
    assert!(err.contains("--unlisted-readonly"), "{err}");
    assert!(!patch_of(&store).exists());
}

/// The `abi-breaking.h` shape: the units that a read-only generated file opens the root
/// for stay (S1), and the unit beside them moves.
#[test]
fn own_g_a_generated_header_that_opens_the_root_stays() {
    let root = test_root("own-g-s1");
    let [src, build] = ["src", "build"].map(|dir| root.join(dir));
    for dir in [&src, &build] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(
        build.join("abi-breaking.h"),
        "namespace legacy {
extern int DisableABIBreakingChecks;
__attribute__((visibility(\"hidden\"))) inline int *VerifyDisableABIBreakingChecks = &DisableABIBreakingChecks;
}
",
    )
    .unwrap();
    let tu = src.join("ABIBreak.cpp");
    let text = "#include \"build/abi-breaking.h\"
namespace legacy {
int DisableABIBreakingChecks = 0;
int moved() { return 1; }
}
";
    fs::write(&tu, text).unwrap();
    clang_syntax_only(&root, &tu);
    let db = write_cdb(&root, &["src/ABIBreak.cpp"]);
    let store = root.join("store");
    let lists = ["--readonly", build.to_str().unwrap()];
    let patch = published(&one_pass(&root, &db, &src, &store, &lists), &store);
    assert_eq!(
        stayers(&store),
        ["S1 legacy::DisableABIBreakingChecks", "S1 legacy::VerifyDisableABIBreakingChecks"]
    );
    assert_eq!(
        patch,
        "--- src/ABIBreak.cpp
+++ src/ABIBreak.cpp
@@ -1,5 +1,5 @@
 #include \"build/abi-breaking.h\"
-namespace legacy {
-int DisableABIBreakingChecks = 0;
+namespace acme {
+} namespace legacy { int DisableABIBreakingChecks = 0; } namespace acme {
 int moved() { return 1; }
 }
"
    );
    let post = text.replacen("legacy", "acme", 1).replace(
        "int DisableABIBreakingChecks = 0;",
        "} namespace legacy { int DisableABIBreakingChecks = 0; } namespace acme {",
    );
    fs::write(&tu, post).unwrap();
    clang_syntax_only(&root, &tu);
}

/// An owned generated fragment included inside an owned block moves with the block.
#[test]
fn own_g_fragment_in_owned_block_moves() {
    let root = test_root("own-g-fragment");
    let [src, gen_dir] = ["src", "gen"].map(|dir| root.join(dir));
    for dir in [&src, &gen_dir] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(gen_dir.join("frag.inc"), "inline int frag_val() { return 42; }\n").unwrap();
    let tu = src.join("a.cpp");
    let text = "namespace legacy {
#include \"gen/frag.inc\"
}
int main() { return legacy::frag_val(); }
";
    fs::write(&tu, text).unwrap();
    clang_syntax_only(&root, &tu);
    let db = write_cdb(&root, &["src/a.cpp"]);
    let store = root.join("store");
    let lists = ["--owned", gen_dir.to_str().unwrap()];
    let patch = published(&one_pass(&root, &db, &src, &store, &lists), &store);
    assert_eq!(stayers(&store), [""; 0]);
    assert_eq!(
        patch,
        "--- src/a.cpp
+++ src/a.cpp
@@ -1,4 +1,4 @@
-namespace legacy {
+namespace acme {
 #include \"gen/frag.inc\"
 }
-int main() { return legacy::frag_val(); }
+int main() { return acme::frag_val(); }
"
    );
    fs::write(&tu, text.replace("legacy", "acme")).unwrap();
    clang_syntax_only(&root, &tu);
}

/// The same fragment in a read-only folder: what it declares stays (S1), and the block is
/// split round the line that includes it. What the block declares itself moves.
#[test]
fn own_g_read_only_fragment_in_owned_block_stays() {
    let root = test_root("own-g-fragment-readonly");
    let [src, gen_dir] = ["src", "gen"].map(|dir| root.join(dir));
    for dir in [&src, &gen_dir] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(gen_dir.join("frag.inc"), "inline int frag_val() { return 42; }\n").unwrap();
    let tu = src.join("a.cpp");
    let text = "namespace legacy {
#include \"gen/frag.inc\"
int moved() { return 1; }
}
int main() { return legacy::frag_val() + legacy::moved(); }
";
    fs::write(&tu, text).unwrap();
    clang_syntax_only(&root, &tu);
    let db = write_cdb(&root, &["src/a.cpp"]);
    let store = root.join("store");
    let lists = ["--readonly", gen_dir.to_str().unwrap()];
    let patch = published(&one_pass(&root, &db, &src, &store, &lists), &store);
    assert_eq!(stayers(&store), ["S1 legacy::frag_val()"]);
    assert_eq!(
        patch,
        "--- src/a.cpp
+++ src/a.cpp
@@ -1,5 +1,13 @@
-namespace legacy {
+namespace acme {
+
+} namespace legacy {
+
+#line 2
 #include \"gen/frag.inc\"
+
+} namespace acme {
+
+#line 3
 int moved() { return 1; }
 }
-int main() { return legacy::frag_val() + legacy::moved(); }
+int main() { return legacy::frag_val() + acme::moved(); }
"
    );
    let post = "namespace acme {

} namespace legacy {

#line 2
#include \"gen/frag.inc\"

} namespace acme {

#line 3
int moved() { return 1; }
}
int main() { return legacy::frag_val() + acme::moved(); }
";
    fs::write(&tu, post).unwrap();
    clang_syntax_only(&root, &tu);
}

/// The longest entry wins, also if it is given as a symbolic link into another entry: a
/// read-only directory inside the owned one gives S1, the rest of that one moves.
#[test]
fn own_g_longest_entry_readonly_inside_owned() {
    let root = test_root("own-g-longest");
    let [src, build, link] = ["src", "build", "deps_link"].map(|dir| root.join(dir));
    let deps = build.join("_deps");
    for dir in [&src, &deps] {
        fs::create_dir_all(dir).unwrap();
    }
    std::os::unix::fs::symlink(&deps, &link).unwrap();
    fs::write(build.join("gen.h"), "namespace legacy { inline int GenVal = 1; }\n").unwrap();
    fs::write(deps.join("third.h"), "namespace legacy { inline int DepVal = 2; }\n").unwrap();
    fs::write(
        src.join("a.cpp"),
        "#include \"build/gen.h\"\n#include \"build/_deps/third.h\"\n\
         namespace legacy { int f() { return GenVal + DepVal; } }\n",
    )
    .unwrap();
    let db = write_cdb(&root, &["src/a.cpp"]);
    let store = root.join("store");
    let lists = ["--owned", build.to_str().unwrap(), "--readonly", link.to_str().unwrap()];
    let patch = published(&one_pass(&root, &db, &src, &store, &lists), &store);
    assert_eq!(stayers(&store), ["S1 legacy::DepVal"]);
    let moved = "namespace acme { int f() { return GenVal + ::legacy::DepVal; } }\n";
    let header = "namespace acme { inline int GenVal = 1; }\n";
    for line in [moved, header] {
        assert!(patch.contains(&format!("+{line}")), "{patch}");
    }
    fs::write(build.join("gen.h"), header).unwrap();
    let tu = src.join("a.cpp");
    let includes = "#include \"build/gen.h\"\n#include \"build/_deps/third.h\"\n";
    fs::write(&tu, format!("{includes}{moved}")).unwrap();
    clang_syntax_only(&root, &tu);
}

/// The facts are raw, so the policy is no part of the key: a run with another one reads
/// the stored shards, and its result is that of the policy.
#[test]
fn survey_store_reuses_under_another_policy() {
    let t = KeyTree::new("key-policy", &["a", "b"]);
    let store = t.store("store");
    let seed = t.patch(&store);
    let (plan, _) = plan_of(&store);
    let steps = t.root.join("steps");
    fs::write(&steps, "stay legacy::ga()\n").unwrap();
    let args = t.args(&store, &["--policy", steps.to_str().unwrap()]);
    let patch = published(&args, &store);
    assert_eq!(map_runs(&store, &plan), 1, "no map run record is added");
    assert_eq!(stayers(&store), ["S3 legacy::ga()"]);
    assert!(seed.contains("+++ src/a.cpp\n") && !patch.contains("+++ src/a.cpp\n"), "{patch}");
    assert!(patch.contains("+++ src/b.cpp\n"), "{patch}");
}

/// A line of the policy that is no entry ends the run before anything is mapped.
#[test]
fn an_unknown_policy_entry_is_an_input_error() {
    let t = KeyTree::new("policy-unknown", &["a"]);
    let store = t.store("store");
    let steps = t.root.join("steps");
    fs::write(&steps, "stay-namespace legacy::sub1\n").unwrap();
    let (code, out, err) = run_slip(&t.args(&store, &["--policy", steps.to_str().unwrap()]));
    assert_eq!(code, 3, "{out}{err}");
    assert!(err.contains("policy: stay-namespace legacy::sub1: unknown entry"), "{err}");
    assert!(!store.join("runs").exists() && !patch_of(&store).exists());
}

/// WP-4730: a substitution whose lookup by argument finds nothing has a route set too, a
/// complete and empty one. Round 0 reads both observers, and both move.
#[test]
fn wp4730_failed_alias_adl_has_its_route_set() {
    let root = test_root("failed-alias-adl-route");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let source = "template<class T> T* arg();
template<class T> using adl_result = decltype(resolve(arg<T>()));
template<class...> using void_t = void;
template<class T, class = void> struct has_result { static constexpr bool value = false; };
template<class T> struct has_result<T, void_t<adl_result<T>>> {
    static constexpr bool value = true;
};
";
    for (file, declaration, check) in [
        ("missing.cpp", "", "!has_result<legacy::S>::value"),
        ("found.cpp", "int resolve(S*);", "has_result<legacy::S>::value"),
    ] {
        let text = format!(
            "namespace legacy {{ struct S {{}}; {declaration} }}\n{source}\nstatic_assert({check});\n"
        );
        let path = src.join(file);
        fs::write(&path, text.replace("legacy", "acme")).unwrap();
        clang_syntax_only(&root, &path);
        fs::write(&path, text).unwrap();
        clang_syntax_only(&root, &path);
    }
    let db = write_cdb(&root, &["src/missing.cpp", "src/found.cpp"]);
    let store = root.join("store");
    let patch = published(&one_pass(&root, &db, &src, &store, &[]), &store);
    assert_eq!(stayers(&store), [""; 0]);
    for check in ["+static_assert(!has_result<acme::S>", "+static_assert(has_result<acme::S>"] {
        assert!(patch.contains(check), "{patch}");
    }
}

/// `spec/migrate.md` §10.1, item 2: the worker of round 0 writes the counters of the
/// facts it published. One pass over the directive table, and the bytes of the kind 29
/// rows as they stand in the store.
#[test]
fn round0_shard_counters() {
    let t = KeyTree::new("counters", &["a"]);
    let store = t.store("s");
    let _ = t.patch(&store);
    let (plan, obs) = plan_of(&store);
    let s = Store::open(&store, Access::Shared).unwrap();
    let bytes = s.read_shard(&plan, Phase::Map, 0, &obs[0].0).unwrap().unwrap();
    let shard = Shard::from_bytes(&bytes).unwrap();
    let get = |n: &str| shard.counters.iter().find(|c| c.name == n).map(|c| c.value);
    assert_eq!(get("m4.s0.directive_table_passes"), Some(1));
    assert!(get("m4.s0.fact_bytes").is_some_and(|v| v > 0));
    let owned: usize = shard
        .facts
        .as_ref()
        .unwrap()
        .blobs
        .iter()
        .map(|id| FactBlob::from_bytes(&s.read_blob(id).unwrap().unwrap()).unwrap())
        .filter_map(|b| b.row(slip_model::migrate::FACT_KIND_OWNED_REFS).map(<[u8]>::len))
        .sum();
    assert!(owned > 0);
    assert_eq!(get("m4.survey.owned_refs_bytes"), Some(owned as u64));
}

// ---------------------------------------------------------------------------
// WP-1031: only the units whose stored shard is stale are mapped again

/// What a run leaves for its user: the exit code, standard output, the patch and every file
/// of the rounds directory (with the list), and the summary. Without the measured times and
/// memory, and without the log.
#[derive(Debug, PartialEq)]
struct Left {
    code: i32,
    out: String,
    files: Vec<(PathBuf, String)>,
}

impl Left {
    fn list(&self) -> Option<&str> {
        let list = self.files.iter().find(|(path, _)| path.ends_with("conflicts.json"));
        list.map(|(_, text)| text.as_str())
    }

    fn patch(&self) -> Option<&str> {
        let patch = self.files.iter().find(|(path, _)| path.ends_with("final.patch"));
        patch.map(|(_, text)| text.as_str())
    }
}

/// `value` without what is measured.
fn unmeasured(value: &Value) -> Value {
    const MEASURED: [&str; 5] =
        ["wall_ns", "verify_cpu_ns", "peak_rss_max", "peak_rss_sum", "seconds"];
    match value {
        Value::Array(items) => Value::Array(items.iter().map(unmeasured).collect()),
        Value::Object(fields) => {
            let kept = fields.iter().filter(|(name, _)| !MEASURED.contains(&name.as_str()));
            Value::Object(kept.map(|(name, value)| (name.clone(), unmeasured(value))).collect())
        }
        other => other.clone(),
    }
}

const FOUR: [&str; 4] = ["a", "b", "c", "d"];
const ALL_FOUR: [&str; 4] = ["a.cpp", "b.cpp", "c.cpp", "d.cpp"];

impl KeyTree {
    /// One pass on `store` with its outputs, and its standard error. The outputs of every
    /// run go to the same place, since the list names it.
    fn run_to(&self, store: &Path, to: &str) -> (Left, String) {
        let out = self.root.join("out");
        let _ = fs::remove_dir_all(&out);
        fs::create_dir_all(&out).unwrap();
        let mut args = self.args(store, &[]);
        for (flag, value) in [("--patch", out.join("final.patch")), ("--to", to.into())] {
            let at = args.iter().position(|a| a == flag).unwrap();
            args[at + 1] = value.into();
        }
        args.extend(["--summary".into(), out.join("summary.json").into()]);
        args.extend(["--rounds-dir".into(), out.join("rounds").into()]);
        let (code, said, err) = run_slip(&args);
        let mut files = Vec::new();
        for (path, bytes) in snapshot_dir(&out) {
            if path.ends_with("run.log") || path.ends_with("run-times.json") {
                continue;
            }
            let text = if path.extension().is_some_and(|e| e == "json") {
                json::write_pretty(&unmeasured(&json::parse(&bytes).unwrap())).unwrap()
            } else {
                String::from_utf8(bytes).unwrap()
            };
            files.push((path, text));
        }
        assert!(files.iter().any(|(path, _)| path.ends_with("summary.json")), "{err}");
        (Left { code, out: said, files }, err)
    }

    /// One pass on `store`, which maps exactly `mapped` in round 0 (no map if it is empty)
    /// and leaves what a run on an empty store leaves. Gives that and its standard error.
    #[track_caller]
    fn maps_only(&self, store: &Path, to: &str, mapped: &[&str]) -> (Left, String) {
        let (cold, _) = self.cold(&self.store("empty"), to);
        self.maps_as(store, to, mapped, &cold)
    }

    /// One pass on `store` without anything in it, which maps every unit. Gives what it
    /// leaves and its standard error.
    #[track_caller]
    fn cold(&self, store: &Path, to: &str) -> (Left, String) {
        let _ = fs::remove_dir_all(store);
        let (cold, said) = self.run_to(store, to);
        assert_eq!(maps(store)[0].1, ALL_FOUR, "{said}");
        assert!(!said.contains("stale round-0"), "a cold store has nothing stale: {said}");
        (cold, said)
    }

    /// [`Self::maps_only`] with `cold`, what a run on an empty store left over the same
    /// sources (WP-1057): they did not change since.
    #[track_caller]
    fn maps_as(&self, store: &Path, to: &str, mapped: &[&str], cold: &Left) -> (Left, String) {
        let before = maps(store).len();
        let (warm, err) = self.run_to(store, to);
        let new: Vec<_> = maps(store).split_off(before).into_iter().map(|(_, m)| m).collect();
        let want: Vec<_> = if mapped.is_empty() { vec![] } else { vec![mapped.to_vec()] };
        assert_eq!(new, want, "{err}");
        assert_eq!(warm, *cold);
        (warm, err)
    }

    fn append(&self, file: &str, text: &str) {
        let path = self.src.join(file);
        fs::write(&path, fs::read_to_string(&path).unwrap() + text).unwrap();
    }
}

/// A file that one unit reads is changed: that unit is mapped, and the others are not.
#[test]
fn wp1031_a_changed_file_of_one_unit_maps_that_unit_alone() {
    let t = KeyTree::new("one-changed", &FOUR);
    let store = t.store("store");
    let (first, _) = t.run_to(&store, "acme");
    assert_eq!(first.code, 0, "{first:?}");
    t.append("c.h", "namespace legacy { int added(); }\n");
    let (then, err) = t.maps_only(&store, "acme", &["c.cpp"]);
    assert_eq!(then.code, 0, "{err}");
    assert_ne!(then.patch(), first.patch(), "the change reaches the patch");
    let line = format!(
        "slip: migrate survey: 1 stale round-0 shard(s), first {}: input {} changed; \
         1 of 4 units are mapped again\n",
        t.src.join("c.cpp").display(),
        t.src.join("c.h").display()
    );
    assert!(err.contains(&line), "{err}");
}

/// A header that two of the units read is changed: these two are mapped.
#[test]
fn wp1031_a_changed_header_maps_its_readers_alone() {
    let t = KeyTree::new("two-changed", &FOUR);
    fs::write(t.src.join("pair.h"), "#pragma once\nnamespace legacy { int pair(); }\n").unwrap();
    for header in ["b.h", "d.h"] {
        t.append(header, "#include \"src/pair.h\"\n");
    }
    let store = t.store("store");
    let (first, _) = t.run_to(&store, "acme");
    t.append("pair.h", "namespace legacy { int added(); }\n");
    let (then, err) = t.maps_only(&store, "acme", &["b.cpp", "d.cpp"]);
    assert_eq!((first.code, then.code), (0, 0), "{err}");
    assert_ne!(then.patch(), first.patch(), "the change reaches the patch");
    assert!(err.contains("2 stale round-0 shard(s), first"), "{err}");
    assert!(err.contains("; 2 of 4 units are mapped again\n"), "{err}");
}

/// A unit that cannot be read has no shard that can be taken again. Each run maps it, and
/// it alone. One that the front end refuses is the one item of the list both times, and
/// so is one with an error: the run goes on without that unit and lists it (WP-1028).
#[test]
fn wp1031_a_unit_that_does_not_parse_is_mapped_again_alone() {
    // The case of WP-1007: a lookup that is not whole.
    let refused = "namespace legacy { struct Node { void f() {} void f() const {} }; }\n\
        namespace legacy { int check(int); }\n\
        template<class T> int check(void (T::*)()) { return 7; }\n\
        int k() { return check(&legacy::Node::f); }\n";
    for (tag, text, lists) in
        [("refused", refused, true), ("diagnosed", "int broken = nothing;\n", true)]
    {
        let t = KeyTree::new(&format!("unparsed-{tag}"), &FOUR);
        t.append("b.cpp", text);
        let store = t.store("store");
        let (first, _) = t.cold(&store, "acme");
        assert_eq!(first.code, 1, "{tag}: {first:?}");
        for _ in 0..2 {
            let (_, err) = t.maps_as(&store, "acme", &["b.cpp"], &first);
            assert!(err.contains("the shard is not ok; 1 of 4 units are mapped again\n"), "{err}");
        }
        assert_eq!(first.list().is_some(), lists, "{tag}: {first:?}");
        if let Some(list) = first.list() {
            let list = json::parse(list.as_bytes()).unwrap();
            assert_eq!(list.get("items").unwrap().as_array().unwrap().len(), 1, "{list:?}");
        }
    }
}

/// Nothing is stale: no map. Every shard is stale, by another image or another rule: all
/// units are mapped.
#[test]
fn wp1031_nothing_stale_maps_none_and_everything_stale_maps_all() {
    let t = KeyTree::new("none-or-all", &FOUR);
    let store = t.store("store");
    let (first, _) = t.cold(&store, "acme");
    let (_, err) = t.maps_as(&store, "acme", &[], &first);
    assert!(!err.contains("mapped again"), "{err}");
    let (plan, observers) = plan_of(&store);
    for (o, _) in &observers {
        edit_shard(&store, &plan, o, |s, st| {
            poison_facts(s, st);
            restamp_other_tool(s);
        });
    }
    let (_, err) = t.maps_as(&store, "acme", &ALL_FOUR, &first);
    assert!(err.contains("4 stale round-0 shard(s), first"), "{err}");
    assert!(err.contains("another slip binary; 4 of 4 units are mapped again\n"), "{err}");
    let (_, err) = t.maps_only(&store, "other", &ALL_FOUR);
    assert!(err.contains("another rule; 4 of 4 units are mapped again\n"), "{err}");
}

/// A unit without a shard is mapped, and the text does not count it as stale.
#[test]
fn wp1031_a_removed_shard_is_mapped_and_not_counted_as_stale() {
    let t = KeyTree::new("removed", &FOUR);
    let store = t.store("store");
    let (first, _) = t.cold(&store, "acme");
    let (plan, observers) = plan_of(&store);
    let remove = |main: &str| {
        let (id, _) = observers.iter().find(|(_, path)| path.ends_with(main.as_bytes())).unwrap();
        let open = Store::open(&store, Access::Exclusive).unwrap();
        fs::remove_file(open.shard_path(&plan, Phase::Map, 0, id)).unwrap();
    };
    remove("/c.cpp");
    let (_, err) = t.maps_as(&store, "acme", &["c.cpp"], &first);
    assert!(!err.contains("stale round-0"), "{err}");
    // Beside a stale one: one is counted, two are mapped.
    remove("/a.cpp");
    t.append("d.h", "namespace legacy { int added(); }\n");
    let (_, err) = t.maps_only(&store, "acme", &["a.cpp", "d.cpp"]);
    assert!(err.contains("1 stale round-0 shard(s), first"), "{err}");
    assert!(err.contains("; 2 of 4 units are mapped again\n"), "{err}");
}

/// The limit: the plan holds the content of each main file, and the shards lie under the id
/// of the plan. So a changed main file leads to a place without shards, and all units are
/// mapped. A unit that takes shards from another plan turns this test.
#[test]
fn wp1031_a_changed_main_file_is_another_plan_and_maps_all() {
    let t = KeyTree::new("main-changed", &FOUR);
    let store = t.store("store");
    t.run_to(&store, "acme");
    t.append("b.cpp", "// changed\n");
    let (_, err) = t.maps_only(&store, "acme", &ALL_FOUR);
    assert!(!err.contains("stale round-0"), "{err}");
    let maps = maps(&store);
    assert_ne!(maps[0].0, maps[1].0, "another plan");
}

/// Makes `link` a symbolic link to `target`, whatever was there.
fn relink(target: &str, link: &Path) {
    let _ = fs::remove_file(link);
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// Four units, of which `a.cpp` reads `dep/<path>`. `dep/v1` and `dep/v2` each have a
/// `cfg.h`, and what `a.cpp` declares depends on which of the two it reads.
fn configured(tag: &str, path: &str) -> KeyTree {
    let t = KeyTree::new(tag, &FOUR);
    for (version, value) in [("v1", 0), ("v2", 1)] {
        let dir = t.root.join("dep").join(version);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("cfg.h"), format!("#define HAVE_X {value}\n")).unwrap();
    }
    let text = "#if HAVE_X\nnamespace legacy { int only() { return 2; } }\n\
        int u = legacy::only();\n#endif\n";
    t.append("a.cpp", &format!("#include \"dep/{path}\"\n{text}"));
    t
}

/// `link` in `dep` led to `first` and then leads to `second`, both unchanged. The unit
/// that reads through it is mapped: beside another stale one, and alone.
#[track_caller]
fn a_retarget_maps_the_reader(tag: &str, path: &str, link: &str, first: &str, second: &str) {
    let t = configured(tag, path);
    let link = t.root.join("dep").join(link);
    relink(first, &link);
    let [alone, beside] = ["alone", "beside"].map(|name| t.store(name));
    let (before, err) = t.run_to(&alone, "acme");
    assert_eq!(before.code, 0, "{err}");
    copy_dir(&alone, &beside);
    relink(second, &link);
    for (store, mapped) in [(alone, &["a.cpp"][..]), (beside, &["a.cpp", "b.cpp"])] {
        if mapped.contains(&"b.cpp") {
            t.append("b.h", "namespace legacy { int added(); }\n");
        }
        let (then, err) = t.maps_only(&store, "acme", mapped);
        assert_eq!(then.code, 0, "{err}");
        assert!(then.patch().unwrap().contains("+int u = acme::only();"), "{then:?}");
        let dep = t.root.join("dep");
        let why = format!(
            "{} now leads to {}, not to {}; {} of 4 units are mapped again\n",
            dep.join(path).display(),
            dep.join("v2/cfg.h").display(),
            dep.join("v1/cfg.h").display(),
            mapped.len()
        );
        assert!(err.contains(&why), "{err}");
        // The new shard is of this survey.
        t.maps_as(&store, "acme", &[], &then);
    }
}

/// `spec/landed/migrate/WP-1031.md` §1: a link to a header leads to another file.
#[test]
fn wp1031_a_retargeted_header_link_maps_its_reader() {
    a_retarget_maps_the_reader("file-link", "cfg.h", "cfg.h", "v1/cfg.h", "v2/cfg.h");
}

/// The same with a link to the directory of the header.
#[test]
fn wp1031_a_retargeted_directory_link_maps_its_reader() {
    a_retarget_maps_the_reader("dir-link", "cur/cfg.h", "cur", "v1", "v2");
}

/// The control: a link that is written again and leads to the same file makes nothing
/// stale, also if its text is another.
#[test]
fn wp1031_a_link_that_leads_to_the_same_file_maps_none() {
    let t = configured("same-target", "cur/cfg.h");
    let link = t.root.join("dep/cur");
    relink("v2", &link);
    let store = t.store("store");
    let (first, _) = t.cold(&store, "acme");
    relink("v2", &link);
    let (_, same) = t.maps_as(&store, "acme", &[], &first);
    relink("../dep/v2", &link);
    let (_, other) = t.maps_only(&store, "acme", &[]);
    for err in [same, other] {
        assert!(!err.contains("mapped again"), "{err}");
    }
}

/// `spec/landed/migrate/WP-1031.md` §1: a link on the way to a header leads to a directory
/// without it. The place that was found is no file now, and the unit is mapped.
#[test]
fn wp1031_a_link_that_leads_to_no_file_maps_its_reader() {
    let t = configured("no-file", "v1/cfg.h");
    fs::create_dir_all(t.root.join("dep/v3")).unwrap();
    let link = t.root.join("dep/cur");
    relink("v1", &link);
    t.append(
        "a.cpp",
        "#if !__has_include(\"dep/cur/cfg.h\")\nnamespace legacy { int gone() { return 3; } }\n\
         int g = legacy::gone();\n#endif\n",
    );
    let store = t.store("store");
    let (first, err) = t.run_to(&store, "acme");
    assert_eq!(first.code, 0, "{err}");
    relink("v3", &link);
    let (then, err) = t.maps_only(&store, "acme", &["a.cpp"]);
    assert_eq!(then.code, 0, "{err}");
    assert!(err.contains("now leads to no file"), "{err}");
    assert!(then.patch().unwrap().contains("+int g = acme::gone();"), "{then:?}");
}

/// The bytes of every file read are the same, and yet a map reads other files: a header
/// becomes a link to its copy, a link leads to a hard link of its old target, and two
/// headers become one file.
#[test]
fn wp1031_the_same_bytes_in_another_file_map_the_reader() {
    type Change = fn(&Path);
    let text = "#pragma once\nnamespace legacy { int same(); }\n";
    let cases: [(&str, Change, &str); 3] = [
        ("copy", |src| relink("two.h", &src.join("one.h")), "one.h now leads to"),
        (
            "hard-link",
            |src| {
                fs::hard_link(src.join("one.h"), src.join("three.h")).unwrap();
                relink("three.h", &src.join("link.h"));
            },
            "link.h now leads to",
        ),
        (
            "merged",
            |src| {
                fs::remove_file(src.join("two.h")).unwrap();
                fs::hard_link(src.join("one.h"), src.join("two.h")).unwrap();
            },
            "two.h are one file now, and were two",
        ),
    ];
    for (tag, change, why) in cases {
        let t = KeyTree::new(&format!("same-bytes-{tag}"), &FOUR);
        for header in ["one.h", "two.h"] {
            fs::write(t.src.join(header), text).unwrap();
        }
        relink("one.h", &t.src.join("link.h"));
        let reads = match tag {
            "copy" => "#include \"src/one.h\"\n",
            "hard-link" => "#include \"src/link.h\"\n",
            _ => "#include \"src/one.h\"\n#include \"src/two.h\"\n",
        };
        t.append("a.h", reads);
        let store = t.store("store");
        let (first, err) = t.run_to(&store, "acme");
        assert_eq!(first.code, 0, "{tag}: {err}");
        change(&t.src);
        let (_, err) = t.maps_only(&store, "acme", &["a.cpp"]);
        assert!(err.contains(why), "{tag}: {err}");
    }
}

/// The limit of what a shard says about its lookups (`spec/landed/migrate/WP-1031.md` §5).
/// The front end drops an `-I` directory that is also an `-isystem` one, and the shard has
/// no place in it. So a link that was such a duplicate and then leads to another directory
/// is not seen: the shard is taken, and the run ends, where one on an empty store
/// publishes. A shard that has the dropped directory turns this test.
#[test]
fn wp1031_a_dropped_search_directory_that_leads_elsewhere_is_not_seen() {
    let t = configured("dropped-dir", "v1/cfg.h");
    let main = t.src.join("a.cpp");
    let text = fs::read_to_string(&main).unwrap();
    fs::write(&main, text.replace("\"dep/v1/cfg.h\"", "<cfg.h>")).unwrap();
    let dep = t.root.join("dep");
    relink("v1", &dep.join("cur"));
    let db = fs::read_to_string(&t.db).unwrap();
    let dirs = format!("\"-I{0}/cur\", \"-isystem\", \"{0}/v1\", \"-c\"", dep.display());
    fs::write(&t.db, db.replace("\"-c\"", &dirs)).unwrap();
    let store = t.store("store");
    let (first, err) = t.run_to(&store, "acme");
    assert_eq!(first.code, 0, "{err}");
    relink("v2", &dep.join("cur"));
    let (code, _, err) = run_slip(&t.args(&store, &[]));
    assert_eq!((code, maps(&store).len()), (3, 1), "{err}");
    assert!(err.contains("basis_stale"), "{err}");
    let (cold, err) = t.run_to(&t.store("empty"), "acme");
    assert_eq!(cold.code, 0, "{err}");
    assert!(cold.patch().unwrap().contains("+int u = acme::only();"), "{cold:?}");
}
