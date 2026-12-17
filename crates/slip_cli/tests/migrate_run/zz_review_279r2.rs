//! Review probes for PR 279 round 2: do the reduced EpochTracker / MemAlloc /
//! Alignment shapes reproduce a refusal that placement assumptions close?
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

#[test]
fn zz_mem_alloc_control_without_assumptions() {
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

    let (report, patch) = run_migrate_unlisted_readonly(&root, "", &db, &owned, &policy, false);
    let rounds = get_field(&report, "rounds").unwrap().as_array().unwrap();
    eprintln!("ZZ mem_alloc control wrap_causes={:?} pins_added={:?} moved={}", get_field(&rounds[0], "wrap_causes"), get_u64(&report, "pins_added"), patch.contains("acme::safe_malloc"));
    assert!(
        !patch.contains("acme::safe_malloc"),
        "the reduced MemAlloc shape moves without placement assumptions: nothing for A5 to close {report:?}"
    );
}

#[test]
fn zz_alignment_control_without_a6() {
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
    fs::write(
        src.join("alignment.h"),
        "#ifndef ALIGNMENT_H\n\
         #define ALIGNMENT_H\n\
         #include \"compiler.h\"\n\
         namespace legacy {\n\
         ATTR_NODISCARD inline int assume_aligned(int v) { return v; }\n\
         #ifndef NDEBUG\n\
         inline const char *debug_str() {\n\
           return \"None\";\n\
         }\n\
         #endif\n\
         struct Align { int v; };\n\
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
           return legacy::assume_aligned(a.v) - 1;\n\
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

    let owned = [src.join("alignment.h"), test_tu.clone(), c_tu.clone()];
    let owned: Vec<&Path> = owned.iter().map(|p| p.as_path()).collect();
    let (report, patch) = run_migrate_unlisted_readonly(&root, "", &db, &owned, &policy, false);
    let rounds = get_field(&report, "rounds").unwrap().as_array().unwrap();
    eprintln!("ZZ alignment control wrap_causes={:?} pins_added={:?} moved={}", get_field(&rounds[0], "wrap_causes"), get_u64(&report, "pins_added"), patch.contains("acme::assume_aligned"));
    assert!(
        !patch.contains("acme::assume_aligned"),
        "the reduced Alignment shape moves without placement assumptions: nothing for A6 to close {report:?}"
    );
}
