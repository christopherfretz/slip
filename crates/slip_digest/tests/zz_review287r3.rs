//! Review 287 r3 probes. Each `*_refused` test asserts the WANTED result:
//! a cohort whose second fixture depends on state the first fixture left
//! behind must fail. The five `zz_review287r3_fu_*` tests FAIL on head
//! `243a6523d` (and on main `74eec3a88`): the cohort proves 2 bindings while
//! the second fixture fails alone. The other tests pass on head.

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
    let root = work.join(format!("zz287r3-{name}-{}", std::process::id()));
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

type Headers<'a> = &'a [(&'a str, &'a str)];

/// Run the pair as a cohort and the second fixture alone. The second must
/// fail alone (so a passing cohort depends on the first fixture).
fn pair(label: &str, first: &str, second: &str, h1: Headers, h2: Headers) -> (Output, Output) {
    let root = proof_root(label);
    write_case(&root, "Leak-A1", first, h1);
    write_case(&root, "Leak-A2", second, h2);
    let cohort = run_clang_proofs(&root, &["Leak-A1", "Leak-A2"]);
    fs::remove_dir_all(root).expect("remove cohort directory");
    let alone_root = proof_root(&format!("{label}-alone"));
    write_case(&alone_root, "Leak-A2", second, h2);
    let alone = run_clang_proofs(&alone_root, &["Leak-A2"]);
    fs::remove_dir_all(alone_root).expect("remove isolated directory");
    (cohort, alone)
}

fn assert_leak_refused(label: &str, first: &str, second: &str, h1: Headers, h2: Headers) -> String {
    let (cohort, alone) = pair(label, first, second, h1, h2);
    assert_eq!(alone.status.code(), Some(1), "{alone:?}");
    assert!(String::from_utf8_lossy(&alone.stderr).contains("Leak-A2/"), "{alone:?}");
    let diagnostics = String::from_utf8_lossy(&cohort.stderr).into_owned();
    assert_eq!(cohort.status.code(), Some(1), "cohort hid the leak: {diagnostics}");
    diagnostics
}

fn assert_accepted(label: &str, first: &str) {
    let root = proof_root(label);
    write_case(&root, "Leak-A1", first, &[]);
    write_case(&root, "Leak-A2", STACK_DEF, &[]);
    let output = run_clang_proofs(&root, &["Leak-A1", "Leak-A2"]);
    fs::remove_dir_all(root).expect("remove cohort directory");
    assert!(output.status.success(), "{output:?}");
}

