//! Run-level closure-gap refusal, `--unobserved` reporting, unread-header
//! reporting, and S2 `decl=` tests.
//!
//! Any owned non-header code file read by no unit of the run (from Kiln's
//! per-unit input records, regardless of extension: `.cpp`, `.cc`, `.c`,
//! `.inc`, etc.) makes `migrate run` fail closed before folding or emitting
//! any patch, unless explicitly listed under `--unobserved` (configurations
//! outside the claim). `--readonly` does not escape this check. Unread owned
//! headers are counted and listed in `summary.json` without refusing.

use super::*;

fn run_closure_case(
    tag: &str,
    files: &[(&str, &str)],
    cdb_tus: &[&str],
    readonly_rels: &[&str],
    unobserved_rels: &[&str],
) -> (case_scratch::Scratch, PathBuf, i32, String, String) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for (rel, content) in files {
        let p = src.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&p, content).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), cdb_tus);
    let mut args = os(&["migrate", "run", "--db"]);
    args.push(cdb.as_os_str().into());
    for a in ["--from", "legacy", "--to", "acme", "--owned"] {
        args.push(a.into());
    }
    args.push(src.as_os_str().into());
    for ro in readonly_rels {
        args.push("--readonly".into());
        args.push(src.join(ro).into_os_string());
    }
    for unobs in unobserved_rels {
        args.push("--unobserved".into());
        args.push(src.join(unobs).into_os_string());
    }
    for (flag, name) in [
        ("--store", "store"),
        ("--rounds-dir", "rounds"),
        ("--summary", "summary.json"),
        ("--vfs", "vfs.json"),
        ("--declared", "declared.decl"),
        ("--patch", "final.patch"),
    ] {
        args.push(flag.into());
        args.push(root.join(name).into_os_string());
    }
    args.push("-j".into());
    args.push("1".into());
    args.extend(one_pass(&[]));
    let (rc, so, se) = run_slip_env(&args, Some("1"));
    (root, src, rc, so, se)
}

