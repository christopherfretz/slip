//! WP-529. A restored control costs a driver step but no second comparison.
use super::wp463_ladders::{report, rows};
use super::*;

const FIRST: u64 = 1 << 63;

#[path = "wp529_fixture.rs"]
mod fixture;

fn fixture(root: &Path, names: usize) {
    fixture::sources(root, names);
    let src = root.join("src");
    write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp", "third.cpp"]);
}

fn command(root: &Path, dir: &Path, budget: usize, reuse: bool) -> std::process::Command {
    fixture::command(proc::program(slip_bin()), root, dir, budget, reuse)
}

fn run(root: &Path, dir: &Path, budget: usize, reuse: bool, passes: &str) -> Value {
    let output = command(root, dir, budget, reuse).args(["--passes", passes]).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let summary = json::parse(&fs::read(dir.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    summary
}

fn checkpoint(dir: &Path, round: u64) -> PathBuf {
    dir.join(format!("rounds/site-ladders-{round}.json"))
}

// The pairs below are one-based driver steps (restore, original comparison).
// A hit still needs its own complete checkpoint, but no Verify run record.
fn check_steps(dir: &Path, summary: &Value, steps: usize, hits: &[(usize, usize)]) {
    let passes = rows(report(summary), "blame");
    assert_eq!(passes.len(), steps);
    let plan = Digest::from_hex(get_str(summary, "plan").unwrap()).unwrap();
    let store = Store::open(&dir.join("store"), Access::Shared).unwrap();
    let mut judged = Vec::new();
    for (i, pass) in passes.iter().enumerate() {
        let round = FIRST + i as u64;
        assert_eq!(get_u64(pass, "verify_round"), Some(round));
        let isolation = pass.get("isolation").unwrap();
        let source = hits.iter().find(|(step, _)| *step == i + 1).map(|&(_, from)| from);
        assert_eq!(get_u64(isolation, "reused_from"), source.map(|s| FIRST + s as u64 - 1));
        let record = store.latest_run_of_round(&plan, Phase::Verify, round).unwrap();
        assert_eq!(record.is_none(), source.is_some(), "verify round {round}");
        if let Some(source) = source {
            let control = &passes[source - 1];
            assert_eq!(get_str(isolation, "stage"), Some("restored"));
            assert_eq!(pass.get("overlay"), control.get("overlay"));
            assert_eq!(rows(pass, "refutations"), rows(control, "refutations"));
            assert!(rows(pass, "trial_elements").is_empty());
        } else {
            judged.push(round);
        }
        let doc = json::parse(&fs::read(checkpoint(dir, round)).unwrap()).unwrap();
        assert_eq!(get_u64(&doc, "verify_round"), Some(round));
        let ladder = doc.get("site_ladders").unwrap();
        assert_eq!(get_u64(ladder, "judge_rounds"), Some(judged.len() as u64));
        let prefix = rows(ladder, "blame");
        assert_eq!(prefix.len(), i + 1);
        assert_eq!(prefix[i].get("isolation"), Some(isolation));
    }
    let comparisons = rows(summary, "judge_passes");
    assert_eq!(comparisons, rows(&rows(summary, "rounds")[0], "judge_passes"));
    assert_eq!(
        comparisons.iter().map(|p| get_u64(p, "verify_round").unwrap()).collect::<Vec<_>>(),
        judged
    );
    assert_eq!(get_u64(summary, "judge_rounds"), Some(judged.len() as u64));
    assert_eq!(get_u64(summary, "m4.rq.judge.passes"), Some(judged.len() as u64));
}

fn strip_accounting(v: &mut Value) {
    match v {
        Value::Object(fields) => {
            fields.retain(|(key, _)| !matches!(key.as_str(), "judge_rounds" | "reused_from"));
            for (_, child) in fields {
                strip_accounting(child);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(strip_accounting),
        _ => {}
    }
}

fn published_image(dir: &Path, summary: &Value) -> (Vec<u8>, Vec<Vec<u8>>) {
    let store = Store::open(&dir.join("store"), Access::Shared).unwrap();
    let id = Digest::from_hex(get_str(summary, "overlay").unwrap()).unwrap();
    let bytes = store.read_object(Object::Overlay, &id).unwrap().unwrap();
    let overlay = Overlay::from_bytes(&bytes).unwrap();
    let blobs = overlay
        .files
        .iter()
        .filter(|f| f.post.content != f.pre.content)
        .map(|f| store.read_blob(&f.post.content).unwrap().unwrap())
        .collect();
    (bytes, blobs)
}

fn compare(root: &Path, names: usize, steps: usize, hits: &[(usize, usize)]) -> Value {
    fixture(root, names);
    compare_runs(root, names, steps, hits, "1").0
}

fn compare_runs(
    root: &Path,
    pins: usize,
    steps: usize,
    hits: &[(usize, usize)],
    passes: &str,
) -> (Value, Value) {
    let on = root.join("on");
    let off = root.join("off");
    // The final failed trial must have room to schedule the restore,
    // even if that restore ends up spending no comparison.
    let final_hit = hits.last().is_some_and(|&(step, _)| step == steps);
    let reused = run(root, &on, steps - hits.len() + usize::from(final_hit), true, passes);
    let fresh = run(root, &off, steps, false, passes);
    check_steps(&on, &reused, steps, hits);
    check_steps(&off, &fresh, steps, &[]);
    for key in [
        "plan",
        "overlay",
        "pins_added",
        "refutations",
        "sides",
        "changed_files",
        "frozen_observers",
    ] {
        assert_eq!(reused.get(key).unwrap(), fresh.get(key).unwrap(), "{key}");
    }
    assert_eq!(get_u64(&reused, "pins_added"), Some(pins as u64));
    assert_eq!(published_image(&on, &reused), published_image(&off, &fresh));
    let patch = fs::read(on.join("final.patch")).unwrap();
    assert!(!patch.is_empty());
    assert_eq!(patch, fs::read(off.join("final.patch")).unwrap());
    let mut a = report(&reused).clone();
    let mut b = report(&fresh).clone();
    strip_accounting(&mut a);
    strip_accounting(&mut b);
    assert_eq!(a, b, "ledger, element outcomes, blame and pins");
    (reused, fresh)
}

#[test]
fn wp529_harmful_alias_saves_one_judgment_and_reattributes_the_restored_control() {
    let root = test_root("wp529-single");
    let summary = compare(&root, 1, 6, &[(5, 3)]);
    let ladder = report(&summary);
    let passes = rows(ladder, "blame");
    let alias = &rows(ladder, "elements")[0];
    assert_eq!(get_str(alias, "kind"), Some("old_spelling_alias"));
    assert_eq!(get_str(alias, "state"), Some("refuted"));
    assert_eq!(get_u64(alias, "harmed"), Some(1));
    let [harm] = rows(&passes[3], "newly_rejected") else { panic!("expected one harmed reader") };
    assert_eq!(rows(harm, "elements"), std::slice::from_ref(alias.get("id").unwrap()));
    // The comparison agrees with step 3. Copying its attribution would
    // wrongly count the same rejection as new on the restored ledger.
    assert_eq!(rows(&passes[2], "newly_rejected").len(), 1);
    assert!(rows(&passes[4], "newly_rejected").is_empty());
}

#[test]
fn wp529_two_restores_reuse_one_control_then_accepted_pins_replace_it() {
    let root = test_root("wp529-successive");
    let summary = compare(&root, 4, 14, &[(6, 3), (9, 3), (13, 10)]);
    let ladder = report(&summary);
    let passes = rows(ladder, "blame");
    let advanced = &passes[9];
    assert_ne!(advanced.get("overlay"), passes[2].get("overlay"));
    assert_eq!(get_str(advanced.get("isolation").unwrap(), "stage"), Some("fresh_turn"));
    assert_eq!(rows(advanced, "trial_elements").len(), 2);
    for trial in rows(advanced, "trial_elements") {
        let element = &rows(ladder, "elements")[get_u64(trial, "element").unwrap() as usize];
        assert_eq!(get_str(element, "kind"), Some("hard_pin"));
        assert_eq!(get_str(element, "state"), Some("accepted"));
    }
}

#[test]
fn wp529_restart_after_control_judges_that_control_again() {
    use std::time::{Duration, Instant};
    let root = test_root("wp529-restart");
    fixture(&root, 1);
    let dir = root.join("run");
    let control = FIRST + 2;
    let mut child = command(&root, &dir, 5, true).spawn().unwrap();
    let path = checkpoint(&dir, control);
    let start = Instant::now();
    while !path.is_file()
        && child.try_wait().unwrap().is_none()
        && start.elapsed() < Duration::from_mins(1)
    {
        std::thread::sleep(Duration::from_millis(2));
    }
    child.kill().unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success() && !dir.join("summary.json").exists(), "{status:?}");
    let doc = json::parse(&fs::read(path).unwrap()).unwrap();
    let previous = &rows(doc.get("site_ladders").unwrap(), "blame")[2];
    assert_eq!(get_str(previous.get("isolation").unwrap(), "stage"), Some("control"));
    let plan_dir = fs::read_dir(dir.join("store/runs")).unwrap().next().unwrap().unwrap();
    let plan = Digest::from_hex(plan_dir.file_name().to_str().unwrap()).unwrap();
    let started = || {
        let store = Store::open(&dir.join("store"), Access::Shared).unwrap();
        let bytes = store.latest_run_of_round(&plan, Phase::Verify, control).unwrap().unwrap();
        RunRecord::from_bytes(&bytes).unwrap().run.started_unix_ns
    };
    let interrupted = started();
    // Same inputs, store and checkpoints, but the comparison was in memory.
    let summary = run(&root, &dir, 5, true, "1");
    assert_eq!(Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap(), plan);
    assert_ne!(started(), interrupted);
    check_steps(&dir, &summary, 6, &[(5, 3)]);
}

#[test]
fn wp529_a_split_after_two_restores_keeps_its_turns_and_deadlines() {
    use super::wp522::schedule;

    let root = test_root("wp529-deadlines");
    let summary = compare(&root, 5, 18, &[(6, 3), (9, 3), (13, 10), (17, 14)]);
    let passes = rows(report(&summary), "blame");
    for (i, pass) in passes.iter().enumerate() {
        let round = get_u64(pass, "verify_round").unwrap();
        let read =
            |run| json::parse(&fs::read(checkpoint(&root.join(run), round)).unwrap()).unwrap();
        let on = read("on");
        let off = read("off");
        let ladder = on.get("site_ladders").unwrap();
        assert_eq!(
            ladder.get("pin_schedule"),
            off.get("site_ladders").unwrap().get("pin_schedule"),
            "driver step {}",
            i + 1
        );
        // The fifth name leaves one pair still to split after two hits.
        // Its rollback and the fresh pin turn move both reservations back
        // one step without resetting the deadlines fixed at the split.
        match i + 1 {
            12 => assert_eq!(
                schedule(ladder),
                [(vec![3], 12, 14, 16, "split"), (vec![4], 12, 15, 18, "split")]
            ),
            13 => assert_eq!(
                schedule(ladder),
                [(vec![3], 12, 15, 16, "rollback"), (vec![4], 12, 16, 18, "rollback")]
            ),
            14..=16 => {
                let [trial] = rows(pass, "trial_elements") else { panic!("expected one trial") };
                assert_eq!(get_u64(trial, "element"), Some([12, 3, 4][i - 13]));
            }
            _ => (),
        }
    }
}

#[test]
fn wp529_clean_restore_publishes_and_banks_the_worker_round() {
    for passes in ["2", "1"] {
        let root = test_root("wp529-bank");
        let src = root.join("src");
        fixture::sources(&root, 1);
        // Keeping T0 also keeps the directive in legacy. That gives the
        // generated call a path to Name0 without the redundant alias, which
        // still breaks third.cpp. Only the pin survives isolation.
        let header = fs::read_to_string(src.join("def.h")).unwrap();
        fs::write(
            src.join("def.h"),
            format!(
                "namespace acme {{ inline int leftover() {{return 3;}} }}\n{header}\
             #ifndef THIRD\nnamespace legacy {{ using namespace acme; struct T0 {{}}; }}\n#endif\n"
            ),
        )
        .unwrap();
        let generated = fs::read_to_string(src.join("gen.inc")).unwrap();
        fs::write(src.join("gen.inc"), format!(
            "#ifdef PIN\nnamespace legacy {{ static_assert(sizeof(T0)>0); }}\n#else\n{generated}#endif\n"
        )).unwrap();
        fs::write(src.join("pin.cpp"), "#define PIN\n#include \"def.h\"\n#include \"gen.inc\"\n")
            .unwrap();
        write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp", "third.cpp", "pin.cpp"]);
        let (on, off) = compare_runs(&root, 1, 6, &[(6, 4)], passes);
        for (dir, summary, source) in [("on", &on, FIRST + 3), ("off", &off, FIRST + 5)] {
            let steps = rows(report(summary), "blame");
            assert!(rows(&steps[3], "refutations").is_empty());
            assert_eq!(get_str(steps[3].get("isolation").unwrap(), "stage"), Some("accepted"));
            assert_eq!(get_str(steps[4].get("isolation").unwrap(), "stage"), Some("harm"));
            assert_eq!(get_str(steps[5].get("isolation").unwrap(), "stage"), Some("restored"));
            assert_eq!(steps[3].get("overlay"), summary.get("overlay"));
            let gate = rows(summary, "rounds")[0].get("publication").unwrap();
            assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
            assert_eq!(get_u64(gate, "verify_round"), Some(source));
            if passes == "2" {
                let [first, next] = rows(summary, "passes") else { panic!("expected two passes") };
                assert_eq!(get_str(first, "state"), Some("banked"));
                assert_eq!(get_u64(first, "judge_round"), Some(source));
                assert_eq!(get_str(next, "state"), Some("no_advance"));
                assert_eq!(next.get("image"), first.get("image"));
                assert_eq!(first.get("image"), rows(&on, "passes")[0].get("image"));
                let id = Digest::from_hex(get_str(first, "image").unwrap()).unwrap();
                let store = Store::open(&root.join(dir).join("store"), Access::Shared).unwrap();
                let bytes = store.read_object(Object::Image, &id).unwrap().unwrap();
                let bank = slip_model::ImageObject::from_bytes(&bytes).unwrap();
                assert_eq!(bank.pass, 1);
                let overlay = |key| {
                    let bytes = store.read_object(Object::Overlay, &key).unwrap().unwrap();
                    Overlay::from_bytes(&bytes).unwrap()
                };
                // The bank rebinds the judged overlay to the flattened
                // edit set. Every other byte must still match the winner.
                let mut expected =
                    overlay(Digest::from_hex(get_str(summary, "overlay").unwrap()).unwrap());
                expected.edits = bank.flat;
                assert_eq!(overlay(bank.overlay), expected);
            }
        }
    }
}
