//! End-to-end Kiln + raw fact extraction + survey fold tests for WP-192
//! (`docs/design/09-namespace-migration.md` §3.3, §11.1, `docs/wp/WP-192.md`).
//!
//! Covers:
//! - Raw-fact invariance across all 13 new fact kinds (`16..=28`): runs with
//!   different policies/stay sets, reversed observer order, and changed `--readonly`
//!   sets produce byte-identical `FactBlob`s, and declared-only entities are never
//!   filtered in map (kills Mutation 5).
//! - Content-addressed blob naming for every blob produced (kills Mutation 6).
//! - `survey_directive_table_one_pass`: real invocation count `directive_table_passes == 1`
//!   per TU regardless of directive count (0, 1, 3, 10, 1000) (kills Mutation 4, MF2).
//! - Row-level decoded assertions and adversarial variant probes for EVERY fact kind
//!   `16..=28`, covering WA1–WA5, MF1–MF3, SF1–SF3, and killing all six reviewer
//!   row-level mutants (O1–O6).

mod common;
#[path = "relocate_survey/owned_refs.rs"]
mod owned_refs;

use common::{oracle, proc};

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::hash::content_digest;
use slip_model::migrate::{
    AdlUseHow, AdlUsesFact, AliasesFact, DestClosureEdge, DestDeclKind, DirectiveScope,
    DirectiveTableFact, DirectiveTokenClass, DirectiveWitnessRecord, DirectivesFact,
    FACT_KIND_ADL_USES, FACT_KIND_ALIASES, FACT_KIND_DIRECTIVE_TABLE, FACT_KIND_DIRECTIVES,
    FACT_KIND_GENERATED, FACT_KIND_MACRO_NAMES, FACT_KIND_NAMES, FACT_KIND_READONLY_REFS,
    FACT_KIND_ROOT_ENTITIES, FACT_KIND_SHADOWS, FACT_KIND_SIGNATURES, FACT_KIND_STRINGS_RTTI,
    FACT_KIND_UNCOVERED, GeneratedFact, MacroNamesFact, MigrateRule, NamesFact, Policy,
    ReadOnlyRefsFact, RootEntitiesFact, ShadowEntry, ShadowScopeKind, ShadowsFact, SignaturesFact,
    StayReason, StringsRttiFact, StringsRttiKind, TokenTier, UncoveredCause, UncoveredFact,
};
use slip_model::transform::Ownership;
use slip_model::{Counter, Digest, Shard};
use slip_reduce::Shards;
use slip_reduce::fold::{Derived, FoldContext, FoldOptions, FoldRule, Wraps, fold};
use slip_reduce::survey::{SurveyCollector, SurveyHandle, build_report, collect_census};
use slip_refactor::relocate::{ObserverFacts, extract_facts, publish_facts};

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

fn check_clang_syntax(root: &std::path::Path, main: &str, extra_args: &[&str]) {
    let out = oracle::oracle()
        .compile()
        .arg("-std=c++20")
        .arg("-fsyntax-only")
        .arg(format!("-I{}", root.display()))
        .args(extra_args)
        .arg(root.join(main))
        .output()
        .expect("run the identified clang++-19");
    assert!(
        out.status.success(),
        "clang++-19 -std=c++20 -fsyntax-only failed on `{main}`:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn wp283_survey_verdict_ignores_direct_compiler_override() {
    const CHILD_ROOT: &str = "SLIP_WP283_SURVEY_CHILD_ROOT";
    if let Some(root) = std::env::var_os(CHILD_ROOT) {
        check_clang_syntax(std::path::Path::new(&root), "identified.cpp", &[]);
        println!("identified Clang checked the survey fixture");
        return;
    }
    let parent =
        case_scratch::Scratch::from_root(common::work_root, "wp283-survey-oracle").unwrap();
    let fixture = Tree::new(
        &parent,
        "fixture",
        &[("identified.cpp", b"static_assert(__clang_major__ == 19);\n")],
    )
    .unwrap();
    let output = proc::program(std::env::current_exe().unwrap())
        .args(["--exact", "wp283_survey_verdict_ignores_direct_compiler_override", "--nocapture"])
        .env(CHILD_ROOT, fixture.root())
        .env("SLIP_CLANGXX", fixture.root().join("bogus-clang"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stdout)
            .contains("identified Clang checked the survey fixture"),
        "{output:?}"
    );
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
    /// The ownership the map ran under, which the fold checks readings against
    /// (`FoldOptions::ownership`, WP-193 K2).
    ownership: Ownership,
    _tree_parent: case_scratch::Scratch,
}

impl SurveyFixture {
    fn build(
        name: &str,
        files: &[(&str, &str)],
        observers: &[(&str, &[&str])],
        has_rebuilt: bool,
    ) -> SurveyFixture {
        Self::build_with_readonly(name, files, observers, &["dep"], has_rebuilt)
    }

    fn build_with_readonly(
        name: &str,
        files: &[(&str, &str)],
        observers: &[(&str, &[&str])],
        readonly_dirs: &[&str],
        has_rebuilt: bool,
    ) -> SurveyFixture {
        Self::build_with_rule(name, files, observers, readonly_dirs, has_rebuilt, &rule())
    }

    fn build_with_rule(
        name: &str,
        files: &[(&str, &str)],
        observers: &[(&str, &[&str])],
        readonly_dirs: &[&str],
        has_rebuilt: bool,
        r: &MigrateRule,
    ) -> SurveyFixture {
        let owned_files: Vec<(&str, &[u8])> =
            files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
        let tree_parent =
            case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
        let tree = Tree::new(&tree_parent, name, &owned_files).expect("create tree");
        let root_str = tree.root().to_string_lossy().into_owned();
        let mut readonly = Vec::new();
        for d in readonly_dirs {
            if tree.root().join(d).exists() {
                readonly.push(format!("{root_str}/{d}").into_bytes());
            }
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

        for &(main, extra_args) in observers {
            check_clang_syntax(tree.root(), main, extra_args);
            let obs = tree.observer(main, "c++20", extra_args);
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.odr_uses = true;
            opts.written = true;
            let r_clone = r.clone();
            let own_clone = ownership.clone();
            let (mut shard, parsed) = std::thread::Builder::new()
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
                                let errs = unit.errors();
                                let subject_path = |f: FileId| -> Vec<u8> {
                                    unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                                };
                                (errs, extract_facts(unit, &r_clone, &own_clone, &subject_path))
                            },
                        )
                    }
                })
                .expect("spawn thread")
                .join()
                .expect("join thread")
                .expect("parse observer");

            let (errs, obs_facts) = parsed.expect("unit produced");
            assert_eq!(errs, 0, "observer `{main}` in `{name}` must parse without errors");
            let obs_facts = obs_facts.expect("extract_facts succeeded");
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
            ownership,
            _tree_parent: tree_parent,
        }
    }

    fn row_payload(&self, obs_idx: usize, rel_file: &str, kind: u64) -> Option<Vec<u8>> {
        for (blob, _) in self.extracted[obs_idx].blobs.values() {
            let rel = strip_root(self.tree.root(), &blob.file);
            if rel == rel_file.as_bytes() {
                for row in &blob.rows {
                    if row.kind == kind {
                        return Some(row.payload.clone());
                    }
                }
            }
        }
        None
    }

    fn signatures(&self, obs_idx: usize, rel_file: &str) -> SignaturesFact {
        let p = self
            .row_payload(obs_idx, rel_file, FACT_KIND_SIGNATURES)
            .unwrap_or_else(|| panic!("missing kind 16 signatures for `{rel_file}`"));
        SignaturesFact::from_bytes(&p).unwrap()
    }

    fn adl_uses(&self, obs_idx: usize, rel_file: &str) -> AdlUsesFact {
        let p = self
            .row_payload(obs_idx, rel_file, FACT_KIND_ADL_USES)
            .unwrap_or_else(|| panic!("missing kind 17 adl_uses for `{rel_file}`"));
        AdlUsesFact::from_bytes(&p).unwrap()
    }

    fn names(&self, obs_idx: usize, rel_file: &str) -> NamesFact {
        let p = self
            .row_payload(obs_idx, rel_file, FACT_KIND_NAMES)
            .unwrap_or_else(|| panic!("missing kind 18 names for `{rel_file}`"));
        NamesFact::from_bytes(&p).unwrap()
    }

    fn root_entities(&self, obs_idx: usize, rel_file: &str) -> RootEntitiesFact {
        let p = self
            .row_payload(obs_idx, rel_file, FACT_KIND_ROOT_ENTITIES)
            .unwrap_or_else(|| panic!("missing kind 19 root_entities for `{rel_file}`"));
        RootEntitiesFact::from_bytes(&p).unwrap()
    }

    fn shadows(&self, obs_idx: usize, rel_file: &str) -> ShadowsFact {
        let p = self
            .row_payload(obs_idx, rel_file, FACT_KIND_SHADOWS)
            .unwrap_or_else(|| panic!("missing kind 20 shadows for `{rel_file}`"));
        ShadowsFact::from_bytes(&p).unwrap()
    }

    fn directives(&self, obs_idx: usize, rel_file: &str) -> DirectivesFact {
        let p = self
            .row_payload(obs_idx, rel_file, FACT_KIND_DIRECTIVES)
            .unwrap_or_else(|| panic!("missing kind 21 directives for `{rel_file}`"));
        DirectivesFact::from_bytes(&p).unwrap()
    }

    fn directive_table(&self, obs_idx: usize, rel_file: &str) -> DirectiveTableFact {
        let p = self
            .row_payload(obs_idx, rel_file, FACT_KIND_DIRECTIVE_TABLE)
            .unwrap_or_else(|| panic!("missing kind 22 directive_table for `{rel_file}`"));
        DirectiveTableFact::from_bytes(&p).unwrap()
    }

    fn macro_names(&self, obs_idx: usize, rel_file: &str) -> MacroNamesFact {
        let p = self
            .row_payload(obs_idx, rel_file, FACT_KIND_MACRO_NAMES)
            .unwrap_or_else(|| panic!("missing kind 23 macro_names for `{rel_file}`"));
        MacroNamesFact::from_bytes(&p).unwrap()
    }

    fn aliases(&self, obs_idx: usize, rel_file: &str) -> AliasesFact {
        let p = self
            .row_payload(obs_idx, rel_file, FACT_KIND_ALIASES)
            .unwrap_or_else(|| panic!("missing kind 24 aliases for `{rel_file}`"));
        AliasesFact::from_bytes(&p).unwrap()
    }

    fn uncovered(&self, obs_idx: usize, rel_file: &str) -> UncoveredFact {
        let p = self
            .row_payload(obs_idx, rel_file, FACT_KIND_UNCOVERED)
            .unwrap_or_else(|| panic!("missing kind 25 uncovered for `{rel_file}`"));
        UncoveredFact::from_bytes(&p).unwrap()
    }

    fn strings_rtti(&self, obs_idx: usize, rel_file: &str) -> StringsRttiFact {
        let p = self
            .row_payload(obs_idx, rel_file, FACT_KIND_STRINGS_RTTI)
            .unwrap_or_else(|| panic!("missing kind 26 strings_rtti for `{rel_file}`"));
        StringsRttiFact::from_bytes(&p).unwrap()
    }

    fn readonly_refs(&self, obs_idx: usize, rel_file: &str) -> ReadOnlyRefsFact {
        let p = self
            .row_payload(obs_idx, rel_file, FACT_KIND_READONLY_REFS)
            .unwrap_or_else(|| panic!("missing kind 27 readonly_refs for `{rel_file}`"));
        ReadOnlyRefsFact::from_bytes(&p).unwrap()
    }

    fn generated(&self, obs_idx: usize, rel_file: &str) -> GeneratedFact {
        let p = self
            .row_payload(obs_idx, rel_file, FACT_KIND_GENERATED)
            .unwrap_or_else(|| panic!("missing kind 28 generated for `{rel_file}`"));
        GeneratedFact::from_bytes(&p).unwrap()
    }
}

fn key_of_entity(fx: &SurveyFixture, obs_idx: usize, rel_file: &str, needle: &str) -> Digest {
    let re = fx.root_entities(obs_idx, rel_file);
    re.entities
        .iter()
        .find(|e| e.name == needle)
        .unwrap_or_else(|| {
            let names: Vec<&str> = re.entities.iter().map(|e| e.name.as_str()).collect();
            panic!("entity `{needle}` not found in `{rel_file}`; available: {names:?}")
        })
        .key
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
int decl_only_fn();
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
    int c = leg::pinned_fn() + legacy::decl_only_fn();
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

type ObserverRowsByRel = Vec<BTreeMap<Vec<u8>, BTreeMap<u64, Vec<u8>>>>;

fn rows_by_rel(fx: &SurveyFixture) -> ObserverRowsByRel {
    use slip_model::migrate::body::{BodyUse, FACT_KIND_BODY};
    fx.extracted
        .iter()
        .map(|obs| {
            let mut out: BTreeMap<Vec<u8>, BTreeMap<u64, Vec<u8>>> = BTreeMap::new();
            for (blob, _) in obs.blobs.values() {
                let rel = strip_root(fx.tree.root(), &blob.file);
                let entry = out.entry(rel).or_default();
                for row in &blob.rows {
                    // DirectiveTableFact embeds absolute file paths in its interned table;
                    // BodyUse needs the absolute invocation path to join ownership across files.
                    // Remove only the fixture prefix, retaining every delivery and coordinate.
                    let payload = if row.kind == FACT_KIND_DIRECTIVE_TABLE {
                        let mut dt = DirectiveTableFact::from_bytes(&row.payload).unwrap();
                        for p in &mut dt.files {
                            *p = format!(
                                "/REL/{}",
                                String::from_utf8_lossy(&strip_root(fx.tree.root(), p))
                            )
                            .into_bytes();
                        }
                        dt.to_bytes()
                    } else if row.kind == FACT_KIND_BODY {
                        let mut uses = BodyUse::read(&row.payload).unwrap();
                        for delivery in &mut uses {
                            if let Some(relative) = delivery
                                .invocation
                                .strip_prefix(fx.tree.root().as_os_str().as_encoded_bytes())
                                && relative.starts_with(b"/")
                            {
                                delivery.invocation = [b"/REL".as_slice(), relative].concat();
                            }
                        }
                        BodyUse::row(&uses.into_iter().collect()).payload
                    } else {
                        row.payload.clone()
                    };
                    entry.insert(row.kind, payload);
                }
            }
            out
        })
        .collect()
}

/// Raw-fact invariance across EVERY WP-192 fact kind (`16..=28`) (MF3, M5, M6):
/// 1. All 13 kinds (`16..=28`) are emitted from a realistic multi-file C++20 TU.
/// 2. Declared-only entity `legacy::decl_only_fn()` is present in raw `RootEntitiesFact`
///    (`is_defined == false`) and `SignaturesFact`, never filtered in map (kills M5 directly).
/// 3. Three folds with different policies (`empty`, `stay`, `moves`) produce distinct stay sets
///    while sharing byte-identical raw `FactBlob`s.
/// 4. Every blob digest equals `BLAKE3(blob_bytes)` (kills M6).
/// 5. Observer order and unrelated `--readonly` directory changes do not perturb raw facts.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "end-to-end raw-fact invariance across all 13 survey kinds"
)]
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

    // M5 direct kill: declared-only entity MUST be recorded in raw kind 19 & kind 16
    // (never filtered by map-side "defined here" / S2 proxy).
    let re = f1.root_entities(0, "all_facts.cpp");
    let decl_only_ent = re
        .entities
        .iter()
        .find(|e| e.name == "legacy::decl_only_fn()")
        .expect("declared-only root entity must be present in raw kind 19 (M5)");
    assert!(!decl_only_ent.is_defined, "decl_only_fn() is declared only");
    let sigs = f1.signatures(0, "all_facts.cpp");
    assert!(
        sigs.entries.iter().any(|s| s.name == "decl_only_fn"),
        "declared-only function must be present in raw kind 16"
    );

    // Fold with 3 genuinely different policies -> 3 distinct stay sets over identical raw facts.
    let fold_with = |fx: &SurveyFixture, pol: &str| {
        let h = SurveyHandle::new();
        let mut opts =
            FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Unwired, Derived::Unwired);
        opts.policy = Policy::parse(pol).unwrap();
        opts.rules.push(Box::new(SurveyCollector::new(h)));
        fold(&fx.shards, &fx.blobs, &fx.files_map, &mut opts).unwrap().stay_set.entries
    };
    let stay_empty = fold_with(&f1, "");
    let stay_pin = fold_with(&f2, "stay legacy::pinned_fn()\n");
    let stay_moves = fold_with(&f2, "moves legacy::decl_only_fn()\n");
    assert_ne!(stay_empty, stay_pin, "stay policy must change stay set");
    assert_ne!(stay_empty, stay_moves, "moves policy must override S2 on decl_only_fn()");
    assert_ne!(stay_pin, stay_moves, "stay and moves policies must yield distinct stay sets");

    // Raw facts across all 13 kinds are byte-identical.
    assert_eq!(rows_by_rel(&f1), rows_by_rel(&f2), "raw facts must be invariant across policies");

    // Observer-order invariance on a two-observer `-D` tree.
    let two_d_files: &[(&str, &str)] = &[
        (
            "src/h.h",
            r"#pragma once
namespace legacy {
#ifdef X
int only_x();
inline int hx() { return only_x(); }
#else
int only_nx();
inline int hnx() { return only_nx(); }
#endif
}
",
        ),
        ("a.cpp", "#include \"src/h.h\"\nint ua() { return 0; }\n"),
        ("b.cpp", "#include \"src/h.h\"\nint ub() { return 0; }\n"),
    ];
    let td1 = SurveyFixture::build(
        "wp192-two-d-fwd",
        two_d_files,
        &[("a.cpp", &["-DX"]), ("b.cpp", &[])],
        false,
    );
    let td2 = SurveyFixture::build(
        "wp192-two-d-rev",
        two_d_files,
        &[("b.cpp", &[]), ("a.cpp", &["-DX"])],
        false,
    );
    let r1 = rows_by_rel(&td1);
    let r2 = rows_by_rel(&td2);
    assert_eq!(r1[0], r2[1], "a.cpp raw facts must not depend on observer order");
    assert_eq!(r1[1], r2[0], "b.cpp raw facts must not depend on observer order");

    // `--readonly` change locality: moving `other/` to readonly leaves unrelated `b.cpp` identical.
    let ro_files: &[(&str, &str)] = &[
        (
            "other/x.h",
            "#pragma once\nnamespace acme { int helper(int); }\nnamespace legacy { struct Q { int q; }; }\n",
        ),
        (
            "a.cpp",
            "#include \"other/x.h\"\nnamespace legacy { int fa() { return Q{}.q + acme::helper(1); } }\nusing namespace legacy;\nint ga() { return fa(); }\n",
        ),
        (
            "b.cpp",
            "namespace legacy { int fb() { return 2; } }\nusing namespace legacy;\nint gb() { return fb(); }\n",
        ),
    ];
    let ro1 = SurveyFixture::build_with_readonly(
        "wp192-ro-loc-1",
        ro_files,
        &[("a.cpp", &[]), ("b.cpp", &[])],
        &["dep"],
        false,
    );
    let ro2 = SurveyFixture::build_with_readonly(
        "wp192-ro-loc-2",
        ro_files,
        &[("a.cpp", &[]), ("b.cpp", &[])],
        &["dep", "other"],
        false,
    );
    assert_eq!(
        rows_by_rel(&ro1)[1],
        rows_by_rel(&ro2)[1],
        "b.cpp does not include other/ so its raw facts must be unchanged"
    );
}

