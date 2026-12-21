//! One error in generated text can hide the next. The second reader of
//! extra.h forces the alias through rollback and an isolated comparison.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const SPLIT: &str = "namespace legacy { namespace Intrinsic { inline int old(){return 1;} } }\n\
                     namespace legacy { namespace Intrinsic { inline int moved(){return 3;} } }\n";
const MAIN: &str = "#include \"def.h\"\nusing namespace legacy;\n#include \"gen.inc\"\n";
const POLICY: &str = "stay legacy::Intrinsic::old\n";

#[test]
fn wp534_generated_names_surface_in_turn_and_publish_three_aliases() {
    let root = test_root("wp534-generated");
    let generated = "int z=Intrinsic::old();\n\
                     using Result=decltype((legacy::StringLiteral{},AttributeSet{},Attribute{}));\n";
    let def = format!(
        "namespace legacy {{ struct AttributeSet {{}}; }}\n\
                       namespace legacy {{ struct Attribute {{}}; }}\n\
                       namespace legacy {{ struct Other {{}}; }}\n{SPLIT}"
    );
    let extra =
        "namespace legacy { struct StringLiteral {}; }\nnamespace legacy { struct Spare {}; }\n";
    let other = "#include \"extra.h\"\nusing namespace legacy;\nSpare y;\n";
    let result = run_with_options(
        &root,
        "18",
        &format!("#include \"extra.h\"\n{MAIN}"),
        POLICY,
        &[("extra.h", extra), ("def.h", &def), ("d.cpp", other), ("gen.inc", generated)],
        &["--site-ladders", "--rebuilt", root.join("src/gen.inc").to_str().unwrap()],
    );
    let ladder = report(&result);
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert!(rows(&result, "frozen_observers").is_empty());
    assert!(rows(ladder, "pins").is_empty());
    assert_eq!(rows(ladder, "aliases").len(), 3);
    let passes = rows(ladder, "blame");
    assert_eq!(passes.len(), 5);
    let trial = &passes[3];
    assert_eq!(get_str(trial.get("isolation").unwrap(), "stage"), Some("accepted"));
    assert_eq!(rows(trial.get("isolation").unwrap(), "added_evidence").len(), 1);
    let vote = &rows(trial, "trial_elements")[0];
    assert_eq!(get_u64(vote, "helped"), Some(1));
    assert_eq!(get_u64(vote, "harmed"), Some(0));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    // WP-521 widens both masked names from the first request in this stack.
    for (token, name, widened) in [
        ("legacy::StringLiteral", "StringLiteral", false),
        ("AttributeSet", "AttributeSet", true),
        ("Attribute{}", "Attribute", true),
    ] {
        let offset = generated.find(token).unwrap() as u64;
        let repair =
            rows(ladder, "repairs").iter().find(|r| get_u64(r, "lo") == Some(offset)).unwrap();
        assert_eq!(repair.get("verify_round"), passes[0].get("verify_round"));
        assert_eq!(repair.get("widened_from").is_some(), widened);
        assert_eq!(get_str(repair, "kind"), Some("old_spelling_alias"));
        assert_eq!(patch.matches(&format!("using ::acme::{name};")).count(), 1);
    }
    assert!(!patch.contains("+++ gen.inc"));
    assert!(rows(&passes[4], "refutations").is_empty());
    assert_eq!(passes[4].get("overlay"), result.get("overlay"));
    wp343_compile_image(
        "wp534",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "d.cpp"],
        &patch,
    );
}

