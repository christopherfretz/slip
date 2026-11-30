//! WP-195 (M4-R1a): requalification rule engine — ordinary lookup (R1–R4, R7,
//! R8, R12, `keep` votes, dependent interim R9) and end-to-end case driver
//! verification (`docs/wp/WP-195.md`, `docs/design/09-namespace-migration.md`
//! §6, §8, §9.1–§9.2, §11.2–§11.3, §17.4).

mod common;

use std::collections::BTreeSet;
use std::process::Command;

use common::migrate_driver::{CaseResult, cases_for_package, migrate_fixtures_dir, run_case};
use slip_kiln::tree::Tree;
use slip_model::editset::SetState;

/// Cases assigned to `M4-R1a` in `INDEX.md` whose post-image ALSO requires
/// M4-M1b (WP-194) stayer wraps (`} namespace legacy { ... } namespace acme {`).
const WAITING_FOR_WRAPS: &[&str] =
    &["shape-s06-partial-spec", "hazard-07-dep-template-specialisation"];

fn assert_clang_compiles_post(res: &CaseResult, std: &str) {
    let pairs: Vec<(&str, &[u8])> =
        res.actual_post.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let tree = Tree::new(&common::work_root(), &format!("clang-{}", res.case), &pairs)
        .expect("create clang check tree");
    let root = tree.root();
    let mut tus: Vec<&String> =
        res.actual_post.keys().filter(|k| k.ends_with(".cpp") && !k.starts_with("dep/")).collect();
    tus.sort();
    for tu in tus {
        let mut cmd = Command::new("clang++-19");
        cmd.arg(format!("-std={std}")).arg("-fsyntax-only").arg("-I").arg(root).arg(root.join(tu));
        if res.actual_post.keys().any(|k| k.starts_with("dep/")) {
            cmd.arg("-I").arg(root.join("dep"));
        }
        let out = cmd.output().expect("invoke clang++-19");
        assert!(
            out.status.success(),
            "{}: clang++-19 -std={std} failed on post-image {tu}:\n{}",
            res.case,
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn m4_r1a_all_index_cases() {
    let dir = migrate_fixtures_dir();
    let index = dir.join("INDEX.md");
    let mut cases = cases_for_package(&index, "M4-R1a").unwrap();
    cases.sort();
    assert!(!cases.is_empty());

    let waiting: BTreeSet<&str> = WAITING_FOR_WRAPS.iter().copied().collect();
    let mut failures = Vec::new();
    for case in &cases {
        let res = run_case(&dir.join(case)).unwrap();
        if waiting.contains(case.as_str()) {
            // Must NOT fail fold, must be Accepted, and every diff line must be
            // strictly the missing M4-M1b wrap braces (all requalification edits
            // in `actual_post` must already match `expected_post`!).
            let set = res.edit_set.as_ref().expect("edit_set present");
            if set.state != SetState::Accepted || !res.rendered_refusals.is_empty() {
                failures.push(format!("{case} [waiting M4-M1b]: {}", res.summary()));
                continue;
            }
            for diff in &res.file_diffs {
                let act = String::from_utf8_lossy(&diff.actual);
                let exp = String::from_utf8_lossy(&diff.expected);
                let strip_wraps = |s: &str| -> Vec<String> {
                    s.lines()
                        .filter(|l| {
                            let t = l.trim();
                            t != "} namespace legacy {" && t != "} namespace acme {"
                        })
                        .map(str::to_owned)
                        .collect()
                };
                if strip_wraps(&act) != strip_wraps(&exp) {
                    failures.push(format!(
                        "{case} [waiting M4-M1b] differs beyond wraps in {}:\nACTUAL:\n{act}\nEXPECTED:\n{exp}",
                        diff.rel_path
                    ));
                }
            }
            continue;
        }
        if !res.passed {
            let mut msg = res.summary();
            for diff in &res.file_diffs {
                msg.push_str(&format!(
                    "\n--- {} ACTUAL ---\n{}\n--- {} EXPECTED ---\n{}",
                    diff.rel_path,
                    String::from_utf8_lossy(&diff.actual),
                    diff.rel_path,
                    String::from_utf8_lossy(&diff.expected),
                ));
            }
            failures.push(msg);
        } else if res.expected_state == "verified" {
            let std = if case.contains("cxx17") { "c++17" } else { "c++20" };
            assert_clang_compiles_post(&res, std);
        }
    }
    assert!(
        failures.is_empty(),
        "M4-R1a case failures ({}/{}):\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n\n")
    );
}

#[test]
fn m4_m1a_all_index_cases_now_pass_end_to_end() {
    let dir = migrate_fixtures_dir();
    let index = dir.join("INDEX.md");
    let mut cases = cases_for_package(&index, "M4-M1a").unwrap();
    cases.sort();
    assert_eq!(cases.len(), 7);

    let mut failures = Vec::new();
    for case in &cases {
        let res = run_case(&dir.join(case)).unwrap();
        if !res.passed {
            let mut msg = res.summary();
            for diff in &res.file_diffs {
                msg.push_str(&format!(
                    "\n--- {} ACTUAL ---\n{}\n--- {} EXPECTED ---\n{}",
                    diff.rel_path,
                    String::from_utf8_lossy(&diff.actual),
                    diff.rel_path,
                    String::from_utf8_lossy(&diff.expected),
                ));
            }
            failures.push(msg);
        } else if res.expected_state == "verified" {
            assert_clang_compiles_post(&res, "c++20");
        }
    }
    assert!(
        failures.is_empty(),
        "M4-M1a case failures ({}/{}):\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n\n")
    );
}
