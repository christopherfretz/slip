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
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::source::FileId;
use slip_kiln::openings::PlacementReason;
use slip_kiln::sites::Sites;
use slip_kiln::tree::Tree;
use slip_model::edits::{Reason, Stance};
use slip_model::editset::SetState;
use slip_model::hash::content_digest;
use slip_model::migrate::{MigrateRule, Policy};
use slip_model::transform::Ownership;
use slip_model::{Digest, Phase};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, Derived, FileSource, FoldOptions, Wraps, fold};
use slip_refactor::relocate::{
    BlobSink, ChainOpening, EmptyBlocks, FileCondMap, MigratePlan, NameComponent, OpeningWriter,
    WrapPlan, WrapTarget, check_placement_admissible, extract_facts, map_placement_reason,
    plan_unit, plan_wrap, publish_facts,
};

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
    let mut opts = FoldOptions::new(r.clone(), ownership.clone(), Wraps::Wired, Derived::Unwired);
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

    // Round 1 of the cure loop refuses ONLY `include_split` (`stay_not_honoured` absent);
    // round 2's `#include` wrap convergence is split out into
    // `wired_over_stay_include_split_round2_wraps_include` until Kiln WP-4223 (ledger row 104).
    let (rounds, _) = cure_loop_with(&rule(), "fr6-wired-inc-loop", policy, FILES, None);
    assert_eq!(
        rounds[0].rendered_refusals,
        BTreeSet::from(["refuse(include_split) a.cpp:5:1 pin legacy::m1()".to_owned()])
    );
}

#[test]
#[ignore = "Kiln WP-4223: placement at a directive boundary"]
fn wired_over_stay_include_split_round2_wraps_include() {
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
    let (rounds, _) = cure_loop_with(&rule(), "fr6-wired-inc-r2", policy, FILES, None);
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

#[test]
#[ignore = "Kiln WP-4223: placement at a directive boundary"]
fn h_m_holds_on_member_include_stayer() {
    let files: &[(&str, &str)] = &[
        ("inc.h", "inline int s() { return 1; }\n"),
        (
            "a.cpp",
            "namespace legacy {\ninline int m1() { return 0; }\n#include \"inc.h\"\ninline int m2() { return 2; }\n}\n",
        ),
    ];
    let (plan, _) = plan_raw_observer(
        "fr6-hm-member-include-stayer",
        &rule(),
        "stay legacy::s()\n",
        files,
        None,
        "a.cpp",
    )
    .unwrap_or_else(|e| panic!("member-include-stayer: plan_unit failed H-M: {e}"));
    assert_eq!(h_violation_counter(&plan), 0, "member-include-stayer: H-M violation");
    assert!(
        !plan.edits.insertions.is_empty(),
        "member-include-stayer: expected wrap insertions from plan_blocks_and_wraps"
    );
    let res = run_inline_case_wraps(
        "fr6-hm-run-member-include-stayer",
        rule(),
        "stay legacy::s()\n",
        files,
        &[],
        "verified",
        &[],
        None,
        Wraps::Wired,
    )
    .unwrap();
    assert_eq!(res.edit_set.as_ref().map(|e| e.state), Some(SetState::Accepted));
}

// ===========================================================================
// 7. Kiln WP-4223 (KR-K6a-1, `docs/requests/kiln-workarounds.md` row 104)
//    permanent live pins: fail loudly when Kiln fixes `placement.rs:274-278`.
// ===========================================================================

/// Kiln WP-4223 (KR-K6a-1, ledger row 104) pin: a single member-level `#include`
/// wrap's `lead_at` lands on `#`, where `kiln_driver::placement_admissible`
/// returns `Err(PlacementReason::InsideDirective)`. Slip refuses `directive`
/// (`cause placement:inside_directive`), RA withholds the root rename, and the
/// cure loop converges in 2 rounds (compiling cleanly). Delete this pin and
/// un-ignore the 13 `Kiln WP-4223` tests when WP-4223 lands on the pin.
#[test]
fn k6a_member_include_refuses_inside_directive_until_kiln_fix() {
    let files: &[(&str, &str)] = &[
        ("inc.h", "inline int s() { return 1; }\n"),
        (
            "a.cpp",
            "namespace legacy {\ninline int m1() { return 0; }\n#include \"inc.h\"\ninline int m2() { return 2; }\n}\n",
        ),
    ];
    let (plan, _) = plan_raw_observer(
        "fr6-wp4223-single-inc-raw",
        &rule(),
        "stay legacy::s()\n",
        files,
        None,
        "a.cpp",
    )
    .unwrap();
    assert_eq!(count_replaces(&plan), 0, "RA must withhold root rename on InsideDirective refusal");
    assert!(plan.edits.insertions.is_empty(), "RA must withhold wrap insertions");
    let refuse = plan
        .edits
        .claims
        .iter()
        .find(|c| c.stance == Stance::Refuse)
        .expect("expected directive refusal from placement_admissible");
    assert_eq!(refuse.reason, Reason::Directive);
    assert!(
        refuse.notes.iter().any(|n| n
            .windows(b"placement:inside_directive".len())
            .any(|w| w == b"placement:inside_directive")),
        "expected `placement:inside_directive` note, got {:?}",
        refuse.notes.iter().map(|n| String::from_utf8_lossy(n).into_owned()).collect::<Vec<_>>()
    );

    let (rounds, _) =
        cure_loop_with(&rule(), "fr6-wp4223-single-inc-loop", "stay legacy::s()\n", files, None);
    assert_eq!(
        rounds[0].rendered_refusals,
        BTreeSet::from(["refuse(directive) a.cpp:3:1 pin legacy::m1(), legacy::m2()".to_owned()])
    );
    assert_eq!(rounds.len(), 2);
    assert_eq!(
        clang_check(
            "fr6-wp4223-single-inc-post",
            &rounds[1].actual_post,
            &[],
            "#include \"a.cpp\"\n"
        ),
        "ok"
    );
}

/// Kiln WP-4223 (KR-K6a-1, ledger row 104) pin: in the V12/V13 adjacent-`#include`
/// shape, `kiln/crates/kiln_driver/src/placement.rs:274-278` rejects closed
/// `[start, end]` on both directives (`end_1 + 1 == start_2`), so EVERY byte
/// offset from `#` of line 1 through `#` of line 2 returns
/// `Err(PlacementReason::InsideDirective)`. Delete when Kiln WP-4223 lands.
#[test]
fn k6a_adjacent_includes_have_no_admissible_offset_until_kiln_fix() {
    let src = concat!(
        "namespace legacy {\n",
        "#include \"dep/s1.def\"\n",
        "#include \"movers.def\"\n",
        "inline int s2() { return 3; }\n",
        "}\n",
    );
    let tree = Tree::new(
        &common::work_root(),
        "fr6-wp4223-adj-inc",
        &[
            ("dep/s1.def", b"inline int s1() { return 1; }\n"),
            ("movers.def", b"inline int mv() { return 2; }\n"),
            ("a.cpp", src.as_bytes()),
        ],
    )
    .unwrap();
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let inc1_hash = src.find("#include \"dep/s1.def\"").unwrap() as u32;
    let inc2_hash = src.find("#include \"movers.def\"").unwrap() as u32;
    let (_, res) = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |u| {
        let main = u.main_file().unwrap();
        let mut results = Vec::new();
        for off in inc1_hash..=inc2_hash {
            results.push((off, u.placement_admissible(main, off)));
        }
        results
    })
    .unwrap();
    let results = res.unwrap();
    assert!(!results.is_empty());
    for (off, r) in results {
        assert_eq!(
            r,
            Err(PlacementReason::InsideDirective),
            "Kiln WP-4223 (ledger row 104): expected InsideDirective at byte {off} (range {inc1_hash}..={inc2_hash})"
        );
    }
}

