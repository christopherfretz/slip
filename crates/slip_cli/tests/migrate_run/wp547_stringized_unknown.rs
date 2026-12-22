//! WP-547: a stringized argument whose literal Kiln's location-only query
//! answers `Unknown` (neither `Decays` nor `LengthObserved`) still ends
//! not accepted after the Kiln pin move that added `StringizedKind::Deferred`.
//! WP-566: the receivers whose decay Kiln proves since its WP-5520.
use super::*;

const LOOKUP: &str = "namespace legacy::detail { inline int fixed() { return 0; } }
using namespace legacy;
using namespace detail;
";

const MOVE: &str = "#include \"dep/lookup.h\"
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy::detail {
struct S {};
int f(S) { return 1; }
}
int CAT(marker_,__LINE__);
";

fn assert_unknown_receiver_not_accepted(tag: &str, prelude: &str) {
    let unrelated = "namespace legacy { int unrelated() { return 0; } }\n";
    let source = format!(
        "{MOVE}{prelude}#define EXPECT(expr) EXPECT_IMPL(expr, #expr)\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 1 + marker_8; }}\n{unrelated}",
    );
    let (patch, report, summary) =
        wp343_run_edited(tag, &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"], false);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(
        !patch.lines().any(|line| line.starts_with('+') && line.contains("EXPECT(")),
        "{tag}: the stringized argument was edited: {patch}"
    );
    assert!(patch.contains("+namespace acme { int unrelated()"), "{patch}");
    wp343_verified(tag, &report, &patch);
}

/// A member call receives the literal: Kiln proves no decay (`Unknown`).
#[test]
fn wp547_stringized_member_call_receiver_is_not_accepted() {
    assert_unknown_receiver_not_accepted(
        "wp547-str-member",
        "struct Checker { int check(int value, const char *) const { return value; } };\n\
         #define EXPECT_IMPL(expr, diagnostic) Checker{}.check((expr), diagnostic)\n",
    );
}

/// A constexpr free function receives the literal: Kiln refuses the
/// parameter proof (`Unknown`).
#[test]
fn wp547_stringized_constexpr_receiver_is_not_accepted() {
    assert_unknown_receiver_not_accepted(
        "wp547-str-constexpr",
        "constexpr int check(int value, const char *) { return value; }\n\
         #define EXPECT_IMPL(expr, diagnostic) check((expr), diagnostic)\n",
    );
}

/// Runs `main` with an argument whose reference has to be respelled and
/// whose stringized copy `prelude`'s `EXPECT_IMPL` hands to a receiver.
fn assert_stringized_reference_respelled(tag: &str, prelude: &str, main: &str) {
    let source = format!("{MOVE}{prelude}#define EXPECT(expr) EXPECT_IMPL(expr, #expr)\n{main}");
    let (patch, report, summary) =
        wp343_run_summary(tag, &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(patch.contains("EXPECT(::acme::detail::f(::acme::detail::S{}))"), "{tag}: {patch}");
    wp343_verified(tag, &report, &patch);
}

const CHECK: &str = "int check(int value, const char *) { return value; }
#define EXPECT_IMPL(expr, diagnostic) check((expr), diagnostic)
";

const CALL: &str = "int main() { return EXPECT(detail::f(S{})) - 1 + marker_8; }\n";

/// WP-566: a call in the initializer of a block-scope variable or of a
/// condition's variable receives the literal. Kiln proves the decay since its
/// WP-5520; before, the reference stayed as written and pinned the opening.
#[test]
fn wp566_stringized_argument_of_a_local_initializer_is_respelled() {
    for (tag, main) in [
        (
            "wp566-str-init",
            "int main() { int got = EXPECT(detail::f(S{})); return got - 1 + marker_8; }\n",
        ),
        (
            "wp566-str-condition",
            "int main() { if (int got = EXPECT(detail::f(S{}))) return got - 1 + marker_8; \
             return 1; }\n",
        ),
    ] {
        assert_stringized_reference_respelled(tag, CHECK, main);
    }
}

/// WP-566: a class's only call operator receives the literal, plain or a
/// member template with a fixed `const char *` parameter (Kiln WP-5520).
#[test]
fn wp566_stringized_argument_of_a_sole_call_operator_is_respelled() {
    for (tag, head) in [
        ("wp566-str-call-op", "int operator()(int value, const char *)"),
        (
            "wp566-str-call-op-template",
            "template <class T> int operator()(const T &value, const char *)",
        ),
    ] {
        let prelude = format!(
            "struct Checker {{ {head} const {{ return value; }} }};\n\
             #define EXPECT_IMPL(expr, diagnostic) Checker{{}}((expr), diagnostic)\n"
        );
        assert_stringized_reference_respelled(tag, &prelude, CALL);
    }
}

/// WP-566: a second call operator takes the literal's old length, so a longer
/// spelling would select the other one. Kiln answers `Unknown`, as before.
#[test]
fn wp566_stringized_overloaded_call_operator_is_not_accepted() {
    assert_unknown_receiver_not_accepted(
        "wp566-str-call-op-overload",
        "struct Checker {\n\
         int operator()(int value, const char (&)[15]) const { return value; }\n\
         template <unsigned long N> int operator()(int, const char (&)[N]) const { return 99; }\n\
         };\n\
         #define EXPECT_IMPL(expr, diagnostic) Checker{}((expr), diagnostic)\n",
    );
}
