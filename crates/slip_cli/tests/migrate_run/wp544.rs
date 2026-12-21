//! Each checkpoint describes the reads of this particular image, including
//! readers that did not request the change.
use super::wp438_judge::run_configured;
use super::wp463_ladders::{report, rows};
use super::*;

fn checkpoint(root: &Path, pass: &Value) -> Value {
    let round = get_u64(pass, "verify_round").unwrap();
    let file = root.join(format!("rounds/site-ladders-{round}.json"));
    let doc = json::parse(&fs::read(file).unwrap()).unwrap();
    assert_eq!(get_u64(&doc, "verify_round"), Some(round));
    doc.get("input_changes").unwrap().clone()
}

fn reader<'a>(doc: &'a Value, result: &Value, suffix: &str) -> &'a Value {
    let unit = rows(result, "units")
        .iter()
        .find(|u| get_str(u, "main_path").unwrap().ends_with(suffix))
        .unwrap();
    rows(doc, "readers").iter().find(|r| r.get("reader") == unit.get("observer")).unwrap()
}

fn has(doc: &Value, row: &Value, field: &str, suffix: &str) -> bool {
    rows(row, field).iter().any(|i| {
        let path = &rows(doc, "paths")[i.as_u64().unwrap() as usize];
        path.as_str().unwrap().ends_with(suffix)
    })
}

fn alias(root: &Path, record: bool, stay: bool) -> Value {
    let header = "namespace acme { int Name(double); }\n\
                  namespace legacy { inline int Name(int){return 1;} }\n\
                  namespace legacy { inline int other(){return 4;} }\n\
                  namespace legacy { int extra(); }\n\
                  #define USE(acme) legacy::Name(42)\n";
    // Only m.cpp invokes the macro. The other reader sees a new overload
    // in a transitive include and becomes ambiguous only in the trial.
    let other = "#include \"transitive.h\"\nint Name(double); using namespace legacy; int result=Name(0.4);\n";
    let dir = root.join("rounds");
    let options = if record {
        vec!["--site-ladders", "--rounds-dir", dir.to_str().unwrap()]
    } else {
        vec!["--site-ladders"]
    };
    run_configured(
        root,
        "10",
        "#include \"def.h\"\nint value=USE(arg);\n",
        if stay { "stay legacy::other\n" } else { "" },
        &[
            ("def.h", header),
            (
                "transitive.h",
                "#if __has_include(\"missing.h\")\n#error absent\n#endif\n#include \"def.h\"\n",
            ),
            ("third.cpp", other),
            ("alone.cpp", "int alone();\n"),
        ],
        &options,
        |_| {},
    )
}

#[test]
fn wp544_include_only_reader_suspects_alias_but_nonreader_does_not() {
    let root = test_root("wp544-include");
    let result = alias(&root, true, true);
    let passes = rows(report(&result), "blame");
    let first = checkpoint(&root, &passes[0]);
    assert_eq!(first.get("control_round"), Some(&Value::Null));
    assert!(rows(&first, "trials").is_empty());
    let trial = checkpoint(&root, &passes[1]);
    assert_eq!(trial.get("control_round"), passes[0].get("verify_round"));
    let alias = rows(&trial, "trials")
        .iter()
        .find(|e| get_str(e, "kind") == Some("old_spelling_alias"))
        .unwrap();
    assert!(has(&trial, alias, "files", "/def.h"));
    let other = reader(&trial, &result, "/third.cpp");
    assert_eq!(get_str(other, "change"), Some("regressed"));
    assert!(has(&trial, other, "inputs", "/transitive.h"));
    assert!(has(&trial, other, "inputs", "/def.h"));
    assert!(has(&trial, other, "missed", "/missing.h"));
    assert!(!has(&trial, other, "inputs", "/missing.h"));
    assert_eq!(rows(other, "suspects"), std::slice::from_ref(alias.get("trial").unwrap()));
    let alone = reader(&trial, &result, "/alone.cpp");
    assert_eq!(get_str(alone, "change"), Some("same"));
    assert!(alone.get("suspects").is_none());
    assert!(!has(&trial, alone, "inputs", "/def.h"));
    assert_eq!(get_str(reader(&trial, &result, "/m.cpp"), "change"), Some("improved"));
    assert_eq!(get_u64(&trial, "single_suspect"), Some(1));
    assert_eq!(get_u64(&trial, "largest_suspect_set"), Some(1));
    assert_eq!(get_u64(&trial, "regression_without_difference"), Some(0));
    assert!(rows(&trial, "created_files").is_empty());
    let repair = checkpoint(&root, passes.last().unwrap());
    let [pin] = rows(&repair, "trials") else { panic!("{repair:?}") };
    assert_eq!(get_str(pin, "kind"), Some("hard_pin"));
    assert!(has(&repair, pin, "files", "/def.h"));
    assert_eq!(get_str(reader(&repair, &result, "/third.cpp"), "change"), Some("improved"));
}

