//! Clang 19 proves the source binding changes in the K7 expected-wrong
//! images checked by the crossed matrix and the handwritten fixtures.

#[path = "head_coverage/k7-partial/cross.rs"]
mod cross;
#[path = "head_coverage/k7-partial/fixtures.rs"]
mod fixtures;
#[path = "../../slip_kiln/tests/common/work_root.rs"]
#[allow(dead_code, reason = "the proof uses only the ordinary test work root")]
mod work_root;

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use slip_model::verdict::VerdictKind;

const PROOF_BOX: &str = include_str!("head_coverage/k7-partial/proof-box.h");
const PROOF: &str = include_str!("head_coverage/k7-partial/proof.h");

fn write_case(root: &Path, name: &str, body: &str, proof: &str, headers: &[(&str, &str)]) {
    let dir = root.join(name);
    fs::create_dir(&dir).expect("each proof case has a unique name");
    fs::write(dir.join("main.cpp"), body).expect("proof main");
    fs::write(dir.join("proof.h"), proof).expect("binding proof header");
    for (path, text) in headers {
        fs::write(dir.join(path), text).expect("included test header");
    }
}

fn proof_root(name: &str) -> PathBuf {
    let work = work_root::work_root_or(env!("CARGO_TARGET_TMPDIR"));
    let root = work.join(format!("k7-proof-{name}-{}", std::process::id()));
    fs::create_dir(&root).expect("new Clang proof directory");
    root
}

fn run_clang_proofs(root: &Path, names: &[String]) -> Output {
    fs::write(root.join("cases.txt"), format!("{}\n", names.join("\n")))
        .expect("write the complete proof inventory");
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/head_coverage/k7-partial/prove-clang.sh");
    Command::new("bash")
        .arg(script)
        .arg(root)
        .arg(names.len().to_string())
        .output()
        .expect("run Clang proof script")
}