/// Kiln WP-4223 (KR-K6a-1, ledger row 104) pin: in the WP-250 reopened nested
/// `#include` shape, round 1 refuses `include_split` (`stay_not_honoured` absent),
/// round 2 refuses `directive` (`placement:inside_directive`) pinning `legacy::m2()`,
/// and round 3 converges cleanly and compiles. Delete when Kiln WP-4223 lands.
#[test]
fn k6a_wp250_nested_include_refuses_inside_directive_and_converges_r3_until_kiln_fix() {
    const FILES: &[(&str, &str)] = &[
        ("inc.h", "inline int s() { return 0; }\ninline int m() { return 1; }\n"),
        (
            "a.cpp",
            "namespace legacy {\ninline int k() { return 0; }\nnamespace sub { inline int t() { return 3; } }\n}\n\
             namespace legacy {\nnamespace sub {\n#include \"inc.h\"\n}\ninline int m2() { return 2; }\n}\n",
        ),
    ];
    let policy = "stay legacy::k()\nstay legacy::sub::t()\nstay legacy::sub::s()\n";
    let (rounds, _) = cure_loop_with(&rule(), "fr6-wp4223-wp250-pin", policy, FILES, None);
    assert_eq!(
        rounds.len(),
        3,
        "Kiln WP-4223 (ledger row 104): expected 3-round convergence while InsideDirective fires in r2: {:?}",
        rounds.iter().map(|r| &r.rendered_refusals).collect::<Vec<_>>()
    );
    assert_eq!(
        rounds[0].rendered_refusals,
        BTreeSet::from(["refuse(include_split) a.cpp:7:1 pin legacy::sub::m()".to_owned()])
    );
    assert_eq!(
        rounds[1].rendered_refusals,
        BTreeSet::from(["refuse(directive) a.cpp:7:1 pin legacy::m2()".to_owned()])
    );
    assert!(rounds[2].rendered_refusals.is_empty());
    assert_eq!(
        clang_check(
            "fr6-wp4223-wp250-pin-post",
            &rounds[2].actual_post,
            &[],
            "#include \"a.cpp\"\n"
        ),
        "ok"
    );
}

// ===========================================================================
// 8. Design 195-Ka K6a `placement_admissible` tests (`rq_placement_<reason>`):
//    every `PlacementReason` variant + `opening_mismatch` + end-to-end wrap
//    refusals killing mutant `M-placement`.
// ===========================================================================

fn nm(s: &[u8]) -> Vec<NameComponent> {
    vec![NameComponent { text: s.to_vec(), key: None }]
}

fn find_ns_decl(u: &slip_kiln::Unit<'_>, display: &str) -> slip_kiln::kiln::ast::ids::DeclId {
    let ast = u.ast();
    ast.decls
        .ids()
        .find(|&d| {
            ast.decls.get(d).kind() == DeclKind::Namespace
                && slip_digest::display_name(ast, d) == display
        })
        .unwrap_or_else(|| panic!("missing namespace `{display}`"))
}

fn chain_for_ns(
    u: &slip_kiln::Unit<'_>,
    file: FileId,
    ns: slip_kiln::kiln::ast::ids::DeclId,
) -> Vec<ChainOpening> {
    let ext = u.ast().decl_extents.get(ns).expect("DeclExtent");
    let (_, open_lo, open_hi) = u.sm().editable_file_range(ext.full).expect("full range");
    let (_, body_lo, body_hi) = u.sm().editable_file_range(ext.body).expect("body range");
    vec![ChainOpening {
        decl: ns,
        root_name_decl: Some(ns),
        file,
        open_offset: u64::from(open_lo),
        body_lo: u64::from(body_lo) + 1,
        body_hi: u64::from(body_hi) - 1,
        close_offset: u64::from(open_hi),
        writer: OpeningWriter::File,
    }]
}

#[test]
fn rq_placement_inside_linkage_or_export() {
    // End-to-end K6a test that ONLY `check_placement_admissible` catches (kills `M-placement`!):
    // `extern "C"` wraps `namespace legacy` from OUTSIDE the root opening, so `plan_wrap`'s
    // internal chain walk does not see it, while Kiln's `placement_admissible` refuses
    // `InsideLinkageOrExport` (Kiln spec/ast.md §4.3.1 step 4).
    let files: &[(&str, &str)] = &[(
        "a.cpp",
        "extern \"C\" {\nnamespace legacy {\ninline int m() { return 1; }\ninline int s() { return 2; }\n}\n}\n",
    )];
    let (plan, _) = plan_raw_observer(
        "fr6-placement-linkage-raw",
        &rule(),
        "stay legacy::s()\n",
        files,
        None,
        "a.cpp",
    )
    .unwrap();
    assert_eq!(count_replaces(&plan), 0, "RA must withhold root rename on InsideLinkageOrExport");
    assert!(plan.edits.insertions.is_empty(), "RA must withhold wrap insertions");
    let refuse = plan
        .edits
        .claims
        .iter()
        .find(|c| c.stance == Stance::Refuse)
        .expect("expected LinkageBlock refusal from placement_admissible");
    assert_eq!(refuse.reason, Reason::LinkageBlock);
    assert!(
        refuse.notes.iter().any(|n| {
            n.windows(b"placement:inside_linkage_or_export".len())
                .any(|w| w == b"placement:inside_linkage_or_export")
        }),
        "expected `placement:inside_linkage_or_export` note, got {:?}",
        refuse.notes.iter().map(|n| String::from_utf8_lossy(n).into_owned()).collect::<Vec<_>>()
    );
    let (rounds, _) =
        cure_loop_with(&rule(), "fr6-placement-linkage-loop", "stay legacy::s()\n", files, None);
    assert_eq!(rounds.len(), 2);
    assert_eq!(
        rounds[0].rendered_refusals,
        BTreeSet::from(["refuse(linkage_block) a.cpp:4:1 pin legacy::m()".to_owned()])
    );
    assert!(rounds[1].rendered_refusals.is_empty());
    assert_eq!(
        clang_check(
            "fr6-placement-linkage-post",
            &rounds[1].actual_post,
            &[],
            "#include \"a.cpp\"\n"
        ),
        "ok"
    );
}

