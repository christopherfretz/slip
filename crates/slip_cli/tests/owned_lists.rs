//! WP-172 Stage 1 end-to-end tests: `slip parse --owned`, section 43
//! (`owned_lists`), `MapTask` with `Job.files`, blob deduplication cache,
//! error handling, and inertness (`docs/wp/WP-172.md` items 3 & 4, Probe P1).

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use slip_cli::worker::MapTask;
use slip_exec::store::{Access, Store};
use slip_exec::worker::{Job, Task};
use slip_model::container;
use slip_model::hash::content_digest;
use slip_model::owned_lists::{OwnedList, OwnedLists, decode as decode_owned_list};
use slip_model::transform::Ownership;
use slip_model::{Digest, Observer, Phase, Plan, Shard, Status};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root =
            common::work_root().join(format!("slip-cli-wp172-{}-{n}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let root = std::fs::canonicalize(&root).unwrap();
        Self { root }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    fn db(&self, rel: &str, entries: &[(&str, &str)]) -> PathBuf {
        let dir = json_string(self.root.to_str().unwrap());
        let items: Vec<String> = entries
            .iter()
            .map(|(file, command)| {
                format!(
                    "{{\"directory\": {dir}, \"file\": {}, \"command\": {}}}",
                    json_string(file),
                    json_string(command)
                )
            })
            .collect();
        self.write(rel, &format!("[\n{}\n]\n", items.join(",\n")))
    }

    fn slip(&self, args: &[&str]) -> Output {
        Command::new(SLIP).args(args).current_dir(&self.root).output().unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn parse_plan_id(stdout: &[u8]) -> Digest {
    let text = String::from_utf8_lossy(stdout);
    let line = text.lines().find(|l| l.starts_with("plan ")).expect("plan line");
    let hex = line.strip_prefix("plan ").unwrap().trim();
    assert_eq!(hex.len(), 64);
    let mut b = [0u8; 32];
    for (i, slot) in b.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
    }
    Digest(b)
}

fn read_plan(store: &Store, id: &Digest) -> Plan {
    let bytes = store.read_plan(id).unwrap().unwrap();
    Plan::from_bytes(&bytes).unwrap()
}

fn read_shard_bytes(store: &Store, plan: &Digest, obs: &Observer) -> Vec<u8> {
    store.read_shard(plan, Phase::Map, 0, &obs.id).unwrap().unwrap()
}

/// Extract raw section payload bytes by section id from an encoded `SHRD`.
fn section_payloads(shard_bytes: &[u8]) -> std::collections::BTreeMap<u64, Vec<u8>> {
    let r = container::Reader::open(shard_bytes, *b"SHRD", Shard::VERSION).unwrap();
    let ids: Vec<u64> = r.ids().collect();
    let mut map = std::collections::BTreeMap::new();
    for id in ids {
        if let Some(bytes) = r.section(id) {
            map.insert(id, bytes.to_vec());
        }
    }
    map
}

fn make_map_job(store: &Path, plan: Digest, observer: Observer, files: Option<Digest>) -> Job {
    Job {
        store: store.as_os_str().as_encoded_bytes().to_vec(),
        plan,
        phase: Phase::Map,
        round: 0,
        observer,
        transform: None,
        post: None,
        files,
    }
}

/// WP-172 items 3 & 4 + Probe P1:
/// - Without `--owned`: no section 43, no `map.owned.*` counters, repeatable
///   byte-for-byte shards.
/// - With `--owned`: `digests`, `names`, `inputs`, `negatives`, `found` section
///   bytes and all non-`map.owned.*` counters are byte-for-byte identical to
///   without `--owned`; section 43 and every referenced `OwnedList` blob are
///   valid and match the 6 `map.owned.*` counters; shared header blobs are
///   deduplicated across observers; empty-namespace TU has `lists: []` + six 0
///   counters; `diagnosed` TU has no section 43 and no `map.owned.*` counters.
#[allow(clippy::too_many_lines, reason = "end-to-end inertness and section 43 verification")]
#[test]
fn wp172_parse_owned_inert_and_section_43() {
    let fx = Fixture::new("parse-owned");
    fx.write(
        "dep/d.h",
        "#pragma once\nnamespace dep_ns { void dep_f(); }\nnamespace shared { void dep_g(); }\n",
    );
    fx.write(
        "src/common.h",
        "#pragma once\n#include \"../dep/d.h\"\nnamespace shared { void h_fn(); static int h_k = 1; }\n",
    );
    fx.write("src/a.cpp", "#include \"common.h\"\nnamespace shared { void a_fn() {} }\n");
    fx.write("src/b.cpp", "#include \"common.h\"\nnamespace shared { void b_fn() {} }\n");
    fx.write("src/no_ns.cpp", "int global_only = 7;\n");
    fx.write("src/broken.cpp", "namespace shared { int bad = nope; }\n");

    let db = fx.db(
        "cdb.json",
        &[
            ("src/a.cpp", "clang++ -std=c++20 -c src/a.cpp"),
            ("src/b.cpp", "clang++ -std=c++20 -c src/b.cpp"),
            ("src/no_ns.cpp", "clang++ -std=c++20 -c src/no_ns.cpp"),
            ("src/broken.cpp", "clang++ -std=c++20 -c src/broken.cpp"),
        ],
    );

    let store_plain = fx.path("store_plain");
    let store_plain2 = fx.path("store_plain2");
    let store_owned = fx.path("store_owned");

    let out_plain = fx.slip(&[
        "parse",
        "--db",
        db.to_str().unwrap(),
        "--store",
        store_plain.to_str().unwrap(),
        "-j2",
    ]);
    // broken.cpp produces a diagnosed shard -> exit status 1 (FINDINGS)
    assert_eq!(
        out_plain.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&out_plain.stderr)
    );

    let out_plain2 = fx.slip(&[
        "parse",
        "--db",
        db.to_str().unwrap(),
        "--store",
        store_plain2.to_str().unwrap(),
        "-j2",
    ]);
    assert_eq!(out_plain2.status.code(), Some(1));

    let out_owned = fx.slip(&[
        "parse",
        "--db",
        db.to_str().unwrap(),
        "--store",
        store_owned.to_str().unwrap(),
        "--owned",
        fx.path("src").to_str().unwrap(),
        "--readonly",
        fx.path("dep").to_str().unwrap(),
        "-j2",
    ]);
    assert_eq!(
        out_owned.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&out_owned.stderr)
    );

    let plan_id = parse_plan_id(&out_plain.stdout);
    assert_eq!(plan_id, parse_plan_id(&out_plain2.stdout));
    assert_eq!(plan_id, parse_plan_id(&out_owned.stdout));

    let s_plain = Store::open(&store_plain, Access::Shared).unwrap();
    let s_plain2 = Store::open(&store_plain2, Access::Shared).unwrap();
    let s_owned = Store::open(&store_owned, Access::Shared).unwrap();
    let plan = read_plan(&s_plain, &plan_id);

    let want_ownership = Ownership {
        owned: vec![fx.path("src").to_str().unwrap().as_bytes().to_vec()],
        readonly: vec![fx.path("dep").to_str().unwrap().as_bytes().to_vec()],
        rebuilt: Vec::new(),
    };
    let want_files_id = content_digest(&want_ownership.to_bytes());
    let stored_files = s_owned.read_blob(&want_files_id).unwrap().expect("files blob published");
    assert_eq!(Ownership::from_bytes(&stored_files).unwrap(), want_ownership);

    let mut common_h_ids = BTreeSet::new();

    // Expected map shard section ids (3=inputs, 22=digests, 27=names, 28=negatives, 31=found).
    let expected_map_sections: [u64; 5] = [3, 22, 27, 28, 31];

    for obs in &plan.observers {
        let b_plain = read_shard_bytes(&s_plain, &plan_id, obs);
        let b_plain2 = read_shard_bytes(&s_plain2, &plan_id, obs);
        let b_owned = read_shard_bytes(&s_owned, &plan_id, obs);
        // Without --owned: repeatable byte-for-byte.
        assert_eq!(b_plain, b_plain2);

        let shard_plain = Shard::from_bytes(&b_plain).unwrap();
        let shard_owned = Shard::from_bytes(&b_owned).unwrap();
        assert!(shard_plain.owned_lists.is_none());
        assert!(shard_plain.counters.iter().all(|c| !c.name.starts_with("map.owned.")));

        let main = String::from_utf8_lossy(&obs.main.path);

        if main.ends_with("broken.cpp") {
            assert_eq!(shard_owned.outcome.status, Status::Diagnosed);
            assert_eq!(shard_owned.outcome, shard_plain.outcome);
            assert!(shard_owned.owned_lists.is_none());
            assert!(shard_owned.counters.iter().all(|c| !c.name.starts_with("map.owned.")));
            assert_eq!(b_plain, b_owned);
            continue;
        }

        assert_eq!(shard_owned.outcome.status, Status::Ok);
        assert_eq!(
            shard_owned.outcome, shard_plain.outcome,
            "{main}: outcome differed with --owned"
        );

        // Inertness (item 4, S4): `--owned` adds section 43 and NO other section;
        // every section other than 43 (`owned_lists`) and 4 (`counters`) is
        // byte-for-byte identical, and every non-`map.owned.*` counter is identical.
        let sec_plain = section_payloads(&b_plain);
        let sec_owned = section_payloads(&b_owned);
        assert!(!sec_plain.contains_key(&43), "{main}: plain shard must not have section 43");
        assert!(sec_owned.contains_key(&43), "{main}: owned shard must have section 43");
        let plain_ids: BTreeSet<u64> = sec_plain.keys().copied().collect();
        let owned_ids_without_43: BTreeSet<u64> =
            sec_owned.keys().copied().filter(|&id| id != 43).collect();
        assert_eq!(
            owned_ids_without_43, plain_ids,
            "{main}: --owned added or dropped a section other than 43"
        );
        for sid in expected_map_sections {
            assert!(sec_plain.contains_key(&sid), "{main}: expected section {sid} present");
        }
        for (&sid, plain_bytes) in &sec_plain {
            if sid == 4 {
                continue;
            }
            assert_eq!(
                sec_owned.get(&sid).map(Vec::as_slice),
                Some(plain_bytes.as_slice()),
                "{main}: section {sid} differed with --owned"
            );
        }

        let non_owned_plain: Vec<_> =
            shard_plain.counters.iter().filter(|c| !c.name.starts_with("map.owned.")).collect();
        let non_owned_owned: Vec<_> =
            shard_owned.counters.iter().filter(|c| !c.name.starts_with("map.owned.")).collect();
        assert_eq!(non_owned_plain, non_owned_owned, "{main}: non-map.owned counters differed");

        // Verify section 43 and every blob it names.
        let ol = shard_owned.owned_lists.as_ref().expect("section 43 present");
        assert_eq!(ol.files, want_files_id);

        let counter = |name: &str| {
            shard_owned
                .counters
                .iter()
                .find(|c| c.name == name)
                .unwrap_or_else(|| panic!("{main}: missing counter {name}"))
                .value
        };

        if main.ends_with("no_ns.cpp") {
            assert_eq!(ol, &OwnedLists { files: want_files_id, lists: Vec::new() });
            for name in [
                "map.owned.lists",
                "map.owned.spaces",
                "map.owned.wide",
                "map.owned.local",
                "map.owned.bytes",
                "map.owned.unkeyed",
            ] {
                assert_eq!(counter(name), 0, "{main}: {name}");
            }
            continue;
        }

        let mut spaces = 0u64;
        let mut wide = 0u64;
        let mut local = 0u64;
        let mut bytes = 0u64;
        for id in &ol.lists {
            let raw = s_owned.read_blob(id).unwrap().expect("list blob exists");
            bytes += raw.len() as u64;
            let list: OwnedList = decode_owned_list(&raw).unwrap();
            list.validate().unwrap();
            assert!(!String::from_utf8_lossy(&list.file).contains("/dep/"));
            if String::from_utf8_lossy(&list.file).ends_with("common.h") {
                common_h_ids.insert(*id);
            }
            spaces += list.spaces.len() as u64;
            for sp in &list.spaces {
                wide += sp.wide.len() as u64;
                local += sp.local.len() as u64;
            }
        }
        assert_eq!(counter("map.owned.lists"), ol.lists.len() as u64);
        assert_eq!(counter("map.owned.spaces"), spaces);
        assert_eq!(counter("map.owned.wide"), wide);
        assert_eq!(counter("map.owned.local"), local);
        assert_eq!(counter("map.owned.bytes"), bytes);
        assert_eq!(counter("map.owned.unkeyed"), 0);

        // Verify `slip dump` renders section 43 cleanly.
        let shard_path = s_owned.shard_path(&plan_id, Phase::Map, 0, &obs.id);
        let dumped = fx.slip(&["dump", shard_path.to_str().unwrap()]);
        assert!(dumped.status.success(), "stderr: {}", String::from_utf8_lossy(&dumped.stderr));
        let dump_text = String::from_utf8_lossy(&dumped.stdout);
        assert!(dump_text.contains("\"owned_lists\""), "{dump_text}");
    }

    // Both a.cpp and b.cpp included src/common.h identically -> exact same blob id!
    assert_eq!(common_h_ids.len(), 1, "common.h should deduplicate to 1 blob: {common_h_ids:?}");
}

