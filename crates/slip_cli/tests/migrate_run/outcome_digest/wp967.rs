//! Why the front end has no digest map for a move into a populated destination.
use super::super::emitted_images::gccs;
use super::*;

/// The reader has no digest, for `reason`, which names what is at `places`, and nothing is
/// published without a compiler.
fn unknown(tag: &str, main: &str, reason: &str, places: [&str; 2]) {
    let ended = without_a_compiler(tag, &program(tag, main), &FIRST);
    assert_eq!((ended.code, ended.ran.patch.as_str()), (1, ""), "{}", ended.out);
    assert_eq!(get_str(&ended.ran.summary, "stop_reason"), Some("conflicts"));
    assert_eq!(ended.count("decided_by_digest"), Some(0), "{}", ended.out);
    assert_eq!(ended.reasons(), [placed(&ended, reason, &places)]);
}

#[test]
fn wp967_a_declaration_of_the_destination_and_its_definition_have_no_digest() {
    unknown(
        "clash-declared",
        "namespace acme { int g(); }
namespace legacy { int g() { return 3; } }
int main() { return legacy::g() - 3; }\n",
        "DestinationCollision OneEntity(Function): `legacy::g()` and `acme::g()`",
        ["m.cpp:2", "m.cpp:1"],
    );
}

/// A reopening of an inline namespace need not say `inline`, so the front end accepts the
/// move and the digest is equal. Verify's records refuse the reader: `v1` is inline now. An
/// equal digest overrules them (WP-979).
#[test]
fn wp967_an_inline_namespace_of_the_destination_alone_is_equal() {
    let main = "namespace acme { inline namespace v1 { inline int a() { return 2; } } }
namespace legacy { namespace v1 { inline int b() { return 3; } } }
int main() { return acme::a() + legacy::v1::b() - 5; }\n";
    let case = program("inline-mismatch", main);
    let ended = without_a_compiler("inline-mismatch", &case, &FIRST);
    ended.published();
    for gcc in gccs("wp967_an_inline_namespace_of_the_destination_alone_is_equal") {
        moved(&ended.ran, &gcc, STANDARD, [0, 0]);
    }
    assert_eq!(ended.table("refused", "equal"), 1, "{}", ended.out);
    assert_eq!(ended.count("decided_by_digest_over_records"), Some(1), "{}", ended.out);
    assert!(ended.reasons().is_empty(), "{:?}", ended.reasons());
    // Without a digest nothing speaks against the records.
    let ended = without_a_compiler("inline-mismatch", &case, &["--outcome-digest", "off"]);
    assert_eq!(what(ended.refused()), ["proof", "Changed"], "{}", ended.out);
    assert_eq!(get_str(&ended.ran.summary, "stop_reason"), Some("conflicts"));
}

/// What a using-directive shows is no member of the destination. The call by the new name
/// finds the function that moved.
#[test]
fn wp967_a_name_that_the_destination_reaches_by_a_directive_is_equal() {
    let main = "namespace third { inline int g() { return 2; } }
namespace acme { using namespace third; }
namespace legacy { inline int g() { return 3; } }
int main() { return legacy::g() - 3; }\n";
    let case = program("ambiguous-directive", main);
    let ended = equal_without_a_compiler("ambiguous-directive", &case);
    assert_eq!(ended.table("accepted", "equal"), 1, "{}", ended.out);
    assert!(ended.reasons().is_empty(), "{:?}", ended.reasons());
}

/// The edited file would open `v1` of the inline namespace, not a new one.
#[test]
fn wp967_a_name_that_the_destination_reaches_elsewhere_has_no_digest() {
    unknown(
        "ambiguous-inline",
        "namespace acme { inline namespace x { namespace v1 { inline int a() { return 2; } } } }
namespace legacy { namespace v1 { inline int b() { return 3; } } }
int main() { return acme::v1::a() + legacy::v1::b() - 5; }\n",
        "DestinationAmbiguous: `legacy::v1` and `acme::v1`",
        ["m.cpp:2", "m.cpp:1"],
    );
}
