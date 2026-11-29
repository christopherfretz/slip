//! Differential test comparing the trusted base's evaluator
//! (`Checker::eval_for_differential`) against Kiln's plain non-manifest fold
//! (`Checker::kiln_plain_fold`) on every override-free, mode-independent
//! constant expression across the `slip_digest` fixture corpus
//! (WP-186 deliverable 7: `fold-differential`).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use slip_digest::claims::{Checker, ClaimUnit};
use slip_kiln::kiln::ast::ExprId;
use slip_kiln::kiln::ast::expr::ExprDeps;
use slip_kiln::snippet::{Extra, Snippet, parse_with};

#[derive(Default)]
struct Counts {
    fixtures_found: AtomicUsize,
    fixtures_parsed_clean: AtomicUsize,
    fixtures_skipped_errors: AtomicUsize,
    exprs_inspected: AtomicUsize,
    exprs_mode_independent: AtomicUsize,
    both_folded_agree: AtomicUsize,
    both_not_folded: AtomicUsize,
    kiln_only_folded: AtomicUsize,
    checker_only_folded: AtomicUsize,
    disagreements: AtomicUsize,
}

fn collect_fixtures(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            collect_fixtures(&p, out);
        } else if p.extension().is_some_and(|e| e == "cpp") {
            out.push(p);
        }
    }
}

/// Detect the C++ standard from a sibling `case.toml` if present, defaulting
/// to `c++20`.
fn std_for_fixture(cpp_path: &Path) -> &'static str {
    let Some(dir) = cpp_path.parent() else {
        return "c++20";
    };
    let toml_path = dir.join("case.toml");
    let Ok(text) = fs::read_to_string(&toml_path) else {
        return "c++20";
    };
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("std") {
            let rest = rest.trim_start().strip_prefix('=').unwrap_or("").trim();
            let val = rest.trim_matches('"');
            return match val {
                "c++17" => "c++17",
                "c++23" => "c++23",
                "c++26" => "c++26",
                _ => "c++20",
            };
        }
    }
    "c++20"
}

/// Collect sibling header files in the fixture's directory so `#include "h.h"`
/// resolves in-memory.
fn load_fixture_files(cpp_path: &Path) -> Option<(String, Vec<(String, String)>)> {
    let dir = cpp_path.parent()?;
    let main_name = cpp_path.file_name()?.to_str()?.to_owned();
    let main_text = fs::read_to_string(cpp_path).ok()?;
    let mut files = vec![(main_name.clone(), main_text)];
    if let Ok(entries) = fs::read_dir(dir) {
        let mut sibs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        sibs.sort();
        for p in sibs {
            if !p.is_file() || p == cpp_path {
                continue;
            }
            let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if matches!(ext, "h" | "hpp" | "hh" | "inc")
                && let Some(name) = p.file_name().and_then(|n| n.to_str())
                && let Ok(text) = fs::read_to_string(&p)
            {
                files.push((name.to_owned(), text));
            }
        }
    }
    Some((main_name, files))
}

