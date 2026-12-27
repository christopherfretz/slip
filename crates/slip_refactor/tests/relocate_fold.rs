//! Multi-observer C++ end-to-end tests for raw fact extraction, content-addressed
//! fact blobs, the fold engine and the basis (`spec/migrate.md`, `docs/wp/WP-175.md`).

#![allow(clippy::similar_names, reason = "short fixture/file-part variable names in fold tests")]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::migrate::{
    BarrierKind, BlockDecision, BlockDisposition, BlockRefusal, BlockRefusalKind, DefinedFact,
    FACT_KIND_DEFINED, FACT_KIND_MACRO_NAMES, FACT_KIND_MEMBERS, FACT_KIND_ODR_USES,
    FACT_KIND_OWNERSHIP, FACT_KIND_PRIMARIES, FACT_KIND_READING, FACT_KIND_UNCOVERED, FactBlob,
    LocalResident, MacroNamesFact, MembersFact, MigrateRule, OdrUsesFact, OwnershipFact, Policy,
    PrimariesFact, PrimaryLink, ReadingFact, RoleGap, StayReason, UncoveredCause, UncoveredFact,
    UnnamedUnit, local_unit_key,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Shard};
use slip_reduce::Shards;
use slip_reduce::fold::{
    Derived, FoldError, FoldOptions, FoldOutput, PolicyTargetForm, Wraps, check_ties, fold,
};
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
    ownership: Ownership,
    _tree_parent: case_scratch::Scratch,
}

/// Parses observer `obs` on a thread with the digest's stack and extracts its
/// raw facts: the shard and the extract's result.
fn extract_observer(
    obs: &slip_model::Observer,
    rule: &MigrateRule,
    ownership: &Ownership,
) -> (Shard, Result<ObserverFacts, String>) {
    extract_observer_as(obs, rule, ownership, false)
}

/// [`extract_observer`], with the main file's subject path `<stdin>` when
/// `main_as_stdin` (a translation unit with no main file that is a file path).
fn extract_observer_as(
    obs: &slip_model::Observer,
    rule: &MigrateRule,
    ownership: &Ownership,
    main_as_stdin: bool,
) -> (Shard, Result<ObserverFacts, String>) {
    let (obs, rule, ownership) = (obs.clone(), rule.clone(), ownership.clone());
    let (shard, facts) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            slip_kiln::parse_observer_with(
                &obs,
                slip_model::Phase::Map,
                1,
                {
                    let mut opts = ParseOptions::default();
                    opts.pp_record = true;
                    opts.odr_uses = true;
                    opts.written = true;
                    opts
                },
                |unit| {
                    let main = unit.main_file();
                    let subject_path = |f: FileId| -> Vec<u8> {
                        if main_as_stdin && Some(f) == main {
                            return b"<stdin>".to_vec();
                        }
                        unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                    };
                    extract_facts(unit, &rule, &ownership, &subject_path)
                },
            )
        })
        .expect("spawn thread")
        .join()
        .expect("join thread")
        .expect("parse observer");
    (shard, facts.expect("unit produced"))
}

type Extracted = (case_scratch::Scratch, Tree, Result<ObserverFacts, String>);

/// The tree of `files` with every file owned, and the extract of its observer `main`.
fn try_extract(name: &str, files: &[(&str, &str)], main: &str) -> Extracted {
    try_extract_as(name, files, main, false)
}

/// [`try_extract`], with the main file's subject path `<stdin>` when `main_as_stdin`.
fn try_extract_as(
    name: &str,
    files: &[(&str, &str)],
    main: &str,
    main_as_stdin: bool,
) -> Extracted {
    let bytes: Vec<(&str, &[u8])> = files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, name, &bytes).expect("create tree");
    let root = tree.root().to_string_lossy().into_owned();
    let ownership =
        Ownership { owned: vec![root.into_bytes()], readonly: Vec::new(), rebuilt: Vec::new() };
    let obs = tree.observer(main, "c++20", &[]);
    let facts = extract_observer_as(&obs, &rule(), &ownership, main_as_stdin).1;
    (tree_parent, tree, facts)
}

impl Fixture {
    fn build(name: &str, files: &[(&str, &str)], observers: &[(&str, &[&str])]) -> Fixture {
        let owned_files: Vec<(&str, &[u8])> =
            files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
        let tree_parent =
            case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
        let tree = Tree::new(&tree_parent, name, &owned_files).expect("create tree");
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
            let (mut shard, obs_facts) = extract_observer(&obs, &r, &ownership);
            let obs_facts = obs_facts.expect("extract_facts succeeded");
            let facts_section = publish_facts(&obs_facts, &mut store).expect("publish_facts");
            shard.facts = Some(facts_section);
            let shard_bytes = shard.to_bytes();
            assert!(Shard::from_bytes(&shard_bytes).unwrap().facts.is_some());
            shard_items.push((obs.id, format!("{root_str}/{main}"), shard_bytes));
            extracted.push(obs_facts);
        }

        Fixture {
            tree,
            store,
            shards: BuiltShards { items: shard_items },
            files_map,
            extracted,
            ownership,
            _tree_parent: tree_parent,
        }
    }

    /// Fold options for this fixture: the rule and the ownership its map ran
    /// with (WP-193 K3: completeness is not optional).
    fn opts(&self) -> FoldOptions {
        FoldOptions::new(rule(), self.ownership.clone(), Wraps::Wired, Derived::Unwired)
    }

    fn path(&self, rel: &str) -> Vec<u8> {
        format!("{}/{rel}", self.tree.root().to_string_lossy()).into_bytes()
    }

    fn fold_with(&self, opts: &mut FoldOptions) -> Result<FoldOutput, FoldError> {
        fold(&self.shards, &self.store.blobs, &self.files_map, opts)
    }

    fn fold_default(&self) -> FoldOutput {
        self.fold_with(&mut self.opts()).expect("fold succeeds")
    }

    /// Finds the fold unit key of an entity by its display name across extracted ownership facts
    /// (raw `KeyId` for program-wide entities, file-scoped `local_unit_key` for TU-local entities).
    fn key_named(&self, target: &str) -> Digest {
        let mut seen = Vec::new();
        for obs in &self.extracted {
            for (blob, _) in obs.blobs.values() {
                if let Some(payload) = blob.row(FACT_KIND_OWNERSHIP) {
                    let fact = OwnershipFact::from_bytes(payload).unwrap();
                    for ent in fact.entities {
                        if ent.name == target || ent.name.split('(').next() == Some(target) {
                            return ent.key;
                        }
                        seen.push(ent.name);
                    }
                    for ent in fact.local {
                        if ent.name == target || ent.name.split('(').next() == Some(target) {
                            return local_unit_key(&ent.key, &blob.file);
                        }
                        seen.push(format!("local:{}", ent.name));
                    }
                }
            }
        }
        panic!("no entity named `{target}` in extracted ownership facts; seen: {seen:?}");
    }

    /// Finds all distinct `(fold_key, display_name)` pairs whose display name equals
    /// `target` or whose prefix before `(` equals `target`, sorted by `fold_key`.
    fn keys_named(&self, target: &str) -> Vec<(Digest, String)> {
        let mut found: BTreeMap<Digest, String> = BTreeMap::new();
        for obs in &self.extracted {
            for (blob, _) in obs.blobs.values() {
                if let Some(payload) = blob.row(FACT_KIND_OWNERSHIP) {
                    let fact = OwnershipFact::from_bytes(payload).unwrap();
                    for ent in fact.entities {
                        if ent.name == target || ent.name.split('(').next() == Some(target) {
                            found.entry(ent.key).or_insert(ent.name);
                        }
                    }
                    for ent in fact.local {
                        if ent.name == target || ent.name.split('(').next() == Some(target) {
                            let scoped = local_unit_key(&ent.key, &blob.file);
                            found.entry(scoped).or_insert(ent.name);
                        }
                    }
                }
            }
        }
        found.into_iter().collect()
    }

    /// Finds the file-scoped fold unit key of a TU-local entity declared in `rel_file`.
    fn local_key_in(&self, target: &str, rel_file: &str) -> (Digest, Digest) {
        let want = self.path(rel_file);
        for obs in &self.extracted {
            for (blob, _) in obs.blobs.values() {
                if blob.file != want {
                    continue;
                }
                if let Some(payload) = blob.row(FACT_KIND_OWNERSHIP) {
                    let fact = OwnershipFact::from_bytes(payload).unwrap();
                    for ent in fact.local {
                        if ent.name == target || ent.name.split('(').next() == Some(target) {
                            return (ent.key, local_unit_key(&ent.key, &blob.file));
                        }
                    }
                }
            }
        }
        panic!("no local entity named `{target}` in `{rel_file}`");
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
                 extern int unused_var;\n\
                 void deleted_fn() = delete;\n\
                 }\n",
            ),
            (
                "a.cpp",
                "#include \"api.h\"\nnamespace legacy { void external_only(int); }\nint use() { legacy::external_only(1); legacy::defined_in_b(2); return legacy::ext_var; }\n",
            ),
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
    assert!(!out.stay_set.contains(&fx.key_named("legacy::unused_var")));
    assert_eq!(
        out.t2_entities.iter().map(|entity| entity.key).collect::<BTreeSet<_>>(),
        [k_ext, k_var].into_iter().collect()
    );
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

/// D-skip (design 195-Ka §2.3, WP-252): dispositions come from parsed members only. Every
/// parsed member stays, so the block is `AllStayers` and kept, skipped group or not; the
/// unread group goes where the bytes around it go. Before WP-252 (09 §5.2 as first
/// written) the group made it `Mixed` with one run: renamed around a wrapped `Dep`.
#[test]
fn fold_members_all_stayers_with_skipped_group_is_kept() {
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
    assert_eq!(part.blocks[0].disposition, BlockDisposition::AllStayers);
    assert!(part.blocks[0].runs.is_empty());
    assert!(part.blocks[0].refusals.is_empty());
}

// 5b. A skipped group another reading read (WP-193 FR4, OPEN-2)
//
// `09` §5.2's skipped group is text no reading read: it may hold a mover. Before WP-252 a
// group no reading read made an all-stayer block `Mixed`, and one another reading read did
// not. D-skip (design 195-Ka §2.3) retires that: every shape below, read or not, is
// `AllStayers` (the `Mixed` rows of WP-193 FR4 flipped).

/// The disposition of `h.h`'s one root block, every unit staying.
fn all_stay_disposition(
    name: &str,
    h: &str,
    observers: &[(&str, &[&str])],
) -> (Fixture, BlockDisposition) {
    let mains: Vec<(String, String)> =
        observers.iter().map(|(m, _)| ((*m).to_owned(), "#include \"h.h\"\n".to_owned())).collect();
    let mut files: Vec<(&str, &str)> = vec![("h.h", h)];
    for (m, t) in &mains {
        if !files.iter().any(|(f, _)| f == m) {
            files.push((m.as_str(), t.as_str()));
        }
    }
    let fx = Fixture::build(name, &files, observers);
    let mut opts = fx.opts();
    opts.policy = Policy::parse("stay legacy::*\n").unwrap();
    let out = fx.fold_with(&mut opts).unwrap();
    let part = out.file_parts.get(&fx.path("h.h")).expect("file basis part for h.h");
    assert_eq!(part.blocks.len(), 1, "{name}");
    (fx, part.blocks[0].disposition)
}

#[test]
fn fold_members_a_skipped_group_another_reading_read_is_not_unread() {
    let two = "namespace legacy {\n#ifdef X\ninline int f() { return 1; }\n#else\ninline int g() { return 2; }\n#endif\n}\n";
    let three = "namespace legacy {\n#ifdef X\ninline int f() { return 1; }\n#elif defined(Y)\ninline int g() { return 2; }\n#else\ninline int h() { return 3; }\n#endif\n}\n";
    let nested = "namespace legacy {\n#ifndef X\ninline int f() { return 1; }\n#ifdef Z\ninline int z() { return 9; }\n#endif\n#endif\n}\n";
    let empty_group = "namespace legacy {\ninline int f() { return 1; }\n#ifdef X\n#endif\n}\n";
    let x: &[&str] = &["-DX"];
    let y: &[&str] = &["-DY"];
    let z: &[&str] = &["-DZ"];
    let none: &[&str] = &[];
    for (name, h, obs, want) in [
        // Each reading reads the group the other skips.
        (
            "fold_skip_two_both",
            two,
            vec![("a.cpp", x), ("b.cpp", none)],
            BlockDisposition::AllStayers,
        ),
        // One reading alone leaves a group unread.
        ("fold_skip_two_one", two, vec![("a.cpp", x)], BlockDisposition::AllStayers),
        // `#elif defined(Y)` is read by no reading.
        (
            "fold_skip_three_two",
            three,
            vec![("a.cpp", x), ("b.cpp", none)],
            BlockDisposition::AllStayers,
        ),
        (
            "fold_skip_three_all",
            three,
            vec![("a.cpp", x), ("b.cpp", y), ("c.cpp", none)],
            BlockDisposition::AllStayers,
        ),
        // The outer group is read by the reading without X, but the `#ifdef Z`
        // inside it by none: unread.
        (
            "fold_skip_nested_unread",
            nested,
            vec![("a.cpp", x), ("b.cpp", none)],
            BlockDisposition::AllStayers,
        ),
        (
            "fold_skip_nested_read",
            nested,
            vec![("a.cpp", x), ("b.cpp", none), ("c.cpp", z)],
            BlockDisposition::AllStayers,
        ),
        // A group with no unit in it shows no reading read it: unread, as before.
        (
            "fold_skip_empty_group",
            empty_group,
            vec![("a.cpp", none), ("b.cpp", x)],
            BlockDisposition::AllStayers,
        ),
    ] {
        let (_fixture, disposition) = all_stay_disposition(name, h, &obs);
        assert_eq!(disposition, want, "{name}");
    }
}

// ---------------------------------------------------------------------------
// 6. `fold-runs-by-file-bytes` (WP-300: runs from rows, a directive inside a run)

#[test]
fn fold_runs_by_file_bytes() {
    // S1, S2 and S3 are consecutive stayer rows: ONE run. The comments between S1
    // and S2 are no row; the `#define SEP 1` between S2 and S3 is a `Directive` row,
    // which lies inside a run (194r §2.3; until WP-300 the fold read the bytes and a
    // directive ended the run). M is a mover -> keeps block Mixed.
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
    assert_eq!(part.blocks[0].runs.len(), 1, "expected 1 run: [S1, S2, S3]");

    let r0 = &part.blocks[0].runs[0];
    let mut want = vec![k1, k2, k3];
    want.sort();
    assert_eq!(r0.keys, want);
    let s0 = &h_src[r0.lo as usize..r0.hi as usize];
    assert!(s0.starts_with("struct S1") && s0.ends_with("struct S3;"), "run0={s0:?}");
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
    let mut opts = fx.opts();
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
    let mut opts = fx.opts();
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

    let mut opts2 = fx.opts();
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

/// Kiln's positive and unknown use evidence, grouped by declaration file.
fn used_rows(f: &ObserverFacts) -> Vec<(String, usize, bool)> {
    let mut rows: Vec<(String, usize, bool)> = f
        .blobs
        .values()
        .filter_map(|(blob, _)| {
            let payload = blob.row(FACT_KIND_ODR_USES)?;
            let fact = OdrUsesFact::from_bytes(payload).unwrap();
            let name = String::from_utf8_lossy(&blob.file).rsplit('/').next()?.to_owned();
            Some((name, fact.used.len(), !fact.unknown.is_empty()))
        })
        .collect();
    rows.sort();
    rows
}

/// Whether `legacy::M` stays (by S2) when the plan's observers are `obs`.
fn m_stays(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])]) -> bool {
    let fx = Fixture::build(tag, files, obs);
    let out = fx.fold_default();
    let m = fx.key_named("legacy::M");
    match out.stay_set.get(&m) {
        None => false,
        Some(r) => {
            assert_eq!(r, &[StayReason::S2DeclaredOnly][..], "{tag}");
            true
        }
    }
}

const M_DTOR_DECLARED: &str = "namespace legacy { struct M { M() {} ~M(); }; }\n";

/// Allocation of an array can ODR-use the element destructor during cleanup.
#[test]
fn fold_wp429_array_cleanup_holds_its_destructor() {
    let u = "#include \"h.h\"\nvoid f() { legacy::M *p = new legacy::M[2]; (void)p; }\n";
    let (_f_scratch, _f_tree, f) =
        try_extract("wp217_unplaced", &[("h.h", M_DTOR_DECLARED), ("u.cpp", u)], "u.cpp");
    let f = f.expect("the extract does not refuse");
    assert_eq!(used_rows(&f), [("h.h".to_owned(), 1, false)]);
    assert!(m_stays(
        "wp217_unplaced_fold",
        &[("h.h", M_DTOR_DECLARED), ("u.cpp", u)],
        &[("u.cpp", &[])]
    ));
    let m = "#include \"h.h\"\nlegacy::M::~M() {}\n";
    assert!(!m_stays(
        "wp217_unplaced_defined",
        &[("h.h", M_DTOR_DECLARED), ("u.cpp", u), ("m.cpp", m)],
        &[("u.cpp", &[]), ("m.cpp", &[])]
    ));
    let placed = "#include \"h.h\"\nvoid f() { legacy::M *p = new legacy::M[2]; delete[] p; }\n";
    let (_f_scratch, _f_tree, f) =
        try_extract("wp217_placed", &[("h.h", M_DTOR_DECLARED), ("u.cpp", placed)], "u.cpp");
    let f = f.expect("extract");
    assert_eq!(used_rows(&f), [("h.h".to_owned(), 1, false)]);
}

/// Review MF-1 (`zz217_mf1_out_of_line_dtor_two_observers`): the pimpl idiom. `H::~H()`
/// is defined out of line in `h.cpp` and `legacy::M::~M()` in `m.cpp`, both observers.
/// S2 needs nothing to stay, so the plan succeeds and `legacy::M` moves. At WP-217's
/// head the extract of `h.cpp` failed with `use_unplaced: legacy::M::~M()`.
#[test]
fn fold_wp217_mf1_out_of_line_dtor_two_observers() {
    let h = "namespace legacy { struct M { M() {} ~M(); }; }\nstruct H { legacy::M m; ~H(); };\n";
    assert!(!m_stays(
        "wp217_mf1",
        &[
            ("h.h", h),
            ("h.cpp", "#include \"h.h\"\nH::~H() {}\n"),
            ("m.cpp", "#include \"h.h\"\nlegacy::M::~M() {}\n"),
        ],
        &[("h.cpp", &[]), ("m.cpp", &[])],
    ));
}

/// Review MF-1's three shapes, a holder whose own destructor is defined out of line
/// (`{}`, `= default`, and `M` as a base). Fix round 1 also reads the holder's
/// destructor definition through Kiln's redeclaration chain (`class_destroys_subobjects`,
/// ruling 1's (b)), so the scan places the use at the subobject (in `h.h`) and nothing
/// is attributed. With `~M()` defined nowhere, `M` stays (clang++-19's object for
/// `u.cpp` needs `legacy::M::~M()` in each).
#[test]
fn fold_wp217_mf1_out_of_line_holder_dtor_shapes() {
    for (tag, holder, def) in [
        ("body", "struct H { legacy::M m; ~H(); };\n", "H::~H() {}\n"),
        ("default", "struct H { legacy::M m; ~H(); };\n", "H::~H() = default;\n"),
        ("base", "struct H : legacy::M { ~H(); };\n", "H::~H() {}\n"),
    ] {
        let h = format!("{M_DTOR_DECLARED}{holder}");
        let u = format!("#include \"h.h\"\n{def}");
        let files = [("h.h", h.as_str()), ("u.cpp", u.as_str())];
        let (_f_scratch, _f_tree, f) = try_extract(&format!("wp217_mf1_{tag}"), &files, "u.cpp");
        let f = f.expect(tag);
        assert_eq!(used_rows(&f), [("h.h".to_owned(), 1, false)], "{tag}");
        assert!(m_stays(&format!("wp217_mf1_{tag}_fold"), &files, &[("u.cpp", &[])]), "{tag}");
    }
}

/// Inspect Kiln ODR-use evidence for implicit calls in the original WP-217 fixtures.
#[test]
#[allow(clippy::type_complexity, clippy::too_many_lines, reason = "a table of cases")]
fn fold_wp217_fr1_implicit_use_variants() {
    let md = M_DTOR_DECLARED;
    let mc = "namespace legacy { struct M { M(); ~M() {} }; }\n";
    let mct = "namespace legacy { struct M { M(); ~M(); }; }\n";
    let ma = "namespace legacy { struct M { M() {} M &operator=(const M &); M &operator=(M &&); \
              M(const M &); M(M &&); }; }\n";
    let mt = "namespace legacy { struct M { M() {} template <class T> void g(T); }; }\n";
    let cases: Vec<(&str, String, &str, &[(&str, usize)], u64)> = vec![
        // out-of-line constructors and assignment operators of a holder
        (
            "ctor_member_init",
            format!("{mc}struct H {{ legacy::M m; H(); }};\n"),
            "H::H() {}\n",
            &[("u.cpp", 1)],
            0,
        ),
        (
            "ctor_cleanup",
            format!("{md}struct H {{ legacy::M m; legacy::M m2; H(); }};\n"),
            "H::H() {}\n",
            &[("h.h", 1)],
            0,
        ),
        (
            "ctor_base_cleanup",
            format!("{md}struct B {{ B(); }};\nstruct H : legacy::M, B {{ H(); }};\n"),
            "H::H() {}\n",
            &[("h.h", 1)],
            0,
        ),
        (
            "ctor_default",
            format!("{mct}struct H {{ legacy::M m; H(); }};\n"),
            "H::H() = default;\n",
            &[("h.h", 1), ("u.cpp", 1)],
            0,
        ),
        (
            "copy_ctor_default",
            format!("{ma}struct H {{ legacy::M m; H(const H &); }};\n"),
            "H::H(const H &) = default;\n",
            &[("u.cpp", 1)],
            0,
        ),
        (
            "move_ctor_default",
            format!("{ma}struct H {{ legacy::M m; H(H &&); }};\n"),
            "H::H(H &&) = default;\n",
            &[("u.cpp", 1)],
            0,
        ),
        (
            "copy_assign_default",
            format!("{ma}struct H {{ legacy::M m; H &operator=(const H &); }};\n"),
            "H &H::operator=(const H &) = default;\n",
            &[("u.cpp", 1)],
            0,
        ),
        (
            "move_assign_default",
            format!("{ma}struct H {{ legacy::M m; H &operator=(H &&); }};\n"),
            "H &H::operator=(H &&) = default;\n",
            &[("u.cpp", 1)],
            0,
        ),
        (
            "copy_assign_base_default",
            format!("{ma}struct H : legacy::M {{ H &operator=(const H &); }};\n"),
            "H &H::operator=(const H &) = default;\n",
            &[("u.cpp", 1)],
            0,
        ),
        // the holder's destructor defined in the main file, the holder in the header
        (
            "holder_in_cpp",
            md.to_owned(),
            "struct H { legacy::M m; ~H(); };\nH::~H() {}\n",
            &[("u.cpp", 1)],
            0,
        ),
        // member templates
        (
            "member_template_of_m",
            mt.to_owned(),
            "void f(legacy::M &m) { m.g(1); }\n",
            &[("u.cpp", 1)],
            0,
        ),
        (
            "holder_ctor_template",
            format!(
                "{md}struct H {{ legacy::M m; legacy::M m2; template <class T> H(T); }};\ntemplate <class T> H::H(T) {{}}\n"
            ),
            "void f() { H h(1); (void)h; }\n",
            &[("h.h", 1)],
            0,
        ),
        (
            "holder_class_template_dtor",
            format!(
                "{md}template <class T> struct H {{ legacy::M m; ~H(); }};\ntemplate <class T> H<T>::~H() {{}}\n"
            ),
            "void f() { H<int> h; (void)h; }\n",
            &[("h.h", 1)],
            0,
        ),
        (
            "holder_class_template_dtor_unused",
            format!(
                "{md}template <class T> struct H {{ legacy::M m; ~H(); }};\ntemplate <class T> H<T>::~H() {{}}\n"
            ),
            "H<int> *p;\n",
            &[],
            0,
        ),
        // a destructor virtual in the holder
        (
            "virtual_dtor",
            format!("{md}struct H {{ legacy::M m; virtual ~H(); }};\n"),
            "H::~H() {}\n",
            &[("h.h", 1)],
            0,
        ),
        (
            "virtual_base_dtor",
            format!("{md}struct B {{ virtual ~B() {{}} }};\nstruct H : B {{ legacy::M m; }};\n"),
            "B *mk() { return new H; }\n",
            &[("h.h", 1)],
            0,
        ),
        // nested holders
        (
            "nested_implicit_inner",
            format!("{md}struct H {{ legacy::M m; }};\nstruct H2 {{ H h; ~H2(); }};\n"),
            "H2::~H2() {}\n",
            &[("h.h", 1)],
            0,
        ),
        (
            "nested_both_out_of_line",
            format!("{md}struct H {{ legacy::M m; ~H(); }};\nstruct H2 {{ H h; ~H2(); }};\n"),
            "H::~H() {}\nH2::~H2() {}\n",
            &[("h.h", 1)],
            0,
        ),
        (
            "nested_class",
            format!("{md}struct O {{ struct I {{ legacy::M m; ~I(); }}; }};\n"),
            "O::I::~I() {}\n",
            &[("h.h", 1)],
            0,
        ),
        (
            "nested_array_member",
            format!("{md}struct H {{ legacy::M m[2]; ~H(); }};\n"),
            "H::~H() {}\n",
            &[("h.h", 1)],
            0,
        ),
        (
            "new_holder_array",
            format!("{md}struct H {{ legacy::M m; }};\n"),
            "void f() { auto *p = new H[2]; (void)p; }\n",
            &[("h.h", 1)],
            0,
        ),
        // the scan's miss: attributed to the main file
        (
            "new_array_ctor_declared",
            mct.to_owned(),
            "void f() { auto *p = new legacy::M[2]; (void)p; }\n",
            &[("u.cpp", 2)],
            1,
        ),
    ];
    for (tag, h, body, want, _) in cases {
        let u = format!("#include \"h.h\"\n{body}");
        let (_f_scratch, _f_tree, f) =
            try_extract(&format!("wp217v_{tag}"), &[("h.h", &h), ("u.cpp", &u)], "u.cpp");
        let f = f.unwrap_or_else(|e| panic!("{tag}: {e}"));
        let expected: usize = want.iter().map(|&(_, count)| count).sum();
        assert_eq!(used_rows(&f), [("h.h".to_owned(), expected, false)], "{tag}");
    }
}

/// The holder's destructor defined in another file of the same translation unit (an
/// inline definition in `d.h`): its definition is read through the redeclaration chain
/// wherever it is. Defined and used, clang++-19 needs `~M()`; defined and never used,
/// clang emits nothing, while Kiln marks `~M()` used as clang's AST does (an over-pin
/// shared with Kiln, not attributed).
#[test]
fn fold_wp217_fr1_holder_dtor_in_another_header() {
    let h = format!("{M_DTOR_DECLARED}struct H {{ legacy::M m; ~H(); }};\n");
    for (tag, d, u) in [
        (
            "used",
            "#include \"h.h\"\ninline H::~H() = default;\n",
            "#include \"d.h\"\nvoid f() { H h; (void)h; }\n",
        ),
        ("unused", "#include \"h.h\"\ninline H::~H() {}\n", "#include \"d.h\"\n"),
    ] {
        let (_f_scratch, _f_tree, f) = try_extract(
            &format!("wp217_dh_{tag}"),
            &[("h.h", &h), ("d.h", d), ("u.cpp", u)],
            "u.cpp",
        );
        let f = f.unwrap_or_else(|e| panic!("{tag}: {e}"));
        assert_eq!(used_rows(&f), [("h.h".to_owned(), 1, false)], "{tag}");
    }
}

/// A constant-expression read of the static member requires no external symbol.
#[test]
fn fold_wp217_n1_followup_constant_static_read() {
    let h = "namespace legacy { struct M { static const int K = 3; }; }\n";
    let u = "#include \"h.h\"\nint f() { return legacy::M::K; }\n";
    let (_f_scratch, _f_tree, f) = try_extract("wp217_n1_k", &[("h.h", h), ("u.cpp", u)], "u.cpp");
    let f = f.expect("extract");
    assert_eq!(used_rows(&f), [("h.h".to_owned(), 0, false)]);
    assert!(!m_stays("wp217_n1_k_fold", &[("h.h", h), ("u.cpp", u)], &[("u.cpp", &[])]));
}

/// FT1: the hidden friend belongs to the class's text. Its name alone
/// provides no S7 edge to the staying overload on `S`.
#[test]
fn fold_wp304_unrelated_overload_does_not_keep_a_hidden_friend_class() {
    for (tag, op) in [("same_name", "=="), ("other_name", "!=")] {
        let h = format!(
            "namespace legacy {{\nstruct S {{ int n; }};\ninline bool operator==(S, S) {{ return true; }}\n\
             template <class T> struct It {{ T v; friend bool operator{op}(const It &, const It &) \
             {{ return true; }} }};\nstruct Other {{}};\n}}\n"
        );
        let a = format!(
            "#include \"h.h\"\nint f() {{ legacy::S a{{1}}, b{{2}}; legacy::It<int> i{{0}}, j{{0}}; \
             legacy::Other o; (void)o; return (a == b) + (i {op} j); }}\n"
        );
        let fx = Fixture::build(
            &format!("wp295_friend_wide_{tag}"),
            &[("h.h", &h), ("a.cpp", &a)],
            &[("a.cpp", &[])],
        );
        let mut opts = fx.opts();
        opts.policy = Policy::parse("stay legacy::operator==(legacy::S, legacy::S)\n").unwrap();
        let out = fx.fold_with(&mut opts).unwrap();
        assert!(!out.stay_set.contains(&fx.key_named("legacy::It")), "{tag}");
        assert!(!out.stay_set.contains(&fx.key_named("legacy::Other")), "{tag}");
    }
}

/// A friend defined in the class contributes a member span, but has
/// no separate namespace redeclaration to tie to the class.
#[test]
fn fold_wp304_hidden_definition_follows_the_class_without_an_s7_stay() {
    let source = "namespace legacy { struct C { friend int f(C) { return 3; } }; }\n\
                  int g() { return f(legacy::C{}); }\n";
    let fx = Fixture::build("wp304_hidden_definition", &[("a.cpp", source)], &[("a.cpp", &[])]);
    let class = fx.key_named("legacy::C");
    let friend = fx.key_named("legacy::f");
    let moving = fx.fold_default();
    assert!(!moving.stay_set.contains(&class) && !moving.stay_set.contains(&friend));
    assert_eq!(moving.physical_friend_links, 1);

    let mut opts = fx.opts();
    opts.policy = Policy::parse("stay legacy::C\n").unwrap();
    let staying = fx.fold_with(&mut opts).unwrap();
    assert_eq!(staying.stay_set.get(&class), Some([StayReason::S3Policy].as_slice()));
    assert_eq!(staying.stay_set.get(&friend), Some([StayReason::PhysicalFriend].as_slice()));
    assert_eq!(staying.physical_friend_links, 1);
}

#[test]
fn fold_wp304_friend_declaration_with_an_external_definition_has_only_an_s7_link() {
    let source = "namespace legacy { struct C { friend int f(C); }; }\n\
                  namespace legacy { int f(C) { return 3; } }\n";
    let fx = Fixture::build("wp304_friend_declaration", &[("a.cpp", source)], &[("a.cpp", &[])]);
    let friend = fx.key_named("legacy::f");
    let mut opts = fx.opts();
    opts.policy = Policy::parse("stay legacy::C\n").unwrap();
    let out = fx.fold_with(&mut opts).unwrap();
    // WP-346: the staying `C` also brings `f(C)` (kind 7 `h_op`).
    assert_eq!(
        out.stay_set.get(&friend),
        Some([StayReason::S4Adl, StayReason::S7Primary].as_slice())
    );
    assert_eq!(out.physical_friend_links, 0);
}

/// Every link of the first observer's kind 4 rows.
fn primary_links(fx: &Fixture) -> Vec<PrimaryLink> {
    fx.extracted[0]
        .blobs
        .values()
        .filter_map(|(blob, _)| blob.row(FACT_KIND_PRIMARIES))
        .flat_map(|row| PrimariesFact::from_bytes(row).unwrap().links)
        .collect()
}

/// The friend line is the declaration that introduces `f`, and it stands in the
/// text of `C`, so `f` has no other place to stay.
#[test]
fn fold_wp304_hidden_declaration_without_a_definition_or_redeclaration_ties_the_class() {
    let source = "namespace legacy { struct C { friend void f(C); }; }\n";
    let fx = Fixture::build("wp304_hidden_declaration", &[("a.cpp", source)], &[("a.cpp", &[])]);
    let row =
        PrimaryLink { dependent: fx.key_named("legacy::f"), primary: fx.key_named("legacy::C") };
    assert_eq!(primary_links(&fx), [row]);
}

/// Kiln WP-4560: the instantiated binding ties the class even when the
/// written pattern has no earlier namespace declaration.
#[test]
fn fold_wp291_instantiated_class_friend_ties_the_class() {
    let body = "template<class T> struct C { template<class U> friend struct F; private: int p = 3; };\n\
                template<class U> struct F { int get() { return C<int>{}.p; } };\n";
    for (tag, prior) in [
        ("wp291_class_friend_deferred", ""),
        ("wp291_class_friend_bound", "template<class U> struct F;\n"),
    ] {
        let source = format!(
            "namespace legacy {{\n{prior}{body}}}\nint g() {{ return legacy::F<long>{{}}.get(); }}\n"
        );
        let fx = Fixture::build(tag, &[("a.cpp", &source)], &[("a.cpp", &[])]);
        let class = fx.key_named("legacy::C");
        let mut opts = fx.opts();
        opts.policy = Policy::parse("stay legacy::F\n").unwrap();
        let out = fx.fold_with(&mut opts).unwrap();
        assert_eq!(out.stay_set.get(&class), Some([StayReason::S7Primary].as_slice()), "{tag}");
    }
}

/// WP-5134 provides the later written declaration of this pattern friend,
/// including when an instantiation declares the namespace entity first.
#[test]
fn fold_wp434_class_friend_uses_the_recorded_binding() {
    for (tag, demand) in [("pattern", ""), ("instance_first", "static_assert(sizeof(C<int>) > 0);")]
    {
        let source = format!(
            "namespace legacy {{\n\
             template<class T> struct C {{ template<class U> friend struct F; private: int p = 3; }};\n\
             {demand}\n\
             template<class U> struct F;\n\
             template<class U> struct F {{ int get() {{ return C<U>{{}}.p; }} }};\n\
             }}\n"
        );
        let fx = Fixture::build(
            &format!("wp434_class_friend_{tag}"),
            &[("a.cpp", &source)],
            &[("a.cpp", &[])],
        );
        let mut opts = fx.opts();
        opts.policy = Policy::parse("stay legacy::F\n").unwrap();
        let out = fx.fold_with(&mut opts).unwrap();
        assert_eq!(
            out.stay_set.get(&fx.key_named("legacy::C")),
            Some([StayReason::S7Primary].as_slice()),
            "{tag}"
        );
        assert_eq!(out.physical_friend_links, 0, "{tag}");
    }
}

/// The friend line introduces `F` twice: as the entity of the pattern and, with a key
/// of its own, as the entity that the instance declares. Both stand in the text of
/// `Owner`, so neither has another place to stay, and each gives one row.
#[test]
fn fold_wp434_a_friend_that_only_the_pattern_and_an_instance_declare_ties_the_pattern() {
    let source = "namespace legacy {\n\
                  template<class T> struct Owner { template<class U> friend struct F; };\n\
                  Owner<int> instance;\n\
                  }\n";
    let fx = Fixture::build("wp434_instantiation_only", &[("a.cpp", source)], &[("a.cpp", &[])]);
    let owner = fx.key_named("legacy::Owner");
    let named: BTreeSet<_> = fx.extracted[0]
        .blobs
        .values()
        .filter_map(|(blob, _)| blob.row(FACT_KIND_OWNERSHIP))
        .flat_map(|row| OwnershipFact::from_bytes(row).unwrap().entities)
        .filter(|entity| entity.name == "legacy::F")
        .map(|entity| PrimaryLink { dependent: entity.key, primary: owner })
        .collect();
    assert_eq!(named.len(), 2);
    assert_eq!(primary_links(&fx).into_iter().collect::<BTreeSet<_>>(), named);
}

#[test]
fn fold_wp434_unbound_redeclaring_friend_ties_the_second_pattern() {
    let source = "namespace legacy {\n\
                  template<class T> struct First { template<class U> friend struct F; };\n\
                  template<class T> struct Second { template<class U> friend struct F; };\n\
                  template<class U> struct F;\n\
                  }\n";
    let fx = Fixture::build("wp434_redeclaring_pattern", &[("a.cpp", source)], &[("a.cpp", &[])]);
    let friend = fx.key_named("legacy::F");
    let first = fx.key_named("legacy::First");
    let second = fx.key_named("legacy::Second");
    let links = primary_links(&fx);
    assert!(links.contains(&PrimaryLink { dependent: friend, primary: first }), "{links:?}");
    assert!(links.contains(&PrimaryLink { dependent: friend, primary: second }), "{links:?}");
}

#[test]
fn fold_wp304_nested_class_friend_uses_its_pattern_context() {
    let source = "namespace legacy {\n\
                  template<class T> struct C {\n\
                    struct B { template<class U> friend struct F; private: int p = 3; };\n\
                  };\n\
                  template<class U> struct F { int get() { return C<int>::B{}.p; } };\n\
                  }\nint g() { return legacy::F<long>{}.get(); }\n";
    let fx = Fixture::build("wp304_nested_pattern", &[("a.cpp", source)], &[("a.cpp", &[])]);
    let mut opts = fx.opts();
    opts.policy = Policy::parse("stay legacy::F\n").unwrap();
    let out = fx.fold_with(&mut opts).unwrap();
    assert_eq!(
        out.stay_set.get(&fx.key_named("legacy::C")),
        Some([StayReason::S7Primary].as_slice())
    );
}

#[test]
fn fold_wp291_function_pattern_does_not_tie_other_overloads() {
    let source = "namespace legacy {\n\
                  int f(double) { return 2; }\n\
                  namespace nested { int f(double) { return 4; } }\n\
                  template<class T> struct C { friend int f(); private: int p = 3; };\n\
                  inline int f() { return C<int>{}.p; }\n\
                  }\nint g() { return legacy::f(); }\n";
    let fx = Fixture::build("wp304_function_pattern", &[("a.cpp", source)], &[("a.cpp", &[])]);
    let class = fx.key_named("legacy::C");
    for target in ["legacy::f(double)", "legacy::nested::f(double)"] {
        let mut opts = fx.opts();
        opts.policy = Policy::parse(&format!("stay {target}\n")).unwrap();
        let out = fx.fold_with(&mut opts).unwrap();
        assert_eq!(out.stay_set.get(&class), None, "{target}");
    }
}

/// The selected overload is defined and the unused overload needs no symbol.
#[test]
fn fold_wp217_n1_followup_unselected_overload() {
    let h = "namespace legacy { struct A { A(const unsigned char *); };\nstruct S { S(const char *); };\n\
             struct M { M() {} void update(A); void update(S) {} }; }\n";
    let u = "#include \"h.h\"\nvoid k(legacy::S s) { legacy::M h; h.update(s); }\n";
    let (_f_scratch, _f_tree, f) = try_extract("wp217_n1_ov", &[("h.h", h), ("u.cpp", u)], "u.cpp");
    let f = f.expect("extract");
    assert_eq!(used_rows(&f), [("h.h".to_owned(), 0, false)]);
    assert!(!m_stays("wp217_n1_ov_fold", &[("h.h", h), ("u.cpp", u)], &[("u.cpp", &[])]));
}

/// Only the evaluated use reads the member value.
#[test]
fn fold_wp429_odr_use_in_an_evaluated_operand() {
    let h = "namespace legacy { struct M { static int s; }; }\n";
    let count = |tag: &str, body: &str| {
        let u = format!("#include \"h.h\"\nint f() {{ return {body}; }}\n");
        let (scratch, tree, facts) = try_extract(tag, &[("h.h", h), ("u.cpp", &u)], "u.cpp");
        (scratch, tree, facts.map(|f| used_rows(&f).iter().map(|row| row.1).sum::<usize>()))
    };
    let (_uneval_scratch, _uneval_tree, uneval) =
        count("wp217_unevaluated", "sizeof(legacy::M::s)");
    assert_eq!(uneval, Ok(0));
    let (_eval_scratch, _eval_tree, eval) = count("wp217_evaluated", "legacy::M::s");
    assert_eq!(eval, Ok(1));
    let u = r#"#include "h.h"
int f() { return legacy::M::s; }
"#;
    let fx =
        Fixture::build("wp429_report_member_name", &[("h.h", h), ("u.cpp", u)], &[("u.cpp", &[])]);
    let out = fx.fold_default();
    assert_eq!(out.t2_entities.len(), 1);
    assert_eq!(out.t2_entities[0].name, "legacy::M::s");
}

// ---------------------------------------------------------------------------
// WP-217 fix round 2 (re-check b of fix round 1): WA-1, SF-1, SF-4, N-1.

/// How the unit named `key` stays in the fold of `files` with observers `obs`: `None`
/// when it moves.
fn stay_of(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    key: &str,
) -> (Fixture, Option<Vec<StayReason>>) {
    let fx = Fixture::build(tag, files, obs);
    let out = fx.fold_default();
    let reasons = out.stay_set.get(&fx.key_named(key)).map(<[StayReason]>::to_vec);
    (fx, reasons)
}

/// Re-check b's WA-1 (`zz217b_extern_tmpl_variants` v3 and v4,
/// `zz217b_used_probes2` `extern_tmpl_inline_member`): a member function defined in
/// the class of a class template, under an explicit instantiation declaration, is not
/// emitted by this translation unit ([temp.explicit]/11). The library holding the
/// explicit instantiation definition emits `legacy::TM<int>::h()`, so `TM` must stay
/// (S2), as the out-of-class definition (v1) and the static data member already did.
/// Before fix round 2 `is_func_defined_here` read the body and `TM` moved.
///
/// Clang proof (clang++-19 `-O0`; a library `template struct legacy::TM<int>;`, or
/// `template int legacy::TM<int>::h();` for v3, compiled against the old header and
/// not rebuilt; `.build/impl-217-fr2/clang/`): for v3 and v4 the pre-image links; the
/// post-image's object has `U acme::TM<int>::h()` and the link fails with an undefined
/// reference to `acme::TM<int>::h()`.
#[test]
fn fold_wp217_fr2_extern_template_in_class_member_stays() {
    let u = "#include \"h.h\"\nint f(legacy::TM<int> &x) { return x.h(); }\n";
    for (tag, h) in [
        (
            "v3_member_level",
            "namespace legacy { template <class T> struct TM { int h() { return 1; } };\n\
             extern template int TM<int>::h(); }\n",
        ),
        (
            "v4_class_level",
            "namespace legacy { template <class T> struct TM { int h() { return 1; } };\n\
             extern template struct TM<int>; }\n",
        ),
    ] {
        let files = [("h.h", h), ("u.cpp", u)];
        // `extern_tmpl_inline_member`: the use is recorded where it is written, and
        // nothing is attributed (the scan places it).
        let (_f_scratch, _f_tree, f) = try_extract(&format!("wp217_fr2_{tag}"), &files, "u.cpp");
        let f = f.expect(tag);
        assert_eq!(used_rows(&f), [("h.h".to_owned(), 1, false)], "{tag}");
        let (_fixture, stays) =
            stay_of(&format!("wp217_fr2_{tag}_fold"), &files, &[("u.cpp", &[])], "legacy::TM");
        assert_eq!(stays, Some(vec![StayReason::S2DeclaredOnly]), "{tag}");
    }
}

/// WP-217 fix round 2, the implementer's variants of WA-1's class (definition-ness from
/// the body rather than from what this translation unit emits), each governed by an
/// explicit instantiation declaration, so each needs the library's symbol and the
/// template stays. Clang proof as for v3/v4 (`.build/impl-217-fr2/clang/`, library
/// `template struct legacy::TM<int>;`, `template struct legacy::TM<int>::N;` for
/// `nested_member_class`, `template int legacy::ft<int>(int);` for `inline_function_template`):
/// the pre-image links and the post-image fails with an undefined reference to
/// `acme::TM<int>::N::h()` (`nested_class`, `nested_member_class`), `acme::TM<int>::h()
/// const` (`constexpr`), `acme::TM<int>::s()` (`static`), `acme::TM<int>::~TM()`
/// (`user_dtor`, and `out_of_class_inline_default`, an out-of-class `= default` that is
/// user-provided, [dcl.fct.def.default]/5), `int acme::ft<int>(int)`
/// (`inline_function_template`) and `acme::TM<int*>::h()` (`partial_specialization`,
/// library `template struct legacy::TM<int *>;`).
#[test]
fn fold_wp217_fr2_extern_template_variants_stay() {
    let et = "extern template struct TM<int>;";
    for (tag, body, use_, key) in [
        (
            "nested_class",
            format!(
                "template <class T> struct TM {{ struct N {{ int h() {{ return 1; }} }}; }};\n{et}"
            ),
            "int f() { legacy::TM<int>::N n; return n.h(); }",
            "legacy::TM",
        ),
        (
            "nested_member_class",
            "template <class T> struct TM { struct N { int h() { return 1; } }; };\n\
             extern template struct TM<int>::N;"
                .to_owned(),
            "int f() { legacy::TM<int>::N n; return n.h(); }",
            "legacy::TM",
        ),
        (
            "constexpr",
            format!(
                "template <class T> struct TM {{ constexpr int h() const {{ return 1; }} }};\n{et}"
            ),
            "int f(const legacy::TM<int> &x) { return x.h(); }",
            "legacy::TM",
        ),
        (
            "static",
            format!("template <class T> struct TM {{ static int s() {{ return 1; }} }};\n{et}"),
            "int f() { return legacy::TM<int>::s(); }",
            "legacy::TM",
        ),
        (
            "user_dtor",
            format!("template <class T> struct TM {{ int i = 0; ~TM() {{}} }};\n{et}"),
            "int f() { legacy::TM<int> x; return x.i; }",
            "legacy::TM",
        ),
        (
            "inline_function_template",
            "template <class T> inline int ft(T) { return 1; }\nextern template int ft<int>(int);"
                .to_owned(),
            "int f() { return legacy::ft(1); }",
            "legacy::ft",
        ),
        (
            "out_of_class_inline_default",
            format!(
                "template <class T> struct TM {{ Z z; ~TM(); }};\n\
                 template <class T> inline TM<T>::~TM() = default;\n{et}"
            ),
            "int f() { legacy::TM<int> x; (void)x; return 0; }",
            "legacy::TM",
        ),
        (
            "partial_specialization",
            "template <class T> struct TM;\n\
             template <class T> struct TM<T *> { int h() { return 1; } };\n\
             extern template struct TM<int *>;"
                .to_owned(),
            "int f() { legacy::TM<int *> x; return x.h(); }",
            "legacy::TM",
        ),
    ] {
        let h = format!("struct Z {{ Z(); ~Z(); }};\nnamespace legacy {{\n{body}\n}}\n");
        let u = format!("#include \"h.h\"\nZ::Z() {{}}\nZ::~Z() {{}}\n{use_}\n");
        let (_fixture, stays) = stay_of(
            &format!("wp217_fr2_v_{tag}"),
            &[("h.h", &h), ("u.cpp", &u)],
            &[("u.cpp", &[])],
            key,
        );
        assert_eq!(stays, Some(vec![StayReason::S2DeclaredOnly]), "{tag}");
    }
}

/// WP-217 fix round 2: the shapes where the explicit instantiation declaration does not
/// govern the function, or where this translation unit emits it anyway, so the template
/// moves. Clang proof (`.build/impl-217-fr2/clang/`): the post-image's object defines
/// the symbol itself (`W`) and links with or without the library:
/// - `member_template`: `TM<int>::g<int>` is an implicit instantiation of a member
///   template, which an explicit instantiation of the class does not cover
///   ([temp.explicit]/10);
/// - `excluded`: `exclude_from_explicit_instantiation` on the member (Kiln's accessor
///   honours it);
/// - `definition_same_tu` and `member_definition_same_tu`: an explicit instantiation
///   definition of the class, or of the member, after the declaration in this
///   translation unit;
/// - `defaulted`: special members defaulted on their first declaration are not
///   user-provided, so clang emits them with every use, governed or not.
/// - `inherited_constructor`: an inheriting constructor is implicit (clang defines
///   `acme::TM<int>::B(int)` in the user's object).
///
/// WP-217-I: `member_template`, `excluded`, `defaulted` and `inherited_constructor`,
/// under a class-level `extern template` with no definition in the plan, now keep `TM`
/// through the class arm's documented over-pin (ledger row 43); the extract still
/// records every member function `defined`, which is what this test pins.
#[test]
fn fold_wp217_fr2_extern_template_emitted_here_moves() {
    let et = "extern template struct TM<int>;";
    let inline_h = "template <class T> struct TM { int h() { return 1; } };";
    for (tag, body, pre, use_) in [
        (
            "member_template",
            format!(
                "template <class T> struct TM {{ template <class U> int g(U) {{ return 1; }} }};\n{et}"
            ),
            "",
            "int f() { legacy::TM<int> x; return x.g(1); }",
        ),
        (
            "excluded",
            format!(
                "template <class T> struct TM {{ __attribute__((exclude_from_explicit_instantiation)) \
                 int h() {{ return 1; }} }};\n{et}"
            ),
            "",
            "int f() { legacy::TM<int> x; return x.h(); }",
        ),
        (
            "definition_same_tu",
            format!("{inline_h}\n{et}"),
            "template struct legacy::TM<int>;\n",
            "int f() { legacy::TM<int> x; return x.h(); }",
        ),
        (
            "member_definition_same_tu",
            format!("{inline_h}\nextern template int TM<int>::h();"),
            "template int legacy::TM<int>::h();\n",
            "int f() { legacy::TM<int> x; return x.h(); }",
        ),
        (
            "defaulted",
            format!(
                "template <class T> struct TM {{ Z z; TM() = default; ~TM() = default; }};\n{et}"
            ),
            "",
            "int f() { legacy::TM<int> x; (void)x; return 0; }",
        ),
        (
            "inherited_constructor",
            format!(
                "struct B {{ B(int) {{}} }};\ntemplate <class T> struct TM : B {{ using B::B; }};\n{et}"
            ),
            "",
            "int f() { legacy::TM<int> x(1); (void)x; return 0; }",
        ),
    ] {
        let h = format!("struct Z {{ Z(); ~Z(); }};\nnamespace legacy {{\n{body}\n}}\n");
        let u = format!("#include \"h.h\"\nZ::Z() {{}}\nZ::~Z() {{}}\n{pre}{use_}\n");
        let files = [("h.h", h.as_str()), ("u.cpp", u.as_str())];
        // Until WP-295 the class arm recorded `TM<int>` under a class-level `extern
        // template struct TM<int>;` as a virtual declared-only member of `TM` (an
        // over-pin: these classes have no vtable; ledger row 43). Kiln's
        // `vtable_emission` answers `NoSymbol(NotDynamic)`: no record. The function
        // arm's answer, which this test is about, is read from the extract: no member
        // is declared only, and `TM` moves.
        let (_f_scratch, _f_tree, f) = try_extract(&format!("wp217_fr2_mx_{tag}"), &files, "u.cpp");
        let f = f.expect(tag);
        assert_eq!(declared_only_members(&f), 0, "{tag}");
        let (_fixture, stays) =
            stay_of(&format!("wp217_fr2_m_{tag}"), &files, &[("u.cpp", &[])], "legacy::TM");
        assert_eq!(stays, None, "{tag}");
    }
}

/// The number of declared-only members (`DefinedFact::declared_only_members`) an
/// extract records, over all its blobs, each `is_virtual` when it is a class (WP-217-I).
fn declared_only_members(f: &ObserverFacts) -> usize {
    f.blobs
        .values()
        .filter_map(|(blob, _)| blob.row(FACT_KIND_DEFINED))
        .map(|payload| DefinedFact::from_bytes(payload).unwrap().declared_only_members.len())
        .sum()
}

/// Migration extraction requires a file-backed main observer.
#[test]
fn fold_wp429_reports_migration_main_path_requirement() {
    let u = "#include \"h.h\"\nvoid f() { auto *p = new legacy::M[2]; (void)p; }\n";
    let files = [("h.h", M_DTOR_DECLARED), ("u.cpp", u)];
    let (_scratch, _tree, facts) = try_extract_as("wp429-stdin", &files, "u.cpp", true);
    assert_eq!(facts.unwrap_err(), "the unit's main file has no path");
}

/// Re-check b's SF-4 (`zz217b_used_probes`): the deleting destructor of a class with a
/// virtual destructor odr-uses its `operator delete` ([class.dtor]/16), a use only Kiln
/// sees. Attribution to the main file is the only thing that keeps `M` (before WP-217
/// these failed open). clang++-19 needs `legacy::M::operator delete(void*)` in each.
#[test]
fn fold_wp217_fr2_deleting_dtor_shapes() {
    let inline_dtor = "namespace legacy { struct M { M() {} virtual ~M() {} \
                       static void operator delete(void *); }; }\n";
    let key_fn = "namespace legacy { struct M { M() {} virtual ~M(); \
                  static void operator delete(void *); }; }\n";
    for (tag, h, u) in [
        ("op_delete", inline_dtor, "#include \"h.h\"\nvoid f() { legacy::M m; (void)m; }\n"),
        ("keyfn", key_fn, "#include \"h.h\"\nlegacy::M::~M() {}\n"),
        (
            "derived",
            inline_dtor,
            "#include \"h.h\"\nstruct H : legacy::M { ~H() override {} };\n\
             void f() { H h; (void)h; }\n",
        ),
    ] {
        let files = [("h.h", h), ("u.cpp", u)];
        let (_f_scratch, _f_tree, f) = try_extract(&format!("wp217_fr2_dd_{tag}"), &files, "u.cpp");
        let f = f.expect(tag);
        assert_eq!(
            used_rows(&f),
            [("h.h".to_owned(), if tag == "keyfn" { 2 } else { 1 }, false)],
            "{tag}"
        );
        assert!(m_stays(&format!("wp217_fr2_dd_{tag}_fold"), &files, &[("u.cpp", &[])]), "{tag}");
    }
}

/// Re-check b's N-1 (mutant Y4throw): a `throw` in a header odr-uses `~M()` (the
/// exception object is destroyed, [except.throw]/4; clang++-19 passes
/// `legacy::M::~M()` to `__cxa_throw`). The use must be recorded in the header's blob,
/// with nothing attributed; without the scan's `throw` arm Kiln's mark would be
/// attributed to the main file instead (same stay set). `throw m;` (an lvalue, copied
/// into the exception object) is placed by the `throw` arm alone; `throw legacy::M();`
/// is also placed through the temporary's `CXXBindTemporaryExpr`.
#[test]
fn fold_wp217_fr2_throw_use_in_header_blob() {
    for (tag, t) in [
        ("lvalue", "#include \"h.h\"\ninline void thrower(const legacy::M &m) { throw m; }\n"),
        ("temporary", "#include \"h.h\"\ninline void thrower() { throw legacy::M(); }\n"),
    ] {
        let u = "#include \"t.h\"\n";
        let files = [("h.h", M_DTOR_DECLARED), ("t.h", t), ("u.cpp", u)];
        let (_f_scratch, _f_tree, f) =
            try_extract(&format!("wp217_fr2_throw_{tag}"), &files, "u.cpp");
        let f = f.expect(tag);
        assert_eq!(used_rows(&f), [("h.h".to_owned(), 1, false)], "{tag}");
        assert!(
            m_stays(&format!("wp217_fr2_throw_{tag}_fold"), &files, &[("u.cpp", &[])]),
            "{tag}"
        );
    }
}

// ---------------------------------------------------------------------------
// WP-217-I (design revisit 217r §3, §5; re-check c of fix round 2): WA-2 closed by an
// over-pin (Kiln's `vtable_emission` since WP-295), WA-4 refused, WA-3 open, W-5 closed
// by WP-295 (ledger row 43, Kiln WP-3867).

/// A `Z` with every special member user-provided, and its definitions (re-check c's
/// probe prelude): a member of type `Z` makes a defaulted special member non-trivial.
const FR3_Z: &str = "struct Z { Z(); Z(const Z&); Z(Z&&); Z& operator=(const Z&); \
                     Z& operator=(Z&&); ~Z(); };\n";
const FR3_ZD: &str = "Z::Z(){} Z::Z(const Z&){} Z::Z(Z&&){} Z& Z::operator=(const Z&)\
                      {return *this;} Z& Z::operator=(Z&&){return *this;} Z::~Z(){}\n";

/// Re-check c's three WA-2 shapes: `(tag, header, user)`, each a dynamic class
/// template under `extern template struct TM<int>;` whose vtable only the library with
/// the explicit instantiation definition emits.
fn fr3_vtable_shapes() -> [(&'static str, String, String); 3] {
    let et = "extern template struct TM<int>;";
    [
        (
            "vdtor_default_nontrivial",
            format!(
                "{FR3_Z}namespace legacy {{ template <class T> struct TM {{ Z z; \
                 virtual ~TM() = default; }}; {et} }}\n"
            ),
            format!(
                "#include \"h.h\"\n{FR3_ZD}int f() {{ legacy::TM<int> x; legacy::TM<int> *p = \
                 new legacy::TM<int>; delete p; (void)x; return 0; }}\n"
            ),
        ),
        (
            "vdtor_default_trivial",
            format!(
                "{FR3_Z}namespace legacy {{ template <class T> struct TM {{ \
                 virtual ~TM() = default; }}; {et} }}\n"
            ),
            format!(
                "#include \"h.h\"\n{FR3_ZD}int f() {{ legacy::TM<int> x; (void)x; return 0; }}\n"
            ),
        ),
        (
            "implicit_virtual_dtor",
            format!(
                "{FR3_Z}struct VB {{ virtual ~VB(); }};\nnamespace legacy {{ template <class T> \
                 struct TM : VB {{ int i = 0; }}; {et} }}\n"
            ),
            format!(
                "#include \"h.h\"\n{FR3_ZD}VB::~VB() {{}}\nint f() {{ legacy::TM<int> x; \
                 return x.i; }}\n"
            ),
        ),
    ]
}

/// Re-check c's WA-2: a class template's vtable under an explicit instantiation
/// declaration is emitted only by the explicit instantiation definition, so a
/// translation unit that constructs `legacy::TM<int>` references `vtable for
/// legacy::TM<int>`, and with the library not rebuilt `TM` must stay (S2). Before
/// WP-217-I no record asked about a class's own symbols; every member function here is
/// defaulted on its first declaration (or implicit), emitted with every use, so `TM`
/// moved. The class arm records `TM<int>`, whose own kind (Kiln's `Ast::spec_info`) is
/// an explicit instantiation declaration, as a virtual declared-only member of `TM`.
///
/// Clang proof (re-check c, `.build/review-217/c/clang/` `vdtor2`, `vdtor3`, `implvd`;
/// clang++-19 `-O0`, library `template struct legacy::TM<int>;` built against the old
/// header and not rebuilt): the pre-image links, the post-image's object has
/// `U vtable for acme::TM<int>` and the link fails. Kills the mutant "class arm
/// removed".
#[test]
fn fold_wp217_fr3_extern_template_vtable_stays() {
    for (tag, h, u) in fr3_vtable_shapes() {
        let files = [("h.h", h.as_str()), ("u.cpp", u.as_str())];
        let (_fixture, stays) =
            stay_of(&format!("wp217_fr3_vt_{tag}"), &files, &[("u.cpp", &[])], "legacy::TM");
        assert_eq!(stays, Some(vec![StayReason::S2DeclaredOnly]), "{tag}");
    }
}

/// WA-2's shapes with the explicit instantiation definition in a translation unit of
/// the plan (`lib.cpp`, `template struct legacy::TM<int>;`): it emits the vtable group,
/// the class arm records `TM<int>` as defined there, and the union cancels `u.cpp`'s
/// declared-only record, so `TM` moves. Kills the mutant "the definition's `defined`
/// record removed".
#[test]
fn fold_wp217_fr3_extern_template_vtable_defined_in_plan_moves() {
    let l = "#include \"h.h\"\ntemplate struct legacy::TM<int>;\n";
    for (tag, h, u) in fr3_vtable_shapes() {
        let files = [("h.h", h.as_str()), ("u.cpp", u.as_str()), ("lib.cpp", l)];
        let (_fixture, stays) = stay_of(
            &format!("wp217_fr3_vtp_{tag}"),
            &files,
            &[("u.cpp", &[]), ("lib.cpp", &[])],
            "legacy::TM",
        );
        assert_eq!(stays, None, "{tag}");
    }
}

/// The implementer's variants of WA-2's class (a class's own symbols, which only the
/// translation unit with the explicit instantiation definition emits), each with
/// `lib.cpp` holding that definition: `TM` stays when only `u.cpp` is in the plan, and
/// moves when `lib.cpp` is too. Clang proof (`.build/impl-217i/clang/var/`, clang++-19
/// `-O0`, library built against the old header and not rebuilt): the pre-image links,
/// the post-image fails with an undefined reference to `vtable for acme::TM<int>::N`
/// (`member_class`: `extern template struct TM<int>::N;`, read through Kiln's
/// `Ast::member_spec_info`), `vtable for acme::TM<int>::N<int>` (`member_class_template`),
/// `vtable for acme::TM<int>` (`after_implicit`: the declaration after an implicit
/// instantiation in the same translation unit; `in_main_file`: the declaration in
/// `u.cpp`), `vtable for acme::TM<int*>` (`partial_specialization`), and `typeinfo for
/// acme::TM<int>` (`typeid_only`: no object built, RTTI is still the class's symbol).
/// The two shapes that move with `u.cpp` alone (`.build/impl-217i/clang/var/eidthendef`,
/// `explspec`: the post-image object defines the vtable `V` and links without the
/// library): an explicit instantiation definition after the declaration in the same
/// translation unit, and an explicit specialization (its own unit, not an
/// instantiation).
#[test]
fn fold_wp217_fr3_extern_template_vtable_variants() {
    let tmv = "template <class T> struct TM { virtual ~TM() = default; };";
    for (tag, h, u, l, stays_alone) in [
        (
            "member_class",
            "template <class T> struct TM { struct N { virtual ~N() = default; }; };\n\
             extern template struct TM<int>::N;"
                .to_owned(),
            "int f() { legacy::TM<int>::N n; (void)n; return 0; }",
            "template struct legacy::TM<int>;",
            true,
        ),
        (
            "member_class_template",
            "template <class T> struct TM { template <class U> struct N { virtual ~N() = \
             default; }; };\nextern template struct TM<int>::N<int>;"
                .to_owned(),
            "int f() { legacy::TM<int>::N<int> n; (void)n; return 0; }",
            "template struct legacy::TM<int>::N<int>;",
            true,
        ),
        (
            "after_implicit",
            tmv.to_owned(),
            "int g() { legacy::TM<int> x; (void)x; return 0; }\n\
             extern template struct legacy::TM<int>;\n\
             int f() { legacy::TM<int> y; (void)y; return g(); }",
            "template struct legacy::TM<int>;",
            true,
        ),
        (
            "in_main_file",
            tmv.to_owned(),
            "extern template struct legacy::TM<int>;\n\
             int f() { legacy::TM<int> x; (void)x; return 0; }",
            "template struct legacy::TM<int>;",
            true,
        ),
        (
            "partial_specialization",
            "template <class T> struct TM;\n\
             template <class T> struct TM<T *> { virtual ~TM() = default; };\n\
             extern template struct TM<int *>;"
                .to_owned(),
            "int f() { legacy::TM<int *> x; (void)x; return 0; }",
            "template struct legacy::TM<int *>;",
            true,
        ),
        (
            "typeid_only",
            format!("{tmv}\nextern template struct TM<int>;"),
            "int f() { return typeid(legacy::TM<int>).name()[0] == 0; }",
            "template struct legacy::TM<int>;",
            true,
        ),
        (
            "definition_after_declaration",
            format!("{tmv}\nextern template struct TM<int>;"),
            "template struct legacy::TM<int>;\nint f() { legacy::TM<int> x; (void)x; return 0; }",
            "",
            false,
        ),
        (
            "explicit_specialization",
            "template <class T> struct TM {};\n\
             template <> struct TM<int> { virtual ~TM() = default; };"
                .to_owned(),
            "int f() { legacy::TM<int> x; (void)x; return 0; }",
            "",
            false,
        ),
    ] {
        let h = format!(
            "namespace std {{ class type_info {{ public: const char *name() const noexcept; }}; }}\n\
             namespace legacy {{\n{h}\n}}\n"
        );
        let u = format!("#include \"h.h\"\n{u}\n");
        let l = format!("#include \"h.h\"\n{l}\n");
        let files = [("h.h", h.as_str()), ("u.cpp", u.as_str()), ("lib.cpp", l.as_str())];
        let (_fixture, stays) =
            stay_of(&format!("wp217_fr3_vv_{tag}"), &files, &[("u.cpp", &[])], "legacy::TM");
        assert_eq!(
            stays,
            stays_alone.then(|| vec![StayReason::S2DeclaredOnly]),
            "{tag}: u.cpp alone"
        );
        let (_fixture, stays) = stay_of(
            &format!("wp217_fr3_vvl_{tag}"),
            &files,
            &[("u.cpp", &[]), ("lib.cpp", &[])],
            "legacy::TM",
        );
        assert_eq!(stays, None, "{tag}: with lib.cpp");
    }
}

/// WP-217-I's documented over-pin (ledger row 43), closed by WP-295 D-B: the class arm
/// read only the class's own explicit instantiation kind, so a class template with no
/// vtable under `extern template` stayed, used or not. Kiln's `vtable_emission`
/// answers `NoSymbol(NotDynamic)` for `P<int>`: no record, and `P`, which nothing
/// uses, moves. (A used member of it is held by its own record:
/// `fold_wp295_extern_template_variant_stays`.)
#[test]
fn fold_wp217_fr3_extern_template_nondynamic_overpin() {
    let h = "namespace legacy { template <class T> struct P { int i; };\n\
             extern template struct P<int>; }\n";
    let u = "#include \"h.h\"\nint f() { return 0; }\n";
    let (_fixture, stays) =
        stay_of("wp217_fr3_overpin", &[("h.h", h), ("u.cpp", u)], &[("u.cpp", &[])], "legacy::P");
    assert_eq!(stays, None);
}

/// Re-check c's WA-3 (open): a pure virtual destructor always needs a definition, and a
/// pure function needs one when it is called qualified. With that body in a library
/// the plan does not rebuild, `legacy::B` must stay; today the pure arm of
/// `is_func_defined_here` counts a pure function as defined and `B` moves. Clang proof
/// (re-check c `purebody`, `purecall`): the post-image has `U acme::B::~B()`, resp.
/// `U acme::B::f()`, and the link fails. Closing it needs Kiln's `fn_emission`
/// (`Elsewhere(PureNoBody)`) and KR20's `USED` contract for pure functions.
#[test]
#[ignore = "WA-3 open: ledger row 43; needs Kiln WP-3867 (fn_emission) and KR20's USED contract"]
fn fold_wp217_fr3_pure_body_elsewhere_stays() {
    for (tag, h, u) in [
        (
            "pure_dtor",
            "namespace legacy { struct B { virtual ~B() = 0; }; }\n",
            "#include \"h.h\"\nstruct D : legacy::B {};\nint f() { D d; (void)d; return 0; }\n",
        ),
        (
            "pure_qualified_call",
            "namespace legacy { struct B { virtual int f() = 0; }; }\n",
            "#include \"h.h\"\nstruct D : legacy::B { int f() override { return B::f() + 1; } };\n\
             int g() { D d; return d.f(); }\n",
        ),
    ] {
        let (_fixture, stays) = stay_of(
            &format!("wp217_fr3_pure_{tag}"),
            &[("h.h", h), ("u.cpp", u)],
            &[("u.cpp", &[])],
            "legacy::B",
        );
        assert_eq!(stays, Some(vec![StayReason::S2DeclaredOnly]), "{tag}");
    }
}

/// The guard against "every interface stays" for WA-3's eventual fix: a pure function
/// with no body anywhere, called only virtually (`b->f()` on a derived object), needs
/// no definition, and a pure destructor whose body is in a second translation unit of
/// the plan is provided by it; in both `legacy::B` moves.
#[test]
fn fold_wp217_fr3_unused_pure_interface_moves() {
    let fh = "namespace legacy { struct B { virtual int f() = 0; }; }\n";
    let fu = "#include \"h.h\"\nstruct D : legacy::B { int f() override { return 1; } };\n\
              int g() { D d; legacy::B *b = &d; return b->f(); }\n";
    let (_fixture, stays) = stay_of(
        "wp217_fr3_pure_unused",
        &[("h.h", fh), ("u.cpp", fu)],
        &[("u.cpp", &[])],
        "legacy::B",
    );
    assert_eq!(stays, None);
    let dh = "namespace legacy { struct B { virtual ~B() = 0; }; }\n";
    let du = "#include \"h.h\"\nstruct D : legacy::B {};\nint f() { D d; (void)d; return 0; }\n";
    let dl = "#include \"h.h\"\nlegacy::B::~B() {}\n";
    let (_fixture, stays) = stay_of(
        "wp217_fr3_pure_dtor_in_plan",
        &[("h.h", dh), ("u.cpp", du), ("lib.cpp", dl)],
        &[("u.cpp", &[]), ("lib.cpp", &[])],
        "legacy::B",
    );
    assert_eq!(stays, None);
}

/// Re-check c's WA-4: a GNU inline function's definition is not externally visible in
/// C++, so clang does not emit it and a call needs the symbol from a library
/// (`gnuinl`: `U acme::gi()`, the link fails). Until Kiln's `fn_emission` answers
/// `Elsewhere(GnuInline)` the extract refuses, naming the function. The implementer's
/// variants (`.build/impl-217i/clang/var/`, each `U` and a failed link after the move):
/// the attribute on a non-defining redeclaration only (`gnuredecl`), and on a member
/// function (`gnumember`). Kills the mutant "refusal removed".
///
/// Re-check d's MF-1 (class: a check that reads only one redeclaration): the attribute
/// on a later defining redeclaration only (`later_definition`; the reviewer's `glater`,
/// `U acme::gi()`, the link fails). Fix round 1's variants, each with the attribute
/// absent from the first declaration and each `U` and a failed link after the move
/// (`.build/impl-217i-fr1/clang/`): a third redeclaration (`third`), a middle
/// non-defining redeclaration before a plain definition (`middle`), the definition in
/// another header (`otherhdr`), and an out-of-class member definition (`member`). Kills
/// the mutant "check `Ast::first` only" (M7).
#[test]
fn fold_wp217_fr3_gnu_inline_refuses() {
    for (tag, h, u, name) in [
        (
            "wa4",
            "namespace legacy { extern inline __attribute__((gnu_inline)) int gi() { return 1; } }\n",
            "#include \"h.h\"\nint f() { return legacy::gi(); }\n",
            "legacy::gi",
        ),
        (
            "redeclaration",
            "namespace legacy { extern __attribute__((gnu_inline)) inline int gi();\n\
             inline int gi() { return 1; } }\n",
            "#include \"h.h\"\nint f() { return legacy::gi(); }\n",
            "legacy::gi",
        ),
        (
            "member",
            "namespace legacy { struct S { __attribute__((gnu_inline)) inline int f() \
             { return 1; } }; }\n",
            "#include \"h.h\"\nint g() { legacy::S s; return s.f(); }\n",
            "legacy::S::f",
        ),
        (
            "later_definition",
            "namespace legacy { int gi(); extern inline __attribute__((gnu_inline)) int gi() \
             { return 1; } }\n",
            "#include \"h.h\"\nint f() { return legacy::gi(); }\n",
            "legacy::gi",
        ),
        (
            "third",
            "namespace legacy { int gi(); int gi();\n\
             extern inline __attribute__((gnu_inline)) int gi() { return 1; } }\n",
            "#include \"h.h\"\nint f() { return legacy::gi(); }\n",
            "legacy::gi",
        ),
        (
            "middle",
            "namespace legacy { int gi(); extern __attribute__((gnu_inline)) inline int gi();\n\
             inline int gi() { return 1; } }\n",
            "#include \"h.h\"\nint f() { return legacy::gi(); }\n",
            "legacy::gi",
        ),
        (
            "member",
            "namespace legacy { struct S { int f(); };\n\
             __attribute__((gnu_inline)) inline int S::f() { return 1; } }\n",
            "#include \"h.h\"\nint g() { legacy::S s; return s.f(); }\n",
            "legacy::S::f",
        ),
    ] {
        let (_r_scratch, _r_tree, r) =
            try_extract(&format!("wp217_fr3_gnu_{tag}"), &[("h.h", h), ("u.cpp", u)], "u.cpp");
        let e = r.err().unwrap_or_else(|| panic!("{tag}: the extract must refuse"));
        assert!(e.starts_with("unit_unknown: kiln/emission: gnu_inline: "), "{tag}: {e}");
        assert!(e.contains(name), "{tag}: {e}");
    }
    // The definition in another header than the first declaration.
    let (_r_scratch, _r_tree, r) = try_extract(
        "wp217_fr3_gnu_otherhdr",
        &[
            ("h.h", "#pragma once\nnamespace legacy { int gi(); }\n"),
            (
                "h2.h",
                "#pragma once\n#include \"h.h\"\nnamespace legacy { extern inline \
                 __attribute__((gnu_inline)) int gi() { return 1; } }\n",
            ),
            ("u.cpp", "#include \"h2.h\"\nint f() { return legacy::gi(); }\n"),
        ],
        "u.cpp",
    );
    let e = r.err().unwrap_or_else(|| panic!("otherhdr: the extract must refuse"));
    assert!(e.starts_with("unit_unknown: kiln/emission: gnu_inline: legacy::gi"), "otherhdr: {e}");
}

/// WP-217-I: a class under an explicit instantiation declaration whose key Slip cannot
/// compute (a keyless class template: a lambda in its requires-clause) cannot be
/// recorded as declared only, so the extract refuses (`class_key`) rather than drop the
/// record. Its explicit instantiation definition records nothing and does not refuse
/// (a dropped `defined` record can only hold more; `relocate_render`'s
/// `render_fr10_keyless_pass_3b` covers it end to end).
#[test]
fn fold_wp217_fr3_keyless_class_declaration_refuses() {
    let kc = "template <class T> requires ([] { return true; }()) struct C { \
              virtual ~C() = default; };\n";
    let u = "#include \"h.h\"\nint f() { legacy::C<int> x; (void)x; return 0; }\n";
    let h = format!("namespace legacy {{\n{kc}extern template struct C<int>;\n}}\n");
    let (_r_scratch, _r_tree, r) =
        try_extract("wp217_fr3_keyless_eid", &[("h.h", &h), ("u.cpp", u)], "u.cpp");
    let e = r.expect_err("the extract must refuse");
    assert!(e.starts_with("unit_unknown: class_key: legacy::C<int>"), "{e}");
    let h = format!("namespace legacy {{\n{kc}template struct C<int>;\n}}\n");
    let (_def_scratch, _def_tree, facts) =
        try_extract("wp217_fr3_keyless_eidef", &[("h.h", &h), ("u.cpp", u)], "u.cpp");
    facts.expect("a definition records nothing and does not refuse");
}

/// W-5 (design revisit 217r §1.4), with the explicit instantiation declaration of the
/// member alone: `a.cpp` uses `TM<int>::h()` as an implicit instantiation and defines
/// it (`linkonce_odr`), `b.cpp` sees `extern template int TM<int>::h();` and only
/// references it, and the explicit instantiation definition is in a library the plan
/// does not rebuild. `a.o` and `b.o` go into different binaries, so `a`'s copy does
/// not provide `b`'s symbol, and `TM` must stay; today `a.cpp`'s `defined` record
/// cancels `b.cpp`'s and `TM` moves. With the definition in the plan (`lib.cpp`), `TM`
/// moves.
///
/// Clang proof (`.build/impl-217i/clang/w5/run.sh`, clang++-19 `-O0`, with the
/// class-level `extern template struct TM<int>;`; the member-level declaration is
/// `var/w5m`): binary A (`a.o` alone) links before and after; binary B (`b.o` with the
/// old library) links before, and after the move fails with an undefined reference to
/// `acme::TM<int>::h()`; with the library rebuilt, B links. Closed by WP-295 D-B:
/// `a.cpp`'s `h` answers `OnUse(ImplicitInstantiation)` from an owned pattern and
/// records nothing, so it no longer cancels `b.cpp`'s declared-only record.
#[test]
fn fold_wp217_fr3_implicit_instantiation_does_not_provide() {
    let h = "namespace legacy { template <class T> struct TM { int h() { return 1; } }; }\n";
    let a = "#include \"h.h\"\nint fa() { legacy::TM<int> x; return x.h(); }\n";
    let b = "#include \"h.h\"\nnamespace legacy { extern template int TM<int>::h(); }\n\
             int fb() { legacy::TM<int> x; return x.h(); }\n";
    let l = "#include \"h.h\"\ntemplate int legacy::TM<int>::h();\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b), ("lib.cpp", l)];
    let (_fixture, stays) =
        stay_of("wp217_fr3_w5", &files, &[("a.cpp", &[]), ("b.cpp", &[])], "legacy::TM");
    assert_eq!(stays, Some(vec![StayReason::S2DeclaredOnly]));
    let (_fixture, stays) = stay_of(
        "wp217_fr3_w5_in_plan",
        &files,
        &[("a.cpp", &[]), ("b.cpp", &[]), ("lib.cpp", &[])],
        "legacy::TM",
    );
    assert_eq!(stays, None);
}

/// W-5 with the class-level `extern template struct TM<int>;` in `b.cpp` (the shape of
/// the design and of the clang proof `.build/impl-217i/clang/w5/`): `TM` stays. Until
/// WP-295 the class arm's record of `TM<int>` in `b.cpp` (an over-pin: `TM<int>` has no
/// vtable) held it; under Kiln's query (WP-295 D-B) `b.cpp`'s `h` is
/// `Elsewhere(ExplicitInstDeclaration)`, declared only and used, and `a.cpp`'s
/// `OnUse(ImplicitInstantiation)` records nothing to cancel it. With the definition in
/// the plan, `TM` moves.
#[test]
fn fold_wp217_fr3_implicit_instantiation_class_level_overpinned() {
    let h = "namespace legacy { template <class T> struct TM { int h() { return 1; } }; }\n";
    let a = "#include \"h.h\"\nint fa() { legacy::TM<int> x; return x.h(); }\n";
    let b = "#include \"h.h\"\nnamespace legacy { extern template struct TM<int>; }\n\
             int fb() { legacy::TM<int> x; return x.h(); }\n";
    let l = "#include \"h.h\"\ntemplate struct legacy::TM<int>;\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b), ("lib.cpp", l)];
    let (_fixture, stays) =
        stay_of("wp217_fr3_w5c", &files, &[("a.cpp", &[]), ("b.cpp", &[])], "legacy::TM");
    assert_eq!(stays, Some(vec![StayReason::S2DeclaredOnly]));
    let (_fixture, stays) = stay_of(
        "wp217_fr3_w5c_in_plan",
        &files,
        &[("a.cpp", &[]), ("b.cpp", &[]), ("lib.cpp", &[])],
        "legacy::TM",
    );
    assert_eq!(stays, None);
}

/// G-1 (re-check d of WP-217-I; pre-existing on `main`; class: a moving unit named in
/// the mangled name of a symbol defined outside the plan). S2's kind 2 never ties a
/// moving unit to the symbols whose mangled names mention it, so `legacy::X` moves
/// while a symbol defined in a library the plan does not rebuild still names
/// `legacy::X`. Clang (clang++-19 `-O0`, only `X` renamed; `.build/review-217/d/clang/`)
/// gives a post-image `U` naming `acme::X` and a failed link for each shape:
/// - inside `--from`: `legacy::g(X)` declared only, which stays (S2) while `X` moves
///   (`out/g1split`: `U legacy::g(acme::X)`), and a static member of a staying class
///   (`U acme::K::take(acme::X)`);
/// - outside `--from`: `void g(legacy::X)` (`U g(acme::X)`), `extern template struct
///   other::V<legacy::X>`, `struct O { static int take(const legacy::X &); }`
///   (`U O::take(acme::X const&)`), and `extern template struct W<legacy::X>` with a
///   static data member (`U W<acme::X>::n`).
///
/// Each asserts `legacy::X` stays. Fails open until Kiln's `Ast::symbol_mentions(d)`
/// and WP-3867 (ledger row 44); `fold_g1_unmangled_mentions_move` pins the shapes that
/// move correctly today.
#[test]
#[ignore = "G-1: needs Kiln symbol_mentions, ledger row 44"]
fn fold_g1_signature_mentions_stay() {
    let shapes: [(&str, &str, &str); 6] = [
        (
            "in_from_declared_only",
            "namespace legacy { struct X { int v; }; int g(X); }\n",
            "#include \"h.h\"\nint f() { return legacy::g(legacy::X{1}); }\n",
        ),
        (
            "in_from_static_member",
            "namespace legacy { struct X { int v; }; struct K { static int take(X); }; }\n",
            "#include \"h.h\"\nint f() { return legacy::K::take(legacy::X{1}); }\n",
        ),
        (
            "global_fn",
            "namespace legacy { struct X { int v; }; }\nvoid g(legacy::X);\n",
            "#include \"h.h\"\nint f() { g(legacy::X{1}); return 0; }\n",
        ),
        (
            "other_extern_template",
            "namespace legacy { struct X { int v; }; }\nnamespace other { template <class T> \
             struct V { int h() { return 1; } }; extern template struct V<legacy::X>; }\n",
            "#include \"h.h\"\nint f() { other::V<legacy::X> v; return v.h(); }\n",
        ),
        (
            "member_of_other_class",
            "namespace legacy { struct X { int v; }; }\n\
             struct O { static int take(const legacy::X &); };\n",
            "#include \"h.h\"\nint f() { return O::take(legacy::X{1}); }\n",
        ),
        (
            "extern_template_static_data",
            "namespace legacy { struct X { int v; }; }\n\
             template <class T> struct W { static int n; };\nextern template struct W<legacy::X>;\n",
            "#include \"h.h\"\nint f() { return W<legacy::X>::n; }\n",
        ),
    ];
    let mut moved = Vec::new();
    let mut failed_fixtures = Vec::new();
    for (tag, h, u) in shapes {
        let (fixture, s) = stay_of(
            &format!("g1_mentions_{tag}"),
            &[("h.h", h), ("u.cpp", u)],
            &[("u.cpp", &[])],
            "legacy::X",
        );
        if s.is_none() {
            failed_fixtures.push(fixture);
            moved.push(tag);
        }
    }
    assert!(
        moved.is_empty(),
        "legacy::X moves though a symbol outside the plan names it: {moved:?}"
    );
}

/// G-1's boundary (re-check d of WP-217-I): a mention that is not in any mangled name
/// does not hold the unit. A non-template function's return type is not mangled
/// (`legacy::X *mk();`, clang `U mk()`, links after the move), nor is an `extern "C"`
/// function's signature. `legacy::X` moves in both, today and after G-1's fix.
#[test]
fn fold_g1_unmangled_mentions_move() {
    for (tag, h, u) in [
        (
            "return_type",
            "namespace legacy { struct X { int v; }; }\nlegacy::X *mk();\n",
            "#include \"h.h\"\nint f() { return mk()->v; }\n",
        ),
        (
            "extern_c",
            "namespace legacy { struct X { int v; }; }\nextern \"C\" void cg(legacy::X *);\n",
            "#include \"h.h\"\nint f() { cg(nullptr); return 0; }\n",
        ),
    ] {
        let (_fixture, s) = stay_of(
            &format!("g1_unmangled_{tag}"),
            &[("h.h", h), ("u.cpp", u)],
            &[("u.cpp", &[])],
            "legacy::X",
        );
        assert_eq!(s, None, "{tag}");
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
    let mut opts = fx.opts();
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
    // WP-407: the staying `hash_value(const Mine &)` is found by ADL only in `Mine`'s
    // namespace, but that potential reach (kind 7 `h_reach`) is forward-only: `Mine`
    // moves and the reach is reported lost.
    assert_eq!(out.stay_set.get(&k_mine), None);
    assert!(out.adl_reach_lost.iter().any(|r| r.from == k_mine), "{:?}", out.adl_reach_lost);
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
        let tree_parent =
            case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
        let tree = Tree::new(&tree_parent, label, &[("unit.cpp", src.as_bytes())]).unwrap();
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
        opts.odr_uses = true;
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
                        inclusions: unit.inclusions(),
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
    assert_run_texts(&fx, "a.cpp", &fp.blocks[0], &["#include \"dep/list.def\""]);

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
    assert_run_texts(&fx_ro, "h.h", &fp_ro.blocks[0], &["#include \"dep/inner_ro.h\""]);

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
    assert_run_texts(&fx_own, "h.h", &fp_own_h.blocks[0], &["#include \"inner.h\""]);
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
    let mut opts = fx_mix.opts();
    opts.policy = Policy::parse("stay legacy::inc_stayer\n").unwrap();
    let out_mix = fx_mix.fold_with(&mut opts).unwrap();
    let k_inc_mover = fx_mix.key_named("legacy::inc_mover");
    let fp_mix = out_mix.file_parts.get(&fx_mix.path("a.cpp")).unwrap();
    assert_eq!(fp_mix.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_mix.blocks[0].runs.is_empty());
    let rf = beside_hf(&fp_mix.blocks[0], &[k_inc_mover]);
    assert_eq!(rf.len(), 1);
    assert_eq!(rf[0].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(rf[0].pins, vec![k_inc_mover]);

    // 6. N2: owned included file with a Mixed nested block whose root opening is in the includer.
    let fx_n2 = Fixture::build(
        "fold_n2_included_root_mixed",
        &[
            ("inner.h", "namespace a {\nvoid sfn();\nstruct Mover {};\n}\n"),
            ("h.h", "namespace legacy {\n#include \"inner.h\"\n}\n"),
            ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_n2 = fx_n2.fold_default();
    let k_mover = fx_n2.key_named("legacy::a::Mover");
    let fp_n2_in = out_n2.file_parts.get(&fx_n2.path("inner.h")).unwrap();
    assert_eq!(fp_n2_in.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_n2_in.blocks[0].runs.is_empty());
    // WP-252 H-F: the stayer `sfn` is in a refused block, so no run covers it.
    let rf = beside_hf(&fp_n2_in.blocks[0], &[k_mover]);
    assert_eq!(rf.len(), 1);
    assert_eq!(rf[0].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(rf[0].pins, vec![k_mover]);
    let fp_n2_h = out_n2.file_parts.get(&fx_n2.path("h.h")).unwrap();
    // And the includer's root, whose members (through the member-level `#include`)
    // hold the same stayer.
    let rf = beside_hf(&fp_n2_h.blocks[0], &[k_mover]);
    assert_eq!(rf.len(), 1);
    assert_eq!(rf[0].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(rf[0].pins, vec![k_mover]);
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
    assert_run_texts(&fx, "h.h", &fp.blocks[0], &["DECL_IN_A(sfn)"]);

    // 2. W2 mixed macro opening -> `refuse(macro_body)`.
    let fx_mix = Fixture::build(
        "fold_w2_macro_mixed",
        &[(
            "a.cpp",
            "#define DECL_BOTH(s, m) namespace a { void s(); struct m {}; }\n\
             namespace legacy {\n\
             DECL_BOTH(sfn, Mover)\n\
             }\nvoid use() { legacy::a::sfn(); }\n",
        )],
        &[("a.cpp", &[])],
    );
    let out_mix = fx_mix.fold_default();
    let k_mover = fx_mix.key_named("legacy::a::Mover");
    let fp_mix = out_mix.file_parts.get(&fx_mix.path("a.cpp")).unwrap();
    assert_eq!(fp_mix.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_mix.blocks[0].runs.is_empty());
    let rf = beside_hf(&fp_mix.blocks[0], &[k_mover]);
    assert_eq!(rf.len(), 1);
    assert_eq!(rf[0].kind, BlockRefusalKind::MacroBody);
    assert_eq!(rf[0].pins, vec![k_mover]);

    // 3. N3 & MF-A: macro-written braces (`OPEN_A` / `CLOSE_A` with `body_lo == open_offset`)
    // on a nested block must refuse `macro_body` on the ROOT opening with non-empty root
    // subtree mover pins (`[Mine]`) so Round 2 converges cleanly to `AllStayers`.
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
            ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_n3 = fx_n3.fold_default();
    let k_mine_n3 = fx_n3.key_named("legacy::Mine");
    let fp_n3 = out_n3.file_parts.get(&fx_n3.path("h.h")).unwrap();
    assert_eq!(fp_n3.blocks.len(), 2);
    assert_eq!(fp_n3.blocks[1].body_lo, fp_n3.blocks[1].open_offset);
    // WP-252 H-F: the stayer `sfn` sits in the refused macro span, so the root also
    // refuses `stay_not_honoured`, with the same pins.
    let rf = beside_hf(&fp_n3.blocks[0], &[k_mine_n3]);
    assert_eq!(rf.len(), 1);
    assert_eq!(rf[0].lo, fp_n3.blocks[0].open_offset);
    assert_eq!(rf[0].hi, fp_n3.blocks[0].close_offset);
    assert_eq!(rf[0].kind, BlockRefusalKind::MacroBody);
    assert_eq!(rf[0].pins, vec![k_mine_n3]);
    assert!(fp_n3.blocks[0].runs.is_empty());
    assert!(fp_n3.blocks[1].refusals.is_empty());
    assert!(fp_n3.blocks[1].runs.is_empty());

    // Round 2: applying the refusal pins converges to AllStayers with zero refusals.
    let mut opts_n3_r2 = fx_n3.opts();
    opts_n3_r2.pins = rf[0].pins.clone();
    let out_n3_r2 = fx_n3.fold_with(&mut opts_n3_r2).unwrap();
    let fp_n3_r2 = out_n3_r2.file_parts.get(&fx_n3.path("h.h")).unwrap();
    assert_eq!(fp_n3_r2.blocks[0].disposition, BlockDisposition::AllStayers);
    assert!(fp_n3_r2.blocks[0].refusals.is_empty());
    assert!(fp_n3_r2.blocks[1].refusals.is_empty());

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

/// A macro opens the root, and the unit already has the destination. Kiln WP-6068
/// certifies the cut of such a root, so the plan closes `legacy`, opens `acme` and refuses
/// nothing. Kiln refused it before (`split_projection:QualifierUnstable`).
///
/// With an inline destination Slip refuses the block itself (`inline_mismatch`), and
/// nothing is written.
#[test]
fn wp802_a_macro_cut_is_certified_beside_a_populated_destination() {
    use slip_model::edits::{Piece, Reason, Stance};
    use slip_model::migrate::BASIS_FILE_EXT_MACRO_ROOT_CUTS;

    for (tag, destination, expected) in [
        ("wp426-cut-populated", "namespace acme {}\n", None),
        ("wp426-cut-inline", "inline namespace acme {}\n", Some(Reason::InlineMismatch)),
    ] {
        let source = format!(
            "{destination}#define OPEN namespace legacy {{\nOPEN\nint moves() {{ return 1; }}\n}}\n"
        );
        let fixture = Fixture::build(tag, &[("a.cpp", &source)], &[("a.cpp", &[])]);
        let folded = fixture.fold_default();
        let file = &folded.file_parts[&fixture.path("a.cpp")];
        assert!(file.extensions.iter().any(|row| row.kind == BASIS_FILE_EXT_MACRO_ROOT_CUTS));
        let plan = fixture.plan_observer("a.cpp", &[], &folded.basis, &folded.parts_bytes).unwrap();
        let refused: Vec<_> = plan
            .edits
            .claims
            .iter()
            .filter(|claim| claim.stance == Stance::Refuse)
            .map(|claim| claim.reason)
            .collect();
        assert_eq!(refused, Vec::from_iter(expected), "{tag}: {:?}", plan.edits);
        // The cut stands in front of the first declaration that moves.
        let written: Vec<_> = plan
            .edits
            .insertions
            .iter()
            .map(|cut| {
                let text = cut.pieces.iter().map(|piece| match piece {
                    Piece::Literal(text) | Piece::Identifier { text, .. } => {
                        String::from_utf8_lossy(text)
                    }
                    other => panic!("{tag}: {other:?}"),
                });
                (cut.at, text.collect::<String>())
            })
            .collect();
        let at = source.find("int moves").unwrap() as u64;
        let cut = expected.is_none().then(|| (at, "} namespace acme {".to_owned()));
        assert_eq!(written, Vec::from_iter(cut), "{tag}");
    }
}

/// An owned namespace macro uses file cuts for the mover portions of
/// every expansion. The fold leaves stayer-only expansions intact.
#[test]
fn wp426_owned_macro_braces_use_file_cuts() {
    use slip_model::migrate::{BASIS_FILE_EXT_MACRO_ROOT_CUTS, FileBasisPart, MacroRootCuts};

    let cuts = |part: &FileBasisPart| {
        let row = part.extensions.iter().find(|row| row.kind == BASIS_FILE_EXT_MACRO_ROOT_CUTS);
        MacroRootCuts::from_bytes(&row.expect("macro cut basis row").payload).unwrap().0
    };
    let ns = "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n";
    let fx = Fixture::build(
        "fold_n3_owned_macro_p05",
        &[
            ("ns.h", ns),
            (
                "a.cpp",
                "#include \"ns.h\"\nBEGIN_NS\ninline int m1() { return 1; }\nEND_NS\n\
                 BEGIN_NS\ninline int m2() { return 2; }\nEND_NS\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out = fx.fold_default();
    let fp = out.file_parts.get(&fx.path("a.cpp")).unwrap();
    assert_eq!(fp.blocks.len(), 2, "{fp:?}");
    let lead = cuts(fp);
    assert_eq!(lead.len(), 2);
    for ((b, cut), m) in fp.blocks.iter().zip(&lead).zip(["legacy::m1()", "legacy::m2()"]) {
        assert_eq!(b.body_lo, b.open_offset, "macro-written braces: {fp:?}");
        assert_eq!(b.disposition, BlockDisposition::AllMovers, "{fp:?}");
        assert!(b.refusals.is_empty(), "p05: {fp:?}");
        assert_eq!(cut.root.open_offset, b.open_offset);
        assert_eq!(cut.root.movers, [fx.key_named(m)]);
        assert!(cut.first_mover > b.body_lo && cut.first_mover < b.body_hi);
        assert!(b.runs.is_empty(), "{fp:?}");
    }

    // p05b: one block of stayers, one of movers, the same owned macro.
    let fx_b = Fixture::build(
        "fold_n3_owned_macro_p05b",
        &[
            ("ns.h", ns),
            (
                "a.cpp",
                "#include \"ns.h\"\nBEGIN_NS\ninline int m1() { return 1; }\nEND_NS\n\
                 BEGIN_NS\ninline int s() { return 2; }\nEND_NS\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let mut opts = fx_b.opts();
    opts.policy = Policy::parse("stay legacy::s()\n").unwrap();
    let out_b = fx_b.fold_with(&mut opts).unwrap();
    let fp_b = out_b.file_parts.get(&fx_b.path("a.cpp")).unwrap();
    let disp: Vec<_> = fp_b.blocks.iter().map(|b| b.disposition).collect();
    assert_eq!(disp, vec![BlockDisposition::AllMovers, BlockDisposition::AllStayers], "{fp_b:?}");
    assert!(fp_b.blocks.iter().all(|block| block.refusals.is_empty()), "p05b: {fp_b:?}");
    let lead = cuts(fp_b);
    assert_eq!(lead.len(), 1);
    assert_eq!(lead[0].root.open_offset, fp_b.blocks[0].open_offset);

    // A mixed block can reopen after its stayer run.
    let fx_m = Fixture::build(
        "fold_n3_owned_macro_mixed",
        &[
            ("ns.h", ns),
            (
                "a.cpp",
                "#include \"ns.h\"\nBEGIN_NS\ninline int m1() { return 1; }\n\
                 inline int s() { return 2; }\nEND_NS\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let mut opts = fx_m.opts();
    opts.policy = Policy::parse("stay legacy::s()\n").unwrap();
    let out_m = fx_m.fold_with(&mut opts).unwrap();
    let fp_m = out_m.file_parts.get(&fx_m.path("a.cpp")).unwrap();
    let mixed = &fp_m.blocks[0];
    assert_eq!(mixed.disposition, BlockDisposition::Mixed);
    assert!(mixed.refusals.is_empty(), "{fp_m:?}");
    assert_eq!(mixed.runs.len(), 1);
    let lead = cuts(fp_m);
    assert_eq!(lead.len(), 1);
    assert_eq!(lead[0].root.blocks, [mixed.open_offset]);
    assert_eq!(lead[0].root.movers, [fx_m.key_named("legacy::m1()")]);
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
            ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::sfn(); legacy::sfn2(); }\n"),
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
    let mut opts = fx_ot.opts();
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
    let distinct_non_mine: BTreeSet<_> =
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
    let mut opts_o6 = fx_o6.opts();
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
            (
                "m.cpp",
                "#include \"o2.h\"\n#include \"o3.h\"\n#include \"o7.h\"\nvoid use() { legacy::sfn(); legacy::a::sfn(); }\n",
            ),
        ],
        &[("m.cpp", &[])],
    );
    let out_o237 = fx_o237.fold_default();
    assert_eq!(
        out_o237.file_parts.get(&fx_o237.path("o2.h")).unwrap().blocks[0].disposition,
        BlockDisposition::Mixed,
        "O2 C++: outer must be Mixed"
    );
    // D-skip (WP-252): `a`'s only text is a skipped group no reading read, which decides
    // no disposition; `sfn` stays and nothing parsed moves, so the root is kept (was:
    // `Mixed` through the nested group).
    assert_eq!(
        out_o237.file_parts.get(&fx_o237.path("o3.h")).unwrap().blocks[0].disposition,
        BlockDisposition::AllStayers,
        "O3 C++: outer is kept (D-skip)"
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
    let err = fx.fold_with(&mut fx.opts()).unwrap_err();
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

/// Reads on-CPU `utime + stime` ticks from a Linux `/proc/*/stat` file
/// (immune to host-load scheduler preemption, zero `unsafe`; WP-229 FR1).
fn proc_cpu_ticks(path: &str) -> Option<u64> {
    let text = std::fs::read_to_string(path).ok()?;
    let rest = text.rsplit_once(')')?.1;
    let mut fields = rest.split_whitespace().skip(11);
    let utime: u64 = fields.next()?.parse().ok()?;
    let stime: u64 = fields.next()?.parse().ok()?;
    Some(utime.saturating_add(stime))
}

/// The sizes of the extract growth tests: 16× the units (WP-229 MF-A).
const GROWTH_SMALL_N: usize = 1_600;
/// See [`GROWTH_SMALL_N`].
const GROWTH_LARGE_N: usize = 25_600;
/// Deterministic `ExtractWork` counter scaling limit: `1.3 × 16 = 20.8×`.
/// Zero load dependence (WP-229, WP-235 MF-3).
const GROWTH_LIMIT: f64 = 20.8;
/// Thread-self on-CPU ratio backstop (`/proc/thread-self/stat`): `10 × ~17× = 170×`
/// (≥ 10× margin over unloaded linear growth, still strictly below `16² = 256×` for
/// a dominant uncounted O(N²) inner loop; WP-235 MF-3).
const CPU_GROWTH_LIMIT: f64 = 170.0;
/// The margin of [`members_pp_limit`] over pure binary-search growth: 5%, and no 1.3 noise
/// slack, because `pp_barrier_checks` is a deterministic counter (WP-239 review, MF-1).
const MEMBERS_PP_MARGIN: f64 = 1.05;

/// The `pp_barrier_checks` limit of [`fold_wp239_opening_members_linear_growth_1600_vs_25600`],
/// derived from its fixture's sizes (WP-239 review, MF-1). There the counter is mostly Pass
/// 3b's `innermost_opening`, a binary search per declaration over the file's opening slots
/// (`legacy` and its `n / 8` unnamed namespaces: `n / 8 + 1` slots, about `log2(n / 8 + 2)`
/// steps), plus 1–2 parent-walk steps per call. So the limit is
/// `1.05 × 16 × log2(3,202) / log2(202) ≈ 25.5×`. Clean code measures about 21.9×; a
/// quadratic grows it 256×; the review's `P2` (a sibling walk on 1 call in 512, or 256)
/// reached 25.76× (28.49×), under the old `1.3 × 16 × ln 25,600 / ln 1,600 ≈ 28.6`.
fn members_pp_limit() -> f64 {
    #[allow(clippy::cast_precision_loss, reason = "the fixture sizes are well below 2^52")]
    let steps = |n: usize| ((n / 8 + 2) as f64).log2();
    #[allow(clippy::cast_precision_loss, reason = "the fixture sizes are well below 2^52")]
    let units = (GROWTH_LARGE_N / GROWTH_SMALL_N) as f64;
    MEMBERS_PP_MARGIN * units * steps(GROWTH_LARGE_N) / steps(GROWTH_SMALL_N)
}

/// 2 AB + 2 BA rounds; the verdict is their median.
const GROWTH_ABBA_ROUNDS: usize = 4;

/// The fixture of [`fold_mf2_openings_linear_growth_1600_vs_25600`] at `n` openings
/// (one file, `a.cpp`).
///
/// - Every opening `i`: 4 `#define`s and `namespace legacy { struct S{i} { int v; }; }`.
///   The 4 macros per opening (6,400 vs 102,400 `#define`s) make an uncounted linear
///   scan of `defs_undefs` (`R1b`) and small-constant uncounted inner loops (`A1`,
///   `A2`) exceed the limit on CPU time.
/// - WP-239 (re-check c N-3): every 8th opening is followed by an opening of one
///   WP-232 unnamed unit, in turn a `static union { … };`, an unnamed namespace holding a
///   struct and an anonymous union, a `static_assert` and a using-directive (`n / 32`
///   of each), so `build_anon_union_objects`, `anon_union_object_keys`,
///   `unnamed_content_key`, `add_unnamed`, `unnamed_list` and `unnamed_scopes_check` in
///   `relocate/members.rs` run at both sizes.
fn growth_openings_source(n: usize) -> String {
    let mut src = String::new();
    for s in 0..n / 8 {
        let _ = writeln!(src, "namespace mf2_ud{s} {{}}");
    }
    for i in 0..n {
        for k in 0..4 {
            let _ = writeln!(src, "#define MF2_MACRO_{i}_{k} {i}");
        }
        let _ = writeln!(src, "namespace legacy {{ struct S{i} {{ int v; }}; }}");
        if i % 8 == 0 {
            let s = i / 8;
            let _ = match s % 4 {
                0 => writeln!(
                    src,
                    "namespace legacy {{ static union {{ int mf2_sa{s}; long mf2_sb{s}; }}; }}"
                ),
                1 => writeln!(
                    src,
                    "namespace legacy {{ namespace {{ struct U{s} {{ int v; }}; \
                     union {{ int mf2_ua{s}; }}; }} }}"
                ),
                2 => writeln!(src, "namespace legacy {{ static_assert({s} >= 0, \"s{s}\"); }}"),
                _ => writeln!(src, "namespace legacy {{ using namespace ::mf2_ud{s}; }}"),
            };
        }
    }
    src.push_str("int main() { return 0; }\n");
    src
}

/// The fixture of [`fold_wp239_opening_members_linear_growth_1600_vs_25600`] at `n`
/// units (one file, `a.cpp`): ONE opening of `namespace legacy` holding `n` WP-232
/// unnamed units, in turn (per 8) four `static union { … };`, two `static_assert`s, an
/// unnamed namespace holding an anonymous union and a using-directive. Its anonymous
/// unions give `n / 2 + n / 8` unnamed objects.
fn growth_members_source(n: usize) -> String {
    let mut src = String::new();
    for j in (7..n).step_by(8) {
        let _ = writeln!(src, "namespace mf2_bd{j} {{}}");
    }
    src.push_str("namespace legacy {\n");
    for j in 0..n {
        let _ = match j % 8 {
            0..=3 => writeln!(src, "static union {{ int mf2_bu{j}; }};"),
            4 | 5 => writeln!(src, "static_assert({j} < {n}, \"b{j}\");"),
            6 => writeln!(src, "namespace {{ union {{ int mf2_bn{j}; }}; }}"),
            _ => writeln!(src, "using namespace ::mf2_bd{j};"),
        };
    }
    src.push_str("}\nint main() { return 0; }\n");
    src
}

/// What a growth fixture's extract recorded in `MembersFact::unnamed`, over every
/// opening of every blob: proof that the fixture reaches WP-232's paths at its size.
#[derive(Debug, Default, PartialEq, Eq)]
struct UnnamedTally {
    /// Unnamed units recorded, summed over openings.
    units: usize,
    /// Of those, the ones flagged [`UnnamedUnit::USING_DIRECTIVE`].
    directives: usize,
    /// Of those, the ones flagged [`UnnamedUnit::TU_LOCAL`] (the anonymous unions).
    tu_local: usize,
    /// The most unnamed units in one opening.
    max_per_opening: usize,
}

fn unnamed_tally(f: &ObserverFacts) -> UnnamedTally {
    let mut t = UnnamedTally::default();
    for (blob, _) in f.blobs.values() {
        let Some(pl) = blob.row(FACT_KIND_MEMBERS) else { continue };
        for op in MembersFact::from_bytes(pl).unwrap().openings {
            let has = |flag: u8| op.unnamed.iter().filter(|u| u.flags & flag != 0).count();
            t.units += op.unnamed.len();
            t.directives += has(UnnamedUnit::USING_DIRECTIVE);
            t.tu_local += has(UnnamedUnit::TU_LOCAL);
            t.max_per_opening = t.max_per_opening.max(op.unnamed.len());
        }
    }
    t
}

/// One size's worker thread: it parses its fixture once, extracts once (warm), and then
/// runs `reps` extracts per command, answering with their on-CPU ticks.
struct GrowthWorker {
    work: slip_refactor::relocate::ExtractWork,
    warm_ticks: Option<u64>,
    tally: UnnamedTally,
    cmd: std::sync::mpsc::Sender<usize>,
    res: std::sync::mpsc::Receiver<Option<u64>>,
    handle: std::thread::JoinHandle<()>,
}

impl GrowthWorker {
    fn spawn(tag: &str, src: &str) -> Self {
        use slip_refactor::relocate::ExtractWork;

        let tree_parent =
            case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
        let tree = Tree::new(&tree_parent, tag, &[("a.cpp", src.as_bytes())]).unwrap();
        let root_str = tree.root().to_string_lossy().into_owned();
        let ownership = Ownership {
            owned: vec![root_str.as_bytes().to_vec()],
            readonly: Vec::new(),
            rebuilt: Vec::new(),
        };
        let obs = tree.observer("a.cpp", "c++20", &[]);
        let r = rule();
        let key_rules = slip_model::keys::RuleTable::new(vec![r.to_key_rule()]).unwrap();
        let (cmd, cmd_rx) = std::sync::mpsc::channel::<usize>();
        let (res_tx, res) = std::sync::mpsc::channel::<Option<u64>>();
        let (work_tx, work_rx) =
            std::sync::mpsc::channel::<(ExtractWork, Option<u64>, UnnamedTally)>();

        let handle = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let _keep_parent = tree_parent;
                let _keep_tree = tree;
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.odr_uses = true;
                opts.written = true;
                let _ = slip_kiln::parse_observer_with(
                    &obs,
                    slip_model::Phase::Map,
                    1,
                    opts,
                    move |unit| {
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
                            inclusions: unit.inclusions(),
                        };
                        let d = slip_digest::digest(&input, &digest_options(&key_rules, &ro));
                        // Warm one run and send exact deterministic `ExtractWork` + warm ticks.
                        let t0 = proc_cpu_ticks("/proc/thread-self/stat");
                        let f = extract_facts_from_digest(unit, &d, &r, &ownership, &subject_path)
                            .unwrap();
                        let warm_ticks = t0
                            .zip(proc_cpu_ticks("/proc/thread-self/stat"))
                            .map(|(a, b)| b.saturating_sub(a));
                        let _ = work_tx.send((f.work, warm_ticks, unnamed_tally(&f)));
                        // Wait for interleaved commands from the coordinator (`reps` calls each).
                        while let Ok(reps) = cmd_rx.recv() {
                            let t0 = proc_cpu_ticks("/proc/thread-self/stat");
                            for _ in 0..reps {
                                let _ = extract_facts_from_digest(
                                    unit,
                                    &d,
                                    &r,
                                    &ownership,
                                    &subject_path,
                                )
                                .unwrap();
                            }
                            let dt = t0
                                .zip(proc_cpu_ticks("/proc/thread-self/stat"))
                                .map(|(a, b)| b.saturating_sub(a));
                            if res_tx.send(dt).is_err() {
                                break;
                            }
                        }
                    },
                )
                .unwrap();
            })
            .unwrap();
        let (work, warm_ticks, tally) = work_rx.recv().expect("worker produced ExtractWork");
        Self { work, warm_ticks, tally, cmd, res, handle }
    }

    /// Runs `reps` extracts on the worker's thread; their on-CPU ticks.
    fn run(&self, reps: usize) -> Option<u64> {
        self.cmd.send(reps).unwrap();
        self.res.recv().unwrap()
    }
}

/// One growth measurement: exact `ExtractWork` and the recorded unnamed units at both
/// sizes, and the interleaved on-CPU time.
struct Growth {
    what: &'static str,
    small: (slip_refactor::relocate::ExtractWork, UnnamedTally),
    large: (slip_refactor::relocate::ExtractWork, UnnamedTally),
    round_ratios: Vec<f64>,
    cpu_small: Option<f64>,
    cpu_large: Option<f64>,
    total_cpu_ratio: Option<f64>,
}

/// Measures the extract at [`GROWTH_SMALL_N`] and [`GROWTH_LARGE_N`] units of `fixture`.
///
/// Interleaved ABBA on-CPU measurement (WP-229 N-A): only one worker runs at a time,
/// alternating (small x `small_reps`, large x 1) and (large x 1, small x `small_reps`), so
/// host-load and frequency drift hit both sizes symmetrically.
fn measure_extract_growth(what: &'static str, fixture: fn(usize) -> String) -> Growth {
    // Start both workers and let each finish its one-time parse + warm run
    // sequentially so neither competes with the other during warm-up.
    let small = GrowthWorker::spawn(&format!("{what}_1600"), &fixture(GROWTH_SMALL_N));
    let large = GrowthWorker::spawn(&format!("{what}_25600"), &fixture(GROWTH_LARGE_N));

    let mut round_ratios = Vec::with_capacity(GROWTH_ABBA_ROUNDS);
    let mut sum_small_ticks = 0u64;
    let mut sum_large_ticks = 0u64;
    let mut total_small_calls = 0u64;
    let mut total_large_calls = 0u64;

    if let Some(warm_s) = small.warm_ticks {
        // WP-239 (re-check c N-4): round up, so the small burst is at least 40 warm-run
        // ticks (1-tick quantization <= 2.5%); `40 / 16` used to give 2 reps, 32 ticks.
        let small_reps = usize::try_from(40_u64.div_ceil(warm_s.max(1)).clamp(2, 50)).unwrap_or(2);
        for round in 0..GROWTH_ABBA_ROUNDS {
            let (dt_s, dt_l) = if round % 2 == 0 {
                (small.run(small_reps), large.run(1))
            } else {
                let l = large.run(1);
                (small.run(small_reps), l)
            };
            if let (Some(ds), Some(dl)) = (dt_s, dt_l) {
                sum_small_ticks = sum_small_ticks.saturating_add(ds);
                sum_large_ticks = sum_large_ticks.saturating_add(dl);
                total_small_calls += small_reps as u64;
                total_large_calls += 1;
                #[allow(
                    clippy::cast_precision_loss,
                    reason = "tick and rep counts are tiny integers"
                )]
                {
                    let per_s = (ds.max(1) as f64) / (small_reps as f64);
                    let per_l = dl as f64;
                    round_ratios.push(per_l / per_s);
                }
            }
        }
    }

    let GrowthWorker { work: w_small, tally: t_small, cmd: cmd_s, handle: handle_s, .. } = small;
    let GrowthWorker { work: w_large, tally: t_large, cmd: cmd_l, handle: handle_l, .. } = large;
    drop(cmd_s);
    drop(cmd_l);
    handle_s.join().unwrap();
    handle_l.join().unwrap();

    #[allow(clippy::cast_precision_loss, reason = "tick and call counts are tiny integers")]
    let (total_cpu_ratio, cpu_small, cpu_large) =
        if total_small_calls > 0 && total_large_calls > 0 && sum_small_ticks > 0 {
            let s = sum_small_ticks as f64 / total_small_calls as f64;
            let l = sum_large_ticks as f64 / total_large_calls as f64;
            (Some(l / s), Some(s), Some(l))
        } else {
            (None, None, None)
        };
    Growth {
        what,
        small: (w_small, t_small),
        large: (w_large, t_large),
        round_ratios,
        cpu_small,
        cpu_large,
        total_cpu_ratio,
    }
}

impl Growth {
    /// The median of the per-round ratios.
    fn median_cpu_ratio(&self) -> Option<f64> {
        let mut sorted = self.round_ratios.clone();
        sorted.sort_by(f64::total_cmp);
        let mid = sorted.len() / 2;
        match sorted.len() {
            0 => None,
            l if l % 2 == 1 => Some(sorted[mid]),
            _ => Some(f64::midpoint(sorted[mid - 1], sorted[mid])),
        }
    }

    /// Asserts every `ExtractWork` counter and the median on-CPU ratio grew at most
    /// [`GROWTH_LIMIT`]×, except `pp_barrier_checks`, which grew at most `pp_limit`×.
    fn assert_within_limit(&self, pp_limit: f64) {
        let (w_small, w_large) = (&self.small.0, &self.large.0);
        let what = self.what;
        #[allow(clippy::cast_precision_loss, reason = "work counts are well below 2^52")]
        let ratio = |hi: u64, lo: u64| hi as f64 / lo as f64;
        let total_growth = ratio(w_large.total(), w_small.total());
        let key_growth = ratio(w_large.key_steps, w_small.key_steps);
        let pp_growth = ratio(w_large.pp_barrier_checks, w_small.pp_barrier_checks);
        let lookup_growth = ratio(w_large.lookup_steps, w_small.lookup_steps);
        let median_cpu_ratio = self.median_cpu_ratio();
        let (cpu_small, cpu_large) = (self.cpu_small, self.cpu_large);
        let (total_cpu_ratio, round_ratios) = (self.total_cpu_ratio, &self.round_ratios);

        eprintln!(
            "MF-D growth {what} (16x, {GROWTH_SMALL_N}->{GROWTH_LARGE_N}): total {}->{} \
             ({total_growth:.2}x), key_steps {}->{} ({key_growth:.2}x), pp_barrier_checks \
             {}->{} ({pp_growth:.2}x), lookup_steps {}->{} ({lookup_growth:.2}x), \
             interleaved_cpu={cpu_small:?}->{cpu_large:?} ticks/call \
             (median={median_cpu_ratio:?}x, total={total_cpu_ratio:?}x, rounds={round_ratios:.2?})",
            w_small.total(),
            w_large.total(),
            w_small.key_steps,
            w_large.key_steps,
            w_small.pp_barrier_checks,
            w_large.pp_barrier_checks,
            w_small.lookup_steps,
            w_large.lookup_steps,
        );
        for (counter, growth, limit, lo, hi) in [
            ("total", total_growth, GROWTH_LIMIT, w_small.total(), w_large.total()),
            ("key_steps", key_growth, GROWTH_LIMIT, w_small.key_steps, w_large.key_steps),
            (
                "pp_barrier_checks",
                pp_growth,
                pp_limit,
                w_small.pp_barrier_checks,
                w_large.pp_barrier_checks,
            ),
            (
                "lookup_steps",
                lookup_growth,
                GROWTH_LIMIT,
                w_small.lookup_steps,
                w_large.lookup_steps,
            ),
        ] {
            assert!(
                growth <= limit,
                "MF-D quadratic regression ({what}, {counter}): {GROWTH_SMALL_N}->{GROWTH_LARGE_N} \
                 grew {growth:.2}x ({lo} -> {hi}; limit {limit:.1}x)",
            );
        }
        if let Some(cg) = median_cpu_ratio {
            assert!(
                cg <= CPU_GROWTH_LIMIT,
                "MF-D quadratic regression ({what}, interleaved thread on-CPU time): \
                 {GROWTH_SMALL_N}->{GROWTH_LARGE_N} grew {cg:.2}x median \
                 (total={total_cpu_ratio:?}x, rounds={round_ratios:.2?}; \
                 {cpu_small:?} -> {cpu_large:?} ticks/call; limit {CPU_GROWTH_LIMIT:.1}x)",
            );
        }
    }
}

/// MF2' & MF-D (WP-229 FR2, MF-A + N-A; WP-239; WP-235 MF-3): fact extraction does
/// not grow quadratically in namespace openings, from 1,600 to 25,600 openings
/// (16× openings):
///
/// - **Deterministic `ExtractWork` counters (`<= 20.8×` = `1.3 × 16`):** zero-noise
///   bounds on `total`, `key_steps`, `pp_barrier_checks`, and `lookup_steps`
///   (`Keys`, `NsCache`, `FileCache`, `members.rs` PP/opening searches, blob rows).
/// - **Interleaved thread-self on-CPU backstop (`/proc/thread-self/stat`,
///   `<= 170.0×`, ≥ 10× margin over ~17× unloaded linear):** pure inner loops inside
///   the 14 individual extract passes (`ownership`, `defined`, `primaries`,
///   `existing`, `destination`, `readings`, `survey_*`) operate on standard
///   collections without routing every iteration through a shared counter; keeping a
///   ≥ 10×-margin thread-self on-CPU backstop catches dominant O(N²) inner-loop
///   regressions (256× growth) while staying immune to shared-host load jitter.
#[test]
fn fold_mf2_openings_linear_growth_1600_vs_25600() {
    let g = measure_extract_growth("mf2_growth", growth_openings_source);
    let (w_small, w_large) = (&g.small.0, &g.large.0);
    assert!(
        w_small.key_steps > 0
            && w_small.pp_barrier_checks >= GROWTH_SMALL_N as u64
            && w_small.lookup_steps > 0
            && w_large.pp_barrier_checks >= GROWTH_LARGE_N as u64,
        "work must be measured across all shared counters (incl. >=1 PP check per opening): \
         {w_small:?} {w_large:?}"
    );
    // WP-239 (re-check c N-3): the fixture reaches WP-232's unnamed-unit paths at both
    // sizes, one unit per added opening: `n / 32` static unions, `n / 32` unions in
    // unnamed namespaces (TU-local both), `n / 32` `static_assert`s and `n / 32`
    // using-directives.
    for (n, tally) in [(GROWTH_SMALL_N, &g.small.1), (GROWTH_LARGE_N, &g.large.1)] {
        let expected =
            UnnamedTally { units: n / 8, directives: n / 32, tu_local: n / 16, max_per_opening: 1 };
        assert_eq!(*tally, expected, "unnamed units recorded at {n} openings");
    }
    g.assert_within_limit(GROWTH_LIMIT);
}

/// WP-239 (re-check c of WP-229, N-3): the extract does not grow quadratically in the
/// units of one opening, from 1,600 to 25,600 WP-232 unnamed units in one `namespace
/// legacy { … }` ([`growth_members_source`]); the same two layers and limit as
/// [`fold_mf2_openings_linear_growth_1600_vs_25600`], whose floor applies here too.
///
/// Every unit here goes through WP-232's per-unit work in `relocate/members.rs`
/// (`anon_union_object_keys`, `unnamed_content_key`, `add_unnamed`, `unnamed_list`,
/// `unnamed_scopes_check`), and `build_anon_union_objects` indexes `n / 2 + n / 8`
/// anonymous-union objects. A per-opening quadratic (a `Vec::contains` dedup in
/// `add_unnamed` or `unnamed_list`) or one over the anonymous-union objects (a dedup
/// scanning every object indexed so far) is the dominant cost of the large call here,
/// while in the openings fixture it would stay under the floor.
///
/// `pp_barrier_checks` is checked against [`members_pp_limit`], not [`GROWTH_LIMIT`]:
/// with no macros, the counter is mostly Pass 3b's `innermost_opening`, a binary search
/// per declaration over the file's openings (here the `n / 8` unnamed namespaces), so it
/// is close to pure N log N (about 21.9×), the shape N-1 says the 20.8× limit does not
/// admit. Every other counter and the on-CPU time keep the 20.8× limit.
///
/// The floors (WP-239 review, MF-1 and MF-2):
/// - pp floor: [`members_pp_limit`] is about 25.5×, 5% over the binary search's own
///   growth and about 16% over clean code's 21.9×. Extra counted steps at 25,600 units
///   fail once they lift the ratio past it (the review's `P2`, a sibling walk in
///   `innermost_opening` on 1 call in 512, reaches 25.76× and fails); fewer pass.
/// - CPU floor: at 25,600 units, a quadratic in the tens of millions of compares passes.
///   The review's `S1`, a `keyless_ents` scan before each `static_assert` and
///   using-directive (about 46M tuple compares, +5–8% CPU), measured 18.40× and 18.75×.
#[test]
fn fold_wp239_opening_members_linear_growth_1600_vs_25600() {
    let g = measure_extract_growth("wp239_members", growth_members_source);
    // Units directly in the opening: `n / 2` static unions (TU-local), `n / 4`
    // `static_assert`s and `n / 8` using-directives; the `n / 8` unions in unnamed
    // namespaces are units of those nested openings (TU-local).
    for (n, tally) in [(GROWTH_SMALL_N, &g.small.1), (GROWTH_LARGE_N, &g.large.1)] {
        let expected = UnnamedTally {
            units: n,
            directives: n / 8,
            tu_local: n / 2 + n / 8,
            max_per_opening: n / 2 + n / 4 + n / 8,
        };
        assert_eq!(*tally, expected, "unnamed units recorded at {n} units");
    }
    g.assert_within_limit(members_pp_limit());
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
            (
                "a.cpp",
                "namespace legacy {\n#include \"mid.h\"\nstruct Mine {};\n}\nvoid use() { legacy::a::sfn(); }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out_v1a = fx_v1a.fold_default();
    let fp_v1a = out_v1a.file_parts.get(&fx_v1a.path("a.cpp")).unwrap();
    assert_eq!(fp_v1a.blocks[0].disposition, BlockDisposition::Mixed);
    assert_run_texts(&fx_v1a, "a.cpp", &fp_v1a.blocks[0], &["#include \"mid.h\""]);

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
    assert_run_texts(&fx_v1b, "a.cpp", &fp_v1b.blocks[0], &["#include \"mid.h\""]);

    // V1c: an include envelope stays between two separate member runs.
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
                 }\nvoid use() { legacy::s1(); legacy::s2(); }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out_v1c = fx_v1c.fold_default();
    let fp_v1c = out_v1c.file_parts.get(&fx_v1c.path("a.cpp")).unwrap();
    assert_eq!(fp_v1c.blocks[0].disposition, BlockDisposition::Mixed);
    assert_run_texts(
        &fx_v1c,
        "a.cpp",
        &fp_v1c.blocks[0],
        &["void s1();", "#include \"dep/list.def\"", "void s2();"],
    );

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
                 }\nvoid use() { legacy::sfn(); }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let out_v1d = fx_v1d.fold_default();
    let fp_v1d = out_v1d.file_parts.get(&fx_v1d.path("a.cpp")).unwrap();
    assert_eq!(fp_v1d.blocks[0].disposition, BlockDisposition::Mixed);
    assert_run_texts(&fx_v1d, "a.cpp", &fp_v1d.blocks[0], &["#include \"inner.h\""]);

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
    assert_run_texts(&fx_v1e, "a.cpp", &fp_v1e.blocks[0], &["#include \"inner.h\""]);

    // V1f: two observers seeing stayer in config A and mover in config B of the same `#include`
    // -> `refuse(include_split)` pinning the mover!
    let fx_v1f = Fixture::build(
        "adv_v1f_two_obs_split_include",
        &[
            ("cond.inc", "#ifdef CFG_STAY\nvoid inc_s();\n#else\nstruct IncM {};\n#endif\n"),
            ("h.h", "namespace legacy {\n#include \"cond.inc\"\n}\n"),
            ("o1.cpp", "#define CFG_STAY\n#include \"h.h\"\nvoid use() { legacy::inc_s(); }\n"),
            ("o2.cpp", "#include \"h.h\"\n"),
        ],
        &[("o1.cpp", &[]), ("o2.cpp", &[])],
    );
    let out_v1f = fx_v1f.fold_default();
    let k_inc_m = fx_v1f.key_named("legacy::IncM");
    let fp_v1f = out_v1f.file_parts.get(&fx_v1f.path("h.h")).unwrap();
    assert_eq!(fp_v1f.blocks[0].disposition, BlockDisposition::Mixed);
    let rf = beside_hf(&fp_v1f.blocks[0], &[k_inc_m]);
    assert_eq!(rf.len(), 1);
    assert_eq!(rf[0].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(rf[0].pins, vec![k_inc_m]);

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
    assert_run_texts(&fx_v1g, "a.cpp", &fp_v1g.blocks[0], &[]);
    assert_run_texts(&fx_v1g, "a.cpp", &fp_v1g.blocks[1], &["#include \"dep/list.def\""]);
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
             }\nvoid use() { legacy::a::b::sfn(); }\n",
        )],
        &[("a.cpp", &[])],
    );
    let out_v2a = fx_v2a.fold_default();
    let fp_v2a = out_v2a.file_parts.get(&fx_v2a.path("a.cpp")).unwrap();
    assert_eq!(fp_v2a.blocks.len(), 1);
    assert_eq!(fp_v2a.blocks[0].disposition, BlockDisposition::Mixed);
    assert_run_texts(&fx_v2a, "a.cpp", &fp_v2a.blocks[0], &["DECL_AB(sfn)"]);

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
             }\nvoid use() { legacy::a::b::sfn(); }\n",
        )],
        &[("a.cpp", &[])],
    );
    let out_v2b = fx_v2b.fold_default();
    let fp_v2b = out_v2b.file_parts.get(&fx_v2b.path("a.cpp")).unwrap();
    assert_eq!(fp_v2b.blocks.len(), 2);
    assert_eq!(fp_v2b.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_v2b.blocks[1].disposition, BlockDisposition::Mixed);
    assert_run_texts(&fx_v2b, "a.cpp", &fp_v2b.blocks[0], &[]);
    assert_run_texts(&fx_v2b, "a.cpp", &fp_v2b.blocks[1], &["DECL_IN_B(sfn)"]);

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
    assert_run_texts(&fx_v2c, "a.cpp", &fp_v2c.blocks[0], &["DEF_U"]);

    // V2d: direct mixed macro expansion (no nested namespace) -> `refuse(macro_body)`.
    let fx_v2d = Fixture::build(
        "adv_v2d_direct_mixed_macro",
        &[(
            "a.cpp",
            "#define DEFINE_BOTH(s, m) void s(); struct m {};\n\
             namespace legacy {\n\
             DEFINE_BOTH(sfn, Mover)\n\
             }\nvoid use() { legacy::sfn(); }\n",
        )],
        &[("a.cpp", &[])],
    );
    let out_v2d = fx_v2d.fold_default();
    let k_mv = fx_v2d.key_named("legacy::Mover");
    let fp_v2d = out_v2d.file_parts.get(&fx_v2d.path("a.cpp")).unwrap();
    assert_eq!(fp_v2d.blocks[0].disposition, BlockDisposition::Mixed);
    assert!(fp_v2d.blocks[0].runs.is_empty());
    let rf = beside_hf(&fp_v2d.blocks[0], &[k_mv]);
    assert_eq!(rf.len(), 1);
    assert_eq!(rf[0].kind, BlockRefusalKind::MacroBody);
    assert_eq!(rf[0].pins, vec![k_mv]);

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
    assert_run_texts(&fx_v2e, "a.cpp", &fp_v2e.blocks[0], &["DEP_NS"]);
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
    let mut opts_v3d = fx_v3d.opts();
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
    let mut opts_v4a = fx_v4a.opts();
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
    let mut opts_v4b = fx_v4b.opts();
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

    // V4f (reversed per WA4 / `09` §4 S7 "iff"): explicit specialisation with declared-only
    // member used stays by S2 AND pulls its primary template `EP` (plus sibling specialisations)
    // into the stay set via S7.
    let fx_v4f = Fixture::build(
        "adv_v4f_expl_spec_own_s2",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 template <class T> struct EP { void ok() {} };\n\
                 template <> struct EP<int> { void missing(); };\n\
                 template <> struct EP<long> { void ok() {} };\n\
                 struct Mine {};\n\
                 }\n",
            ),
            ("c.cpp", "#include \"h.h\"\nvoid use(legacy::EP<int> &e) { e.missing(); }\n"),
        ],
        &[("c.cpp", &[])],
    );
    let out_v4f = fx_v4f.fold_default();
    let k_ep = fx_v4f.key_named("legacy::EP");
    let k_ep_int = fx_v4f.key_named("legacy::EP<int>");
    let k_ep_long = fx_v4f.key_named("legacy::EP<long>");
    let k_mine = fx_v4f.key_named("legacy::Mine");
    // FR4 note: no circular S7 reason on the specialisation that pulled its primary in.
    assert_eq!(out_v4f.stay_set.get(&k_ep_int), Some(&[StayReason::S2DeclaredOnly][..]));
    assert_eq!(
        out_v4f.stay_set.get(&k_ep),
        Some(&[StayReason::S7Primary][..]),
        "V4f (WA4): explicit spec EP<int> S2 MUST pin primary template EP (09 §4 S7 iff)"
    );
    assert_eq!(
        out_v4f.stay_set.get(&k_ep_long),
        Some(&[StayReason::S7Primary][..]),
        "V4f (WA4): sibling explicit spec EP<long> MUST follow primary EP"
    );
    assert!(!out_v4f.stay_set.contains(&k_mine));
}

/// Adversarial SF2' & ordering variants (V5a–V5c): real C++ zero-error per-observer
/// `incomplete` in both observer orders, multiple errored observers in both orders,
/// and policy/observer order independence.
#[test]
fn fold_adversarial_sf2_and_order_variants() {
    // V5a: a `CXXDependentScopeMemberExpr` with a non-identifier conversion-function name
    // (`t.operator int()`) in an uninstantiated pattern, in BOTH observer orders
    // `[a.cpp, b.cpp]` and `[b.cpp, a.cpp]`. It made `b.cpp`'s use record incomplete
    // and pinned `Ov` until WP-295 (D-B): a dependent access in a pattern is no use (its
    // instantiations are scanned), so nothing is pinned. Per-observer incompleteness
    // (SF2') is covered on synthetic facts in `slip_reduce`'s fold tests.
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
        None,
        "V5a: a dependent conversion in an uninstantiated pattern does not pin Ov (WP-295)"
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
    let err_za = fx_za.fold_with(&mut fx_za.opts()).unwrap_err();
    let err_az = fx_az.fold_with(&mut fx_az.opts()).unwrap_err();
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
    let mut opts1 = fx_c1.opts();
    opts1.policy = Policy::parse("stay legacy::A\nstay legacy::sub::*\n").unwrap();
    let out1 = fx_c1.fold_with(&mut opts1).unwrap();
    let mut opts2 = fx_c1.opts();
    opts2.policy = Policy::parse("stay legacy::sub::*\nstay legacy::A\n").unwrap();
    let out2 = fx_c1.fold_with(&mut opts2).unwrap();
    assert_eq!(out1.root_digest, out2.root_digest, "V5c: policy order must not change root_digest");
}

// ---------------------------------------------------------------------------
// Fix Round 3 adversarial variant sweep (WA1–WA5, MF-A, MF-B, SF-A)

/// WA1 / WA3 / WA4: every explicit-instantiation form (class, member function,
/// static data member, member class, member function template, free function
/// template, variable template; both `template` def and `extern template` decl;
/// inside `#include`, via macro expansion, inside nested/inline/unnamed
/// namespaces, and before/after primary definition).
#[test]
#[allow(clippy::too_many_lines, reason = "covers every explicit-instantiation form for WA1")]
fn fold_fr3_wa1_all_explicit_instantiation_forms() {
    // 1. Dependency templates explicitly instantiated in owned code across ALL 7 forms
    //    (class, member fn, static data member, member class, member fn template,
    //    free fn template, variable template) — both def and `extern template` decl.
    let fx_dep = Fixture::build(
        "fr3_wa1_all_forms_dep",
        &[
            (
                "dep/dep.h",
                "namespace legacy {\n\
                 template <class T> struct S {\n\
                   void m() {}\n\
                   static int sm;\n\
                   struct Inner { int x = 0; };\n\
                   template <class U> void mf(U) {}\n\
                 };\n\
                 template <class T> int S<T>::sm = 0;\n\
                 template <class T> void fn(T) {}\n\
                 template <class T> T vv = T();\n\
                 }\n",
            ),
            (
                "c.cpp",
                "#include \"dep.h\"\n\
                 namespace legacy {\n\
                 template struct S<int>;\n\
                 extern template struct S<char>;\n\
                 template void S<long>::m();\n\
                 extern template void S<short>::m();\n\
                 template int S<long>::sm;\n\
                 extern template int S<short>::sm;\n\
                 template struct S<long>::Inner;\n\
                 template void S<long>::mf<double>(double);\n\
                 template void fn<int>(int);\n\
                 extern template void fn<long>(long);\n\
                 template int vv<int>;\n\
                 extern template long vv<long>;\n\
                 struct Mine {};\n\
                 }\n",
            ),
        ],
        &[("c.cpp", &[])],
    );
    let out_dep = fx_dep.fold_default();
    let k_s = fx_dep.key_named("legacy::S");
    let k_fn = fx_dep.key_named("legacy::fn");
    let k_vv = fx_dep.key_named("legacy::vv");
    let fp_dep = out_dep.file_parts.get(&fx_dep.path("c.cpp")).unwrap();
    assert_eq!(fp_dep.blocks.len(), 1);
    assert_eq!(fp_dep.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(
        fp_dep.blocks[0].runs.len(),
        1,
        "all 12 adjacent S1 explicit instantiations must merge into 1 stayer run before Mine"
    );
    let src_dep = fx_dep.files_map.get(&fx_dep.path("c.cpp")).unwrap();
    let r = &fp_dep.blocks[0].runs[0];
    let slice = std::str::from_utf8(&src_dep[r.lo as usize..r.hi as usize]).unwrap();
    for expected in [
        "template struct S<int>;",
        "extern template struct S<char>;",
        "template void S<long>::m();",
        "extern template void S<short>::m();",
        "template int S<long>::sm;",
        "extern template int S<short>::sm;",
        "template struct S<long>::Inner;",
        "template void S<long>::mf<double>(double);",
        "template void fn<int>(int);",
        "extern template void fn<long>(long);",
        "template int vv<int>;",
        "extern template long vv<long>;",
    ] {
        assert!(slice.contains(expected), "missing `{expected}` in wrapped run:\n{slice}");
    }
    assert!(r.keys.contains(&k_s));
    assert!(r.keys.contains(&k_fn));
    assert!(r.keys.contains(&k_vv));

    // 2. Explicit instantiations inside `#include` at member level, via macro expansion,
    //    and inside nested / inline namespaces (all S1, beside movers).
    let fx_ctx = Fixture::build(
        "fr3_wa1_inc_macro_nested",
        &[
            (
                "dep/dep.h",
                "namespace legacy {\n\
                 template <class T> struct S { void m() {} static int sm; };\n\
                 template <class T> int S<T>::sm = 0;\n\
                 template <class T> T vv = T();\n\
                 namespace sub {\n\
                   inline namespace v1 {\n\
                     template <class T> void f(T) {}\n\
                   }\n\
                 }\n\
                 }\n",
            ),
            ("inst.inc", "template void S<long>::m();\ntemplate int vv<int>;\n"),
            (
                "c.cpp",
                "#include \"dep.h\"\n\
                 #define INST_SM template int S<long>::sm;\n\
                 #define INST_IN_SUB namespace sub { inline namespace v1 { template void f<int>(int); } }\n\
                 namespace legacy {\n\
                 #include \"inst.inc\"\n\
                 struct M1 {};\n\
                 INST_SM\n\
                 struct M2 {};\n\
                 INST_IN_SUB\n\
                 struct M3 {};\n\
                 namespace sub {\n\
                   inline namespace v1 {\n\
                     template void f<long>(long);\n\
                     struct M4 {};\n\
                   }\n\
                 }\n\
                 }\n",
            ),
        ],
        &[("c.cpp", &[])],
    );
    let out_ctx = fx_ctx.fold_default();
    let fp_ctx = out_ctx.file_parts.get(&fx_ctx.path("c.cpp")).unwrap();
    assert_eq!(fp_ctx.blocks[0].disposition, BlockDisposition::Mixed);
    assert_run_texts(
        &fx_ctx,
        "c.cpp",
        &fp_ctx.blocks[0],
        &["#include \"inst.inc\"", "INST_SM", "INST_IN_SUB"],
    );
    let inner_v1 = fp_ctx.blocks.last().unwrap();
    assert_eq!(inner_v1.disposition, BlockDisposition::Mixed);
    assert_run_texts(&fx_ctx, "c.cpp", inner_v1, &["template void f<long>(long);"]);

    // 3. Explicit instantiation of owned template: `extern template` BEFORE primary definition
    //    (policy keeps primary -> both decl, extern template, and definition stay and wrap).
    let fx_ord = Fixture::build(
        "fr3_wa1_order_before_def",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 template <class T> void ft(T);\n\
                 extern template void ft<int>(int);\n\
                 struct Mine {};\n\
                 template <class T> void ft(T) {}\n\
                 }\n",
            ),
            ("c.cpp", "#include \"h.h\"\nvoid u() { legacy::ft(1); }\n"),
        ],
        &[("c.cpp", &[])],
    );
    let mut opts = fx_ord.opts();
    opts.policy = Policy::parse("stay legacy::ft\n").unwrap();
    let out_ord = fx_ord.fold_with(&mut opts).unwrap();
    let fp_ord = out_ord.file_parts.get(&fx_ord.path("h.h")).unwrap();
    assert_eq!(fp_ord.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_ord.blocks[0].runs.len(), 2, "decl+extern template before Mine, def after Mine");
    let src_ord = fx_ord.files_map.get(&fx_ord.path("h.h")).unwrap();
    let r0 = &fp_ord.blocks[0].runs[0];
    assert!(
        std::str::from_utf8(&src_ord[r0.lo as usize..r0.hi as usize])
            .unwrap()
            .contains("extern template void ft<int>(int);")
    );
}

/// WA3 & WA4: every template kind (class, function, variable, alias):
/// - Function template declared-only used via `extern template` or implicit inst -> pins primary.
/// - Variable template declared-only (`extern T vt`) used -> pins primary.
/// - S7 bidirectional "iff" propagation for class, function, and variable templates across
///   explicit spec, partial spec, deduction guide, and separate files.
/// - Alias template moves when underlying template is pinned, and stays when pinned itself.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers WA3/WA4 across class, function, variable, alias templates"
)]
fn fold_fr3_wa3_wa4_all_template_kinds_and_s7_iff() {
    // 1. WA3: declared-only function template (`extern template`) + declared-only variable template.
    let fx_fv = Fixture::build(
        "fr3_wa3_fn_var_templates",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 template <class T> void ft(T);\n\
                 extern template void ft<int>(int);\n\
                 template <class T> extern T vt;\n\
                 struct Mine {};\n\
                 }\n",
            ),
            ("m.cpp", "#include \"h.h\"\nint use() { legacy::ft(1); return legacy::vt<int>; }\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_fv = fx_fv.fold_default();
    let k_ft = fx_fv.key_named("legacy::ft");
    let k_vt = fx_fv.key_named("legacy::vt");
    let k_mine = fx_fv.key_named("legacy::Mine");
    assert_eq!(out_fv.stay_set.get(&k_ft), Some(&[StayReason::S2DeclaredOnly][..]));
    assert_eq!(out_fv.stay_set.get(&k_vt), Some(&[StayReason::S2DeclaredOnly][..]));
    assert!(!out_fv.stay_set.contains(&k_mine));
    let fp_fv = out_fv.file_parts.get(&fx_fv.path("h.h")).unwrap();
    assert_eq!(fp_fv.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_fv.blocks[0].runs.len(), 1);
    assert_eq!(fp_fv.blocks[0].runs[0].keys, {
        let mut ks = vec![k_ft, k_vt];
        ks.sort();
        ks
    });

    // 2. WA4: class template S7 iff across separate files, partial spec, and deduction guide.
    let fx_cls = Fixture::build(
        "fr3_wa4_class_iff_separate",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 template <class T> struct EP { EP(T) {} };\n\
                 template <class T> EP(T) -> EP<T>;\n\
                 template <class T> struct EP<T *> {};\n\
                 struct Mine {};\n\
                 }\n",
            ),
            (
                "s.h",
                "#include \"h.h\"\n\
                 namespace legacy {\n\
                 template <> struct EP<int> { void missing(); };\n\
                 }\n",
            ),
            ("m.cpp", "#include \"s.h\"\nvoid use(legacy::EP<int> &e) { e.missing(); }\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_cls = fx_cls.fold_default();
    let k_ep = fx_cls.key_named("legacy::EP");
    let k_ep_int = fx_cls.key_named("legacy::EP<int>");
    let k_ep_ptr = fx_cls.key_named("legacy::EP<type-parameter-0-0 *>");
    assert!(out_cls.stay_set.contains(&k_ep_int));
    assert_eq!(out_cls.stay_set.get(&k_ep), Some(&[StayReason::S7Primary][..]));
    assert_eq!(out_cls.stay_set.get(&k_ep_ptr), Some(&[StayReason::S7Primary][..]));
    // Deduction guide also stays via S7; Mine moves!
    let fp_cls_h = out_cls.file_parts.get(&fx_cls.path("h.h")).unwrap();
    assert_eq!(fp_cls_h.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_cls_h.blocks[0].runs.len(), 1);
    assert_eq!(fp_cls_h.blocks[0].runs[0].keys.len(), 3, "EP, guide, and EP<T*> must all wrap");

    // 3. WA4: function template explicit specialisation S2 pins primary `fs`.
    let fx_fn = Fixture::build(
        "fr3_wa4_fn_spec_iff",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 template <class T> void fs(T) {}\n\
                 template <> void fs<int>(int);\n\
                 struct Mine {};\n\
                 }\n",
            ),
            ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::fs(1); }\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_fn = fx_fn.fold_default();
    let k_fs = fx_fn.key_named("legacy::fs");
    let k_fs_int = fx_fn.key_named("legacy::fs<int>");
    assert!(out_fn.stay_set.contains(&k_fs_int));
    assert_eq!(out_fn.stay_set.get(&k_fs), Some(&[StayReason::S7Primary][..]));
    assert!(!out_fn.stay_set.contains(&fx_fn.key_named("legacy::Mine")));

    // 4. WA4: variable template explicit spec & partial spec S2 pin primary `vs` and sibling.
    let fx_var = Fixture::build(
        "fr3_wa4_var_spec_iff",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 template <class T> T vs = T();\n\
                 template <> extern int vs<int>;\n\
                 template <class T> T *vs<T *> = nullptr;\n\
                 struct Mine {};\n\
                 }\n",
            ),
            ("m.cpp", "#include \"h.h\"\nint use() { return legacy::vs<int>; }\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_var = fx_var.fold_default();
    let k_vs = fx_var.key_named("legacy::vs");
    let k_vs_int = fx_var.key_named("legacy::vs<int>");
    let k_vs_ptr = fx_var.key_named("legacy::vs<type-parameter-0-0 *>");
    assert!(out_var.stay_set.contains(&k_vs_int));
    assert_eq!(out_var.stay_set.get(&k_vs), Some(&[StayReason::S7Primary][..]));
    assert_eq!(out_var.stay_set.get(&k_vs_ptr), Some(&[StayReason::S7Primary][..]));

    // 5. Alias template: using `AT<int>::m()` pins `TT` while `AT` moves; pinning `AT` keeps `AT`.
    let fx_alias = Fixture::build(
        "fr3_wa4_alias_tmpl",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 template <class T> struct TT { void m(); };\n\
                 template <class T> using AT = TT<T>;\n\
                 struct Mine {};\n\
                 }\n",
            ),
            ("m.cpp", "#include \"h.h\"\nvoid use(legacy::AT<int> &a) { a.m(); }\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_alias = fx_alias.fold_default();
    let k_tt = fx_alias.key_named("legacy::TT");
    let k_at = fx_alias.key_named("legacy::AT");
    assert_eq!(out_alias.stay_set.get(&k_tt), Some(&[StayReason::S2DeclaredOnly][..]));
    assert!(!out_alias.stay_set.contains(&k_at), "alias template AT itself moves unless pinned");
    let mut opts_at = fx_alias.opts();
    opts_at.policy = Policy::parse("stay legacy::AT\n").unwrap();
    let out_at_stay = fx_alias.fold_with(&mut opts_at).unwrap();
    assert_eq!(out_at_stay.stay_set.get(&k_at), Some(&[StayReason::S3Policy][..]));
}

/// WA5: hidden friend declared-only AND defined across every shape:
/// plain class (used/unused/defined/redeclared-at-ns), nested class, class template
/// instantiation, inside `#include`, via macro, in inline namespace, and in unnamed namespace.
#[test]
#[allow(clippy::too_many_lines, reason = "covers WA5 hidden friend variants across all C++ scopes")]
fn fold_fr3_wa5_hidden_friends_all_shapes() {
    let fx = Fixture::build(
        "fr3_wa5_hidden_friends",
        &[
            ("inc_hf.h", "struct IncClass { friend void hf_inc(IncClass &); };\n"),
            (
                "h.h",
                "#define DECL_HF(C, F) struct C { friend void F(C &); };\n\
                 namespace legacy {\n\
                 struct UsedHF { friend void hf_used(UsedHF &); };\n\
                 struct UnusedHF { friend void hf_unused(UnusedHF &); };\n\
                 struct DefinedHF { friend void hf_def(DefinedHF &) {} };\n\
                 struct NsRedecl { friend void hf_ns(NsRedecl &); };\n\
                 void hf_ns(NsRedecl &);\n\
                 struct Outer { struct Inner { friend void hf_inner(Inner &); }; };\n\
                 template <class T> struct Box { friend void hf_box(Box &); };\n\
                 #include \"inc_hf.h\"\n\
                 DECL_HF(MacClass, hf_mac)\n\
                 inline namespace v1 {\n\
                   struct InlineHF { friend void hf_inl(InlineHF &); };\n\
                 }\n\
                 namespace {\n\
                   struct AnonHF { friend void hf_anon(AnonHF &); };\n\
                 }\n\
                 struct Mover {};\n\
                 }\n",
            ),
            (
                "m.cpp",
                "#include \"h.h\"\n\
                 void call_all(\n\
                   legacy::UsedHF &u,\n\
                   legacy::DefinedHF &df,\n\
                   legacy::NsRedecl &nr,\n\
                   legacy::Outer::Inner &inn,\n\
                   legacy::Box<int> &bx,\n\
                   legacy::IncClass &ic,\n\
                   legacy::MacClass &mc,\n\
                   legacy::v1::InlineHF &ih\n\
                 ) {\n\
                   hf_used(u);\n\
                   hf_def(df);\n\
                   hf_ns(nr);\n\
                   hf_inner(inn);\n\
                   hf_box(bx);\n\
                   hf_inc(ic);\n\
                   hf_mac(mc);\n\
                   hf_inl(ih);\n\
                 }\n",
            ),
        ],
        &[("m.cpp", &[])],
    );
    let out = fx.fold_default();
    // Every used declared-only hidden friend pins its lexical class's namespace-scope unit!
    for must_stay in [
        "legacy::UsedHF",
        "legacy::Outer",
        "legacy::Box",
        "legacy::IncClass",
        "legacy::MacClass",
        "legacy::InlineHF",
        "legacy::hf_ns", // declared at namespace scope -> hf_ns stays as its own unit
    ] {
        let k = fx.key_named(must_stay);
        assert_eq!(
            out.stay_set.get(&k),
            Some(&[StayReason::S2DeclaredOnly][..]),
            "expected {must_stay} to stay via S2DeclaredOnly"
        );
    }
    // FR4 WB4 (`09` §7 U4 as amended) + WP-234 (S4Adl): `hf_ns` is first declared as an
    // unqualified friend of `NsRedecl` (S7Primary) and called by ADL on `NsRedecl` (S4Adl).
    let k = fx.key_named("legacy::NsRedecl");
    assert_eq!(
        out.stay_set.get(&k),
        Some(&[StayReason::S4Adl, StayReason::S7Primary][..]),
        "NsRedecl held by S4Adl and tied to hf_ns"
    );
    // Unused, defined, internal-linkage anon class, and Mover MUST move!
    for must_move in ["legacy::UnusedHF", "legacy::DefinedHF", "legacy::Mover"] {
        let k = fx.key_named(must_move);
        assert!(!out.stay_set.contains(&k), "expected {must_move} to move");
    }
    let (_, k_anon) = fx.local_key_in("legacy::(anonymous namespace)::AnonHF", "h.h");
    assert!(!out.stay_set.contains(&k_anon), "internal-linkage hidden friend must not pin AnonHF");
}

struct NoFileShards<'a>(&'a BuiltShards);

impl Shards for NoFileShards<'_> {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        self.0.open(index)
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.0.observer(index)
    }
}

/// WA2, MF-A, MF-B & SF-A multi-observer shapes:
/// - WA2: owned header with root opening included at member level in TU1 and file scope in TU2
///   (both observer orders): `AllMovers`/`Mixed` -> `include_split` pinning movers across views +
///   Round 2 convergence; `AllStayers` -> allowed; member-level in both TUs with `-D` -> `include_split`.
/// - MF-B: read-only `dep/dep.h` `static void helper()` vs owned `b.cpp` `static void helper()`,
///   two owned `.cpp` files with `static void helper()` (one S6-pinned, one moving), and owned
///   header `h.h` with `static` included by 2 TUs deduped to 1 blob.
/// - MF-A: nested `BEGIN_A`/`#include`/`END_A` macro opening refuses on root with non-empty pins.
/// - SF-A: error in `#include`d `dep/bad.h` reports main input (`z.cpp` / `a.cpp`), never `dep/bad.h`,
///   in both shard orders and even when `Shards::observer_file` returns `None`.
#[test]
#[allow(clippy::too_many_lines, reason = "covers WA2, MF-A, MF-B and SF-A multi-observer shapes")]
fn fold_fr3_wa2_mfb_sfa_multi_observer_shapes() {
    // 1. WA2: owned header `x.h` with root opening included at member level in m.cpp and
    //    file scope in n.cpp -> AllMovers refuses `include_split` pinning BOTH views' movers,
    //    in BOTH observer orders; Round 2 pinning converges cleanly!
    let wa2_files: &[(&str, &str)] = &[
        ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
        ("h.h", "namespace legacy {\n#include \"x.h\"\nstruct Mine { legacy::Y y; };\n}\n"),
        ("m.cpp", "#include \"h.h\"\n"),
        ("n.cpp", "#include \"x.h\"\nnamespace legacy { struct Z { Y y; }; }\n"),
    ];
    for obs in [
        &[("m.cpp", &[][..]), ("n.cpp", &[][..])][..],
        &[("n.cpp", &[][..]), ("m.cpp", &[][..])][..],
    ] {
        let fx = Fixture::build("fr3_wa2_two_obs_movers", wa2_files, obs);
        let out = fx.fold_default();
        let k_y_file = fx.key_named("legacy::Y");
        let k_y_nested = fx.key_named("legacy::legacy::Y");
        let fp_x = out.file_parts.get(&fx.path("x.h")).unwrap();
        assert_eq!(fp_x.blocks[0].disposition, BlockDisposition::AllMovers);
        assert_eq!(fp_x.blocks[0].refusals.len(), 1);
        assert_eq!(fp_x.blocks[0].refusals[0].kind, BlockRefusalKind::IncludeSplit);
        let mut expected_pins = vec![k_y_file, k_y_nested];
        expected_pins.sort();
        assert_eq!(fp_x.blocks[0].refusals[0].pins, expected_pins);

        // Round 2: pin both views' movers -> `x.h` becomes AllStayers with ZERO refusals!
        let mut opts2 = fx.opts();
        opts2.pins = expected_pins;
        let out2 = fx.fold_with(&mut opts2).unwrap();
        let fp_x2 = out2.file_parts.get(&fx.path("x.h")).unwrap();
        assert_eq!(fp_x2.blocks[0].disposition, BlockDisposition::AllStayers);
        assert!(fp_x2.blocks[0].refusals.is_empty());
    }

    // 2. WA2: same two-observer shape with AllStayers in `x.h` -> NO refusal!
    let fx_wa2_stay = Fixture::build(
        "fr3_wa2_two_obs_stayers",
        &[
            ("x.h", "namespace legacy {\nvoid sfn();\n}\n"),
            ("h.h", "namespace legacy {\n#include \"x.h\"\nstruct Mine {};\n}\n"),
            ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::legacy::sfn(); }\n"),
            ("n.cpp", "#include \"x.h\"\nvoid use2() { legacy::sfn(); }\n"),
        ],
        &[("m.cpp", &[]), ("n.cpp", &[])],
    );
    let out_wa2_stay = fx_wa2_stay.fold_default();
    let fp_xs = out_wa2_stay.file_parts.get(&fx_wa2_stay.path("x.h")).unwrap();
    assert_eq!(fp_xs.blocks[0].disposition, BlockDisposition::AllStayers);
    assert!(fp_xs.blocks[0].refusals.is_empty());

    // 3. WA2: owned header included at member level in BOTH TUs, AllStayers in TU1 and
    //    AllMovers in TU2 (via `-D`) -> Mixed with `in_included_root == true` refuses `include_split`.
    let fx_wa2_mm = Fixture::build(
        "fr3_wa2_member_both_tus",
        &[
            ("x.h", "namespace sub {\n#ifdef STAY\nvoid sfn();\n#else\nstruct Mv {};\n#endif\n}\n"),
            ("h.h", "namespace legacy {\n#include \"x.h\"\nstruct Mine {};\n}\n"),
            (
                "m.cpp",
                "#include \"h.h\"\n#ifdef STAY\nvoid use() { legacy::sub::sfn(); }\n#endif\n",
            ),
        ],
        &[("m.cpp", &["-DSTAY"]), ("m.cpp", &[])],
    );
    let out_wa2_mm = fx_wa2_mm.fold_default();
    let k_mv = fx_wa2_mm.key_named("legacy::sub::Mv");
    let fp_xmm = out_wa2_mm.file_parts.get(&fx_wa2_mm.path("x.h")).unwrap();
    assert_eq!(fp_xmm.blocks[0].disposition, BlockDisposition::Mixed);
    let rf = beside_hf(&fp_xmm.blocks[0], &[k_mv]);
    assert_eq!(rf.len(), 1);
    assert_eq!(rf[0].kind, BlockRefusalKind::IncludeSplit);
    assert_eq!(rf[0].pins, vec![k_mv]);

    // 4. MF-B: read-only `dep/dep.h` static helper NEVER pins owned `b.cpp` static helper.
    let fx_mfb_dep = Fixture::build(
        "fr3_mfb_dep_vs_owned",
        &[
            ("dep/dep.h", "namespace legacy {\nstatic void helper() {}\n}\n"),
            ("a.cpp", "#include \"dep.h\"\nvoid ua() { legacy::helper(); }\n"),
            (
                "b.cpp",
                "namespace legacy {\nstatic void helper() {}\nstruct Mine { void g() { helper(); } };\n}\n",
            ),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let out_mfb_dep = fx_mfb_dep.fold_default();
    let (_, k_dep_h) = fx_mfb_dep.local_key_in("legacy::helper", "dep/dep.h");
    let (_, k_b_h) = fx_mfb_dep.local_key_in("legacy::helper", "b.cpp");
    assert_ne!(k_dep_h, k_b_h);
    assert_eq!(out_mfb_dep.stay_set.get(&k_dep_h), Some(&[StayReason::S1Dependency][..]));
    assert!(!out_mfb_dep.stay_set.contains(&k_b_h), "b.cpp's static helper MUST move");
    assert!(out_mfb_dep.stay_set.kept.is_empty());
    assert!(out_mfb_dep.stay_set.local_kept.is_empty());
    assert_eq!(
        out_mfb_dep.file_parts.get(&fx_mfb_dep.path("b.cpp")).unwrap().blocks[0].disposition,
        BlockDisposition::AllMovers
    );

    // 5. MF-B: two owned `.cpp` files with `static void helper()`, S6-pinning `a.cpp`'s helper
    //    keeps ONLY `a.cpp`'s helper (`local_kept`) while `b.cpp`'s helper moves!
    let fx_mfb_two = Fixture::build(
        "fr3_mfb_two_owned_tus",
        &[
            ("a.cpp", "namespace legacy {\nstatic int helper() { return 1; }\nstruct A {};\n}\n"),
            ("b.cpp", "namespace legacy {\nstatic int helper() { return 2; }\nstruct B {};\n}\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let (raw_a, scoped_a) = fx_mfb_two.local_key_in("legacy::helper", "a.cpp");
    let (_, scoped_b) = fx_mfb_two.local_key_in("legacy::helper", "b.cpp");
    assert_ne!(scoped_a, scoped_b);
    let mut opts_pin_a = fx_mfb_two.opts();
    opts_pin_a.pins = vec![scoped_a];
    let out_pin_a = fx_mfb_two.fold_with(&mut opts_pin_a).unwrap();
    assert!(out_pin_a.stay_set.contains(&scoped_a));
    assert!(!out_pin_a.stay_set.contains(&scoped_b));
    assert_eq!(
        out_pin_a.stay_set.local_kept,
        vec![LocalResident { key: raw_a, file: fx_mfb_two.path("a.cpp") }]
    );
    assert_eq!(
        out_pin_a.file_parts.get(&fx_mfb_two.path("a.cpp")).unwrap().blocks[0].disposition,
        BlockDisposition::Mixed
    );
    assert_eq!(
        out_pin_a.file_parts.get(&fx_mfb_two.path("b.cpp")).unwrap().blocks[0].disposition,
        BlockDisposition::AllMovers
    );

    // 6. MF-B: owned header with `static` included by 2 TUs dedups to 1 shared blob
    //    (each `.cpp` also emits its own blob: kind 25 `UncoveredFact` under WP-192 SF3 and
    //    kind 33 `ReadingFact` under WP-193 K2, so total is 3 distinct blobs across 4 blob
    //    refs: 1 shared `h.h` × 2 + `a.cpp` + `b.cpp`).
    let fx_mfb_hdr = Fixture::build(
        "fr3_mfb_hdr_dedup",
        &[
            ("h.h", "namespace legacy { static int counter = 0; struct Mine {}; }\n"),
            ("a.cpp", "#include \"h.h\"\n"),
            ("b.cpp", "#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let out_mfb_hdr = fx_mfb_hdr.fold_default();
    let h_path = fx_mfb_hdr.path("h.h");
    let h_ids: BTreeSet<_> = fx_mfb_hdr
        .extracted
        .iter()
        .filter_map(|ext| ext.blobs.iter().find(|(_, (b, _))| b.file == h_path).map(|(id, _)| *id))
        .collect();
    assert_eq!(h_ids.len(), 1, "shared header with static must dedup to 1 blob");
    assert_eq!(
        out_mfb_hdr.distinct_blobs, 3,
        "shared h.h dedups to 1 blob + 1 blob per owned .cpp (kinds 25 and 33)"
    );
    assert_eq!(out_mfb_hdr.total_blob_refs, 4);

    // 7. MF-A: nested `BEGIN_A` / `#include "inner.h"` / `END_A` macro opening refuses on root
    //    with non-empty pins `[Mine]`.
    let fx_mfa_inc = Fixture::build(
        "fr3_mfa_inc_in_macro_nested",
        &[
            ("inner.h", "void sfn();\n"),
            (
                "h.h",
                "#define BEGIN_A namespace a {\n\
                 #define END_A }\n\
                 namespace legacy {\n\
                 BEGIN_A\n\
                 #include \"inner.h\"\n\
                 END_A\n\
                 struct Mine {};\n\
                 }\n",
            ),
            ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
        ],
        &[("m.cpp", &[])],
    );
    let out_mfa_inc = fx_mfa_inc.fold_default();
    let k_mine_inc = fx_mfa_inc.key_named("legacy::Mine");
    let fp_mfa_inc = out_mfa_inc.file_parts.get(&fx_mfa_inc.path("h.h")).unwrap();
    // WP-252 H-F: `sfn` stays inside the refused macro span: `stay_not_honoured` beside.
    let rf = beside_hf(&fp_mfa_inc.blocks[0], &[k_mine_inc]);
    assert_eq!(rf.len(), 1);
    assert_eq!(rf[0].kind, BlockRefusalKind::MacroBody);
    assert_eq!(rf[0].pins, vec![k_mine_inc]);
    assert!(fp_mfa_inc.blocks[1].refusals.is_empty());

    // 8. SF-A: error inside `#include`d `dep/bad.h` reports shard's main input (`z.cpp` / `a.cpp`),
    //    NOT `dep/bad.h`, in BOTH shard orders AND even when `Shards::observer_file` returns `None`.
    let sfa_files: &[(&str, &str)] = &[
        ("dep/bad.h", "int bad = undeclared_in_dep;\n"),
        ("nc.h", "namespace legacy { struct Mine {}; }\n"),
        ("z.cpp", "#include \"bad.h\"\n#include \"nc.h\"\n"),
        ("a.cpp", "#include \"bad.h\"\n#include \"nc.h\"\n"),
    ];
    for obs in [
        &[("z.cpp", &[][..]), ("a.cpp", &[][..])][..],
        &[("a.cpp", &[][..]), ("z.cpp", &[][..])][..],
    ] {
        let fx_sfa = Fixture::build("fr3_sfa_err_in_hdr", sfa_files, obs);
        // Both via `BuiltShards` (with `observer_file`) and via `NoFileShards` (shard `inputs`).
        for err in [
            fx_sfa.fold_with(&mut fx_sfa.opts()).unwrap_err(),
            fold(
                &NoFileShards(&fx_sfa.shards),
                &fx_sfa.store.blobs,
                &fx_sfa.files_map,
                &mut fx_sfa.opts(),
            )
            .unwrap_err(),
        ] {
            match err {
                FoldError::ObserverErrors { observers } => {
                    assert_eq!(observers.len(), 2);
                    assert!(observers[0].file.ends_with("a.cpp"), "got {}", observers[0].file);
                    assert!(observers[1].file.ends_with("z.cpp"), "got {}", observers[1].file);
                    assert!(!observers[0].file.contains("bad.h"));
                    assert!(!observers[1].file.contains("bad.h"));
                }
                other => panic!("expected ObserverErrors, got {other:?}"),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// WP-224: end-to-end C++ repro and variants for ambiguous policy entries

/// WP-224 repro (`mk1`/`mk2` local `struct L` -> `legacy::use(TS<L>)`):
/// - label `stay` is refused with `PolicyAmbiguous` naming both units + 64-digit ids;
/// - `@<key>` pins one unit while the other moves, flips cleanly, or pins both;
/// - name target `stay legacy::use` binds the whole overload set with a note;
/// - unique label `stay legacy::use(int)` binds only that one;
/// - declared-only `moves` has the same ambiguity guard and `@<key>` disambiguation.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers repro stay, @key, name target, unique label, and moves"
)]
fn fold_wp224_repro_ambiguous_full_name_and_disambiguation() {
    let fx = Fixture::build(
        "wp224_repro_stay",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 inline auto mk1() { struct L {}; return L{}; }\n\
                 inline auto mk2() { struct L {}; return L{}; }\n\
                 template <class T> struct TS {};\n\
                 inline int use(TS<decltype(mk1())>) { return 1; }\n\
                 inline int use(TS<decltype(mk2())>) { return 2; }\n\
                 inline int use(int) { return 3; }\n\
                 }\n",
            ),
            (
                "a.cpp",
                "#include \"h.h\"\n\
                 int call() {\n\
                   return legacy::use(legacy::TS<decltype(legacy::mk1())>{})\n\
                        + legacy::use(legacy::TS<decltype(legacy::mk2())>{})\n\
                        + legacy::use(0);\n\
                 }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );

    let all_use = fx.keys_named("legacy::use");
    assert_eq!(all_use.len(), 3, "expected 3 legacy::use overloads, got {all_use:?}");
    let (k_int, _) = all_use
        .iter()
        .find(|(_, n)| n == "legacy::use(int)")
        .expect("unique overload legacy::use(int)")
        .clone();
    let colliding: Vec<(Digest, String)> =
        all_use.into_iter().filter(|(k, _)| *k != k_int).collect();
    assert_eq!(colliding.len(), 2, "expected 2 colliding overloads, got {colliding:?}");
    assert_eq!(colliding[0].1, colliding[1].1, "both overloads must print identically");
    let full_name = &colliding[0].1;
    let (k1, k2) = (colliding[0].0, colliding[1].0);
    assert_ne!(k1, k2);

    let run = |pol: &str| {
        let mut opts = fx.opts();
        opts.policy = Policy::parse(pol).unwrap();
        fx.fold_with(&mut opts)
    };

    // 1. Label `stay` on colliding name -> refused with exact message.
    let err = run(&format!("stay {full_name}\n")).unwrap_err();
    assert_eq!(
        err.to_string(),
        format!(
            "policy: stay {full_name} is ambiguous: matches 2 units:\n  {full_name} (@{k1})\n  {full_name} (@{k2})\ndisambiguate with `stay @<key>`"
        )
    );

    // 2. `@<key>` disambiguation: pin k1 only, pin k2 only, pin both (full and 16-digit prefix).
    let out1 = run(&format!("stay @{k1}\n")).unwrap();
    assert_eq!(out1.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    assert!(!out1.stay_set.contains(&k2));
    assert!(!out1.stay_set.contains(&k_int));

    let k2_short = &k2.to_string()[..16];
    let out2 = run(&format!("stay @{k2_short}\n")).unwrap();
    assert!(!out2.stay_set.contains(&k1));
    assert_eq!(out2.stay_set.get(&k2), Some(&[StayReason::S3Policy][..]));
    assert!(!out2.stay_set.contains(&k_int));

    let out_both = run(&format!("stay @{k1}\nstay @{k2}\n")).unwrap();
    assert_eq!(out_both.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out_both.stay_set.get(&k2), Some(&[StayReason::S3Policy][..]));
    assert!(!out_both.stay_set.contains(&k_int));

    // 3. Name target `stay legacy::use` binds the whole overload set with a note.
    let out_base = run("stay legacy::use\n").unwrap();
    assert_eq!(out_base.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out_base.stay_set.get(&k2), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out_base.stay_set.get(&k_int), Some(&[StayReason::S3Policy][..]));
    assert!(
        out_base.notes.iter().any(|n| n.starts_with("policy: stay legacy::use binds 3 units:")),
        "{:?}",
        out_base.notes
    );

    // 4. Unique label still binds one.
    let out_uniq = run("stay legacy::use(int)\n").unwrap();
    assert_eq!(out_uniq.stay_set.get(&k_int), Some(&[StayReason::S3Policy][..]));
    assert!(!out_uniq.stay_set.contains(&k1));
    assert!(!out_uniq.stay_set.contains(&k2));

    // 5. Same ambiguity under `moves` (declared-only overloads held by S2).
    let fx_mv = Fixture::build(
        "wp224_repro_moves",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 inline auto mk1() { struct L {}; return L{}; }\n\
                 inline auto mk2() { struct L {}; return L{}; }\n\
                 template <class T> struct TS {};\n\
                 int use(TS<decltype(mk1())>);\n\
                 int use(TS<decltype(mk2())>);\n\
                 }\n",
            ),
            (
                "a.cpp",
                "#include \"h.h\"\nint both() { return legacy::use(legacy::TS<decltype(legacy::mk1())>{}) + legacy::use(legacy::TS<decltype(legacy::mk2())>{}); }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let mv_use = fx_mv.keys_named("legacy::use");
    assert_eq!(mv_use.len(), 2, "expected 2 declared-only overloads, got {mv_use:?}");
    assert_eq!(mv_use[0].1, mv_use[1].1);
    let mv_name = &mv_use[0].1;
    let (mk1, mk2) = (mv_use[0].0, mv_use[1].0);

    let run_mv = |pol: &str| {
        let mut opts = fx_mv.opts();
        opts.policy = Policy::parse(pol).unwrap();
        fx_mv.fold_with(&mut opts)
    };

    // Baseline: both held by S2.
    let mv_base = run_mv("").unwrap();
    assert_eq!(mv_base.stay_set.get(&mk1), Some(&[StayReason::S2DeclaredOnly][..]));
    assert_eq!(mv_base.stay_set.get(&mk2), Some(&[StayReason::S2DeclaredOnly][..]));

    // Ambiguous label `moves` -> refused, suggests `moves @<key>`.
    let err_mv = run_mv(&format!("moves {mv_name}\n")).unwrap_err();
    assert_eq!(
        err_mv.to_string(),
        format!(
            "policy: moves {mv_name} is ambiguous: matches 2 units:\n  {mv_name} (@{mk1})\n  {mv_name} (@{mk2})\ndisambiguate with `moves @<key>`"
        )
    );

    // `moves @<key>` releases only the named overload.
    let mv1 = run_mv(&format!("moves @{mk1}\n")).unwrap();
    assert!(!mv1.stay_set.contains(&mk1));
    assert_eq!(mv1.stay_set.get(&mk2), Some(&[StayReason::S2DeclaredOnly][..]));

    let mv2 = run_mv(&format!("moves @{mk2}\n")).unwrap();
    assert_eq!(mv2.stay_set.get(&mk1), Some(&[StayReason::S2DeclaredOnly][..]));
    assert!(!mv2.stay_set.contains(&mk2));

    // Name target `moves legacy::use` releases both; pairing with `stay @<mk1>` keeps only mk1.
    let mv_all = run_mv("moves legacy::use\n").unwrap();
    assert!(!mv_all.stay_set.contains(&mk1));
    assert!(!mv_all.stay_set.contains(&mk2));

    let mv_mix = run_mv(&format!("moves legacy::use\nstay @{mk1}\n")).unwrap();
    assert_eq!(mv_mix.stay_set.get(&mk1), Some(&[StayReason::S3Policy][..]));
    assert!(!mv_mix.stay_set.contains(&mk2));
}

/// WP-224 variants of the bug class, each verified end-to-end through Kiln + `extract_facts` + `fold`:
/// - V1: two closure types (`decltype([]{})` in two inline functions);
/// - V2: two local classes in overloads of one function (`ov(int)` / `ov(double)`);
/// - V3a: two class template explicit specialisations (template args only, no parameter list);
/// - V3b: two function template explicit specialisations;
/// - V3c: two variable template explicit specialisations (template args only, no parameter list);
/// - V4: `operator<` label collision vs name target `stay legacy::operator<`.
#[test]
#[allow(clippy::too_many_lines, reason = "covers all 6 end-to-end C++ variants of WP-224")]
fn fold_wp224_variants_closures_overloads_specs_and_operators() {
    // Variant 1: two closure types in two inline functions.
    {
        let fx = Fixture::build(
            "wp224_v1_closures",
            &[
                (
                    "h.h",
                    "namespace legacy {\n\
                     inline auto cl1() { return [] {}; }\n\
                     inline auto cl2() { return [] {}; }\n\
                     template <class T> struct TS {};\n\
                     inline int use(TS<decltype(cl1())>) { return 1; }\n\
                     inline int use(TS<decltype(cl2())>) { return 2; }\n\
                     }\n",
                ),
                (
                    "a.cpp",
                    "#include \"h.h\"\n\
                     int call() {\n\
                       return legacy::use(legacy::TS<decltype(legacy::cl1())>{})\n\
                            + legacy::use(legacy::TS<decltype(legacy::cl2())>{});\n\
                     }\n",
                ),
            ],
            &[("a.cpp", &[])],
        );
        let uses = fx.keys_named("legacy::use");
        assert_eq!(uses.len(), 2, "V1 expected 2 distinct keys: {uses:?}");
        assert_eq!(uses[0].1, uses[1].1, "V1 printed names must collide");
        let (k1, k2, full) = (uses[0].0, uses[1].0, &uses[0].1);

        let mut opts = fx.opts();
        opts.policy = Policy::parse(&format!("stay {full}\n")).unwrap();
        let err = fx.fold_with(&mut opts).unwrap_err();
        assert!(
            matches!(err, FoldError::PolicyAmbiguous { ref matches, .. } if matches.len() == 2),
            "{err}"
        );
        assert!(err.to_string().contains(&format!("(@{k1})")), "{err}");
        assert!(err.to_string().contains(&format!("(@{k2})")), "{err}");

        let mut opts1 = fx.opts();
        opts1.policy = Policy::parse(&format!("stay @{k1}\n")).unwrap();
        let out1 = fx.fold_with(&mut opts1).unwrap();
        assert_eq!(out1.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
        assert!(!out1.stay_set.contains(&k2));

        let mut opts_base = fx.opts();
        opts_base.policy = Policy::parse("stay legacy::use\n").unwrap();
        let out_base = fx.fold_with(&mut opts_base).unwrap();
        assert!(out_base.stay_set.contains(&k1) && out_base.stay_set.contains(&k2));
    }

    // Variant 2: two local classes in overloads of one function.
    {
        let fx = Fixture::build(
            "wp224_v2_local_in_overloads",
            &[
                (
                    "h.h",
                    "namespace legacy {\n\
                     inline auto ov(int) { struct L {}; return L{}; }\n\
                     inline auto ov(double) { struct L {}; return L{}; }\n\
                     template <class T> struct TS {};\n\
                     inline int use(TS<decltype(ov(0))>) { return 1; }\n\
                     inline int use(TS<decltype(ov(0.0))>) { return 2; }\n\
                     }\n",
                ),
                (
                    "a.cpp",
                    "#include \"h.h\"\n\
                     int call() {\n\
                       return legacy::use(legacy::TS<decltype(legacy::ov(0))>{})\n\
                            + legacy::use(legacy::TS<decltype(legacy::ov(0.0))>{});\n\
                     }\n",
                ),
            ],
            &[("a.cpp", &[])],
        );
        let uses = fx.keys_named("legacy::use");
        assert_eq!(uses.len(), 2, "V2 expected 2 distinct keys: {uses:?}");
        assert_eq!(uses[0].1, uses[1].1, "V2 printed names must collide");
        let (k1, k2, full) = (uses[0].0, uses[1].0, &uses[0].1);

        let mut opts = fx.opts();
        opts.policy = Policy::parse(&format!("stay {full}\n")).unwrap();
        let err = fx.fold_with(&mut opts).unwrap_err();
        assert!(
            matches!(err, FoldError::PolicyAmbiguous { ref matches, .. } if matches.len() == 2),
            "{err}"
        );

        let mut opts2 = fx.opts();
        opts2.policy = Policy::parse(&format!("stay @{k2}\n")).unwrap();
        let out2 = fx.fold_with(&mut opts2).unwrap();
        assert!(!out2.stay_set.contains(&k1));
        assert_eq!(out2.stay_set.get(&k2), Some(&[StayReason::S3Policy][..]));
    }

    // Variant 3a: two class template explicit specialisations (template args only, no `(...)`).
    {
        let fx = Fixture::build(
            "wp224_v3a_class_specs",
            &[
                (
                    "h.h",
                    "namespace legacy {\n\
                     inline auto mk1() { struct L {}; return L{}; }\n\
                     inline auto mk2() { struct L {}; return L{}; }\n\
                     template <class T> struct TS { static int v() { return 0; } };\n\
                     template <> struct TS<decltype(mk1())> { static int v() { return 1; } };\n\
                     template <> struct TS<decltype(mk2())> { static int v() { return 2; } };\n\
                     }\n",
                ),
                (
                    "a.cpp",
                    "#include \"h.h\"\n\
                     int call() {\n\
                       return legacy::TS<decltype(legacy::mk1())>::v()\n\
                            + legacy::TS<decltype(legacy::mk2())>::v();\n\
                     }\n",
                ),
            ],
            &[("a.cpp", &[])],
        );
        let specs: Vec<(Digest, String)> = fx
            .extracted
            .iter()
            .flat_map(|o| o.blobs.values())
            .filter_map(|(b, _)| b.row(FACT_KIND_OWNERSHIP))
            .flat_map(|p| OwnershipFact::from_bytes(p).unwrap().entities)
            .filter(|e| e.name.starts_with("legacy::TS<"))
            .map(|e| (e.key, e.name))
            .collect::<BTreeMap<_, _>>()
            .into_iter()
            .collect();
        assert_eq!(specs.len(), 2, "V3a expected 2 colliding TS specs: {specs:?}");
        assert_eq!(specs[0].1, specs[1].1, "V3a printed names must collide");
        let (k1, k2, full) = (specs[0].0, specs[1].0, &specs[0].1);
        assert!(!full.contains('('), "V3a spec must have no parameter list: {full}");

        let mut opts = fx.opts();
        opts.policy = Policy::parse(&format!("stay {full}\n")).unwrap();
        let err = fx.fold_with(&mut opts).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!(
                "policy: stay {full} is ambiguous: matches 2 units:\n  {full} (@{k1})\n  {full} (@{k2})\ndisambiguate with `stay @<key>`"
            )
        );

        // Disambiguation pins k1 as S3Policy (S7 pulls primary + sibling k2 as S7Primary).
        let mut opts1 = fx.opts();
        opts1.policy = Policy::parse(&format!("stay @{k1}\n")).unwrap();
        let out1 = fx.fold_with(&mut opts1).unwrap();
        assert_eq!(out1.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
        assert_eq!(out1.stay_set.get(&k2), Some(&[StayReason::S7Primary][..]));
    }

    // Variant 3b: two function template explicit specialisations whose template args print alike.
    {
        let fx = Fixture::build(
            "wp224_v3b_fn_specs",
            &[
                (
                    "h.h",
                    "namespace legacy {\n\
                     inline auto mk1() { struct L {}; return L{}; }\n\
                     inline auto mk2() { struct L {}; return L{}; }\n\
                     template <class T> int ft(T) { return 0; }\n\
                     template <> inline int ft<decltype(mk1())>(decltype(mk1())) { return 1; }\n\
                     template <> inline int ft<decltype(mk2())>(decltype(mk2())) { return 2; }\n\
                     }\n",
                ),
                (
                    "a.cpp",
                    "#include \"h.h\"\n\
                     int call() { return legacy::ft(legacy::mk1()) + legacy::ft(legacy::mk2()); }\n",
                ),
            ],
            &[("a.cpp", &[])],
        );
        let specs: Vec<(Digest, String)> = fx
            .extracted
            .iter()
            .flat_map(|o| o.blobs.values())
            .filter_map(|(b, _)| b.row(FACT_KIND_OWNERSHIP))
            .flat_map(|p| OwnershipFact::from_bytes(p).unwrap().entities)
            .filter(|e| e.name.starts_with("legacy::ft<") || e.name.starts_with("legacy::ft("))
            .map(|e| (e.key, e.name))
            .collect::<BTreeMap<_, _>>()
            .into_iter()
            .collect();
        assert_eq!(specs.len(), 2, "V3b expected 2 colliding ft specs: {specs:?}");
        assert_eq!(specs[0].1, specs[1].1, "V3b printed names must collide");
        let (k1, k2, full) = (specs[0].0, specs[1].0, &specs[0].1);

        let mut opts = fx.opts();
        opts.policy = Policy::parse(&format!("stay {full}\n")).unwrap();
        let err = fx.fold_with(&mut opts).unwrap_err();
        assert!(
            matches!(err, FoldError::PolicyAmbiguous { ref matches, .. } if matches.len() == 2),
            "{err}"
        );

        let mut opts1 = fx.opts();
        opts1.policy = Policy::parse(&format!("stay @{k1}\n")).unwrap();
        let out1 = fx.fold_with(&mut opts1).unwrap();
        assert_eq!(out1.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
        assert_eq!(out1.stay_set.get(&k2), Some(&[StayReason::S7Primary][..]));
    }

    // Variant 3c: two variable template explicit specialisations (template args only, no `(...)`).
    {
        let fx = Fixture::build(
            "wp224_v3c_var_specs",
            &[
                (
                    "h.h",
                    "namespace legacy {\n\
                     inline auto mk1() { struct L {}; return L{}; }\n\
                     inline auto mk2() { struct L {}; return L{}; }\n\
                     template <class T> inline int vt = 0;\n\
                     template <> inline int vt<decltype(mk1())> = 1;\n\
                     template <> inline int vt<decltype(mk2())> = 2;\n\
                     }\n",
                ),
                (
                    "a.cpp",
                    "#include \"h.h\"\n\
                     int call() {\n\
                       return legacy::vt<decltype(legacy::mk1())>\n\
                            + legacy::vt<decltype(legacy::mk2())>;\n\
                     }\n",
                ),
            ],
            &[("a.cpp", &[])],
        );
        let specs: Vec<(Digest, String)> = fx
            .extracted
            .iter()
            .flat_map(|o| o.blobs.values())
            .filter_map(|(b, _)| b.row(FACT_KIND_OWNERSHIP))
            .flat_map(|p| OwnershipFact::from_bytes(p).unwrap().entities)
            .filter(|e| e.name.starts_with("legacy::vt<"))
            .map(|e| (e.key, e.name))
            .collect::<BTreeMap<_, _>>()
            .into_iter()
            .collect();
        assert_eq!(specs.len(), 2, "V3c expected 2 colliding vt specs: {specs:?}");
        assert_eq!(specs[0].1, specs[1].1, "V3c printed names must collide");
        let (k1, k2, full) = (specs[0].0, specs[1].0, &specs[0].1);
        assert!(!full.contains('('), "V3c spec must have no parameter list: {full}");

        let mut opts = fx.opts();
        opts.policy = Policy::parse(&format!("stay {full}\n")).unwrap();
        let err = fx.fold_with(&mut opts).unwrap_err();
        assert!(
            matches!(err, FoldError::PolicyAmbiguous { ref matches, .. } if matches.len() == 2),
            "{err}"
        );

        let mut opts1 = fx.opts();
        opts1.policy = Policy::parse(&format!("stay @{k1}\n")).unwrap();
        let out1 = fx.fold_with(&mut opts1).unwrap();
        assert_eq!(out1.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
        assert_eq!(out1.stay_set.get(&k2), Some(&[StayReason::S7Primary][..]));
    }

    // Variant 4: `operator<` label collision refused, while name target `stay legacy::operator<`
    // binds the whole overload set (via Designator, never parsed from printed text).
    {
        let fx = Fixture::build(
            "wp224_v4_operator_lt",
            &[
                (
                    "h.h",
                    "namespace legacy {\n\
                     inline auto mk1() { struct L {}; return L{}; }\n\
                     inline auto mk2() { struct L {}; return L{}; }\n\
                     template <class T> struct TS {};\n\
                     inline bool operator<(TS<decltype(mk1())>, TS<decltype(mk1())>) { return true; }\n\
                     inline bool operator<(TS<decltype(mk2())>, TS<decltype(mk2())>) { return false; }\n\
                     }\n",
                ),
                (
                    "a.cpp",
                    "#include \"h.h\"\n\
                     bool call() {\n\
                       legacy::TS<decltype(legacy::mk1())> a;\n\
                       legacy::TS<decltype(legacy::mk2())> b;\n\
                       return (a < a) || (b < b);\n\
                     }\n",
                ),
            ],
            &[("a.cpp", &[])],
        );
        let ops = fx.keys_named("legacy::operator<");
        assert_eq!(ops.len(), 2, "V4 expected 2 colliding operator< overloads: {ops:?}");
        assert_eq!(ops[0].1, ops[1].1);
        let (k1, k2, full) = (ops[0].0, ops[1].0, &ops[0].1);

        // Label `operator<(...)` -> refused.
        let mut opts = fx.opts();
        opts.policy = Policy::parse(&format!("stay {full}\n")).unwrap();
        let err = fx.fold_with(&mut opts).unwrap_err();
        assert!(
            matches!(err, FoldError::PolicyAmbiguous { ref matches, .. } if matches.len() == 2),
            "{err}"
        );

        // Name target `stay legacy::operator<` -> binds both!
        let mut opts_base = fx.opts();
        opts_base.policy = Policy::parse("stay legacy::operator<\n").unwrap();
        let out_base = fx.fold_with(&mut opts_base).unwrap();
        assert_eq!(out_base.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
        assert_eq!(out_base.stay_set.get(&k2), Some(&[StayReason::S3Policy][..]));

        // `@<k1>` pins only k1 while k2 moves.
        let mut opts1 = fx.opts();
        opts1.policy = Policy::parse(&format!("stay @{k1}\n")).unwrap();
        let out1 = fx.fold_with(&mut opts1).unwrap();
        assert_eq!(out1.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
        assert!(!out1.stay_set.contains(&k2));
    }
}

// ---------------------------------------------------------------------------
// WP-192 fix round 2: WK2 alias ties (`spec/migrate.md` §2.2).

const KEYLESS_RF: &str =
    "template <class T> requires ([] { return true; }()) int rf(T) { return 3; }\n";

/// The unit keys of the namespace aliases written in `rel` (every member, in any observer,
/// whose span holds a `namespace NAME =` of `src`).
fn alias_member_keys(fx: &Fixture, rel: &str, src: &str) -> Vec<Digest> {
    let path = fx.path(rel);
    let mut keys = Vec::new();
    for (i, _) in src.match_indices("namespace ") {
        if !src[i + 10..]
            .split_once('=')
            .is_some_and(|(a, _)| a.trim().chars().all(char::is_alphanumeric))
        {
            continue;
        }
        for obs in &fx.extracted {
            for (blob, _) in obs.blobs.values() {
                if blob.file != path {
                    continue;
                }
                let Some(pl) = blob.row(FACT_KIND_MEMBERS) else { continue };
                for op in MembersFact::from_bytes(pl).unwrap().openings {
                    for m in &op.members {
                        if m.lo <= i as u64 && (i as u64) < m.hi && !keys.contains(&m.key) {
                            keys.push(m.key);
                        }
                    }
                }
            }
        }
    }
    keys
}

/// The converged fold: each round pins the keys of the previous round's refusals (an
/// `unkeyed_unit` refusal pins the keyless unit's root block), until a round refuses
/// nothing (as `relocate_render`'s `converge`).
fn fold_converged(fx: &Fixture) -> FoldOutput {
    let mut pins: Vec<Digest> = Vec::new();
    for _ in 0..4 {
        let mut opts = fx.opts();
        opts.pins.clone_from(&pins);
        let out = fx.fold_with(&mut opts).expect("fold succeeds");
        let mut fresh: Vec<Digest> = out
            .file_parts
            .values()
            .flat_map(|p| &p.blocks)
            .flat_map(|b| &b.refusals)
            .flat_map(|r| r.pins.iter().copied())
            .filter(|k| !pins.contains(k))
            .collect();
        if out.file_parts.values().flat_map(|p| &p.blocks).all(|b| b.refusals.is_empty()) {
            return out;
        }
        assert!(!fresh.is_empty(), "refusals that pin nothing new");
        fresh.sort();
        fresh.dedup();
        pins.extend(fresh);
    }
    panic!("no convergence in 4 rounds");
}

/// SF-B1 (kills R-WA4c): a use of the keyless `rf` qualified by `L2::`, where
/// `namespace L2 = L;` and `L` is written in another header beside a mover `P`. WK2 follows
/// the alias-of-alias chain: `L` stays with `rf` as `L2` does (moving it would leave
/// `L2 = L` naming nothing), while `P` moves and `a.h`'s block is mixed.
#[test]
fn fold_wk2_alias_of_alias_chain_ties_every_alias() {
    let x = format!("#pragma once\nnamespace legacy {{\nnamespace in {{\n{KEYLESS_RF}}}\n}}\n");
    let a = "#pragma once\n#include \"x.h\"\nnamespace legacy {\nnamespace L = in;\nstruct P { int v = 1; };\n}\n";
    let c = "#include \"a.h\"\nnamespace legacy {\nnamespace L2 = L;\nint caller() { return L2::rf(0); }\n}\n\
             int user() { return legacy::P{}.v; }\n";
    let fx = Fixture::build(
        "fr2_wk2_chain",
        &[("x.h", &x), ("a.h", a), ("c.cpp", c)],
        &[("c.cpp", &[])],
    );
    let out = fold_converged(&fx);
    let l = alias_member_keys(&fx, "a.h", a);
    let l2 = alias_member_keys(&fx, "c.cpp", c);
    assert_eq!((l.len(), l2.len()), (1, 1), "one member each for L and L2");
    assert!(out.stay_set.contains(&l2[0]), "L2 (the qualifier) stays with rf");
    assert!(out.stay_set.contains(&l[0]), "L (L2's target) stays with rf (SF-B1, WA4)");
    assert!(!out.stay_set.contains(&fx.key_named("legacy::P")), "P moves");
    let part = out.file_parts.get(&fx.path("a.h")).expect("a.h part");
    assert_eq!(part.blocks[0].disposition, BlockDisposition::Mixed);
}

/// WB2 (fix round 2): `namespace L = in;` written in two headers is one alias, and a use
/// resolves to the later declaration only (Kiln chains no alias re-declarations). WK2 ties
/// every re-declaration to the keyless `rf`: both stay, beside their movers `P` and `Q`.
#[test]
#[allow(clippy::many_single_char_names, reason = "the files are named x, a, b and c")]
fn fold_wk2_ties_every_alias_redeclaration() {
    let x = format!("#pragma once\nnamespace legacy {{\nnamespace in {{\n{KEYLESS_RF}}}\n}}\n");
    let a = "#pragma once\n#include \"x.h\"\nnamespace legacy {\nnamespace L = in;\nstruct P { int v = 1; };\n}\n";
    let b = "#pragma once\n#include \"x.h\"\nnamespace legacy {\nnamespace L = in;\nstruct Q { int v = 2; };\n}\n";
    let c = "#include \"a.h\"\n#include \"b.h\"\nnamespace legacy {\nint caller() { return L::rf(0); }\n}\n\
             int user() { return legacy::P{}.v + legacy::Q{}.v; }\n";
    let fx = Fixture::build(
        "fr2_wk2_redecl",
        &[("x.h", &x), ("a.h", a), ("b.h", b), ("c.cpp", c)],
        &[("c.cpp", &[])],
    );
    let out = fold_converged(&fx);
    for (rel, src) in [("a.h", a), ("b.h", b)] {
        let l = alias_member_keys(&fx, rel, src);
        assert_eq!(l.len(), 1, "{rel}: one alias member");
        assert!(out.stay_set.contains(&l[0]), "{rel}'s L stays with rf (WB2)");
        let part = out.file_parts.get(&fx.path(rel)).expect("part");
        assert_eq!(part.blocks[0].disposition, BlockDisposition::Mixed, "{rel}");
    }
    assert!(!out.stay_set.contains(&fx.key_named("legacy::P")), "P moves");
    assert!(!out.stay_set.contains(&fx.key_named("legacy::Q")), "Q moves");
}

/// WP-193 closing round, re-check l finding 4 (mutant R2): one owned macro
/// writes the root and the nested `yaml` opening at one offset (`m-both`). The
/// members writer declines the nested opening (`whole_macro_nested`: its units
/// are members of the root), so its role row is incomplete and the root's is
/// complete, and the fold refuses the root block `include_split` (the
/// incomplete row) and `macro_body` (its name is a macro's token), both pinning
/// the specialisation. A complete nested row with no block row would be a
/// malformed blob (`BadBlob`, the cross-check's reverse direction).
#[test]
fn fold_k3_a_whole_macro_nested_opening_writes_an_incomplete_role_row() {
    let m = "#pragma once\n#define BOTH(T) namespace legacy { namespace yaml { template <> struct Tr<T> {}; } }\nnamespace legacy { namespace yaml { template <class T> struct Tr; } }\n";
    let fx = Fixture::build(
        "fold_k3_m_both",
        &[("m.h", m), ("a.cpp", "#include \"m.h\"\nBOTH(int)\n")],
        &[("a.cpp", &[])],
    );
    let a = fx.path("a.cpp");
    let (blob, _) = fx.extracted[0].blobs.values().find(|(b, _)| b.file == a).unwrap();
    let row = blob.rows.iter().find(|r| r.kind == FACT_KIND_READING).unwrap();
    let rf = ReadingFact::from_bytes(&row.payload).unwrap();
    let at_invocation: Vec<(Vec<Vec<u8>>, Option<RoleGap>)> = rf
        .instances
        .iter()
        .flat_map(|i| i.roles.iter())
        .map(|r| (rf.path_of(r).to_vec(), r.complete))
        .collect();
    let path = |p: &[&str]| p.iter().map(|c| c.as_bytes().to_vec()).collect::<Vec<_>>();
    assert_eq!(
        at_invocation,
        vec![
            (path(&["legacy"]), None),
            (path(&["legacy", "yaml"]), Some(RoleGap::WholeMacroNested))
        ]
    );
    let out = fx.fold_default();
    let fp = out.file_parts.get(&a).unwrap();
    let spec = fx.key_named("legacy::yaml::Tr<int>");
    let r: Vec<_> = fp.blocks[0].refusals.iter().map(|r| (r.kind, r.pins.clone())).collect();
    assert_eq!(
        r,
        vec![
            (BlockRefusalKind::IncludeSplit, vec![spec]),
            (BlockRefusalKind::MacroBody, vec![spec])
        ],
        "{fp:?}"
    );
}

// ---------------------------------------------------------------------------
// 224r Package P-a: F1, F2, F3, F6b, Row 100, and bug-class variant tests

/// F1 (`origin/review-probes/wp224` p1): `operator<` specialisations on parenthesised
/// template arguments (`(anonymous namespace)::X`, `int (*)()`, closure) print starting with
/// `legacy::operator<<`, which fooled the old printed-name parser. Under `224r` `Designator`:
/// - `stay legacy::operator<<` binds ONLY the 1 shift operator;
/// - `stay legacy::operator<` binds the `operator<` template and all 3 specialisations (4 units).
///
/// Kills Mutant D1.
#[test]
fn fold_wp224_operator_less_spec_on_paren_arg_not_in_shl_set() {
    let fx = Fixture::build(
        "wp224_f1_op_less_vs_shl",
        &[
            (
                "h.h",
                "namespace { struct Anon {}; }\n\
                 namespace legacy {\n\
                 struct Stream {};\n\
                 inline int operator<<(Stream, int) { return 1; }\n\
                 template <class T> bool operator<(T, T) { return false; }\n\
                 inline auto mk_lam() { return [] {}; }\n\
                 template <> inline bool operator< <::Anon>(::Anon, ::Anon) { return true; }\n\
                 template <> inline bool operator< <int (*)()>(int (*)(), int (*)()) { return true; }\n\
                 template <> inline bool operator< <decltype(mk_lam())>(decltype(mk_lam()), decltype(mk_lam())) { return true; }\n\
                 }\n",
            ),
            (
                "a.cpp",
                "#include \"h.h\"\n\
                 int call() {\n\
                   ::Anon a;\n\
                   int (*fp)() = nullptr;\n\
                   auto lam = legacy::mk_lam();\n\
                   return legacy::operator<<(legacy::Stream{}, 0)\n\
                        + legacy::operator<(a, a)\n\
                        + legacy::operator<(fp, fp)\n\
                        + legacy::operator<(lam, lam);\n\
                 }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );

    let all_entries: BTreeMap<Digest, String> = fx
        .extracted
        .iter()
        .flat_map(|o| o.blobs.values())
        .filter_map(|(b, _)| b.row(FACT_KIND_OWNERSHIP))
        .flat_map(|p| OwnershipFact::from_bytes(p).unwrap().entities)
        .map(|e| (e.key, e.name))
        .collect();
    let k_shl = all_entries
        .iter()
        .find(|(_, n)| n.as_str() == "legacy::operator<<(legacy::Stream, int)")
        .map(|(&k, _)| k)
        .expect("operator<<");

    // `stay legacy::operator<<` binds ONLY the 1 shift operator, NEVER any `operator<` spec!
    let mut opts_shl = fx.opts();
    opts_shl.policy = Policy::parse("stay legacy::operator<<\n").unwrap();
    let out_shl = fx.fold_with(&mut opts_shl).unwrap();
    assert_eq!(out_shl.bindings.len(), 1);
    assert_eq!(out_shl.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out_shl.bindings[0].units, vec![k_shl], "operator<< must bind ONLY shift");
    // The staying shift operator keeps no `operator<` unit, and no longer `Stream`, which
    // brings it by ADL: that potential reach is forward-only (WP-407).
    let stays: Vec<(Digest, Vec<StayReason>)> =
        out_shl.stay_set.entries.iter().map(|e| (e.key, e.reasons.clone())).collect();
    assert_eq!(stays, vec![(k_shl, vec![StayReason::S3Policy])], "{:?}", out_shl.stay_set.entries);

    // `stay legacy::operator<` binds the primary template + all 3 explicit specialisations (4 units).
    let mut opts_lt = fx.opts();
    opts_lt.policy = Policy::parse("stay legacy::operator<\n").unwrap();
    let out_lt = fx.fold_with(&mut opts_lt).unwrap();
    assert_eq!(out_lt.bindings.len(), 1);
    assert_eq!(out_lt.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(
        out_lt.bindings[0].units.len(),
        4,
        "operator< must bind primary template + 3 specs, got {:?}",
        out_lt.bindings[0].units
    );
    assert!(!out_lt.stay_set.contains(&k_shl));
}

/// F2 (`origin/review-probes/wp224` p6): template-arguments-only targets (`legacy::TS<L>`,
/// `legacy::ft<L>`) miss `designator::Index` and resolve via the label index, refusing
/// `PolicyAmbiguous` when >= 2 units collide and disambiguating cleanly via `@<key>`.
#[test]
fn fold_wp224_targs_only_target_ambiguous_via_label_index() {
    let fx = Fixture::build(
        "wp224_f2_targs_only",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 inline auto mk1() { struct L {}; return L{}; }\n\
                 inline auto mk2() { struct L {}; return L{}; }\n\
                 template <class T> struct TS { static int v() { return 0; } };\n\
                 template <> struct TS<decltype(mk1())> { static int v() { return 1; } };\n\
                 template <> struct TS<decltype(mk2())> { static int v() { return 2; } };\n\
                 }\n",
            ),
            (
                "a.cpp",
                "#include \"h.h\"\n\
                 int call() {\n\
                   return legacy::TS<decltype(legacy::mk1())>::v()\n\
                        + legacy::TS<decltype(legacy::mk2())>::v();\n\
                 }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );

    let specs: Vec<(Digest, String)> = fx
        .extracted
        .iter()
        .flat_map(|o| o.blobs.values())
        .filter_map(|(b, _)| b.row(FACT_KIND_OWNERSHIP))
        .flat_map(|p| OwnershipFact::from_bytes(p).unwrap().entities)
        .filter(|e| e.name.starts_with("legacy::TS<"))
        .map(|e| (e.key, e.name))
        .collect::<BTreeMap<_, _>>()
        .into_iter()
        .collect();
    assert_eq!(specs.len(), 2, "{specs:?}");
    assert_eq!(specs[0].1, specs[1].1);
    let (k1, k2, label) = (specs[0].0, specs[1].0, &specs[0].1);

    let mut opts = fx.opts();
    opts.policy = Policy::parse(&format!("stay {label}\n")).unwrap();
    let err = fx.fold_with(&mut opts).unwrap_err();
    match &err {
        FoldError::PolicyAmbiguous { matches, .. } => {
            let ids: Vec<Digest> = matches.iter().map(|m| m.key).collect();
            assert_eq!(ids, vec![k1, k2], "{err}");
        }
        other => panic!("expected PolicyAmbiguous, got {other:?}"),
    }

    // Disambiguation via 16-digit prefix succeeds cleanly.
    let mut opts1 = fx.opts();
    opts1.policy = Policy::parse(&format!("stay @{}\n", &k1.to_string()[..16])).unwrap();
    let out1 = fx.fold_with(&mut opts1).unwrap();
    assert_eq!(out1.bindings[0].form, PolicyTargetForm::Key);
    assert_eq!(out1.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
}

/// F3 passing invariant (`224r` §4, over p7 and p7b): two TUs' explicit specialisations on
/// TU-local `(anonymous namespace)::X`, which merged to one key until Kiln WP-3899 and
/// WP-3996 and are now one TU-local unit per TU. S7 and `check_ties` keep the primary
/// template and the specialisations strictly on the same side: `stay @<spec>` and
/// `stay legacy::f` produce the exact same stay set (both TUs' specialisations stay),
/// `stay <label>` names the two units and is refused as ambiguous (WP-241), and
/// `moves @<spec>` alone never splits a specialisation from a staying template.
#[test]
fn fold_wp224_spec_pin_same_stay_set_as_template_pin() {
    for (tag, a_src, b_src) in [
        (
            "p7_out_of_line",
            "#include \"h.h\"\nnamespace { struct X {}; }\ntemplate <> int legacy::f<X>(X) { return 10; }\nint ca() { return legacy::f(X{}); }\n",
            "#include \"h.h\"\nnamespace { struct X {}; }\ntemplate <> int legacy::f<X>(X) { return 2; }\nint cb() { return legacy::f(X{}); }\n",
        ),
        (
            "p7b_in_namespace",
            "#include \"h.h\"\nnamespace { struct X {}; }\nnamespace legacy { template <> int f<X>(X) { return 10; } }\nint ca() { return legacy::f(X{}); }\n",
            "#include \"h.h\"\nnamespace { struct X {}; }\nnamespace legacy { template <> int f<X>(X) { return 2; } }\nint cb() { return legacy::f(X{}); }\n",
        ),
    ] {
        let fx = Fixture::build(
            tag,
            &[
                ("h.h", "namespace legacy { template <class T> int f(T) { return 0; } }\n"),
                ("a.cpp", a_src),
                ("b.cpp", b_src),
            ],
            &[("a.cpp", &[]), ("b.cpp", &[])],
        );

        let all_f_public: Vec<(Digest, String)> = fx
            .extracted
            .iter()
            .flat_map(|o| o.blobs.values())
            .filter_map(|(b, _)| b.row(FACT_KIND_OWNERSHIP))
            .flat_map(|p| OwnershipFact::from_bytes(p).unwrap().entities)
            .filter(|e| e.name.starts_with("legacy::f"))
            .map(|e| (e.key, e.name))
            .collect::<BTreeMap<_, _>>()
            .into_iter()
            .collect();
        // Kiln WP-3899 (pin 7445c40de): `Ast::linkage` now reports `Internal`
        // for an explicit specialization on TU-local `(anonymous namespace)::X`,
        // so `ownership::collect` records it in `OwnershipFact::local` rather
        // than `entities`. Since Kiln WP-3996 (#1072, `0225e8e62`, ledger row 74)
        // `ast.first` of an explicit function specialization is its own written
        // declaration, so each TU hashes it under its own file.
        let all_f_local: Vec<(Digest, String)> = fx
            .extracted
            .iter()
            .flat_map(|o| o.blobs.values())
            .filter_map(|(b, _)| b.row(FACT_KIND_OWNERSHIP).map(|p| (b.file.as_slice(), p)))
            .flat_map(|(file, p)| {
                OwnershipFact::from_bytes(p)
                    .unwrap()
                    .local
                    .into_iter()
                    .map(move |e| (local_unit_key(&e.key, file), e.name))
            })
            .filter(|(_, n)| n.starts_with("legacy::f"))
            .collect::<BTreeMap<_, _>>()
            .into_iter()
            .collect();
        let (k_spec, spec_label) = all_f_local
            .iter()
            .find(|(_, n)| n.contains("anonymous namespace"))
            .unwrap_or_else(|| {
                panic!("{tag}: spec not found in local {all_f_local:?} (public {all_f_public:?})")
            })
            .clone();
        let k_tpl = all_f_public.iter().find(|(k, _)| *k != k_spec).map_or_else(
            || panic!("{tag}: primary template not found in {all_f_public:?}"),
            |(k, _)| *k,
        );

        let run = |pol: &str| {
            let mut opts = fx.opts();
            opts.policy = Policy::parse(pol).unwrap();
            fx.fold_with(&mut opts).unwrap()
        };

        let stay_keys = |out: &FoldOutput| -> Vec<Digest> {
            out.stay_set.entries.iter().map(|e| e.key).collect()
        };
        let out_by_key = run(&format!("stay @{k_spec}\n"));
        let out_by_name = run("stay legacy::f\n");
        assert_eq!(stay_keys(&out_by_key), stay_keys(&out_by_name), "{tag}: @key vs name");
        assert!(out_by_key.stay_set.contains(&k_tpl) && out_by_key.stay_set.contains(&k_spec));
        // Since Kiln WP-3996 (WP-241) each TU's specialisation is its own TU-local
        // unit (a.cpp's and b.cpp's, one name): S7 keeps both with the template, and
        // the label names two units, so a label stay is refused as ambiguous (WP-224)
        // where before it named the one merged unit.
        let specs: Vec<Digest> = all_f_local
            .iter()
            .filter(|(_, n)| n.contains("anonymous namespace"))
            .map(|(k, _)| *k)
            .collect();
        assert_eq!(specs.len(), 2, "{tag}: one TU-local spec per TU: {all_f_local:?}");
        assert!(specs.iter().all(|k| out_by_key.stay_set.contains(k)), "{tag}: {specs:?}");
        let mut opts = fx.opts();
        opts.policy = Policy::parse(&format!("stay {spec_label}\n")).unwrap();
        let err = fx.fold_with(&mut opts).unwrap_err();
        assert!(
            matches!(err, FoldError::PolicyAmbiguous { ref matches, .. } if matches.len() == 2),
            "{tag}: {err}"
        );
        for k in &specs {
            assert!(err.to_string().contains(&format!("(@{k})")), "{tag}: {err}");
        }

        // `moves @<merged>` alone when primary template stays (`stay @<k_tpl>`) never splits them:
        // S7 holds both on the stay side, and `check_ties` rejects any split directly.
        let out_mv = run(&format!("stay @{k_tpl}\nmoves @{k_spec}\n"));
        assert_eq!(stay_keys(&out_mv), stay_keys(&out_by_name), "{tag}: moves never splits S7");
        let mut ties = BTreeMap::new();
        ties.insert(k_tpl, BTreeSet::from([k_spec]));
        assert!(matches!(
            check_ties(&ties, &|k: &Digest| *k == k_tpl),
            Err(FoldError::FriendFirstDeclaration { dependent, primary })
                if dependent == k_spec && primary == k_tpl
        ));
    }
}

/// PR #83 FR1 item 1 (ledger row 74, Kiln WP-3996): for a TU-local explicit function
/// template specialization (`legacy::f<X>` in `a.cpp` and `b.cpp`), the fold's extract
/// input (the `OwnershipFact::local` rows' blob file + `local_unit_key`) and the fold's
/// unit id (`stay_set` and `bindings`, by name, `@<key>` and label) agree: since Kiln
/// WP-3996 (#1072, `0225e8e62`) `ast.first(spec)` is the written declaration, so a.cpp's
/// and b.cpp's specialisations are two unit ids, each under its own file. This reads
/// only the fold's side; the records' side (`Record::unit_id`, `slip units`) is
/// `slip_digest --test records` `unit_id_explicit_fn_spec` and `slip_cli --test
/// relocate_render_verify` `units_name_parity_explicit_fn_spec` (PR #83 re-check b).
#[test]
fn fold_wp233_row74_tu_local_fn_spec_fold_and_records_unit_ids_agree() {
    let fx = Fixture::build(
        "wp233_r74_fold_records_agree",
        &[
            ("h.h", "namespace legacy { template <class T> int f(T) { return 0; } }\n"),
            (
                "a.cpp",
                "#include \"h.h\"\nnamespace { struct X {}; }\ntemplate <> int legacy::f<X>(X) { return 10; }\nint ca() { return legacy::f(X{}); }\n",
            ),
            (
                "b.cpp",
                "#include \"h.h\"\nnamespace { struct X {}; }\ntemplate <> int legacy::f<X>(X) { return 2; }\nint cb() { return legacy::f(X{}); }\n",
            ),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let (a_path, b_path) = (fx.path("a.cpp"), fx.path("b.cpp"));
    let mut record_entries: Vec<(Vec<u8>, Digest, String)> = Vec::new();
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(p) = blob.row(FACT_KIND_OWNERSHIP) {
                for e in OwnershipFact::from_bytes(p).unwrap().local {
                    if e.name.starts_with("legacy::f<") {
                        record_entries.push((
                            blob.file.clone(),
                            local_unit_key(&e.key, &blob.file),
                            e.name,
                        ));
                    }
                }
            }
        }
    }
    assert_eq!(record_entries.len(), 2, "one OwnershipFact::local row per TU: {record_entries:?}");
    record_entries.sort();
    let files: Vec<&Vec<u8>> = record_entries.iter().map(|(f, _, _)| f).collect();
    assert_eq!(files, [&a_path, &b_path], "WP-3996: each TU records under its own file");
    let rec_key = record_entries[0].1;
    let other_key = record_entries[1].1;
    assert_ne!(rec_key, other_key, "a.cpp's and b.cpp's specialisations are two unit ids");
    let spec_label = &record_entries[0].2;

    // Fold via name (`stay legacy::f`) and via `@<rec_key>`: each binds the record
    // unit ids in `stay_set` and `bindings`.
    let run = |pol: &str| {
        let mut opts = fx.opts();
        opts.policy = Policy::parse(pol).unwrap();
        fx.fold_with(&mut opts).unwrap()
    };
    let by_name = run("stay legacy::f\n");
    let by_key = run(&format!("stay @{rec_key}\n"));
    assert!(by_name.stay_set.contains(&rec_key), "fold stay_set holds record unit id");
    assert!(by_name.stay_set.contains(&other_key), "fold stay_set holds b.cpp's unit id");
    assert!(by_key.stay_set.contains(&rec_key), "stay @<rec_key> binds the fold unit");
    assert_eq!(by_key.bindings[0].units, vec![rec_key], "binding unit matches record unit id");
    // The label is now two units' (a.cpp's and b.cpp's), so a label `stay` is refused
    // as ambiguous, naming both record unit ids (the WP-224 guard).
    let mut opts = fx.opts();
    opts.policy = Policy::parse(&format!("stay {spec_label}\n")).unwrap();
    let err = fx.fold_with(&mut opts).unwrap_err();
    assert!(
        matches!(err, FoldError::PolicyAmbiguous { ref matches, .. } if matches.len() == 2),
        "{err}"
    );
    for k in [rec_key, other_key] {
        assert!(err.to_string().contains(&format!("(@{k})")), "{err}");
    }
}

/// F3 identity test (`224r` §4, ledger row 74): Kiln WP-3899 (pin `7445c40de`)
/// gives `legacy::f<X>` `Linkage::Internal` (moving it into `OwnershipFact::local`),
/// and Kiln WP-3996 (#1072, `0225e8e62`, un-ignored by WP-241) heads its chain with
/// the written declaration, so `a.cpp` and `b.cpp` are two `local_unit_key`s.
#[test]
fn fold_tu_local_spec_on_unnamed_arg_two_tus_two_units() {
    let fx = Fixture::build(
        "wp224_f3_tu_local_spec_identity",
        &[
            ("h.h", "namespace legacy { template <class T> int f(T) { return 0; } }\n"),
            (
                "a.cpp",
                "#include \"h.h\"\nnamespace { struct X {}; }\ntemplate <> int legacy::f<X>(X) { return 10; }\nint ca() { return legacy::f(X{}); }\n",
            ),
            (
                "b.cpp",
                "#include \"h.h\"\nnamespace { struct X {}; }\ntemplate <> int legacy::f<X>(X) { return 2; }\nint cb() { return legacy::f(X{}); }\n",
            ),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let locals: Vec<(Digest, String)> = fx
        .extracted
        .iter()
        .flat_map(|o| o.blobs.values())
        .filter_map(|(b, _)| b.row(FACT_KIND_OWNERSHIP).map(|p| (b.file.as_slice(), p)))
        .flat_map(|(file, p)| {
            OwnershipFact::from_bytes(p)
                .unwrap()
                .local
                .into_iter()
                .map(move |e| (local_unit_key(&e.key, file), e.name))
        })
        .filter(|(_, n)| n.starts_with("legacy::f"))
        .collect::<BTreeMap<_, _>>()
        .into_iter()
        .collect();
    assert_eq!(locals.len(), 2, "expected 2 TU-local specialisation unit ids, got {locals:?}");
}

/// F6b (`origin/review-probes/wp224` p3): `static int counter` in two TUs is bound as a set
/// by name target `stay legacy::counter`, with a multi-unit note listing both unit ids, while
/// `@<unit_id>` binds only one file's unit.
#[test]
fn fold_wp224_name_target_binds_tu_local_in_two_files_with_note() {
    let fx = Fixture::build(
        "wp224_f6b_tu_local_name_set",
        &[
            (
                "a.cpp",
                "namespace legacy { static int counter = 1; }\nint fa() { return legacy::counter; }\n",
            ),
            (
                "b.cpp",
                "namespace legacy { static int counter = 2; }\nint fb() { return legacy::counter; }\n",
            ),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let counters = fx.keys_named("legacy::counter");
    assert_eq!(counters.len(), 2, "expected 2 TU-local counters, got {counters:?}");
    let (k1, k2) = (counters[0].0, counters[1].0);
    assert_ne!(k1, k2);

    // Name target binds both TU-local units and emits a multi-unit note listing both unit ids.
    let mut opts = fx.opts();
    opts.policy = Policy::parse("stay legacy::counter\n").unwrap();
    let out = fx.fold_with(&mut opts).unwrap();
    assert_eq!(out.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out.stay_set.get(&k2), Some(&[StayReason::S3Policy][..]));
    assert_eq!(out.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out.bindings[0].units, vec![k1, k2]);
    let k1_short = &k1.to_string()[..16];
    let k2_short = &k2.to_string()[..16];
    assert!(
        out.notes.iter().any(|n| {
            n.starts_with("policy: stay legacy::counter binds 2 units:")
                && n.contains(k1_short)
                && n.contains(k2_short)
        }),
        "expected multi-unit note listing both unit ids, got {:?}",
        out.notes
    );

    // Unit-id prefix pins only one file's counter.
    let mut opts1 = fx.opts();
    opts1.policy = Policy::parse(&format!("stay @{k1_short}\n")).unwrap();
    let out1 = fx.fold_with(&mut opts1).unwrap();
    assert_eq!(out1.stay_set.get(&k1), Some(&[StayReason::S3Policy][..]));
    assert!(!out1.stay_set.contains(&k2));
}

/// Row 100 (`224r` §1.3 & §6): inline namespace elision in `Designator::renderings` lets
/// BOTH `stay legacy::In` and `stay legacy::lts_1::In` bind `legacy::lts_1::In` (kills D3!).
#[test]
fn fold_name_target_inline_namespace() {
    let fx = Fixture::build(
        "wp224_row100_inline_ns",
        &[
            ("h.h", "namespace legacy { inline namespace lts_1 { struct In { int x; }; } }\n"),
            ("a.cpp", "#include \"h.h\"\nint f(legacy::In v) { return v.x; }\n"),
        ],
        &[("a.cpp", &[])],
    );
    let k_in = fx.key_named("legacy::In");

    for pol in ["stay legacy::In\n", "stay legacy::lts_1::In\n"] {
        let mut opts = fx.opts();
        opts.policy = Policy::parse(pol).unwrap();
        let out = fx.fold_with(&mut opts).unwrap();
        assert_eq!(out.bindings[0].form, PolicyTargetForm::Name, "{pol}");
        assert_eq!(out.bindings[0].units, vec![k_in], "{pol}");
        assert_eq!(out.stay_set.get(&k_in), Some(&[StayReason::S3Policy][..]), "{pol}");
    }
}

/// Row 100 / 220c MF1 planner side (`224r` §1.3 & §6): `stay legacy::f` binds BOTH a plain
/// overload `int f(int)` AND a function template `template <class T> int f(T*)` (and any
/// explicit specialisation of it).
#[test]
fn fold_name_target_function_template_overload() {
    let fx = Fixture::build(
        "wp224_row100_fn_tpl_overload",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 inline int f(int x) { return x; }\n\
                 template <class T> int f(T* p) { return p ? 1 : 0; }\n\
                 }\n",
            ),
            (
                "a.cpp",
                "#include \"h.h\"\nint call(int* p) { return legacy::f(1) + legacy::f(p); }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let mut opts = fx.opts();
    opts.policy = Policy::parse("stay legacy::f\n").unwrap();
    let out = fx.fold_with(&mut opts).unwrap();
    assert_eq!(out.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(
        out.bindings[0].units.len(),
        2,
        "stay legacy::f must bind both int f(int) and template f(T*), got {:?}",
        out.bindings[0].units
    );
    for &u in &out.bindings[0].units {
        assert_eq!(out.stay_set.get(&u), Some(&[StayReason::S3Policy][..]));
    }
}

/// Row 100 (`224r` §1.3 & §6): entities first declared at block scope (`how == BlockFirst`)
/// bind by name target (`stay legacy::aa`, `stay legacy::h`) AND by qualified label
/// (`stay legacy::h(int)` — kills Mutant B2!), while bare unqualified `stay aa` / `stay h(int)`
/// fail closed with `PolicyNamesNothing`.
#[test]
fn fold_name_target_block_scope_extern() {
    let fx = Fixture::build(
        "wp224_row100_block_scope",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 inline int host() {\n\
                   extern int aa;\n\
                   int h(int);\n\
                   return aa + h(1);\n\
                 }\n\
                 inline int aa = 3;\n\
                 inline int h(int x) { return x + 1; }\n\
                 }\n",
            ),
            ("a.cpp", "#include \"h.h\"\nint call() { return legacy::host(); }\n"),
        ],
        &[("a.cpp", &[])],
    );
    let run = |pol: &str| {
        let mut opts = fx.opts();
        opts.policy = Policy::parse(pol).unwrap();
        fx.fold_with(&mut opts)
    };

    // Name targets bind block-scope externs.
    let out_aa = run("stay legacy::aa\n").unwrap();
    assert_eq!(out_aa.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out_aa.bindings[0].units.len(), 1);

    let out_h = run("stay legacy::h\n").unwrap();
    assert_eq!(out_h.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out_h.bindings[0].units.len(), 1);
    let k_h = out_h.bindings[0].units[0];

    // Qualified label target `legacy::h(int)` binds `h` via `DesignatorHow::BlockFirst` (kills B2!).
    let out_h_lbl = run("stay legacy::h(int)\n").unwrap();
    assert_eq!(out_h_lbl.bindings[0].form, PolicyTargetForm::Label);
    assert_eq!(out_h_lbl.bindings[0].units, vec![k_h]);

    // Bare unqualified names fail closed with `PolicyNamesNothing`.
    for bare in ["stay aa\n", "stay h\n", "stay h(int)\n"] {
        let err = run(bare).unwrap_err();
        assert!(matches!(err, FoldError::PolicyNamesNothing { .. }), "{bare}: {err:?}");
    }
}

/// Ruling on P-b's stop (bug class: a policy target bound by matching printed names
/// instead of by the structured designator): a namespace-scope using-declarator has the
/// designator (its namespace, the name it introduces, `using_decl`), so a name target
/// binds it with every other unit of that name (`stay legacy::g`: the using-declaration
/// and `g(int)`), with or without an inline segment; each declarator of `using dep::f,
/// dep::h;` is its own unit (Kiln records one using-declaration per declarator) with its
/// own designator, the second one too (keeping one keeps the other through the render's
/// refusal to split their declaration, a pin of the next round:
/// `policy_stay_name_target_binds_using_declarations`); an operator's. `using enum` introduces no
/// designator: `stay legacy::Red` names nothing and fails closed.
#[test]
fn fold_name_target_using_declarations() {
    let fx = Fixture::build(
        "pb_using_declarations",
        &[
            (
                "d.h",
                "namespace dep { inline int f(double) { return 1; } inline int g(double) { return 1; }\n\
                 struct O {}; inline int operator<<(O, int) { return 7; } enum class E { Red = 5 };\n\
                 inline int operator>>(O, int) { return 8; }\n\
                 inline int h(double) { return 2; } }\n",
            ),
            (
                "h.h",
                "#include \"d.h\"\n\
                 namespace legacy {\n\
                 using dep::g; inline int g(int) { return 0; }\n\
                 using dep::f, dep::h;\n\
                 using dep::operator<<;\n\
                 using dep::operator>>;\n\
                 using enum dep::E;\n\
                 inline namespace v1 { using dep::g; }\n\
                 }\n",
            ),
            (
                "a.cpp",
                "#include \"h.h\"\nint call() { return legacy::g(1) + legacy::g(1.5) + legacy::f(1.5)\n\
                 + legacy::h(1.5) + (dep::O{} << 1) + (dep::O{} >> 1) + int(legacy::Red); }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );
    let run = |pol: &str| {
        let mut opts = fx.opts();
        opts.policy = Policy::parse(pol).unwrap();
        fx.fold_with(&mut opts)
    };
    let bound = |pol: &str| {
        let out = run(pol).unwrap_or_else(|e| panic!("{pol}: {e:?}"));
        assert_eq!(out.bindings.len(), 1, "{pol}");
        (out.bindings[0].form, out.bindings[0].units.clone())
    };
    // `legacy::g`: the using-declaration, `g(int)` and the inline namespace's
    // using-declaration (its rendering with `v1` elided).
    let (form, g) = bound("stay legacy::g\n");
    assert_eq!((form, g.len()), (PolicyTargetForm::Name, 3), "{g:?}");
    // `legacy::v1::g`: the inline namespace's using-declaration alone, one of them.
    let (form, v1) = bound("stay legacy::v1::g\n");
    assert_eq!((form, v1.len()), (PolicyTargetForm::Name, 1));
    assert!(g.contains(&v1[0]), "{g:?} {v1:?}");
    // Each declarator of `using dep::f, dep::h;`: its own unit, by its own name.
    let (form, f) = bound("stay legacy::f\n");
    assert_eq!((form, f.len()), (PolicyTargetForm::Name, 1));
    let (form, h) = bound("stay legacy::h\n");
    assert_eq!((form, h.len()), (PolicyTargetForm::Name, 1));
    assert_ne!(f, h);
    let (form, shl) = bound("stay legacy::operator<<\n");
    assert_eq!((form, shl.len()), (PolicyTargetForm::Name, 1));
    // A spelling that ends in `>` (its label `legacy::<using dep::operator>>>` read back
    // would lose it).
    let (form, shr) = bound("stay legacy::operator>>\n");
    assert_eq!((form, shr.len()), (PolicyTargetForm::Name, 1));
    assert_ne!(shl, shr);
    // The fold's label of a using-declaration is Kiln's display name (`legacy::g`, the
    // name step's), not `slip units`' `legacy::<using dep::g>` (the harness's label arm,
    // ledger row 83): that names nothing here, and fails closed.
    let err = run("stay legacy::<using dep::g>\n").unwrap_err();
    assert!(matches!(err, FoldError::PolicyNamesNothing { .. }), "{err:?}");
    // `using enum`: no designator; `legacy::Red` names nothing.
    let err = run("stay legacy::Red\n").unwrap_err();
    assert!(matches!(err, FoldError::PolicyNamesNothing { .. }), "{err:?}");
}

/// Row 100 (`224r` §1.3 & §6): hidden friend (`how == FriendFirst`) binds by name target
/// `stay legacy::tget` and keeps the class that physically writes its definition.
#[test]
fn fold_name_target_hidden_friend() {
    let fx = Fixture::build(
        "wp224_row100_hidden_friend",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 struct Box {\n\
                   int v;\n\
                   friend int tget(Box b) { return b.v; }\n\
                 };\n\
                 }\n",
            ),
            ("a.cpp", "#include \"h.h\"\nint call() { return tget(legacy::Box{5}); }\n"),
        ],
        &[("a.cpp", &[])],
    );
    let k_box = fx.key_named("legacy::Box");
    let mut opts = fx.opts();
    opts.policy = Policy::parse("stay legacy::tget\n").unwrap();
    let out = fx.fold_with(&mut opts).unwrap();
    assert_eq!(out.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out.bindings[0].units.len(), 1);
    assert_eq!(out.stay_set.get(&k_box), Some([StayReason::PhysicalFriend].as_slice()));
}

/// Row 100 (`224r` §1.2 row 7 & §6): unnamed class named by typedef (`typedef struct {} TdS;`)
/// and unnamed class named by declarator (`struct {} obj;`) both get `Designator`s under their
/// naming identifier.
#[test]
fn fold_name_target_unnamed_class_by_typedef() {
    let fx = Fixture::build(
        "wp224_row100_unnamed_typedef",
        &[
            (
                "h.h",
                "namespace legacy {\n\
                 typedef struct { int v; } TdS;\n\
                 inline struct { int w; } obj{7};\n\
                 }\n",
            ),
            (
                "a.cpp",
                "#include \"h.h\"\nint call(legacy::TdS s) { return s.v + legacy::obj.w; }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );

    let mut opts_td = fx.opts();
    opts_td.policy = Policy::parse("stay legacy::TdS\n").unwrap();
    let out_td = fx.fold_with(&mut opts_td).unwrap();
    assert_eq!(out_td.bindings[0].form, PolicyTargetForm::Name);
    assert!(!out_td.bindings[0].units.is_empty());

    let mut opts_obj = fx.opts();
    opts_obj.policy = Policy::parse("stay legacy::obj\n").unwrap();
    let out_obj = fx.fold_with(&mut opts_obj).unwrap();
    assert_eq!(out_obj.bindings[0].form, PolicyTargetForm::Name);
    assert!(!out_obj.bindings[0].units.is_empty());
}

/// Bug-class variants (name structure re-derived from printed text; verified with `clang++-19`):
/// - `operator>>` vs `operator> <(anonymous namespace)::AnonX>` (mirror of F1);
/// - `operator<=` alongside `operator<` and `operator<<`;
/// - non-type template args with `<>` (`call_op<&operator<>`) and `'('` (`f_paren<'('>`);
/// - overloaded literal operator `operator""_km`;
/// - `inline namespace {}` (inline unnamed namespace is NEVER elided — kills D4 end-to-end).
#[test]
fn fold_wp224_bug_class_variants_operators_nontype_args_and_inline_anon() {
    let fx = Fixture::build(
        "wp224_bug_class_variants",
        &[
            (
                "h.h",
                "namespace { struct AnonX {}; }\n\
                 namespace legacy {\n\
                 struct Tag {};\n\
                 inline int operator<<(Tag, Tag) { return 1; }\n\
                 inline int operator>>(Tag, Tag) { return 2; }\n\
                 inline bool operator<=(Tag, Tag) { return true; }\n\
                 inline bool operator<(Tag, Tag) { return false; }\n\
                 template <class T> bool operator<(T, T) { return false; }\n\
                 template <> inline bool operator< <::AnonX>(::AnonX, ::AnonX) { return true; }\n\
                 template <class T> bool operator>(T, T) { return false; }\n\
                 template <> inline bool operator> <::AnonX>(::AnonX, ::AnonX) { return true; }\n\
                 template <auto F> int call_op(int) { return 0; }\n\
                 template <> inline int call_op<static_cast<bool(*)(Tag, Tag)>(&operator<)>(int) { return 1; }\n\
                 template <char C> int f_paren(int) { return 0; }\n\
                 template <> inline int f_paren<'('>(int) { return 1; }\n\
                 inline unsigned long long operator\"\"_km(unsigned long long v) { return v; }\n\
                 inline long double operator\"\"_km(long double v) { return v; }\n\
                 inline namespace { inline int inl_anon_fn() { return 7; } }\n\
                 }\n",
            ),
            (
                "a.cpp",
                "#include \"h.h\"\n\
                 int call() {\n\
                   ::AnonX x;\n\
                   legacy::Tag t;\n\
                   return legacy::operator<<(t, t) + legacy::operator>>(t, t)\n\
                        + legacy::operator<(x, x) + legacy::operator>(x, x) + (t <= t)\n\
                        + legacy::call_op<static_cast<bool(*)(legacy::Tag, legacy::Tag)>(&legacy::operator<)>(0)\n\
                        + legacy::f_paren<'('>(0)\n\
                        + static_cast<int>(legacy::operator\"\"_km(1ULL))\n\
                        + static_cast<int>(legacy::operator\"\"_km(1.0L))\n\
                        + legacy::inl_anon_fn();\n\
                 }\n",
            ),
        ],
        &[("a.cpp", &[])],
    );

    let run = |pol: &str| {
        let mut opts = fx.opts();
        opts.policy = Policy::parse(pol).unwrap();
        fx.fold_with(&mut opts)
    };

    // `operator>>` binds ONLY the 1 `operator>>` (never `operator> <AnonX>`).
    let out_shr = run("stay legacy::operator>>\n").unwrap();
    assert_eq!(out_shr.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out_shr.bindings[0].units.len(), 1);

    // `operator>` binds the template + explicit spec (2 units).
    let out_gt = run("stay legacy::operator>\n").unwrap();
    assert_eq!(out_gt.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out_gt.bindings[0].units.len(), 2);

    // `operator<=` binds ONLY the 1 `operator<=`.
    let out_le = run("stay legacy::operator<=\n").unwrap();
    assert_eq!(out_le.bindings[0].units.len(), 1);

    // `operator<` binds non-template overload + template + explicit spec (3 units).
    let out_lt = run("stay legacy::operator<\n").unwrap();
    assert_eq!(out_lt.bindings[0].units.len(), 3);

    // `call_op` binds template + spec (2 units); `f_paren` binds template + spec (2 units).
    let out_call = run("stay legacy::call_op\n").unwrap();
    assert_eq!(out_call.bindings[0].units.len(), 2);
    let out_paren = run("stay legacy::f_paren\n").unwrap();
    assert_eq!(out_paren.bindings[0].units.len(), 2);
    let out_paren_lbl = run("stay legacy::f_paren<'('>(int)\n").unwrap();
    assert_eq!(out_paren_lbl.bindings[0].form, PolicyTargetForm::Label);
    assert_eq!(out_paren_lbl.bindings[0].units.len(), 1);

    // `operator""_km` binds both literal operator overloads (2 units).
    let out_lit = run("stay legacy::operator\"\"_km\n").unwrap();
    assert_eq!(out_lit.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out_lit.bindings[0].units.len(), 2);

    // `inline namespace {}` is unnamed -> NEVER elided (kills D4 end-to-end).
    let out_anon = run("stay legacy::(anonymous namespace)::inl_anon_fn\n").unwrap();
    assert_eq!(out_anon.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out_anon.bindings[0].units.len(), 1);
    let err_elided = run("stay legacy::inl_anon_fn\n").unwrap_err();
    assert!(matches!(err_elided, FoldError::PolicyNamesNothing { .. }), "{err_elided:?}");
}

/// WP-224 closing SF (ruling 2): `inline namespace legacy { namespace { int ax(int); } }`
/// qualifies its interim label from `Designator` fields ONLY (prepending ONLY the leading
/// elidable inline segment `legacy::`, NEVER `legacy::(anonymous)::(anonymous namespace)::`).
#[test]
fn fold_label_inline_root_unnamed_ns_tu_local() {
    let fx = Fixture::build(
        "wp224_label_inline_root_unnamed_ns",
        &[(
            "a.cpp",
            "inline namespace legacy {\n\
             namespace { int ax(int x) { return x; } }\n\
             }\n\
             int use() { return ax(1); }\n",
        )],
        &[("a.cpp", &[])],
    );
    let run = |pol: &str| {
        let mut opts = fx.opts();
        opts.policy = Policy::parse(pol).unwrap();
        fx.fold_with(&mut opts)
    };

    // Clean label binds the TU-local unit without any double prefix.
    let out = run("stay legacy::(anonymous namespace)::ax(int)\n").unwrap();
    assert_eq!(out.bindings[0].form, PolicyTargetForm::Label);
    assert_eq!(out.bindings[0].units.len(), 1);

    // The old double-prefixed label MUST NOT match.
    let err_double = run("stay legacy::(anonymous)::(anonymous namespace)::ax(int)\n").unwrap_err();
    assert!(matches!(err_double, FoldError::PolicyNamesNothing { .. }), "{err_double:?}");

    // Name targets bind both with and without the elidable inline root.
    let out_name_full = run("stay legacy::(anonymous namespace)::ax\n").unwrap();
    assert_eq!(out_name_full.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out_name_full.bindings[0].units, out.bindings[0].units);
    let out_name_elided = run("stay (anonymous namespace)::ax\n").unwrap();
    assert_eq!(out_name_elided.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out_name_elided.bindings[0].units, out.bindings[0].units);
}

/// WP-224 closing SF variant 1: unnamed namespace inside a non-inline namespace inside an
/// inline root (`inline namespace legacy { namespace sub { namespace { int f(int); } } }`).
#[test]
fn fold_label_inline_root_non_inline_sub_unnamed_ns() {
    let fx = Fixture::build(
        "wp224_label_inline_root_sub_unnamed_ns",
        &[(
            "a.cpp",
            "inline namespace legacy {\n\
             namespace sub {\n\
             namespace { int f(int x) { return x; } }\n\
             }\n\
             }\n\
             int use() { return sub::f(1); }\n",
        )],
        &[("a.cpp", &[])],
    );
    let run = |pol: &str| {
        let mut opts = fx.opts();
        opts.policy = Policy::parse(pol).unwrap();
        fx.fold_with(&mut opts)
    };

    // First non-elidable segment is `sub` (non-inline), so Kiln prints
    // `sub::(anonymous namespace)::f(int)` and no extra prefix is prepended.
    let out = run("stay sub::(anonymous namespace)::f(int)\n").unwrap();
    assert_eq!(out.bindings[0].form, PolicyTargetForm::Label);
    assert_eq!(out.bindings[0].units.len(), 1);

    for bad in [
        "stay legacy::sub::(anonymous)::(anonymous namespace)::f(int)\n",
        "stay legacy::(anonymous)::(anonymous namespace)::f(int)\n",
    ] {
        let err = run(bad).unwrap_err();
        assert!(matches!(err, FoldError::PolicyNamesNothing { .. }), "{bad}: {err:?}");
    }

    // Name targets bind both with and without the elidable inline root `legacy`.
    let out_name = run("stay legacy::sub::(anonymous namespace)::f\n").unwrap();
    assert_eq!(out_name.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out_name.bindings[0].units, out.bindings[0].units);
    let out_name_elided = run("stay sub::(anonymous namespace)::f\n").unwrap();
    assert_eq!(out_name_elided.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out_name_elided.bindings[0].units, out.bindings[0].units);
}

/// WP-224 closing SF variant 2: two nested unnamed namespaces inside an inline root
/// (`inline namespace legacy { namespace { namespace { int g(int); } } }`).
#[test]
fn fold_label_inline_root_double_unnamed_ns() {
    let fx = Fixture::build(
        "wp224_label_inline_root_double_unnamed_ns",
        &[(
            "a.cpp",
            "inline namespace legacy {\n\
             namespace { namespace { int g(int x) { return x; } } }\n\
             }\n\
             int use() { return g(1); }\n",
        )],
        &[("a.cpp", &[])],
    );
    let run = |pol: &str| {
        let mut opts = fx.opts();
        opts.policy = Policy::parse(pol).unwrap();
        fx.fold_with(&mut opts)
    };

    // Prepends ONLY the leading elidable `legacy::` (never `(anonymous)::` once or twice).
    let out = run("stay legacy::(anonymous namespace)::(anonymous namespace)::g(int)\n").unwrap();
    assert_eq!(out.bindings[0].form, PolicyTargetForm::Label);
    assert_eq!(out.bindings[0].units.len(), 1);

    for bad in [
        "stay legacy::(anonymous)::(anonymous)::(anonymous namespace)::(anonymous namespace)::g(int)\n",
        "stay legacy::(anonymous)::(anonymous namespace)::(anonymous namespace)::g(int)\n",
    ] {
        let err = run(bad).unwrap_err();
        assert!(matches!(err, FoldError::PolicyNamesNothing { .. }), "{bad}: {err:?}");
    }

    // Name targets bind both with and without `legacy::`.
    let out_name = run("stay legacy::(anonymous namespace)::(anonymous namespace)::g\n").unwrap();
    assert_eq!(out_name.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out_name.bindings[0].units, out.bindings[0].units);
    let out_name_elided = run("stay (anonymous namespace)::(anonymous namespace)::g\n").unwrap();
    assert_eq!(out_name_elided.bindings[0].form, PolicyTargetForm::Name);
    assert_eq!(out_name_elided.bindings[0].units, out.bindings[0].units);
}

/// WP-237 FR1 (F3 — kills Mutant M4 on `survey_pp.rs:161`, `survey_pp.rs:369`, and
/// `members.rs:1884`): when ONLY a `-include`d file `#define`s macros (which Kiln WP-3971
/// tags `DefSource::ForcedInclude`, where `is_file() == true` and `!= DefSource::File`),
/// relocate must still record:
/// 1. `MacroNamesFact` for the expanded macro naming `legacy` (`survey_pp.rs:161`),
/// 2. `UncoveredCause::UnexpandedMacro` for the unexpanded macro (`survey_pp.rs:369`), and
/// 3. `BarrierKind::Directive` on the `legacy` opening around `#define` (`members.rs:1884`).
#[test]
fn wp237_fr1_forced_include_define_and_unexpanded_macro_seen() {
    let fx = Fixture::build(
        "wp237_fr1_forced_include_define",
        &[
            (
                "forced_def.h",
                "namespace legacy {\n\
                 struct A {};\n\
                 #define FORCED_USE_A() legacy::A\n\
                 #define FORCED_UNEXPANDED legacy::A\n\
                 struct B {};\n\
                 }\n",
            ),
            ("a.cpp", "FORCED_USE_A() x;\nlegacy::B y;\n"),
        ],
        &[("a.cpp", &["-include", "forced_def.h"])],
    );

    let forced_path = fx.path("forced_def.h");
    let obs = &fx.extracted[0];
    let (blob, _) = obs
        .blobs
        .values()
        .find(|(b, _)| b.file == forced_path)
        .expect("forced_def.h must produce a fact blob");

    // 1. `survey_pp.rs:161` (`MacroNamesFact`).
    let macro_payload = blob
        .row(FACT_KIND_MACRO_NAMES)
        .expect("forced_def.h must emit FACT_KIND_MACRO_NAMES for FORCED_USE_A");
    let macro_fact = MacroNamesFact::from_bytes(macro_payload).unwrap();
    let names: Vec<&[u8]> = macro_fact.macros.iter().map(|m| m.name.as_slice()).collect();
    assert!(
        names.contains(&b"FORCED_USE_A".as_slice()),
        "FORCED_USE_A missing from MacroNamesFact: {names:?}"
    );

    // 2. `survey_pp.rs:369` (`UncoveredCause::UnexpandedMacro`).
    let uncov_payload =
        blob.row(FACT_KIND_UNCOVERED).expect("forced_def.h must emit FACT_KIND_UNCOVERED");
    let uncov_fact = UncoveredFact::from_bytes(uncov_payload).unwrap();
    assert!(
        uncov_fact.ranges.iter().any(|r| r.cause == UncoveredCause::UnexpandedMacro),
        "FORCED_UNEXPANDED missing UncoveredCause::UnexpandedMacro: {:?}",
        uncov_fact.ranges
    );

    // 3. `members.rs:1884` (`BarrierKind::Directive` for `#define`).
    let mem_payload =
        blob.row(FACT_KIND_MEMBERS).expect("forced_def.h must emit FACT_KIND_MEMBERS");
    let mem_fact = MembersFact::from_bytes(mem_payload).unwrap();
    assert_eq!(mem_fact.openings.len(), 1);
    assert!(
        mem_fact.openings[0].barriers.iter().any(|b| b.kind == BarrierKind::Directive),
        "forced_def.h opening missing BarrierKind::Directive for #define: {:?}",
        mem_fact.openings[0].barriers
    );
}

/// WP-237 FR1 (F3 — kills Mutant M4 on `members.rs:1895` and `members.rs:1873`):
/// when ONLY a `-include`d file contains a `#undef` (first opening, no `#define`) and a
/// nested `#include` (second opening), relocate must still record `BarrierKind::Directive`
/// for the `#undef` and `BarrierKind::Include` for the `#include`.
#[test]
fn wp237_fr1_forced_include_undef_and_include_barriers_seen() {
    let fx = Fixture::build(
        "wp237_fr1_forced_include_undef_inc",
        &[
            ("inner.h", "struct Inner {};\n"),
            (
                "forced_ui.h",
                "namespace legacy {\n\
                 struct U1 {};\n\
                 #undef EXT_FLAG\n\
                 struct U2 {};\n\
                 }\n\
                 namespace legacy {\n\
                 struct I1 {};\n\
                 #include \"inner.h\"\n\
                 struct I2 {};\n\
                 }\n",
            ),
            (
                "a.cpp",
                "legacy::U1 u1;\nlegacy::U2 u2;\nlegacy::I1 i1;\nlegacy::I2 i2;\nlegacy::Inner in_v;\n",
            ),
        ],
        &[("a.cpp", &["-DEXT_FLAG=1", "-include", "forced_ui.h"])],
    );

    let forced_path = fx.path("forced_ui.h");
    let obs = &fx.extracted[0];
    let (blob, _) = obs
        .blobs
        .values()
        .find(|(b, _)| b.file == forced_path)
        .expect("forced_ui.h must produce a fact blob");
    let mem_payload = blob.row(FACT_KIND_MEMBERS).expect("forced_ui.h must emit FACT_KIND_MEMBERS");
    let mem_fact = MembersFact::from_bytes(mem_payload).unwrap();
    assert_eq!(mem_fact.openings.len(), 2, "expected two legacy openings in forced_ui.h");

    // First opening: `#undef EXT_FLAG` only (`members.rs:1895`).
    assert!(
        mem_fact.openings[0].barriers.iter().any(|b| b.kind == BarrierKind::Directive),
        "forced_ui.h opening 0 missing BarrierKind::Directive for #undef: {:?}",
        mem_fact.openings[0].barriers
    );

    // Second opening: `#include "inner.h"` only (`members.rs:1873`).
    assert!(
        mem_fact.openings[1].barriers.iter().any(|b| b.kind == BarrierKind::Include),
        "forced_ui.h opening 1 missing BarrierKind::Include for #include: {:?}",
        mem_fact.openings[1].barriers
    );
}

#[test]
fn wp430_macro_written_lookup_declarations_keep_their_macro_barrier() {
    for (tag, declaration, use_) in
        [("alias", "namespace d2 = detail;", "d2::f()"), ("using-decl", "using detail::f;", "f()")]
    {
        let source = format!(
            "namespace detail {{ int f() {{ return 100; }} }}\n\
             #define ALIAS {declaration}\n\
             namespace legacy {{\n\
             namespace detail {{ int f() {{ return 3; }} }}\n\
             ALIAS\n\
             int hold() {{ return {use_} + 4; }}\n\
             int move_me() {{ return 3; }}\n}}\n"
        );
        let fx = Fixture::build(tag, &[("a.cpp", &source)], &[("a.cpp", &[])]);
        let members = fx.extracted[0]
            .blobs
            .values()
            .find(|(blob, _)| blob.file == fx.path("a.cpp"))
            .and_then(|(blob, _)| blob.row(FACT_KIND_MEMBERS))
            .map(|row| MembersFact::from_bytes(row).unwrap())
            .expect("members of legacy");
        let lo = (source.find("\nALIAS\n").unwrap() + 1) as u64;
        let hi = lo + "ALIAS".len() as u64;
        assert!(
            members.openings.iter().flat_map(|opening| &opening.barriers).any(|barrier| {
                (barrier.lo, barrier.hi, barrier.kind) == (lo, hi, BarrierKind::MacroExpansion)
            }),
            "{tag}: {:?}",
            members.openings
        );
    }
}

/// Check the exact retained source selected by the fold.
#[track_caller]
fn assert_run_texts(fx: &Fixture, file: &str, block: &BlockDecision, expected: &[&str]) {
    assert!(block.refusals.is_empty(), "{:?}", block.refusals);
    let source = &fx.files_map[&fx.path(file)];
    let texts: Vec<_> = block
        .runs
        .iter()
        .map(|run| std::str::from_utf8(&source[run.lo as usize..run.hi as usize]).unwrap().trim())
        .collect();
    assert_eq!(texts, expected);
}

/// WP-252 (design 195-Ka §2.2, rule H-F): this suite folds `Wired`. A stayer in a refused
/// member span (`include_split`, `macro_body`) or in a refused block has no run, so its
/// root `b` also refuses `stay_not_honoured` at its own extent, pinning `hf_pins` (its
/// subtree movers across every view), beside what it refused before. Asserts that and
/// returns the other refusals, in order.
#[track_caller]
fn beside_hf(b: &BlockDecision, hf_pins: &[Digest]) -> Vec<BlockRefusal> {
    let (hf, other): (Vec<BlockRefusal>, Vec<BlockRefusal>) =
        b.refusals.iter().cloned().partition(|r| r.kind == BlockRefusalKind::StayNotHonoured);
    assert_eq!(hf.len(), 1, "one stay_not_honoured: {:?}", b.refusals);
    assert_eq!((hf[0].lo, hf[0].hi), (b.open_offset, b.close_offset), "{:?}", b.refusals);
    assert_eq!(hf[0].pins, hf_pins, "{:?}", b.refusals);
    assert!(b.runs.is_empty(), "a refused root has no runs: {:?}", b.runs);
    other
}

// ===========================================================================
// WP-254 (195-Ka A3, OWN-G): generated headers, unlisted declaring files, S1g
// ===========================================================================

fn own_g_counter(out: &FoldOutput, name: &str) -> Option<u64> {
    out.counters.iter().find(|c| c.name == name).map(|c| c.value)
}

fn own_g_reasons<'a>(out: &'a FoldOutput, key: &Digest) -> Option<&'a [StayReason]> {
    out.stay_set.entries.iter().find(|e| e.key == *key).map(|e| e.reasons.as_slice())
}

impl Fixture {
    fn build_with_ownership(
        name: &str,
        files: &[(&str, &str)],
        observers: &[(&str, &[&str])],
        owned_dirs: &[&str],
        readonly_dirs: &[&str],
        rebuilt_dirs: &[&str],
    ) -> Fixture {
        let owned_files: Vec<(&str, &[u8])> =
            files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
        let tree_parent =
            case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
        let tree = Tree::new(&tree_parent, name, &owned_files).expect("create tree");
        let root_str = tree.root().to_string_lossy().into_owned();
        let resolve = |dirs: &[&str]| -> Vec<Vec<u8>> {
            let mut v: Vec<Vec<u8>> = dirs
                .iter()
                .map(|d| {
                    if *d == "." {
                        root_str.as_bytes().to_vec()
                    } else {
                        format!("{root_str}/{d}").into_bytes()
                    }
                })
                .collect();
            v.sort();
            v.dedup();
            v
        };
        let ownership = Ownership {
            owned: resolve(owned_dirs),
            readonly: resolve(readonly_dirs),
            rebuilt: resolve(rebuilt_dirs),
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
            let (mut shard, obs_facts) = extract_observer(&obs, &r, &ownership);
            let obs_facts = obs_facts.expect("extract_facts succeeded");
            let facts_section = publish_facts(&obs_facts, &mut store).expect("publish_facts");
            shard.facts = Some(facts_section);
            let shard_bytes = shard.to_bytes();
            shard_items.push((obs.id, format!("{root_str}/{main}"), shard_bytes));
            extracted.push(obs_facts);
        }

        Fixture {
            tree,
            store,
            shards: BuiltShards { items: shard_items },
            files_map,
            extracted,
            ownership,
            _tree_parent: tree_parent,
        }
    }

    fn plan_observer(
        &self,
        main: &str,
        extra_args: &[&str],
        basis: &slip_model::migrate::BasisRoot,
        parts: &BTreeMap<Digest, Vec<u8>>,
    ) -> Result<slip_refactor::relocate::MigratePlan, String> {
        let obs = self.tree.observer(main, "c++20", extra_args);
        let own = self.ownership.clone();
        let r = rule();
        let req_id = slip_model::hash::content_digest(b"own-g-plan");
        let basis_c = basis.clone();
        let parts_c = parts.clone();
        std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.odr_uses = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    let sites = slip_kiln::sites::Sites::new(unit, &own);
                    let fref = |f: FileId| sites.file_ref(f);
                    slip_refactor::relocate::plan_unit(
                        unit, &r, &own, req_id, &basis_c, &parts_c, &fref, &sp,
                    )
                })
            })
            .unwrap()
            .join()
            .unwrap()
            .expect("parse_observer_with")
            .1
            .expect("unit callback")
    }
}

/// Design 195-Ka §11 A3: a file in none of `--owned`, `--readonly`, `--rebuilt` that declares
/// an entity under `--from` is an input error naming the file.
#[test]
fn own_g_unlisted_file_declaring_under_root_is_input_error() {
    let fx = Fixture::build_with_ownership(
        "own_g_unlisted_err",
        &[
            ("build/abi-breaking.h", "namespace legacy { extern int DisableABI; }\n"),
            (
                "src/a.cpp",
                "#include \"build/abi-breaking.h\"\nnamespace legacy { int DisableABI = 0; }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &[],
        &[],
    );
    let err = fx.fold_with(&mut fx.opts()).unwrap_err();
    let expected = fx.path("build/abi-breaking.h");
    assert!(
        matches!(&err, FoldError::UnlistedDeclaringFiles { files } if files == &vec![expected]),
        "expected UnlistedDeclaringFiles for build/abi-breaking.h, got: {err}"
    );
    assert!(err.to_string().contains("build/abi-breaking.h"), "{err}");
}

/// Design 195-Ka §11 A3: `--unlisted-readonly` restores the old default and lists the file in
/// `unlisted_root_files`, making its entities S1 dependency stayers.
#[test]
fn own_g_unlisted_readonly_flag_restores() {
    let fx = Fixture::build_with_ownership(
        "own_g_unlisted_ro",
        &[
            ("build/abi-breaking.h", "namespace legacy { extern int DisableABI; }\n"),
            (
                "src/a.cpp",
                "#include \"build/abi-breaking.h\"\nnamespace legacy { int DisableABI = 0; }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &[],
        &[],
    );
    let mut opts = fx.opts();
    opts.unlisted_readonly = true;
    let out = fx.fold_with(&mut opts).expect("fold succeeds with --unlisted-readonly");
    assert_eq!(out.unlisted_root_files, vec![fx.path("build/abi-breaking.h")]);
    assert_eq!(own_g_counter(&out, "m4.fold.unlisted_root_files"), Some(1));
    let k = fx.key_named("legacy::DisableABI");
    assert_eq!(own_g_reasons(&out, &k), Some(&[StayReason::S1Dependency][..]));
}

/// Design 195-Ka §11 A3: a file explicitly listed in `--readonly` declaring under `--from`
/// succeeds with `unlisted_root_files` empty and S1 dependency stay reasons (not S1g).
#[test]
fn own_g_listed_readonly_is_s1() {
    let fx = Fixture::build_with_ownership(
        "own_g_listed_ro",
        &[
            ("dep/third.h", "namespace legacy { extern int ThirdParty; }\n"),
            ("src/a.cpp", "#include \"dep/third.h\"\nint use() { return legacy::ThirdParty; }\n"),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &["dep"],
        &[],
    );
    let out = fx.fold_default();
    assert!(out.unlisted_root_files.is_empty());
    assert_eq!(own_g_counter(&out, "m4.fold.unlisted_root_files"), Some(0));
    assert_eq!(own_g_counter(&out, "m4.fold.generated_held"), Some(0));
    let k = fx.key_named("legacy::ThirdParty");
    assert_eq!(own_g_reasons(&out, &k), Some(&[StayReason::S1Dependency][..]));
}

/// Design 195-Ka §11 A3: the `abi-breaking.h` shape — rebuilt root opening units stay as `S1g`
/// (not `S1`), exported to `kept`, `ABIBreak.cpp`'s root opening is `AllStayers` (unchanged),
/// and `plan_unit` emits zero edits and zero H-M violations.
#[test]
fn own_g_rebuilt_opening_units_stay_s1g() {
    let fx = Fixture::build_with_ownership(
        "own_g_s1g_abi",
        &[
            (
                "build/abi-breaking.h",
                "namespace legacy {\n\
                 extern int DisableABIBreakingChecks;\n\
                 __attribute__((visibility(\"hidden\"))) inline int *VerifyDisableABIBreakingChecks = &DisableABIBreakingChecks;\n\
                 }\n",
            ),
            (
                "src/ABIBreak.cpp",
                "#include \"build/abi-breaking.h\"\n\
                 namespace legacy {\n\
                 int DisableABIBreakingChecks = 0;\n\
                 }\n",
            ),
        ],
        &[("src/ABIBreak.cpp", &[])],
        &["src"],
        &[],
        &["build"],
    );
    let out = fx.fold_default();
    assert!(out.unlisted_root_files.is_empty());
    assert_eq!(own_g_counter(&out, "m4.fold.unlisted_root_files"), Some(0));
    assert_eq!(own_g_counter(&out, "m4.fold.generated_held"), Some(2));
    let k_disable = fx.key_named("legacy::DisableABIBreakingChecks");
    let k_verify = fx.key_named("legacy::VerifyDisableABIBreakingChecks");
    assert_eq!(own_g_reasons(&out, &k_disable), Some(&[StayReason::S1gGenerated][..]));
    assert_eq!(own_g_reasons(&out, &k_verify), Some(&[StayReason::S1gGenerated][..]));
    assert!(
        !out.stay_set.entries.iter().any(|e| e.reasons.contains(&StayReason::S1Dependency)),
        "expected S1 == 0, got: {:?}",
        out.stay_set.entries
    );
    assert!(out.stay_set.kept.contains(&k_disable), "S1g must be exported in kept");
    assert!(out.stay_set.kept.contains(&k_verify), "S1g must be exported in kept");

    // `src/ABIBreak.cpp`'s opening is `AllStayers` (kept unchanged: only `Keep` claims, no edits).
    let plan = fx
        .plan_observer("src/ABIBreak.cpp", &[], &out.basis, &out.parts_bytes)
        .expect("plan_unit must accept S1g rebuilt root");
    assert!(
        plan.edits.claims.iter().all(|c| c.stance == slip_model::edits::Stance::Keep),
        "expected unchanged post-image (Keep claims only), got: {:?}",
        plan.edits
    );
    assert!(plan.pins.as_deref().unwrap_or(&[]).is_empty());
}

/// Design 195-Ka §11 A3: a rebuilt fragment included inside an owned `--from` opening is NOT
/// held by `S1g` and MOVES with its enclosing owned block (`09` §10 row 1).
#[test]
fn own_g_rebuilt_fragment_in_owned_block_moves() {
    let fx = Fixture::build_with_ownership(
        "own_g_rebuilt_frag",
        &[
            ("gen/frag.inc", "inline int frag_val() { return 42; }\n"),
            (
                "src/a.cpp",
                "namespace legacy {\n#include \"gen/frag.inc\"\n}\nint main() { return 0; }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &[],
        &["gen"],
    );
    let out = fx.fold_default();
    assert!(out.unlisted_root_files.is_empty());
    assert_eq!(own_g_counter(&out, "m4.fold.generated_held"), Some(0));
    let k = fx.key_named("legacy::frag_val");
    assert_eq!(
        own_g_reasons(&out, &k),
        None,
        "rebuilt fragment inside owned block must move (not stay as S1g or S1)"
    );
    // `plan_unit` renames `namespace legacy` in `src/a.cpp` to `acme`.
    let plan = fx
        .plan_observer("src/a.cpp", &[], &out.basis, &out.parts_bytes)
        .expect("plan_unit succeeds");
    assert_eq!(plan.edits.claims.len(), 1, "owned opening must be renamed: {:?}", plan.edits);
    assert!(plan.pins.as_deref().unwrap_or(&[]).is_empty());
}

/// Design 195-Ka §11 A3: H-M checks rebuilt root openings too — a moving unit left in an
/// unedited rebuilt root opening fails `plan_unit` with `h_violation`, whereas holding it as
/// `S1g` passes, and an `extern "C"` declaration in a rebuilt root opening does not false-positive.
#[test]
fn own_g_h_m_checks_rebuilt_roots() {
    let fx = Fixture::build_with_ownership(
        "own_g_hm_rebuilt",
        &[
            (
                "build/gen.h",
                "namespace legacy {\n\
                 int gen_mover();\n\
                 extern \"C\" void c_hook();\n\
                 }\n",
            ),
            (
                "src/a.cpp",
                "#include \"build/gen.h\"\n\
                 namespace legacy {\n\
                 int gen_mover() { return 1; }\n\
                 }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &[],
        &["build"],
    );
    // 1. Under Derived::Unwired (S1g): `gen_mover` stays as S1g, so H-M passes.
    let out_unwired = fx.fold_default();
    let k = fx.key_named("legacy::gen_mover");
    assert_eq!(own_g_reasons(&out_unwired, &k), Some(&[StayReason::S1gGenerated][..]));
    fx.plan_observer("src/a.cpp", &[], &out_unwired.basis, &out_unwired.parts_bytes).expect(
        "S1g satisfies H-M on rebuilt root opening (and extern \"C\" does not false-positive)",
    );

    // 2. Under Derived::Wired: `gen_mover` is NOT held by S1g, so `gen_mover` is a mover in an
    //    unedited rebuilt root opening -> `plan_unit` MUST fail closed with `h_violation`.
    let mut opts_wired =
        FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Unwired, Derived::Wired);
    let out_wired = fx.fold_with(&mut opts_wired).expect("fold under Derived::Wired");
    assert_eq!(own_g_reasons(&out_wired, &k), None, "Wired must not hold gen_mover as S1g");
    let err =
        fx.plan_observer("src/a.cpp", &[], &out_wired.basis, &out_wired.parts_bytes).unwrap_err();
    assert!(
        err.contains("h_violation") && err.contains("rebuilt root opening"),
        "expected H-M h_violation on rebuilt root opening, got: {err}"
    );
}

/// Design 195-Ka §11 A3: longest matching entry wins across `--owned`, `--rebuilt`, `--readonly`:
/// `--owned src --rebuilt build --readonly build/_deps` makes `build/gen.h` `S1g` and
/// `build/_deps/dep.h` `S1`.
#[test]
fn own_g_longest_entry_readonly_inside_rebuilt() {
    let fx = Fixture::build_with_ownership(
        "own_g_longest_match",
        &[
            ("build/gen.h", "namespace legacy { inline int GenVal = 1; }\n"),
            ("build/_deps/dep.h", "namespace legacy { inline int DepVal = 2; }\n"),
            (
                "src/a.cpp",
                "#include \"build/gen.h\"\n\
                 #include \"build/_deps/dep.h\"\n\
                 int f() { return legacy::GenVal + legacy::DepVal; }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &["build/_deps"],
        &["build"],
    );
    let out = fx.fold_default();
    assert!(out.unlisted_root_files.is_empty());
    assert_eq!(own_g_counter(&out, "m4.fold.generated_held"), Some(1));
    let k_gen = fx.key_named("legacy::GenVal");
    let k_dep = fx.key_named("legacy::DepVal");
    assert_eq!(own_g_reasons(&out, &k_gen), Some(&[StayReason::S1gGenerated][..]));
    assert_eq!(own_g_reasons(&out, &k_dep), Some(&[StayReason::S1Dependency][..]));
}

/// Variant probe (bug class): unlisted file declaring only outside `--from`, and unlisted file
/// only referencing `--from`, do NOT trigger `UnlistedDeclaringFiles`.
#[test]
fn own_g_probe_unlisted_outside_from_and_ref_only_allowed() {
    let fx = Fixture::build_with_ownership(
        "own_g_probe_outside",
        &[
            ("ext/other.h", "namespace other { int x = 1; }\n"),
            ("ext/ref_only.h", "inline int call_it() { return legacy::ok(); }\n"),
            (
                "src/a.cpp",
                "#include \"ext/other.h\"\n\
                 namespace legacy { inline int ok() { return other::x; } }\n\
                 #include \"ext/ref_only.h\"\n\
                 int main() { return call_it(); }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &[],
        &[],
    );
    let out = fx.fold_default();
    assert!(out.unlisted_root_files.is_empty());
    assert_eq!(own_g_reasons(&out, &fx.key_named("legacy::ok")), None);
}

/// Variant probe (bug class): entity declared first in a listed `--readonly` header and
/// redeclared in an unlisted header STILL triggers `UnlistedDeclaringFiles` naming the unlisted
/// header (never hidden by `first_read_only`).
#[test]
fn own_g_probe_unlisted_redecl_after_listed_readonly_still_caught() {
    let fx = Fixture::build_with_ownership(
        "own_g_probe_redecl",
        &[
            ("dep/first.h", "namespace legacy { int shared_fn(); }\n"),
            ("extra/second.h", "namespace legacy { int shared_fn(); }\n"),
            (
                "src/a.cpp",
                "#include \"dep/first.h\"\n\
                 #include \"extra/second.h\"\n\
                 int call() { return legacy::shared_fn(); }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &["dep"],
        &[],
    );
    let err = fx.fold_with(&mut fx.opts()).unwrap_err();
    let expected = fx.path("extra/second.h");
    assert!(
        matches!(&err, FoldError::UnlistedDeclaringFiles { files } if files == &vec![expected]),
        "expected UnlistedDeclaringFiles for extra/second.h, got: {err}"
    );
}

/// Variant probe (bug class): sibling directory `build2` is NOT covered by `--rebuilt build`
/// (path component boundary check), so `build2/gen.h` is unlisted -> input error.
#[test]
fn own_g_probe_unlisted_sibling_prefix_build2_is_unlisted() {
    let fx = Fixture::build_with_ownership(
        "own_g_probe_build2",
        &[
            ("build/ok.h", "namespace legacy { extern int OkVal; }\n"),
            ("build2/oops.h", "namespace legacy { extern int OopsVal; }\n"),
            (
                "src/a.cpp",
                "#include \"build/ok.h\"\n\
                 #include \"build2/oops.h\"\n\
                 int f() { return legacy::OkVal + legacy::OopsVal; }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &[],
        &["build"],
    );
    let err = fx.fold_with(&mut fx.opts()).unwrap_err();
    let expected = fx.path("build2/oops.h");
    assert!(
        matches!(&err, FoldError::UnlistedDeclaringFiles { files } if files == &vec![expected]),
        "expected build2/oops.h to be unlisted (not covered by build), got: {err}"
    );
}

/// Variant probe (bug class): dual-declared entity in both `--rebuilt` root opening and `--owned`
/// opening stays as `S1g` regardless of which file declares it first.
#[test]
fn own_g_probe_dual_declared_rebuilt_and_owned_both_orders_stays_s1g() {
    for (tag, main_src) in [
        (
            "rebuilt_first",
            "#include \"build/gen.h\"\n#include \"src/own.h\"\nint f() { return legacy::dual(); }\n",
        ),
        (
            "owned_first",
            "#include \"src/own.h\"\n#include \"build/gen.h\"\nint f() { return legacy::dual(); }\n",
        ),
    ] {
        let fx = Fixture::build_with_ownership(
            &format!("own_g_probe_dual_{tag}"),
            &[
                ("build/gen.h", "namespace legacy { int dual(); }\n"),
                ("src/own.h", "namespace legacy { inline int dual() { return 1; } }\n"),
                ("src/a.cpp", main_src),
            ],
            &[("src/a.cpp", &[])],
            &["src"],
            &[],
            &["build"],
        );
        let out = fx.fold_default();
        let k = fx.key_named("legacy::dual");
        assert_eq!(
            own_g_reasons(&out, &k),
            Some(&[StayReason::S1gGenerated][..]),
            "order {tag}: dual-declared entity must stay as S1g"
        );
        assert!(out.stay_set.kept.contains(&k), "order {tag}: must be exported in kept");
    }
}

/// Variant probe (bug class): nested `namespace inner` inside a rebuilt fragment included in an
/// owned root opening STILL MOVES; TU-local `static` function in a rebuilt root opening stays as
/// `S1g` and is exported in `local_kept`.
#[test]
fn own_g_probe_nested_rebuilt_fragment_and_tu_local_rebuilt_root() {
    let fx = Fixture::build_with_ownership(
        "own_g_probe_nested_and_local",
        &[
            ("gen/nested_frag.inc", "namespace inner { inline int nested_f() { return 7; } }\n"),
            ("gen/local_root.h", "namespace legacy { static int gen_local() { return 9; } }\n"),
            (
                "src/a.cpp",
                "namespace legacy {\n#include \"gen/nested_frag.inc\"\n}\n\
                 #include \"gen/local_root.h\"\n\
                 int use_both() { return legacy::inner::nested_f() + legacy::gen_local(); }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &[],
        &["gen"],
    );
    let out = fx.fold_default();
    let k_nested = fx.key_named("legacy::inner::nested_f");
    let k_local = fx.key_named("legacy::gen_local");
    assert_eq!(
        own_g_reasons(&out, &k_nested),
        None,
        "nested namespace in rebuilt fragment inside owned block must move"
    );
    assert_eq!(
        own_g_reasons(&out, &k_local),
        Some(&[StayReason::S1gGenerated][..]),
        "TU-local entity in rebuilt root opening must stay as S1g"
    );
    assert!(
        out.stay_set.local_kept.iter().any(|l| {
            local_unit_key(&l.key, &l.file) == k_local && l.file == fx.path("gen/local_root.h")
        }),
        "TU-local S1g must be exported in local_kept"
    );
}

/// Variant probe (SF2): `slip_kiln::sites::Sites` classifies a reference written in a
/// `--rebuilt` file as `Reason::Rebuilt` (non-claim on rebuilt references; the class-X
/// refusal with pins belongs to Design 195-Ka K2 / WP-249, not WP-254).
#[test]
fn own_g_probe_sites_classifies_rebuilt_reference_file() {
    let files: Vec<(&str, &[u8])> = vec![
        ("src/api.h", b"namespace legacy { int target(); }\n"),
        ("gen/req.inc", b"inline int call_target() { return legacy::target(); }\n"),
        ("src/a.cpp", b"#include \"src/api.h\"\n#include \"gen/req.inc\"\n"),
    ];
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, "own_g_probe_rebuilt_site", &files).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let own = Ownership {
        owned: vec![format!("{root_str}/src").into_bytes()],
        readonly: Vec::new(),
        rebuilt: vec![format!("{root_str}/gen").into_bytes()],
    };
    let obs = tree.observer("src/a.cpp", "c++20", &[]);
    let (_, reason) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.odr_uses = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                let sites = slip_kiln::sites::Sites::new(unit, &own);
                slip_kiln::written::written_refs(unit).into_iter().find_map(|r| {
                    match sites.name_token(r.name, b"legacy") {
                        slip_kiln::sites::Located::Refused {
                            reason,
                            at: Some((fid, _, _)),
                            ..
                        } if unit.real_path(fid).is_some_and(|p| p.ends_with(b"/gen/req.inc")) => {
                            Some(reason)
                        }
                        _ => None,
                    }
                })
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    let reason = reason.expect("callback").expect("gen/req.inc site");
    assert_eq!(reason, slip_kiln::sites::Reason::Rebuilt);
}

/// WP-254 FR1 (MF2 / kills M9): a qualified TU-scope definition written directly in a
/// `--rebuilt` file (no enclosing `--from` opening: the binding is the qualifier tokens,
/// design 254r B-qual, `Bindings::qualifier_tokens`) must stay as `S1gGenerated` and be exported in `kept`,
/// while unrelated owned entities still move.
#[test]
fn own_g_rebuilt_qualified_definition_at_tu_scope_stays_s1g() {
    let fx = Fixture::build_with_ownership(
        "own_g_mf2_qualdef",
        &[
            ("src/api.h", "#pragma once\nnamespace legacy { int q(); int other(); }\n"),
            ("gen/q.inc", "int legacy::q() { return 1; }\n"),
            (
                "src/a.cpp",
                "#include \"src/api.h\"\n#include \"gen/q.inc\"\n\
                 namespace legacy { int other() { return 2; } }\n\
                 int main() { return legacy::q() + legacy::other(); }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &[],
        &["gen"],
    );
    let out = fx.fold_default();
    let k_q = fx.key_named("legacy::q");
    let k_other = fx.key_named("legacy::other");
    assert_eq!(
        own_g_reasons(&out, &k_q),
        Some(&[StayReason::S1gGenerated][..]),
        "qualified TU-scope def in rebuilt file must stay as S1g"
    );
    assert!(out.stay_set.kept.contains(&k_q), "legacy::q must be exported in kept");
    assert_eq!(own_g_reasons(&out, &k_other), None, "legacy::other must still move");
    assert_eq!(out.counters.iter().find(|c| c.name == "m4.fold.generated_held").unwrap().value, 1);
}

/// WP-254 FR1 (N2), re-decided by design 254r §3.2 (class C, F3): a non-unit entry
/// recorded in `OwnershipFact` (`is_unit == false`, `unit == Some(enclosing_unit)`)
/// inside a `--rebuilt` root opening (here a member template explicit specialisation
/// `KS<int>::mt<int>`) follows its enclosing unit (`KS<int>`, held by `S1g`) by SF-I2's
/// `S7Primary`, and is exported into `StaySetPart.kept` exactly as an owned stayer's
/// non-unit key is: the fold decides nothing about a key; what a non-unit key means is
/// `cover()`'s answer and verify's (`spec/migrate.md` §2.2 bit 5). Kills M15 (a unit-ness
/// gate in the kept export).
#[test]
fn own_g_non_unit_member_in_rebuilt_root_exported_as_owned() {
    let fx = Fixture::build_with_ownership(
        "own_g_n2_non_unit",
        &[
            (
                "gen/ks.h",
                "#pragma once\nnamespace legacy {\n\
                 template <class T> struct KS { template <class U> int mt(U); };\n\
                 template <> struct KS<int> { template <class U> int mt(U); };\n\
                 template <> inline int KS<int>::mt<int>(int) { return 2; }\n\
                 }\n",
            ),
            (
                "src/a.cpp",
                "#include \"gen/ks.h\"\nnamespace legacy { int mv() { return 1; } }\n\
                 int main() { return legacy::KS<int>{}.mt(0) + legacy::mv(); }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &[],
        &["gen"],
    );
    let out = fx.fold_default();
    let k_ks_spec = fx.key_named("legacy::KS<int>");
    let k_mt = fx.key_named("legacy::KS<int>::mt<int>(int)");
    assert_eq!(own_g_reasons(&out, &k_ks_spec), Some(&[StayReason::S1gGenerated][..]));
    assert!(out.stay_set.kept.contains(&k_ks_spec), "enclosing unit KS<int> must be in kept");
    assert_eq!(
        own_g_reasons(&out, &k_mt),
        Some(&[StayReason::S7Primary][..]),
        "non-unit member specialisation KS<int>::mt<int> follows KS<int> via SF-I2 S7Primary (never S1g directly)"
    );
    assert!(
        out.stay_set.kept.contains(&k_mt),
        "a stayer's non-unit key is exported as on the owned path (254r §3.2)"
    );

    // The owned twin: the same text in an owned header whose `KS<int>` is pinned exports
    // the non-unit key the same way.
    let fx = Fixture::build_with_ownership(
        "own_g_n2_non_unit_owned",
        &[
            (
                "src/ks.h",
                "#pragma once\nnamespace legacy {\n\
                 template <class T> struct KS { template <class U> int mt(U); };\n\
                 template <> struct KS<int> { template <class U> int mt(U); };\n\
                 template <> inline int KS<int>::mt<int>(int) { return 2; }\n\
                 }\n",
            ),
            (
                "src/a.cpp",
                "#include \"src/ks.h\"\nnamespace legacy { int mv() { return 1; } }\n\
                 int main() { return legacy::KS<int>{}.mt(0) + legacy::mv(); }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &[],
        &[],
    );
    let k_ks = fx.key_named("legacy::KS");
    let k_ks_spec = fx.key_named("legacy::KS<int>");
    let k_mt = fx.key_named("legacy::KS<int>::mt<int>(int)");
    let mut opts = fx.opts();
    opts.policy = Policy::parse(&format!("stay @{k_ks}\nstay @{k_ks_spec}\n")).unwrap();
    let out = fx.fold_with(&mut opts).expect("fold");
    assert!(out.stay_set.kept.contains(&k_ks_spec), "owned twin: KS<int> pinned and kept");
    assert!(out.stay_set.kept.contains(&k_mt), "owned twin: the non-unit key is exported");
}

/// Design 254r §7.1 (class A; round 2 WA-A, `254r-cxx/c01`): the whole qualified
/// definition `int legacy::q() {…}` is spelled in a rebuilt macro body and expanded in
/// owned code. Its binding tokens (the qualifier) are spelled in the rebuilt file, so
/// `q` is `S1gGenerated` and in `kept`; `mv` moves; the plan of the observer passes H.
/// Under `Derived::Wired` nothing is held. Kills M16 (the binding read at the expansion
/// location, which is owned). From WP-300 the plan wraps `q` in `api.h`. The render (`api.h` split, `gen/m.h` byte-identical) and
/// the verify verdict are `relocate_render`'s
/// `own_g_rebuilt_macro_spelled_qualified_definition_stays_s1g_render`.
#[test]
fn own_g_rebuilt_macro_spelled_qualified_definition_stays_s1g() {
    let fx = Fixture::build_with_ownership(
        "own_g_c01",
        &[
            ("api.h", "#pragma once\nnamespace legacy { int q(); int mv(); }\n"),
            ("gen/m.h", "#pragma once\n#define DEF_Q int legacy::q() { return 1; }\n"),
            (
                "a.cpp",
                "#include \"api.h\"\n#include \"gen/m.h\"\nDEF_Q\n\
                 namespace legacy { int mv() { return 2; } }\n\
                 int main() { return legacy::q() + legacy::mv(); }\n",
            ),
        ],
        &[("a.cpp", &[])],
        &["."],
        &[],
        &["gen"],
    );
    let out = fx.fold_default();
    let k_q = fx.key_named("legacy::q()");
    let k_mv = fx.key_named("legacy::mv()");
    assert_eq!(own_g_reasons(&out, &k_q), Some(&[StayReason::S1gGenerated][..]));
    assert!(out.stay_set.kept.contains(&k_q), "legacy::q() must be exported in kept");
    assert_eq!(own_g_reasons(&out, &k_mv), None, "legacy::mv() must move");
    assert_eq!(out.counters.iter().find(|c| c.name == "m4.fold.generated_held").unwrap().value, 1);
    // `api.h`'s opening is `Mixed`: `q` stays, `mv` moves. Until WP-300 the map
    // renamed it whole, moving `q`'s declaration against its stay, and the
    // requalifier's world failed it closed as a broken basis (RQ-1). From WP-300
    // (194r §2.4) the map wraps `q`'s run: one leading and one trailing half.
    let plan = fx.plan_observer("a.cpp", &[], &out.basis, &out.parts_bytes).expect("plan");
    assert_eq!(plan.edits.insertions.len(), 2, "the run of `q` is wrapped");

    let mut wired = FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Unwired, Derived::Wired);
    let out = fx.fold_with(&mut wired).expect("fold under Derived::Wired");
    assert_eq!(own_g_reasons(&out, &k_q), None, "Wired releases legacy::q()");
}

/// Design 254r §1.4, §7.1 (class A, c11): an opening whose name token is spelled in a
/// rebuilt macro body (`GEN_DECLS`, expanded in owned `a.h`) is a rebuilt root for
/// `plan_blocks`' H-M check as for the ownership fact (one binding function). Under
/// `Unwired` `g` is `S1g` and the plan passes; under `Wired` nothing holds `g`, so the
/// unedited rebuilt root holds a mover and the plan fails closed with `h_violation`
/// naming the rebuilt root opening. (Reading the opening's expansion location, which is
/// owned, would let that mover pass.)
#[test]
fn own_g_rebuilt_macro_spelled_opening_h_check_sees_root() {
    let fx = Fixture::build_with_ownership(
        "own_g_c11_h",
        &[
            (
                "gen/m.h",
                "#pragma once\n#define GEN_DECLS namespace legacy { inline int g() { return 1; } }\n",
            ),
            (
                "a.cpp",
                "#include \"gen/m.h\"\nGEN_DECLS\n\
                 namespace legacy { int mv() { return g(); } }\n\
                 int main() { return legacy::mv(); }\n",
            ),
        ],
        &[("a.cpp", &[])],
        &["."],
        &[],
        &["gen"],
    );
    let out = fx.fold_default();
    let k_g = fx.key_named("legacy::g()");
    assert_eq!(own_g_reasons(&out, &k_g), Some(&[StayReason::S1gGenerated][..]));
    fx.plan_observer("a.cpp", &[], &out.basis, &out.parts_bytes).expect("S1g satisfies H-M");

    let mut wired = FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Unwired, Derived::Wired);
    let out = fx.fold_with(&mut wired).expect("fold under Derived::Wired");
    assert_eq!(own_g_reasons(&out, &k_g), None, "Wired must not hold g");
    let err = fx.plan_observer("a.cpp", &[], &out.basis, &out.parts_bytes).unwrap_err();
    assert!(
        err.contains("h_violation") && err.contains("rebuilt root opening"),
        "expected H-M h_violation on the macro-spelled rebuilt root, got: {err}"
    );
}

/// WP-254 FR1 (N4): a declaration under `--from` in an unlisted file that cannot be keyed
/// (here a constrained template with a lambda in its `requires` clause, which is keyless /
/// indeterminate) is counted in `ObserverFacts.unlisted_unkeyed` rather than silently dropped.
#[test]
fn own_g_unlisted_unkeyed_counter_increments() {
    let fx = Fixture::build_with_ownership(
        "own_g_n4_unlisted_unkeyed",
        &[
            (
                "ext/keyless.h",
                "#pragma once\nnamespace legacy { template <class T> requires ([] { return true; }()) int rf(T x) { return x; } }\n",
            ),
            (
                "src/a.cpp",
                "#include \"ext/keyless.h\"\nnamespace legacy { int own() { return 1; } }\n\
                 int main() { return legacy::rf(1) + legacy::own(); }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &[],
        &[],
    );
    assert!(
        fx.extracted[0].unlisted_unkeyed >= 1,
        "expected unlisted_unkeyed >= 1 for keyless unlisted decl, got {}",
        fx.extracted[0].unlisted_unkeyed
    );
}

/// WP-254 FR1 (N3 / OWN-G2): for a macro-made declaration under `--from`, OWN-G2 names the
/// spelling file (so an unlisted macro-definition header expanded in an owned file is named
/// alongside an unlisted header expanding an owned macro).
#[test]
fn own_g_unlisted_macro_made_decl_names_spelling_file() {
    let fx = Fixture::build_with_ownership(
        "own_g_n3_macro_spelling",
        &[
            (
                "ext/mac.h",
                "#pragma once\n#define DECLARE_IT namespace legacy { int by_macro(); }\n",
            ),
            ("src/own_mac.h", "#pragma once\n#define DECL2 namespace legacy { int m2(); }\n"),
            ("ext/use.h", "#pragma once\n#include \"src/own_mac.h\"\nDECL2\n"),
            (
                "src/a.cpp",
                "#include \"ext/mac.h\"\nDECLARE_IT\n#include \"ext/use.h\"\n\
                 namespace legacy { int by_macro() { return 1; } int m2() { return 2; } }\n",
            ),
        ],
        &[("src/a.cpp", &[])],
        &["src"],
        &[],
        &[],
    );
    let mut opts = fx.opts();
    let err = fx.fold_with(&mut opts).expect_err("unlisted declaring files must fail closed");
    match err {
        FoldError::UnlistedDeclaringFiles { files } => {
            let names: Vec<String> = files
                .iter()
                .map(|f| {
                    let s = String::from_utf8_lossy(f);
                    let root = format!("{}/", fx.tree.root().display());
                    s.trim_start_matches(&root).to_owned()
                })
                .collect();
            assert_eq!(names, vec!["ext/mac.h".to_owned(), "ext/use.h".to_owned()]);
        }
        other => panic!("expected UnlistedDeclaringFiles, got {other:?}"),
    }
}

/// The reproduction of WP-295's D-B (`docs/design/notes/295-repro/src/`): `V` is
/// entirely inline in an owned header. `a.cpp` does not instantiate `V<int>::get()` or
/// `never()`, and `to_address`'s pattern accesses `P.operator->()`, a dependent member
/// access with an operator name. Before WP-295 `a.cpp` recorded the two members
/// declared-only (an uninstantiated member of an implicit instantiation) and the access
/// made its use record incomplete, so `V` stayed (S2). Now every unit that uses such a
/// member emits it from the pattern's body (Kiln's `fn_emission`:
/// `OnUse(ImplicitInstantiation)`), and a dependent access in a pattern is no use: no
/// class stays, with or without the `to_address` line.
#[test]
fn fold_wp295_db_repro_moves() {
    let h = "#pragma once\nnamespace legacy {\ntemplate <class T> struct V {\n  void push(T) {}\n  \
             T get() const { return T(); }\n  void never() {}\n};\nstruct S {\n  \
             template <class T> bool as(T &r) const { r = T(); return true; }\n  \
             int n() const { return 0; }\n};\nstruct P { int q; };\n}\nnamespace legacy {\n\
             template <class T> void destroy(T *p) { p->~T(); }\n}\n";
    let ta = "namespace legacy {\ntemplate <class Ptr> auto to_address(const Ptr &P) \
              { return P.operator->(); }\n}\n";
    let a = "#include \"h.h\"\nint f() { legacy::V<int> v; v.push(1); legacy::S s; int x; \
             s.as(x); legacy::P p{1}; return x + p.q; }\n";
    let b = "#include \"h.h\"\nint g() { legacy::V<int> v; return v.get(); }\n";
    for (tag, h) in [("with_to_address", format!("{h}{ta}")), ("without", h.to_owned())] {
        let files = [("h.h", h.as_str()), ("a.cpp", a), ("b.cpp", b)];
        let obs: &[(&str, &[&str])] = &[("a.cpp", &[]), ("b.cpp", &[])];
        let fx = Fixture::build(&format!("wp295_db_{tag}"), &files, obs);
        let out = fx.fold_default();
        let s2: Vec<_> = out
            .stay_set
            .entries
            .iter()
            .filter(|e| e.reasons.contains(&StayReason::S2DeclaredOnly))
            .collect();
        assert!(s2.is_empty(), "{tag}: {s2:?}");
        let (_x_scratch, _x_tree, facts) =
            try_extract(&format!("wp295_db_{tag}_a"), &files, "a.cpp");
        let facts = facts.unwrap();
        assert!(
            used_rows(&facts).iter().all(|(_, _, incomplete)| !incomplete),
            "{tag}: a dependent access in a pattern makes no use record incomplete: {:?}",
            used_rows(&facts)
        );
    }
}

/// WP-295 B2 (kills the mutant "`subst_failed` ignored"): a silent substitution failure
/// in an owned header (Kiln's `DeclArena::subst_failed`: an invalid declaration made
/// under a SFINAE trap, no error printed) is overload resolution discarding a candidate,
/// not a hole in the translation unit. It leaves the use record complete, so `W`'s
/// declared-only `unused()`, which nothing uses, holds nothing and `W` moves. On LLVM
/// `lib/Support` these made 119 of 151 use records incomplete (`function_ref`'s
/// converting constructor, `raw_ostream`'s `operator<<`, `get_hashable_data`,
/// `StringRef::operator=`). Each variant is one of those shapes.
#[test]
fn fold_wp295_silent_subst_failure_leaves_record_complete() {
    let w = "namespace legacy {\nstruct W { void unused(); int n() const { return 0; } };\n";
    let en = "template <bool B, class T = void> struct enable_if {};\n\
              template <class T> struct enable_if<true, T> { typedef T type; };\n";
    let variants: [(&str, String, &str); 4] = [
        (
            // A trailing return type that fails to substitute (raw_ostream's `operator<<`).
            "return_type",
            format!(
                "{w}template <class T> auto pick(T t) -> decltype(t.x) {{ return t.x; }}\n\
                 inline int pick(...) {{ return 0; }}\n}}\n"
            ),
            "int f() { legacy::W w; return legacy::pick(w) + w.n(); }\n",
        ),
        (
            // `enable_if` in the return type (`get_hashable_data`).
            "enable_if_return",
            format!(
                "{w}{en}template <class T> typename enable_if<sizeof(T) == 1, int>::type \
                 h(T) {{ return 1; }}\ninline int h(long) {{ return 2; }}\n}}\n"
            ),
            "int f() { legacy::W w; return legacy::h(0) + w.n(); }\n",
        ),
        (
            // A constructor template excluded by a defaulted `enable_if` parameter
            // (`function_ref`'s converting constructor).
            "ctor_param",
            format!(
                "{w}{en}struct F {{\n  F(int) {{}}\n  template <class C> F(C &&, typename \
                 enable_if<sizeof(C) == 3>::type * = 0) {{}}\n}};\n\
                 inline int use(F) {{ return 0; }}\n}}\n"
            ),
            "int f() { legacy::W w; return legacy::use(3) + w.n(); }\n",
        ),
        (
            // A member assignment template excluded the same way (`StringRef::operator=`).
            "member_assign",
            format!(
                "{w}{en}struct R {{\n  R &operator=(const R &) = default;\n  template <class T> \
                 typename enable_if<sizeof(T) == 3, R &>::type operator=(T &&) {{ return *this; }}\n}};\n}}\n"
            ),
            "int f() { legacy::W w; legacy::R r, s; r = s; return w.n(); }\n",
        ),
    ];
    // Every variant is checked (a failure names all that fail, not only the first).
    let mut failed = Vec::new();
    for (tag, h, body) in &variants {
        let u = format!("#include \"h.h\"\n{body}");
        let files = [("h.h", h.as_str()), ("u.cpp", u.as_str())];
        let (_x_scratch, _x_tree, f) = try_extract(&format!("wp295_b2_{tag}"), &files, "u.cpp");
        let f = f.unwrap_or_else(|e| panic!("{tag}: {e}"));
        let rows = used_rows(&f);
        let (_fixture, stay) =
            stay_of(&format!("wp295_b2_{tag}_fold"), &files, &[("u.cpp", &[])], "legacy::W");
        if rows.iter().any(|(_, _, incomplete)| *incomplete) || stay.is_some() {
            failed.push(format!("{tag}: rows {rows:?}, W {stay:?}"));
        }
    }
    assert!(
        failed.is_empty(),
        "a silent substitution failure leaves the record complete: {failed:#?}"
    );
}

/// WP-295 B2's control (the guard is no wider than its case): a real invalid declaration
/// in an owned header, one with its error, still makes the use record incomplete (the
/// fold then refuses the observer for its error). Kiln's invariant: without a diagnosed
/// error every invalid declaration is a `subst_failed` one, so no other control exists.
/// Its reach (review of WP-295, N-3): what makes these records incomplete is the unit's
/// error count, the only path left; the separate "invalid owned declaration" flag was
/// redundant under the invariant and is gone (`digest.invalid.unmarked` reports a Kiln
/// breach of it).
#[test]
fn fold_wp295_real_invalid_decl_still_incomplete() {
    for (tag, bad) in [
        ("unknown_type", "int broken(not_a_type_anywhere);\n"),
        ("bad_redecl", "int twice();\nlong twice();\n"),
    ] {
        let h = format!(
            "namespace legacy {{\nstruct W {{ void unused(); int n() const {{ return 0; }} }};\n{bad}}}\n"
        );
        let u = "#include \"h.h\"\nint f() { legacy::W w; return w.n(); }\n";
        let (_x_scratch, _x_tree, f) =
            try_extract(&format!("wp295_b2_control_{tag}"), &[("h.h", &h), ("u.cpp", u)], "u.cpp");
        let f = f.unwrap_or_else(|e| panic!("{tag}: {e}"));
        assert!(used_rows(&f).iter().any(|row| row.2), "{tag}");
    }
}

/// D-B (b) alone (kills the mutant "`incomplete` blankets again"): `W` has a member
/// declared and never defined that nothing uses, which S2 does not hold. A dependent
/// access with an operator name in an uninstantiated pattern is no use: it does not
/// count every declared-only member as used, and `W` moves.
#[test]
fn fold_wp295_dependent_operator_access_is_no_use() {
    let h = "namespace legacy {\nstruct W { void unused(); int n() const { return 0; } };\n\
             template <class Ptr> auto to_address(const Ptr &P) { return P.operator->(); }\n}\n";
    let u = "#include \"h.h\"\nint f() { legacy::W w; return w.n(); }\n";
    let (_fixture, stays) =
        stay_of("wp295_dep_op", &[("h.h", h), ("u.cpp", u)], &[("u.cpp", &[])], "legacy::W");
    assert_eq!(stays, None);
    // Variant: the access is in a member function template of a class template.
    let h = "namespace legacy {\nstruct W { void unused(); int n() const { return 0; } };\n\
             template <class T> struct Q { template <class U> auto get(U &u) \
             { return u.operator[](0) + u.template operator()<T>(); } };\n}\n";
    let u = "#include \"h.h\"\nint f() { legacy::W w; legacy::Q<int> q; (void)q; return w.n(); }\n";
    let (_fixture, stays) =
        stay_of("wp295_dep_op_member", &[("h.h", h), ("u.cpp", u)], &[("u.cpp", &[])], "legacy::W");
    assert_eq!(stays, None);
}

/// D-B (a) alone (kills the mutant "`OnUse(ImplicitInstantiation)` declared-only"): an
/// uninstantiated pattern's dependent access `t.never()` matches every declared-only
/// member named `never` by spelling (an over-pin the scan keeps). `V<int>::never()`,
/// which `u.cpp` does not instantiate, is emitted from its owned pattern by any unit
/// that uses it, so it is not declared only and `V` moves.
#[test]
fn fold_wp295_uninstantiated_member_is_not_declared_only() {
    let h = "namespace legacy {\ntemplate <class T> struct V { int get() { return 1; } void never() {} };\n\
             template <class T> void call(T &t) { t.never(); }\n}\n";
    let u = "#include \"h.h\"\nint f() { legacy::V<int> v; return v.get(); }\n";
    let (_fixture, stays) =
        stay_of("wp295_uninst", &[("h.h", h), ("u.cpp", u)], &[("u.cpp", &[])], "legacy::V");
    assert_eq!(stays, None);
    let (_x_scratch, _x_tree, facts) =
        try_extract("wp295_uninst_x", &[("h.h", h), ("u.cpp", u)], "u.cpp");
    let facts = facts.unwrap();
    assert_eq!(declared_only_members(&facts), 0);
    // A virtual member that `u.cpp` does not instantiate (`V<int>`'s vtable is
    // emitted, with `f`, by every unit that uses it) holds nothing either.
    let h = "namespace legacy {\ntemplate <class T> struct V { virtual int f() { return 1; } int get() { return 2; } };\n}\n";
    let u = "#include \"h.h\"\nint g(legacy::V<int> *v) { return v->get(); }\n";
    let (_fixture, stays) = stay_of(
        "wp295_uninst_virtual",
        &[("h.h", h), ("u.cpp", u)],
        &[("u.cpp", &[])],
        "legacy::V",
    );
    assert_eq!(stays, None);
}

/// The unsound direction, `extern template` (WP-295 D-B; kills the mutant "the
/// `Elsewhere` arm treated as defined"): under an explicit instantiation declaration
/// whose definition is in a library the plan does not rebuild, `V<int>`'s members are
/// `Elsewhere(ExplicitInstDeclaration)`: declared only, used, `V` stays (S2 = 1). With
/// the explicit instantiation definition in the plan, `V` moves.
#[test]
fn fold_wp295_extern_template_variant_stays() {
    let h = "namespace legacy {\ntemplate <class T> struct V { void push(T) {} T get() const { return T(); } \
             void never() {} };\nextern template struct V<int>;\n}\n";
    let u = "#include \"h.h\"\nint f() { legacy::V<int> v; v.push(1); return v.get(); }\n";
    let l = "#include \"h.h\"\ntemplate struct legacy::V<int>;\n";
    let files = [("h.h", h), ("u.cpp", u), ("lib.cpp", l)];
    let (_fixture, stays) = stay_of("wp295_eit", &files, &[("u.cpp", &[])], "legacy::V");
    assert_eq!(stays, Some(vec![StayReason::S2DeclaredOnly]));
    let (_fixture, stays) =
        stay_of("wp295_eit_in_plan", &files, &[("u.cpp", &[]), ("lib.cpp", &[])], "legacy::V");
    assert_eq!(stays, None);
    // The member-level declaration alone, the member not instantiated in `u.cpp`.
    let h =
        "namespace legacy {\ntemplate <class T> struct V { T get() const { return T(); } };\n}\n";
    let u = "#include \"h.h\"\nnamespace legacy { extern template int V<int>::get() const; }\n\
             int f() { legacy::V<int> v; return v.get(); }\n";
    let (_fixture, stays) =
        stay_of("wp295_eit_member", &[("h.h", h), ("u.cpp", u)], &[("u.cpp", &[])], "legacy::V");
    assert_eq!(stays, Some(vec![StayReason::S2DeclaredOnly]));
}

/// The unsound direction, members with no definition the plan moves (WP-295 D-B): a
/// member declared and never defined that is used (non-template and template), an
/// explicit specialization of a member declared in the owned header and defined in a
/// library: each class stays (S2). (`V<int>::g()` of the template case answers
/// `Elsewhere(NoDefinition)`, the explicit specialization is no instantiation.)
#[test]
fn fold_wp295_declared_never_defined_member_stays() {
    for (tag, h, u) in [
        (
            "plain",
            "namespace legacy {\nstruct V { int g(); };\n}\n",
            "#include \"h.h\"\nint f() { legacy::V v; return v.g(); }\n",
        ),
        (
            "template",
            "namespace legacy {\ntemplate <class T> struct V { int g(); };\n}\n",
            "#include \"h.h\"\nint f() { legacy::V<int> v; return v.g(); }\n",
        ),
        (
            "explicit_specialization",
            "namespace legacy {\ntemplate <class T> struct V { int g() { return 1; } };\n\
             template <> int V<int>::g();\n}\n",
            "#include \"h.h\"\nint f() { legacy::V<int> v; return v.g(); }\n",
        ),
    ] {
        let files = [("h.h", h), ("u.cpp", u)];
        let (_fixture, stays) =
            stay_of(&format!("wp295_never_{tag}"), &files, &[("u.cpp", &[])], "legacy::V");
        assert_eq!(stays, Some(vec![StayReason::S2DeclaredOnly]), "{tag}");
    }
}

/// The unsound direction, virtual members (WP-295 D-B): a virtual member whose body is
/// in a file the plan does not rewrite holds its class, used or not: the class's vtable
/// names it. Non-template, and a class template whose pattern's body and explicit
/// instantiation definition are in the library (`B<int>::f()` answers
/// `Elsewhere(NoDefinition)`; the vtable, `OnUse(ImplicitInstantiation)`, names it).
#[test]
fn fold_wp295_virtual_member_defined_unowned_stays() {
    for (tag, h, dep) in [
        (
            "plain",
            "namespace legacy {\nstruct B { virtual int f(); int g() { return 1; } };\n}\n",
            "#include \"../h.h\"\nint legacy::B::f() { return 2; }\n",
        ),
        (
            "template",
            "namespace legacy {\ntemplate <class T> struct B { virtual int f(); int g() { return 1; } };\n}\n",
            "#include \"../h.h\"\ntemplate <class T> int legacy::B<T>::f() { return 2; }\n\
             template struct legacy::B<int>;\n",
        ),
    ] {
        let u = if tag == "plain" {
            "#include \"h.h\"\nint f() { legacy::B b; return b.g(); }\n"
        } else {
            "#include \"h.h\"\nint f() { legacy::B<int> b; return b.g(); }\n"
        };
        let files = [("h.h", h), ("u.cpp", u), ("dep/b.cpp", dep)];
        let (_fixture, stays) =
            stay_of(&format!("wp295_virtual_{tag}"), &files, &[("u.cpp", &[])], "legacy::B");
        assert_eq!(stays, Some(vec![StayReason::S2DeclaredOnly]), "{tag}");
    }
}

/// The unsound direction, W-5 without a use (WP-295 D-B): `a.cpp` sees `TM<int>` and
/// does not use `h()`, so it emits no `h`; `b.cpp` needs `h` from the explicit
/// instantiation definition (member-level `extern template`). `a.cpp` records nothing
/// for `h` (neither declared only nor defined), so `b.cpp`'s record holds `TM`.
#[test]
fn fold_wp295_unused_implicit_member_does_not_provide() {
    let h = "namespace legacy { template <class T> struct TM { int h() { return 1; } int k() { return 2; } }; }\n";
    let a = "#include \"h.h\"\nint fa() { legacy::TM<int> x; return x.k(); }\n";
    let b = "#include \"h.h\"\nnamespace legacy { extern template int TM<int>::h(); }\n\
             int fb() { legacy::TM<int> x; return x.h(); }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let (_fixture, stays) =
        stay_of("wp295_w5_unused", &files, &[("a.cpp", &[]), ("b.cpp", &[])], "legacy::TM");
    assert_eq!(stays, Some(vec![StayReason::S2DeclaredOnly]));
}

// ===========================================================================
// WP-300 W1 (design 194r §2.5, §2.6): the map's one wrap refusal and its pins
// ===========================================================================

/// `out`'s basis with the kind 41 row of `path` edited by `edit` (a broken basis
/// no fold writes): the part re-encoded under its new digest.
fn with_root_movers(
    out: &FoldOutput,
    path: &[u8],
    edit: impl FnOnce(&mut slip_model::migrate::RootMovers),
) -> (slip_model::migrate::BasisRoot, BTreeMap<Digest, Vec<u8>>) {
    use slip_model::migrate::{BASIS_FILE_EXT_ROOT_MOVERS, FileBasisPart, RootMovers};
    let mut basis = out.basis.clone();
    let mut parts = out.parts_bytes.clone();
    let entry = basis.files.iter_mut().find(|f| f.file == path).expect("file part");
    let mut part = FileBasisPart::from_bytes(&parts[&entry.part]).unwrap();
    let row = part
        .extensions
        .iter_mut()
        .find(|r| r.kind == BASIS_FILE_EXT_ROOT_MOVERS)
        .expect("kind 41 row");
    let mut rm = RootMovers::from_bytes(&row.payload).unwrap();
    edit(&mut rm);
    row.payload = rm.to_bytes();
    let bytes = part.to_bytes();
    let digest = slip_model::hash::content_digest(&bytes);
    parts.insert(digest, bytes);
    entry.part = digest;
    (basis, parts)
}

/// Design 194r §2.6 (M13): an empty pin set in kind 41 is a map error
/// (`wrap_pins_empty`), never a refusal that pins nothing.
#[test]
fn w1_wrap_pins_empty_is_map_error() {
    let fx = Fixture::build(
        "w1_pins_empty",
        &[("a.cpp", "namespace legacy {\nint m() { return 1; }\nint s() { return 2; }\n}\n")],
        &[("a.cpp", &[])],
    );
    let mut opts = fx.opts();
    opts.policy = Policy::parse("stay legacy::s()\n").unwrap();
    let out = fx.fold_with(&mut opts).expect("fold");
    let plan = fx.plan_observer("a.cpp", &[], &out.basis, &out.parts_bytes).expect("plan");
    assert_eq!(plan.edits.insertions.len(), 2, "the basis as folded wraps the run");
    let (basis, parts) = with_root_movers(&out, &fx.path("a.cpp"), |rm| rm.roots[0].movers.clear());
    let err = fx.plan_observer("a.cpp", &[], &basis, &parts).unwrap_err();
    assert!(err.contains("wrap_pins_empty"), "{err}");
}

/// Design 194r §2.6 (M12, M14): observer A refuses the root (a macro named
/// `namespace`, defined under `-DA` only). Observer B (`-DB`) also refuses with
/// `placement:conditional_arm_changes_scope` when A6 is off: its skipped
/// `#ifdef A` arm after the root holds `#define namespace` (Kiln WP-5217/WP-5319;
/// Kiln -1809). Kiln WP-5400 (Kiln -1883) certifies the other unread arm, the
/// plain `int ma()` definition, which Kiln WP-5350's `DeclarationBraces` check
/// also refused from Kiln 833461032d until then.
/// A's refusal pins kind 41's movers, every observer's (`ma` and `mb`), not A's
/// own; and A writes nothing of the root: no rename, no half (RA).
#[test]
fn w1_refusal_pins_from_basis_and_withholds_rename() {
    use slip_model::edits::{Reason, Stance};
    let fx = Fixture::build(
        "w1_pins_equal",
        &[(
            "a.cpp",
            "namespace legacy {\nint s() { return 0; }\n#ifdef A\nint ma() { return 1; }\n\
             #endif\n#ifdef B\nint mb() { return 2; }\n#endif\n}\n\
             #ifdef A\n#define namespace namespace\n#endif\n",
        )],
        &[("a.cpp", &["-DA"]), ("a.cpp", &["-DB"])],
    );
    let mut opts = fx.opts();
    opts.policy = Policy::parse("stay legacy::s()\n").unwrap();
    let out = fx.fold_with(&mut opts).expect("fold");
    let mut both = vec![fx.key_named("legacy::ma"), fx.key_named("legacy::mb")];
    both.sort();

    let a = fx.plan_observer("a.cpp", &["-DA"], &out.basis, &out.parts_bytes).expect("plan A");
    let refusals: Vec<_> = a.edits.claims.iter().filter(|c| c.stance == Stance::Refuse).collect();
    assert_eq!(refusals.len(), 1, "{:?}", a.edits.claims);
    assert_eq!(refusals[0].reason, Reason::StayNotHonoured);
    assert_eq!(refusals[0].notes, vec![b"macro_name:namespace".to_vec()]);
    let pins = a.pins.as_ref().expect("pins");
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].pins, both, "A pins the basis' root movers, not its own");
    assert!(a.edits.claims.iter().all(|c| c.stance != Stance::Replace), "{:?}", a.edits.claims);
    assert!(a.edits.insertions.is_empty(), "{:?}", a.edits.insertions);

    let b = fx.plan_observer("a.cpp", &["-DB"], &out.basis, &out.parts_bytes).expect("plan B");
    let b_refusals: Vec<_> = b.edits.claims.iter().filter(|c| c.stance == Stance::Refuse).collect();
    assert_eq!(b_refusals.len(), 1, "{:?}", b.edits.claims);
    assert_eq!(b_refusals[0].reason, Reason::StayNotHonoured);
    assert_eq!(b_refusals[0].notes, vec![b"placement:conditional_arm_changes_scope".to_vec()]);
    assert!(b.edits.insertions.is_empty(), "{:?}", b.edits.insertions);
}

/// Companion to `w1_refusal_pins_from_basis_and_withholds_rename`: when the
/// macro named `namespace` lives in A's own TU, B wraps the shared header and
/// carries the same basis pin set (`ma` and `mb`) as half subjects (M12, M14).
#[test]
fn w1_refusal_pins_from_basis_and_separate_observer_wraps() {
    use slip_model::edits::{Reason, Stance};
    let fx = Fixture::build(
        "w1_pins_equal_sep",
        &[
            (
                "scope.h",
                "namespace legacy {\nint s() { return 0; }\n#ifdef A\nint ma() { return 1; }\n\
                 #endif\n#ifdef B\nint mb() { return 2; }\n#endif\n}\n",
            ),
            ("a.cpp", "#include \"scope.h\"\n#define namespace namespace\n"),
            ("b.cpp", "#include \"scope.h\"\n"),
        ],
        &[("a.cpp", &["-DA"]), ("b.cpp", &["-DB"])],
    );
    let mut opts = fx.opts();
    opts.policy = Policy::parse("stay legacy::s()\n").unwrap();
    let out = fx.fold_with(&mut opts).expect("fold");
    let mut both = vec![fx.key_named("legacy::ma"), fx.key_named("legacy::mb")];
    both.sort();

    let a = fx.plan_observer("a.cpp", &["-DA"], &out.basis, &out.parts_bytes).expect("plan A");
    let refusals: Vec<_> = a.edits.claims.iter().filter(|c| c.stance == Stance::Refuse).collect();
    assert_eq!(refusals.len(), 1, "{:?}", a.edits.claims);
    assert_eq!(refusals[0].reason, Reason::StayNotHonoured);
    assert_eq!(refusals[0].notes, vec![b"macro_name:namespace".to_vec()]);
    let pins = a.pins.as_ref().expect("pins");
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].pins, both, "A pins the basis' root movers, not its own");
    assert!(a.edits.claims.iter().all(|c| c.stance != Stance::Replace), "{:?}", a.edits.claims);
    assert!(a.edits.insertions.is_empty(), "{:?}", a.edits.insertions);

    let b = fx.plan_observer("b.cpp", &["-DB"], &out.basis, &out.parts_bytes).expect("plan B");
    assert!(b.edits.claims.iter().all(|c| c.stance != Stance::Refuse), "{:?}", b.edits.claims);
    assert_eq!(b.edits.insertions.len(), 2);
    for half in &b.edits.insertions {
        assert_eq!(half.subjects, both, "the halves' subjects are the same pins");
    }
}

use common::case_scratch;

#[test]
fn wp426_macro_opening_fates_follow_the_delivered_token_in_each_observer() {
    use slip_model::migrate::{FACT_KIND_MACRO_OPENINGS, MacroOpeningFate, MacroOpeningUse};

    let header = "#define ROOT legacy\n#define BEGIN namespace ROOT { namespace d {\n";
    let a = "#include \"m.h\"\nBEGIN int one; } }\nBEGIN int two; } }\n";
    let b = "#include \"m.h\"\nstruct S { int ROOT; };\n";
    let c = "#include \"m.h\"\n#define STR_RAW(x) #x\n#define STR(x) STR_RAW(x)\nconst char *s = STR(ROOT);\n";
    let d = "#include \"m.h\"\n";
    let fixture = Fixture::build(
        "wp426-opening-fates",
        &[("m.h", header), ("a.cpp", a), ("b.cpp", b), ("c.cpp", c), ("d.cpp", d)],
        &[("a.cpp", &[]), ("b.cpp", &[]), ("c.cpp", &[]), ("d.cpp", &[])],
    );
    let definition = fixture.path("m.h");
    let a_path = fixture.path("a.cpp");
    let lo = header.find("legacy").unwrap() as u64;
    let hi = lo + b"legacy".len() as u64;
    let uses = |observer: usize| {
        fixture.extracted[observer]
            .blobs
            .values()
            .find(|(blob, _)| blob.file == definition)
            .and_then(|(blob, _)| blob.row(FACT_KIND_MACRO_OPENINGS))
            .map(|bytes| MacroOpeningUse::read_row(bytes).unwrap())
            .unwrap_or_default()
    };
    assert_eq!(
        uses(0),
        a.match_indices("BEGIN")
            .map(|(offset, _)| MacroOpeningUse {
                lo,
                hi,
                fate: MacroOpeningFate::Root { file: a_path.clone(), offset: offset as u64 },
            })
            .collect::<Vec<_>>(),
    );
    assert_eq!(uses(1), [MacroOpeningUse { lo, hi, fate: MacroOpeningFate::OtherRole }]);
    assert_eq!(uses(2), [MacroOpeningUse { lo, hi, fate: MacroOpeningFate::Stringized }]);
    assert_eq!(uses(3), [MacroOpeningUse { lo, hi, fate: MacroOpeningFate::Unused }]);
}

#[test]
fn wp426_macro_body_refusals_report_pin_causes() {
    let header = "#define ROOT legacy\n#define OPEN namespace ROOT {\n";
    let a = "#include \"m.h\"\nOPEN\nint mover = 1;\n}\n";
    let strings =
        "#include \"m.h\"\n#define S1(x) #x\n#define S(x) S1(x)\nconst char* s = S(ROOT);\n";
    let paste = "#include \"m.h\"\n#define P1(x) x ## Suffix\n#define P(x) P1(x)\nint P(ROOT);\n";
    for (subreason, other) in [("stringized", strings), ("pasted", paste)] {
        let fixture = Fixture::build(
            subreason,
            &[("m.h", header), ("a.cpp", a), ("b.cpp", other)],
            &[("a.cpp", &[]), ("b.cpp", &[])],
        );
        let folded = fixture.fold_default();
        assert_eq!(
            folded.macro_block_pins,
            BTreeMap::from([(
                subreason,
                [fixture.key_named("legacy::mover")].into_iter().collect()
            )]),
            "{:?}",
            folded.notes,
        );
    }
}

#[test]
fn wp426_read_only_macro_definition_pins_the_opening() {
    let fixture = Fixture::build(
        "wp426-read-only",
        &[
            ("dep/m.h", "#define OPEN namespace legacy {\n"),
            ("a.cpp", "#include \"dep/m.h\"\nOPEN\nint mover = 1;\n}\n"),
        ],
        &[("a.cpp", &[])],
    );
    let folded = fixture.fold_default();
    assert_eq!(
        folded.macro_block_pins,
        BTreeMap::from([(
            "read_only_definition",
            [fixture.key_named("legacy::mover")].into_iter().collect(),
        )]),
        "{:?}",
        folded.notes,
    );
}

#[test]
fn wp426_a_stayer_in_one_expansion_rules_out_a_shared_definition_edit() {
    use slip_model::migrate::{BASIS_FILE_EXT_MACRO_ROOT_CUTS, MacroRootCuts};

    let header = "#define OPEN namespace legacy {\n";
    let a = "#include \"m.h\"\nOPEN\nint first;\n}\n";
    let b = "#include \"m.h\"\nOPEN\nint retain;\nint second;\n}\n";
    let fixture = Fixture::build(
        "wp426-shared-mixed-opening",
        &[("m.h", header), ("a.cpp", a), ("b.cpp", b)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let mut opts = fixture.opts();
    opts.policy = Policy::parse("stay legacy::retain\n").unwrap();
    let folded = fixture.fold_with(&mut opts).unwrap();
    assert!(folded.macro_block_pins.is_empty(), "{:?}", folded.notes);
    for (file, source, first_name) in [("a.cpp", a, "first"), ("b.cpp", b, "second")] {
        let part = &folded.file_parts[&fixture.path(file)];
        let payload = &part
            .extensions
            .iter()
            .find(|row| row.kind == BASIS_FILE_EXT_MACRO_ROOT_CUTS)
            .expect("both deliveries get checked file cuts")
            .payload;
        let cuts = MacroRootCuts::from_bytes(payload).unwrap();
        assert_eq!(cuts.0.len(), 1);
        assert_eq!(
            cuts.0[0].first_mover,
            source.find(&format!("int {first_name}")).unwrap() as u64
        );
        assert_eq!(cuts.0[0].root.movers, [fixture.key_named(&format!("legacy::{first_name}"))]);
    }
}

#[test]
fn wp429_implicit_literal_and_range_for_uses_stay() {
    let src = "namespace legacy {
        int operator\"\"_value(unsigned long long);
        struct Range {};
        int *begin(Range &);
        int *end(Range &);
        struct Movable {};
    }
    using legacy::operator\"\"_value;
    int use(legacy::Range &range) {
        int count = 0_value;
        for (int value : range) count += value;
        return count;
    }";
    let fx = Fixture::build("wp429-implicit-protocols", &[("u.cpp", src)], &[("u.cpp", &[])]);
    let out = fx.fold_default();
    for name in ["legacy::operator\"\"_value", "legacy::begin", "legacy::end"] {
        let key = fx.key_named(name);
        assert_eq!(out.stay_set.get(&key), Some(&[StayReason::S2DeclaredOnly][..]), "{name}");
        assert!(out.t2_entities.iter().any(|entity| entity.key == key), "{name}");
    }
    assert!(!out.stay_set.contains(&fx.key_named("legacy::Movable")));
}

#[test]
fn wp429_implicit_inline_static_member_is_defined() {
    let src = "namespace legacy {
        template<class T> struct B { static constexpr bool P = false; };
        template<class T> struct I : B<T> { using B<T>::P; };
        struct Holder { I<int> member; };
    }";
    let (_scratch, _tree, facts) =
        try_extract("wp429-inline-definition", &[("u.cpp", src)], "u.cpp");
    assert_eq!(declared_only_members(&facts.unwrap()), 0);
    let fx = Fixture::build("wp429-inline-pattern", &[("u.cpp", src)], &[("u.cpp", &[])]);
    assert!(!fx.fold_default().stay_set.contains(&fx.key_named("legacy::B")));
}

#[test]
fn wp429_cleanup_of_current_instantiation_counts_as_use() {
    let src = "namespace legacy {
        template<class T> struct Owner {
            template<class U> static void cleanup(int *);
            static void work() {
                [[gnu::cleanup(cleanup<int>)]] int value = 0;
            }
        };
    }
    static_assert(sizeof(&legacy::Owner<int>::cleanup<int>) > 0);
    void use() { legacy::Owner<int>::work(); }";
    let fx = Fixture::build("wp429-cleanup", &[("u.cpp", src)], &[("u.cpp", &[])]);
    assert!(fx.fold_default().stay_set.contains(&fx.key_named("legacy::Owner")));
}

#[test]
fn wp429_instantiated_noexcept_counts_as_use() {
    let src = "namespace legacy {
        struct Hook { static bool external_only(); };
        template<class T> void work() noexcept(false && T::external_only()) {}
    }
    static_assert(!noexcept(legacy::work<legacy::Hook>()));";
    let fx = Fixture::build("wp429-noexcept", &[("u.cpp", src)], &[("u.cpp", &[])]);
    let out = fx.fold_default();
    let key = fx.key_named("legacy::Hook");
    assert_eq!(out.stay_set.get(&key), Some(&[StayReason::S2DeclaredOnly][..]));
    assert!(out.t2_entities.iter().any(|entity| entity.name.contains("Hook::external_only")));
}

#[test]
fn wp466_a_file_cut_keeps_a_macro_opening_writable() {
    for (header, expected) in [("m.h", true), ("dep/m.h", false)] {
        let source = format!("#include \"{header}\"\nOPEN\nint mover = 1;\n}}\n");
        let fixture = Fixture::build(
            "wp466-macro-cut",
            &[(header, "#define OPEN namespace legacy {\n"), ("a.cpp", &source)],
            &[("a.cpp", &[])],
        );
        let mut opts = fixture.opts();
        opts.physical_only = true;
        let folded = fixture.fold_with(&mut opts).unwrap();
        let mover = fixture.key_named("legacy::mover");
        assert_eq!(folded.mover_units.contains(&mover), expected, "{header}");
        assert_eq!(folded.stayer_units.contains(&mover), !expected, "{header}");
    }
}

#[test]
fn wp468_kiln_reports_each_replacement_list_fate() {
    let header = r"#define DECL(T) namespace legacy { struct T {}; }
#define UNUSED(T) namespace legacy { struct T {}; }
#define PARAM(legacy) struct legacy {};
#define PASTE legacy##_suffix
#define STRING_I(x) #x
#define STRING(x) STRING_I(x)
#define MIX(T) namespace legacy { struct T {}; }
#define DROP_I(x)
#define DROP(x) DROP_I(x)
#define LOSE(T) namespace legacy { struct T {}; }
#define INDIRECT(T) namespace legacy { struct T {}; }
#define ROOT legacy
";
    let a = "#include \"defs.h\"\nDECL(A)\nPARAM(B)\nint PASTE;\nMIX(C)\nLOSE(D)\nINDIRECT(E)\n";
    let b = "#include \"defs.h\"\nnamespace shadow { DECL(F) }\nconst char *s=STRING(MIX(G));\nDROP(LOSE(H))\n#define legacy elsewhere\nINDIRECT(I)\n";
    let fixture = Fixture::build(
        "wp468-fates",
        &[("defs.h", header), ("a.cpp", a), ("b.cpp", b)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let mut opts = fixture.opts();
    opts.physical_only = true;
    let folded = fixture.fold_with(&mut opts).unwrap();
    let table = &folded.physical.as_ref().unwrap().bodies;
    assert!(table.openings.is_empty(), "{table:?}");
    for (name, why) in [
        ("DECL", "other_namespace shadow::legacy"),
        ("PARAM", "parameter"),
        ("ROOT", "unused"),
        ("UNUSED", "unused"),
        ("PASTE", "pasted"),
        ("MIX", "stringized"),
        ("LOSE", "dropped"),
        ("INDIRECT", "invoked"),
    ] {
        let body = table.sites.values().find(|b| b.name == name).unwrap();
        assert_eq!(body.reason.as_deref(), Some(why), "{body:?}");
        if name == "PARAM" {
            let at = body.disagreement.as_ref().unwrap();
            assert!(at.invocation.ends_with(b"a.cpp") && at.line == 3 && at.column == 1, "{at:?}");
        }
        if ["DECL", "MIX", "LOSE", "INDIRECT"].contains(&name) {
            let at = body.disagreement.as_ref().unwrap();
            assert!(at.invocation.ends_with(b"b.cpp") && at.line > 0 && at.column > 0, "{at:?}");
        }
    }
}

#[test]
fn wp468_rescan_keeps_invocation_and_specialisation_identity() {
    let header = r"namespace legacy { namespace yaml { template<class T> struct Traits {}; } }
#define IMPL(T) namespace legacy { namespace yaml { template<> struct Traits<T> {}; } }
#define OUT(T) IMPL(T)
";
    let fixture = Fixture::build(
        "wp468-rescan",
        &[
            ("defs.h", header),
            ("a.cpp", "#include \"defs.h\"\nOUT(int)\n"),
            ("b.cpp", "#include \"defs.h\"\nOUT(long)\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &["-DOTHER"])],
    );
    let mut opts = fixture.opts();
    opts.physical_only = true;
    let folded = fixture.fold_with(&mut opts).unwrap();
    let table = folded.physical.as_ref().unwrap();
    let body = table.bodies.sites.values().next().unwrap();
    assert_eq!(body.name, "IMPL");
    let root = "namespace ".len() as u64;
    assert_eq!(table.root_names.len(), 1);
    let opening = table.root_names.first().unwrap();
    assert!(opening.path.ends_with(b"defs.h"));
    assert_eq!((opening.lo, opening.hi), (root, root + 6));
    let start = header.rfind("namespace legacy").unwrap() as u64;
    let end = header.find("\n#define OUT").unwrap() as u64;
    assert!(!body.observations.is_empty());
    for row in &body.observations {
        assert_eq!(row.replacement, (start, end));
    }
    assert_eq!(body.reason, None);
    assert_eq!(body.owned_invocations.len(), 2);
    assert_eq!(body.owned_entities.len(), 2);
    assert_eq!(body.subjects.len(), 3);
    let primary = *body.subjects.difference(&body.owned_entities).next().unwrap();
    assert_eq!(table.names[&primary].1.spelling, b"Traits");
    assert!(table.close([primary]).is_superset(&body.owned_entities));
    assert!(body.subjects.iter().all(|k| folded.mover_units.contains(k)));
    assert!(
        body.observations
            .iter()
            .all(|r| r.line == 2 && r.column == 1 && table.bodies.writes(&r.invocation, r.offset))
    );
    assert!(table.close([*body.subjects.first().unwrap()]).is_superset(&body.subjects));
}

#[test]
fn wp468_command_line_definition_has_no_file_site() {
    let fixture = Fixture::build(
        "wp468-command",
        &[("a.cpp", "DECL(A)\n")],
        &[("a.cpp", &["-DDECL(T)=namespace legacy { struct T {}; }"])],
    );
    let mut opts = fixture.opts();
    opts.physical_only = true;
    let folded = fixture.fold_with(&mut opts).unwrap();
    let table = folded.physical.unwrap();
    assert!(table.bodies.openings.is_empty());
    assert!(
        table
            .bodies
            .sites
            .values()
            .any(|b| b.name == "DECL" && b.reason.as_deref() == Some("command_line")),
        "{:?}",
        table.bodies
    );
}

#[test]
fn wp468_declarative_names_use_kiln_qualifier_links() {
    let f = Fixture::build(
        "wp468-declarators",
        &[(
            "a.cpp",
            r"namespace legacy { template<class T> struct Trait; int f(); }
#define DEF(T) template<> struct legacy::Trait<T> {};
#define FUN() int legacy::f(){return 42;}
DEF(int)
FUN()
",
        )],
        &[("a.cpp", &[])],
    );
    let mut opts = f.opts();
    opts.physical_only = true;
    let folded = f.fold_with(&mut opts).unwrap();
    let bodies = &folded.physical.unwrap().bodies;
    assert_eq!(bodies.sites.len(), 2, "{bodies:?}");
    for b in bodies.sites.values() {
        assert!(b.reason.is_none() && !b.subjects.is_empty(), "{b:?}");
    }
    assert!(bodies.openings.is_empty());
}

#[test]
fn wp468_joined_opening_emits_no_per_invocation_claim() {
    let fx = Fixture::build(
        "wp468-no-map-claim",
        &[("m.cpp", "#define DECL(T) namespace legacy { struct T {}; }\nDECL(Item)\n")],
        &[("m.cpp", &[])],
    );
    let mut opts = fx.opts();
    opts.physical_only = true;
    let out = fx.fold_with(&mut opts).unwrap();
    assert_eq!(out.physical.as_ref().unwrap().bodies.openings.len(), 1);
    let plan = fx.plan_observer("m.cpp", &[], &out.basis, &out.parts_bytes).unwrap();
    assert!(plan.edits.claims.is_empty(), "{:?}", plan.edits);
}

// The explicit using-declaration and both implicit shadows are separately
// compared in each file. The class members follow their class's identity.
#[test]
fn wp532_residents_follow_digest_scope_and_all_declaring_files() {
    use slip_model::keys::KeyKind;
    use slip_model::migrate::{ExistingFact, FACT_KIND_EXISTING};
    let using = "namespace acme { using ::source::pick; }\n";
    let fx = Fixture::build(
        "wp532-scope",
        &[
            ("a.h", using),
            ("b.h", using),
            (
                "m.cpp",
                "namespace source { int pick(int); long pick(long); }\n\
                       #include \"a.h\"\n#include \"b.h\"\n\
                       namespace acme { struct Base { Base(int); int pick(); };\n\
                       struct Derived : Base { using Base::Base; using Base::pick; }; }\n\
                       namespace legacy { int g(); }\n",
            ),
        ],
        &[("m.cpp", &[])],
    );
    let mut headers = Vec::new();
    for (blob, _) in fx.extracted[0].blobs.values() {
        let Some(row) = blob.row(FACT_KIND_EXISTING) else { continue };
        let fact = ExistingFact::from_bytes(row).unwrap();
        if blob.file == fx.path("m.cpp") {
            assert_eq!(fact.program_wide.len(), 2, "{fact:?}");
            assert!(fact.local.is_empty(), "{fact:?}");
        } else {
            headers.push(blob.file.clone());
            assert!(fact.program_wide.is_empty());
            let count = |kind| fact.local.iter().filter(|r| r.kind == kind).count();
            assert_eq!(count(KeyKind::UsingDeclaration), 1);
            assert_eq!(count(KeyKind::UsingShadow), 2);
            assert_eq!(fact.local.len(), 3);
        }
    }
    headers.sort();
    assert_eq!(headers, [fx.path("a.h"), fx.path("b.h")]);
    let residents = fx.fold_default().residents;
    assert_eq!(residents.existing.len(), 2);
    assert_eq!(residents.existing_local.len(), 6);
    for pair in residents.existing_local.chunks_exact(2) {
        assert_eq!(pair[0].key, pair[1].key);
        assert_eq!(pair[0].file, headers[0]);
        assert_eq!(pair[1].file, headers[1]);
    }
}

// The declaration of hidden for C<int> is made entirely by instantiation.
// Its ownership follows C, so there is no independent resident for hidden.
#[test]
fn wp532_instantiated_friend_follows_its_class_template() {
    use slip_model::keys::KeyKind;
    use slip_model::migrate::{ExistingFact, FACT_KIND_EXISTING};
    let fx = Fixture::build(
        "wp532-friend",
        &[(
            "m.cpp",
            "namespace acme { template<class T> struct C { friend int hidden(C){return 1;} }; }\n\
             int read(){return hidden(acme::C<int>{});}\n\
             namespace legacy { int g(); }\n",
        )],
        &[("m.cpp", &[])],
    );
    let facts: Vec<_> = fx.extracted[0]
        .blobs
        .values()
        .filter_map(|(blob, _)| blob.row(FACT_KIND_EXISTING))
        .map(|row| ExistingFact::from_bytes(row).unwrap())
        .collect();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].program_wide.len(), 1, "{facts:?}");
    assert_eq!(facts[0].program_wide[0].kind, KeyKind::ClassTemplate);
    assert!(facts[0].local.is_empty(), "{facts:?}");
}

// Some implicit entries are only read on demand. Preserve even the
// unreferenced guide and the unresolved import's independent shadow.
#[test]
fn wp532_direct_implicit_candidates_keep_their_digest_kinds() {
    use slip_model::keys::KeyKind;
    use slip_model::migrate::{ExistingFact, FACT_KIND_EXISTING};
    let fx = Fixture::build(
        "wp532-implicit",
        &[(
            "m.cpp",
            "namespace acme { static union { int i; long l; };\n\
             template<class T> struct Box { Box(T); };\n\
             using ::nothing_here [[clang::using_if_exists]]; }\n\
             acme::Box b(1);\nnamespace legacy { int g(); }\n",
        )],
        &[("m.cpp", &[])],
    );
    let fact = fx.extracted[0]
        .blobs
        .values()
        .find_map(|(blob, _)| blob.row(FACT_KIND_EXISTING))
        .map(|row| ExistingFact::from_bytes(row).unwrap())
        .unwrap();
    let wide = |kind| fact.program_wide.iter().filter(|r| r.kind == kind).count();
    assert_eq!(wide(KeyKind::Field), 2);
    assert_eq!(wide(KeyKind::FunctionTemplate), 2);
    assert_eq!(wide(KeyKind::UnresolvedIfExists), 1);
    for kind in [KeyKind::Variable, KeyKind::UsingDeclaration, KeyKind::UsingShadow] {
        assert_eq!(fact.local.iter().filter(|r| r.kind == kind).count(), 1, "{fact:?}");
    }
}

fn wp532_single_file_residents(fx: &Fixture) -> Vec<slip_model::migrate::ExistingEntry> {
    use slip_model::migrate::{ExistingFact, FACT_KIND_EXISTING};
    let mut facts = fx.extracted[0]
        .blobs
        .values()
        .filter_map(|(blob, _)| blob.row(FACT_KIND_EXISTING))
        .map(|row| ExistingFact::from_bytes(row).unwrap());
    let fact = facts.next().expect("the file has destination residents");
    assert!(facts.next().is_none());
    fact.program_wide.into_iter().chain(fact.local).collect()
}

// WP-805: an entry says whether its file defines the entity or only declares it.
// The order does not matter: `both` is declared first, `after` is declared again last.
#[test]
fn wp805_an_entry_says_whether_its_file_defines_the_entity() {
    let src = "namespace acme {\n\
        struct Conly; struct Cdef { int m; }; struct Cboth; struct Cboth { int m; };\n\
        enum Eonly : int; enum Edef : int { A }; enum Eboth : int; enum Eboth : int { B };\n\
        int fonly(); int fdef() { return 0; } int fdel() = delete; int fboth(); int fboth() { return 0; }\n\
        extern int vonly; int vdef; extern int vboth; int vboth; extern int vinit = 1;\n\
        template <class T> struct TConly; template <class T> struct TCdef {};\n\
        template <class T> int tfonly(T); template <class T> int tfdef(T) { return 0; }\n\
        template <class T> extern int tvonly; template <class T> int tvdef = 1;\n\
        using alias = int; typedef int tydef; using ::outside;\n\
        template <class T> using talias = T;\n\
        int fafter() { return 0; } int fafter(); struct Cafter {}; struct Cafter; int vafter; extern int vafter;\n\
        struct Out;\n}\nstruct acme::Out { int m; };\n\
        namespace legacy { int g(); }\n";
    let src = format!("int outside();\n{src}");
    let fx = Fixture::build("wp805-entries", &[("m.cpp", &src)], &[("m.cpp", &[])]);
    let entries = wp532_single_file_residents(&fx);
    let names = |only: bool| {
        let named = entries.iter().filter(|e| e.declared_only == only);
        named.map(|e| e.name.as_str()).collect::<BTreeSet<_>>()
    };
    let only = names(true);
    let says = |name: &str| only.iter().any(|n| n.contains(name));
    for name in ["Conly", "Eonly", "fonly", "vonly", "TConly", "tfonly", "tvonly"] {
        assert!(says(name), "{name}: {entries:?}");
    }
    assert_eq!(only.len(), 7, "{entries:?}");
    let defined = names(false);
    for name in [
        "Cdef", "Cboth", "Edef", "Eboth", "fdef", "fdel", "fboth", "vdef", "vboth", "vinit",
        "TCdef", "tfdef", "tvdef", "::alias", "tydef", "outside", "talias", "Out", "fafter",
        "Cafter", "vafter",
    ] {
        assert!(defined.iter().any(|n| n.contains(name)), "{name}: {entries:?}");
    }
}

// WP-805: a comparison that is defaulted has no body until it is used, and is defined.
#[test]
fn wp805_a_defaulted_comparison_is_defined() {
    let src = "namespace acme {\n\
        struct A { friend bool operator==(const A &, const A &) = default; };\n\
        struct B { friend bool operator==(const B &, const B &); };\n\
        }\n\
        namespace legacy { int g(); }\n";
    let fx = Fixture::build("wp805-default", &[("m.cpp", src)], &[("m.cpp", &["-std=c++20"])]);
    let entries = wp532_single_file_residents(&fx);
    let mut said: Vec<_> =
        entries.iter().filter(|e| e.name.contains("operator==")).map(|e| e.declared_only).collect();
    said.sort_unstable();
    assert_eq!(said, [false, true], "{entries:?}");
}

// WP-805: a file that defines the entity is enough, wherever another only declares it.
// A specialization of a template that a dependency defines is no entry of its own.
#[test]
fn wp805_the_definition_may_be_in_another_file_and_a_specialization_is_none() {
    use slip_model::migrate::{ExistingFact, FACT_KIND_EXISTING};
    let fx = Fixture::build(
        "wp805-files",
        &[
            ("fwd.h", "namespace acme { struct S; template <class T> struct Info; }\n"),
            (
                "m.cpp",
                "#include \"fwd.h\"\nnamespace acme { struct S {}; template <> struct Info<S> {}; }\n\
                 namespace legacy { int g(); }\n",
            ),
        ],
        &[("m.cpp", &[])],
    );
    let mut said = Vec::new();
    for (blob, _) in fx.extracted[0].blobs.values() {
        let Some(row) = blob.row(FACT_KIND_EXISTING) else { continue };
        let fact = ExistingFact::from_bytes(row).unwrap();
        for e in fact.program_wide.iter().chain(&fact.local) {
            said.push((blob.file == fx.path("fwd.h"), e.name.contains("Info"), e.declared_only));
        }
    }
    said.sort_unstable();
    assert_eq!(said, [(false, false, false), (true, false, true), (true, true, true)]);
}

// The kind-5 fact lists the residents of each opening individually.
#[test]
fn wp532_nested_destination_namespace_has_no_resident_entry() {
    use slip_model::keys::KeyKind;
    let src = "namespace acme { namespace inner { int x(); } inline namespace v1 { int y(); } }\n\
               namespace acme { namespace { int z(){return 0;} } }\n\
               namespace legacy { int g(); }\n";
    let fx = Fixture::build("wp532-nested", &[("m.cpp", src)], &[("m.cpp", &[])]);
    let entries = wp532_single_file_residents(&fx);
    assert_eq!(entries.iter().filter(|e| e.kind == KeyKind::Function).count(), 3, "{entries:?}");
    for entry in &entries {
        assert_ne!(entry.kind, KeyKind::Namespace, "{entries:?}");
    }
}

// The public extractor can inspect an error unit before the fold refuses
// its observer. A namespace variable has a key even when its type is void.
#[test]
fn wp532_invalid_namespace_variable_has_no_resident_entry() {
    let src = "namespace acme { int kept; void broken(1); }\nnamespace legacy { int g(); }\n";
    let fx = Fixture::build("wp532-invalid", &[("m.cpp", src)], &[("m.cpp", &[])]);
    assert!(matches!(fx.fold_with(&mut fx.opts()), Err(FoldError::ObserverErrors { .. })));
    let entries = wp532_single_file_residents(&fx);
    assert_eq!(entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["acme::kept"]);
}

// A silent substitution failure has a template parent and no individual
// destination entry. Both function templates and the variable still count.
#[test]
fn wp532_failed_substitution_adds_no_resident() {
    let src = "namespace acme { template<class T> auto h(T t) -> decltype(t.foo()) { return t.foo(); }\n\
               template<class T> int h(...) { return 1; } int r = h<int>(0);\n\
               template<class T> struct S; template<class T> struct S<T*> {}; template<class T> struct S<const T> {}; }\n\
               namespace legacy { int g(); }\n";
    let fx = Fixture::build("wp532-sfinae", &[("m.cpp", src)], &[("m.cpp", &[])]);
    let entries = wp532_single_file_residents(&fx);
    let mut names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["acme::S", "acme::h", "acme::h", "acme::r"]);
}

// ---------------------------------------------------------------------------
// WP-780: the idiom which only places a class through its own `operator new`.

/// A class whose usual `operator new` and `operator delete` are declared and
/// defined nowhere. `tail` ends the class.
fn placed_only(body: &str, tail: &str) -> String {
    format!(
        "namespace legacy {{\nstruct Rec {{ char buf[64]; }};\nstruct Ent {{\n  int k;\n  {body}\n  \
         void *operator new(decltype(sizeof 0), Rec &r) noexcept {{ return r.buf; }}\n  \
         void operator delete(void *, Rec &) noexcept {{}}\n  \
         void *operator new(decltype(sizeof 0));\n  void operator delete(void *);\n}};\n{tail}}}\n"
    )
}

/// The names in the `used` lists of `f`, and those of them in the
/// `class_allocation` lists.
fn class_allocation_rows(f: &ObserverFacts) -> (Vec<String>, Vec<String>) {
    let (mut used, mut only) = (Vec::new(), Vec::new());
    for (blob, _) in f.blobs.values() {
        let Some(payload) = blob.row(FACT_KIND_ODR_USES) else { continue };
        let fact = OdrUsesFact::from_bytes(payload).unwrap();
        for entry in fact.used {
            let name = entry.name.split('(').next().unwrap().to_owned();
            if fact.class_allocation.contains(&entry.key) {
                only.push(name.clone());
            }
            used.push(name);
        }
    }
    used.sort();
    only.sort();
    (used, only)
}

const NEW: &str = "legacy::Ent::operator new";
const DELETE: &str = "legacy::Ent::operator delete";
const PLACES: &str = "#include \"h.h\"\nvoid f(legacy::Rec &r) { new (r) legacy::Ent(); }\n";

/// Folds `files`, whose sources are the observers, in the open world and in the
/// closed one, and gives how `legacy::Ent` stays in each. The T2 report is the
/// same in both and names `reported`.
fn ent_stays(tag: &str, files: &[(&str, &str)], reported: &[&str]) -> [bool; 2] {
    let observers: Vec<(&str, &[&str])> =
        files.iter().map(|&(file, _)| (file, &[][..])).filter(|(f, _)| *f != "h.h").collect();
    let fx = Fixture::build(tag, files, &observers);
    let ent = fx.key_named("legacy::Ent");
    let [open, closed] = [false, true].map(|closed_world| {
        let mut opts = fx.opts();
        opts.closed_world = closed_world;
        fx.fold_with(&mut opts).expect("fold succeeds")
    });
    let rows = |out: &FoldOutput| -> Vec<_> {
        let row = |e: &slip_reduce::fold::T2Entity| (e.key, e.name.clone(), e.declaration.clone());
        out.t2_entities.iter().map(row).collect()
    };
    let report = rows(&open);
    assert_eq!(report, rows(&closed), "{tag}");
    let mut names: Vec<_> =
        report.iter().map(|(_, name, _)| name.split('(').next().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(names, reported, "{tag}");
    [open, closed].map(|out| match out.stay_set.get(&ent) {
        None => false,
        Some(reasons) => {
            assert_eq!(reasons, &[StayReason::S2DeclaredOnly][..], "{tag}");
            true
        }
    })
}

/// The definition of a constructor uses both functions, and that of a destructor
/// the `operator delete`. In a closed world this alone holds nothing.
#[test]
fn a_class_allocation_function_used_only_by_a_constructor_or_destructor_does_not_hold_its_class() {
    for (tag, body, uses) in [
        ("ctor", "Ent() : k(1) {}", &[DELETE, NEW][..]),
        ("dtor", "~Ent() {}", &[DELETE][..]),
        ("neither", "", &[][..]),
    ] {
        let h = placed_only(body, "");
        let files = [("h.h", h.as_str()), ("u.cpp", PLACES)];
        let (_scratch, _tree, facts) = try_extract(&format!("wp780-{tag}-rows"), &files, "u.cpp");
        let rows = class_allocation_rows(&facts.unwrap());
        assert_eq!(rows.0, uses, "{tag}");
        assert_eq!(rows.1, uses, "{tag}");
        let stays = ent_stays(&format!("wp780-{tag}"), &files, uses);
        assert_eq!(stays, [!uses.is_empty(), false], "{tag}");
    }
}

/// Any other use, in the same unit or in another, holds the class in both worlds.
#[test]
fn a_class_allocation_function_with_another_use_holds_its_class() {
    let h = placed_only("Ent() : k(1) {}", "template <class T> T *make() { return new T; }\n");
    for (tag, user) in [
        ("expression", "void *g() { return new legacy::Ent; }\n"),
        ("instantiation", "void *g() { return legacy::make<legacy::Ent>(); }\n"),
        ("named", "void *g() { return legacy::Ent::operator new(8); }\n"),
        ("member-init", "struct H { void *p = new legacy::Ent; };\nvoid g() { H h; }\n"),
        ("derived", "struct D : legacy::Ent {};\nvoid *g() { return new D; }\n"),
    ] {
        let same = format!("{PLACES}{user}");
        let files = [("h.h", h.as_str()), ("u.cpp", same.as_str())];
        let stays = ent_stays(&format!("wp780-same-{tag}"), &files, &[DELETE, NEW]);
        assert_eq!(stays, [true, true], "{tag}");
        let other = format!("#include \"h.h\"\n{user}");
        let files = [("h.h", h.as_str()), ("u.cpp", PLACES), ("v.cpp", other.as_str())];
        let stays = ent_stays(&format!("wp780-other-{tag}"), &files, &[DELETE, NEW]);
        assert_eq!(stays, [true, true], "{tag}");
    }
}

/// A unit whose evidence is unknown may use the functions in any way. Its row is
/// written by hand here, for Slip refuses a unit with a precompiled header, and
/// the front end answers `Used` for a defined constructor even in such a unit.
#[test]
fn a_class_allocation_function_with_unknown_evidence_in_one_unit_holds_its_class() {
    let h = placed_only("Ent() : k(1) {}", "#ifdef V\nstruct V_;\n#endif\n");
    let files = [("h.h", h.as_str()), ("u.cpp", PLACES), ("v.cpp", "#include \"h.h\"\n")];
    let mut fx = Fixture::build("wp780-unknown", &files, &[("u.cpp", &[]), ("v.cpp", &["-DV"])]);
    let ent = fx.key_named("legacy::Ent");
    let stays = |fx: &Fixture| {
        let mut opts = fx.opts();
        opts.closed_world = true;
        let out = fx.fold_with(&mut opts).expect("fold succeeds");
        let why = out.stay_why.iter().find(|why| why.key == ent).map(|why| why.arm.clone());
        (out.stay_set.get(&ent).map(<[_]>::to_vec), why)
    };
    assert_eq!(stays(&fx), (None, None));
    let header = fx.path("h.h");
    let mut facts = fx.extracted[1].clone();
    let (known, _) = facts.blobs.iter().find(|(_, (blob, _))| blob.file == header).unwrap();
    let known = *known;
    let (mut blob, _) = facts.blobs.remove(&known).unwrap();
    let row = blob.rows.iter_mut().find(|row| row.kind == FACT_KIND_ODR_USES).unwrap();
    let used = OdrUsesFact::from_bytes(&row.payload).unwrap().used;
    assert_eq!(used.len(), 2);
    let unknown = used.into_iter().map(|entry| entry.key).collect();
    *row = OdrUsesFact { used: Vec::new(), unknown, class_allocation: Vec::new() }.into_row();
    let bytes = blob.to_bytes();
    facts.blobs.insert(slip_model::hash::content_digest(&bytes), (blob, bytes));
    let mut shard = Shard::from_bytes(&fx.shards.items[1].2).unwrap();
    shard.facts = Some(publish_facts(&facts, &mut fx.store).unwrap());
    fx.shards.items[1].2 = shard.to_bytes();
    let why = "member[virtual=0,used=0,incomplete=2]";
    assert_eq!(stays(&fx), (Some(vec![StayReason::S2DeclaredOnly]), Some(why.to_owned())));
}

/// The front end records the kind `Pattern` beside the constructor's use.
#[test]
fn a_new_expression_in_a_template_never_instantiated_holds_its_class() {
    let never =
        placed_only("Ent() : k(1) {}", "template <class T> void *never(T) { return new Ent; }\n");
    let files = [("h.h", never.as_str()), ("u.cpp", PLACES)];
    assert_eq!(ent_stays("wp780-never", &files, &[DELETE, NEW]), [true, true]);
}

/// STATED LIMIT: the front end sees another use in code for which no object
/// needs the functions, so the class stays without need.
#[test]
fn wp780_limit_a_use_that_no_object_needs_holds_the_class() {
    let ent = "Ent() : k(1) {}";
    let deletes = "template <class T> void never(T, Ent *e) { delete e; }\n";
    let branch = "constexpr int pick(bool b) { if (b) delete new Ent; return 1; }\nstatic_assert(pick(false));\n";
    for (tag, body, tail) in [
        ("template-delete", ent, deletes),
        ("inline", ent, "inline void *never() { return new Ent; }\n"),
        ("friend", "Ent() : k(1) {}\n  friend void *never(Ent *) { return new Ent; }", ""),
        ("virtual", "Ent() : k(1) {}\n  virtual ~Ent() {}", ""),
        ("if-false", ent, "void *never() { if (false) return new Ent; return nullptr; }\n"),
        ("generic-lambda", ent, "inline auto never = [](auto) { return new Ent; };\n"),
        ("branch", ent, branch),
    ] {
        let h = placed_only(body, tail);
        // An object that places a class with a virtual destructor has its vtable.
        let reads = "#include \"h.h\"\nint f(legacy::Ent &e) { return e.k; }\n";
        let user = if tag == "virtual" { reads } else { PLACES };
        let files = [("h.h", h.as_str()), ("u.cpp", user)];
        let stays = ent_stays(&format!("wp780-limit-{tag}"), &files, &[DELETE, NEW]);
        assert_eq!(stays, [true, true], "{tag}");
    }
}

/// The members of each specialization are judged by themselves, and one of them
/// with another use holds the template.
#[test]
fn a_class_template_is_held_by_another_use_in_any_specialization() {
    let class =
        placed_only("Ent() : k(1) {}", "").replace("struct Ent", "template <class T> struct Ent");
    let placed = PLACES.replace("Ent()", "Ent<int>()");
    let int = ["legacy::Ent<int>::operator delete", "legacy::Ent<int>::operator new"];
    let files = [("h.h", class.as_str()), ("u.cpp", placed.as_str())];
    assert_eq!(ent_stays("wp780-class-template", &files, &int), [true, false]);
    let long = ["legacy::Ent<long>::operator delete", "legacy::Ent<long>::operator new"];
    let user = "#include \"h.h\"\nvoid *g() { return new legacy::Ent<long>; }\n";
    let files = [files[0], files[1], ("v.cpp", user)];
    let both = [int, long].concat();
    assert_eq!(ent_stays("wp780-class-template-other", &files, &both), [true, true]);
}
