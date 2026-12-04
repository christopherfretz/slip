//! Review of WP-270: `slip verify` end to end over `#pragma comment(lib, ...)`.
//! Helpers copied from `verify.rs`.
#![allow(dead_code, unused_imports)]

mod common;

use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use slip_cli::image::Image;
use slip_exec::store::{Access, Store};
use slip_exec::worker::PostImage;
use slip_model::declared::Declared;
use slip_model::formats::content_id;
use slip_model::json::{self, Value};
use slip_model::transform::Ownership;
use slip_model::verdict::{FindingKind, VerdictKind};
use slip_model::{Digest, Plan, RunRecord, Shard, Status};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

/// The bound on one `slip` command.
const BOUND: Duration = Duration::from_mins(3);

/// A subject tree `s/`, a post tree `post/`, a compilation database over
/// `s/` and a store, in a directory of their own.
struct Fixture {
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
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

    /// The value of the stdout line `<key> <value>`.
    fn value(&self, key: &str) -> Option<&str> {
        self.stdout.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
    }

    fn last_line(&self) -> &str {
        self.stdout.lines().last().unwrap_or("")
    }

    fn stderr_lines(&self) -> Vec<&str> {
        self.stderr.lines().collect()
    }
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        Fixture::new_in(&common::work_root(), name)
    }

    /// A fixture under `base`: the work root, or the folding root for a
    /// test about spelling on a volume that folds (`common::folding_root`).
    fn new_in(base: &Path, name: &str) -> Fixture {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = base.join(format!("wp053-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("s")).unwrap();
        std::fs::create_dir_all(root.join("post")).unwrap();
        let root = std::fs::canonicalize(&root).unwrap();
        Fixture { root }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn text(p: &Path) -> String {
        p.to_str().unwrap().to_owned()
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    /// `rel` in both trees.
    fn both(&self, rel: &str, text: &str) {
        self.write(&format!("s/{rel}"), text);
        self.write(&format!("post/{rel}"), text);
    }

    /// `cdb.json`: one entry per file of `s/`, compiled from `s/`.
    fn db(&self, files: &[&str]) {
        let dir = Fixture::text(&self.path("s"));
        let items: Vec<String> = files
            .iter()
            .map(|f| {
                format!(
                    "{{\"directory\": \"{dir}\", \"file\": \"{f}\", \"command\": \"clang++ \
                     -std=c++17 -c {f}\"}}"
                )
            })
            .collect();
        self.write("cdb.json", &format!("[\n{}\n]\n", items.join(",\n")));
    }

    fn slip(&self, args: &[&str]) -> Out {
        let mut cmd = Command::new(SLIP);
        cmd.args(args).current_dir(&self.root);
        run_bounded(cmd)
    }

    /// `slip parse --db cdb.json` and the plan's id; `extra` are more options.
    fn parse_with(&self, extra: &[&str]) -> String {
        let mut args = vec!["parse", "--db", "cdb.json", "--store", "store", "-j", "2"];
        args.extend(extra);
        let out = self.slip(&args);
        assert!(matches!(out.code(), Some(0 | 1)), "{out:?}");
        out.value("plan").expect("a plan line").to_owned()
    }

    fn parse(&self) -> String {
        self.parse_with(&[])
    }

    /// `slip verify --plan <plan> --store store -j 2 <extra>`.
    fn verify(&self, plan: &str, extra: &[&str]) -> Out {
        let mut args = vec!["verify", "--plan", plan, "--store", "store", "-j", "2"];
        args.extend(extra);
        self.slip(&args)
    }

    /// `verify` with `--report report.json` and the report read back.
    fn verify_report(&self, plan: &str, extra: &[&str]) -> (Out, Value) {
        let mut args = extra.to_vec();
        args.extend(["--report", "report.json"]);
        let out = self.verify(plan, &args);
        let report = json::parse(&std::fs::read(self.path("report.json")).unwrap())
            .unwrap_or_else(|e| panic!("the report is JSON: {e}\n{out:?}"));
        (out, report)
    }

    fn plan(&self, id: &str) -> Plan {
        let bytes = std::fs::read(self.path("store/plans").join(format!("{id}.plan"))).unwrap();
        Plan::from_bytes(&bytes).unwrap()
    }

    /// The observer ids of the plan, in plan order, with their main files.
    fn observers(&self, plan: &str) -> Vec<(Digest, String)> {
        self.plan(plan)
            .observers
            .iter()
            .map(|o| (o.id, String::from_utf8(o.main.path.clone()).unwrap()))
            .collect()
    }

    fn shard_path(&self, plan: &str, phase: &str, round: u64, observer: &Digest) -> PathBuf {
        self.path("store/shards")
            .join(plan)
            .join(format!("{phase}.{round}"))
            .join(format!("{observer}.shard"))
    }

    fn shard(&self, plan: &str, phase: &str, round: u64, observer: &Digest) -> (Shard, Digest) {
        let path = self.shard_path(plan, phase, round, observer);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        (Shard::from_bytes(&bytes).unwrap(), content_id(&bytes).unwrap())
    }

    /// The run record a `verify` or `parse` printed (`run <path>`).
    fn run_record(out: &Out) -> RunRecord {
        let path = out.value("run").expect("a run line");
        RunRecord::from_bytes(&std::fs::read(path).unwrap()).unwrap()
    }

    /// The run records of phase `verify` in the store.
    fn verify_runs(&self, plan: &str) -> usize {
        std::fs::read_dir(self.path("store/runs").join(plan)).map_or(0, |d| {
            d.filter(|e| e.as_ref().unwrap().file_name().to_str().unwrap().starts_with("verify."))
                .count()
        })
    }
}

fn run_bounded(mut cmd: Command) -> Out {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("start slip");
    let stdout = reader(child.stdout.take().unwrap());
    let stderr = reader(child.stderr.take().unwrap());
    let status = wait_bounded(&mut child);
    Out { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }
}

fn reader(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = r.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn wait_bounded(child: &mut Child) -> ExitStatus {
    let deadline = Instant::now() + BOUND;
    let mut pause = Duration::from_millis(1);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("slip did not finish within {BOUND:?}");
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(25));
    }
}

// ----- reading the report -------------------------------------------------------

fn get<'v>(v: &'v Value, path: &str) -> &'v Value {
    path.split('.').fold(v, |v, k| v.get(k).unwrap_or_else(|| panic!("no `{path}` in the report")))
}

