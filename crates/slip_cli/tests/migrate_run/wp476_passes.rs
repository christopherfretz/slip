//! Bank, retry, and the T(0) gate on real Kiln workers.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::rows;
use super::*;

const SIMPLE: &str = "namespace legacy { int f() {return 42;} } int main() {return legacy::f();}\n";
const TWO: &[&str] = &["--site-ladders", "--passes", "2", "--assert-flatten-i4"];

fn run(root: &Path, src: &str, options: &[&str]) -> Value {
    run_with_options(root, "3", src, "", &[], options)
}

fn check_bound(summary: &Value) {
    assert!(get_u64(summary, "sweeps").unwrap() <= get_u64(summary, "sweep_bound").unwrap());
}

#[test]
fn wp476_requires_ladders_and_positive_limit() {
    for extra in [&["--passes", "2"][..], &["--site-ladders", "--passes", "0"][..]] {
        let mut args = os(&[
            "migrate",
            "run",
            "--from",
            "legacy",
            "--to",
            "acme",
            "--owned",
            ".",
            "--db",
            "missing.json",
        ]);
        args.extend(os(extra));
        let (code, _, err) = run_slip_env(&args, Some("1"));
        assert_ne!(code, 0);
        assert!(err.contains("--passes"), "{err}");
    }
}

#[test]
fn wp476_one_pass_and_no_gain_preserve_published_objects() {
    let root = test_root("wp476-no-gain");
    let one = run(&root, SIMPLE, &["--site-ladders"]);
    let bytes = fs::read(root.join("final.patch")).unwrap();
    assert!(!bytes.is_empty());
    for (limit, extra) in [("1", false), ("5", true)] {
        let result =
            run(&root, SIMPLE, &["--site-ladders", "--passes", limit, "--assert-flatten-i4"]);
        for field in
            ["overlay", "stop_reason", "plan_state", "sides", "stayer_census", "changed_files"]
        {
            assert_eq!(one.get(field), result.get(field), "{field}");
        }
        let before = &rows(&one, "rounds")[0];
        let after = &rows(&result, "rounds")[0];
        assert_eq!(before.get("edit_set_id"), after.get("edit_set_id"));
        assert_eq!(before.get("site_ladders"), after.get("site_ladders"));
        assert_eq!(bytes, fs::read(root.join("final.patch")).unwrap());
        if extra {
            let [first, last] = rows(&result, "passes") else { panic!("{result:?}") };
            assert_eq!(first.get("image"), last.get("image"));
            assert_eq!(get_str(last, "state"), Some("no_advance"));
            assert_eq!(get_u64(last, "movers_gained"), Some(0));
            check_bound(&result);
        } else {
            assert!(result.get("passes").is_none());
        }
    }
}

#[test]
fn wp476_one_parse_job_per_command_for_judge_and_next_survey() {
    let root = test_root("wp476-one-job");
    let result =
        run_with_options(&root, "3", SIMPLE, "", &[("b.cpp", "int b() {return 1;}\n")], TWO);
    let plan = get_str(&result, "plan").unwrap();
    let mut runs: Vec<_> = fs::read_dir(root.join("store/runs").join(plan))
        .unwrap()
        .map(|f| RunRecord::from_bytes(&fs::read(f.unwrap().path()).unwrap()).unwrap())
        .collect();
    runs.sort_by_key(|r| r.run.started_unix_ns);
    assert_eq!(runs.len(), 4, "{runs:?}");
    let mut observers = std::collections::BTreeMap::new();
    for run in &runs {
        assert_eq!(run.jobs.len(), 2);
        for j in &run.jobs {
            *observers.entry(j.observer).or_insert(0) += 1;
            assert!(j.shard.is_some());
        }
    }
    assert_eq!(observers.values().copied().collect::<Vec<_>>(), [4, 4]);
    assert_eq!(
        runs.iter().map(|r| r.run.phase).collect::<Vec<_>>(),
        [Phase::Map, Phase::Map, Phase::Verify, Phase::Map]
    );
    assert_eq!(get_u64(&result, "sweeps"), Some(4));
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let id = Digest::from_hex(get_str(&rows(&result, "passes")[0], "image").unwrap()).unwrap();
    for j in &runs[3].jobs {
        let shard = slip_model::Shard::from_bytes(
            &store.read_shard(&runs[3].run.plan, Phase::Map, 2, &j.observer).unwrap().unwrap(),
        )
        .unwrap();
        assert_eq!(shard.base_image, Some(id));
    }
}