#[test]
fn wp544_evidence_switch_preserves_patch_verdicts_and_judgments() {
    let root = test_root("wp544-parity");
    let off = alias(&root, false, false);
    let patch = fs::read(root.join("final.patch")).unwrap();
    assert!(!root.join("rounds").exists());
    fs::rename(root.join("store"), root.join("off-store")).unwrap();
    let on = alias(&root, true, false);
    assert_eq!(patch, fs::read(root.join("final.patch")).unwrap());
    for key in ["stop_reason", "judge_rounds", "overlay", "units"] {
        assert_eq!(off.get(key).unwrap(), on.get(key).unwrap(), "{key}");
    }
    assert_eq!(rows(report(&off), "blame"), rows(report(&on), "blame"));
    let passes = rows(report(&on), "blame");
    // Without the policy stay the first image also loses the directive's
    // nominee. Rolling back the alias and then stripping the namespace
    // anchor each regress a different reader. Both reversals have owners.
    for (index, suffix, kind) in
        [(2, "/m.cpp", "old_spelling_alias"), (3, "/third.cpp", "namespace_anchor")]
    {
        let doc = checkpoint(&root, &passes[index]);
        let regressed = reader(&doc, &on, suffix);
        assert_eq!(get_str(regressed, "change"), Some("regressed"));
        let [suspect] = rows(regressed, "suspects") else { panic!("{doc:?}") };
        let undo = &rows(&doc, "trials")[suspect.as_u64().unwrap() as usize];
        assert_eq!(get_str(undo, "kind"), Some(kind));
        assert_eq!(undo.get("undo"), Some(&Value::Bool(true)));
    }
    let pre = Store::open(&root.join("off-store"), Access::Shared).unwrap();
    let post = Store::open(&root.join("store"), Access::Shared).unwrap();
    let plan = Digest::from_hex(get_str(&on, "plan").unwrap()).unwrap();
    let mut comparisons = 0;
    for pass in passes {
        let doc = checkpoint(&root, pass);
        let round = get_u64(pass, "verify_round").unwrap();
        assert_eq!(rows(&doc, "readers").len(), 3);
        for reader in rows(&doc, "readers") {
            let observer = Digest::from_hex(get_str(reader, "reader").unwrap()).unwrap();
            let read =
                |store: &Store| store.read_shard(&plan, Phase::Verify, round, &observer).unwrap();
            let first = read(&pre);
            let second = read(&post);
            assert_eq!(first, second, "verify shard changed at {round} for {observer}");
            comparisons += usize::from(first.is_some());
        }
    }
    assert!(comparisons >= 6);
}

