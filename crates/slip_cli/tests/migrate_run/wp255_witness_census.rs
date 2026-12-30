//! WP-255 (`spec/migrate.md` kind 21, census), end to end: the run summary counts
//! the round-0 survey's owned directives under `--from` by Kiln's witness answer
//! (`udir_witness`, the `m4.survey.udir_witness.*` counters summed over observers):
//! `exact`, `unknown`, and the unknown ones by each reason of their gaps.
use super::*;

#[test]
fn wp255_summary_counts_directive_witnesses_by_reason() {
    // Exact: the one lookup through the directive finds `legacy::f`.
    let exact = "namespace legacy { constexpr int f() { return 7; } }
using namespace legacy;
static_assert(f() == 7);
";
    // Unknown: a defaulted comparison's member lookup can reach
    // `legacy::operator==` through `mid`'s directive (the one recorded) and records
    // no candidates.
    let unknown = "struct V { int x; };
namespace legacy { constexpr bool operator==(V, long) { return false; } }
namespace mid { using namespace legacy; }
namespace other { struct W {}; constexpr bool operator==(W, W) { return true; } }
using namespace mid;
struct P { other::W w; constexpr bool operator==(const P &) const = default; };
static_assert(P{} == P{});
";
    let root = test_root("wp255-witness-census");
    let files = [("exact.cpp", exact), ("unknown.cpp", unknown)];
    let (code, said) =
        wp343_migrate(&root, "c++20", &files, &["exact.cpp", "unknown.cpp"], None, &ONE_PASS);
    assert_eq!(code, 0, "{said}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let counts: Vec<(&str, Option<u64>)> = get_field(&summary, "udir_witness")
        .and_then(Value::as_object)
        .expect("a udir_witness object")
        .iter()
        .map(|(k, n)| (k.as_str(), n.as_u64()))
        .collect();
    assert_eq!(
        counts,
        [("exact", Some(1)), ("gap.unrecorded_candidates", Some(1)), ("unknown", Some(1))],
        "{summary:?}"
    );
}
