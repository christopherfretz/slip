//! `spec/exec.md` §8 through the built executable: the commands, their
//! output and every exit status of §8.5, over fixture projects written to
//! a temporary directory (self-contained sources: no system headers).
//!
//! Each test has its own directory and store. Every wait on a child
//! process or a condition is bounded; none is a fixed sleep.

#[path = "../../../tests/common/executable.rs"]
mod executable;

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::ffi::OsStr;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use slip_exec::worker::{FRAME_MAX, PROTOCOL, ToCoordinator, read_frame};
use slip_model::text_escape::{escape, unescape};
use slip_model::{
    Digest, End, Excluded, Phase, Plan, Reason, RunRecord, Shard, Status, formats, json,
};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

/// The bound on one `slip` command (a debug build parsing a few small
/// translation units takes well under a second each).
const BOUND: Duration = Duration::from_mins(2);

/// A fixture project, removed on drop.
struct Fixture {
    root: case_scratch::Scratch,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let root = case_scratch::Scratch::in_temp(&format!("slip-cli-{name}"))
            .unwrap()
            .canonicalized()
            .unwrap();
        Fixture { root }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    /// A compilation database at `rel` whose entries are `(file, command)`
    /// in the fixture's root.
    fn db(&self, rel: &str, entries: &[(&str, &str)]) -> PathBuf {
        let dir = json_string(self.root.to_str().unwrap());
        let items: Vec<String> = entries
            .iter()
            .map(|(file, command)| {
                format!(
                    "{{\"directory\": {dir}, \"file\": {}, \"command\": {}}}",
                    json_string(file),
                    json_string(command)
                )
            })
            .collect();
        self.write(rel, &format!("[\n{}\n]\n", items.join(",\n")))
    }

    /// A project of `n` clean translation units `src/u<i>.cpp`, plus a link
    /// step (`not_a_compile`), in `cdb.json`.
    fn clean_project(&self, n: usize) -> PathBuf {
        let mut entries = Vec::new();
        let mut owned = Vec::new();
        for i in 0..n {
            self.write(
                &format!("src/u{i}.cpp"),
                &format!("#include \"common.h\"\nint f{i}() {{ return common() + {i}; }}\n"),
            );
            owned.push((format!("src/u{i}.cpp"), format!("clang++ -std=c++17 -c src/u{i}.cpp")));
        }
        self.write("src/common.h", "#pragma once\ninline int common() { return 1; }\n");
        for (f, c) in &owned {
            entries.push((f.as_str(), c.as_str()));
        }
        entries.push(("app", "clang++ src/u0.o -o app"));
        self.db("cdb.json", &entries)
    }

    fn slip(&self, args: &[&str]) -> Out {
        let mut cmd = proc::program(SLIP);
        cmd.args(args).current_dir(&self.root);
        run_bounded(cmd)
    }

    fn store(&self) -> PathBuf {
        self.path("store")
    }
}

fn json_string(s: &str) -> String {
    json::write_compact(&json::Value::Str(s.to_owned())).unwrap()
}

/// What a finished `slip` did.
#[derive(Debug)]
struct Out {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

impl Out {
    fn code(&self) -> Option<i32> {
        self.status.code()
    }

    fn lines(&self) -> Vec<&str> {
        self.stdout.lines().collect()
    }

    /// The value of the stdout line `<key> <value>`.
    fn value(&self, key: &str) -> Option<&str> {
        self.stdout.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
    }

    fn plan_id(&self) -> String {
        self.value("plan").expect("a plan line").to_owned()
    }
}

/// Runs `cmd` with its output captured, killing it if it outlives
/// [`BOUND`].
fn run_bounded(mut cmd: Command) -> Out {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("start slip");
    let stdout = reader(child.stdout.take().unwrap());
    let stderr = reader(child.stderr.take().unwrap());
    let status = wait_bounded(&mut child, BOUND);
    Out { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }
}

fn reader(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = r.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn wait_bounded(child: &mut Child, bound: Duration) -> ExitStatus {
    let deadline = Instant::now() + bound;
    let mut pause = Duration::from_millis(1);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("slip did not finish within {bound:?}");
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(25));
    }
}

/// Polls `condition` until it holds, at most `bound`.
fn wait_until(what: &str, bound: Duration, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + bound;
    let mut pause = Duration::from_millis(1);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out after {bound:?} waiting for {what}");
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(25));
    }
}

fn plan_in_store(store: &Path, id: &str) -> Plan {
    let bytes = std::fs::read(store.join("plans").join(format!("{id}.plan"))).unwrap();
    Plan::from_bytes(&bytes).expect("a valid plan")
}

fn excluded_lines(n: [u64; 6]) -> Vec<String> {
    [
        "not_a_compile",
        "unsupported_language",
        "unsupported_flag",
        "missing_file",
        "malformed_entry",
        "unsupported_compiler",
    ]
    .iter()
    .zip(n)
    .map(|(r, n)| format!("excluded {r} {n}"))
    .collect()
}

/// The summary lines of §8.2 must be these, in this order.
fn assert_summary(out: &Out, selected: u64, shards: [u64; 4], jobs: [u64; 5]) {
    let lines = out.lines();
    let start = lines.iter().position(|l| l.starts_with("selected ")).expect("selected line");
    let mut expected = vec![format!("selected {selected}")];
    for (name, n) in ["ok", "diagnosed", "rejected", "failed"].iter().zip(shards) {
        expected.push(format!("shard {name} {n}"));
    }
    for (name, n) in
        ["completed", "crashed", "killed_memory", "killed_time", "cancelled"].iter().zip(jobs)
    {
        expected.push(format!("job {name} {n}"));
    }
    let got: Vec<&str> = lines[start..start + expected.len()].to_vec();
    assert_eq!(got, expected, "{}", out.stdout);
    let rest = &lines[start + expected.len()..];
    let wall = rest[0].strip_prefix("wall ").expect("wall line");
    let (secs, millis) = wall.split_once('.').expect("three decimals");
    assert!(secs.parse::<u64>().is_ok() && millis.len() == 3, "{wall}");
    let run = rest.last().unwrap().strip_prefix("run ").expect("run line last");
    assert!(Path::new(run).is_file(), "{run}");
    if rest.len() == 3 {
        let peak = rest[1].strip_prefix("peak_rss ").expect("peak_rss line");
        let (bytes, main) = peak.split_once(' ').unwrap();
        assert!(bytes.parse::<u64>().unwrap() > 0, "{peak}");
        assert!(Path::new(main).is_file(), "{peak}");
    } else {
        assert_eq!(rest.len(), 2, "{}", out.stdout);
    }
}

/// The run record of `out` validates and accounts for `selected` observers;
/// `slip parse` runs round 0 and its record says so (`spec/model.md` §9).
fn run_record(out: &Out) -> RunRecord {
    let path = unescape(out.value("run").unwrap().as_bytes()).expect("escaped run path");
    let bytes = std::fs::read(Path::new(OsStr::from_bytes(&path))).unwrap();
    let record = RunRecord::from_bytes(&bytes).expect("the run record validates");
    record.validate().unwrap();
    assert_eq!(record.run.round, 0);
    record
}

