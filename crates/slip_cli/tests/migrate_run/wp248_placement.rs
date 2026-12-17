//! Cut-file-scoped A6 observed-configuration closure and A7 paste-product
//! closure over real C and C++ commands (`spec/migrate.md` §9.2).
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

fn run_migrate_assumptions(root: &Path, src: &Path, db: &Path, policy: &Path) -> (Value, String) {
    let summary = root.join("summary.json");
    let patch = root.join("change.patch");
    let vfs = root.join("vfs.json");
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
        "--placement-assumptions",
    ]);
    for (name, path) in [
        ("--db", db),
        ("--owned", src),
        ("--policy", policy),
        ("--store", &root.join("store")),
        ("--summary", &summary),
        ("--patch", &patch),
        ("--vfs", &vfs),
    ] {
        args.extend([name.into(), path.as_os_str().to_owned()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let report = json::parse(&fs::read(summary).unwrap()).unwrap();
    let patch_text = fs::read_to_string(patch).unwrap_or_default();
    (report, patch_text)
}

/// Reduced `regcomp.c` / `sys/cdefs.h` shape: a C translation unit activates
/// the `#else` arm of `#ifdef __cplusplus`, but its complete preprocessing
/// record proves it never reads the C++ header being edited. It must not veto
/// A6 closure for that header's cut.
#[test]
fn wp248_a6_c_tu_not_reading_cut_file_does_not_veto() {
    let root = test_root("wp248-c-tu");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("cdefs_like.h"),
        "#pragma once\n\
         #ifdef __cplusplus\n\
         #define CDEFS_BEGIN\n\
         #else\n\
         #define CDEFS_BEGIN struct c_only_tag {\n\
         #define CDEFS_END };\n\
         CDEFS_BEGIN int x; CDEFS_END\n\
         #endif\n",
    )
    .unwrap();
    fs::write(
        src.join("target.h"),
        "#pragma once\n\
         #include \"cdefs_like.h\"\n\
         namespace legacy {\n\
         inline int move() { return 1; }\n\
         inline int stay() { return 2; }\n\
         }\n",
    )
    .unwrap();
    let cpp = src.join("user.cpp");
    let c_tu = src.join("regcomp_like.c");
    fs::write(
        &cpp,
        "#include \"target.h\"\nint main() { return legacy::move() + legacy::stay() - 3; }\n",
    )
    .unwrap();
    fs::write(&c_tu, "#include \"cdefs_like.h\"\nint c_helper(void) { return 0; }\n").unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::stay()\n").unwrap();
    let db = root.join("compile_commands.json");
    write_db(&src, &db, [(cpp.as_path(), &[][..]), (c_tu.as_path(), &[][..])]);

    let (report, patch) = run_migrate_assumptions(&root, &src, &db, &policy);
    assert_eq!(get_u64(&report, "pins_added"), Some(0), "{report:?}");
    let a6 = get_field(get_field(&report, "assumptions").unwrap(), "a6").unwrap();
    assert!(
        get_field(a6, "closed")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .any(|row| get_str(row, "file").is_some_and(|f| f.ends_with("cdefs_like.h"))
                && get_str(row, "condition_text") == Some("#else")),
        "expected closed #else waiver in cdefs_like.h: {a6:?}"
    );
    assert!(
        get_field(a6, "refused").unwrap().as_array().unwrap().is_empty(),
        "C TU that never reads target.h must not veto A6: {a6:?}"
    );
    assert!(patch.contains("acme::move() + legacy::stay()"), "{patch}");
    assert_eq!(
        super::clang_runs_fixture(&cpp, &root.join("post"), Some(&root.join("vfs.json"))),
        0
    );
}

/// Reduced `gtest-all.cc` / `stdarg.h` shape: an unrelated C++ TU activates a
/// `#include` inside a shared header (`stdarg_like.h`) that the target TU skips
/// and waives via A6 `SkippedInclude`. Because the unrelated TU never reads
/// `target.h`, it does not veto `target.h`'s cut.
#[test]
fn wp248_a6_skipped_include_in_unrelated_tu_does_not_veto() {
    let root = test_root("wp248-stdarg");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("extra_arg.h"),
        "#define EXTRA_SCOPE_OPEN namespace hidden_extra {\n\
         #define EXTRA_SCOPE_CLOSE }\n\
         EXTRA_SCOPE_OPEN\n\
         inline int extra_arg_val() { return 1; }\n\
         EXTRA_SCOPE_CLOSE\n",
    )
    .unwrap();
    fs::write(
        src.join("stdarg_like.h"),
        "#ifdef NEED_EXTRA_ARG\n\
         #include \"extra_arg.h\"\n\
         #endif\n",
    )
    .unwrap();
    fs::write(
        src.join("target.h"),
        "#pragma once\n\
         #include \"stdarg_like.h\"\n\
         namespace legacy {\n\
         inline int move() { return 1; }\n\
         inline int stay() { return 2; }\n\
         }\n",
    )
    .unwrap();
    let target_tu = src.join("target.cpp");
    let gtest_tu = src.join("gtest_like.cpp");
    fs::write(
        &target_tu,
        "#include \"target.h\"\nint main() { return legacy::move() + legacy::stay() - 3; }\n",
    )
    .unwrap();
    fs::write(
        &gtest_tu,
        "#include \"stdarg_like.h\"\nint gtest_only() { return hidden_extra::extra_arg_val(); }\n",
    )
    .unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::stay()\n").unwrap();
    let db = root.join("compile_commands.json");
    write_db(
        &src,
        &db,
        [(target_tu.as_path(), &[][..]), (gtest_tu.as_path(), &["-DNEED_EXTRA_ARG"][..])],
    );

    let (report, patch) = run_migrate_assumptions(&root, &src, &db, &policy);
    assert_eq!(get_u64(&report, "pins_added"), Some(0), "{report:?}");
    let a6 = get_field(get_field(&report, "assumptions").unwrap(), "a6").unwrap();
    assert!(get_field(a6, "refused").unwrap().as_array().unwrap().is_empty(), "{a6:?}");
    assert!(
        get_field(a6, "closed")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .any(|row| get_str(row, "kind") == Some("skipped_include")),
        "expected closed skipped_include waiver: {a6:?}"
    );
    assert!(patch.contains("acme::move() + legacy::stay()"), "{patch}");
    assert_eq!(
        super::clang_runs_fixture(&target_tu, &root.join("post"), Some(&root.join("vfs.json"))),
        0
    );
}

