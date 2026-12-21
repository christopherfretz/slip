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
    let later = "using namespace acme;\n";
    for (directives, trailing) in [
        // The nearest directive before the include is unrelated, and
        // there are no later directives to confound a last-site guess.
        (format!("{old}{other}"), ""),
        (format!("{other}{old}"), later),
        (format!("{old}{other}"), later),
    ] {
        let main = format!("#include \"t.h\"\n{directives}#include \"gen.inc\"\n{trailing}");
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
    // Even an unused base-only site would change the inventory.
    assert!(!rows(report(&summary), "sites").iter().any(|s| {
        get_str(s, "path").is_some_and(|path| path.ends_with("/m.cpp"))
            && get_u64(s, "lo") == Some(main.find("legacy").unwrap() as u64)
    }));
    assert!(!patch.contains("+++ m.cpp"));
}

const FOREIGN: &str = "#include \"t.h\"\nusing namespace foreign;\nusing namespace legacy;\n";
const INCLUDE: &str = "#include \"gen.inc\"\nusing namespace acme;\n";

fn conflicting(foreign: &str, incoming: &str) -> String {
    format!("namespace foreign {{ {foreign} }}\nnamespace acme {{ {incoming} }}\n{SPLIT}")
}

fn rejected_pair<'a>(summary: &'a Value, patch: &str) -> &'a [Value] {
    let map = report(summary);
    let events = rows(map, "elements");
    let pair = &events[0];
    assert!(!events[1..].iter().any(|e| get_str(e, "kind") == Some("directive_pair")));
    assert_eq!(get_str(pair, "kind"), Some("directive_pair"));
    assert!(matches!(get_str(pair, "state"), Some("reverted" | "refuted")), "{pair:?}");
    assert_eq!(rows(pair, "requesters").len(), 5);
    assert!(!patch.contains("+++ m.cpp"), "{patch}");
    fallback(summary, patch);
    rows(&rows(map, "blame")[1], "refutations")
}

// The trial still parses. A Changed finding at the previously unrelated
// call has to reject the directive before the aliases may be published.
fn changed_call<'a>(summary: &'a Value, patch: &str, file: &str, source: &str) -> &'a Value {
    let failures = rejected_pair(summary, patch);
    assert!(!failures.iter().any(|r| get_str(r, "reason") == Some("diagnostic")));
    assert!(failures.iter().any(|r| get_str(r, "reason") == Some("directive_pair")));
    let offset = source.find("choose(").unwrap() as u64;
    failures
        .iter()
        .filter_map(|r| r.get("evidence"))
        .find(|e| {
            get_str(e, "kind") == Some("Changed")
                && e.get("pre").is_some_and(|pre| {
                    get_str(pre, "path").is_some_and(|path| path.ends_with(file))
                        && get_u64(pre, "offset") == Some(offset)
                })
        })
        .expect("the unchanged call changed meaning")
}

#[test]
fn wp537_promotion_over_conversion_refutes_a_directive() {
    let header = conflicting("int choose(double);", "int choose(int);");
    let main = format!("{FOREIGN}int unrelated = choose(short{{1}});\n{INCLUDE}");
    let (summary, patch) = run(&main, &header, STAY, USES);
    let change = changed_call(&summary, &patch, "/m.cpp", &main);
    assert_eq!(get_str(change.get("pre").unwrap(), "node"), Some("ImplicitCastExpr"));
}

#[test]
fn wp537_silent_rebinding_in_the_rebuilt_include_refutes_a_directive() {
    let header = conflicting("int choose(long);", "int choose(int);");
    let uses = format!("int unrelated = choose(1);\n{USES}");
    let (summary, patch) = run(&format!("{FOREIGN}{INCLUDE}"), &header, STAY, &uses);
    changed_call(&summary, &patch, "/gen.inc", &uses);
}

fn changed_winner(change: &Value) {
    for (side, winner) in [("pre", "foreign::choose"), ("post", "acme::choose")] {
        let mark = change.get(side).unwrap();
        assert!(get_str(mark, "what").unwrap().contains(winner), "{mark:?}");
    }
}

#[test]
fn wp537_more_specialized_function_template_refutes_a_directive() {
    let header =
        conflicting("template<class T> int choose(T);", "template<class T> int choose(T*);");
    let main = format!("{FOREIGN}int unrelated = choose((int*)0);\n{INCLUDE}");
    let (summary, patch) = run(&main, &header, STAY, USES);
    changed_winner(changed_call(&summary, &patch, "/m.cpp", &main));
}

#[test]
fn wp537_ordinary_lookup_must_not_displace_the_adl_winner() {
    // No directive nominates foreign. ADL still finds its template in
    // both images. The added ordinary candidate can beat it only when viable.
    let foreign = "struct Token {}; template<class T> int choose(T);";
    let main = format!(
        "#include \"t.h\"\nusing namespace legacy;\nint unrelated = choose(foreign::Token{{}});\n{INCLUDE}"
    );
    let (summary, patch) = run(&main, &conflicting(foreign, "int choose(int);"), STAY, USES);
    published(&summary);
    assert_eq!(get_u64(&summary, "alias_count"), Some(0));
    assert!(patch.contains("+using namespace legacy; using namespace ::acme;"));

    let header = conflicting(foreign, "int choose(foreign::Token);");
    let (summary, patch) = run(&main, &header, STAY, USES);
    changed_winner(changed_call(&summary, &patch, "/m.cpp", &main));
}

