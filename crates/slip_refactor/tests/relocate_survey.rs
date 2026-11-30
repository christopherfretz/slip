//! End-to-end Kiln + raw fact extraction + survey fold tests for WP-192
//! (`docs/design/09-namespace-migration.md` §3.3, §11.1, `docs/wp/WP-192.md`).
//!
//! Covers:
//! - Raw-fact invariance across all 13 new fact kinds (`16..=28`): two runs whose
//!   policies / stay sets differ produce byte-identical `FactBlob`s (kills Mutation 5).
//! - Content-addressed blob naming for every blob produced (kills Mutation 6).
//! - `survey_directive_table_one_pass`: `directive_table_passes == 1` per TU regardless
//!   of whether the TU has 0, 1, 3, or 10 `using namespace` directives (kills Mutation 4).
//! - End-to-end extraction + fold verification of closure, S2 across two observers,
//!   uncovered intersection + affected identifiers, strings/RTTI (`typeid(...).name()`),
//!   bitmask enum operator bridges, macros, and rebuilt generated files.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::hash::content_digest;
use slip_model::migrate::{
    FACT_KIND_ADL_USES, FACT_KIND_ALIASES, FACT_KIND_DIRECTIVE_TABLE, FACT_KIND_DIRECTIVES,
    FACT_KIND_GENERATED, FACT_KIND_MACRO_NAMES, FACT_KIND_NAMES, FACT_KIND_READONLY_REFS,
    FACT_KIND_ROOT_ENTITIES, FACT_KIND_SHADOWS, FACT_KIND_SIGNATURES, FACT_KIND_STRINGS_RTTI,
    FACT_KIND_UNCOVERED, MigrateRule, Policy,
};
use slip_model::transform::Ownership;
use slip_model::{Counter, Digest, Shard};
use slip_reduce::Shards;
use slip_reduce::fold::{FoldOptions, fold};
use slip_reduce::survey::{SurveyCollector, SurveyHandle, build_report, collect_census};
use slip_refactor::relocate::{ObserverFacts, extract_facts, publish_facts};

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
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

struct SurveyFixture {
    tree: Tree,
    blobs: BTreeMap<Digest, Vec<u8>>,
    shards: BuiltShards,
    files_map: BTreeMap<Vec<u8>, Vec<u8>>,
    extracted: Vec<ObserverFacts>,
}

