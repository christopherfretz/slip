//! A refused partial selection and a `--declared` path with no file, and one
//! that cannot be removed.
use super::wp463_ladders::rows;
use super::*;

fn refused(root: &Path, mode: &str, declared: &Path) -> (i32, String, String) {
    let src = root.join("src");
    fs::create_dir_all(src.join("a")).unwrap();
    fs::create_dir_all(src.join("b")).unwrap();
    fs::write(src.join("a/a.cpp"), "namespace legacy { int f() { return 7; } }\n").unwrap();
    fs::write(src.join("b/b.cpp"), "int g() { return 1; }\n").unwrap();
    let units = ["a/a.cpp", "b/b.cpp"];
    let db = write_cdb_standard(&src, oracle::oracle().as_command_word(), &units, "c++23");
    let mut args = os(&[
        "migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1", mode, "--only", "a/",
    ]);
    for (flag, path) in [
        ("--db", db),
        ("--owned", src.join("a")),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--patch", root.join("final.patch")),
        ("--declared", declared.to_path_buf()),
    ] {
        args.push(flag.into());
        args.push(path.into());
    }
    run_slip_env(&args, Some("1"))
}

#[test]
fn zz_570r4_a_refusal_with_no_old_declared_file_is_still_the_refusal() {
    for mode in ["--judged-control", "--site-ladders"] {
        let root = test_root(&format!("zz570r4-absent{mode}"));
        let (code, _, err) = refused(&root, mode, &root.join("decl"));
        assert_eq!(code, 2, "{mode}: {err}");
        assert!(err.contains("1 of 2 command(s) of the database not selected"), "{mode}: {err}");
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        assert!(rows(&summary, "units").is_empty());
    }
}

#[test]
fn zz_570r4_a_declared_path_that_cannot_be_removed_is_an_error() {
    for mode in ["--judged-control", "--site-ladders"] {
        let root = test_root(&format!("zz570r4-dir{mode}"));
        let dir = root.join("dir");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("keep"), "mine").unwrap();
        let (code, _, err) = refused(&root, mode, &dir);
        assert_eq!(code, 3, "{mode}: {err}");
        assert!(err.contains("migrate run: remove "), "{mode}: {err}");
        assert_eq!(fs::read_to_string(dir.join("keep")).unwrap(), "mine");
    }
}