/// Reduced `HAVE_SYS_STAT_H` / `FileSystem.h` shape: TU1 skips `#include
/// "stat_like.h"` in `fs_like.h` and waives it under A6, while TU2 defines
/// `HAVE_STAT_LIKE` so the `#include` is active — AND TU2 directly certifies
/// `fs_like.h`'s cut under its own active configuration. Both TUs wrap and
/// compile cleanly.
///
/// Regression guard: direct certification (condition 3) predates this PR and
/// the test passes on main. It pins that the cut-file scoping of condition 2
/// leaves condition 3 in force for a command that does read the cut file.
#[test]
fn wp248_a6_direct_certifier_with_active_include_does_not_veto() {
    let root = test_root("wp248-sys-stat");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("stat_like.h"),
        "#define STAT_OPEN struct StatLike {\n\
         #define STAT_CLOSE };\n\
         STAT_OPEN int mode; STAT_CLOSE\n",
    )
    .unwrap();
    fs::write(
        src.join("fs_like.h"),
        "#pragma once\n\
         #ifdef HAVE_STAT_LIKE\n\
         #include \"stat_like.h\"\n\
         #endif\n\
         namespace legacy {\n\
         inline int move() { return 1; }\n\
         inline int stay() { return 2; }\n\
         }\n",
    )
    .unwrap();
    let without_stat = src.join("without_stat.cpp");
    let with_stat = src.join("with_stat.cpp");
    fs::write(
        &without_stat,
        "#include \"fs_like.h\"\nint main() { return legacy::move() + legacy::stay() - 3; }\n",
    )
    .unwrap();
    fs::write(
        &with_stat,
        "#include \"fs_like.h\"\n\
         int check_stat() { StatLike s{0}; return s.mode + legacy::move() + legacy::stay(); }\n",
    )
    .unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::stay()\n").unwrap();
    let db = root.join("compile_commands.json");
    write_db(
        &src,
        &db,
        [(without_stat.as_path(), &[][..]), (with_stat.as_path(), &["-DHAVE_STAT_LIKE"][..])],
    );

    let (report, patch) = run_migrate_assumptions(&root, &src, &db, &policy);
    assert_eq!(get_u64(&report, "pins_added"), Some(0), "{report:?}");
    let a6 = get_field(get_field(&report, "assumptions").unwrap(), "a6").unwrap();
    assert!(
        get_field(a6, "closed")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .any(|row| get_str(row, "kind") == Some("skipped_include")),
        "expected closed skipped_include waiver in fs_like.h: {a6:?}"
    );
    assert!(get_field(a6, "refused").unwrap().as_array().unwrap().is_empty(), "{a6:?}");
    assert!(patch.contains("acme::move() + legacy::stay()"), "{patch}");
    let vfs = root.join("vfs.json");
    assert_eq!(super::clang_runs_fixture(&without_stat, &root.join("post"), Some(&vfs)), 0);
    let result = oracle::oracle()
        .compile()
        .args(["-std=c++17", "-fsyntax-only", "-DHAVE_STAT_LIKE", "-ivfsoverlay"])
        .arg(&vfs)
        .arg(&with_stat)
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
}

