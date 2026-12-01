//! End-to-end, direct-routine, and adversarial variant tests for M4-M1b wraps,
//! runs of stayers, the shared header-copy routine, owned-macro full wraps,
//! atomic wrap groups, and §5.3 wrap refusals (WP-194;
//! `docs/design/09-namespace-migration.md` §5.1–§5.5, §8, §9.3, §11.2–§11.3;
//! `docs/design/08-transform-api-v1.md` §4.9).

#![allow(clippy::too_many_lines)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use common::migrate_driver::{
    CaseResult, cases_for_package, parse_index, run_case, run_inline_case,
};
use slip_kiln::ParseOptions;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::source::FileId;
use slip_kiln::sites::Sites;
use slip_kiln::tree::Tree;
use slip_model::edits::{GroupMember, InsertClaim, InsertStance, Piece, Reason, Side, tiers};
use slip_model::editset::{Cause, SetState};
use slip_model::hash::content_digest;
use slip_model::keys::RuleTable;
use slip_model::migrate::{BASIS_EXT_NS_WRAP_META, MigrateRule, Policy, consult_root_ext_key};
use slip_model::transform::{Ownership, Script, Transform, TransformKind};
use slip_model::{Digest, FileRef, Phase, Shard};
use slip_reduce::fold::{BlobStore, FileSource, FoldOptions, fold};
use slip_reduce::{Options as ReduceOptions, Shards, reduce};
use slip_refactor::relocate::{
    BlobSink, ChainOpening, EmptyBlocks, FileCondMap, NameComponent, OpeningWriter,
    WRAP_CLOSE_RANK, WRAP_REOPEN_RANK, WrapPlan, WrapTarget, digest_options,
    extract_facts_from_digest, plan_unit, plan_wrap, plan_wrap_member, publish_facts,
};

/// The unkeyed one-component name `n`.
fn nm(n: &[u8]) -> Vec<NameComponent> {
    vec![NameComponent { text: n.to_vec(), key: None }]
}

/// Ownership of a test tree: everything owned but `dep/`.
fn own_of(tree: &Tree) -> Ownership {
    let root = tree.root().to_string_lossy().into_owned();
    Ownership {
        owned: vec![root.as_bytes().to_vec()],
        readonly: vec![format!("{root}/dep").into_bytes()],
        rebuilt: Vec::new(),
    }
}

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

fn fixtures_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/transform/migrate")
}

/// Checks that every diff between `actual_post` and `expected_post` is strictly
/// an external `legacy::` -> `acme::` qualifier line (WP-195 R3), while every
/// namespace header and wrap line matches `post/` byte-for-byte.
fn assert_matches_except_r3_qualifiers(res: &CaseResult) {
    assert_eq!(
        res.rendered_refusals, res.expected_refusals,
        "{}: refusals differ: actual={:?} expected={:?}",
        res.case, res.rendered_refusals, res.expected_refusals
    );
    let set = res.edit_set.as_ref().expect("case produced an edit set");
    assert_eq!(set.state, SetState::Accepted, "{}: expected Accepted", res.case);
    for diff in &res.file_diffs {
        let act = String::from_utf8_lossy(&diff.actual);
        let exp = String::from_utf8_lossy(&diff.expected);
        let act_lines: Vec<&str> = act.lines().collect();
        let exp_lines: Vec<&str> = exp.lines().collect();
        assert_eq!(
            act_lines.len(),
            exp_lines.len(),
            "{} ({}): line count differs (actual={}, expected={})\n--- expected ---\n{exp}\n--- actual ---\n{act}",
            res.case,
            diff.rel_path,
            act_lines.len(),
            exp_lines.len(),
        );
        for (i, (a, e)) in act_lines.iter().zip(exp_lines.iter()).enumerate() {
            if a == e {
                continue;
            }
            let a_sub = a.replace("legacy::", "acme::");
            assert_eq!(
                a_sub,
                *e,
                "{} ({}:{}): non-R3 diff:\n  actual:   {a:?}\n  expected: {e:?}",
                res.case,
                diff.rel_path,
                i + 1,
            );
        }
    }
}

