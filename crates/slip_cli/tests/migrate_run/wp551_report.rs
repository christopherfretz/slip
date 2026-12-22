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

const AMBIGUOUS: &str = "namespace acme { int value; }\n\
                  namespace legacy { int spare; }\n\
                  namespace legacy { struct A {}; }\n\
                  using namespace legacy;\n\
                  int value; int x=value;\n\
                  #define USE(acme) A\n\
                  USE(x) y;\n";

// The pair fixes A for an already rejected reader. It also exposes a
// competing name at an ordinary owned use with no spelling candidate.
// Check the actual images: a forward acceptance can outlive its write.
#[test]
fn wp551_accepted_pair_is_withdrawn_with_its_only_ambiguous_reader() {
    let root = test_root("wp551-accepted-pair");
    let source = AMBIGUOUS;
    let (summary, text) = run_with_report(
        &root,
        "40",
        source,
        "stay legacy::spare\n",
        &[],
        &["--judged-control"],
        |_| {},
    );
    let [unit] = rows(&summary, "units") else { panic!() };
    let reader = unit.get("observer").unwrap();
    let main = unit.get("main_path").unwrap();
    let ladder = report(&summary);
    let control = ladder.get("judged_control").unwrap();
    let [pair] = rows(control, "units") else { panic!("{control:?}") };
    let [delta] = rows(pair, "deltas") else { panic!() };
    assert_eq!(get_str(delta, "repair"), Some("directive_pair"));
    assert!(rows(pair, "history").iter().any(|r| get_str(r, "state") == Some("accepted")));
    assert_eq!(get_str(pair, "forward_state"), Some("accepted"));
    assert_eq!(get_str(pair, "state"), Some("withdrawn"));
    assert_eq!(rows(pair, "withdrawn_by"), std::slice::from_ref(reader));
    assert_eq!(rows(control, "forward_accepted"), std::slice::from_ref(pair.get("id").unwrap()));
    assert_eq!(get_u64(control, "accepted_count"), Some(0));
    assert_eq!(get_u64(control, "published_writes"), Some(0));
    assert!(rows(control, "accepted_units").is_empty());
    let [generation] = rows(control, "generations") else { panic!() };
    assert_eq!(rows(generation, "accepted"), std::slice::from_ref(pair.get("id").unwrap()));
    let [trial] = rows(generation, "trials") else { panic!() };
    assert_eq!(rows(trial, "changed"), std::slice::from_ref(reader));
    assert!(rows(trial, "regressed").is_empty());
    for charges in ["suspects", "exact"] {
        assert!(trial.get(charges).unwrap().as_object().unwrap().is_empty());
    }
    let [first, paired, last] = rows(ladder, "blame") else { panic!() };
    let [error] = rows(first, "refutations") else { panic!() };
    assert_eq!(get_str(error.get("evidence").unwrap(), "message"), Some("unknown type name 'A'"));
    let [error] = rows(paired, "refutations") else { panic!() };
    assert_eq!(error.get("reader"), Some(reader));
    assert_eq!(get_str(error, "blame"), Some("unedited"));
    assert_eq!(
        get_str(error.get("evidence").unwrap(), "message"),
        Some("reference to 'value' is ambiguous")
    );
    let target = error.get("target").unwrap();
    assert_eq!(target.get("path"), Some(main));
    let lo = source.rfind("value").unwrap() as u64;
    assert_eq!(get_u64(target, "lo"), Some(lo));
    assert_eq!(get_u64(target, "hi"), Some(lo + 5));
    let site = rows(ladder, "sites").iter().find(|s| get_u64(s, "lo") == Some(lo)).unwrap();
    assert_eq!(get_u64(site, "candidates"), Some(0));
    assert_eq!(get_u64(site, "rung"), Some(0));

    check_pair_images(&root, source, first, paired, last);
    assert_eq!(pair.get("withdrawal_verify_round"), last.get("verify_round"));
    assert!(text.contains("judged_control accepted_count=0"));
    assert!(text.contains(&format!(
        "withdrawn unit={} observer={} verify_round={}",
        get_str(pair, "id").unwrap(),
        reader.as_str().unwrap(),
        get_u64(last, "verify_round").unwrap()
    )));
    let withdrawal = control.get("withdrawal_trial").unwrap();
    assert_eq!(withdrawal.get("control"), trial.get("image"));
    assert_eq!(withdrawal.get("control").unwrap().get("overlay"), paired.get("overlay"));
    assert_eq!(rows(withdrawal, "rejected_before"), std::slice::from_ref(reader));
    assert!(rows(withdrawal, "rejected_after").is_empty());
    let retreat = control.get("retreat").unwrap();
    let tier = retreat.get("tier3").unwrap();
    assert_eq!(tier.get("kept"), Some(&Value::Bool(true)));
    let [row] = rows(tier, "readers") else { panic!() };
    assert_eq!(row.get("observer"), Some(reader));
    assert_eq!(rows(row, "files"), std::slice::from_ref(main));
    assert_eq!(get_u64(row, "writes"), Some(2));
    assert_eq!(get_str(control, "stop"), Some("published"));
    assert!(rows(control, "failure_readers").is_empty());
    assert!(rows(last, "refutations").is_empty());
    check_withdrawn_summary(&summary, reader, paired, last);
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

fn check_withdrawn_summary(summary: &Value, reader: &Value, paired: &Value, last: &Value) {
    let round = &rows(summary, "rounds")[0];
    let ladder = report(summary);
    assert_eq!(get_u64(round, "edits"), Some(0));
    assert_eq!(get_u64(round, "movers"), Some(0));
    assert!(rows(summary.get("sides").unwrap(), "movers").is_empty());
    assert!(rows(summary, "changed_files").is_empty());
    assert_eq!(get_u64(summary, "paired_routes"), Some(0));
    assert!(rows(ladder, "elements").is_empty());
    let slot =
        rows(ladder, "sites").iter().find(|s| get_str(s, "slot") == Some("After/2")).unwrap();
    assert_eq!(get_u64(slot, "rung"), Some(0));
    let withdrawn = ladder.get("withdrawal").unwrap();
    let [event] = rows(withdrawn, "events") else { panic!() };
    assert_eq!(rows(event, "readers"), std::slice::from_ref(reader));
    assert_eq!(event.get("verify_round"), paired.get("verify_round"));
    assert_eq!(
        rows(withdrawn, "recheck_rounds"),
        std::slice::from_ref(last.get("verify_round").unwrap())
    );
    let gate = round.get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty());
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    assert_eq!(gate.get("verify_round"), last.get("verify_round"));
    assert_eq!(summary.get("overlay"), last.get("overlay"));
    assert_eq!(get_str(summary, "stop_reason"), Some("base_verified"));
}