/// Reduced `gtest-port.h` `GTEST_LOG_` (`##` token-paste) shape:
/// - When no command defines the paste product (`PORT_FATAL`), A7 proves it
///   absent across all commands, `assumptions.a7.allowed` records it, and the
///   header after `port_like.h` wraps cleanly.
/// - When another command defines `PORT_FATAL`, A7 refuses it and fails closed.
#[test]
fn wp248_a7_paste_product_closes_when_absent_and_fails_closed_when_present() {
    for define_product in [false, true] {
        let label = if define_product { "present" } else { "absent" };
        let root = test_root(&format!("wp248-a7-{label}"));
        let src = root.join("src");
        fs::create_dir(&src).unwrap();
        fs::write(
            src.join("port_like.h"),
            "#pragma once\n\
             enum PortSeverity { PORT_INFO = 0, PORT_FATAL = 1 };\n\
             #if !defined(PORT_FLAG)\n\
             #define PORT_FLAG(n) PORT_##n\n\
             #endif\n\
             inline int use_port_log() { return static_cast<int>(PORT_FLAG(FATAL)); }\n",
        )
        .unwrap();
        fs::write(
            src.join("after_port.h"),
            "#pragma once\n\
             #include \"port_like.h\"\n\
             namespace legacy {\n\
             inline int move() { return 1; }\n\
             inline int stay() { return 2; }\n\
             }\n",
        )
        .unwrap();
        let edit = src.join("edit.cpp");
        let other = src.join("other.cpp");
        fs::write(
            &edit,
            "#include \"after_port.h\"\n\
             int main() { return legacy::move() + legacy::stay() + use_port_log() - 4; }\n",
        )
        .unwrap();
        fs::write(&other, "int unrelated() { return 0; }\n").unwrap();
        let policy = root.join("policy");
        fs::write(&policy, "stay legacy::stay()\n").unwrap();
        let db = root.join("compile_commands.json");
        let other_flags: &[&str] = if define_product { &["-DPORT_FATAL=9"] } else { &[] };
        write_db(&src, &db, [(edit.as_path(), &[][..]), (other.as_path(), other_flags)]);

        let (report, patch) = run_migrate_assumptions(&root, &src, &db, &policy);
        let assumptions = get_field(&report, "assumptions").unwrap();
        let a7 = get_field(assumptions, "a7").unwrap();
        let allowed = get_field(a7, "allowed").unwrap().as_array().unwrap();
        let refused = get_field(a7, "refused").unwrap().as_array().unwrap();
        if define_product {
            assert!(
                refused.iter().any(|row| get_str(row, "name") == Some("PORT_FATAL")),
                "expected PORT_FATAL refusal in {a7:?}"
            );
            assert!(
                get_u64(&report, "pins_added").unwrap_or(0) > 0,
                "expected fail-closed pin when paste product is defined: {report:?}"
            );
            assert!(!patch.contains("acme::move()"), "{patch}");
        } else {
            assert_eq!(get_str(&report, "plan_state"), Some("complete"), "{report:?}");
            assert!(
                allowed.iter().any(|v| v == &Value::Str("PORT_FATAL".into())),
                "expected PORT_FATAL in a7.allowed: {a7:?}"
            );
            assert!(refused.is_empty(), "{a7:?}");
            assert_eq!(get_u64(&report, "pins_added"), Some(0), "{report:?}");
            assert!(patch.contains("acme::move() + legacy::stay()"), "{patch}");
            assert_eq!(
                super::clang_runs_fixture(&edit, &root.join("post"), Some(&root.join("vfs.json"))),
                0
            );
        }
    }
}

