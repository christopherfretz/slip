//! Review probes (zz): a script transform through the pipeline; helpers copied from transform_map.rs.
//! map --transform` runs a constexpr C++ transform of
//! `resource/examples/` once per observer, and its claims go through the
//! reduce, check and apply of the native rename (`spec/edits.md` §10.1).
//!
//! Every subject has two translation units and a header both include, so
//! that each claim in the header is made by two observers: where they
//! agree the edit is shared; where they disagree the site is refused
//! (§5.3, §5.5).

#![cfg(target_os = "linux")]
#![allow(dead_code, unused_imports)]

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

const RENAME_ARGS: [&str; 2] = ["-DRENAME_FROM=\"lib::widget::old_name\"", "-DRENAME_TO=\"new_name\""];

impl Tree {
    fn map_reduce_check(&self, transform: &Path, args: &[&str], extra: &[&str]) -> (Out, Out, Out) {
        let plan = self.plan();
        let tr = transform.to_str().unwrap();
        let mut map = vec!["map", "--plan", &plan, "--transform", tr, "--owned", "src", "--store", "store"];
        map.extend_from_slice(extra);
        for a in args {
            map.extend(["--transform-arg", a]);
        }
        let map = self.slip(&map, &[]);
        let round = map.value("round").unwrap().to_owned();
        let reduce = self.slip(&["reduce", "--plan", &plan, "--round", &round, "--store", "store"], &[]);
        let edits = reduce.id("edits");
        let check = self.slip(
            &["check", "--plan", &plan, "--round", &round, "--edits", &edits, "--store", "store"],
            &[],
        );
        (map, reduce, check)
    }

    /// `apply --write` with no permission flags.
    fn write_result(&self, check: &Out) -> Out {
        self.slip(&["apply", "--result", &check.id("result"), "--write", "--store", "store"], &[])
    }
}

/// WA hunt: rename_member.cpp given a virtual member whose overrider in a
/// derived class has no `override`. The rename leaves the overrider behind
/// (dispatch changes). Verify must not accept, and nothing is written.
#[test]
fn zz_review_278_virtual_overrider_is_not_verified() {
    let t = Tree::new("zz-virt");
    t.write(
        "src/lib.h",
        "#pragma once\nnamespace lib {\nstruct widget {\n  virtual ~widget() = default;\n  \
         virtual int old_name(int x) const { return x; }\n};\nstruct derived : widget {\n  \
         int old_name(int x) const { return 2 * x; }\n};\n}\n",
    );
    t.write("src/a.cpp", "#include \"lib.h\"\nint ua(const lib::widget& w) { return w.old_name(1); }\n");
    t.write(
        "src/b.cpp",
        "#include \"lib.h\"\nint ub() { lib::derived d; const lib::widget& w = d; return w.old_name(3); }\n",
    );
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", "")]);
    let before = t.snapshot();
    let (_map, _reduce, check) = t.map_reduce_check(&example("rename_member.cpp"), &RENAME_ARGS, &[]);
    assert!(check.has_line("state not_verified"), "{check:?}");
    assert!(check.has_line("finding changed lib::derived::old_name"), "{check:?}");
    let w = t.write_result(&check);
    assert_ne!(w.code(), Some(0), "{w:?}");
    assert_eq!(t.snapshot(), before, "nothing written");
}

/// WA hunt: a derived class already declares the new name; a call through
/// the derived class would be captured by it. Verify must refuse (the
/// spelled identifier denotes another entity).
#[test]
fn zz_review_278_derived_new_name_capture_is_not_verified() {
    let t = Tree::new("zz-hijack");
    t.write(
        "src/lib.h",
        "#pragma once\nnamespace lib {\nstruct widget {\n  int old_name(int x) const { return x; }\n};\n\
         struct gadget : widget {\n  int new_name(int x) const { return 100 * x; }\n};\n}\n",
    );
    t.write("src/a.cpp", "#include \"lib.h\"\nint ua(const lib::gadget& g) { return g.old_name(1); }\n");
    t.write("src/b.cpp", "#include \"lib.h\"\nint ub(const lib::widget& w) { return w.old_name(2); }\n");
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", "")]);
    let before = t.snapshot();
    let (_map, _reduce, check) = t.map_reduce_check(&example("rename_member.cpp"), &RENAME_ARGS, &[]);
    assert!(check.has_line("state not_verified"), "{check:?}");
    assert!(check.has_line("spelling denotes_other"), "{check:?}");
    assert_ne!(t.write_result(&check).code(), Some(0));
    assert_eq!(t.snapshot(), before, "nothing written");
}

