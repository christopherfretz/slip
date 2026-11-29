//! Multi-observer C++ end-to-end tests for raw fact extraction, content-addressed
//! fact blobs, the fold engine and the basis (`spec/migrate.md`, `docs/wp/WP-175.md`).

#![allow(clippy::similar_names, reason = "short fixture/file-part variable names in fold tests")]

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::migrate::{
    BlockDisposition, BlockRefusalKind, FACT_KIND_MEMBERS, FACT_KIND_OWNERSHIP, FactBlob,
    MembersFact, MigrateRule, OwnershipFact, Policy, StayReason,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Shard};
use slip_reduce::Shards;
use slip_reduce::fold::{FoldError, FoldOptions, FoldOutput, fold};
use slip_refactor::relocate::{
    BlobSink, ObserverFacts, digest_options, extract_facts, extract_facts_from_digest,
    publish_facts,
};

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
    items: Vec<(Digest, String, Vec<u8>)>,
}

impl Shards for BuiltShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.items[index].2.clone()))
    }
    fn len(&self) -> usize {
        self.items.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.items[index].0
    }
    fn observer_file(&self, index: usize) -> Option<String> {
        Some(self.items[index].1.clone())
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
            shard_items.push((obs.id, format!("{root_str}/{main}"), shard_bytes));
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
    opts.policy = Policy::parse("stay legacy::KeepMe\nstay legacy::internal::*\n").unwrap();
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
        &[("a.cpp", "namespace legacy { void real_fn() {} }\n")],
        &[("a.cpp", &[])],
    );
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse("stay legacy::does_not_exist()\n").unwrap();
    let err = fx.fold_with(&mut opts).unwrap_err();
    assert!(
        matches!(err, FoldError::PolicyNamesNothing { .. }),
        "expected PolicyNamesNothing, got {err:?}"
    );
    assert_eq!(err.to_string(), "policy: stay legacy::does_not_exist() names no entity");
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

// ---------------------------------------------------------------------------
// FR1 B1: `fold-members-nested-stayer`

