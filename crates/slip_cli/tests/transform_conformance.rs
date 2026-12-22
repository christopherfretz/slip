//! The conformance cases of the script transforms (`spec/harness.md`
//! §6.7.1): every directory `tests/transforms/<transform>/cases/<case>/`
//! runs through the real `slip`, `plan` to `apply --write`, and is compared
//! with what the case says by hand: the whole tree after it, the units
//! left with their causes, the reports.
//!
//! A case is data. Adding one adds a directory and changes no Rust.
//!
//! Both images are also compiled as whole programs and run, by a compiler
//! that is not Slip: `main` returns 0 when the program computes what it
//! should. An expected image that changes the program is thus found wrong
//! here, and a case that is not accepted says what its candidate does.

#![cfg(target_os = "linux")]

mod common;
#[path = "../../../xtask/src/corpus/scorecard/measure.rs"]
#[allow(dead_code, reason = "the scorecard prints more of a run than a case pins")]
mod measure;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use measure::{Facts, Ids, Site};
use slip_model::json::{self, Value};
use slip_model::{EditSet, Overlay, TransformResult};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");
/// The most one `slip` or one compiled program may take.
const BOUND: Duration = Duration::from_mins(3);
/// The word of `compile_commands.json` that stands for the tree's directory.
const TREE: &str = "@TREE@";
/// How many cases run at once.
const AT_ONCE: usize = 4;

type Tree = BTreeMap<String, String>;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// The sorted entries of `dir`.
fn entries(dir: &Path) -> Vec<PathBuf> {
    let read = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let mut v: Vec<PathBuf> = read.map(|e| e.unwrap().path()).collect();
    v.sort();
    v
}

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_str().unwrap().to_owned()
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every file under `dir`, by its path below it.
fn tree(dir: &Path) -> Tree {
    fn walk(root: &Path, dir: &Path, out: &mut Tree) {
        for p in entries(dir) {
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.insert(p.strip_prefix(root).unwrap().to_str().unwrap().to_owned(), text(&p));
            }
        }
    }
    let mut out = Tree::new();
    walk(dir, dir, &mut out);
    out
}

fn write_tree(dir: &Path, files: &Tree) {
    for (rel, body) in files {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }
}

