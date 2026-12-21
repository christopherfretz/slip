//! WP-521. The first rejected initializer hides two more old spellings.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const HEADER: &str = "namespace acme { int resident; }
namespace legacy { struct A { int i; }; }
namespace legacy { struct B { int i; }; }
namespace legacy { struct C { int i; }; }
namespace legacy { inline int spare(){return 4;} }
";
// A writable granting directive wins before WP-521 can request aliases.
// Keep lookup identical while moving only that directive out of edit scope.
const READONLY_ROUTE: &str =
    "#include \"def.h\"\n#include \"dep/route.h\"\n#include \"data.h\"\nusing namespace acme;\n";
const STAY: &str = "stay legacy::spare\n";
const EXPR: &str = "int v = A{sizeof(B)+sizeof(C)}.i;\n";

fn run(
    root: &Path,
    main: &str,
    header: &str,
    data: &str,
    other: Option<&str>,
    policy: &str,
    rebuilt: bool,
) -> Value {
    let mut files =
        vec![("def.h", header), ("data.h", data), ("dep/route.h", "using namespace legacy;\n")];
    if let Some(source) = other {
        files.push(("third.cpp", source));
    }
    let header_path = root.join("src/data.h");
    let rounds = root.join("rounds");
    let mut opts = vec!["--site-ladders", "--rounds-dir", rounds.to_str().unwrap()];
    if rebuilt {
        opts.extend(["--rebuilt", header_path.to_str().unwrap()]);
    }
    let result = run_with_options(root, "8", main, policy, &files, &opts);
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert!(rows(&result, "frozen_observers").is_empty());
    let last = rows(report(&result), "blame").last().unwrap();
    assert_eq!(last.get("overlay"), result.get("overlay"));
    assert!(rows(last, "refutations").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let units: &[&str] = if other.is_some() { &["m.cpp", "third.cpp"] } else { &["m.cpp"] };
    wp343_compile_image("wp521", &root.join("src"), &root.join("vfs.json"), units, &patch);
    result
}

fn counts(pass: &Value, diagnosed: u64, widened: u64) {
    assert_eq!(get_u64(pass, "aliases_diagnosed"), Some(diagnosed));
    assert_eq!(get_u64(pass, "aliases_widened"), Some(widened));
    assert_eq!(get_u64(pass, "aliases_no_anchor"), Some(0));
}

#[test]
fn wp521_one_diagnosis_trials_three_names_then_publishes_the_clean_image() {
    let editable = test_root("wp521-route");
    let main =
        "#include \"def.h\"\nusing namespace legacy;\n#include \"data.h\"\nusing namespace acme;\n";
    let paired = run(&editable, main, HEADER, EXPR, None, STAY, true);
    let paired = report(&paired);
    let [first, last] = rows(paired, "blame") else { panic!() };
    counts(first, 0, 0);
    counts(last, 0, 0);
    let [pair] = rows(paired, "elements") else { panic!() };
    assert_eq!(get_str(pair, "kind"), Some("directive_pair"));
    assert_eq!(get_str(pair, "state"), Some("accepted"));
    let [request] = rows(pair, "requesters") else { panic!() };
    assert_eq!(get_u64(request.get("origin").unwrap(), "lo"), Some(EXPR.find('A').unwrap() as u64));
    assert!(rows(paired, "aliases").is_empty() && rows(paired, "pins").is_empty());
    let patch = fs::read_to_string(editable.join("final.patch")).unwrap();
    assert!(patch.contains("+using namespace legacy; using namespace ::acme;"));
    assert!(!patch.contains("+++ data.h"));

    let root = test_root("wp521-hidden");
    let result = run(&root, READONLY_ROUTE, HEADER, EXPR, None, STAY, true);
    let ladder = report(&result);
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(2));
    let [first, last] = rows(ladder, "blame") else { panic!("{ladder:?}") };
    counts(first, 1, 2);
    counts(last, 0, 0);
    let at = |s: &str| EXPR.find(s).unwrap() as u64;
    let sites: Vec<_> =
        rows(first, "refutations").iter().filter_map(|r| get_u64(r.get("target")?, "lo")).collect();
    assert_eq!(sites, [at("A")]);
    let round = get_u64(first, "verify_round").unwrap();
    let checkpoint = fs::read(root.join(format!("rounds/site-ladders-{round}.json"))).unwrap();
    let doc = json::parse(&checkpoint).unwrap();
    let early = doc.get("site_ladders").unwrap();
    counts(&rows(early, "blame")[0], 1, 2);
    // The judgment can add the observed shadow list to a provisional
    // import. Its request, insertion and trigger must survive unchanged.
    let final_requests = rows(ladder, "repairs");
    assert_eq!(final_requests.len(), 3);
    for (before, after) in rows(early, "repairs").iter().zip(final_requests) {
        for field in [
            "kind",
            "verify_round",
            "path",
            "lo",
            "hi",
            "entity",
            "insertion",
            "text",
            "keys",
            "skipped",
            "widened_from",
        ] {
            assert_eq!(before.get(field), after.get(field), "{field}");
        }
        // Each of these three names has only the requested target.
        assert_eq!(before.get("created"), after.get("created"));
        if after.get("shadows").is_some() {
            let [shadow] = rows(after, "shadows") else { panic!("{after:?}") };
            assert_eq!(shadow.get("target"), after.get("entity"));
            assert_eq!(shadow.get("key"), rows(after, "created").get(1));
            assert_eq!(shadow.get("widening"), Some(&Value::Bool(false)));
        }
    }
    let [original, b, c] = rows(early, "repairs") else { panic!("{early:?}") };
    assert!(original.get("widened_from").is_none());
    let reader = unit(&result, "/m.cpp").get("observer");
    for (request, name) in [(b, "B"), (c, "C")] {
        assert_eq!(get_u64(request, "lo"), Some(at(name)));
        assert_eq!(request.get("verify_round"), first.get("verify_round"));
        let [trigger] = rows(request, "widened_from") else { panic!("{request:?}") };
        assert_eq!(trigger.get("reader"), reader);
        assert_eq!(trigger.get("verify_round"), first.get("verify_round"));
        let origin = trigger.get("origin").unwrap();
        for field in ["path", "lo", "hi"] {
            assert_eq!(origin.get(field), original.get(field));
        }
    }
    assert_eq!(rows(early, "elements").len(), 3);
    assert!(rows(early, "elements").iter().all(|e| get_str(e, "state") == Some("trial")));
    assert!(rows(ladder, "elements").iter().all(|e| get_str(e, "state") == Some("accepted")));
    assert!(rows(ladder, "pins").is_empty());
    assert_eq!(rows(ladder, "aliases").len(), 3);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    for name in ["A", "B", "C"] {
        assert_eq!(patch.matches(&format!("using ::acme::{name};")).count(), 1);
    }
    assert!(!patch.contains("+++ data.h"));
}

