//! One verify worker answers, exits with status 0, and another process
//! holds its output, as a busy machine would. The answer arrives late or
//! after the coordinator gave it up. This executable re-execs itself as the
//! real CLI, coordinator and workers. The shipped binary has no hook.
#![forbid(unsafe_code)]
#![allow(dead_code)]

#[allow(dead_code, unused_imports, reason = "this target does not run the library's unit tests")]
#[path = "../src/lib.rs"]
mod app;
// The library modules address their siblings via crate:: paths.
use app::{
    args, case_scratch, census, commands, declare, enumerate, image, locate, migrate_run,
    migrate_survey, negatives, ownership_fold, run, skipped_includes, status, survey_key,
    transform, units, verify_cmd, verify_diagnostics, verify_job, verify_sites, version_line,
    worker,
};

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::ffi::OsString;
use std::io::Write as _;
use std::path::Path;
use std::process::{ExitCode, Stdio};
use std::{env, fs};

use slip_model::json::{self, Value};

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const ENGINE: [&str; 4] = ["--judged-control", "--judge-rounds", "40", "--closed-world"];
const LADDERS: [&str; 5] = ["--site-ladders", "--judge-rounds", "10", "--passes", "4"];
const ONE_PASS: [&str; 5] = ["--site-ladders", "--judge-rounds", "10", "--passes", "1"];
const ORDINARY: [&str; 2] = ["--judge-rounds", "10"];

/// Both readers refuse the first image, and each cures the shared macro.
const MACRO: [(&str, &str); 4] = [
    (
        "m.cpp",
        "#include \"defs.h\"
namespace legacy { inline int* h(){ return nullptr; } }
namespace legacy { template<class T> int* k(T){ return nullptr; } }
namespace sub { namespace acme { struct Z; int k(Z); int k(Z, Z); }
#include \"shared.h\"
}
int other(); int main(){ return sub::use() * 10 + 1 + other(); }\n",
    ),
    (
        "b.cpp",
        "#include \"defs.h\"
namespace legacy { inline int* h(){ return nullptr; } }
namespace legacy { template<class T> int* k(T){ return nullptr; } }
namespace sub { namespace acme { int h(); int k(int); }
#include \"shared.h\"
}
int other(){ return 1 + sub::use(); }\n",
    ),
    (
        "defs.h",
        "namespace legacy { struct Arg { int v; }; \
         template<class T> int f(T*, Arg* a = nullptr){ return a ? a->v : 5; } }\n",
    ),
    (
        "shared.h",
        "#define FUN(n) ::legacy::n
static int use(){ auto a = FUN(f)(legacy::h()); return FUN(f)(legacy::k(a)); }\n",
    ),
];

/// The first image names a type and a second `pick`. The judge has to see
/// where, or the plan keeps both names.
const JUDGE: [(&str, &str); 2] = [
    (
        "m.cpp",
        "namespace legacy::detail {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
namespace first {
struct acme {};
template<class T> int call(T t) { return legacy::detail::pick(t); }
}
namespace second {
namespace acme::detail { inline int pick(int t) { return t + 1; } }
template<class T> int call(T t) { return legacy::detail::pick(t); }
}
int main() { return first::call(21) + second::call(21) - 42; }\n",
    ),
    (
        "other.cpp",
        "namespace legacy::support {
inline int g() { return 1; }
}
template<class T> constexpr bool empty_v() { return __is_empty(T); }
template<class T> struct is_empty { static constexpr bool value = empty_v<T>(); };
template<class H, bool = is_empty<H>::value> struct Head { H head; };
struct X { int n; };
int use() { Head<X> h{{1}}; return h.head.n + legacy::support::g(); }\n",
    ),
];

