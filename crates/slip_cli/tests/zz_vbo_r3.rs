//! Review probes, round 3 (WP-342): a default template argument whose
//! dependent call is found by argument-dependent lookup at each naming
//! (the j6/j9 shape), where the repeat or the first substitution sees an
//! overload with ANOTHER value, so the program changes (clang++-19 exit
//! codes differ in every pair). None may be `verified_by_outcome`.
//!
//! Pipeline copied from `zz_vbo_wa` (probes/review-80): a compilation
//! database over `pre/`, `slip parse`, `slip declare --from rule`,
//! `slip verify --root pre --post post`, then the report.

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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("zz_vbo_r3")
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
        case_scratch::Scratch::from_root(common::work_root, &format!("zz-vbo-r3-{name}")).unwrap();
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
        .map(|a| {
            a.iter()
                .map(|g| g.get("kind").and_then(Value::as_str).unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn states(r: &Value) -> String {
    r.get("observers").map(|o| format!("{o:?}")).unwrap_or_default()
}

fn refused(name: &str) {
    let r = report(name);
    eprintln!("{name}: observers {} kinds {:?}", states(&r), kinds(&r));
    assert_eq!(tier(&r), 0, "{name}: a wrong image is verified_by_outcome: {:?}", kinds(&r));
    assert!(r.get("verified_by_outcome").is_none(), "{name}: the tier member is present");
}

/// The repeat of H<0, X>'s default (in a2) sees `int pick(X *)` in the pre
/// only: N is 4 there, 1 in the post (exit 12 vs 9).
#[test]
fn zz_vbo_r3_wa_repeat_value_differs() {
    refused("d1-repeat-value");
}

/// d1 with the value choosing a partial specialisation (exit 57 vs 7).
#[test]
fn zz_vbo_r3_wa_repeat_partial_flip() {
    refused("d2-repeat-partial");
}

/// Each image's repeat diverges on another key with another value: pre
/// on <0, X> (int), post on <1, X> (long) (exit 24 vs 25).
#[test]
fn zz_vbo_r3_wa_cross_repeat() {
    refused("d3-cross-repeat");
}

/// The post's FIRST substitution of H<0, X> sees `int pick(X *)` (exit 12 vs 15).
#[test]
fn zz_vbo_r3_wa_first_substitution_differs() {
    refused("d4-first-differs");
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
