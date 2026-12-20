//! A stale destination-only using-directive still compiles after a step-back.
use std::fs;
use std::path::Path;

use super::{case_scratch::Scratch, common, json_string, oracle, path_str, slip, wp291::link_run};
use slip_model::json::{self, Value};

const PRE: &str = "namespace legacy { namespace yaml { int pick(int) { return 1; } } }
namespace legacy { namespace yaml { int spare() { return 3; } } }
int pick(long) { return 2; }
using namespace legacy;
using namespace yaml;
int read() { return pick(1); }
int main() { return read(); }
";

fn pinned_image(work: &Path) -> String {
    let src = work.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("m.cpp"), PRE).unwrap();
    fs::write(work.join("policy"), "stay legacy::yaml::pick\n").unwrap();
    let clang = oracle::oracle();
    let db = format!(
        r#"[{{"directory":{},"file":"m.cpp","arguments":[{},"--no-default-config","-std=c++20","-c","m.cpp"]}}]"#,
        json_string(path_str(&src)),
        json_string(path_str(clang.as_command_word()))
    );
    fs::write(work.join("cdb.json"), db).unwrap();
    let migrate = slip(
        work,
        &[
            "migrate",
            "run",
            "--from",
            "legacy",
            "--to",
            "acme",
            "--site-ladders",
            "--judge-rounds",
            "10",
            "--policy",
            "policy",
            "--db",
            "cdb.json",
            "--owned",
            "src",
            "--store",
            "store",
            "--vfs",
            "image.vfs",
            "--declared",
            "image.decl",
            "-j",
            "1",
        ],
    );
    assert_eq!(migrate.code(), Some(0), "{}", migrate.stderr);
    let vfs = json::parse(&fs::read(work.join("image.vfs")).unwrap()).unwrap();
    let [root] = vfs.get("roots").and_then(Value::as_array).unwrap() else { panic!("{vfs:?}") };
    let [file] = root.get("contents").and_then(Value::as_array).unwrap() else { panic!("{vfs:?}") };
    let right = fs::read_to_string(
        work.join(file.get("external-contents").and_then(Value::as_str).unwrap()),
    )
    .unwrap();
    assert!(right.contains("namespace legacy { namespace yaml { int pick(int)"), "{right}");
    assert!(right.contains("namespace acme { namespace yaml { int spare()"), "{right}");
    right
}

/// Generate the control with the final pin known from the start. Reuse
/// that run's declarations for both images, so dropping the old side
/// of the pair cannot change what the verifier was asked to prove.
#[test]
fn wp489_stale_directive_rebinds_the_reader_after_a_step_back() {
    let work = Scratch::from_root(common::work_root, "wp489-stale-directive")
        .unwrap()
        .canonicalized()
        .unwrap();
    let right = pinned_image(&work);
    let clang = oracle::oracle();
    let post = work.join("post");
    fs::create_dir(&post).unwrap();
    link_run(clang.link().env("TMPDIR", &*work), &work.join("src/m.cpp"), &work.join("reader"), 1);
    let pair = "using namespace ::legacy::yaml; using namespace ::acme::yaml;";
    assert!(right.contains(pair), "{right}");
    let stale = right.replacen(pair, "using namespace ::acme::yaml;", 1);

    let parse = slip(
        &work,
        &["parse", "--db", "cdb.json", "--store", "store", "--owned", "src", "-j", "1"],
    );
    assert_eq!(parse.code(), Some(0), "{}", parse.stderr);
    let plan = parse.value("plan").unwrap();
    let check = |image: &str, round: &str, value: i32, code: i32| {
        let source = post.join("m.cpp");
        fs::write(&source, image).unwrap();
        link_run(clang.link().env("TMPDIR", &*work), &source, &work.join("reader"), value);
        let verdict = slip(
            &work,
            &[
                "verify",
                "--plan",
                plan,
                "--store",
                "store",
                "--round",
                round,
                "--declared",
                "image.decl",
                "--root",
                "src",
                "--post",
                "post",
                "--findings",
                "100",
                "--report",
                "report.json",
                "-j",
                "1",
            ],
        );
        assert_eq!(verdict.code(), Some(code), "{}", verdict.stderr);
        json::parse(&fs::read(work.join("report.json")).unwrap()).unwrap()
    };
    let good = check(&right, "1", 1, 0);
    assert_eq!(good.get("verdict").and_then(Value::as_str), Some("verified"), "{good:?}");
    let observers = good.get("observers").unwrap();
    assert_eq!(observers.get("verified").and_then(Value::as_u64), Some(1), "{good:?}");
    // Without ::legacy::yaml the call silently selects global pick(long).
    let bad = check(&stale, "2", 2, 1);
    assert_eq!(bad.get("verdict").and_then(Value::as_str), Some("not_verified"), "{bad:?}");
    let observers = bad.get("observers").unwrap();
    assert_eq!(observers.get("mismatch").and_then(Value::as_u64), Some(1), "{bad:?}");
    let groups = bad.get("findings").unwrap().get("groups").and_then(Value::as_array).unwrap();
    assert!(
        groups.iter().any(|group| {
            group.get("kind").and_then(Value::as_str) == Some("changed")
                && group.get("name").and_then(Value::as_str) == Some("read()")
        }),
        "{bad:?}"
    );
}
