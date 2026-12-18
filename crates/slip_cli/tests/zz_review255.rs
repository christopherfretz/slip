//! Review probes of the dropped-nomination gate (WP-255): each case under
//! `tests/zz_review255/<case>/` is a `pre/` image, a `post/` image and a
//! `rule`, driven through `slip parse`, `slip declare` and `slip verify` as
//! `verify_wrong_images.rs` does. The gate admits a mismatch only when every
//! direct finding is a cleared dropped nomination (`nominations_clear`).

use std::path::{Path, PathBuf};
use std::process::Command;

use slip_model::json::{self, Value};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

fn case_dir(case: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("zz_review255").join(case)
}

fn work_dir(case: &str) -> PathBuf {
    let root = std::env::var_os("SLIP_TEST_ROOT").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = root.join(format!("zz-review255-{case}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn slip(work: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(SLIP).current_dir(work).args(args).output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// `(state, findings, nominations_clear)` of each not-verified row, or empty
/// when the observer verified.
fn run(case: &str) -> Vec<(String, u64, u64)> {
    let dir = case_dir(case);
    let pre = std::fs::canonicalize(dir.join("pre")).unwrap();
    let post = std::fs::canonicalize(dir.join("post")).unwrap();
    let work = work_dir(case);
    let pre_s = pre.to_str().unwrap();
    let post_s = post.to_str().unwrap();
    std::fs::write(
        work.join("cdb.json"),
        format!(
            "[{{\"directory\": \"{pre_s}\", \"file\": \"a.cpp\", \
             \"command\": \"clang++ -std=c++20 -I. -c a.cpp\"}}]\n"
        ),
    )
    .unwrap();
    let (code, out, err) = slip(&work, &["parse", "--db", "cdb.json", "--store", "store", "-j", "1"]);
    assert_eq!(code, 0, "{case}: parse: {err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().to_owned();
    std::fs::copy(dir.join("rule"), work.join("rule.txt")).unwrap();
    let (code, _, err) = slip(
        &work,
        &[
            "declare", "--plan", &plan, "--store", "store", "--from", "rule.txt", "--out",
            "d.decl", "--owned", pre_s, "--root", pre_s, "--post", post_s,
        ],
    );
    assert_eq!(code, 0, "{case}: declare: {err}");
    let (code, _, err) = slip(
        &work,
        &[
            "verify", "--plan", &plan, "--store", "store", "--round", "1", "--declared", "d.decl",
            "--root", pre_s, "--post", post_s, "--findings", "1000", "--locate", "1000",
            "--report", "rep.json",
        ],
    );
    assert!(code == 0 || code == 1, "{case}: verify: {code}: {err}");
    let report = json::parse(&std::fs::read(work.join("rep.json")).unwrap()).unwrap();
    let rows = report.get("not_verified").and_then(Value::as_array).map(<[Value]>::to_vec).unwrap_or_default();
    rows.iter()
        .map(|row| {
            let n = |k: &str| row.get(k).and_then(Value::as_u64).unwrap_or(0);
            let state = row.get("state").and_then(Value::as_str).unwrap_or("").to_owned();
            (state, n("findings"), n("nominations_clear"))
        })
        .collect()
}

/// The designed fallback (WP-361): a call that found the mover through the
/// directive is requalified, the directive is kept for the stayer. Cleared.
#[test]
fn zz_review255_requalified_reader_is_cleared() {
    assert_eq!(run("r3"), [("mismatch".to_owned(), 2, 2)]);
    assert_eq!(run("ns"), [("mismatch".to_owned(), 2, 2)]);
}

/// The kept directive no longer finds the mover; the unqualified call now
/// binds `::g(long)` (returns 2, not 1). The post-image witness answer is
/// clear, so only the call's own finding keeps the reader out.
#[test]
fn zz_review255_rebound_call_is_rejected() {
    assert_eq!(run("b2"), [("mismatch".to_owned(), 3, 2)]);
}

/// A template's dependent call found the mover through the directive; the
/// post-image's ADL picks `other::g` (u(W{}) returns 2, not 1). Clear on the
/// post-image; the template's own finding keeps the reader out.
#[test]
fn zz_review255_dependent_call_rebound_by_adl_is_rejected() {
    assert_eq!(run("t1"), [("mismatch".to_owned(), 3, 2)]);
}

/// A block-scope directive kept for the stayer verifies outright.
#[test]
fn zz_review255_block_scope_directive_verifies() {
    assert!(run("blk").is_empty());
}
