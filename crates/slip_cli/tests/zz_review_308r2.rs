//! A script transform through the pipeline (`docs/wp/WP-092.md`): `slip
//! map --transform` runs a constexpr C++ transform of
//! `resource/examples/` once per observer, and its claims go through the
//! reduce, check and apply of the native rename (`spec/edits.md` §10.1).
//!
//! Every subject has two translation units and a header both include, so
//! that each claim in the header is made by two observers: where they
//! agree the edit is shared; where they disagree the site is refused
//! (§5.3, §5.5).

#![cfg(target_os = "linux")]
#![allow(dead_code, unused_imports, unused_must_use)]
//! Reviewer probes for WP-470, round 2: transform_map.rs at the PR head plus the
//! round-1 `zz_r308_` probes. Only the `zz_r308_` tests are the probes.

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use slip_model::editset::{Cause, EditSet, SetState};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");
const BOUND: Duration = Duration::from_mins(3);

/// `resource/examples/<file>` of the repository.
fn example(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resource/examples").join(file)
}

struct Tree {
    root: case_scratch::Scratch,
}

impl Tree {
    fn new(name: &str) -> Tree {
        let scratch =
            case_scratch::Scratch::from_root(common::work_root, &format!("wp092-{name}")).unwrap();
        Tree { root: scratch.canonicalized().unwrap() }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn write(&self, rel: &str, text: &str) {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.path(rel)).unwrap()
    }

    /// `cdb.json` compiling each `(unit, extra arguments)` as C++17.
    fn db(&self, units: &[(&str, &str)]) {
        let dir = self.root.to_str().unwrap();
        let items: Vec<String> = units
            .iter()
            .map(|(u, extra)| {
                format!(
                    "{{\"directory\": \"{dir}\", \"file\": \"{u}\", \"command\": \"clang++ \
                     -std=c++17 {extra} -c {u}\"}}"
                )
            })
            .collect();
        self.write("cdb.json", &format!("[\n{}\n]\n", items.join(",\n")));
    }

    /// Every file under `src/`, by relative path.
    fn snapshot(&self) -> BTreeMap<String, String> {
        let mut m = BTreeMap::new();
        for e in std::fs::read_dir(self.path("src")).unwrap().flatten() {
            let rel = format!("src/{}", e.file_name().to_str().unwrap());
            m.insert(rel.clone(), self.read(&rel));
        }
        m
    }

    fn slip(&self, args: &[&str], env: &[(&str, &Path)]) -> Out {
        let mut cmd = proc::program(SLIP);
        cmd.args(args).current_dir(&*self.root);
        for (k, v) in env {
            cmd.env(k, v);
        }
        run_bounded(cmd)
    }

    fn plan(&self) -> String {
        let out = self.slip(&["plan", "--db", "cdb.json", "--store", "store"], &[]);
        assert_eq!(out.code(), Some(0), "{out:?}");
        out.value("plan").unwrap().to_owned()
    }

    fn edit_set(&self, id: &str) -> EditSet {
        let p = self.path("store").join("edits").join(format!("{id}.edts"));
        EditSet::from_bytes(&std::fs::read(p).unwrap()).unwrap()
    }

    /// The four stages of §10.1 for `transform` with `args`: `map`,
    /// `reduce`, `check` and, if the check verified, `apply --write`.
    fn run(&self, transform: &Path, args: &[&str], jobs: &str, times: &Path) -> Stages {
        let plan = self.plan();
        let mut map = vec![
            "map",
            "--plan",
            &plan,
            "--transform",
            transform.to_str().unwrap(),
            "--owned",
            "src",
            "--store",
            "store",
            "-j",
            "1",
            "--worker-jobs",
            jobs,
        ];
        for a in args {
            map.extend(["--transform-arg", a]);
        }
        let map = self.slip(&map, &[("SLIP_TRANSFORM_TIMES", times)]);
        let reduce =
            self.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"], &[]);
        let edits = reduce.id("edits");
        let check = self.slip(
            &["check", "--plan", &plan, "--round", "1", "--edits", &edits, "--store", "store"],
            &[],
        );
        let apply = check.has_line("state verified").then(|| {
            self.slip(
                &["apply", "--result", &check.id("result"), "--write", "--store", "store"],
                &[],
            )
        });
        Stages { map, reduce, check, apply, set: self.edit_set(&edits) }
    }
}

#[derive(Debug)]
struct Stages {
    map: Out,
    reduce: Out,
    check: Out,
    apply: Option<Out>,
    set: EditSet,
}

impl Stages {
    fn counter(&self, name: &str) -> u64 {
        self.set.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
    }

    /// The most observers that made one accepted edit.
    fn most_observers(&self) -> u64 {
        self.set.edits.iter().map(|e| e.observers).max().unwrap_or(0)
    }
}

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

    fn value(&self, key: &str) -> Option<&str> {
        self.stdout.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
    }

    fn id(&self, key: &str) -> String {
        let v = self.value(key).unwrap_or_else(|| panic!("no `{key}` line: {self:?}"));
        v.split(':').next().unwrap().to_owned()
    }

    fn has_line(&self, prefix: &str) -> bool {
        self.stdout.lines().any(|l| l.starts_with(prefix))
    }
}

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
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("slip did not finish within {bound:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The lines the workers wrote under `dir` (`SLIP_TRANSFORM_TIMES`), as
/// fields, one line per job.
fn times(dir: &Path) -> Vec<Vec<String>> {
    let mut lines = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        for line in std::fs::read_to_string(e.path()).unwrap().lines() {
            lines.push(line.split('\t').map(str::to_owned).collect());
        }
    }
    lines
}

const SWAP_HEADER: &str = "#pragma once
namespace lib {
int foo(int a, int b);
int bar(int a, int b);
inline int twice(int x) { return foo(x, 2 * x); }
}
";

/// WP-092 rules 1 to 4 and 7: `swap_arguments.cpp` over two units and a
/// header, the transform compiled once per worker, run once per observer;
/// the header's call claimed by both observers alike, one shared edit
/// group; checked, applied.
#[test]
fn wp092_swap_arguments_across_two_units() {
    let t = Tree::new("swap");
    t.write("src/lib.h", SWAP_HEADER);
    t.write(
        "src/a.cpp",
        "#include \"lib.h\"\nint lib::foo(int a, int b) { return a - b; }\n\
         int lib::bar(int a, int b) { return b - a; }\nint ua() { return lib::foo(1, 2); }\n",
    );
    t.write(
        "src/b.cpp",
        "#include \"lib.h\"\n#define ID(x) (x)\n\
         int ub(int x) { return ID(lib::foo(x, 3)) + lib::twice(x); }\n",
    );
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", "")]);
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(&example("swap_arguments.cpp"), &[], "16", &dir);
    assert_eq!(s.map.code(), Some(0), "{s:?}");
    assert!(s.map.has_line("map: selected 2, ok 2, not ok 0, failed runs 0"), "{s:?}");
    assert_eq!(s.reduce.code(), Some(0), "{s:?}");
    assert_eq!(s.set.state, SetState::Accepted, "{s:?}");
    assert!(s.set.refusals.is_empty(), "{:?}", s.set.refusals);
    // Three calls, three edits each; the header's made by both observers.
    assert_eq!(s.set.edits.len(), 9, "{s:?}");
    assert_eq!(s.most_observers(), 2, "{s:?}");
    // WP-093 rule 1: one run per observer, none failed, the host's calls
    // and the edits counted, summed over the shards.
    assert_eq!(s.counter("api.runs"), 2, "{:?}", s.set.counters);
    assert_eq!(s.counter("api.runs.failed"), 0);
    assert!(s.counter("api.host_calls") > 0 && s.counter("api.steps") > 0);
    assert_eq!(s.counter("api.edits"), 12, "{:?}", s.set.counters);
    assert_eq!(s.check.code(), Some(0), "{s:?}");
    assert!(s.check.has_line("state verified_by_outcome"), "{s:?}");
    let apply = s.apply.as_ref().unwrap();
    assert_eq!(apply.code(), Some(0), "{apply:?}");
    assert!(t.read("src/lib.h").contains("return bar(2 * x, x);"), "{}", t.read("src/lib.h"));
    assert!(t.read("src/a.cpp").contains("return lib::bar(2, 1);"));
    assert!(t.read("src/b.cpp").contains("ID(lib::bar(3, x))"));
    // WP-092 rule 2, WP-093 rule 2: one line per job; one worker (`-j 1`)
    // took both jobs, and compiled the transform for the first only.
    let lines = times(&dir);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "one worker");
    let compiled = lines.iter().filter(|l| l[1] != "0").count();
    assert_eq!(compiled, 1, "compiled once: {lines:?}");
    assert!(lines.iter().all(|l| l.len() == 9 && l[5] != "0"), "{lines:?}");
}

/// WP-092 rule 2: the same request mapped with one job per worker and
/// with 16 gives the same edit set and counters. (Rule 7, the digests
/// with and without the transform, is test 6:
/// `wp092_digests_with_and_without_the_transform`.)
#[test]
fn wp092_the_same_request_twice() {
    let t = Tree::new("swap-twice");
    t.write("src/lib.h", SWAP_HEADER);
    t.write("src/a.cpp", "#include \"lib.h\"\nint ua() { return lib::foo(1, 2); }\n");
    t.write("src/b.cpp", "#include \"lib.h\"\nint ub() { return lib::twice(3); }\n");
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", "")]);
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let plan = t.plan();
    let swap = example("swap_arguments.cpp");
    let map = |jobs: &str| {
        t.slip(
            &[
                "map",
                "--plan",
                &plan,
                "--transform",
                swap.to_str().unwrap(),
                "--owned",
                "src",
                "--store",
                "store",
                "--worker-jobs",
                jobs,
            ],
            &[],
        )
    };
    let one = map("1");
    assert_eq!(one.code(), Some(0), "{one:?}");
    let reduce_one = t.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"], &[]);
    let two = map("16");
    assert_eq!(two.code(), Some(0), "{two:?}");
    assert_eq!(one.id("transform"), two.id("transform"));
    let reduce_two = t.slip(&["reduce", "--plan", &plan, "--round", "2", "--store", "store"], &[]);
    let a = t.edit_set(&reduce_one.id("edits"));
    let b = t.edit_set(&reduce_two.id("edits"));
    assert_eq!(a.edits, b.edits, "the same claims whatever the jobs per worker");
    assert_eq!(a.counters, b.counters);
}

const MEMBER_HEADER: &str = "#pragma once
namespace lib {
struct widget {
  int old_name(int) const;
  int twice(int x) const { return old_name(x) + old_name(x); }
};
}
";

/// `rename_member.cpp` over two units and a header: the declaration and
/// the inline uses in the header, the definition in one unit, uses through
/// an object, a pointer and a macro argument in the other; the rule
/// declared, so check verifies by comparing under the new name.
#[test]
fn wp092_rename_member_across_two_units() {
    let t = Tree::new("member");
    t.write("src/lib.h", MEMBER_HEADER);
    t.write(
        "src/a.cpp",
        "#include \"lib.h\"\nint lib::widget::old_name(int x) const { return x; }\n",
    );
    t.write(
        "src/b.cpp",
        "#include \"lib.h\"\n#define ID(x) (x)\n\
         int ub(const lib::widget& w, const lib::widget* p) {\n  \
         return w.old_name(1) + p->old_name(2) + ID(w.old_name(3));\n}\n",
    );
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", "")]);
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let args = ["-DRENAME_FROM=\"lib::widget::old_name\"", "-DRENAME_TO=\"new_name\""];
    let s = t.run(&example("rename_member.cpp"), &args, "16", &dir);
    assert_eq!(s.map.code(), Some(0), "{s:?}");
    assert_eq!(s.set.state, SetState::Accepted, "{s:?}");
    assert!(s.set.refusals.is_empty(), "{:?}", s.set.refusals);
    // Header: the declaration and two uses; a.cpp: the definition; b.cpp:
    // three uses.
    assert_eq!(s.set.edits.len(), 7, "{s:?}");
    assert_eq!(s.most_observers(), 2, "{s:?}");
    assert_eq!(s.counter("api.runs"), 2);
    assert!(s.check.has_line("state verified"), "{s:?}");
    assert!(s.check.has_line("declared "), "{s:?}");
    assert_eq!(s.apply.as_ref().unwrap().code(), Some(0), "{s:?}");
    let after = t.snapshot();
    let all: String = after.values().cloned().collect();
    assert!(!all.contains("old_name"), "{after:?}");
    assert_eq!(all.matches("new_name").count(), 7, "{after:?}");
}

