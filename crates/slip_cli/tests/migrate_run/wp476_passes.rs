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
    let src = "namespace legacy { int f() { return 0; } }\n#define DISCARD_PASTE(...)\n#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)\nint main() { return XX(legacy::f()); }\nnamespace legacy { struct S {}; int other(S) { return 1; } }\n";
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
    // One replan within pass 1. Map 2 still sees the source tree.
    // Map 3 is the first read of the banked image for pass 2.
    assert_eq!(get_u64(round, "round"), Some(2));
    let run =
        RunRecord::from_bytes(&store.latest_run_of_round(&plan, Phase::Map, 3).unwrap().unwrap())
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
        inputs(Phase::Map, 3),
        inputs(Phase::Verify, get_u64(banked, "verify_round").unwrap())
    );
    assert_ne!(
        inputs(Phase::Map, 3),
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

const TEMPLATE: &str = "namespace legacy { template<class T> int f(T*){return 0;} }";
const SHARED: &str = "#define FUN ::legacy::f\nstatic int use(){return FUN(legacy::h());}\n";

// Looking up h before FUN lets one reader report the second unrooted
// spelling even while the other reader still rejects the macro.
const STAGED: &str =
    "#define FUN ::legacy::f\nstatic int use(){auto v=legacy::h();return FUN(v);}\n";

fn shared(
    root: &Path,
    limit: &str,
    header: &str,
    b: &str,
    policy: &str,
    options: &[&str],
) -> Value {
    let command = |decl: &str, shadow: &str| {
        format!(
            "{decl}\nnamespace legacy {{ inline int* h(){{return nullptr;}} }}\nnamespace sub {{ namespace acme {{{shadow}}}\n#include \"shared.h\"\n}}\n"
        )
    };
    run_with_options(
        root,
        limit,
        &command(TEMPLATE, ""),
        policy,
        &[("b.cpp", &command(b, " int h(); ")), ("shared.h", header)],
        options,
    )
}

fn shared_site(sites: &Value, at: u64) -> &Value {
    rows(sites, "sites")
        .iter()
        .find(|s| {
            get_str(s, "path").is_some_and(|p| p.ends_with("/shared.h"))
                && get_u64(s, "lo") == Some(at)
        })
        .unwrap()
}

fn fun(sites: &Value) -> &Value {
    shared_site(sites, 12)
}

fn shared_choices<'a>(report: &'a Value, header: &str, second_trial: usize) -> &'a Value {
    let ladder = rows(report, "rounds")[0].get("site_ladders").unwrap();
    let trials = rows(ladder, "blame");
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(second_trial as u64 + 2));
    assert_eq!(trials.len(), second_trial + 2);
    let [replan] = rows(ladder, "replans") else { panic!() };
    let [pin] = rows(ladder, "pins") else { panic!() };
    assert_eq!(get_u64(pin, "lo"), Some(12));
    assert_eq!(get_u64(replan, "verify_round"), get_u64(pin, "verify_round"));
    assert_eq!(pin.get("verify_round"), trials[1].get("verify_round"));
    let [element] = rows(ladder, "elements") else { panic!() };
    assert_eq!(get_str(element, "state"), Some("accepted"));
    assert_eq!(get_u64(ladder, "pins_reverted"), Some(0));
    // The pin leaves h's context unchanged. Each unrooted write is
    // rejected exactly once, even when both failures precede the replan.
    let lo = header.find("legacy::h").unwrap() as u64;
    let h = shared_site(ladder, lo);
    assert_eq!(get_u64(h, "candidates"), Some(3));
    assert_eq!(get_u64(h, "rung"), Some(3));
    let [skipped] = rows(ladder, "ledger_skips") else { panic!() };
    assert_eq!(get_u64(skipped, "lo"), Some(lo));
    assert_eq!(skipped.get("path"), h.get("path"));
    let failed = rows(h, "refutations");
    assert_eq!(failed.len(), 2);
    for (row, (trial, rung)) in failed.iter().zip([(0, 1), (second_trial, 2)]) {
        assert_eq!(row.get("verify_round"), trials[trial].get("verify_round"));
        assert_eq!(get_u64(row, "rung"), Some(rung));
    }
    ladder
}

// With the nested call, lookup of FUN masks the second h diagnostic
// until f is pinned. The shadow h returns int, so the template still
// fails at its origin and the pin must leave before another choice.
#[test]
fn wp476_shared_replan_cannot_spend_a_fifth_choice_at_four() {
    let root = test_root("wp476-gain-limit");
    let result = shared(&root, "4", SHARED, TEMPLATE, "", &["--site-ladders"]);
    let ladder = rows(&result, "rounds")[0].get("site_ladders").unwrap();
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(4));
    let [first, origin, failed, _, terminal, confirmed] = rows(ladder, "blame") else { panic!() };
    let [apply, undo] = rows(ladder, "replans") else { panic!() };
    assert!(rows(ladder, "pins").is_empty());
    let [pin] = rows(origin, "pins") else { panic!() };
    let [element] = rows(ladder, "elements") else { panic!() };
    assert_eq!(get_u64(pin, "lo"), Some(12));
    assert_eq!(get_str(pin, "repair"), Some("hard_pin"));
    assert_eq!(pin.get("verify_round"), origin.get("verify_round"));
    assert_eq!(apply.get("verify_round"), pin.get("verify_round"));
    assert_eq!(rows(apply, "pins"), std::slice::from_ref(pin.get("key").unwrap()));
    assert_eq!(undo.get("verify_round"), failed.get("verify_round"));
    assert!(rows(undo, "pins").is_empty());
    assert_eq!(get_str(element, "state"), Some("reverted"));
    assert_eq!(get_u64(ladder, "pins_reverted"), Some(1));
    assert_eq!(get_u64(&result, "pins_added"), Some(0));
    let h = shared_site(ladder, 52);
    assert_eq!(get_u64(h, "candidates"), Some(3));
    assert_eq!(get_u64(h, "rung"), Some(0));
    let [initial] = rows(h, "refutations") else { panic!() };
    assert_eq!(initial.get("verify_round"), first.get("verify_round"));
    assert_eq!(get_u64(initial, "rung"), Some(1));
    // The second rejected write belongs to the discarded map. Its
    // evidence remains in the ledger even after restoring the baseline.
    for lo in [12, 52] {
        assert!(rows(ladder.get("ledger").unwrap(), "refuted").iter().any(|e| {
            e.get("verify_round") == failed.get("verify_round")
                && get_u64(e.get("site").unwrap(), "lo") == Some(lo)
                && get_str(e, "quality") == Some("root")
        }));
    }
    assert_eq!(ladder.get("terminal_baseline"), origin.get("verify_round"));
    assert_eq!(ladder.get("terminal_verify_round"), terminal.get("verify_round"));
    assert!(!rows(terminal, "refutations").is_empty());
    assert!(rows(confirmed, "refutations").is_empty());
    assert_eq!(confirmed.get("overlay"), result.get("overlay"));
    assert_eq!(get_str(&result, "stop_reason"), Some("base_verified"));
    assert!(rows(result.get("sides").unwrap(), "movers").is_empty());
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