/// An A7 paste product whose absence one command cannot decide
/// (`MacroNameStatus::Unknown`, here via `defined` inside a macro) must be
/// refused, not silently dropped from the closure check.
#[test]
fn wp248_a7_paste_product_unknown_in_one_command_is_refused() {
    let root = test_root("wp248-a7-unknown");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("port_like.h"),
        "#pragma once\n\
         enum PortSeverity { PORT_INFO = 0, PORT_FATAL = 1 };\n\
         #if !defined(PORT_FLAG)\n\
         #define PORT_FLAG(n) PORT_##n\n\
         #endif\n\
         inline int use_port_log() { return static_cast<int>(PORT_FLAG(FATAL)); }\n",
    )
    .unwrap();
    fs::write(
        src.join("after_port.h"),
        "#pragma once\n\
         #include \"port_like.h\"\n\
         namespace legacy {\n\
         inline int move() { return 1; }\n\
         inline int stay() { return 2; }\n\
         }\n",
    )
    .unwrap();
    let edit = src.join("edit.cpp");
    let other = src.join("other.cpp");
    fs::write(
        &edit,
        "#include \"after_port.h\"\n\
         int main() { return legacy::move() + legacy::stay() + use_port_log() - 4; }\n",
    )
    .unwrap();
    // `defined` inside a macro makes Kiln report `Unknown(DerivedTest)` for
    // every name queried in this command.
    fs::write(
        &other,
        "#define HAS_Q defined(Q_FLAG)\n#if HAS_Q\n#endif\nint unrelated() { return 0; }\n",
    )
    .unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::stay()\n").unwrap();
    let db = root.join("compile_commands.json");
    write_db(&src, &db, [(edit.as_path(), &[][..]), (other.as_path(), &[][..])]);

    let (report, patch) = run_migrate_assumptions(&root, &src, &db, &policy);
    let a7 = get_field(get_field(&report, "assumptions").unwrap(), "a7").unwrap();
    let allowed = get_field(a7, "allowed").unwrap().as_array().unwrap();
    let refused = get_field(a7, "refused").unwrap().as_array().unwrap();
    assert!(
        !allowed.iter().any(|v| v == &Value::Str("PORT_FATAL".into())),
        "an Unknown paste-product status must not be allowed: {a7:?}"
    );
    assert!(
        refused.iter().any(|row| get_str(row, "name") == Some("PORT_FATAL")),
        "expected PORT_FATAL refused as unknown: {a7:?}"
    );
    assert!(!patch.contains("acme::move()"), "{patch}");
    assert!(get_u64(&report, "pins_added").unwrap_or(0) > 0, "{report:?}");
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