/// §5.3, §5.5: the observers disagree on the header's call: compiled with
/// `-DWIDE` the replacement is another overload, so the spelling of the
/// callee differs between them. The site is refused as divergent and its
/// group with it; the call of the unit that only one observer sees is
/// still edited.
#[test]
fn wp092_observers_that_disagree() {
    let t = Tree::new("disagree");
    t.write(
        "src/lib.h",
        "#pragma once\nnamespace lib {\nint foo(int a, int b);\n#ifdef WIDE\n\
         int bar(long a, long b);\n#else\nint bar(int a, int b);\n#endif\n\
         inline int twice(int x) { return foo(x, 2 * x); }\n}\n",
    );
    t.write("src/a.cpp", "#include \"lib.h\"\nint ua() { return lib::foo(1, 2); }\n");
    t.write("src/b.cpp", "#include \"lib.h\"\nint ub() { return lib::twice(3); }\n");
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", "-DWIDE")]);
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(&example("swap_arguments.cpp"), &[], "16", &dir);
    assert_eq!(s.map.code(), Some(0), "{s:?}");
    assert!(
        s.set.refusals.iter().any(|r| r.cause == Cause::Divergent && r.observers == 2),
        "{:?}",
        s.set.refusals
    );
    assert!(s.reduce.has_line("refused divergent"), "{s:?}");
    let header = s.set.files.iter().position(|f| f.path.ends_with(b"src/lib.h")).unwrap() as u64;
    assert!(s.set.edits.iter().all(|e| e.file != header), "no edit in the header: {s:?}");
    assert_eq!(s.set.edits.len(), 3, "a.cpp's call is edited: {s:?}");
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

/// `docs/wp/WP-092.md` test 3, `spec/edits.md` §4.6: a transform that
/// fails in one observer (it divides by zero where a name is declared):
/// that shard carries the failure and no claims, the other is complete;
/// `api.runs` counts both runs and `api.runs.failed` the one.
#[test]
fn wp092_a_run_that_fails_in_one_observer() {
    let t = Tree::new("fails-in-one");
    t.write(
        "fails.cpp",
        "#include <slip/meta.h>\nusing namespace slip;\n\
         consteval int divide(int a, int b) { return a / b; }\n\
         consteval void transform() {\n  \
         if (!lookup(\"lib::poison\").empty()) (void)divide(1, 0);\n}\n",
    );
    t.write("src/a.cpp", "namespace lib { int poison(); }\nint ua() { return 1; }\n");
    t.write("src/b.cpp", "int ub() { return 2; }\n");
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", "")]);
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(&t.path("fails.cpp"), &[], "16", &dir);
    assert!(s.map.has_line("map: selected 2, ok 2, not ok 0, failed runs 1"), "{s:?}");
    assert_eq!(s.counter("api.runs"), 2, "{:?}", s.set.counters);
    assert_eq!(s.counter("api.runs.failed"), 1, "{:?}", s.set.counters);
    assert_eq!(s.set.failures.len(), 1, "{s:?}");
    assert!(s.set.edits.is_empty(), "{s:?}");
}

/// `docs/wp/WP-092.md` test 4: a transform that does not compile stops
/// `map` with `transform-compile` and its diagnostics before any worker
/// starts: no round is mapped.
#[test]
fn wp092_a_transform_that_does_not_compile() {
    let t = Tree::new("no-compile");
    t.write("bad.cpp", "#include <slip/meta.h>\nconsteval void transform() { nope; }\n");
    t.write("src/a.cpp", "int ua() { return 1; }\n");
    t.db(&[("src/a.cpp", "")]);
    let plan = t.plan();
    let bad = t.path("bad.cpp");
    let out = t.slip(
        &[
            "map",
            "--plan",
            &plan,
            "--transform",
            bad.to_str().unwrap(),
            "--owned",
            "src",
            "--store",
            "store",
        ],
        &[],
    );
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert!(out.stderr.starts_with("slip: map: transform-compile:"), "{out:?}");
    assert!(out.stderr.contains("nope"), "{out:?}");
    assert_eq!(out.stderr.matches("transform-compile").count(), 1, "once: {out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
}

/// The request `id` (a `transform <id>` line) as `map` published it.
fn request(t: &Tree, id: &str) -> slip_model::Transform {
    let bytes = std::fs::read(t.path("store").join("transforms").join(format!("{id}.trfm")));
    slip_model::Transform::from_bytes(&bytes.unwrap()).unwrap()
}

/// The counter `reduce.groups` of `set`.
fn reduce_groups(set: &EditSet) -> u64 {
    set.counters.iter().find(|c| c.name == "reduce.groups").map_or(0, |c| c.value)
}

/// `docs/wp/WP-092.md` test 9: `--indivisible` sets the request's flag
/// (without it the flag is false), and reduce then makes one group of
/// the whole set; a rename request still runs the native rename in a
/// `slip` that links `slip_script` (WP-074's map job, here end to end).
#[test]
fn wp092_indivisible_and_the_native_rename() {
    let t = Tree::new("indivisible");
    t.write("src/lib.h", SWAP_HEADER);
    t.write("src/a.cpp", "#include \"lib.h\"\nint ua() { return lib::foo(1, 2); }\n");
    t.write(
        "src/b.cpp",
        "#include \"lib.h\"\nint ub() { return lib::twice(3) + lib::foo(4, 5); }\n",
    );
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", "")]);
    let plan = t.plan();
    let swap = example("swap_arguments.cpp");
    let map_reduce = |extra: &[&str]| {
        let mut args = vec!["map", "--plan", &plan, "--owned", "src", "--store", "store"];
        args.extend_from_slice(extra);
        let map = t.slip(&args, &[]);
        assert_eq!(map.code(), Some(0), "{map:?}");
        let round = map.value("round").unwrap().to_owned();
        let reduce =
            t.slip(&["reduce", "--plan", &plan, "--round", &round, "--store", "store"], &[]);
        assert_eq!(reduce.code(), Some(0), "{reduce:?}");
        let set = t.edit_set(&reduce.id("edits"));
        (request(&t, &map.id("transform")), reduce, set)
    };
    let swap = swap.to_str().unwrap();
    // Three calls, one group each.
    let (req, reduce, set) = map_reduce(&["--transform", swap]);
    assert!(!req.indivisible);
    assert_eq!(set.edits.len(), 9, "{set:?}");
    assert_eq!(set.groups.len(), 3, "{set:?}");
    assert_eq!(reduce_groups(&set), 3);
    assert!(reduce.has_line("groups "), "{reduce:?}");
    // The same calls, one group: the whole set, which lists none.
    let (req, reduce, set) = map_reduce(&["--transform", swap, "--indivisible"]);
    assert!(req.indivisible);
    assert_eq!(req.kind, slip_model::transform::TransformKind::Script);
    assert_eq!(set.edits.len(), 9, "{set:?}");
    assert!(set.groups.is_empty(), "{set:?}");
    assert_eq!(reduce_groups(&set), 1);
    assert!(!reduce.has_line("groups "), "{reduce:?}");
    // The native rename: no run of a transform, the names claimed.
    let (req, _, set) = map_reduce(&["--from", "lib::bar", "--to", "baz"]);
    assert_eq!(req.kind, slip_model::transform::TransformKind::Rename);
    assert_eq!(set.state, SetState::Accepted, "{set:?}");
    assert_eq!(set.edits.len(), 1, "the declaration of lib::bar: {set:?}");
    assert!(set.counters.iter().all(|c| !c.name.starts_with("api.")), "{:?}", set.counters);
}

/// The children of `pid` whose command line contains `arg`.
fn children_with(pid: u32, arg: &str) -> Vec<u32> {
    let Ok(dir) = std::fs::read_dir("/proc") else { return Vec::new() };
    dir.flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter(|p| {
            let stat = std::fs::read_to_string(format!("/proc/{p}/stat")).unwrap_or_default();
            let parent = stat.rsplit_once(')').and_then(|(_, r)| r.split_whitespace().nth(1));
            parent == Some(&pid.to_string())
                && std::fs::read(format!("/proc/{p}/cmdline"))
                    .is_ok_and(|c| String::from_utf8_lossy(&c).contains(arg))
        })
        .collect()
}

/// The CPU time, nanoseconds, of the thread of `pid` named `name`, if
/// that thread exists.
fn thread_cpu(pid: u32, name: &str) -> Option<u64> {
    for e in std::fs::read_dir(format!("/proc/{pid}/task")).ok()?.flatten() {
        let comm = std::fs::read_to_string(e.path().join("comm")).unwrap_or_default();
        if comm.trim() == name {
            let stat = std::fs::read_to_string(e.path().join("schedstat")).ok()?;
            return stat.split_ascii_whitespace().next()?.parse().ok();
        }
    }
    None
}

/// Whether `pid` is gone (or a zombie nobody has reaped yet).
fn gone(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(_) => true,
        Ok(stat) => stat.rsplit_once(')').is_some_and(|(_, a)| a.trim_start().starts_with('Z')),
    }
}

/// A transform that loops (to its step budget) in an observer that
/// declares `lib::spin`, and ends at once in any other.
const SPIN: &str = "#include <slip/meta.h>\nconsteval void transform() {\n  \
                    if (slip::lookup(\"lib::spin\").empty()) return;\n  \
                    unsigned long n = 0;\n  for (;;) ++n;\n}\n";

/// `docs/wp/WP-092.md` test 7, rule 5, `spec/exec.md` §7: `SIGINT` while
/// the worker runs a transform that loops ends `map` by the signal: no
/// `map:` line, no shard of the round, no worker left, no lock. The
/// worker is interrupted in the run, not in its compile: first the same
/// transform maps a unit where it ends, which gives the CPU time of a
/// compile and a job; the interrupted worker's transform thread has used
/// four times that, and a second more, when the signal is sent. (The
/// loop's default budget, 2^32 steps, is far longer.)
#[test]
fn wp092_sigint_during_a_run_that_loops() {
    use std::os::unix::process::ExitStatusExt as _;
    let t = Tree::new("sigint-loop");
    t.write("spin.cpp", SPIN);
    t.write("src/a.cpp", "int ua() { return 1; }\n");
    t.db(&[("src/a.cpp", "")]);
    let spin = t.path("spin.cpp");
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let map_args = |plan: &str| -> Vec<String> {
        ["map", "--plan", plan, "--transform", spin.to_str().unwrap()]
            .into_iter()
            .chain(["--owned", "src", "--store", "store", "-j", "1"])
            .map(str::to_owned)
            .collect()
    };
    let plan = t.plan();
    let quick = t.slip(
        &map_args(&plan).iter().map(String::as_str).collect::<Vec<_>>(),
        &[("SLIP_TRANSFORM_TIMES", &dir)],
    );
    assert!(quick.has_line("map: selected 1, ok 1, not ok 0, failed runs 0"), "{quick:?}");
    let lines = times(&dir);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let field = |i: usize| lines[0][i].parse::<u64>().unwrap();
    let threshold = 4 * (field(2) + field(4)) + 1_000_000_000;

    t.write("src/a.cpp", "namespace lib { int spin(); }\nint ua() { return 1; }\n");
    let plan = t.plan();
    let mut cmd = proc::program(SLIP);
    cmd.args(map_args(&plan))
        .current_dir(&*t.root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let stdout = reader(child.stdout.take().unwrap());
    let stderr = reader(child.stderr.take().unwrap());
    let pid = child.id();
    let deadline = Instant::now() + Duration::from_mins(2);
    let worker = loop {
        let running = children_with(pid, "__worker")
            .into_iter()
            .find(|&w| thread_cpu(w, "slip-transform").is_some_and(|cpu| cpu > threshold));
        if let Some(w) = running {
            break w;
        }
        assert!(child.try_wait().unwrap().is_none(), "map ended before the signal");
        assert!(Instant::now() < deadline, "no worker ran the transform for {threshold} ns");
        std::thread::sleep(Duration::from_millis(20));
    };
    let sent = proc::tool("kill").args(["-INT", &pid.to_string()]).status().unwrap();
    assert!(sent.success());
    let status = wait_bounded(&mut child, Duration::from_mins(1));
    let out = Out { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() };
    assert_eq!(out.status.signal(), Some(2), "{out:?}");
    assert!(!out.has_line("map:"), "{out:?}");
    let round = out.value("round").unwrap();
    let deadline = Instant::now() + Duration::from_mins(1);
    while !gone(worker) {
        assert!(Instant::now() < deadline, "the worker {worker} is left");
        std::thread::sleep(Duration::from_millis(10));
    }
    let shards = t.path("store").join("shards").join(&plan).join(format!("map.{round}"));
    let written = std::fs::read_dir(&shards).map_or(0, |d| d.flatten().count());
    assert_eq!(written, 0, "no shard of the round");
    assert!(!t.path("store").join("lock").exists());
}

/// The map task with a script request built by hand (as `tasks.rs` builds
/// a rename's): WP-092 tests 5, 6 and 8, which need a budget or an id the
/// command does not give. Two observers, `a.cpp` and `b.cpp`, of a header
/// with a call `swap_arguments.cpp` edits.
struct TaskTree {
    base: case_scratch::Scratch,
    subject: PathBuf,
    store: slip_exec::store::Store,
    plan_id: slip_model::Digest,
    observers: Vec<slip_model::Observer>,
}

fn os_bytes(p: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt as _;
    p.as_os_str().as_bytes().to_vec()
}

impl TaskTree {
    fn new(name: &str) -> TaskTree {
        use slip_model::{Command as Cmd, Configuration, Digest, FileRef, Language, Observer};
        use slip_model::{Origin, Plan};
        let scratch =
            case_scratch::Scratch::from_root(common::work_root, &format!("wp092-task-{name}"))
                .unwrap();
        let base = scratch.canonicalized().unwrap();
        let subject = base.join("s");
        std::fs::create_dir_all(&subject).unwrap();
        std::fs::write(subject.join("lib.h"), SWAP_HEADER).unwrap();
        std::fs::write(
            subject.join("a.cpp"),
            "#include \"lib.h\"\nint ua() { return lib::foo(1, 2); }\n",
        )
        .unwrap();
        std::fs::write(subject.join("b.cpp"), "#include \"lib.h\"\nint ub() { return 3; }\n")
            .unwrap();
        let store =
            slip_exec::store::Store::open(&base.join("store"), slip_exec::store::Access::Shared)
                .unwrap();
        let mut observers: Vec<Observer> = ["a.cpp", "b.cpp"]
            .iter()
            .zip(0..)
            .map(|(m, entry)| {
                let path = os_bytes(&subject.join(m));
                let command = Cmd {
                    directory: os_bytes(&subject),
                    argv: vec![b"c++".to_vec(), b"-std=c++20".to_vec(), path.clone()],
                    env: Vec::new(),
                };
                Observer {
                    id: command.observer_id(),
                    command,
                    language: Language::Cxx,
                    main: FileRef { path, size: 0, content: Digest([0; 32]) },
                    cost_hint: 1,
                    origins: vec![Origin { configuration: 0, entry }],
                }
            })
            .collect();
        observers.sort_by_key(|o| o.id);
        let plan = Plan {
            closed_world: false,
            tool_slip: "s".into(),
            tool_kiln: "k".into(),
            configurations: vec![Configuration {
                name: "default".into(),
                database: FileRef {
                    path: b"/cdb.json".to_vec(),
                    size: 1,
                    content: Digest([1; 32]),
                },
            }],
            observers: observers.clone(),
            excluded: vec![],
        };
        let plan_id = store.publish_plan(&plan.to_bytes()).unwrap();
        TaskTree { base, subject, store, plan_id, observers }
    }

    /// The request of the transform `file` with the id `id` and a budget
    /// of `steps`, published.
    fn script(&self, file: &Path, id: slip_model::Digest, steps: u64) -> slip_model::Digest {
        use slip_model::transform::{Ownership, Script, Transform, TransformKind};
        let t = Transform {
            kind: TransformKind::Script,
            ownership: Ownership {
                owned: vec![os_bytes(&self.subject)],
                readonly: vec![],
                rebuilt: Vec::new(),
            },
            indivisible: false,
            rename: None,
            script: Some(Script {
                id,
                file: os_bytes(file),
                options: Vec::new(),
                steps,
                bytes: 256 << 20,
                depth: 4096,
            }),
        };
        self.store.publish_object(slip_exec::store::Object::Transform, &t.to_bytes()).unwrap()
    }

    /// The map job of each observer, in turn, on one task (one worker).
    fn map_all(
        &self,
        transform: Option<slip_model::Digest>,
    ) -> Vec<Result<slip_model::Shard, String>> {
        use slip_exec::worker::Task as _;
        let mut task = slip_cli::worker::MapTask::new();
        self.observers
            .iter()
            .map(|o| {
                let job = slip_exec::worker::Job {
                    store: os_bytes(self.store.root()),
                    plan: self.plan_id,
                    phase: slip_model::Phase::Map,
                    round: 1,
                    observer: o.clone(),
                    transform,
                    post: None,
                    files: None,
                };
                let shard = task.run(&job)?;
                shard.validate().unwrap();
                Ok(shard)
            })
            .collect()
    }
}

/// The `TransformId` of `file`, compiled here as a worker compiles it.
fn transform_id(file: &Path) -> slip_model::Digest {
    use slip_script::driver;
    let resource = slip_script::resource::resource_dir(Path::new(""), None);
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(driver::STACK + (1 << 20))
            .spawn_scoped(s, || {
                driver::with_transform(&resource, &[], file, driver::STACK, |l| {
                    l.map(|l| l.id()).map_err(|e| e.to_string())
                })
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap()
    })
}

/// `docs/wp/WP-092.md` test 5, rule 5: a step budget of 1000 and a
/// transform that loops: every shard is `ok` with the failure
/// `step_budget` and no claims, in bounded time.
#[test]
fn wp092_a_step_budget_ends_a_loop() {
    let t = TaskTree::new("steps");
    let looping = t.base.join("loop.cpp");
    std::fs::write(
        &looping,
        "#include <slip/meta.h>\nconsteval void transform() {\n  unsigned long n = 0;\n  \
         for (;;) ++n;\n}\n",
    )
    .unwrap();
    let id = t.script(&looping, transform_id(&looping), 1000);
    let started = Instant::now();
    let shards = t.map_all(Some(id));
    assert!(started.elapsed() < Duration::from_mins(1), "{:?}", started.elapsed());
    assert_eq!(shards.len(), 2);
    for shard in shards {
        let shard = shard.unwrap();
        assert_eq!(shard.outcome.status, slip_model::Status::Ok, "{:?}", shard.outcome);
        let edits = shard.edits.expect("edits");
        let failure = edits.failure.as_ref().expect("a failed run");
        assert_eq!(failure.kind, slip_model::edits::FailureKind::StepBudget, "{edits:?}");
        assert!(edits.claims.is_empty(), "{edits:?}");
    }
}

/// `docs/wp/WP-092.md` test 6, rule 7: the digests and names of a shard do
/// not depend on the transform: each observer mapped with
/// `swap_arguments.cpp` (which edits the header's call and `a.cpp`'s) and
/// with no transform has byte-equal digests and names.
#[test]
fn wp092_digests_with_and_without_the_transform() {
    let t = TaskTree::new("digests");
    let swap = example("swap_arguments.cpp").canonicalize().unwrap();
    let id = t.script(&swap, transform_id(&swap), 1 << 32);
    let with = t.map_all(Some(id));
    let without = t.map_all(None);
    for (with, without) in with.into_iter().zip(without) {
        let (with, without) = (with.unwrap(), without.unwrap());
        assert_eq!(with.outcome.status, slip_model::Status::Ok, "{:?}", with.outcome);
        assert_eq!(without.outcome.status, slip_model::Status::Ok);
        assert!(!with.edits.as_ref().unwrap().claims.is_empty(), "the transform edits");
        assert!(without.edits.is_none());
        assert!(with.digests.is_some());
        assert_eq!(with.digests, without.digests);
        assert_eq!(with.names, without.names);
    }
}

/// `docs/wp/WP-092.md` test 8, rule 1, `spec/edits.md` §3: the transform's
/// file rewritten between the command's load (the request's id) and the
/// worker's: every job of the worker fails, no shard is made, and the
/// message names both ids.
#[test]
fn wp092_a_transform_rewritten_after_the_load() {
    let t = TaskTree::new("rewritten");
    let file = t.base.join("swap.cpp");
    let text = std::fs::read_to_string(example("swap_arguments.cpp")).unwrap();
    std::fs::write(&file, &text).unwrap();
    let loaded = transform_id(&file);
    let id = t.script(&file, loaded, 1 << 32);
    std::fs::write(&file, format!("{text}\nconsteval int changed() {{ return 1; }}\n")).unwrap();
    let now = transform_id(&file);
    assert_ne!(loaded, now);
    let jobs = t.map_all(Some(id));
    assert_eq!(jobs.len(), 2);
    for job in jobs {
        let e = job.unwrap_err();
        assert!(e.contains("TransformId"), "{e}");
        assert!(e.contains(&loaded.to_string()) && e.contains(&now.to_string()), "{e}");
    }
}

/// `spec/edits.md` §4.6, with `docs/wp/WP-092.md` test 3: the run fails in
/// one observer (`b.cpp`, compiled with `-DPOISON`) while the other claims
/// the header's edits. The failed observer claims nothing, and the check
/// says `verified_with_residue`: `apply --write` writes nothing, while
/// `apply --patch` with `--allow-residue --allow-partial --allow-errors`
/// (the flags it once applied with) writes the patch; `cargo xtask corpus
/// script` now builds every candidate (`--candidate-patch`, WP-288).
#[test]
fn wp092_a_failed_run_beside_edits_is_residue() {
    let t = Tree::new("fails-beside");
    t.write(
        "fails_swap.cpp",
        "#include <slip/meta.h>\n#define transform swap_inner\n\
         #include <../examples/swap_arguments.cpp>\n#undef transform\n\
         consteval int divide(int a, int b) { return a / b; }\n\
         consteval void transform() {\n  \
         if (!slip::lookup(\"lib::poison\").empty()) (void)divide(1, 0);\n  swap_inner();\n}\n",
    );
    t.write(
        "src/lib.h",
        "#pragma once\nnamespace lib {\nint foo(int a, int b);\nint bar(int a, int b);\n\
         #ifdef POISON\nint poison();\n#endif\n\
         inline int twice(int x) { return foo(x, 2 * x); }\n}\n",
    );
    t.write("src/a.cpp", "#include \"lib.h\"\nint ua() { return lib::foo(1, 2); }\n");
    t.write(
        "src/b.cpp",
        "#include \"lib.h\"\nint ub() { return lib::twice(3) + lib::foo(4, 5); }\n",
    );
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", "-DPOISON")]);
    let before = t.snapshot();
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(&t.path("fails_swap.cpp"), &[], "16", &dir);
    assert!(s.map.has_line("map: selected 2, ok 2, not ok 0, failed runs 1"), "{s:?}");
    assert!(s.reduce.has_line("failed run not_constant: division by zero (1 observer(s)"), "{s:?}");
    assert!(!s.set.edits.is_empty(), "{s:?}");
    assert!(s.check.has_line("state verified_by_outcome"), "{s:?}");
    let write = s.apply.as_ref().expect("apply --write was tried");
    assert_eq!(write.code(), Some(1), "{write:?}");
    assert!(write.stderr.contains("nothing was written"), "{write:?}");
    assert_eq!(t.snapshot(), before, "nothing written");
    let patch = t.path("x.patch");
    let root = t.path("src");
    let out = t.slip(
        &[
            "apply",
            "--result",
            &s.check.id("result"),
            "--patch",
            patch.to_str().unwrap(),
            "--relative-to",
            root.to_str().unwrap(),
            "--allow-residue",
            "--allow-partial",
            "--allow-errors",
            "--store",
            "store",
        ],
        &[],
    );
    assert_eq!(out.code(), Some(0), "{out:?}");
    let text = std::fs::read_to_string(&patch).unwrap();
    assert!(text.contains("+int ua() { return lib::bar(2, 1); }"), "{text}");
}

/// WP-288: a header whose function template calls `lib::foo`, which
/// `swap_arguments.cpp` rewrites and declares changed (the template's own
/// unit, in force); its instantiation `each<int>` changes with it, a
/// `derived_changed` no exemption reaches (`spec/verify.md` §4 step 3).
/// A second template calls `lib::lt`, which the transform
/// `undeclared.cpp` edits without declaring it.
fn consequence_tree(name: &str) -> Tree {
    let t = Tree::new(name);
    t.write(
        "src/lib.h",
        "#pragma once\nnamespace lib {\nint foo(int a, int b);\nint bar(int a, int b);\n\
         int lt(int a, int b);\n\
         template <class T> int each(T x) { return foo(1, 2) + int(x); }\n\
         template <class T> int other(T x) { return lt(3, 4) + int(x); }\n}\n",
    );
    t.write("src/a.cpp", "#include \"lib.h\"\nint ua() { return lib::each(2) + lib::other(3); }\n");
    t.db(&[("src/a.cpp", "")]);
    t.write(
        "undeclared.cpp",
        "#include <slip/meta.h>\n#define transform swap_inner\n\
         #include <../examples/swap_arguments.cpp>\n#undef transform\n\
         consteval void transform() {\n  swap_inner();\n  \
         for (slip::info e : slip::lookup(\"lib::lt\"))\n    \
         if (slip::is_function(e))\n      \
         for (slip::info call : slip::calls_to(e))\n        \
         slip::replace(slip::extent_of(slip::arguments_as_written(call)[0]), \
         slip::text(\"5\"));\n}\n",
    );
    t
}

/// The counter `name` of each verify shard of round 1 (one per observer).
fn verify_counters(t: &Tree, name: &str) -> Vec<u64> {
    verify_shards(t)
        .iter()
        .map(|shard| shard.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value))
        .collect()
}

fn verify_shards(t: &Tree) -> Vec<slip_model::Shard> {
    let plans: Vec<_> =
        std::fs::read_dir(t.path("store/shards")).unwrap().flatten().map(|e| e.path()).collect();
    assert_eq!(plans.len(), 1, "{plans:?}");
    let mut values = Vec::new();
    for e in std::fs::read_dir(plans[0].join("verify.1")).unwrap().flatten() {
        let shard = slip_model::Shard::from_bytes(&std::fs::read(e.path()).unwrap()).unwrap();
        values.push(shard);
    }
    values
}

/// `check` again over the round's edit set, with `extra` arguments.
fn check_again(t: &Tree, s: &Stages, extra: &[&str]) -> Out {
    let plan = t.plan();
    let edits = s.reduce.id("edits");
    let mut args =
        vec!["check", "--plan", &plan, "--round", "1", "--edits", &edits, "--store", "store"];
    args.extend(extra);
    t.slip(&args, &[])
}

const CONSEQUENCE_LINES: &str = "not accepted: 1 observer(s)\n  \
    0 with differences only in entities holding a declared change (build and tests judge)\n  \
    1 with other differences\n";

/// WP-288 (`spec/verify.md` §7.4 `consequence`, design
/// `verify-general-acceptance` §5.3): the instantiation of a template whose
/// own unit is declared changed changes with it. The finding stays (no
/// exemption reaches a derived key), labelled an expected consequence: a
/// label only. The result is `not_verified`, `apply --patch` refuses it
/// (`permits` is false), and the direct holder also fails the place check, so the observer
/// has another finding beside the derived consequence.
#[test]
fn wp288_a_derived_consequence_of_a_declared_change_is_labelled() {
    let t = consequence_tree("consequence");
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(&example("swap_arguments.cpp"), &[], "16", &dir);
    assert_eq!(s.set.state, SetState::Accepted, "{s:?}");
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert_eq!(s.check.code(), Some(1), "{s:?}");
    assert!(s.check.has_line("finding derived_changed lib::each<int>(int)::<definition>"), "{s:?}");
    assert!(s.check.stdout.contains(CONSEQUENCE_LINES), "{}", s.check.stdout);
    assert_eq!(verify_counters(&t, "verify.findings.consequence"), [1]);
    assert_eq!(verify_counters(&t, "verify.outcome.consequence_only"), [0]);
    assert_eq!(verify_counters(&t, "verify.outcome.waived"), [0], "never in the tier");
    // A label never accepts: `apply` refuses the result.
    let out = t.slip(
        &["apply", "--result", &s.check.id("result"), "--patch", "x.patch", "--store", "store"],
        &[],
    );
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(!t.path("x.patch").exists());
}

/// WP-288: a `derived_changed` in the same observer that no declared
/// change reaches (the instantiation of a template the transform edits
/// without declaring it) keeps `finding`: of the two, only `each<int>`'s
/// is a consequence, and the observer has other differences.
#[test]
fn wp288_an_unrelated_derived_change_is_not_labelled() {
    let t = consequence_tree("unrelated");
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(&t.path("undeclared.cpp"), &[], "16", &dir);
    assert_eq!(s.set.state, SetState::Accepted, "{s:?}");
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert!(
        s.check.has_line("finding derived_changed lib::other<int>(int)::<definition>"),
        "{s:?}"
    );
    assert!(s.check.has_line("finding derived_changed lib::each<int>(int)::<definition>"), "{s:?}");
    assert_eq!(verify_counters(&t, "verify.findings.derived_changed"), [2]);
    assert_eq!(verify_counters(&t, "verify.findings.consequence"), [1]);
    assert_eq!(verify_counters(&t, "verify.outcome.consequence_only"), [0]);
    assert!(
        s.check.stdout.contains(
            "not accepted: 1 observer(s)\n  0 with differences only in entities \
             holding a declared change (build and tests judge)\n  1 with other differences\n"
        ),
        "{}",
        s.check.stdout
    );
}

/// WP-288 (`spec/edits.md` §8.6): `--candidate-patch` writes the patch of
/// a result that is not accepted, its first line saying so, and changes
/// nothing else: the same result, state, lines and exit status as the
/// check without it. A refused file (outside `--relative-to`) is not
/// written, and that changes nothing either.
#[test]
fn wp288_the_candidate_patch_never_changes_the_check() {
    let t = consequence_tree("candidate");
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(&example("swap_arguments.cpp"), &[], "16", &dir);
    let without = check_again(&t, &s, &[]);
    assert_eq!(without.code(), Some(1), "{without:?}");
    let root = t.path("src");
    let file = t.path("c.patch");
    let with = check_again(
        &t,
        &s,
        &["--candidate-patch", file.to_str().unwrap(), "--relative-to", root.to_str().unwrap()],
    );
    assert_eq!(with.code(), without.code(), "{with:?}");
    let result = without.id("result");
    assert_eq!(with.id("result"), result);
    let words = "NOT accepted (state not_verified); the build and the tests judge it";
    let line = format!("candidate patch {}: {words}", file.display());
    let others: Vec<&str> = with.stdout.lines().filter(|l| *l != line).collect();
    assert_eq!(others, without.stdout.lines().collect::<Vec<_>>(), "{with:?}");
    assert_eq!(with.stdout.lines().count(), others.len() + 1, "{with:?}");
    let text = std::fs::read_to_string(&file).unwrap();
    let first = text.lines().next().unwrap();
    assert_eq!(first, format!("# slip candidate patch of result {result}: {words}"));
    assert!(
        text.contains("+template <class T> int each(T x) { return bar(2, 1) + int(x); }"),
        "{text}"
    );
    assert!(!text.contains("accepted patch"), "{text}");
    // A file `--patch` would refuse: not written, the status the same.
    let elsewhere = t.path("src").join("..").join("other");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let refused = check_again(
        &t,
        &s,
        &[
            "--candidate-patch",
            t.path("d.patch").to_str().unwrap(),
            "--relative-to",
            elsewhere.to_str().unwrap(),
        ],
    );
    assert_eq!(refused.code(), without.code(), "{refused:?}");
    assert_eq!(refused.stdout, without.stdout, "{refused:?}");
    assert!(refused.stderr.contains("--candidate-patch"), "{refused:?}");
    assert!(!t.path("d.patch").exists());
}

/// WP-288 (`spec/edits.md` §8.6): `rename` with `--candidate-patch` on an
/// accepted result: the header says accepted, and the patch is the one
/// `--patch` writes after it; the status is that of the run without it.
#[test]
fn wp288_an_accepted_candidate_says_accepted() {
    let t = Tree::new("candidate-rename");
    t.write("src/lib.h", "#pragma once\nint old_name(int a);\n");
    t.write(
        "src/a.cpp",
        "#include \"lib.h\"\nint old_name(int a) { return a; }\nint u = old_name(1);\n",
    );
    t.db(&[("src/a.cpp", "")]);
    let root = t.path("src");
    let rename = |extra: &[&str]| {
        let mut args = vec![
            "rename",
            "--from",
            "old_name",
            "--to",
            "new_name",
            "--db",
            "cdb.json",
            "--owned",
            "src",
            "--store",
            "store",
            "--relative-to",
            root.to_str().unwrap(),
        ];
        args.extend(extra);
        t.slip(&args, &[])
    };
    let (c, p) = (t.path("c.patch"), t.path("p.patch"));
    let both = rename(&["--candidate-patch", c.to_str().unwrap(), "--patch", p.to_str().unwrap()]);
    assert_eq!(both.code(), Some(0), "{both:?}");
    assert!(both.has_line("state verified"), "{both:?}");
    let words = "accepted (state verified)";
    assert!(both.has_line(&format!("candidate patch {}: {words}", c.display())), "{both:?}");
    let candidate = std::fs::read_to_string(&c).unwrap();
    let patch = std::fs::read_to_string(&p).unwrap();
    let (first, rest) = candidate.split_once('\n').unwrap();
    assert_eq!(first, format!("# slip candidate patch of result {}: {words}", both.id("result")));
    assert_eq!(rest, patch);
    let same = rename(&["--candidate-patch", p.to_str().unwrap(), "--patch", p.to_str().unwrap()]);
    assert_eq!(same.code(), Some(2), "{same:?}");
}

/// WP-288, the shape of the experiment that motivated the label: the
/// rewritten call is inside a lambda in a function template's body (the
/// declared site's holder), and the template's instantiation changes with
/// it. WP-291 flips it: the only difference of `each<int>` is at the
/// declared site, so Rule S accepts it by outcome (§4.5), and it is no
/// longer a `consequence`.
#[test]
fn wp288_a_consequence_through_a_lambda_in_a_template() {
    let t = Tree::new("consequence-lambda");
    t.write(
        "src/lib.h",
        "#pragma once\nnamespace lib {\nint foo(int a, int b);\nint bar(int a, int b);\n\
         template <class T> int each(T x) {\n  \
         auto l = [](int y) { return foo(y, 2); };\n  return l(1) + int(x);\n}\n}\n",
    );
    t.write("src/a.cpp", "#include \"lib.h\"\nint ua() { return lib::each(2); }\n");
    t.db(&[("src/a.cpp", "")]);
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(&example("swap_arguments.cpp"), &[], "16", &dir);
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:6:31", 2)], "lib::each");
    assert!(!s.check.stdout.contains("not accepted:"), "{}", s.check.stdout);
}

/// WP-288 (design `verify-general-acceptance` §5.1 `bad-6`, §5.3, §5.4):
/// the class template `box` is declared changed (an edit in its base
/// clause), and an undeclared edit renames `tag(Mine)`, so
/// `box<Mine>::found` resolves to the template `tag<T>` and its type is
/// `long` where it was `int`: `bad-6`'s difference. WP-291: the
/// label is site-keyed now (§7.4), and `box<Mine>`'s differences are not
/// at the declared site (`found` holds none), so nothing is labelled and
/// Rule S accepts nothing: the undeclared edit stays its own findings, the
/// observer is not accepted, the result is `not_verified` with status 1,
/// and `apply --patch` refuses it.
#[test]
fn wp288_a_bad_6_shape_is_labelled_and_still_refused() {
    let t = Tree::new("consequence-bad-6");
    t.write(
        "src/lib.h",
        "#pragma once\nnamespace lib {\nint foo(int a, int b);\nint bar(int a, int b);\n\
         struct Mine {};\ntemplate <class T> long tag(T) { return 1; }\n\
         inline int tag(Mine) { return 2; }\ntemplate <class U> struct holder {};\n\
         template <class T> struct box : holder<decltype(foo(1, 2))> {\n  \
         decltype(tag(T())) found;\n};\n}\n",
    );
    t.write(
        "src/a.cpp",
        "#include \"lib.h\"\nint ua() { lib::box<lib::Mine> b; return int(sizeof(b.found)); }\n",
    );
    t.db(&[("src/a.cpp", "")]);
    t.write(
        "bad6.cpp",
        "#include <slip/meta.h>\n#define transform swap_inner\n\
         #include <../examples/swap_arguments.cpp>\n#undef transform\n\
         consteval void transform() {\n  swap_inner();\n  \
         for (slip::info e : slip::lookup(\"lib::tag\"))\n    \
         if (slip::is_function(e))\n      \
         for (slip::info d : slip::declarations_of(e))\n        \
         slip::replace(slip::name_range_of(d), slip::text(\"gat\"));\n}\n",
    );
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(&t.path("bad6.cpp"), &[], "16", &dir);
    assert_eq!(s.set.state, SetState::Accepted, "{s:?}");
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert_eq!(s.check.code(), Some(1), "{s:?}");
    assert!(s.check.has_line("finding derived_changed lib::box<lib::Mine>::found:"), "{s:?}");
    assert!(s.check.has_line("finding changed lib::box::found:"), "{s:?}");
    assert!(s.check.has_line("finding removed lib::tag(lib::Mine):"), "{s:?}");
    assert!(!s.check.stdout.contains("not accepted:"), "{}", s.check.stdout);
    // No derived finding, `box<Mine>::found` among them, is labelled.
    assert_eq!(verify_counters(&t, "verify.findings.derived_changed"), [4]);
    assert_eq!(verify_counters(&t, "verify.findings.consequence"), [0]);
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0]);
    assert_eq!(verify_counters(&t, "verify.outcome.consequence_only"), [0]);
    assert_eq!(verify_counters(&t, "verify.outcome.waived"), [0], "never in the tier");
    let out = t.slip(
        &["apply", "--result", &s.check.id("result"), "--patch", "x.patch", "--store", "store"],
        &[],
    );
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(!t.path("x.patch").exists());
}

