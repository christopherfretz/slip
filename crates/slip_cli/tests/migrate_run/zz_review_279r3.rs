//! Review probe (round 3): the EpochTracker reduction with a `sys/cdefs.h`
//! stand-in in the direction glibc has it (the C++ arm opens `extern "C" {`,
//! the C arm defines the macros empty), used by a shared header both commands
//! read. Records what A6 does with the C-taken `#else` arm.
use std::path::Path;

use super::{Value, fs, get_field, get_str, get_u64, json, oracle, os, run_slip_env, test_root};

fn write_db<'a>(
    dir: &Path,
    db: &Path,
    entries: impl IntoIterator<Item = (&'a Path, &'a [&'a str])>,
) {
    let clang = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let dir_s = dir.to_string_lossy();
    let mut rows = Vec::new();
    for (file, flags) in entries {
        let is_c = file.extension().is_some_and(|ext| ext == "c");
        let mut args = vec![clang.clone()];
        if is_c {
            args.extend(["-x".to_owned(), "c".to_owned(), "-std=c11".to_owned()]);
        } else {
            args.push("-std=c++17".to_owned());
        }
        args.push(format!("-I{dir_s}"));
        args.extend(flags.iter().map(|flag| (*flag).to_owned()));
        args.extend(["-c".to_owned(), file.to_string_lossy().into_owned()]);
        let quoted: Vec<_> = args.iter().map(|arg| format!("\"{arg}\"")).collect();
        rows.push(format!(
            "  {{\"directory\": \"{dir_s}\", \"file\": \"{}\", \"arguments\": [{}]}}",
            file.display(),
            quoted.join(", "),
        ));
    }
    fs::write(db, format!("[\n{}\n]\n", rows.join(",\n"))).unwrap();
}

fn run_migrate_unlisted_readonly(
    root: &Path,
    prefix: &str,
    db: &Path,
    owned: &[&Path],
    policy: &Path,
    placement_assumptions: bool,
) -> (Value, String) {
    let summary = root.join(format!("{prefix}summary.json"));
    let patch_path = root.join(format!("{prefix}change.patch"));
    let vfs = root.join(format!("{prefix}vfs.json"));
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--closed-world",
        "--unlisted-readonly",
    ]);
    if placement_assumptions {
        args.push("--placement-assumptions".into());
    }
    args.extend(["--db".into(), db.as_os_str().to_owned()]);
    for path in owned {
        args.extend(["--owned".into(), path.as_os_str().to_owned()]);
    }
    for (name, path) in [
        ("--policy", policy),
        ("--store", &root.join(format!("{prefix}store"))),
        ("--summary", &summary),
        ("--patch", &patch_path),
        ("--vfs", &vfs),
    ] {
        args.extend([name.into(), path.as_os_str().to_owned()]);
    }
    let (rc, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(rc, 0, "{out}\n{err}");
    let report = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let patch = fs::read_to_string(&patch_path).unwrap_or_default();
    (report, patch)
}

const ABI_BREAKING_VISIBILITY_H: &str = "#ifndef ABI_BREAKING_H\n\
#define ABI_BREAKING_H\n\
#if defined(__cplusplus) && defined(__has_cpp_attribute)\n\
#define LLVM_HAS_CPP_ATTRIBUTE(x) __has_cpp_attribute(x)\n\
#else\n\
#define LLVM_HAS_CPP_ATTRIBUTE(x) 0\n\
#endif\n\
#if LLVM_HAS_CPP_ATTRIBUTE(gnu::visibility)\n\
#define LLVM_ATTR_VIS_DEFAULT [[gnu::visibility(\"default\")]]\n\
#elif __has_attribute(visibility)\n\
#define LLVM_ATTR_VIS_DEFAULT __attribute__((visibility(\"default\")))\n\
#else\n\
#define LLVM_ATTR_VIS_DEFAULT\n\
#endif\n\
#define LLVM_ENABLE_ABI_BREAKING_CHECKS 0\n\
#if !defined(LLVM_DISABLE_ABI_BREAKING_CHECKS_ENFORCING) || !LLVM_DISABLE_ABI_BREAKING_CHECKS_ENFORCING\n\
#if defined(_MSC_VER)\n\
#elif defined(_WIN32)\n\
#elif defined(__cplusplus)\n\
#if !(defined(_AIX) && defined(__GNUC__) && !defined(__clang__))\n\
#define LLVM_HIDDEN_VISIBILITY __attribute__((visibility(\"hidden\")))\n\
#else\n\
#define LLVM_HIDDEN_VISIBILITY\n\
#endif\n\
namespace legacy {\n\
#if LLVM_ENABLE_ABI_BREAKING_CHECKS\n\
extern int EnableABIBreakingChecks;\n\
LLVM_HIDDEN_VISIBILITY __attribute__((weak)) int *VerifyEnable = &EnableABIBreakingChecks;\n\
#else\n\
extern int DisableABIBreakingChecks;\n\
LLVM_HIDDEN_VISIBILITY __attribute__((weak)) int *VerifyDisable = &DisableABIBreakingChecks;\n\
#endif\n\
}\n\
#undef LLVM_HIDDEN_VISIBILITY\n\
#endif\n\
#endif\n\
#endif\n";

