//! Re-exec the coordinator and workers in one test build of the real CLI.
//! Only this executable supplies controlled evidence. The shipped binary has no hook.
#![forbid(unsafe_code)]

#[allow(dead_code, unused_imports, reason = "this target does not run the library's unit tests")]
#[path = "../src/lib.rs"]
mod app;
// The library modules address their siblings via crate:: paths.
use app::{
    args, case_scratch, census, commands, declare, enumerate, image, locate, migrate_run,
    migrate_survey, negatives, ownership_fold, run, skipped_includes, status, survey_key, symbols,
    transform, units, verify_cmd, verify_diagnostics, verify_job, verify_sites, version_line,
    worker,
};

#[path = "../../../tests/common/built.rs"]
mod built;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::{env, fs, path::Path, process::ExitCode};

use slip_exec::store::{Access, Object, Store};
use slip_model::{
    Digest, ImageObject, Overlay, Phase, Shard,
    declared::Declared,
    json::{self, Value},
};

const CASES: [(&str, &str); 16] = [
    ("wp530_unreconciled_pass_publishes_the_first_bank", "abandon"),
    ("wp530_second_frame_rebuild_carries_or_refuses_the_forwarder", "rebuild"),
    ("wp530_replay_drops_the_first_pass_forwarder", "drop"),
    ("wp571_the_ordinary_gate_refutes_a_split", "ordinary"),
    ("wp571_the_ordinary_judge_refutes_a_split", "judge"),
    ("wp571_the_ordinary_gate_accepts_the_repair_of_a_split", "repair"),
    ("wp571_the_last_gate_refutes_a_split", "last"),
    ("wp571_the_last_gate_knows_a_mover_the_report_lacks", "unplaced"),
    ("wp571_a_replay_declares_what_it_left_behind", "declared"),
    ("wp571_an_unedited_replay_keeps_every_mover", "unedited"),
    ("wp610_the_last_gate_knows_a_mover_whose_key_changed", "key"),
    ("wp584_the_accepted_steps_are_those_of_the_control", "audit"),
    ("wp584_a_reader_that_answers_twice_in_two_ways_ends_the_run", "disagree"),
    ("wp584_a_reader_that_rejects_what_it_cannot_see_ends_the_run", "no_difference"),
    ("wp862_a_retry_of_one_reader_keeps_the_counts_of_the_image", "counts"),
    ("wp862_a_reader_refused_elsewhere_stays_refused_when_it_is_asked_alone", "alone"),
];

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if ["WP530_CASE", "WP571_LOSE", "WP584_AUDIT"].iter().any(|v| env::var_os(v).is_some()) {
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
            match case {
                "ordinary" | "judge" | "last" | "unplaced" => check_split(case),
                "repair" => check_repair(),
                "declared" => check_declared(),
                "unedited" => check_unedited(),
                "key" => check_key(),
                "audit" => check_audit(),
                "disagree" => {
                    check_fault("1", "reader_retry_disagreed", "", "int main() {}\n");
                }
                "no_difference" => {
                    check_fault("2", "regression_without_difference", "", "int main() {}\n");
                }
                "counts" => check_counts(),
                "alone" => check_alone(),
                _ => check(case),
            }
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

/// Two declarations of one function. The run loses its edit of the second.
const SPLIT: &str = "namespace legacy { void f(); }\nnamespace legacy { void f() {} }\n";
/// The ordinary plan offers a judge the dependent call.
const OFFER: &str = "namespace legacy { template<class T> int pick(T t) { return int(t); }\n\
                     int pick(int t) { return t; } }\n\
                     template<class T> int call(T t) { return legacy::pick(t); }\n\
                     int instantiate() { return call(42); }\n";
/// No opening of the namespace declares the specialization.
const UNOPENED: &str = "namespace legacy { template<class T> struct V { int a; }; }\n\
                        template<> struct legacy::V<int> { int b; };\n";
/// A mover beside the split one. The ordinary plan cannot move part of WRAP.
const PLAIN: &str = "namespace legacy { int other(){return 0;} }\n\
                     int main(){return legacy::other();}\n";
const WRAP: &str = "namespace acme { using S=int; }\n\
                    namespace legacy { struct S; int other(){return 0;} }\n\
                    int main(){return legacy::other();}\n";
const ADL: &str = "namespace legacy { struct T {}; }\n\
                   namespace legacy { int operator+(T,T) { return 3; } }\n\
                   int sum() { legacy::T t; return t + t; }\n";
const IMPORT: &str = "namespace legacy { using ::acme::operator+; }";

fn rows<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).unwrap().as_array().unwrap()
}

