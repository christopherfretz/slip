//! One reader's worker never answers: it exits, it hangs until the observer
//! timeout, it is stopped at the memory cap, or its task panics. The engine
//! then does what it does with that reader's files declared read-only. This
//! executable re-execs itself as the real CLI, coordinator and workers. The
//! shipped binary has no hook.
#![forbid(unsafe_code)]

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;

use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, ExitCode, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use std::{env, fs, io, thread};

use slip_exec::worker::{Job, ToWorker, read_frame, write_frame};
use slip_kiln::ParsePoint;
use slip_model::Phase;
use slip_model::json::{self, Value};

/// `<stage>:<unit>:<end>` items, separated by commas. A stage is `survey`,
/// `pre` (the unruled pre-image map of an ordinary run), `plan`, or
/// `verify`; `plan2` and `verify2` name one round, `verify2+` it and all
/// later ones. An end is `crash`, `hang`, `memory` (it hangs with 400 MB in
/// use) or `once` (the first start crashes). The job of a panic is run by the
/// real worker: `panic` is one on the job's thread before the parse, `parse`
/// one in the front end, `walk` one in our walk of the tree, and `saved` one
/// in the walk of a pre-image that an earlier job saved. `nodir` is no loss:
/// the worker cannot start the parse, and says so.
const LOSE: &str = "WP758_LOSE";
/// A directory for the marks of `once`, and the list of the jobs seen.
const MARKS: &str = "WP758_MARKS";
/// `<n>` or `<n>+`: the nth parse of the coordinator's own process panics, or
/// it and all later ones. `caller` is a panic outside the front end, before the
/// first parse.
const MAIN: &str = "WP758_MAIN";
const FIRST: u64 = 1 << 63;
const PANICS: [(&str, &str); 3] = [
    ("panic", "panicked: wp758 panic"),
    ("parse", "the front end panicked: wp758 parse"),
    ("walk", "the front end panicked: wp758 walk"),
];

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const ENGINE: [&str; 4] = ["--judged-control", "--judge-rounds", "40", "--closed-world"];
const PLACED: [&str; 5] =
    ["--judged-control", "--judge-rounds", "40", "--closed-world", "--placement-assumptions"];
const PASSES: [&str; 7] = [
    "--judged-control",
    "--judge-rounds",
    "40",
    "--closed-world",
    "--placement-assumptions",
    "--passes",
    "4",
];
const LADDERS: [&str; 3] = ["--site-ladders", "--judge-rounds", "20"];
const JUDGE: [&str; 2] = ["--judge-rounds", "10"];
/// The first maps of a survey and of round 1 that look for facts to place by.
const PROBE: u64 = 1 << 62;
const QUALIFIED: u64 = 1 << 61;

/// The reader to lose, `x.cpp`. It alone reads `own.h`.
const X: &str = "#include \"own.h\"\nint x(){ return legacy::own(); }\n";
/// The same, and it reads the header that all the others read too.
const X_SHARED: &str = "#include \"defs.h\"
#include \"own.h\"
int x(){ return legacy::own() + legacy::g(); }\n";
const APART: [(&str, &str); 3] = [
    ("own.h", "namespace legacy { inline int own(){ return 4; } }\n"),
    ("alone.h", "namespace legacy { inline int alone(){ return 6; } }\n"),
    ("c.cpp", "#include \"alone.h\"\nint c(){ return legacy::alone(); }\n"),
];
const DEFS: &str = "namespace legacy { struct Arg { int v; }; \
    template<class T> int f(T*, Arg* a = nullptr){ return a ? a->v : 5; } \
    inline int g(){ return 2; } }\n";