#[test]
fn rq_placement_multiple_instances() {
    // Un-guarded header included twice: `plan_wrap` calls `check_placement_admissible` ->
    // Kiln returns `MultipleInstances` -> `Reason::IncludeSplit`, cause `placement:multiple_instances`
    // (also kills `M-placement`!).
    let h = "namespace legacy {\ninline int m() { return 1; }\ninline int s() { return 2; }\n}\n";
    let main = "#include \"h.h\"\n#include \"h.h\"\n";
    let tree = Tree::new(
        &common::work_root(),
        "fr6-placement-multi-inst",
        &[("h.h", h.as_bytes()), ("a.cpp", main.as_bytes())],
    )
    .unwrap();
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let (_, res) = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |u| {
        let h_file = u.sm().file_ids().find(|&f| u.sm().file_name(f).ends_with("h.h")).unwrap();
        let ns = find_ns_decl(u, "legacy");
        let chain = chain_for_ns(u, h_file, ns);
        let lo = h.find("inline int s()").unwrap() as u64;
        let hi = lo + "inline int s() { return 2; }".len() as u64;
        let target = WrapTarget { lo, hi, is_include: false, subjects: vec![Digest([1; 32])] };
        let cond = FileCondMap::build(u, h_file);
        assert_eq!(
            u.placement_admissible(h_file, lo as u32),
            Err(PlacementReason::MultipleInstances)
        );
        plan_wrap(u, &chain, &target, &nm(b"acme"), &nm(b"legacy"), EmptyBlocks::RootOnly, &cond)
    })
    .unwrap();
    match res.unwrap().unwrap() {
        WrapPlan::Refuse { reason, cause, .. } => {
            assert_eq!(reason, Reason::IncludeSplit);
            assert_eq!(cause, Some("placement:multiple_instances"));
        }
        other @ WrapPlan::Wrap { .. } => {
            panic!("expected MultipleInstances refusal, got {other:?}")
        }
    }
}

#[test]
fn rq_placement_outside_include_guard() {
    // Header included twice with `#ifdef FIRST` (not a recognized include guard):
    // `plan_wrap` calls `check_placement_admissible` -> Kiln returns `OutsideIncludeGuard`
    // -> `Reason::IncludeSplit`, cause `placement:outside_include_guard` (also kills `M-placement`!).
    let h = "#ifdef FIRST\nnamespace legacy {\ninline int m() { return 1; }\ninline int s() { return 2; }\n}\n#endif\n";
    let main = "#define FIRST\n#include \"h.h\"\n#undef FIRST\n#include \"h.h\"\n";
    let tree = Tree::new(
        &common::work_root(),
        "fr6-placement-outside-guard",
        &[("h.h", h.as_bytes()), ("a.cpp", main.as_bytes())],
    )
    .unwrap();
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let (_, res) = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |u| {
        let h_file = u.sm().file_ids().find(|&f| u.sm().file_name(f).ends_with("h.h")).unwrap();
        let ns = find_ns_decl(u, "legacy");
        let chain = chain_for_ns(u, h_file, ns);
        let lo = h.find("inline int s()").unwrap() as u64;
        let hi = lo + "inline int s() { return 2; }".len() as u64;
        let target = WrapTarget { lo, hi, is_include: false, subjects: vec![Digest([2; 32])] };
        let cond = FileCondMap::build(u, h_file);
        assert_eq!(
            u.placement_admissible(h_file, lo as u32),
            Err(PlacementReason::OutsideIncludeGuard)
        );
        plan_wrap(u, &chain, &target, &nm(b"acme"), &nm(b"legacy"), EmptyBlocks::RootOnly, &cond)
    })
    .unwrap();
    match res.unwrap().unwrap() {
        WrapPlan::Refuse { reason, cause, .. } => {
            assert_eq!(reason, Reason::IncludeSplit);
            assert_eq!(cause, Some("placement:outside_include_guard"));
        }
        other @ WrapPlan::Wrap { .. } => {
            panic!("expected OutsideIncludeGuard refusal, got {other:?}")
        }
    }
}

#[test]
fn rq_placement_no_record() {
    // Unit parsed without `pp_record`: `Unit::placement_admissible` fails closed with
    // `PlacementReason::NoRecord`, and `check_placement_admissible` maps it to
    // `(Reason::NotPlain, "placement:no_record")`.
    let src = "namespace legacy {\nint m() { return 1; }\nint s() { return 2; }\n}\n";
    let tree =
        Tree::new(&common::work_root(), "fr6-placement-no-rec", &[("a.cpp", src.as_bytes())])
            .unwrap();
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = false;
    opts.written = true;
    let _ = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |u| {
        let main = u.main_file().unwrap();
        let ns = find_ns_decl(u, "legacy");
        let lo = src.find("int s()").unwrap() as u64;
        assert_eq!(u.placement_admissible(main, lo as u32), Err(PlacementReason::NoRecord));
        assert_eq!(
            check_placement_admissible(u, main, lo, ns),
            Some((Reason::NotPlain, "placement:no_record"))
        );
    })
    .unwrap();
}

#[test]
fn rq_placement_not_in_unit_and_not_editable() {
    let src = "#include \"h.h\"\nint main_x;\n";
    let tree = Tree::new(
        &common::work_root(),
        "fr6-placement-not-in-unit",
        &[("h.h", b"namespace legacy { int x; }\n"), ("a.cpp", src.as_bytes())],
    )
    .unwrap();
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let _ = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |u| {
        let ns = find_ns_decl(u, "legacy");
        // NotInUnit: virtual buffer never entered by the preprocessor.
        let outside = u.sm().add_virtual("never-entered.h", String::new()).unwrap();
        assert_eq!(u.placement_admissible(outside, 0), Err(PlacementReason::NotInUnit));
        assert_eq!(
            check_placement_admissible(u, outside, 0, ns),
            Some((Reason::NotAFile, "placement:not_in_unit"))
        );

        // NotEditable: mark entered header entry partial (as precompiled image entries are).
        let h_file = u.sm().file_ids().find(|&f| u.sm().file_name(f).ends_with("h.h")).unwrap();
        let pp = u.pp_record().unwrap();
        let inst = pp.instances_of(h_file).next().unwrap();
        let slip_kiln::kiln::pp::IncOutcome::Entered { base } = pp.inc(inst).outcome else {
            panic!("expected entered instance");
        };
        u.sm().mark_partial_entries(&[base]);
        assert_eq!(u.placement_admissible(h_file, 0), Err(PlacementReason::NotEditable));
        assert_eq!(
            check_placement_admissible(u, h_file, 0, ns),
            Some((Reason::NotOwned, "placement:not_editable"))
        );
    })
    .unwrap();
}