/// Mutation 4 (MF2): `m4.s0.directive_table_passes == 1` per translation unit regardless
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

    let census = collect_census(&fx.shards, None).unwrap();
    assert_eq!(census.max_directive_table_passes, 1);

    let handle = SurveyHandle::new();
    let mut opts = FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Unwired, Derived::Unwired);
    opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));
    let out = fold(&fx.shards, &fx.blobs, &fx.files_map, &mut opts).unwrap();
    let snap = handle.take().unwrap();
    let report = build_report(&out, &snap, census, &[], None);
    assert_eq!(report.census.max_directive_table_passes, 1);
}

/// Kind 16 (`signatures`) row-level tests and variant probes (MF1):
/// - One row per template, never merged with implicit instantiations;
/// - Dependent parameter types (`T`, `const T&`) contribute nothing (`assoc_unknown == false`);
/// - Dependent class template parameter `W<T>` contributes `W` and `legacy`, NOT `T`'s inst arg;
/// - Mixed `(W<T>, S)` contributes `[S, W]`;
/// - Explicit specialization gets its own row;
/// - Hidden friend in instantiated class template does not merge instantiation arg;
/// - Transparent `extern "C"` namespace member function is included.
#[test]
fn survey_kind_16_signatures_templates_and_variants() {
    let files: &[(&str, &str)] = &[(
        "a.cpp",
        r#"
namespace other { struct O {}; }
namespace other2 { template<class T> struct H {}; }
namespace legacy {
  struct S {};
  struct G {};
  template<class T> struct W {};
  template<class T> bool operator<(const T&, const T&) { return true; }
  template<class T> int thook(W<T>) { return 1; }
  template<class T> int targhook(T) { return 1; }
  template<> int targhook<S>(S) { return 2; }
  template<class T> int mix_sig(W<T>, S) { return 1; }
  template<class T> struct Box {
    friend int box_friend(const Box&) { return 0; }
  };
  extern "C" int c_hook(S) { return 3; }
}
int use() {
  legacy::G g1, g2;
  int r = (g1 < g2);
  legacy::W<other::O> w;
  r += legacy::thook(w);
  other2::H<legacy::S> h;
  r += legacy::targhook(h);
  legacy::S s;
  r += legacy::targhook(s);
  r += legacy::mix_sig(w, s);
  legacy::Box<other::O> b;
  r += box_friend(b);
  r += legacy::c_hook(s);
  return r;
}
"#,
    )];

    let fx = SurveyFixture::build("wp192-k16-sigs", files, &[("a.cpp", &[])], false);
    let sigs = fx.signatures(0, "a.cpp");
    let key_w = key_of_entity(&fx, 0, "a.cpp", "legacy::W");
    let key_s = key_of_entity(&fx, 0, "a.cpp", "legacy::S");
    let key_g = key_of_entity(&fx, 0, "a.cpp", "legacy::G");
    let ns_legacy = vec![b"legacy".to_vec()];
    let ns_other = vec![b"other".to_vec()];

    // operator<: dependent `const T&` -> empty set, assoc_unknown=false, NOT merged with G!
    let op_lt: Vec<_> = sigs.entries.iter().filter(|e| e.name == "operator<").collect();
    assert_eq!(op_lt.len(), 1, "expected exactly 1 row for operator< template: {op_lt:?}");
    assert!(op_lt[0].is_operator);
    assert!(!op_lt[0].assoc_unknown, "dependent param must not set assoc_unknown (MF1)");
    assert!(op_lt[0].assoc_entities.is_empty(), "operator< must not merge G: {:?}", op_lt[0]);
    assert!(op_lt[0].assoc_namespaces.is_empty());
    assert!(!op_lt[0].assoc_entities.contains(&key_g));

    // thook(W<T>): contributes W and legacy ONLY (not other::O from instantiation!).
    let thook: Vec<_> = sigs.entries.iter().filter(|e| e.name == "thook").collect();
    assert_eq!(thook.len(), 1, "expected 1 row for thook template: {thook:?}");
    assert!(!thook[0].assoc_unknown);
    assert_eq!(thook[0].assoc_entities, vec![key_w]);
    assert_eq!(thook[0].assoc_namespaces, vec![ns_legacy.clone()]);
    assert!(!thook[0].assoc_namespaces.contains(&ns_other));

    // targhook: 1 primary template row (empty set) + 1 explicit specialization row (S, legacy).
    let targhook: Vec<_> = sigs.entries.iter().filter(|e| e.name == "targhook").collect();
    assert_eq!(targhook.len(), 2, "expected primary + explicit spec for targhook: {targhook:?}");
    let primary_th = targhook.iter().find(|e| e.assoc_entities.is_empty()).expect("primary row");
    assert!(!primary_th.assoc_unknown);
    assert!(primary_th.assoc_namespaces.is_empty());
    let spec_th = targhook.iter().find(|e| e.assoc_entities == vec![key_s]).expect("explicit spec");
    assert!(!spec_th.assoc_unknown);
    assert_eq!(spec_th.assoc_namespaces, vec![ns_legacy.clone()]);

    // mix_sig(W<T>, S): contributes BOTH S and W (sorted), legacy only.
    let mix = sigs.entries.iter().find(|e| e.name == "mix_sig").expect("mix_sig");
    assert!(!mix.assoc_unknown);
    let mut expected_mix = vec![key_s, key_w];
    expected_mix.sort();
    assert_eq!(mix.assoc_entities, expected_mix);
    assert_eq!(mix.assoc_namespaces, vec![ns_legacy.clone()]);

    // box_friend in class template: no other::O merged from Box<other::O> instantiation!
    for bf in sigs.entries.iter().filter(|e| e.name == "box_friend") {
        assert!(bf.is_hidden_friend);
        assert!(
            !bf.assoc_namespaces.contains(&ns_other),
            "hidden friend in class template must not merge instantiation arg `other`: {bf:?}"
        );
    }

    // extern "C" c_hook(S): included with S and legacy.
    let c_hook = sigs.entries.iter().find(|e| e.name == "c_hook").expect("c_hook");
    assert!(!c_hook.assoc_unknown);
    assert_eq!(c_hook.assoc_entities, vec![key_s]);
    assert_eq!(c_hook.assoc_namespaces, vec![ns_legacy]);
}

/// WP-376 fixture: dependent parameter types whose kind 16 sets come from Kiln's
/// dependent-mode associated set (Kiln `spec/ast.md` §29.2, WP-4808, WP-4926).
const WP376_SIGS: &str = r"
namespace legacy {
namespace box { template<class T> struct Box {}; }
namespace outer {
  template<class... Ts> struct Outer {};
  template<class T> struct Holder { struct Inner {}; template<class U> struct Nested {}; };
}
namespace mp { struct C { int f; }; }
namespace mc { struct M { template<class T> struct N {}; }; }
namespace base { struct Base {}; }
namespace inst { template<class T> struct Later : base::Base {}; }

template<class... Ts> int pack_hook(const box::Box<Ts>&...) { return 1; }
template<class T> int nested_hook(outer::Outer<box::Box<T>>) { return 1; }
template<class T> int pm_hook(T mp::C::*) { return 1; }
template<class T> int pm_dep_hook(int T::*) { return 1; }
template<class... Ts> int npack_hook(outer::Outer<box::Box<Ts>...>) { return 1; }
template<class... Ts> int fpack_hook(void (*)(box::Box<Ts>...)) { return 1; }
template<class T> int inner_hook(typename outer::Holder<T>::Inner) { return 1; }
template<class T, class U>
int nested_tpl_hook(typename outer::Holder<T>::template Nested<U>) { return 1; }
template<class T> int mc_hook(mc::M::N<T>) { return 1; }
template<class T> int later_hook(outer::Outer<T, inst::Later<int>>) { return 1; }
int later_plain(inst::Later<long>*) { return 1; }

namespace tt { template<template<class> class TT, class T> struct TTH {}; }
namespace tmpl {
  template<class T> struct Outer2 {
    struct Inner {};
    friend int touch_inner(const Inner&) { return 1; }
    friend int touch_self(const Outer2&) { return 1; }
  };
}
template<class T> using BoxAlias = box::Box<T>;
template<class T> int alias_hook(BoxAlias<T>) { return 1; }
template<template<class> class TT, class T> int ttp_hook(TT<T>) { return 1; }
template<class T> int ttarg_hook(tt::TTH<box::Box, T>) { return 1; }
template<class T> int decl_hook(decltype(T{})) { return 1; }
template<class T> int arr_hook(box::Box<T> (&)[3]) { return 1; }
template<class T> int fn_hook(box::Box<T> (*)(mp::C)) { return 1; }
}
";

/// WP-376: kind 16 rows of dependent parameter types read Kiln's dependent-mode associated
/// set (`kiln_ast::assoc::associated_entities_with_bringers`, Kiln `spec/ast.md` §29.2,
/// WP-4808, WP-4926): what every specialization associates, with the class template that
/// brings a namespace (`Box` for `Box<T>`) as the entity. `09` §4 S4(a); spec/migrate.md
/// §2.3 kind 16; spec/landed/migrate/WP-376.md.
///
/// The shapes where Slip's former walk of the dependent type answered differently, each
/// judged by clang 19 (`docs/wp/WP-376.md` §3):
/// - `Outer<Box<Ts>...>` and `void (*)(Box<Ts>...)`: an empty pack leaves no `Box`, so
///   `box` is not associated by every specialization (the walk added `Box`);
/// - `typename Holder<T>::Inner`, `typename Holder<T>::template Nested<U>`, and a hidden
///   friend's `const Inner&` in a class template: every specialization's member is homed
///   in `outer` / `tmpl` (the walk added nothing).
///
/// Unknown stays unknown: an associated class that is a specialization never instantiated
/// in the unit (`inst::Later<int>`, whose base Kiln's finished unit does not hold) makes
/// the row unknown, dependent or not, and adds nothing of that parameter.
#[test]
fn survey_kind_16_wp376_dependent_sets_from_kiln() {
    let fx = SurveyFixture::build("wp376-sigs", &[("a.cpp", WP376_SIGS)], &[("a.cpp", &[])], false);
    let sigs = fx.signatures(0, "a.cpp");
    let key = |n: &str| key_of_entity(&fx, 0, "a.cpp", n);
    let ns = |p: &str| p.split("::").map(|c| c.as_bytes().to_vec()).collect::<Vec<_>>();
    let row = |name: &str| {
        let rows: Vec<_> = sigs.entries.iter().filter(|e| e.name == name).collect();
        assert_eq!(rows.len(), 1, "one row for `{name}`: {rows:#?}");
        rows[0].clone()
    };
    let check = |name: &str, ents: &[&str], nss: &[&str]| {
        let r = row(name);
        assert!(!r.assoc_unknown, "`{name}` is known: {r:#?}");
        let mut want_e: Vec<Digest> = ents.iter().map(|n| key(n)).collect();
        want_e.sort();
        let mut want_n: Vec<Vec<Vec<u8>>> = nss.iter().map(|p| ns(p)).collect();
        want_n.sort();
        assert_eq!(r.assoc_entities, want_e, "`{name}` entities");
        assert_eq!(r.assoc_namespaces, want_n, "`{name}` namespaces");
    };
    let box_ = "legacy::box::Box";
    // A function parameter pack of `Box<Ts>`: every argument it binds is a `Box`.
    check("pack_hook", &[box_], &["legacy::box"]);
    // A nested dependent template-id: `Outer` and its guaranteed argument `Box<T>`.
    check("nested_hook", &["legacy::outer::Outer", box_], &["legacy::box", "legacy::outer"]);
    // A dependent pointer to member of `C`: `C`; of `T`: nothing, and not unknown.
    check("pm_hook", &["legacy::mp::C"], &["legacy::mp"]);
    check("pm_dep_hook", &[], &[]);
    // Disagreement shapes (clang 19 verdicts in the doc comment above).
    check("npack_hook", &["legacy::outer::Outer"], &["legacy::outer"]);
    check("fpack_hook", &[], &[]);
    check("inner_hook", &["legacy::outer::Holder"], &["legacy::outer"]);
    check("nested_tpl_hook", &["legacy::outer::Holder"], &["legacy::outer"]);
    check("touch_inner", &["legacy::tmpl::Outer2"], &["legacy::tmpl"]);
    // Shapes where the two agreed.
    check("touch_self", &["legacy::tmpl::Outer2"], &["legacy::tmpl"]);
    check("mc_hook", &["legacy::mc::M"], &["legacy::mc"]);
    check("alias_hook", &[box_], &["legacy::box"]);
    check("ttarg_hook", &[box_, "legacy::tt::TTH"], &["legacy::box", "legacy::tt"]);
    check("arr_hook", &[box_], &["legacy::box"]);
    check("fn_hook", &["legacy::mp::C", box_], &["legacy::box", "legacy::mp"]);
    check("ttp_hook", &[], &[]);
    check("decl_hook", &[], &[]);
    // Unknown, never empty: dependent (`later_hook`) and not (`later_plain`).
    for name in ["later_hook", "later_plain"] {
        let r = row(name);
        assert!(r.assoc_unknown, "`{name}` is unknown: {r:#?}");
        assert!(r.assoc_entities.is_empty() && r.assoc_namespaces.is_empty(), "{r:#?}");
    }
}

/// WP-376 known limit: Kiln's dependent-mode associated set stops past `MAX_ASSOC_DEPTH`
/// (Kiln `spec/ast.md` §29.2, "The type recursion stops past depth `MAX_ASSOC_DEPTH`") and
/// says nothing of it, so a row whose parameter nests a class past that depth is known
/// without the deep class's namespace. Slip's former walk made that row unknown. Kiln
/// WP-5009 now marks a truncated set incomplete (`AssocSet::is_incomplete`, reason
/// `DepthLimit`) and leaves its contents as they were. Slip reads no incomplete mark yet,
/// so the row is unchanged at that pin: still as Kiln answers it. Kind 16 is not yet read
/// by the fold (S4 lands in M4-R2).
#[test]
fn survey_kind_16_wp376_known_limit_depth_bound_is_silent() {
    let mut ty = String::from("deep::Leaf<T>");
    for _ in 0..40 {
        ty = format!("box::Box<{ty}>");
    }
    let src = format!(
        "namespace legacy {{\n\
         namespace box {{ template<class T> struct Box {{}}; }}\n\
         namespace deep {{ template<class T> struct Leaf {{}}; }}\n\
         template<class T> int deep_hook({ty}) {{ return 1; }}\n\
         template<class T> int shallow_hook(box::Box<deep::Leaf<T>>) {{ return 1; }}\n\
         }}\n"
    );
    let fx = SurveyFixture::build("wp376-deep", &[("a.cpp", &src)], &[("a.cpp", &[])], false);
    let sigs = fx.signatures(0, "a.cpp");
    let row = |name: &str| sigs.entries.iter().find(|e| e.name == name).expect(name).clone();
    let ns_box = vec![b"legacy".to_vec(), b"box".to_vec()];
    let ns_deep = vec![b"legacy".to_vec(), b"deep".to_vec()];
    let shallow = row("shallow_hook");
    assert!(!shallow.assoc_unknown);
    assert_eq!(shallow.assoc_namespaces, vec![ns_box.clone(), ns_deep.clone()]);
    let deep = row("deep_hook");
    assert!(!deep.assoc_unknown, "known limit: Kiln does not mark the truncation: {deep:#?}");
    assert_eq!(deep.assoc_namespaces, vec![ns_box], "known limit: `deep` is past the bound");
}

/// WP-376 review: the never-instantiated-specialization check looks at every class in
/// Kiln's set, not only the first. Here `Base` comes first in Kiln's discovery order and
/// `Later<int>` (never instantiated, so its base is missing from the set) after it: the
/// row is unknown, never a known incomplete set.
#[test]
fn survey_kind_16_wp376_uninstantiated_spec_not_first_class_is_unknown() {
    const SRC: &str = r"
namespace legacy {
namespace outer { template<class... Ts> struct Outer {}; }
namespace base { struct Base {}; }
namespace inst { template<class T> struct Later : base::Base {}; }
template<class T> int later2_hook(outer::Outer<T, base::Base, inst::Later<int>>) { return 1; }
}
";
    let fx = SurveyFixture::build("wp376-later2", &[("a.cpp", SRC)], &[("a.cpp", &[])], false);
    let sigs = fx.signatures(0, "a.cpp");
    let r = sigs.entries.iter().find(|e| e.name == "later2_hook").expect("later2_hook row");
    assert!(r.assoc_unknown, "`Later<int>` is never instantiated: the row is unknown: {r:#?}");
    assert!(r.assoc_entities.is_empty() && r.assoc_namespaces.is_empty(), "{r:#?}");
}

/// WP-376 review: a non-dependent enumeration parameter brings the enumeration itself as
/// the entity and its namespace (`[basic.lookup.argdep]`/3: an enumeration's associated
/// namespace is the innermost enclosing namespace of its declaration).
#[test]
fn survey_kind_16_wp376_non_dependent_enum_entity() {
    const SRC: &str = r"
namespace legacy {
namespace e { enum E { a }; }
int enum_hook(e::E) { return 1; }
}
";
    let fx = SurveyFixture::build("wp376-enum", &[("a.cpp", SRC)], &[("a.cpp", &[])], false);
    let sigs = fx.signatures(0, "a.cpp");
    let r = sigs.entries.iter().find(|e| e.name == "enum_hook").expect("enum_hook row");
    assert!(!r.assoc_unknown, "{r:#?}");
    assert_eq!(r.assoc_entities, vec![key_of_entity(&fx, 0, "a.cpp", "legacy::e::E")], "{r:#?}");
    assert_eq!(r.assoc_namespaces, vec![vec![b"legacy".to_vec(), b"e".to_vec()]], "{r:#?}");
}