const COMPILER_VISIBILITY_H: &str = "#ifndef COMPILER_H\n\
#define COMPILER_H\n\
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
#if defined(__has_attribute) && __has_attribute(returns_nonnull)\n\
#define ATTR_RETURNS_NONNULL __attribute__((returns_nonnull))\n\
#else\n\
#define ATTR_RETURNS_NONNULL\n\
#endif\n\
#endif\n";

/// `sys/cdefs.h`-like system-header stand-in shared by C and C++ commands: a
/// C++ command takes `#ifdef __cplusplus`, a C command takes the `#else` arm.
const CDEFS_LIKE_H: &str = "#pragma once\n\
#ifdef __cplusplus\n\
#define CDEFS_BEGIN\n\
#else\n\
#define CDEFS_BEGIN struct c_only_tag {\n\
#define CDEFS_END };\n\
CDEFS_BEGIN int x; CDEFS_END\n\
#endif\n";

/// Reduced from `include/llvm/ADT/EpochTracker.h` (`abi-breaking.h` and
/// `<cstdint>`, which reaches `sys/cdefs.h`) in a database that also holds a C
/// translation unit (`regcomp.c`) reading `sys/cdefs.h` but never
/// `EpochTracker.h`.
///
/// Pins, in order:
/// - Without `--placement-assumptions` the cut in `epoch_tracker.h` is refused
///   `placement:conditional_arm_changes_scope` (`visibility` in
///   `abi_breaking.h` is not head-neutral without A5). This is the only mode
///   before `--placement-assumptions` existed, so the shape refuses on main's
///   base before the A5/A6 placement work.
/// - With `--placement-assumptions`, A5 allows `visibility` and A6 closes the
///   untaken `#else` arm of `cdefs_like.h`. The C command takes that arm, so
///   `observed_arms::inactive` cannot close it; this PR's cut-file-scoped
///   closure (`observed_arms::absent_files`: the C command's complete record
///   never reads `epoch_tracker.h`) is what keeps it from vetoing the cut.
///   Without that closure (main before this PR) the arm is refused and the cut
///   pinned, so this assertion fails there.
#[test]
fn wp248_epoch_tracker_closes_when_c_tu_takes_cdefs_else_arm() {
    let root = test_root("wp248-epoch-tracker");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("abi_breaking.h"), ABI_BREAKING_VISIBILITY_H).unwrap();
    fs::write(src.join("cdefs_like.h"), CDEFS_LIKE_H).unwrap();
    fs::write(src.join("cstdint_like.h"), "#pragma once\n#include \"cdefs_like.h\"\n").unwrap();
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
    fs::write(&c_tu, "#include \"cdefs_like.h\"\nint regcomp_stub(void) { return 0; }\n").unwrap();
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

    let (ctrl_report, ctrl_patch) =
        run_migrate_unlisted_readonly(&root, "ctrl-", &db, &owned, &policy, false);
    let rounds = get_field(&ctrl_report, "rounds").unwrap().as_array().unwrap();
    assert_eq!(
        get_u64(
            get_field(&rounds[0], "wrap_causes").unwrap(),
            "placement:conditional_arm_changes_scope"
        ),
        Some(1),
        "expected conditional_arm_changes_scope without placement assumptions: {ctrl_report:?}"
    );
    assert!(!ctrl_patch.contains("acme::epoch_mover()"), "{ctrl_patch}");

    let (report, patch) = run_migrate_unlisted_readonly(&root, "", &db, &owned, &policy, true);
    let a5 = get_field(get_field(&report, "assumptions").unwrap(), "a5").unwrap();
    let a6 = get_field(get_field(&report, "assumptions").unwrap(), "a6").unwrap();
    assert!(
        get_field(a5, "allowed")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == &Value::Str("visibility".into())),
        "expected visibility in a5.allowed: {a5:?}"
    );
    assert!(
        get_field(a6, "closed").unwrap().as_array().unwrap().iter().any(|arm| {
            get_str(arm, "file").is_some_and(|f| f.ends_with("cdefs_like.h"))
                && get_str(arm, "condition_text") == Some("#else")
        }),
        "expected the C-taken cdefs_like.h `#else` arm in a6.closed: {a6:?}"
    );
    assert!(get_field(a6, "refused").unwrap().as_array().unwrap().is_empty(), "{a6:?}");
    assert_eq!(get_u64(a6, "refused_cuts"), Some(0), "{a6:?}");
    assert_eq!(get_u64(a6, "incomplete_cuts"), Some(0), "{a6:?}");
    assert_eq!(get_u64(&report, "pins_added"), Some(0), "{report:?}");
    assert!(patch.contains("acme::epoch_mover()"), "{patch}");
    assert_eq!(
        super::clang_runs_fixture(&test_tu, &root.join("post"), Some(&root.join("vfs.json"))),
        0
    );
}