fn str_at<'v>(v: &'v Value, path: &str) -> &'v str {
    get(v, path).as_str().unwrap_or_else(|| panic!("`{path}` is not a string"))
}

fn u64_at(v: &Value, path: &str) -> u64 {
    get(v, path).as_u64().unwrap_or_else(|| panic!("`{path}` is not a number"))
}

/// The seven state counts of `observers`, in the order of `spec/verify.md`
/// §7's table.
fn states(report: &Value) -> [u64; 7] {
    let names = [
        "verified",
        "unchanged",
        "mismatch",
        "not_parsed",
        "unverifiable",
        "never_parsed",
        "failed",
    ];
    names.map(|n| u64_at(report, &format!("observers.{n}")))
}

fn groups(report: &Value) -> Vec<(String, String)> {
    get(report, "findings.groups")
        .as_array()
        .unwrap()
        .iter()
        .map(|g| (str_at(g, "kind").to_owned(), str_at(g, "name").to_owned()))
        .collect()
}

/// The verdict is the report's and the exit status agrees with it
/// (`spec/exec.md` §8.7): 0 verified, 1 not verified, 4 incomplete; the
/// text's last line says the same.
fn assert_verdict(out: &Out, report: &Value, verdict: &str) {
    assert_eq!(str_at(report, "verdict"), verdict, "{out:?}");
    let (code, line) = match verdict {
        "verified" => (0, "verdict verified"),
        "not_verified" => (1, "verdict not verified"),
        "incomplete" => (4, "verdict incomplete"),
        other => panic!("no verdict {other}"),
    };
    assert_eq!(out.code(), Some(code), "{out:?}");
    assert_eq!(out.last_line(), line, "{out:?}");
}

fn counter(shard: &Shard, name: &str) -> Option<u64> {
    shard.counters.iter().find(|c| c.name == name).map(|c| c.value)
}

/// A finding that is a fact about the program, not about what the walk
/// could not digest.
fn real(k: FindingKind) -> bool {
    !matches!(k, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate)
}

// ----- the trees ---------------------------------------------------------------

const HEADER: &str = "#pragma once\n\
namespace old {\n\
struct S { int v; };\n\
int g(S *s);\n\
enum E { e1, e2 };\n\
}\n\
int h(int);\n\
int h(char);\n";

const U0: &str = "#include \"a.h\"\nint f0(old::S *s) { return old::g(s) + h(1); }\n";
const U1: &str = "#include \"a.h\"\nint f1() { return h(2) + old::e2; }\n";

/// Two observers over a shared header, the same in both trees.
fn two_units(name: &str) -> Fixture {
    two_units_in(&common::work_root(), name)
}

/// [`two_units`] under `base`.
fn two_units_in(base: &Path, name: &str) -> Fixture {
    let f = Fixture::new_in(base, name);
    f.both("a.h", HEADER);
    f.both("u0.cpp", U0);
    f.both("u1.cpp", U1);
    f.db(&["u0.cpp", "u1.cpp"]);
    f
}

/// The post tree with `old` relocated to `fresh` (every spelling).
fn relocate_in_post(f: &Fixture) {
    f.write("post/a.h", &HEADER.replace("namespace old", "namespace fresh"));
    f.write("post/u0.cpp", &U0.replace("old::", "fresh::"));
    f.write("post/u1.cpp", &U1.replace("old::", "fresh::"));
}

fn image<'a>(f: &'a Fixture, s: &'a mut Vec<String>) -> Vec<&'a str> {
    s.clear();
    s.push(Fixture::text(&f.path("s")));
    s.push(Fixture::text(&f.path("post")));
    vec!["--root", &s[0], "--post", &s[1]]
}