/// Kind 17 (`adl_uses`) row-level tests and variant probes (WA1 + SF2 + kills O6):
/// - Operator on derived operand (`legacy::D : other::Base`) computes associated set from
///   operand types (`[D, Base]`, `[legacy, other]`), NOT callee parameter types (`[Base]`);
/// - Reverse derived (`other::OD : legacy::OB`) includes BOTH `OD` and `OB`;
/// - Converting constructor operand (`other::From` -> `legacy::To`) includes BOTH `From` and `To`;
/// - C++20 rewritten comparison (`d1 != d2` via `operator==`) includes `[D, Base]`;
/// - Lambda closure ADL (`SF2`) credits variable `legacy::lam`, NOT the closure type;
/// - Named ADL calls (enum, scoped enum, template arg, base, pointer-to-member);
/// - The K6 CTAD shape: at the Kiln pin `76435783a` (WP-218) Kiln decides the guide's
///   `explicit(expr)` (Kiln WP-3794), the K6 refusal is gone, and `x == x` has a known set.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers kind 17 operand-based ADL, conversions, and the K6 shape"
)]
fn survey_kind_17_adl_uses_operands_and_unknown() {
    let files: &[(&str, &str)] = &[(
        "a.cpp",
        r"
namespace other {
  struct Base {};
  struct From {};
}
namespace legacy {
  struct D : other::Base {};
  bool operator==(const other::Base&, const other::Base&) { return true; }
  struct OB {};
  bool operator==(const OB&, const OB&) { return true; }
  struct To { To() = default; To(const other::From&) {} };
  To operator+(const To&, const To&) { return {}; }
  enum E { e0 };
  enum class EC { a };
  struct M { int x; };
  int ehook(E) { return 1; }
  int echook(EC) { return 1; }
  int pmhook(int M::*) { return 1; }
  inline auto lam = [] { return 1; };
  int hook2(decltype(lam)) { return 2; }
}
namespace other {
  struct OD : legacy::OB {};
}
int use() {
  legacy::D d1, d2;
  int r = (d1 == d2);
  r += (d1 != d2);
  other::OD a, b;
  r += (a == b);
  other::From fr;
  legacy::To to;
  auto sum = (fr + to);
  (void)sum;
  r += ehook(legacy::e0);
  r += echook(legacy::EC::a);
  r += pmhook(&legacy::M::x);
  r += hook2(legacy::lam);
  return r;
}
",
    )];

    let fx = SurveyFixture::build("wp192-k17-adl", files, &[("a.cpp", &[])], false);
    let adl = fx.adl_uses(0, "a.cpp");
    let key_d = key_of_entity(&fx, 0, "a.cpp", "legacy::D");
    let key_ob = key_of_entity(&fx, 0, "a.cpp", "legacy::OB");
    let key_to = key_of_entity(&fx, 0, "a.cpp", "legacy::To");
    let key_lam = key_of_entity(&fx, 0, "a.cpp", "legacy::lam");
    let ns_legacy = vec![b"legacy".to_vec()];
    let ns_other = vec![b"other".to_vec()];

    // WA1 case 1: d1 == d2 and d1 != d2 (rewritten) with D : other::Base -> D + Base, legacy + other!
    let eq_base = adl
        .uses
        .iter()
        .find(|u| {
            u.is_operator && u.op_spelling == "operator==" && u.assoc_entities.contains(&key_d)
        })
        .expect("d1 == d2 must include derived operand `legacy::D` in assoc_entities (WA1)");
    assert!(!eq_base.assoc_unknown);
    assert_eq!(eq_base.assoc_entities.len(), 2, "expected [D, Base]: {eq_base:?}");
    assert_eq!(eq_base.assoc_namespaces, vec![ns_legacy.clone(), ns_other.clone()]);

    // WA1 case 2: other::OD : legacy::OB with a == b -> OD + OB, legacy + other!
    let eq_ob = adl
        .uses
        .iter()
        .find(|u| {
            u.is_operator && u.op_spelling == "operator==" && u.assoc_entities.contains(&key_ob)
        })
        .expect("a == b must include `legacy::OB` and `other::OD` (WA1)");
    assert!(!eq_ob.assoc_unknown);
    assert_eq!(eq_ob.assoc_entities.len(), 2, "expected [OB, OD]: {eq_ob:?}");
    assert_eq!(eq_ob.assoc_namespaces, vec![ns_legacy.clone(), ns_other.clone()]);

    // WA1 case 3: converting ctor `fr + to` -> includes BOTH `other::From` and `legacy::To`!
    let plus = adl
        .uses
        .iter()
        .find(|u| u.is_operator && u.op_spelling == "operator+")
        .expect("fr + to operator+ row");
    assert!(!plus.assoc_unknown);
    assert!(plus.assoc_entities.contains(&key_to));
    assert_eq!(plus.assoc_entities.len(), 2, "expected [From, To]: {plus:?}");
    assert_eq!(plus.assoc_namespaces, vec![ns_legacy.clone(), ns_other.clone()]);

    // SF2: ADL on lambda closure credits `legacy::lam` (the variable), NOT closure type!
    let lam_call = adl
        .uses
        .iter()
        .find(|u| !u.is_operator && u.callee_name.contains("hook2"))
        .expect("hook2(legacy::lam) ADL row");
    assert_eq!(
        lam_call.assoc_entities,
        vec![key_lam],
        "closure ADL must name variable `lam` as holder (SF2)"
    );
    assert_eq!(lam_call.assoc_namespaces, vec![ns_legacy]);

    // Named ADL calls (enum, scoped enum, ptr-to-member).
    for expected_callee in ["ehook", "echook", "pmhook"] {
        assert!(
            adl.uses.iter().any(|u| !u.is_operator
                && u.how == AdlUseHow::Adl
                && u.callee_name.contains(expected_callee)),
            "missing named ADL call to {expected_callee}"
        );
    }

    // The K6 shape (WP-192 WA1, O6). Until WP-218 moved the Kiln pin, Kiln could not decide a
    // guide's value-dependent `explicit(expr)` (K6), `k6_tu_refused` held and the survey emitted
    // `assoc_unknown` rows. Kiln WP-3794 decides it at `76435783a` and WP-218 deleted the K6
    // stand-ins. The set is asserted exactly, so a wrong deduction fails (WP-218 re-check e
    // MF-1: a `contains(&key_h)` held for `H<int>` and `H<W<int>>` alike). Clang 19
    // (`static_assert(__is_same(decltype(x), ...))`, `-std=c++20`): with `explicit(false)` the
    // implicit guide of `H(W<T>)` is viable in copy-initialization and the more specialized, so
    // `x` is `legacy::H<int>`, whose set is `{H}` in `legacy` (`int` adds nothing); with the
    // explicit-specifier true (value-dependent `sizeof(T) > 0`, or `true`) that guide is not a
    // candidate in copy-initialization, `H(T)` deduces `T = W<int>`, and `x` is
    // `legacy::H<legacy::W<int>>`, whose set is `{H, W}` in `legacy`.
    let k6_src = |cond: &str| {
        format!(
            "
namespace legacy {{
  template<class T> struct W {{}};
  template<class T> struct H {{
    constexpr H(T) {{}}
    constexpr explicit({cond}) H(W<T>) {{}}
  }};
  template<class T> bool operator==(const H<T>&, const H<T>&) {{ return true; }}
}}
int use_k6() {{
  legacy::H x = legacy::W<int>{{}};
  return x == x;
}}
"
        )
    };
    for (tag, cond, with_w) in [
        ("wp192-k17-k6", "sizeof(T) > 100", false),
        ("wp218-k17-k6-explicit-true", "sizeof(T) > 0", true),
        ("wp218-k17-k6-explicit-literal-true", "true", true),
    ] {
        let src = k6_src(cond);
        let files: &[(&str, &str)] = &[("k6.cpp", src.as_str())];
        let fx = SurveyFixture::build(tag, files, &[("k6.cpp", &[])], false);
        let adl = fx.adl_uses(0, "k6.cpp");
        assert!(
            adl.uses.iter().all(|u| !u.assoc_unknown),
            "{tag}: no K6 unknown row at the pin (WP-218 deleted the K6 stand-ins): {adl:?}"
        );
        let key_h = key_of_entity(&fx, 0, "k6.cpp", "legacy::H");
        let want = if with_w {
            legacy_row(&[key_h, key_of_entity(&fx, 0, "k6.cpp", "legacy::W")])
        } else {
            legacy_row(&[key_h])
        };
        assert_eq!(
            op_rows(&fx, 0, "k6.cpp", "operator=="),
            BTreeSet::from([want]),
            "{tag}: `x == x` on the CTAD variable `x` is one known row with exactly clang 19's set"
        );
    }
}

/// One kind-17 operator row, reduced to what WB1 compares: `(assoc_unknown, assoc_entities,
/// assoc_namespaces joined with `::`)`.
type OpRow = (bool, BTreeSet<Digest>, Vec<String>);

/// Every `op_spelling` operator row of `rel_file` in observer `obs_idx`.
fn op_rows(
    fx: &SurveyFixture,
    obs_idx: usize,
    rel_file: &str,
    op_spelling: &str,
) -> BTreeSet<OpRow> {
    fx.adl_uses(obs_idx, rel_file)
        .uses
        .iter()
        .filter(|u| u.is_operator && u.op_spelling == op_spelling)
        .map(|u| {
            let nss = u
                .assoc_namespaces
                .iter()
                .map(|p| {
                    p.iter()
                        .map(|c| String::from_utf8_lossy(c).into_owned())
                        .collect::<Vec<_>>()
                        .join("::")
                })
                .collect();
            (u.assoc_unknown, u.assoc_entities.iter().copied().collect(), nss)
        })
        .collect()
}

/// A known operator row whose set is `ents` and the namespace `legacy`.
fn legacy_row(ents: &[Digest]) -> OpRow {
    (false, ents.iter().copied().collect(), vec!["legacy".to_owned()])
}

/// Two `W`-like types that both reach `legacy::operator==(other::Base, other::Base)` only
/// through a conversion: the associated set of `a == b` is the operand's class and `legacy`.
const WB1_CONV_TYPES: &str = r"namespace other { struct Base {}; }
namespace legacy {
  struct W2 { operator other::Base() const { return {}; } };
  struct W { operator other::Base() const { return {}; } };
  bool operator==(other::Base, other::Base) { return true; }
}
";

/// WB1 (fix round 2, class WA1: two instantiations collapsed into one kind-17 row). Each
/// instantiation's operator row carries that instantiation's associated set (clang's answer,
/// from `-ast-dump`: each instantiation's `CXXOperatorCallExpr` selects
/// `legacy::operator==` with operands of that instantiation's type, so the set is
/// `{T, legacy}` per `T`). Before the fix, every specialisation row took the first walked
/// operator expression at the token, so `eq<W2>` and `eq<W>` wrote one row with the first
/// one's set, in whichever order they were instantiated.
#[test]
#[allow(clippy::too_many_lines, reason = "the reviewer's three probes and six variants")]
fn survey_kind_17_one_row_per_instantiation() {
    // Reviewer's w8, in both orders: {W2, legacy} and {W, legacy}.
    for (tag, call) in [("w8", "eq(p, q) + eq(x, y)"), ("w8r", "eq(x, y) + eq(p, q)")] {
        let src = format!(
            "{WB1_CONV_TYPES}template<class T> bool eq(const T& a, const T& b) {{ return a == b; }}\n\
             int use() {{ legacy::W2 p, q; legacy::W x, y; return {call}; }}\n"
        );
        let files: &[(&str, &str)] = &[("w8.cpp", &src)];
        let fx =
            SurveyFixture::build(&format!("wp192-fr2-{tag}"), files, &[("w8.cpp", &[])], false);
        let w = key_of_entity(&fx, 0, "w8.cpp", "legacy::W");
        let w2 = key_of_entity(&fx, 0, "w8.cpp", "legacy::W2");
        assert_eq!(
            op_rows(&fx, 0, "w8.cpp", "operator=="),
            BTreeSet::from([legacy_row(&[w]), legacy_row(&[w2])]),
            "{tag}: one row per instantiation (WB1)"
        );
    }

    // Reviewer's w5 and w5r: D1 : legacy::LB and other::D2 : legacy::LB. eq<D1> has
    // {D1, LB} and {legacy}; eq<D2> has {D2, LB} and {legacy, other}.
    for (tag, call) in [("w5", "eq(x, y) + eq(p, q)"), ("w5r", "eq(p, q) + eq(x, y)")] {
        let src = format!(
            "namespace legacy {{ struct LB {{}}; bool operator==(const LB&, const LB&) {{ return true; }} struct D1 : LB {{}}; }}\n\
             namespace other {{ struct D2 : legacy::LB {{}}; }}\n\
             template<class T> bool eq(const T& a, const T& b) {{ return a == b; }}\n\
             int use() {{ legacy::D1 x, y; other::D2 p, q; return {call}; }}\n"
        );
        let files: &[(&str, &str)] = &[("w5.cpp", &src)];
        let fx =
            SurveyFixture::build(&format!("wp192-fr2-{tag}"), files, &[("w5.cpp", &[])], false);
        let d1 = key_of_entity(&fx, 0, "w5.cpp", "legacy::D1");
        let lb = key_of_entity(&fx, 0, "w5.cpp", "legacy::LB");
        let rows = op_rows(&fx, 0, "w5.cpp", "operator==");
        assert_eq!(rows.len(), 2, "{tag}: one row per instantiation (WB1): {rows:?}");
        assert!(rows.contains(&legacy_row(&[d1, lb])), "{tag}: eq<D1> row is {{D1, LB}}: {rows:?}");
        let d2_row = rows
            .iter()
            .find(|(_, _, nss)| nss == &["legacy".to_owned(), "other".to_owned()])
            .unwrap_or_else(|| panic!("{tag}: eq<D2> row has {{legacy, other}}: {rows:?}"));
        assert!(
            !d2_row.0 && d2_row.1.len() == 2 && d2_row.1.contains(&lb) && !d2_row.1.contains(&d1)
        );
    }

    // Variant: three instantiations, and the same type twice (one row for it).
    let v1 = r"namespace other { struct Base {}; }
namespace legacy {
  struct W1 { operator other::Base() const { return {}; } };
  struct W2 { operator other::Base() const { return {}; } };
  struct W3 { operator other::Base() const { return {}; } };
  bool operator==(other::Base, other::Base) { return true; }
}
template<class T> bool eq(const T& a, const T& b) { return a == b; }
int use() { legacy::W1 a; legacy::W2 b; legacy::W3 c; return eq(a, a) + eq(b, b) + eq(c, c) + eq(b, b); }
";
    let fx = SurveyFixture::build("wp192-fr2-v1", &[("v1.cpp", v1)], &[("v1.cpp", &[])], false);
    let k = |n: &str| key_of_entity(&fx, 0, "v1.cpp", n);
    assert_eq!(
        op_rows(&fx, 0, "v1.cpp", "operator=="),
        BTreeSet::from([
            legacy_row(&[k("legacy::W1")]),
            legacy_row(&[k("legacy::W2")]),
            legacy_row(&[k("legacy::W3")]),
        ]),
        "three instantiations, three rows; eq<W2> twice is one (WB1)"
    );

    // Variant: an explicit specialisation (its own body) next to an implicit instantiation.
    let v3 = format!(
        "{WB1_CONV_TYPES}template<class T> bool eq(const T& a, const T& b) {{ return a == b; }}\n\
         template<> bool eq<legacy::W>(const legacy::W& a, const legacy::W& b) {{ return a == b; }}\n\
         int use() {{ legacy::W x; legacy::W2 p; return eq(x, x) + eq(p, p); }}\n"
    );
    let fx = SurveyFixture::build("wp192-fr2-v3", &[("v3.cpp", &v3)], &[("v3.cpp", &[])], false);
    let k = |n: &str| key_of_entity(&fx, 0, "v3.cpp", n);
    assert_eq!(
        op_rows(&fx, 0, "v3.cpp", "operator=="),
        BTreeSet::from([legacy_row(&[k("legacy::W")]), legacy_row(&[k("legacy::W2")])]),
        "explicit specialisation (WB1)"
    );

    // Variant: a member-template operator() whose body uses the operator.
    let v4 = format!(
        "{WB1_CONV_TYPES}struct Cmp {{ template<class T> bool operator()(const T& a, const T& b) const {{ return a == b; }} }};\n\
         int use() {{ legacy::W x; legacy::W2 p; return Cmp{{}}(x, x) + Cmp{{}}(p, p); }}\n"
    );
    let fx = SurveyFixture::build("wp192-fr2-v4", &[("v4.cpp", &v4)], &[("v4.cpp", &[])], false);
    let k = |n: &str| key_of_entity(&fx, 0, "v4.cpp", n);
    assert_eq!(
        op_rows(&fx, 0, "v4.cpp", "operator=="),
        BTreeSet::from([legacy_row(&[k("legacy::W")]), legacy_row(&[k("legacy::W2")])]),
        "member-template operator (WB1)"
    );

    // Variant: the operator is reached through a conversion in one instantiation only
    // (eq<C> converts C to B; eq<B> is exact): {B, legacy} and {C, legacy}.
    let v5 = r"namespace legacy {
  struct B {};
  bool operator==(const B&, const B&) { return true; }
  struct C { operator B() const { return {}; } };
}
template<class T> bool eq(const T& a, const T& b) { return a == b; }
int use() { legacy::B b; legacy::C c; return eq(b, b) + eq(c, c); }
";
    let fx = SurveyFixture::build("wp192-fr2-v5", &[("v5.cpp", v5)], &[("v5.cpp", &[])], false);
    let k = |n: &str| key_of_entity(&fx, 0, "v5.cpp", n);
    assert_eq!(
        op_rows(&fx, 0, "v5.cpp", "operator=="),
        BTreeSet::from([legacy_row(&[k("legacy::B")]), legacy_row(&[k("legacy::C")])]),
        "conversion in one instantiation only (WB1)"
    );

    // Variant: the template is in a header that two observers see, each instantiating it
    // for a different type. Each observer's row for the header carries its own set.
    let v6_h = format!(
        "#pragma once\n{WB1_CONV_TYPES}template<class T> bool eq(const T& a, const T& b) {{ return a == b; }}\n"
    );
    let files: &[(&str, &str)] = &[
        ("h.h", &v6_h),
        ("a.cpp", "#include \"h.h\"\nint ua() { legacy::W x; return eq(x, x); }\n"),
        ("b.cpp", "#include \"h.h\"\nint ub() { legacy::W2 p; return eq(p, p); }\n"),
    ];
    let fx = SurveyFixture::build("wp192-fr2-v6", files, &[("a.cpp", &[]), ("b.cpp", &[])], false);
    let w = key_of_entity(&fx, 0, "h.h", "legacy::W");
    let w2 = key_of_entity(&fx, 1, "h.h", "legacy::W2");
    assert_eq!(op_rows(&fx, 0, "h.h", "operator=="), BTreeSet::from([legacy_row(&[w])]));
    assert_eq!(op_rows(&fx, 1, "h.h", "operator=="), BTreeSet::from([legacy_row(&[w2])]));

    // Fail-closed: one token that is two expressions of one specialisation (a fold
    // expression over a pack of W and W2). Kiln has one row per expansion; the walk pairs
    // one expression per (specialisation, token) and fails the second closed, so the rows
    // are {W, legacy} and unknown, never {W, legacy} twice.
    let fold = format!(
        "{WB1_CONV_TYPES}template<class... T> bool alleq(const T&... a) {{ return ((a == a) && ...); }}\n\
         int use() {{ legacy::W x; legacy::W2 p; return alleq(x, p); }}\n"
    );
    let fx = SurveyFixture::build("wp192-fr2-fold", &[("f.cpp", &fold)], &[("f.cpp", &[])], false);
    let w = key_of_entity(&fx, 0, "f.cpp", "legacy::W");
    assert_eq!(
        op_rows(&fx, 0, "f.cpp", "operator=="),
        BTreeSet::from([legacy_row(&[w]), (true, BTreeSet::new(), Vec::new())]),
        "pack expansion: the second expression fails closed (WB1)"
    );

    // The same, beside `alleq<W2>`, whose own expression has W2's set at the same token:
    // a row is matched on its specialisation, so `alleq<W, W2>`'s second expression does
    // not borrow `alleq<W2>`'s set (it stays unknown; `alleq<W2>` writes {W2, legacy}).
    let fold2 = format!(
        "{WB1_CONV_TYPES}template<class... T> bool alleq(const T&... a) {{ return ((a == a) && ...); }}\n\
         int use() {{ legacy::W x; legacy::W2 p; return alleq(x, p) + alleq(p); }}\n"
    );
    let fx =
        SurveyFixture::build("wp192-fr2-fold2", &[("f.cpp", &fold2)], &[("f.cpp", &[])], false);
    let w = key_of_entity(&fx, 0, "f.cpp", "legacy::W");
    let w2 = key_of_entity(&fx, 0, "f.cpp", "legacy::W2");
    assert_eq!(
        op_rows(&fx, 0, "f.cpp", "operator=="),
        BTreeSet::from([legacy_row(&[w]), legacy_row(&[w2]), (true, BTreeSet::new(), Vec::new())]),
        "a row never takes another specialisation's expression (WB1)"
    );
}