#[test]
fn wp534_out_of_line_definition_reports_the_unrouted_parameters_and_body() {
    // Kiln WP-5497. Only the return type has a file-scope route. The
    // parameter types and body are looked up after the declarator-id.
    let root = test_root("wp534-unplaced");
    let generated = "int z=Intrinsic::old();\n\
                     AttributeList Intrinsic::getAttributes(LLVMContext &C, ID id) { Body x; return {}; }\n";
    let def = format!(
        "namespace legacy {{ struct LLVMContext {{}}; }}\n\
                       namespace legacy {{ struct AttributeList {{}}; }}\n\
                       namespace legacy {{ struct Body {{}}; }}\n\
                       namespace legacy {{ namespace Intrinsic {{ using ID=int; AttributeList getAttributes(LLVMContext &C,ID id); }} }}\n{SPLIT}"
    );
    let result = run_with_options(
        &root,
        "10",
        MAIN,
        POLICY,
        &[("def.h", &def), ("gen.inc", generated)],
        &["--site-ladders", "--rebuilt", root.join("src/gen.inc").to_str().unwrap()],
    );
    let ladder = report(&result);
    let passes = rows(ladder, "blame");
    assert_eq!(passes.len(), 4);
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(2));
    assert_eq!(get_str(&result, "stop_reason"), Some("incomplete_verification"));
    assert_eq!(rows(ladder, "aliases").len(), 0);
    assert_eq!(rows(&result, "frozen_observers").len(), 1);
    assert_eq!(get_str(&rows(ladder, "elements")[0], "state"), Some("accepted"));
    let remaining = &passes[1];
    assert_eq!(remaining.get("unattributed_only"), Some(&Value::Bool(true)));
    let counts = remaining.get("unattributed_by_cause").unwrap();
    let absent = counts.get("no_unique_preimage_site").unwrap();
    assert_eq!(get_u64(absent, "count"), Some(3));
    assert_eq!(rows(absent, "rows"), [Value::Int(0), Value::Int(1), Value::Int(2)]);
    let mut offsets = Vec::new();
    for row in rows(remaining, "refutations") {
        assert_eq!(get_str(row, "blame"), Some("unattributed"));
        let point = &rows(row.get("evidence").unwrap(), "sites")[0];
        assert!(get_str(point, "path").unwrap().ends_with("/gen.inc"));
        offsets.push(get_u64(point, "lo").unwrap() as usize);
    }
    offsets.sort_unstable();
    assert_eq!(offsets, ["LLVMContext", "ID", "Body"].map(|s| generated.find(s).unwrap()));
}

#[test]
fn wp534_ambiguous_alias_loses_while_the_other_alias_is_kept() {
    // Both readers already reject. Importing Name can clear the generated
    // call but makes a different call ambiguous. Rolling back exposes
    // First again. Each request gets at most one isolated retry.
    let root = test_root("wp534-ambiguity");
    let header = "namespace acme { int Name(double); }\n\
                  namespace legacy { inline int Name(int){return 1;} }\n\
                  namespace legacy { inline int other(){return 4;} }\n\
                  namespace legacy { struct First {}; }\n";
    let other = "#include \"def.h\"\nint Name(double); using namespace legacy; int result=Name(0.4);\n#include \"err.inc\"\n";
    let result = run_with_options(
        &root,
        "12",
        &format!("{MAIN}using namespace acme;\n"),
        "",
        &[
            ("def.h", header),
            ("gen.inc", "int value=Name(42);\n"),
            ("third.cpp", other),
            ("err.inc", "legacy::First obj;\n"),
        ],
        &[
            "--site-ladders",
            "--rebuilt",
            root.join("src/gen.inc").to_str().unwrap(),
            "--rebuilt",
            root.join("src/err.inc").to_str().unwrap(),
        ],
    );
    let ladder = report(&result);
    let passes = rows(ladder, "blame");
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    // Both original directives need openings on the rollback. The
    // first pin loses that context and is offered again on the new map.
    assert_eq!(passes.len(), 6);
    assert_eq!(get_str(passes[2].get("isolation").unwrap(), "stage"), Some("control"));
    let call = rows(&passes[1], "refutations")
        .iter()
        .find(|r| {
            let target = r.get("target").unwrap();
            get_str(target, "path").is_some_and(|path| path.ends_with("/third.cpp"))
                && get_u64(target, "lo") == Some(other.find("Name(0.4)").unwrap() as u64)
        })
        .unwrap();
    assert!(get_str(call.get("evidence").unwrap(), "message").unwrap().contains("ambiguous"));
    assert!(rows(&passes[1], "newly_rejected").is_empty());
    let elements = rows(ladder, "elements");
    let alias = |name: &str| {
        let text = format!(" namespace legacy {{ using ::acme::{name}; }} ");
        let found: Vec<_> = elements.iter().filter(|e| get_str(e, "text") == Some(&text)).collect();
        assert_eq!(found.len(), 1);
        found[0]
    };
    let wrong = alias("Name");
    assert_eq!(get_str(wrong, "state"), Some("refuted"));
    assert!(!rows(wrong, "harmed_readers").is_empty());
    let right = alias("First");
    assert_eq!(get_str(right, "state"), Some("accepted"));
    assert_eq!(get_u64(right, "reapplied"), Some(1));
    let [solo] = rows(&passes[3], "trial_elements") else { panic!() };
    assert_eq!(solo.get("element"), right.get("id"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("using ::acme::First;"));
    assert!(!patch.contains("using ::acme::Name;"));
    assert!(rows(&passes[5], "refutations").is_empty());
    assert_eq!(passes[5].get("overlay"), result.get("overlay"));
    wp343_compile_image(
        "wp534-ambiguity",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "third.cpp"],
        &patch,
    );
}