fn field<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).unwrap().as_str().unwrap()
}

fn id(v: &Value, k: &str) -> Digest {
    Digest::from_hex(field(v, k)).unwrap()
}

const LADDERS: [&str; 5] = ["--site-ladders", "--judge-rounds", "3", "--passes", "2"];

fn run_case(case: &str) -> case_scratch::Scratch {
    run_with(case, ("WP530_CASE", case), WRAP, &LADDERS)
}

fn summary(root: &Path) -> Value {
    json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap()
}

/// `slip verify` of the published image, apart from the run that made it.
fn verify(root: &Path, summary: &Value) {
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let raw = store.read_object(Object::Overlay, &id(summary, "overlay")).unwrap().unwrap();
    let src = root.join("src");
    let post = root.join("post");
    fs::create_dir(&post).unwrap();
    for file in fs::read_dir(&src).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), post.join(file.file_name())).unwrap();
    }
    for file in Overlay::from_bytes(&raw).unwrap().files {
        let name = file.path.rsplit(|&b| b == b'/').next().unwrap();
        let text = store.read_blob(&file.post.content).unwrap().unwrap();
        fs::write(post.join(std::str::from_utf8(name).unwrap()), text).unwrap();
    }
    let slip = |args: &[&str]| {
        let mut command = proc::program(env::current_exe().unwrap());
        command.env("SLIP_HARNESS", "1").env("WP530_CASE", "verify").args(args);
        let out = command.args(["-j", "1", "--store"]).arg(root.join("alone")).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {text}{err}");
        text
    };
    let text = |p: &Path| p.to_str().unwrap().to_owned();
    let (src, post, declared) = (text(&src), text(&post), text(&root.join("declared")));
    let db = text(&root.join("compile_commands.json"));
    let parsed = slip(&["parse", "--db", &db, "--owned", &src]);
    let plan = parsed.lines().find_map(|l| l.strip_prefix("plan ")).unwrap();
    let round = ["verify", "--round", "1", "--plan", plan, "--declared", &declared];
    let out = slip(&[&round[..], &["--root", &src, "--post", &post]].concat());
    assert!(out.lines().any(|l| l == "verdict verified"), "{out}");
}

/// The replay drops the write of the opening of `operator+`, and takes the
/// next spelling of the call in its body. The function stays, and DECL says
/// so.
fn check_declared() {
    let body = ADL.replace("return 3", "return legacy::one() + 2");
    let second = format!("#include \"one.h\"\n{body}");
    let one = "namespace legacy { inline int one() { return 1; } }\n";
    let files = [("m.cpp", WRAP), ("b.cpp", &second), ("one.h", one)];
    let case = [("WP530_CASE", "drop")];
    let (root, _) = run_files("drop", &case, &files, "stay legacy::T\n", "c++20", &LADDERS);
    let summary = summary(&root);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let written = "+namespace legacy { int operator+(T,T) { return ::acme::one() + 2; } }";
    assert!(patch.contains(written), "{patch}");
    let [replay] = rows(&summary, "replays") else { panic!("{summary:?}") };
    assert_eq!(field(replay, "action"), "step_back");
    let census = summary.get("stayer_census").unwrap();
    let name = "legacy::operator+(legacy::T, legacy::T)";
    let row = rows(census, "rows").iter().find(|r| field(r, "name") == name).unwrap();
    assert_eq!(field(row, "rule"), "S6:pin");
    let declared = Declared::from_bytes(&fs::read(root.join("declared")).unwrap()).unwrap();
    assert!(declared.kept().contains(&id(row, "key")), "{:?}", declared.kept());
    verify(&root, &summary);
}

/// The hook checks the declaration of an image with no edit left.
fn check_unedited() {
    let main = format!("{WRAP}{UNOPENED}");
    run_with("unedited", ("WP530_CASE", "unedited"), &main, &LADDERS);
}

