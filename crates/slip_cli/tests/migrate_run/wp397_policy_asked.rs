//! The run summary's policy asked against achieved (WP-397, `spec/harness.md`
//! §6.6, design breadth-plan §4.3 (c)): per `stay` or `moves` entry, the units
//! bound, how many ended on the side asked, and the first rule and arm that
//! held each of the others, the stay explanation's own; and the run's sides.
use super::*;

/// One run over a header that gives each entry its fate:
/// - `stay legacy::s()` and `moves legacy::only()` are honoured (`only` is
///   declared only, so S2 would keep it, and `moves` overrides S2);
/// - `moves legacy::t<char>(char)` is held by S7: the odr-used, declared-only
///   `t<int>` stays under S2, and the primary and other specialization stay with it;
/// - `moves legacy::formatv()` is held by a pin: one macro invocation delivers
///   the whole namespace, so round 1 pins it (S6) and round 2 keeps it. The
///   macro is also expanded inside `other`, where its `legacy` opens
///   `other::legacy`: no rename of the `#define` is certified (WP-258), so the
///   opening stays refused (`macro_body`).
const HEADER: &str = "#pragma once\nnamespace legacy {\n\
     int only();\n\
     template <class T> int t(T);\n\
     template <> inline int t<char>(char) { return 1; }\n\
     inline int s() { return 0; }\n\
     inline int m() { return 2; }\n}\n";
pub(super) const PINNED_MACRO: &str = "#pragma once\n\
     #define LEGACY_DEFINITION namespace legacy { inline int formatv() { return 0; } }\n\
     LEGACY_DEFINITION\n\
     namespace other { LEGACY_DEFINITION }\n";
const MAIN: &str = "#include \"h.h\"\n#include \"other.h\"\n\
     int u() { return legacy::only() + legacy::t('c') + legacy::t(1) + legacy::s() + legacy::m() + legacy::formatv(); }\n";
const POLICY: &str = "stay legacy::s()\nmoves legacy::only()\nmoves legacy::t<char>(char)\n\
     moves legacy::formatv()\n";

fn policy_run(tag: &str) -> (case_scratch::Scratch, Value) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("h.h"), HEADER).unwrap();
    fs::write(src.join("other.h"), PINNED_MACRO).unwrap();
    fs::write(src.join("a.cpp"), MAIN).unwrap();
    let summary = run_migrate(&root, &src, &["a.cpp"], Some(POLICY), None);
    (root, summary)
}

/// `rule TAB arm TAB name TAB key` of each line of the last round's stay
/// explanation, by key.
fn stay_lines(root: &Path, summary: &Value) -> std::collections::BTreeMap<String, [String; 3]> {
    let round = get_u64(summary, "rounds_run").unwrap();
    let text = fs::read_to_string(root.join(format!("store/stay-explain.{round}"))).unwrap();
    text.lines()
        .filter(|l| !l.starts_with("incomplete_use\t"))
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c[3].to_owned(), [c[0].to_owned(), c[1].to_owned(), c[2].to_owned()])
        })
        .collect()
}

/// `entry`, `asked`, `units`, `achieved` and each held unit's `rule`, `arm`, `name`.
type Entry = (String, String, u64, u64, Vec<(String, String, String)>);

fn entries(summary: &Value) -> &[Value] {
    match get_field(summary, "policy") {
        Some(Value::Array(e)) => e,
        other => panic!("policy: {other:?}"),
    }
}

fn ids(v: &Value, key: &str) -> Vec<String> {
    match get_field(v, key) {
        Some(Value::Array(xs)) => xs.iter().map(|x| x.as_str().unwrap().to_owned()).collect(),
        other => panic!("{key}: {other:?}"),
    }
}