/// The files of a program, the policy, and the flags of one unit.
#[derive(Clone, Default)]
struct Program {
    files: Vec<(String, String)>,
    policy: &'static str,
    flags: Vec<(&'static str, String)>,
}

fn program(x: &str, files: &[(&str, &str)]) -> Program {
    let all = [("x.cpp", x)].into_iter().chain(APART).chain(files.iter().copied());
    // A later text of one name replaces the earlier one.
    let mut files: Vec<(String, String)> = Vec::new();
    for (name, text) in all {
        files.retain(|(n, _)| n != name);
        files.push((name.into(), text.into()));
    }
    Program { files, ..Program::default() }
}

/// Two units refuse the first image, and the second one cures it.
fn cured(x: &str) -> Program {
    let unit = |shadow: &str, end: &str| {
        format!(
            "#include \"defs.h\"
namespace legacy {{ inline int* h(){{ return nullptr; }} }}
namespace legacy {{ template<class T> int* k(T){{ return nullptr; }} }}
namespace sub {{ namespace acme {{ {shadow} }}
#include \"shared.h\"
}}
{end}"
        )
    };
    let main = "int other(); int x();
int main(){ return sub::use() * 10 + 1 + other() + x(); }\n";
    program(
        x,
        &[
            ("m.cpp", &unit("struct Z; int k(Z); int k(Z, Z);", main)),
            ("b.cpp", &unit("int h(); int k(int);", "int other(){ return 1 + sub::use(); }\n")),
            ("defs.h", DEFS),
            (
                "shared.h",
                "#define FUN(n) ::legacy::n
static int use(){ auto a = FUN(f)(legacy::h()); return FUN(f)(legacy::k(a)); }\n",
            ),
        ],
    )
}

/// The first image is accepted.
fn plain(x: &str) -> Program {
    program(
        x,
        &[
            (
                "m.cpp",
                "#include \"defs.h\"
namespace legacy { inline int mm(){ return 3; } }
int other(); int x();
int main(){ return legacy::g() + legacy::mm() + other() + x(); }\n",
            ),
            ("b.cpp", "#include \"defs.h\"\nint other(){ return legacy::g(); }\n"),
            ("defs.h", DEFS),
        ],
    )
}

/// `x.cpp` names an entity that `b.cpp` defines. If its text alone stayed,
/// the program would not link.
fn linked() -> [(&'static str, Program); 5] {
    let main = "int x(); int c(); int other(); int main(){ return x()*10 + other() + c(); }\n";
    let both = "namespace legacy { int far(); }
int x(); int c(); int main(){ return x()*10 + legacy::far() + c(); }\n";
    let far = "namespace legacy { int far(); }\nint x(){ return legacy::far(); }\n";
    let def = "namespace legacy { int far(){ return 7; } }\nint other(){ return legacy::far(); }\n";
    let of = |x, main, b| program(x, &[("m.cpp", main), ("b.cpp", b)]);
    [
        ("redeclared", of(far, main, def)),
        ("redeclared twice", of(far, both, def)),
        (
            "variable",
            of(
                "namespace legacy { extern int cell; }\nint x(){ return legacy::cell; }\n",
                main,
                "namespace legacy { extern int cell; int cell = 7; }
int other(){ return legacy::cell; }\n",
            ),
        ),
        (
            "instantiated",
            of(
                "namespace legacy { template<class T> int tf(T); extern template int tf<int>(int); }
int x(){ return legacy::tf(1); }\n",
                main,
                "namespace legacy { template<class T> int tf(T){ return 7; }
template int tf<int>(int); }
int other(){ return legacy::tf(2); }\n",
            ),
        ),
        (
            "over a type",
            of(
                "namespace legacy { struct S; int via(S*); }
int x(){ return legacy::via(nullptr); }\n",
                main,
                "namespace legacy { struct S { int v; }; int via(S* s){ return s ? s->v : 7; } }
int other(){ legacy::S s{2}; return legacy::via(&s); }\n",
            ),
        ),
    ]
}

const FALLBACK: &str = "#ifndef WP758_FALLBACK
#define WP758_FALLBACK 10
#endif
static int fallback() {
#ifndef LIVE
  return 1;
#else
  return WP758_FALLBACK;
#endif
}\n";
const SCOPE: &str = "#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n#define WRAP }\nWRAP\n";

/// All four maps that look for facts to place by run, for every reader. The
/// program is that of `placement_a6_rediscovery_closes_the_fallback_after_a5_is_checked`.
fn rediscovered() -> Program {
    let b = format!(
        "#ifndef WP758_SEED
#define WP758_SEED 11
#endif
int count = WP758_SEED;
#ifdef WP758_SCOPE
{SCOPE}#endif
namespace legacy {{
int seed() {{ return 4; }}
int fixed() {{ return 5; }}
}}
#include \"fallback.h\"
int other() {{ return legacy::seed() + legacy::fixed(); }}\n"
    );
    let main = "#include \"fallback.h\"
namespace legacy {
int move() { return 1; }
int stay() { return 2; }
}
int x(); int c(); int other();
int main() { return legacy::move() + legacy::stay() + other() + x()*10 + c(); }\n";
    let files = [
        ("fallback.h", FALLBACK),
        ("m.cpp", main),
        ("b.cpp", &b),
        ("n.cpp", "int unrelated() { return 0; }\n"),
    ];
    Program {
        policy: "stay legacy::stay()\nstay legacy::fixed()\n",
        flags: vec![("b.cpp", "-ULIVE".into()), ("n.cpp", "-DWP758_FALLBACK=namespace".into())],
        ..program(X, &files)
    }
}

/// The survey itself needs an assumption, so a second one runs with it. The
/// program is that of `placement_a6_rechecks_the_qualified_member_facts`.
fn qualified() -> Program {
    let header = format!(
        "#ifdef A6_SCOPE
{SCOPE}#endif
namespace legacy {{
inline int move() {{ return 1; }}
#if 1
inline int together() {{ return 4; }}
inline int guarded() {{ return 5; }}
#endif
inline int later_hold() {{ return 6; }}
namespace {{
int stay() {{ return 2; }}
int other() {{ return 3; }}
}}
}}\n"
    );
    let sum = "legacy::move() + legacy::stay() + legacy::other()";
    let main = format!(
        "#include \"placement.h\"
int x(); int c(); int second();
int main(){{ return {sum} + second() + x()*10 + c(); }}\n"
    );
    let second = format!("#include \"placement.h\"\nint second(){{ return {sum}; }}\n");
    Program {
        policy: "stay legacy::(anonymous namespace)::stay()
stay legacy::guarded()
stay legacy::later_hold()\n",
        flags: ["m.cpp", "b.cpp"].map(|u| (u, "-UA6_SCOPE".into())).into(),
        ..program(X, &[("placement.h", &header), ("m.cpp", &main), ("b.cpp", &second)])
    }
}

const CASES: [(&str, fn()); 21] = [
    ("wp758_the_rest_is_published_as_if_the_reader_was_read_only", published),
    ("wp758_a_timeout_and_a_stop_at_the_memory_cap_lose_a_reader", causes),
    ("wp758_a_panic_is_lost_as_a_crash_is_at_every_place", panics),
    ("wp758_a_panic_in_the_second_comparison_blames_no_other_reader", blamed),
    ("wp758_a_panic_in_the_walk_of_a_saved_unit_is_no_loss", saved_walk),
    ("wp758_a_parse_that_cannot_start_is_an_answer", ordinary_failure),
    ("wp758_the_coordinator_reports_a_panic_of_its_own_parse", units_command),
    ("wp758_a_panic_in_the_recheck_of_definitions_publishes_nothing", recheck),
    ("wp758_a_reader_lost_in_the_survey_is_named", survey),
    ("wp758_a_reader_lost_once_changes_nothing", once),
    ("wp758_what_the_reader_names_elsewhere_still_links", links),
    ("wp758_a_reader_lost_in_a_later_pass_leaves_the_earlier_one", later_pass),
    ("wp758_a_reader_lost_in_a_search_for_facts_is_named", probes),
    ("wp758_the_qualified_survey_is_a_survey", qualified_survey),
    ("wp758_a_held_reader_answered_the_first_check", rediscovery),
    ("wp758_pass_two_with_an_assumption_ends_the_run", known_limit),
    ("wp758_two_lost_readers_are_both_held", two),
    ("wp758_files_reached_through_others_are_held", reached),
    ("wp758_every_reader_lost_publishes_nothing", all),
    ("wp758_ladders_name_the_reader", ladders),
    ("wp758_the_ordinary_loop_names_the_reader", ordinary),
];

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if env::var_os(MARKS).is_some() {
        if let Ok(losses) = env::var(LOSE)
            && args.first().is_some_and(|a| a == "__worker")
        {
            return relay(&args, &losses);
        }
        slip_kiln::set_parse_probe(if args.first().is_some_and(|a| a == "__worker") {
            worker_probe
        } else {
            main_probe
        });
        let code = slip_cli::run(&args, &mut io::stdout().lock(), &mut io::stderr());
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

struct Run {
    code: Option<i32>,
    summary: Value,
    patch: String,
    out: String,
    err: String,
    /// `<stage><round>:<unit>`, one for each start.
    jobs: Vec<String>,
    root: scratch::Scratch,
}

/// One run that loses the readers of `losses`, with `readonly` declared so.
fn migrate(
    options: &[&str],
    program: &Program,
    standard: &str,
    losses: &str,
    readonly: &[&str],
) -> Run {
    migrate_with(options, program, standard, losses, readonly, None)
}

/// `main` is the value of [`MAIN`].
fn migrate_with(
    options: &[&str],
    program: &Program,
    standard: &str,
    losses: &str,
    readonly: &[&str],
    main: Option<&str>,
) -> Run {
    let root = scratch::Scratch::in_test_root_or_temp("wp758").unwrap().canonicalized().unwrap();
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::create_dir(root.join("marks")).unwrap();
    for (name, text) in &program.files {
        fs::write(src.join(name), text).unwrap();
    }
    fs::write(root.join("policy"), program.policy).unwrap();
    let cc = oracle::oracle().as_command_word().display();
    let dir = src.display();
    // A directory that the relay can remove without a loss to the others.
    let own = root.join("own-directory");
    fs::create_dir(&own).unwrap();
    let db: Vec<_> = units(program).map(|file| {
        let at = if file == "x.cpp" && losses.contains("nodir") { &own } else { &src }.display();
        let flags: Vec<_> = flags(program, file, &src).map(|f| format!(r#""{f}","#)).collect();
        let flags = flags.concat();
        format!(
            r#"{{"directory":"{at}","file":"{dir}/{file}","arguments":["{cc}","-std={standard}",{flags}"-c","{dir}/{file}"]}}"#
        )
    }).collect();
    fs::write(root.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    let mut command = proc::program(env::current_exe().unwrap());
    command
        .env("SLIP_HARNESS", "1")
        .env(LOSE, losses)
        .env(MARKS, root.join("marks"))
        .args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"])
        .args(options);
    if let Some(main) = main {
        command.env(MAIN, main);
    }
    if losses.contains("hang") {
        command.args(["--observer-timeout", "3"]);
    }
    if losses.contains("memory") {
        command.args(["--memory", "4G", "--observer-memory", "300M"]);
    }
    for file in readonly {
        command.arg("--readonly").arg(src.join(file));
    }
    for (flag, path) in [
        ("--db", "compile_commands.json"),
        ("--owned", "src"),
        ("--readonly", "src/dep"),
        ("--relative-to", "src"),
        ("--policy", "policy"),
        ("--store", "store"),
        ("--summary", "summary.json"),
        ("--rounds-dir", "rounds"),
        ("--patch", "final.patch"),
    ] {
        command.arg(flag).arg(root.join(path));
    }
    let output = command.output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    let (out, err) = (text(output.stdout), text(output.stderr));
    let summary = fs::read(root.join("summary.json"));
    let jobs = fs::read_to_string(root.join("marks/jobs")).unwrap_or_default();
    Run {
        code: output.status.code(),
        summary: summary.map_or(Value::Null, |s| json::parse(&s).unwrap()),
        patch: fs::read_to_string(root.join("final.patch")).unwrap_or_default(),
        out,
        err,
        jobs: jobs.lines().map(str::to_owned).collect(),
        root,
    }
}

fn units(program: &Program) -> impl Iterator<Item = &str> {
    let names = program.files.iter().map(|(name, _)| &**name);
    names.filter(|name| Path::new(name).extension().is_some_and(|e| e == "cpp"))
}

/// `@` in a flag is the source directory.
fn flags(program: &Program, unit: &str, src: &Path) -> impl Iterator<Item = String> {
    let own = program.flags.iter().filter(move |(u, _)| *u == unit);
    own.flat_map(|(_, f)| f.split(' ')).map(|f| f.replace('@', src.to_str().unwrap()))
}

fn rows<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).unwrap_or_else(|| panic!("{k}")).as_array().unwrap()
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).unwrap_or_else(|| panic!("{k}")).as_str().unwrap()
}

fn number(v: &Value, k: &str) -> u64 {
    v.get(k).unwrap_or_else(|| panic!("{k}")).as_u64().unwrap()
}

/// Some of the cases at once.
fn each<T: Sync>(cases: &[T], case: impl Fn(&T) + Sync) {
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(one) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    case(one);
                }
            });
        }
    });
}