/// The image keeps one declaration of f and moves the other. It verifies.
/// The gate has to name f, and the run steps back its edits alone.
fn check_split(mode: &str) {
    let start = match mode {
        "ordinary" => PLAIN.to_owned(),
        "judge" => format!("{PLAIN}{OFFER}"),
        _ => WRAP.to_owned(),
    };
    let main = start + SPLIT;
    let from = main.rfind("namespace").unwrap().to_string();
    let options: &[&str] = match mode {
        "ordinary" => &["--judge-rounds", "0"],
        "judge" => &["--judge-rounds", "3"],
        _ => &LADDERS,
    };
    let root = run_with(mode, ("WP571_LOSE", &from), &main, options);
    let summary = summary(&root);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let moved = |l: &str| l.starts_with('+') && l.contains("void f()");
    assert!(!patch.lines().any(moved), "{patch}");
    assert!(patch.contains("acme::other()"), "{patch}");
    if matches!(mode, "last" | "unplaced") {
        assert_eq!(rows(&summary, "passes").len(), 2);
        // f has two openings. A replay drops one and is refuted, the next
        // drops the other.
        let actions: Vec<_> =
            rows(&summary, "replays").iter().map(|r| field(r, "action")).collect();
        assert_eq!(actions, ["step_back", "step_back"]);
        // The comparison of what is emitted refuses no reader here (WP-713).
        // This is no proof that it leaves out a reader with a split mover:
        // on this path verify's own answer already refuses that reader. The
        // proof is `wp713_a_split_reader_is_not_asked_about`.
        assert!(rows(&summary, "unconfirmed").is_empty(), "{summary:?}");
        // Without the placement records the report has no row for f. The
        // separate verify below still checks the declaration.
        if mode == "last" {
            let census = summary.get("stayer_census").unwrap();
            let row = rows(census, "rows").iter().find(|r| field(r, "name") == "legacy::f()");
            let declared = Declared::from_bytes(&fs::read(root.join("declared")).unwrap()).unwrap();
            assert!(declared.kept().contains(&id(row.unwrap(), "key")), "{:?}", declared.kept());
        }
        assert!(patch.contains("+namespace acme { int operator+(::legacy::T"), "{patch}");
        verify(&root, &summary);
    } else {
        let [split] = rows(&summary, "refutations") else { panic!("{summary:?}") };
        assert_eq!((field(split, "cause"), field(split, "name")), ("split", "legacy::f()"));
        assert!(split.get("pin").is_some());
        let passes = summary.get("judge_passes").map_or(0, |p| p.as_array().unwrap().len());
        assert_eq!(passes > 0, mode == "judge", "{summary:?}");
    }
}

/// The judge refutes the image that splits `pick`. With the pin the plan
/// offers no call, so the gate alone checks the next image.
fn check_repair() {
    let main = format!(
        "{PLAIN}namespace legacy {{ template<class T> int pick(T t); }}\n\
         template<class T> int call(T t) {{ return legacy::pick(t); }}\n\
         int instantiate() {{ return call(42); }}\n\
         namespace legacy {{ template<class T> int pick(T t) {{ return int(t); }} }}\n"
    );
    let from = main.rfind("namespace").unwrap().to_string();
    let root = run_with("repair", ("WP571_LOSE", &from), &main, &["--judge-rounds", "3"]);
    let summary = summary(&root);
    let [split] = rows(&summary, "refutations") else { panic!("{summary:?}") };
    assert_eq!((field(split, "cause"), field(split, "name")), ("split", "legacy::pick"));
    assert_eq!(rows(&summary, "judge_passes").len(), 1, "{summary:?}");
    assert_eq!(field(&summary, "stop_reason"), "refusal_free");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("acme::other()"), "{patch}");
    let edited = |l: &str| l.starts_with('+') && l.contains("pick");
    assert!(!patch.lines().any(edited), "{patch}");
}

