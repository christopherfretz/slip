//! WP-543. A rejected control, a file withdrawal and its whole verdict
//! must identify three different facts, even when the map is reused.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

// Match every worker's verify binding to the published overlay. Compare
// each changed file byte for byte with the file clang reads from the VFS.
fn published(root: &Path, result: &Value, tus: &[&str]) {
    let gate = rows(result, "rounds")[0].get("publication").unwrap();
    let round = get_u64(gate, "verify_round").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    for field in ["rejected", "missing", "no_pre_image"] {
        assert!(rows(gate, field).is_empty());
    }
    let id = Digest::from_hex(get_str(result, "overlay").unwrap()).unwrap();
    let shards = wp515::shards(root, result, round);
    assert_eq!(shards.len(), tus.len());
    for shard in shards {
        assert_eq!(shard.binding.unwrap().overlay, Some(id));
        assert_eq!(shard.outcome.errors, 0);
    }
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let raw = store.read_object(Object::Overlay, &id).unwrap().unwrap();
    let overlay = Overlay::from_bytes(&raw).unwrap();
    let vfs = json::parse(&fs::read(root.join("vfs.json")).unwrap()).unwrap();
    let mut count = 0;
    for dir in rows(&vfs, "roots") {
        for entry in rows(dir, "contents") {
            let path =
                Path::new(get_str(dir, "name").unwrap()).join(get_str(entry, "name").unwrap());
            let file = &overlay.files[overlay.find(path.as_os_str().as_bytes()).unwrap()];
            let bytes = fs::read(get_str(entry, "external-contents").unwrap()).unwrap();
            assert_eq!(bytes, store.read_blob(&file.post.content).unwrap().unwrap());
            count += 1;
        }
    }
    assert!(count > 0);
    assert_eq!(count, overlay.files.iter().filter(|f| f.pre != f.post).count());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    wp343_compile_image("wp543", &root.join("src"), &root.join("vfs.json"), tus, &patch);
}

#[test]
fn wp543_convergence_needs_no_reserve_even_at_one() {
    let root = test_root("wp543-converged");
    let result = run_with_options(
        &root,
        "1",
        "namespace legacy { int spare; }\n",
        "",
        &[],
        &["--site-ladders"],
    );
    let ladder = report(&result);
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(1));
    assert_eq!(rows(ladder, "blame").len(), 1);
    assert!(ladder.get("end_state").is_none());
    published(&root, &result, &["m.cpp"]);
}

fn trial(root: &Path, budget: &str, two_aliases: bool, shared_directive: bool) -> Value {
    let mut header = String::from(
        "namespace legacy { inline int Name(int){return 1;} }\nnamespace legacy { struct Other {}; }\n",
    );
    if two_aliases {
        // Give the first half an independent reader. It can accept
        // Alpha while Name remains queued and m.cpp still rejects.
        header.insert_str(
            0,
            "#ifdef P0\nnamespace legacy { inline int Alpha(int){return 1;} }\n#endif\n",
        );
    }
    // Only b.cpp uses the directive. Put it either in the file reset
    // with Name and Other, or in a file still vouching for that header.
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

fn observer<'a>(result: &'a Value, name: &str) -> &'a Value {
    rows(result, "units")
        .iter()
        .find(|r| get_str(r, "main_path").unwrap().ends_with(name))
        .unwrap()
        .get("observer")
        .unwrap()
}

fn withdrawn<'a>(root: &Path, result: &'a Value) -> &'a Value {
    let ladder = report(result);
    let attempts = rows(ladder, "blame");
    let gate = rows(result, "rounds")[0].get("publication").unwrap();
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(4));
    assert_eq!(attempts.len(), 6);
    assert_eq!(get_str(attempts[2].get("isolation").unwrap(), "stage"), Some("control"));
    assert_eq!(get_str(attempts[3].get("isolation").unwrap(), "stage"), Some("accepted"));
    assert_eq!(rows(attempts[3].get("isolation").unwrap(), "queued").len(), 1);
    assert_eq!(ladder.get("terminal_baseline"), attempts[3].get("verify_round"));
    assert_eq!(ladder.get("terminal_verify_round"), attempts[4].get("verify_round"));
    let withdrawal = ladder.get("withdrawal").unwrap();
    assert_eq!(
        rows(withdrawal, "recheck_rounds"),
        std::slice::from_ref(attempts[5].get("verify_round").unwrap())
    );
    assert_eq!(gate.get("verify_round"), attempts[5].get("verify_round"));
    let end = ladder.get("end_state").unwrap();
    let best = end.get("best_control").unwrap();
    assert_eq!(best.get("publishable"), Some(&Value::Bool(false)));
    assert_eq!(best.get("verify_round"), ladder.get("terminal_baseline"));
    assert_eq!(best.get("overlay"), attempts[3].get("overlay"));
    assert_ne!(best.get("overlay"), attempts[5].get("overlay"));
    assert_eq!(get_u64(best, "movers"), Some(4));
    assert_eq!(get_u64(best, "owned"), Some(4));
    assert_eq!(best.get("moved_pct"), Some(&Value::Float(100.0)));
    assert_eq!(rows(end, "withdrawn_readers"), std::slice::from_ref(observer(result, "/m.cpp")));
    let header = root.join("src/def.h");
    assert_eq!(rows(end, "withdrawn_files"), [Value::Str(header.to_str().unwrap().into())]);
    assert_eq!(rows(end, "withdrawn_entities").len(), 3);
    assert_eq!(rows(end, "withdrawn_entities"), rows(&rows(withdrawal, "events")[0], "entities"));
    assert_eq!(end.get("reason"), result.get("stop_reason"));
    end
}

