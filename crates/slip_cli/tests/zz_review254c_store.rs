//! Review-254c probe (local, not for merge): the round-0 reuse key (`tool_digest`, design
//! 254r §4) is one line per plan, while shards are written per observer. A run that maps
//! only some observers (`--only`) rewrites the meta with its own digest, so the shards it
//! did not map, written by another binary, are then reused under this binary's key.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use slip_exec::store::{Access, Store};
use slip_model::json;
use slip_model::{Phase, Plan, Shard};

fn test_root(name: &str) -> PathBuf {
    let base = std::env::var_os("SLIP_TEST_ROOT").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join(format!("zz254c-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    slip_spelling::real_path(&dir).unwrap()
}

fn write_cdb(dir: &Path, files: &[&str]) -> PathBuf {
    let dir_s = dir.to_string_lossy();
    let mut entries = Vec::new();
    for f in files {
        let abs = format!("{dir_s}/{f}");
        entries.push(format!(
            "  {{\"directory\": \"{dir_s}\", \"file\": \"{abs}\", \"arguments\": [\"c++\", \"-std=c++20\", \"-I{dir_s}\", \"-c\", \"{abs}\"]}}"
        ));
    }
    let db = dir.join("compile_commands.json");
    fs::write(&db, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    db
}

fn run_slip(args: &[OsString]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_slip")).args(args).output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Rewrites every round-0 shard's ownership facts as a pre-WP-254 extractor wrote them
/// (rebuilt-root entities as dependencies): "another binary's output".
fn poison_shards(store_dir: &Path, plan_id: &slip_model::Digest) {
    let store = Store::open(store_dir, Access::Exclusive).expect("open store");
    let plan = Plan::from_bytes(&store.read_plan(plan_id).unwrap().unwrap()).unwrap();
    for obs in &plan.observers {
        let Some(sbytes) = store.read_shard(plan_id, Phase::Map, 0, &obs.id).unwrap() else {
            continue;
        };
        let mut shard = Shard::from_bytes(&sbytes).unwrap();
        let facts = shard.facts.as_mut().unwrap();
        let mut new_blobs = Vec::new();
        for bid in &facts.blobs {
            let mut blob =
                slip_model::migrate::FactBlob::from_bytes(&fs::read(store.blob_path(bid)).unwrap())
                    .unwrap();
            let mut changed = false;
            for row in &mut blob.rows {
                if row.kind == slip_model::migrate::FACT_KIND_OWNERSHIP {
                    let mut own =
                        slip_model::migrate::OwnershipFact::from_bytes(&row.payload).unwrap();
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
            new_blobs.push(if changed { store.publish_blob(&blob.to_bytes()).unwrap() } else { *bid });
        }
        new_blobs.sort();
        new_blobs.dedup();
        facts.blobs = new_blobs;
        fs::write(store.shard_path(plan_id, Phase::Map, 0, &obs.id), shard.to_bytes()).unwrap();
    }
}

#[test]
fn zz_review254c_partial_remap_rewrites_meta_for_unmapped_shards() {
    let root = test_root("partial");
    let (src, build, store_dir) = (root.join("src"), root.join("build"), root.join("store"));
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&build).unwrap();
    fs::write(build.join("g.h"), "#pragma once\nnamespace legacy { int ga(); int gb(); }\n").unwrap();
    fs::write(src.join("a.cpp"), "#include \"build/g.h\"\nnamespace legacy { int ga() { return 1; } }\n").unwrap();
    fs::write(src.join("b.cpp"), "#include \"build/g.h\"\nnamespace legacy { int gb() { return 2; } }\n").unwrap();
    let db = write_cdb(&root, &["src/a.cpp", "src/b.cpp"]);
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
        store_dir.clone().into(),
        "--format".into(),
        "json".into(),
    ];
    let report = |args: &[OsString]| -> (u64, u64) {
        let (c, o, e) = run_slip(args);
        assert_eq!(c, 0, "{e}\n{o}");
        let r = json::parse(o.as_bytes()).expect("json");
        let n = |k: &str| r.get("stay_set").and_then(|s| s.get(k)).and_then(json::Value::as_u64).unwrap();
        (n("s1_dependency"), n("s1g_generated"))
    };
    // Seed: a fresh map by this binary.
    assert_eq!(report(&base), (0, 2), "seed");
    let meta_path = fs::read_dir(&store_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "meta"))
        .unwrap();
    let orig = fs::read_to_string(&meta_path).unwrap();
    let plan_hex = orig.lines().find_map(|l| l.strip_prefix("plan=")).unwrap();
    let plan_id = slip_model::Digest::from_hex(plan_hex).unwrap();
    // The store as another binary left it: its shards and its digest.
    poison_shards(&store_dir, &plan_id);
    let other = format!("tool_digest={}", slip_model::hash::content_digest(b"another slip"));
    let other_meta: String = orig
        .lines()
        .map(|l| if l.starts_with("tool_digest=") { other.clone() } else { l.to_owned() })
        .map(|l| l + "\n")
        .collect();
    fs::write(&meta_path, &other_meta).unwrap();
    // This binary maps only a.cpp (the meta is another binary's: no reuse), then all.
    let mut only_a = base.clone();
    only_a.extend(["--only".into(), "a.cpp".into()]);
    let partial = report(&only_a);
    let meta_after = fs::read_to_string(&meta_path).unwrap();
    eprintln!("ZZ254C partial run (S1, S1g) = {partial:?}\nmeta after:\n{meta_after}");
    let full = report(&base);
    eprintln!("ZZ254C full run after the partial one (S1, S1g) = {full:?}");
    let _ = fs::remove_dir_all(&root);
    assert_eq!(full, (0, 2), "b.cpp's shard, written under another binary's key, was reused");
}
