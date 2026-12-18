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

/// The function-scope directive line of [`REPRO_A`].
const FUNCTION_SCOPE: &str = "int use() { using namespace sys::fs; return h(); }";
const FILE_SCOPE: &str = "using namespace sys::fs; int use() { return h(); }";
const NAMESPACE_BODY: &str =
    "namespace other { using namespace sys::fs; int use() { return h(); } } using other::use;";
const NAMESPACE_QUALIFIED: &str =
    "namespace other { using namespace sys::fs; }\nint use() { return other::h(); }";

const RESPELLED: &str = "using namespace ::acme::sys::fs;";

fn pinned(summary: &Value) -> Option<u64> {
    let census = get_field(summary, "stayer_census")?;
    get_u64(get_field(census, "pinned_by_class")?, CLASS)
}

/// [`REPRO_A`] with `edits` applied; the marker's name follows its line.
fn run_case(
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
    eprintln!("WP263 {summary:?}\n{patch}");
    (summary, patch, root)
}

/// The publication gate checked the image and rejected no reader.
fn assert_verified(summary: &Value) {
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).unwrap();
    let gates: Vec<_> = rounds.iter().filter_map(|round| get_field(round, "publication")).collect();
    assert!(
        gates.iter().any(|gate| get_field(gate, "checked") == Some(&Value::Bool(true))),
        "{summary:?}"
    );
    for gate in gates {
        let rejected = get_field(gate, "rejected").and_then(Value::as_array).unwrap();
        assert!(rejected.is_empty(), "{summary:?}");
    }
    assert_ne!(get_str(summary, "stop_reason"), Some("verify_rejected"), "{summary:?}");
}

fn compiles(tag: &str, root: &case_scratch::Scratch, patch: &str) {
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], patch);
}

/// The directive is respelled whole, nothing pins, `fs` and `Base` move,
/// and the image compiles and verifies.
fn assert_respelled(tag: &str, directive: &str, expected: &str) {
    let (summary, patch, root) = run_case(tag, &[(FUNCTION_SCOPE, directive)], POLICY, &[]);
    assert_eq!(pinned(&summary), None, "{summary:?}");
    assert!(patch.lines().any(|l| l.starts_with('+') && l.contains(expected)), "{patch}");
    assert!(patch.contains("namespace acme { namespace sys { namespace fs { int h()"), "{patch}");
    assert!(patch.contains("::acme::Base b;"), "{patch}");
    assert_verified(&summary);
    compiles(tag, &root, &patch);
}

/// Repro A: the directive in a function body.
#[test]
fn wp263_wholly_moved_nominee_respells_the_directive() {
    let expected = format!("int use() {{ {RESPELLED} return h(); }}");
    assert_respelled("wp263-repro-a", FUNCTION_SCOPE, &expected);
}

/// The directive at file scope, after `using namespace legacy;`.
#[test]
fn wp263_file_scope_directive_is_respelled() {
    let expected = format!("+{RESPELLED} int use() {{ return ");
    assert_respelled("wp263-file-scope", FILE_SCOPE, &expected);
}

/// The directive in a namespace body, used unqualified in the same body.
#[test]
fn wp263_namespace_body_directive_is_respelled() {
    let expected = format!("namespace other {{ {RESPELLED} int use() {{ return ");
    assert_respelled("wp263-namespace-body", NAMESPACE_BODY, &expected);
}

/// The directive in a namespace body, found by a qualified lookup through
/// that namespace ([namespace.qual]/2).
#[test]
fn wp263_namespace_scope_directive_serves_a_qualified_lookup() {
    let expected = format!("namespace other {{ {RESPELLED} }}");
    assert_respelled("wp263-namespace-qualified", NAMESPACE_QUALIFIED, &expected);
}

/// `fs` keeps a member, found through the directive: Kiln answers
/// `Declaration` for the retained part, so the directive is never respelled
/// to the moved `fs` alone (which would lose `fkeep`).
fn stayer_case(tag: &str, directive: &str) -> (Value, String, case_scratch::Scratch) {
    let fs = "namespace fs { int h() { return 0; } }";
    let fs_keep = "namespace fs { int h() { return 0; } int fkeep() { return 0; } }";
    let directive = directive.replace("return h();", "return h() + fkeep();");
    let directive = directive.replace("return other::h();", "return other::fkeep();");
    let policy = format!("{POLICY}stay legacy::sys::fs::fkeep()\n");
    run_case(tag, &[(fs, fs_keep), (FUNCTION_SCOPE, directive.as_str())], &policy, &[])
}

/// The directive nominates `sys`, which is split (`keep()` stays), not
/// wholly moved: it is never respelled to the moved `sys` alone.
fn split_case(tag: &str, directive: &str) -> (Value, String, case_scratch::Scratch) {
    let directive = directive.replace("sys::fs;", "sys;").replace("h()", "g()");
    run_case(tag, &[(FUNCTION_SCOPE, directive.as_str())], POLICY, &[])
}

/// In a function body no pair can be written: the directive keeps no
/// required edit, the session refuses, and the site pins.
fn assert_refused(summary: &Value, patch: &str, moved: &str) {
    assert!(pinned(summary).is_some(), "{summary:?}");
    assert!(!patch.contains(moved), "{patch}");
}

