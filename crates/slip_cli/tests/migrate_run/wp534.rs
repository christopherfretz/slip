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
    for reverse in [false, true] {
        generated_names(reverse);
    }
}

fn generated_names(reverse: bool) {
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
    let result = wp438_judge::run_configured(
        &root,
        "18",
        &format!("#include \"extra.h\"\n{MAIN}"),
        POLICY,
        &[("extra.h", extra), ("def.h", &def), ("d.cpp", other), ("gen.inc", generated)],
        &["--site-ladders", "--rebuilt", root.join("src/gen.inc").to_str().unwrap()],
        |db| {
            if reverse {
                write_cdb(
                    db.parent().unwrap(),
                    oracle::oracle().as_command_word(),
                    &["d.cpp", "m.cpp"],
                );
            }
        },
    );
    let ladder = report(&result);
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert!(rows(&result, "frozen_observers").is_empty());
    assert!(rows(ladder, "pins").is_empty());
    assert_eq!(rows(ladder, "aliases").len(), 3);
    let passes = rows(ladder, "blame");
    assert_eq!(passes.len(), 5);
    let [chain] = rows(ladder, "provisional_advances") else {
        panic!("missing provisional reader")
    };
    assert_eq!(get_u64(chain, "count"), Some(1));
    let [step] = rows(chain, "steps") else { panic!() };
    assert_eq!(step.get("verify_round"), passes[3].get("verify_round"));
    assert_eq!(
        get_u64(step.get("site").unwrap(), "lo"),
        Some(generated.find("AttributeSet").unwrap() as u64)
    );
    assert!(rows(chain, "pending").is_empty());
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
    assert_eq!(passes.len(), 6);
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(4));
    assert_eq!(get_str(&result, "stop_reason"), Some("incomplete_verification"));
    assert_eq!(rows(ladder, "aliases").len(), 0);
    assert_eq!(rows(&result, "frozen_observers").len(), 1);
    let elements = rows(ladder, "elements");
    assert_eq!(get_str(&elements[0], "kind"), Some("directive_pair"));
    assert_eq!(get_str(&elements[0], "state"), Some("reverted"));
    assert_eq!(get_str(&elements[1], "state"), Some("accepted"));
    let remaining = &passes[3];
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
    // WP-537 adds the new nominee locally after restoring both openings.
    assert_eq!(passes.len(), 7);
    assert!(rows(ladder, "pins").is_empty());
    assert!(
        rows(ladder, "elements").iter().any(|e| get_str(e, "kind") == Some("directive_pair")
            && get_str(e, "state") == Some("accepted"))
    );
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
    let bad = unit(&result, "/third.cpp").get("observer").unwrap();
    assert_eq!(rows(wrong, "harmed_readers"), std::slice::from_ref(bad));
    let right = alias("First");
    assert_eq!(get_str(right, "state"), Some("accepted"));
    assert_eq!(get_u64(right, "reapplied"), Some(1));
    let [solo] = rows(&passes[3], "trial_elements") else { panic!() };
    assert_eq!(solo.get("element"), right.get("id"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("using ::acme::First;"));
    assert!(!patch.contains("using ::acme::Name;"));
    assert!(rows(&passes[6], "refutations").is_empty());
    assert_eq!(passes[6].get("overlay"), result.get("overlay"));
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
    // WP-521 already predicted Name in the first trial.
    assert_eq!(passes.len(), 7);
    for (pass, stage) in [(3, "accepted"), (4, "harm"), (5, "restored")] {
        assert_eq!(get_str(passes[pass].get("isolation").unwrap(), "stage"), Some(stage));
    }
    let imports: Vec<_> = rows(ladder, "elements")
        .iter()
        .filter(|e| get_str(e, "kind") == Some("old_spelling_alias"))
        .collect();
    let [first, name] = imports.as_slice() else { panic!("{imports:?}") };
    assert!(get_str(first, "text").unwrap().contains("using ::acme::First;"));
    assert_eq!(get_str(first, "state"), Some("accepted"));
    assert!(get_str(name, "text").unwrap().contains("using ::acme::Name;"));
    assert_eq!(get_str(name, "state"), Some("refuted"));
    assert_eq!(get_u64(name, "harmed"), Some(1));
    assert_eq!(rows(ladder, "pins").len(), 1);
    assert_eq!(rows(ladder, "aliases").len(), 1);
    assert!(rows(&passes[6], "refutations").is_empty());
    assert_eq!(passes[6].get("overlay"), result.get("overlay"));
    assert!(rows(&result, "frozen_observers").is_empty());
}

