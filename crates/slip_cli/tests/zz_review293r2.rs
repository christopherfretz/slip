//! Review probes, round 2, for the rename dependent-site package (the
//! `not_parsed at residue` line read from the structured first-error point).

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
        let s = case_scratch::Scratch::from_root(common::work_root, &format!("zz293r2-{name}"))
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

// Round 2: Kiln's append_diagnostics drops the point of an error in a buffer
// whose load report is not clean (invalid UTF-8), so the sidecar's first entry
// would then be the second error. Observed: the rename refuses such a file
// first (`file_recoded`), so verify never sees it; the test pins that no line
// counts the command at src/a.cpp. The clean twin pins the expected line.
fn two_residue_sites(t: &Tree, header_comment: &[u8]) {
    let mut h = b"#pragma once\n// ".to_vec();
    h.extend_from_slice(header_comment);
    h.extend_from_slice(
        b"\nnamespace n { struct S {}; void f(S); template <class T> void t1(T x) { f(x); } }\n",
    );
    let p = t.path("src/h.h");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, h).unwrap();
    t.write(
        "src/a.cpp",
        "#include \"h.h\"\nnamespace n { template <class T> void t2(T x) { f(x); } \
         void u() { t1(S()); t2(S()); } }\n",
    );
    t.db(&["src/a.cpp"]);
}

fn residue_lines(out: &str) -> Vec<String> {
    out.lines().filter(|l| l.starts_with("not_parsed at residue ")).map(str::to_owned).collect()
}

#[test]
fn zz_review293r2_first_error_in_clean_header_names_header() {
    let t = Tree::new("r2-clean-header");
    two_residue_sites(&t, b"plain");
    let plan = t.plan();
    let (_, out) = t.rename(&plan, "n::f", "g", &["--kind", "function", "--dependent", "leave"]);
    eprintln!("{out}");
    assert_eq!(
        residue_lines(&out),
        vec!["not_parsed at residue dependent: src/h.h:3:73 (1 command(s); --dependent offer)"],
        "{out}"
    );
}

#[test]
fn zz_review293r2_first_error_in_unclean_header_is_not_counted_elsewhere() {
    let t = Tree::new("r2-unclean-header");
    two_residue_sites(&t, b"caf\xe9");
    let plan = t.plan();
    let (_, out) = t.rename(&plan, "n::f", "g", &["--kind", "function", "--dependent", "leave"]);
    eprintln!("{out}");
    let lines = residue_lines(&out);
    assert!(
        !lines.iter().any(|l| l.contains("src/a.cpp")),
        "the command's first error is in src/h.h; it must not be counted at src/a.cpp: {lines:?}\n{out}"
    );
}
