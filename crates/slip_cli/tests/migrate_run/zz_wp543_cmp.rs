//! Review probe: run the WP-543 isolation fixture at several budgets into a
//! fixed directory so head and base outputs can be compared byte for byte.
use super::wp438_judge::run_with_options;
use super::*;

fn cmp_trial(root: &Path, budget: &str, two_aliases: bool, shared_directive: bool) -> Value {
    let mut header = String::from(
        "namespace legacy { inline int Name(int){return 1;} }\nnamespace legacy { struct Other {}; }\n",
    );
    if two_aliases {
        header.insert_str(
            0,
            "#ifdef P0\nnamespace legacy { inline int Alpha(int){return 1;} }\n#endif\n",
        );
    }
    let mut reader = String::from("#define NEED\n#include \"def.h\"\n");
    let directive = "using namespace legacy;\nOther obj;\n";
    if shared_directive {
        writeln!(header, "#ifdef NEED\n{directive}#endif").unwrap();
    } else {
        reader.push_str(directive);
    }
    let mut generated = String::new();
    let mut files = vec![
        ("def.h", header.as_str()),
        ("b.cpp", reader.as_str()),
        ("spare.cpp", "namespace legacy { int spare; }\n"),
    ];
    if two_aliases {
        generated.push_str("#ifdef P0\nint av=legacy::Alpha(42);\n#endif\n");
        files.push(("p0.cpp", "#define P0\n#include \"def.h\"\n#include \"gen.inc\"\n"));
    }
    generated.push_str("#ifdef NAME\nint v=legacy::Name(42);\n#endif\n");
    files.push(("gen.inc", &generated));
    run_with_options(
        root,
        budget,
        "#define NAME\n#include \"def.h\"\n#include \"gen.inc\"\n",
        "",
        &files,
        &["--site-ladders", "--rebuilt", root.join("src/gen.inc").to_str().unwrap()],
    )
}

#[test]
fn zz_wp543_cmp_runs() {
    let Ok(base) = std::env::var("ZZ_CMP_ROOT") else { return };
    let cases = std::env::var("ZZ_CMP_CASES").unwrap_or_default();
    for case in cases.split(',').filter(|c| !c.is_empty()) {
        let mut parts = case.split(':');
        let budget = parts.next().unwrap();
        let two = parts.next() == Some("1");
        let shared = parts.next() == Some("1");
        let root = Path::new(&base).join(case.replace(':', "_"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let result = cmp_trial(&root, budget, two, shared);
        fs::write(root.join("zz-result.json"), format!("{result:?}")).unwrap();
    }
}

// Review probe: with a budget of two the search stops right after the
// trial bundle that entered isolation. The end state names the best
// control (the first judgment, rejected by m.cpp) but lists the trial
// bundle's regressed reader (b.cpp) as the rejected reader. The reader
// listed should belong to the image the end state describes.
#[test]
fn zz_wp543_budget_two_reports_the_best_controls_reader() {
    let root = test_root("zz-wp543-two");
    let result = cmp_trial(&root, "2", false, true);
    let ladder = super::wp463_ladders::report(&result);
    let end = ladder.get("end_state").unwrap();
    let best = end.get("best_control").unwrap();
    let blame = super::wp463_ladders::rows(ladder, "blame");
    assert_eq!(best.get("verify_round"), blame[0].get("verify_round"));
    let m = super::wp463_ladders::rows(&result, "units")
        .iter()
        .find(|r| get_str(r, "main_path").unwrap().ends_with("/m.cpp"))
        .unwrap()
        .get("observer")
        .unwrap()
        .clone();
    assert_eq!(super::wp463_ladders::rows(end, "rejected_readers"), [m]);
}