#[test]
fn rq_placement_skipped_macro_directive_comment_boundary_unknown_and_mismatch() {
    let src = concat!(
        "#define WRAP(x) x\n",
        "namespace legacy {\n",
        "int before;\n",
        "/* block comment */\n",
        "// line comment\n",
        "#pragma clang diagnostic push\n",
        "#if 0\n",
        "int dead;\n",
        "#endif\n",
        "WRAP(int a; int b;)\n",
        "int after = 1;\n",
        "}\n",
        "namespace other { int o; }\n",
    );
    let tree =
        Tree::new(&common::work_root(), "fr6-placement-reasons", &[("a.cpp", src.as_bytes())])
            .unwrap();
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let _ = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |u| {
        let main = u.main_file().unwrap();
        let legacy = find_ns_decl(u, "legacy");

        // SkippedGroup
        let skip_off = src.find("int dead;").unwrap() as u64;
        assert_eq!(
            check_placement_admissible(u, main, skip_off, legacy),
            Some((Reason::ConditionalSplit, "placement:skipped_group"))
        );

        // InsideMacroInvocation
        let macro_off = (src.find("int b;").unwrap() + 1) as u64;
        assert_eq!(
            check_placement_admissible(u, main, macro_off, legacy),
            Some((Reason::MacroBody, "placement:inside_macro_invocation"))
        );

        // InsideDirective
        let dir_off = src.find("#pragma").unwrap() as u64;
        assert_eq!(
            check_placement_admissible(u, main, dir_off, legacy),
            Some((Reason::Directive, "placement:inside_directive"))
        );

        // InsideComment (block comment interior + line comment newline)
        let cmt_off = (src.find("block comment").unwrap() + 2) as u64;
        assert_eq!(
            check_placement_admissible(u, main, cmt_off, legacy),
            Some((Reason::Crossing, "placement:inside_comment"))
        );
        let lcmt_nl = (src.find("// line comment").unwrap() + "// line comment".len()) as u64;
        assert_eq!(
            check_placement_admissible(u, main, lcmt_nl, legacy),
            Some((Reason::Crossing, "placement:inside_comment"))
        );

        // NotMemberBoundary (strictly inside `int after = 1;`)
        let mid_off = src.find("= 1;").unwrap() as u64;
        assert_eq!(
            check_placement_admissible(u, main, mid_off, legacy),
            Some((Reason::Crossing, "placement:not_member_boundary"))
        );

        // UnknownText (past file end)
        let oob_off = (src.len() + 10) as u64;
        assert_eq!(
            check_placement_admissible(u, main, oob_off, legacy),
            Some((Reason::NotPlain, "placement:unknown_text"))
        );

        // Opening mismatch (`ok` placement inside `namespace other`, expected `legacy`)
        let other_off = src.find("int o;").unwrap() as u64;
        assert_eq!(
            check_placement_admissible(u, main, other_off, legacy),
            Some((Reason::Crossing, "placement:opening_mismatch"))
        );

        // Positive control: valid boundary inside `legacy` passes (`None`)
        let ok_off = src.find("int after").unwrap() as u64;
        assert_eq!(check_placement_admissible(u, main, ok_off, legacy), None);
    })
    .unwrap();
}

#[test]
fn rq_placement_opening_spans_files() {
    let part = "int inside_part;\n";
    let main = "namespace legacy {\n#include \"part.h\"\n}\n";
    let tree = Tree::new(
        &common::work_root(),
        "fr6-placement-spans-files",
        &[("part.h", part.as_bytes()), ("a.cpp", main.as_bytes())],
    )
    .unwrap();
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let _ = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |u| {
        let part_file =
            u.sm().file_ids().find(|&f| u.sm().file_name(f).ends_with("part.h")).unwrap();
        let legacy = find_ns_decl(u, "legacy");
        assert_eq!(u.placement_admissible(part_file, 0), Err(PlacementReason::OpeningSpansFiles));
        assert_eq!(
            check_placement_admissible(u, part_file, 0, legacy),
            Some((Reason::IncludeSplit, "placement:opening_spans_files"))
        );
    })
    .unwrap();
}

#[test]
fn rq_placement_reason_table_covers_every_variant() {
    let all = [
        (PlacementReason::NotInUnit, Reason::NotAFile, "placement:not_in_unit"),
        (PlacementReason::NotEditable, Reason::NotOwned, "placement:not_editable"),
        (PlacementReason::MultipleInstances, Reason::IncludeSplit, "placement:multiple_instances"),
        (
            PlacementReason::OutsideIncludeGuard,
            Reason::IncludeSplit,
            "placement:outside_include_guard",
        ),
        (PlacementReason::SkippedGroup, Reason::ConditionalSplit, "placement:skipped_group"),
        (
            PlacementReason::InsideMacroInvocation,
            Reason::MacroBody,
            "placement:inside_macro_invocation",
        ),
        (PlacementReason::InsideDirective, Reason::Directive, "placement:inside_directive"),
        (PlacementReason::InsideComment, Reason::Crossing, "placement:inside_comment"),
        (PlacementReason::NotMemberBoundary, Reason::Crossing, "placement:not_member_boundary"),
        (
            PlacementReason::InsideLinkageOrExport,
            Reason::LinkageBlock,
            "placement:inside_linkage_or_export",
        ),
        (PlacementReason::OpeningSpansFiles, Reason::IncludeSplit, "placement:opening_spans_files"),
        (PlacementReason::UnknownText, Reason::NotPlain, "placement:unknown_text"),
        (PlacementReason::NoRecord, Reason::NotPlain, "placement:no_record"),
    ];
    for (pr, want_reason, want_cause) in all {
        assert_eq!(map_placement_reason(pr), (want_reason, want_cause));
    }
}

// ===========================================================================
// 9. Wraps × Rebuilt Roots (WP-254 OWN-G / `rebuilt_roots_h` / `h_unjudged` +
//    K6a `Wraps::Wired` + `Bindings::opening_class`): permanent variant probes.
// ===========================================================================

fn plan_raw_observer_with_rebuilt(
    tag: &str,
    r: &MigrateRule,
    policy: &str,
    files: &[(&str, &str)],
    which: &str,
    derived: Derived,
) -> Result<(MigratePlan, slip_model::Shard, slip_reduce::fold::FoldOutput, Ownership, Tree), String>
{
    let pairs: Vec<(&str, &[u8])> = files.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), tag, &pairs).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let has_dep = files.iter().any(|(k, _)| k.starts_with("dep/"));
    let has_gen = files.iter().any(|(k, _)| k.starts_with("gen/"));
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: if has_dep { vec![format!("{root_str}/dep").into_bytes()] } else { Vec::new() },
        rebuilt: if has_gen { vec![format!("{root_str}/gen").into_bytes()] } else { Vec::new() },
    };
    let inc = format!("-I{root_str}");
    let dep_inc = format!("-I{root_str}/dep");
    let mut flags = vec![inc];
    if has_dep {
        flags.push(dep_inc);
    }
    let f_refs: Vec<&str> = flags.iter().map(String::as_str).collect();
    let obs = tree.observer(which, "c++20", &f_refs);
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
    let mut store = MemStore(BTreeMap::new());
    let facts = facts.unwrap().unwrap();
    map_shard.facts = Some(publish_facts(&facts, &mut store).unwrap());
    let mem_shards = MemShards(vec![(obs.id, map_shard.to_bytes())]);
    let mem_files = MemFiles(
        files
            .iter()
            .map(|&(k, v)| (format!("{root_str}/{k}").into_bytes(), v.as_bytes().to_vec()))
            .collect(),
    );
    let mut opts = FoldOptions::new(r.clone(), ownership.clone(), Wraps::Wired, derived);
    opts.policy = Policy::parse(policy).unwrap();
    let fold_out = fold(&mem_shards, &store, &mem_files, &mut opts).map_err(|e| e.to_string())?;

    let basis = fold_out.basis.clone();
    let parts = fold_out.parts_bytes.clone();
    let request = slip_model::transform::Transform {
        kind: slip_model::transform::TransformKind::Script,
        ownership: ownership.clone(),
        indivisible: false,
        rename: None,
        script: Some(slip_model::transform::Script {
            id: fold_out.root_digest,
            file: format!("{root_str}/__m__.cc").into_bytes(),
            options: Vec::new(),
            steps: 1,
            bytes: 1,
            depth: 1,
        }),
    };
    let req_id = slip_model::formats::content_id(&request.to_bytes()).unwrap();
    let (obs_c, own_c, r_c) = (obs, ownership.clone(), r.clone());
    let (r1_shard, plan) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let (shard, plan) =
                slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    let sites = Sites::new(unit, &own_c);
                    let fref = |f: FileId| sites.file_ref(f);
                    plan_unit(unit, &r_c, &own_c, req_id, &basis, &parts, &fref, &sp)
                })
                .unwrap();
            (shard, plan.unwrap())
        })
        .unwrap()
        .join()
        .unwrap();
    Ok((plan?, r1_shard, fold_out, ownership, tree))
}

