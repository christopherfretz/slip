//! Review probes, WP-545 fourth round.
//! (a) A parsed reader that read the gap's edited header in its successful
//!     MAP parse, whose post parse fails (tree and overlay forms).
//! (b) An allowed gap that reads the overlay's edited file through a hard
//!     link (another real path of the same file), overlay form.
use super::{Fixture, Store, Value, Access, Digest, get, str_at};
use slip_model::hash::content_digest;
use slip_model::overlay::{Content, Overlay, OverlayFile};

const HEADER: &str = "#pragma once\nint h(int);\n";
const ONLY: &str = "#pragma once\nint only();\n";
const EDIT: &str = "#pragma once\nint only();\nint added();\n";
const U0_READS: &str = "#include \"a.h\"\n#include \"only.h\"\nint f0() { return h(1) + only(); }\n";
const U0_FAILS: &str =
    "#include \"a.h\"\n#include \"only.h\"\nint f0() { return h(1) + only(); }\nmissing_type2 oops;\n";
const BAD: &str = "#include \"a.h\"\n#include \"only.h\"\nint f1() { return only() + h(2); }\nmissing_type broken;\n";

fn ov_file(f: &Fixture, file: &str, after: &str) -> OverlayFile {
    let path = f.path(&format!("s/{file}"));
    let before = std::fs::read(&path).unwrap();
    let store = Store::open(&f.path("store"), Access::Exclusive).unwrap();
    OverlayFile {
        path: path.as_os_str().as_encoded_bytes().to_vec(),
        pre: Content { size: before.len() as u64, content: content_digest(&before) },
        post: Content {
            size: after.len() as u64,
            content: store.publish_blob(after.as_bytes()).unwrap(),
        },
        spans: vec![],
    }
}

