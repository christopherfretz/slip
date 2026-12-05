//! Review 287 r1 probes.
//!
//! 1. `zz_review287r1_macro_forged_undef_hides_leak`: the region check's
//!    awk decides which `-dD` lines are `#undef` directives. A macro that
//!    expands to `# undef LEAKMX` inside an unknown attribute's argument
//!    (a warning only) prints a line that awk takes for a directive, so a
//!    real leak passes the cohort. No raw string is involved, so the
//!    documented `macro-region-raw-string-directives` limit does not name
//!    it. Asserts the wanted (fail-closed) behaviour: FAILS on head.
//! 2. `zz_review287r1_stack_variants_refused`: push/pop spelled through
//!    pragma namespaces, `__pragma`, a line splice, a system header, a
//!    macro-wrapped `_Pragma` string, a raw-string `_Pragma` and a header in
//!    another fixture's directory. All refused at Clang's poison error:
//!    PASSES on head.

#[path = "../../slip_kiln/tests/common/work_root.rs"]
#[allow(dead_code, reason = "the proof uses only the ordinary test work root")]
mod work_root;

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const PROOF_BOX: &str = include_str!("head_coverage/k7-partial/proof-box.h");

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
    let root = work.join(format!("zz-k7r1-{name}-{}", std::process::id()));
    fs::create_dir(&root).expect("new Clang proof directory");
    root
}

fn run(root: &Path, names: &[&str]) -> Output {
    fs::write(root.join("cases.txt"), format!("{}\n", names.join("\n"))).expect("inventory");
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/head_coverage/k7-partial/prove-clang.sh");
    Command::new("bash").arg(script).arg(root).arg(names.len().to_string()).output().expect("run")
}

const DEF: &str = "#define MX(x) x
#define MX2(x) MX(x)
template <class T, class Q, void *P> struct W {};
template <class T, void_t<MX2(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
";

const USE_LEAK: &str = "#define MX(x) x
#define MX2(x) MX(x)
template <class T, class Q, void *P> struct W {};
template <class T, void_t<LEAKMX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
#undef LEAKMX
";

#[test]
fn zz_review287r1_macro_forged_undef_hides_leak() {
    let first = format!(
        "#define LEAKMX(x) x\n#define K7H #undef LEAKMX\n[[k7::note(\nK7H\n)]] int k7_hide;\n\
         #undef K7H\n{DEF}"
    );
    let alone_root = proof_root("forge-alone");
    write_case(&alone_root, "A2", USE_LEAK, &[]);
    let alone = run(&alone_root, &["A2"]);
    assert_eq!(alone.status.code(), Some(1), "the second fixture is not self-contained");
    fs::remove_dir_all(alone_root).unwrap();

    let root = proof_root("forge");
    write_case(&root, "A1", &first, &[]);
    write_case(&root, "A2", USE_LEAK, &[]);
    let cohort = run(&root, &["A1", "A2"]);
    let text = String::from_utf8_lossy(&cohort.stderr).into_owned()
        + &String::from_utf8_lossy(&cohort.stdout);
    fs::remove_dir_all(root).unwrap();
    assert_eq!(cohort.status.code(), Some(1), "leak hidden by a forged -dD line: {text}");
}

fn refused(label: &str, first: &str, second: &str, headers: &[(&str, &str, &str)]) {
    let root = proof_root(label);
    let h1: Vec<_> = headers.iter().filter(|h| h.0 == "A1").map(|h| (h.1, h.2)).collect();
    let h2: Vec<_> = headers.iter().filter(|h| h.0 == "A2").map(|h| (h.1, h.2)).collect();
    write_case(&root, "A1", first, &h1);
    write_case(&root, "A2", second, &h2);
    let out = run(&root, &["A1", "A2"]);
    let text = String::from_utf8_lossy(&out.stderr).into_owned();
    fs::remove_dir_all(root).unwrap();
    assert_eq!(out.status.code(), Some(1), "{label}: {text}");
    assert!(text.contains("error: attempt to use a poisoned identifier"), "{label}: {text}");
}

#[test]
fn zz_review287r1_stack_variants_refused() {
    for ns in ["clang ", "GCC ", "STDC "] {
        refused(
            &format!("ns-{}", ns.trim()),
            &format!(
                "#define LEAKMX(x) x\n#pragma {ns}push_macro(\"LEAKMX\")\n#undef LEAKMX\n{DEF}"
            ),
            &format!("#pragma {ns}pop_macro(\"LEAKMX\")\n{USE_LEAK}"),
            &[],
        );
    }
    refused(
        "mspragma",
        &format!("#define LEAKMX(x) x\n__pragma(push_macro(\"LEAKMX\"))\n#undef LEAKMX\n{DEF}"),
        &format!("__pragma(pop_macro(\"LEAKMX\"))\n{USE_LEAK}"),
        &[],
    );
    refused(
        "splice",
        &format!("#define LEAKMX(x) x\n#pragma push_mac\\\nro(\"LEAKMX\")\n#undef LEAKMX\n{DEF}"),
        &format!("#pragma pop_mac\\\nro(\"LEAKMX\")\n{USE_LEAK}"),
        &[],
    );
    refused(
        "system-header",
        &format!("#define LEAKMX(x) x\n#include \"sys.h\"\n#undef LEAKMX\n{DEF}"),
        &format!("#include \"sys.h\"\n{USE_LEAK}"),
        &[
            ("A1", "sys.h", "#pragma GCC system_header\n#pragma push_macro(\"LEAKMX\")\n"),
            ("A2", "sys.h", "#pragma GCC system_header\n#pragma pop_macro(\"LEAKMX\")\n"),
        ],
    );
    refused(
        "wrapped-string",
        &format!(
            "#define LEAKMX(x) x\n#define K7P(s) _Pragma(s)\nK7P(\"push_macro(\\\"LEAKMX\\\")\")\n\
             #undef LEAKMX\n#undef K7P\n{DEF}"
        ),
        &format!("#define K7P _Pragma(\"pop_macro(\\\"LEAKMX\\\")\")\nK7P\n#undef K7P\n{USE_LEAK}"),
        &[],
    );
    refused(
        "raw-pragma",
        &format!("#define LEAKMX(x) x\n_Pragma(R\"(push_macro(\"LEAKMX\"))\")\n#undef LEAKMX\n{DEF}"),
        &format!("_Pragma(R\"(pop_macro(\"LEAKMX\"))\")\n{USE_LEAK}"),
        &[],
    );
    refused(
        "other-fixture-dir",
        &format!("#define LEAKMX(x) x\n#include \"push.h\"\n#undef LEAKMX\n{DEF}"),
        &format!("#include \"../A1/pop.h\"\n{USE_LEAK}"),
        &[
            ("A1", "push.h", "#pragma push_macro(\"LEAKMX\")\n"),
            ("A1", "pop.h", "#pragma pop_macro(\"LEAKMX\")\n"),
        ],
    );
}