// The read-only overload keeps legacy::f visible to the unedited macro, so
// the first pin of f leaves the same complaint at the same place. It must
// leave again and let the next repair of that place run. Without the
// overload the complaint changes and the pin stays.
#[test]
fn wp510_repeated_complaint_reverts_the_pin_and_runs_the_next_repair() {
    let root = test_root("wp510-repeated");
    fs::create_dir_all(root.join("src/dep")).unwrap();
    let only = "namespace legacy { template<class T> int f(T**); }\n";
    fs::write(root.join("src/dep/f.h"), only).unwrap();
    let command = |shadow: &str| {
        format!(
            "#include \"dep/f.h\"\n{TEMPLATE}\nnamespace legacy {{ inline int* h(){{return nullptr;}} }}\nnamespace sub {{ namespace acme {{{shadow}}}\n#include \"shared.h\"\n}}\n"
        )
    };
    let files = [("b.cpp", &*command(" int h(); ")), ("shared.h", SHARED)];
    let result = run_with_options(&root, "4", &command(""), "", &files, &["--site-ladders"]);
    let ladder = wp463_ladders::report(&result);
    let blame = rows(ladder, "blame");
    assert_eq!(blame.len(), 4);
    let messages = |i: usize| -> std::collections::BTreeSet<_> {
        rows(&blame[i], "refutations")
            .iter()
            .filter(|r| r.get("target").and_then(|t| get_u64(t, "lo")) == Some(12))
            .map(|r| get_str(r.get("evidence").unwrap(), "message").unwrap())
            .collect()
    };
    assert_eq!(
        messages(0),
        std::collections::BTreeSet::from(["no matching function for call to 'f'"])
    );
    assert_eq!(messages(1), messages(0));
    let [useless, next] = rows(ladder, "elements") else { panic!() };
    for (element, round, kind, state) in
        [(useless, 0, "co_location", "reverted"), (next, 2, "hard_pin", "accepted")]
    {
        assert_eq!(element.get("verify_round"), blame[round].get("verify_round"));
        assert_eq!(get_str(element, "kind"), Some(kind));
        assert_eq!(get_str(element, "state"), Some(state));
        assert_eq!(get_u64(element, "harmed"), Some(0));
    }
    assert_eq!(get_u64(ladder, "pins_reverted"), Some(1));
    assert!(rows(ladder, "unrepaired").is_empty());
    let [_, undo, _] = rows(ladder, "replans") else { panic!() };
    assert_eq!(undo.get("verify_round"), blame[1].get("verify_round"));
    assert!(rows(undo, "pins").is_empty());
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert_eq!(rows(result.get("sides").unwrap(), "movers").len(), 1);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(patch.matches("+namespace acme { inline int* h(){return nullptr;} }").count(), 2);
    assert!(patch.contains("+static int use(){return FUN(::acme::h());}"), "{patch}");
    assert!(!patch.contains("+#define FUN"), "{patch}");
}

