//! Worker-loss (`incomplete_verification`) and retry invariance tests for
//! `--site-ladders` and `--judged-control`.
//!
//! 1. Losing a verify reader (by double crash or `--observer-timeout`) in any
//!    comparison — pass 1, a later pass, the final `T(0)` gate, a replay
//!    recheck, or an engine judgment — must never silently publish a smaller
//!    patch as `refusal_free`. It must either match the clean patch (only when
//!    an earlier pass step-back leaves the clean result unchanged) or stop with
//!    `incomplete_verification`, name the missing reader in
//!    `publication.missing` and on stderr, account for every owned unit under
//!    `stop:incomplete_verification`, and publish an empty patch.
//! 2. Losing a plan map (`Phase::Map`, round 1) in `--judged-control` or an
//!    unruled pre-image map (`Phase::Map`, `FIRST_JUDGE_ROUND`) in either mode
//!    must likewise stop with `incomplete_verification`, name the missing
//!    reader in `publication.missing` and on stderr, and publish nothing.
//! 3. Retrying a verify reader after an attempt-1 crash (after writing its
//!    sidecars) must preserve `placement_missing == false`, `unexplained == 0`,
//!    and an identical patch and summary in both `--site-ladders` and
//!    `--judged-control`.
//!
//! Re-execs itself as the driver and the workers, as `wp477_worker_loss` does.
#![forbid(unsafe_code)]

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;

use slip_cli::args::{self, Invocation};
use slip_exec::worker::{FRAME_MAX, ToWorker, read_frame, write_frame};
use slip_model::json::{self, Value};
use slip_model::{End, Phase, RunRecord};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::{ExitCode, Stdio};
use std::{env, fs};

const DEFS: &str = "namespace legacy { struct Arg { int v; }; template<class T> int f(T*, Arg* a = nullptr){ return a ? a->v : 5; } }
namespace legacy { namespace { template<class T> int loc(T*, Arg* a = nullptr){ return a ? a->v : 5; } } }
#define FUN ::legacy::f
";
const SHARED: &str = "static int use(){ auto a = FUN(legacy::h()); return FUN(legacy::k(a)); }
static int more(){ int x = 0; return legacy::loc(&x); }
";
const HEAD: &str = "#include \"defs.h\"
namespace legacy { inline int* h(){ return nullptr; } }
namespace legacy { template<class T> int* k(T){ return nullptr; } }
";

const KEYED_MAIN: &str = "#include \"defs.h\"
namespace legacy { inline int* h(){return nullptr;} }
namespace legacy { inline int* k(int){return nullptr;} }
namespace sub { namespace acme { struct Z; int k(Z); int k(Z, Z); }
#include \"shared.h\"
}
namespace legacy { struct Arg {}; }
int foo() { legacy::Arg a; return f(&a); }
int main() { return 0; }
";
const KEYED_B: &str = "#include \"defs.h\"
namespace legacy { inline int* h(){return nullptr;} }
namespace legacy { inline int* k(int){return nullptr;} }
namespace sub { namespace acme { int h(); int k(int); }
#include \"shared.h\"
}
";
const KEYED_DEFS: &str = "namespace legacy { struct Key { int v; }; template<class T> int f(T*, Key* k = nullptr){return k ? k->v : 2;} }\n";
const KEYED_SHARED: &str = "#define FUN ::legacy::f
static int use(){ auto a = FUN(legacy::h()); return FUN(legacy::k(a)); }\n";

/// Runs the real `slip __worker` on attempt 1 so it executes the full verify
/// job and writes its attempt-1 sidecars, forwards `Ready` to the coordinator,
/// waits for the worker's `Done` frame, and then exits 1 without delivering
/// `Done` — reproducing a post-sidecar reply loss that forces a retry.
fn drop_first_verify_reply(args: &[std::ffi::OsString]) -> ExitCode {
    let mut child = proc::program(env::current_exe().unwrap())
        .args(args)
        .env("LADDERS_LOSS_DRIVER", "1")
        .env_remove("LADDERS_CRASH_ONCE_MARKER")
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut child_out = child.stdout.take().unwrap();
    let mut out = std::io::stdout().lock();
    // Forward `Ready` so the coordinator dispatches the first `Job`.
    if let Ok(Some(ready)) = read_frame(&mut child_out, FRAME_MAX) {
        let _ = write_frame(&mut out, &ready);
    }
    // Wait for the real worker to finish the job (writing its sidecars) and
    // emit `Done`, then swallow `Done` and exit non-zero so the coordinator
    // marks attempt 1 `End::Crashed` and retries attempt 2.
    let _ = read_frame(&mut child_out, FRAME_MAX);
    drop(child_out);
    let _ = child.wait();
    ExitCode::FAILURE
}

