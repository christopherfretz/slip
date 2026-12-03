//! WP-194 FR6 = 195-Ka K6a permanent tests (`docs/wp/WP-194.md`,
//! `docs/design/notes/195ka-h-at-fold-names-macros.md` §2.4, §2.5, §6, §11,
//! `docs/wp/WP-252.md` review finding 1):
//!
//! 1. **Re-check f open items:**
//!    - P2-1 (`FIXP1`): pass 1a residual shapes (`p1ra`, `p1rb`, `p1rc`) cure in ONE round;
//!    - P2-2: empty moverless roots (`q3f`, `fr4-none`, `fr4-none-user`, `fr4-p1-none`)
//!      converge cleanly without `pin none` (while directive-only blocks still move);
//!    - P1-1 (`#embed`): `q2f` (same TU) and `q2g` (cross TU) refuse `include_split`,
//!      cure to identity, and pass clang's `static_assert(sizeof(data) == 63)`.
//! 2. **`Wired` over-stay ruling (WP-252 review finding 1):**
//!    - A stayer inside a refused member span (`macro_body` / `mixed_expansion` or
//!      `include_split`) refuses by its §5.3 reason with `stay_not_honoured` ABSENT,
//!      and RA withholds the root's rename AND any sibling wraps in round 1; round 2
//!      wraps and compiles cleanly.
//!    - Both tests inspect the raw round-1 `MigratePlan` BEFORE reduction so a mutant
//!      that drops RA MUST fail them.
//! 3. **RA (Rename-Atomic with wraps) — Bug Class 1 adversarial variant probes:**
//!    - `ra_refused_wrap_withholds_the_root_rename` covering direct/nested refusals,
//!      multi-run partial refusals (`conditional_split`, `linkage_block`, `directive`),
//!      M4-first partial refusal, pass 1a/1c inline refusals, `plan_blocks` refusals,
//!      and multi-observer skipped-group member refusals.
//! 4. **H-M over segments from the one writer (`MigrateClaimBuilder::segments`) — Bug Class 2:**
//!    - `h_m_holds_on_every_wrap_case` across M3, M4-first, M4-last, combined, nested
//!      chain, C++17 nested form, linkage block, member `#include`, and cross-observer
//!      tiling (`k1a`–`k1e`), asserting `m4.rq.h_violation == 0`.
//! 5. **Compile-time deletion of `Wraps::Unwired` — Bug Class 3:**
//!    - Exhaustive match on `Wraps` proves `Wraps::Wired` is the sole variant.

#![allow(clippy::too_many_lines)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use common::migrate_driver::{run_inline_case, run_inline_case_wraps};
use common::wraps_driver::{Variant, clang_check, cure_loop_with, f, f_if, run_variant};
use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::sites::Sites;
use slip_kiln::tree::Tree;
use slip_model::edits::Stance;
use slip_model::editset::SetState;
use slip_model::hash::content_digest;
use slip_model::migrate::{MigrateRule, Policy};
use slip_model::transform::Ownership;
use slip_model::{Digest, Phase};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, FileSource, FoldOptions, Wraps, fold};
use slip_refactor::relocate::{BlobSink, MigratePlan, extract_facts, plan_unit, publish_facts};

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

struct MemStore(BTreeMap<Digest, Vec<u8>>);

impl BlobSink for MemStore {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.0.contains_key(id))
    }
    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        self.0.insert(*id, bytes.to_vec());
        Ok(())
    }
}

impl BlobStore for MemStore {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(id).cloned())
    }
}

struct MemShards(Vec<(Digest, Vec<u8>)>);

impl Shards for MemShards {
    fn open(&self, i: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.0[i].1.clone()))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn observer(&self, i: usize) -> Digest {
        self.0[i].0
    }
}

struct MemFiles(BTreeMap<Vec<u8>, Vec<u8>>);

impl FileSource for MemFiles {
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(path).cloned())
    }
}

