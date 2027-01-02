//! Probes: one item for one clash, and a row of a reader that the digest does not speak for.
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn list(tag: &str, files: &[(&str, &str)]) -> String {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(tag);
    let _ = fs::remove_dir_all(&root);
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let mut db = Vec::new();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
        if name.ends_with(".cpp") {
            let (dir, file) = (src.display(), src.join(name));
            let file = file.display();
            db.push(format!(
                r#"{{"directory":"{dir}","file":"{file}","command":"clang++-19 -std=c++20 -c {file}"}}"#
            ));
        }
    }
    let cdb = src.join("compile_commands.json");
    fs::write(&cdb, format!("[{}]", db.join(","))).unwrap();
    let mut run = Command::new(env!("CARGO_BIN_EXE_slip"));
    run.args(["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"]);
    run.args(["--judged-control", "--judge-rounds", "40", "--outcome-digest", "only"]);
    run.args(["--placement-assumptions", "--unlisted-readonly"]);
    run.env("SLIP_HARNESS", "1").arg("--db").arg(&cdb).arg("--owned").arg(&src);
    run.arg("--relative-to").arg(&src);
    for (flag, path) in [
        ("--store", "store"),
        ("--patch", "final.patch"),
        ("--rounds-dir", "rounds"),
        ("--summary", "summary.json"),
    ] {
        run.arg(flag).arg(root.join(path));
    }
    run.output().unwrap();
    assert!(!root.join("final.patch").exists());
    fs::read_to_string(root.join("rounds/conflicts.json")).unwrap()
}

const MAIN: &str = "extern \"C\" int printf(const char *, ...);\n";

#[test]
fn zz_a_reader_with_both_declarations_has_one_item() {
    let m = format!(
        "{MAIN}namespace legacy {{ inline int k() {{ return 5; }} inline int (*kp())() {{ return &k; }} }}\n\
         int g();\nint main() {{ printf(\"%d %d\\n\", legacy::kp()(), g()); }}\n"
    );
    let n = "namespace legacy { int k(); }\n\
             namespace acme { inline int k() { return 9; } inline int (*kq())() { return &k; } }\n\
             int g() { return acme::kq()(); }\n";
    let list = list("zz-one-reader-decl", &[("m.cpp", &m), ("n.cpp", n)]);
    assert!(list.contains("\"collision/declaration\": 1"), "{list}");
}

fn compat(tag: &str) -> String {
    let m = format!(
        "#include \"l.h\"\n{MAIN}int legacy::k() {{ return 5; }}\nint g(); int h();\n\
         int main() {{ printf(\"%d %d %d\\n\", legacy::k(), g(), h()); }}\n"
    );
    list(
        tag,
        &[
            ("a.h", "#pragma once\nnamespace acme { int k(); }\n"),
            ("l.h", "#pragma once\nnamespace legacy { int k(); }\n"),
            ("m.cpp", &m),
            ("n.cpp", "#include \"a.h\"\nint acme::k() { return 9; }\nint g() { return acme::k(); }\n"),
            ("p.cpp", "#include \"l.h\"\n#include \"a.h\"\nint h() { return legacy::k() + 10 * acme::k(); }\n"),
        ],
    )
}

#[test]
fn zz_a_third_reader_of_both_gives_one_item() {
    let list = compat("zz-third-reader");
    assert!(list.contains("\"collision/declaration\": 1"), "{list}");
}

/// Passes at the head; fails without `speaks_for` in `joined_names`.
#[test]
fn zz_the_row_of_a_reader_the_digest_does_not_speak_for_stays() {
    let list = compat("zz-unspoken");
    assert!(list.contains("\"kind\": \"denotes_other\""), "{list}");
}
