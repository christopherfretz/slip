//! Review probes: run-level closure refusal for owned defining files that are
//! not `.c`/`.cc`/`.cpp` sources (the LLVM `lib/Support/{Unix,Windows}/*.inc`
//! shape: one platform's `.inc` is compiled, the other's never is).

use super::*;

const H: &str = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
const USER: &str = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
const IMPL: &str = "#include \"h.h\"\n#ifdef ZZ_OTHER_PLATFORM\n#include \"win/impl.inc\"\n\
                    #else\n#include \"unix/impl.inc\"\n#endif\n";
const INC: &str =
    "namespace legacy {\nint used_one() { return 40; }\nint unused_one() { return 2; }\n}\n";

fn zz_run(tag: &str) -> (case_scratch::Scratch, PathBuf, i32, String, String) {
    let root = test_root(tag);
    let src = root.join("src");
    for (rel, content) in [
        ("h.h", H),
        ("user.cpp", USER),
        ("impl.cpp", IMPL),
        ("unix/impl.inc", INC),
        ("win/impl.inc", INC),
    ] {
        let p = src.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, content).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["user.cpp", "impl.cpp"]);
    let mut args = os(&["migrate", "run", "--db"]);
    args.push(cdb.as_os_str().into());
    args.extend(os(&["--from", "legacy", "--to", "acme", "--owned"]));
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
    (root, src, rc, so, se)
}

/// The other platform's `win/impl.inc` is owned and defines `legacy::used_one`
/// and `legacy::unused_one`, but no unit of the run compiles it. Per the brief
/// the run must fail closed (closure_gap listing win/impl.inc).
#[test]
fn zz_uncompiled_owned_inc_defining_file_refuses() {
    let (root, src, rc, so, se) = zz_run("zz-cg-inc");
    if rc == 0 {
        // Show the harm: the image built for the other platform does not link.
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        let out = oracle::oracle()
            .link()
            .arg("-std=c++20")
            .arg("-DZZ_OTHER_PLATFORM")
            .arg(format!("-I{}", src.display()))
            .arg("-ivfsoverlay")
            .arg(root.join("vfs.json"))
            .arg(src.join("user.cpp"))
            .arg(src.join("impl.cpp"))
            .arg("-o")
            .arg(root.join("prog-other"))
            .output()
            .unwrap();
        panic!(
            "run did not refuse (rc 0); other-platform link status {:?}:\n{}\npatch:\n{patch}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("closure_gap:") && se.contains("win/impl.inc"), "{se}");
    assert!(!root.join("final.patch").exists());
}