#[test]
#[allow(clippy::too_many_lines)]
fn fold_differential() {
    let tests_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut fixtures = Vec::new();
    for sub in ["equal", "differ", "rules", "resolved", "demand", "emitted", "rule_use"] {
        let dir = tests_root.join(sub);
        if dir.is_dir() {
            collect_fixtures(&dir, &mut fixtures);
        }
    }
    assert!(!fixtures.is_empty(), "expected fixture corpus under {}", tests_root.display());

    let counts = Counts::default();
    counts.fixtures_found.store(fixtures.len(), Ordering::Relaxed);

    let threads = std::env::var("SLIP_TEST_THREADS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&n| n >= 1)
        .unwrap_or(2);
    let next_idx = AtomicUsize::new(0);
    let first_disagreement = std::sync::Mutex::new(None::<String>);

    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                let empty_overrides = HashMap::new();
                loop {
                    let i = next_idx.fetch_add(1, Ordering::Relaxed);
                    if i >= fixtures.len() {
                        break;
                    }
                    let path = &fixtures[i];
                    let Some((main_name, owned_files)) = load_fixture_files(path) else {
                        continue;
                    };
                    let std = std_for_fixture(path);
                    let file_refs: Vec<(&str, &str)> =
                        owned_files.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
                    let snippet =
                        Snippet { files: &file_refs, main: &main_name, include: &[""], std };
                    let parsed_res = parse_with(&snippet, &Extra::default(), |parsed| {
                        if parsed.errors > 0 {
                            eprintln!("ZZPARSE {}: {}", path.display(), parsed.diagnostics.lines().find(|l| l.contains("error")).unwrap_or(""));
                            counts.fixtures_skipped_errors.fetch_add(1, Ordering::Relaxed);
                            return;
                        }
                        counts.fixtures_parsed_clean.fetch_add(1, Ordering::Relaxed);
                        let mut checker = Checker::new(ClaimUnit::from_parsed(parsed));
                        let expr_count = parsed.ast.exprs.len();
                        for idx in 1..=expr_count {
                            let e = ExprId::new(idx as u32);
                            let node = parsed.ast.exprs.get(e);
                            if node.deps().intersects(
                                ExprDeps::TYPE
                                    | ExprDeps::VALUE
                                    | ExprDeps::INSTANTIATION
                                    | ExprDeps::ERROR,
                            ) {
                                continue;
                            }
                            counts.exprs_inspected.fetch_add(1, Ordering::Relaxed);
                            if !checker.is_mode_independent(e) {
                                continue;
                            }
                            counts.exprs_mode_independent.fetch_add(1, Ordering::Relaxed);

                            let kiln_val = checker.kiln_plain_fold(e);
                            let checker_val = checker.eval_for_differential(e, &empty_overrides).ok();

                            match (kiln_val, checker_val) {
                                (Some(kv), Some(cv)) => {
                                    if kv == cv {
                                        counts.both_folded_agree.fetch_add(1, Ordering::Relaxed);
                                    } else {
                                        counts.disagreements.fetch_add(1, Ordering::Relaxed);
                                        let mut guard = first_disagreement.lock().unwrap();
                                        if guard.is_none() {
                                            *guard = Some(format!(
                                                "{}: expr {:?} ({:?}): kiln={kv:?} vs checker={cv:?}",
                                                path.display(),
                                                e,
                                                node.kind()
                                            ));
                                        }
                                    }
                                }
                                (None, None) => {
                                    counts.both_not_folded.fetch_add(1, Ordering::Relaxed);
                                }
                                (Some(_), None) => {
                                    counts.kiln_only_folded.fetch_add(1, Ordering::Relaxed);
                                }
                                (None, Some(_)) => {
                                    counts.checker_only_folded.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                        }
                    });
                    if let Err(e) = &parsed_res {
                        counts.fixtures_skipped_errors.fetch_add(1, Ordering::Relaxed);
                        eprintln!("ZZERR {}: {}", path.display(), &e[..e.len().min(200)]);
                    }
                }
            });
        }
    });

    let found = counts.fixtures_found.load(Ordering::Relaxed);
    let clean = counts.fixtures_parsed_clean.load(Ordering::Relaxed);
    let skipped = counts.fixtures_skipped_errors.load(Ordering::Relaxed);
    let inspected = counts.exprs_inspected.load(Ordering::Relaxed);
    let mode_indep = counts.exprs_mode_independent.load(Ordering::Relaxed);
    let agree = counts.both_folded_agree.load(Ordering::Relaxed);
    let both_none = counts.both_not_folded.load(Ordering::Relaxed);
    let kiln_only = counts.kiln_only_folded.load(Ordering::Relaxed);
    let checker_only = counts.checker_only_folded.load(Ordering::Relaxed);
    let disagree = counts.disagreements.load(Ordering::Relaxed);

    eprintln!(
        "fold_differential summary: fixtures={found} clean={clean} skipped={skipped} \
         exprs={inspected} mode_indep={mode_indep} both_agree={agree} both_none={both_none} \
         kiln_only={kiln_only} checker_only={checker_only} disagreements={disagree}"
    );

    assert!(clean > 100, "expected substantial fixture corpus parsed cleanly, got {clean}");
    assert!(agree > 1000, "expected substantial folded expression agreements, got {agree}");
    assert_eq!(
        disagree,
        0,
        "differential disagreement: {:?}",
        first_disagreement.into_inner().unwrap()
    );
}