#[test]
fn wp476_two_observers_gain_the_repaired_macro_from_the_banked_tree() {
    let root = test_root("wp476-gain");
    let one = shared(&root, "5", STAGED, TEMPLATE, "", &["--site-ladders"]);
    let first_patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(first_patch.contains("auto v=::acme::h();return FUN(v);"));
    assert!(!first_patch.contains("+#define FUN"));
    let result = shared(&root, "5", STAGED, TEMPLATE, "", TWO);
    let [first, second] = rows(&result, "rounds") else { panic!("{result:?}") };
    assert_eq!(first.get("edit_set_id"), rows(&one, "rounds")[0].get("edit_set_id"));
    let ladder = shared_choices(&result, STAGED, 1);
    let site = fun(ladder);
    assert_eq!(get_u64(site, "rung"), Some(0));
    assert_eq!(get_u64(site, "candidates"), Some(0));
    assert_eq!(rows(site, "classes")[0].as_str(), Some("unedited"));
    assert_eq!(rows(&rows(ladder, "pins")[0], "classes")[0].as_str(), Some("proposed"));
    for rung in [1, 0] {
        assert!(rows(site, "refutations").iter().any(|r| get_u64(r, "rung") == Some(rung)));
    }
    assert_eq!(get_str(&rows(ladder, "pins")[0], "repair"), Some("hard_pin"));
    assert_eq!(get_u64(fun(second.get("site_ladders").unwrap()), "rung"), Some(1));
    let [a, b] = rows(&result, "passes") else { panic!() };
    for pass in [a, b] {
        assert_eq!(get_u64(pass, "movers_gained"), Some(1));
        assert_eq!(get_str(pass, "state"), Some("banked"));
    }
    let gate = second.get("publication").unwrap();
    assert!(get_u64(gate, "verify_round") > get_u64(b, "judge_round"));
    assert!(rows(gate, "rejected").is_empty() && rows(&result, "replays").is_empty());
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let load = |obj, id| store.read_object(obj, &Digest::from_hex(id).unwrap()).unwrap().unwrap();
    let bank =
        slip_model::ImageObject::from_bytes(&load(Object::Image, get_str(b, "image").unwrap()))
            .unwrap();
    assert_eq!(bank.base.unwrap().to_string(), get_str(a, "image").unwrap());
    assert_eq!(bank.flat.to_string(), get_str(second, "edit_set_id").unwrap());
    assert_eq!(bank.overlay.to_string(), get_str(&result, "overlay").unwrap());
    let overlay =
        Overlay::from_bytes(&load(Object::Overlay, get_str(&result, "overlay").unwrap())).unwrap();
    let f = &overlay.files[overlay.find(root.join("src/shared.h").as_os_str().as_bytes()).unwrap()];
    assert_eq!(f.pre.content, content_digest(STAGED.as_bytes()));
    let expected = STAGED.replace("::legacy::f", "::acme::f").replace("legacy::h", "::acme::h");
    assert_eq!(store.read_blob(&f.post.content).unwrap().unwrap(), expected.as_bytes());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("+#define FUN ::acme::f")
            && patch.contains("+static int use(){auto v=::acme::h();return FUN(v);}")
    );
    wp343_compile_image(
        "wp476-gain",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp"],
        &patch,
    );
    assert_eq!(get_u64(&result, "sweeps"), Some(8));
    check_bound(&result);
}

#[test]
fn wp476_every_choice_refutes_and_confirmation_stays_within_the_bound() {
    let root = test_root("wp476-bound");
    let src = "namespace acme { inline int f(int) {return 9;} }\nnamespace legacy { inline int f(long x) {return x;} }\nnamespace legacy { template<class T> inline int call(T x) { return f(x); } }\nnamespace legacy { int unrelated() { return 3; } }\nint main() { return legacy::call(3) - legacy::unrelated(); }\n";
    let result = run(&root, src, &["--site-ladders", "--passes"]);
    let [no_gain] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(no_gain, "state"), Some("no_advance"));
    assert_eq!(get_u64(&result, "sweeps"), Some(7));
    let ladder = rows(&result, "rounds")[0].get("site_ladders").unwrap();
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(3));
    let (choices, checks) = rows(ladder, "blame").split_at(3);
    for b in choices {
        assert!(
            get_u64(b, "sites_refuted").unwrap() + get_u64(b, "units_refuted").unwrap() > 0,
            "{b:?}"
        );
    }
    // Choice three refutes the forwarder. The terminal comparison
    // restores the preceding image with the declaration pin. Only
    // withdrawal can clear the unresolved call in that image.
    let [terminal, confirmation] = checks else { panic!() };
    assert_eq!(ladder.get("terminal_baseline"), choices[1].get("verify_round"));
    assert_eq!(terminal.get("verify_round"), ladder.get("terminal_verify_round"));
    assert_eq!(terminal.get("overlay"), choices[1].get("overlay"));
    assert_eq!(rows(terminal, "refutations"), rows(&choices[1], "refutations"));
    assert_eq!(
        rows(ladder.get("withdrawal").unwrap(), "recheck_rounds"),
        std::slice::from_ref(confirmation.get("verify_round").unwrap())
    );
    assert_eq!(confirmation.get("overlay"), result.get("overlay"));
    assert!(rows(confirmation, "refutations").is_empty());
    assert_eq!(get_str(&result, "stop_reason"), Some("base_verified"));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    check_bound(&result);

    // One more judgment clears the co-location and banks the independent move.
    let longer = run_with_options(&root, "4", src, "", &[], &["--site-ladders", "--passes"]);
    let [first, next] = rows(&longer, "passes") else { panic!() };
    assert_eq!(get_str(first, "state"), Some("banked"));
    assert_eq!(get_u64(first, "movers_gained"), Some(1));
    assert_eq!(get_str(next, "state"), Some("no_advance"));
    assert_eq!(get_u64(&longer, "sweeps"), Some(10));
    let fresh = rows(&longer, "rounds")[0].get("site_ladders").unwrap();
    assert_eq!(get_u64(fresh, "judge_rounds"), Some(4));
    let [_, forwarder, pin] = rows(fresh, "elements") else { panic!() };
    assert_eq!(get_str(forwarder, "kind"), Some("forwarder"));
    assert_eq!(get_str(forwarder, "state"), Some("refuted"));
    assert_eq!(get_str(pin, "kind"), Some("co_location"));
    assert_eq!(get_str(pin, "state"), Some("accepted"));
    let (accepted, attempts) = rows(fresh, "blame").split_last().unwrap();
    assert_eq!(attempts.len(), choices.len());
    for (left, right) in attempts.iter().zip(choices) {
        assert_eq!(rows(left, "refutations"), rows(right, "refutations"));
    }
    assert_eq!(accepted.get("verify_round"), first.get("judge_round"));
    assert_eq!(accepted.get("overlay"), longer.get("overlay"));
    assert!(rows(accepted, "refutations").is_empty());
    assert!(
        fs::read_to_string(root.join("final.patch"))
            .unwrap()
            .contains("+namespace acme { int unrelated")
    );
    check_bound(&longer);
}

