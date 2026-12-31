//! WP-269: namespace openings written by a macro (the
//! `DEMANGLE_NAMESPACE_BEGIN` shape, `#define NS_BEGIN namespace legacy {
//! namespace it {`). Where every expansion of the macro opens the moving
//! namespace, a macro-written nested opening before a translation-unit
//! directive is evidence like a written one: the run cuts after the expansion,
//! leaves the `#define` alone, and the image verifies. Where the macro also
//! opens something else (another nesting, a member that stays, or another
//! namespace under a conditional definition), the opening is refused and no
//! image is written.
use super::*;

const CONFIG: &str =
    "#pragma once\n#define NS_BEGIN namespace legacy { namespace it {\n#define NS_END } }\n";

/// The movers, opened only through the macro (no direct member of `legacy`).
const OWN: &str = "#pragma once\n#include \"config.h\"\nNS_BEGIN\n\
    struct Node {\n  int toString() const;\n};\n\
    struct Leaf : Node {\n  int value() const;\n};\nNS_END\n";

/// The directives, then the movers' definitions found through them.
const DEFS: &str = "#include \"own.h\"\n\nusing namespace legacy;\nusing namespace it;\n\n\
    int Node::toString() const { return 1; }\n\
    int Leaf::value() const { return toString() + 1; }\n";

/// One run ends with nothing left to move, no image is written, and so none is
/// verified.
fn moves_nothing(tag: &str, summary: &Value, patch: &str, report: &Value) {
    assert_eq!(get_str(summary, "stop_reason"), Some("base_verified"), "{tag}: {summary:?}");
    assert!(patch.trim().is_empty(), "{tag}: an image was written:\n{patch}");
    assert_eq!(report, &Value::Null, "{tag}: verify ran on no image");
}

/// The `DEMANGLE_NAMESPACE_BEGIN` shape: the only opening of `legacy` before the
/// directive is macro-written and nested. The directive names `acme`, the
/// `#define` is not edited, and verify accepts.
#[test]
fn wp269_macro_nested_opening_before_the_directive_retargets() {
    let tag = "wp269-macro-before";
    let (patch, report, summary) = wp343_run_summary(
        tag,
        &[("config.h", CONFIG), ("own.h", OWN), ("a.cpp", DEFS)],
        &["a.cpp"],
    );
    assert!(patch.contains("\n-using namespace legacy;\n+using namespace acme;\n"), "{patch}");
    assert!(!patch.contains("-#define"), "{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    wp343_verified(tag, &report, &patch);
}

/// The macro also expands inside another namespace in a second command
/// (`namespace outer { NS_BEGIN ... NS_END }` opens `outer::legacy::it`, which
/// does not move): the expansion is not cut and nothing is
/// written, so `outer::legacy::it` is never renamed.
#[test]
fn wp269_macro_also_opening_a_different_nesting_is_refused() {
    let tag = "wp269-macro-nesting";
    let b = "#include \"config.h\"\nnamespace outer {\nNS_BEGIN\nint local();\nNS_END\n}\n\
        int outer::legacy::it::local() { return 3; }\n\
        int use_outer() { return outer::legacy::it::local(); }\n";
    let (patch, report, summary) = wp343_run_edited(
        tag,
        &[("config.h", CONFIG), ("own.h", OWN), ("a.cpp", DEFS), ("b.cpp", b)],
        &["a.cpp", "b.cpp"],
        false,
    );
    moves_nothing(tag, &summary, &patch, &report);
}

/// A read-only header expands the macro for a member that stays, and is
/// included before the directive: the opening is not cut and no image is written.
#[test]
fn wp269_macro_expanded_for_a_staying_member_is_refused() {
    let tag = "wp269-macro-stayer";
    let dep = "#pragma once\n#include \"config.h\"\nNS_BEGIN\nint stays();\nNS_END\n";
    let a = "#include \"dep/st.h\"\n#include \"own.h\"\n\nusing namespace legacy;\nusing namespace it;\n\n\
        int Node::toString() const { return 1; }\n\
        int Leaf::value() const { return toString() + stays(); }\n";
    let (patch, report, summary) = wp343_run_edited(
        tag,
        &[("config.h", CONFIG), ("own.h", OWN), ("dep/st.h", dep), ("a.cpp", a)],
        &["a.cpp"],
        false,
    );
    moves_nothing(tag, &summary, &patch, &report);
}