/// `each`'s body holds the declared site (`foo(1, 2)` swapped by
/// `swap_arguments`, an in-force exemption of `each`) and, beside it, an
/// undeclared change (`lt(3, 4)` becomes `lt(5, 4)`, a plain `replace`
/// that declares nothing). The derived `each<int>` differs through both.
fn same_body_tree(name: &str) -> Tree {
    let t = Tree::new(name);
    t.write(
        "src/lib.h",
        "#pragma once\nnamespace lib {\nint foo(int a, int b);\nint bar(int a, int b);\n\
         int lt(int a, int b);\n\
         template <class T> int each(T x) { return foo(1, 2) + lt(3, 4) + int(x); }\n}\n",
    );
    t.write("src/a.cpp", "#include \"lib.h\"\nint ua() { return lib::each(2); }\n");
    t.db(&[("src/a.cpp", "")]);
    t.write(
        "undeclared.cpp",
        "#include <slip/meta.h>\n#define transform swap_inner\n\
         #include <../examples/swap_arguments.cpp>\n#undef transform\n\
         consteval void transform() {\n  swap_inner();\n  \
         for (slip::info e : slip::lookup(\"lib::lt\"))\n    \
         if (slip::is_function(e))\n      \
         for (slip::info call : slip::calls_to(e))\n        \
         slip::replace(slip::extent_of(slip::arguments_as_written(call)[0]), \
         slip::text(\"5\"));\n}\n",
    );
    t
}