#[test]
fn wp521_editable_file_still_needs_three_judgments_for_captured_arguments() {
    // Same expression and path, but the file is owned. Paste makes these
    // claims ineligible for ordinary replacement, so A still requests an
    // alias and could incorrectly seed a prediction.
    let root = test_root("wp521-owned");
    let data = "#define DROP(...)\n#define XX(x) DROP(prefix_ ## x) x\nint v = XX(A){sizeof(XX(B))+sizeof(XX(C))}.i;\n";
    let result = run(&root, READONLY_ROUTE, HEADER, data, None, STAY, false);
    let ladder = report(&result);
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(3));
    let [a, bc, last] = rows(ladder, "blame") else { panic!("{ladder:?}") };
    counts(a, 1, 0);
    counts(bc, 2, 0);
    counts(last, 0, 0);
    assert_eq!(rows(ladder, "aliases").len(), 3);
    assert!(rows(ladder, "repairs").iter().all(|r| r.get("widened_from").is_none()));
}

#[test]
fn wp521_the_other_reader_of_the_same_header_does_not_request_c() {
    // The other reader already has the new namespace in scope.
    let root = test_root("wp521-other");
    let data = "#ifdef SECOND\nint v = C{sizeof(B)}.i;\n#else\nint v = A{sizeof(B)}.i;\n#endif\n";
    let other = "#define SECOND\n#include \"def.h\"\nusing namespace legacy; using namespace acme;\n#include \"data.h\"\nusing namespace acme;\n";
    let result = run(&root, READONLY_ROUTE, HEADER, data, Some(other), STAY, true);
    let ladder = report(&result);
    counts(&rows(ladder, "blame")[0], 1, 1);
    let [_, b] = rows(ladder, "repairs") else { panic!("{ladder:?}") };
    assert_eq!(get_u64(b, "lo"), Some(data.rfind('B').unwrap() as u64));
    assert_eq!(rows(b, "widened_from")[0].get("reader"), unit(&result, "/m.cpp").get("observer"));
    assert!(!fs::read_to_string(root.join("final.patch")).unwrap().contains("using ::acme::C;"));
}

