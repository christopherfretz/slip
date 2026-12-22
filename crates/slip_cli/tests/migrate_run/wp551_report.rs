//! A pasted operand leaves no spelling step. Revert both namespace writes
//! of that reader together, while another translation unit still moves.
use super::wp438_judge::run_with_report;
use super::wp463_ladders::{report, rows};
use super::*;

fn broken(suffix: &str) -> String {
    format!(
        "namespace legacy {{ int f{suffix}() {{ return 0; }} }}\n\
         #define DISCARD_PASTE(...)\n\
         #define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)\n\
         int call{suffix}() {{ return XX(legacy::f{suffix}()); }}\n\
         namespace legacy {{ struct S{suffix} {{}}; int other{suffix}(S{suffix}) {{ return 1; }} }}\n"
    )
}

fn changed(store: &Store, trial: &Value, name: &str) -> Vec<String> {
    let id = Digest::from_hex(get_str(trial.get(name).unwrap(), "overlay").unwrap()).unwrap();
    let overlay =
        Overlay::from_bytes(&store.read_object(Object::Overlay, &id).unwrap().unwrap()).unwrap();
    overlay
        .files
        .iter()
        .filter(|f| f.pre != f.post)
        .map(|f| {
            let bytes = store.read_blob(&f.post.content).unwrap().unwrap();
            assert!(String::from_utf8(bytes).unwrap().contains("namespace acme {"));
            Path::new(std::ffi::OsStr::from_bytes(&f.path))
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

fn assert_readers(summary: &Value, tier: &Value, n: usize, text: &str) {
    let readers = rows(tier, "readers");
    assert_eq!(readers.len(), n);
    assert_eq!(rows(tier, "files").len(), n);
    assert_eq!(rows(tier, "entities").len(), 3 * n);
    assert_eq!(get_u64(tier, "writes"), Some(2 * n as u64));
    assert_eq!(tier.get("kept"), Some(&Value::Bool(true)));
    let frozen = rows(summary, "frozen_observers");
    assert_eq!(frozen.len(), n);
    for reader in frozen {
        let id = get_str(reader, "observer").unwrap();
        let main = get_str(reader, "main_path").unwrap();
        let row = readers.iter().find(|r| get_str(r, "observer") == Some(id)).unwrap();
        assert_eq!(get_str(row, "main"), Some(main));
        assert_eq!(get_u64(row, "tier"), Some(3));
        assert_eq!(get_u64(row, "writes"), Some(2));
        assert_eq!(rows(row, "files"), [Value::Str(main.to_owned())]);
        assert!(rows(tier, "files").contains(&Value::Str(main.to_owned())));
        let keys: Vec<_> =
            rows(reader, "pins").iter().map(|pin| pin.get("key").unwrap().clone()).collect();
        assert_eq!(keys.len(), 3);
        assert_eq!(rows(row, "entities"), keys);
        assert!(keys.iter().all(|k| rows(tier, "entities").contains(k)));
        assert!(text.contains(&format!("tier=3 observer={id} main={main} entities=3 writes=2")));
        for key in keys {
            assert!(text.contains(key.as_str().unwrap()));
        }
    }
}

fn check(two: bool) {
    let root = test_root(if two { "wp551-two" } else { "wp551-one" });
    let second = broken("B");
    let mut files = vec![("spare.cpp", "namespace legacy { int spare() { return 7; } }\n")];
    if two {
        files.push(("b.cpp", second.as_str()));
    }
    let (summary, text) = run_with_report(
        &root,
        "40",
        &broken("A"),
        "",
        &files,
        &["--judged-control", "--no-old-spelling-aliases"],
        |_| {},
    );
    let control = report(&summary).get("judged_control").unwrap();
    assert_eq!(get_str(control, "forward_stop"), Some("nothing_to_propose"));
    assert_eq!(get_str(control, "stop"), Some("published"));
    assert_eq!(get_u64(control, "judgments"), Some(if two { 4 } else { 2 }));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let trial = control.get("withdrawal_trial").unwrap();
    let n = if two { 2 } else { 1 };
    assert_eq!(rows(trial, "rejected_before").len(), n);
    assert!(rows(trial, "rejected_after").is_empty());
    assert_eq!(trial.get("image"), control.get("control"));
    assert_eq!(trial.get("image").unwrap().get("overlay"), summary.get("overlay"));
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let before = if two { vec!["b.cpp", "m.cpp", "spare.cpp"] } else { vec!["m.cpp", "spare.cpp"] };
    assert_eq!(changed(&store, trial, "control"), before);
    assert_eq!(changed(&store, trial, "image"), ["spare.cpp"]);
    let retreat = control.get("retreat").unwrap();
    assert_eq!(retreat.get("published_image"), Some(&Value::Bool(true)));
    assert_readers(&summary, retreat.get("tier3").unwrap(), n, &text);
    // A diagnosed reader supplied no placement evidence, even though its
    // two opening edits were present in the attempted control.
    let pct = if two { 14.3 } else { 25.0 };
    for stage in ["control", "published"] {
        let movement = retreat.get(stage).unwrap();
        assert_eq!(get_u64(movement, "movers"), Some(1));
        assert_eq!(get_u64(movement, "stayers"), Some(3 * n as u64));
        assert_eq!(movement.get("moved_pct"), Some(&Value::Float(pct)));
        assert!(
            text.contains(&format!("retreat {stage} movers=1 stayers={} moved={pct:.1}%", 3 * n))
        );
    }
    let published = summary.get("stayer_census").unwrap();
    for key in ["movers", "stayers", "moved_pct"] {
        assert_eq!(retreat.get("published").unwrap().get(key), published.get(key));
    }
}

#[test]
fn wp551_one_rejected_reader_costs_two_writes_and_three_entities() {
    check(false);
}

#[test]
fn wp551_two_independent_readers_share_one_judgment_and_have_separate_costs() {
    check(true);
}

// At three judgments the forward phase has no trial. The same recorded
// lookup can be served by a named import, unless it changes a second reader.
fn import_retreat(harm: bool) {
    let root = test_root(if harm { "wp551-import-harm" } else { "wp551-import" });
    let header = "namespace acme { int Name(double); }\nnamespace legacy { inline int Name(int){return 1;} }\nnamespace legacy { inline int other(){return 4;} }\nnamespace legacy { int extra(); }\n#define USE(acme) legacy::Name(42)\n";
    let unrelated = if harm {
        "#include \"def.h\"\nint Name(double); using namespace legacy; int result=Name(0.4);\n"
    } else {
        "#include \"def.h\"\nint reader();\n"
    };
    let (summary, text) = run_with_report(
        &root,
        "3",
        "#include \"def.h\"\nint value=USE(arg);\n",
        "stay legacy::other\n",
        &[
            ("def.h", header),
            ("third.cpp", unrelated),
            ("spare.cpp", "namespace legacy { int spare(); }\n"),
        ],
        &["--judged-control"],
        |_| {},
    );
    let control = report(&summary).get("judged_control").unwrap();
    assert_eq!(get_str(control, "stop"), Some("published"));
    assert_eq!(get_str(control, "forward_stop"), Some("reserve"));
    let trials = rows(control, "retreat_trials");
    let retreat = control.get("retreat").unwrap();
    let sites = rows(retreat, "tier1");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(get_str(&trials[0], "stage"), Some("site"));
    assert_eq!(get_u64(control, "judgments"), Some(if harm { 3 } else { 2 }));
    assert_eq!(patch.contains("using ::acme::Name;"), !harm);
    if harm {
        assert_eq!(get_str(&trials[0], "decision"), Some("regression"));
        assert_eq!(get_str(&trials[1], "stage"), Some("file"));
        assert!(sites.is_empty());
        assert_eq!(rows(retreat.get("tier3").unwrap(), "readers").len(), 1);
    } else {
        assert_eq!(sites.len(), 1);
        assert!(get_str(&sites[0], "text").unwrap().contains("using ::acme::Name;"));
        assert!(get_str(sites[0].get("site").unwrap(), "path").unwrap().ends_with("def.h"));
        assert!(text.contains("tier=1 observer="));
        assert!(text.contains("using ::acme::Name;"));
        assert!(rows(retreat.get("tier3").unwrap(), "readers").is_empty());
    }
}

#[test]
fn wp551_named_import_keeps_the_mover_when_forward_search_is_over() {
    import_retreat(false);
}
#[test]
fn wp551_import_that_breaks_a_different_reader_gives_way_to_file_withdrawal() {
    import_retreat(true);
}