/// The former LIMIT of §7.4 `consequence` (review of WP-288, round 1),
/// flipped by WP-291: the label was the entity holding a declared change,
/// so an undeclared change beside the declared site in the same template
/// body was labelled too. Rule S compares everything outside the site, so
/// `lt(5, 4)` is a difference outside the hole: refused `holed_differs`,
/// not labelled, not accepted.
#[test]
fn wp288_an_undeclared_change_beside_a_declared_one_is_not_labelled() {
    let t = same_body_tree("wp288-same-body");
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(&t.path("undeclared.cpp"), &[], "16", &dir);
    assert_eq!(s.set.state, SetState::Accepted, "{s:?}");
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert_eq!(s.check.code(), Some(1), "{s:?}");
    assert!(s.check.has_line("finding derived_changed lib::each<int>(int)::<definition>"), "{s:?}");
    assert!(!s.check.stdout.contains("not accepted:"), "{}", s.check.stdout);
    assert_eq!(verify_counters(&t, "verify.findings.consequence"), [0]);
    assert_eq!(verify_counters(&t, "verify.outcome.consequence_only"), [0]);
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0]);
    assert_eq!(site_refused(&t, "holed_differs"), 2);
}

/// Control for the limit: the same tree with only the declared change is
/// labelled on the derived key. The dependent direct holder still refuses.
#[test]
fn wp288_limit_control_the_declared_change_alone() {
    let t = same_body_tree("wp288-same-body-control");
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(&example("swap_arguments.cpp"), &[], "16", &dir);
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert!(s.check.stdout.contains(CONSEQUENCE_LINES), "{}", s.check.stdout);
    assert_eq!(verify_counters(&t, "verify.findings.consequence"), [1]);
    assert_eq!(verify_counters(&t, "verify.outcome.consequence_only"), [0]);
}

// WP-291 (`spec/verify.md` §4.5, Rule S): a declared change is a site.

/// A tree whose `src/lib.h` declares `lib::foo` and `lib::bar` (two `int`
/// parameters, returning `int` unless `lib` declares them itself) and
/// then holds `lib`, all in namespace `lib`; `src/a.cpp` includes it and
/// holds `a`. One unit, compiled as `std` (`-std=c++17` or later).
fn site_tree(name: &str, std: &str, lib: &str, a: &str) -> Tree {
    let t = Tree::new(name);
    let decls = if lib.contains(" foo(int") || lib.contains("Error foo(Error") {
        String::new()
    } else {
        "int foo(int a, int b);\nint bar(int a, int b);\n".to_owned()
    };
    t.write("src/lib.h", &format!("#pragma once\nnamespace lib {{\n{decls}{lib}}}\n"));
    t.write("src/a.cpp", &format!("#include \"lib.h\"\n{a}"));
    let extra = format!("-std={std}");
    t.db(&[("src/a.cpp", extra.as_str())]);
    t
}

/// The four stages of `t` with the transform at `transform`.
fn site_run(t: &Tree, transform: &Path) -> Stages {
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    t.run(transform, &[], "16", &dir)
}

/// A transform: `swap_arguments`, then `body` (statements of a consteval
/// function, `slip` names qualified), written to `name.cpp` of `t`.
fn site_transform(t: &Tree, name: &str, body: &str) -> PathBuf {
    let file = format!("{name}.cpp");
    t.write(
        &file,
        &format!(
            "#include <slip/meta.h>\n#define transform swap_inner\n\
             #include <../examples/swap_arguments.cpp>\n#undef transform\n\
             consteval void transform() {{\n  swap_inner();\n{body}\n}}\n"
        ),
    );
    t.path(&file)
}

/// `t`'s run was accepted by outcome through Rule S: `n` findings
/// accepted, each declared site of `sites` (`<path>:<line>:<column>`)
/// listed with the keys it accepted, and `template` the pattern named.
fn assert_site_accepted(t: &Tree, s: &Stages, n: u64, sites: &[(&str, u64)], template: &str) {
    assert_eq!(s.set.state, SetState::Accepted, "{s:?}");
    assert!(s.check.has_line("state verified_by_outcome"), "{s:?}");
    assert!(
        s.check.has_line("tier by_outcome: strict 0, by_outcome 1, not_accepted 0"),
        "{}",
        s.check.stdout
    );
    assert_eq!(s.check.code(), Some(0), "{s:?}");
    // Section 49: one entry per site under `declared_site`, its place the
    // pre-image's path (absolute here) with line and column, and the
    // pattern among its templates.
    let section = by_outcome(t);
    let declared: Vec<(&str, u64)> = section
        .waived
        .iter()
        .filter(|w| w.cause == "declared_site")
        .map(|w| (w.kind.as_str(), w.keys))
        .collect();
    assert_eq!(declared.len(), sites.len(), "{section:?}");
    for (site, k) in sites {
        let tail = format!("/{site}");
        assert!(declared.iter().any(|(p, n)| p.ends_with(&tail) && n == k), "{site}\n{section:?}");
    }
    assert!(
        section.templates.iter().any(|x| x.name.starts_with(template)),
        "{template}\n{section:?}"
    );
    assert_eq!(verify_counters(t, "verify.sites.accepted"), [n]);
    assert_eq!(verify_counters(t, "verify.findings.consequence"), [0]);
}

/// Section 49 (`ByOutcome`) of the one verify shard.
fn by_outcome(t: &Tree) -> slip_model::verdict::ByOutcome {
    let mut shards = verify_shards(t);
    assert_eq!(shards.len(), 1);
    let shard = shards.pop().unwrap();
    shard.by_outcome.expect("a by_outcome section")
}

/// `t`'s run was refused: `not_verified`, status 1, nothing accepted by
/// Rule S, and `finding` printed.
fn assert_site_refused(t: &Tree, s: &Stages, finding: &str) {
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert_eq!(s.check.code(), Some(1), "{s:?}");
    assert!(s.check.has_line(finding), "{finding}\n{}", s.check.stdout);
    assert_eq!(verify_counters(t, "verify.sites.accepted"), [0], "{}", s.check.stdout);
}

/// The counter `verify.sites.refused.<reason>` of the one verify shard.
fn site_refused(t: &Tree, reason: &str) -> u64 {
    verify_counters(t, &format!("verify.sites.refused.{reason}"))[0]
}

/// The reduced shape of the case Rule S is for (a reduction of a
/// `parallelForEachError`-like helper): the declared swap is in a lambda
/// written in a function template's body, and the template is
/// instantiated with a caller's lambda type. The specialisation's
/// definition differs only inside the site.
const PARALLEL: &str = "template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
                        return f(g(r[0]), g(r[5]));\n}\n\
                        template <class R, class G> int each(R &&r, G g) {\n  \
                        return reduce(r, [](int a, int b) { return foo(a, b); }, g);\n}\n";
const PARALLEL_USE: &str = "int ua() {\n  int x[6] = {};\n  \
                            return lib::each(x, [](int v) { return v; });\n}\n";

/// WP-291: the reduced shape is accepted by outcome, the site listed.
#[test]
fn wp291_the_reduced_parallel_shape_is_accepted_by_outcome_with_its_site() {
    let t = site_tree("wp291-parallel", "c++17", PARALLEL, PARALLEL_USE);
    let pre = std::fs::read(t.path("src/lib.h")).unwrap();
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:9:46", 2)], "lib::each");
    // The run applied the accepted edits (the result is
    // `verified_by_outcome`).
    let applied = s.apply.as_ref().expect("applied");
    assert_eq!(applied.code(), Some(0), "{applied:?}");
    assert_ne!(std::fs::read(t.path("src/lib.h")).unwrap(), pre);
    // §7.4: the JSON report lists the observer with `declared_site`.
    std::fs::write(t.path("src/lib.h"), &pre).unwrap();
    let out = check_again(&t, &s, &["--report", "r.json"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let report = std::fs::read_to_string(t.path("r.json")).unwrap();
    assert!(report.contains("\"declared_site\""), "{report}");
}

/// WP-291, wrong twin w1 (mutants "widen the hole by one node" and "read
/// the place from the body"): the declared swap plus an undeclared edit in
/// the same lambda body that makes `h(1)` call the other overload
/// (`h(1L)`, both `int`). Refused: the difference is outside the hole. One
/// node up from the site, and the span of every edit in the body, are both
/// `foo(a, b) + h(1)`, which would hide it.
#[test]
fn wp291_w1_an_undeclared_overload_change_beside_the_site_is_refused() {
    let lib = "int h(int);\nint h(long);\n\
               template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) { return foo(a, b) + h(1); }, g);\n}\n";
    let t = site_tree("wp291-w1", "c++17", lib, PARALLEL_USE);
    let x = site_transform(
        &t,
        "w1",
        "  for (slip::info e : slip::lookup(\"lib::h\"))\n    \
         if (slip::is_function(e))\n      \
         for (slip::info call : slip::calls_to(e))\n        \
         slip::replace(slip::extent_of(call), slip::text(\"h(1L)\"));",
    );
    let s = site_run(&t, &x);
    assert_site_refused(&t, &s, "finding derived_changed lib::each<");
    assert_eq!(site_refused(&t, "holed_differs"), 2);
    assert_eq!(verify_counters(&t, "verify.findings.consequence"), [0]);
    // Widening the declaration to an exact enclosing node must not
    // conceal the separate h(1L) edit beside the atomic swap.
    let text = t.read("src/lib.h");
    let lo = text.find("foo(a, b) + h(1)").unwrap() as u64;
    let check = check_with_places(&t, &s, |p| {
        p.lo = lo;
        p.hi = lo + "foo(a, b) + h(1)".len() as u64;
    });
    assert!(check.has_line("state not_verified"), "{check:?}");
    assert!(check.has_line("finding derived_changed lib::each<"), "{}", check.stdout);
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0]);
    assert_eq!(verify_counters(&t, "verify.findings.consequence"), [0]);
}

