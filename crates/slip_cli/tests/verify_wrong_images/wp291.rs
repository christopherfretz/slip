//! Inline-parent qualifier probes from the WP-291 Kiln retarget.

use std::fs;
use std::path::Path;

use super::oracle::image::{Build, GCCS, differs};
use super::{
    Out, Run, case_scratch::Scratch, common, fixtures, json_string, oracle, path_str, proc, run,
    slip,
};
use slip_model::json::{self, Value};

const VARIABLE: &str = "wp291/variable-template-inline-parent";
const FRIEND: &str = "wp291/friend-inline-parent-rebinding";
const FRIEND_ACCESS: &str = "wp291/friend-inline-parent-private-access";

pub(super) const FIXTURES: &[&str] = &[VARIABLE, FRIEND, FRIEND_ACCESS];

pub(super) fn link_run(command: &mut Build, source: &Path, exe: &Path, expected: i32) {
    let output = command.args(["-std=c++20", "-o"]).arg(exe).arg(source).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let status = proc::built(exe).status().unwrap();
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
/// declared variable template. Both compilers diagnose the collision.
#[test]
fn wp291_wp4543_variable_template_inline_parent_is_not_parsed() {
    let _source = differs(&GCCS, "undefined reference to `N::I::vt<int>'");
    let work = Scratch::from_root(common::work_root, "wp291-wp4543-variable-parent").unwrap();
    let fixture = fixtures().join(VARIABLE);
    let clang = oracle::oracle();
    link_run(clang.link().env("TMPDIR", &*work), &fixture.join("pre/m.cpp"), &work.join("pre"), 0);
    let post = clang
        .build()
        .env("TMPDIR", &*work)
        .args(["-std=c++20", "-fsyntax-only"])
        .arg(fixture.join("post/m.cpp"))
        .output()
        .unwrap();
    assert_eq!(post.status.code(), Some(1), "{post:?}");
    let stderr = String::from_utf8_lossy(&post.stderr);
    assert!(stderr.contains("error: redefinition of 'vt' as different kind of symbol"), "{stderr}");

    let verify = work.join("verify");
    let report = run(VARIABLE, &verify);
    assert_report(&report, 1, "not_verified", "not_parsed", &[]);
    let raw = json::parse(&fs::read(verify.join("rep.json")).unwrap()).unwrap();
    let [rejection] = raw.get("not_verified").and_then(Value::as_array).unwrap() else {
        panic!("expected one rejection: {raw:?}");
    };
    assert_eq!(
        rejection.get("message").and_then(Value::as_str),
        Some("m.cpp:6:26: redefinition of 'vt' as different kind of symbol"),
        "{rejection:?}"
    );
}

/// Kiln WP-4527. The parent template declared first wins the friend lookup.
/// The concrete inline-child specialization loses access; its requires
/// expression now takes the other branch.
#[test]
fn wp291_wp4527_qualified_friend_parent_rebinding_is_rejected() {
    let work = Scratch::from_root(common::work_root, "wp291-wp4527-friend-rebinding").unwrap();
    let fixture = fixtures().join(FRIEND);
    let clang = oracle::oracle();
    link_run(clang.link().env("TMPDIR", &*work), &fixture.join("pre/m.cpp"), &work.join("pre"), 0);
    link_run(
        clang.link().env("TMPDIR", &*work),
        &fixture.join("post/m.cpp"),
        &work.join("post"),
        1,
    );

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
        ],
    );
}

