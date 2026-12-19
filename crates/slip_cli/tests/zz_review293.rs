//! Review probes for the rename dependent-site package (row 1 across
//! observers, the `not_parsed at residue` line).

#![cfg(target_os = "linux")]

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::path::PathBuf;
use std::process::Stdio;

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

struct Tree {
    root: case_scratch::Scratch,
}

impl Tree {
    fn new(name: &str) -> Tree {
        let s = case_scratch::Scratch::from_root(common::work_root, &format!("zz293-{name}"))
            .unwrap()
            .canonicalized()
            .unwrap();
        Tree { root: s }
    }
    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
    fn write(&self, rel: &str, text: &str) {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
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
    fn slip(&self, args: &[&str]) -> (Option<i32>, String) {
        let mut cmd = proc::program(SLIP);
        cmd.args(args).current_dir(&*self.root).stdin(Stdio::null());
        let out = cmd.output().expect("run slip");
        let text = format!(
            "{}\n--- stderr\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.code(), text)
    }
    fn plan(&self) -> String {
        let (c, out) = self.slip(&["plan", "--db", "cdb.json", "--store", "store"]);
        assert_eq!(c, Some(0), "{out}");
        out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().to_owned()
    }
    fn rename(&self, plan: &str, from: &str, to: &str, extra: &[&str]) -> (Option<i32>, String) {
        let mut args = vec![
            "rename",
            "--plan",
            plan,
            "--from",
            from,
            "--to",
            to,
            "--owned",
            "src",
            "--store",
            "store",
            "--relative-to",
            ".",
        ];
        args.extend_from_slice(extra);
        self.slip(&args)
    }
}

const ADL_H: &str = "#pragma once\nnamespace n {\nvoid f(int);\n\
                     template <class T> void t(T x) { f(x); }\n}\n";
const ADL_Q: &str = "#pragma once\nnamespace q { struct Q { operator int() const { return 0; } }; \
                     void f(Q); }\n";

// Row 1 in an observer that does not instantiate `t` (replace) and row 2 in
// one whose instantiation selects `q::f` by argument-dependent lookup (keep):
// the site must not be edited (spec/edits.md §5.4: `contested`).
#[test]
fn zz_review293_row1_replace_meets_row2_keep_across_observers() {
    let t = Tree::new("row1-vs-row2");
    t.write("src/h.h", ADL_H);
    t.write("src/q.h", ADL_Q);
    t.write("src/a.cpp", "#include \"h.h\"\nvoid ua() { n::t(1); n::f(2); }\n");
    t.write("src/b.cpp", "#include \"h.h\"\nvoid ub() { n::f(3); }\n");
    t.write("src/c.cpp", "#include \"h.h\"\n#include \"q.h\"\nvoid uc() { n::t(q::Q()); }\n");
    t.db(&["src/b.cpp", "src/c.cpp"]);
    let plan = t.plan();
    let (_, out) = t.rename(&plan, "n::f", "g", &["--patch", "p.diff"]);
    eprintln!("{out}");
    let patch = std::fs::read_to_string(t.path("p.diff")).unwrap_or_default();
    eprintln!("patch:\n{patch}");
    assert!(
        !patch.contains("{ g(x); }"),
        "the dependent call in src/h.h must not be edited when one observer binds q::f: {out}\n{patch}"
    );
}

// Two residue tokens on one line: the first error is on the second one; the
// report must name that token's column, not the first one's.
#[test]
fn zz_review293_not_parsed_at_residue_names_the_failing_token_on_a_shared_line() {
    let t = Tree::new("two-on-a-line");
    t.write("src/h.h", "#pragma once\nnamespace n { struct S { void f(); }; void f(S); }\n");
    t.write(
        "src/a.cpp",
        "#include \"h.h\"\nnamespace n { template <class T> void t(T x) { x.f(); f(x); } void u() { t(S()); } }\n",
    );
    t.db(&["src/a.cpp"]);
    let plan = t.plan();
    let (_, out) = t.rename(&plan, "n::f", "g", &["--kind", "function", "--dependent", "leave"]);
    eprintln!("{out}");
    let lines: Vec<&str> =
        out.lines().filter(|l| l.starts_with("not_parsed at residue ")).collect();
    assert_eq!(
        lines,
        vec!["not_parsed at residue dependent: src/a.cpp:2:55 (1 command(s); --dependent offer)"],
        "{out}"
    );
}

// A non-ASCII comment before the residue token on its line: the error's
// column and the residue's column must still meet (bytes on both sides).
#[test]
fn zz_review293_not_parsed_at_residue_after_non_ascii_on_the_line() {
    let t = Tree::new("non-ascii");
    t.write("src/h.h", "#pragma once\nnamespace n { struct S {}; void f(S); }\n");
    t.write("src/a.cpp", "#include \"h.h\"\nnamespace n { template <class T> void t(T x) { /* éé */ f(x); } void u() { t(S()); } }\n");
    t.db(&["src/a.cpp"]);
    let plan = t.plan();
    let (_, out) = t.rename(&plan, "n::f", "g", &["--kind", "function", "--dependent", "leave"]);
    eprintln!("{out}");
    let lines: Vec<&str> =
        out.lines().filter(|l| l.starts_with("not_parsed at residue ")).collect();
    assert_eq!(
        lines,
        vec!["not_parsed at residue dependent: src/a.cpp:2:59 (1 command(s); --dependent offer)"],
        "{out}"
    );
}
