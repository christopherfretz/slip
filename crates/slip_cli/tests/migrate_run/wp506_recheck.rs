//! A withdrawal turns a whole-namespace rename into a selective move.
//! The destination's inline namespace then competes for A and B in Kiln's
//! identity check, independently of the dependent call that forced the check.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;
use std::collections::BTreeSet;

// The last choice adds a forwarder that changes overload resolution. The
// failed reader loses its private writes, including a declaration also
// seen in good.cpp. That change forces a fresh definition set for pick.
const BAD: &str = "namespace acme { inline int f(int) {return 9;} }
namespace legacy { inline int f(long x) {return x;} }
namespace legacy { template<class T> inline int call(T x) { return f(x); } }
int bad() { return legacy::call(3); }
";
const GOOD: &str = "namespace legacy {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
template<class T> int use(T t) { return legacy::pick(t); }
";

fn migrate(tag: &str, incoming: &str, tied: bool) -> Value {
    let root = test_root(tag);
    let (header, bad, good) = if tied {
        (
            "namespace legacy { template<class T> struct A {}; }\n",
            "#include \"shared.h\"\nnamespace legacy { template<> struct A<int> {}; }\n",
            "#include \"shared.h\"\n",
        )
    } else {
        ("", "namespace legacy { int both(); }\n", "namespace legacy { int both(){return 0;} }\n")
    };
    let reader = format!(
        "namespace acme {{ inline namespace V {{ struct A {{}}; struct B {{}}; }} }}\n\
         {good}namespace legacy {{ {incoming} }}\n{GOOD}"
    );
    let summary = run_with_options(
        &root,
        "1",
        &format!("{BAD}{bad}"),
        "stay legacy::call\n",
        &[("shared.h", header), ("good.cpp", &reader)],
        &["--site-ladders"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let ladder = report(&summary);
    let withdrawal = ladder.get("withdrawal").unwrap();
    let [event] = rows(withdrawal, "events") else { panic!("{withdrawal:?}") };
    let [check] = rows(withdrawal, "recheck_rounds") else { panic!("{withdrawal:?}") };
    let [pin] = rows(ladder, "pins") else { panic!("{:?}", rows(ladder, "pins")) };
    assert_eq!(get_str(pin, "reason"), Some("definition_recheck"));
    assert_eq!(pin.get("verify_round"), event.get("verify_round"));
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("verify_round"), Some(check));
    assert!(rows(gate, "rejected").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(
        patch.lines().filter(|s| s.starts_with("+namespace")).collect::<Vec<_>>(),
        ["+namespace acme {"]
    );
    assert!(patch.contains("+template<class T> int use(T t) { return acme::pick(t); }"), "{patch}");
    wp343_compile_image(
        tag,
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "good.cpp"],
        &patch,
    );
    summary
}

// Join each reported key to its single census row. A set of unique rows
// alone would hide a second attribution in the ladder's raw lists.
fn check_stays(summary: &Value, pinned: &str, withdrawn: &[&str], reset: &[&str]) {
    let ladder = report(summary);
    let census = summary.get("stayer_census").unwrap();
    let entries = rows(census, "rows");
    let round = &rows(summary, "rounds")[0];
    let count = 2 + withdrawn.len() + reset.len();
    assert_eq!(get_u64(census, "unexplained"), Some(0));
    assert_eq!(get_u64(census, "movers"), Some(2));
    assert_eq!(get_u64(census, "stayers"), Some(count as u64));
    assert_eq!(get_u64(round, "stay_set_size"), Some(count as u64));
    assert_eq!(get_u64(round, "pins_added"), Some(1));
    assert_eq!(get_u64(round, "s8_units"), Some(withdrawn.len() as u64));
    assert_eq!(entries.len(), count);
    let mut seen = BTreeSet::new();
    let mut key = |name: &str, rule: &str| {
        let row = entries.iter().find(|e| get_str(e, "name") == Some(name)).unwrap();
        assert_eq!(get_str(row, "rule"), Some(rule), "{row:?}");
        let id = row.get("key").unwrap();
        assert!(seen.insert(id.as_str().unwrap()), "{row:?}");
        id
    };
    key("legacy::call", "S3:policy");
    assert_eq!(rows(ladder, "pins")[0].get("key"), Some(key(pinned, "S6:pin")));
    for (names, actual, rule) in [
        (withdrawn, rows(ladder.get("withdrawal").unwrap(), "entities"), "S8:verify_rejected"),
        (reset, rows(ladder, "shared_writes"), "-:shared_write"),
    ] {
        assert_eq!(actual.len(), names.len());
        for name in names {
            assert!(actual.contains(key(name, rule)), "{name} {actual:?}");
        }
    }
    let sides = rows(summary.get("sides").unwrap(), "stayers");
    assert_eq!(sides.len(), count);
    assert_eq!(seen, sides.iter().map(|k| k.as_str().unwrap()).collect());
}

const WITHDRAWN: &[&str] = &["legacy::both()", "legacy::f(long)"];

#[test]
fn wp506_reprojects_after_a_named_definition_collision() {
    let summary = migrate("wp506-collision", "int A() { return 1; }", false);
    check_stays(&summary, "legacy::A()", WITHDRAWN, &[]);
}

#[test]
fn wp506_incoming_template_pins_its_own_unit() {
    let summary = migrate("wp506-template", "template<class T> struct A {};", false);
    check_stays(&summary, "legacy::A", WITHDRAWN, &[]);
}

#[test]
fn wp506_shared_opening_reset_is_not_a_second_pin() {
    // B would itself collide on the retry if it were still live.
    let summary =
        migrate("wp506-reset", "template<class T> struct A {}; int B() { return 1; }", false);
    check_stays(&summary, "legacy::A", WITHDRAWN, &["legacy::B()"]);
}

#[test]
fn wp506_withdrawn_specialization_holds_its_primary_once() {
    // Only the specialization is private. Its tie withdraws A in the
    // vouched header before the recheck, leaving just B to collide.
    let summary = migrate("wp506-withdraw", "int B() { return 1; }", true);
    check_stays(&summary, "legacy::B()", &["legacy::A", "legacy::A<int>", "legacy::f(long)"], &[]);
}
