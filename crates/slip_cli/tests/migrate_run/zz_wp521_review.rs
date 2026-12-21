//! Review probes for WP-521: trigger readers and trigger order.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const HEADER: &str = "namespace acme { int resident; }
namespace legacy { struct A { int i; }; }
namespace legacy { struct B { int i; }; }
namespace legacy { struct C { int i; }; }
namespace legacy { inline int spare(){return 4;} }
";
const MAIN: &str =
    "#include \"def.h\"\nusing namespace legacy;\n#include \"data.h\"\nusing namespace acme;\n";
const STAY: &str = "stay legacy::spare\n";
// This reader already sees the new namespace: it rejects nothing.
const OTHER: &str = "#define SECOND\n#include \"def.h\"\nusing namespace legacy; using namespace acme;\n#include \"data.h\"\nusing namespace acme;\n";

fn run(root: &Path, data: &str, other: Option<&str>) -> Value {
    let mut files = vec![("def.h", HEADER), ("data.h", data)];
    if let Some(source) = other {
        files.push(("third.cpp", source));
    }
    let header_path = root.join("src/data.h");
    let rounds = root.join("rounds");
    let opts = vec![
        "--site-ladders",
        "--rounds-dir",
        rounds.to_str().unwrap(),
        "--rebuilt",
        header_path.to_str().unwrap(),
    ];
    let result = run_with_options(root, "8", MAIN, STAY, &files, &opts);
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"), "{result:?}");
    result
}

fn counts(pass: &Value) -> (Option<u64>, Option<u64>, Option<u64>) {
    (
        get_u64(pass, "aliases_diagnosed"),
        get_u64(pass, "aliases_widened"),
        get_u64(pass, "aliases_no_anchor"),
    )
}

// The trigger site A is read by BOTH readers, but only m.cpp rejects it.
// third.cpp must not become a trigger: it rejected nothing, so nothing is
// requested for its own C, and B's trigger names m.cpp alone.
#[test]
fn zz_wp521_shared_trigger_site_does_not_widen_for_a_non_rejecting_reader() {
    let root = test_root("zz-wp521-shared");
    let data = "#ifdef SECOND\nint w = C{0}.i;\n#endif\nint v = A{sizeof(B)}.i;\n";
    let result = run(&root, data, Some(OTHER));
    let ladder = report(&result);
    let first = &rows(ladder, "blame")[0];
    assert_eq!(counts(first), (Some(1), Some(1), Some(0)), "{ladder:?}");
    let requests = rows(ladder, "repairs");
    let widened: Vec<_> = requests.iter().filter(|r| r.get("widened_from").is_some()).collect();
    let [b] = widened.as_slice() else { panic!("{requests:?}") };
    assert_eq!(get_u64(b, "lo"), Some(data.rfind('B').unwrap() as u64));
    let m = unit(&result, "/m.cpp").get("observer");
    let triggers = rows(b, "widened_from");
    assert_eq!(triggers.len(), 1, "{triggers:?}");
    assert_eq!(triggers[0].get("reader"), m);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("using ::acme::C;"), "{patch}");
}

// Two direct requests from one reader in one file: the widened site's
// trigger is the first in physical site order (spec/landed/migrate/WP-521.md).
#[test]
fn zz_wp521_widened_trigger_is_the_first_direct_request_in_site_order() {
    let root = test_root("zz-wp521-order");
    let data = "int v = A{sizeof(B)}.i;\nint w = C{0}.i;\n";
    let result = run(&root, data, None);
    let ladder = report(&result);
    let first = &rows(ladder, "blame")[0];
    assert_eq!(counts(first), (Some(2), Some(1), Some(0)), "{ladder:?}");
    let requests = rows(ladder, "repairs");
    let widened: Vec<_> = requests.iter().filter(|r| r.get("widened_from").is_some()).collect();
    let [b] = widened.as_slice() else { panic!("{requests:?}") };
    assert_eq!(get_u64(b, "lo"), Some(data.find('B').unwrap() as u64));
    let [trigger] = rows(b, "widened_from") else { panic!("{b:?}") };
    let origin = trigger.get("origin").unwrap();
    assert_eq!(get_u64(origin, "lo"), Some(data.find('A').unwrap() as u64), "{origin:?}");
}
