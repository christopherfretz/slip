//! The same source occurrence belongs to the pattern and its specialization.
//! Exercise migration and a fresh verification of its actual published overlay.
use super::*;

const HEADER: &str = "namespace legacy {
struct S { const char *p; S(const char *q) : p(q) {} };
}
";
const DEFINITION: &str = r#"#include "a.h"
int rep(const char *, int x) { return x; }
#define ONE(x) rep(#x, x)
template <class HE> int hw(legacy::S s) { return s.p[0]; }
template <class T> struct P {
  int run() { return ONE(hw<T>(legacy::S("123"))); }
};
"#;
const USE: &str = "int use() { return P<int>().run(); }\n";

fn migrate(name: &str, source: &str, instantiated: bool, deferred: bool) {
    let (patch, report, summary) =
        wp343_run_summary(name, &[("a.h", HEADER), ("a.cpp", source)], &["a.cpp"]);
    wp343_verified(name, &report, &patch);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
    assert_eq!(get_u64(rounds_of(&summary).last().unwrap(), "movers"), Some(1));
    assert!(patch.contains("+namespace acme"), "{patch}");
    assert!(patch.lines().any(|l| l.starts_with('+') && l.contains("acme::S(\"123\")")), "{patch}");
    let strings = report.get("strings").unwrap();
    let listed = strings.get("listed").unwrap().as_array().unwrap();
    assert_eq!(listed.len(), if instantiated { 2 } else { 1 }, "{strings:?}");
    assert!(listed.iter().all(|item| get_u64(item, "count") == Some(1)));
    let names: Vec<_> = listed.iter().map(|item| get_str(item, "name").unwrap()).collect();
    assert!(names.contains(&"P::run()"), "{names:?}");
    assert_eq!(names.contains(&"P<int>::run()::<definition>"), instantiated, "{names:?}");
    if deferred {
        let rows = strings.get("deferred").unwrap().as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(get_u64(&rows[0], "index"), Some(0));
        assert_eq!(get_u64(&rows[0], "count"), Some(1));
        assert_eq!(get_u64(&rows[0], "unwitnessed"), Some(u64::from(!instantiated)));
    } else {
        assert!(strings.get("deferred").is_none());
    }
}

#[test]
fn wp526_typed_call_moves_and_lists_pattern_and_instantiation() {
    migrate("wp526-typed", &format!("{DEFINITION}{USE}"), true, true);
}

#[test]
fn wp526_nondependent_call_still_uses_same_stream_decay_twice() {
    let source = DEFINITION.replace("hw<T>", "hw<int>");
    migrate("wp526-known", &format!("{source}{USE}"), true, false);
}

#[test]
fn wp526_never_instantiated_is_counted_separately() {
    migrate("wp526-only", DEFINITION, false, true);
}