#[test]
fn parse_escapes_paths_and_publishes_a_run_despite_an_excluded_compiler() {
    let f = Fixture::new("escaped-run");
    let main = "main\nrun source.cpp";
    let store = r"store\records";
    let main_path = f.write(main, "int f() { return 1; }\n");
    f.write("excluded.cpp", "int excluded() { return 2; }\n");
    let file = json_string(main);
    let dir = json_string(f.root.to_str().unwrap());
    f.write(
        "cdb.json",
        &format!(
            r#"[
  {{"directory":{dir},"file":{file},"arguments":["clang++","-std=c++20","-c",{file}]}},
  {{"directory":{dir},"file":"excluded.cpp","arguments":["cl","/c","excluded.cpp"]}}
]"#
        ),
    );
    let out = f.slip(&["parse", "--db", "cdb.json", "--store", store, "-j", "1"]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(out.value("excluded unsupported_compiler"), Some("1"));
    assert_eq!(out.value("shard ok"), Some("1"));
    assert_eq!(out.lines().iter().filter(|line| line.starts_with("run ")).count(), 1, "{out:?}");
    let id = out.plan_id();
    let root = escape(f.root.as_os_str().as_encoded_bytes());
    let run = out.value("run").expect("run path");
    let (prefix, _) = run.rsplit_once('/').expect("run record file");
    assert_eq!(prefix, format!(r"{root}/store\x5crecords/runs/{id}"), "{out:?}");
    let record = run_record(&out);
    assert_eq!(record.run.plan, Digest::from_hex(&id).unwrap());
    assert_eq!(record.run.phase, Phase::Map);

    let (peak, path) = out.value("peak_rss").unwrap().split_once(' ').unwrap();
    let peak = peak.parse::<u64>().unwrap();
    assert!(peak > 0);
    assert_eq!(record.jobs[0].peak_rss, peak);
    assert_eq!(path, format!(r"{root}/main\x0arun source.cpp"));
    assert_eq!(unescape(path.as_bytes()).unwrap(), main_path.as_os_str().as_encoded_bytes());

    let plan = plan_in_store(&f.path(store), &id);
    assert_eq!(
        plan.excluded,
        [Excluded {
            configuration: 0,
            entry: 1,
            file: b"excluded.cpp".to_vec(),
            reason: Reason::UnsupportedCompiler,
            detail: "`cl` is not a GCC/clang-style compiler".to_owned(),
        }]
    );
}

// ----- plan (§8.1) --------------------------------------------------------------

