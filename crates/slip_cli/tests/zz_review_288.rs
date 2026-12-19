//! Review probes (round 1): the `consequence` label against a second,
//! undeclared change in the same template body as the declared site.

#![cfg(target_os = "linux")]
#![allow(dead_code)]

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
#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
/// The counter `name` of each verify shard of round 1 (one per observer).
fn verify_counters(t: &Tree, name: &str) -> Vec<u64> {
    let plans: Vec<_> =
        std::fs::read_dir(t.path("store/shards")).unwrap().flatten().map(|e| e.path()).collect();
    assert_eq!(plans.len(), 1, "{plans:?}");
    let mut values = Vec::new();
    for e in std::fs::read_dir(plans[0].join("verify.1")).unwrap().flatten() {
        let shard = slip_model::Shard::from_bytes(&std::fs::read(e.path()).unwrap()).unwrap();
        values.push(shard.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value));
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
    1 with expected consequences of declared changes only (build and tests judge)\n  \
    0 with other differences\n";

/// WP-288 (`spec/verify.md` §7.4 `consequence`, design
/// `verify-general-acceptance` §5.3): the instantiation of a template whose
/// own unit is declared changed changes with it. The finding stays (no
/// exemption reaches a derived key), labelled an expected consequence: a

/// `each`'s body holds the declared site (`foo(1, 2)` swapped by
/// `swap_arguments`, an in-force exemption of `each`) and, beside it, an
/// undeclared change (`lt(3, 4)` becomes `lt(5, 4)`, a plain `replace`
/// that declares nothing). The derived `each<int>` differs through both.
/// The coordinator's attack: the second, unrelated change in the same body
/// must stay unlabelled.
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

#[test]
fn zz_review_288_same_body_undeclared_change_is_not_a_consequence() {
    let t = same_body_tree("zz288-same-body");
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(&t.path("undeclared.cpp"), &[], "16", &dir);
    eprintln!("set state {:?}\n--- check stdout\n{}\n--- check stderr\n{}", s.set.state, s.check.stdout, s.check.stderr);
    eprintln!("derived_changed {:?}", verify_counters(&t, "verify.findings.derived_changed"));
    eprintln!("consequence {:?}", verify_counters(&t, "verify.findings.consequence"));
    eprintln!("consequence_only {:?}", verify_counters(&t, "verify.outcome.consequence_only"));
    eprintln!("changed {:?}", verify_counters(&t, "verify.findings.changed"));
    assert_eq!(s.set.state, SetState::Accepted, "{s:?}");
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert!(s.check.has_line("finding derived_changed lib::each<int>(int)::<definition>"), "{s:?}");
    // The coordinator's attack: the undeclared change in the same body
    // keeps the derived finding unlabelled, so the observer is not
    // "consequences only".
    assert!(
        !s.check.stdout.contains("  1 with expected consequences of declared changes only"),
        "{}",
        s.check.stdout
    );
    assert_eq!(verify_counters(&t, "verify.outcome.consequence_only"), [0]);
}

/// Control: the same tree without the undeclared change is labelled and
/// consequence-only (what the label is for).
#[test]
fn zz_review_288_same_body_control_declared_only() {
    let t = same_body_tree("zz288-same-body-control");
    let dir = t.path("times");
    std::fs::create_dir_all(&dir).unwrap();
    let s = t.run(&example("swap_arguments.cpp"), &[], "16", &dir);
    eprintln!("--- check stdout\n{}", s.check.stdout);
    assert!(s.check.has_line("state not_verified"), "{s:?}");
    assert_eq!(verify_counters(&t, "verify.findings.consequence"), [1]);
    assert_eq!(verify_counters(&t, "verify.outcome.consequence_only"), [1]);
}
