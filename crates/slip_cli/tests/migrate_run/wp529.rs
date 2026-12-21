//! WP-529. A restored control costs a driver step but no second comparison.
use super::wp463_ladders::{report, rows};
use super::*;

pub(super) const FIRST: u64 = 1 << 63;

// The rebuilt file needs the old names. Each alias also imports a better
// overload visible only in third.cpp. The static_assert there fails on a
// separate variable, so the diagnostic has no route to the responsible alias.
pub(super) fn fixture(root: &Path, names: usize) {
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let mut header = String::from(
        "struct Base {}; struct Child : Base {};\nnamespace legacy { inline int anchor(){return 4;} }\n",
    );
    let mut generated = String::new();
    let mut third = String::from("#define THIRD\n#include \"def.h\"\nusing namespace legacy;\n");
    for i in 0..names {
        writeln!(
            header,
            "#ifdef THIRD\nnamespace acme {{ constexpr int Name{i}(Child){{return 2;}} }}\n#endif\n\
             namespace legacy {{ inline int Name{i}(int){{return 1;}} }}"
        )
        .unwrap();
        writeln!(generated, "int value{i}=legacy::Name{i}(42);").unwrap();
        writeln!(
            third,
            "constexpr int Name{i}(Base){{return 1;}}\nconstexpr int v{i}=Name{i}(Child{{}});\nstatic_assert(v{i}==1);"
        ).unwrap();
    }
    fs::write(src.join("def.h"), header).unwrap();
    fs::write(src.join("gen.inc"), generated).unwrap();
    fs::write(src.join("third.cpp"), third).unwrap();
    fs::write(
        src.join("m.cpp"),
        "#include \"def.h\"\n#include \"gen.inc\"\nnamespace legacy {int spare;}\n",
    )
    .unwrap();
    fs::write(root.join("policy"), "stay legacy::anchor\n").unwrap();
    write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp", "third.cpp"]);
}

fn command(root: &Path, dir: &Path, budget: usize, reuse: bool) -> std::process::Command {
    fs::create_dir_all(dir).unwrap();
    let src = root.join("src");
    let mut cmd = proc::program(slip_bin());
    cmd.env("SLIP_HARNESS", "1").env_remove("SLIP_TEST_NO_RESTORE_REUSE");
    if !reuse {
        cmd.env("SLIP_TEST_NO_RESTORE_REUSE", "1");
    }
    cmd.args([
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--site-ladders",
        "--judge-rounds",
    ])
    .arg(budget.to_string())
    .arg("--db")
    .arg(src.join("compile_commands.json"))
    .arg("--owned")
    .arg(&src)
    .arg("--policy")
    .arg(root.join("policy"))
    .arg("--rebuilt")
    .arg(src.join("gen.inc"))
    .arg("--store")
    .arg(dir.join("store"))
    .arg("--rounds-dir")
    .arg(dir.join("rounds"))
    .arg("--summary")
    .arg(dir.join("summary.json"))
    .arg("--patch")
    .arg(dir.join("final.patch"))
    .arg("--relative-to")
    .arg(&src);
    cmd
}

