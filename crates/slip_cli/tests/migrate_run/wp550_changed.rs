//! A conversion can change at an unedited use, and a call can rebind
//! only in an instantiated template. Neither finding owns a repair site.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

fn control(summary: &Value) -> &Value {
    let c = report(summary).get("judged_control").unwrap();
    assert_eq!(get_str(c, "forward_stop"), Some("nothing_to_propose"), "{c:?}");
    assert_eq!(get_u64(summary, "pins_added"), Some(0));
    assert_eq!(get_u64(c, "reader_retries"), Some(0));
    c
}

fn main_reader(summary: &Value) -> &Value {
    rows(summary, "units")
        .iter()
        .find(|row| get_str(row, "main_path").unwrap().ends_with("/m.cpp"))
        .unwrap()
        .get("observer")
        .unwrap()
}

fn changed(pass: &Value, id: &Value, node: &str, offset: usize) {
    let findings = rows(pass, "refutations");
    assert!(
        findings.iter().any(|row| {
            row.get("reader") == Some(id)
                && get_str(row, "blame") == Some("unattributed")
                && row.get("target") == Some(&Value::Null)
                && row.get("evidence").is_some_and(|e| {
                    get_str(e, "kind") == Some("Changed")
                        && e.get("pre").is_some_and(|m| {
                            get_str(m, "node") == Some(node)
                                && get_u64(m, "offset") == Some(offset as u64)
                        })
                })
        }),
        "{findings:?}"
    );
}

#[test]
fn wp550_changed_conversion_at_macro_call() {
    let root = test_root("wp550-conversion");
    let source = "namespace acme { int f(int x){return x;} }\n\
                  namespace legacy { int f(long x){return x;} }\n\
                  #define FUN ::legacy::f\n\
                  int main(){return FUN(0);}\n\
                  namespace legacy { struct S {}; int other(S) { return 1; } }\n";
    let second = "namespace legacy { int k(){return 7;} }\n\
                  namespace other { namespace acme { int k(); } }\n\
                  using namespace other;\n\
                  int g(){return legacy::k();}\n";
    let summary =
        run_with_options(&root, "40", source, "", &[("c.cpp", second)], &["--judged-control"]);
    let c = control(&summary);
    let reader = main_reader(&summary);
    let ladder = report(&summary);
    let attempts = rows(ladder, "blame");
    assert_eq!(get_u64(c, "judgments"), Some(4));
    assert_eq!(attempts.len(), 4);
    // The conversion was already different before the import. Counting
    // its repeats as fresh, untargeted findings would invent a regression.
    for pass in &attempts[..3] {
        changed(pass, reader, "ImplicitCastExpr", source.find("FUN(0)").unwrap());
    }
    assert!(rows(c, "generations").iter().all(|g| get_u64(g, "untargeted") == Some(0)));
    let withdrawal = ladder.get("withdrawal").unwrap();
    assert_eq!(rows(withdrawal, "readers"), std::slice::from_ref(reader));
    assert_eq!(
        rows(withdrawal, "recheck_rounds"),
        std::slice::from_ref(attempts[3].get("verify_round").unwrap())
    );
    assert!(rows(&attempts[3], "refutations").is_empty());
    assert_eq!(get_str(c, "stop"), Some("published"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(rows(c, "failure_readers").is_empty());
    assert_eq!(rows(summary.get("sides").unwrap(), "movers").len(), 1);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int k(){return 7;} }"), "{patch}");
    assert!(patch.contains("+int g(){return ::acme::k();}"), "{patch}");
    assert!(!patch.contains("+++ m.cpp"), "{patch}");
}

#[test]
fn wp550_changed_call_in_instantiation() {
    let root = test_root("wp550-instantiation");
    let generated = root.join("src/gen.inc");
    let header = "namespace foreign { int choose(double); }\n\
                  namespace acme { int choose(int); }\n\
                  namespace acme { int x; }\n\
                  namespace legacy { inline int spare(){ return 2; } }\n\
                  namespace legacy { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }\n";
    let source = "#include \"t.h\"\n\
                  using namespace foreign;\n\
                  using namespace legacy;\n\
                  template<class T> int use(T t) { return choose(t); }\n\
                  int unrelated = use(short{1});\n\
                  #include \"gen.inc\"\n\
                  using namespace acme;\n";
    let uses = "static A g(C &c) { return A(); }\nB sub::f(C &c) { A a; return B(); }\n";
    let summary = run_with_options(
        &root,
        "40",
        source,
        "stay legacy::spare\n",
        &[("t.h", header), ("gen.inc", uses), ("b.cpp", "#include \"t.h\"\n")],
        &["--judged-control", "--rebuilt", generated.to_str().unwrap()],
    );
    let c = control(&summary);
    let reader = main_reader(&summary);
    let attempts = rows(report(&summary), "blame");
    assert_eq!(get_u64(c, "judgments"), Some(2));
    assert_eq!(attempts.len(), 2);
    changed(&attempts[1], reader, "UnresolvedLookupExpr", source.find("choose(t)").unwrap());
    // The pair repairs the include but changes which overload wins. It
    // reached an already rejected reader, so it passes the forward test.
    let [unit] = rows(c, "units") else { panic!("{c:?}") };
    assert_eq!(get_str(&rows(unit, "deltas")[0], "repair"), Some("directive_pair"));
    assert_eq!(get_str(unit, "forward_state"), Some("accepted"));
    assert_eq!(get_str(unit, "state"), Some("unpublished"));
    assert!(unit.get("withdrawn_by").is_none());
    assert!(unit.get("withdrawal_verify_round").is_none());
    assert!(rows(c, "accepted_units").is_empty());
    assert_eq!(get_u64(c, "accepted_count"), Some(0));
    assert_eq!(get_u64(c, "published_writes"), Some(0));
    let [generation] = rows(c, "generations") else { panic!("{c:?}") };
    assert_eq!(get_u64(generation, "untargeted"), Some(1));
    let [trial] = rows(generation, "trials") else { panic!("{c:?}") };
    assert_eq!(rows(trial, "changed"), std::slice::from_ref(reader));
    assert!(rows(trial, "regressed").is_empty());
    assert_eq!(get_str(c, "stop"), Some("rejected"));
    assert_eq!(rows(c, "failure_readers"), std::slice::from_ref(reader));
    assert_eq!(get_str(&summary, "stop_reason"), Some("rejected"));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
    assert!(rows(summary.get("sides").unwrap(), "movers").is_empty());
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}
