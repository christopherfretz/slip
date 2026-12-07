//! Review probe: frozen observers judged by `slip verify`, not only by clang.
//!
//! Design 11 §3.1: an observer in the final frozen set that reads a changed
//! file ends `frozen` only when BOTH judges accept its post-image; otherwise it
//! is `broken`. The package's T1/T6/T7 tests build and run the frozen reader
//! under the overlay but never ask `slip verify`. This probe reruns those
//! fixtures with `--declared`, then parses the pre-image and verifies every
//! observer against the overlay, as the corpus harness does.

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use slip_exec::store::{Access, Object, Store};
use slip_model::Digest;
use slip_model::json::{self, Value};
use slip_model::overlay::Overlay;

fn test_root(name: &str) -> case_scratch::Scratch {
    case_scratch::Scratch::in_test_root_or_temp(&format!("slip-cli-zz334-{name}"))
        .unwrap()
        .canonicalized()
        .unwrap()
}

fn slip(args: &[OsString], harness: bool) -> (i32, String, String) {
    let mut cmd = proc::program(PathBuf::from(env!("CARGO_BIN_EXE_slip")));
    cmd.args(args);
    cmd.env_remove("SLIP_HARNESS");
    if harness {
        cmd.env("SLIP_HARNESS", "1");
    }
    let out = cmd.output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    let Value::Object(entries) = v else { return None };
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn get_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    match get(v, key) {
        Some(Value::Str(s)) => Some(s),
        _ => None,
    }
}

fn write_cdb(dir: &Path, files: &[&str]) -> PathBuf {
    let d = dir.to_string_lossy();
    let cc = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let entries: Vec<String> = files
        .iter()
        .map(|f| {
            format!(
                "  {{\"directory\": \"{d}\", \"file\": \"{d}/{f}\", \"arguments\": [\"{cc}\", \"-std=c++20\", \"-I{d}\", \"-c\", \"{d}/{f}\"]}}"
            )
        })
        .collect();
    let db = dir.join("compile_commands.json");
    fs::write(&db, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    db
}

fn instantiation_files(root: &Path) -> PathBuf {
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("declarations.h"),
        "namespace legacy {\nnamespace cl {\nint before() { return 0; }\n\
         template<class T> struct Box { T value; };\nextern template class Box<int>;\n\
         int after() { return 0; }\nint sibling() { return 0; }\n}\n\
         int unrelated() { return 0; }\n}\n",
    )
    .unwrap();
    fs::write(
        src.join("definition.cpp"),
        "#include \"declarations.h\"\n\
         namespace legacy { namespace cl { template class Box<int>; } }\n\
         int main() { return legacy::cl::Box<int>{legacy::unrelated()}.value; }\n",
    )
    .unwrap();
    src
}

const STAYS: &str = "stay legacy::cl::before\nstay legacy::cl::Box\nstay legacy::cl::after\n";

struct Judged {
    summary: Value,
    verify_code: i32,
    verify_out: String,
    verify_err: String,
}

/// `slip migrate run` with `--declared`, then `slip parse` of the pre-image and
/// `slip verify --overlay` over every observer (the corpus harness's judge).
fn migrate_and_verify(root: &Path, src: &Path, files: &[&str], policy: &str) -> Judged {
    let cdb = write_cdb(src, files);
    let store = root.join("store");
    let summary_path = root.join("summary.json");
    let declared = root.join("declared.decl");
    let policy_path = root.join("policy.txt");
    fs::write(&policy_path, policy).unwrap();
    let mut args: Vec<OsString> =
        ["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"].map(Into::into).to_vec();
    for (flag, path) in [
        ("--db", &cdb),
        ("--owned", &src.to_path_buf()),
        ("--store", &store),
        ("--summary", &summary_path),
        ("--vfs", &root.join("vfs.json")),
        ("--declared", &declared),
        ("--policy", &policy_path),
    ] {
        args.push(flag.into());
        args.push(path.into());
    }
    let (code, out, err) = slip(&args, true);
    assert_eq!(code, 0, "migrate: out={out} err={err}");
    let summary = json::parse(&fs::read(&summary_path).unwrap()).unwrap();
    let overlay = get_str(&summary, "overlay").expect("overlay id").to_owned();

    let verify_store = root.join("verify-store");
    let mut parse: Vec<OsString> = ["parse", "-j", "1"].map(Into::into).to_vec();
    for (flag, path) in [("--db", &cdb), ("--store", &verify_store), ("--owned", &src.to_path_buf())]
    {
        parse.push(flag.into());
        parse.push(path.into());
    }
    let (code, out, err) = slip(&parse, false);
    assert_eq!(code, 0, "parse: out={out} err={err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    {
        let migrate = Store::open(&store, Access::Shared).unwrap();
        let verify = Store::open(&verify_store, Access::Exclusive).unwrap();
        let bytes = migrate
            .read_object(Object::Overlay, &Digest::from_hex(&overlay).unwrap())
            .unwrap()
            .unwrap();
        for file in Overlay::from_bytes(&bytes).unwrap().files {
            if file.post.content != file.pre.content {
                verify.publish_blob(&migrate.read_blob(&file.post.content).unwrap().unwrap()).unwrap();
            }
        }
        verify.publish_object(Object::Overlay, &bytes).unwrap();
    }
    let mut v: Vec<OsString> =
        ["verify", "--plan", &plan, "--overlay", &overlay, "-j", "1", "--round", "1"]
            .map(Into::into)
            .to_vec();
    for (flag, path) in [("--store", &verify_store), ("--declared", &declared)] {
        v.push(flag.into());
        v.push(path.into());
    }
    let (verify_code, verify_out, verify_err) = slip(&v, false);
    eprintln!("verify code={verify_code}\nstdout={verify_out}\nstderr={verify_err}");
    Judged { summary, verify_code, verify_out, verify_err }
}

