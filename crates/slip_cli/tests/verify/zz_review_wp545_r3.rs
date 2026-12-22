//! Review probe, WP-545 third round. Standalone verify over a tree image:
//! the gap `u1.cpp` (allowed) reads `only.h`, which the image changes. The
//! parsed reader `u0.cpp` reads `only.h` only in its post-image. When that
//! post-image does not parse, its reads must not discharge `only.h` (the
//! transform's `parsed_post` requires status Ok for the same evidence).
use super::{Fixture, Value, get, image};

const HEADER: &str = "#pragma once\nint h(int);\n";
const U0: &str = "#include \"a.h\"\nint f0() { return h(1); }\n";
const BAD: &str = "#include \"a.h\"\n#include \"only.h\"\nint f1() { return only() + h(2); }\nmissing_type broken;\n";
const ONLY: &str = "#pragma once\nint only();\n";
const EDIT: &str = "#pragma once\nint only();\nint added();\n";

fn run(name: &str, u0_post: &str) -> (super::Out, Value, String) {
    let f = Fixture::new(name);
    f.both("a.h", HEADER);
    f.both("u0.cpp", U0);
    f.both("u1.cpp", BAD);
    f.both("only.h", ONLY);
    f.db(&["u0.cpp", "u1.cpp"]);
    let plan = f.parse();
    f.write("post/only.h", EDIT);
    f.write("post/u0.cpp", u0_post);
    let mut roots = Vec::new();
    let mut args = image(&f, &mut roots);
    let main = Fixture::text(&f.path("s/u1.cpp"));
    args.extend(["--allow-unparsed", &main]);
    let (out, report) = f.verify_report(&plan, &args);
    eprintln!("{out:?}");
    eprintln!("acceptance {:?}", get(&report, "acceptance"));
    (out, report, Fixture::text(&f.path("s/only.h")))
}

/// Control: u0's post parses and reads only.h, discharging it.
#[test]
fn zz_r3_tree_parsed_post_read_discharges() {
    let post = "#include \"a.h\"\n#include \"only.h\"\nint f0() { return h(1); }\n";
    let (_, report, _) = run("zz-r3-tree-ok", post);
    assert!(get(&report, "acceptance").get("unverified_by_unparsed").is_none());
}

/// u0's post fails to parse: only.h must stay listed as unverified_by_unparsed.
#[test]
fn zz_r3_tree_failed_post_read_does_not_discharge() {
    let post = "#include \"a.h\"\n#include \"only.h\"\nint f0() { return h(1); }\nmissing_type2 oops;\n";
    let (_, report, only) = run("zz-r3-tree-fail", post);
    assert_eq!(
        get(&report, "acceptance").get("unverified_by_unparsed"),
        Some(&Value::Array(vec![Value::Str(only)]))
    );
}