fn compile_and_link(root: &Path, src: &Path, tus: &[&str], use_vfs: bool) -> i32 {
    let prog = root.join(if use_vfs { "prog-post" } else { "prog-pre" });
    let mut clang = oracle::oracle().link();
    clang.arg("-std=c++20");
    clang.arg(format!("-I{}", src.display()));
    if use_vfs {
        clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
    }
    for tu in tus {
        clang.arg(src.join(tu));
    }
    let out = clang.arg("-o").arg(&prog).output().unwrap();
    assert!(
        out.status.success(),
        "clang++ link failed (use_vfs={use_vfs}):\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    proc::program(&prog).status().unwrap().code().unwrap()
}

/// Demangle shape: an unused declaration in an owned header whose out-of-line
/// definition lives in an owned `.cpp` file not compiled by the run. Fails
/// closed at run level, listing `def.cpp`, and emits no patch.
#[test]
fn unused_decl_defined_in_uncompiled_owned_file_refuses_run() {
    let h = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
    let def = "#include \"h.h\"\nint legacy::used_one() { return 40; }\n\
               int legacy::unused_one() { return 2; }\n";
    let (root, _src, rc, so, se) = run_closure_case(
        "cg-refuse-unused-decl",
        &[("h.h", h), ("user.cpp", user), ("def.cpp", def)],
        &["user.cpp"],
        &[],
        &[],
    );
    assert_eq!(rc, 2, "must refuse uncompiled owned source (stdout={so}\nstderr={se})");
    assert!(se.contains("closure_gap"), "stderr must name closure_gap: {se}");
    assert!(se.contains("def.cpp"), "stderr must list uncompiled def.cpp: {se}");
    assert!(!root.join("final.patch").exists(), "refused run must emit no patch");
}

/// Member shape: an owned class defined in a header whose unused member is
/// defined out of line in an owned `.cpp` file not compiled by the run. Fails
/// closed at run level, listing `v.cpp`, and emits no patch.
#[test]
fn class_with_member_defined_in_uncompiled_owned_file_refuses_run() {
    let v_h = "#pragma once\nnamespace legacy {\nstruct Value {\n  int f();\n};\n}\n";
    let t = "#include \"v.h\"\nint main() { legacy::Value v; (void)v; return 0; }\n";
    let v_cpp = "#include \"v.h\"\nnamespace legacy {\nint Value::f() { return 41; }\n}\n";
    let (root, _src, rc, so, se) = run_closure_case(
        "cg-refuse-unused-member",
        &[("v.h", v_h), ("t.cpp", t), ("v.cpp", v_cpp)],
        &["t.cpp"],
        &[],
        &[],
    );
    assert_eq!(rc, 2, "must refuse uncompiled owned source (stdout={so}\nstderr={se})");
    assert!(se.contains("closure_gap"), "stderr must name closure_gap: {se}");
    assert!(se.contains("v.cpp"), "stderr must list uncompiled v.cpp: {se}");
    assert!(!root.join("final.patch").exists(), "refused run must emit no patch");
}

/// Passing twin: when `def.cpp` is compiled in the run, both declarations and
/// definitions move together, and the post image compiles, links, and runs.
#[test]
fn compiled_defining_file_in_run_moves_and_links() {
    let h = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
    let def = "#include \"h.h\"\nint legacy::used_one() { return 40; }\n\
               int legacy::unused_one() { return 2; }\n";
    let (root, src, rc, so, se) = run_closure_case(
        "cg-compiled-def",
        &[("h.h", h), ("user.cpp", user), ("def.cpp", def)],
        &["user.cpp", "def.cpp"],
        &[],
        &[],
    );
    assert_eq!(rc, 0, "stdout={so}\nstderr={se}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("namespace acme"), "{patch}");
    assert_eq!(compile_and_link(&root, &src, &["user.cpp", "def.cpp"], false), 0);
    assert_eq!(compile_and_link(&root, &src, &["user.cpp", "def.cpp"], true), 0);
}

/// Sources compiled via `#include` (e.g. unity builds like `gtest-all.cc`) are
/// recorded in Kiln's inputs and do not refuse; unread owned files declared
/// `--unobserved` do not refuse and are recorded in `summary.json`.
#[test]
fn included_source_and_unobserved_file_do_not_refuse() {
    let h = "#pragma once\nnamespace legacy {\nint helper();\n}\n";
    let part_cc = "#include \"h.h\"\nnamespace legacy { int helper() { return 7; } }\n";
    let all_cc = "#include \"part.cc\"\nint main() { return legacy::helper() == 7 ? 0 : 1; }\n";
    let plat_c = "int platform_only(void) { return 0; }\n";
    let (root, src, rc, so, se) = run_closure_case(
        "cg-unobs-and-included",
        &[("h.h", h), ("part.cc", part_cc), ("all.cc", all_cc), ("plat/plat.c", plat_c)],
        &["all.cc"],
        &[],
        &["plat"],
    );
    assert_eq!(rc, 0, "stdout={so}\nstderr={se}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("namespace acme"), "{patch}");
    assert!(!patch.contains("plat.c"), "unobserved file must be untouched:\n{patch}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_u64(&summary, "unobserved_count"), Some(1));
    let unobs = strs(&summary, "unobserved_files");
    assert_eq!(unobs.len(), 1);
    assert!(unobs[0].ends_with("plat/plat.c"), "{unobs:?}");
    assert_eq!(compile_and_link(&root, &src, &["all.cc"], true), 0);
}

/// `--readonly` does NOT escape the run-level closure check: an unread defining
/// file under an `--owned` root still refuses unless declared `--unobserved`.
#[test]
fn readonly_does_not_escape_closure_gap_refusal() {
    let h = "#pragma once\nnamespace legacy {\nint helper();\n}\n";
    let all_cc = "#include \"h.h\"\nnamespace legacy { int helper() { return 7; } }\n\
                  int main() { return legacy::helper() == 7 ? 0 : 1; }\n";
    let ro_c = "int platform_only(void) { return 0; }\n";
    let (root, _src, rc, so, se) = run_closure_case(
        "cg-ro-no-escape",
        &[("h.h", h), ("all.cc", all_cc), ("ro/plat.c", ro_c)],
        &["all.cc"],
        &["ro"],
        &[],
    );
    assert_eq!(rc, 2, "readonly must not escape closure check (stdout={so}\nstderr={se})");
    assert!(se.contains("closure_gap:") && se.contains("plat.c"), "{se}");
    assert!(!root.join("final.patch").exists());
}

/// Platform `.inc` shape (`lib/Support/{Unix,Windows}/*.inc`): one platform's
/// `.inc` is included and read by Kiln, the other's is never read. Without
/// `--unobserved`, the run must fail closed listing `win/impl.inc`. Even
/// `--readonly` on `win` must not escape this check.
#[test]
fn uncompiled_owned_inc_defining_file_refuses() {
    let h = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
    let impl_cpp = "#include \"h.h\"\n#ifdef OTHER_PLATFORM\n#include \"win/impl.inc\"\n\
                    #else\n#include \"unix/impl.inc\"\n#endif\n";
    let inc =
        "namespace legacy {\nint used_one() { return 40; }\nint unused_one() { return 2; }\n}\n";
    let files = [
        ("h.h", h),
        ("user.cpp", user),
        ("impl.cpp", impl_cpp),
        ("unix/impl.inc", inc),
        ("win/impl.inc", inc),
    ];

    for (tag, ro) in [("cg-inc-refuse", &[][..]), ("cg-inc-ro-still-refuses", &["win"][..])] {
        let (root, src, rc, so, se) =
            run_closure_case(tag, &files, &["user.cpp", "impl.cpp"], ro, &[]);
        if rc == 0 {
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            let out = oracle::oracle()
                .link()
                .arg("-std=c++20")
                .arg("-DOTHER_PLATFORM")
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
                "{tag}: run did not refuse (rc 0); other-platform link {:?}:\n{}\npatch:\n{patch}",
                out.status.code(),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        assert_eq!(rc, 2, "{tag}: stdout={so}\nstderr={se}");
        assert!(se.contains("closure_gap:") && se.contains("win/impl.inc"), "{tag}: {se}");
        assert!(!root.join("final.patch").exists(), "{tag}: refused run must emit no patch");
    }
}

/// Declaring `win` under `--unobserved` allows the Linux configuration to run,
/// leaves `win/impl.inc` untouched, lists it in `summary.json`, and produces a
/// linking post-image for the observed configuration.
#[test]
fn unobserved_inc_file_is_untouched_and_reported() {
    let h = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
    let impl_cpp = "#include \"h.h\"\n#ifdef OTHER_PLATFORM\n#include \"win/impl.inc\"\n\
                    #else\n#include \"unix/impl.inc\"\n#endif\n";
    let inc =
        "namespace legacy {\nint used_one() { return 40; }\nint unused_one() { return 2; }\n}\n";
    let (root, src, rc, so, se) = run_closure_case(
        "cg-inc-unobserved",
        &[
            ("h.h", h),
            ("user.cpp", user),
            ("impl.cpp", impl_cpp),
            ("unix/impl.inc", inc),
            ("win/impl.inc", inc),
        ],
        &["user.cpp", "impl.cpp"],
        &[],
        &["win"],
    );
    assert_eq!(rc, 0, "stdout={so}\nstderr={se}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("unix/impl.inc"), "observed unix/impl.inc must move:\n{patch}");
    assert!(!patch.contains("win/impl.inc"), "unobserved win/impl.inc must be untouched:\n{patch}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_u64(&summary, "unobserved_count"), Some(1));
    let unobs = strs(&summary, "unobserved_files");
    assert_eq!(unobs.len(), 1);
    assert!(unobs[0].ends_with("win/impl.inc"), "{unobs:?}");
    assert_eq!(compile_and_link(&root, &src, &["user.cpp", "impl.cpp"], true), 0);
}

/// Unread owned headers (`.h`/`.def`) are counted and listed in `summary.json`
/// without refusing the run.
#[test]
fn unread_owned_header_is_reported_without_refusal() {
    let h = "#pragma once\nnamespace legacy {\ninline int used() { return 40; }\n}\n";
    let unused_h =
        "#pragma once\nnamespace legacy {\ninline int never_included() { return 1; }\n}\n";
    let unused_def = "HANDLE_ITEM(Foo)\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used() == 40 ? 0 : 1; }\n";
    let (root, _src, rc, so, se) = run_closure_case(
        "cg-unread-headers",
        &[("h.h", h), ("unused.h", unused_h), ("items.def", unused_def), ("user.cpp", user)],
        &["user.cpp"],
        &[],
        &[],
    );
    assert_eq!(rc, 0, "unread headers must not refuse (stdout={so}\nstderr={se})");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_u64(&summary, "unobserved_count"), Some(0));
    assert_eq!(get_u64(&summary, "unread_owned_headers_count"), Some(2));
    let unread = strs(&summary, "unread_owned_headers");
    assert_eq!(unread.len(), 2, "{unread:?}");
    assert!(unread.iter().any(|p| p.ends_with("unused.h")), "{unread:?}");
    assert!(unread.iter().any(|p| p.ends_with("items.def")), "{unread:?}");
}

/// An owned header declaration whose definition lives outside `--owned` stays
/// by S2 and names its declaring file with `decl=<file>` in `stay-explain`.
#[test]
fn s2_stayer_reports_decl_file_in_stay_explain() {
    let h = "#pragma once\nnamespace legacy {\nint external_fn();\ninline int mover() { return 1; }\n}\n";
    let user =
        "#include \"h.h\"\nint main() { return legacy::external_fn() + legacy::mover() - 42; }\n";
    let (root, src, rc, so, se) =
        run_closure_case("cg-s2-decl", &[("h.h", h), ("user.cpp", user)], &["user.cpp"], &[], &[]);
    assert_eq!(rc, 0, "stdout={so}\nstderr={se}");
    let ext = root.join("ext.cpp");
    fs::write(&ext, "namespace legacy { int external_fn() { return 41; } }\n").unwrap();
    let explain = fs::read_to_string(root.join("store/stay-explain.1")).unwrap();
    let s2_line = explain
        .lines()
        .find(|l| l.starts_with("S2\tdeclared_only\tlegacy::external_fn()"))
        .unwrap_or_else(|| panic!("missing S2 line in stay-explain:\n{explain}"));
    assert!(s2_line.contains("\tdecl="), "S2 row must use decl=<file>: {s2_line}");
    assert!(s2_line.ends_with("h.h"), "S2 row must name declaring header h.h: {s2_line}");

    // Post image links cleanly against external unowned provider.
    let prog = root.join("prog-ext");
    let out = oracle::oracle()
        .link()
        .arg("-std=c++20")
        .arg(format!("-I{}", src.display()))
        .arg("-ivfsoverlay")
        .arg(root.join("vfs.json"))
        .arg(src.join("user.cpp"))
        .arg(&ext)
        .arg("-o")
        .arg(&prog)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(proc::program(&prog).status().unwrap().code(), Some(0));
}

/// An uncompiled owned `.cc` defining file must refuse the run.
#[test]
fn uncompiled_owned_cc_defining_file_refuses() {
    let h = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
    let def = "#include \"h.h\"\nint legacy::used_one() { return 40; }\n\
               int legacy::unused_one() { return 2; }\n";
    let (root, _src, rc, so, se) = run_closure_case(
        "cg-cc-refuse",
        &[("h.h", h), ("user.cpp", user), ("def.cc", def)],
        &["user.cpp"],
        &[],
        &[],
    );
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("closure_gap:") && se.contains("def.cc"), "{se}");
    assert!(!root.join("final.patch").exists());
}

/// An uncompiled owned `.c` file must refuse the run.
#[test]
fn uncompiled_owned_c_file_refuses() {
    let h = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
    let def = "#include \"h.h\"\nint legacy::used_one() { return 40; }\n\
               int legacy::unused_one() { return 2; }\n";
    let c = "int legacy_c_helper(void) { return 0; }\n";
    let (root, _src, rc, so, se) = run_closure_case(
        "cg-c-refuse",
        &[("h.h", h), ("user.cpp", user), ("def.cpp", def), ("plat.c", c)],
        &["user.cpp", "def.cpp"],
        &[],
        &[],
    );
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("closure_gap:") && se.contains("plat.c"), "{se}");
    assert!(!root.join("final.patch").exists());
}

/// A defining file present in the compilation database but deselected by
/// `--only` is not compiled by the run and must refuse.
#[test]
fn defining_unit_deselected_by_only_refuses() {
    let h = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
    let def = "#include \"h.h\"\nint legacy::used_one() { return 40; }\n\
               int legacy::unused_one() { return 2; }\n";
    let root = test_root("cg-only-deselect");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("h.h"), h).unwrap();
    fs::write(src.join("user.cpp"), user).unwrap();
    fs::write(src.join("def.cpp"), def).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["user.cpp", "def.cpp"]);
    let mut args = os(&["migrate", "run", "--db"]);
    args.push(cdb.as_os_str().into());
    args.extend(os(&["--only", "user.cpp", "--from", "legacy", "--to", "acme", "--owned"]));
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
    args.extend(one_pass(&[]));
    let (rc, so, se) = run_slip_env(&args, Some("1"));
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("closure_gap:") && se.contains("def.cpp"), "{se}");
    assert!(!root.join("final.patch").exists());
}

/// A symlinked `.cpp` file pointing to an already-compiled owned file
/// canonicalizes via `real_path` to the compiled path and is not falsely
/// refused as uncompiled.
#[cfg(unix)]
#[test]
fn symlink_to_compiled_owned_file_resolves_via_real_path() {
    let h = "#pragma once\nnamespace legacy {\nint used_one();\n}\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
    let def = "#include \"h.h\"\nint legacy::used_one() { return 40; }\n";
    let root = test_root("cg-symlink-canon");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("h.h"), h).unwrap();
    fs::write(src.join("user.cpp"), user).unwrap();
    fs::write(src.join("def.cpp"), def).unwrap();
    std::os::unix::fs::symlink(src.join("def.cpp"), src.join("alias.cpp")).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["user.cpp", "def.cpp"]);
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
    args.extend(one_pass(&[]));
    let (rc, so, se) = run_slip_env(&args, Some("1"));
    assert_eq!(rc, 0, "symlink to compiled def.cpp must not refuse: stdout={so}\nstderr={se}");
    assert!(root.join("final.patch").exists());
}

