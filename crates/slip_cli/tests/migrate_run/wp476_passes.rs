//! Bank, retry, and the T(0) gate on real Kiln workers.
use super::built::same_value;
use super::wp438_judge::run_with_options;
use super::wp463_ladders::rows;
use super::wp610_keys::KEYED;
use super::*;

const SIMPLE: &str = "namespace legacy { int f() {return 42;} } int main() {return legacy::f();}\n";
// The replan controls need a hard pin even when the old spelling is recoverable.
const PIN_TWO: &[&str] =
    &["--site-ladders", "--no-old-spelling-aliases", "--passes", "2", "--assert-flatten-i4"];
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
        let mut before = rows(&one, "rounds")[0].clone();
        let mut after = rows(&result, "rounds")[0].clone();
        assert_steps_taken_out(&mut before, &Value::Array(Vec::new()));
        let off = if extra { Value::Null } else { Value::Array(Vec::new()) };
        assert_steps_taken_out(&mut after, &off);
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
    let result = run(&root, src, PIN_TWO);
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

/// The first pass moves `other`, and the second names it. The second pass
/// was stepped back before WP-610: it asked for `acme::other` by its own key.
#[test]
fn wp476_a_second_pass_names_what_the_first_moved() {
    let root = test_root("wp476-replay");
    let src = "namespace acme { using S=int; }\nnamespace legacy { struct S; int other(){return 0;} }\nint main(){return legacy::other();}\n";
    let result = run(&root, src, TWO);
    banked_twice(&result);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("acme::other()"), "{patch}");
    same_value(&root, get_str(&result, "overlay").unwrap(), &["m.cpp"], "program()", 0);
    check_bound(&result);
}

fn banked_twice(result: &Value) {
    let [first, second] = rows(result, "passes") else { panic!("{result:?}") };
    assert_ne!(first.get("image"), second.get("image"));
    assert_eq!([first, second].map(|p| get_str(p, "state")), [Some("banked"); 2]);
    assert!(rows(result, "replays").is_empty());
    let gate = rounds_of(result).last().unwrap().get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty());
    assert!(get_u64(gate, "verify_round") > get_u64(second, "judge_round"));
}

