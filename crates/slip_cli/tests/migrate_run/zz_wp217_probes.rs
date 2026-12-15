//! Review probes for the A5-by-name and A6 consumer (spec/migrate.md
//! "Placement assumptions"). Each A5 probe gives one compile command a
//! non-head-neutral external definition of the name that the edited file
//! depends on, in a different command-line form, and expects the name to be
//! refused and nothing to move. Controls must move.
use std::path::Path;

use super::{Value, fs, get_field, get_str, json, oracle, os, run_slip_env, test_root};

const EDIT: &str = "#ifndef UINT64_MAX\n#define UINT64_MAX 0xffffffffffffffffULL\n#endif\n\
    unsigned long long capacity = UINT64_MAX;\n\
    namespace legacy {\nint move() { return 1; }\nnamespace {\n\
    int stay() { return 2; }\nint other() { return 3; }\n}\n}\n\
    int main() { return legacy::move() + legacy::stay() + legacy::other() - 6; }\n";

const OTHER: &str = "int unrelated();\n";

enum Cmd<'a> {
    /// `arguments` form: file name, extra words before the file.
    Args(&'a str, Vec<&'a str>),
    /// `command` string form: file name, the words between `-c` and the file.
    Line(&'a str, &'a str),
}

struct Outcome {
    enabled: bool,
    allowed: bool,
    moved: bool,
    refused: Vec<(String, String)>,
    a5: String,
}

fn a5_run(label: &str, name: &str, edit: &str, cmds: &[Cmd<'_>], files: &[(&str, &str)]) -> Outcome {
    let root = test_root(&format!("zz-a5-{label}"));
    let root: &Path = &root;
    fs::write(root.join("edit.cpp"), edit).unwrap();
    fs::write(root.join("other.cpp"), OTHER).unwrap();
    fs::write(root.join("third.cpp"), "int third();\n").unwrap();
    for (file, text) in files {
        fs::write(root.join(file), text).unwrap();
    }
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::(anonymous namespace)::stay()\n").unwrap();
    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let dir = root.to_string_lossy().into_owned();
    let entries: Vec<Value> = cmds
        .iter()
        .map(|cmd| {
            let (file, form) = match cmd {
                Cmd::Args(file, extra) => {
                    let path = root.join(file).to_string_lossy().into_owned();
                    let words = [compiler.as_str(), "-std=c++17", "-c"]
                        .into_iter()
                        .chain(extra.iter().copied())
                        .chain([path.as_str()])
                        .map(|w| Value::Str(w.to_owned()))
                        .collect();
                    (path, ("arguments".to_owned(), Value::Array(words)))
                }
                Cmd::Line(file, extra) => {
                    let path = root.join(file).to_string_lossy().into_owned();
                    let line = format!("{compiler} -std=c++17 -c {extra} {path}");
                    (path, ("command".to_owned(), Value::Str(line)))
                }
            };
            Value::Object(vec![
                ("directory".into(), Value::Str(dir.clone())),
                ("file".into(), Value::Str(file)),
                form,
            ])
        })
        .collect();
    let db = root.join("compile_commands.json");
    fs::write(&db, json::write_pretty(&Value::Array(entries)).unwrap()).unwrap();
    let store = root.join("store");
    let summary = root.join("summary.json");
    let patch = root.join("change.patch");
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--closed-world",
        "--placement-assumptions",
    ]);
    for (flag, path) in [
        ("--db", db.as_path()),
        ("--owned", root),
        ("--policy", policy.as_path()),
        ("--store", store.as_path()),
        ("--summary", summary.as_path()),
        ("--patch", patch.as_path()),
    ] {
        args.extend([flag.into(), path.as_os_str().to_owned()]);
    }
    let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(status, 0, "{label}: {stdout}\n{stderr}");
    let report = json::parse(&fs::read(summary).unwrap()).unwrap();
    let a5 = get_field(get_field(&report, "assumptions").unwrap(), "a5").unwrap();
    let enabled = get_field(a5, "enabled") == Some(&Value::Bool(true));
    let Some(Value::Array(allowed)) = get_field(a5, "allowed") else { panic!("{label}: {a5:?}") };
    let Some(Value::Array(refused)) = get_field(a5, "refused") else { panic!("{label}: {a5:?}") };
    let patch = fs::read_to_string(patch).unwrap_or_default();
    let out = Outcome {
        enabled,
        allowed: allowed.contains(&Value::Str(name.to_owned())),
        moved: patch.contains("acme::move()"),
        refused: refused
            .iter()
            .map(|row| {
                (get_str(row, "name").unwrap().to_owned(), get_str(row, "reason").unwrap().to_owned())
            })
            .collect(),
        a5: format!("{a5:?}"),
    };
    eprintln!(
        "PROBE {label}: enabled={} allowed={} moved={} refused={:?}",
        out.enabled,
        out.allowed, out.moved, out.refused
    );
    out
}

