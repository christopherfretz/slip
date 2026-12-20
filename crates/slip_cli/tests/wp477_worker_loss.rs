//! Re-exec this test as the real coordinator and workers. Only the chosen
//! verify jobs exit before replying, on every attempt. No timing, signal or
//! worker-failure switch in the shipped command is needed.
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
        self.0.run(job)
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
        ("ladder_terminal", "retry", &["--site-ladders", "--judge-rounds", "1"]),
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
    fs::write(src.join("c.cpp"), "#include \"dep/d.h\"\n").unwrap();
    fs::write(src.join("dep/d.h"), "namespace acme { int hook(int); }\n").unwrap();
    let cc = oracle::oracle().as_command_word().display();
    let units = ["m.cpp", "b.cpp", "c.cpp"];
    let db = units.map(|file| {
        let dir = src.display();
        format!(r#"{{"directory":"{dir}","file":"{dir}/{file}","arguments":["{cc}","-std=c++20","-c","{dir}/{file}"]}}"#)
    });
    fs::write(src.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    let output = proc::program(env::current_exe().unwrap())
        .env("SLIP_HARNESS", "1")
        .env("WP477_LOSS", mode)
        .args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"])
        .args(flags)
        .arg("--db")
        .arg(src.join("compile_commands.json"))
        .arg("--owned")
        .arg(&src)
        .arg("--readonly")
        .arg(src.join("dep"))
        .arg("--store")
        .arg(root.join("store"))
        .arg("--summary")
        .arg(root.join("summary"))
        .arg("--relative-to")
        .arg(&src)
        .arg("--vfs")
        .arg(root.join("vfs"))
        .arg("--patch")
        .arg(root.join("patch"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let result = json::parse(&fs::read(root.join("summary")).unwrap()).unwrap();
    let patch = fs::read_to_string(root.join("patch")).unwrap();
    let rounds = result.get("rounds").unwrap().as_array().unwrap();
    let gate = rounds.last().unwrap().get("publication").unwrap();
    let missing = gate.get("missing").unwrap().as_array().unwrap();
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
        check_ladder(round.get("site_ladders").unwrap(), mode, gate);
    } else if mode == "retry" {
        assert_eq!(rounds.len(), 2);
        let first = rounds[0].get("publication").unwrap();
        assert_eq!(first.get("checked"), Some(&Value::Bool(true)));
        assert_eq!(first.get("pins_added").unwrap().as_u64(), Some(1));
    }
    if !flags.is_empty() {
        assert!(!result.get("judge_passes").unwrap().as_array().unwrap().is_empty());
    }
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
