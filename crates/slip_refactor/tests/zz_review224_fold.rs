//! Review 224 probes (not for merge). Fixture copied from relocate_fold.rs.
#![allow(dead_code, unused_imports, clippy::all)]

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::migrate::{
    BlockDisposition, BlockRefusalKind, DefinedFact, FACT_KIND_DEFINED, FACT_KIND_MEMBERS,
    FACT_KIND_OWNERSHIP, FACT_KIND_USED_DECLARED_ONLY, FactBlob, LocalResident, MembersFact,
    MigrateRule, OwnershipFact, Policy, StayReason, UsedDeclaredOnlyFact, local_unit_key,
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

/// The tree of `files` with every file owned, and the extract of its observer `main`.
fn try_extract(name: &str, files: &[(&str, &str)], main: &str) -> Result<ObserverFacts, String> {
    try_extract_as(name, files, main, false)
}

/// [`try_extract`], with the main file's subject path `<stdin>` when `main_as_stdin`.
fn try_extract_as(
    name: &str,
    files: &[(&str, &str)],
    main: &str,
    main_as_stdin: bool,
) -> Result<ObserverFacts, String> {
    let bytes: Vec<(&str, &[u8])> = files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), name, &bytes).expect("create tree");
    let root = tree.root().to_string_lossy().into_owned();
    let ownership =
        Ownership { owned: vec![root.into_bytes()], readonly: Vec::new(), rebuilt: Vec::new() };
    let obs = tree.observer(main, "c++20", &[]);
    extract_observer_as(&obs, &rule(), &ownership, main_as_stdin).1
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
            let (mut shard, obs_facts) = extract_observer(&obs, &r, &ownership);
            let obs_facts = obs_facts.expect("extract_facts succeeded");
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
// Review 224 probes.

fn all_names(fx: &Fixture) -> Vec<(Digest, Digest, String, bool, String)> {
    // (fold key, raw key, name, local, file)
    let mut out = BTreeMap::new();
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(payload) = blob.row(FACT_KIND_OWNERSHIP) {
                let fact = OwnershipFact::from_bytes(payload).unwrap();
                let file = String::from_utf8_lossy(&blob.file).into_owned();
                for ent in fact.entities {
                    out.entry(ent.key).or_insert((ent.key, ent.name, false, file.clone(), ent.is_unit));
                }
                for ent in fact.local {
                    let scoped = local_unit_key(&ent.key, &blob.file);
                    out.entry(scoped).or_insert((ent.key, ent.name, true, file.clone(), ent.is_unit));
                }
            }
        }
    }
    let v: Vec<_> = out
        .into_iter()
        .map(|(k, (raw, name, local, file, unit))| {
            eprintln!("  {k} raw={} local={local} unit={unit} {name}  [{file}]", &raw.to_string()[..16]);
            (k, raw, name, local, file)
        })
        .collect();
    v
}

fn run(fx: &Fixture, policy: &str) -> Result<FoldOutput, FoldError> {
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse(policy).unwrap();
    let r = fx.fold_with(&mut opts);
    match &r {
        Ok(o) => eprintln!("policy {policy:?}: OK stay={:?} notes={:?}", o.stay_set.entries.iter().map(|e| (e.key.to_string()[..16].to_owned(), e.reasons.clone())).collect::<Vec<_>>(), o.notes),
        Err(e) => eprintln!("policy {policy:?}: ERR {e}"),
    }
    r
}

/// Q1/Q2: `operator<` specialised on a global unnamed-namespace class. Its display
/// name `legacy::operator<<(anonymous namespace)::X>(...)` is classified as
/// `operator<<` with a parameter list, so it is indexed under the base name
/// `legacy::operator<<`, and `stay legacy::operator<<` (the stream operator's
/// overload set) pins it too.
#[test]
fn zz_review224_p1_operator_less_spec_on_global_anon_type() {
    let fx = Fixture::build(
        "zz224_p1",
        &[(
            "a.cpp",
            "namespace { struct X {}; }\n\
             inline auto glam = [] { return 0; };\n\
             namespace legacy {\n\
             struct S {};\n\
             inline int operator<<(S, int) { return 1; }\n\
             template <class T> bool operator<(T, T) { return true; }\n\
             template <> bool operator< <X>(X, X) { return false; }\n\
             template <> bool operator< <decltype(glam)>(decltype(glam), decltype(glam)) { return false; }\n\
             }\n\
             int use() { return (legacy::S{} << 1) + legacy::operator<(X{}, X{}) + legacy::operator<(glam, glam); }\n",
        )],
        &[("a.cpp", &[])],
    );
    let names = all_names(&fx);
    let spec_keys: Vec<Digest> = names
        .iter()
        .filter(|(_, _, n, _, _)| n.contains("operator<") && !n.contains("operator<<(legacy::S"))
        .filter(|(_, _, n, _, _)| n.contains('X') || n.contains("lambda"))
        .map(|(k, ..)| *k)
        .collect();
    eprintln!("spec keys: {spec_keys:?}");
    let out = run(&fx, "stay legacy::operator<<\n").expect("fold");
    let leaked: Vec<_> = spec_keys.iter().filter(|k| out.stay_set.contains(k)).collect();
    assert!(leaked.is_empty(), "`stay legacy::operator<<` pinned operator< specialisations: {leaked:?}");
}

