//! WP-547: a stringized argument whose literal Kiln's location-only query
//! answers `Unknown` (neither `Decays` nor `LengthObserved`) still ends
//! not accepted after the Kiln pin move that added `StringizedKind::Deferred`.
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
    let files = [("m.cpp", source.as_str()), ("dep/lookup.h", LOOKUP)];
    let (patch, report, summary) =
        wp343_run_image(tag, &files, &["m.cpp"], false, None, &[ORDINARY], &|_, _| ());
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