/// WP-172 item 3: CLI validation on `slip parse --owned/--readonly/--rebuilt`.
#[test]
fn wp172_parse_owned_cli_validation() {
    let fx = Fixture::new("parse-cli-val");
    fx.write("src/a.cpp", "namespace ns { void f(); }\n");
    let db = fx.db("cdb.json", &[("src/a.cpp", "clang++ -std=c++20 -c src/a.cpp")]);
    let store = fx.path("store");

    // --readonly without --owned: usage error (status 2).
    let out = fx.slip(&[
        "parse",
        "--db",
        db.to_str().unwrap(),
        "--store",
        store.to_str().unwrap(),
        "--readonly",
        fx.path("src").to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(2));

    // --owned pointing to nonexistent path: input error (status 3), store not created.
    let out = fx.slip(&[
        "parse",
        "--db",
        db.to_str().unwrap(),
        "--store",
        store.to_str().unwrap(),
        "--owned",
        fx.path("no-such-dir").to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(3));
    assert!(!store.exists());

    // Same path in --owned and --readonly: input error (status 3).
    let out = fx.slip(&[
        "parse",
        "--db",
        db.to_str().unwrap(),
        "--store",
        store.to_str().unwrap(),
        "--owned",
        fx.path("src").to_str().unwrap(),
        "--readonly",
        fx.path("src").to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(3));
}

/// WP-172 item 3: `MapTask` error handling on bad `files` blobs (missing,
/// corrupted hash, undecodable bytes, entry missing on disk) plus worker
/// `published` cache reuse and clearing on store switch.
#[test]
fn wp172_map_task_files_errors_and_cache() {
    let fx = Fixture::new("map-task-cache");
    fx.write("src/a.cpp", "namespace ns { void f() {} }\n");
    let db = fx.db("cdb.json", &[("src/a.cpp", "clang++ -std=c++20 -c src/a.cpp")]);
    let store_a_path = fx.path("store_a");
    let store_b_path = fx.path("store_b");

    let out =
        fx.slip(&["plan", "--db", db.to_str().unwrap(), "--store", store_a_path.to_str().unwrap()]);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let plan_id = parse_plan_id(&out.stdout);
    let store_a = Store::open(&store_a_path, Access::Shared).unwrap();
    let plan = read_plan(&store_a, &plan_id);
    let obs = plan.observers[0].clone();

    let mut task = MapTask::new();

    // 1. Missing files blob -> Err.
    let missing_id = Digest([0xab; 32]);
    let err =
        task.run(&make_map_job(&store_a_path, plan_id, obs.clone(), Some(missing_id))).unwrap_err();
    assert!(err.contains("is not in the store"), "{err}");

    // 2. Undecodable files blob (valid hash, invalid Ownership bytes) -> Err.
    let garbage_id = store_a.publish_blob(b"not an ownership record").unwrap();
    let err =
        task.run(&make_map_job(&store_a_path, plan_id, obs.clone(), Some(garbage_id))).unwrap_err();
    assert!(err.contains("is not a valid ownership blob"), "{err}");

    // 3. Corrupted files blob (hash mismatch on disk) -> Err.
    let valid_ownership = Ownership {
        owned: vec![fx.path("src").to_str().unwrap().as_bytes().to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let good_id = store_a.publish_blob(&valid_ownership.to_bytes()).unwrap();
    let blob_path = store_a.blob_path(&good_id);
    let mut bad_bytes = std::fs::read(&blob_path).unwrap();
    bad_bytes[0] ^= 0xff;
    std::fs::write(&blob_path, &bad_bytes).unwrap();
    let err =
        task.run(&make_map_job(&store_a_path, plan_id, obs.clone(), Some(good_id))).unwrap_err();
    assert!(err.contains("cannot read the files blob"), "{err}");
    // Repair the blob.
    store_a.publish_blob(&valid_ownership.to_bytes()).unwrap();

    // 4. Ownership with an entry that does not exist on disk -> Err.
    let ghost = Ownership {
        owned: vec![fx.path("nonexistent").to_str().unwrap().as_bytes().to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let ghost_id = store_a.publish_blob(&ghost.to_bytes()).unwrap();
    let err =
        task.run(&make_map_job(&store_a_path, plan_id, obs.clone(), Some(ghost_id))).unwrap_err();
    assert!(err.contains("does not exist"), "{err}");

    // 5. Run job 1 on store_a: publishes OwnedList blob and remembers its id.
    let sh1 = task.run(&make_map_job(&store_a_path, plan_id, obs.clone(), Some(good_id))).unwrap();
    let ol1 = sh1.owned_lists.as_ref().unwrap();
    assert_eq!(ol1.lists.len(), 1);
    let list_id = ol1.lists[0];
    let list_blob_a = store_a.blob_path(&list_id);
    assert!(list_blob_a.exists());

    // Delete the blob on disk and run job 2 on the same store_a: worker's
    // `published` cache skips redundant `publish_blob`, yet still emits the
    // exact same section 43 and counters.
    std::fs::remove_file(&list_blob_a).unwrap();
    let sh2 = task.run(&make_map_job(&store_a_path, plan_id, obs.clone(), Some(good_id))).unwrap();
    assert_eq!(sh2.owned_lists, sh1.owned_lists);
    assert_eq!(sh2.counters, sh1.counters);
    assert!(!list_blob_a.exists(), "worker skipped redundant publish_blob via cache");

    // 6. Switch to store_b: `published` cache MUST be cleared so list_id IS
    // written to store_b!
    let store_b = Store::open(&store_b_path, Access::Exclusive).unwrap();
    let good_id_b = store_b.publish_blob(&valid_ownership.to_bytes()).unwrap();
    assert_eq!(good_id_b, good_id);
    drop(store_b);
    let sh3 = task.run(&make_map_job(&store_b_path, plan_id, obs, Some(good_id))).unwrap();
    assert_eq!(sh3.owned_lists, sh1.owned_lists);
    let store_b = Store::open(&store_b_path, Access::Shared).unwrap();
    assert!(store_b.read_blob(&list_id).unwrap().is_some(), "store switch cleared published cache");
}

/// WP-106 fix round 4 (the coordinator's ruling on MF): a translation unit
/// the walk refuses whole for Kiln K1 (`walk::refuse_k1_tu`) has its owned
/// lists refused too. Here Kiln keeps only the folded `_BitInt` width (K8)
/// and reads `__typeof_unqual__(_Atomic int)` as `_Atomic int` (K1), so the
/// key of `shared::f` is `f(_BitInt(8))` where clang reads `f(_BitInt(9))`.
/// The map shard of `k1.cpp` publishes no list, sets
/// `map.owned.incomplete`, and names the K1 cause; `plain.cpp`, in the same
/// run and the same owned directory, keeps its list.
#[test]
fn wp106_fr4_k1_tu_owned_lists_are_incomplete() {
    const K1: &str = "map.owned.cause.unaccounted.typeview.typeof_unqual_k1_tu";
    let fx = Fixture::new("k1-tu");
    fx.write(
        "src/k1.cpp",
        "#define W _BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int))\n\
         namespace shared { W v; void f(W) {} }\n",
    );
    fx.write("src/plain.cpp", "namespace shared { void g() {} }\n");
    let db = fx.db(
        "cdb.json",
        &[
            ("src/k1.cpp", "clang++ -std=c++20 -c src/k1.cpp"),
            ("src/plain.cpp", "clang++ -std=c++20 -c src/plain.cpp"),
        ],
    );
    let store_path = fx.path("store");
    let out = fx.slip(&[
        "parse",
        "--db",
        db.to_str().unwrap(),
        "--store",
        store_path.to_str().unwrap(),
        "--owned",
        fx.path("src").to_str().unwrap(),
        "-j2",
    ]);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let plan_id = parse_plan_id(&out.stdout);
    let store = Store::open(&store_path, Access::Shared).unwrap();
    let plan = read_plan(&store, &plan_id);
    assert_eq!(plan.observers.len(), 2);
    let mut seen = BTreeSet::new();
    for obs in &plan.observers {
        let main = String::from_utf8_lossy(&obs.main.path).into_owned();
        let shard = Shard::from_bytes(&read_shard_bytes(&store, &plan_id, obs)).unwrap();
        assert_eq!(shard.outcome.status, Status::Ok, "{main}");
        let counter = |name: &str| shard.counters.iter().find(|c| c.name == name).map(|c| c.value);
        let ol = shard.owned_lists.as_ref().expect("section 43 present");
        if main.ends_with("k1.cpp") {
            seen.insert("k1");
            assert!(ol.lists.is_empty(), "{main}: no list may be published: {ol:?}");
            assert_eq!(counter("map.owned.incomplete"), Some(1), "{main}");
            assert_eq!(counter(K1), Some(1), "{main}: {:?}", shard.counters);
            assert_eq!(counter("map.owned.lists"), Some(0), "{main}");
        } else {
            seen.insert("plain");
            assert_eq!(ol.lists.len(), 1, "{main}");
            let raw = store.read_blob(&ol.lists[0]).unwrap().expect("list blob exists");
            let list: OwnedList = decode_owned_list(&raw).unwrap();
            list.validate().unwrap();
            assert_eq!(counter("map.owned.incomplete"), None, "{main}");
            assert_eq!(counter(K1), None, "{main}");
        }
    }
    assert_eq!(seen.len(), 2);
}

/// WP-106 fix round 5 (MF-1): a translation unit the walk refuses whole for
/// Kiln K9 (`walk::refuse_k9_tu`) has its owned lists refused too. Kiln
/// deduces `g1` as `AS1 int` where clang drops the address space (`int`),
/// so the key of `shared::f` is `f(S<AS1 int>)` where clang reads
/// `f(S<int>)`. The map shard of `k9.cpp` publishes no list, sets
/// `map.owned.incomplete`, and names the K9 cause; `plain.cpp`, in the same
/// run and the same owned directory, keeps its list.
#[test]
fn wp106_fr5_k9_tu_owned_lists_are_incomplete() {
    const K9: &str = "map.owned.cause.unaccounted.typeview.extqual_k9_tu";
    let fx = Fixture::new("k9-tu");
    fx.write(
        "src/k9.cpp",
        "#define AS1 __attribute__((address_space(1)))\n\
         template <class T> struct S {};\n\
         AS1 int g;\n\
         auto g1 = g;\n\
         namespace shared { void f(S<decltype(g1)>) {} }\n",
    );
    fx.write("src/plain.cpp", "namespace shared { void g() {} }\n");
    let db = fx.db(
        "cdb.json",
        &[
            ("src/k9.cpp", "clang++ -std=c++20 -c src/k9.cpp"),
            ("src/plain.cpp", "clang++ -std=c++20 -c src/plain.cpp"),
        ],
    );
    let store_path = fx.path("store");
    let out = fx.slip(&[
        "parse",
        "--db",
        db.to_str().unwrap(),
        "--store",
        store_path.to_str().unwrap(),
        "--owned",
        fx.path("src").to_str().unwrap(),
        "-j2",
    ]);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let plan_id = parse_plan_id(&out.stdout);
    let store = Store::open(&store_path, Access::Shared).unwrap();
    let plan = read_plan(&store, &plan_id);
    assert_eq!(plan.observers.len(), 2);
    let mut seen = BTreeSet::new();
    for obs in &plan.observers {
        let main = String::from_utf8_lossy(&obs.main.path).into_owned();
        let shard = Shard::from_bytes(&read_shard_bytes(&store, &plan_id, obs)).unwrap();
        assert_eq!(shard.outcome.status, Status::Ok, "{main}");
        let counter = |name: &str| shard.counters.iter().find(|c| c.name == name).map(|c| c.value);
        let ol = shard.owned_lists.as_ref().expect("section 43 present");
        if main.ends_with("k9.cpp") {
            seen.insert("k9");
            assert!(ol.lists.is_empty(), "{main}: no list may be published: {ol:?}");
            assert_eq!(counter("map.owned.incomplete"), Some(1), "{main}");
            assert_eq!(counter(K9), Some(1), "{main}: {:?}", shard.counters);
            assert_eq!(counter("map.owned.lists"), Some(0), "{main}");
        } else {
            seen.insert("plain");
            assert_eq!(ol.lists.len(), 1, "{main}");
            let raw = store.read_blob(&ol.lists[0]).unwrap().expect("list blob exists");
            let list: OwnedList = decode_owned_list(&raw).unwrap();
            list.validate().unwrap();
            assert_eq!(counter("map.owned.incomplete"), None, "{main}");
            assert_eq!(counter(K9), None, "{main}");
        }
    }
    assert_eq!(seen.len(), 2);
}

/// WP-191 fix round 5 (ruling 1): a translation unit the walk refuses whole
/// for Kiln K6 (`walk::refuse_k6_tu`) has its owned lists refused too. `z`
/// is copy-initialized with class template argument deduction through a
/// constructor template whose explicit-specifier is value-dependent, which
/// Kiln reads as `explicit(true)` on the guide it synthesizes. The map
/// shard of `k6.cpp` publishes no list, sets `map.owned.incomplete`, and
/// names the K6 cause; `plain.cpp`, in the same run and the same owned
/// directory, keeps its list.
#[test]
fn wp191_fr5_k6_tu_owned_lists_are_incomplete() {
    const K6: &str = "map.owned.cause.unaccounted.typeview.deducedtemplatespecialization_k6_tu";
    let fx = Fixture::new("k6-tu");
    fx.write(
        "src/k6.cpp",
        "template <class T> struct H {\n\
           H(T);\n\
           template <class U> explicit(sizeof(U) == 0) H(U *);\n\
         };\n\
         namespace shared { H z = 1; }\n",
    );
    fx.write("src/plain.cpp", "namespace shared { void g() {} }\n");
    let db = fx.db(
        "cdb.json",
        &[
            ("src/k6.cpp", "clang++ -std=c++20 -c src/k6.cpp"),
            ("src/plain.cpp", "clang++ -std=c++20 -c src/plain.cpp"),
        ],
    );
    let store_path = fx.path("store");
    let out = fx.slip(&[
        "parse",
        "--db",
        db.to_str().unwrap(),
        "--store",
        store_path.to_str().unwrap(),
        "--owned",
        fx.path("src").to_str().unwrap(),
        "-j2",
    ]);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let plan_id = parse_plan_id(&out.stdout);
    let store = Store::open(&store_path, Access::Shared).unwrap();
    let plan = read_plan(&store, &plan_id);
    assert_eq!(plan.observers.len(), 2);
    let mut seen = BTreeSet::new();
    for obs in &plan.observers {
        let main = String::from_utf8_lossy(&obs.main.path).into_owned();
        let shard = Shard::from_bytes(&read_shard_bytes(&store, &plan_id, obs)).unwrap();
        assert_eq!(shard.outcome.status, Status::Ok, "{main}");
        let counter = |name: &str| shard.counters.iter().find(|c| c.name == name).map(|c| c.value);
        let ol = shard.owned_lists.as_ref().expect("section 43 present");
        if main.ends_with("k6.cpp") {
            seen.insert("k6");
            assert!(ol.lists.is_empty(), "{main}: no list may be published: {ol:?}");
            assert_eq!(counter("map.owned.incomplete"), Some(1), "{main}");
            assert_eq!(counter(K6), Some(1), "{main}: {:?}", shard.counters);
            assert_eq!(counter("map.owned.lists"), Some(0), "{main}");
        } else {
            seen.insert("plain");
            assert_eq!(ol.lists.len(), 1, "{main}");
            let raw = store.read_blob(&ol.lists[0]).unwrap().expect("list blob exists");
            let list: OwnedList = decode_owned_list(&raw).unwrap();
            list.validate().unwrap();
            assert_eq!(counter("map.owned.incomplete"), None, "{main}");
            assert_eq!(counter(K6), None, "{main}");
        }
    }
    assert_eq!(seen.len(), 2);
}
