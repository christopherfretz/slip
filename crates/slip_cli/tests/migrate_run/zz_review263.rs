//! Review probes for WP-263 (an unpaired written using-directive whose
//! nominee moves whole). Each case checks the post-image with clang.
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

const POLICY: &str = "stay legacy::stay()\nstay legacy::sys::keep()\n";

fn zz_run(
    tag: &str,
    source: &str,
    policy: &str,
    additional: &[(&str, &str)],
) -> (Value, String, case_scratch::Scratch) {
    let line = source.lines().position(|l| l.starts_with("int CAT(marker_")).unwrap() + 1;
    let source = &source.replace("marker_9;", &format!("marker_{line};"));
    let root = test_root(tag);
    let summary = run_with_options(&root, "0", source, policy, additional, &[]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    (summary, patch, root)
}

/// A read-only header holds `using namespace sys::fs;` but finds nothing
/// through it, so its reader keeps no member of `fs`. The header cannot be
/// written, so the image must still compile (no respelled-away `fs`).
#[test]
fn zz_review263_read_only_directive_finding_nothing() {
    let source = REPRO_A.replace(
        "int use() { using namespace sys::fs; return h(); }\n",
        "#include \"dep/ro2.h\"\nint use() { return sys::fs::h() + ro_use(); }\n",
    );
    let header = "#pragma once\ninline int ro_use() { using namespace sys::fs; return 0; }\n";
    let (summary, patch, root) = zz_run("zz263-ro2", &source, POLICY, &[("dep/ro2.h", header)]);
    eprintln!("ZZ263 {summary:?}\n{patch}");
    assert!(!patch.lines().any(|l| l.starts_with("+++") && l.contains("ro2.h")), "{patch}");
    wp343_compile_image("zz263-ro2", &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
}

/// The macro-written directive: the image must compile, whatever is pinned.
#[test]
fn zz_review263_macro_directive_image_compiles() {
    let source = REPRO_A.replace(
        "int use() { using namespace sys::fs; return h(); }",
        "#define USE_FS using namespace sys::fs;\nint use() { USE_FS return h(); }",
    );
    let (summary, patch, root) = zz_run("zz263-macro", &source, POLICY, &[]);
    eprintln!("ZZ263 {summary:?}\n{patch}");
    wp343_compile_image(
        "zz263-macro",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// `fs` has an inline namespace whose member stays and is found through the
/// directive: respelling the directive to the moved `fs` would lose it.
#[test]
fn zz_review263_inline_namespace_stayer() {
    let source = REPRO_A.replace(
        "namespace fs { int h() { return 0; } }",
        "namespace fs { int h() { return 0; } inline namespace v1 { int fkeep() { return 0; } } }",
    );
    let source = source.replace("return h(); }", "return h() + fkeep(); }");
    let policy = format!("{POLICY}stay legacy::sys::fs::fkeep()\n");
    let (summary, patch, root) = zz_run("zz263-inline", &source, &policy, &[]);
    eprintln!("ZZ263 {summary:?}\n{patch}");
    wp343_compile_image(
        "zz263-inline",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// An owned header with the directive is read by two units: in `m.cpp` `fs`
/// moves whole, in `b.cpp` a member of `fs` stays. Both images must compile.
#[test]
fn zz_review263_shared_header_two_observers() {
    let source = REPRO_A.replace(
        "int use() { using namespace sys::fs; return h(); }\n",
        "#include \"fsuse.h\"\nint use() { return use2(); }\n",
    );
    let header = "#pragma once\ninline int use2() { using namespace sys::fs; return h(); }\n";
    let b = "namespace legacy { namespace sys { namespace fs { int h(); int fkeep() { return 0; } } } }\n\
             namespace legacy { namespace sys { int keep(); } }\n\
             namespace legacy { int stay(); }\n\
             using namespace legacy;\n#include \"fsuse.h\"\n\
             int other() { return use2() + sys::fs::fkeep() + sys::keep() + stay(); }\n";
    let policy = format!("{POLICY}stay legacy::sys::fs::fkeep()\n");
    let (summary, patch, root) =
        zz_run("zz263-shared", &source, &policy, &[("fsuse.h", header), ("b.cpp", b)]);
    eprintln!("ZZ263 {summary:?}\n{patch}");
    wp343_compile_image(
        "zz263-shared",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp"],
        &patch,
    );
}

/// A namespace-scope directive whose nominee moves whole, found by a
/// qualified lookup through another namespace.
#[test]
fn zz_review263_namespace_scope_directive() {
    let source = REPRO_A.replace(
        "int use() { using namespace sys::fs; return h(); }\n",
        "namespace other { using namespace sys::fs; }\nint use() { return other::h(); }\n",
    );
    let (summary, patch, root) = zz_run("zz263-nsscope", &source, POLICY, &[]);
    eprintln!("ZZ263 {summary:?}\n{patch}");
    wp343_compile_image(
        "zz263-nsscope",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// The directive at file scope, after `using namespace legacy;`.
#[test]
fn zz_review263_file_scope_directive() {
    let source = REPRO_A.replace(
        "int use() { using namespace sys::fs; return h(); }",
        "using namespace sys::fs; int use() { return h(); }",
    );
    let (summary, patch, root) = zz_run("zz263-filescope", &source, POLICY, &[]);
    eprintln!("ZZ263 {summary:?}\n{patch}");
    wp343_compile_image(
        "zz263-filescope",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// The directive in a namespace body, the use unqualified in the same body.
#[test]
fn zz_review263_namespace_body_directive() {
    let source = REPRO_A.replace(
        "int use() { using namespace sys::fs; return h(); }",
        "namespace other { using namespace sys::fs; int use() { return h(); } } using other::use;",
    );
    let (summary, patch, root) = zz_run("zz263-nsbody", &source, POLICY, &[]);
    eprintln!("ZZ263 {summary:?}\n{patch}");
    wp343_compile_image(
        "zz263-nsbody",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}
