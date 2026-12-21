//! Re-exec this test as the real driver and workers. Selected verify jobs
//! exit before replying, omit a held spelling or return incomplete skipped-group evidence.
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
        if job.phase == Phase::Verify
            && witness
            && self.1.starts_with("spell_")
            && job.round == (1_u64 << 63) + u64::from(self.1 != "spell_mixed")
        {
            // An otherwise successful parse sees the file. Keep
            // the obligation in scope, but remove its only positive answer.
            let marks = shard.spellings.as_mut().unwrap();
            assert_eq!(marks.seen, 1);
            assert_eq!(marks.held.len(), 1);
            if self.1 != "spell_held" {
                marks.held.clear();
            }
            shard.validate().unwrap();
        }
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
    let ladder: &[&str] = &["--site-ladders", "--judge-rounds", "4"];
    let terminal: &[&str] = &["--site-ladders", "--judge-rounds", "1"];
    for (label, mode, flags) in [
        ("ladder_terminal_held", "spell_held", terminal),
        ("ladder_terminal_unseen", "spell_unseen", terminal),
        ("ladder_unseen_mixed_readers", "spell_mixed", ladder),
        ("merge_control", "control", &[][..]),
        ("all_workers", "all", &[]),
        ("only_merge_witness", "witness", &[]),
        ("only_retry", "retry", &[]),
        ("judge", "witness", &["--judge-rounds", "4"]),
        ("ladder_witness", "witness", ladder),
        ("ladder_missing_recheck", "retry", terminal),
        ("ladder_pending", "pending_control", ladder),
        ("ladder_no_sites", "pending_no_sites", ladder),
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

fn spelling_result(mode: &str, result: &Value, patch: &str, round: &Value, gate: &Value) {
    let issues = result.get("refutations").unwrap().as_array().unwrap();
    let passes = round.get("judge_passes").unwrap().as_array().unwrap();
    if mode == "spell_mixed" {
        let issue =
            issues.iter().find(|i| i.get("why").and_then(Value::as_str) == Some("unseen")).unwrap();
        assert_eq!(issue.get("verify_round"), passes[0].get("verify_round"));
        assert_eq!(issue.get("pin"), issue.get("key"));
        assert_ne!(passes[0].get("overlay"), result.get("overlay"));
        assert_eq!(passes[0].get("judge_unattributed").unwrap().as_u64(), Some(1));
        return;
    }
    let terminal = round.get("site_ladders").unwrap().get("terminal_verify_round");
    assert_eq!(terminal, gate.get("verify_round"));
    assert!(gate.get("rejected").unwrap().as_array().unwrap().is_empty());
    assert!(gate.get("missing").unwrap().as_array().unwrap().is_empty());
    assert_eq!(issues[0].get("cause").unwrap().as_str(), Some("ownership_merge"));
    if mode == "spell_held" {
        assert_eq!(issues.len(), 1);
        assert_eq!(result.get("stop_reason").unwrap().as_str(), Some("refusal_free"));
        assert!(patch.contains("+acme::fltSemantics *read()"), "{patch}");
    } else {
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[1].get("why").unwrap().as_str(), Some("unseen"));
        assert_eq!(issues[1].get("verify_round"), terminal);
        assert_eq!(result.get("stop_reason").unwrap().as_str(), Some("unresolved_spelling"));
        assert_eq!(result.get("overlay"), Some(&Value::Null));
        assert!(patch.is_empty());
    }
}

fn write_inputs(src: &std::path::Path, mode: &str, flags: &[&str]) {
    // The ladder compares the openings without a dependent call.
    let offer = if flags.is_empty() || flags.contains(&"--site-ladders") { "" } else { OFFER };
    fs::write(src.join("m.cpp"),format!("namespace legacy {{ int hook(int x){{return x;}} }}\nnamespace legacy {{ int spare(){{return 0;}} }}\n{offer}")).unwrap();
    let second = if mode == "spell_mixed" {
        // The other reader of this header still parses successfully.
        "#include \"spelling.h\"\nnamespace legacy { int f(){return 2;} }\n#define XX(x) (#x,x)\nint user2(){return XX(legacy::f());}\n"
    } else {
        "int user2(){return 2;}\n"
    };
    fs::write(src.join("b.cpp"), second).unwrap();
    let (reader, dependency) = if mode.starts_with("pending_") {
        ("#define Y_H 1\n#include \"dep/d.h\"\n", "#ifndef Y_H\n#include \"missing.h\"\n#endif\n")
    } else {
        ("#include \"dep/d.h\"\n", "namespace acme { int hook(int); }\n")
    };
    let extra = if mode.starts_with("spell_") {
        fs::write(
            src.join("spelling.h"),
            "namespace legacy { struct fltSemantics; }\nlegacy::fltSemantics *read();\n",
        )
        .unwrap();
        "#include \"spelling.h\"\n"
    } else {
        ""
    };
    fs::write(src.join("c.cpp"), format!("{reader}{extra}")).unwrap();
    fs::write(src.join("dep/d.h"), dependency).unwrap();
}

fn check(mode: &str, flags: &[&str]) {
    let root =
        scratch::Scratch::in_test_root_or_temp("wp477-loss").unwrap().canonicalized().unwrap();
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    write_inputs(&src, mode, flags);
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
    if mode.starts_with("pending_") {
        assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
        assert!(missing.is_empty());
        check_pending(mode, &result, &patch);
        return;
    }
    if mode.starts_with("spell_") {
        spelling_result(mode, &result, &patch, &rounds[0], gate);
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
    if mode == "retry" && !flags.is_empty() {
        let ladder = rounds[0].get("site_ladders").unwrap();
        assert_eq!(ladder.get("terminal_verify_round"), gate.get("verify_round"));
        let [prior] = result.get("refutations").unwrap().as_array().unwrap() else { panic!() };
        assert_eq!(prior.get("cause").unwrap().as_str(), Some("ownership_merge"));
        assert_eq!(prior.get("pin"), prior.get("made_key"));
    }
    if mode == "retry" && flags.is_empty() {
        assert_eq!(rounds.len(), 2);
        let first = rounds[0].get("publication").unwrap();
        assert_eq!(first.get("checked"), Some(&Value::Bool(true)));
        assert_eq!(first.get("pins_added").unwrap().as_u64(), Some(1));
    }
    if !flags.is_empty() {
        // The partial comparison must not drive a fallback or another pass.
        assert_eq!(rounds.len(), 1);
        assert_eq!(result.get("m4.rq.judge.passes").unwrap().as_u64(), Some(1));
        assert_eq!(result.get("judge_passes").unwrap().as_array().unwrap().len(), 1);
        assert_eq!(result.get("m4.rq.judge.unobserved").unwrap().as_u64(), Some(0));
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