/// Verifies that every `.cpp` TU in `post_files` compiles cleanly under
/// `clang++-19 -std=c++20 -fsyntax-only` (with optional extra compiler flags).
fn assert_post_compiles_cxx20_with(
    tag: &str,
    post_files: &BTreeMap<String, Vec<u8>>,
    extra_flags: &[&str],
) {
    let pairs: Vec<(&str, &[u8])> =
        post_files.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let tree = Tree::new(&common::work_root(), tag, &pairs).unwrap();
    let root = tree.root();
    let inc = format!("-I{}", root.display());
    let dep_inc = format!("-I{}/dep", root.display());
    let has_dep = post_files.keys().any(|k| k.starts_with("dep/"));
    for rel in post_files.keys() {
        if !std::path::Path::new(rel).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("cpp"))
            || rel.starts_with("dep/")
        {
            continue;
        }
        let mut cmd = std::process::Command::new("clang++-19");
        cmd.args(["-std=c++20", "-fsyntax-only", &inc]);
        if has_dep {
            cmd.arg(&dep_inc);
        }
        cmd.args(extra_flags);
        cmd.arg(root.join(rel));
        let out = cmd.output().expect("clang++-19 must be installed");
        assert!(
            out.status.success(),
            "{tag}: clang++-19 failed on {rel} (flags={extra_flags:?}):\n--- source ---\n{}\n--- stderr ---\n{}",
            String::from_utf8_lossy(&post_files[rel]),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

fn assert_post_compiles_cxx20(tag: &str, post_files: &BTreeMap<String, Vec<u8>>) {
    assert_post_compiles_cxx20_with(tag, post_files, &[]);
}

// ---------------------------------------------------------------------------
// 1. All 28 `INDEX.md` M4-M1b fixtures end-to-end

#[test]
fn driver_runs_all_m4_m1b_cases() {
    let fixtures_dir = fixtures_root();
    let index_path = fixtures_dir.join("INDEX.md");
    let entries = parse_index(&index_path).unwrap();
    let m1b_cases = cases_for_package(&index_path, "M4-M1b").unwrap();
    assert_eq!(m1b_cases.len(), 28, "expected 28 M4-M1b cases in INDEX.md");

    let mut full_pass = Vec::new();
    let mut r3_only = Vec::new();

    for case in &m1b_cases {
        let entry = entries.iter().find(|e| &e.case == case).unwrap();
        let is_exclusive_m1b = entry.packages.iter().all(|p| p == "M4-M1b" || p == "M4-M1a");
        let res = run_case(&fixtures_dir.join(case)).unwrap();
        if !is_exclusive_m1b {
            // Verify M4-M1b's own wrap lines on the 2 multi-package fixtures!
            let actual_a = std::str::from_utf8(&res.actual_post["a.cpp"]).unwrap();
            match case.as_str() {
                "hazard-07-dep-template-specialisation" => {
                    assert!(
                        actual_a.contains(
                            "namespace acme {\nstruct Mine {};\n} namespace legacy {\ntemplate <>\nstruct Traits<Mine> {\n  static constexpr int v = 7;\n};\n} namespace acme {\n"
                        ),
                        "hazard-07 wrap mismatch:\n{actual_a}"
                    );
                }
                "new-root-already-used" => {
                    // S5 clash stay (`legacy::clash`) belongs to M4-R1b; without M4-R1b
                    // the block renames cleanly as AllMovers without refusing.
                    assert!(
                        actual_a.contains("namespace acme {\nconstexpr int clash(int x)"),
                        "new-root-already-used unexpected output:\n{actual_a}"
                    );
                }
                other => panic!("unexpected multi-package M4-M1b case: {other}"),
            }
            continue;
        }
        if res.passed {
            full_pass.push(case.clone());
            if res.expected_state == "verified" {
                assert_post_compiles_cxx20(&format!("m1b-pass-{case}"), &res.actual_post);
            }
        } else {
            assert_matches_except_r3_qualifiers(&res);
            r3_only.push(case.clone());
        }
    }

    assert_eq!(
        full_pass,
        vec![
            "move-all-stayers-with-skipped-group-before",
            "move-all-stayers-with-skipped-group-after",
            "move-inline-reopening-refused",
            "move-inline-mismatch-refused",
            "move-mixed-expansion-refused",
            "move-mixed-declaration-refused",
            "move-include-split-refused",
            "move-conditional-split-refused",
            "move-linkage-block-refused",
            "shape-inline_ns",
        ]
    );
    assert_eq!(
        r3_only,
        vec![
            "move-two-observers-agree",
            "move-stayer-middle",
            "move-stayer-first-no-empty-block",
            "move-stayer-last",
            "move-run-of-two",
            "move-run-broken-by-if",
            "move-run-broken-by-include",
            "move-nested-chain-wrap",
            "move-nested-form-one-brace",
            "move-deep-first-full-wrap",
            "move-attribute-repeated",
            "move-inline-repeated",
            "move-member-with-ifndef-ok",
            "move-macro-invocation-member",
            "move-readonly-include-wrapped",
            "hazard-11-inline-anon-extern-c",
        ]
    );
}

// ---------------------------------------------------------------------------
// 2. Required direct routine & owned-macro tests (`docs/wp/WP-194.md`)

#[test]
fn wrap_routine_one_member() {
    // Calls `plan_wrap_member` directly (matching `08` §4.9 `reopen(member, namespace_name)`).
    let src = concat!(
        "namespace legacy {\n",
        "int mover1() { return 1; }\n",
        "int stayer() { return 2; }\n",
        "int mover2() { return 3; }\n",
        "}\n",
    );
    let tree =
        Tree::new(&common::work_root(), "wrap-routine-one-member", &[("a.cpp", src.as_bytes())])
            .unwrap();
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let (_, res) = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |unit| {
        let ast = unit.ast();
        let root_ns = ast
            .decls
            .ids()
            .find(|&d| {
                ast.decls.get(d).kind() == DeclKind::Namespace
                    && slip_digest::display_name(ast, d) == "legacy"
            })
            .unwrap();
        let stayer_decl = ast
            .decls
            .members(root_ns)
            .find(|&d| slip_digest::display_name(ast, d) == "legacy::stayer()")
            .unwrap();
        let own = own_of(&tree);
        let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
        plan_wrap_member(
            unit,
            stayer_decl,
            root_ns,
            &own,
            &sp,
            &nm(b"acme"),
            &nm(b"legacy"),
            vec![Digest([0xAA; 32])],
            EmptyBlocks::Avoid,
        )
    })
    .unwrap();
    match res.unwrap().unwrap() {
        WrapPlan::Wrap { leading, trailing, .. } => {
            let lead = leading.expect("middle member needs leading half");
            let trail = trailing.expect("middle member needs trailing half");
            assert_eq!(lead.side, Side::Before);
            assert_eq!(lead.rank, 1);
            assert_eq!(lead.rank, WRAP_REOPEN_RANK);
            assert_eq!(trail.side, Side::After);
            assert_eq!(trail.rank, 0);
            assert_eq!(trail.rank, WRAP_CLOSE_RANK);
            assert!(
                lead.pieces
                    .iter()
                    .any(|p| matches!(p, Piece::Identifier { text, .. } if text == b"legacy"))
            );
            assert!(
                trail
                    .pieces
                    .iter()
                    .any(|p| matches!(p, Piece::Identifier { text, .. } if text == b"acme"))
            );
        }
        WrapPlan::Refuse { reason, .. } => panic!("unexpected refusal: {reason:?}"),
    }

    // Also verify `08` §4.9 rule 4: calling `plan_wrap_member` on a member inside
    // `extern "C" { ... }` refuses with `Reason::LinkageBlock`!
    let src_lk = concat!(
        "namespace legacy {\n",
        "extern \"C\" {\n",
        "int s() { return 1; }\n",
        "int m() { return 2; }\n",
        "}\n",
        "}\n",
    );
    let tree_lk = Tree::new(
        &common::work_root(),
        "wrap-routine-one-member-linkage",
        &[("a.cpp", src_lk.as_bytes())],
    )
    .unwrap();
    let obs_lk = tree_lk.observer("a.cpp", "c++20", &[]);
    let mut opts_lk = ParseOptions::default();
    opts_lk.pp_record = true;
    opts_lk.written = true;
    let (_, res_lk) = slip_kiln::parse_observer_with(&obs_lk, Phase::Map, 0, opts_lk, |unit| {
        let ast = unit.ast();
        let root_ns = ast
            .decls
            .ids()
            .find(|&d| {
                ast.decls.get(d).kind() == DeclKind::Namespace
                    && slip_digest::display_name(ast, d) == "legacy"
            })
            .unwrap();
        let lk = ast
            .decls
            .members(root_ns)
            .find(|&d| ast.decls.get(d).kind() == DeclKind::LinkageSpec)
            .unwrap();
        let s_decl = ast
            .decls
            .members(lk)
            .find(|&d| slip_digest::display_name(ast, d).ends_with("s()"))
            .unwrap();
        let own = own_of(&tree_lk);
        let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
        plan_wrap_member(
            unit,
            s_decl,
            root_ns,
            &own,
            &sp,
            &nm(b"acme"),
            &nm(b"legacy"),
            vec![Digest([0xBB; 32])],
            EmptyBlocks::Avoid,
        )
    })
    .unwrap();
    match res_lk.unwrap().unwrap() {
        WrapPlan::Refuse { reason, .. } => assert_eq!(reason, Reason::LinkageBlock),
        WrapPlan::Wrap { .. } => panic!("expected LinkageBlock refusal for member in extern \"C\""),
    }
}

#[test]
fn wrap_routine_run() {
    // Calls `plan_wrap` directly on a 2-member stayer run inside a nested chain.
    let src = concat!(
        "namespace legacy {\n",
        "namespace inner {\n",
        "int m1() { return 1; }\n",
        "int s1() { return 2; }\n",
        "int s2() { return 3; }\n",
        "int m2() { return 4; }\n",
        "}\n",
        "}\n",
    );
    let tree =
        Tree::new(&common::work_root(), "wrap-routine-run", &[("a.cpp", src.as_bytes())]).unwrap();
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let (_, res) = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |unit| {
        let ast = unit.ast();
        let sm = unit.sm();
        let main = unit.main_file().unwrap();
        let root_ns = ast
            .decls
            .ids()
            .find(|&d| {
                ast.decls.get(d).kind() == DeclKind::Namespace
                    && slip_digest::display_name(ast, d) == "legacy"
            })
            .unwrap();
        let inner_ns = ast
            .decls
            .ids()
            .find(|&d| {
                ast.decls.get(d).kind() == DeclKind::Namespace
                    && slip_digest::display_name(ast, d) == "legacy::inner"
            })
            .unwrap();
        let chain: Vec<_> = [root_ns, inner_ns]
            .iter()
            .enumerate()
            .map(|(i, &d)| {
                let ext = ast.decl_extents.get(d).unwrap();
                let (_, open_lo, open_hi) = sm.editable_file_range(ext.full).unwrap();
                let (_, body_lo, body_hi) = sm.editable_file_range(ext.body).unwrap();
                ChainOpening {
                    decl: d,
                    root_name_decl: (i == 0).then_some(d),
                    file: main,
                    open_offset: u64::from(open_lo),
                    body_lo: u64::from(body_lo) + 1,
                    body_hi: u64::from(body_hi) - 1,
                    close_offset: u64::from(open_hi),
                    writer: OpeningWriter::File,
                }
            })
            .collect();
        let s1 = ast
            .decls
            .members(inner_ns)
            .find(|&d| slip_digest::display_name(ast, d) == "legacy::inner::s1()")
            .unwrap();
        let s2 = ast
            .decls
            .members(inner_ns)
            .find(|&d| slip_digest::display_name(ast, d) == "legacy::inner::s2()")
            .unwrap();
        let (_, s1_lo, _) = sm.editable_file_range(ast.decl_extents.get(s1).unwrap().full).unwrap();
        let (_, _, s2_hi) = sm.editable_file_range(ast.decl_extents.get(s2).unwrap().full).unwrap();
        let target = WrapTarget {
            lo: u64::from(s1_lo),
            hi: u64::from(s2_hi),
            is_include: false,
            subjects: vec![Digest([0x11; 32]), Digest([0x22; 32])],
        };
        let cond = FileCondMap::build(unit, main);
        let plan = plan_wrap(
            unit,
            &chain,
            &target,
            &nm(b"acme"),
            &nm(b"legacy"),
            EmptyBlocks::RootOnly,
            &cond,
        )?;
        match plan {
            WrapPlan::Wrap { leading, trailing, .. } => {
                let lead = leading.expect("nested run needs leading half");
                let trail = trailing.expect("nested run needs trailing half");
                let render = |pieces: &[Piece]| -> String {
                    pieces
                        .iter()
                        .map(|p| match p {
                            Piece::Literal(b) | Piece::Identifier { text: b, .. } => {
                                String::from_utf8_lossy(b).into_owned()
                            }
                            Piece::Copy(pl) => {
                                sm.text(main)[pl.lo as usize..pl.hi as usize].to_owned()
                            }
                            _ => String::new(),
                        })
                        .collect()
                };
                Ok((render(&lead.pieces), render(&trail.pieces)))
            }
            WrapPlan::Refuse { reason, .. } => Err(format!("unexpected refusal: {reason:?}")),
        }
    })
    .unwrap();
    let (lead_text, trail_text) = res.unwrap().unwrap();
    assert!(lead_text.contains("} } namespace legacy { namespace inner {"), "got: {lead_text:?}");
    assert!(trail_text.contains("} } namespace acme { namespace inner {"), "got: {trail_text:?}");
}