/// The program of `wp250_unparsable_reader_is_frozen_and_the_rest_publishes`.
/// The gate is the first to see that `main.cpp` does not parse in the image:
/// no edit can reach the name in the read-only `use.h`.
const GATE: [(&str, &str); 6] = [
    (
        "dep/ro.h",
        "#pragma once
namespace legacy {
template <class T> struct Expected { T value; };
namespace remarks { struct P { int v; }; Expected<P> make(); }
}\n",
    ),
    ("dep/use.h", "#pragma once\ninline int use_it() { return remarks::moved_remark(); }\n"),
    (
        "api.h",
        "#pragma once
namespace legacy { namespace remarks { inline int moved_remark() { return 4; } } }\n",
    ),
    (
        "tools.h",
        "#pragma once\nnamespace legacy { namespace tools { inline int tool() { return 2; } } }\n",
    ),
    (
        "main.cpp",
        "#include \"dep/ro.h\"
#include \"api.h\"
using namespace legacy;
using namespace legacy::remarks;
#include \"dep/use.h\"
Expected<P> remarks::make() { return Expected<P>{P{3}}; }
int main() { return (::legacy::remarks::make().value.v == 3 && use_it() == 4) ? 0 : 1; }\n",
    ),
    (
        "other.cpp",
        "#include \"api.h\"
#include \"tools.h\"
int z() { return legacy::tools::tool() + legacy::remarks::moved_remark(); }\n",
    ),
];

const CASES: [(&str, fn()); 1] = [("zz_wp751_an_unusable_placement_file_gives_no_figures", || {
    cut(&ENGINE, 5);
    cut(&ONE_PASS, 11);
    // The gate of the first pass, and that of the whole run.
    cut(&LADDERS, 11);
    cut(&LADDERS, 15);
})];

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let Some(root) = env::var_os("WP751_ROOT") {
        if env::var_os("WP751_NTH").is_some()
            && args.iter().any(|a| a == "--verify-diagnostics-dir")
            && chosen(Path::new(&root))
        {
            return hold(Path::new(&root), &args);
        }
        let code = run(&args, &mut std::io::stdout().lock(), &mut std::io::stderr());
        return slip_exec::signals::finish(code);
    }
    let list = args.iter().any(|a| a == "--list");
    let mut count = 0;
    for (name, case) in CASES {
        if args.iter().any(|a| {
            a == "--ignored"
                || (!a.as_encoded_bytes().starts_with(b"-") && !name.contains(a.to_str().unwrap()))
        }) {
            continue;
        }
        if list {
            println!("{name}: test");
        } else {
            println!("running {name}");
            case();
            println!("test {name} ... ok");
        }
        count += 1;
    }
    if list {
        println!("\n{count} tests, 0 benchmarks");
    } else {
        println!(
            "\ntest result: ok. {count} passed; 0 failed; 0 ignored; 0 measured; {} filtered out",
            CASES.len() - count
        );
    }
    ExitCode::SUCCESS
}

/// Counts the verify workers of the run. They start one after the other.
fn chosen(root: &Path) -> bool {
    let path = root.join("workers");
    let mut file = fs::OpenOptions::new().append(true).create(true).open(&path).unwrap();
    file.write_all(b"x").unwrap();
    fs::metadata(path).unwrap().len().to_string() == env::var("WP751_NTH").unwrap()
}

/// The real worker writes its answer to a file. Another process passes it
/// on, and this one ends. Or the worker answers in time and cannot write its
/// evidence, as on a full disk: the directory is not there.
#[allow(clippy::zombie_processes, reason = "it outlives this process, that is the case")]
fn hold(root: &Path, args: &[OsString]) -> ExitCode {
    if env::var("WP751_SECONDS").unwrap() == CUT {
        let at = args.iter().position(|a| a == "--verify-diagnostics-dir").unwrap();
        let dir = args[at + 1].clone();
        let code = run(args, &mut std::io::stdout().lock(), &mut std::io::stderr());
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "placement") {
                let mut bytes = fs::read(&path).unwrap();
                bytes.pop();
                fs::write(&path, bytes).unwrap();
                fs::write(root.join("cut"), b"").unwrap();
            }
        }
        return slip_exec::signals::finish(code);
    }
    if env::var("WP751_SECONDS").unwrap() == GONE {
        let at = args.iter().position(|a| a == "--verify-diagnostics-dir").unwrap();
        fs::remove_dir_all(&args[at + 1]).unwrap();
        let code = run(args, &mut std::io::stdout().lock(), &mut std::io::stderr());
        return slip_exec::signals::finish(code);
    }
    let answer = root.join("answer");
    let worker = proc::program(env::current_exe().unwrap())
        .args(args)
        .env_remove("WP751_NTH")
        .stdout(fs::File::create(&answer).unwrap())
        .status()
        .unwrap();
    assert!(worker.success());
    proc::tool("sh")
        .args(["-c", &format!("sleep {}; cat \"$0\"", env::var("WP751_SECONDS").unwrap())])
        .arg(&answer)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    ExitCode::SUCCESS
}