/// WP-291, wrong twin w2: a call containing the hole whose callee changes
/// because the hole's type changed (`bar` returns `long`, so `k` selects
/// `k(long)`). Refused.
#[test]
fn wp291_w2_a_call_around_the_hole_that_resolves_anew_is_refused() {
    let lib = "int foo(int a, int b);\nlong bar(int a, int b);\nint k(int);\nint k(long);\n\
               template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) { return k(foo(a, b)); }, g);\n}\n";
    let t = site_tree("wp291-w2", "c++17", lib, PARALLEL_USE);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed lib::each<");
    assert_eq!(site_refused(&t, "holed_differs"), 2);
}

/// WP-291, wrong twin w3: an implicit conversion appears at the hole's
/// edge (`bar` returns `long`, the lambda returns `int`). The conversion is
/// an implicit node, never a hole (`locate` tie rule 1), so it is compared
/// outside the hole. Refused.
#[test]
fn wp291_w3_a_conversion_at_the_hole_edge_is_refused() {
    let lib = "int foo(int a, int b);\nlong bar(int a, int b);\n\
               template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) -> int { return foo(a, b); }, g);\n}\n";
    let t = site_tree("wp291-w3", "c++17", lib, PARALLEL_USE);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed lib::each<");
    assert_eq!(site_refused(&t, "holed_differs"), 2);
}

/// WP-291, wrong twin w4: the declared site's new content instantiates a
/// specialisation the pre-image does not have (`twice<long>`). Step 3
/// counts the new derived key (`verify.derived.only_post`) and reports no
/// finding for it; condition 5 refuses every site of the observer while
/// such a key exists (08 §9.2: no hole excuses it).
#[test]
fn wp291_w4_a_specialisation_on_one_side_only_is_refused() {
    let lib = "int foo(int a, int b);\nint bar(int a, int b);\n\
               template <class T> int twice(T a, int b) { return int(a) + b; }\n\
               template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) { return foo(a, b); }, g);\n}\n";
    let t = site_tree("wp291-w4", "c++17", lib, PARALLEL_USE);
    let x = t.path("w4.cpp");
    t.write(
        "w4.cpp",
        "#include <slip/meta.h>\nconsteval void transform() {\n  \
         for (slip::info e : slip::lookup(\"lib::foo\"))\n    \
         if (slip::is_function(e))\n      \
         for (slip::info call : slip::calls_to(e)) {\n        \
         slip::replace(slip::extent_of(call), slip::text(\"twice<long>(b, a)\"));\n        \
         slip::expect_changed(call, \"w4\");\n      }\n}\n",
    );
    let s = site_run(&t, &x);
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert_eq!(s.check.code(), Some(1), "{s:?}");
    assert_eq!(site_refused(&t, "one_sided_specialisation"), 2);
}

/// WP-291, wrong twin w5: the site is inside a fold's pattern, expanded
/// once per element: never a hole (condition 4 and `locate` tie rule 4).
#[test]
fn wp291_w5_a_site_in_a_pack_expansion_is_refused() {
    let lib = "template <class... T> int each(T... x) {\n  \
               return (0 + ... + (foo(1, 2) * int(x)));\n}\n";
    let t = site_tree("wp291-w5", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed lib::each<");
}

/// WP-291, wrong twin w6 (`08` §9.2 "The place"): the site sits under an
/// instantiation-dependent call, `g(t, foo(1, 2))`: `unaligned`, the
/// finding kept, and labelled `consequence` (its holed comparison is
/// aligned).
#[test]
fn wp291_w6_a_site_under_a_dependent_call_is_refused() {
    let lib = "template <class T> int g(T, int) { return 0; }\n\
               template <class T> int each(T t) { return g(t, foo(1, 2)); }\n";
    let t = site_tree("wp291-w6", "c++17", lib, "int ua() { return lib::each(2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed lib::each<int>(int)::<definition>");
    assert_eq!(site_refused(&t, "under_dependent"), 2);
    assert_eq!(verify_counters(&t, "verify.findings.consequence"), [1]);
}

/// WP-291, wrong twin w7: a partial specialisation of the pattern that
/// does not hold the site, changed by an undeclared edit. Its
/// specialisation is instantiated from the partial specialisation, which
/// holds no declared site: its finding stays, and the observer is refused.
#[test]
fn wp291_w7_a_partial_specialisation_without_the_site_is_refused() {
    let lib = "int lt(int a, int b);\n\
               template <class T> struct box { int get() { return foo(1, 2); } };\n\
               template <class T> struct box<T *> { int get() { return lt(3, 4); } };\n";
    let user = "int ua() { return lib::box<int>().get() + lib::box<int *>().get(); }\n";
    let t = site_tree("wp291-w7", "c++17", lib, user);
    let x = site_transform(
        &t,
        "w7",
        "  for (slip::info e : slip::lookup(\"lib::lt\"))\n    \
         if (slip::is_function(e))\n      \
         for (slip::info call : slip::calls_to(e))\n        \
         slip::replace(slip::extent_of(slip::arguments_as_written(call)[0]), \
         slip::text(\"5\"));",
    );
    let s = site_run(&t, &x);
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert_eq!(s.check.code(), Some(1), "{s:?}");
    let f = "finding derived_changed lib::box<int *>::get()::<definition>";
    assert!(s.check.has_line(f), "{}", s.check.stdout);
    // `box<int>::get` holds the site and is accepted; the partial
    // specialisation's holds none, so it stays a finding and the observer
    // is not accepted.
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [2]);
    assert_eq!(verify_counters(&t, "verify.outcome.waived"), [0]);
}

/// WP-291, wrong twin w9 (conditions 3; mutant "accept DerivedDiffers"):
/// beside the declared site, an undeclared edit renames `mak2(int)` to
/// `make(int)`, so `decltype(make(1))` outside the site now names the new
/// overload. The type is `int` either way and both trees are equal; only
/// the operand unit under `each<int>`'s definition differs. Refused,
/// `derived_differs`, and not labelled.
#[test]
fn wp291_w9_a_derived_unit_that_differs_outside_the_tree_is_refused() {
    let lib = "int make(long);\nint mak2(int);\n\
               template <class T> int each(T x) {\n  \
               decltype(make(1)) y = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return y + int(x);\n}\n";
    let t = site_tree("wp291-w9", "c++17", lib, "int ua() { return lib::each(2); }\n");
    let x = site_transform(
        &t,
        "w9",
        "  for (slip::info e : slip::lookup(\"lib::mak2\"))\n    \
         if (slip::is_function(e))\n      \
         for (slip::info d : slip::declarations_of(e))\n        \
         slip::replace(slip::name_range_of(d), slip::text(\"make\"));",
    );
    let s = site_run(&t, &x);
    assert_site_refused(&t, &s, "finding derived_changed lib::each<int>(int)::<definition>");
    assert_eq!(site_refused(&t, "derived_differs"), 2);
    assert_eq!(verify_counters(&t, "verify.findings.consequence"), [0]);
}

/// WP-291, wrong twin w8: the edit set's declared place shifted by one
/// token (past the callee's name), rewritten by hand under its new content
/// id. No node of the definition tree has that exact extent: refused,
/// `unaligned`.
#[test]
fn wp291_w8_a_declared_place_shifted_by_one_token_is_refused() {
    let t = site_tree("wp291-w8", "c++17", PARALLEL, PARALLEL_USE);
    let pre = std::fs::read(t.path("src/lib.h")).unwrap();
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:9:46", 2)], "lib::each");
    // The run applied the accepted edits; the check below is of the
    // pre-image again.
    std::fs::write(t.path("src/lib.h"), &pre).unwrap();
    let mut set = s.set.clone();
    assert!(!set.changed.is_empty(), "{set:?}");
    for c in &mut set.changed {
        c.place.lo += "foo".len() as u64;
    }
    let bytes = set.to_bytes();
    let id = slip_model::formats::content_id(&bytes).unwrap();
    std::fs::write(t.path("store").join("edits").join(format!("{id}.edts")), &bytes).unwrap();
    let plan = t.plan();
    let id = id.to_string();
    let check = t
        .slip(&["check", "--plan", &plan, "--round", "1", "--edits", &id, "--store", "store"], &[]);
    assert!(check.has_line("state not_verified"), "{check:?}");
    assert!(check.has_line("finding derived_changed lib::each<"), "{}", check.stdout);
    // The observer's verify shard is this check's now: `(a, b)` is no
    // node of the definition tree.
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0]);
    assert_eq!(site_refused(&t, "unaligned"), 2);
}

/// `08` §9.2 `alignment-dependent-place-unaligned` (review 4's
/// `r4_dependent_place.cpp`): `g(t, kZero)` to `g(t, 0)`, the database
/// instantiating `<int>` only. The site sits under a dependent call.
#[test]
fn wp291_alignment_dependent_place_unaligned() {
    let lib = "constexpr int kZero = 0;\n\
               template <class T> int g(T, int) { return 0; }\n\
               template <class T> int each(T t) { return g(t, kZero); }\n";
    let t = site_tree("wp291-dependent-place", "c++17", lib, "int ua() { return lib::each(2); }\n");
    let x = t.path("zero.cpp");
    t.write(
        "zero.cpp",
        "#include <slip/meta.h>\nconsteval void transform() {\n  \
         for (slip::info e : slip::lookup(\"lib::kZero\"))\n    \
         for (slip::info r : slip::references_to(e)) {\n      \
         slip::replace(slip::extent_of(r), slip::text(\"0\"));\n      \
         slip::expect_changed(r, \"kZero -> 0\");\n    }\n}\n",
    );
    let s = site_run(&t, &x);
    assert_site_refused(&t, &s, "finding derived_changed lib::each<int>(int)::<definition>");
}

/// `08` §9.2 `alignment-templated-unwrap-before-dependent-call-unaligned`:
/// `g(t, wrap(1))` to `g(t, 1)`: the unwrapped site sits under the
/// dependent call `g(t, …)`.
#[test]
fn wp291_alignment_templated_unwrap_before_dependent_call_unaligned() {
    let lib = "int wrap(int v);\n\
               template <class T> int g(T, int) { return 0; }\n\
               template <class T> int each(T t) { return g(t, wrap(1)); }\n";
    let t = site_tree("wp291-unwrap", "c++17", lib, "int ua() { return lib::each(2); }\n");
    let x = t.path("unwrap.cpp");
    t.write(
        "unwrap.cpp",
        "#include <slip/meta.h>\nconsteval void transform() {\n  \
         for (slip::info e : slip::lookup(\"lib::wrap\"))\n    \
         if (slip::is_function(e))\n      \
         for (slip::info call : slip::calls_to(e)) {\n        \
         slip::replace(slip::extent_of(call), \
         slip::copy(slip::arguments_as_written(call)[0]));\n        \
         slip::expect_changed(call, \"unwrap\");\n      }\n}\n",
    );
    let s = site_run(&t, &x);
    assert_site_refused(&t, &s, "finding derived_changed lib::each<int>(int)::<definition>");
}

/// D1 (a Kiln extent gap at the pin): an instantiated `sizeof...(pack)`
/// has only `sizeof` as its written extent. A body whose pattern holds a
/// `sizeof...` is refused (`pack_query`) even where the site is plain.
#[test]
fn wp291_d1_a_body_with_sizeof_pack_is_refused() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               return [](int a, int b) { return foo(a, b); }(1, 2) + int(sizeof...(ts));\n}\n";
    let t = site_tree("wp291-d1", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed lib::each<");
    assert_eq!(site_refused(&t, "pack_query"), 2);
}

/// D2 (a Kiln extent gap at the pin): an instantiated pack index on a
/// function parameter pack is the bare element, its parents cut there. A
/// body whose pattern holds a pack index is refused (`pack_query`).
#[test]
fn wp291_d2_a_body_with_a_pack_index_is_refused() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               return [](int a, int b) { return foo(a, b); }(1, 2) + \
               [&](int a) { return a + ts...[0]; }(1);\n}\n";
    let t = site_tree("wp291-d2", "c++2c", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed lib::each<");
    assert_eq!(site_refused(&t, "pack_query"), 2);
}

/// WP-291 variant: the site in a lambda nested in the lambda of the
/// reduced shape, capturing explicitly. The innermost lambda body bounds
/// the full-expression.
#[test]
fn wp291_variant_nested_lambdas() {
    let lib = "template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) { return [a, b] { return foo(a, b); }(); }, g);\n}\n";
    let t = site_tree("wp291-nested", "c++17", lib, PARALLEL_USE);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:9:62", 2)], "lib::each");
}

/// WP-291 variant: the same nested lambda capturing by default (`[&]`).
/// Its implicit captures follow first use, which is inside the site:
/// `bar(b, a)` captures `b` first, so the closure's capture list (outside
/// the hole) differs. Refused, `holed_differs`: a real difference.
#[test]
fn wp291_variant_nested_lambdas_with_default_capture() {
    let lib = "template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) { return [&] { return foo(a, b); }(); }, g);\n}\n";
    let t = site_tree("wp291-nested-default", "c++17", lib, PARALLEL_USE);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed lib::each<");
    assert_eq!(site_refused(&t, "holed_differs"), 2);
}

/// WP-291 variant: the site in a function template's default argument.
/// A default argument is read by its callers, not part of the
/// specialisation's definition: no hole there.
#[test]
fn wp291_variant_default_argument() {
    let lib = "template <class T> int each(T x, int d = foo(1, 2)) { return d + int(x); }\n";
    let t = site_tree("wp291-default", "c++17", lib, "int ua() { return lib::each(2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [1], "{}", s.check.stdout);
}

/// WP-291 variant: the site in a requires-clause: in the declaration, not
/// the definition, so no hole.
#[test]
fn wp291_variant_requires_clause() {
    let lib = "constexpr int foo(int a, int b) { return a - b; }\n\
               constexpr int bar(int a, int b) { return a - b; }\n\
               template <class T> requires(foo(2, 1) > 0) int each(T x) { return int(x); }\n";
    let t = site_tree("wp291-requires", "c++20", lib, "int ua() { return lib::each(2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0], "{}", s.check.stdout);
}

/// WP-291 variant: the site in the branch of an `if constexpr` that the
/// specialisation keeps. The condition is dependent; the site is not
/// under it.
#[test]
fn wp291_variant_constexpr_if_branch() {
    let lib = "template <class T> int each(T x) {\n  \
               if constexpr (sizeof(T) == 4) {\n    return foo(1, 2);\n  }\n  \
               return int(x);\n}\n";
    let t = site_tree("wp291-constexpr-if", "c++17", lib, "int ua() { return lib::each(2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:7:12", 2)], "lib::each");
}