/// The first pass moves `Arg` and changes the key of `f`. The second moves
/// `f`, and its image has lost the edit of the second declaration. The last
/// gate has to name `f` by its key in the sources, and only `f` stays.
fn check_key() {
    let shared = "namespace legacy { struct Arg { int v; }; }
namespace legacy { template<class T> int f(T*, Arg* a = nullptr){ return a ? a->v : 5; } }
namespace legacy { inline int* h(){ return nullptr; } }
namespace sub { namespace acme {
#ifdef B
int h();
#endif
}
#define FUN ::legacy::f
static int use(){ return FUN(legacy::h()); }
}\n";
    let main = "#include \"s.h\"\nint main(){ return sub::use() + (legacy::h() ? 1 : 0); }
namespace legacy { template<class T> int f(T*, Arg*); }\n";
    let other = "#define B\n#include \"s.h\"\nint b(){ return sub::use(); }\n";
    let files = [("m.cpp", main), ("b.cpp", other), ("s.h", shared)];
    let from = main.rfind("namespace").unwrap().to_string();
    let options = ["--site-ladders", "--judge-rounds", "10", "--passes", "2"];
    for standard in ["c++17", "c++20", "c++23"] {
        let lose = [("WP571_LOSE", &*from)];
        let (root, _) = run_files("key", &lose, &files, "", standard, &options);
        let summary = summary(&root);
        assert_eq!(field(&summary, "stop_reason"), "refusal_free", "{standard}");
        let states: Vec<_> = rows(&summary, "passes").iter().map(|p| field(p, "state")).collect();
        assert_eq!(states, ["banked", "banked"], "{standard}");
        let actions: Vec<_> =
            rows(&summary, "replays").iter().map(|r| field(r, "action")).collect();
        assert_eq!(actions, ["step_back", "step_back"], "{standard}");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("+namespace acme { struct Arg"), "{patch}");
        assert!(!patch.contains("+namespace acme { template"), "{patch}");
        verify(&root, &summary);
    }
}

/// `acme::` is ambiguous at both names. The step of the header's name cures
/// a.cpp and b.cpp, but c.cpp cannot read it: after its `C`, `::acme::S` is
/// one name. So that trial is refused, and the step of the other name is
/// tried alone. Each name has two proposals with the text `acme::`, for two
/// entities. Equal texts are one candidate (WP-610), so no judgment is of a
/// text that was judged before.
///
/// No step is left for a.cpp and b.cpp then, so all that they read stays, and
/// a second search starts with a new plan. In the first program nothing is
/// left to move, and both the summary and the console say so and why. In the
/// second one n.cpp has a unit of its own, which moves
/// and needs a step in each of the two searches.
fn check_audit() {
    let types = "#pragma once
namespace legacy { struct S { int v; }; inline int f() { return 1; } }
struct C { int x; };
";
    let shared = "#include \"s.h\"\ninline int READ(TYPE legacy::S::*) { return 3; }\n";
    let ambiguous = "#include \"s.h\"
namespace other { namespace acme { int k(); } }
using namespace other;
";
    let define = "#define TYPE int\n#define READ read\n#include \"u.h\"\n";
    let reader = format!("{ambiguous}{define}");
    let main = format!("{ambiguous}int main() {{ return legacy::f(); }}\n");
    let third = define.replace("TYPE int", "TYPE C");
    let apart = "namespace legacy { int g() { return 2; } }
namespace other { namespace acme { int k(); } }
using namespace other;
int h() { return legacy::g(); }
";
    let files = vec![
        ("m.cpp", &*main),
        ("a.cpp", &*reader),
        ("b.cpp", &*reader),
        ("c.cpp", &*third),
        ("s.h", types),
        ("u.h", shared),
    ];
    // The report has the steps of the last search only. With three judgments
    // the first search is the last.
    let run = |files: &[(&str, &str)], judgments, standard| {
        let options = ["--judged-control", "--judge-rounds", judgments];
        let audit = [("WP584_AUDIT", "1")];
        let (root, stderr) = run_files("audit", &audit, files, "", standard, &options);
        let summary = summary(&root);
        let mut states: Vec<_> =
            rows(judged(&summary), "units").iter().map(|u| field(u, "state").to_owned()).collect();
        states.sort_unstable();
        let audits: Vec<_> =
            stderr.lines().filter_map(|l| l.strip_prefix("audited ")).map(str::to_owned).collect();
        (root, summary, states, audits)
    };
    let after = |all: &[(u64, u64)]| -> Vec<_> {
        let line = |(steps, judged)| format!("{steps} step(s) after {judged} judgment(s)");
        all.iter().copied().map(line).collect()
    };
    let mut with_apart = files.clone();
    with_apart.push(("n.cpp", apart));
    for standard in ["c++17", "c++20", "c++23"] {
        let (root, summary, states, audits) = run(&files, "3", standard);
        assert_eq!(field(&summary, "stop_reason"), "budget_exhausted");
        assert_eq!(states, ["accepted", "refuted"], "{summary:?}");
        assert_eq!(audits, after(&[(0, 1), (1, 3)]));
        let sites = [("m.cpp", "return ", "f()"), ("u.h", "TYPE ", "S::*")];
        let texts = [["acme::", "acme::"], ["::acme::", "::acme::"], ["::acme::", "acme::"]];
        assert_eq!(built::judged_texts(&root, judged(&summary), sites), texts, "{summary:?}");

        // `n.cpp` has no part in the rejection, and its step is made again.
        let first = [(0, 1), (1, 3), (1, 3), (0, 4), (0, 4)];
        let more = [(0, 1), (2, 3), (2, 3), (0, 4), (1, 5), (1, 5)];
        let ends = [
            (&files, "base_verified", &[][..], &first[..]),
            (&with_apart, "refusal_free", &["accepted"], &more),
        ];
        for (files, end, steps, searches) in ends {
            let (root, summary, states, audits) = run(files, "40", standard);
            assert_eq!(field(&summary, "stop_reason"), end, "{summary:?}");
            assert_eq!(states, steps, "{summary:?}");
            assert_eq!(audits, after(searches));
            let [stay] = rows(judged(&summary), "stays") else { panic!("{summary:?}") };
            // The first search's: those of the second one are in the control.
            assert_eq!(stay.get("judgments").unwrap().as_u64(), Some(3));
            let units = rows(stay, "units").iter();
            let mut held: Vec<_> = units.map(|u| [field(u, "name"), field(u, "reason")]).collect();
            held.sort_unstable();
            assert_eq!(held, [["legacy::S", "inputs"], ["legacy::f()", "inputs"]]);
            let why = rows(stay.get("unpublished").unwrap(), "readers").iter();
            let mut why: Vec<_> =
                why.map(|r| field(r, "main").rsplit_once('/').unwrap().1).collect();
            why.sort_unstable();
            assert_eq!(why, ["a.cpp", "b.cpp"]);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            assert_eq!(patch.is_empty(), end == "base_verified", "{patch}");
            let movers = rows(summary.get("sides").unwrap(), "movers");
            assert_eq!(movers.len(), steps.len(), "{summary:?}");
            if patch.is_empty() {
                check_console(&root);
            } else {
                let units = ["m.cpp", "a.cpp", "b.cpp", "c.cpp", "n.cpp"];
                built::same_value(&root, field(&summary, "overlay"), &units, "h()", 12);
            }
        }
    }
}

