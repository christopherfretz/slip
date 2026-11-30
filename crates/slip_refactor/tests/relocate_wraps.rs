//! End-to-end and unit tests for M4-M1b wraps, runs of stayers, the shared
//! wrap & header-copy routine, owned-macro full wraps, and §5.3 wrap refusals
//! (WP-194; `docs/design/09-namespace-migration.md` §5.1–§5.5, §9.3, §11.2;
//! `docs/design/08-transform-api-v1.md` §4.9).

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use common::migrate_driver::{
    CaseResult, cases_for_package, parse_index, run_case, run_inline_case,
};
use slip_kiln::ParseOptions;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::tree::Tree;
use slip_model::Phase;
use slip_model::edits::{Piece, Side};
use slip_model::editset::SetState;
use slip_model::migrate::MigrateRule;
use slip_refactor::relocate::{
    ChainOpening, FileCondMap, WRAP_CLOSE_RANK, WRAP_REOPEN_RANK, WrapPlan, WrapTarget, plan_wrap,
    plan_wrap_member,
};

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
/// `clang++-19 -std=c++20 -fsyntax-only`.
fn assert_post_compiles_cxx20(tag: &str, post_files: &BTreeMap<String, Vec<u8>>) {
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
        cmd.arg(root.join(rel));
        let out = cmd.output().expect("clang++-19 must be installed");
        assert!(
            out.status.success(),
            "{tag}: clang++-19 failed on {rel}:\n--- source ---\n{}\n--- stderr ---\n{}",
            String::from_utf8_lossy(&post_files[rel]),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// Runs EVERY case `tests/transform/migrate/INDEX.md` assigns to `M4-M1b`.
#[test]
fn driver_runs_all_m4_m1b_cases() {
    let fixtures_dir = fixtures_root();
    let index_path = fixtures_dir.join("INDEX.md");
    let entries = parse_index(&index_path).unwrap();
    let m1b_cases = cases_for_package(&index_path, "M4-M1b").unwrap();
    assert!(!m1b_cases.is_empty(), "INDEX.md must list M4-M1b cases");

    let mut full_pass = Vec::new();
    let mut r3_only = Vec::new();
    let mut multi_pkg = Vec::new();
    let mut failures = Vec::new();

    for case in &m1b_cases {
        let entry = entries.iter().find(|e| &e.case == case).unwrap();
        let is_exclusive_m1b = entry.packages.iter().all(|p| p == "M4-M1b" || p == "M4-M1a");
        let res = run_case(&fixtures_dir.join(case)).unwrap();
        if !is_exclusive_m1b {
            multi_pkg.push((case.clone(), entry.packages.clone(), res.summary()));
            continue;
        }
        if res.passed {
            full_pass.push(case.clone());
        } else {
            let r3_ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                assert_matches_except_r3_qualifiers(&res);
            }))
            .is_ok();
            if r3_ok {
                r3_only.push(case.clone());
            } else {
                let mut detail = format!("=== {case} ===\n{}\n", res.summary());
                for f in &res.file_diffs {
                    detail.push_str(&format!(
                        "--- {} expected ---\n{}\n--- {} actual ---\n{}\n",
                        f.rel_path,
                        String::from_utf8_lossy(&f.expected),
                        f.rel_path,
                        String::from_utf8_lossy(&f.actual),
                    ));
                }
                failures.push(detail);
            }
        }
    }

    eprintln!("M4-M1b full pass ({}): {full_pass:?}", full_pass.len());
    eprintln!("M4-M1b R3-qualifier-only ({}): {r3_only:?}", r3_only.len());
    for (c, pkgs, s) in &multi_pkg {
        eprintln!("M4-M1b multi-pkg {c} ({pkgs:?}): {s}");
    }
    assert!(
        failures.is_empty(),
        "M4-M1b failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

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
        plan_wrap_member(
            unit,
            stayer_decl,
            root_ns,
            &[b"acme".to_vec()],
            &[b"legacy".to_vec()],
            vec![slip_model::Digest([0xAA; 32])],
            true,
        )
    })
    .unwrap();
    match res.unwrap().unwrap() {
        WrapPlan::Wrap { leading, trailing, .. } => {
            let lead = leading.expect("middle member needs leading half");
            let trail = trailing.expect("middle member needs trailing half");
            assert_eq!(lead.side, Side::Before);
            assert_eq!(lead.rank, WRAP_REOPEN_RANK);
            assert_eq!(trail.side, Side::After);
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
                    owned_macro: false,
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
            subjects: vec![slip_model::Digest([0x11; 32]), slip_model::Digest([0x22; 32])],
        };
        let cond = FileCondMap::build(unit, main);
        let plan = plan_wrap(
            unit,
            &chain,
            &target,
            &[b"acme".to_vec()],
            &[b"legacy".to_vec()],
            true,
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
    assert!(
        lead_text.contains("} } namespace legacy { namespace inner {"),
        "got: {lead_text:?}"
    );
    assert!(
        trail_text.contains("} } namespace acme { namespace inner {"),
        "got: {trail_text:?}"
    );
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
