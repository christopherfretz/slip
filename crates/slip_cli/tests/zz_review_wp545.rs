//! Review probes for WP-545 (named map gaps and explicit allowances).
//! Standalone `slip verify` over a tree image (`--root`/`--post`).

use std::path::{Path, PathBuf};
use std::process::Command;

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

const HEADER: &str = "#pragma once\nint h(int);\n";
const U0: &str = "#include \"a.h\"\nint f0() { return h(1); }\n";
const BAD: &str = "#include \"a.h\"\n#include \"only.h\"\nint f1() { return only() + h(2); }\nmissing_type broken;\n";
const ONLY: &str = "#pragma once\nint only();\n";

struct T {
    root: PathBuf,
}

impl T {
    fn new(name: &str) -> T {
        let base = std::env::var_os("SLIP_TEST_ROOT").map_or_else(std::env::temp_dir, PathBuf::from);
        let root = base.join(format!("zz-review-wp545-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("s")).unwrap();
        std::fs::create_dir_all(root.join("post")).unwrap();
        T { root: root.canonicalize().unwrap() }
    }
    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
    fn write(&self, rel: &str, text: &str) {
        std::fs::write(self.path(rel), text).unwrap();
    }
    fn both(&self, rel: &str, text: &str) {
        self.write(&format!("s/{rel}"), text);
        self.write(&format!("post/{rel}"), text);
    }
    fn slip(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let out = Command::new(SLIP).args(args).current_dir(&self.root).output().unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }
    fn setup(name: &str) -> (T, String) {
        let t = T::new(name);
        t.both("a.h", HEADER);
        t.both("u0.cpp", U0);
        t.both("u1.cpp", BAD);
        t.both("only.h", ONLY);
        let dir = t.path("s");
        let items: Vec<String> = ["u0.cpp", "u1.cpp"]
            .iter()
            .map(|f| {
                format!(
                    "{{\"directory\": \"{}\", \"file\": \"{f}\", \"command\": \"clang++ -std=c++17 -c {f}\"}}",
                    dir.display()
                )
            })
            .collect();
        t.write("cdb.json", &format!("[\n{}\n]\n", items.join(",\n")));
        let (code, out, err) = t.slip(&["parse", "--db", "cdb.json", "--store", "store", "-j", "2"]);
        assert!(matches!(code, Some(0 | 1)), "{out}\n{err}");
        let plan = out
            .lines()
            .find_map(|l| l.strip_prefix("plan "))
            .expect("plan line")
            .split_whitespace()
            .next()
            .unwrap()
            .to_owned();
        (t, plan)
    }
    fn verify(&self, plan: &str, allow: &Path) -> (Option<i32>, String, String, String) {
        let s = self.path("s");
        let post = self.path("post");
        let (code, out, err) = self.slip(&[
            "verify",
            "--plan",
            plan,
            "--store",
            "store",
            "-j",
            "2",
            "--root",
            s.to_str().unwrap(),
            "--post",
            post.to_str().unwrap(),
            "--allow-unparsed",
            allow.to_str().unwrap(),
            "--report",
            "report.json",
        ]);
        let report = std::fs::read_to_string(self.path("report.json")).unwrap_or_default();
        (code, out, err, report)
    }
}

/// Control: nothing changed in the post tree; the allowed gap leaves the run accepted.
#[test]
fn zz_review_wp545_tree_control_unchanged() {
    let (t, plan) = T::setup("control");
    let (code, out, err, report) = t.verify(&plan, &t.path("s/u1.cpp"));
    eprintln!("code {code:?}\n--- stdout\n{out}\n--- stderr\n{err}\n--- report\n{report}");
    assert_eq!(code, Some(0));
}

/// Rule 6: a changed file read only by the (allowed) unparsed observer must be
/// reported as `unverified_by_unparsed`, never silently accepted.
#[test]
fn zz_review_wp545_tree_edit_read_only_by_allowed_unparsed_is_reported() {
    let (t, plan) = T::setup("only-h");
    t.write("post/only.h", "#pragma once\nint only();\nint added();\n");
    let (code, out, err, report) = t.verify(&plan, &t.path("s/u1.cpp"));
    eprintln!("code {code:?}\n--- stdout\n{out}\n--- stderr\n{err}\n--- report\n{report}");
    let only = t.path("s/only.h");
    assert!(
        code != Some(0) || (report.contains("unverified_by_unparsed") && report.contains(only.to_str().unwrap())),
        "accepted with an edited file read only by an unparsed observer, and the file is not named"
    );
}

/// Rule 3: the limit says the allowed files "were not edited and not checked".
/// An image that edits the allowed main itself must not be accepted under that text.
#[test]
fn zz_review_wp545_tree_edit_of_the_allowed_main_is_not_accepted_as_not_edited() {
    let (t, plan) = T::setup("main");
    t.write("post/u1.cpp", &BAD.replace("only() + h(2)", "only() + h(3)"));
    let (code, out, err, report) = t.verify(&plan, &t.path("s/u1.cpp"));
    eprintln!("code {code:?}\n--- stdout\n{out}\n--- stderr\n{err}\n--- report\n{report}");
    assert!(
        code != Some(0) || !out.contains("not edited"),
        "accepted, and says the edited allowed main was not edited"
    );
}
