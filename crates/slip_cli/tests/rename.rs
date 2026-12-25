//! `slip map`, `check` and `rename` through the executable
//! (`spec/edits.md` §8, §10; `spec/exec.md` §8.11, §8.13), over small
//! trees written by the tests. Work package WP-076, "Tests".
//!
//! Every tree is under the work root (`common::work_root()`); paths are spelled
//! as the directory entries are.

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

use slip_exec::store::{Access, Store};
use slip_model::declared::Declared;
use slip_model::edits::Piece;
use slip_model::editset::{EditSet, SetState};
use slip_model::formats::content_id;
use slip_model::result::{State, TokenSummary, Tokens, TransformResult};
use slip_model::transform_run::StepName::{Apply, Conclude, Map, Reduce, Scan, Verify, Write};
use slip_model::transform_run::{StepName, TransformRun};
use slip_model::{Digest, Phase, Plan, Shard};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");
const BOUND: Duration = Duration::from_mins(3);

struct Tree {
    root: case_scratch::Scratch,
}

impl Tree {
    fn new(name: &str) -> Tree {
        Self::new_in(
            case_scratch::Scratch::from_root(common::work_root, &format!("wp076-{name}")).unwrap(),
        )
    }

    fn new_folding(name: &str) -> Self {
        Self::new_in(
            case_scratch::Scratch::from_root(common::folding_root, &format!("wp076-{name}"))
                .unwrap(),
        )
    }

    fn new_in(scratch: case_scratch::Scratch) -> Tree {
        let root = scratch.canonicalized().unwrap();
        Tree { root }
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

    /// The three-file example: `f` declared in a header, defined in one
    /// source file, called in another (the README's).
    fn three_files(name: &str) -> Tree {
        let t = Tree::new(name);
        t.write("src/h.h", "#pragma once\nint f(int);\n");
        t.write("src/a.cpp", "#include \"h.h\"\nint f(int x) { return x + 1; }\n");
        t.write("src/b.cpp", "#include \"h.h\"\nint g() { return f(2); }\n");
        t.db(&["src/a.cpp", "src/b.cpp"]);
        t
    }

    /// Every file under `src/`, by relative path.
    fn snapshot(&self) -> BTreeMap<String, String> {
        let mut m = BTreeMap::new();
        let mut dirs = vec![self.path("src")];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if e.file_type().unwrap().is_dir() {
                    dirs.push(p);
                } else if e.file_type().unwrap().is_file() {
                    let rel = p.strip_prefix(&self.root).unwrap().to_str().unwrap().to_owned();
                    m.insert(rel, std::fs::read_to_string(&p).unwrap_or_default());
                }
            }
        }
        m
    }

    /// The entries of the tree's root but the store.
    fn top(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&self.root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with("store"))
            .collect();
        v.sort();
        v
    }

    fn slip(&self, args: &[&str]) -> Out {
        let mut cmd = proc::program(SLIP);
        cmd.args(args).current_dir(&self.root);
        run_bounded(cmd)
    }

    /// A plan of `cdb.json` in `store`; its id.
    fn plan(&self, store: &str) -> String {
        self.plan_with(store, &[])
    }

    /// [`Tree::plan`] with more options.
    fn plan_with(&self, store: &str, options: &[&str]) -> String {
        let args = ["plan", "--db", "cdb.json", "--store", store];
        let out = self.slip(&[&args[..], options].concat());
        assert_eq!(out.code(), Some(0), "{out:?}");
        out.value("plan").unwrap().to_owned()
    }

    fn store(&self, name: &str) -> Store {
        Store::open(&self.path(name), Access::Shared).unwrap()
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

    /// The id of the line `<key> <id>` or `<key> <id>: …`.
    fn id(&self, key: &str) -> String {
        let v = self.value(key).unwrap_or_else(|| panic!("no `{key}` line: {self:?}"));
        v.split(':').next().unwrap().to_owned()
    }

    fn has_line(&self, prefix: &str) -> bool {
        self.stdout.lines().any(|l| l.starts_with(prefix))
    }

    /// Standard output with every 64-digit id as `<id>`.
    fn forms(&self) -> Vec<String> {
        self.stdout.lines().map(ids_masked).collect()
    }
}

