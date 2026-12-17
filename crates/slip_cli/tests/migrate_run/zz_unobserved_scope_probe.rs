//! Review probes: the `--unobserved` escape of the run-level closure check.
//!
//! `--unobserved` is meant for owned files outside the configurations the
//! compile database observes (e.g. another platform's `.inc`). A defining
//! unit that the database itself compiles is observed: deselecting it with
//! `--only` refuses (`defining_unit_deselected_by_only_refuses`). These probes
//! check whether `--unobserved` lets such a database unit out of the claim.

use super::*;

const H: &str = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
const USER: &str = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
const DEF: &str = "#include \"h.h\"\nint legacy::used_one() { return 40; }\n\
                   int legacy::unused_one() { return 2; }\n";

/// `def.cpp` is an entry of the compile database (an observed configuration),
/// deselected by `--only user.cpp` and declared `--unobserved`. Expected: the
/// run refuses (a database unit is not outside the database's claim), as it
/// does without `--unobserved`. On failure the probe links the image with
/// `def.cpp`, as the database would build it, and prints the result.
#[test]
fn zz_unobserved_database_unit_does_not_escape_closure_check() {
    let root = test_root("zz-unobs-cdb-unit");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("h.h"), H).unwrap();
    fs::write(src.join("user.cpp"), USER).unwrap();
    fs::write(src.join("def.cpp"), DEF).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["user.cpp", "def.cpp"]);
    let mut args = os(&["migrate", "run", "--db"]);
    args.push(cdb.as_os_str().into());
    args.extend(os(&["--only", "user.cpp", "--from", "legacy", "--to", "acme", "--owned"]));
    args.push(src.as_os_str().into());
    args.push("--unobserved".into());
    args.push(src.join("def.cpp").into_os_string());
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
    if rc == 0 {
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        let summary = fs::read_to_string(root.join("summary.json")).unwrap_or_default();
        let unobs = json::parse(summary.as_bytes())
            .ok()
            .map(|s| strs(&s, "unobserved_files"))
            .unwrap_or_default();
        let out = oracle::oracle()
            .link()
            .arg("-std=c++20")
            .arg(format!("-I{}", src.display()))
            .arg("-ivfsoverlay")
            .arg(root.join("vfs.json"))
            .arg(src.join("user.cpp"))
            .arg(src.join("def.cpp"))
            .arg("-o")
            .arg(root.join("prog-db"))
            .output()
            .unwrap();
        panic!(
            "database unit def.cpp declared --unobserved: run did not refuse (rc 0); \
             unobserved_files={unobs:?}; link of the database's units {:?}:\n{}\npatch:\n{patch}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("def.cpp"), "{se}");
    assert!(!root.join("final.patch").exists());
}

/// `--unobserved src/win` covers paths under `win/`, not a sibling whose name
/// merely starts with `win` (`winx/impl.inc`). Expected: the unread
/// `winx/impl.inc` refuses. Kills a mutant of `path_covered_by` that drops the
/// `/` boundary (`canon.starts_with(prefix)` alone), which the PR's tests miss.
#[test]
fn zz_unobserved_prefix_does_not_cover_name_sibling() {
    let impl_cpp = "#include \"h.h\"\n#ifdef ZZ_OTHER_PLATFORM\n#include \"winx/impl.inc\"\n\
                    #else\n#include \"unix/impl.inc\"\n#endif\n";
    let inc =
        "namespace legacy {\nint used_one() { return 40; }\nint unused_one() { return 2; }\n}\n";
    let root = test_root("zz-unobs-prefix");
    let src = root.join("src");
    for (rel, content) in [
        ("h.h", H),
        ("user.cpp", USER),
        ("impl.cpp", impl_cpp),
        ("unix/impl.inc", inc),
        ("winx/impl.inc", inc),
        ("win/README.md", "other platform\n"),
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
    args.push("--unobserved".into());
    args.push(src.join("win").into_os_string());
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
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("closure_gap:") && se.contains("winx/impl.inc"), "{se}");
    assert!(!root.join("final.patch").exists());
}

/// Round 5: `def.cpp` is an entry of the compile database, but one the plan
/// excludes (built by `clang-cl`, an unsupported compiler: `plan.excluded`,
/// not `plan.observers`). Like a deselected entry, it is a configuration the
/// database observes, so `--unobserved` must not waive it. Without
/// `--unobserved` the run refuses (unread owned file). Expected with it: rc 2
/// naming def.cpp. On failure the probe prints the patch.
#[test]
fn zz_unobserved_excluded_database_entry_does_not_escape_closure_check() {
    let root = test_root("zz-unobs-excluded-entry");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("h.h"), H).unwrap();
    fs::write(src.join("user.cpp"), USER).unwrap();
    fs::write(src.join("def.cpp"), DEF).unwrap();
    let dir_s = src.to_string_lossy();
    let cc = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let cdb = src.join("compile_commands.json");
    fs::write(
        &cdb,
        format!(
            "[\n  {{\"directory\": \"{dir_s}\", \"file\": \"{dir_s}/user.cpp\", \"arguments\": \
             [\"{cc}\", \"-std=c++20\", \"-I{dir_s}\", \"-c\", \"{dir_s}/user.cpp\"]}},\n  \
             {{\"directory\": \"{dir_s}\", \"file\": \"{dir_s}/def.cpp\", \"arguments\": \
             [\"clang-cl\", \"/std:c++20\", \"/c\", \"{dir_s}/def.cpp\"]}}\n]\n"
        ),
    )
    .unwrap();
    let run = |label: &str, unobserved: bool| {
        let mut args = os(&["migrate", "run", "--db"]);
        args.push(cdb.as_os_str().into());
        args.extend(os(&["--from", "legacy", "--to", "acme", "--owned"]));
        args.push(src.as_os_str().into());
        if unobserved {
            args.push("--unobserved".into());
            args.push(src.join("def.cpp").into_os_string());
        }
        for (flag, name) in [
            ("--store", "store"),
            ("--rounds-dir", "rounds"),
            ("--summary", "summary.json"),
            ("--vfs", "vfs.json"),
            ("--patch", "final.patch"),
        ] {
            args.push(flag.into());
            args.push(root.join(format!("{label}-{name}")).into_os_string());
        }
        args.extend(os(&["-j", "1"]));
        run_slip_env(&args, Some("1"))
    };
    // Control: without --unobserved the excluded entry is an unread owned file.
    let (rc0, so0, se0) = run("plain", false);
    assert_eq!(rc0, 2, "control: stdout={so0}\nstderr={se0}");
    assert!(se0.contains("closure_gap:") && se0.contains("def.cpp"), "control: {se0}");
    let (rc, so, se) = run("unobs", true);
    if rc == 0 {
        let patch = fs::read_to_string(root.join("unobs-final.patch")).unwrap_or_default();
        let summary = fs::read_to_string(root.join("unobs-summary.json")).unwrap_or_default();
        let unobs = json::parse(summary.as_bytes())
            .ok()
            .map(|s| strs(&s, "unobserved_files"))
            .unwrap_or_default();
        let out = oracle::oracle()
            .link()
            .arg("-std=c++20")
            .arg(format!("-I{}", src.display()))
            .arg("-ivfsoverlay")
            .arg(root.join("unobs-vfs.json"))
            .arg(src.join("user.cpp"))
            .arg(src.join("def.cpp"))
            .arg("-o")
            .arg(root.join("prog-db"))
            .output()
            .unwrap();
        panic!(
            "excluded database entry def.cpp declared --unobserved: run did not refuse (rc 0); \
             unobserved_files={unobs:?}; link of the database's units {:?}:\n{}\npatch:\n{patch}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("def.cpp"), "{se}");
}

/// Round 6: the case `--unobserved` exists for, a multi-`--db` run where the
/// Windows configuration's `clang-cl` entries are excluded. The excluded
/// `def.cpp` is spelled relative to its entry's `directory`, sits in the
/// SECOND configuration and at entry index 1, and the other entries have a
/// different `directory`, so resolving it against the wrong configuration or
/// the wrong entry gives a path that does not exist. Expected: rc 2 naming
/// def.cpp, no patch, as without `--unobserved`.
#[test]
fn zz_unobserved_excluded_entry_in_second_database_does_not_escape() {
    let root = test_root("zz-unobs-excluded-second-db");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("h.h"), H).unwrap();
    fs::write(src.join("user.cpp"), USER).unwrap();
    fs::write(src.join("def.cpp"), DEF).unwrap();
    let root_s = root.to_string_lossy();
    let dir_s = src.to_string_lossy();
    let cc = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let host = root.join("host.json");
    fs::write(
        &host,
        format!(
            "[\n  {{\"directory\": \"{root_s}\", \"file\": \"src/user.cpp\", \"arguments\": \
             [\"{cc}\", \"-std=c++20\", \"-Isrc\", \"-c\", \"src/user.cpp\"]}}\n]\n"
        ),
    )
    .unwrap();
    let win = root.join("win.json");
    fs::write(
        &win,
        format!(
            "[\n  {{\"directory\": \"{root_s}\", \"file\": \"src/user.cpp\", \"arguments\": \
             [\"clang-cl\", \"/std:c++20\", \"/c\", \"src/user.cpp\"]}},\n  \
             {{\"directory\": \"{dir_s}\", \"file\": \"def.cpp\", \"arguments\": \
             [\"clang-cl\", \"/std:c++20\", \"/c\", \"def.cpp\"]}}\n]\n"
        ),
    )
    .unwrap();
    let run = |label: &str, unobserved: bool| {
        let mut args = os(&["migrate", "run"]);
        for (name, db) in [("host", &host), ("win", &win)] {
            args.push("--db".into());
            args.push(format!("{name}={}", db.display()).into());
        }
        args.extend(os(&["--from", "legacy", "--to", "acme", "--owned"]));
        args.push(src.as_os_str().into());
        if unobserved {
            args.push("--unobserved".into());
            args.push(src.join("def.cpp").into_os_string());
        }
        for (flag, name) in [
            ("--store", "store"),
            ("--rounds-dir", "rounds"),
            ("--summary", "summary.json"),
            ("--vfs", "vfs.json"),
            ("--patch", "final.patch"),
        ] {
            args.push(flag.into());
            args.push(root.join(format!("{label}-{name}")).into_os_string());
        }
        args.extend(os(&["-j", "1"]));
        run_slip_env(&args, Some("1"))
    };
    let (rc0, so0, se0) = run("plain", false);
    assert_eq!(rc0, 2, "control: stdout={so0}\nstderr={se0}");
    assert!(se0.contains("closure_gap:") && se0.contains("def.cpp"), "control: {se0}");
    let (rc, so, se) = run("unobs", true);
    if rc == 0 {
        let patch = fs::read_to_string(root.join("unobs-final.patch")).unwrap_or_default();
        panic!("excluded entry of the second database escaped via --unobserved (rc 0):\n{patch}");
    }
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("closure_gap:") && se.contains("def.cpp"), "{se}");
    assert!(!root.join("unobs-final.patch").exists());
}
