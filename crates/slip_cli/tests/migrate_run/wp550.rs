//! Decisions are made on all readers of the actual overlay.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

fn imports(n: usize, harm: bool) {
    let root = test_root(&format!("wp550-imports-{n}-{harm}"));
    let mut source = String::new();
    let mut independent = String::new();
    let mut files = Vec::new();
    for i in 0..n {
        let name = format!("def{i}.h");
        let header = format!(
            "namespace acme {{ int Name{i}(double); }}\nnamespace legacy {{ inline int Name{i}(int){{return 1;}} }}\nnamespace legacy {{ inline int other{i}(){{return 4;}} }}\nnamespace legacy {{ int extra{i}(); }}\n#define USE{i}(acme) legacy::Name{i}(42)\n"
        );
        let body = if i == 0 { &mut source } else { &mut independent };
        writeln!(body, "#include \"{name}\"\nint value{i}=USE{i}(arg);").unwrap();
        files.push((name, header));
    }
    if n > 1 {
        files.push(("others.cpp".to_owned(), independent));
    }
    files.push(("third.cpp".to_owned(),if harm {"#include \"def0.h\"\nint Name0(double); using namespace legacy; int result=Name0(0.4);\n"}else{"#include \"def0.h\"\nint reader();\n"}.to_owned()));
    files.push(("alone.cpp".to_owned(), "int alone();\n".to_owned()));
    let refs: Vec<_> = files.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let result = run_with_options(
        &root,
        "40",
        &source,
        "stay legacy::other0\n",
        &refs,
        &["--judged-control"],
    );
    let ladder = report(&result);
    let control = ladder.get("judged_control").unwrap();
    let bytes = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(get_str(control, "stop"), Some("published"));
    assert!(rows(ladder, "pins").is_empty());
    if harm {
        assert!(!bytes.contains("using ::acme::Name0;"));
        assert_eq!(get_u64(control, "judgments"), Some(if n == 1 { 3 } else { 4 }));
        let reader = rows(&result, "units")
            .iter()
            .find(|u| get_str(u, "main_path").unwrap().ends_with("third.cpp"))
            .unwrap();
        let trial = &rows(&rows(control, "generations")[0], "trials")[0];
        assert_eq!(rows(trial, "regressed"), std::slice::from_ref(reader.get("observer").unwrap()));
        assert_eq!(rows(ladder, "aliases").len(), n - 1);
    } else {
        assert_eq!(get_u64(control, "judgments"), Some(2));
        assert_eq!(rows(ladder, "aliases").len(), n);
    }
}
#[test]
fn wp550_include_only_reader_keeps_a_safe_import() {
    imports(1, false);
}
#[test]
fn wp550_regression_in_an_include_only_reader_refutes_the_import() {
    imports(1, true);
}
#[test]
fn wp550_twenty_six_imports_take_two_judgments() {
    imports(26, false);
}
#[test]
fn wp550_one_of_twenty_six_harms_a_reader() {
    imports(26, true);
}

#[test]
fn wp550_directive_pair_is_refuted_only_when_the_second_reader_regresses() {
    for harm in [true, false] {
        let root = test_root("wp550-pair");
        let header = "namespace acme { int x; }\nnamespace legacy { int spare(){return 2;} }\nnamespace legacy { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }\nusing namespace legacy;\n";
        let other =
            if harm { "#include \"def.h\"\nint x; int y=x;\n" } else { "#include \"def.h\"\n" };
        let summary = run_with_options(
            &root,
            "40",
            "#include \"def.h\"\n#include \"gen.inc\"\nusing namespace acme;\n",
            "stay legacy::spare\n",
            &[
                ("def.h", header),
                ("b.cpp", other),
                (
                    "gen.inc",
                    "static A g(C &c) { return A(); }\nB sub::f(C &c) { A a; return B(); }\n",
                ),
            ],
            &["--judged-control", "--rebuilt", root.join("src/gen.inc").to_str().unwrap()],
        );
        let control = report(&summary).get("judged_control").unwrap();
        let pair = rows(control, "units")
            .iter()
            .find(|u| {
                rows(u, "deltas").iter().any(|d| get_str(d, "repair") == Some("directive_pair"))
            })
            .unwrap();
        let trial = &rows(&rows(control, "generations")[0], "trials")[0];
        assert_eq!(get_str(pair, "state"), Some(if harm { "refuted" } else { "accepted" }));
        if harm {
            let b = rows(&summary, "units")
                .iter()
                .find(|u| get_str(u, "main_path").unwrap().ends_with("b.cpp"))
                .unwrap();
            assert_eq!(rows(trial, "regressed"), std::slice::from_ref(b.get("observer").unwrap()));
            assert_eq!(get_str(control, "stop"), Some("rejected"));
            assert_eq!(summary.get("overlay"), Some(&Value::Null));
        } else {
            assert!(rows(trial, "regressed").is_empty());
            assert_eq!(get_str(control, "stop"), Some("published"));
            assert_eq!(get_u64(control, "judgments"), Some(2));
        }
    }
}