fn ids_masked(line: &str) -> String {
    let b = line.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        let hex = b[i..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
        if hex == 64 {
            out.push_str("<id>");
            i += 64;
        } else {
            out.push(b[i] as char);
            i += 1;
        }
    }
    out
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

fn rename(t: &Tree, plan: &str, extra: &[&str]) -> Out {
    let mut args = vec![
        "rename", "--plan", plan, "--from", "f", "--to", "renamed", "--owned", "src", "--store",
        "store", "-j", "2",
    ];
    args.extend_from_slice(extra);
    t.slip(&args)
}

const POST_A: &str = "#include \"h.h\"\nint renamed(int x) { return x + 1; }\n";
const POST_B: &str = "#include \"h.h\"\nint g() { return renamed(2); }\n";
const POST_H: &str = "#pragma once\nint renamed(int);\n";

fn summary(written: &str) -> Vec<String> {
    let mut v: Vec<String> = [
        "transform <id>",
        "round 1",
        "map: selected 2, ok 2, not ok 0, failed runs 0",
        "edits <id>",
        "state accepted",
        "edit 3 in 3 file(s); shared 1; most observers 2; nested 0",
        "kept 0; unresolved 0",
        "declared <id>: rules 1, exempt 0",
        "overlay <id>: files 3, spellings 1",
        "verify: verified 2, unchanged 0, mismatch 0, not_parsed 0, unverifiable 0, \
         never_parsed 0, failed 0",
        "tier strict: strict 2, by_outcome 0, not_accepted 0",
        "world: closed",
        "agreement: stale 0, unused rules 0",
        "spellings: passed 1, failed 0",
        "residue: dependent 0, not_compiled 0, not_planned 0; mentions 0",
        "result <id>",
        "state verified",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    if !written.is_empty() {
        v.push(written.to_owned());
    }
    v
}

// §10.1, §10.5: the three-file example. `--write` leaves the post-image,
// status 0; the output is §10.5's forms, line by line.
#[test]
fn s10_rename_write() {
    let t = Tree::three_files("write");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &["--write"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(out.forms(), summary("written 3 file(s)"), "{out:?}");
    assert_eq!(t.read("src/a.cpp"), POST_A);
    assert_eq!(t.read("src/b.cpp"), POST_B);
    assert_eq!(t.read("src/h.h"), POST_H);
}

// §10.5: with `--db`, the plan lines of `parse` come first.
#[test]
fn s10_5_rename_with_db_prints_the_plan_lines_first() {
    let t = Tree::three_files("db");
    let out = t.slip(&[
        "rename", "--db", "cdb.json", "--from", "::f", "--to", "renamed", "--owned", "src",
        "--store", "store",
    ]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let forms = out.forms();
    assert_eq!(forms[0], "plan <id>");
    assert_eq!(forms[1], "observers 2");
    assert_eq!(forms[2], "closed_world true");
    assert_eq!(forms[9..], summary("")[..], "{out:?}");
}

// §7.2: `--patch` writes the patch and leaves the tree.
#[test]
fn s10_rename_patch() {
    let t = Tree::three_files("patch");
    let plan = t.plan("store");
    let before = t.snapshot();
    let out = rename(&t, &plan, &["--patch", "out.patch", "--relative-to", "."]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(out.forms(), summary("patch out.patch"), "{out:?}");
    assert_eq!(t.snapshot(), before);
    let patch = t.read("out.patch");
    assert!(patch.contains("+int renamed(int);"), "{patch}");
    assert!(patch.contains("--- a/src/h.h") || patch.contains("src/h.h"), "{patch}");
}

// §10.1: without `--write` or `--patch` nothing changes outside the store.
#[test]
fn s10_rename_changes_nothing_but_the_store() {
    let t = Tree::three_files("dry");
    let plan = t.plan("store");
    let (before, top) = (t.snapshot(), t.top());
    let out = rename(&t, &plan, &[]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(out.forms(), summary(""), "{out:?}");
    assert_eq!(t.snapshot(), before);
    assert_eq!(t.top(), top);
}

// §8.1, §10.5: a use in a macro body is refused: status 1, a `refusal`
// line, no `overlay` line, state `refused`; nothing written.
#[test]
fn s8_1_a_refused_run() {
    let t = Tree::three_files("refused");
    t.write("src/b.cpp", "#include \"h.h\"\n#define CALL(x) f(x)\nint g() { return CALL(2); }\n");
    let plan = t.plan("store");
    let before = t.snapshot();
    let out = rename(&t, &plan, &["--write"]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(out.value("state"), Some("refused"), "{out:?}");
    assert!(out.has_line("refusal "), "{out:?}");
    assert!(!out.has_line("overlay "), "{out:?}");
    assert!(!out.has_line("verify:"), "{out:?}");
    assert!(out.stdout.lines().any(|l| l == "state refused"));
    assert_eq!(t.snapshot(), before);
    assert!(out.stderr.contains("does not permit `--write`"), "{out:?}");
}

// §5.4: a name that one observer resolves to the target and another to
// something else in one shared header is contested: refused.
#[test]
fn s5_4_a_contested_name() {
    let t = Tree::new("contested");
    t.write("src/h.h", "#pragma once\nint f();\n");
    t.write("src/n.h", "#pragma once\nnamespace n { int f(); }\nusing n::f;\n");
    t.write("src/use.h", "inline int u() { return f(); }\n");
    t.write("src/a.cpp", "#include \"h.h\"\n#include \"use.h\"\nint f() { return 1; }\n");
    t.write("src/b.cpp", "#include \"n.h\"\n#include \"use.h\"\nint b() { return u(); }\n");
    t.db(&["src/a.cpp", "src/b.cpp"]);
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.has_line("refused contested "), "{out:?}");
    assert!(out.has_line("refusal contested"), "{out:?}");
}

// §8.5: `--only` selects fewer observers than the plan has: a partial
// result, not written without `--allow-partial`, written with it.
#[test]
fn s8_5_a_partial_result() {
    let t = Tree::three_files("partial");
    t.write("src/c.cpp", "int c() { return 3; }\n");
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp"]);
    let plan = t.plan("store");
    let only = ["--only", "a.cpp", "--only", "b.cpp"];
    let before = t.snapshot();
    let out = rename(&t, &plan, &[&only[..], &["--write"]].concat());
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(out.value("map:"), Some("selected 2, ok 2, not ok 0, failed runs 0"));
    assert!(out.stdout.lines().any(|l| l == "state verified"), "{out:?}");
    assert!(out.stderr.contains("does not permit `--write`"), "{out:?}");
    assert_eq!(t.snapshot(), before);
    let out = rename(&t, &plan, &[&only[..], &["--write", "--allow-partial"]].concat());
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(t.read("src/h.h"), POST_H);
}

// §8.2, §8.5: an observer that does not parse. Without `--allow-unparsed`
// the result is `incomplete` (status 4); with it, the state the others give.
#[test]
fn s8_5_an_observer_that_does_not_parse() {
    let t = Tree::three_files("unparsed");
    t.write("src/c.cpp", "int broken( {\n");
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp"]);
    let plan = t.plan("store");
    let out = rename(&t, &plan, &["--write"]);
    assert_eq!(out.code(), Some(4), "{out:?}");
    assert_eq!(out.value("map:"), Some("selected 3, ok 2, not ok 1, failed runs 0"));
    assert!(out.stdout.lines().any(|l| l == "state incomplete"), "{out:?}");
    assert_eq!(t.read("src/h.h"), "#pragma once\nint f(int);\n");
    assert!(out.stderr.contains("c.cpp"), "the observer's line: {out:?}");
    let out = rename(&t, &plan, &["--write", "--allow-unparsed"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(out.stdout.lines().any(|l| l == "state verified"), "{out:?}");
    assert_eq!(t.read("src/h.h"), POST_H);
}

// §8.4: residue in a file no observer compiles: `verified_with_residue`,
// status 1 with and without `--allow-residue`; written only with it.
#[test]
fn s8_4_residue_in_a_file_no_observer_compiles() {
    let t = Tree::three_files("residue");
    t.write("src/unused.cpp", "int f(int);\nint z = f(1);\n");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &["--write"]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.stdout.lines().any(|l| l == "state verified_with_residue"), "{out:?}");
    assert_eq!(
        out.value("residue:"),
        Some("dependent 0, not_compiled 0, not_planned 2; mentions 0"),
        "{out:?}"
    );
    let unused = t.path("src/unused.cpp");
    let line = format!("residue not_planned: {}:2:9", unused.display());
    assert!(out.stdout.lines().any(|l| l == line), "{line}: {out:?}");
    assert_eq!(t.read("src/h.h"), "#pragma once\nint f(int);\n");
    let out = rename(&t, &plan, &["--write", "--allow-residue", "--relative-to", "src"]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.has_line("written 3 file(s)"), "{out:?}");
    assert!(out.stdout.lines().any(|l| l == "residue not_planned: unused.cpp:1:5"), "{out:?}");
    assert_eq!(t.read("src/h.h"), POST_H);
    assert_eq!(t.read("src/unused.cpp"), "int f(int);\nint z = f(1);\n");
}

// §8.5 row 5, §10.5, §8.6 (WP-288): `--candidate-patch` leaves the exit
// status of a `verified_with_residue` run as it is, 1 with and without
// `--allow-residue`; the candidate says it is accepted, and the tree is
// not written.
#[test]
fn wp288_residue_keeps_its_exit_with_a_candidate_patch() {
    let t = Tree::three_files("residue-candidate");
    t.write("src/unused.cpp", "int f(int);\nint z = f(1);\n");
    let plan = t.plan("store");
    for extra in [&[][..], &["--allow-residue"][..]] {
        let mut args = vec!["--candidate-patch", "c.patch"];
        args.extend_from_slice(extra);
        let out = rename(&t, &plan, &args);
        assert_eq!(out.code(), Some(1), "{extra:?}: {out:?}");
        assert!(out.has_line("state verified_with_residue"), "{out:?}");
        assert!(
            out.stdout.lines().any(|l| l.starts_with("candidate patch ")
                && l.ends_with(": accepted (state verified_with_residue)")),
            "{out:?}"
        );
        let patch = t.read("c.patch");
        assert!(patch.starts_with("# slip candidate patch of result "), "{patch}");
        assert!(
            patch.lines().next().unwrap().ends_with(": accepted (state verified_with_residue)")
        );
        assert_eq!(t.read("src/h.h"), "#pragma once\nint f(int);\n");
    }
}

// §8.4, WP-118 (design row 39; second review N-a, X12): a rebuilt file is
// not scanned for residue: it is not owned, and its spelling is the
// build's to change. `src/gen/unused.cpp` spells `f` as `unused.cpp`
// does in the test above; declared rebuilt, it is no residue.
#[test]
fn s8_4_rebuilt_files_are_not_scanned() {
    let t = Tree::three_files("residue-rebuilt");
    t.write("src/gen/unused.cpp", "int f(int);\nint z = f(1);\n");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &["--rebuilt", "src/gen"]);
    let unused = t.path("src/gen/unused.cpp").display().to_string();
    assert!(!out.stdout.contains(&unused), "{out:?}");
    assert_eq!(
        out.value("residue:"),
        Some("dependent 0, not_compiled 0, not_planned 0; mentions 0"),
        "{out:?}"
    );
}

// §8.4: a mention is listed and changes no state.
#[test]
fn s8_4_a_mention() {
    let t = Tree::three_files("mention");
    t.write("src/b.cpp", "#include \"h.h\"\nint g() { return f(2); } // calls f\n");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &["--relative-to", "."]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(
        out.value("residue:"),
        Some("dependent 0, not_compiled 0, not_planned 0; mentions 1")
    );
    assert!(out.stdout.lines().any(|l| l == "residue mention: src/b.cpp:2:35"), "{out:?}");
    assert!(out.stdout.lines().any(|l| l == "state verified"), "{out:?}");
}

// §3, §10.1, exec.md §8.5: the usage errors, status 2, before the store
// is opened.
#[test]
fn s10_usage_errors() {
    let t = Tree::three_files("usage");
    let base = ["rename", "--plan", "abcd", "--owned", "src", "--store", "store"];
    let cases: &[(&[&str], &str)] = &[
        (&["--to", "g"], "`rename` needs `--from`"),
        (&["--from", "f"], "`rename` needs `--to`"),
        (&["--from", "f", "--to", "int"], "`--to`: `int`: a keyword of C++"),
        (&["--from", "f", "--to", "f"], "`--to`: `f`: the new name is the target's last"),
        (&["--from", "a::", "--to", "g"], "`--from`: `a::`: not an identifier"),
        (&["--from", "a b", "--to", "g"], "`--from`: `a b`: not an identifier"),
        (&["--from", "f", "--to", "g", "--kind", "type"], "`--kind`: `type`"),
        (&["--from", "f", "--to", "g", "--write", "--patch", "p"], "cannot both be given"),
    ];
    for (extra, message) in cases {
        let args = [&base[..], extra].concat();
        let out = t.slip(&args);
        assert_eq!(out.code(), Some(2), "{args:?}: {out:?}");
        assert!(out.stderr.starts_with("slip: "), "{out:?}");
        assert!(out.stderr.contains(message), "{args:?}: {message}: {out:?}");
        assert!(out.stderr.contains("usage:"), "{out:?}");
    }
    let out = t.slip(&["rename", "--plan", "abcd", "--from", "f", "--to", "g"]);
    assert_eq!(out.code(), Some(2), "{out:?}");
    assert!(out.stderr.contains("needs `--owned`"), "{out:?}");
    assert!(!t.path("store").exists(), "no store was made");
    // §10.1 step 2 (WP-092): a transform that cannot be loaded (here, a
    // relative path) stops `map` with the error of `api.md` §12, before
    // the store is opened.
    let out = t.slip(&["map", "--plan", "abcd", "--transform", "x.cpp", "--owned", "src"]);
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert!(out.stderr.starts_with("slip: map: transform-option: "), "{out:?}");
    assert!(out.stderr.contains("the path is not absolute"), "{out:?}");
    assert!(!t.path("store").exists(), "no store was made");
}

// §10.1, §10.5: `map`'s three lines and its status with an observer that
// does not parse; `slip verify` on the round of a `map` is refused
// (exec.md §8.7); `next_round` after a `map` gives the next number.
#[test]
fn s10_1_map_alone() {
    let t = Tree::three_files("map");
    t.write("src/c.cpp", "int broken( {\n");
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp"]);
    let plan = t.plan("store");
    let out = t.slip(&[
        "map", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned", "src", "--store",
        "store",
    ]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(
        out.forms(),
        ["transform <id>", "round 1", "map: selected 3, ok 2, not ok 1, failed runs 0"]
    );
    assert!(out.stderr.contains("c.cpp"), "{out:?}");
    let store = t.store("store");
    let plan_id = Digest::from_hex(&plan).unwrap();
    assert_eq!(store.next_round(&plan_id).unwrap(), 2);
    let records = transform_runs(&t, "store", &plan);
    assert_eq!(records.len(), 1);
    assert_eq!(steps(&records[0]), [Map]);
    drop(store);
    let out = t.slip(&["verify", "--plan", &plan, "--round", "1", "--store", "store"]);
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert!(out.stderr.contains("is the round of a transform's run"), "{out:?}");
}

/// The transform run records of `plan` in `store`, in name order.
fn transform_runs(t: &Tree, store: &str, plan: &str) -> Vec<TransformRun> {
    let dir = t.path(store).join("runs").join(plan);
    let mut names: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().unwrap().to_str().unwrap().starts_with("transform."))
        .collect();
    names.sort();
    names.iter().map(|p| TransformRun::from_bytes(&std::fs::read(p).unwrap()).unwrap()).collect()
}

fn steps(r: &TransformRun) -> Vec<StepName> {
    r.steps.iter().map(|s| s.name).collect()
}

/// Every phase run record of `plan` in `store` by content id.
fn phase_runs(t: &Tree, store: &str, plan: &str) -> Vec<Digest> {
    std::fs::read_dir(t.path(store).join("runs").join(plan))
        .unwrap()
        .flatten()
        .filter(|e| !e.file_name().to_str().unwrap().starts_with("transform."))
        .map(|e| content_id(&std::fs::read(e.path()).unwrap()).unwrap())
        .collect()
}

// §10.6: one `RUNT` per invocation of `map`, `rename` and `check`, its
// steps in order, the phase records it names in the store.
#[test]
fn s10_6_the_run_records() {
    let t = Tree::three_files("runt");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &["--write"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let records = transform_runs(&t, "store", &plan);
    assert_eq!(records.len(), 1);
    let r = &records[0];
    assert_eq!(steps(r), [Map, Reduce, Apply, Verify, Scan, Conclude, Write]);
    assert_eq!(r.round, 1);
    assert_eq!(r.result.map(|d| d.to_string()), Some(out.id("result")));
    assert_eq!(r.edits.map(|d| d.to_string()), Some(out.id("edits")));
    assert_eq!(r.declared.map(|d| d.to_string()), Some(out.id("declared")));
    assert_eq!(r.overlay.map(|d| d.to_string()), Some(out.id("overlay")));
    let phases = phase_runs(&t, "store", &plan);
    for s in &r.steps {
        assert_eq!(s.run.is_some(), matches!(s.name, Map | Verify), "{s:?}");
        if let Some(id) = s.run {
            assert!(phases.contains(&id), "{s:?} names a record in the store");
        }
    }
    assert!(r.wall_ns >= r.steps.iter().map(|s| s.wall_ns).sum::<u64>());

    // `check` on the round: a second record of round 1.
    let out = t.slip(&[
        "check",
        "--plan",
        &plan,
        "--round",
        "1",
        "--edits",
        &r.edits.unwrap().to_string()[..8],
        "--store",
        "store",
    ]);
    // The tree is the post-image now: the edit set's files are stale.
    assert_eq!(out.code(), Some(3), "{out:?}");
    let records = transform_runs(&t, "store", &plan);
    assert_eq!(records.len(), 2, "a check that fails still publishes its record");
}

// §10.2: the stages one after another give the ids and the tree
// `rename --write` gives in a fresh store; `check` given the run's own
// edit set gives the same result id.
#[test]
fn s10_2_the_stages_give_renames_ids() {
    let t = Tree::three_files("stages");
    let before = t.snapshot();
    let plan_a = t.plan("store-a");
    let whole = t.slip(&[
        "rename", "--plan", &plan_a, "--from", "f", "--to", "renamed", "--owned", "src", "--store",
        "store-a", "--write",
    ]);
    assert_eq!(whole.code(), Some(0), "{whole:?}");
    let after = t.snapshot();
    for (rel, text) in &before {
        t.write(rel, text);
    }

    let plan = t.plan("store-b");
    assert_eq!(plan, plan_a);
    let map = t.slip(&[
        "map", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned", "src", "--store",
        "store-b",
    ]);
    assert_eq!(map.code(), Some(0), "{map:?}");
    assert_eq!(map.id("transform"), whole.id("transform"));
    let reduce = t.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store-b"]);
    assert_eq!(reduce.code(), Some(0), "{reduce:?}");
    assert_eq!(reduce.id("edits"), whole.id("edits"));
    assert_eq!(reduce.id("declared"), whole.id("declared"));
    let edits = reduce.id("edits");
    let check = t
        .slip(&["check", "--plan", &plan, "--round", "1", "--edits", &edits, "--store", "store-b"]);
    assert_eq!(check.code(), Some(0), "{check:?}");
    for key in ["transform", "edits", "declared", "overlay", "result"] {
        assert_eq!(check.id(key), whole.id(key), "{key}");
    }
    // Again: the same result.
    let again = t.slip(&[
        "check",
        "--plan",
        &plan,
        "--round",
        "1",
        "--edits",
        &edits[..6],
        "--declared",
        &reduce.id("declared")[..6],
        "--store",
        "store-b",
    ]);
    assert_eq!(again.id("result"), whole.id("result"), "{again:?}");
    let apply =
        t.slip(&["apply", "--result", &check.id("result"), "--write", "--store", "store-b"]);
    assert_eq!(apply.code(), Some(0), "{apply:?}");
    assert_eq!(t.snapshot(), after);
    let steps_b: Vec<Vec<StepName>> =
        transform_runs(&t, "store-b", &plan).iter().map(steps).collect();
    assert!(steps_b.contains(&vec![Map]), "{steps_b:?}");
    assert!(steps_b.contains(&vec![Apply, Verify, Scan, Conclude]), "{steps_b:?}");
}

/// The edit set `id` of `store`.
fn edit_set(t: &Tree, store: &str, id: &str) -> EditSet {
    let p = t.path(store).join("edits").join(format!("{id}.edts"));
    EditSet::from_bytes(&std::fs::read(p).unwrap()).unwrap()
}

/// `set` written to `name` in the tree; `check` of round 1 with it.
fn check_with(t: &Tree, plan: &str, set: &EditSet, name: &str) -> Out {
    set.validate().unwrap();
    std::fs::write(t.path(name), set.to_bytes()).unwrap();
    t.slip(&["check", "--plan", plan, "--round", "1", "--edits", name, "--store", "store"])
}

fn file_of(set: &EditSet, t: &Tree, rel: &str) -> u64 {
    set.file_index(t.path(rel).to_str().unwrap().as_bytes()).unwrap()
}

// §10.2: an edit set that is wrong on purpose. Without the definition's
// edit, `a.cpp` still declares `f` under its old name: `not_verified`
// with a `stale` line naming it.
#[test]
fn s10_2_check_without_an_edit_is_stale() {
    let t = Tree::three_files("missing-edit");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let mut set = edit_set(&t, "store", &out.id("edits"));
    let a = file_of(&set, &t, "src/a.cpp");
    // The set names only files some record names: a.cpp goes, the files
    // after it move down by one.
    assert!(set.kept.is_empty() && set.unresolved.is_empty() && set.refusals.is_empty());
    assert!(set.changed.is_empty() && set.reports.is_empty() && set.failures.is_empty());
    set.edits.retain(|e| e.file != a);
    set.files.remove(a as usize);
    for e in &mut set.edits {
        if e.file > a {
            e.file -= 1;
        }
        assert!(e.pieces.iter().all(|p| !matches!(p, Piece::Copy(_))));
    }
    let out = check_with(&t, &plan, &set, "less.edts");
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.stdout.lines().any(|l| l == "state not_verified"), "{out:?}");
    let suffix =
        format!(": still declared under its old name in {}", t.path("src/a.cpp").display());
    assert!(
        out.stdout.lines().any(|l| l.starts_with("stale ") && l.ends_with(&suffix)),
        "{suffix}: {out:?}"
    );
}

// §10.2: an edit added at a `kept` range (a name another observer
// resolved to something else): `not_verified`.
#[test]
fn s10_2_check_with_an_edit_at_a_kept_range() {
    let t = Tree::three_files("kept");
    t.write("src/n.h", "#pragma once\nnamespace n { int f(int); }\n");
    t.write("src/c.cpp", "#include \"n.h\"\nint c() { return n::f(3); }\n");
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp"]);
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    // `n::f` at its declaration in n.h and at its use in c.cpp.
    assert_eq!(out.value("kept"), Some("2; unresolved 0"), "{out:?}");
    let mut set = edit_set(&t, "store", &out.id("edits"));
    let kept = set.kept[0];
    let mut edit = set.edits[0].clone();
    edit.file = kept.file;
    edit.lo = kept.lo;
    edit.hi = kept.hi;
    edit.pieces = vec![Piece::Literal(b"renamed".to_vec())];
    set.kept.remove(0);
    set.edits.push(edit);
    set.edits.sort_by_key(|e| (e.file, e.lo));
    let out = check_with(&t, &plan, &set, "more.edts");
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.stdout.lines().any(|l| l == "state not_verified"), "{out:?}");
}

// §10.2, verify.md §10: a spelled piece whose key is replaced by another
// entity's: `not_verified` with a `spelling denotes_other` line.
#[test]
fn s10_2_check_with_a_spelling_of_another_entity() {
    let t = Tree::three_files("spelling");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    // `g`'s key: the subject of a rename of `g` in another store.
    let plan_g = t.plan("store-g");
    let g = t.slip(&[
        "rename", "--plan", &plan_g, "--from", "g", "--to", "gg", "--owned", "src", "--store",
        "store-g",
    ]);
    let g_key = edit_set(&t, "store-g", &g.id("edits")).subjects[0].id;
    let mut set = edit_set(&t, "store", &out.id("edits"));
    let mut replaced = 0;
    for e in &mut set.edits {
        for p in &mut e.pieces {
            if let Piece::Spelled { key, .. } = p {
                *key = g_key;
                replaced += 1;
            }
        }
    }
    assert_eq!(replaced, 1);
    let out = check_with(&t, &plan, &set, "other.edts");
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.stdout.lines().any(|l| l == "state not_verified"), "{out:?}");
    let prefix = format!("spelling denotes_other: {}:2:18: meant ", t.path("src/b.cpp").display());
    assert!(out.stdout.lines().any(|l| l.starts_with(&prefix)), "{prefix}: {out:?}");
}

// WP-076 "Tests": a second declaration of a variable in another source
// file that the rename is made to miss: the `stale` line names the
// observer.
#[test]
fn s9_2_a_second_declaration_missed() {
    let t = Tree::new("variable");
    t.write("src/h.h", "#pragma once\nextern int v;\n");
    t.write("src/a.cpp", "#include \"h.h\"\nint v = 1;\n");
    t.write("src/b.cpp", "#include \"h.h\"\nextern int v;\nint g() { return v; }\n");
    t.db(&["src/a.cpp", "src/b.cpp"]);
    let plan = t.plan("store");
    let out = t.slip(&[
        "rename", "--plan", &plan, "--from", "v", "--to", "w", "--kind", "variable", "--owned",
        "src", "--store", "store",
    ]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let mut set = edit_set(&t, "store", &out.id("edits"));
    let b = file_of(&set, &t, "src/b.cpp");
    let n = set.edits.len();
    // The redeclaration on line 2 of b.cpp, not the use on line 3.
    let second_line = "#include \"h.h\"\n".len() as u64;
    set.edits.retain(|e| !(e.file == b && e.lo < second_line + 14));
    assert_eq!(set.edits.len(), n - 1);
    let out = check_with(&t, &plan, &set, "missed.edts");
    assert_eq!(out.code(), Some(1), "{out:?}");
    let line =
        format!("stale w: still declared under its old name in {}", t.path("src/b.cpp").display());
    assert!(
        out.stdout.lines().any(|l| l.starts_with("stale ") && l.ends_with("src/b.cpp")),
        "{line}: {out:?}"
    );
}

/// A change made to an edit set.
type Change = fn(&mut EditSet, Digest);

// §10.2: the edit set's plan, round and transform must be the round's.
#[test]
fn s10_2_check_refuses_another_rounds_set() {
    let t = Tree::three_files("other-round");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    let set = edit_set(&t, "store", &out.id("edits"));
    let other = Digest([0x5a; 32]);
    let changes: [(&str, Change); 3] = [
        ("plan", |s, d| s.plan = d),
        ("round", |s, _| s.round = 2),
        ("transform", |s, d| s.transform = d),
    ];
    for (field, change) in changes {
        let mut wrong = set.clone();
        change(&mut wrong, other);
        let out = check_with(&t, &plan, &wrong, &format!("{field}.edts"));
        assert_eq!(out.code(), Some(3), "{field}: {out:?}");
        let why = format!("its {field} is not the round's");
        assert!(out.stderr.contains(&why), "{why}: {out:?}");
    }
    // Decision 1 (fix round, should-fix 5): each refusal published its
    // record of the round, with no step.
    let records = transform_runs(&t, "store", &plan);
    assert_eq!(records.len(), 4);
    for r in &records[1..] {
        assert!(r.steps.is_empty(), "{r:?}");
        assert_eq!(r.result, None);
    }
}

// §1 rule 3: `-j 1` and `-j 4` in fresh stores give the same five ids and
// the same standard output.
#[test]
fn s1_determinism_of_the_threads() {
    let t = Tree::three_files("threads");
    t.write("src/c.cpp", "#include \"h.h\"\nint c() { return f(3) + f(4); } // f\n");
    t.write("src/unused.h", "int f(int);\n");
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp"]);
    let mut outs = Vec::new();
    for (store, j) in [("store-1", "1"), ("store-4", "4")] {
        let plan = t.plan(store);
        let out = t.slip(&[
            "rename", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned", "src",
            "--store", store, "-j", j,
        ]);
        assert_eq!(out.code(), Some(1), "{out:?}");
        outs.push(out);
    }
    for key in ["transform", "edits", "declared", "overlay", "result"] {
        assert_eq!(outs[0].id(key), outs[1].id(key), "{key}");
    }
    assert_eq!(outs[0].stdout, outs[1].stdout.replace("store-4", "store-1"));
}

// §8.5: the result decoded from the store is the one printed.
#[test]
fn s8_5_the_published_result() {
    let t = Tree::three_files("result");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    let id = out.id("result");
    let bytes = std::fs::read(t.path("store").join("results").join(format!("{id}.rslt"))).unwrap();
    let r = TransformResult::from_bytes(&bytes).unwrap();
    assert_eq!(r.state, State::Verified);
    assert!(!r.partial);
    assert_eq!(r.tally.verified, 2);
    let decl = t.path("store").join("declared").join(format!("{}.decl", out.id("declared")));
    let d = Declared::from_bytes(&std::fs::read(decl).unwrap()).unwrap();
    assert_eq!(d.rules().rules().len(), 1);
    let plan_bytes = std::fs::read(t.path("store").join("plans").join(format!("{plan}.plan")));
    assert_eq!(Plan::from_bytes(&plan_bytes.unwrap()).unwrap().observers.len(), 2);
}

// ----- interruption (exec.md §7, §10.6) ----------------------------------------

/// The pids of `pid`'s children whose command line contains `arg`.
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

/// Wait channels for opening a named FIFO (`open(fifo, O_RDONLY|O_WRONLY)`):
/// `wait_for_partner` / `fifo_open` never fire on an anonymous pipe (whose
/// read wait channel is `pipe_read` on Linux >= 5.9 or `pipe_wait` on < 5.9).
const FIFO_OPEN_WCHANS: &[&str] = &["wait_for_partner", "fifo_open"];

/// Wait channels for a process with no open anonymous pipes (such as the
/// `slip rename` coordinator after verify, with `stdin = Stdio::null()`):
/// accepts `pipe_wait` (kernels < 5.9) in addition to [`FIFO_OPEN_WCHANS`] (N-4).
const COORDINATOR_FIFO_WCHANS: &[&str] = &["wait_for_partner", "fifo_open", "pipe_wait"];

/// Snapshot of `(comm, wchan)` for every thread of `pid`, for timeout diagnostics (N-4).
fn task_wchans(pid: u32) -> Vec<(String, String)> {
    let Ok(dir) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
        return Vec::new();
    };
    dir.flatten()
        .map(|entry| {
            let comm = std::fs::read_to_string(entry.path().join("comm"))
                .unwrap_or_default()
                .trim()
                .to_owned();
            let wchan = std::fs::read_to_string(entry.path().join("wchan"))
                .unwrap_or_default()
                .trim()
                .to_owned();
            (comm, wchan)
        })
        .collect()
}

/// Whether any thread of process `pid` is currently blocked in one of the
/// kernel wait channels `expected` (e.g. `wait_for_partner` / `fifo_open`
/// when blocked opening a FIFO; WP-229).
fn any_task_wchan(pid: u32, expected: &[&str]) -> bool {
    let Ok(dir) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
        return false;
    };
    dir.flatten().any(|entry| {
        std::fs::read_to_string(entry.path().join("wchan"))
            .is_ok_and(|w| expected.contains(&w.trim()))
    })
}

/// The kernel wait channel (`wchan`) of the thread of `pid` whose `/proc`
/// `comm` equals `name`, if that thread currently exists (WP-229).
fn named_task_wchan(pid: u32, name: &str) -> Option<String> {
    let dir = std::fs::read_dir(format!("/proc/{pid}/task")).ok()?;
    for entry in dir.flatten() {
        let comm = std::fs::read_to_string(entry.path().join("comm")).unwrap_or_default();
        if comm.trim() == name {
            let wchan = std::fs::read_to_string(entry.path().join("wchan")).unwrap_or_default();
            return Some(wchan.trim().to_owned());
        }
    }
    None
}

/// Starts `slip args` in the tree, waits for a worker to block on its FIFO,
/// interrupts it with `SIGINT`, and returns its output.
fn interrupted(t: &Tree, args: &[&str]) -> Out {
    let mut cmd = proc::program(SLIP);
    cmd.args(args)
        .current_dir(&t.root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let stdout = reader(child.stdout.take().unwrap());
    let stderr = reader(child.stderr.take().unwrap());
    let pid = child.id();
    let deadline = Instant::now() + Duration::from_mins(1);
    while !children_with(pid, "__worker").iter().any(|&w| any_task_wchan(w, FIFO_OPEN_WCHANS)) {
        if Instant::now() >= deadline {
            let workers: Vec<_> =
                children_with(pid, "__worker").into_iter().map(|w| (w, task_wchans(w))).collect();
            panic!(
                "no worker blocked on fifo (expected {FIFO_OPEN_WCHANS:?}); \
                 coordinator={:?}, workers={workers:?}",
                task_wchans(pid)
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let sent = proc::tool("kill").args(["-INT", &pid.to_string()]).status().unwrap();
    assert!(sent.success());
    let status = wait_bounded(&mut child, Duration::from_mins(1));
    Out { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }
}

fn mkfifo(t: &Tree, rel: &str) {
    let made = proc::tool("mkfifo").arg(t.path(rel)).status().expect("mkfifo");
    assert!(made.success());
}

// §10.6, exec.md §7: `rename` interrupted during its map phase: killed by
// the signal, a transform run record of the round, no edit set (WP-157),
// no result, the tree untouched.
#[test]
fn s10_6_rename_interrupted_in_map() {
    use std::os::unix::process::ExitStatusExt as _;
    let t = Tree::three_files("sigint-map");
    t.write("src/b.cpp", "#include \"h.h\"\n#include \"pipe.h\"\nint g() { return f(2); }\n");
    let plan = t.plan("store");
    mkfifo(&t, "src/pipe.h");
    let out = interrupted(
        &t,
        &[
            "rename", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned", "src",
            "--store", "store", "--write", "-j", "2",
        ],
    );
    assert_eq!(out.status.signal(), Some(2), "{out:?}");
    let records = transform_runs(&t, "store", &plan);
    assert_eq!(records.len(), 1, "{out:?}");
    assert_eq!(steps(&records[0]), [Map]);
    assert_eq!(records[0].result, None);
    // WP-157, item 2: `rename`'s reduce step is not reached after a map
    // phase that did not finish (the pool returns no summary then): no
    // edit set, and the record names none.
    assert_eq!(records[0].edits, None);
    assert_eq!(edit_sets(&t), 0);
    let results = t.path("store").join("results");
    assert!(!results.exists() || std::fs::read_dir(&results).unwrap().next().is_none());
    assert_eq!(t.read("src/h.h"), "#pragma once\nint f(int);\n");
    assert!(!t.path("store").join("lock").exists());
}

// §10.6, WP-076 "Cancellation": `check` interrupted during its verify
// phase still concludes and publishes an `incomplete` result, with its
// record; killed by the signal.
#[test]
fn s10_6_check_interrupted_in_verify() {
    use std::os::unix::process::ExitStatusExt as _;
    let t = Tree::three_files("sigint-verify");
    t.write("src/other.h", "inline int other() { return 0; }\n");
    t.write("src/b.cpp", "#include \"h.h\"\n#include \"other.h\"\nint g() { return f(2); }\n");
    let plan = t.plan("store");
    let map = t.slip(&[
        "map", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned", "src", "--store",
        "store",
    ]);
    assert_eq!(map.code(), Some(0), "{map:?}");
    let reduce = t.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"]);
    assert_eq!(reduce.code(), Some(0), "{reduce:?}");
    // `other.h` is no file of the overlay: the verify job of `b.cpp`
    // reads it from disk, and blocks.
    std::fs::remove_file(t.path("src/other.h")).unwrap();
    mkfifo(&t, "src/other.h");
    let out = interrupted(
        &t,
        &[
            "check",
            "--plan",
            &plan,
            "--round",
            "1",
            "--edits",
            &reduce.id("edits"),
            "--store",
            "store",
            "-j",
            "2",
        ],
    );
    assert_eq!(out.status.signal(), Some(2), "{out:?}");
    let records = transform_runs(&t, "store", &plan);
    assert_eq!(records.len(), 2, "{out:?}");
    let r = &records[1];
    assert_eq!(steps(r), [Apply, Verify, Conclude], "{r:?}");
    let id = r.result.expect("a result");
    let bytes = std::fs::read(t.path("store").join("results").join(format!("{id}.rslt"))).unwrap();
    let result = TransformResult::from_bytes(&bytes).unwrap();
    assert_eq!(result.state, State::Incomplete);
    assert_eq!(result.verdict, None);
    assert!(out.stdout.lines().any(|l| l == "state incomplete"), "{out:?}");
    assert!(!t.path("store").join("lock").exists());
}

// §1 rule 3, §8.4: the scan step's residue does not depend on the threads:
// one thread and eight over many files give the residue the result holds.
#[test]
fn s8_4_residue_does_not_depend_on_the_threads() {
    use slip_cli::transform::residue::{extensions, residue};
    let t = Tree::three_files("residue-threads");
    for i in 0..24 {
        t.write(&format!("src/extra/e{i:02}.h"), "int f(int); // f\nint g(int f);\n");
    }
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    let set = edit_set(&t, "store", &out.id("edits"));
    let trfm = t.path("store").join("transforms").join(format!("{}.trfm", out.id("transform")));
    let transform = slip_model::Transform::from_bytes(&std::fs::read(trfm).unwrap()).unwrap();
    let result = t.path("store").join("results").join(format!("{}.rslt", out.id("result")));
    let result = TransformResult::from_bytes(&std::fs::read(result).unwrap()).unwrap();
    assert_eq!(result.residue.len(), 24 * 3, "two not_planned and a mention a file");
    // The files the observers read, as the run gives them: the residue of
    // these files is the result's.
    let mut read: Vec<Vec<u8>> = ["src/a.cpp", "src/b.cpp", "src/h.h"]
        .iter()
        .map(|r| t.path(r).to_str().unwrap().as_bytes().to_vec())
        .collect();
    read.sort();
    let ext = extensions(None);
    let one = residue(&transform, &set, &read, &[], &ext, 1).unwrap();
    let eight = residue(&transform, &set, &read, &[], &ext, 8).unwrap();
    assert_eq!(one, eight);
    assert_eq!(one, result.residue);
}

// §10.2, WP-076 "Decisions" 7: a refused set given to `check` with
// `--declared` concludes `refused`: no overlay is built, no verify phase
// runs, the declared changes are not read.
#[test]
fn s10_2_check_of_a_refused_set_with_declared() {
    let t = Tree::three_files("refused-declared");
    t.write("src/b.cpp", "#include \"h.h\"\n#define CALL(x) f(x)\nint g() { return CALL(2); }\n");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    assert_eq!(out.value("state"), Some("refused"), "{out:?}");
    std::fs::write(t.path("none.decl"), Declared::none().to_bytes()).unwrap();
    let out = t.slip(&[
        "check",
        "--plan",
        &plan,
        "--round",
        "1",
        "--edits",
        &out.id("edits"),
        "--declared",
        "none.decl",
        "--store",
        "store",
    ]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(!out.has_line("overlay "), "{out:?}");
    assert!(!out.has_line("declared "), "{out:?}");
    assert!(!out.has_line("verify:"), "{out:?}");
    assert!(out.stdout.lines().any(|l| l == "state refused"), "{out:?}");
    let records = transform_runs(&t, "store", &plan);
    assert_eq!(steps(records.last().unwrap()), [Conclude]);
}

/// Reads the fifo at `path` until its writer has written and closed it,
/// within `bound`; what was read.
fn drain_fifo(path: &Path, bound: Duration) -> Vec<u8> {
    use std::io::ErrorKind;
    use std::os::unix::fs::OpenOptionsExt as _;
    const O_NONBLOCK: i32 = 0o4000;
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(O_NONBLOCK)
        .open(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let deadline = Instant::now() + bound;
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        assert!(Instant::now() < deadline, "the fifo was not written and closed");
        match f.read(&mut buf) {
            Ok(0) if !got.is_empty() => return got,
            Ok(0) => std::thread::sleep(Duration::from_millis(10)),
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("{}: {e}", path.display()),
        }
    }
}

// WP-076 fix round, B1 (§8.4, §8.5; exec.md §7): `rename --write`
// interrupted between its verify phase and its scan. The report's
// temporary file is a fifo, so the command is held after the verify
// phase, with every verdict in, until the test reads it; the signal
// arrives meanwhile. The scan does not run, and a scan that did not run
// concludes `incomplete`, never `verified`: nothing is written, and the
// result cannot be applied. The signal path waits for the result to be
// published (`PUBLISH_WAIT`): at 0 there is no result and this fails.
/// Waits until `slip-cleanup` has been spawned (strictly AFTER
/// `INTERRUPTED.store(SIGINT, SeqCst)` so `Scan` is guaranteed skipped) AND
/// stays continuously parked in `wait_published` (`futex*`) with the store
/// lock still held for 300 ms (well inside `PUBLISH_WAIT = 5s`). Under
/// `PUBLISH_WAIT == 0` (M8), `wait_published` returns immediately without
/// parking, `slip-cleanup` removes the store lock, and `slip` exits within
/// milliseconds — failing this check 100% deterministically (WP-229 FR1, MF-1).
fn wait_for_cleanup_publish_wait(child: &mut Child, pid: u32, lock_path: &Path) {
    let sig_deadline = Instant::now() + Duration::from_mins(1);
    let mut parked_since: Option<Instant> = None;
    loop {
        if let Some(st) = child.try_wait().unwrap() {
            panic!(
                "slip exited ({st}) before report fifo was drained \
                 (signal cleanup did not wait for publication)"
            );
        }
        let in_futex =
            named_task_wchan(pid, "slip-cleanup").is_some_and(|w| w.starts_with("futex"));
        if in_futex && lock_path.exists() {
            let start = *parked_since.get_or_insert_with(Instant::now);
            if start.elapsed() >= Duration::from_millis(300) {
                break;
            }
        } else {
            parked_since = None;
        }
        assert!(
            Instant::now() < sig_deadline,
            "slip-cleanup never stayed parked in wait_published; lock_exists={}, wchans={:?}",
            lock_path.exists(),
            task_wchans(pid)
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn s10_6_rename_interrupted_after_its_verify_phase() {
    use std::os::unix::process::ExitStatusExt as _;
    let t = Tree::three_files("sigint-scan");
    let plan = t.plan("store");
    let before = t.snapshot();
    // Create `.rep.json.<pid>.tmp` as a FIFO BEFORE `exec`ing `slip` so its
    // PID matches `$$` and the FIFO is guaranteed to exist before `slip`
    // starts (WP-229).
    let mut cmd = proc::tool("sh");
    cmd.args([
        "-c",
        "mkfifo \".rep.json.$$.tmp\" && exec \"$@\"",
        "_",
        SLIP,
        "rename",
        "--plan",
        &plan,
        "--from",
        "f",
        "--to",
        "renamed",
        "--owned",
        "src",
        "--store",
        "store",
        "-j",
        "2",
        "--report",
        "rep.json",
        "--write",
    ])
    .current_dir(&t.root)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let pid = child.id();
    let tmp = format!(".rep.json.{pid}.tmp");
    let stdout = reader(child.stdout.take().unwrap());
    let stderr = reader(child.stderr.take().unwrap());
    let runs = t.path("store").join("runs").join(&plan);
    let deadline = Instant::now() + Duration::from_mins(1);
    let verified = || {
        std::fs::read_dir(&runs).is_ok_and(|d| {
            d.flatten().any(|e| e.file_name().to_str().unwrap().starts_with("verify.1."))
        })
    };
    // Wait until the verify phase record is published AND `slip` is blocked
    // inside `write_report` opening `.rep.json.<pid>.tmp` (FIFO) — never send
    // SIGINT on a wall-clock sleep.
    while !(verified() && any_task_wchan(pid, COORDINATOR_FIFO_WCHANS)) {
        if let Some(st) = child.try_wait().unwrap() {
            panic!("slip exited prematurely ({st}) before blocking on report fifo");
        }
        assert!(
            Instant::now() < deadline,
            "slip never blocked on report fifo after verify (expected \
             {COORDINATOR_FIFO_WCHANS:?}); verified={}, wchans={:?}",
            verified(),
            task_wchans(pid)
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let sent = proc::tool("kill").args(["-INT", &pid.to_string()]).status().unwrap();
    assert!(sent.success());
    wait_for_cleanup_publish_wait(&mut child, pid, &t.path("store").join("lock"));
    let report = drain_fifo(&t.path(&tmp), Duration::from_mins(1));
    assert!(!report.is_empty());
    let status = wait_bounded(&mut child, Duration::from_mins(1));
    let out = Out { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() };
    assert_eq!(out.status.signal(), Some(2), "{out:?}");
    let records = transform_runs(&t, "store", &plan);
    assert_eq!(records.len(), 1, "{out:?}");
    let r = &records[0];
    assert_eq!(steps(r), [Map, Reduce, Apply, Verify, Conclude], "{r:?}");
    let id = r.result.expect("a result");
    let bytes = std::fs::read(t.path("store").join("results").join(format!("{id}.rslt"))).unwrap();
    let result = TransformResult::from_bytes(&bytes).unwrap();
    assert_eq!(result.state, State::Incomplete);
    assert_eq!(result.verdict, None);
    assert!(result.residue.is_empty());
    assert_eq!(t.snapshot(), before, "nothing written");
    assert!(!t.path("store").join("lock").exists());
    let apply = t.slip(&["apply", "--result", &id.to_string(), "--store", "store", "--write"]);
    assert_eq!(apply.code(), Some(1), "{apply:?}");
    assert_eq!(t.snapshot().get("src/h.h"), before.get("src/h.h"));
}

// ----- unchanged by identity (§8.2; WP-076 fix round, B2) -------------------

/// The reviewer's probe: `f` only in `a.cpp`; the set given to `check`
/// adds `h.h` with an edit in a group only `b.cpp` compiles, and `b.cpp`
/// reaches `h.h` as `spelled`. No rules: `b.cpp` read an overlay file by
/// identity, so it is not `unchanged`, and the result is not `verified`.
/// `None` when the volume does not make `spelled` the file `h.h` (a
/// case-sensitive volume, for `H.h`).
fn unchanged_by_identity(name: &str, spelled: &str, link: bool) -> Option<TransformResult> {
    // A hard link only under the work root; another case only where the
    // volume folds (the folding root, which never holds a link).
    let t = if link { Tree::new(name) } else { Tree::new_folding(name) };
    let h = "#pragma once\n#ifdef B_SIDE\ninline int k() { return 1; }\n#endif\n";
    t.write("src/h.h", h);
    if link {
        // Identity; `rename` without `--write` replaces neither name (spec/harness.md §11.4).
        std::fs::hard_link(t.path("src/h.h"), t.path(&format!("src/{spelled}"))).unwrap();
    } else if !t.path(&format!("src/{spelled}")).exists() {
        return None;
    }
    t.write("src/a.cpp", "#include \"h.h\"\nint f(int x) { return x + 1; }\n");
    t.write(
        "src/b.cpp",
        &format!("#define B_SIDE\n#include \"{spelled}\"\nint g() {{ return k(); }}\n"),
    );
    t.db(&["src/a.cpp", "src/b.cpp"]);
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    let mut set = edit_set(&t, "store", &out.id("edits"));
    assert_eq!(set.files.len(), 1, "{out:?}");
    for e in &mut set.edits {
        e.pieces = vec![Piece::Literal(b"f".to_vec())];
    }
    let mut fr = set.files[0].clone();
    fr.path = t.path("src/h.h").to_str().unwrap().as_bytes().to_vec();
    fr.size = h.len() as u64;
    fr.content = slip_model::hash::content_digest(h.as_bytes());
    set.files.push(fr);
    set.files.sort_by(|a, b| a.path.cmp(&b.path));
    let hf = file_of(&set, &t, "src/h.h");
    let af = file_of(&set, &t, "src/a.cpp");
    for e in &mut set.edits {
        e.file = af;
    }
    let mut extra = set.edits[0].clone();
    let at = h.find("return 1").unwrap() as u64 + 7;
    extra.file = hf;
    extra.lo = at;
    extra.hi = at + 1;
    extra.pieces = vec![Piece::Literal(b"2".to_vec())];
    set.edits.push(extra);
    set.edits.sort_by_key(|e| (e.file, e.lo));
    set.validate().unwrap();
    std::fs::write(t.path("none.decl"), Declared::none().to_bytes()).unwrap();
    std::fs::write(t.path("k.edts"), set.to_bytes()).unwrap();
    let out = t.slip(&[
        "check",
        "--plan",
        &plan,
        "--round",
        "1",
        "--edits",
        "k.edts",
        "--declared",
        "none.decl",
        "--store",
        "store",
    ]);
    let id = out.id("result");
    let bytes = std::fs::read(t.path("store").join("results").join(format!("{id}.rslt"))).unwrap();
    let r = TransformResult::from_bytes(&bytes).unwrap();
    assert_eq!(r.tally.unchanged, 0, "b.cpp read the overlay's h.h: {out:?}");
    assert_eq!(r.tally.failed, 0, "{out:?}");
    assert_eq!(r.tally.verified, 1, "a.cpp only: {out:?}");
    if link {
        // `check` gave it a job (by identity), rather than leaving the
        // report to refuse `unchanged` (`failed`): the job (WP-074's O2)
        // says `unverifiable`, the file being another name of the
        // overlay's.
        assert_eq!(r.tally.unverifiable, 1, "{out:?}");
        assert!(
            out.stderr.contains(&format!("{spelled} is another name of the overlay's ")),
            "{out:?}"
        );
    } else {
        // WP-147: a file is read under the spelling its directory gives
        // it, so `b.cpp`'s `H.h` is the overlay's `h.h` by path: the job
        // parses the post-image and finds `k()` changed.
        assert_eq!(r.tally.mismatch, 1, "{out:?}");
        assert_eq!(r.tally.unverifiable, 0, "{out:?}");
        assert!(!out.stderr.contains("is another name of the overlay's "), "{out:?}");
    }
    assert!(
        !matches!(r.state, State::Verified | State::VerifiedWithResidue),
        "{:?}: {out:?}",
        r.state
    );
    Some(r)
}

#[test]
fn s8_2_unchanged_by_identity_case_spelling() {
    // test-scratch: never written: this use reads the volume capability and discards the root.
    if common::folding_volume("s8_2_unchanged_by_identity_case_spelling").is_none() {
        return;
    }
    assert!(unchanged_by_identity("identity-case", "H.h", false).is_some());
}

#[test]
fn s8_2_unchanged_by_identity_hard_link() {
    assert!(unchanged_by_identity("identity-link", "hl.h", true).is_some());
}

// ----- an interrupted map (WP-076 fix round, should-fix 4) ------------------

/// The published map shards of round 1 of `plan` in the store.
fn map_shards(t: &Tree, plan: &str) -> usize {
    let dir = t.path("store").join("shards").join(plan).join("map.1");
    std::fs::read_dir(dir).map_or(0, |d| {
        d.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "shard")).count()
    })
}

/// WP-076's should-fix 4 (WP-157's fixture): `map -j 1` over four
/// observers (a job at a time, in plan order), interrupted once two have
/// their shards and the third's job blocks on a fifo: that job is
/// cancelled, the fourth never starts. Every unit calls `f` through
/// `call` (`f(x)`, or a macro that makes the edit set refused). The tree,
/// the plan's id and the main files in plan order.
fn interrupted_map(name: &str, call: &str) -> (Tree, String, Vec<String>) {
    use std::os::unix::process::ExitStatusExt as _;
    let t = Tree::new(name);
    let define = if call.starts_with("CALL") { "#define CALL(x) f(x)\n" } else { "" };
    t.write("src/h.h", &format!("#pragma once\nint f(int);\n{define}"));
    let units = ["src/a.cpp", "src/b.cpp", "src/c.cpp", "src/d.cpp"];
    for (k, u) in units.iter().enumerate() {
        let n = &u[4..5];
        t.write(&format!("src/p{n}.h"), "\n");
        t.write(
            u,
            &format!(
                "#include \"h.h\"\n#include \"p{n}.h\"\nint g{k}(int x) {{ return {call}; }}\n"
            ),
        );
    }
    t.db(&units);
    let plan = t.plan("store");
    let bytes = std::fs::read(t.path("store").join("plans").join(format!("{plan}.plan"))).unwrap();
    let order: Vec<String> = Plan::from_bytes(&bytes)
        .unwrap()
        .observers
        .iter()
        .map(|o| String::from_utf8_lossy(&o.main.path).into_owned())
        .collect();
    // The third observer's own header becomes a fifo.
    let third = &order[2];
    let n = &third[third.len() - 5..third.len() - 4];
    let fifo = format!("src/p{n}.h");
    std::fs::remove_file(t.path(&fifo)).unwrap();
    mkfifo(&t, &fifo);
    let mut cmd = proc::program(SLIP);
    cmd.args([
        "map", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned", "src", "--store",
        "store", "-j", "1",
    ])
    .current_dir(&t.root)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    let mut child = cmd.spawn().unwrap();
    let pid = child.id();
    let deadline = Instant::now() + Duration::from_mins(1);
    // Wait until BOTH first two shards are published AND the third observer's
    // worker is explicitly blocked in the kernel opening its FIFO header
    // (WP-229: no wall-clock sleep).
    while !(map_shards(&t, &plan) == 2
        && children_with(pid, "__worker").iter().any(|&w| any_task_wchan(w, FIFO_OPEN_WCHANS)))
    {
        if let Some(st) = child.try_wait().unwrap() {
            panic!("slip map exited prematurely ({st}) before third worker blocked on fifo");
        }
        if Instant::now() >= deadline {
            let workers: Vec<_> =
                children_with(pid, "__worker").into_iter().map(|w| (w, task_wchans(w))).collect();
            panic!(
                "third worker never blocked on fifo after two shards (expected \
                 {FIFO_OPEN_WCHANS:?}); shards={}, coordinator={:?}, workers={workers:?}",
                map_shards(&t, &plan),
                task_wchans(pid)
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let sent = proc::tool("kill").args(["-INT", &pid.to_string()]).status().unwrap();
    assert!(sent.success());
    let status = wait_bounded(&mut child, Duration::from_mins(1));
    assert_eq!(status.signal(), Some(2));
    assert_eq!(map_shards(&t, &plan), 2);
    std::fs::remove_file(t.path(&fifo)).unwrap();
    t.write(&fifo, "\n");
    (t, plan, order)
}

/// The edit sets in the store.
fn edit_sets(t: &Tree) -> usize {
    std::fs::read_dir(t.path("store").join("edits")).map_or(0, |d| d.flatten().count())
}

/// The round's map shards as `slip_reduce` reads them, an absent one
/// `None`: what `reduce` did before WP-157.
struct AsBefore {
    store: Store,
    plan: Digest,
    observers: Vec<Digest>,
}

impl slip_reduce::Shards for AsBefore {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        self.store
            .read_shard(&self.plan, Phase::Map, 1, &self.observers[index])
            .map_err(|e| e.to_string())
    }

    fn len(&self) -> usize {
        self.observers.len()
    }

    fn observer(&self, index: usize) -> Digest {
        self.observers[index]
    }
}

/// The edit set `reduce` made of round 1 before WP-157, from the shards
/// there are: the set a `check` of an unfinished round is given.
fn reduced_as_before(t: &Tree, plan: &str) -> EditSet {
    let store = t.store("store");
    let plan = Digest::from_hex(plan).unwrap();
    let bytes = std::fs::read(t.path("store").join("plans").join(format!("{plan}.plan"))).unwrap();
    let observers: Vec<Digest> =
        Plan::from_bytes(&bytes).unwrap().observers.iter().map(|o| o.id).collect();
    let request = observers
        .iter()
        .find_map(|o| store.read_shard(&plan, Phase::Map, 1, o).unwrap())
        .map(|b| Shard::from_bytes(&b).unwrap().edits.unwrap().transform)
        .unwrap();
    let trfm = t.path("store").join("transforms").join(format!("{request}.trfm"));
    let transform = slip_model::Transform::from_bytes(&std::fs::read(trfm).unwrap()).unwrap();
    let scratch = t.path("reduce-scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    let shards = AsBefore { store, plan, observers };
    let options = slip_reduce::Options::new(scratch);
    slip_reduce::reduce(&transform, request, plan, 1, &shards, &options).unwrap().edits
}

// spec/edits.md §8.2, §10.2 (WP-157): `reduce` after an interrupted map
// refuses the round: status 3, the message names the main file of an
// observer with no shard, and the store has no edit set, whatever the
// threads. `--allow-unparsed` is not `reduce`'s option (exec.md §8): a
// usage error, and no edit set either.
#[test]
fn s10_2_reduce_refuses_an_interrupted_map() {
    let (t, plan, order) = interrupted_map("sigint-map-reduce", "f(x)");
    for jobs in ["1", "4"] {
        let reduce =
            t.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store", "-j", jobs]);
        assert_eq!(reduce.code(), Some(3), "-j {jobs}: {reduce:?}");
        // The least selected position with no shard: the third observer.
        assert!(
            reduce.stderr.contains(&format!(
                "{}: no map shard of round 1: the round's map phase did not finish",
                order[2]
            )),
            "{reduce:?}"
        );
        assert!(!reduce.has_line("edits "), "{reduce:?}");
        assert_eq!(edit_sets(&t), 0, "-j {jobs}");
    }
    let reduce = t.slip(&[
        "reduce",
        "--plan",
        &plan,
        "--round",
        "1",
        "--store",
        "store",
        "--allow-unparsed",
    ]);
    assert_eq!(reduce.code(), Some(2), "{reduce:?}");
    assert!(reduce.stderr.contains("unknown option `--allow-unparsed`"), "{reduce:?}");
    assert_eq!(edit_sets(&t), 0);
    // No record names an edit set: `reduce` publishes none, and `map`'s
    // has none.
    let records = transform_runs(&t, "store", &plan);
    assert!(records.iter().all(|r| r.edits.is_none()), "{records:?}");
}

// §8.2, §8.5; exec.md §7: `check` of the same round, given the edit set
// `reduce` made of it before WP-157: an observer with no map shard of the
// round did not finish the phase; it is no unparsed observer, and `check`
// refuses the round whatever `--allow-unparsed` says.
#[test]
fn s8_5_an_interrupted_map_is_not_unparsed() {
    let (t, plan, order) = interrupted_map("sigint-map-check", "f(x)");
    let set = reduced_as_before(&t, &plan);
    assert_eq!(set.state, SetState::Accepted);
    std::fs::write(t.path("before.edts"), set.to_bytes()).unwrap();
    for extra in [&[][..], &["--allow-unparsed"][..]] {
        let mut args = vec![
            "check",
            "--plan",
            &plan,
            "--round",
            "1",
            "--edits",
            "before.edts",
            "--store",
            "store",
        ];
        args.extend_from_slice(extra);
        let check = t.slip(&args);
        assert_eq!(check.code(), Some(3), "{extra:?}: {check:?}");
        assert!(
            order[2..].iter().any(|m| check.stderr.contains(&format!(
                "{m}: no map shard of round 1: the round's map phase did not finish"
            ))),
            "{check:?}"
        );
        assert!(!check.has_line("result "), "{check:?}");
        assert!(!check.has_line("verify:"), "{check:?}");
    }
    let results = t.path("store").join("results");
    assert!(!results.exists() || std::fs::read_dir(&results).unwrap().next().is_none());
}

// §8.1, §8.2 (WP-157, item 4): a refused set is concluded with no apply
// step, so `check` reads no map shard for it; it refuses an unfinished
// round all the same, before it concludes, rather than take the missing
// observers for unparsed ones in a `refused` result.
#[test]
fn s8_1_check_of_a_refused_set_of_an_interrupted_map() {
    let (t, plan, order) = interrupted_map("sigint-map-refused", "CALL(x)");
    let set = reduced_as_before(&t, &plan);
    assert_eq!(set.state, SetState::Refused);
    assert_eq!(set.unparsed.len(), 2, "the old reduce took them for unparsed");
    std::fs::write(t.path("before.edts"), set.to_bytes()).unwrap();
    for extra in [&[][..], &["--allow-unparsed"][..]] {
        let mut args = vec![
            "check",
            "--plan",
            &plan,
            "--round",
            "1",
            "--edits",
            "before.edts",
            "--store",
            "store",
        ];
        args.extend_from_slice(extra);
        let check = t.slip(&args);
        assert_eq!(check.code(), Some(3), "{extra:?}: {check:?}");
        assert!(
            check.stderr.contains(&format!(
                "{}: no map shard of round 1: the round's map phase did not finish",
                order[2]
            )),
            "{check:?}"
        );
        assert!(!check.has_line("result "), "{check:?}");
    }
    let results = t.path("store").join("results");
    assert!(!results.exists() || std::fs::read_dir(&results).unwrap().next().is_none());
}

// §10.2 (WP-157): every selected observer has a map shard, one of them
// not `ok`: `reduce` accepts the round as before, with that observer
// unparsed.
#[test]
fn s10_2_reduce_of_a_round_with_a_shard_not_ok() {
    let t = Tree::three_files("reduce-not-ok");
    t.write("src/c.cpp", "int broken( {\n");
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp"]);
    let plan = t.plan("store");
    let map = t.slip(&[
        "map", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned", "src", "--store",
        "store",
    ]);
    assert_eq!(map.code(), Some(1), "{map:?}");
    let reduce = t.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"]);
    assert_eq!(reduce.code(), Some(0), "{reduce:?}");
    assert_eq!(reduce.value("state"), Some("accepted"), "{reduce:?}");
    let set = edit_set(&t, "store", &reduce.id("edits"));
    assert_eq!(set.unparsed.len(), 1);
    assert_eq!(set.edits.len(), 3);
}

// §10.2 (WP-157): a map shard of the round overwritten with other bytes
// is not its shard: `reduce` refuses the round naming that observer's
// main file, and writes no edit set.
#[test]
fn s10_2_reduce_refuses_an_unusable_map_shard() {
    let t = Tree::three_files("reduce-unusable");
    let plan = t.plan("store");
    let map = t.slip(&[
        "map", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned", "src", "--store",
        "store",
    ]);
    assert_eq!(map.code(), Some(0), "{map:?}");
    let bytes = std::fs::read(t.path("store").join("plans").join(format!("{plan}.plan"))).unwrap();
    // The first: the shard `reduce` would read the request from, so the
    // check is seen to come before anything else reads the round.
    let first = &Plan::from_bytes(&bytes).unwrap().observers[0];
    let main = String::from_utf8_lossy(&first.main.path).into_owned();
    let plan_id = Digest::from_hex(&plan).unwrap();
    let path = t.store("store").shard_path(&plan_id, Phase::Map, 1, &first.id);
    // Replaced, not written through: no other name of the file sees it.
    std::fs::remove_file(&path).unwrap();
    std::fs::write(&path, b"not a shard").unwrap();
    let reduce = t.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"]);
    assert_eq!(reduce.code(), Some(3), "{reduce:?}");
    assert!(
        reduce.stderr.contains(&format!(
            "{main}: an unusable map shard of round 1: the round's map phase did not finish"
        )),
        "{reduce:?}"
    );
    assert_eq!(edit_sets(&t), 0);
}

// §10.2 (WP-157): the check reads the observers the round's map phase
// selected, not the plan's. `map --only b.cpp` selects the plan's second
// observer: `reduce` accepts the round, though the first has no shard.
#[test]
fn s10_2_reduce_of_a_partial_round_reads_the_selected() {
    let t = Tree::three_files("reduce-partial");
    let plan = t.plan("store");
    let map = t.slip(&[
        "map", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned", "src", "--store",
        "store", "--only", "b.cpp",
    ]);
    assert_eq!(map.code(), Some(0), "{map:?}");
    let bytes = std::fs::read(t.path("store").join("plans").join(format!("{plan}.plan"))).unwrap();
    let order: Vec<String> = Plan::from_bytes(&bytes)
        .unwrap()
        .observers
        .iter()
        .map(|o| String::from_utf8_lossy(&o.main.path).into_owned())
        .collect();
    assert!(order[0].ends_with("a.cpp") && order[1].ends_with("b.cpp"), "{order:?}");
    let reduce = t.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"]);
    assert_eq!(reduce.code(), Some(0), "{reduce:?}");
    assert_eq!(reduce.value("state"), Some("accepted"), "{reduce:?}");
    assert_eq!(edit_sets(&t), 1);
}

// ----- a given --declared (WP-076 fix round, should-fix 3; A5) --------------

// §10.2, WP-076 decision 7: the edit set derives the keys it exempts
// (an in-force `changed` entry: added by hand, the native rename makes
// none). Derived, the result exempts exactly them. Given, a declaration
// may exempt those (and give `kept` the set cannot say), but not a key
// the set does not derive, in any of its lists: an input error naming it.
#[test]
fn s10_2_a_given_declaration_exempts_only_what_the_set_derives() {
    use slip_model::edits::Place;
    use slip_model::editset::Exempt;
    let t = Tree::three_files("declared-given");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    let mut set = edit_set(&t, "store", &out.id("edits"));
    let e = &set.edits[0];
    let key = Digest::from_hex(&"ab".repeat(32)).unwrap();
    let other = Digest::from_hex(&"cd".repeat(32)).unwrap();
    set.changed.push(Exempt {
        key,
        place: Place { file: e.file, lo: e.lo, hi: e.hi },
        reason: b"by hand".to_vec(),
        in_force: true,
        observers: 1,
        first: vec![e.first[0]],
    });
    // Derived: the result exempts the set's key.
    let out = check_with(&t, &plan, &set, "x.edts");
    assert!(out.code().is_some(), "{out:?}");
    assert!(out.has_line("declared "), "{out:?}");
    let id = out.id("result");
    let bytes = std::fs::read(t.path("store").join("results").join(format!("{id}.rslt"))).unwrap();
    assert_eq!(TransformResult::from_bytes(&bytes).unwrap().exempt, [key]);
    let derived = t.path("store").join("declared").join(format!("{}.decl", out.id("declared")));
    let derived = Declared::from_bytes(&std::fs::read(derived).unwrap()).unwrap();
    let with = |name: &str, d: &Declared| {
        std::fs::write(t.path(name), d.to_bytes()).unwrap();
        t.slip(&[
            "check",
            "--plan",
            &plan,
            "--round",
            "1",
            "--edits",
            "x.edts",
            "--declared",
            name,
            "--store",
            "store",
        ])
    };
    let rules = derived.rules().rules().to_vec();
    let files = derived.files().cloned();
    let decl = |c: Vec<Digest>, cr: Vec<Digest>, r: Vec<Digest>| {
        Declared::new(rules.clone(), c, cr, r).unwrap().with_files(files.clone())
    };
    // Given: the set's own key, and a `kept` the set cannot say.
    let same = decl(vec![key], vec![], vec![]).with_kept(vec![other]).unwrap();
    let out = with("same.decl", &same);
    assert!(out.has_line("result "), "{out:?}");
    // Narrower: nothing exempt.
    let out = with("none.decl", &Declared::none());
    assert!(out.has_line("result "), "{out:?}");
    // Wider, in each list.
    for (name, d) in [
        ("changed", decl(vec![key, other], vec![], vec![])),
        ("created", decl(vec![], vec![other], vec![])),
        ("removed", decl(vec![], vec![], vec![other])),
    ] {
        let out = with(&format!("{name}.decl"), &d);
        assert_eq!(out.code(), Some(3), "{name}: {out:?}");
        assert!(
            out.stderr.contains(&format!(
                "--declared: `{name}` exempts key {other}, which the edit set does not derive"
            )),
            "{name}: {out:?}"
        );
        assert!(!out.has_line("result "), "{name}: {out:?}");
    }
}

// §8.4 (WP-076 fix round, should-fix 5): a file is scanned once, by
// identity. `src/hl.h` is a hard link to `src/h.h`, which the set edits:
// the walk finds both paths, and the file's spellings of `f` are the
// edits' (before, `hl.h`'s were `not_compiled` residue).
#[test]
fn s8_4_a_file_is_scanned_once_by_identity() {
    let t = Tree::three_files("residue-identity");
    // Identity; `rename` without `--write` replaces neither name (spec/harness.md §11.4).
    std::fs::hard_link(t.path("src/h.h"), t.path("src/hl.h")).unwrap();
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    assert!(
        out.has_line("residue: dependent 0, not_compiled 0, not_planned 0; mentions 0"),
        "{out:?}"
    );
    assert_eq!(out.stdout.lines().last(), Some("state verified"), "{out:?}");
}

// ----- what the scan reads (§8.4; WP-076 fix round, should-fix 2) ----------

// §8.4: the main files of unparsed observers are scanned, as files no
// observer read, only with `--allow-unparsed`, and only the owned ones.
// `src/c.inl` (owned, an extension the walk does not take) and
// `lib/d.cpp` (not owned) do not parse; both spell `f`.
#[test]
fn s8_4_unparsed_mains_are_scanned_with_allow_unparsed() {
    let t = Tree::three_files("unparsed-mains");
    t.write("src/c.inl", "int f(int);\nint broken( {\n");
    t.write("lib/d.cpp", "int f(int);\nint broken( {\n");
    let dir = t.root.to_str().unwrap();
    let unit = |file: &str, extra: &str| {
        format!(
            "{{\"directory\": \"{dir}\", \"file\": \"{file}\", \"command\": \"clang++ {extra}-std=c++17 -c {file}\"}}"
        )
    };
    let db = [
        unit("src/a.cpp", ""),
        unit("src/b.cpp", ""),
        unit("src/c.inl", "-x c++ "),
        unit("lib/d.cpp", ""),
    ];
    t.write("cdb.json", &format!("[\n{}\n]\n", db.join(",\n")));
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    assert_eq!(out.value("map:"), Some("selected 4, ok 2, not ok 2, failed runs 0"), "{out:?}");
    assert_eq!(
        out.value("residue:"),
        Some("dependent 0, not_compiled 0, not_planned 0; mentions 0"),
        "without --allow-unparsed no main is scanned: {out:?}"
    );
    let out = rename(&t, &plan, &["--allow-unparsed", "--relative-to", "."]);
    let residue: Vec<&str> = out.stdout.lines().filter(|l| l.starts_with("residue ")).collect();
    assert_eq!(residue.len(), 1, "{out:?}");
    assert!(residue[0].ends_with(": src/c.inl:1:5"), "{out:?}");
}

// §8.4: an included file that is not owned is not scanned. `b.cpp`
// includes `lib/l.h`, which spells `f` in a comment.
#[test]
fn s8_4_a_file_read_but_not_owned_is_not_scanned() {
    let t = Tree::three_files("read-not-owned");
    t.write("lib/l.h", "#pragma once\n// calls f\n");
    t.write("src/b.cpp", "#include \"h.h\"\n#include \"../lib/l.h\"\nint g() { return f(2); }\n");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    assert_eq!(
        out.value("residue:"),
        Some("dependent 0, not_compiled 0, not_planned 0; mentions 0"),
        "{out:?}"
    );
    assert_eq!(out.stdout.lines().last(), Some("state verified"), "{out:?}");
}

// §8.4: the walk follows no symbolic link (`src/link` leads to `lib`,
// whose `x.h` declares `f`), and takes no file of a `--readonly` entry
// (`src/ro/r.h` declares `f`).
#[test]
fn s8_4_the_walk_follows_no_link_and_skips_readonly() {
    let t = Tree::three_files("walk-scope");
    t.write("lib/x.h", "int f(int);\n");
    std::os::unix::fs::symlink(t.path("lib"), t.path("src/link")).unwrap();
    std::os::unix::fs::symlink(t.path("lib/x.h"), t.path("src/x.h")).unwrap();
    t.write("src/ro/r.h", "int f(int);\n");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &["--readonly", "src/ro"]);
    assert_eq!(
        out.value("residue:"),
        Some("dependent 0, not_compiled 0, not_planned 0; mentions 0"),
        "{out:?}"
    );
    assert_eq!(out.stdout.lines().last(), Some("state verified"), "{out:?}");
    // Without `--readonly`, `r.h` is an owned file: the scan finds it.
    let out = rename(&t, &plan, &[]);
    assert_eq!(
        out.value("residue:"),
        Some("dependent 0, not_compiled 0, not_planned 1; mentions 0"),
        "{out:?}"
    );
}

// ----- the round's selection (§8.5, decision 9; should-fix 2) --------------

// §8.5: the stages over a round mapped with `--only`: `check`'s result is
// partial, and `apply` writes it only with `--allow-partial`. Decision 9:
// `check` with a selection other than the round's is refused.
#[test]
fn s8_5_check_of_a_partial_round() {
    let t = Tree::three_files("partial-stages");
    t.write("src/c.cpp", "int c() { return 3; }\n");
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp"]);
    let plan = t.plan("store");
    let only = ["--only", "a.cpp", "--only", "b.cpp"];
    let map = t.slip(
        &[
            &["map", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned", "src"][..],
            &["--store", "store"],
            &only,
        ]
        .concat(),
    );
    assert_eq!(map.code(), Some(0), "{map:?}");
    let reduce = t.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"]);
    let edits = reduce.id("edits");
    let check = |extra: &[&str]| {
        t.slip(
            &[
                &["check", "--plan", &plan, "--round", "1", "--edits", &edits][..],
                &["--store", "store"],
                extra,
            ]
            .concat(),
        )
    };
    let other = check(&["--only", "a.cpp"]);
    assert_eq!(other.code(), Some(3), "{other:?}");
    assert!(!other.has_line("result "), "{other:?}");
    let out = check(&only);
    assert_eq!(out.stdout.lines().last(), Some("state verified"), "{out:?}");
    let id = out.id("result");
    let bytes = std::fs::read(t.path("store").join("results").join(format!("{id}.rslt"))).unwrap();
    assert!(TransformResult::from_bytes(&bytes).unwrap().partial);
    let before = t.snapshot();
    let apply = t.slip(&["apply", "--result", &id, "--write", "--store", "store"]);
    assert_eq!(apply.code(), Some(1), "{apply:?}");
    assert_eq!(t.snapshot(), before);
    let apply =
        t.slip(&["apply", "--result", &id, "--write", "--allow-partial", "--store", "store"]);
    assert_eq!(apply.code(), Some(0), "{apply:?}");
    assert_eq!(t.read("src/h.h"), POST_H);
}

// §8.4: the scan reads a file of the edit set only as the set names it: a
// file changed since the map phase is an error naming it. (Through the
// command, apply refuses such a set first, `stale file`; the scan's own
// check is tested on the function.)
#[test]
fn s8_4_the_scan_refuses_a_file_changed_since_the_map_phase() {
    use slip_cli::transform::residue::{extensions, residue};
    let t = Tree::three_files("residue-stale");
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    let set = edit_set(&t, "store", &out.id("edits"));
    let trfm = t.path("store").join("transforms").join(format!("{}.trfm", out.id("transform")));
    let transform = slip_model::Transform::from_bytes(&std::fs::read(trfm).unwrap()).unwrap();
    let ext = extensions(None);
    assert!(residue(&transform, &set, &[], &[], &ext, 1).is_ok());
    t.write("src/h.h", "#pragma once\nint f(int); \n");
    let e = residue(&transform, &set, &[], &[], &ext, 1).unwrap_err().to_string();
    assert!(
        e.ends_with(
            "h.h: the file is not the one the edit set names (it changed after the map phase)"
        ),
        "{e}"
    );
}

// ----- one file under two spellings (WP-076 fix round, B3) ------------------

/// Whether the tree's volume makes `src/H.h` the file `src/h.h` (case-
/// insensitive), through `common::folding_volume` (which panics on the
/// gate's host when the folding root does not fold, and says when a test
/// skips); the tree must be under the folding root.
fn case_insensitive(t: &Tree, test: &str) -> bool {
    // test-scratch: never written: this use reads the volume capability and discards the root.
    let folds = common::folding_volume(test).is_some();
    assert!(!folds || t.path("src/H.h").exists(), "{test}: the tree does not fold");
    folds
}

// §8.2, B3: the reviewer's probe. `b.cpp` reaches the overlay's `h.h` as
// `H.h`, and its post-image changes (`k()` returns 2), in a run without
// rules: not `unchanged`, the result not `verified`, and `apply --write`
// writes nothing.
#[test]
fn s8_2_case_spelling_is_not_unchanged() {
    let t = Tree::new_folding("case-spelling");
    let h = "#pragma once\nint f(int);\n#ifdef B_SIDE\ninline int k() { return 1; }\n#endif\n";
    t.write("src/h.h", h);
    if !case_insensitive(&t, "s8_2_case_spelling_is_not_unchanged") {
        return;
    }
    t.write("src/a.cpp", "#include \"h.h\"\nint f(int x) { return x + 1; }\n");
    t.write("src/b.cpp", "#define B_SIDE\n#include \"H.h\"\nint g() { return k(); }\n");
    t.db(&["src/a.cpp", "src/b.cpp"]);
    let plan = t.plan("store");
    let out = rename(&t, &plan, &[]);
    let mut set = edit_set(&t, "store", &out.id("edits"));
    let hf = file_of(&set, &t, "src/h.h");
    for e in &mut set.edits {
        e.pieces = vec![Piece::Literal(b"f".to_vec())];
    }
    let mut extra = set.edits.iter().find(|e| e.file == hf).unwrap().clone();
    let at = h.find("return 1").unwrap() as u64 + 7;
    extra.lo = at;
    extra.hi = at + 1;
    extra.pieces = vec![Piece::Literal(b"2".to_vec())];
    set.edits.push(extra);
    set.edits.sort_by_key(|e| (e.file, e.lo));
    set.validate().unwrap();
    std::fs::write(t.path("none.decl"), Declared::none().to_bytes()).unwrap();
    std::fs::write(t.path("k.edts"), set.to_bytes()).unwrap();
    let before = t.snapshot();
    let out = t.slip(&[
        "check",
        "--plan",
        &plan,
        "--round",
        "1",
        "--edits",
        "k.edts",
        "--declared",
        "none.decl",
        "--store",
        "store",
    ]);
    let id = out.id("result");
    let bytes = std::fs::read(t.path("store").join("results").join(format!("{id}.rslt"))).unwrap();
    let r = TransformResult::from_bytes(&bytes).unwrap();
    assert_eq!(r.tally.unchanged, 0, "{out:?}");
    assert!(!matches!(r.state, State::Verified | State::VerifiedWithResidue), "{out:?}");
    let apply = t.slip(&["apply", "--result", &id, "--write", "--store", "store"]);
    assert_ne!(apply.code(), Some(0), "{apply:?}");
    assert_eq!(t.snapshot(), before);
}

// §8.1, B3 as WP-147 leaves it: a plain rename where `b.cpp` spells the
// header `H.h`. A file is read under the spelling its directory gives it
// (`spec/exec.md` §8.2), so the edit set names the one file once, as `h.h`,
// both observers verify, and `--patch` and `--write` do what they say;
// `b.cpp`'s own directive keeps its spelling. (Two names that are not
// spellings of one directory entry, a hard link: the tests above and
// WP-151.)
#[test]
fn s8_1_one_file_under_two_spellings_in_the_set() {
    let t = Tree::new_folding("case-two-spellings");
    t.write("src/h.h", "#pragma once\nint f(int);\n");
    if !case_insensitive(&t, "s8_1_one_file_under_two_spellings_in_the_set") {
        return;
    }
    t.write("src/a.cpp", "#include \"h.h\"\nint f(int x) { return x + 1; }\n");
    t.write("src/b.cpp", "#include \"H.h\"\nint g() { return f(2); }\n");
    t.db(&["src/a.cpp", "src/b.cpp"]);
    let plan = t.plan("store");
    let before = t.snapshot();
    let path = |rel: &str| t.path(rel).to_str().unwrap().as_bytes().to_vec();
    let verified = |asked: &str, out: &Out| {
        let set = edit_set(&t, "store", &out.id("edits"));
        let files = set.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
        assert_eq!(files.len(), 3, "{asked}: {out:?}");
        assert!(files.contains(&path("src/h.h")), "{asked}: {out:?}");
        assert!(!files.contains(&path("src/H.h")), "{asked}: {out:?}");
        assert_eq!(out.code(), Some(0), "{asked}: {out:?}");
        assert!(!out.stderr.contains("names one file twice"), "{asked}: {out:?}");
        assert_eq!(
            out.value("verify:"),
            Some(
                "verified 2, unchanged 0, mismatch 0, not_parsed 0, unverifiable 0, never_parsed 0, failed 0"
            ),
            "{asked}: {out:?}"
        );
        assert!(out.stdout.lines().any(|l| l == "state verified"), "{asked}: {out:?}");
    };
    // `--patch` first: it leaves the tree as it was.
    let out = rename(&t, &plan, &["--patch", "p.diff"]);
    verified("--patch", &out);
    assert_eq!(t.snapshot(), before, "{out:?}");
    let diff = std::fs::read_to_string(t.path("p.diff")).unwrap();
    assert!(diff.contains("/h.h") && !diff.contains("/H.h"), "{diff}");
    let out = rename(&t, &plan, &["--write"]);
    verified("--write", &out);
    let after = t.snapshot();
    assert_eq!(after.len(), 3, "{after:?}");
    assert_eq!(after["src/a.cpp"], POST_A);
    assert_eq!(after["src/h.h"], POST_H);
    assert_eq!(after["src/b.cpp"], "#include \"H.h\"\nint g() { return renamed(2); }\n");
}

/// The template of WP-139's `wp139_dependent_call_found_by_adl`
/// (`crates/slip_refactor/tests/rename.rs`): `h(t)` in `call` is
/// dependent, found by argument-dependent lookup at the instantiation
/// `call<m::A>`, which binds it to the subject `m::h`.
fn dependent_tree(name: &str) -> Tree {
    let t = Tree::new(name);
    t.write(
        "src/main.cpp",
        "namespace m { struct A {}; int h(A) { return 1; } }\ntemplate <class T> int call(T t) { \
         return h(t); }\nint u() { return call(m::A()); }\n",
    );
    t.db(&["src/main.cpp"]);
    t
}

/// The value of the last `state` line (the result's; the set's comes first).
fn last_state(out: &Out) -> Option<&str> {
    out.stdout.lines().filter_map(|l| l.strip_prefix("state ")).next_back()
}

fn rename_dependent(t: &Tree, extra: &[&str]) -> Out {
    let plan = t.plan("store");
    let mut args = vec![
        "rename",
        "--plan",
        &plan,
        "--from",
        "m::h",
        "--to",
        "k",
        "--owned",
        "src",
        "--store",
        "store",
        "--relative-to",
        ".",
    ];
    args.extend_from_slice(extra);
    t.slip(&args)
}

// `spec/edits.md` §10.1, §10.5, §9.4 (WP-139 item 4, `docs/wp/WP-076.md`
// second fix round): `rename --dependent offer` edits the dependent name
// bound by every instantiation to the subject. The report has the
// `instances:` heading and one `instance edited` line; the edited name is a
// declared token and its holder is compared with the name mapped
// (`spec/digest.md` §8.2, WP-294), so the state is `verified`, status 0.
#[test]
fn s10_1_rename_dependent_offer_edits_an_instance() {
    let t = dependent_tree("dependent-offer");
    let before = t.snapshot();
    let out = rename_dependent(&t, &["--dependent", "offer"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(last_state(&out), Some("verified"), "{out:?}");
    assert!(out.has_line("edit 2 in 1 file(s);"), "{out:?}");
    assert!(out.has_line("verify: verified 1, unchanged 0, mismatch 0,"), "{out:?}");
    assert!(!out.has_line("finding "), "{out:?}");
    assert!(out.has_line("kept 0; unresolved 0"), "{out:?}");
    assert!(
        out.has_line(
            "instances: 1 edited, 0 refused; a specialisation made only outside the run is not \
             checked"
        ),
        "{out:?}"
    );
    let instances: Vec<&str> = out.stdout.lines().filter(|l| l.starts_with("instance ")).collect();
    assert_eq!(instances.len(), 1, "{out:?}");
    assert!(
        instances[0].starts_with(
            "instance edited src/main.cpp:2:43: call<m::A>(m::A): m::h(m::A) (1 observer(s)"
        ),
        "{out:?}"
    );
    // §10.5: the instance lines come right after the heading.
    let lines: Vec<&str> = out.stdout.lines().collect();
    let heading = lines.iter().position(|l| l.starts_with("instances:")).unwrap();
    assert!(lines[heading + 1].starts_with("instance edited "), "{out:?}");
    assert!(out.has_line("residue: dependent 0,"), "{out:?}");
    assert_eq!(t.snapshot(), before, "nothing written without `--write`");
}

// Default (`offer`, §3) proposes the dependent edit and matches explicit
// `--dependent offer`; explicit `--dependent leave` leaves the dependent name
// unresolved (`unresolved 1`, residue `dependent`), emits no `instances:` line,
// fails to parse on the post-image, and reports `not_parsed at residue`.
#[test]
fn s10_1_rename_dependent_default_offers_and_leave_reports_residue() {
    let t = dependent_tree("dependent-default-and-leave");
    let default_out = rename_dependent(&t, &[]);
    let offer_out = rename_dependent(&t, &["--dependent", "offer"]);
    assert_eq!(default_out.id("transform"), offer_out.id("transform"), "{default_out:?}");
    assert!(default_out.has_line("edit 2 in 1 file(s);"), "{default_out:?}");
    assert!(default_out.has_line("kept 0; unresolved 0"), "{default_out:?}");
    assert!(default_out.has_line("residue: dependent 0,"), "{default_out:?}");
    assert!(
        default_out.has_line("verify: verified 1, unchanged 0, mismatch 0, not_parsed 0,"),
        "{default_out:?}"
    );

    let out = rename_dependent(&t, &["--dependent", "leave"]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.has_line("edit 1 in 1 file(s);"), "{out:?}");
    assert!(out.has_line("kept 0; unresolved 1"), "{out:?}");
    assert!(!out.has_line("instances:"), "{out:?}");
    assert!(!out.has_line("instance "), "{out:?}");
    assert!(out.has_line("residue: dependent 1,"), "{out:?}");
    assert!(out.has_line("residue dependent: src/main.cpp:2:43"), "{out:?}");
    assert!(
        out.has_line(
            "not_parsed at residue dependent: src/main.cpp:2:43 (1 command(s); --dependent offer)"
        ),
        "{out:?}"
    );
    assert!(out.has_line("verify: verified 0, unchanged 0, mismatch 0, not_parsed 1,"), "{out:?}");
    assert_eq!(last_state(&out), Some("not_verified"), "{out:?}");
}

// §2.1 (WP-164): `slip rename --relative-to` resolves through
// `slip_spelling::real_path`, so on a folding volume a directory given in
// another case than on disk still strips the prefix from detail lines.
#[test]
fn s2_1_rename_relative_to_in_another_case() {
    let t = Tree::new_folding("rename-rel-case");
    t.write(
        "src/main.cpp",
        "namespace m { struct A {}; int h(A) { return 1; } }\ntemplate <class T> int call(T t) { \
         return h(t); }\nint u() { return call(m::A()); }\n",
    );
    // test-scratch: never written: this use reads the volume capability and discards the root.
    if common::folding_volume("s2_1_rename_relative_to_in_another_case").is_none() {
        return;
    }
    assert!(t.path("SRC/main.cpp").exists(), "the tree does not fold");
    t.db(&["src/main.cpp"]);
    let plan = t.plan("store");
    let out = t.slip(&[
        "rename",
        "--plan",
        &plan,
        "--from",
        "m::h",
        "--to",
        "k",
        "--owned",
        "src",
        "--store",
        "store",
        "--dependent",
        "leave",
        "--relative-to",
        "SRC",
    ]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.has_line("residue dependent: main.cpp:2:43"), "{out:?}");
}

// §2.1 (WP-164): `slip rename --relative-to` through a symbolic link gives
// the target's real path, stripping it from detail lines and patches alike.
#[test]
fn s2_1_rename_relative_to_through_symlink() {
    let t = dependent_tree("rename-rel-symlink");
    std::os::unix::fs::symlink(t.path("src"), t.path("link")).unwrap();
    let plan = t.plan("store");
    let out = t.slip(&[
        "rename",
        "--plan",
        &plan,
        "--from",
        "m::h",
        "--to",
        "k",
        "--owned",
        "src",
        "--store",
        "store",
        "--dependent",
        "leave",
        "--relative-to",
        "link",
    ]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.has_line("residue dependent: main.cpp:2:43"), "{out:?}");

    // And a verified rename with `--patch` through the same link.
    let p = Tree::new("rename-rel-symlink-patch");
    p.write("src/a.cpp", "int f() { return 1; }\nint bar() { return f(); }\n");
    p.db(&["src/a.cpp"]);
    std::os::unix::fs::symlink(p.path("src"), p.path("link")).unwrap();
    let plan = p.plan("store");
    let out = rename(&p, &plan, &["--patch", "out.patch", "--relative-to", "link"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let patch = std::fs::read_to_string(p.path("out.patch")).unwrap();
    assert!(patch.starts_with("--- a.cpp\n+++ a.cpp\n"), "{patch}");
}

/// Helper for WP-180 re-check e (SF-E3, N-E2, WA-E1): `src/h.h` declares
/// `int f(int);`, `src/a.cpp` defines it, read-only `src/dep/dep.h` includes
/// `h.h` and calls `f(1)` inside `#ifndef DEP_NO_F`, and `src/b.cpp` sets
/// `DEP_NO_F` either via `#define` in source (`b_define`) or via command-line
/// flags (`b_flags`).
fn wp180_rename_f_tree(name: &str, b_flags: &str, b_define: bool) -> Tree {
    let t = Tree::new(name);
    t.write("src/h.h", "#pragma once\nint f(int);\n");
    t.write("src/a.cpp", "#include \"h.h\"\nint f(int x) { return x + 1; }\n");
    t.write(
        "src/dep/dep.h",
        "#ifndef DEP_NO_F\n#include \"../h.h\"\ninline int dep_call() { return f(1); }\n#endif\n\
         int dep_other();\n",
    );
    let def = if b_define { "#define DEP_NO_F 1\n" } else { "" };
    t.write(
        "src/b.cpp",
        &format!("{def}#include \"dep/dep.h\"\nint g() {{ return dep_other(); }}\n"),
    );
    let dir = t.root.to_str().unwrap().to_owned();
    let items: Vec<String> = ["src/a.cpp", "src/b.cpp"]
        .iter()
        .map(|u| {
            let flags = if *u == "src/b.cpp" { b_flags } else { "" };
            format!(
                "{{\"directory\": \"{dir}\", \"file\": \"{u}\", \"command\": \"clang++ \
                 -std=c++17 {flags} -c {u}\"}}"
            )
        })
        .collect();
    t.write("cdb.json", &format!("[\n{}\n]\n", items.join(",\n")));
    t
}

/// The cause of a skipped `#include` of an owned file in a read-only file
/// (`spec/landed/verify/WP-242.md`), held at the `#include`.
const SKIPPED_INCLUDE: &str = "ownership/skipped-include-of-owned-file";

/// The one `limit open_configuration` line of `stdout` (`spec/verify.md`
/// §9.4, WP-290): at `dep/dep.h:1:1` (its line 2 for [`SKIPPED_INCLUDE`]),
/// in the observer of `main`, with the one cause `cause`.
fn wp290_limit_line<'a>(stdout: &'a str, cause: &str, main: &str) -> &'a str {
    let lines: Vec<&str> =
        stdout.lines().filter(|l| l.starts_with("limit open_configuration at ")).collect();
    assert_eq!(lines.len(), 1, "{stdout}");
    let l = lines[0];
    let at = if cause == SKIPPED_INCLUDE { "dep/dep.h:2:1 in " } else { "dep/dep.h:1:1 in " };
    assert!(l.contains(at) && l.contains(&format!("{main}: unsupported {cause} (")), "{l}");
    l
}

/// WP-180 re-check e SF-E3 + N-E2, under WP-290 (`spec/verify.md` §9.3):
/// section 44 (`ownership_pending`) driven end to end through `slip
/// rename`, `slip check` and `slip apply`. `b.cpp` defines `DEP_NO_F`, so
/// read-only `dep/dep.h` skips the group that includes `h.h` and calls
/// `f`; a dependency build without it calls `f`. A rename's declaration
/// has no namespace rule, so the section is the limit `open_configuration`:
/// the run is verified, no `ownership pending` line is printed, every
/// consumer prints the same limit line naming the opener and `b.cpp`, the
/// tier line counts it, and the result permits `--patch` and `--write`.
/// (Before WP-290 the result was `not_verified`, `ownership pending 1`;
/// under a namespace rule it still is: `ownership_observers.rs`
/// `wp180_fr4_*` and `wp290_fr4_namespace_rule_beside_a_rename_rule_still_blocks`.)
#[test]
fn wp180_sf_e3_and_ne2_rename_witness_pending_names_cause_open_world() {
    const CAUSE: &str = "ownership/skipped-group-reads-owned-macro, \
                         unsupported ownership/skipped-include-of-owned-file";
    let t = wp180_rename_f_tree("wp180-sf-e3-pending", "", true);
    let plan = t.plan_with("store", &["--open-world"]);
    let before = t.snapshot();
    let out = rename(&t, &plan, &["--readonly", "src/dep"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(last_state(&out), Some("verified"), "{out:?}");
    assert!(!out.stdout.contains("ownership pending"), "{}", out.stdout);
    let limit = wp290_limit_line(&out.stdout, CAUSE, "src/b.cpp");
    let tier = out.stdout.lines().find(|l| l.starts_with("tier ")).unwrap();
    assert!(tier.ends_with("; limits open_configuration 1"), "{tier}");
    assert_eq!(t.snapshot(), before, "no --write");

    // `slip check` of the same edit set: the same result and limit line.
    let check = t.slip(&[
        "check",
        "--plan",
        &plan,
        "--round",
        "1",
        "--edits",
        &out.id("edits"),
        "--store",
        "store",
    ]);
    assert_eq!(check.code(), Some(0), "{check:?}");
    assert_eq!(check.id("result"), out.id("result"), "{check:?}");
    assert_eq!(wp290_limit_line(&check.stdout, CAUSE, "src/b.cpp"), limit);

    // `slip apply` reads the limit from the stored result.
    let result_id = out.id("result");
    let patch_path = t.path("out.patch");
    let app_patch = t.slip(&[
        "apply",
        "--result",
        &result_id,
        "--patch",
        patch_path.to_str().unwrap(),
        "--store",
        "store",
    ]);
    assert_eq!(app_patch.code(), Some(0), "{app_patch:?}");
    assert_eq!(wp290_limit_line(&app_patch.stdout, CAUSE, "src/b.cpp"), limit);
    assert!(patch_path.exists(), "the patch is written");
    assert_eq!(t.snapshot(), before, "--patch writes no tree file");
    let app = t.slip(&["apply", "--result", &result_id, "--write", "--store", "store"]);
    assert_eq!(app.code(), Some(0), "{app:?}");
    assert_eq!(wp290_limit_line(&app.stdout, CAUSE, "src/b.cpp"), limit);
    assert!(app.stderr.is_empty(), "{}", app.stderr);
    assert_eq!(t.read("src/a.cpp"), "#include \"h.h\"\nint renamed(int x) { return x + 1; }\n");
}

/// The same tree in the closed world (WP-710): the include is listed, and the
/// group that the owned macro skips is a limit there too (`spec/verify.md` §2.1
/// rule (2)).
#[test]
fn wp710_a_group_that_an_owned_macro_skips_is_a_limit_in_the_closed_world_too() {
    let t = wp180_rename_f_tree("wp710-skipped-group", "", true);
    let plan = t.plan_with("store", &[]);
    let out = rename(&t, &plan, &["--readonly", "src/dep"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(last_state(&out), Some("verified"), "{out:?}");
    assert!(out.stdout.lines().any(|l| l == "world: closed"), "{}", out.stdout);
    let tier = out.stdout.lines().find(|l| l.starts_with("tier ")).unwrap();
    assert!(tier.ends_with("; limits open_configuration 1"), "{tier}");
    wp290_limit_line(&out.stdout, "ownership/skipped-group-reads-owned-macro", "src/b.cpp");
    let include = out.stdout.lines().find(|l| l.contains("skipped include \"../h.h\" at "));
    assert!(include.is_some_and(|l| l.ends_with(": closed world")), "{}", out.stdout);
}

/// WP-290 (`spec/verify.md` §9.3): the dependency header of the stated
/// limit, end to end. Read-only `dep/dep.h` calls owned `owned::f` under
/// `#ifdef DEP_WITH_OUR_API`, which `b.cpp` does not enter: the group's
/// `#include` names owned `api.h`, so the walk holds a cause for it
/// (`spec/landed/verify/WP-242.md`), with or without a command line that
/// names the macro. `slip rename --write` renames `owned::f`, the run is
/// verified, and the limit line names the include `dep/dep.h:2:1` and
/// `b.cpp`; `slip apply` of the stored result prints the same line. In the
/// closed world the include is listed and no limit is printed.
#[test]
fn wp290_rename_dep_with_our_api_prints_the_limit() {
    const CMD: &str = "-DDEP_WITH_OUR_API -UDEP_WITH_OUR_API";
    const OPEN: &[&str] = &["--open-world"];
    for (name, flags, options) in [
        ("wp290-dep-api-cmd", CMD, OPEN),
        ("wp290-dep-api-plain", "", OPEN),
        ("wp290-dep-api-cmd-closed", CMD, &[]),
        ("wp290-dep-api-plain-closed", "", &[]),
    ] {
        let t = Tree::new(name);
        t.write("src/owned/api.h", "#pragma once\nnamespace owned { int f(int); }\n");
        t.write("src/a.cpp", "#include \"owned/api.h\"\nint owned::f(int x) { return x + 1; }\n");
        t.write(
            "src/dep/dep.h",
            "#ifdef DEP_WITH_OUR_API\n#include \"../owned/api.h\"\n\
             inline int g() { return owned::f(1); }\n#endif\nint dep_other();\n",
        );
        t.write("src/b.cpp", "#include \"dep/dep.h\"\nint user() { return dep_other(); }\n");
        let dir = t.root.to_str().unwrap().to_owned();
        let items: Vec<String> = [("src/a.cpp", ""), ("src/b.cpp", flags)]
            .iter()
            .map(|(u, f)| {
                format!(
                    "{{\"directory\": \"{dir}\", \"file\": \"{u}\", \"command\": \"clang++ \
                     -std=c++17 {f} -c {u}\"}}"
                )
            })
            .collect();
        t.write("cdb.json", &format!("[\n{}\n]\n", items.join(",\n")));
        let plan = t.plan_with("store", options);
        let out = t.slip(&[
            "rename",
            "--plan",
            &plan,
            "--from",
            "owned::f",
            "--to",
            "renamed",
            "--owned",
            "src",
            "--readonly",
            "src/dep",
            "--store",
            "store",
            "-j",
            "2",
            "--write",
        ]);
        assert_eq!(out.code(), Some(0), "{out:?}");
        assert_eq!(last_state(&out), Some("verified"), "{out:?}");
        assert!(!out.stdout.contains("ownership pending"), "{}", out.stdout);
        assert_eq!(
            t.read("src/a.cpp"),
            "#include \"owned/api.h\"\nint owned::renamed(int x) { return x + 1; }\n"
        );
        assert!(t.read("src/dep/dep.h").contains("owned::f(1)"), "the dependency is not edited");
        let app = t.slip(&[
            "apply",
            "--result",
            &out.id("result"),
            "--patch",
            "p.patch",
            "--store",
            "store",
        ]);
        assert!(out.stdout.contains("skipped include \"../owned/api.h\" at "), "{}", out.stdout);
        if options.is_empty() {
            assert!(!out.stdout.contains("limit open_configuration at "), "{}", out.stdout);
            assert!(!app.stdout.contains("limit open_configuration at "), "{}", app.stdout);
            continue;
        }
        let limit = wp290_limit_line(&out.stdout, SKIPPED_INCLUDE, "src/b.cpp");
        assert_eq!(wp290_limit_line(&app.stdout, SKIPPED_INCLUDE, "src/b.cpp"), limit);
        // It bars nothing, so no way out is offered.
        assert!(!out.stdout.contains("--closed-world"), "{}", out.stdout);
    }
}

/// WP-242: `slip rename` checks its image under the closed world the plan
/// declares, where the skipped include of an owned header is only listed.
/// Under a plan without it, and where the run does not select every command,
/// the same include is a limit of the run.
#[test]
fn wp242_a_rename_hands_the_plans_closed_world_to_its_check() {
    for (name, options, only, answer, world) in [
        ("wp242-rename-closed", &[][..], &[][..], "closed world", "closed"),
        ("wp242-rename-open", &["--open-world"], &[], "limit open_configuration", "open"),
        (
            "wp242-rename-selected",
            &[],
            &["--only", "/a.cpp", "--only", "/b.cpp"],
            "limit open_configuration",
            "open; 1 of 3 command(s) of the database not selected, the first ",
        ),
    ] {
        let t = wp180_rename_f_tree(name, "-DDEP_NO_F", false);
        if !only.is_empty() {
            t.write("src/c.cpp", "int c;\n");
            let db = std::fs::read_to_string(t.path("cdb.json")).unwrap();
            let (dir, last) = (t.root.display(), db.trim_end().strip_suffix("\n]").unwrap());
            t.write(
                "cdb.json",
                &format!(
                    "{last},\n{{\"directory\": \"{dir}\", \"file\": \"src/c.cpp\", \
                     \"command\": \"clang++ -std=c++17 -c src/c.cpp\"}}\n]\n"
                ),
            );
        }
        let plan = t.slip(&[&["plan", "--db", "cdb.json", "--store", "store"], options].concat());
        let plan = plan.value("plan").unwrap();
        let out = rename(&t, plan, &[&["--readonly", "src/dep"], only].concat());
        if only.is_empty() {
            assert_eq!(last_state(&out), Some("verified"), "{out:?}");
        }
        let world = if only.is_empty() {
            format!("world: {world}")
        } else {
            format!("world: {world}{}", t.path("src/c.cpp").display())
        };
        assert!(out.stdout.lines().any(|l| l == world), "{world}: {}", out.stdout);
        let said = out.stdout.lines().find(|l| l.starts_with("skipped include "));
        let said = said.unwrap_or_else(|| panic!("{}", out.stdout));
        assert!(said.ends_with(&format!(": {answer}")), "{said}");
        // `slip apply` says the same of the stored result, before it says
        // whether it writes it. Without the plan, or without the record of what
        // the run selected, it does not know (WP-710).
        let apply = |world: &str| {
            let result = out.id("result");
            let args = ["apply", "--result", &result, "--patch", "p.patch", "--store", "store"];
            let out = t.slip(&args);
            let said: Vec<_> = out.stdout.lines().filter(|l| l.starts_with("world: ")).collect();
            assert_eq!(said, [world], "{name}: {out:?}");
        };
        apply(&world);
        let gone = "world: not known; the store no longer has the run's plan or its selection";
        for dir in ["store/plans", "store/runs"] {
            let away = t.path("away");
            std::fs::rename(t.path(dir), &away).unwrap();
            std::fs::create_dir(t.path(dir)).unwrap();
            apply(gone);
            std::fs::remove_dir(t.path(dir)).unwrap();
            std::fs::rename(&away, t.path(dir)).unwrap();
        }
        apply(&world);
    }
}

/// WP-290: `slip apply` names `ownership pending <n>` as a cause only under
/// a namespace rule (`spec/edits.md` §10.5). The witness of
/// [`wp180_sf_e3_and_ne2_rename_witness_pending_names_cause_open_world`] with `a.cpp`'s
/// edits dropped: `not_verified` for `a.cpp` alone; `check` and `apply`
/// name no pending cause, and both print the limit line.
#[test]
fn wp290_apply_names_no_pending_cause_without_a_namespace_rule_open_world() {
    const CAUSE: &str = "ownership/skipped-group-reads-owned-macro, \
                         unsupported ownership/skipped-include-of-owned-file";
    let t = wp180_rename_f_tree("wp290-apply-cause", "", true);
    let plan = t.plan_with("store", &["--open-world"]);
    let ren = rename(&t, &plan, &["--readonly", "src/dep"]);
    assert_eq!(last_state(&ren), Some("verified"), "{ren:?}");
    let mut set = edit_set(&t, "store", &ren.id("edits"));
    let file_a = file_of(&set, &t, "src/a.cpp");
    set.edits.retain(|e| e.file != file_a);
    set.files.remove(file_a as usize);
    for e in &mut set.edits {
        if e.file > file_a {
            e.file -= 1;
        }
    }
    let chk = check_with(&t, &plan, &set, "stale.edts");
    assert_eq!(last_state(&chk), Some("not_verified"), "{chk:?}");
    assert!(!chk.stdout.contains("ownership pending"), "{}", chk.stdout);
    let limit = wp290_limit_line(&chk.stdout, CAUSE, "src/b.cpp");
    let app = t.slip(&["apply", "--result", &chk.id("result"), "--write", "--store", "store"]);
    assert_eq!(app.code(), Some(1), "{app:?}");
    assert_eq!(wp290_limit_line(&app.stdout, CAUSE, "src/b.cpp"), limit);
    assert!(
        app.stderr.contains("its state `not_verified` (") && app.stderr.contains("stale 1"),
        "{}",
        app.stderr
    );
    assert!(!app.stderr.contains("ownership"), "{}", app.stderr);
}

/// WP-180 limit (iii) option (c) — WA-E1 (`rename_f` with `-DDEP_NO_F=1`):
/// the pending cause of the skipped include (WP-242), which
/// without a namespace rule is the limit `open_configuration` since WP-290
/// (`state verified`, exit 0, the limit line naming the include), records
/// `verify.ownership.cmdline_skipped_groups` and per-site note naming
/// `dep/dep.h:1:1 (DEP_NO_F)`, and emits neither counter nor note on a clean
/// rename without cmdline-hidden read-only skipped groups.
#[test]
fn wp180_limit_iii_wa_e1_rename_cmdline_define_counts_and_notes_open_world() {
    let t = wp180_rename_f_tree("wp180-wa-e1-cmdline", "-DDEP_NO_F=1", false);
    let plan = t.plan_with("store", &["--open-world"]);
    let rep = t.path("report.json");
    let out = rename(&t, &plan, &["--readonly", "src/dep", "--report", rep.to_str().unwrap()]);
    // WP-290: without a namespace rule the pending cause is the limit
    // `open_configuration`, and the run is verified.
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(last_state(&out), Some("verified"), "{out:?}");
    assert!(!out.stdout.contains("ownership pending"), "{out:?}");
    wp290_limit_line(&out.stdout, SKIPPED_INCLUDE, "src/b.cpp");
    assert!(
        out.stdout.contains("note: verify.ownership.cmdline_skipped_groups 1 across 1 site(s)"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("note: cmdline skipped group at ")
            && out.stdout.contains("dep/dep.h:1:1 (DEP_NO_F) in 1 observer(s)"),
        "{}",
        out.stdout
    );
    let report = slip_model::json::parse(&std::fs::read(&rep).unwrap()).unwrap();
    let cs = report
        .get("agreement")
        .and_then(|a| a.get("cmdline_skipped"))
        .expect("agreement.cmdline_skipped");
    assert_eq!(cs.get("groups").and_then(slip_model::json::Value::as_u64), Some(1));
    assert_eq!(cs.get("sites").and_then(slip_model::json::Value::as_u64), Some(1));
    assert_eq!(
        report
            .get("ownership")
            .and_then(|o| o.get("counters"))
            .and_then(|c| c.get("verify.ownership.cmdline_skipped_groups"))
            .and_then(slip_model::json::Value::as_u64),
        Some(1)
    );

    // Control: clean rename with a read-only header that has no cmdline-skipped group.
    let c = Tree::new("wp180-wa-e1-clean");
    c.write("src/h.h", "#pragma once\nint f(int);\n");
    c.write("src/a.cpp", "#include \"h.h\"\nint f(int x) { return x + 1; }\n");
    c.write("src/dep/dep.h", "int dep_other();\n");
    c.write("src/b.cpp", "#include \"dep/dep.h\"\nint g() { return dep_other(); }\n");
    c.db(&["src/a.cpp", "src/b.cpp"]);
    let cplan = c.plan_with("store", &["--open-world"]);
    let crep = c.path("report.json");
    let cout = rename(&c, &cplan, &["--readonly", "src/dep", "--report", crep.to_str().unwrap()]);
    assert_eq!(cout.code(), Some(0), "{cout:?}");
    assert_eq!(last_state(&cout), Some("verified"), "{cout:?}");
    assert!(!cout.stdout.contains("cmdline"), "{}", cout.stdout);
    let creport = slip_model::json::parse(&std::fs::read(&crep).unwrap()).unwrap();
    assert!(creport.get("agreement").and_then(|a| a.get("cmdline_skipped")).is_none());
    assert!(
        creport
            .get("ownership")
            .and_then(|o| o.get("counters"))
            .and_then(|x| x.get("verify.ownership.cmdline_skipped_groups"))
            .is_none()
    );
}

/// `spec/landed/verify/WP-242.md`: `slip rename` and `slip check` name the
/// skipped `#include` of an owned file in a read-only one, its place, its
/// target and its readers (through `transform/report.rs::details`), and stay
/// verified, as the limit `open_configuration` bars nothing under a rename
/// rule. `dep/dep.h`'s `#if __cplusplus < 201103L` group reads no macro of
/// the command line. In the closed world both only list it.
#[test]
fn rename_and_check_name_the_skipped_include_of_an_owned_file() {
    name_the_skipped_include("skipped-include-named", &["--open-world"]);
    name_the_skipped_include("skipped-include-named-closed", &[]);
}

/// [`rename_and_check_name_the_skipped_include_of_an_owned_file`] of the
/// plan that `slip plan` writes with `options`.
fn name_the_skipped_include(name: &str, options: &[&str]) {
    let t = wp180_rename_f_tree(name, "", false);
    let open = !options.is_empty();
    let answer = if open { "limit open_configuration" } else { "closed world" };
    t.write(
        "src/dep/dep.h",
        "#if __cplusplus < 201103L\n#include \"../h.h\"\ninline int dep_call() { return f(1); }\n\
         #endif\nint dep_other();\n",
    );
    let line = |out: &str| {
        let at = |rel: &str| t.root.join(rel).display().to_string();
        let want = format!(
            "skipped include \"../h.h\" at {}:2:1 names owned {} in 1 observer(s) (first {}): \
             {answer}",
            at("src/dep/dep.h"),
            at("src/h.h"),
            at("src/b.cpp"),
        );
        assert!(out.lines().any(|l| l == want), "{want}\n{out}");
        let count = "closed world: 1 place(s) rest on the declaration";
        assert_eq!(out.lines().any(|l| l == count), !open, "{out}");
    };
    let plan = t.plan_with("store", options);
    let rep = t.path("report.json");
    let out = rename(&t, &plan, &["--readonly", "src/dep", "--report", rep.to_str().unwrap()]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(last_state(&out), Some("verified"), "{out:?}");
    line(&out.stdout);
    if open {
        wp290_limit_line(&out.stdout, SKIPPED_INCLUDE, "src/b.cpp");
    } else {
        assert!(!out.stdout.contains("limit open_configuration at "), "{}", out.stdout);
    }
    assert!(!out.stdout.contains("cmdline"), "{}", out.stdout);
    assert!(!out.stdout.contains("ownership pending"), "{}", out.stdout);
    let report = slip_model::json::parse(&std::fs::read(&rep).unwrap()).unwrap();
    assert_eq!(
        report
            .get("ownership")
            .and_then(|o| o.get("counters"))
            .and_then(|c| c.get("verify.ownership.skipped_includes"))
            .and_then(slip_model::json::Value::as_u64),
        Some(1)
    );

    let check = t.slip(&[
        "check",
        "--plan",
        &plan,
        "--round",
        "1",
        "--edits",
        &out.id("edits"),
        "--store",
        "store",
    ]);
    assert_eq!(check.code(), Some(0), "{check:?}");
    assert_eq!(last_state(&check), Some("verified"), "{check:?}");
    line(&check.stdout);
    assert_eq!(check.id("result"), out.id("result"), "{check:?}");
}

/// WP-247 re-check 247c N4: `slip rename` and `slip check` print the
/// `verify.ownership.cmdline_once_guard_skips` note (through
/// `transform/report.rs::details`, as they print the skipped includes), and
/// stay verified. Read-only `dep/o.h` has its `#pragma once` under `#if
/// defined(CMD_ONCE)`; `dep/dep.h` includes it twice; `b.cpp` is built
/// `-DCMD_ONCE`: the second inclusion is a once skip Kiln marks
/// `CMDLINE`, counted 1 (limit (iii)), not pending.
#[test]
fn wp247_rename_and_check_print_the_cmdline_once_guard_note() {
    const NOTE: &str = "note: verify.ownership.cmdline_once_guard_skips 1 (guard or once ";
    let t = wp180_rename_f_tree("wp247-cmdline-once-note", "-DCMD_ONCE", false);
    t.write("src/dep/dep.h", "#include \"o.h\"\n#include \"o.h\"\nint dep_other();\n");
    t.write("src/dep/o.h", "#if defined(CMD_ONCE)\n#pragma once\n#endif\nint dep_o();\n");
    let plan = t.plan("store");
    let rep = t.path("report.json");
    let out = rename(&t, &plan, &["--readonly", "src/dep", "--report", rep.to_str().unwrap()]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(last_state(&out), Some("verified"), "{out:?}");
    assert!(out.stdout.lines().any(|l| l.starts_with(NOTE)), "{}", out.stdout);
    assert!(!out.stdout.contains("ownership pending"), "{}", out.stdout);
    let report = slip_model::json::parse(&std::fs::read(&rep).unwrap()).unwrap();
    assert_eq!(
        report
            .get("ownership")
            .and_then(|o| o.get("counters"))
            .and_then(|c| c.get("verify.ownership.cmdline_once_guard_skips"))
            .and_then(slip_model::json::Value::as_u64),
        Some(1)
    );

    let check = t.slip(&[
        "check",
        "--plan",
        &plan,
        "--round",
        "1",
        "--edits",
        &out.id("edits"),
        "--store",
        "store",
    ]);
    assert_eq!(check.code(), Some(0), "{check:?}");
    assert_eq!(last_state(&check), Some("verified"), "{check:?}");
    assert!(check.stdout.lines().any(|l| l.starts_with(NOTE)), "{}", check.stdout);
    assert_eq!(check.id("result"), out.id("result"), "{check:?}");
}

/// WP-180 re-check e N-E2: stderr refusal names its concrete cause across
/// non-permitted states (`residue`, `partial selection`, and `not_verified`
/// `mismatch`/`not_parsed`/`stale`) for both `slip rename --write` and
/// `slip apply --write`.
#[allow(clippy::too_many_lines, reason = "checks 4 N-E2 refusal cause paths end to end")]
#[test]
fn wp180_ne2_refusal_names_cause_across_paths() {
    // 1. Residue (`verified_with_residue` without `--allow-residue`): a
    // dependent name no instantiation decides is residue `dependent`. (A
    // dependent name every instantiation binds to the subject is edited and
    // verified since WP-294, so it no longer gives a refused state.)
    let res_tree = Tree::new("ne2-residue");
    res_tree.write(
        "src/main.cpp",
        "namespace m { struct A { int h() { return 1; } }; }\ntemplate <class T> int call(T t) { \
         return t.h(); }\nint u() { return m::A().h(); }\n",
    );
    res_tree.db(&["src/main.cpp"]);
    let res_plan = res_tree.plan("store");
    let out = res_tree.slip(&[
        "rename", "--plan", &res_plan, "--from", "m::A::h", "--to", "k", "--owned", "src",
        "--store", "store", "--write",
    ]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.stderr.contains("its state `verified_with_residue` (residue "), "{}", out.stderr);
    // Dependent-leave produces `not_verified` with `not_parsed 1`.
    let dep_tree = dependent_tree("ne2-leave");
    let out_leave = rename_dependent(&dep_tree, &["--dependent", "leave", "--write"]);
    assert_eq!(out_leave.code(), Some(1), "{out_leave:?}");
    assert!(
        out_leave
            .stderr
            .contains("its state `not_verified` (not_parsed 1) does not permit `--write`"),
        "{}",
        out_leave.stderr
    );
    let rid = out_leave.id("result");
    let app = dep_tree.slip(&["apply", "--result", &rid, "--write", "--store", "store"]);
    assert_eq!(app.code(), Some(1), "{app:?}");
    assert!(
        app.stderr.contains("its state `not_verified` (not_parsed 1) does not permit `--write`"),
        "{}",
        app.stderr
    );

    // 2. Partial selection (`--only a.cpp` leaves `b.cpp` as `not_compiled` residue too):
    // without `--allow-residue` names both `residue 1, partial selection`; with
    // `--allow-residue` names `partial selection` alone.
    let partial_tree = Tree::three_files("ne2-partial");
    let partial_plan = partial_tree.plan("store");
    let partial_out = rename(&partial_tree, &partial_plan, &["--only", "a.cpp", "--write"]);
    assert_eq!(partial_out.code(), Some(1), "{partial_out:?}");
    assert!(
        partial_out.stderr.contains(
            "its state `verified_with_residue` (residue 1, partial selection) does not permit `--write`"
        ),
        "{}",
        partial_out.stderr
    );
    let partial_rid = partial_out.id("result");
    let partial_app = partial_tree.slip(&[
        "apply",
        "--result",
        &partial_rid,
        "--write",
        "--allow-residue",
        "--store",
        "store",
    ]);
    assert_eq!(partial_app.code(), Some(1), "{partial_app:?}");
    assert!(
        partial_app.stderr.contains(
            "its state `verified_with_residue` (partial selection) does not permit `--write`"
        ),
        "{}",
        partial_app.stderr
    );

    // 3. `refused` (`edit set refused` — read-only code calls owned `f` without `-DDEP_NO_F`).
    let refused_tree = wp180_rename_f_tree("ne2-refused", "", false);
    let refused_plan = refused_tree.plan("store");
    let refused_out = rename(&refused_tree, &refused_plan, &["--readonly", "src/dep", "--write"]);
    assert_eq!(refused_out.code(), Some(1), "{refused_out:?}");
    assert!(
        refused_out
            .stderr
            .contains("its state `refused` (edit set refused) does not permit `--write`"),
        "{}",
        refused_out.stderr
    );

    // 4. `not_verified` from `stale 1` (checked edit set drops a.cpp's edits so a.cpp stays stale).
    let stale_tree = Tree::three_files("ne2-stale");
    let stale_plan = stale_tree.plan("store");
    let stale_ren = rename(&stale_tree, &stale_plan, &[]);
    let mut set = edit_set(&stale_tree, "store", &stale_ren.id("edits"));
    let file_a = file_of(&set, &stale_tree, "src/a.cpp");
    set.edits.retain(|e| e.file != file_a);
    set.files.remove(file_a as usize);
    for e in &mut set.edits {
        if e.file > file_a {
            e.file -= 1;
        }
    }
    let chk = check_with(&stale_tree, &stale_plan, &set, "stale.edts");
    let stale_rid = chk.id("result");
    let stale_app =
        stale_tree.slip(&["apply", "--result", &stale_rid, "--write", "--store", "store"]);
    assert_eq!(stale_app.code(), Some(1), "{stale_app:?}");
    assert!(
        stale_app.stderr.contains("its state `not_verified` (")
            && stale_app.stderr.contains("stale 1")
            && stale_app.stderr.contains("does not permit `--write`"),
        "{}",
        stale_app.stderr
    );
}

const CTOR_DEP_MATH_H: &str =
    "namespace ns {\ninline unsigned compute_ceil(unsigned n) { return n + 1; }\n}\n";
const CTOR_DEP_SET_H: &str = "#include \"math.h\"\n\
                 namespace ns {\n\
                 template <class T>\n\
                 class Holder {\n\
                   unsigned cap;\n\
                 public:\n\
                   explicit Holder(T n) : cap(compute_ceil(n)) {}\n\
                   unsigned get() const { return cap; }\n\
                 };\n\
                 }\n";

// Class-template constructor calling a renamed function unqualified with a
// dependent argument: default (`offer`) edits the dependent call so every
// post-image parses cleanly; `--dependent leave` leaves it as residue
// `dependent` and reports `not_parsed at residue` once per site across all
// failing commands.
#[test]
fn s9_4_class_template_ctor_unqualified_dependent_call() {
    let t = Tree::new("ctor-dep-instantiated");
    t.write("src/math.h", CTOR_DEP_MATH_H);
    t.write("src/set.h", CTOR_DEP_SET_H);
    t.write(
        "src/a.cpp",
        "#include \"set.h\"\nunsigned use_a() { ns::Holder<unsigned> h(4u); return h.get(); }\n",
    );
    t.write(
        "src/b.cpp",
        "#include \"set.h\"\nunsigned use_b() { ns::Holder<unsigned short> h(8); return h.get(); }\n",
    );
    t.db(&["src/a.cpp", "src/b.cpp"]);
    let plan = t.plan("store");

    let run = |extra: &[&str]| {
        let mut args = vec![
            "rename",
            "--plan",
            &plan,
            "--from",
            "ns::compute_ceil",
            "--to",
            "ceil_pow2",
            "--owned",
            "src",
            "--store",
            "store",
            "--relative-to",
            ".",
        ];
        args.extend_from_slice(extra);
        t.slip(&args)
    };

    // The dependent name is a declared token, and its holder (the
    // constructor's pattern) is compared with the name mapped: verified in
    // both observers (`spec/digest.md` §8.2, WP-294).
    let offered = run(&[]);
    assert!(offered.has_line("edit 2 in 2 file(s);"), "{offered:?}");
    assert!(offered.has_line("residue: dependent 0,"), "{offered:?}");
    assert!(
        offered.has_line("verify: verified 2, unchanged 0, mismatch 0, not_parsed 0,"),
        "{offered:?}"
    );
    assert!(offered.has_line("state verified"), "{offered:?}");
    assert!(!offered.has_line("not_parsed at residue"), "{offered:?}");
    // Both observers instantiate the constructor: no token without rows.
    assert!(!offered.stdout.contains("token without rows"), "{offered:?}");

    let left = run(&["--dependent", "leave"]);
    assert_eq!(left.code(), Some(1), "{left:?}");
    assert!(left.has_line("edit 1 in 1 file(s);"), "{left:?}");
    assert!(left.has_line("residue: dependent 1,"), "{left:?}");
    assert!(left.has_line("residue dependent: src/set.h:7:28"), "{left:?}");
    assert!(
        left.has_line("verify: verified 0, unchanged 0, mismatch 0, not_parsed 2,"),
        "{left:?}"
    );
    let at_res: Vec<&str> =
        left.stdout.lines().filter(|l| l.starts_with("not_parsed at residue ")).collect();
    assert_eq!(
        at_res,
        vec!["not_parsed at residue dependent: src/set.h:7:28 (2 command(s); --dependent offer)"],
        "{left:?}"
    );
}

// Uninstantiated class-template constructor calling a renamed function
// unqualified with a dependent argument: §9.4 row 1 edits it by default
// (`offer`) without instantiation rows; `--dependent leave` leaves it as
// residue `dependent`.
#[test]
fn s9_4_row1_class_template_ctor_uninstantiated_dependent_call() {
    let u = Tree::new("ctor-dep-uninstantiated");
    u.write("src/math.h", CTOR_DEP_MATH_H);
    u.write("src/set.h", CTOR_DEP_SET_H);
    u.write(
        "src/direct.cpp",
        "#include \"set.h\"\nunsigned use_direct() { return ns::compute_ceil(3u); }\n",
    );
    u.db(&["src/direct.cpp"]);
    let uplan = u.plan("store");
    let run = |extra: &[&str]| {
        let mut args = vec![
            "rename",
            "--plan",
            &uplan,
            "--from",
            "ns::compute_ceil",
            "--to",
            "ceil_pow2",
            "--owned",
            "src",
            "--store",
            "store",
            "--relative-to",
            ".",
        ];
        args.extend_from_slice(extra);
        u.slip(&args)
    };

    let u_offered = run(&[]);
    assert!(u_offered.has_line("edit 3 in 3 file(s);"), "{u_offered:?}");
    assert!(
        u_offered.has_line("verify: verified 1, unchanged 0, mismatch 0, not_parsed 0,"),
        "{u_offered:?}"
    );
    assert!(!u_offered.has_line("instances:"), "{u_offered:?}");
    // No observer of the run instantiates the constructor (WP-294, the
    // WP-154 §6.7 ruling): the edit is written, and the token is residue
    // `not_instantiated`, listed at the edit's site; the state is
    // `verified_with_residue` and the exit status is a mention's.
    assert!(
        u_offered.has_line("residue: dependent 1 (not_instantiated 1), not_compiled 0,"),
        "{u_offered:?}"
    );
    assert!(
        u_offered.has_line("residue dependent: src/set.h:7:28 (not_instantiated)"),
        "{u_offered:?}"
    );
    assert!(u_offered.has_line("state verified_with_residue"), "{u_offered:?}");
    assert!(
        u_offered.has_line("dependent tokens: compared mapped 1, not instantiated 1 ("),
        "{u_offered:?}"
    );
    let listed: Vec<&str> = u_offered
        .stdout
        .lines()
        .filter(|l| l.starts_with("token not instantiated: #0 in "))
        .collect();
    assert!(listed.len() == 1 && listed[0].ends_with("src/direct.cpp"), "{u_offered:?}");
    assert_eq!(u_offered.code(), Some(0), "{u_offered:?}");

    let u_left = run(&["--dependent", "leave"]);
    assert!(u_left.has_line("edit 2 in 2 file(s);"), "{u_left:?}");
    assert!(u_left.has_line("residue dependent: src/set.h:7:28"), "{u_left:?}");
}

// WP-294 cover (WP-154 §6.7): an observer that instantiates nothing at the
// edited dependent name (`direct.cpp`) is covered by another observer of
// the run (`a.cpp`) that vouches the same copy of the constructor's
// pattern (the same unit key, digest and ordinal): verified, no residue.
// Mutants: the run's fold reads no `token_homes` (the token is
// `not_instantiated`), or the walk records no home (the same).
#[test]
fn wp294_another_observer_covers_an_observer_without_rows() {
    let t = Tree::new("ctor-dep-mixed");
    t.write("src/math.h", CTOR_DEP_MATH_H);
    t.write("src/set.h", CTOR_DEP_SET_H);
    t.write(
        "src/a.cpp",
        "#include \"set.h\"\nunsigned use_a() { ns::Holder<unsigned> h(4u); return h.get(); }\n",
    );
    t.write(
        "src/direct.cpp",
        "#include \"set.h\"\nunsigned use_direct() { return ns::compute_ceil(3u); }\n",
    );
    t.db(&["src/a.cpp", "src/direct.cpp"]);
    let plan = t.plan("store");
    let out = t.slip(&[
        "rename",
        "--plan",
        &plan,
        "--from",
        "ns::compute_ceil",
        "--to",
        "ceil_pow2",
        "--owned",
        "src",
        "--store",
        "store",
        "--relative-to",
        ".",
    ]);
    assert!(out.has_line("verify: verified 2, unchanged 0, mismatch 0, not_parsed 0,"), "{out:?}");
    assert!(out.stdout.contains("\nstate verified\n"), "{out:?}");
    assert!(out.has_line("residue: dependent 0, not_compiled 0,"), "{out:?}");
    assert!(
        out.stdout.lines().any(|l| l == "dependent tokens: compared mapped 1, not instantiated 0"),
        "{out:?}"
    );
    assert!(!out.has_line("token not instantiated:"), "{out:?}");
    assert_eq!(out.code(), Some(0), "{out:?}");
}

/// The shapes of WP-294's first review (WP-139's second review, §1.2): a
/// dependent name no observer of the run instantiates. Each run writes the
/// edit and lists the token as residue `not_instantiated`, never
/// `verified`: a class added later (`q::Big` with its own `k`) can make the
/// name bind elsewhere.
const WP294_NOT_INSTANTIATED_A: &str = "namespace n {\nstruct A {};\nint f(A) { return 1; }\n\
template <class T> int call(T t) {\n  if constexpr (sizeof(T) > 100) return f(t);\n  else return 0;\n}\n}\n";
const WP294_NOT_INSTANTIATED_B: &str = "namespace n {\nstruct A {};\nint f(A) { return 1; }\n\
template <class T> int call(T t, int d = f(T())) { return d; }\n}\n";
const WP294_NOT_INSTANTIATED_C: &str = "namespace n {\nstruct A {};\nint f(A) { return 1; }\n\
template <class T> int call(T t) {\n#ifdef B_SIDE\n  return f(t);\n#else\n  return 0;\n#endif\n}\n}\n";

/// Renames `n::f` to `k` over `units` of `t` (owned `src`), with `extra`.
fn wp294_rename_f(t: &Tree, units: &[&str], extra: &[&str]) -> Out {
    t.db(units);
    let plan = t.plan("store");
    let mut args = vec![
        "rename",
        "--plan",
        &plan,
        "--from",
        "n::f",
        "--to",
        "k",
        "--owned",
        "src",
        "--store",
        "store",
        "--relative-to",
        ".",
    ];
    args.extend_from_slice(extra);
    t.slip(&args)
}

/// The residue lines of a token no observer instantiates, at `site`, in
/// the observers `mains` (WP-294).
fn assert_not_instantiated(out: &Out, site: &str, mains: &[&str]) {
    assert!(out.has_line("residue: dependent 1 (not_instantiated 1), not_compiled 0,"), "{out:?}");
    assert!(out.has_line(&format!("residue dependent: {site} (not_instantiated)")), "{out:?}");
    assert!(out.has_line("state verified_with_residue"), "{out:?}");
    let listed: Vec<&str> =
        out.stdout.lines().filter(|l| l.starts_with("token not instantiated: #0 in ")).collect();
    assert_eq!(listed.len(), mains.len(), "{out:?}");
    for (l, m) in listed.iter().zip(mains) {
        assert!(l.ends_with(m), "{out:?}");
    }
    assert_eq!(out.code(), Some(0), "{out:?}");
}

// Read the published RSLT, independently of the text report. The two
// WP-294 review cases exercise each side of the same-copy cover check.
fn assert_token_summaries(t: &Tree, out: &Out, expected: &[[u64; 5]]) {
    let id = out.id("result");
    let bytes = std::fs::read(t.path("store").join("results").join(format!("{id}.rslt"))).unwrap();
    let result = TransformResult::from_bytes(&bytes).unwrap();
    let tokens = expected
        .iter()
        .map(|&[token, read, vouched, covered, not_instantiated]| TokenSummary {
            token,
            read,
            vouched,
            covered,
            not_instantiated,
            outcome_only: 0,
            reason: String::new(),
        })
        .collect();
    assert_eq!(result.tokens, Tokens { tokens, failed: vec![] });
}

// (a) A discarded `if constexpr` branch: `call<n::A>` keeps only `return
// 0`, so the name has no row. Written with `--write` and no
// `--allow-residue`: the residue is a label. Mutants: the run's cover
// check counts an entry with no row as vouched (state `verified`);
// `permits` reads the label as residue (nothing written, status 1);
// `status_of` exits 1 on it.
#[test]
fn wp294_discarded_if_constexpr_branch_is_not_instantiated() {
    let t = Tree::new("wp294-na-a");
    t.write("src/t.h", WP294_NOT_INSTANTIATED_A);
    t.write("src/a.cpp", "#include \"t.h\"\nint w() { return n::call(n::A()); }\n");
    let out = wp294_rename_f(&t, &["src/a.cpp"], &["--write"]);
    assert_not_instantiated(&out, "src/t.h:5:41", &["src/a.cpp"]);
    assert_token_summaries(&t, &out, &[[0, 1, 0, 0, 1]]);
    assert!(out.has_line("written 1 file(s)"), "{out:?}");
    assert!(t.read("src/t.h").contains("return k(t);"), "{out:?}");
}

// (b) A default argument no call uses: `n::call(n::A(), 3)` instantiates
// no default argument. Mutant: residue `not_instantiated` not added at
// its call site in `check` (state `verified`).
#[test]
fn wp294_unused_default_argument_is_not_instantiated() {
    let t = Tree::new("wp294-na-b");
    t.write("src/t.h", WP294_NOT_INSTANTIATED_B);
    t.write("src/a.cpp", "#include \"t.h\"\nint w() { return n::call(n::A(), 3); }\n");
    let out = wp294_rename_f(&t, &["src/a.cpp"], &[]);
    assert_not_instantiated(&out, "src/t.h:4:42", &["src/a.cpp"]);
}

// (c) A branch only an observer that instantiates nothing sees: `b.cpp`
// defines `B_SIDE` and calls nothing; `a.cpp` calls `call` and sees
// `return 0`. Mutant: the cover check does not exclude the observer
// itself (no other observer vouches either way: the run's fold reading no
// `token_homes` is the mutant that fails it, state `verified`).
#[test]
fn wp294_branch_only_a_non_instantiating_observer_sees_is_not_instantiated() {
    let t = Tree::new("wp294-na-c");
    t.write("src/t.h", WP294_NOT_INSTANTIATED_C);
    t.write("src/a.cpp", "#include \"t.h\"\nint w() { return n::call(n::A()); }\n");
    t.write("src/b.cpp", "#define B_SIDE\n#include \"t.h\"\nint v() { return 0; }\n");
    let out = wp294_rename_f(&t, &["src/a.cpp", "src/b.cpp"], &[]);
    assert_not_instantiated(&out, "src/t.h:6:10", &["src/b.cpp"]);
}

// Another observer's evidence covers only the same copy (WP-154 §6.7:
// the same key, digest and ordinal): `a.cpp` instantiates `call<n::A>`
// and vouches its copy of the pattern; `b.cpp` reads a different copy
// (`extra` is 2) and instantiates nothing. Its entry is not covered.
// Mutant: the cover check compares homes by key alone (state
// `verified`).
#[test]
fn wp294_another_observers_different_copy_is_not_covered() {
    let t = Tree::new("wp294-na-copy");
    t.write(
        "src/t.h",
        "namespace n {\nstruct A {};\nint f(A) { return 1; }\n\
template <class T> int call(T t) {\n#ifdef B_SIDE\n  int extra = 2;\n#else\n  int extra = 1;\n#endif\n\
  return f(t) + extra;\n}\n}\n",
    );
    t.write("src/a.cpp", "#include \"t.h\"\nint w() { return n::call(n::A()); }\n");
    t.write("src/b.cpp", "#define B_SIDE\n#include \"t.h\"\nint v() { return 0; }\n");
    let out = wp294_rename_f(&t, &["src/a.cpp", "src/b.cpp"], &[]);
    assert_not_instantiated(&out, "src/t.h:10:8", &["src/b.cpp"]);
}

// Only a `verified` observer's rows vouch (WP-154 §6.7): the same copy
// in both observers, but the set given to `check` also changes `n::f`'s
// body, so `a.cpp`, whose rows are at the token, is `mismatch` (and so is
// `b.cpp`). `b.cpp`'s entry is not covered. Mutants: the run's fold reads
// every observer as `verified` (`b.cpp` covered, no line); the second
// parse of the post-image (step 6, locating the findings) given no token
// (its digests differ from step 1's: both `unverifiable`).
#[test]
fn wp294_a_mismatching_observer_covers_nothing() {
    let t = Tree::new("wp294-na-mismatch");
    let header = "namespace n {\nstruct A {};\nint f(A) { return 1; }\n\
template <class T> int call(T t) {\n  return f(t) + 1;\n}\n}\n";
    t.write("src/t.h", header);
    t.write("src/a.cpp", "#include \"t.h\"\nint w() { return n::call(n::A()); }\n");
    t.write("src/b.cpp", "#include \"t.h\"\nint v() { return 0; }\n");
    t.db(&["src/a.cpp", "src/b.cpp"]);
    let plan = t.plan("store");
    let out = t.slip(&[
        "rename", "--plan", &plan, "--from", "n::f", "--to", "k", "--owned", "src", "--store",
        "store",
    ]);
    assert!(out.stdout.contains("\nstate verified\n"), "{out:?}");
    let mut set = edit_set(&t, "store", &out.id("edits"));
    let mut wrong = set.edits[0].clone();
    let at = u64::try_from(header.find("return 1;").unwrap() + "return ".len()).unwrap();
    wrong.lo = at;
    wrong.hi = at + 1;
    wrong.pieces = vec![Piece::Literal(b"2".to_vec())];
    set.edits.push(wrong);
    set.edits.sort_by_key(|e| (e.file, e.lo));
    let out = check_with(&t, &plan, &set, "wrong.edts");
    // Both observers `mismatch`, not `unverifiable`: the second parse that
    // locates the findings is given the tokens too.
    assert!(out.has_line("verify: verified 0, unchanged 0, mismatch 2,"), "{out:?}");
    assert!(out.stdout.lines().any(|l| l == "state not_verified"), "{out:?}");
    let listed: Vec<&str> =
        out.stdout.lines().filter(|l| l.starts_with("token not instantiated: #0 in ")).collect();
    assert!(listed.len() == 1 && listed[0].ends_with("src/b.cpp"), "{out:?}");
    assert_token_summaries(&t, &out, &[[0, 2, 1, 0, 1]]);
}

// The control of the case above: the same copy in both observers (no
// `#ifdef`), so `a.cpp`'s rows cover `b.cpp`'s entry: verified.
#[test]
fn wp294_another_observers_same_copy_is_covered() {
    let t = Tree::new("wp294-na-same");
    t.write(
        "src/t.h",
        "namespace n {\nstruct A {};\nint f(A) { return 1; }\n\
template <class T> int call(T t) {\n  return f(t) + 1;\n}\n}\n",
    );
    t.write("src/a.cpp", "#include \"t.h\"\nint w() { return n::call(n::A()); }\n");
    t.write("src/b.cpp", "#include \"t.h\"\nint v() { return 0; }\n");
    let out = wp294_rename_f(&t, &["src/a.cpp", "src/b.cpp"], &[]);
    assert!(out.stdout.contains("\nstate verified\n"), "{out:?}");
    assert!(
        out.stdout.lines().any(|l| l == "dependent tokens: compared mapped 1, not instantiated 0"),
        "{out:?}"
    );
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_token_summaries(&t, &out, &[[0, 2, 1, 1, 0]]);
}

// §8.5 records every compared token in declaration order. An observer
// can vouch for the first call while leaving the second uninstantiated.
#[test]
fn wp294_result_distinguishes_two_tokens_of_one_rename() {
    let t = Tree::new("wp294-two-tokens");
    t.write(
        "src/a.cpp",
        "namespace n {
struct A {};
int f(A) { return 1; }
template<class T> int call(T t) { return f(t); }
template<class T> int unused(T t) { return f(t); }
}
int w() { return n::call(n::A()); }
",
    );
    let out = wp294_rename_f(&t, &["src/a.cpp"], &[]);
    assert!(out.has_line("state verified_with_residue"), "{out:?}");
    assert_token_summaries(&t, &out, &[[0, 1, 1, 0, 0], [1, 1, 0, 0, 1]]);
}

// WP-294: the image form reads the tokens too. The rename's declared
// changes given to `slip verify` with the written tree as the post image
// (the tree form's walk, not the overlay's): the constructor patterns are
// compared with the name mapped, and the run verifies. Mutant "the tree
// form's walk is given no token" (at its call site in the verify job):
// both observers `mismatch`.
#[test]
fn wp294_tree_image_verify_reads_the_tokens() {
    let t = Tree::new("ctor-dep-tree");
    t.write("src/math.h", CTOR_DEP_MATH_H);
    t.write("src/set.h", CTOR_DEP_SET_H);
    t.write(
        "src/a.cpp",
        "#include \"set.h\"\nunsigned use_a() { ns::Holder<unsigned> h(4u); return h.get(); }\n",
    );
    t.write(
        "src/b.cpp",
        "#include \"set.h\"\nunsigned use_b() { ns::Holder<unsigned short> h(8); return h.get(); }\n",
    );
    t.db(&["src/a.cpp", "src/b.cpp"]);
    // `parse` maps round 0, the pre image `slip verify` compares against.
    let parsed = t.slip(&["parse", "--db", "cdb.json", "--store", "store"]);
    assert_eq!(parsed.code(), Some(0), "{parsed:?}");
    let plan = parsed.value("plan").unwrap().to_owned();
    let out = t.slip(&[
        "rename",
        "--plan",
        &plan,
        "--from",
        "ns::compute_ceil",
        "--to",
        "ceil_pow2",
        "--owned",
        "src",
        "--store",
        "store",
        "--relative-to",
        ".",
    ]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let declared = t.path(&format!("store/declared/{}.decl", out.id("declared")));
    let declared = declared.to_str().unwrap().to_owned();
    let before = t.snapshot();
    let apply = t.slip(&["apply", "--result", &out.id("result"), "--write", "--store", "store"]);
    assert_eq!(apply.code(), Some(0), "{apply:?}");
    // The written tree becomes the post image; the root goes back.
    for (rel, text) in t.snapshot() {
        t.write(&format!("post/{}", rel.strip_prefix("src/").unwrap()), &text);
    }
    assert_ne!(t.read("post/set.h"), CTOR_DEP_SET_H);
    for (rel, text) in &before {
        t.write(rel, text);
    }
    let root = t.path("src").to_str().unwrap().to_owned();
    let post = t.path("post").to_str().unwrap().to_owned();
    let v = t.slip(&[
        "verify",
        "--plan",
        &plan,
        "--store",
        "store",
        "--declared",
        &declared,
        "--root",
        &root,
        "--post",
        &post,
    ]);
    assert_eq!(v.code(), Some(0), "{v:?}");
    assert!(v.has_line("observer verified 2"), "{v:?}");
}

// Row 1 in an observer that does not instantiate `t` (replace) and row 2 in
// one whose instantiation selects `q::f` by argument-dependent lookup (keep):
// the site must not be edited (`spec/edits.md` §5.4: `contested`).
#[test]
fn s9_4_row1_replace_meets_row2_keep_across_observers() {
    let t = Tree::new("row1-vs-row2");
    t.write(
        "src/h.h",
        "#pragma once\nnamespace n {\nvoid f(int);\ntemplate <class T> void t(T x) { f(x); }\n}\n",
    );
    t.write(
        "src/q.h",
        "#pragma once\nnamespace q { struct Q { operator int() const { return 0; } }; void f(Q); }\n",
    );
    t.write("src/b.cpp", "#include \"h.h\"\nvoid ub() { n::f(3); }\n");
    t.write("src/c.cpp", "#include \"h.h\"\n#include \"q.h\"\nvoid uc() { n::t(q::Q()); }\n");
    t.db(&["src/b.cpp", "src/c.cpp"]);
    let plan = t.plan("store");
    let r = t.slip(&[
        "rename",
        "--plan",
        &plan,
        "--from",
        "n::f",
        "--to",
        "g",
        "--owned",
        "src",
        "--store",
        "store",
        "--relative-to",
        ".",
        "--patch",
        "p.diff",
    ]);
    let patch = std::fs::read_to_string(t.path("p.diff")).unwrap_or_default();
    assert!(
        !patch.contains("{ g(x); }"),
        "the dependent call in src/h.h must not be edited when one observer binds q::f: {r:?}\n{patch}"
    );
}

// Two residue tokens on one line: the first error is on the second one; the
// report must name that token's column, not the first one's.
#[test]
fn not_parsed_at_residue_names_the_failing_token_on_a_shared_line() {
    let t = Tree::new("two-on-a-line");
    t.write("src/h.h", "#pragma once\nnamespace n { struct S { void f(); }; void f(S); }\n");
    t.write(
        "src/a.cpp",
        "#include \"h.h\"\nnamespace n { template <class T> void t(T x) { x.f(); f(x); } void u() { t(S()); } }\n",
    );
    t.db(&["src/a.cpp"]);
    let plan = t.plan("store");
    let r = t.slip(&[
        "rename",
        "--plan",
        &plan,
        "--from",
        "n::f",
        "--to",
        "g",
        "--kind",
        "function",
        "--dependent",
        "leave",
        "--owned",
        "src",
        "--store",
        "store",
        "--relative-to",
        ".",
    ]);
    let lines: Vec<&str> =
        r.stdout.lines().filter(|l| l.starts_with("not_parsed at residue ")).collect();
    assert_eq!(
        lines,
        vec!["not_parsed at residue dependent: src/a.cpp:2:55 (1 command(s); --dependent offer)"],
        "{r:?}"
    );
}

// A non-ASCII comment before the residue token on its line: matching by
// Kiln's structured byte offset and reporting byte columns must agree.
#[test]
fn not_parsed_at_residue_after_non_ascii_on_the_line() {
    let t = Tree::new("non-ascii");
    t.write("src/h.h", "#pragma once\nnamespace n { struct S {}; void f(S); }\n");
    t.write(
        "src/a.cpp",
        "#include \"h.h\"\nnamespace n { template <class T> void t(T x) { /* éé */ f(x); } void u() { t(S()); } }\n",
    );
    t.db(&["src/a.cpp"]);
    let plan = t.plan("store");
    let r = t.slip(&[
        "rename",
        "--plan",
        &plan,
        "--from",
        "n::f",
        "--to",
        "g",
        "--kind",
        "function",
        "--dependent",
        "leave",
        "--owned",
        "src",
        "--store",
        "store",
        "--relative-to",
        ".",
    ]);
    let lines: Vec<&str> =
        r.stdout.lines().filter(|l| l.starts_with("not_parsed at residue ")).collect();
    assert_eq!(
        lines,
        vec!["not_parsed at residue dependent: src/a.cpp:2:59 (1 command(s); --dependent offer)"],
        "{r:?}"
    );
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

/// WP-284: a tree whose rename of `make` leaves `a.cpp` by outcome
/// (`spec/verify.md` §7.4): `make` is a template argument of a type whose
/// base's default argument calls a constexpr function template, and the
/// substitution of that default leaves Kiln's account open
/// (`derived_indeterminate`, waived). With `windows`, `b.cpp` declares
/// `make` and calls it only under `#ifdef _WIN32`: residue `not_compiled`.
fn by_outcome_tree(name: &str, windows: bool) -> Tree {
    let t = Tree::new(name);
    t.write(
        "src/a.cpp",
        "namespace kit {\n\
         template <class T> constexpr bool empty_v() { return __is_empty(T); }\n\
         template <class T> struct is_empty { static constexpr bool value = empty_v<T>(); };\n\
         template <unsigned I, class H, bool = is_empty<H>::value> struct Head_base { H head; \
         };\n\
         template <class A, class B> struct tuple : Head_base<0, A>, Head_base<1, B> {\n\
         \x20 tuple(A a, B b) : Head_base<0, A>{a}, Head_base<1, B>{b} {}\n\
         \x20 A &first() { return static_cast<Head_base<0, A> &>(*this).head; }\n\
         \x20 B &second() { return static_cast<Head_base<1, B> &>(*this).head; }\n\
         };\n\
         }\n\
         int make() { return 3; }\n\
         template <int (*F)()> struct W { int v; };\n\
         int g() { kit::tuple<W<&make>, long> t{W<&make>{make()}, 4}; return t.second() - 2 + \
         t.first().v; }\n\
         int main() { return g(); }\n",
    );
    let mut units = vec!["src/a.cpp"];
    if windows {
        t.write(
            "src/b.cpp",
            "int make();\n#ifdef _WIN32\nint windows_only() { return make(); }\n#endif\nint \
             other() { return 1; }\n",
        );
        units.push("src/b.cpp");
    }
    t.db(&units);
    t
}

fn rename_make(t: &Tree, plan: &str, extra: &[&str]) -> Out {
    let mut args = vec![
        "rename", "--plan", plan, "--from", "make", "--to", "made", "--owned", "src", "--store",
        "store", "-j", "2",
    ];
    args.extend_from_slice(extra);
    t.slip(&args)
}

// WP-284 (`spec/verify.md` §7.4, `spec/edits.md` §8.5): `slip rename`
// reads the one acceptance. A rename whose only observer is by outcome is
// `verified_by_outcome`, prints the tier line, and is written.
#[test]
fn wp284_a_rename_accepted_by_outcome_is_written() {
    let t = by_outcome_tree("wp284-by-outcome", false);
    let plan = t.plan("store");
    let out = rename_make(&t, &plan, &["--write"]);
    assert!(out.stdout.lines().any(|l| l == "state verified_by_outcome"), "{out:?}");
    assert!(
        out.stdout.lines().any(|l| l == "tier by_outcome: strict 0, by_outcome 1, not_accepted 0"),
        "{out:?}"
    );
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(out.has_line("written 1 file(s)"), "{out:?}");
    assert!(t.read("src/a.cpp").contains("int made() { return 3; }"));
}

// WP-284 C2: by outcome is no way around residue. The old name under
// `#ifdef _WIN32` (`not_compiled`) beside an observer by outcome: the
// result is `verified_by_outcome`, and nothing is written without
// `--allow-residue`; with it the set is written, status 1 as for
// `verified_with_residue`.
#[test]
fn wp284_by_outcome_with_not_compiled_residue_needs_allow_residue() {
    let t = by_outcome_tree("wp284-by-outcome-residue", true);
    let plan = t.plan("store");
    let before = t.snapshot();
    let out = rename_make(&t, &plan, &["--write"]);
    assert!(out.stdout.lines().any(|l| l == "state verified_by_outcome"), "{out:?}");
    assert!(
        out.stdout.lines().any(|l| l == "tier by_outcome: strict 1, by_outcome 1, not_accepted 0"),
        "{out:?}"
    );
    assert_eq!(
        out.value("residue:"),
        Some("dependent 0, not_compiled 1, not_planned 0; mentions 0"),
        "{out:?}"
    );
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(!out.has_line("written "), "{out:?}");
    assert_eq!(t.snapshot(), before, "nothing is written without --allow-residue");
    let out = rename_make(&t, &plan, &["--write", "--allow-errors", "--allow-partial"]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(t.snapshot(), before, "nor with the other allowances");
    let out = rename_make(&t, &plan, &["--write", "--allow-residue"]);
    assert!(out.has_line("written 2 file(s)"), "{out:?}");
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(t.read("src/b.cpp").starts_with("int made();\n"));
}

#[path = "rename/wp284_wrong_images.rs"]
mod wp284_wrong_images;

// Coverage is independent of the comparison tier. An observer accepted
// by outcome can also have an edited call which no instance reaches.
#[test]
fn wp294_uninstantiated_token_beside_a_by_outcome_rename() {
    let t = by_outcome_tree("wp294-outcome-token", false);
    let mut src = t.read("src/a.cpp");
    src.push_str("template<class T> int unused(T t) { return make(t); }\n");
    t.write("src/a.cpp", &src);
    let out = rename_make(&t, &t.plan("store"), &["--write"]);
    assert!(out.has_line("state verified_by_outcome"), "{out:?}");
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(t.read("src/a.cpp").contains("return made(t);"), "{out:?}");
    assert_token_summaries(&t, &out, &[[0, 1, 0, 0, 1]]);
}

#[path = "rename/wp540.rs"]
mod wp540;

#[path = "rename/wp631.rs"]
mod wp631;
