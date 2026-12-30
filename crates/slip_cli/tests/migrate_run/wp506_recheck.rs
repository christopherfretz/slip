//! A withdrawal turns a whole-namespace rename into a selective move, and Kiln's
//! merge check is asked about it, independently of the dependent call that forced
//! the check.
//!
//! In the first program of each test the destination's inline namespace has A and
//! B too. That is no collision for the merge check (WP-986): the names move, and
//! only a use of one that is ambiguous then would refuse the image. The four tests
//! ended with a pin before: old search only; not cured. In the second program the
//! check still refuses: a specialization would stand beside another template.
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

/// The files of a program: `m.cpp`, `shared.h` and `good.cpp`. `there` is what the
/// destination has and `incoming` what competes with it.
pub(super) fn files(there: &str, incoming: &str, tied: bool) -> Vec<(&'static str, String)> {
    let (header, bad, good) = if tied {
        (
            "namespace legacy { template<class T> struct A {}; }\n",
            "#include \"shared.h\"\nnamespace legacy { template<> struct A<int> {}; }\n",
            "#include \"shared.h\"\n",
        )
    } else {
        ("", "namespace legacy { int both(); }\n", "namespace legacy { int both(){return 0;} }\n")
    };
    let reader =
        format!("namespace acme {{ {there} }}\n{good}namespace legacy {{ {incoming} }}\n{GOOD}");
    vec![("m.cpp", format!("{BAD}{bad}")), ("shared.h", header.to_owned()), ("good.cpp", reader)]
}

/// `acme` has both names in an inline namespace.
pub(super) const INLINE: &str = "inline namespace V { struct A {}; struct B {}; }";
/// The specialization of `SPECIALIZED` would come to stand beside this template.
const OVERLOAD: &str = "template<class T> int A(T *) { return 1; }";
const SPECIALIZED: &str =
    "template<class T> int A(T) { return 2; } template<> inline int A(char) { return 3; }";

/// The program ends after one withdrawal and one recheck. `moved` is in the patch, as a
/// line of `acme`, beside the two `pick`.
fn migrate(tag: &str, files: &[(&'static str, String)], moved: Option<&str>) -> Value {
    let root = test_root(tag);
    let more: Vec<_> = files[1..].iter().map(|(path, text)| (*path, text.as_str())).collect();
    let policy = "stay legacy::call\n";
    let summary = run_with_options(&root, "1", &files[0].1, policy, &more, &["--site-ladders"]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let ladder = report(&summary);
    let withdrawal = ladder.get("withdrawal").unwrap();
    let [event] = rows(withdrawal, "events") else { panic!("{withdrawal:?}") };
    let [check] = rows(withdrawal, "recheck_rounds") else { panic!("{withdrawal:?}") };
    for pin in rows(ladder, "pins") {
        assert_eq!(pin.get("verify_round"), event.get("verify_round"));
    }
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("verify_round"), Some(check));
    assert!(rows(gate, "rejected").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let moved = moved.map(|text| format!("+namespace acme {{ {text} }}"));
    assert_eq!(
        patch.lines().filter(|s| s.starts_with("+namespace")).collect::<Vec<_>>(),
        moved.as_deref().into_iter().chain(["+namespace acme {"]).collect::<Vec<_>>()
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
fn check_stays(
    summary: &Value,
    movers: u64,
    pinned: &[(&str, &str)],
    withdrawn: &[&str],
    reset: &[&str],
) {
    let ladder = report(summary);
    let census = summary.get("stayer_census").unwrap();
    let entries = rows(census, "rows");
    let round = &rows(summary, "rounds")[0];
    let count = 1 + pinned.len() + withdrawn.len() + reset.len();
    assert_eq!(get_u64(census, "unexplained"), Some(0));
    assert_eq!(get_u64(census, "movers"), Some(movers));
    assert_eq!(get_u64(census, "stayers"), Some(count as u64));
    assert_eq!(get_u64(round, "stay_set_size"), Some(count as u64));
    assert_eq!(get_u64(round, "pins_added"), Some(pinned.len() as u64));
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
    let pins = rows(ladder, "pins");
    assert_eq!(pins.len(), pinned.len(), "{pins:?}");
    for (pin, (name, reason)) in pins.iter().zip(pinned) {
        assert_eq!(pin.get("key"), Some(key(name, "S6:pin")));
        assert_eq!(get_str(pin, "reason"), Some(*reason), "{name}");
    }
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
/// Kiln names the specialization, and its primary template stays on the same side.
const PINNED: &[(&str, &str)] =
    &[("legacy::A<char>(char)", "definition_recheck"), ("legacy::A", "same_side")];

#[test]
fn wp506_reprojects_after_a_named_definition_collision() {
    let moves = "int A() { return 1; }";
    let summary = migrate("wp506-collision", &files(INLINE, moves, false), Some(moves));
    check_stays(&summary, 3, &[], WITHDRAWN, &[]);

    let summary = migrate("wp506-named", &files(OVERLOAD, SPECIALIZED, false), None);
    check_stays(&summary, 2, PINNED, WITHDRAWN, &[]);
}

#[test]
fn wp506_incoming_template_pins_its_own_unit() {
    let moves = "template<class T> struct A {};";
    let summary = migrate("wp506-template", &files(INLINE, moves, false), Some(moves));
    check_stays(&summary, 3, &[], WITHDRAWN, &[]);

    // The pins are of the template and its specialization, and of nothing else.
    let own = format!("{SPECIALIZED} template<class T> struct Own {{}};");
    let summary = migrate("wp506-own-unit", &files(OVERLOAD, &own, false), None);
    check_stays(&summary, 2, PINNED, WITHDRAWN, &["legacy::Own"]);
}

#[test]
fn wp506_shared_opening_reset_is_not_a_second_pin() {
    let moves = "template<class T> struct A {}; int B() { return 1; }";
    let summary = migrate("wp506-reset", &files(INLINE, moves, false), Some(moves));
    check_stays(&summary, 4, &[], WITHDRAWN, &[]);

    // B is in the opening that the pin of A keeps, and has no pin of its own.
    let shared = format!("{SPECIALIZED} int B() {{ return 1; }}");
    let summary = migrate("wp506-reset-pinned", &files(OVERLOAD, &shared, false), None);
    check_stays(&summary, 2, PINNED, WITHDRAWN, &["legacy::B()"]);
}

#[test]
fn wp506_withdrawn_specialization_holds_its_primary_once() {
    // Only the specialization is private. Its tie withdraws A in the
    // vouched header before the recheck, leaving just B, which moves.
    let moves = "int B() { return 1; }";
    let summary = migrate("wp506-withdraw", &files(INLINE, moves, true), Some(moves));
    check_stays(&summary, 3, &[], &["legacy::A", "legacy::A<int>", "legacy::f(long)"], &[]);
}
