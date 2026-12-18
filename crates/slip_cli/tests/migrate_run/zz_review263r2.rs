//! Review probes for WP-263 round 2: namespace-scope delivery of the
//! moved-nominee respelling. Each case prints the publication gate and
//! checks the post-image with clang.
use super::wp438_judge::run_with_options;
use super::*;

const REPRO_A: &str = "#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy { namespace sys { namespace fs { int h() { return 0; } } int g() { return 0; } } }
namespace legacy { namespace sys { int keep() { return 0; } } }
namespace legacy { struct Base { int v = 1; }; }
namespace legacy { int stay() { Base b; return b.v - 1; } }
using namespace legacy;
int use() { using namespace sys::fs; return h(); }
int CAT(marker_,__LINE__);
int main() { return stay() + sys::g() + sys::keep() + use() + marker_9; }
";
const FUNCTION_SCOPE: &str = "int use() { using namespace sys::fs; return h(); }";
const POLICY: &str = "stay legacy::stay()\nstay legacy::sys::keep()\n";

fn zz_run(
    tag: &str,
    edits: &[(&str, &str)],
    policy: &str,
    additional: &[(&str, &str)],
) -> (Value, String, case_scratch::Scratch) {
    let mut source = REPRO_A.to_owned();
    for (from, to) in edits {
        assert!(source.contains(from), "{from}");
        source = source.replace(from, to);
    }
    let line = source.lines().position(|l| l.starts_with("int CAT(marker_")).unwrap() + 1;
    let source = source.replace("marker_9;", &format!("marker_{line};"));
    let root = test_root(tag);
    let summary = run_with_options(&root, "0", &source, policy, additional, &[]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let census = get_field(&summary, "stayer_census").and_then(|c| get_field(c, "pinned_by_class"));
    let gates: Vec<_> = get_field(&summary, "rounds")
        .and_then(Value::as_array)
        .map(|r| r.iter().filter_map(|round| get_field(round, "publication")).cloned().collect())
        .unwrap_or_default();
    eprintln!(
        "ZZ263R2 {tag} stop={:?} plan={:?} pinned={census:?} gates={gates:?}\n{patch}",
        get_str(&summary, "stop_reason"),
        get_str(&summary, "plan_state")
    );
    (summary, patch, root)
}

fn compiles(tag: &str, root: &case_scratch::Scratch, patch: &str, tus: &[&str]) {
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), tus, patch);
}

/// An owned header with a FILE-SCOPE `using namespace sys::fs;` is read by
/// two units: in `m.cpp` `fs` moves whole (Kiln: Empty, so the claim is the
/// respelling), in `b.cpp` a member of `fs` stays and is found through the
/// header's directive (Kiln: Declaration). The two observers' claims on the
/// header's directive differ; both images must compile.
#[test]
fn zz_review263r2_shared_header_file_scope_two_observers() {
    let header = "#pragma once\nusing namespace sys::fs;\ninline int use2() { return h(); }\n";
    let b = "namespace legacy { namespace sys { namespace fs { int h(); int fkeep() { return 0; } } } }\n\
             namespace legacy { namespace sys { int keep(); } }\n\
             namespace legacy { int stay(); }\n\
             using namespace legacy;\n#include \"fsuse.h\"\n\
             int other() { return use2() + fkeep() + sys::keep() + stay(); }\n";
    let policy = format!("{POLICY}stay legacy::sys::fs::fkeep()\n");
    let use_hdr = "#include \"fsuse.h\"\nint use() { return use2(); }";
    let (_, patch, root) = zz_run(
        "zz263r2-shared-file",
        &[(FUNCTION_SCOPE, use_hdr)],
        &policy,
        &[("fsuse.h", header), ("b.cpp", b)],
    );
    compiles("zz263r2-shared-file", &root, &patch, &["m.cpp", "b.cpp"]);
}

/// File-scope directive; `fs` has an inline namespace whose member stays and
/// is found through the directive. Respelling to the moved `fs` alone would
/// lose it.
#[test]
fn zz_review263r2_file_scope_inline_namespace_stayer() {
    let fs = "namespace fs { int h() { return 0; } }";
    let fs2 = "namespace fs { int h() { return 0; } inline namespace v1 { int fkeep() { return 0; } } }";
    let policy = format!("{POLICY}stay legacy::sys::fs::fkeep()\n");
    let (_, patch, root) = zz_run(
        "zz263r2-inline-file",
        &[(fs, fs2), (FUNCTION_SCOPE, "using namespace sys::fs; int use() { return h() + fkeep(); }")],
        &policy,
        &[],
    );
    assert!(!patch.lines().any(|l| l.starts_with('+') && l.contains("using namespace ::acme::sys::fs;") && !l.contains("legacy")), "{patch}");
    compiles("zz263r2-inline-file", &root, &patch, &["m.cpp"]);
}