/// Reduced from `include/llvm/Support/MemAlloc.h` (with `abi-breaking.h` and
/// `Compiler.h`): `allocate_buffer` stays (policy) and `safe_malloc` would move.
///
/// Pins the A5 closure main gained with its A5/A6 placement work, not this
/// PR's code (it passes on main):
/// - without `--placement-assumptions`, the only mode on main's base before
///   that work (where this test fails), the root that must wrap the staying
///   `allocate_buffer` is refused `stay_not_honoured` and `safe_malloc` is
///   pinned in place;
/// - with them, A5 allows `visibility`, nothing is pinned, `safe_malloc`
///   moves and `allocate_buffer` is wrapped in place.
///
/// What holds the real header today (`admit_image_lookup_failed` on
/// `safe_malloc`, `safe_calloc` and `safe_realloc`; `stay_not_honoured` on
/// `allocate_buffer`) is not reproduced here.
#[test]
fn wp248_mem_alloc_a5_visibility_lifts_stay_not_honoured_pin() {
    let root = test_root("wp248-mem-alloc");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("abi_breaking.h"), ABI_BREAKING_VISIBILITY_H).unwrap();
    fs::write(src.join("compiler.h"), COMPILER_VISIBILITY_H).unwrap();
    let mem_alloc = src.join("mem_alloc.h");
    fs::write(
        &mem_alloc,
        "#ifndef MEM_ALLOC_H\n\
         #define MEM_ALLOC_H\n\
         #include \"compiler.h\"\n\
         namespace legacy {\n\
         ATTR_RETURNS_NONNULL inline int *safe_malloc(int *p) { return p; }\n\
         ATTR_RETURNS_NONNULL inline int *allocate_buffer(int *p) { return p; }\n\
         }\n\
         #endif\n",
    )
    .unwrap();
    let test_tu = src.join("vfs_test.cpp");
    let c_tu = src.join("regcomp.c");
    fs::write(
        &test_tu,
        "#include \"abi_breaking.h\"\n\
         #include \"mem_alloc.h\"\n\
         namespace legacy { int DisableABIBreakingChecks = 0; }\n\
         int main() {\n\
           int x = 1;\n\
           return *legacy::safe_malloc(&x) - *legacy::allocate_buffer(&x);\n\
         }\n",
    )
    .unwrap();
    fs::write(&c_tu, "int regcomp_stub(void) { return 0; }\n").unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::allocate_buffer\n").unwrap();
    let db = root.join("compile_commands.json");
    write_db(
        &src,
        &db,
        [(test_tu.as_path(), &["-DNDEBUG"][..]), (c_tu.as_path(), &["-DNDEBUG"][..])],
    );
    let owned = [mem_alloc.as_path(), test_tu.as_path(), c_tu.as_path()];

    let (ctrl_report, ctrl_patch) =
        run_migrate_unlisted_readonly(&root, "ctrl-", &db, &owned, &policy, false);
    assert_eq!(get_u64(&ctrl_report, "pins_added"), Some(1), "{ctrl_report:?}");
    let rounds = get_field(&ctrl_report, "rounds").unwrap().as_array().unwrap();
    assert_eq!(
        get_u64(get_field(&rounds[0], "block_refusals").unwrap(), "stay_not_honoured"),
        Some(1),
        "{ctrl_report:?}"
    );
    let pins = fs::read_to_string(root.join("ctrl-store").join("pins-explain.1")).unwrap();
    assert!(
        pins.lines().any(|l| l.starts_with("site\tsite_refused\tstay_not_honoured\t")
            && l.contains("mem_alloc.h")
            && l.contains("\tlegacy::safe_malloc(int *)\t")),
        "expected safe_malloc pinned stay_not_honoured without placement assumptions:\n{pins}"
    );
    assert!(!ctrl_patch.contains("acme::safe_malloc"), "{ctrl_patch}");

    let (report, patch) = run_migrate_unlisted_readonly(&root, "", &db, &owned, &policy, true);
    let a5 = get_field(get_field(&report, "assumptions").unwrap(), "a5").unwrap();
    let a6 = get_field(get_field(&report, "assumptions").unwrap(), "a6").unwrap();
    assert!(
        get_field(a5, "allowed")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == &Value::Str("visibility".into())),
        "expected visibility in a5.allowed: {a5:?}"
    );
    assert_eq!(get_u64(a6, "refused_cuts"), Some(0), "{a6:?}");
    assert_eq!(get_u64(a6, "incomplete_cuts"), Some(0), "{a6:?}");
    assert_eq!(get_u64(&report, "pins_added"), Some(0), "{report:?}");
    assert!(patch.contains("acme::safe_malloc"), "{patch}");
    assert!(patch.contains("legacy::allocate_buffer"), "{patch}");
    assert_eq!(
        super::clang_runs_fixture(&test_tu, &root.join("post"), Some(&root.join("vfs.json"))),
        0
    );
}