/// What the program returns, before the patch and after it.
fn same_value(run: &Run, program: &Program, standard: &str, what: &str) {
    let src = run.root.join("src");
    let post = run.root.join("post");
    fs::create_dir(&post).unwrap();
    for (name, text) in &program.files {
        fs::write(post.join(name), text).unwrap();
    }
    if !run.patch.is_empty() {
        let patch = run.root.join("final.patch");
        let patched =
            proc::tool("patch").args(["-p0", "-s", "-i"]).arg(patch).current_dir(&post).status();
        assert!(patched.unwrap().success(), "{what}");
    }
    let gcc = oracle::find_subject(&["g++-13", "g++", "g++-14"]);
    for gnu in [false, true] {
        let compiler = || {
            let mut command = match &gcc {
                Some(gcc) if gnu => {
                    // It starts the assembler and the linker by name.
                    let mut command = gcc.command();
                    command.env("PATH", env::var_os("PATH").unwrap());
                    command
                }
                _ => oracle::oracle().link(),
            };
            command.arg(format!("-std={standard}")).arg("-w");
            command
        };
        let build = |dir: &Path| {
            let mut link = compiler();
            for unit in units(program) {
                let object = dir.join(format!("{unit}.{gnu}.o"));
                let mut one = compiler();
                one.args(flags(program, unit, dir)).arg("-c").arg(dir.join(unit));
                let built = one.arg("-o").arg(&object).output().unwrap();
                let err = String::from_utf8_lossy(&built.stderr);
                assert!(built.status.success(), "{what}: {err}\n{}", run.patch);
                link.arg(object);
            }
            let exe = dir.join(format!("program.{gnu}"));
            let linked = link.arg("-o").arg(&exe).output().unwrap();
            let err = String::from_utf8_lossy(&linked.stderr);
            assert!(linked.status.success(), "{what}: {err}\n{}", run.patch);
            proc::built(&exe).status().unwrap().code()
        };
        let before = build(&src);
        assert!(before.is_some(), "{what}");
        assert_eq!(before, build(&post), "{what}\n{}", run.patch);
    }
}

/// The run ends with status 4 and names each reader of `lost`, with the
/// place and the cause: in the summary, in the record of its last round, on
/// the line that ends the run, and as a message.
fn named(run: &Run, lost: &[(&str, &str, &str)], what: &str) {
    let what = format!("{what}\n{}{}", run.out, run.err);
    assert_eq!(run.code, Some(4), "{what}");
    let report = run.summary.get("readers_lost").unwrap_or_else(|| panic!("{what}"));
    let readers = rows(report, "readers");
    for (unit, stage, cause) in lost {
        let row = readers.iter().find(|r| {
            text(r, "main").ends_with(&format!("/{unit}"))
                && text(r, "stage") == *stage
                && text(r, "cause") == *cause
        });
        let row = row.unwrap_or_else(|| panic!("{unit} {stage} {cause}: {readers:?}\n{what}"));
        let start = format!(
            "slip: migrate run: reader_lost: reader {} ({}) gave no answer in {stage}",
            text(row, "observer"),
            text(row, "main")
        );
        let line = run.err.lines().find(|l| l.starts_with(&start));
        let line = line.unwrap_or_else(|| panic!("{start}: {what}"));
        assert!(line.contains(&format!("): {cause}")), "{line}");
        assert_eq!(
            line.ends_with("; the files it reads are held"),
            row.get("held") == Some(&Value::Bool(true)),
            "{line}"
        );
    }
    let units: std::collections::BTreeSet<_> = readers.iter().map(|r| text(r, "main")).collect();
    let line = run.out.lines().find(|l| l.starts_with("migrate run: ")).unwrap();
    let held = format!(
        "{} reader(s) lost, {} file(s) and {} mover(s) held for them",
        units.len(),
        number(report, "held_files"),
        number(report, "held_movers")
    );
    assert!(line.contains(&held), "{held}: {what}");
    let round = rows(&run.summary, "rounds").last().unwrap();
    assert_eq!(round.get("readers_lost"), Some(report), "{what}");
    let record = run.root.join(format!("rounds/round-{}.json", number(round, "round")));
    assert_eq!(&json::parse(&fs::read(record).unwrap()).unwrap(), round, "{what}");
}

fn undisturbed(run: &Run, what: &str) {
    assert_eq!(run.code, Some(0), "{what}: {}", run.err);
    assert!(run.summary.get("readers_lost").is_none(), "{what}");
    assert!(!run.out.contains("lost"), "{what}: {}", run.out);
    assert!(!run.err.contains("reader_lost"), "{what}: {}", run.err);
}

