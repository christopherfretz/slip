//! Review probes (merge round): assertions the layer below (#332 at 410a79afa)
//! made and the merge into WP-471 removed, re-run at the merged head.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

fn check_opening_pins(class: &str, source: &str, summary: &Value) {
    let result = report(summary);
    let pins = rows(result, "pins");
    // Only these two openings have a held member and other movers
    // sharing its namespace-name write. The consequences are stayers,
    // while blame still counts just the direct site or unit.
    let tied = match class {
        "pasted" => 1,      // k holds kv
        "found_split" => 2, // k holds the moving overload and unrelated
        _ => 0,
    };
    let same_side = |pin: &Value| get_str(pin, "reason") == Some("same_side");
    let reset = rows(result, "shared_writes");
    assert_eq!(reset.len(), tied, "{class} {pins:?}");
    assert!(!pins.iter().any(same_side));
    if tied > 0 {
        assert_eq!(pins.len(), 1);
        assert!(reset.iter().all(|k| rows(summary.get("sides").unwrap(), "stayers").contains(k)));
        let sides = summary.get("sides").unwrap();
        assert!(rows(sides, "movers").is_empty());
        assert!(pins.iter().all(|pin| rows(sides, "stayers").contains(pin.get("key").unwrap())));
        let first = &rows(result, "blame")[0];
        for pin in pins {
            assert_eq!(pin.get("verify_round"), first.get("verify_round"));
            if class == "found_split" {
                assert_eq!(pin.get("unit"), Some(&Value::Bool(true)));
            } else {
                assert_eq!(get_str(pin, "reason"), Some("diagnostic"));
                assert_eq!(get_u64(pin, "rung"), Some(0));
                assert_eq!(get_u64(pin, "lo"), Some(source.find("legacy::k").unwrap() as u64));
                assert_eq!(get_u64(first, "sites_refuted"), Some(1));
                assert_eq!(get_u64(first, "units_refuted"), Some(0));
            }
        }
    }
}

// The layer below's pasted and found_split cases, with its check_opening_pins.
#[test]
fn zz_review_opening_pins_of_the_layer_below() {
    let cases = [
        ("pasted", "#define PV(e) ((e) + e##v)
namespace legacy { inline int k = 1; inline int kv = 2; }
int main() { return PV(legacy::k) - 3; }", ""),
        ("found_split", "namespace legacy {
inline int f(int) { return 1; }
inline int f(long) { return 2; }
template<class T> int k(T t) { return legacy::f(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::k(1) == 1 ? legacy::unrelated() : 1; }", "stay legacy::f(long)\n"),
    ];
    for (class, source, policy) in cases {
        let root = test_root(&format!("zz-review-{class}"));
        let summary =
            run_with_options(&root, "3", &format!("{source}\n"), policy, &[], &["--site-ladders"]);
        check_opening_pins(class, source, &summary);
    }
}

// The layer below's contested shared header, with its two removed assertions.
#[test]
fn zz_review_contested_shared_header_keeps_no_base_reader() {
    let root = test_root("zz-review-contested");
    let summary = run_with_options(
        &root,
        "3",
        "namespace legacy { inline int f(){return 1;} }\n#include \"shared.h\"\nint main(){return use();}\n",
        "",
        &[
            ("shared.h", "inline int use(){return legacy::f();}\n"),
            (
                "other.cpp",
                "namespace other { namespace legacy { inline int f(){return 2;} }\n#include \"shared.h\"\n}\n",
            ),
        ],
        &["--site-ladders"],
    );
    let result = report(&summary);
    let shared = rows(result, "sites")
        .iter()
        .find(|s| get_str(s, "path").unwrap().ends_with("shared.h"))
        .unwrap();
    assert!(rows(shared, "base_readers").is_empty(), "{shared:?}");
    let withdrawal = result.get("withdrawal").unwrap();
    let [event] = rows(withdrawal, "events") else { panic!("{withdrawal:?}") };
    assert!(event.get("base_only").is_none(), "{event:?}");
}