/// Nothing moved, and the console names the readers that hold everything back.
fn check_console(root: &Path) {
    let text = fs::read_to_string(root.join("console")).unwrap();
    let (first, more) = text.split_once('\n').unwrap();
    assert!(first.starts_with("migrate run: 1 round(s) (base_verified), "), "{first}");
    assert!(first.contains(", 0 changed file(s), "), "{first}");
    assert!(first.contains(", 0 movers, 2 stayers, "), "{first}");
    let [a, b] = ["a.cpp", "b.cpp"].map(|file| root.join("src").join(file).display().to_string());
    let why = "diagnostic: reference to 'acme' is ambiguous";
    let expected = [
        "judged control: nothing to publish, 1 judgment(s)".to_owned(),
        format!("first rejected {a}: {why}"),
        format!("stays all that {a} reads: 2 mover(s) held back, {why}"),
        format!("stays all that {b} reads: 2 mover(s) held back, {why}"),
    ];
    assert_eq!(more.lines().collect::<Vec<_>>(), expected);
}

fn judged(summary: &Value) -> &Value {
    rows(summary, "rounds")[0].get("site_ladders").unwrap().get("judged_control").unwrap()
}

/// b.cpp has nothing of the step in m.cpp, and still rejects the image with
/// that step. It is asked once more, alone. Whatever it says then, one of
/// its answers is wrong. The run ends there and publishes nothing.
///
/// `more` is in m.cpp too. Gives the summary.
fn check_fault(times: &str, stop: &str, more: &str, b: &str) -> Value {
    let main = "namespace legacy { int k(){return 7;} }
namespace other { namespace acme { int k(); } }
using namespace other;
int g(){return legacy::k();}
";
    let main = format!("{more}{main}");
    let files = [("m.cpp", &*main), ("b.cpp", b)];
    let faults = [("WP584_AUDIT", "1"), ("WP584_FAULT", times)];
    let (root, _) = run_files(stop, &faults, &files, "", "c++20", &["--judged-control"]);
    let summary = summary(&root);
    let control = judged(&summary);
    assert_eq!((field(&summary, "stop_reason"), field(control, "stop")), (stop, stop));
    assert_eq!(control.get("reader_retries").unwrap().as_u64(), Some(1));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
    assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), "");
    summary
}