// §8.1: the output lines, which name the closed world unless `--open-world`
// is given; the plan is in the store; `dump` of it is JSON that reads back to
// the same bytes; status 0 with only `not_a_compile` excluded.
#[test]
fn s8_1_plan_output_store_and_dump() {
    let f = Fixture::new("plan");
    f.clean_project(3);
    let plan = |options: &[&str]| {
        let args = ["plan", "--db", "cdb.json", "--store", "store", "-j", "2"];
        f.slip(&[&args[..], options].concat())
    };
    let default = plan(&[]);
    assert_eq!(default.code(), Some(0), "{default:?}");
    let mut expected = vec![
        format!("plan {}", default.plan_id()),
        "observers 3".to_owned(),
        "closed_world true".to_owned(),
    ];
    expected.extend(excluded_lines([1, 0, 0, 0, 0, 0]));
    assert_eq!(default.lines(), expected);
    // `--closed-world` says what holds without it.
    assert_eq!(plan(&["--closed-world"]).lines(), expected);

    let out = plan(&["--open-world"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let id = out.plan_id();
    assert!(Digest::from_hex(&id).is_some(), "{id}");
    assert_ne!(id, default.plan_id());
    let mut expected = vec![format!("plan {id}"), "observers 3".to_owned()];
    expected.extend(excluded_lines([1, 0, 0, 0, 0, 0]));
    assert_eq!(out.lines(), expected);

    let file = f.store().join("plans").join(format!("{id}.plan"));
    let plan = plan_in_store(&f.store(), &id);
    assert_eq!(plan.observers.len(), 3);
    assert_eq!(plan.tool_slip, env!("CARGO_PKG_VERSION"));

    let dumped = f.slip(&["dump", file.to_str().unwrap()]);
    assert_eq!(dumped.code(), Some(0), "{dumped:?}");
    let value = json::parse(dumped.stdout.as_bytes()).expect("dump is JSON");
    assert_eq!(formats::undump(&value).unwrap(), std::fs::read(&file).unwrap());
}

// §8.1: the plan does not depend on the number of hashing threads.
#[test]
fn s8_1_same_plan_for_any_j() {
    let f = Fixture::new("plan-j");
    f.clean_project(6);
    let one = f.slip(&["plan", "--db", "cdb.json", "--store", "store", "-j1"]);
    let four = f.slip(&["plan", "--db=cdb.json", "--store=store", "-j", "4"]);
    assert_eq!((one.code(), four.code()), (Some(0), Some(0)), "{one:?} {four:?}");
    assert_eq!(one.plan_id(), four.plan_id());
}

// §8.5: `plan` is 1 when an entry is excluded for a reason other than
// `not_a_compile`, and so is `parse --db`.
#[test]
fn s8_5_plan_findings() {
    let f = Fixture::new("plan-excluded");
    f.write("src/a.cpp", "int a() { return 0; }\n");
    f.write("src/b.cu", "end\n");
    f.db(
        "cdb.json",
        &[
            ("src/a.cpp", "clang++ -c src/a.cpp"),
            ("src/b.cu", "nvcc -c src/b.cu"),
            ("src/gone.cpp", "clang++ -c src/gone.cpp"),
        ],
    );
    let out = f.slip(&["plan", "--db", "cdb.json", "--store", "store"]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(out.value("observers"), Some("1"));
    let excluded: Vec<&str> =
        out.lines().into_iter().filter(|l| l.starts_with("excluded ")).collect();
    assert_eq!(excluded, excluded_lines([0, 1, 0, 1, 0, 0]), "{}", out.stdout);

    // `parse --db`: the plan's findings make it 1 although every shard is
    // `ok`.
    let out = f.slip(&["parse", "--db", "cdb.json", "--store", "store"]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_summary(&out, 1, [1, 0, 0, 0], [1, 0, 0, 0, 0]);

    // `not_a_compile` alone is not a finding.
    f.db("link.json", &[("src/a.cpp", "clang++ -c src/a.cpp"), ("app", "clang++ a.o -o app")]);
    let out = f.slip(&["plan", "--db", "link.json", "--store", "store"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(out.value("excluded not_a_compile"), Some("1"));
}

/// Commands of another language are said in one line, however many, and are no
/// finding. Preprocessed ones can include C headers: with builds that the
/// database does not show they are one.
#[test]
fn s8_1_a_plan_counts_the_commands_of_another_language() {
    let f = Fixture::new("plan-other-language");
    f.write("src/a.cpp", "int a() { return 0; }\n");
    for file in ["src/b.f90", "src/c.f90", "src/d.F90"] {
        f.write(file, "end\n");
    }
    let plain = [
        ("src/a.cpp", "clang++ -c src/a.cpp"),
        ("src/b.f90", "gfortran -std=legacy -c src/b.f90"),
        ("src/c.f90", "gfortran -Jmod -c src/c.f90"),
    ];
    let all = [&plain[..], &[("src/d.F90", "gfortran -cpp -c src/d.F90")]].concat();
    let head = |n: u64| format!("{n} Fortran command(s) not read, the first src/b.f90");
    let tail = "1 preprocessed Fortran command(s) among them; they can include C headers; \
                the first src/d.F90";
    for (entries, open, code) in
        [(&plain[..], false, 0), (&plain, true, 0), (&all, false, 0), (&all, true, 1)]
    {
        f.db("cdb.json", entries);
        for command in ["plan", "parse"] {
            let mut args = vec![command, "--db", "cdb.json", "--store", "store"];
            args.extend(open.then_some("--open-world"));
            let out = f.slip(&args);
            assert_eq!(out.code(), Some(code), "{open}: {out:?}");
            let mut expected = excluded_lines([0; 6]);
            let n = entries.len() as u64 - 1;
            expected.push(format!("excluded other_language {n}"));
            expected.push(head(n));
            expected.extend((n == 3).then(|| tail.to_owned()));
            let said = out
                .lines()
                .into_iter()
                .filter(|l| l.starts_with("excluded ") || l.contains("Fortran"));
            assert_eq!(said.collect::<Vec<_>>(), expected, "{open}: {}", out.stdout);
        }
    }
}

// ----- parse (§8.2) -------------------------------------------------------------

// §8.2, §8.5: all `ok` is status 0 with every summary line; every selected
// observer has a shard that `dump` renders; the run record validates.
#[test]
fn s8_2_parse_db_all_ok() {
    let f = Fixture::new("parse-ok");
    f.clean_project(3);
    let out = f.slip(&["parse", "--db", "cdb.json", "--store", "store", "-j", "2"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let id = out.plan_id();
    assert_eq!(out.lines().iter().filter(|l| l.starts_with("plan ")).count(), 1, "not repeated");
    assert_eq!(out.value("observers"), Some("3"));
    assert_summary(&out, 3, [3, 0, 0, 0], [3, 0, 0, 0, 0]);
    assert!(out.value("peak_rss").is_some(), "a worker reports its peak: {}", out.stdout);

    let plan = plan_in_store(&f.store(), &id);
    let record = run_record(&out);
    assert_eq!(record.jobs.len(), 3);
    assert!(record.jobs.iter().all(|j| j.end == End::Completed));
    for o in &plan.observers {
        let shard =
            f.store().join("shards").join(&id).join("map.0").join(format!("{}.shard", o.id));
        let s = Shard::from_bytes(&std::fs::read(&shard).unwrap()).unwrap();
        assert_eq!(s.outcome.status, Status::Ok);
        let dumped = f.slip(&["dump", shard.to_str().unwrap()]);
        assert_eq!(dumped.code(), Some(0), "{dumped:?}");
        assert!(dumped.stdout.contains("\"SHRD\""), "{}", dumped.stdout);
    }
    // The lock is gone and `tmp/` is empty after the run.
    assert!(!f.store().join("lock").exists());
    assert_eq!(std::fs::read_dir(f.store().join("tmp")).unwrap().count(), 0);
}

// §8.2, §8.5: one translation unit with an error is status 1, `shard
// diagnosed 1` and its `slip: diagnosed: <file>: …` line.
#[test]
fn s8_2_parse_db_diagnosed() {
    let f = Fixture::new("parse-diag");
    f.clean_project(2);
    let bad = f.write("src/bad.cpp", "int bad() { return undeclared_name; }\n");
    let cdb = std::fs::read_to_string(f.path("cdb.json")).unwrap();
    let dir = json_string(f.root.to_str().unwrap());
    let cdb = cdb.replacen(
        "[\n",
        &format!(
            "[\n{{\"directory\": {dir}, \"file\": \"src/bad.cpp\", \"command\": \"clang++ -c src/bad.cpp\"}},\n"
        ),
        1,
    );
    f.write("cdb.json", &cdb);
    let out = f.slip(&["parse", "--db", "cdb.json", "--store", "store"]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_summary(&out, 3, [2, 1, 0, 0], [3, 0, 0, 0, 0]);
    let line = format!("slip: diagnosed: {}: ", bad.display());
    let lines: Vec<&str> = out.stderr.lines().filter(|l| l.starts_with("slip: ")).collect();
    assert_eq!(lines.len(), 1, "{}", out.stderr);
    assert!(lines[0].starts_with(&line), "{}", out.stderr);
    assert!(lines[0].contains("undeclared_name"), "{}", out.stderr);
    run_record(&out);
}

// §8.2: `--plan` by id prefix and by file; an unknown and an ambiguous
// prefix are status 3.
#[test]
fn s8_2_parse_plan_by_prefix_and_file() {
    let f = Fixture::new("parse-plan");
    f.clean_project(2);
    let planned = f.slip(&["plan", "--db", "cdb.json", "--store", "store"]);
    assert_eq!(planned.code(), Some(0), "{planned:?}");
    let id = planned.plan_id();

    let out = f.slip(&["parse", "--plan", &id[..8], "--store", "store"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(out.lines()[0], format!("plan {id}"));
    assert!(out.value("observers").is_none(), "no plan-building lines: {}", out.stdout);
    assert_summary(&out, 2, [2, 0, 0, 0], [2, 0, 0, 0, 0]);

    // By file, into a fresh store: read, validated, published.
    let copy = f.path("elsewhere/my.plan");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::copy(f.store().join("plans").join(format!("{id}.plan")), &copy).unwrap();
    let out = f.slip(&["parse", "--plan", copy.to_str().unwrap(), "--store", "store2"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(out.plan_id(), id);
    assert!(f.path("store2/plans").join(format!("{id}.plan")).is_file());

    // Unknown: an id whose first digit differs.
    let flipped = format!("{}{}", if id.starts_with('0') { '1' } else { '0' }, &id[1..8]);
    let out = f.slip(&["parse", "--plan", &flipped, "--store", "store"]);
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert_eq!(out.stderr.lines().count(), 1, "{}", out.stderr);
    assert!(out.stderr.starts_with(&format!("slip: plan {flipped}: ")), "{}", out.stderr);

    // Ambiguous: a second plan file whose name shares 63 digits.
    let last = id.chars().last().unwrap();
    let twin = format!("{}{}", &id[..63], if last == '0' { '1' } else { '0' });
    std::fs::copy(
        f.store().join("plans").join(format!("{id}.plan")),
        f.store().join("plans").join(format!("{twin}.plan")),
    )
    .unwrap();
    let out = f.slip(&["parse", "--plan", &id[..63], "--store", "store"]);
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert_eq!(out.stderr.lines().count(), 1, "{}", out.stderr);
    assert!(out.stderr.contains(&id) && out.stderr.contains(&twin), "{}", out.stderr);

    // A file that is not a plan.
    let out = f.slip(&["parse", "--plan", "cdb.json", "--store", "store"]);
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert!(out.stderr.starts_with("slip: cdb.json: "), "{}", out.stderr);
}

// §8.2: `--only` keeps observers whose main file contains a substring,
// `--limit` the first n in plan order; a selection that keeps nothing
// warns and is status 0.
#[test]
fn s8_2_only_and_limit() {
    let f = Fixture::new("parse-only");
    f.clean_project(3);
    let out = f.slip(&["parse", "--db", "cdb.json", "--store", "store", "--only", "u1.cpp"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_summary(&out, 1, [1, 0, 0, 0], [1, 0, 0, 0, 0]);
    let record = run_record(&out);
    let plan = plan_in_store(&f.store(), &out.plan_id());
    let u1 = plan.observers.iter().find(|o| o.main.path.ends_with(b"u1.cpp")).unwrap();
    assert_eq!(record.jobs[0].observer, u1.id);

    let out = f.slip(&[
        "parse",
        "--db",
        "cdb.json",
        "--store",
        "store",
        "--only",
        "u0",
        "--only=u2",
        "--limit",
        "1",
    ]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_summary(&out, 1, [1, 0, 0, 0], [1, 0, 0, 0, 0]);
    let first = plan
        .observers
        .iter()
        .find(|o| o.main.path.ends_with(b"u0.cpp") || o.main.path.ends_with(b"u2.cpp"))
        .unwrap();
    assert_eq!(run_record(&out).jobs[0].observer, first.id, "the first in plan order");

    let out = f.slip(&["parse", "--db", "cdb.json", "--store", "store", "--only", "nothing"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(out.stderr.contains("slip: warning: the selection keeps none"), "{}", out.stderr);
    assert_summary(&out, 0, [0, 0, 0, 0], [0, 0, 0, 0, 0]);

    let out = f.slip(&["parse", "--db", "cdb.json", "--store", "store", "--limit", "0"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_summary(&out, 0, [0; 4], [0; 5]);
}

// ----- exit statuses (§8.5) -----------------------------------------------------

/// Status 2: one line, then the usage text.
fn assert_usage(out: &Out, line: &str) {
    assert_eq!(out.code(), Some(2), "{out:?}");
    let mut lines = out.stderr.lines();
    let first = lines.next().unwrap();
    assert!(first.starts_with("slip: ") && first.contains(line), "{}", out.stderr);
    let rest: Vec<&str> = lines.collect();
    assert_eq!(rest.join("\n") + "\n", slip_cli::args::USAGE, "{}", out.stderr);
    assert!(out.stdout.is_empty());
}

// §8.5 status 2: an unknown command, an unknown option.
#[test]
fn s8_5_usage_errors() {
    let f = Fixture::new("usage");
    assert_usage(&f.slip(&["frobnicate"]), "unknown command `frobnicate`");
    assert_usage(&f.slip(&["plan", "--db", "x.json", "--frob"]), "unknown option `--frob`");
    assert_usage(&f.slip(&[]), "no command");
    assert_usage(&f.slip(&["plan", "--db", "a.json", "--db", "b.json"]), "need names");
}

/// Status 3: exactly one line, `slip: <what>: <why>`.
fn assert_input(out: &Out, starts: &str) {
    assert_eq!(out.code(), Some(3), "{out:?}");
    let lines: Vec<&str> = out.stderr.lines().collect();
    assert_eq!(lines.len(), 1, "{}", out.stderr);
    assert!(lines[0].starts_with(starts), "{starts:?}: {}", out.stderr);
}

// §8.5 status 3: a missing database, one that is not JSON, a directory
// that is not a store, a busy store, `dump` of a file that is not a
// container.
#[test]
fn s8_5_input_errors() {
    let f = Fixture::new("input");
    f.clean_project(1);
    assert_input(
        &f.slip(&["plan", "--db", "missing.json", "--store", "store"]),
        "slip: missing.json: ",
    );
    f.write("notjson.json", "this is not JSON\n");
    let out = f.slip(&["parse", "--db", "notjson.json", "--store", "store"]);
    assert_input(&out, "slip: notjson.json: ");
    assert!(out.stderr.contains("not JSON"), "{}", out.stderr);
    assert!(!f.store().join("lock").exists(), "the lock is removed on an error");

    f.write("other/file.txt", "something\n");
    let out = f.slip(&["plan", "--db", "cdb.json", "--store", "other"]);
    assert_input(&out, &format!("slip: {}: not a Slip store", f.path("other").display()));
    let out = f.slip(&["parse", "--db", "cdb.json", "--store", "other"]);
    assert_input(&out, "slip: ");
    assert!(out.stderr.contains("not a Slip store"), "{}", out.stderr);

    // A store whose lock names a live process: this test's own.
    let planned = f.slip(&["plan", "--db", "cdb.json", "--store", "store"]);
    assert_eq!(planned.code(), Some(0), "{planned:?}");
    // test-scratch: not a path: the PID is lock-owner data in this case.
    std::fs::write(f.store().join("lock"), format!("{}\n", std::process::id())).unwrap();
    let out = f.slip(&["parse", "--db", "cdb.json", "--store", "store"]);
    assert_input(&out, "slip: ");
    assert!(
        // test-scratch: not a path: the PID is lock-owner data in this case.
        out.stderr.contains("busy") && out.stderr.contains(&std::process::id().to_string()),
        "{}",
        out.stderr
    );
    assert_eq!(
        std::fs::read_to_string(f.store().join("lock")).unwrap(),
        // test-scratch: not a path: the PID is lock-owner data in this case.
        format!("{}\n", std::process::id()),
        "a busy store's lock is left alone"
    );
    // `plan` opens the store shared: the lock does not stop it.
    assert_eq!(f.slip(&["plan", "--db", "cdb.json", "--store", "store"]).code(), Some(0));

    assert_input(&f.slip(&["dump", "cdb.json"]), "slip: cdb.json: ");
    assert_input(&f.slip(&["dump", "no-such-file"]), "slip: no-such-file: ");
}

// §8.5 status 70: a panic in the coordinator prints exactly one line.
#[test]
fn s8_5_internal_error() {
    let f = Fixture::new("panic");
    let out = f.slip(&["__panic"]);
    assert_eq!(out.code(), Some(70), "{out:?}");
    assert_eq!(out.stderr.lines().count(), 1, "{}", out.stderr);
    let line = out.stderr.trim_end();
    assert!(line.starts_with("slip: internal error: "), "{line}");
    assert!(line.ends_with(')') && line.contains(".rs:"), "<message> (<file>:<line>): {line}");
    assert!(out.stdout.is_empty());
}

// §8: `--version`.
#[test]
fn s8_version() {
    let f = Fixture::new("version");
    let out = f.slip(&["--version"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let pin = slip_kiln::kiln_pin();
    assert_eq!(out.stdout, format!("{}\n", slip_cli::version_line()));
    assert!(
        out.stdout.contains(&format!("+{pin})")),
        "expected Kiln pin +{pin} in --version: {:?}",
        out.stdout
    );
}

// §8: `--help` prints the usage text on standard output with status 0; a
// usage error prints it on standard error with status 2.
#[test]
fn s8_help() {
    let f = Fixture::new("help");
    for flag in ["--help", "-h"] {
        let out = f.slip(&[flag]);
        assert_eq!(out.code(), Some(0), "{out:?}");
        assert_eq!(out.stdout, slip_cli::args::USAGE);
        assert!(out.stderr.is_empty(), "{out:?}");
    }
}

// ----- `resource` (§8.10) ---------------------------------------------------------

// §8.10: the embedded files, byte for byte, under directories made for them;
// a stale file replaced; nothing printed, status 0.
#[test]
fn s8_10_resource_write() {
    let f = Fixture::new("resource");
    let out = f.slip(&["resource", "--write", "res/a"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    f.write("res/a/include/slip/meta.h", "stale\n");
    let out = f.slip(&["resource", "--write=res/a"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    for h in &slip_script::resource::HEADERS {
        assert_eq!(std::fs::read(h.path_in(&f.path("res/a"))).unwrap(), h.bytes, "{}", h.path);
    }
    let names = std::fs::read_dir(f.path("res/a/include/slip")).unwrap().count();
    assert_eq!(names, 2, "no temporary file is left");
}

// §8.10: a directory that cannot be made is status 3 naming the path.
#[test]
fn s8_10_resource_write_error() {
    let f = Fixture::new("resource-error");
    f.write("res/include", "a file where a directory must be\n");
    let out = f.slip(&["resource", "--write", "res"]);
    assert_input(&out, "slip: res/include/slip: ");
    assert_usage(&f.slip(&["resource"]), "`resource` needs `--write`");
}

// ----- the worker (§8.4) --------------------------------------------------------

// §8.4, §5.2: `slip __worker` with its input closed at once prints one
// `Ready` frame and exits 0.
#[test]
fn s8_4_worker_ready_then_exit() {
    let f = Fixture::new("worker");
    let mut cmd = proc::program(SLIP);
    cmd.arg("__worker").current_dir(&f.root);
    let out = run_bounded(cmd);
    assert_eq!(out.code(), Some(0), "{out:?}");
    // Read the raw bytes again: `Out` decodes lossily.
    let mut cmd = proc::program(SLIP);
    cmd.arg("__worker").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = cmd.spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let frames = std::thread::spawn(move || {
        let mut frames = Vec::new();
        while let Some(frame) = read_frame(&mut stdout, FRAME_MAX).unwrap() {
            frames.push(frame);
        }
        frames
    });
    assert!(wait_bounded(&mut child, BOUND).success());
    let frames = frames.join().unwrap();
    assert_eq!(frames.len(), 1, "one frame");
    match ToCoordinator::decode(&frames[0]).unwrap() {
        ToCoordinator::Ready { protocol, tool } => {
            assert_eq!(protocol, PROTOCOL);
            assert_eq!(tool, slip_cli::version_line());
        }
        other => panic!("{other:?}"),
    }
}

// ----- an interrupted parse (§7, §8.2) ------------------------------------------

/// The pids whose parent is `parent` and whose command line contains
/// `word`.
fn children_running(parent: u32, word: &str) -> Vec<u32> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else { return out };
    for e in entries.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
        // `pid (comm) state ppid …`: comm may hold spaces, so split after `)`.
        let Some(after) = stat.rsplit_once(')').map(|(_, a)| a) else { continue };
        let parent_pid = after.split_whitespace().nth(1).and_then(|p| p.parse::<u32>().ok());
        let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        if parent_pid == Some(parent) && String::from_utf8_lossy(&cmdline).contains(word) {
            out.push(pid);
        }
    }
    out
}

/// Whether `pid` is gone (or a zombie nobody has reaped yet).
fn gone(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(_) => true,
        Ok(stat) => stat.rsplit_once(')').is_some_and(|(_, a)| a.trim_start().starts_with('Z')),
    }
}

/// A thread of `pid` whose kernel wait channel is `channel`.
fn waits_in(pid: u32, channel: &str) -> bool {
    let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else { return false };
    tasks
        .flatten()
        .any(|t| std::fs::read_to_string(t.path().join("wchan")).is_ok_and(|w| w.trim() == channel))
}

// §7, §8.2: one translation unit includes a named pipe, so its worker
// blocks; `SIGINT` then ends `slip` by that signal, no worker is left, the
// store has no lock and an empty `tmp/`, and a run record with a
// `cancelled` job exists. The worker has none of `slip`'s `KILN_*`
// variables.
#[cfg(target_os = "linux")]
#[test]
fn s7_interrupted_parse() {
    use std::os::unix::process::ExitStatusExt as _;

    let f = Fixture::new("sigint");
    f.write("src/a.cpp", "#include \"pipe.h\"\nint a() { return 0; }\n");
    let made = proc::tool("mkfifo").arg(f.path("src/pipe.h")).status().expect("mkfifo");
    assert!(made.success());
    let js_fifo = f.path("jobserver.fifo");
    assert!(proc::tool("mkfifo").arg(&js_fifo).status().expect("mkfifo js").success());
    let mut js_rw =
        std::fs::OpenOptions::new().read(true).write(true).open(&js_fifo).expect("open js fifo");
    std::io::Write::write_all(&mut js_rw, b"++++").unwrap();
    f.db("cdb.json", &[("src/a.cpp", "clang++ -std=c++17 -c src/a.cpp")]);

    let mut cmd = proc::program(SLIP);
    cmd.args(["parse", "--db", "cdb.json", "--store", "store", "-j1"])
        .env("KILN_SLIP_CLI_TEST", "1")
        .env("MAKEFLAGS", format!("-j --jobserver-auth=fifo:{}", js_fifo.display()))
        .current_dir(&f.root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut slip = cmd.spawn().unwrap();
    let stdout = reader(slip.stdout.take().unwrap());
    let stderr = reader(slip.stderr.take().unwrap());
    let pid = slip.id();

    // The worker is running, and blocked opening the pipe when the kernel
    // says so (`wait_for_partner`; some kernels hide wait channels).
    let mut worker = 0;
    wait_until("the worker", Duration::from_mins(1), || {
        worker = children_running(pid, "__worker").first().copied().unwrap_or(0);
        worker != 0
    });
    let deadline = Instant::now() + Duration::from_mins(1);
    while !waits_in(worker, "wait_for_partner") && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!gone(worker), "the worker blocks on the pipe");
    // The brief's worker environment: no `KILN_*` or `MAKEFLAGS` variable of
    // the coordinator reaches the worker (WP-524).
    let environ = std::fs::read(format!("/proc/{worker}/environ")).unwrap();
    assert!(environ.split(|&b| b == 0).any(|v| v.starts_with(b"PATH=")), "environ is readable");
    assert!(!environ.split(|&b| b == 0).any(|v| v.starts_with(b"KILN_")), "no KILN_ variable");
    assert!(
        !environ.split(|&b| b == 0).any(|v| v.starts_with(b"MAKEFLAGS=")),
        "no MAKEFLAGS variable in worker environ"
    );

    let sent = proc::tool("kill").args(["-INT", &pid.to_string()]).status().unwrap();
    assert!(sent.success());
    let status = wait_bounded(&mut slip, Duration::from_mins(1));
    let (stdout, stderr) = (stdout.join().unwrap(), stderr.join().unwrap());
    assert_eq!(status.signal(), Some(2), "killed by SIGINT: {status:?}\n{stdout}\n{stderr}");
    assert!(!stdout.contains("selected "), "no summary: {stdout}");
    assert!(stderr.contains("slip: signal 2: "), "{stderr}");
    assert_eq!(
        slip_exec::jobserver::status(&js_fifo).unwrap(),
        4,
        "interrupted parse must leave private jobserver pool whole"
    );
    drop(js_rw);

    wait_until("the worker to be gone", Duration::from_mins(1), || gone(worker));
    let store = f.store();
    assert!(!store.join("lock").exists(), "no lock");
    let tmp: Vec<_> =
        std::fs::read_dir(store.join("tmp")).unwrap().flatten().map(|e| e.path()).collect();
    assert!(tmp.is_empty(), "an empty tmp/: {tmp:?}");
    let plan_id = stdout.lines().find_map(|l| l.strip_prefix("plan ")).unwrap();
    let runs: Vec<_> =
        std::fs::read_dir(store.join("runs").join(plan_id)).unwrap().flatten().collect();
    assert_eq!(runs.len(), 1, "{runs:?}");
    let record = RunRecord::from_bytes(&std::fs::read(runs[0].path()).unwrap()).unwrap();
    assert_eq!(record.jobs.len(), 1);
    assert_eq!(record.jobs[0].end, End::Cancelled);
    assert_eq!(record.jobs[0].shard, None);
}

/// Opens the named pipe `path` for writing once `slip` has it open for
/// reading: the kernel completes neither open before the other. While the
/// returned end is open and unwritten, that read does not return.
///
/// The interrupted commands below take their jobserver tokens before they
/// open their input, so once this returns `slip` holds all it will ask for.
/// Only then may a test use [`slip_exec::jobserver::status`]: it takes the
/// idle tokens out to count them, and a `slip` that meets the pool empty at
/// that moment goes on with fewer threads for good.
fn open_once_read(slip: &mut Child, path: &Path) -> std::fs::File {
    let (tx, rx) = std::sync::mpsc::channel();
    let pipe = path.to_owned();
    std::thread::spawn(move || {
        let _ = tx.send(std::fs::OpenOptions::new().write(true).open(pipe));
    });
    let mut opened = None;
    wait_until(&format!("slip to read {}", path.display()), Duration::from_mins(1), || {
        opened = rx.try_recv().ok();
        let ended = slip.try_wait().unwrap();
        assert!(ended.is_none(), "slip ended before it was interrupted: {ended:?}");
        opened.is_some()
    });
    opened.unwrap().expect("open the pipe for writing")
}

/// WP-524: `slip plan` installs a signal handler before acquiring jobserver
/// tokens in `build_and_publish`, so `SIGTERM` while blocked reading the
/// compilation database returns every held FIFO token.
#[test]
fn wp524_interrupted_plan_returns_jobserver_tokens() {
    use std::os::unix::process::ExitStatusExt as _;

    let f = Fixture::new("wp524-plan-sigterm");
    let js_fifo = f.path("jobserver.fifo");
    assert!(proc::tool("mkfifo").arg(&js_fifo).status().expect("mkfifo js").success());
    let mut js_rw =
        std::fs::OpenOptions::new().read(true).write(true).open(&js_fifo).expect("open js fifo");
    std::io::Write::write_all(&mut js_rw, b"++++").unwrap();
    let db_fifo = f.path("cdb.json");
    assert!(proc::tool("mkfifo").arg(&db_fifo).status().expect("mkfifo db").success());

    let mut cmd = proc::program(SLIP);
    cmd.args(["plan", "--db", "cdb.json", "--store", "store", "-j3"])
        .env("MAKEFLAGS", format!("-j --jobserver-auth=fifo:{}", js_fifo.display()))
        .current_dir(&f.root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut slip = cmd.spawn().unwrap();
    let stdout = reader(slip.stdout.take().unwrap());
    let stderr = reader(slip.stderr.take().unwrap());
    let pid = slip.id();

    // `-j3` acquires 1 implicit token + 2 FIFO tokens before opening `cdb.json`.
    let db_writer = open_once_read(&mut slip, &db_fifo);
    assert_eq!(
        slip_exec::jobserver::status(&js_fifo).unwrap(),
        2,
        "slip plan holds 2 of the 4 jobserver tokens while it reads the database"
    );

    assert!(proc::tool("kill").args(["-TERM", &pid.to_string()]).status().unwrap().success());
    let status = wait_bounded(&mut slip, Duration::from_mins(1));
    let (_stdout, stderr) = (stdout.join().unwrap(), stderr.join().unwrap());
    assert_eq!(status.signal(), Some(15), "killed by SIGTERM: {status:?}\n{stderr}");
    assert_eq!(
        slip_exec::jobserver::status(&js_fifo).unwrap(),
        4,
        "slip plan must return all held jobserver tokens on SIGTERM"
    );
    drop((db_writer, js_rw));
}

/// WP-524: `slip declare` installs a signal handler in `enumerate::run` before
/// acquiring jobserver tokens, so `SIGTERM` while blocked reading a map shard
/// returns every held FIFO token.
#[test]
fn wp524_interrupted_declare_returns_jobserver_tokens() {
    use std::os::unix::process::ExitStatusExt as _;

    let f = Fixture::new("wp524-declare-sigterm");
    f.write("src/a.cpp", "namespace legacy { int x; }\n");
    f.write("rules.txt", "relocate [namespace] legacy => ::acme\nenumerate\n");
    f.db("cdb.json", &[("src/a.cpp", "clang++ -std=c++17 -c src/a.cpp")]);

    let parse_out = proc::program(SLIP)
        .args(["parse", "--db", "cdb.json", "--store", "store", "--owned", "src", "-j1"])
        .current_dir(&f.root)
        .output()
        .unwrap();
    assert!(
        parse_out.status.success(),
        "setup slip parse failed: {}",
        String::from_utf8_lossy(&parse_out.stderr)
    );
    let plan_id = String::from_utf8_lossy(&parse_out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("plan "))
        .expect("plan id")
        .to_owned();

    // Replace the observer's round-0 map shard with a FIFO so `slip declare`
    // blocks inside `read_observer_shard` after acquiring jobserver tokens.
    let shard_dir = f.store().join("shards").join(&plan_id).join("map.0");
    let shard_path = std::fs::read_dir(&shard_dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_file())
        .expect("round-0 map shard");
    std::fs::remove_file(&shard_path).unwrap();
    assert!(proc::tool("mkfifo").arg(&shard_path).status().expect("mkfifo shard").success());

    let js_fifo = f.path("jobserver.fifo");
    assert!(proc::tool("mkfifo").arg(&js_fifo).status().expect("mkfifo js").success());
    let mut js_rw =
        std::fs::OpenOptions::new().read(true).write(true).open(&js_fifo).expect("open js fifo");
    std::io::Write::write_all(&mut js_rw, b"++++").unwrap();

    let mut cmd = proc::program(SLIP);
    cmd.args([
        "declare",
        "--plan",
        &plan_id,
        "--store",
        "store",
        "--owned",
        "src",
        "--from",
        "rules.txt",
        "--out",
        "decl.out",
        "-j3",
    ])
    .env("MAKEFLAGS", format!("-j --jobserver-auth=fifo:{}", js_fifo.display()))
    .current_dir(&f.root)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let mut slip = cmd.spawn().unwrap();
    let stdout = reader(slip.stdout.take().unwrap());
    let stderr = reader(slip.stderr.take().unwrap());
    let pid = slip.id();

    let shard_writer = open_once_read(&mut slip, &shard_path);
    assert_eq!(
        slip_exec::jobserver::status(&js_fifo).unwrap(),
        2,
        "slip declare holds 2 of the 4 jobserver tokens while it reads the map shard"
    );

    assert!(proc::tool("kill").args(["-TERM", &pid.to_string()]).status().unwrap().success());
    let status = wait_bounded(&mut slip, Duration::from_mins(1));
    let (_stdout, stderr) = (stdout.join().unwrap(), stderr.join().unwrap());
    assert_eq!(status.signal(), Some(15), "killed by SIGTERM: {status:?}\n{stderr}");
    assert_eq!(
        slip_exec::jobserver::status(&js_fifo).unwrap(),
        4,
        "slip declare must return all held jobserver tokens on SIGTERM"
    );
    drop((shard_writer, js_rw));
}

// ----- the map task (spec/model.md §8.5) ----------------------------------------

/// The shard of every observer of the plan `id` in round 0 of `map`.
fn map_shards(store: &Path, id: &str) -> Vec<Shard> {
    let plan = plan_in_store(store, id);
    plan.observers
        .iter()
        .map(|o| {
            let p = store.join("shards").join(id).join("map.0").join(format!("{}.shard", o.id));
            Shard::from_bytes(&std::fs::read(&p).unwrap()).expect("a valid shard")
        })
        .collect()
}

// spec/model.md §8.5 "The shard": `slip parse` gives every `ok` shard a
// `digests` section and the walk's counters (`digest.md` §12), and
// `dump` renders the section.
#[test]
fn model_s8_5_parse_ok_shard_has_digests() {
    let f = Fixture::new("map-ok");
    f.clean_project(2);
    let out = f.slip(&["parse", "--db", "cdb.json", "--store", "store"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let id = out.plan_id();
    let shards = map_shards(&f.store(), &id);
    assert_eq!(shards.len(), 2);
    for s in &shards {
        assert_eq!(s.outcome.status, Status::Ok, "{:?}", s.outcome);
        let digests = s.digests.as_ref().expect("an `ok` shard has `digests`");
        assert!(!digests.groups.is_empty());
        let names: Vec<&str> = s.counters.iter().map(|c| c.name.as_str()).collect();
        for n in [
            "digest.bytes",
            "digest.collisions",
            "digest.groups",
            "digest.indeterminate",
            "digest.units",
            "digest.units.derived",
            "inputs.bytes",
            "inputs.files",
            "pp.tokens",
        ] {
            assert!(names.contains(&n), "{n} in {names:?}");
        }
        let units = s.counters.iter().find(|c| c.name == "digest.units").unwrap().value;
        assert!(units >= 2, "`common` and `f<i>`: {units}");
    }
    let file = f.store().join("shards").join(&id).join("map.0");
    let one = std::fs::read_dir(&file).unwrap().flatten().next().unwrap().path();
    let dumped = f.slip(&["dump", one.to_str().unwrap()]);
    assert_eq!(dumped.code(), Some(0), "{dumped:?}");
    assert!(dumped.stdout.contains("\"digests\""), "{}", dumped.stdout);
}

// spec/model.md §8.5 "The walk": a `diagnosed` shard has neither `digests`
// nor a digest counter.
#[test]
fn model_s8_5_parse_diagnosed_shard_has_no_digests() {
    let f = Fixture::new("map-diag");
    f.write("src/bad.cpp", "int bad() { return undeclared_name; }\n");
    f.db("cdb.json", &[("src/bad.cpp", "clang++ -c src/bad.cpp")]);
    let out = f.slip(&["parse", "--db", "cdb.json", "--store", "store"]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    let shards = map_shards(&f.store(), &out.plan_id());
    assert_eq!(shards.len(), 1);
    let s = &shards[0];
    assert_eq!(s.outcome.status, Status::Diagnosed, "{:?}", s.outcome);
    assert!(s.digests.is_none());
    let names: Vec<&str> = s.counters.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["inputs.bytes", "inputs.files", "pp.tokens"]);
}

// WP-257 (`spec/exec.md` §8.15): `slip toolchain [--json]` reports Kiln's own
// resolved host toolchain, reflecting `KILN_RESOURCE_DIR` and `PATH` LLVM
// selection (`llvm-config` for LLVM 22 ahead of `/usr/lib/llvm-19`).
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "tests both host JSON/text output and fake LLVM 22 override"
)]
fn wp257_toolchain_cli_json_and_text_reflect_kiln_selection() {
    let root = case_scratch::Scratch::in_absolute_test_root_or_temp("slip-cli-wp257-tc", "")
        .unwrap()
        .canonicalized()
        .unwrap();

    // 1. Default invocation: `--json` and text agree on every field.
    let mut cmd_json = proc::program(SLIP);
    cmd_json.args(["toolchain", "--json"]).current_dir(&root);
    let out_json = run_bounded(cmd_json);
    assert_eq!(out_json.code(), Some(0), "{out_json:?}");
    let val = json::parse(out_json.stdout.as_bytes()).expect("valid JSON");
    let target = val.get("target").and_then(json::Value::as_str).expect("target");
    let kiln_pin = val.get("kiln_pin").and_then(json::Value::as_str).expect("kiln_pin");
    let clang_compat = val.get("clang_compat").and_then(json::Value::as_u64).expect("clang_compat");
    let clangxx = val.get("clangxx").and_then(json::Value::as_str).expect("clangxx on real host");
    let res_dir = val.get("resource_dir").and_then(json::Value::as_str).expect("resource_dir");
    let search = val.get("search").and_then(json::Value::as_array).expect("search array");
    assert!(!target.is_empty() && kiln_pin.len() == 9 && clang_compat >= 19 && !res_dir.is_empty());
    assert!(Path::new(clangxx).is_file(), "clangxx must exist: {clangxx}");
    assert_eq!(search.len(), 4, "expected 4 search entries: {search:?}");
    let angled_len = |idx: usize| -> usize {
        let obj = &search[idx];
        assert!(obj.get("quote").and_then(json::Value::as_array).unwrap().is_empty());
        obj.get("angled").and_then(json::Value::as_array).unwrap().len()
    };
    assert!(angled_len(0) > angled_len(1), "default builtin run must be non-empty");
    assert!(angled_len(2) > angled_len(3), "libc++ builtin run must be non-empty");

    let mut cmd_text = proc::program(SLIP);
    cmd_text.args(["toolchain"]).current_dir(&root);
    let out_text = run_bounded(cmd_text);
    assert_eq!(out_text.code(), Some(0), "{out_text:?}");
    assert_eq!(out_text.value("target"), Some(target));
    assert_eq!(out_text.value("kiln_pin"), Some(kiln_pin));
    assert_eq!(out_text.value("clang_compat"), Some(clang_compat.to_string().as_str()));
    assert_eq!(out_text.value("clangxx"), Some(clangxx));
    assert_eq!(out_text.value("resource_dir"), Some(res_dir));

    // 2. Direct `KILN_RESOURCE_DIR` + fake LLVM 22 prefix first on `PATH` are
    //    reflected verbatim by `slip toolchain --json`.
    let fake_llvm22 = root.join("llvm-22");
    std::fs::create_dir_all(fake_llvm22.join("bin")).unwrap();
    std::fs::create_dir_all(fake_llvm22.join("lib/clang/22")).unwrap();
    std::fs::create_dir_all(fake_llvm22.join("include/c++/v1")).unwrap();
    for tool in ["opt", "llc", "clang++"] {
        let p = fake_llvm22.join("bin").join(tool);
        executable::write_executable(&p, "#!/bin/sh\nexit 0\n").unwrap();
    }
    let llvm_cfg = fake_llvm22.join("bin/llvm-config");
    executable::write_executable(
        &llvm_cfg,
        format!(
            "#!/bin/sh\n\
             case \"$1\" in --version) echo 22.1.0;; --prefix) echo '{}';; *) exit 0;; esac\n",
            fake_llvm22.display()
        ),
    )
    .unwrap();

    let real_res = Path::new(
        val.get("resource_dir")
            .and_then(json::Value::as_str)
            .expect("resource_dir from host slip toolchain --json"),
    );
    let custom_res = root.join("custom-resource");
    std::fs::create_dir_all(&custom_res).unwrap();
    for entry in std::fs::read_dir(real_res).unwrap() {
        let entry = entry.unwrap();
        std::os::unix::fs::symlink(entry.path(), custom_res.join(entry.file_name())).unwrap();
    }

    let mut path_entries = vec![fake_llvm22.join("bin")];
    if let Some(existing) = std::env::var_os("PATH") {
        path_entries.extend(std::env::split_paths(&existing));
    }
    let path_val = std::env::join_paths(path_entries).unwrap();

    let mut cmd_fake = proc::program(SLIP);
    cmd_fake
        .args(["toolchain", "--json"])
        .current_dir(&root)
        .env("PATH", &path_val)
        .env("KILN_RESOURCE_DIR", &custom_res)
        .env_remove("KILN_LLVM_DIR");
    let out_fake = run_bounded(cmd_fake);
    assert_eq!(out_fake.code(), Some(0), "{out_fake:?}");
    let val_fake = json::parse(out_fake.stdout.as_bytes()).expect("valid JSON");
    assert_eq!(
        val_fake.get("llvm_dir").and_then(json::Value::as_str),
        Some(fake_llvm22.to_str().unwrap())
    );
    assert_eq!(val_fake.get("llvm_major").and_then(json::Value::as_u64), Some(22));
    assert_eq!(
        val_fake.get("clangxx").and_then(json::Value::as_str),
        Some(fake_llvm22.join("bin/clang++").to_str().unwrap())
    );
    assert_eq!(
        val_fake.get("libcxx_include_base").and_then(json::Value::as_str),
        Some(fake_llvm22.join("include/c++/v1").to_str().unwrap())
    );
    assert_eq!(
        val_fake.get("resource_dir").and_then(json::Value::as_str),
        Some(custom_res.to_str().unwrap())
    );
}

/// WP-482: image hashing is demand-driven — standalone `parse` and standalone
/// `verify` perform zero binary image hashes and never send `ToWorker::Image`.
#[test]
fn wp482_standalone_parse_and_verify_perform_zero_image_hashes() {
    use std::ffi::OsString;

    let f = Fixture::new("wp482-zero-hash");
    f.db("cdb.json", &[]);
    let store = f.path("store");
    let db = f.path("cdb.json");
    let before = slip_cli::image_hash_count();
    assert_eq!(before, 0, "no test in cli binary should have hashed the binary");

    // 1. Standalone `slip parse` over an empty database exercises the full
    //    coordinator setup (`pool_options`, `worker_command`, `pool::run`) with
    //    zero binary hashes.
    let parse_args: Vec<OsString> =
        ["parse", "--db", db.to_str().unwrap(), "--store", store.to_str().unwrap(), "-j", "1"]
            .iter()
            .map(OsString::from)
            .collect();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let inv = slip_cli::args::parse(&parse_args).expect("parse args");
    let code = slip_cli::commands::dispatch(inv, &mut out, &mut err);
    assert_eq!(code, std::process::ExitCode::SUCCESS, "{}", String::from_utf8_lossy(&err));
    assert_eq!(
        slip_cli::image_hash_count(),
        0,
        "standalone parse must perform zero binary image hashes"
    );

    let plan_id = String::from_utf8(out)
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("plan "))
        .expect("plan line")
        .to_owned();

    // 2. Standalone `slip verify` over that plan exercises `verify_cmd`
    //    (`pool_options`, `cached_coordinator_image_identity`, `pool::run_with`)
    //    with zero binary hashes.
    let verify_args: Vec<OsString> = [
        "verify",
        "--plan",
        &plan_id,
        "--store",
        store.to_str().unwrap(),
        "--round",
        "1",
        "-j",
        "1",
    ]
    .iter()
    .map(OsString::from)
    .collect();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let inv = slip_cli::args::parse(&verify_args).expect("verify args");
    let code = slip_cli::commands::dispatch(inv, &mut out, &mut err);
    assert_eq!(
        code,
        std::process::ExitCode::from(slip_cli::status::FINDINGS),
        "out={}\nerr={}",
        String::from_utf8_lossy(&out),
        String::from_utf8_lossy(&err)
    );
    assert_eq!(
        slip_cli::image_hash_count(),
        0,
        "standalone verify must perform zero binary image hashes"
    );
}

fn parsing_switch_commands(id: &str) -> [(&'static str, Vec<&str>); 12] {
    [
        ("parse", vec!["parse", "--db", "cdb.json", "--store", "store", "-j1"]),
        ("verify", vec!["verify", "--plan", id, "--store", "store", "-j1"]),
        (
            "declare",
            vec![
                "declare", "--plan", id, "--from", "decl.txt", "--out", "out.decl", "--store",
                "store",
            ],
        ),
        ("units", vec!["units", "--plan", id, "--store", "store"]),
        (
            "units --diff",
            vec![
                "units", "--plan", id, "--store", "store", "--fields", "--diff", id, "--round", "1",
            ],
        ),
        ("toolchain", vec!["toolchain"]),
        ("census", vec!["census", "start-up", "--db", "cdb.json", "--out", "store", "-j1"]),
        (
            "map",
            vec![
                "map",
                "--db",
                "cdb.json",
                "--from",
                "legacy::x",
                "--to",
                "y",
                "--owned",
                "src",
                "--store",
                "store",
                "-j1",
            ],
        ),
        (
            "rename",
            vec![
                "rename",
                "--from",
                "legacy::x",
                "--to",
                "y",
                "--db",
                "cdb.json",
                "--owned",
                "src",
                "--store",
                "store",
                "-j1",
            ],
        ),
        (
            "check",
            vec!["check", "--plan", id, "--round", "1", "--edits", id, "--store", "store", "-j1"],
        ),
        (
            "migrate survey",
            vec![
                "migrate", "survey", "--db", "cdb.json", "--from", "legacy", "--to", "acme",
                "--owned", "src", "--store", "store", "-j1",
            ],
        ),
        (
            "migrate run",
            vec![
                "migrate", "run", "--db", "cdb.json", "--from", "legacy", "--to", "acme",
                "--owned", "src", "--store", "store", "-j1",
            ],
        ),
    ]
}

fn line_value(out: &str, key: &str) -> String {
    out.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
        .unwrap()
        .split(':')
        .next()
        .unwrap()
        .to_owned()
}

fn run_with_switch_env(root: &Path, args: &[&str], env: &[(&str, &str)]) -> Out {
    let mut cmd = proc::program(SLIP);
    cmd.args(args)
        .current_dir(root)
        .env_remove("KILN_VERIFY_SUBST_FAILED")
        .env_remove("KILN_FN_NAMES_VERIFY")
        .env_remove("KILN_VERIFY_WRITTEN_REFS")
        .env("SLIP_HARNESS", "1");
    for &(k, v) in env {
        cmd.env(k, v);
    }
    run_bounded(cmd)
}

#[test]
fn parsing_commands_refuse_kiln_verify_written_refs() {
    let f = Fixture::new("kiln-switch-cli");
    f.write("src/a.cpp", "namespace legacy { int x = 1; }\n");
    f.db("cdb.json", &[("src/a.cpp", "clang++ -std=c++17 -c src/a.cpp")]);
    f.write("decl.txt", "");

    let id = "0".repeat(64);
    let commands = parsing_switch_commands(&id);

    for var in ["KILN_VERIFY_WRITTEN_REFS", "KILN_VERIFY_SUBST_FAILED", "KILN_FN_NAMES_VERIFY"] {
        let expected = format!("slip: {}\n", slip_kiln::switch_message(var));
        for (name, args) in &commands {
            let out = run_with_switch_env(&f.root, args, &[(var, "1")]);
            assert_eq!(
                out.code(),
                Some(i32::from(slip_cli::status::INPUT)),
                "{name} with {var}=1 should refuse with INPUT status: {out:?}"
            );
            assert!(out.stdout.is_empty(), "{name} with {var}=1 wrote stdout: {out:?}");
            assert_eq!(out.stderr, expected, "{name} with {var}=1 stderr mismatch: {out:?}");
            assert!(
                !f.root.join("store").exists(),
                "{name} with {var}=1 created store before refusing"
            );
        }
    }

    // Values Kiln reads as off for `KILN_VERIFY_WRITTEN_REFS` (and unset) do not refuse.
    for value in [Some("0"), Some(""), Some("yes"), None] {
        let env = value.map(|v| ("KILN_VERIFY_WRITTEN_REFS", v));
        let out = run_with_switch_env(
            &f.root,
            &["parse", "--db", "cdb.json", "--store", "store-ok", "-j1"],
            env.as_slice(),
        );
        assert_eq!(
            out.code(),
            Some(0),
            "parse with KILN_VERIFY_WRITTEN_REFS={value:?} should succeed: {out:?}"
        );
    }
}

#[test]
fn toolchain_and_units_diff_refuse_kiln_verify_written_refs() {
    let f = Fixture::new("kiln-switch-toolchain-diff");
    f.write("src/a.cpp", "int f(int x) { return x + 1; }\n");
    f.db("cdb.json", &[("src/a.cpp", "clang++ -std=c++17 -c src/a.cpp")]);
    let expected = format!("slip: {}\n", slip_kiln::switch_message("KILN_VERIFY_WRITTEN_REFS"));

    let ok = run_with_switch_env(&f.root, &["toolchain"], &[]);
    assert_eq!(ok.code(), Some(0), "toolchain without switch should succeed: {ok:?}");
    let refused =
        run_with_switch_env(&f.root, &["toolchain"], &[("KILN_VERIFY_WRITTEN_REFS", "1")]);
    assert_eq!(
        (refused.code(), refused.stdout.as_str(), refused.stderr.as_str()),
        (Some(i32::from(slip_cli::status::INPUT)), "", expected.as_str())
    );

    let plan_out =
        run_with_switch_env(&f.root, &["plan", "--db", "cdb.json", "--store", "store"], &[]);
    assert_eq!(plan_out.code(), Some(0), "{plan_out:?}");
    let plan = line_value(&plan_out.stdout, "plan");
    let map_out = run_with_switch_env(
        &f.root,
        &[
            "map", "--plan", &plan, "--from", "f", "--to", "g", "--owned", "src", "--store",
            "store", "-j1",
        ],
        &[],
    );
    assert_eq!(map_out.code(), Some(0), "{map_out:?}");
    let red_out = run_with_switch_env(
        &f.root,
        &["reduce", "--plan", &plan, "--round", "1", "--store", "store"],
        &[],
    );
    assert_eq!(red_out.code(), Some(0), "{red_out:?}");
    let edits = line_value(&red_out.stdout, "edits");
    let chk_out = run_with_switch_env(
        &f.root,
        &["check", "--plan", &plan, "--round", "1", "--edits", &edits, "--store", "store", "-j1"],
        &[],
    );
    assert_eq!(chk_out.code(), Some(0), "{chk_out:?}");
    let units_out = run_with_switch_env(
        &f.root,
        &["units", "--plan", &plan, "--store", "store", "--fields", "--name", "f"],
        &[],
    );
    assert_eq!(units_out.code(), Some(0), "{units_out:?}");
    let key = units_out
        .stdout
        .lines()
        .find(|l| l.contains("\tfunction\t"))
        .unwrap()
        .split('\t')
        .nth(1)
        .unwrap();
    let diff =
        ["units", "--plan", &plan, "--store", "store", "--fields", "--diff", key, "--round", "1"];
    let diff_ok = run_with_switch_env(&f.root, &diff, &[]);
    assert_eq!(diff_ok.code(), Some(0), "units --diff without switch should succeed: {diff_ok:?}");
    let diff_ref = run_with_switch_env(&f.root, &diff, &[("KILN_VERIFY_WRITTEN_REFS", "1")]);
    assert_eq!(
        (diff_ref.code(), diff_ref.stdout.as_str(), diff_ref.stderr.as_str()),
        (Some(i32::from(slip_cli::status::INPUT)), "", expected.as_str())
    );
}

#[test]
fn non_parsing_commands_run_with_kiln_verify_written_refs() {
    let f = Fixture::new("kiln-switch-non-parsing");
    f.write("src/a.cpp", "int f(int x) { return x + 1; }\n");
    f.db("cdb.json", &[("src/a.cpp", "clang++ -std=c++17 -c src/a.cpp")]);
    let sw = [("KILN_VERIFY_WRITTEN_REFS", "1")];

    let plan_out =
        run_with_switch_env(&f.root, &["plan", "--db", "cdb.json", "--store", "store"], &sw);
    assert_eq!(plan_out.code(), Some(0), "plan must run with switch set: {plan_out:?}");
    let plan = line_value(&plan_out.stdout, "plan");

    let plan_file = format!("store/plans/{plan}.plan");
    let dump_out = run_with_switch_env(&f.root, &["dump", &plan_file], &sw);
    assert_eq!(dump_out.code(), Some(0), "dump must run with switch set: {dump_out:?}");

    let map_out = run_with_switch_env(
        &f.root,
        &[
            "map", "--plan", &plan, "--from", "f", "--to", "g", "--owned", "src", "--store",
            "store", "-j1",
        ],
        &[],
    );
    assert_eq!(map_out.code(), Some(0), "{map_out:?}");

    let red_out = run_with_switch_env(
        &f.root,
        &["reduce", "--plan", &plan, "--round", "1", "--store", "store"],
        &sw,
    );
    assert_eq!(red_out.code(), Some(0), "reduce must run with switch set: {red_out:?}");
    let edits = line_value(&red_out.stdout, "edits");

    let chk_out = run_with_switch_env(
        &f.root,
        &["check", "--plan", &plan, "--round", "1", "--edits", &edits, "--store", "store", "-j1"],
        &[],
    );
    assert_eq!(chk_out.code(), Some(0), "{chk_out:?}");
    let result = line_value(&chk_out.stdout, "result");

    let apply_out = run_with_switch_env(
        &f.root,
        &["apply", "--result", &result, "--write", "--store", "store"],
        &sw,
    );
    assert_eq!(apply_out.code(), Some(0), "apply must run with switch set: {apply_out:?}");

    for (name, args) in [
        ("resource", &["resource", "--write", "resources"][..]),
        ("--version", &["--version"][..]),
        ("--help", &["--help"][..]),
    ] {
        let out = run_with_switch_env(&f.root, args, &sw);
        assert_eq!(out.code(), Some(0), "{name} must run with switch set: {out:?}");
    }
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