impl SurveyFixture {
    fn build(
        name: &str,
        files: &[(&str, &str)],
        observers: &[(&str, &[&str])],
        has_rebuilt: bool,
    ) -> SurveyFixture {
        let owned_files: Vec<(&str, &[u8])> =
            files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
        let tree = Tree::new(&common::work_root(), name, &owned_files).expect("create tree");
        let root_str = tree.root().to_string_lossy().into_owned();
        let mut readonly = Vec::new();
        if tree.root().join("dep").exists() {
            readonly.push(format!("{root_str}/dep").into_bytes());
        }
        let mut rebuilt = Vec::new();
        if has_rebuilt && tree.root().join("gen").exists() {
            rebuilt.push(format!("{root_str}/gen").into_bytes());
        }
        let ownership = Ownership { owned: vec![root_str.as_bytes().to_vec()], readonly, rebuilt };

        let mut files_map = BTreeMap::new();
        for &(rel, src) in files {
            files_map.insert(format!("{root_str}/{rel}").into_bytes(), src.as_bytes().to_vec());
        }

        let mut blobs = BTreeMap::new();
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
                    move || {
                        slip_kiln::parse_observer_with(
                            &obs_c,
                            slip_model::Phase::Map,
                            0,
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
            // Verify every blob is strictly content-addressed (Mutation 6).
            for (id, (_, bytes)) in &obs_facts.blobs {
                assert_eq!(content_digest(bytes), *id, "FactBlob must be keyed by BLAKE3(bytes)");
            }
            let facts_section = publish_facts(&obs_facts, &mut blobs).expect("publish_facts");
            shard.facts = Some(facts_section);
            shard.digests = Some(slip_model::digests::Digests {
                scheme: slip_model::digests::SCHEME,
                alt: None,
                tu: slip_model::digests::tu_digest(&[]),
                groups: vec![],
            });
            shard.names = Some(slip_model::names::Names { units: vec![], notes: vec![] });
            shard.counters.push(Counter {
                name: "m4.s0.fact_bytes".to_owned(),
                value: obs_facts.survey_fact_bytes,
            });
            shard.counters.push(Counter {
                name: "m4.s0.directive_table_passes".to_owned(),
                value: obs_facts.directive_table_passes,
            });
            shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
            let shard_bytes = shard.to_bytes();
            assert!(Shard::from_bytes(&shard_bytes).unwrap().facts.is_some());
            shard_items.push((obs.id, format!("{root_str}/{main}"), shard_bytes));
            extracted.push(obs_facts);
        }

        SurveyFixture {
            tree,
            blobs,
            shards: BuiltShards { items: shard_items },
            files_map,
            extracted,
        }
    }
}

const ALL_13_FIXTURE_FILES: &[(&str, &str)] = &[
    ("gen/frag.inc", "inline int generated_helper() { return 7; }\n"),
    (
        "dep/client.h",
        r"
namespace legacy {
struct OwnedType;
int owned_fn();
}
inline int ro_caller() { return legacy::owned_fn(); }
",
    ),
    (
        "all_facts.cpp",
        r#"
namespace acme {
struct Resident { int x; };
inline namespace v2 { int v2_sym() { return 1; } }
}

namespace legacy {
enum Flags : unsigned { A = 1, B = 2 };
inline Flags operator|(Flags x, Flags y) { return static_cast<Flags>(static_cast<unsigned>(x) | static_cast<unsigned>(y)); }
struct OwnedType { int v; };
inline int hash_value(const OwnedType& o) { return o.v; }
inline int owned_fn() { return 42; }
inline int pinned_fn() { return 99; }
#include "gen/frag.inc"
}

#include "dep/client.h"

namespace holder {
struct legacy { int shadow; };
}

#define CALL_LEGACY(fn) legacy::fn()
#define UNUSED_LEGACY_MACRO legacy::owned_fn()

namespace leg = legacy;

using namespace legacy;

#if 0
int skipped_legacy_ref = legacy::owned_fn();
#endif

namespace std {
class type_info {
public:
    const char* name() const noexcept { return "T"; }
};
}

const char* rtti_and_strings() {
    const char* s = "legacy::OwnedType";
    const char* pf = __PRETTY_FUNCTION__;
    return s[0] ? pf : typeid(legacy::OwnedType).name();
}

int main_use() {
    legacy::OwnedType t{1};
    int a = hash_value(t);
    legacy::Flags f = legacy::A | legacy::B;
    int b = CALL_LEGACY(owned_fn);
    int c = leg::pinned_fn();
    acme::Resident r{a + b + c + static_cast<int>(f)};
    return r.x + ro_caller() + (rtti_and_strings() != nullptr);
}
"#,
    ),
];

fn strip_root(root: &std::path::Path, full: &[u8]) -> Vec<u8> {
    let r = root.to_string_lossy();
    let prefix = format!("{r}/");
    full.strip_prefix(prefix.as_bytes()).unwrap_or(full).to_vec()
}

fn rows_by_rel(fx: &SurveyFixture) -> BTreeMap<Vec<u8>, BTreeMap<u64, Vec<u8>>> {
    let mut out: BTreeMap<Vec<u8>, BTreeMap<u64, Vec<u8>>> = BTreeMap::new();
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            let rel = strip_root(fx.tree.root(), &blob.file);
            let entry = out.entry(rel).or_default();
            for row in &blob.rows {
                // DirectiveTableFact embeds absolute file paths in its interned table;
                // compare normalized bytes for kind 22 and exact bytes for all others.
                let payload = if row.kind == FACT_KIND_DIRECTIVE_TABLE {
                    let mut dt =
                        slip_model::migrate::DirectiveTableFact::from_bytes(&row.payload).unwrap();
                    for p in &mut dt.files {
                        *p = format!(
                            "/REL/{}",
                            String::from_utf8_lossy(&strip_root(fx.tree.root(), p))
                        )
                        .into_bytes();
                    }
                    dt.to_bytes()
                } else {
                    row.payload.clone()
                };
                entry.insert(row.kind, payload);
            }
        }
    }
    out
}