/// A compile-database unit deselected by `--only` belongs to an observed
/// configuration and must refuse even if covered by `--unobserved`.
#[test]
fn closure_unobserved_database_unit_does_not_escape_closure_check() {
    let h = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
    let def = "#include \"h.h\"\nint legacy::used_one() { return 40; }\n\
               int legacy::unused_one() { return 2; }\n";
    let root = test_root("cg-unobs-cdb-unit");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("h.h"), h).unwrap();
    fs::write(src.join("user.cpp"), user).unwrap();
    fs::write(src.join("def.cpp"), def).unwrap();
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
    args.extend(one_pass(&[]));
    let (rc, so, se) = run_slip_env(&args, Some("1"));
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("closure_gap:") && se.contains("def.cpp"), "{se}");
    assert!(!root.join("final.patch").exists());
}

/// `--unobserved src/win` covers paths under `win/`, not a sibling directory
/// whose name merely starts with `win` (`winx/impl.inc`).
#[test]
fn closure_unobserved_prefix_does_not_cover_name_sibling() {
    let h = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
    let impl_cpp = "#include \"h.h\"\n#ifdef OTHER_PLATFORM\n#include \"winx/impl.inc\"\n\
                    #else\n#include \"unix/impl.inc\"\n#endif\n";
    let inc =
        "namespace legacy {\nint used_one() { return 40; }\nint unused_one() { return 2; }\n}\n";
    let (root, _src, rc, so, se) = run_closure_case(
        "cg-unobs-prefix-boundary",
        &[
            ("h.h", h),
            ("user.cpp", user),
            ("impl.cpp", impl_cpp),
            ("unix/impl.inc", inc),
            ("winx/impl.inc", inc),
            ("win/README.md", "other platform\n"),
        ],
        &["user.cpp", "impl.cpp"],
        &[],
        &["win"],
    );
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("closure_gap:") && se.contains("winx/impl.inc"), "{se}");
    assert!(!root.join("final.patch").exists());
}