fn check_pair_images(root: &Path, source: &str, first: &Value, paired: &Value, last: &Value) {
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let image = |pass: &Value| {
        let id = Digest::from_hex(get_str(pass, "overlay").unwrap()).unwrap();
        let bytes = store.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&bytes).unwrap();
        let Some(file) = overlay.files.iter().find(|f| f.path.ends_with(b"/m.cpp")) else {
            return source.to_owned();
        };
        String::from_utf8(store.read_blob(&file.post.content).unwrap().unwrap()).unwrap()
    };
    let initial = image(first);
    assert!(initial.contains("namespace acme { struct A {}; }"));
    let directive = "using namespace legacy;";
    assert!(initial.contains(directive));
    let ambiguous = image(paired);
    assert_eq!(
        ambiguous,
        initial.replace(directive, "using namespace legacy; using namespace ::acme;")
    );
    assert_eq!(image(last), source);
    let path = root.join("paired.cpp");
    fs::write(&path, ambiguous).unwrap();
    let result = oracle::oracle()
        .compile()
        .args(["-std=c++20", "-fsyntax-only"])
        .arg(path)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(!result.status.success());
    assert!(stderr.contains("reference to 'value' is ambiguous"), "{stderr}");
    wp343_compile_image("wp551-pair", &root.join("src"), &root.join("vfs.json"), &["m.cpp"], "");
}

// The two insertions have the same offset, side, rank and text. Their
// paths and requesting readers differ. Only m.cpp returns to base.
#[test]
fn wp551_accepted_pair_in_another_file_stays_in_the_published_count() {
    let root = test_root("wp551-adjacent-pair");
    let other = "namespace acme { int novel; }\n\
                 namespace legacy { int fixed; }\n\
                 namespace legacy { struct B {}; }\n\
                 using namespace legacy;\n\
                 int other; int v=other;\n\
                 #define SECOND(acme) B\n\
                 SECOND(x) z;\n";
    let (summary, text) = run_with_report(
        &root,
        "40",
        AMBIGUOUS,
        "stay legacy::spare\nstay legacy::fixed\n",
        &[("b.cpp", other)],
        &["--judged-control"],
        |_| {},
    );
    let c = report(&summary).get("judged_control").unwrap();
    assert_eq!(get_str(c, "stop"), Some("published"));
    assert_eq!(rows(c, "forward_accepted").len(), 2);
    assert_eq!(rows(c, "units").len(), 2);
    assert_eq!(get_u64(c, "accepted_count"), Some(1));
    assert_eq!(get_u64(c, "published_writes"), Some(2));
    assert_eq!(rows(summary.get("sides").unwrap(), "movers").len(), 1);
    assert!(text.contains("judged_control accepted_count=1"));
    for main in rows(&summary, "units") {
        let reader = main.get("observer").unwrap();
        let u = rows(c, "units")
            .iter()
            .find(|u| u.get("requesters").unwrap().get(reader.as_str().unwrap()).is_some())
            .unwrap();
        let [insert] = rows(u, "deltas") else { panic!() };
        assert_eq!(get_str(insert, "repair"), Some("directive_pair"));
        assert_eq!(get_str(u, "forward_state"), Some("accepted"));
        if get_str(main, "main_path").unwrap().ends_with("/m.cpp") {
            assert_eq!(get_str(u, "state"), Some("withdrawn"));
            assert_eq!(rows(u, "withdrawn_by"), std::slice::from_ref(reader));
        } else {
            assert_eq!(get_str(u, "state"), Some("accepted"));
            assert_eq!(rows(c, "accepted_units"), std::slice::from_ref(u.get("id").unwrap()));
            assert!(u.get("withdrawn_by").is_none());
            assert!(u.get("withdrawal_verify_round").is_none());
        }
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("+++ m.cpp"));
    assert!(patch.contains("+++ b.cpp"));
    assert!(patch.contains("+using namespace legacy; using namespace ::acme;"));
    wp343_compile_image(
        "wp551-adjacent",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp"],
        &patch,
    );
}