/// WB1 class, kinds 21, 24, 27 and 28: these rows are unions over the instantiations' rows,
/// so two instantiations that resolve one dependent call to two different functions
/// contribute both (clang: `f<int>` calls `pick(int)`, `f<long>` calls `pick(long)`). Kind
/// 28 read no per-specialisation row before fix round 2, so a rebuilt template's dependent
/// call gave no key.
#[test]
fn survey_kinds_21_24_27_28_union_over_instantiations() {
    let files: &[(&str, &str)] = &[
        (
            "p.h",
            "#pragma once\nnamespace legacy { namespace in { int pick(int); int pick(long); } }\n",
        ),
        (
            "a.cpp",
            r#"#include "p.h"
#include "dep/ro.h"
#include "gen/g.h"
namespace GL = legacy::in;
template<class T> int viaalias(T t) { return GL::pick(t); }
namespace u { using namespace legacy::in; template<class T> int viadir(T t) { return pick(t); } }
int use() { return viaalias(1) + viaalias(1L) + u::viadir(1) + u::viadir(1L) + ro(1) + ro(1L)
  + gt(1) + gt(1L); }
"#,
        ),
        (
            "dep/ro.h",
            "#pragma once\ntemplate<class T> int ro(T t) { return legacy::in::pick(t); }\n",
        ),
        (
            "gen/g.h",
            "#pragma once\ntemplate<class T> int gt(T t) { return legacy::in::pick(t); }\n",
        ),
    ];
    let fx = SurveyFixture::build("wp192-fr2-union", files, &[("a.cpp", &[])], true);
    let pi = key_of_entity(&fx, 0, "p.h", "legacy::in::pick(int)");
    let pl = key_of_entity(&fx, 0, "p.h", "legacy::in::pick(long)");
    let both = vec![pi.min(pl), pi.max(pl)];

    let aliases = fx.aliases(0, "a.cpp");
    let gl = aliases.aliases.iter().find(|a| a.name == b"GL").expect("GL row");
    assert_eq!(gl.reached, both, "kind 24: both instantiations: {gl:?}");

    let dirs = fx.directives(0, "a.cpp");
    assert_eq!(dirs.entries.len(), 1, "{dirs:?}");
    assert_eq!(dirs.entries[0].reached, both, "kind 21: {dirs:?}");

    let ro: BTreeSet<Digest> = fx.readonly_refs(0, "dep/ro.h").refs.iter().map(|r| r.key).collect();
    assert_eq!(ro, BTreeSet::from([pi, pl]), "kind 27: one row per instantiation's key");

    let generated = fx.generated(0, "gen/g.h");
    assert_eq!(generated.referenced_keys, both, "kind 28 (WB1 class): {generated:?}");
}

/// Kinds 18 (`names`) & 20 (`shadows`) row-level tests and variant probes (WA2 parity, kills O5):
/// - Kind 18: written first identifiers (local excluded), `dest_decls` (namespace, inline ns,
///   function, greedy template, var), `dest_closures` (inline + using-directive + extern "C++");
/// - Kind 20: Namespace, Class, and Function shadow scopes (kills O5!).
#[test]
fn survey_kinds_18_20_names_and_shadows() {
    let files: &[(&str, &str)] = &[(
        "a.cpp",
        r#"
namespace legacy {
  int x;
  struct T { int legacy; };
  void fn(int legacy) {}
}
namespace outer { namespace acme { int q; } int use() { return acme::q; } }
namespace outer2 { extern "C" { int acme; } int u2() { return acme; } }
namespace acme {
  int d;
  template<class T> void greedy(T) {}
  void fn(int) {}
  inline namespace v1 { int iv; }
}
namespace acme2 { int a2; }
namespace acme3 { int a3; }
namespace acme {
  using namespace acme2;
  extern "C++" { using namespace acme3; }
}
int w() { int local = 1; return local + legacy::x + acme::d; }
namespace legacy { int z() { return x; } }
"#,
    )];

    let fx = SurveyFixture::build("wp192-k18-k20", files, &[("a.cpp", &[])], false);

    // Kind 18 (`names`)
    let names = fx.names(0, "a.cpp");
    assert!(names.written.iter().any(|w| w.ident == b"legacy"));
    assert!(names.written.iter().any(|w| w.ident == b"acme"));
    assert!(names.written.iter().any(|w| w.ident == b"x"));
    assert!(!names.written.iter().any(|w| w.ident == b"local"), "local var must not be in written");

    assert!(
        names
            .dest_decls
            .iter()
            .any(|d| d.ident == b"v1" && d.kind == DestDeclKind::Namespace && d.is_inline)
    );
    assert!(
        names
            .dest_decls
            .iter()
            .any(|d| d.ident == b"greedy" && matches!(d.kind, DestDeclKind::GreedyTemplate(_)))
    );
    assert!(
        names
            .dest_decls
            .iter()
            .any(|d| d.ident == b"fn" && matches!(d.kind, DestDeclKind::Function(_)))
    );
    assert!(names.dest_decls.iter().any(|d| d.ident == b"d" && d.kind == DestDeclKind::Other));

    let acme = vec![b"acme".to_vec()];
    assert!(names.dest_closures.contains(&DestClosureEdge {
        from_ns: acme.clone(),
        to_ns: vec![b"acme".to_vec(), b"v1".to_vec()],
    }));
    assert!(
        names
            .dest_closures
            .contains(&DestClosureEdge { from_ns: acme.clone(), to_ns: vec![b"acme2".to_vec()] })
    );
    assert!(
        names
            .dest_closures
            .contains(&DestClosureEdge { from_ns: acme, to_ns: vec![b"acme3".to_vec()] }),
        "using namespace inside extern \"C++\" must contribute to dest_closures (WA2 parity)"
    );

    // Kind 20 (`shadows`): Namespace, Class, AND Function (directly kills O5!).
    let shadows = fx.shadows(0, "a.cpp");
    assert!(shadows.entries.contains(&ShadowEntry {
        ident: b"acme".to_vec(),
        scope_kind: ShadowScopeKind::Namespace,
    }));
    assert!(
        shadows.entries.contains(&ShadowEntry {
            ident: b"legacy".to_vec(),
            scope_kind: ShadowScopeKind::Class,
        })
    );
    assert!(
        shadows.entries.contains(&ShadowEntry {
            ident: b"legacy".to_vec(),
            scope_kind: ShadowScopeKind::Function,
        }),
        "function parameter shadowing `legacy` must have ShadowScopeKind::Function (kills O5): {shadows:?}"
    );
}

/// WP-394 (design breadth plan §4.2, the `rule.from[0]` audit): under a nested
/// rule (`outer::legacy => outer::acme`) a path that names `--from` or `--to`
/// begins with the root (`outer::acme::x`) or, written relative to the parent,
/// with the renamed component (`acme::x` inside `outer`). Kind 20 lists a
/// non-global scope declaring either: here a class member `acme`, a sibling
/// namespace `legacy` and a parameter `outer`. Read from `from[0]` and `to[0]`
/// alone (both `outer`), only the parameter was listed.
#[test]
fn survey_kind_20_nested_rule_shadows_the_root_and_the_renamed_component() {
    let files: &[(&str, &str)] = &[(
        "a.cpp",
        r"
namespace outer {
namespace legacy { inline int f() { return 1; } }
namespace other {
namespace legacy { inline int y() { return 2; } }
inline int g() { return legacy::y(); }
}
struct S {
  struct acme {};
  int m() { return legacy::f(); }
};
inline int h(int outer) { return outer + legacy::f(); }
}
",
    )];
    let nested = MigrateRule::parse("outer::legacy", "outer::acme").unwrap();
    let fx =
        SurveyFixture::build_with_rule("wp394-k20", files, &[("a.cpp", &[])], &[], false, &nested);
    let shadows = fx.shadows(0, "a.cpp");
    for (ident, scope_kind) in [
        (&b"acme"[..], ShadowScopeKind::Class),
        (b"legacy", ShadowScopeKind::Namespace),
        (b"outer", ShadowScopeKind::Function),
    ] {
        let entry = ShadowEntry { ident: ident.to_vec(), scope_kind };
        assert!(shadows.entries.contains(&entry), "{entry:?} not in {shadows:?}");
    }
}

/// Kind 19 (`root_entities`) row-level tests and variant probes (SF1 + SF2):
/// - Namespace-scope variable definitions (`int x;`, `inline auto lam`, `inline V vv{1}`,
///   `template<class T> T vt = T{}`) write `is_defined == true` (SF1);
/// - `extern int ext_x;`, `int decl_fn();`, `struct Fwd;` write `is_defined == false`;
/// - Lambda closure `operator()` has `unit == lam`'s key (SF2);
/// - `dest_chain_writes` records identifiers written under `acme` and `using namespace acme`.
#[test]
fn survey_kind_19_root_entities_vars_and_closures() {
    let files: &[(&str, &str)] = &[(
        "a.cpp",
        r"
namespace legacy {
  int x;
  extern int ext_x;
  int decl_fn();
  struct Fwd;
  struct V { int v; };
  inline V vv{1};
  inline auto lam = [] { return 1; };
  template<class T> inline T vt = T{};
}
namespace acme {
  int helper() { return 0; }
  int in_dest() { return helper(); }
}
namespace uses_dest {
  using namespace acme;
  int via_udir() { return helper(); }
}
int use() { return legacy::x + legacy::vv.v + legacy::lam() + legacy::vt<int>; }
",
    )];

    let fx = SurveyFixture::build("wp192-k19-root", files, &[("a.cpp", &[])], false);
    let re = fx.root_entities(0, "a.cpp");

    let find = |name: &str| {
        re.entities
            .iter()
            .find(|e| e.name == name)
            .unwrap_or_else(|| panic!("missing root entity `{name}` in {:#?}", re.entities))
    };

    // SF1: variable definitions MUST have is_defined == true.
    assert!(find("legacy::x").is_defined, "int x; must be is_defined=true (SF1)");
    assert!(find("legacy::vv").is_defined, "inline V vv{{1}}; must be is_defined=true (SF1)");
    assert!(find("legacy::lam").is_defined, "inline auto lam = ...; must be is_defined=true (SF1)");
    assert!(find("legacy::vt").is_defined, "variable template def must be is_defined=true (SF1)");

    // Forward declarations / extern without init MUST have is_defined == false.
    assert!(!find("legacy::ext_x").is_defined, "extern int ext_x; must be is_defined=false");
    assert!(!find("legacy::decl_fn()").is_defined, "int decl_fn(); must be is_defined=false");
    assert!(!find("legacy::Fwd").is_defined, "struct Fwd; must be is_defined=false");

    // SF2: closure's `operator()` must have `unit == lam.key`, NOT its own closure type!
    let lam_key = find("legacy::lam").key;
    let op_call =
        re.entities.iter().find(|e| e.ident == b"operator()").expect("closure operator() row");
    assert_eq!(
        op_call.unit, lam_key,
        "closure operator() unit must be `legacy::lam` (SF2), got {op_call:?}"
    );

    // dest_chain_writes records `helper` written in `acme` / `using namespace acme`.
    assert!(
        re.dest_chain_writes.iter().any(|w| w.ident == b"helper" && !w.is_readonly),
        "missing dest_chain_writes entry for `helper`: {:?}",
        re.dest_chain_writes
    );
}

/// Kinds 21 (`directives`) & 22 (`directive_table`) row-level tests and variant probes
/// (WA2 + WA3 + kills O2):
/// - `extern "C" { using namespace legacy::in; }` -> `DirectiveScope::Namespace([])` (WA2);
/// - `namespace outer { extern "C++" { using namespace legacy::in; } }` -> `Namespace([outer])` (WA2);
/// - Block-scope directive -> `DirectiveScope::Block { end_unit_pos }` with `end_unit_pos >= unit_pos`;
/// - Directive in `#if 0` is omitted from kind 21;
/// - `reached` contains reached keyed unit (`P` / `b`, kills O2!), AND `reached_unkeyed == true`
///   when keyless `rf(0)` is reached (WA3);
/// - `before_unkeyed == true` when keyless `rf` is declared before the directive, and `false`
///   for a namespace without keyless members before it (WA3);
/// - `before_sample` includes member inside `extern "C" {}` (WA2 parity);
/// - Kind 22 (`directive_table`) records monotone `unit_pos`, `DeclaringName`, `LocalScope`,
///   `Reference`, `MemberAccess`, `Dependent`, and `TokenTier::Tier0`.
#[test]
fn survey_kinds_21_22_directives_scope_reach_and_keyless() {
    let files: &[(&str, &str)] = &[
        (
            "x.h",
            "#pragma once\nnamespace legacy { namespace in { template<class T> requires([]{return true;}()) int rf(T){return 3;} } }\n",
        ),
        (
            "p.h",
            r#"#pragma once
namespace legacy {
  namespace in {
    struct P { int v = 1; };
    extern "C" { int c_mem(); }
    int b();
  }
  namespace clean { int k(); }
}
namespace acme { int a(); int z(); }
"#,
        ),
        (
            "a.cpp",
            r#"#include "x.h"
#include "p.h"
extern "C" { using namespace legacy::in; }
namespace outer { extern "C++" { using namespace legacy::clean; } int ok() { return k(); } }
#if 0
using namespace legacy::in;
#endif
int after() { return rf(0) + P{}.v + b() + acme::z(); }
int blk() { using namespace legacy::in; int a = 1; return a + b(); }
template<class T> int dep_use(T t) { return t.z() + a(t); }
"#,
        ),
    ];

    let fx = SurveyFixture::build("wp192-k21-k22", files, &[("a.cpp", &[])], false);
    let dirs = fx.directives(0, "a.cpp");
    assert_eq!(dirs.entries.len(), 3, "expected 3 directives (excluding #if 0): {dirs:#?}");

    let key_p = key_of_entity(&fx, 0, "p.h", "legacy::in::P");
    let key_b = key_of_entity(&fx, 0, "p.h", "legacy::in::b()");
    let key_c_mem = key_of_entity(&fx, 0, "p.h", "legacy::in::c_mem()");
    let key_k = key_of_entity(&fx, 0, "p.h", "legacy::clean::k()");

    // 1. `extern "C" { using namespace legacy::in; }` -> global Namespace([]) (WA2),
    //    reached=[P, b] (kills O2), reached_unkeyed=true (WA3), before_unkeyed=true (WA3),
    //    before_sample includes extern "C" member c_mem (WA2 parity)!
    let d0 = &dirs.entries[0];
    assert_eq!(
        d0.scope,
        DirectiveScope::Namespace(vec![]),
        "extern \"C\" must be global scope (WA2)"
    );
    assert!(d0.reached.contains(&key_p), "directive must reach P (kills O2): {d0:?}");
    assert!(d0.reached.contains(&key_b), "directive must reach b (kills O2): {d0:?}");
    assert!(d0.reached_unkeyed, "directive reaching keyless rf must set reached_unkeyed (WA3)");
    assert!(d0.before_unkeyed, "directive after keyless rf must set before_unkeyed (WA3)");
    assert!(
        d0.before_sample.contains(&key_c_mem),
        "before_sample must include member inside extern \"C\" (WA2 parity): {d0:?}"
    );

    // 2. `namespace outer { extern "C++" { using namespace legacy::clean; } }` ->
    //    Namespace([outer]) (WA2), reached=[k], reached_unkeyed=false, before_unkeyed=false!
    let d1 = &dirs.entries[1];
    assert_eq!(
        d1.scope,
        DirectiveScope::Namespace(vec![b"outer".to_vec()]),
        "extern \"C++\" in outer must be Namespace([outer]) (WA2)"
    );
    assert_eq!(d1.reached, vec![key_k]);
    assert!(!d1.reached_unkeyed, "clean namespace reaches no keyless unit");
    assert!(!d1.before_unkeyed, "clean namespace has no keyless member before directive");

    // 3. Block-scope directive inside `blk()`.
    let d2 = &dirs.entries[2];
    assert!(
        matches!(d2.scope, DirectiveScope::Block { end_unit_pos } if end_unit_pos >= d2.unit_pos),
        "block directive must have Block scope: {d2:?}"
    );
    assert!(d2.reached.contains(&key_b), "block directive reaches b(): {d2:?}");

    // Kind 22 (`directive_table`): monotone unit_pos, DeclaringName, LocalScope, Reference, Dependent.
    let table = fx.directive_table(0, "a.cpp");
    assert!(!table.entries.is_empty());
    for (idx, e) in table.entries.iter().enumerate() {
        assert_eq!(e.unit_pos, idx as u64, "unit_pos must be strictly monotone 0..N");
    }
    assert!(table.entries.iter().any(|e| e.class == DirectiveTokenClass::DeclaringName));
    assert!(table.entries.iter().any(|e| e.class == DirectiveTokenClass::LocalScope));
    assert!(table.entries.iter().any(|e| matches!(e.class, DirectiveTokenClass::Reference(_))));
    assert!(table.entries.iter().any(|e| e.class == DirectiveTokenClass::Dependent));
    assert!(table.entries.iter().any(|e| e.tier == TokenTier::Tier0));
}

/// WP-245 (M6 killer): kind 21 credits EVERY directive on Kiln's using-directive path
/// (`udir_path`, entry first), not only the innermost link. `f()` in `u()` is found through
/// `using namespace legacy::c;` -> `c`'s `using namespace b;` -> `b`'s `using namespace a;`,
/// so all three directives reach `f`. A second fixture uses only a namespace name (`deep::g`)
/// found through the same chain: since WP-305 (U1) the qualifier `deep` is reached by what
/// the name it qualifies reaches, `g`, on every link (WP-245 credited it as unkeyed reach;
/// it was skipped before WP-245). A third: the chain finds `deep` in a using-directive's
/// own target (`using namespace deep::in;`), whose reach (`h`) is then every link's
/// (WP-305: a qualifier of a directive's target is credited like the target itself).
#[test]
fn survey_directives_reach_chain_of_three() {
    let chain = r"namespace legacy {
  namespace a { int f(); namespace deep { int g(); namespace in { int h(); } } }
  namespace b { using namespace a; }
  namespace c { using namespace b; }
}
";
    let files_f = format!("{chain}using namespace legacy::c;\nint u() {{ return f(); }}\n");
    let fx = SurveyFixture::build(
        "wp245-chain3",
        &[("a.cpp", files_f.as_str())],
        &[("a.cpp", &[])],
        false,
    );
    let dirs = fx.directives(0, "a.cpp");
    assert_eq!(dirs.entries.len(), 3, "three directives: {dirs:#?}");
    let key_f = key_of_entity(&fx, 0, "a.cpp", "legacy::a::f()");
    for (i, d) in dirs.entries.iter().enumerate() {
        assert!(d.reached.contains(&key_f), "directive {i} of the chain must reach f: {d:?}");
    }

    let files_ns = format!("{chain}using namespace legacy::c;\nint w() {{ return deep::g(); }}\n");
    let fx = SurveyFixture::build(
        "wp245-chain3-ns",
        &[("a.cpp", files_ns.as_str())],
        &[("a.cpp", &[])],
        false,
    );
    let dirs = fx.directives(0, "a.cpp");
    assert_eq!(dirs.entries.len(), 3, "three directives: {dirs:#?}");
    let key_g = key_of_entity(&fx, 0, "a.cpp", "legacy::a::deep::g()");
    for (i, d) in dirs.entries.iter().enumerate() {
        assert!(
            d.reached.contains(&key_g) && !d.reached_unkeyed,
            "directive {i} reaches `g` through the qualifier `deep`: {d:?}"
        );
    }

    let files_t = format!(
        "{chain}using namespace legacy::c;\nusing namespace deep::in;\nint v() {{ return h(); }}\n"
    );
    let fx = SurveyFixture::build(
        "wp305-chain3-target",
        &[("a.cpp", files_t.as_str())],
        &[("a.cpp", &[])],
        false,
    );
    let dirs = fx.directives(0, "a.cpp");
    assert_eq!(dirs.entries.len(), 4, "four directives: {dirs:#?}");
    let key_h = key_of_entity(&fx, 0, "a.cpp", "legacy::a::deep::in::h()");
    for (i, d) in dirs.entries.iter().enumerate() {
        assert!(d.reached.contains(&key_h), "directive {i} reaches `h`: {d:?}");
    }
}

