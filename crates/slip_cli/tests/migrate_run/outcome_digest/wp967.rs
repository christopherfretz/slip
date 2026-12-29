//! Why the front end has no digest map for a move into a populated destination.
use super::*;

/// The reader has no digest, for `reason`, and nothing is published without a compiler.
fn unknown(tag: &str, main: &str, reason: &str) {
    let ended = without_a_compiler(tag, &program(tag, main), &FIRST);
    assert_eq!((ended.code, ended.ran.patch.as_str()), (1, ""), "{}", ended.out);
    assert_eq!(get_str(&ended.ran.summary, "stop_reason"), Some("conflicts"));
    assert_eq!(ended.count("decided_by_digest"), Some(0), "{}", ended.out);
    let refused = format!("source: the front end refuses the move of the plan: {reason}");
    assert_eq!(ended.reasons(), [refused]);
}

#[test]
fn wp967_a_declaration_of_the_destination_and_its_definition_have_no_digest() {
    unknown(
        "clash-declared",
        "namespace acme { int g(); }
namespace legacy { int g() { return 3; } }
int main() { return legacy::g() - 3; }\n",
        "DestinationCollision Clash: `legacy::g()` and `acme::g()`",
    );
}

#[test]
fn wp967_an_inline_namespace_of_the_destination_alone_has_no_digest() {
    unknown(
        "inline-mismatch",
        "namespace acme { inline namespace v1 { inline int a() { return 2; } } }
namespace legacy { namespace v1 { inline int b() { return 3; } } }
int main() { return acme::a() + legacy::v1::b() - 5; }\n",
        "DestinationInlineMismatch",
    );
}

#[test]
fn wp967_a_name_that_the_destination_reaches_elsewhere_has_no_digest() {
    unknown(
        "ambiguous-directive",
        "namespace third { inline int g() { return 2; } }
namespace acme { using namespace third; }
namespace legacy { inline int g() { return 3; } }
int main() { return legacy::g() - 3; }\n",
        "DestinationAmbiguous: `legacy::g()` and `third::g()`",
    );
}
