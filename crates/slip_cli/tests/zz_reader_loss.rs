//! Probe: lose ONE worker job of a `migrate run` (every attempt of it), by a
//! crash or by a hang past `--observer-timeout`, and compare the result with
//! the clean run. Re-execs itself as the driver, as a proxy that counts the
//! jobs, and as the real worker.
//!
//! A lost verify reader must end the run with `incomplete_verification`, an
//! empty patch and the reader named in `publication.missing`.
//!
//! ZZ_CASE=<fixture,..> ZZ_KIND=crash,hang,late,refused,unwritable,nothread ZZ_FROM ZZ_TO select what is run;
//! ZZ_PHASE=all loses the map jobs too (default for the cases probes-*, which
//! lose the preprocessing and placement probes of --placement-assumptions); ZZ_ONCE=1 loses the first attempt only;
//! `nothread` caps the real worker's address space, so it answers `cannot start the job thread`.
//! ZZ_EVERY=1 ZZ_ONCE=1 ZZ_PHASE=all ZZ_TO=1 loses the first attempt of every verify job.
#![forbid(unsafe_code)]

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;

use slip_cli::args::{self, Invocation};
use slip_exec::worker::{FRAME_MAX, ToCoordinator, ToWorker, read_frame, write_frame};
use slip_model::json::{self, Value};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use std::{env, fs};

/// The number of this job in the order of first dispatch, 1-based. A retry
/// has the number of its first attempt.
fn number(log: &Path, key: &str) -> usize {
    let text = fs::read_to_string(log).unwrap_or_default();
    if let Some(at) = text.lines().position(|l| l == key) {
        return at + 1;
    }
    writeln!(fs::OpenOptions::new().create(true).append(true).open(log).unwrap(), "{key}").unwrap();
    text.lines().count() + 1
}