/// Proxies one real `slip __worker` and fails (exit 1) or stalls (timeout)
/// when a dispatched `Job` matches `spec` (`<phase>:<round>:<path_suffix>`).
fn proxy_lose_job(args: &[std::ffi::OsString], spec: &str, slow: bool) -> ExitCode {
    let mut parts = spec.splitn(3, ':');
    let phase_spec = parts.next().unwrap_or("");
    let round_spec = parts.next().unwrap_or("");
    let suffix = parts.next().unwrap_or("");

    let mut child = proc::program(env::current_exe().unwrap())
        .args(args)
        .env("LADDERS_LOSS_DRIVER", "1")
        .env_remove("LADDERS_LOSE_SPEC")
        .env_remove("LADDERS_SLOW")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut child_in = child.stdin.take().unwrap();
    let mut child_out = child.stdout.take().unwrap();
    let mut stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout().lock();

    // Forward `Ready`.
    let Ok(Some(ready)) = read_frame(&mut child_out, FRAME_MAX) else {
        let _ = child.wait();
        return ExitCode::FAILURE;
    };
    if write_frame(&mut stdout, &ready).is_err() {
        let _ = child.wait();
        return ExitCode::FAILURE;
    }

    while let Ok(Some(frame)) = read_frame(&mut stdin, FRAME_MAX) {
        let decoded = ToWorker::decode(&frame);
        let expects_reply = matches!(decoded, Ok(ToWorker::Job(_)));
        if let Ok(ToWorker::Job(job)) = decoded {
            let phase_ok = match phase_spec {
                "verify" => job.phase == Phase::Verify,
                "map" => job.phase == Phase::Map,
                _ => false,
            };
            let round_ok = match round_spec {
                "any" => true,
                "plan" => job.round == 1,
                "pre" => job.round == (1_u64 << 63),
                hex if hex.starts_with("0x") => {
                    u64::from_str_radix(&hex[2..], 16).ok() == Some(job.round)
                }
                _ => false,
            };
            let path_ok = job.observer.main.path.ends_with(suffix.as_bytes());
            if phase_ok && round_ok && path_ok {
                drop(child_in);
                drop(child_out);
                let _ = child.kill();
                let _ = child.wait();
                if slow {
                    std::thread::sleep(std::time::Duration::from_mins(10));
                }
                return ExitCode::FAILURE;
            }
        }
        if write_frame(&mut child_in, &frame).is_err() {
            break;
        }
        if expects_reply {
            let Ok(Some(reply)) = read_frame(&mut child_out, FRAME_MAX) else {
                break;
            };
            if write_frame(&mut stdout, &reply).is_err() {
                break;
            }
        }
    }
    drop(child_in);
    drop(child_out);
    let _ = child.wait();
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if env::var_os("LADDERS_LOSS_DRIVER").is_some() {
        if let Ok(spec) = env::var("LADDERS_LOSE_SPEC")
            && !spec.is_empty()
            && matches!(args::parse(&args), Ok(Invocation::Worker(_)))
        {
            return proxy_lose_job(&args, &spec, env::var_os("LADDERS_SLOW").is_some());
        }
        let lost = env::var("LADDERS_LOSE").unwrap_or_default();
        let here = format!("verify-diagnostics-{lost}");
        if !lost.is_empty() && args.iter().any(|a| a.to_string_lossy().ends_with(&here)) {
            if env::var_os("LADDERS_SLOW").is_some() {
                std::thread::sleep(std::time::Duration::from_mins(10));
            }
            return ExitCode::FAILURE;
        }
        if let Ok(marker) = env::var("LADDERS_CRASH_ONCE_MARKER")
            && let Ok(Invocation::Worker(a)) = args::parse(&args)
            && a.verify_diagnostics_dir.is_some()
            && fs::OpenOptions::new().write(true).create_new(true).open(&marker).is_ok()
        {
            return drop_first_verify_reply(&args);
        }
        let code = slip_cli::run(&args, &mut std::io::stdout().lock(), &mut std::io::stderr());
        return slip_exec::signals::finish(code);
    }

    let cases: [(&str, fn()); 6] = [
        ("later_pass_and_final_gate_worker_loss", test_later_pass_and_final_gate_worker_loss),
        ("replay_recheck_worker_loss", test_replay_recheck_worker_loss),
        (
            "verify_retry_after_first_attempt_crash_preserves_summary",
            test_verify_retry_after_first_attempt_crash_preserves_summary,
        ),
        ("engine_verify_and_plan_map_worker_loss", test_engine_verify_and_plan_map_worker_loss),
        ("pre_image_map_worker_loss_both_modes", test_pre_image_map_worker_loss_both_modes),
        (
            "placement_probe_and_excluded_worker_loss_both_modes",
            test_placement_probe_and_excluded_worker_loss_both_modes,
        ),
    ];

    if args.iter().any(|a| a == "--list") {
        for (name, _) in cases {
            println!("{name}: test");
        }
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--ignored") {
        return ExitCode::SUCCESS;
    }
    let filters: Vec<String> = args
        .iter()
        .filter_map(|a| a.to_str())
        .filter(|a| !a.starts_with('-'))
        .map(str::to_owned)
        .collect();
    for (name, func) in cases {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        func();
        println!("test {name} ... ok");
    }
    ExitCode::SUCCESS
}