fn refused(label: &str, cmds: &[Cmd<'_>], files: &[(&str, &str)]) {
    let out = a5_run(label, "UINT64_MAX", EDIT, cmds, files);
    assert!(!out.allowed, "{label}: UINT64_MAX allowed although one command is not head-neutral: {}", out.a5);
    assert!(!out.moved, "{label}: the fixture moved under a refused name");
    // A database Slip cannot plan completely turns the feature off: also fail-closed.
    assert!(
        !out.enabled || out.refused.iter().any(|(n, _)| n == "UINT64_MAX"),
        "{label}: the refusal is not named: {}",
        out.a5
    );
}

#[test]
fn zz_a5_control_neutral_definition_moves() {
    let out = a5_run(
        "control",
        "UINT64_MAX",
        EDIT,
        &[Cmd::Args("edit.cpp", vec![]), Cmd::Args("other.cpp", vec!["-DUINT64_MAX=99"])],
        &[],
    );
    assert!(out.enabled && out.allowed && out.moved, "control must move: {}", out.a5);
}

#[test]
fn zz_a5_d_without_value_is_one_and_moves() {
    let out = a5_run(
        "d-no-eq",
        "UINT64_MAX",
        EDIT,
        &[Cmd::Args("edit.cpp", vec![]), Cmd::Args("other.cpp", vec!["-DUINT64_MAX"])],
        &[],
    );
    assert!(out.allowed && out.moved, "-DNAME is NAME=1, head-neutral: {}", out.a5);
}

#[test]
fn zz_a5_multi_token_brace_value() {
    refused(
        "multi-brace",
        &[Cmd::Args("edit.cpp", vec![]), Cmd::Args("other.cpp", vec!["-DUINT64_MAX=1 }"])],
        &[],
    );
}

#[test]
fn zz_a5_multi_token_keyword_value() {
    refused(
        "multi-keyword",
        &[Cmd::Args("edit.cpp", vec![]), Cmd::Args("other.cpp", vec!["-DUINT64_MAX=0 extern"])],
        &[],
    );
}

#[test]
fn zz_a5_separate_word_d() {
    refused(
        "d-two-words",
        &[Cmd::Args("edit.cpp", vec![]), Cmd::Args("other.cpp", vec!["-D", "UINT64_MAX=namespace"])],
        &[],
    );
}

#[test]
fn zz_a5_undef_then_define() {
    refused(
        "u-then-d",
        &[
            Cmd::Args("edit.cpp", vec![]),
            Cmd::Args("other.cpp", vec!["-UUINT64_MAX", "-DUINT64_MAX=namespace"]),
        ],
        &[],
    );
}

#[test]
fn zz_a5_define_then_undef_is_recorded() {
    // -D then -U leaves the name undefined: either answer is sound; record it.
    let out = a5_run(
        "d-then-u",
        "UINT64_MAX",
        EDIT,
        &[
            Cmd::Args("edit.cpp", vec![]),
            Cmd::Args("other.cpp", vec!["-DUINT64_MAX=namespace", "-UUINT64_MAX"]),
        ],
        &[],
    );
    assert_eq!(out.allowed, out.moved, "{}", out.a5);
}

#[test]
fn zz_a5_response_file() {
    refused(
        "rsp",
        &[Cmd::Args("edit.cpp", vec![]), Cmd::Args("other.cpp", vec!["@defs.rsp"])],
        &[("defs.rsp", "-DUINT64_MAX=namespace\n")],
    );
}

#[test]
fn zz_a5_command_string_quoted_multi_token() {
    refused(
        "command-line",
        &[Cmd::Args("edit.cpp", vec![]), Cmd::Line("other.cpp", "'-DUINT64_MAX=0 extern'")],
        &[],
    );
}

#[test]
fn zz_a5_same_file_two_entries() {
    refused(
        "per-file",
        &[
            Cmd::Args("edit.cpp", vec![]),
            Cmd::Args("other.cpp", vec!["-DUINT64_MAX=99"]),
            Cmd::Args("other.cpp", vec!["-DUINT64_MAX=namespace"]),
        ],
        &[],
    );
}

#[test]
fn zz_a5_third_command_differs() {
    refused(
        "third",
        &[
            Cmd::Args("edit.cpp", vec![]),
            Cmd::Args("other.cpp", vec!["-DUINT64_MAX=99"]),
            Cmd::Args("third.cpp", vec!["-DUINT64_MAX=namespace"]),
        ],
        &[],
    );
}

#[test]
fn zz_a5_forced_include() {
    refused(
        "include",
        &[Cmd::Args("edit.cpp", vec![]), Cmd::Args("other.cpp", vec!["-include", "cfg.h"])],
        &[("cfg.h", "#define UINT64_MAX namespace\n")],
    );
}

#[test]
fn zz_a5_imacros() {
    refused(
        "imacros",
        &[Cmd::Args("edit.cpp", vec![]), Cmd::Args("other.cpp", vec!["-imacros", "cfg.h"])],
        &[("cfg.h", "#define UINT64_MAX namespace\n")],
    );
}

#[test]
fn zz_a5_wp_d() {
    refused(
        "wp-d",
        &[Cmd::Args("edit.cpp", vec![]), Cmd::Args("other.cpp", vec!["-Wp,-DUINT64_MAX=namespace"])],
        &[],
    );
}

#[test]
fn zz_a5_xpreprocessor_d() {
    refused(
        "xpreprocessor",
        &[
            Cmd::Args("edit.cpp", vec![]),
            Cmd::Args("other.cpp", vec!["-Xpreprocessor", "-DUINT64_MAX=namespace"]),
        ],
        &[],
    );
}

#[test]
fn zz_a5_predefine_only() {
    // The edited command removes the predefine; another command keeps the
    // target's `#define __private_extern__ extern`.
    let edit = EDIT.replace("UINT64_MAX 0xffffffffffffffffULL", "__private_extern__ static")
        .replace("#ifndef UINT64_MAX", "#ifndef __private_extern__")
        .replace("unsigned long long capacity = UINT64_MAX;", "__private_extern__ int capacity;");
    let out = a5_run(
        "predefine",
        "__private_extern__",
        &edit,
        &[Cmd::Args("edit.cpp", vec!["-U__private_extern__"]), Cmd::Args("other.cpp", vec![])],
        &[],
    );
    assert!(!out.allowed, "predefine is `extern` in other.cpp: {}", out.a5);
}

const ARM: &str = "#ifdef A6_SCOPE";

fn a6_header(guard_body: bool) -> String {
    let (open, close) = if guard_body { ("#ifndef BODY_ONCE\n#define BODY_ONCE\n", "#endif\n") } else { ("", "") };
    format!(
        "{ARM}\n#define WRAP namespace hidden {{\nWRAP\n#undef WRAP\n#define WRAP }}\nWRAP\n#endif\n\
         {open}namespace legacy {{\ninline int move() {{ return 1; }}\nnamespace {{\n\
         int stay() {{ return 2; }}\nint other() {{ return 3; }}\n}}\n}}\n{close}"
    )
}

struct A6 {
    closed: bool,
    refused: bool,
    moved: bool,
    a6: String,
}

/// `sources`: (file, text, flag). Every file is a command.
fn a6_run(label: &str, header: &str, sources: &[(&str, &str, &str)], setup: impl Fn(&Path)) -> A6 {
    let root = test_root(&format!("zz-a6-{label}"));
    let root: &Path = &root;
    fs::write(root.join("placement.h"), header).unwrap();
    setup(root);
    for (file, text, _) in sources {
        fs::write(root.join(file), text).unwrap();
    }
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::(anonymous namespace)::stay()\n").unwrap();
    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let dir = root.to_string_lossy().into_owned();
    let entries: Vec<Value> = sources
        .iter()
        .map(|(file, _, flag)| {
            let path = root.join(file).to_string_lossy().into_owned();
            let words = [compiler.as_str(), "-std=c++17", "-c", flag, path.as_str()]
                .into_iter()
                .map(|w| Value::Str(w.to_owned()))
                .collect();
            Value::Object(vec![
                ("directory".into(), Value::Str(dir.clone())),
                ("file".into(), Value::Str(path)),
                ("arguments".into(), Value::Array(words)),
            ])
        })
        .collect();
    let db = root.join("compile_commands.json");
    fs::write(&db, json::write_pretty(&Value::Array(entries)).unwrap()).unwrap();
    let (store, summary, patch) = (root.join("store"), root.join("summary.json"), root.join("p.patch"));
    let mut args = os(&[
        "migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1", "--closed-world",
        "--placement-assumptions",
    ]);
    for (flag, path) in [
        ("--db", db.as_path()),
        ("--owned", root),
        ("--policy", policy.as_path()),
        ("--store", store.as_path()),
        ("--summary", summary.as_path()),
        ("--patch", patch.as_path()),
    ] {
        args.extend([flag.into(), path.as_os_str().to_owned()]);
    }
    let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(status, 0, "{label}: {stdout}\n{stderr}");
    let report = json::parse(&fs::read(summary).unwrap()).unwrap();
    let a6 = get_field(get_field(&report, "assumptions").unwrap(), "a6").unwrap();
    let has_arm = |decisions| {
        let Some(Value::Array(rows)) = get_field(a6, decisions) else { panic!("{a6:?}") };
        rows.iter().any(|row| get_str(row, "condition_text") == Some(ARM))
    };
    let patch = fs::read_to_string(patch).unwrap_or_default();
    let out = A6 {
        closed: has_arm("closed"),
        refused: has_arm("refused"),
        moved: patch.contains("+namespace acme {"),
        a6: format!("{a6:?}"),
    };
    eprintln!("PROBE {label}: closed={} refused={} moved={}", out.closed, out.refused, out.moved);
    out
}

const USE: &str = "int f() { return legacy::move() + legacy::stay() + legacy::other(); }\n";

#[test]
fn zz_a6_control_unrelated_reader_of_the_flag_moves() {
    // A third command defines A6_SCOPE but never reads placement.h.
    let first = format!("#include \"placement.h\"\n{USE}");
    let out = a6_run(
        "unrelated",
        &a6_header(false),
        &[
            ("first.cpp", &first, "-UA6_SCOPE"),
            ("second.cpp", &first, "-UA6_SCOPE"),
            ("third.cpp", "int third();\n", "-DA6_SCOPE"),
        ],
        |_| {},
    );
    assert!(out.closed && out.moved && !out.refused, "{}", out.a6);
}

#[test]
fn zz_a6_arm_live_only_in_a_second_instance() {
    // second.cpp enters placement.h twice: the arm is inactive in the first
    // instance and live in the second.
    let first = format!("#include \"placement.h\"\n{USE}");
    let second = format!("#include \"placement.h\"\n#define A6_SCOPE\n#include \"placement.h\"\n{USE}");
    let out = a6_run(
        "reentry",
        &a6_header(true),
        &[("first.cpp", &first, "-UA6_SCOPE"), ("second.cpp", &second, "-UA6_SCOPE")],
        |_| {},
    );
    assert!(!out.closed && !out.moved, "an arm live in one instance was closed: {}", out.a6);
}

#[test]
fn zz_a6_arm_read_through_a_symlinked_path() {
    // second.cpp reads the same header through a file symlink with the arm live.
    let first = format!("#include \"placement.h\"\n{USE}");
    let second = format!("#include \"alias.h\"\n{USE}");
    let out = a6_run(
        "symlink",
        &a6_header(false),
        &[("first.cpp", &first, "-UA6_SCOPE"), ("second.cpp", &second, "-DA6_SCOPE")],
        |root| {
            let _ = std::os::unix::fs::symlink(root.join("placement.h"), root.join("alias.h"));
        },
    );
    assert!(!out.closed && !out.moved, "an arm live through another spelling was closed: {}", out.a6);
}

fn arm_header(flag: &str, tag: &str) -> String {
    format!(
        "#ifdef {flag}\n#define WRAP_{tag} namespace hidden_{tag} {{\nWRAP_{tag}\n#undef WRAP_{tag}\n\
         #define WRAP_{tag} }}\nWRAP_{tag}\n#endif\n\
         namespace legacy {{\ninline int move_{tag}() {{ return 1; }}\nnamespace {{\n\
         int stay_{tag}() {{ return 2; }}\nint other_{tag}() {{ return 3; }}\n}}\n}}\n"
    )
}

#[test]
fn zz_a6_refused_cut_beside_a_closed_cut() {
    // a.h's arm is read by no command (closed); b.h's arm is live in second.cpp,
    // which refuses b.h's cut. With one cut closed, the Plan pass turns A6 on,
    // so only the per-answer allowlist check keeps b.h's waiver out.
    let root = test_root("zz-a6-two-cuts");
    let root: &Path = &root;
    fs::write(root.join("a.h"), arm_header("A6_A", "a")).unwrap();
    fs::write(root.join("b.h"), arm_header("A6_B", "b")).unwrap();
    let body = "#include \"a.h\"\n#include \"b.h\"\n\
        int f() { return legacy::move_a() + legacy::stay_a() + legacy::move_b() + legacy::stay_b(); }\n";
    fs::write(root.join("first.cpp"), body).unwrap();
    fs::write(root.join("second.cpp"), body.replace("int f()", "int g()")).unwrap();
    let policy = root.join("policy");
    fs::write(
        &policy,
        "stay legacy::(anonymous namespace)::stay_a()\nstay legacy::(anonymous namespace)::stay_b()\n",
    )
    .unwrap();
    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let dir = root.to_string_lossy().into_owned();
    let entries: Vec<Value> = [("first.cpp", "-UA6_B"), ("second.cpp", "-DA6_B")]
        .iter()
        .map(|(file, flag)| {
            let path = root.join(file).to_string_lossy().into_owned();
            let words = [compiler.as_str(), "-std=c++17", "-c", "-UA6_A", flag, path.as_str()]
                .into_iter()
                .map(|w| Value::Str(w.to_owned()))
                .collect();
            Value::Object(vec![
                ("directory".into(), Value::Str(dir.clone())),
                ("file".into(), Value::Str(path)),
                ("arguments".into(), Value::Array(words)),
            ])
        })
        .collect();
    let db = root.join("compile_commands.json");
    fs::write(&db, json::write_pretty(&Value::Array(entries)).unwrap()).unwrap();
    let (store, summary, patch) = (root.join("store"), root.join("summary.json"), root.join("p.patch"));
    let mut args = os(&[
        "migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1", "--closed-world",
        "--placement-assumptions",
    ]);
    for (flag, path) in [
        ("--db", db.as_path()),
        ("--owned", root),
        ("--policy", policy.as_path()),
        ("--store", store.as_path()),
        ("--summary", summary.as_path()),
        ("--patch", patch.as_path()),
    ] {
        args.extend([flag.into(), path.as_os_str().to_owned()]);
    }
    let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(status, 0, "{stdout}\n{stderr}");
    let report = json::parse(&fs::read(summary).unwrap()).unwrap();
    let a6 = get_field(get_field(&report, "assumptions").unwrap(), "a6").unwrap();
    let arm = |decisions, text| {
        let Some(Value::Array(rows)) = get_field(a6, decisions) else { panic!("{a6:?}") };
        rows.iter().any(|row| get_str(row, "condition_text") == Some(text))
    };
    let patch = fs::read_to_string(patch).unwrap_or_default();
    eprintln!(
        "PROBE two-cuts: a closed={} b closed={} b refused={} move_a={} move_b={}",
        arm("closed", "#ifdef A6_A"),
        arm("closed", "#ifdef A6_B"),
        arm("refused", "#ifdef A6_B"),
        patch.contains("acme::move_a()"),
        patch.contains("acme::move_b()")
    );
    assert!(arm("closed", "#ifdef A6_A"), "control: a.h's arm closes: {a6:?}");
    assert!(!arm("closed", "#ifdef A6_B"), "{a6:?}");
    assert!(!patch.contains("acme::move_b()"), "b.h moved under a refused waiver:\n{patch}");
}
