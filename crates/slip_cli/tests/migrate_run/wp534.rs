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
    let counts = remaining.get("counts").unwrap();
    assert_eq!(get_u64(counts, "no_unique_preimage_site"), Some(3));
    let mut offsets = Vec::new();
    for row in rows(remaining, "refutations") {
        assert_eq!(get_str(row, "blame"), Some("unattributed"));
        assert_eq!(get_str(row, "cause"), Some("no_unique_preimage_site"));
        let point = &rows(row.get("evidence").unwrap(), "sites")[0];
        assert!(get_str(point, "path").unwrap().ends_with("/gen.inc"));
        offsets.push(get_u64(point, "lo").unwrap() as usize);
    }
    offsets.sort_unstable();
    assert_eq!(offsets, ["LLVMContext", "ID", "Body"].map(|s| generated.find(s).unwrap()));
}
