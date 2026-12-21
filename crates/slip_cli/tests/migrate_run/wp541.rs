//! Moving a type away from a free operator breaks lookup for every
//! consumer. An operator defined as a hidden friend travels with the type.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;
use std::collections::BTreeSet;

fn central_type(friend: bool) -> Value {
    let root = test_root("wp541-central");
    let op = "bool operator==(T,T){return true;}";
    let body = if friend { format!("friend {op}") } else { String::new() };
    let free = if friend { String::new() } else { format!("namespace legacy {{ inline {op} }}\n") };
    let header = format!("namespace legacy {{ struct T {{ {body} }}; }}\n");
    let check =
        format!("#include \"central.h\"\n{free}inline bool same(legacy::T a) {{return a==a;}}\n");
    run_with_options(
        &root,
        "18",
        "#include \"common.h\"\nint m(){return moving();}\n",
        "",
        &[
            ("central.h", &header),
            (
                "common.h",
                "#include \"central.h\"\nnamespace legacy { inline int moving(){return 4;} }\nusing namespace legacy;\nnamespace legacy { inline int spare(){return 5;} }\n",
            ),
            ("dep/anchor.h", "namespace legacy { int anchor(); }\n"),
            ("b.cpp", "#include \"common.h\"\nint b(){return moving();}\n"),
            (
                "c.cpp",
                "#include \"dep/anchor.h\"\nnamespace acme {int pick(int);}\nint pick(int);\n#include \"common.h\"\nint c(){return pick(1);}\n",
            ),
            ("check.h", &check),
            ("check0.cpp", "#include \"check.h\"\nint read0(legacy::T a){return same(a);}\n"),
            ("check1.cpp", "#include \"check.h\"\nint read1(legacy::T a){return same(a);}\n"),
            ("check2.cpp", "#include \"check.h\"\nint read2(legacy::T a){return same(a);}\n"),
        ],
        &["--site-ladders", "--no-namespace-anchors"],
    )
}

#[test]
fn wp541_central_type_has_one_pin_and_terminates() {
    let summary = central_type(false);
    let ladder = report(&summary);
    let pins: Vec<_> = rows(ladder, "elements")
        .iter()
        .filter(|e| get_str(e, "kind") == Some("hard_pin"))
        .collect();
    assert_eq!(pins.len(), 1, "{pins:?}");
    assert_eq!(rows(pins[0], "keys").len(), 2);
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(8));
    assert_eq!(get_str(pins[0], "state"), Some("accepted"));
    assert_eq!(get_u64(pins[0], "reapplied"), Some(1));
    assert_eq!(pins[0].get("deferred"), Some(&Value::Bool(true)));
    // The two pin comparisons are the initial trial and its one
    // scheduled cost retry on an advanced control. A repeated proposal
    // under another id would have a separate element in this list.
    let element = get_u64(pins[0], "id").unwrap();
    let mut tried = BTreeSet::new();
    let mut pin_rounds = Vec::new();
    let judgments = rows(ladder, "blame");
    assert_eq!(judgments.len(), 8);
    for (i, pair) in judgments.windows(2).enumerate() {
        let control = get_str(&pair[0], "overlay").unwrap();
        for trial in rows(&pair[1], "trial_elements") {
            let id = get_u64(trial, "element").unwrap();
            assert!(tried.insert((id, control)), "duplicate trial {id} on {control}");
            if id == element {
                pin_rounds.push(i + 2);
            }
        }
    }
    assert_eq!(pin_rounds, [4, 7]);
    assert_eq!(tried.len(), 4);
    let forwarders: Vec<_> = rows(ladder, "elements")
        .iter()
        .filter(|e| get_str(e, "kind") == Some("forwarder"))
        .collect();
    assert_eq!(forwarders.len(), 1);
    assert_eq!(get_str(forwarders[0], "state"), Some("accepted"));
    assert_eq!(get_u64(forwarders[0], "helped"), Some(3));
    assert!(get_str(forwarders[0], "text").unwrap().contains("using ::acme::operator==;"));
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty() && rows(gate, "missing").is_empty());
    assert_eq!(get_u64(pins[0], "harmed"), Some(3));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
}

#[test]
fn wp541_hidden_friend_publishes_in_four_judgments() {
    let summary = central_type(true);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let ladder = report(&summary);
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(4));
    let pins: Vec<_> = rows(ladder, "elements")
        .iter()
        .filter(|e| get_str(e, "kind") == Some("hard_pin"))
        .collect();
    assert_eq!(pins.len(), 1);
    assert_eq!(get_u64(pins[0], "harmed"), Some(0));
    assert_eq!(get_u64(pins[0], "reapplied"), Some(0));
    assert!(!rows(ladder, "elements").iter().any(|e| get_str(e, "kind") == Some("forwarder")));
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty() && rows(gate, "missing").is_empty());
}
