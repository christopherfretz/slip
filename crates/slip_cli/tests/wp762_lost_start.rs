//! The first start of verify workers of a real `slip migrate run` is lost,
//! and the pool starts them again. The run ends as an undisturbed one, or it
//! says that evidence was lost. It never reads what the first start left.
#![forbid(unsafe_code)]

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
#[path = "../../../tests/common/lost_programs.rs"]
mod lost_programs;
#[path = "../../../tests/common/lost_start.rs"]
mod lost_start;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs};

use lost_programs::{GATE, JUDGE, MACRO};
use slip_model::json::{self, Value};

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const ENGINE: [&str; 4] = ["--judged-control", "--judge-rounds", "40", "--closed-world"];
const LADDERS: [&str; 5] = ["--site-ladders", "--judge-rounds", "10", "--passes", "4"];
const ORDINARY: [&str; 2] = ["--judge-rounds", "10"];
/// Two workers of 250 MB together are more than the run may use.
const SMALL: [&str; 8] =
    ["-j", "2", "--memory", "400M", "--estimate-base", "1", "--estimate-per-byte", "0"];

type Files = [(&'static str, &'static str)];

const CASES: [(&str, fn()); 7] = [
    ("wp762_engine_with_every_reader_started_again_is_as_it_was", || {
        again(&ENGINE, &MACRO, &["once", "mute"]);
        again(&ENGINE, &JUDGE, &["mute"]);
    }),
    ("wp762_ladders_with_every_reader_started_again_are_as_they_were", || {
        again(&LADDERS, &MACRO, &["once", "mute"]);
    }),
    ("wp762_ordinary_run_with_every_reader_started_again_is_as_it_was", || {
        again(&ORDINARY, &JUDGE, &["once", "mute"]);
        again(&ORDINARY, &GATE, &["once", "mute"]);
    }),
    ("wp762_readers_stopped_for_memory_leave_the_run_as_it_was", stopped_for_memory),
    ("wp762_a_first_worker_that_lives_on_changes_nothing", lives_on),
    ("wp762_a_second_start_that_cannot_write_is_lost", two_writers),
    ("wp762_a_killed_run_with_the_same_process_id_leaves_nothing", leftover),
];

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let Some(code) = lost_start::inner(&args) {
        return code;
    }
    let list = args.iter().any(|a| a == "--list");
    let mut count = 0;
    for (name, case) in CASES {
        if args.iter().any(|a| {
            a == "--ignored"
                || (!a.as_encoded_bytes().starts_with(b"-") && !name.contains(a.to_str().unwrap()))
        }) {
            continue;
        }
        if list {
            println!("{name}: test");
        } else {
            println!("running {name}");
            case();
            println!("test {name} ... ok");
        }
        count += 1;
    }
    if list {
        println!("\n{count} tests, 0 benchmarks");
    } else {
        println!(
            "\ntest result: ok. {count} passed; 0 failed; 0 ignored; 0 measured; {} filtered out",
            CASES.len() - count
        );
    }
    ExitCode::SUCCESS
}

struct Project {
    root: case_scratch::Scratch,
    options: Vec<&'static str>,
}

struct Run {
    code: Option<i32>,
    patch: String,
    out: String,
    err: String,
    /// The summary, the record of each round and the overlay, without times
    /// and sizes of processes.
    figures: Vec<(String, Value)>,
    dir: PathBuf,
}

