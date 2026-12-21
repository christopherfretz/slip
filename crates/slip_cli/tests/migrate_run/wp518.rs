//! Empty openings and the last visible declaration at a using-directive.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const SHARED: &str =
    "namespace legacy { inline int moving(){return 4;} }\nusing namespace legacy;\n";
const LATER: &str = "namespace legacy { inline int unrelated(){return 2;} }\n";
const DEP: &str = "namespace legacy { int anchor(); }\n";
const EXTRA: &str = "namespace legacy { int spare(){return 4;} }\n";
const THIRD: &str = "#include \"dep/anchor.h\"\nnamespace acme { int pick(int); }\nint pick(int);\n#include \"shared.h\"\nint c(){return pick(1);}\n";
const MAIN: &str = "#include \"shared.h\"\nint x(){return moving();}\n";
const SECOND: &str = "#include \"shared.h\"\nint b(){return moving();}\n";

fn trial<'a>(report: &'a Value, kind: &str) -> &'a Value {
    let mut elements = rows(report, "elements").iter().filter(|e| get_str(e, "kind") == Some(kind));
    let one = elements.next().unwrap_or_else(|| panic!("missing {kind} in {report:?}"));
    assert!(elements.next().is_none());
    one
}

fn published(root: &Path, summary: &Value, pins: u64) -> String {
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(summary, "pins_added"), Some(pins));
    assert!(rows(summary, "frozen_observers").is_empty());
    let ladder = report(summary);
    assert!(rows(ladder.get("withdrawal").unwrap(), "events").is_empty());
    assert_eq!(get_str(trial(ladder, "directive_retarget"), "state"), Some("reverted"));
    let last = rows(ladder, "blame").last().unwrap();
    assert_eq!(last.get("overlay"), summary.get("overlay"));
    assert!(rows(last, "refutations").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    wp343_compile_image(
        "wp518",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp", "c.cpp"],
        &patch,
    );
    patch
}

#[test]
fn wp518_nested_and_inline_reopen_the_full_path() {
    for inline in ["", "inline "] {
        let root = test_root("wp518-nested");
        let nested = |src: &str| {
            src.replace("legacy {", &format!("legacy {{ {inline}namespace detail {{"))
                .replace(" }\n", " } }\n")
                .replace("namespace legacy;", "namespace legacy::detail;")
        };
        let third = THIRD.replace(
            "namespace acme { int pick(int); }",
            &format!("namespace acme {{ {inline}namespace detail {{ int pick(int); }} }}"),
        );
        let result = run_with_options(
            &root,
            "8",
            &format!("{}{EXTRA}", MAIN.replace("moving()", "1")),
            "",
            &[
                ("dep/anchor.h", &nested(DEP)),
                ("shared.h", &nested(SHARED)),
                ("b.cpp", &SECOND.replace("moving()", "1")),
                ("c.cpp", &third),
            ],
            &["--site-ladders"],
        );
        let patch = published(&root, &result, 0);
        let [anchor] = rows(&result, "namespace_anchor_residue") else { panic!("{patch}") };
        assert_eq!(get_str(anchor, "namespace"), Some("legacy::detail"));
        assert_eq!(rows(anchor, "created").len(), 2);
        assert!(patch.contains(&format!("+namespace legacy {{ {inline}namespace detail {{}} }} using namespace legacy::detail;")),"{patch}");
    }
}

#[test]
fn wp518_rebuilt_use_shares_the_alias_opening() {
    let root = test_root("wp518-use");
    let generated = root.join("src/gen.inc");
    let result = run_with_options(
        &root,
        "8",
        &format!("#include \"shared.h\"\n#include \"gen.inc\"\n{EXTRA}"),
        "",
        &[
            ("dep/anchor.h", DEP),
            ("shared.h", SHARED),
            ("b.cpp", SECOND),
            ("c.cpp", THIRD),
            ("gen.inc", "int x(){return moving();}\n"),
        ],
        &["--site-ladders", "--rebuilt", generated.to_str().unwrap()],
    );
    let patch = published(&root, &result, 0);
    let [anchor] = rows(&result, "namespace_anchor_residue") else { panic!("{patch}") };
    let [alias] = rows(report(&result), "aliases") else { panic!("{patch}") };
    assert_eq!(anchor.get("insertion"), alias.get("insertion"));
    assert_eq!(patch.matches("namespace legacy { using ::acme::moving; }").count(), 1);
    assert!(!patch.contains("namespace legacy {}") && !patch.contains("+++ gen.inc"));
}

