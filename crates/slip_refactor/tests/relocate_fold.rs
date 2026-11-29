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
    run_case("bits_stdcpp_10", "", 10);
}
