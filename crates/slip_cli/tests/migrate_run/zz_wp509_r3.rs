//! Review probe, round 3: a stringization of a second argument BEFORE the
//! failing condition must not make that argument a hit (operand containment,
//! lower bound).
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const F: &str = "namespace legacy { constexpr int f(int x) { return x+1; } }\n";
const G: &str = "namespace legacy { constexpr int g(int x) { return x+2; } }\n";
const MAIN: &str = "int main() { return legacy::f(1); }\nnamespace legacy { int spare; }\n";

#[test]
fn zz_wp509r3_stringization_before_the_failed_condition_gets_no_hit() {
    let source = format!(
        r#"{F}{G}#define CHECK(x,y) constexpr const char* label = #y; static_assert(((void)(x),(void)(y), sizeof(#x) == 13), "")
CHECK(legacy::f(1),legacy::g(1));
{MAIN}"#
    );
    let root = test_root("zz-wp509r3-before");
    let summary = run_with_options(&root, "6", &source, "", &[], &["--site-ladders"]);
    let map = report(&summary);
    let first = &rows(map, "blame")[0];
    let errors = rows(first, "refutations");
    let f = Some(source.find("legacy::f(1),").unwrap() as u64);
    let targets: Vec<_> = errors.iter().map(|e| get_u64(e.get("target").unwrap(), "lo")).collect();
    assert_eq!(targets, vec![f], "{errors:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+CHECK(legacy::f(1),acme::g(1));"), "{patch}");
}