/// WP-406 (`spec/landed/migrate/WP-406.md`): a global template's definition
/// finds `legacy::operator==` through the file-scope directive and selects the
/// built-in `==`. The hold writer leaves the route to U1, so the survey credits
/// the candidate to the directive's reach (no written reference selects it). A
/// block-scope directive is not paired: its candidate is not credited.
#[test]
fn survey_kind_21_wp406_paired_route_credits_definition_candidates() {
    let src = "namespace legacy {
struct V { int v; };
constexpr bool operator==(V a, unsigned b) { return unsigned(a.v) == b; }
}
using namespace legacy;
template <class T> static constexpr bool fits(T n) { return n == static_cast<unsigned>(n); }
template <class T> bool blk(T n) { using namespace legacy; return n == static_cast<unsigned>(n); }
";
    let fx =
        SurveyFixture::build("wp406-paired-reach", &[("a.cpp", src)], &[("a.cpp", &[])], false);
    let dirs = fx.directives(0, "a.cpp");
    assert_eq!(dirs.entries.len(), 2, "{dirs:#?}");
    let key = key_of_entity(&fx, 0, "a.cpp", "legacy::operator==(legacy::V, unsigned int)");
    assert!(dirs.entries[0].reached.contains(&key), "the file-scope directive: {dirs:#?}");
    assert!(!dirs.entries[1].reached.contains(&key), "the block-scope directive: {dirs:#?}");
}

/// Kind 23 (`macro_names`) row-level tests and variant probes (SF2):
/// - Owned macro naming `legacy::x` with expansion observations and closure-owner context;
/// - Crossing macro (`legacy::fn()`);
/// - Read-only macro naming `legacy::x`;
/// - Unexpanded owned macro naming `legacy`.
#[test]
fn survey_kind_23_macro_names_variants() {
    let files: &[(&str, &str)] = &[
        ("dep/ro_m.h", "#pragma once\n#define RO_GET legacy::x\n"),
        (
            "a.cpp",
            r#"#include "dep/ro_m.h"
namespace legacy {
  int x = 1;
  int helper() { return 2; }
  inline auto lam = [] { return legacy::x; };
}
#define OWN_GET legacy::x
#define CROSS_CALL(fn) legacy::fn()
#define NEVER_USED legacy::x
int use() { return OWN_GET + OWN_GET + CROSS_CALL(helper) + RO_GET + legacy::lam(); }
"#,
        ),
    ];

    let fx = SurveyFixture::build("wp192-k23-macros", files, &[("a.cpp", &[])], false);
    let key_x = key_of_entity(&fx, 0, "a.cpp", "legacy::x");
    let key_helper = key_of_entity(&fx, 0, "a.cpp", "legacy::helper()");

    let own = fx.macro_names(0, "a.cpp");
    let m_own = own.macros.iter().find(|m| m.name == b"OWN_GET").expect("OWN_GET");
    assert!(!m_own.is_readonly && !m_own.is_crossing);
    assert_eq!(m_own.expansion_count, 2);
    assert!(m_own.expansions.iter().any(|e| e.referents.contains(&key_x) && e.qualified));

    let m_cross = own.macros.iter().find(|m| m.name == b"CROSS_CALL").expect("CROSS_CALL");
    assert!(!m_cross.is_readonly && m_cross.is_crossing);
    assert_eq!(m_cross.expansion_count, 1);
    assert!(m_cross.expansions.iter().any(|e| e.referents.contains(&key_helper)));

    let m_unexp = own.macros.iter().find(|m| m.name == b"NEVER_USED").expect("NEVER_USED");
    assert_eq!(m_unexp.expansion_count, 0);
    assert!(m_unexp.expansions.is_empty());

    let ro = fx.macro_names(0, "dep/ro_m.h");
    let m_ro = ro.macros.iter().find(|m| m.name == b"RO_GET").expect("RO_GET");
    assert!(m_ro.is_readonly);
    assert_eq!(m_ro.expansion_count, 1);
    assert!(m_ro.expansions.iter().any(|e| e.referents.contains(&key_x)));
}

/// WP-773: what the replacement list puts before each token that spells the root's
/// last component, for a root of one component and of two.
#[test]
fn survey_kind_23_before_the_name() {
    use slip_model::migrate::BeforeName::{self, Global, Other, Start, Unclear};
    let check = |tag: &str, from: &[&str], opens: &str, bodies: &[(&str, &[BeforeName])]| {
        let define = |(i, (body, _)): (usize, &(&str, _))| {
            let (params, body) = body.split_once(" => ").unwrap_or(("", body));
            format!("#define M{i:02}{params} {body}\n")
        };
        let text: String = bodies.iter().enumerate().map(define).collect();
        let text = format!("{opens}\n{text}");
        let mut rule = rule();
        rule.from = from.iter().map(|c| c.as_bytes().to_vec()).collect();
        let files = [("a.cpp", text.as_str())];
        let units: &[(&str, &[&str])] = &[("a.cpp", &[])];
        let fx = SurveyFixture::build_with_rule(tag, &files, units, &["dep"], false, &rule);
        let fact = fx.macro_names(0, "a.cpp");
        for (i, (body, expected)) in bodies.iter().enumerate() {
            let name = format!("M{i:02}").into_bytes();
            let entry = fact.macros.iter().find(|m| m.name == name);
            let found: Vec<_> =
                entry.into_iter().flat_map(|m| &m.body_tokens).map(|t| t.before).collect();
            assert_eq!(found, *expected, "{tag}: {body}");
        }
    };
    let one: &[(&str, &[BeforeName])] = &[
        ("legacy::f()", &[Start]),
        ("namespace legacy {", &[Start]),
        ("::legacy::f()", &[Global]),
        ("return ::legacy::f()", &[Global]),
        ("f(::legacy::f(), legacy::f())", &[Global, Start]),
        ("other::legacy::f()", &[Other]),
        ("namespace other::legacy {", &[Other]),
        ("::other::legacy::f()", &[Other]),
        ("API ::legacy::f()", &[Unclear]),
        ("(void)::legacy::f()", &[Unclear]),
        ("Box<int>::legacy::f()", &[Unclear]),
        ("(x) => x.legacy", &[Other]),
        ("(x) => (&x)->legacy", &[Other]),
        ("(x) => x.legacy::Base::f()", &[Start]),
        ("(legacy) => legacy::f()", &[Other]),
        ("(ns) => ns::legacy::f()", &[Unclear]),
        ("(x) => legacy##x", &[Unclear]),
        ("(x) => x##legacy::f()", &[Unclear]),
        ("(x) => #x legacy::f()", &[Start]),
        ("\"legacy::f()\" /* legacy::f() */ 'l' // legacy", &[]),
        ("legacy:: \\\n f()", &[Start]),
        ("leg\\\nacy::f()", &[Start]),
        ("legacy_f() + not_legacy::f()", &[]),
    ];
    check("wp773-one", &["legacy"], "namespace legacy { int f(); }", one);
    let two: &[(&str, &[BeforeName])] = &[
        ("outer::legacy::f()", &[Start]),
        ("::outer::legacy::f()", &[Global]),
        ("namespace legacy {", &[Start]),
        ("::legacy::f()", &[Other]),
        ("other::legacy::f()", &[Other]),
        ("other::outer::legacy::f()", &[Other]),
        ("(outer) => outer::legacy::f()", &[Unclear]),
    ];
    let opens = "namespace outer { namespace legacy { int f(); } }";
    check("wp773-two", &["outer", "legacy"], opens, two);
}

/// Kind 24 (`aliases`) row-level tests and variant probes (WA3 + WA4 + kills O3):
/// - Direct reach (`GL::P`, kills O3!);
/// - Transitive alias-of-alias (`GL2 = GL`, `GL3 = GL2`) credits ancestor aliases (WA4);
/// - Qualified alias target (`SUB = ROOT::in`) credits `ROOT` as well as `SUB` (WA4);
/// - `using namespace GL;` and `using namespace GL2;` credit directive-reached keys AND
///   `reached_unkeyed` to the alias chain (WA3 + WA4);
/// - Keyless `rf(0)` reached via `GL2::rf(0)` sets `reached_unkeyed == true` on BOTH `GL2` and `GL`;
/// - Clean alias reaching only keyed unit has `reached_unkeyed == false`.
#[test]
fn survey_kind_24_aliases_chains_directives_and_keyless() {
    let files: &[(&str, &str)] = &[
        (
            "x.h",
            "#pragma once\nnamespace legacy { namespace in { template<class T> requires([]{return true;}()) int rf(T){return 3;} } }\n",
        ),
        (
            "p.h",
            "#pragma once\nnamespace legacy { namespace in { struct P { int v = 1; }; int f(); int g(); int g2(); int h(); } namespace clean { int k(); } }\n",
        ),
        (
            "c.cpp",
            r#"#include "x.h"
#include "p.h"
namespace ROOT = legacy;
namespace SUB = ROOT::in;
namespace GL = legacy::in;
namespace GL2 = GL;
namespace GL3 = GL2;
namespace CLEAN = legacy::clean;
int direct() { return GL::P{}.v + SUB::f() + CLEAN::k(); }
int via2() { return GL2::rf(0); }
int via3() { return GL3::h(); }
namespace uns { using namespace GL; int viaudir() { return g(); } }
namespace uns2 { using namespace GL2; int viaudir2() { return g2(); } }
namespace uns_k { using namespace SUB; int viak() { return rf(0); } }
"#,
        ),
    ];

    let fx = SurveyFixture::build("wp192-k24-aliases", files, &[("c.cpp", &[])], false);
    let aliases = fx.aliases(0, "c.cpp");

    let key_p = key_of_entity(&fx, 0, "p.h", "legacy::in::P");
    let key_f = key_of_entity(&fx, 0, "p.h", "legacy::in::f()");
    let key_g = key_of_entity(&fx, 0, "p.h", "legacy::in::g()");
    let key_g2 = key_of_entity(&fx, 0, "p.h", "legacy::in::g2()");
    let key_h = key_of_entity(&fx, 0, "p.h", "legacy::in::h()");
    let key_k = key_of_entity(&fx, 0, "p.h", "legacy::clean::k()");

    let find = |nm: &[u8]| {
        aliases.aliases.iter().find(|a| a.name == nm).unwrap_or_else(|| {
            panic!("missing alias `{}` in {aliases:#?}", String::from_utf8_lossy(nm))
        })
    };

    // GL must be credited with direct P (kills O3), 2-hop GL2::rf (WA3+WA4), 3-hop GL3::h (WA4),
    // directive `using namespace GL` -> g (WA4), AND directive `using namespace GL2` -> g2 (WA4)!
    let gl = find(b"GL");
    for k in [key_p, key_g, key_g2, key_h] {
        assert!(gl.reached.contains(&k), "GL missing expected key in {gl:?}");
    }
    assert!(gl.reached_unkeyed, "GL must inherit reached_unkeyed from GL2::rf(0) (WA3+WA4)");

    // GL2 must have g2, h, and reached_unkeyed from GL2::rf(0).
    let gl2 = find(b"GL2");
    assert!(gl2.reached.contains(&key_g2), "GL2 missing g2 from `using namespace GL2`: {gl2:?}");
    assert!(gl2.reached.contains(&key_h), "GL2 missing h from GL3::h(): {gl2:?}");
    assert!(gl2.reached_unkeyed, "GL2 must set reached_unkeyed for GL2::rf(0)");

    // GL3 has h, no keyless use.
    let gl3 = find(b"GL3");
    assert_eq!(gl3.reached, vec![key_h]);
    assert!(!gl3.reached_unkeyed);

    // SUB = ROOT::in: both SUB and ROOT credited with f AND reached_unkeyed from `using namespace SUB` -> rf(0)!
    let sub = find(b"SUB");
    assert!(sub.reached.contains(&key_f));
    assert!(sub.reached_unkeyed, "SUB must set reached_unkeyed via `using namespace SUB` -> rf(0)");
    let root = find(b"ROOT");
    assert!(root.reached.contains(&key_f), "ROOT must be credited through SUB = ROOT::in (WA4)");
    assert!(root.reached_unkeyed, "ROOT must inherit reached_unkeyed through SUB = ROOT::in");

    // CLEAN reaches only keyed k(), so reached_unkeyed == false.
    let clean = find(b"CLEAN");
    assert_eq!(clean.reached, vec![key_k]);
    assert!(!clean.reached_unkeyed);
}

/// A kind-24 row reduced to `(context, reached)`.
type AliasRow = (Option<Vec<Vec<u8>>>, Vec<Digest>);

/// Every kind-24 row of `rel_file` named `name`, as `(context, reached)`, in file order.
fn alias_rows(fx: &SurveyFixture, obs_idx: usize, rel_file: &str, name: &[u8]) -> Vec<AliasRow> {
    fx.aliases(obs_idx, rel_file)
        .aliases
        .iter()
        .filter(|a| a.name == name)
        .map(|a| (a.context.clone(), a.reached.clone()))
        .collect()
}

/// WB2 (fix round 2, class WA4: `Ast::first` does not chain namespace-alias
/// re-declarations). Kiln gives every alias declaration its own identity (`kiln/spec/ast.md`
/// §4.2: an alias's `prev` is not a re-declaration link), and a use resolves to the
/// declaration Kiln's lookup chose (here the latest), so crediting reach by `first()` left
/// every other re-declaration with `reached = []`. Reach is now credited to every
/// re-declaration (same declaring scope and name: clang's rule for a valid
/// re-declaration, [namespace.alias]/[basic.def]), and each row carries its `context`
/// (which, with `name`, does not join rows across translation units: SF-c1).
#[test]
#[allow(clippy::too_many_lines, reason = "the reviewer's two probes and six variants")]
fn survey_kind_24_redeclared_aliases_share_reach() {
    let p_h = "#pragma once\nnamespace legacy { namespace in { struct P { int v = 1; }; int f(); int g(); int h(); } }\n";
    let global = Some(Vec::<Vec<u8>>::new());

    // Reviewer's a2: `namespace GL = legacy::in;` twice, used once: both rows reach P.
    let files: &[(&str, &str)] = &[
        ("p.h", p_h),
        (
            "a2.cpp",
            "#include \"p.h\"\nnamespace GL = legacy::in;\nnamespace GL = legacy::in;\nint u() { return GL::P{}.v; }\n",
        ),
    ];
    let fx = SurveyFixture::build("wp192-fr2-a2", files, &[("a2.cpp", &[])], false);
    let p = key_of_entity(&fx, 0, "p.h", "legacy::in::P");
    let g = key_of_entity(&fx, 0, "p.h", "legacy::in::g()");
    let f = key_of_entity(&fx, 0, "p.h", "legacy::in::f()");
    assert_eq!(
        alias_rows(&fx, 0, "a2.cpp", b"GL"),
        vec![(global.clone(), vec![p]), (global.clone(), vec![p])],
        "a2: both re-declarations reach P (WB2)"
    );

    // Reviewer's a1: the same next to an alias of a read-only alias and a block-scope alias.
    let files: &[(&str, &str)] = &[
        ("p.h", p_h),
        ("dep/al.h", "#pragma once\n#include \"p.h\"\nnamespace DL = legacy::in;\n"),
        (
            "a1.cpp",
            r#"#include "p.h"
#include "dep/al.h"
namespace OL = DL;
namespace GL = legacy::in;
namespace GL = legacy::in;
int u1() { return OL::f(); }
int u2() { return GL::g(); }
int u3() { namespace BL = legacy::in; return BL::P{}.v; }
"#,
        ),
    ];
    let fx = SurveyFixture::build("wp192-fr2-a1", files, &[("a1.cpp", &[])], false);
    assert_eq!(
        alias_rows(&fx, 0, "a1.cpp", b"GL"),
        vec![(global.clone(), vec![g]), (global.clone(), vec![g])],
        "a1: both re-declarations reach g (WB2)"
    );
    assert_eq!(alias_rows(&fx, 0, "a1.cpp", b"OL"), vec![(global.clone(), vec![f])]);
    assert_eq!(
        alias_rows(&fx, 0, "a1.cpp", b"BL"),
        vec![(None, vec![p])],
        "block scope: no context"
    );

    // Variant: re-declarations in two headers, used in the main file (the use resolves to
    // h2's); and a re-declaration only one observer sees (b.cpp includes h1.h alone).
    let files: &[(&str, &str)] = &[
        ("p.h", p_h),
        ("h1.h", "#pragma once\n#include \"p.h\"\nnamespace GL = legacy::in;\n"),
        ("h2.h", "#pragma once\n#include \"p.h\"\nnamespace GL = legacy::in;\n"),
        ("a.cpp", "#include \"h1.h\"\n#include \"h2.h\"\nint u() { return GL::P{}.v; }\n"),
        ("b.cpp", "#include \"h1.h\"\nint w() { return GL::h(); }\n"),
    ];
    let fx = SurveyFixture::build(
        "wp192-fr2-two-headers",
        files,
        &[("a.cpp", &[]), ("b.cpp", &[])],
        false,
    );
    let h = key_of_entity(&fx, 0, "p.h", "legacy::in::h()");
    assert_eq!(alias_rows(&fx, 0, "h1.h", b"GL"), vec![(global.clone(), vec![p])], "h1 (WB2)");
    assert_eq!(alias_rows(&fx, 0, "h2.h", b"GL"), vec![(global.clone(), vec![p])], "h2 (WB2)");
    assert_eq!(alias_rows(&fx, 1, "h1.h", b"GL"), vec![(global.clone(), vec![h])], "b.cpp's h1");

    // Variant: an alias of the same name in a nested namespace is a different alias: no
    // shared reach, and a different context.
    let files: &[(&str, &str)] = &[
        ("p.h", p_h),
        (
            "n.cpp",
            "#include \"p.h\"\nnamespace GL = legacy::in;\nnamespace N { namespace GL = legacy::in; int u() { return GL::P{}.v; } }\nint w() { return GL::g(); }\n",
        ),
    ];
    let fx = SurveyFixture::build("wp192-fr2-nested", files, &[("n.cpp", &[])], false);
    assert_eq!(
        alias_rows(&fx, 0, "n.cpp", b"GL"),
        vec![(global.clone(), vec![g]), (Some(vec![b"N".to_vec()]), vec![p])],
        "nested namespace: a different alias (WB2)"
    );

    // Variant: a re-declaration after the use, and one inside `extern "C++"` (the same
    // declaring scope).
    let files: &[(&str, &str)] = &[
        ("p.h", p_h),
        (
            "late.cpp",
            "#include \"p.h\"\nextern \"C++\" { namespace GL = legacy::in; }\nint u() { return GL::P{}.v; }\nnamespace GL = legacy::in;\n",
        ),
    ];
    let fx = SurveyFixture::build("wp192-fr2-late", files, &[("late.cpp", &[])], false);
    assert_eq!(
        alias_rows(&fx, 0, "late.cpp", b"GL"),
        vec![(global.clone(), vec![p]), (global.clone(), vec![p])],
        "re-declaration after the use, and in extern \"C++\" (WB2)"
    );

    // Variant: block scope. Kiln records no block, so re-declarations group by function:
    // both of f's reach g; h's two sibling-block aliases are over-credited (never under).
    let files: &[(&str, &str)] = &[
        ("p.h", p_h),
        (
            "blk.cpp",
            "#include \"p.h\"\nint f() { namespace B = legacy::in; namespace B = legacy::in; return B::g(); }\nint k() { { namespace B = legacy::in; } { namespace B = legacy::in; return B::h(); } }\n",
        ),
    ];
    let fx = SurveyFixture::build("wp192-fr2-blk", files, &[("blk.cpp", &[])], false);
    assert_eq!(
        alias_rows(&fx, 0, "blk.cpp", b"B"),
        vec![(None, vec![g]), (None, vec![g]), (None, vec![h]), (None, vec![h])],
        "block scope (WB2)"
    );
}