#[test]
fn wp476_final_gate_replays_the_origin_and_drops_the_suffix() {
    let root = test_root("wp476-origin");
    let (main, files) = KEYED;
    let options = [TWO, &["--no-old-spelling-aliases"]].concat();
    let result = run_with_options(&root, "8", main, "stay legacy::Arg\n", &files, &options);
    let [first, second] = rows(&result, "passes") else { panic!("{result:?}") };
    assert_ne!(first.get("image"), second.get("image"));
    assert_eq!(
        [first, second].map(|p| get_str(p, "state")),
        [Some("banked"), Some("stepped_back")]
    );
    let [replay] = rows(&result, "replays") else { panic!("{result:?}") };
    assert_eq!(get_str(replay, "action"), Some("step_back"));
    let hit = &rows(replay, "refuted")[0];
    assert_eq!(get_u64(hit, "pass"), Some(1));
    assert_eq!(get_u64(hit, "rung"), Some(1));
    assert!(get_str(hit.get("site").unwrap(), "path").unwrap().ends_with("/defs.h"));
    assert!(!rows(replay, "dropped").is_empty());
    assert!(rows(replay, "dropped").iter().all(|v| get_u64(v, "pass") == Some(2)));
    let last = rows(&result, "rounds").last().unwrap();
    let gate = last.get("publication").unwrap();
    assert!(rows(gate, "rejected").is_empty());
    assert!(get_u64(gate, "verify_round") > get_u64(second, "judge_round"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { struct Key"), "{patch}");
    assert!(!patch.contains("using ::acme::f"), "{patch}");
    same_value(&root, get_str(&result, "overlay").unwrap(), &["m.cpp", "b.cpp"], "foo()", 2);
    check_bound(&result);
}

const TEMPLATE: &str = "namespace legacy { template<class T> int f(T*){return 0;} }";
const SHARED: &str = "#define FUN ::legacy::f\nstatic int use(){return FUN(legacy::h());}\n";

fn shared(root: &Path, limit: &str, b: &str, policy: &str, options: &[&str]) -> Value {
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
        &[("b.cpp", &command(b, " int h(); ")), ("shared.h", SHARED)],
        &[options, &["--no-old-spelling-aliases"]].concat(),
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

/// One reader offers `acme::h` for the h of the move, the other for the h
/// at that text. It is one text and one step of the ladder (WP-610).
fn shared_choices(report: &Value, judged: u64, h_rung: u64) -> &Value {
    let ladder = rows(report, "rounds")[0].get("site_ladders").unwrap();
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(judged));
    let [replan] = rows(ladder, "replans") else { panic!() };
    let [pin] = rows(ladder, "pins") else { panic!() };
    assert_eq!(get_u64(pin, "lo"), Some(12));
    assert_eq!(get_u64(replan, "verify_round"), get_u64(pin, "verify_round"));
    let h = shared_site(ladder, 52);
    assert_eq!(get_u64(h, "candidates"), Some(2));
    assert_eq!(get_u64(h, "rung"), Some(h_rung));
    // The pin changes the plan at trial 1. Both the old and the fresh
    // plan try rung 1 of h before the fresh plan tries rung 2.
    let trials = rows(ladder, "blame");
    let mut expected = vec![(0, 1), (2, 1)];
    if h_rung == 0 {
        expected.push((3, 0));
    }
    let failed = rows(h, "refutations");
    assert_eq!(failed.len(), expected.len());
    for (row, (trial, rung)) in failed.iter().zip(expected) {
        assert_eq!(row.get("verify_round"), trials[trial].get("verify_round"));
        assert_eq!(get_u64(row, "rung"), Some(rung));
    }
    ladder
}

// Replanning after the f pin retries the unrooted spelling of h.
// At J=3 the rooted trial has no choosing sweep left. The two terminal
// comparisons withdraw the remaining edits and confirm the base.
#[test]
fn wp476_shared_replan_cannot_spend_a_fourth_choice_at_three() {
    let root = test_root("wp476-gain-limit");
    let four = shared(&root, "4", TEMPLATE, "", &["--site-ladders"]);
    shared_choices(&four, 4, 2);
    assert_eq!(rows(four.get("sides").unwrap(), "movers").len(), 1);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("FUN(::acme::h())"), "{patch}");
    let result = shared(&root, "3", TEMPLATE, "", &["--site-ladders"]);
    let ladder = shared_choices(&result, 3, 0);
    assert_eq!(rows(ladder, "blame").len(), 5);
    assert_eq!(get_str(&result, "stop_reason"), Some("base_verified"));
    assert!(rows(result.get("sides").unwrap(), "movers").is_empty());
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn wp476_two_observers_gain_the_repaired_macro_from_the_banked_tree() {
    let root = test_root("wp476-gain");
    let one = shared(&root, "5", TEMPLATE, "", &["--site-ladders"]);
    let first_patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(first_patch.contains("FUN(::acme::h())"));
    assert!(!first_patch.contains("+#define FUN"));
    let result = shared(&root, "5", TEMPLATE, "", TWO);
    let [first, second] = rows(&result, "rounds") else { panic!("{result:?}") };
    assert_eq!(first.get("edit_set_id"), rows(&one, "rounds")[0].get("edit_set_id"));
    let ladder = shared_choices(&result, 4, 2);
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
    assert_eq!(f.pre.content, content_digest(SHARED.as_bytes()));
    let expected = SHARED.replace("::legacy::f", "::acme::f").replace("legacy::h", "::acme::h");
    assert_eq!(store.read_blob(&f.post.content).unwrap().unwrap(), expected.as_bytes());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("+#define FUN ::acme::f")
            && patch.contains("+static int use(){return FUN(::acme::h());}")
    );
    wp343_compile_image(
        "wp476-gain",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp"],
        &patch,
    );
    assert_eq!(get_u64(&result, "sweeps"), Some(9));
    check_bound(&result);
}

#[test]
fn wp476_every_choice_refutes_and_confirmation_stays_within_the_bound() {
    let root = test_root("wp476-bound");
    let src = "namespace acme { inline int f(int) {return 9;} }\nnamespace legacy { inline int f(long x) {return x;} }\nnamespace legacy { template<class T> inline int call(T x) { return f(x); } }\nnamespace legacy { int unrelated() { return 3; } }\nint main() { return legacy::call(3) - legacy::unrelated(); }\n";
    let result = run(&root, src, &["--site-ladders", "--passes"]);
    let [first, next] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(first, "state"), Some("banked"));
    assert_eq!(get_str(next, "state"), Some("no_advance"));
    assert_eq!(get_u64(&result, "sweeps"), Some(10));
    let ladder = rows(&result, "rounds")[0].get("site_ladders").unwrap();
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(3));
    let (confirmation, choices) = rows(ladder, "blame").split_last().unwrap();
    assert_eq!(choices.len(), 3);
    for b in choices {
        assert!(
            get_u64(b, "sites_refuted").unwrap() + get_u64(b, "units_refuted").unwrap() > 0,
            "{b:?}"
        );
    }
    assert_eq!(confirmation.get("verify_round"), ladder.get("terminal_verify_round"));
    assert_eq!(confirmation.get("overlay"), result.get("overlay"));
    assert!(rows(confirmation, "refutations").is_empty());
    check_bound(&result);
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
                        "wall_ns"
                            | "verify_cpu_ns"
                            | "peak_rss_sum"
                            | "peak_rss_max"
                            | "emitted_time"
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

/// Take the steps for openings that are not written out of a round. One pass
/// that needed no step has an empty list there. With more passes the rule is
/// off, and the field is `null`. The rest of the round can then be compared.
fn assert_steps_taken_out(round: &mut Value, steps: &Value) {
    let Value::Object(fields) = round else { panic!("{round:?}") };
    let ladders = fields.iter_mut().find(|(key, _)| key == "site_ladders").unwrap();
    let Value::Object(fields) = &mut ladders.1 else { panic!("{ladders:?}") };
    let at = fields.iter().position(|(key, _)| key == "unwritten_openings").unwrap();
    assert_eq!(&fields.remove(at).1, steps);
}

/// One pass and two passes give the same report, apart from the rule that
/// only the run of one pass applies.
fn assert_published_alike(mut one: Value, mut two: Value) {
    for (report, steps) in [(&mut one, Value::Array(Vec::new())), (&mut two, Value::Null)] {
        let Value::Object(fields) = report else { panic!("{report:?}") };
        let rounds = fields.iter_mut().find(|(key, _)| key == "rounds").unwrap();
        let Value::Array(rounds) = &mut rounds.1 else { panic!("{rounds:?}") };
        let [round] = rounds.as_mut_slice() else { panic!("{rounds:?}") };
        assert_steps_taken_out(round, &steps);
    }
    assert_eq!(published(one), published(two));
}

fn withdraw_then_try(root: &Path, good: &str, options: &[&str]) -> Value {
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
        "1",
        main,
        "stay legacy::call\n",
        &[("common.h", common), ("good.cpp", good)],
        options,
    )
}