/// File-scope directive; a member of `fs` that stays is declared only AFTER
/// the directive (a later reopening) and found through it.
#[test]
fn zz_review263r2_file_scope_late_stayer() {
    let (_, patch, root) = zz_run(
        "zz263r2-late-file",
        &[(
            FUNCTION_SCOPE,
            "using namespace sys::fs;\nnamespace legacy { namespace sys { namespace fs { int fkeep() { return 0; } } } }\nint use() { return h() + fkeep(); }",
        )],
        &format!("{POLICY}stay legacy::sys::fs::fkeep()\n"),
        &[],
    );
    assert!(!patch.lines().any(|l| l.starts_with('+') && l.contains("using namespace ::acme::sys::fs;") && !l.contains("legacy")), "{patch}");
    compiles("zz263r2-late-file", &root, &patch, &["m.cpp"]);
}

/// File-scope directive written from the root (`legacy::sys::fs`, as in
/// FSUniqueIDTest.cpp's `using namespace llvm::sys::fs;`).
#[test]
fn zz_review263r2_file_scope_from_root() {
    let (_, patch, root) = zz_run(
        "zz263r2-root-file",
        &[(FUNCTION_SCOPE, "using namespace legacy::sys::fs; int use() { return h(); }")],
        POLICY,
        &[],
    );
    compiles("zz263r2-root-file", &root, &patch, &["m.cpp"]);
}

/// File-scope directive written by a macro: the image compiles.
#[test]
fn zz_review263r2_file_scope_macro() {
    let (_, patch, root) = zz_run(
        "zz263r2-macro-file",
        &[(FUNCTION_SCOPE, "#define USE_FS using namespace sys::fs;\nUSE_FS int use() { return h(); }")],
        POLICY,
        &[],
    );
    assert!(!patch.contains("::acme::sys::fs;"), "{patch}");
    compiles("zz263r2-macro-file", &root, &patch, &["m.cpp"]);
}

/// A file-scope directive in a READ-ONLY header whose nominee moves whole;
/// the owned TU uses `h` unqualified through it.
#[test]
fn zz_review263r2_read_only_header_file_scope() {
    let header = "#pragma once\nusing namespace sys::fs;\n";
    let (_, patch, root) = zz_run(
        "zz263r2-ro-file",
        &[(FUNCTION_SCOPE, "#include \"dep/ro3.h\"\nint use() { return h(); }")],
        POLICY,
        &[("dep/ro3.h", header)],
    );
    assert!(!patch.lines().any(|l| l.starts_with("+++") && l.contains("ro3.h")), "{patch}");
    compiles("zz263r2-ro-file", &root, &patch, &["m.cpp"]);
}

/// The same nominee nominated twice: at file scope and again in a body.
#[test]
fn zz_review263r2_file_and_block_scope() {
    let (_, patch, root) = zz_run(
        "zz263r2-two",
        &[(FUNCTION_SCOPE, "using namespace sys::fs; int use() { using namespace sys::fs; return h(); }")],
        POLICY,
        &[],
    );
    compiles("zz263r2-two", &root, &patch, &["m.cpp"]);
}

/// A namespace-scope directive inside the split root (`namespace legacy`,
/// in a part whose `stay2` stays and finds `h` through it).
#[test]
fn zz_review263r2_directive_in_staying_part_of_root() {
    let (_, patch, root) = zz_run(
        "zz263r2-in-root",
        &[(FUNCTION_SCOPE, "namespace legacy { using namespace sys::fs; int stay2() { return h(); } }\nint use() { return stay2(); }")],
        &format!("{POLICY}stay legacy::stay2()\n"),
        &[],
    );
    compiles("zz263r2-in-root", &root, &patch, &["m.cpp"]);
}

/// A namespace-body directive, and a second namespace nominating that one
/// (transitive: `h` is found through `using namespace other;`).
#[test]
fn zz_review263r2_transitive_nomination() {
    let (_, patch, root) = zz_run(
        "zz263r2-transitive",
        &[(FUNCTION_SCOPE, "namespace other { using namespace sys::fs; }\nnamespace third { using namespace other; int u() { return h(); } }\nint use() { return third::u(); }")],
        POLICY,
        &[],
    );
    compiles("zz263r2-transitive", &root, &patch, &["m.cpp"]);
}

/// The file-scope respelling with the judge-offer gate on (`--judge-rounds 2`):
/// the directive's keep offer must not survive its replacement by the
/// required respelling. The image compiles and verifies.
#[test]
fn zz_review263r2_file_scope_with_judge() {
    let source = REPRO_A.replace(FUNCTION_SCOPE, "using namespace sys::fs; int use() { return h(); }");
    let root = test_root("zz263r2-judge");
    let summary = run_with_options(&root, "2", &source, POLICY, &[], &[]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let judge = (get_field(&summary, "judge_passes").cloned(), get_field(&summary, "judge_unattributed").cloned());
    eprintln!("ZZ263R2J stop={:?} judge={judge:?}\n{patch}", get_str(&summary, "stop_reason"));
    assert!(patch.lines().any(|l| l.starts_with("+using namespace ::acme::sys::fs;")), "{patch}");
    compiles("zz263r2-judge", &root, &patch, &["m.cpp"]);
}