#[derive(Debug)]
struct Got {
    stop: String,
    movers: u64,
    stayers: u64,
    stayer_rules: BTreeMap<String, u64>,
    unexplained: u64,
    placement_missing: Option<bool>,
    missing: Vec<String>,
    last_round: u64,
    replays: usize,
    pass_states: Vec<String>,
    patch: String,
    stderr: String,
}

fn parse_summary(summary_path: &Path, patch_path: &Path, stderr: String) -> Got {
    let s = json::parse(&fs::read(summary_path).unwrap()).unwrap();
    let last_round_obj = s.get("rounds").unwrap().as_array().unwrap().last().unwrap();
    let gate = last_round_obj.get("publication");
    let missing = gate
        .and_then(|g| g.get("missing"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|v| {
                    v.get("main")
                        .and_then(Value::as_str)
                        .or_else(|| v.as_str())
                        .map_or_else(|| format!("{v:?}"), str::to_owned)
                })
                .collect()
        })
        .unwrap_or_default();
    let census = s.get("stayer_census").unwrap();
    let mut stayer_rules = BTreeMap::new();
    if let Some(Value::Object(entries)) = census.get("by_rule") {
        for (k, v) in entries {
            if let Some(n) = v.as_u64() {
                stayer_rules.insert(k.clone(), n);
            }
        }
    }
    let placement_missing = last_round_obj
        .get("site_ladders")
        .and_then(|l| l.get("placement_missing"))
        .and_then(Value::as_bool);
    let replays = s.get("replays").and_then(Value::as_array).map_or(0, <[Value]>::len);
    let pass_states = s
        .get("passes")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|p| p.get("state").and_then(Value::as_str).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    Got {
        stop: s.get("stop_reason").unwrap().as_str().unwrap().to_owned(),
        movers: census.get("movers").and_then(Value::as_u64).unwrap_or(0),
        stayers: census.get("stayers").and_then(Value::as_u64).unwrap_or(0),
        stayer_rules,
        unexplained: census.get("unexplained").and_then(Value::as_u64).unwrap_or(0),
        placement_missing,
        missing,
        last_round: gate.and_then(|g| g.get("verify_round")).and_then(Value::as_u64).unwrap_or(0),
        replays,
        pass_states,
        patch: fs::read_to_string(patch_path).unwrap(),
        stderr,
    }
}

#[derive(Clone, Copy)]
enum Loss<'a> {
    None,
    VerifyRound(u64),
    Spec(&'a str),
}