#[test]
fn k6a_wraps_x_rebuilt_root_moving_unit_fails_hm() {
    // 1. Rebuilt file (`--rebuilt gen`) root declaring `gen_m()`, which is also defined
    //    inside an owned mixed root in `a.cpp`:
    //    - Under `Derived::Unwired`, `gen_m()` stays via `S1gGenerated` and IS WRAPPED in
    //      `legacy` inside `a.cpp` while `own_m()` moves to `acme` (`h_violation == 0`).
    //    - Under `Derived::Wired`, `gen_m()` is a mover in an unedited rebuilt root opening
    //      -> `plan_unit` MUST fail closed with `h_violation` via WP-254's `rebuilt_roots_h`!
    let files: &[(&str, &str)] = &[
        ("gen/g.h", "#pragma once\nnamespace legacy {\nint gen_m();\n}\n"),
        (
            "a.cpp",
            "#include \"gen/g.h\"\nnamespace legacy {\ninline int own_m() { return 3; }\nint gen_m() { return 2; }\ninline int own_m2() { return 5; }\n}\n",
        ),
    ];
    let (plan_ok, _, fold_ok, _, _) = plan_raw_observer_with_rebuilt(
        "fr6-rebuilt-ok",
        &rule(),
        "",
        files,
        "a.cpp",
        Derived::Unwired,
    )
    .expect("Derived::Unwired holds gen_m via S1g and wraps gen_m in a.cpp cleanly");
    assert_eq!(h_violation_counter(&plan_ok), 0);
    assert!(!plan_ok.edits.insertions.is_empty(), "expected S1g stayer gen_m wrapped in a.cpp");
    assert_eq!(count_replaces(&plan_ok), 1, "expected rename of owned root only");
    assert!(
        fold_ok
            .stay_set
            .entries
            .iter()
            .any(|e| e.reasons.contains(&slip_model::migrate::StayReason::S1gGenerated)),
        "expected S1gGenerated stay reason on rebuilt root"
    );

    let err_hm = plan_raw_observer_with_rebuilt(
        "fr6-rebuilt-hm-fail",
        &rule(),
        "",
        files,
        "a.cpp",
        Derived::Wired,
    )
    .expect_err("moving unit inside rebuilt root must fail H-M via rebuilt_roots_h");
    assert!(err_hm.contains("h_violation"), "expected h_violation, got: {err_hm}");
    assert!(err_hm.contains("gen_m"), "expected gen_m in h_violation error, got: {err_hm}");

    // 2. Rebuilt-spelled macro opening in an owned file (`OpeningClass::RebuiltRoot`)
    //    declaring `gen_macro_m()`, defined in a sibling owned mixed root in `a.cpp`:
    //    - Under `Derived::Unwired`, `S1gGenerated` holds `gen_macro_m()`, `wrap.rs` skips
    //      the `RebuiltRoot` via `Bindings::opening_class`, and the owned root wraps
    //      `gen_macro_m()` cleanly (`h_violation == 0`).
    //    - Under `Derived::Wired`, `rebuilt_roots_h` fails closed with `h_violation`!
    let macro_files: &[(&str, &str)] = &[
        ("gen/m.h", "#pragma once\n#define REBUILT_OPEN namespace legacy {\n"),
        (
            "a.cpp",
            "#include \"gen/m.h\"\nREBUILT_OPEN\nint gen_macro_m();\n}\n\
             namespace legacy {\ninline int own_m() { return 2; }\nint gen_macro_m() { return 1; }\ninline int own_m2() { return 4; }\n}\n",
        ),
    ];
    let (plan_m_ok, _, _, _, _) = plan_raw_observer_with_rebuilt(
        "fr6-rebuilt-macro-ok",
        &rule(),
        "",
        macro_files,
        "a.cpp",
        Derived::Unwired,
    )
    .expect("rebuilt-macro root stays S1g while sibling owned root wraps gen_macro_m cleanly");
    assert_eq!(h_violation_counter(&plan_m_ok), 0);
    assert_eq!(count_replaces(&plan_m_ok), 1, "only owned root renamed");
    assert!(!plan_m_ok.edits.insertions.is_empty(), "sibling owned root wrapped");

    let err_m_hm = plan_raw_observer_with_rebuilt(
        "fr6-rebuilt-macro-hm-fail",
        &rule(),
        "",
        macro_files,
        "a.cpp",
        Derived::Wired,
    )
    .expect_err("moving unit in rebuilt-macro root must fail H-M via rebuilt_roots_h");
    assert!(err_m_hm.contains("h_violation"), "expected h_violation, got: {err_m_hm}");
    assert!(
        err_m_hm.contains("gen_macro_m"),
        "expected gen_macro_m in h_violation error, got: {err_m_hm}"
    );

    // 3. Unjudged keyless unit inside a rebuilt root alongside a wrapped owned root:
    //    WP-254 T-B2 `rebuilt_roots_h` MUST fail closed with `h_unjudged`!
    let unjudged_files: &[(&str, &str)] = &[
        (
            "gen/u.h",
            "#pragma once\nnamespace legacy {\ntemplate <class T> requires ([] { return true; }()) struct KR {};\n}\n",
        ),
        (
            "a.cpp",
            "#include \"gen/u.h\"\nnamespace legacy {\ninline int own_m() { return 2; }\ninline int own_s() { return 3; }\ninline int own_m2() { return 4; }\n}\n",
        ),
    ];
    let err_unjudged = plan_raw_observer_with_rebuilt(
        "fr6-rebuilt-unjudged",
        &rule(),
        "stay legacy::own_s()\n",
        unjudged_files,
        "a.cpp",
        Derived::Unwired,
    )
    .expect_err("keyless unit in rebuilt root must fail closed with h_unjudged");
    assert!(err_unjudged.contains("h_unjudged"), "expected h_unjudged, got: {err_unjudged}");
}

struct ApplyMap(BTreeMap<Vec<u8>, Vec<u8>>);
impl slip_apply::Files for ApplyMap {
    fn read(&self, path: &[u8]) -> std::io::Result<Vec<u8>> {
        self.0
            .get(path)
            .cloned()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "missing"))
    }
    fn identity(&self, _path: &[u8]) -> std::io::Result<Option<(u64, u64)>> {
        Ok(None)
    }
}