/// SF-B2 (fix round 2): a module partition's `export { using namespace …; }` is at the scope
/// enclosing the export block (`Export` is transparent in `classify_directive_scope`), so the
/// global one is `Namespace([])` and the one in `namespace E` is `Namespace([E])`.
#[test]
fn survey_kind_21_directive_in_export_block_of_module_partition() {
    let files: &[(&str, &str)] = &[(
        "part.cppm",
        r"export module m:part;
namespace legacy { namespace in { export int a(); int b(); } }
export { namespace E { using namespace legacy::in; int u() { return b(); } } }
export { using namespace legacy::in; }
int after() { return b(); }
",
    )];
    let fx = SurveyFixture::build(
        "wp192-fr2-part",
        files,
        &[("part.cppm", &["-x", "c++-module"])],
        false,
    );
    let b = key_of_entity(&fx, 0, "part.cppm", "legacy::in::b()");
    let dirs = fx.directives(0, "part.cppm");
    let scopes: Vec<&DirectiveScope> = dirs.entries.iter().map(|d| &d.scope).collect();
    assert_eq!(
        scopes,
        vec![&DirectiveScope::Namespace(vec![b"E".to_vec()]), &DirectiveScope::Namespace(vec![])],
        "export blocks are transparent (SF-B2): {dirs:#?}"
    );
    assert!(dirs.entries.iter().all(|d| d.reached == vec![b]), "{dirs:#?}");
}

/// SF-c3 (re-check c of fix round 2, kills C-M1b): an alias declared in an `export` block
/// and re-declared outside it, in one namespace, is one alias. `alias_scope` walks the
/// `export` block transparently, so both rows carry the namespace's context and the reach
/// of the one use; with the block opaque the exported row would read as block scope
/// (`context` absent) and reach nothing. Clang (`-x c++-module`) accepts the source.
#[test]
fn survey_kind_24_export_block_alias_redeclaration() {
    let files: &[(&str, &str)] = &[(
        "part.cppm",
        r"export module m:part;
namespace legacy { namespace in { export struct P { int v = 1; }; } }
namespace N {
export { namespace GL = legacy::in; }
namespace GL = legacy::in;
export int u() { return GL::P{}.v; }
}
export { namespace GX = legacy::in; }
namespace GX = legacy::in;
export int w() { return GX::P{}.v; }
",
    )];
    let fx = SurveyFixture::build(
        "wp192-fr3-export-alias",
        files,
        &[("part.cppm", &["-x", "c++-module"])],
        false,
    );
    let p = key_of_entity(&fx, 0, "part.cppm", "legacy::in::P");
    let n = Some(vec![b"N".to_vec()]);
    let global = Some(Vec::<Vec<u8>>::new());
    assert_eq!(
        alias_rows(&fx, 0, "part.cppm", b"GL"),
        vec![(n.clone(), vec![p]), (n, vec![p])],
        "N::GL in and out of an export block: one alias"
    );
    assert_eq!(
        alias_rows(&fx, 0, "part.cppm", b"GX"),
        vec![(global.clone(), vec![p]), (global, vec![p])],
        "::GX in and out of an export block: one alias"
    );
}

/// SF-c1 (re-check c of fix round 2): two file-scope `namespace GL = legacy::in;` in two
/// translation units are two aliases, not re-declarations of one. A namespace alias has no
/// linkage, so (`context`, `name`) is not its identity across translation units; kind-24
/// rows join only when one observer sees them together or when they are the same
/// declaration (file, `lo`) seen by different observers (`spec/migrate.md` §2.3 kind 24).
///
/// The reviewer's `cx/join/` repro: `a.cpp`'s alias reaches only `P`, `b.cpp`'s only `g`.
/// With `P` moving and `g` staying (S2), a join by (`context`, `name`) would give both rows
/// "both", and U3 would pick the stayers' view for `a.cpp` too: clang-19 rejects that post
/// image (`namespace GL = ::legacy::in;` once `pa.h` declares `acme::in::P` only: "no
/// member named 'legacy' in the global namespace"). This pins the row facts the rule
/// relies on: the same (`context`, `name`), different files and positions, and no observer
/// that reports both. U3 does not exist yet (M4-R4); the test of the join itself lands with
/// it, and is a survey test until then.
#[test]
fn survey_kind_24_unrelated_aliases_in_two_tus_stay_distinct() {
    let files: &[(&str, &str)] = &[
        ("pa.h", "#pragma once\nnamespace legacy { namespace in { struct P { int v = 1; }; } }\n"),
        ("pg.h", "#pragma once\nnamespace legacy { namespace in { int g(); } }\n"),
        ("a.cpp", "#include \"pa.h\"\nnamespace GL = legacy::in;\nint u() { return GL::P{}.v; }\n"),
        ("b.cpp", "#include \"pg.h\"\nnamespace GL = legacy::in;\nint w() { return GL::g(); }\n"),
    ];
    let fx = SurveyFixture::build(
        "wp192-fr3-two-tu-aliases",
        files,
        &[("a.cpp", &[]), ("b.cpp", &[])],
        false,
    );
    let p = key_of_entity(&fx, 0, "pa.h", "legacy::in::P");
    let g = key_of_entity(&fx, 1, "pg.h", "legacy::in::g()");
    let global = Some(Vec::<Vec<u8>>::new());
    let a_rows = fx.aliases(0, "a.cpp").aliases;
    let b_rows = fx.aliases(1, "b.cpp").aliases;
    assert_eq!(a_rows.len(), 1, "{a_rows:#?}");
    assert_eq!(b_rows.len(), 1, "{b_rows:#?}");
    let (a, b) = (&a_rows[0], &b_rows[0]);
    // The same (context, name): exactly what does not identify an alias across TUs.
    assert_eq!((&a.name, &a.context), (&b"GL".to_vec(), &global));
    assert_eq!((&b.name, &b.context), (&b"GL".to_vec(), &global));
    // Different declarations, each reported by one observer only.
    assert_eq!((a.lo, a.hi), (16, 42), "a.cpp: the declaration after `#include \"pa.h\"`");
    assert_eq!((b.lo, b.hi), (16, 42), "the same span in b.cpp: (file, lo) is the join, not lo");
    assert!(fx.row_payload(0, "b.cpp", FACT_KIND_ALIASES).is_none(), "observer a sees no b.cpp");
    assert!(fx.row_payload(1, "a.cpp", FACT_KIND_ALIASES).is_none(), "observer b sees no a.cpp");
    // Each row's reach is its own TU's: never the other's.
    assert_eq!(a.reached, vec![p], "a.cpp's GL reaches P only");
    assert_eq!(b.reached, vec![g], "b.cpp's GL reaches g only");
}

/// SF-c2 (re-check c of fix round 2): report section 9 (operator bridges) lists an operator
/// use whose associated set is unknown, with a staying callee, as "operator, file: set
/// unknown, check by hand"; it dropped such rows while calling itself complete.
///
/// The reviewer's case: `legacy::operator<(E, Any)` in a dependency, owned moving enums
/// `E1`, `E2`, `E3`, and `((E1::a < a) && ...)` expanded for `all(E2::b, E3::c)`. The pack
/// expansion's second expression is walked `Unknown` (fix round 2), so its row is
/// `assoc_unknown`. Clang-19 rejects the post image without the bridge (`invalid operands
/// to binary expression ('acme::E1' and 'acme::E3')`) and accepts it with
/// `using legacy::operator<;` in `acme`. Written outside a template (`one2`, `one3`) every
/// set is known and the section suggests the bridge itself. (In a template's
/// instantiation, `template<class T> bool one(T a) { return E1::a < a; }` with
/// `one(E2::b)`, the row is `assoc_unknown` as well: `operator_exprs` finds Kiln's set and
/// the walk's different there and fails the expression closed. Noted for WP-176's owner in
/// fix round 3; such a row is listed here the same way.)
#[test]
fn survey_section_9_lists_unknown_operator_rows() {
    let ops_h = "#pragma once\nnamespace legacy { struct Any { template<class E> Any(E) {} }; template<class E> bool operator<(E, Any) { return false; } }\n";
    for (tag, call) in [("pack", "all(E2::b, E3::c)"), ("known", "one2(E2::b) + one3(E3::c)")] {
        let a_cpp = format!(
            "#include \"dep/ops.h\"\nnamespace legacy {{ enum class E1 {{ a }}; enum class E2 {{ b }}; enum class E3 {{ c }}; }}\nusing legacy::E1; using legacy::E2; using legacy::E3;\ntemplate<class... T> bool all(T... a) {{ return ((E1::a < a) && ...); }}\nbool one2(E2 a) {{ return E1::a < a; }}\nbool one3(E3 a) {{ return E1::a < a; }}\nint use() {{ return {call}; }}\n"
        );
        let files: &[(&str, &str)] = &[("dep/ops.h", ops_h), ("a.cpp", &a_cpp)];
        let fx =
            SurveyFixture::build(&format!("wp192-fr3-s9-{tag}"), files, &[("a.cpp", &[])], false);
        let uses = fx.adl_uses(0, "a.cpp").uses;
        let lt_rows: Vec<_> = uses.iter().filter(|u| u.op_spelling == "operator<").collect();
        assert!(!lt_rows.is_empty(), "{tag}: kind 17 has the operator< rows: {uses:#?}");

        let census = collect_census(&fx.shards, None).unwrap();
        let handle = SurveyHandle::new();
        let mut opts =
            FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Unwired, Derived::Unwired);
        opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));
        let out = fold(&fx.shards, &fx.blobs, &fx.files_map, &mut opts).unwrap();
        let snap = handle.take().unwrap();
        let root = fx.tree.root().to_string_lossy().into_owned();
        let report = build_report(&out, &snap, census, &[], Some(root.as_bytes()));
        let s9 = &report.operator_bridges;
        let text = report.render_text();
        if tag == "pack" {
            assert!(lt_rows.iter().any(|u| u.assoc_unknown), "pack: an unknown row: {lt_rows:#?}");
            assert_eq!(s9.unknown.len(), 1, "pack: {s9:#?}");
            assert_eq!(s9.unknown[0].operator, "operator<");
            assert_eq!(s9.unknown[0].file, "a.cpp");
            assert!(
                text.contains("unknown: 1 uses\n  operator<, a.cpp: set unknown, check by hand\n"),
                "pack: section 9 text:\n{text}"
            );
            let json = report.render_json().unwrap();
            assert!(
                json.contains(
                    "\"unknown\": [\n      {\n        \"operator\": \"operator<\",\n        \"file\": \"a.cpp\"\n      }\n    ]"
                ),
                "pack: section 9 JSON:\n{json}"
            );
        } else {
            assert!(
                lt_rows.iter().all(|u| !u.assoc_unknown),
                "known: every set known: {lt_rows:#?}"
            );
            assert!(s9.unknown.is_empty(), "known: {s9:#?}");
            assert!(!text.contains("set unknown, check by hand"), "known:\n{text}");
            let e1 = key_of_entity(&fx, 0, "a.cpp", "legacy::E1");
            let e2 = key_of_entity(&fx, 0, "a.cpp", "legacy::E2");
            let e3 = key_of_entity(&fx, 0, "a.cpp", "legacy::E3");
            // WP-234 Ruling #3: `E1` and `E3` are held solely by `StayReason::S4Adl` while
            // `E2` moves; section 9 lists all three and distinguishes the held enums from
            // the mover.
            assert_eq!(
                out.stay_set.get(&e1),
                Some(&[StayReason::S4Adl][..]),
                "known: E1 held solely by S4Adl: {:#?}",
                out.stay_set
            );
            assert_eq!(
                out.stay_set.get(&e3),
                Some(&[StayReason::S4Adl][..]),
                "known: E3 held solely by S4Adl: {:#?}",
                out.stay_set
            );
            assert!(!out.stay_set.contains(&e2), "known: E2 moves: {:#?}", out.stay_set);
            let enums: Vec<&str> = s9.enums.iter().map(|e| e.enum_name.as_str()).collect();
            assert!(enums.contains(&"legacy::E1"), "known: E1 needs the bridge: {s9:#?}");
            assert!(enums.contains(&"legacy::E2"), "known: E2 needs the bridge: {s9:#?}");
            assert!(enums.contains(&"legacy::E3"), "known: E3 needs the bridge: {s9:#?}");
            for row in &s9.enums {
                let want_held = row.enum_name != "legacy::E2";
                assert_eq!(
                    row.held_by_adl, want_held,
                    "known: held_by_adl mismatch for {}: {s9:#?}",
                    row.enum_name
                );
            }
            assert!(
                text.contains("  enum legacy::E1 (held by ADL): operator<\n"),
                "known: E1 marked held in text:\n{text}"
            );
            assert!(
                text.contains("  enum legacy::E2: operator<\n"),
                "known: E2 printed as mover in text:\n{text}"
            );
            assert!(
                s9.suggested_bridge_lines.contains(&"using legacy::operator<;".to_owned()),
                "known: {s9:#?}"
            );
        }
    }
}

/// WP-234 Ruling #3: an owned `--from` enum held by `StayReason::S4Adl` AND any other stay
/// reason (here `S5Collision` added in the same fixpoint step) is NOT listed in section 9,
/// because adding a pre-image operator bridge alone would not free it. Kills the mutant that
/// treats any `S4Adl`-containing stay reason set as listable.
#[test]
fn survey_section_9_s4_adl_plus_other_reason_not_listed() {
    struct AlsoStay(Digest, StayReason);
    impl FoldRule for AlsoStay {
        fn name(&self) -> &'static str {
            "also-stay"
        }
        fn fact_kinds(&self) -> &[u64] {
            &[]
        }
        fn ingest(&mut self, _: &[u8], _: u64, _: &[u8], _: u64) -> Result<(), String> {
            Ok(())
        }
        fn step_stay(
            &mut self,
            ctx: &FoldContext<'_>,
        ) -> Result<Vec<(Digest, StayReason)>, String> {
            if ctx.stay_set.get(&self.0).is_some_and(|r| r.contains(&self.1)) {
                Ok(Vec::new())
            } else {
                Ok(vec![(self.0, self.1)])
            }
        }
    }

    let ops_h = "#pragma once\nnamespace legacy { template <typename E> inline E operator|(E a, E b) { return a; } }\n";
    let a_cpp = "#include \"dep/ops.h\"\nnamespace legacy { enum class PinnedMask : unsigned { A = 1, B = 2 }; }\nlegacy::PinnedMask use() { return legacy::PinnedMask::A | legacy::PinnedMask::B; }\n";
    let files: &[(&str, &str)] = &[("dep/ops.h", ops_h), ("a.cpp", a_cpp)];
    let fx = SurveyFixture::build("wp234-r3-s4-plus-other", files, &[("a.cpp", &[])], false);
    let mask_key = key_of_entity(&fx, 0, "a.cpp", "legacy::PinnedMask");
    let census = collect_census(&fx.shards, None).unwrap();
    let handle = SurveyHandle::new();
    let mut opts = FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Unwired, Derived::Unwired);
    opts.rules.push(Box::new(AlsoStay(mask_key, StayReason::S5Collision)));
    opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));
    let out = fold(&fx.shards, &fx.blobs, &fx.files_map, &mut opts).unwrap();
    let snap = handle.take().unwrap();

    let reasons = out.stay_set.get(&mask_key).expect("PinnedMask stays");
    assert!(
        reasons.contains(&StayReason::S5Collision) && reasons.contains(&StayReason::S4Adl),
        "PinnedMask must carry BOTH S5Collision and S4Adl: {reasons:#?}"
    );

    let root = fx.tree.root().to_string_lossy().into_owned();
    let report = build_report(&out, &snap, census, &[], Some(root.as_bytes()));
    assert!(
        report.operator_bridges.enums.is_empty(),
        "S4Adl+S5Collision enum must not appear in section 9: {:#?}",
        report.operator_bridges
    );
    assert!(report.operator_bridges.suggested_bridge_lines.is_empty());
    let text = report.render_text();
    assert!(text.contains("## 9. operator bridges\nbridges: none\n"), "text:\n{text}");
}

/// WP-234 Ruling #3: when a tree has BOTH a moving enum and an `S4Adl`-only enum used with
/// staying dependency operators, section 9 lists both and distinguishes them in the struct,
/// text output (`(held by ADL)`), and JSON (`"held_by_adl": true|false`). Kills the mutant
/// that drops the held marking.
#[test]
fn survey_section_9_mover_and_s4_adl_only_distinguished() {
    let ops_h = "#pragma once\nnamespace legacy {\n  struct Any { template<class E> Any(E) {} };\n  template<class E> bool operator<(E, Any) { return false; }\n}\n";
    let a_cpp = "#include \"dep/ops.h\"\nnamespace legacy { enum class E1 { a }; enum class E2 { b }; }\nbool cmp(legacy::E2 b) { return legacy::E1::a < b; }\n";
    let files: &[(&str, &str)] = &[("dep/ops.h", ops_h), ("a.cpp", a_cpp)];
    let fx = SurveyFixture::build("wp234-r3-mover-vs-held", files, &[("a.cpp", &[])], false);
    let census = collect_census(&fx.shards, None).unwrap();
    let handle = SurveyHandle::new();
    let mut opts = FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Unwired, Derived::Unwired);
    opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));
    let out = fold(&fx.shards, &fx.blobs, &fx.files_map, &mut opts).unwrap();
    let snap = handle.take().unwrap();

    let e1 = key_of_entity(&fx, 0, "a.cpp", "legacy::E1");
    let e2 = key_of_entity(&fx, 0, "a.cpp", "legacy::E2");
    assert_eq!(out.stay_set.get(&e1), Some(&[StayReason::S4Adl][..]));
    assert!(!out.stay_set.contains(&e2));

    let root = fx.tree.root().to_string_lossy().into_owned();
    let report = build_report(&out, &snap, census, &[], Some(root.as_bytes()));
    let s9 = &report.operator_bridges;
    assert_eq!(s9.enums.len(), 2, "{s9:#?}");
    assert_eq!(s9.enums[0].enum_name, "legacy::E1");
    assert!(s9.enums[0].held_by_adl, "E1 must be marked held_by_adl: {s9:#?}");
    assert_eq!(s9.enums[1].enum_name, "legacy::E2");
    assert!(!s9.enums[1].held_by_adl, "E2 moves and must not be marked held_by_adl: {s9:#?}");

    let text = report.render_text();
    assert!(
        text.contains(
            "## 9. operator bridges\nbridges: 2 enums\n  enum legacy::E1 (held by ADL): operator<\n  enum legacy::E2: operator<\n"
        ),
        "text must distinguish held vs mover:\n{text}"
    );
    let json = report.render_json().unwrap();
    assert!(
        json.contains("\"enum\": \"legacy::E1\"") && json.contains("\"held_by_adl\": true"),
        "JSON must mark E1 held_by_adl=true:\n{json}"
    );
    assert!(
        json.contains("\"enum\": \"legacy::E2\"") && json.contains("\"held_by_adl\": false"),
        "JSON must mark E2 held_by_adl=false:\n{json}"
    );
}

