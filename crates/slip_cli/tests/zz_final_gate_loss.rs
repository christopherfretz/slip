//! Probe: a verify reader is lost in one comparison of a multi-pass
//! `--site-ladders` run. The run must publish the image of the undisturbed
//! run, or stop with `incomplete_verification` and publish nothing
//! (`spec/landed/migrate/WP-471.md`, "Run-wide refutations").
//! Re-execs itself as the driver and the workers, as `wp477_worker_loss` does.
#![forbid(unsafe_code)]

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;

use slip_model::json::{self, Value};
use std::process::ExitCode;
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

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if env::var_os("ZZ_DRIVER").is_some() {
        // The n-th verify run of the process names its scratch directory so.
        let lost = env::var("ZZ_LOSE").unwrap_or_default();
        let here = format!("verify-diagnostics-{lost}");
        if !lost.is_empty() && args.iter().any(|a| a.to_string_lossy().ends_with(&here)) {
            if env::var_os("ZZ_SLOW").is_some() {
                std::thread::sleep(std::time::Duration::from_secs(600));
            }
            return ExitCode::FAILURE;
        }
        let code = slip_cli::run(&args, &mut std::io::stdout().lock(), &mut std::io::stderr());
        return slip_exec::signals::finish(code);
    }
    let clean = run(None, false);
    let count = clean.last_round - (1 << 63);
    println!("clean: {clean:?}, final gate is verify run {count}");
    let mut bad = 0;
    for slow in [false, true] {
        for n in if slow { count..=count } else { 0..=count } {
            let got = run(Some(n), slow);
            let named = got.stop == "incomplete_verification" && got.patch.is_empty();
            let ok = named || got.patch == clean.patch;
            bad += usize::from(!ok);
            println!(
                "{} slow={slow} lost={n}/{count} stop={} movers={} missing={} same_patch={} stderr={:?}",
                if ok { "ok  " } else { "BAD " },
                got.stop, got.movers, got.missing, got.patch == clean.patch, got.stderr
            );
        }
    }
    assert_eq!(bad, 0, "a lost reader changed the published patch without a named stop");
    ExitCode::SUCCESS
}

#[derive(Debug)]
struct Got {
    stop: String,
    movers: u64,
    missing: usize,
    last_round: u64,
    patch: String,
    stderr: String,
}

fn run(lose: Option<u64>, slow: bool) -> Got {
    let root = scratch::Scratch::in_test_root_or_temp("zz-gate-loss").unwrap().canonicalized().unwrap();
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let body = |acme: &str, main: &str| {
        format!("{HEAD}namespace sub {{ namespace acme {{ {acme} }}\n#include \"shared.h\"\n}}\n{main}\n")
    };
    for (name, text) in [
        ("defs.h", DEFS.to_owned()),
        ("shared.h", SHARED.to_owned()),
        ("m.cpp", body("struct Z; int k(Z); int k(Z, Z);", "int other(); int main(){ return sub::use() * 10 + 1 + other(); }")),
        ("b.cpp", body("int h(); int k(int);", "int other(){ return 1 + sub::use(); }")),
        ("policy", String::new()),
    ] {
        fs::write(src.join(name), text).unwrap();
    }
    let cc = oracle::oracle().as_command_word().display();
    let dir = src.display();
    let db = ["m.cpp", "b.cpp"].map(|f| {
        format!(r#"{{"directory":"{dir}","file":"{dir}/{f}","arguments":["{cc}","-std=c++23","-I{dir}","-c","{dir}/{f}"]}}"#)
    });
    fs::write(src.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    let mut cmd = proc::program(env::current_exe().unwrap());
    cmd.env("SLIP_HARNESS", "1").env("ZZ_DRIVER", "1");
    if let Some(n) = lose {
        cmd.env("ZZ_LOSE", n.to_string());
    }
    cmd.args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    cmd.args(["--site-ladders", "--judge-rounds", "10", "--passes", "3"]);
    if slow {
        cmd.env("ZZ_SLOW", "1").args(["--observer-timeout", "20"]);
    }
    for (flag, name) in [("--policy", "src/policy"), ("--db", "src/compile_commands.json"), ("--owned", "src"),
        ("--store", "store"), ("--summary", "summary"), ("--relative-to", "src"), ("--vfs", "vfs"), ("--patch", "patch")] {
        cmd.arg(flag).arg(root.join(name));
    }
    let output = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{stderr}");
    let s = json::parse(&fs::read(root.join("summary")).unwrap()).unwrap();
    let gate = s.get("rounds").unwrap().as_array().unwrap().last().unwrap().get("publication").unwrap();
    Got {
        stop: s.get("stop_reason").unwrap().as_str().unwrap().to_owned(),
        movers: s.get("stayer_census").and_then(|c| c.get("movers")).and_then(Value::as_u64).unwrap_or(0),
        missing: gate.get("missing").unwrap().as_array().unwrap().len(),
        last_round: gate.get("verify_round").unwrap().as_u64().unwrap(),
        patch: fs::read_to_string(root.join("patch")).unwrap(),
        stderr,
    }
}