// Preserve the whole published report except the extra pass summary
// and run-dependent resource measurements.
fn published(mut report: Value) -> Value {
    fn strip_costs(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                fields.retain(|(k, _)| {
                    !matches!(
                        k.as_str(),
                        "wall_ns" | "verify_cpu_ns" | "peak_rss_sum" | "peak_rss_max"
                    )
                });
                for (_, v) in fields {
                    strip_costs(v);
                }
            }
            Value::Array(items) => items.iter_mut().for_each(strip_costs),
            _ => {}
        }
    }
    let Value::Object(fields) = &mut report else { panic!() };
    fields.retain(|(key, _)| {
        !matches!(key.as_str(), "passes" | "replays" | "sweeps" | "sweep_bound")
    });
    strip_costs(&mut report);
    report
}

fn withdraw_then_try(root: &Path, good: &str, limit: &str, options: &[&str]) -> Value {
    let main = r#"#define BAD
#include "common.h"
int bad() { return legacy::call(3); }
namespace legacy { int private_move() {return 0;} }
"#;
    let common = r"#ifdef BAD
namespace acme { inline int f(int) {return 9;} }
namespace legacy { inline int f(long x) {return x;} }
namespace legacy { template<class T> inline int call(T x) { return f(x); } }
#endif
";
    run_with_options(
        root,
        limit,
        main,
        "stay legacy::call\n",
        &[("common.h", common), ("good.cpp", good)],
        options,
    )
}

#[test]
fn wp476_pass_one_keeps_the_ladder_withdrawal_rechecks_after_j() {
    let root = test_root("wp476-rechecks");
    // At J = 1 the terminal comparison precedes any forwarder trial.
    // Losing the private write is insufficient. Only withdrawing the
    // shared header on the second recheck saves the independent move.
    let good = r#"#include "common.h"
namespace legacy { int unrelated() {return 3;} }
int bad();
int main(){return bad()-legacy::unrelated();}
"#;
    let attempt = |options: &[&str]| withdraw_then_try(&root, good, "1", options);
    let one = attempt(&["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int unrelated()"));
    let result = attempt(TWO);
    let [first, last] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(first, "state"), Some("banked"));
    assert_eq!(get_u64(first, "movers_gained"), Some(1));
    assert_eq!(get_u64(first, "sweeps"), Some(5));
    assert_eq!(first.get("image"), last.get("image"));
    assert_eq!(get_str(last, "state"), Some("no_advance"));
    assert_eq!(get_u64(last, "movers_gained"), Some(0));
    let [r] = rows(&result, "rounds") else { panic!() };
    assert_eq!(r.get("edit_set_id"), rows(&one, "rounds")[0].get("edit_set_id"));
    let ladder = r.get("site_ladders").unwrap();
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(1));
    let [choice, terminal, rejected, accepted] = rows(ladder, "blame") else { panic!() };
    for trial in [choice, terminal, rejected] {
        assert!(!rows(trial, "refutations").is_empty());
    }
    assert_eq!(terminal.get("verify_round"), ladder.get("terminal_verify_round"));
    let checks = rows(ladder.get("withdrawal").unwrap(), "recheck_rounds");
    assert_eq!(
        checks,
        &[
            rejected.get("verify_round").unwrap().clone(),
            accepted.get("verify_round").unwrap().clone()
        ]
    );
    assert!(rows(accepted, "refutations").is_empty());
    assert_eq!(accepted.get("verify_round"), first.get("judge_round"));
    assert_eq!(accepted.get("overlay"), one.get("overlay"));
    // The bank rebinds only the edit id to its flat set. Check the bytes
    // and obligations used for the next pass against the one-pass image.
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let load = |obj, id| store.read_object(obj, &id).unwrap().unwrap();
    let id = Digest::from_hex(get_str(first, "image").unwrap()).unwrap();
    let bank = slip_model::ImageObject::from_bytes(&load(Object::Image, id)).unwrap();
    let original = Digest::from_hex(get_str(&one, "overlay").unwrap()).unwrap();
    let mut expected = Overlay::from_bytes(&load(Object::Overlay, original)).unwrap();
    expected.edits = bank.flat;
    assert_eq!(load(Object::Overlay, bank.overlay), expected.to_bytes());
    // At J = 1 there is no forwarder trial. Seven sites, three movers
    // and three offered site/reader pairs. A reader of common.h has
    // no slot for a site in the other main file.
    // The second pass has fewer sites and movers. J = 1 and R = 2.
    assert_eq!(get_u64(first, "proposed"), Some(7));
    let w = 1 + 7 + 3 + 3;
    assert_eq!(get_u64(&result, "sweep_bound"), Some(1 + 2 * (1 + 1 + w) + 2));
    assert_eq!(get_u64(&result, "sweeps"), Some(10));
    check_bound(&result);
    assert_eq!(patch, fs::read_to_string(root.join("final.patch")).unwrap());
    assert_eq!(published(one), published(result));
}

const LATE_REPLAY: &str = r#"#include "common.h"
namespace acme { using S=int; }
namespace legacy { struct S; int other(){return 0;} }
int main(){return legacy::other();}
"#;

