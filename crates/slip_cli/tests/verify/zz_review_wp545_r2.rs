//! Review probes, WP-545 second round. A named gap whose parse stopped at a
//! fatal error records no read of the headers after that point. An edit to
//! such a header is then read by no observer and named nowhere.
use super::{Access, Digest, Fixture, Out, Store, Value, get, image, str_at};
use slip_exec::store::Object;
use slip_model::hash::content_digest;
use slip_model::overlay::{Content, Overlay, OverlayFile};

const HEADER: &str = "#pragma once\nint h(int);\n";
const U0: &str = "#include \"a.h\"\nint f0() { return h(1); }\n";
// The fatal include stops the parse; only.h is read by the real build of
// u1.cpp in any configuration where missing.h exists.
const FATAL: &str = "#include \"a.h\"\n#include \"missing.h\"\n#include \"only.h\"\nint f1() { return only() + h(2); }\n";
const ONLY: &str = "#pragma once\nint only();\n";
const EDIT: &str = "#pragma once\nint only();\nint added();\n";

fn setup(name: &str, unit: &str) -> Fixture {
    let f = Fixture::new(name);
    f.both("a.h", HEADER);
    f.both("u0.cpp", U0);
    f.both("u1.cpp", unit);
    f.both("only.h", ONLY);
    f.db(&["u0.cpp", "u1.cpp"]);
    f
}

fn overlay(f: &Fixture, file: &str, after: &str) -> String {
    let path = f.path(&format!("s/{file}"));
    let before = std::fs::read(&path).unwrap();
    let store = Store::open(&f.path("store"), Access::Exclusive).unwrap();
    let ov = Overlay {
        edits: Digest([42; 32]),
        files: vec![OverlayFile {
            path: path.as_os_str().as_encoded_bytes().to_vec(),
            pre: Content { size: before.len() as u64, content: content_digest(&before) },
            post: Content {
                size: after.len() as u64,
                content: store.publish_blob(after.as_bytes()).unwrap(),
            },
            spans: vec![],
        }],
        heads: vec![],
        spellings: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    store.publish_object(Object::Overlay, &ov.to_bytes()).unwrap().to_string()
}

fn run(f: &Fixture, plan: &str, ov: Option<&str>) -> (Out, Value) {
    let mut roots = Vec::new();
    let mut args = match ov {
        Some(ov) => vec!["--overlay", ov],
        None => image(f, &mut roots),
    };
    let main = Fixture::text(&f.path("s/u1.cpp"));
    args.extend(["--allow-unparsed", &main]);
    f.verify_report(plan, &args)
}

fn gap_inputs(f: &Fixture, plan: &str) -> Vec<String> {
    let observers = f.observers(plan);
    let gap = observers.iter().find(|(_, n)| n.ends_with("/u1.cpp")).unwrap().0;
    let (map, _) = f.shard(plan, "map", 0, &gap);
    eprintln!("gap map status {:?} inputs is_some {}", map.outcome.status, map.inputs.is_some());
    map.inputs.iter().flatten().map(|i| String::from_utf8_lossy(&i.path).into_owned()).collect()
}

/// The run must not be accepted while only.h, edited, is named nowhere.
fn not_silently_accepted(f: &Fixture, out: &Out, report: &Value) {
    let only = Fixture::text(&f.path("s/only.h"));
    let run = str_at(report, "acceptance.run").to_owned();
    let listed = get(report, "acceptance")
        .get("unverified_by_unparsed")
        .is_some_and(|v| v.as_array().unwrap().iter().any(|p| p == &Value::Str(only.clone())));
    eprintln!("run {run} listed {listed}\n{out:?}");
    assert!(
        run == "not_accepted" || listed,
        "accepted ({run}) with an edit of only.h read by no observer and not listed; stdout:\n{}",
        out.stdout
    );
}

#[test]
fn zz_r2_fatal_include_gap_reads() {
    let f = setup("zz-r2-fatal-reads", FATAL);
    let plan = f.parse();
    let inputs = gap_inputs(&f, &plan);
    eprintln!("gap map inputs: {inputs:?}");
    let (out, report) = run(&f, &plan, None);
    eprintln!("control: {}", out.stdout);
    // Fail-closed: a gap whose map records no reads cannot prove it is unedited.
    assert_eq!(str_at(&report, "acceptance.run"), "not_accepted", "{out:?}");
}

#[test]
fn zz_r2_fatal_include_tree_edit_after_the_fatal_point() {
    let f = setup("zz-r2-fatal-tree", FATAL);
    let plan = f.parse();
    f.write("post/only.h", EDIT);
    let (out, report) = run(&f, &plan, None);
    not_silently_accepted(&f, &out, &report);
}

#[test]
fn zz_r2_fatal_include_overlay_edit_after_the_fatal_point() {
    let f = setup("zz-r2-fatal-overlay", FATAL);
    let plan = f.parse();
    let ov = overlay(&f, "only.h", EDIT);
    let (out, report) = run(&f, &plan, Some(&ov));
    not_silently_accepted(&f, &out, &report);
}