#[test]
fn wp476_pass_one_keeps_the_ladder_withdrawal_rechecks_after_j() {
    let root = test_root("wp476-rechecks");
    // The last choice adds a forwarder that changes overload resolution.
    // Losing the private write is insufficient. Only withdrawing the
    // shared header on the second recheck saves the independent move.
    let good = r#"#include "common.h"
namespace legacy { int unrelated() {return 3;} }
int bad();
int main(){return bad()-legacy::unrelated();}
"#;
    let attempt = |options: &[&str]| withdraw_then_try(&root, good, options);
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
    // Eight sites after the forwarder repair, three movers and three
    // offered readings. A reader of common.h has no slot for a site
    // in the other main file.
    // The second pass has fewer sites and movers. J = 1 and R = 2.
    assert_eq!(get_u64(first, "proposed"), Some(8));
    let w = 1 + 8 + 3 + 3;
    assert_eq!(get_u64(&result, "sweep_bound"), Some(1 + 2 * (1 + 1 + w) + 2));
    assert_eq!(get_u64(&result, "sweeps"), Some(10));
    check_bound(&result);
    assert_eq!(patch, fs::read_to_string(root.join("final.patch")).unwrap());
    assert_published_alike(one, result);
}

const LATE: &str = r#"#include "common.h"
namespace acme { using S=int; }
namespace legacy { struct S; int other(){return 0;} }
int main(){return legacy::other();}
"#;

