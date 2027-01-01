//! Probe: a unit of the database whose command the front end refuses gives no list of what it
//! declares, and the image is published beside its class of the same name.
use super::*;

#[test]
fn zz_a_clash_with_a_unit_whose_command_is_refused_is_not_published() {
    let root = test_root("zz-refused-command");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for (name, text) in [
        ("res.h", "#pragma once\nnamespace legacy { struct Node { int print() const; }; }\n"),
        (
            "m.cpp",
            "#include \"res.h\"\nint legacy::Node::print() const { return 0; }\n\
             int main() { legacy::Node n; return n.print(); }\n",
        ),
        (
            "library.cc",
            "namespace neu { struct Node { int print() const; }; }\n\
             int neu::Node::print() const { return 1; }\n",
        ),
    ] {
        fs::write(src.join(name), text).unwrap();
    }
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp", "library.cc"]);
    let text = fs::read_to_string(&db).unwrap();
    let library = format!("\"-c\", \"{}/library.cc\"", src.display());
    assert!(text.contains(&library), "{text}");
    fs::write(&db, text.replace(&library, &format!("\"-fopenmp\", {library}"))).unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "neu", "-j", "1"]);
    args.extend(os(&["--placement-assumptions", "--unlisted-readonly"]));
    for (flag, path) in [
        ("--db", db),
        ("--owned", src.join("res.h")),
        ("--owned", src.join("m.cpp")),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
        ("--summary", root.join("summary.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    args.extend(one_pass(&[]));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(!root.join("final.patch").exists(), "published, status {code}:\n{out}\n{err}");
}