/// At namespace scope the plan writes the directive's pair (WP-361), which
/// keeps the retained nominee and adds the moved one: the moved-nominee
/// respelling is not used, and the image compiles and verifies.
fn assert_paired(tag: &str, case: (Value, String, case_scratch::Scratch), retained: &str) {
    let (summary, patch, root) = case;
    let moved = retained.replace("::legacy::", "::acme::");
    let pair = format!("using namespace {retained}; using namespace {moved};");
    assert!(patch.lines().any(|l| l.starts_with('+') && l.contains(&pair)), "{patch}");
    let alone = format!("using namespace {moved};");
    let respelled = patch.lines().filter(|l| l.starts_with('+') && l.contains(&alone));
    assert!(respelled.clone().all(|l| l.contains(&pair)), "{patch}");
    assert_verified(&summary);
    compiles(tag, &root, &patch);
}

#[test]
fn wp263_nominee_with_a_staying_member_refuses() {
    let (summary, patch, _) = stayer_case("wp263-staying-member", FUNCTION_SCOPE);
    assert_refused(&summary, &patch, "::acme::sys::fs");
}

#[test]
fn wp263_nominee_with_a_staying_member_is_paired_at_file_scope() {
    let tag = "wp263-staying-member-file";
    assert_paired(tag, stayer_case(tag, FILE_SCOPE), "::legacy::sys::fs");
}

#[test]
fn wp263_nominee_with_a_staying_member_is_paired_in_a_namespace_body() {
    let tag = "wp263-staying-member-namespace";
    assert_paired(tag, stayer_case(tag, NAMESPACE_QUALIFIED), "::legacy::sys::fs");
}

#[test]
fn wp263_split_nominee_refuses() {
    let (summary, patch, _) = split_case("wp263-split-nominee", FUNCTION_SCOPE);
    assert_refused(&summary, &patch, "using namespace ::acme::sys;");
}

#[test]
fn wp263_split_nominee_is_paired_at_file_scope() {
    let tag = "wp263-split-nominee-file";
    assert_paired(tag, split_case(tag, FILE_SCOPE), "::legacy::sys");
}

#[test]
fn wp263_split_nominee_is_paired_in_a_namespace_body() {
    let tag = "wp263-split-nominee-namespace";
    assert_paired(tag, split_case(tag, NAMESPACE_QUALIFIED), "::legacy::sys");
}

/// A read-only header's directive finds nothing through `fs`, so `fs`
/// still moves whole and Kiln answers `Empty`. The header cannot be
/// written, so no claim delivers the required edit: the session refuses,
/// the site pins, and the image compiles without touching the header.
#[test]
fn wp263_directive_in_a_read_only_header_refuses() {
    let use_ro = "#include \"dep/ro2.h\"\nint use() { return sys::fs::h() + ro_use(); }";
    let header = "#pragma once\ninline int ro_use() { using namespace sys::fs; return 0; }\n";
    let (summary, patch, root) =
        run_case("wp263-read-only", &[(FUNCTION_SCOPE, use_ro)], POLICY, &[("dep/ro2.h", header)]);
    assert!(pinned(&summary).is_some(), "{summary:?}");
    assert!(!patch.lines().any(|l| l.starts_with("+++") && l.contains("ro2.h")), "{patch}");
    compiles("wp263-read-only", &root, &patch);
}

/// A directive written by a macro, whole or in part, is refused by the
/// directive classification (`macro_body`) before any projected session
/// forms, so it is never respelled (`spec/migrate.md` §11.5).
///
/// Known defect, not WP-263's: the refusal pins nothing, so the run stops
/// `pin_none` (round 1 `pin_none_by_reason` `macro_body` = 1). The same
/// happens on main without WP-263, and a follow-up tracks it. This test
/// records that stop; it does not bless "nothing pins" as intended
/// behaviour.
#[test]
fn wp263_directive_written_by_a_macro_is_refused_first() {
    for (tag, directive) in [
        (
            "wp263-macro-whole",
            "#define USE_FS using namespace sys::fs;\nint use() { USE_FS return h(); }",
        ),
        ("wp263-macro-name", "#define FS fs\nint use() { using namespace sys::FS; return h(); }"),
    ] {
        let (summary, patch, _) = run_case(tag, &[(FUNCTION_SCOPE, directive)], POLICY, &[]);
        assert_eq!(get_str(&summary, "plan_state"), Some("refused"), "{summary:?}");
        let units = get_field(&summary, "units").and_then(Value::as_array).unwrap();
        let reasons: Vec<_> = units
            .iter()
            .filter_map(|unit| get_field(unit, "final_refusal_reasons").and_then(Value::as_array))
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        assert!(reasons.contains(&"macro_body"), "{tag}: {summary:?}");
        let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else {
            panic!("{tag}: {summary:?}")
        };
        let macro_body = get_field(&rounds[0], "pin_none_by_reason")
            .and_then(|reasons| get_u64(reasons, "macro_body"));
        assert_eq!(macro_body, Some(1), "{tag}: {summary:?}");
        // The known pre-existing defect (see above), recorded, not intended.
        assert_eq!(get_str(&summary, "stop_reason"), Some("pin_none"), "{tag}: {summary:?}");
        assert!(!patch.contains("::acme::sys::fs"), "{patch}");
    }
}
