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

const TEMPLATE: &str = "namespace legacy { template<class T> int f(T*){return 0;} }";
const SHARED: &str = "#define FUN ::legacy::f\nstatic int use(){return FUN(legacy::h());}\n";

fn shared(root: &Path, b: &str, policy: &str, options: &[&str]) -> Value {
    let command = |decl: &str, shadow: &str| {
        format!(
            "{decl}\nnamespace legacy {{ inline int* h(){{return nullptr;}} }}\nnamespace sub {{ namespace acme {{{shadow}}}\n#include \"shared.h\"\n}}\n"
        )
    };
    run_with_options(
        root,
        "4",
        &command(TEMPLATE, ""),
        policy,
        &[("b.cpp", &command(b, " int h(); ")), ("shared.h", SHARED)],
        options,
    )
}

fn fun(sites: &Value) -> &Value {
    rows(sites, "sites")
        .iter()
        .find(|s| {
            get_str(s, "path").is_some_and(|p| p.ends_with("/shared.h"))
                && get_u64(s, "lo") == Some(12)
        })
        .unwrap()
}

#[test]
fn wp476_two_observers_gain_the_repaired_macro_from_the_banked_tree() {
    let root = test_root("wp476-gain");
    let one = shared(&root, TEMPLATE, "", &["--site-ladders"]);
    let first_patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(first_patch.contains("FUN(::acme::h())"));
    assert!(!first_patch.contains("+#define FUN"));
    let result = shared(&root, TEMPLATE, "", TWO);
    let [first, second] = rows(&result, "rounds") else { panic!("{result:?}") };
    assert_eq!(first.get("edit_set_id"), rows(&one, "rounds")[0].get("edit_set_id"));
    let ladder = first.get("site_ladders").unwrap();
    let site = fun(ladder);
    assert_eq!(get_u64(site, "rung"), Some(0));
    assert_eq!(get_u64(site, "candidates"), Some(1));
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
fn wp476_every_judge_refutes_and_stops_at_the_bound() {
    let root = test_root("wp476-bound");
    let src = "namespace acme { inline int f(int) {return 9;} }\nnamespace legacy { inline int f(long x) {return x;} }\nnamespace legacy { template<class T> inline int call(T x) { return f(x); } }\nnamespace legacy { int unrelated() { return 3; } }\nint main() { return legacy::call(3) - legacy::unrelated(); }\n";
    let result = run(&root, src, &["--site-ladders", "--passes"]);
    let [pass] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(pass, "state"), Some("abandoned"));
    assert_eq!(get_str(pass, "cause"), Some("judge_limit"));
    assert_eq!(get_u64(&result, "sweeps"), Some(5));
    assert_eq!(get_u64(&result, "sweep_bound"), Some(11));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    let blame = rows(rows(&result, "rounds")[0].get("site_ladders").unwrap(), "blame");
    assert_eq!(blame.len(), 3);
    for b in blame {
        assert!(
            get_u64(b, "sites_refuted").unwrap() + get_u64(b, "units_refuted").unwrap() > 0,
            "{b:?}"
        );
    }
}

#[test]
fn wp476_disagreeing_readers_keep_and_list_the_contested_macro() {
    let root = test_root("wp476-contested");
    let b = "namespace legacy { int f(int*); }";
    let policy = "stay legacy::f(int*)";
    let one = shared(&root, b, policy, &["--site-ladders"]);
    let patch = fs::read(root.join("final.patch")).unwrap();
    let result = shared(&root, b, policy, TWO);
    let [first, second] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(second, "state"), Some("no_advance"));
    assert_eq!(get_u64(second, "movers_gained"), Some(0));
    assert_eq!(first.get("image"), second.get("image"));
    assert_eq!(one.get("overlay"), result.get("overlay"));
    assert_eq!(patch, fs::read(root.join("final.patch")).unwrap());
    for site in [fun(rows(&result, "rounds")[0].get("site_ladders").unwrap()), fun(second)] {
        assert_eq!(get_u64(site, "rung"), Some(0));
        assert!(rows(site, "classes").iter().any(|v| v.as_str() == Some("contested")));
        assert!(!rows(site, "refutations").is_empty());
    }
    check_bound(&result);
}

#[test]
fn wp476_abandoned_second_pass_retains_the_exact_first_patch() {
    let root = test_root("wp476-abandoned");
    let defs = format!("{TEMPLATE}\nnamespace legacy {{ inline int* h(){{return nullptr;}} }}\n");
    let a = format!("{defs}namespace sub {{ namespace acme {{}}\n#include \"shared.h\"\n}}\n");
    let b = format!(
        "{defs}namespace legacy {{ inline int f(long*){{return 0;}} }}\nnamespace sub {{ namespace acme {{ int h(); }}\n#include \"shared.h\"\n}}\n"
    );
    let header = format!("{SHARED}static int other(){{return legacy::f((long*)0);}}\n");
    let attempt = |options: &[&str]| {
        run_with_options(
            &root,
            "4",
            &a,
            "stay legacy::f(long*)",
            &[("b.cpp", &b), ("shared.h", &header)],
            options,
        )
    };
    let one = attempt(&["--site-ladders"]);
    let patch = fs::read(root.join("final.patch")).unwrap();
    assert!(!patch.is_empty());
    let result = attempt(TWO);
    let [first, last] = rows(&result, "passes") else { panic!() };
    assert_eq!(get_str(last, "state"), Some("abandoned"));
    assert_eq!(get_str(last, "cause"), Some("judge_limit"));
    assert_eq!(last.get("image"), first.get("image"));
    assert_eq!(get_u64(last, "sweeps"), Some(5));
    assert_eq!(get_u64(&result, "sweeps"), Some(11));
    assert_eq!(one.get("overlay"), result.get("overlay"));
    assert_eq!(one.get("stayer_census"), result.get("stayer_census"));
    assert_eq!(patch, fs::read(root.join("final.patch")).unwrap());
    check_bound(&result);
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
        "4",
        &source(""),
        "",
        &[("b.cpp", &source("int h();")), ("shared.h", SHARED), ("defs.h", &defs)],
        TWO,
    );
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