/// The passes and the rechecks of the two tests below.
fn rechecked(result: &Value, states: [&str; 2], sweeps: u64) {
    let passes = rows(result, "passes");
    assert_eq!(passes.len(), 2);
    for (pass, state) in passes.iter().zip(states) {
        assert_eq!(get_str(pass, "state"), Some(state));
        assert_eq!(get_u64(pass, "sweeps"), Some(sweeps));
    }
    for round in rows(result, "rounds") {
        let ladder = round.get("site_ladders").unwrap();
        assert_eq!(rows(ladder.get("withdrawal").unwrap(), "recheck_rounds").len(), 2);
    }
    let gate = rows(result, "rounds")[1].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty());
    assert!(get_u64(gate, "verify_round") > get_u64(&passes[1], "judge_round"));
    assert_eq!(get_str(result, "stop_reason"), Some("refusal_free"));
    assert!(get_str(result, "overlay").is_some());
    check_bound(result);
}

/// S cannot move beside the alias. Both passes retry the bad forwarder in
/// common.h and recheck twice after the last choice. The second pass was
/// stepped back before WP-610.
#[test]
fn wp476_two_banks_after_withdrawal_rechecks() {
    let root = test_root("wp476-late-replay");
    let result = withdraw_then_try(&root, LATE, TWO);
    rechecked(&result, ["banked", "banked"], 5);
    banked_twice(&result);
    // The passes alone take ten sweeps, over N * (1 + J) + R = 6.
    assert_eq!(get_u64(&result, "sweeps"), Some(12));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+int main(){return acme::other();}"), "{patch}");
    same_value(&root, get_str(&result, "overlay").unwrap(), &["m.cpp", "good.cpp"], "bad()", 3);
}

#[test]
fn wp476_disagreeing_readers_keep_and_list_the_contested_macro() {
    let root = test_root("wp476-contested");
    let b = "namespace legacy { int f(int*); }";
    let policy = "stay legacy::f(int*)";
    let one = shared(&root, "5", b, policy, &["--site-ladders"]);
    let patch = fs::read(root.join("final.patch")).unwrap();
    let result = shared(&root, "5", b, policy, TWO);
    let [first, second] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(second, "state"), Some("no_advance"));
    assert_eq!(get_u64(second, "movers_gained"), Some(0));
    assert_eq!(first.get("image"), second.get("image"));
    assert_eq!(one.get("overlay"), result.get("overlay"));
    assert_eq!(patch, fs::read(root.join("final.patch")).unwrap());
    let ladder = shared_choices(&result, 4, 2);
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
    assert_published_alike(one, result);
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
    run_with_options(
        root,
        limit,
        main,
        "",
        &files,
        &[options, &["--no-old-spelling-aliases"]].concat(),
    )
}

