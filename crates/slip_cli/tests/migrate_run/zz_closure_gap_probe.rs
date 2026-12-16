//! Review probes for closure-gap handling (S2 / unrewritten owned defining files).
//! Each case keeps a defining `.cpp` under `--owned` but out of the compile
//! database, then compiles and links the post image (rewritten headers through the
//! VFS overlay plus the unrewritten defining file) with real clang++.

use super::*;

fn zz_run(
    tag: &str,
    files: &[(&str, &str)],
    cdb_tus: &[&str],
) -> (case_scratch::Scratch, PathBuf, Value) {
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
    let summary_path = root.join("summary.json");
    let mut args = os(&["migrate", "run", "--db"]);
    args.push(cdb.as_os_str().into());
    for a in ["--from", "legacy", "--to", "acme", "--owned"] {
        args.push(a.into());
    }
    args.push(src.as_os_str().into());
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
    let (rc, so, se) = run_slip_env(&args, Some("1"));
    assert_eq!(rc, 0, "{tag}: migrate run failed (rc={rc})\nstdout:\n{so}\nstderr:\n{se}");
    let summary = json::parse(&fs::read(&summary_path).unwrap()).unwrap();
    (root, src, summary)
}

/// Compiles and links every TU against the post image; `Err(stderr)` on failure.
fn zz_link(root: &Path, src: &Path, tus: &[&str]) -> Result<i32, String> {
    let prog = root.join("prog");
    let mut clang = oracle::oracle().link();
    clang.arg("-std=c++20");
    clang.arg(format!("-I{}", src.display()));
    clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
    for tu in tus {
        clang.arg(src.join(tu));
    }
    let out = clang.arg("-o").arg(&prog).output().unwrap();
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    Ok(proc::program(&prog).status().unwrap().code().unwrap())
}

fn zz_report(root: &Path, summary: &Value) -> String {
    let round = get_u64(summary, "rounds_run").unwrap_or(0);
    let gaps =
        fs::read_to_string(root.join(format!("store/closure-gaps.{round}"))).unwrap_or_default();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    format!(
        "closure_gap_count={:?}\nclosure-gaps:\n{gaps}\npatch:\n{patch}",
        get_u64(summary, "closure_gap_count")
    )
}

/// Attack (a), the Demangle shape: a function declared in an owned header that the
/// run's unit sees but does not call, with its (qualified, as in
/// lib/Demangle/ItaniumDemangle.cpp) out-of-line definition in an owned file no unit
/// of the run compiles. The brief: closure_gap, stays, the post image builds.
#[test]
fn zz_unused_decl_defined_in_uncompiled_owned_file_stays() {
    let h = "#pragma once\nnamespace legacy {\nint used_one();\nint unused_one();\n}\n";
    let user = "#include \"h.h\"\nint main() { return legacy::used_one() == 40 ? 0 : 1; }\n";
    // The defining file holds only the definitions (no other use of the names).
    let def = "#include \"h.h\"\nint legacy::used_one() { return 40; }\n\
               int legacy::unused_one() { return 2; }\n";
    let (root, src, summary) = zz_run(
        "zz-cg-unused-decl",
        &[("h.h", h), ("user.cpp", user), ("def.cpp", def)],
        &["user.cpp"],
    );
    let report = zz_report(&root, &summary);
    let link = zz_link(&root, &src, &["user.cpp", "def.cpp"]);
    assert_eq!(link, Ok(0), "post image must build and link\n{report}");
    assert_eq!(get_u64(&summary, "closure_gap_count"), Some(2), "{report}");
}

/// The member form: an owned class defined in a header (seen by the run's unit, used
/// only as a type), whose member is defined out of line in an owned file no unit of
/// the run compiles. The brief: closure_gap, stays, the post image builds.
#[test]
fn zz_class_with_member_defined_in_uncompiled_owned_file_stays() {
    let v_h = "#pragma once\nnamespace legacy {\nstruct Value {\n  int f();\n};\n}\n";
    let t = "#include \"v.h\"\nint main() { legacy::Value v; (void)v; return 0; }\n";
    // The defining file holds only the member's definition.
    let v_cpp = "#include \"v.h\"\nnamespace legacy {\nint Value::f() { return 41; }\n}\n";
    let (root, src, summary) =
        zz_run("zz-cg-unused-member", &[("v.h", v_h), ("t.cpp", t), ("v.cpp", v_cpp)], &["t.cpp"]);
    let report = zz_report(&root, &summary);
    let link = zz_link(&root, &src, &["t.cpp", "v.cpp"]);
    assert_eq!(link, Ok(0), "post image must build and link\n{report}");
    assert_eq!(get_u64(&summary, "closure_gap_count"), Some(1), "{report}");
}

/// The virtual arm the PR added to S2's member hold (`is_virtual ||`): a virtual,
/// never-called member defined in an uncompiled owned file. Holds at head; this
/// probe is run with and without that arm.
#[test]
fn zz_class_with_uncalled_virtual_member_defined_in_uncompiled_file_stays() {
    let v_h = "#pragma once\nnamespace legacy {\nstruct Base {\n  virtual int f();\n};\n}\n";
    let t = "#include \"v.h\"\nint call_t(legacy::Base &) { return 1; }\n";
    let v_cpp = "#include \"v.h\"\nnamespace legacy {\nint Base::f() { return 41; }\n}\n\
                 int call_t(legacy::Base &);\n\
                 int main() { legacy::Base b; return (call_t(b) + b.f() == 42) ? 0 : 1; }\n";
    let (root, src, summary) =
        zz_run("zz-cg-virtual", &[("v.h", v_h), ("t.cpp", t), ("v.cpp", v_cpp)], &["t.cpp"]);
    let report = zz_report(&root, &summary);
    let link = zz_link(&root, &src, &["t.cpp", "v.cpp"]);
    assert_eq!(link, Ok(0), "post image must build and link\n{report}");
    assert_eq!(get_u64(&summary, "closure_gap_count"), Some(1), "{report}");
}