fn run_fixture_with_loss(
    tag: &str,
    files: &[(&str, String)],
    units: &[&str],
    standard: &str,
    extra_args: &[&str],
    loss: Loss<'_>,
    slow: bool,
) -> Got {
    let root = scratch::Scratch::in_test_root_or_temp(tag).unwrap().canonicalized().unwrap();
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let cc = oracle::oracle().as_command_word().display();
    let dir = src.display();
    let db: Vec<String> = units
        .iter()
        .map(|f| {
            format!(
                r#"{{"directory":"{dir}","file":"{dir}/{f}","arguments":["{cc}","-std={standard}","-I{dir}","-c","{dir}/{f}"]}}"#
            )
        })
        .collect();
    fs::write(src.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();

    let mut cmd = proc::program(env::current_exe().unwrap());
    cmd.env("SLIP_HARNESS", "1").env("LADDERS_LOSS_DRIVER", "1");
    match loss {
        Loss::None => {}
        Loss::VerifyRound(n) => {
            cmd.env("LADDERS_LOSE", n.to_string());
        }
        Loss::Spec(spec) => {
            cmd.env("LADDERS_LOSE_SPEC", spec);
        }
    }
    cmd.args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    cmd.args(extra_args);
    if slow {
        cmd.env("LADDERS_SLOW", "1").args(["--observer-timeout", "10"]);
    }
    for (flag, name) in [
        ("--policy", "src/policy"),
        ("--db", "src/compile_commands.json"),
        ("--owned", "src"),
        ("--store", "store"),
        ("--summary", "summary"),
        ("--relative-to", "src"),
        ("--vfs", "vfs"),
        ("--patch", "patch"),
    ] {
        cmd.arg(flag).arg(root.join(name));
    }
    let output = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{tag}: {stderr}");
    parse_summary(&root.join("summary"), &root.join("patch"), stderr)
}

fn run_fixture(
    tag: &str,
    files: &[(&str, String)],
    units: &[&str],
    standard: &str,
    extra_args: &[&str],
    lose: Option<u64>,
    slow: bool,
) -> Got {
    run_fixture_with_loss(
        tag,
        files,
        units,
        standard,
        extra_args,
        lose.map_or(Loss::None, Loss::VerifyRound),
        slow,
    )
}

fn test_later_pass_and_final_gate_worker_loss() {
    let body = |acme: &str, main: &str| {
        format!(
            "{HEAD}namespace sub {{ namespace acme {{ {acme} }}\n#include \"shared.h\"\n}}\n{main}\n"
        )
    };
    let files = [
        ("defs.h", DEFS.to_owned()),
        ("shared.h", SHARED.to_owned()),
        (
            "m.cpp",
            body(
                "struct Z; int k(Z); int k(Z, Z);",
                "int other(); int main(){ return sub::use() * 10 + 1 + other(); }",
            ),
        ),
        ("b.cpp", body("int h(); int k(int);", "int other(){ return 1 + sub::use(); }")),
        ("policy", String::new()),
    ];
    let args = ["--site-ladders", "--judge-rounds", "10", "--passes", "3"];
    let clean =
        run_fixture("ladders-gate-clean", &files, &["m.cpp", "b.cpp"], "c++23", &args, None, false);
    assert_eq!(clean.stop, "refusal_free", "{clean:?}");
    assert_eq!(clean.movers, 4, "{clean:?}");
    let total_owned = clean.movers + clean.stayers;
    assert_eq!(total_owned, 5, "expected 5 owned units in two-reader fixture: {clean:?}");
    assert!(!clean.patch.is_empty());
    let count = clean.last_round - (1_u64 << 63);
    assert!(count >= 2, "expected multiple verify rounds including final gate: {clean:?}");

    let expected_rules = BTreeMap::from([("stop:incomplete_verification".to_owned(), total_owned)]);
    let mut incomplete_seen = 0usize;
    for slow in [false, true] {
        let range = if slow { count..=count } else { 0..=count };
        for n in range {
            let got = run_fixture(
                &format!("ladders-gate-loss-{slow}-{n}"),
                &files,
                &["m.cpp", "b.cpp"],
                "c++23",
                &args,
                Some(n),
                slow,
            );
            if got.stop == "incomplete_verification" {
                assert!(
                    got.patch.is_empty(),
                    "slow={slow} lost={n}/{count}: incomplete_verification must publish empty patch"
                );
                assert!(
                    !got.missing.is_empty(),
                    "slow={slow} lost={n}/{count}: publication.missing must name lost reader: {got:?}"
                );
                assert!(
                    got.stderr.contains("incomplete verification: missing reader"),
                    "slow={slow} lost={n}/{count}: stderr must name missing reader: {got:?}"
                );
                assert_eq!(
                    got.movers, 0,
                    "slow={slow} lost={n}/{count}: unpublished run must report 0 movers: {got:?}"
                );
                assert_eq!(
                    got.stayers, total_owned,
                    "slow={slow} lost={n}/{count}: every owned unit must be a stayer: {got:?}"
                );
                assert_eq!(
                    got.stayer_rules, expected_rules,
                    "slow={slow} lost={n}/{count}: stayers must be attributed to stop:incomplete_verification: {got:?}"
                );
                incomplete_seen += 1;
            } else {
                assert_eq!(
                    got.patch, clean.patch,
                    "slow={slow} lost={n}/{count}: lost reader silently changed patch: {got:?}"
                );
            }
            if n == count {
                assert_eq!(
                    got.stop, "incomplete_verification",
                    "final gate loss (slow={slow}) must stop with incomplete_verification: {got:?}"
                );
            }
        }
    }
    assert!(
        incomplete_seen >= 2,
        "expected pass-2 and final-gate losses to trigger incomplete_verification"
    );
}

fn test_replay_recheck_worker_loss() {
    let files = [
        ("m.cpp", KEYED_MAIN.to_owned()),
        ("b.cpp", KEYED_B.to_owned()),
        ("defs.h", KEYED_DEFS.to_owned()),
        ("shared.h", KEYED_SHARED.to_owned()),
        ("policy", "stay legacy::Arg\n".to_owned()),
    ];
    let args =
        ["--site-ladders", "--judge-rounds", "8", "--passes", "2", "--no-old-spelling-aliases"];
    let clean = run_fixture(
        "ladders-replay-clean",
        &files,
        &["m.cpp", "b.cpp"],
        "c++17",
        &args,
        None,
        false,
    );
    assert_eq!(clean.stop, "refusal_free", "{clean:?}");
    assert_eq!(clean.pass_states, ["banked", "stepped_back"], "{clean:?}");
    assert_eq!(clean.replays, 1, "clean run must exercise a replay recheck: {clean:?}");
    assert!(!clean.patch.is_empty());
    let total_owned = clean.movers + clean.stayers;

    // The clean run's final verify round is the replay recheck itself.
    let recheck_n = clean.last_round - (1_u64 << 63);
    let lost = run_fixture(
        "ladders-replay-loss",
        &files,
        &["m.cpp", "b.cpp"],
        "c++17",
        &args,
        Some(recheck_n),
        false,
    );
    assert_eq!(
        lost.stop, "incomplete_verification",
        "lost reader at replay recheck must stop with incomplete_verification: {lost:?}"
    );
    assert!(lost.patch.is_empty(), "replay recheck loss must publish nothing");
    assert!(
        !lost.missing.is_empty(),
        "replay recheck loss must name missing reader in publication.missing: {lost:?}"
    );
    assert!(
        lost.stderr.contains("incomplete verification: missing reader"),
        "replay recheck loss must report missing reader on stderr: {lost:?}"
    );
    assert_eq!(lost.movers, 0, "replay recheck loss must report 0 movers: {lost:?}");
    assert_eq!(
        lost.stayers, total_owned,
        "replay recheck loss must mark all owned units as stayers: {lost:?}"
    );
    assert_eq!(
        lost.stayer_rules,
        BTreeMap::from([("stop:incomplete_verification".to_owned(), total_owned)]),
        "replay recheck loss must attribute stayers to stop:incomplete_verification: {lost:?}"
    );
    assert_eq!(lost.replays, 1, "loss must occur during the replay recheck: {lost:?}");
}

fn verify_run_had_crash_then_complete(store: &Path) -> bool {
    let runs_dir = store.join("runs");
    let Ok(entries) = fs::read_dir(&runs_dir) else { return false };
    for entry in entries.flatten() {
        let Ok(sub) = fs::read_dir(entry.path()) else { continue };
        for file in sub.flatten() {
            let Ok(bytes) = fs::read(file.path()) else { continue };
            let Ok(run) = RunRecord::from_bytes(&bytes) else { continue };
            if run.run.phase == Phase::Verify {
                let had_crash = run.jobs.iter().any(|j| j.end == End::Crashed);
                let had_done = run.jobs.iter().any(|j| j.end == End::Completed);
                if had_crash && had_done {
                    return true;
                }
            }
        }
    }
    false
}

fn test_verify_retry_after_first_attempt_crash_preserves_summary() {
    let header =
        "namespace legacy {\nstruct A { int v = 1; };\ninline int f(A a) { return a.v + 2; }\n}\n";
    let a_cpp = "#include \"h.h\"\nint main() { legacy::A a; return legacy::f(a); }\n";
    let z_cpp = "#include \"h.h\"\nint other() { legacy::A a; return legacy::f(a); }\n";
    let files = [
        ("h.h", header.to_owned()),
        ("a.cpp", a_cpp.to_owned()),
        ("z.cpp", z_cpp.to_owned()),
        ("policy", String::new()),
    ];

    for (mode_name, mode_flag) in [("ladders", "--site-ladders"), ("engine", "--judged-control")] {
        let args = [mode_flag, "--judge-rounds", "10"];
        let clean = run_fixture(
            &format!("retry-clean-{mode_name}"),
            &files,
            &["a.cpp", "z.cpp"],
            "c++23",
            &args,
            None,
            false,
        );
        assert_eq!(clean.stop, "refusal_free", "{mode_name}: {clean:?}");
        assert_eq!(clean.movers, 2, "{mode_name}: {clean:?}");
        assert_eq!(clean.stayers, 0, "{mode_name}: {clean:?}");
        assert_eq!(clean.unexplained, 0, "{mode_name}: {clean:?}");
        assert_eq!(clean.placement_missing, Some(false), "{mode_name}: {clean:?}");

        // Keep Scratch alive while checking store/runs for End::Crashed + End::Completed.
        let root = scratch::Scratch::in_test_root_or_temp(&format!("retry-crash-{mode_name}"))
            .unwrap()
            .canonicalized()
            .unwrap();
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        for (name, text) in &files {
            fs::write(src.join(name), text).unwrap();
        }
        let cc = oracle::oracle().as_command_word().display();
        let dir = src.display();
        let db = ["a.cpp", "z.cpp"].map(|f| {
            format!(
                r#"{{"directory":"{dir}","file":"{dir}/{f}","arguments":["{cc}","-std=c++23","-I{dir}","-c","{dir}/{f}"]}}"#
            )
        });
        fs::write(src.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();

        let mut cmd = proc::program(env::current_exe().unwrap());
        cmd.env("SLIP_HARNESS", "1")
            .env("LADDERS_LOSS_DRIVER", "1")
            .env("LADDERS_CRASH_ONCE_MARKER", root.join("crashed-once"))
            .args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"])
            .args(args);
        for (flag, name) in [
            ("--policy", "src/policy"),
            ("--db", "src/compile_commands.json"),
            ("--owned", "src"),
            ("--store", "store"),
            ("--summary", "summary"),
            ("--relative-to", "src"),
            ("--vfs", "vfs"),
            ("--patch", "patch"),
        ] {
            cmd.arg(flag).arg(root.join(name));
        }
        let output = cmd.output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{mode_name} retry: {stderr}");
        assert!(
            verify_run_had_crash_then_complete(&root.join("store")),
            "{mode_name}: test must non-vacuously trigger a verify crash + retry"
        );
        let retried =
            parse_summary(&root.join("summary"), &root.join("patch"), stderr.into_owned());
        assert_eq!(retried.stop, clean.stop, "{mode_name}: {retried:?}");
        assert_eq!(retried.movers, clean.movers, "{mode_name}: {retried:?}");
        assert_eq!(retried.stayers, clean.stayers, "{mode_name}: {retried:?}");
        assert_eq!(retried.unexplained, 0, "{mode_name}: {retried:?}");
        assert_eq!(retried.placement_missing, Some(false), "{mode_name}: {retried:?}");
        assert_eq!(retried.patch, clean.patch, "{mode_name}: retried patch differs from clean");
    }
}

fn assert_incomplete_for(got: &Got, ctx: &str, expected_unit: &str, total_owned: u64) {
    assert_eq!(got.stop, "incomplete_verification", "{ctx}: {got:?}");
    assert!(got.patch.is_empty(), "{ctx}: incomplete_verification must publish empty patch");
    assert_eq!(got.movers, 0, "{ctx}: unpublished run must report 0 movers: {got:?}");
    assert_eq!(got.stayers, total_owned, "{ctx}: all owned units must stay: {got:?}");
    assert_eq!(
        got.stayer_rules,
        BTreeMap::from([("stop:incomplete_verification".to_owned(), total_owned)]),
        "{ctx}: stayers must be attributed to stop:incomplete_verification: {got:?}"
    );
    assert!(
        got.missing.iter().any(|m| m.ends_with(expected_unit)),
        "{ctx}: publication.missing must name {expected_unit}: {got:?}"
    );
    assert!(
        got.stderr.contains("incomplete verification: missing reader")
            && got.stderr.contains(expected_unit),
        "{ctx}: stderr must report missing reader {expected_unit}: {got:?}"
    );
}

fn two_reader_files() -> [(&'static str, String); 4] {
    let header =
        "namespace legacy {\nstruct A { int v = 1; };\ninline int f(A a) { return a.v + 2; }\n}\n";
    let a_cpp = "#include \"h.h\"\nint main() { legacy::A a; return legacy::f(a); }\n";
    let z_cpp = "#include \"h.h\"\nint other() { legacy::A a; return legacy::f(a); }\n";
    [
        ("h.h", header.to_owned()),
        ("a.cpp", a_cpp.to_owned()),
        ("z.cpp", z_cpp.to_owned()),
        ("policy", String::new()),
    ]
}

fn test_engine_verify_and_plan_map_worker_loss() {
    let files = two_reader_files();
    let args = ["--judged-control", "--judge-rounds", "10"];
    let clean = run_fixture_with_loss(
        "engine-loss-clean",
        &files,
        &["a.cpp", "z.cpp"],
        "c++23",
        &args,
        Loss::None,
        false,
    );
    assert_eq!(clean.stop, "refusal_free", "{clean:?}");
    assert_eq!(clean.movers, 2, "{clean:?}");
    assert_eq!(clean.stayers, 0, "{clean:?}");
    assert!(!clean.patch.is_empty());

    for unit in ["a.cpp", "z.cpp"] {
        for slow in [false, true] {
            let spec = format!("verify:any:/{unit}");
            let got = run_fixture_with_loss(
                &format!("engine-verify-loss-{unit}-{slow}"),
                &files,
                &["a.cpp", "z.cpp"],
                "c++23",
                &args,
                Loss::Spec(&spec),
                slow,
            );
            assert_incomplete_for(&got, &format!("engine verify {unit} slow={slow}"), unit, 2);
        }
    }

    for slow in [false, true] {
        let got = run_fixture_with_loss(
            &format!("engine-plan-map-loss-{slow}"),
            &files,
            &["a.cpp", "z.cpp"],
            "c++23",
            &args,
            Loss::Spec("map:plan:/z.cpp"),
            slow,
        );
        assert_incomplete_for(&got, &format!("engine plan map z.cpp slow={slow}"), "z.cpp", 2);
    }
}

fn test_pre_image_map_worker_loss_both_modes() {
    let files = two_reader_files();
    for (mode_name, mode_flag) in [("ladders", "--site-ladders"), ("engine", "--judged-control")] {
        let args = [mode_flag, "--judge-rounds", "10"];
        for slow in [false, true] {
            let got = run_fixture_with_loss(
                &format!("pre-image-loss-{mode_name}-{slow}"),
                &files,
                &["a.cpp", "z.cpp"],
                "c++23",
                &args,
                Loss::Spec("map:pre:/a.cpp"),
                slow,
            );
            assert_incomplete_for(
                &got,
                &format!("{mode_name} pre-image map a.cpp slow={slow}"),
                "a.cpp",
                2,
            );
        }
    }
}

fn run_placement_fixture(
    tag: &str,
    files: &[(&str, String)],
    db_entries: &[(&str, bool)],
    extra_args: &[&str],
    loss: Loss<'_>,
    slow: bool,
) -> Got {
    let root = scratch::Scratch::in_test_root_or_temp(tag).unwrap().canonicalized().unwrap();
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let cc = oracle::oracle().as_command_word().display();
    let dir = src.display();
    let db: Vec<String> = db_entries
        .iter()
        .map(|(f, is_asm)| {
            if *is_asm {
                format!(
                    r#"{{"directory":"{dir}","file":"{dir}/{f}","arguments":["{cc}","-I{dir}","-c","{dir}/{f}"]}}"#
                )
            } else {
                format!(
                    r#"{{"directory":"{dir}","file":"{dir}/{f}","arguments":["{cc}","-std=c++20","-I{dir}","-c","{dir}/{f}"]}}"#
                )
            }
        })
        .collect();
    fs::write(src.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();

    let mut cmd = proc::program(env::current_exe().unwrap());
    cmd.env("SLIP_HARNESS", "1").env("LADDERS_LOSS_DRIVER", "1");
    match loss {
        Loss::None => {}
        Loss::VerifyRound(n) => {
            cmd.env("LADDERS_LOSE", n.to_string());
        }
        Loss::Spec(spec) => {
            cmd.env("LADDERS_LOSE_SPEC", spec);
        }
    }
    if slow {
        cmd.env("LADDERS_SLOW", "1");
    }
    cmd.args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    if slow {
        cmd.args(["--observer-timeout", "1"]);
    }
    cmd.args(extra_args);
    for (flag, name) in [
        ("--policy", "src/policy"),
        ("--db", "src/compile_commands.json"),
        ("--owned", "src"),
        ("--store", "store"),
        ("--summary", "summary"),
        ("--relative-to", "src"),
        ("--vfs", "vfs"),
        ("--patch", "patch"),
    ] {
        cmd.arg(flag).arg(root.join(name));
    }
    let output = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{tag}: {stderr}");
    parse_summary(&root.join("summary"), &root.join("patch"), stderr.into_owned())
}

fn test_placement_probe_and_excluded_worker_loss_both_modes() {
    let placement_h = "#ifdef A6_SCOPE\n\
#define WRAP namespace hidden {\n\
WRAP\n\
#undef WRAP\n\
#define WRAP }\n\
WRAP\n\
#endif\n\
namespace legacy {\n\
inline int move() { return 1; }\n\
namespace {\n\
int stay() { return 2; }\n\
int other() { return 3; }\n\
}\n\
}\n";
    let files = [
        ("placement.h", placement_h.to_owned()),
        (
            "first.cpp",
            "#include \"placement.h\"\nint first() { return legacy::move() + legacy::stay() + legacy::other(); }\n"
                .to_owned(),
        ),
        (
            "second.cpp",
            "#include \"placement.h\"\nint second() { return legacy::move() + legacy::stay() + legacy::other(); }\n"
                .to_owned(),
        ),
        (
            "own.cpp",
            "namespace legacy { int own() { return 4; } }\nint third() { return legacy::own(); }\n"
                .to_owned(),
        ),
        ("text.S", ".text\n".to_owned()),
        ("policy", "stay legacy::(anonymous namespace)::stay()\n".to_owned()),
    ];
    let db = [("first.cpp", false), ("second.cpp", false), ("own.cpp", false), ("text.S", true)];
    // 4 owned units: move, stay, other, own.
    let total_owned = 4;

    let probe_jobs = [
        ("excluded-preprocess", "map:0x1000000000000000:/text.S", "text.S"),
        ("fact-discover", "map:0x4000000000000000:/first.cpp", "first.cpp"),
        ("plan-discover", "map:0x4000000000000004:/own.cpp", "own.cpp"),
        ("plan-check", "map:0x4000000000000005:/first.cpp", "first.cpp"),
        ("plan-map", "map:plan:/first.cpp", "first.cpp"),
    ];

    for (mode_name, mode_flag) in [("ladders", "--site-ladders"), ("engine", "--judged-control")] {
        let args = [mode_flag, "--closed-world", "--placement-assumptions", "--judge-rounds", "10"];
        let clean = run_placement_fixture(
            &format!("placement-clean-{mode_name}"),
            &files,
            &db,
            &args,
            Loss::None,
            false,
        );
        assert_eq!(clean.stop, "refusal_free", "{mode_name} clean: {clean:?}");
        assert_eq!(clean.movers, 3, "{mode_name} clean: {clean:?}");
        assert_eq!(clean.stayers, 1, "{mode_name} clean: {clean:?}");
        assert!(!clean.patch.is_empty());

        for (job_label, spec, expected_unit) in probe_jobs {
            for slow in [false, true] {
                let got = run_placement_fixture(
                    &format!("placement-{job_label}-{mode_name}-{slow}"),
                    &files,
                    &db,
                    &args,
                    Loss::Spec(spec),
                    slow,
                );
                assert_incomplete_for(
                    &got,
                    &format!("{mode_name} {job_label} slow={slow}"),
                    expected_unit,
                    total_owned,
                );
            }
        }

        // Control: an excluded entry whose finished worker refuses preprocessing
        // (`#error` in an assembly file) is NOT a worker loss; assumptions disable
        // cleanly and the run completes with its refusal_free 1-mover patch.
        let mut refused_files = files.clone();
        refused_files[4] = ("text.S", "#error cannot preprocess\n".to_owned());
        let refused = run_placement_fixture(
            &format!("placement-refused-excluded-{mode_name}"),
            &refused_files,
            &db,
            &args,
            Loss::None,
            false,
        );
        assert_eq!(refused.stop, "refusal_free", "{mode_name} refused excluded: {refused:?}");
        assert_eq!(refused.movers, 1, "{mode_name} refused excluded: {refused:?}");
        assert!(refused.missing.is_empty(), "{mode_name} refused excluded: {refused:?}");
        assert!(
            refused.stderr.contains("placement assumptions requested but disabled"),
            "{mode_name} refused excluded: {refused:?}"
        );
    }
}