#[test]
fn wp476_terminal_pin_stops_the_second_pass_after_withdrawal_rechecks() {
    let root = test_root("wp476-terminal-after-withdrawal");
    let result = withdraw_then_try(&root, LATE_REPLAY, "1", TWO);
    let [first, second] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(first, "state"), Some("banked"));
    assert_eq!(get_u64(first, "sweeps"), Some(5));
    assert_eq!(get_u64(first, "movers_gained"), Some(1));
    assert_eq!(get_str(second, "state"), Some("no_advance"));
    assert_eq!(get_u64(second, "sweeps"), Some(4));
    assert_eq!(get_u64(second, "movers_gained"), Some(0));
    assert_eq!(first.get("image"), second.get("image"));
    let [round] = rows(&result, "rounds") else { panic!() };
    let ladder = round.get("site_ladders").unwrap();
    let [pin] = rows(ladder, "pins") else { panic!() };
    assert_eq!(get_str(pin, "repair"), Some("terminal"));
    assert_eq!(get_u64(pin, "lo"), Some(LATE_REPLAY.find("S; int other").unwrap() as u64));
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(1));
    let [base, terminal, retry, clean] = rows(ladder, "blame") else { panic!() };
    assert_eq!(ladder.get("terminal_baseline"), base.get("verify_round"));
    assert_eq!(ladder.get("terminal_verify_round"), terminal.get("verify_round"));
    assert_eq!(
        rows(ladder.get("withdrawal").unwrap(), "recheck_rounds"),
        [retry.get("verify_round").unwrap().clone(), clean.get("verify_round").unwrap().clone()]
    );
    assert_eq!(clean.get("verify_round"), first.get("judge_round"));
    assert!(rows(&result, "replays").is_empty());
    assert_eq!(get_u64(&result, "sweeps"), Some(10));
    check_bound(&result);
    let gate = round.get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty());
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert!(get_str(&result, "overlay").is_some());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+int main(){return acme::other();}"), "{patch}");
    wp343_compile_image(
        "wp476-terminal-after-withdrawal",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "good.cpp"],
        &patch,
    );
}

#[test]
fn wp476_final_gate_replays_after_withdrawal_rechecks() {
    let root = test_root("wp476-late-replay");
    // With one extra choice the wrap is tried before the terminal
    // comparison. Both passes bank and the final gate sees the suffix.
    let good = LATE_REPLAY;
    let result = withdraw_then_try(&root, good, "2", TWO);
    let passes = rows(&result, "passes");
    assert_eq!(passes.len(), 2);
    for pass in passes {
        assert_eq!(get_str(pass, "state"), Some("banked"));
        assert_eq!(get_u64(pass, "sweeps"), Some(6));
    }
    let rounds = rows(&result, "rounds");
    for round in rounds {
        let ladder = round.get("site_ladders").unwrap();
        assert_eq!(get_u64(ladder, "judge_rounds"), Some(2));
        assert_eq!(rows(ladder.get("withdrawal").unwrap(), "recheck_rounds").len(), 2);
    }
    // Twelve pass sweeps already exceed N * (1 + J) + R = 8. The final
    // gate still has to repair the earlier reference and drop pass 2.
    let [replay] = rows(&result, "replays") else { panic!("expected one replay") };
    assert_eq!(get_str(replay, "action"), Some("step_back"));
    let [hit] = rows(replay, "refuted") else { panic!("{replay:?}") };
    assert_eq!(get_u64(hit, "pass"), Some(1));
    let site = hit.get("site").unwrap();
    assert!(get_str(site, "path").unwrap().ends_with("/good.cpp"));
    assert_eq!(get_u64(site, "lo"), Some(good.find("legacy::other").unwrap() as u64));
    assert_eq!(rows(replay, "dropped").len(), 3);
    assert!(rows(replay, "dropped").iter().all(|v| get_u64(v, "pass") == Some(2)));
    assert_eq!(get_u64(&result, "sweeps"), Some(15));
    check_bound(&result);
    let gate = rounds[1].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty());
    assert!(get_u64(gate, "verify_round") > get_u64(&passes[1], "judge_round"));
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert!(get_str(&result, "overlay").is_some());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+int main(){return acme::other();}"), "{patch}");
    wp343_compile_image(
        "wp476-late-replay",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "good.cpp"],
        &patch,
    );
}

#[test]
fn wp476_disagreeing_readers_keep_and_list_the_contested_macro() {
    let root = test_root("wp476-contested");
    let b = "namespace legacy { int f(int*); }";
    let policy = "stay legacy::f(int*)";
    let one = shared(&root, "5", SHARED, b, policy, &["--site-ladders"]);
    let patch = fs::read(root.join("final.patch")).unwrap();
    let result = shared(&root, "5", SHARED, b, policy, TWO);
    let [first, second] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(second, "state"), Some("no_advance"));
    assert_eq!(get_u64(second, "movers_gained"), Some(0));
    assert_eq!(first.get("image"), second.get("image"));
    assert_eq!(one.get("overlay"), result.get("overlay"));
    assert_eq!(patch, fs::read(root.join("final.patch")).unwrap());
    let ladder = shared_choices(&result, SHARED, 2);
    let pin = &rows(ladder, "pins")[0];
    assert_eq!(get_str(pin, "repair"), Some("co_location"));
    assert_eq!(rows(pin, "classes")[0].as_str(), Some("contested"));
    let prior = &rows(ladder, "replans")[0];
    assert_eq!(get_u64(prior.get("counts").unwrap(), "contested"), Some(1));
    // Co-location removes the disagreement from each fresh map. Both
    // passes retain the failed trial and original at the contested site.
    for site in [fun(ladder), fun(second)] {
        assert_eq!(get_u64(site, "rung"), Some(0));
        assert_eq!(get_u64(site, "candidates"), Some(0));
        assert_eq!(rows(site, "classes")[0].as_str(), Some("unedited"));
        let [trial, original] = rows(site, "refutations") else { panic!() };
        assert_eq!(get_u64(trial, "rung"), Some(1));
        assert_eq!(get_u64(original, "rung"), Some(0));
    }
    check_bound(&result);
}

#[test]
fn wp476_abandoned_second_pass_retains_the_exact_first_patch() {
    let root = test_root("wp476-abandoned");
    // The requested function has moved. The original policy names
    // nothing in the banked survey, so the next fold cannot proceed.
    let attempt = |options: &[&str]| {
        run_with_options(&root, "3", SIMPLE, "moves legacy::f()\n", &[], options)
    };
    let one = attempt(&["--site-ladders"]);
    let patch = fs::read(root.join("final.patch")).unwrap();
    assert!(!patch.is_empty());
    let result = attempt(TWO);
    let [first, last] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(first, "state"), Some("banked"));
    assert_eq!(get_str(last, "state"), Some("abandoned"));
    assert_eq!(get_str(last, "cause"), Some("policy_names_nothing"));
    assert_eq!(last.get("image"), first.get("image"));
    assert_eq!(get_u64(last, "sweeps"), Some(0));
    assert_eq!(get_u64(&result, "sweeps"), Some(3));
    assert_eq!(patch, fs::read(root.join("final.patch")).unwrap());
    check_bound(&result);
    assert_eq!(published(one), published(result));
}