#[test]
fn wp543_isolation_reserves_an_exact_judgment_after_withdrawal() {
    let root = test_root("wp543-budget");
    let result = trial(&root, "6", true, true);
    let end = withdrawn(&root, &result);
    assert_eq!(end.get("published"), Some(&Value::Bool(true)));
    assert_eq!(get_str(end, "reason"), Some("refusal_free"));
    assert!(rows(end, "rejected_readers").is_empty());
    assert_eq!(end.get("published_moved_pct"), Some(&Value::Float(25.0)));
    assert_eq!(
        end.get("published_moved_pct"),
        result.get("stayer_census").unwrap().get("moved_pct")
    );
    assert_eq!(result.get("overlay"), rows(report(&result), "blame")[5].get("overlay"));
    assert_eq!(
        fs::read_to_string(root.join("final.patch")).unwrap(),
        "--- spare.cpp\n+++ spare.cpp\n@@ -1 +1 @@\n-namespace legacy { int spare; }\n+namespace acme { int spare; }\n"
    );
    published(&root, &result, &["b.cpp", "m.cpp", "p0.cpp", "spare.cpp"]);
}

fn withheld(root: &Path, result: &Value, rejected: &str) {
    let end = report(result).get("end_state").unwrap();
    assert_eq!(end.get("published"), Some(&Value::Bool(false)));
    assert_eq!(end.get("published_moved_pct"), Some(&Value::Null));
    assert_eq!(rows(end, "rejected_readers"), std::slice::from_ref(observer(result, rejected)));
    assert_eq!(result.get("overlay"), Some(&Value::Null));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    let vfs = json::parse(&fs::read(root.join("vfs.json")).unwrap()).unwrap();
    assert!(rows(&vfs, "roots").is_empty());
}

#[test]
fn wp543_rejected_withdrawal_publishes_nothing() {
    let root = test_root("wp543-harm");
    let result = trial(&root, "6", true, false);
    let end = withdrawn(&root, &result);
    assert_eq!(get_str(end, "reason"), Some("verify_rejected"));
    withheld(&root, &result, "/b.cpp");
}

#[test]
fn wp543_reserve_begins_at_isolation_entry() {
    for (budget, rejected) in [("2", Some("/b.cpp")), ("3", Some("/m.cpp")), ("4", None)] {
        let root = test_root("wp543-entry");
        let result = trial(&root, budget, false, true);
        let ladder = report(&result);
        let attempts = rows(ladder, "blame");
        assert_eq!(attempts.len(), budget.parse::<usize>().unwrap());
        assert_eq!(get_u64(ladder, "judge_rounds"), Some(2));
        assert_eq!(get_str(attempts[1].get("isolation").unwrap(), "stage"), Some("unattributed"));
        assert_eq!(ladder.get("terminal_baseline"), attempts[0].get("verify_round"));
        if let Some(name) = rejected {
            withheld(&root, &result, name);
            assert!(rows(ladder.get("withdrawal").unwrap(), "recheck_rounds").is_empty());
        } else {
            assert_eq!(ladder.get("terminal_verify_round"), attempts[2].get("verify_round"));
            assert_eq!(rows(ladder.get("withdrawal").unwrap(), "recheck_rounds").len(), 1);
            assert_eq!(result.get("overlay"), attempts[3].get("overlay"));
            published(&root, &result, &["b.cpp", "m.cpp", "spare.cpp"]);
        }
    }
}

#[test]
fn wp543_early_convergence_keeps_the_pre_reserve_patch_and_report() {
    let root = test_root("wp543-early");
    let result = trial(&root, "40", true, true);
    let ladder = report(&result);
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(5));
    assert_eq!(rows(ladder, "blame").len(), 5);
    assert!(ladder.get("end_state").is_none());
    assert_eq!(ladder.get("terminal_verify_round"), Some(&Value::Null));
    assert!(rows(ladder.get("withdrawal").unwrap(), "events").is_empty());
    assert_eq!(get_u64(&result, "alias_count"), Some(2));
    let expected = concat!(
        "--- def.h\n",
        "+++ def.h\n",
        "@@ -1,9 +1,9 @@\n",
        " #ifdef P0\n",
        "-namespace legacy { inline int Alpha(int){return 1;} }\n",
        "+namespace acme { inline int Alpha(int){return 1;} }  namespace legacy { using ::acme::Alpha; } \n",
        " #endif\n",
        "-namespace legacy { inline int Name(int){return 1;} }\n",
        "-namespace legacy { struct Other {}; }\n",
        "+namespace acme { inline int Name(int){return 1;} }  namespace legacy { using ::acme::Name; } \n",
        "+namespace acme { struct Other {}; }\n",
        " #ifdef NEED\n",
        "-using namespace legacy;\n",
        "+using namespace legacy; using namespace ::acme;\n",
        " Other obj;\n",
        " #endif\n",
        "--- spare.cpp\n",
        "+++ spare.cpp\n",
        "@@ -1 +1 @@\n",
        "-namespace legacy { int spare; }\n",
        "+namespace acme { int spare; }\n",
    );
    assert_eq!(fs::read(root.join("final.patch")).unwrap(), expected.as_bytes());
}
