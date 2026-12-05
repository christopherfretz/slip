//! Review 287 probes: macro state carried across K7 proof fixtures through
//! Clang's push_macro/pop_macro stack, which neither the per-region `-dD`
//! check nor the end-of-cohort `-dM` check sees. Each later fixture fails
//! when compiled alone (checked here too), so the cohort is weaker than the
//! per-fixture compile it stands for.

#[path = "../../slip_kiln/tests/common/work_root.rs"]
#[allow(dead_code, reason = "the proof uses only the ordinary test work root")]
mod work_root;

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const PROOF_BOX: &str = include_str!("head_coverage/k7-partial/proof-box.h");

fn write_case(root: &Path, name: &str, body: &str) {
    let dir = root.join(name);
    fs::create_dir(&dir).expect("each proof case has a unique name");
    fs::write(dir.join("main.cpp"), body).expect("proof main");
    fs::write(dir.join("proof.h"), PROOF_BOX).expect("binding proof header");
}

fn proof_root(name: &str) -> PathBuf {
    let work = work_root::work_root_or(env!("CARGO_TARGET_TMPDIR"));
    let root = work.join(format!("zz-k7-proof-{name}-{}", std::process::id()));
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
";

const USE_MX: &str = "template <class T, class Q, void *P> struct W {};
template <class T, void_t<MX(typename T::X)> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
";

/// The cohort must fail (the second fixture depends on the first), and the
/// second fixture alone must fail (it is not self-contained).
fn assert_cross_fixture_leak(label: &str, first: &str, second: &str) {
    let root = proof_root(label);
    write_case(&root, "Leak-A1", first);
    write_case(&root, "Leak-A2", second);
    let cohort = run(&root, &["Leak-A1", "Leak-A2"]);
    let alone_root = proof_root(&format!("{label}-alone"));
    write_case(&alone_root, "Leak-A2", second);
    let alone = run(&alone_root, &["Leak-A2"]);
    assert!(!alone.status.success(), "{label}: the second fixture is not self-contained");
    assert!(
        !cohort.status.success(),
        "{label}: the cohort proves a fixture that fails alone: {}",
        String::from_utf8_lossy(&cohort.stderr)
    );
    fs::remove_dir_all(root).expect("remove");
    fs::remove_dir_all(alone_root).expect("remove");
}

#[test]
fn zz_review287_push_pop_unprotected() {
    assert_cross_fixture_leak(
        "pushpop",
        &format!("#define LEAKMX(x) x\n#pragma push_macro(\"LEAKMX\")\n#undef LEAKMX\n{DEF}"),
        &format!("#pragma pop_macro(\"LEAKMX\")\n{USE_LEAK}#undef LEAKMX\n"),
    );
}

#[test]
fn zz_review287_pragma_operator_push_pop() {
    assert_cross_fixture_leak(
        "pragma-op",
        &format!("#define LEAKMX(x) x\n_Pragma(\"push_macro(\\\"LEAKMX\\\")\")\n#undef LEAKMX\n{DEF}"),
        &format!("_Pragma(\"pop_macro(\\\"LEAKMX\\\")\")\n{USE_LEAK}#undef LEAKMX\n"),
    );
}

#[test]
fn zz_review287_push_pop_protected() {
    assert_cross_fixture_leak(
        "pushpop-protected",
        &format!("{DEF}#pragma push_macro(\"MX\")\n"),
        &format!("#pragma pop_macro(\"MX\")\n{USE_MX}"),
    );
}

/// Not a leak through Clang's macro table: the `-dD` text reader takes a
/// raw-string line for a directive. Severity N.
#[test]
fn zz_review287_raw_string_hides_undef() {
    assert_cross_fixture_leak(
        "raw-string",
        &format!("#define LEAKMX(x) x\nconst char *hide = R\"(\n#undef LEAKMX\n)\";\n{DEF}"),
        &format!("{USE_LEAK}#undef LEAKMX\n"),
    );
}
