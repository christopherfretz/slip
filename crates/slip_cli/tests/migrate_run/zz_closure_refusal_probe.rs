//! Review probes: run-level closure refusal on more source shapes.

use super::*;

fn zz_run(
    tag: &str,
    files: &[(&str, &str)],
    cdb_tus: &[&str],
    only: &[&str],
) -> (case_scratch::Scratch, i32, String, String) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for (rel, content) in files {
        fs::write(src.join(rel), content).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), cdb_tus);
    let mut args = os(&["migrate", "run", "--db"]);
    args.push(cdb.as_os_str().into());
    for o in only {
        args.extend(os(&["--only", o]));
    }
    for a in ["--from", "legacy", "--to", "acme", "--owned"] {
        args.push(a.into());
    }
    args.push(src.as_os_str().into());
    for (flag, name) in [
        ("--store", "store"),
        ("--rounds-dir", "rounds"),
        ("--summary", "summary.json"),
        ("--vfs", "vfs.json"),
        ("--patch", "final.patch"),
    ] {
        args.push(flag.into());
        args.push(root.join(name).into_os_string());
    }
    args.extend(os(&["-j", "1"]));
    let (rc, so, se) = run_slip_env(&args, Some("1"));
    (root, rc, so, se)
}

const H: &str = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
const USER: &str = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
const DEF: &str = "#include \"h.h\"\nint legacy::used_one() { return 40; }\n\
                   int legacy::unused_one() { return 2; }\n";

/// The defining file is a `.cc` no unit compiles: the run must refuse.
#[test]
fn zz_uncompiled_owned_cc_defining_file_refuses() {
    let (root, rc, so, se) =
        zz_run("zz-cg-cc", &[("h.h", H), ("user.cpp", USER), ("def.cc", DEF)], &["user.cpp"], &[]);
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("def.cc"), "{se}");
    assert!(!root.join("final.patch").exists());
}

/// An owned `.c` file no unit compiles: the run must refuse.
#[test]
fn zz_uncompiled_owned_c_file_refuses() {
    let c = "int legacy_c_helper(void) { return 0; }\n";
    let (_root, rc, so, se) =
        zz_run("zz-cg-c", &[("h.h", H), ("user.cpp", USER), ("def.cpp", DEF), ("plat.c", c)], &["user.cpp", "def.cpp"], &[]);
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("plat.c"), "{se}");
}

/// The defining file is a unit of the database, but `--only` leaves it out of
/// the run: the run must refuse (it would not rewrite def.cpp).
#[test]
fn zz_defining_unit_deselected_by_only_refuses() {
    let (root, rc, so, se) = zz_run(
        "zz-cg-only",
        &[("h.h", H), ("user.cpp", USER), ("def.cpp", DEF)],
        &["user.cpp", "def.cpp"],
        &["user.cpp"],
    );
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("def.cpp"), "{se}");
    assert!(!root.join("final.patch").exists());
}
