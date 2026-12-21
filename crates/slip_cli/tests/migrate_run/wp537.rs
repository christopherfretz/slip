//! An included file can request an edit where its lookup was supplied.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const TYPES: &str =
    "namespace legacy { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }\n";
const USES: &str = "static A g(C &c) { return A(); }\nB sub::f(C &c) { A a; return B(); }\n";
const SOURCE: &str = "#include \"t.h\"\nusing namespace legacy;\n#include \"gen.inc\"\n";

fn run(main: &str, extra: &str, policy: &str, uses: &str) -> (Value, String) {
    let root = test_root("wp537-directive");
    let generated = root.join("src/gen.inc");
    let header = format!("{extra}{TYPES}");
    let summary = run_with_options(
        &root,
        "10",
        main,
        policy,
        &[("t.h", &header), ("gen.inc", uses), ("b.cpp", "#include \"t.h\"\n")],
        &["--site-ladders", "--rebuilt", generated.to_str().unwrap()],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    (summary, patch)
}

fn published(summary: &Value) {
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(summary, "pins_added"), Some(0));
    let round = &rows(summary, "rounds")[0];
    let gate = round.get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "missing").is_empty() && rows(gate, "rejected").is_empty());
    assert_eq!(get_u64(round, "movers"), Some(4));
}

#[test]
fn wp537_whole_namespace_already_retargets_without_trial() {
    let (summary, patch) = run(SOURCE, "", "", USES);
    published(&summary);
    assert_eq!(get_u64(&summary, "alias_count"), Some(0));
    assert!(rows(report(&summary), "elements").is_empty());
    assert!(patch.contains("+using namespace acme;"));
}

const SPLIT: &str =
    "namespace acme { int x; }\nnamespace legacy { inline int spare(){ return 2; } }\n";
const STAY: &str = "stay legacy::spare\n";

#[test]
fn wp537_rebuilt_uses_request_one_pair_before_aliases() {
    // The later directive already covers editable uses, but is too late
    // for the include. No diagnostic in m.cpp requests this insertion.
    let main = format!("{SOURCE}using namespace acme;\n");
    let (summary, patch) = run(&main, SPLIT, STAY, USES);
    published(&summary);
    assert_eq!(get_u64(&summary, "alias_count"), Some(0));
    assert!(patch.contains("+using namespace legacy; using namespace ::acme;"));
    assert!(patch.contains("+namespace acme { struct A"));
    assert!(!patch.contains("+++ gen.inc"));
    let elements = rows(report(&summary), "elements");
    assert_eq!(elements.len(), 1);
    let pair = &elements[0];
    assert_eq!(get_str(pair, "kind"), Some("directive_pair"));
    assert_eq!(get_str(pair, "state"), Some("accepted"));
    assert_eq!(get_u64(pair, "helped"), Some(1));
    let requests = rows(pair, "requesters");
    assert_eq!(requests.len(), 5);
    for request in requests {
        assert!(get_str(request.get("origin").unwrap(), "path").unwrap().ends_with("/gen.inc"));
        assert_eq!(rows(request, "readers").len(), 1);
    }
}

#[test]
fn wp537_route_selects_the_recorded_directive_in_either_order() {
    let other = "using namespace other;\n";
    let old = "using namespace legacy;\n";
    let extra = format!("namespace other {{ int y; }}\n{SPLIT}");
    for directives in [format!("{other}{old}"), format!("{old}{other}")] {
        let main =
            format!("#include \"t.h\"\n{directives}#include \"gen.inc\"\nusing namespace acme;\n");
        let (summary, patch) = run(&main, &extra, STAY, USES);
        published(&summary);
        let [pair] = rows(report(&summary), "elements") else { panic!() };
        let location = pair.get("origin").unwrap();
        assert_eq!(get_u64(location, "lo"), Some(main.find("legacy").unwrap() as u64));
        assert_eq!(get_str(pair, "kind"), Some("directive_pair"));
        assert_eq!(rows(pair, "requesters").len(), 5);
        assert!(patch.contains("+using namespace legacy; using namespace ::acme;"));
        assert!(!patch.contains("-using namespace other;"));
    }
}

fn fallback(summary: &Value, patch: &str) {
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(summary, "pins_added"), Some(1));
    assert_eq!(get_u64(summary, "alias_count"), Some(3));
    assert!(!patch.contains("+++ gen.inc"));
    assert!(!patch.contains("using ::acme::sub::f;"));
    assert!(patch.contains("namespace legacy { namespace sub { ::acme::B f(::acme::C &);"));
    for ty in ["A", "B", "C"] {
        assert!(patch.contains(&format!("using ::acme::{ty};")));
    }
}

#[test]
fn wp537_ambiguous_pair_is_spent_once_then_only_types_get_aliases() {
    let extra = "namespace legacy::split { inline int spare(){ return 2; } }\nnamespace legacy::split { inline int moved(){return 4;} }\n";
    let uses = format!("int i=split::spare();\n{USES}");
    let (summary, patch) = run(SOURCE, extra, "stay legacy::split::spare\n", &uses);
    fallback(&summary, &patch);
    let events = rows(report(&summary), "elements");
    assert_eq!(get_str(&events[0], "kind"), Some("directive_pair"));
    assert_eq!(get_str(&events[0], "state"), Some("reverted"));
    assert_eq!(rows(&events[0], "requesters").len(), 5);
    assert!(!events[1..].iter().any(|e| get_str(e, "kind") == Some("directive_pair")));
    assert!(!patch.contains("+++ m.cpp"));
}

#[test]
fn wp537_directive_in_rebuilt_text_never_gets_a_write() {
    let main = "#include \"t.h\"\n\n#include \"gen.inc\"\nusing namespace acme;\n";
    let (summary, patch) = run(main, SPLIT, STAY, &format!("using namespace legacy;\n{USES}"));
    fallback(&summary, &patch);
    assert!(
        !rows(report(&summary), "elements")
            .iter()
            .any(|e| { get_str(e, "kind").unwrap().starts_with("directive_") })
    );
}

#[test]
fn wp537_no_request_leaves_the_directive_alone() {
    let main = format!("{SOURCE}using namespace acme;\n");
    let (summary, patch) = run(&main, SPLIT, STAY, "int g();\n");
    published(&summary);
    assert!(rows(report(&summary), "elements").is_empty());
    assert!(!patch.contains("+++ m.cpp"));
}
