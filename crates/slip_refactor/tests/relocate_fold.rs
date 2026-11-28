//! Multi-observer C++ end-to-end tests for raw fact extraction, content-addressed
//! fact blobs, the fold engine and the basis (`spec/migrate.md`, `docs/wp/WP-175.md`).

mod common;

use std::collections::BTreeMap;

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::migrate::{
    BlockDisposition, FACT_KIND_MEMBERS, FACT_KIND_OWNERSHIP, FactBlob, MembersFact, MigrateRule,
    OwnershipFact, Policy, StayReason,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Shard};
use slip_reduce::Shards;
use slip_reduce::fold::{FoldError, FoldOptions, FoldOutput, fold};
use slip_refactor::relocate::{BlobSink, ObserverFacts, extract_facts, publish_facts};

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

/// Counting blob sink that verifies each distinct blob is written at most once.
#[derive(Default)]
struct CountingStore {
    blobs: BTreeMap<Digest, Vec<u8>>,
    writes: BTreeMap<Digest, u64>,
}

impl BlobSink for CountingStore {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.blobs.contains_key(id))
    }

    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        *self.writes.entry(*id).or_insert(0) += 1;
        self.blobs.insert(*id, bytes.to_vec());
        Ok(())
    }
}

struct BuiltShards {
    items: Vec<(Digest, Vec<u8>)>,
}

impl Shards for BuiltShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.items[index].1.clone()))
    }
    fn len(&self) -> usize {
        self.items.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.items[index].0
    }
}

/// Parses a set of C++ observers over one `Tree` (where `dep/` is read-only and
/// everything else under `root` is owned), extracts raw facts for each, publishes
/// their blobs into a `CountingStore`, and builds `BuiltShards` + pre-image file map.
struct Fixture {
    tree: Tree,
    store: CountingStore,
    shards: BuiltShards,
    files_map: BTreeMap<Vec<u8>, Vec<u8>>,
    extracted: Vec<ObserverFacts>,
}

impl Fixture {
    fn build(name: &str, files: &[(&str, &str)], observers: &[(&str, &[&str])]) -> Fixture {
        let owned_files: Vec<(&str, &[u8])> =
            files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
        let tree = Tree::new(&common::work_root(), name, &owned_files).expect("create tree");
        let root_str = tree.root().to_string_lossy().into_owned();
        let ownership = Ownership {
            owned: vec![root_str.as_bytes().to_vec()],
            readonly: vec![format!("{root_str}/dep").into_bytes()],
            rebuilt: Vec::new(),
        };
        let mut files_map = BTreeMap::new();
        for &(rel, src) in files {
            files_map.insert(format!("{root_str}/{rel}").into_bytes(), src.as_bytes().to_vec());
        }

        let mut store = CountingStore::default();
        let mut shard_items = Vec::new();
        let mut extracted = Vec::new();
        let r = rule();

        for &(main, extra_args) in observers {
            let obs = tree.observer(main, "c++20", extra_args);
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let r_clone = r.clone();
            let own_clone = ownership.clone();
            let (mut shard, obs_facts) = std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn({
                    let obs_c = obs.clone();
                    let root_p = tree.root().to_path_buf();
                    move || {
                        // Re-open parse via parse_observer_with directly using obs_c.
                        let _ = root_p;
                        slip_kiln::parse_observer_with(
                            &obs_c,
                            slip_model::Phase::Map,
                            1,
                            opts,
                            |unit| {
                                let subject_path = |f: FileId| -> Vec<u8> {
                                    unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                                };
                                extract_facts(unit, &r_clone, &own_clone, &subject_path)
                            },
                        )
                    }
                })
                .expect("spawn thread")
                .join()
                .expect("join thread")
                .expect("parse observer");

            let obs_facts = obs_facts.expect("unit produced").expect("extract_facts succeeded");
            let facts_section = publish_facts(&obs_facts, &mut store).expect("publish_facts");
            shard.facts = Some(facts_section);
            let shard_bytes = shard.to_bytes();
            assert!(Shard::from_bytes(&shard_bytes).unwrap().facts.is_some());
            shard_items.push((obs.id, shard_bytes));
            extracted.push(obs_facts);
        }

        Fixture { tree, store, shards: BuiltShards { items: shard_items }, files_map, extracted }
    }

