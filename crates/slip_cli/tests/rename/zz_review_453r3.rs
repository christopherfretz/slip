//! Review probe for WP-453 (round 3): the linkage ledger on the rename path
//! when one observer does not parse. `f` is declared in `h.h` and defined in
//! no file of the tree (an unseen provider object defines it), so renaming
//! it changes the linkage name of a function whose definition is outside the
//! closed world. The ledger must refuse that image. An unrelated observer
//! that does not parse must not switch the ledger off.
use super::*;

fn declared_only(name: &str, broken: bool) -> Tree {
    let t = Tree::new(name);
    t.write("src/h.h", "#pragma once\nint f(int);\n");
    t.write("src/a.cpp", "#include \"h.h\"\nint a() { return 1; }\n");
    t.write("src/b.cpp", "#include \"h.h\"\nint g() { return f(2); }\n");
    if broken {
        t.write("src/c.cpp", "int broken( {\n");
        t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp"]);
    } else {
        t.db(&["src/a.cpp", "src/b.cpp"]);
    }
    t
}

#[test]
fn zz_review_453r3_rename_declared_only_function_is_refused() {
    let t = declared_only("zz453r3-control", false);
    let plan = t.plan("store");
    let out = rename(&t, &plan, &["--write"]);
    eprintln!("control: {out:?}");
    assert!(!out.stdout.lines().any(|l| l == "state verified"), "control verified: {out:?}");
    assert_eq!(t.read("src/h.h"), "#pragma once\nint f(int);\n", "control wrote: {out:?}");
}

#[test]
fn zz_review_453r3_unparsed_observer_does_not_switch_the_ledger_off() {
    let t = declared_only("zz453r3-unparsed", true);
    let plan = t.plan("store");
    let out = rename(&t, &plan, &["--write", "--allow-unparsed"]);
    eprintln!("allow-unparsed: {out:?}");
    assert!(
        !out.stdout.lines().any(|l| l == "state verified"),
        "renaming a function defined outside the closed world verified because an \
         unrelated observer did not parse: {out:?}"
    );
    assert_eq!(
        t.read("src/h.h"),
        "#pragma once\nint f(int);\n",
        "the image that cannot link was written: {out:?}"
    );
}