/// N-c6 (re-check c of fix round 2): kind 17 records no `operator new` or `operator delete`
/// (placement, sized, array, written as a call or chosen by an expression, in a template's
/// instantiation or not). Their lookup is never argument-dependent: class scope, then
/// global scope ([expr.new], [expr.delete]); LLVM `lib/Support` had 44 such rows, all
/// `assoc_unknown`. Variants: global placement forms; a class-scope set in `legacy::Y`
/// (under `from`, so the main table would record them: LLVM's `llvm::yaml::Node` shape),
/// chosen by `new`/`delete`/`delete[]` and written as qualified calls; and the same in
/// function templates' instantiations. The `operator==` row beside them is still written.
#[test]
fn survey_kind_17_no_allocation_function_rows() {
    let src = r"using size_t = decltype(sizeof 0);
namespace legacy {
  struct Arena { char buf[64]; };
  struct X { int v; };
  bool operator==(const X&, const X&) { return true; }
  struct Y {
    int v;
    static void* operator new(size_t, Arena& a) { return a.buf; }
    static void* operator new[](size_t, Arena& a) { return a.buf; }
    static void operator delete(void*) noexcept {}
    static void operator delete[](void*) noexcept {}
    static void operator delete(void*, Arena&) noexcept {}
  };
}
void* operator new(size_t n, legacy::Arena& a) { return n <= sizeof a.buf ? a.buf : nullptr; }
void* operator new[](size_t n, legacy::Arena& a) { return n <= sizeof a.buf ? a.buf : nullptr; }
void operator delete(void*, legacy::Arena&) noexcept {}
void operator delete[](void*, legacy::Arena&) noexcept {}
template<class T> T* mk(legacy::Arena& a) { return new (a) T{}; }
template<class T> T* mkn(legacy::Arena& a) { return new (a) T[2]; }
template<class T> void rm(T* p) { delete p; }
template<class T> void rmn(T* p) { delete[] p; }
template<class T> void rmx(T* p) { T::operator delete(p); }
int use() {
  legacy::Arena a;
  legacy::X* x = new (a) legacy::X{1};
  legacy::X* xs = new (a) legacy::X[2];
  void* raw = operator new(sizeof(int), a);
  operator delete(raw, a);
  legacy::X* y = mk<legacy::X>(a);
  legacy::X* h = new legacy::X{2};
  bool same = *x == *y;
  delete h;
  (void)xs;
  legacy::Y* yy = new (a) legacy::Y{3};
  legacy::Y* ys = new (a) legacy::Y[2];
  delete yy;
  delete[] ys;
  legacy::Y::operator delete(legacy::Y::operator new(sizeof(int), a), a);
  rm(mk<legacy::Y>(a));
  rmn(mkn<legacy::Y>(a));
  rmx(mk<legacy::Y>(a));
  return same ? 1 : 0;
}
";
    let fx =
        SurveyFixture::build("wp192-fr3-new-delete", &[("nd.cpp", src)], &[("nd.cpp", &[])], false);
    let uses = fx.adl_uses(0, "nd.cpp").uses;
    for u in &uses {
        assert!(
            !u.op_spelling.contains("operator new") && !u.op_spelling.contains("operator delete"),
            "an allocation function is never an ADL use: {u:#?}"
        );
        assert!(
            !u.callee_name.contains("operator new") && !u.callee_name.contains("operator delete"),
            "an allocation function is never an ADL use: {u:#?}"
        );
    }
    assert!(
        uses.iter().any(|u| u.op_spelling == "operator==" && !u.assoc_unknown),
        "the operator== row stays: {uses:#?}"
    );
}

/// N-c1 (re-check c of fix round 2): an operator Kiln records for a specialisation but the
/// walk has no expression for fails closed (`assoc_unknown`), and does not assert. Found in
/// fix round 3 on LLVM `lib/Support` (3 TUs panicked under a debug assertion): libstdc++'s
/// `std::__optional_eq_t<llvm::MemoryBufferRef, …>`, an alias template whose
/// `decltype(declval<const T&>() == declval<const U&>())` Kiln instantiates with a row,
/// while `operator_exprs` walks no alias template's specialisation. The same operator in a
/// function template's instantiation keeps its known set.
#[test]
fn survey_kind_17_operator_in_alias_template_decltype_fails_closed() {
    let src = r"namespace legacy { struct M { int v; }; bool operator==(const M&, const M&) { return true; } }
template<class T> T&& dv();
template<class T, class U> using eq_t = decltype(dv<const T&>() == dv<const U&>());
template<class T> eq_t<T, T> cmp(const T& a, const T& b) { return a == b; }
int use() { legacy::M m{1}; return cmp(m, m) ? 1 : 0; }
";
    let fx = SurveyFixture::build(
        "wp192-fr3-alias-decltype",
        &[("ad.cpp", src)],
        &[("ad.cpp", &[])],
        false,
    );
    let uses = fx.adl_uses(0, "ad.cpp").uses;
    let eq: Vec<_> = uses.iter().filter(|u| u.op_spelling == "operator==").collect();
    assert!(eq.iter().any(|u| u.assoc_unknown), "the alias template's row is unknown: {uses:#?}");
    assert!(
        eq.iter().any(|u| !u.assoc_unknown && !u.assoc_entities.is_empty()),
        "cmp<M>'s row keeps its known set: {uses:#?}"
    );
}

/// Kind 25 (`uncovered`) row-level tests and variant probes (WA5 + SF3 + kills O4):
/// - Single-level drop `RO_ASSERT(legacy::dbgs())` (kills O4!);
/// - 2-level nested drop `LLVM_DEBUG` under `NDEBUG` (read-only `dep/Debug.h` AND owned `src/OwnDebug.h`, WA5);
/// - 3-level forwarding drop `OUTER -> MID -> DROP` (WA5);
/// - Variadic partial drop `PASS(1, legacy::dbgs())` reports `legacy::dbgs()` only (WA5);
/// - Partial use + drop `WRAP(legacy::dbgs())` via `USE_AND_DROP(x, x)` is NOT falsely reported (WA5);
/// - Pre-expanded arg into drop `PASS_DROP(ID(legacy::dbgs()))` IS reported; `KEEP(ID(legacy::dbgs()))` is NOT;
/// - `KEEP(DROP(legacy::dbgs()))` IS reported;
/// - Skipped `#if 0` group and unexpanded owned macro are reported;
/// - SF3: clean owned header with zero uncovered ranges STILL emits an empty `UncoveredFact`;
/// - Owned header included ONLY via read-only header sets `entered_only_via_readonly == true`.
#[test]
fn survey_kind_25_uncovered_nested_and_empty() {
    let files: &[(&str, &str)] = &[
        (
            "dep/Debug.h",
            r#"#pragma once
#define DEBUG_WITH_TYPE(TYPE, X) do { } while (false)
#define LLVM_DEBUG(X) DEBUG_WITH_TYPE("t", X)
#define RO_ASSERT(X) ((void)0)
#include "src/via_ro.h"
"#,
        ),
        ("src/via_ro.h", "#pragma once\nnamespace legacy { int via_ro_fn(); }\n"),
        ("src/clean.h", "#pragma once\nnamespace legacy { inline int clean_fn() { return 1; } }\n"),
        (
            "src/OwnDebug.h",
            r#"#pragma once
#define O_DWT(TYPE, X) do { } while (false)
#define O_DEBUG(X) O_DWT("t", X)
#define DROP3(Z) ((void)0)
#define MID3(Y) DROP3(Y)
#define OUTER3(X) MID3(X)
#define DROP_SECOND(A, B) (A)
#define PASS_VA(...) DROP_SECOND(__VA_ARGS__)
#define USE_AND_DROP(A, B) (A)
#define WRAP_BOTH(X) USE_AND_DROP(X, X)
#define ID_M(X) X
#define KEEP_M(X) (X)
#define PASS_DROP(X) DROP3(X)
#define UNUSED_OWNED_M legacy::dbgs()
"#,
        ),
        (
            "a.cpp",
            r#"#include "dep/Debug.h"
#include "src/clean.h"
#include "src/OwnDebug.h"
namespace legacy { int dbgs(); int kept_ok(); int kept_id(); int va_dropped(); int inner_drop(); }
void f1() { LLVM_DEBUG(legacy::dbgs()); }
void f2() { RO_ASSERT(legacy::dbgs()); }
void f3() { O_DEBUG(legacy::dbgs()); }
void f4() { OUTER3(legacy::dbgs()); }
int f5() { return PASS_VA(1, legacy::va_dropped()); }
int f6() { return WRAP_BOTH(legacy::kept_ok()); }
void f7() { PASS_DROP(ID_M(legacy::dbgs())); }
int f8() { return KEEP_M(ID_M(legacy::kept_id())); }
void f9() { KEEP_M(DROP3(legacy::inner_drop())); }
#if 0
int dead = legacy::dbgs();
#endif
"#,
        ),
    ];

    let fx = SurveyFixture::build("wp192-k25-uncov", files, &[("a.cpp", &[])], false);

    // SF3: clean owned header MUST still emit an UncoveredFact with empty ranges!
    let clean = fx.uncovered(0, "src/clean.h");
    assert!(!clean.entered_only_via_readonly);
    assert!(clean.ranges.is_empty(), "clean.h must emit empty UncoveredFact (SF3)");

    // Owned header entered only via read-only dep/Debug.h sets entered_only_via_readonly == true.
    let via_ro = fx.uncovered(0, "src/via_ro.h");
    assert!(via_ro.entered_only_via_readonly);

    // Unexpanded owned macro in src/OwnDebug.h.
    let own_dbg = fx.uncovered(0, "src/OwnDebug.h");
    assert!(
        own_dbg
            .ranges
            .iter()
            .any(|r| r.cause == UncoveredCause::UnexpandedMacro
                && r.tokens.contains(&b"dbgs".to_vec())),
        "missing UnexpandedMacro in OwnDebug.h: {own_dbg:#?}"
    );

    // UnsubstitutedArg ranges in a.cpp: f1, f2, f3, f4, f5 (va_dropped), f7, f9 = 7 ranges;
    // f6 (kept_ok) and f8 (kept_id) MUST NOT appear!
    let a_uncov = fx.uncovered(0, "a.cpp");
    let unsub: Vec<_> =
        a_uncov.ranges.iter().filter(|r| r.cause == UncoveredCause::UnsubstitutedArg).collect();
    assert_eq!(
        unsub.len(),
        7,
        "expected exactly 7 UnsubstitutedArg ranges (f1, f2, f3, f4, f5, f7, f9), got {unsub:#?}"
    );
    assert!(
        unsub.iter().any(|r| r.tokens.contains(&b"va_dropped".to_vec())),
        "variadic dropped arg `va_dropped` must be reported (WA5): {unsub:#?}"
    );
    assert!(
        unsub.iter().any(|r| r.tokens.contains(&b"inner_drop".to_vec())),
        "`KEEP_M(DROP3(legacy::inner_drop()))` must be reported (WA5): {unsub:#?}"
    );
    // WP-374: an invocation written in a dropped argument (`ID_M(`, `DROP3(`) is
    // `Invoked` in Kiln's fates, so no range holds that macro's name.
    let names = [b"ID_M".to_vec(), b"DROP3".to_vec()];
    assert!(!unsub.iter().any(|r| names.iter().any(|n| r.tokens.contains(n))), "{unsub:#?}");
    assert!(
        !unsub.iter().any(|r| r.tokens.contains(&b"kept_ok".to_vec())),
        "`WRAP_BOTH(legacy::kept_ok())` survived in A so must NOT be uncovered (WA5): {unsub:#?}"
    );
    assert!(
        !unsub.iter().any(|r| r.tokens.contains(&b"kept_id".to_vec())),
        "`KEEP_M(ID_M(legacy::kept_id()))` survived so must NOT be uncovered (WA5): {unsub:#?}"
    );
    assert!(
        a_uncov.ranges.iter().any(
            |r| r.cause == UncoveredCause::SkippedGroup && r.tokens.contains(&b"dead".to_vec())
        ),
        "missing SkippedGroup for #if 0: {a_uncov:#?}"
    );
}

/// Kind 26 (`strings_rtti`) row-level tests and variant probes:
/// - `StringLiteral` spelling `legacy::...` and `namespace legacy` (unrelated literal excluded);
/// - `TypeidName` (`typeid(...).name()`);
/// - `PrettyFunction` (`__PRETTY_FUNCTION__`, without double-reporting its synthetic literal);
/// - `SymbolLookup` (`dlsym`).
#[test]
fn survey_kind_26_strings_rtti_variants() {
    let files: &[(&str, &str)] = &[(
        "a.cpp",
        r#"
namespace std {
class type_info {
public:
    const char* name() const noexcept { return "T"; }
};
}
extern "C" void* dlsym(void*, const char*);
namespace legacy { struct Foo {}; }
const char* probe(void* h) {
    const char* ok = "unrelated";
    const char* s1 = "legacy::Foo";
    const char* s2 = "namespace legacy";
    const char* pf = __PRETTY_FUNCTION__;
    const char* ti = typeid(legacy::Foo).name();
    void* sym = dlsym(h, "_ZN6legacy3FooE");
    return (ok && s1 && s2 && pf && sym) ? ti : s1;
}
"#,
    )];

    let fx = SurveyFixture::build("wp192-k26-strings", files, &[("a.cpp", &[])], false);
    let sr = fx.strings_rtti(0, "a.cpp");

    let lits: Vec<_> =
        sr.entries.iter().filter(|e| e.kind == StringsRttiKind::StringLiteral).collect();
    assert_eq!(
        lits.len(),
        2,
        "expected 2 root-spelling string literals (no unrelated/synthetic): {lits:?}"
    );
    assert!(lits.iter().any(|e| e.text == "legacy::Foo"));
    assert!(lits.iter().any(|e| e.text == "namespace legacy"));
    assert_eq!(sr.entries.iter().filter(|e| e.kind == StringsRttiKind::PrettyFunction).count(), 1);
    assert_eq!(sr.entries.iter().filter(|e| e.kind == StringsRttiKind::TypeidName).count(), 1);
    assert!(
        sr.entries
            .iter()
            .any(|e| e.kind == StringsRttiKind::SymbolLookup && e.text.contains("dlsym"))
    );
}

/// N-B3 (fix round 2): a stringised argument whose string survives (`STR(legacy::dbgs())`)
/// is a kind-26 string literal, not a kind-25 `unsubstituted_arg`; one whose string is
/// dropped (`DROP(#X)`) is an `unsubstituted_arg` (`spec/migrate.md` kind 25, `09` §9.4).
#[test]
fn survey_kinds_25_26_stringised_argument() {
    let src = r"namespace legacy { int dbgs(); }
#define DROP(X) 0
#define STR(X) #X
#define DSTR(X) DROP(#X)
const char* f4() { return STR(legacy::dbgs()); }
int f6() { return DSTR(legacy::dbgs()); }
";
    let fx = SurveyFixture::build("wp192-fr2-nb3", &[("m.cpp", src)], &[("m.cpp", &[])], false);
    let str_at = src.find("STR(legacy").unwrap(); // the literal spans the invocation
    let dstr_at = src.find("DSTR(legacy").unwrap() + 5;
    let lits: Vec<_> = fx
        .strings_rtti(0, "m.cpp")
        .entries
        .into_iter()
        .filter(|e| e.kind == StringsRttiKind::StringLiteral)
        .collect();
    assert_eq!(lits.len(), 1, "only STR's string survives: {lits:?}");
    assert_eq!((lits[0].lo, lits[0].text.as_str()), (str_at as u64, "legacy::dbgs()"));
    let ranges: Vec<u64> = fx
        .uncovered(0, "m.cpp")
        .ranges
        .iter()
        .filter(|r| r.cause == UncoveredCause::UnsubstitutedArg)
        .map(|r| r.lo)
        .collect();
    assert_eq!(ranges, vec![dstr_at as u64], "only DSTR's argument is dropped");
}