impl Project {
    fn new(options: &[&'static str], files: &Files, standard: &str) -> Project {
        let root =
            case_scratch::Scratch::in_test_root_or_temp("wp762").unwrap().canonicalized().unwrap();
        let src = root.join("src");
        fs::create_dir_all(src.join("dep")).unwrap();
        for (name, text) in files {
            fs::write(src.join(name), text).unwrap();
        }
        let cc = oracle::oracle().as_command_word().display();
        let dir = src.display();
        let units = files.iter().filter(|(name, _)| is_unit(name));
        let db: Vec<_> = units.map(|(file, _)| format!(
            r#"{{"directory":"{dir}","file":"{dir}/{file}","arguments":["{cc}","-std={standard}","-c","{dir}/{file}"]}}"#
        )).collect();
        fs::write(root.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
        Project { root, options: options.to_vec() }
    }

    /// One run in a directory of its own that loses the starts `lose` names.
    fn run(&self, name: &str, lose: &str) -> Run {
        self.start(name, lose, proc::program(env::current_exe().unwrap()))
    }

    fn start(&self, name: &str, lose: &str, mut slip: std::process::Command) -> Run {
        let dir = self.root.join(name);
        fs::create_dir_all(dir.join("marks")).unwrap();
        let src = self.root.join("src");
        slip.args(["migrate", "run"]);
        if !self.options.contains(&"-j") {
            slip.args(["-j", "1"]);
        }
        // The two workers of `-j 2` run at once, however busy the machine is.
        slip.env_remove("MAKEFLAGS")
            .env_remove("CARGO_MAKEFLAGS")
            .env("SLIP_HARNESS", "1")
            .env(lost_start::LOSE, lose)
            .env(lost_start::MARKS, dir.join("marks"))
            .args(["--from", "legacy", "--to", "acme"])
            .args(&self.options);
        for (option, path) in [
            ("--db", self.root.join("compile_commands.json")),
            ("--owned", src.clone()),
            ("--readonly", src.join("dep")),
            ("--relative-to", src),
            ("--store", dir.join("store")),
            ("--summary", dir.join("summary.json")),
            ("--rounds-dir", dir.join("rounds")),
            ("--vfs", dir.join("vfs.json")),
            ("--patch", dir.join("final.patch")),
        ] {
            slip.arg(option).arg(path);
        }
        let output = slip.output().unwrap();
        let text =
            |bytes| String::from_utf8(bytes).unwrap().replace(dir.to_str().unwrap(), "<run>");
        let (out, err) = (text(output.stdout), text(output.stderr));
        let mut files = vec!["summary.json".to_owned(), "vfs.json".to_owned()];
        for round in fs::read_dir(dir.join("rounds")).unwrap_or_else(|e| panic!("{e}: {err}")) {
            files.push(format!("rounds/{}", round.unwrap().file_name().into_string().unwrap()));
        }
        files.sort();
        let figures = files.into_iter().map(|file| {
            let bytes = fs::read(dir.join(&file)).unwrap_or_else(|e| panic!("{file}: {e}: {err}"));
            (file, untimed(json::parse(&text(bytes).into_bytes()).unwrap()))
        });
        Run {
            code: output.status.code(),
            patch: fs::read_to_string(dir.join("final.patch")).unwrap(),
            figures: figures.collect(),
            out,
            err,
            dir,
        }
    }
}

fn is_unit(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|e| e == "cpp")
}

fn untimed(value: Value) -> Value {
    const NOT_FIXED: [&str; 4] = ["wall_ns", "verify_cpu_ns", "peak_rss_max", "peak_rss_sum"];
    match value {
        Value::Object(members) => Value::Object(
            members
                .into_iter()
                .filter(|(name, _)| !NOT_FIXED.contains(&name.as_str()))
                .map(|(name, value)| (name, untimed(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(untimed).collect()),
        other => other,
    }
}

impl Run {
    fn marks(&self, name: &str) -> Vec<String> {
        let text = fs::read_to_string(self.dir.join("marks").join(name)).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    /// Each verify job of the run, named by round and unit.
    fn verify_jobs(&self) -> Vec<String> {
        let mut jobs = self.marks("jobs");
        jobs.retain(|job| job.starts_with("verify"));
        jobs.sort();
        jobs.dedup();
        jobs
    }

    /// The jobs that were started again, and whether a process of the first
    /// start was there when the second began.
    fn started_again(&self) -> (Vec<String>, bool) {
        let before = self.marks("before");
        let mut jobs: Vec<_> =
            before.iter().map(|l| l.split(' ').next().unwrap().to_owned()).collect();
        jobs.sort();
        jobs.dedup();
        (jobs, before.iter().any(|l| l.ends_with(" true")))
    }

    fn summary(&self) -> &Value {
        &self.figures.iter().find(|(name, _)| name == "summary.json").unwrap().1
    }
}

fn undisturbed(project: &Project) -> Run {
    let good = project.run("good", "");
    assert_eq!(good.code, Some(0), "{}", good.err);
    assert!(good.patch.contains("acme"), "{}", good.patch);
    assert_eq!(good.started_again().0, [""; 0]);
    good
}

fn same(good: &Run, run: &Run, what: &str) {
    let mut what = what.to_owned();
    write!(what, ": {}{}", run.out, run.err).unwrap();
    assert_eq!(run.code, Some(0), "{what}");
    assert_eq!(good.patch, run.patch, "{what}");
    assert_eq!((&good.out, &good.err), (&run.out, &run.err), "{what}");
    assert_eq!(good.figures, run.figures, "{what}");
}

/// Every verify worker of every image loses its first start. So the reader
/// of each image is lost once, and the run does not stop at the first.
fn again(options: &[&'static str], files: &Files, ends: &[&str]) {
    for standard in STANDARDS {
        let project = Project::new(options, files, standard);
        let good = undisturbed(&project);
        for end in ends {
            let run = project.run(end, &format!("verify:*:{end}"));
            let what = format!("{options:?} {standard} {end}");
            same(&good, &run, &what);
            assert_eq!(run.started_again(), (good.verify_jobs(), false), "{what}");
        }
    }
}

/// Both readers of an image run, and one is stopped after it wrote its
/// evidence. The run has three images, the last of them the gate's.
fn stopped_for_memory() {
    let options = [&ENGINE[..], &SMALL].concat();
    for (round, standard) in STANDARDS.into_iter().enumerate() {
        let project = Project::new(&options, &MACRO, standard);
        let good = undisturbed(&project);
        assert!(good.verify_jobs().last().unwrap().starts_with("verify2:"));
        let run = project.run("memory", &format!("verify{round}:*:memory"));
        same(&good, &run, standard);
        assert_eq!(run.marks("not-stopped"), [""; 0], "{standard}");
        let (jobs, alive) = run.started_again();
        assert_eq!((jobs.len(), alive), (1, false), "{standard}: {jobs:?}");
    }
}

/// A worker that says that it failed is started again before it has ended.
fn lives_on() {
    let project = Project::new(&ENGINE, &MACRO, "c++20");
    let good = undisturbed(&project);
    let run = project.run("failed", "verify:*:failed");
    same(&good, &run, "failed");
    assert_eq!(run.started_again(), (good.verify_jobs(), true));
}

/// The first start wrote its file and died before it answered. The second
/// answers, and cannot write that file.
fn two_writers() {
    for (options, files, job, file, whole) in [
        (&ENGINE[..], &MACRO[..], "verify0:m.cpp", ".ladder", false),
        (&ENGINE, &MACRO, "verify2:m.cpp", ".placement", true),
        (&ENGINE, &JUDGE, "verify0:other.cpp", ".points", true),
        (&ORDINARY, &JUDGE, "verify0:m.cpp", "", false),
    ] {
        let project = Project::new(options, files, "c++20");
        let good = undisturbed(&project);
        let run = project.run("block", &format!("{job}:block{file}"));
        let what = format!("{options:?} {job} {file:?}: {}{}", run.out, run.err);
        assert_eq!(run.started_again(), (vec![job.to_owned()], false), "{what}");
        assert_ne!(run.marks("blocked"), [""; 0], "{what}");
        assert_eq!(run.code, Some(70), "{what}");
        let stop = run.summary().get("stop_reason").and_then(Value::as_str);
        assert_eq!(stop, Some("evidence_incomplete"), "{what}");
        let lost = run.summary().get("evidence_lost").unwrap().as_array().unwrap();
        assert_eq!(lost.len(), 1, "{what}");
        let unit = job.split_once(':').unwrap().1;
        let main = lost[0].get("main").unwrap().as_str().unwrap();
        assert!(main.ends_with(&format!("/{unit}")), "{what}");
        if whole {
            assert_eq!(good.patch, run.patch, "{what}");
        }
    }
}

/// A run killed at once leaves its scratch directory. The process id of the
/// next run on the same store can be the same, as in a container.
fn leftover() {
    let project = Project::new(&ENGINE, &MACRO, "c++20");
    let good = undisturbed(&project);
    let store = project.root.join("again/store");
    fs::create_dir_all(&store).unwrap();
    fs::copy(good.dir.join("store/VERSION"), store.join("VERSION")).unwrap();
    // `exec` keeps the process id of the shell.
    let mut shell = proc::tool("sh");
    shell
        .arg("-c")
        .arg("mkdir -p \"$0/$$.d/verify-diagnostics-0\"; exec \"$@\"")
        .arg(store.join("tmp"))
        .arg(env::current_exe().unwrap());
    let run = project.start("again", "", shell);
    same(&good, &run, "leftover");
}
