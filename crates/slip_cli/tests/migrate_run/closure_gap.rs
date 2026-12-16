//! Permanent end-to-end tests for S2 closure-gap reporting:
//! - An owned external-linkage declaration (or class with a used/virtual
//!   declared-only member) whose definition lives in an owned file no unit of
//!   the run compiles stays by S2, is reported as
//!   `closure_gap <entity> file=<file> used=<n>`, and the migrated image
//!   compiles and links cleanly against the unrewritten defining translation
//!   unit with real `clang++`.
//! - When the defining file IS in the run, the closure gap disappears and all
//!   entities move together and link cleanly.
//! - Marking an uncompiled layer read-only removes the closure gap and moves
//!   its entities into the read-only dependency set cleanly.

use super::*;

fn run_closure_gap_case(
    tag: &str,
    files: &[(&str, &str)],
    cdb_tus: &[&str],
    readonly_subdirs: &[&str],
) -> (case_scratch::Scratch, PathBuf, Value, Value) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for (rel, content) in files {
        let p = src.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&p, content).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), cdb_tus);
    let store = root.join("store");
    let rounds = root.join("rounds");
    let summary_path = root.join("summary.json");
    let vfs_path = root.join("vfs.json");
    let decl_path = root.join("declared.decl");
    let patch_path = root.join("final.patch");

    let mut args = os(&["migrate", "run", "--db"]);
    args.push(cdb.as_os_str().into());
    for a in ["--from", "legacy", "--to", "acme", "--owned"] {
        args.push(a.into());
    }
    args.push(src.as_os_str().into());
    for ro in readonly_subdirs {
        args.push("--readonly".into());
        args.push(src.join(ro).into());
    }
    args.push("--store".into());
    args.push(store.as_os_str().into());
    args.push("--rounds-dir".into());
    args.push(rounds.as_os_str().into());
    args.push("--summary".into());
    args.push(summary_path.as_os_str().into());
    args.push("--vfs".into());
    args.push(vfs_path.as_os_str().into());
    args.push("--declared".into());
    args.push(decl_path.as_os_str().into());
    args.push("--patch".into());
    args.push(patch_path.as_os_str().into());
    args.push("-j".into());
    args.push("1".into());
    let (rc, so, se) = run_slip_env(&args, Some("1"));
    assert_eq!(rc, 0, "{tag}: migrate run failed (rc={rc})\nstdout:\n{so}\nstderr:\n{se}");
    let summary = json::parse(&fs::read(&summary_path).unwrap()).unwrap();

    // Real `slip parse` + `slip verify --overlay`.
    let verify_store = root.join("verify-store");
    let mut pargs = os(&["parse", "--db"]);
    pargs.push(cdb.as_os_str().into());
    pargs.push("--store".into());
    pargs.push(verify_store.as_os_str().into());
    pargs.push("--owned".into());
    pargs.push(src.as_os_str().into());
    for ro in readonly_subdirs {
        pargs.push("--readonly".into());
        pargs.push(src.join(ro).into());
    }
    pargs.push("-j".into());
    pargs.push("1".into());
    let (prc, pso, pse) = run_slip_env(&pargs, None);
    assert_eq!(prc, 0, "{tag}: slip parse failed: {pso}\n{pse}");
    let verify_plan = pso.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();

    let ov_hex = get_str(&summary, "overlay").expect("overlay id in summary");
    let ov_id = Digest::from_hex(ov_hex).unwrap();
    wp343_publish_overlay(&store, &verify_store, &ov_id);

    let verify_report_path = root.join("verify.json");
    let mut vargs = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
    vargs.push("--store".into());
    vargs.push(verify_store.as_os_str().into());
    vargs.push("--plan".into());
    vargs.push(verify_plan.into());
    vargs.push("--overlay".into());
    vargs.push(ov_hex.into());
    vargs.push("--declared".into());
    vargs.push(decl_path.as_os_str().into());
    vargs.push("--report".into());
    vargs.push(verify_report_path.as_os_str().into());
    let (vrc, vso, vse) = run_slip_env(&vargs, None);
    let report_bytes = fs::read(&verify_report_path).unwrap_or_default();
    assert!(matches!(vrc, 0 | 1), "{tag}: verify crashed (rc={vrc})\n{vso}\n{vse}");
    let report = json::parse(&report_bytes).unwrap();
    (root, src, summary, report)
}

