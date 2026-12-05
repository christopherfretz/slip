//! Review 287 r2 probes. Each `*_refused` test asserts the WANTED result:
//! a cohort whose second fixture depends on a macro state the first fixture
//! left behind must fail. The baseline/builtin-name probes fail on head
//! `9b3e8fab7` (the cohort proves 2 bindings while the second fixture fails
//! alone); the others pass.

#[path = "../../slip_kiln/tests/common/work_root.rs"]
#[allow(dead_code, reason = "the proof uses only the ordinary test work root")]
mod work_root;

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const PROOF_BOX: &str = include_str!("head_coverage/k7-partial/proof-box.h");

const STACK_DEF: &str = "#define MX(x) x
#define MX2(x) MX(x)
template <class T, class Q, void *P> struct W {};
template <class T, void_t<MX2(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
";

fn use_macro(name: &str) -> String {
    format!(
        "template <class T, class Q, void *P> struct W {{}};
template <class T, void_t<{name}(typename T::X)> *P> struct W<T, int, P> {{ static constexpr int v = 1; }};
static_assert(W<n::S, int, nullptr>::v == 1);
"
    )
}

fn write_case(root: &Path, name: &str, body: &str, headers: &[(&str, &str)]) {
    let dir = root.join(name);
    fs::create_dir(&dir).expect("each proof case has a unique name");
    fs::write(dir.join("main.cpp"), body).expect("proof main");
    fs::write(dir.join("proof.h"), PROOF_BOX).expect("binding proof header");
    for (path, text) in headers {
        fs::write(dir.join(path), text).expect("included test header");
    }
}

fn proof_root(name: &str) -> PathBuf {
    let work = work_root::work_root_or(env!("CARGO_TARGET_TMPDIR"));
    let root = work.join(format!("zz287r2-{name}-{}", std::process::id()));
    fs::create_dir(&root).expect("new Clang proof directory");
    root
}

fn run_clang_proofs(root: &Path, names: &[&str]) -> Output {
    fs::write(root.join("cases.txt"), format!("{}\n", names.join("\n"))).expect("inventory");
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/head_coverage/k7-partial/prove-clang.sh");
    Command::new("bash")
        .arg(script)
        .arg(root)
        .arg(names.len().to_string())
        .output()
        .expect("run Clang proof script")
}

/// The pair must be refused as a cohort, and the second fixture must fail
/// alone (so the cohort result depends on the first fixture's leak).
fn assert_leak_refused(label: &str, first: &str, second: &str, headers: &[(&str, &str)]) {
    let root = proof_root(label);
    write_case(&root, "Leak-A1", first, headers);
    write_case(&root, "Leak-A2", second, &[]);
    let cohort = run_clang_proofs(&root, &["Leak-A1", "Leak-A2"]);
    fs::remove_dir_all(root).expect("remove cohort directory");

    let alone_root = proof_root(&format!("{label}-alone"));
    write_case(&alone_root, "Leak-A2", second, &[]);
    let alone = run_clang_proofs(&alone_root, &["Leak-A2"]);
    fs::remove_dir_all(alone_root).expect("remove isolated directory");
    assert_eq!(alone.status.code(), Some(1), "{alone:?}");
    assert!(String::from_utf8_lossy(&alone.stderr).contains("Leak-A2/main.cpp:"), "{alone:?}");

    let diagnostics = String::from_utf8_lossy(&cohort.stderr);
    assert_eq!(cohort.status.code(), Some(1), "cohort hid the leak: {diagnostics}");
}

fn assert_boundary(label: &str, first: &str, second: &str, headers: &[(&str, &str)], at: &str) {
    let root = proof_root(label);
    write_case(&root, "Leak-A1", first, headers);
    write_case(&root, "Leak-A2", second, &[]);
    let cohort = run_clang_proofs(&root, &["Leak-A1", "Leak-A2"]);
    fs::remove_dir_all(root).expect("remove cohort directory");
    let diagnostics = String::from_utf8_lossy(&cohort.stderr);
    assert_eq!(cohort.status.code(), Some(1), "{diagnostics}");
    assert!(diagnostics.starts_with("A: "), "{diagnostics}");
    assert!(diagnostics.lines().any(|l| l.starts_with(at)), "{diagnostics}");
}

/// A predefined (baseline) name redefined function-like in one fixture,
/// used by the next, then restored to its predefined body. FAILS on head.
#[test]
fn zz_review287r2_baseline_name_leak_refused() {
    assert_leak_refused(
        "baseline-fn",
        &format!("#undef __clang_patchlevel__\n#define __clang_patchlevel__(x) x\n{STACK_DEF}"),
        &format!(
            "{}#undef __clang_patchlevel__\n#define __clang_patchlevel__ 7\n",
            use_macro("__clang_patchlevel__")
        ),
        &[],
    );
}

/// A predefined object-like value changed by one fixture and observed by
/// the next through `#if`, then restored. FAILS on head.
#[test]
fn zz_review287r2_baseline_value_leak_refused() {
    assert_leak_refused(
        "baseline-value",
        &format!("#undef __clang_minor__\n#define __clang_minor__ 99\n{STACK_DEF}"),
        &format!(
            "#if __clang_minor__ == 99\n#define LEAKMX(x) x\n#endif\n{}#undef LEAKMX\n\
             #undef __clang_minor__\n#define __clang_minor__ 1\n",
            use_macro("LEAKMX")
        ),
        &[],
    );
}

/// A Clang special built-in (absent from -dM) redefined by one fixture, used
/// by the next, then undefined so the -dM end state matches. FAILS on head.
#[test]
fn zz_review287r2_builtin_name_leak_refused() {
    assert_leak_refused(
        "builtin-fn",
        &format!("#undef __FILE_NAME__\n#define __FILE_NAME__(x) x\n{STACK_DEF}"),
        &format!("{}#undef __FILE_NAME__\n", use_macro("__FILE_NAME__")),
        &[],
    );
}

/// Variants the boundary guards catch on head (all pass).
#[test]
fn zz_review287r2_guard_variants_refused() {
    let leak_use = format!("{}#undef LEAKMX\n", use_macro("LEAKMX"));
    let def = format!("#define LEAKMX(x) x\n{STACK_DEF}");
    let at = "Leak-A1/macro-boundary:2:2: error: k7-proof-macro-leak LEAKMX";
    // the next region redefines the leak to the same body
    assert_boundary("same-body", &def, &format!("#define LEAKMX(x) x\n{leak_use}"), &[], at);
    // defined, undefined and redefined inside one region
    let redef = format!("#define LEAKMX 1\n#undef LEAKMX\n{def}");
    assert_boundary("redef", &redef, &leak_use, &[], at);
    // a leak from an included header
    let hdr = format!("#include \"lk.h\"\n{STACK_DEF}");
    assert_boundary("header", &hdr, &leak_use, &[("lk.h", "#define LEAKMX(x) x\n")], at);
    // an object-like leak
    assert_boundary(
        "object",
        &format!("#define LEAKOBJ int\n{STACK_DEF}"),
        &format!("LEAKOBJ k7_obj;\n{STACK_DEF}#undef LEAKOBJ\n"),
        &[],
        "Leak-A1/macro-boundary:2:2: error: k7-proof-macro-leak LEAKOBJ",
    );
    // a leak in the last region
    assert_boundary(
        "last",
        STACK_DEF,
        &def,
        &[],
        "Leak-A2/macro-boundary:2:2: error: k7-proof-macro-leak LEAKMX",
    );
}

/// A forged `#define` line (raw string) only adds a candidate name.
#[test]
fn zz_review287r2_forged_define_only_adds_a_name() {
    let root = proof_root("forged-define");
    write_case(
        &root,
        "Leak-A1",
        &format!("const char *t = R\"(\n#define FORGED(x) x\n#undef MX\n)\";\n{STACK_DEF}"),
        &[],
    );
    write_case(&root, "Leak-A2", STACK_DEF, &[]);
    let output = run_clang_proofs(&root, &["Leak-A1", "Leak-A2"]);
    fs::remove_dir_all(root).expect("remove cohort directory");
    assert!(output.status.success(), "{output:?}");
}

/// The command-line `-DB` name (baseline in modes B and PROOF+B) redefined
/// function-like in mode B, used by the next fixture under `#ifdef B`, then
/// restored to `1`. FAILS on head (mode B proves; the second fails alone in B).
#[test]
fn zz_review287r2_command_line_name_leak_refused() {
    assert_leak_refused(
        "command-line-b",
        &format!("#ifdef B\n#undef B\n#define B(x) x\n#endif\n{STACK_DEF}"),
        "template <class T, class Q, void *P> struct W {};
#ifdef B
template <class T, void_t<B(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
#undef B
#define B 1
#else
template <class T, void_t<typename T::X> *P> struct W<T, int, P> { static constexpr int v = 1; };
#endif
static_assert(W<n::S, int, nullptr>::v == 1);
",
        &[],
    );
}