/// The worker answers and its placement file misses its last byte.
const CUT: &str = "cut";

/// A gate whose placement rows cannot be read gives no figures.
fn cut(options: &[&str], nth: usize) {
    for standard in STANDARDS {
        let bad = migrate(options, &MACRO, standard, (nth, CUT), None);
        assert!(bad.root.join("cut").exists(), "no file was cut");
        assert_eq!(bad.summary.get("stayer_census"), Some(&Value::Null), "{}", bad.out);
        assert_eq!(bad.code, Some(70), "{}", bad.out);
    }
}

/// In place of a delay.
const GONE: &str = "gone";

struct Run {
    code: Option<i32>,
    summary: Value,
    patch: String,
    out: String,
    err: String,
    /// How often each verify worker of the run was started.
    starts: usize,
    root: case_scratch::Scratch,
}

/// One run whose `nth` verify worker answers `seconds` late. `bound` is how
/// many milliseconds the coordinator waits for it, if not the usual time.
fn migrate(
    options: &[&str],
    files: &[(&str, &str)],
    standard: &str,
    (nth, seconds): (usize, &str),
    bound: Option<&str>,
) -> Run {
    let root =
        case_scratch::Scratch::in_test_root_or_temp("wp751").unwrap().canonicalized().unwrap();
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let cc = oracle::oracle().as_command_word().display();
    let dir = src.display();
    let units = files.iter().filter(|(name, _)| is_unit(name));
    let db: Vec<_> = units.map(|(file, _)| format!(
        r#"{{"directory":"{dir}","file":"{dir}/{file}","arguments":["{cc}","-std={standard}","-c","{dir}/{file}"]}}"#
    )).collect();
    fs::write(root.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    let output = proc::program(env::current_exe().unwrap())
        .env("SLIP_HARNESS", "1")
        .env("WP751_ROOT", &*root)
        .env("WP751_NTH", nth.to_string())
        .env("WP751_SECONDS", seconds)
        .envs(bound.map(|ms| ("WP751_ANSWER_MS", ms)))
        .args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"])
        .args(options)
        .arg("--db")
        .arg(root.join("compile_commands.json"))
        .arg("--owned")
        .arg(&src)
        .arg("--readonly")
        .arg(src.join("dep"))
        .arg("--relative-to")
        .arg(&src)
        .arg("--store")
        .arg(root.join("store"))
        .arg("--summary")
        .arg(root.join("summary.json"))
        .arg("--rounds-dir")
        .arg(root.join("rounds"))
        .arg("--patch")
        .arg(root.join("final.patch"))
        .output()
        .unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    let (out, err) = (text(output.stdout), text(output.stderr));
    let summary = fs::read(root.join("summary.json")).unwrap_or_else(|e| panic!("{e}: {err}"));
    Run {
        code: output.status.code(),
        summary: json::parse(&summary).unwrap(),
        patch: fs::read_to_string(root.join("final.patch")).unwrap(),
        out,
        err,
        starts: fs::metadata(root.join("workers")).unwrap().len().try_into().unwrap(),
        root,
    }
}

fn is_unit(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|e| e == "cpp")
}

fn rows<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).unwrap().as_array().unwrap()
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).unwrap().as_str().unwrap()
}

/// An answer 1.5 s after the worker's end is still the answer.
fn late() {
    for (options, nth) in [(&ENGINE[..], 1), (&LADDERS, 15)] {
        let good = migrate(options, &MACRO, "c++20", (0, "0"), None);
        let slow = migrate(options, &MACRO, "c++20", (nth, "1.5"), None);
        assert!(slow.root.join("answer").exists(), "no answer was late");
        assert_eq!((good.code, slow.code), (Some(0), Some(0)), "{}", slow.err);
        assert_eq!(good.starts, slow.starts, "a reader was started twice");
        assert_eq!(good.patch, slow.patch);
        assert_eq!(good.summary.get("stop_reason"), slow.summary.get("stop_reason"));
        assert_eq!(good.summary.get("stayer_census"), slow.summary.get("stayer_census"));
        assert!(good.summary.get("stayer_census").unwrap().get("movers").is_some());
        assert!(slow.summary.get("evidence_lost").is_none());
        assert_eq!(good.out, slow.out);
    }
}