pub(super) fn run(root: &Path, dir: &Path, budget: usize, reuse: bool) -> Value {
    let output = command(root, dir, budget, reuse).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let summary = json::parse(&fs::read(dir.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    summary
}

pub(super) fn checkpoint(dir: &Path, round: u64) -> PathBuf {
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
    let on = root.join("on");
    let off = root.join("off");
    // Give each search exactly its physical comparison count, plus
    // the two unspent terminal checks reserved on entry to isolation.
    let reused = run(root, &on, steps - hits.len() + 2, true);
    let fresh = run(root, &off, steps + 2, false);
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
    assert_eq!(get_u64(&reused, "pins_added"), Some(names as u64));
    assert_eq!(published_image(&on, &reused), published_image(&off, &fresh));
    let patch = fs::read(on.join("final.patch")).unwrap();
    assert!(!patch.is_empty());
    assert_eq!(patch, fs::read(off.join("final.patch")).unwrap());
    let mut a = report(&reused).clone();
    let mut b = report(&fresh).clone();
    strip_accounting(&mut a);
    strip_accounting(&mut b);
    assert_eq!(a, b, "ledger, element outcomes, blame and pins");
    reused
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

const RESTORES: &[(usize, usize)] = &[(6, 3), (9, 3), (12, 3), (17, 15)];

pub(super) fn four_alias_verdict(dir: &Path, summary: &Value) {
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(summary, "pins_added"), Some(4));
    assert_eq!(get_u64(summary, "judge_rounds"), Some(14));
    assert_eq!(get_u64(&rows(summary, "rounds")[0], "movers"), Some(1));
    assert_eq!(
        fs::read(dir.join("final.patch")).unwrap(),
        b"--- m.cpp\n+++ m.cpp\n@@ -1,3 +1,3 @@\n #include \"def.h\"\n #include \"gen.inc\"\n-namespace legacy {int spare;}\n+namespace acme {int spare;}\n"
    );
    let ladder = report(summary);
    let elements = rows(ladder, "elements");
    let aliases = elements
        .iter()
        .filter(|e| get_str(e, "kind") == Some("old_spelling_alias"))
        .collect::<Vec<_>>();
    assert_eq!(aliases.len(), 4);
    assert!(aliases.iter().all(|e| get_str(e, "state") == Some("refuted")));
    let passes = rows(ladder, "blame");
    assert_eq!(passes.len(), 18);
    for &(step, original) in RESTORES {
        let restored = &passes[step - 1];
        let control = &passes[original - 1];
        assert_eq!(restored.get("overlay"), control.get("overlay"));
        assert_eq!(
            restored.get("isolation").unwrap().get("reused_from"),
            control.get("verify_round")
        );
    }
    // Pending aliases keep the pin-free control through three restores.
    // The first pins change the context of the fourth alias. Its retry
    // loses in isolation and the last pin depends on those exact ids.
    let advanced = &passes[12];
    assert_ne!(advanced.get("overlay"), passes[2].get("overlay"));
    assert_ne!(passes[13].get("overlay"), advanced.get("overlay"));
    assert_eq!(passes[14].get("overlay"), advanced.get("overlay"));
    let parents: Vec<_> = rows(advanced, "trial_elements")
        .iter()
        .map(|row| row.get("element").unwrap().clone())
        .collect();
    assert_eq!(parents.len(), 3);
    let [retry] = rows(&passes[13], "trial_elements") else { panic!() };
    let [solo] = rows(&passes[15], "trial_elements") else { panic!() };
    assert_eq!(retry.get("element"), solo.get("element"));
    assert_eq!(get_u64(solo, "harmed"), Some(1));
    let retried = &elements[get_u64(retry, "element").unwrap() as usize];
    assert_eq!(get_str(retried, "kind"), Some("old_spelling_alias"));
    assert_eq!(rows(retried, "birth_context"), parents);
    let [last] = rows(&passes[17], "trial_elements") else { panic!() };
    let pin = &elements[get_u64(last, "element").unwrap() as usize];
    assert_eq!(rows(pin, "birth_context"), parents);
    for trial in [advanced, &passes[17]].into_iter().flat_map(|p| rows(p, "trial_elements")) {
        let element = &elements[get_u64(trial, "element").unwrap() as usize];
        assert_eq!(get_str(element, "kind"), Some("hard_pin"));
        assert_eq!(get_str(element, "state"), Some("accepted"));
    }
}

#[test]
fn wp529_three_restores_reuse_one_control_then_accepted_pins_replace_it() {
    let root = test_root("wp529-successive");
    let summary = compare(&root, 4, 18, RESTORES);
    four_alias_verdict(&root.join("on"), &summary);
}

#[test]
fn wp542_eleven_judgments_leave_an_unjudged_withdrawal_unpublished() {
    let root = test_root("wp542-eleven");
    fixture(&root, 4);
    let dir = root.join("on");
    let out = command(&root, &dir, 11, true).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let summary = json::parse(&fs::read(dir.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("incomplete_verification"));
    assert_eq!(get_u64(&summary, "judge_rounds"), Some(11));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
    assert!(rows(&summary, "changed_files").is_empty());
    assert!(fs::read(dir.join("final.patch")).unwrap().is_empty());
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(false)));
    let ladder = report(&summary);
    let last = rows(ladder, "blame").last().unwrap();
    assert_eq!(last.get("verify_round"), gate.get("verify_round"));
    assert_eq!(rows(last, "no_verdict").len(), 2);
    let [trial] = rows(last, "trial_elements") else { panic!() };
    assert_eq!(get_u64(trial, "element"), Some(13));
    let withdrawal = &rows(ladder, "elements")[13];
    assert_eq!(get_str(withdrawal, "kind"), Some("withdrawal"));
    assert_eq!(get_str(withdrawal, "state"), Some("trial"));
}

#[test]
fn wp529_restart_after_control_judges_that_control_again() {
    let root = test_root("wp529-restart");
    fixture(&root, 1);
    let dir = root.join("run");
    let control = FIRST + 2;
    let doc = interrupt(&root, &dir, 7, control);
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
    let summary = run(&root, &dir, 7, true);
    assert_eq!(Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap(), plan);
    assert_ne!(started(), interrupted);
    check_steps(&dir, &summary, 6, &[(5, 3)]);
}

pub(super) fn interrupt(root: &Path, dir: &Path, budget: usize, control: u64) -> Value {
    use std::time::{Duration, Instant};
    let mut child = command(root, dir, budget, true).spawn().unwrap();
    let path = checkpoint(dir, control);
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
    json::parse(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn wp543_four_harmful_aliases_reserve_the_last_withdrawal_check() {
    let root = test_root("wp543-harmful-aliases");
    fixture(&root, 4);
    let dir = root.join("on");
    let output = command(&root, &dir, 11, true).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let summary = json::parse(&fs::read(dir.join("summary.json")).unwrap()).unwrap();
    let ladder = report(&summary);

    // Two restored controls cost no judgments. The nine comparisons spent
    // searching leave one for the reset and one for the m.cpp withdrawal.
    let attempts = rows(ladder, "blame");
    assert_eq!(attempts.len(), 13);
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(9));
    assert_eq!(get_u64(ladder, "terminal_verify_round"), Some(FIRST + 11));
    let withdrawal = ladder.get("withdrawal").unwrap();
    let [event] = rows(withdrawal, "events") else { panic!("{withdrawal:?}") };
    assert_eq!(event.get("verify_round"), ladder.get("terminal_verify_round"));
    let last = &attempts[12];
    assert_eq!(get_u64(last, "verify_round"), Some(FIRST + 12));
    assert_eq!(
        rows(withdrawal, "recheck_rounds"),
        std::slice::from_ref(last.get("verify_round").unwrap())
    );
    let [trial] = rows(last, "trial_elements") else { panic!("{last:?}") };
    assert_eq!(trial.get("element"), event.get("element"));
    assert!(rows(last, "no_verdict").is_empty());
    let overlay = Digest::from_hex(get_str(last, "overlay").unwrap()).unwrap();
    let shards = wp515::shards(&dir, &summary, FIRST + 12);
    assert_eq!(shards.len(), 2);
    for shard in shards {
        assert_eq!(shard.binding.unwrap().overlay, Some(overlay));
    }

    // The last comparison rejects m.cpp. No further withdrawal is tried.
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("verify_round"), last.get("verify_round"));
    assert!(rows(gate, "missing").is_empty());
    let [reader] = rows(gate, "rejected") else { panic!("{gate:?}") };
    assert!(get_str(reader, "main").unwrap().ends_with("/m.cpp"));
    let end = ladder.get("end_state").unwrap();
    assert_eq!(
        rows(end, "rejected_readers"),
        std::slice::from_ref(reader.get("observer").unwrap())
    );
    assert_eq!(end.get("published"), Some(&Value::Bool(false)));
    assert_eq!(get_str(&summary, "stop_reason"), Some("verify_rejected"));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
    assert!(fs::read(dir.join("final.patch")).unwrap().is_empty());
}