/// WP-291 variant: two declared sites in one lambda body.
#[test]
fn wp291_variant_two_sites_in_one_body() {
    let lib = "template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) { return foo(a, b) + foo(b, a); }, g);\n}\n";
    let t = site_tree("wp291-two-sites", "c++17", lib, PARALLEL_USE);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:9:46", 2), ("src/lib.h:9:58", 2)], "lib::each");
}

/// WP-291 variant: the site in a member function of a class template.
#[test]
fn wp291_variant_member_of_a_class_template() {
    let lib = "template <class T> struct box {\n  int get() { return foo(1, 2); }\n  T t;\n};\n";
    let t = site_tree("wp291-member", "c++17", lib, "int ua() { return lib::box<int>().get(); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:6:22", 2)], "lib::box");
}

/// WP-291 variant: the site written as a macro argument.
#[test]
fn wp291_variant_macro_argument_site() {
    let lib = "#define LIB_ID(x) (x)\n\
               template <class T> int each(T x) {\n  \
               return [](int a, int b) { return LIB_ID(foo(a, b)); }(1, 2) + int(x);\n}\n";
    let t = site_tree("wp291-macro", "c++17", lib, "int ua() { return lib::each(2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    // The argument is spelled in the file, so its written extent is the
    // site; the macro's parentheses are outside the hole and compared.
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:7:43", 2)], "lib::each");
}

/// D2 on a non-type template parameter pack (a Kiln extent gap at the
/// pin): `a + xs...[0]` instantiates cut to `a + xs`, the index ending the
/// expression. A body whose pattern holds a pack index is refused
/// (`pack_query`).
#[test]
fn wp291_d2_a_body_with_an_nttp_pack_index_is_refused() {
    let lib = "template <int... xs> int each(int a) {\n  \
               return [](int a, int b) { return foo(a, b); }(1, 2) + (a + xs...[0]);\n}\n";
    let t = site_tree("wp291-d2-nttp", "c++2c", lib, "int ua() { return lib::each<1, 2>(3); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed lib::each<");
    assert_eq!(site_refused(&t, "pack_query"), 2);
}

#[test]
fn wp291_site_lambda_captures_a_pack() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               return [ts...](int a, int b) { return foo(a, b); }(1, 2);\n}\n";
    let t = site_tree("wp291-lcp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
    assert!(site_refused(&t, "generic_lambda") > 0, "{}", s.check.stdout);
}

#[test]
fn wp291_site_in_a_generic_lambda_with_its_own_pack() {
    let lib = "template <class T> int each(T x) {\n  \
               return [](auto... v) { return foo(1, 2); }(x, x);\n}\n";
    let t = site_tree("wp291-glp", "c++17", lib, "int ua() { return lib::each(2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
    assert!(site_refused(&t, "generic_lambda") > 0, "{}", s.check.stdout);
}

#[test]
fn wp291_site_lambda_body_holds_a_fold() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               return [&](int a, int b) {\n    int r = foo(a, b);\n    \
               return r + (0 + ... + int(ts));\n  }(1, 2);\n}\n";
    let t = site_tree("wp291-lbf", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
    assert!(site_refused(&t, "pack") > 0, "{}", s.check.stdout);
}

#[test]
fn wp291_lambda_pack_elsewhere_in_the_body() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + [](auto... v) { return (0 + ... + int(v)); }(ts...);\n}\n";
    let t = site_tree("wp291-lp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
    assert!(site_refused(&t, "generic_lambda") > 0, "{}", s.check.stdout);
}

#[test]
fn wp291_lambda_in_fold_elsewhere_in_the_body() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + (0 + ... + [&] { return int(ts); }());\n}\n";
    let t = site_tree("wp291-lf", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
    assert!(site_refused(&t, "pack") > 0, "{}", s.check.stdout);
}

fn check_with_places(t: &Tree, s: &Stages, f: impl Fn(&mut slip_model::edits::Place)) -> Out {
    let mut set = s.set.clone();
    assert!(!set.changed.is_empty(), "{set:?}");
    for c in &mut set.changed {
        f(&mut c.place);
    }
    check_with_set(t, &set)
}

fn check_with_set(t: &Tree, set: &EditSet) -> Out {
    let bytes = set.to_bytes();
    let id = slip_model::formats::content_id(&bytes).unwrap();
    std::fs::write(t.path("store").join("edits").join(format!("{id}.edts")), &bytes).unwrap();
    let plan = t.plan();
    let id = id.to_string();
    t.slip(&["check", "--plan", &plan, "--round", "1", "--edits", &id, "--store", "store"], &[])
}

#[test]
fn wp291_budget_keeps_the_257th_specialisation_as_a_consequence() {
    use std::fmt::Write as _;
    let lib =
        "template<int N> int each() { return [](int a,int b) { return foo(a, b); }(N, 2); }\n";
    let mut user = String::from("int ua() { int n = 0;\n");
    for i in 0..257 {
        writeln!(user, "n += lib::each<{i}>();").unwrap();
    }
    user.push_str("return n; }\n");
    let t = site_tree("wp291-budget", "c++17", lib, &user);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert!(s.check.has_line("state not_verified"));
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [257]);
    assert_eq!(site_refused(&t, "budget"), 1);
    assert_eq!(verify_counters(&t, "verify.findings.consequence"), [1]);
}

#[test]
fn wp291_parallel_move_only_arguments_in_the_reduction_lambda() {
    let lib = r"struct Error {
  int value;
  Error(int n) : value(n) {}
  Error(Error &&);
  Error(const Error &) = delete;
  ~Error();
};
using Ref = Error *;
Error unwrap(Ref);
Ref wrap(Error);
Error foo(Error, Error);
Error bar(Error, Error);
template<class R, class F, class G> Ref reduce(R &&r, F f, G g) {
  return f(g(r[0]), g(r[5]));
}
template<class R, class G> Error each(R &&r, G g) {
  return unwrap(reduce(r, [](Ref Lhs, Ref Rhs) {
    return wrap(foo(unwrap(Lhs), unwrap(Rhs)));
  }, [&](auto &&v) { return wrap(g(v)); }));
}
";
    let t = site_tree(
        "wp291-move-only",
        "c++17",
        lib,
        "int ua() { int nums[6] = {}; return lib::each(nums, [](int v) -> lib::Error { return lib::Error(v); }).value; }\n",
    );
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(
        &example("swap_arguments.cpp"),
        &[r#"-DSWAP_PAIRS={"lib::foo","lib::foo"}"#],
        "16",
        &dir,
    );
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:20:17", 2)], "lib::each");
    assert!(
        s.check.has_line("finding derived_changed lib::each<int (&)[6], (lambda)>"),
        "{}",
        s.check.stdout
    );
    assert!(t.read("src/lib.h").contains("foo(unwrap(Rhs), unwrap(Lhs))"));
}

/// A pack need not be expanded in the sibling's body. A declaration
/// or capture alone is enough to make its rebuilt extent untrusted.
#[test]
fn wp291_sibling_lambda_with_an_unused_pack() {
    for (name, sibling) in [
        ("wp291-unused-param", "[](auto... v) { return 0; }(1, 2)"),
        ("wp291-unused-capture", "[ts...] { return 0; }()"),
    ] {
        let lib = format!(
            "template <class... T> int each(T... ts) {{
                int r = [](int a, int b) {{ return foo(a, b); }}(1, 2);
                return r + {sibling};
            }}\n"
        );
        let t = site_tree(name, "c++17", &lib, "int ua() { return lib::each(1, 2); }\n");
        let s = site_run(&t, &example("swap_arguments.cpp"));
        assert_site_refused(&t, &s, "finding derived_changed");
        assert!(site_refused(&t, "generic_lambda") > 0, "{}", s.check.stdout);
    }
}

fn change_h(t: &Tree) -> PathBuf {
    site_transform(
        t,
        "change_h",
        r#"  for (slip::info e : slip::lookup("lib::h"))
    if (slip::is_function(e))
      for (slip::info call : slip::calls_to(e))
        slip::replace(slip::extent_of(call), slip::text("h(1L)"));"#,
    )
}

#[test]
fn wp470_plain_swap_lists_the_direct_holder() {
    let t = site_tree(
        "wp470-plain",
        "c++17",
        "inline int k(int a, int b) { return foo(a, b); }\n",
        "int ua() { return lib::k(1, 2); }\n",
    );
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 1, &[("src/lib.h:5:37", 1)], "lib::k");
    assert!(t.read("src/lib.h").contains("return bar(b, a);"));
}

#[test]
fn wp470_undeclared_overload_change_in_the_same_expression() {
    let t = site_tree(
        "wp470-overload",
        "c++17",
        "int h(int);\nint h(long);\ninline int k(int a, int b) { return foo(a, b) + h(1); }\n",
        "int ua() { return lib::k(1, 2); }\n",
    );
    let s = site_run(&t, &change_h(&t));
    assert_site_refused(&t, &s, "finding changed lib::k");
    assert_eq!(site_refused(&t, "holed_differs"), 1);
    assert!(
        s.check
            .stdout
            .lines()
            .any(|line| line.starts_with("finding changed lib::k") && line.contains("lib::h")),
        "{}",
        s.check.stdout
    );
    let text = t.read("src/lib.h");
    let lo = text.find("foo(a, b) + h(1)").unwrap() as u64;
    let check = check_with_places(&t, &s, |p| {
        p.lo = lo;
        p.hi = lo + "foo(a, b) + h(1)".len() as u64;
    });
    assert!(check.has_line("state not_verified"), "{}", check.stdout);
    assert_eq!(site_refused(&t, "unmappable_place"), 1);
}

#[test]
fn wp470_undeclared_neighbours() {
    for (name, lib, user) in [
        ("body", "int k() { int x = foo(1, 2); return x + h(1); }", "lib::k()"),
        ("between", "int k() { return foo(1, 2) + h(1) + foo(3, 4); }", "lib::k()"),
        (
            "member",
            "struct C { int k() { return foo(1, 2); } int n() { return h(1); } };",
            "lib::C().k() + lib::C().n()",
        ),
        ("default", "int k(int x = foo(1, 2)) { return h(1) + x; }", "lib::k()"),
        ("init", "struct C { int x = foo(1, 2); int y = h(1); };", "lib::C().x"),
        ("lambda", "int k() { return [] { return foo(1, 2) + h(1); }(); }", "lib::k()"),
    ] {
        let t = site_tree(
            &format!("wp470-{name}"),
            "c++17",
            &format!("int h(int); int h(long);\n{lib}\n"),
            &format!("int ua() {{ return {user}; }}\n"),
        );
        let s = site_run(&t, &change_h(&t));
        assert!(
            !s.set.changed.is_empty()
                && s.check.has_line("state not_verified")
                && s.check.has_line("finding "),
            "{name} {}",
            s.check.stdout
        );
    }
}

#[test]
fn wp470_conversion_and_enclosing_callee_are_outside_the_site() {
    for expr in ["foo(1, 2)", "h(foo(1, 2))"] {
        let lib = format!(
            "int foo(int, int); long bar(int, int); int h(int); int h(long);\nint k() {{ return {expr}; }}\n"
        );
        let t = site_tree("wp470-edge", "c++17", &lib, "int ua() { return lib::k(); }\n");
        let s = site_run(&t, &example("swap_arguments.cpp"));
        assert_site_refused(&t, &s, "finding changed lib::k");
        assert_eq!(site_refused(&t, "holed_differs"), 1);
    }
}

const CONSTEXPR_FUNCS: &str = "constexpr int foo(int a, int b) { return a + 2*b; }\nconstexpr int bar(int a, int b) { return a + 2*b; }\n";

#[test]
fn wp470_a_place_declared_for_another_key_opens_no_hole() {
    let t = site_tree(
        "wp470-rekey",
        "c++17",
        "inline int k() { return foo(1, 2) + foo(3, 4); }\ninline int m() { return foo(5, 6); }\n",
        "int ua() { return lib::k() + lib::m(); }\n",
    );
    let pre = t.read("src/lib.h");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert!(s.check.has_line("state verified_by_outcome"), "{}", s.check.stdout);
    t.write("src/lib.h", &pre);
    let at = |w: &str| pre.find(w).unwrap() as u64;
    let (p2, p3) = (at("foo(3, 4)"), at("foo(5, 6)"));
    let mut set = s.set;
    let m = set.changed.iter().find(|c| c.place.lo == p3).expect("m's entry").key;
    let e = set.changed.iter_mut().find(|c| c.place.lo == p2).expect("k's second entry");
    assert_ne!(e.key, m);
    e.key = m;
    set.changed.sort_by_key(|c| (c.key, c.place.file, c.place.lo, c.place.hi));
    let check = check_with_set(&t, &set);
    assert!(check.has_line("state not_verified"), "{}", check.stdout);
    assert!(check.has_line("finding changed lib::k()"), "{}", check.stdout);
}

#[test]
fn wp470_equal_observer_cannot_clear_an_unmappable_place() {
    let t = site_tree(
        "wp470-equal",
        "c++17",
        "int k() { return foo(1, 2); }\n",
        "int ua() { return lib::k(); }\n",
    );
    // A whitespace edit makes b read the overlay (avoiding Rule U)
    // while leaving its group sums equal. It never includes lib.h.
    let b = "namespace lib { int h(long); int ub() { return h( 1L ); } }\n";
    t.write("src/b.cpp", b);
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", "")]);
    let pre = t.read("src/lib.h");
    let s = site_run(&t, &change_h(&t));
    assert!(s.check.has_line("state verified_by_outcome"), "{}", s.check.stdout);
    assert!(t.read("src/b.cpp").contains("return h(1L);"));
    t.write("src/lib.h", &pre);
    t.write("src/b.cpp", b);
    let check = check_with_places(&t, &s, |p| p.lo += 1);
    assert!(check.has_line("state not_verified"), "{}", check.stdout);
    assert!(check.stdout.contains("unverifiable 1"), "{}", check.stdout);
    let shard = verify_shards(&t)
        .into_iter()
        .find(|s| s.inputs.iter().flatten().any(|i| i.path.ends_with(b"/b.cpp")))
        .unwrap();
    let v = shard.verdict.unwrap();
    assert_eq!(v.kind, slip_model::verdict::VerdictKind::Unverifiable);
    assert_eq!(v.reason, "unmappable_place");
}

#[test]
fn wp470_undeclared_change_in_the_same_member_initialiser() {
    let t = site_tree(
        "wp470-init-same",
        "c++17",
        "int h(int); int h(long);\nstruct C { int x = foo(1, 2) + h(1); };\n",
        "int ua() { return lib::C().x; }\n",
    );
    let s = site_run(&t, &change_h(&t));
    assert!(!s.set.changed.is_empty());
    assert_site_refused(&t, &s, "finding changed lib::C::x");
}

#[test]
fn wp470_hole_type_under_sizeof() {
    hole_type("sizeof", "unsigned long k() { return sizeof(foo(1, 2)); }");
}

#[test]
fn wp470_hole_type_under_void_cast() {
    hole_type("void-cast", "int k() { (void)foo(1, 2); return 0; }");
}