#[test]
fn wp534_unmasking_the_call_again_after_rollback_stops_at_the_pin() {
    // First hides the qualified call. On rollback both directive changes
    // leave the image. The next isolated First trial exposes Name again.
    let root = test_root("wp534-unmask");
    let header = "namespace acme { int Name(double); }\n\
                  namespace legacy { inline int Name(int){return 1;} }\n\
                  namespace legacy { inline int other(){return 4;} }\n\
                  namespace legacy { struct First {}; }\n";
    let other =
        "#include \"def.h\"\nint Name(double); using namespace legacy; int result=Name(0.4);\n";
    let generated = "using R=decltype((legacy::First{},legacy::Name(42)));\n";
    let result = run_with_options(
        &root,
        "12",
        &format!("{MAIN}using namespace acme;\n"),
        "",
        &[("def.h", header), ("gen.inc", generated), ("third.cpp", other)],
        &["--site-ladders", "--rebuilt", root.join("src/gen.inc").to_str().unwrap()],
    );
    let ladder = report(&result);
    let passes = rows(ladder, "blame");
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert_eq!(passes.len(), 6);
    let missing = |pass: usize, spelling: &str| {
        rows(&passes[pass], "refutations").iter().any(|r| {
            let site = r.get("target").unwrap();
            get_str(site, "path").is_some_and(|p| p.ends_with("/gen.inc"))
                && get_u64(site, "lo") == Some(generated.find(spelling).unwrap() as u64)
        })
    };
    for pass in [0, 2] {
        assert!(missing(pass, "legacy::First"));
        assert!(missing(pass + 1, "legacy::Name"));
    }
    let attempts: Vec<_> = rows(ladder, "elements")
        .iter()
        .filter(|e| get_str(e, "text").is_some_and(|s| s.contains("using ::acme::Name;")))
        .collect();
    let [parked, wrong] = attempts.as_slice() else { panic!("{attempts:?}") };
    assert_eq!(get_str(parked, "state"), Some("withdrawn"));
    assert_eq!(get_str(wrong, "state"), Some("refuted"));
    let report = ladder.get("withdrawal").unwrap();
    let [event] = rows(report, "events") else { panic!("{report:?}") };
    assert_eq!(get_str(event, "cause"), Some("missing_parent"));
    assert_eq!(event.get("element"), parked.get("id"));
    assert_eq!(event.get("verify_round"), passes[1].get("verify_round"));
    assert!(!rows(event, "parents").is_empty());
    assert!(!rows(event, "readers").is_empty());
    assert_eq!(rows(event, "readers"), rows(report, "readers"));
    assert_eq!(rows(ladder, "pins").len(), 1);
    assert_eq!(rows(ladder, "aliases").len(), 1);
    assert!(rows(&passes[5], "refutations").is_empty());
    assert_eq!(passes[5].get("overlay"), result.get("overlay"));
    assert!(rows(&result, "frozen_observers").is_empty());
}