/// A function whose static local the front end does not name.
const LOCAL: &str = "namespace legacy { inline int c() { static int n = 6; return ++n; } }
int main() { return legacy::c(); }
";

/// The pairs by order in the last image, and the refusals `elsewhere` of all.
fn by_order(summary: &Value) -> [u64; 2] {
    let counts = summary.get("emitted_readers").unwrap().get("paired_by_order").unwrap();
    let refused = counts.get("refused").unwrap().get("elsewhere").unwrap();
    [counts.get("pairs").unwrap(), refused].map(|n| n.as_u64().unwrap())
}

/// Each of the two files has a pair by order. The question about b.cpp alone
/// leaves the counts of both.
fn check_counts() {
    let other = LOCAL.replace("c()", "e()").replace("main", "h");
    let summary = check_fault("1", "reader_retry_disagreed", &other, LOCAL);
    assert_eq!(by_order(&summary), [2, 0]);
}

/// Verify accepts m.cpp only with the step, and only then is it compared. It
/// has the symbol that the static local of b.cpp gets, so b.cpp is refused.
/// Alone it would be accepted: the comparison is not asked about it alone.
fn check_alone() {
    let taken = "int taken __asm__(\"_ZZN4acme1cEvE1n\") = 1;\n";
    let summary = check_fault("own", "regression_without_difference", taken, LOCAL);
    assert_eq!(by_order(&summary), [1, 1]);
}

fn run_with(
    case: &str,
    variable: (&str, &str),
    main: &str,
    options: &[&str],
) -> case_scratch::Scratch {
    let files = [("m.cpp", main), ("b.cpp", ADL)];
    run_files(case, &[variable], &files, "stay legacy::T\n", "c++20", options).0
}