#[test]
fn wp534_same_nominee_at_equal_offsets_has_two_distinct_requesters() {
    // A bad import forces the two retargets into a shared isolated trial.
    // The generated reader remains rejected. Neither retarget owns the
    // other reader's diagnostic, even at the same offset and content key.
    let root = test_root("wp534-two-directives");
    let header = "struct Base {}; struct Child : Base {};\n\
                  namespace legacy { inline int anchor(){return 4;} }\n\
                  #ifdef THIRD\nnamespace acme { constexpr int Name0(Child){return 2;} }\n#endif\n\
                  namespace legacy { inline int Name0(int){return 1;} }\n\
                  namespace legacy { inline int Name1(int){return 1;} }\n";
    let generated = "int value0=legacy::Name0(42);\nint value1=legacy::Name1(42);\n";
    let third = "#define THIRD\n#include \"def.h\"\nusing namespace legacy;\n\
                 constexpr int Name0(Base){return 1;}\nconstexpr int v0=Name0(Child{});\n\
                 static_assert(v0==1);\n";
    let first = "namespace legacy { inline int moving0(){return 4;} }\n\
                 using namespace legacy;\nint x0(){return moving0();}\n";
    let result = run_with_options(
        &root,
        "20",
        "#include \"def.h\"\n#include \"gen.inc\"\nnamespace legacy {int spare;}\n",
        "stay legacy::anchor\n",
        &[
            ("def.h", header),
            ("gen.inc", generated),
            ("third.cpp", third),
            ("d.cpp", first),
            ("e.cpp", &first.replace('0', "1")),
        ],
        &["--site-ladders", "--rebuilt", root.join("src/gen.inc").to_str().unwrap()],
    );
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    let ladder = report(&result);
    let isolated = &rows(ladder, "blame")[3];
    assert_eq!(get_str(isolated.get("isolation").unwrap(), "stage"), Some("accepted"));
    assert_eq!(rows(isolated, "trial_elements").len(), 2);
    for name in ["/d.cpp", "/e.cpp"] {
        let reader = unit(&result, name).get("observer").unwrap();
        let (vote, retarget) = rows(isolated, "trial_elements")
            .iter()
            .find_map(|v| {
                let element = &rows(ladder, "elements")[get_u64(v, "element")? as usize];
                get_str(element.get("origin")?, "path")?.ends_with(name).then_some((v, element))
            })
            .unwrap();
        assert_eq!(get_str(retarget, "kind"), Some("directive_retarget"));
        assert_eq!(rows(retarget, "readers"), std::slice::from_ref(reader));
        assert_eq!(rows(retarget, "helped_readers"), std::slice::from_ref(reader));
        assert_eq!(get_u64(vote, "helped"), Some(1));
        assert_eq!(get_u64(vote, "harmed"), Some(0));
    }
}

#[test]
fn wp534_mixed_progress_bisects_twenty_six_imports_and_refutes_only_the_overload() {
    use std::fmt::Write as _;
    let root = test_root("wp534-mixed-progress");
    let mut def = String::from(
        "struct Base {}; struct Child : Base {};\n\
         namespace acme { constexpr int Name(Child){return 2;} }\n\
         namespace legacy { inline int Name(int){return 1;} }\n\
         namespace legacy { inline int anchor(){return 4;} }\n",
    );
    for i in 0..25 {
        writeln!(def, "namespace legacy {{ struct T{i} {{ int i; }}; }}").unwrap();
    }
    // T24 is predicted because the parser stops at T23. One unproven
    // sibling used to turn all 25 useful components into singleton trials.
    let mut uses = String::new();
    for i in 0..23 {
        writeln!(uses, "legacy::T{i} value{i};").unwrap();
    }
    uses.push_str("int l=legacy::Name(42);\nint number=legacy::T23{sizeof(legacy::T24)}.i;\n");
    let check = "constexpr int Name(Base){return 1;}\nconstexpr int v=Name(Child{});\nstatic_assert(v==1);\n";
    let third = format!("#include \"def.h\"\nusing namespace legacy;\n{check}");
    let summary = run_with_options(
        &root,
        "20",
        &format!("{MAIN}{check}"),
        "stay legacy::anchor\n",
        &[("def.h", &def), ("third.cpp", &third), ("gen.inc", &uses)],
        &["--site-ladders", "--rebuilt", root.join("src/gen.inc").to_str().unwrap()],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let ladder = report(&summary);
    let passes = rows(ladder, "blame");
    let halves = rows(passes[1].get("isolation").unwrap(), "queued");
    assert_eq!(halves.iter().map(|h| h.as_array().unwrap().len()).collect::<Vec<_>>(), [13, 13]);
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(14));
    assert_eq!(passes.len(), 18);
    assert_eq!(get_u64(&summary, "pins_added"), Some(1));
    assert_eq!(get_u64(&summary, "alias_count"), Some(25));
    // The predicted T24 is carried through the pin replan. It never
    // became a diagnostic and cannot start a second import trial there.
    let imports: Vec<_> = rows(ladder, "elements")
        .iter()
        .filter(|e| get_str(e, "kind") == Some("old_spelling_alias"))
        .collect();
    assert_eq!(imports.len(), 26);
    let predicted = imports
        .iter()
        .find(|e| get_str(e, "text").unwrap().contains("using ::acme::T24;"))
        .unwrap();
    assert_eq!(get_str(predicted, "state"), Some("accepted"));
    let [pin] = rows(&passes[17], "trial_elements") else { panic!() };
    assert_eq!(
        get_str(&rows(ladder, "elements")[get_u64(pin, "element").unwrap() as usize], "kind"),
        Some("hard_pin")
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    for i in 0..25 {
        assert!(patch.contains(&format!("using ::acme::T{i};")));
    }
    assert!(!patch.contains("using ::acme::Name;"));
    assert_eq!(get_str(&rows(ladder, "elements")[23], "state"), Some("refuted"));
}