#[test]
fn k7_partial_wrong_images_rebind_in_clang19() {
    let root = proof_root("binding");
    let mut names = Vec::new();
    for (name, body, (verdict, _, _)) in cross::cells() {
        if verdict == VerdictKind::Verified {
            write_case(&root, &name, &body, PROOF_BOX, &[]);
            names.push(name);
        }
    }
    assert_eq!(names.len(), 855, "crossed wrong images proved");
    let crossed = names.len();
    let miss_controls =
        ["s_outer_param_operand", "s_host_member_alias_tmpl", "s_macro_whole_head_member_nt"];
    for &(name, body, (verdict, _, _)) in fixtures::FIXTURES {
        if verdict == VerdictKind::Verified || miss_controls.contains(&name) {
            write_case(&root, name, body, PROOF, fixtures::headers(name));
            names.push(name.to_owned());
        }
    }
    assert_eq!(names.len() - crossed, 58, "handwritten binding proofs");
    let output = run_clang_proofs(&root, &names);
    assert!(
        output.status.success(),
        "{}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    fs::remove_dir_all(root).expect("remove completed proof directory");
}

const LEAK_DEFINITION: &str = r"
#define MX(x) x
#define MX2(x) MX(x)
#define LEAKMX(x) x
template <class T, class Q, void *P> struct W {};
template <class T, void_t<MX2(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
";

const LEAK_USE: &str = r"
#define MX(x) x
#define MX2(x) MX(x)
#define MX3(x) MX2(x)
template <class T, class Q, void *P> struct W {};
template <class T, void_t<LEAKMX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
";

fn assert_macro_leak(label: &str, later_fixture: &str) {
    let root = proof_root(label);
    let cases = [("Global-Plain-Nested", LEAK_DEFINITION), ("Global-Plain-Three", later_fixture)];
    for (name, source) in cases {
        write_case(&root, name, source, PROOF_BOX, &[]);
    }
    let names = cases.map(|(name, _)| name.to_owned());
    let output = run_clang_proofs(&root, &names);
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{diagnostics}");
    assert!(
        diagnostics.contains("A: Global-Plain-Nested: unexpected macro: #define LEAKMX("),
        "{diagnostics}"
    );
    fs::remove_dir_all(root).expect("remove completed proof directory");
}

/// WP-276 FR4 B4. The second input can use LEAKMX only in the cohort.
#[test]
fn clang_proof_cohort_rejects_a_macro_leak() {
    assert_macro_leak("macro-leak", LEAK_USE);
}

/// WP-287 B4u. The second input hides the leak from the end-of-cohort dump.
#[test]
fn clang_proof_cohort_rejects_a_later_undef_of_a_leak() {
    assert_macro_leak("macro-leak-later-undef", &format!("{LEAK_USE}#undef LEAKMX\n"));
}

#[test]
fn clang_proof_fixture_can_undefine_its_own_macro() {
    let root = proof_root("macro-local-undef");
    let name = "Global-Plain-Nested";
    let source = format!("{LEAK_DEFINITION}#undef LEAKMX\n");
    write_case(&root, name, &source, PROOF_BOX, &[]);
    let output = run_clang_proofs(&root, &[name.to_owned()]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    fs::remove_dir_all(root).expect("remove completed proof directory");
}

const STACK_DEF: &str = "#define MX(x) x
#define MX2(x) MX(x)
template <class T, class Q, void *P> struct W {};
template <class T, void_t<MX2(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
";

const USE_MX: &str = "template <class T, class Q, void *P> struct W {};
template <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
";

fn assert_stack_directive_refused(output: &Output, mode: &str, path: &str) {
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{diagnostics}");
    assert!(
        diagnostics.contains(&format!("{mode}: clang++-19 macro region dump failed")),
        "{diagnostics}"
    );
    assert!(
        diagnostics.lines().any(|line| {
            let line = line.strip_prefix("./").unwrap_or(line);
            line.starts_with(path) && line.contains("error: attempt to use a poisoned identifier")
        }),
        "{diagnostics}"
    );
}

fn assert_cross_fixture_stack_leak(label: &str, first: &str, second: &str) {
    let root = proof_root(label);
    write_case(&root, "Leak-A1", first, PROOF_BOX, &[]);
    write_case(&root, "Leak-A2", second, PROOF_BOX, &[]);
    let output = run_clang_proofs(&root, &["Leak-A1".to_owned(), "Leak-A2".to_owned()]);
    assert_stack_directive_refused(&output, "A", "Leak-A2/main.cpp:");
    fs::remove_dir_all(root).expect("remove completed proof directory");
}

#[test]
fn clang_proof_rejects_cross_fixture_push_pop() {
    assert_cross_fixture_stack_leak(
        "pushpop",
        &format!("#define LEAKMX(x) x\n#pragma push_macro(\"LEAKMX\")\n#undef LEAKMX\n{STACK_DEF}"),
        &format!("#pragma pop_macro(\"LEAKMX\")\n{LEAK_USE}#undef LEAKMX\n"),
    );
}

#[test]
fn clang_proof_rejects_cross_fixture_pragma_operator() {
    assert_cross_fixture_stack_leak(
        "pragma-op",
        &format!(
            "#define LEAKMX(x) x\n_Pragma(\"push_macro(\\\"LEAKMX\\\")\")\n#undef LEAKMX\n{STACK_DEF}"
        ),
        &format!("_Pragma(\"pop_macro(\\\"LEAKMX\\\")\")\n{LEAK_USE}#undef LEAKMX\n"),
    );
}

#[test]
fn clang_proof_rejects_cross_fixture_push_pop_of_protected_macro() {
    assert_cross_fixture_stack_leak(
        "pushpop-protected",
        &format!("{STACK_DEF}#pragma push_macro(\"MX\")\n"),
        &format!("#pragma pop_macro(\"MX\")\n{USE_MX}"),
    );
}

/// The macro-region-raw-string-directives limit applies to the textual -dD
/// output: a raw-string line can look like a preprocessing directive.
#[test]
fn clang_proof_macro_region_raw_string_directives_limit() {
    let root = proof_root("raw-string");
    let first =
        format!("#define LEAKMX(x) x\nconst char *hide = R\"(\n#undef LEAKMX\n)\";\n{STACK_DEF}");
    let second = format!("{LEAK_USE}#undef LEAKMX\n");
    write_case(&root, "Leak-A1", &first, PROOF_BOX, &[]);
    write_case(&root, "Leak-A2", &second, PROOF_BOX, &[]);
    let cohort = run_clang_proofs(&root, &["Leak-A1".to_owned(), "Leak-A2".to_owned()]);
    let alone_root = proof_root("raw-string-alone");
    write_case(&alone_root, "Leak-A2", &second, PROOF_BOX, &[]);
    let alone = run_clang_proofs(&alone_root, &["Leak-A2".to_owned()]);
    assert_eq!(alone.status.code(), Some(1), "{alone:?}");
    assert!(String::from_utf8_lossy(&alone.stderr).contains("Leak-A2/main.cpp:"), "{alone:?}");
    assert!(cohort.status.success(), "{cohort:?}");
    fs::remove_dir_all(root).expect("remove completed cohort directory");
    fs::remove_dir_all(alone_root).expect("remove completed isolated proof directory");
}

#[test]
fn clang_proof_rejects_a_stack_directive_formed_by_macro_expansion() {
    let macros = r#"
#define K7_JOIN(a,b) a##b
#define K7_TEXT(x) #x
#define K7_PRAGMA(x) _Pragma(K7_TEXT(x))
K7_PRAGMA(K7_JOIN(pop_,macro)("LEAKMX"))
#undef K7_PRAGMA
#undef K7_TEXT
#undef K7_JOIN
"#;
    assert_cross_fixture_stack_leak(
        "paste-pragma",
        &format!("#define LEAKMX(x) x\n#pragma push_macro(\"LEAKMX\")\n#undef LEAKMX\n{STACK_DEF}"),
        &format!("{macros}{LEAK_USE}#undef LEAKMX\n"),
    );
}

#[test]
fn clang_proof_rejects_a_stack_directive_in_a_conditional_include() {
    let root = proof_root("header-pragma");
    let first = format!(
        "#if defined(PROOF) && defined(B)\n#define LEAKMX(x) x\n#pragma push_macro(\"LEAKMX\")\n\
         #undef LEAKMX\n#endif\n{STACK_DEF}"
    );
    let second = format!(
        "#if defined(PROOF) && defined(B)\n#include \"effects.h\"\n#else\n#define LEAKMX(x) x\n\
         #endif\n{LEAK_USE}#undef LEAKMX\n"
    );
    write_case(&root, "Leak-A1", &first, PROOF_BOX, &[]);
    write_case(
        &root,
        "Leak-A2",
        &second,
        PROOF_BOX,
        &[("effects.h", "#pragma pop_macro(\"LEAKMX\")\n")],
    );
    let output = run_clang_proofs(&root, &["Leak-A1".to_owned(), "Leak-A2".to_owned()]);
    assert_stack_directive_refused(&output, "PROOF+B", "Leak-A2/effects.h:");
    fs::remove_dir_all(root).expect("remove completed proof directory");
}

#[test]
fn clang_proof_allows_stack_pragma_names_in_strings() {
    let root = proof_root("pragma-literal");
    let literal = r#"
const char *plain = "push_macro pop_macro";
const char *raw = R"macro(
#pragma push_macro("MX")
_Pragma("pop_macro(\"MX\")")
)macro";
"#;
    let source = format!("{literal}{STACK_DEF}");
    let name = "Stack-Pragma-Strings";
    write_case(&root, name, &source, PROOF_BOX, &[]);
    let output = run_clang_proofs(&root, &[name.to_owned()]);
    assert!(output.status.success(), "{output:?}");
    fs::remove_dir_all(root).expect("remove completed proof directory");
}