/// An excluded compile-database entry (e.g. a `clang-cl` entry recorded in
/// `plan.excluded`, whether its `file` is spelled absolute or relative to
/// `directory`) belongs to an observed configuration and cannot be waived by
/// `--unobserved`.
#[test]
fn closure_unobserved_excluded_database_entry_does_not_escape_closure_check() {
    let h = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
    let def = "#include \"h.h\"\nint legacy::used_one() { return 40; }\n\
               int legacy::unused_one() { return 2; }\n";
    for (tag, spell_relative) in [("abs", false), ("rel", true)] {
        let root = test_root(&format!("cg-unobs-excl-{tag}"));
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("h.h"), h).unwrap();
        fs::write(src.join("user.cpp"), user).unwrap();
        fs::write(src.join("def.cpp"), def).unwrap();
        let dir_s = src.to_string_lossy();
        let def_file =
            if spell_relative { "def.cpp".to_owned() } else { format!("{dir_s}/def.cpp") };
        let cc = oracle::oracle().as_command_word().to_string_lossy().into_owned();
        let cdb = src.join("compile_commands.json");
        fs::write(
            &cdb,
            format!(
                "[\n  {{\"directory\": \"{dir_s}\", \"file\": \"{dir_s}/user.cpp\", \"arguments\": \
                 [\"{cc}\", \"-std=c++20\", \"-I{dir_s}\", \"-c\", \"{dir_s}/user.cpp\"]}},\n  \
                 {{\"directory\": \"{dir_s}\", \"file\": \"{def_file}\", \"arguments\": \
                 [\"clang-cl\", \"/std:c++20\", \"/c\", \"{def_file}\"]}}\n]\n"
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
            args.extend(one_pass(&["--allow-not-compiled=clang-cl"]));
            run_slip_env(&args, Some("1"))
        };
        let (rc0, so0, se0) = run("plain", false);
        assert_eq!(rc0, 2, "{tag} control: stdout={so0}\nstderr={se0}");
        assert!(se0.contains("closure_gap:") && se0.contains("def.cpp"), "{tag} control: {se0}");
        let (rc, so, se) = run("unobs", true);
        assert_eq!(rc, 2, "{tag}: stdout={so}\nstderr={se}");
        assert!(se.contains("closure_gap:") && se.contains("def.cpp"), "{tag}: {se}");
        assert!(!root.join("unobs-final.patch").exists(), "{tag}: must not emit patch");
    }
}