/// WP-397 fixtures: an entry honoured, one overridden by S7 and one by a pin,
/// each with the rule and arm that held it; the entries in policy order.
#[test]
fn wp397_summary_reports_each_policy_entry_asked_against_achieved() {
    let (_root, summary) = policy_run("wp397-policy");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(2), "the pin takes a second round");
    let got: Vec<Entry> = entries(&summary)
        .iter()
        .map(|e| {
            let Some(Value::Array(held)) = get_field(e, "held") else { panic!("{e:?}") };
            let held = held
                .iter()
                .map(|h| {
                    let s = |k| get_str(h, k).unwrap().to_owned();
                    (s("rule"), s("arm"), s("name"))
                })
                .collect();
            (
                get_str(e, "entry").unwrap().to_owned(),
                get_str(e, "asked").unwrap().to_owned(),
                get_u64(e, "units").unwrap(),
                get_u64(e, "achieved").unwrap(),
                held,
            )
        })
        .collect();
    let held = |r: &str, a: &str, n: &str| vec![(r.to_owned(), a.to_owned(), n.to_owned())];
    let want: Vec<Entry> = vec![
        ("stay legacy::s()".into(), "stay".into(), 1, 1, vec![]),
        (
            "moves legacy::formatv()".into(),
            "move".into(),
            1,
            0,
            held("S6", "pin", "legacy::formatv()"),
        ),
        ("moves legacy::only()".into(), "move".into(), 1, 1, vec![]),
        (
            "moves legacy::t<char>(char)".into(),
            "move".into(),
            1,
            0,
            held("S7", "primary_to_dependent", "legacy::t<char>(char)"),
        ),
    ];
    assert_eq!(got, want, "{summary:?}");
}

/// WP-397: the summary's counts agree with the stay explanation they are
/// taken from: a held unit is a line of `stay-explain.<last round>` with that
/// rule and arm, a unit that stayed as asked is a line, one that moved as asked
/// is no line and is a mover; the movers are the round's, and the stayers are
/// exactly the units of the stay explanation (the round's owned stayers among them).
#[test]
fn wp397_policy_report_and_sides_agree_with_the_stay_explanation() {
    let (root, summary) = policy_run("wp397-cross");
    let lines = stay_lines(&root, &summary);
    let sides = get_field(&summary, "sides").unwrap();
    let (movers, stayers) = (ids(sides, "movers"), ids(sides, "stayers"));
    let last = rounds_of(&summary).last().unwrap();
    assert_eq!(get_u64(last, "movers"), Some(movers.len() as u64));
    assert!(get_u64(last, "stayers").unwrap() <= stayers.len() as u64);
    assert!(
        stayers.iter().eq(lines.keys()),
        "the stayers are the stay explanation's units: {stayers:?} {lines:?}"
    );
    assert!(movers.iter().all(|k| !lines.contains_key(k)), "no mover has one");
    assert!(movers.windows(2).all(|w| w[0] < w[1]) && stayers.windows(2).all(|w| w[0] < w[1]));
    let mut checked = 0;
    for e in entries(&summary) {
        let stay = get_str(e, "asked") == Some("stay");
        let units = get_u64(e, "units").unwrap();
        let Some(Value::Array(held)) = get_field(e, "held") else { panic!("{e:?}") };
        assert_eq!(get_u64(e, "achieved").unwrap() + held.len() as u64, units, "{e:?}");
        for h in held {
            let unit = get_str(h, "unit").unwrap();
            let [rule, arm, name] = &lines[unit];
            assert_eq!(
                (
                    get_str(h, "rule").unwrap(),
                    get_str(h, "arm").unwrap(),
                    get_str(h, "name").unwrap()
                ),
                (rule.as_str(), arm.as_str(), name.as_str()),
                "{e:?}"
            );
            assert!(!stay, "a held unit of a stay entry: {e:?}");
            checked += 1;
        }
        let bound = ids(e, "bound");
        assert_eq!(bound.len() as u64, units, "{e:?}");
        let held: Vec<&str> = held.iter().map(|h| get_str(h, "unit").unwrap()).collect();
        for unit in bound.iter().filter(|u| !held.contains(&u.as_str())) {
            // Achieved: a stay entry's unit has a stay line; a moves entry's has none and
            // is a mover.
            assert_eq!(lines.contains_key(unit), stay, "{unit}: {e:?}");
            assert!(stay || movers.contains(unit), "{unit}: {e:?}");
        }
    }
    assert_eq!(checked, 2, "the S7 and the pin entries");
}
