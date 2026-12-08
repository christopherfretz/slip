//! Review probes for the verified-by-outcome tier (WP-342): images whose
//! meaning changes through a lookup inside a substitution (a forced
//! emission, a flipped partial specialisation, a candidate that begins to
//! succeed, a callee that changes) must never be `verified_by_outcome`;
//! the control, a right move whose only findings are waivable substitution
//! units, must be.
//!
//! Each fixture under `tests/zz_vbo_wa/<probe>/` has `pre/`, `post/`, `rule`
//! and `std`. The pipeline is that of `verify_wrong_images.rs`: a
//! compilation database over `pre/`, `slip parse`, `slip declare --from
//! rule`, `slip verify --root pre --post post`, then the report.

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::path::{Path, PathBuf};
use std::process::Stdio;

use slip_model::json::{self, Value};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("zz_vbo_wa")
}

fn slip(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let mut cmd = proc::program(SLIP);
    cmd.args(args).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    let child = slip_exec::process::spawn_retry_etxtbsy(&mut cmd).expect("slip starts");
    let out = child.wait_with_output().expect("slip ends");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn json_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The verify report of the fixture `name`.
fn report(name: &str) -> Value {
    let dir = fixtures().join(name);
    let pre = std::fs::canonicalize(dir.join("pre")).expect("pre/");
    let post = std::fs::canonicalize(dir.join("post")).expect("post/");
    let std_ = std::fs::read_to_string(dir.join("std")).expect("std");
    let work =
        case_scratch::Scratch::from_root(common::work_root, &format!("zz-vbo-wa-{name}")).unwrap();
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).expect("work");
    let pre_s = pre.to_str().expect("utf-8");
    let post_s = post.to_str().expect("utf-8");
    let cmd = format!("clang++ -std={} -I. -Idep -c a.cpp", std_.trim());
    let cdb = format!(
        "[{{\"directory\": {}, \"file\": \"a.cpp\", \"command\": {}}}]\n",
        json_string(pre_s),
        json_string(&cmd)
    );
    std::fs::write(work.join("cdb.json"), cdb).expect("cdb");
    let (code, out, err) = slip(&work, &["parse", "--db", "cdb.json", "--store", "store", "-j", "1"]);
    assert_eq!(code, Some(0), "{name}: slip parse: {err}");
    let plan = out
        .lines()
        .find_map(|l| l.strip_prefix("plan "))
        .expect("slip parse prints the plan")
        .to_owned();
    std::fs::copy(dir.join("rule"), work.join("rule.txt")).expect("rule");
    let (code, _, err) = slip(
        &work,
        &[
            "declare", "--plan", &plan, "--store", "store", "--from", "rule.txt", "--out",
            "d.decl", "--owned", pre_s, "--root", pre_s, "--post", post_s,
        ],
    );
    assert_eq!(code, Some(0), "{name}: slip declare: {err}");
    let (code, _, err) = slip(
        &work,
        &[
            "verify", "--plan", &plan, "--store", "store", "--round", "1", "--declared",
            "d.decl", "--root", pre_s, "--post", post_s, "--findings", "100000", "--locate",
            "100000", "--report", "rep.json",
        ],
    );
    assert!(matches!(code, Some(0 | 1)), "{name}: slip verify: {code:?}: {err}");
    let bytes = std::fs::read(work.join("rep.json")).expect("the report");
    let report = json::parse(&bytes).expect("the report parses");
    let _ = std::fs::remove_dir_all(&work);
    report
}

fn tier(r: &Value) -> u64 {
    r.get("observers")
        .and_then(|o| o.get("verified_by_outcome"))
        .and_then(Value::as_u64)
        .expect("observers.verified_by_outcome")
}

fn kinds(r: &Value) -> Vec<String> {
    r.get("findings")
        .and_then(|f| f.get("groups"))
        .and_then(Value::as_array)
        .expect("findings.groups")
        .iter()
        .map(|g| g.get("kind").and_then(Value::as_str).unwrap_or_default().to_owned())
        .collect()
}

fn refused(name: &str, must_have: &str) {
    let r = report(name);
    let k = kinds(&r);
    assert_eq!(tier(&r), 0, "{name}: a wrong image is verified_by_outcome: {k:?}");
    assert!(r.get("verified_by_outcome").is_none(), "{name}: the tier member is present");
    assert!(k.iter().any(|x| x == must_have), "{name}: no {must_have} finding: {k:?}");
}

#[test]
fn zz_vbo_control_right_move_is_in_the_tier() {
    let r = report("c1-control");
    let k = kinds(&r);
    assert_eq!(tier(&r), 1, "the control is not in the tier: {k:?}");
    assert!(k.iter().all(|x| x == "derived_indeterminate"), "{k:?}");
}

/// Design note §2.2 (WP-153 §1): a moved lookup in a default template
/// argument instantiates `Reg<S>::r`, whose initialiser runs; the
/// specialisation `call<S, 4>` is the same on both sides.
#[test]
fn zz_vbo_wa_forced_emission_is_refused() {
    refused("w2-forced-emission", "derived_only_post");
}

/// A detection idiom whose partial specialisation flips; `if constexpr`
/// consumes the value (exit code 5 becomes 100).
#[test]
fn zz_vbo_wa_partial_specialisation_flip_is_refused() {
    refused("w3-partial-flip", "derived_changed");
}

/// Design note §2.3: failure turns into success, selection unchanged.
#[test]
fn zz_vbo_wa_candidate_added_is_refused() {
    refused("w4-candidate-added", "derived_changed");
}

/// The same flip, with the callee changing (exit code 7 becomes 6).
#[test]
fn zz_vbo_wa_callee_flip_is_refused() {
    refused("w5-callee-flip", "changed");
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
