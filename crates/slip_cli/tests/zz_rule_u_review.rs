//! Review probes for Rule U (zz: not permanent). Rule U through the executable (`spec/verify.md` §5.5, `spec/edits.md`
//! §8.2): in a run with rules, an observer whose image is identical (it
//! read no overlay file, by path or by identity) and in which no rule
//! matched a key gets its verify job all the same, and is `unchanged`. Its
//! job's `rule_use` is still folded, so an observer that still declares the
//! old name is stale; and an observer in which a rule matched a key (an
//! owned entity that already had the new name) keeps its comparison's
//! verdict.
//!
//! Every tree is under the work root (`common::work_root()`); paths are
//! spelled as the directory entries are.

#![cfg(target_os = "linux")]
#![allow(unused_imports, dead_code)]

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use slip_model::edits::Piece;
use slip_model::editset::{EditSet, SetState};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");
const BOUND: Duration = Duration::from_mins(3);

struct Tree {
    root: case_scratch::Scratch,
}

impl Tree {
    fn new(name: &str) -> Tree {
        let scratch =
            case_scratch::Scratch::from_root(common::work_root, &format!("zz-rule-u-{name}")).unwrap();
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

    /// `cdb.json` compiling each of `units` (relative paths) as C++17.
    fn db(&self, units: &[&str]) {
        let dir = self.root.to_str().unwrap();
        let items: Vec<String> = units
            .iter()
            .map(|u| {
                format!(
                    "{{\"directory\": \"{dir}\", \"file\": \"{u}\", \"command\": \"clang++ \
                     -std=c++17 -c {u}\"}}"
                )
            })
            .collect();
        self.write("cdb.json", &format!("[\n{}\n]\n", items.join(",\n")));
    }

    fn slip(&self, args: &[&str]) -> Out {
        let mut cmd = proc::program(SLIP);
        cmd.args(args).current_dir(&*self.root);
        run_bounded(cmd)
    }

    fn plan(&self) -> String {
        let out = self.slip(&["plan", "--db", "cdb.json", "--store", "store"]);
        assert_eq!(out.code(), Some(0), "{out:?}");
        out.value("plan").unwrap().to_owned()
    }

    /// `slip rename` of `f` to `renamed` over the plan, nothing written.
    fn rename(&self, plan: &str) -> Out {
        self.slip(&[
            "rename", "--plan", plan, "--from", "f", "--to", "renamed", "--owned", "src",
            "--store", "store", "-j", "2",
        ])
    }

    fn edit_set(&self, id: &str) -> EditSet {
        let p = self.path("store").join("edits").join(format!("{id}.edts"));
        EditSet::from_bytes(&std::fs::read(p).unwrap()).unwrap()
    }

    fn file_of(&self, set: &EditSet, rel: &str) -> Option<u64> {
        set.file_index(self.path(rel).to_str().unwrap().as_bytes())
    }

    /// `set` written to `name`; `slip check` of round 1 with it, the
    /// declared changes derived from it.
    fn check(&self, plan: &str, set: &EditSet, name: &str) -> Out {
        set.validate().unwrap();
        std::fs::write(self.path(name), set.to_bytes()).unwrap();
        self.slip(&["check", "--plan", plan, "--round", "1", "--edits", name, "--store", "store"])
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

    fn line(&self, prefix: &str) -> Option<&str> {
        self.stdout.lines().find(|l| l.starts_with(prefix))
    }

    fn has_line(&self, line: &str) -> bool {
        self.stdout.lines().any(|l| l == line)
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

/// Five observers: `a.cpp` defines `f`, `b.cpp` calls it, both through
/// `h.h`; `c.cpp`, `d.cpp` and `e.cpp` are given, and include `h.h` only if
/// their text does.
fn five(name: &str, header: &str, c: &str, d: &str, e: &str) -> Tree {
    let t = Tree::new(name);
    t.write("src/h.h", header);
    t.write("src/a.cpp", "#include \"h.h\"\nint f(int x) { return x + 1; }\n");
    t.write("src/b.cpp", "#include \"h.h\"\nint g() { return f(2); }\n");
    t.write("src/c.cpp", c);
    t.write("src/d.cpp", d);
    t.write("src/e.cpp", e);
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp", "src/d.cpp", "src/e.cpp"]);
    t
}

const HEADER: &str = "#pragma once\nint f(int);\n";
const UNRELATED_C: &str = "int c() { return 3; }\n";
const UNRELATED_D: &str = "int d() { return 4; }\n";
const UNRELATED_E: &str = "int e() { return 5; }\n";

fn show(tag: &str, out: &Out) {
    eprintln!("==== {tag}\n{}\n---- stderr\n{}", out.stdout, out.stderr);
}

/// The edit set of `rename` applied by `check` after `rel` changed on disk
/// (a file no edit touches): the observer's job cannot compare.
fn drifted(name: &str, rel: &str, text: &str) -> Out {
    let t = five(name, HEADER, UNRELATED_C, UNRELATED_D, UNRELATED_E);
    let plan = t.plan();
    let out = t.rename(&plan);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let set = t.edit_set(&out.id("edits"));
    t.write(rel, text);
    t.check(&plan, &set, "same.edts")
}

// M-U4 end to end: `c.cpp` is identical by identity (no overlay file read)
// but changed on disk after the map phase; its job does not compare. It
// must not be `unchanged`, and the run must not be verified.
#[test]
fn zz_m_u4_an_identical_observer_whose_job_did_not_compare_keeps_its_state() {
    let out = drifted("drift", "src/c.cpp", "int c() { return 7; }\n");
    show("drift", &out);
    assert!(out.line("verify: ").is_some_and(|l| l.contains(", unchanged 2, ")), "{out:?}");
    assert!(out.has_line("identical: unchanged 2, rule matched 0, walks differ 0"), "{out:?}");
    assert!(!out.has_line("state verified"), "{out:?}");
}

/// The third twin with `renamed` somewhere else than `c.cpp` itself.
fn collision(name: &str, h: &str, files: &[(&str, &str)], owned: &str) -> Out {
    let t = Tree::new(name);
    t.write("src/h.h", h);
    t.write("src/a.cpp", "#include \"h.h\"\nint a() { return f(1); }\n");
    t.write("src/b.cpp", "#include \"h.h\"\nint g() { return f(2); }\n");
    for (rel, text) in files {
        t.write(rel, text);
    }
    t.write("src/d.cpp", UNRELATED_D);
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp", "src/d.cpp"]);
    let plan = t.plan();
    t.slip(&[
        "rename", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned", owned,
        "--store", "store", "-j", "2",
    ])
}

const INLINE_F: &str = "#pragma once\ninline int f(int x) { return x + 1; }\n";

fn refused(tag: &str, out: &Out) {
    show(tag, out);
    assert!(!out.has_line("state verified"), "{tag}: {out:?}");
    assert_ne!(out.code(), Some(0), "{tag}: {out:?}");
}

// The colliding inline `renamed` in a read-only header (outside --owned)
// that `c.cpp` includes: after the rename two different inline
// definitions of `renamed(int)`.
#[test]
fn zz_collision_in_a_read_only_header() {
    let out = collision(
        "ro",
        INLINE_F,
        &[
            ("dep/r.h", "#pragma once\ninline int renamed(int x) { return x * 2; }\n"),
            ("src/c.cpp", "#include \"../dep/r.h\"\nint c() { return renamed(1); }\n"),
        ],
        "src",
    );
    refused("read-only header", &out);
}

// The colliding inline `renamed` in an owned header no edit touches.
#[test]
fn zz_collision_in_an_owned_unedited_header() {
    let out = collision(
        "owned-h",
        INLINE_F,
        &[
            ("src/r.h", "#pragma once\ninline int renamed(int x) { return x * 2; }\n"),
            ("src/c.cpp", "#include \"r.h\"\nint c() { return renamed(1); }\n"),
        ],
        "src",
    );
    refused("owned unedited header", &out);
}

// Function templates.
#[test]
fn zz_collision_of_function_templates() {
    let out = collision(
        "tmpl",
        "#pragma once\ntemplate <class T> T f(T x) { return x + 1; }\n",
        &[(
            "src/c.cpp",
            "template <class T> T renamed(T x) { return x * 2; }\nint c() { return renamed(1); }\n",
        )],
        "src",
    );
    refused("templates", &out);
}

// Inline variables.
#[test]
fn zz_collision_of_inline_variables() {
    let t = Tree::new("var");
    t.write("src/h.h", "#pragma once\ninline int f = 1;\n");
    t.write("src/a.cpp", "#include \"h.h\"\nint a() { return f; }\n");
    t.write("src/b.cpp", "#include \"h.h\"\nint g() { return f + 1; }\n");
    t.write("src/c.cpp", "inline int renamed = 2;\nint c() { return renamed; }\n");
    t.write("src/d.cpp", UNRELATED_D);
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp", "src/d.cpp"]);
    let plan = t.plan();
    let out = t.rename(&plan);
    refused("inline variables", &out);
}

// In a namespace.
#[test]
fn zz_collision_in_a_namespace() {
    let t = Tree::new("ns");
    t.write("src/h.h", "#pragma once\nnamespace n {\ninline int f(int x) { return x + 1; }\n}\n");
    t.write("src/a.cpp", "#include \"h.h\"\nint a() { return n::f(1); }\n");
    t.write("src/b.cpp", "#include \"h.h\"\nint g() { return n::f(2); }\n");
    t.write(
        "src/c.cpp",
        "namespace n {\ninline int renamed(int x) { return x * 2; }\n}\nint c() { return n::renamed(1); }\n",
    );
    t.write("src/d.cpp", UNRELATED_D);
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp", "src/d.cpp"]);
    let plan = t.plan();
    let out = t.slip(&[
        "rename", "--plan", &plan, "--from", "n::f", "--to", "renamed", "--owned", "src",
        "--store", "store", "-j", "2",
    ]);
    refused("namespace", &out);
}

// C language linkage: two definitions of the symbol `renamed`.
#[test]
fn zz_collision_with_c_linkage() {
    let t = Tree::new("c-link");
    t.write("src/h.h", "#pragma once\nextern \"C\" int f(int);\n");
    t.write("src/a.cpp", "#include \"h.h\"\nextern \"C\" int f(int x) { return x + 1; }\n");
    t.write("src/b.cpp", "#include \"h.h\"\nint g() { return f(2); }\n");
    t.write("src/c.cpp", "extern \"C\" int renamed(int x) { return x * 2; }\n");
    t.write("src/d.cpp", UNRELATED_D);
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp", "src/d.cpp"]);
    let plan = t.plan();
    let out = t.rename(&plan);
    refused("C linkage", &out);
}

// The overlay's header read through a symbolic link to its directory, and
// through a `..` path: neither observer is `unchanged`.
#[test]
fn zz_header_through_a_directory_link_and_a_dotdot_path() {
    let d = "#include \"link/h.h\"\nint d() { return f(4); }\n";
    let e = "#include \"sub/../h.h\"\nint e() { return f(5); }\n";
    let t = five("dir-link", HEADER, UNRELATED_C, d, e);
    std::fs::create_dir_all(t.path("src/sub")).unwrap();
    std::os::unix::fs::symlink(t.path("src"), t.path("src/link")).unwrap();
    let plan = t.plan();
    let out = t.rename(&plan);
    show("dir link", &out);
    assert!(out.line("verify: ").is_some_and(|l| l.contains(", unchanged 1, ")), "{out:?}");
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