const GLIBC_CDEFS_LIKE_H: &str = "#pragma once\n\
#ifdef __cplusplus\n\
#define CDEFS_BEGIN extern \"C\" {\n\
#define CDEFS_END }\n\
#else\n\
#define CDEFS_BEGIN\n\
#define CDEFS_END\n\
#endif\n";

const STDLIB_LIKE_H: &str = "#pragma once\n\
#include \"cdefs_like.h\"\n\
CDEFS_BEGIN\n\
int c_abs(int);\n\
CDEFS_END\n";

fn epoch_fixture(name: &str) -> (Value, String, Value, String) {
    let root = test_root(name);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("abi_breaking.h"), ABI_BREAKING_VISIBILITY_H).unwrap();
    fs::write(src.join("cdefs_like.h"), GLIBC_CDEFS_LIKE_H).unwrap();
    fs::write(src.join("stdlib_like.h"), STDLIB_LIKE_H).unwrap();
    fs::write(src.join("cstdint_like.h"), "#pragma once\n#include \"stdlib_like.h\"\n").unwrap();
    let epoch = src.join("epoch_tracker.h");
    fs::write(
        &epoch,
        "#ifndef EPOCH_TRACKER_H\n\
         #define EPOCH_TRACKER_H\n\
         #include \"abi_breaking.h\"\n\
         #include \"cstdint_like.h\"\n\
         namespace legacy {\n\
         #if LLVM_ENABLE_ABI_BREAKING_CHECKS\n\
         class DebugEpochBase {\n\
           unsigned long long Epoch = 0;\n\
         public:\n\
           void incrementEpoch() { ++Epoch; }\n\
         };\n\
         #else\n\
         class DebugEpochBase {\n\
         public:\n\
           void incrementEpoch() {}\n\
         };\n\
         #endif\n\
         inline int epoch_mover() { return 1; }\n\
         }\n\
         #endif\n",
    )
    .unwrap();
    let test_tu = src.join("vfs_test.cpp");
    let c_tu = src.join("regcomp.c");
    fs::write(
        &test_tu,
        "#include \"epoch_tracker.h\"\n\
         namespace legacy { int DisableABIBreakingChecks = 0; }\n\
         int main() {\n\
           legacy::DebugEpochBase d;\n\
           d.incrementEpoch();\n\
           return legacy::epoch_mover() - 1;\n\
         }\n",
    )
    .unwrap();
    fs::write(&c_tu, "#include \"stdlib_like.h\"\nint regcomp_stub(void) { return c_abs(0); }\n").unwrap();
    let policy = root.join("policy");
    fs::write(
        &policy,
        "stay legacy::DebugEpochBase\nstay legacy::DisableABIBreakingChecks\nstay legacy::VerifyDisable\n",
    )
    .unwrap();
    let db = root.join("compile_commands.json");
    write_db(
        &src,
        &db,
        [(test_tu.as_path(), &["-DNDEBUG"][..]), (c_tu.as_path(), &["-DNDEBUG"][..])],
    );
    let owned = [epoch.as_path(), test_tu.as_path(), c_tu.as_path()];
    let (ctrl, ctrl_patch) = run_migrate_unlisted_readonly(&root, "ctrl-", &db, &owned, &policy, false);
    let (report, patch) = run_migrate_unlisted_readonly(&root, "", &db, &owned, &policy, true);
    (ctrl, ctrl_patch, report, patch)
}

/// Records, for the glibc-direction stand-in, the control's wrap causes and the
/// A6 summary with placement assumptions; asserts the move with assumptions.
#[test]
fn zz_epoch_tracker_glibc_direction_cdefs() {
    let (ctrl, ctrl_patch, report, patch) = epoch_fixture("zz-r3-epoch-glibc");
    let rounds = get_field(&ctrl, "rounds").unwrap().as_array().unwrap();
    eprintln!("ZZ ctrl wrap_causes: {:?}", get_field(&rounds[0], "wrap_causes"));
    eprintln!("ZZ ctrl pins_added: {:?}", get_u64(&ctrl, "pins_added"));
    eprintln!("ZZ ctrl moved: {}", ctrl_patch.contains("acme::epoch_mover()"));
    let a6 = get_field(get_field(&report, "assumptions").unwrap(), "a6").unwrap();
    eprintln!("ZZ a6: {a6:?}");
    eprintln!("ZZ pins_added: {:?}", get_u64(&report, "pins_added"));
    let rounds = get_field(&report, "rounds").unwrap().as_array().unwrap();
    eprintln!("ZZ wrap_causes: {:?}", get_field(&rounds[0], "wrap_causes"));
    let closed_else = get_field(a6, "closed").unwrap().as_array().unwrap().iter().any(|arm| {
        get_str(arm, "file").is_some_and(|f| f.ends_with("cdefs_like.h"))
            && get_str(arm, "condition_text") == Some("#else")
    });
    eprintln!("ZZ cdefs #else closed: {closed_else}");
    assert_eq!(get_u64(&report, "pins_added"), Some(0), "{report:?}");
    assert!(patch.contains("acme::epoch_mover()"), "{patch}");
    let _ = Value::Bool(true);
    let _ = json::parse(b"null");
}