/// Kiln WP-4527. Without the requires expression, loss of friend access makes
/// the concrete inline-child specialization ill-formed.
#[test]
fn wp291_wp4527_qualified_friend_parent_private_access_is_not_parsed() {
    let work = Scratch::from_root(common::work_root, "wp291-wp4527-friend-access").unwrap();
    let fixture = fixtures().join(FRIEND_ACCESS);
    let clang = oracle::oracle();
    link_run(clang.link().env("TMPDIR", &*work), &fixture.join("pre/m.cpp"), &work.join("pre"), 0);
    let post = clang
        .build()
        .env("TMPDIR", &*work)
        .args(["-std=c++20", "-fsyntax-only"])
        .arg(fixture.join("post/m.cpp"))
        .output()
        .unwrap();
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

fn verify_overlay(work: &Path, source_dir: &Path, overlay: &str) -> (Out, Value) {
    let parsed = slip(
        work,
        &[
            "parse",
            "--db",
            "cdb.json",
            "--store",
            "store",
            "--owned",
            path_str(source_dir),
            "-j",
            "1",
        ],
    );
    assert_eq!(parsed.code(), Some(0), "{}\n{}", parsed.stdout, parsed.stderr);
    let plan = parsed.value("plan").expect("the verifier's pre-image plan");
    let verdict = slip(
        work,
        &[
            "verify",
            "--plan",
            plan,
            "--store",
            "store",
            "--declared",
            "image.decl",
            "--overlay",
            overlay,
            "--round",
            "1",
            "--locate",
            "100",
            "--report",
            "verify.json",
            "-j",
            "1",
        ],
    );
    let report = json::parse(&fs::read(work.join("verify.json")).unwrap()).unwrap();
    (verdict, report)
}

fn assert_sibling_verification(work: &Path, source_dir: &Path, overlay: &str) {
    let (verdict, report) = verify_overlay(work, source_dir, overlay);
    assert_eq!(verdict.code(), Some(0), "{}\n{}", verdict.stdout, verdict.stderr);
    assert_eq!(report.get("verdict").and_then(Value::as_str), Some("verified"), "{report:?}");
    let observers = report.get("observers").unwrap();
    for count in ["selected", "verified"] {
        assert_eq!(observers.get(count).and_then(Value::as_u64), Some(1), "{report:?}");
    }
    let findings = report.get("findings").unwrap();
    assert_eq!(findings.get("total").and_then(Value::as_u64), Some(0), "{report:?}");
    assert!(findings.get("groups").and_then(Value::as_array).unwrap().is_empty(), "{report:?}");
}

fn migrate_namespace(work: &Path, source_dir: &Path, from: &str, to: &str) -> Value {
    let clang = oracle::oracle();
    let cdb = format!(
        "[{{\"directory\": {}, \"file\": \"m.cpp\", \"arguments\": [{}, \"--no-default-config\", \"-std=c++20\", \"-c\", \"m.cpp\"]}}]\n",
        json_string(path_str(source_dir)),
        json_string(path_str(clang.as_command_word()))
    );
    fs::write(work.join("cdb.json"), cdb).unwrap();
    let out = slip(
        work,
        &[
            "migrate",
            "run",
            "--db",
            "cdb.json",
            "--from",
            from,
            "--to",
            to,
            "--owned",
            path_str(source_dir),
            "--store",
            "store",
            "--relative-to",
            path_str(source_dir),
            "--patch",
            "image.patch",
            "--vfs",
            "image.vfs",
            "--declared",
            "image.decl",
            "--summary",
            "summary.json",
            "-j",
            "1",
        ],
    );
    assert_eq!(out.code(), Some(0), "{}\n{}", out.stdout, out.stderr);
    let summary = json::parse(&fs::read(work.join("summary.json")).unwrap()).unwrap();
    assert_eq!(summary.get("rounds_run").and_then(Value::as_u64), Some(1), "{summary:?}");
    assert_eq!(
        summary.get("stop_reason").and_then(Value::as_str),
        Some("refusal_free"),
        "{summary:?}"
    );
    summary
}

/// The supported sibling rename rewrites both qualified declarations to J.
/// Its generated image retains the variable value and the friend access.
/// The independent verifier accepts it with Kiln WP-4544's `CallExpr` ABI fact.
#[test]
#[ignore = "full CLI replay; the normal render suite checks the emitted image and verification"]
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
    let clang = oracle::oracle();
    link_run(clang.link().env("TMPDIR", &*work), &source, &work.join("pre"), 0);

    let summary = migrate_namespace(&work, &source_dir, "N::I", "N::J");
    assert_eq!(fs::read_to_string(&source).unwrap(), pre);
    let patch = fs::read_to_string(work.join("image.patch")).unwrap();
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
        clang.link().env("TMPDIR", &*work).arg("-ivfsoverlay").arg(work.join("image.vfs")),
        &source,
        &work.join("sibling"),
        0,
    );
    let overlay = summary.get("overlay").and_then(Value::as_str).expect("the emitted overlay");
    assert_sibling_verification(&work, &source_dir, overlay);
}

/// Kiln WP-4290 supplies the class L route through the anonymous union.
/// The writer leaves that use as spelled, so both parsers reject the emitted image.
#[test]
#[ignore = "full CLI replay; the normal render suite checks the emitted image and verification"]
fn wp291_qualified_anonymous_union_member_in_emitted_image_is_not_parsed() {
    let work = Scratch::from_root(common::work_root, "wp291-anonymous-union-image")
        .unwrap()
        .canonicalized()
        .unwrap();
    let source_dir = work.join("src");
    fs::create_dir(&source_dir).unwrap();
    let source = source_dir.join("m.cpp");
    let pre = include_str!("wp291_anonymous_union.cpp");
    fs::write(&source, pre).unwrap();
    let clang = oracle::oracle();
    let pre_check = clang
        .build()
        .env("TMPDIR", &*work)
        .args(["-std=c++20", "-fsyntax-only"])
        .arg(&source)
        .output()
        .unwrap();
    assert_eq!(pre_check.status.code(), Some(0), "{pre_check:?}");

    let summary = migrate_namespace(&work, &source_dir, "legacy", "acme");
    assert_eq!(fs::read_to_string(&source).unwrap(), pre);
    let patch = fs::read_to_string(work.join("image.patch")).unwrap();
    let added: Vec<_> = patch.lines().skip(2).filter_map(|line| line.strip_prefix('+')).collect();
    assert_eq!(
        added,
        [
            "namespace acme { static union { int au; }; }",
            "namespace client { using namespace acme; }"
        ],
        "{patch}"
    );
    let post = clang
        .build()
        .env("TMPDIR", &*work)
        .args(["-std=c++20", "-fsyntax-only", "-ivfsoverlay"])
        .arg(work.join("image.vfs"))
        .arg(&source)
        .output()
        .unwrap();
    assert_eq!(post.status.code(), Some(1), "{post:?}");
    let stderr = String::from_utf8_lossy(&post.stderr);
    assert!(
        stderr.contains("m.cpp:3:18: error: use of undeclared identifier 'legacy'"),
        "{stderr}"
    );
    let overlay = summary.get("overlay").and_then(Value::as_str).expect("the emitted overlay");
    let (verdict, report) = verify_overlay(&work, &source_dir, overlay);
    assert_eq!(verdict.code(), Some(1), "{}\n{}", verdict.stdout, verdict.stderr);
    assert_eq!(report.get("verdict").and_then(Value::as_str), Some("not_verified"), "{report:?}");
    let [rejection] = report.get("not_verified").and_then(Value::as_array).unwrap() else {
        panic!("expected one rejection: {report:?}");
    };
    assert_eq!(rejection.get("state").and_then(Value::as_str), Some("not_parsed"), "{report:?}");
    assert_eq!(
        rejection.get("message").and_then(Value::as_str),
        Some("m.cpp:3:18: use of undeclared identifier 'legacy'"),
        "{report:?}"
    );
}
