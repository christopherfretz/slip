//! Inline-parent qualifier probes from the WP-291 Kiln retarget.

use std::fs;
use std::path::Path;
use std::process::Command;

use super::{Run, case_scratch::Scratch, common, fixtures, json_string, path_str, run, slip};
use slip_model::json::{self, Value};

const VARIABLE: &str = "wp291/variable-template-inline-parent";
const FRIEND: &str = "wp291/friend-inline-parent-rebinding";
const FRIEND_ACCESS: &str = "wp291/friend-inline-parent-private-access";

pub(super) const FIXTURES: &[&str] = &[VARIABLE, FRIEND, FRIEND_ACCESS];

fn clang(work: &Path) -> Command {
    let mut command = Command::new("clang++-19");
    command.env_clear().env("TMPDIR", work).args([
        "--no-default-config",
        "-fno-crash-diagnostics",
        "-std=c++20",
    ]);
    command
}

fn link_run(command: &mut Command, source: &Path, exe: &Path, expected: i32) {
    let output = command.args(["-fuse-ld=lld", "-o"]).arg(exe).arg(source).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let status = Command::new(exe).env_clear().status().unwrap();
    assert_eq!(status.code(), Some(expected), "{}: {status:?}", source.display());
}

fn assert_report(run: &Run, code: i32, verdict: &str, state: &str, findings: &[(&str, &str)]) {
    assert!(run.refused.is_empty() && run.declare_error.is_none(), "{run:?}");
    assert_eq!(run.verify_code, Some(code), "{run:?}");
    assert_eq!(run.verdict, verdict, "{run:?}");
    assert_eq!(run.states, [state], "{run:?}");
    let actual: Vec<_> =
        run.findings.iter().map(|(kind, name)| (kind.as_str(), name.as_str())).collect();
    assert_eq!(actual, findings, "{run:?}");
}

/// Kiln WP-4543. The hand-edited parent qualifier collides with the directly
/// declared variable template. Clang diagnoses it, while Kiln accepts it and
/// Slip verifies it. When Kiln diagnoses it, this pin should become not_parsed.
#[test]
fn wp291_wp4543_variable_template_inline_parent_known_wrong_verify() {
    let work = Scratch::from_root(common::work_root, "wp291-wp4543-variable-parent").unwrap();
    let fixture = fixtures().join(VARIABLE);
    link_run(&mut clang(&work), &fixture.join("pre/m.cpp"), &work.join("pre"), 0);
    let post = clang(&work).arg("-fsyntax-only").arg(fixture.join("post/m.cpp")).output().unwrap();
    assert_eq!(post.status.code(), Some(1), "{post:?}");
    let stderr = String::from_utf8_lossy(&post.stderr);
    assert!(stderr.contains("error: redefinition of 'vt' as different kind of symbol"), "{stderr}");

    let report = run(VARIABLE, &work.join("verify"));
    assert_report(&report, 0, "verified", "verified", &[]);
}

/// Kiln WP-4527. The parent template declared first wins the friend lookup.
/// The concrete inline-child specialization loses access; its requires
/// expression now takes the other branch.
#[test]
fn wp291_wp4527_qualified_friend_parent_rebinding_is_rejected() {
    let work = Scratch::from_root(common::work_root, "wp291-wp4527-friend-rebinding").unwrap();
    let fixture = fixtures().join(FRIEND);
    link_run(&mut clang(&work), &fixture.join("pre/m.cpp"), &work.join("pre"), 0);
    link_run(&mut clang(&work), &fixture.join("post/m.cpp"), &work.join("post"), 1);

    let report = run(FRIEND, &work.join("verify"));
    assert_report(
        &report,
        1,
        "not_verified",
        "mismatch",
        &[
            ("changed", "N::S"),
            ("changed", "template <class> int N::g(type-parameter-0-0)"),
            ("removed", "N::S::<friend template <class> int N::I::g(type-parameter-0-0)>"),
            ("added", "N::S::<friend template <class> int N::g(type-parameter-0-0)>"),
            ("derived_changed", "N::I::g<N::S>(N::S)::<definition>"),
            ("indeterminate", "main()"),
        ],
    );
}