/// `slip verify` over the translation units `tus` (`(file, extra flags)`), the files
/// `files` (`(name, pre, post)`) and an optional read-only `dep/d.h`, under `rule`.
fn wp261_run(
    name: &str,
    files: &[(&str, &str, &str)],
    tus: &[(&str, &str)],
    rule: &str,
    dep: Option<&str>,
) -> (Out, Value) {
    let f = Fixture::new(name);
    for (file, pre, post) in files {
        f.write(&format!("s/{file}"), pre);
        f.write(&format!("post/{file}"), post);
    }
    let dir = Fixture::text(&f.path("s"));
    let mut dargs_ro: Vec<String> = Vec::new();
    let inc = match dep {
        Some(src) => {
            f.write("dep/d.h", src);
            let d = Fixture::text(&f.path("dep"));
            dargs_ro = vec!["--readonly".to_owned(), d.clone()];
            format!("-I{d} ")
        }
        None => String::new(),
    };
    let entries: Vec<String> = tus
        .iter()
        .map(|(tu, flags)| {
            let flags = if flags.is_empty() { String::new() } else { format!("{flags} ") };
            format!(
                "{{\"directory\": \"{dir}\", \"file\": \"{tu}\", \"command\": \"clang++ \
                 -std=c++20 {flags}{inc}-c {tu}\"}}"
            )
        })
        .collect();
    f.write("cdb.json", &format!("[{}]\n", entries.join(",\n")));
    let plan = f.parse();
    f.write("reloc.txt", &format!("{rule}\n"));
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut dargs =
        vec!["declare", "--plan", &plan, "--store", "store", "--from", "reloc.txt", "--out"];
    dargs.extend(["d.decl", "--owned", "s"]);
    dargs.extend(dargs_ro.iter().map(String::as_str));
    dargs.extend(img.iter().copied());
    let decl_out = f.slip(&dargs);
    assert_eq!(decl_out.code(), Some(0), "declare failed for {name}: {decl_out:?}");
    let mut vargs = img;
    vargs.extend(["--declared", "d.decl"]);
    f.verify_report(&plan, &vargs)
}

/// [`wp261_run`] over one `m.cpp` with no extra flag, rule `relocate legacy => :: acme`.
fn wp261_one(name: &str, pre: &str, post: &str, dep: Option<&str>) -> (Out, Value) {
    wp261_run(name, &[("m.cpp", pre, post)], &[("m.cpp", "")], "relocate legacy => :: acme", dep)
}

const PRE: &str = "#include \"d.h\"\nnamespace legacy { int mine(); }\nusing namespace legacy;\n\
                   int u() { return mine() + abs2(1); }\n";
const POST: &str = "#include \"d.h\"\nnamespace acme { int mine(); }\nusing namespace legacy;\n\
                    using namespace acme;\nint u() { return mine() + abs2(1); }\n";
const DEP: &str = "namespace legacy { int abs2(int); }\n";
const LIB: &str = "#pragma comment(lib, \"m\")\n";

fn indeterminate_order(out: &Out, report: &Value) {
    assert_verdict(out, report, "not_verified");
    assert_eq!(states(report), [0, 0, 1, 0, 0, 0, 0], "{out:?}");
    let g = groups(report);
    assert!(g.iter().any(|(k, n)| k == "indeterminate" && n == "<order>"), "{g:?} {out:?}");
    assert!(out.stdout.contains("dependent_libraries"), "{out:?}");
}

#[test]
fn zz_review270_control_no_pragma_verifies() {
    let (out, report) = wp261_one("zz270-ctl", PRE, POST, Some(DEP));
    assert_verdict(&out, &report, "verified");
    assert!(groups(&report).is_empty(), "{out:?}");
}

#[test]
fn zz_review270_same_pragma_owned_not_verified() {
    let (out, report) =
        wp261_one("zz270-same", &format!("{LIB}{PRE}"), &format!("{LIB}{POST}"), Some(DEP));
    indeterminate_order(&out, &report);
}

#[test]
fn zz_review270_pragma_dropped_not_verified() {
    let (out, report) = wp261_one("zz270-drop", &format!("{LIB}{PRE}"), POST, Some(DEP));
    indeterminate_order(&out, &report);
}

#[test]
fn zz_review270_pragma_added_not_verified() {
    let (out, report) = wp261_one("zz270-add", PRE, &format!("{LIB}{POST}"), Some(DEP));
    indeterminate_order(&out, &report);
}

#[test]
fn zz_review270_pragma_in_readonly_header_not_verified() {
    let (out, report) = wp261_one("zz270-ro", PRE, POST, Some(&format!("{LIB}{DEP}")));
    indeterminate_order(&out, &report);
}

#[test]
fn zz_review270_pragma_renamed_by_macro_not_verified() {
    let pre = format!("#define L \"m\"\n#pragma comment(lib, L)\n{PRE}");
    let post = format!("#define L \"pthread\"\n#pragma comment(lib, L)\n{POST}");
    let (out, report) = wp261_one("zz270-mac", &pre, &post, Some(DEP));
    indeterminate_order(&out, &report);
}