fn replan_budget(root: &Path, limit: &str, options: &[&str]) -> Value {
    let main = r#"namespace legacy { template<class T> int f(T*){return 0;} int hook(int x){return x;} }
namespace legacy { inline int* h(){return nullptr;} }
namespace sub { namespace acme {}
#include "shared.h"
}
namespace legacy { int pick(int t){return t;} }
namespace legacy { int outer(int x){return x;} }
namespace other { int outer(int*); }
#define acme other
#define OUT ::legacy::outer
int user(){return OUT(legacy::pick(0));}
#undef acme
"#;
    let b = r#"namespace legacy { template<class T> int f(T*){return 0;} }
namespace legacy { inline int* h(){return nullptr;} }
namespace sub { namespace acme {int h();}
#include "shared.h"
}
"#;
    let files = [
        ("b.cpp", b),
        ("shared.h", SHARED),
        ("d.cpp", "#include \"dep/d.h\"\n"),
        ("dep/d.h", "namespace acme { int hook(int); }\n"),
    ];
    run_with_options(root, limit, main, "", &files, options)
}

#[test]
fn wp476_replan_budget_loss_withdraws_h_at_five() {
    // WP-572 must restore h within five judgments. Each pin currently
    // starts h again at rung one, spending the choices needed to root it.
    let root = test_root("wp476-replan-five");
    let one = replan_budget(&root, "5", &["--site-ladders"]);
    let result = replan_budget(&root, "5", TWO);
    let [pass] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(pass, "state"), Some("no_advance"));
    assert_eq!(get_str(&result, "stop_reason"), Some("base_verified"));
    assert_eq!(get_u64(&result, "judge_rounds"), Some(5));
    assert_eq!(get_u64(&result, "pins_added"), Some(2));
    let ladder = wp463_ladders::report(&result);
    let rungs: Vec<_> = rows(shared_site(ladder, 52), "refutations")
        .iter()
        .map(|r| get_u64(r, "rung").unwrap())
        .collect();
    assert_eq!(rungs, [1, 1, 1, 2, 0]);
    let blame = rows(ladder, "blame");
    assert_eq!(blame.len(), 7);
    let terminal = rows(&blame[5], "refutations");
    for name in ["h", "pick"] {
        let message = format!("no member named '{name}' in namespace 'legacy'");
        assert!(
            terminal
                .iter()
                .any(|r| get_str(r.get("evidence").unwrap(), "message") == Some(message.as_str()))
        );
    }
    assert_eq!(rows(&result, "frozen_observers").len(), 2);
    assert!(rows(result.get("sides").unwrap(), "movers").is_empty());
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    check_bound(&result);
    assert_eq!(published(one), published(result));
}

#[test]
fn wp476_replan_at_nine_credits_only_the_written_h() {
    let root = test_root("wp476-replan-nine");
    let one = replan_budget(&root, "9", &["--site-ladders"]);
    let result = replan_budget(&root, "9", TWO);
    let [first, last] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(first, "state"), Some("banked"));
    assert_eq!(get_str(last, "state"), Some("no_advance"));
    assert_eq!(first.get("image"), last.get("image"));
    assert_eq!(get_u64(&result, "judge_rounds"), Some(9));
    assert_eq!(get_u64(&result, "pins_added"), Some(3));
    let pins: Vec<_> = rows(wp463_ladders::report(&result), "pins")
        .iter()
        .map(|p| get_u64(p, "lo").unwrap())
        .collect();
    assert_eq!(pins, [362, 12, 400]); // outer, f, pick
    let census = result.get("stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(1));
    assert_eq!(get_u64(census.get("by_rule").unwrap(), "S6:pin"), Some(3));
    let [h] = rows(result.get("sides").unwrap(), "movers") else { panic!() };
    assert_eq!(
        h.as_str(),
        Some("48ce37a7dbdeb40e49bef013fdd8dbea1003a5e059919038439049035d028453")
    );
    let expected = r#"--- b.cpp
+++ b.cpp
@@ -1,5 +1,5 @@
 namespace legacy { template<class T> int f(T*){return 0;} }
-namespace legacy { inline int* h(){return nullptr;} }
+namespace acme { inline int* h(){return nullptr;} }
 namespace sub { namespace acme {int h();}
 #include "shared.h"
 }
--- m.cpp
+++ m.cpp
@@ -1,5 +1,5 @@
 namespace legacy { template<class T> int f(T*){return 0;} int hook(int x){return x;} }
-namespace legacy { inline int* h(){return nullptr;} }
+namespace acme { inline int* h(){return nullptr;} }
 namespace sub { namespace acme {}
 #include "shared.h"
 }
--- shared.h
+++ shared.h
@@ -1,2 +1,2 @@
 #define FUN ::legacy::f
-static int use(){return FUN(legacy::h());}
+static int use(){return FUN(::acme::h());}
"#;
    assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), expected);
    check_bound(&result);
    assert_eq!(published(one), published(result));
}