fn pin(reason: &str) {
    let root = test_root("wp518-pin");
    let (mut shared, mut dep, mut main, mut second, mut third) =
        (SHARED.to_owned(), DEP.to_owned(), MAIN.to_owned(), SECOND.to_owned(), THIRD.to_owned());
    let mut options = vec!["--site-ladders"];
    match reason {
        "disabled" => options.push("--no-namespace-anchors"),
        "block_scope" => {
            shared = shared.replace(
                "using namespace legacy;",
                "inline int test(){using namespace legacy; return pick(1);}",
            );
            for src in [&mut main, &mut second] {
                *src = format!("int pick(int);\n{}", src.replace("moving()", "test()"));
            }
        }
        "namespace" => {
            shared = shared
                .replace("using namespace legacy;", "namespace outer { using namespace legacy; }");
            let enclose = |src: &str| {
                let (prefix, function) = src.trim_end().rsplit_once('\n').unwrap();
                format!("{prefix}\nnamespace outer {{ {function} }}\n")
            };
            main = enclose(&main);
            second = enclose(&second);
            third = enclose(&third);
        }
        "linkage" => {
            shared = shared
                .replace("using namespace legacy;", r#"extern "C++" { using namespace legacy; }"#);
        }
        "different_openings" => {
            // Both paths have an inline component, so both readers agree
            // the directive cannot be guarded. They disagree on detail.
            shared = "#ifdef MAKE_INLINE\n\
                namespace legacy { inline namespace v1 { inline namespace detail { inline int moving(){return 4;} } } }\n\
                #else\n\
                namespace legacy { inline namespace v1 { namespace detail { inline int moving(){return 4;} } } }\n\
                #endif\nusing namespace legacy::v1::detail;\n".into();
            // Kiln omits inline parents from diagnostic names. The nested
            // v1 gives both requesters an acme::v1::detail retarget to try.
            let destination = "namespace acme { inline namespace v1 { namespace v1 { namespace detail {int keep();} } } }\n";
            main = format!("{destination}{}", MAIN.replace("moving()", "1"));
            second =
                format!("{destination}#define MAKE_INLINE\n{}", SECOND.replace("moving()", "1"));
            dep =
                "namespace legacy { inline namespace v1 { namespace detail { int anchor(); } } }\n"
                    .into();
            third = THIRD.replace(
                "namespace acme { int pick(int); }",
                "namespace acme { inline namespace v1 { namespace detail { int pick(int); } } }",
            );
        }
        "refuted" => {
            // The third reader spells the nominee through an alias of
            // legacy. Reopening that alias is invalid in this reader.
            shared=shared.replace("using namespace legacy;","#ifdef TEST_ALIAS\n#define legacy alt\n#endif\nusing namespace legacy;\n#ifdef TEST_ALIAS\n#undef legacy\n#endif");
            dep.push_str("namespace alt=legacy;\n");
            third.insert_str(0, "#define TEST_ALIAS\n");
        }
        _ => unreachable!(),
    }
    shared.push_str(LATER);
    let result = run_with_options(
        &root,
        "8",
        &format!("{main}{EXTRA}"),
        "",
        &[("dep/anchor.h", &dep), ("shared.h", &shared), ("b.cpp", &second), ("c.cpp", &third)],
        &options,
    );
    check_pin(&root, &result, reason);
}

fn check_pin(root: &Path, result: &Value, reason: &str) {
    let patch = published(root, result, 1);
    let ladder = report(result);
    let pin = trial(ladder, "hard_pin");
    assert_eq!(rows(pin, "keys").len(), 1);
    let retarget = trial(ladder, "directive_retarget");
    let passes = rows(ladder, "blame");
    let control = usize::from(reason == "refuted");
    assert_eq!(passes.len(), 4 + control);
    assert_eq!(pin.get("verify_round"), passes[2 + control].get("verify_round"));
    let [original] = rows(retarget, "requesters") else { panic!() };
    let [request] = rows(pin, "requesters") else { panic!() };
    for field in ["origin", "readers", "first_diagnostic"] {
        assert_eq!(request.get(field), original.get(field));
    }
    assert_eq!(get_str(pin, "state"), Some("accepted"));
    assert_eq!(get_u64(result, "namespace_anchor_count"), Some(0));
    assert!(patch.contains("+namespace acme { inline int unrelated()"), "{patch}");
    assert!(patch.contains("+namespace acme { int spare()"), "{patch}");
    assert!(!patch.contains("+namespace acme { inline int moving()"));
    assert!(!patch.contains("namespace legacy {}"));
    if reason == "refuted" {
        assert_eq!(request.get("evidence_round"), original.get("evidence_round"));
        let anchor = trial(ladder, "namespace_anchor");
        assert_eq!(get_str(anchor, "state"), Some("refuted"));
        assert_eq!(rows(anchor, "spent_repairs").len(), 1);
        // The invalid reopening adds another diagnostic without a repair subject.
        // Judge the image without it before pinning the original mover.
        assert_eq!(
            passes[2].get("verify_round"),
            rows(anchor, "spent_repairs")[0].get("verify_round")
        );
        assert_eq!(get_str(passes[3].get("isolation").unwrap(), "stage"), Some("control"));
    } else {
        assert_eq!(request.get("evidence_round"), passes[2].get("verify_round"));
        assert_eq!(result.get("namespace_anchors"), Some(&Value::Bool(reason != "disabled")));
        assert!(
            !rows(ladder, "elements")
                .iter()
                .any(|e| get_str(e, "kind") == Some("namespace_anchor"))
        );
        let [skip] = rows(pin, "skipped") else { panic!("{pin:?}") };
        let expected = match reason {
            "namespace" | "linkage" => "enclosing_scope",
            _ => reason,
        };
        assert_eq!(get_str(skip, "reason"), Some(expected));
        if reason == "different_openings" {
            assert_eq!(rows(request, "readers").len(), 2);
        }
    }
}

#[test]
fn wp518_disabled_pins_only_the_visible_opening() {
    pin("disabled");
}
#[test]
fn wp518_block_scope_skips_the_opening_and_pins() {
    pin("block_scope");
}
#[test]
fn wp518_refuted_anchor_pins_only_its_original_readers_mover() {
    pin("refuted");
}

#[test]
fn wp518_macro_directives_wait_for_kiln_opening_evidence() {
    // Kiln's UsingDirectiveOpeningIndex returns MacroSpelling today.
    // Until Kiln supplies the macro directive opening row, a later
    // redeclaration cannot serve as a guessed subject.
    for directive in [
        "#define NOMINATE using namespace legacy;\nNOMINATE",
        "#define NOMINATE legacy\nusing namespace NOMINATE;",
    ] {
        let root = test_root("wp518-macro");
        let source = format!(
            "namespace legacy {{ int moving(); }}\n{directive}\nnamespace legacy {{ int later(); }}\n"
        );
        let result = run_with_options(&root, "8", &source, "", &[], &["--site-ladders"]);
        let ladder = report(&result);
        let [skip] = rows(ladder, "directive_skips") else { panic!("{ladder:?}") };
        assert_eq!(get_str(skip, "namespace_anchor"), Some("uneditable"));
        assert_eq!(get_str(skip, "hard_pin"), Some("opening_unknown"));
        assert_eq!(get_u64(&result, "namespace_anchor_count"), Some(0));
        assert!(rows(ladder, "pins").is_empty());
        assert_eq!(rows(ladder, "blame").len(), 3);
        assert_eq!(rows(ladder.get("withdrawal").unwrap(), "events").len(), 1);
    }
}

#[test]
fn wp518_pins_visible_openings_as_one_trial_before_withdrawal() {
    let root = test_root("wp518-group");
    let shared =
        format!("namespace legacy {{ inline int earlier(){{return 1;}} }}\n{SHARED}{LATER}");
    let result = run_with_options(
        &root,
        "8",
        &format!("{MAIN}{EXTRA}"),
        "",
        &[("dep/anchor.h", DEP), ("shared.h", &shared), ("b.cpp", SECOND), ("c.cpp", THIRD)],
        &["--site-ladders", "--no-namespace-anchors"],
    );
    let patch = published(&root, &result, 2);
    let pin = trial(report(&result), "hard_pin");
    assert_eq!(rows(pin, "keys").len(), 2);
    assert_eq!(get_str(pin, "state"), Some("accepted"));
    assert!(patch.contains("+namespace acme { inline int unrelated()"));
    assert!(
        !patch
            .lines()
            .any(|s| s.starts_with('+') && (s.contains("earlier(") || s.contains("moving(")))
    );
}

// WP-534 preserves the lost anchor's event across the pin replan.
// Its disappearance does not withdraw a reader or a file.
fn withdrawn_anchor(result: &Value, pair: &Value) {
    let ladder = report(result);
    let anchor = trial(ladder, "namespace_anchor");
    assert_eq!(get_str(anchor, "state"), Some("withdrawn"));
    let report = ladder.get("withdrawal").unwrap();
    let [event] = rows(report, "events") else { panic!("{report:?}") };
    assert_eq!(get_str(event, "cause"), Some("missing_parent"));
    assert_eq!(event.get("element"), anchor.get("id"));
    assert_eq!(event.get("verify_round"), anchor.get("verify_round"));
    assert_eq!(event.get("evidence_round"), anchor.get("evidence_round"));
    assert_eq!(rows(event, "parents"), std::slice::from_ref(pair.get("id").unwrap()));
    let reader = unit(result, "/b.cpp").get("observer").unwrap();
    assert_eq!(rows(event, "readers"), std::slice::from_ref(reader));
    assert_eq!(rows(report, "readers"), rows(event, "readers"));
    assert!(rows(report, "entities").is_empty());
    assert!(rows(report, "recheck_rounds").is_empty());
    assert!(rows(result, "frozen_observers").is_empty());
    assert_eq!(get_u64(result, "pins_added"), Some(1));
}

#[test]
fn wp518_rejected_pair_anchors_the_readers_missing_view() {
    // The old side is visible only to the first reader. The added
    // directive fails in the second reader before its call can be judged.
    let root = test_root("wp518-pair");
    let result = run_with_options(
        &root,
        "10",
        "#define OPEN namespace legacy { namespace inner {\n#define CLOSE } }\nOPEN\nstatic_assert(true);\nCLOSE\n#include \"shared.h\"\nint x(){return moving();}\n",
        "",
        &[
            (
                "shared.h",
                "namespace legacy { namespace inner { inline int moving(){return 4;} } }\nusing namespace legacy::inner;\n",
            ),
            ("b.cpp", SECOND),
            ("c.cpp", EXTRA),
        ],
        &["--site-ladders"],
    );
    let ladder = report(&result);
    let pair = trial(ladder, "directive_pair");
    let anchor = trial(ladder, "namespace_anchor");
    assert_eq!(get_str(pair, "state"), Some("reverted"));
    // WP-523. The missing original nominee is a direct pair vote. It
    // never enters the queue as unattributed merely because the rejected
    // reader also diagnoses the absent namespace on an unpaired rollback.
    let failed = &rows(ladder, "blame")[1];
    assert_eq!(get_u64(failed, "uncharged_newly_rejected"), Some(0));
    assert_eq!(
        rows(&rows(failed, "newly_rejected")[0], "elements"),
        std::slice::from_ref(pair.get("id").unwrap())
    );
    withdrawn_anchor(&result, pair);
    assert_eq!(anchor.get("verify_round"), rows(pair, "spent_repairs")[0].get("verify_round"));
    let reader = rows(&result, "units")
        .iter()
        .find(|u| get_str(u, "main_path").unwrap().ends_with("/b.cpp"))
        .unwrap();
    assert_eq!(rows(anchor, "readers"), std::slice::from_ref(reader.get("observer").unwrap()));
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert!(rows(&result, "frozen_observers").is_empty());
    assert_eq!(get_u64(&result, "namespace_anchor_count"), Some(0));
}

#[test]
fn wp518_a_live_alias_in_another_reader_cannot_save_the_directive() {
    let root = test_root("wp518-unseen");
    let generated = root.join("src/gen.inc");
    let result = run_with_options(
        &root,
        "10",
        &format!("#include \"def.h\"\n#include \"gen.inc\"\n{MAIN}{EXTRA}"),
        "",
        &[
            ("def.h", "namespace legacy { inline int named(){return 7;} }\n"),
            ("gen.inc", "int value = legacy::named();\n"),
            ("dep/anchor.h", DEP),
            ("shared.h", SHARED),
            ("b.cpp", SECOND),
            ("c.cpp", THIRD),
        ],
        &["--site-ladders", "--no-namespace-anchors", "--rebuilt", generated.to_str().unwrap()],
    );

    let patch = published(&root, &result, 1);
    let ladder = report(&result);
    let pin = trial(ladder, "hard_pin");
    // The alias reaches m.cpp, but b.cpp only sees shared.h. Only
    // the latter reader still needs a pin after the fresh judgment.
    assert_eq!(rows(pin, "readers").len(), 1);
    assert_eq!(rows(pin, "keys").len(), 1);
    assert_eq!(rows(trial(ladder, "directive_retarget"), "readers").len(), 2);
    assert_eq!(get_u64(&result, "alias_count"), Some(1));
    assert!(patch.contains("using ::acme::named;"));
    assert!(!patch.contains("+namespace acme { inline int moving()"));
}

#[test]
fn wp523_an_unrelated_split_preserves_the_missing_nominee_vote() {
    let root = test_root("wp523-pair");
    let result = run_with_options(
        &root,
        "14",
        "#define OPEN namespace legacy { namespace inner {\n#define CLOSE } }\nOPEN\nstatic_assert(true);\nCLOSE\n#include \"shared.h\"\nint x(){return moving();}\n",
        "",
        &[
            (
                "shared.h",
                "namespace legacy { namespace inner { inline int moving(){return 4;} } }\nusing namespace legacy::inner;\n",
            ),
            ("b.cpp", SECOND),
            ("c.cpp", EXTRA),
            ("def.h", "namespace legacy { inline int Name(int){return 1;} struct Other {}; }\n"),
            ("gen.inc", "int v=legacy::Name(42);\n"),
            ("gen.cpp", "#include \"def.h\"\n#include \"gen.inc\"\n"),
            ("other.cpp", "#include \"def.h\"\nusing namespace legacy;\nOther obj;\n"),
        ],
        &["--site-ladders", "--rebuilt", root.join("src/gen.inc").to_str().unwrap()],
    );
    let ladder = report(&result);
    let failed = &rows(ladder, "blame")[1];
    assert_eq!(get_u64(failed, "uncharged_newly_rejected"), Some(1));
    let pair = rows(ladder, "elements")
        .iter()
        .find(|e| get_str(e, "kind") == Some("directive_pair"))
        .unwrap();
    assert_eq!(get_str(pair, "state"), Some("reverted"));
    assert_eq!(
        trial(ladder, "namespace_anchor").get("verify_round"),
        rows(pair, "spent_repairs")[0].get("verify_round")
    );
    withdrawn_anchor(&result, pair);
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
}

#[test]
fn wp518_namespace_scope_directive_skips_the_anchor_and_pins() {
    pin("namespace");
}

#[test]
fn wp518_linkage_block_directive_skips_the_anchor_and_pins() {
    pin("linkage");
}

#[test]
fn wp518_different_openings_skip_the_anchor_and_pin() {
    pin("different_openings");
}