/// Kiln WP-4527. Without the requires expression, loss of friend access makes
/// the concrete inline-child specialization ill-formed.
#[test]
fn wp291_wp4527_qualified_friend_parent_private_access_is_not_parsed() {
    let work = Scratch::from_root(common::work_root, "wp291-wp4527-friend-access").unwrap();
    let fixture = fixtures().join(FRIEND_ACCESS);
    link_run(&mut clang(&work), &fixture.join("pre/m.cpp"), &work.join("pre"), 0);
    let post = clang(&work).arg("-fsyntax-only").arg(fixture.join("post/m.cpp")).output().unwrap();
    assert_eq!(post.status.code(), Some(1), "{post:?}");
    let stderr = String::from_utf8_lossy(&post.stderr);
    assert!(stderr.contains("error: 'secret' is a private member of 'N::S'"), "{stderr}");

    let verify = work.join("verify");
    let report = run(FRIEND_ACCESS, &verify);
    assert_report(&report, 1, "not_verified", "not_parsed", &[]);
    let raw = json::parse(&fs::read(verify.join("rep.json")).unwrap()).unwrap();
    let rejected = raw.get("not_verified").and_then(Value::as_array).unwrap();
    assert_eq!(rejected.len(), 1, "{raw:?}");
    let message = rejected[0].get("message").and_then(Value::as_str).unwrap();
    assert!(message.contains("'secret' is a private member of 'S'"), "{message}");
}

/// The supported sibling rename rewrites both qualified declarations to J.
/// Its generated image retains the variable value and the friend access.
#[test]
fn wp291_inline_sibling_migration_preserves_template_qualifiers() {
    let work = Scratch::from_root(common::work_root, "wp291-inline-sibling-migration")
        .unwrap()
        .canonicalized()
        .unwrap();
    let source_dir = work.join("src");
    fs::create_dir(&source_dir).unwrap();
    let source = source_dir.join("m.cpp");
    let pre = include_str!("wp291_inline_sibling.cpp");
    fs::write(&source, pre).unwrap();
    link_run(&mut clang(&work), &source, &work.join("pre"), 0);

    let cdb = format!(
        "[{{\"directory\": {}, \"file\": \"m.cpp\", \"command\": \"clang++ -std=c++20 -c m.cpp\"}}]\n",
        json_string(path_str(&source_dir))
    );
    fs::write(work.join("cdb.json"), cdb).unwrap();
    let out = slip(
        &work,
        &[
            "migrate",
            "run",
            "--db",
            "cdb.json",
            "--from",
            "N::I",
            "--to",
            "N::J",
            "--owned",
            path_str(&source_dir),
            "--store",
            "store",
            "--relative-to",
            path_str(&source_dir),
            "--patch",
            "sibling.patch",
            "--vfs",
            "sibling.vfs",
            "--summary",
            "summary.json",
            "-j",
            "1",
        ],
    );
    assert_eq!(out.code(), Some(0), "{}\n{}", out.stdout, out.stderr);
    assert_eq!(fs::read_to_string(&source).unwrap(), pre);

    let summary = json::parse(&fs::read(work.join("summary.json")).unwrap()).unwrap();
    assert_eq!(summary.get("rounds_run").and_then(Value::as_u64), Some(1), "{summary:?}");
    assert_eq!(
        summary.get("stop_reason").and_then(Value::as_str),
        Some("refusal_free"),
        "{summary:?}"
    );
    let patch = fs::read_to_string(work.join("sibling.patch")).unwrap();
    assert!(patch.starts_with("--- m.cpp\n+++ m.cpp\n"), "{patch}");
    let added: Vec<_> = patch.lines().skip(2).filter_map(|line| line.strip_prefix('+')).collect();
    assert_eq!(
        added,
        [
            "inline namespace J {",
            "template<class T> int J::vt = 7;",
            "    template<class T> friend int J::g(T);",
            "template<class T> int J::g(T) {",
            "int main() { return N::J::vt<int> == 7 && N::J::g(N::S{}) == 7 ? 0 : 1; }",
        ],
        "{patch}"
    );
    link_run(
        clang(&work).arg("-ivfsoverlay").arg(work.join("sibling.vfs")),
        &source,
        &work.join("sibling"),
        0,
    );
}
