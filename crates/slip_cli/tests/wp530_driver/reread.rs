//! WP-1015, `spec/landed/migrate/WP-1015.md`: a worker that leaves no answer when the
//! definition sets are read again changes nothing of what the run ends with.
use super::{case_scratch, json, oracle, proc};
use slip_model::json::Value;
use std::{env, fs, path::Path};

/// As in `migrate_run/reread_definitions.rs`: `zero` is held, because `Common` stays,
/// and each reader of the header reads the set of `pick` again.
pub(super) const HEADER: &str = "#pragma once
namespace legacy { inline struct Common { int v; } zero{0};
template<class T> int pick(T t) { return int(t); }
inline int pick(int t) { return t; } }
namespace legacy { inline int value(const Common &c) { return c.v; } }
template<class T> int use(T t) { return legacy::pick(t); }
";
const UNITS: [&str; 8] = ["a.cpp", "b.cpp", "c.cpp", "d.cpp", "e.cpp", "f.cpp", "g.cpp", "m.cpp"];
const SAID: &str = "slip: definition sets: ";

#[derive(PartialEq, Debug)]
pub(super) struct Ended {
    pub code: Option<i32>,
    /// The output, the patch, the image, the list, its text and the summary without its
    /// times and sizes.
    pub files: [Option<String>; 6],
}

fn without_measures(v: &Value) -> Value {
    let measured = |key: &str| {
        key == "seconds" || ["_ns", "_rss_max", "_rss_sum"].iter().any(|end| key.ends_with(end))
    };
    match v {
        Value::Object(fields) => {
            let kept = fields.iter().filter(|(key, _)| !measured(key));
            Value::Object(kept.map(|(key, v)| (key.clone(), without_measures(v))).collect())
        }
        Value::Array(rows) => Value::Array(rows.iter().map(without_measures).collect()),
        other => other.clone(),
    }
}

/// What the run ends with, and the lines of the step.
fn run(root: &Path, lose: &str) -> (Ended, Vec<String>) {
    let (ended, stderr) = run_driven(root, ("WP1015_LOSE", lose), &[]);
    let said = stderr.lines().filter_map(|l| l.strip_prefix(SAID)).map(str::to_owned).collect();
    (ended, said)
}

/// What the run of the program in `root` ends with, and its error output.
pub(super) fn run_driven(root: &Path, drive: (&str, &str), more: &[&str]) -> (Ended, String) {
    let out = root.join("out");
    if out.exists() {
        fs::remove_dir_all(&out).unwrap();
    }
    fs::create_dir(&out).unwrap();
    let mut command = proc::program(env::current_exe().unwrap());
    command.env_remove("MAKEFLAGS").env("SLIP_HARNESS", "1").env(drive.0, drive.1);
    command.args(["migrate", "run", "--from", "legacy", "--to", "acme", "--judged-control"]);
    command.args(["--closed-world", "--outcome-digest", "only", "-j", "8"]);
    // Room for every reader of the program, and none for one that holds 1 GiB.
    command.args(more);
    command.args(["--memory", "3G", "--observer-memory", "768M", "--observer-timeout", "15"]);
    for (option, path) in [
        ("--policy", root.join("policy")),
        ("--db", root.join("compile_commands.json")),
        ("--owned", root.join("src")),
        ("--store", out.join("store")),
        ("--summary", out.join("summary.json")),
        ("--patch", out.join("final.patch")),
        ("--vfs", out.join("vfs.json")),
        ("--rounds-dir", out.join("rounds")),
    ] {
        command.arg(option).arg(path);
    }
    let ran = command.output().unwrap();
    let [stdout, stderr] = [ran.stdout, ran.stderr].map(|b| String::from_utf8(b).unwrap());
    let read = |name: &str| fs::read_to_string(out.join(name)).ok();
    let summary = read("summary.json").unwrap_or_else(|| panic!("{drive:?}: {stdout}\n{stderr}"));
    let summary = without_measures(&json::parse(summary.as_bytes()).unwrap());
    let files = [
        Some(stdout),
        read("final.patch"),
        read("vfs.json"),
        read("rounds/conflicts.json"),
        read("rounds/conflicts.txt"),
        Some(format!("{summary:?}")),
    ];
    (Ended { code: ran.status.code(), files }, stderr)
}

/// The program of these files, in which `Common` stays.
pub(super) fn program(tag: &str, files: &[(String, String)]) -> case_scratch::Scratch {
    let root = case_scratch::Scratch::in_test_root_or_temp(tag).unwrap().canonicalized().unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let (cc, dir) = (oracle::oracle().as_command_word(), src.display());
    let mut db = Vec::new();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
        if Path::new(name).extension().is_some_and(|e| e == "cpp") {
            db.push(format!(
                r#"{{"directory":"{dir}","file":"{dir}/{name}","arguments":["{}","-std=c++20","-c","{dir}/{name}"]}}"#,
                cc.display()
            ));
        }
    }
    fs::write(root.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    fs::write(root.join("policy"), "stay legacy::Common\n").unwrap();
    root
}

pub(super) fn check() {
    let mut files = vec![("common.h".to_owned(), HEADER.to_owned())];
    for unit in UNITS {
        let name = unit.strip_suffix(".cpp").unwrap();
        let main = if name == "m" { "int main() { return 0; }\n" } else { "" };
        let text = format!(
            "#include \"common.h\"\nnamespace legacy {{ int of_{name}(int x) {{ Common c{{x}}; \
             return c.v + pick(x) + use(2L); }} }}\n{main}"
        );
        files.push((unit.to_owned(), text));
    }
    let root = program("wp1015", &files);
    let src = root.join("src");

    let all = UNITS.len();
    let (want, said) = run(&root, "write:/no reader");
    assert_eq!((want.code, said.len()), (Some(0), 2), "{want:?} {said:?}");
    let [out, patch, ..] = &want.files;
    assert!(out.as_ref().unwrap().starts_with("moved 9/13, declared stays 1,"), "{out:?}");
    assert!(patch.as_ref().unwrap().contains("+namespace acme {"), "{patch:?}");

    for (lose, lost, why) in [
        // Every reader.
        ("write:.cpp", all, "/answers/missing/"),
        ("start:.cpp", all, "the worker ended without answering (exit status: 3)"),
        ("crash:/c.cpp", 1, "the worker ended without answering (signal: 6"),
        ("memory:/d.cpp", 1, "exceeded the cap of 805306368 bytes"),
        ("time:/e.cpp", 1, "killed: exceeded the observer timeout of 15s"),
    ] {
        let (ended, said) = run(&root, lose);
        assert_eq!(ended, want, "{lose}: {said:?}");
        let (counts, here) = said.split_at(2);
        assert_eq!(counts[0], format!("re-read 0 of {all} readers"));
        let done = format!("re-read {} of {all} readers in ", all - lost);
        assert!(counts[1].starts_with(&done), "{lose}: {said:?}");
        let (_, reader) = lose.split_once(':').unwrap();
        let names: Vec<_> = UNITS.iter().map(|u| src.join(u).display().to_string()).collect();
        let mut names: Vec<_> = names.iter().filter(|n| n.ends_with(reader)).collect();
        assert_eq!((names.len(), here.len()), (lost, lost), "{lose}: {said:?}");
        for line in here {
            let line = line.strip_prefix("read in this process: ").unwrap();
            let (name, cause) = line.split_once(": ").unwrap();
            assert!(cause.contains(why), "{lose}: {line}");
            names.retain(|n| *n != name);
        }
        assert!(names.is_empty(), "{lose}: {names:?}");
    }
}