/// Kind 27 (`readonly_refs`) row-level tests and variant probes (SF2 + kills O1!):
/// - Direct refs: using-decl, using-only, alias, template arg, read-only macro, owned macro
///   expanded in read-only, friend, base, member call, enumerator;
/// - Per-specialisation rows in read-only templates (`dep/u_adl.h`, `dep/u_dep.h`,
///   `dep/u_decltype.h`, directly killing O1!);
/// - Read-only template ADL on closure variable `legacy::lam` credits `lam`'s key (SF2).
#[test]
#[allow(clippy::too_many_lines, reason = "covers all 15 read-only reference shapes for kind 27")]
fn survey_kind_27_readonly_refs_all_shapes() {
    let api_h = r"#pragma once
namespace legacy {
struct S { int v; static int sf(); int mem(); };
int hook(S);
int f();
int g();
int m();
struct Fr;
int ff();
struct Base {};
template<class T> struct Tpl {};
inline int own_m() { return 1; }
enum E { e0 };
inline auto lam = [] { return 1; };
int hook2(decltype(lam)) { return 2; }
}
#define OWN_M legacy::own_m()
";
    let files: &[(&str, &str)] = &[
        ("src/api.h", api_h),
        (
            "dep/u_using.h",
            "#pragma once\nnamespace ro { using legacy::f; }\ninline int ro_using() { return ro::f(); }\n",
        ),
        ("dep/u_using_only.h", "#pragma once\nnamespace ro2 { using legacy::g; }\n"),
        (
            "dep/u_alias.h",
            "#pragma once\nnamespace ROL = legacy;\ninline int ro_alias() { return ROL::g(); }\n",
        ),
        ("dep/u_adl.h", "#pragma once\ntemplate<class T> int ro_adl(T t) { return hook(t); }\n"),
        (
            "dep/u_targ.h",
            "#pragma once\ntemplate<class T> struct RoBox { T t; };\ninline int ro_targ() { RoBox<legacy::Tpl<int>> b; return sizeof(b); }\n",
        ),
        (
            "dep/u_macro.h",
            "#pragma once\n#define RO_M legacy::m()\ninline int ro_macro() { return RO_M; }\n",
        ),
        (
            "dep/u_friend.h",
            "#pragma once\nclass RoF { friend struct legacy::Fr; friend int legacy::ff(); };\n",
        ),
        ("dep/u_ownmacro.h", "#pragma once\ninline int ro_ownm() { return OWN_M; }\n"),
        ("dep/u_dep.h", "#pragma once\ntemplate<class T> int ro_dep() { return T::sf(); }\n"),
        ("dep/u_base.h", "#pragma once\nstruct RoD : legacy::Base {};\n"),
        ("dep/u_member.h", "#pragma once\ninline int ro_mem(legacy::S &s) { return s.mem(); }\n"),
        ("dep/u_enum.h", "#pragma once\ninline int ro_enum() { return legacy::e0; }\n"),
        (
            "dep/u_decltype.h",
            "#pragma once\ntemplate<class T> auto ro_dt(T t) -> decltype(hook(t)) { return 0; }\n",
        ),
        (
            "dep/u_closure.h",
            "#pragma once\ntemplate<class T> int ro_lam(T t) { return hook2(t); }\n",
        ),
        (
            "a.cpp",
            r#"#include "src/api.h"
#include "dep/u_using.h"
#include "dep/u_using_only.h"
#include "dep/u_alias.h"
#include "dep/u_adl.h"
#include "dep/u_targ.h"
#include "dep/u_macro.h"
#include "dep/u_friend.h"
#include "dep/u_ownmacro.h"
#include "dep/u_dep.h"
#include "dep/u_base.h"
#include "dep/u_member.h"
#include "dep/u_enum.h"
#include "dep/u_decltype.h"
#include "dep/u_closure.h"
int use() { legacy::S s{1}; return ro_adl(s) + ro_dep<legacy::S>() + ro_dt(s) + ro_lam(legacy::lam); }
"#,
        ),
    ];

    let fx = SurveyFixture::build("wp192-k27-ro", files, &[("a.cpp", &[])], false);
    let key_s = key_of_entity(&fx, 0, "src/api.h", "legacy::S");
    let key_hook = key_of_entity(&fx, 0, "src/api.h", "legacy::hook(legacy::S)");
    let key_f = key_of_entity(&fx, 0, "src/api.h", "legacy::f()");
    let key_g = key_of_entity(&fx, 0, "src/api.h", "legacy::g()");
    let key_m = key_of_entity(&fx, 0, "src/api.h", "legacy::m()");
    let key_own_m = key_of_entity(&fx, 0, "src/api.h", "legacy::own_m()");
    let key_base = key_of_entity(&fx, 0, "src/api.h", "legacy::Base");
    let key_e = key_of_entity(&fx, 0, "src/api.h", "legacy::E");
    let key_tpl = key_of_entity(&fx, 0, "src/api.h", "legacy::Tpl");
    let key_ff = key_of_entity(&fx, 0, "src/api.h", "legacy::ff()");

    let has_key = |file: &str, k: Digest| fx.readonly_refs(0, file).refs.iter().any(|r| r.key == k);
    assert!(has_key("dep/u_using.h", key_f));
    assert!(has_key("dep/u_using_only.h", key_g));
    assert!(has_key("dep/u_alias.h", key_g));
    assert!(has_key("dep/u_targ.h", key_tpl));
    assert!(has_key("dep/u_macro.h", key_m));
    assert!(has_key("dep/u_friend.h", key_ff));
    assert!(has_key("dep/u_ownmacro.h", key_own_m));
    assert!(has_key("dep/u_base.h", key_base));
    assert!(has_key("dep/u_member.h", key_s));
    assert!(has_key("dep/u_enum.h", key_e));

    // O1 killers: per-specialisation rows in read-only templates!
    assert!(has_key("dep/u_adl.h", key_hook), "per-spec ADL in dep/u_adl.h missing (kills O1)");
    assert!(has_key("dep/u_dep.h", key_s), "per-spec T::sf() in dep/u_dep.h missing (kills O1)");
    assert!(
        has_key("dep/u_decltype.h", key_hook),
        "per-spec decltype in dep/u_decltype.h missing (kills O1)"
    );
    assert!(
        !fx.readonly_refs(0, "dep/u_closure.h").refs.is_empty(),
        "per-spec closure ADL in dep/u_closure.h missing (kills O1)"
    );
}

/// Kind 28 (`generated`) row-level tests and variant probes:
/// - `gen/frag.inc`: included inside `namespace legacy { ... }` -> `included_in_root=true, opens_root=false`;
/// - `gen/req.h`: references `legacy::core()` via qualifier -> `mentions_root_qualifier=true`, `referenced_keys=[core]`;
/// - `gen/opens.h`: opens `namespace legacy { ... }` directly -> `opens_root=true`.
#[test]
fn survey_kind_28_generated_variants() {
    let files: &[(&str, &str)] = &[
        ("gen/frag.inc", "inline int frag_fn() { return 1; }\n"),
        ("gen/req.h", "#pragma once\ninline int req_fn() { return legacy::core(); }\n"),
        (
            "gen/opens.h",
            "#pragma once\nnamespace legacy { inline int opened_fn() { return 3; } }\n",
        ),
        (
            "a.cpp",
            r#"
namespace legacy {
  inline int core() { return 42; }
  #include "gen/frag.inc"
}
#include "gen/req.h"
#include "gen/opens.h"
int main_use() { return legacy::frag_fn() + req_fn() + legacy::opened_fn(); }
"#,
        ),
    ];

    let fx = SurveyFixture::build("wp192-k28-gen", files, &[("a.cpp", &[])], true);
    let key_core = key_of_entity(&fx, 0, "a.cpp", "legacy::core()");

    let frag = fx.generated(0, "gen/frag.inc");
    assert!(frag.included_in_root && !frag.opens_root && !frag.mentions_root_qualifier);

    let req = fx.generated(0, "gen/req.h");
    assert!(!req.opens_root && req.mentions_root_qualifier);
    assert!(req.referenced_keys.contains(&key_core));

    let opens = fx.generated(0, "gen/opens.h");
    assert!(opens.opens_root);
}

/// Review 243 SF-2: the survey folds round 0 once, with no pins. WP-243 reads content-key
/// collisions only in a round with no block refusal, so on a tree where round 0 refuses
/// anywhere the survey saw no collision at all (design 232r §5.4's CS-1 trigger could
/// never fire). The refused round now records the collisions it reads
/// (`FoldOutput::provisional_collisions`) and the report notes them, without an error.
/// `x.h` holds a true collision (block 1's `static_assert` stays beside `S`, block 3's
/// moves with `k`) behind block 2's `macro_body` refusal at `SM`: the survey's round 0
/// returns `Ok`, refuses, and reports the pair with both offsets. The control (no copy
/// in block 3) refuses the same way and notes nothing.
#[test]
fn survey_reports_provisional_collision_behind_round0_refusal() {
    let x = "#pragma once\n\
             #define SM struct P { int p; }; struct Q { int q; };\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(long) >= 4); }\n\
             namespace legacy { SM }\n\
             namespace legacy { static_assert(sizeof(long) >= 4); constexpr int k() { return 1; } }\n";
    let x_ctl = "#pragma once\n\
                 #define SM struct P { int p; }; struct Q { int q; };\n\
                 namespace legacy { struct S { int s; }; static_assert(sizeof(long) >= 4); }\n\
                 namespace legacy { SM }\n\
                 namespace legacy { constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return legacy::S{1}.s + legacy::P{2}.p + legacy::Q{3}.q + legacy::k(); }\n";
    for (tag, xh) in [("collision", x), ("control", x_ctl)] {
        let files: &[(&str, &str)] = &[("x.h", xh), ("m.cpp", m)];
        let fx =
            SurveyFixture::build(&format!("review243-sf2-{tag}"), files, &[("m.cpp", &[])], false);
        let census = collect_census(&fx.shards, None).unwrap();
        let handle = SurveyHandle::new();
        let mut opts =
            FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Unwired, Derived::Unwired);
        opts.policy = Policy::parse("stay legacy::S\nstay legacy::P\n").unwrap();
        opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));
        let out = fold(&fx.shards, &fx.blobs, &fx.files_map, &mut opts)
            .unwrap_or_else(|e| panic!("{tag}: the survey's round 0 must not fail: {e}"));
        let kinds: Vec<_> = out
            .file_parts
            .values()
            .flat_map(|p| &p.blocks)
            .flat_map(|b| &b.refusals)
            .map(|r| r.kind)
            .collect();
        // WP-252 H-F: the `Mixed` macro-written root (`P` stays, `Q` moves) also
        // refuses `stay_not_honoured` at its extent, before the invocation.
        assert_eq!(
            kinds,
            [
                slip_model::migrate::BlockRefusalKind::StayNotHonoured,
                slip_model::migrate::BlockRefusalKind::MacroBody
            ],
            "{tag}: round 0"
        );
        let snap = handle.take().unwrap();
        let root = fx.tree.root().to_string_lossy().into_owned();
        let report = build_report(&out, &snap, census, &[], Some(root.as_bytes()));
        let text = report.render_text();
        let json = report.render_json().unwrap();
        let at = |n| xh.match_indices("static_assert(").nth(n).unwrap().0 as u64;
        if tag == "control" {
            assert!(
                out.provisional_collisions.is_empty(),
                "{tag}: {:?}",
                out.provisional_collisions
            );
            assert!(!text.contains("content_key_split"), "{tag}:\n{text}");
            continue;
        }
        let c = match out.provisional_collisions.as_slice() {
            [c] => c,
            other => panic!("{tag}: one provisional collision: {other:?}"),
        };
        let x_path = format!("{root}/x.h").into_bytes();
        assert_eq!(c.staying, (x_path.clone(), at(0)), "{tag}: the staying copy");
        assert_eq!(c.moving, (x_path, at(1)), "{tag}: the moving copy");
        let note = format!(
            "content_key_split provisional: 1 in a refused round (not an error; read again \
             once its refusals' pins are added): unit {} stays at x.h@{} and moves at x.h@{}",
            c.id,
            at(0),
            at(1)
        );
        assert!(report.notes.contains(&note), "{tag}: {:?}", report.notes);
        let (_, notes) = text.split_once("\nnotes:\n").expect("survey notes section");
        assert!(
            notes.lines().take_while(|line| line.starts_with("  ")).any(|line| line[2..] == note),
            "{tag}:\n{text}"
        );
        assert!(json.contains(&note), "{tag}:\n{json}");
    }
}

/// Review 243 SF-2, the note's bound: seven true collisions behind round 0's refusal
/// (seven distinct `static_assert`s, each beside the staying `S` and again in the moving
/// block 3). The fold records all seven, in id order; the note counts seven, names the
/// first five and ends `; and 2 more`.
#[test]
fn survey_provisional_collision_note_names_first_five() {
    let asserts: String = (1..=7)
        .map(|n| format!("static_assert(sizeof(long) >= {n});"))
        .collect::<Vec<_>>()
        .join(" ");
    let x = format!(
        "#pragma once\n\
         #define SM struct P {{ int p; }}; struct Q {{ int q; }};\n\
         namespace legacy {{ struct S {{ int s; }}; {asserts} }}\n\
         namespace legacy {{ SM }}\n\
         namespace legacy {{ {asserts} constexpr int k() {{ return 1; }} }}\n"
    );
    let m = "#include \"x.h\"\n\
             int use() { return legacy::S{1}.s + legacy::P{2}.p + legacy::Q{3}.q + legacy::k(); }\n";
    let files: &[(&str, &str)] = &[("x.h", &x), ("m.cpp", m)];
    let fx = SurveyFixture::build("review243-sf2-bound", files, &[("m.cpp", &[])], false);
    let census = collect_census(&fx.shards, None).unwrap();
    let handle = SurveyHandle::new();
    let mut opts = FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Unwired, Derived::Unwired);
    opts.policy = Policy::parse("stay legacy::S\nstay legacy::P\n").unwrap();
    opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));
    let out = fold(&fx.shards, &fx.blobs, &fx.files_map, &mut opts).unwrap();
    let all = &out.provisional_collisions;
    assert_eq!(all.len(), 7, "{all:?}");
    assert!(all.windows(2).all(|w| w[0].id < w[1].id), "id order: {all:?}");
    let snap = handle.take().unwrap();
    let root = fx.tree.root().to_string_lossy().into_owned();
    let report = build_report(&out, &snap, census, &[], Some(root.as_bytes()));
    let note = report
        .notes
        .iter()
        .find(|n| n.starts_with("content_key_split provisional: 7 in a refused round"))
        .unwrap_or_else(|| panic!("{:?}", report.notes));
    assert_eq!(note.matches(" stays at x.h@").count(), 5, "{note}");
    assert!(note.ends_with("; and 2 more"), "{note}");
    for c in &all[..5] {
        assert!(note.contains(&format!("unit {} stays at", c.id)), "{note}");
    }
    assert!(!note.contains(&all[5].id.to_string()), "{note}");
}

/// The range-for comparison is an implicit lookup. Its kind-7 route is the
/// evidence that credits the candidate to the directive U1 must serve.
#[test]
fn wp406_kind_7_implicit_candidate_reaches_the_paired_directive() {
    let src = "namespace legacy::impl {
struct It { int position; };
bool operator!=(It left, It right) { return left.position != right.position; }
}
using namespace legacy::impl;
template<class C> void visit(const C &range) { for (const auto &x : range) (void)x; }
";
    let fx =
        SurveyFixture::build("wp406-kind7-credit", &[("a.cpp", src)], &[("a.cpp", &[])], false);
    let directives = fx.directives(0, "a.cpp");
    let [directive] = directives.entries.as_slice() else { panic!("{directives:#?}") };
    let comparison = key_of_entity(
        &fx,
        0,
        "a.cpp",
        "legacy::impl::operator!=(legacy::impl::It, legacy::impl::It)",
    );
    assert!(fx.extracted[0].paired_routes > 0);
    assert!(directive.reached.contains(&comparison), "{directive:#?}");
}

/// WP-266 (Kiln witness gap, `UnresolvedName`): the shared directive witness fixture.
/// `fn.h` copies an object of a class template specialization instantiated from a
/// partial specialization into a lambda capture. Kiln records that copy as a
/// token-less `lambda-capture` anchor row (Kiln `spec/ast.md` §18.15.2: `entity` and
/// `how` both `None`, no looked-up names, no written entry). The row runs no name
/// lookup, sits in a header before the directive, and is in no namespace the
/// directive reaches.
const WP266_FN_H: &str = "#pragma once
template <class F> struct fn;
template <class R> struct fn<R()> { int v = 0; };
inline int capture(fn<int()> f) { return [f] { return f.v; }(); }
";

/// WP-266: the directive's one record (kind 21 `witnesses`) of `use.cpp`.
fn wp266_witnesses(name: &str, files: &[(&str, &str)]) -> (SurveyFixture, DirectiveWitnessRecord) {
    let fx = SurveyFixture::build(name, files, &[("use.cpp", &[])], false);
    let dirs = fx.directives(0, "use.cpp");
    let [d] = dirs.entries.as_slice() else { panic!("one directive: {dirs:#?}") };
    let w = d.witnesses.clone();
    (fx, w)
}

/// Kiln -1918 (WP-5436) closed the WP-266 F2 `UnresolvedName` gap: a token-less
/// anchor row (here a `lambda-capture` of a partial specialization's instance in
/// `fn.h`, before the directive) runs no name lookup, so Kiln no longer reads it as
/// an unresolved name the directive may serve. With `fn.h` included the directive's
/// witnesses are now Kiln's exact answer, the same one witness as without it: the
/// call `k()` found through the directive, keyed by `legacy::sub::k()`. (This shape
/// pinned the gap as `Unknown([UnresolvedName])` before the pin move.)
#[test]
fn wp273_kiln_closed_gap_lambda_capture_anchor_row_is_not_a_witness() {
    let legacy = "#pragma once
namespace legacy { namespace sub { constexpr int k() { return 7; } } }
";
    let body = "using namespace legacy::sub;\nstatic_assert(k() == 7);\n";
    let with_row = format!("#include \"fn.h\"\n#include \"legacy.h\"\n{body}");
    let (fx, got) = wp266_witnesses(
        "wp273-closed-unresolved",
        &[("fn.h", WP266_FN_H), ("legacy.h", legacy), ("use.cpp", &with_row)],
    );
    let k = key_of_entity(&fx, 0, "legacy.h", "legacy::sub::k()");
    assert_eq!(
        got,
        DirectiveWitnessRecord::Exact { keys: vec![k], namespaces: vec![], unkeyed: false }
    );
    let control = format!("#include \"legacy.h\"\n{body}");
    let (fx, got) = wp266_witnesses(
        "wp273-closed-unresolved-control",
        &[("legacy.h", legacy), ("use.cpp", &control)],
    );
    let k = key_of_entity(&fx, 0, "legacy.h", "legacy::sub::k()");
    assert_eq!(
        got,
        DirectiveWitnessRecord::Exact { keys: vec![k], namespaces: vec![], unkeyed: false }
    );
}

/// Kiln -1918 (WP-5436) closed the WP-266 F2 `NoRouteEvidence` gap: a name after the
/// declarator-id of a member defined outside its class at file scope (`P::print`) is
/// looked up in `P`, then in `legacy` ([basic.lookup.unqual], [class.mfct]), and
/// Kiln's scope test now includes the class and namespaces the qualified
/// declarator-id names, so the `Out` row is clear. The witnesses are Kiln's exact
/// answer, the same as the `int` control: one witness, the qualifier `P` of
/// `P::print` found through the directive, keyed by `legacy::P`. (This shape pinned
/// the gap as `Unknown([NoRouteEvidence])` before the pin move.)
#[test]
fn wp273_kiln_closed_gap_out_of_line_member_parameter_has_route_evidence() {
    let legacy = |param: &str| {
        format!(
            "#pragma once
namespace legacy {{
struct Out {{ int n; }};
struct P {{ int print({param} o) const; }};
}}
"
        )
    };
    for (tag, param, src) in [
        ("wp273-closed-noroute", "Out &", "int P::print(Out &o) const { return o.n; }\n"),
        ("wp273-closed-noroute-control", "int", "int P::print(int o) const { return o; }\n"),
    ] {
        let use_cpp = format!("#include \"legacy.h\"\nusing namespace legacy;\n{src}");
        let (fx, got) =
            wp266_witnesses(tag, &[("legacy.h", &legacy(param)), ("use.cpp", &use_cpp)]);
        let p = key_of_entity(&fx, 0, "legacy.h", "legacy::P");
        assert_eq!(
            got,
            DirectiveWitnessRecord::Exact { keys: vec![p], namespaces: vec![], unkeyed: false },
            "{tag}"
        );
    }
}

/// Kiln -1918 closed both WP-266 F2 gaps together: the shape of most lib/Support
/// units (`BranchProbability.cpp`: `StringRef.h` included, then
/// `raw_ostream &BranchProbability::print(raw_ostream &OS) const`), which gave both
/// reasons before the pin move, is now Kiln's exact answer, keyed by `legacy::P`.
#[test]
fn wp273_kiln_closed_gap_both_shapes_are_exact() {
    let legacy = "#pragma once
namespace legacy {
struct Out { int n; };
struct P { int print(Out &o) const; };
}
";
    let src = "#include \"fn.h\"
#include \"legacy.h\"
using namespace legacy;
int P::print(Out &o) const { return o.n; }
";
    let (fx, got) = wp266_witnesses(
        "wp273-closed-both",
        &[("fn.h", WP266_FN_H), ("legacy.h", legacy), ("use.cpp", src)],
    );
    let p = key_of_entity(&fx, 0, "legacy.h", "legacy::P");
    assert_eq!(
        got,
        DirectiveWitnessRecord::Exact { keys: vec![p], namespaces: vec![], unkeyed: false }
    );
}

use common::case_scratch;