/// Multi-`--db` excluded-entry resolution: when a second compilation database
/// holds an excluded `clang-cl` entry at index 1 whose relative `file` is
/// resolved against its own `directory` (distinct from entry 0 and from the
/// first database), `--unobserved` must still refuse it as a database unit.
#[test]
fn closure_unobserved_excluded_entry_in_second_database_does_not_escape() {
    let h = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
    let def = "#include \"h.h\"\nint legacy::used_one() { return 40; }\n\
               int legacy::unused_one() { return 2; }\n";
    let root = test_root("cg-unobs-excl-second-db");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("h.h"), h).unwrap();
    fs::write(src.join("user.cpp"), user).unwrap();
    fs::write(src.join("def.cpp"), def).unwrap();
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
        args.extend(one_pass(&["--allow-not-compiled=clang-cl"]));
        run_slip_env(&args, Some("1"))
    };
    let (rc0, so0, se0) = run("plain", false);
    assert_eq!(rc0, 2, "control: stdout={so0}\nstderr={se0}");
    assert!(se0.contains("closure_gap:") && se0.contains("def.cpp"), "control: {se0}");
    let (rc, so, se) = run("unobs", true);
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(se.contains("closure_gap:") && se.contains("def.cpp"), "{se}");
    assert!(!root.join("unobs-final.patch").exists());
}