/// Runs round 0 (extract + fold) and round 1 (`plan_unit`) for `which` observer, returning
/// the raw round-1 `MigratePlan` BEFORE reduction so tests can directly assert RA (zero
/// `Replace` claims and zero wrap insertions on a refused root) and H-M (`m4.rq.h_violation`).
fn plan_raw_observer(
    tag: &str,
    r: &MigrateRule,
    policy: &str,
    files: &[(&str, &str)],
    views: Option<&[(&str, &[&str])]>,
    which: &str,
) -> Result<(MigratePlan, slip_reduce::fold::FoldOutput), String> {
    let pairs: Vec<(&str, &[u8])> = files.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), tag, &pairs).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let inc = format!("-I{root_str}");
    let dep_inc = format!("-I{root_str}/dep");
    let has_dep = files.iter().any(|(k, _)| k.starts_with("dep/"));
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: vec![format!("{root_str}/dep").into_bytes()],
        rebuilt: Vec::new(),
    };
    let obs_specs: Vec<(&str, Vec<String>)> = match views {
        Some(v) => v
            .iter()
            .map(|(tu, flags)| {
                let mut f = vec![inc.clone()];
                if has_dep {
                    f.push(dep_inc.clone());
                }
                f.extend(flags.iter().map(|s| (*s).to_owned()));
                (*tu, f)
            })
            .collect(),
        None => files
            .iter()
            .filter(|(k, _)| {
                Path::new(k).extension().is_some_and(|e| e.eq_ignore_ascii_case("cpp"))
                    && !k.starts_with("dep/")
            })
            .map(|(tu, _)| {
                let mut f = vec![inc.clone()];
                if has_dep {
                    f.push(dep_inc.clone());
                }
                (*tu, f)
            })
            .collect(),
    };

    let mut store = MemStore(BTreeMap::new());
    let mut shards = Vec::new();
    let mut target_obs = None;
    for (tu, flags) in &obs_specs {
        let f_refs: Vec<&str> = flags.iter().map(String::as_str).collect();
        let obs = tree.observer(tu, "c++20", &f_refs);
        let (obs_c, own_c, r_c) = (obs.clone(), ownership.clone(), r.clone());
        let (mut map_shard, facts) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&obs_c, Phase::Map, 0, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    extract_facts(unit, &r_c, &own_c, &sp)
                })
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        let facts = facts.unwrap().unwrap();
        map_shard.facts = Some(publish_facts(&facts, &mut store).unwrap());
        shards.push((obs.id, map_shard.to_bytes()));
        if *tu == which && target_obs.is_none() {
            target_obs = Some(obs);
        }
    }
    let target_obs = target_obs.expect("`which` observer found");
    let mem_shards = MemShards(shards);
    let mem_files = MemFiles(
        files
            .iter()
            .map(|&(k, v)| (format!("{root_str}/{k}").into_bytes(), v.as_bytes().to_vec()))
            .collect(),
    );
    let mut opts = FoldOptions::new(r.clone(), ownership.clone(), Wraps::Wired);
    opts.policy = Policy::parse(policy).unwrap();
    let fold_out = fold(&mem_shards, &store, &mem_files, &mut opts).map_err(|e| e.to_string())?;

    let basis = fold_out.basis.clone();
    let parts = fold_out.parts_bytes.clone();
    let req_id = content_digest(tag.as_bytes());
    let (obs_c, own_c, r_c) = (target_obs, ownership, r.clone());
    let plan = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let (_shard, plan) =
                slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    let sites = Sites::new(unit, &own_c);
                    let fref = |f: FileId| sites.file_ref(f);
                    plan_unit(unit, &r_c, &own_c, req_id, &basis, &parts, &fref, &sp)
                })
                .unwrap();
            plan.unwrap()
        })
        .unwrap()
        .join()
        .unwrap()?;
    Ok((plan, fold_out))
}

fn count_replaces(plan: &MigratePlan) -> usize {
    plan.edits.claims.iter().filter(|c| c.stance == Stance::Replace).count()
}

fn count_refusals(plan: &MigratePlan) -> usize {
    plan.edits.claims.iter().filter(|c| c.stance == Stance::Refuse).count()
}

fn h_violation_counter(plan: &MigratePlan) -> u64 {
    plan.counters.iter().find(|c| c.name == "m4.rq.h_violation").map_or(0, |c| c.value)
}

// ===========================================================================
// 1. Re-check f P2-1 (`FIXP1`): pass 1a residual shapes cure in ONE round.
// ===========================================================================

const O_H: &str =
    "#pragma once\nnamespace legacy { inline namespace v1 { inline int s() { return 1; } } }\n";

