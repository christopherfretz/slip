//! A retarget is judged before an unrelated harmful alias makes the driver
//! restore a control and replan with a pin. Inspect every compared image.
use super::wp463_ladders::{report, rows};
use super::wp529::{self, FIRST, checkpoint, interrupt, run};
use super::*;

const DIRECTIVE: &str = "namespace legacy { inline int moving0(){return 4;} }\nusing namespace legacy;\nint x0(){return moving0();}\n";

fn fixture(root: &Path, harmful: usize, extra: bool, two: bool, reverse: bool) {
    wp529::fixture(root, harmful);
    let src = root.join("src");
    if extra {
        for (file, line) in [
            (
                "def.h",
                format!("namespace legacy {{ inline int Name{harmful}(int){{return 1;}} }}\n"),
            ),
            ("gen.inc", format!("int value{harmful}=legacy::Name{harmful}(42);\n")),
        ] {
            let path = src.join(file);
            let text = fs::read_to_string(&path).unwrap();
            fs::write(path, text + &line).unwrap();
        }
    }
    let mut commands = vec!["m.cpp", "third.cpp", "d.cpp"];
    fs::write(src.join("d.cpp"), DIRECTIVE).unwrap();
    if two {
        commands.push("e.cpp");
        fs::write(src.join("e.cpp"), DIRECTIVE.replace('0', "1")).unwrap();
    }
    if reverse {
        commands.reverse();
    }
    write_cdb(&src, oracle::oracle().as_command_word(), &commands);
}

fn accepted<'a>(ladder: &'a Value, kind: &str) -> Vec<&'a Value> {
    rows(ladder, "elements")
        .iter()
        .filter(|e| get_str(e, "kind") == Some(kind) && get_str(e, "state") == Some("accepted"))
        .collect()
}

fn read(dir: &Path, step: u64) -> Value {
    json::parse(&fs::read(checkpoint(dir, FIRST + step - 1)).unwrap()).unwrap()
}

fn check(dir: &Path, summary: &Value, first: usize, names: &[&str]) {
    let ladder = report(summary);
    let retargets = accepted(ladder, "directive_retarget");
    assert_eq!(retargets.len(), names.len());
    let store = Store::open(&dir.join("store"), Access::Shared).unwrap();
    let mut previous = None;
    for (i, pass) in rows(ladder, "blame").iter().enumerate().skip(first - 1) {
        let doc = read(dir, i as u64 + 1);
        let step = doc.get("site_ladders").unwrap();
        let carried = accepted(step, "directive_retarget");
        assert_eq!(carried.len(), names.len());
        for (new, old) in carried.iter().zip(&retargets) {
            assert_eq!(new.get("id"), old.get("id"));
            assert!(rows(new, "keys").is_empty());
            let [reader] = rows(new, "readers") else { panic!("expected the nominating reader") };
            assert_eq!(rows(new, "helped_readers"), std::slice::from_ref(reader));
            assert!(!rows(pass, "no_verdict").contains(reader));
            assert!(rows(pass, "refutations").iter().all(|f| f.get("reader") != Some(reader)));
            assert!(rows(pass, "newly_rejected").iter().all(|f| f.get("reader") != Some(reader)));
            if let Some(count) = previous {
                assert_eq!(get_u64(new, "reapplied"), Some(count + 1), "step {}", i + 1);
            }
        }
        previous = get_u64(carried[0], "reapplied");
        let overlay = Digest::from_hex(get_str(pass, "overlay").unwrap()).unwrap();
        let bytes = store.read_object(Object::Overlay, &overlay).unwrap().unwrap();
        let image = Overlay::from_bytes(&bytes).unwrap();
        for file in names {
            let site = rows(step, "sites")
                .iter()
                .find(|s| {
                    get_str(s, "path").unwrap().ends_with(file)
                        && get_u64(s, "lo") == Some(DIRECTIVE.find("legacy;").unwrap() as u64)
                })
                .unwrap();
            assert_eq!(get_u64(site, "rung"), Some(1));
            let record = image.files.iter().find(|f| f.path.ends_with(file.as_bytes())).unwrap();
            let post = store.read_blob(&record.post.content).unwrap().unwrap();
            assert!(String::from_utf8(post).unwrap().contains("using namespace ::acme;"));
        }
    }
    let final_pass = rows(ladder, "blame").last().unwrap();
    assert_eq!(final_pass.get("overlay"), summary.get("overlay"));
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"));
    assert!(rows(summary, "frozen_observers").is_empty());
    let patch = fs::read_to_string(dir.join("final.patch")).unwrap();
    assert_eq!(patch.matches("+using namespace ::acme;").count(), names.len());
}

#[test]
fn wp533_accepted_retarget_survives_a_pin_replan() {
    let root = test_root("wp533-replan");
    fixture(&root, 1, false, false, false);
    let summary = run(&root, &root, 20, true);
    let ladder = report(&summary);
    assert_eq!(rows(ladder, "replans").len(), 1);
    let pins = accepted(ladder, "hard_pin");
    assert_eq!(pins.len(), 1);
    assert_eq!(rows(pins[0], "keys").len(), 1);
    check(&root, &summary, 4, &["/d.cpp"]);
}

#[test]
fn wp533_interrupted_control_restores_the_same_accepted_choice() {
    let root = test_root("wp533-resume");
    fixture(&root, 1, false, false, false);
    let before = interrupt(&root, &root, 20, FIRST + 3);
    let prior = before.get("site_ladders").unwrap();
    assert_eq!(accepted(prior, "directive_retarget").len(), 1);
    let summary = run(&root, &root, 20, true);
    let steps = rows(report(&summary), "blame");
    assert_eq!(steps.len(), 7);
    assert_eq!(steps[3].get("overlay"), rows(prior, "blame")[3].get("overlay"));
    assert_eq!(steps[5].get("overlay"), steps[3].get("overlay"));
    assert_eq!(get_u64(steps[5].get("isolation").unwrap(), "reused_from"), Some(FIRST + 3));
    check(&root, &summary, 4, &["/d.cpp"]);
}

#[test]
fn wp533_equal_offsets_survive_together_in_either_reader_order() {
    let root = test_root("wp533-two");
    for reverse in [false, true] {
        fixture(&root, 1, true, true, reverse);
        let dir = root.join(reverse.to_string());
        let summary = run(&root, &dir, 20, true);
        assert_eq!(rows(report(&summary), "replans").len(), 1);
        check(&dir, &summary, 4, &["/d.cpp", "/e.cpp"]);
    }
}

#[test]
fn wp533_accepted_alias_and_pin_survive_the_next_replan_with_the_retarget() {
    let root = test_root("wp533-mixed");
    fixture(&root, 2, true, false, false);
    let summary = run(&root, &root, 20, true);
    let ladder = report(&summary);
    assert_eq!(rows(ladder, "replans").len(), 2);
    let before = read(&root, 12);
    assert_eq!(get_u64(&before, "map_round"), Some(2));
    assert_eq!(get_u64(&read(&root, 13), "map_round"), Some(3));
    for (kind, n) in [("old_spelling_alias", 1), ("hard_pin", 2)] {
        let prior = accepted(before.get("site_ladders").unwrap(), kind);
        assert_eq!(prior.len(), 1);
        let after = accepted(ladder, kind);
        assert_eq!(after.len(), n);
        assert_eq!(after[0], prior[0]);
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("namespace legacy { using ::acme::Name2; }"));
    assert!(!patch.contains("using ::acme::Name0;") && !patch.contains("using ::acme::Name1;"));
    check(&root, &summary, 7, &["/d.cpp"]);
}