const LINK_H: &str = "#pragma once\nnamespace legacy {\nint f();\n}\n";
const LINK_DEF: &str = "#include \"h.h\"\nnamespace legacy {\nint f() { return 0; }\n}\n";
const LINK_USER: &str = "#include \"h.h\"\nint main() { return legacy::f(); }\n";

/// Runs `h.h`, `def.cpp` and `user.cpp` in the owned `src` (both units
/// compiled) with `--unobserved src/fixtures`. `files` and `links`
/// (`(link, target)`) are relative to the scratch root, so `shared/` is
/// outside every `--owned` and `--unobserved` path. `left_out` is one more
/// unit of the database, which `--only` leaves out of the run.
#[cfg(unix)]
fn run_link_case(
    tag: &str,
    files: &[(&str, &str)],
    links: &[(&str, &str)],
    left_out: Option<&str>,
) -> (case_scratch::Scratch, i32, String, String) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir_all(src.join("fixtures")).unwrap();
    let base = [("src/h.h", LINK_H), ("src/def.cpp", LINK_DEF), ("src/user.cpp", LINK_USER)];
    for (rel, content) in base.iter().chain(files) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, content).unwrap();
    }
    for (link, target) in links {
        let p = root.join(link);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(root.join(target), &p).unwrap();
    }
    let mut units = vec!["def.cpp", "user.cpp"];
    units.extend(left_out);
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &units);
    let mut args = os(&["migrate", "run", "--db"]);
    args.push(cdb.as_os_str().into());
    if left_out.is_some() {
        args.extend(os(&["--only", "def.cpp", "--only", "user.cpp"]));
    }
    args.extend(os(&["--from", "legacy", "--to", "acme", "--owned"]));
    args.push(src.as_os_str().into());
    args.push("--unobserved".into());
    args.push(src.join("fixtures").into_os_string());
    for (flag, name) in [
        ("--store", "store"),
        ("--rounds-dir", "rounds"),
        ("--summary", "summary.json"),
        ("--vfs", "vfs.json"),
        ("--declared", "declared.decl"),
        ("--patch", "final.patch"),
    ] {
        args.push(flag.into());
        args.push(root.join(name).into_os_string());
    }
    args.extend(os(&["-j", "1"]));
    args.extend(one_pass(&[]));
    let (rc, so, se) = run_slip_env(&args, Some("1"));
    (root, rc, so, se)
}