#[test]
fn wp550_rejected_retarget_can_keep_the_original_view_with_an_anchor() {
    let root = test_root("wp550-anchor");
    let summary = run_with_options(
        &root,
        "40",
        "#include \"shared.h\"\nint x(){return 1;}\nnamespace legacy { int spare(){return 4;} }\n",
        "",
        &[
            (
                "shared.h",
                "namespace legacy { inline int moving(){return 4;} }\nusing namespace legacy;\n",
            ),
            ("dep/anchor.h", "namespace legacy { int anchor(); }\n"),
            ("b.cpp", "#include \"shared.h\"\nint b(){return 1;}\n"),
            (
                "c.cpp",
                "#include \"dep/anchor.h\"\nnamespace acme { int pick(int); }\nint pick(int);\n#include \"shared.h\"\nint c(){return pick(1);}\n",
            ),
        ],
        &["--judged-control"],
    );
    let control = report(&summary).get("judged_control").unwrap();
    assert_eq!(get_str(control, "stop"), Some("published"));
    assert_eq!(get_u64(control, "judgments"), Some(3));
    assert!(rows(control, "units").iter().any(|u| get_str(u, "state") == Some("accepted")
        && rows(u, "deltas").iter().any(|d| get_str(d, "repair") == Some("namespace_anchor"))));
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
}

#[test]
fn wp550_wrap_remains_one_unit_and_a_pin_only_site_goes_to_withdrawal() {
    let wrap = test_root("wp550-wrap");
    let summary = run_with_options(
        &wrap,
        "40",
        "namespace acme { using S=int; }\nnamespace legacy { struct S { int v; int get() const { return v; } }; int other(){return 0;} }\nint main(){return legacy::other();}\n",
        "",
        &[],
        &["--judged-control"],
    );
    let control = report(&summary).get("judged_control").unwrap();
    let [unit] = rows(control, "units") else { panic!("{control:?}") };
    assert_eq!(get_str(&rows(unit, "deltas")[0], "repair"), Some("wrap"));
    assert_eq!(get_str(unit, "state"), Some("accepted"));
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
    assert!(
        fs::read_to_string(wrap.join("final.patch"))
            .unwrap()
            .contains("} namespace legacy {  struct S")
    );
    let root = test_root("wp550-pin");
    let summary = run_with_options(
        &root,
        "40",
        "namespace legacy { int f() { return 0; } }\n#define DISCARD_PASTE(...)\n#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)\nint main() { return XX(legacy::f()); }\nnamespace legacy { struct S {}; int other(S) { return 1; } }\n",
        "",
        &[],
        &["--judged-control", "--no-old-spelling-aliases"],
    );
    let control = report(&summary).get("judged_control").unwrap();
    assert!(rows(control, "units").is_empty());
    assert_eq!(get_str(control, "forward_stop"), Some("nothing_to_propose"));
    assert_eq!(get_u64(control, "judgments"), Some(2));
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
}

#[test]
fn wp550_follower_without_a_moving_subject_gets_its_original_spelling_judged() {
    let root = test_root("wp550-follower");
    let summary = run_with_options(
        &root,
        "10",
        "#include \"x.h\"\nusing namespace legacy;\nusing namespace sub;\n#include \"dep/other.h\"\n",
        "",
        &[
            (
                "x.h",
                "#include \"dep/d.h\"\nnamespace legacy { namespace sub { int f(){return 4;} } int g(){return 1;} }\n",
            ),
            ("dep/d.h", "namespace legacy { int dep(); }\n"),
            ("dep/other.h", "namespace legacy { namespace sub { int keep(); } }\n"),
        ],
        &["--judged-control"],
    );
    let ladder = report(&summary);
    let control = ladder.get("judged_control").unwrap();
    // Both qualified writes require the old opening before it is visible.
    // The original spelling parses. A separate finding still prevents the
    // move, so only the final, verified withdrawal can publish.
    assert_eq!(rows(control, "generations").len(), 2, "{control:?}");
    assert_eq!(get_u64(control, "judgments"), Some(4));
    let blame = rows(ladder, "blame");
    for b in &blame[..2] {
        let row = &rows(b, "refutations")[0];
        assert_eq!(get_str(row, "reason"), Some("diagnostic"));
        assert_eq!(get_u64(row.get("target").unwrap(), "lo"), Some(55));
    }
    assert_eq!(get_str(&rows(&blame[2], "refutations")[0], "reason"), Some("finding"));
    let trial = control.get("withdrawal_trial").unwrap();
    assert_eq!(trial.get("image"), control.get("control"));
    assert_ne!(trial.get("control"), control.get("control"));
    assert_eq!(rows(trial, "rejected_before").len(), 1);
    assert!(rows(trial, "rejected_after").is_empty());
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
}

