//! Differential test comparing the trusted base's evaluator
//! (`Checker::eval_for_differential`) AND its standalone structural-only
//! evaluator (`Checker::eval_structural_for_differential`) against Kiln's plain
//! non-manifest fold (`Checker::kiln_plain_fold`) on every override-free,
//! mode-independent constant expression across the `slip_digest` fixture corpus
//! (WP-186 deliverable 7 + Fix Round 1 M2: `fold-differential`).
//!
//! Independence (FR2 SF4): the structural column is independent of Kiln's
//! OPERATOR evaluation only. It still reads constants Kiln computed (the
//! values of enumerators and of `constexpr` variables' initialisers, from
//! the unit's `ConstStore`), so a wrong constant Kiln stored would be wrong
//! in both columns and agree. What it checks independently is how operators,
//! conversions and comparisons combine those constants.
//!
//! Every node only one side folds is logged (`fold_differential one-sided:`
//! lines on stderr, with its class) and both one-sided counts are pinned:
//! a change in either is a change in what the trusted base proves, to be
//! looked at, not absorbed. No value the checker alone folds may be wider
//! than 128 bits (FR2 W6).

mod common;

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::Side;
use slip_digest::claims::repr::is_wide_integer;
use slip_digest::claims::{Checker, ClaimUnit, DiffValue};
use slip_kiln::kiln::ast::expr::{ExprDeps, ExprKind, ValueCategory};
use slip_kiln::kiln::ast::{Ast, ExprId};

/// Pinned count of nodes the full checker folds and Kiln's plain fold does
/// not (FR2 SF4); every one is logged with its class.
const CHECKER_ONLY_PINNED: usize = 79;
/// Pinned count of nodes Kiln's plain fold folds and the full checker does
/// not (FR2 SF4); every one is logged with its class.
const KILN_ONLY_PINNED: usize = 4;

/// The class of a node only one side folds (FR2 SF4).
fn one_sided_class(ast: &Ast, e: ExprId) -> &'static str {
    let node = ast.exprs.get(e);
    let mut kids = Vec::new();
    let mut stack = vec![e];
    let mut bitint_below = false;
    while let Some(x) = stack.pop() {
        if is_bit_int(ast, ast.exprs.get(x).ty()) {
            bitint_below = true;
            break;
        }
        kids.clear();
        ast.exprs.children_into(x, &ast.lists, &mut kids);
        stack.extend_from_slice(&kids);
    }
    if matches!(node.kind(), ExprKind::ExprWithCleanups | ExprKind::MaterializeTemporaryExpr) {
        "reference binding (cleanups / materialised temporary)"
    } else if node.value_category() != ValueCategory::PRValue {
        "glvalue"
    } else if matches!(
        node.kind(),
        ExprKind::ImplicitCastExpr
            | ExprKind::CStyleCastExpr
            | ExprKind::CXXStaticCastExpr
            | ExprKind::CXXFunctionalCastExpr
    ) && matches!(
        ast.types.canonical_view(node.ty()),
        slip_kiln::kiln::ast::types::TypeView::Enum(_)
    ) {
        // The checker withholds Kiln's fold from a conversion to an
        // unscoped enumeration without a fixed type (its range is checked
        // structurally, FR2 SF1), so the Kiln column is empty there.
        "conversion to an enumeration (Kiln fold withheld)"
    } else if is_bit_int(ast, node.ty()) {
        "_BitInt-typed"
    } else if bitint_below {
        "_BitInt operand below"
    } else {
        "other"
    }
}

fn is_bit_int(ast: &Ast, ty: slip_kiln::kiln::ast::QualType) -> bool {
    matches!(ast.types.canonical_view(ty), slip_kiln::kiln::ast::types::TypeView::BitInt { .. })
}
use slip_kiln::snippet::{Extra, Snippet, parse_with, parse_with_pp_record};

#[derive(Default)]
struct Counts {
    sides_found: AtomicUsize,
    sides_parsed_clean: AtomicUsize,
    sides_skipped_modules: AtomicUsize,
    sides_skipped_missing_include: AtomicUsize,
    sides_skipped_expected_errors: AtomicUsize,
    sides_skipped_other_errors: AtomicUsize,
    callback_panics: AtomicUsize,
    checker_internal_errors: AtomicUsize,
    exprs_inspected: AtomicUsize,
    exprs_mode_independent: AtomicUsize,
    // Full checker (with Kiln delegation) vs Kiln plain fold:
    both_folded_agree: AtomicUsize,
    both_not_folded: AtomicUsize,
    kiln_only_folded: AtomicUsize,
    checker_only_folded: AtomicUsize,
    disagreements: AtomicUsize,
    // Structural-only evaluator (Kiln delegation disabled) vs Kiln plain fold:
    structural_agree: AtomicUsize,
    structural_disagreements: AtomicUsize,
    kiln_only_vs_structural: AtomicUsize,
    structural_only_folded: AtomicUsize,
    both_none_vs_structural: AtomicUsize,
}