    fn path(&self, rel: &str) -> Vec<u8> {
        format!("{}/{rel}", self.tree.root().to_string_lossy()).into_bytes()
    }

    fn fold_with(&self, opts: &mut FoldOptions) -> Result<FoldOutput, FoldError> {
        fold(&self.shards, &self.store.blobs, &self.files_map, opts)
    }

    fn fold_default(&self) -> FoldOutput {
        self.fold_with(&mut FoldOptions::new(rule())).expect("fold succeeds")
    }

    /// Finds the pre-image key of an entity by its display name across extracted ownership facts.
    fn key_named(&self, target: &str) -> Digest {
        for obs in &self.extracted {
            for (blob, _) in obs.blobs.values() {
                if let Some(payload) = blob.row(FACT_KIND_OWNERSHIP) {
                    let fact = OwnershipFact::from_bytes(payload).unwrap();
                    for ent in fact.entities {
                        if ent.name == target || ent.name.split('(').next() == Some(target) {
                            return ent.key;
                        }
                    }
                }
            }
        }
        panic!("no entity named `{target}` in extracted ownership facts");
    }
}

// ---------------------------------------------------------------------------
// 1. `fold-ownership-two-observers`
// A forward declaration of a dependency's class seen as owned in one observer stays.

#[test]
fn fold_ownership_two_observers() {
    let fx = Fixture::build(
        "fold_own_two",
        &[
            ("dep/dep.h", "namespace legacy { struct Dep { int x; }; }\n"),
            ("fwd.h", "namespace legacy { struct Dep; struct Mine { int y; }; }\n"),
            ("a.cpp", "#include \"fwd.h\"\nlegacy::Dep *p = nullptr;\nlegacy::Mine m;\n"),
            ("b.cpp", "#include \"dep.h\"\n#include \"fwd.h\"\nlegacy::Dep d;\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let out = fx.fold_default();
    let dep_key = fx.key_named("legacy::Dep");
    let mine_key = fx.key_named("legacy::Mine");

    // Dep was seen as owned in a.cpp and dependency in b.cpp -> S1 stays!
    assert_eq!(out.stay_set.get(&dep_key), Some(&[StayReason::S1Dependency][..]));
    // Because a.cpp saw Dep through an owned forward decl, Dep is in `kept` too!
    assert!(out.stay_set.kept.binary_search(&dep_key).is_ok());
    // Mine is owned everywhere -> moves!
    assert!(!out.stay_set.contains(&mine_key));
}

// ---------------------------------------------------------------------------
// 2. `fold-declared-only`

#[test]
fn fold_declared_only() {
    let fx = Fixture::build(
        "fold_decl_only",
        &[
            (
                "api.h",
                "namespace legacy {\n\
                 void external_only(int);\n\
                 void defined_in_b(int);\n\
                 extern int ext_var;\n\
                 void deleted_fn() = delete;\n\
                 }\n",
            ),
            ("a.cpp", "#include \"api.h\"\n"),
            ("b.cpp", "#include \"api.h\"\nnamespace legacy { void defined_in_b(int) {} }\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let out = fx.fold_default();
    let k_ext = fx.key_named("legacy::external_only");
    let k_def = fx.key_named("legacy::defined_in_b");
    let k_var = fx.key_named("legacy::ext_var");
    let k_deleted = fx.key_named("legacy::deleted_fn");

    assert_eq!(out.stay_set.get(&k_ext), Some(&[StayReason::S2DeclaredOnly][..]));
    assert_eq!(out.stay_set.get(&k_var), Some(&[StayReason::S2DeclaredOnly][..]));
    // Defined in b.cpp -> moves!
    assert!(!out.stay_set.contains(&k_def));
    // Deleted function counts as defined -> moves!
    assert!(!out.stay_set.contains(&k_deleted));
}

// ---------------------------------------------------------------------------
// 3. `fold-members-disposition-all-movers`

#[test]
fn fold_members_disposition_all_movers() {
    let fx = Fixture::build(
        "fold_mem_movers",
        &[
            ("h.h", "namespace legacy {\nstruct A { int x; };\nvoid f() {}\n}\n"),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let out = fx.fold_default();
    let part = out.file_parts.get(&fx.path("h.h")).expect("file basis part for h.h");
    assert_eq!(part.blocks.len(), 1);
    assert_eq!(part.blocks[0].disposition, BlockDisposition::AllMovers);
    assert!(part.blocks[0].runs.is_empty());
}

// ---------------------------------------------------------------------------
// 4. `fold-members-disposition-mixed`

#[test]
fn fold_members_disposition_mixed() {
    let fx = Fixture::build(
        "fold_mem_mixed",
        &[
            ("dep/dep.h", "namespace legacy { struct Dep {}; }\n"),
            (
                "h.h",
                "namespace legacy {\n\
                 struct Mover {};\n\
                 struct Dep;\n\
                 }\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let out = fx.fold_default();
    let dep_key = fx.key_named("legacy::Dep");
    let part = out.file_parts.get(&fx.path("h.h")).expect("file basis part for h.h");
    assert_eq!(part.blocks.len(), 1);
    assert_eq!(part.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(part.blocks[0].runs.len(), 1);
    assert_eq!(part.blocks[0].runs[0].keys, vec![dep_key]);
}

// ---------------------------------------------------------------------------
// 5. `fold-members-all-stayers-with-skipped-group-is-mixed`

#[test]
fn fold_members_all_stayers_with_skipped_group_is_mixed() {
    let fx = Fixture::build(
        "fold_mem_skipped",
        &[
            ("dep/dep.h", "namespace legacy { struct Dep {}; }\n"),
            (
                "h.h",
                "namespace legacy {\n\
                 struct Dep;\n\
                 #if 0\n\
                 struct HiddenMover {};\n\
                 #endif\n\
                 }\n",
            ),
            ("a.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
            ("b.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    // Verify the raw members fact captured `has_skipped_group = true`.
    let h_path = fx.path("h.h");
    let saw_skipped = fx.extracted[0].blobs.values().any(|(blob, _)| {
        blob.file == h_path
            && blob
                .row(FACT_KIND_MEMBERS)
                .is_some_and(|p| MembersFact::from_bytes(p).unwrap().openings[0].has_skipped_group)
    });
    assert!(saw_skipped, "expected MembersFact to record has_skipped_group");

    let out = fx.fold_default();
    let part = out.file_parts.get(&h_path).expect("file basis part for h.h");
    assert_eq!(part.blocks.len(), 1);
    // Every visible member is a stayer, yet because a skipped group lies at
    // member level, disposition MUST be Mixed (not AllStayers) per 09 §5.2!
    assert_eq!(part.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(part.blocks[0].runs.len(), 1);
}

// ---------------------------------------------------------------------------
// 6. `fold-runs-by-file-bytes`

#[test]
fn fold_runs_by_file_bytes() {
    // S1 and S2 are separated ONLY by whitespace + C++ comments -> ONE run.
    // S3 is separated from S2 by a preprocessor directive (`#define SEP 1`) -> NEW run.
    // M is a mover -> keeps block Mixed.
    let h_src = "\
namespace legacy {
struct S1;
// line comment between S1 and S2
/* block comment */
struct S2;
#define SEP 1
struct S3;
struct Mover {};
}
";
    let fx = Fixture::build(
        "fold_runs_bytes",
        &[
            ("dep/dep.h", "namespace legacy { struct S1 {}; struct S2 {}; struct S3 {}; }\n"),
            ("h.h", h_src),
            ("a.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let out = fx.fold_default();
    let k1 = fx.key_named("legacy::S1");
    let k2 = fx.key_named("legacy::S2");
    let k3 = fx.key_named("legacy::S3");

    let part = out.file_parts.get(&fx.path("h.h")).expect("file basis part");
    assert_eq!(part.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(part.blocks[0].runs.len(), 2, "expected 2 runs: [S1, S2] and [S3]");

    let r0 = &part.blocks[0].runs[0];
    let r1 = &part.blocks[0].runs[1];
    assert!(r0.keys.contains(&k1) && r0.keys.contains(&k2) && r0.keys.len() == 2);
    assert_eq!(r1.keys, vec![k3]);
    let s0 = &h_src[r0.lo as usize..r0.hi as usize];
    let s1 = &h_src[r1.lo as usize..r1.hi as usize];
    assert!(s0.starts_with("struct S1") && s0.ends_with("struct S2;"), "run0={s0:?}");
    assert_eq!(s1, "struct S3;");
}

// ---------------------------------------------------------------------------
// 7. `fold-s7-primary-stays`

#[test]
fn fold_s7_primary_stays() {
    let fx = Fixture::build(
        "fold_s7",
        &[
            ("dep/dep.h", "namespace legacy { template <typename T> struct Box { T v; }; }\n"),
            (
                "spec.h",
                "#include \"dep.h\"\n\
                 namespace legacy {\n\
                 template <> struct Box<int> { int v; };\n\
                 template <typename T> struct Box<T*> { T *v; };\n\
                 template <typename T> Box(T) -> Box<T>;\n\
                 struct OwnedMover {};\n\
                 }\n",
            ),
            ("a.cpp", "#include \"spec.h\"\nlegacy::Box<int> bi;\nlegacy::Box<int*> bp;\n"),
            ("b.cpp", "#include \"spec.h\"\nlegacy::OwnedMover m;\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let out = fx.fold_default();
    let box_key = fx.key_named("legacy::Box");
    let mover_key = fx.key_named("legacy::OwnedMover");

    assert!(out.stay_set.contains(&box_key), "primary Box must stay via S1");
    assert!(!out.stay_set.contains(&mover_key), "OwnedMover must move");

    // Every member of `spec.h`'s block except OwnedMover (Box<int>, Box<T*>, guide) must stay!
    let part = out.file_parts.get(&fx.path("spec.h")).expect("file basis part");
    assert_eq!(part.blocks[0].disposition, BlockDisposition::Mixed);
    let run_keys: Vec<Digest> =
        part.blocks[0].runs.iter().flat_map(|r| r.keys.iter().copied()).collect();
    assert!(
        run_keys.len() >= 3,
        "expected explicit spec, partial spec and deduction guide to stay via S7; got {run_keys:?}"
    );
    for k in &run_keys {
        assert!(out.stay_set.contains(k), "member {k} must be in stay set");
    }
}

// ---------------------------------------------------------------------------
// 8. `fold-existing-two-classes`

#[test]
fn fold_existing_two_classes() {
    let fx = Fixture::build(
        "fold_existing_two",
        &[
            ("to_a.h", "namespace acme { struct PublicRes {}; static int local_a = 1; }\n"),
            ("to_b.h", "namespace acme { static int local_b = 2; }\n"),
            ("a.cpp", "#include \"to_a.h\"\nnamespace legacy { struct M {}; }\n"),
            ("b.cpp", "#include \"to_a.h\"\n#include \"to_b.h\"\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let out = fx.fold_default();
    // Program-wide `acme::PublicRes` is in `existing` once (keyed by KeyId).
    assert_eq!(out.residents.existing.len(), 1);
    // File-local `local_a` (in to_a.h) and `local_b` (in to_b.h) are in `existing_local`
    // keyed by `(KeyId, file)`!
    assert_eq!(out.residents.existing_local.len(), 2);
    let local_files: Vec<Vec<u8>> =
        out.residents.existing_local.iter().map(|r| r.file.clone()).collect();
    assert!(local_files.contains(&fx.path("to_a.h")));
    assert!(local_files.contains(&fx.path("to_b.h")));
}

// ---------------------------------------------------------------------------
// 9. `fold-policy-stay`, 10. `fold-policy-entry-names-nothing`,
// 11. `fold-policy-change-no-new-facts`

#[test]
fn fold_policy_stay() {
    let fx = Fixture::build(
        "fold_pol_stay",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 struct KeepMe {};\n\
                 struct MoveMe {};\n\
                 namespace internal { struct SubKeep {}; }\n\
                 }\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[])],
    );
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse("stay legacy::KeepMe\nstay-namespace legacy::internal\n").unwrap();
    let out = fx.fold_with(&mut opts).unwrap();

    let k_keep = fx.key_named("legacy::KeepMe");
    let k_move = fx.key_named("legacy::MoveMe");
    let k_sub = fx.key_named("legacy::internal::SubKeep");
    assert_eq!(out.stay_set.get(&k_keep), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out.stay_set.get(&k_sub), Some(&[StayReason::S3Policy][..]));
    assert!(!out.stay_set.contains(&k_move));
}

#[test]
fn fold_policy_entry_names_nothing() {
    let fx = Fixture::build(
        "fold_pol_missing",
        &[("a.cpp", "namespace legacy { struct Real {}; }\n")],
        &[("a.cpp", &[])],
    );
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse("stay legacy::DoesNotExist\n").unwrap();
    let err = fx.fold_with(&mut opts).unwrap_err();
    assert!(
        matches!(err, FoldError::PolicyNamesNothing { .. }),
        "expected PolicyNamesNothing, got {err:?}"
    );
    assert!(err.to_string().contains("legacy::DoesNotExist"), "{err}");
}

#[test]
fn fold_policy_change_no_new_facts() {
    // Re-folding the EXACT SAME raw fact blobs with a changed policy produces a
    // different basis without re-parsing or writing any new facts!
    let fx = Fixture::build(
        "fold_pol_change",
        &[
            ("h.h", "namespace legacy { struct A {}; struct B {}; }\n"),
            ("a.cpp", "#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[])],
    );
    let blob_count_before = fx.store.blobs.len();
    let out1 = fx.fold_default();
    assert!(out1.stay_set.entries.is_empty());

    let mut opts2 = FoldOptions::new(rule());
    opts2.policy = Policy::parse("stay legacy::A\n").unwrap();
    let out2 = fx.fold_with(&mut opts2).unwrap();

    // No new facts were parsed or written; basis updated purely by re-folding existing blobs.
    assert_eq!(fx.store.blobs.len(), blob_count_before);
    assert_ne!(out1.root_digest, out2.root_digest);
    assert!(out2.stay_set.contains(&fx.key_named("legacy::A")));
    assert_eq!(
        out2.file_parts.get(&fx.path("h.h")).unwrap().blocks[0].disposition,
        BlockDisposition::Mixed
    );
}

// ---------------------------------------------------------------------------
// 18. `facts-blob-written-once`
// Also verifies raw facts are NEVER filtered by stay set in map (mutation #5).

#[test]
fn facts_blob_written_once() {
    let fx = Fixture::build(
        "facts_once",
        &[
            ("dep/dep.h", "namespace legacy { struct Dep {}; }\n"),
            ("shared.h", "namespace legacy { struct Shared { int v; }; }\n"),
            ("u1.cpp", "#include \"dep.h\"\n#include \"shared.h\"\nlegacy::Shared s1;\n"),
            ("u2.cpp", "#include \"dep.h\"\n#include \"shared.h\"\nlegacy::Shared s2;\n"),
            ("u3.cpp", "#include \"shared.h\"\nlegacy::Shared s3;\n"),
        ],
        &[("u1.cpp", &[]), ("u2.cpp", &[]), ("u3.cpp", &[])],
    );
    let shared_path = fx.path("shared.h");
    let shared_blobs: Vec<Digest> = fx
        .extracted
        .iter()
        .map(|obs| {
            obs.blobs
                .iter()
                .find(|(_, (b, _))| b.file == shared_path)
                .map(|(&id, _)| id)
                .expect("shared.h blob present")
        })
        .collect();
    // All 3 observers produced the EXACT SAME content digest for shared.h!
    assert_eq!(shared_blobs[0], shared_blobs[1]);
    assert_eq!(shared_blobs[1], shared_blobs[2]);
    // And `CountingStore::put_blob` was called ONCE (never rewritten)!
    assert_eq!(fx.store.writes.get(&shared_blobs[0]), Some(&1));

    // Also verify raw fact blobs contain ALL entities (both dependency `Dep` and owned `Shared`)
    // with zero stay-set filtering during map extraction!
    let dep_path = fx.path("dep/dep.h");
    let dep_blob_id = fx.extracted[0]
        .blobs
        .iter()
        .find(|(_, (b, _))| b.file == dep_path)
        .map(|(&id, _)| id)
        .expect("dep.h blob present");
    let dep_blob = FactBlob::from_bytes(&fx.store.blobs[&dep_blob_id]).unwrap();
    let dep_own = OwnershipFact::from_bytes(dep_blob.row(FACT_KIND_OWNERSHIP).unwrap()).unwrap();
    assert!(dep_own.entities.iter().any(|e| e.name == "legacy::Dep" && e.dependency));

    // Fold reads the shared blob once across all 3 observers.
    let out = fx.fold_default();
    assert!(out.total_blob_refs > out.distinct_blobs);
}
