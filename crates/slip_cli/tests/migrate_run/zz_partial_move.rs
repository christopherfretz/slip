//! A directive whose step would name another namespace: the operator found
//! through it can stay, and the rest of the namespace still moves.
use super::wp438_judge::run_with_standard;
use super::*;

const PROGRAM: &str = "struct E { int v; };
namespace legacy {
constexpr bool operator==(E, E) { return true; }
constexpr int f() { return 7; }
}
namespace w {
namespace acme { constexpr bool operator==(E, E) { return false; } }
inline int g() { using namespace legacy; return E{} == E{} ? 7 : 50; }
}
int main() { return w::g(); }
";

/// Site ladders keep `operator==` and the directive, and move `f`. The image
/// returns 7. Passes on main f0f3e35521.
#[test]
fn zz_a_directive_that_cannot_follow_does_not_stop_the_other_moves() {
    let root = test_root("zz-partial-move");
    let summary = run_with_standard(&root, "40", PROGRAM, "", &[], &["--site-ladders"], "c++20");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
    let census = get_field(&summary, "stayer_census").unwrap();
    assert_eq!((get_u64(census, "movers"), get_u64(census, "stayers")), (Some(1), Some(1)));
}