fn frozen(summary: &Value, suffix: &str) -> bool {
    let Some(Value::Array(units)) = get(summary, "units") else { panic!("no units") };
    let u = units
        .iter()
        .find(|u| get_str(u, "main_path").is_some_and(|p| p.ends_with(suffix)))
        .unwrap();
    get(u, "frozen") == Some(&Value::Bool(true))
}

fn assert_all_verified(j: &Judged) {
    assert!(
        j.verify_out.lines().any(|l| l == "verdict verified"),
        "a judge rejected a post-image of a partial plan: code={} out={} err={}",
        j.verify_code,
        j.verify_out,
        j.verify_err
    );
}

// T1 fixture: definition.cpp is frozen and reads the split shared header.
#[test]
fn zz_wp334_t1_frozen_reader_is_verified() {
    let root = test_root("t1");
    let src = instantiation_files(&root);
    fs::write(
        src.join("user.cpp"),
        "#include \"declarations.h\"\n\
         int use() { return legacy::cl::Box<int>{0}.value + legacy::cl::sibling() + legacy::cl::before(); }\n",
    )
    .unwrap();
    let j = migrate_and_verify(&root, &src, &["definition.cpp", "user.cpp"], STAYS);
    assert_eq!(get_str(&j.summary, "plan_state"), Some("partial"));
    assert!(frozen(&j.summary, "/definition.cpp"));
    assert_all_verified(&j);
}

// T6 fixture: late failure in round two, frozen in round three.
#[test]
fn zz_wp334_t6_late_frozen_reader_is_verified() {
    let root = test_root("t6");
    let src = instantiation_files(&root);
    fs::write(
        src.join("user.cpp"),
        "#include \"declarations.h\"\n#define BOX legacy::cl::Box\nint main() { return BOX<int>{legacy::cl::sibling()}.value; }\n",
    )
    .unwrap();
    let j = migrate_and_verify(
        &root,
        &src,
        &["definition.cpp", "user.cpp"],
        "stay legacy::cl::before\nstay legacy::cl::after\n",
    );
    assert_eq!(get_str(&j.summary, "plan_state"), Some("partial"));
    assert!(frozen(&j.summary, "/definition.cpp"));
    assert_all_verified(&j);
}

// T7 fixture: ADL call in the unvouched file.
#[test]
fn zz_wp334_t7_frozen_adl_reader_is_verified() {
    let root = test_root("t7");
    let src = instantiation_files(&root);
    fs::write(
        src.join("definition.cpp"),
        "#include \"declarations.h\"\n#include \"adl.h\"\nnamespace legacy { namespace cl { template class Box<int>; } }\nint main() { return g(make()) - 7; }\n",
    )
    .unwrap();
    fs::write(
        src.join("adl.h"),
        "namespace legacy { struct Arg {}; inline int g(Arg) { return 7; } }\ninline legacy::Arg make() { return {}; }\n",
    )
    .unwrap();
    fs::write(
        src.join("user.cpp"),
        "#include \"declarations.h\"\n#include \"adl.h\"\nint main() { return legacy::cl::sibling() + g(make()) - 7; }\n",
    )
    .unwrap();
    let j = migrate_and_verify(&root, &src, &["definition.cpp", "user.cpp"], STAYS);
    assert_eq!(get_str(&j.summary, "plan_state"), Some("partial"));
    assert!(frozen(&j.summary, "/definition.cpp"));
    assert_all_verified(&j);
}

// T8 fixture (limit L1): the frozen reader must be rejected by a judge, and
// verify must not be the judge that accepts a post-image clang rejects (WA).
#[test]
fn zz_wp334_t8_l1_frozen_reader_is_not_verified() {
    let root = test_root("t8");
    let src = instantiation_files(&root);
    fs::write(
        src.join("definition.cpp"),
        "#define FROZEN_READER\n#include \"declarations.h\"\n#include \"read_two_ways.h\"\nnamespace legacy { namespace cl { template class Box<int>; } }\nint main() { return blind(); }\n",
    )
    .unwrap();
    fs::write(
        src.join("read_two_ways.h"),
        "namespace legacy { inline int only_mover() { return 0; } }\n#ifdef FROZEN_READER\ninline int blind() { return legacy::only_mover(); }\n#endif\n",
    )
    .unwrap();
    fs::write(
        src.join("user.cpp"),
        "#include \"declarations.h\"\n#include \"read_two_ways.h\"\nint main() { return legacy::only_mover() + legacy::cl::sibling(); }\n",
    )
    .unwrap();
    let j = migrate_and_verify(&root, &src, &["definition.cpp", "user.cpp"], STAYS);
    assert_eq!(get_str(&j.summary, "plan_state"), Some("partial"));
    assert!(frozen(&j.summary, "/definition.cpp"));
    // clang rejects definition.cpp's post-image (the package's T8). Verify
    // accepting it would be a `wrong` outcome.
    assert!(
        j.verify_err.contains("definition.cpp"),
        "verify did not reject the L1 frozen reader: out={} err={}",
        j.verify_out,
        j.verify_err
    );
}