#[test]
fn wp537_an_ambiguous_constant_with_no_moving_subject_refutes_a_directive() {
    let header = conflicting("constexpr int value=1;", "constexpr int value=2;");
    let main = format!("{FOREIGN}int unrelated = value;\n{INCLUDE}");
    let (summary, patch) = run(&main, &header, STAY, USES);
    let failures = rejected_pair(&summary, &patch);
    let pair = &rows(report(&summary), "elements")[0];
    assert_eq!(get_str(pair, "state"), Some("refuted"));
    assert_eq!(get_u64(pair, "harmed"), Some(1));
    assert!(failures.iter().any(|r| {
        get_str(r, "reason") == Some("diagnostic")
            && r.get("evidence").and_then(|e| get_str(e, "message"))
                == Some("reference to 'value' is ambiguous")
            && r.get("target").and_then(|t| get_u64(t, "lo"))
                == Some(main.find("value").unwrap() as u64)
    }));
}

#[test]
fn wp537_operator_found_by_ordinary_lookup_refutes_a_directive() {
    let header =
        conflicting("struct T {}; int operator+(T, long);", "int operator+(foreign::T, int);");
    let main = format!("{FOREIGN}int unrelated = foreign::T{{}} + 1;\n{INCLUDE}");
    let (summary, patch) = run(&main, &header, STAY, USES);
    rejected_pair(&summary, &patch);
}

#[test]
fn wp537_operator_in_the_rebuilt_include_refutes_a_directive() {
    let header =
        conflicting("struct T {}; int operator+(T, long);", "int operator+(foreign::T, int);");
    let uses = format!("int unrelated = foreign::T{{}} + 1;\n{USES}");
    let (summary, patch) = run(&format!("{FOREIGN}{INCLUDE}"), &header, STAY, &uses);
    rejected_pair(&summary, &patch);
}

#[test]
fn wp537_constant_from_a_rebound_call_refutes_a_directive() {
    let header = conflicting("char choose(double);", "long long choose(int);");
    let main =
        format!("{FOREIGN}constexpr int k = sizeof(choose(short{{1}}));\nint arr[k];\n{INCLUDE}");
    let (summary, patch) = run(&main, &header, STAY, USES);
    rejected_pair(&summary, &patch);
}

// Known limit (safe stop): when an added nominee silently rebinds a dependent
// call inside a function template, Kiln's judge reports an unattributed Changed
// finding at the UnresolvedLookupExpr. The publication gate holds: the pair
// stays unrefuted, the reader freezes, and no patch is published.
#[test]
fn wp537_dependent_call_rebound_only_in_instantiation_stops_safely_unattributed() {
    let header = conflicting("int choose(double);", "int choose(int);");
    let main = format!(
        "{FOREIGN}template<class T> int use(T t) {{ return choose(t); }}\nint unrelated = use(short{{1}});\n{INCLUDE}"
    );
    let (summary, patch) = run(&main, &header, STAY, USES);
    assert_eq!(get_str(&summary, "stop_reason"), Some("incomplete_verification"));
    assert!(patch.is_empty(), "expected empty patch on safe stop, got:\n{patch}");
    assert!(
        rows(&summary, "frozen_observers").iter().any(|o| {
            get_str(o, "main_path").is_some_and(|s| s.ends_with("/m.cpp"))
                && get_str(o, "cause") == Some("verify_rejected")
        }),
        "expected m.cpp frozen: {:?}",
        summary.get("frozen_observers")
    );
    let map = report(&summary);
    let pair = rows(map, "elements")
        .iter()
        .find(|e| get_str(e, "kind") == Some("directive_pair"))
        .expect("directive_pair element");
    assert_eq!(get_str(pair, "state"), Some("accepted"));
    let offset = main.find("choose(t)").unwrap() as u64;
    let blame = rows(map, "blame");
    assert!(
        blame.iter().skip(1).any(|b| {
            rows(b, "refutations").iter().any(|r| {
                get_str(r, "blame") == Some("unattributed")
                    && r.get("evidence").is_some_and(|e| {
                        get_str(e, "kind") == Some("Changed")
                            && e.get("pre").is_some_and(|pre| {
                                get_str(pre, "node") == Some("UnresolvedLookupExpr")
                                    && get_u64(pre, "offset") == Some(offset)
                            })
                    })
            })
        }),
        "expected unattributed Changed UnresolvedLookupExpr finding: {blame:?}"
    );
}

#[test]
fn wp537_macro_written_directive_requests_no_pair_and_falls_back_to_aliases() {
    let main = "#include \"t.h\"\n#define USE_OLD using namespace legacy;\nUSE_OLD\n#include \"gen.inc\"\nusing namespace acme;\n";
    let (summary, patch) = run(main, SPLIT, STAY, USES);
    fallback(&summary, &patch);
    assert!(
        !rows(report(&summary), "elements")
            .iter()
            .any(|e| get_str(e, "kind").unwrap().starts_with("directive_")),
        "macro-written directive must not request a directive edit: {:?}",
        rows(report(&summary), "elements")
    );
    assert!(!patch.contains("+++ m.cpp"), "{patch}");
}

#[test]
fn wp537_incomplete_route_through_directive_requests_no_pair() {
    // Only an out-of-line definition whose body names have no complete route
    // through `using namespace legacy;` is in gen.inc: no directive_pair may
    // be requested from an incomplete or absent route record.
    let extra = format!("{SPLIT}namespace legacy {{ struct Holder {{ int m(); }}; }}\n");
    let uses = "int legacy::Holder::m() { A a; return 0; }\n";
    let main = format!("{SOURCE}using namespace acme;\n");
    let (summary, _patch) = run(&main, &extra, STAY, uses);
    assert!(
        !rows(report(&summary), "elements")
            .iter()
            .any(|e| get_str(e, "kind") == Some("directive_pair")),
        "incomplete route must not request a directive_pair: {:?}",
        rows(report(&summary), "elements")
    );
}