/// A symlink in an `--unobserved` owned directory whose target lies outside
/// every `--owned` and `--unobserved` path (a shared fixture linked into a test
/// directory) is unobserved at its own location: no `closure_gap`, and the
/// target is reported (spec/migrate.md "Run-level closure check", item 1).
#[cfg(unix)]
#[test]
fn symlink_in_unobserved_dir_to_outside_file_does_not_refuse() {
    let (root, rc, so, se) = run_link_case(
        "cg-link-unobs-outside",
        &[("shared/machines.ini", "[a]\nb=c\n")],
        &[("src/fixtures/machines.ini", "shared/machines.ini")],
        None,
    );
    assert_eq!(
        rc, 0,
        "a symlink in an unobserved directory must not refuse: stdout={so}\nstderr={se}"
    );
    assert!(!se.contains("closure_gap"), "stderr={se}");
    assert!(root.join("final.patch").exists());
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let unobs = strs(&summary, "unobserved_files");
    assert_eq!(unobs.len(), 1, "{unobs:?}");
    assert!(unobs[0].ends_with("/shared/machines.ini"), "{unobs:?}");
    assert_eq!(get_u64(&summary, "unread_owned_headers_count"), Some(0));
}

/// The same link in an owned directory that is not `--unobserved` refuses,
/// also when an unobserved directory links the same target: the waiver is of
/// one location, not of the target (spec/migrate.md "Run-level closure check",
/// item 3).
#[cfg(unix)]
#[test]
fn symlink_in_observed_dir_to_outside_file_refuses() {
    for (tag, links) in [
        ("one", &[("src/data/machines.ini", "shared/machines.ini")][..]),
        (
            "both",
            &[
                ("src/data/machines.ini", "shared/machines.ini"),
                ("src/fixtures/machines.ini", "shared/machines.ini"),
            ][..],
        ),
    ] {
        let (root, rc, so, se) = run_link_case(
            &format!("cg-link-obs-outside-{tag}"),
            &[("shared/machines.ini", "[a]\nb=c\n")],
            links,
            None,
        );
        assert_eq!(rc, 2, "{tag}: stdout={so}\nstderr={se}");
        assert!(
            se.contains("closure_gap: 1 owned file(s)") && se.contains("/shared/machines.ini"),
            "{tag}: {se}"
        );
        assert!(!root.join("final.patch").exists(), "{tag}: refused run must emit no patch");
    }
}