#[test]
fn wp476_judged_ownership_abandonment_restores_the_complete_bank() {
    let root = test_root("wp476-ownership-abandon");
    // The FUN caller loses its private changes. The other writer can
    // still bank outer after pinning pick and the colliding hook. On
    // retry the terminal judgment exposes hook with no choice left.
    let main = r#"namespace legacy { template<class T> int f(T*){return 0;} }
namespace legacy { inline int* h(){return nullptr;} }
namespace sub { namespace acme {int h();}
#include "shared.h"
}
"#;
    let writer = "namespace legacy { int hook(int x){return x;} }
namespace legacy { int pick(int t){return t;} }
namespace legacy { int outer(int x){return x;} }
namespace other {}
#define acme other
int user(){return legacy::pick(0);}
";
    let files = [
        ("b.cpp", writer),
        ("shared.h", SHARED),
        ("d.cpp", "#include \"dep/d.h\"\n"),
        ("dep/d.h", "namespace acme { int hook(int); }\n"),
    ];
    let attempt = |options: &[&str]| run_with_options(&root, "6", main, "", &files, options);
    let one = attempt(&["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int outer(int x){return x;} }"), "{patch}");
    let result = attempt(TWO);
    let [first, last] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(first, "state"), Some("banked"));
    assert_eq!(get_str(last, "state"), Some("abandoned"));
    assert_eq!(get_str(last, "cause"), Some("unresolved_ownership"));
    assert_eq!(get_u64(last, "sweeps"), Some(9));
    assert!(get_u64(last, "judge_round") > get_u64(first, "judge_round"));
    assert_eq!(get_u64(last.get("refuted_by_cause").unwrap(), "diagnostic"), Some(13));
    assert_eq!(last.get("image"), first.get("image"));
    check_bound(&result);
    assert_eq!(patch, fs::read_to_string(root.join("final.patch")).unwrap());
    assert_eq!(published(one), published(result));
}