/// `lost` is what the engine publishes with `files` declared read-only, and
/// its census has the movers of `good` that this holds.
fn as_read_only(lost: &Run, reference: &Run, good: &Run, files: usize, what: &str) {
    let what = format!("{what}\n{}{}", lost.out, lost.err);
    assert_eq!(reference.code, Some(0), "{what}: {}", reference.err);
    assert!(!reference.patch.is_empty(), "{what}");
    assert_eq!(lost.patch, reference.patch, "{what}");
    let sides = |run: &Run, side| {
        let rows = rows(run.summary.get("sides").unwrap(), side).iter();
        rows.map(|k| k.as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(sides(lost, "movers"), sides(reference, "movers"), "{what}");
    let (movers, all) = (sides(lost, "movers"), sides(good, "movers"));
    let held: Vec<_> = all.iter().filter(|k| !movers.contains(k)).collect();
    assert!(!held.is_empty(), "{what}");
    let report = lost.summary.get("readers_lost").unwrap();
    assert_eq!(number(report, "held_files"), files as u64, "{what}");
    assert_eq!(number(report, "held_movers"), held.len() as u64, "{what}");
    // No unit is missing from the figures, and each held one says why.
    let census = lost.summary.get("stayer_census").unwrap();
    let units = |run: &Run| sides(run, "movers").len() + sides(run, "stayers").len();
    assert_eq!(units(lost), units(good), "{what}");
    // The lost reader never listed its declarations, so nobody counts them.
    let good = good.summary.get("stayer_census").unwrap();
    assert!(good.get("written_declarations").is_some(), "{what}");
    assert!(census.get("written_declarations").is_none(), "{what}");
    for key in held {
        let row = rows(census, "rows").iter().find(|r| text(r, "key") == key).unwrap();
        assert_eq!(text(row, "rule"), "-:reader_lost", "{what}");
        assert!(text(row, "name").starts_with("legacy::"), "{what}");
    }
}

const APART_FILES: [&str; 2] = ["x.cpp", "own.h"];
const SHARED_FILES: [&str; 3] = ["x.cpp", "own.h", "defs.h"];

/// Every place after the survey, in the engine.
fn published() {
    let mut cases = Vec::new();
    for standard in STANDARDS {
        cases.push((standard, cured(X_SHARED), &SHARED_FILES[..], true));
        cases.push((standard, plain(X), &APART_FILES, false));
        if standard == "c++20" {
            cases.push((standard, cured(X), &APART_FILES, true));
            cases.push((standard, plain(X_SHARED), &SHARED_FILES, false));
        }
    }
    each(&cases, |(standard, program, files, second)| {
        let good = migrate(&ENGINE, program, standard, "", &[]);
        undisturbed(&good, standard);
        let reference = migrate(&ENGINE, program, standard, "", files);
        same_value(&reference, program, standard, standard);
        let places = [
            ("plan", "plan_map", None),
            ("pre", "pre_image_map", None),
            ("verify0", "verify", Some(1)),
            ("verify1", "verify", Some(2)),
        ];
        for (place, stage, image) in &places[..if *second { 4 } else { 3 }] {
            let lost = migrate(&ENGINE, program, standard, &format!("{place}:x.cpp:crash"), &[]);
            let what = format!("{standard} {files:?} {place}");
            named(&lost, &[("x.cpp", stage, "crash")], &what);
            as_read_only(&lost, &reference, &good, files.len(), &what);
            let row = &rows(lost.summary.get("readers_lost").unwrap(), "readers")[0];
            assert_eq!(row.get("image").unwrap().as_u64(), *image, "{what}");
            if *second {
                assert!(lost.summary.get("stop_reason") == good.summary.get("stop_reason"));
            }
        }
    });
}

fn causes() {
    let program = plain(X);
    let good = migrate(&ENGINE, &program, "c++20", "", &[]);
    let reference = migrate(&ENGINE, &program, "c++20", "", &APART_FILES);
    let mut cases = Vec::new();
    for (end, cause) in [("hang", "timeout"), ("memory", "memory")] {
        for (place, stage) in
            [("plan", "plan_map"), ("pre", "pre_image_map"), ("verify0", "verify")]
        {
            cases.push((format!("{place}:x.cpp:{end}"), stage, cause));
        }
    }
    each(&cases, |(losses, stage, cause)| {
        let lost = migrate(&ENGINE, &program, "c++20", losses, &[]);
        named(&lost, &[("x.cpp", stage, cause)], losses);
        as_read_only(&lost, &reference, &good, 2, losses);
        // The pool does not start a reader again after either.
        let (place, _) = losses.split_once(':').unwrap();
        let stage = place.trim_end_matches('0');
        let first = |j: &&String| j.starts_with(stage) && j.ends_with(":x.cpp");
        assert_eq!(lost.jobs.iter().filter(first).count(), 1, "{losses}: {:?}", lost.jobs);
    });
}

/// The log of each start of `unit` that did not answer.
fn logs(run: &Run, unit: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut dirs = vec![run.root.join("store/logs")];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                found.push(String::from_utf8(fs::read(path).unwrap()).unwrap());
            }
        }
    }
    found.retain(|log| log.contains(unit));
    found
}

/// Before the parse, in the front end and in our walk, against a crash in the
/// same place, with which it shares everything but the cause.
fn panics() {
    let mut cases = Vec::new();
    for (options, places) in [
        (&ENGINE[..], &["survey", "plan", "pre", "verify0", "verify1"][..]),
        // This run starts no job for the pre-image alone.
        (&PASSES, &["survey", "plan1", "plan2", "verify0", "verify1"]),
        (&LADDERS, &["survey", "plan", "pre", "verify0"]),
        (&[], &["survey", "plan", "pre", "verify0"]),
    ] {
        cases.extend(places.iter().map(|place| (options, *place)));
    }
    each(&cases, |(options, place)| {
        // The ordinary loop compares no image of the first program.
        let program = if options.is_empty() { plain(X) } else { cured(X_SHARED) };
        let crash = migrate(options, &program, "c++20", &format!("{place}:x.cpp:crash"), &[]);
        assert_eq!(crash.code, Some(4), "{options:?} {place}: {}", crash.err);
        for (end, message) in PANICS {
            let lost = migrate(options, &program, "c++20", &format!("{place}:x.cpp:{end}"), &[]);
            let what = format!("{options:?} {place} {end}\n{}{}", lost.out, lost.err);
            let stage = match place.trim_end_matches(|c: char| c.is_ascii_digit()) {
                "plan" => "plan_map",
                "pre" => "pre_image_map",
                stage => stage,
            };
            named(&lost, &[("x.cpp", stage, "panic")], &what);
            assert_eq!(lost.patch, crash.patch, "{what}");
            assert_eq!(lost.out, crash.out, "{what}");
            // Both start the reader twice, and the other jobs are the same.
            assert_eq!(lost.jobs, crash.jobs, "{what}");
            for part in ["stop_reason", "sides", "stayer_census", "changed_files"] {
                let of = |run: &Run| {
                    format!("{:?}", run.summary.get(part)).replace(run.root.to_str().unwrap(), "")
                };
                assert_eq!(of(&lost), of(&crash), "{part} {what}");
            }
            // The log has the place of the panic once.
            let logs = logs(&lost, "wp758");
            assert!(!logs.is_empty(), "{what}");
            for log in logs {
                assert_eq!(log.matches("panicked at").count(), 1, "{log}\n{what}");
                assert!(log.contains(message.rsplit(": ").next().unwrap()), "{log}\n{what}");
            }
        }
    });
}