/// Q1: two TU-local functions with one full name in two .cpp files.
#[test]
fn zz_review224_p2_tu_local_two_cpp() {
    let src = "namespace legacy { static int helper(int x) { return x; } int f(); }\n";
    let fx = Fixture::build(
        "zz224_p2",
        &[
            ("a.cpp", &format!("{src}int legacy::f() {{ return helper(1); }}\n")),
            ("b.cpp", &format!("{src}int g() {{ return legacy::helper(2); }}\n")),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    all_names(&fx);
    let r = run(&fx, "stay legacy::helper(int)\n");
    let base = run(&fx, "stay legacy::helper\n");
    assert!(matches!(&r, Err(FoldError::PolicyAmbiguous { matches, .. }) if matches.len() == 2), "{r:?}");
    assert!(base.is_ok());
}

/// Q1: a TU-local function in a header included by two TUs is one unit.
#[test]
fn zz_review224_p2b_tu_local_in_header_two_tus() {
    let fx = Fixture::build(
        "zz224_p2b",
        &[
            ("h.h", "#pragma once\nnamespace legacy { static int hs(int x) { return x; } namespace { int an(int x) { return x; } } }\n"),
            ("a.cpp", "#include \"h.h\"\nint a() { return legacy::hs(1) + legacy::an(1); }\n"),
            ("b.cpp", "#include \"h.h\"\nint b() { return legacy::hs(2) + legacy::an(2); }\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    all_names(&fx);
    let r = run(&fx, "stay legacy::hs(int)\n");
    let r2 = run(&fx, "stay legacy::(anonymous namespace)::an(int)\n");
    assert!(r.is_ok(), "header static refused: {r:?}");
    assert!(r2.is_ok(), "header unnamed-ns fn refused: {r2:?}");
}

/// Q1: base-name entries over entities that have no overload set: two TU-local
/// variables, and namespace-scope closure types.
#[test]
fn zz_review224_p3_base_name_non_functions() {
    let fx = Fixture::build(
        "zz224_p3",
        &[
            ("a.cpp", "namespace legacy { static int counter = 1; inline auto la = [] { return 1; }; inline auto lb = [] { return 2; }; }\nint a() { return legacy::counter + legacy::la() + legacy::lb(); }\n"),
            ("b.cpp", "namespace legacy { static int counter = 2; }\nint b() { return legacy::counter; }\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    all_names(&fx);
    let r = run(&fx, "stay legacy::counter\n");
    let r2 = run(&fx, "stay legacy::(lambda)\n");
    eprintln!("counter -> {:?}", r.as_ref().map(|o| o.stay_set.entries.len()));
    eprintln!("(lambda) -> {:?}", r2.as_ref().map(|o| o.stay_set.entries.len()));
}

/// Q1/Q3: `@<raw KeyId>` of a TU-local unit names nothing; `@<scoped>` names one.
#[test]
fn zz_review224_p4_key_of_tu_local() {
    let src = "namespace legacy { static int helper(int x) { return x; } }\n";
    let fx = Fixture::build(
        "zz224_p4",
        &[
            ("a.cpp", &format!("{src}int a() {{ return legacy::helper(1); }}\n")),
            ("b.cpp", &format!("{src}int b() {{ return legacy::helper(2); }}\n")),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let (raw, scoped_a) = fx.local_key_in("legacy::helper", "a.cpp");
    let (_, scoped_b) = fx.local_key_in("legacy::helper", "b.cpp");
    let r = run(&fx, &format!("stay @{raw}\n"));
    assert!(matches!(r, Err(FoldError::PolicyNamesNothing { .. })), "{r:?}");
    let ra = run(&fx, &format!("stay @{scoped_a}\n")).unwrap();
    assert!(ra.stay_set.contains(&scoped_a) && !ra.stay_set.contains(&scoped_b));
}

/// N: two members of one class whose full names collide map to one unit, yet the
/// full-name entry is refused.
#[test]
fn zz_review224_p5_members_same_unit() {
    let fx = Fixture::build(
        "zz224_p5",
        &[(
            "a.cpp",
            "namespace legacy {\n\
             inline auto mk1() { struct L {}; return L{}; }\n\
             inline auto mk2() { struct L {}; return L{}; }\n\
             template <class T> struct TS {};\n\
             struct S { int m(TS<decltype(mk1())>) { return 1; } int m(TS<decltype(mk2())>) { return 2; } };\n\
             }\n\
             int use() { legacy::S s; return s.m(legacy::TS<decltype(legacy::mk1())>{}); }\n",
        )],
        &[("a.cpp", &[])],
    );
    all_names(&fx);
    let r = run(&fx, "stay legacy::S::m(legacy::TS<L>)\n");
    let r2 = run(&fx, "stay legacy::S::m(TS<L>)\n");
    eprintln!("{r:?} / {r2:?}");
}

/// Q1/M8: a template-argument-only full name (`legacy::ft<L>`, no parameter
/// list) that matches two function specialisations through the base-name index.
#[test]
fn zz_review224_p6_targs_only_via_by_base() {
    let fx = Fixture::build(
        "zz224_p6",
        &[(
            "a.cpp",
            "namespace legacy {\n\
             inline auto mk1() { struct L {}; return L{}; }\n\
             inline auto mk2() { struct L {}; return L{}; }\n\
             template <class T> inline int ft(T) { return 0; }\n\
             template <> inline int ft<decltype(mk1())>(decltype(mk1())) { return 1; }\n\
             template <> inline int ft<decltype(mk2())>(decltype(mk2())) { return 2; }\n\
             }\n\
             int use() { return legacy::ft(legacy::mk1()) + legacy::ft(legacy::mk2()); }\n",
        )],
        &[("a.cpp", &[])],
    );
    all_names(&fx);
    let r = run(&fx, "stay legacy::ft<L>\n");
    assert!(matches!(&r, Err(FoldError::PolicyAmbiguous { matches, .. }) if matches.len() == 2), "{r:?}");
}

/// Q1: an explicit specialisation on a TU's own unnamed-namespace class, in two
/// TUs. clang gives each internal linkage (two entities); does the fold see one
/// unit or two, and does the full-name pin refuse?
#[test]
fn zz_review224_p7_internal_spec_two_tus() {
    let h = "#pragma once\nnamespace legacy { template <class T> int f(T) { return 0; } }\n";
    let body = |n: i32| {
        format!(
            "#include \"h.h\"\nnamespace {{ struct X {{}}; }}\n\
             template <> int legacy::f<X>(X) {{ return {n}; }}\n\
             int use{n}() {{ return legacy::f(X{{}}); }}\n"
        )
    };
    let fx = Fixture::build(
        "zz224_p7",
        &[("h.h", h), ("a.cpp", &body(1)), ("b.cpp", &body(2))],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let names = all_names(&fx);
    let specs: Vec<_> = names.iter().filter(|(_, _, n, _, _)| n.starts_with("legacy::f<")).collect();
    eprintln!("specs: {specs:?}");
    let r = run(&fx, "stay legacy::f<(anonymous namespace)::X>((anonymous namespace)::X)\n");
    eprintln!("{r:?}");
    assert_eq!(specs.len(), 2, "two internal-linkage specialisations folded into {} unit(s)", specs.len());
}

/// P7 with the specialisations written inside `namespace legacy` blocks.
#[test]
fn zz_review224_p7b_internal_spec_two_tus_in_blocks() {
    let h = "#pragma once\nnamespace legacy { template <class T> int f(T) { return 0; } }\n";
    let body = |n: i32| {
        format!(
            "#include \"h.h\"\nnamespace {{ struct X {{}}; }}\n\
             namespace legacy {{ template <> int f<X>(X) {{ return {n}; }} }}\n\
             int use{n}() {{ return legacy::f(X{{}}); }}\n"
        )
    };
    let fx = Fixture::build(
        "zz224_p7b",
        &[("h.h", h), ("a.cpp", &body(1)), ("b.cpp", &body(2))],
        &[("a.cpp", &[]), ("b.cpp", &[])],
    );
    let names = all_names(&fx);
    let specs: Vec<_> = names.iter().filter(|(_, _, n, _, _)| n.starts_with("legacy::f<")).collect();
    let out = fx.fold_default();
    let files: Vec<String> = out.basis.files.iter().map(|p| String::from_utf8_lossy(&p.file).rsplit('/').next().unwrap().to_owned()).collect();
    eprintln!("specs={} files={files:?}", specs.len());
    for (f, part) in &out.file_parts { eprintln!("{} {:?}", String::from_utf8_lossy(f).rsplit('/').next().unwrap(), part.blocks.iter().map(|b| (&b.disposition, &b.refusals)).collect::<Vec<_>>()); }
    assert_eq!(specs.len(), 2, "two internal-linkage specialisations folded into {} unit(s)", specs.len());
}