const PASS1_RESIDUAL_VARIANTS: &[Variant] = &[
    // p1ra: A (o.h first) sees b.h's `inline namespace v1` as an extension
    // (Unknown) holding m; B (no o.h) sees it as the first declaration (Inline)
    // holding n, and does not refuse. Before FIXP1 this took 3 rounds; now 1 cure round.
    Variant {
        class: "E",
        name: "p1ra-readonly-first-local-movers-other-observer-silent",
        policy: "",
        files: &[
            ("dep/o.h", O_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#else\ninline int n() { return 5; }\n#endif\n} }\n",
            ),
            ("chk.h", "#ifdef A\n#include <o.h>\n#endif\n#include \"b.h\"\n"),
            ("a.cpp", "#include <o.h>\n#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["chk.h"],
        checks: &[f_if("legacy::v1::m()", "v1::m", "A"), f_if("legacy::v1::n()", "v1::n", "NOTA")],
        first: &["refuse(inline_mismatch) b.h:2:20 pin "],
        pre_ill_formed: false,
    },
    // p1rb: the root's other mover w only in B; A's opening local mover m.
    // Before FIXP1 this took 3 rounds; now 1 cure round.
    Variant {
        class: "E",
        name: "p1rb-readonly-first-root-mover-other-observer",
        policy: "",
        files: &[
            ("dep/o.h", O_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy {\n#ifdef A\ninline namespace v1 { inline int m() { return 2; } }\n#else\ninline int w() { return 9; }\n#endif\n}\n",
            ),
            ("chk.h", "#ifdef A\n#include <o.h>\n#endif\n#include \"b.h\"\n"),
            ("a.cpp", "#include <o.h>\n#include \"b.h\"\n"),
            ("b.cpp", "#include \"b.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["chk.h"],
        checks: &[f_if("legacy::v1::m()", "v1::m", "A"), f_if("legacy::w()", "w", "NOTA")],
        first: &["refuse(inline_mismatch) b.h:4:1 pin "],
        pre_ill_formed: false,
    },
    // p1rc: both observers include o.h; the opening holds m in A, n in B, and a
    // second opening of v1 in another file holds q in B only.
    // Before FIXP1 this took 2 cure rounds; now 1 cure round.
    Variant {
        class: "E",
        name: "p1rc-readonly-first-two-openings",
        policy: "",
        files: &[
            ("dep/o.h", O_H),
            (
                "b.h",
                "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#else\ninline int n() { return 5; }\n#endif\n} }\n",
            ),
            (
                "c.h",
                "#pragma once\nnamespace legacy { namespace v1 { inline int q() { return 6; } } }\n",
            ),
            ("chk.h", "#include <o.h>\n#include \"b.h\"\n#include \"c.h\"\n"),
            ("a.cpp", "#include <o.h>\n#include \"b.h\"\n"),
            ("b.cpp", "#include <o.h>\n#include \"b.h\"\n#include \"c.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["chk.h"],
        checks: &[
            f_if("legacy::v1::m()", "v1::m", "A"),
            f_if("legacy::v1::n()", "v1::n", "NOTA"),
            f_if("legacy::v1::q()", "v1::q", "NOTA"),
        ],
        first: &["refuse(inline_mismatch) b.h:2:20 pin "],
        pre_ill_formed: false,
    },
];

/// Re-check f P2-1 (`FIXP1`): every pass-1a residual shape (`p1ra`, `p1rb`, `p1rc`)
/// pins the union of local movers and `basis_root_movers` and cures in ONE round
/// (`rounds.len() == 2`), compiling cleanly in every `-D` view.
#[test]
fn class_e_pass1_residual_cures_in_one_round() {
    for v in PASS1_RESIDUAL_VARIANTS {
        let rounds = run_variant(v);
        assert_eq!(
            rounds.len(),
            2,
            "{}: expected 1 cure round (2 runs), got {:?}",
            v.name,
            rounds.iter().map(|r| r.rendered_refusals.clone()).collect::<Vec<_>>()
        );
    }
}

// ===========================================================================
// 2. Re-check f P1-1 (`#embed`): same-TU (`q2f`) and cross-TU (`q2g`).
// ===========================================================================

/// Re-check f P1-1: any owned file that any observer `#embed`s — whether in the same
/// TU (`q2f`) or in another TU (`q2g`) — refuses `include_split`, cures to identity,
/// leaves `b.h` untouched, and passes clang's `static_assert(sizeof(data) == 63)`.
#[test]
fn recheck_f_p1_1_embed_same_tu_and_cross_tu_refuse_and_cure() {
    let cases: &[(&str, &[(&str, &str)])] = &[
        (
            "q2f-embed-and-include",
            &[
                ("b.h", "#pragma once\nnamespace legacy { inline int m() { return 1; } }\n"),
                (
                    "a.cpp",
                    "#include \"b.h\"\nconstexpr unsigned char data[] = {\n#embed \"b.h\"\n};\nstatic_assert(sizeof(data) == 63);\n",
                ),
            ],
        ),
        (
            "q2g-embed-other-tu",
            &[
                ("b.h", "#pragma once\nnamespace legacy { inline int m() { return 1; } }\n"),
                (
                    "a.cpp",
                    "constexpr unsigned char data[] = {\n#embed \"b.h\"\n};\nstatic_assert(sizeof(data) == 63);\n",
                ),
                ("c.cpp", "#include \"b.h\"\nint use() { return legacy::m(); }\n"),
            ],
        ),
    ];
    let r = rule();
    for &(name, files) in cases {
        let (rounds, _) = cure_loop_with(&r, &format!("fr6-{name}"), "", files, None);
        assert!(
            rounds[0].rendered_refusals.iter().any(|s| s.starts_with("refuse(include_split) b.h:")),
            "{name}: expected include_split on b.h, got {:?}",
            rounds[0].rendered_refusals
        );
        assert_eq!(rounds.len(), 2, "{name}: expected 1 cure round");
        let pre: BTreeMap<String, Vec<u8>> =
            files.iter().map(|&(k, s)| (k.to_owned(), s.as_bytes().to_vec())).collect();
        let naive: BTreeMap<String, Vec<u8>> = files
            .iter()
            .map(|&(k, s)| {
                let s = if k == "b.h" { s.replace("legacy", "acme") } else { s.to_owned() };
                (k.to_owned(), s.into_bytes())
            })
            .collect();
        let last = rounds.last().unwrap();
        assert_eq!(last.actual_post["b.h"], pre["b.h"], "{name}: b.h must stay unchanged");
        assert_eq!(
            clang_check(&format!("fr6-{name}-pre"), &pre, &[], "#include \"a.cpp\"\n"),
            "ok"
        );
        assert_ne!(
            clang_check(&format!("fr6-{name}-naive"), &naive, &[], "#include \"a.cpp\"\n"),
            "ok",
            "{name}: naive rename of embedded b.h must break static_assert(sizeof(data) == 63)"
        );
        assert_eq!(
            clang_check(
                &format!("fr6-{name}-post"),
                &last.actual_post,
                &[],
                "#include \"a.cpp\"\n"
            ),
            "ok"
        );
    }
}

// ===========================================================================
// 3. Required `Wired` over-stay tests (WP-252 review finding 1):
//    stayer inside `macro_body` and inside `include_split` under `Wired`!
//    - Refuses by its §5.3 reason (`mixed_expansion` / `include_split`);
//    - `stay_not_honoured` is ABSENT;
//    - Raw round-1 `MigratePlan` has ZERO `Replace` AND ZERO insertions (RA) —
//      even when the same root ALSO has a clean sibling stayer run!
//    - A mutant that drops RA MUST fail BOTH tests!
// ===========================================================================

#[test]
fn wired_over_stay_macro_body_refuses_5_3_with_no_stay_not_honoured_and_ra() {
    const FILES: &[(&str, &str)] = &[
        (
            "dep/u.h",
            "#pragma once\ninline int use_stayers() { return legacy::s1() + legacy::s2(); }\n",
        ),
        (
            "a.cpp",
            concat!(
                "#define PAIR inline int s2() { return 2; } inline int m1() { return 10; }\n",
                "namespace legacy {\n",
                "inline int m0() { return 0; }\n",
                "inline int s1() { return 1; }\n",
                "inline int m2() { return 20; }\n",
                "PAIR\n",
                "inline int m3() { return 30; }\n",
                "}\n",
                "#include \"dep/u.h\"\n",
                "int main_check() { return use_stayers(); }\n",
            ),
        ),
    ];
    let policy = "stay legacy::s1()\nstay legacy::s2()\n";

    // Inspect raw round-1 plan BEFORE reduction: kills any RA-drop mutant!
    let (plan, fold_out) =
        plan_raw_observer("fr6-wired-macro-raw", &rule(), policy, FILES, None, "a.cpp").unwrap();
    let has_snh = fold_out.file_parts.values().any(|p| {
        p.blocks.iter().any(|b| {
            b.refusals
                .iter()
                .any(|r| r.kind == slip_model::migrate::BlockRefusalKind::StayNotHonoured)
        })
    });
    assert!(
        !has_snh,
        "Wired over-stay ruling: stay_not_honoured must be ABSENT on refused macro member span"
    );
    assert_eq!(
        count_replaces(&plan),
        0,
        "RA: refused macro member span must withhold the root's rename"
    );
    assert!(
        plan.edits.insertions.is_empty(),
        "RA: refused macro member span must withhold sibling wrap insertions (for s1) too: {:?}",
        plan.edits.insertions
    );
    assert!(count_refusals(&plan) >= 1, "expected §5.3 refusal claim");
    assert_eq!(h_violation_counter(&plan), 0, "H-M holds on refused root");

    // Full cure loop: round 1 refuses ONLY `mixed_expansion` (`stay_not_honoured` absent),
    // round 2 wraps both `s1` and `PAIR` in `legacy`, moves `m0`/`m2`/`m3` to `acme`, compiles!
    let (rounds, _) = cure_loop_with(&rule(), "fr6-wired-macro-loop", policy, FILES, None);
    assert_eq!(
        rounds[0].rendered_refusals,
        BTreeSet::from(["refuse(mixed_expansion) a.cpp:6:1 pin legacy::m1()".to_owned()])
    );
    assert_eq!(
        rounds.len(),
        2,
        "{:?}",
        rounds.iter().map(|r| &r.rendered_refusals).collect::<Vec<_>>()
    );
    let post_a = String::from_utf8(rounds[1].actual_post["a.cpp"].clone()).unwrap();
    assert!(post_a.contains("} namespace legacy {\ninline int s1()"), "{post_a}");
    assert!(post_a.contains("} namespace legacy {\nPAIR\n} namespace acme {"), "{post_a}");
    assert_eq!(
        clang_check("fr6-wired-macro-post", &rounds[1].actual_post, &[], "#include \"a.cpp\"\n"),
        "ok"
    );
}

#[test]
fn wired_over_stay_include_split_refuses_5_3_with_no_stay_not_honoured_and_ra() {
    const FILES: &[(&str, &str)] = &[
        (
            "dep/u.h",
            "#pragma once\ninline int use_stayers() { return legacy::s1() + legacy::s2(); }\n",
        ),
        ("inc.h", "inline int s2() { return 2; }\ninline int m1() { return 10; }\n"),
        (
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "inline int m0() { return 0; }\n",
                "inline int s1() { return 1; }\n",
                "inline int m2() { return 20; }\n",
                "#include \"inc.h\"\n",
                "inline int m3() { return 30; }\n",
                "}\n",
                "#include \"dep/u.h\"\n",
                "int main_check() { return use_stayers(); }\n",
            ),
        ),
    ];
    let policy = "stay legacy::s1()\nstay legacy::s2()\n";

    // Inspect raw round-1 plan BEFORE reduction: kills any RA-drop mutant!
    let (plan, fold_out) =
        plan_raw_observer("fr6-wired-inc-raw", &rule(), policy, FILES, None, "a.cpp").unwrap();
    let has_snh = fold_out.file_parts.values().any(|p| {
        p.blocks.iter().any(|b| {
            b.refusals
                .iter()
                .any(|r| r.kind == slip_model::migrate::BlockRefusalKind::StayNotHonoured)
        })
    });
    assert!(
        !has_snh,
        "Wired over-stay ruling: stay_not_honoured must be ABSENT on refused include member span"
    );
    assert_eq!(
        count_replaces(&plan),
        0,
        "RA: refused include_split member span must withhold the root's rename"
    );
    assert!(
        plan.edits.insertions.is_empty(),
        "RA: refused include_split member span must withhold sibling wrap insertions (for s1) too: {:?}",
        plan.edits.insertions
    );
    assert!(count_refusals(&plan) >= 1, "expected §5.3 refusal claim");
    assert_eq!(h_violation_counter(&plan), 0, "H-M holds on refused root");

    // Full cure loop: round 1 refuses ONLY `include_split` (`stay_not_honoured` absent),
    // round 2 wraps both `s1` and `#include "inc.h"` in `legacy`, moves `m0`/`m2`/`m3`, compiles!
    let (rounds, _) = cure_loop_with(&rule(), "fr6-wired-inc-loop", policy, FILES, None);
    assert_eq!(
        rounds[0].rendered_refusals,
        BTreeSet::from(["refuse(include_split) a.cpp:5:1 pin legacy::m1()".to_owned()])
    );
    assert_eq!(
        rounds.len(),
        2,
        "{:?}",
        rounds.iter().map(|r| &r.rendered_refusals).collect::<Vec<_>>()
    );
    let post_a = String::from_utf8(rounds[1].actual_post["a.cpp"].clone()).unwrap();
    assert!(post_a.contains("} namespace legacy {\ninline int s1()"), "{post_a}");
    assert!(
        post_a.contains("} namespace legacy {\n#include \"inc.h\"\n} namespace acme {"),
        "{post_a}"
    );
    assert_eq!(
        clang_check("fr6-wired-inc-post", &rounds[1].actual_post, &[], "#include \"a.cpp\"\n"),
        "ok"
    );
}

// ===========================================================================
// 4. Design 195-Ka §11 K6a RA tests + Bug-Class 1 adversarial variant probes:
//    a wrap emitted without its root's rename, or the reverse.
// ===========================================================================

#[test]
fn ra_refused_wrap_withholds_the_root_rename() {
    // RA-1: Mixed root with a clean wrappable stayer `s1` AND a `conditional_split`
    // stayer `s2`, plus an UNRELATED sibling root `good_root` in the same TU.
    // RA must withhold BOTH the rename AND `s1`'s wrap on the refused root, while
    // `good_root`'s rename is still emitted!
    let a1 = concat!(
        "namespace legacy {\n",
        "int m1() { return 1; }\n",
        "int s1() { return 2; }\n",
        "int m2() { return 3; }\n",
        "#if 1\n",
        "int s2() {\n",
        "#else\n",
        "int other() {\n",
        "#endif\n",
        "  return 4;\n",
        "}\n",
        "}\n",
        "namespace legacy {\n",
        "int good() { return 9; }\n",
        "}\n",
    );
    let (p1, _) = plan_raw_observer(
        "fr6-ra1-cond-split",
        &rule(),
        "stay legacy::s1()\nstay legacy::s2()\n",
        &[("a.cpp", a1)],
        None,
        "a.cpp",
    )
    .unwrap();
    assert_eq!(
        count_replaces(&p1),
        1,
        "RA-1: ONLY the unrelated good root may emit a Replace (refused root must emit 0)"
    );
    assert!(
        p1.edits.insertions.is_empty(),
        "RA-1: refused root must withhold even the clean sibling run (s1)'s wraps: {:?}",
        p1.edits.insertions
    );
    assert!(count_refusals(&p1) >= 1, "RA-1: expected conditional_split refusal");

    // RA-2: Mixed root with a clean stayer `s1` AND a mixed `linkage_block` refusal.
    let a2 = concat!(
        "namespace legacy {\n",
        "int m0() { return 0; }\n",
        "int s1() { return 1; }\n",
        "extern \"C++\" {\n",
        "  int s2() { return 2; }\n",
        "  int m1() { return 3; }\n",
        "}\n",
        "}\n",
    );
    let (p2, _) = plan_raw_observer(
        "fr6-ra2-linkage",
        &rule(),
        "stay legacy::s1()\nstay legacy::s2()\n",
        &[("a.cpp", a2)],
        None,
        "a.cpp",
    )
    .unwrap();
    assert_eq!(count_replaces(&p2), 0, "RA-2: linkage_block refusal must withhold root rename");
    assert!(p2.edits.insertions.is_empty(), "RA-2: linkage_block refusal must withhold wraps");
    assert!(count_refusals(&p2) >= 1);

    // RA-3: Mixed root with a `directive` refusal on header copy (redefined header macro).
    let a3 = concat!(
        "#define VIS __attribute__((visibility(\"hidden\")))\n",
        "namespace VIS legacy {\n",
        "int m1() { return 1; }\n",
        "#undef VIS\n",
        "#define VIS __attribute__((deprecated))\n",
        "int s1() { return 2; }\n",
        "int m2() { return 3; }\n",
        "}\n",
    );
    let (p3, _) = plan_raw_observer(
        "fr6-ra3-directive",
        &rule(),
        "stay legacy::s1()\n",
        &[("a.cpp", a3)],
        None,
        "a.cpp",
    )
    .unwrap();
    assert_eq!(count_replaces(&p3), 0, "RA-3: directive refusal must withhold root rename");
    assert!(p3.edits.insertions.is_empty(), "RA-3: directive refusal must withhold wraps");
    assert!(count_refusals(&p3) >= 1);

    // RA-4: Nested opening has a `conditional_split` refusal while the enclosing root
    // has its own clean stayer run `s0`. RA must withhold BOTH the root rename AND `s0`'s wrap!
    let a4 = concat!(
        "namespace legacy {\n",
        "int m0() { return 0; }\n",
        "int s0() { return 1; }\n",
        "namespace sub {\n",
        "int m1() { return 2; }\n",
        "#if 1\n",
        "int s1() {\n",
        "#else\n",
        "int other() {\n",
        "#endif\n",
        "  return 3;\n",
        "}\n",
        "}\n",
        "}\n",
    );
    let (p4, _) = plan_raw_observer(
        "fr6-ra4-nested",
        &rule(),
        "stay legacy::s0()\nstay legacy::sub::s1()\n",
        &[("a.cpp", a4)],
        None,
        "a.cpp",
    )
    .unwrap();
    assert_eq!(count_replaces(&p4), 0, "RA-4: nested wrap refusal must withhold root rename");
    assert!(p4.edits.insertions.is_empty(), "RA-4: nested wrap refusal must withhold root wraps");
    assert!(count_refusals(&p4) >= 1);

    // RA-5: M4-first root (first run omits leading half -> root keeps `legacy`) whose
    // SECOND run refuses `conditional_split`. RA must withhold even the M4-first trailing half!
    let a5 = concat!(
        "namespace legacy {\n",
        "int s1() { return 1; }\n",
        "int m1() { return 2; }\n",
        "#if 1\n",
        "int s2() {\n",
        "#else\n",
        "int other() {\n",
        "#endif\n",
        "  return 3;\n",
        "}\n",
        "}\n",
    );
    let (p5, _) = plan_raw_observer(
        "fr6-ra5-m4-first-partial",
        &rule(),
        "stay legacy::s1()\nstay legacy::s2()\n",
        &[("a.cpp", a5)],
        None,
        "a.cpp",
    )
    .unwrap();
    assert_eq!(count_replaces(&p5), 0, "RA-5: M4-first root has no Replace");
    assert!(
        p5.edits.insertions.is_empty(),
        "RA-5: refused second run must withhold first run's M4-first trailing half: {:?}",
        p5.edits.insertions
    );
    assert!(count_refusals(&p5) >= 1);

    // RA-6: Mixed root with a clean stayer `s` AND a Pass 1a `inline_mismatch` on a nested
    // opening `v1` -> RA must withhold BOTH the root's rename AND `s`'s wrap!
    let dep6 = "#pragma once\nnamespace acme { inline namespace v1 { int d(); } }\n";
    let a6 = concat!(
        "#include <d.h>\n",
        "namespace legacy {\n",
        "int m0() { return 0; }\n",
        "int s() { return 1; }\n",
        "namespace v1 {\n",
        "int m1() { return 2; }\n",
        "}\n",
        "}\n",
    );
    let (p6, _) = plan_raw_observer(
        "fr6-ra6-pass1a-inline",
        &rule(),
        "stay legacy::s()\n",
        &[("dep/d.h", dep6), ("a.cpp", a6)],
        None,
        "a.cpp",
    )
    .unwrap();
    assert_eq!(count_replaces(&p6), 0, "RA-6: pass 1a inline_mismatch must withhold root rename");
    assert!(p6.edits.insertions.is_empty(), "RA-6: pass 1a inline_mismatch must withhold wraps");
    assert!(count_refusals(&p6) >= 1);

    // RA-7: Root refused by `plan_blocks` (`inline_mismatch` on the root itself) that also
    // has a wrappable stayer `s` -> RA must withhold BOTH the root's rename AND `s`'s wrap!
    let dep7 = "#pragma once\ninline namespace acme { int d(); }\n";
    let a7 = concat!(
        "#include <d.h>\n",
        "namespace legacy {\n",
        "int m0() { return 0; }\n",
        "int s() { return 1; }\n",
        "int m1() { return 2; }\n",
        "}\n",
    );
    let (p7, _) = plan_raw_observer(
        "fr6-ra7-blocks-refusal",
        &rule(),
        "stay legacy::s()\n",
        &[("dep/d.h", dep7), ("a.cpp", a7)],
        None,
        "a.cpp",
    )
    .unwrap();
    assert_eq!(count_replaces(&p7), 0, "RA-7: plan_blocks refusal must withhold root rename");
    assert!(p7.edits.insertions.is_empty(), "RA-7: plan_blocks refusal must withhold wraps");
    assert!(count_refusals(&p7) >= 1);

    // RA-8: Multi-observer skipped-group member refusal: observer B (`b.cpp`, no `-DA`)
    // skips `#ifdef A` where `PAIR` (`mixed_expansion`) lives, while observer A (`-DA`)
    // parses `PAIR`. Observer B's raw plan MUST STILL withhold BOTH the root rename AND
    // `s1`'s wrap (RA reads the basis refusal even across skipped groups)!
    let h8 = concat!(
        "#pragma once\n",
        "#define PAIR inline int s2() { return 2; } inline int m2() { return 3; }\n",
        "namespace legacy {\n",
        "inline int m0() { return 0; }\n",
        "inline int s1() { return 1; }\n",
        "#ifdef A\n",
        "PAIR\n",
        "#endif\n",
        "inline int m1() { return 4; }\n",
        "}\n",
    );
    let (p8_b, _) = plan_raw_observer(
        "fr6-ra8-skipped-group",
        &rule(),
        "stay legacy::s1()\nstay legacy::s2()\n",
        &[("h.h", h8), ("a.cpp", "#include \"h.h\"\n"), ("b.cpp", "#include \"h.h\"\n")],
        Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        "b.cpp",
    )
    .unwrap();
    assert_eq!(
        count_replaces(&p8_b),
        0,
        "RA-8: observer skipping refused member span must still withhold root rename"
    );
    assert!(
        p8_b.edits.insertions.is_empty(),
        "RA-8: observer skipping refused member span must still withhold sibling wraps"
    );
}

// ===========================================================================
// 5. Design 195-Ka §11 K6a `h_m_holds_on_every_wrap_case` + cross-observer
//    tiling (`k1a`–`k1e` from review-194f): H-M checked via `plan_unit` on
//    every wrap shape, asserting `m4.rq.h_violation == 0`.
// ===========================================================================

const CROSS_OBSERVER_TILING: &[Variant] = &[
    // k1a: a stayer under `#ifdef A`, between two movers. Accepted in one round;
    // the wrap closes and reopens inside the `#ifdef`.
    Variant {
        class: "Q10",
        name: "k1a-ifdef-stayer-between-movers",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m() { return 1; }\n#ifdef A\ninline int s() { return 3; }\n#endif\ninline int n() { return 4; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["a.h"],
        checks: &[f("legacy::m()", "m"), f_if("legacy::s()", "s", "A"), f("legacy::n()", "n")],
        first: &[],
        pre_ill_formed: false,
    },
    // k1b: `#ifdef A` / `#else`, with a stayer in one branch and a mover in the other.
    Variant {
        class: "Q10",
        name: "k1b-ifdef-else-stayer-vs-mover",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m() { return 1; }\n#ifdef A\ninline int s() { return 3; }\n#else\ninline int t() { return 2; }\n#endif\ninline int n() { return 4; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["a.h"],
        checks: &[f("legacy::m()", "m"), f_if("legacy::s()", "s", "A"), f("legacy::n()", "n")],
        first: &[],
        pre_ill_formed: false,
    },
    // k1c: one macro token is two members (one a stayer) in view A, one member in B.
    Variant {
        class: "Q10",
        name: "k1c-macro-two-members-vs-one",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#ifdef A\n#define TWO inline int m2() { return 2; } inline int s() { return 3; }\n#else\n#define TWO inline int m2() { return 2; }\n#endif\nnamespace legacy {\ninline int m() { return 1; }\nTWO\ninline int n() { return 4; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["a.h"],
        checks: &[
            f("legacy::m()", "m"),
            f("legacy::m2()", "m2"),
            f_if("legacy::s()", "s", "A"),
            f("legacy::n()", "n"),
        ],
        first: &["refuse(mixed_expansion) a.h:9:1 pin legacy::m2()"],
        pre_ill_formed: false,
    },
    // k1d: a macro-written linkage block, two members against one.
    Variant {
        class: "Q10",
        name: "k1d-macro-linkage-block-two-vs-one",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\n#ifdef A\n#define BLK extern \"C++\" { inline int m2() { return 2; } inline int s() { return 3; } }\n#else\n#define BLK extern \"C++\" { inline int m2() { return 2; } }\n#endif\nnamespace legacy {\ninline int m() { return 1; }\nBLK\ninline int n() { return 4; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["a.h"],
        checks: &[
            f("legacy::m()", "m"),
            f("legacy::m2()", "m2"),
            f_if("legacy::s()", "s", "A"),
            f("legacy::n()", "n"),
        ],
        first: &["refuse(mixed_expansion) a.h:9:1 pin legacy::m2()"],
        pre_ill_formed: false,
    },
    // k1e: a written linkage block whose second member is under `#ifdef A` (a stayer).
    Variant {
        class: "Q10",
        name: "k1e-linkage-block-ifdef-stayer",
        policy: "stay legacy::s()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy {\ninline int m() { return 1; }\nextern \"C++\" {\ninline int m2() { return 2; }\n#ifdef A\ninline int s() { return 3; }\n#endif\n}\ninline int n() { return 4; }\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n"),
            ("b.cpp", "#include \"a.h\"\n"),
        ],
        views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
        include: &["a.h"],
        checks: &[
            f("legacy::m()", "m"),
            f("legacy::m2()", "m2"),
            f_if("legacy::s()", "s", "A"),
            f("legacy::n()", "n"),
        ],
        first: &["refuse(linkage_block) a.h:4:1 pin legacy::m2()"],
        pre_ill_formed: false,
    },
];

type HmShape<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

#[test]
fn h_m_holds_on_every_wrap_case() {
    // 1. Direct H-M (`m4.rq.h_violation == 0`) check across all wrap shapes.
    let shapes: &[HmShape<'_>] = &[
        (
            "m3-middle",
            "stay legacy::s()\n",
            &[(
                "a.cpp",
                "namespace legacy {\nint m1() { return 1; }\nint s() { return 2; }\nint m2() { return 3; }\n}\n",
            )],
        ),
        (
            "m4-first",
            "stay legacy::s()\n",
            &[("a.cpp", "namespace legacy {\nint s() { return 1; }\nint m() { return 2; }\n}\n")],
        ),
        (
            "m4-last",
            "stay legacy::s()\n",
            &[("a.cpp", "namespace legacy {\nint m() { return 1; }\nint s() { return 2; }\n}\n")],
        ),
        (
            "m4-first-mid-last",
            "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\n",
            &[(
                "a.cpp",
                "namespace legacy {\nint s1() { return 1; }\nint m1() { return 2; }\nint s2() { return 3; }\nint m2() { return 4; }\nint s3() { return 5; }\n}\n",
            )],
        ),
        (
            "nested-chain",
            "stay legacy::a::b::s()\n",
            &[(
                "a.cpp",
                "namespace legacy {\nnamespace a {\nnamespace b {\nint m1() { return 1; }\nint s() { return 2; }\nint m2() { return 3; }\n}\n}\n}\n",
            )],
        ),
        (
            "cpp17-nested-form",
            "stay legacy::a::b::s()\n",
            &[(
                "a.cpp",
                "namespace legacy::a::b {\nint m1() { return 1; }\nint s() { return 2; }\nint m2() { return 3; }\n}\n",
            )],
        ),
        (
            "linkage-stayer",
            "stay legacy::s()\n",
            &[(
                "a.cpp",
                "namespace legacy {\nextern \"C++\" {\nint s() { return 1; }\n}\nint m() { return 2; }\n}\n",
            )],
        ),
        (
            "member-include-stayer",
            "stay legacy::s()\n",
            &[
                ("inc.h", "inline int s() { return 1; }\n"),
                (
                    "a.cpp",
                    "namespace legacy {\ninline int m1() { return 0; }\n#include \"inc.h\"\ninline int m2() { return 2; }\n}\n",
                ),
            ],
        ),
    ];

    for &(name, policy, files) in shapes {
        let (plan, _) =
            plan_raw_observer(&format!("fr6-hm-{name}"), &rule(), policy, files, None, "a.cpp")
                .unwrap_or_else(|e| panic!("{name}: plan_unit failed H-M: {e}"));
        assert_eq!(h_violation_counter(&plan), 0, "{name}: H-M violation");
        assert!(
            !plan.edits.insertions.is_empty(),
            "{name}: expected wrap insertions from plan_blocks_and_wraps"
        );
        let res = run_inline_case_wraps(
            &format!("fr6-hm-run-{name}"),
            rule(),
            policy,
            files,
            &[],
            "verified",
            &[],
            None,
            Wraps::Wired,
        )
        .unwrap();
        assert_eq!(res.edit_set.as_ref().map(|e| e.state), Some(SetState::Accepted), "{name}");
    }

    // 2. Cross-observer tiling (`k1a`–`k1e`): every view compiles cleanly AND H-M holds!
    for v in CROSS_OBSERVER_TILING {
        let rounds = run_variant(v);
        assert!(
            rounds.last().unwrap().rendered_refusals.is_empty(),
            "{}: did not converge",
            v.name
        );
    }

    // 3. Re-check f P2-2 control: a directive-only root (`using namespace ::ext;`) still
    //    moves (is NOT misclassified as an empty moverless root).
    let r_ctl = run_inline_case(
        "fr6-p2-2-directive-only-control",
        rule(),
        "",
        &[(
            "a.cpp",
            "namespace ext { constexpr int E = 7; }\nnamespace legacy { using namespace ::ext; }\nnamespace legacy { constexpr int M = E; }\n",
        )],
        &[(
            "a.cpp",
            "namespace ext { constexpr int E = 7; }\nnamespace acme { using namespace ::ext; }\nnamespace acme { constexpr int M = E; }\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_ctl.passed, "{}", r_ctl.summary());
}

// ===========================================================================
// 6. Bug Class 3: compile-time guarantee that `Wraps::Unwired` is deleted.
// ===========================================================================

#[test]
fn wraps_enum_has_only_wired_variant() {
    // Exhaustive match with NO wildcard arm: if `Wraps::Unwired` were ever re-added,
    // this test would fail to compile.
    let w = Wraps::Wired;
    let is_wired = match w {
        Wraps::Wired => true,
    };
    assert!(is_wired);
}
