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

fn dump(fx: &Fixture, out: &FoldOutput, rel: &str) {
    let p = fx.path(rel);
    match out.file_parts.get(&p) {
        None => eprintln!("[{rel}] no file part"),
        Some(part) => {
            for b in &part.blocks {
                eprintln!(
                    "[{rel}] block open={} body=[{},{}) disp={:?} runs={:?}",
                    b.open_offset, b.body_lo, b.body_hi, b.disposition,
                    b.runs.iter().map(|r| (r.lo, r.hi, r.keys.len())).collect::<Vec<_>>()
                );
            }
        }
    }
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if blob.file == p {
                if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                    let f = MembersFact::from_bytes(pl).unwrap();
                    for op in &f.openings {
                        eprintln!(
                            "  fact opening path={:?} open={} members={} barriers={:?} skipped={}",
                            op.namespace_path.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>(),
                            op.open_offset, op.members.len(), op.barriers, op.has_skipped_group
                        );
                    }
                }
            }
        }
    }
}

// P1: a stayer nested in an inner opening; outer opening has no direct stayer.
#[test]
fn zz_nested_stayer_outer_disposition() {
    let fx = Fixture::build(
        "zz_nested",
        &[
            ("dep/dep.h", "namespace legacy { namespace a { struct Dep {}; } }\n"),
            ("h.h", "namespace legacy {\nnamespace a {\nstruct Dep;\n}\nstruct Mine {};\n}\n"),
            ("a.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out = fx.fold_default();
    dump(&fx, &out, "h.h");
    let dep = fx.key_named("legacy::a::Dep");
    assert!(out.stay_set.contains(&dep));
    let part = out.file_parts.get(&fx.path("h.h")).unwrap();
    let outer = part.blocks.iter().find(|b| b.open_offset == 0).unwrap();
    assert_ne!(outer.disposition, BlockDisposition::AllMovers, "outer opening renamed although a stayer lies inside it");
}

// P2: nested-form opening `namespace legacy::a {`.
#[test]
fn zz_nested_form_opening() {
    let fx = Fixture::build(
        "zz_nested_form",
        &[
            ("dep/dep.h", "namespace legacy { namespace a { struct Dep {}; } }\n"),
            ("h.h", "namespace legacy::a {\nstruct Dep;\nstruct Mine {};\n}\n"),
            ("a.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out = fx.fold_default();
    dump(&fx, &out, "h.h");
    let part = out.file_parts.get(&fx.path("h.h")).unwrap();
    assert!(part.blocks.iter().any(|b| b.disposition == BlockDisposition::Mixed));
}

// P3: skipped #else group with every visible member a stayer.
#[test]
fn zz_skipped_else_group() {
    let fx = Fixture::build(
        "zz_skip_else",
        &[
            ("dep/dep.h", "namespace legacy { struct Dep {}; }\n"),
            ("h.h", "namespace legacy {\n#if 1\nstruct Dep;\n#else\nstruct Hidden {};\n#endif\n}\n"),
            ("a.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out = fx.fold_default();
    dump(&fx, &out, "h.h");
    let part = out.file_parts.get(&fx.path("h.h")).unwrap();
    assert_eq!(part.blocks[0].disposition, BlockDisposition::Mixed, "skipped #else group missed");
}

// P3b: skipped #elif group.
#[test]
fn zz_skipped_ifdef_taken_else() {
    let fx = Fixture::build(
        "zz_skip_ifdef",
        &[
            ("dep/dep.h", "namespace legacy { struct Dep {}; }\n"),
            ("h.h", "namespace legacy {\nstruct Dep;\n#ifndef NOPE\nstruct Dep;\n#else\nstruct Hidden {};\n#endif\n}\n"),
            ("a.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out = fx.fold_default();
    dump(&fx, &out, "h.h");
    let part = out.file_parts.get(&fx.path("h.h")).unwrap();
    assert_eq!(part.blocks[0].disposition, BlockDisposition::Mixed, "skipped #else group missed");
}

// P4: a dependency's declared-only function: S1 + S2, is it in `kept`?
#[test]
fn zz_kept_dependency_declared_only() {
    let fx = Fixture::build(
        "zz_kept_dep",
        &[
            ("dep/dep.h", "namespace legacy { void depfn(int); template <class T> struct Tr {}; }\n"),
            ("h.h", "namespace legacy { struct Mine {}; }\n"),
            ("a.cpp", "#include \"dep.h\"\n#include \"h.h\"\nvoid g() { legacy::depfn(1); }\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out = fx.fold_default();
    let k = fx.key_named("legacy::depfn");
    eprintln!("depfn reasons {:?} kept={}", out.stay_set.get(&k), out.stay_set.kept.binary_search(&k).is_ok());
    assert!(out.stay_set.kept.binary_search(&k).is_err(), "dependency-everywhere entity in kept");
}

// P4b: an owned specialisation of a dependency's template, in kept?
#[test]
fn zz_kept_dependency_specialisation() {
    let fx = Fixture::build(
        "zz_kept_spec",
        &[
            ("dep/dep.h", "namespace legacy { template <class T> struct Tr {}; }\n"),
            ("h.h", "#include \"dep.h\"\nnamespace legacy { struct Mine {}; template <> struct Tr<Mine> {}; }\n"),
            ("a.cpp", "#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out = fx.fold_default();
    dump(&fx, &out, "h.h");
    for e in &out.stay_set.entries {
        eprintln!("stay {} {:?} kept={}", e.key, e.reasons, out.stay_set.kept.binary_search(&e.key).is_ok());
    }
}

// P5: residents include dependency entities under `to`?
#[test]
fn zz_residents_dependency() {
    let fx = Fixture::build(
        "zz_res_dep",
        &[
            ("dep/acme.h", "namespace acme { struct DepThing {}; }\n"),
            ("h.h", "namespace legacy { struct Mine {}; }\n"),
            ("a.cpp", "#include \"acme.h\"\n#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out = fx.fold_default();
    eprintln!("residents existing={:?} local={:?}", out.residents.existing.len(), out.residents.existing_local.len());
    assert!(out.residents.existing.is_empty(), "dependency entity under `to` recorded as a resident");
}

// P6: C++03 noncopyable idiom: undefined private copy ctor.
#[test]
fn zz_s2_member_function() {
    let fx = Fixture::build(
        "zz_s2_member",
        &[
            ("h.h", "namespace legacy {\nclass C {\n  C(const C &);\npublic:\n  C() {}\n};\n}\n"),
            ("a.cpp", "#include \"h.h\"\nlegacy::C c;\n"),
        ],
        &[("a.cpp", &[])],
    );
    let out = fx.fold_default();
    dump(&fx, &out, "h.h");
    for e in &out.stay_set.entries {
        eprintln!("stay {} {:?}", e.key, e.reasons);
    }
    let c = fx.key_named("legacy::C");
    eprintln!("C stays={}", out.stay_set.contains(&c));
}

// P7: policy with spaces in a signature; design syntax `stay ns::*`.
#[test]
fn zz_policy_forms() {
    let fx = Fixture::build(
        "zz_pol",
        &[
            ("h.h", "namespace legacy {\nstruct Mine {};\nint hash_value(const Mine &m);\nnamespace compat { struct Old {}; }\n}\n"),
            ("a.cpp", "#include \"h.h\"\n"),
        ],
        &[("a.cpp", &[])],
    );
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                for e in OwnershipFact::from_bytes(pl).unwrap().entities {
                    eprintln!("entity name={:?}", e.name);
                }
            }
        }
    }
    for text in [
        "stay legacy::hash_value(const legacy::Mine &)\n",
        "stay legacy::hash_value(const legacy::Mine&)\n",
        "stay legacy::compat::*\n",
        "stay legacy::compat\n",
        "stay-namespace legacy::compat\n",
        "stay-namespace legacy::nonexistent_ns\n",
    ] {
        let mut opts = FoldOptions::new(rule());
        match Policy::parse(text) {
            Err(e) => eprintln!("{text:?} parse error {e}"),
            Ok(p) => {
                opts.policy = p;
                match fx.fold_with(&mut opts) {
                    Ok(o) => eprintln!("{text:?} ok stay={}", o.stay_set.entries.len()),
                    Err(e) => eprintln!("{text:?} fold error {e}"),
                }
            }
        }
    }
}

// P8: owned out-of-line member definition of a staying class, inside a `legacy` block.
#[test]
fn zz_out_of_line_member_of_stayer() {
    let fx = Fixture::build(
        "zz_ool",
        &[
            ("dep/dep.h", "namespace legacy { struct Dep { void f(); static int x; }; }\n"),
            ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\nvoid Dep::f() {}\nint Dep::x = 0;\nstruct Mine {};\n}\n"),
        ],
        &[("c.cpp", &[])],
    );
    let out = fx.fold_default();
    dump(&fx, &out, "c.cpp");
    let part = out.file_parts.get(&fx.path("c.cpp")).unwrap();
    assert_eq!(part.blocks[0].disposition, BlockDisposition::Mixed, "out-of-line member of a stayer treated as a mover");
}

// P9: cost of extract_facts relative to the parse on a TU with real headers.
#[test]
fn zz_cost_extract_vs_parse() {
    let src = "#include <vector>\n#include <map>\n#include <string>\n#include <memory>\n#include <algorithm>\n#include <functional>\n#include <unordered_map>\n#include <iostream>\n\
namespace legacy {\nstruct A { std::vector<int> v; void f(); };\ntemplate <class T> struct B { T t; };\ntemplate <> struct B<int> { int t; };\nvoid A::f() { v.push_back(1); }\nint g(const A &);\n}\n\
namespace legacy { namespace x { struct C {}; } }\nint main() { legacy::A a; a.f(); std::map<std::string, int> m; m[\"a\"] = 1; return 0; }\n";
    let tree = Tree::new(&common::work_root(), "zz_cost", &[("a.cpp", src.as_bytes())]).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership { owned: vec![root_str.as_bytes().to_vec()], readonly: Vec::new(), rebuilt: Vec::new() };
    for round in 0..3 {
        let obs = tree.observer("a.cpp", "c++20", &[]);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let r = rule();
        let own = ownership.clone();
        let (total, facts_t, nblobs, nbytes) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let t0 = std::time::Instant::now();
                let mut ft = std::time::Duration::ZERO;
                let mut nb = 0usize;
                let mut by = 0usize;
                let _ = slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                    let subject_path = |f: FileId| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
                    let t1 = std::time::Instant::now();
                    let f = extract_facts(unit, &r, &own, &subject_path).unwrap();
                    ft = t1.elapsed();
                    nb = f.blobs.len();
                    by = f.blobs.values().map(|(_, b)| b.len()).sum();
                })
                .unwrap();
                (t0.elapsed(), ft, nb, by)
            })
            .unwrap()
            .join()
            .unwrap();
        eprintln!("round {round}: total {:.3}s extract_facts {:.3}s ({:.1}% of the rest) blobs {nblobs} bytes {nbytes}",
            total.as_secs_f64(), facts_t.as_secs_f64(), 100.0 * facts_t.as_secs_f64() / (total - facts_t).as_secs_f64());
    }
}

// P10: many openings x many pp records (openings x records scan in members.rs).
#[test]
fn zz_cost_many_openings() {
    for n in [10usize, 400, 1600] {
        let mut src = String::from("#include <vector>\n#include <map>\n#include <string>\n#include <iostream>\n#include <algorithm>\n#include <functional>\n");
        for i in 0..200 { src.push_str(&format!("#define ZZ_MACRO_{i} {i}\n")); }
        for i in 0..n { src.push_str(&format!("namespace legacy {{ struct S{i} {{ int v; }}; }}\n")); }
        src.push_str("int main() { return 0; }\n");
        let tree = Tree::new(&common::work_root(), &format!("zz_cost_open_{n}"), &[("a.cpp", src.as_bytes())]).unwrap();
        let root_str = tree.root().to_string_lossy().into_owned();
        let ownership = Ownership { owned: vec![root_str.as_bytes().to_vec()], readonly: Vec::new(), rebuilt: Vec::new() };
        let obs = tree.observer("a.cpp", "c++20", &[]);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let r = rule();
        let (total, facts_t, ndefs) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let t0 = std::time::Instant::now();
                let mut ft = std::time::Duration::ZERO;
                let mut nd = 0usize;
                let _ = slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                    let subject_path = |f: FileId| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
                    nd = unit.pp_record().map_or(0, |p| p.defs().len() + p.conds().len() + p.incs().len());
                    let t1 = std::time::Instant::now();
                    let _f = extract_facts(unit, &r, &ownership, &subject_path).unwrap();
                    ft = t1.elapsed();
                })
                .unwrap();
                (t0.elapsed(), ft, nd)
            })
            .unwrap()
            .join()
            .unwrap();
        eprintln!("openings {n}: pp records {ndefs}: total {:.3}s extract_facts {:.3}s ({:.1}% of the rest)",
            total.as_secs_f64(), facts_t.as_secs_f64(), 100.0 * facts_t.as_secs_f64() / (total - facts_t).as_secs_f64());
    }
}