#[test]
fn wrap_owned_macro_block_full_wrap() {
    // 09 §9.3 row 1 (`s13`): owned `#define BEGIN_NS namespace legacy {` with a mixed block.
    // Macro body is renamed to `acme` (`tiers::T2`), and the stayer gets a FULL wrap at
    // tier 0 in the expanding file (M4 omissions disabled because `{` is in the macro).
    let res = run_inline_case(
        "wrap-owned-macro-s13",
        rule(),
        "stay legacy::s()",
        &[
            ("ns.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n"),
            (
                "a.cpp",
                "#include \"ns.h\"\nBEGIN_NS\nint s() { return 1; }\nint m() { return 2; }\nEND_NS\n",
            ),
        ],
        &[
            ("ns.h", "#pragma once\n#define BEGIN_NS namespace acme {\n#define END_NS }\n"),
            (
                "a.cpp",
                "#include \"ns.h\"\nBEGIN_NS\n} namespace legacy {\nint s() { return 1; }\n} namespace acme {\nint m() { return 2; }\nEND_NS\n",
            ),
        ],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.state, SetState::Accepted);
    assert_eq!(set.edits.len(), 1);
    assert_eq!(set.insertions.edits.len(), 2, "must emit BOTH halves (no M4 omission)");
    assert_post_compiles_cxx20("wrap-owned-macro-s13-cxx20", &res.actual_post);
}

// ---------------------------------------------------------------------------
// 3. Adversarial variant probes (non-zz; every accepted post-image compiled
//    with `clang++-19 -std=c++20`)