/// Reduced from `include/llvm/Support/Alignment.h`: `Align` stays (policy),
/// `Log2(Align)` is called unqualified, an `#ifndef NDEBUG` arm sits inside
/// the namespace, every command defines `NDEBUG`, and the C command never
/// reads `alignment.h`.
///
/// Regression guard: this reduction fails on no base. It does not reproduce a
/// placement refusal; the cut is admitted with and without
/// `--placement-assumptions`, on main's base before the A5/A6 placement work
/// as since. It pins:
/// - without placement assumptions, `assume_aligned` and `MaybeAlign` move,
///   `Log2` stays by S4 (`adl:h_reach`, reached through the staying `Align`),
///   and nothing is pinned;
/// - with them, A6 closes the `#ifndef NDEBUG` arm through
///   `observed_arms::inactive` (the arm is inactive in the C++ command, and
///   the C command's complete record never reads the file), refuses no cut,
///   and the edit is the same.
///
/// The S4 stay of `Log2` is one of the reasons that hold the real header
/// today; its other holds (`admit_image_lookup_failed` on `MinAlign`,
/// `stay_not_honoured` on `assumeAligned`) are not reproduced here.
#[test]
fn wp248_alignment_ndebug_arm_and_adl_stay_regression_guard() {
    let root = test_root("wp248-alignment-ndebug");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("compiler.h"),
        "#ifndef COMPILER_H\n\
         #define COMPILER_H\n\
         #if defined(__has_cpp_attribute) && __has_cpp_attribute(nodiscard)\n\
         #define ATTR_NODISCARD [[nodiscard]]\n\
         #else\n\
         #define ATTR_NODISCARD\n\
         #endif\n\
         #endif\n",
    )
    .unwrap();
    let alignment = src.join("alignment.h");
    fs::write(
        &alignment,
        "#ifndef ALIGNMENT_H\n\
         #define ALIGNMENT_H\n\
         #include \"compiler.h\"\n\
         namespace legacy {\n\
         struct Align { int v; };\n\
         struct MaybeAlign { int v; };\n\
         inline int Log2(Align a) { return a.v; }\n\
         inline bool operator==(MaybeAlign l, Align r) { return l.v == r.v; }\n\
         ATTR_NODISCARD inline int assume_aligned(int v) { return v; }\n\
         #ifndef NDEBUG\n\
         inline const char *debug_str() {\n\
           return \"None\";\n\
         }\n\
         #endif\n\
         }\n\
         #endif\n",
    )
    .unwrap();
    let test_tu = src.join("alignment_test.cpp");
    let c_tu = src.join("regcomp.c");
    fs::write(
        &test_tu,
        "#include \"alignment.h\"\n\
         int main() {\n\
           legacy::Align a{1};\n\
           legacy::MaybeAlign m{1};\n\
           return Log2(a) + (m == a ? 0 : 1) + legacy::assume_aligned(a.v) - 2;\n\
         }\n",
    )
    .unwrap();
    fs::write(&c_tu, "int regcomp_stub(void) { return 0; }\n").unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::Align\n").unwrap();
    let db = root.join("compile_commands.json");
    write_db(
        &src,
        &db,
        [(test_tu.as_path(), &["-DNDEBUG"][..]), (c_tu.as_path(), &["-DNDEBUG"][..])],
    );
    let owned = [alignment.as_path(), test_tu.as_path(), c_tu.as_path()];
    let moved = "return Log2(a) + (m == a ? 0 : 1) + acme::assume_aligned(a.v) - 2;";
    let log2_stays = "namespace legacy { inline int Log2(Align a) { return a.v; } }";

    for (prefix, assumptions) in [("ctrl-", false), ("", true)] {
        let (report, patch) =
            run_migrate_unlisted_readonly(&root, prefix, &db, &owned, &policy, assumptions);
        assert_eq!(get_u64(&report, "pins_added"), Some(0), "{report:?}");
        assert!(patch.contains(moved), "{patch}");
        assert!(patch.contains("acme::MaybeAlign m{1};"), "{patch}");
        assert!(patch.contains(log2_stays), "{patch}");
        let by_rule = get_field(get_field(&report, "stayer_census").unwrap(), "by_rule").unwrap();
        assert_eq!(get_u64(by_rule, "S4:adl:h_reach"), Some(1), "{report:?}");
        assert_eq!(get_u64(by_rule, "S3:policy"), Some(1), "{report:?}");
        let a6 = get_field(get_field(&report, "assumptions").unwrap(), "a6").unwrap();
        let closed = get_field(a6, "closed").unwrap().as_array().unwrap();
        if assumptions {
            assert!(
                closed.iter().any(|arm| {
                    get_str(arm, "file").is_some_and(|f| f.ends_with("alignment.h"))
                        && get_str(arm, "condition_text") == Some("#ifndef NDEBUG")
                }),
                "expected alignment.h `#ifndef NDEBUG` in a6.closed: {a6:?}"
            );
            assert_eq!(get_u64(a6, "refused_cuts"), Some(0), "{a6:?}");
            assert_eq!(get_u64(a6, "incomplete_cuts"), Some(0), "{a6:?}");
        } else {
            assert!(closed.is_empty(), "{a6:?}");
        }
        let vfs = root.join(format!("{prefix}vfs.json"));
        assert_eq!(
            super::clang_runs_fixture(&test_tu, &root.join(format!("{prefix}post")), Some(&vfs)),
            0
        );
    }
}
