//! WP-269 (`spec/migrate.md` §2.2 U1, WP-255): a translation-unit directive
//! whose lookups Kiln lists exactly, all of them finding movers, is retargeted
//! when the new root is open before it in every command. A moving member nested
//! below the nominee and declared before the directive (in Kiln's
//! translation-unit order) is that evidence: its opening `namespace legacy {
//! namespace ms {` is written `namespace acme { namespace ms {`. A nested
//! opening that comes after the directive, or that only a conditional arm some
//! command does not take holds, is not, and the directive is refused as before.
use super::*;

/// The nested movers, declared before any directive that includes this header.
const NESTED: &str = "#pragma once\nnamespace legacy {\nnamespace ms {\n\
    struct Node {\n  int toString() const;\n};\n\
    struct Leaf : Node {\n  int value() const;\n};\n\
    } // namespace ms\n} // namespace legacy\n";

/// The directives, then the movers' definitions found through them.
const DEFS: &str = "#include \"own.h\"\n\nusing namespace legacy;\nusing namespace ms;\n\n\
    int Node::toString() const { return 1; }\n\
    int Leaf::value() const { return toString() + 1; }\n";

/// The `ms_demangle` shape: the nested movers' opening precedes the directive and
/// nothing of `legacy` is declared directly before it. Kiln's witnesses find
/// only movers, so `using namespace legacy;` names `acme`, everything moves,
/// Clang accepts the image and verify accepts it.
#[test]
fn wp269_nested_mover_opening_before_the_directive_retargets() {
    let tag = "wp269-nested-before";
    let (patch, report, summary) =
        wp343_run_summary(tag, &[("own.h", NESTED), ("a.cpp", DEFS)], &["a.cpp"]);
    assert!(patch.contains("\n-using namespace legacy;\n+using namespace acme;\n"), "{patch}");
    assert!(patch.contains("\n-namespace legacy {\n+namespace acme {\n"), "{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    wp343_verified(tag, &report, &patch);
}

/// NEGATIVE (a): one directive in a header, read by two commands. The first
/// declares the nested mover before it; the second only a nested member that
/// stays, whose opening the plan leaves in `legacy`. The second has no opening
/// of the new root before the directive, so no text of it is right in both.
#[test]
fn wp269_nested_stayer_opening_is_no_evidence() {
    let stayer = "#pragma once\nnamespace legacy {\nnamespace st {\nint stays();\n}\n}\n";
    let own = "#pragma once\nnamespace legacy {\nnamespace ms {\nstruct Node {\n  int toString() const;\n};\n\
        } // namespace ms\n} // namespace legacy\n";
    let a =
        "#include \"own.h\"\n#include \"dir.h\"\n\nint ms::Node::toString() const { return 1; }\n";
    let b = "#include \"dep/st.h\"\n#include \"dir.h\"\n#include \"own.h\"\n\n\
        int use() { return ms::Node().toString(); }\n";
    let files = [
        ("dep/st.h", stayer),
        ("own.h", own),
        ("dir.h", "#pragma once\nusing namespace legacy;\n"),
        ("a.cpp", a),
        ("b.cpp", b),
    ];
    assert_eq!(
        wp343_refused("wp269-nested-stayer", &files, &["a.cpp", "b.cpp"]),
        ["parse_expected_namespace_name dir.h:2"]
    );
}