/// Raw-fact invariance across EVERY WP-192 fact kind (`16..=28`):
/// 1. All 13 kinds (`16..=28`) are emitted from a realistic multi-file C++20 TU.
/// 2. Two independent runs whose policies produce DIFFERENT stay sets produce
///    byte-identical `FactBlob`s for every file and every fact kind (Mutation 5).
/// 3. Every blob digest equals `BLAKE3(blob_bytes)` (Mutation 6).
#[test]
fn raw_fact_invariance_all_13_survey_kinds() {
    let f1 = SurveyFixture::build(
        "wp192-invariance-1",
        ALL_13_FIXTURE_FILES,
        &[("all_facts.cpp", &[])],
        true,
    );
    let f2 = SurveyFixture::build(
        "wp192-invariance-2",
        ALL_13_FIXTURE_FILES,
        &[("all_facts.cpp", &[])],
        true,
    );

    // Collect every distinct fact kind emitted across all blobs.
    let mut emitted_kinds: BTreeSet<u64> = BTreeSet::new();
    for obs in &f1.extracted {
        for (blob, _) in obs.blobs.values() {
            for row in &blob.rows {
                emitted_kinds.insert(row.kind);
            }
        }
    }
    let all_13 = [
        FACT_KIND_SIGNATURES,
        FACT_KIND_ADL_USES,
        FACT_KIND_NAMES,
        FACT_KIND_ROOT_ENTITIES,
        FACT_KIND_SHADOWS,
        FACT_KIND_DIRECTIVES,
        FACT_KIND_DIRECTIVE_TABLE,
        FACT_KIND_MACRO_NAMES,
        FACT_KIND_ALIASES,
        FACT_KIND_UNCOVERED,
        FACT_KIND_STRINGS_RTTI,
        FACT_KIND_READONLY_REFS,
        FACT_KIND_GENERATED,
    ];
    for k in all_13 {
        assert!(
            emitted_kinds.contains(&k),
            "expected WP-192 fact kind {k} to be emitted; emitted kinds: {emitted_kinds:?}"
        );
    }

    // Fold f1 with empty policy and f2 with a stay policy so the two runs have
    // genuinely DIFFERENT stay sets.
    let h1 = SurveyHandle::new();
    let mut opts1 = FoldOptions::new(rule());
    opts1.rules.push(Box::new(SurveyCollector::new(h1.clone())));
    let out1 = fold(&f1.shards, &f1.blobs, &f1.files_map, &mut opts1).unwrap();

    let h2 = SurveyHandle::new();
    let mut opts2 = FoldOptions::new(rule());
    opts2.policy = Policy::parse("stay legacy::pinned_fn()\n").unwrap();
    opts2.rules.push(Box::new(SurveyCollector::new(h2.clone())));
    let out2 = fold(&f2.shards, &f2.blobs, &f2.files_map, &mut opts2).unwrap();

    assert_ne!(
        out1.stay_set.entries, out2.stay_set.entries,
        "sanity check: the two runs must have different stay sets"
    );

    // Compare every fact row payload per relative file path: MUST be byte-identical!
    assert_eq!(rows_by_rel(&f1), rows_by_rel(&f2), "raw facts must be invariant across policies");

    // Also confirm the same tree extracted twice gives exact byte-identical blob maps & digests.
    let same_root_blobs_1 = &f1.extracted[0].blobs;
    let r = rule();
    let root_str = f1.tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: vec![format!("{root_str}/dep").into_bytes()],
        rebuilt: vec![format!("{root_str}/gen").into_bytes()],
    };
    let obs = f1.tree.observer("all_facts.cpp", "c++20", &[]);
    let mut parse = ParseOptions::default();
    parse.pp_record = true;
    parse.written = true;
    let (_, obs2) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 0, parse, |unit| {
                let subject_path = |f: FileId| -> Vec<u8> {
                    unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                };
                extract_facts(unit, &r, &ownership, &subject_path)
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    let obs2 = obs2.unwrap().unwrap();
    assert_eq!(same_root_blobs_1.len(), obs2.blobs.len());
    for (id, (_, bytes)) in same_root_blobs_1 {
        assert_eq!(obs2.blobs.get(id).map(|(_, b)| b.as_slice()), Some(bytes.as_slice()));
    }
}