fn rejected(overload: &str, other: &str, extra_stays: &str, ambiguous: bool) {
    let root = test_root("wp521-refute");
    let header = format!(
        "{overload}\nnamespace legacy {{ struct A {{ int i; }}; }}\nnamespace legacy {{ inline int Name(int){{return 1;}} }}\nnamespace legacy {{ inline int spare(){{return 4;}} }}\n"
    );
    let data = "int v = A{Name(42)}.i;\n";
    let result = run(
        &root,
        READONLY_ROUTE,
        &header,
        data,
        Some(other),
        &format!("{STAY}{extra_stays}"),
        true,
    );
    let ladder = report(&result);
    let passes = rows(ladder, "blame");
    counts(&passes[0], 1, 1);
    let elements = rows(ladder, "elements");
    let (a, name) = (&elements[0], &elements[1]);
    assert_eq!(get_str(a, "text"), Some(" namespace legacy { using ::acme::A; } "));
    assert_eq!(get_str(a, "state"), Some("accepted"));
    assert!(rows(a, "spent_repairs").is_empty() && rows(a, "harmed_readers").is_empty());
    assert_eq!(get_str(name, "text"), Some(" namespace legacy { using ::acme::Name; } "));
    assert_eq!(get_str(name, "state"), Some("refuted"));
    let third = unit(&result, "/third.cpp").get("observer").unwrap();
    assert_eq!(rows(name, "harmed_readers"), std::slice::from_ref(third));
    let [cost] = rows(&passes[1], "newly_rejected") else { panic!("{passes:?}") };
    assert_eq!(rows(cost, "elements"), std::slice::from_ref(name.get("id").unwrap()));
    let [spent] = rows(name, "spent_repairs") else { panic!("{name:?}") };
    assert_eq!(spent.get("verify_round"), passes[1].get("verify_round"));
    let harm = rows(&passes[1], "refutations");
    if ambiguous {
        assert!(harm.iter().any(|r| {
            r.get("reader") == Some(third)
                && get_str(r.get("evidence").unwrap(), "message")
                    .is_some_and(|s| s.contains("ambiguous"))
        }));
    } else {
        assert!(harm.iter().all(|r| get_str(r, "reason") != Some("diagnostic")));
        assert!(harm.iter().any(|r| r.get("reader") == Some(third)
            && get_str(r.get("evidence").unwrap(), "kind") == Some("Changed")));
    }
    // Reverting a prediction is not evidence against the original spelling.
    // Only a fresh comparison without this import can justify its pin.
    let [pin] = rows(ladder, "pins") else { panic!("{ladder:?}") };
    assert_eq!(pin.get("origin"), spent.get("origin"));
    assert_eq!(pin.get("verify_round"), passes[2].get("verify_round"));
    assert!(rows(&passes[2], "refutations").iter().any(|r| r.get("target") == pin.get("origin")));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("using ::acme::A;"));
    assert!(!patch.lines().any(|line| line.starts_with('+') && line.contains("Name")));
}

#[test]
fn wp521_ambiguity_spends_only_the_widened_import() {
    rejected(
        "namespace acme { int Name(double); }",
        "#include \"def.h\"\nint Name(double); using namespace legacy; int result=Name(0.4);\n",
        "",
        true,
    );
}

#[test]
fn wp521_silent_rebinding_through_ordinary_lookup_or_adl_is_refuted() {
    rejected(
        "struct Base {}; struct Child : Base {};\nnamespace acme { int Name(Child); }",
        "#include \"def.h\"\nint Name(Base); using namespace legacy; int result=Name(Child{});\n",
        "",
        false,
    );
    rejected(
        "namespace legacy { struct Base {}; struct Child : Base {}; }\nnamespace acme { int Name(legacy::Child); }",
        "#include \"def.h\"\nint Name(legacy::Base); int result=Name(legacy::Child{});\n",
        "stay legacy::Base\nstay legacy::Child\n",
        false,
    );
}