// The unbanked judge uses strict input cover records, including when a
// qualified survey has supplied the member facts. The single-pass base
// publishes no edit on this conditional envelope.
#[test]
fn wp476_qualified_anonymous_stayer_matches_the_single_pass_base() {
    let header = r"#ifdef A6_SCOPE
#define WRAP namespace hidden {
WRAP
#undef WRAP
#define WRAP }
WRAP
#endif
namespace legacy {
inline int move() { return 1; }
#if 1
inline int together() { return 4; }
inline int guarded() { return 5; }
#endif
inline int later_hold() { return 6; }
namespace {
int stay() { return 2; }
int other() { return 3; }
}
}
";
    let command = |name: &str| {
        format!(
            "#include \"placement.h\"\nint {name}() {{ return legacy::move() + legacy::stay() + legacy::other(); }}\n"
        )
    };
    let policy = "stay legacy::(anonymous namespace)::stay()\nstay legacy::guarded()\nstay legacy::later_hold()\n";
    for passes in [&[][..], &["--passes", "1"], &["--passes", "2"]] {
        let root = test_root("wp476-qualified-anonymous");
        let mut options = vec!["--closed-world", "--placement-assumptions", "--site-ladders"];
        options.extend_from_slice(passes);
        let result = run_with_options(
            &root,
            "4",
            &command("first"),
            policy,
            &[("b.cpp", &command("second")), ("placement.h", header)],
            &options,
        );
        let store = Store::open(&root.join("store"), Access::Shared).unwrap();
        let plan = Digest::from_hex(get_str(&result, "plan").unwrap()).unwrap();
        let run = store.latest_run_of_round(&plan, Phase::Map, 1 << 61).unwrap().unwrap();
        assert_eq!(RunRecord::from_bytes(&run).unwrap().jobs.len(), 2);
        assert_eq!(get_str(&result, "stop_reason"), Some("base_verified"));
        let census = result.get("stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(0), "{census:?}");
        assert!(get_u64(census, "stayers").unwrap() > 0);
        assert!(rows(result.get("sides").unwrap(), "movers").is_empty());
        assert_eq!(get_str(&result, "plan_state"), Some("complete"));
        assert!(rows(&result, "changed_files").is_empty());
        assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    }
}

// Both commands compile the wrong trial. Each selects the shadow h and
// writes a full observation. The final spelling adds :: before acme.
// The following stayer therefore has a different offset in the two
// surveys. Read the fold's own basis, before any new survey can mask it.
#[test]
fn wp476_refuted_but_complete_observations_do_not_feed_the_next_fold() {
    let root = test_root("wp476-finding-bank");
    let source = format!(
        "{TEMPLATE}\nnamespace legacy {{ inline int* h(){{return nullptr;}} }}\nnamespace sub {{ namespace acme {{int* h();}}\n}}\n#include \"shared.h\"\n"
    );
    let header = SHARED.replace("static int use", "namespace sub { static int use")
        + "}\nnamespace legacy { inline int held() { return 8; } }\n";
    let result = run_with_options(
        &root,
        "4",
        &source,
        "stay legacy::held()\n",
        &[("b.cpp", &source), ("shared.h", &header)],
        TWO,
    );
    let [first, next] = rows(&result, "passes") else { panic!("{result:?}") };
    let ladders = rows(&result, "rounds")[0].get("site_ladders").unwrap();
    let blame = rows(ladders, "blame");
    let rejected = &blame[0];
    let banked = blame.last().unwrap();
    assert_eq!(first.get("judge_round"), banked.get("verify_round"));
    assert_ne!(rejected.get("overlay"), banked.get("overlay"));
    let findings: std::collections::BTreeSet<_> = rows(rejected, "refutations")
        .iter()
        .filter(|r| get_str(r, "reason") == Some("finding"))
        .map(|r| get_str(r, "reader").unwrap())
        .collect();
    assert_eq!(findings.len(), 2);
    assert_eq!(get_u64(first.get("refuted_by_cause").unwrap(), "finding"), Some(2));
    let expected = header.replace("::legacy::f", "::acme::f").replace("legacy::h", "::acme::h");
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let basis = BasisRoot::from_bytes(&fs::read(root.join("store/basis.2")).unwrap()).unwrap();
    let file = basis.files.iter().find(|r| r.file.ends_with(b"/shared.h")).unwrap();
    let part = slip_model::migrate::FileBasisPart::from_bytes(
        &store.read_blob(&file.part).unwrap().unwrap(),
    )
    .unwrap();
    let [block] = part.blocks.as_slice() else { panic!("{part:?}") };
    assert_eq!(block.open_offset, expected.find("namespace legacy").unwrap() as u64);
    let lo = expected.find("::acme::h").unwrap() as u64;
    let [_, call] = rows(next, "sites") else { panic!("{next:?}") };
    assert_eq!(get_u64(call, "lo"), Some(lo));
    assert_eq!(get_u64(call, "hi"), Some(lo + 9));
    assert_eq!(get_str(next, "state"), Some("no_advance"));
    assert!(fs::read_to_string(root.join("final.patch")).unwrap().contains("FUN(::acme::h())"));
}

// Pass 1 moves h in the sources. Pass 2 moves f in the headers only.
// The call of ::acme::h in the second judge cannot compile with the
// original source bytes, where h is still in legacy.
#[test]
fn wp476_header_only_second_pass_reads_both_banked_sources() {
    let root = test_root("wp476-pass-through");
    let source = |shadow: &str| {
        format!(
            "#include \"defs.h\"\nnamespace legacy {{ inline int* h(){{return nullptr;}} }}\nnamespace sub {{ namespace acme {{{shadow}}}\n#include \"shared.h\"\n}}\n"
        )
    };
    let defs = format!("{TEMPLATE}\n");
    let result = run_with_options(
        &root,
        "5",
        &source(""),
        "",
        &[("b.cpp", &source("int h();")), ("shared.h", STAGED), ("defs.h", &defs)],
        TWO,
    );
    shared_choices(&result, STAGED, 1);
    let [a, b] = rows(&result, "passes") else { panic!("{result:?}") };
    assert_eq!(get_str(a, "state"), Some("banked"));
    assert_eq!(get_str(b, "state"), Some("banked"));
    let second = rows(&result, "rounds")[1].get("site_ladders").unwrap();
    let [trial] = rows(second, "blame") else { panic!("{second:?}") };
    assert!(rows(trial, "refutations").is_empty());
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let overlay = |id: &str| {
        Overlay::from_bytes(
            &store.read_object(Object::Overlay, &Digest::from_hex(id).unwrap()).unwrap().unwrap(),
        )
        .unwrap()
    };
    let judged = overlay(get_str(trial, "overlay").unwrap());
    let published = overlay(get_str(&result, "overlay").unwrap());
    let shared = STAGED.replace("::legacy::f", "::acme::f").replace("legacy::h", "::acme::h");
    for (file, expected) in [
        ("m.cpp", source("").replace("namespace legacy", "namespace acme")),
        ("b.cpp", source("int h();").replace("namespace legacy", "namespace acme")),
        ("shared.h", shared),
        ("defs.h", defs.replace("namespace legacy", "namespace acme")),
    ] {
        let path = root.join("src").join(file);
        let bytes = path.as_os_str().as_bytes();
        let entry = &judged.files[judged.find(bytes).unwrap()];
        assert_eq!(entry.pre == entry.post, matches!(file, "m.cpp" | "b.cpp"));
        assert_eq!(entry.post.content, content_digest(expected.as_bytes()));
        let flat = &published.files[published.find(bytes).unwrap()];
        assert_eq!(flat.post, entry.post);
        assert_eq!(flat.pre.content, content_digest(&fs::read(path).unwrap()));
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(patch.matches("+namespace acme { inline int* h()").count(), 2);
    assert!(patch.contains("+#define FUN ::acme::f"));
    wp343_compile_image(
        "wp476-pass-through",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp"],
        &patch,
    );
}

/// y shares x's unmoved opening. Its base hold belongs to the bank
/// even though no judge pin or file withdrawal names it.
#[test]
fn wp476_bank_keeps_an_unpinned_hold_and_credits_only_spare() {
    let root = test_root("wp476-bank-held");
    let source = "namespace legacy { int x,y; }\nnamespace legacy { int spare; }\n";
    let declared = root.join("published.decl");
    let run = |passes| {
        let result = run_with_options(
            &root,
            "6",
            source,
            "stay legacy::x\n",
            &[],
            &["--site-ladders", "--passes", passes, "--declared", declared.to_str().unwrap()],
        );
        let decl = Declared::from_bytes(&fs::read(&declared).unwrap()).unwrap();
        (result, decl.kept().to_vec())
    };
    let (one, kept) = run("1");
    assert_eq!(kept.len(), 2);
    let causes = fs::read_to_string(root.join("store/stay-explain.1")).unwrap();
    for (reason, name) in [("policy", "x"), ("stay_not_honoured", "y")] {
        let line = causes
            .lines()
            .find(|line| line.contains(&format!("\t{reason}\tlegacy::{name}\t")))
            .unwrap_or_else(|| panic!("{causes}"));
        assert!(kept.contains(&Digest::from_hex(line.split('\t').nth(3).unwrap()).unwrap()));
    }
    let (two, banked) = run("2");
    assert_eq!(banked, kept);
    assert_eq!(two.get("sides"), one.get("sides"));
    let ladder = wp463_ladders::report(&two);
    assert!(rows(ladder, "pins").is_empty());
    assert!(rows(ladder.get("withdrawal").unwrap(), "entities").is_empty());
    let [first, last] = rows(&two, "passes") else { panic!("{two:?}") };
    assert_eq!(get_str(first, "state"), Some("banked"));
    assert_eq!(get_u64(first, "movers_gained"), Some(1));
    assert_eq!(get_str(last, "state"), Some("no_advance"));
    assert_eq!(get_u64(last, "movers_gained"), Some(0));
    assert_eq!(first.get("image"), last.get("image"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int spare; }"), "{patch}");
}