#[test]
fn wp544_stopped_parse_reports_misses_and_recheck_reports_withdrawn_file() {
    let root = test_root("wp544-stopped");
    let dir = root.join("rounds");
    let result = run_configured(
        &root,
        "4",
        "namespace legacy { int f(int) { return 2; } }\n\
         namespace legacy { int spare() { return 4; } }\n\
         #include \"dep/d.h\"\n",
        "",
        &[(
            "dep/d.h",
            "#if __has_include(\"absent.h\")\n#error unexpected\n#endif\nint a = legacy::f(1);\n",
        )],
        &["--site-ladders", "--rounds-dir", dir.to_str().unwrap()],
        |db| {
            let command = fs::read_to_string(db).unwrap();
            fs::write(db, command.replace("\"-c\"", "\"-Wfatal-errors\", \"-c\"")).unwrap();
        },
    );
    let [first, retry, recheck] = rows(report(&result), "blame") else {
        panic!("expected a retry and withdrawal")
    };
    for pass in [first, retry] {
        let doc = checkpoint(&root, pass);
        let reader = &rows(&doc, "readers")[0];
        assert_eq!(reader.get("accepted"), Some(&Value::Bool(false)));
        assert_eq!(reader.get("has_verdict"), Some(&Value::Bool(false)));
        assert!(has(&doc, reader, "inputs", "/dep/d.h"));
        assert!(has(&doc, reader, "missed", "/dep/absent.h"));
    }
    let doc = checkpoint(&root, recheck);
    let [trial] = rows(&doc, "trials") else { panic!("{doc:?}") };
    assert_eq!(get_str(trial, "kind"), Some("withdrawal"));
    assert!(has(&doc, trial, "files", "/m.cpp"));
    assert_eq!(get_str(&rows(&doc, "readers")[0], "change"), Some("improved"));
}

#[test]
fn wp544_pair_records_the_directive_file_instead_of_the_rebuilt_requests() {
    let root = test_root("wp544-pair");
    let dir = root.join("rounds");
    let generated = root.join("src/gen.inc");
    let header = "namespace acme { int x; }\n\
                  namespace legacy { int spare(){return 2;} }\n\
                  namespace legacy { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }\n";
    let result = run_configured(
        &root,
        "10",
        "#include \"def.h\"\nusing namespace legacy;\n#include \"gen.inc\"\nusing namespace acme;\n",
        "stay legacy::spare\n",
        &[
            ("def.h", header),
            ("gen.inc", "static A g(C &c) { return A(); }\nB sub::f(C &c) { A a; return B(); }\n"),
            ("b.cpp", "#include \"def.h\"\n"),
        ],
        &[
            "--site-ladders",
            "--rounds-dir",
            dir.to_str().unwrap(),
            "--rebuilt",
            generated.to_str().unwrap(),
        ],
        |_| {},
    );
    let doc = checkpoint(&root, &rows(report(&result), "blame")[1]);
    let [pair] = rows(&doc, "trials") else { panic!("{doc:?}") };
    assert_eq!(get_str(pair, "kind"), Some("directive_pair"));
    assert_eq!(rows(pair, "files").len(), 1);
    assert!(has(&doc, pair, "files", "/m.cpp"));
    assert!(has(&doc, reader(&doc, &result, "/m.cpp"), "inputs", "/gen.inc"));
    assert!(!has(&doc, reader(&doc, &result, "/b.cpp"), "inputs", "/m.cpp"));
}

#[test]
fn wp544_wrap_halves_are_one_trial_and_one_file() {
    let root = test_root("wp544-wrap");
    let dir = root.join("rounds");
    let result = run_configured(
        &root,
        "3",
        "namespace acme { using S=int; }\n\
         namespace legacy { struct S { int v; int get() const { return v; } }; int other(){return 0;} }\n\
         int main(){return legacy::other();}\n",
        "",
        &[],
        &["--site-ladders", "--rounds-dir", dir.to_str().unwrap()],
        |_| {},
    );
    let doc = checkpoint(&root, &rows(report(&result), "blame")[1]);
    let [wrap] = rows(&doc, "trials") else { panic!("{doc:?}") };
    assert_eq!(get_str(wrap, "kind"), Some("wrap"));
    assert_eq!(rows(wrap, "files").len(), 1);
    assert!(has(&doc, wrap, "files", "/m.cpp"));
}