#[test]
fn wp550_a_routed_use_cannot_append_the_destination_beside_a_retarget() {
    // A late old opening leaves the first directive unresolved. The use
    // of spare also asks for a pair on this directive in the same round.
    // Inspect the actual trials: withdrawal can hide the duplicate at exit.
    let root = test_root("wp550-retarget-pair");
    let summary = run_with_options(
        &root,
        "20",
        "namespace legacy { struct Bits { unsigned width; }; }\n\
         using namespace legacy;\n\
         int f(Bits b) { return b.width; }\n\
         namespace legacy { int spare(){return 2;} }\n\
         int g(){return spare();}\n",
        "stay legacy::spare\n",
        &[],
        &["--judged-control"],
    );
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let mut saw_retarget = false;
    for pass in rows(report(&summary), "blame") {
        let id = Digest::from_hex(get_str(pass, "overlay").unwrap()).unwrap();
        let image = Overlay::from_bytes(&store.read_object(Object::Overlay, &id).unwrap().unwrap())
            .unwrap();
        let Some(file) = image.files.iter().find(|f| f.path.ends_with(b"/m.cpp")) else {
            continue;
        };
        let bytes = store.read_blob(&file.post.content).unwrap().unwrap();
        let post = String::from_utf8(bytes).unwrap();
        assert!(post.matches("using namespace ::acme;").count() <= 1, "{post}");
        saw_retarget |= post.lines().any(|line| line == "using namespace ::acme;");
    }
    assert!(saw_retarget);
}

/// What each judgment of the first sweep compiled for this file, in order.
/// A withdrawal can publish a clean result after a trial wrote nonsense.
fn judged(root: &Path, summary: &Value, name: &str) -> Vec<String> {
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    rows(report(summary), "blame")
        .iter()
        .map(|pass| {
            let id = Digest::from_hex(get_str(pass, "overlay").unwrap()).unwrap();
            let image = store.read_object(Object::Overlay, &id).unwrap().unwrap();
            let image = Overlay::from_bytes(&image).unwrap();
            let Some(file) = image.files.iter().find(|f| f.path.ends_with(name.as_bytes())) else {
                return fs::read_to_string(root.join("src").join(name)).unwrap();
            };
            String::from_utf8(store.read_blob(&file.post.content).unwrap().unwrap()).unwrap()
        })
        .collect()
}

#[test]
fn wp550_a_retarget_replaces_the_companion_the_plan_already_wrote() {
    // One reader sees an old opening before the directive and one does not.
    // The plan writes the destination beside the directive, and the first
    // judgment rejects the original name in the reader without the opening.
    let root = test_root("wp550-planned-companion");
    let summary = run_with_options(
        &root,
        "20",
        "#include \"shared.h\"\nint m(Bits x) { return x.width; }\n",
        "stay legacy::late\n",
        &[
            (
                "shared.h",
                "namespace legacy { struct Bits { unsigned width; }; }\n\
                 using namespace legacy;\nnamespace legacy { int late(); }\n",
            ),
            ("dep/old.h", "namespace legacy { int spare(); }\n"),
            (
                "b.cpp",
                "#include \"dep/old.h\"\n#include \"shared.h\"\n\
                 int b(Bits x) { return x.width; }\n",
            ),
        ],
        &["--judged-control"],
    );
    let images = judged(&root, &summary, "shared.h");
    let lines: Vec<_> = images.iter().map(|text| text.lines().nth(1).unwrap()).collect();
    assert_eq!(
        lines,
        [
            "using namespace legacy; using namespace ::acme;",
            "using namespace ::acme;",
            "using namespace ::acme; namespace legacy { } using namespace ::legacy;",
        ]
    );
}

#[test]
fn wp550_a_routed_pair_waits_for_the_retarget_of_its_directive() {
    let root = test_root("wp550-routed-pair");
    let summary = run_with_options(
        &root,
        "20",
        "namespace legacy { struct Bits { unsigned width; }; }\nusing namespace legacy;\n\
         int f(Bits b) { return b.width; }\n#include \"dep/old.h\"\nint g(){return spare();}\n",
        "",
        &[("dep/old.h", "namespace legacy { int spare(); }\n")],
        &["--judged-control"],
    );
    let images = judged(&root, &summary, "m.cpp");
    assert!(images.iter().any(|t| t.contains("using namespace legacy; using namespace ::acme;")
        || t.contains("using namespace ::legacy; using namespace ::acme;")));
    for text in &images {
        assert!(text.matches("using namespace ::acme;").count() <= 1, "{text}");
    }
}