/// The directory of the run, and what it wrote to standard error.
fn run_files(
    case: &str,
    variables: &[(&str, &str)],
    files: &[(&str, &str)],
    policy: &str,
    standard: &str,
    options: &[&str],
) -> (case_scratch::Scratch, String) {
    let root = case_scratch::Scratch::in_test_root_or_temp(&format!("wp530-{case}"))
        .unwrap()
        .canonicalized()
        .unwrap();
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    fs::write(root.join("policy"), policy).unwrap();
    let cc = oracle::oracle().as_command_word().display();
    let dir = src.display();
    let units = files.iter().filter(|(name, _)| name.contains(".cpp"));
    let db: Vec<_> = units.map(|(file, _)| format!(
        r#"{{"directory":"{dir}","file":"{dir}/{file}","arguments":["{cc}","-std={standard}","-c","{dir}/{file}"]}}"#
    )).collect();
    fs::write(root.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    let output = proc::program(env::current_exe().unwrap())
        .env("SLIP_HARNESS", "1")
        .envs(variables.iter().copied())
        .envs((case == "unplaced").then_some(("WP571_UNPLACED", "1")))
        .args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"])
        .args(options)
        .arg("--db")
        .arg(root.join("compile_commands.json"))
        .arg("--policy")
        .arg(root.join("policy"))
        .arg("--owned")
        .arg(&src)
        .arg("--store")
        .arg(root.join("store"))
        .arg("--summary")
        .arg(root.join("summary.json"))
        .arg("--rounds-dir")
        .arg(root.join("rounds"))
        .arg("--patch")
        .arg(root.join("final.patch"))
        .arg("--vfs")
        .arg(root.join("vfs.json"))
        .arg("--declared")
        .arg(root.join("declared"))
        .output()
        .unwrap();
    fs::write(root.join("console"), &output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(0), "{case}: {stderr}");
    if case == "rebuild" {
        assert!(stderr.contains("checked second-frame rebuilds"), "{stderr}");
    }
    (root, stderr)
}

fn check(mode: &str) {
    let root = run_case(mode);
    let summary = summary(&root);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let bytes = fs::read(root.join("declared")).unwrap();
    let declared = Declared::from_bytes(&bytes).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let [first, second] = rows(&summary, "passes") else { panic!("expected two passes") };
    let bank = |row, expected| {
        assert_eq!(field(row, "state"), expected);
        let raw = store.read_object(Object::Image, &id(row, "image")).unwrap().unwrap();
        let image = ImageObject::from_bytes(&raw).unwrap();
        let decl = store.read_declared(&image.declared).unwrap().unwrap();
        (image, Declared::from_bytes(&decl).unwrap())
    };
    let (one, initial) = bank(first, "banked");
    assert_eq!(initial.created().len(), 2);
    assert_eq!(field(&summary, "stop_reason"), "refusal_free");
    let rounds = rows(&summary, "rounds");
    let gate = rounds.last().unwrap().get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    for key in ["missing", "rejected", "no_pre_image"] {
        assert!(rows(gate, key).is_empty());
    }
    assert!(patch.contains("acme::other()"), "{patch}");
    let round = gate.get("verify_round").unwrap().as_u64().unwrap();
    assert_eq!(rows(&summary, "units").len(), 2);
    for reader in rows(&summary, "units") {
        let raw = store
            .read_shard(&one.plan, Phase::Verify, round, &id(reader, "observer"))
            .unwrap()
            .unwrap();
        let shard = Shard::from_bytes(&raw).unwrap();
        let binding = shard.binding.unwrap();
        assert_eq!(binding.overlay, Some(id(&summary, "overlay")));
        assert_eq!(binding.declared, slip_model::formats::content_id(&bytes).unwrap());
        assert_eq!(shard.outcome.errors, 0);
    }
    if mode == "abandon" {
        assert_eq!(field(second, "state"), "abandoned");
        assert_eq!(id(second, "image"), id(first, "image"));
        let overlay = |oid| {
            let raw = store.read_object(Object::Overlay, &oid).unwrap().unwrap();
            Overlay::from_bytes(&raw).unwrap()
        };
        // The single-pass publication binds the original edit id. Its
        // bank binds the flat edit id to those same bytes and obligations.
        let mut published = overlay(id(&summary, "overlay"));
        assert_eq!(published.edits, id(&rounds[0], "edit_set_id"));
        published.edits = one.flat;
        assert_eq!(published, overlay(one.overlay));
        assert_eq!(declared, initial);
        assert_eq!(rounds.len(), 1);
        for reader in rows(&summary, "units") {
            assert_eq!(rows(reader, "round_evidence").len(), 1);
        }
        let cause = field(second, "cause");
        assert!(cause.starts_with("unreconciled_declaration in pass 2 over bank 1:"), "{cause}");
        assert!(cause.contains("no unit of the pre-images has a unit id"), "{cause}");
        assert!(rows(&summary, "created_units").iter().any(|r| cause.contains(field(r, "unit"))));
    } else {
        // Before WP-610 the last gate refused the second image of `rebuild`.
        let state = if mode == "drop" { "stepped_back" } else { "banked" };
        let (two, next) = bank(second, state);
        assert_eq!(two.base, Some(id(first, "image")));
        assert_eq!(next.created(), initial.created());
    }
    if mode == "drop" {
        let replay = &rows(&summary, "replays")[0];
        assert!(rows(replay, "refuted").iter().any(|r| r.get("pass") == Some(&Value::Int(1))
            && r.get("site").unwrap().get("slot").and_then(Value::as_str) == Some("After/2")));
        assert!(rows(replay, "dropped").iter().any(|r| r.get("pass") == Some(&Value::Int(2))));
        // Each spelling of this reader had one text, which the gate refuted.
        assert!(!patch.contains("b.cpp") && !patch.contains(IMPORT), "{patch}");
        assert!(declared.created().is_empty());
        assert!(summary.get("created_units").is_none());
    } else {
        assert_eq!(patch.matches(IMPORT).count(), 1, "{patch}");
        assert_eq!(declared.created(), initial.created());
        let mut reported: Vec<_> = rows(&summary, "created_units")
            .iter()
            .map(|r| {
                assert_eq!(r.get("pass"), Some(&Value::Int(1)));
                assert_eq!(field(r, "repair"), "forwarder");
                id(r, "key")
            })
            .collect();
        reported.sort_unstable();
        assert_eq!(reported, initial.created());
    }
    if mode == "rebuild" {
        assert!(rows(&summary, "replays").is_empty());
        verify(&root, &summary);
        built::same_value(&root, field(&summary, "overlay"), &["m.cpp", "b.cpp"], "sum()", 3);
    }
}
