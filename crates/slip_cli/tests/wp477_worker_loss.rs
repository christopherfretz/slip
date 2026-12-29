//! Re-exec this test as the real driver and workers. Selected verify jobs
//! exit before replying or return incomplete skipped-group evidence.
//! The shipped command needs no worker-failure switch.
#![forbid(unsafe_code)]

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;

use slip_cli::args::{self, Invocation};
use slip_cli::worker::VerifyTask;
use slip_exec::worker::{Job, ServeOptions, Task, serve};
use slip_model::json::{self, Value};
use slip_model::{Phase, Shard};
use std::env;
use std::fs;
use std::process::ExitCode;

const OWNED_MACRO: &str = "unsupported ownership/skipped-group-reads-owned-macro";
const TAINTED: &str = "unsupported ownership/skipped-group-in-tainted-file";

struct LosingWorker(VerifyTask, String);

impl Task for LosingWorker {
    fn run(&mut self, job: &Job) -> Result<Shard, String> {
        let witness = job.observer.main.path.ends_with(b"/c.cpp");
        let lose = match self.1.as_str() {
            "all" => true,
            "witness" => witness,
            "retry" => witness && job.round == (1_u64 << 63) + 1,
            _ => false,
        };
        if job.phase == Phase::Verify && lose {
            std::process::exit(1);
        }
        let mut shard = self.0.run(job)?;
        if job.phase == Phase::Verify && witness && self.1.starts_with("pending_") {
            // Keep the survey intact. The post shard originally has a
            // matching group, so a missing guard would let it publish.
            let pending = shard.ownership_pending.as_mut().unwrap();
            assert_eq!(pending.causes, [OWNED_MACRO]);
            assert!(shard.pending_sites.is_some());
            match self.1.as_str() {
                "pending_no_sites" => shard.pending_sites = None,
                "pending_causes_differ" => pending.causes = vec![TAINTED.into()],
                _ => {}
            }
            shard.validate().unwrap();
        }
        Ok(shard)
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let Ok(mode) = env::var("WP477_LOSS") {
        if let Ok(Invocation::Worker(a)) = args::parse(&args)
            && a.verify_diagnostics_dir.is_some()
        {
            let options = ServeOptions {
                tool: slip_cli::version_line(),
                stack_bytes: usize::try_from(a.worker_stack).unwrap_or(usize::MAX),
                max_jobs: a.worker_jobs,
            };
            let worker = LosingWorker(VerifyTask::new(a.findings, a.locate), mode);
            serve(worker, &options, std::io::stdin(), std::io::stdout()).unwrap();
            return ExitCode::SUCCESS;
        }
        let code = slip_cli::run(&args, &mut std::io::stdout().lock(), &mut std::io::stderr());
        return slip_exec::signals::finish(code);
    }
    for (label, mode, flags) in [
        ("merge_control", "control", &[][..]),
        ("all_workers", "all", &[]),
        ("only_merge_witness", "witness", &[]),
        ("only_retry", "retry", &[]),
        ("judge", "witness", &["--judge-rounds", "4"]),
        ("ladder", "witness", &["--site-ladders", "--judge-rounds", "1"]),
        // This worker has no answer for the comparison of the emitted code.
        ("judged_control", "witness", &["--judged-control", "--records-only"]),
        ("ladder_terminal", "retry", &["--site-ladders", "--judge-rounds", "1"]),
        ("pending_control", "pending_control", &[]),
        ("pending_no_sites", "pending_no_sites", &[]),
        ("pending_causes_differ", "pending_causes_differ", &[]),
    ] {
        if args.iter().any(|a| a == "--list") {
            println!("{label}: test");
        } else if !args.iter().any(|a| a == "--ignored") {
            check(mode, flags);
            println!("test {label} ... ok");
        }
    }
    ExitCode::SUCCESS
}

// This dependent overload set forces a genuine candidate judge pass.
const OFFER: &str = r"
namespace legacy {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
template<class T> int call(T t) { return legacy::pick(t); }
int instantiate() { return call(42); }
";

// Give the early loss a concurrent parse failure. With terminal loss
// the initial image parses, so the observed merge pins hook instead.
const STRINGIZED: &str = r"
namespace legacy { int f() { return 0; } }
#define XX(x) (#x, x)
int main() { return XX(legacy::f()); }
";

fn migrate(
    mode: &str,
    flags: &[&str],
    root: &std::path::Path,
    steps: Option<&std::path::Path>,
) -> std::process::Output {
    let mut command = proc::program(env::current_exe().unwrap());
    command
        .env("SLIP_HARNESS", "1")
        .env("WP477_LOSS", mode)
        .args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"])
        .args(flags)
        .args(["--rounds-dir".into(), root.join("rounds")])
        .arg("--db")
        .arg(root.join("src").join("compile_commands.json"))
        .arg("--owned")
        .arg(root.join("src"))
        .arg("--readonly")
        .arg(root.join("src").join("dep"))
        .arg("--store")
        .arg(root.join("store"))
        .arg("--summary")
        .arg(root.join("summary"))
        .arg("--relative-to")
        .arg(root.join("src"))
        .args(["--vfs".into(), root.join("vfs")])
        .arg("--patch")
        .arg(root.join("patch"));
    command.args(steps.map(|_| "--steps")).args(steps);
    command.output().unwrap()
}

fn check(mode: &str, flags: &[&str]) {
    let root =
        scratch::Scratch::in_test_root_or_temp("wp477-loss").unwrap().canonicalized().unwrap();
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    let ladder = flags.contains(&"--site-ladders");
    let offer = match (ladder, mode) {
        (true, "witness") => STRINGIZED,
        (false, _) if !flags.is_empty() => OFFER,
        _ => "",
    };
    fs::write(src.join("m.cpp"),format!("namespace legacy {{ int hook(int x){{return x;}} }}\nnamespace legacy {{ int spare(){{return 0;}} }}\n{offer}")).unwrap();
    fs::write(src.join("b.cpp"), "int user2(){return 2;}\n").unwrap();
    let (reader, dependency) = if mode.starts_with("pending_") {
        ("#define Y_H 1\n#include \"dep/d.h\"\n", "#ifndef Y_H\n#include \"missing.h\"\n#endif\n")
    } else {
        ("#include \"dep/d.h\"\n", "namespace acme { int hook(int); }\n")
    };
    fs::write(src.join("c.cpp"), reader).unwrap();
    fs::write(src.join("dep/d.h"), dependency).unwrap();
    let cc = oracle::oracle().as_command_word().display();
    let units = ["m.cpp", "b.cpp", "c.cpp"];
    let db = units.map(|file| {
        let dir = src.display();
        format!(r#"{{"directory":"{dir}","file":"{dir}/{file}","arguments":["{cc}","-std=c++20","-c","{dir}/{file}"]}}"#)
    });
    fs::write(src.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    let run = |steps: Option<&std::path::Path>| migrate(mode, flags, &root, steps);
    let output = run(None);
    if flags.contains(&"--judged-control") {
        return no_line_accepts(&check_list(output.status.code(), &root), &root, &run);
    }
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let result = json::parse(&fs::read(root.join("summary")).unwrap()).unwrap();
    let patch = fs::read_to_string(root.join("patch")).unwrap();
    let rounds = result.get("rounds").unwrap().as_array().unwrap();
    let gate = rounds.last().unwrap().get("publication").unwrap();
    let missing = gate.get("missing").unwrap().as_array().unwrap();
    if mode.starts_with("pending_") {
        assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
        assert!(missing.is_empty());
        check_pending(mode, &result, &patch);
        return;
    }
    if mode == "control" {
        assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
        assert!(missing.is_empty());
        assert!(patch.contains("+namespace acme { int spare"), "{patch}");
        assert!(!patch.contains("+namespace acme { int hook"), "{patch}");
        return;
    }
    assert_eq!(
        result.get("stop_reason").unwrap().as_str(),
        Some("incomplete_verification"),
        "{gate:?}"
    );
    assert_eq!(gate.get("checked"), Some(&Value::Bool(false)));
    assert!(patch.is_empty(), "{patch}");
    assert_eq!(result.get("overlay"), Some(&Value::Null));
    assert!(result.get("changed_files").unwrap().as_array().unwrap().is_empty());
    let wanted = if mode == "all" { &units[..] } else { &units[2..] };
    assert_eq!(missing.len(), wanted.len());
    for file in wanted {
        assert!(
            missing.iter().any(|row| row.get("main").unwrap().as_str().unwrap().ends_with(file)
                && row.get("observer").unwrap().as_str().unwrap().len() == 64)
        );
    }
    if ladder {
        let [round] = rounds else { panic!("a ladder has one plan round") };
        assert!(!result.get("judge_passes").unwrap().as_array().unwrap().is_empty());
        check_ladder(round.get("site_ladders").unwrap(), mode, gate);
    } else if mode == "retry" {
        assert_eq!(rounds.len(), 2);
        let first = rounds[0].get("publication").unwrap();
        assert_eq!(first.get("checked"), Some(&Value::Bool(true)));
        assert_eq!(first.get("pins_added").unwrap().as_u64(), Some(1));
    } else if !flags.is_empty() {
        check_judge(&result, rounds, gate);
    }
}

/// `spec/landed/migrate/WP-952.md` §3: no line accepts a reader without a verdict.
fn no_line_accepts(
    (id, evidence): &(String, String),
    root: &std::path::Path,
    run: &dyn Fn(Option<&std::path::Path>) -> std::process::Output,
) {
    let steps = root.join("steps");
    for (word, why) in [
        ("waive", "or a reader without a verdict; nothing is published"),
        ("accept-change", "is not available: accepting a change needs a judge"),
    ] {
        fs::write(&steps, format!("{word} {id} {} \"seen\"\n", &evidence[..8])).unwrap();
        let output = run(Some(&steps));
        let error = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(3), "{error}");
        assert!(error.contains(why), "{error}");
        assert!(!root.join("patch").exists(), "{error}");
    }
}

/// `spec/landed/migrate/WP-945.md`: a reader without a verdict is never dropped.
fn check_list(code: Option<i32>, root: &std::path::Path) -> (String, String) {
    assert_eq!((code, root.join("patch").exists()), (Some(1), false));
    let list = json::parse(&fs::read(root.join("rounds/conflicts.json")).unwrap()).unwrap();
    let text = |of: &Value, key: &str| of.get(key).unwrap().as_str().unwrap().to_owned();
    let count = |key| list.get("readers").unwrap().get(key).unwrap().as_u64().unwrap();
    assert_eq!(["total", "accepted", "no_verdict"].map(count), [3, 2, 1], "{list:?}");
    let [item] = list.get("items").unwrap().as_array().unwrap() else { panic!("{list:?}") };
    let said = ["class", "kind", "label"].map(|key| text(item, key));
    assert_eq!(said, ["unattributed", "no_verdict", "gap"]);
    assert_eq!(item.get("place"), Some(&Value::Null));
    assert!(text(item.get("readers").unwrap(), "witness").ends_with("/c.cpp"), "{list:?}");
    (text(item, "id"), text(item, "evidence"))
}

fn check_judge(result: &Value, rounds: &[Value], gate: &Value) {
    // The partial comparison must not drive a fallback or another pass.
    assert_eq!(rounds.len(), 1);
    assert_eq!(result.get("m4.rq.judge.passes").unwrap().as_u64(), Some(1));
    assert_eq!(result.get("judge_passes").unwrap().as_array().unwrap().len(), 1);
    for counter in [
        "pins_added",
        "m4.rq.judge.unobserved",
        "m4.rq.judge.pair_fallback",
        "m4.rq.judge.pair_pins",
    ] {
        assert_eq!(result.get(counter).unwrap().as_u64(), Some(0), "{counter}");
    }
    assert_eq!(rounds[0].get("pins_added").unwrap().as_u64(), Some(0));
    assert_eq!(rounds[0].get("fallback_added").unwrap().as_u64(), Some(0));
    assert_eq!(gate.get("pins_added").unwrap().as_u64(), Some(0));
}

fn check_ladder(ladder: &Value, mode: &str, gate: &Value) {
    let terminal = mode == "retry";
    let attempts = ladder.get("blame").unwrap().as_array().unwrap();
    let last = attempts.last().unwrap();
    assert_eq!(attempts.len(), 1 + usize::from(terminal));
    assert_eq!(last.get("verify_round"), gate.get("verify_round"));
    if terminal {
        assert_eq!(ladder.get("terminal_verify_round"), last.get("verify_round"));
        assert_eq!(attempts[0].get("pins").unwrap().as_array().unwrap().len(), 1);
        assert_eq!(attempts[0].get("units_refuted").unwrap().as_u64(), Some(1));
    } else {
        assert_eq!(ladder.get("terminal_verify_round"), Some(&Value::Null));
        let [bad] = gate.get("rejected").unwrap().as_array().unwrap() else { panic!() };
        assert!(bad.get("main").unwrap().as_str().unwrap().ends_with("m.cpp"));
    }
    let [missing_reader] = gate.get("missing").unwrap().as_array().unwrap() else { panic!() };
    let [id] = last.get("no_verdict").unwrap().as_array().unwrap() else { panic!() };
    assert_eq!(Some(id), missing_reader.get("observer"));
    // Even a real diagnostic from m.cpp cannot drive a repair in a
    // partial comparison. Do not retain votes from the preceding image.
    for key in ["refutations", "attempts", "pins"] {
        assert!(last.get(key).unwrap().as_array().unwrap().is_empty(), "{last:?}");
    }
    for site in ladder.get("sites").unwrap().as_array().unwrap() {
        assert_eq!(site.get("comparison").unwrap().as_str(), Some("reader"));
    }
}

// WP-477, closed-world assumption for skipped groups. A section 44 row
// needs matching section 52 evidence before the gate may carry it.
fn check_pending(mode: &str, result: &Value, patch: &str) {
    let stop = result.get("stop_reason").unwrap().as_str();
    let carried = result.get("carried_pending").unwrap().as_array().unwrap();
    let issues = result.get("refutations").unwrap().as_array().unwrap();
    if mode == "pending_control" {
        assert_eq!(stop, Some("refusal_free"));
        assert_eq!(carried.len(), 1);
        assert!(issues.is_empty());
        assert!(patch.contains("+namespace acme { int spare"), "{patch}");
        return;
    }
    assert_eq!(stop, Some("unattributed_ownership"), "{mode}");
    assert!(carried.is_empty());
    assert_eq!(result.get("carried_pending_count").unwrap().as_u64(), Some(0));
    let [issue] = issues else { panic!("{issues:?}") };
    assert_eq!(issue.get("cause").unwrap().as_str(), Some("ownership_pending"));
    let place = issue.get("place").unwrap();
    assert!(place.get("file").unwrap().as_str().unwrap().ends_with("/dep/d.h"));
    assert_eq!(place.get("line").unwrap().as_u64(), Some(1));
    assert_eq!(issue.get("entity"), Some(&Value::Null));
    assert_eq!(issue.get("pin"), Some(&Value::Null));
    let cause = if mode == "pending_no_sites" { OWNED_MACRO } else { TAINTED };
    assert_eq!(issue.get("causes").unwrap().as_array().unwrap(), [Value::Str(cause.into())]);
    assert_eq!(result.get("pins_added").unwrap().as_u64(), Some(0));
    assert_eq!(result.get("overlay"), Some(&Value::Null));
    assert!(patch.is_empty(), "{patch}");
}
