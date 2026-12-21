//! Review probes for WP-537: directive edits that change what another name
//! in the file resolves to, and the WP-517 qualified twin's inherited checks.
use super::wp438_judge::{run_configured, run_with_options};
use super::wp463_ladders::{report, rows};
use super::*;

const TYPES: &str =
    "namespace legacy { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }\n";
const USES: &str = "static A g(C &c) { return A(); }\nB sub::f(C &c) { A a; return B(); }\n";
const SPLIT: &str =
    "namespace acme { int x; }\nnamespace legacy { inline int spare(){ return 2; } }\n";
const STAY: &str = "stay legacy::spare\n";
const FOREIGN: &str = "#include \"t.h\"\nusing namespace foreign;\nusing namespace legacy;\n";
const INCLUDE: &str = "#include \"gen.inc\"\nusing namespace acme;\n";

fn run(name: &str, main: &str, extra: &str, uses: &str) -> (Value, String) {
    let root = test_root(name);
    let generated = root.join("src/gen.inc");
    let header = format!("{extra}{TYPES}");
    let summary = run_with_options(
        &root,
        "10",
        main,
        STAY,
        &[("t.h", &header), ("gen.inc", uses), ("b.cpp", "#include \"t.h\"\n")],
        &["--site-ladders", "--rebuilt", generated.to_str().unwrap()],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    (summary, patch)
}

fn conflicting(foreign: &str, incoming: &str) -> String {
    format!("namespace foreign {{ {foreign} }}\nnamespace acme {{ {incoming} }}\n{SPLIT}")
}

// The pair must not be published when it silently rebinds a call.
fn pair_not_accepted(summary: &Value, patch: &str) {
    let map = report(summary);
    let events = rows(map, "elements");
    let pair = events
        .iter()
        .find(|e| get_str(e, "kind") == Some("directive_pair"))
        .unwrap_or_else(|| panic!("no pair: {map:?}"));
    eprintln!("PAIR STATE {:?}", get_str(pair, "state"));
    eprintln!("STOP {:?} pins {:?} aliases {:?}", get_str(summary, "stop_reason"), get_u64(summary, "pins_added"), get_u64(summary, "alias_count"));
    eprintln!("PAIRJSON {pair:?}");
    for (i, b) in rows(map, "blame").iter().enumerate() {
        eprintln!("BLAME {i} refutations={} no_verdict={} publication={:?}", rows(b, "refutations").len(), rows(b, "no_verdict").len(), b.get("publication"));
        for r in rows(b, "refutations") { eprintln!("  REF {r:?}"); }
    }
    eprintln!("FROZEN {:?}", summary.get("frozen_observers"));
    eprintln!("PATCH\n{patch}");
    assert!(matches!(get_str(pair, "state"), Some("reverted" | "refuted")), "{pair:?}");
    assert!(!patch.contains("using namespace ::acme;"), "{patch}");
}

#[test]
fn zz_wp537_operator_found_by_ordinary_lookup_refutes_a_directive() {
    // ADL finds foreign::operator+(T, long). The added nominee makes
    // acme::operator+(T, int) visible to ordinary operator lookup: it wins.
    let header =
        conflicting("struct T {}; int operator+(T, long);", "int operator+(foreign::T, int);");
    let main = format!("{FOREIGN}int unrelated = foreign::T{{}} + 1;\n{INCLUDE}");
    let (summary, patch) = run("zz537-operator", &main, &header, USES);
    pair_not_accepted(&summary, &patch);
}

#[test]
fn zz_wp537_operator_in_the_rebuilt_include_refutes_a_directive() {
    let header =
        conflicting("struct T {}; int operator+(T, long);", "int operator+(foreign::T, int);");
    let uses = format!("int unrelated = foreign::T{{}} + 1;\n{USES}");
    let (summary, patch) = run("zz537-operator-inc", &format!("{FOREIGN}{INCLUDE}"), &header, &uses);
    pair_not_accepted(&summary, &patch);
}

#[test]
fn zz_wp537_call_rebound_only_in_an_instantiation_refutes_a_directive() {
    // The dependent call's ordinary lookup at the template's definition
    // sees acme::choose(int) through the pair. Only the instantiation changes.
    let header = conflicting("int choose(double);", "int choose(int);");
    let main = format!(
        "{FOREIGN}template<class T> int use(T t) {{ return choose(t); }}\nint unrelated = use(short{{1}});\n{INCLUDE}"
    );
    let (summary, patch) = run("zz537-instantiation", &main, &header, USES);
    pair_not_accepted(&summary, &patch);
}

#[test]
fn zz_wp537_constant_from_a_rebound_call_refutes_a_directive() {
    // The return types differ: a constant folded from the call changes.
    let header = conflicting("char choose(double);", "long long choose(int);");
    let main = format!(
        "{FOREIGN}constexpr int k = sizeof(choose(short{{1}}));\nint arr[k];\n{INCLUDE}"
    );
    let (summary, patch) = run("zz537-constant", &main, &header, USES);
    pair_not_accepted(&summary, &patch);
}

fn element<'a>(ladder: &'a Value, kind: &str) -> &'a Value {
    let mut found = rows(ladder, "elements").iter().filter(|e| get_str(e, "kind") == Some(kind));
    let one = found.next().unwrap_or_else(|| panic!("missing {kind} in {ladder:?}"));
    assert!(found.next().is_none(), "repeated {kind} trial in {ladder:?}");
    one
}

#[test]
fn zz_wp517_qualified_twin_keeps_the_base_isolation_assertions() {
    // The base's assertions for the ambiguous alias, run on the qualified
    // twin the head kept for the old behaviour (stay=false, qualified=true).
    for reverse in [false, true] {
        let root = test_root("zz517-qualified");
        let header = "namespace acme { int Name(double); }\n\
                      namespace legacy { inline int Name(int){return 1;} }\n\
                      namespace legacy { inline int other(){return 4;} }\n";
        let source = "#include \"def.h\"\nusing namespace legacy;\n#include \"gen.inc\"\nusing namespace acme;\n";
        let other =
            "#include \"def.h\"\nint Name(double); using namespace legacy; int result=Name(0.4);\n";
        let generated = root.join("src/gen.inc");
        let result = run_configured(
            &root,
            "8",
            source,
            "",
            &[("def.h", header), ("gen.inc", "int value=legacy::Name(42);\n"), ("third.cpp", other)],
            &["--site-ladders", "--rebuilt", generated.to_str().unwrap()],
            |db| {
                if reverse {
                    write_cdb(
                        db.parent().unwrap(),
                        oracle::oracle().as_command_word(),
                        &["third.cpp", "m.cpp"],
                    );
                }
            },
        );
        let ladder = report(&result);
        let blame = rows(ladder, "blame");
        assert_eq!(rows(ladder, "pins").len(), 1);
        assert_eq!(get_u64(ladder, "judge_rounds"), Some(6));
        assert_eq!(blame.len(), 7, "blame len");
        assert_eq!(get_u64(&result, "created_rechecks"), Some(2), "created_rechecks");
        let trial = element(ladder, "old_spelling_alias");
        assert_eq!(get_str(trial, "state"), Some("refuted"));
        let bad = unit(&result, "/third.cpp").get("observer").unwrap();
        assert_eq!(rows(trial, "harmed_readers"), std::slice::from_ref(bad));
        assert_eq!(get_str(blame[3].get("isolation").unwrap(), "stage"), Some("harm"));
        assert_eq!(get_str(blame[4].get("isolation").unwrap(), "stage"), Some("restored"));
        assert_eq!(blame[4].get("overlay"), blame[2].get("overlay"));
    }
}
