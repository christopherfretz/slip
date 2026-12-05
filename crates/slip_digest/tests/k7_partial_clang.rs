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

fn assert_macro_boundary_refused(output: &Output, mode: &str, fixture: &str, name: &str) {
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{diagnostics}");
    let boundary = format!("{fixture}/macro-boundary:");
    let error = format!("error: k7-proof-macro-leak {name}");
    let mode = format!("{mode}: ");
    assert!(diagnostics.starts_with(&mode), "{diagnostics}");
    assert!(
        diagnostics.lines().any(|line| {
            let line = line.strip_prefix(&mode).unwrap_or(line);
            let line = line.strip_prefix("./").unwrap_or(line);
            line.starts_with(&boundary) && line.ends_with(&error)
        }),
        "{diagnostics}"
    );
}

const STACK_DEF: &str = "#define MX(x) x
#define MX2(x) MX(x)
template <class T, class Q, void *P> struct W {};
template <class T, void_t<MX2(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
";

const REVIEW_LEAK_USE: &str = "#define MX(x) x
#define MX2(x) MX(x)
template <class T, class Q, void *P> struct W {};
template <class T, void_t<LEAKMX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
#undef LEAKMX
";

const USE_MX: &str = "template <class T, class Q, void *P> struct W {};
template <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
";

fn assert_stack_directive_refused(output: &Output, mode: &str, path: &str) {
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{diagnostics}");
    assert!(
        diagnostics.contains(&format!("{mode}: clang++-19 macro definition dump failed")),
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

fn assert_forged_undef_cannot_hide_leak(label: &str, first: &str, second: &str) {
    let root = proof_root(label);
    write_case(&root, "Leak-A1", first, PROOF_BOX, &[]);
    write_case(&root, "Leak-A2", second, PROOF_BOX, &[]);
    let cohort = run_clang_proofs(&root, &["Leak-A1".to_owned(), "Leak-A2".to_owned()]);
    fs::remove_dir_all(root).expect("remove completed cohort directory");
    assert_macro_boundary_refused(&cohort, "A", "Leak-A1", "LEAKMX");
}

#[test]
fn clang_proof_raw_string_cannot_hide_a_macro_leak() {
    let first =
        format!("#define LEAKMX(x) x\nconst char *hide = R\"(\n#undef LEAKMX\n)\";\n{STACK_DEF}");
    let second = format!("{LEAK_USE}#undef LEAKMX\n");
    assert_forged_undef_cannot_hide_leak("raw-string", &first, &second);
}

#[test]
fn clang_proof_expanded_directive_text_cannot_hide_a_macro_leak() {
    let first = format!(
        "#define LEAKMX(x) x\n#define K7H #undef LEAKMX\n[[k7::note(\nK7H\n)]] int k7_hide;\n\
         #undef K7H\n{STACK_DEF}"
    );
    assert_forged_undef_cannot_hide_leak("expanded-undef", &first, REVIEW_LEAK_USE);
}

#[test]
fn clang_proof_boundary_guards_are_checked_when_binding_errors_are_expected() {
    let root = proof_root("conditional-leak");
    let first = format!("#include \"effects.h\"\n{STACK_DEF}");
    let second = format!(
        "#if !defined(PROOF) || !defined(B)\n#define LEAKMX(x) x\n#endif\n{LEAK_USE}\n#undef LEAKMX\n"
    );
    write_case(
        &root,
        "Leak-A1",
        &first,
        PROOF_BOX,
        &[("effects.h", "#if defined(PROOF) && defined(B)\n#define LEAKMX(x) x\n#endif\n")],
    );
    write_case(&root, "Leak-A2", &second, PROOF_BOX, &[]);
    let output = run_clang_proofs(&root, &["Leak-A1".to_owned(), "Leak-A2".to_owned()]);
    fs::remove_dir_all(root).expect("remove completed proof directory");
    assert_macro_boundary_refused(&output, "PROOF+B", "Leak-A1", "LEAKMX");
    assert!(
        String::from_utf8_lossy(&output.stderr).starts_with("PROOF+B: Leak-A1/macro-boundary:")
    );
}

/// Check every fixture boundary in one B-mode cohort. The A-mode control
/// paths keep that run valid before the proof reaches B and its diagnostics.
#[test]
fn clang_proof_checks_each_macro_boundary_in_cohorts() {
    let cases = [
        (
            "leak",
            LEAK_DEFINITION.to_owned(),
            LEAK_USE.to_owned(),
            "first",
            "error: k7-proof-macro-leak LEAKMX",
        ),
        (
            "later-undef",
            LEAK_DEFINITION.replace("LEAKMX", "LEAK_UNDEF"),
            format!("{}#undef LEAK_UNDEF\n", LEAK_USE.replace("LEAKMX", "LEAK_UNDEF")),
            "first",
            "error: k7-proof-macro-leak LEAK_UNDEF",
        ),
        (
            "ucn-name",
            format!("#define LEAK\\u00E9(x) x\n{STACK_DEF}"),
            format!("{}#undef LEAK\\u00E9\n", LEAK_USE.replace("LEAKMX", r"LEAK\u00E9")),
            "first",
            "error: k7-proof-macro-leak LEAKé",
        ),
        (
            "dollar-name",
            format!("#define LEAK$MX(x) x\n{STACK_DEF}"),
            format!("{}#undef LEAK$MX\n", LEAK_USE.replace("LEAKMX", "LEAK$MX")),
            "first",
            "error: k7-proof-macro-leak LEAK$MX",
        ),
        (
            "baseline-function",
            format!("#undef __clang_patchlevel__\n#define __clang_patchlevel__(x) x\n{STACK_DEF}"),
            format!(
                "{}#undef __clang_patchlevel__\n#define __clang_patchlevel__ 7\n",
                LEAK_USE.replace("LEAKMX", "__clang_patchlevel__"),
            ),
            "first",
            "error: '__clang_patchlevel__' macro redefined",
        ),
        (
            "baseline-value",
            format!("#undef __clang_minor__\n#define __clang_minor__ 99\n{STACK_DEF}"),
            format!(
                "#if __clang_minor__ == 99\n#define LEAK_VALUE(x) x\n#endif\n{}\
                 #undef LEAK_VALUE\n#undef __clang_minor__\n#define __clang_minor__ 1\n",
                LEAK_USE.replace("LEAKMX", "LEAK_VALUE"),
            ),
            "first",
            "error: '__clang_minor__' macro redefined",
        ),
        (
            "builtin-name",
            format!("#undef __FILE_NAME__\n#define __FILE_NAME__(x) x\n{STACK_DEF}"),
            format!("{}#undef __FILE_NAME__\n", LEAK_USE.replace("LEAKMX", "__FILE_NAME__")),
            "second",
            "error: k7-proof-macro-leak __FILE_NAME__",
        ),
        (
            "command-line",
            format!("#undef B\n#define B(x) x\n{STACK_DEF}"),
            format!("{}#undef B\n#define B 1\n", LEAK_USE.replace("LEAKMX", "B")),
            "first",
            "error: 'B' macro redefined",
        ),
    ];
    let in_b = |body: &str| format!("#ifdef B\n{body}\n#else\n{STACK_DEF}\n#endif\n");
    let cohort = proof_root("macro-boundaries");
    let alone = proof_root("macro-boundaries-alone");
    let mut cohort_names = Vec::new();
    let mut alone_names = Vec::new();
    for (name, first, second, _, _) in &cases {
        let definer = format!("{name}-first");
        let consumer = format!("{name}-second");
        write_case(&cohort, &definer, &in_b(first), PROOF_BOX, &[]);
        let second = in_b(second);
        write_case(&cohort, &consumer, &second, PROOF_BOX, &[]);
        write_case(&alone, &consumer, &second, PROOF_BOX, &[]);
        cohort_names.extend([definer, consumer.clone()]);
        alone_names.push(consumer);
    }
    for (name, source) in [
        ("raw-string-second", format!("{LEAK_USE}#undef LEAKMX\n")),
        ("expanded-undef-second", REVIEW_LEAK_USE.to_owned()),
    ] {
        write_case(&alone, name, &in_b(&source), PROOF_BOX, &[]);
        alone_names.push(name.to_owned());
    }
    let output = run_clang_proofs(&cohort, &cohort_names);
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{diagnostics}");
    assert!(diagnostics.starts_with("B: "), "{diagnostics}");
    for (name, _, _, region, error) in cases {
        let boundary = format!("{name}-{region}/macro-boundary:");
        assert!(
            diagnostics.lines().any(|line| line.starts_with(&boundary) && line.contains(error)),
            "missing {boundary} {error}\n{diagnostics}",
        );
    }
    assert!(
        diagnostics.lines().any(|line| {
            line.trim_start_matches("./").starts_with("builtin-name-first/main.cpp:")
                && line.contains("error: undefining builtin macro")
        }),
        "{diagnostics}",
    );

    let output = run_clang_proofs(&alone, &alone_names);
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{diagnostics}");
    assert!(diagnostics.starts_with("B: "), "{diagnostics}");
    for name in alone_names {
        let path = format!("{name}/main.cpp:");
        assert!(
            diagnostics.lines().any(|line| {
                line.trim_start_matches("./").starts_with(&path)
                    && line.contains("error:")
                    && !line.contains("undefining builtin macro")
            }),
            "missing isolated fixture error {path}\n{diagnostics}",
        );
    }
    fs::remove_dir_all(cohort).expect("remove completed proof directory");
    fs::remove_dir_all(alone).expect("remove completed proof directory");
}

#[test]
fn clang_proof_refuses_a_forged_defined_directive() {
    let root = proof_root("forged-defined");
    let source = format!("const char *text = R\"(\n#define defined(x) x\n)\";\n{STACK_DEF}");
    write_case(&root, "Forged-Defined", &source, PROOF_BOX, &[]);
    let output = run_clang_proofs(&root, &["Forged-Defined".to_owned()]);
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{diagnostics}");
    assert!(
        diagnostics.starts_with("A: clang++-19 macro baseline probe failed\n")
            && diagnostics.contains(
                "macro-baseline.cpp:2:9: error: 'defined' cannot be used as a macro name"
            ),
        "{diagnostics}",
    );
    fs::remove_dir_all(root).expect("remove completed proof directory");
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
fn clang_proof_accepts_local_undef_and_directive_text_in_strings() {
    let root = proof_root("macro-controls");
    let raw_definitions = r#"
const char *text = R"defs(
#define ONLY_TEXT(x) x
#define __LINE__ already_defined_by_clang
#define __has_include(x) also_defined_by_clang
#define push_macro poisoned_in_fixture_code
#define and invalid_operator_token
#define BAD-TOKEN cannot_be_a_macro
)defs";
"#;
    let stack_names = r#"
const char *plain = "push_macro pop_macro";
const char *raw = R"macro(
#pragma push_macro("MX")
_Pragma("pop_macro(\"MX\")")
)macro";
"#;
    let cases = [
        ("Local-Undef", format!("{LEAK_DEFINITION}#undef LEAKMX\n")),
        ("Raw-Macro-Text", format!("{raw_definitions}{STACK_DEF}")),
        ("Stack-Pragma-Strings", format!("{stack_names}{STACK_DEF}")),
    ];
    for (name, source) in &cases {
        write_case(&root, name, source, PROOF_BOX, &[]);
    }
    let names = cases.map(|(name, _)| name.to_owned());
    let output = run_clang_proofs(&root, &names);
    fs::remove_dir_all(root).expect("remove completed proof directory");
    assert!(output.status.success(), "{output:?}");
}

fn write_stack_variant(
    root: &Path,
    names: &mut Vec<String>,
    prefix: &str,
    first: &str,
    second: &str,
    headers: &[(&str, &str, &str)],
) {
    for (name, source) in [("A1", first), ("A2", second)] {
        let headers: Vec<_> = headers.iter().filter(|h| h.0 == name).map(|h| (h.1, h.2)).collect();
        let name = format!("{prefix}{name}");
        write_case(root, &name, source, PROOF_BOX, &headers);
        names.push(name);
    }
}

#[test]
fn clang_proof_rejects_stack_directive_variants() {
    let root = proof_root("stack-directive-variants");
    let mut names = Vec::new();
    for ns in ["clang ", "GCC ", "STDC "] {
        write_stack_variant(
            &root,
            &mut names,
            &format!("ns-{}-", ns.trim()),
            &format!(
                "#define LEAKMX(x) x\n#pragma {ns}push_macro(\"LEAKMX\")\n#undef LEAKMX\n{STACK_DEF}"
            ),
            &format!("#pragma {ns}pop_macro(\"LEAKMX\")\n{REVIEW_LEAK_USE}"),
            &[],
        );
    }
    write_stack_variant(
        &root,
        &mut names,
        "mspragma-",
        &format!(
            "#define LEAKMX(x) x\n__pragma(push_macro(\"LEAKMX\"))\n#undef LEAKMX\n{STACK_DEF}"
        ),
        &format!("__pragma(pop_macro(\"LEAKMX\"))\n{REVIEW_LEAK_USE}"),
        &[],
    );
    write_stack_variant(
        &root,
        &mut names,
        "splice-",
        &format!(
            "#define LEAKMX(x) x\n#pragma push_mac\\\nro(\"LEAKMX\")\n#undef LEAKMX\n{STACK_DEF}"
        ),
        &format!("#pragma pop_mac\\\nro(\"LEAKMX\")\n{REVIEW_LEAK_USE}"),
        &[],
    );
    write_stack_variant(
        &root,
        &mut names,
        "system-header-",
        &format!("#define LEAKMX(x) x\n#include \"sys.h\"\n#undef LEAKMX\n{STACK_DEF}"),
        &format!("#include \"sys.h\"\n{REVIEW_LEAK_USE}"),
        &[
            ("A1", "sys.h", "#pragma GCC system_header\n#pragma push_macro(\"LEAKMX\")\n"),
            ("A2", "sys.h", "#pragma GCC system_header\n#pragma pop_macro(\"LEAKMX\")\n"),
        ],
    );
    write_stack_variant(
        &root,
        &mut names,
        "wrapped-string-",
        &format!(
            "#define LEAKMX(x) x\n#define K7P(s) _Pragma(s)\nK7P(\"push_macro(\\\"LEAKMX\\\")\")\n\
             #undef LEAKMX\n#undef K7P\n{STACK_DEF}"
        ),
        &format!(
            "#define K7P _Pragma(\"pop_macro(\\\"LEAKMX\\\")\")\nK7P\n#undef K7P\n{REVIEW_LEAK_USE}"
        ),
        &[],
    );
    write_stack_variant(
        &root,
        &mut names,
        "raw-pragma-",
        &format!(
            "#define LEAKMX(x) x\n_Pragma(R\"(push_macro(\"LEAKMX\"))\")\n#undef LEAKMX\n{STACK_DEF}"
        ),
        &format!("_Pragma(R\"(pop_macro(\"LEAKMX\"))\")\n{REVIEW_LEAK_USE}"),
        &[],
    );
    write_stack_variant(
        &root,
        &mut names,
        "",
        &format!("#define LEAKMX(x) x\n#include \"push.h\"\n#undef LEAKMX\n{STACK_DEF}"),
        &format!("#include \"../A1/pop.h\"\n{REVIEW_LEAK_USE}"),
        &[
            ("A1", "push.h", "#pragma push_macro(\"LEAKMX\")\n"),
            ("A1", "pop.h", "#pragma pop_macro(\"LEAKMX\")\n"),
        ],
    );
    let output = run_clang_proofs(&root, &names);
    fs::remove_dir_all(root).expect("remove completed proof directory");
    for path in [
        "ns-clang-A2/main.cpp:",
        "ns-GCC-A2/main.cpp:",
        "ns-STDC-A2/main.cpp:",
        "mspragma-A2/main.cpp:",
        "splice-A2/main.cpp:",
        "system-header-A2/sys.h:",
        "wrapped-string-A2/main.cpp:",
        "raw-pragma-A2/main.cpp:",
        "A2/../A1/pop.h:",
    ] {
        assert_stack_directive_refused(&output, "A", path);
    }
}