fn publish(f: &Fixture, mut files: Vec<OverlayFile>) -> String {
    use slip_exec::store::Object;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let ov = Overlay {
        edits: Digest([42; 32]),
        files,
        heads: vec![],
        spellings: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    let store = Store::open(&f.path("store"), Access::Exclusive).unwrap();
    store.publish_object(Object::Overlay, &ov.to_bytes()).unwrap().to_string()
}

fn run(f: &Fixture, plan: &str, ov: Option<&str>) -> (super::Out, Value) {
    let s = Fixture::text(&f.path("s"));
    let p = Fixture::text(&f.path("post"));
    let main = Fixture::text(&f.path("s/u1.cpp"));
    let mut args: Vec<&str> = match ov {
        Some(ov) => vec!["--overlay", ov],
        None => vec!["--root", &s, "--post", &p],
    };
    args.extend(["--allow-unparsed", main.as_str()]);
    let (out, report) = f.verify_report(plan, &args);
    (out, report)
}

fn unverified(report: &Value) -> Option<Value> {
    get(report, "acceptance").get("unverified_by_unparsed").cloned()
}

fn map_read_fixture(name: &str, fails: bool) -> (Fixture, String) {
    let f = Fixture::new(name);
    f.both("a.h", HEADER);
    f.both("u0.cpp", U0_READS);
    f.both("u1.cpp", BAD);
    f.both("only.h", ONLY);
    f.db(&["u0.cpp", "u1.cpp"]);
    let plan = f.parse();
    f.write("post/only.h", EDIT);
    if fails {
        f.write("post/u0.cpp", U0_FAILS);
    }
    (f, plan)
}

// (a) control: u0's post parses; its reads cover only.h in both forms.
#[test]
fn zz_r4_map_read_control_post_parses() {
    for tree in [true, false] {
        let (f, plan) = map_read_fixture(if tree { "zz-r4-mr-ok-t" } else { "zz-r4-mr-ok-o" }, false);
        let ov = (!tree).then(|| publish(&f, vec![ov_file(&f, "only.h", EDIT)]));
        let (out, report) = run(&f, &plan, ov.as_deref());
        eprintln!("tree={tree} code={:?} verdict={:?} unverified={:?}\n{}", out.code(), report.get("verdict"), unverified(&report), out.stdout);
        // The edit adds a declaration (an `added` finding), so the verdict
        // is not_verified either way; only the coverage list is asserted.
        assert_eq!(unverified(&report), None);
    }
}

// (a): u0 read only.h in its successful map, its post parse fails. No
// successful parse read only.h's edited content. Expected under the r3
// decision: only.h listed under unverified_by_unparsed in both forms.
#[test]
fn zz_r4_map_read_of_reader_whose_post_fails_does_not_discharge() {
    let mut seen = Vec::new();
    for tree in [true, false] {
        let (f, plan) = map_read_fixture(if tree { "zz-r4-mr-fail-t" } else { "zz-r4-mr-fail-o" }, true);
        let ov = (!tree).then(|| {
            publish(&f, vec![ov_file(&f, "only.h", EDIT), ov_file(&f, "u0.cpp", U0_FAILS)])
        });
        let (out, report) = run(&f, &plan, ov.as_deref());
        eprintln!("tree={tree} code={:?} verdict={:?} run={:?} unverified={:?}\n{}", out.code(), report.get("verdict"), get(&report, "acceptance").get("run"), unverified(&report), out.stdout);
        let only = Fixture::text(&f.path("s/only.h"));
        seen.push((tree, unverified(&report) == Some(Value::Array(vec![Value::Str(only)]))));
    }
    assert!(seen.iter().all(|(_, listed)| *listed), "only.h listed per form: {seen:?}");
}

// (b) control: the gap includes only.h by its own path; only the gap
// reads it; the overlay edits it -> blocked, only.h listed.
#[test]
fn zz_r4_gap_reads_edit_by_path_is_blocked() {
    let f = Fixture::new("zz-r4-link-ctl");
    f.both("a.h", HEADER);
    f.both("u0.cpp", "#include \"a.h\"\nint f0() { return h(1); }\n");
    f.both("u1.cpp", BAD);
    f.both("only.h", ONLY);
    f.db(&["u0.cpp", "u1.cpp"]);
    let plan = f.parse();
    let ov = publish(&f, vec![ov_file(&f, "only.h", EDIT)]);
    let (out, report) = run(&f, &plan, Some(&ov));
    eprintln!("code={:?} verdict={:?} unverified={:?}\n{}", out.code(), report.get("verdict"), unverified(&report), out.stdout);
    assert_ne!(str_at(&report, "verdict"), "verified");
    assert!(unverified(&report).is_some());
}

// (b): the gap includes alias.h, a hard link of only.h (its own real path).
// The overlay edits only.h; no parsed observer reads it. The gap's read
// of the edited file must not be silently accepted.
#[test]
fn zz_r4_gap_reads_edit_through_a_hard_link_is_not_accepted() {
    let f = Fixture::new("zz-r4-link");
    f.both("a.h", HEADER);
    f.both("u0.cpp", "#include \"a.h\"\nint f0() { return h(1); }\n");
    f.both("u1.cpp", &BAD.replace("only.h", "alias.h"));
    f.both("only.h", ONLY);
    std::fs::hard_link(f.path("s/only.h"), f.path("s/alias.h")).unwrap();
    f.db(&["u0.cpp", "u1.cpp"]);
    let plan = f.parse();
    let ov = publish(&f, vec![ov_file(&f, "only.h", EDIT)]);
    let (out, report) = run(&f, &plan, Some(&ov));
    eprintln!("code={:?} verdict={:?} run={:?} unverified={:?}\n{}\n{}", out.code(), report.get("verdict"), get(&report, "acceptance").get("run"), unverified(&report), out.stdout, out.stderr);
    assert_ne!(str_at(&report, "verdict"), "verified", "accepted with the gap reading an edited file");
}

// (b) control: a symbolic link instead of a hard link. Kiln records the
// real path (only.h), so the gap's read is matched and blocked.
#[test]
fn zz_r4_gap_reads_edit_through_a_symlink_is_blocked() {
    let f = Fixture::new("zz-r4-symlink");
    f.both("a.h", HEADER);
    f.both("u0.cpp", "#include \"a.h\"\nint f0() { return h(1); }\n");
    f.both("u1.cpp", &BAD.replace("only.h", "alias.h"));
    f.both("only.h", ONLY);
    std::os::unix::fs::symlink("only.h", f.path("s/alias.h")).unwrap();
    f.db(&["u0.cpp", "u1.cpp"]);
    let plan = f.parse();
    let ov = publish(&f, vec![ov_file(&f, "only.h", EDIT)]);
    let (out, report) = run(&f, &plan, Some(&ov));
    eprintln!("code={:?} verdict={:?} unverified={:?}\n{}", out.code(), report.get("verdict"), unverified(&report), out.stdout);
    assert_ne!(str_at(&report, "verdict"), "verified");
    assert!(unverified(&report).is_some());
}