#[test]
fn wp476_replan_budget_loss_withdraws_h_at_four() {
    // Each pin starts h again at rung one, spending the choices needed to
    // root it. The next test has the budget for it.
    let root = test_root("wp476-replan-four");
    let one = replan_budget(&root, "4", &["--site-ladders"]);
    let result = replan_budget(&root, "4", TWO);
    let [pass] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(pass, "state"), Some("no_advance"));
    assert_eq!(get_str(&result, "stop_reason"), Some("base_verified"));
    assert_eq!(get_u64(&result, "judge_rounds"), Some(4));
    assert_eq!(get_u64(&result, "pins_added"), Some(3));
    let ladder = wp463_ladders::report(&result);
    let rungs: Vec<_> = rows(shared_site(ladder, 52), "refutations")
        .iter()
        .map(|r| get_u64(r, "rung").unwrap())
        .collect();
    assert_eq!(rungs, [1, 1, 1, 0]);
    let blame = rows(ladder, "blame");
    assert_eq!(blame.len(), 6);
    let terminal = rows(&blame[4], "refutations");
    assert_eq!(terminal.len(), 2);
    for refuted in terminal {
        let message = get_str(refuted.get("evidence").unwrap(), "message");
        assert_eq!(message, Some("no member named 'h' in namespace 'legacy'"));
    }
    assert_eq!(rows(&result, "frozen_observers").len(), 2);
    assert!(rows(result.get("sides").unwrap(), "movers").is_empty());
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    check_bound(&result);
    assert_published_alike(one, result);
}

#[test]
fn wp476_replan_at_five_credits_only_the_written_h() {
    let root = test_root("wp476-replan-five");
    let one = replan_budget(&root, "5", &["--site-ladders"]);
    let result = replan_budget(&root, "5", TWO);
    let [first, last] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(first, "state"), Some("banked"));
    assert_eq!(get_str(last, "state"), Some("no_advance"));
    assert_eq!(first.get("image"), last.get("image"));
    assert_eq!(get_u64(&result, "judge_rounds"), Some(5));
    assert_eq!(get_u64(&result, "pins_added"), Some(3));
    let pins: Vec<_> = rows(wp463_ladders::report(&result), "pins")
        .iter()
        .map(|p| get_u64(p, "lo").unwrap())
        .collect();
    assert_eq!(pins, [362, 400, 12]); // outer, pick, f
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
    assert_published_alike(one, result);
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
    let attempt = |options: &[&str]| {
        let options = [options, &["--no-old-spelling-aliases"]].concat();
        run_with_options(&root, "5", main, "", &files, &options)
    };
    let one = attempt(&["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int outer(int x){return x;} }"), "{patch}");
    let result = attempt(TWO);
    let [first, last] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(first, "state"), Some("banked"));
    assert_eq!(get_str(last, "state"), Some("abandoned"));
    assert_eq!(get_str(last, "cause"), Some("unresolved_ownership"));
    assert_eq!(get_u64(last, "sweeps"), Some(8));
    assert!(get_u64(last, "judge_round") > get_u64(first, "judge_round"));
    assert_eq!(get_u64(last.get("refuted_by_cause").unwrap(), "diagnostic"), Some(11));
    assert_eq!(last.get("image"), first.get("image"));
    check_bound(&result);
    assert_eq!(patch, fs::read_to_string(root.join("final.patch")).unwrap());
    assert_published_alike(one, result);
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
    assert_eq!(get_u64(first.get("refuted_by_cause").unwrap(), "finding"), Some(1));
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
        &[("b.cpp", &source("int h();")), ("shared.h", SHARED), ("defs.h", &defs)],
        PIN_TWO,
    );
    shared_choices(&result, 4, 2);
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
    let shared = SHARED.replace("::legacy::f", "::acme::f").replace("legacy::h", "::acme::h");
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