const ONCE_H: &str = "#pragma once
#ifdef K7_IN_A2
static_assert(sizeof(int) == 0, \"k7 only when included alone\");
#endif
";

/// FU-1a: the `__COUNTER__` value is cohort state. FAILS on head and main.
#[test]
fn zz_review287r3_fu_counter_value_leak_refused() {
    assert_leak_refused(
        "counter-value",
        &format!("enum {{ k7_c = __COUNTER__ }};\n{STACK_DEF}"),
        &format!("#if __COUNTER__ == 1\n#define LEAKV(x) x\n#endif\n{}#undef LEAKV\n", use_macro("LEAKV")),
        &[],
        &[],
    );
}

/// FU-1b: `#pragma once` state of another fixture's header. FAILS on head and main.
#[test]
fn zz_review287r3_fu_pragma_once_leak_refused() {
    assert_leak_refused(
        "pragma-once",
        &format!("#include \"../Leak-A2/once.h\"\n{STACK_DEF}"),
        &format!("#define K7_IN_A2\n#include \"once.h\"\n#undef K7_IN_A2\n{STACK_DEF}"),
        &[],
        &[("once.h", ONCE_H)],
    );
}

/// FU-1c: `#import` include-once state. FAILS on head and main.
#[test]
fn zz_review287r3_fu_import_leak_refused() {
    assert_leak_refused(
        "import",
        &format!("#import \"../Leak-A2/x.h\"\n{STACK_DEF}"),
        &format!("#define K7_IN_A2\n#include \"x.h\"\n#undef K7_IN_A2\n{STACK_DEF}"),
        &[],
        &[("x.h", &ONCE_H.replace("#pragma once\n", ""))],
    );
}

/// FU-1d: diagnostic-pragma state suppresses the next fixture's
/// `-Werror=macro-redefined` error. FAILS on head and main.
#[test]
fn zz_review287r3_fu_diagnostic_pragma_leak_refused() {
    assert_leak_refused(
        "diagnostic-pragma",
        &format!("#pragma clang diagnostic ignored \"-Wmacro-redefined\"\n{STACK_DEF}"),
        &format!("#define K7D 1\n#define K7D 2\n#undef K7D\n{STACK_DEF}"),
        &[],
        &[],
    );
}

/// FU-2: the guard candidates come from a dump that sees a different file
/// system than the guarded compile (`cohort-unguarded.cpp` exists only while
/// the guarded cohort compiles). FAILS on head.
#[test]
fn zz_review287r3_fu_dump_compile_divergence_refused() {
    assert_leak_refused(
        "harness-file",
        &format!(
            "#define HARMLESS 1\n#undef HARMLESS\n#if __has_include(\"../cohort-unguarded.cpp\")\n\
             #define LEAKV(x) x\n#endif\n{STACK_DEF}"
        ),
        &format!("{}#undef LEAKV\n", use_macro("LEAKV")),
        &[],
        &[],
    );
}

/// Variants the head refuses (pass on head).
#[test]
fn zz_review287r3_guard_variants_refused() {
    let leakv = |cond: &str, tail: &str| {
        format!("{cond}\n#define LEAKV(x) x\n#endif\n{}#undef LEAKV\n{tail}", use_macro("LEAKV"))
    };
    // baseline name #undef'ed and left undefined: the end-state check refuses
    let d = assert_leak_refused(
        "undef-left",
        &format!("#undef __clang_minor__\n{STACK_DEF}"),
        &leakv("#ifndef __clang_minor__", ""),
        &[],
        &[],
    );
    assert!(d.contains("A: missing macro: #define __clang_minor__ 1"), "{d}");
    // ... and restored by the next fixture: the boundary guard refuses
    let d = assert_leak_refused(
        "undef-restored",
        &format!("#undef __clang_minor__\n{STACK_DEF}"),
        &leakv("#ifndef __clang_minor__", "#define __clang_minor__ 1\n"),
        &[],
        &[],
    );
    assert!(d.contains("Leak-A1/macro-boundary:2:2: error: k7-proof-macro-leak __clang_minor__"), "{d}");
    // builtins with a pragma that silences the dump's builtin error
    let d = assert_leak_refused(
        "cplusplus-pragma",
        &format!(
            "#pragma clang diagnostic ignored \"-Wbuiltin-macro-redefined\"\n\
             #define __cplusplus 201703L\n{STACK_DEF}"
        ),
        &leakv("#if __cplusplus == 201703L", "#define __cplusplus 202002L\n"),
        &[],
        &[],
    );
    assert!(d.contains("Leak-A1/macro-boundary:4:9: error: '__cplusplus' macro redefined"), "{d}");
    let d = assert_leak_refused(
        "file-name-pragma",
        &format!(
            "#pragma clang diagnostic ignored \"-Wbuiltin-macro-redefined\"\n\
             #define __FILE_NAME__(x) x\n{STACK_DEF}"
        ),
        &use_macro("__FILE_NAME__"),
        &[],
        &[],
    );
    assert!(d.contains("A: unexpected macro: #define __FILE_NAME__(x) x"), "{d}");
    // __has_feature / __has_include / __COUNTER__ redefinitions: the dump refuses
    for (label, name, def, cond) in [
        ("has-feature", "__has_feature", "#define __has_feature(x) 1", "#if __has_feature(k7_none)"),
        ("has-include", "__has_include", "#define __has_include(x) 1", "#if __has_include(<k7_none>)"),
        ("counter", "__COUNTER__", "#define __COUNTER__ 5", "#if __COUNTER__ == 5"),
    ] {
        let d = assert_leak_refused(
            label,
            &format!("#undef {name}\n{def}\n{STACK_DEF}"),
            &leakv(cond, &format!("#undef {name}\n")),
            &[],
            &[],
        );
        assert!(d.starts_with("A: clang++-19 macro definition dump failed"), "{d}");
        assert!(d.contains("error: undefining builtin macro"), "{d}");
    }
    // command-line PROOF in PROOF mode
    let d = assert_leak_refused(
        "proof-name",
        &format!("#ifdef PROOF\n#undef PROOF\n#define PROOF(x) x\n#endif\n{STACK_DEF}"),
        &format!(
            "#ifdef PROOF\n{}#undef PROOF\n#define PROOF 1\n#else\n{STACK_DEF}#endif\n",
            use_macro("PROOF")
        ),
        &[],
        &[],
    );
    assert!(d.contains("Leak-A1/macro-boundary:4:9: error: 'PROOF' macro redefined"), "{d}");
    // whitespace-presence change to a baseline body
    let root = proof_root("ws-presence");
    write_case(
        &root,
        "Leak-A1",
        &format!("#undef __DBL_MIN_EXP__\n#define __DBL_MIN_EXP__ ( -1021 )\n{STACK_DEF}"),
        &[],
    );
    write_case(&root, "Leak-A2", STACK_DEF, &[]);
    let output = run_clang_proofs(&root, &["Leak-A1", "Leak-A2"]);
    fs::remove_dir_all(root).expect("remove cohort directory");
    let d = String::from_utf8_lossy(&output.stderr);
    assert!(d.contains("Leak-A1/macro-boundary:4:9: error: '__DBL_MIN_EXP__' macro redefined"), "{d}");
    // leak of a baseline name in the last region
    let root = proof_root("last-baseline");
    write_case(&root, "Leak-A1", STACK_DEF, &[]);
    write_case(
        &root,
        "Leak-A2",
        &format!("#undef __clang_minor__\n#define __clang_minor__ 99\n{STACK_DEF}"),
        &[],
    );
    let output = run_clang_proofs(&root, &["Leak-A1", "Leak-A2"]);
    fs::remove_dir_all(root).expect("remove cohort directory");
    let d = String::from_utf8_lossy(&output.stderr);
    assert!(d.contains("Leak-A2/macro-boundary:4:9: error: '__clang_minor__' macro redefined"), "{d}");
}

/// Same body, and a body differing only in the amount of whitespace, pass.
#[test]
fn zz_review287r3_same_baseline_body_accepted() {
    assert_accepted("same-body", &format!("#undef __clang_minor__\n#define __clang_minor__ 1\n{STACK_DEF}"));
    assert_accepted(
        "ws-amount",
        &format!("#undef __DBL_MIN_EXP__\n#define __DBL_MIN_EXP__     (-1021)   \n{STACK_DEF}"),
    );
}
