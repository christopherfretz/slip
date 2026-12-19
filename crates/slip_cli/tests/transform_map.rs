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
    assert!(s.check.has_line("state verified"), "{s:?}");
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

/// WP-092 rule 7: the shards' digests do not depend on the transform, and
/// a second run of the same request gives the same edit set.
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