fn hole_type(name: &str, body: &str) {
    let lib = format!("int foo(int, int); long bar(int, int);\ninline {body}\n");
    let t = site_tree(&format!("wp470-{name}"), "c++17", &lib, "auto ua() { return lib::k(); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding changed lib::k()");
    assert_eq!(site_refused(&t, "holed_differs"), 1);
}

#[test]
fn wp470_constexpr_readers_outside_the_site() {
    for (name, body) in [
        ("bound", "unsigned long k() { int a[foo(1, 2)] = {}; return sizeof(a); }"),
        (
            "local",
            "unsigned long k() { constexpr int v = foo(1, 2); int a[v] = {}; return sizeof(a); }",
        ),
        (
            "argument",
            "template<int N> int get() { return N; } int k() { return get<foo(1, 2)>(); }",
        ),
        ("branch", "int k() { if constexpr (foo(1, 2) > 4) return 1; else return 0; }"),
    ] {
        let lib = format!("{CONSTEXPR_FUNCS}{body}\n");
        let t =
            site_tree(&format!("wp470-{name}"), "c++17", &lib, "auto ua() { return lib::k(); }\n");
        let s = site_run(&t, &example("swap_arguments.cpp"));
        assert!(!s.set.changed.is_empty());
        assert!(s.check.has_line("state not_verified"), "{name} {}", s.check.stdout);
        assert!(s.check.has_line("finding changed lib::k()"), "{name} {}", s.check.stdout);
    }
}

#[test]
fn wp470_constexpr_template_argument_in_the_reader() {
    let t = site_tree(
        "wp470-template-reader",
        "c++17",
        &format!("{CONSTEXPR_FUNCS}constexpr int k() {{ return foo(1, 2); }}\n"),
        "template<int N> struct A { static int v() { return N; } };\nint ua() { return A<lib::k()>::v(); }\n",
    );
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert!(s.check.has_line("state not_verified"), "{}", s.check.stdout);
    assert!(s.check.has_line("finding changed lib::k()"), "{}", s.check.stdout);
    assert!(s.check.has_line("finding changed ua()"), "{}", s.check.stdout);
}

#[test]
fn wp470_the_enclosing_overload_is_not_a_site() {
    let lib = "int foo(int, int); long bar(int, int); int h(int); int h(long);\nint k() { return h(foo(1, 2)); }\n";
    let t = site_tree("wp470-wider", "c++17", lib, "int ua() { return lib::k(); }\n");
    let pre = t.read("src/lib.h");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert!(s.check.has_line("state not_verified"), "{}", s.check.stdout);
    let call = pre.find("h(foo(1, 2))").unwrap() as u64;
    let arg = pre.find("foo(1, 2)").unwrap() as u64 + 4;
    let narrowed = check_with_places(&t, &s, |p| {
        p.lo = arg;
        p.hi = arg + 1;
    });
    assert!(narrowed.has_line("state not_verified"), "{}", narrowed.stdout);
    assert!(narrowed.has_line("finding changed lib::k()"), "{}", narrowed.stdout);
    let widened = check_with_places(&t, &s, |p| {
        p.lo = call;
        p.hi = call + "h(foo(1, 2))".len() as u64;
    });
    assert!(widened.has_line("state not_verified"), "{}", widened.stdout);
    assert_eq!(site_refused(&t, "unaligned"), 1);
}

#[test]
fn wp470_controls_and_constexpr_reader() {
    let funcs = CONSTEXPR_FUNCS;
    for (name, lib, user, sites) in [
        ("two", "int k() { return foo(1, 2) + foo(3, 4); }", "lib::k()", 2),
        ("class", "struct C { int k() { return foo(1, 2); } };", "lib::C().k()", 1),
        ("constexpr", "constexpr int k() { return foo(1, 2); }", "lib::k()", 1),
        ("lambda", "int k() { return [] { return foo(1, 2); }(); }", "lib::k()", 1),
    ] {
        let t = site_tree(
            &format!("wp470-{name}"),
            "c++17",
            &format!("{funcs}{lib}\n"),
            &format!("int ua() {{ return {user}; }}\n"),
        );
        let s = site_run(&t, &example("swap_arguments.cpp"));
        assert!(s.check.has_line("state verified_by_outcome"), "{name} {}", s.check.stdout);
        let section = by_outcome(&t);
        assert_eq!(
            section
                .waived
                .iter()
                .filter(|w| w.cause == "declared_site" && w.kind.contains("/src/lib.h:"))
                .count(),
            sites,
            "{name} {section:?}"
        );
    }
    let t = site_tree(
        "wp470-reader",
        "c++17",
        &format!("{funcs}constexpr int k() {{ return foo(1, 2); }}\n"),
        "int arr[lib::k()];\n",
    );
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert!(
        s.check.has_line("state not_verified") && s.check.stdout.contains("arr"),
        "{}",
        s.check.stdout
    );
}

#[test]
fn wp470_an_unmappable_place_cannot_exempt_a_plain_function() {
    let t = site_tree(
        "wp470-invalid",
        "c++17",
        "int k() { return foo(1, 2); }\n",
        "int ua() { return lib::k(); }\n",
    );
    let pre = t.read("src/lib.h");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert!(s.check.has_line("state verified_by_outcome"), "{}", s.check.stdout);
    t.write("src/lib.h", &pre);
    // Starts inside the callee replacement. There is no post-image
    // boundary for this byte, even though the edit shares the place.
    let check = check_with_places(&t, &s, |p| p.lo += 1);
    assert!(check.has_line("state not_verified"), "{}", check.stdout);
    assert!(check.stdout.contains("unmappable_place"), "{}", check.stdout);
    assert_eq!(site_refused(&t, "unmappable_place"), 1);
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0]);
}

#[test]
fn wp470_supplied_changed_keys_cannot_widen_an_edit_set() {
    use slip_model::declared::Declared;
    let t = site_tree(
        "wp470-narrow",
        "c++17",
        "int h(int); int h(long); int k() { return foo(1, 2) + h(1); }\n",
        "int ua() { return lib::k(); }\n",
    );
    let s = site_run(&t, &change_h(&t));
    assert_site_refused(&t, &s, "finding changed lib::k");
    let key = s.set.changed[0].key;
    let given = Declared::new(vec![], vec![key], vec![], vec![]).unwrap();
    std::fs::write(t.path("given.decl"), given.to_bytes()).unwrap();
    let check = check_again(&t, &s, &["--declared", "given.decl"]);
    assert!(check.has_line("state not_verified"), "{}", check.stdout);
    assert!(check.has_line("finding changed lib::k"), "{}", check.stdout);
}

#[test]
fn wp470_unmappable_place_with_an_unrelated_waiver() {
    let t = site_tree(
        "wp470-mixed",
        "c++17",
        "int k() { return foo(1,1); }\n",
        r"template<class T> constexpr bool empty_v() { return __is_empty(T); }
template<class T> struct empty { static constexpr bool value = empty_v<T>(); };
template<class T, bool = empty<T>::value> struct head { T field; };
int ua() { head<int> x{1}; return lib::k() + x.field; }
",
    );
    let pre = t.read("src/lib.h");
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(
        &example("swap_arguments.cpp"),
        &[r#"-DSWAP_PAIRS={"lib::foo","lib::foo"}"#],
        "16",
        &dir,
    );
    // The swap leaves the same calls and arguments. The default
    // argument of head<int> independently qualifies for a waiver.
    assert!(s.check.has_line("state verified_by_outcome"), "{}", s.check.stdout);
    assert!(s.check.stdout.contains("finding derived_indeterminate"), "{}", s.check.stdout);
    t.write("src/lib.h", &pre);
    let check = check_with_places(&t, &s, |p| p.lo += 1);
    assert!(check.has_line("state not_verified"), "{}", check.stdout);
    assert!(check.stdout.contains("unmappable_place"), "{}", check.stdout);
}

const RENAME_K: &str = "  for (slip::info e : slip::lookup(\"lib::k\"))\n    \
                        for (slip::info d : slip::declarations_of(e))\n      \
                        slip::replace(slip::name_range_of(d), slip::identifier(\"h\"));";

/// Only the swap writes inside `foo(a, b) + h(1L)`. Renaming k(long)
/// outside the widened place changes which overload h(1L) selects.
#[test]
fn wp291_widened_place_hides_a_selection_changed_from_outside() {
    let lib = "int h(int);\nint k(long);\n\
               template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) { return foo(a, b) + h(1L); }, g);\n}\n";
    let t = site_tree("wp291-r3-widen-out", "c++17", lib, PARALLEL_USE);
    let x = site_transform(&t, "rk", RENAME_K);
    let s = site_run(&t, &x);
    assert_site_refused(&t, &s, "finding derived_changed lib::each<");
    assert_eq!(site_refused(&t, "holed_differs"), 2);
    let text = t.read("src/lib.h");
    let lo = text.find("foo(a, b) + h(1L)").unwrap() as u64;
    let hi = lo + "foo(a, b) + h(1L)".len() as u64;
    let check = check_with_places(&t, &s, |p| {
        p.lo = lo;
        p.hi = hi;
    });
    assert!(check.has_line("state not_verified"), "{check:?}");
    assert!(check.has_line("finding derived_changed lib::each<"), "{}", check.stdout);
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0]);
    assert_eq!(site_refused(&t, "unaligned"), 2);
    assert_eq!(verify_counters(&t, "verify.findings.consequence"), [0]);
}

/// A non-generic lambda can still declare a pack of the enclosing
/// template's types (`T... xs`).
#[test]
fn wp291_site_lambda_with_an_enclosing_pack_parameter() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               return [](T... xs) { return foo(1, 2); }(ts...);\n}\n";
    let t = site_tree("wp291-r3-lpp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
    assert_eq!(site_refused(&t, "generic_lambda"), 2);
}

/// The same lambda as a sibling of the site's lambda.
#[test]
fn wp291_sibling_lambda_with_an_enclosing_pack_parameter() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + [](T... xs) { return 0; }(ts...);\n}\n";
    let t = site_tree("wp291-r3-slpp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
    assert_eq!(site_refused(&t, "generic_lambda"), 2);
}

/// A type-level pack expansion (`list<T...>`) in the body of the lambda
/// that holds the site ("an expansion ... in a lambda body").
#[test]
fn wp291_site_lambda_body_holds_a_type_pack_expansion() {
    let lib = "template <class... X> struct list { int n = 0; };\n\
               template <class... T> int each(T... ts) {\n  \
               return [](int a, int b) { list<T...> l; return foo(a, b) + l.n; }(1, 2);\n}\n";
    let t = site_tree("wp291-r3-ltp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
}

/// The same, in a sibling lambda.
#[test]
fn wp291_sibling_lambda_body_holds_a_type_pack_expansion() {
    let lib = "template <class... X> struct list { int n = 0; };\n\
               template <class... T> int each(T... ts) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + [] { list<T...> l; return l.n; }();\n}\n";
    let t = site_tree("wp291-r3-sltp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
    assert_eq!(site_refused(&t, "pack"), 2);
}

/// Control: a pack-free generic sibling is allowed (spec 4.5); the site's
/// own lambda is plain. Expected accepted by outcome.
#[test]
fn wp291_control_pack_free_generic_sibling() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + [](auto v) { return v; }(0);\n}\n";
    let t = site_tree("wp291-r3-gs", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:6:37", 2)], "lib::each");
}

// ---------------------------------------------------------------------
// Reviewer probes (WP-470 review). Each asserts the brief's expectation.

fn show(what: &str, t: &Tree, out: &Out) {
    eprintln!("== {what}: code {:?}\n{}\n-- stderr:\n{}", out.code(), out.stdout, out.stderr);
    let _ = t;
}

fn constexpr_funcs() -> &'static str {
    "constexpr int foo(int a, int b) { return a + 2*b; }\nconstexpr int bar(int a, int b) { return a + 2*b; }\n"
}

/// Attack 2: the entity-wide path through `slip verify --declared` with a
/// standalone (whole-entity) declaration of the transform's own key, on the
/// transform's overlay. The brief (item 5) asks for a named refusal.
#[test]
fn zz_r308_standalone_declaration_on_the_transform_overlay() {
    use slip_model::declared::Declared;
    let t = site_tree(
        "zz308-standalone",
        "c++17",
        "int h(int);\nint h(long);\ninline int k(int a, int b) { return foo(a, b) + h(1); }\n",
        "int ua() { return lib::k(1, 2); }\n",
    );
    let s = site_run(&t, &change_h(&t));
    show("check", &t, &s.check);
    assert!(s.check.has_line("state not_verified"), "{}", s.check.stdout);
    let overlay = s.check.id("overlay");
    let key = s.set.changed[0].key;
    let whole = Declared::new(vec![], vec![key], vec![], vec![]).unwrap();
    std::fs::write(t.path("whole.decl"), whole.to_bytes()).unwrap();
    let plan = t.plan();
    let out = t.slip(
        &["verify", "--plan", &plan, "--round", "1", "--declared", "whole.decl", "--overlay",
          &overlay, "--store", "store"],
        &[],
    );
    show("verify --declared whole.decl --overlay", &t, &out);
    assert_ne!(out.code(), Some(0), "the undeclared h(1) -> h(1L) is accepted: {}", out.stdout);
}

fn refused(name: &str, lib: &str, user: &str, transform: Option<&str>) {
    let t = site_tree(&format!("zz308-{name}"), "c++17", lib, user);
    let x = match transform {
        Some("h") => change_h(&t),
        _ => example("swap_arguments.cpp"),
    };
    let s = site_run(&t, &x);
    show(name, &t, &s.check);
    eprintln!("-- lib.h now:\n{}", t.read("src/lib.h"));
    assert!(!s.set.edits.is_empty(), "{name}: no edits {s:?}");
    assert!(s.check.has_line("state not_verified"), "{name}: accepted\n{}", s.check.stdout);
}

fn accepted(name: &str, lib: &str, user: &str) {
    let t = site_tree(&format!("zz308-{name}"), "c++17", lib, user);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    show(name, &t, &s.check);
    assert!(!s.set.edits.is_empty(), "{name}: no edits {s:?}");
    assert!(s.check.has_line("state verified_by_outcome"), "{name}\n{}", s.check.stdout);
}

/// Edge: the hole's value read at compile time by an array bound in the
/// same function; sizeof(arr) changes 20 -> 16.
#[test]
fn zz_r308_array_bound_in_the_same_function() {
    refused(
        "arr-same",
        &format!("{}inline unsigned long k() {{ int arr[foo(1, 2)] = {{}}; return sizeof(arr); }}\n", constexpr_funcs()),
        "unsigned long ua() { return lib::k(); }\n",
        None,
    );
}

/// Edge: the same through a constexpr local.
#[test]
fn zz_r308_array_bound_through_a_constexpr_local() {
    refused(
        "arr-local",
        &format!("{}inline unsigned long k() {{ constexpr int v = foo(1, 2); int arr[v] = {{}}; return sizeof(arr); }}\n", constexpr_funcs()),
        "unsigned long ua() { return lib::k(); }\n",
        None,
    );
}

/// Edge: the hole is a template argument; the enclosing call's callee
/// changes get<5> -> get<4>.
#[test]
fn zz_r308_template_argument_in_the_same_function() {
    refused(
        "targ-same",
        &format!("{}template <int N> int get() {{ return N; }}\ninline int k() {{ return get<foo(1, 2)>(); }}\n", constexpr_funcs()),
        "int ua() { return lib::k(); }\n",
        None,
    );
}