#[test]
fn wp553_second_pass_and_flat_gate_project_the_same_shifted_opener() {
    // The two shared.h edits need different passes. At the same time
    // m.cpp shortens the namespace by two bytes before the group that
    // c.cpp skips through the read-only chain. Its opener is already
    // shifted for pass 2, but the flat gate projects it from T(0).
    let root = test_root("wp553-pass-opener");
    let hook = "#ifdef WRITE_HOOK
namespace legacy { inline int hook(){return 2;} }
#endif
#ifndef Y_H
#include \"dep/nested.h\"
#endif
";
    let command = |shadow: &str| {
        format!(
            "{TEMPLATE}\nnamespace legacy {{ inline int* h(){{return nullptr;}} }}\nnamespace sub {{ namespace acme {{{shadow}}}\n#include \"shared.h\"\n}}\n"
        )
    };
    let source = format!("#define WRITE_HOOK 1\n#include \"hook.h\"\n{}", command(""));
    let b = command(" int h(); ");
    let run = |options: &[&str]| {
        run_with_options(
            &root,
            "5",
            &source,
            "",
            &[
                ("b.cpp", &b),
                ("c.cpp", "#define Y_H 1\n#include \"dep/d.h\"\nint user2(){return 2;}\n"),
                ("shared.h", SHARED),
                ("hook.h", hook),
                ("dep/d.h", "#include \"../hook.h\"\n"),
                ("dep/nested.h", "// dependency\n"),
            ],
            &[options, &["--no-old-spelling-aliases"]].concat(),
        )
    };
    let one = run(&["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { inline int hook()"), "{patch}");
    assert!(patch.contains("FUN(::acme::h())") && !patch.contains("+#define FUN"));
    let result = run(TWO);
    let [first, second] = rows(&result, "rounds") else { panic!("{result:?}") };
    let [a, b] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(a, "state"), Some("banked"));
    assert_eq!(get_str(b, "state"), Some("banked"));
    assert_eq!(get_u64(b, "movers_gained"), Some(1));

    // Pass 1 is based on T(0). Both readings give identical judgments.
    let (mut original, mut first) = (rows(&one, "rounds")[0].clone(), first.clone());
    assert_steps_taken_out(&mut original, &Value::Array(Vec::new()));
    assert_steps_taken_out(&mut first, &Value::Null);
    assert_eq!(first.get("site_ladders"), original.get("site_ladders"));
    // Only a run's last round has published something, so the readers named
    // as published differ and are compared apart (WP-609).
    let published = "published_not_verified";
    let judged = |round: &Value| {
        let Some(Value::Object(gate)) = round.get("publication") else { panic!("{round:?}") };
        gate.iter().filter(|(key, _)| key != published).cloned().collect::<Vec<_>>()
    };
    assert_eq!(judged(&first), judged(&original));
    for (round, names) in [(&original, &["/c.cpp"][..]), (&first, &[]), (second, &["/c.cpp"])] {
        let readers = rows(round.get("publication").unwrap(), published);
        assert_eq!(readers.len(), names.len(), "{readers:?}");
        for (reader, name) in readers.iter().zip(names) {
            assert!(get_str(reader, "main").unwrap().ends_with(name), "{reader:?}");
        }
    }
    let gate = second.get("publication").unwrap();
    assert!(get_u64(gate, "verify_round") > get_u64(b, "judge_round"));
    assert!(rows(gate, "rejected").is_empty() && rows(&result, "replays").is_empty());
    for summary in [&one, &result] {
        let [carried] = rows(summary, "carried_pending") else { panic!("{summary:?}") };
        assert_eq!(carried.get("observer"), unit(summary, "/c.cpp").get("observer"));
        let place = carried.get("place").unwrap();
        assert!(get_str(place, "file").unwrap().ends_with("/hook.h"));
        assert_eq!(get_u64(place, "line"), Some(4));
        assert!(rows(summary, "refutations").is_empty());
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+#define FUN ::acme::f"));
    assert!(patch.contains("+namespace acme { inline int hook()"));
    wp343_compile_image(
        "wp553-pass-opener",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp", "c.cpp"],
        &patch,
    );
}