/// The members of a JSON object file, each of them one of `known`.
fn object(path: &Path, known: &[&str]) -> BTreeMap<String, Value> {
    let v =
        json::parse(text(path).as_bytes()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let members = v.as_object().unwrap_or_else(|| panic!("{}: not an object", path.display()));
    for (k, _) in members {
        assert!(known.contains(&k.as_str()), "{}: unknown member `{k}`", path.display());
    }
    members.iter().cloned().collect()
}

fn string(v: &Value) -> String {
    v.as_str().unwrap_or_else(|| panic!("not a string: {v:?}")).to_owned()
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.map_or(Vec::new(), |v| {
        v.as_array().expect("an array of strings").iter().map(string).collect()
    })
}

/// One case, read from its directory.
#[derive(Debug)]
struct Case {
    transform: String,
    name: String,
    file: PathBuf,
    args: Vec<String>,
    owned: Vec<String>,
    /// Counters of [`Facts`] the case pins.
    counters: BTreeMap<String, u64>,
    database: String,
    pre: Tree,
    /// Absent: nothing may be written.
    post: Option<Tree>,
    left: Left,
}

/// `expected/left.json`, or its absence: everything accepted, no report.
#[derive(Debug, PartialEq, Eq)]
struct Left {
    /// The printed state; empty when `expected/post` stands for `accepted`.
    state: String,
    /// What the candidate is, by the compiler and the run program.
    candidate: String,
    /// `<path>:<line>:<column> <cause>` of each unit left.
    units: Vec<String>,
    /// `<path>:<line>:<column> <severity>: <message>` of each report.
    reports: Vec<String>,
    /// Whole lines `slip check` must print, paths relative to the tree: what
    /// the judge found and where.
    rows: Vec<String>,
}

const RIGHT: &str = "builds and passes";
const FAILS: &str = "builds and fails";
const BROKEN: &str = "does not build";
const NO_CANDIDATE: &str = "none";

impl Case {
    fn read(dir: &Path) -> Case {
        let transforms = dir.parent().and_then(Path::parent).unwrap();
        let transform = name(transforms);
        let own = transforms.join("transform.cpp");
        let file = if own.is_file() {
            own
        } else {
            repo().join("resource/examples").join(format!("{transform}.cpp"))
        };
        assert!(file.is_file(), "{}: no such transform", file.display());
        let files: BTreeSet<String> = entries(dir).iter().map(|p| name(p)).collect();
        let want = ["case.json", "compile_commands.json", "expected", "pre"];
        assert_eq!(files, want.map(str::to_owned).into(), "{}", dir.display());
        let c = object(&dir.join("case.json"), &["why", "args", "owned", "after", "counters"]);
        assert!(!string(&c["why"]).is_empty(), "{}: `why` is empty", dir.display());
        let owned = match strings(c.get("owned")) {
            v if v.is_empty() => vec![String::new()],
            v => v,
        };
        let counters = c.get("counters").map_or(BTreeMap::new(), |v| {
            let members = v.as_object().expect("`counters` is an object");
            members.iter().map(|(k, v)| (k.clone(), v.as_u64().expect("a count"))).collect()
        });
        let after = c.get("after").map_or_else(|| RIGHT.to_owned(), string);
        let expected = dir.join("expected");
        for p in entries(&expected) {
            assert!(["post", "left.json"].contains(&&*name(&p)), "{}", p.display());
        }
        let post = expected.join("post").is_dir().then(|| tree(&expected.join("post")));
        let left = expected.join("left.json");
        let left = if left.is_file() {
            Left::read(&left, post.is_some(), &after)
        } else {
            assert!(post.is_some(), "{}: neither expected/post nor left.json", dir.display());
            Left::nothing(&after)
        };
        Case {
            transform,
            name: name(dir),
            file,
            args: strings(c.get("args")),
            owned,
            counters,
            database: text(&dir.join("compile_commands.json")),
            pre: tree(&dir.join("pre")),
            post,
            left,
        }
    }

    fn label(&self) -> String {
        format!("{}/{}", self.transform, self.name)
    }
}

impl Left {
    fn nothing(after: &str) -> Left {
        Left {
            state: String::new(),
            candidate: after.to_owned(),
            units: Vec::new(),
            reports: Vec::new(),
            rows: Vec::new(),
        }
    }

    fn read(path: &Path, written: bool, after: &str) -> Left {
        let m = object(path, &["state", "candidate", "units", "reports", "rows"]);
        let word = |k: &str| m.get(k).map(string);
        // What is written says it is accepted, and is judged by the
        // expected image; what is not must say what happened to it.
        assert!(
            written != (m.contains_key("state") && m.contains_key("candidate")),
            "{}: `state` and `candidate` are given exactly when there is no expected/post",
            path.display()
        );
        let mut units = Vec::new();
        for u in m.get("units").map_or(&[][..], |v| v.as_array().expect("`units` is an array")) {
            let get = |k: &str| string(u.get(k).unwrap_or_else(|| panic!("a unit has no `{k}`")));
            units.push(format!("{} {}", get("at"), get("cause")));
        }
        Left {
            state: word("state").unwrap_or_default(),
            candidate: word("candidate").unwrap_or_else(|| after.to_owned()),
            units,
            reports: strings(m.get("reports")),
            rows: strings(m.get("rows")),
        }
    }
}

#[derive(Debug)]
struct Out {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Out {
    /// The rest of the last line `<key> <rest>`: `slip check` prints the
    /// `state` of the edit set before its own.
    fn value(&self, key: &str) -> &str {
        self.stdout
            .lines()
            .rev()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
            .unwrap_or_else(|| panic!("no `{key}` line: {self:?}"))
    }

    fn id(&self, key: &str) -> &str {
        let v = self.value(key);
        v.split(':').next().unwrap_or(v)
    }
}

fn run(mut cmd: Command) -> Out {
    fn reader(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            r.read_to_end(&mut bytes).unwrap();
            String::from_utf8_lossy(&bytes).into_owned()
        })
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap_or_else(|e| panic!("start {cmd:?}: {e}"));
    let stdout = reader(child.stdout.take().unwrap());
    let stderr = reader(child.stderr.take().unwrap());
    let deadline = Instant::now() + BOUND;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("{cmd:?} did not finish within {BOUND:?}");
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    Out { status: status.code(), stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }
}

/// Compiles and links the units of `database` in `dir` as one program and
/// runs it: what the program is, by a compiler that is not Slip.
fn program(dir: &Path, database: &str) -> (&'static str, String) {
    let db = json::parse(database.as_bytes()).unwrap();
    let mut flags: Option<Vec<String>> = None;
    let mut units = Vec::new();
    for e in db.as_array().unwrap() {
        let unit = string(e.get("file").unwrap());
        let command = string(e.get("command").unwrap());
        let words: Vec<String> = command.split_whitespace().map(str::to_owned).collect();
        assert_eq!(words.first().map(String::as_str), Some("clang++"), "{command}");
        assert!(words.ends_with(&["-c".to_owned(), unit.clone()]), "{command}");
        let these = words[1..words.len() - 2].to_vec();
        assert!(flags.as_ref().is_none_or(|f| *f == these), "the units' flags differ: {command}");
        flags = Some(these);
        units.push(unit);
    }
    let exe = dir.with_extension("exe");
    let mut link = oracle::oracle().link();
    link.current_dir(dir).args(flags.unwrap()).args(units).arg("-o").arg(&exe);
    let out = run(link);
    if out.status != Some(0) {
        return (BROKEN, out.stderr);
    }
    match run(proc::built(&exe)).status {
        Some(0) => (RIGHT, String::new()),
        other => (FAILS, format!("exit status {other:?}")),
    }
}

/// `<path>:<line>:<column>` of `at` in the pre-image, its path below `root`.
fn place(root: &Path, pre: &Tree, path: &[u8], lo: u64) -> String {
    let path = Path::new(std::str::from_utf8(path).unwrap());
    let rel = path.strip_prefix(root).unwrap_or(path).to_str().unwrap();
    let before = &pre[rel].as_bytes()[..usize::try_from(lo).unwrap()];
    let line = before.split(|b| *b == b'\n').count();
    let column = before.iter().rev().take_while(|b| **b != b'\n').count() + 1;
    format!("{rel}:{line}:{column}")
}

/// Runs `case` in a directory of its own and compares everything it states.
fn check(case: &Case) {
    let label = format!("conformance-{}-{}", case.transform, case.name);
    let scratch = case_scratch::Scratch::from_root(common::work_root, &label).unwrap();
    let scratch = scratch.canonicalized().unwrap();
    let root = scratch.join("tree");
    write_tree(&root, &case.pre);
    std::fs::create_dir_all(&root).unwrap();
    assert!(case.database.contains(TREE), "the database does not name {TREE}");
    let db = case.database.replace(TREE, root.to_str().unwrap());
    std::fs::write(scratch.join("cdb.json"), db).unwrap();

    assert_eq!(program(&root, &case.database), (RIGHT, String::new()), "the program before");

    let slip = |args: &[&str]| {
        let mut cmd = proc::program(SLIP);
        cmd.args(args).args(["--store", "store"]).current_dir(&*scratch);
        run(cmd)
    };
    let plan = slip(&["plan", "--db", "cdb.json"]);
    assert_eq!(plan.status, Some(0), "{plan:?}");
    let plan = plan.id("plan").to_owned();
    let owned: Vec<String> = case
        .owned
        .iter()
        .map(|o| root.join(o).components().as_path().to_str().unwrap().to_owned())
        .collect();
    let mut args = vec!["map", "--plan", &plan, "--transform", case.file.to_str().unwrap()];
    args.extend(["-j", "1", "--worker-jobs", "16"]);
    for a in &case.args {
        args.extend(["--transform-arg", a]);
    }
    for o in &owned {
        args.extend(["--owned", o]);
    }
    let map = slip(&args);
    let round = map.id("round").to_owned();
    let reduce = slip(&["reduce", "--plan", &plan, "--round", &round]);
    let edits = reduce.id("edits").to_owned();
    let judged = slip(&["check", "--plan", &plan, "--round", &round, "--edits", &edits]);
    let result = judged.id("result").to_owned();
    let state = judged.id("state").to_owned();
    let store = scratch.join("store");
    let facts = Facts::read(
        &store,
        Ids { plan: &plan, round: round.parse().unwrap(), edits: &edits, result: &result },
    )
    .unwrap();
    assert_eq!(facts.state.name(), state);

    let set = EditSet::from_bytes(
        &std::fs::read(store.join("edits").join(format!("{edits}.edts"))).unwrap(),
    )
    .unwrap();
    let candidate = candidate(case, &store, &root, &result);
    let at = |s: &Site| place(&root, &case.pre, &s.path, s.lo);
    let units: Vec<String> = facts
        .units
        .iter()
        .filter_map(|u| Some(format!("{} {}", at(&u.sites[0]), u.left?)))
        .collect();
    let reports: Vec<String> = set
        .reports
        .iter()
        .map(|r| {
            let r = &r.report;
            let p = r
                .place
                .as_ref()
                .map(|p| place(&root, &case.pre, &set.files[p.file as usize].path, p.lo) + " ");
            let message = String::from_utf8_lossy(&r.message);
            format!("{}{}: {message}", p.unwrap_or_default(), r.severity.name())
        })
        .collect();
    let written = case.post.is_some();
    let printed = judged.stdout.replace(&format!("{}/", root.display()), "");
    let rows = case.left.rows.iter().filter(|r| printed.lines().any(|l| l == **r));
    let got = Left {
        // Shown too when an image is expected and the run did not accept it.
        state: if written && measure::accepted(facts.state) { String::new() } else { state },
        candidate: candidate.0.to_owned(),
        units,
        reports,
        rows: rows.cloned().collect(),
    };
    assert_eq!(
        got, case.left,
        "left: what the run did; right: what the case says; the candidate: {}\n\
         map: {map:?}\nreduce: {reduce:?}\ncheck: {}",
        candidate.1, judged.stdout
    );
    for (k, want) in &case.counters {
        assert_eq!(counter(&facts, k), *want, "counter `{k}`: {facts:?}");
    }

    // Nothing is written that is not accepted, and what is accepted is
    // written whole.
    let apply = slip(&["apply", "--result", &result, "--write"]);
    let after = tree(&root);
    if let Some(post) = &case.post {
        assert_eq!(apply.status, Some(0), "{apply:?}");
        assert_eq!(&after, post, "left: the tree Slip wrote; right: expected/post");
    } else {
        assert!(!measure::accepted(facts.state), "accepted, and the case expects no image");
        assert_ne!(apply.status, Some(0), "{apply:?}");
        assert_eq!(after, case.pre, "a result that is not accepted changed the tree");
    }
}

/// `spec/harness.md` §6.7.3: `unwitnessed_sites` counts what the judge lists.
/// No script can edit a dependent name today, so the site here is one that
/// `slip rename` writes: a branch no instance keeps, and beside it the same
/// template with an instance that keeps it.
#[test]
fn an_unwitnessed_site_is_counted() {
    let count = |main: &str| {
        let scratch =
            case_scratch::Scratch::from_root(common::work_root, "conformance-unwitnessed").unwrap();
        let scratch = scratch.canonicalized().unwrap();
        let root = scratch.join("tree");
        let source = format!(
            "namespace n {{\nstruct A {{}};\nint f(A) {{ return 1; }}\n\
             template <class T, bool B>\nint call(T t) {{\n  if constexpr (B) return f(t);\n  \
             return 0;\n}}\n}}\n{main}\n"
        );
        write_tree(&root, &Tree::from([("a.cpp".to_owned(), source)]));
        let dir = root.to_str().unwrap();
        let db = format!(
            r#"[{{"directory": "{dir}", "file": "a.cpp", "command": "clang++ -std=c++17 -c a.cpp"}}]"#
        );
        std::fs::write(scratch.join("cdb.json"), db).unwrap();
        let mut cmd = proc::program(SLIP);
        cmd.args(["rename", "--from", "n::f", "--to", "k", "--db", "cdb.json", "--owned", dir]);
        cmd.args(["--store", "store", "-j", "1"]);
        cmd.current_dir(&*scratch);
        let out = run(cmd);
        let ids = Ids {
            plan: out.id("plan"),
            round: out.id("round").parse().unwrap(),
            edits: out.id("edits"),
            result: out.id("result"),
        };
        let facts = Facts::read(&scratch.join("store"), ids).unwrap();
        assert!(measure::accepted(facts.state), "{out:?}");
        facts.unwitnessed
    };
    assert_eq!(count("int main() { return n::call<n::A, false>(n::A()); }"), 1);
    assert_eq!(count("int main() { return n::call<n::A, true>(n::A()); }"), 0);
}

/// The program the run proposes, whether or not it was accepted, built from
/// the overlay.
fn candidate(case: &Case, store: &Path, root: &Path, result: &str) -> (&'static str, String) {
    let bytes = std::fs::read(store.join("results").join(format!("{result}.rslt"))).unwrap();
    let Some(overlay) = TransformResult::from_bytes(&bytes).unwrap().overlay else {
        return (NO_CANDIDATE, String::new());
    };
    let bytes = std::fs::read(store.join("overlays").join(format!("{overlay}.ovly"))).unwrap();
    let mut files = case.pre.clone();
    for f in Overlay::from_bytes(&bytes).unwrap().files {
        let path = PathBuf::from(String::from_utf8(f.path).unwrap());
        let rel = path.strip_prefix(root).unwrap().to_str().unwrap().to_owned();
        files.insert(rel, text(&store.join("blobs").join(f.post.content.to_string())));
    }
    let dir = root.with_file_name("candidate");
    write_tree(&dir, &files);
    program(&dir, &case.database)
}

fn counter(f: &Facts, name: &str) -> u64 {
    match name {
        "proposed" => f.proposed(),
        "accepted" => f.accepted_units(),
        "edits" => f.edits,
        "unwitnessed" => f.unwitnessed,
        "declared_bytes" => f.declared_bytes,
        "owned_bytes" => f.owned_bytes,
        "passes" => f.map.runs,
        "judgments" => f.verify.runs,
        _ => panic!("no counter `{name}`"),
    }
}

fn cases() -> Vec<Case> {
    let root = repo().join("tests/transforms");
    let mut all = Vec::new();
    for t in entries(&root).iter().filter(|p| p.is_dir()) {
        all.extend(entries(&t.join("cases")).iter().map(|d| Case::read(d)));
    }
    all
}

/// `spec/harness.md` §6.7.1: every case, its image, what it leaves and why.
#[test]
fn every_case_does_what_it_says() {
    let cases = cases();
    let next = AtomicUsize::new(0);
    let failed = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..AT_ONCE {
            s.spawn(|| {
                while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let started = Instant::now();
                    let ok = std::panic::catch_unwind(|| check(case)).is_ok();
                    println!("{}: {ok}, {:.1}s", case.label(), started.elapsed().as_secs_f64());
                    if !ok {
                        failed.lock().unwrap().push(case.label());
                    }
                }
            });
        }
    });
    let mut failed = failed.into_inner().unwrap();
    failed.sort();
    assert!(failed.is_empty(), "{} of {} cases: {failed:?}", failed.len(), cases.len());
}

/// `spec/harness.md` §6.7.1: each shipped example has at least six cases,
/// so the walk above cannot pass by finding nothing.
#[test]
fn every_shipped_example_has_its_cases() {
    let mut by: BTreeMap<String, usize> = BTreeMap::new();
    for c in cases() {
        *by.entry(c.transform).or_default() += 1;
    }
    for t in ["rename_function", "rename_member", "swap_arguments"] {
        assert!(by.get(t).is_some_and(|n| *n >= 6), "{t}: {by:?}");
    }
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