/// Same EpochTracker reduction, but with the real system headers: the header
/// includes the real `<cstdint>` and the C command reads the real
/// `<sys/types.h>` (both reach glibc's `sys/cdefs.h`). Records what A6 does.
#[test]
fn zz_epoch_tracker_real_system_headers() {
    let root = test_root("zz-r3-epoch-real");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("abi_breaking.h"), ABI_BREAKING_VISIBILITY_H).unwrap();
    let epoch = src.join("epoch_tracker.h");
    fs::write(
        &epoch,
        "#ifndef EPOCH_TRACKER_H\n\
         #define EPOCH_TRACKER_H\n\
         #include \"abi_breaking.h\"\n\
         #include <cstdint>\n\
         namespace legacy {\n\
         #if LLVM_ENABLE_ABI_BREAKING_CHECKS\n\
         class DebugEpochBase {\n\
           uint64_t Epoch = 0;\n\
         public:\n\
           void incrementEpoch() { ++Epoch; }\n\
         };\n\
         #else\n\
         class DebugEpochBase {\n\
         public:\n\
           void incrementEpoch() {}\n\
         };\n\
         #endif\n\
         inline int epoch_mover() { return 1; }\n\
         }\n\
         #endif\n",
    )
    .unwrap();
    let test_tu = src.join("vfs_test.cpp");
    let c_tu = src.join("regcomp.c");
    fs::write(
        &test_tu,
        "#include \"epoch_tracker.h\"\n\
         namespace legacy { int DisableABIBreakingChecks = 0; }\n\
         int main() {\n\
           legacy::DebugEpochBase d;\n\
           d.incrementEpoch();\n\
           return legacy::epoch_mover() - 1;\n\
         }\n",
    )
    .unwrap();
    fs::write(&c_tu, "#include <sys/types.h>\n#include <stdint.h>\nint regcomp_stub(void) { return 0; }\n").unwrap();
    let policy = root.join("policy");
    fs::write(
        &policy,
        "stay legacy::DebugEpochBase\nstay legacy::DisableABIBreakingChecks\nstay legacy::VerifyDisable\n",
    )
    .unwrap();
    let db = root.join("compile_commands.json");
    write_db(
        &src,
        &db,
        [(test_tu.as_path(), &["-DNDEBUG"][..]), (c_tu.as_path(), &["-DNDEBUG"][..])],
    );
    let owned = [epoch.as_path(), test_tu.as_path(), c_tu.as_path()];
    let (ctrl, ctrl_patch) = run_migrate_unlisted_readonly(&root, "ctrl-", &db, &owned, &policy, false);
    let (report, patch) = run_migrate_unlisted_readonly(&root, "", &db, &owned, &policy, true);
    let rounds = get_field(&ctrl, "rounds").unwrap().as_array().unwrap();
    eprintln!("ZZREAL ctrl wrap_causes: {:?}", get_field(&rounds[0], "wrap_causes"));
    eprintln!("ZZREAL ctrl pins_added: {:?}", get_u64(&ctrl, "pins_added"));
    eprintln!("ZZREAL ctrl moved: {}", ctrl_patch.contains("acme::epoch_mover()"));
    let a6 = get_field(get_field(&report, "assumptions").unwrap(), "a6").unwrap();
    eprintln!("ZZREAL a6: {a6:?}");
    eprintln!("ZZREAL pins_added: {:?}", get_u64(&report, "pins_added"));
    let rounds = get_field(&report, "rounds").unwrap().as_array().unwrap();
    eprintln!("ZZREAL wrap_causes: {:?}", get_field(&rounds[0], "wrap_causes"));
    eprintln!("ZZREAL moved: {}", patch.contains("acme::epoch_mover()"));
    assert_eq!(get_u64(&report, "pins_added"), Some(0), "{report:?}");
    assert!(patch.contains("acme::epoch_mover()"), "{patch}");
}
