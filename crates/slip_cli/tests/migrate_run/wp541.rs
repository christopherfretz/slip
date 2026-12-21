//! Moving a type away from a free operator breaks lookup for every
//! consumer. An operator defined as a hidden friend travels with the type.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;
use std::collections::BTreeSet;

fn central_type(friend: bool) -> Value {
    central_image(&test_root("wp541-central"), friend, false)
}

fn central_image(root: &Path, friend: bool, extra: bool) -> Value {
    let op = "bool operator==(T,T){return true;}";
    let body = if friend { format!("friend {op}") } else { String::new() };
    let free = if friend { String::new() } else { format!("namespace legacy {{ inline {op} }}\n") };
    let header = format!("namespace legacy {{ struct T {{ {body} }}; }}\n");
    let check =
        format!("#include \"central.h\"\n{free}inline bool same(legacy::T a) {{return a==a;}}\n");
    let mut files: Vec<(&str, &str)> = vec![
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
    ];
    if extra {
        let operator = "namespace legacy { struct X {}; }\n\
                        namespace legacy { int operator+(X,X) { return 3; } }\n\
                        int sum() { legacy::X x; return x + x; }\n";
        files.push(("extra.cpp", operator));
    }
    run_with_options(
        root,
        "18",
        "#include \"common.h\"\nint m(){return moving();}\n",
        if extra { "stay legacy::X\n" } else { "" },
        &files,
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

// A fourth consumer needs a separate operator import before the pin
// trial breaks equality lookup for the three central-type readers.
#[test]
fn wp542_accepted_import_survives_central_type_pin_and_rollback() {
    let root = test_root("wp542-central");
    let summary = central_image(&root, false, true);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let ladder = report(&summary);
    let elements = rows(ladder, "elements");
    let import = elements
        .iter()
        .find(|e| get_str(e, "text").is_some_and(|s| s.contains("using ::acme::operator+;")))
        .unwrap();
    assert_eq!(get_str(import, "kind"), Some("forwarder"));
    assert_eq!(get_str(import, "state"), Some("accepted"));
    let pins: Vec<_> = elements.iter().filter(|e| get_str(e, "kind") == Some("hard_pin")).collect();
    let [pin] = pins.as_slice() else { panic!("expected one pin") };
    assert_eq!(get_u64(pin, "harmed"), Some(3));
    assert_eq!(pin.get("deferred"), Some(&Value::Bool(true)));
    let judgments = rows(ladder, "blame");
    let trial = |element: &Value| {
        judgments
            .iter()
            .position(|j| {
                rows(j, "trial_elements").iter().any(|t| t.get("element") == element.get("id"))
            })
            .unwrap()
    };
    let start = trial(import);
    let rejected = trial(pin);
    assert!(start < rejected);
    let [pin_trial] = rows(&judgments[rejected], "trial_elements") else {
        panic!("pin mixed with another repair")
    };
    assert_eq!(get_u64(pin_trial, "harmed"), Some(3));
    assert!(rows(&judgments[rejected + 1], "trial_elements").is_empty());
    // Read each judged overlay. The final patch alone cannot prove
    // the import stayed on the intervening rejected map and rollback.
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let extra = root.join("src/extra.cpp");
    let mut contents = BTreeSet::new();
    for image in &judgments[start..] {
        let id = Digest::from_hex(get_str(image, "overlay").unwrap()).unwrap();
        let raw = store.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&raw).unwrap();
        let index = overlay.find(extra.as_os_str().as_bytes()).unwrap();
        contents.insert(overlay.files[index].post.content);
    }
    assert_eq!(contents.len(), 1);
    let bytes = store.read_blob(contents.first().unwrap()).unwrap().unwrap();
    assert_eq!(String::from_utf8(bytes).unwrap().matches("using ::acme::operator+;").count(), 1);
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty() && rows(gate, "missing").is_empty());
    assert_eq!(rows(&summary, "units").len(), 7);
}