/// Collect every fixture directory containing `t.cpp` or `a.cpp` under `dir`.
fn collect_fixture_dirs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    let has_fixture = paths.iter().any(|p| {
        p.is_file()
            && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n == "t.cpp" || n == "a.cpp")
    });
    if has_fixture {
        out.push(dir.to_path_buf());
    }
    for p in paths {
        if p.is_dir() {
            collect_fixture_dirs(&p, out);
        }
    }
}

fn read_dir_files(dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for e in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        if e.path().is_file() {
            let name = e.file_name().to_string_lossy().into_owned();
            let text = fs::read_to_string(e.path()).map_err(|e| format!("{name}: {e}"))?;
            out.insert(name, text);
        }
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParseFailureKind {
    Panic,
    MissingInclude,
    OtherError,
}

fn classify_parse_err(err: &str) -> ParseFailureKind {
    if err.contains("panicked:") {
        ParseFailureKind::Panic
    } else if is_missing_include_diag(err) {
        ParseFailureKind::MissingInclude
    } else {
        ParseFailureKind::OtherError
    }
}

fn is_missing_include_diag(diag: &str) -> bool {
    diag.contains("file not found") || diag.contains("No such file or directory")
}

#[test]
fn classify_parse_err_never_swallows_panics() {
    assert_eq!(
        classify_parse_err("the callback panicked: assertion failed"),
        ParseFailureKind::Panic
    );
    assert_eq!(
        classify_parse_err("the front end panicked: index out of bounds"),
        ParseFailureKind::Panic
    );
    assert_eq!(
        classify_parse_err("main.cpp:1:10: fatal error: 'foo.h' file not found"),
        ParseFailureKind::MissingInclude
    );
    assert_eq!(
        classify_parse_err("main.cpp:2:1: error: unknown type name 'bad'"),
        ParseFailureKind::OtherError
    );
    // Live adversarial check: an actual panic inside a `parse_with` callback
    // MUST classify as `ParseFailureKind::Panic` (never skipped!).
    let snippet = Snippet {
        files: &[("main.cpp", "int x = 1;\n")],
        main: "main.cpp",
        include: &[],
        std: "c++20",
    };
    let err = parse_with(&snippet, &Extra::default(), |_| -> () {
        panic!("intentional adversarial callback panic");
    })
    .expect_err("panicking callback must return Err");
    assert_eq!(classify_parse_err(&err), ParseFailureKind::Panic, "got {err}");
}

#[test]
#[allow(clippy::too_many_lines)]
fn fold_differential() {
    let tests_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut fixture_dirs = Vec::new();
    for sub in ["equal", "differ", "rules", "resolved", "demand", "emitted", "rule_use"] {
        let dir = tests_root.join(sub);
        if dir.is_dir() {
            collect_fixture_dirs(&dir, &mut fixture_dirs);
        }
    }
    assert!(!fixture_dirs.is_empty(), "expected fixture corpus under {}", tests_root.display());

    // Build `(dir, Side)` work items for every fixture directory.
    let mut work: Vec<(PathBuf, Side)> = Vec::with_capacity(fixture_dirs.len() * 2);
    for dir in fixture_dirs {
        work.push((dir.clone(), Side::A));
        if dir.join("t.cpp").is_file() || dir.join("b.cpp").is_file() {
            work.push((dir, Side::B));
        }
    }

    let counts = Counts::default();
    counts.sides_found.store(work.len(), Ordering::Relaxed);

    let threads = std::env::var("SLIP_TEST_THREADS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&n| n >= 1)
        .unwrap_or(2);
    let next_idx = AtomicUsize::new(0);
    let first_disagreement = Mutex::new(None::<String>);
    let first_structural_disagreement = Mutex::new(None::<String>);
    let first_panic = Mutex::new(None::<String>);
    let first_internal_error = Mutex::new(None::<String>);
    let one_sided = Mutex::new(Vec::<String>::new());
    let wide_checker_only = Mutex::new(Vec::<String>::new());

    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                let empty_overrides = HashMap::new();
                loop {
                    let i = next_idx.fetch_add(1, Ordering::Relaxed);
                    if i >= work.len() {
                        break;
                    }
                    let (dir, side) = &work[i];
                    let Ok(all_files) = read_dir_files(dir) else {
                        counts.sides_skipped_other_errors.fetch_add(1, Ordering::Relaxed);
                        continue;
                    };
                    let Ok((list, head)) = common::side_files(&all_files, *side) else {
                        counts.sides_skipped_other_errors.fetch_add(1, Ordering::Relaxed);
                        continue;
                    };
                    if !head.modules.is_empty() {
                        counts.sides_skipped_modules.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                    let file_refs: Vec<(&str, &str)> =
                        list.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
                    let snippet = Snippet {
                        files: &file_refs,
                        main: "main.cpp",
                        include: &[""],
                        std: &head.std,
                    };
                    let arg_refs: Vec<&str> = head.args.iter().map(String::as_str).collect();
                    let extra = Extra { args: &arg_refs, target: head.target.as_deref() };

                    // With the preprocessor record, so the FP-pragma source
                    // fallback skips inactive groups (FR2 N-a).
                    let parsed_res = parse_with_pp_record(&snippet, &extra, |parsed| {
                        if parsed.errors > 0 {
                            if head.errors {
                                counts
                                    .sides_skipped_expected_errors
                                    .fetch_add(1, Ordering::Relaxed);
                            } else if is_missing_include_diag(&parsed.diagnostics) {
                                counts
                                    .sides_skipped_missing_include
                                    .fetch_add(1, Ordering::Relaxed);
                            } else {
                                counts.sides_skipped_other_errors.fetch_add(1, Ordering::Relaxed);
                            }
                            return;
                        }
                        counts.sides_parsed_clean.fetch_add(1, Ordering::Relaxed);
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
                            let struct_val =
                                checker.eval_structural_for_differential(e, &empty_overrides).ok();

                            match (&kiln_val, &checker_val) {
                                (Some(kv), Some(cv)) => {
                                    if kv == cv {
                                        counts.both_folded_agree.fetch_add(1, Ordering::Relaxed);
                                    } else {
                                        counts.disagreements.fetch_add(1, Ordering::Relaxed);
                                        let mut guard = first_disagreement.lock().unwrap();
                                        if guard.is_none() {
                                            *guard = Some(format!(
                                                "{} ({side:?}): expr {:?} ({:?}): kiln={kv:?} vs checker={cv:?}",
                                                common::rel(dir),
                                                e,
                                                node.kind()
                                            ));
                                        }
                                    }
                                }
                                (None, None) => {
                                    counts.both_not_folded.fetch_add(1, Ordering::Relaxed);
                                }
                                (Some(kv), None) => {
                                    counts.kiln_only_folded.fetch_add(1, Ordering::Relaxed);
                                    let why = checker
                                        .eval_for_differential(e, &empty_overrides)
                                        .err()
                                        .unwrap_or_default();
                                    one_sided.lock().unwrap().push(format!(
                                        "{} ({side:?}) kiln_only {:?} [{}] kiln={kv:?} checker refused: {why}",
                                        common::rel(dir),
                                        node.kind(),
                                        one_sided_class(parsed.ast, e),
                                    ));
                                }
                                (None, Some(cv)) => {
                                    counts.checker_only_folded.fetch_add(1, Ordering::Relaxed);
                                    let class = one_sided_class(parsed.ast, e);
                                    let line = format!(
                                        "{} ({side:?}) checker_only {:?} [{class}] checker={cv:?}",
                                        common::rel(dir),
                                        node.kind(),
                                    );
                                    let wide = matches!(cv, DiffValue::Int { width, .. } if *width > 128)
                                        || is_wide_integer(parsed.ast, node.ty());
                                    if wide {
                                        wide_checker_only.lock().unwrap().push(line.clone());
                                    }
                                    one_sided.lock().unwrap().push(line);
                                }
                            }

                            match (&kiln_val, &struct_val) {
                                (Some(kv), Some(sv)) => {
                                    if kv == sv {
                                        counts.structural_agree.fetch_add(1, Ordering::Relaxed);
                                    } else {
                                        counts
                                            .structural_disagreements
                                            .fetch_add(1, Ordering::Relaxed);
                                        let mut guard =
                                            first_structural_disagreement.lock().unwrap();
                                        if guard.is_none() {
                                            *guard = Some(format!(
                                                "{} ({side:?}): expr {:?} ({:?}): kiln={kv:?} vs structural={sv:?}",
                                                common::rel(dir),
                                                e,
                                                node.kind()
                                            ));
                                        }
                                    }
                                }
                                (Some(_), None) => {
                                    counts.kiln_only_vs_structural.fetch_add(1, Ordering::Relaxed);
                                }
                                (None, Some(_)) => {
                                    counts.structural_only_folded.fetch_add(1, Ordering::Relaxed);
                                }
                                (None, None) => {
                                    counts.both_none_vs_structural.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                        }

                        if !checker.diagnostics().is_empty() {
                            counts
                                .checker_internal_errors
                                .fetch_add(checker.diagnostics().len(), Ordering::Relaxed);
                            let mut guard = first_internal_error.lock().unwrap();
                            if guard.is_none() {
                                *guard = Some(format!(
                                    "{} ({side:?}): {:?}",
                                    common::rel(dir),
                                    checker.diagnostics()
                                ));
                            }
                        }
                    });

                    if let Err(err) = parsed_res {
                        match classify_parse_err(&err) {
                            ParseFailureKind::Panic => {
                                counts.callback_panics.fetch_add(1, Ordering::Relaxed);
                                let mut guard = first_panic.lock().unwrap();
                                if guard.is_none() {
                                    *guard = Some(format!("{} ({side:?}): {err}", common::rel(dir)));
                                }
                            }
                            ParseFailureKind::MissingInclude => {
                                counts
                                    .sides_skipped_missing_include
                                    .fetch_add(1, Ordering::Relaxed);
                            }
                            ParseFailureKind::OtherError => {
                                counts.sides_skipped_other_errors.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                }
            });
        }
    });

    let found = counts.sides_found.load(Ordering::Relaxed);
    let clean = counts.sides_parsed_clean.load(Ordering::Relaxed);
    let skip_mod = counts.sides_skipped_modules.load(Ordering::Relaxed);
    let skip_inc = counts.sides_skipped_missing_include.load(Ordering::Relaxed);
    let skip_exp = counts.sides_skipped_expected_errors.load(Ordering::Relaxed);
    let skip_oth = counts.sides_skipped_other_errors.load(Ordering::Relaxed);
    let panics = counts.callback_panics.load(Ordering::Relaxed);
    let internal = counts.checker_internal_errors.load(Ordering::Relaxed);
    let inspected = counts.exprs_inspected.load(Ordering::Relaxed);
    let mode_indep = counts.exprs_mode_independent.load(Ordering::Relaxed);
    let agree = counts.both_folded_agree.load(Ordering::Relaxed);
    let both_none = counts.both_not_folded.load(Ordering::Relaxed);
    let kiln_only = counts.kiln_only_folded.load(Ordering::Relaxed);
    let checker_only = counts.checker_only_folded.load(Ordering::Relaxed);
    let disagree = counts.disagreements.load(Ordering::Relaxed);
    let struct_agree = counts.structural_agree.load(Ordering::Relaxed);
    let struct_disagree = counts.structural_disagreements.load(Ordering::Relaxed);
    let kiln_only_vs_struct = counts.kiln_only_vs_structural.load(Ordering::Relaxed);
    let struct_only = counts.structural_only_folded.load(Ordering::Relaxed);
    let both_none_vs_struct = counts.both_none_vs_structural.load(Ordering::Relaxed);

    eprintln!(
        "fold_differential summary: sides={found} clean={clean} skip_modules={skip_mod} \
         skip_missing_include={skip_inc} skip_expected_errors={skip_exp} skip_other={skip_oth} \
         panics={panics} internal_errors={internal} exprs={inspected} mode_indep={mode_indep} \
         both_agree={agree} both_none={both_none} kiln_only={kiln_only} \
         checker_only={checker_only} disagreements={disagree} | \
         structural_agree={struct_agree} structural_disagreements={struct_disagree} \
         kiln_only_vs_structural={kiln_only_vs_struct} structural_only={struct_only} \
         both_none_vs_structural={both_none_vs_struct}"
    );

    let mut one_sided = one_sided.into_inner().unwrap();
    one_sided.sort();
    for line in &one_sided {
        eprintln!("fold_differential one-sided: {line}");
    }
    let wide_checker_only = wide_checker_only.into_inner().unwrap();
    assert!(
        wide_checker_only.is_empty(),
        "the checker alone folded a value wider than 128 bits (W6): {wide_checker_only:#?}"
    );
    assert_eq!(
        checker_only, CHECKER_ONLY_PINNED,
        "checker_only count changed: look at the `fold_differential one-sided:` lines and re-pin"
    );
    assert_eq!(
        kiln_only, KILN_ONLY_PINNED,
        "kiln_only count changed: look at the `fold_differential one-sided:` lines and re-pin"
    );

    assert_eq!(
        panics,
        0,
        "callback or front-end panic in fold_differential: {:?}",
        first_panic.into_inner().unwrap()
    );
    assert_eq!(
        internal,
        0,
        "internal Oven panic caught in fold_differential: {:?}",
        first_internal_error.into_inner().unwrap()
    );
    assert!(clean > 1000, "expected substantial fixture corpus parsed cleanly, got {clean}");
    assert!(agree > 1000, "expected substantial folded expression agreements, got {agree}");
    assert!(
        struct_agree > 1000,
        "expected substantial structural-only agreements with Kiln, got {struct_agree}"
    );
    assert_eq!(
        disagree,
        0,
        "differential disagreement: {:?}",
        first_disagreement.into_inner().unwrap()
    );
    assert_eq!(
        struct_disagree,
        0,
        "structural-only differential disagreement: {:?}",
        first_structural_disagreement.into_inner().unwrap()
    );
}

/// FR2 SF4/W6: on sources full of `_BitInt` wider than 128 bits, neither of
/// the checker's evaluators folds any node whose type is wider than 128
/// bits, nor produces a value wider than 128 bits; 128-bit nodes still fold
/// (the control).
#[test]
fn fold_differential_wide_integers() {
    let src = "#define BIG(x) ((unsigned _BitInt(200))(x))\n\
               constexpr unsigned _BitInt(200) kb = (unsigned _BitInt(200))-1;\n\
               enum EV { V1 = ((unsigned _BitInt(200))1 << 150) != 0 };\n\
               bool f1() { return (_BitInt(129))(unsigned __int128)-1 < 0; }\n\
               bool f2() { return -(unsigned _BitInt(130))1 == (unsigned _BitInt(130))(unsigned __int128)-1; }\n\
               bool f3() { return ~(unsigned _BitInt(200))0 == (unsigned _BitInt(200))(unsigned __int128)-1; }\n\
               bool f4() { return BIG(-1) == BIG((unsigned __int128)-1); }\n\
               bool f5() { return kb == (unsigned _BitInt(200))(unsigned __int128)-1; }\n\
               bool f6() { return (_BitInt(128))(unsigned __int128)-1 < 0; }\n\
               bool f7() { return ~(unsigned _BitInt(128))0 == (unsigned _BitInt(128))(unsigned __int128)-1; }\n";
    let snippet =
        Snippet { files: &[("main.cpp", src)], main: "main.cpp", include: &[], std: "c++20" };
    let (wide_folded, narrow_folded) = parse_with(&snippet, &Extra::default(), |parsed| {
        assert_eq!(parsed.errors, 0, "{}", parsed.diagnostics);
        let mut checker = Checker::new(ClaimUnit::from_parsed(parsed));
        let empty = HashMap::new();
        let mut wide_folded = Vec::new();
        let mut narrow_folded = 0usize;
        for idx in 1..=parsed.ast.exprs.len() {
            let e = ExprId::new(idx as u32);
            let node = parsed.ast.exprs.get(e);
            let full = checker.eval_for_differential(e, &empty).ok();
            let structural = checker.eval_structural_for_differential(e, &empty).ok();
            let wide_ty = is_wide_integer(parsed.ast, node.ty());
            for v in [&full, &structural].into_iter().flatten() {
                let wide_val = matches!(v, DiffValue::Int { width, .. } if *width > 128);
                if wide_ty || wide_val {
                    wide_folded.push(format!("{e:?} {:?} {v:?}", node.kind()));
                }
            }
            if is_bit_int(parsed.ast, node.ty()) && !wide_ty && structural.is_some() {
                narrow_folded += 1;
            }
        }
        (wide_folded, narrow_folded)
    })
    .unwrap();
    assert!(wide_folded.is_empty(), "wide nodes folded: {wide_folded:#?}");
    assert!(narrow_folded > 0, "the 128-bit control folded nothing");
}