/// Edge: if constexpr selects the other branch (5 > 4 -> 4 > 4).
#[test]
fn zz_r308_if_constexpr_in_the_same_function() {
    refused(
        "ifc-same",
        &format!("{}inline int k() {{ if constexpr (foo(1, 2) > 4) return 1; else return 0; }}\n", constexpr_funcs()),
        "int ua() { return lib::k(); }\n",
        None,
    );
}

/// Done item: a constexpr function whose changed value is read as a
/// template argument by a user (the PR tests only the array bound).
#[test]
fn zz_r308_constexpr_value_read_as_a_template_argument() {
    refused(
        "targ-user",
        &format!("{}constexpr int k() {{ return foo(1, 2); }}\n", constexpr_funcs()),
        "template <int N> struct A { static int v() { return N; } };\nint ua() { return A<lib::k()>::v(); }\n",
        None,
    );
}

/// Edge: the hole's type changes int -> long and an `auto` local consumes it.
#[test]
fn zz_r308_auto_local_consumes_the_hole_type() {
    refused(
        "auto",
        "int foo(int a, int b);\nlong bar(int a, int b);\ninline unsigned long k() { auto x = foo(1, 2); return sizeof(x); }\n",
        "unsigned long ua() { return lib::k(); }\n",
        None,
    );
}

/// Attack 1: a macro-expanded site with an undeclared edit beside it.
#[test]
fn zz_r308_macro_argument_site_with_an_undeclared_neighbour() {
    refused(
        "macro",
        "#define CALL(x) x\nint h(int);\nint h(long);\ninline int k() { return CALL(foo(1, 2)) + h(1); }\n",
        "int ua() { return lib::k(); }\n",
        Some("h"),
    );
}

/// A key with two units (a redeclaration with a default argument, then
/// the definition holding the site): the undeclared h(1) -> h(1L) is in
/// the other unit of the same key.
#[test]
fn zz_r308_redeclaration_default_argument_beside_a_site_in_the_definition() {
    refused(
        "redecl",
        "int h(int);\nint h(long);\nint k(int x = h(1));\ninline int k(int x) { return foo(x, 2); }\n",
        "int ua() { return lib::k(3); }\n",
        Some("h"),
    );
}

/// Undeclared edit in an out-of-line member definition beside the site.
#[test]
fn zz_r308_out_of_line_member_with_an_undeclared_neighbour() {
    refused(
        "ool-wrong",
        "int h(int);\nint h(long);\nstruct C { int k(); };\ninline int C::k() { return foo(1, 2) + h(1); }\n",
        "int ua() { return lib::C().k(); }\n",
        Some("h"),
    );
}

/// Control: the plain swap in an out-of-line member function definition.
#[test]
fn zz_r308_control_out_of_line_member() {
    accepted(
        "ool",
        "struct C { int k(); };\ninline int C::k() { return foo(1, 2); }\n",
        "int ua() { return lib::C().k(); }\n",
    );
}

/// Control: a free function declared, then defined.
#[test]
fn zz_r308_control_declared_then_defined() {
    accepted(
        "decl-def",
        "int k();\ninline int k() { return foo(1, 2); }\n",
        "int ua() { return lib::k(); }\n",
    );
}

/// Control: a namespace-scope variable initialiser holding the site.
#[test]
fn zz_r308_control_variable_initialiser() {
    accepted("var", "inline int g = foo(1, 2);\n", "int ua() { return lib::g; }\n");
}

/// Wrong twin: a variable initialiser with the undeclared edit beside it.
#[test]
fn zz_r308_variable_initialiser_with_an_undeclared_neighbour() {
    refused(
        "var-wrong",
        "int h(int);\nint h(long);\ninline int g = foo(1, 2) + h(1);\n",
        "int ua() { return lib::g; }\n",
        Some("h"),
    );
}

/// Kills the hand mutant that drops `restrict_direct` (verify_sites.rs):
/// a place written inside `k` but declared for key `m` must not open a
/// hole in `k`. The second swap in `k` is re-keyed to `m` in the edit set.
#[test]
fn zz_r308_a_place_declared_for_another_key_opens_no_hole() {
    let t = site_tree(
        "zz308-rekey",
        "c++17",
        "inline int k() { return foo(1, 2) + foo(3, 4); }\ninline int m() { return foo(5, 6); }\n",
        "int ua() { return lib::k() + lib::m(); }\n",
    );
    let pre = t.read("src/lib.h");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    show("control", &t, &s.check);
    assert!(s.check.has_line("state verified_by_outcome"), "{}", s.check.stdout);
    t.write("src/lib.h", &pre);
    let at = |w: &str| pre.find(w).unwrap() as u64;
    let (p2, p3) = (at("foo(3, 4)"), at("foo(5, 6)"));
    let mut set = s.set.clone();
    eprintln!("changed: {:?}", set.changed.iter().map(|c| (c.key, c.place.lo, c.place.hi)).collect::<Vec<_>>());
    let m = set.changed.iter().find(|c| c.place.lo == p3).expect("m's entry").key;
    let e = set.changed.iter_mut().find(|c| c.place.lo == p2).expect("k's second entry");
    assert_ne!(e.key, m);
    e.key = m;
    set.changed.sort_by(|a, b| (a.key, a.place.file, a.place.lo, a.place.hi).cmp(&(b.key, b.place.file, b.place.lo, b.place.hi)));
    let bytes = set.to_bytes();
    let id = slip_model::formats::content_id(&bytes).unwrap();
    std::fs::write(t.path("store").join("edits").join(format!("{id}.edts")), &bytes).unwrap();
    let plan = t.plan();
    let id = id.to_string();
    let check = t.slip(&["check", "--plan", &plan, "--round", "1", "--edits", &id, "--store", "store"], &[]);
    show("re-keyed", &t, &check);
    assert!(check.has_line("state not_verified"), "{}", check.stdout);
}

// Coordinator follow-up: the PR's wp470_undeclared_neighbours subcases one
// by one (its loop stops at the first failure), so a mutant run shows which
// subcases depend on the site-scoped rule.
fn neighbour(name: &str, lib: &str, user: &str) {
    refused(
        &format!("nb-{name}"),
        &format!("int h(int); int h(long);\n{lib}\n"),
        &format!("int ua() {{ return {user}; }}\n"),
        Some("h"),
    );
}
#[test]
fn zz_r308_nb_body() { neighbour("body", "int k() { int x = foo(1, 2); return x + h(1); }", "lib::k()"); }
#[test]
fn zz_r308_nb_between() { neighbour("between", "int k() { return foo(1, 2) + h(1) + foo(3, 4); }", "lib::k()"); }
#[test]
fn zz_r308_nb_member() {
    neighbour("member", "struct C { int k() { return foo(1, 2); } int n() { return h(1); } };", "lib::C().k() + lib::C().n()");
}
#[test]
fn zz_r308_nb_default() { neighbour("default", "int k(int x = foo(1, 2)) { return h(1) + x; }", "lib::k()"); }
#[test]
fn zz_r308_nb_init() { neighbour("init", "struct C { int x = foo(1, 2); int y = h(1); };", "lib::C().x"); }
#[test]
fn zz_r308_nb_lambda() { neighbour("lambda", "int k() { return [] { return foo(1, 2) + h(1); }(); }", "lib::k()"); }

/// Attack 3: the place moved off the declared node, on a plain function.
/// (a) narrowed to the first written argument (a node, own edit only);
/// (b) widened by one node to the enclosing call h(...) whose callee
/// changes h(int) -> h(long) only because the hole's type changed (no
/// applied span on h). Outcomes printed; (a) must refuse.
#[test]
fn zz_r308_attack3_place_moved() {
    let lib = "int foo(int, int); long bar(int, int); int h(int); int h(long);\nint k() { return h(foo(1, 2)); }\n";
    let t = site_tree("zz308-a3", "c++17", lib, "int ua() { return lib::k(); }\n");
    let pre = t.read("src/lib.h");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    show("a3 exact place", &t, &s.check);
    assert!(s.check.has_line("state not_verified"), "{}", s.check.stdout);
    let call = pre.find("h(foo(1, 2))").unwrap() as u64;
    let arg = pre.find("foo(1, 2)").unwrap() as u64 + 4;
    let narrowed = check_with_places(&t, &s, |p| {
        p.lo = arg;
        p.hi = arg + 1;
    });
    show("a3 narrowed to the first argument", &t, &narrowed);
    let widened = check_with_places(&t, &s, |p| {
        p.lo = call;
        p.hi = call + "h(foo(1, 2))".len() as u64;
    });
    show("a3 widened to the enclosing call", &t, &widened);
    eprintln!("A3 RESULT narrowed={:?} widened={:?}",
        narrowed.stdout.lines().find(|l| l.starts_with("state ")),
        widened.stdout.lines().find(|l| l.starts_with("state ")));
    assert!(narrowed.has_line("state not_verified"), "{}", narrowed.stdout);
}

/// Attack 4: exits and tier lines of check and apply, accepted and refused.
#[test]
fn zz_r308_attack4_exits_and_tier() {
    let t = site_tree("zz308-a4", "c++17", "inline int k(int a, int b) { return foo(a, b); }\n", "int ua() { return lib::k(1, 2); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    show("a4 accepted", &t, &s.check);
    assert_eq!(s.check.code(), Some(0));
    assert!(s.check.has_line("state verified_by_outcome"));
    assert!(s.check.has_line("tier by_outcome: strict 0, by_outcome 1, not_accepted 0"), "{}", s.check.stdout);
    let b = by_outcome(&t);
    eprintln!("A4 section49 {b:?}");
    assert!(b.waived.iter().any(|w| w.cause == "declared_site" && w.kind.ends_with("/src/lib.h:5:37")), "{b:?}");
    let apply = s.apply.as_ref().expect("applied");
    show("a4 apply", &t, apply);
    assert_eq!(apply.code(), Some(0));
    let t2 = site_tree("zz308-a4r", "c++17", "int h(int); int h(long);\ninline int k(int a, int b) { return foo(a, b) + h(1); }\n", "int ua() { return lib::k(1, 2); }\n");
    let s2 = site_run(&t2, &change_h(&t2));
    show("a4 refused", &t2, &s2.check);
    assert_eq!(s2.check.code(), Some(1));
    eprintln!("A4 refused apply: {:?}", s2.apply.as_ref().map(|a| (a.code(), a.stdout.clone())));
}

/// Edge rule: the hole's own type is the only difference outside it
/// (int -> long under sizeof, value 4 -> 8). Kills the hand mutant that
/// drops type and value category from the expression hole marker.
#[test]
fn zz_r308_sizeof_reads_the_hole_type() {
    refused(
        "sizeof",
        "int foo(int a, int b);\nlong bar(int a, int b);\ninline unsigned long k() { return sizeof(foo(1, 2)); }\n",
        "unsigned long ua() { return lib::k(); }\n",
        None,
    );
}

/// Edge rule, evaluated: the hole's result discarded through a cast to
/// void; only the hole's type changes.
#[test]
fn zz_r308_void_cast_of_the_hole() {
    refused(
        "voidcast",
        "int foo(int a, int b);\nlong bar(int a, int b);\ninline int k() { (void)foo(1, 2); return 0; }\n",
        "int ua() { return lib::k(); }\n",
        None,
    );
}

/// Brief twin (h): a declared site in a member initialiser with the
/// undeclared edit in the SAME initialiser.
#[test]
fn zz_r308_nb_init_same_initialiser() {
    neighbour("init-same", "struct C { int x = foo(1, 2) + h(1); };", "lib::C().x");
}

// ---------------------------------------------------------------------
// Round 2 probes.

/// Bug class 'an exemption wider than what was declared', round 2: the
/// place widened past the smallest written node holding its atomic write,
/// to a parenthesis, to the enclosing call, and (with two sites) to the
/// addition that also holds the other entry's write. Each must refuse.
#[test]
fn zz_r308r2_widened_places_refuse() {
    let lib = "int foo(int, int); long bar(int, int); int h(int); int h(long);\nint k() { return h((foo(1, 2))); }\n";
    let t = site_tree("zz308r2-wide", "c++17", lib, "int ua() { return lib::k(); }\n");
    let pre = t.read("src/lib.h");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    show("wide exact", &t, &s.check);
    assert!(s.check.has_line("state not_verified"), "{}", s.check.stdout);
    let mut results = Vec::new();
    for w in ["(foo(1, 2))", "h((foo(1, 2)))"] {
        let lo = pre.find(w).unwrap() as u64;
        let out = check_with_places(&t, &s, |p| {
            p.lo = lo;
            p.hi = lo + w.len() as u64;
        });
        show(w, &t, &out);
        results.push((w, out.has_line("state not_verified"), out.code()));
    }
    eprintln!("R2 WIDE {results:?}");
    assert!(results.iter().all(|r| r.1), "{results:?}");
}

#[test]
fn zz_r308r2_two_sites_one_place_covers_both() {
    let lib = "int foo(int, int); int bar(int, int);\nint k() { return foo(1, 2) + foo(3, 4); }\n";
    let t = site_tree("zz308r2-two", "c++17", lib, "int ua() { return lib::k(); }\n");
    let pre = t.read("src/lib.h");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    show("two exact", &t, &s.check);
    assert!(s.check.has_line("state verified_by_outcome"), "{}", s.check.stdout);
    t.write("src/lib.h", &pre);
    let w = "foo(1, 2) + foo(3, 4)";
    let lo = pre.find(w).unwrap() as u64;
    let first = pre.find("foo(1, 2)").unwrap() as u64;
    let out = check_with_places(&t, &s, |p| {
        if p.lo == first {
            p.hi = lo + w.len() as u64;
        }
    });
    show("first widened over both", &t, &out);
    assert!(out.has_line("state not_verified"), "{}", out.stdout);
}

/// Attack 2 for the F2 ruling: a standalone whole-entity declaration
/// cannot be laid over a transform's round through `slip verify` (exit 3,
/// refused before any comparison); its by-outcome tier on a plain round is
/// pinned by the PR's s2_2_exemption_through_the_whole_path.
#[test]
fn zz_r308r2_standalone_cannot_cover_a_transform_round() {
    use slip_model::declared::Declared;
    let t = site_tree(
        "zz308r2-standalone",
        "c++17",
        "int h(int);\nint h(long);\ninline int k(int a, int b) { return foo(a, b) + h(1); }\n",
        "int ua() { return lib::k(1, 2); }\n",
    );
    let s = site_run(&t, &change_h(&t));
    let overlay = s.check.id("overlay");
    let key = s.set.changed[0].key;
    let whole = Declared::new(vec![], vec![key], vec![], vec![]).unwrap();
    std::fs::write(t.path("whole.decl"), whole.to_bytes()).unwrap();
    let plan = t.plan();
    let out = t.slip(
        &["verify", "--plan", &plan, "--round", "1", "--declared", "whole.decl", "--overlay",
          &overlay, "--store", "store"],
        &[],
    );
    show("verify --declared whole.decl", &t, &out);
    eprintln!("R2 STANDALONE code {:?}", out.code());
    assert_eq!(out.code(), Some(3), "{}", out.stdout);
    assert!(out.stderr.contains("does not replace its shards"), "{}", out.stderr);
}