fn compile_and_link_all(root: &Path, src: &Path, tus: &[&str]) -> i32 {
    let prog = root.join("prog");
    let mut clang = oracle::oracle().link();
    clang.arg("-std=c++20");
    clang.arg(format!("-I{}", src.display()));
    clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
    for tu in tus {
        clang.arg(src.join(tu));
    }
    let out = clang.arg("-o").arg(&prog).output().unwrap();
    assert!(
        out.status.success(),
        "clang compile+link failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    proc::program(&prog).status().unwrap().code().unwrap()
}

const DEMANGLE_SHAPE_H: &str = r"#pragma once
namespace legacy {
int demangle_one();
struct Partial {
  int run();
};
inline int mover() { return 10; }
}
";

const DEMANGLE_SHAPE_USER: &str = r#"#include "h.h"
int call_all() {
  legacy::Partial p;
  return legacy::demangle_one() + p.run() + legacy::mover();
}
"#;

const DEMANGLE_SHAPE_DEF: &str = r#"#include "h.h"
namespace legacy {
int demangle_one() { return 20; }
int Partial::run() { return 12; }
}
int call_all();
int main() { return (call_all() == 42) ? 0 : 1; }
"#;

/// Unrewritten owned defining file (`def.cpp` not in run): `demangle_one` and
/// `Partial` (used in `user.cpp`, defined only in uncompiled `def.cpp`) stay by
/// S2 and are reported as `closure_gap`, `mover` moves, and the post image
/// compiles and links cleanly against unrewritten `def.cpp`.
#[test]
fn closure_gap_uncompiled_owned_definition_stays_and_links() {
    let (root, src, summary, report) = run_closure_gap_case(
        "cg-uncompiled-def",
        &[
            ("h.h", DEMANGLE_SHAPE_H),
            ("user.cpp", DEMANGLE_SHAPE_USER),
            ("def.cpp", DEMANGLE_SHAPE_DEF),
        ],
        &["user.cpp"],
        &[],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{report:?}");
    assert_eq!(get_u64(&summary, "closure_gap_count"), Some(2), "{summary:?}");

    let round = get_u64(&summary, "rounds_run").unwrap();
    let gaps_text = fs::read_to_string(root.join(format!("store/closure-gaps.{round}"))).unwrap();
    assert!(gaps_text.contains("closure_gap legacy::demangle_one() file="), "{gaps_text}");
    assert!(gaps_text.contains("closure_gap legacy::Partial file="), "{gaps_text}");
    assert!(gaps_text.contains(" used=1"), "{gaps_text}");

    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("acme::mover"), "mover must move: {patch}");

    // Real clang++ compile+link of BOTH rewritten user.cpp/h.h and unrewritten def.cpp.
    assert_eq!(compile_and_link_all(&root, &src, &["user.cpp", "def.cpp"]), 0);
}

/// Same fixture with the defining file (`def.cpp`) IN the run: zero closure gaps,
/// all three entities move to `acme`, and real clang++ compile+link+exec passes.
#[test]
fn closure_gap_with_defining_file_in_run_moves_and_links() {
    let (root, src, summary, report) = run_closure_gap_case(
        "cg-compiled-def",
        &[
            ("h.h", DEMANGLE_SHAPE_H),
            ("user.cpp", DEMANGLE_SHAPE_USER),
            ("def.cpp", DEMANGLE_SHAPE_DEF),
        ],
        &["user.cpp", "def.cpp"],
        &[],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{report:?}");
    assert_eq!(get_u64(&summary, "closure_gap_count"), Some(0), "{summary:?}");

    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme"), "all entities must move: {patch}");
    assert!(
        !patch.lines().any(|l| l.starts_with('+') && l.contains("namespace legacy")),
        "no stayers left in h.h/def.cpp: {patch}"
    );

    assert_eq!(compile_and_link_all(&root, &src, &["user.cpp", "def.cpp"]), 0);
}

/// Design Unit 1(c) `Value` repro: an owned class with a used member defined in
/// an uncompiled file is reported once as `closure_gap ... used=1` (no S2 double
/// count); marking its layer read-only removes the closure gap and updates the
/// owned denominator cleanly.
#[test]
fn closure_gap_used_member_reported_once_and_cleared_when_layer_readonly() {
    let v_h = r"#pragma once
namespace legacy {
struct Value {
  Value(int);
  int f();
};
}
";
    let u_h = r#"#pragma once
#include "ir/v.h"
namespace legacy {
inline int use_val(Value &v) { return v.f(); }
inline int other() { return 1; }
}
"#;
    let t_cpp = r#"#include "u.h"
int call_t(legacy::Value &v) { return legacy::use_val(v) + legacy::other(); }
"#;
    let v_cpp = r#"#include "ir/v.h"
namespace legacy {
Value::Value(int) {}
int Value::f() { return 41; }
}
int call_t(legacy::Value &v);
int main() {
  legacy::Value v(0);
  return (call_t(v) == 42) ? 0 : 1;
}
"#;

    // Owned ir/v.h without ir/v.cpp in the run: Value is a closure gap with used=1.
    let (root1, src1, sum1, rep1) = run_closure_gap_case(
        "cg-value-owned",
        &[("ir/v.h", v_h), ("u.h", u_h), ("t.cpp", t_cpp), ("ir/v.cpp", v_cpp)],
        &["t.cpp"],
        &[],
    );
    assert_eq!(get_str(&sum1, "stop_reason"), Some("refusal_free"), "{sum1:?}");
    assert_eq!(get_str(&rep1, "verdict"), Some("verified"), "{rep1:?}");
    assert_eq!(get_u64(&sum1, "closure_gap_count"), Some(1), "{sum1:?}");
    let r1 = get_u64(&sum1, "rounds_run").unwrap();
    let gaps1 = fs::read_to_string(root1.join(format!("store/closure-gaps.{r1}"))).unwrap();
    assert!(gaps1.contains("closure_gap legacy::Value file="), "{gaps1}");
    assert!(gaps1.contains("used=1"), "{gaps1}");
    assert_eq!(compile_and_link_all(&root1, &src1, &["t.cpp", "ir/v.cpp"]), 0);

    // Marking ir/ read-only: closure_gap_count drops to 0, Value is S1 dependency.
    let (root2, src2, sum2, rep2) = run_closure_gap_case(
        "cg-value-readonly",
        &[("ir/v.h", v_h), ("u.h", u_h), ("t.cpp", t_cpp), ("ir/v.cpp", v_cpp)],
        &["t.cpp"],
        &["ir"],
    );
    assert_eq!(get_str(&sum2, "stop_reason"), Some("refusal_free"), "{sum2:?}");
    assert_eq!(get_str(&rep2, "verdict"), Some("verified"), "{rep2:?}");
    assert_eq!(get_u64(&sum2, "closure_gap_count"), Some(0), "{sum2:?}");
    assert_eq!(compile_and_link_all(&root2, &src2, &["t.cpp", "ir/v.cpp"]), 0);
}