/// The coordinator gives up each reader of `positions` once, and starts it
/// again. The run says that its figures are not known. The flag tells that
/// the image had its answer already, so the patch is that of a good run.
fn lost(options: &[&str], files: &[(&str, &str)], positions: &[(usize, bool)]) {
    for standard in STANDARDS {
        let good = migrate(options, files, standard, (0, "0"), None);
        assert_eq!(good.code, Some(0), "{}", good.err);
        assert!(good.summary.get("evidence_lost").is_none());
        assert!(good.patch.contains("acme"), "{}", good.patch);
        for &(nth, same) in positions {
            let bad = migrate(options, files, standard, (nth, "8"), Some("1000"));
            let what = format!("{options:?} {standard} worker {nth}: {}{}", bad.out, bad.err);
            assert!(bad.root.join("answer").exists(), "{what}");
            assert_eq!(bad.code, Some(70), "{what}");
            incomplete(&bad, &what);
            if same {
                assert_eq!(bad.patch, good.patch, "{what}");
            }
        }
    }
}

/// The reader's first and only start answered.
fn unwritten() {
    for (options, files, nth, same) in [
        (&ENGINE[..], &MACRO[..], 1, false),
        (&ENGINE, &MACRO, 5, true),
        (&ORDINARY, &JUDGE, 1, false),
    ] {
        let good = migrate(options, files, "c++20", (0, "0"), None);
        let bad = migrate(options, files, "c++20", (nth, GONE), None);
        let what = format!("{options:?} worker {nth}: {}{}", bad.out, bad.err);
        assert_eq!((good.code, bad.code), (Some(0), Some(70)), "{what}");
        incomplete(&bad, &what);
        if same {
            assert_eq!(bad.patch, good.patch, "{what}");
        }
    }
}

fn incomplete(bad: &Run, what: &str) {
    const STOP: &str = "evidence_incomplete";
    let null = |v: &Value, k: &str| assert_eq!(v.get(k), Some(&Value::Null), "{k}: {what}");
    let summary = &bad.summary;
    assert_eq!(text(summary, "stop_reason"), STOP, "{what}");
    for figure in ["policy", "sides", "stayer_census", "adl_reach_lost"] {
        null(summary, figure);
    }
    // The records in the rounds directory say what the summary says.
    let rounds = rows(summary, "rounds");
    assert_eq!(text(rounds.last().unwrap(), "stop_reason"), STOP, "{what}");
    for round in rounds {
        null(round, "movers");
        null(round, "stayers");
        let name = format!("rounds/round-{}.json", round.get("round").unwrap().as_u64().unwrap());
        assert_eq!(&json::parse(&fs::read(bad.root.join(name)).unwrap()).unwrap(), round);
    }
    if let Some(passes) = summary.get("passes") {
        passes.as_array().unwrap().iter().for_each(|pass| null(pass, "movers_gained"));
    }
    // The patch is there, and the summary has the files it changes.
    assert_eq!(bad.patch.is_empty(), rows(summary, "changed_files").is_empty(), "{what}");
    let lost = rows(summary, "evidence_lost");
    assert!(!lost.is_empty(), "{what}");
    for reader in lost {
        let line = format!(
            "slip: migrate run: internal error: {STOP}: the evidence of reader {} ({}) in verify \
             round {} was lost; the figures of this run are not known",
            text(reader, "observer"),
            text(reader, "main"),
            reader.get("verify_round").unwrap().as_u64().unwrap()
        );
        assert!(is_unit(text(reader, "main")), "{what}");
        assert!(bad.err.lines().any(|l| l == line), "{line}\n{what}");
    }
    let line = bad.out.lines().find(|l| l.starts_with("migrate run: ")).unwrap();
    assert!(line.contains(&format!("({STOP}), plan incomplete, ")), "{what}");
    assert!(line.contains(", figures not known"), "{what}");
    for figure in [" movers", " stayers", "% moved", "moved 0/", "census defect"] {
        assert!(!bad.out.contains(figure), "{figure}: {what}");
    }
}