/// Attack 3 (spec/edits.md 4.6): the run fails in one observer (b.cpp,
/// -DPOISON) while the other claims edits in the shared header. The failed
/// observer publishes no claim; the result is verified_with_residue and
/// `apply --write` without --allow-errors writes nothing.
#[test]
fn zz_review_278_failed_run_in_one_observer_writes_nothing() {
    let t = Tree::new("zz-failone");
    t.write(
        "fails_swap.cpp",
        "#include <slip/meta.h>\n#define transform swap_inner\n#include <../examples/swap_arguments.cpp>\n\
         #undef transform\nconsteval int divide(int a, int b) { return a / b; }\n\
         consteval void transform() {\n  if (!slip::lookup(\"lib::poison\").empty()) (void)divide(1, 0);\n  \
         swap_inner();\n}\n",
    );
    t.write(
        "src/lib.h",
        "#pragma once\nnamespace lib {\nint foo(int a, int b);\nint bar(int a, int b);\n#ifdef POISON\n\
         int poison();\n#endif\ninline int twice(int x) { return foo(x, 2 * x); }\n}\n",
    );
    t.write("src/a.cpp", "#include \"lib.h\"\nint ua() { return lib::foo(1, 2); }\n");
    t.write("src/b.cpp", "#include \"lib.h\"\nint ub() { return lib::twice(3) + lib::foo(4, 5); }\n");
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", "-DPOISON")]);
    let before = t.snapshot();
    let (map, reduce, check) = t.map_reduce_check(&t.path("fails_swap.cpp"), &[], &[]);
    assert!(map.has_line("map: selected 2, ok 2, not ok 0, failed runs 1"), "{map:?}");
    assert!(reduce.has_line("failed run not_constant: division by zero (1 observer(s)"), "{reduce:?}");
    assert!(check.has_line("state verified_with_residue"), "{check:?}");
    let w = t.write_result(&check);
    assert_eq!(w.code(), Some(1), "{w:?}");
    assert!(w.stderr.contains("nothing was written"), "{w:?}");
    assert_eq!(t.snapshot(), before, "nothing written");
}

/// Attack 5: the evaluator's memory budget holds in a worker: a transform
/// that allocates without end fails with memory_budget, in bounded time.
#[test]
fn zz_review_278_memory_budget_in_a_worker() {
    let t = Tree::new("zz-mem");
    t.write(
        "mem.cpp",
        "#include <slip/meta.h>\nconsteval void transform() {\n  std::vector<std::vector<int>> keep;\n  \
         for (;;) keep.push_back(std::vector<int>(1 << 16, 1));\n}\n",
    );
    t.write("src/a.cpp", "int ua() { return 1; }\n");
    t.db(&[("src/a.cpp", "")]);
    let (map, reduce, _check) = t.map_reduce_check(&t.path("mem.cpp"), &[], &[]);
    assert!(map.has_line("map: selected 1, ok 1, not ok 0, failed runs 1"), "{map:?}");
    assert!(reduce.has_line("failed run memory_budget:"), "{reduce:?}");
}

/// Attack 2: the same request at two worker counts (`-j 1`, one job per
/// worker; `-j 3`, 16 jobs per worker) gives the same edits, groups,
/// refusals and counters.
#[test]
fn zz_review_278_two_worker_counts_same_set() {
    let t = Tree::new("zz-det");
    t.write("src/lib.h", SWAP_HEADER);
    t.write("src/a.cpp", "#include \"lib.h\"\nint ua() { return lib::foo(1, 2); }\n");
    t.write("src/b.cpp", "#include \"lib.h\"\nint ub() { return lib::twice(3); }\n");
    t.write("src/c.cpp", "#include \"lib.h\"\n#define ID(x) (x)\nint uc() { return ID(lib::foo(5, 6)); }\n");
    t.write(
        "src/d.cpp",
        "#include \"lib.h\"\n#include <vector>\n#include <string>\ntemplate <class T> struct box { T v; int g() const { return lib::foo(1, 2); } };\n\
         int ud(int x) { std::vector<std::string> s{\"a\"}; box<long> b{1}; return lib::foo(x, lib::foo(x, 1)) + b.g() + int(s.size()); }\n",
    );
    t.db(&[("src/a.cpp", ""), ("src/b.cpp", ""), ("src/c.cpp", ""), ("src/d.cpp", "")]);
    let swap = example("swap_arguments.cpp");
    let (m1, r1, _) = t.map_reduce_check(&swap, &[], &["-j", "1", "--worker-jobs", "1"]);
    // One worker, one transform thread: the four units parsed one after
    // another on the thread that holds the transform's Kiln session.
    let (m2, r2, _) = t.map_reduce_check(&swap, &[], &["-j", "1", "--worker-jobs", "16"]);
    // Per observer: digests, names and edits of round 1 (a fresh process
    // per unit) and round 2 (one thread for all) are equal.
    let shards = |round: u64| {
        let mut m = BTreeMap::new();
        for plan in std::fs::read_dir(t.path("store/shards")).unwrap().flatten() {
            let dir = plan.path().join(format!("map.{round}"));
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let s = slip_model::Shard::from_bytes(&std::fs::read(e.path()).unwrap()).unwrap();
                m.insert(e.file_name().to_str().unwrap().to_owned(), (s.digests, s.names, s.edits));
            }
        }
        m
    };
    let (s1, s2) = (shards(1), shards(2));
    assert_eq!(s1.len(), 4);
    for (k, v) in &s1 {
        assert!(v.0 == s2[k].0, "digests differ for {k}");
        assert!(v.1 == s2[k].1, "names differ for {k}");
        assert!(v.2 == s2[k].2, "edits differ for {k}");
    }
    assert_eq!(m1.code(), m2.code());
    let a = t.edit_set(&r1.id("edits"));
    let b = t.edit_set(&r2.id("edits"));
    assert!(!a.edits.is_empty());
    assert_eq!(a.edits, b.edits);
    assert_eq!(a.groups, b.groups);
    assert_eq!(a.refusals, b.refusals);
    assert_eq!(a.counters, b.counters);
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