/// The run was `rejected` with status 0, and its report named the two readers
/// that had answered.
fn blamed() {
    let program = cured(X_SHARED);
    let cases: Vec<_> =
        STANDARDS.into_iter().flat_map(|s| PANICS.map(|(end, _)| (s, end))).collect();
    each(&cases, |(standard, end)| {
        let good = migrate(&ENGINE, &program, standard, "", &[]);
        let reference = migrate(&ENGINE, &program, standard, "", &SHARED_FILES);
        let losses = format!("verify1:x.cpp:{end}");
        let lost = migrate(&ENGINE, &program, standard, &losses, &[]);
        let what = format!("{standard} {end}");
        named(&lost, &[("x.cpp", "verify", "panic")], &what);
        as_read_only(&lost, &reference, &good, SHARED_FILES.len(), &what);
        same_value(&lost, &program, standard, &what);
        // The new plan maps the survey again, and says that of `m.cpp`.
        let told = lost.err.lines().filter(|l| !l.contains("stale round-0 shard"));
        for line in told.chain(lost.out.lines()) {
            assert!(!line.contains("/m.cpp") && !line.contains("/b.cpp"), "{what}: {line}");
        }
    });
}

/// The program is that of `wp483_ordinary_snapshots_start_on_the_second_actual_pass`:
/// the third comparison reads what the second one saved. The unit is then
/// parsed again, and that answers.
fn saved_walk() {
    let main = "namespace legacy::detail {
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
int x(); int c();
int main() { return first::call(21) + second::call(21) - 42 + x() + c(); }\n";
    // The detailed walk of this unit runs in every comparison.
    let other = "namespace legacy::support {
inline int g() { return 1; }
}
template<class T> constexpr bool empty_v() { return __is_empty(T); }
template<class T> struct is_empty { static constexpr bool value = empty_v<T>(); };
template<class H, bool = is_empty<H>::value> struct Head { H head; };
struct Y { int n; };
int use() { Head<Y> h{{1}}; return h.head.n + legacy::support::g(); }\n";
    let program = program(X, &[("m.cpp", main), ("other.cpp", other)]);
    each(&STANDARDS, |standard| {
        let good = migrate(&JUDGE, &program, standard, "", &[]);
        let run = migrate(&JUDGE, &program, standard, "verify2:other.cpp:saved", &[]);
        undisturbed(&run, standard);
        let hit = fs::read_dir(run.root.join("marks")).unwrap();
        let hit = hit.map(|e| e.unwrap().path());
        let hit = hit.filter(|p| p.extension().is_some_and(|x| x == "done")).count();
        assert_eq!(hit, 1, "{standard}: {:?}", run.jobs);
        assert!(!run.patch.is_empty(), "{standard}");
        assert_eq!((&run.patch, &run.out, &run.jobs), (&good.patch, &good.out, &good.jobs));
        same_value(&run, &program, standard, standard);
    });
}

/// Such a job ends as it did: its reader is not lost, and its text is the same.
fn ordinary_failure() {
    let program = plain(X);
    let engine = ["fold_error", "rejected", "incomplete_verification", "rejected"];
    let ladders = ["fold_error", "verify_rejected", "verify_rejected", "incomplete_verification"];
    let mut ordinary = ["incomplete_verification"; 4];
    (ordinary[0], ordinary[1]) = ("fold_error", "refusal_free");
    let mut cases = Vec::new();
    for (options, stops) in [(&ENGINE[..], engine), (&LADDERS, ladders), (&[], ordinary)] {
        cases.extend(
            ["survey", "plan", "pre", "verify0"].into_iter().zip(stops).map(|c| (options, c)),
        );
    }
    each(&cases, |&(options, (place, stop))| {
        let run = migrate(options, &program, "c++20", &format!("{place}:x.cpp:nodir"), &[]);
        let what = format!("{options:?} {place}\n{}{}", run.out, run.err);
        assert_eq!(run.code, Some(i32::from(place == "survey")), "{what}");
        assert_eq!(text(&run.summary, "stop_reason"), stop, "{what}");
        assert!(run.summary.get("readers_lost").is_none(), "{what}");
        assert!(!run.err.contains("reader_lost") && !run.out.contains("lost"), "{what}");
        // An ordinary run plans without it and compares the image with it.
        assert_eq!(run.patch.is_empty(), stop != "refusal_free", "{what}");
        if place == "survey" {
            let at = run.root.join("own-directory");
            let told = format!("x.cpp: cannot enter {}: No such file or directory", at.display());
            assert!(run.err.contains(&told), "{what}");
        }
    });
}

/// `units` alone and `units --diff` parse in the coordinator, each by a way of
/// its own. `declare` parses as the first one does.
fn units_command() {
    let run = migrate(&ENGINE, &plain(X), "c++20", "", &[]);
    let name = |dir: &Path, start: &str| {
        let names = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name());
        let mut names = names.map(|n| n.into_string().unwrap()).filter(|n| n.starts_with(start));
        names.next().unwrap_or_else(|| panic!("{start} in {}", dir.display()))
    };
    let shards = run.root.join("store/shards");
    let plan = name(&shards, "");
    let round = name(&shards.join(&plan), "verify.");
    let units = |more: &[&str], main: Option<&str>| {
        let mut command = proc::program(env::current_exe().unwrap());
        command.env(MARKS, run.root.join("marks")).current_dir(&*run.root);
        if let Some(main) = main {
            command.env(MAIN, main);
        }
        command.args(["units", "--plan", &plan, "--store", "store", "--only", "x.cpp"]);
        let output = command.arg("--fields").args(more).output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (output.status.code(), text(output.stdout), text(output.stderr))
    };
    let (code, out, err) = units(&[], None);
    assert_eq!(code, Some(0), "{err}");
    let key = out.lines().find(|l| l.contains("\tfunction\t")).unwrap();
    let diff = ["--diff", key.split('\t').nth(1).unwrap(), "--round", &round["verify.".len()..]];
    let good = units(&diff, None);
    assert_eq!(good.0, Some(0), "{good:?}");
    // The first parse of a diff is that of the pre-image.
    for (more, main) in [(&[][..], "0"), (&diff, "0"), (&diff, "1")] {
        let (code, out, err) = units(more, Some(main));
        assert_eq!((code, &*out), (Some(3), ""), "{more:?} {main}: {err}");
        assert_eq!(err.lines().count(), 1, "{err}");
        assert!(err.starts_with("slip: units: "), "{err}");
        assert!(err.contains("the front end panicked: wp758 main"), "{err}");
    }
}