fn proxy(args: &[std::ffi::OsString], log: &Path) -> ExitCode {
    let lose: usize = env::var("ZZ_LOSE").unwrap().parse().unwrap();
    let mut child = proc::program(env::current_exe().unwrap())
        .args(args)
        .env("ZZ_REAL", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut from = child.stdout.take().unwrap();
    let mut to = child.stdin.take().unwrap();
    let ready = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let held = std::sync::Arc::new(std::sync::Mutex::new(None::<Vec<u8>>));
    let pump = std::thread::spawn({
        let (held, ready) = (held.clone(), ready.clone());
        move || {
            while let Ok(Some(f)) = read_frame(&mut from, FRAME_MAX) {
                let sent = match &mut *held.lock().unwrap() {
                    Some(late) => write_frame(late, &f),
                    None => write_frame(&mut std::io::stdout().lock(), &f),
                };
                if sent.is_err() {
                    break;
                }
                ready.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
    });
    let mut input = std::io::stdin().lock();
    while let Ok(Some(f)) = read_frame(&mut input, FRAME_MAX) {
        if let Ok(ToWorker::Job(job)) = ToWorker::decode(&f) {
            let main = String::from_utf8_lossy(&job.observer.main.path).into_owned();
            let main = main.rsplit('/').next().unwrap().to_owned();
            let round = if job.round >> 63 == 1 {
                format!("V{}", job.round - (1 << 63))
            } else {
                format!("{:#x}", job.round)
            };
            let kind = if job.transform.is_some() { "+plan" } else { "" };
            let base = if job.base_image.is_some() { "+base" } else { "" };
            let key = format!("{:?}{kind}{base} {round} {main}", job.phase);
            // `ZZ_ONCE`: only the first attempt is lost.
            let once = log.with_extension("once");
            let spent = env::var_os("ZZ_ONCE").is_some() && once.exists();
            let every = log.with_extension(format!("first-{}", number(log, &key)));
            let every = env::var_os("ZZ_EVERY").is_some()
                && key.starts_with("Verify")
                && lose == 1
                && !every.exists()
                && fs::write(&every, "").is_ok();
            if every || number(log, &key) == lose && !spent {
                fs::write(&once, "").unwrap();
                if env::var("ZZ_KIND").as_deref() == Ok("hang") {
                    std::thread::sleep(std::time::Duration::from_secs(600));
                }
                if env::var("ZZ_KIND").as_deref() == Ok("late") {
                    // The worker answers and exits 0, but its answer reaches
                    // the coordinator ZZ_LATE seconds after that.
                    *held.lock().unwrap() = Some(Vec::new());
                    write_frame(&mut to, &f).unwrap();
                    drop(to);
                    pump.join().unwrap();
                    assert!(child.wait().unwrap().success());
                    let late = log.with_extension(format!("late-{}", std::process::id()));
                    fs::write(&late, held.lock().unwrap().take().unwrap()).unwrap();
                    let wait = env::var("ZZ_LATE").unwrap_or("1.5".into());
                    std::process::Command::new("sh")
                        .args(["-c", "sleep \"$0\"; exec cat \"$1\""])
                        .arg(wait)
                        .arg(&late)
                        .stdin(Stdio::null())
                        .spawn()
                        .unwrap();
                    std::process::exit(0);
                }
                if env::var("ZZ_KIND").as_deref() == Ok("refused") {
                    // The worker answers that it failed, as it does for an I/O error.
                    while !ready.load(std::sync::atomic::Ordering::SeqCst) {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = pump.join();
                    let said = ToCoordinator::Failed {
                        observer: job.observer.id,
                        message: "No space left on device (os error 28)".into(),
                    };
                    write_frame(&mut std::io::stdout().lock(), &said.encode()).unwrap();
                    std::process::exit(0);
                }
                if env::var("ZZ_KIND").as_deref() == Ok("nothread") {
                    // The host has no memory left for the job's thread: cap the
                    // real worker's address space at what it has now.
                    while !ready.load(std::sync::atomic::Ordering::SeqCst) {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    let status = fs::read_to_string(format!("/proc/{}/status", child.id())).unwrap();
                    let kb: u64 = status
                        .lines()
                        .find_map(|l| l.strip_prefix("VmSize:"))
                        .and_then(|l| l.split_whitespace().next()?.parse().ok())
                        .unwrap();
                    let cap = format!("--as={}", kb * 1024 + (4 << 20));
                    let ok = std::process::Command::new("prlimit")
                        .args(["--pid", &child.id().to_string(), &cap])
                        .status()
                        .unwrap();
                    assert!(ok.success());
                    write_frame(&mut to, &f).unwrap();
                    continue;
                }
                if env::var("ZZ_KIND").as_deref() == Ok("unwritable") {
                    // The worker finds a directory where its evidence file goes.
                    if let Some(at) = args.iter().position(|a| a == "--migrate-sites-dir") {
                        let dir = Path::new(&args[at + 1]);
                        for f in [format!("{}.placement", job.observer.id), job.observer.id.to_string()] {
                            let _ = fs::create_dir_all(dir.join(f).join("in-the-way"));
                        }
                    }
                    write_frame(&mut to, &f).unwrap();
                    continue;
                }
                let _ = child.kill();
                let _ = child.wait();
                std::process::exit(1);
            }
        }
        if write_frame(&mut to, &f).is_err() {
            break;
        }
    }
    drop(to);
    let _ = pump.join();
    if child.wait().unwrap().success() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

const F: &str = "namespace legacy { struct Arg { int v; }; \
template<class T> int f(T*, Arg* a = nullptr){ return a ? a->v : 5; } }\n";
const LOC: &str = "namespace legacy { namespace { \
template<class T> int loc(T*, Arg* a = nullptr){ return a ? a->v : 5; } } }\n";
const TWICE: &str = "#define FUN ::legacy::f
static int use(){ auto a = FUN(legacy::h()); return FUN(legacy::k(a)); }\n";

fn reader(shadow: &str, end: &str) -> String {
    format!(
        "#include \"defs.h\"
namespace legacy {{ inline int* h(){{ return nullptr; }} }}
namespace legacy {{ template<class T> int* k(T){{ return nullptr; }} }}
namespace sub {{ namespace acme {{ {shadow} }}
#include \"shared.h\"
}}
{end}"
    )
}

fn chain(names: &[(&str, &str)]) -> String {
    let early = [("FUN", "f"), ("FAN", "e")].map(|(name, of)| {
        format!(
            "#define {name} ::legacy::{of}
static int* use_{of}(){{ auto a = {name}(legacy::h()); return {name}(legacy::k(a)); }}\n"
        )
    });
    let late = names.iter().map(|(name, of)| {
        format!(
            "#define {name} ::legacy::{of}
static int one_{of}(){{ auto a = {name}(legacy::h()); return {name}(legacy::k(a)); }}
static int two_{of}(){{ int x = 0; auto b = {name}(legacy::f(&x)); \
             return {name}(legacy::e(b ? nullptr : &x)); }}\n"
        )
    });
    early.into_iter().chain(late).collect()
}

struct Case {
    files: Vec<(&'static str, String)>,
    std: &'static str,
    args: Vec<&'static str>,
}

fn case(name: &str) -> Case {
    let first = "struct Z; int k(Z); int k(Z, Z);";
    let second = "int h(); int k(int);";
    let local = || {
        vec![
            (
                "m.cpp",
                reader(first, "int other(); int main(){ return sub::use() * 10 + 1 + other(); }\n"),
            ),
            ("b.cpp", reader(second, "int other(){ return 1 + sub::use(); }\n")),
            ("defs.h", format!("{F}{LOC}")),
            (
                "shared.h",
                format!("{TWICE}static int more(){{ int x = 0; return legacy::loc(&x); }}\n"),
            ),
            ("policy", String::new()),
        ]
    };
    match name {
        "local" => Case { files: local(), std: "c++23", args: vec!["--site-ladders", "--judge-rounds", "10", "--passes", "3"] },
        "single" => Case { files: local(), std: "c++23", args: vec!["--site-ladders", "--judge-rounds", "10"] },
        "engine" => Case { files: local(), std: "c++23", args: vec!["--judged-control", "--judge-rounds", "10"] },
        "ordinary" => Case { files: local(), std: "c++23", args: vec!["--judge-rounds", "10"] },
        "keyed" => Case {
            files: vec![
                ("m.cpp", "#include \"defs.h\"
namespace legacy { inline int* h(){return nullptr;} }
namespace legacy { inline int* k(int){return nullptr;} }
namespace sub { namespace acme { struct Z; int k(Z); int k(Z, Z); }
#include \"shared.h\"
}
namespace legacy { struct Arg {}; }
int foo() { legacy::Arg a; return f(&a); }
int main() { return 0; }
".into()),
                ("b.cpp", "#include \"defs.h\"
namespace legacy { inline int* h(){return nullptr;} }
namespace legacy { inline int* k(int){return nullptr;} }
namespace sub { namespace acme { int h(); int k(int); }
#include \"shared.h\"
}
".into()),
                ("defs.h", "namespace legacy { struct Key { int v; }; template<class T> int f(T*, Key* k = nullptr){return k ? k->v : 2;} }\n".into()),
                ("shared.h", TWICE.into()),
                ("policy", "stay legacy::Arg\n".into()),
            ],
            std: "c++17",
            args: vec!["--site-ladders", "--judge-rounds", "8", "--passes", "2", "--no-old-spelling-aliases"],
        },
        // Two replays: the wp610 run that undoes the move of `g` alone.
        "beside" => Case {
            files: vec![
                ("m.cpp", reader(&format!("{first} int e(Z); int e(Z, Z);"), "namespace legacy { struct Own {}; }
int foo(){ legacy::Own a; return g(&a); }
int main(){ return foo() * 10 + sub::two_one(); }\n")),
                ("b.cpp", reader("int h(); int k(...); int f(...); int e(...);", "")),
                ("defs.h", "namespace legacy { struct Arg { int v; }; }
namespace legacy { template<class T> int* f(T*, Arg* a = nullptr){ return nullptr; } }
namespace legacy { template<class T> int* e(T*, Arg* a = nullptr){ return nullptr; } }
namespace legacy { template<class T> int g(T*, Arg* a = nullptr){ return 2; } }
namespace legacy { template<class T> int one(T*, Arg* a = nullptr){ return 3; } }
".into()),
                ("shared.h", chain(&[("GUN", "g"), ("ONE", "one")])),
                ("policy", "stay legacy::Own\n".into()),
            ],
            std: "c++23",
            args: vec!["--site-ladders", "--judge-rounds", "10", "--passes", "4", "--no-old-spelling-aliases"],
        },
        // Two units that share nothing. Each has one mover.
        "apart-engine" | "apart-ladders" | "apart-passes" | "apart-ordinary" | "apart-gate" => Case {
            files: vec![
                ("a.cpp", "namespace legacy { int one() { return 1; } }\nint main() { return legacy::one(); }\n".into()),
                ("z.cpp", "namespace legacy { int two() { return 2; } }\nint other() { return legacy::two(); }\n".into()),
                ("policy", String::new()),
            ],
            std: "c++20",
            args: match name {
                "apart-engine" => vec!["--judged-control", "--judge-rounds", "10"],
                "apart-ladders" => vec!["--site-ladders", "--judge-rounds", "10"],
                "apart-ordinary" => vec!["--judge-rounds", "10"],
                // No judge: the publication gate alone verifies the image.
                "apart-gate" => vec![],
                _ => vec!["--site-ladders", "--judge-rounds", "10", "--passes", "3"],
            },
        },
        // One unit; and a header that both units read.
        "solo-ordinary" | "solo-gate" | "solo-ladders" | "solo-engine" => Case {
            files: vec![
                ("a.cpp", "namespace legacy { int one() { return 1; } }\nint main() { return legacy::one(); }\n".into()),
                ("policy", String::new()),
            ],
            std: "c++20",
            args: if name == "solo-gate" { vec![] } else { [&["--judge-rounds", "10"][..], mode(name)].concat() },
        },
        "shared-ordinary" | "shared-gate" | "shared-ladders" | "shared-engine" => Case {
            files: vec![
                ("h.h", "namespace legacy { inline int one() { return 1; } }\n".into()),
                ("a.cpp", "#include \"h.h\"\nint main() { return legacy::one(); }\n".into()),
                ("z.cpp", "#include \"h.h\"\nint other() { return legacy::one(); }\n".into()),
                ("policy", String::new()),
            ],
            std: "c++20",
            args: if name == "shared-gate" { vec![] } else { [&["--judge-rounds", "10"][..], mode(name)].concat() },
        },
        // An owned file that only z.cpp reads.
        "closure" => Case {
            files: vec![
                ("a.cpp", "namespace legacy { int one() { return 1; } }\nint main() { return legacy::one(); }\n".into()),
                ("z.cpp", "namespace legacy {\n#include \"table.def\"\n}\nint other() { return legacy::two(); }\n".into()),
                ("table.def", "int two() { return 2; }\n".into()),
                ("policy", String::new()),
            ],
            std: "c++20",
            args: vec!["--site-ladders", "--judge-rounds", "10"],
        },
        // The placement assumptions: every command is probed before the plan,
        // and the excluded `.S` entry is preprocessed.
        "probes-ladders" | "probes-engine" | "probes-ordinary" | "probes-passes" | "probes-gate" | "probes-only" | "probes-only-engine" | "probes-unobserved" => Case {
            files: vec![
                ("placement.h", "#ifdef A6_SCOPE
#define WRAP namespace hidden {
WRAP
#undef WRAP
#define WRAP }
WRAP
#endif
namespace legacy {
inline int move() { return 1; }
namespace {
int stay() { return 2; }
int other() { return 3; }
}
}
".into()),
                ("first.cpp", "#include \"placement.h\"\nint first() { return legacy::move() + legacy::stay() + legacy::other(); }\n".into()),
                ("second.cpp", "#include \"placement.h\"\nint second() { return legacy::move() + legacy::stay() + legacy::other(); }\n".into()),
                ("own.cpp", "namespace legacy { int own() { return 4; } }\nint third() { return legacy::own(); }\n".into()),
                ("text.S", ".text\n".into()),
                ("policy", "stay legacy::(anonymous namespace)::stay()\n".into()),
            ].into_iter().chain((name == "probes-unobserved").then(|| ("unread.cpp", "namespace legacy { int unread() { return 5; } }\n".to_owned()))).collect(),
            std: "c++20",
            args: [if name == "probes-gate" { &["--closed-world", "--placement-assumptions"][..] } else { &["--closed-world", "--placement-assumptions", "--judge-rounds", "10"][..] }, match name {
                "probes-only" => &["--site-ladders", "--only", "first.cpp"][..],
                "probes-only-engine" => &["--judged-control", "--only", "first.cpp"][..],
                "probes-unobserved" => &["--site-ladders"][..],
                "probes-engine" => &["--judged-control"][..],
                "probes-ladders" => &["--site-ladders"],
                "probes-passes" => &["--site-ladders", "--passes", "3"],
                _ => &[],
            }].concat(),
        },
        // A closed A6 arm that changes a survey fact: the qualified survey runs.
        "facts-ladders" | "facts-engine" | "facts-passes" | "facts-ordinary" => Case {
            files: vec![
                ("placement.h", "#ifdef A6_SCOPE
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
".into()),
                ("first.cpp", "#include \"placement.h\"\nint first() { return legacy::move() + legacy::stay() + legacy::other(); }\n".into()),
                ("second.cpp", "#include \"placement.h\"\nint second() { return legacy::move() + legacy::stay() + legacy::other(); }\n".into()),
                ("policy", "stay legacy::(anonymous namespace)::stay()\nstay legacy::guarded()\nstay legacy::later_hold()\n".into()),
            ],
            std: "c++17",
            args: [&["--closed-world", "--placement-assumptions", "--judge-rounds", "10"][..], mode(name)].concat(),
        },
        // Rediscovery and recheck run too (the wp217 fallback fixture).
        "redisc-ladders" | "redisc-engine" | "redisc-passes" | "redisc-ordinary" => Case {
            files: vec![
                ("fallback.h", "#ifndef WP217_FALLBACK\n#define WP217_FALLBACK 10\n#endif\nstatic int fallback() {\n#ifndef LIVE\n  return 1;\n#else\n  return WP217_FALLBACK;\n#endif\n}\n".into()),
                ("edit.cpp", "#include \"fallback.h\"\nnamespace legacy {\nint move() { return 1; }\nint stay() { return 2; }\n}\nint main() { return legacy::move() + legacy::stay() - 3; }\n".into()),
                ("other.cpp", "#ifndef WP217_SEED\n#define WP217_SEED 11\n#endif\nint count = WP217_SEED;\n#ifdef WP217_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n#define WRAP }\nWRAP\n#endif\nnamespace legacy {\nint seed() { return 4; }\nint fixed() { return 5; }\n}\n#include \"fallback.h\"\nint other() { return legacy::seed() + legacy::fixed(); }\n".into()),
                ("non_neutral.cpp", "int unrelated() { return 0; }\n".into()),
                ("policy", "stay legacy::stay()\nstay legacy::fixed()\n".into()),
            ],
            std: "c++17",
            args: [&["--closed-world", "--placement-assumptions", "--judge-rounds", "10"][..], mode(name)].concat(),
        },
        _ => panic!("no case {name}"),
    }
}

fn mode(name: &str) -> &'static [&'static str] {
    match name.rsplit('-').next().unwrap() {
        "ladders" => &["--site-ladders"],
        "engine" => &["--judged-control"],
        "passes" => &["--site-ladders", "--passes", "3"],
        _ => &[],
    }
}

struct Got {
    rc: Option<i32>,
    stderr: String,
    stdout: String,
    summary: Option<Value>,
    patch: String,
    jobs: Vec<String>,
}

fn run(name: &str, kind: &str, lose: usize) -> Got {
    let Case { files, std, args } = case(name);
    let root = scratch::Scratch::in_test_root_or_temp(&format!("zz-{name}-{kind}-{lose}"))
        .unwrap()
        .canonicalized()
        .unwrap();
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let mut db = Vec::new();
    let cc = oracle::oracle().as_command_word().display();
    let dir = src.display();
    for (f, text) in &files {
        fs::write(src.join(f), text).unwrap();
        if f.ends_with(".cpp") && *f != "unread.cpp" {
            let def = if *f == "non_neutral.cpp" { "-DWP217_FALLBACK=namespace" } else { "-DZZ" };
            db.push(format!(r#"{{"directory":"{dir}","file":"{dir}/{f}","arguments":["{cc}","-std={std}","{def}","-I{dir}","-c","{dir}/{f}"]}}"#));
        }
    }
    for (f, _) in files.iter().filter(|(f, _)| f.ends_with(".S")) {
        db.push(format!(r#"{{"directory":"{dir}","file":"{dir}/{f}","arguments":["{cc}","-c","{dir}/{f}"]}}"#));
    }
    fs::write(src.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    let mut cmd = proc::program(env::current_exe().unwrap());
    cmd.env("SLIP_HARNESS", "1").env("ZZ_LOG", root.join("jobs")).env("ZZ_LOSE", lose.to_string());
    cmd.env("ZZ_KIND", kind);
    cmd.args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]).args(args);
    if kind == "hang" {
        let secs = env::var("ZZ_TIMEOUT").unwrap_or("15".into());
        cmd.args(["--observer-timeout", &secs]);
    }
    if name == "probes-unobserved" {
        cmd.arg("--unobserved").arg(src.join("unread.cpp"));
    }
    for (flag, name) in [
        ("--policy", "src/policy"),
        ("--db", "src/compile_commands.json"),
        ("--owned", if name.starts_with("probes-only") { "src/placement.h" } else { "src" }),
        ("--store", "store"),
        ("--summary", "summary"),
        ("--relative-to", "src"),
        ("--vfs", "vfs"),
        ("--patch", "patch"),
    ] {
        cmd.arg(flag).arg(root.join(name));
    }
    let mut out = cmd.output().unwrap();
    if env::var_os("ZZ_RERUN").is_some() && lose != 0 {
        // The same command again on the same store, with nothing lost.
        cmd.env("ZZ_LOSE", "0");
        for f in ["summary", "patch"] {
            let _ = fs::remove_file(root.join(f));
        }
        let _ = fs::remove_dir_all(root.join("vfs"));
        out = cmd.output().unwrap();
    }
    if let Ok(keep) = env::var("ZZ_KEEP") {
        let to = PathBuf::from(keep).join(format!("{name}-{kind}-{lose}"));
        fs::create_dir_all(&to).unwrap();
        for f in ["summary", "patch", "jobs"] {
            let _ = fs::copy(root.join(f), to.join(f));
        }
    }
    Got {
        rc: out.status.code(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        summary: fs::read(root.join("summary")).ok().map(|b| json::parse(&b).unwrap()),
        patch: fs::read_to_string(root.join("patch")).unwrap_or("<none>".into()),
        jobs: fs::read_to_string(root.join("jobs"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect(),
    }
}

fn row(got: &Got) -> String {
    let Some(s) = &got.summary else { return format!("rc={:?} NO SUMMARY {}", got.rc, got.stderr) };
    let arr =
        |v: Option<&Value>| v.and_then(Value::as_array).map(<[Value]>::to_vec).unwrap_or_default();
    let stop = s.get("stop_reason").unwrap().as_str().unwrap();
    let state = s.get("plan_state").and_then(Value::as_str).unwrap_or("?");
    let c = s.get("stayer_census").unwrap();
    let n = |k| c.get(k).and_then(Value::as_u64).unwrap_or(999);
    let last = arr(s.get("rounds")).last().cloned().unwrap();
    let missing: Vec<_> = arr(last.get("publication").and_then(|p| p.get("missing")))
        .iter()
        .map(|m| {
            m.get("main")
                .and_then(Value::as_str)
                .unwrap_or("?")
                .rsplit('/')
                .next()
                .unwrap()
                .to_owned()
        })
        .collect();
    let checked = last.get("publication").and_then(|p| p.get("checked")).and_then(Value::as_bool);
    let passes: Vec<_> = arr(s.get("passes"))
        .iter()
        .map(|p| {
            format!(
                "{}/{}",
                p.get("state").and_then(Value::as_str).unwrap_or("?"),
                p.get("stop_reason")
                    .or_else(|| p.get("stop"))
                    .and_then(Value::as_str)
                    .unwrap_or("-")
            )
        })
        .collect();
    let replays: Vec<_> = arr(s.get("replays"))
        .iter()
        .map(|p| p.get("action").and_then(Value::as_str).unwrap_or("?").to_owned())
        .collect();
    format!(
        "rc={:?} stop={stop} state={state} movers={} stayers={} unexplained={} checked={checked:?} missing={missing:?} passes={passes:?} replays={replays:?} patch={}B stderr={}B",
        got.rc,
        n("movers"),
        n("stayers"),
        n("unexplained"),
        got.patch.len(),
        got.stderr.len()
    )
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let Some(log) = env::var_os("ZZ_LOG") {
        let worker = matches!(args::parse(&args), Ok(Invocation::Worker(_)));
        if worker && env::var_os("ZZ_REAL").is_none() {
            return proxy(&args, Path::new(&log));
        }
        let code = slip_cli::run(&args, &mut std::io::stdout().lock(), &mut std::io::stderr());
        return slip_exec::signals::finish(code);
    }
    if args.iter().any(|a| a == "--list" || a == "--ignored") {
        return ExitCode::SUCCESS;
    }
    let var = |k: &str, d: &str| env::var(k).unwrap_or(d.to_owned());
    let mut bad = 0;
    for name in var("ZZ_CASE", "local,keyed,apart-passes,apart-ladders,apart-engine,probes-ladders,probes-engine").split(',') {
        let clean = run(name, "clean", 0);
        println!("{name} clean: {}\n{}", row(&clean), clean.stdout);
        for kind in var("ZZ_KIND", "crash").split(',') {
            let from: usize = var("ZZ_FROM", "1").parse().unwrap();
            let to: usize = var("ZZ_TO", "999").parse().unwrap();
            for n in from..=to.min(clean.jobs.len()) {
                let phase = if ["probes", "facts", "redisc"].iter().any(|p| name.starts_with(p)) { "all" } else { "Verify" };
                if var("ZZ_PHASE", phase) == "Verify" && !clean.jobs[n - 1].starts_with("Verify")
                {
                    continue;
                }
                let got = run(name, kind, n);
                let stop = got
                    .summary
                    .as_ref()
                    .and_then(|s| s.get("stop_reason"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                // A retried attempt must leave no trace in the result.
                let once = kind == "late" || env::var_os("ZZ_ONCE").is_some();
                let same = |g: &Got| row(g).split(" stderr=").next().unwrap().to_owned();
                let ok = got.patch == clean.patch && (!once || same(&got) == same(&clean))
                    || (got.patch.is_empty() && stop == "incomplete_verification");
                let verdict = if ok {
                    "ok"
                } else if (got.patch.is_empty() || got.patch == "<none>") && !once && got.rc != Some(0) {
                    "EMPTY-OTHER"
                } else {
                    bad += 1;
                    "DIFFERENT"
                };
                println!("{name} {kind} job {n} [{}] {verdict}: {}", clean.jobs[n - 1], row(&got));
                if !got.stderr.is_empty() {
                    println!("    stderr: {}", got.stderr.trim().replace('\n', " | "));
                }
            }
        }
    }
    if bad == 0 {
        ExitCode::SUCCESS
    } else {
        println!("{bad} different results");
        ExitCode::FAILURE
    }
}