/// A symlink in an `--unobserved` directory waives nothing about a target that
/// is itself owned: an unread header stays an unread owned header and is not
/// reported as unobserved, and an unread `.inc` refuses (spec/migrate.md
/// "Run-level closure check", items 2 and 3).
#[cfg(unix)]
#[test]
fn symlink_in_unobserved_dir_to_unread_owned_file_keeps_its_verdict() {
    let unread = "#pragma once\nnamespace legacy {\ninline int g() { return 1; }\n}\n";
    let (root, rc, so, se) = run_link_case(
        "cg-link-unobs-owned-header",
        &[("src/unread.h", unread)],
        &[("src/fixtures/unread.h", "src/unread.h")],
        None,
    );
    assert_eq!(rc, 0, "stdout={so}\nstderr={se}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let headers = strs(&summary, "unread_owned_headers");
    assert_eq!(headers.len(), 1, "{headers:?}");
    assert!(headers[0].ends_with("/src/unread.h"), "{headers:?}");
    let unobs = strs(&summary, "unobserved_files");
    assert!(unobs.is_empty(), "an owned header is not unobserved through a link: {unobs:?}");

    let (root, rc, so, se) = run_link_case(
        "cg-link-unobs-owned-inc",
        &[("src/impl.inc", "namespace legacy {\nint g() { return 1; }\n}\n")],
        &[("src/fixtures/impl.inc", "src/impl.inc")],
        None,
    );
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(
        se.contains("closure_gap: 1 owned file(s)") && se.contains("/src/impl.inc"),
        "stderr={se}"
    );
    assert!(!root.join("final.patch").exists(), "refused run must emit no patch");
}

/// A link in an `--unobserved` directory to the main file of a database unit
/// refuses although the target is outside `--owned`: a unit that `--only` leaves
/// out belongs to an observed configuration (spec/migrate.md "Run-level closure
/// check", item 1, the exception).
#[cfg(unix)]
#[test]
fn symlink_in_unobserved_dir_to_database_unit_refuses() {
    let (root, rc, so, se) = run_link_case(
        "cg-link-unobs-db-unit",
        &[("shared/extra.cpp", "namespace legacy {\nint g() { return 1; }\n}\n")],
        &[("src/fixtures/extra.cpp", "shared/extra.cpp")],
        Some("../shared/extra.cpp"),
    );
    assert_eq!(rc, 2, "stdout={so}\nstderr={se}");
    assert!(
        se.contains("closure_gap: 1 owned file(s)") && se.contains("/shared/extra.cpp"),
        "stderr={se}"
    );
    assert!(!root.join("final.patch").exists(), "refused run must emit no patch");
}