#[test]
fn k6a_wraps_x_stayer_beside_rebuilt_root() {
    // Variant A: non-`#include` stayer wrapped cleanly beside a rebuilt root (`--rebuilt gen`),
    // reduced, applied, and compiled with clang++-19!
    let files_a: &[(&str, &str)] = &[
        (
            "gen/g.h",
            "#pragma once\nnamespace legacy {\ninline int g1() { return 10; }\ninline int g2() { return 20; }\n}\n",
        ),
        (
            "a.cpp",
            "#include \"gen/g.h\"\nnamespace legacy {\ninline int m1() { return 1; }\ninline int s() { return 2; }\ninline int m2() { return 3; }\n}\n",
        ),
    ];
    let (plan_a, mut r1_shard, fold_a, ownership_a, tree_a) = plan_raw_observer_with_rebuilt(
        "fr6-rebuilt-beside-stayer",
        &rule(),
        "stay legacy::s()\n",
        files_a,
        "a.cpp",
        Derived::Unwired,
    )
    .expect("wrapped stayer beside rebuilt root plans cleanly");
    assert_eq!(h_violation_counter(&plan_a), 0);
    assert_eq!(count_replaces(&plan_a), 1);
    assert_eq!(plan_a.edits.insertions.len(), 2, "expected leading + trailing wrap halves");
    for c in &plan_a.edits.claims {
        let p = String::from_utf8_lossy(&plan_a.edits.files[c.file as usize].path);
        assert!(!p.ends_with("gen/g.h"), "rebuilt file must not be claimed: {p}");
    }
    for ins in &plan_a.edits.insertions {
        let p = String::from_utf8_lossy(&plan_a.edits.files[ins.file as usize].path);
        assert!(!p.ends_with("gen/g.h"), "rebuilt file must not receive insertions: {p}");
    }
    let root_str = tree_a.root().to_string_lossy().into_owned();
    let request = slip_model::transform::Transform {
        kind: slip_model::transform::TransformKind::Script,
        ownership: ownership_a,
        indivisible: false,
        rename: None,
        script: Some(slip_model::transform::Script {
            id: fold_a.root_digest,
            file: format!("{root_str}/__m__.cc").into_bytes(),
            options: Vec::new(),
            steps: 1,
            bytes: 1,
            depth: 1,
        }),
    };
    let req_id = slip_model::formats::content_id(&request.to_bytes()).unwrap();
    r1_shard.edits = Some(plan_a.edits.clone());
    r1_shard.pins = plan_a.pins;
    r1_shard.consulted = Some(plan_a.consulted);
    r1_shard.counters = plan_a.counters;
    let scratch = common::work_root().join(format!("fr6-rebuilt-reduce-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let reduced = slip_reduce::reduce(
        &request,
        req_id,
        content_digest(b"fr6-rebuilt-plan"),
        1,
        &MemShards(vec![(r1_shard.observer, r1_shard.to_bytes())]),
        &slip_reduce::Options::new(scratch),
    )
    .unwrap();
    assert_eq!(reduced.edits.state, SetState::Accepted);
    let edit_set_id = slip_model::formats::content_id(&reduced.edits.to_bytes()).unwrap();
    let apply_files = ApplyMap(
        files_a
            .iter()
            .map(|&(k, v)| (format!("{root_str}/{k}").into_bytes(), v.as_bytes().to_vec()))
            .collect(),
    );
    let built = slip_apply::build(&reduced.edits, edit_set_id, &apply_files).unwrap();
    let blobs_by_id: BTreeMap<Digest, &[u8]> =
        built.blobs.iter().map(|(id, b)| (*id, b.as_slice())).collect();
    let a_key = format!("{root_str}/a.cpp").into_bytes();
    let a_entry = built.overlay.files.iter().find(|f| f.path == a_key).expect("a.cpp edited");
    let post_a = String::from_utf8(blobs_by_id[&a_entry.post.content].to_vec()).unwrap();
    assert!(post_a.contains("namespace acme {\ninline int m1()"), "{post_a}");
    assert!(post_a.contains("} namespace legacy {\ninline int s()"), "{post_a}");
    let mut post_map = BTreeMap::new();
    post_map.insert("gen/g.h".to_owned(), files_a[0].1.as_bytes().to_vec());
    post_map.insert("a.cpp".to_owned(), post_a.into_bytes());
    let chk = "#include \"a.cpp\"\ninline int use_all() { return legacy::g1() + legacy::g2() + legacy::s() + acme::m1() + acme::m2(); }\n";
    assert_eq!(clang_check("fr6-rebuilt-beside-stayer-post", &post_map, &[], chk), "ok");

    // Variant B: `#include` stayer beside a rebuilt root (Kiln WP-4223 row 104 interaction):
    // `rebuilt_roots_h` passes on `gen/g.h`, while `#include "inc.h"` refuses `directive`
    // (`placement:inside_directive`) with RA withholding the owned root's rename!
    let files_b: &[(&str, &str)] = &[
        ("gen/g.h", "#pragma once\nnamespace legacy {\ninline int g1() { return 10; }\n}\n"),
        ("inc.h", "inline int inc_s() { return 2; }\n"),
        (
            "a.cpp",
            "#include \"gen/g.h\"\nnamespace legacy {\ninline int m1() { return 1; }\n#include \"inc.h\"\ninline int m2() { return 3; }\n}\n",
        ),
    ];
    let (plan_b, _, _, _, _) = plan_raw_observer_with_rebuilt(
        "fr6-rebuilt-beside-inc-stayer",
        &rule(),
        "stay legacy::inc_s()\n",
        files_b,
        "a.cpp",
        Derived::Unwired,
    )
    .expect("rebuilt_roots_h passes while #include stayer refuses placement:inside_directive");
    assert_eq!(h_violation_counter(&plan_b), 0);
    assert_eq!(count_replaces(&plan_b), 0, "RA withholds owned root rename on InsideDirective");
    assert!(plan_b.edits.insertions.is_empty(), "RA withholds wrap insertions");
    let refuse = plan_b
        .edits
        .claims
        .iter()
        .find(|c| c.stance == Stance::Refuse)
        .expect("expected directive refusal from placement_admissible");
    assert_eq!(refuse.reason, Reason::Directive);
    assert!(refuse.notes.iter().any(|n| {
        n.windows(b"placement:inside_directive".len()).any(|w| w == b"placement:inside_directive")
    }));
}

// ===========================================================================
// 10. WP-249 H/M-gap shapes (4 shapes): every shape wraps cleanly (or refuses
//     with pins + RA when wrapping is blocked) — NEVER silently mis-planned
//     and NEVER an unrecoverable `h_violation` plan error — and compiles,
//     links, and runs with clang-19.
// ===========================================================================

/// Reduces `plan`, applies it to `files`, and returns the full post-image map
/// (unedited files copied verbatim, edited files replaced by their applied post).
fn reduce_and_apply_single(
    tag: &str,
    files: &[(&str, &str)],
    plan: &MigratePlan,
    mut r1_shard: slip_model::Shard,
    fold_out: &slip_reduce::fold::FoldOutput,
    ownership: Ownership,
    tree: &Tree,
) -> BTreeMap<String, String> {
    let root_str = tree.root().to_string_lossy().into_owned();
    let request = slip_model::transform::Transform {
        kind: slip_model::transform::TransformKind::Script,
        ownership,
        indivisible: false,
        rename: None,
        script: Some(slip_model::transform::Script {
            id: fold_out.root_digest,
            file: format!("{root_str}/__m__.cc").into_bytes(),
            options: Vec::new(),
            steps: 1,
            bytes: 1,
            depth: 1,
        }),
    };
    let req_id = slip_model::formats::content_id(&request.to_bytes()).unwrap();
    r1_shard.edits = Some(plan.edits.clone());
    r1_shard.pins.clone_from(&plan.pins);
    r1_shard.consulted = Some(plan.consulted.clone());
    r1_shard.counters.clone_from(&plan.counters);
    let scratch = common::work_root().join(format!("fr6-reduce-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let reduced = slip_reduce::reduce(
        &request,
        req_id,
        content_digest(tag.as_bytes()),
        1,
        &MemShards(vec![(r1_shard.observer, r1_shard.to_bytes())]),
        &slip_reduce::Options::new(scratch),
    )
    .unwrap();
    assert_eq!(reduced.edits.state, SetState::Accepted, "{tag}: expected accepted edit set");
    let edit_set_id = slip_model::formats::content_id(&reduced.edits.to_bytes()).unwrap();
    let apply_files = ApplyMap(
        files
            .iter()
            .map(|&(k, v)| (format!("{root_str}/{k}").into_bytes(), v.as_bytes().to_vec()))
            .collect(),
    );
    let built = slip_apply::build(&reduced.edits, edit_set_id, &apply_files).unwrap();
    let blobs_by_id: BTreeMap<Digest, &[u8]> =
        built.blobs.iter().map(|(id, b)| (*id, b.as_slice())).collect();
    let mut out = BTreeMap::new();
    for &(rel, pre) in files {
        let key = format!("{root_str}/{rel}").into_bytes();
        let text = built.overlay.files.iter().find(|f| f.path == key).map_or_else(
            || pre.to_owned(),
            |e| String::from_utf8(blobs_by_id[&e.post.content].to_vec()).unwrap(),
        );
        out.insert(rel.to_owned(), text);
    }
    out
}

/// Compiles AND links `files` + `driver_cpp` into a real executable with
/// `clang++-19`, runs it, and asserts it exits with `expected_exit`.
fn clang_link_and_run(
    tag: &str,
    files: &BTreeMap<String, String>,
    tu: &str,
    driver_cpp: &str,
    expected_exit: i32,
) {
    let dir = common::work_root().join(format!("fr6-link-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, text) in files {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
    }
    let driver_path = dir.join("__link_driver.cpp");
    std::fs::write(&driver_path, driver_cpp).unwrap();
    let bin_path = dir.join("prog");
    let mut cmd = std::process::Command::new("clang++-19");
    cmd.arg("-std=c++20")
        .arg(format!("-I{}", dir.display()))
        .arg(dir.join(tu))
        .arg(&driver_path)
        .arg("-o")
        .arg(&bin_path);
    let comp = cmd.output().expect("spawn clang++-19");
    assert!(
        comp.status.success(),
        "{tag}: clang++-19 compile+link failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&comp.stdout),
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = std::process::Command::new(&bin_path).output().expect("run linked binary");
    assert_eq!(
        run.status.code(),
        Some(expected_exit),
        "{tag}: linked binary returned {:?}, expected {expected_exit}",
        run.status.code()
    );
}

/// WP-249 H/M-gap Shape 1 (`relocate_fold::own_g_rebuilt_macro_spelled_qualified_definition_stays_s1g`,
/// c01): `api.h` (`namespace legacy { int q(); int mv(); }`) with rebuilt `gen/m.h`
/// spelling `int legacy::q() { return 1; }`. Under K6a, `plan_unit` succeeds with
/// `h_violation == 0`, wraps `api.h` into `legacy { int q(); }` + `acme { int mv(); }`,
/// leaves `gen/m.h` untouched, and the post-image compiles, links, and runs cleanly.
#[test]
fn k6a_hm_gap_shape1_c01_rebuilt_macro_qualified_def_wraps_links_and_runs() {
    let files: &[(&str, &str)] = &[
        ("api.h", "#pragma once\nnamespace legacy { int q(); int mv(); }\n"),
        ("gen/m.h", "#pragma once\n#define DEF_Q int legacy::q() { return 1; }\n"),
        (
            "a.cpp",
            "#include \"api.h\"\n#include \"gen/m.h\"\nDEF_Q\n\
             namespace legacy { int mv() { return 2; } }\n",
        ),
    ];
    let (plan, r1_shard, fold_out, ownership, tree) = plan_raw_observer_with_rebuilt(
        "fr6-hm-gap-c01",
        &rule(),
        "",
        files,
        "a.cpp",
        Derived::Unwired,
    )
    .expect("c01 must plan cleanly without h_violation");
    assert_eq!(h_violation_counter(&plan), 0);
    assert_eq!(count_refusals(&plan), 0);
    let post =
        reduce_and_apply_single("hm-gap-c01", files, &plan, r1_shard, &fold_out, ownership, &tree);
    assert_eq!(post["gen/m.h"], files[1].1, "rebuilt file must be byte-identical");
    let flat_api: String = post["api.h"].chars().filter(|c| !c.is_whitespace()).collect();
    assert!(
        flat_api.contains("namespacelegacy{intq();}namespaceacme{intmv();}"),
        "api.h must wrap q in legacy and move mv to acme:\n{}",
        post["api.h"]
    );
    assert!(post["a.cpp"].contains("namespace acme { int mv()"), "{}", post["a.cpp"]);
    clang_link_and_run(
        "hm-gap-c01",
        &post,
        "a.cpp",
        "#include \"api.h\"\nint main() { return legacy::q() + acme::mv(); }\n",
        3,
    );
}

/// WP-249 H/M-gap Shapes 2 & 3 (`wp254_own_g::own_g_rebuilt_file_opening_named_by_{owned,readonly}_macro_stays_s1g`,
/// d04): `gen/x.h` opens `namespace LNAME { int h2(); }` where `LNAME` is in owned `n.h`
/// or readonly `dep/n.h`, and `a.cpp` defines both `h2()` (stays `S1g`) and `mv()` (moves).
/// Pre-K6a mis-planned `a.cpp` to `namespace acme { int h2() ... int mv() ... }` which
/// compiled and failed to LINK (undefined `legacy::h2()`). Under K6a, `plan_unit` passes
/// with `h_violation == 0`, wraps `a.cpp` into `legacy { h2 }` + `acme { mv }`, and links
/// and runs cleanly. Also verifies a macro-written mixed opening refuses with pins + RA
/// rather than returning an unrecoverable `h_violation` plan error.
#[test]
fn k6a_hm_gap_shapes2_and_3_d04_rebuilt_opening_macro_wraps_links_and_runs() {
    for (tag, mac_file) in [("d04-owned", "n.h"), ("d04-readonly", "dep/n.h")] {
        let mac_text = "#pragma once\n#define LNAME legacy\n";
        let gen_text =
            format!("#pragma once\n#include \"{mac_file}\"\nnamespace LNAME {{ int h2(); }}\n");
        let a_text = "#include \"gen/x.h\"\nnamespace legacy { int h2() { return 1; } int mv() { return 2; } }\n";
        let files: Vec<(&str, &str)> =
            vec![(mac_file, mac_text), ("gen/x.h", &gen_text), ("a.cpp", a_text)];
        let (plan, r1_shard, fold_out, ownership, tree) = plan_raw_observer_with_rebuilt(
            &format!("fr6-hm-gap-{tag}"),
            &rule(),
            "",
            &files,
            "a.cpp",
            Derived::Unwired,
        )
        .unwrap_or_else(|e| panic!("{tag}: plan_unit must succeed without h_violation: {e}"));
        assert_eq!(h_violation_counter(&plan), 0, "{tag}");
        assert_eq!(count_refusals(&plan), 0, "{tag}");
        let post = reduce_and_apply_single(
            &format!("hm-gap-{tag}"),
            &files,
            &plan,
            r1_shard,
            &fold_out,
            ownership,
            &tree,
        );
        assert_eq!(post["gen/x.h"], gen_text, "{tag}: rebuilt gen/x.h must be untouched");
        assert_eq!(post[mac_file], mac_text, "{tag}: {mac_file} must be untouched");
        let flat_a: String = post["a.cpp"].chars().filter(|c| !c.is_whitespace()).collect();
        assert!(
            flat_a.contains("namespacelegacy{inth2(){return1;}}namespaceacme{intmv(){return2;}}"),
            "{tag}: a.cpp must wrap h2 in legacy and move mv to acme:\n{}",
            post["a.cpp"]
        );
        // Real compile + LINK + execute check: proves `legacy::h2()` AND `acme::mv()`
        // both link (pre-K6a failed to link with undefined `legacy::h2()`).
        clang_link_and_run(
            &format!("hm-gap-{tag}"),
            &post,
            "a.cpp",
            "#include \"gen/x.h\"\nnamespace acme { int mv(); }\nint main() { return legacy::h2() + acme::mv(); }\n",
            3,
        );
    }

    // Refusal-with-pins variant: when `a.cpp`'s mixed opening is macro-written so
    // wrapping is blocked, K6a emits a refusal with pins (`macro_body` pinning `mv`)
    // and RA withholds the root rename — NEVER an unrecoverable `h_violation` error.
    let files_ref: &[(&str, &str)] = &[
        ("n.h", "#pragma once\n#define LNAME legacy\n#define OPEN_LEG namespace legacy {\n"),
        ("gen/x.h", "#pragma once\n#include \"n.h\"\nnamespace LNAME { int h2(); }\n"),
        (
            "a.cpp",
            "#include \"gen/x.h\"\nOPEN_LEG int h2() { return 1; } int mv() { return 2; } }\n",
        ),
    ];
    let (plan_ref, _, _, _, _) = plan_raw_observer_with_rebuilt(
        "fr6-hm-gap-d04-macro-refuse",
        &rule(),
        "",
        files_ref,
        "a.cpp",
        Derived::Unwired,
    )
    .expect("macro-written d04 mixed root must refuse with pins, not error h_violation");
    assert_eq!(h_violation_counter(&plan_ref), 0);
    assert_eq!(count_replaces(&plan_ref), 0, "RA must withhold rename on refused d04 root");
    assert!(plan_ref.edits.insertions.is_empty(), "RA must withhold wraps on refused d04 root");
    assert!(
        plan_ref.edits.claims.iter().any(|c| c.stance == Stance::Refuse),
        "expected refusal claim on macro-written d04 root"
    );
    assert!(
        plan_ref.pins.as_deref().is_some_and(|ps| ps.iter().any(|p| !p.pins.is_empty())),
        "refusal must carry pins so the cure loop converges: {:?}",
        plan_ref.pins
    );
}

/// WP-249 H/M-gap Shape 4 (`relocate_refusals::wp250_nested_opening_decision_reopened_cpp17_nested_component`):
/// round 1 refuses `include_split` on `h.h` pinning `legacy::a::b::x()` with RA withholding
/// the second root's rename (so `x` NEVER moves in round 1); round 2 M4-first half-wraps
/// `#include "h.h"` in `legacy` while moving `t()` and `m()` to `acme`, with zero
/// `h_violation`, and compiles, links, and runs cleanly.
#[test]
fn k6a_hm_gap_shape4_wp250_reopened_cpp17_nested_component_wraps_links_and_runs() {
    const H: &str = "namespace a::b {\ninline int x() { return 0; }\n}\n";
    const A: &str = "#include \"h.h\"\n\
        namespace legacy {\nnamespace a { namespace b { inline int t() { return 1; } } }\n}\n\
        namespace legacy {\n#include \"h.h\"\ninline int m() { return 2; }\n}\n";
    const FILES: &[(&str, &str)] = &[("h.h", H), ("a.cpp", A)];

    // Round 1 raw plan check: `include_split` refusal on `h.h` + RA withholds second root's rename.
    let (r1_plan, _) = plan_raw_observer("fr6-hm-gap-wp250-r1", &rule(), "", FILES, None, "a.cpp")
        .expect("wp250 shape must plan cleanly without h_violation");
    assert_eq!(h_violation_counter(&r1_plan), 0);
    assert_eq!(
        count_replaces(&r1_plan),
        1,
        "only the first root (`t`) may rename in round 1; RA withholds the second root"
    );
    assert_eq!(count_refusals(&r1_plan), 1);

    // Full cure loop: converges in 2 rounds, M4-first wraps `#include "h.h"` in `legacy`,
    // and links + executes cleanly.
    let (rounds, _) = cure_loop_with(&rule(), "fr6-hm-gap-wp250-loop", "", FILES, None);
    assert_eq!(rounds.len(), 2);
    assert_eq!(
        rounds[0].rendered_refusals,
        BTreeSet::from(["refuse(include_split) h.h:1:1 pin legacy::a::b::x()".to_owned()])
    );
    assert!(rounds[1].rendered_refusals.is_empty());
    let post_map: BTreeMap<String, String> = rounds[1]
        .actual_post
        .iter()
        .map(|(k, v)| (k.clone(), String::from_utf8(v.clone()).unwrap()))
        .collect();
    assert_eq!(post_map["h.h"], H);
    assert!(
        post_map["a.cpp"]
            .contains("namespace legacy {\n#include \"h.h\"\n} namespace acme {\ninline int m()"),
        "{}",
        post_map["a.cpp"]
    );
    clang_link_and_run(
        "hm-gap-wp250",
        &post_map,
        "a.cpp",
        "namespace legacy { namespace a { namespace b { int x(); } } }\n\
         namespace acme { namespace a { namespace b { int t(); } } int m(); }\n\
         #include \"a.cpp\"\n\
         int main() { return legacy::a::b::x() + acme::a::b::t() + acme::m(); }\n",
        3,
    );
}