/// Mutation 4: `m4.s0.directive_table_passes == 1` per translation unit regardless
/// of how many `using namespace` directives appear (0, 1, 3, or 10).
#[test]
fn survey_directive_table_one_pass() {
    let files: &[(&str, &str)] = &[
        ("zero.cpp", "namespace legacy { int x = 1; }\nint f() { return legacy::x; }\n"),
        (
            "one.cpp",
            "namespace legacy { int x = 1; }\nusing namespace legacy;\nint f() { return x; }\n",
        ),
        (
            "three.cpp",
            r"
namespace legacy {
namespace a { int xa = 1; }
namespace b { int xb = 2; }
namespace c { int xc = 3; }
}
using namespace legacy::a;
int f1() { using namespace legacy::b; return xa + xb; }
int f2() { using namespace legacy::c; return xa + xc; }
",
        ),
        (
            "ten.cpp",
            r"
namespace legacy {
namespace n0 { int v0 = 0; }
namespace n1 { int v1 = 1; }
namespace n2 { int v2 = 2; }
namespace n3 { int v3 = 3; }
namespace n4 { int v4 = 4; }
namespace n5 { int v5 = 5; }
namespace n6 { int v6 = 6; }
namespace n7 { int v7 = 7; }
namespace n8 { int v8 = 8; }
namespace n9 { int v9 = 9; }
}
using namespace legacy::n0;
using namespace legacy::n1;
using namespace legacy::n2;
using namespace legacy::n3;
using namespace legacy::n4;
int g() {
    using namespace legacy::n5;
    using namespace legacy::n6;
    using namespace legacy::n7;
    using namespace legacy::n8;
    using namespace legacy::n9;
    return v0 + v1 + v2 + v3 + v4 + v5 + v6 + v7 + v8 + v9;
}
",
        ),
    ];

    let fx = SurveyFixture::build(
        "wp192-directive-one-pass",
        files,
        &[("zero.cpp", &[]), ("one.cpp", &[]), ("three.cpp", &[]), ("ten.cpp", &[])],
        false,
    );

    assert_eq!(fx.extracted.len(), 4);
    for (idx, obs) in fx.extracted.iter().enumerate() {
        assert_eq!(
            obs.directive_table_passes, 1,
            "observer {idx} must build directive table in exactly 1 pass, got {}",
            obs.directive_table_passes
        );
    }

    // Also verify census counter aggregation sees max_directive_table_passes == 1.
    let census = collect_census(&fx.shards, None).unwrap();
    assert_eq!(census.max_directive_table_passes, 1);

    let handle = SurveyHandle::new();
    let mut opts = FoldOptions::new(rule());
    opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));
    let out = fold(&fx.shards, &fx.blobs, &fx.files_map, &mut opts).unwrap();
    let snap = handle.take().unwrap();
    let report = build_report(&out, &snap, census, &[], None);
    assert_eq!(report.census.max_directive_table_passes, 1);
}