#[test]
fn wp476_only_the_winning_survey_reaches_the_next_pass() {
    let root = test_root("wp476-refuted");
    let src = "namespace legacy { int f() { return 0; } }\n#define XX(x) (#x, x)\nint main() { return XX(legacy::f()); }\nnamespace legacy { struct S {}; int other(S) { return 1; } }\n";
    let result = run(&root, src, TWO);
    let [first, next] = rows(&result, "passes") else { panic!("{result:?}") };
    assert_eq!(get_u64(first, "sweeps"), Some(3));
    assert_eq!(get_u64(first.get("refuted_by_cause").unwrap(), "diagnostic"), Some(1));
    assert_eq!(get_u64(next.get("refuted_by_cause").unwrap(), "diagnostic"), Some(1));
    let round = &rows(&result, "rounds")[0];
    let [rejected, banked] = rows(round.get("site_ladders").unwrap(), "blame") else { panic!() };
    assert_ne!(rejected.get("overlay"), banked.get("overlay"));
    assert_eq!(first.get("judge_round"), banked.get("verify_round"));
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let plan = Digest::from_hex(get_str(&result, "plan").unwrap()).unwrap();
    let run =
        RunRecord::from_bytes(&store.latest_run_of_round(&plan, Phase::Map, 2).unwrap().unwrap())
            .unwrap();
    let observer = run.jobs[0].observer;
    let inputs = |phase, round| {
        slip_model::Shard::from_bytes(
            &store.read_shard(&plan, phase, round, &observer).unwrap().unwrap(),
        )
        .unwrap()
        .inputs
    };
    assert_eq!(
        inputs(Phase::Map, 2),
        inputs(Phase::Verify, get_u64(banked, "verify_round").unwrap())
    );
    assert_ne!(
        inputs(Phase::Map, 2),
        inputs(Phase::Verify, get_u64(rejected, "verify_round").unwrap())
    );
    assert_eq!(get_u64(result.get("stayer_census").unwrap(), "stayers"), Some(1));
    check_bound(&result);
}

#[test]
fn wp476_final_gate_replays_the_origin_and_drops_the_suffix() {
    let root = test_root("wp476-replay");
    let src = "namespace acme { using S=int; }\nnamespace legacy { struct S; int other(){return 0;} }\nint main(){return legacy::other();}\n";
    let result = run(&root, src, TWO);
    let [first, second] = rows(&result, "passes") else { panic!("{result:?}") };
    assert_ne!(first.get("image"), second.get("image"));
    let replay = &rows(&result, "replays")[0];
    assert_eq!(get_str(replay, "action"), Some("step_back"));
    let hit = &rows(replay, "refuted")[0];
    assert_eq!(get_u64(hit, "pass"), Some(1));
    assert_eq!(get_u64(hit, "rung"), Some(1));
    assert_eq!(
        get_u64(hit.get("site").unwrap(), "lo"),
        Some(src.find("legacy::other").unwrap() as u64)
    );
    assert!(!rows(replay, "dropped").is_empty());
    assert!(rows(replay, "dropped").iter().all(|v| get_u64(v, "pass") == Some(2)));
    let last = rows(&result, "rounds").last().unwrap();
    let gate = last.get("publication").unwrap();
    assert!(rows(gate, "rejected").is_empty());
    assert!(get_u64(gate, "verify_round") > get_u64(second, "judge_round"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("acme::other()"), "{patch}");
    wp343_compile_image(
        "wp476-replay",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
    check_bound(&result);
}
