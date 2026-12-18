//! An unpaired written using-directive whose nominee moves whole is
//! respelled to the moved namespace (`spec/migrate.md` §11.5).
use super::wp438_judge::run_with_options;
use super::*;

const CLASS: &str = "spell_rejected:admit_image_lookup_failed";

// `legacy` splits (`stay()` stays), and so does `legacy::sys` (`keep()`
// stays), while `legacy::sys::fs` moves whole. The line-number paste refuses
// the admission of `Base`, so the site needs the in-place session, which
// reads `using namespace sys::fs;` as nominating the moved `fs`.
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

fn pinned(summary: &Value) -> Option<u64> {
    let census = get_field(summary, "stayer_census")?;
    get_u64(get_field(census, "pinned_by_class")?, CLASS)
}

fn run_case(
    tag: &str,
    source: &str,
    policy: &str,
    additional: &[(&str, &str)],
) -> (Value, String, case_scratch::Scratch) {
    let root = test_root(tag);
    let summary = run_with_options(&root, "0", source, policy, additional, &[]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    (summary, patch, root)
}

/// Repro A: the session forms, the directive is respelled to the moved
/// namespace, `Base` moves, and the image compiles.
#[test]
fn wp263_wholly_moved_nominee_respells_the_directive() {
    let (summary, patch, root) = run_case("wp263-repro-a", REPRO_A, POLICY, &[]);
    eprintln!("WP263 {summary:?}\n{patch}");
    assert_eq!(pinned(&summary), None, "{summary:?}");
    assert!(
        patch.contains("+int use() { using namespace ::acme::sys::fs; return h(); }"),
        "{patch}"
    );
    assert!(patch.contains("::acme::Base b;"), "{patch}");
    wp343_compile_image(
        "wp263-repro-a",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// A member of `fs` stays and is found through the directive: Kiln answers
/// `Declaration` for the retained part, so the directive is not respelled to
/// the moved namespace (which would lose `fkeep`) and the site pins.
#[test]
fn wp263_nominee_with_a_staying_member_refuses() {
    let source = REPRO_A.replace(
        "namespace fs { int h() { return 0; } }",
        "namespace fs { int h() { return 0; } int fkeep() { return 0; } }",
    );
    let source = source.replace("return h(); }", "return h() + fkeep(); }");
    let policy = format!("{POLICY}stay legacy::sys::fs::fkeep()\n");
    let (summary, patch, _) = run_case("wp263-staying-member", &source, &policy, &[]);
    eprintln!("WP263 {summary:?}\n{patch}");
    assert!(pinned(&summary).is_some(), "{summary:?}");
    assert!(!patch.contains("::acme::sys::fs"), "{patch}");
}

/// The directive nominates `sys`, which is split (`keep()` stays), not
/// wholly moved: no respelling to a moved namespace is admitted.
#[test]
fn wp263_split_nominee_refuses() {
    let source = REPRO_A.replace(
        "int use() { using namespace sys::fs; return h(); }",
        "int use() { using namespace sys; return g(); }",
    );
    let (summary, patch, _) = run_case("wp263-split-nominee", &source, POLICY, &[]);
    eprintln!("WP263 {summary:?}\n{patch}");
    assert!(pinned(&summary).is_some(), "{summary:?}");
    assert!(!patch.contains("using namespace ::acme::sys;"), "{patch}");
}

/// The directive is in a read-only header. The header's reader keeps what it
/// finds through `fs`, so `fs` does not move whole, and nothing writes the
/// header.
#[test]
fn wp263_directive_in_a_read_only_header_is_not_respelled() {
    let source = REPRO_A
        .replace("int use() { using namespace sys::fs; return h(); }\n", "#include \"dep/ro.h\"\n");
    let header = "#pragma once\nint use() { using namespace sys::fs; return h(); }\n";
    let (summary, patch, root) =
        run_case("wp263-read-only", &source, POLICY, &[("dep/ro.h", header)]);
    eprintln!("WP263 {summary:?}\n{patch}");
    assert!(!patch.lines().any(|l| l.starts_with("+++") && l.contains("ro.h")), "{patch}");
    assert!(!patch.contains("::acme::sys::fs"), "{patch}");
    assert!(patch.contains("namespace legacy { namespace sys { namespace fs { int h()"), "{patch}");
    wp343_compile_image(
        "wp263-read-only",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// The directive is written by a macro: its nomination is not tier-0 file
/// text, so it has no exact edit and the macro body is never respelled.
#[test]
fn wp263_directive_written_by_a_macro_is_not_respelled() {
    let source = REPRO_A.replace(
        "int use() { using namespace sys::fs; return h(); }",
        "#define USE_FS using namespace sys::fs;\nint use() { USE_FS return h(); }",
    );
    let source = source.replace("marker_9", "marker_10");
    let (summary, patch, _) = run_case("wp263-macro", &source, POLICY, &[]);
    eprintln!("WP263 {summary:?}\n{patch}");
    assert!(!patch.contains("::acme::sys::fs"), "{patch}");
    assert!(!patch.contains("#define USE_FS using namespace ::"), "{patch}");
}