#[test]
fn fold_members_nested_stayer() {
    let h_src = "\
namespace legacy {
  namespace a {
    struct Dep;
  }
  struct Mine {};
}
";
    let fx = Fixture::build(
        "fold_mem_nested_stayer",
        &[
            ("dep/dep.h", "namespace legacy { namespace a { struct Dep {}; } }\n"),
            ("h.h", h_src),
            ("a.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let out = fx.fold_default();
    let dep_key = fx.key_named("legacy::a::Dep");
    let mine_key = fx.key_named("legacy::Mine");
    assert!(out.stay_set.contains(&dep_key));
    assert!(!out.stay_set.contains(&mine_key));

    let part = out.file_parts.get(&fx.path("h.h")).expect("file basis part for h.h");
    assert_eq!(part.blocks.len(), 2, "expected outer `legacy` and inner `a` openings");
    // Outer opening (`namespace legacy`) contains nested stayer `Dep` + mover `Mine` -> Mixed!
    // (Must NOT fold to AllMovers, which would move Dep into `acme::a`!)
    assert_eq!(part.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(
        part.blocks[0].runs.is_empty(),
        "outer opening has no direct stayers; runs belong at innermost level"
    );
    // Inner opening (`namespace a`) sits inside a Mixed outer opening and holds `Dep` -> Mixed,
    // with the stayer run written at the innermost level!
    assert_eq!(part.blocks[1].disposition, BlockDisposition::Mixed);
    assert_eq!(part.blocks[1].runs.len(), 1);
    assert_eq!(part.blocks[1].runs[0].keys, vec![dep_key]);
    let run_slice = &h_src[part.blocks[1].runs[0].lo as usize..part.blocks[1].runs[0].hi as usize];
    assert_eq!(run_slice, "struct Dep;");

    // Also verify all-stayers nested openings (no movers, no skipped group) stay AllStayers.
    let fx_all = Fixture::build(
        "fold_mem_nested_all_stayers",
        &[
            ("dep/dep.h", "namespace legacy { namespace a { struct Dep {}; } }\n"),
            ("h.h", "namespace legacy { namespace a { struct Dep; } }\n"),
            ("a.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out_all = fx_all.fold_default();
    let part_all = out_all.file_parts.get(&fx_all.path("h.h")).expect("part");
    assert_eq!(part_all.blocks.len(), 2);
    assert_eq!(part_all.blocks[0].disposition, BlockDisposition::AllStayers);
    assert_eq!(part_all.blocks[1].disposition, BlockDisposition::AllStayers);
    assert!(part_all.blocks[0].runs.is_empty());
    assert!(part_all.blocks[1].runs.is_empty());
}

// ---------------------------------------------------------------------------
// FR1 MF1: out-of-line member definitions keyed by enclosing namespace-scope unit

#[test]
fn fold_members_out_of_line_dependency_member() {
    let h_src = "\
namespace legacy {
void Dep::f() {}
int Dep::x = 0;
struct Mine {};
}
";
    let fx = Fixture::build(
        "fold_mem_ool_dep",
        &[
            ("dep/dep.h", "namespace legacy { struct Dep { void f(); static int x; }; }\n"),
            ("impl.cpp", &format!("#include \"dep.h\"\n{h_src}")),
        ],
        &[("impl.cpp", &[])],
    );
    let out = fx.fold_default();
    let dep_key = fx.key_named("legacy::Dep");
    let mine_key = fx.key_named("legacy::Mine");
    assert!(out.stay_set.contains(&dep_key));
    assert!(!out.stay_set.contains(&mine_key));

    let part = out.file_parts.get(&fx.path("impl.cpp")).expect("file basis part for impl.cpp");
    assert_eq!(part.blocks.len(), 1);
    assert_eq!(
        part.blocks[0].disposition,
        BlockDisposition::Mixed,
        "out-of-line definitions of Dep::f and Dep::x must stay with Dep (block must be Mixed)"
    );
    assert_eq!(part.blocks[0].runs.len(), 1);
    assert_eq!(part.blocks[0].runs[0].keys, vec![dep_key]);
    let full_src = format!("#include \"dep.h\"\n{h_src}");
    let run_txt = &full_src[part.blocks[0].runs[0].lo as usize..part.blocks[0].runs[0].hi as usize];
    assert!(
        run_txt.contains("void Dep::f() {}") && run_txt.contains("int Dep::x = 0;"),
        "expected stayer run to cover both out-of-line definitions, got {run_txt:?}"
    );
}

// ---------------------------------------------------------------------------
// FR1 MF3: residents must be owned (`dep/acme.h` must not produce residents)

#[test]
fn fold_existing_excludes_readonly_dep_entities() {
    let fx = Fixture::build(
        "fold_existing_owned_only",
        &[
            ("dep/acme.h", "namespace acme { struct DepThing {}; static int dep_loc = 1; }\n"),
            ("own_acme.h", "namespace acme { struct OwnedRes {}; }\n"),
            ("a.cpp", "#include \"dep/acme.h\"\nnamespace legacy { struct M {}; }\n"),
            ("b.cpp", "#include \"dep/acme.h\"\n#include \"own_acme.h\"\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let out = fx.fold_default();
    // Only `acme::OwnedRes` (in owned `own_acme.h`) counts as a resident; `dep/acme.h`'s
    // `DepThing` and `dep_loc` are read-only dependency entities and MUST be excluded!
    assert_eq!(out.residents.existing.len(), 1);
    assert!(out.residents.existing_local.is_empty());

    // When ONLY `dep/acme.h` declares under `acme`, residents must be completely empty.
    let fx_dep_only = Fixture::build(
        "fold_existing_dep_only",
        &[
            ("dep/acme.h", "namespace acme { struct DepThing {}; }\n"),
            ("a.cpp", "#include \"dep/acme.h\"\nnamespace legacy { struct M {}; }\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out_dep_only = fx_dep_only.fold_default();
    assert!(
        out_dep_only.residents.existing.is_empty(),
        "dep/acme.h must not produce owned residents"
    );
    assert!(out_dep_only.residents.existing_local.is_empty());
}

// ---------------------------------------------------------------------------
// FR1 SF1: owned `template<> struct Tr<Mine>` of dependency template is S1, not in `kept`;
// `defined.rs` records only owned files.

#[test]
fn fold_kept_excludes_spec_of_dependency_template_and_readonly_decls() {
    let fx = Fixture::build(
        "fold_sf1_kept_spec",
        &[
            (
                "dep/dep.h",
                "namespace legacy {\n\
                 template <typename T> struct Tr { static constexpr int v = 0; };\n\
                 void dep_extern_fn();\n\
                 }\n",
            ),
            (
                "own.h",
                "#include \"dep/dep.h\"\n\
                 namespace legacy {\n\
                 struct Mine {};\n\
                 template <> struct Tr<Mine> { static constexpr int v = 1; };\n\
                 }\n",
            ),
            ("a.cpp", "#include \"own.h\"\nint x = legacy::Tr<legacy::Mine>::v;\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out = fx.fold_default();
    let tr_key = fx.key_named("legacy::Tr");
    let tr_mine_key = fx.key_named("legacy::Tr<legacy::Mine>");
    let dep_fn_key = fx.key_named("legacy::dep_extern_fn");
    let mine_key = fx.key_named("legacy::Mine");

    assert!(!out.stay_set.contains(&mine_key));
    assert!(out.stay_set.contains(&tr_key));
    assert!(
        out.stay_set.get(&tr_mine_key).is_some_and(|rs| rs.contains(&StayReason::S1Dependency)),
        "owned specialisation of dependency template must be S1; got {:?}",
        out.stay_set.get(&tr_mine_key)
    );
    assert!(
        out.stay_set.kept.binary_search(&tr_mine_key).is_err(),
        "specialisation of dependency template must NOT appear in kept"
    );
    // `dep_extern_fn` is declared ONLY in read-only `dep/dep.h`, so `defined.rs` must not emit S2
    // for it and it must not appear in `kept`.
    assert_eq!(out.stay_set.get(&dep_fn_key), Some(&[StayReason::S1Dependency][..]));
    assert!(out.stay_set.kept.binary_search(&dep_fn_key).is_err());
}

// ---------------------------------------------------------------------------
// FR1 SF2 (`7b130c29`, `09` §4 S2): class members hold their class iff virtual or used

#[test]
fn fold_s2_class_members_cxx_rules() {
    let fx = Fixture::build(
        "fold_sf2_class_members",
        &[
            (
                "types.h",
                "namespace legacy {\n\
                 struct NonCopyable {\n\
                   NonCopyable() = default;\n\
                 private:\n\
                   NonCopyable(const NonCopyable &);\n\
                 };\n\
                 struct UnusedStatic { static int u; };\n\
                 struct HasVirtual { virtual void v(); };\n\
                 struct CalledMethod { void m(); };\n\
                 struct AddrTaken { static void s(); };\n\
                 struct UsedStatic { static int x; };\n\
                 struct ImplicitCopy { ImplicitCopy() = default; ImplicitCopy(const ImplicitCopy &); };\n\
                 struct ImplicitConv { operator int() const; };\n\
                 struct ImplicitDtor { ImplicitDtor() = default; ~ImplicitDtor(); };\n\
                 struct DefinedElsewhere { void f(); };\n\
                 }\n",
            ),
            (
                "use.cpp",
                "#include \"types.h\"\n\
                 void use_all(legacy::CalledMethod &cm, legacy::ImplicitCopy &ic, legacy::ImplicitConv &cv, legacy::DefinedElsewhere &de) {\n\
                   legacy::NonCopyable nc;\n\
                   (void)nc;\n\
                   cm.m();\n\
                   auto p = &legacy::AddrTaken::s;\n\
                   (void)p;\n\
                   int v = legacy::UsedStatic::x;\n\
                   (void)v;\n\
                   legacy::ImplicitCopy copy_it = ic;\n\
                   (void)copy_it;\n\
                   int converted = cv;\n\
                   (void)converted;\n\
                   legacy::ImplicitDtor d;\n\
                   (void)d;\n\
                   de.f();\n\
                 }\n",
            ),
            (
                "def.cpp",
                "#include \"types.h\"\n\
                 namespace legacy { void DefinedElsewhere::f() {} }\n",
            ),
        ],
        &[("use.cpp", &[]), ("def.cpp", &[])],
    );
    let out = fx.fold_default();

    // Unused non-virtual members MUST NOT pin their class!
    let k_noncopy = fx.key_named("legacy::NonCopyable");
    let k_unused_static = fx.key_named("legacy::UnusedStatic");
    let k_defined = fx.key_named("legacy::DefinedElsewhere");
    assert!(
        !out.stay_set.contains(&k_noncopy),
        "C++03 private unused copy ctor must NOT pin NonCopyable"
    );
    assert!(
        !out.stay_set.contains(&k_unused_static),
        "unused static data member must NOT pin UnusedStatic"
    );
    assert!(
        !out.stay_set.contains(&k_defined),
        "member defined in def.cpp must NOT pin DefinedElsewhere"
    );

    // Virtual or used declared-only members MUST pin their class unit via S2DeclaredOnly!
    for name in [
        "legacy::HasVirtual",
        "legacy::CalledMethod",
        "legacy::AddrTaken",
        "legacy::UsedStatic",
        "legacy::ImplicitCopy",
        "legacy::ImplicitConv",
        "legacy::ImplicitDtor",
    ] {
        let k = fx.key_named(name);
        assert_eq!(
            out.stay_set.get(&k),
            Some(&[StayReason::S2DeclaredOnly][..]),
            "expected {name} to stay via S2DeclaredOnly"
        );
    }
}

// ---------------------------------------------------------------------------
// FR1 SF6: `stay legacy::compat::*` and normalised signature matching in real C++

#[test]
fn fold_policy_wildcard_and_normalised_signature_cxx() {
    let fx = Fixture::build(
        "fold_sf6_policy_cxx",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 struct Mine {};\n\
                 void hash_value(const Mine &) {}\n\
                 namespace compat { struct Old {}; }\n\
                 }\n",
            ),
            ("a.cpp", "#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[])],
    );
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse(
        "stay legacy::hash_value(const legacy::Mine&)\n\
         stay legacy::compat::*\n",
    )
    .unwrap();
    let out = fx.fold_with(&mut opts).unwrap();

    let k_hash = fx.key_named("legacy::hash_value");
    let k_old = fx.key_named("legacy::compat::Old");
    let k_mine = fx.key_named("legacy::Mine");
    assert_eq!(out.stay_set.get(&k_hash), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out.stay_set.get(&k_old), Some(&[StayReason::S3Policy][..]));
    assert!(!out.stay_set.contains(&k_mine));
}

// ---------------------------------------------------------------------------
// FR1 M12: `AllStayers` block disposition end-to-end in C++

#[test]
fn fold_members_disposition_all_stayers() {
    let fx = Fixture::build(
        "fold_mem_all_stayers",
        &[
            ("dep/dep.h", "namespace legacy { struct Dep {}; }\n"),
            ("h.h", "namespace legacy { struct Dep; }\n"),
            ("a.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out = fx.fold_default();
    let part = out.file_parts.get(&fx.path("h.h")).expect("part for h.h");
    assert_eq!(part.blocks.len(), 1);
    assert_eq!(part.blocks[0].disposition, BlockDisposition::AllStayers);
    assert!(part.blocks[0].runs.is_empty());
}

// ---------------------------------------------------------------------------
// FR1 MF2: Real heavy-unit benchmark (`bits/stdc++.h` + 8 std headers +
// 10 / 400 / 1,600 openings scaling). Run in `--release` with `--ignored --nocapture`.

#[test]
#[ignore = "MF2 performance benchmark; run in --release with --ignored --nocapture"]
#[allow(clippy::too_many_lines, reason = "self-contained release benchmark harness for MF2")]
fn mf2_perf_benchmark_std_headers_and_openings() {
    use std::fmt::Write as _;
    use std::time::Instant;

    let sys_includes: Vec<String> = [
        "/usr/include/c++/14",
        "/usr/include/aarch64-linux-gnu/c++/14",
        "/usr/include/c++/14/backward",
        "/usr/lib/llvm-19/lib/clang/19/include",
        "/usr/local/include",
        "/usr/include/aarch64-linux-gnu",
        "/usr/include",
    ]
    .iter()
    .filter(|p| std::path::Path::new(p).exists())
    .flat_map(|p| ["-isystem".to_owned(), (*p).to_owned()])
    .collect();

    let run_case = |label: &str, header_prefix: &str, num_openings: usize| {
        let mut src = String::from(header_prefix);
        src.push_str("\nnamespace acme { struct ExistingRes {}; }\n");
        for i in 0..num_openings {
            let _ = writeln!(
                src,
                "namespace legacy {{\nstruct S_{i} {{ int v = {i}; }};\nvoid fn_{i}(const S_{i} &) {{}}\n}}"
            );
        }
        let tree = Tree::new(&common::work_root(), label, &[("unit.cpp", src.as_bytes())]).unwrap();
        let root_str = tree.root().to_string_lossy().into_owned();
        let ownership = Ownership {
            owned: vec![root_str.as_bytes().to_vec()],
            readonly: vec![b"/usr".to_vec()],
            rebuilt: Vec::new(),
        };
        let mut extra: Vec<&str> = sys_includes.iter().map(String::as_str).collect();
        if label.starts_with("bits_") {
            extra.push("-include");
            extra.push("bits/stdc++.h");
        }
        let obs = tree.observer("unit.cpp", "c++20", &extra);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let r = rule();
        let key_rules = slip_model::keys::RuleTable::new(vec![r.to_key_rule()]).unwrap();

        let t_total = Instant::now();
        let (_, metrics) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut parse_done = Instant::now();
                slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                    parse_done = Instant::now();
                    let subject_path = |f: FileId| -> Vec<u8> {
                        unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                    };
                    let pp_total = unit.pp_record().map_or(0usize, |pp| {
                        pp.conds().len() + pp.incs().len() + pp.defs().len() + pp.undefs().len()
                    });
                    let decls = unit.ast().decls.len();

                    let t_dig = Instant::now();
                    let ro_files =
                        slip_digest::ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subject_path);
                    let input = slip_digest::Input {
                        ast: unit.ast(),
                        sm: unit.sm(),
                        subject_path: &subject_path,
                    };
                    let d_opts = digest_options(&key_rules, &ro_files);
                    let digest_out = slip_digest::digest(&input, &d_opts);
                    let digest_dt = t_dig.elapsed();

                    let t_ext = Instant::now();
                    let facts =
                        extract_facts_from_digest(unit, &digest_out, &r, &ownership, &subject_path)
                            .expect("extract_facts_from_digest");
                    let extract_dt = t_ext.elapsed();

                    (
                        parse_done.duration_since(t_total),
                        digest_dt,
                        extract_dt,
                        pp_total,
                        decls,
                        facts.blobs.len(),
                        unit.errors(),
                    )
                })
                .expect("parse_observer_with")
            })
            .unwrap()
            .join()
            .unwrap();
        let (parse_dt, digest_dt, extract_dt, pp_total, decls, blobs, errors) =
            metrics.expect("unit produced");
        let parse_ms = parse_dt.as_secs_f64() * 1000.0;
        let digest_ms = digest_dt.as_secs_f64() * 1000.0;
        let extract_ms = extract_dt.as_secs_f64() * 1000.0;
        let pct_parse = extract_ms / parse_ms * 100.0;
        let pct_both = extract_ms / (parse_ms + digest_ms) * 100.0;
        eprintln!(
            "MF2 [{label}] openings={num_openings} decls={decls} pp_records={pp_total} errors={errors} blobs={blobs}: \
             parse={parse_ms:.1}ms, digest={digest_ms:.1}ms, extract_facts_from_digest={extract_ms:.2}ms \
             ({pct_parse:.2}% of parse, {pct_both:.2}% of parse+digest)"
        );
    };

    let eight_std = "\
#include <algorithm>
#include <functional>
#include <iostream>
#include <map>
#include <memory>
#include <string>
#include <unordered_map>
#include <vector>
";
    run_case("std8_10", eight_std, 10);
    run_case("std8_400", eight_std, 400);
    run_case("std8_1600", eight_std, 1600);
    run_case("std8_6400", eight_std, 6400);
    run_case("bits_stdcpp_10", "", 10);
}

// ---------------------------------------------------------------------------
// Fix Round 2 end-to-end tests (W1–W4, MF2', SF2', S1–S5, O2–O7, N2–N3)

/// W1 & N2: member-level `#include` (exact `move-readonly-include-wrapped` shape,
/// nested openings inside read-only / owned included files, all-mover include,
/// mixed include -> `refuse(include_split)`, and N2 owned included file Mixed block).
#[test]
#[allow(clippy::too_many_lines, reason = "covers all W1 and N2 member-level #include shapes")]
fn fold_w1_n2_member_level_includes() {
    // 1. Exact shape of `tests/transform/migrate/move-readonly-include-wrapped`.
    let fx = Fixture::build(
        "fold_w1_ro_wrapped",
        &[
            ("dep/list.def", "constexpr int dep_a = 1;\nconstexpr int dep_b = 2;\n"),
            (
                "a.cpp",
                "namespace legacy {\n\
                 constexpr int m1 = 10;\n\
                 #include \"dep/list.def\"\n\
                 constexpr int m2 = 20;\n\
                 }\n\
                 static_assert(legacy::m1 == 10);\n\
                 static_assert(legacy::dep_a == 1);\n\
                 static_assert(legacy::dep_b == 2);\n\
                 static_assert(legacy::m2 == 20);\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out = fx.fold_default();
    let k_a = fx.key_named("legacy::dep_a");
    let k_b = fx.key_named("legacy::dep_b");
    assert_eq!(out.stay_set.get(&k_a), Some(&[StayReason::S1Dependency][..]));
    assert_eq!(out.stay_set.get(&k_b), Some(&[StayReason::S1Dependency][..]));
    let fp = out.file_parts.get(&fx.path("a.cpp")).expect("a.cpp file part");
    assert_eq!(fp.blocks.len(), 1);
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp.blocks[0].refusals.is_empty(), "all-stayer RO include must wrap cleanly");
    assert_eq!(fp.blocks[0].runs.len(), 1);
    let src = fx.files_map.get(&fx.path("a.cpp")).unwrap();
    let run = &fp.blocks[0].runs[0];
    let slice = std::str::from_utf8(&src[run.lo as usize..run.hi as usize]).unwrap();
    assert!(slice.contains("#include \"dep/list.def\""), "run must cover include line: `{slice}`");
    assert_eq!(run.keys.len(), 2);

    // 2. Nested namespace inside included read-only file (`b1_other_file_readonly`).
    let fx_ro = Fixture::build(
        "fold_w1_ro_nested",
        &[
            ("dep/inner_ro.h", "namespace a {\nstruct RoThing { void f(); };\n}\n"),
            ("h.h", "namespace legacy {\n#include \"dep/inner_ro.h\"\nstruct Mine {};\n}\n"),
            ("m.cpp", "#include \"h.h\"\nvoid use(legacy::a::RoThing &r) { r.f(); }\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_ro = fx_ro.fold_default();
    let fp_ro = out_ro.file_parts.get(&fx_ro.path("h.h")).unwrap();
    assert_eq!(fp_ro.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_ro.blocks[0].refusals.is_empty());
    assert_eq!(fp_ro.blocks[0].runs.len(), 1);

    // 3. Nested namespace inside included owned file with only stayers (`b1_other_file_owned`).
    let fx_own = Fixture::build(
        "fold_w1_own_stayers",
        &[
            ("inner.h", "namespace a {\nvoid sfn();\n}\n"),
            ("h.h", "namespace legacy {\n#include \"inner.h\"\nstruct Mine {};\n}\n"),
            ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_own = fx_own.fold_default();
    let fp_own_h = out_own.file_parts.get(&fx_own.path("h.h")).unwrap();
    assert_eq!(fp_own_h.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_own_h.blocks[0].refusals.is_empty());
    assert_eq!(fp_own_h.blocks[0].runs.len(), 1);
    let fp_own_in = out_own.file_parts.get(&fx_own.path("inner.h")).unwrap();
    assert_eq!(fp_own_in.blocks[0].disposition, BlockDisposition::AllStayers);
    assert!(fp_own_in.blocks[0].refusals.is_empty());

    // 4. All-mover owned `#include`: moves cleanly without wrap or refusal.
    let fx_mv = Fixture::build(
        "fold_w1_all_movers",
        &[
            ("inc.h", "constexpr int inc_m() { return 10; }\n"),
            (
                "a.cpp",
                "namespace legacy {\n#include \"inc.h\"\nconstexpr int m1() { return 1; }\n}\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out_mv = fx_mv.fold_default();
    let fp_mv = out_mv.file_parts.get(&fx_mv.path("a.cpp")).unwrap();
    assert_eq!(fp_mv.blocks[0].disposition, BlockDisposition::AllMovers);
    assert!(fp_mv.blocks[0].refusals.is_empty());

    // 5. Mixed owned `#include` (`move-include-split-refused` shape) -> `refuse(include_split)`.
    let fx_mix = Fixture::build(
        "fold_w1_include_split",
        &[
            ("mixed.inc", "constexpr int inc_stayer = 1;\nconstexpr int inc_mover = 2;\n"),
            ("a.cpp", "namespace legacy {\n#include \"mixed.inc\"\n}\n"),
        ],
        &[("a.cpp", &[])],
    );
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse("stay legacy::inc_stayer\n").unwrap();
    let out_mix = fx_mix.fold_with(&mut opts).unwrap();
    let k_inc_mover = fx_mix.key_named("legacy::inc_mover");
    let fp_mix = out_mix.file_parts.get(&fx_mix.path("a.cpp")).unwrap();
    assert_eq!(fp_mix.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_mix.blocks[0].runs.is_empty());
    assert_eq!(fp_mix.blocks[0].refusals.len(), 1);
    assert_eq!(fp_mix.blocks[0].refusals[0].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(fp_mix.blocks[0].refusals[0].pins, vec![k_inc_mover]);

    // 6. N2: owned included file with a Mixed nested block whose root opening is in the includer.
    let fx_n2 = Fixture::build(
        "fold_n2_included_root_mixed",
        &[
            ("inner.h", "namespace a {\nvoid sfn();\nstruct Mover {};\n}\n"),
            ("h.h", "namespace legacy {\n#include \"inner.h\"\n}\n"),
            ("m.cpp", "#include \"h.h\"\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_n2 = fx_n2.fold_default();
    let k_mover = fx_n2.key_named("legacy::a::Mover");
    let fp_n2_in = out_n2.file_parts.get(&fx_n2.path("inner.h")).unwrap();
    assert_eq!(fp_n2_in.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_n2_in.blocks[0].runs.is_empty());
    assert_eq!(fp_n2_in.blocks[0].refusals.len(), 1);
    assert_eq!(fp_n2_in.blocks[0].refusals[0].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(fp_n2_in.blocks[0].refusals[0].pins, vec![k_mover]);
    let fp_n2_h = out_n2.file_parts.get(&fx_n2.path("h.h")).unwrap();
    assert_eq!(fp_n2_h.blocks[0].refusals.len(), 1);
    assert_eq!(fp_n2_h.blocks[0].refusals[0].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(fp_n2_h.blocks[0].refusals[0].pins, vec![k_mover]);
}

/// W2 & N3: nested opening written wholly by a macro invocation (wrapped if all-stayers,
/// `refuse(macro_body)` if mixed), and macro-written braces (`OPEN_A`/`CLOSE_A`, `DEP_BEGIN_NS`)
/// with `body_lo == open_offset` refusing `macro_body`.
#[test]
#[allow(clippy::too_many_lines, reason = "covers W2 macro openings and N3 macro braces")]
fn fold_w2_n3_macro_openings_and_braces() {
    // 1. W2 all-stayer macro opening (`b1_macro_opens`).
    let fx = Fixture::build(
        "fold_w2_macro_stayer",
        &[
            (
                "h.h",
                "#define DECL_IN_A(n) namespace a { void n(); }\n\
                 namespace legacy {\n\
                 DECL_IN_A(sfn)\n\
                 struct Mine {};\n\
                 }\n",
            ),
            ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out = fx.fold_default();
    let fp = out.file_parts.get(&fx.path("h.h")).unwrap();
    assert_eq!(fp.blocks.len(), 1);
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp.blocks[0].refusals.is_empty());
    assert_eq!(fp.blocks[0].runs.len(), 1);
    let src = fx.files_map.get(&fx.path("h.h")).unwrap();
    let run = &fp.blocks[0].runs[0];
    let slice = std::str::from_utf8(&src[run.lo as usize..run.hi as usize]).unwrap();
    assert!(slice.contains("DECL_IN_A(sfn)"), "expected macro invocation range, got `{slice}`");

    // 2. W2 mixed macro opening -> `refuse(macro_body)`.
    let fx_mix = Fixture::build(
        "fold_w2_macro_mixed",
        &[(
            "a.cpp",
            "#define DECL_BOTH(s, m) namespace a { void s(); struct m {}; }\n\
             namespace legacy {\n\
             DECL_BOTH(sfn, Mover)\n\
             }\n",
        )],
        &[("a.cpp", &[])],
    );
    let out_mix = fx_mix.fold_default();
    let k_mover = fx_mix.key_named("legacy::a::Mover");
    let fp_mix = out_mix.file_parts.get(&fx_mix.path("a.cpp")).unwrap();
    assert_eq!(fp_mix.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_mix.blocks[0].runs.is_empty());
    assert_eq!(fp_mix.blocks[0].refusals.len(), 1);
    assert_eq!(fp_mix.blocks[0].refusals[0].kind, BlockRefusalKind::MacroBody);
    assert_eq!(fp_mix.blocks[0].refusals[0].pins, vec![k_mover]);

    // 3. N3: macro-written braces (`OPEN_A` / `CLOSE_A` with `body_lo == open_offset`).
    let fx_n3 = Fixture::build(
        "fold_n3_macro_braces",
        &[
            (
                "h.h",
                "#define OPEN_A namespace a {\n\
                 #define CLOSE_A }\n\
                 namespace legacy {\n\
                 OPEN_A\n\
                 void sfn();\n\
                 CLOSE_A\n\
                 struct Mine {};\n\
                 }\n",
            ),
            ("m.cpp", "#include \"h.h\"\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_n3 = fx_n3.fold_default();
    let fp_n3 = out_n3.file_parts.get(&fx_n3.path("h.h")).unwrap();
    assert_eq!(fp_n3.blocks.len(), 2);
    assert_eq!(fp_n3.blocks[1].body_lo, fp_n3.blocks[1].open_offset);
    assert_eq!(fp_n3.blocks[1].refusals.len(), 1);
    assert_eq!(fp_n3.blocks[1].refusals[0].kind, BlockRefusalKind::MacroBody);

    // 4. N3: root block braces from read-only macro (`move-braces-from-macro-refused` shape).
    let fx_ro = Fixture::build(
        "fold_n3_dep_braces",
        &[
            ("dep/ns.h", "#define DEP_BEGIN_NS namespace legacy {\n#define DEP_END_NS }\n"),
            (
                "a.cpp",
                "#include \"dep/ns.h\"\nDEP_BEGIN_NS\nconstexpr int mover() { return 1; }\nDEP_END_NS\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out_ro = fx_ro.fold_default();
    let k_m = fx_ro.key_named("legacy::mover");
    let fp_ro = out_ro.file_parts.get(&fx_ro.path("a.cpp")).unwrap();
    assert_eq!(fp_ro.blocks.len(), 1);
    assert_eq!(fp_ro.blocks[0].body_lo, fp_ro.blocks[0].open_offset);
    assert_eq!(fp_ro.blocks[0].refusals.len(), 1);
    assert_eq!(fp_ro.blocks[0].refusals[0].kind, BlockRefusalKind::MacroBody);
    assert_eq!(fp_ro.blocks[0].refusals[0].pins, vec![k_m]);
}

/// W3: nested unnamed namespaces participate in block dispositions, and an internal-linkage
/// entity declared in a read-only file is S1 (not in `kept`).
#[test]
fn fold_w3_unnamed_nested_namespace_and_ro_internal_s1() {
    let fx = Fixture::build(
        "fold_w3_unnamed_ro",
        &[
            ("dep/dep.h", "namespace legacy { namespace { struct U { void f(); }; } }\n"),
            (
                "h.h",
                "namespace legacy {\n\
                 namespace {\n\
                 void U::f() {}\n\
                 }\n\
                 struct Mine {};\n\
                 }\n",
            ),
            ("m.cpp", "#include \"dep/dep.h\"\n#include \"h.h\"\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out = fx.fold_default();
    let fp = out.file_parts.get(&fx.path("h.h")).unwrap();
    assert_eq!(fp.blocks.len(), 2, "outer legacy and nested unnamed namespace");
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp.blocks[1].disposition, BlockDisposition::Mixed);
    assert_eq!(fp.blocks[1].runs.len(), 1, "void U::f() must be wrapped");
    let u_key = fp.blocks[1].runs[0].keys[0];
    assert_eq!(out.stay_set.get(&u_key), Some(&[StayReason::S1Dependency][..]));
    assert!(
        out.stay_set.kept.binary_search(&u_key).is_err(),
        "read-only internal-linkage U is S1 in every observer and must NOT enter kept"
    );

    // Owned unnamed namespace holding only movers splits surrounding stayer runs.
    let fx_plain = Fixture::build(
        "fold_w3_unnamed_plain",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 void sfn();\n\
                 namespace {\n\
                 struct Hidden {};\n\
                 }\n\
                 void sfn2();\n\
                 struct Mine {};\n\
                 }\n",
            ),
            ("m.cpp", "#include \"h.h\"\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_plain = fx_plain.fold_default();
    let fp_plain = out_plain.file_parts.get(&fx_plain.path("h.h")).unwrap();
    assert_eq!(fp_plain.blocks.len(), 2);
    assert_eq!(fp_plain.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_plain.blocks[0].runs.len(), 2, "unnamed block splits sfn and sfn2");
    assert_eq!(fp_plain.blocks[1].disposition, BlockDisposition::AllMovers);
}

/// W4: members of class-template instantiations (implicit or explicit) key to the
/// primary template's unit in both `members.rs` (`OT<int>::f`, `OT<long>::s`) and
/// `defined.rs` (`TT<int>::m` used -> pins `TT`), while explicit and partial
/// specialisations remain their own units (S7).
#[test]
#[allow(clippy::too_many_lines, reason = "covers OT, TT and explicit/partial spec W4 shapes")]
fn fold_w4_class_template_instantiation_units() {
    // 1. `OT<int>::f` and `OT<long>::s` key to `OT` (`stay legacy::OT`).
    let fx_ot = Fixture::build(
        "fold_w4_ot_members",
        &[
            (
                "h.h",
                "namespace legacy {\ntemplate <class T> struct OT { void f(); static int s; };\n}\n",
            ),
            (
                "c.cpp",
                "#include \"h.h\"\n\
                 namespace legacy {\n\
                 template <> void OT<int>::f() {}\n\
                 template <> int OT<long>::s = 1;\n\
                 struct Mine {};\n\
                 }\n",
            ),
        ],
        &[("c.cpp", &[])],
    );
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse("stay legacy::OT\n").unwrap();
    let out_ot = fx_ot.fold_with(&mut opts).unwrap();
    let k_ot = fx_ot.key_named("legacy::OT");
    assert_eq!(out_ot.stay_set.get(&k_ot), Some(&[StayReason::S3Policy][..]));
    let fp_ot = out_ot.file_parts.get(&fx_ot.path("c.cpp")).unwrap();
    assert_eq!(fp_ot.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_ot.blocks[0].runs.len(), 1);
    assert_eq!(fp_ot.blocks[0].runs[0].keys, vec![k_ot]);

    // 2. `TT<int>::m` used -> S2 pins primary template `TT`, NOT `TT<int>`.
    let fx_tt = Fixture::build(
        "fold_w4_tt_s2",
        &[
            (
                "h.h",
                "namespace legacy {\ntemplate <class T> struct TT { void m(); void n(); };\n}\n",
            ),
            (
                "c.cpp",
                "#include \"h.h\"\n\
                 namespace legacy {\n\
                 template <class T> void TT<T>::n() {}\n\
                 struct Mine {};\n\
                 }\n\
                 void use(legacy::TT<int> &t) { t.m(); }\n",
            ),
        ],
        &[("c.cpp", &[])],
    );
    let out_tt = fx_tt.fold_default();
    let k_tt = fx_tt.key_named("legacy::TT");
    assert_eq!(
        out_tt.stay_set.get(&k_tt),
        Some(&[StayReason::S2DeclaredOnly][..]),
        "using TT<int>::m must pin primary template TT"
    );
    let fp_h = out_tt.file_parts.get(&fx_tt.path("h.h")).unwrap();
    assert_eq!(fp_h.blocks[0].disposition, BlockDisposition::AllStayers);
    let fp_c = out_tt.file_parts.get(&fx_tt.path("c.cpp")).unwrap();
    assert_eq!(fp_c.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_c.blocks[0].runs.len(), 1);
    assert_eq!(fp_c.blocks[0].runs[0].keys, vec![k_tt]);

    // 3. Explicit and partial specialisations remain their own units (S7 ties them to primary).
    let fx_spec = Fixture::build(
        "fold_w4_explicit_partial_own_units",
        &[(
            "a.cpp",
            "namespace legacy {\n\
             template <class T> struct Box { void f() {} };\n\
             template <> struct Box<char> { void f(); };\n\
             template <class T> struct Box<T *> { void f(); };\n\
             void Box<char>::f() {}\n\
             template <class T> void Box<T *>::f() {}\n\
             struct Mine {};\n\
             }\n",
        )],
        &[("a.cpp", &[])],
    );
    let k_box = fx_spec.key_named("legacy::Box");
    let mut member_keys = Vec::new();
    for obs in &fx_spec.extracted {
        for (blob, _) in obs.blobs.values() {
            if blob.file == fx_spec.path("a.cpp")
                && let Some(pl) = blob.row(FACT_KIND_MEMBERS)
            {
                let mf = MembersFact::from_bytes(pl).unwrap();
                for m in &mf.openings[0].members {
                    member_keys.push(m.key);
                }
            }
        }
    }
    let distinct_non_mine: std::collections::BTreeSet<_> =
        member_keys.into_iter().filter(|&k| k != fx_spec.key_named("legacy::Mine")).collect();
    assert!(distinct_non_mine.contains(&k_box));
    assert_eq!(
        distinct_non_mine.len(),
        3,
        "Box, Box<char>, and Box<T *> must have 3 distinct unit keys"
    );
}

/// S1: a written deduction guide for a dependency's template is S1 (not in `kept`),
/// while a written deduction guide for an owned template moves with it (or enters `kept`
/// via S7 if the owned template stays).
#[test]
fn fold_s1_deduction_guide_of_dependency_template() {
    let fx = Fixture::build(
        "fold_s1_guide",
        &[
            ("dep/dep.h", "namespace legacy { template <class T> struct DG { DG(T) {} }; }\n"),
            (
                "c.cpp",
                "#include \"dep/dep.h\"\n\
                 namespace legacy {\n\
                 DG(const char *) -> DG<long>;\n\
                 struct Mine {};\n\
                 }\n",
            ),
        ],
        &[("c.cpp", &[])],
    );
    let out = fx.fold_default();
    let fp = out.file_parts.get(&fx.path("c.cpp")).unwrap();
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp.blocks[0].runs.len(), 1);
    let guide_key = fp.blocks[0].runs[0].keys[0];
    let reasons = out.stay_set.get(&guide_key).expect("guide must stay");
    assert!(
        reasons.contains(&StayReason::S1Dependency),
        "deduction guide for dependency template must carry S1Dependency, got {reasons:?}"
    );
    assert!(
        out.stay_set.kept.binary_search(&guide_key).is_err(),
        "deduction guide for dependency template must NOT land in kept"
    );
}

/// S4: end-to-end C++ tests killing O2, O3, O5, O6 and O7.
#[test]
#[allow(clippy::too_many_lines, reason = "covers O2, O3, O5', O6 and O7 end-to-end C++ shapes")]
fn fold_s4_cxx_kills_o2_o3_o5_o6_o7() {
    // O5: out-of-line member template definition (Kiln §19.1 shares the template/pattern
    // extent row directly on `DeclExtents`) + repeated explicit specialisation under one
    // `DeclId` (`DeclExtents::rows_of` records BOTH written rows, not just the last).
    let fx_o5 = Fixture::build(
        "fold_s4_o5",
        &[
            (
                "dep/dep.h",
                "namespace legacy {\n\
                 struct Dep { template <class T> void g(T); };\n\
                 template <class T> struct DT {};\n\
                 }\n",
            ),
            (
                "c.cpp",
                "#include \"dep/dep.h\"\n\
                 namespace legacy {\n\
                 template <class T> void Dep::g(T) {}\n\
                 template <> struct DT<int>;\n\
                 struct Mine {};\n\
                 template <> struct DT<int> {};\n\
                 }\n",
            ),
        ],
        &[("c.cpp", &[])],
    );
    let out_o5 = fx_o5.fold_default();
    let fp_o5 = out_o5.file_parts.get(&fx_o5.path("c.cpp")).unwrap();
    assert_eq!(fp_o5.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(
        fp_o5.blocks[0].runs.len(),
        2,
        "both the forward-declared DT<int> (with Dep::g) and its definition after Mine must be wrapped"
    );
    assert!(fp_o5.blocks[0].runs[0].keys.contains(&fx_o5.key_named("legacy::Dep")));
    assert_eq!(
        fp_o5.blocks[0].runs[0].keys.len(),
        2,
        "run 0 must include BOTH Dep::g and the forward-declared DT<int> row from rows_of"
    );

    // O6: out-of-line member of a class nested two levels deep inside an owned S3-pinned outer class.
    let fx_o6 = Fixture::build(
        "fold_s4_o6",
        &[
            (
                "h.h",
                "namespace legacy { struct Outer { struct In { void h(); static int n; }; }; }\n",
            ),
            (
                "c.cpp",
                "#include \"h.h\"\n\
                 namespace legacy {\n\
                 void Outer::In::h() {}\n\
                 int Outer::In::n = 1;\n\
                 struct Mine {};\n\
                 }\n",
            ),
        ],
        &[("c.cpp", &[])],
    );
    let mut opts_o6 = FoldOptions::new(rule());
    opts_o6.policy = Policy::parse("stay legacy::Outer\n").unwrap();
    let out_o6 = fx_o6.fold_with(&mut opts_o6).unwrap();
    let k_outer = fx_o6.key_named("legacy::Outer");
    let fp_o6 = out_o6.file_parts.get(&fx_o6.path("c.cpp")).unwrap();
    assert_eq!(fp_o6.blocks[0].disposition, BlockDisposition::Mixed, "O6: must key to Outer");
    assert_eq!(fp_o6.blocks[0].runs.len(), 1);
    assert_eq!(fp_o6.blocks[0].runs[0].keys, vec![k_outer]);

    // O2, O3, O7 end-to-end C++ shapes.
    let fx_o237 = Fixture::build(
        "fold_s4_o2_o3_o7",
        &[
            ("o2.h", "namespace legacy {\nvoid sfn();\nnamespace a { struct M {}; }\n}\n"),
            (
                "o3.h",
                "namespace legacy {\nvoid sfn();\nnamespace a {\n#if 0\nint x;\n#endif\n}\n}\n",
            ),
            ("o7.h", "namespace legacy {\nstruct M {};\nnamespace a { void sfn(); }}\n"),
            ("m.cpp", "#include \"o2.h\"\n#include \"o3.h\"\n#include \"o7.h\"\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_o237 = fx_o237.fold_default();
    assert_eq!(
        out_o237.file_parts.get(&fx_o237.path("o2.h")).unwrap().blocks[0].disposition,
        BlockDisposition::Mixed,
        "O2 C++: outer must be Mixed"
    );
    assert_eq!(
        out_o237.file_parts.get(&fx_o237.path("o3.h")).unwrap().blocks[0].disposition,
        BlockDisposition::Mixed,
        "O3 C++: outer must be Mixed"
    );
    assert_eq!(
        out_o237.file_parts.get(&fx_o237.path("o7.h")).unwrap().blocks[0].disposition,
        BlockDisposition::Mixed,
        "O7 C++: outer must see inner at }}"
    );
}

/// SF2' (`09` §3.1): an observer with a C++ error diagnostic fails the fold with
/// `FoldError::ObserverErrors` (`observer <file> has errors: ...`).
#[test]
fn fold_sf2_cxx_observer_with_errors_fails() {
    let fx = Fixture::build(
        "fold_sf2_obs_err",
        &[
            (
                "nc.h",
                "namespace legacy {\n\
                 class NonCopyable { public: NonCopyable() {} private: NonCopyable(const NonCopyable &); };\n\
                 struct Mine {};\n\
                 }\n",
            ),
            ("a.cpp", "#include \"nc.h\"\nlegacy::NonCopyable g_nc; legacy::Mine g_m;\n"),
            ("b.cpp", "int broken = not_declared_anywhere;\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let err = fx.fold_with(&mut FoldOptions::new(rule())).unwrap_err();
    match &err {
        FoldError::ObserverErrors { observers } => {
            assert_eq!(observers.len(), 1);
            assert!(observers[0].file.ends_with("b.cpp"), "{}", observers[0].file);
            assert!(observers[0].errors >= 1);
            assert!(
                observers[0].first_error.contains("not_declared_anywhere"),
                "{}",
                observers[0].first_error
            );
        }
        other => panic!("expected ObserverErrors, got {other:?}"),
    }
    let msg = err.to_string();
    assert!(msg.starts_with("observer ") && msg.contains("b.cpp has errors:"), "{msg}");
}

/// MF2': fact extraction scales linearly (not quadratically) in namespace openings
/// at 10 vs 1,600 openings.
#[test]
fn fold_mf2_openings_linear_ratio_10_vs_1600() {
    use std::time::Instant;

    let measure = |tag: &str, n: usize| -> (f64, f64) {
        let mut src = String::from("#include <vector>\n#include <string>\n");
        for i in 0..n {
            let _ = writeln!(src, "namespace legacy {{ struct S{i} {{ int v; }}; }}");
        }
        src.push_str("int main() { return 0; }\n");
        let tree = Tree::new(&common::work_root(), tag, &[("a.cpp", src.as_bytes())]).unwrap();
        let root_str = tree.root().to_string_lossy().into_owned();
        let ownership = Ownership {
            owned: vec![root_str.as_bytes().to_vec()],
            readonly: Vec::new(),
            rebuilt: Vec::new(),
        };
        let obs = tree.observer("a.cpp", "c++20", &[]);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let r = rule();
        let key_rules = slip_model::keys::RuleTable::new(vec![r.to_key_rule()]).unwrap();
        std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let t0 = Instant::now();
                let mut out = (0.0f64, 0.0f64);
                let _ =
                    slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                        let parse_s = t0.elapsed().as_secs_f64();
                        let subject_path = |f: FileId| -> Vec<u8> {
                            unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                        };
                        let ro = slip_digest::ReadOnlyFiles::new(
                            Some(&ownership),
                            unit.sm(),
                            &subject_path,
                        );
                        let input = slip_digest::Input {
                            ast: unit.ast(),
                            sm: unit.sm(),
                            subject_path: &subject_path,
                        };
                        let d = slip_digest::digest(&input, &digest_options(&key_rules, &ro));
                        let t_ext = Instant::now();
                        let _f = extract_facts_from_digest(unit, &d, &r, &ownership, &subject_path)
                            .unwrap();
                        let facts_s = t_ext.elapsed().as_secs_f64();
                        out = (parse_s, facts_s);
                    })
                    .unwrap();
                out
            })
            .unwrap()
            .join()
            .unwrap()
    };

    let (parse_10, facts_10) = measure("mf2_ratio_10", 10);
    let (parse_1600, facts_1600) = measure("mf2_ratio_1600", 1600);
    let ratio_10 = facts_10 / parse_10.max(1e-6);
    let ratio_1600 = facts_1600 / parse_1600.max(1e-6);
    eprintln!(
        "MF2 ratio: 10 openings facts/parse={:.4} ({:.2}ms/{:.1}ms); \
         1600 openings facts/parse={:.4} ({:.2}ms/{:.1}ms)",
        ratio_10,
        facts_10 * 1000.0,
        parse_10 * 1000.0,
        ratio_1600,
        facts_1600 * 1000.0,
        parse_1600 * 1000.0
    );
    // Linear scaling: at 1,600 openings (160x more openings), `facts/parse` must stay well
    // below 15% even in debug builds (the quadratic bug was >25% without std headers and
    // blew up to >100% at 6,400 openings).
    assert!(
        ratio_1600 < 0.15,
        "MF2 regression: facts/parse at 1600 openings is {:.2}% (10 openings: {:.2}%)",
        ratio_1600 * 100.0,
        ratio_10 * 100.0
    );
}

// ---------------------------------------------------------------------------
// Adversarial variant tests covering every W1–W4 / SF2' / ordering axis

/// Adversarial W1 variants (V1a–V1g): transitive `#include`, read-only transitive,
/// `#include` ending runs between stayers, macro inside `#include`, unnamed namespace
/// inside `#include`, two-observer cross-config mixed `#include`, `#include` inside
/// nested opening.
#[test]
#[allow(clippy::too_many_lines, reason = "covers adversarial W1 variants V1a through V1g")]
fn fold_adversarial_w1_variants() {
    // V1a: transitive owned `#include` (`a.cpp` -> `mid.h` -> `leaf.h`).
    let fx_v1a = Fixture::build(
        "adv_v1a_trans_own",
        &[
            ("leaf.h", "namespace a { void sfn(); }\n"),
            ("mid.h", "#include \"leaf.h\"\n"),
            ("a.cpp", "namespace legacy {\n#include \"mid.h\"\nstruct Mine {};\n}\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out_v1a = fx_v1a.fold_default();
    let fp_v1a = out_v1a.file_parts.get(&fx_v1a.path("a.cpp")).unwrap();
    assert_eq!(fp_v1a.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_v1a.blocks[0].refusals.is_empty());
    assert_eq!(fp_v1a.blocks[0].runs.len(), 1);
    let src_v1a = fx_v1a.files_map.get(&fx_v1a.path("a.cpp")).unwrap();
    let r_v1a = &fp_v1a.blocks[0].runs[0];
    assert!(
        std::str::from_utf8(&src_v1a[r_v1a.lo as usize..r_v1a.hi as usize])
            .unwrap()
            .contains("#include \"mid.h\"")
    );

    // V1b: transitive `#include` into read-only (`a.cpp` -> `mid.h` -> `dep/leaf_ro.h`).
    let fx_v1b = Fixture::build(
        "adv_v1b_trans_ro",
        &[
            ("dep/leaf_ro.h", "namespace a { struct Ro {}; }\n"),
            ("mid.h", "#include \"dep/leaf_ro.h\"\n"),
            ("a.cpp", "namespace legacy {\n#include \"mid.h\"\nstruct Mine {};\n}\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out_v1b = fx_v1b.fold_default();
    let fp_v1b = out_v1b.file_parts.get(&fx_v1b.path("a.cpp")).unwrap();
    assert_eq!(fp_v1b.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_v1b.blocks[0].refusals.is_empty());
    assert_eq!(fp_v1b.blocks[0].runs.len(), 1);

    // V1c: `#include` between two stayers MUST produce 3 separate runs (`09` §5.3).
    let fx_v1c = Fixture::build(
        "adv_v1c_include_ends_runs",
        &[
            ("dep/list.def", "constexpr int dep_a = 1;\n"),
            (
                "a.cpp",
                "namespace legacy {\n\
                 void s1();\n\
                 #include \"dep/list.def\"\n\
                 void s2();\n\
                 struct Mine {};\n\
                 }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out_v1c = fx_v1c.fold_default();
    let fp_v1c = out_v1c.file_parts.get(&fx_v1c.path("a.cpp")).unwrap();
    assert_eq!(fp_v1c.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v1c.blocks[0].runs.len(), 3, "V1c: s1, #include, and s2 must be 3 separate runs");

    // V1d: macro defined in includer, invoked inside `#include`d file.
    let fx_v1d = Fixture::build(
        "adv_v1d_macro_in_include",
        &[
            ("inner.h", "MK_FN(sfn)\n"),
            (
                "a.cpp",
                "#define MK_FN(x) void x();\n\
                 namespace legacy {\n\
                 #include \"inner.h\"\n\
                 struct Mine {};\n\
                 }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out_v1d = fx_v1d.fold_default();
    let fp_v1d = out_v1d.file_parts.get(&fx_v1d.path("a.cpp")).unwrap();
    assert_eq!(fp_v1d.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_v1d.blocks[0].refusals.is_empty());
    assert_eq!(fp_v1d.blocks[0].runs.len(), 1);

    // V1e: owned `#include` containing unnamed nested namespace with read-only S1 member.
    let fx_v1e = Fixture::build(
        "adv_v1e_unnamed_in_include",
        &[
            ("dep/dep.h", "namespace legacy { namespace { struct U { void f(); }; } }\n"),
            ("inner.h", "namespace { void U::f() {} }\n"),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\n\
                 namespace legacy {\n\
                 #include \"inner.h\"\n\
                 struct Mine {};\n\
                 }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out_v1e = fx_v1e.fold_default();
    let fp_v1e = out_v1e.file_parts.get(&fx_v1e.path("a.cpp")).unwrap();
    assert_eq!(fp_v1e.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_v1e.blocks[0].refusals.is_empty());
    assert_eq!(fp_v1e.blocks[0].runs.len(), 1);

    // V1f: two observers seeing stayer in config A and mover in config B of the same `#include`
    // -> `refuse(include_split)` pinning the mover!
    let fx_v1f = Fixture::build(
        "adv_v1f_two_obs_split_include",
        &[
            ("cond.inc", "#ifdef CFG_STAY\nvoid inc_s();\n#else\nstruct IncM {};\n#endif\n"),
            ("h.h", "namespace legacy {\n#include \"cond.inc\"\n}\n"),
            ("o1.cpp", "#define CFG_STAY\n#include \"h.h\"\n"),
            ("o2.cpp", "#include \"h.h\"\n"),
        ],
        &[("o1.cpp", &[]), ("o2.cpp", &[])],
    );
    let out_v1f = fx_v1f.fold_default();
    let k_inc_m = fx_v1f.key_named("legacy::IncM");
    let fp_v1f = out_v1f.file_parts.get(&fx_v1f.path("h.h")).unwrap();
    assert_eq!(fp_v1f.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v1f.blocks[0].refusals.len(), 1);
    assert_eq!(fp_v1f.blocks[0].refusals[0].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(fp_v1f.blocks[0].refusals[0].pins, vec![k_inc_m]);

    // V1g: read-only `#include` inside a nested namespace opening.
    let fx_v1g = Fixture::build(
        "adv_v1g_include_in_nested_ns",
        &[
            ("dep/list.def", "constexpr int dep_a = 1;\n"),
            (
                "a.cpp",
                "namespace legacy {\n\
                 namespace inner {\n\
                 #include \"dep/list.def\"\n\
                 struct Mine {};\n\
                 }\n\
                 }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out_v1g = fx_v1g.fold_default();
    let fp_v1g = out_v1g.file_parts.get(&fx_v1g.path("a.cpp")).unwrap();
    assert_eq!(fp_v1g.blocks.len(), 2);
    assert_eq!(fp_v1g.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v1g.blocks[1].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v1g.blocks[1].runs.len(), 1);
    assert!(fp_v1g.blocks[1].refusals.is_empty());
}

/// Adversarial W2 variants (V2a–V2e): 2-level macro opening, macro opening inside
/// nested opening, macro expanding inline+unnamed namespaces, direct mixed macro
/// expansion, and read-only macro expanding nested namespace with dependency entity.
#[test]
#[allow(clippy::too_many_lines, reason = "covers adversarial W2 variants V2a through V2e")]
fn fold_adversarial_w2_variants() {
    // V2a: 2-level nested macro opening.
    let fx_v2a = Fixture::build(
        "adv_v2a_two_level_macro",
        &[(
            "a.cpp",
            "#define DECL_AB(n) namespace a { namespace b { void n(); } }\n\
             namespace legacy {\n\
             DECL_AB(sfn)\n\
             struct Mine {};\n\
             }\n",
        )],
        &[("a.cpp", &[])],
    );
    let out_v2a = fx_v2a.fold_default();
    let fp_v2a = out_v2a.file_parts.get(&fx_v2a.path("a.cpp")).unwrap();
    assert_eq!(fp_v2a.blocks.len(), 1);
    assert_eq!(fp_v2a.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v2a.blocks[0].runs.len(), 1);
    assert!(fp_v2a.blocks[0].refusals.is_empty());

    // V2b: macro opening inside a regular nested opening.
    let fx_v2b = Fixture::build(
        "adv_v2b_macro_in_nested",
        &[(
            "a.cpp",
            "#define DECL_IN_B(n) namespace b { void n(); }\n\
             namespace legacy {\n\
             namespace a {\n\
             DECL_IN_B(sfn)\n\
             struct Mine {};\n\
             }\n\
             }\n",
        )],
        &[("a.cpp", &[])],
    );
    let out_v2b = fx_v2b.fold_default();
    let fp_v2b = out_v2b.file_parts.get(&fx_v2b.path("a.cpp")).unwrap();
    assert_eq!(fp_v2b.blocks.len(), 2);
    assert_eq!(fp_v2b.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v2b.blocks[1].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v2b.blocks[1].runs.len(), 1);

    // V2c: macro expanding inline + unnamed nested namespaces with read-only S1 member.
    let fx_v2c = Fixture::build(
        "adv_v2c_macro_inline_anon",
        &[
            (
                "dep/dep.h",
                "namespace legacy { inline namespace v1 { namespace { struct U { void f(); }; } } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\n\
                 #define DEF_U inline namespace v1 { namespace { void U::f() {} } }\n\
                 namespace legacy {\n\
                 DEF_U\n\
                 struct Mine {};\n\
                 }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out_v2c = fx_v2c.fold_default();
    let fp_v2c = out_v2c.file_parts.get(&fx_v2c.path("a.cpp")).unwrap();
    assert_eq!(fp_v2c.blocks.len(), 1);
    assert_eq!(fp_v2c.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v2c.blocks[0].runs.len(), 1);
    assert!(fp_v2c.blocks[0].refusals.is_empty());

    // V2d: direct mixed macro expansion (no nested namespace) -> `refuse(macro_body)`.
    let fx_v2d = Fixture::build(
        "adv_v2d_direct_mixed_macro",
        &[(
            "a.cpp",
            "#define DEFINE_BOTH(s, m) void s(); struct m {};\n\
             namespace legacy {\n\
             DEFINE_BOTH(sfn, Mover)\n\
             }\n",
        )],
        &[("a.cpp", &[])],
    );
    let out_v2d = fx_v2d.fold_default();
    let k_mv = fx_v2d.key_named("legacy::Mover");
    let fp_v2d = out_v2d.file_parts.get(&fx_v2d.path("a.cpp")).unwrap();
    assert_eq!(fp_v2d.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_v2d.blocks[0].runs.is_empty());
    assert_eq!(fp_v2d.blocks[0].refusals.len(), 1);
    assert_eq!(fp_v2d.blocks[0].refusals[0].kind, BlockRefusalKind::MacroBody);
    assert_eq!(fp_v2d.blocks[0].refusals[0].pins, vec![k_mv]);

    // V2e: read-only macro expanding nested namespace with dependency entity inside owned `legacy`.
    let fx_v2e = Fixture::build(
        "adv_v2e_ro_macro_nested_ns",
        &[
            ("dep/mac.h", "#define DEP_NS namespace a { struct DepFixed {}; }\n"),
            (
                "a.cpp",
                "#include \"dep/mac.h\"\n\
                 namespace legacy {\n\
                 DEP_NS\n\
                 struct Mine {};\n\
                 }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out_v2e = fx_v2e.fold_default();
    let k_dep = fx_v2e.key_named("legacy::a::DepFixed");
    assert_eq!(out_v2e.stay_set.get(&k_dep), Some(&[StayReason::S1Dependency][..]));
    let fp_v2e = out_v2e.file_parts.get(&fx_v2e.path("a.cpp")).unwrap();
    assert_eq!(fp_v2e.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v2e.blocks[0].runs.len(), 1);
    assert!(fp_v2e.blocks[0].refusals.is_empty());
}

/// Adversarial W3 variants (V3a–V3d): inline + unnamed nesting, read-only `static`
/// internal-linkage function S1, top-level unnamed wrapping `namespace legacy`, and
/// `stay legacy::*` matching unnamed-namespace owned entity.
#[test]
fn fold_adversarial_w3_variants() {
    // V3a: inline namespace containing unnamed namespace with read-only S1 class.
    let fx_v3a = Fixture::build(
        "adv_v3a_inline_unnamed",
        &[
            (
                "dep/dep.h",
                "namespace legacy { inline namespace v1 { namespace { struct U2 { void f(); }; } } }\n",
            ),
            (
                "h.h",
                "namespace legacy {\n\
                 inline namespace v1 {\n\
                 namespace {\n\
                 void U2::f() {}\n\
                 }\n\
                 }\n\
                 struct Mine {};\n\
                 }\n",
            ),
            ("m.cpp", "#include \"dep/dep.h\"\n#include \"h.h\"\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_v3a = fx_v3a.fold_default();
    let fp_v3a = out_v3a.file_parts.get(&fx_v3a.path("h.h")).unwrap();
    assert_eq!(fp_v3a.blocks.len(), 3);
    assert_eq!(fp_v3a.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v3a.blocks[1].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v3a.blocks[2].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v3a.blocks[2].runs.len(), 1);

    // V3b: internal-linkage `static` function declared in read-only file directly under `legacy`.
    let fx_v3b = Fixture::build(
        "adv_v3b_ro_static_fn",
        &[
            ("dep/dep.h", "namespace legacy { static int ro_static(); }\n"),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\n\
                 namespace legacy {\n\
                 static int ro_static() { return 1; }\n\
                 struct Mine {};\n\
                 }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out_v3b = fx_v3b.fold_default();
    let fp_v3b = out_v3b.file_parts.get(&fx_v3b.path("a.cpp")).unwrap();
    assert_eq!(fp_v3b.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v3b.blocks[0].runs.len(), 1);
    let ro_key = fp_v3b.blocks[0].runs[0].keys[0];
    assert_eq!(out_v3b.stay_set.get(&ro_key), Some(&[StayReason::S1Dependency][..]));
    assert!(out_v3b.stay_set.kept.binary_search(&ro_key).is_err());

    // V3c: top-level unnamed namespace wrapping `namespace legacy` is NOT under `::legacy`.
    let fx_v3c = Fixture::build(
        "adv_v3c_top_unnamed_not_root",
        &[("a.cpp", "namespace { namespace legacy { struct NotRoot {}; } }\n")],
        &[("a.cpp", &[])],
    );
    let out_v3c = fx_v3c.fold_default();
    assert!(
        !out_v3c.file_parts.contains_key(&fx_v3c.path("a.cpp")),
        "V3c: `namespace {{ namespace legacy }}` must not be treated as `::legacy`"
    );

    // V3d: `stay legacy::*` pins owned entity inside nested unnamed namespace.
    let fx_v3d = Fixture::build(
        "adv_v3d_stay_wild_unnamed",
        &[("a.cpp", "namespace legacy { namespace { struct AnonOwn {}; } }\n")],
        &[("a.cpp", &[])],
    );
    let mut opts_v3d = FoldOptions::new(rule());
    opts_v3d.policy = Policy::parse("stay legacy::*\n").unwrap();
    let out_v3d = fx_v3d.fold_with(&mut opts_v3d).unwrap();
    let fp_v3d = out_v3d.file_parts.get(&fx_v3d.path("a.cpp")).unwrap();
    assert_eq!(fp_v3d.blocks[0].disposition, BlockDisposition::AllStayers);
    assert_eq!(fp_v3d.blocks[1].disposition, BlockDisposition::AllStayers);
}

/// Adversarial W4 variants (V4a–V4f): nested class inside class-template instantiation,
/// member template explicit spec inside instantiation, explicit instantiation definition,
/// static data member S2, virtual method S2, and explicit spec S2 NOT pinning primary.
#[test]
#[allow(clippy::too_many_lines, reason = "covers adversarial W4 variants V4a through V4f")]
fn fold_adversarial_w4_variants() {
    // V4a: nested class inside class-template instantiation (`OuterT<int>::Inner::f`, `::s`).
    let fx_v4a = Fixture::build(
        "adv_v4a_nested_in_tmpl",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 template <class T> struct OuterT { struct Inner { void f(); static int s; }; };\n\
                 }\n",
            ),
            (
                "c.cpp",
                "#include \"h.h\"\n\
                 namespace legacy {\n\
                 template <> void OuterT<int>::Inner::f() {}\n\
                 template <> int OuterT<long>::Inner::s = 7;\n\
                 struct Mine {};\n\
                 }\n",
            ),
        ],
        &[("c.cpp", &[])],
    );
    let mut opts_v4a = FoldOptions::new(rule());
    opts_v4a.policy = Policy::parse("stay legacy::OuterT\n").unwrap();
    let out_v4a = fx_v4a.fold_with(&mut opts_v4a).unwrap();
    let k_outer_t = fx_v4a.key_named("legacy::OuterT");
    let fp_v4a = out_v4a.file_parts.get(&fx_v4a.path("c.cpp")).unwrap();
    assert_eq!(fp_v4a.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v4a.blocks[0].runs.len(), 1);
    assert_eq!(fp_v4a.blocks[0].runs[0].keys, vec![k_outer_t]);

    // V4b: member template explicit specialisation inside class-template instantiation.
    let fx_v4b = Fixture::build(
        "adv_v4b_member_tmpl_spec",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 template <class T> struct MT { template <class U> void g(U); };\n\
                 }\n",
            ),
            (
                "c.cpp",
                "#include \"h.h\"\n\
                 namespace legacy {\n\
                 template <> template <> void MT<int>::g<double>(double) {}\n\
                 struct Mine {};\n\
                 }\n",
            ),
        ],
        &[("c.cpp", &[])],
    );
    let mut opts_v4b = FoldOptions::new(rule());
    opts_v4b.policy = Policy::parse("stay legacy::MT\n").unwrap();
    let out_v4b = fx_v4b.fold_with(&mut opts_v4b).unwrap();
    let k_mt = fx_v4b.key_named("legacy::MT");
    let fp_v4b = out_v4b.file_parts.get(&fx_v4b.path("c.cpp")).unwrap();
    assert_eq!(fp_v4b.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v4b.blocks[0].runs.len(), 1);
    assert_eq!(fp_v4b.blocks[0].runs[0].keys, vec![k_mt]);

    // V4c: explicit instantiation definition `template struct ET<int>;` with `e.m()` used.
    let fx_v4c = Fixture::build(
        "adv_v4c_explicit_inst_def",
        &[
            (
                "h.h",
                "namespace legacy {\ntemplate <class T> struct ET { void m(); void n() {} };\n}\n",
            ),
            (
                "c.cpp",
                "#include \"h.h\"\n\
                 namespace legacy {\n\
                 template struct ET<int>;\n\
                 struct Mine {};\n\
                 }\n\
                 void use(legacy::ET<int> &e) { e.m(); }\n",
            ),
        ],
        &[("c.cpp", &[])],
    );
    let out_v4c = fx_v4c.fold_default();
    let k_et = fx_v4c.key_named("legacy::ET");
    assert_eq!(out_v4c.stay_set.get(&k_et), Some(&[StayReason::S2DeclaredOnly][..]));
    let fp_v4c = out_v4c.file_parts.get(&fx_v4c.path("c.cpp")).unwrap();
    assert_eq!(fp_v4c.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v4c.blocks[0].runs.len(), 1);
    assert_eq!(fp_v4c.blocks[0].runs[0].keys, vec![k_et]);

    // V4d: S2 via declared-only static data member of class-template instantiation.
    let fx_v4d = Fixture::build(
        "adv_v4d_static_data_tmpl",
        &[
            ("h.h", "namespace legacy { template <class T> struct TS { static int s; }; }\n"),
            ("c.cpp", "#include \"h.h\"\nint use() { return legacy::TS<int>::s; }\n"),
        ],
        &[("c.cpp", &[])],
    );
    let out_v4d = fx_v4d.fold_default();
    let k_ts = fx_v4d.key_named("legacy::TS");
    assert_eq!(out_v4d.stay_set.get(&k_ts), Some(&[StayReason::S2DeclaredOnly][..]));

    // V4e: S2 via declared-only virtual method of class-template instantiation (never called).
    let fx_v4e = Fixture::build(
        "adv_v4e_virtual_tmpl",
        &[
            ("h.h", "namespace legacy { template <class T> struct TV { virtual void v(); }; }\n"),
            (
                "c.cpp",
                "#include \"h.h\"\nunsigned use(legacy::TV<int> *p) { return sizeof(*p); }\n",
            ),
        ],
        &[("c.cpp", &[])],
    );
    let out_v4e = fx_v4e.fold_default();
    let k_tv = fx_v4e.key_named("legacy::TV");
    assert_eq!(out_v4e.stay_set.get(&k_tv), Some(&[StayReason::S2DeclaredOnly][..]));

    // V4f: explicit specialisation with declared-only member used pins ONLY `EP<int>`, NOT `EP`.
    let fx_v4f = Fixture::build(
        "adv_v4f_expl_spec_own_s2",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 template <class T> struct EP { void ok() {} };\n\
                 template <> struct EP<int> { void missing(); };\n\
                 }\n",
            ),
            ("c.cpp", "#include \"h.h\"\nvoid use(legacy::EP<int> &e) { e.missing(); }\n"),
        ],
        &[("c.cpp", &[])],
    );
    let out_v4f = fx_v4f.fold_default();
    let k_ep = fx_v4f.key_named("legacy::EP");
    let k_ep_int = fx_v4f.key_named("legacy::EP<int>");
    assert_eq!(out_v4f.stay_set.get(&k_ep_int), Some(&[StayReason::S2DeclaredOnly][..]));
    assert!(
        !out_v4f.stay_set.contains(&k_ep),
        "V4f: explicit spec EP<int> S2 must NOT pin primary template EP"
    );
}

/// Adversarial SF2' & ordering variants (V5a–V5c): real C++ zero-error per-observer
/// `incomplete` in both observer orders, multiple errored observers in both orders,
/// and policy/observer order independence.
#[test]
fn fold_adversarial_sf2_and_order_variants() {
    // V5a: real C++ zero-error per-observer `incomplete` (via `CXXDependentScopeMemberExpr`
    // with non-identifier conversion-function name `t.operator int()`), tested in BOTH
    // observer orders `[a.cpp, b.cpp]` and `[b.cpp, a.cpp]`.
    let files_v5a: &[(&str, &str)] = &[
        (
            "nc.h",
            "namespace legacy {\n\
             class NonCopyable { public: NonCopyable() {} private: NonCopyable(const NonCopyable &); };\n\
             }\n",
        ),
        ("a.cpp", "#include \"nc.h\"\nlegacy::NonCopyable g_nc;\n"),
        ("ov.h", "namespace legacy {\nstruct Ov { void f(); };\n}\n"),
        (
            "b.cpp",
            "#include \"ov.h\"\n\
             template <class T> int dep_conv(T &t) { return t.operator int(); }\n",
        ),
    ];
    let fx_ab = Fixture::build("adv_v5a_ab", files_v5a, &[("a.cpp", &[]), ("b.cpp", &[])]);
    let fx_ba = Fixture::build("adv_v5a_ba", files_v5a, &[("b.cpp", &[]), ("a.cpp", &[])]);
    let out_ab = fx_ab.fold_default();
    let out_ba = fx_ba.fold_default();

    let k_nc = fx_ab.key_named("legacy::NonCopyable");
    let k_ov = fx_ab.key_named("legacy::Ov");
    assert!(
        !out_ab.stay_set.contains(&k_nc),
        "V5a: b.cpp's incomplete use record must NOT pin NonCopyable seen only by a.cpp"
    );
    assert_eq!(
        out_ab.stay_set.get(&k_ov),
        Some(&[StayReason::S2DeclaredOnly][..]),
        "V5a: b.cpp's incomplete use record MUST pin Ov seen by b.cpp"
    );
    assert_eq!(
        out_ab.stay_set, out_ba.stay_set,
        "V5a: stay set must be observer-order independent"
    );

    // V5b: two observers with errors in BOTH orders produce identical sorted ObserverErrors.
    let files_v5b: &[(&str, &str)] =
        &[("z.cpp", "int z = missing_z;\n"), ("a.cpp", "int a = missing_a;\n")];
    let fx_za = Fixture::build("adv_v5b_za", files_v5b, &[("z.cpp", &[]), ("a.cpp", &[])]);
    let fx_az = Fixture::build("adv_v5b_az", files_v5b, &[("a.cpp", &[]), ("z.cpp", &[])]);
    let err_za = fx_za.fold_with(&mut FoldOptions::new(rule())).unwrap_err();
    let err_az = fx_az.fold_with(&mut FoldOptions::new(rule())).unwrap_err();
    match (&err_za, &err_az) {
        (
            FoldError::ObserverErrors { observers: obs_za },
            FoldError::ObserverErrors { observers: obs_az },
        ) => {
            assert_eq!(obs_za.len(), 2);
            assert_eq!(obs_az.len(), 2);
            assert!(obs_za[0].file.ends_with("a.cpp"));
            assert!(obs_za[1].file.ends_with("z.cpp"));
            assert!(obs_az[0].file.ends_with("a.cpp"));
            assert!(obs_az[1].file.ends_with("z.cpp"));
        }
        other => panic!("V5b: expected ObserverErrors in both orders, got {other:?}"),
    }

    // V5c: policy order & observer order independence produce identical `root_digest`.
    let files_v5c: &[(&str, &str)] = &[
        ("h.h", "namespace legacy { struct A {}; struct B {}; namespace sub { struct C {}; } }\n"),
        ("o1.cpp", "#include \"h.h\"\n"),
        ("o2.cpp", "#include \"h.h\"\n"),
    ];
    let fx_c1 = Fixture::build("adv_v5c_1", files_v5c, &[("o1.cpp", &[]), ("o2.cpp", &[])]);
    let mut opts1 = FoldOptions::new(rule());
    opts1.policy = Policy::parse("stay legacy::A\nstay legacy::sub::*\n").unwrap();
    let out1 = fx_c1.fold_with(&mut opts1).unwrap();
    let mut opts2 = FoldOptions::new(rule());
    opts2.policy = Policy::parse("stay legacy::sub::*\nstay legacy::A\n").unwrap();
    let out2 = fx_c1.fold_with(&mut opts2).unwrap();
    assert_eq!(out1.root_digest, out2.root_digest, "V5c: policy order must not change root_digest");
}