/// The program is that of `wp506_reprojects_after_a_named_definition_collision`.
fn rechecked() -> Program {
    let bad = "namespace acme { inline int f(int) {return 9;} }
namespace legacy { inline int f(long x) {return x;} }
namespace legacy { template<class T> inline int call(T x) { return f(x); } }
int bad() { return legacy::call(3); }
namespace legacy { int both(); }
int x(); int c(); int main(){ return x() + c(); }\n";
    let good = "namespace acme { inline namespace V { struct A {}; struct B {}; } }
namespace legacy { int both(){return 0;} }
namespace legacy { int A() { return 1; } }
namespace legacy {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
template<class T> int use(T t) { return legacy::pick(t); }\n";
    let program = program(X, &[("m.cpp", bad), ("good.cpp", good)]);
    Program { policy: "stay legacy::call\n", ..program }
}

/// This parse is no worker's, so no reader is lost. The run ends as it did, with
/// an input error, or an internal one for a panic outside the front end, and
/// publishes nothing.
fn recheck() {
    let program = rechecked();
    let options = ["--site-ladders", "--judge-rounds", "1"];
    let places = ["0", "1", "caller"];
    let cases: Vec<_> = STANDARDS.into_iter().flat_map(|s| places.map(|w| (s, w))).collect();
    each(&cases, |(standard, which)| {
        let good = migrate(&options, &program, standard, "", &[]);
        undisturbed(&good, standard);
        assert!(!good.patch.is_empty(), "{standard}");
        let parses = fs::read_to_string(good.root.join("marks/main-parses"));
        assert_eq!(parses.unwrap(), "2", "{standard}");
        let run = migrate_with(&options, &program, standard, "", &[], Some(which));
        let (code, line) = match *which {
            "caller" => (70, "slip: internal error: wp758 main ("),
            _ => (3, "slip: the front end panicked: wp758 main"),
        };
        assert_eq!(run.code, Some(code), "{standard} {which}: {}", run.err);
        assert!(
            run.err.lines().last().unwrap().starts_with(line),
            "{standard} {which}: {}",
            run.err
        );
        assert!(run.patch.is_empty() && run.summary == Value::Null, "{standard} {which}");
    });
}

fn survey() {
    let mut cases = Vec::new();
    for options in [&ENGINE[..], &LADDERS, &[]] {
        for (end, cause) in [("crash", "crash"), ("hang", "timeout"), ("memory", "memory")] {
            cases.push((options, end, cause));
        }
    }
    each(&cases, |(options, end, cause)| {
        let lost = migrate(options, &plain(X), "c++20", &format!("survey:x.cpp:{end}"), &[]);
        let what = format!("{options:?} {end}");
        named(&lost, &[("x.cpp", "survey", cause)], &what);
        assert_eq!(text(&lost.summary, "stop_reason"), "fold_error", "{what}");
        assert!(lost.patch.is_empty(), "{what}");
    });
}

/// The second start answers. For a verify job see `wp751_late_answer`.
fn once() {
    let program = cured(X_SHARED);
    let cases = STANDARDS.into_iter().flat_map(|s| [(s, &ENGINE[..]), (s, &LADDERS)]);
    each(&cases.collect::<Vec<_>>(), |(standard, options)| {
        let good = migrate(options, &program, standard, "", &[]);
        for place in ["survey", "plan", "pre"] {
            let run = migrate(options, &program, standard, &format!("{place}:x.cpp:once"), &[]);
            let what = format!("{standard} {options:?} {place}");
            undisturbed(&run, &what);
            // The ladders have two plan maps here, and each starts it twice.
            let hit = |j: &&String| j.starts_with(place) && j.ends_with(":x.cpp");
            let more = good.jobs.iter().filter(hit).count();
            assert!(more > 0, "{what}");
            assert_eq!(run.jobs.len(), good.jobs.len() + more, "{what}");
            assert_eq!((&run.patch, &run.out), (&good.patch, &good.out), "{what}");
            assert_eq!(
                run.summary.get("stayer_census"),
                good.summary.get("stayer_census"),
                "{what}"
            );
        }
    });
}

/// `--readonly` keeps the whole entity, so a lost reader does too.
fn links() {
    let cases: Vec<_> = STANDARDS
        .into_iter()
        .flat_map(|s| linked().map(|(name, program)| (s, name, program)))
        .collect();
    each(&cases, |(standard, name, program)| {
        let good = migrate(&ENGINE, program, standard, "", &[]);
        for options in [&ENGINE[..], &LADDERS, &[]] {
            let reference = migrate(options, program, standard, "", &["x.cpp"]);
            let what = format!("{standard} {name} {options:?}");
            assert_eq!(reference.code, Some(0), "{what}: {}", reference.err);
            assert!(reference.patch.contains("acme::alone"), "{what}: {}", reference.patch);
            same_value(&reference, program, standard, &what);
            if options == ENGINE {
                for (place, stage) in
                    [("plan", "plan_map"), ("pre", "pre_image_map"), ("verify0", "verify")]
                {
                    let losses = format!("{place}:x.cpp:crash");
                    let lost = migrate(options, program, standard, &losses, &[]);
                    let what = format!("{what} {place}");
                    named(&lost, &[("x.cpp", stage, "crash")], &what);
                    as_read_only(&lost, &reference, &good, 1, &what);
                }
            }
        }
    });
}

/// The run ended with status 3 and no summary: the reduction took the shard
/// that the pool writes for a lost reader as a reading of another image.
fn later_pass() {
    let mut cases = Vec::new();
    for standard in STANDARDS {
        for end in ["crash", "hang"] {
            cases.push((standard, end, cured(X_SHARED)));
            cases.push((standard, end, plain(X)));
        }
    }
    each(&cases, |(standard, end, program)| {
        let good = migrate(&PASSES, program, standard, "", &[]);
        undisturbed(&good, standard);
        let lost = migrate(&PASSES, program, standard, &format!("plan2:x.cpp:{end}"), &[]);
        let cause = if *end == "hang" { "timeout" } else { "crash" };
        named(&lost, &[("x.cpp", "plan_map", cause)], standard);
        assert!(!good.patch.is_empty());
        assert_eq!(lost.patch, good.patch, "{standard}");
        for part in ["sides", "stayer_census"] {
            assert_eq!(lost.summary.get(part), good.summary.get(part), "{standard} {part}");
        }
        let [first, second] = rows(&lost.summary, "passes") else { panic!("{:?}", lost.summary) };
        assert_eq!(text(first, "state"), "banked");
        assert_eq!((text(second, "state"), text(second, "cause")), ("abandoned", "reader_lost"));
    });
}

/// Without a reader's answer nothing closes over its command, so less may
/// move. Nothing is held.
fn probes() {
    let program = rediscovered();
    let good = migrate(&PLACED, &program, "c++20", "", &[]);
    undisturbed(&good, "probes");
    let cases = [0, 4, 5, 6, 7].map(|n| if n == 6 { (n, "m.cpp") } else { (n, "b.cpp") });
    each(&cases, |(n, unit)| {
        let map = format!("plan{}", PROBE + n);
        assert!(good.jobs.contains(&format!("{map}:{unit}")), "{map}: {:?}", good.jobs);
        let lost = migrate(&PLACED, &program, "c++20", &format!("{map}:{unit}:crash"), &[]);
        named(&lost, &[(unit, "placement_survey", "crash")], &map);
        assert_eq!(text(&lost.summary, "stop_reason"), "refusal_free", "{map}");
        assert!(!lost.patch.is_empty(), "{map}");
        same_value(&lost, &program, "c++20", &map);
        let report = lost.summary.get("readers_lost").unwrap();
        assert_eq!(number(report, "held_readers"), 0, "{map}");
    });
}

fn qualified_survey() {
    let program = qualified();
    let good = migrate(&PLACED, &program, "c++20", "", &[]);
    undisturbed(&good, "qualified");
    let cases = [("x.cpp", "crash", "crash"), ("b.cpp", "hang", "timeout")];
    each(&cases, |(unit, end, cause)| {
        let map = format!("plan{QUALIFIED}:{unit}");
        assert!(good.jobs.contains(&map), "{:?}", good.jobs);
        let lost = migrate(&PLACED, &program, "c++20", &format!("{map}:{end}"), &[]);
        named(&lost, &[(unit, "placement_survey", cause)], unit);
        assert_eq!(text(&lost.summary, "stop_reason"), "fold_error");
        assert!(lost.patch.is_empty());
    });
}

/// The check asks for a name that does not close, and the plan is made with
/// the others. A held reader has only its answer to the check.
fn rediscovery() {
    let program = rediscovered();
    let good = migrate(&PLACED, &program, "c++20", "", &[]);
    let reference = migrate(&PLACED, &program, "c++20", "", &APART_FILES);
    let cases = [("plan1", "plan_map"), ("pre", "pre_image_map"), ("verify0", "verify")];
    each(&cases, |(place, stage)| {
        let lost = migrate(&PLACED, &program, "c++20", &format!("{place}:x.cpp:crash"), &[]);
        named(&lost, &[("x.cpp", stage, "crash")], place);
        as_read_only(&lost, &reference, &good, 2, place);
        same_value(&lost, &program, "c++20", place);
    });
}

/// WP-763: a pass after the first cannot use an assumption, because its check
/// reads the original text. Here only a lost answer in the first pass leaves
/// one to the second. Once it can, this run publishes and ends with status 4.
fn known_limit() {
    let program = rediscovered();
    let good = migrate(&PASSES, &program, "c++20", "", &[]);
    undisturbed(&good, "limit");
    let losses = format!("plan{}:b.cpp:crash", PROBE + 4);
    let lost = migrate(&PASSES, &program, "c++20", &losses, &[]);
    assert_eq!(lost.code, Some(3), "{}", lost.err);
    let line = |text: &str| assert!(lost.err.contains(text), "{text}: {}", lost.err);
    line("/b.cpp) gave no answer in placement_survey");
    line("placement evidence changed during planning");
    assert!(lost.jobs.iter().any(|j| j == "plan2:b.cpp"), "{:?}", lost.jobs);
    assert!(lost.patch.is_empty());
}

/// In one place, and in two. The second one is lost under the plan that
/// already holds the first.
fn two() {
    let program = cured(X_SHARED);
    let files = ["x.cpp", "own.h", "defs.h", "c.cpp", "alone.h"];
    let good = migrate(&ENGINE, &program, "c++20", "", &[]);
    let reference = migrate(&ENGINE, &program, "c++20", "", &files);
    let cases = [
        ("plan:x.cpp:crash,plan:c.cpp:hang", ("plan_map", "crash"), ("plan_map", "timeout"), 1),
        ("pre:x.cpp:crash,verify1:c.cpp:crash", ("pre_image_map", "crash"), ("verify", "crash"), 2),
        ("verify0:x.cpp:crash,verify0:c.cpp:crash", ("verify", "crash"), ("verify", "crash"), 1),
    ];
    each(&cases, |(losses, x, c, plans)| {
        let lost = migrate(&ENGINE, &program, "c++20", losses, &[]);
        named(&lost, &[("x.cpp", x.0, x.1), ("c.cpp", c.0, c.1)], losses);
        as_read_only(&lost, &reference, &good, files.len(), losses);
        let report = lost.summary.get("readers_lost").unwrap();
        assert_eq!(number(report, "replans"), *plans, "{losses}");
        assert_eq!(number(report, "held_readers"), 2, "{losses}");
    });
}

/// `x.cpp` reads a file only through a macro, through another header, or by
/// a flag, and no other unit or one other unit reads it too.
fn reached() {
    let own = "namespace legacy { inline int own(){ return 4; } }\n";
    let with = |x: &str, more: &[(&str, &str)]| {
        let mut program = plain(x);
        for (name, text) in more {
            program.files.retain(|(n, _)| n != name);
            program.files.push(((*name).into(), (*text).into()));
        }
        program
    };
    let chain = "#include \"chain.h\"\nint x(){ return legacy::own(); }\n";
    let both = "#include \"own.h\"\n#include \"alone.h\"\nint c(){ return legacy::alone(); }\n";
    let bare = "int x(){ return legacy::own(); }\n";
    let forced = |u: &'static str| (u, "-include @/own.h".to_owned());
    let mut by_flag = with(bare, &[]);
    by_flag.flags = vec![forced("x.cpp")];
    let mut by_two_flags = with(bare, &[]);
    by_two_flags.flags = vec![forced("x.cpp"), forced("c.cpp")];
    let cases = [
        (
            "macro",
            with(
                "#define FILE_OF_X \"own.h\"\n#include FILE_OF_X\nint x(){ return legacy::own(); }\n",
                &[],
            ),
            &["x.cpp", "own.h"][..],
        ),
        (
            "chain",
            with(chain, &[("chain.h", "#include \"own.h\"\n"), ("own.h", own)]),
            &["x.cpp", "chain.h", "own.h"],
        ),
        ("one other reader", with(X, &[("c.cpp", both)]), &["x.cpp", "own.h"]),
        ("flag", by_flag, &["x.cpp", "own.h"]),
        ("flag of two", by_two_flags, &["x.cpp", "own.h"]),
    ];
    each(&cases, |(name, program, files)| {
        let good = migrate(&ENGINE, program, "c++20", "", &[]);
        undisturbed(&good, name);
        let reference = migrate(&ENGINE, program, "c++20", "", files);
        for (place, stage) in [("plan", "plan_map"), ("verify0", "verify")] {
            let lost = migrate(&ENGINE, program, "c++20", &format!("{place}:x.cpp:crash"), &[]);
            let what = format!("{name} {place}");
            named(&lost, &[("x.cpp", stage, "crash")], &what);
            as_read_only(&lost, &reference, &good, files.len(), &what);
            assert!(!lost.patch.contains("--- own.h"), "{what}: {}", lost.patch);
            same_value(&lost, program, "c++20", &what);
        }
    });
}

/// Nothing owned is left to plan for, so the run goes on as it was.
fn all() {
    for place in ["plan", "verify0"] {
        let units = ["m.cpp", "b.cpp", "c.cpp", "x.cpp"];
        let losses: Vec<_> = units.iter().map(|u| format!("{place}:{u}:crash")).collect();
        let lost = migrate(&ENGINE, &plain(X), "c++20", &losses.join(","), &[]);
        let stage = if place == "plan" { "plan_map" } else { "verify" };
        named(&lost, &units.map(|u| (u, stage, "crash")), place);
        assert!(lost.patch.is_empty(), "{place}");
        assert!(rows(lost.summary.get("sides").unwrap(), "movers").is_empty(), "{place}");
    }
}

/// Which images the ladders accept is as it was.
fn ladders() {
    let mut cases = Vec::new();
    for standard in STANDARDS {
        for (place, stage, stop) in [
            ("plan", "plan_map", "verify_rejected"),
            ("pre", "pre_image_map", "verify_rejected"),
            ("verify0", "verify", "incomplete_verification"),
        ] {
            cases.push((standard, place, stage, stop));
        }
    }
    each(&cases, |(standard, place, stage, stop)| {
        for program in [cured(X_SHARED), plain(X)] {
            let losses = format!("{place}:x.cpp:crash");
            let lost = migrate(&LADDERS, &program, standard, &losses, &[]);
            let what = format!("{standard} {place}");
            named(&lost, &[("x.cpp", stage, "crash")], &what);
            assert_eq!(text(&lost.summary, "stop_reason"), *stop, "{what}");
            assert!(lost.patch.is_empty(), "{what}");
        }
    });
}

/// What the ordinary loop publishes is as it was: the rest after a loss in
/// the plan map, and nothing after one in a verify map.
fn ordinary() {
    let program = plain(X);
    let mut cases = Vec::new();
    for standard in STANDARDS {
        for options in [&[][..], &JUDGE] {
            for (place, stage) in
                [("plan", "plan_map"), ("pre", "pre_image_map"), ("verify0", "verify")]
            {
                cases.push((standard, options, place, stage));
            }
        }
    }
    each(&cases, |(standard, options, place, stage)| {
        let losses = format!("{place}:x.cpp:crash");
        let lost = migrate(options, &program, standard, &losses, &[]);
        let what = format!("{standard} {options:?} {place}");
        named(&lost, &[("x.cpp", stage, "crash")], &what);
        if *place == "plan" {
            assert_eq!(text(&lost.summary, "stop_reason"), "refusal_free", "{what}");
            assert!(lost.patch.contains("acme"), "{what}");
            assert!(!lost.patch.contains("--- own.h"), "{what}: {}", lost.patch);
            same_value(&lost, &program, standard, &what);
        } else {
            assert_eq!(text(&lost.summary, "stop_reason"), "incomplete_verification", "{what}");
            assert!(lost.patch.is_empty(), "{what}");
        }
    });
}

/// Runs the real worker and passes its input on, up to the job to lose.
fn relay(args: &[OsString], losses: &str) -> ExitCode {
    let mut worker = proc::program(env::current_exe().unwrap())
        .args(args)
        .env_remove(LOSE)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut to = worker.stdin.take().unwrap();
    let mut from = io::stdin().lock();
    while let Some(frame) = read_frame(&mut from, usize::MAX).unwrap() {
        if let Ok(ToWorker::Job(job)) = ToWorker::decode(&frame) {
            list(&job);
            if losses.contains("nodir") {
                fs::create_dir_all(directory(&job)).unwrap();
            }
        }
        if let Ok(ToWorker::Job(job)) = ToWorker::decode(&frame)
            && let Some(end) =
                losses.split(',').filter(|i| !i.is_empty()).find_map(|item| chosen(item, &job))
        {
            if end == "nodir" {
                // The first start removes it, the second one finds it gone.
                let _ = fs::remove_dir(directory(&job));
                write_frame(&mut to, &frame).unwrap();
                continue;
            }
            if let "panic" | "parse" | "walk" | "saved" = end {
                fs::write(point(worker.id()), end).unwrap();
                write_frame(&mut to, &frame).unwrap();
                continue;
            }
            stop(&mut worker);
            if end == "hang" || end == "memory" {
                let held = vec![1_u8; if end == "memory" { 400 << 20 } else { 0 }];
                std::hint::black_box(&held);
                loop {
                    thread::sleep(Duration::from_secs(1));
                }
            }
            return ExitCode::FAILURE;
        }
        if write_frame(&mut to, &frame).is_err() {
            break;
        }
    }
    drop(to);
    match worker.wait().unwrap().code() {
        Some(0) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

fn directory(job: &Job) -> PathBuf {
    PathBuf::from(String::from_utf8(job.observer.command.directory.clone()).unwrap())
}

/// Where the relay says at which point its worker's next parse panics.
fn point(worker: u32) -> PathBuf {
    Path::new(&env::var_os(MARKS).unwrap()).join(format!("panic-{worker}"))
}

fn worker_probe(at: ParsePoint) {
    // test-scratch: one case owner: a file in the directory of the case that started this worker.
    let file = point(std::process::id());
    let Ok(end) = fs::read_to_string(&file) else { return };
    let name = match at {
        ParsePoint::Caller => "panic",
        ParsePoint::FrontEnd => "parse",
        ParsePoint::Walk => "walk",
        ParsePoint::SavedWalk => "saved",
    };
    if end == name {
        fs::rename(&file, file.with_extension("done")).unwrap();
        panic!("wp758 {name}");
    }
}

fn main_probe(at: ParsePoint) {
    static PARSES: AtomicUsize = AtomicUsize::new(0);
    assert!(at != ParsePoint::Caller || env::var(MAIN).as_deref() != Ok("caller"), "wp758 main");
    if at != ParsePoint::FrontEnd {
        return;
    }
    let n = PARSES.fetch_add(1, Ordering::Relaxed);
    let marks = env::var_os(MARKS).unwrap();
    fs::write(Path::new(&marks).join("main-parses"), (n + 1).to_string()).unwrap();
    let Ok(which) = env::var(MAIN) else { return };
    let hit = match which.strip_suffix('+') {
        Some(from) => n >= from.parse().unwrap(),
        None => n == which.parse().unwrap(),
    };
    assert!(!hit, "wp758 main");
}

/// Our own child, which waits for its first job.
fn stop(worker: &mut Child) {
    worker.kill().unwrap();
    worker.wait().unwrap();
}

/// The stage, the round in it, and the main file's name.
fn position(job: &Job) -> (&'static str, u64, String) {
    let (stage, round) = match (job.phase, job.round) {
        (Phase::Map, 0) => ("survey", 0),
        (Phase::Map, FIRST..) => ("pre", 0),
        (Phase::Map, n) => ("plan", n),
        (_, n) => ("verify", n - FIRST),
    };
    let unit = String::from_utf8_lossy(&job.observer.main.path);
    (stage, round, unit.rsplit('/').next().unwrap().to_owned())
}

/// Notes one start of a job, so that a case can say which jobs a run has.
fn list(job: &Job) {
    let (stage, round, unit) = position(job);
    let path = Path::new(&env::var_os(MARKS).unwrap()).join("jobs");
    let mut file = fs::OpenOptions::new().append(true).create(true).open(path).unwrap();
    file.write_all(format!("{stage}{round}:{unit}\n").as_bytes()).unwrap();
}

fn chosen<'a>(item: &'a str, job: &Job) -> Option<&'a str> {
    let marks = env::var_os(MARKS).unwrap();
    let marks = Path::new(&marks);
    let (stage, round, unit) = position(job);
    let mut parts = item.split(':');
    let (at, who, end) = (parts.next().unwrap(), parts.next().unwrap(), parts.next().unwrap());
    let digits = at.find(|c: char| c.is_ascii_digit()).unwrap_or(at.len());
    let (name, n) = at.split_at(digits);
    let hit = match n.strip_suffix('+') {
        Some(n) => round >= n.parse().unwrap(),
        None => n.is_empty() || round == n.parse::<u64>().unwrap(),
    };
    if name != stage || !hit || who != unit {
        return None;
    }
    if end == "once" {
        // The first start of this job makes the mark, the next one finds it.
        let mark = marks.join(format!("{stage}{round}-{unit}"));
        if fs::create_dir(mark).is_err() {
            return None;
        }
    }
    Some(end)
}
