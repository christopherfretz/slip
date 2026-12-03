//! Review-254d probes (local, not for merge): class D (a cache key that does not cover its
//! producer) with a REAL second binary (a copy of `slip` with bytes appended, so its
//! image digest differs and it spawns itself as the worker), not a forged `made_by`; and
//! a compile-command change.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use slip_exec::store::{Access, Store};
use slip_model::json;
use slip_model::{Phase, Plan, Shard};

fn test_root(name: &str) -> PathBuf {
    let base = std::env::var_os("SLIP_TEST_ROOT").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join(format!("zz254d-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    slip_spelling::real_path(&dir).unwrap()
}

fn write_cdb(dir: &Path, files: &[&str], extra: &str) -> PathBuf {
    let dir_s = dir.to_string_lossy();
    let mut entries = Vec::new();
    for f in files {
        let abs = format!("{dir_s}/{f}");
        let extra = if extra.is_empty() { String::new() } else { format!("\"{extra}\", ") };
        entries.push(format!(
            "  {{\"directory\": \"{dir_s}\", \"file\": \"{abs}\", \"arguments\": [\"c++\", \"-std=c++20\", {extra}\"-I{dir_s}\", \"-c\", \"{abs}\"]}}"
        ));
    }
    let db = dir.join("compile_commands.json");
    fs::write(&db, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    db
}

fn run_bin(bin: &Path, args: &[OsString]) -> (i32, String, String) {
    let out = Command::new(bin).args(args).output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn counts(bin: &Path, args: &[OsString]) -> (u64, u64) {
    let (c, o, e) = run_bin(bin, args);
    assert_eq!(c, 0, "{e}\n{o}");
    let r = json::parse(o.as_bytes()).expect("json");
    let n = |k: &str| r.get("stay_set").and_then(|s| s.get(k)).and_then(json::Value::as_u64).unwrap();
    (n("s1_dependency"), n("s1g_generated"))
}

fn plan_of(store_dir: &Path) -> (slip_model::Digest, Vec<slip_model::Digest>) {
    let path = fs::read_dir(store_dir.join("plans")).unwrap().filter_map(Result::ok).map(|e| e.path()).next().unwrap();
    let plan = Plan::from_bytes(&fs::read(&path).unwrap()).unwrap();
    let id = slip_model::formats::content_id(&fs::read(&path).unwrap()).unwrap();
    (id, plan.observers.iter().map(|o| o.id).collect())
}

/// Poisons the facts (rebuilt-root entities as dependencies), keeping `made_by` as the
/// writer left it: what the store holds if the writing binary's extractor differed.
fn poison(store_dir: &Path) {
    let (plan, obs) = plan_of(store_dir);
    let store = Store::open(store_dir, Access::Exclusive).expect("open store");
    for o in obs {
        let Some(bytes) = store.read_shard(&plan, Phase::Map, 0, &o).unwrap() else { continue };
        let mut shard = Shard::from_bytes(&bytes).unwrap();
        let facts = shard.facts.as_mut().unwrap();
        let mut blobs = Vec::new();
        for id in &facts.blobs {
            let mut blob =
                slip_model::migrate::FactBlob::from_bytes(&fs::read(store.blob_path(id)).unwrap()).unwrap();
            let mut changed = false;
            for row in &mut blob.rows {
                if row.kind == slip_model::migrate::FACT_KIND_OWNERSHIP {
                    let mut own = slip_model::migrate::OwnershipFact::from_bytes(&row.payload).unwrap();
                    for e in own.entities.iter_mut().chain(own.local.iter_mut()) {
                        if e.rebuilt_opening {
                            e.rebuilt_opening = false;
                            e.dependency = true;
                            changed = true;
                        }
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
        fs::write(store.shard_path(&plan, Phase::Map, 0, &o), shard.to_bytes()).unwrap();
    }
}

fn tools(store_dir: &Path) -> Vec<Option<slip_model::Digest>> {
    let (plan, obs) = plan_of(store_dir);
    let store = Store::open(store_dir, Access::Shared).expect("open store");
    obs.iter()
        .map(|o| {
            store
                .read_shard(&plan, Phase::Map, 0, o)
                .unwrap()
                .and_then(|b| Shard::from_bytes(&b).ok())
                .and_then(|s| s.made_by.map(|m| m.tool))
        })
        .collect()
}

struct Tree {
    root: PathBuf,
    base: Vec<OsString>,
}

fn tree(name: &str) -> Tree {
    let root = test_root(name);
    let (src, build, store_dir) = (root.join("src"), root.join("build"), root.join("store"));
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&build).unwrap();
    fs::write(build.join("g.h"), "#pragma once\nnamespace legacy { int ga(); int gb(); }\n").unwrap();
    fs::write(
        src.join("a.cpp"),
        "#ifndef NO_GEN\n#include \"build/g.h\"\n#endif\nnamespace legacy { int ga() { return 1; } }\n",
    )
    .unwrap();
    fs::write(
        src.join("b.cpp"),
        "#ifndef NO_GEN\n#include \"build/g.h\"\n#endif\nnamespace legacy { int gb() { return 2; } }\n",
    )
    .unwrap();
    let db = write_cdb(&root, &["src/a.cpp", "src/b.cpp"], "");
    let base: Vec<OsString> = vec![
        "migrate".into(),
        "survey".into(),
        "--db".into(),
        db.into(),
        "--from".into(),
        "legacy".into(),
        "--to".into(),
        "acme".into(),
        "--owned".into(),
        src.into(),
        "--rebuilt".into(),
        build.into(),
        "--store".into(),
        store_dir.into(),
        "--format".into(),
        "json".into(),
    ];
    Tree { root, base }
}

/// A real second binary: `slip` with bytes appended (still runs; another image digest).
fn other_binary(root: &Path, tag: &[u8]) -> PathBuf {
    let x = root.join("slip-x");
    let mut bytes = fs::read(env!("CARGO_BIN_EXE_slip")).unwrap();
    bytes.extend_from_slice(tag);
    fs::write(&x, bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&x, fs::Permissions::from_mode(0o755)).unwrap();
    }
    x
}

#[test]
fn zz_review254d_real_binary_swap_between_runs() {
    let t = tree("swap");
    let me = PathBuf::from(env!("CARGO_BIN_EXE_slip"));
    let x = other_binary(&t.root, b"\nzz254d-other-binary\n");
    let store = t.root.join("store");
    assert_eq!(counts(&x, &t.base), (0, 2), "seed by X");
    let tx = tools(&store);
    poison(&store);
    let full = counts(&me, &t.base);
    let tm = tools(&store);
    eprintln!("ZZ254D swap: X tools {tx:?}; after real run {tm:?}; (S1,S1g) = {full:?}");
    assert_ne!(tx, tm, "the shards were re-made by this binary");
    let _ = fs::remove_dir_all(&t.root);
    assert_eq!(full, (0, 2), "X's shards were reused by another binary");
}

#[test]
fn zz_review254d_real_binary_partial_then_other() {
    let t = tree("partial");
    let me = PathBuf::from(env!("CARGO_BIN_EXE_slip"));
    let x = other_binary(&t.root, b"\nzz254d-x2\n");
    let store = t.root.join("store");
    assert_eq!(counts(&x, &t.base), (0, 2), "seed by X");
    poison(&store);
    // This binary re-maps only a.cpp: a is now this binary's, b is X's (poisoned).
    let mut only_a = t.base.clone();
    only_a.extend(["--only".into(), "a.cpp".into()]);
    let p = counts(&me, &only_a);
    let mixed = tools(&store);
    eprintln!("ZZ254D partial: --only a {p:?}; tools {mixed:?}");
    // Now each binary in turn: neither may reuse the other's half.
    let by_me = counts(&me, &t.base);
    poison(&store);
    let by_x = counts(&x, &t.base);
    eprintln!("ZZ254D partial: full by me {by_me:?}, then (poisoned) full by X {by_x:?}");
    let _ = fs::remove_dir_all(&t.root);
    assert_eq!(by_me, (0, 2));
    assert_eq!(by_x, (0, 2));
}

/// A compile command change (a `-D` that drops the rebuilt include) is a producer input.
#[test]
fn zz_review254d_compile_flag_change_is_in_the_key() {
    let t = tree("flags");
    let me = PathBuf::from(env!("CARGO_BIN_EXE_slip"));
    assert_eq!(counts(&me, &t.base), (0, 2), "seed with the rebuilt include");
    write_cdb(&t.root, &["src/a.cpp", "src/b.cpp"], "-DNO_GEN");
    let after = counts(&me, &t.base);
    write_cdb(&t.root, &["src/a.cpp", "src/b.cpp"], "");
    let back = counts(&me, &t.base);
    eprintln!("ZZ254D flags: with -DNO_GEN {after:?}; back {back:?}");
    let _ = fs::remove_dir_all(&t.root);
    assert_eq!(after, (0, 0), "-DNO_GEN: no rebuilt root is seen");
    assert_eq!(back, (0, 2));
}