#[test]
fn adv_m3_m4_combined_comments_directives_chains_and_multi_to() {
    // V1: Stayer-first + stayer-middle + stayer-last in ONE block:
    //     M4 omits leading on first, full wrap on middle, M4 omits trailing on last!
    let r_v1 = run_inline_case(
        "adv-v1-first-mid-last",
        rule(),
        "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\n",
        &[(
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "int s1() { return 1; }\n",
                "int m1() { return 2; }\n",
                "int s2() { return 3; }\n",
                "int m2() { return 4; }\n",
                "int s3() { return 5; }\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "int s1() { return 1; }\n",
                "} namespace acme {\n",
                "int m1() { return 2; }\n",
                "} namespace legacy {\n",
                "int s2() { return 3; }\n",
                "} namespace acme {\n",
                "int m2() { return 4; }\n",
                "} namespace legacy {\n",
                "int s3() { return 5; }\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v1.passed, "{}", r_v1.summary());
    assert_post_compiles_cxx20("adv-v1-cxx20", &r_v1.actual_post);

    // V2: Comments between `{` and first stayer AND between last stayer and `}` ->
    //     M4 STILL omits leading and trailing halves cleanly.
    let r_v2 = run_inline_case(
        "adv-v2-m4-comments",
        rule(),
        "stay legacy::s1()\nstay legacy::s2()\n",
        &[(
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "// leading comment\n",
                "/* block comment */\n",
                "int s1() { return 1; }\n",
                "int m() { return 2; }\n",
                "int s2() { return 3; }\n",
                "// trailing comment\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "// leading comment\n",
                "/* block comment */\n",
                "int s1() { return 1; }\n",
                "} namespace acme {\n",
                "int m() { return 2; }\n",
                "} namespace legacy {\n",
                "int s2() { return 3; }\n",
                "// trailing comment\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v2.passed, "{}", r_v2.summary());
    assert_post_compiles_cxx20("adv-v2-cxx20", &r_v2.actual_post);

    // V3: `#define` directive between `{` and first stayer -> M4 MUST NOT omit leading!
    //     `#define` directive between last stayer and `}` -> M4 MUST NOT omit trailing!
    let r_v3 = run_inline_case(
        "adv-v3-m4-blocked-by-define",
        rule(),
        "stay legacy::s1()\nstay legacy::s2()\n",
        &[(
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "#define ONE 1\n",
                "int s1() { return ONE; }\n",
                "int m() { return 2; }\n",
                "int s2() { return 3; }\n",
                "#define TWO 2\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "namespace acme {\n",
                "#define ONE 1\n",
                "} namespace legacy {\n",
                "int s1() { return ONE; }\n",
                "} namespace acme {\n",
                "int m() { return 2; }\n",
                "} namespace legacy {\n",
                "int s2() { return 3; }\n",
                "} namespace acme {\n",
                "#define TWO 2\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v3.passed, "{}", r_v3.summary());
    assert_post_compiles_cxx20("adv-v3-cxx20", &r_v3.actual_post);

    // V3b: `#define MID 1` between two consecutive stayers breaks the run
    //      (kills `is_only_ws_and_comments` gap check mutant in `fold.rs`).
    let r_v3b = run_inline_case(
        "adv-v3b-run-broken-by-define",
        rule(),
        "stay legacy::s1()\nstay legacy::s2()\n",
        &[(
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "int m1() { return 0; }\n",
                "int s1() { return 1; }\n",
                "#define MID 2\n",
                "int s2() { return MID; }\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "namespace acme {\n",
                "int m1() { return 0; }\n",
                "} namespace legacy {\n",
                "int s1() { return 1; }\n",
                "} namespace acme {\n",
                "#define MID 2\n",
                "} namespace legacy {\n",
                "int s2() { return MID; }\n",
                "} namespace acme {\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v3b.passed, "{}", r_v3b.summary());
    assert_post_compiles_cxx20("adv-v3b-cxx20", &r_v3b.actual_post);

    // V4: Nested opening with stayer FIRST and stayer LAST -> M4 MUST NOT omit below root!
    let r_v4 = run_inline_case(
        "adv-v4-nested-no-m4",
        rule(),
        "stay legacy::inner::s1()\nstay legacy::inner::s2()\n",
        &[(
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "namespace inner {\n",
                "int s1() { return 1; }\n",
                "int m() { return 2; }\n",
                "int s2() { return 3; }\n",
                "}\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "namespace acme {\n",
                "namespace inner {\n",
                "} } namespace legacy { namespace inner {\n",
                "int s1() { return 1; }\n",
                "} } namespace acme { namespace inner {\n",
                "int m() { return 2; }\n",
                "} } namespace legacy { namespace inner {\n",
                "int s2() { return 3; }\n",
                "} } namespace acme { namespace inner {\n",
                "}\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v4.passed, "{}", r_v4.summary());
    assert_post_compiles_cxx20("adv-v4-cxx20", &r_v4.actual_post);

    // V5: 3-level nested chain `legacy -> a -> b` (3 closing braces `} } }`).
    let r_v5 = run_inline_case(
        "adv-v5-three-level-chain",
        rule(),
        "stay legacy::a::b::s()\n",
        &[(
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "namespace a {\n",
                "namespace b {\n",
                "int m1() { return 1; }\n",
                "int s() { return 2; }\n",
                "int m2() { return 3; }\n",
                "}\n",
                "}\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "namespace acme {\n",
                "namespace a {\n",
                "namespace b {\n",
                "int m1() { return 1; }\n",
                "} } } namespace legacy { namespace a { namespace b {\n",
                "int s() { return 2; }\n",
                "} } } namespace acme { namespace a { namespace b {\n",
                "int m2() { return 3; }\n",
                "}\n",
                "}\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v5.passed, "{}", r_v5.summary());
    assert_post_compiles_cxx20("adv-v5-cxx20", &r_v5.actual_post);

    // V6: Mixed nested-form + nested opening `namespace legacy::a { namespace b { ... } }` (2 braces!).
    let r_v6 = run_inline_case(
        "adv-v6-nested-form-plus-inner",
        rule(),
        "stay legacy::a::b::s()\n",
        &[(
            "a.cpp",
            concat!(
                "namespace legacy::a {\n",
                "namespace b {\n",
                "int m1() { return 1; }\n",
                "int s() { return 2; }\n",
                "int m2() { return 3; }\n",
                "}\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "namespace acme::a {\n",
                "namespace b {\n",
                "int m1() { return 1; }\n",
                "} } namespace legacy::a { namespace b {\n",
                "int s() { return 2; }\n",
                "} } namespace acme::a { namespace b {\n",
                "int m2() { return 3; }\n",
                "}\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v6.passed, "{}", r_v6.summary());
    assert_post_compiles_cxx20("adv-v6-cxx20", &r_v6.actual_post);

    // V7: Multi-component `--to acme::v2` mixed block wrap!
    let r_v7 = run_inline_case(
        "adv-v7-multi-component-to",
        MigrateRule::parse("legacy", "acme::v2").unwrap(),
        "stay legacy::s()\n",
        &[(
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "int m1() { return 1; }\n",
                "int s() { return 2; }\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "namespace acme::v2 {\n",
                "int m1() { return 1; }\n",
                "} namespace legacy {\n",
                "int s() { return 2; }\n",
                "} namespace acme::v2 {\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v7.passed, "{}", r_v7.summary());
    assert_post_compiles_cxx20("adv-v7-cxx20", &r_v7.actual_post);
}

#[test]
fn adv_header_copies_attributes_inline_and_macros() {
    // V8: GNU `__attribute__((visibility("default")))` on root AND nested opening.
    let r_v8 = run_inline_case(
        "adv-v8-gnu-attr",
        rule(),
        "stay legacy::inner::s()\n",
        &[(
            "a.cpp",
            concat!(
                "namespace legacy __attribute__((visibility(\"default\"))) {\n",
                "namespace inner __attribute__((visibility(\"default\"))) {\n",
                "int m1() { return 1; }\n",
                "int s() { return 2; }\n",
                "int m2() { return 3; }\n",
                "}\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "namespace acme __attribute__((visibility(\"default\"))) {\n",
                "namespace inner __attribute__((visibility(\"default\"))) {\n",
                "int m1() { return 1; }\n",
                "} } namespace legacy __attribute__((visibility(\"default\"))) { namespace inner __attribute__((visibility(\"default\"))) {\n",
                "int s() { return 2; }\n",
                "} } namespace acme __attribute__((visibility(\"default\"))) { namespace inner __attribute__((visibility(\"default\"))) {\n",
                "int m2() { return 3; }\n",
                "}\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v8.passed, "{}", r_v8.summary());
    assert_post_compiles_cxx20("adv-v8-cxx20", &r_v8.actual_post);

    // V9: Macro attribute `#define VIS __attribute__((visibility("default")))` preserved verbatim.
    let r_v9 = run_inline_case(
        "adv-v9-macro-attr",
        rule(),
        "stay legacy::s()\n",
        &[(
            "a.cpp",
            concat!(
                "#define VIS __attribute__((visibility(\"default\")))\n",
                "namespace legacy VIS {\n",
                "int m1() { return 1; }\n",
                "int s() { return 2; }\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "#define VIS __attribute__((visibility(\"default\")))\n",
                "namespace acme VIS {\n",
                "int m1() { return 1; }\n",
                "} namespace legacy VIS {\n",
                "int s() { return 2; }\n",
                "} namespace acme VIS {\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v9.passed, "{}", r_v9.summary());
    assert_post_compiles_cxx20("adv-v9-cxx20", &r_v9.actual_post);

    // V10: Nested-form `namespace legacy::inline v1 {` preserved on reopen!
    let r_v10 = run_inline_case(
        "adv-v10-nested-form-inline",
        rule(),
        "stay legacy::v1::s()\n",
        &[(
            "a.cpp",
            concat!(
                "namespace legacy::inline v1 {\n",
                "int m1() { return 1; }\n",
                "int s() { return 2; }\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "namespace acme::inline v1 {\n",
                "int m1() { return 1; }\n",
                "} namespace legacy::inline v1 {\n",
                "int s() { return 2; }\n",
                "} namespace acme::inline v1 {\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v10.passed, "{}", r_v10.summary());
    assert_post_compiles_cxx20("adv-v10-cxx20", &r_v10.actual_post);

    // V11: Multi-line attributed header `namespace\n[[gnu::visibility("default")]]\nlegacy {`.
    let r_v11 = run_inline_case(
        "adv-v11-multiline-attr-header",
        rule(),
        "stay legacy::s()\n",
        &[(
            "a.cpp",
            concat!(
                "namespace\n",
                "[[gnu::visibility(\"default\")]]\n",
                "legacy {\n",
                "int m1() { return 1; }\n",
                "int s() { return 2; }\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "namespace\n",
                "[[gnu::visibility(\"default\")]]\n",
                "acme {\n",
                "int m1() { return 1; }\n",
                "} namespace\n",
                "[[gnu::visibility(\"default\")]]\n",
                "legacy {\n",
                "int s() { return 2; }\n",
                "} namespace\n",
                "[[gnu::visibility(\"default\")]]\n",
                "acme {\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v11.passed, "{}", r_v11.summary());
    assert_post_compiles_cxx20("adv-v11-cxx20", &r_v11.actual_post);
}

#[test]
fn adv_includes_at_member_level() {
    // V12: Angle-bracket `#include <list.def>` + consecutive all-stayer `#include`s
    //      wrapped separately (never merged into one run) + M4 omission when `#include` is last.
    let r_v12 = run_inline_case(
        "adv-v12-angle-and-consecutive-includes",
        rule(),
        "stay legacy::os()\n",
        &[
            ("dep/list.def", "inline int d1() { return 1; }\n"),
            ("stayers.def", "inline int os() { return 2; }\n"),
            (
                "a.cpp",
                concat!(
                    "namespace legacy {\n",
                    "inline int m() { return 0; }\n",
                    "#include <list.def>\n",
                    "#include \"stayers.def\"\n",
                    "}\n",
                ),
            ),
        ],
        &[(
            "a.cpp",
            concat!(
                "namespace acme {\n",
                "inline int m() { return 0; }\n",
                "} namespace legacy {\n",
                "#include <list.def>\n",
                "} namespace acme {\n",
                "} namespace legacy {\n",
                "#include \"stayers.def\"\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v12.passed, "{}", r_v12.summary());
    assert_post_compiles_cxx20("adv-v12-cxx20", &r_v12.actual_post);

    // V12b: Direct `plan_wrap` check on `#include <list.def> // trailing comment\n`:
    //       verifies `wrap.rs` binds `token` to `>` and `at` to the next line's start
    //       per `spec/edits.md` §4.2 (note: `slip_apply::compose::check_directives` on
    //       157dc7091 currently rejects trailing comments on directive lines; reported for
    //       WP-174 FR11).
    let src_v12b = concat!(
        "namespace legacy {\n",
        "inline int m() { return 0; }\n",
        "#include <list.def> // trailing comment\n",
        "inline int m2() { return 2; }\n",
        "}\n",
    );
    let tree_v12b = Tree::new(
        &common::work_root(),
        "adv-v12b-include-comment",
        &[("dep/list.def", b"inline int d1() { return 1; }\n"), ("a.cpp", src_v12b.as_bytes())],
    )
    .unwrap();
    let dep_inc = format!("-I{}/dep", tree_v12b.root().display());
    let obs_v12b = tree_v12b.observer("a.cpp", "c++20", &[dep_inc.as_str()]);
    let mut opts_v12b = ParseOptions::default();
    opts_v12b.pp_record = true;
    opts_v12b.written = true;
    let (_, res_v12b) = slip_kiln::parse_observer_with(&obs_v12b, Phase::Map, 0, opts_v12b, |u| {
        let ast = u.ast();
        let sm = u.sm();
        let main = u.main_file().unwrap();
        let root_ns = ast
            .decls
            .ids()
            .find(|&d| {
                ast.decls.get(d).kind() == DeclKind::Namespace
                    && slip_digest::display_name(ast, d) == "legacy"
            })
            .unwrap();
        let ext = ast.decl_extents.get(root_ns).unwrap();
        let (_, open_lo, open_hi) = sm.editable_file_range(ext.full).unwrap();
        let (_, body_lo, body_hi) = sm.editable_file_range(ext.body).unwrap();
        let chain = vec![ChainOpening {
            decl: root_ns,
            root_name_decl: Some(root_ns),
            file: main,
            open_offset: u64::from(open_lo),
            body_lo: u64::from(body_lo) + 1,
            body_hi: u64::from(body_hi) - 1,
            close_offset: u64::from(open_hi),
            writer: OpeningWriter::File,
        }];
        let inc_lo = src_v12b.find("#include <list.def>").unwrap() as u64;
        let inc_hi = inc_lo + "#include <list.def>".len() as u64;
        let target = WrapTarget {
            lo: inc_lo,
            hi: inc_hi,
            is_include: true,
            subjects: vec![Digest([0x33; 32])],
        };
        let cond = FileCondMap::build(u, main);
        plan_wrap(u, &chain, &target, &nm(b"acme"), &nm(b"legacy"), EmptyBlocks::RootOnly, &cond)
    })
    .unwrap();
    match res_v12b.unwrap().unwrap() {
        WrapPlan::Wrap { trailing: Some(t), .. } => {
            let expected_gt = src_v12b.find("> //").unwrap() as u64;
            let expected_next = src_v12b.find("inline int m2").unwrap() as u64;
            assert_eq!((t.token.lo, t.token.hi), (expected_gt, expected_gt + 1));
            assert_eq!(t.at, expected_next);
        }
        other => panic!("expected Wrap with trailing half, got {other:?}"),
    }

    // V13: `#include` first after `{` (M4 omits leading half!) + owned all-mover `#include`
    //      between two stayers breaks the run.
    let r_v13 = run_inline_case(
        "adv-v13-include-first-and-mover-include",
        rule(),
        "stay legacy::s2()\n",
        &[
            ("dep/s1.def", "inline int s1() { return 1; }\n"),
            ("movers.def", "inline int mv() { return 2; }\n"),
            (
                "a.cpp",
                concat!(
                    "namespace legacy {\n",
                    "#include \"dep/s1.def\"\n",
                    "#include \"movers.def\"\n",
                    "inline int s2() { return 3; }\n",
                    "}\n",
                ),
            ),
        ],
        &[(
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "#include \"dep/s1.def\"\n",
                "} namespace acme {\n",
                "#include \"movers.def\"\n",
                "} namespace legacy {\n",
                "inline int s2() { return 3; }\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v13.passed, "{}", r_v13.summary());
    assert_post_compiles_cxx20("adv-v13-cxx20", &r_v13.actual_post);
}

#[test]
fn adv_macro_members_crossing_and_owned_macro_blocks() {
    // V14: Whole macro invocation with args + whole macro declaring 2 stayers wrapped at tier 0!
    let r_v14 = run_inline_case(
        "adv-v14-whole-macro-args-and-two-stayers",
        rule(),
        "stay legacy::s1()\nstay legacy::s2()\nstay legacy::s3()\n",
        &[(
            "a.cpp",
            concat!(
                "#define DEF(N, V) int N() { return V; }\n",
                "#define TWO() int s2() { return 2; } int s3() { return 3; }\n",
                "namespace legacy {\n",
                "int m1() { return 0; }\n",
                "DEF(s1, 1)\n",
                "TWO()\n",
                "int m2() { return 4; }\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "#define DEF(N, V) int N() { return V; }\n",
                "#define TWO() int s2() { return 2; } int s3() { return 3; }\n",
                "namespace acme {\n",
                "int m1() { return 0; }\n",
                "} namespace legacy {\n",
                "DEF(s1, 1)\n",
                "TWO()\n",
                "} namespace acme {\n",
                "int m2() { return 4; }\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v14.passed, "{}", r_v14.summary());
    assert_post_compiles_cxx20("adv-v14-cxx20", &r_v14.actual_post);

    // V15a: Crossing stayer (macro emits preceding token AND starts stayer, which ends
    //       in the file) -> refuses `crossing`, pinning movers!
    let r_crossing = run_inline_case(
        "adv-v15a-crossing-stayer",
        rule(),
        "stay legacy::s()\n",
        &[(
            "a.cpp",
            concat!(
                "#define START_S static_assert(true); int s() {\n",
                "namespace legacy {\n",
                "int m1() { return 1; }\n",
                "START_S return 2; }\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        &[],
        "refused",
        &["refuse(crossing) a.cpp:4:1 pin legacy::m1(), legacy::m2()"],
        None,
    )
    .unwrap();
    assert!(r_crossing.passed, "{}", r_crossing.summary());

    // V15b: Partial macro body (stayer + extra non-unit token in same macro) ->
    //       refuses `macro_body`, pinning movers!
    let r_partial_macro = run_inline_case(
        "adv-v15b-partial-macro-body",
        rule(),
        "stay legacy::s()\n",
        &[(
            "a.cpp",
            concat!(
                "#define EXTRA() int s() { return 1; } static_assert(true);\n",
                "namespace legacy {\n",
                "int m1() { return 1; }\n",
                "EXTRA()\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        &[],
        "refused",
        &["refuse(macro_body) a.cpp:4:1 pin legacy::m1(), legacy::m2()"],
        None,
    )
    .unwrap();
    assert!(r_partial_macro.passed, "{}", r_partial_macro.summary());

    // V16: Owned-macro `BEGIN_NS` across TWO observers where `a.cpp` moves and `b.cpp`
    //      has a NESTED namespace `namespace inner { int s(); }` that stays!
    let r_v16 = run_inline_case(
        "adv-v16-owned-macro-two-obs-nested",
        rule(),
        "stay legacy::inner::s()\n",
        &[
            ("ns.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n"),
            ("a.cpp", "#include \"ns.h\"\nBEGIN_NS\nint m() { return 1; }\nEND_NS\n"),
            (
                "b.cpp",
                "#include \"ns.h\"\nBEGIN_NS\nnamespace inner {\nint s() { return 2; }\n}\nEND_NS\n",
            ),
        ],
        &[
            ("ns.h", "#pragma once\n#define BEGIN_NS namespace acme {\n#define END_NS }\n"),
            (
                "b.cpp",
                concat!(
                    "#include \"ns.h\"\n",
                    "BEGIN_NS\n",
                    "namespace inner {\n",
                    "} } namespace legacy { namespace inner {\n",
                    "int s() { return 2; }\n",
                    "} } namespace acme { namespace inner {\n",
                    "}\n",
                    "END_NS\n",
                ),
            ),
        ],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v16.passed, "{}", r_v16.summary());
    assert_post_compiles_cxx20("adv-v16-cxx20", &r_v16.actual_post);

    // V17: Owned-macro `BEGIN_NS` where EVERY expansion is AllStayers -> votes `keep`,
    //      no wraps, `ns.h` untouched!
    let r_v17 = run_inline_case(
        "adv-v17-owned-macro-all-stayers",
        rule(),
        "stay legacy::s1()\nstay legacy::s2()\n",
        &[
            ("ns.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n"),
            ("a.cpp", "#include \"ns.h\"\nBEGIN_NS\nint s1() { return 1; }\nEND_NS\n"),
            ("b.cpp", "#include \"ns.h\"\nBEGIN_NS\nint s2() { return 2; }\nEND_NS\n"),
        ],
        &[],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v17.passed, "{}", r_v17.summary());
    assert_post_compiles_cxx20("adv-v17-cxx20", &r_v17.actual_post);

    // V18: Owned-macro `BEGIN_NS` where an `AllStayers` expansion CANNOT be wrapped
    //      (`conditional_split` stayer) -> refuses cleanly (`09` §9.3 row 1), pinning
    //      the other expansion's mover (`relocate_wraps_fr1` runs the cure).
    let r_v18 = run_inline_case(
        "adv-v18-owned-macro-unwrappable-stayer",
        rule(),
        "stay legacy::s()\n",
        &[
            ("ns.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n"),
            ("a.cpp", "#include \"ns.h\"\nBEGIN_NS\nint m() { return 1; }\nEND_NS\n"),
            (
                "b.cpp",
                concat!(
                    "#include \"ns.h\"\n",
                    "BEGIN_NS\n",
                    "#if 1\n",
                    "int s() {\n",
                    "#else\n",
                    "int other() {\n",
                    "#endif\n",
                    "  return 2;\n",
                    "}\n",
                    "END_NS\n",
                ),
            ),
        ],
        &[],
        "refused",
        // WP-194 FR1 (ruling 3): the refusal pins the movers that make the macro
        // rename (from the basis), so pinning them cures it.
        &["refuse(conditional_split) b.cpp:4:1 pin legacy::m()"],
        None,
    )
    .unwrap();
    assert!(r_v18.passed, "{}", r_v18.summary());
}

#[test]
fn adv_conditionals_and_multi_observer() {
    // V19: Stayer starting in `#if 1` and ending in `#if 1` (two DIFFERENT `#if` blocks) ->
    //      refuses `conditional_split` pinning movers!
    let r_v19 = run_inline_case(
        "adv-v19-cond-split-two-ifs",
        rule(),
        "stay legacy::s()\n",
        &[(
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "int m() { return 1; }\n",
                "#if 1\n",
                "int s() {\n",
                "#endif\n",
                "#if 1\n",
                "  return 2;\n",
                "}\n",
                "#endif\n",
                "}\n",
            ),
        )],
        &[],
        "refused",
        &["refuse(conditional_split) a.cpp:4:1 pin legacy::m()"],
        None,
    )
    .unwrap();
    assert!(r_v19.passed, "{}", r_v19.summary());

    // V20: Two observers with `-DA` vs `-DB` on a shared header: both observers agree
    //      on all shared bytes and post-image compiles cleanly in BOTH configs!
    let shared_h = concat!(
        "#pragma once\n",
        "namespace legacy {\n",
        "inline int m1() { return 1; }\n",
        "#ifdef A\n",
        "inline int sa() { return 2; }\n",
        "#else\n",
        "inline int sb() { return 3; }\n",
        "#endif\n",
        "inline int m2() { return 4; }\n",
        "}\n",
    );
    let post_h = concat!(
        "#pragma once\n",
        "namespace acme {\n",
        "inline int m1() { return 1; }\n",
        "#ifdef A\n",
        "} namespace legacy {\n",
        "inline int sa() { return 2; }\n",
        "} namespace acme {\n",
        "#else\n",
        "} namespace legacy {\n",
        "inline int sb() { return 3; }\n",
        "} namespace acme {\n",
        "#endif\n",
        "inline int m2() { return 4; }\n",
        "}\n",
    );
    let obs_ab: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("a.cpp", &["-DB"])];
    let r_v20 = run_inline_case(
        "adv-v20-two-config-shared-header",
        rule(),
        "stay legacy::sa()\nstay legacy::sb()\n",
        &[("h.h", shared_h), ("a.cpp", "#include \"h.h\"\n")],
        &[("h.h", post_h)],
        "verified",
        &[],
        Some(obs_ab),
    )
    .unwrap();
    assert!(r_v20.passed, "{}", r_v20.summary());
    assert_post_compiles_cxx20_with("adv-v20-A", &r_v20.actual_post, &["-DA"]);
    assert_post_compiles_cxx20_with("adv-v20-B", &r_v20.actual_post, &["-DB"]);
}

#[test]
fn adv_inline_refusals_cross_observer_and_variants() {
    // V21: Cross-observer `inline_mismatch` (kind-40 root basis extension!):
    //      Observer 1 (`a.cpp`) declares `acme::inline namespace v1 {}`;
    //      Observer 2 (`b.cpp`) does NOT include `acme` at all, only `legacy::namespace v1 { int m(); }`!
    let r_v21 = run_inline_case(
        "adv-v21-cross-obs-inline-mismatch",
        rule(),
        "",
        &[
            ("a.cpp", "namespace acme { inline namespace v1 { int r() { return 1; } } }\n"),
            ("b.cpp", "namespace legacy {\nnamespace v1 {\nint m() { return 2; }\n}\n}\n"),
        ],
        &[],
        "refused",
        &["refuse(inline_mismatch) b.cpp:2:1 pin legacy::v1::m()"],
        None,
    )
    .unwrap();
    assert!(r_v21.passed, "{}", r_v21.summary());

    // V22: Cross-observer reverse `inline_mismatch`:
    //      Observer 1 (`a.cpp`) declares non-inline `acme::namespace v1 {}`;
    //      Observer 2 (`b.cpp`) declares `legacy::inline namespace v1 { int m(); }`!
    let r_v22 = run_inline_case(
        "adv-v22-cross-obs-reverse-inline-mismatch",
        rule(),
        "",
        &[
            ("a.cpp", "namespace acme { namespace v1 { int r() { return 1; } } }\n"),
            ("b.cpp", "namespace legacy {\ninline namespace v1 {\nint m() { return 2; }\n}\n}\n"),
        ],
        &[],
        "refused",
        &["refuse(inline_mismatch) b.cpp:2:1 pin legacy::v1::m()"],
        None,
    )
    .unwrap();
    assert!(r_v22.passed, "{}", r_v22.summary());

    // V23: Cross-observer `inline_reopening`:
    //      Observer 1 (`a.cpp`) includes `dep/ro.h` with `inline namespace v1 {}`;
    //      Observer 2 (`b.cpp`) reopens `namespace v1` without `inline`!
    let r_v23 = run_inline_case(
        "adv-v23-cross-obs-inline-reopening",
        rule(),
        "",
        &[
            ("dep/ro.h", "#pragma once\nnamespace legacy { inline namespace v1 { int dep(); } }\n"),
            ("a.cpp", "#include \"dep/ro.h\"\n"),
            ("b.cpp", "namespace legacy {\nnamespace v1 {\nint m() { return 2; }\n}\n}\n"),
        ],
        &[],
        "refused",
        &["refuse(inline_reopening) b.cpp:2:1 pin legacy::v1::m()"],
        None,
    )
    .unwrap();
    assert!(r_v23.passed, "{}", r_v23.summary());

    // V24: Nested-form reopening without `inline` (`namespace legacy::v1 {`) -> `inline_reopening`!
    let r_v24 = run_inline_case(
        "adv-v24-nested-form-inline-reopening",
        rule(),
        "",
        &[
            ("dep/ro.h", "#pragma once\nnamespace legacy { inline namespace v1 { int dep(); } }\n"),
            ("a.cpp", "#include \"dep/ro.h\"\nnamespace legacy::v1 {\nint m() { return 1; }\n}\n"),
        ],
        &[],
        "refused",
        &["refuse(inline_mismatch) a.cpp:2:1 pin legacy::v1::m()"],
        None,
    )
    .unwrap();
    assert!(r_v24.passed, "{}", r_v24.summary());

    // V25: Reopening WITH `inline` keyword (`inline namespace v1 {`). Valid C++,
    // but since WP-194 fix round 5 (ruling 1) Slip cannot see the keyword: an
    // extension of an inline namespace may omit it, and Kiln's records do not say
    // which it did (WP-3850). Refused `inline_mismatch`, cause
    // `kiln/written-inline` (an over-refusal until WP-3850), nothing written.
    let r_v25 = run_inline_case(
        "adv-v25-inline-reopening-with-keyword-ok",
        rule(),
        "",
        &[
            ("dep/ro.h", "#pragma once\nnamespace legacy { inline namespace v1 { int dep(); } }\n"),
            (
                "a.cpp",
                "#include \"dep/ro.h\"\nnamespace legacy {\ninline namespace v1 {\nint m() { return 1; }\n}\n}\n",
            ),
        ],
        &[],
        "refused",
        &["refuse(inline_mismatch) a.cpp:3:1 pin legacy::v1::m()"],
        None,
    )
    .unwrap();
    assert!(r_v25.passed, "{}", r_v25.summary());

    // V26: `AllStayers` non-inline reopening of an inline namespace -> NOT refused (stays untouched)!
    let r_v26 = run_inline_case(
        "adv-v26-all-stayers-inline-reopening-ok",
        rule(),
        "stay legacy::v1::s()\n",
        &[
            ("dep/ro.h", "#pragma once\nnamespace legacy { inline namespace v1 { int dep(); } }\n"),
            (
                "a.cpp",
                "#include \"dep/ro.h\"\nnamespace legacy {\nnamespace v1 {\nint s() { return 1; }\n}\n}\n",
            ),
        ],
        &[],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v26.passed, "{}", r_v26.summary());
    assert_post_compiles_cxx20("adv-v26-cxx20", &r_v26.actual_post);
}

#[test]
fn adv_multi_declarator_and_linkage_blocks() {
    // V27: Multi-declarator all-stayers (`int s1 = 1, s2 = 2;`) -> wrapped cleanly!
    let r_v27 = run_inline_case(
        "adv-v27-multi-decl-all-stayers",
        rule(),
        "stay legacy::s1\nstay legacy::s2\n",
        &[(
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "int m1 = 0;\n",
                "int s1 = 1, s2 = 2;\n",
                "int m2 = 3;\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "namespace acme {\n",
                "int m1 = 0;\n",
                "} namespace legacy {\n",
                "int s1 = 1, s2 = 2;\n",
                "} namespace acme {\n",
                "int m2 = 3;\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v27.passed, "{}", r_v27.summary());
    assert_post_compiles_cxx20("adv-v27-cxx20", &r_v27.actual_post);

    // V28: `extern "C"` all-stayers block wrapped cleanly as one unit!
    let r_v28 = run_inline_case(
        "adv-v28-extern-c-all-stayers",
        rule(),
        "stay legacy::cs1()\nstay legacy::cs2()\n",
        &[(
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "int m1() { return 0; }\n",
                "extern \"C\" {\n",
                "int cs1() { return 1; }\n",
                "int cs2() { return 2; }\n",
                "}\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        &[(
            "a.cpp",
            concat!(
                "namespace acme {\n",
                "int m1() { return 0; }\n",
                "} namespace legacy {\n",
                "extern \"C\" {\n",
                "int cs1() { return 1; }\n",
                "int cs2() { return 2; }\n",
                "}\n",
                "} namespace acme {\n",
                "int m2() { return 3; }\n",
                "}\n",
            ),
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_v28.passed, "{}", r_v28.summary());
    assert_post_compiles_cxx20("adv-v28-cxx20", &r_v28.actual_post);
}

// ---------------------------------------------------------------------------
// 4. Atomic `insert_groups` + `consult_root_ext_key(40)` verification

#[derive(Default)]
struct MemStore {
    blobs: BTreeMap<Digest, Vec<u8>>,
}

impl BlobSink for MemStore {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.blobs.contains_key(id))
    }
    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        self.blobs.insert(*id, bytes.to_vec());
        Ok(())
    }
}

impl BlobStore for MemStore {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        Ok(self.blobs.get(id).cloned())
    }
}

impl slip_model::migrate::BasisPartLoader for MemStore {
    fn load_part(&self, id: &Digest) -> Result<Vec<u8>, String> {
        self.blobs.get(id).cloned().ok_or_else(|| format!("missing basis part {id}"))
    }
}

struct MemFiles(BTreeMap<Vec<u8>, Vec<u8>>);

impl FileSource for MemFiles {
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(path).cloned())
    }
}

struct VecShards(Vec<(Digest, Vec<u8>)>);

impl Shards for VecShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.0[index].1.clone()))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.0[index].0
    }
}

#[test]
fn adv_atomic_insert_group_and_consulted_kind40() {
    // V29: Verify BOTH halves of a 2-half wrap share one atomic `insert_groups` entry
    // in shard section 38 AND in `EditSet` (`indivisible: false`), AND that contesting
    // one half rejects the OTHER half via `Cause::Group` (kills WP-194 mutation #5:
    // "A wrap half without its group")! Also verifies `consult_root_ext_key(40)` is
    // recorded in shard section 41 (`consulted`)!
    let src = concat!(
        "namespace legacy {\n",
        "int m1() { return 1; }\n",
        "int s() { return 2; }\n",
        "int m2() { return 3; }\n",
        "}\n",
    );
    let tree =
        Tree::new(&common::work_root(), "adv-v29-atomic-group", &[("a.cpp", src.as_bytes())])
            .unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let mut store = MemStore::default();
    let a_path = format!("{root_str}/a.cpp").into_bytes();
    let files = MemFiles(BTreeMap::from([(a_path.clone(), src.as_bytes().to_vec())]));

    // Round 0: extract facts & fold.
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let (mut r0_shard, r0_facts) = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |u| {
        let sp = |f: FileId| u.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
        let rules = RuleTable::new(vec![rule().to_key_rule()]).unwrap();
        let ro = slip_digest::ReadOnlyFiles::new(Some(&ownership), u.sm(), &sp);
        let input = slip_digest::Input {
            ast: u.ast(),
            sm: u.sm(),
            subject_path: &sp,
            inclusions: u.inclusions(),
        };
        let d_out = slip_digest::digest(&input, &digest_options(&rules, &ro));
        extract_facts_from_digest(u, &d_out, &rule(), &ownership, &sp)
    })
    .unwrap();
    r0_shard.facts = Some(publish_facts(&r0_facts.unwrap().unwrap(), &mut store).unwrap());
    let mut fold_opts = FoldOptions::new(rule());
    fold_opts.policy = Policy::parse("stay legacy::s()\n").unwrap();
    let fold_out =
        fold(&VecShards(vec![(obs.id, r0_shard.to_bytes())]), &store, &files, &mut fold_opts)
            .unwrap();
    for (id, bytes) in &fold_out.parts_bytes {
        store.blobs.insert(*id, bytes.clone());
    }

    let request = Transform {
        kind: TransformKind::Script,
        ownership: ownership.clone(),
        indivisible: false,
        rename: None,
        script: Some(Script {
            id: fold_out.root_digest,
            file: format!("{root_str}/__m__.cc").into_bytes(),
            options: Vec::new(),
            steps: 1,
            bytes: 1,
            depth: 1,
        }),
    };
    let req_id = slip_model::formats::content_id(&request.to_bytes()).unwrap();

    // Round 1: plan under basis.
    let mut opts1 = ParseOptions::default();
    opts1.pp_record = true;
    opts1.written = true;
    let (mut r1_shard, plan) = slip_kiln::parse_observer_with(&obs, Phase::Map, 1, opts1, |u| {
        let sp = |f: FileId| u.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
        let sites = Sites::new(u, &ownership);
        let files_cb = |f: FileId| -> Option<FileRef> { sites.file_ref(f) };
        plan_unit(u, &rule(), &ownership, req_id, &fold_out.basis, &store, &files_cb, &sp)
    })
    .unwrap();
    let plan = plan.unwrap().unwrap();
    assert_eq!(plan.edits.insertions.len(), 2, "must emit 2 wrap halves");
    assert_eq!(
        plan.edits.insert_groups,
        vec![vec![GroupMember::Insert(0), GroupMember::Insert(1)]],
        "both halves must share one atomic insert_group in shard section 38"
    );
    let expected_k40 = consult_root_ext_key(BASIS_EXT_NS_WRAP_META);
    assert!(
        plan.consulted.keys.contains(&expected_k40),
        "consult_root_ext_key(40) must be recorded in shard section 41"
    );

    r1_shard.edits = Some(plan.edits.clone());
    r1_shard.pins = plan.pins;
    r1_shard.consulted = Some(plan.consulted);
    r1_shard.counters = plan.counters;
    let r1_bytes = r1_shard.to_bytes();
    assert_eq!(Shard::from_bytes(&r1_bytes).unwrap(), r1_shard);

    // Reduce with `indivisible: false` -> `EditSet.insertions.groups` preserves the atomic group!
    let plan_id = content_digest(b"adv-v29-atomic-group");
    let scratch = common::work_root().join(format!("v29-reduce-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let reduced = reduce(
        &request,
        req_id,
        plan_id,
        1,
        &VecShards(vec![(obs.id, r1_bytes.clone())]),
        &ReduceOptions::new(scratch.clone()),
    )
    .unwrap();
    assert_eq!(reduced.edits.state, SetState::Accepted);
    assert_eq!(
        reduced.edits.insertions.groups,
        vec![vec![GroupMember::Insert(0), GroupMember::Insert(1)]],
        "EditSet must carry the 2-half atomic group when indivisible=false"
    );

    // Now add a second shard that contests ONLY the trailing half (Insert(1)) with a
    // Refuse claim at the same insertion site -> group atomicity MUST reject BOTH halves!
    let mut bad_shard = r1_shard.clone();
    bad_shard.observer = Digest([0xEE; 32]);
    let mut bad_edits = plan.edits.clone();
    let trail_ins = &plan.edits.insertions[1];
    bad_edits.insertions = vec![InsertClaim {
        file: trail_ins.file,
        at: trail_ins.at,
        side: trail_ins.side,
        rank: trail_ins.rank,
        token: None,
        stance: InsertStance::Refuse,
        pieces: Vec::new(),
        reason: Reason::MacroBody,
        subjects: trail_ins.subjects.clone(),
        tiers: tiers::T0,
        macro_site: None,
        notes: Vec::new(),
        votes: 1,
    }];
    bad_edits.insert_groups.clear();
    bad_edits.normalise();
    bad_shard.edits = Some(bad_edits);
    bad_shard.consulted = None; // non-migration synthetic contesting shard
    let bad_bytes = bad_shard.to_bytes();

    let scratch2 = common::work_root().join(format!("v29-reduce2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch2);
    std::fs::create_dir_all(&scratch2).unwrap();
    let reduced2 = reduce(
        &request,
        req_id,
        plan_id,
        1,
        &VecShards(vec![(obs.id, r1_bytes), (bad_shard.observer, bad_bytes)]),
        &ReduceOptions::new(scratch2.clone()),
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(&scratch);
    let _ = std::fs::remove_dir_all(&scratch2);
    assert!(
        reduced2.edits.insertions.edits.is_empty(),
        "rejecting one wrap half MUST reject the other half via group atomicity! got: {:?}",
        reduced2.edits.insertions.edits
    );
    let causes: BTreeSet<Cause> =
        reduced2.edits.insertions.refusals.iter().map(|r| r.cause).collect();
    assert!(
        causes.contains(&Cause::WithGroup),
        "other half must be rejected with Cause::WithGroup; got causes={causes:?}"
    );
}
